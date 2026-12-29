//! The panels of a store as the export writes them: one `hmi/PANEL.md`
//! per panel, joined against each program of the store, with stable file
//! names and text.

use super::join::{
    Layout, PanelFormat, PanelJoin, ProgramLayouts, QueryAddress, annotate_differences, join_panel,
    join_project, markdown, markdown_project,
};
use crate::exit::Failure;
use sclbench_db::{OriginalKind, Store};
use std::collections::{BTreeMap, BTreeSet};

/// One panel as the export places it.
pub struct PanelExport {
    pub id: i64,
    /// The name kept in the store.
    pub name: String,
    pub format: PanelFormat,
    /// Its file under `hmi/`.
    pub file: String,
    pub joins: Vec<PanelJoin>,
    pub text: String,
    pub lines: usize,
}

/// No program: a project with no live block folder still gets its panel file.
struct NoProgram;

impl ProgramLayouts for NoProgram {
    fn program_id(&self) -> &str {
        ""
    }
    fn layouts(&self) -> BTreeMap<u16, Option<Layout>> {
        BTreeMap::new()
    }
    fn block_queries(&self, _block: &str) -> Vec<QueryAddress> {
        Vec::new()
    }
}

/// All panels and `.hmi` project databases of `store`, joined against
/// `programs` through the one matcher, in stable name order, with
/// cross-format differences at equal addresses noted.
pub fn panels<P: ProgramLayouts>(
    store: &Store,
    programs: &[(String, P)],
) -> Result<Vec<PanelExport>, Failure> {
    let mut ordered = store
        .hmi_originals()
        .map_err(|e| Failure::input(e.to_string()))?;
    ordered.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    let mut taken = BTreeSet::new();
    let mut pending: Vec<(i64, String, PanelFormat, String, Vec<PanelJoin>)> = Vec::new();
    for panel in ordered {
        let bytes = store
            .hmi_original_bytes(panel.id)
            .map_err(|e| Failure::input(e.to_string()))?
            .ok_or_else(|| Failure::input(format!("kept panel {} is missing", panel.name)))?;
        let (format, joins) = match panel.kind {
            OriginalKind::HmiPanel => {
                let data = sclbench_hmi::parse(&bytes)
                    .map_err(|e| Failure::input(format!("kept panel {}: {e}", panel.name)))?;
                let joins: Vec<PanelJoin> = programs
                    .iter()
                    .map(|(_, program)| join_panel(&panel.name, &data, program))
                    .collect();
                (PanelFormat::Fwx, joins)
            }
            OriginalKind::HmiProject => {
                let data = sclbench_hmi::wincc::parse(&bytes)
                    .map_err(|e| Failure::input(format!("kept panel {}: {e}", panel.name)))?;
                let joins: Vec<PanelJoin> = match programs.is_empty() {
                    true => vec![join_project(&panel.name, &data, &NoProgram)],
                    false => programs
                        .iter()
                        .map(|(_, program)| join_project(&panel.name, &data, program))
                        .collect(),
                };
                (PanelFormat::HmiProject, joins)
            }
            _ => continue,
        };
        let stem = panel_stem(&panel.name);
        let mut file = format!("{stem}.md");
        if !taken.insert(file.to_lowercase()) {
            file = format!("{stem} #{}.md", panel.id);
            taken.insert(file.to_lowercase());
        }
        pending.push((panel.id, panel.name, format, file, joins));
    }
    let counts: Vec<usize> = pending.iter().map(|p| p.4.len()).collect();
    let mut flat: Vec<PanelJoin> = pending
        .iter_mut()
        .flat_map(|p| std::mem::take(&mut p.4))
        .collect();
    annotate_differences(&mut flat);
    let mut iter = flat.into_iter();
    let mut exports = Vec::new();
    for ((id, name, format, file, _), count) in pending.into_iter().zip(counts) {
        let joins: Vec<PanelJoin> = iter.by_ref().take(count).collect();
        let text = match format {
            PanelFormat::Fwx => markdown(&name, &joins),
            PanelFormat::HmiProject => markdown_project(&name, &joins),
        };
        exports.push(PanelExport {
            id,
            name,
            format,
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
