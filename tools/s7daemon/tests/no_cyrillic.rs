//! The repository stays free of Cyrillic text: code, UI, logs, messages, tests, README.

use std::path::{Path, PathBuf};

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .find(|p| p.join(".git").exists())
        .expect("the crate lives inside a git checkout")
        .to_path_buf()
}

fn is_binary_fixture(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".ico", ".gif", ".xlsx"].iter().any(|e| lower.ends_with(e))
}

#[test]
fn no_tracked_text_file_has_cyrillic() {
    let root = repository_root();
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["ls-files", "-z"])
        .output()
        .expect("git ls-files runs");
    assert!(
        out.status.success(),
        "git ls-files failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut hits = Vec::new();
    for raw in out.stdout.split(|b| *b == 0).filter(|b| !b.is_empty()) {
        let rel = String::from_utf8_lossy(raw);
        if is_binary_fixture(&rel) {
            continue;
        }
        let Ok(bytes) = std::fs::read(root.join(rel.as_ref())) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        if text.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)) {
            hits.push(rel.into_owned());
        }
    }
    assert!(
        hits.is_empty(),
        "Cyrillic letters found in: {}",
        hits.join(", ")
    );
}
