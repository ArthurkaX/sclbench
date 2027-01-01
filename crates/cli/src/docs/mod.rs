//! `sclbench docs`: the plant's texts as originals of the project, so an
//! agent learns what the code cannot say (docs/DESIGN.md, Asked for at
//! intake). A document is kept whole and as it came, in its own encoding;
//! what it holds is read again from those bytes by the version at hand
//! ([`crate::text::read`]), never stored derived, as a lifted block is not.
//!
//! Text only. A PDF or a Word/Excel/ODF file is refused with the way to get
//! text out of it, and so is a file that is no text at all (a NUL byte in
//! it): a manual kept as binary would be a document no grep can read.

pub use crate::text::{Text, is_binary, read};

use crate::exit::Failure;
use sclbench_db::{Document, Store, card::CardStore};
use std::path::{Path, PathBuf};

/// The extensions refused as not text, with the way to get text from each.
/// Compared without case: an upper-case `.PDF` is a PDF too.
const NOT_TEXT: [(&str, &str); 7] = [
    (
        "pdf",
        "PDF: copy the text out of it, or run `pdftotext FILE.pdf FILE.txt`",
    ),
    ("doc", "Word: open it in Word and Save As plain text (.txt)"),
    (
        "docx",
        "Word: open it in Word and Save As plain text (.txt)",
    ),
    (
        "xls",
        "Excel: open it in Excel and Save As CSV or Text, tab delimited",
    ),
    (
        "xlsx",
        "Excel: open it in Excel and Save As CSV or Text, tab delimited",
    ),
    (
        "odt",
        "ODF text: open it in the word processor and Save As plain text",
    ),
    (
        "ods",
        "ODF spreadsheet: open it in the spreadsheet and Save As CSV or plain text",
    ),
];

/// What `docs add` is told.
pub struct Add<'a> {
    /// The `.sclb`.
    pub project: &'a Path,
    pub files: &'a [PathBuf],
    /// Keep a file in place of the document of the same name.
    pub replace: bool,
    pub json: bool,
}

/// `sclbench docs PROJECT add FILE...`: each file kept as a document of its
/// own. One file that cannot be kept is a line of its own and exit code 1;
/// the others still go in.
pub fn add(request: &Add<'_>) -> Result<(), Failure> {
    let lines = keep_all(request.project, request.files, request.replace)?;
    report(&lines, request.json)
}

/// [`add`] without the report: one line per file, in the order they were
/// given.
fn keep_all(project: &Path, files: &[PathBuf], replace: bool) -> Result<Vec<Line>, Failure> {
    let mut store = store(project)?;
    Ok(files
        .iter()
        .map(|file| keep(&mut store, file, replace))
        .collect())
}

/// `sclbench docs PROJECT`: the documents the project holds.
pub fn list(project: &Path, json: bool) -> Result<(), Failure> {
    let store = store(project)?;
    let documents = store
        .documents()
        .map_err(|e| Failure::input(e.to_string()))?;
    let listed: Vec<Listed> = documents.iter().map(Listed::of).collect();
    if json {
        return outln!(
            "{}",
            serde_json::json!({ "documents": listed, "count": listed.len() })
        );
    }
    for entry in &listed {
        outln!(
            "{}\t{}\t{}\t{} lines\t{}",
            entry.name,
            bytes(entry.bytes),
            entry.encoding,
            entry.lines,
            entry.imported_at
        )?;
    }
    match listed.len() {
        0 => outln!(
            "no documents; `sclbench docs {} add FILE...` keeps the plant's manuals and descriptions (text only)",
            project.display()
        ),
        n => outln!(
            "{n} {}, {} bytes",
            match n {
                1 => "document",
                _ => "documents",
            },
            listed.iter().map(|e| e.bytes).sum::<usize>()
        ),
    }
}

/// One document as `docs` lists it.
#[derive(Debug, serde::Serialize)]
struct Listed {
    name: String,
    id: i64,
    bytes: usize,
    encoding: String,
    lines: usize,
    imported_from: String,
    imported_at: String,
}

impl Listed {
    fn of(document: &sclbench_db::Document) -> Self {
        let read = read(&document.bytes);
        Listed {
            name: document.name.clone(),
            id: document.id,
            bytes: document.bytes.len(),
            encoding: read.encoding.name().to_owned(),
            lines: read.lines,
            imported_from: document.imported_from.clone(),
            imported_at: document.imported_at.clone(),
        }
    }
}

/// One file of an `add`: what was done with it.
struct Line {
    file: String,
    name: String,
    /// `kept`, `replaced`, `already` (those bytes are kept) or `refused`.
    action: &'static str,
    /// Why it was refused, or what was done.
    detail: String,
    bytes: usize,
    encoding: String,
    lines: usize,
}

fn keep(store: &mut DocStore, file: &Path, replace: bool) -> Line {
    let shown = file.display().to_string();
    let name = file_name(file);
    let refused = |detail: String| Line {
        file: shown.clone(),
        name: name.clone(),
        action: "refused",
        detail,
        bytes: 0,
        encoding: String::new(),
        lines: 0,
    };
    if name.is_empty() {
        return refused("no file name to keep it under".to_owned());
    }
    // a name that says it is not text: refused before its bytes are read
    if not_text(&name) {
        return refused(refusal(&name, ""));
    }
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(e) => return refused(e.to_string()),
    };
    if is_binary(&bytes) {
        return refused(refusal(&name, "it holds NUL bytes, so it is no text"));
    }
    let read = read(&bytes);
    let line = |action: &'static str, detail: String| Line {
        file: shown.clone(),
        name: name.clone(),
        action,
        detail,
        bytes: bytes.len(),
        encoding: read.encoding.name().to_owned(),
        lines: read.lines,
    };
    // a run repeated over the same files adds nothing: the same bytes under
    // the same name are the document kept
    if let Ok(documents) = store.documents()
        && let Some(kept) = documents
            .iter()
            .find(|d| d.name == name && d.bytes == bytes)
    {
        return line("already", format!("#{}", kept.id));
    }
    match store.add_document(&name, file, &bytes, replace) {
        Ok((id, replaced)) => line(
            match replaced {
                true => "replaced",
                false => "kept",
            },
            format!("#{id}"),
        ),
        Err(sclbench_db::Error::DocumentExists(_)) => refused(format!(
            "{name} is a document of the project already; `--replace` keeps this file in its place"
        )),
        Err(e) => refused(e.to_string()),
    }
}

/// The refusal of a file whose name says it is not text, or `binary` when
/// its bytes say so.
fn refusal(name: &str, binary: &str) -> String {
    match NOT_TEXT.iter().find(|(e, _)| *e == extension(name)) {
        Some((_, hint)) => format!("{name}: not a text file. {hint}, then add the text"),
        None => format!(
            "{name}: {binary}. A text is what an editor saves (UTF-8, UTF-16 or the PC's code \
             page); a PDF or a Word file takes `pdftotext FILE.pdf FILE.txt` or Save As plain text"
        ),
    }
}

fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// Whether the file's name says it is not text.
fn not_text(name: &str) -> bool {
    NOT_TEXT.iter().any(|(e, _)| *e == extension(name))
}

/// The last part of a path: the name a document is kept under.
fn file_name(file: &Path) -> String {
    file.file_name()
        .map(|n| n.to_string_lossy().trim().to_owned())
        .unwrap_or_default()
}

fn bytes(count: usize) -> String {
    match count {
        n if n >= 1_000_000 => format!("{:.1} MB", n as f64 / 1e6),
        n if n >= 1_000 => format!("{:.1} kB", n as f64 / 1e3),
        n => format!("{n} bytes"),
    }
}

enum DocStore {
    Classic(Store),
    Card(CardStore),
}

impl DocStore {
    fn documents(&self) -> Result<Vec<Document>, sclbench_db::Error> {
        match self {
            Self::Classic(store) => store.documents(),
            Self::Card(store) => store.documents(),
        }
    }

    fn add_document(
        &mut self,
        name: &str,
        from: &Path,
        bytes: &[u8],
        replace: bool,
    ) -> Result<(i64, bool), sclbench_db::Error> {
        match self {
            Self::Classic(store) => store.add_document(name, from, bytes, replace),
            Self::Card(store) => store.add_document(name, from, bytes, replace),
        }
    }
}

fn store(path: &Path) -> Result<DocStore, Failure> {
    if let Some(card) =
        CardStore::open_read_write(path).map_err(|e| Failure::input(e.to_string()))?
    {
        return Ok(DocStore::Card(card));
    }
    match crate::project::is_store(path) {
        true => Store::open(path)
            .map(DocStore::Classic)
            .map_err(|e| Failure::input(e.to_string())),
        false => Err(Failure::input(format!(
            "{}: docs takes a .sclb (`sclbench import` makes one)",
            path.display()
        ))),
    }
}

fn report(lines: &[Line], json: bool) -> Result<(), Failure> {
    let count = |action: &str| lines.iter().filter(|l| l.action == action).count();
    let refused = count("refused");
    if json {
        let lines: Vec<serde_json::Value> = lines
            .iter()
            .map(|l| {
                serde_json::json!({
                    "file": l.file, "name": l.name, "action": l.action,
                    "detail": l.detail, "bytes": l.bytes,
                    "encoding": l.encoding, "lines": l.lines,
                })
            })
            .collect();
        outln!(
            "{}",
            serde_json::json!({
                "added": count("kept"), "replaced": count("replaced"),
                "already": count("already"), "refused": refused, "lines": lines,
            })
        )?;
    } else {
        for line in lines {
            let text = [
                line.name.as_str(),
                line.file.as_str(),
                line.action,
                &line.detail,
            ]
            .iter()
            .filter(|f| !f.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join("\t");
            outln!("{text}")?;
        }
        outln!(
            "{} kept, {} replaced, {} kept already, {} refused",
            count("kept"),
            count("replaced"),
            count("already"),
            refused
        )?;
    }
    match refused {
        0 => Ok(()),
        _ => Err(Failure::input_reported()),
    }
}

#[cfg(test)]
mod tests;
