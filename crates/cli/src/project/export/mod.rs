//! `sclbench export`: the project as a folder of text files for an agent
//! that names the variables (docs/DESIGN.md, Text view; docs/WORKFLOW.md).
//! Where `view` renders the accepted names for git and editors, the export
//! shows the proposals too, marked, and the call graph, so a reader can
//! `grep` the project, open a file and go on to the block it calls.
//!
//! The folder is read-only: whatever is edited in it is overwritten by the
//! next drawing. The store remembers the folders it was exported to
//! (`meta.export_dirs`); the commands that change names draw them again
//! ([`follow`]), writing only the files whose text changed.

mod graph;
mod index;
mod layout;
mod layouts;
mod mark;
mod overruns;
mod passes;

pub(crate) use index::documents_md;
pub(crate) use layout::place_documents;

use crate::exit::Failure;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

/// The record in the exported folder: the store it shows and when it was drawn.
const RECORD: &str = ".sclbench/export.toml";
/// The store's `meta` key holding the exported folders, one path per line.
const DIRS_KEY: &str = "export_dirs";

/// What one drawing did.
#[derive(Debug, Clone)]
pub struct Report {
    pub dir: PathBuf,
    /// Files in the export.
    pub files: usize,
    /// Of them, written because they were new or changed.
    pub written: usize,
    /// Files of an earlier drawing that are gone now.
    pub removed: usize,
    pub seconds: f64,
}

impl Report {
    fn line(&self) -> String {
        format!(
            "export\t{}\t{} files, {} written, {} removed, {:.1} s",
            self.dir.display(),
            self.files,
            self.written,
            self.removed,
            self.seconds
        )
    }
}

/// `sclbench export PROJECT [DIR]`, or with `refresh` the drawing again of
/// `DIR`, of every folder the store remembers without it.
pub fn run(path: &Path, dir: Option<&Path>, refresh_only: bool) -> Result<(), Failure> {
    need_store(path)?;
    let reports = match (dir, refresh_only) {
        (Some(dir), true) => vec![refresh(path, dir)?],
        (None, true) => {
            let dirs = remembered(path)?;
            if dirs.is_empty() {
                return Err(Failure::input(format!(
                    "{}: no export folder remembered (`sclbench export {} DIR` makes one)",
                    path.display(),
                    path.display()
                )));
            }
            dirs.iter()
                .map(|dir| refresh(path, dir))
                .collect::<Result<_, _>>()?
        }
        (dir, false) => {
            let dir = dir.map_or_else(|| default_dir(path), Path::to_owned);
            vec![export(path, &dir)?]
        }
    };
    reports.iter().try_for_each(|r| outln!("{}", r.line()))
}

/// Draws the export of store `path` into `dir` and remembers the folder in
/// the store. `dir` must be empty, absent or an export of this store.
pub fn export(path: &Path, dir: &Path) -> Result<Report, Failure> {
    need_store(path)?;
    let store = canonical(path)?;
    let dir = absolute(dir)?;
    if !dir.join(RECORD).exists() && non_empty(&dir) {
        return Err(Failure::input(format!(
            "{}: holds files but no {RECORD}: not an export, nothing written",
            dir.display()
        )));
    }
    let report = draw(&store, &dir)?;
    remember(&store, &dir)?;
    Ok(report)
}

/// Draws the export in `dir` again; the folder must be an export of `path`.
/// Only the files whose text changed are written, the ones no longer in the
/// export are removed. This is the call for a program that changes names
/// and wants the folder to show them.
pub fn refresh(path: &Path, dir: &Path) -> Result<Report, Failure> {
    need_store(path)?;
    let store = canonical(path)?;
    let dir = absolute(dir)?;
    let record = fs::read_to_string(dir.join(RECORD)).map_err(|_| {
        Failure::input(format!(
            "{}: not an export folder (no {RECORD})",
            dir.display()
        ))
    })?;
    match recorded_store(&record) {
        Some(of) if of == store => draw(&store, &dir),
        of => Err(Failure::input(format!(
            "{}: an export of {}, not of {}",
            dir.display(),
            of.map_or("?".to_owned(), |p| p.display().to_string()),
            store.display()
        ))),
    }
}

/// After a command changed the names of `path`: draws every remembered
/// folder again. A folder that cannot be drawn is a warning on stderr, the
/// names stay as they were written; `result` is the command's own.
pub fn follow<T>(path: &Path, result: Result<T, Failure>) -> Result<T, Failure> {
    refresh_remembered(path);
    result
}

/// [`follow`] without a result: draws the remembered folders, each failure a
/// warning.
pub fn refresh_remembered(path: &Path) {
    if !crate::project::is_store(path) {
        return;
    }
    let Ok(dirs) = remembered(path) else {
        return;
    };
    for dir in dirs {
        if !dir.join(RECORD).exists() {
            eprintln!(
                "warning: export folder {} is gone or no export any more, forgotten",
                dir.display()
            );
            forget(path, &dir);
            continue;
        }
        match refresh(path, &dir) {
            Ok(report) => eprintln!("{}", report.line()),
            Err(failure) => eprintln!(
                "warning: export {} not refreshed: {}",
                dir.display(),
                failure.message()
            ),
        }
    }
}

fn draw(store: &Path, dir: &Path) -> Result<Report, Failure> {
    let started = Instant::now();
    let files = layout::build(store)?;
    let (written, removed) = write_files(dir, &files)?;
    let record = dir.join(RECORD);
    let text = format!(
        "# Written by sclbench export: the folder shows this store; do not edit, it is drawn again.\n\
         store = {:?}\nwritten_unix = {}\nversion = {:?}\n",
        store.display().to_string(),
        now(),
        env!("CARGO_PKG_VERSION")
    );
    fs::create_dir_all(dir.join(".sclbench")).map_err(|e| io(&record, e))?;
    fs::write(&record, text).map_err(|e| io(&record, e))?;
    Ok(Report {
        dir: dir.to_owned(),
        files: files.len(),
        written,
        removed,
        seconds: started.elapsed().as_secs_f64(),
    })
}

/// Writes the files that are new or whose text differs, removes the files
/// of the folder that are not in `files`; the counts of both.
fn write_files(dir: &Path, files: &layout::Files) -> Result<(usize, usize), Failure> {
    let mut existing = Vec::new();
    list(dir, dir, &mut existing)?;
    let mut written = 0;
    for (file, text) in files {
        let target = dir.join(file);
        if fs::read(&target).is_ok_and(|bytes| bytes == text.as_bytes()) {
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| io(&target, e))?;
        }
        fs::write(&target, text).map_err(|e| io(&target, e))?;
        written += 1;
    }
    let mut removed = 0;
    for gone in existing.iter().filter(|f| !files.contains_key(*f)) {
        let target = dir.join(gone);
        fs::remove_file(&target).map_err(|e| io(&target, e))?;
        removed += 1;
    }
    prune(dir)?;
    Ok((written, removed))
}

/// The files under `dir` by their `/` paths in it, but the record's folder.
fn list(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), Failure> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries {
        let entry = entry.map_err(|e| io(dir, e))?;
        let path = entry.path();
        let relative = path
            .strip_prefix(root)
            .map_or(String::new(), |p| p.to_string_lossy().replace('\\', "/"));
        if relative == ".sclbench" {
            continue;
        }
        match path.is_dir() {
            true => list(root, &path, out)?,
            false => out.push(relative),
        }
    }
    Ok(())
}

/// Removes the empty folders a removed file left.
fn prune(dir: &Path) -> Result<(), Failure> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && path.file_name().is_some_and(|n| n != ".sclbench") {
            prune(&path)?;
            // not empty: it stays, which `remove_dir` says by failing
            let _ = fs::remove_dir(&path);
        }
    }
    Ok(())
}

fn need_store(path: &Path) -> Result<(), Failure> {
    match crate::project::is_store(path) {
        true => Ok(()),
        false => Err(Failure::input(format!(
            "{}: export takes a .sclb (`sclbench import` makes one)",
            path.display()
        ))),
    }
}

/// `export/` beside the `.sclb`.
fn default_dir(path: &Path) -> PathBuf {
    path.parent().unwrap_or(Path::new(".")).join("export")
}

fn canonical(path: &Path) -> Result<PathBuf, Failure> {
    crate::project::platform::canonicalize(path).map_err(|e| io(path, e))
}

/// `dir` made absolute without needing it to exist.
fn absolute(dir: &Path) -> Result<PathBuf, Failure> {
    std::path::absolute(dir).map_err(|e| io(dir, e))
}

fn non_empty(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some())
}

fn recorded_store(record: &str) -> Option<PathBuf> {
    let value = record.lines().find_map(|l| l.strip_prefix("store = "))?;
    let value = value.trim().strip_prefix('"')?.strip_suffix('"')?;
    Some(PathBuf::from(value.replace("\\\\", "\\")))
}

/// The folders the store remembers.
fn remembered(path: &Path) -> Result<Vec<PathBuf>, Failure> {
    let store = sclbench_db::Store::open(path).map_err(|e| Failure::input(e.to_string()))?;
    let value = store
        .meta(DIRS_KEY)
        .map_err(|e| Failure::input(e.to_string()))?;
    Ok(value
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .collect())
}

fn remember(path: &Path, dir: &Path) -> Result<(), Failure> {
    let mut dirs: BTreeSet<PathBuf> = remembered(path)?.into_iter().collect();
    dirs.insert(dir.to_owned());
    store_dirs(path, &dirs)
}

fn forget(path: &Path, dir: &Path) {
    if let Ok(dirs) = remembered(path) {
        let rest: BTreeSet<PathBuf> = dirs.into_iter().filter(|d| d != dir).collect();
        let _ = store_dirs(path, &rest);
    }
}

fn store_dirs(path: &Path, dirs: &BTreeSet<PathBuf>) -> Result<(), Failure> {
    let store = sclbench_db::Store::open(path).map_err(|e| Failure::input(e.to_string()))?;
    let text = dirs
        .iter()
        .map(|d| d.display().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    store
        .set_meta(DIRS_KEY, &text)
        .map_err(|e| Failure::input(e.to_string()))
}

/// Seconds since 1970 (UTC): a record without a date library.
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn io(path: &Path, e: std::io::Error) -> Failure {
    Failure::input(format!("{}: {e}", path.display()))
}
pub mod failsafe;
