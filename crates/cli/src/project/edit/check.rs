//! `sclbench edit BLOCK --from FILE --check`: what `edit` and `build` say of
//! a new text of a block, with nothing written. A tool about to write a
//! source into STEP 7 for a `.sclb` (the SIMATIC Manager companion) asks it
//! first: the text must read as a source of the block (as `edit --from`
//! checks it), and must not change what copied blocks were compiled against
//! (`build` refuses such an edit without `--allow-stale-callers`, as the
//! import keeps those blocks as compiled).

use super::{Ask, Judged, file_text, judge, lines_changed};
use crate::exit::Failure;
use crate::project::build::{GenerateOrder, Generated, Session, Stale};
use sclbench_db::Store;
use sclbench_mc7::layout::layout_equal_text;
use sclbench_s7p::BlockType;
use std::path::Path;

/// Why a text is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refused {
    /// No source of it to edit: no such block, or one the build copies.
    Block,
    /// The text does not read as a source of the block.
    Source,
    /// It leaves copied blocks compiled against what it changes.
    Stale,
    /// The block's original is kept; the keep must be withdrawn first.
    Kept,
}

impl Refused {
    fn word(self) -> &'static str {
        match self {
            Refused::Block => "block",
            Refused::Source => "source",
            Refused::Stale => "stale",
            Refused::Kept => "kept",
        }
    }
}

/// What the check found.
struct Outcome {
    block: String,
    folder: Option<String>,
    refused: Option<(Refused, String)>,
    stale: Vec<Stale>,
    /// Copies stale because of this text that are already stale in STEP 7
    /// (a DB text whose layout is the one STEP 7 holds now).
    already_stale: Vec<Stale>,
    /// The copied blocks without declaration a patch compiling only this
    /// block generates first (STEP 7's generated source, the original put
    /// back after), and the instance DBs that compile with them.
    first: GenerateOrder,
    /// Lines changed against the generated source, for a text `edit` keeps.
    changed: Option<usize>,
    /// Why `edit --from` would keep nothing (the text in force already, or
    /// the generated one): not a refusal.
    note: Option<String>,
}

pub(super) fn run(
    path: &Path,
    store: &Store,
    block: &str,
    file: &Path,
    over: Option<&Path>,
    ask: &Ask<'_>,
    json: bool,
) -> Result<(), Failure> {
    let text = file_text(file)?;
    let outcome = outcome(path, store, block, &text, over, ask)?;
    match json {
        true => outln!("{}", as_json(&outcome))?,
        false => outln!("{}", as_text(&outcome))?,
    }
    match outcome.refused {
        Some(_) => Err(Failure::input_reported()),
        None => Ok(()),
    }
}

fn outcome(
    path: &Path,
    store: &Store,
    block: &str,
    text: &str,
    over: Option<&Path>,
    ask: &Ask<'_>,
) -> Result<Outcome, Failure> {
    let mut outcome = Outcome {
        block: block.to_owned(),
        folder: None,
        refused: None,
        stale: Vec::new(),
        already_stale: Vec::new(),
        first: GenerateOrder::default(),
        changed: None,
        note: None,
    };
    if let Some((folder, why)) = super::kept_refusal_for(path, store, block, ask.folder)? {
        outcome.folder = Some(folder);
        outcome.refused = Some((Refused::Kept, why));
        return Ok(outcome);
    }
    let mut session = super::open_session(path, ask)?;
    let generated: Result<Generated, Failure> =
        super::generated_in(path, store, ask, block, &mut session);
    let generated = match generated {
        Ok(generated) => generated,
        Err(why) => {
            outcome.refused = Some((Refused::Block, why.message()));
            return Ok(outcome);
        }
    };
    outcome.folder = Some(generated.folder.clone());
    match judge(store, block, text, &generated, ask.proposed) {
        Ok(Judged::New { changed }) => outcome.changed = Some(changed),
        Err(why) => {
            outcome.refused = Some((Refused::Source, why));
            return Ok(outcome);
        }
        // the generated text changes nothing a copy was compiled against, but
        // a write compiles it all the same: what it needs generated first
        Ok(judged @ Judged::Generated) => {
            outcome.note = judged.nothing_kept();
            let candidate = session.candidate(&generated, block, text)?;
            if let Some(why) = candidate.call_error {
                outcome.refused = Some((Refused::Source, why));
                return Ok(outcome);
            }
            outcome.first = candidate.first;
            return Ok(outcome);
        }
        // kept already, maybe without a check: `build` refuses it all the same
        Ok(judged @ Judged::InForce) => outcome.note = judged.nothing_kept(),
    }
    let candidate = session.candidate(&generated, block, text)?;
    if let Some(why) = candidate.call_error {
        outcome.refused = Some((Refused::Source, why));
        return Ok(outcome);
    }
    outcome.stale = candidate.stale;
    outcome.first = candidate.first;
    if outcome.stale.is_empty() {
        return Ok(outcome);
    }
    let mut why = "an edit changing what copied blocks were compiled against: `build` refuses it \
                   without --allow-stale-callers, the import keeps them as compiled"
        .to_owned();
    // Only an equal layout lifts the refusal; a CURRENT that tells nothing leaves it.
    if let Some(over) = over.filter(|_| generated.kind == BlockType::Db) {
        match current_layout(over, block, text, &generated, &session) {
            Ok(true) => {
                outcome.already_stale = std::mem::take(&mut outcome.stale);
                return Ok(outcome);
            }
            Ok(false) => {}
            Err(problem) => why.push_str(&format!(
                " (not compared with --over {}: {problem})",
                over.display()
            )),
        }
    }
    outcome.refused = Some((Refused::Stale, why));
    Ok(outcome)
}

/// Whether `text` and the `--over` current text have the same DB layout. Err: the
/// current file cannot be read, does not read as this block, or its layout cannot
/// be compared; the refusal then stays.
fn current_layout(
    over: &Path,
    block: &str,
    text: &str,
    generated: &Generated,
    session: &Session,
) -> Result<bool, String> {
    let current = file_text(over).map_err(|why| why.message())?;
    super::check(&current, block, generated)?;
    let udts = session.udts(&generated.folder);
    layout_equal_text(text, &current, &udts)
}

/// `ok<TAB>FOLDER<TAB>BLOCK<TAB>…` or `refused<TAB>…<TAB>WHY`, a line per stale copy.
fn as_text(outcome: &Outcome) -> String {
    let folder = outcome.folder.as_deref().unwrap_or("-");
    let head = format!("{folder}\t{}", outcome.block);
    let mut lines = vec![match (&outcome.refused, outcome.changed, &outcome.note) {
        (Some((kind, why)), ..) => format!("refused\t{head}\t{}: {why}", kind.word()),
        (None, Some(n), _) => format!(
            "ok\t{head}\t{}: `edit --from` keeps it, `build` takes it",
            lines_changed(n)
        ),
        (None, None, Some(note)) => format!("ok\t{head}\t{note}"),
        (None, None, None) => format!("ok\t{head}"),
    }];
    let generate = |block: &String| format!("  generate\t{block}");
    lines.extend(outcome.first.generate_first.iter().map(generate));
    lines.extend(
        outcome
            .first
            .with_them
            .iter()
            .map(|b| format!("  with\t{b}")),
    );
    let stale_line = |s: &Stale, word: &str| {
        format!(
            "  {word}\t{}\tcopied {} compiled against {}",
            s.block,
            s.copied.join(", "),
            s.against
        )
    };
    lines.extend(outcome.stale.iter().map(|s| stale_line(s, "stale")));
    lines.extend(
        outcome
            .already_stale
            .iter()
            .map(|s| stale_line(s, "already_stale")),
    );
    lines.join("\n")
}

fn as_json(outcome: &Outcome) -> serde_json::Value {
    let stale_json = |list: &[Stale]| -> Vec<_> {
        list.iter()
            .map(
                |s| serde_json::json!({"block": s.block, "copied": s.copied, "against": s.against}),
            )
            .collect()
    };
    let stale = stale_json(&outcome.stale);
    let already_stale = stale_json(&outcome.already_stale);
    serde_json::json!({
        "block": outcome.block,
        "folder": outcome.folder,
        "ok": outcome.refused.is_none(),
        "refused": outcome.refused.as_ref().map(|(kind, _)| kind.word()),
        "reason": outcome.refused.as_ref().map(|(_, why)| why),
        "stale": stale,
        "already_stale": already_stale,
        "generate_first": outcome.first.generate_first,
        "with_them": outcome.first.with_them,
        "lines_changed": outcome.changed,
        "keeps": outcome.changed.is_some(),
        "note": outcome.note,
    })
}
