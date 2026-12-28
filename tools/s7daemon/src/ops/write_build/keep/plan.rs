use crate::desktop::selection::ProgramRef;
use crate::desktop::title::ProjectRef;
use crate::ops::Report;
use crate::ops::sclbench_exe::{Sclbench, why};
use crate::ops::write_build::Host;
use crate::ops::write_build::checks;
use crate::s7p_read;
use crate::sync as s7sync;
use crate::sync::SyncDir;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::outcome::{KeepOutcome, KeepSource, SourcePlan, norm_block};
use super::source;
use super::sync::{SyncChange, sync_change_for_source};

pub(super) struct WrittenCopy {
    pub(super) copy: PathBuf,
    pub(super) folder: Option<String>,
}

pub(super) struct Plan {
    pub(super) copy: WrittenCopy,
    pub(super) copy_ref: ProjectRef,
    pub(super) sync: SyncDir,
    pub(super) copy_dir: PathBuf,
    pub(super) out: PathBuf,
    pub(super) program: ProgramRef,
    pub(super) sync_plc: String,
    pub(super) before_prog: s7p_read::ProgramSnap,
    pub(super) from_files: bool,
    pub(super) sources: Vec<SourcePlan>,
    pub(super) source_syncs: Vec<SyncChange>,
    pub(super) backup: PathBuf,
    pub(super) outcome: KeepOutcome,
}

pub(super) fn scl_json(scl: &Sclbench, args: &[&str], what: &str) -> Result<Value, String> {
    let ran = scl.run(args)?;
    if ran.code != Some(0) {
        return Err(why(&ran, what));
    }
    serde_json::from_str(ran.stdout.trim())
        .map_err(|e| format!("sclbench {what}: its output is not JSON ({e})"))
}

fn written_copy(scl: &Sclbench, sclb: &Path) -> Result<WrittenCopy, String> {
    let sclb_s = sclb.display().to_string();
    let value = scl_json(
        scl,
        &["accept-diff", "list", &sclb_s, "--json"],
        "accept-diff list",
    )?;
    if let Some(problem) = value.get("problem").and_then(Value::as_str)
        && !problem.trim().is_empty()
    {
        return Err(format!("the written copy cannot be read: {problem}"));
    }
    let copy = value
        .get("copy")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or("the .sclb records no written copy; write the project into STEP 7 first")?;
    let copy_path = PathBuf::from(copy);
    if !copy_path.is_dir() {
        return Err(format!(
            "the written copy {} is gone; write the project into STEP 7 first",
            copy_path.display()
        ));
    }
    Ok(WrittenCopy {
        copy: copy_path,
        folder: value
            .get("folder")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string),
    })
}

/// The stored original in the `.sclb` that the dry run checked: its folder, block and content
/// hash. Another `.sclb` original with the same copy would give another identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct OriginalIdentity {
    folder: String,
    block: String,
    content_hash: String,
    hash_version: u32,
}

fn keep_check(
    scl: &Sclbench,
    sclb: &Path,
    block: &str,
    folder: Option<&str>,
) -> Result<OriginalIdentity, String> {
    let sclb_s = sclb.display().to_string();
    let mut args = vec![
        "keep-original".to_string(),
        sclb_s,
        block.to_string(),
        "--dry-run".into(),
        "--json".into(),
    ];
    if let Some(folder) = folder {
        args.extend(["--folder".into(), folder.to_string()]);
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let value = scl_json(scl, &refs, "keep-original")?;
    let text = |key: &str, what: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .ok_or_else(|| format!("the keep-original check named no {what}"))
    };
    let folder = text("folder", "folder")?;
    let block = text("block", "block")?;
    let content_hash = text("content_hash", "content hash of the stored original")?;
    let hash_version = value
        .get("hash_version")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or("the keep-original check named no hash version of the stored original")?;
    Ok(OriginalIdentity {
        folder,
        block,
        content_hash,
        hash_version,
    })
}

pub(super) fn keep_record(
    scl: &Sclbench,
    sclb: &Path,
    block: &str,
    reason: &str,
    folder: Option<&str>,
) -> Result<(), String> {
    let sclb_s = sclb.display().to_string();
    let mut args = vec![
        "keep-original".to_string(),
        sclb_s,
        block.to_string(),
        "--json".into(),
    ];
    if let Some(folder) = folder {
        args.extend(["--folder".into(), folder.to_string()]);
    }
    if !reason.trim().is_empty() {
        args.extend(["--reason".into(), reason.trim().to_string()]);
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = scl.run(&refs)?;
    if ran.code != Some(0) {
        return Err(why(&ran, "keep-original"));
    }
    Ok(())
}

fn same_file(a: &Path, b: &Path) -> bool {
    s7sync::same_path(&a.to_string_lossy(), &b.to_string_lossy())
}

/// A status problem that means the sync files or the project could not be read. The normal
/// notes (a source newer than its blocks, a block defined by two sources) are not refused.
pub(super) fn status_refusal(report: &Report) -> Option<String> {
    report
        .read_problems
        .first()
        .map(|p| format!("the copy's files or project could not be read: {p}"))
}

fn copy_sync(
    copy: &ProjectRef,
    sclb: &Path,
    host: &mut dyn Host,
    scl: &Sclbench,
) -> Result<SyncDir, String> {
    let sync_path = s7sync::sync_folder(copy)
        .ok_or_else(|| format!("{} has no folder for a sync folder", copy.name))?;
    let root = PathBuf::from(&sync_path);
    if !root.is_dir() {
        return Err(format!(
            "the copy has no sync folder {}; sync it first",
            root.display()
        ));
    }
    let sync = SyncDir::new(&root, &host.git()).with_sclbench(Ok(scl.exe.clone()));
    let project_path = copy.path.as_deref().unwrap_or_default();
    s7sync::refuse_keep_failed_beside(Path::new(project_path))?;
    let settings = sync.settings();
    if settings.project.is_empty() || !s7sync::same_path(&settings.project, project_path) {
        return Err(format!(
            "{} is not the sync folder of {}",
            root.display(),
            project_path
        ));
    }
    if let Some(linked) = settings.sclb.as_deref()
        && !same_file(Path::new(linked), sclb)
    {
        return Err(format!(
            "{} is linked to {}, not to {}",
            root.display(),
            linked,
            sclb.display()
        ));
    }
    if !sync.has_base() {
        return Err(format!(
            "the sync folder {} has no base; run 2 STEP 7 -> Disk first",
            root.display()
        ));
    }
    let status = crate::ops::status(&sync, copy)?;
    if let Some(first) = status.items.first() {
        return Err(format!(
            "the copy's sync folder has changes not yet synced: {} ({})",
            first.key, first.outcome
        ));
    }
    if let Some(why) = status_refusal(&status) {
        return Err(why);
    }
    let dirty = sync
        .git
        .run(&["status", "--porcelain"])
        .map_err(|e| format!("sync folder git status: {e}"))?;
    // s7daemon writes its settings itself (the remembered upload); a keep commits and rolls back
    // only its own paths, so they stay as they are
    let other = dirty
        .lines()
        .find(|line| line.get(3..) != Some(crate::sync::SETTINGS));
    if let Some(line) = other {
        return Err(format!(
            "the copy's sync folder has uncommitted changes; commit the sync folder first (git shows {})",
            line.trim()
        ));
    }
    Ok(sync)
}

pub(super) fn program_in<'a>(
    snap: &'a s7p_read::ProjectSnap,
    program: &ProgramRef,
) -> Option<&'a s7p_read::ProgramSnap> {
    snap.programs.iter().find(|p| {
        p.program.name.eq_ignore_ascii_case(&program.name)
            && (program.parent.is_empty() || p.program.parent.eq_ignore_ascii_case(&program.parent))
    })
}

fn pick_program(
    snap: &s7p_read::ProjectSnap,
    block: &str,
    folder: Option<&str>,
    plc: Option<&str>,
    settings: &s7sync::Settings,
) -> Result<(ProgramRef, String, Option<String>), String> {
    let norm = norm_block(block);
    let has_block =
        |p: &s7p_read::ProgramSnap| p.blocks.keys().any(|b| b.eq_ignore_ascii_case(&norm));
    let mut candidates: Vec<&s7p_read::ProgramSnap> =
        snap.programs.iter().filter(|p| has_block(p)).collect();
    if let Some(folder) = folder {
        let folded: String = folder
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        let by_folder: Vec<_> = candidates
            .iter()
            .copied()
            .filter(|p| {
                p.folder.as_deref().is_some_and(|f| {
                    let f: String = f.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
                    f.eq_ignore_ascii_case(&folded)
                })
            })
            .collect();
        if !by_folder.is_empty() {
            candidates = by_folder;
        }
    }
    if let Some(plc) = plc {
        let wanted = plc.trim();
        let by_plc: Vec<_> = candidates
            .iter()
            .copied()
            .filter(|p| {
                p.folder
                    .as_deref()
                    .is_some_and(|f| f.eq_ignore_ascii_case(wanted))
                    || p.program.name.eq_ignore_ascii_case(wanted)
                    || p.program.parent.eq_ignore_ascii_case(wanted)
                    || settings
                        .programs
                        .get(wanted)
                        .is_some_and(|w| w.name.eq_ignore_ascii_case(&p.program.name))
            })
            .collect();
        if by_plc.is_empty() {
            return Err(format!(
                "no S7 program matching --plc {wanted} holds {norm} in the written copy"
            ));
        }
        candidates = by_plc;
    }
    let program = match candidates.as_slice() {
        [] => return Err(format!("{norm} is not in the written copy")),
        [one] => one.program.clone(),
        _ => {
            let names: Vec<&str> = candidates.iter().map(|p| p.program.name.as_str()).collect();
            return Err(format!(
                "{norm} is in more than one S7 program ({}); pass --plc",
                names.join(", ")
            ));
        }
    };
    let snap_prog = program_in(snap, &program)
        .ok_or_else(|| format!("program {} is not in the written copy", program.name))?;
    let sync_plc = match plc {
        Some(wanted) => {
            if let Some((key, _)) = settings
                .programs
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(wanted.trim()))
            {
                key.clone()
            } else if let Some((key, _)) = settings
                .programs
                .iter()
                .find(|(_, p)| p.name.eq_ignore_ascii_case(&program.name))
            {
                key.clone()
            } else {
                return Err(format!("the sync folder does not name a program {wanted}"));
            }
        }
        None => settings
            .plc_of(&program)
            .map(str::to_string)
            .ok_or_else(|| format!("the sync folder does not name program {}", program.name))?,
    };
    Ok((program, sync_plc, snap_prog.folder.clone()))
}

pub(super) fn state_of(
    snap: &s7p_read::ProjectSnap,
    program: &ProgramRef,
) -> s7p_read::ProgramSnap {
    program_in(snap, program)
        .cloned()
        .unwrap_or_else(|| s7p_read::ProgramSnap {
            folder: None,
            program: program.clone(),
            blocks: Default::default(),
            sources: Default::default(),
            symbol_to_block: Default::default(),
            symbols: Err(format!("program {} is not in the project", program.name)),
        })
}

pub(super) fn read_state(
    host: &mut dyn Host,
    project: &ProjectRef,
    out: &Path,
    reread: bool,
) -> Result<(s7p_read::ProjectSnap, bool), String> {
    let dir = project.path.as_deref().ok_or("the project has no folder")?;
    let path = Path::new(dir);
    if let Ok(snap) = s7p_read::read_project(path) {
        return Ok((snap, true));
    }
    let mut com = host.step7(project);
    let snap = if reread {
        com.reread().or_else(|| com.snapshot(out).ok().flatten())
    } else {
        com.snapshot(out).ok().flatten()
    }
    .ok_or_else(|| format!("STEP 7 gives no project snapshot of {}", path.display()))?;
    Ok((snap, false))
}

pub(super) fn block_content(prog: &s7p_read::ProgramSnap, block: &str) -> Option<String> {
    let norm = norm_block(block);
    prog.blocks
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(&norm))
        .and_then(|(_, b)| b.content.clone())
}

/// The time stamp conflicts of `dir`, or why they could not be read.
pub(super) fn conflict_set(dir: &Path, program: &ProgramRef) -> Result<BTreeSet<String>, String> {
    let (stamps, _) = s7p_read::stamp_conflicts(dir, program)
        .map_err(|e| format!("time stamps of {} could not be read: {e}", dir.display()))?;
    Ok(stamps
        .conflicts
        .into_iter()
        .map(|c| format!("{}->{}:{:?}", c.user, c.used, c.kind))
        .collect())
}

pub(super) fn restore_scratch_original(
    scl: &Sclbench,
    sclb: &Path,
    scratch: &Path,
) -> Result<(), String> {
    let sclb_s = sclb.display().to_string();
    let scratch_s = scratch.display().to_string();
    let ran = scl.run(&["project", "restore", &sclb_s, &scratch_s, "--json"])?;
    if ran.code != Some(0) {
        return Err(why(&ran, "project restore"));
    }
    let marker = scratch.join(crate::step7::online::MARKER);
    let text = format!(
        "scratch copy of the .sclb original {} made by s7daemon keep-original {}\r\n",
        sclb.display(),
        chrono::Local::now().format("%Y-%m-%dT%H:%M:%S")
    );
    std::fs::write(&marker, text).map_err(|e| format!("{}: {e}", marker.display()))?;
    Ok(())
}

/// A digest of everything the confirmed plan was built from: the stored original in the
/// `.sclb` (its folder, block, content hash and hash version), the written copy and program,
/// every source cut (its raw and cut bytes), the callers and the contents they were read from,
/// and the copy's blocks and sources. The backup's unique name is not part of it, so a dry run
/// and the run it confirms give the same digest when nothing changed.
fn plan_fingerprint(
    copy: &WrittenCopy,
    original: &OriginalIdentity,
    program: &ProgramRef,
    sync_plc: &str,
    before_prog: &s7p_read::ProgramSnap,
    sources: &[SourcePlan],
    callers: &[String],
) -> String {
    let mut h = crate::util::Sha256::new();
    h.update_len_bytes(b"keep-original-fingerprint-2");
    h.update_len_bytes(original.folder.as_bytes());
    h.update_len_bytes(original.block.as_bytes());
    h.update_len_bytes(original.content_hash.as_bytes());
    h.update_u32(original.hash_version);
    h.update_len_bytes(copy.copy.to_string_lossy().as_bytes());
    h.update_len_bytes(copy.folder.as_deref().unwrap_or_default().as_bytes());
    h.update_len_bytes(before_prog.folder.clone().unwrap_or_default().as_bytes());
    h.update_len_bytes(program.name.as_bytes());
    h.update_len_bytes(program.parent.as_bytes());
    h.update_len_bytes(sync_plc.as_bytes());
    for (name, b) in &before_prog.blocks {
        h.update_len_bytes(name.as_bytes());
        h.update_len_bytes(b.symbol.as_deref().unwrap_or_default().as_bytes());
        h.update(&[b.is_scl as u8]);
        match &b.content {
            Some(content) => {
                h.update(&[1]);
                h.update_len_bytes(content.as_bytes());
            }
            None => h.update(&[0]),
        }
    }
    for (name, s) in &before_prog.sources {
        h.update_len_bytes(name.as_bytes());
        h.update_len_bytes(s.kind.extension().as_bytes());
        match &s.text {
            Some(text) => {
                h.update(&[1]);
                h.update_len_bytes(text.as_bytes());
            }
            None => h.update(&[0]),
        }
        for defined in &s.defined_blocks {
            h.update_len_bytes(defined.as_bytes());
        }
    }
    for (symbol, block) in &before_prog.symbol_to_block {
        h.update_len_bytes(symbol.as_bytes());
        h.update_len_bytes(block.as_bytes());
    }
    for src in sources {
        h.update_len_bytes(src.source.as_bytes());
        h.update_len_bytes(src.kind.extension().as_bytes());
        h.update_len_bytes(&src.raw);
        h.update_len_bytes(&src.cut);
        h.update_u32(src.units.len() as u32);
        for unit in &src.units {
            h.update_len_bytes(unit.as_bytes());
        }
        h.update_len_bytes(src.unit.as_bytes());
        h.update_u32(src.remaining_units as u32);
    }
    for caller in callers {
        h.update_len_bytes(caller.as_bytes());
    }
    h.finish_hex()
}

pub(super) fn scratch_program_in(scratch: &Path, program: &ProgramRef) -> ProgramRef {
    if let Ok(snap) = s7p_read::read_project(scratch)
        && let Some(p) = program_in(&snap, program)
    {
        return p.program.clone();
    }
    if let Ok(snap) = s7p_read::read_project(scratch)
        && snap.programs.len() == 1
    {
        return snap.programs[0].program.clone();
    }
    program.clone()
}

pub(super) fn original_from_scratch(
    host: &mut dyn Host,
    scratch: &Path,
    scratch_program: &ProgramRef,
    program: &ProgramRef,
    block: &str,
    out: &Path,
) -> Result<String, String> {
    let scratch_ref = ProjectRef {
        name: crate::util::folder_name(scratch),
        path: Some(scratch.display().to_string()),
        online: false,
    };
    let mut com = host.step7(&scratch_ref);
    if let Some(snap) = com.snapshot(out).ok().flatten().or_else(|| com.reread()) {
        let prog = program_in(&snap, scratch_program).or_else(|| program_in(&snap, program));
        if let Some(content) = prog.and_then(|p| block_content(p, block)) {
            return Ok(content);
        }
    }
    let (snap, _) = read_state(host, &scratch_ref, out, false)?;
    let prog = program_in(&snap, scratch_program)
        .or_else(|| program_in(&snap, program))
        .ok_or_else(|| format!("the .sclb original has no program {}", scratch_program.name))?;
    block_content(prog, block).ok_or_else(|| format!("the .sclb original has no readable {block}"))
}

/// Checks every refusal and builds the plan; writes nothing. `dry_run` only chooses the backup
/// path without creating it.
pub(super) fn build(
    sclb: &Path,
    block: &str,
    plc_arg: Option<&str>,
    dry_run: bool,
    expect_fingerprint: Option<&str>,
    host: &mut dyn Host,
    scl: &Sclbench,
) -> Result<Plan, String> {
    let norm = norm_block(block);
    if let Some(why) = checks::refusal(&host.look(), true) {
        return Err(why);
    }
    let copy = written_copy(scl, sclb)?;
    s7sync::refuse_keep_failed_beside(copy.copy.as_path())?;
    let copy_ref = ProjectRef::from_path(&copy.copy.display().to_string());
    let original = keep_check(scl, sclb, block, copy.folder.as_deref())?;
    let sync = copy_sync(&copy_ref, sclb, host, scl)?;
    let copy_dir = copy.copy.clone();
    let out = sync.scratch("keep-original-work");

    let mut com = host.step7(&copy_ref);
    let (before_snap, from_files) = {
        let dir = copy_ref.path.as_deref().unwrap_or_default();
        if let Ok(snap) = s7p_read::read_project(Path::new(dir)) {
            (snap, true)
        } else {
            let snap = com
                .snapshot(&out)
                .map_err(|e| format!("STEP 7 snapshot: {e}"))?
                .ok_or("STEP 7 gives no project snapshot of the written copy")?;
            (snap, false)
        }
    };
    let (program, sync_plc, _folder) = pick_program(
        &before_snap,
        block,
        copy.folder.as_deref(),
        plc_arg,
        &sync.settings(),
    )?;
    let before_prog = state_of(&before_snap, &program);
    let sources = source::source_plans(from_files, &copy_dir, &before_prog, &program, block)?;
    let callers = source::callers_of(&copy_dir, from_files, &before_prog, &program, block);

    let fingerprint = plan_fingerprint(
        &copy,
        &original,
        &program,
        &sync_plc,
        &before_prog,
        &sources,
        &callers,
    );
    if let Some(expected) = expect_fingerprint
        && expected != fingerprint
    {
        return Err("the copy changed since the check: check again".into());
    }
    let backup_name = format!("keep-original-{}-{}", norm, crate::util::unique());
    let backup = match dry_run {
        true => {
            let root = s7sync::backup_folder(&copy_ref)
                .ok_or_else(|| format!("no backup folder beside {}", copy_ref.name))?;
            PathBuf::from(root).join(&backup_name)
        }
        false => s7sync::new_backup_path(&copy_ref, &backup_name)?,
    };
    let mut source_syncs = Vec::new();
    for src in &sources {
        source_syncs.push(sync_change_for_source(&sync, &sync_plc, src, None)?);
    }
    let kept_sources: Vec<KeepSource> = sources
        .iter()
        .map(|s| KeepSource {
            source: s.source.clone(),
            kind: s.kind.extension().to_ascii_uppercase(),
            units: s.units.clone(),
            unit: s.unit.clone(),
            remaining: s.remaining_units,
        })
        .collect();
    let outcome = KeepOutcome {
        dry_run,
        ok: true,
        block: norm,
        copy: copy_dir.display().to_string(),
        folder: copy.folder.clone().unwrap_or_default(),
        plc: sync_plc.clone(),
        sources: kept_sources,
        callers,
        backup: backup.display().to_string(),
        sync: sync.root.display().to_string(),
        warnings: Vec::new(),
        refused: None,
        fingerprint,
    };
    Ok(Plan {
        copy,
        copy_ref,
        sync,
        copy_dir,
        out,
        program,
        sync_plc,
        before_prog,
        from_files,
        sources,
        source_syncs,
        backup,
        outcome,
    })
}

#[cfg(test)]
mod tests {
    use super::status_refusal;
    use crate::ops::Report;

    #[test]
    fn unreadable_time_stamps_are_an_error() {
        let dir =
            std::env::temp_dir().join(format!("s7daemon-keep-conflict-{}", crate::util::unique()));
        std::fs::create_dir_all(&dir).unwrap();
        let program = crate::desktop::selection::ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU314".into(),
        };
        assert!(super::conflict_set(&dir, &program).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn normal_status_problems_do_not_block() {
        let report = Report {
            problems: vec![
                "Sources/batch001: source newer than its blocks (not compiled): FC2".into(),
                "FC102 is defined by batch004 and fc102".into(),
            ],
            ..Report::default()
        };
        assert_eq!(status_refusal(&report), None);
        let report = Report {
            problems: vec!["project D:\\S7\\copy: cannot read".into()],
            read_problems: vec!["project D:\\S7\\copy: cannot read".into()],
            ..Report::default()
        };
        let why = status_refusal(&report).unwrap();
        assert!(why.contains("could not be read"), "{why}");
    }
}
