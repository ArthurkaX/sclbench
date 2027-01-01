//! `sclbench build`: the import sources of the recovered project for
//! STEP 7 (docs/DESIGN.md, Build). Per block folder, one source per block:
//! the lifted SCL of every FC and FB written in SCL that lifts, under the names of the
//! layer and with their comments; the sources of the DBs and UDTs as the
//! view shows them; the symbol table; and the order to compile them in.
//! Every file is cp1252 with CRLF line ends, as STEP 7 reads a source.

mod choose;
mod cycles;
mod declared;
mod feedback;
mod generated;
mod inflow;
pub mod merge;
pub(crate) mod order;
mod patch;
mod regenerate;
mod stale;
mod wrap;

use super::db::udt_layout::UdtLayouts;
use super::{
    rendered::{hash_of, io, names_mark, plcs, read_record},
    view::{BlockEntry, BuildFacts, Header, ProgramView, ProjectView},
};
use crate::{exit::Failure, text::ansi};
pub use declared::Stale;
use declared::calls;
use feedback::{Feedback, SentBack};
pub(crate) use generated::tia_tags_table;
pub use generated::{
    Candidate, GenerateOrder, Generated, Session, as_written, from_build, generated,
};

/// A source or metadata text as `build --target tia` writes it: cp1252 (or
/// cp1251 for a literal byte), CRLF, lines wrapped as STEP 7 needs.
pub(crate) fn tia_file_bytes(text: &str) -> (Vec<u8>, usize) {
    ansi(&wrap::crlf(text))
}
use order::{Cycle, Input};
pub(crate) use patch::IMPORT_RESULT;
use patch::PATCH;
use sclbench_db::{RunItem, RunKind, Verdict};
use sclbench_lift::Options;
use sclbench_s7p::BlockType;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

/// What a build wrote, with a hash of each file: a folder holding it is a
/// build and may be built over.
pub(super) const RECORD: &str = ".sclbench/build.toml";
/// The compile order in each program's folder.
pub const ORDER: &str = "order.txt";
pub(super) const SDF: &str = "Symbols.sdf";

/// What a build writes: STEP 7 import sources (the default) or TIA Portal
/// external sources.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Target {
    #[default]
    Step7,
    Tia,
}

/// What `sclbench build` is asked.
pub struct Ask<'a> {
    /// The target language: STEP 7 by default, or TIA Portal.
    pub target: Target,
    /// The build folder; `build/` beside the `.sclb` when none.
    pub out: Option<&'a Path>,
    /// Only this block folder.
    pub folder: Option<&'a str>,
    /// The proposals waiting taken as accepted.
    pub proposed: bool,
    /// The build imported before: `<plc>/patch.txt` compiles only what
    /// changed since it.
    pub patch: Option<&'a Path>,
    /// Write STL FCs and FBs that the build copies today as AWL sources.
    pub stl_sources: bool,
    /// Ignore the ledger's results for the STL sources (`--stl-sources`).
    pub retry_stl_sources: bool,
    /// Write the build when an edit changes what copied blocks were
    /// compiled against (refused otherwise).
    pub allow_stale_callers: bool,
}

/// Why a block is a copy: `key` groups the summary count, `text` is the
/// reason on its `copy` report line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CopyReason {
    pub key: String,
    pub text: String,
}

impl CopyReason {
    pub(super) fn new(key: impl Into<String>, text: impl Into<String>) -> Self {
        CopyReason {
            key: key.into(),
            text: text.into(),
        }
    }
}

/// A build written: what `run` prints and records, and what `chain` takes on.
pub struct Done {
    dir: PathBuf,
    store: Option<PathBuf>,
    args: String,
    report: Vec<String>,
    files: usize,
    summary: String,
    items: Vec<RunItem>,
}

impl Done {
    /// The build folder, holding a `<plc>/` folder per block folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The ledger's `args` of the build: its folder and options.
    pub fn args(&self) -> &str {
        &self.args
    }

    /// One line, for the ledger.
    pub fn summary(&self) -> &str {
        &self.summary
    }

    /// The lines `run` prints, the last one the folder and its file count.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = self.report.clone();
        lines.push(format!(
            "build\t{}\t{} files",
            self.dir.display(),
            self.files
        ));
        lines
    }

    /// The ledger's items, one per input.
    pub fn into_items(self) -> Vec<RunItem> {
        self.items
    }
}

/// `sclbench build`: writes the build, records it when the project is a
/// `.sclb` and prints its report.
pub fn run(path: &Path, ask: &Ask<'_>) -> Result<(), Failure> {
    let done = build(path, ask)?;
    let lines = done.lines();
    if let Some(store) = &done.store {
        // a build that writes is a build: its cycles and refused blocks are in its items
        crate::project::runs::record(
            store,
            RunKind::Build,
            &done.args,
            Verdict::Ok,
            &done.summary,
            done.items,
        )?;
    }
    for line in lines {
        outln!("{line}")?;
    }
    Ok(())
}

/// The ledger's results for the STL sources, unless `--retry-stl-sources`
/// asks the build to ignore them.
fn feedback_for(path: &Path, retry: bool) -> Result<Feedback, Failure> {
    match crate::project::is_store(path) && !retry {
        true => Feedback::read(path),
        false => Ok(Feedback::default()),
    }
}

/// Writes the build `ask` asks for and says what went into it; records nothing.
pub fn build(path: &Path, ask: &Ask<'_>) -> Result<Done, Failure> {
    if ask.target == Target::Tia && ask.patch.is_some() {
        return Err(Failure::input(
            "build refused: --target tia cannot be combined with --patch",
        ));
    }
    let dir = match ask.out {
        Some(dir) => dir.to_owned(),
        None => default_dir(path),
    };
    let previous = previous_build(&dir)?;
    let base = ask.patch.map(patch::Base::read).transpose()?;
    let path = &crate::project::platform::canonicalize(path).map_err(|e| io(path, e))?;
    let feedback = feedback_for(path, ask.retry_stl_sources)?;
    let Prepared {
        project,
        dropped,
        mut report,
        mut lifted,
    } = prepare(path, ask.folder, ask.proposed, ask.stl_sources)?;
    let edits = stored_edits(path)?;
    let keeps = stored_keeps(path)?;
    refuse_both(path, &edits, &keeps)?;
    verify_keeps(path, &project, &keeps)?;
    let mut files = BTreeMap::new();
    // proposals today's name checks refuse are not applied: said once each
    for line in &project.refused {
        eprintln!("skip\t{line}");
    }
    let mut items = Vec::new();
    let mut summaries = Vec::new();
    let mut stale = Vec::new();
    let mut call_refusals = Vec::new();
    let no_edits = Edits::new();
    let mut kept_paths = BTreeSet::new();
    // the CPU stands in the station's files, which the view does not keep
    let tia_project = (ask.target == Target::Tia)
        .then(|| crate::project::open_project(path).map_err(Failure::input))
        .transpose()?;
    for (plc, program) in chosen(&project, ask.folder)? {
        let program_keeps: BTreeSet<String> = keeps
            .get(program.id())
            .map(|decisions| decisions.keys().cloned().collect())
            .unwrap_or_default();
        kept_paths.extend(program_keeps.iter().map(|block| format!("{plc}/{block}")));
        let prepared = lifted.remove(program.id());
        let tia_lifted = (ask.target == Target::Tia).then(|| {
            let mut map = prepared
                .as_ref()
                .map(|prepared| prepared.lifted.clone())
                .unwrap_or_default();
            for (key, block) in &mut map {
                program.retype_block(key, block);
            }
            map
        });
        let built = build_with_feedback_lifted(
            program,
            edits.get(program.id()).unwrap_or(&no_edits),
            ask.stl_sources,
            &feedback,
            prepared,
            None,
            &program_keeps,
        );
        if let Some(lifted) = tia_lifted {
            let tia = generated::tia_build(&plc, tia_project.as_ref(), program, &built, &lifted)?;
            files.extend(tia.files);
            report.extend(tia.report);
            items.extend(built.items(&plc));
            summaries.push(format!(
                "{plc}: {} written, {} not written, {} noted",
                tia.written, tia.not_written, tia.noted
            ));
            continue;
        }
        for (block, count) in dropped.get(program.id()).into_iter().flatten() {
            report.push(format!(
                "names\t{plc}\t{block}\t{count} names left out: the block does not lift \
                 and is copied with its own"
            ));
        }
        report.extend(built.encode_files(&plc, &mut files));
        report.extend(built.report(&plc));
        stale.extend(built.stale_of(&plc));
        call_refusals.extend(built.call_refusal_lines(&plc));
        items.extend(built.items(&plc));
        summaries.push(built.summary());
        if let Some(base) = &base {
            let (text, lines) = built.patch(&plc, base, &files);
            files.insert(format!("{plc}/{PATCH}"), text);
            report.extend(lines);
        }
    }
    if !call_refusals.is_empty() {
        return Err(Failure::input(call_refusal(&call_refusals)));
    }
    if !stale.is_empty() && !ask.allow_stale_callers {
        return Err(Failure::input(stale_refusal(&stale)));
    }
    write_files(&dir, &previous, &files)?;
    write_record(
        &dir,
        path,
        ask.proposed,
        ask.stl_sources,
        &files,
        &kept_paths,
    )?;
    Ok(Done {
        args: run_args(ask, &dir),
        store: crate::project::is_store(path).then(|| path.clone()),
        dir,
        report,
        files: files.len(),
        summary: match (ask.patch.is_some(), project.refused.len()) {
            (true, 0) => format!(
                "patch of {}: {}",
                ask.patch
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                summaries.join("; ")
            ),
            (true, n) => format!(
                "patch of {}: {}; {n} proposals refused by the name checks, not applied",
                ask.patch
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                summaries.join("; ")
            ),
            (false, 0) => summaries.join("; "),
            (false, n) => format!(
                "{}; {n} proposals refused by the name checks, not applied",
                summaries.join("; ")
            ),
        },
        items,
    })
}

/// Why a build is refused when an edited source calls a parameter the
/// called block does not have, as this build compiles it.
fn call_refusal(refusals: &[String]) -> String {
    let mut lines = vec![
        "build refused, nothing written: a source calls a parameter the called block does not \
         have:"
            .to_owned(),
    ];
    lines.extend(refusals.iter().map(|r| format!("  {r}")));
    lines.join("\n")
}

/// Why a build is refused when an edit changes what copied blocks were
/// compiled against: the import copies them as the project holds them, so
/// they keep calling the old parameters, addressing the old members (STEP 7
/// shows a time stamp conflict at best). One line per edited block.
fn stale_refusal(stale: &[(String, declared::Stale)]) -> String {
    let mut lines = vec![
        "build refused, nothing written: an edit changes what copied blocks were compiled \
         against; the import takes them over as the project holds them:"
            .to_owned(),
    ];
    lines.extend((stale.iter()).map(|(plc, s)| {
        format!(
            "  {plc}\t{}\tcopied {} compiled against {}",
            s.block,
            s.copied.join(", "),
            s.against
        )
    }));
    lines.push(
        "Take the edit back (`sclbench edit PLANT BLOCK --revert`), keep the interface in it, or \
         build with --allow-stale-callers and change those blocks in STEP 7 after the import."
            .to_owned(),
    );
    lines.join("\n")
}

/// The edits in force of a store, by block folder and block: a project
/// folder holds none.
pub(super) type Edits = BTreeMap<String, sclbench_db::Edit>;

fn stored_edits(path: &Path) -> Result<BTreeMap<String, Edits>, Failure> {
    if !crate::project::is_store(path) {
        return Ok(BTreeMap::new());
    }
    let store = sclbench_db::Store::open(path).map_err(|e| Failure::input(e.to_string()))?;
    let mut by_folder: BTreeMap<String, Edits> = BTreeMap::new();
    for edit in store
        .edits(None, sclbench_db::Rows::InForce)
        .map_err(|e| Failure::input(e.to_string()))?
    {
        (by_folder.entry(edit.folder.clone()).or_default()).insert(edit.block.clone(), edit);
    }
    Ok(by_folder)
}

/// A store made before the keep/edit refusals held by the database can hold both an edit in
/// force and a kept original of a block. A build stops there, naming both ways out.
fn refuse_both(
    path: &Path,
    edits: &BTreeMap<String, Edits>,
    keeps: &BTreeMap<String, BTreeMap<String, sclbench_db::KeepDecision>>,
) -> Result<(), Failure> {
    let mut lines = Vec::new();
    for (folder, folder_edits) in edits {
        let Some(folder_keeps) = keeps
            .iter()
            .find_map(|(f, k)| f.eq_ignore_ascii_case(folder).then_some(k))
        else {
            continue;
        };
        for (block, edit) in folder_edits {
            if edit.text.is_none() {
                continue;
            }
            let Some(kept) = folder_keeps
                .iter()
                .find(|(b, _)| b.eq_ignore_ascii_case(block))
                .map(|(_, d)| d)
            else {
                continue;
            };
            lines.push(format!(
                "  {}: take the edit back with `sclbench edit {} {} --revert` or withdraw the keep \
                 with `sclbench keep-original {} {} --withdraw`",
                kept.block,
                path.display(),
                kept.block,
                path.display(),
                kept.block
            ));
        }
    }
    if lines.is_empty() {
        return Ok(());
    }
    Err(Failure::input(format!(
        "build stopped, nothing written: this project holds both an edit in force and a kept \
         original of a block (an older sclbench allowed it):\n{}",
        lines.join("\n")
    )))
}

/// The project as a build reads it, its programs made ready for sources.
struct Prepared {
    project: ProjectView,
    /// By program, the blocks copied as the project holds them whose names
    /// were left out, with how many.
    dropped: BTreeMap<String, Vec<(String, usize)>>,
    report: Vec<String>,
    /// By program, the lifted blocks and refusals its preparation read.
    lifted: BTreeMap<String, crate::project::view::PreparedLifted>,
}

/// Opens the project and readies the programs `folder` picks (all without
/// it) for sources, as `build` and `edit` both see them.
fn prepare(
    path: &Path,
    folder: Option<&str>,
    proposed: bool,
    stl_sources: bool,
) -> Result<Prepared, Failure> {
    let mut project = super::context::open(path, proposed)?;
    let mut dropped = BTreeMap::new();
    let mut report = Vec::new();
    let mut lifted = BTreeMap::new();
    // the names of a block copied as the project holds it would name what
    // its copy does not have; a STRUCT passed whole compiles with the
    // formal's member names only
    for program in (project.programs.iter_mut()).filter(|p| folder.is_none_or(|f| p.is_folder(f))) {
        let (left_out, lines, prepared_lifted) = program.prepare_for_build(stl_sources);
        dropped.insert(program.id().to_owned(), left_out);
        lifted.insert(program.id().to_owned(), prepared_lifted);
        report.extend(lines);
    }
    Ok(Prepared {
        project,
        dropped,
        report,
        lifted,
    })
}

/// The ledger's `args` of a build. A patch is said first, so a ledger line
/// tells at a glance whether the build compiled every source or only what
/// changed since the base.
fn run_args(ask: &Ask<'_>, dir: &Path) -> String {
    let patch = match ask.patch {
        Some(p) => format!("patch = {}", p.display()),
        None => "full".to_owned(),
    };
    let mut args = vec![patch, format!("out = {}", dir.display())];
    args.extend(ask.folder.map(|f| format!("folder = {f}")));
    if ask.target == Target::Tia {
        args.push("target = tia".to_owned());
    }
    args.extend(ask.proposed.then(|| "proposed".to_owned()));
    args.extend(ask.stl_sources.then(|| "stl-sources".to_owned()));
    args.extend(
        ask.retry_stl_sources
            .then(|| "retry-stl-sources".to_owned()),
    );
    args.join(", ")
}

/// The build folder a build run's ledger `args` names: `full, out = DIR,
/// folder = F, proposed` as [`run_args`] writes them (`patch = P` in place
/// of `full`), or the `out=DIR folder=F proposed patch=P` of ledgers
/// written before 12-02. DIR may hold spaces and commas: it ends where the
/// next known word begins.
pub fn recorded_out(args: &str) -> Option<PathBuf> {
    let (rest, ends): (&str, &[&str]) = match args.find(", out = ") {
        Some(at) => (
            &args[at + ", out = ".len()..],
            &[
                ", folder = ",
                ", proposed",
                ", stl-sources",
                ", retry-stl-sources",
            ],
        ),
        None => (
            args.strip_prefix("out=")?,
            &[
                " folder=",
                " patch=",
                " proposed",
                " stl-sources",
                " retry-stl-sources",
            ],
        ),
    };
    let end = ends
        .iter()
        .filter_map(|word| rest.find(word))
        .min()
        .unwrap_or(rest.len());
    Some(PathBuf::from(&rest[..end]))
}

/// `build/` beside a `.sclb`, inside a project folder.
fn default_dir(path: &Path) -> PathBuf {
    match crate::project::is_store(path) {
        true => path.parent().unwrap_or(Path::new(".")).join("build"),
        false => path.join("build"),
    }
}

/// Whether a build run's `args` names `stl-sources`.
fn args_has_stl_sources(args: &str) -> bool {
    args.split(|c: char| c == ',' || c.is_whitespace())
        .any(|word| word == "stl-sources")
}

/// How a `.sclb`'s last build was made: the run ledger says
/// `--stl-sources`, else the build folder beside it (or its record); a
/// project folder has no ledger, its build folder says.
pub(crate) fn default_stl_sources(path: &Path) -> bool {
    if crate::project::is_store(path)
        && let Ok(store) = sclbench_db::Store::open(path)
        && let Ok(runs) = store.runs()
        && let Some(run) = runs
            .iter()
            .find(|run| run.kind == sclbench_db::RunKind::Build)
    {
        return args_has_stl_sources(&run.args);
    }
    build_record_stl_sources(&default_dir(path)).unwrap_or(false)
}

/// Whether the build in `dir` was built with `--stl-sources`: the record's
/// `stl_sources` line, else an `order.txt` of the build naming an FC or FB
/// source that is AWL (a build before the record said so).
pub(crate) fn build_record_stl_sources(dir: &Path) -> Result<bool, Failure> {
    let record = dir.join(RECORD);
    let text = fs::read_to_string(&record).map_err(|e| io(&record, e))?;
    if let Some(value) = text
        .lines()
        .take_while(|line| line.trim() != "[files]")
        .find_map(|line| {
            line.strip_prefix("stl_sources")
                .and_then(|rest| rest.trim_start().strip_prefix("= "))
        })
    {
        return Ok(value.trim() == "true");
    }
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return Ok(false),
    };
    for entry in entries.flatten() {
        let order = entry.path().join(ORDER);
        let Ok(text) = fs::read_to_string(&order) else {
            continue;
        };
        if order_has_stl_source(&text) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether an `order.txt` compiles an FC or FB from an AWL source.
fn order_has_stl_source(order: &str) -> bool {
    order.lines().any(|line| {
        let mut words = line.split('\t').map(str::trim);
        let block = words.next().unwrap_or_default();
        let file = words.next().unwrap_or_default();
        (block.starts_with("FC") || block.starts_with("FB"))
            && !file.is_empty()
            && !matches!(file, COPY | LIBRARY | REGENERATE)
            && file.to_ascii_lowercase().ends_with(".awl")
    })
}

/// The programs to build with their folders: all, or the one `folder` names.
fn chosen<'p>(
    project: &'p ProjectView,
    folder: Option<&str>,
) -> Result<Vec<(String, &'p ProgramView)>, Failure> {
    let all = plcs(project);
    let Some(folder) = folder else {
        return Ok(all);
    };
    let one: Vec<_> = all
        .into_iter()
        .filter(|(_, program)| program.id().eq_ignore_ascii_case(folder))
        .collect();
    match one.is_empty() {
        true => Err(Failure::input(format!("folder {folder} not found"))),
        false => Ok(one),
    }
}

/// Blocks whose original the user keeps, by block folder and block.
fn stored_keeps(
    path: &Path,
) -> Result<BTreeMap<String, BTreeMap<String, sclbench_db::KeepDecision>>, Failure> {
    if !crate::project::is_store(path) {
        return Ok(BTreeMap::new());
    }
    let store = sclbench_db::Store::open(path).map_err(|e| Failure::input(e.to_string()))?;
    let mut out: BTreeMap<String, BTreeMap<String, sclbench_db::KeepDecision>> = BTreeMap::new();
    for decision in store
        .keep_decisions()
        .map_err(|e| Failure::input(e.to_string()))?
    {
        out.entry(decision.folder.clone())
            .or_default()
            .insert(decision.block.clone(), decision);
    }
    Ok(out)
}

/// Stops the build when a kept block's original in the `.sclb` no longer
/// has the hash stored with the keep, or the hash rule version changed.
fn verify_keeps(
    path: &Path,
    project: &crate::project::view::ProjectView,
    keeps: &BTreeMap<String, BTreeMap<String, sclbench_db::KeepDecision>>,
) -> Result<(), Failure> {
    for (folder, decisions) in keeps {
        let program = project
            .programs
            .iter()
            .find(|program| program.is_folder(folder))
            .ok_or_else(|| {
                Failure::input(format!(
                    "build stopped, nothing written: kept block folder {folder} is not in the project"
                ))
            })?;
        for (block, decision) in decisions {
            let now = program
                .block(block)
                .map(crate::project::verify::accept::content_hash);
            let Some(now) = now else {
                return Err(Failure::input(format!(
                    "build stopped, nothing written: {block} is kept but its original is no longer \
                     in the .sclb"
                )));
            };
            if decision.hash_version != crate::project::verify::accept::HASH_VERSION {
                return Err(Failure::input(format!(
                    "build stopped, nothing written: {block} was kept with another hash version \
                     ({}); keep it again with `sclbench keep-original {} {block}`",
                    decision.hash_version,
                    path.display()
                )));
            }
            if now != decision.content_hash {
                return Err(Failure::input(format!(
                    "build stopped, nothing written: {block}'s original no longer matches the hash \
                     you kept (kept {}, now {}); keep it again or withdraw the keep with \
                     `sclbench keep-original {} {block} --withdraw`",
                    decision.content_hash,
                    now,
                    path.display()
                )));
            }
        }
    }
    Ok(())
}

/// A program's folder of the build, and what went into it.
#[derive(Default)]
struct Built {
    /// By file name in the program's folder.
    files: BTreeMap<String, String>,
    /// The order the inputs compile in.
    order: Vec<Input>,
    lifted: usize,
    sources: usize,
    /// STL FCs and FBs written as AWL sources (`--stl-sources`).
    stl: usize,
    /// The blocks among them, whose build items carry their source hash.
    stl_blocks: BTreeSet<String>,
    /// The copied blocks the ledger sent back to copy.
    ledger_copies: Vec<SentBack>,
    /// Unchanged UDTs left as `copy` in `order.txt`: their generated file name
    /// and source text, kept so `sclbench edit` can still inspect and edit them.
    unchanged_udt_sources: BTreeMap<String, (String, String)>,
    copied: usize,
    /// The SCL blocks the lifter refuses, copied instead.
    refused: Vec<String>,
    /// Blocks whose original the user keeps: copied, or generated when SCL names them.
    kept: BTreeSet<String>,
    /// Why each copied block is copied, by block name: the reason that
    /// decided it (one per block).
    copy_reasons: BTreeMap<String, CopyReason>,
    /// Blocks copied because their interface record was compiled before a
    /// UDT changed, whose instance DBs are copied before copied-FB parts.
    stale_copies: BTreeSet<String>,
    cycles: Vec<Cycle>,
    /// The FBs compiled first from their declarations, by the cycle each breaks.
    stubs: Vec<(Cycle, String)>,
    /// The copied FCs and FBs without their declaration that a source names:
    /// compiled from the source STEP 7 generates for them before it.
    regenerated: BTreeSet<String>,
    /// The instance DBs of those FBs: compiled from source after the FB,
    /// the original put back with the FB's.
    put_back: BTreeSet<String>,
    /// The SFCs and SFBs a source names that the program lacks: taken from
    /// STEP 7's Standard Library first.
    library: BTreeSet<String>,
    /// The synthesized and layout-restored UDTs the original project lacks:
    /// compiled for their users, then dropped after every compile.
    drops: BTreeSet<String>,
    /// UDTs written from a DB's layout, and the DBs that could not share one.
    udt_notes: Vec<String>,
    /// The DB values a source cannot give back.
    value_notes: Vec<String>,
    /// Copied blocks whose declaration parts the build still writes from
    /// source: both blocks and why it is not copied.
    stamp_notes: Vec<String>,
    /// The blocks built from the user's source (`sclbench edit`), by the
    /// edit's id.
    edited: BTreeMap<String, i64>,
    /// What the report says of the edits.
    edit_notes: Vec<String>,
    /// The copied blocks compiled against declarations an edit changes, by
    /// the block whose declarations ([`declared::Interfaces::stale`]):
    /// `build` refuses without `--allow-stale-callers`.
    stale: Vec<declared::Stale>,
    /// Edited sources naming a parameter the called block does not have
    /// ([`calls::validate_edited`]).
    call_refusals: Vec<calls::CallRefusal>,
}

impl Built {
    /// The program's input blocks in the build's order, for `--target tia`.
    fn tia_order_names(&self) -> Vec<String> {
        self.order.iter().map(|input| input.block.clone()).collect()
    }

    /// The stale callers, taken out of the build.
    fn into_stale(self) -> Vec<declared::Stale> {
        self.stale
    }

    /// Puts the files of the build into `files` under `plc/`, in the code
    /// page STEP 7 reads; a warning for each with characters it cannot hold.
    fn encode_files(&self, plc: &str, files: &mut BTreeMap<String, Vec<u8>>) -> Vec<String> {
        let mut warnings = Vec::new();
        for (name, text) in &self.files {
            let (bytes, missing) = ansi(text);
            if missing > 0 {
                warnings.push(format!(
                    "warning\t{plc}/{name}\t{missing} characters neither cp1252 nor cp1251 \
                     has, written as ?"
                ));
            }
            files.insert(format!("{plc}/{name}"), bytes);
        }
        warnings
    }

    /// Why a source of `block` names a parameter the called block does not
    /// have, as this build compiles it.
    fn call_refusal_of(&self, block: &str) -> Option<String> {
        (self.call_refusals.iter())
            .find(|r| r.block == block)
            .map(|r| r.why.clone())
    }

    /// How many edited sources name a parameter their callee does not have.
    #[cfg(test)]
    fn call_refusal_count(&self) -> usize {
        self.call_refusals.len()
    }

    /// Refusals of a build of `plc`: one line per edited source naming a
    /// parameter its callee does not have.
    fn call_refusal_lines(&self, plc: &str) -> Vec<String> {
        (self.call_refusals.iter())
            .map(|r| format!("{plc}\t{}\t{}", r.block, r.why))
            .collect()
    }

    /// Records an edited source naming a parameter its callee does not have.
    fn add_call_refusal(&mut self, block: String, why: String) {
        self.call_refusals.push(calls::CallRefusal { block, why });
    }

    /// The copied blocks an edit leaves stale, with the program's folder.
    fn stale_of(&self, plc: &str) -> Vec<(String, declared::Stale)> {
        (self.stale.iter())
            .map(|s| (plc.to_owned(), s.clone()))
            .collect()
    }

    /// `patch.txt` of the program against the build `base` (`files`: the
    /// files written so far, under `plc/`), encoded, and what the report
    /// says of it.
    fn patch(
        &self,
        plc: &str,
        base: &patch::Base,
        files: &BTreeMap<String, Vec<u8>>,
    ) -> (Vec<u8>, Vec<String>) {
        let changed = |file: &str| {
            let path = format!("{plc}/{file}");
            files
                .get(&path)
                .is_none_or(|b| base.changed(&path, &hash_of(b)))
        };
        let patch = patch::patch(
            &self.order,
            &self.regenerated,
            &self.put_back,
            &self.drops,
            changed,
            base.program(plc),
        );
        let text = order_text(
            &self.order,
            &self.regenerated,
            &self.put_back,
            &self.library,
            &self.drops,
            |i| patch.compiles.contains(&i.block),
        );
        (ansi(&patch.restoring(&text)).0, patch.report(plc))
    }

    /// Whether `block` compiles from its source only for the SCL naming it,
    /// its original put back after.
    fn puts_back(&self, block: &str) -> bool {
        self.put_back.contains(block)
    }

    /// Records why `block` is copied, replacing a reason an earlier phase
    /// gave before a later check decided it differently.
    pub(super) fn set_copy_reason(
        &mut self,
        block: &str,
        key: impl Into<String>,
        text: impl Into<String>,
    ) {
        self.copy_reasons
            .insert(block.to_owned(), CopyReason::new(key, text));
    }

    /// The file `block` compiles from and its text as written, LF line ends:
    /// the last in the order (an FB in a cycle has a stub of its
    /// declarations first); unchanged UDTs left as `copy` still return their
    /// generated source text for `sclbench edit`.
    fn source_of(&self, block: &str) -> Option<(String, String)> {
        if let Some(file) = (self.order.iter())
            .rfind(|i| i.block == block)
            .and_then(|i| i.file.clone())
        {
            let text = self.files.get(&file).map(|t| t.replace("\r\n", "\n"));
            return Some((file, text.unwrap_or_default()));
        }
        self.unchanged_udt_sources
            .get(block)
            .map(|(file, text)| (file.clone(), text.replace("\r\n", "\n")))
    }

    /// The text written for a block `edit` holds: the user's source when
    /// the build writes one for the block (`has_file`), else the generated
    /// `text` (a copied block keeps no source), said in the report either
    /// way; and when the generated text is not the one the edit was made
    /// over (a name accepted since, a lifter that writes it otherwise), that
    /// too: the edit is built as stored, and the user looks at it again.
    fn take_edit(
        &mut self,
        edit: &sclbench_db::Edit,
        has_file: bool,
        text: Option<String>,
    ) -> Option<String> {
        let block = &edit.block;
        let Some(own) = edit.text.as_ref().filter(|_| has_file) else {
            self.edit_notes.push(format!(
                "{block}\tedit #{} not built: the build copies the block as the project holds it",
                edit.id
            ));
            return text;
        };
        let stale = text
            .as_deref()
            .is_none_or(|t| wrap::crlf(t) != wrap::crlf(&edit.base));
        self.edit_notes.push(match stale {
            false => format!("{block}\tbuilt from edit #{}", edit.id),
            true => format!(
                "{block}\tbuilt from edit #{}, made over another generated text than this \
                 build's (a name accepted since, another lifter): look at it again \
                 (`sclbench edit --show-base`, `--show-generated`)",
                edit.id
            ),
        });
        self.edited.insert(block.clone(), edit.id);
        Some(own.clone())
    }

    /// Says each edit of a block the build holds no input of: it would be
    /// dropped without a word.
    fn unheld_edits(&mut self, edits: &Edits, inputs: &[Input]) {
        for edit in edits.values() {
            if !inputs.iter().any(|i| i.block == edit.block) {
                self.edit_notes.push(format!(
                    "{0}\tedit #{1} not built: the build holds no {0} (a UDT the calls no \
                     longer synthesize under that number, a block gone from the folder); take \
                     it back with `sclbench edit PLANT {0} --revert`",
                    edit.block, edit.id
                ));
            }
        }
    }

    /// The stub of an FB of a cycle built from `edit`: its declarations as
    /// the user wrote them, else the instance DBs and callers compiled
    /// before the FB itself see the lifted ones. The lifted stub, said in
    /// the report, when the edit's text has no body to cut.
    fn edited_stub(&mut self, edit: &sclbench_db::Edit, lifted: &sclbench_lift::Block) -> String {
        match edit.text.as_deref().and_then(declared::stub_of) {
            Some(stub) => stub,
            None => {
                self.edit_notes.push(format!(
                    "{}\tedit #{}: no BEGIN … END_FUNCTION_BLOCK to cut its declarations from: \
                     the stub compiled first has the generated declarations",
                    edit.block, edit.id
                ));
                stub_source(lifted)
            }
        }
    }

    /// The text of a UDT the build writes from a DB's layout or from the
    /// calls (not a block of the folder): the user's source when `edits`
    /// holds one.
    fn written_udt(&mut self, edits: &Edits, block: &str, text: String) -> String {
        match edits.get(block) {
            Some(edit) => self
                .take_edit(edit, true, Some(text.clone()))
                .unwrap_or(text),
            None => text,
        }
    }

    /// Says which values of DB `db` an edit of its FB or of a UDT left out
    /// (`left`); for a DB with an edit of its own, which of its values name
    /// what the FB's edit declares otherwise (its edit is built as written).
    fn left_out(&mut self, db: &str, own_edit: bool, left: &[String]) {
        if left.is_empty() {
            return;
        }
        let paths = left.join(", ");
        self.edit_notes.push(match own_edit {
            false => format!(
                "{db}\tvalues of {paths} left out: the edit of its FB or of a UDT declares them \
                 otherwise, they take the initial values declared"
            ),
            true => format!(
                "{db}\tthe edit of its FB or of a UDT declares {paths} otherwise, and the DB's \
                 own edit still gives them values: look at it again"
            ),
        });
    }

    /// Says what an edit changing the declarations of `block` reaches: the
    /// instance DBs of an FB compile from the edited declarations, and a
    /// copied block naming it or one of them keeps the interface it was
    /// compiled with (STEP 7 shows a time stamp conflict at it); the sources
    /// naming a UDT compile against its edited members.
    fn changed_interface(
        &mut self,
        block: &str,
        instances: &BTreeMap<String, Vec<String>>,
        inputs: &[Input],
    ) {
        if !block.starts_with("FB") {
            let users: Vec<&str> = (inputs.iter())
                .filter(|i| i.file.is_some() && i.block != block && i.needs.contains(block))
                .map(|i| i.block.as_str())
                .collect();
            let mut note = format!("{block}\tthe edit changes its declarations");
            if !users.is_empty() {
                note += &format!(
                    ": sources naming it compile against them: {}",
                    users.join(", ")
                );
            }
            self.edit_notes.push(note);
            return;
        }
        let fb = block;
        let dbs = instances.get(fb).cloned().unwrap_or_default();
        let copied: Vec<&str> = (inputs.iter())
            .filter(|i| i.file.is_none())
            .filter(|i| i.needs.contains(fb) || dbs.iter().any(|db| i.needs.contains(db)))
            .map(|i| i.block.as_str())
            .collect();
        let mut note = format!("{fb}\tthe edit changes its declarations");
        if !dbs.is_empty() {
            note += &format!(": instance DBs {} written for them", dbs.join(", "));
        }
        if !copied.is_empty() {
            note += &format!(
                "; copied blocks naming it keep the interface they were compiled with: {}",
                copied.join(", ")
            );
        }
        self.edit_notes.push(note);
    }

    /// The ledger's items: one per input, how it enters the import.
    fn items(&self, plc: &str) -> Vec<RunItem> {
        let item = |block: &str, outcome: &str, note: String| RunItem {
            item: block.to_owned(),
            outcome: outcome.to_owned(),
            note,
        };
        let library = (self.library.iter()).map(|block| item(block, LIBRARY, plc.to_owned()));
        let inputs = self.order.iter().map(|input| {
            let (outcome, note) = match (&input.file, self.regenerated.contains(&input.block)) {
                (_, true) => (REGENERATE, String::new()),
                (Some(file), _) if file.ends_with(".scl") => ("scl", file.clone()),
                (Some(file), _) => ("awl", file.clone()),
                (None, _) => (COPY, String::new()),
            };
            let edit = (self.edited.get(&input.block)).map(|id| format!(" edit #{id}"));
            let source = match outcome == "awl" && self.stl_blocks.contains(&input.block) {
                true => self
                    .files
                    .get(&note)
                    .map(|text| format!(" source={}", hash_of(text.as_bytes())))
                    .unwrap_or_default(),
                false => String::new(),
            };
            item(
                &input.block,
                outcome,
                format!("{plc} {note}{source}{}", edit.unwrap_or_default())
                    .trim()
                    .to_owned(),
            )
        });
        library.chain(inputs).collect()
    }

    /// The summary names the flag once when the ledger sent blocks back to copy.
    fn ledger_note(&self) -> &'static str {
        match self.ledger_copies.is_empty() {
            true => "",
            false => "; --retry-stl-sources writes the ledger's copies again",
        }
    }

    fn summary(&self) -> String {
        let stl = match self.stl {
            0 => String::new(),
            n => format!("{n} STL sources, "),
        };
        let summary = format!(
            "{} lifted to SCL, {stl}{} DB and UDT sources, {} copied",
            self.lifted, self.sources, self.copied
        );
        let summary = match self.edited.len() {
            0 => summary,
            n => format!("{summary}, {n} of them from edits"),
        };
        format!("{summary}{}", self.ledger_note())
    }

    fn report(&self, plc: &str) -> Vec<String> {
        let stl = match self.stl {
            0 => String::new(),
            n => format!("{n} STL sources, "),
        };
        let mut lines = vec![format!(
            "{plc}\t{} lifted to SCL, {stl}{} DB and UDT sources, {} to copy",
            self.lifted, self.sources, self.copied,
        )];
        let mut reasons: BTreeMap<&str, usize> = BTreeMap::new();
        for input in &self.order {
            if input.file.is_some() || self.regenerated.contains(&input.block) {
                continue;
            }
            let reason = self.copy_reasons.get(&input.block);
            let (text, key) = match reason {
                Some(reason) => (reason.text.as_str(), reason.key.as_str()),
                None => ("copied as the project holds it", "reason not recorded"),
            };
            *reasons.entry(key).or_default() += 1;
            lines.push(format!("copy\t{plc}\t{}\t{text}", input.block));
        }
        lines.extend(self.stubs.iter().map(|(cycle, file)| {
            format!(
                "stub\t{plc}\t{} names {}, which compiles after it: {file} compiles first, \
                 the declarations alone",
                cycle.block, cycle.names
            )
        }));
        lines.extend(
            self.regenerated
                .iter()
                .map(|block| match self.kept.contains(block) {
                    true => format!(
                        "generate\t{plc}\t{block} is kept as the original and the SCL naming it \
                     needs it declared: compiled from STEP 7's generated source first, the \
                     original put back after (original kept by you)"
                    ),
                    false => format!(
                        "generate\t{plc}\t{block} is copied without its declaration, which the SCL \
                     naming it needs: compiled from STEP 7's generated source first, the original \
                     put back after"
                    ),
                }),
        );
        lines.extend(self.library.iter().map(|block| {
            format!(
                "library\t{plc}\t{block} is named by a source and not in the program, or held \
                 without its declaration (an upload's): taken from STEP 7's Standard Library \
                 first"
            )
        }));
        lines.extend(
            self.udt_notes
                .iter()
                .map(|note| format!("udt\t{plc}\t{note}")),
        );
        lines.extend(
            self.value_notes
                .iter()
                .map(|note| format!("value\t{plc}\t{note}")),
        );
        lines.extend(
            self.stamp_notes
                .iter()
                .map(|note| format!("stamp\t{plc}\t{note}")),
        );
        lines.extend(
            self.edit_notes
                .iter()
                .map(|note| format!("edit\t{plc}\t{note}")),
        );
        lines.extend(self.stale.iter().map(|s| {
            format!(
                "stale\t{plc}\t{}\tcopied {} compiled against {}: they keep the old \
                 interface; change them in STEP 7",
                s.block,
                s.copied.join(", "),
                s.against
            )
        }));
        lines.extend(self.cycles.iter().map(|cycle| {
            format!(
                "cycle\t{plc}\t{} names {}, which compiles after it: no order compiles both",
                cycle.block, cycle.names
            )
        }));
        let summary = match reasons.is_empty() {
            true => "none".to_owned(),
            false => reasons
                .iter()
                .map(|(reason, count)| format!("{reason}: {count}"))
                .collect::<Vec<_>>()
                .join(", "),
        };
        lines.push(format!("copy-summary\t{plc}\t{summary}"));
        lines.extend(
            feedback::retry_lines(&self.ledger_copies)
                .into_iter()
                .map(|line| format!("retry\t{plc}\t{line}")),
        );
        lines
    }
}

/// What a build reads of a program, the same for every phase.
struct Given<'a> {
    program: &'a ProgramView,
    /// The program's build facts, read once.
    facts: &'a BuildFacts<'a>,
    edits: &'a Edits,
    /// The FBs and FCs that lift, retyped, by block.
    lifted: &'a BTreeMap<String, sclbench_lift::Block>,
    /// Upper-case symbol → block.
    symbols: &'a BTreeMap<String, String>,
    layouts: &'a UdtLayouts,
    /// What derives from the declarations of an FB, an FC or a UDT comes
    /// from its edit.
    interfaces: declared::Interfaces<'a>,
    /// Write STL FCs and FBs as AWL sources.
    stl_sources: bool,
    /// What the ledger says of their last results.
    feedback: &'a Feedback,
    /// Blocks whose original the user keeps.
    keeps: &'a BTreeSet<String>,
    /// The one selection of this build.
    selection: &'a super::stl::Selection<'a>,
    /// Each STL source rendered once for this build, by block name.
    stl_cache: &'a RefCell<BTreeMap<String, Rc<Result<String, String>>>>,
}

/// The tables a phase of a build fills in for the phases after it.
#[derive(Default)]
struct Tables {
    /// One per block the import takes, in the order found.
    inputs: Vec<Input>,
    /// Each UDT's text as the build writes it, by number: the result of an
    /// FC is named by the UDT whose layout and member names it has.
    udts: BTreeMap<u16, String>,
    /// The file stem of each block of the folder.
    stems: BTreeMap<String, String>,
    /// The source of each copied DB, should it compile after all.
    copied_dbs: BTreeMap<String, CopiedDb>,
    /// The DBs copied for a value no source compiles to.
    value_copied: BTreeSet<String>,
    /// DBs whose variables an edit moves: what reads them by address moves.
    moves: BTreeMap<String, declared::Moves>,
    /// The instance DBs of each FB.
    instances: BTreeMap<String, Vec<String>>,
    /// The blocks each STL source needs declared (declarations and CALLs
    /// with parameters), by source block.
    declaration_needs: BTreeMap<String, BTreeSet<String>>,
}

/// The source of a DB the build copies.
struct CopiedDb {
    file: String,
    text: String,
    /// Its values an edit of its FB or of a UDT left out.
    left: Vec<String>,
}

/// The build of `program` with no edit in force.
#[cfg(test)]
fn build_program(program: &ProgramView) -> Built {
    build_with(program, &Edits::new(), false)
}

/// The build of `program`, the user's source of each block `edits` holds
/// written in place of the generated one. The order of the phases is
/// part of the rules: the regenerated blocks are found once every input is
/// known, the UDTs the folder lacks included; `put_back_copies` changes the counts
/// of copies and sources and what the stale callers take as copied; the
/// stubs no cycle took are dropped after the stale callers are found.
#[cfg(test)]
fn build_with(program: &ProgramView, edits: &Edits, stl_sources: bool) -> Built {
    build_with_feedback(program, edits, stl_sources, &Feedback::default())
}

/// [`build_with`] with blocks whose original the user keeps.
#[cfg(test)]
fn build_with_keeps(
    program: &ProgramView,
    edits: &Edits,
    stl_sources: bool,
    keeps: &BTreeSet<String>,
) -> Built {
    build_with_feedback_lifted(
        program,
        edits,
        stl_sources,
        &Feedback::default(),
        None,
        None,
        keeps,
    )
}

/// [`build_with`] with the run ledger's results for the STL sources.
#[cfg(test)]
fn build_with_feedback(
    program: &ProgramView,
    edits: &Edits,
    stl_sources: bool,
    feedback: &Feedback,
) -> Built {
    let keeps = BTreeSet::new();
    build_with_feedback_lifted(program, edits, stl_sources, feedback, None, None, &keeps)
}

/// [`build_with`] with the lifted blocks its preparation read and the source
/// texts a previous build of the same prepared program read.
fn build_with_prepared(
    program: &ProgramView,
    edits: &Edits,
    stl_sources: bool,
    prepared: crate::project::view::PreparedLifted,
    texts: &mut Option<TextCache>,
) -> Built {
    let keeps = BTreeSet::new();
    build_with_feedback_lifted(
        program,
        edits,
        stl_sources,
        &Feedback::default(),
        Some(prepared),
        Some(texts),
        &keeps,
    )
}

/// The text of every folder entry of a program as one build reads it.
type TextCache = BTreeMap<String, Result<String, String>>;

/// [`build_with_feedback`] with the lifted blocks and refusals its
/// preparation read after the restored UDTs were in place.
fn build_with_feedback_lifted(
    program: &ProgramView,
    edits: &Edits,
    stl_sources: bool,
    feedback: &Feedback,
    prepared: Option<crate::project::view::PreparedLifted>,
    texts_cache: Option<&mut Option<TextCache>>,
    keeps: &BTreeSet<String>,
) -> Built {
    let selection = program.selection();
    let mut facts = match prepared {
        Some(prepared) => {
            program.build_facts_with_lifted(&selection, prepared.lifted, prepared.refusals)
        }
        None => program.build_facts_in(&selection),
    };
    for (key, block) in &mut facts.lifted {
        program.retype_block(key, block);
    }
    let symbols = program.blocks_by_symbol();
    let lifted_names: BTreeSet<String> = facts.lifted.keys().cloned().collect();
    let texts = match texts_cache {
        None => program.texts_in(&selection, &lifted_names),
        Some(cache) => match cache {
            Some(cache) => program
                .entries()
                .map(|entry| {
                    let text = cache
                        .get(&entry.name)
                        .cloned()
                        .unwrap_or(Err(String::new()));
                    (entry, text)
                })
                .collect(),
            None => {
                let read = program.texts_in(&selection, &lifted_names);
                *cache = Some(
                    read.iter()
                        .map(|(entry, text)| (entry.name.clone(), text.clone()))
                        .collect(),
                );
                read
            }
        },
    };
    let synthesized = program.synthesized_udts();
    let stl_cache = RefCell::new(BTreeMap::new());
    let given = Given {
        program,
        facts: &facts,
        edits,
        keeps,
        lifted: &facts.lifted,
        symbols: &symbols,
        layouts: &facts.layouts,
        interfaces: declared::Interfaces::new(
            declared_sources(
                program,
                edits,
                &facts.lifted,
                &texts,
                &facts.layouts,
                &synthesized,
            )
            .into_iter(),
            copied_declarations(&facts, edits, &facts.lifted, &texts).into_iter(),
            edits,
            &symbols,
        ),
        stl_sources,
        feedback,
        selection: &selection,
        stl_cache: &stl_cache,
    };
    let mut built = Built {
        kept: keeps.clone(),
        ..Built::default()
    };
    let mut tables = Tables::default();
    built.folder_blocks(&given, &mut tables, texts);
    built.written_udts(&given, &mut tables, synthesized);
    built.copied_declaration_parts(&given, &mut tables);
    built.unheld_edits(edits, &tables.inputs);
    built.regenerated_blocks(&given, &mut tables);
    built.put_back_copies(&given, &mut tables);
    built.copy_unchanged_udts(&given, &mut tables);
    let stubbed = built.settled_order(&given, &mut tables);
    built.stale_callers(&given, tables);
    built.written_order(&given, stubbed);
    calls::validate_edited(&given, &mut built);
    built
}

/// The generated sources of the blocks whose edited declarations the build
/// derives from: every lifted FB and FC, every UDT (of the folder, written
/// from a DB's layout, synthesized from the calls); none when no edit is of
/// such a block, as nothing then differs from the generated declarations.
fn declared_sources(
    program: &ProgramView,
    edits: &Edits,
    lifted: &BTreeMap<String, sclbench_lift::Block>,
    texts: &[(&BlockEntry, Result<String, String>)],
    layouts: &UdtLayouts,
    synthesized: &BTreeMap<u16, String>,
) -> Vec<(String, String)> {
    if !edits_declarations(edits) {
        return Vec::new();
    }
    let code = (lifted.iter())
        .filter(|(b, _)| b.starts_with("FB") || b.starts_with("FC"))
        .map(|(b, block)| (b.clone(), scl_source(block, None)));
    let own = (texts.iter())
        .filter(|(entry, _)| entry.kind == BlockType::Udt)
        .filter_map(|(entry, text)| {
            let text = text.as_ref().ok()?.clone();
            Some((entry.name.clone(), choose::udt_text(program, entry, text)))
        });
    let written = (layouts.sources.iter())
        .map(|(udt, text)| (format!("UDT{udt}"), program.retype_udt(*udt, text)));
    let calls = (synthesized.iter()).map(|(udt, text)| (format!("UDT{udt}"), text.clone()));
    code.chain(own).chain(written).chain(calls).collect()
}

/// Whether an edit is of a block whose declarations the build derives
/// from: an FB, an FC, a UDT.
fn edits_declarations(edits: &Edits) -> bool {
    let derives = |b: &String| ["FB", "FC", "UDT"].iter().any(|k| b.starts_with(k));
    edits.keys().any(derives)
}

/// The declarations of the FBs the build copies, as decoded, each in a
/// source of its own: what a copy holding a multi-instance or a UDT was
/// compiled against, and its instance DBs laid out with (a copy's text is
/// its STL listing, no source). None when [`declared_sources`] gives none.
fn copied_declarations(
    facts: &BuildFacts<'_>,
    edits: &Edits,
    lifted: &BTreeMap<String, sclbench_lift::Block>,
    texts: &[(&BlockEntry, Result<String, String>)],
) -> Vec<(String, String)> {
    if !edits_declarations(edits) {
        return Vec::new();
    }
    (texts.iter())
        .filter(|(entry, _)| entry.kind == BlockType::Fb && !lifted.contains_key(&entry.name))
        .filter_map(|(entry, _)| {
            let declarations = (facts.declarations)(&entry.name).ok()?;
            let text = format!(
                "FUNCTION_BLOCK {}\n{}\nBEGIN\nEND_FUNCTION_BLOCK\n",
                entry.name, declarations.text
            );
            Some((entry.name.clone(), text))
        })
        .collect()
}

/// The order's word for a copied block compiled first from the source STEP 7
/// generates for it (`ops::import_build::generated`).
pub(super) const REGENERATE: &str = "generate";
/// The order's word for a system block taken from the Standard Library.
pub(super) const LIBRARY: &str = "library";
/// The order's word for a block taken over as the project holds it.
pub(super) const COPY: &str = "copy";
/// The folder of the declarations of those blocks, as decoded.
pub(super) const DECLARATIONS: &str = "decl";
/// The order's third word for a block whose original goes back in once the
/// sources are compiled.
pub(super) const PUT_BACK: &str = "original";
/// The order's word for a synthesized UDT removed after every compile.
pub(super) const DROP: &str = "drop";

/// A lifted block's source with its declarations alone, the body empty:
/// what the blocks of a cycle compile against before the block itself.
pub(super) fn stub_source(block: &sclbench_lift::Block) -> String {
    let mut stub = block.clone();
    stub.body.clear();
    stub.labels.clear();
    scl_source(&stub, None)
}

/// The lifted SCL of a block as it compiles: the option line, then the text
/// `project lift` writes without its own pragma.
pub(super) fn scl_source(block: &sclbench_lift::Block, header: Option<Header>) -> String {
    let text = block.to_string();
    let body = match text.starts_with('{') {
        true => text.split_once('\n').map_or("", |(_, rest)| rest),
        false => &text,
    };
    let attributes = header.map(|h| h.scl_lines()).unwrap_or_default();
    let body = match (attributes.is_empty(), body.split_once('\n')) {
        (false, Some((heading, rest))) => format!("{heading}\n{}\n{rest}", attributes.join("\n")),
        _ => body.to_owned(),
    };
    format!("{}\n{body}", option_line(block.options))
}

/// Every option the code depends on, not only those the code shows: a
/// source without them compiles with the settings of the project it is
/// imported into. The values the lifter leaves unsaid are those of the
/// round tools' header (`tools/recompile_gate.py` HEADER), the ones
/// `Options::default` stands for.
fn option_line(options: Options) -> String {
    let flag = |on: bool| if on { 'y' } else { 'n' };
    format!(
        "{{Scl_OptimizeObjectCode:='{}'; Scl_SetOKFlag:='{}'; Scl_MonitorArrayLimits:='{}'; \
         Scl_CreateDebugInfo:='{}'}}",
        flag(!options.unoptimized),
        flag(options.ok_flag),
        flag(options.array_limits),
        flag(options.debug_info)
    )
}

/// One input a line: `BLOCK<TAB>FILE`, or `BLOCK<TAB>copy` for a block
/// taken over as the project holds it; first `BLOCK<TAB>library` for each
/// system block taken from the Standard Library. A block `compiles` refuses
/// is a copy too (a patch: the project holds it already).
fn order_text(
    order: &[Input],
    regenerated: &BTreeSet<String>,
    put_back: &BTreeSet<String>,
    library: &BTreeSet<String>,
    drops: &BTreeSet<String>,
    compiles: impl Fn(&Input) -> bool,
) -> String {
    let first = (library.iter()).map(|block| format!("{block}\t{LIBRARY}\r\n"));
    let compiled_drops = (drops.iter())
        .filter(|d| order.iter().any(|i| i.block == **d && compiles(i)))
        .map(|d| format!("{d}\t{DROP}\r\n"));
    first
        .chain(order.iter().map(|input| {
            let how = match regenerated.contains(&input.block) {
                true => REGENERATE,
                false => input.file.as_deref().unwrap_or(COPY),
            };
            match (compiles(input), put_back.contains(&input.block)) {
                (false, _) => format!("{}\t{COPY}\r\n", input.block),
                (true, true) => format!("{}\t{how}\t{PUT_BACK}\r\n", input.block),
                (true, false) => format!("{}\t{how}\r\n", input.block),
            }
        }))
        .chain(compiled_drops)
        .collect()
}

/// The files the last build wrote, by path; refused when `dir` holds
/// files but no build's record.
pub(super) fn previous_build(dir: &Path) -> Result<BTreeMap<String, String>, Failure> {
    let record = dir.join(RECORD);
    if !record.exists() {
        let empty = fs::read_dir(dir).map_or(true, |mut entries| entries.next().is_none());
        return match empty {
            true => Ok(BTreeMap::new()),
            false => Err(Failure::input(format!(
                "{}: the folder holds files but no {RECORD}: not a build, nothing written",
                dir.display()
            ))),
        };
    }
    let text = fs::read_to_string(&record).map_err(|e| io(&record, e))?;
    Ok(read_record(&text))
}

/// `files` written into `dir`, and the files of the previous build the
/// new one does not have removed.
pub(super) fn write_files(
    dir: &Path,
    previous: &BTreeMap<String, String>,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<(), Failure> {
    for (file, bytes) in files {
        let target = dir.join(file);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| io(&target, e))?;
        }
        fs::write(&target, bytes).map_err(|e| io(&target, e))?;
    }
    for gone in previous.keys().filter(|f| !files.contains_key(*f)) {
        let target = dir.join(gone);
        match fs::remove_file(&target) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(io(&target, e)),
            _ => {}
        }
    }
    // An import result describes the build it was made of: a folder whose
    // files changed loses it, or the next patch would compile again what
    // failed in an import of another build.
    for folder in changed_folders(previous, files) {
        let target = dir.join(folder).join(IMPORT_RESULT);
        match fs::remove_file(&target) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(io(&target, e)),
            _ => {}
        }
    }
    Ok(())
}

/// The first path component of every file written otherwise than
/// `previous` holds it, added or gone.
fn changed_folders<'a>(
    previous: &'a BTreeMap<String, String>,
    files: &'a BTreeMap<String, Vec<u8>>,
) -> std::collections::BTreeSet<&'a str> {
    let written = files
        .iter()
        .filter(|(file, bytes)| previous.get(*file) != Some(&hash_of(bytes)))
        .map(|(file, _)| file.as_str());
    let gone = previous
        .keys()
        .filter(|f| !files.contains_key(*f))
        .map(String::as_str);
    written
        .chain(gone)
        .filter_map(|file| file.split_once('/').map(|(folder, _)| folder))
        .collect()
}

pub(super) fn write_record(
    dir: &Path,
    project: &Path,
    proposed: bool,
    stl_sources: bool,
    files: &BTreeMap<String, Vec<u8>>,
    kept: &BTreeSet<String>,
) -> Result<(), Failure> {
    let mut text = format!(
        "# Written by sclbench build: the files as built, a hash of each.\n\
         project = {:?}\nnames = {:?}\nproposed = {proposed}\nstl_sources = \
         {stl_sources}\n",
        project.display().to_string(),
        names_mark(project)
    );
    if !kept.is_empty() {
        let list = kept
            .iter()
            .map(|block| format!("{block:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        text += &format!("kept = [{list}]\n");
    }
    text += "\n[files]\n";
    for (file, bytes) in files {
        text += &format!("{file:?} = {:?}\n", hash_of(bytes));
    }
    let record = dir.join(RECORD);
    if let Some(parent) = record.parent() {
        fs::create_dir_all(parent).map_err(|e| io(&record, e))?;
    }
    fs::write(&record, text).map_err(|e| io(&record, e))
}

#[cfg(test)]
mod tests;
