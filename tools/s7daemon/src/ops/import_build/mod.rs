//! The import of a build into a copy of a STEP 7 project over the [`Step7`] trait (the
//! persistent helper s7com32.exe on Windows, a fake in the
//! tests): the build's symbol table, then every source of its order file compiled in its order,
//! consecutive sources of one kind as one source (a batch). The blocks the build lists as `copy`
//! stay as the project holds them; `restore` and `library` ones are copied, `generate` ones
//! compiled first from the source STEP 7 generates for them (or the build's declarations where it
//! wrote `decl/BLOCK.txt` and the block will be put back) and put back from the original at the
//! end. A merged build (`sclbench merge build`) is imported into a copy of the offline project
//! with `other` naming the upload: its `copy-other` and `generate-other` blocks come from there,
//! its `drop` blocks go after every compile. A source that writes no block gets its block back
//! from the original (from the upload in a merged build). It writes `import.log` (one line per
//! step, read while it runs) and `import.json` in the build's folder.
//!
//! Run it on a COPY of the project the build was made from: each block the build has a source
//! for is removed right before its source compiles, as the SCL compiler asks in a dialog nobody
//! sees before it writes over a block.

use crate::desktop::selection::ProgramRef;
use crate::progress::{self, Phase};
use crate::s7p_read::unique_program_blocks;
use crate::step7::{BlockFrom, ProgramBlocks, Step7};
use crate::symbols::ImportFlag;
use order::{How, Order};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub mod cli;
mod compile;
mod copies;
mod derived;
pub mod generated;
pub(in crate::ops) mod instances;
mod journal;
pub mod order;
mod report;
mod restamp;
mod staging;
mod stamps;

pub use report::{Counts, Done};

/// The order file of a first import.
pub const ORDER: &str = "order.txt";
/// The build's symbol table, imported before any source compiles.
pub const SYMBOLS: &str = "Symbols.sdf";
/// The summary in the build's folder.
pub const IMPORT_JSON: &str = "import.json";
/// The log in the build's folder (without `log`).
pub const IMPORT_LOG: &str = "import.log";
/// The most bytes of sources one batch compiles: each compile costs about 13 s whatever its
/// size (a real import: 424 compiles of batches capped at 60 KB, 92 of its 168 min).
pub const BATCH_BYTES: u64 = 4 << 20;
/// The line the console program ends its transcript with (`sclbench vm import` waits for it).
pub const DONE_MARK: &str = "sclb-import-done";

/// What to import where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportRequest {
    /// The project folder (a copy), or its `.s7p`.
    pub project: PathBuf,
    /// The build's folder for this program (`OUT/<plc>`), holding the order file.
    pub build: PathBuf,
    /// The S7 program's name; without it the program holding the most of the order's blocks.
    pub program: Option<String>,
    /// The S7 program's Blocks folder id in `project` (`--program-folder`), for disambiguating
    /// programs sharing a name across CPUs or stations.
    pub program_folder: Option<String>,
    /// The project the copy was made from (only read): a block whose source writes none comes
    /// back from it, and so do the generated ones at the end.
    pub original: Option<PathBuf>,
    /// A merged build's other project, the upload (only read).
    pub other: Option<PathBuf>,
    /// The S7 program's name in `other` (default: `program`'s, else its only one with blocks).
    pub other_program: Option<String>,
    /// The S7 program's Blocks folder id in `other` (`--other-folder`), for disambiguating
    /// programs sharing a name in the upload project.
    pub other_folder: Option<String>,
    /// `order.txt`, or `patch.txt` of `build --patch`.
    pub order_file: String,
    /// The log (default: `import.log` in the build's folder).
    pub log: Option<PathBuf>,
    pub batch_bytes: u64,
    /// Each block compiled in a batch gets its own source in the Sources folder as well.
    pub source_per_block: bool,
    /// A line about the project copy's `Global\Language` already fixed before `Projects.Add`,
    /// written into the import log before the project opens.
    pub language_line: Option<String>,
    /// Give the project copy an installed language first when needed. Off for a project that
    /// was there before the write (the user's own copy).
    pub fix_project_language: bool,
    /// `Siemens\Step7` under Program Files, whose `NotiFile.dat`/`RegFile.dat` the user should
    /// be able to write (none: not checked).
    pub step7_dir: Option<PathBuf>,
    /// Each log line on stdout too.
    pub echo: bool,
    /// The kept blocks still in a time stamp conflict compiled again at the end from STEP 7's
    /// generated source ([`restamp`]); on by default, an old DB is removed first and a block
    /// that comes out other goes back from the original.
    pub restamp: bool,
    /// Each source compiled over its block, not into the gap its removal leaves: STEP 7 keeps
    /// the interface stamp of an interface the compile leaves as it was, so the blocks naming it
    /// get no time stamp conflict (holdout D, 12-11: 23 conflicts → 0); a block whose code stamp
    /// did not move was not written and goes as if removed before.
    pub compile_over: bool,
}

impl ImportRequest {
    pub fn new(project: PathBuf, build: PathBuf) -> ImportRequest {
        ImportRequest {
            project,
            build,
            program: None,
            program_folder: None,
            original: None,
            other: None,
            other_program: None,
            other_folder: None,
            order_file: ORDER.into(),
            log: None,
            batch_bytes: BATCH_BYTES,
            source_per_block: false,
            language_line: None,
            fix_project_language: true,
            step7_dir: None,
            echo: false,
            restamp: true,
            compile_over: true,
        }
    }

    fn log_path(&self) -> PathBuf {
        (self.log.clone()).unwrap_or_else(|| self.build.join(IMPORT_LOG))
    }

    /// The folder the helper leaves its answers in (the compiler's messages).
    fn work(&self) -> PathBuf {
        self.build.join("import-work")
    }

    /// A file of the build named as the order file names it (`generated\FC2.awl` too).
    fn path_of(&self, file: &str) -> PathBuf {
        let mut p = self.build.clone();
        p.extend(file.split(['\\', '/']).filter(|s| !s.is_empty()));
        p
    }
}

/// What the import did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub counts: Counts,
    pub blocks: Vec<Done>,
    /// Why the import stopped before its end (nothing compiled after it).
    pub error: Option<String>,
}

impl ImportReport {
    /// The console program's exit code: 2 stopped, 1 a block failed.
    pub fn exit_code(&self) -> i32 {
        match (&self.error, self.counts.failed.is_empty()) {
            (Some(_), _) => 2,
            (None, false) => 1,
            (None, true) => 0,
        }
    }
}

/// A project blocks are copied from, only read: its folder, the program and its blocks.
#[derive(Debug, Clone)]
struct Side {
    project: PathBuf,
    program: String,
    station: String,
    cpu: String,
    blocks: BTreeSet<String>,
}

impl Side {
    fn from(&self) -> BlockFrom<'_> {
        BlockFrom::Project {
            project: &self.project,
            program: &self.program,
            station: &self.station,
            cpu: &self.cpu,
        }
    }
}

/// The import under way: its request, session and counters.
struct Import<'a> {
    req: &'a ImportRequest,
    s7: &'a mut dyn Step7,
    log: journal::Journal,
    program: ProgramRef,
    program_folder: Option<String>,
    program_station: String,
    program_cpu: String,
    out: PathBuf,
    rec: report::Records,
    counts: Counts,
    /// The program's blocks now: name, compiled from SCL.
    have: BTreeMap<String, bool>,
    /// The program's blocks now, as STEP 7 lists them (language and header metadata).
    held: BTreeMap<String, crate::step7::BlockInfo>,
    original: Option<Side>,
    other: Option<Side>,
    /// The blocks a merged build takes from the other project.
    other_set: BTreeMap<String, How>,
    /// Fatal error when a removed DB could not be restored during restamp.
    lost_error: Option<String>,
    /// The blocks whose original goes back at the end, in the order they were marked.
    generated: Vec<String>,
    /// The blocks whose order line says `original`: their source compiled and is put back.
    original_lines: BTreeSet<String>,
    /// Library blocks the program held, replaced by the Standard Library's.
    lib_replaced: Vec<String>,
    /// `generate` blocks that will not compile, and why.
    unwritten: BTreeMap<String, String>,
    /// Compiles so far: every 40th starts the compiler afresh.
    compiles: usize,
    fresh_next: bool,
    batch_no: usize,
    /// Sources of the order compiled or failed, of `total`.
    meter: (usize, usize),
    /// The last order line whose source names each block.
    later_refs: BTreeMap<String, usize>,
    /// Blocks whose stamp-recompile reason stays in `conflict_reasons` after the last count.
    stamp_held: BTreeSet<String>,
    /// A stamp recompile failure that cannot be repaired: the pass and generated restamp stop.
    stamp_failed: bool,
    /// Blocks whose original was already copied back once in the stamp pass.
    stamp_copied: BTreeSet<String>,
    /// First compiler message per block read during the stamp recompiles.
    stamp_messages: BTreeMap<String, String>,
    /// What to say when the last stamp compile pane held no message.
    stamp_pane: Option<(String, String)>,
    /// Code facts before the stamp pass, for the final audit after restamp writes.
    stamp_baseline: Option<BTreeMap<String, crate::s7p_read::CodeFacts>>,
    /// The DBs the program held before the stamp pass, for the final audit.
    stamp_dbs_before: BTreeSet<String>,
    /// Whether a stamp/restamp pass was started and has a baseline to audit.
    stamp_audit_ready: bool,
    /// Blocks counted in `recompiled` by the stamp recompiles, so a later failure or damage
    /// can take the count back.
    stamp_accepted: BTreeSet<String>,
    /// The original project's conflict keys before any write; `None` when no original could
    /// be read.
    stamp_original_keys: Option<BTreeSet<stamps::ConflictKey>>,
    /// The helper session's closed pipe ended the import; the error names where it stopped.
    fatal_error: Option<String>,
    /// The block of the operation under way, for `stopped at BLOCK`.
    current_block: Option<String>,
    /// Blocks removed or compiled and not yet known present; if the session dies they may be
    /// absent from the copy and import.json lists them as failed.
    may_be_absent: BTreeSet<String>,
}

/// Imports the build `req` names into its project through `s7`: `import.log` and `import.json`
/// written in the build's folder (an import stopped early writes its summary with `error`).
pub fn run(req: &ImportRequest, s7: &mut dyn Step7) -> ImportReport {
    if let Err(error) = crate::sync::refuse_keep_failed_beside(&req.project) {
        return ImportReport {
            error: Some(error),
            ..ImportReport::default()
        };
    }
    let started = report::iso_now();
    let project = req.project.display().to_string();
    let build = req.build.display().to_string();
    let log = match journal::Journal::create(&req.log_path(), req.echo) {
        Ok(log) => log,
        Err(e) => {
            let error = Some(format!("the log: {e}"));
            return ImportReport {
                error,
                ..ImportReport::default()
            };
        }
    };
    // The helper's progress during long batch calls goes into the log the VM watcher reads.
    let progress_path = req.log_path();
    let progress_echo = req.echo;
    let mut pace = progress::Pace::new();
    s7.set_progress(Box::new(move |p| {
        let label = p.phase.name();
        if pace.due(label, p.done, p.total, std::time::Instant::now()) {
            journal::say_to(
                &progress_path,
                progress_echo,
                &format!("  {label}: {}/{}", p.done, p.total),
            );
        }
    }));
    s7.begin_import();
    let mut imp = Import {
        req,
        s7,
        log,
        program: ProgramRef {
            name: String::new(),
            parent: String::new(),
        },
        program_folder: None,
        program_station: String::new(),
        program_cpu: String::new(),
        out: req.work(),
        rec: report::Records::default(),
        counts: Counts::default(),
        have: BTreeMap::new(),
        held: BTreeMap::new(),
        original: None,
        other: None,
        other_set: BTreeMap::new(),
        lost_error: None,
        generated: Vec::new(),
        original_lines: BTreeSet::new(),
        lib_replaced: Vec::new(),
        unwritten: BTreeMap::new(),
        compiles: 0,
        fresh_next: false,
        batch_no: 0,
        meter: (0, 0),
        later_refs: BTreeMap::new(),
        stamp_held: BTreeSet::new(),
        stamp_failed: false,
        stamp_copied: BTreeSet::new(),
        stamp_messages: BTreeMap::new(),
        stamp_pane: None,
        stamp_baseline: None,
        stamp_dbs_before: BTreeSet::new(),
        stamp_audit_ready: false,
        stamp_accepted: BTreeSet::new(),
        stamp_original_keys: None,
        fatal_error: None,
        current_block: None,
        may_be_absent: BTreeSet::new(),
    };
    let _ = std::fs::create_dir_all(&imp.out);
    let language_line = imp.req.language_line.clone();
    if let Some(line) = &language_line {
        imp.say(line);
    }
    let error = imp.go().err();
    if imp.fatal_error.is_some() {
        imp.record_may_be_absent();
    }
    let _ = std::fs::remove_dir_all(imp.out.join("staged"));
    if let Some(e) = &error {
        imp.log.say(&format!("ERROR {e}"));
    }
    let blocks = imp.rec.list.clone();
    let json = report::summary(
        &project,
        &build,
        &started,
        &imp.counts,
        &blocks,
        error.as_deref(),
    );
    let path = req.build.join(IMPORT_JSON);
    let mut error = error;
    if let Err(e) = std::fs::write(&path, format!("{json:#}\n")) {
        error.get_or_insert(format!("{}: {e}", path.display()));
    }
    if error.is_none() && !imp.counts.failed.is_empty() {
        imp.log
            .say(&format!("failed: {}", imp.counts.failed.join(" ")));
    }
    ImportReport {
        counts: imp.counts,
        blocks,
        error,
    }
}

/// The blocks of `program` compiled from SCL, as the files of the project say (none when they
/// cannot be read): STEP 7 generates no source for them.
pub fn scl_blocks(s7: &mut dyn Step7, program: &ProgramRef, out: &Path) -> BTreeSet<String> {
    let programs = s7.programs(None, out).unwrap_or_default();
    let found = (programs.iter().find(|p| p.program == *program))
        .or_else(|| programs.iter().find(|p| p.program.name == program.name));
    let blocks = found.and_then(|p| p.blocks.as_ref());
    (blocks.into_iter().flatten())
        .filter(|b| b.is_scl)
        .map(|b| b.name.clone())
        .collect()
}

fn count_named_with_blocks(programs: &[ProgramBlocks], name: &str) -> usize {
    programs
        .iter()
        .filter(|p| p.blocks.is_some() && p.program.name == name)
        .count()
}

fn format_candidates(programs: &[ProgramBlocks], name: &str) -> String {
    (programs.iter())
        .filter(|p| p.blocks.is_some() && p.program.name == name)
        .map(described)
        .collect::<Vec<_>>()
        .join(", ")
}

fn ambiguous_with_candidates(
    programs: &[ProgramBlocks],
    name: &str,
    where_: &str,
    flag: &str,
) -> String {
    let count = count_named_with_blocks(programs, name);
    let list = format_candidates(programs, name);
    format!("{where_} has {count} S7 programs named {name}: {list}. Pass {flag} ID to choose one")
}

/// The programs a build can go into, for the refusals that ask to choose one.
fn listed(programs: &[ProgramBlocks]) -> String {
    let with: Vec<String> = (programs.iter())
        .filter(|p| p.blocks.is_some())
        .map(described)
        .collect();
    with.join(", ")
}

fn described(p: &ProgramBlocks) -> String {
    format!(
        "{} (station={}, cpu={}, folder={})",
        p.program.name,
        p.station,
        p.cpu,
        p.folder.as_deref().unwrap_or("?")
    )
}

fn pick_by_folder<'p>(
    programs: &'p [ProgramBlocks],
    folder_id: &str,
    named: Option<&str>,
    where_: &str,
) -> Result<&'p ProgramBlocks, String> {
    let want = sclbench_s7p::normalize_folder_id(folder_id);
    let hits: Vec<&ProgramBlocks> = programs
        .iter()
        .filter(|p| {
            p.folder
                .as_deref()
                .is_some_and(|f| sclbench_s7p::normalize_folder_id(f) == want)
        })
        .collect();
    let p = match hits.as_slice() {
        [one] => *one,
        [] => {
            return Err(format!(
                "no S7 program with Blocks folder {folder_id} in {where_} (found: {})",
                listed(programs)
            ));
        }
        more => {
            return Err(format!(
                "{} S7 programs match Blocks folder {folder_id} in {where_}",
                more.len()
            ));
        }
    };
    if let Some(n) = named
        && p.program.name != n
    {
        return Err(format!(
            "Blocks folder {folder_id} belongs to S7 program {}, not {n}",
            p.program.name
        ));
    }
    if p.blocks.is_none() {
        return Err(format!(
            "no S7 program with Blocks folder {folder_id} in {where_}"
        ));
    }
    Ok(p)
}

/// The program of `programs` holding the most of `blocks` (only the one named `named` when
/// given), and how many; two holding as many cannot be told apart, and a chosen name shared by
/// more than one program with a Blocks folder is refused.
fn choose<'p>(
    programs: &'p [ProgramBlocks],
    named: Option<&str>,
    folder: Option<&str>,
    blocks: &[String],
) -> Result<(&'p ProgramBlocks, usize), String> {
    if let Some(folder_id) = folder {
        let p = pick_by_folder(programs, folder_id, named, "the project")?;
        let held = p.blocks.as_ref().expect("checked by pick_by_folder");
        let held: BTreeSet<&str> = held.iter().map(|b| b.name.as_str()).collect();
        let count = blocks.iter().filter(|b| held.contains(b.as_str())).count();
        return Ok((p, count));
    }
    if let Some(n) = named {
        let Some(p) = unique_program_blocks(programs, n, "the project", false).map_err(|_| {
            ambiguous_with_candidates(programs, n, "the project", "--program-folder")
        })?
        else {
            return Err(format!("no S7 program named {n} with a Blocks folder"));
        };
        let Some(held) = &p.blocks else {
            return Err(format!("no S7 program named {n} with a Blocks folder"));
        };
        let held: BTreeSet<&str> = held.iter().map(|b| b.name.as_str()).collect();
        let hits = blocks.iter().filter(|b| held.contains(b.as_str())).count();
        return Ok((p, hits));
    }
    let mut best: Option<(&ProgramBlocks, usize)> = None;
    let mut tie = false;
    for p in programs {
        let Some(held) = &p.blocks else { continue };
        let held: BTreeSet<&str> = held.iter().map(|b| b.name.as_str()).collect();
        let hits = blocks.iter().filter(|b| held.contains(b.as_str())).count();
        match best {
            Some((_, n)) if hits < n => {}
            Some((_, n)) if hits == n => tie = true,
            _ => (best, tie) = (Some((p, hits)), false),
        }
    }
    let Some((p, hits)) = best else {
        return Err("no S7 program with a Blocks folder".into());
    };
    if tie {
        return Err(format!(
            "several programs hold {hits} of the build's blocks: name one with --program or \
             --program-folder ID (found: {})",
            listed(programs)
        ));
    }
    unique_program_blocks(programs, &p.program.name, "the project", false).map_err(|_| {
        ambiguous_with_candidates(programs, &p.program.name, "the project", "--program-folder")
    })?;
    Ok((p, hits))
}

fn pick_side_program<'p>(
    programs: &'p [ProgramBlocks],
    name: &str,
    station: &str,
    cpu: &str,
    where_: &str,
    flag: &str,
) -> Result<Option<&'p ProgramBlocks>, String> {
    match unique_program_blocks(programs, name, where_, false) {
        Ok(found) => Ok(found),
        Err(_) if !cpu.is_empty() && !cpu.contains('\\') => {
            let hits: Vec<&ProgramBlocks> = programs
                .iter()
                .filter(|p| {
                    p.blocks.is_some()
                        && p.program.name == name
                        && p.cpu == cpu
                        && (station.is_empty() || p.station == station)
                })
                .collect();
            match hits.as_slice() {
                [one] => Ok(Some(*one)),
                [] => {
                    let list = format_candidates(programs, name);
                    let loc = match station.is_empty() {
                        true => format!("CPU {cpu}"),
                        false => format!("station {station}, CPU {cpu}"),
                    };
                    Err(format!(
                        "{where_} has no S7 program {name} on {loc} (found: {list}). Pass {flag} ID to choose one"
                    ))
                }
                more => {
                    let list: Vec<String> = more.iter().map(|p| described(p)).collect();
                    Err(format!(
                        "{where_} has {} S7 programs named {name} matching CPU {cpu}: {}. Pass {flag} ID to choose one",
                        more.len(),
                        list.join(", ")
                    ))
                }
            }
        }
        Err(_) => Err(ambiguous_with_candidates(programs, name, where_, flag)),
    }
}

/// The same folder, however written.
/// The symbols STEP 7's `Import` counted as new, from a helper's answer: the number alone (as
/// older imports had it), or the helpers' `symbols imported (mode 2, returned N): ...`.
fn new_symbols(answer: &str) -> Option<u64> {
    let answer = answer.trim();
    let n = match answer.split_once("returned ") {
        Some((_, rest)) => rest.split(|c: char| !c.is_ascii_digit()).next()?,
        None => answer,
    };
    n.parse().ok()
}

fn same_place(a: &Path, b: &Path) -> bool {
    let canon = |p: &Path| {
        let p = match p.extension().is_some_and(|e| e.eq_ignore_ascii_case("s7p")) {
            true => p.parent().unwrap_or(p),
            false => p,
        };
        std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
    };
    canon(a) == canon(b)
}

fn names(p: &ProgramBlocks) -> BTreeSet<String> {
    (p.blocks.iter().flatten())
        .map(|b| b.name.clone())
        .collect()
}

impl Import<'_> {
    fn say(&mut self, text: &str) {
        self.log.say(text);
    }

    fn set_block(&mut self, block: &str) {
        self.current_block = Some(block.to_string());
    }

    /// Records a helper session whose pipe closed during this import, once, and tells whether
    /// the import must stop now.
    fn session_ended(&mut self) -> bool {
        if self.fatal_error.is_some() {
            return true;
        }
        if let Some(why) = self.s7.session_error() {
            let at = self
                .current_block
                .clone()
                .unwrap_or_else(|| "the import".into());
            self.fatal_error = Some(format!("{why}; stopped at {at}"));
            return true;
        }
        false
    }

    fn fatal(&self) -> String {
        self.fatal_error.clone().unwrap_or_default()
    }

    /// The result of a phase, replaced by the fatal helper error when its session died.
    fn phase<T>(&mut self, result: Result<T, String>) -> Result<T, String> {
        if self.session_ended() {
            return Err(self.fatal());
        }
        result
    }

    /// These blocks are being removed or compiled; until they are confirmed present they may
    /// be absent if the helper session dies.
    fn pending_absent(&mut self, names: &[String]) {
        for name in names {
            self.may_be_absent.insert(name.clone());
        }
    }

    /// These blocks are known present again.
    fn present(&mut self, names: &[String]) {
        for name in names {
            self.may_be_absent.remove(name);
        }
    }

    /// import.json lists the blocks that may be absent after the helper died: removed and not
    /// compiled again (or being compiled when the session ended).
    fn record_may_be_absent(&mut self) {
        let absent: Vec<String> = self.may_be_absent.iter().cloned().collect();
        let note = "may be absent: removed or being compiled and not compiled again before the helper session ended";
        for block in absent {
            if !self.counts.failed.iter().any(|name| name == &block) {
                self.counts.failed.push(block.clone());
            }
            self.rec.record(&block, "failed", note);
            self.say(&format!("{block} FAILED {note}"));
        }
    }

    fn fail_block(&mut self, name: &str, note: impl Into<String>) {
        self.counts.failed.push(name.to_string());
        self.rec.record(name, "failed", note);
    }

    fn has(&self, name: &str) -> bool {
        self.have.contains_key(name)
    }

    fn matches_target(&self, p: &ProgramBlocks) -> bool {
        if let Some(folder) = &self.program_folder {
            let want = sclbench_s7p::normalize_folder_id(folder);
            if let Some(f) = &p.folder {
                return sclbench_s7p::normalize_folder_id(f) == want;
            }
        }
        if !self.program_cpu.is_empty() {
            return p.program.name == self.program.name
                && p.cpu == self.program_cpu
                && (self.program_station.is_empty() || p.station == self.program_station);
        }
        p.program == self.program
    }

    /// The program's blocks read again (after a compile, a copy, a removal).
    fn reread(&mut self) {
        if self.session_ended() {
            return;
        }
        match self.s7.programs(None, &self.out) {
            Ok(programs) => {
                let found = programs.iter().find(|p| self.matches_target(p));
                let blocks = found.and_then(|p| p.blocks.as_ref());
                self.have.clear();
                self.held.clear();
                for b in blocks.into_iter().flatten() {
                    self.have.insert(b.name.clone(), b.is_scl);
                    self.held.insert(b.name.clone(), b.clone());
                }
                if self.session_ended() {
                    return;
                }
                self.may_be_absent
                    .retain(|name| !self.have.contains_key(name));
            }
            Err(e) => {
                if !self.session_ended() {
                    self.say(&format!("WARNING the blocks not read again: {e}"));
                }
            }
        }
    }

    /// The program's blocks read again for an audit: an error is returned, never stale names.
    fn relist(&mut self) -> Result<(), String> {
        if self.session_ended() {
            return Err(self.fatal());
        }
        let programs = self.s7.programs(None, &self.out);
        if self.session_ended() {
            return Err(self.fatal());
        }
        let programs = programs?;
        let found = programs
            .iter()
            .find(|p| self.matches_target(p))
            .ok_or_else(|| format!("the program {} is not listed", self.program.name))?;
        let blocks = found
            .blocks
            .as_ref()
            .ok_or_else(|| format!("the program {} has no Blocks folder", self.program.name))?;
        self.have.clear();
        self.held.clear();
        for b in blocks {
            self.have.insert(b.name.clone(), b.is_scl);
            self.held.insert(b.name.clone(), b.clone());
        }
        self.may_be_absent
            .retain(|name| !self.have.contains_key(name));
        Ok(())
    }

    /// Removes the blocks of `names` the program holds (one call); what stays is read again.
    fn remove_blocks(&mut self, names: &[String]) -> Result<(), String> {
        if self.session_ended() {
            return Err(self.fatal());
        }
        let held: Vec<String> = (names.iter()).filter(|n| self.has(n)).cloned().collect();
        if held.is_empty() {
            return Ok(());
        }
        self.pending_absent(&held);
        let removed = self.s7.remove_blocks(&self.program, &held, &self.out);
        if self.session_ended() {
            return Err(self.fatal());
        }
        self.reread();
        if let Err(e) = &removed {
            self.say(&format!("WARNING not removed {}: {e}", held.join(" ")));
        }
        removed
    }

    fn go(&mut self) -> Result<(), String> {
        let order = self.read_order()?;
        self.check_rights();
        if self.req.fix_project_language
            && let Some(line) = crate::step7::language::fix_copy(&self.req.project)?
        {
            self.say(&line);
        }
        let result = self.open(&order);
        self.phase(result)?;
        self.read_original_conflicts();
        if self.session_ended() {
            return Err(self.fatal());
        }
        let result = self.symbols();
        self.phase(result)?;
        self.copy_other();
        if self.session_ended() {
            return Err(self.fatal());
        }
        self.library(&order);
        if self.session_ended() {
            return Err(self.fatal());
        }
        self.prepare(&order);
        if self.session_ended() {
            return Err(self.fatal());
        }
        let instances =
            instances::Instances::find(&self.req.build, &order, &self.unwritten, |b| self.has(b));
        let instances = self.compile_instances(instances);
        if self.session_ended() {
            return Err(self.fatal());
        }
        let stamps = (self.req.compile_over).then(|| self.interface_stamps(&order));
        if self.session_ended() {
            return Err(self.fatal());
        }
        self.compile_order(&order);
        if self.session_ended() {
            return Err(self.fatal());
        }
        if let Some(stamps) = stamps {
            self.refresh_derived(&order, &stamps);
            if self.session_ended() {
                return Err(self.fatal());
            }
        }
        self.put_back();
        if self.session_ended() {
            return Err(self.fatal());
        }
        let drops: Vec<String> = (order.lines.iter())
            .filter(|l| l.how == How::Drop)
            .map(|l| l.block.clone())
            .collect();
        self.drop_blocks(&drops);
        if self.session_ended() {
            return Err(self.fatal());
        }
        self.clean_up(&instances);
        if self.session_ended() {
            return Err(self.fatal());
        }
        let mut saw_stamps = self.resolve_stamps(&order);
        if self.session_ended() {
            return Err(self.fatal());
        }
        if self.req.restamp && !self.stamp_failed {
            saw_stamps |= self.restamp(&order);
            if self.session_ended() {
                return Err(self.fatal());
            }
        }
        if !self.stamp_failed {
            self.audit_stamps();
            if self.session_ended() {
                return Err(self.fatal());
            }
        }
        if self.session_ended() {
            return Err(self.fatal());
        }
        self.finish_stamps(saw_stamps);
        if self.session_ended() {
            return Err(self.fatal());
        }
        self.ensure_order_present(&order);
        if self.session_ended() {
            return Err(self.fatal());
        }
        if let Some(e) = self.lost_error.take() {
            return Err(e);
        }
        let dropped = match drops.is_empty() {
            true => String::new(),
            false => format!(", dropped {}", self.counts.dropped),
        };
        let c = &self.counts;
        let recompiled = match c.recompiled {
            0 => String::new(),
            n => format!(", recompiled {n}"),
        };
        let line = format!(
            "compiled {}, failed {}, kept {}{dropped}{recompiled}",
            c.compiled,
            c.failed.len(),
            c.kept
        );
        self.say(&line);
        Ok(())
    }

    /// An import must never end with a block of the original absent. Any
    /// block of the order the import's source project (the original, or for
    /// a merged generate-other the other project) holds gets its original
    /// copied back and is recorded failed, whether an earlier phase already
    /// failed it or not -- a failed Add must not leave the project short of
    /// a block the original had. Blocks the order drops are meant to be
    /// absent.
    fn ensure_order_present(&mut self, order: &Order) {
        if self.session_ended() {
            return;
        }
        self.reread();
        if self.session_ended() {
            return;
        }
        let dropped: BTreeSet<&str> = (order.lines.iter())
            .filter(|l| l.how == How::Drop)
            .map(|l| l.block.as_str())
            .collect();
        let missing: Vec<String> = (order.lines.iter())
            .filter(|l| !dropped.contains(l.block.as_str()) && !self.has(&l.block))
            .filter(|l| match self.other_set.contains_key(&l.block) {
                true => self
                    .other
                    .as_ref()
                    .is_some_and(|s| s.blocks.contains(&l.block)),
                false => self
                    .original
                    .as_ref()
                    .is_some_and(|s| s.blocks.contains(&l.block)),
            })
            .map(|l| l.block.clone())
            .collect();
        if missing.is_empty() {
            return;
        }
        progress::step(Phase::Named("present"), Some(0), missing.len());
        for (i, name) in missing.iter().enumerate() {
            if self.session_ended() {
                return;
            }
            progress::step(Phase::Named("present"), Some(i + 1), missing.len());
            progress::item(name);
            let from_other = self.other_set.contains_key(name);
            let side = match from_other {
                true => self.other.clone(),
                false => self.original.clone(),
            };
            let prior: Option<String> = self
                .rec
                .list
                .iter()
                .rev()
                .find(|r| r.item == *name && r.outcome == "failed")
                .map(|r| r.note.clone());
            let outcome = match side {
                Some(side) if side.blocks.contains(name) => {
                    match self.copy(side.from(), std::slice::from_ref(name)).remove(0) {
                        Ok(_) => "missing at the end of the import: its original block copied back"
                            .to_string(),
                        Err(why) => format!(
                            "missing at the end of the import: copying its original back failed: {why}"
                        ),
                    }
                }
                Some(_) => "missing at the end of the import: not in the original".to_string(),
                None => {
                    "missing at the end of the import: no original project to copy it back from"
                        .to_string()
                }
            };
            if !self.counts.failed.iter().any(|n| n == name) {
                self.counts.failed.push(name.clone());
            }
            let note = match prior {
                Some(prior) => format!("{prior}; {outcome}"),
                None => outcome,
            };
            self.say(&format!("{name} FAILED {note}"));
            self.rec.record(name, "failed", note);
        }
        self.reread();
    }

    /// The order file read, each block's verb kept; a merged build's refused without `other`.
    fn read_order(&mut self) -> Result<Order, String> {
        let f = &self.req.order_file;
        let path = self.req.build.join(f);
        let bytes =
            std::fs::read(&path).map_err(|_| format!("no {f} in {}", self.req.build.display()))?;
        let order = Order::read(&crate::blocks::decode(&bytes));
        for l in &order.lines {
            self.rec.verbs.insert(l.block.clone(), l.how.verb());
        }
        let need = order.of_merge();
        if !need.is_empty() && self.req.other.is_none() {
            return Err(format!(
                "{f} is a merged build's ({} lines need --other, the upload project: {}); run again with --other",
                need.len(),
                need.join(", ")
            ));
        }
        // one with none of those lines still takes blocks from the upload as sources: a failed
        // one comes back from it, and without it from the original, the offline project
        if order.merged && self.req.other.is_none() {
            return Err(format!(
                "{f} is a merged build's: a failed source's block comes back from the upload; run again with --other"
            ));
        }
        self.other_set = (order.lines.iter())
            .filter(|l| matches!(l.how, How::CopyOther | How::GenerateOther))
            .map(|l| (l.block.clone(), l.how.clone()))
            .collect();
        Ok(order)
    }

    /// STEP 7 opens `NotiFile.dat` and `RegFile.dat` for writing on every change of a project:
    /// one the user may not write is retried 5 times with a 250 ms sleep, 2.6 s each (an import
    /// of 770 blocks took 2 h 47 min instead of 6 min). Said, the import goes on.
    fn check_rights(&mut self) {
        let Some(dir) = self.req.step7_dir.clone() else {
            return;
        };
        let user = std::env::var("USERNAME").unwrap_or_else(|_| "this user".into());
        for f in NOTIFY_FILES {
            let path = dir.join(f);
            if path.is_file() && !writable(&path) {
                let p = path.display();
                self.say(&format!(
                    "WARNING {p} is not writable by {user}: each change of the project waits 2.6 s for it; as an administrator: icacls \"{p}\" /grant *S-1-5-32-545:(M)"
                ));
            }
        }
    }

    /// The project's program, the original and the other project opened (only read).
    fn open(&mut self, order: &Order) -> Result<(), String> {
        let req = self.req;
        let project = crate::desktop::title::ProjectRef::from_path(&req.project.to_string_lossy());
        let shown = project.path.clone().unwrap_or_default();
        self.say(&format!("project {} ({shown})", project.name));
        let programs = match self.s7.programs(None, &self.out) {
            // a fresh copy: into the list, as `open` puts it
            Err(e) if e.contains(crate::step7::NOT_LISTED) => {
                let added = (self.s7.list_project(&self.out)).map_err(|a| format!("{e}; {a}"))?;
                self.say(&added);
                self.s7.programs(None, &self.out)
            }
            other => other,
        }
        .map_err(|e| format!("the project's programs: {e}"))?;
        let blocks: Vec<String> = order.lines.iter().map(|l| l.block.clone()).collect();
        let (p, best) = choose(
            &programs,
            req.program.as_deref(),
            req.program_folder.as_deref(),
            &blocks,
        )?;
        if !p.has_sources {
            return Err(format!(
                "program {} has no Sources folder: add one in SIMATIC Manager (Insert > S7 Software > Source Folder) and run again",
                p.program.name
            ));
        }
        self.program = p.program.clone();
        self.program_folder = p.folder.clone();
        let target_ambiguous = count_named_with_blocks(&programs, &p.program.name) >= 2;
        if target_ambiguous {
            self.program_station = p.station.clone();
            self.program_cpu = p.cpu.clone();
            self.s7
                .set_program_location(&self.program, &self.program_station, &self.program_cpu);
            self.s7.resolve_program(
                None,
                &self.program.name,
                &self.program_station,
                &self.program_cpu,
            )?;
        } else {
            self.program_station.clear();
            self.program_cpu.clear();
        }
        self.have = (p.blocks.iter().flatten())
            .map(|b| (b.name.clone(), b.is_scl))
            .collect();
        let line = format!(
            "program {}: {best} of {} blocks of the build there",
            p.program.name,
            blocks.len()
        );
        self.say(&line);
        if let Some(o) = &req.original {
            self.original = self.open_original(o)?;
        }
        if let Some(o) = &req.other {
            self.other = Some(self.open_other(o)?);
        }
        Ok(())
    }

    fn open_original(&mut self, path: &Path) -> Result<Option<Side>, String> {
        if same_place(path, &self.req.project) {
            return Err("--original is the project itself".into());
        }
        let programs =
            (self.s7.programs(Some(path), &self.out)).map_err(|e| format!("the original: {e}"))?;
        let name = &self.program.name;
        let p = pick_side_program(
            &programs,
            name,
            &self.program_station,
            &self.program_cpu,
            "the original",
            "--program-folder",
        )?
        .ok_or_else(|| format!("the original has no program named {name}"))?;
        // a program without a Blocks folder gives nothing back, as no original
        if p.blocks.is_none() {
            return Ok(None);
        }
        let program = name.clone();
        let orig_ambiguous = count_named_with_blocks(&programs, name) >= 2;
        let (station, cpu) = match orig_ambiguous {
            true => (p.station.clone(), p.cpu.clone()),
            false => (String::new(), String::new()),
        };
        let blocks = names(p);
        let project = match self.local_project("original", path, "original") {
            Ok(project) => project,
            Err(why) => {
                // a put-back is best effort: say before any compile that it cannot work
                self.say(&format!(
                    "WARNING the original cannot be put back from: {why}"
                ));
                return Ok(None);
            }
        };
        if orig_ambiguous {
            self.s7
                .set_side_location(&project, &program, &station, &cpu);
            self.s7
                .resolve_program(Some(&project), &program, &station, &cpu)?;
        }
        if let Err(why) = self.s7.original_ready(&project, &self.out) {
            self.say(&format!(
                "WARNING the original {} cannot be copied back from: {why}",
                project.display()
            ));
        }
        Ok(Some(Side {
            project,
            program,
            station,
            cpu,
            blocks,
        }))
    }

    /// The other project of a merged build: it may be the project itself when one project
    /// holds both programs, never the same program.
    fn open_other(&mut self, path: &Path) -> Result<Side, String> {
        let req = self.req;
        let xname = (req.other_program.clone()).unwrap_or_else(|| self.program.name.clone());
        if same_place(path, &req.project) && xname == self.program.name {
            return Err("--other is the project itself with the same program: name the upload's program with --other-program".into());
        }
        let programs =
            (self.s7.programs(Some(path), &self.out)).map_err(|e| format!("--other: {e}"))?;
        let found = if let Some(folder_id) = req.other_folder.as_deref() {
            Some(pick_by_folder(
                &programs,
                folder_id,
                req.other_program.as_deref(),
                "--other",
            )?)
        } else {
            let mut found = pick_side_program(
                &programs,
                &xname,
                &self.program_station,
                &self.program_cpu,
                "--other",
                "--other-folder",
            )?;
            if found.is_none() && req.other_program.is_none() {
                let with: Vec<&ProgramBlocks> =
                    programs.iter().filter(|p| p.blocks.is_some()).collect();
                if let [only] = with[..] {
                    found = Some(only);
                }
            }
            found
        };
        let Some(p) = found else {
            let hint = match req.other_program {
                None => " and not just one with a Blocks folder: name it with --other-program",
                Some(_) => "",
            };
            return Err(format!("--other has no program named {xname}{hint}"));
        };
        if p.blocks.is_none() {
            return Err(format!(
                "--other's program {} has no Blocks folder",
                p.program.name
            ));
        }
        let project = self.local_project("other project", path, "other")?;
        let other_ambiguous = count_named_with_blocks(&programs, &p.program.name) >= 2;
        let (station, cpu) = match other_ambiguous {
            true => (p.station.clone(), p.cpu.clone()),
            false => (String::new(), String::new()),
        };
        if other_ambiguous {
            self.s7
                .set_side_location(&project, &p.program.name, &station, &cpu);
            self.s7
                .resolve_program(Some(&project), &p.program.name, &station, &cpu)?;
        }
        let side = Side {
            project,
            program: p.program.name.clone(),
            station,
            cpu,
            blocks: names(p),
        };
        let other = crate::desktop::title::ProjectRef::from_path(&path.to_string_lossy());
        let line = format!(
            "other project {} ({}), program {}: {} blocks, {} taken from it",
            other.name,
            path.display(),
            side.program,
            side.blocks.len(),
            self.other_set.len()
        );
        self.say(&line);
        Ok(side)
    }

    /// A project read over COM that lives on a mapped or network drive (STEP 7 cannot open it
    /// there: `Projects.Add` gives a project with no programs), or whose `Global\Language`
    /// starts with a language STEP 7 has not installed and so refuses `Projects.Add`: copy it
    /// to a local folder of this run first, fixing the copy's language. The original is only
    /// read, never written. Other local projects stay where they are.
    fn local_project(&mut self, what: &str, path: &Path, slot: &str) -> Result<PathBuf, String> {
        let remote = staging::is_remote(path);
        let fix_language = crate::step7::language::needs_fix(path)?;
        if !remote && !fix_language {
            return Ok(path.to_path_buf());
        }
        let dest = staging::destination(&self.out, slot, path);
        staging::copy_project(path, &dest).map_err(|e| {
            format!(
                "{what} {}: cannot copy locally for STEP 7: {e}",
                path.display()
            )
        })?;
        let why = match remote {
            true => "is on a mapped or network drive",
            false => "needs a local copy whose Global\\Language starts with an installed language",
        };
        self.say(&format!(
            "{what} {} {why}: copied locally to {} for STEP 7",
            path.display(),
            dest.display()
        ));
        if let Some(line) = crate::step7::language::fix_copy(&dest)? {
            self.say(&format!("{what} copy {}: {line}", dest.display()));
        }
        Ok(dest)
    }

    /// Reads the original's time stamp conflict keys before any write, for the final
    /// comparison of what remains; absent or unreadable leaves that comparison unavailable.
    fn read_original_conflicts(&mut self) {
        let Some(side) = self.original.clone() else {
            return;
        };
        match self.s7.stamp_conflicts_from(&side.project, &side.program) {
            Ok(stamps) => {
                self.stamp_original_keys = Some(stamps::conflict_keys(&stamps));
            }
            Err(e) => {
                self.say(&format!(
                    "stamps: original conflicts not read ({e}): comparison unavailable"
                ));
            }
        }
    }

    /// The build's symbol table, before any source: mode 2 (an address the table names already
    /// takes the build's name; modes 0 and 1 gave the address a second symbol, oracle symimp3).
    fn symbols(&mut self) -> Result<(), String> {
        let sdf = self.req.build.join(SYMBOLS);
        if !sdf.is_file() {
            return Ok(());
        }
        progress::phase(Phase::Named("symbols"));
        let answer = self
            .s7
            .write_symbols(&self.program, &sdf, ImportFlag::AddressLeading, &self.out)
            .map_err(|e| format!("symbol import: {e}"))?;
        let line = match new_symbols(&answer) {
            Some(n) => format!("symbols imported ({n} new)"),
            None if answer.trim().starts_with("symbols imported") => answer.trim().to_string(),
            None => format!("symbols imported: {}", answer.trim()),
        };
        self.say(&line);
        Ok(())
    }

    /// Every `generate` and `generate-other` block's source written before any compile
    /// ([`generated::prepare`], one GenerateSource for them all, none for a block compiled from
    /// SCL or with the build's declarations that will be put back); what will not compile is
    /// kept as it is.
    fn prepare(&mut self, order: &Order) {
        let mut blocks: Vec<String> = Vec::new();
        for l in order.lines.iter().filter(|l| l.how.generates()) {
            if !blocks.contains(&l.block) {
                blocks.push(l.block.clone());
            }
        }
        if blocks.is_empty() {
            return;
        }
        let (held, absent): (Vec<String>, Vec<String>) =
            blocks.into_iter().partition(|b| self.has(b));
        for b in absent {
            (self.unwritten).insert(b, generated::NOT_IN_PROJECT.into());
        }
        let scl: BTreeSet<String> = (held.iter())
            .filter(|b| self.have.get(*b) == Some(&true))
            .cloned()
            .collect();
        let put_back: BTreeSet<String> = (order.lines.iter())
            .filter(|l| l.how.generates())
            .filter(|l| {
                let side = match l.how == How::GenerateOther {
                    true => &self.other,
                    false => &self.original,
                };
                side.as_ref()
                    .is_some_and(|side| side.blocks.contains(&l.block))
            })
            .map(|l| l.block.clone())
            .collect();
        progress::step(Phase::Generate, None, held.len());
        let dir = self.req.build.join("generated");
        let prepared = generated::prepare(
            self.s7,
            &self.program,
            &held,
            &scl,
            &put_back,
            &self.req.build,
            &dir,
        );
        for p in prepared {
            if let Some(note) = &p.note {
                self.say(&format!("{} generated: {note}", p.block));
            }
            if let Err(why) = p.file {
                self.unwritten.insert(p.block, why);
            }
        }
    }
}

/// The files STEP 7 writes on every change of a project and every download
/// (`Siemens\Step7` under Program Files): without the users' right to write them each change
/// waits 2.6 s (an import of 770 blocks: 2 h 47 min instead of 6 min).
pub const NOTIFY_FILES: [&str; 2] = ["NotiFile.dat", "RegFile.dat"];

/// `Siemens\Step7` under Program Files (x86), else under Program Files.
pub fn step7_dir() -> Option<std::path::PathBuf> {
    ["ProgramFiles(x86)", "ProgramFiles"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .map(|base| std::path::PathBuf::from(base).join("Siemens").join("Step7"))
        .find(|d| d.is_dir())
}

/// A file opened for writing, nothing written: whether this user may change it.
pub fn writable(path: &std::path::Path) -> bool {
    std::fs::OpenOptions::new().append(true).open(path).is_ok()
}

#[cfg(test)]
mod tests;
