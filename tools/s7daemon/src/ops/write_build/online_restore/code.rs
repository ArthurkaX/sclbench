//! `M` on a taken STL FB/FC/OB: list what the backup's names, comments and
//! titles would bring back, then write the merged source through STEP 7 and
//! check the compiled block against the block before.

use super::marks;
use super::{NameRequest, donor_spec};
use super::{UploadRestore, recheck_failure_line, recheck_timing_line, rollback_note, stamps_of};
use crate::desktop::online_diff::{
    CodeLeftComment, CodeLeftName, CodeNamesList, Origin, PositionalMark, RestoreOutcome,
};
use crate::desktop::selection::ProgramRef;
use crate::desktop::title::ProjectRef;
use crate::ops::sclbench_exe::{Sclbench, UploadReportInfo};
use crate::ops::write_build::checks::{self, Seen};
use crate::step7::{ComSetup, Step7};
use sclbench_link::lock::{WriteLock, Writer};
use sclbench_mc7::Interface;
use sclbench_s7p::{Block, Project, SubblockKind};
use std::path::{Path, PathBuf};

/// The list result the window and `s7daemon-cli name-block` get from `M` on an
/// STL code block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeListOutcome {
    pub block: String,
    pub summary: String,
    pub warnings: Vec<String>,
    pub error: bool,
    pub list: CodeNamesList,
}

/// What `sclbench code-names --json` answers.
#[derive(Debug, Clone, serde::Deserialize)]
struct Answer {
    block: String,
    backup: String,
    hash: String,
    names: usize,
    comments: usize,
    titles: usize,
    #[serde(default)]
    left_names: Vec<CodeLeftName>,
    #[serde(default)]
    left_comments: Vec<CodeLeftComment>,
    first_difference: Option<String>,
    #[serde(default)]
    names_in_source: Vec<String>,
    source: String,
}

impl Answer {
    fn into_list(self) -> (CodeNamesList, String, Vec<String>) {
        let source = self.source;
        let names_in_source = self.names_in_source;
        (
            CodeNamesList {
                block: self.block,
                backup: self.backup,
                hash: self.hash,
                names: self.names,
                comments: self.comments,
                titles: self.titles,
                left_names: self.left_names,
                left_comments: self.left_comments,
                first_difference: self.first_difference,
            },
            source,
            names_in_source,
        )
    }
}

fn answer_args(project_dir: &Path, block: &str, backup: &str, folder: Option<&str>) -> Vec<String> {
    let mut args = vec![
        "code-names".to_string(),
        project_dir.display().to_string(),
        block.to_string(),
        "--backup".to_string(),
        donor_spec(backup, folder),
        "--json".to_string(),
    ];
    if let Some(folder) = folder {
        args.extend(["--folder".to_string(), folder.to_string()]);
    }
    args
}

fn run_answer(
    exe: &Path,
    project_dir: &Path,
    block: &str,
    backup: &str,
    folder: Option<&str>,
) -> Result<Answer, String> {
    let args = answer_args(project_dir, block, backup, folder);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = Sclbench {
        exe: exe.to_path_buf(),
    }
    .run(&refs)?;
    if ran.code != Some(0) {
        return Err(crate::ops::sclbench_exe::why(&ran, "sclbench code-names"));
    }
    serde_json::from_str(&ran.stdout)
        .map_err(|e| format!("sclbench code-names answer unreadable: {e}"))
}

fn resolve_backup(
    project: &ProjectRef,
    block: &str,
    backup: Option<&str>,
) -> Result<String, String> {
    let backup = match backup.filter(|b| !b.trim().is_empty()) {
        Some(b) => b.to_string(),
        None => marks::read_project(project)
            .get(&block.to_ascii_uppercase())
            .and_then(|m| m.backup.clone())
            .filter(|b| !b.trim().is_empty())
            .ok_or_else(|| {
                format!(
                    "{block} has no backup path: take it from the CPU first, or name the older version"
                )
            })?,
    };
    if !marks::backup_exists(&backup) {
        return Err(marks::backup_not_found(&backup));
    }
    Ok(backup)
}

fn folder_for(req: &NameRequest<'_>, project_dir: &Path) -> Result<Option<String>, String> {
    if let Some(folder) = req.folder {
        return Ok(Some(folder.to_string()));
    }
    let program = match req.program {
        Some(program) => Some(program.clone()),
        None => {
            let programs = crate::s7p_read::program_blocks(project_dir)?;
            let mut with_blocks: Vec<ProgramRef> = programs
                .into_iter()
                .filter(|p| p.blocks.is_some())
                .map(|p| p.program)
                .collect();
            match with_blocks.len() {
                1 => Some(with_blocks.remove(0)),
                0 => return Err("the project has no S7 program with blocks".into()),
                _ => {
                    return Err(
                        "the project has several S7 programs: select the block in one of them"
                            .into(),
                    );
                }
            }
        }
    };
    Ok(crate::s7p_read::program_folder(
        project_dir,
        program.as_ref(),
    ))
}

/// Lists what `M` would bring back for `req.block`; writes nothing.
pub fn list(req: NameRequest<'_>) -> Result<CodeListOutcome, String> {
    let exe = req
        .sclbench
        .as_ref()
        .map_err(|why| format!("naming needs sclbench: {why}"))?
        .clone();
    let project_dir = req
        .project
        .path
        .as_deref()
        .ok_or("the project title names no folder")?;
    let project_dir = Path::new(project_dir);
    let backup = resolve_backup(req.project, req.block, req.backup)?;
    let folder = folder_for(&req, project_dir)?;
    (req.progress)("reading the backup block…");
    let answer = run_answer(&exe, project_dir, req.block, &backup, folder.as_deref())?;
    let (list, _source, _names) = answer.into_list();
    crate::ops::sclbench_exe::daemon_log(&format!(
        "code names {}: merged source hash {}, backup {}",
        req.block, list.hash, list.backup
    ));
    Ok(CodeListOutcome {
        block: list.block.clone(),
        summary: list.summary_line(),
        warnings: Vec::new(),
        error: false,
        list,
    })
}

/// The compiled block's checked bytes: MC7 code, SSBPART (layout and initial
/// values), and the declaration names read from its text when applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeSnapshot {
    pub code: Vec<u8>,
    pub interface: Vec<u8>,
    pub names: Vec<String>,
}

fn find_block<'a>(blocks: &'a [Block], block: &str) -> Option<&'a Block> {
    let want = crate::blocks::parse_any_block(block)?;
    blocks.iter().find(|b| {
        crate::s7p_read::any_block_name(b).is_some_and(|name| name.eq_ignore_ascii_case(&want))
    })
}

/// Reads the project's block from its files (before or after STEP 7 writes).
pub fn snapshot_project(
    project_dir: &Path,
    folder: Option<&str>,
    block: &str,
) -> Result<CodeSnapshot, String> {
    let files = crate::s7p_read::load_shared_files(project_dir)?;
    let project = Project::from_files(files).map_err(|e| e.to_string())?;
    let blocks = project.blocks(folder).map_err(|e| e.to_string())?;
    let found = find_block(&blocks, block)
        .ok_or_else(|| format!("{block}: not in the project's files after the write"))?;
    let code_kind = SubblockKind::code_of(found.kind)
        .ok_or_else(|| format!("{block}: no code subblock kind for {:?}", found.kind))?;
    let code = found
        .subblocks
        .iter()
        .find(|s| s.kind == code_kind)
        .ok_or_else(|| format!("{block}: no code subblock"))?;
    let mut interface = Interface::from_ssbpart(&code.interface);
    if let Some(kind) = SubblockKind::text_of(found.kind)
        && let Some(text) = found.subblocks.iter().find(|s| s.kind == kind)
    {
        interface.apply_declaration_text(&crate::blocks::decode_cp1252(&text.code));
    }
    let mut names: Vec<String> = interface
        .declarations()
        .iter()
        .map(|d| d.name.clone())
        .collect();
    names.extend(interface.struct_members().into_iter().map(|m| m.path));
    names.sort();
    names.dedup();
    Ok(CodeSnapshot {
        code: code.code.clone(),
        interface: code.interface.clone(),
        names,
    })
}

/// Whether the compile kept the interface record, by the rule `sclbench verify`
/// uses: STEP 7 leaves the alignment byte after an odd-length record anything
/// and an upload may lack the block's own number; no member holds either.
fn same_interface(block: &str, before: &[u8], after: &[u8]) -> bool {
    let number = block
        .trim_start_matches(|c: char| !c.is_ascii_digit())
        .trim()
        .parse()
        .unwrap_or(0);
    sclbench_mc7::interface_note(number, before, after) != sclbench_mc7::InterfaceDiff::Differs
}

/// The writes and reads the verified source write needs; a test implements it
/// without STEP 7 or project files.
pub trait CodeOps {
    /// Compiles `source_path` into the project's block.
    fn write(&mut self, source_path: &Path) -> Result<(), String>;
    /// Reads the block after the write.
    fn snapshot_after(&mut self) -> Result<CodeSnapshot, String>;
    /// Puts the block back as it was before the write.
    fn rollback(&mut self) -> Result<(), String>;
}

struct ProjectOps<'a> {
    com: &'a mut dyn Step7,
    program: &'a ProgramRef,
    project_dir: &'a Path,
    folder: Option<&'a str>,
    block: &'a str,
    out: &'a Path,
    backup: &'a Path,
}

impl CodeOps for ProjectOps<'_> {
    fn write(&mut self, source_path: &Path) -> Result<(), String> {
        self.com
            .write(self.program, self.block, source_path, self.out)
            .map(|_| ())
    }

    fn snapshot_after(&mut self) -> Result<CodeSnapshot, String> {
        snapshot_project(self.project_dir, self.folder, self.block)
    }

    fn rollback(&mut self) -> Result<(), String> {
        super::rollback(
            self.com,
            self.program,
            self.block,
            Some(self.backup),
            self.out,
            false,
        )
    }
}

/// Writes one merged source and checks it against `before`; any compile
/// error or difference calls `rollback`. This is the testable core.
pub fn apply_source(
    block: &str,
    source: &str,
    source_path: &Path,
    before: &CodeSnapshot,
    names_in_source: &[String],
    ops: &mut dyn CodeOps,
) -> Result<(), String> {
    let bytes = crate::blocks::encode_cp1252(source).map_err(|c| {
        format!("merged source of {block} has a character cp1252 cannot hold: {c:?}")
    })?;
    std::fs::write(source_path, bytes).map_err(|e| format!("{}: {e}", source_path.display()))?;
    if let Err(why) = ops.write(source_path) {
        return Err(format!(
            "compile merged source of {block}: {why}{}",
            rollback_note(ops.rollback())
        ));
    }
    let after = match ops.snapshot_after() {
        Ok(after) => after,
        Err(why) => {
            return Err(format!(
                "check merged source of {block}: {why}{}",
                rollback_note(ops.rollback())
            ));
        }
    };
    let difference = if after.code != before.code {
        Some(format!(
            "MC7 code of {block} changed after compiling the merged source"
        ))
    } else if !same_interface(block, &before.interface, &after.interface) {
        Some(format!(
            "interface layout or initial values of {block} changed after compiling the merged source"
        ))
    } else if after.names != names_in_source {
        let missing: Vec<&str> = names_in_source
            .iter()
            .map(String::as_str)
            .filter(|name| !after.names.iter().any(|n| n == name))
            .collect();
        Some(if missing.is_empty() {
            format!("names of {block} after the write differ from the merged source")
        } else {
            format!(
                "names of {block} after the write do not match the merged source: {} missing",
                missing.join(", ")
            )
        })
    } else {
        None
    };
    if let Some(why) = difference {
        return Err(format!("{why}{}", rollback_note(ops.rollback())));
    }
    Ok(())
}

/// The conflicts that were not open before the write (name comparison ignores case).
pub(crate) fn count_new_conflicts(before: &[String], after: &[String]) -> usize {
    after
        .iter()
        .filter(|name| !before.iter().any(|b| b.eq_ignore_ascii_case(name)))
        .count()
}

/// Everything a merged-source write needs; the caller supplies a fresh backup
/// path and scratch directory, as the take does.
pub struct CodeWriteRequest<'a> {
    pub project: &'a ProjectRef,
    pub program: Option<&'a ProgramRef>,
    pub block: &'a str,
    /// Override the backup kept with the positional mark (`--backup`).
    pub backup: Option<&'a str>,
    pub folder: Option<&'a str>,
    pub origin: Origin,
    pub upload: Option<UploadRestore<'a>>,
    pub scratch: &'a Path,
    pub backup_dir: &'a Path,
    pub setup: ComSetup,
    pub sclbench: Result<PathBuf, String>,
    pub seen: &'a Seen,
    pub expect: &'a str,
    pub progress: &'a mut dyn FnMut(&str),
}

fn project_has_block(
    project_dir: &Path,
    folder: Option<&str>,
    block: &str,
) -> Result<bool, String> {
    let files = crate::s7p_read::load_shared_files(project_dir)?;
    let project = Project::from_files(files).map_err(|e| e.to_string())?;
    let blocks = project.blocks(folder).map_err(|e| e.to_string())?;
    Ok(find_block(&blocks, block).is_some())
}

fn remove_mark(req: &CodeWriteRequest<'_>, warnings: &mut Vec<String>) {
    let Some(root) = marks::sync_root(req.project) else {
        return;
    };
    if let Err(why) = marks::set(&root, req.block, None) {
        warnings.push(format!("positional names mark not removed: {why}"));
    }
}

/// Writes the merged source with STEP 7, verifies the result against the block
/// before, rolls back on any difference, updates sync/stamps and rechecks the
/// row. The CPU is not touched; the project is backed up first.
pub fn write(req: CodeWriteRequest<'_>) -> Result<RestoreOutcome, String> {
    let dir = req
        .project
        .path
        .as_deref()
        .ok_or("the project title names no folder")?;
    let project_dir = Path::new(dir);
    let _held = WriteLock::system()
        .take(&Writer::new("s7daemon", &req.project.name))
        .map_err(|e| e.to_string())?;
    crate::sync::refuse_keep_failed_beside(project_dir)?;
    if let Some(why) = match req.origin {
        Origin::Upload => checks::refusal(req.seen, true),
        Origin::Step7 => Some("the STEP 7 comparison cannot write a block".into()),
        _ => checks::refusal_online(req.seen),
    } {
        return Err(why);
    }
    let exe = req
        .sclbench
        .as_ref()
        .map_err(|why| format!("naming needs sclbench: {why}"))?
        .clone();
    let program = super::resolve_program(project_dir, req.program)?;
    let folder = match req.folder {
        Some(f) => Some(f.to_string()),
        None => crate::s7p_read::program_folder(project_dir, Some(&program)),
    };
    if !project_has_block(project_dir, folder.as_deref(), req.block)? {
        return Err(format!("{} is not in the project", req.block));
    }
    let backup = resolve_backup(req.project, req.block, req.backup)?;
    (req.progress)("reading the backup block…");
    let answer = run_answer(&exe, project_dir, req.block, &backup, folder.as_deref())?;
    if req.expect.trim().is_empty() || req.expect != answer.hash {
        return Err(format!(
            "{}: the merged source changed since the list was shown (expected {}{}); press M again",
            req.block,
            if req.expect.trim().is_empty() {
                "a hash"
            } else {
                req.expect
            },
            if req.expect.trim().is_empty() {
                String::new()
            } else {
                format!(", now {}", answer.hash)
            }
        ));
    }
    let (list, source, names_in_source) = answer.into_list();
    if list.is_empty() {
        return Err("nothing to bring back".into());
    }
    (req.progress)("backing up project…");
    crate::step7::online::prepare_scratch(project_dir, req.backup_dir)
        .map_err(|e| format!("backup: {e}"))?;
    let before = snapshot_project(project_dir, folder.as_deref(), req.block)?;
    let setup_recheck = req.setup.clone();
    let sclbench_recheck = req.sclbench.clone();
    let out = req.scratch.join("name-out");
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    std::fs::create_dir_all(req.scratch).map_err(|e| format!("{}: {e}", req.scratch.display()))?;
    let source_path = req.scratch.join(format!("{}_merged.awl", req.block));
    let mut com =
        crate::step7::session::connect(super::rust_setup(req.setup.clone()), req.project.clone());
    (req.progress)("checking time stamps before…");
    let before_stamps = stamps_of(&exe, project_dir, &program);
    (req.progress)("compiling the merged source…");
    let mut warnings = Vec::new();
    {
        let mut ops = ProjectOps {
            com: com.as_mut(),
            program: &program,
            project_dir,
            folder: folder.as_deref(),
            block: req.block,
            out: &out,
            backup: req.backup_dir,
        };
        apply_source(
            req.block,
            &source,
            &source_path,
            &before,
            &names_in_source,
            &mut ops,
        )?;
    }
    let mut summary = format!(
        "{} compiled from merged source: {} names, {} comments, {} titles",
        req.block, list.names, list.comments, list.titles
    );
    if !list.left_names.is_empty() || !list.left_comments.is_empty() {
        summary.push_str(&format!(
            "; {} names and {} comments left out",
            list.left_names.len(),
            list.left_comments.len()
        ));
    }
    (req.progress)("updating sync folder and .sclb…");
    let mut outcome = RestoreOutcome {
        block: req.block.to_string(),
        backup: Some(req.backup_dir.display().to_string()),
        summary: String::new(),
        warnings: Vec::new(),
        source: None,
        positional: None,
        rechecked: None,
        recheck_failure: None,
        stamp_conflicts: Vec::new(),
        stamp_pairs: None,
        stamp_failure: None,
    };
    let sync_members = [req.block.to_string()];
    match super::update_sync(
        req.project,
        project_dir,
        &program,
        req.block,
        &sync_members,
        com.as_mut(),
        req.sclbench.clone(),
        &mut warnings,
    ) {
        Ok(note) if !note.is_empty() && !warnings.contains(&note) => {
            summary.push_str(&format!("; {note}"));
        }
        Ok(_) => {}
        Err(why) => warnings.push(format!("sync folder not updated: {why}")),
    }
    remove_mark(&req, &mut warnings);
    (req.progress)("checking time stamps after…");
    let after_stamps = stamps_of(&exe, project_dir, &program);
    let new_conflicts = match (&before_stamps, &after_stamps) {
        (Ok(before), Ok(after)) => Some(count_new_conflicts(&before.open, &after.open)),
        _ => None,
    };
    match &new_conflicts {
        Some(n) => summary.push_str(&format!("; {n} new time stamp conflicts")),
        None => summary.push_str("; new time stamp conflicts not counted"),
    }
    match after_stamps {
        Ok(detail) => {
            if detail.conflicts > 0 {
                crate::ops::sclbench_exe::daemon_log(&detail.full_line());
                warnings.push(detail.line);
                outcome.stamp_conflicts = detail.open;
                outcome.stamp_pairs = detail.pairs;
            }
        }
        Err(why) => {
            warnings.push(format!("time stamps not checked: {why}"));
            outcome.stamp_failure = Some(why);
        }
    }
    if let Err(why) = &before_stamps
        && outcome.stamp_failure.is_none()
    {
        outcome.stamp_failure = Some(format!("before the write: {why}"));
    }
    let upload_compare =
        marks::sync_root(req.project).and_then(|root| crate::sync::linked_upload(Path::new(&root)));
    let started = std::time::Instant::now();
    let recheck = super::recheck_after_take(
        super::RecheckRequest {
            project: req.project,
            program: Some(&program),
            block: req.block,
            origin: req.origin,
            sclbench: sclbench_recheck.as_deref().map_err(String::as_str),
            stamp_conflicts: &outcome.stamp_conflicts,
            stamp_pairs: outcome.stamp_pairs.as_deref(),
            stamp_failure: outcome.stamp_failure.as_deref(),
            progress: req.progress,
        },
        |names| match req.origin {
            Origin::Cpu => crate::ops::sclbench_exe::online_check_blocks(
                req.project,
                Some(&program),
                upload_compare.as_deref(),
                setup_recheck.clone(),
                sclbench_recheck.clone(),
                names,
            ),
            Origin::Upload => {
                let side = req
                    .upload
                    .as_ref()
                    .ok_or_else(|| "no upload side for the recheck".to_string())?;
                let info = UploadReportInfo {
                    project: req.project,
                    project_program: &program,
                    upload: side.folder,
                    upload_program: side.program,
                };
                crate::ops::sclbench_exe::upload_check_blocks(
                    &info,
                    side.program_folder,
                    sclbench_recheck.clone(),
                    names,
                )
            }
            Origin::Step7 => Err("no single-block check for the STEP 7 comparison".into()),
        },
    );
    let ms = started.elapsed().as_millis();
    match recheck {
        Ok(rows) => {
            crate::ops::sclbench_exe::daemon_log(&recheck_timing_line(req.block, ms));
            outcome.rechecked = Some(rows);
        }
        Err(why) => {
            crate::ops::sclbench_exe::daemon_log(&recheck_failure_line(req.block, ms, &why));
            outcome.recheck_failure = Some(why);
        }
    }
    outcome.summary = summary;
    outcome.warnings = warnings;
    // Keep the compile-time values used only for the list conversion warning-free.
    let _ = (list.block, list.backup, list.hash);
    Ok(outcome)
}

/// Picks the backup a code mark records: the previous mark's backup only
/// while it exists and still gives names or comments, else the fresh backup
/// of this take. `counts` returns `(names, comments + titles)` when a backup
/// gives either, or `None` when it is missing, unreadable or gives neither.
fn mark_from_backups(
    previous: Option<&PositionalMark>,
    fresh: Option<&Path>,
    mut counts: impl FnMut(&Path) -> Option<(usize, usize, usize)>,
) -> Option<PositionalMark> {
    let old = previous
        .filter(|prev| prev.members > 0 || prev.comments > 0 || prev.titles > 0 || prev.code)
        .and_then(|prev| prev.backup.as_deref())
        .map(PathBuf::from);
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(old) = old {
        candidates.push(old);
    }
    if let Some(fresh) = fresh
        && !candidates.iter().any(|p| p == fresh)
    {
        candidates.push(fresh.to_path_buf());
    }
    for backup in candidates {
        if !marks::path_exists(&backup) {
            continue;
        }
        if let Some((members, comments, titles)) = counts(&backup) {
            return Some(PositionalMark {
                members,
                backup: Some(backup.display().to_string()),
                comments,
                titles,
                code: true,
            });
        }
    }
    None
}

/// A positional mark for a taken non-DB block whose backup has a declaration
/// text; `None` when the block has no such backup or nothing is left.
pub fn mark_for_take(
    project: &ProjectRef,
    program: Option<&ProgramRef>,
    block: &str,
    backup: Option<&Path>,
    previous: Option<&PositionalMark>,
    exe: &Path,
    folder: Option<&str>,
) -> Option<PositionalMark> {
    let project_dir = Path::new(project.path.as_deref()?);
    let folder = crate::s7p_read::program_folder(project_dir, program)
        .or_else(|| folder.map(str::to_string));
    mark_from_backups(previous, backup, |backup| {
        let answer = run_answer(
            exe,
            project_dir,
            block,
            &backup.display().to_string(),
            folder.as_deref(),
        )
        .ok()?;
        (answer.names > 0 || answer.comments > 0 || answer.titles > 0).then_some((
            answer.names,
            answer.comments,
            answer.titles,
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(code: &[u8], interface: &[u8], names: &[&str]) -> CodeSnapshot {
        CodeSnapshot {
            code: code.to_vec(),
            interface: interface.to_vec(),
            names: names.iter().map(|s| s.to_string()).collect(),
        }
    }

    struct FakeOps {
        after: CodeSnapshot,
        write_error: Option<String>,
        rolled: bool,
    }

    impl CodeOps for FakeOps {
        fn write(&mut self, _source_path: &Path) -> Result<(), String> {
            match &self.write_error {
                Some(why) => Err(why.clone()),
                None => Ok(()),
            }
        }
        fn snapshot_after(&mut self) -> Result<CodeSnapshot, String> {
            Ok(self.after.clone())
        }
        fn rollback(&mut self) -> Result<(), String> {
            self.rolled = true;
            Ok(())
        }
    }

    fn source_path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "s7daemon-code-write-{}-{}.awl",
            std::process::id(),
            crate::util::unique()
        ))
    }

    fn temp_folder(tag: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "s7daemon-code-marks-{tag}-{}-{}",
            std::process::id(),
            crate::util::unique()
        ));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn a_code_mark_takes_the_previous_backup_only_while_it_gives_names() {
        let base = temp_folder("previous");
        let old = base.join("old-backup");
        let fresh = base.join("fresh-backup");
        let gone = base.join("gone-backup");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&fresh).unwrap();
        let old_text = old.display().to_string();
        let fresh_text = fresh.display().to_string();
        let prev = PositionalMark {
            members: 3,
            backup: Some(old_text.clone()),
            comments: 2,
            titles: 1,
            code: true,
        };
        // both present: the previous backup is used when it still gives names or comments
        let mark = mark_from_backups(Some(&prev), Some(&fresh), |path| {
            if path == old {
                Some((3, 2, 1))
            } else {
                Some((9, 1, 0))
            }
        })
        .unwrap();
        assert_eq!(mark.backup.as_deref(), Some(old_text.as_str()));
        assert_eq!(
            (mark.members, mark.comments, mark.titles, mark.code),
            (3, 2, 1, true)
        );
        // the previous backup exists but gives no names or comments: the fresh backup is used
        let mark = mark_from_backups(Some(&prev), Some(&fresh), |path| {
            if path == old { None } else { Some((4, 1, 0)) }
        })
        .unwrap();
        assert_eq!(mark.backup.as_deref(), Some(fresh_text.as_str()));
        assert_eq!((mark.members, mark.comments, mark.titles), (4, 1, 0));
        // the previous backup folder is gone: the fresh backup is used
        let lost = PositionalMark {
            members: 3,
            backup: Some(gone.display().to_string()),
            comments: 2,
            titles: 0,
            code: true,
        };
        let mut asked = Vec::new();
        let mark = mark_from_backups(Some(&lost), Some(&fresh), |path| {
            asked.push(path.to_path_buf());
            Some((5, 2, 0))
        })
        .unwrap();
        assert_eq!(mark.backup.as_deref(), Some(fresh_text.as_str()));
        assert_eq!((mark.members, mark.comments, mark.titles), (5, 2, 0));
        assert_eq!(asked, vec![fresh.clone()]);
        // the previous mark holds no names or comments: the fresh backup is used
        let empty = PositionalMark {
            members: 0,
            backup: Some(old_text.clone()),
            comments: 0,
            titles: 0,
            code: false,
        };
        let mark = mark_from_backups(Some(&empty), Some(&fresh), |path| {
            if path == old {
                Some((1, 1, 0))
            } else {
                Some((6, 0, 0))
            }
        })
        .unwrap();
        assert_eq!(mark.backup.as_deref(), Some(fresh_text.as_str()));
        assert_eq!((mark.members, mark.comments, mark.titles), (6, 0, 0));
        // nothing missing in either backup: no mark
        assert!(mark_from_backups(Some(&prev), Some(&fresh), |_| None).is_none());
        // neither backup is there: no mark
        assert!(mark_from_backups(Some(&lost), Some(&gone), |_| Some((1, 1, 0))).is_none());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_mark_naming_a_temp_backup_keeps_working_while_it_exists() {
        let base = temp_folder("temp-backup");
        let backup = std::env::temp_dir().join(format!(
            "s7daemon-old-temp-backup-{}-{}",
            std::process::id(),
            crate::util::unique()
        ));
        std::fs::create_dir_all(&backup).unwrap();
        let backup_text = backup.display().to_string();
        let project_dir = base.join("plant");
        std::fs::create_dir_all(&project_dir).unwrap();
        let project = ProjectRef {
            name: "plant".into(),
            path: Some(project_dir.display().to_string()),
            online: false,
        };
        let sync = base.join("plant-s7sync");
        marks::set(
            &sync,
            "FB20",
            Some(&PositionalMark {
                members: 3,
                backup: Some(backup_text.clone()),
                comments: 2,
                titles: 0,
                code: true,
            }),
        )
        .unwrap();
        assert_eq!(resolve_backup(&project, "FB20", None).unwrap(), backup_text);
        std::fs::remove_dir_all(&backup).unwrap();
        let err = resolve_backup(&project, "FB20", None).unwrap_err();
        assert_eq!(
            err,
            format!(
                "the project backup before the take is not found ({backup_text}): no names to propose, no guess"
            )
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_missing_backup_is_named_before_any_write() {
        let base = temp_folder("missing");
        let gone = base.join("gone-backup");
        let gone_text = gone.display().to_string();
        let project = ProjectRef {
            name: "plant".into(),
            path: Some(base.display().to_string()),
            online: false,
        };
        let err = resolve_backup(&project, "FB20", Some(&gone_text)).unwrap_err();
        assert_eq!(
            err,
            format!(
                "the project backup before the take is not found ({gone_text}): no names to propose, no guess"
            )
        );
        let root = base.with_file_name(format!(
            "{}-s7sync",
            base.file_name().unwrap().to_string_lossy()
        ));
        marks::set(
            &root,
            "FB20",
            Some(&PositionalMark {
                members: 2,
                backup: Some(gone_text.clone()),
                comments: 1,
                titles: 0,
                code: true,
            }),
        )
        .unwrap();
        let err = resolve_backup(&project, "FB20", None).unwrap_err();
        assert_eq!(
            err,
            format!(
                "the project backup before the take is not found ({gone_text}): no names to propose, no guess"
            )
        );
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn only_the_filler_of_the_interface_record_may_change() {
        let record = |ty: u8, pad: u8| [1, 0, 0, 2, 0, 0, 0, 2, ty, pad];
        assert!(same_interface("FB7", &record(5, 0x3b), &record(5, 0)));
        assert!(!same_interface("FB7", &record(5, 0), &record(6, 0)));
    }

    #[test]
    fn new_conflicts_are_only_the_names_not_open_before() {
        let before = vec!["FB20".to_string(), "DB5".to_string()];
        let after = vec!["fb20".to_string(), "DB5".to_string(), "FB7".to_string()];
        assert_eq!(count_new_conflicts(&before, &after), 1);
        assert_eq!(count_new_conflicts(&after, &before), 0);
    }

    #[test]
    fn a_compile_error_rolls_back() {
        let before = snap(&[1, 2], &[3, 4], &["IN0"]);
        let mut ops = FakeOps {
            after: before.clone(),
            write_error: Some("syntax error".into()),
            rolled: false,
        };
        let err = apply_source(
            "FB20",
            "FUNCTION_BLOCK FB 20",
            &source_path(),
            &before,
            &["IN0".to_string()],
            &mut ops,
        )
        .unwrap_err();
        assert!(err.contains("compile merged source of FB20"), "{err}");
        assert!(err.contains("rolled back from the backup"), "{err}");
        assert!(ops.rolled);
    }

    #[test]
    fn a_code_difference_rolls_back() {
        let before = snap(&[1, 2], &[3, 4], &["IN0"]);
        let mut ops = FakeOps {
            after: snap(&[1, 9], &[3, 4], &["IN0"]),
            write_error: None,
            rolled: false,
        };
        let err = apply_source(
            "FB20",
            "x",
            &source_path(),
            &before,
            &["IN0".to_string()],
            &mut ops,
        )
        .unwrap_err();
        assert!(err.contains("MC7 code of FB20 changed"), "{err}");
        assert!(err.contains("rolled back from the backup"), "{err}");
        assert!(ops.rolled);
    }

    #[test]
    fn an_interface_difference_and_missing_name_roll_back() {
        let before = snap(&[1, 2], &[3, 4], &["IN0"]);
        let mut ops = FakeOps {
            after: snap(&[1, 2], &[3, 5], &["Speed"]),
            write_error: None,
            rolled: false,
        };
        let err = apply_source(
            "FB20",
            "x",
            &source_path(),
            &before,
            &["Speed".to_string()],
            &mut ops,
        )
        .unwrap_err();
        assert!(err.contains("interface layout or initial values"), "{err}");
        assert!(ops.rolled);
        let mut ops = FakeOps {
            after: snap(&[1, 2], &[3, 4], &["IN0"]),
            write_error: None,
            rolled: false,
        };
        let err = apply_source(
            "FB20",
            "x",
            &source_path(),
            &before,
            &["Speed".to_string()],
            &mut ops,
        )
        .unwrap_err();
        assert!(
            err.contains("do not match the merged source: Speed missing"),
            "{err}"
        );
        assert!(ops.rolled);
    }
}
