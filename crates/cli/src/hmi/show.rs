//! Show a panel file, backup, panel kept in a store, or the tags of a
//! WinCC flexible `.hmi` project database.

use super::{extract, output, project_db};
use crate::exit::Failure;
use sclbench_db::{OriginalKind, Store};
use std::path::Path;

pub fn run(file: &Path, panel: Option<&str>, json: bool) -> Result<(), Failure> {
    if super::is_store(file) {
        return match load_kept(file, panel)? {
            Kept::Panel(data) => show_pdata(&data, json),
            Kept::Database { data, .. } => project_db::run(&data, json),
        };
    }
    if panel.is_some() {
        return Err(Failure::input(
            "--panel selects a panel kept in a .sclb; a PDATA.FWX file, ProSave backup or .hmi project database is one panel",
        ));
    }
    match extract::read_input(file)? {
        extract::Input::Database { data, .. } => project_db::run(&data, json),
        extract::Input::Panel(panel) => show_pdata(&panel.data, json),
    }
}

fn show_pdata(data: &sclbench_hmi::Pdata, json: bool) -> Result<(), Failure> {
    if json {
        let text = output::json(data)
            .map_err(|error| Failure::input(format!("cannot write JSON: {error}")))?;
        outln!("{text}")
    } else {
        out!("{}", output::text(data))
    }
}

pub(crate) fn load_pdata(file: &Path, panel: Option<&str>) -> Result<sclbench_hmi::Pdata, Failure> {
    if super::is_store(file) {
        return match load_kept(file, panel)? {
            Kept::Panel(data) => Ok(*data),
            Kept::Database { name, .. } => Err(Failure::input(format!(
                "{}: {name} is kept as a WinCC flexible .hmi project database; hmi dump does not use it yet",
                file.display()
            ))),
        };
    }
    if panel.is_some() {
        return Err(Failure::input(
            "--panel selects a panel kept in a .sclb; a PDATA.FWX file, ProSave backup or .hmi project database is one panel",
        ));
    }
    Ok(super::extract::read_panel(file)?.data)
}

enum Kept {
    Panel(Box<sclbench_hmi::Pdata>),
    Database {
        name: String,
        data: Box<sclbench_hmi::wincc::Database>,
    },
}

fn load_kept(file: &Path, panel: Option<&str>) -> Result<Kept, Failure> {
    let store = Store::open(file).map_err(|e| Failure::input(e.to_string()))?;
    let originals = store
        .hmi_originals()
        .map_err(|e| Failure::input(e.to_string()))?;
    let chosen = match panel {
        Some(name) => match originals.iter().find(|p| p.name == name) {
            Some(meta) => meta,
            None => {
                let names: Vec<&str> = originals.iter().map(|p| p.name.as_str()).collect();
                let kept = match names.is_empty() {
                    true => "no panels kept".to_owned(),
                    false => format!("kept: {}", names.join(", ")),
                };
                return Err(Failure::input(format!(
                    "{}: no kept panel named {name} ({kept})",
                    file.display()
                )));
            }
        },
        None => match originals.as_slice() {
            [one] => one,
            [] => {
                return Err(Failure::input(format!(
                    "{}: no HMI panels kept; `sclbench hmi add {} FILE.fwx|FILE.hmi...`",
                    file.display(),
                    file.display()
                )));
            }
            many => {
                let names: Vec<&str> = many.iter().map(|p| p.name.as_str()).collect();
                return Err(Failure::input(format!(
                    "{}: {} panels kept ({}); give --panel NAME",
                    file.display(),
                    many.len(),
                    names.join(", ")
                )));
            }
        },
    };
    let bytes = store
        .hmi_original_bytes(chosen.id)
        .map_err(|e| Failure::input(e.to_string()))?
        .ok_or_else(|| {
            Failure::input(format!(
                "{}: kept original {} is missing its bytes",
                file.display(),
                chosen.name
            ))
        })?;
    match chosen.kind {
        OriginalKind::HmiPanel => sclbench_hmi::parse(&bytes)
            .map(|data| Kept::Panel(Box::new(data)))
            .map_err(|e| Failure::diagnostics(format!("{}: {e}", file.display()))),
        OriginalKind::HmiProject => sclbench_hmi::wincc::parse(&bytes)
            .map(|data| Kept::Database {
                name: chosen.name.clone(),
                data: Box::new(data),
            })
            .map_err(|e| Failure::diagnostics(format!("{}: {e}", file.display()))),
        _ => Err(Failure::input(format!(
            "{}: kept original {} is not an HMI panel",
            file.display(),
            chosen.name
        ))),
    }
}
