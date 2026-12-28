//! Updating an SCL source after "Take from CPU": the CPU block is lifted with
//! `sclbench project lift` (`--report` gives the compiler option the code shows), the block's
//! fragment in the `.scl` (with the compiler option line before it) is replaced on the byte
//! range `sclbench_awl::split_source` gives it, the whole source is compiled in a fresh scratch
//! copy and all blocks of the source are compared with the project, and only then the source
//! is added back without compiling, checked with `project sources --diff` and the sync copy
//! written. A refusal or difference leaves the project's source untouched and goes into the
//! status as `stale`.

use super::common::{dependency_edges, hides_code, unit_block_name, unit_text};
use super::source::{self, SourceKind, SourceRef};
use crate::blocks::decode_cp1252;
use crate::desktop::online_diff::Origin;
use crate::desktop::online_diff::{SourceState, SourceUpdate};
use crate::desktop::selection::ProgramRef;
use crate::desktop::title::ProjectRef;
use crate::ops::export::fragment::{self, Options, option_line, parse_pragma};
use crate::ops::sclbench_exe::{Sclbench, why};
use crate::progress::{self, Phase};
use crate::step7::{ComSetup, Step7};
use sclbench_awl::{UnitKind, split_source};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The lifted text and the `Scl_CreateDebugInfo` option the lifter's report names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Lifted {
    pub text: String,
    pub debug_info: bool,
}

/// What the scratch compile check needs.
pub(super) struct CompileRequest<'a> {
    pub project: &'a Path,
    pub program: &'a ProgramRef,
    pub source_name: &'a str,
    /// The updated source file to add and compile in the scratch copy.
    pub staged: &'a Path,
    /// The old source's bytes, to compile when the new source differs from the project.
    pub backup: &'a Path,
    pub out: &'a Path,
}

/// The external steps of the SCL pipeline; tests replace it with a fake.
pub(super) trait Runner {
    fn lift(&mut self, scratch: &Path, block: &str, out: &Path) -> Result<Lifted, String>;
    /// The DB's text from the DB text route (declarations, start values) of the project.
    fn db_text(
        &mut self,
        project: &Path,
        folder: Option<&str>,
        block: &str,
    ) -> Result<String, String>;
    /// Compiles the new source in a fresh scratch copy and returns every block that then
    /// differs from the project (empty: all equal).
    fn compile_check(
        &mut self,
        req: &CompileRequest<'_>,
        progress: &mut dyn FnMut(&str),
    ) -> Result<Vec<DiffRow>, String>;
    /// Compiles the source's old bytes in its own fresh scratch copy: what differs from the
    /// project there, and what differs between the old and the new compile.
    fn compile_old(
        &mut self,
        req: &CompileRequest<'_>,
        progress: &mut dyn FnMut(&str),
    ) -> Result<OldCheck, String>;
    fn add_source(
        &mut self,
        program: &ProgramRef,
        name: &str,
        file: &Path,
        out: &Path,
    ) -> Result<(), String>;
    /// The source read back from the project after `add_source` equals the staged bytes.
    fn check_source(
        &mut self,
        project: &Path,
        program: &ProgramRef,
        name: &str,
        staged: &Path,
    ) -> Result<(), String>;
}

/// One block verify reports as not equal.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct DiffRow {
    pub block: String,
    pub status: String,
    pub differs: Vec<String>,
}

impl DiffRow {
    fn describe(&self) -> String {
        if self.differs.is_empty() {
            format!("{} {}", self.block, self.status)
        } else {
            format!(
                "{} {}: {}",
                self.block,
                self.status,
                self.differs.join(", ")
            )
        }
    }
}

/// The old source's compile against the project and against the new compile.
#[derive(Debug, Clone, Default)]
pub(super) struct OldCheck {
    pub old_vs_project: Vec<DiffRow>,
    pub old_vs_new: Vec<DiffRow>,
}

/// What updating the SCL source needs.
pub(super) struct SclUpdate<'a> {
    pub project_dir: &'a Path,
    pub program: &'a ProgramRef,
    pub block: &'a str,
    pub source: SourceRef,
    pub symbols: &'a BTreeMap<String, String>,
    pub scratch: &'a Path,
    /// The program inside the scratch copy the blocks are lifted from.
    pub scratch_program: &'a ProgramRef,
    /// Blocks in step before this update: their unchanged units keep their match evidence.
    pub before_in_step: &'a std::collections::BTreeSet<String>,
    pub out: &'a Path,
    pub progress: &'a mut dyn FnMut(&str),
    /// What the linked `.sclb` keeps as originals, when known.
    pub linked_keeps: Option<&'a crate::ops::sclb::LinkedKeeps>,
}

/// How a compile error of the scratch copy begins, unlike a failure to make the copy.
const COMPILE_ERROR: &str = "compile in scratch: ";

/// The real runner: `sclbench` for lift/verify, a fresh STEP 7 session for the scratch
/// compile, and the daemon's existing COM session for the project write.
pub(super) struct ComRunner<'a> {
    pub com: &'a mut dyn Step7,
    pub exe: &'a Path,
    pub setup: ComSetup,
    pub project: &'a ProjectRef,
    pub folder: Option<String>,
    pub names_from: String,
    pub origin: Origin,
}

impl Runner for ComRunner<'_> {
    fn lift(&mut self, scratch: &Path, block: &str, out: &Path) -> Result<Lifted, String> {
        let report = out.join("lift-report.jsonl");
        let _ = std::fs::remove_file(&report);
        let mut args = vec![
            "project".to_string(),
            "lift".to_string(),
            scratch.display().to_string(),
            block.to_string(),
        ];
        if let Some(folder) = &self.folder {
            args.extend(["--folder".to_string(), folder.clone()]);
        }
        if !self.names_from.is_empty() {
            args.extend(["--names-from".to_string(), self.names_from.clone()]);
        }
        args.extend(["--report".to_string(), report.display().to_string()]);
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let ran = Sclbench {
            exe: self.exe.to_path_buf(),
        }
        .run(&refs)?;
        match ran.code {
            Some(0) => {
                let debug_info = report_debug_info(&report, block)?;
                if ran.stdout.trim().is_empty() {
                    return Err("sclbench returned empty text for the reconstructed block".into());
                }
                Ok(Lifted {
                    text: ran.stdout,
                    debug_info,
                })
            }
            Some(3) => Err(last_line(&ran.stderr)
                .map(|line| readable_refusal(&line))
                .unwrap_or_else(|| "cannot reconstruct the block".into())),
            _ => Err(why(&ran, "reconstruct")),
        }
    }

    fn db_text(
        &mut self,
        project: &Path,
        folder: Option<&str>,
        block: &str,
    ) -> Result<String, String> {
        let mut args = vec![
            "project".to_string(),
            "stl".to_string(),
            project.display().to_string(),
            block.to_string(),
        ];
        if let Some(folder) = folder {
            args.extend(["--folder".to_string(), folder.to_string()]);
        }
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let ran = Sclbench {
            exe: self.exe.to_path_buf(),
        }
        .run(&refs)?;
        match ran.code {
            Some(0) if !ran.stdout.trim().is_empty() => Ok(ran.stdout),
            Some(3) => Err(last_line(&ran.stderr).unwrap_or_else(|| "cannot decode the DB".into())),
            _ => Err(why(&ran, "stl")),
        }
    }

    fn compile_check(
        &mut self,
        req: &CompileRequest<'_>,
        progress: &mut dyn FnMut(&str),
    ) -> Result<Vec<DiffRow>, String> {
        let verify_dir = self.compile_in_scratch(req, req.staged, "scl-verify", progress)?;
        progress(&format!("comparing with {}…", self.origin.take_source()));
        progress::phase(Phase::Named("online-compare"));
        verify_rows(self.exe, req.project, &verify_dir, self.folder.as_deref())
    }

    fn compile_old(
        &mut self,
        req: &CompileRequest<'_>,
        progress: &mut dyn FnMut(&str),
    ) -> Result<OldCheck, String> {
        let old_dir = self.compile_in_scratch(req, req.backup, "scl-verify-old", progress)?;
        let new_dir = req.out.join("scl-verify");
        let old_vs_project = verify_rows(self.exe, req.project, &old_dir, self.folder.as_deref())?;
        let old_vs_new = verify_rows(self.exe, &old_dir, &new_dir, self.folder.as_deref())?;
        Ok(OldCheck {
            old_vs_project,
            old_vs_new,
        })
    }

    fn add_source(
        &mut self,
        program: &ProgramRef,
        name: &str,
        file: &Path,
        out: &Path,
    ) -> Result<(), String> {
        self.com.add_source(program, name, file, out)
    }

    fn check_source(
        &mut self,
        project: &Path,
        program: &ProgramRef,
        name: &str,
        staged: &Path,
    ) -> Result<(), String> {
        let got = source::read_source_bytes(project, program, name)?;
        let want = std::fs::read(staged).map_err(|e| format!("{}: {e}", staged.display()))?;
        if got != want {
            return Err(format!(
                "source {name} read back from the project differs from what was written"
            ));
        }
        Ok(())
    }
}

impl ComRunner<'_> {
    /// A fresh scratch copy of the project with `source` added and compiled; returns its path.
    fn compile_in_scratch(
        &self,
        req: &CompileRequest<'_>,
        source: &Path,
        subdir: &str,
        progress: &mut dyn FnMut(&str),
    ) -> Result<std::path::PathBuf, String> {
        let dir = req.out.join(subdir);
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        crate::step7::online::prepare_listed_scratch(req.project, &dir)
            .map(|_| ())
            .map_err(|e| format!("new scratch copy: {e}"))?;
        let scratch = ProjectRef {
            name: format!("{} (scl verify)", self.project.name),
            path: Some(dir.display().to_string()),
            online: false,
        };
        let mut com = crate::step7::session::connect(self.setup.clone(), scratch);
        let cout = req.out.join(format!("{subdir}-out"));
        if cout.exists() {
            std::fs::remove_dir_all(&cout).map_err(|e| format!("{}: {e}", cout.display()))?;
        }
        std::fs::create_dir_all(&cout).map_err(|e| format!("{}: {e}", cout.display()))?;
        com.list_project(&cout)
            .map_err(|e| format!("scratch in STEP 7 list: {e}"))?;
        progress("compiling in scratch…");
        progress::phase(Phase::Named("online-compile"));
        com.add_source(req.program, req.source_name, source, &cout)
            .map_err(|e| format!("add_source in scratch: {e}"))?;
        if let Err(error) = com.compile_source(req.program, req.source_name, false, &cout) {
            let errors = crate::step7::read_compile_errors(&cout, req.source_name);
            let reason = errors.first().map(|e| e.format_short()).unwrap_or(error);
            return Err(format!("{COMPILE_ERROR}{reason}"));
        }
        Ok(dir)
    }
}

/// `sclbench project lift --report`: the block's line, its `pragma` (`Scl_CreateDebugInfo`).
fn report_debug_info(path: &Path, block: &str) -> Result<bool, String> {
    #[derive(serde::Deserialize)]
    struct Row {
        #[serde(default)]
        block: String,
        #[serde(default)]
        status: String,
        #[serde(default)]
        pragma: Option<bool>,
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("reconstruct report {}: {e}", path.display()))?;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let row: Row = serde_json::from_str(line)
            .map_err(|e| format!("reconstruct report {}: {e}", path.display()))?;
        if !row.block.eq_ignore_ascii_case(block) {
            continue;
        }
        if row.status != "lifted" {
            return Err(format!("reconstruct report: {} {}", row.block, row.status));
        }
        return row
            .pragma
            .ok_or_else(|| format!("reconstruct report: {} has no pragma", row.block));
    }
    Err(format!(
        "reconstruct report {}: no row for {block}",
        path.display()
    ))
}

/// A lift refusal from the CLI's machine form to words: `DeclarationType { name: "X" }`
/// becomes a declaration of type X not supported yet; `NotScl { language: Db }` becomes not
/// written in SCL (Db).
fn readable_refusal(why: &str) -> String {
    if let Some((head, rest)) = why.split_once("DeclarationType { name: \"")
        && let Some((name, tail)) = rest.split_once("\" }")
    {
        let head = head.trim_end();
        return if head.is_empty() {
            format!("a declaration of type {name}, not supported yet{tail}")
        } else {
            format!("{head} a declaration of type {name}, not supported yet{tail}")
        };
    }
    if let Some((head, rest)) = why.split_once("NotScl { language: ")
        && let Some((lang, tail)) = rest.split_once(" }")
    {
        let head = head.trim_end();
        let note = format!("not written in SCL ({lang}){tail}");
        return if head.is_empty() {
            note
        } else {
            format!("{head} {note}")
        };
    }
    why.to_string()
}

fn last_line(text: &str) -> Option<String> {
    text.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.trim().to_string())
}

/// Compares the blocks compiled in the scratch copy with the project: every block the source
/// defines and every other block must be equal (code and interface; `verify` ignores ADDINFO),
/// and the target block equals the project's block, which `copy_block` just took from the CPU.
fn verify_rows(
    exe: &Path,
    project: &Path,
    verify_dir: &Path,
    folder: Option<&str>,
) -> Result<Vec<DiffRow>, String> {
    #[derive(serde::Deserialize)]
    struct Doc {
        #[serde(default)]
        blocks: Vec<Row>,
    }
    #[derive(serde::Deserialize)]
    struct Row {
        #[serde(default)]
        block: String,
        #[serde(default)]
        status: String,
        #[serde(default)]
        differs: Vec<String>,
    }
    let mut args = vec![
        "verify".to_string(),
        project.display().to_string(),
        verify_dir.display().to_string(),
        "--json".to_string(),
    ];
    if let Some(folder) = folder {
        args.extend([
            "--folder".to_string(),
            folder.to_string(),
            "--new-folder".to_string(),
            folder.to_string(),
        ]);
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = Sclbench {
        exe: exe.to_path_buf(),
    }
    .run(&refs)?;
    if !matches!(ran.code, Some(0) | Some(1)) {
        return Err(why(&ran, "verify"));
    }
    let doc: Doc = serde_json::from_str(ran.stdout.trim())
        .map_err(|e| format!("sclbench verify JSON: {e}"))?;
    Ok(doc
        .blocks
        .into_iter()
        .filter(|r| r.status != "equal")
        .map(|r| DiffRow {
            block: r.block,
            status: r.status,
            differs: r.differs,
        })
        .collect())
}

/// Replaces the block's fragment in `original`: the body takes the block's line endings and
/// cp1252, and the compiler option line in effect at the block is changed only when its four
/// options differ from `options_line` (the block's own line is rewritten, else a line is
/// inserted before it); a later option line keeps the old line out of the neighbour's effect.
/// Everything else stays byte for byte.
#[cfg(test)]
pub(super) fn replace_scl_fragment(
    original: &[u8],
    block: &str,
    options_line: &str,
    body: &str,
    symbols: &BTreeMap<String, String>,
) -> Result<Vec<u8>, String> {
    replace_scl_fragment_with_info(original, block, options_line, body, symbols)
        .map(|(bytes, _)| bytes)
}

pub(super) fn replace_scl_fragment_with_info(
    original: &[u8],
    block: &str,
    options_line: &str,
    body: &str,
    symbols: &BTreeMap<String, String>,
) -> Result<(Vec<u8>, Vec<String>), String> {
    replace_scl_fragment_opt(original, block, Some(options_line), body, symbols)
}

/// A DB has no compiler option line: an existing one before it stays untouched and none is
/// inserted.
pub(super) fn replace_scl_fragment_db(
    original: &[u8],
    block: &str,
    body: &str,
    symbols: &BTreeMap<String, String>,
) -> Result<Vec<u8>, String> {
    replace_scl_fragment_opt(original, block, None, body, symbols).map(|(bytes, _)| bytes)
}

fn replace_scl_fragment_opt(
    original: &[u8],
    block: &str,
    options_line: Option<&str>,
    body: &str,
    symbols: &BTreeMap<String, String>,
) -> Result<(Vec<u8>, Vec<String>), String> {
    fragment::replace_unit_with_options(original, block, options_line, body, symbols, false)
}

/// The lifted text with its own pragma removed, and its options; `report_debug` is the
/// lifter's `pragma` from `--report` (the `Scl_CreateDebugInfo` it read from the code).
pub(super) fn lifted_body(text: &str, report_debug: bool) -> (String, Options) {
    let first_end = text.find('\n');
    let first = first_end.map_or(text, |at| &text[..at]);
    let trimmed = first.trim();
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        let options = Options {
            debug_info: report_debug,
            ..parse_pragma(trimmed)
        };
        let body = first_end.map_or("", |at| &text[at + 1..]);
        (body.to_string(), options)
    } else {
        let options = Options {
            debug_info: report_debug,
            ..Options::default()
        };
        (text.to_string(), options)
    }
}

/// A source unit that names a block, in source order.
struct SourceUnit {
    name: String,
    kind: UnitKind,
}

/// One block's fragment text and the compiler option line it carries.
struct PreparedText {
    body: String,
    options_line: Option<String>,
}

/// The single-unit attempt's context, passed to the outcome resolver.
struct PendingUpdate<'a> {
    src: &'a SourceRef,
    units: &'a [SourceUnit],
    backup: &'a Path,
    target: &'a PreparedText,
    single_raw: Vec<u8>,
    staged: PathBuf,
}

/// What a successful update (single or grouped) produced.
struct Applied {
    raw: Vec<u8>,
    stale: Vec<String>,
    members: Vec<String>,
    others: Vec<String>,
    staged: std::path::PathBuf,
}

enum CheckResult {
    Accepted {
        stale: Vec<String>,
    },
    Refused {
        detail: String,
        differing: Vec<String>,
        group_may_help: bool,
    },
}

/// The first kept member of `members`, with the refusal naming it and the `.sclb`.
fn kept_member_refusal<'a>(
    req: &SclUpdate<'_>,
    members: impl IntoIterator<Item = &'a String>,
) -> Option<String> {
    let keeps = req.linked_keeps?;
    let folder = crate::s7p_read::program_folder(req.project_dir, Some(req.program));
    for block in members {
        if let Some(why) = keeps.refusal(folder.as_deref(), block) {
            return Some(why);
        }
    }
    None
}

/// The whole SCL update after the block was copied from the CPU.
pub(super) fn update_after_copy(
    runner: &mut dyn Runner,
    mut req: SclUpdate<'_>,
) -> Result<SourceUpdate, String> {
    let src = req.source.clone();
    let (units, target_kind) = match prepare_source(&req, &src) {
        Ok(found) => found,
        Err(update) => return Ok(update),
    };
    let target_name = req.block.to_string();
    if let Some(why) = kept_member_refusal(&req, std::iter::once(&target_name)) {
        return Ok(refuse(req.project_dir, req.program, req.block, &src, why));
    }
    let backup = backup_source(&req, &src)?;
    progress::phase(Phase::Named("online-reconstruct"));
    (req.progress)("reconstructing block…");
    let target = match prepare_text(runner, &req, &src, req.block, target_kind) {
        Ok(prepared) => prepared,
        Err(update) => return Ok(update),
    };
    let (single_raw, single_leaks) = match apply_fragment(&src.raw, req.block, &target, &req) {
        Ok(done) => done,
        Err(why) => {
            return Ok(refuse(
                req.project_dir,
                req.program,
                req.block,
                &src,
                format!("replacing fragment in {}: {why}", src.file_name),
            ));
        }
    };
    let staged = source::stage_source(req.out, &src.name, SourceKind::Scl, &single_raw)?;
    let compile = CompileRequest {
        project: req.project_dir,
        program: req.program,
        source_name: &src.name,
        staged: &staged,
        backup: &backup,
        out: req.out,
    };
    let compiled = runner.compile_check(&compile, req.progress);
    let target_members: BTreeSet<String> = [req.block.to_ascii_uppercase()].into_iter().collect();
    let single_leaks = if single_leaks.is_empty() {
        Vec::new()
    } else {
        vec![(req.block.to_string(), single_leaks)]
    };
    let checked = match compiled {
        Ok(differing) => check_differences(
            runner,
            &compile,
            req.progress,
            &differing,
            &target_members,
            &single_leaks,
        ),
        Err(why) => compile_refused(&why, Vec::new()),
    };
    let pending = PendingUpdate {
        src: &src,
        units: &units,
        backup: &backup,
        target: &target,
        single_raw,
        staged,
    };
    let applied = match resolve_outcome(runner, &mut req, pending, checked) {
        Ok(applied) => applied,
        Err(update) => return Ok(update),
    };
    finish_update(runner, &mut req, &src, applied, &backup)
}

fn resolve_outcome(
    runner: &mut dyn Runner,
    req: &mut SclUpdate<'_>,
    pending: PendingUpdate<'_>,
    checked: CheckResult,
) -> Result<Applied, SourceUpdate> {
    let PendingUpdate {
        src,
        units,
        backup,
        target,
        single_raw,
        staged,
    } = pending;
    match checked {
        CheckResult::Accepted { stale } => Ok(Applied {
            raw: single_raw,
            stale,
            members: vec![req.block.to_string()],
            others: Vec::new(),
            staged,
        }),
        CheckResult::Refused {
            detail,
            differing,
            group_may_help,
        } => {
            if !group_may_help {
                return Err(refuse(req.project_dir, req.program, req.block, src, detail));
            }
            let mut roots: BTreeSet<String> = differing
                .iter()
                .map(|name| name.to_ascii_uppercase())
                .collect();
            roots.insert(req.block.to_ascii_uppercase());
            let others = group_member_names(req, src, units, &roots);
            if others.is_empty() {
                return Err(refuse(req.project_dir, req.program, req.block, src, detail));
            }
            if let Some(why) = kept_member_refusal(req, others.iter()) {
                return Err(refuse(req.project_dir, req.program, req.block, src, why));
            }
            try_group(runner, req, src, units, backup, target, &others)
                .map_err(|detail| refuse(req.project_dir, req.program, req.block, src, detail))
        }
    }
}

fn finish_update(
    runner: &mut dyn Runner,
    req: &mut SclUpdate<'_>,
    src: &SourceRef,
    applied: Applied,
    backup: &Path,
) -> Result<SourceUpdate, String> {
    write_source(runner, req, src, &applied.staged, backup)?;
    let targets: BTreeSet<String> = applied
        .members
        .iter()
        .map(|member| member.to_ascii_uppercase())
        .collect();
    match super::evidence::record_update_targets(
        req.project_dir,
        req.program,
        &src.file_name,
        &src.raw,
        &applied.raw,
        &targets,
        req.symbols,
        req.before_in_step,
    ) {
        Ok(recorded) => {
            for member in &applied.members {
                if let Some(content) = recorded.contents.get(&member.to_ascii_uppercase()) {
                    super::status::remember_match(
                        req.project_dir,
                        &recorded.program,
                        member,
                        &src.file_name,
                        &applied.raw,
                        content,
                    );
                }
            }
        }
        Err(why) => {
            crate::ops::sclbench_exe::daemon_log(&format!("source match evidence: {why}"));
        }
    }
    let mut detail = "updated".to_string();
    if !applied.others.is_empty() {
        detail.push_str(&format!(" (with {})", applied.others.join(", ")));
    }
    if !applied.stale.is_empty() {
        detail.push_str(&format!(
            "; already stale before this update, left as they were: {}",
            applied.stale.join(", ")
        ));
    }
    Ok(SourceUpdate {
        state: SourceState::Match,
        detail,
        updated: true,
        file: Some(src.file_name.clone()),
        with: applied.others,
    })
}

fn prepare_source(
    req: &SclUpdate<'_>,
    src: &SourceRef,
) -> Result<(Vec<SourceUnit>, UnitKind), SourceUpdate> {
    let old_text =
        fragment::unit_of(&src.raw, req.block, req.symbols).map(|u| decode_cp1252(&u.source));
    if old_text.as_deref().is_some_and(hides_code) {
        return Err(SourceUpdate {
            state: SourceState::Unchecked,
            detail: "KNOW_HOW_PROTECT — source not updated".into(),
            updated: false,
            file: Some(src.file_name.clone()),
            with: Vec::new(),
        });
    }
    let split = split_source(&src.raw);
    let mut units: Vec<SourceUnit> = Vec::new();
    let mut target_kind = None;
    for unit in &split.units {
        let ident = unit_text(&unit.identifier);
        match unit_block_name(&ident, req.symbols) {
            Some(name) => {
                if name.eq_ignore_ascii_case(req.block) {
                    target_kind = Some(unit.kind);
                }
                if !units.iter().any(|b| b.name.eq_ignore_ascii_case(&name)) {
                    units.push(SourceUnit {
                        name,
                        kind: unit.kind,
                    });
                }
            }
            None => {
                return Err(refuse(
                    req.project_dir,
                    req.program,
                    req.block,
                    src,
                    format!("cannot identify block {ident} in source"),
                ));
            }
        }
    }
    if !units.iter().any(|b| b.name.eq_ignore_ascii_case(req.block)) {
        return Err(refuse(
            req.project_dir,
            req.program,
            req.block,
            src,
            format!("block {} not found in source", req.block),
        ));
    }
    let Some(kind) = target_kind else {
        return Err(refuse(
            req.project_dir,
            req.program,
            req.block,
            src,
            format!("block {} not found in source", req.block),
        ));
    };
    if kind == UnitKind::OrganizationBlock {
        return Err(refuse(
            req.project_dir,
            req.program,
            req.block,
            src,
            "cannot reconstruct: an OB in SCL cannot be updated from the taken block (only FCs and FBs are lifted)".into(),
        ));
    }
    Ok((units, kind))
}

fn backup_source(req: &SclUpdate<'_>, src: &SourceRef) -> Result<std::path::PathBuf, String> {
    let backup_dir = req.out.join("source-backup");
    std::fs::create_dir_all(&backup_dir).map_err(|e| format!("{}: {e}", backup_dir.display()))?;
    let backup = backup_dir.join(&src.file_name);
    std::fs::write(&backup, &src.raw).map_err(|e| format!("{}: {e}", backup.display()))?;
    Ok(backup)
}

fn prepare_text(
    runner: &mut dyn Runner,
    req: &SclUpdate<'_>,
    src: &SourceRef,
    block: &str,
    kind: UnitKind,
) -> Result<PreparedText, SourceUpdate> {
    let prepared = match prepare_unit_text(runner, req, block, kind) {
        Ok(text) => text,
        Err(why) => {
            return Err(refuse(
                req.project_dir,
                req.program,
                req.block,
                src,
                format!("cannot reconstruct: {why}"),
            ));
        }
    };
    Ok(prepared)
}

fn prepare_unit_text(
    runner: &mut dyn Runner,
    req: &SclUpdate<'_>,
    block: &str,
    kind: UnitKind,
) -> Result<PreparedText, String> {
    if kind == UnitKind::DataBlock {
        let folder = crate::s7p_read::program_folder(req.project_dir, Some(req.program));
        let text = runner.db_text(req.project_dir, folder.as_deref(), block)?;
        return Ok(PreparedText {
            body: text,
            options_line: None,
        });
    }
    let lifted = runner.lift(req.scratch, block, req.out)?;
    let (body, options) = lifted_body(&lifted.text, lifted.debug_info);
    Ok(PreparedText {
        body,
        options_line: Some(option_line(options)),
    })
}

fn apply_fragment(
    raw: &[u8],
    block: &str,
    text: &PreparedText,
    req: &SclUpdate<'_>,
) -> Result<(Vec<u8>, Vec<String>), String> {
    match &text.options_line {
        Some(options_line) => {
            replace_scl_fragment_with_info(raw, block, options_line, &text.body, req.symbols)
        }
        None => replace_scl_fragment_db(raw, block, &text.body, req.symbols)
            .map(|bytes| (bytes, Vec::new())),
    }
}

/// A compile that ended without blocks to compare. An SCL error may come from another unit's
/// old text (it still names the taken block's old parameters), which a group update replaces;
/// a failure of STEP 7 itself does not.
fn compile_refused(why: &str, differing: Vec<String>) -> CheckResult {
    CheckResult::Refused {
        detail: format!("recompile differs: {why}"),
        differing,
        group_may_help: why.starts_with(COMPILE_ERROR),
    }
}

fn check_differences(
    runner: &mut dyn Runner,
    compile: &CompileRequest<'_>,
    progress: &mut dyn FnMut(&str),
    differing: &[DiffRow],
    members: &BTreeSet<String>,
    leaks: &[(String, Vec<String>)],
) -> CheckResult {
    let names: Vec<String> = differing.iter().map(|row| row.block.clone()).collect();
    if differing.is_empty() {
        return CheckResult::Accepted { stale: Vec::new() };
    }
    if let Some(row) = differing
        .iter()
        .find(|row| members.contains(&row.block.to_ascii_uppercase()))
    {
        return CheckResult::Refused {
            detail: format!("recompile differs: {}", row.describe()),
            differing: names,
            group_may_help: true,
        };
    }
    let old = match runner.compile_old(compile, progress) {
        Ok(old) => old,
        Err(why) => {
            return compile_refused(&why, names);
        }
    };
    let mut stale = Vec::new();
    for row in differing {
        let was_stale = old
            .old_vs_project
            .iter()
            .any(|r| r.block.eq_ignore_ascii_case(&row.block));
        let changed = old
            .old_vs_new
            .iter()
            .any(|r| r.block.eq_ignore_ascii_case(&row.block));
        if !was_stale || changed {
            return CheckResult::Refused {
                detail: refusal_detail(row, leaks),
                differing: names,
                group_may_help: true,
            };
        }
        stale.push(row.block.clone());
    }
    CheckResult::Accepted { stale }
}

fn refusal_detail(row: &DiffRow, leaks: &[(String, Vec<String>)]) -> String {
    let mut detail = format!("recompile differs: {}", row.describe());
    for (member, leaked_to) in leaks {
        if leaked_to
            .iter()
            .any(|other| other.eq_ignore_ascii_case(&row.block))
        {
            detail.push_str(&format!(
                "; the option line of {member} also applies to {}, which has none of its own",
                row.block
            ));
        }
    }
    detail
}

fn group_member_names(
    req: &SclUpdate<'_>,
    src: &SourceRef,
    units: &[SourceUnit],
    roots: &BTreeSet<String>,
) -> Vec<String> {
    let snap = crate::s7p_read::read_project(req.project_dir).ok();
    let records = super::evidence::read_not_updated_for_project(req.project_dir);
    let valid = super::evidence::valid_not_updated_blocks(
        &records,
        snap.as_ref(),
        Some(req.program),
        &src.file_name,
    );
    if valid.is_empty() {
        return Vec::new();
    }
    let Some(blocks) = super::hints::project_blocks(req.project_dir, Some(req.program)) else {
        return Vec::new();
    };
    let edges = dependency_edges(&blocks);
    let reachable = reachable_blocks(&edges, roots, &valid);
    let Ok((_, project_fp)) = crate::s7p_read::block_fingerprints(req.project_dir, req.program)
    else {
        return Vec::new();
    };
    let Ok((_, scratch_fp)) = crate::s7p_read::block_fingerprints(req.scratch, req.scratch_program)
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for unit in units {
        let key = unit.name.to_ascii_uppercase();
        if key == req.block.to_ascii_uppercase()
            || !valid.contains(&key)
            || !reachable.contains(&key)
            || !matches!(
                unit.kind,
                UnitKind::DataBlock | UnitKind::Function | UnitKind::FunctionBlock
            )
        {
            continue;
        }
        let hidden = fragment::unit_of(&src.raw, &unit.name, req.symbols)
            .map(|u| hides_code(&decode_cp1252(&u.source)))
            .unwrap_or(false);
        if hidden {
            continue;
        }
        let (Some(project), Some(scratch)) = (project_fp.get(&key), scratch_fp.get(&key)) else {
            continue;
        };
        if project != scratch {
            continue;
        }
        out.push(unit.name.clone());
    }
    out
}

/// The `candidates` connected to `roots` through each other. Other blocks do not connect: an
/// OB calling every block would make them all related.
fn reachable_blocks(
    edges: &BTreeMap<String, BTreeSet<String>>,
    roots: &BTreeSet<String>,
    candidates: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut seen = roots.clone();
    let mut queue: Vec<String> = roots.iter().cloned().collect();
    while let Some(node) = queue.pop() {
        let Some(next) = edges.get(&node) else {
            continue;
        };
        for other in next {
            if candidates.contains(other) && seen.insert(other.clone()) {
                queue.push(other.clone());
            }
        }
    }
    seen
}

fn try_group(
    runner: &mut dyn Runner,
    req: &mut SclUpdate<'_>,
    src: &SourceRef,
    units: &[SourceUnit],
    backup: &Path,
    target: &PreparedText,
    others: &[String],
) -> Result<Applied, String> {
    let wanted: BTreeSet<String> = others
        .iter()
        .map(|name| name.to_ascii_uppercase())
        .chain(std::iter::once(req.block.to_ascii_uppercase()))
        .collect();
    let ordered: Vec<&SourceUnit> = units
        .iter()
        .filter(|unit| wanted.contains(&unit.name.to_ascii_uppercase()))
        .collect();
    let members: Vec<String> = ordered.iter().map(|unit| unit.name.clone()).collect();
    let mut raw = src.raw.clone();
    let mut leaks = Vec::new();
    for unit in ordered {
        let prepared = if unit.name.eq_ignore_ascii_case(req.block) {
            PreparedText {
                body: target.body.clone(),
                options_line: target.options_line.clone(),
            }
        } else {
            prepare_unit_text(runner, req, &unit.name, unit.kind)
                .map_err(|why| format!("cannot reconstruct {}: {why}", unit.name))?
        };
        let (next, leaked) = apply_fragment(&raw, &unit.name, &prepared, req)
            .map_err(|why| format!("replacing fragment in {}: {why}", src.file_name))?;
        if !leaked.is_empty() {
            leaks.push((unit.name.clone(), leaked));
        }
        raw = next;
    }
    let staged = source::stage_source(req.out, &src.name, SourceKind::Scl, &raw)
        .map_err(|why| format!("staging source {}: {why}", src.name))?;
    let compile = CompileRequest {
        project: req.project_dir,
        program: req.program,
        source_name: &src.name,
        staged: &staged,
        backup,
        out: req.out,
    };
    let differing = runner
        .compile_check(&compile, req.progress)
        .map_err(|why| format!("recompile differs: {why}"))?;
    let member_set: BTreeSet<String> = members.iter().map(|m| m.to_ascii_uppercase()).collect();
    let checked = check_differences(
        runner,
        &compile,
        req.progress,
        &differing,
        &member_set,
        &leaks,
    );
    match checked {
        CheckResult::Accepted { stale } => {
            let updated_others: Vec<String> = members
                .iter()
                .filter(|member| !member.eq_ignore_ascii_case(req.block))
                .cloned()
                .collect();
            Ok(Applied {
                raw,
                stale,
                members,
                others: updated_others,
                staged,
            })
        }
        CheckResult::Refused { detail, .. } => Err(detail),
    }
}

fn write_source(
    runner: &mut dyn Runner,
    req: &mut SclUpdate<'_>,
    src: &SourceRef,
    staged: &Path,
    backup: &Path,
) -> Result<(), String> {
    (req.progress)("writing source to Sources…");
    progress::phase(Phase::Named("online-source"));
    if let Err(why) = runner.add_source(req.program, &src.name, staged, req.out) {
        let back = runner.add_source(req.program, &src.name, backup, req.out);
        return Err(source::with_back(
            format!("adding source {}: {why}", src.name),
            back,
        ));
    }
    if let Err(why) = runner.check_source(req.project_dir, req.program, &src.name, staged) {
        let back = runner.add_source(req.program, &src.name, backup, req.out);
        return Err(source::with_back(
            format!("checking source {}: {why}", src.file_name),
            back,
        ));
    }
    Ok(())
}

fn refuse(
    project: &Path,
    program: &ProgramRef,
    block: &str,
    src: &SourceRef,
    detail: String,
) -> SourceUpdate {
    super::status::remember_stale(project, program, block, &src.file_name, &src.raw, &detail);
    stale_update(src, detail)
}

fn stale_update(src: &SourceRef, detail: String) -> SourceUpdate {
    SourceUpdate {
        state: SourceState::Stale,
        detail,
        updated: false,
        file: Some(src.file_name.clone()),
        with: Vec::new(),
    }
}

#[cfg(test)]
#[path = "scl_tests.rs"]
mod tests;
