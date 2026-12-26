//! Small helpers shared by the source status and update modules: whether a block's text hides
//! its code (`KNOW_HOW_PROTECT`), the decoded text of one block of a scratch copy, and matching
//! a source unit's identifier to a block name.

use crate::ops::sclbench_exe::Sclbench;
use std::collections::BTreeMap;
use std::path::Path;

/// `KNOW_HOW_PROTECT` among the block's header lines (before its declarations or code).
pub(crate) fn hides_code(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .skip(1)
        .take_while(|line| {
            let w = line.split([' ', ':', '=', '\t']).next().unwrap_or_default();
            !(w.to_ascii_uppercase().starts_with("VAR")
                || matches!(
                    w.to_ascii_uppercase().as_str(),
                    "BEGIN" | "STRUCT" | "NETWORK"
                ))
        })
        .any(|line| line == "KNOW_HOW_PROTECT")
}

/// `sclbench project stl` of one block, its text.
pub(crate) fn stl_text(
    exe: &Path,
    project: &Path,
    block: &str,
    folder: Option<&str>,
) -> Option<String> {
    stl_text_named(exe, project, block, folder, None)
}

/// [`stl_text`] with `--names-from`: a block that keeps no declaration text (an upload) takes
/// the names of the project's block when the interfaces match, as `project stl` decides.
pub(crate) fn stl_text_named(
    exe: &Path,
    project: &Path,
    block: &str,
    folder: Option<&str>,
    names_from: Option<&str>,
) -> Option<String> {
    let mut args = vec![
        "project".to_string(),
        "stl".to_string(),
        project.display().to_string(),
        block.to_string(),
    ];
    if let Some(folder) = folder {
        args.extend(["--folder".to_string(), folder.to_string()]);
    }
    if let Some(spec) = names_from {
        args.extend(["--names-from".to_string(), spec.to_string()]);
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = Sclbench {
        exe: exe.to_path_buf(),
    }
    .run(&refs)
    .ok()?;
    (ran.code == Some(0)).then_some(ran.stdout)
}

/// The source's block-name identifier as text (`FC 110`).
pub(crate) fn unit_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim().to_string()
}

/// The block a unit's identifier names (`FC 110` → `FC110`, `"Motor"` → its block through the
/// symbol table).
pub(crate) fn unit_block_name(ident: &str, symbols: &BTreeMap<String, String>) -> Option<String> {
    let id = ident.trim();
    if let Some(sym) = id.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return symbols.get(&sym.to_ascii_lowercase()).cloned();
    }
    let norm: String = id.chars().filter(|c| !c.is_whitespace()).collect();
    (!norm.is_empty()).then_some(norm)
}

pub(crate) fn unit_is_block(
    ident: &str,
    block: &str,
    symbols: Option<&BTreeMap<String, String>>,
) -> bool {
    let want: String = block
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    let empty = BTreeMap::new();
    unit_block_name(ident, symbols.unwrap_or(&empty))
        .is_some_and(|name| name.eq_ignore_ascii_case(&want))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn know_how_protect_is_a_header_word() {
        assert!(hides_code(
            "FUNCTION FC 1 : VOID\nTITLE =\nKNOW_HOW_PROTECT\nBEGIN\n"
        ));
        assert!(!hides_code(
            "FUNCTION FC 1 : VOID\nVAR_TEMP\n  X : INT;\nEND_VAR\nBEGIN\nKNOW_HOW_PROTECT\nEND_FUNCTION\n"
        ));
    }

    #[test]
    fn quoted_symbol_names_match_through_the_symbol_table() {
        let mut syms = BTreeMap::new();
        syms.insert("motor".to_string(), "FC12".to_string());
        assert!(unit_is_block("\"Motor\"", "FC12", Some(&syms)));
        assert!(!unit_is_block("\"Motor\"", "FC13", Some(&syms)));
        assert!(unit_is_block("FC 110", "FC110", None));
    }
}
