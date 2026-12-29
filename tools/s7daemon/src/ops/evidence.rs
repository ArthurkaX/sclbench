//! Project evidence operations: the HMI panel backups kept in the project's `.sclb`, read
//! from `sclbench hmi list --json`, added one file at a time with `sclbench hmi add --json`,
//! exported beside the `.sclb`, and the optional `.sclb` of a sync folder (row N of the
//! evidence page): `sclbench import --step7` makes it, then `sclb =` goes into `s7sync.ini`
//! through the Settings code.

use crate::desktop::evidence::{
    AddLine, AddOutcome, DocKept, EvidenceLists, ExtraOutcome, IoKept, Kept, ResultLine,
    export_dir, new_sclb_path, offline_spec, panel_name,
};
use crate::ops::sclbench_exe::{Ran, Sclbench};
use crate::sync::{SyncDir, same_path};
use std::path::{Path, PathBuf};

fn reason(ran: &Ran, what: &str) -> String {
    let line = ran
        .stderr
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.trim().to_string());
    match line {
        Some(line) => line,
        None => match ran.code {
            Some(code) => format!("sclbench {what} ended with {code}"),
            None => format!("sclbench {what} was stopped"),
        },
    }
}

/// `sclbench hmi list --json`: the panels kept in `sclb`.
pub fn list(exe: &Path, sclb: &str) -> Result<Vec<Kept>, String> {
    let ran = Sclbench {
        exe: exe.to_path_buf(),
    }
    .run(&["hmi", "list", "--json", sclb])?;
    if ran.code != Some(0) {
        return Err(reason(&ran, "hmi list"));
    }
    let value: serde_json::Value = serde_json::from_str(ran.stdout.trim())
        .map_err(|e| format!("sclbench hmi list: its JSON: {e}"))?;
    let list = value
        .get("panels")
        .and_then(serde_json::Value::as_array)
        .ok_or("sclbench hmi list: no panels list in its JSON")?;
    Ok(list
        .iter()
        .map(|panel| Kept {
            name: panel
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string(),
            device: panel
                .get("device")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string(),
            date: panel
                .get("imported_at")
                .and_then(serde_json::Value::as_str)
                .map(|at| at.split('T').next().unwrap_or(at).to_string())
                .unwrap_or_default(),
        })
        .collect())
}

/// One file to `sclbench hmi add --json NAME`; `Err` is sclbench's own reason (or why it could
/// not run at all).
fn add_one(exe: &Path, sclb: &str, file: &Path, name: &str) -> Result<AddLine, String> {
    let file_text = file.to_string_lossy().into_owned();
    let ran = Sclbench {
        exe: exe.to_path_buf(),
    }
    .run(&["hmi", "add", "--json", sclb, &file_text, "--name", name])?;
    let why = reason(&ran, "hmi add");
    if ran.code != Some(0) {
        return Err(why);
    }
    let value: serde_json::Value = serde_json::from_str(ran.stdout.trim())
        .map_err(|e| format!("sclbench hmi add: its JSON: {e}"))?;
    let added = value
        .get("panels")
        .and_then(serde_json::Value::as_array)
        .and_then(|a| a.first())
        .ok_or("sclbench hmi add: no panel in its JSON")?;
    let field = |key: &str| added.get(key).and_then(serde_json::Value::as_str);
    let count = |key: &str| {
        added
            .get(key)
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0) as usize
    };
    Ok(AddLine::Kept {
        replaced: field("action") == Some("replaced"),
        name: field("name").unwrap_or(name).to_string(),
        format: field("format").unwrap_or_default().to_string(),
        device: field("device").unwrap_or_default().to_string(),
        tags: count("tags"),
        connections: count("connections"),
    })
}

/// Whether sclbench refused because the name is kept already.
fn kept_already(why: &str) -> bool {
    let why = why.to_ascii_lowercase();
    why.contains("holds an hmi panel named") || why.contains("holds an hmi project database named")
}

/// Adds `files` one by one, each with its own `sclbench hmi add --json`, so that one bad file
/// does not stop the others; after any add the export beside the `.sclb` is made or refreshed.
pub fn add_and_refresh(exe: &Path, sclb: &str, files: &[PathBuf]) -> AddOutcome {
    let mut out = AddOutcome::default();
    for file in files {
        let Some(name) = panel_name(file) else {
            out.lines.push(AddLine::Refused {
                name: file.display().to_string(),
                reason: "no panel name from its path".into(),
            });
            continue;
        };
        match add_one(exe, sclb, file, &name) {
            Ok(line) => {
                out.added = true;
                out.lines.push(line);
            }
            Err(why) if kept_already(&why) => out.lines.push(AddLine::Refused {
                name,
                reason: "kept already, not replaced".into(),
            }),
            Err(why) => out.lines.push(AddLine::Refused { name, reason: why }),
        }
    }
    if out.added {
        let sclbench = Sclbench {
            exe: exe.to_path_buf(),
        };
        match sclbench.run(&["export", sclb]) {
            Ok(ran) if ran.code == Some(0) => {}
            Ok(ran) => out.export_error = Some(reason(&ran, "export")),
            Err(why) => out.export_error = Some(why),
        }
    }
    match list(exe, sclb) {
        Ok(panels) => out.panels = Some(panels),
        Err(why) => out.list_error = Some(why),
    }
    out
}

/// The IO lists and documents kept in `sclb`, read from `status --json`.
fn list_meta(exe: &Path, sclb: &str) -> Result<(Vec<IoKept>, Vec<DocKept>), String> {
    let ran = Sclbench {
        exe: exe.to_path_buf(),
    }
    .run(&["status", "--json", sclb])?;
    if ran.code != Some(0) {
        return Err(reason(&ran, "status"));
    }
    let value: serde_json::Value = serde_json::from_str(ran.stdout.trim())
        .map_err(|e| format!("sclbench status: its JSON: {e}"))?;
    let originals = value
        .get("originals")
        .and_then(serde_json::Value::as_array)
        .ok_or("sclbench status: no originals list in its JSON")?;
    let mut io_lists = Vec::new();
    for original in originals {
        if original.get("kind").and_then(serde_json::Value::as_str) != Some("io-list") {
            continue;
        }
        let name = original
            .get("name")
            .and_then(serde_json::Value::as_str)
            .or_else(|| {
                original
                    .get("from")
                    .and_then(serde_json::Value::as_str)
                    .and_then(|from| from.rsplit(['/', '\\']).next())
            })
            .unwrap_or("IO list")
            .to_string();
        let bytes = original
            .get("bytes")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0) as usize;
        let date = original
            .get("at")
            .and_then(serde_json::Value::as_str)
            .map(|at| at.split('T').next().unwrap_or(at).to_string())
            .unwrap_or_default();
        io_lists.push(IoKept { name, bytes, date });
    }
    let documents = value
        .get("documents")
        .and_then(serde_json::Value::as_array)
        .map(|docs| {
            docs.iter()
                .map(|doc| DocKept {
                    name: doc
                        .get("name")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    bytes: doc
                        .get("bytes")
                        .and_then(serde_json::Value::as_u64)
                        .unwrap_or(0) as usize,
                    encoding: doc
                        .get("encoding")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    lines: doc
                        .get("lines")
                        .and_then(serde_json::Value::as_u64)
                        .unwrap_or(0) as usize,
                })
                .collect()
        })
        .unwrap_or_default();
    Ok((io_lists, documents))
}

/// Everything the evidence page lists for `sclb`.
pub fn load(exe: &Path, sclb: &str) -> Result<EvidenceLists, String> {
    let panels = list(exe, sclb)?;
    let (io_lists, documents) = list_meta(exe, sclb)?;
    Ok(EvidenceLists {
        panels,
        io_lists,
        documents,
    })
}

fn refresh_export(exe: &Path, sclb: &str, out: &mut ExtraOutcome) {
    match (Sclbench {
        exe: exe.to_path_buf(),
    })
    .run(&["export", sclb])
    {
        Ok(ran) if ran.code == Some(0) => {}
        Ok(ran) => out.export_error = Some(reason(&ran, "export")),
        Err(why) => out.export_error = Some(why),
    }
}

fn finish_extra(exe: &Path, sclb: &str, mut out: ExtraOutcome) -> ExtraOutcome {
    // `io import`, `docs add` and `names-from` refresh a remembered export folder themselves
    // (`project::export::follow`); only the export beside the `.sclb` is made when none is there.
    if out.changed && !Path::new(&export_dir(sclb)).exists() {
        refresh_export(exe, sclb, &mut out);
    }
    match load(exe, sclb) {
        Ok(lists) => out.lists = Some(lists),
        Err(why) => out.list_error = Some(why),
    }
    out
}

fn file_label(file: &Path) -> String {
    file.file_name()
        .map(|n| n.to_string_lossy().trim().to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| file.display().to_string())
}

fn json_count(value: &serde_json::Value, key: &str) -> usize {
    value
        .get(key)
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as usize
}

/// A refused `io import --json`: its list of `{row, column, reason}` becomes the first
/// errors and their count.
fn refusal_text(ran: &Ran) -> Option<String> {
    let value: Vec<serde_json::Value> = serde_json::from_str(ran.stdout.trim()).ok()?;
    if value.is_empty() {
        return None;
    }
    let errors: Vec<String> = value
        .iter()
        .take(3)
        .map(|item| {
            let row = item
                .get("row")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            let column = item
                .get("column")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("header");
            let why = item
                .get("reason")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("refused");
            format!("row {row}: {column}: {why}")
        })
        .collect();
    let mut text = format!(
        "refused, {} error{}: {}",
        value.len(),
        if value.len() == 1 { "" } else { "s" },
        errors.join("; ")
    );
    if value.len() > 3 {
        text += &format!("; and {} more", value.len() - 3);
    }
    Some(text)
}

/// What `io import --json` counted, in words: the rows and the names proposed always, the
/// rest when there are any.
fn io_counts(value: &serde_json::Value) -> String {
    let counts = value.get("counts").cloned().unwrap_or_default();
    let of = |key: &str| json_count(&counts, key);
    let mut text = format!(
        "{} rows, {} names proposed",
        json_count(value, "rows"),
        of("proposed")
    );
    let others = [
        (of("already"), "named so already"),
        (of("descriptions"), "add a description"),
        (of("blank"), "not filled in"),
        (of("name_needed"), "need a name by hand"),
        (of("conflicts"), "in conflict with another name"),
        (of("duplicates"), "a second row for one address"),
        (of("skipped"), "without an address read"),
        (of("truncated"), "with the comment cut to 80 characters"),
        (json_count(value, "blocks_left_out"), "of blocks left out"),
    ];
    for (n, words) in others.into_iter().filter(|(n, _)| *n > 0) {
        text += &format!(", {n} {words}");
    }
    text
}

/// Imports each IO list with its own `sclbench io import --json`, so one bad file does not
/// stop the others, then refreshes the export and reads the lists again.
pub fn io_add_and_refresh(exe: &Path, sclb: &str, files: &[PathBuf]) -> ExtraOutcome {
    let mut out = ExtraOutcome::default();
    for file in files {
        let label = file_label(file);
        let file_text = file.to_string_lossy().into_owned();
        let ran = match (Sclbench {
            exe: exe.to_path_buf(),
        })
        .run(&["io", "import", sclb, &file_text, "--json"])
        {
            Ok(ran) => ran,
            Err(why) => {
                out.lines.push(ResultLine::warn(format!("{label}: {why}")));
                continue;
            }
        };
        if ran.code != Some(0) {
            let text = refusal_text(&ran).unwrap_or_else(|| reason(&ran, "io import"));
            out.lines.push(ResultLine::warn(format!("{label}: {text}")));
            continue;
        }
        let value: serde_json::Value = match serde_json::from_str(ran.stdout.trim()) {
            Ok(value) => value,
            Err(e) => {
                out.lines.push(ResultLine::warn(format!(
                    "{label}: sclbench io import: its JSON: {e}"
                )));
                continue;
            }
        };
        out.lines
            .push(ResultLine::info(format!("{label}: {}", io_counts(&value))));
        out.changed = true;
    }
    finish_extra(exe, sclb, out)
}

/// Adds each document with its own `sclbench docs add --json`, so one bad file does not stop
/// the others, then refreshes the export and reads the lists again.
pub fn documents_add_and_refresh(exe: &Path, sclb: &str, files: &[PathBuf]) -> ExtraOutcome {
    let mut out = ExtraOutcome::default();
    for file in files {
        let label = file_label(file);
        let file_text = file.to_string_lossy().into_owned();
        let ran = match (Sclbench {
            exe: exe.to_path_buf(),
        })
        .run(&["docs", sclb, "add", &file_text, "--json"])
        {
            Ok(ran) => ran,
            Err(why) => {
                out.lines.push(ResultLine::warn(format!("{label}: {why}")));
                continue;
            }
        };
        let parsed = (!ran.stdout.trim().is_empty())
            .then(|| serde_json::from_str::<serde_json::Value>(ran.stdout.trim()));
        let value = match parsed {
            Some(Ok(value)) => Some(value),
            Some(Err(e)) if ran.code == Some(0) => {
                out.lines.push(ResultLine::warn(format!(
                    "{label}: sclbench docs add: its JSON: {e}"
                )));
                continue;
            }
            _ => None,
        };
        let line = value
            .as_ref()
            .and_then(|v| v.get("lines"))
            .and_then(serde_json::Value::as_array)
            .and_then(|a| a.first())
            .cloned();
        let Some(line) = line else {
            let why = match ran.code {
                Some(0) => "sclbench docs add: no lines in its JSON".to_string(),
                _ => reason(&ran, "docs add"),
            };
            out.lines.push(ResultLine::warn(format!("{label}: {why}")));
            continue;
        };
        let name = line
            .get("name")
            .and_then(serde_json::Value::as_str)
            .filter(|n| !n.is_empty())
            .unwrap_or(&label)
            .to_string();
        let action = line
            .get("action")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let detail = line
            .get("detail")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        match action {
            "refused" => {
                let text = if detail.is_empty() {
                    name
                } else if detail.contains(&name) {
                    detail.to_string()
                } else {
                    format!("{name}: {detail}")
                };
                out.lines.push(ResultLine::warn(text));
            }
            "already" => {
                out.lines
                    .push(ResultLine::info(format!("{name}: already kept")));
            }
            "kept" | "replaced" => {
                let encoding = line
                    .get("encoding")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default();
                let lines = json_count(&line, "lines");
                let bytes = json_count(&line, "bytes");
                out.lines.push(ResultLine::info(format!(
                    "{name}: {action} ({encoding}, {lines} lines, {bytes} bytes)"
                )));
                out.changed = true;
            }
            _ => {
                out.lines.push(ResultLine::info(if detail.is_empty() {
                    format!("{name}: {action}")
                } else {
                    format!("{name}: {action} ({detail})")
                }));
            }
        }
    }
    finish_extra(exe, sclb, out)
}

/// Proposes names from an offline project with `sclbench names-from --json`; nothing is
/// accepted, and the export is refreshed when names were proposed.
pub fn offline_names_and_refresh(exe: &Path, sclb: &str, offline: &Path) -> ExtraOutcome {
    let mut out = ExtraOutcome::default();
    let label = file_label(offline);
    let spec = offline_spec(offline);
    let ran = match (Sclbench {
        exe: exe.to_path_buf(),
    })
    .run(&["names-from", sclb, &spec, "--json"])
    {
        Ok(ran) => ran,
        Err(why) => {
            out.lines.push(ResultLine::warn(format!("{label}: {why}")));
            return finish_extra(exe, sclb, out);
        }
    };
    if ran.code != Some(0) {
        out.lines.push(ResultLine::warn(format!(
            "{label}: {}",
            reason(&ran, "names-from")
        )));
        return finish_extra(exe, sclb, out);
    }
    let value: serde_json::Value = match serde_json::from_str(ran.stdout.trim()) {
        Ok(value) => value,
        Err(e) => {
            out.lines.push(ResultLine::warn(format!(
                "{label}: sclbench names-from: its JSON: {e}"
            )));
            return finish_extra(exe, sclb, out);
        }
    };
    let counts = value.get("counts").cloned().unwrap_or_default();
    let proposed = json_count(&counts, "proposed");
    let blocks = json_count(&counts, "blocks");
    let already = json_count(&counts, "already");
    let refused = json_count(&counts, "refused");
    let skipped = json_count(&counts, "skipped");
    let text = format!(
        "{label}: {proposed} names proposed in {blocks} blocks, {already} already, {refused} refused, {skipped} blocks not read"
    );
    if refused > 0 || skipped > 0 {
        out.lines.push(ResultLine::warn(text));
    } else {
        out.lines.push(ResultLine::info(text));
    }
    out.changed = proposed > 0;
    finish_extra(exe, sclb, out)
}

/// What row N found for the project's `.sclb` path: create it, or offer to link the existing
/// one after checking that it holds this project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prepare {
    Create { path: String },
    Link { path: String },
}

/// Whether the existing `.sclb` holds this project's original.
enum Holds {
    This,
    Other(String),
}

fn holds(exe: &Path, sclb: &str, project: &str) -> Result<Holds, String> {
    let ran = Sclbench {
        exe: exe.to_path_buf(),
    }
    .run(&["status", sclb, "--json", "--paths"])?;
    if ran.code != Some(0) {
        return Err(reason(&ran, "status"));
    }
    let value: serde_json::Value = serde_json::from_str(ran.stdout.trim())
        .map_err(|e| format!("sclbench status: its JSON: {e}"))?;
    let originals = value
        .get("originals")
        .and_then(serde_json::Value::as_array)
        .ok_or("sclbench status: no originals in its JSON")?;
    let mut other = None;
    for original in originals {
        if original.get("kind").and_then(serde_json::Value::as_str) != Some("step7-project") {
            continue;
        }
        let from = original
            .get("from")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        if same_path(from, project) {
            return Ok(Holds::This);
        }
        if other.is_none() && !from.is_empty() {
            other = Some(from.to_string());
        }
    }
    Ok(Holds::Other(
        other.unwrap_or_else(|| "no STEP 7 project original".into()),
    ))
}

/// Row N's check before asking: the path is free (create it), or exists and holds this project
/// (offer to link it); an existing file of another project or one that cannot be read is said.
pub fn prepare_sclb(exe: &Path, project: &str) -> Result<Prepare, String> {
    let path = new_sclb_path(project).ok_or("the window title gave no project folder")?;
    if !Path::new(&path).exists() {
        return Ok(Prepare::Create { path });
    }
    match holds(exe, &path, project)
        .map_err(|why| format!("{path} exists and cannot be checked for this project: {why}"))?
    {
        Holds::This => Ok(Prepare::Link { path }),
        Holds::Other(from) => Err(format!(
            "{path} exists and holds another project ({from}); not replaced"
        )),
    }
}

/// Writes `sclb = <sclb>` into the sync folder's `s7sync.ini`, through the existing Settings
/// code, keeping the rest of the file.
pub fn link_sclb(sclb: &str, sync: &str) -> Result<(), String> {
    std::fs::create_dir_all(sync).map_err(|e| format!("{sync}: {e}"))?;
    let dir = SyncDir::new(Path::new(sync), "");
    let mut settings = dir.settings();
    settings.sclb = Some(sclb.to_string());
    dir.save_settings(&settings)
}

/// SQLite's sidecars of a `.sclb`; removed with the file this call made, never someone else's.
fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// Removes a file this call made and SQLite's sidecars of it.
fn remove_db(path: &Path) {
    let _ = std::fs::remove_file(path);
    for suffix in ["-wal", "-shm", "-journal"] {
        let _ = std::fs::remove_file(sidecar(path, suffix));
    }
}

/// A fresh temporary name beside `target` (same folder, so the final hard link stays on one
/// filesystem).
fn fresh_temp(target: &Path) -> PathBuf {
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "project.sclb".into());
    for n in 0..1000u32 {
        let candidate = parent.join(format!(".{name}.new-{}-{n}", std::process::id()));
        if !candidate.exists() {
            return candidate;
        }
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    parent.join(format!(".{name}.new-{}-{nanos}", std::process::id()))
}

/// Moves one file to a name that must still be free: on Unix a hard link fails if the target
/// exists, on Windows `MoveFileExW` without `MOVEFILE_REPLACE_EXISTING` does.
#[cfg(not(windows))]
fn place_file(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::hard_link(from, to)?;
    if let Err(e) = std::fs::remove_file(from) {
        let _ = std::fs::remove_file(to);
        return Err(e);
    }
    Ok(())
}

#[cfg(windows)]
fn place_file(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
    let wide = |p: &Path| {
        p.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let (from, to) = (wide(from), wide(to));
    let ok = unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) };
    if ok != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// Puts `temp` in place as `target` only when `target` is still absent, so a file that appeared
/// meanwhile is never replaced. Sidecars follow, if any.
fn place_new(temp: &Path, target: &Path) -> std::io::Result<()> {
    place_file(temp, target)?;
    for suffix in ["-wal", "-shm", "-journal"] {
        let from = sidecar(temp, suffix);
        if !from.exists() {
            continue;
        }
        let to = sidecar(target, suffix);
        if let Err(e) = place_file(&from, &to) {
            remove_db(target);
            return Err(e);
        }
    }
    Ok(())
}

/// Row N's action once confirmed: `sclbench import --step7 <project> <temp>` makes the `.sclb`
/// beside the target under a fresh temporary name, then it is put in place only while the target
/// is still absent; `sclb =` goes into `s7sync.ini`. A failure leaves neither a half-made file
/// nor a link, and never removes a file this call did not make.
pub fn create_sclb(exe: &Path, project: &str, sync: &str) -> Result<String, String> {
    let target = new_sclb_path(project).ok_or("the window title gave no project folder")?;
    let target_path = Path::new(&target);
    if target_path.exists() {
        return Err(format!("{target} exists; not replaced"));
    }
    let temp = fresh_temp(target_path);
    let temp_text = temp.to_string_lossy().into_owned();
    let ran = match (Sclbench {
        exe: exe.to_path_buf(),
    })
    .run(&["import", "--step7", project, &temp_text])
    {
        Ok(ran) => ran,
        Err(why) => {
            remove_db(&temp);
            return Err(why);
        }
    };
    if ran.code != Some(0) {
        remove_db(&temp);
        return Err(reason(&ran, "import"));
    }
    if let Err(e) = place_new(&temp, target_path) {
        remove_db(&temp);
        return Err(match e.kind() {
            std::io::ErrorKind::AlreadyExists => format!("{target} exists; not replaced"),
            _ => format!("{target} not put in place: {e}"),
        });
    }
    if let Err(why) = link_sclb(&target, sync) {
        remove_db(target_path);
        return Err(why);
    }
    Ok(target)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("s7daemon-evidence-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A fake sclbench that answers `hmi list --json`, `hmi add --json` (refusing names in
    /// `present` or files named `bad*`), `export`, `status --json --paths` (from `status.json`)
    /// and `import --step7` (making a partial file then failing when `import_fail` exists).
    fn fake(dir: &Path) -> PathBuf {
        let exe = dir.join("sclbench");
        let script = format!(
            r##"#!/bin/sh
echo "$@" >> "{dir}/log"
if [ "$1" = hmi ] && [ "$2" = list ]; then
  cat "{dir}/list.json" 2>/dev/null || echo '{{"panels":[],"count":0}}'
  exit 0
fi
if [ "$1" = hmi ] && [ "$2" = add ]; then
  shift 2
  json=no; name=""; file=""; project=""
  while [ $# -gt 0 ]; do
    case "$1" in
      --json) json=yes; shift;;
      --name) name="$2"; shift 2;;
      *) if [ -z "$project" ]; then project="$1"; else file="$1"; fi; shift;;
    esac
  done
  case "$file" in
    *bad*) echo "not a WinCC flexible PDATA.FWX file" >&2; exit 1;;
  esac
  if grep -qx "$name" "{dir}/present" 2>/dev/null; then
    echo "the project holds an HMI panel named $name already; \`--replace\` keeps this file in its place" >&2
    exit 1
  fi
  echo "$file" > "{dir}/added"
  printf '{{"kept":1,"replaced":0,"panels":[{{"action":"kept","name":"%s","format":"hmi-panel","device":"PanelOne","tags":5,"connections":2}}],"notice":"x"}}\n' "$name"
  exit 0
fi
if [ "$1" = export ]; then
  test -e "{dir}/export_fail" && {{ echo "disk full" >&2; exit 1; }}
  touch "{dir}/exported"
  exit 0
fi
if [ "$1" = status ]; then
  cat "{dir}/status.json" 2>/dev/null || echo '{{"originals":[],"documents":[]}}'
  exit 0
fi
if [ "$1" = io ] && [ "$2" = import ]; then
  file="$4"
  case "$file" in
    *bad*) printf '[{{"row":3,"column":"Address","reason":"bad address"}},{{"row":4,"column":"Type","reason":"wrong width"}},{{"row":5,"column":"Device","reason":"text only"}},{{"row":6,"column":"Address","reason":"twice"}}]\n'; exit 1;;
  esac
  name=$(basename "$file")
  if grep -qx "$file" "{dir}/io_present" 2>/dev/null; then
    printf '{{"file":"%s","rows":3,"counts":{{"proposed":0,"already":3,"name_needed":0,"blank":0,"conflicts":0,"duplicates":0,"skipped":0,"truncated":0}},"blocks_left_out":0}}\n' "$name"
  else
    echo "$file" >> "{dir}/io_present"
    printf '{{"file":"%s","rows":3,"counts":{{"proposed":2,"already":1,"name_needed":0,"blank":0,"conflicts":0,"duplicates":0,"skipped":0,"truncated":0}},"blocks_left_out":0}}\n' "$name"
  fi
  exit 0
fi
if [ "$1" = docs ] && [ "$3" = add ]; then
  file="$4"
  name=$(basename "$file")
  case "$file" in
    *bad*) printf '{{"added":0,"replaced":0,"already":0,"refused":1,"lines":[{{"file":"%s","name":"%s","action":"refused","detail":"%s: not a text file. convert it","bytes":0,"encoding":"","lines":0}}]}}\n' "$file" "$name" "$name"; exit 1;;
  esac
  if grep -qx "$name" "{dir}/docs_present" 2>/dev/null; then
    printf '{{"added":0,"replaced":0,"already":1,"refused":0,"lines":[{{"file":"%s","name":"%s","action":"already","detail":"#1","bytes":12,"encoding":"utf-8","lines":2}}]}}\n' "$file" "$name"
  else
    echo "$name" >> "{dir}/docs_present"
    printf '{{"added":1,"replaced":0,"already":0,"refused":0,"lines":[{{"file":"%s","name":"%s","action":"kept","detail":"#1","bytes":12,"encoding":"utf-8","lines":2}}]}}\n' "$file" "$name"
  fi
  exit 0
fi
if [ "$1" = names-from ]; then
  offline="$3"
  case "$offline" in
    *bad*) echo "no offline project here" >&2; exit 1;;
  esac
  printf '{{"dry_run":false,"names":4,"counts":{{"blocks":2,"proposed":4,"already":0,"refused":0,"skipped":0}},"blocks":[]}}\n'
  exit 0
fi
if [ "$1" = import ]; then
  # import --step7 PROJECT TARGET
  echo "partial" > "$4"
  if [ -e "{dir}/appear" ]; then
    echo "user copy" > "$(dirname "$4")/$(basename "$3").sclb"
  fi
  if [ -e "{dir}/import_fail" ]; then
    touch "$4-wal" "$4-shm" "$4-journal"
    echo "STEP 7 not running" >&2
    exit 1
  fi
  mkdir -p "{dir}/sync"
  exit 0
fi
exit 1
"##,
            dir = dir.display()
        );
        crate::util::test_script::write_script(&exe, &script);
        let _ = std::fs::remove_file(dir.join("log"));
        exe
    }

    #[test]
    fn list_reads_panels_and_dates() {
        let dir = tmp("list");
        let exe = fake(&dir);
        std::fs::write(
            dir.join("list.json"),
            r#"{"panels":[{"name":"line1","device":"PanelOne","imported_at":"2026-12-19T10:00:00Z","connections":["A"]}],"count":1}"#,
        )
        .unwrap();
        let panels = list(&exe, r"D:\S7\plant.sclb").unwrap();
        assert_eq!(
            panels,
            [Kept {
                name: "line1".into(),
                device: "PanelOne".into(),
                date: "2026-12-19".into()
            }]
        );
    }

    #[test]
    fn several_files_one_bad_and_a_kept_name() {
        let dir = tmp("add");
        let exe = fake(&dir);
        std::fs::write(dir.join("present"), "existing\n").unwrap();
        std::fs::write(dir.join("list.json"), r#"{"panels":[],"count":0}"#).unwrap();
        let files = vec![
            dir.join("good.psb"),
            dir.join("bad.psb"),
            dir.join("existing.psb"),
        ];
        let out = add_and_refresh(&exe, r"D:\S7\plant.sclb", &files);
        assert_eq!(out.lines.len(), 3, "{out:?}");
        assert_eq!(
            out.lines[0],
            AddLine::Kept {
                replaced: false,
                name: "good".into(),
                format: "hmi-panel".into(),
                device: "PanelOne".into(),
                tags: 5,
                connections: 2
            }
        );
        assert_eq!(
            out.lines[1],
            AddLine::Refused {
                name: "bad".into(),
                reason: "not a WinCC flexible PDATA.FWX file".into()
            }
        );
        assert_eq!(
            out.lines[2],
            AddLine::Refused {
                name: "existing".into(),
                reason: "kept already, not replaced".into()
            }
        );
        assert!(out.added);
        assert_eq!(out.export_error, None);
        let log = std::fs::read_to_string(dir.join("log")).unwrap();
        // three adds, each its own call, then one export
        assert_eq!(
            log.lines().filter(|l| l.starts_with("hmi add")).count(),
            3,
            "{log}"
        );
        assert_eq!(
            log.lines()
                .filter(|l| *l == "export D:\\S7\\plant.sclb")
                .count(),
            1,
            "{log}"
        );
        assert!(out.lines[0].text().contains("good"));
        assert!(out.lines[0].text().contains("PanelOne"));
        assert!(out.lines[0].text().contains("5 tags"));
        assert!(out.lines[0].text().contains("2 connections"));
    }

    #[test]
    fn failed_export_is_said_and_panels_stay() {
        let dir = tmp("export-fail");
        let exe = fake(&dir);
        std::fs::write(dir.join("export_fail"), "").unwrap();
        std::fs::write(
            dir.join("list.json"),
            r#"{"panels":[{"name":"good","device":"PanelOne","imported_at":"2026-12-19T10:00:00Z"}],"count":1}"#,
        )
        .unwrap();
        let out = add_and_refresh(&exe, r"D:\S7\plant.sclb", &[dir.join("good.psb")]);
        assert!(out.added);
        assert_eq!(out.export_error.as_deref(), Some("disk full"));
        assert_eq!(out.panels.as_ref().map(Vec::len), Some(1));
    }

    #[test]
    fn hmi_project_list_and_add_parse_as_kept() {
        let dir = tmp("hmi-project");
        let exe = fake(&dir);
        std::fs::write(
            dir.join("list.json"),
            r#"{"panels":[{"name":"PROJECT_1.hmi","format":"hmi-project","device":"WinCC flexible .hmi project database","tags":4,"alarms":2,"text_lists":1,"imported_at":"2026-12-19T10:00:00Z"}],"count":1}"#,
        )
        .unwrap();
        let panels = list(&exe, r"D:\S7\plant.sclb").unwrap();
        assert_eq!(
            panels,
            [Kept {
                name: "PROJECT_1.hmi".into(),
                device: "WinCC flexible .hmi project database".into(),
                date: "2026-12-19".into()
            }]
        );
        // The fake add answer does not carry format hmi-project; a real one does.
        let added = add_one(
            &exe,
            r"D:\S7\plant.sclb",
            Path::new("PROJECT_1.hmi"),
            "PROJECT_1",
        )
        .unwrap();
        assert_eq!(
            added,
            AddLine::Kept {
                replaced: false,
                name: "PROJECT_1".into(),
                format: "hmi-panel".into(),
                device: "PanelOne".into(),
                tags: 5,
                connections: 2
            }
        );
        assert_eq!(
            AddLine::Kept {
                replaced: false,
                name: "P".into(),
                format: "hmi-project".into(),
                device: "WinCC flexible .hmi project database".into(),
                tags: 7,
                connections: 0
            }
            .text(),
            "P · WinCC flexible .hmi project database · 7 tags"
        );
        assert!(crate::desktop::evidence::FILTER.contains("*.hmi"));
    }

    #[test]
    fn prepare_create_link_other_and_failure_leaves_nothing() {
        let dir = tmp("prepare");
        let exe = fake(&dir);
        // free path: create
        let sync = dir.join("sync");
        // use a local project path for the real filesystem checks
        let local_project = dir.join("plant");
        std::fs::create_dir_all(&local_project).unwrap();
        let local = local_project.to_string_lossy().into_owned();
        assert_eq!(
            prepare_sclb(&exe, &local).unwrap(),
            Prepare::Create {
                path: new_sclb_path(&local).unwrap()
            }
        );
        // existing sclb of another project: not replaced, no link
        std::fs::write(new_sclb_path(&local).unwrap(), "sqlite").unwrap();
        std::fs::write(
            dir.join("status.json"),
            r#"{"originals":[{"kind":"step7-project","from":"D:\\other\\plant"}]}"#,
        )
        .unwrap();
        let err = prepare_sclb(&exe, &local).unwrap_err();
        assert!(err.contains("exists and holds another project"), "{err}");
        // existing sclb of this project: offer to link
        std::fs::write(
            dir.join("status.json"),
            format!(
                r#"{{"originals":[{{"kind":"step7-project","from":{}}}]}}"#,
                serde_json::json!(local.replace('/', "\\"))
            ),
        )
        .unwrap();
        assert_eq!(
            prepare_sclb(&exe, &local).unwrap(),
            Prepare::Link {
                path: new_sclb_path(&local).unwrap()
            }
        );
        // import failure removes the half-made file and leaves no link
        let _ = std::fs::remove_file(new_sclb_path(&local).unwrap());
        std::fs::write(dir.join("import_fail"), "").unwrap();
        let sync_text = sync.to_string_lossy().into_owned();
        let err = create_sclb(&exe, &local, &sync_text).unwrap_err();
        assert!(err.contains("STEP 7 not running"), "{err}");
        assert!(!Path::new(&new_sclb_path(&local).unwrap()).exists());
        assert!(!sync.join("s7sync.ini").exists());
        assert!(
            no_temp_files(&dir),
            "temporary files left: {:?}",
            entries(&dir)
        );
    }

    fn entries(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    }

    fn no_temp_files(dir: &Path) -> bool {
        entries(dir)
            .iter()
            .all(|name| !name.contains(".plant.sclb.new-"))
    }

    #[test]
    fn create_never_deletes_a_file_that_appeared_meanwhile() {
        let dir = tmp("appeared");
        let exe = fake(&dir);
        let local_project = dir.join("plant");
        std::fs::create_dir_all(&local_project).unwrap();
        let local = local_project.to_string_lossy().into_owned();
        let sync = dir.join("plant-s7sync");
        let target = PathBuf::from(new_sclb_path(&local).unwrap());
        std::fs::write(dir.join("appear"), "").unwrap();
        let err = create_sclb(&exe, &local, sync.to_str().unwrap()).unwrap_err();
        assert!(err.contains("exists; not replaced"), "{err}");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "user copy\n");
        assert!(!sync.join("s7sync.ini").exists());
        assert!(
            no_temp_files(&dir),
            "temporary files left: {:?}",
            entries(&dir)
        );
    }

    #[test]
    fn create_links_into_s7sync_ini_keeping_the_rest() {
        let dir = tmp("create");
        let exe = fake(&dir);
        let local_project = dir.join("plant");
        std::fs::create_dir_all(&local_project).unwrap();
        let local = local_project.to_string_lossy().into_owned();
        let sync = dir.join("plant-s7sync");
        std::fs::create_dir_all(&sync).unwrap();
        std::fs::write(
            sync.join("s7sync.ini"),
            "project = D:\\S7\\plant\nprogram.S7 Program = S7 Program | CPU314\n",
        )
        .unwrap();
        let target = create_sclb(&exe, &local, sync.to_str().unwrap()).unwrap();
        assert_eq!(target, new_sclb_path(&local).unwrap());
        let settings = SyncDir::new(&sync, "").settings();
        assert_eq!(settings.sclb.as_deref(), Some(target.as_str()));
        assert_eq!(settings.project, r"D:\S7\plant");
        assert_eq!(settings.programs.len(), 1);
        let log = std::fs::read_to_string(dir.join("log")).unwrap();
        let import = log
            .lines()
            .find(|l| l.starts_with("import --step7 "))
            .unwrap();
        assert!(import.contains(".new-"), "{import}");
        assert!(!import.ends_with(&target), "{import}");
        assert!(
            no_temp_files(&dir),
            "temporary files left: {:?}",
            entries(&dir)
        );
    }

    #[test]
    fn load_reads_io_lists_documents_and_panels() {
        let dir = tmp("load");
        let exe = fake(&dir);
        std::fs::write(
            dir.join("list.json"),
            r#"{"panels":[{"name":"line1","device":"PanelOne","imported_at":"2026-12-19T10:00:00Z"}],"count":1}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("status.json"),
            r#"{"originals":[{"kind":"step7-project","at":"2026-12-18T10:00:00Z","files":3,"bytes":100},{"kind":"io-list","name":"io.csv","at":"2026-12-19T11:00:00Z","files":1,"bytes":123}],"documents":[{"name":"manual.txt","bytes":90,"encoding":"utf-8","lines":3}]}"#,
        )
        .unwrap();
        let lists = load(&exe, r"D:\S7\plant.sclb").unwrap();
        assert_eq!(lists.panels.len(), 1);
        assert_eq!(
            lists.io_lists,
            [IoKept {
                name: "io.csv".into(),
                bytes: 123,
                date: "2026-12-19".into()
            }]
        );
        assert_eq!(
            lists.documents,
            [DocKept {
                name: "manual.txt".into(),
                bytes: 90,
                encoding: "utf-8".into(),
                lines: 3
            }]
        );
    }

    #[test]
    fn io_import_one_bad_one_good_then_reimport() {
        let dir = tmp("io");
        let exe = fake(&dir);
        std::fs::write(
            dir.join("status.json"),
            r#"{"originals":[],"documents":[]}"#,
        )
        .unwrap();
        let good = dir.join("good.csv");
        let bad = dir.join("bad.csv");
        let out = io_add_and_refresh(&exe, r"D:\S7\plant.sclb", &[good.clone(), bad]);
        assert_eq!(out.lines.len(), 2, "{out:?}");
        assert!(!out.lines[0].warn, "{:?}", out.lines[0]);
        assert!(
            out.lines[0]
                .text
                .contains("good.csv: 3 rows, 2 names proposed, 1 named so already"),
            "{}",
            out.lines[0].text
        );
        assert!(out.lines[1].warn, "{:?}", out.lines[1]);
        assert_eq!(
            out.lines[1].text,
            "bad.csv: refused, 4 errors: row 3: Address: bad address; row 4: Type: wrong width; row 5: Device: text only; and 1 more"
        );
        assert!(out.changed);
        assert_eq!(out.export_error, None);
        assert!(out.lists.is_some());
        let log = std::fs::read_to_string(dir.join("log")).unwrap();
        assert_eq!(
            log.lines()
                .filter(|l| *l == "export D:\\S7\\plant.sclb")
                .count(),
            1,
            "{log}"
        );
        // a second import reports what was already proposed and still refreshes the export
        let again = io_add_and_refresh(&exe, r"D:\S7\plant.sclb", &[good]);
        assert!(
            again.lines[0]
                .text
                .contains("0 names proposed, 3 named so already"),
            "{}",
            again.lines[0].text
        );
        assert!(again.changed);
    }

    #[test]
    fn documents_add_refusal_and_reimport() {
        let dir = tmp("docs");
        let exe = fake(&dir);
        std::fs::write(
            dir.join("status.json"),
            r#"{"originals":[],"documents":[]}"#,
        )
        .unwrap();
        let good = dir.join("manual.txt");
        let bad = dir.join("bad.pdf");
        let out = documents_add_and_refresh(&exe, r"D:\S7\plant.sclb", &[good.clone(), bad]);
        assert_eq!(out.lines.len(), 2, "{out:?}");
        assert_eq!(
            out.lines[0].text,
            "manual.txt: kept (utf-8, 2 lines, 12 bytes)"
        );
        assert!(!out.lines[0].warn);
        assert!(out.lines[1].warn);
        assert!(
            out.lines[1].text.contains("bad.pdf") && out.lines[1].text.contains("not a text file"),
            "{}",
            out.lines[1].text
        );
        assert!(out.changed);
        let log = std::fs::read_to_string(dir.join("log")).unwrap();
        assert_eq!(
            log.lines()
                .filter(|l| *l == "export D:\\S7\\plant.sclb")
                .count(),
            1,
            "{log}"
        );
        // the same file again is kept already and changes nothing, so no export runs
        let again = documents_add_and_refresh(&exe, r"D:\S7\plant.sclb", &[good]);
        assert_eq!(again.lines[0].text, "manual.txt: already kept");
        assert!(!again.changed);
        let log = std::fs::read_to_string(dir.join("log")).unwrap();
        assert_eq!(
            log.lines()
                .filter(|l| *l == "export D:\\S7\\plant.sclb")
                .count(),
            1,
            "{log}"
        );
    }

    #[test]
    fn offline_project_names_from_counts_and_refusals() {
        let dir = tmp("offline");
        let exe = fake(&dir);
        std::fs::write(
            dir.join("status.json"),
            r#"{"originals":[],"documents":[]}"#,
        )
        .unwrap();
        let good = dir.join("offline.sclb");
        let out = offline_names_and_refresh(&exe, r"D:\S7\plant.sclb", &good);
        assert_eq!(
            out.lines[0].text,
            "offline.sclb: 4 names proposed in 2 blocks, 0 already, 0 refused, 0 blocks not read"
        );
        assert!(!out.lines[0].warn);
        assert!(out.changed);
        let log = std::fs::read_to_string(dir.join("log")).unwrap();
        assert!(log.contains("names-from D:\\S7\\plant.sclb "), "{log}");
        assert_eq!(
            log.lines()
                .filter(|l| *l == "export D:\\S7\\plant.sclb")
                .count(),
            1,
            "{log}"
        );
        // a .s7p picked in the dialog is handed to names-from as its project folder
        let s7p = dir.join("Plant.s7p");
        let _ = offline_names_and_refresh(&exe, r"D:\S7\plant.sclb", &s7p);
        let log = std::fs::read_to_string(dir.join("log")).unwrap();
        assert!(
            log.contains(&format!("names-from D:\\S7\\plant.sclb {}", dir.display())),
            "{log}"
        );
        // a refused offline project is a warning and refreshes no export
        let before = log
            .lines()
            .filter(|l| *l == "export D:\\S7\\plant.sclb")
            .count();
        let bad = offline_names_and_refresh(&exe, r"D:\S7\plant.sclb", &dir.join("bad.sclb"));
        assert!(bad.lines[0].warn);
        assert!(
            bad.lines[0]
                .text
                .contains("bad.sclb: no offline project here"),
            "{:?}",
            bad.lines[0]
        );
        assert!(!bad.changed);
        let log = std::fs::read_to_string(dir.join("log")).unwrap();
        assert_eq!(
            log.lines()
                .filter(|l| *l == "export D:\\S7\\plant.sclb")
                .count(),
            before
        );
    }
}
