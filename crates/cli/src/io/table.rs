//! Reads an IO list: a CSV or TSV table from a spreadsheet, or a symbol
//! table exported by STEP 7 (`.sdf` or fixed-width `Symbols.asc`), into rows
//! of address, tag and description. A spreadsheet in `.xlsx` is not read:
//! convert it first (`soffice --headless --convert-to csv FILE.xlsx`).

use super::address::{self, Refusal};
use crate::text::encoding_of;
use encoding_rs::Encoding;

mod cells;

/// One row of the list that names an IO.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IoRow {
    /// The row's line in the file, from 1.
    pub line: usize,
    /// The address as the layer keys it (`I 0.0`).
    pub key: String,
    /// The tag (symbol name) as written, empty for none.
    pub tag: String,
    /// The description as written, one line, empty for none.
    pub comment: String,
    /// A data type the list gives (an `.sdf`'s, or a type column's that
    /// names an elementary type other than the address's width), empty
    /// for none.
    pub data_type: String,
}

/// A row that gave no IO.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub line: usize,
    pub reason: String,
    pub text: String,
}

/// An address the list names twice: the later row is left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Duplicate {
    pub line: usize,
    pub key: String,
    pub first: usize,
    /// Whether the later row says the same (tag and description).
    pub same: bool,
}

/// What a list holds.
#[derive(Debug, Default)]
pub struct Parsed {
    pub encoding: String,
    /// `;`, `,`, `tab`, `sdf` or `asc`.
    pub format: String,
    /// The columns used, 1-based: `address=1,name=2,comment=3`.
    pub columns: String,
    /// How the columns were found.
    pub found: Found,
    pub rows: Vec<IoRow>,
    pub skipped: Vec<Skipped>,
    pub duplicates: Vec<Duplicate>,
    /// Rows naming a block (a symbol table's FC, DB): no IO, counted only.
    pub blocks: usize,
}

/// How the columns of a list were found.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// Given by `--sheet-cols`, or stored with the list.
    #[default]
    Given,
    /// Named by a header row.
    Header,
    /// Told from the cells: no header row the reader knows.
    Cells,
    /// A symbol table (`.sdf`): its columns are fixed.
    Sdf,
    /// A STEP 7 fixed-width symbol table export (`Symbols.asc`): its columns are fixed.
    Asc,
}

impl Found {
    pub fn code(self) -> &'static str {
        match self {
            Found::Given => "given",
            Found::Header => "header",
            Found::Cells => "cells",
            Found::Sdf => "sdf",
            Found::Asc => "asc",
        }
    }
}

/// Columns of a table, 0-based; `--sheet-cols` gives them 1-based.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Columns {
    pub address: usize,
    pub name: Option<usize>,
    pub comment: Option<usize>,
    /// The data type (`INT`), optional.
    pub data_type: Option<usize>,
}

impl Columns {
    /// `address=1,name=2,comment=3,type=4`; `name` and `comment` may be
    /// left out, `type` too.
    pub fn parse(spec: &str) -> Result<Columns, String> {
        let (mut address, mut name, mut comment, mut data_type) = (None, None, None, None);
        for part in spec.split(',') {
            let (key, value) = part.split_once('=').ok_or_else(|| {
                format!("'{part}': expected address=N, name=N, comment=N or type=N")
            })?;
            let n = value
                .trim()
                .parse::<usize>()
                .ok()
                .filter(|n| *n >= 1)
                .ok_or_else(|| format!("'{part}': a column number counts from 1"))?;
            let slot = match key.trim().to_ascii_lowercase().as_str() {
                "address" => &mut address,
                "name" => &mut name,
                "comment" => &mut comment,
                "type" => &mut data_type,
                other => {
                    return Err(format!(
                        "'{other}': columns are address, name, comment, type"
                    ));
                }
            };
            *slot = Some(n - 1);
        }
        let address = address.ok_or("--sheet-cols needs address=N")?;
        if name.is_none() && comment.is_none() {
            return Err("--sheet-cols needs name=N or comment=N besides address=N".into());
        }
        Ok(Columns {
            address,
            name,
            comment,
            data_type,
        })
    }

    pub fn spec(&self) -> String {
        let mut spec = format!("address={}", self.address + 1);
        if let Some(n) = self.name {
            spec += &format!(",name={}", n + 1);
        }
        if let Some(n) = self.comment {
            spec += &format!(",comment={}", n + 1);
        }
        if let Some(n) = self.data_type {
            spec += &format!(",type={}", n + 1);
        }
        spec
    }
}

/// Header words, lower case, by column kind: Russian, English, German. A
/// header cell with a word that begins with one of them is that kind's
/// column; the comment is looked for first (`Tag description` is a
/// description). [`REFERENCE_HEADERS`] name no column of the list read
/// back, so `io template`'s reference columns stay out of the way whatever
/// their order.
// The Cyrillic entries are the Russian words (stems) for comment, description,
// address, operand, name, tag, symbol, designation, signal and type.
const COMMENT_WORDS: &[&str] = &[
    "\u{43a}\u{43e}\u{43c}\u{43c}\u{435}\u{43d}\u{442}",
    "\u{43e}\u{43f}\u{438}\u{441}\u{430}\u{43d}",
    "comment",
    "description",
    "kommentar",
    "beschreibung",
    "bemerkung",
    "remark",
];
const ADDRESS_WORDS: &[&str] = &[
    "\u{430}\u{434}\u{440}\u{435}\u{441}",
    "\u{43e}\u{43f}\u{435}\u{440}\u{430}\u{43d}\u{434}",
    "address",
    "adresse",
    "operand",
    "addr",
];
const NAME_WORDS: &[&str] = &[
    "\u{438}\u{43c}\u{44f}",
    "\u{442}\u{435}\u{433}",
    "\u{441}\u{438}\u{43c}\u{432}\u{43e}\u{43b}",
    "\u{43e}\u{431}\u{43e}\u{437}\u{43d}\u{430}\u{447}\u{435}\u{43d}\u{438}\u{435}",
    "tag",
    "symbol",
    "name",
    "bezeichnung",
    "signal",
    "\u{441}\u{438}\u{433}\u{43d}\u{430}\u{43b}",
];

/// A data type column: `Type`, `Data type`, `Datentyp`, or the Russian word. The
/// template's `Type` is one: its `bit` names no type and `word` only the
/// width the address has, so it gives nothing until the user writes a type
/// there (`INT`).
const TYPE_WORDS: &[&str] = &[
    "type",
    "typ",
    "datatype",
    "datentyp",
    "\u{442}\u{438}\u{43f}",
];

/// The elementary types a type column may give; any other text there
/// (`bit`, `analog`, `4..20 mA`) is no data type and left out.
const DATA_TYPES: &[&str] = &[
    "BOOL",
    "BYTE",
    "CHAR",
    "WORD",
    "INT",
    "S5TIME",
    "DATE",
    "DWORD",
    "DINT",
    "REAL",
    "TIME",
    "TIME_OF_DAY",
    "TOD",
];

/// The header cells of the reference columns `io template` writes beside
/// the ones the user fills (`Symbol now` is no name, `Comment now` no
/// comment): lower case, blanks collapsed.
const REFERENCE_HEADERS: &[&str] = &["symbol now", "comment now", "used in"];

/// How many rows are searched for the header.
const HEADER_ROWS: usize = 15;

/// Parses `bytes`, an `.sdf` or fixed-width `Symbols.asc` by its name or
/// shape, else a table whose columns are `columns` or found by their header.
pub fn parse(file: &str, bytes: &[u8], columns: Option<Columns>) -> Result<Parsed, String> {
    let (encoding, body) = encoding_of(bytes);
    if is_sdf(file, bytes) {
        return Ok(sdf(bytes, encoding));
    }
    if is_step7_asc(body) {
        return Ok(asc(body, encoding));
    }
    let (text, _, _) = encoding.decode(body);
    let text = text.into_owned();
    if looks_like_xlsx(bytes) {
        return Err(
            "an .xlsx file: convert it first, e.g. `soffice --headless --convert-to csv FILE.xlsx`"
                .into(),
        );
    }
    let (delimiter, rows) = split_rows(&text);
    let (columns, first, found) = match columns {
        Some(columns) => (columns, 0, Found::Given),
        None => match find_header(&rows) {
            Some((columns, first)) => (columns, first, Found::Header),
            // the rows before the first address are a title or a header
            // in another language: fill leaves them out
            None => (
                cells::columns(&rows).map_err(|why| {
                    format!("no header row with an address column (address/Adresse/operand, or the Russian word) and a name or description column found in the first rows, and from the cells: {why}")
                })?,
                0,
                Found::Cells,
            ),
        },
    };
    let mut parsed = Parsed {
        encoding: encoding.name().to_owned(),
        format: match delimiter {
            '\t' => "tab".into(),
            c => c.to_string(),
        },
        columns: columns.spec(),
        found,
        ..Parsed::default()
    };
    fill(&mut parsed, &rows[first..], &columns);
    Ok(parsed)
}

fn looks_like_xlsx(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04")
}

/// The rows of a table into `parsed`: a row before the first address that
/// reads is a title or the header, not reported.
fn fill(parsed: &mut Parsed, rows: &[(usize, Vec<String>)], columns: &Columns) {
    let cell = |row: &[String], n: Option<usize>| {
        n.and_then(|n| row.get(n))
            .map(|c| one_line(c))
            .unwrap_or_default()
    };
    let mut seen = std::collections::BTreeMap::<String, (usize, String)>::new();
    let mut started = false;
    for (line, row) in rows {
        let address = cell(row, Some(columns.address));
        let tag = cell(row, columns.name);
        let comment = cell(row, columns.comment);
        let data_type = cell(row, columns.data_type);
        if row.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let key = match address::parse(&address) {
            Ok(key) => key,
            Err(Refusal::Block) => {
                parsed.blocks += 1;
                continue;
            }
            Err(Refusal::Unreadable(reason)) => {
                if started {
                    parsed.skipped.push(Skipped {
                        line: *line,
                        reason,
                        text: row.join(" | "),
                    });
                }
                continue;
            }
        };
        started = true;
        let same = format!("{tag}\u{1}{comment}");
        if let Some((first, first_same)) = seen.get(&key) {
            parsed.duplicates.push(Duplicate {
                line: *line,
                key,
                first: *first,
                same: *first_same == same,
            });
            continue;
        }
        seen.insert(key.clone(), (*line, same));
        parsed.rows.push(IoRow {
            line: *line,
            data_type: given_type(&data_type, &key),
            key,
            tag,
            comment,
        });
    }
}

/// The type a type column's cell gives the address `key`: an elementary
/// type in any case, empty when it is the width the address has anyway
/// (`WORD` for `PQW 256`) or names none.
fn given_type(cell: &str, key: &str) -> String {
    let ty = cell.trim().to_ascii_uppercase();
    match DATA_TYPES.contains(&ty.as_str()) && ty != crate::symbols::symbol_type(key) {
        true => ty,
        false => String::new(),
    }
}

/// The text as one line, blanks collapsed.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether a header cell names a column of `words`: one of its words begins
/// with one of them (`Adresse`, `Address`, the Russian word for "description", and the second word
/// of `Tag description`, `PLC Address`, `I/O Address`, `Signal name`). A
/// reference column names none, however its words are placed.
fn names(cell: &str, words: &[&str]) -> bool {
    let cell = cell.split_whitespace().collect::<Vec<_>>().join(" ");
    if REFERENCE_HEADERS.contains(&cell.as_str()) {
        return false;
    }
    cell.split(|c: char| !c.is_alphabetic())
        .filter(|word| !word.is_empty())
        .any(|word| words.iter().any(|w| word.starts_with(w)))
}

/// The header row and the columns it names, and the row index it is at.
fn find_header(rows: &[(usize, Vec<String>)]) -> Option<(Columns, usize)> {
    for (at, (_, row)) in rows.iter().enumerate().take(HEADER_ROWS) {
        let lower: Vec<String> = row.iter().map(|c| c.to_lowercase()).collect();
        let column = |words: &[&str], taken: &[Option<usize>]| {
            lower
                .iter()
                .enumerate()
                .position(|(n, cell)| !taken.contains(&Some(n)) && names(cell, words))
        };
        let comment = column(COMMENT_WORDS, &[]);
        let address = column(ADDRESS_WORDS, &[comment]);
        let name = column(NAME_WORDS, &[comment, address]);
        let data_type = column(TYPE_WORDS, &[comment, address, name]);
        if let Some(address) = address.filter(|_| name.is_some() || comment.is_some()) {
            return Some((
                Columns {
                    address,
                    name,
                    comment,
                    data_type,
                },
                at + 1,
            ));
        }
    }
    None
}

/// The delimiter that splits the first rows into the same number (two or
/// more) of fields most often; tab before `;` before `,` on a tie. The
/// rows split by it, each with its line in the file.
fn split_rows(text: &str) -> (char, Vec<(usize, Vec<String>)>) {
    let mut best = ('\t', 0usize);
    for delimiter in ['\t', ';', ','] {
        let rows = split(text, delimiter, 20);
        let mut sizes = std::collections::BTreeMap::<usize, usize>::new();
        for (_, row) in &rows {
            *sizes.entry(row.len()).or_default() += 1;
        }
        let score = sizes
            .into_iter()
            .filter(|(size, _)| *size >= 2)
            .map(|(_, count)| count)
            .max()
            .unwrap_or(0);
        if score > best.1 {
            best = (delimiter, score);
        }
    }
    (best.0, split(text, best.0, usize::MAX))
}

/// `text` split into at most `limit` non-empty rows of fields: a field may
/// be quoted, hold the delimiter, a doubled quote and a line break; a row
/// carries the line it starts at.
fn split(text: &str, delimiter: char, limit: usize) -> Vec<(usize, Vec<String>)> {
    let (mut rows, mut row, mut field) = (Vec::new(), Vec::new(), String::new());
    let (mut line, mut start, mut quoted, mut chars) = (1, 1, false, text.chars().peekable());
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            ('"', true) => quoted = false,
            ('"', false) if field.is_empty() => quoted = true,
            (c, false) if c == delimiter => row.push(std::mem::take(&mut field)),
            ('\r', false) => {}
            ('\n', false) => {
                row.push(std::mem::take(&mut field));
                if row.iter().any(|f| !f.trim().is_empty()) {
                    rows.push((start, std::mem::take(&mut row)));
                }
                row.clear();
                line += 1;
                start = line;
                if rows.len() >= limit {
                    return rows;
                }
            }
            (c, _) => {
                if c == '\n' {
                    line += 1;
                }
                field.push(c);
            }
        }
    }
    row.push(field);
    if row.iter().any(|f| !f.trim().is_empty()) {
        rows.push((start, row));
    }
    rows
}

/// Whether the file is a STEP 7 symbol table export: `.sdf`, or rows of
/// four quoted fields whose address field holds a digit (a quoted CSV with
/// a header does not).
fn is_sdf(file: &str, bytes: &[u8]) -> bool {
    if file.to_ascii_lowercase().ends_with(".sdf") {
        return true;
    }
    if bytes.first() != Some(&b'"') {
        return false;
    }
    let parse = sclbench_awl::parse_sdf(bytes);
    parse.diagnostics.is_empty()
        && parse
            .entries
            .first()
            .is_some_and(|e| e.address.iter().any(u8::is_ascii_digit))
}

/// The field widths of STEP 7's fixed-width `Symbols.asc`: after the
/// `126,` prefix (the sum of the field widths) come name 24, address 12,
/// data type 10 and comment 80 bytes, 130 bytes a line (CRLF ends aside).
const ASC_FIELD_WIDTHS: [usize; 4] = [24, 12, 10, 80];
const ASC_LINE_WIDTH: usize = 4 + 24 + 12 + 10 + 80;

/// Whether the bytes are STEP 7's fixed-width symbol table export: every
/// non-empty line has the `N,` width prefix (`126,`) followed by exactly
/// `N` bytes. The prefix is the line's field width, so a CSV or prose file
/// does not match.
fn is_step7_asc(bytes: &[u8]) -> bool {
    let mut any = false;
    for raw in bytes.split(|&b| b == b'\n') {
        let line = raw.strip_suffix(b"\r").unwrap_or(raw);
        if line.is_empty() {
            continue;
        }
        if line.len() != ASC_LINE_WIDTH || line.get(3) != Some(&b',') {
            return false;
        }
        let digits = &line[..3];
        let width = match digits {
            [a, b, c] if a.is_ascii_digit() && b.is_ascii_digit() && c.is_ascii_digit() => {
                usize::from(a - b'0') * 100 + usize::from(b - b'0') * 10 + usize::from(c - b'0')
            }
            _ => return false,
        };
        if width != ASC_LINE_WIDTH - 4 {
            return false;
        }
        any = true;
    }
    any
}

/// The rows of STEP 7's fixed-width `Symbols.asc`: `126,` then name,
/// address, data type and comment in their fixed byte widths, decoded in
/// the file's encoding (cp1252 or cp1251, chosen by [`encoding_of`]). Block
/// rows (FC, FB, DB, OB, SFC) count as `blocks` and are left out of the IO
/// rows; the rest are parsed like an SDF export.
fn asc(bytes: &[u8], encoding: &'static Encoding) -> Parsed {
    let field_text = |raw: &[u8]| {
        let (text, _) = encoding.decode_without_bom_handling(raw);
        one_line(&text.replace('\0', ""))
    };
    let mut parsed = Parsed {
        encoding: encoding.name().to_owned(),
        format: "asc".into(),
        columns: "name,address,data type,comment".into(),
        found: Found::Asc,
        ..Parsed::default()
    };
    let mut rows = Vec::new();
    let mut types = std::collections::BTreeMap::new();
    for (n, raw) in bytes.split(|&b| b == b'\n').enumerate() {
        let line = raw.strip_suffix(b"\r").unwrap_or(raw);
        if line.is_empty() {
            continue;
        }
        // is_step7_asc checked every line's width before this call
        let mut at = 4;
        let mut fields = Vec::with_capacity(4);
        for width in ASC_FIELD_WIDTHS {
            fields.push(field_text(&line[at..at + width]));
            at += width;
        }
        let line_no = n + 1;
        // rows carry (name, address, comment, data type), as SDF rows do;
        // the block's type column is saved apart to put back after fill
        let [name, address, data_type, comment]: [String; 4] = fields
            .try_into()
            .unwrap_or_else(|_| unreachable!("four fields read above"));
        types.insert(line_no, data_type.clone());
        rows.push((line_no, vec![name, address, comment, data_type]));
    }
    let columns = Columns {
        address: 1,
        name: Some(0),
        comment: Some(2),
        data_type: None,
    };
    let mut table = Parsed::default();
    fill(&mut table, &rows, &columns);
    for row in &mut table.rows {
        if let Some(ty) = types.get(&row.line) {
            row.data_type = ty.clone();
        }
    }
    parsed.rows = table.rows;
    parsed.skipped = table.skipped;
    parsed.duplicates = table.duplicates;
    parsed.blocks = table.blocks;
    parsed
}

/// The rows of an `.sdf`: name, address, data type, comment, in the file's
/// encoding. A row that is no valid SDF row is skipped with its line.
fn sdf(bytes: &[u8], encoding: &'static Encoding) -> Parsed {
    let text = |field: &[u8]| {
        let (text, _) = encoding.decode_without_bom_handling(field);
        one_line(&text.replace('\0', ""))
    };
    let parse = sclbench_awl::parse_sdf(bytes);
    let mut parsed = Parsed {
        encoding: encoding.name().to_owned(),
        format: "sdf".into(),
        columns: "name,address,data type,comment".into(),
        found: Found::Sdf,
        ..Parsed::default()
    };
    for diagnostic in &parse.diagnostics {
        parsed.skipped.push(Skipped {
            line: diagnostic.line,
            reason: diagnostic.message.clone(),
            text: String::new(),
        });
    }
    // an SDF row carries no line of its own: its place among the rows
    // stands for it, as the file has one row a line
    let rows: Vec<(usize, Vec<String>)> = parse
        .entries
        .iter()
        .enumerate()
        .map(|(n, e)| {
            let fields = [&e.name, &e.address, &e.comment, &e.data_type];
            (n + 1, fields.iter().map(|f| text(f)).collect())
        })
        .collect();
    let columns = Columns {
        address: 1,
        name: Some(0),
        comment: Some(2),
        data_type: None,
    };
    let mut table = Parsed::default();
    fill(&mut table, &rows, &columns);
    for row in &mut table.rows {
        row.data_type = rows[row.line - 1].1[3].clone();
    }
    parsed.rows = table.rows;
    parsed.skipped.extend(table.skipped);
    parsed.duplicates = table.duplicates;
    parsed.blocks = table.blocks;
    parsed
}

#[cfg(test)]
mod tests;
