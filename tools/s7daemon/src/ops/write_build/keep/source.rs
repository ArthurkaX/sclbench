use crate::blocks;
use crate::desktop::selection::ProgramRef;
use crate::ops::export::fragment;
use crate::s7p_read;
use crate::sources::SourceKind;
use sclbench_awl::Unit;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::outcome::{SourcePlan, norm_block};

struct FoundUnit {
    source: String,
    kind: SourceKind,
    raw: Vec<u8>,
    unit: Unit,
    index: usize,
    count: usize,
}

pub(super) fn source_backup_path(backup: &Path, source: &SourcePlan) -> PathBuf {
    let dir = backup.join("source-backup");
    let name = crate::sources::source_file_name(&source.source).unwrap_or_else(|| "source".into());
    dir.join(format!("{name}.{}", source.kind.extension()))
}

pub(super) fn write_staged(
    out: &Path,
    source: &str,
    kind: SourceKind,
    bytes: &[u8],
    suffix: &str,
) -> Result<PathBuf, String> {
    let dir = out.join("keep-source").join(suffix);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let name = crate::sources::source_file_name(source).unwrap_or_else(|| "source".into());
    let path = dir.join(format!("{name}.{}", kind.extension()));
    std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

fn unit_matches(unit: &Unit, block: &str, symbols: &BTreeMap<String, String>) -> bool {
    let ident = String::from_utf8_lossy(&unit.identifier).trim().to_string();
    let empty = BTreeMap::new();
    let symbols = if symbols.is_empty() { &empty } else { symbols };
    sclbench_awl::unit_block_name(&ident, symbols)
        .is_some_and(|name| name.eq_ignore_ascii_case(&norm_block(block)))
}

fn scan_source_units(
    from_files: bool,
    dir: &Path,
    snap_prog: &s7p_read::ProgramSnap,
    program: &ProgramRef,
    block: &str,
) -> Result<Vec<FoundUnit>, String> {
    let mut found = Vec::new();
    if from_files {
        let project =
            sclbench_s7p::Project::open(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let programs = project.programs();
        let Some(prog) = s7p_read::find_program(&programs, program) else {
            return Ok(found);
        };
        for src in project.sources(prog).map_err(|e| e.to_string())? {
            let kind = match src.extension().as_str() {
                "AWL" => SourceKind::Awl,
                "SCL" => SourceKind::Scl,
                _ => continue,
            };
            let raw = project.source_text(&src).map_err(|e| e.to_string())?;
            let split = sclbench_awl::split_source(&raw);
            let count = split.units.len();
            for (index, unit) in split.units.into_iter().enumerate() {
                if unit_matches(&unit, block, &snap_prog.symbol_to_block) {
                    found.push(FoundUnit {
                        source: s7p_read::decode_field(&src.name),
                        kind,
                        raw: raw.clone(),
                        unit,
                        index: index + 1,
                        count,
                    });
                }
            }
        }
        return Ok(found);
    }
    for src in snap_prog.sources.values() {
        let Some(text) = &src.text else {
            if src
                .defined_blocks
                .iter()
                .any(|b| b.eq_ignore_ascii_case(&norm_block(block)))
            {
                return Err(format!(
                    "source {} defines {block} but its text cannot be read safely",
                    src.name
                ));
            }
            continue;
        };
        let raw = blocks::encode_cp1252(text)
            .map_err(|c| format!("source {} has character {c:?} that cannot be cut", src.name))?;
        let split = sclbench_awl::split_source(&raw);
        let count = split.units.len();
        for (index, unit) in split.units.into_iter().enumerate() {
            if unit_matches(&unit, block, &snap_prog.symbol_to_block) {
                found.push(FoundUnit {
                    source: src.name.clone(),
                    kind: src.kind,
                    raw: raw.clone(),
                    unit,
                    index: index + 1,
                    count,
                });
            }
        }
    }
    Ok(found)
}

/// Plans the cut of every unit defining `block`, in every source of the program. All cuts are
/// checked before anything is written; any unsafe cut refuses the whole operation.
pub(super) fn source_plans(
    from_files: bool,
    dir: &Path,
    snap_prog: &s7p_read::ProgramSnap,
    program: &ProgramRef,
    block: &str,
) -> Result<Vec<SourcePlan>, String> {
    let hits = scan_source_units(from_files, dir, snap_prog, program, block)?;
    if hits.is_empty() {
        return Ok(Vec::new());
    }
    let norm = norm_block(block);
    let mut groups: BTreeMap<String, Vec<FoundUnit>> = BTreeMap::new();
    for hit in hits {
        groups
            .entry(hit.source.to_ascii_lowercase())
            .or_default()
            .push(hit);
    }
    let mut plans = Vec::new();
    for (_, mut group) in groups {
        group.sort_by_key(|h| h.index);
        let first = &group[0];
        let cut = fragment::remove_unit_with_options(&first.raw, &norm, &snap_prog.symbol_to_block)
            .map_err(|e| format!("{e}: the unit cannot be cut out safely"))?;
        let after = sclbench_awl::split_source(&cut);
        if after
            .units
            .iter()
            .any(|u| unit_matches(u, &norm, &snap_prog.symbol_to_block))
        {
            return Err(format!(
                "{norm} is still defined in source {} after its cut",
                first.source
            ));
        }
        let units: Vec<String> = group
            .iter()
            .map(|h| {
                format!(
                    "unit {} of {} (lines {}-{})",
                    h.index, h.count, h.unit.line_start, h.unit.line_end
                )
            })
            .collect();
        plans.push(SourcePlan {
            source: first.source.clone(),
            kind: first.kind,
            raw: first.raw.clone(),
            cut,
            unit: units.join("; "),
            units,
            remaining_units: after.units.len(),
        });
    }
    Ok(plans)
}

pub(super) fn has_source_unit(prog: &s7p_read::ProgramSnap, block: &str) -> bool {
    let norm = norm_block(block);
    for src in prog.sources.values() {
        if let Some(text) = &src.text {
            let raw = text.as_bytes();
            let split = sclbench_awl::split_source(raw);
            if split
                .units
                .iter()
                .any(|u| unit_matches(u, &norm, &prog.symbol_to_block))
            {
                return true;
            }
        } else if src
            .defined_blocks
            .iter()
            .any(|b| b.eq_ignore_ascii_case(&norm))
        {
            return true;
        }
    }
    false
}

fn is_name_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// Whole-name match: `FC1` is not found in `FC10`.
pub(super) fn has_whole_name(haystack: &str, needle: &str) -> bool {
    if needle.trim().is_empty() {
        return false;
    }
    let hay = haystack.to_ascii_uppercase();
    let needle = needle.trim().to_ascii_uppercase();
    let bytes = hay.as_bytes();
    let needle = needle.as_bytes();
    if needle.len() > bytes.len() {
        return false;
    }
    for start in 0..=bytes.len() - needle.len() {
        if &bytes[start..start + needle.len()] != needle {
            continue;
        }
        let before = start == 0 || !is_name_char(bytes[start - 1]);
        let after =
            start + needle.len() == bytes.len() || !is_name_char(bytes[start + needle.len()]);
        if before && after {
            return true;
        }
    }
    false
}

fn names_of(block: &str, snap_prog: &s7p_read::ProgramSnap) -> BTreeSet<String> {
    let norm = norm_block(block);
    let mut names = BTreeSet::new();
    if !block.trim().is_empty() {
        names.insert(block.trim().to_ascii_uppercase());
    }
    names.insert(norm.clone());
    for (sym, b) in &snap_prog.symbol_to_block {
        if b.eq_ignore_ascii_case(&norm) {
            names.insert(sym.clone());
        }
    }
    if let Some(sym) = snap_prog
        .blocks
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(&norm))
        .and_then(|(_, b)| b.symbol.clone())
    {
        names.insert(sym);
    }
    names
}

/// Callers that can no longer be compiled by hand. An empty dependency table means no callers;
/// the text search is only the fallback when the table cannot be read.
pub(super) fn callers_of(
    dir: &Path,
    from_files: bool,
    snap_prog: &s7p_read::ProgramSnap,
    program: &ProgramRef,
    block: &str,
) -> Vec<String> {
    let norm = norm_block(block);
    if from_files && let Ok((_, deps)) = s7p_read::stamp_conflicts(dir, program) {
        let mut callers: BTreeSet<String> = BTreeSet::new();
        for (user, used) in deps {
            if user.eq_ignore_ascii_case(&norm) {
                continue;
            }
            if used.iter().any(|u| u.eq_ignore_ascii_case(&norm)) {
                callers.insert(user);
            }
        }
        return callers.into_iter().collect();
    }
    let names = names_of(block, snap_prog);
    let mut out = BTreeSet::new();
    for src in snap_prog.sources.values() {
        let Some(text) = &src.text else { continue };
        let split = sclbench_awl::split_source(text.as_bytes());
        if !split.diagnostics.is_empty() || split.units.is_empty() {
            if names.iter().any(|n| has_whole_name(text, n)) {
                for def in &src.defined_blocks {
                    if !def.eq_ignore_ascii_case(&norm) {
                        out.insert(def.clone());
                    }
                }
            }
            continue;
        }
        for unit in &split.units {
            let ident = String::from_utf8_lossy(&unit.identifier).trim().to_string();
            let name = sclbench_awl::unit_block_name(&ident, &snap_prog.symbol_to_block)
                .unwrap_or_default();
            if name.eq_ignore_ascii_case(&norm) {
                continue;
            }
            let body = String::from_utf8_lossy(&unit.source);
            if names.iter().any(|n| has_whole_name(&body, n)) && !name.is_empty() {
                out.insert(name);
            }
        }
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::{callers_of, has_whole_name};
    use crate::desktop::selection::ProgramRef;
    use crate::s7p_read::{ProgramSnap, SourceSnap};
    use crate::sources::SourceKind;
    use std::collections::BTreeMap;

    fn program(source: &str, symbols: &[(&str, &str)]) -> ProgramSnap {
        let mut sources = BTreeMap::new();
        sources.insert(
            "batch".to_string(),
            SourceSnap {
                name: "batch".into(),
                kind: SourceKind::Scl,
                stamp: String::new(),
                defined_blocks: vec!["FC1".into(), "FC2".into(), "FC3".into()],
                text: Some(source.into()),
                timestamp_ms: None,
            },
        );
        ProgramSnap {
            folder: None,
            program: ProgramRef {
                name: "S7 Program".into(),
                parent: "CPU314".into(),
            },
            blocks: BTreeMap::new(),
            sources,
            symbol_to_block: symbols
                .iter()
                .map(|(s, b)| ((*s).to_string(), (*b).to_string()))
                .collect(),
            symbols: Err("unused".into()),
        }
    }

    #[test]
    fn names_match_whole_only() {
        assert!(has_whole_name("CALL FC1;", "FC1"));
        assert!(!has_whole_name("CALL FC10;", "FC1"));
        assert!(!has_whole_name("CALL XFC1;", "FC1"));
        assert!(has_whole_name("SET; // Motor_1 starts", "motor_1"));
    }

    #[test]
    fn text_callers_match_whole_names_and_symbols() {
        let snap = program(
            "FUNCTION FC1 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n\nFUNCTION FC2 : VOID\nBEGIN\n  CALL FC10;\nEND_FUNCTION\n\nFUNCTION FC3 : VOID\nBEGIN\n  CALL FC1;\n  CALL Motor;\nEND_FUNCTION\n",
            &[("Motor", "FC1")],
        );
        let dir = std::env::temp_dir();
        let program = snap.program.clone();
        let callers = callers_of(&dir, false, &snap, &program, "FC1");
        assert_eq!(callers, vec!["FC3"], "{callers:?}");
        let direct = callers_of(&dir, false, &snap, &program, "FC10");
        assert_eq!(direct, vec!["FC2"], "{direct:?}");
    }

    #[test]
    fn symbol_only_caller_is_found() {
        let snap = program(
            "FUNCTION FC1 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n\nFUNCTION FC2 : VOID\nBEGIN\n  CALL Motor;\nEND_FUNCTION\n",
            &[("Motor", "FC1")],
        );
        let program = snap.program.clone();
        let callers = callers_of(&std::env::temp_dir(), false, &snap, &program, "FC1");
        assert_eq!(callers, vec!["FC2"], "{callers:?}");
    }

    #[cfg(unix)]
    #[test]
    fn an_empty_dependency_table_means_no_callers() {
        let root =
            std::env::temp_dir().join(format!("s7daemon-keep-deps-{}", crate::util::unique()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        crate::s7p_read::write_test_programs(&root, &[("S7 Program", 1, 1)]).unwrap();
        let snap = program(
            "FUNCTION FC1 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n\nFUNCTION FC2 : VOID\nBEGIN\n  CALL FC1;\nEND_FUNCTION\n",
            &[],
        );
        let program = ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU314".into(),
        };
        let callers = callers_of(&root, true, &snap, &program, "FC1");
        assert!(callers.is_empty(), "{callers:?}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
