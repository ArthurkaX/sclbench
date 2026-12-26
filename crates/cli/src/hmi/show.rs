//! Show a panel file, backup or a panel kept in a store.

use super::output;
use crate::exit::Failure;
use sclbench_db::Store;
use std::path::Path;

pub fn run(file: &Path, panel: Option<&str>, json: bool) -> Result<(), Failure> {
    let data = load_pdata(file, panel)?;
    if json {
        let text = output::json(&data)
            .map_err(|error| Failure::input(format!("cannot write JSON: {error}")))?;
        outln!("{text}")
    } else {
        out!("{}", output::text(&data))
    }
}

pub(crate) fn load_pdata(file: &Path, panel: Option<&str>) -> Result<sclbench_hmi::Pdata, Failure> {
    if super::is_store(file) {
        kept(file, panel)
    } else {
        if panel.is_some() {
            return Err(Failure::input(
                "--panel selects a panel kept in a .sclb; a PDATA.FWX file or ProSave backup is one panel",
            ));
        }
        Ok(super::extract::read_panel(file)?.data)
    }
}

fn kept(file: &Path, panel: Option<&str>) -> Result<sclbench_hmi::Pdata, Failure> {
    let store = Store::open(file).map_err(|e| Failure::input(e.to_string()))?;
    let panels = store
        .hmi_panels()
        .map_err(|e| Failure::input(e.to_string()))?;
    let chosen = match panel {
        Some(name) => panels.iter().find(|p| p.name == name).ok_or_else(|| {
            let names: Vec<&str> = panels.iter().map(|p| p.name.as_str()).collect();
            Failure::input(format!(
                "{}: no kept panel named {name}{}",
                file.display(),
                match names.is_empty() {
                    true => " (no panels kept)".to_owned(),
                    false => format!("; kept: {}", names.join(", ")),
                }
            ))
        })?,
        None => match panels.as_slice() {
            [one] => one,
            [] => {
                return Err(Failure::input(format!(
                    "{}: no HMI panels kept; `sclbench hmi add {} FILE.fwx...`",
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
    sclbench_hmi::parse(&chosen.bytes)
        .map_err(|e| Failure::diagnostics(format!("{}: {e}", file.display())))
}
