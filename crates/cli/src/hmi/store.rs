//! `sclbench hmi add` and `hmi list`: panels kept as originals of a
//! `.sclb`, one original per panel, the file byte for byte including its
//! user administration (which sclbench never reads or shows).

use crate::exit::Failure;
use sclbench_db::Store;
use std::path::{Path, PathBuf};

/// The fixed notice `hmi add` prints: the whole file is kept and its user
/// administration is never read.
pub const NOTICE: &str = "the whole file (PDATA.FWX) is kept, including its user administration; sclbench never reads or shows that part";

struct Incoming {
    file: PathBuf,
    name: String,
    bytes: Vec<u8>,
    device: String,
    tags: usize,
    connections: usize,
    extracted: bool,
}

#[derive(serde::Serialize)]
struct Added {
    action: &'static str,
    name: String,
    file: String,
    bytes: usize,
    device: String,
    tags: usize,
    connections: usize,
}

pub fn add(
    project: &Path,
    files: &[PathBuf],
    name: Option<&str>,
    replace: bool,
    json: bool,
) -> Result<(), Failure> {
    let mut store = store(project)?;
    if let Some(name) = name {
        if files.len() != 1 {
            return Err(Failure::input(
                "--name takes one file only: several panels are all called PDATA.FWX and a name kept already is refused unless --replace",
            ));
        }
        if name.trim().is_empty() {
            return Err(Failure::input("--name cannot be empty"));
        }
    }
    // Parse every file before anything is kept: a bad file keeps nothing.
    let mut incoming = Vec::new();
    for file in files {
        let panel = super::extract::read_panel(file)?;
        let default_name = file_name(file);
        let chosen = match name {
            Some(given) => given.trim().to_owned(),
            None => default_name,
        };
        if chosen.is_empty() {
            return Err(Failure::input(format!(
                "{}: no panel name; give --name NAME",
                file.display()
            )));
        }
        incoming.push(Incoming {
            file: file.clone(),
            name: chosen,
            bytes: panel.bytes,
            device: panel.data.device,
            tags: panel.data.tags.len(),
            connections: panel.data.connections.len(),
            extracted: panel.extraction.is_some(),
        });
    }
    // Names must be unique within the batch and, without --replace, the store.
    let mut seen = std::collections::BTreeSet::new();
    for item in &incoming {
        if !seen.insert(item.name.clone()) {
            return Err(Failure::input(format!(
                "{}: panel name `{}` is given twice; several panels are all called PDATA.FWX, add them one at a time with --name NAME",
                item.file.display(),
                item.name
            )));
        }
    }
    let existing: std::collections::BTreeSet<String> = store
        .hmi_panels()
        .map_err(|e| Failure::input(e.to_string()))?
        .into_iter()
        .map(|p| p.name)
        .collect();
    if !replace && let Some(item) = incoming.iter().find(|i| existing.contains(&i.name)) {
        return Err(Failure::input(format!(
            "the project holds an HMI panel named {} already; `--replace` keeps this file in its place",
            item.name
        )));
    }
    if !json {
        outln!("note\t{NOTICE}")?;
    }
    let mut kept = 0;
    let mut replaced = 0;
    let mut added = Vec::new();
    for item in &incoming {
        if item.extracted && !json {
            outln!(
                "extracted panel project from backup\t{}",
                item.file.display()
            )?;
        }
        let (id, made_way) = store
            .add_hmi_panel(&item.name, &item.file, &item.bytes, replace)
            .map_err(|e| Failure::input(e.to_string()))?;
        let action = match made_way {
            true => {
                replaced += 1;
                "replaced"
            }
            false => {
                kept += 1;
                "kept"
            }
        };
        if !json {
            outln!(
                "{action}\t{}\t{}\t{} bytes\t{}\t#{}",
                item.name,
                item.file.display(),
                item.bytes.len(),
                item.device,
                id
            )?;
            outln!(
                "panel\t{}\t{} connection(s)\t{}",
                item.name,
                item.connections,
                item.file.display()
            )?;
        }
        added.push(Added {
            action,
            name: item.name.clone(),
            file: item.file.display().to_string(),
            bytes: item.bytes.len(),
            device: item.device.clone(),
            tags: item.tags,
            connections: item.connections,
        });
    }
    if json {
        outln!(
            "{}",
            serde_json::json!({
                "kept": kept,
                "replaced": replaced,
                "panels": added,
                "notice": NOTICE,
            })
        )?;
    } else {
        outln!(
            "{kept} kept, {replaced} replaced; {}",
            match incoming.len() {
                1 => "1 panel".to_owned(),
                n => format!("{n} panels"),
            }
        )?;
    }
    Ok(())
}

#[derive(Debug, serde::Serialize)]
struct Listed {
    name: String,
    id: i64,
    bytes: usize,
    device: String,
    connections: Vec<String>,
    imported_from: String,
    imported_at: String,
}

pub fn list(project: &Path, json: bool) -> Result<(), Failure> {
    let store = store(project)?;
    let panels = store
        .hmi_panels()
        .map_err(|e| Failure::input(e.to_string()))?;
    let mut listed = Vec::new();
    for panel in &panels {
        let data = sclbench_hmi::parse(&panel.bytes)
            .map_err(|e| Failure::input(format!("kept panel {}: {e}", panel.name)))?;
        listed.push(Listed {
            name: panel.name.clone(),
            id: panel.id,
            bytes: panel.bytes.len(),
            device: data.device,
            connections: data.connections.iter().map(|c| c.name.clone()).collect(),
            imported_from: panel.imported_from.clone(),
            imported_at: panel.imported_at.clone(),
        });
    }
    if json {
        return outln!(
            "{}",
            serde_json::json!({ "panels": listed, "count": listed.len() })
        );
    }
    for panel in &listed {
        outln!(
            "{}\t#{} {} bytes\t{}\t{} connection(s)\t{}",
            panel.name,
            panel.id,
            panel.bytes,
            panel.device,
            panel.connections.len(),
            panel.imported_at
        )?;
    }
    match listed.len() {
        0 => outln!(
            "no HMI panels; `sclbench hmi add {} FILE.fwx...` keeps WinCC flexible panel projects",
            project.display()
        )?,
        n => outln!(
            "{n} {}, {} bytes",
            match n {
                1 => "panel",
                _ => "panels",
            },
            listed.iter().map(|p| p.bytes).sum::<usize>()
        )?,
    }
    Ok(())
}

/// The panel name a file gets by default: its last path part.
fn file_name(file: &Path) -> String {
    file.file_name()
        .map(|name| name.to_string_lossy().trim().to_owned())
        .unwrap_or_default()
}

fn store(path: &Path) -> Result<Store, Failure> {
    match super::is_store(path) {
        true => Store::open(path).map_err(|e| Failure::input(e.to_string())),
        false => Err(Failure::input(format!(
            "{}: hmi takes a .sclb (`sclbench import` makes one)",
            path.display()
        ))),
    }
}
