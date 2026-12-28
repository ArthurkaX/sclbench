//! `sclbench merge build`: STEP 7 import sources (`order.txt`, `.scl`,
//! `.awl`, `Symbols.sdf`) for the merged project relative to a copy of the
//! offline project.

use super::{
    COPY, DECLARATIONS, LIBRARY, ORDER, PUT_BACK, SDF,
    order::{Input, Stub, break_cycles, compile_order, grouped, named_blocks},
    previous_build, scl_source, stub_source, wrap, write_files, write_record,
};
use crate::{
    exit::Failure,
    project::{
        core::subblocks::code_subblock,
        db::db_source,
        interfaces::{declaration_texts, udt_texts_for_project},
        merge::{ReadyMerge, load_ready},
        names::symbol_sdf::{address_block_key, layer_row, line as sdf_line},
        names::{InstanceNames, LayerSymbol},
        reconcile::Kind,
        rendered::block_stem,
        view::{BlockEntry, BuildFacts, MergeNames, ProgramView},
    },
    symbols::{SymbolTable, TableRow, symbol_key},
    text::ansi,
};
use sclbench_db::MergeChoice;
use sclbench_s7p::{Block, BlockType, Language};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

const COPY_OTHER: &str = "copy-other";
const GENERATE_OTHER: &str = "generate-other";
const DROP: &str = "drop";
/// The first line of a merged build's `order.txt`: `vm import` asks for the other project by it,
/// as a merged build may hold no line of the three verbs and still take blocks from the upload
/// as sources (a failed one comes back from there).
pub(crate) const MERGED_MARK: &str = "# sclbench merge build";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum OrderVerb {
    Scl,
    Awl,
    Copy,
    CopyOther,
    Generate,
    GenerateOther,
    Library,
    Drop,
}

impl OrderVerb {
    fn label(self) -> &'static str {
        match self {
            Self::Scl => "scl",
            Self::Awl => "awl",
            Self::Copy => COPY,
            Self::CopyOther => COPY_OTHER,
            Self::Generate => super::REGENERATE,
            Self::GenerateOther => GENERATE_OTHER,
            Self::Library => LIBRARY,
            Self::Drop => DROP,
        }
    }
}

pub struct Ask<'a> {
    pub out: Option<&'a Path>,
    pub folder: Option<&'a str>,
    pub offline_folder: Option<&'a str>,
    pub proposed: bool,
}

/// Maps `(kind, choice, lifts, compilable)` to the initial `order.txt` verb.
pub(crate) fn decide_action(
    kind: Kind,
    choice: MergeChoice,
    lifts: bool,
    compilable: bool,
    is_scl: bool,
) -> OrderVerb {
    match choice {
        MergeChoice::Offline => OrderVerb::Copy,
        MergeChoice::Drop => OrderVerb::Drop,
        MergeChoice::MergedDb => {
            if compilable {
                OrderVerb::Awl
            } else {
                OrderVerb::CopyOther
            }
        }
        MergeChoice::Upload => match kind {
            Kind::CodeEqual | Kind::InterfaceEqual | Kind::CodeDiffers | Kind::OnlyUpload => {
                if lifts && is_scl {
                    OrderVerb::Scl
                } else {
                    OrderVerb::CopyOther
                }
            }
            Kind::DbEqual | Kind::DbValues | Kind::DbLayout | Kind::UdtOffline => {
                if compilable {
                    OrderVerb::Awl
                } else {
                    OrderVerb::CopyOther
                }
            }
            Kind::OnlyOffline => OrderVerb::Copy,
        },
    }
}

pub fn run(store_path: &Path, ask: &Ask<'_>) -> Result<(), Failure> {
    refuse_edits(&super::stored_edits(store_path)?)?;
    refuse_keeps(store_path)?;
    let ready = load_ready(store_path, ask.folder, ask.offline_folder)?;
    let dir = match ask.out {
        Some(d) => d.to_owned(),
        None => store_path
            .parent()
            .unwrap_or(Path::new("."))
            .join("merge-build"),
    };
    let previous = previous_build(&dir)?;
    let store_canon = crate::project::platform::canonicalize(store_path)
        .unwrap_or_else(|_| store_path.to_owned());
    let mut project = super::super::context::open(&store_canon, ask.proposed)?;
    let upl_folder = ready.reconciled().new_folder().to_owned();
    let off_folder = ready.reconciled().orig_folder().to_owned();

    let upl_prog = project
        .programs
        .iter_mut()
        .find(|p| p.is_folder(&upl_folder))
        .ok_or_else(|| Failure::input(format!("upload folder {upl_folder} not found")))?;
    let sides = Sides::load(&ready, &off_folder, &upl_folder)?;
    let mut report = Vec::new();
    let merged = as_merged(&ready, upl_prog, &sides, &upl_folder, &mut report);
    let facts = upl_prog.build_facts();

    let mut cls = classify_blocks(&ready, upl_prog, &facts, &sides)?;
    apply_generate_other(&mut cls, upl_prog, &merged.declared, &facts);
    let put_back = compile_instances_of_generated(&mut cls, upl_prog);
    report.append(&mut cls.warnings);

    let off_set: BTreeSet<String> = sides
        .off_blocks
        .iter()
        .map(|b| format!("{}{}", b.kind, b.number))
        .collect();
    let library = super::regenerate::from_library(&cls.inputs, |b| off_set.contains(b));
    let symbols = upl_prog.blocks_by_symbol();
    let order_out = build_order_text(
        &OrderCtx {
            inputs: &cls.inputs,
            verbs: &cls.verbs,
            put_back: &put_back,
            drops: &cls.drops,
            library: &library,
            lifted: &facts.lifted,
            stems: &cls.stems,
            symbols: &symbols,
            upl_prog,
        },
        &mut cls.files_text,
    );
    cls.files_text.insert(ORDER.to_owned(), order_out);
    cls.files_text.insert(SDF.to_owned(), merged.sdf_text);

    let files = encoded_files(&cls.files_text, &off_folder, &mut report);
    report.extend(copy_report(&cls, &off_folder));
    write_files(&dir, &previous, &files)?;
    write_record(
        &dir,
        &store_canon,
        ask.proposed,
        false,
        &files,
        &BTreeSet::new(),
    )?;
    print_outcome(
        &report,
        &ready,
        &cls.verbs,
        library.len(),
        &dir,
        files.len(),
    )
}

/// A merge build of a store with edits in force is refused rather than
/// taking them: an edit is the text `build` writes for one block, under the
/// layer's names, with the upload's symbol table, the UDTs synthesized from
/// the upload's calls and the blocks `build` copies; the merge lifts the
/// upload under the offline project's names, with the merged symbol table
/// and the offline UDTs, and takes whole blocks from either side. Neither
/// the edit's text nor the declarations cut from it (the stubs, the instance
/// DBs' values `build` derives from them) are written for that program, so
/// building them in would compile a source no one has seen against names it
/// does not use. Edits are maintenance after the closure; a merge comes
/// before it.
/// A merge build with a keep in force is refused: it has no donor semantics
/// for kept originals yet.
fn refuse_keeps(store_path: &Path) -> Result<(), Failure> {
    let store = sclbench_db::Store::open(store_path).map_err(|e| Failure::input(e.to_string()))?;
    let keeps = store
        .keep_decisions()
        .map_err(|e| Failure::input(e.to_string()))?;
    if keeps.is_empty() {
        return Ok(());
    }
    let list = keeps
        .iter()
        .map(|keep| format!("{} {}", keep.folder, keep.block))
        .collect::<Vec<_>>()
        .join(", ");
    let first = &keeps[0];
    Err(Failure::input(format!(
        "merge build refused, nothing written: kept originals in force ({list}); withdraw each \
         with `sclbench keep-original {} {} --withdraw` first",
        store_path.display(),
        first.block
    )))
}

fn refuse_edits(edits: &BTreeMap<String, super::Edits>) -> Result<(), Failure> {
    let blocks: Vec<String> = (edits.iter())
        .flat_map(|(folder, edits)| edits.keys().map(move |block| format!("{folder}/{block}")))
        .collect();
    if blocks.is_empty() {
        return Ok(());
    }
    Err(Failure::input(format!(
        "merge build refused, nothing written: edits in force ({}); an edit is made over the \
         text `build` writes under the layer's names, and a merge build lifts the upload under \
         the offline project's names with the merged symbol table, so neither the edit nor the \
         declarations cut from it fit its sources. Take them back first (`sclbench edit PLANT \
         BLOCK --revert`; `sclbench edit PLANT` lists them), or build the store with `build`",
        blocks.join(", ")
    )))
}

/// The two projects' blocks the merge reads beside the upload's view.
struct Sides {
    off_blocks: Vec<Block>,
    upl_blocks: Vec<Block>,
    off_udts: BTreeMap<u16, String>,
    off_texts: BTreeMap<String, String>,
}

impl Sides {
    fn load(ready: &ReadyMerge, off_folder: &str, upl_folder: &str) -> Result<Self, Failure> {
        let off_blocks = ready
            .offline()
            .blocks(Some(off_folder))
            .map_err(|e| Failure::diagnostics(e.to_string()))?;
        let upl_blocks = ready
            .upload()
            .blocks(Some(upl_folder))
            .map_err(|e| Failure::diagnostics(e.to_string()))?;
        let off_udts = udt_texts_for_project(ready.offline(), Some(off_folder), None)?;
        let off_texts = declaration_texts(&off_blocks, &off_udts);
        Ok(Sides {
            off_blocks,
            upl_blocks,
            off_udts,
            off_texts,
        })
    }
}

/// The upload's view as the merged project compiles it, and what it gives.
struct Merged {
    /// The blocks the upload holds with their declaration.
    declared: BTreeSet<String>,
    sdf_text: String,
}

/// Names the upload's view as the merged project holds its blocks
/// ([`ProgramView::as_merged`]) and lifts it; report lines into `report`.
fn as_merged(
    ready: &ReadyMerge,
    upl_prog: &mut ProgramView,
    sides: &Sides,
    upl_folder: &str,
    report: &mut Vec<String>,
) -> Merged {
    let upload_chosen: BTreeSet<String> = ready
        .reconciled()
        .entries()
        .iter()
        .filter(|e| ready.choice(e.name()).ok() == Some(MergeChoice::Upload))
        .map(|e| e.name().to_owned())
        .collect();
    let upload_types = upl_prog.block_symbol_types();
    let (sdf_rows, sym_clashes) = merge_symbols(
        &SymbolTable::for_project(ready.offline()),
        &SymbolTable::for_project(ready.upload()),
        &upload_types,
        upl_prog.layer_symbols(),
        &upload_chosen,
        |db| upl_prog.instance_fb(db),
    );
    report.extend(sym_clashes);
    let sdf_text: String = sdf_rows.iter().map(sdf_line).collect();
    let offline_taken = |name: &str| {
        matches!(
            ready.choice(name).ok(),
            Some(MergeChoice::Offline | MergeChoice::MergedDb)
        )
    };
    // What the upload holds with its declaration: a block copied from it
    // keeps only that, whatever names the sources are written with.
    let MergeNames {
        named,
        aligned,
        declared,
        dropped,
    } = upl_prog.merge_names(
        &sides.off_blocks,
        sides.off_udts.clone(),
        SymbolTable::of_rows(sdf_rows),
        &offline_taken,
    );
    if !named.is_empty() {
        report.push(format!(
            "names\t{upl_folder}\t{} blocks named as the offline project's (equal interfaces)",
            named.len()
        ));
    }
    report.extend(aligned);
    if !dropped.is_empty() {
        let names: Vec<String> = dropped.iter().map(|(name, _)| name.clone()).collect();
        report.push(format!(
            "names\t{upl_folder}\tthe layer's names of {} left out: the target copies these blocks",
            names.join(" ")
        ));
    }
    let forgotten = upl_prog.forget_names(offline_taken);
    if !forgotten.is_empty() {
        report.push(format!(
            "names\t{upl_folder}\tthe layer's names of {} left out: the merged project holds them \
             as the offline project does",
            forgotten.join(" ")
        ));
    }
    Merged { declared, sdf_text }
}

/// The files as written under the offline folder, in STEP 7's code page; a
/// character it lacks is a report line.
fn encoded_files(
    files_text: &BTreeMap<String, String>,
    off_folder: &str,
    report: &mut Vec<String>,
) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    for (name, text) in files_text {
        let (bytes, missing) = ansi(text);
        if missing > 0 {
            report.push(format!(
                "warning\t{off_folder}/{name}\t{missing} characters written as ?"
            ));
        }
        files.insert(format!("{off_folder}/{name}"), bytes);
    }
    files
}

/// One `copy` line for every block copied by the merged build, with the
/// reason that decided it, and the count of reasons at the end.
fn copy_report(cls: &Classified, off_folder: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for input in &cls.inputs {
        if input.file.is_some() {
            continue;
        }
        let verb = cls
            .verbs
            .get(&input.block)
            .copied()
            .unwrap_or(OrderVerb::Copy);
        if !matches!(verb, OrderVerb::Copy | OrderVerb::CopyOther) {
            continue;
        }
        let (text, key) = match cls.copy_reasons.get(&input.block) {
            Some(reason) => (reason.text.as_str(), reason.key.as_str()),
            None => ("copied as the project holds it", "reason not recorded"),
        };
        *counts.entry(key).or_default() += 1;
        lines.push(format!("copy\t{off_folder}\t{}\t{text}", input.block));
    }
    let summary = match counts.is_empty() {
        true => "none".to_owned(),
        false => counts
            .iter()
            .map(|(reason, count)| format!("{reason}: {count}"))
            .collect::<Vec<_>>()
            .join(", "),
    };
    lines.push(format!("copy-summary\t{off_folder}\t{summary}"));
    lines
}

fn print_outcome(
    report: &[String],
    ready: &ReadyMerge,
    verbs: &BTreeMap<String, OrderVerb>,
    library: usize,
    dir: &Path,
    files: usize,
) -> Result<(), Failure> {
    for line in report {
        outln!("{line}")?;
    }
    for line in ready.info() {
        outln!("{line}")?;
    }
    let summary = count_verbs(verbs, library)
        .into_iter()
        .map(|(v, n)| format!("{} {n}", v.label()))
        .collect::<Vec<_>>()
        .join(", ");
    outln!("merge-build\t{}\t{files} files ({summary})", dir.display())?;
    Ok(())
}

struct Classified {
    files_text: BTreeMap<String, String>,
    inputs: Vec<Input>,
    stems: BTreeMap<String, String>,
    verbs: BTreeMap<String, OrderVerb>,
    /// Why each copied block is copied, by block name.
    copy_reasons: BTreeMap<String, super::CopyReason>,
    drops: Vec<String>,
    warnings: Vec<String>,
}

/// The blocks of both sides by name, and the upload's texts.
struct Lookup<'a> {
    symbols: BTreeMap<String, String>,
    off_by_name: BTreeMap<String, &'a Block>,
    upl_raw: BTreeMap<String, &'a Block>,
    upl_by_name: BTreeMap<String, (&'a BlockEntry, Result<String, String>)>,
    off_texts: &'a BTreeMap<String, String>,
}

impl<'a> Lookup<'a> {
    fn new(upl_prog: &'a ProgramView, sides: &'a Sides) -> Self {
        let by_name = |blocks: &'a [Block]| {
            (blocks.iter())
                .map(|b| (format!("{}{}", b.kind, b.number), b))
                .collect()
        };
        Lookup {
            symbols: upl_prog.blocks_by_symbol(),
            off_by_name: by_name(&sides.off_blocks),
            upl_raw: by_name(&sides.upl_blocks),
            upl_by_name: (upl_prog.texts().into_iter())
                .map(|(e, t)| (e.name.clone(), (e, t)))
                .collect(),
            off_texts: &sides.off_texts,
        }
    }
}

/// One block's verb, and why.
struct Decision {
    verb: OrderVerb,
    choice: MergeChoice,
    /// The upload's FB a merged instance DB follows.
    fb: Option<String>,
    /// The merged DB's values no source compiles to.
    uncompilable: Vec<String>,
    /// Why this block is copied, when its verb is copy or copy-other.
    copy_reason: Option<super::CopyReason>,
}

fn classify_blocks(
    ready: &ReadyMerge,
    upl_prog: &ProgramView,
    facts: &BuildFacts<'_>,
    sides: &Sides,
) -> Result<Classified, Failure> {
    let lookup = Lookup::new(upl_prog, sides);
    let mut out = Classified {
        files_text: BTreeMap::new(),
        inputs: Vec::new(),
        stems: BTreeMap::new(),
        verbs: BTreeMap::new(),
        copy_reasons: BTreeMap::new(),
        drops: Vec::new(),
        warnings: Vec::new(),
    };
    for entry in ready.reconciled().entries() {
        let name = entry.name();
        let decision = decide(name, entry.kind(), ready, upl_prog, facts, &lookup)?;
        out.verbs.insert(name.to_owned(), decision.verb);
        if let Some(reason) = &decision.copy_reason {
            out.copy_reasons.insert(name.to_owned(), reason.clone());
        }
        if let Some(fb) = &decision.fb {
            out.warnings.push(follows_note(name, fb, decision.verb));
        }
        add_input(&mut out, name, &decision, &lookup, upl_prog, &facts.lifted)?;
    }
    Ok(out)
}

fn decide(
    name: &str,
    kind: Kind,
    ready: &ReadyMerge,
    upl_prog: &ProgramView,
    facts: &BuildFacts<'_>,
    lookup: &Lookup<'_>,
) -> Result<Decision, Failure> {
    let decided = ready.choice(name)?;
    // An instance DB compiles against its FB's declaration: with the FB
    // taken from the upload, the offline declaration's names are not the
    // FB's (pair 3 with drops: every such merged DB wrote no block). The
    // DB follows its FB, with the upload's values a merged DB has anyway.
    let fb = (decided == MergeChoice::MergedDb)
        .then(|| upload_fb_of(name, upl_prog, ready))
        .flatten();
    let choice = match fb {
        Some(_) => MergeChoice::Upload,
        None => decided,
    };
    let uncompilable = match choice {
        MergeChoice::MergedDb => {
            uncompilable_merged_db(name, &lookup.off_by_name, &lookup.upl_raw, lookup.off_texts)?
        }
        _ => Vec::new(),
    };
    let compilable = match choice {
        MergeChoice::MergedDb => uncompilable.is_empty(),
        MergeChoice::Upload => lookup.upl_by_name.get(name).is_some_and(|(e, t)| {
            t.is_ok()
                && (e.kind == BlockType::Udt || e.db_from_source())
                && (facts.uncompilable)(name).is_empty()
                && !is_of_copied_fb(e, upl_prog, &facts.lifted, ready)
        }),
        _ => false,
    };
    let verb = decide_action(
        kind,
        choice,
        facts.lifted.contains_key(name),
        compilable,
        true,
    );
    let copy_reason = match verb {
        OrderVerb::Copy => Some(super::CopyReason::new(
            "offline project kept",
            "kept from the offline project (merge choice offline)",
        )),
        OrderVerb::CopyOther => Some(decision_copy_reason(
            name,
            &uncompilable,
            upl_prog,
            facts,
            lookup,
            ready,
        )),
        _ => None,
    };
    Ok(Decision {
        verb,
        choice,
        fb,
        uncompilable,
        copy_reason,
    })
}

fn decision_copy_reason(
    name: &str,
    uncompilable: &[String],
    upl_prog: &ProgramView,
    facts: &BuildFacts<'_>,
    lookup: &Lookup<'_>,
    ready: &ReadyMerge,
) -> super::CopyReason {
    let language = |language: Language| match language {
        Language::Other(n) => format!("language {n}"),
        other => crate::project::verify::equivalence::language(other),
    };
    if !uncompilable.is_empty() {
        return super::CopyReason::new(
            "DB values not reproducible",
            format!("DB values not reproducible: {}", uncompilable.join(", ")),
        );
    }
    let Some((entry, text)) = lookup.upl_by_name.get(name) else {
        return super::CopyReason::new("not in upload", "not in the upload project");
    };
    if let Err(why) = text {
        let key = match why.contains("value paths not in the declaration") {
            true => "DB source not written (value paths not in declaration)",
            false => "source not written",
        };
        return super::CopyReason::new(key, format!("source not written ({why})"));
    }
    if entry.kind == BlockType::Db && !entry.db_from_source() {
        let lang = language(entry.language);
        return super::CopyReason::new(
            format!("DB not written from source ({lang})"),
            format!("DB not written from source ({lang})"),
        );
    }
    if entry.kind == BlockType::Db {
        let values = (facts.uncompilable)(name);
        if !values.is_empty() {
            return super::CopyReason::new(
                "DB values not reproducible",
                format!("DB values not reproducible: {}", values.join(", ")),
            );
        }
        if is_of_copied_fb(entry, upl_prog, &facts.lifted, ready) {
            let fb = u16::try_from(entry.number)
                .ok()
                .and_then(|db| upl_prog.instance_fb(db))
                .map_or_else(|| "its FB".to_owned(), |n| format!("FB{n}"));
            return super::CopyReason::new(
                "instance DB of copied FB",
                format!("instance DB of copied FB {fb} (the FB is copied as it is)"),
            );
        }
    }
    if entry.liftable() {
        if entry.language == Language::Scl {
            if let Some(refusal) = facts.refusals.get(name) {
                return super::CopyReason::new(
                    refusal.key.clone(),
                    format!("{}: {}", refusal.key, refusal.detail),
                );
            }
            return super::CopyReason::new(
                "SCL the lifter does not lift",
                "SCL the lifter does not lift",
            );
        }
        let lang = language(entry.language);
        return super::CopyReason::new(
            format!("not SCL ({lang})"),
            format!("not SCL ({lang}), copied as it is"),
        );
    }
    let kind = entry.kind.as_str();
    super::CopyReason::new(
        format!("not a source block ({kind})"),
        format!("{kind} is not a block the build writes from a source"),
    )
}

fn follows_note(name: &str, fb: &str, verb: OrderVerb) -> String {
    match verb {
        OrderVerb::Awl => format!(
            "note\t{name}: instance DB of {fb}, which is taken from the upload: \
             written from the upload's source, under the FB's names"
        ),
        _ => format!(
            "note\t{name}: instance DB of {fb}, which is taken from the upload: \
             copied from the upload ({COPY_OTHER})"
        ),
    }
}

/// The input of block `name` as `decision` has it, with its source file.
fn add_input(
    out: &mut Classified,
    name: &str,
    decision: &Decision,
    lookup: &Lookup<'_>,
    upl_prog: &ProgramView,
    lifted: &BTreeMap<String, sclbench_lift::Block>,
) -> Result<(), Failure> {
    let stem_of = |e: &BlockEntry| block_stem(e, upl_prog.block_symbol(e).as_deref());
    let source = match decision.verb {
        OrderVerb::Copy => None,
        OrderVerb::CopyOther => {
            if !decision.uncompilable.is_empty() {
                out.warnings.push(format!(
                    "warning\t{name}: uncompilable DB values ({}), falling back to {COPY_OTHER}",
                    decision.uncompilable.join(", ")
                ));
            }
            if decision.choice == MergeChoice::Upload
                && let Some((_, Err(why))) = lookup.upl_by_name.get(name)
            {
                out.warnings.push(format!(
                    "warning\t{name}: source not written ({why}), falling back to {COPY_OTHER}"
                ));
            }
            out.inputs.push(Input {
                block: name.to_owned(),
                file: None,
                needs: copied_needs(name, lookup, upl_prog),
            });
            return Ok(());
        }
        OrderVerb::Drop => {
            out.drops.push(name.to_owned());
            return Ok(());
        }
        OrderVerb::Scl => {
            let Some(block) = lifted.get(name) else {
                return Ok(());
            };
            let stem = (lookup.upl_by_name.get(name))
                .map(|(e, _)| stem_of(e))
                .unwrap_or_else(|| name.to_ascii_lowercase());
            out.stems.insert(name.to_owned(), stem.clone());
            Some((
                format!("{stem}.scl"),
                scl_source(block, upl_prog.header(name)),
            ))
        }
        OrderVerb::Awl if decision.choice == MergeChoice::MergedDb => {
            let text =
                render_merged_db(name, &lookup.off_by_name, &lookup.upl_raw, lookup.off_texts)?;
            Some((format!("{}.awl", name.to_ascii_lowercase()), text))
        }
        OrderVerb::Awl => match lookup.upl_by_name.get(name) {
            Some((e, Ok(text))) => Some((format!("{}.awl", stem_of(e)), text.clone())),
            _ => return Ok(()),
        },
        OrderVerb::Generate | OrderVerb::GenerateOther | OrderVerb::Library => return Ok(()),
    };
    let input = match source {
        None => Input {
            block: name.to_owned(),
            file: None,
            needs: BTreeSet::new(),
        },
        Some((file, text)) => {
            let needs = named_blocks(&text, &lookup.symbols);
            out.files_text.insert(file.clone(), wrap::crlf(&text));
            Input {
                block: name.to_owned(),
                file: Some(file),
                needs,
            }
        }
    };
    out.inputs.push(input);
    Ok(())
}

/// What a block copied from the upload names: the FBs it holds as
/// multi-instances need their declarations too once it is generated.
fn copied_needs(name: &str, lookup: &Lookup<'_>, upl_prog: &ProgramView) -> BTreeSet<String> {
    let mut needs = match lookup.upl_by_name.get(name) {
        Some((_, Ok(text))) => named_blocks(text, &lookup.symbols),
        _ => BTreeSet::new(),
    };
    if let Some(number) = name.strip_prefix("FB").and_then(|n| n.parse().ok()) {
        needs.retain(|need| !upl_prog.instance_of(need, number));
    }
    needs
}

fn apply_generate_other(
    cls: &mut Classified,
    upl_prog: &ProgramView,
    declared: &BTreeSet<String>,
    facts: &BuildFacts<'_>,
) {
    for block in collect_generate_other(&cls.inputs, &cls.verbs, upl_prog, declared) {
        cls.verbs.insert(block.clone(), OrderVerb::GenerateOther);
        if let Ok(decls) = (facts.declarations)(&block) {
            cls.files_text.insert(
                format!("{DECLARATIONS}/{block}.txt"),
                wrap::crlf(&decls.text),
            );
            if decls.library_names {
                cls.files_text.insert(
                    format!("{DECLARATIONS}/{block}.lib"),
                    "library names\r\n".to_owned(),
                );
            }
        }
        let Some(returns) = (facts.fc_return_held)(&block) else {
            continue;
        };
        (cls.warnings).extend(returns.note(&block).map(|note| format!("warning\t{note}")));
        if let Some(ty) = returns.header() {
            (cls.files_text).insert(format!("{DECLARATIONS}/{block}.ret"), ty);
        }
        // the header names the UDT, which compiles first
        if let (Some(udt), Some(input)) = (
            returns.udt(),
            cls.inputs.iter_mut().find(|i| i.block == block),
        ) {
            input.needs.insert(format!("UDT{udt}"));
        }
    }
}

/// The instance DBs of `generate-other` FBs that a compiled source names,
/// kept as a project holds them: compiled from the upload's source after
/// the FB, their original put back at the end (`original`). An FB compiled
/// from its generated source no longer matches the DB the project holds,
/// and a source naming the DB before the FB is compiled finds no declaration
/// (pair 3 with drops: "Non-existent function block or missing instance
/// declaration" at a member of such a DB; upload gate upg8 for the dialog
/// a stale DB raises). The blocks to put back.
fn compile_instances_of_generated(
    cls: &mut Classified,
    upl_prog: &ProgramView,
) -> BTreeSet<String> {
    let named: BTreeSet<String> = (cls.inputs.iter())
        .filter(|i| i.file.is_some())
        .flat_map(|i| i.needs.iter().cloned())
        .collect();
    let symbols = upl_prog.blocks_by_symbol();
    let texts: BTreeMap<String, (&BlockEntry, Result<String, String>)> =
        (upl_prog.texts().into_iter())
            .map(|(e, t)| (e.name.clone(), (e, t)))
            .collect();
    let mut put_back = BTreeSet::new();
    for input in cls.inputs.iter_mut().filter(|i| i.file.is_none()) {
        let Some(fb) = generated_fb_of(&input.block, &cls.verbs, upl_prog) else {
            continue;
        };
        if !named.contains(&input.block) {
            continue;
        }
        let Some((entry, Ok(text))) = texts.get(&input.block) else {
            cls.warnings.push(format!(
                "warning\t{}: instance DB of {fb} ({GENERATE_OTHER}) without a source: \
                 the sources naming it may not compile",
                input.block
            ));
            continue;
        };
        let file = format!(
            "{}.awl",
            block_stem(entry, upl_prog.block_symbol(entry).as_deref())
        );
        let mut needs = named_blocks(text, &symbols);
        needs.insert(fb.clone());
        cls.files_text.insert(file.clone(), wrap::crlf(text));
        input.file = Some(file);
        input.needs = needs;
        put_back.insert(input.block.clone());
        cls.warnings.push(format!(
            "note\t{}: instance DB of {fb} ({GENERATE_OTHER}): compiled from its source after \
             the FB for the sources naming it, the original put back",
            input.block
        ));
    }
    put_back
}

/// The FB of instance DB `block` when the build generates that FB.
fn generated_fb_of(
    block: &str,
    verbs: &BTreeMap<String, OrderVerb>,
    upl_prog: &ProgramView,
) -> Option<String> {
    let db = block.strip_prefix("DB")?.parse().ok()?;
    let fb = format!("FB{}", upl_prog.instance_fb(db)?);
    (verbs.get(&fb) == Some(&OrderVerb::GenerateOther)).then_some(fb)
}

struct OrderCtx<'a> {
    inputs: &'a [Input],
    verbs: &'a BTreeMap<String, OrderVerb>,
    put_back: &'a BTreeSet<String>,
    drops: &'a [String],
    library: &'a BTreeSet<String>,
    lifted: &'a BTreeMap<String, sclbench_lift::Block>,
    stems: &'a BTreeMap<String, String>,
    symbols: &'a BTreeMap<String, String>,
    upl_prog: &'a ProgramView,
}

fn build_order_text(cx: &OrderCtx<'_>, files_text: &mut BTreeMap<String, String>) -> String {
    let (inputs, verbs, put_back, drops, library, lifted, stems, symbols, upl_prog) = (
        cx.inputs,
        cx.verbs,
        cx.put_back,
        cx.drops,
        cx.library,
        cx.lifted,
        cx.stems,
        cx.symbols,
        cx.upl_prog,
    );
    let (order, cycles) = compile_order(inputs);
    let compiled = |b: &str| inputs.iter().any(|i| i.block == b && i.file.is_some());
    let cycles: Vec<_> = cycles.into_iter().filter(|c| compiled(&c.block)).collect();
    let fb_of = |db: &str| {
        let fb = upl_prog.instance_fb(db.strip_prefix("DB")?.parse().ok()?)?;
        Some(format!("FB{fb}"))
    };
    let stubs: BTreeMap<String, Stub> = cycles
        .iter()
        .filter_map(|c| match c.names.starts_with("DB") {
            true => fb_of(&c.names),
            false => Some(c.names.clone()),
        })
        .filter_map(|fb| {
            let text = stub_source(lifted.get(&fb)?);
            let stub = Stub {
                file: format!("{}_decl.scl", stems.get(&fb)?),
                needs: named_blocks(&text, symbols),
                block: fb.clone(),
            };
            files_text.insert(stub.file.clone(), wrap::crlf(&text));
            Some((fb, stub))
        })
        .collect();
    let broken = break_cycles(&order, cycles, &stubs, fb_of);
    let order = grouped(broken.order, |input| {
        input
            .file
            .as_deref()
            .and_then(|f| f.rsplit_once('.'))
            .map(|(_, ext)| ext.to_ascii_lowercase())
    });

    let mut out =
        format!("{MERGED_MARK}: verbs copy, copy-other, generate-other, library, drop\r\n");
    for lib in library {
        out += &format!("{lib}\t{LIBRARY}\r\n");
    }
    for input in &order {
        let verb = verbs.get(&input.block).copied().unwrap_or(OrderVerb::Copy);
        // a kept instance DB compiled for the sources naming it has a file too
        let how = match (input.file.as_deref(), verb) {
            (Some(file), _) => file,
            (None, OrderVerb::Scl | OrderVerb::Awl) => COPY,
            (None, other) => other.label(),
        };
        match put_back.contains(&input.block) && input.file.is_some() {
            true => out += &format!("{}\t{how}\t{PUT_BACK}\r\n", input.block),
            false => out += &format!("{}\t{how}\r\n", input.block),
        }
    }
    for d in drops {
        out += &format!("{d}\t{DROP}\r\n");
    }
    out
}

fn count_verbs(verbs: &BTreeMap<String, OrderVerb>, library: usize) -> BTreeMap<OrderVerb, usize> {
    let mut counts = BTreeMap::new();
    for &verb in verbs.values() {
        *counts.entry(verb).or_default() += 1;
    }
    if library > 0 {
        counts.insert(OrderVerb::Library, library);
    }
    counts
}

fn is_of_copied_fb(
    entry: &BlockEntry,
    upl_prog: &ProgramView,
    lifted: &BTreeMap<String, sclbench_lift::Block>,
    ready: &ReadyMerge,
) -> bool {
    entry.kind == BlockType::Db
        && u16::try_from(entry.number)
            .ok()
            .and_then(|db| upl_prog.instance_fb(db))
            .is_some_and(|fb| {
                let fb_name = format!("FB{fb}");
                ready.choice(&fb_name).ok() == Some(MergeChoice::Upload)
                    && !lifted.contains_key(&fb_name)
            })
}

fn uncompilable_merged_db(
    name: &str,
    off_by_name: &BTreeMap<String, &Block>,
    upl_raw: &BTreeMap<String, &Block>,
    off_texts: &BTreeMap<String, String>,
) -> Result<Vec<String>, Failure> {
    let off_b = off_by_name
        .get(name)
        .ok_or_else(|| Failure::input(format!("{name}: missing in offline project")))?;
    let off_code = code_subblock(off_b)
        .ok_or_else(|| Failure::input(format!("{name}: missing offline code subblock")))?;
    let upl_b = upl_raw
        .get(name)
        .ok_or_else(|| Failure::input(format!("{name}: missing in upload project")))?;
    let upl_code = code_subblock(upl_b)
        .ok_or_else(|| Failure::input(format!("{name}: missing upload code subblock")))?;
    let mut paths = sclbench_mc7::db_uncompilable(&off_code.interface, &upl_code.code);
    if let Err(missing) = merged_db_source(name, off_by_name, upl_raw, off_texts)? {
        for path in missing {
            let line = format!("value path not in declaration: {path}");
            if !paths.contains(&line) {
                paths.push(line);
            }
        }
    }
    Ok(paths)
}

fn merged_db_source(
    name: &str,
    off_by_name: &BTreeMap<String, &Block>,
    upl_raw: &BTreeMap<String, &Block>,
    off_texts: &BTreeMap<String, String>,
) -> Result<Result<String, Vec<String>>, Failure> {
    let off_b = off_by_name
        .get(name)
        .ok_or_else(|| Failure::input(format!("{name}: missing in offline project")))?;
    let off_code = code_subblock(off_b)
        .ok_or_else(|| Failure::input(format!("{name}: missing offline code subblock")))?;
    let upl_b = upl_raw
        .get(name)
        .ok_or_else(|| Failure::input(format!("{name}: missing in upload project")))?;
    let upl_code = code_subblock(upl_b)
        .ok_or_else(|| Failure::input(format!("{name}: missing upload code subblock")))?;
    let mut merged = off_code.clone();
    merged.code = upl_code.code.clone();
    Ok(db_source::render_checked(
        off_b,
        &merged,
        off_texts,
        &InstanceNames::default(),
        true,
    ))
}

fn render_merged_db(
    name: &str,
    off_by_name: &BTreeMap<String, &Block>,
    upl_raw: &BTreeMap<String, &Block>,
    off_texts: &BTreeMap<String, String>,
) -> Result<String, Failure> {
    match merged_db_source(name, off_by_name, upl_raw, off_texts)? {
        Ok(source) => Ok(source),
        Err(missing) => Err(Failure::input(format!(
            "{name}: DB source not written, value paths not in the declaration: {}",
            missing.join(", ")
        ))),
    }
}

/// The blocks copied from the upload whose declaration a source needs: an
/// FC it calls, an FB it declares as a multi-instance or whose instance DB
/// it names, and the FBs such an FB holds as multi-instances in turn (pair 3
/// with drops: a multi-instance of a generated FB that holds a copied one
/// gave "Non-existent function block or missing instance declaration").
/// `declared`: the blocks the upload holds with their declaration.
fn collect_generate_other(
    inputs: &[Input],
    verbs: &BTreeMap<String, OrderVerb>,
    upl_prog: &ProgramView,
    declared: &BTreeSet<String>,
) -> BTreeSet<String> {
    let copied: BTreeMap<&str, &Input> = (inputs.iter())
        .filter(|i| verbs.get(&i.block) == Some(&OrderVerb::CopyOther))
        .map(|i| (i.block.as_str(), i))
        .collect();
    let fb_of = |block: &String| match block.strip_prefix("DB") {
        Some(db) => db
            .parse()
            .ok()
            .and_then(|n| upl_prog.instance_fb(n))
            .map(|fb| format!("FB{fb}")),
        None => Some(block.clone()),
    };
    let mut todo: Vec<String> = (inputs.iter())
        .filter(|i| i.file.is_some())
        .flat_map(|i| &i.needs)
        .filter_map(fb_of)
        .collect();
    let mut found = BTreeSet::new();
    while let Some(block) = todo.pop() {
        let Some(input) = copied.get(block.as_str()) else {
            continue;
        };
        let code = block.starts_with("FC") || block.starts_with("FB");
        if !code || declared.contains(&block) || !found.insert(block.clone()) {
            continue;
        }
        if block.starts_with("FB") {
            todo.extend(input.needs.iter().filter(|n| n.starts_with("FB")).cloned());
        }
    }
    found
}

/// The FB of instance DB `name` when the merge takes that FB from the upload.
fn upload_fb_of(name: &str, upl_prog: &ProgramView, ready: &ReadyMerge) -> Option<String> {
    let db = name.strip_prefix("DB")?.parse().ok()?;
    let fb = format!("FB{}", upl_prog.instance_fb(db)?);
    (ready.choice(&fb).ok() == Some(MergeChoice::Upload)).then_some(fb)
}

/// The rows of the merged symbol table: the offline table's, then the
/// layer's names of the blocks taken from the upload and of addresses
/// (typed as the layer types them), then the upload's own; a name the
/// offline table holds already is a clash, and offline wins.
fn merge_symbols<'a>(
    off_table: &'a SymbolTable,
    upl_table: &'a SymbolTable,
    upload_types: &BTreeMap<String, String>,
    layer: impl Iterator<Item = LayerSymbol<'a>>,
    upload_chosen: &BTreeSet<String>,
    instance_fb: impl Fn(u16) -> Option<u16>,
) -> (Vec<TableRow>, Vec<String>) {
    let mut rows = Vec::new();
    let mut clashes = Vec::new();
    let mut seen_keys = BTreeSet::new();
    let mut seen_names = BTreeSet::new();
    let row_key = |address: &str| address_block_key(address).or_else(|| symbol_key(address));
    let upload_type =
        |address: &str| address_block_key(address).and_then(|key| upload_types.get(&key).cloned());

    for row in off_table.each_row() {
        if let Some(k) = row_key(&row.address) {
            seen_keys.insert(k);
        }
        seen_names.insert(row.name.to_ascii_lowercase());
        let mut row = row.clone();
        // The donor gives the name and comment; the upload block gives the type.
        if let Some(ty) = upload_type(&row.address) {
            row.data_type = ty;
        }
        rows.push(row);
    }

    for LayerSymbol {
        key,
        name,
        data_type,
    } in layer
    {
        let is_block = address_block_key(key).is_some();
        if is_block {
            let bname = key.replace(' ', "");
            if !upload_chosen.contains(&bname) {
                continue;
            }
        }
        if seen_keys.contains(key) {
            continue;
        }
        if seen_names.contains(&name.to_ascii_lowercase()) {
            clashes.push(format!("clash\tsymbol {key} ({name}) clashes with offline"));
            continue;
        }
        if let Some(mut row) = layer_row(key, name, &instance_fb) {
            if let Some(ty) = upload_type(key) {
                row.data_type = ty;
            } else if let Some(ty) = data_type.filter(|_| !is_block) {
                row.data_type = ty.to_owned();
            }
            seen_keys.insert(key.to_owned());
            seen_names.insert(name.to_ascii_lowercase());
            rows.push(row);
        }
    }

    for row in upl_table.each_row() {
        let Some(key) = row_key(&row.address) else {
            continue;
        };
        if seen_keys.contains(&key) {
            continue;
        }
        if seen_names.contains(&row.name.to_ascii_lowercase()) {
            clashes.push(format!(
                "clash\tsymbol {key} ({}) clashes with offline; offline wins",
                row.name
            ));
            continue;
        }
        seen_keys.insert(key);
        seen_names.insert(row.name.to_ascii_lowercase());
        let mut row = row.clone();
        if let Some(ty) = upload_type(&row.address) {
            row.data_type = ty;
        }
        rows.push(row);
    }

    (rows, clashes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::names::{Names, SYMBOLS};
    use sclbench_db::{NameRow, NameSource, NameStatus, VarRef};

    fn input(block: &str, file: bool, needs: &[&str]) -> Input {
        Input {
            block: block.to_owned(),
            file: file.then(|| format!("{}.scl", block.to_lowercase())),
            needs: needs.iter().map(|n| (*n).to_owned()).collect(),
        }
    }

    /// A lifted FB1 declares a copied FB2 that holds a copied FB3: both need
    /// their declarations generated; an FC a copied FB calls does not, nor a
    /// block the upload holds with its declaration, nor one compiled anyway.
    #[test]
    fn generate_other_follows_the_multi_instances_of_copied_fbs() {
        let inputs = [
            input("FB1", true, &["FB2", "FC9", "FB5", "FB8"]),
            input("FB2", false, &["FB3", "FC4"]),
            input("FB3", false, &[]),
            input("FC4", false, &[]),
            input("FB5", false, &["FB6"]),
            input("FB6", false, &[]),
            input("FB8", true, &[]),
            input("FC9", false, &["FB7"]),
            input("FB7", false, &[]),
        ];
        let verbs: BTreeMap<String, OrderVerb> = (inputs.iter())
            .map(|i| {
                let verb = match i.file {
                    Some(_) => OrderVerb::Scl,
                    None => OrderVerb::CopyOther,
                };
                (i.block.clone(), verb)
            })
            .collect();
        let view = ProgramView::of_blocks(Vec::new(), Names::default());
        let declared = BTreeSet::from(["FB5".to_owned()]);
        let found = collect_generate_other(&inputs, &verbs, &view, &declared);
        let want: BTreeSet<String> = ["FB2", "FB3", "FC9"].map(String::from).into();
        assert_eq!(found, want);
    }

    /// The merged table: offline rows first, a layer's address typed as the
    /// layer types it, a block's layer name only for a block taken from the
    /// upload, an upload row only where offline has neither key nor name.
    #[test]
    fn merged_symbols_keep_offline_and_type_the_layer_rows() {
        let row = |name: &str, address: &str, ty: &str| TableRow {
            name: name.to_owned(),
            address: address.to_owned(),
            data_type: ty.to_owned(),
            comment: String::new(),
        };
        let off = SymbolTable::of_rows([row("Interval", "MW    270", "INT")]);
        let upl = SymbolTable::of_rows([
            row("Upload_word", "MW    270", "WORD"),
            row("Interval", "MW    272", "WORD"),
            row("Spare", "MW    274", "WORD"),
        ]);
        let named = |block: &str, var: &str, name: &str, ty: &str| NameRow {
            id: 1,
            var: VarRef {
                program: "p".into(),
                block: block.into(),
                var: var.into(),
            },
            name: name.into(),
            comment: String::new(),
            why: String::new(),
            source: NameSource::User,
            status: NameStatus::Accepted,
            data_type: ty.into(),
            superseded_by: None,
            at: String::new(),
        };
        let layer = Names::of_rows(
            &[
                named(SYMBOLS, "MW 276", "Counter", "INT"),
                named(SYMBOLS, "FC 3", "Taken", ""),
                named(SYMBOLS, "FC 4", "Kept_offline", ""),
            ],
            "p",
            &[NameStatus::Accepted],
        );
        let chosen = BTreeSet::from(["FC3".to_owned()]);
        let (rows, clashes) = merge_symbols(
            &off,
            &upl,
            &BTreeMap::new(),
            layer.layer_symbols(),
            &chosen,
            |_| None,
        );
        let got: Vec<(&str, &str)> = (rows.iter())
            .map(|r| (r.name.as_str(), r.data_type.trim()))
            .collect();
        assert_eq!(
            got,
            [
                ("Interval", "INT"),
                ("Taken", "FC      3"),
                ("Counter", "INT"),
                ("Spare", "WORD"),
            ]
        );
        assert_eq!(clashes.len(), 1, "{clashes:?}");
    }

    /// The merged table: a block's symbol type follows the upload block
    /// (global DB, instance DB of FB or SFB, DB of a UDT, FB, FC, SFC, SFB,
    /// OB, UDT, VAT), while the donor keeps its name and comment; a symbol
    /// whose block the upload lacks keeps the donor's type.
    #[test]
    fn merged_symbols_type_blocks_as_the_upload_has_them() {
        use sclbench_s7p::{Block, Language as L, Subblock, SubblockKind};
        let sub = |kind: SubblockKind, interface: &[u8]| Subblock {
            attributes: 0,

            password: 0,
            kind,
            instance_access: None,
            language: L::Stl,
            extra: Vec::new(),
            lengths: [0; 3],
            local_data_length: 0,
            timestamp1: Vec::new(),
            timestamp2: Vec::new(),
            author: Vec::new(),
            family: Vec::new(),
            name: Vec::new(),
            version: Vec::new(),
            code: Vec::new(),
            interface: interface.to_vec(),
        };
        let block = |kind: BlockType, number: u32, interface: &[u8]| Block {
            problems: Vec::new(),
            id: String::new(),
            kind,
            number,
            language: L::Stl,
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks: vec![sub(
                match kind {
                    BlockType::Db => SubblockKind::DbData,
                    BlockType::Fb => SubblockKind::FbCode,
                    BlockType::Fc => SubblockKind::FcCode,
                    BlockType::Sfc => SubblockKind::SfcCode,
                    BlockType::Sfb => SubblockKind::SfbCode,
                    BlockType::Ob => SubblockKind::ObCode,
                    _ => SubblockKind::UdtText,
                },
                interface,
            )],
        };
        let upload = ProgramView::of_blocks(
            vec![
                block(BlockType::Db, 1, &[5, 0, 0]),
                block(BlockType::Db, 2, &[0x0a, 5, 0]),
                block(BlockType::Db, 3, &[0x0b, 12]),
                block(BlockType::Db, 4, &[0x0c, 82, 0]),
                block(BlockType::Fb, 6, &[]),
                block(BlockType::Fc, 7, &[]),
                block(BlockType::Sfc, 36, &[]),
                block(BlockType::Sfb, 13, &[]),
                block(BlockType::Ob, 1, &[]),
                block(BlockType::Udt, 82, &[]),
                block(BlockType::Vat, 40, &[]),
            ],
            Names::default(),
        );
        let types = upload.block_symbol_types();
        let row = |name: &str, address: &str, ty: &str, comment: &str| TableRow {
            name: name.to_owned(),
            address: address.to_owned(),
            data_type: ty.to_owned(),
            comment: comment.to_owned(),
        };
        let off = SymbolTable::of_rows([
            row("Donor_DB1", "DB        1", "FB 161", "kept"),
            row("Donor_DB2", "DB        2", "DB 9", "kept"),
            row("Donor_DB3", "DB        3", "DB 9", "kept"),
            row("Donor_DB4", "DB        4", "DB 9", "kept"),
            row("Donor_FB6", "FB        6", "FC 6", ""),
            row("Donor_FC7", "FC        7", "FB 7", ""),
            row("Donor_SFC36", "SFC      36", "DB 36", ""),
            row("Donor_SFB13", "SFB      13", "DB 13", ""),
            row("Donor_OB1", "OB        1", "DB 1", ""),
            row("Donor_UDT82", "UDT      82", "FB 82", ""),
            row("Donor_VAT40", "VAT      40", "DB 40", ""),
            row("Orphan", "DB        7", "FB 99", "no upload block"),
            row("Word", "MW       10", "INT", ""),
        ]);
        let upl = SymbolTable::of_rows([
            row("Upload_DB1", "DB        1", "DB 1", "not kept"),
            row("Upload_Word", "MW       10", "WORD", ""),
        ]);
        let (rows, clashes) = merge_symbols(
            &off,
            &upl,
            &types,
            std::iter::empty::<LayerSymbol<'_>>(),
            &BTreeSet::new(),
            |_| None,
        );
        let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let got: Vec<(&str, String, &str)> = (rows.iter())
            .map(|r| (r.name.as_str(), norm(&r.data_type), r.comment.as_str()))
            .collect();
        let want = [
            ("Donor_DB1", "DB 1", "kept"),
            ("Donor_DB2", "FB 5", "kept"),
            ("Donor_DB3", "SFB 12", "kept"),
            ("Donor_DB4", "UDT 82", "kept"),
            ("Donor_FB6", "FB 6", ""),
            ("Donor_FC7", "FC 7", ""),
            ("Donor_SFC36", "SFC 36", ""),
            ("Donor_SFB13", "SFB 13", ""),
            ("Donor_OB1", "OB 1", ""),
            ("Donor_UDT82", "UDT 82", ""),
            ("Donor_VAT40", "VAT 40", ""),
            ("Orphan", "FB 99", "no upload block"),
            ("Word", "INT", ""),
        ];
        let want: Vec<(&str, String, &str)> = want
            .into_iter()
            .map(|(name, ty, comment)| (name, ty.to_owned(), comment))
            .collect();
        assert_eq!(got, want);
        assert!(clashes.is_empty(), "{clashes:?}");
    }

    /// FB10 generated from the upload's declarations, its instance DB15 kept
    /// as the project holds it: a lifted FC7 naming DB15 compiles after DB15,
    /// which compiles from its source after FB10 and is put back; unnamed, the
    /// DB stays a copy.
    #[test]
    fn a_named_instance_db_of_a_generated_fb_compiles_after_it() {
        let view = ProgramView::of_blocks(super::super::tests::blocks(), Names::default());
        for (named, want_file) in [(true, true), (false, false)] {
            let needs: &[&str] = if named { &["DB15"] } else { &[] };
            let mut cls = Classified {
                files_text: BTreeMap::new(),
                inputs: vec![
                    input("FB10", false, &[]),
                    input("DB15", false, &[]),
                    input("FC7", true, needs),
                ],
                stems: BTreeMap::new(),
                verbs: BTreeMap::from([
                    ("FB10".to_owned(), OrderVerb::GenerateOther),
                    ("DB15".to_owned(), OrderVerb::Copy),
                    ("FC7".to_owned(), OrderVerb::Scl),
                ]),
                copy_reasons: BTreeMap::new(),
                drops: Vec::new(),
                warnings: Vec::new(),
            };
            let put_back = compile_instances_of_generated(&mut cls, &view);
            assert_eq!(put_back.contains("DB15"), want_file);
            assert_eq!(
                cls.inputs[1].file.is_some(),
                want_file,
                "{:?}",
                cls.warnings
            );
            if !want_file {
                continue;
            }
            assert!(cls.inputs[1].needs.contains("FB10"));
            let order = build_order_text(
                &OrderCtx {
                    inputs: &cls.inputs,
                    verbs: &cls.verbs,
                    put_back: &put_back,
                    drops: &[],
                    library: &BTreeSet::new(),
                    lifted: &BTreeMap::new(),
                    stems: &BTreeMap::new(),
                    symbols: &BTreeMap::new(),
                    upl_prog: &view,
                },
                &mut cls.files_text,
            );
            let lines: Vec<&str> = order.lines().skip(1).collect();
            let file = cls.inputs[1].file.clone().unwrap_or_default();
            assert_eq!(
                lines,
                [
                    "FB10\tgenerate-other",
                    &format!("DB15\t{file}\toriginal"),
                    "FC7\tfc7.scl",
                ]
            );
        }
    }

    #[test]
    fn decision_to_verb_table() {
        let cases: &[(Kind, MergeChoice, bool, bool, OrderVerb)] = &[
            (
                Kind::CodeEqual,
                MergeChoice::Offline,
                false,
                false,
                OrderVerb::Copy,
            ),
            (
                Kind::DbEqual,
                MergeChoice::Offline,
                false,
                false,
                OrderVerb::Copy,
            ),
            (
                Kind::UdtOffline,
                MergeChoice::Offline,
                false,
                false,
                OrderVerb::Copy,
            ),
            (
                Kind::DbValues,
                MergeChoice::MergedDb,
                false,
                true,
                OrderVerb::Awl,
            ),
            (
                Kind::DbValues,
                MergeChoice::MergedDb,
                false,
                false,
                OrderVerb::CopyOther,
            ),
            (
                Kind::OnlyOffline,
                MergeChoice::Drop,
                false,
                false,
                OrderVerb::Drop,
            ),
            (
                Kind::OnlyUpload,
                MergeChoice::Upload,
                true,
                false,
                OrderVerb::Scl,
            ),
            (
                Kind::OnlyUpload,
                MergeChoice::Upload,
                false,
                false,
                OrderVerb::CopyOther,
            ),
            (
                Kind::CodeDiffers,
                MergeChoice::Offline,
                true,
                false,
                OrderVerb::Copy,
            ),
            (
                Kind::CodeDiffers,
                MergeChoice::Upload,
                true,
                false,
                OrderVerb::Scl,
            ),
            (
                Kind::CodeDiffers,
                MergeChoice::Upload,
                false,
                false,
                OrderVerb::CopyOther,
            ),
            (
                Kind::DbLayout,
                MergeChoice::Upload,
                false,
                true,
                OrderVerb::Awl,
            ),
            (
                Kind::DbLayout,
                MergeChoice::Upload,
                false,
                false,
                OrderVerb::CopyOther,
            ),
        ];
        for &(kind, choice, lifts, compilable, want) in cases {
            assert_eq!(
                decide_action(kind, choice, lifts, compilable, true),
                want,
                "kind={kind:?} choice={choice:?} lifts={lifts} compilable={compilable}"
            );
        }
    }
}
