//! 4 Switch branch: the sync folder's local branches and a checkout of one on disk, as
//! cds-text-sync's branch page does (`cts checkout --disk-only`): only the files change, STEP 7
//! stays as it is until 1 writes the difference. A checkout is refused while the disk has
//! changes no commit holds: git would carry them over or refuse half-way, and either way the
//! files on disk would no longer be one branch's.

use crate::git::Git;

/// The local branches of a sync folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branches {
    /// The branch checked out; `None` when HEAD is detached.
    pub current: Option<String>,
    /// The local branches, the most recently committed first.
    pub names: Vec<String>,
    /// Paths changed, new or deleted on disk since the last commit (`git status --porcelain`).
    pub uncommitted: Vec<String>,
}

/// The branches of the folder `git` runs in.
pub fn read(git: &Git) -> Result<Branches, String> {
    if !git.is_repo() {
        return Err("the sync folder has no git repository yet: 2 creates it".into());
    }
    let current = git
        .run(&["symbolic-ref", "--short", "-q", "HEAD"])
        .ok()
        .map(|b| b.trim().to_string())
        .filter(|b| !b.is_empty());
    let mut names: Vec<String> = git
        .run(&[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname:short)",
            "refs/heads",
        ])?
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect();
    // a branch without a commit yet (a new repository) is current but not a ref
    if let Some(c) = &current
        && !names.contains(c)
    {
        names.insert(0, c.clone());
    }
    let uncommitted = git
        .run(&["status", "--porcelain", "--untracked-files=all"])?
        .lines()
        .filter(|l| l.len() > 3)
        .map(|l| l[3..].to_string())
        .collect();
    Ok(Branches {
        current,
        names,
        uncommitted,
    })
}

/// Why a checkout cannot run with these changes on disk.
pub fn refusal(uncommitted: usize) -> String {
    format!("{uncommitted} uncommitted on disk: 5 Commit first")
}

/// Checks `name` out on disk; refused while the disk has uncommitted changes. What it did, in
/// a few words.
pub fn switch(git: &Git, name: &str) -> Result<String, String> {
    let b = read(git)?;
    if b.current.as_deref() == Some(name) {
        return Ok(format!("already on {name}"));
    }
    if !b.names.iter().any(|n| n == name) {
        return Err(format!("no local branch {name}"));
    }
    if !b.uncommitted.is_empty() {
        return Err(refusal(b.uncommitted.len()));
    }
    git.run(&["checkout", "-q", name, "--"])?;
    Ok(format!("switched to {name}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    struct Repo {
        root: PathBuf,
        git: Git,
    }

    impl Drop for Repo {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn repo(tag: &str) -> Repo {
        let root =
            std::env::temp_dir().join(format!("s7daemon-branches-{tag}-{}", crate::util::unique()));
        std::fs::create_dir_all(&root).unwrap();
        let git = Git::new("", &root);
        git.run(&["init", "-q", "-b", "master"]).unwrap();
        Repo { root, git }
    }

    fn write(root: &Path, name: &str, text: &str) {
        std::fs::write(root.join(name), text).unwrap();
    }

    fn commit(r: &Repo, message: &str) {
        r.git.commit_all(message).unwrap();
    }

    #[test]
    fn list_switch_and_refuse() {
        let r = repo("switch");
        let empty = read(&r.git).unwrap();
        assert_eq!(empty.current.as_deref(), Some("master"));
        assert_eq!(empty.names, ["master"]);
        write(&r.root, "a.awl", "one");
        commit(&r, "one");
        r.git.run(&["branch", "feature"]).unwrap();
        r.git.run(&["checkout", "-q", "feature"]).unwrap();
        write(&r.root, "a.awl", "two");
        commit(&r, "two");
        let b = read(&r.git).unwrap();
        assert_eq!(b.current.as_deref(), Some("feature"));
        assert_eq!(b.names.len(), 2);
        assert!(b.uncommitted.is_empty());

        assert_eq!(
            switch(&r.git, "master").as_deref(),
            Ok("switched to master")
        );
        assert_eq!(
            std::fs::read_to_string(r.root.join("a.awl")).unwrap(),
            "one"
        );
        assert_eq!(switch(&r.git, "master").as_deref(), Ok("already on master"));
        assert_eq!(
            switch(&r.git, "nowhere"),
            Err("no local branch nowhere".into())
        );

        // a changed file and a new one: refused, the disk as it was
        write(&r.root, "a.awl", "edited");
        write(&r.root, "b.awl", "new");
        let b = read(&r.git).unwrap();
        assert_eq!(b.uncommitted, ["a.awl", "b.awl"]);
        assert_eq!(switch(&r.git, "feature"), Err(refusal(2)));
        assert_eq!(read(&r.git).unwrap().current.as_deref(), Some("master"));
        assert_eq!(
            std::fs::read_to_string(r.root.join("a.awl")).unwrap(),
            "edited"
        );
        assert_eq!(refusal(2), "2 uncommitted on disk: 5 Commit first");
    }

    #[test]
    fn no_repository() {
        let root = std::env::temp_dir().join(format!("s7daemon-norepo-{}", crate::util::unique()));
        let git = Git::new("", &root);
        assert!(read(&git).unwrap_err().contains("2 creates it"));
        assert!(switch(&git, "master").is_err());
    }
}
