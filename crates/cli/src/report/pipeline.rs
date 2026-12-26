//! The run ledger as the HTML report shows it: each run of the store with
//! its items, newest first, and the words the report uses for kinds and verdicts.

use crate::exit::Failure;
use std::path::Path;

pub use sclbench_db::{Run, RunItem, RunKind, Verdict};

/// The heading a kind of run has in the report.
pub fn kind_label(kind: RunKind) -> &'static str {
    match kind {
        RunKind::Build => "Build",
        RunKind::Import => "STEP 7 Import",
        RunKind::Verify => "Verify",
        RunKind::Smoke => "PLCSIM Smoke",
        RunKind::Compare => "Diag Buffers",
        RunKind::Name => "Names",
    }
}

pub fn verdict_label(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Ok => "OK",
        Verdict::Differs => "Differs",
        Verdict::Failed => "Failed",
    }
}

/// One recorded pipeline run together with its per-item outcomes.
#[derive(Debug, Clone)]
pub struct RecordedRun {
    pub run: Run,
    pub items: Vec<RunItem>,
}

/// Loads the recorded runs (newest first) of `path`: none outside a `.sclb`.
pub fn load_runs(path: &Path) -> Result<Vec<RecordedRun>, Failure> {
    if !crate::project::is_store(path) {
        return Ok(Vec::new());
    }
    let store = sclbench_db::Store::open(path).map_err(crate::project::display_failure)?;
    let runs = store.runs().map_err(crate::project::display_failure)?;
    runs.into_iter()
        .map(|run| {
            let items = store
                .run_items(run.id)
                .map_err(crate::project::display_failure)?;
            Ok(RecordedRun { run, items })
        })
        .collect()
}

/// How good an outcome of one block in one run is, for a coloured marker.
/// Ordered from the best to the worst, `None` (no item in that kind of run) first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Badge {
    None,
    Good,
    Warn,
    Bad,
}

impl Badge {
    /// The CSS class of the report's pills.
    pub fn css(self) -> &'static str {
        match self {
            Badge::None => "muted",
            Badge::Good => "ok",
            Badge::Warn => "warn",
            Badge::Bad => "fail",
        }
    }

    /// The word the filters and data attributes use.
    pub fn key(self) -> &'static str {
        match self {
            Badge::None => "none",
            Badge::Good => "good",
            Badge::Warn => "warn",
            Badge::Bad => "bad",
        }
    }
}

/// The outcome of a block in the latest run of one kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockOutcome {
    pub outcome: String,
    pub note: String,
    pub badge: Badge,
}

/// The three per-block kinds of run; a smoke run has no per-block meaning.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BlockOutcomes {
    pub build: Option<BlockOutcome>,
    pub import: Option<BlockOutcome>,
    pub verify: Option<BlockOutcome>,
}

impl BlockOutcomes {
    /// The three outcomes with the word the columns and attributes use.
    pub fn slots(&self) -> [(&'static str, Option<&BlockOutcome>); 3] {
        [
            ("build", self.build.as_ref()),
            ("import", self.import.as_ref()),
            ("verify", self.verify.as_ref()),
        ]
    }

    /// The outcomes as JSON for the report's block viewer.
    pub fn json(&self) -> String {
        let list: Vec<_> = (self.slots().into_iter())
            .filter_map(|(kind, o)| {
                let o = o?;
                Some(serde_json::json!({
                    "kind": kind, "outcome": o.outcome, "note": o.note, "badge": o.badge.css(),
                }))
            })
            .collect();
        serde_json::Value::Array(list).to_string()
    }

    /// The worst of the three, `Badge::None` when the block has no item anywhere.
    pub fn worst(&self) -> Badge {
        [&self.build, &self.import, &self.verify]
            .into_iter()
            .flatten()
            .map(|o| o.badge)
            .max()
            .unwrap_or(Badge::None)
    }
}

/// The class of an outcome string as the run writers produce it
/// (build: `build/mod.rs`, import: `s7daemon-cli import-build`,
/// verify: `equivalence.rs`). A string nobody writes is `Warn`: seen, not understood.
pub fn classify(kind: RunKind, outcome: &str) -> Badge {
    match (kind, outcome) {
        (RunKind::Build, "scl" | "awl" | "generate") => Badge::Good,
        (RunKind::Build, "library") => Badge::None,
        // A block copied from the original is not rebuilt from a source.
        (RunKind::Build, "copy") => Badge::Warn,
        (RunKind::Import, "compiled" | "kept") => Badge::Good,
        (RunKind::Import, "put-back") => Badge::Warn,
        (RunKind::Import, "failed") => Badge::Bad,
        (RunKind::Verify, "equal") => Badge::Good,
        (RunKind::Verify, "extra") => Badge::Warn,
        (RunKind::Verify, "differs" | "missing" | "restored after a failed compile") => Badge::Bad,
        (RunKind::Verify, "unreachable BE") => Badge::Warn,
        (RunKind::Verify, "rebuild_only_udt") => Badge::Warn,
        _ => Badge::Warn,
    }
}

/// A program of the store as the runs name it: by its block folder id
/// (`folder=` in a run's args) or by its folder of the build (`plc=`, and the
/// first word of a build item's note).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramKey {
    pub id: String,
    pub plc: String,
}

/// The programs of a project with their build folder names.
pub fn program_keys(project: &crate::project::view::ProjectView) -> Vec<ProgramKey> {
    crate::project::rendered::plcs(project)
        .into_iter()
        .map(|(plc, program)| ProgramKey {
            id: program.id().to_owned(),
            plc,
        })
        .collect()
}

/// Badges by (program id, block name): block names repeat between programs.
pub type Outcomes = std::collections::HashMap<(String, String), BlockOutcomes>;

/// The value of the `key=` word of a run's args.
fn arg_of<'a>(args: &'a str, key: &str) -> Option<&'a str> {
    args.split_whitespace()
        .find_map(|w| w.strip_prefix(key)?.strip_prefix('='))
}

/// The program a one-folder run (import, verify) ran on: from `plc=` or
/// `folder=` of its args. With one program in the store it is that one,
/// whatever the args say (older runs name nothing); with several and no
/// word that matches, none: no badge is better than a wrong one.
fn run_program<'a>(args: &str, programs: &'a [ProgramKey]) -> Option<&'a ProgramKey> {
    if let [only] = programs {
        return Some(only);
    }
    let by_plc = arg_of(args, "plc").and_then(|plc| programs.iter().find(|p| p.plc == plc));
    let by_id = arg_of(args, "folder")
        .and_then(|id| programs.iter().find(|p| p.id.eq_ignore_ascii_case(id)));
    by_plc.or(by_id)
}

/// The program a build item belongs to: its note starts with the build folder.
fn item_program<'a>(note: &str, programs: &'a [ProgramKey]) -> Option<&'a ProgramKey> {
    if let [only] = programs {
        return Some(only);
    }
    let first = note.split_whitespace().next()?;
    programs.iter().find(|p| p.plc == first)
}

/// Each block's item in the newest run of build, import and verify that
/// covers its program (`runs` newest first, as [`load_runs`] returns them).
pub fn block_outcomes(runs: &[RecordedRun], programs: &[ProgramKey]) -> Outcomes {
    let mut map = Outcomes::default();
    let mut seen: Vec<(RunKind, String)> = Vec::new();
    for rec in runs {
        let kind = rec.run.kind;
        if !matches!(kind, RunKind::Build | RunKind::Import | RunKind::Verify) {
            continue;
        }
        let one = run_program(&rec.run.args, programs);
        let mut touched: Vec<String> = Vec::new();
        for item in &rec.items {
            let program = match kind {
                RunKind::Build => item_program(&item.note, programs),
                _ => one,
            };
            let Some(program) = program else { continue };
            if seen.contains(&(kind, program.id.clone())) {
                continue;
            }
            if !touched.contains(&program.id) {
                touched.push(program.id.clone());
            }
            let entry = map
                .entry((program.id.clone(), item.item.clone()))
                .or_default();
            let slot = match kind {
                RunKind::Build => &mut entry.build,
                RunKind::Import => &mut entry.import,
                _ => &mut entry.verify,
            };
            *slot = Some(BlockOutcome {
                outcome: item.outcome.clone(),
                note: item.note.clone(),
                badge: classify(kind, &item.outcome),
            });
        }
        seen.extend(touched.into_iter().map(|id| (kind, id)));
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcomes_written_by_the_runs_have_a_class() {
        let table = [
            (RunKind::Build, "scl", Badge::Good),
            (RunKind::Build, "awl", Badge::Good),
            (RunKind::Build, "generate", Badge::Good),
            (RunKind::Build, "library", Badge::None),
            (RunKind::Build, "copy", Badge::Warn),
            (RunKind::Import, "compiled", Badge::Good),
            (RunKind::Import, "kept", Badge::Good),
            (RunKind::Import, "put-back", Badge::Warn),
            (RunKind::Import, "failed", Badge::Bad),
            (RunKind::Verify, "equal", Badge::Good),
            (RunKind::Verify, "extra", Badge::Warn),
            (RunKind::Verify, "differs", Badge::Bad),
            (RunKind::Verify, "missing", Badge::Bad),
            (
                RunKind::Verify,
                "restored after a failed compile",
                Badge::Bad,
            ),
            (RunKind::Verify, "unreachable BE", Badge::Warn),
            (RunKind::Verify, "something new", Badge::Warn),
        ];
        for (kind, outcome, want) in table {
            assert_eq!(classify(kind, outcome), want, "{kind:?} {outcome}");
        }
    }

    fn key(id: &str, plc: &str) -> ProgramKey {
        ProgramKey {
            id: id.into(),
            plc: plc.into(),
        }
    }

    fn run(id: i64, kind: RunKind, items: &[(&str, &str)]) -> RecordedRun {
        let items: Vec<_> = items.iter().map(|(i, o)| (*i, *o, "")).collect();
        run_with(id, kind, "", &items)
    }

    fn run_with(id: i64, kind: RunKind, args: &str, items: &[(&str, &str, &str)]) -> RecordedRun {
        let items = items
            .iter()
            .map(|(item, outcome, note)| RunItem {
                item: (*item).into(),
                outcome: (*outcome).into(),
                note: (*note).into(),
            })
            .collect();
        RecordedRun {
            run: Run {
                id,
                kind,
                verdict: Verdict::Ok,
                at: String::new(),
                summary: String::new(),
                tool: String::new(),
                args: args.into(),
                note: String::new(),
            },
            items,
        }
    }

    fn one() -> Vec<ProgramKey> {
        vec![key("00000001", "plantA")]
    }

    fn two() -> Vec<ProgramKey> {
        vec![key("00000001", "plantA"), key("00000002", "plantB")]
    }

    fn outcome_of(map: &Outcomes, id: &str, block: &str, kind: RunKind) -> Option<String> {
        let o = map.get(&(id.to_owned(), block.to_owned()))?;
        let slot = match kind {
            RunKind::Build => &o.build,
            RunKind::Import => &o.import,
            _ => &o.verify,
        };
        slot.as_ref().map(|x| x.outcome.clone())
    }

    #[test]
    fn latest_run_of_each_kind_wins_and_worst_is_taken() {
        let runs = vec![
            run(3, RunKind::Verify, &[("FB1", "differs")]),
            run(2, RunKind::Smoke, &[("FB1", "fail")]),
            run(1, RunKind::Verify, &[("FB1", "equal"), ("FB2", "equal")]),
            run(0, RunKind::Import, &[("FB1", "compiled")]),
        ];
        let map = block_outcomes(&runs, &one());
        let id = "00000001";
        assert_eq!(
            outcome_of(&map, id, "FB1", RunKind::Verify).unwrap(),
            "differs"
        );
        assert!(!map.contains_key(&(id.to_owned(), "FB2".to_owned())));
        assert_eq!(map[&(id.to_owned(), "FB1".to_owned())].worst(), Badge::Bad);
        assert_eq!(BlockOutcomes::default().worst(), Badge::None);
    }

    #[test]
    fn two_programs_sharing_a_block_name_keep_their_own_badges() {
        let runs = vec![
            run_with(
                3,
                RunKind::Verify,
                "orig=/o new=/n folder=00000002",
                &[("FC1", "differs", "")],
            ),
            run_with(
                2,
                RunKind::Import,
                "from=/x plc=plantA",
                &[("FC1", "compiled", "")],
            ),
            run_with(
                1,
                RunKind::Build,
                "out=/b",
                &[
                    ("FC1", "scl", "plantA fc1.scl"),
                    ("FC1", "copy", "plantB"),
                    ("DB1", "awl", "plantB db1.awl"),
                ],
            ),
        ];
        let map = block_outcomes(&runs, &two());
        let (a, b) = ("00000001", "00000002");
        assert_eq!(outcome_of(&map, a, "FC1", RunKind::Build).unwrap(), "scl");
        assert_eq!(outcome_of(&map, b, "FC1", RunKind::Build).unwrap(), "copy");
        assert_eq!(outcome_of(&map, b, "DB1", RunKind::Build).unwrap(), "awl");
        assert_eq!(outcome_of(&map, a, "DB1", RunKind::Build), None);
        assert_eq!(
            outcome_of(&map, a, "FC1", RunKind::Import).unwrap(),
            "compiled"
        );
        assert_eq!(outcome_of(&map, b, "FC1", RunKind::Import), None);
        assert_eq!(outcome_of(&map, a, "FC1", RunKind::Verify), None);
        assert_eq!(
            outcome_of(&map, b, "FC1", RunKind::Verify).unwrap(),
            "differs"
        );
    }

    #[test]
    fn a_run_of_one_program_does_not_hide_the_older_run_of_the_other() {
        let runs = vec![
            run_with(
                2,
                RunKind::Verify,
                "folder=00000001",
                &[("FC1", "equal", "")],
            ),
            run_with(
                1,
                RunKind::Verify,
                "folder=00000002",
                &[("FC1", "differs", "")],
            ),
        ];
        let map = block_outcomes(&runs, &two());
        assert_eq!(
            outcome_of(&map, "00000001", "FC1", RunKind::Verify).unwrap(),
            "equal"
        );
        assert_eq!(
            outcome_of(&map, "00000002", "FC1", RunKind::Verify).unwrap(),
            "differs"
        );
    }

    #[test]
    fn a_run_whose_folder_is_unknown_shows_nothing_with_several_programs() {
        let runs = vec![
            run_with(
                2,
                RunKind::Verify,
                "orig=/o new=/n",
                &[("FC1", "equal", "")],
            ),
            run_with(
                1,
                RunKind::Import,
                "from=/x plc=gone",
                &[("FC1", "compiled", "")],
            ),
            run_with(0, RunKind::Build, "out=/b", &[("FC1", "scl", "")]),
        ];
        assert!(block_outcomes(&runs, &two()).is_empty());
    }

    #[test]
    fn one_program_takes_every_run_as_before() {
        let runs = vec![
            run_with(
                2,
                RunKind::Verify,
                "orig=/o new=/n",
                &[("FC1", "equal", "")],
            ),
            run_with(1, RunKind::Import, "from=/x", &[("FC1", "compiled", "")]),
            run_with(0, RunKind::Build, "out=/b", &[("FC1", "scl", "")]),
        ];
        let map = block_outcomes(&runs, &one());
        let o = &map[&("00000001".to_owned(), "FC1".to_owned())];
        assert_eq!(o.worst(), Badge::Good);
        assert!(o.build.is_some() && o.import.is_some() && o.verify.is_some());
    }
}
