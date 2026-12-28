use crate::blocks;
use crate::s7p_read;
use crate::sync as s7sync;
use crate::sync::SyncDir;
use std::path::Path;

use super::outcome::{SourcePlan, norm_block};

/// What a sync change does to its view file and base entry.
#[derive(Debug, Clone)]
pub(super) enum SyncAction {
    /// Remove the view file and its base entry (the source lost its last unit).
    Remove,
    /// Write a new view file text.
    Write(s7sync::File),
    /// The text is unchanged; only the base stamp moves.
    StampOnly,
}

#[derive(Debug, Clone)]
pub(super) struct SyncChange {
    pub(super) key: String,
    pub(super) old_path: Option<String>,
    pub(super) old_bytes: Option<Vec<u8>>,
    pub(super) action: SyncAction,
    pub(super) stamp: Option<String>,
}

impl SyncChange {
    pub(super) fn backup(&self, backup: &Path) -> Result<(), String> {
        let Some(path) = &self.old_path else {
            return Ok(());
        };
        let bytes = self.old_bytes.as_deref().ok_or_else(|| {
            format!("sync file {path}: old content was not read before the keep changed it")
        })?;
        let dest = backup.join("s7sync-backup").join(path);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&dest, bytes).map_err(|e| format!("{}: {e}", dest.display()))
    }

    pub(super) fn apply(&self, sync: &SyncDir, message: &str) -> Result<(), String> {
        let files = match &self.action {
            SyncAction::Remove => {
                if let Some(old) = &self.old_path {
                    let p = sync.root.join(old);
                    if p.exists() {
                        std::fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                    }
                }
                vec![(self.key.clone(), None)]
            }
            SyncAction::Write(file) => {
                sync.write_file(file, self.old_path.as_deref())?;
                vec![(self.key.clone(), Some(file.clone()))]
            }
            SyncAction::StampOnly => Vec::new(),
        };
        let stamps = [(self.key.clone(), self.stamp.clone())];
        sync.update_base_with_stamps(&files, &stamps, message)
    }

    /// Puts back only the view path this change wrote, and only while that path still holds what
    /// the keep wrote (or is already back). A user's different content is left alone and named.
    pub(super) fn restore(&self, sync: &SyncDir) -> Result<(), String> {
        let old = match (&self.old_path, &self.old_bytes) {
            (Some(path), Some(bytes)) => Some((path.as_str(), bytes.as_slice())),
            (Some(path), None) => {
                return Err(format!(
                    "sync file {path}: old content was not read before the keep changed it; left as it is"
                ));
            }
            (None, _) => None,
        };
        match &self.action {
            SyncAction::StampOnly => Ok(()),
            SyncAction::Remove => {
                let Some((old_path, old_bytes)) = old else {
                    return Err(format!(
                        "{}: no old sync path to put back; left as it is",
                        self.key
                    ));
                };
                restore_old_file(sync, old_path, old_bytes)
            }
            SyncAction::Write(file) => {
                let written = s7sync::view_bytes(file)?;
                match old {
                    Some((old_path, old_bytes)) if old_path == file.path => {
                        match read_sync_file(sync, old_path)? {
                            None => Err(format!(
                                "sync file {old_path} is missing now; left as it is"
                            )),
                            Some(now) if now == old_bytes => Ok(()),
                            Some(now) if now == written => {
                                write_sync_file(sync, old_path, old_bytes)
                            }
                            Some(_) => Err(format!(
                                "sync file {old_path} changed after the keep wrote it; left as it is"
                            )),
                        }
                    }
                    Some((old_path, old_bytes)) => {
                        let mut problems = Vec::new();
                        if let Err(e) = remove_written_file(sync, &file.path, &written) {
                            problems.push(e);
                        }
                        if let Err(e) = restore_old_file(sync, old_path, old_bytes) {
                            problems.push(e);
                        }
                        if problems.is_empty() {
                            Ok(())
                        } else {
                            Err(problems.join("; "))
                        }
                    }
                    None => remove_written_file(sync, &file.path, &written),
                }
            }
        }
    }
}

pub(super) fn read_sync_file(sync: &SyncDir, path: &str) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(sync.root.join(path)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!(
            "sync file {path} cannot be read: {e}; left as it is"
        )),
    }
}

fn write_sync_file(sync: &SyncDir, path: &str, bytes: &[u8]) -> Result<(), String> {
    let dest = sync.root.join(path);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&dest, bytes).map_err(|e| format!("{}: {e}", dest.display()))
}

fn remove_sync_file(sync: &SyncDir, path: &str) -> Result<(), String> {
    let dest = sync.root.join(path);
    match std::fs::remove_file(&dest) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}: {e}", dest.display())),
    }
}

fn restore_old_file(sync: &SyncDir, old_path: &str, old_bytes: &[u8]) -> Result<(), String> {
    match read_sync_file(sync, old_path)? {
        None => write_sync_file(sync, old_path, old_bytes),
        Some(now) if now == old_bytes => Ok(()),
        Some(_) => Err(format!(
            "sync file {old_path} changed after the keep wrote it; left as it is"
        )),
    }
}

fn remove_written_file(sync: &SyncDir, path: &str, written: &[u8]) -> Result<(), String> {
    match read_sync_file(sync, path)? {
        None => Ok(()),
        Some(now) if now == written => remove_sync_file(sync, path),
        Some(_) => Err(format!(
            "sync file {path} changed after the keep wrote it; left as it is"
        )),
    }
}

pub(super) fn sync_change_for_source(
    sync: &SyncDir,
    plc: &str,
    source: &SourcePlan,
    stamp: Option<String>,
) -> Result<SyncChange, String> {
    let base = sync.read_base_with_stamps()?;
    let want = source.source.as_str();
    let want_stem = Path::new(want)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(want);
    let found = base.files.iter().find(|(k, f)| {
        let (p, _) = s7sync::split_key(k);
        p.eq_ignore_ascii_case(plc)
            && s7sync::is_source_key(k)
            && (s7sync::source_name_of_key(k)
                .is_some_and(|n| n.eq_ignore_ascii_case(want) || n.eq_ignore_ascii_case(want_stem))
                || f.path.rsplit('/').next().is_some_and(|name| {
                    name.eq_ignore_ascii_case(&format!(
                        "{}.{}",
                        crate::sources::source_file_name(want_stem)
                            .unwrap_or_else(|| want_stem.into()),
                        source.kind.extension()
                    ))
                }))
    });
    let Some((key, old)) = found else {
        return Err(format!(
            "the sync folder has no source file for {}",
            source.source
        ));
    };
    let old_file = sync.root.join(&old.path);
    let old_bytes =
        Some(std::fs::read(&old_file).map_err(|e| format!("{}: {e}", old_file.display()))?);
    let old_stamp = base.stamps.get(key).cloned();
    let text = blocks::normalize(&blocks::decode(&source.cut));
    let remaining = source.remaining_units > 0;
    let action = if remaining {
        SyncAction::Write(s7sync::File {
            path: old.path.clone(),
            text,
        })
    } else {
        SyncAction::Remove
    };
    Ok(SyncChange {
        key: key.clone(),
        old_path: Some(old.path.clone()),
        old_bytes,
        action,
        stamp: if remaining { stamp.or(old_stamp) } else { None },
    })
}

pub(super) fn block_sync_change(
    sync: &SyncDir,
    plc: &str,
    block: &str,
    after_prog: &s7p_read::ProgramSnap,
    generated: Option<String>,
) -> Result<Option<SyncChange>, String> {
    let base = sync.read_base_with_stamps()?;
    let norm = norm_block(block);
    let key = s7sync::key(plc, &norm);
    let Some(text) = generated else {
        return Ok(None);
    };
    let new_text = blocks::normalize(&text);
    let symbol = after_prog
        .blocks
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(&norm))
        .and_then(|(_, b)| b.symbol.clone());
    let (old_path, old_bytes, old_text) = match base.files.get(&key) {
        Some(old) => {
            let old_file = sync.root.join(&old.path);
            (
                Some(old.path.clone()),
                Some(std::fs::read(&old_file).map_err(|e| format!("{}: {e}", old_file.display()))?),
                Some(old.text.clone()),
            )
        }
        None => (None, None, None),
    };
    let path = old_path
        .clone()
        .unwrap_or_else(|| s7sync::view_path(plc, &blocks::stem(&norm, symbol.as_deref())));
    let stamp = after_prog
        .blocks
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(&norm))
        .map(|(_, b)| b.stamp.clone());
    let old_stamp = base.stamps.get(&key).cloned();
    if old_text.as_deref() == Some(new_text.as_str()) && stamp == old_stamp {
        return Ok(None);
    }
    let action = if old_text.as_deref() == Some(new_text.as_str()) {
        SyncAction::StampOnly
    } else {
        SyncAction::Write(s7sync::File {
            path,
            text: new_text,
        })
    };
    Ok(Some(SyncChange {
        key,
        old_path,
        old_bytes,
        action,
        stamp,
    }))
}

#[cfg(test)]
mod tests {
    use super::super::sync::SyncAction;
    use super::super::sync::{SyncChange, block_sync_change};
    use crate::blocks;
    use crate::s7p_read::{BlockSnap, ProgramSnap};
    use crate::sync::{self, SyncDir};
    use std::collections::BTreeMap;

    fn program_with(stamp: &str) -> ProgramSnap {
        let mut blocks = BTreeMap::new();
        blocks.insert(
            "FC1".to_string(),
            BlockSnap {
                name: "FC1".into(),
                symbol: None,
                is_scl: false,
                stamp: stamp.into(),
                compile_sig: String::new(),
                source_flags: Vec::new(),
                timestamp_ms: None,
                content: Some("FUNCTION FC 1 : VOID".into()),
            },
        );
        ProgramSnap {
            folder: None,
            program: crate::desktop::selection::ProgramRef {
                name: "S7 Program".into(),
                parent: "CPU314".into(),
            },
            blocks,
            sources: BTreeMap::new(),
            symbol_to_block: BTreeMap::new(),
            symbols: Err("unused".into()),
        }
    }

    #[test]
    fn the_same_text_and_another_stamp_only_moves_the_stamp() {
        let root =
            std::env::temp_dir().join(format!("s7daemon-keep-stamp-{}", crate::util::unique()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let sync = SyncDir::new(&root, "git");
        sync.git.run(&["init", "-q"]).unwrap();
        let file = sync::File {
            path: "view/S7_Program/Blocks/fc1.awl".into(),
            text: blocks::normalize("FUNCTION FC 1 : VOID"),
        };
        sync.write_file(&file, None).unwrap();
        sync.update_base_with_stamps(
            &[("S7_Program/FC1".into(), Some(file.clone()))],
            &[("S7_Program/FC1".into(), Some("old".into()))],
            "test base",
        )
        .unwrap();
        let change = block_sync_change(
            &sync,
            "S7_Program",
            "FC1",
            &program_with("new"),
            Some("FUNCTION FC 1 : VOID\n".into()),
        )
        .unwrap()
        .unwrap();
        assert!(matches!(change.action, SyncAction::StampOnly));
        change.apply(&sync, "stamp only").unwrap();
        assert!(sync.root.join(&file.path).is_file(), "the view file stays");
        let base = sync.read_base_with_stamps().unwrap();
        assert!(base.files.contains_key("S7_Program/FC1"));
        assert_eq!(
            base.stamps.get("S7_Program/FC1").map(String::as_str),
            Some("new")
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_unreadable_view_file_is_an_error_and_left_as_it_is() {
        let root =
            std::env::temp_dir().join(format!("s7daemon-keep-read-{}", crate::util::unique()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let sync = SyncDir::new(&root, "git");
        sync.git.run(&["init", "-q"]).unwrap();
        let path = "view/S7_Program/Blocks/fc1.awl";
        let file = sync::File {
            path: path.into(),
            text: blocks::normalize("FUNCTION FC 1 : VOID"),
        };
        sync.write_file(&file, None).unwrap();
        sync.update_base_with_stamps(
            &[("S7_Program/FC1".into(), Some(file.clone()))],
            &[("S7_Program/FC1".into(), Some("old".into()))],
            "test base",
        )
        .unwrap();
        std::fs::remove_file(sync.root.join(path)).unwrap();
        let err = block_sync_change(
            &sync,
            "S7_Program",
            "FC1",
            &program_with("new"),
            Some("FUNCTION FC 1 : VOID\n".into()),
        )
        .unwrap_err();
        assert!(err.contains(path), "{err}");

        std::fs::create_dir_all(sync.root.join(path)).unwrap();
        let change = SyncChange {
            key: "S7_Program/FC1".into(),
            old_path: Some(path.into()),
            old_bytes: Some(b"old".to_vec()),
            action: SyncAction::Write(sync::File {
                path: path.into(),
                text: "new".into(),
            }),
            stamp: None,
        };
        let err = change.restore(&sync).unwrap_err();
        assert!(err.contains("cannot be read"), "{err}");
        assert!(err.contains("left as it is"), "{err}");
        assert!(sync.root.join(path).is_dir(), "the path was left as it is");
        let _ = std::fs::remove_dir_all(&root);
    }
}
