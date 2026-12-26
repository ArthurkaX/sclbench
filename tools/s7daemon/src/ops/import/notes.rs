use super::*;

pub(super) fn format_errors_inline(errors: &[CompileError]) -> String {
    if errors.is_empty() {
        return String::new();
    }
    let shown: Vec<String> = errors
        .iter()
        .take(3)
        .map(CompileError::format_short)
        .collect();
    let more = errors.len().saturating_sub(shown.len());
    if more > 0 {
        format!("; compile error(s): {} (+{more} more)", shown.join("; "))
    } else {
        format!("; compile error(s): {}", shown.join("; "))
    }
}

/// The folder a write's compile output goes to, without the output of the write before.
pub(super) fn fresh_log(sync: &SyncDir) -> Result<PathBuf, String> {
    let dir = sync.scratch("import-log");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    clear_compile_output(&dir)?;
    Ok(dir)
}

pub(super) fn latest_item_stamp(
    s7: &mut dyn Step7,
    sync: &SyncDir,
    k: &str,
    w: &Wanted,
) -> Option<String> {
    let snap = s7.snapshot(&sync.scratch("after-meta")).ok()??;
    let mut settings = sync.settings();
    let snap_plcs = assign_plcs(
        &mut settings,
        &snap
            .programs
            .iter()
            .map(|p| p.program.clone())
            .collect::<Vec<_>>(),
    );
    let plc = split_key(k).0;
    let idx = snap_plcs.iter().position(|p| p == plc)?;
    let ps = &snap.programs[idx];
    match w.kind {
        WantedKind::Block => ps.blocks.get(&w.name).map(|b| b.stamp.clone()),
        WantedKind::Source => ps.sources.get(&w.name).map(|s| s.stamp.clone()),
        WantedKind::Symbols => ps.symbols.as_ref().ok().map(|t| t.stamp.clone()),
    }
}

/// Notes any `UDT<n>` referenced by `text` that is absent from `sigs` (e.g. a synthesized UDT
/// dropped after `import-build` or `write_build`).
pub(super) fn missing_udt_note(text: &str, plc: &str, sigs: &BTreeMap<Key, String>) -> String {
    if sigs.is_empty() {
        return String::new();
    }
    let bytes = text.as_bytes();
    let mut missing = BTreeSet::new();
    let mut i = 0;
    while i + 4 <= bytes.len() {
        let prev_ident = i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
        if !prev_ident && bytes[i..i + 3].eq_ignore_ascii_case(b"UDT") {
            let mut j = i + 3;
            while j < bytes.len() && bytes[j] == b' ' {
                j += 1;
            }
            let start = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            let next_ident =
                j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_');
            if j > start && !next_ident {
                let udt = format!("UDT{}", &text[start..j]);
                if !sigs.contains_key(&key(plc, &udt)) {
                    missing.insert(udt);
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }
    if missing.is_empty() {
        return String::new();
    }
    let list: Vec<String> = missing.into_iter().collect();
    format!(
        "; {} not in STEP 7 (synthesized UDTs are dropped after build; compile its UDT source first or use sclbench build --patch)",
        list.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_udt_note_flags_absent_udt() {
        let sigs = BTreeMap::from([(key("0", "UDT1"), "s".into())]);
        let note = missing_udt_note(
            "VAR_IN_OUT\n x : UDT 3;\n y : UDT1;\n z : MY_UDT9;\nEND_VAR",
            "0",
            &sigs,
        );
        assert!(note.contains("UDT3 not in STEP 7"), "{note}");
        assert!(!note.contains("UDT1"), "{note}");
        assert!(!note.contains("UDT9"), "{note}");
    }
}
