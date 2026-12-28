//! Which blocks a "Take from CPU" left with positional names (`STAT0`, ...)
//! because the CPU's DB layout was not in the project. Kept in the sync
//! folder's state (`.git/s7sync/positional.tsv` beside the other scratch
//! files, no git history), so a later comparison still shows the mark and
//! the naming action can propose the older names of the backup before the
//! take for the same offsets and types. The `.sclb` stays optional: the
//! mark belongs to the folder even when no `.sclb` is linked.

use crate::desktop::online_diff::PositionalMark;
use crate::desktop::title::ProjectRef;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The marks file under `.git/s7sync/`.
pub const POSITIONAL: &str = "positional.tsv";

fn file(root: &Path) -> PathBuf {
    root.join(".git").join("s7sync").join(POSITIONAL)
}

/// Whether a backup folder (or file) a mark or option names is still on disk.
pub fn path_exists(path: &Path) -> bool {
    path.is_dir() || path.is_file()
}

/// Whether the backup spec a mark or option names (`PATH:FOLDER` accepted) is still on disk.
pub fn backup_exists(spec: &str) -> bool {
    let (path, _) = super::split_backup(spec);
    path_exists(Path::new(path))
}

/// The refusal of `M` when the backup a mark names is gone (with its path).
pub fn backup_not_found(backup: &str) -> String {
    format!(
        "the project backup before the take is not found ({backup}): no names to propose, no guess"
    )
}

/// The sync folder of `project`, if its path is known.
pub fn sync_root(project: &ProjectRef) -> Option<PathBuf> {
    crate::sync::sync_folder(project).map(PathBuf::from)
}

/// The mark of every block of the folder `root`, by upper-cased block name.
pub fn read(root: &Path) -> BTreeMap<String, PositionalMark> {
    let mut out = BTreeMap::new();
    let Ok(text) = std::fs::read_to_string(file(root)) else {
        return out;
    };
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let parts: Vec<&str> = line.splitn(6, '\t').collect();
        let Some(block) = parts.first().filter(|b| !b.trim().is_empty()) else {
            continue;
        };
        let members = parts
            .get(1)
            .and_then(|n| n.trim().parse::<usize>().ok())
            .unwrap_or(0);
        let backup = parts.get(2).map(|b| b.trim()).filter(|b| !b.is_empty());
        let comments = parts
            .get(3)
            .and_then(|n| n.trim().parse::<usize>().ok())
            .unwrap_or(0);
        let code = parts.get(4).is_some_and(|c| c.trim() == "1");
        let titles = parts
            .get(5)
            .and_then(|n| n.trim().parse::<usize>().ok())
            .unwrap_or(0);
        out.insert(
            block.trim().to_ascii_uppercase(),
            PositionalMark {
                members,
                backup: backup.map(str::to_owned),
                comments,
                titles,
                code,
            },
        );
    }
    out
}

/// The marks of the project beside the sync folder, by upper-cased block name.
pub fn read_project(project: &ProjectRef) -> BTreeMap<String, PositionalMark> {
    sync_root(project)
        .map(|root| read(&root))
        .unwrap_or_default()
}

/// The mark kept for `block`, if any.
pub fn load(root: &Path, block: &str) -> Option<PositionalMark> {
    read(root).get(&block.to_ascii_uppercase()).cloned()
}

/// Keeps `mark` for `block`, or removes it when `None`. Creates the state
/// folder when the sync folder itself does not exist yet (the mark still
/// has to survive to the next comparison).
pub fn set(root: &Path, block: &str, mark: Option<&PositionalMark>) -> Result<(), String> {
    let mut all = read(root);
    let key = block.to_ascii_uppercase();
    match mark {
        Some(m) => {
            all.insert(key, m.clone());
        }
        None => {
            all.remove(&key);
        }
    }
    let path = file(root);
    if all.is_empty() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("{}: {e}", path.display()))
            }
            _ => Ok(()),
        };
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut text = String::new();
    for (block, m) in all {
        let base = format!(
            "{block}\t{}\t{}",
            m.members,
            m.backup.as_deref().unwrap_or("")
        );
        if m.code || m.comments > 0 || m.titles > 0 {
            text.push_str(&format!(
                "{base}\t{}\t{}\t{}\n",
                m.comments,
                usize::from(m.code),
                m.titles
            ));
        } else {
            text.push_str(&format!("{base}\n"));
        }
    }
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn folder(tag: &str) -> Tmp {
        Tmp(std::env::temp_dir().join(format!(
            "s7daemon-marks-{tag}-{}-{}",
            std::process::id(),
            crate::util::unique()
        )))
    }

    #[test]
    fn marks_round_trip_and_remove() {
        let t = folder("round");
        let root = &t.0;
        let mark = PositionalMark {
            members: 39,
            backup: Some(r"C:\Temp\backup-1-DB4".into()),
            comments: 0,
            titles: 0,
            code: false,
        };
        set(root, "db4", Some(&mark)).unwrap();
        assert_eq!(load(root, "DB4"), Some(mark.clone()));
        assert_eq!(read(root)["DB4"], mark);
        set(root, "DB4", None).unwrap();
        assert!(load(root, "DB4").is_none());
        assert!(!file(root).exists());
    }

    #[test]
    fn a_code_mark_keeps_comments_and_reads_old_lines_as_db_marks() {
        let t = folder("code-round");
        let root = &t.0;
        let mark = PositionalMark {
            members: 4,
            backup: Some(r"C:\Temp\backup".into()),
            comments: 7,
            titles: 2,
            code: true,
        };
        set(root, "FB20", Some(&mark)).unwrap();
        let text = std::fs::read_to_string(file(root)).unwrap();
        assert!(
            text.contains("FB20\t4\tC:\\Temp\\backup\t7\t1\t2"),
            "{text}"
        );
        assert_eq!(load(root, "FB20"), Some(mark));
        std::fs::write(file(root), "DB4\t39\tC:\\Temp\\backup\n").unwrap();
        let legacy = load(root, "DB4").unwrap();
        assert_eq!(
            (legacy.members, legacy.comments, legacy.titles, legacy.code),
            (39, 0, 0, false)
        );
    }

    #[test]
    fn a_mark_survives_without_a_sync_settings_file() {
        let t = folder("nofolder");
        let root = &t.0;
        let mark = PositionalMark {
            members: 2,
            backup: None,
            comments: 0,
            titles: 0,
            code: false,
        };
        set(root, "DB1", Some(&mark)).unwrap();
        assert!(file(root).is_file());
        assert_eq!(load(root, "DB1"), Some(mark));
    }
}
