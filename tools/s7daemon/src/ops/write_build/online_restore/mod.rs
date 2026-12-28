//! "Take from CPU": one block of the CPU replaces the project's block (or becomes it), the CPU is
//! only read. Under the write lock and the online refusal (PLCSIM is the target here), the block
//! comes from a scratch copy (`online-upload` unless that scratch already holds it), the project
//! is backed up, the block is copied (or a DB compiled from a merged source keeping the project's
//! startup values), the sync folder and `.sclb` are brought up to date, and the time stamps
//! conflicts after the write are reported as warnings.

/// What one naming action is told.
pub struct NameRequest<'a> {
    pub project: &'a ProjectRef,
    pub block: &'a str,
    /// Override the backup path kept with the mark.
    pub backup: Option<&'a str>,
    /// The program whose block folder is read (else the one folder of the project).
    pub program: Option<&'a ProgramRef>,
    /// The block folder id, when known (overrides the program's folder).
    pub folder: Option<&'a str>,
    pub dry_run: bool,
    pub sclbench: Result<PathBuf, String>,
    pub progress: &'a mut dyn FnMut(&str),
}

/// Splits `PATH:FOLDER` (the spec donors read); a Windows drive colon is
/// not a folder separator and a path that exists whole is no spec.
pub(super) fn split_backup(spec: &str) -> (&str, Option<&str>) {
    match spec.rsplit_once(':') {
        Some((p, folder))
            if !Path::new(spec).exists()
                && !p.is_empty()
                && !folder.is_empty()
                && folder.chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            (p, Some(folder))
        }
        _ => (spec, None),
    }
}

/// The backup spec for `sclbench take-names`: append the block's folder to
/// a project folder given without one, so a backup with several programs
/// names the right one; an explicit folder stays as it is.
pub(super) fn donor_spec(backup: &str, folder: Option<&str>) -> String {
    let (_, explicit) = split_backup(backup);
    match (explicit, folder) {
        (None, Some(folder)) if !folder.is_empty() => format!("{backup}:{folder}"),
        _ => backup.to_owned(),
    }
}

pub mod code;
mod common;
pub mod hints;
pub mod marks;
pub mod merge;
pub mod names;
mod recheck;
pub use code::{
    CodeListOutcome, CodeWriteRequest, list as list_code_names, write as write_code_names,
};
pub use recheck::{RecheckRequest, recheck_after_take, recheck_failure_line, recheck_timing_line};
mod evidence;
mod scl;
pub mod source;
pub mod status;

use crate::blocks::encode_cp1252;
use crate::desktop::online_diff::{
    Origin, PositionalMark, RestoreOutcome, RestoreState, SourceState, SourceUpdate,
};
use crate::desktop::selection::ProgramRef;
use crate::desktop::title::ProjectRef;
use crate::ops::sclbench_exe::{Sclbench, stamps_args, stamps_detail};
use crate::ops::write_build::checks::{self, Seen};
use crate::ops::{Always, Resolution};
use crate::progress::{self, Phase};
use crate::s7p_read;
use crate::step7::{BlockFrom, ComSetup, Step7, Wanted};
use crate::sync::{self, SyncDir};
use sclbench_link::lock::{WriteLock, Writer};
use sclbench_mc7::DbOrigin;
use sclbench_s7p::{Block, BlockType, Subblock, SubblockKind};
use std::path::{Path, PathBuf};

#[cfg(test)]
pub(crate) static RESTORE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Other test processes (or another worktree's tests) share the system write lock file; wait
/// for a busy lock rather than failing these tests on it.
#[cfg(test)]
pub(crate) fn retry_busy<T>(mut call: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    for _ in 0..1_000_000 {
        let result = call();
        if result.as_ref().is_err_and(|e| e.starts_with("wait: ")) {
            std::thread::yield_now();
            continue;
        }
        return result;
    }
    call()
}

/// What the restore of one block needs from its caller.
pub struct RestoreRequest<'a> {
    pub project: &'a ProjectRef,
    pub program: Option<&'a ProgramRef>,
    pub block: &'a str,
    /// Keep the project's startup values for a DB that the project holds.
    pub keep_startup: bool,
    /// Refresh the block's AWL source too (the confirmation's checkbox).
    pub update_source: bool,
    /// Update only the block's source (R on a row already equal to the CPU whose source is
    /// stale): no copy of the block, with the same backup, compile checks and refusals.
    pub source_only: bool,
    /// The scratch copy of the project (reused when the upload marker says it holds `block`).
    pub scratch: &'a Path,
    /// Where the project is copied before the write (for a manual rollback).
    pub backup: &'a Path,
    pub setup: ComSetup,
    pub sclbench: Result<PathBuf, String>,
    pub seen: &'a Seen,
    pub progress: &'a mut dyn FnMut(&str),
}

/// The backup path the positional mark records. A second take while names are
/// still missing keeps the backup that holds the names, not the copy taken now,
/// whose block is already positional.
fn backup_for_mark(
    previous: Option<&PositionalMark>,
    fresh: Option<&std::path::Path>,
) -> Option<String> {
    if let Some(prev) = previous
        && (prev.members > 0 || prev.comments > 0 || prev.titles > 0 || prev.code)
        && let Some(path) = prev.backup.as_deref()
        && marks::path_exists(std::path::Path::new(path))
    {
        return Some(path.to_string());
    }
    fresh.map(|p| p.display().to_string())
}

/// The upload side of a take from the upload: its project folder, program and folder id.
pub struct UploadRestore<'a> {
    pub folder: &'a Path,
    pub program: &'a ProgramRef,
    pub program_folder: Option<&'a str>,
}

/// Takes `block` from the CPU into the project, one block, CPU read only.
pub fn restore_from_cpu(req: RestoreRequest<'_>) -> Result<RestoreOutcome, String> {
    restore(req, Origin::Cpu, None)
}

/// Takes `block` from the upload project into the project, one block. The upload is copied to
/// a marked scratch copy (never written and never handed to COM itself), then the project is
/// written through the same path as a take from the CPU: backup, copy or merged-DB compile,
/// positional names mark, source update, sync folder and `.sclb`, stamps.
pub fn restore_from_upload(
    req: RestoreRequest<'_>,
    upload: UploadRestore<'_>,
) -> Result<RestoreOutcome, String> {
    restore(req, Origin::Upload, Some(upload))
}

/// The refusal for a take of `block` whose original the linked `.sclb` keeps; a linked
/// `.sclb` that could not be asked is not a refusal (the confirmation says so and the take goes
/// on unchecked, as other checks do).
fn keep_refusal_for(
    keeps: Option<&crate::ops::sclb::LinkedKeeps>,
    folder: Option<&str>,
    block: &str,
) -> Option<String> {
    keeps?.refusal(folder, block)
}

/// What the `.sclb` linked beside `project` keeps as originals, when there is a link.
fn linked_keeps_for(
    project: &ProjectRef,
    sclbench: Result<PathBuf, String>,
) -> Option<crate::ops::sclb::LinkedKeeps> {
    let root = PathBuf::from(sync::sync_folder(project)?);
    if !root.join(sync::SETTINGS).is_file() {
        return None;
    }
    let sync = SyncDir::new(&root, "git").with_sclbench(sclbench);
    crate::ops::sclb::linked_keeps(&sync)
}

fn restore(
    req: RestoreRequest<'_>,
    origin: Origin,
    upload: Option<UploadRestore<'_>>,
) -> Result<RestoreOutcome, String> {
    let dir = req
        .project
        .path
        .as_deref()
        .ok_or("the project title names no folder")?;
    let project_dir = Path::new(dir);
    let held = WriteLock::system()
        .take(&Writer::new("s7daemon", &req.project.name))
        .map_err(|e| e.to_string())?;
    crate::sync::refuse_keep_failed_beside(project_dir)?;
    if let Some(why) = match origin {
        Origin::Upload => checks::refusal(req.seen, true),
        _ => checks::refusal_online(req.seen),
    } {
        return Err(why);
    }
    let program = resolve_program(project_dir, req.program)?;
    let in_project = project_has_block(project_dir, &program, req.block)?;
    if req.source_only {
        if !in_project {
            return Err(format!(
                "{} is not in the project: only its source can be updated",
                req.block
            ));
        }
        if crate::desktop::online_diff::is_siemens_block(req.block) {
            return Err(format!(
                "{} is a Siemens block: its source cannot be updated",
                req.block
            ));
        }
    }
    let linked_keeps = linked_keeps_for(req.project, req.sclbench.clone());
    let program_folder = s7p_read::program_folder(project_dir, Some(&program));
    if let Some(why) = keep_refusal_for(linked_keeps.as_ref(), program_folder.as_deref(), req.block)
    {
        return Err(why);
    }
    let mut com_box = crate::step7::session::connect(req.setup_with_rust(), req.project.clone());
    let com = com_box.as_mut();
    progress::phase(Phase::Named("online-restore"));
    let source_program: &ProgramRef = match &upload {
        Some(up) => up.program,
        None => &program,
    };
    let source_folder: Option<String> = match &upload {
        None => {
            (req.progress)("loading block from CPU…");
            upload_block(com, req.project, &program, req.block, req.scratch)?;
            s7p_read::program_folder(req.scratch, Some(&program))
        }
        Some(up) => {
            (req.progress)(&format!(
                "copying {} to a scratch copy…",
                crate::util::folder_name(up.folder)
            ));
            crate::step7::online::prepare_upload_scratch(up.folder, req.scratch)?;
            up.program_folder
                .map(str::to_string)
                .or_else(|| s7p_read::program_folder(req.scratch, Some(up.program)))
        }
    };
    let backup = if in_project {
        (req.progress)("backing up project…");
        crate::step7::online::prepare_scratch(project_dir, req.backup)
            .map_err(|e| format!("backup: {e}"))?;
        Some(req.backup.to_path_buf())
    } else {
        None
    };
    let exe = req
        .sclbench
        .as_ref()
        .map_err(|why| format!("sclbench for DB startup values: {why}"))?
        .clone();
    let keep_startup = req.keep_startup && in_project;
    // What the block was before the copy, to tell a take that changed its content from one
    // that left it as it was; only read on a take that copies the block.
    let block_key = req.block.to_ascii_uppercase();
    let before_content = if req.source_only {
        None
    } else {
        s7p_read::block_fingerprints(project_dir, &program)
            .ok()
            .and_then(|(_, blocks)| blocks.get(&block_key).cloned())
    };
    let written = if req.source_only {
        Written {
            warnings: Vec::new(),
            startup: None,
            positional: None,
        }
    } else {
        write_block(
            com,
            &program,
            req.block,
            keep_startup,
            req.scratch,
            source_program,
            source_folder.as_deref(),
            project_dir,
            &exe,
            backup.as_deref(),
            !in_project,
            req.progress,
            origin,
        )?
    };
    let mut warnings = written.warnings;
    let root = marks::sync_root(req.project);
    let previous = root.as_ref().and_then(|root| marks::load(root, req.block));
    let backup_for_mark = backup_for_mark(previous.as_ref(), backup.as_deref());
    let positional = if req.source_only {
        previous.clone()
    } else {
        match written.positional {
            Some(members) => Some(PositionalMark {
                members,
                backup: backup_for_mark,
                comments: 0,
                titles: 0,
                code: false,
            }),
            None if in_project && !names::is_db_block(req.block) => code::mark_for_take(
                req.project,
                Some(&program),
                req.block,
                backup.as_deref(),
                previous.as_ref(),
                &exe,
                None,
            ),
            None => None,
        }
    };
    if !req.source_only
        && let Some(root) = root
        && let Err(why) = marks::set(&root, req.block, positional.as_ref())
    {
        warnings.push(format!("positional names mark not kept: {why}"));
    }
    let source_setup = req.setup_with_rust();
    let source_out = update_source_after_copy(
        UpdateSourceArgs {
            project: req.project,
            block: req.block,
            update_source: req.update_source || req.source_only,
            scratch: req.scratch,
            scratch_folder: source_folder.as_deref(),
            progress: req.progress,
            program: &program,
            source_program,
            project_dir,
            exe: &exe,
            backup_project: backup.as_deref(),
            setup: source_setup,
            warnings: &mut warnings,
            origin,
            linked_keeps: linked_keeps.as_ref(),
        },
        com,
    );
    // A take that replaced the block without updating its source (checkbox off, or the
    // update refused or failed) leaves a record so fresh status keeps it stale even when
    // the block is newer than its source and the time stamps alone say in step. A
    // successful source update ends the record. The same block content before and after
    // leaves the record file alone.
    let after_fp = s7p_read::block_fingerprints(project_dir, &program).ok();
    let actual_program = after_fp
        .as_ref()
        .map(|(actual, _)| actual.clone())
        .unwrap_or_else(|| program.clone());
    let after_content = after_fp
        .as_ref()
        .and_then(|(_, blocks)| blocks.get(&block_key).cloned());
    if source_out.as_ref().is_some_and(|su| su.updated) {
        let su = source_out.as_ref();
        let file = su.and_then(|su| su.file.as_deref());
        let others = su.map(|su| su.with.as_slice()).unwrap_or(&[]);
        for block in std::iter::once(req.block).chain(others.iter().map(String::as_str)) {
            if let Err(why) = evidence::clear_not_updated(project_dir, &actual_program, file, block)
            {
                crate::ops::sclbench_exe::daemon_log(&format!(
                    "source not updated evidence: {why}"
                ));
            }
        }
    } else if !req.source_only
        && after_content.is_some()
        && before_content.as_deref() != after_content.as_deref()
    {
        match source::find_for(project_dir, &program, req.block) {
            Ok(Some(src)) => {
                let symbols = source::symbol_map(project_dir, &program);
                let hash = evidence::unit_hashes(&src.raw, &symbols)
                    .get(&block_key)
                    .cloned();
                if let Some(hash) = hash {
                    let detail = source_out
                        .as_ref()
                        .map(|su| su.detail.as_str())
                        .filter(|detail| !detail.trim().is_empty());
                    if let Err(why) = evidence::record_not_updated(
                        project_dir,
                        &actual_program,
                        &src.file_name,
                        req.block,
                        &hash,
                        before_content.as_deref(),
                        after_content.as_deref(),
                        detail,
                    ) {
                        crate::ops::sclbench_exe::daemon_log(&format!(
                            "source not updated evidence: {why}"
                        ));
                    }
                }
            }
            Ok(None) => {}
            Err(why) => {
                crate::ops::sclbench_exe::daemon_log(&format!(
                    "source not updated evidence: {why}"
                ));
            }
        }
    }
    let word = origin.take_source();
    let the = format!("the {word}");
    let mut summary = if req.source_only {
        match &source_out {
            Some(su) if su.updated => format!("{} source updated", req.block),
            Some(_) => format!("{} source not updated", req.block),
            None => format!("{} has no source to update", req.block),
        }
    } else {
        match written.startup {
            Some((kept, from)) => format!(
                "DB compiled from merged source ({word} structure): startup values kept for {kept} members, {from} from {the}"
            ),
            None if origin == Origin::Upload => format!(
                "{block} copied from the {label}",
                block = req.block,
                label = crate::desktop::online_diff::upload_label(
                    &upload
                        .as_ref()
                        .map(|u| crate::util::folder_name(u.folder))
                        .unwrap_or_default()
                )
            ),
            None => format!(
                "{block} copied from the scratch copy of the CPU",
                block = req.block
            ),
        }
    };
    if !req.source_only
        && let Some(mark) = &positional
    {
        if mark.code {
            summary.push_str(&format!("; {} can come back with M", mark.code_counts()));
        } else {
            summary.push_str(&format!(
                "; positional names: {} members (STATn)",
                mark.members
            ));
        }
    }
    if let Some(su) = &source_out {
        if su.updated {
            if req.source_only {
                if let Some(file) = &su.file {
                    summary = format!("{} source {file} updated", req.block);
                }
                if let Some(rest) = su.detail.strip_prefix("updated") {
                    summary.push_str(rest);
                }
            } else if let Some(file) = &su.file {
                summary.push_str(&format!("; source {file} updated"));
                if let Some(rest) = su.detail.strip_prefix("updated") {
                    summary.push_str(rest);
                }
            }
        } else if let Some(next) =
            hints::next_step_after_stale(project_dir, Some(&program), req.block, su)
        {
            summary.push_str(&format!("; {next}"));
        }
    }
    (req.progress)("updating sync folder and .sclb…");
    let sync_members: Vec<String> = match &source_out {
        Some(su) if su.updated => std::iter::once(req.block.to_string())
            .chain(su.with.iter().cloned())
            .collect(),
        _ => vec![req.block.to_string()],
    };
    match update_sync(
        req.project,
        project_dir,
        &program,
        req.block,
        &sync_members,
        com,
        req.sclbench.clone(),
        &mut warnings,
    ) {
        Ok(note) if !note.is_empty() && !warnings.contains(&note) => {
            summary.push_str(&format!("; {note}"));
        }
        Ok(_) => {}
        Err(why) => warnings.push(format!("sync folder not updated: {why}")),
    }
    (req.progress)("checking time stamps…");
    let mut stamp_conflicts = Vec::new();
    let mut stamp_pairs = None;
    let mut stamp_failure = None;
    match stamps_of(&exe, project_dir, &program) {
        Ok(detail) if detail.conflicts > 0 => {
            crate::ops::sclbench_exe::daemon_log(&detail.full_line());
            warnings.push(detail.line);
            stamp_conflicts = detail.open;
            stamp_pairs = detail.pairs;
        }
        Ok(_) => {}
        Err(why) => {
            warnings.push(format!("time stamps not checked: {why}"));
            stamp_failure = Some(why);
        }
    }
    drop(held);
    // The merge's own warnings (members new from the source) are added by the caller through
    // the write result; keep the summary and backup path with them.
    if let Some(b) = &backup {
        crate::ops::sclbench_exe::daemon_log(&format!(
            "restore_from_{}: {} backup at {}",
            word.to_ascii_lowercase(),
            req.block,
            b.display()
        ));
    }
    let outcome = RestoreOutcome {
        block: req.block.to_string(),
        backup: backup.map(|p| p.display().to_string()),
        summary,
        warnings,
        source: source_out,
        positional,
        rechecked: None,
        recheck_failure: None,
        stamp_conflicts,
        stamp_pairs,
        stamp_failure,
    };
    Ok(outcome)
}

/// What a restore of one block reads before it writes, and nothing more: the merge the DB's
/// startup values would be written from.
pub struct PreviewRequest<'a> {
    pub project: &'a ProjectRef,
    pub program: Option<&'a ProgramRef>,
    pub block: &'a str,
    /// The scratch copy the block is uploaded into (the write then reuses it).
    pub scratch: &'a Path,
    pub setup: ComSetup,
    pub sclbench: Result<PathBuf, String>,
    pub seen: &'a Seen,
}

/// The DB merge a "Take from CPU" would compile for `block`, read before the write so the
/// confirmation can say what the project's startup values would be: `(kept, from_cpu)`, the
/// members that keep the project's initial value and those whose path or type the project does
/// not have (they take the CPU's), and the written members that get positional names. Writes
/// nothing into the project; the CPU is only uploaded into the scratch copy, which the write
/// then reuses. `Err`: the block is not a DB of the project, or the read failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewCounts {
    pub kept: usize,
    pub from_cpu: usize,
    pub positional: usize,
    /// The merge has no member list to keep values in (an instance DB): the write copies the
    /// block as without the checkbox, so the preview says so and the checkbox is not offered.
    pub copy: bool,
    /// The FB of an instance DB, as the source being taken names it by number (the project's own
    /// text names it by symbol).
    pub instance_fb: Option<String>,
}

pub fn preview_startup_values(req: PreviewRequest<'_>) -> Result<PreviewCounts, String> {
    let dir = req
        .project
        .path
        .as_deref()
        .ok_or("the project title names no folder")?;
    let project_dir = Path::new(dir);
    let held = WriteLock::system()
        .take(&Writer::new("s7daemon", &req.project.name))
        .map_err(|e| e.to_string())?;
    if let Some(why) = checks::refusal_online(req.seen) {
        return Err(why);
    }
    let program = resolve_program(project_dir, req.program)?;
    if !project_has_block(project_dir, &program, req.block)? {
        return Err(format!(
            "{} is not in the project: nothing to keep",
            req.block
        ));
    }
    let exe = req
        .sclbench
        .as_ref()
        .map_err(|why| format!("sclbench for DB startup values: {why}"))?
        .clone();
    let mut com_box = crate::step7::session::connect(rust_setup(req.setup), req.project.clone());
    let com = com_box.as_mut();
    progress::phase(Phase::Named("online-restore"));
    upload_block(com, req.project, &program, req.block, req.scratch)?;
    let merged = merge_for_write(
        &exe,
        &program,
        req.block,
        project_dir,
        req.scratch,
        &program,
        None,
        Origin::Cpu,
    )?;
    drop(held);
    Ok(PreviewCounts {
        kept: merged.kept,
        from_cpu: merged.missing.len(),
        positional: merged.positional,
        copy: !merged.uses_merged_source(),
        instance_fb: hints::instance_fb(&merged.source),
    })
}

/// The upload side of a startup-values preview: its folder, program and folder id.
pub struct UploadPreview<'a> {
    pub folder: &'a Path,
    pub program: &'a ProgramRef,
    pub program_folder: Option<&'a str>,
}

/// What a take from the upload reads before it writes: the same merged-DB preview as the CPU
/// take, read from the project and the upload files directly (no scratch copy, no COM).
pub struct UploadPreviewRequest<'a> {
    pub project: &'a ProjectRef,
    pub program: Option<&'a ProgramRef>,
    pub block: &'a str,
    pub upload: UploadPreview<'a>,
    pub sclbench: Result<PathBuf, String>,
}

pub fn preview_upload_startup_values(
    req: UploadPreviewRequest<'_>,
) -> Result<PreviewCounts, String> {
    let dir = req
        .project
        .path
        .as_deref()
        .ok_or("the project title names no folder")?;
    let project_dir = Path::new(dir);
    let program = resolve_program(project_dir, req.program)?;
    if !project_has_block(project_dir, &program, req.block)? {
        return Err(format!(
            "{} is not in the project: nothing to keep",
            req.block
        ));
    }
    let exe = req
        .sclbench
        .as_ref()
        .map_err(|why| format!("sclbench for DB startup values: {why}"))?
        .clone();
    let source_folder = req
        .upload
        .program_folder
        .map(str::to_string)
        .or_else(|| s7p_read::program_folder(req.upload.folder, Some(req.upload.program)));
    let merged = merge_for_write(
        &exe,
        &program,
        req.block,
        project_dir,
        req.upload.folder,
        req.upload.program,
        source_folder.as_deref(),
        Origin::Upload,
    )?;
    Ok(PreviewCounts {
        kept: merged.kept,
        from_cpu: merged.missing.len(),
        positional: merged.positional,
        copy: !merged.uses_merged_source(),
        instance_fb: hints::instance_fb(&merged.source),
    })
}

/// Refreshes the block's source after it was taken (`update_source`): AWL or SCL, under the
/// same write lock and refusal. A failure here never undoes the block: the source is restored
/// from its backup and the reason goes into the warnings and the outcome's source state.
struct UpdateSourceArgs<'a> {
    project: &'a ProjectRef,
    block: &'a str,
    update_source: bool,
    /// The scratch copy of the source project (the CPU upload or the upload copy).
    scratch: &'a Path,
    /// The source program's Blocks folder id in the scratch copy, when known.
    scratch_folder: Option<&'a str>,
    progress: &'a mut dyn FnMut(&str),
    /// The project's target program (where the written block and its source live).
    program: &'a ProgramRef,
    /// The program of the source copy the block came from.
    source_program: &'a ProgramRef,
    project_dir: &'a Path,
    exe: &'a Path,
    backup_project: Option<&'a Path>,
    setup: ComSetup,
    warnings: &'a mut Vec<String>,
    origin: Origin,
    linked_keeps: Option<&'a crate::ops::sclb::LinkedKeeps>,
}

fn update_source_after_copy(
    args: UpdateSourceArgs<'_>,
    com: &mut dyn Step7,
) -> Option<SourceUpdate> {
    if !args.update_source {
        return None;
    }
    let out = args.scratch.join("restore-out");
    let before_in_step = status::in_step_blocks(args.exe, args.project_dir, args.program);
    let src = source::find_for(args.project_dir, args.program, args.block);
    let res = match src {
        Ok(Some(src)) if src.kind == source::SourceKind::Scl => {
            let symbols = source::symbol_map(args.project_dir, args.program);
            let folder = crate::s7p_read::program_folder(args.project_dir, Some(args.program));
            let source_folder = args.scratch_folder.map(str::to_string).or_else(|| {
                crate::s7p_read::program_folder(args.scratch, Some(args.source_program))
            });
            let donor = args
                .backup_project
                .filter(|p| p.is_dir())
                .unwrap_or(args.project_dir);
            let names_from = match &folder {
                Some(f) => format!("{}:{}", donor.display(), f),
                None => donor.display().to_string(),
            };
            let mut runner = scl::ComRunner {
                com,
                exe: args.exe,
                setup: args.setup,
                project: args.project,
                folder: source_folder,
                names_from,
                origin: args.origin,
            };
            let update = scl::SclUpdate {
                project_dir: args.project_dir,
                program: args.program,
                block: args.block,
                source: src,
                symbols: &symbols,
                scratch: args.scratch,
                scratch_program: args.source_program,
                before_in_step: &before_in_step,
                out: &out,
                progress: args.progress,
                linked_keeps: args.linked_keeps,
            };
            scl::update_after_copy(&mut runner, update)
        }
        _ => source::update_after_copy(source::UpdateRequest {
            project: args.project,
            program: args.program,
            block: args.block,
            scratch: args.scratch,
            scratch_folder: args.scratch_folder,
            before_in_step: &before_in_step,
            origin: args.origin,
            out: &out,
            sclbench: args.exe,
            com,
            progress: args.progress,
        }),
    };
    let warnings = args.warnings;
    match res {
        Ok(up) => {
            if !up.updated && up.file.is_some() {
                warnings.push(format!(
                    "source {} not updated: {}",
                    up.file.as_deref().unwrap_or(""),
                    up.detail
                ));
            }
            Some(up)
        }
        Err(why) => {
            warnings.push(format!("source not updated: {why}"));
            Some(SourceUpdate {
                state: SourceState::Stale,
                detail: why,
                updated: false,
                file: None,
                with: Vec::new(),
            })
        }
    }
}

impl RestoreRequest<'_> {
    fn setup_with_rust(&self) -> ComSetup {
        rust_setup(self.setup.clone())
    }
}

/// The session helper the online commands need (32-bit COM, over `s7com32.exe`).
fn rust_setup(setup: ComSetup) -> ComSetup {
    ComSetup {
        helper: crate::config::HelperKind::Rust,
        ..setup
    }
}

/// The S7 program named, or the project's only program when the comparison named none.
fn resolve_program(dir: &Path, program: Option<&ProgramRef>) -> Result<ProgramRef, String> {
    if let Some(p) = program {
        return Ok(p.clone());
    }
    let programs = s7p_read::program_blocks(dir)?;
    let mut with_blocks: Vec<ProgramRef> = programs
        .into_iter()
        .filter(|p| p.blocks.is_some())
        .map(|p| p.program)
        .collect();
    match with_blocks.len() {
        1 => Ok(with_blocks.remove(0)),
        0 => Err("the project has no S7 program with blocks".into()),
        _ => Err("the project has several S7 programs: select the block in one of them".into()),
    }
}

fn program_blocks_has_block(
    programs: &[s7p_read::ProgramBlocks],
    program: &ProgramRef,
    block: &str,
) -> Result<bool, String> {
    let found = match s7p_read::unique_program_blocks(programs, &program.name, "the project", true)
    {
        Ok(found) => found,
        Err(ambiguous) => {
            if program.parent.is_empty() {
                return Err(ambiguous);
            }
            let mut matches = programs.iter().filter(|p| {
                p.blocks.is_some()
                    && p.program.name.eq_ignore_ascii_case(&program.name)
                    && p.program.parent.eq_ignore_ascii_case(&program.parent)
            });
            match (matches.next(), matches.next()) {
                (Some(only), None) => Some(only),
                _ => return Err(ambiguous),
            }
        }
    };
    let Some(found) = found else {
        return Err(format!(
            "the project has no S7 program named {}{}",
            program.name,
            if program.parent.is_empty() {
                String::new()
            } else {
                format!(" on {}", program.parent)
            }
        ));
    };
    Ok(found
        .blocks
        .as_ref()
        .is_some_and(|bs| bs.iter().any(|b| b.name.eq_ignore_ascii_case(block))))
}

fn project_has_block(dir: &Path, program: &ProgramRef, block: &str) -> Result<bool, String> {
    let programs = s7p_read::program_blocks(dir)?;
    program_blocks_has_block(&programs, program, block)
}

/// Uploads `block` from the CPU into `scratch` unless the scratch already holds it.
fn upload_block(
    com: &mut dyn Step7,
    project: &ProjectRef,
    program: &ProgramRef,
    block: &str,
    scratch: &Path,
) -> Result<(), String> {
    if crate::step7::online::uploaded(scratch, block) {
        return Ok(());
    }
    let dir = project
        .path
        .as_deref()
        .ok_or("the project title names no folder")?;
    let _ = crate::step7::online::prepare_listed_scratch(Path::new(dir), scratch)?;
    progress::phase(Phase::Named("online-upload"));
    progress::item(block);
    let blocks = [block.to_ascii_uppercase()];
    let uploaded = com.online_upload(Some(program), &blocks, scratch)?;
    match uploaded
        .blocks
        .iter()
        .find(|o| o.name.eq_ignore_ascii_case(block))
    {
        None => return Err(format!("online-upload gave no answer for {block}")),
        Some(outcome) => {
            if let s7com::protocol::Done::Error(why) = &outcome.done {
                return Err(format!("upload {block}: {why}"));
            }
        }
    }
    crate::step7::online::mark_uploaded(scratch, block);
    Ok(())
}

/// The DB source a write compiles: the source's structure with the project's initial values for
/// the members whose path and type it has. `--names-from` names the source's members from the
/// project's block when the interfaces match, so a DB the source holds flat (no declaration
/// text) keeps the project's values instead of taking the source's for every member.
#[allow(clippy::too_many_arguments)]
fn merge_for_write(
    exe: &Path,
    program: &ProgramRef,
    block: &str,
    project_dir: &Path,
    source_dir: &Path,
    source_program: &ProgramRef,
    source_folder: Option<&str>,
    origin: Origin,
) -> Result<merge::Merged, String> {
    let folder = s7p_read::program_folder(project_dir, Some(program));
    let scratch_folder = source_folder
        .map(str::to_string)
        .or_else(|| s7p_read::program_folder(source_dir, Some(source_program)));
    let names_from = names_from(project_dir, folder.as_deref());
    let the = format!("the {}", origin.take_source());
    let cpu_text = common::stl_text_named(
        exe,
        source_dir,
        block,
        scratch_folder.as_deref(),
        Some(&names_from),
    )
    .ok_or_else(|| format!("sclbench project stl could not decode {block} from {the} copy"))?;
    let project_text = common::stl_text(exe, project_dir, block, folder.as_deref())
        .ok_or_else(|| format!("sclbench project stl could not decode project {block}"))?;
    let types = merge::BeginTypes {
        cpu: db_begin_types(source_dir, scratch_folder.as_deref(), block, &cpu_text),
        project: db_begin_types(project_dir, folder.as_deref(), block, &project_text),
    };
    let udts = merge::UdtMaps {
        cpu: collect_udts(exe, source_dir, scratch_folder.as_deref(), &cpu_text),
        project: collect_udts(exe, project_dir, folder.as_deref(), &project_text),
    };
    Ok(merge::merge_db_source_with(
        &cpu_text,
        &project_text,
        &types,
        &udts,
    ))
}

fn udt_refs(text: &str) -> Vec<u16> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 4 <= bytes.len() {
        if !bytes[i..i + 3].eq_ignore_ascii_case(b"UDT") {
            i += 1;
            continue;
        }
        let before_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_';
        if !before_ok {
            i += 1;
            continue;
        }
        let mut j = i + 3;
        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        let start = j;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        let after_ok = j == bytes.len() || !bytes[j].is_ascii_alphanumeric() && bytes[j] != b'_';
        if j > start && after_ok {
            if let Ok(n) = text[start..j].parse::<u16>() {
                out.push(n);
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

fn collect_udts(
    exe: &Path,
    dir: &Path,
    folder: Option<&str>,
    text: &str,
) -> std::collections::BTreeMap<u16, String> {
    let mut out = std::collections::BTreeMap::new();
    let mut queue = udt_refs(text);
    while let Some(n) = queue.pop() {
        if out.contains_key(&n) {
            continue;
        }
        let Some(udt) = common::stl_text(exe, dir, &format!("UDT{n}"), folder) else {
            continue;
        };
        queue.extend(udt_refs(&udt));
        out.insert(n, udt);
    }
    out
}

/// The DB `block` (`DB100`) of `dir`, opened with shared access as a running STEP 7 holds it.
fn db_block(dir: &Path, folder: Option<&str>, block: &str) -> Result<Block, String> {
    let number = block
        .trim()
        .to_ascii_uppercase()
        .strip_prefix("DB")
        .and_then(|n| n.parse::<u32>().ok())
        .ok_or_else(|| format!("{block}: not a DB name"))?;
    let files = s7p_read::load_shared_files(dir)?;
    let project =
        sclbench_s7p::Project::from_files(files).map_err(|e| format!("{}: {e}", dir.display()))?;
    let blocks = project.blocks(folder).map_err(|e| e.to_string())?;
    blocks
        .into_iter()
        .find(|b| b.kind == BlockType::Db && b.number == number)
        .ok_or_else(|| format!("{block} not found in {}", dir.display()))
}

/// A DB's data subblock: its MC5CODE values and its SSBPART layout record.
fn db_data(block: &Block) -> Option<&Subblock> {
    block
        .subblocks
        .iter()
        .find(|sub| sub.kind == SubblockKind::DbData)
}

/// The decoded elementary type of each `BEGIN` assignment path of the DB `block` in `dir`,
/// paired in order with the paths the source `text` prints for it; empty when the source and
/// the DB record do not hold the same number of value lines (then the types are not known).
fn db_begin_types(
    dir: &Path,
    folder: Option<&str>,
    block: &str,
    text: &str,
) -> std::collections::BTreeMap<String, String> {
    let Ok(b) = db_block(dir, folder, block) else {
        return Default::default();
    };
    let Some(sub) = db_data(&b) else {
        return Default::default();
    };
    let values: Vec<_> = sclbench_mc7::db_contents(&sub.interface, &sub.code)
        .values
        .into_iter()
        .filter(|v| v.literal.is_some())
        .collect();
    let actuals = merge::ordered_actuals(text);
    if actuals.len() != values.len() {
        return Default::default();
    }
    actuals
        .into_iter()
        .zip(values)
        .map(|((path, _), value)| (path.to_ascii_uppercase(), format!("{:?}", value.ty)))
        .collect()
}

/// The `--names-from` spec of the project `dir`: its block folder when its files name one, else
/// the project (which then must have a single block folder).
fn names_from(dir: &Path, folder: Option<&str>) -> String {
    match folder {
        Some(folder) => format!("{}:{folder}", dir.display()),
        None => dir.display().to_string(),
    }
}

/// Writes the block into the project, with the backup as the way back. A DB with `keep_startup`
/// is compiled from a merged source (source structure/attributes, project initial values);
/// anything else is copied from the scratch copy.
#[allow(clippy::too_many_arguments)]
pub(crate) fn write_block(
    com: &mut dyn Step7,
    program: &ProgramRef,
    block: &str,
    keep_startup: bool,
    source_dir: &Path,
    source_program: &ProgramRef,
    source_folder: Option<&str>,
    project_dir: &Path,
    exe: &Path,
    backup: Option<&Path>,
    proved_absent: bool,
    progress: &mut dyn FnMut(&str),
    origin: Origin,
) -> Result<Written, String> {
    let out = source_dir.join("restore-out");
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let word = origin.take_source();
    let the = format!("the {word}");
    let merged = if keep_startup {
        progress("merging DB startup values…");
        let merged = merge_for_write(
            exe,
            program,
            block,
            project_dir,
            source_dir,
            source_program,
            source_folder,
            origin,
        )?;
        merged.uses_merged_source().then_some(merged)
    } else {
        None
    };
    if let Some(merged) = merged {
        progress("compiling DB from source…");
        let source_path = source_dir.join(format!("{block}_merged.awl"));
        let bytes = encode_cp1252(&merged.source).map_err(|c| {
            format!("merged source of {block} has a character cp1252 cannot hold: {c:?}")
        })?;
        std::fs::write(&source_path, bytes)
            .map_err(|e| format!("{}: {e}", source_path.display()))?;
        if let Err(why) = com.write(program, block, &source_path, &out) {
            let rollback = rollback(com, program, block, backup, &out, proved_absent);
            return Err(format!(
                "compile merged DB source of {block}: {why}{}",
                rollback_note_for(backup.is_some(), rollback)
            ));
        }
        progress("checking DB after write…");
        if let Err(why) = verify_db(
            program,
            block,
            exe,
            project_dir,
            source_dir,
            source_program,
            source_folder,
            &merged,
            origin,
        ) {
            let rollback = rollback(com, program, block, backup, &out, proved_absent);
            return Err(format!(
                "{why}{}",
                rollback_note_for(backup.is_some(), rollback)
            ));
        }
        let mut warnings = Vec::new();
        if !merged.missing.is_empty() {
            let list = merged.missing.join(", ");
            warnings.push(format!(
                "members not in the project or with a mismatched type took values from {the}: {list}"
            ));
            crate::ops::sclbench_exe::daemon_log(&format!(
                "restore_from_{}: {} new from {word}: {list}",
                word.to_ascii_lowercase(),
                block
            ));
        }
        Ok(Written {
            warnings,
            startup: Some((merged.kept, merged.missing.len())),
            positional: (merged.positional > 0).then_some(merged.positional),
        })
    } else {
        progress("copying block into the project…");
        let copied: Result<(), String> = if origin.is_upload() {
            let blocks = [block.to_string()];
            if let Err(why) = s7p_read::program_blocks(source_dir).and_then(|ps| {
                s7p_read::unique_program_blocks(
                    &ps,
                    &source_program.name,
                    &source_dir.display().to_string(),
                    false,
                )
                .map(|_| ())
            }) {
                // The write never began: do not roll back (no remove_blocks).
                return Err(format!(
                    "copy {block} from the {word} copy into the project: {why}"
                ));
            }
            match com.copy_blocks(
                program,
                BlockFrom::Project {
                    project: source_dir,
                    program: &source_program.name,
                    station: "",
                    cpu: "",
                },
                &blocks,
                &out,
            ) {
                Ok(mut answers) => match answers.pop() {
                    Some(Ok(_)) => Ok(()),
                    Some(Err(why)) => Err(why),
                    None => Err(format!("copy {block} gave no answer")),
                },
                Err(why) => Err(why),
            }
        } else {
            com.copy_block(program, block, Some(source_dir), &out)
                .map(|_| ())
        };
        match copied {
            Ok(()) => {
                let folder = s7p_read::program_folder(project_dir, Some(program));
                let positional = common::stl_text(exe, project_dir, block, folder.as_deref())
                    .map(|text| merge::positional_members(&text))
                    .unwrap_or(0);
                Ok(Written {
                    warnings: Vec::new(),
                    startup: None,
                    positional: (positional > 0).then_some(positional),
                })
            }
            Err(why) => {
                let rollback = rollback(com, program, block, backup, &out, proved_absent);
                Err(format!(
                    "copy {block} from the {word} copy into the project: {why}{}",
                    rollback_note_for(backup.is_some(), rollback)
                ))
            }
        }
    }
}

/// What a write did: its warnings, and a merged DB's startup values (kept by the project,
/// taken from the CPU).
#[derive(Debug)]
pub(crate) struct Written {
    pub(crate) warnings: Vec<String>,
    startup: Option<(usize, usize)>,
    /// Members of the written DB with positional names, when any.
    positional: Option<usize>,
}

fn rollback_note(r: Result<(), String>) -> String {
    rollback_note_for(true, r)
}

/// The note for a rollback that had a backup (`Some`) or removed a block it had added.
fn rollback_note_for(backup: bool, r: Result<(), String>) -> String {
    match r {
        Ok(()) if backup => "; rolled back from the backup".into(),
        Ok(()) => "; removed the block the write added".into(),
        Err(why) => format!("; rollback failed: {why}"),
    }
}

pub(crate) fn rollback(
    com: &mut dyn Step7,
    program: &ProgramRef,
    block: &str,
    backup: Option<&Path>,
    out: &Path,
    proved_absent: bool,
) -> Result<(), String> {
    match backup {
        Some(b) => com
            .copy_block(program, block, Some(b), out)
            .map(|_| ())
            .map_err(|e| format!("copy {block} back from {}: {e}", b.display())),
        None if proved_absent => com.remove_blocks(program, &[block.to_string()], out),
        // No backup and no inventory proving the block absent: nothing was rolled back, and
        // never delete a block that may not have been added by this write.
        None => Err(format!(
            "cannot roll back {block}: there is no backup and its absence was not proved, so it was left as it is"
        )),
    }
}

/// After a compiled DB is written: its structure/layout (without initial values) agrees with
/// the source copy, and the project's kept initial values are still there.
#[allow(clippy::too_many_arguments)]
fn verify_db(
    program: &ProgramRef,
    block: &str,
    exe: &Path,
    project_dir: &Path,
    source_dir: &Path,
    source_program: &ProgramRef,
    source_folder: Option<&str>,
    merged: &merge::Merged,
    origin: Origin,
) -> Result<(), String> {
    let folder = s7p_read::program_folder(project_dir, Some(program));
    let after_diff = diff_text(exe, project_dir, block, folder.as_deref(), true)?;
    let scratch_folder = source_folder
        .map(str::to_string)
        .or_else(|| s7p_read::program_folder(source_dir, Some(source_program)));
    let cpu_diff = diff_text(exe, source_dir, block, scratch_folder.as_deref(), true)?;
    let after_block = db_block(project_dir, folder.as_deref(), block)?;
    let cpu_block = db_block(source_dir, scratch_folder.as_deref(), block)?;
    if !db_diff_matches(&after_diff, &cpu_diff, &after_block, &cpu_block) {
        return Err(format!(
            "DB {block} after the write does not match the {} structure",
            origin.take_source()
        ));
    }
    let after = common::stl_text(exe, project_dir, block, folder.as_deref())
        .ok_or_else(|| format!("sclbench project stl could not decode {block} after the write"))?;
    merge::check_kept(&merged.kept_values, &after)
        .map_err(|why| format!("DB {block} startup values after the write: {why}"))
}

/// Whether the DB after the write has the CPU's structure. A side whose declaration text names
/// its members only positionally (`STAT0`, `IN0`, ... from an upload) cannot be compared by
/// names: the decoded layout (the `verify --reconcile` rule: offsets, types, nesting, array
/// bounds) decides, and only the header is compared as text. When both sides have real names,
/// the whole diff text is compared as before.
fn db_diff_matches(after_diff: &str, cpu_diff: &str, after: &Block, cpu: &Block) -> bool {
    if !same_db_layout(after, cpu) {
        return false;
    }
    if positional_names_only(after_diff) || positional_names_only(cpu_diff) {
        norm_text(&diff_header(after_diff)) == norm_text(&diff_header(cpu_diff))
    } else {
        norm_text(after_diff) == norm_text(cpu_diff)
    }
}

/// Whether two DBs have the same layout by `verify --reconcile`'s rule: the same instance
/// origin, and either identical interface records or equal decoded members (positional paths
/// with offsets, sizes and types), which ignores the member names a source gives.
fn same_db_layout(after: &Block, cpu: &Block) -> bool {
    let (Some(a), Some(b)) = (db_data(after), db_data(cpu)) else {
        return false;
    };
    if instance_origin(a) != instance_origin(b) {
        return false;
    }
    if a.interface == b.interface {
        return true;
    }
    let (am, bm) = (
        sclbench_mc7::db_contents(&a.interface, &a.code).members,
        sclbench_mc7::db_contents(&b.interface, &b.code).members,
    );
    !am.is_empty() && am == bm
}

/// The FB or SFB an instance DB belongs to; global and UDT-declared DBs are no instance.
fn instance_origin(sub: &Subblock) -> Option<(u8, u16)> {
    match sclbench_mc7::db_origin(&sub.interface)? {
        DbOrigin::Fb(number) => Some((0, number)),
        DbOrigin::Sfb(number) => Some((1, number)),
        DbOrigin::Global | DbOrigin::Udt(_) => None,
    }
}

/// The diff text before the DB's declarations (`DATA_BLOCK`, header fields, `FB n`/`UDT n`).
fn diff_header(text: &str) -> String {
    text.lines()
        .take_while(|line| {
            let u = line.trim().to_ascii_uppercase();
            !(u.starts_with("STRUCT") || u.starts_with("VAR_") || u == "VAR" || u == "VAR ;")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Whether every member named in the diff text's declarations is a positional `STATn`, `INn`,
/// `OUTn`, `IOn` or `TEMPn` (an upload's names, from its SSBPART record).
fn positional_names_only(text: &str) -> bool {
    let mut in_decls = false;
    let mut any = false;
    for line in text.lines() {
        let (code, _) = sclbench_mc7::split_comment(line.trim());
        let upper = code.trim().to_ascii_uppercase();
        if upper.starts_with("STRUCT")
            || upper.starts_with("VAR_")
            || upper == "VAR"
            || upper == "VAR ;"
        {
            in_decls = true;
            continue;
        }
        if upper.starts_with("END_STRUCT") || upper == "END_VAR" {
            in_decls = false;
            continue;
        }
        if !in_decls {
            continue;
        }
        let Some((name, _)) = code.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        if !positional_name(name) {
            return false;
        }
        any = true;
    }
    any
}

fn positional_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    ["STAT", "IN", "OUT", "IO", "TEMP"]
        .into_iter()
        .any(|prefix| {
            upper
                .strip_prefix(prefix)
                .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
        })
}

fn norm_text(text: &str) -> String {
    text.lines()
        .map(|l| l.trim().trim_end_matches(';').trim().to_ascii_uppercase())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn diff_text(
    exe: &Path,
    project: &Path,
    block: &str,
    folder: Option<&str>,
    without_initial: bool,
) -> Result<String, String> {
    let mut args = vec![
        "project".to_string(),
        "diff-text".to_string(),
        project.display().to_string(),
        block.to_string(),
    ];
    if let Some(folder) = folder {
        args.extend(["--folder".to_string(), folder.to_string()]);
    }
    if without_initial {
        args.push("--without-initial-values".to_string());
    }
    args.push("--json".to_string());
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = Sclbench {
        exe: exe.to_path_buf(),
    }
    .run(&refs)?;
    if ran.code != Some(0) {
        return Err(crate::ops::sclbench_exe::why(&ran, "project diff-text"));
    }
    #[derive(serde::Deserialize)]
    struct Answer {
        text: String,
    }
    serde_json::from_str::<Answer>(ran.stdout.trim())
        .map(|a| a.text)
        .map_err(|e| format!("sclbench project diff-text: its JSON: {e}"))
}

/// The sync folder with the sclbench.exe the take located beside the daemon (or why none):
/// without it `Edits` cannot record the changed block in the `.sclb` and queues it instead.
fn sync_dir_for_update(root: &Path, sclbench: Result<PathBuf, String>) -> SyncDir {
    SyncDir::new(root, "git").with_sclbench(sclbench)
}

/// Item lines of an export that say the `.sclb` did not keep the written block (or queued the
/// edit): the take's result line and notification warn about these, never fail them.
fn not_kept_lines(report: &crate::ops::Report) -> Vec<String> {
    report
        .items
        .iter()
        .filter_map(|i| {
            let note = i.note.to_ascii_lowercase();
            (note.contains("not kept") || note.contains("queued") || i.outcome == "queued")
                .then(|| i.note.clone())
        })
        .collect()
}

/// Brings the sync folder and its `.sclb` up to date for the one block (through the export's
/// `Edits::from_step7` and `record`), returning what it recorded if it says so.
#[allow(clippy::too_many_arguments)]
fn update_sync(
    project: &ProjectRef,
    project_dir: &Path,
    program: &ProgramRef,
    block: &str,
    members: &[String],
    com: &mut dyn Step7,
    sclbench: Result<PathBuf, String>,
    warnings: &mut Vec<String>,
) -> Result<String, String> {
    let Some(root) = sync::sync_folder(project) else {
        return Ok(String::new());
    };
    let root = PathBuf::from(root);
    if !root.join(sync::SETTINGS).is_file() {
        warnings
            .push("sync folder not found beside the project; sync and .sclb not updated".into());
        return Ok(String::new());
    }
    let sync = sync_dir_for_update(&root, sclbench);
    let mut resolver = Always(Resolution::Step7);
    let mut wanted = vec![Wanted::block(program.clone(), block.to_string())];
    if let Ok(Some(src)) = source::find_for(project_dir, program, block) {
        wanted.push(Wanted::source(program.clone(), src.name));
    }
    let (report, sync_warnings) = crate::ops::export_take_members(
        &sync,
        project,
        com,
        &mut resolver,
        Some(&wanted),
        block,
        members,
    )?;
    for line in sync_warnings {
        if !warnings.contains(&line) {
            warnings.push(line);
        }
    }
    let note = report
        .items
        .iter()
        .find_map(|i| {
            let note = i.note.trim();
            (!note.is_empty()).then(|| note.to_string())
        })
        .unwrap_or_default();
    let not_kept = not_kept_lines(&report);
    if !not_kept.is_empty() {
        for line in not_kept {
            if !warnings.contains(&line) {
                warnings.push(line);
            }
        }
    } else if report.summary.to_ascii_lowercase().contains("queued")
        || report.summary.to_ascii_lowercase().contains("not kept")
    {
        warnings.push(report.summary.clone());
    }
    if !report.ok {
        warnings.push(format!("sync folder: {}", report.summary));
    }
    Ok(note)
}

fn stamps_of(
    exe: &Path,
    project_dir: &Path,
    program: &ProgramRef,
) -> Result<crate::ops::sclbench_exe::StampsDetail, String> {
    let folder = s7p_read::program_folder(project_dir, Some(program));
    let args = stamps_args(project_dir, folder);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = Sclbench {
        exe: exe.to_path_buf(),
    }
    .run(&refs)?;
    stamps_detail(&ran)
}

/// A summary line for a restore update (`Progress`'s text and the status line's start).
pub fn progress_text(state: &RestoreState) -> String {
    match state {
        RestoreState::Progress(text) => text.clone(),
        RestoreState::Preview {
            kept,
            from_cpu,
            copy,
            ..
        } => {
            if *copy {
                "the block will be copied as without the checkbox: no startup values kept".into()
            } else {
                RestoreState::startup_line(*kept, *from_cpu)
            }
        }
        RestoreState::Done(o) => o.summary.clone(),
        RestoreState::Failed(why) => format!("failed: {why}"),
        RestoreState::NameProgress(text) => text.clone(),
        RestoreState::Named(o) if o.error => format!("failed: {}", o.summary),
        RestoreState::Named(o) => o.summary.clone(),
        RestoreState::NameList { list } if list.members.is_empty() => list
            .reason
            .clone()
            .unwrap_or_else(|| "no names to propose".into()),
        RestoreState::NameList { list } => list.counts_text(),
        RestoreState::CodeList { list } => list.summary_line(),
        RestoreState::NameWritten(o) if o.error => format!("failed: {}", o.summary),
        RestoreState::NameWritten(o) => o.summary.clone(),
    }
}

#[cfg(test)]
mod tests;
