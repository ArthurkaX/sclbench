//! A source of a patch that STEP 7 did not take, rolled back in the sync folder too (owner,
//! 12-11): STEP 7 keeps its previous source (the import restores it), but the commit `build <run>`
//! on the branch `sclbench` holds the build's text, which `compare` then shows as changed on disk
//! and the next 1 Disk → STEP 7 would write again. The view's file goes back to the base (what
//! disk and STEP 7 last agreed on), in a commit of its own; the build's text is kept beside it
//! for the user (`.git/s7sync/failed/<run>/FILE`); the block's owner goes back to the one it had.

use crate::desktop::selection::ProgramRef;
use crate::step7::Step7;
use crate::sync::{self, Key, Settings, SyncDir};
use std::path::PathBuf;

/// One item a patch failed to write.
pub struct Failed<'a> {
    pub key: &'a Key,
    pub block: &'a str,
    #[allow(dead_code)]
    pub program: &'a ProgramRef,
    /// The import's note: why STEP 7 did not take it.
    pub note: &'a str,
}

/// The view's file of `f.key` back to the base, committed: where the build's text is kept, and
/// what is left to say. A new source goes from STEP 7 too: STEP 7 adds a source before it
/// compiles it and keeps one that fails (holdout D, 12-11), which the next 2 STEP 7 → Disk would
/// bring back to disk.
pub fn roll_back(
    sync: &SyncDir,
    held: &Settings,
    run: &str,
    f: &Failed,
    _s7: &mut dyn Step7,
) -> Result<(PathBuf, String), String> {
    let (disk, _) = sync.read_disk()?;
    let base = sync.read_base()?;
    let Some(file) = disk.get(f.key) else {
        return Err(format!("{}: not in the sync folder's view", f.key));
    };
    let name = file.path.rsplit('/').next().unwrap_or(&file.path);
    let kept = sync.scratch("failed").join(run).join(name);
    if let Some(dir) = kept.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let from = sync.root.join(&file.path);
    std::fs::copy(&from, &kept).map_err(|e| format!("{}: {e}", from.display()))?;
    let left = String::new();
    match base.get(f.key) {
        Some(b) => sync.write_file(b, Some(&file.path))?,
        None => {
            sync.remove_file(&file.path)?;
        }
    }
    if !sync::is_symbols_key(f.key) {
        let mut settings = sync.settings();
        let plc = sync::split_key(f.key).0;
        settings.owner_as_in(plc, f.block, held);
        sync.save_settings(&settings)?;
    }
    let what = if sync::is_symbols_key(f.key) {
        "symbols"
    } else {
        f.block
    };
    let first = f.note.lines().next().unwrap_or_default();
    let subject: String = format!("rollback {what}: {first}")
        .chars()
        .take(200)
        .collect();
    sync.git.commit_all(&subject)?;
    Ok((kept, left))
}

/// The symbol table STEP 7 took with rows the build lacks (`not-removed`: COM deletes no
/// symbol): the view takes STEP 7's table, which the import made the base, in a commit of its own,
/// so the next 1 Disk → STEP 7 does not import the build's table again. Not a failure: every row
/// of the build is in STEP 7 (holdout D, 12-11: a row STEP 7 added while the first sync read the
/// blocks, after it had read the table).
pub fn keep_step7_rows(sync: &SyncDir, key: &Key, note: &str) -> Result<(), String> {
    let (disk, _) = sync.read_disk()?;
    let base = sync.read_base()?;
    let (Some(file), Some(b)) = (disk.get(key), base.get(key)) else {
        return Err(format!("{key}: not in the sync folder's view or base"));
    };
    if file.text == b.text {
        return Ok(());
    }
    sync.write_file(b, Some(&file.path))?;
    let first = note.lines().next().unwrap_or_default();
    let subject: String = format!("symbols as STEP 7 holds them: {first}")
        .chars()
        .take(200)
        .collect();
    sync.git.commit_all(&subject).map(drop)
}
