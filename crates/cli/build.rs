//! Puts the git commit the binary was built from into `SCLBENCH_GIT`, for the
//! run ledger's `tool` field; empty outside a checkout.
//!
//! A commit changes the branch's ref, not `HEAD` (which names the branch), so
//! both are watched; their paths come from git, as a worktree keeps `HEAD`
//! apart from the shared refs.
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn main() {
    let hash = git(&["rev-parse", "--short=8", "HEAD"]).unwrap_or_default();
    println!("cargo:rustc-env=SCLBENCH_GIT={hash}");
    let mut watched = vec!["HEAD".to_owned(), "packed-refs".to_owned()];
    if let Some(branch) = git(&["symbolic-ref", "-q", "HEAD"]) {
        watched.push(branch);
    }
    for path in watched {
        if let Some(file) = git(&["rev-parse", "--git-path", &path]) {
            println!("cargo:rerun-if-changed={file}");
        }
    }
}
