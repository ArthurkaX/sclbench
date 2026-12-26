//! What a VM job staged in the shared folder (`vm-in/`, `vm-out/`) and the cleanup of it after
//! the results are on the host. Used by `vm import` and `vm smoke`.

use std::path::{Path, PathBuf};

/// Exact host paths inside `shared_host` created by one run (an import or a smoke test).
///
/// Only paths explicitly recorded by the run are removed, and only if they sit strictly inside
/// `shared_root`. Sibling folders in the shared folder and the caller's own build folder (when
/// it already lives inside `shared_root`) are never recorded and never touched.
#[derive(Debug, PartialEq, Eq)]
pub struct StagedShare {
    pub shared_root: PathBuf,
    pub dirs: Vec<PathBuf>,
    pub files: Vec<PathBuf>,
}

impl StagedShare {
    pub fn new(shared_root: PathBuf) -> Self {
        Self {
            shared_root,
            dirs: Vec::new(),
            files: Vec::new(),
        }
    }

    pub fn record_dir(&mut self, path: PathBuf) {
        if self.is_owned(&path) && !self.dirs.contains(&path) {
            self.dirs.push(path);
        }
    }

    pub fn record_rel_dir(&mut self, relative: impl AsRef<Path>) {
        self.record_dir(self.shared_root.join(relative));
    }

    pub fn record_file(&mut self, path: PathBuf) {
        if self.is_owned(&path) && !self.files.contains(&path) {
            self.files.push(path);
        }
    }

    pub fn record_rel_file(&mut self, relative: impl AsRef<Path>) {
        self.record_file(self.shared_root.join(relative));
    }

    pub fn is_owned(&self, path: &Path) -> bool {
        path.starts_with(&self.shared_root)
            && path != self.shared_root
            && !path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
    }

    /// Removes the recorded files and directories; returns any `(path, error)` pairs that failed.
    pub fn remove_all(&self) -> Vec<(PathBuf, std::io::Error)> {
        let mut errors = Vec::new();
        for file in &self.files {
            if self.is_owned(file)
                && file.symlink_metadata().is_ok()
                && let Err(e) = std::fs::remove_file(file)
            {
                errors.push((file.clone(), e));
            }
        }
        for dir in &self.dirs {
            if self.is_owned(dir)
                && dir.symlink_metadata().is_ok()
                && let Err(e) = std::fs::remove_dir_all(dir)
            {
                errors.push((dir.clone(), e));
            }
        }
        errors
    }
}

pub fn cleanup_share(staged: &StagedShare) {
    for (path, err) in staged.remove_all() {
        eprintln!("WARNING: could not remove staged {}: {err}", path.display());
    }
}

/// Cleanup after the fetch: nothing is removed when the fetch failed (the files are then the only
/// copy of what the guest left) or with `keep_share`.
pub fn release<T>(staged: &StagedShare, keep_share: bool, fetched: &Result<T, String>) {
    if fetched.is_ok() && !keep_share {
        cleanup_share(staged);
    }
}

#[cfg(test)]
pub struct TempDir(pub PathBuf);

#[cfg(test)]
impl TempDir {
    pub fn new(label: &str) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "sclbench-vm-share-{label}-{}-{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

#[cfg(test)]
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staged_share_removes_only_recorded_paths_inside_shared_root() {
        let tmp = TempDir::new("cleanup");
        let shared = tmp.0.join("shared");
        let outside = tmp.0.join("outside");
        std::fs::create_dir_all(shared.join("vm-in/demobld")).unwrap();
        std::fs::create_dir_all(shared.join("vm-in/otherbld")).unwrap();
        std::fs::create_dir_all(shared.join("vm-out/demoimp")).unwrap();
        std::fs::create_dir_all(shared.join("vm-out/otherimp")).unwrap();
        std::fs::create_dir_all(shared.join("foreign")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();

        std::fs::write(shared.join("vm-in/demobld/a.scl"), "1").unwrap();
        std::fs::write(shared.join("vm-in/otherbld/keep.scl"), "2").unwrap();
        std::fs::write(shared.join("vm-in/launcher-import-demo.ps1"), "3").unwrap();
        std::fs::write(shared.join("vm-in/launcher-import-other.ps1"), "4").unwrap();
        std::fs::write(shared.join("vm-out/demoimp/proj.s7p"), "5").unwrap();
        std::fs::write(shared.join("vm-out/otherimp/proj.s7p"), "6").unwrap();
        std::fs::write(shared.join("vm-out/demo-import.json"), "{}").unwrap();
        std::fs::write(shared.join("vm-out/demo-import.txt"), "log").unwrap();
        std::fs::write(shared.join("vm-out/other-import.json"), "{}").unwrap();
        std::fs::write(shared.join("foreign/keep.txt"), "7").unwrap();
        std::fs::write(outside.join("keep.txt"), "8").unwrap();

        let shared_canon = shared.canonicalize().unwrap();
        let outside_canon = outside.canonicalize().unwrap();
        let mut staged = StagedShare::new(shared_canon.clone());
        staged.record_dir(shared_canon.join("vm-in/demobld"));
        staged.record_dir(shared_canon.join("vm-out/demoimp"));
        staged.record_file(shared_canon.join("vm-in/launcher-import-demo.ps1"));
        staged.record_file(shared_canon.join("vm-out/demo-import.json"));
        staged.record_file(shared_canon.join("vm-out/demo-import.txt"));
        // Defense in depth: shared_root itself, parent traversal, and paths outside shared_root are rejected.
        staged.record_dir(shared_canon.clone());
        staged.record_dir(shared_canon.join("vm-in/../../outside"));
        staged.record_dir(outside_canon.clone());
        staged.record_file(outside_canon.join("keep.txt"));

        assert_eq!(
            staged.dirs,
            vec![
                shared_canon.join("vm-in/demobld"),
                shared_canon.join("vm-out/demoimp"),
            ]
        );
        assert_eq!(
            staged.files,
            vec![
                shared_canon.join("vm-in/launcher-import-demo.ps1"),
                shared_canon.join("vm-out/demo-import.json"),
                shared_canon.join("vm-out/demo-import.txt"),
            ]
        );

        let errors = staged.remove_all();
        assert!(errors.is_empty(), "unexpected cleanup errors: {errors:?}");

        // Recorded run artefacts are gone.
        assert!(!shared.join("vm-in/demobld").exists());
        assert!(!shared.join("vm-out/demoimp").exists());
        assert!(!shared.join("vm-in/launcher-import-demo.ps1").exists());
        assert!(!shared.join("vm-out/demo-import.json").exists());
        assert!(!shared.join("vm-out/demo-import.txt").exists());

        // Everything else in the shared folder and outside it is untouched.
        assert!(shared.join("vm-in/otherbld/keep.scl").exists());
        assert!(shared.join("vm-in/launcher-import-other.ps1").exists());
        assert!(shared.join("vm-out/otherimp/proj.s7p").exists());
        assert!(shared.join("vm-out/other-import.json").exists());
        assert!(shared.join("foreign/keep.txt").exists());
        assert!(outside.join("keep.txt").exists());
    }
}
