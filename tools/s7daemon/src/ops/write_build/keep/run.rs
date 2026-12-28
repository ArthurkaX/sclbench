use crate::desktop::selection::ProgramRef;
use crate::ops::sclbench_exe::Sclbench;
use crate::ops::write_build::Host;
use crate::ops::write_build::online_restore;
use crate::ops::write_build::sclbench::Cli as _;
use crate::s7p_read;
use crate::step7::{Step7, Wanted};
use crate::sync as s7sync;
use crate::sync::SyncDir;
use std::path::{Path, PathBuf};

use super::outcome::{KeepOutcome, KeepRequest, SourcePlan};
use super::plan::{self, WrittenCopy, block_content, conflict_set, keep_record, state_of};
use super::rollback::{self, Rollback};
use super::source::{has_source_unit, source_backup_path, write_staged};
use super::sync::{SyncAction, SyncChange, block_sync_change};

struct ScratchGuard {
    scratch: PathBuf,
    root: PathBuf,
}

impl Drop for ScratchGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.scratch);
        let _ = std::fs::remove_dir(&self.root);
    }
}

struct Run<'a> {
    sclb: &'a Path,
    reason: &'a str,
    norm: String,
    copy: WrittenCopy,
    sync: SyncDir,
    copy_dir: PathBuf,
    out: PathBuf,
    backup: PathBuf,
    program: ProgramRef,
    sync_plc: String,
    before_prog: s7p_read::ProgramSnap,
    from_files: bool,
    sources: Vec<SourcePlan>,
    source_syncs: Vec<SyncChange>,
    outcome: KeepOutcome,
    old_head: Option<String>,
    old_head_ref: Option<String>,
    new_head: Option<String>,
    new_head_base: Option<String>,
    old_base: Option<String>,
    new_base: Option<String>,
    sync_changes: Vec<SyncChange>,
    cut_sources: Vec<usize>,
    com: Box<dyn Step7>,
    scratch: PathBuf,
    _scratch_guard: ScratchGuard,
    original: Option<String>,
}

impl<'a> Run<'a> {
    fn backup(&mut self, progress: &mut dyn FnMut(&str)) -> Result<(), String> {
        progress("backing up the written copy…");
        crate::step7::online::prepare_scratch(&self.copy_dir, &self.backup)
            .map_err(|why| format!("backup: {why}"))?;
        let backup_sync_dir = self.backup.join("s7sync-backup");
        std::fs::create_dir_all(&backup_sync_dir)
            .map_err(|e| format!("{}: {e}", backup_sync_dir.display()))?;
        let src_backup = self.backup.join("source-backup");
        std::fs::create_dir_all(&src_backup)
            .map_err(|e| format!("{}: {e}", src_backup.display()))?;
        for src in &self.sources {
            let path = source_backup_path(&self.backup, src);
            std::fs::write(&path, &src.raw).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        let base = self.sync.read_base_with_stamps()?;
        let mut keys = vec![s7sync::key(&self.sync_plc, &self.norm)];
        for src in &self.sources {
            keys.push(s7sync::source_key(&self.sync_plc, &src.source));
        }
        for key in keys {
            if let Some(file) = base.files.get(&key) {
                let source = self.sync.root.join(&file.path);
                let bytes =
                    std::fs::read(&source).map_err(|e| format!("{}: {e}", source.display()))?;
                let dest = backup_sync_dir.join(&file.path);
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("{}: {e}", parent.display()))?;
                }
                std::fs::write(&dest, bytes).map_err(|e| format!("{}: {e}", dest.display()))?;
            }
        }
        self.old_head = self.sync.git.resolve("HEAD");
        self.old_head_ref = self
            .sync
            .git
            .run(&["symbolic-ref", "-q", "HEAD"])
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| Some("HEAD".into()));
        self.old_base = self.sync.git.resolve(s7sync::BASE_REF);
        Ok(())
    }

    fn cut_sources(
        &mut self,
        progress: &mut dyn FnMut(&str),
        step: &mut dyn FnMut(&str, &str),
    ) -> Result<(), String> {
        if self.sources.is_empty() {
            step("source", "none");
            return Ok(());
        }
        for index in 0..self.sources.len() {
            let src = self.sources[index].clone();
            progress(&format!("cutting {} from {}…", self.norm, src.source));
            let staged = write_staged(&self.out, &src.source, src.kind, &src.cut, "cut")?;
            if src.remaining_units == 0 {
                self.com
                    .remove_source(&self.program, &src.source, &self.out)
                    .map_err(|e| format!("removing source {}: {e}", src.source))?;
            } else {
                self.com
                    .add_source(&self.program, &src.source, &staged, &self.out)
                    .map_err(|e| format!("cutting {} in {}: {e}", self.norm, src.source))?;
            }
            self.cut_sources.push(index);
            let cut_state = if self.from_files {
                s7p_read::read_project(&self.copy_dir).ok()
            } else {
                self.com.snapshot(&self.out).ok().flatten()
            };
            let cut_stamp = cut_state.as_ref().and_then(|snap| {
                state_of(snap, &self.program)
                    .sources
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(&src.source))
                    .map(|(_, s)| s.stamp.clone())
            });
            let mut change = self.source_syncs[index].clone();
            change.stamp = cut_stamp;
            change.backup(&self.backup)?;
            self.sync_changes.push(change.clone());
            change.apply(
                &self.sync,
                &format!("keep-original: cut {} from {}", self.norm, src.source),
            )?;
            self.new_base = self.sync.git.resolve(s7sync::BASE_REF);
        }
        step("source", "ok");
        Ok(())
    }

    fn copy_original(
        &mut self,
        host: &mut dyn Host,
        scl: &Sclbench,
        progress: &mut dyn FnMut(&str),
        step: &mut dyn FnMut(&str, &str),
    ) -> Result<(), String> {
        progress("laying out the .sclb original…");
        plan::restore_scratch_original(scl, self.sclb, &self.scratch)?;
        let scratch_program = plan::scratch_program_in(&self.scratch, &self.program);
        let scratch_folder = s7p_read::program_folder(&self.scratch, Some(&scratch_program));
        let original = plan::original_from_scratch(
            host,
            &self.scratch,
            &scratch_program,
            &self.program,
            &self.norm,
            &self.out,
        )?;
        progress("copying the original block into the copy…");
        let written = online_restore::write_block(
            &mut *self.com,
            &self.program,
            &self.norm,
            false,
            &self.scratch,
            &scratch_program,
            scratch_folder.as_deref(),
            &self.copy_dir,
            &scl.exe,
            Some(&self.backup),
            false,
            progress,
            crate::desktop::online_diff::Origin::Upload,
        )?;
        self.outcome.warnings.extend(written.warnings);
        self.original = Some(original);
        step("copy", "ok");
        Ok(())
    }

    fn check_result(
        &mut self,
        progress: &mut dyn FnMut(&str),
        step: &mut dyn FnMut(&str, &str),
    ) -> Result<(), String> {
        progress("checking the result…");
        let after_snap = if self.from_files {
            s7p_read::read_project(&self.copy_dir)?
        } else {
            self.com
                .reread()
                .or_else(|| self.com.snapshot(&self.out).ok().flatten())
                .ok_or("STEP 7 gives no project snapshot after the copy")?
        };
        let after_prog = state_of(&after_snap, &self.program);
        let got = block_content(&after_prog, &self.norm)
            .ok_or_else(|| format!("{} is missing after the copy", self.norm))?;
        let original = self.original.as_deref().unwrap_or_default();
        if got != original {
            return Err(format!(
                "{} after the copy does not equal the .sclb original",
                self.norm
            ));
        }
        self.check_other_blocks(&after_prog)?;
        if has_source_unit(&after_prog, &self.norm) {
            return Err(format!(
                "a source in the copy still defines {} after cutting its unit",
                self.norm
            ));
        }
        if self.from_files {
            let before = conflict_set(&self.backup, &self.program)?;
            let after = conflict_set(&self.copy_dir, &self.program)?;
            let added: Vec<String> = after.difference(&before).cloned().collect();
            if !added.is_empty() {
                return Err(format!(
                    "new time stamp conflict after the copy: {}",
                    added.join(", ")
                ));
            }
        }
        step("check", "ok");
        Ok(())
    }

    fn check_other_blocks(&self, after_prog: &s7p_read::ProgramSnap) -> Result<(), String> {
        for (name, old) in &self.before_prog.blocks {
            if name.eq_ignore_ascii_case(&self.norm) {
                continue;
            }
            let new = after_prog
                .blocks
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, b)| b);
            let Some(new) = new else {
                return Err(format!("{name} disappeared from the copy"));
            };
            if new.content != old.content
                || new.stamp != old.stamp
                || new.is_scl != old.is_scl
                || new.symbol != old.symbol
            {
                return Err(format!("another block changed in the copy: {name}"));
            }
        }
        for name in after_prog.blocks.keys() {
            if !name.eq_ignore_ascii_case(&self.norm)
                && !self
                    .before_prog
                    .blocks
                    .keys()
                    .any(|b| b.eq_ignore_ascii_case(name))
            {
                return Err(format!("an unexpected block appeared in the copy: {name}"));
            }
        }
        Ok(())
    }

    fn record(
        &mut self,
        scl: &mut Sclbench,
        progress: &mut dyn FnMut(&str),
        step: &mut dyn FnMut(&str, &str),
    ) -> Result<(), String> {
        let after_snap = self.read_after()?;
        let after_prog = state_of(&after_snap, &self.program);
        let generated = self.generated_text(scl);
        if let Some(change) = block_sync_change(
            &self.sync,
            &self.sync_plc,
            &self.norm,
            &after_prog,
            generated,
        )? {
            change.backup(&self.backup)?;
            self.sync_changes.push(change.clone());
            change.apply(
                &self.sync,
                &format!("keep-original: {} is the original", self.norm),
            )?;
            self.new_base = self.sync.git.resolve(s7sync::BASE_REF);
        }
        progress("recording the run…");
        let _ = scl.verify(self.sclb, &self.copy_dir, Some(self.sclb), &[])?;
        step("record", "ok");
        let message = format!("keep-original: {} as the original", self.norm);
        let before_commit = self.sync.git.resolve("HEAD");
        let paths = self.sync_commit_paths()?;
        let commit = self.sync.git.commit_paths(
            &self.sync.scratch("keep-original").join("commit"),
            &paths,
            &message,
        )?;
        if let Some(commit) = commit {
            self.new_head = Some(commit);
            self.new_head_base = before_commit;
            self.sync.git.reset_paths("HEAD", &paths)?;
        }
        step("commit", "ok");
        keep_record(
            scl,
            self.sclb,
            &self.norm,
            self.reason,
            self.copy.folder.as_deref(),
        )?;
        step("keep", "ok");
        Ok(())
    }

    /// The view-file paths this keep changed, to commit and to align the index afterwards.
    fn sync_commit_paths(&self) -> Result<Vec<String>, String> {
        let mut paths = Vec::new();
        for change in &self.sync_changes {
            match &change.action {
                SyncAction::StampOnly => {}
                SyncAction::Remove => {
                    if let Some(old) = &change.old_path {
                        paths.push(old.clone());
                    }
                }
                SyncAction::Write(file) => {
                    if let Some(old) = &change.old_path {
                        paths.push(old.clone());
                    }
                    paths.push(file.path.clone());
                }
            }
        }
        paths.sort();
        paths.dedup();
        Ok(paths)
    }

    fn read_after(&mut self) -> Result<s7p_read::ProjectSnap, String> {
        if self.from_files {
            s7p_read::read_project(&self.copy_dir)
        } else {
            self.com
                .reread()
                .or_else(|| self.com.snapshot(&self.out).ok().flatten())
                .ok_or_else(|| "STEP 7 gives no project snapshot after the copy".into())
        }
    }

    fn generated_text(&mut self, scl: &Sclbench) -> Option<String> {
        let from_com = (|| -> Option<String> {
            let dir = self.out.join("keep-generated");
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).ok()?;
            let wanted = [Wanted::block(self.program.clone(), self.norm.clone())];
            let generated = self.com.generate(Some(&wanted), &dir).ok()?;
            let row = generated
                .blocks
                .iter()
                .find(|b| b.block.eq_ignore_ascii_case(&self.norm))?;
            let path = row.result.as_ref().ok()?;
            let bytes = std::fs::read(path).ok()?;
            Some(crate::blocks::decode(&bytes))
        })();
        if from_com.is_some() {
            return from_com;
        }
        let folder = s7p_read::program_folder(&self.copy_dir, Some(&self.program));
        let mut args = vec![
            "project".to_string(),
            "stl".to_string(),
            self.copy_dir.display().to_string(),
            self.norm.clone(),
        ];
        if let Some(f) = folder {
            args.extend(["--folder".into(), f]);
        }
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let ran = scl.run(&refs).ok()?;
        (ran.code == Some(0) && !ran.stdout.trim().is_empty()).then_some(ran.stdout)
    }
}

/// Runs keep-original against `req.sclb`'s last written copy, taking the write lock.
pub fn run_keep(
    req: KeepRequest<'_>,
    host: &mut dyn Host,
    scl: &mut Sclbench,
) -> Result<KeepOutcome, String> {
    let lock = sclbench_link::lock::WriteLock::system();
    run_keep_with_lock(req, host, scl, &lock)
}

/// Runs keep-original under the given write lock.
pub fn run_keep_with_lock(
    req: KeepRequest<'_>,
    host: &mut dyn Host,
    scl: &mut Sclbench,
    lock: &sclbench_link::lock::WriteLock,
) -> Result<KeepOutcome, String> {
    let who = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
        .filter(|n| n.contains("cli"))
        .map(|_| "s7daemon-cli")
        .unwrap_or("s7daemon");
    let sclb_name = req
        .sclb
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "project".into());
    let _held = lock
        .take(&sclbench_link::lock::Writer::new(who, &sclb_name))
        .map_err(|e| e.to_string())?;
    run_keep_locked(req, host, scl)
}

/// Runs keep-original when the caller already holds the write lock.
pub(crate) fn run_keep_locked(
    req: KeepRequest<'_>,
    host: &mut dyn Host,
    scl: &mut Sclbench,
) -> Result<KeepOutcome, String> {
    let KeepRequest {
        sclb,
        block,
        reason,
        plc: plc_arg,
        dry_run,
        expect_fingerprint,
        progress,
        step,
    } = req;
    progress("checking keep-original…");
    let plan = plan::build(sclb, block, plc_arg, dry_run, expect_fingerprint, host, scl)?;
    if dry_run {
        step("check", "ok");
        return Ok(plan.outcome);
    }
    let out = plan.out;
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let scratch_root = plan.sync.scratch("keep-original");
    let _ = std::fs::remove_dir_all(&scratch_root);
    std::fs::create_dir_all(&scratch_root)
        .map_err(|e| format!("{}: {e}", scratch_root.display()))?;
    let scratch = scratch_root.join(format!("original-{}", crate::util::unique()));
    let guard = ScratchGuard {
        scratch: scratch.clone(),
        root: scratch_root.clone(),
    };
    let com = host.step7(&plan.copy_ref);
    let mut run = Run {
        sclb,
        reason,
        norm: plan.outcome.block.clone(),
        copy: plan.copy,
        sync: plan.sync,
        copy_dir: plan.copy_dir,
        out: out.clone(),
        backup: plan.backup,
        program: plan.program,
        sync_plc: plan.sync_plc,
        before_prog: plan.before_prog,
        from_files: plan.from_files,
        sources: plan.sources,
        source_syncs: plan.source_syncs,
        outcome: plan.outcome,
        old_head: None,
        old_head_ref: None,
        new_head: None,
        new_head_base: None,
        old_base: None,
        new_base: None,
        sync_changes: Vec::new(),
        cut_sources: Vec::new(),
        com,
        scratch,
        _scratch_guard: guard,
        original: None,
    };
    if let Err(why) = run.backup(progress) {
        let _ = std::fs::remove_dir_all(&out);
        return Err(why);
    }
    let marker_text = s7sync::keep_failed_text(
        &run.sync.root,
        &run.backup,
        "the run is in progress or was interrupted before it finished",
    );
    if let Err(why) = s7sync::mark_keep_failed(&run.sync.root, &marker_text) {
        let _ = std::fs::remove_dir_all(&out);
        return Err(why);
    }
    step("backup", &run.backup.display().to_string());
    let work: Result<(), String> = (|| {
        run.cut_sources(progress, step)?;
        run.copy_original(host, scl, progress, step)?;
        run.check_result(progress, step)?;
        run.record(scl, progress, step)?;
        Ok(())
    })();
    if let Err(why) = work {
        progress("putting everything back from the backup…");
        let returned = {
            let mut rb = Rollback {
                com: &mut *run.com,
                program: &run.program,
                block: &run.norm,
                copy_dir: &run.copy_dir,
                backup: &run.backup,
                out: &run.out,
                sources: &run.sources,
                sync: &run.sync,
                sync_changes: &run.sync_changes,
                old_head: run.old_head.as_deref(),
                old_head_ref: run.old_head_ref.as_deref(),
                new_head: run.new_head.as_deref(),
                new_head_base: run.new_head_base.as_deref(),
                old_base: run.old_base.as_deref(),
                new_base: run.new_base.as_deref(),
                before_prog: &run.before_prog,
                from_files: run.from_files,
                cut_sources: &run.cut_sources,
            };
            rollback::rollback(&mut rb)
        };
        let _ = std::fs::remove_dir_all(&out);
        return match returned {
            Ok(()) => {
                s7sync::clear_keep_failed(&run.sync.root)?;
                Err(format!(
                    "{why}; put back the block, source and sync files from {}",
                    run.backup.display()
                ))
            }
            Err(back) => {
                let detail = format!("{why}; PUTTING EVERYTHING BACK FAILED: {back}");
                let text = s7sync::keep_failed_text(&run.sync.root, &run.backup, &detail);
                let _ = s7sync::mark_keep_failed(&run.sync.root, &text);
                Err(format!(
                    "{detail}. The backup is {}. Later writes into this copy are refused until it is dealt with: {text}",
                    run.backup.display()
                ))
            }
        };
    }
    s7sync::clear_keep_failed(&run.sync.root)?;
    let _ = std::fs::remove_dir_all(&out);
    Ok(run.outcome)
}
