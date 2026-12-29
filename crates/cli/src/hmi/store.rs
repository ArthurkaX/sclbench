//! `sclbench hmi add` and `hmi list`: panels (PDATA.FWX) and WinCC flexible
//! project databases (`.hmi`) kept as originals of a `.sclb`, one original
//! per file, byte for byte including user administration, which sclbench
//! never reads or shows.

use crate::exit::Failure;
use sclbench_db::{HmiOriginal, OriginalKind, Store};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// The fixed notice `hmi add` prints: the whole file is kept and its user
/// administration is never read.
pub const NOTICE: &str = "the whole file is kept byte for byte, including its user administration (a .hmi project database keeps it whole too and it may hold passwords); sclbench never reads or shows that part, so share the .sclb accordingly";

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(bytes);
    format!("{:x}", hash.finalize())
}

struct Incoming {
    file: PathBuf,
    name: String,
    bytes: Vec<u8>,
    kind: OriginalKind,
    format: &'static str,
    device: String,
    tags: usize,
    tags_with_comments: Option<usize>,
    alarms: Option<usize>,
    text_lists: Option<usize>,
    not_understood: Option<usize>,
    warnings: Option<usize>,
    connections: Option<usize>,
    extracted: bool,
}

#[derive(serde::Serialize)]
struct Added {
    action: &'static str,
    name: String,
    file: String,
    format: &'static str,
    bytes: usize,
    sha256: String,
    device: String,
    tags: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    tags_with_comments: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    alarms: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text_lists: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    not_understood: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    warnings: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    connections: Option<usize>,
}

fn project_not_understood(data: &sclbench_hmi::wincc::Database) -> usize {
    let tags = data.tags.iter().filter(|tag| !tag.understood()).count();
    let alarms = data
        .alarms
        .iter()
        .filter(|alarm| !alarm.understood())
        .count();
    let lists = data
        .text_lists
        .iter()
        .filter(|list| !list.understood())
        .count();
    let entries = data
        .text_lists
        .iter()
        .flat_map(|list| &list.entries)
        .filter(|entry| !entry.understood())
        .count();
    tags + alarms + lists + entries
}

fn project_with_comments(data: &sclbench_hmi::wincc::Database) -> usize {
    data.tags
        .iter()
        .filter(|tag| !tag.comment.trim().is_empty())
        .count()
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
        let input = super::extract::read_input(file)?;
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
        let item = match input {
            super::extract::Input::Panel(panel) => Incoming {
                file: file.clone(),
                name: chosen,
                bytes: panel.bytes,
                kind: OriginalKind::HmiPanel,
                format: "hmi-panel",
                device: panel.data.device,
                tags: panel.data.tags.len(),
                tags_with_comments: None,
                alarms: None,
                text_lists: None,
                not_understood: None,
                warnings: None,
                connections: Some(panel.data.connections.len()),
                extracted: panel.extraction.is_some(),
            },
            super::extract::Input::Database { bytes, data } => Incoming {
                file: file.clone(),
                name: chosen,
                bytes,
                kind: OriginalKind::HmiProject,
                format: "hmi-project",
                device: "WinCC flexible .hmi project database".into(),
                tags: data.tags.len(),
                tags_with_comments: Some(project_with_comments(&data)),
                alarms: Some(data.alarms.len()),
                text_lists: Some(data.text_lists.len()),
                not_understood: Some(project_not_understood(&data)),
                warnings: Some(data.warnings.len()),
                connections: None,
                extracted: false,
            },
        };
        incoming.push(item);
    }
    // Names must be unique within the batch and over both kinds in the store.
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
    let existing: Vec<HmiOriginal> = store
        .hmi_originals()
        .map_err(|e| Failure::input(e.to_string()))?;
    for item in &incoming {
        let Some(old) = existing.iter().find(|row| row.name == item.name) else {
            continue;
        };
        if old.kind != item.kind {
            return Err(Failure::input(format!(
                "the project holds {} named {}, not {}; pass --name NAME to keep this one under another name",
                old.kind.code(),
                item.name,
                item.kind.code()
            )));
        }
        if !replace {
            return Err(Failure::input(format!(
                "the project holds {} named {}; `--replace` keeps this file in its place",
                match item.kind {
                    OriginalKind::HmiPanel => "an HMI panel",
                    OriginalKind::HmiProject => "an HMI project database",
                    _ => "an original",
                },
                item.name
            )));
        }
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
        let (id, made_way) = match item.kind {
            OriginalKind::HmiPanel => store
                .add_hmi_panel(&item.name, &item.file, &item.bytes, replace)
                .map_err(|e| Failure::input(e.to_string()))?,
            OriginalKind::HmiProject => store
                .add_hmi_project(&item.name, &item.file, &item.bytes, replace)
                .map_err(|e| Failure::input(e.to_string()))?,
            _ => unreachable!("only HMI kinds are added"),
        };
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
        let hash = sha256_hex(&item.bytes);
        if !json {
            outln!(
                "{action}\t{}\t{}\t{} bytes\t{}\t#{}",
                item.name,
                item.file.display(),
                item.bytes.len(),
                item.device,
                id
            )?;
            if let Some(connections) = item.connections {
                outln!(
                    "panel\t{}\t{} connection(s)\t{}",
                    item.name,
                    connections,
                    item.file.display()
                )?;
            }
            outln!(
                "receipt\t{}\tformat {}\tsha256 {hash}",
                item.name,
                item.format
            )?;
            if item.kind == OriginalKind::HmiProject {
                outln!(
                    "project\t{}\ttags {} ({} with comments), alarms {}, text lists {}, not understood {}, warnings {}",
                    item.name,
                    item.tags,
                    item.tags_with_comments.unwrap_or(0),
                    item.alarms.unwrap_or(0),
                    item.text_lists.unwrap_or(0),
                    item.not_understood.unwrap_or(0),
                    item.warnings.unwrap_or(0)
                )?;
            }
        }
        added.push(Added {
            action,
            name: item.name.clone(),
            file: item.file.display().to_string(),
            format: item.format,
            bytes: item.bytes.len(),
            sha256: hash,
            device: item.device.clone(),
            tags: item.tags,
            tags_with_comments: item.tags_with_comments,
            alarms: item.alarms,
            text_lists: item.text_lists,
            not_understood: item.not_understood,
            warnings: item.warnings,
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
    format: &'static str,
    sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    device: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    connections: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tags: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tags_with_comments: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    alarms: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text_lists: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    not_understood: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    warnings: Option<usize>,
    imported_from: String,
    imported_at: String,
}

pub fn list(project: &Path, json: bool) -> Result<(), Failure> {
    let store = store(project)?;
    let originals = store
        .hmi_originals()
        .map_err(|e| Failure::input(e.to_string()))?;
    let mut listed = Vec::new();
    for original in &originals {
        // Read one blob at a time; names alone never load every blob.
        let bytes = store
            .hmi_original_bytes(original.id)
            .map_err(|e| Failure::input(e.to_string()))?
            .ok_or_else(|| {
                Failure::input(format!(
                    "{}: kept original {} is missing its bytes",
                    project.display(),
                    original.name
                ))
            })?;
        let hash = sha256_hex(&bytes);
        let item = match original.kind {
            OriginalKind::HmiPanel => {
                let data = sclbench_hmi::parse(&bytes)
                    .map_err(|e| Failure::input(format!("kept panel {}: {e}", original.name)))?;
                Listed {
                    name: original.name.clone(),
                    id: original.id,
                    bytes: bytes.len(),
                    format: "hmi-panel",
                    sha256: hash,
                    device: Some(data.device),
                    connections: Some(
                        data.connections
                            .iter()
                            .map(|connection| connection.name.clone())
                            .collect(),
                    ),
                    tags: None,
                    tags_with_comments: None,
                    alarms: None,
                    text_lists: None,
                    not_understood: None,
                    warnings: None,
                    imported_from: original.imported_from.clone(),
                    imported_at: original.imported_at.clone(),
                }
            }
            OriginalKind::HmiProject => {
                let data = sclbench_hmi::wincc::parse(&bytes).map_err(|e| {
                    Failure::input(format!("kept project database {}: {e}", original.name))
                })?;
                Listed {
                    name: original.name.clone(),
                    id: original.id,
                    bytes: bytes.len(),
                    format: "hmi-project",
                    sha256: hash,
                    device: Some("WinCC flexible .hmi project database".into()),
                    connections: None,
                    tags: Some(data.tags.len()),
                    tags_with_comments: Some(project_with_comments(&data)),
                    alarms: Some(data.alarms.len()),
                    text_lists: Some(data.text_lists.len()),
                    not_understood: Some(project_not_understood(&data)),
                    warnings: Some(data.warnings.len()),
                    imported_from: original.imported_from.clone(),
                    imported_at: original.imported_at.clone(),
                }
            }
            _ => continue,
        };
        listed.push(item);
    }
    if json {
        return outln!(
            "{}",
            serde_json::json!({ "panels": listed, "count": listed.len() })
        );
    }
    for panel in &listed {
        let details = match panel.format {
            "hmi-project" => format!(
                "tags {} ({} with comments), alarms {}, text lists {}, not understood {}, warnings {}",
                panel.tags.unwrap_or(0),
                panel.tags_with_comments.unwrap_or(0),
                panel.alarms.unwrap_or(0),
                panel.text_lists.unwrap_or(0),
                panel.not_understood.unwrap_or(0),
                panel.warnings.unwrap_or(0)
            ),
            _ => format!(
                "{}\t{} connection(s)",
                panel.device.as_deref().unwrap_or(""),
                panel.connections.as_ref().map_or(0, Vec::len)
            ),
        };
        outln!(
            "{}\t#{} {} bytes\t{}\t{}\tsha256 {}\t{}",
            panel.name,
            panel.id,
            panel.bytes,
            panel.format,
            details,
            panel.sha256,
            panel.imported_at
        )?;
    }
    match listed.len() {
        0 => outln!(
            "no HMI panels or .hmi project databases; `sclbench hmi add {} FILE.fwx|FILE.hmi...` keeps WinCC flexible panels and project databases",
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
