use crate::desktop::selection::ProgramRef;
use crate::ops::write_build::online_restore;
use crate::s7p_read;
use crate::step7::Step7;
use crate::sync as s7sync;
use crate::sync::SyncDir;
use std::path::Path;

use super::outcome::SourcePlan;
use super::plan::state_of;
use super::source::source_backup_path;
use super::sync::{SyncAction, SyncChange, read_sync_file};

/// Everything a failed keep needs to put back the block, every cut source and the sync folder.
pub(super) struct Rollback<'a> {
    pub(super) com: &'a mut dyn Step7,
    pub(super) program: &'a ProgramRef,
    pub(super) block: &'a str,
    pub(super) copy_dir: &'a Path,
    pub(super) backup: &'a Path,
    pub(super) out: &'a Path,
    pub(super) sources: &'a [SourcePlan],
    pub(super) sync: &'a SyncDir,
    pub(super) sync_changes: &'a [SyncChange],
    pub(super) old_head: Option<&'a str>,
    pub(super) old_head_ref: Option<&'a str>,
    pub(super) new_head: Option<&'a str>,
    pub(super) new_head_base: Option<&'a str>,
    pub(super) old_base: Option<&'a str>,
    pub(super) new_base: Option<&'a str>,
    pub(super) before_prog: &'a s7p_read::ProgramSnap,
    pub(super) from_files: bool,
    pub(super) cut_sources: &'a [usize],
}

pub(super) fn rollback(rb: &mut Rollback<'_>) -> Result<(), String> {
    online_restore::rollback(rb.com, rb.program, rb.block, Some(rb.backup), rb.out, false)?;
    for &index in rb.cut_sources {
        let src = rb
            .sources
            .get(index)
            .ok_or_else(|| format!("source index {index} is not in the plan"))?;
        let path = source_backup_path(rb.backup, src);
        if !path.is_file() {
            return Err(format!("source backup missing: {}", path.display()));
        }
        rb.com
            .add_source(rb.program, &src.source, &path, rb.out)
            .map_err(|e| format!("restoring source {}: {e}", src.source))?;
    }
    let sync = restore_sync(rb);
    let copy = if sync.is_ok() { check_copy(rb) } else { Ok(()) };
    match (sync, copy) {
        (Err(why), _) => Err(why),
        (Ok(()), copy) => copy,
    }
}

fn restore_sync(rb: &Rollback<'_>) -> Result<(), String> {
    let mut problems = Vec::new();
    for change in rb.sync_changes {
        if let Err(why) = change.restore(rb.sync) {
            problems.push(why);
        }
    }
    let head_moved = match restore_head(rb) {
        Ok(moved) => moved,
        Err(why) => {
            problems.push(why);
            false
        }
    };
    if let Err(why) = restore_base(rb) {
        problems.push(why);
    }
    if head_moved && let Some(old_head) = rb.old_head {
        let paths = keep_paths(rb.sync_changes);
        if let Err(why) = rb.sync.git.reset_paths(old_head, &paths) {
            problems.push(format!("restoring sync index: {why}"));
        }
    }
    if problems.is_empty() {
        check_sync(rb)
    } else {
        Err(problems.join("; "))
    }
}

/// Moves the branch back only when it still names what the keep committed; whether it moved.
fn restore_head(rb: &Rollback<'_>) -> Result<bool, String> {
    let Some(new_head) = rb.new_head else {
        let now = rb.sync.git.resolve("HEAD");
        if now.as_deref() != rb.old_head {
            return Err(format!(
                "sync HEAD changed meanwhile (was {}, now {}); left as it is",
                rb.old_head.unwrap_or("(none)"),
                now.as_deref().unwrap_or("(none)")
            ));
        }
        return Ok(false);
    };
    let Some(old_ref) = rb.old_head_ref else {
        return Err("sync branch reference was not recorded; left as it is".into());
    };
    if rb.new_head_base != rb.old_head {
        return Err(format!(
            "sync branch {old_ref} changed before the keep committed; left as it is"
        ));
    }
    let current_ref = rb
        .sync
        .git
        .run(&["symbolic-ref", "-q", "HEAD"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| Some("HEAD".into()));
    if current_ref.as_deref() != Some(old_ref) {
        return Err(format!(
            "sync branch changed meanwhile (was {old_ref}, now {}); left as it is",
            current_ref.as_deref().unwrap_or("(none)")
        ));
    }
    if rb.sync.git.resolve(old_ref).as_deref() != Some(new_head) {
        return Err(format!(
            "sync branch {old_ref} changed meanwhile; left as it is"
        ));
    }
    match rb.old_head {
        Some(old) => rb
            .sync
            .git
            .run(&["update-ref", old_ref, old, new_head])
            .map(|_| true)
            .map_err(|e| format!("restoring sync branch {old_ref}: {e}")),
        None => rb
            .sync
            .git
            .run(&["update-ref", "-d", old_ref, new_head])
            .map(|_| true)
            .map_err(|e| format!("restoring sync branch {old_ref}: {e}")),
    }
}

/// Moves the base back only when it still names what the keep set; otherwise names it.
fn restore_base(rb: &Rollback<'_>) -> Result<(), String> {
    let current = rb.sync.git.resolve(s7sync::BASE_REF);
    match (rb.old_base, rb.new_base) {
        (old, Some(new)) if old != Some(new) => {
            if current.as_deref() != Some(new) {
                return Err(format!(
                    "sync base changed meanwhile (was {new}, now {}); left as it is",
                    current.as_deref().unwrap_or("(none)")
                ));
            }
            match old {
                Some(base) => rb
                    .sync
                    .git
                    .run(&["update-ref", s7sync::BASE_REF, base, new])
                    .map(drop)
                    .map_err(|e| format!("restoring sync base: {e}")),
                None => rb
                    .sync
                    .git
                    .run(&["update-ref", "-d", s7sync::BASE_REF, new])
                    .map(drop)
                    .map_err(|e| format!("restoring sync base: {e}")),
            }
        }
        (old, _) => {
            if current.as_deref() != old {
                return Err(format!(
                    "sync base changed meanwhile (was {}, now {}); left as it is",
                    old.unwrap_or("(none)"),
                    current.as_deref().unwrap_or("(none)")
                ));
            }
            Ok(())
        }
    }
}

fn keep_paths(changes: &[SyncChange]) -> Vec<String> {
    let mut paths = Vec::new();
    for change in changes {
        if let Some(old) = &change.old_path {
            paths.push(old.clone());
        }
        if let SyncAction::Write(file) = &change.action {
            paths.push(file.path.clone());
        }
    }
    paths.sort();
    paths.dedup();
    paths
}

fn check_copy(rb: &mut Rollback<'_>) -> Result<(), String> {
    let after_snap = if rb.from_files {
        s7p_read::read_project(rb.copy_dir)?
    } else {
        rb.com
            .reread()
            .or_else(|| rb.com.snapshot(rb.out).ok().flatten())
            .ok_or("STEP 7 gives no project snapshot after the rollback")?
    };
    let after_prog = state_of(&after_snap, rb.program);
    if after_prog.blocks.len() != rb.before_prog.blocks.len() {
        return Err("block count after the rollback differs from the backup".into());
    }
    for (name, old) in &rb.before_prog.blocks {
        let Some(new) = after_prog
            .blocks
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, b)| b)
        else {
            return Err(format!("{name} is missing after the rollback"));
        };
        if new.content != old.content || new.is_scl != old.is_scl || new.symbol != old.symbol {
            return Err(format!(
                "{name} does not match the backup after the rollback"
            ));
        }
    }
    check_sources(rb, &after_prog)?;
    check_sync(rb)
}

fn check_sources(rb: &Rollback<'_>, after_prog: &s7p_read::ProgramSnap) -> Result<(), String> {
    if after_prog.sources.len() != rb.before_prog.sources.len() {
        return Err("source count after the rollback differs from the backup".into());
    }
    for (name, old) in &rb.before_prog.sources {
        let Some(new) = after_prog
            .sources
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, s)| s)
        else {
            return Err(format!("source {name} is missing after the rollback"));
        };
        if new.text != old.text {
            return Err(format!(
                "source {name} does not match the backup after the rollback"
            ));
        }
    }
    Ok(())
}

fn check_sync(rb: &Rollback<'_>) -> Result<(), String> {
    for change in rb.sync_changes {
        if let Some(old_path) = &change.old_path {
            match read_sync_file(rb.sync, old_path)? {
                None => {
                    return Err(format!(
                        "sync file {old_path} is missing after the rollback"
                    ));
                }
                Some(now) if Some(&now) != change.old_bytes.as_ref() => {
                    return Err(format!("sync file {old_path} does not match the backup"));
                }
                Some(_) => {}
            }
        }
        if let SyncAction::Write(file) = &change.action
            && change.old_path.as_deref() != Some(file.path.as_str())
            && read_sync_file(rb.sync, &file.path)?.is_some()
        {
            return Err(format!(
                "sync file {} is still there after the rollback",
                file.path
            ));
        }
    }
    let now_head = rb.sync.git.resolve("HEAD");
    if now_head.as_deref() != rb.old_head {
        return Err(format!(
            "sync HEAD does not match the backup after the rollback (was {}, now {})",
            rb.old_head.unwrap_or("(none)"),
            now_head.as_deref().unwrap_or("(none)")
        ));
    }
    let now_base = rb.sync.git.resolve(s7sync::BASE_REF);
    if now_base.as_deref() != rb.old_base {
        return Err(format!(
            "sync base does not match the backup after the rollback (was {}, now {})",
            rb.old_base.unwrap_or("(none)"),
            now_base.as_deref().unwrap_or("(none)")
        ));
    }
    Ok(())
}
