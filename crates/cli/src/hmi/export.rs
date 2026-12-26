//! The panels of a store as the export writes them: one `hmi/PANEL.md`
//! per panel, joined against each program of the store, with stable file
//! names and text.

use super::join::{PanelJoin, ProgramLayouts, join_panel, markdown};
use crate::exit::Failure;
use sclbench_db::Store;
use std::collections::BTreeSet;

/// One panel as the export places it.
pub struct PanelExport {
    pub id: i64,
    /// The name kept in the store.
    pub name: String,
    /// Its file under `hmi/`.
    pub file: String,
    pub joins: Vec<PanelJoin>,
    pub text: String,
    pub lines: usize,
}

/// All panels of `store`, joined against `programs`, in stable name order.
pub fn panels<P: ProgramLayouts>(
    store: &Store,
    programs: &[(String, P)],
) -> Result<Vec<PanelExport>, Failure> {
    let stored = store
        .hmi_panels()
        .map_err(|e| Failure::input(e.to_string()))?;
    let mut ordered = stored;
    ordered.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    let mut taken = BTreeSet::new();
    let mut exports = Vec::new();
    for panel in ordered {
        let data = sclbench_hmi::parse(&panel.bytes)
            .map_err(|e| Failure::input(format!("kept panel {}: {e}", panel.name)))?;
        let joins: Vec<PanelJoin> = programs
            .iter()
            .map(|(_, program)| join_panel(&panel.name, &data, program))
            .collect();
        let text = markdown(&panel.name, &joins);
        let stem = panel_stem(&panel.name);
        let mut file = format!("{stem}.md");
        if !taken.insert(file.to_lowercase()) {
            file = format!("{stem} #{}.md", panel.id);
            taken.insert(file.to_lowercase());
        }
        exports.push(PanelExport {
            id: panel.id,
            name: panel.name,
            file,
            joins,
            lines: text.lines().count(),
            text,
        });
    }
    Ok(exports)
}

/// The file name of a panel without its extension, made one a file can have.
fn panel_stem(name: &str) -> String {
    let stem = match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    };
    let cleaned: String = stem
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let cleaned = cleaned.trim_matches('.').trim().to_owned();
    match cleaned.is_empty() {
        true => "panel".to_owned(),
        false => cleaned,
    }
}
