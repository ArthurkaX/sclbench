//! The copy before a write into a project that is not a fresh copy (SPEC gint 4.3): the project
//! folder copied into `<sync>\.git\s7sync\before\<run>\`, read with the sharing SIMATIC Manager
//! allows (as `s7p_read` reads it), and taken only when the blocks' stamps are the same before and
//! after the copy: a block compiled meanwhile would leave a copy of two moments. It is the ORIG
//! of `verify --expect-changed` after the write (DESIGN "Edits": compared with the project of
//! the write before, not with the original), and the way back by hand. The last three are kept;
//! the daemon removes older ones (its scratch inside `.git`, not a folder of the user's).

use crate::progress::{self, Phase};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Copies tried before the write is refused.
pub const TRIES: usize = 3;
/// Copies kept.
pub const KEEP: usize = 3;

pub const CHANGES: &str = "the project changes while it is copied: close the editors and wait for \
     SIMATIC Manager to finish, then write again";

/// The folder of the copies in a sync folder.
pub fn dir(sync_root: &Path) -> PathBuf {
    sync_root.join(".git").join("s7sync").join("before")
}

/// The stamps of every block and source of a project's files (`s7p_read`), one line each: the
/// text a copy compares before and after itself.
pub fn stamps_of(project: &Path) -> Result<String, String> {
    let snap = crate::s7p_read::read_project(project)?;
    let mut out = String::new();
    for p in &snap.programs {
        let program = format!("{}/{}", p.program.parent, p.program.name);
        for b in p.blocks.values() {
            out += &format!("{program}\t{}\t{}\n", b.name, b.stamp);
        }
        for src in p.sources.values() {
            out += &format!("{program}\tsource {}\t{}\n", src.name, src.stamp);
        }
    }
    Ok(out)
}

/// The files under `dir`, for the count a copy reports (a folder not read counts none: the copy
/// says why).
fn count_files(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |entries| {
        (entries.flatten())
            .map(|e| match e.path().is_dir() {
                true => count_files(&e.path()),
                false => 1,
            })
            .sum()
    })
}

/// Every file of `from` into `to` (made), read shared; `done` counts them on, the run's meter
/// says `before N/total` (a large project's copy takes a minute on a slow disk).
fn copy_tree(from: &Path, to: &Path, done: &mut usize, total: usize) -> Result<u64, String> {
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    let mut files = 0;
    let entries = std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", from.display()))?;
        let (path, target) = (entry.path(), to.join(entry.file_name()));
        if path.is_dir() {
            files += copy_tree(&path, &target, done, total)?;
        } else {
            let bytes = crate::s7p_read::read_shared(&path)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            std::fs::write(&target, bytes).map_err(|e| format!("{}: {e}", target.display()))?;
            files += 1;
            *done += 1;
            progress::step(Phase::Named("before"), Some(*done), total.max(*done));
        }
    }
    Ok(files)
}

/// The copy of `project` as `<before>/<name>`: tried [`TRIES`] times while the stamps
/// (`stamps`: the blocks' stamps of the project, as one text) change during it; the older copies
/// beyond [`KEEP`] removed. The copy's folder and its count of files.
pub fn take(
    project: &Path,
    sync_root: &Path,
    name: &str,
    stamps: &mut dyn FnMut() -> Result<String, String>,
) -> Result<(PathBuf, u64), String> {
    let root = dir(sync_root);
    let to = root.join(name);
    for _ in 0..TRIES {
        let _ = std::fs::remove_dir_all(&to);
        let first = stamps()?;
        let files = copy_tree(project, &to, &mut 0, count_files(project))?;
        if stamps()? == first {
            prune(&root, KEEP);
            return Ok((to, files));
        }
    }
    let _ = std::fs::remove_dir_all(&to);
    Err(CHANGES.into())
}

/// The newest `keep` copies left (their names sort by time: the runs' names).
fn prune(root: &Path, keep: usize) {
    prune_where(root, keep, |_| true)
}

fn prune_where(root: &Path, keep: usize, is: impl Fn(&OsStr) -> bool) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut names: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .filter(|p| p.file_name().is_some_and(&is))
        .collect();
    names.sort();
    let old = names.len().saturating_sub(keep);
    for p in &names[..old] {
        let _ = std::fs::remove_dir_all(p);
    }
}

/// Run folders of the `write\` root a write keeps, counting all the `write-*` there: the last
/// runs' reports and compile logs are read by hand after a failed write, and a run's folder
/// that a held-open STEP 7 keeps stays to be tried again, so 10 cover what a stretch without a
/// cleanup needs.
const RUNS_KEPT: usize = 10;

/// The `write-*` work folders of `root` beyond the newest [`RUNS_KEPT`] gone; the current
/// run's own stays even when it sorts oldest, `originals\` (the `.sclb`s' kept originals,
/// laid out there on purpose) and anything else named otherwise never touched, and a folder
/// whose name is no Unicode text is left as it is. Errors of a removal are ignored: a folder
/// held open by STEP 7 stays, the next run tries again.
pub fn prune_runs(root: &Path, current: &str) {
    prune_where(root, RUNS_KEPT, |name| {
        let Some(name) = name.to_str() else {
            return false;
        };
        name.starts_with("write-") && name != current
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(tmp: &Path) -> PathBuf {
        let p = tmp.join("Plant_A_R");
        std::fs::create_dir_all(p.join("ombstx/offline/00000001")).unwrap();
        std::fs::write(p.join("plant.s7p"), "s7p").unwrap();
        std::fs::write(p.join("ombstx/offline/00000001/SUBBLK.DBF"), "blocks").unwrap();
        p
    }

    #[test]
    fn a_quiet_copy_is_taken_and_three_kept() {
        let tmp = super::super::test_dir("before");
        let (p, sync) = (project(&tmp), tmp.join("Plant_A_R-s7sync"));
        for (i, name) in ["write-1", "write-2", "write-3", "write-4"]
            .into_iter()
            .enumerate()
        {
            let meter = progress::Meter::new();
            let _run = progress::attach(meter.clone());
            let (to, files) = take(&p, &sync, name, &mut || Ok("same".into())).unwrap();
            assert_eq!(files, 2, "copy {i}");
            // the copy counted on the run's meter, file by file
            assert_eq!(
                meter.stage().map(|s| s.to_string()).as_deref(),
                Some("before 2/2")
            );
            assert_eq!(
                std::fs::read_to_string(to.join("ombstx/offline/00000001/SUBBLK.DBF")).unwrap(),
                "blocks"
            );
        }
        let mut kept: Vec<String> = std::fs::read_dir(dir(&sync))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        kept.sort();
        assert_eq!(kept, ["write-2", "write-3", "write-4"]);
    }

    /// Stamps that change during the copy: tried again; the third change refuses the write and
    /// leaves no half copy.
    #[test]
    fn stamps_that_change_retry_then_refuse() {
        let tmp = super::super::test_dir("before-busy");
        let (p, sync) = (project(&tmp), tmp.join("s"));
        // calls before and after each copy: the second copy sees the same stamps
        let mut seen = ["a", "b", "b", "b"].into_iter();
        let mut stamps = || Ok(seen.next().unwrap().to_string());
        let (to, _) = take(&p, &sync, "write-1", &mut stamps).unwrap();
        assert!(to.is_dir());
        let mut n = 0;
        let mut moving = || {
            n += 1;
            Ok(n.to_string())
        };
        assert_eq!(
            take(&p, &sync, "write-2", &mut moving).unwrap_err(),
            CHANGES
        );
        assert_eq!(n, 2 * TRIES);
        assert!(!dir(&sync).join("write-2").exists());
        // the stamps not read at all: that error, no copy
        let err = take(&p, &sync, "write-3", &mut || Err("unreadable".into())).unwrap_err();
        assert_eq!(err, "unreadable");
    }

    /// The names the test's folders stand as after a prune.
    fn names(root: &Path) -> Vec<String> {
        let mut out = std::fs::read_dir(root)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        out.sort();
        out
    }

    #[test]
    fn the_runs_work_folders_do_not_pile_up() {
        let root = super::super::test_dir("prune");
        for n in 1..=13 {
            std::fs::create_dir_all(root.join(format!("write-{n:02}"))).unwrap();
        }
        std::fs::create_dir_all(root.join("originals")).unwrap();
        std::fs::create_dir_all(root.join("running.txt")).unwrap();
        // the current run is the newest: the ten before it stay
        prune_runs(&root, "write-13");
        assert_eq!(
            names(&root),
            [
                "originals",
                "running.txt",
                "write-03",
                "write-04",
                "write-05",
                "write-06",
                "write-07",
                "write-08",
                "write-09",
                "write-10",
                "write-11",
                "write-12",
                "write-13",
            ]
        );
    }

    /// A run that sorts oldest is kept all the same.
    #[test]
    fn the_current_run_is_kept_even_when_it_sorts_oldest() {
        let root = super::super::test_dir("prune-oldest");
        for n in 1..=13 {
            std::fs::create_dir_all(root.join(format!("write-{n:02}"))).unwrap();
        }
        prune_runs(&root, "write-01");
        assert_eq!(
            names(&root),
            [
                "write-01", "write-04", "write-05", "write-06", "write-07", "write-08", "write-09",
                "write-10", "write-11", "write-12", "write-13",
            ]
        );
    }

    /// Fewer than kept: nothing goes.
    #[test]
    fn fewer_than_kept_is_left_alone() {
        let root = super::super::test_dir("prune-few");
        for n in 1..=3 {
            std::fs::create_dir_all(root.join(format!("write-{n:02}"))).unwrap();
        }
        prune_runs(&root, "write-02");
        assert_eq!(names(&root), ["write-01", "write-02", "write-03"]);
    }

    /// A folder whose name is no Unicode text is left as it is: the ten newest named folders
    /// are kept, and the one with no name goes on standing.
    #[cfg(unix)]
    #[test]
    fn a_folder_of_a_name_no_text_is_left() {
        use std::os::unix::ffi::OsStrExt as _;
        let root = super::super::test_dir("prune-bytes");
        std::fs::create_dir_all(root.join(OsStr::from_bytes(b"write-\xff"))).unwrap();
        for n in 1..=12 {
            std::fs::create_dir_all(root.join(format!("write-{n:02}"))).unwrap();
        }
        prune_runs(&root, "write-12");
        let mut want = (2..=12)
            .map(|n| format!("write-{n:02}"))
            .collect::<Vec<_>>();
        want.push("write-\u{FFFD}".to_string());
        assert_eq!(names(&root), want);
    }
}
