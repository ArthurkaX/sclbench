//! Matching a TIA build's block texts with an export after TIA Portal
//! renamed the blocks through `tia-block-names.txt`.

use super::read_text;
use crate::exit::Failure;
use std::collections::BTreeMap;
use std::path::Path;

/// `tia-block-names.txt` of a TIA build: block (number name) -> TIA name.
pub(super) fn read_block_names(build_dir: &Path) -> Result<BTreeMap<String, String>, Failure> {
    let path = build_dir.join("tia-block-names.txt");
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    let text = read_text(&path)?;
    let mut out = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r').trim();
        if line.is_empty() {
            continue;
        }
        let Some((block, name)) = line.split_once('\t') else {
            continue;
        };
        let (block, name) = (block.trim(), name.trim());
        if block.is_empty() || name.is_empty() {
            continue;
        }
        out.insert(block.to_ascii_uppercase(), name.to_owned());
    }
    Ok(out)
}

/// TIA's file stem for a block name (`ExportPaths.SanitizeStem`).
pub(super) fn export_stem(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if (c as u32) < 0x20 || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            out.push('_');
        } else {
            out.push(c);
        }
    }
    let mut s = out.trim_end_matches(['.', ' ']).to_owned();
    if s.is_empty() {
        s = "_block".to_owned();
    }
    let head = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    if matches!(
        head.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    ) {
        s = format!("_{s}");
    }
    s
}

/// Puts the build's block names back where TIA wrote the renamed block names,
/// so a renamed block's export compares with its build text. Quotes are paired
/// within a line (a comment may hold a single one), and a quoted name after a
/// dot is a member, never a block.
pub(super) fn restore_block_names(text: &str, reverse: &BTreeMap<String, String>) -> String {
    if reverse.is_empty() || !text.contains('"') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let mut rest = line;
        while let Some(open) = rest.find('"') {
            let Some(len) = rest[open + 1..].find('"') else {
                break;
            };
            let (before, quoted) = rest.split_at(open);
            let inner = &quoted[1..=len];
            let block = reverse
                .get(&inner.to_ascii_uppercase())
                .filter(|_| !before.ends_with('.'));
            out.push_str(before);
            out.push('"');
            out.push_str(block.map_or(inner, String::as_str));
            out.push('"');
            rest = &quoted[len + 2..];
        }
        out.push_str(rest);
    }
    out
}
