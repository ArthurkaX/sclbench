use crate::exit::Failure;
use sclbench_hmi::{MAGIC, Pdata, psb};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

pub fn run(file: &Path, out: &Path) -> Result<(), Failure> {
    if super::is_store(file) {
        let kept = super::kept_project_names(file)?;
        if !kept.is_empty() {
            let notes = kept
                .iter()
                .map(|name| super::kept_project_note(name, "extract"))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(Failure::input(format!("{}: {notes}", file.display())));
        }
    }
    let panel = read_panel(file)?;
    let extraction = panel
        .extraction
        .ok_or_else(|| Failure::input("extract expects a ProSave backup"))?;
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(out)
        .map_err(|error| Failure::input(format!("cannot create {}: {error}", out.display())))?;
    if let Err(error) = output.write_all(&panel.bytes) {
        drop(output);
        let cleanup = fs::remove_file(out);
        let mut message = format!("cannot write {}: {error}", out.display());
        if let Err(error) = cleanup {
            message.push_str(&format!(" (cannot remove incomplete output: {error})"));
        }
        return Err(Failure::input(message));
    }
    let stats = extraction;
    outln!(
        "Extracted {} bytes from {} sector headers and {} packed blocks ({} live clusters, {} replaced clusters, {} gaps).",
        panel.bytes.len(),
        stats.sector_headers,
        stats.packed_blocks,
        stats.live_clusters,
        stats.replaced_clusters,
        stats.gaps,
    )?;
    outln!("The file includes the panel's user administration. sclbench does not read it.")
}

pub(super) struct PanelFile {
    pub bytes: Vec<u8>,
    pub data: Pdata,
    pub extraction: Option<psb::Stats>,
}

pub(super) enum Input {
    Panel(Box<PanelFile>),
    Database {
        bytes: Vec<u8>,
        data: Box<sclbench_hmi::wincc::Database>,
    },
}

pub(super) fn read_panel(file: &Path) -> Result<PanelFile, Failure> {
    match read_input(file)? {
        Input::Panel(panel) => Ok(*panel),
        Input::Database { .. } => Err(Failure::diagnostics(format!(
            "{}: this is a WinCC flexible .hmi project database (HmiEs); `sclbench hmi add` keeps it whole, `sclbench hmi show {}` lists its tags, alarms, texts, text lists and languages (read only; screen layout, field tags and constant limits included), and `sclbench hmi propose` names from its tags when it is kept in a .sclb; a .hmi project database is not used by `hmi dump` or `hmi extract` yet",
            file.display(),
            file.display()
        ))),
    }
}

pub(super) fn read_input(file: &Path) -> Result<Input, Failure> {
    let input = read(file)?;
    read_input_bytes(file, input)
}

pub(super) fn read_input_bytes(file: &Path, input: Vec<u8>) -> Result<Input, Failure> {
    if sclbench_hmi::wincc::is_database(&input) {
        let data = sclbench_hmi::wincc::parse(&input)
            .map_err(|error| Failure::diagnostics(format!("{}: {error}", file.display())))?;
        return Ok(Input::Database {
            bytes: input,
            data: Box::new(data),
        });
    }
    Ok(Input::Panel(Box::new(read_panel_bytes(file, input)?)))
}

pub(super) fn read_panel_bytes(file: &Path, input: Vec<u8>) -> Result<PanelFile, Failure> {
    let extension = file
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let (bytes, extraction) = if input.starts_with(&MAGIC) {
        (input, None)
    } else {
        let extracted = psb::extract(&input).map_err(|error| {
            if extension == "hmi" {
                return Failure::diagnostics(format!(
                    "{}: not a WinCC flexible .hmi project database or a supported panel file; a .hmi project database is read only by `hmi show` for its tags, alarms, texts, text lists and languages (screen layout, field tags and constant limits included), and a .hmi project database is kept whole by `hmi add`, read by `hmi show`, proposed from by `hmi propose` from its .sclb, and not used by `hmi dump` or `hmi extract`; accepted inputs are a PDATA.FWX (.fwx), a supported OP277 ProSave .psb backup, or a .sclb with kept panels",
                    file.display()
                ));
            }
            let inputs = match extension.as_str() {
                "psb" => "not a supported OP277 ProSave .psb backup (other panel types and ProSave formats are not supported); accepted inputs are a PDATA.FWX (.fwx), a supported OP277 ProSave .psb backup, or a .sclb with kept panels; a WinCC flexible .hmi project database is kept whole by `hmi add` and read by `hmi show`",
                _ => "accepted inputs are a PDATA.FWX (.fwx), a supported OP277 ProSave .psb backup, or a .sclb with kept panels; a WinCC flexible .hmi project database is kept whole by `hmi add` and read by `hmi show`",
            };
            Failure::diagnostics(format!("{}: {error}; {inputs}", file.display()))
        })?;
        (extracted.bytes, Some(extracted.stats))
    };
    let data = sclbench_hmi::parse(&bytes)
        .map_err(|error| Failure::diagnostics(format!("{}: {error}", file.display())))?;
    Ok(PanelFile {
        bytes,
        data,
        extraction,
    })
}

pub(super) fn read(file: &Path) -> Result<Vec<u8>, Failure> {
    fs::read(file)
        .map_err(|error| Failure::input(format!("cannot read {}: {error}", file.display())))
}
