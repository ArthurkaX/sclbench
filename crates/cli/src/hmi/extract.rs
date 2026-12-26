use crate::exit::Failure;
use sclbench_hmi::{MAGIC, Pdata, psb};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

pub fn run(file: &Path, out: &Path) -> Result<(), Failure> {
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

pub(super) fn read_panel(file: &Path) -> Result<PanelFile, Failure> {
    let input = read(file)?;
    let extension = file
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if extension == "hmi" {
        return Err(Failure::diagnostics(format!(
            "{}: a WinCC flexible .hmi project database (HmiEs) is not supported; only a compiled PDATA.FWX (.fwx), a supported OP277 ProSave .psb backup, or a .sclb with kept panels is read",
            file.display()
        )));
    }
    let (bytes, extraction) = if input.starts_with(&MAGIC) {
        (input, None)
    } else {
        let extracted = psb::extract(&input).map_err(|error| {
            let inputs = match extension.as_str() {
                "psb" => "not a supported OP277 ProSave .psb backup (other panel types and ProSave formats are not supported); only a PDATA.FWX (.fwx), a supported OP277 ProSave .psb backup, or a .sclb with kept panels is read",
                _ => "accepted inputs are a PDATA.FWX (.fwx), a supported OP277 ProSave .psb backup, or a .sclb with kept panels; a WinCC flexible .hmi project database is not supported",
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

fn read(file: &Path) -> Result<Vec<u8>, Failure> {
    fs::read(file)
        .map_err(|error| Failure::input(format!("cannot read {}: {error}", file.display())))
}
