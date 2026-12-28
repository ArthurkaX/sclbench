//! The state of each sync folder as the quick window shows it (branch, synced, `changed: disk N`),
//! kept between shows. Reading it runs git several times (the branch, the base, the base's files)
//! and reads every file of the view: 230–330 ms for one project on the VM, most of a show. A show
//! takes instead a mark of what that state depends on (`mark`: a few file reads and one walk of
//! the view's names, sizes and times, no git): an unchanged mark gives the kept state as current,
//! a changed one the kept state marked stale while it is read again in the background, and the
//! window is filled again in place when it is read.

use crate::desktop::menu::{Freshness, ProjectInfo};
use crate::desktop::selection::Context;
use crate::desktop::title::ProjectRef;
use crate::sync::{BASE_REF, SyncDir, VIEW, linked_sclb, linked_upload, sync_folder};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Whether the quick window shows, and whether a model change made while it was hidden or
/// between building the model and showing it still has to reach the window: `set_visible(true)`
/// says to ask for the model again then.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Showing {
    visible: bool,
    pending: bool,
}

impl Showing {
    pub const fn new() -> Self {
        Showing {
            visible: false,
            pending: false,
        }
    }

    /// The window shows (`true`) or hid; `true` when a model change waited for it to show.
    pub fn set_visible(&mut self, visible: bool) -> bool {
        self.visible = visible;
        visible && std::mem::take(&mut self.pending)
    }

    /// A model change: refresh now (`true`) or once the window shows (`false`).
    pub fn changed(&mut self) -> bool {
        if self.visible {
            true
        } else {
            self.pending = true;
            false
        }
    }

    /// A model went to the window: it holds what was stored before.
    pub fn sent(&mut self) {
        self.pending = false;
    }

    pub fn visible(&self) -> bool {
        self.visible
    }
}

/// What the window shows of a sync folder.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SyncState {
    /// In a few words, for the Win32 menu (`main, 2 changed on disk`).
    pub status: String,
    pub branch: String,
    /// Items changed on disk since the last sync.
    pub changed: usize,
    /// There is a base: the folder was synced once.
    pub synced: bool,
    /// The `.sclb` it is linked to, as the header shows it.
    pub sclbench: Option<super::sclb::Linked>,
}

/// The state read now: git and the view's files.
pub fn read(dir: &Path, git: &str) -> SyncState {
    let s = SyncDir::new(dir, git);
    if !s.git.is_repo() {
        return SyncState {
            status: "new: 2 creates it".into(),
            ..SyncState::default()
        };
    }
    let branch = s.git.branch();
    let synced = s.has_base();
    let changes = s.read_disk().and_then(|(disk, _)| {
        let base = s.read_base()?;
        let changes = super::disk_changes(&disk, &base);
        let kept: Vec<&crate::sync::Key> = (changes.iter())
            .filter(|(_, outcome)| *outcome != "deleted")
            .map(|(k, _)| *k)
            .collect();
        Ok((changes.len(), super::sclb::linked(dir, &disk, &base, &kept)))
    });
    match changes {
        Ok((changed, sclbench)) => {
            let what = if !synced {
                "not synced yet: 2".to_string()
            } else if changed == 0 {
                "disk as at the last sync".into()
            } else {
                format!("{changed} changed on disk")
            };
            SyncState {
                status: format!("{branch}, {what}"),
                branch,
                changed,
                synced,
                sclbench,
            }
        }
        Err(e) => SyncState {
            status: format!("unreadable: {e}"),
            ..SyncState::default()
        },
    }
}

/// The build last written into the project of the sync folder `dir` (`build =` of its
/// `s7sync.ini`): the BASE of the next `sclbench build --patch`.
pub fn linked_build(dir: &str) -> Option<String> {
    crate::sync::linked_build(Path::new(dir))
}

/// A project's state read now, with no kept state: for the window after 4 Switch branch changed
/// the disk, which it shows at once (the tray's shows go through `Cache`).
pub fn project_info(p: &ProjectRef, git: &str, context: Option<Context>) -> ProjectInfo {
    let sync = sync_folder(p);
    let state = sync
        .as_deref()
        .map(|dir| read(Path::new(dir), git))
        .unwrap_or_default();
    let sclb = sync.as_deref().and_then(|dir| linked_sclb(Path::new(dir)));
    // read only for a linked folder: the state goes out on every change of the Manager
    let build = (sclb.as_ref().and(sync.as_deref())).and_then(linked_build);
    let upload = sync
        .as_deref()
        .and_then(|dir| linked_upload(Path::new(dir)));
    ProjectInfo {
        project: p.clone(),
        sync,
        status: state.status,
        branch: state.branch,
        changed: state.changed,
        synced: state.synced,
        context,
        freshness: Freshness::Current,
        sclb,
        sclbench: state.sclbench,
        build,
        upload,
    }
}

/// A mark of everything `read` depends on: whether the folder is a repository, the branch
/// (`.git/HEAD`), the base ref (loose or packed) and each file under `view/` by its path, size
/// and modification time; for a folder linked to a `.sclb`, `s7sync.ini`, the edits kept and
/// queued and its build's record. Equal marks: `read` would give the same state. The rest of the
/// scratch under `.git/s7sync` (reports, compare views) is left out: it does not change the
/// state.
pub fn mark(dir: &Path) -> u64 {
    let mut h = DefaultHasher::new();
    let git = dir.join(".git");
    git.exists().hash(&mut h);
    for f in [
        git.join("HEAD"),
        git.join(BASE_REF.replace('/', std::path::MAIN_SEPARATOR_STR)),
    ] {
        std::fs::read(&f).ok().hash(&mut h);
    }
    // a packed base ref: `git pack-refs` moves it there
    stamp(&git.join("packed-refs")).hash(&mut h);
    // the link to a `.sclb`: its settings, the edits kept and queued, the time of its build
    let s7sync = git.join("s7sync");
    let settings = dir.join(crate::sync::SETTINGS);
    for f in [
        settings.clone(),
        s7sync.join(super::sclb::PENDING),
        s7sync.join(super::sclb::KEPT),
    ] {
        stamp(&f).hash(&mut h);
    }
    if let Some(build) = std::fs::read_to_string(&settings)
        .ok()
        .and_then(|t| crate::sync::Settings::parse(&t).build)
    {
        stamp(&Path::new(&build).join(".sclbench").join("build.toml")).hash(&mut h);
    }
    let mut files = Vec::new();
    walk(&dir.join(VIEW), &mut files);
    files.sort();
    files.hash(&mut h);
    h.finish()
}

/// Size and modification time (ns since the epoch) of a file, when it is there.
fn stamp(path: &Path) -> Option<(u64, u128)> {
    let m = std::fs::metadata(path).ok()?;
    let t = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((m.len(), t.as_nanos()))
}

/// Path, size and time of every file under `dir`; directories by their paths (an empty one too).
fn walk(dir: &Path, out: &mut Vec<(PathBuf, Option<(u64, u128)>)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let path = e.path();
        // the entry's own metadata: on Windows it comes with the listing, no file is opened
        let Ok(m) = e.metadata() else { continue };
        if m.is_dir() {
            out.push((path.clone(), None));
            walk(&path, out);
        } else {
            let t = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            out.push((path, Some((m.len(), t))));
        }
    }
}

struct Entry {
    mark: u64,
    state: SyncState,
}

/// The states read, by sync folder, with the mark taken before each read.
#[derive(Default)]
pub struct Cache {
    read: HashMap<PathBuf, Entry>,
    /// Folders being read in the background now.
    reading: Vec<PathBuf>,
}

impl Cache {
    /// The state to show for `dir` whose mark is `mark` now, and how current it is; a state not
    /// current is to be read (`begin`).
    pub fn lookup(&self, dir: &Path, mark: u64) -> (SyncState, Freshness) {
        match self.read.get(dir) {
            Some(e) if e.mark == mark => (e.state.clone(), Freshness::Current),
            Some(e) => (e.state.clone(), Freshness::Stale),
            None => (
                SyncState {
                    status: "checking…".into(),
                    ..SyncState::default()
                },
                Freshness::Unread,
            ),
        }
    }

    /// A read of `dir` starts: `false` when one is already going.
    pub fn begin(&mut self, dir: &Path) -> bool {
        if self.reading.iter().any(|d| d == dir) {
            return false;
        }
        self.reading.push(dir.to_path_buf());
        true
    }

    /// A read ended: `state`, read after its mark was `mark`.
    pub fn store(&mut self, dir: &Path, mark: u64, state: SyncState) {
        self.reading.retain(|d| d != dir);
        self.read.insert(dir.to_path_buf(), Entry { mark, state });
    }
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
        let root = std::env::temp_dir().join(format!(
            "s7daemon-state-{tag}-{}-{}",
            std::process::id(),
            crate::util::unique()
        ));
        for d in [
            ".git/refs/s7sync",
            ".git/s7sync/reports",
            "view/S7_Program/Blocks",
        ] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(root.join(".git/refs/s7sync/base"), "1111\n").unwrap();
        std::fs::write(root.join("view/S7_Program/Blocks/fc1.awl"), "A\r\n").unwrap();
        Tmp(root)
    }

    /// Each change of what the state depends on changes the mark; the daemon's scratch does not.
    #[test]
    fn the_mark_follows_what_the_state_reads() {
        let t = folder("mark");
        let dir = &t.0;
        let fc1 = dir.join("view/S7_Program/Blocks/fc1.awl");
        type Change = Box<dyn Fn(&Path)>;
        let table: Vec<(&str, Change, bool)> = vec![
            (
                "a report written",
                Box::new(|d| std::fs::write(d.join(".git/s7sync/reports/x.txt"), "r").unwrap()),
                false,
            ),
            (
                "a file at the folder's top",
                Box::new(|d| std::fs::write(d.join("notes.txt"), "n").unwrap()),
                false,
            ),
            (
                "a block edited, other size",
                Box::new(|d| {
                    std::fs::write(d.join("view/S7_Program/Blocks/fc1.awl"), "AB\r\n").unwrap()
                }),
                true,
            ),
            (
                "a block saved again, same size, later time",
                Box::new(move |_| {
                    let f = std::fs::File::options().write(true).open(&fc1).unwrap();
                    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
                    f.set_modified(later).unwrap();
                }),
                true,
            ),
            (
                "a block added",
                Box::new(|d| {
                    std::fs::write(d.join("view/S7_Program/Blocks/fc2.awl"), "B\r\n").unwrap()
                }),
                true,
            ),
            (
                "a block deleted",
                Box::new(|d| {
                    std::fs::remove_file(d.join("view/S7_Program/Blocks/fc2.awl")).unwrap()
                }),
                true,
            ),
            (
                "an empty folder in the view",
                Box::new(|d| std::fs::create_dir_all(d.join("view/S7_Program/Sources")).unwrap()),
                true,
            ),
            (
                "another branch",
                Box::new(|d| std::fs::write(d.join(".git/HEAD"), "ref: refs/heads/b\n").unwrap()),
                true,
            ),
            (
                "the base moved",
                Box::new(|d| std::fs::write(d.join(".git/refs/s7sync/base"), "2222\n").unwrap()),
                true,
            ),
            (
                "the refs packed",
                Box::new(|d| {
                    std::fs::remove_file(d.join(".git/refs/s7sync/base")).unwrap();
                    std::fs::write(d.join(".git/packed-refs"), "2222 refs/s7sync/base\n").unwrap()
                }),
                true,
            ),
            (
                "no repository",
                Box::new(|d| std::fs::rename(d.join(".git"), d.join("git-gone")).unwrap()),
                true,
            ),
        ];
        for (what, change, changes) in table {
            let before = mark(dir);
            assert_eq!(mark(dir), before, "{what}: the mark is stable");
            change(dir);
            assert_eq!(mark(dir) != before, changes, "{what}");
        }
    }

    #[test]
    fn a_change_while_hidden_reaches_the_shown_window() {
        let mut s = Showing::new();
        assert!(!s.visible());
        // a state read before the window is shown: kept, refreshed when it shows
        assert!(!s.changed());
        assert!(s.set_visible(true));
        // while it shows, a change refreshes at once
        assert!(s.changed());
        assert!(!s.set_visible(false));
        assert!(!s.changed());
        // the model built for the next show already holds it: no second refresh
        s.sent();
        assert!(!s.set_visible(true));
        assert!(s.changed());
        assert!(!s.set_visible(true));
        assert!(!s.set_visible(false));
    }

    #[test]
    fn the_cache_gives_current_stale_unread() {
        let mut c = Cache::default();
        let dir = Path::new("plant-s7sync");
        let (s, f) = c.lookup(dir, 1);
        assert_eq!((s.status.as_str(), f), ("checking…", Freshness::Unread));
        assert!(c.begin(dir));
        assert!(!c.begin(dir), "one read of a folder at a time");
        let read = SyncState {
            status: "main, 2 changed on disk".into(),
            branch: "main".into(),
            changed: 2,
            synced: true,
            sclbench: None,
        };
        c.store(dir, 1, read.clone());
        assert_eq!(c.lookup(dir, 1), (read.clone(), Freshness::Current));
        // the folder changed since: the state read last, marked, and a read may start again
        assert_eq!(c.lookup(dir, 2), (read, Freshness::Stale));
        assert!(c.begin(dir));
        assert_eq!(c.lookup(Path::new("other-s7sync"), 1).1, Freshness::Unread);
    }

    /// `read` on a real repository: what the window showed before the cache, from git.
    #[test]
    fn read_a_folder() {
        let root = std::env::temp_dir().join(format!(
            "s7daemon-state-read-{}-{}",
            std::process::id(),
            crate::util::unique()
        ));
        let t = Tmp(root.clone());
        assert_eq!(read(&t.0, "git").status, "new: 2 creates it");
        let sync = SyncDir::new(&root, "git");
        sync.prepare(&root.join("plant").display().to_string())
            .unwrap();
        let s = read(&root, "git");
        assert!(!s.synced);
        assert_eq!(s.changed, 0);
        assert!(s.status.ends_with("not synced yet: 2"), "{}", s.status);
        assert_eq!(s.branch, sync.git.branch());
    }
}
