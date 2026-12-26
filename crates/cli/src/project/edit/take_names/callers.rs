//! Other sources naming a DB member that is about to be renamed, by the
//! positional path (`DB130.STAT0...`): the sync folder's current block
//! and source texts and the `.sclb`'s in-force edits of other blocks.

use sclbench_db::{Rows, Store};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Caller {
    /// The block whose text names the member, when known.
    pub block: Option<String>,
    /// The edit id in the `.sclb`, or the file path of a sync folder text.
    pub edit: Option<i64>,
    pub file: Option<String>,
    pub line: usize,
    pub path: String,
    pub text: String,
}

fn strip_indices(seg: &str) -> &str {
    match seg.split_once('[') {
        Some((name, _)) => name,
        None => seg,
    }
}

fn path_segments(path: &str) -> Vec<String> {
    path.split('.')
        .map(|s| {
            strip_indices(s.trim())
                .trim_matches('"')
                .to_ascii_uppercase()
        })
        .filter(|s| !s.is_empty())
        .collect()
}

/// The longest offered path that is a prefix of `access` (both positional,
/// indexes ignored), if any.
fn matched_path(access: &str, offered: &BTreeSet<Vec<String>>) -> Option<String> {
    let segs = path_segments(access);
    if segs.is_empty() {
        return None;
    }
    let mut best: Option<Vec<String>> = None;
    for offered_segs in offered {
        if offered_segs.len() <= segs.len()
            && segs[..offered_segs.len()] == offered_segs[..]
            && best.as_ref().is_none_or(|b| offered_segs.len() > b.len())
        {
            best = Some(offered_segs.clone());
        }
    }
    best.map(|b| b.join("."))
}

/// The offered paths as uppercased segment lists.
pub fn offered_paths(paths: &[String]) -> BTreeSet<Vec<String>> {
    paths
        .iter()
        .map(|p| path_segments(p))
        .filter(|p| !p.is_empty())
        .collect()
}

fn scan_text(
    text: &str,
    db: u16,
    offered: &BTreeSet<Vec<String>>,
    mut report: impl FnMut(usize, String, String),
) {
    let lower = text.to_ascii_lowercase();
    let needle = format!("db{db}");
    let bytes = lower.as_bytes();
    let mut at = 0usize;
    while let Some(found) = lower[at..].find(&needle) {
        let start = at + found;
        at = start + needle.len();
        let before_ok =
            start == 0 || !bytes[start - 1].is_ascii_alphanumeric() && bytes[start - 1] != b'_';
        if !before_ok {
            continue;
        }
        let mut i = start + needle.len();
        // `DB 130` is allowed too, but not `DB1301`
        while i < bytes.len() && bytes[i] == b' ' {
            i += 1;
        }
        if i < bytes.len() && bytes[i].is_ascii_digit() {
            continue;
        }
        if i >= bytes.len() || bytes[i] != b'.' {
            continue;
        }
        i += 1;
        let path_start = i;
        while i < bytes.len() {
            let b = bytes[i];
            if b.is_ascii_alphanumeric()
                || matches!(b, b'_' | b'.' | b'[' | b']' | b' ' | b',' | b'-' | b'"')
            {
                i += 1;
            } else {
                break;
            }
        }
        let raw = text[path_start..i].trim().trim_end_matches('.');
        if raw.is_empty() || raw.to_ascii_uppercase().starts_with("DB") {
            continue;
        }
        if let Some(path) = matched_path(raw, offered) {
            let line_no = text[..start].bytes().filter(|b| *b == b'\n').count() + 1;
            let line = text
                .lines()
                .nth(line_no - 1)
                .unwrap_or("")
                .trim()
                .to_owned();
            report(line_no, path, line);
        }
    }
}

fn scan_file(path: &Path, db: u16, offered: &BTreeSet<Vec<String>>, callers: &mut Vec<Caller>) {
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    let text = crate::text::read(&bytes).text;
    let block = path
        .file_stem()
        .and_then(|s| s.to_str())
        .and_then(guess_block);
    let file = path.display().to_string();
    scan_text(&text, db, offered, |line, matched, text_line| {
        callers.push(Caller {
            block: block.clone(),
            edit: None,
            file: Some(file.clone()),
            line,
            path: matched,
            text: text_line,
        });
    });
}

/// A file stem (`DB130_...`, `db130`) naming a block.
fn guess_block(stem: &str) -> Option<String> {
    let upper = stem.to_ascii_uppercase();
    let head = upper.split(['_', '-', '.']).next().unwrap_or(&upper);
    if head.starts_with("DB")
        || head.starts_with("FB")
        || head.starts_with("FC")
        || head.starts_with("OB")
    {
        Some(head.to_owned())
    } else {
        None
    }
}

/// Synchronous view files under `view/<plc>/Sources` and `view/<plc>/Blocks`.
fn sync_view_files(sync_file: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut current = sync_file.parent();
    let mut view: Option<PathBuf> = None;
    while let Some(dir) = current {
        if dir.join("view").is_dir() {
            view = Some(dir.join("view"));
            break;
        }
        if dir
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("view"))
        {
            view = Some(dir.to_path_buf());
            break;
        }
        current = dir.parent();
    }
    let Some(view) = view else {
        return out;
    };
    let Ok(plcs) = std::fs::read_dir(&view) else {
        return out;
    };
    for plc in plcs.flatten().filter(|e| e.path().is_dir()) {
        for sub in ["Sources", "Blocks"] {
            let dir = plc.path().join(sub);
            let Ok(files) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in files.flatten() {
                let path = entry.path();
                if path.is_file() {
                    let ext = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if matches!(ext.as_str(), "scl" | "awl" | "stl") {
                        out.push(path);
                    }
                }
            }
        }
    }
    out.sort();
    out
}

/// The callers in the sync folder and in other blocks' in-force edits.
pub fn scan(
    store: &Store,
    folder: &str,
    block: &str,
    db: u16,
    paths: &[String],
    sync_file: Option<&Path>,
) -> Vec<Caller> {
    let offered = offered_paths(paths);
    if offered.is_empty() {
        return Vec::new();
    }
    let mut callers = Vec::new();
    let edits = store.edits(Some(folder), Rows::InForce).unwrap_or_default();
    for edit in edits {
        if edit.block.eq_ignore_ascii_case(block) {
            continue;
        }
        let Some(text) = edit.text else {
            continue;
        };
        let block_name = edit.block.clone();
        let edit_id = Some(edit.id);
        scan_text(&text, db, &offered, |line, matched, text_line| {
            callers.push(Caller {
                block: Some(block_name.clone()),
                edit: edit_id,
                file: None,
                line,
                path: matched,
                text: text_line,
            });
        });
    }
    if let Some(sync_file) = sync_file {
        for file in sync_view_files(sync_file) {
            scan_file(&file, db, &offered, &mut callers);
        }
    }
    callers.sort_by(|a, b| {
        (a.file.as_deref(), a.edit, a.line, a.path.as_str()).cmp(&(
            b.file.as_deref(),
            b.edit,
            b.line,
            b.path.as_str(),
        ))
    });
    callers.dedup();
    callers
}
