//! `sclbench io template`: the strict IO table the user fills at intake
//! (docs/DESIGN.md, "Asked for at intake"). One row per I/Q/PI/PQ address
//! the code uses, sorted by area and address, with `Tag`, `Description`,
//! `Device` and `Sheet` empty for the user to fill, `Type` filled from the
//! width (`BOOL`, `BYTE`, `WORD`, `DWORD`; a type of the same width may be
//! written), and the reference columns `Symbol now`, `Comment now`, `Used in`
//! beside them. `io import` reads the same file back: its header is exact
//! and the reference columns are ignored.

use super::address::{IO_AREAS, Span};
pub use super::table::HEADER;
use crate::{
    exit::Failure,
    naming,
    project::{
        globals::{Symbol, User, symbols},
        names::Names,
        variables::scope,
    },
};
use sclbench_db::NameStatus;
use std::{
    fs,
    io::{ErrorKind, Write as _},
    path::Path,
};

/// How many blocks `Used in` names before it counts the rest.
const SHOWN: usize = 5;

/// What `io template` is told.
pub struct Ask<'a> {
    /// Block folder id; defaults to the only live folder with blocks, needed when several live folders have blocks.
    pub folder: Option<&'a str>,
    /// Write over an OUT that exists.
    pub force: bool,
    /// Write only addresses no kept list describes yet.
    pub missing: bool,
}

/// One row of the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The address as `io import` reads it: `I 0.0`, `IW 256`, `PQW 300`.
    pub address: String,
    /// `bit`, `byte`, `word` or `dword`.
    pub ty: &'static str,
    /// The name the symbol table or the name layer gives it now, empty
    /// while it is known under its address only.
    pub symbol: String,
    /// That name's comment, empty for none.
    pub comment: String,
    /// The blocks using it, up to [`SHOWN`], then `+N more`.
    pub used: String,
    /// The place of its area in [`IO_AREAS`].
    pub(crate) area: usize,
    /// Its first byte, its bit (8 for a byte, word or dword: a bit comes
    /// before the bytes it lies in) and its width in bytes: with `area`,
    /// the order of the rows.
    pub(crate) place: (u32, u32, u32),
}

/// The rows of the IO the code of `path`'s program uses.
pub fn rows(path: &Path, folder: Option<&str>) -> Result<Vec<Row>, Failure> {
    let scope = scope(path, folder)?;
    let names = match crate::project::is_store(path) {
        true => {
            let store = naming::open(path)?;
            let rows = store.names(None).map_err(naming::failure)?;
            Names::of_rows(&rows, &scope.program, &[NameStatus::Accepted])
        }
        false => Names::default(),
    };
    Ok(of(&symbols(&scope, &names)?))
}

/// The rows of `symbols`: every I/Q/PI/PQ address some block uses, in
/// area and address order. A symbol no code uses is no row: nothing asks
/// the user for the tag of a spare channel.
pub fn of(symbols: &[Symbol]) -> Vec<Row> {
    let mut rows: Vec<Row> = symbols
        .iter()
        .filter(|s| !s.users.is_empty())
        .filter_map(|s| {
            let span = Span::of(&s.variable.var)?;
            let area = IO_AREAS.iter().position(|a| *a == span.area())?;
            let named = s.variable.name != s.variable.var;
            Some(Row {
                address: s.variable.var.clone(),
                ty: span.width().as_str(),
                symbol: match named {
                    true => s.variable.name.clone(),
                    false => String::new(),
                },
                comment: match named {
                    true => s.comment.clone(),
                    false => String::new(),
                },
                used: used(&s.users),
                area,
                place: (span.first(), span.bit().unwrap_or(8), span.bytes()),
            })
        })
        .collect();
    rows.sort_by_key(|r| (r.area, r.place));
    rows
}

/// The blocks using a symbol, up to [`SHOWN`], then a count of the rest.
fn used(users: &[User]) -> String {
    let mut names: Vec<String> = users.iter().take(SHOWN).map(|u| u.block.clone()).collect();
    if users.len() > SHOWN {
        names.push(format!("+{} more", users.len() - SHOWN));
    }
    names.join(", ")
}

/// The table as a file: UTF-8 with a BOM and CRLF line ends, so a
/// spreadsheet opens it with its Cyrillic and umlauts intact, `;` between
/// the fields, a field quoted that holds the separator or a quote.
pub fn csv(rows: &[Row]) -> Vec<u8> {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    let head = HEADER.map(str::to_owned);
    for fields in std::iter::once(head).chain(rows.iter().map(fields)) {
        let line = fields
            .iter()
            .map(|f| field(f))
            .collect::<Vec<_>>()
            .join(";");
        bytes.extend_from_slice(line.as_bytes());
        bytes.extend_from_slice(b"\r\n");
    }
    bytes
}

/// The fields of one row: the ones the user fills stay empty and `Type`
/// is the width's name.
pub(crate) fn fields(row: &Row) -> [String; 9] {
    [
        row.address.clone(),
        String::new(),
        type_name(row.ty).to_owned(),
        String::new(),
        String::new(),
        String::new(),
        row.symbol.clone(),
        row.comment.clone(),
        row.used.clone(),
    ]
}

fn type_name(ty: &str) -> &'static str {
    match ty {
        "byte" => "BYTE",
        "word" => "WORD",
        "dword" => "DWORD",
        _ => "BOOL",
    }
}

/// `text` as one field of the CSV: quoted when it holds the separator, a
/// quote or a line end, its quotes doubled.
fn field(text: &str) -> String {
    match text.contains([';', '"', '\r', '\n']) {
        true => format!("\"{}\"", text.replace('"', "\"\"")),
        false => text.to_owned(),
    }
}

/// Writes the template of `path`'s program to `out`.
pub fn write(path: &Path, out: &Path, ask: &Ask<'_>) -> Result<(), Failure> {
    let taken = || {
        Failure::input(format!(
            "{}: exists already (--force writes over it)",
            out.display()
        ))
    };
    // the early answer; the write below is what keeps a file made meanwhile
    if out.exists() && !ask.force {
        return Err(taken());
    }
    let mut rows = rows(path, ask.folder)?;
    if ask.missing {
        rows = only_missing(path, rows)?;
    }
    let bytes = match out
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("xlsx"))
    {
        true => {
            let sheet_rows: Vec<super::xlsx::TemplateRow> = rows
                .iter()
                .map(|row| super::xlsx::TemplateRow {
                    fields: fields(row),
                    ty: row.ty,
                })
                .collect();
            super::xlsx::build(&sheet_rows)
                .map_err(|e| Failure::input(format!("{}: {e}", out.display())))?
        }
        false => csv(&rows),
    };
    let written = match ask.force {
        true => fs::write(out, bytes),
        false => create(out, &bytes),
    };
    written.map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => taken(),
        _ => Failure::input(format!("{}: {e}", out.display())),
    })?;
    outln!("{}", summary(path, out, &rows))
}

/// Writes a new file, never over one that is there.
fn create(out: &Path, bytes: &[u8]) -> std::io::Result<()> {
    fs::File::create_new(out)?.write_all(bytes)
}

/// Only the rows whose address no readable kept list describes yet.
fn only_missing(path: &Path, rows: Vec<Row>) -> Result<Vec<Row>, Failure> {
    if !crate::project::is_store(path) {
        return Ok(rows);
    }
    let store = naming::open(path)?;
    let lists = super::stored(&store)?;
    let described: Vec<Span> = lists
        .read
        .iter()
        .flat_map(|list| list.parsed.rows.iter())
        .filter_map(|row| Span::of(&row.key))
        .collect();
    Ok(rows
        .into_iter()
        .filter(|row| match Span::of(&row.address) {
            Some(span) => !described.iter().any(|entry| span.matched(entry).is_some()),
            None => true,
        })
        .collect())
}

/// What was written, and what to do with it.
fn summary(path: &Path, out: &Path, rows: &[Row]) -> String {
    let of = |ty: &str| rows.iter().filter(|r| r.ty == ty).count();
    let areas = IO_AREAS
        .iter()
        .enumerate()
        .map(|(n, a)| format!("{a} {}", rows.iter().filter(|r| r.area == n).count()))
        .collect::<Vec<_>>()
        .join(", ");
    let named = rows.iter().filter(|r| !r.symbol.is_empty()).count();
    format!(
        "{}: {areas}; {} IO addresses the code uses ({} bit, {} byte, {} word, {} dword), {named} with a name now; fill Tag and Description, then `sclbench io import {} {}`",
        out.display(),
        rows.len(),
        of("bit"),
        of("byte"),
        of("word"),
        of("dword"),
        path.display(),
        out.display(),
    )
}

#[cfg(test)]
mod tests;
