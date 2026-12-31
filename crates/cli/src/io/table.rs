//! Reads an IO list: the strict CSV/TSV template or `.xlsx` workbook from a
//! spreadsheet, or a symbol table exported by STEP 7 (`.sdf` or fixed-width
//! `Symbols.asc`), into rows of address, tag, type, description, device and
//! sheet. All template forms share one header and row check; the reference
//! columns may be missing all or from the right; every error is collected and
//! a refused list writes nothing.

use super::address::{self, Refusal, Span, Width};
use crate::text::encoding_of;
use encoding_rs::Encoding;

/// The strict template header: the six columns the user fills, then the
/// three reference columns the program writes for the reader.
pub const HEADER: [&str; 9] = [
    "Address",
    "Tag",
    "Type",
    "Description",
    "Device",
    "Sheet",
    "Symbol now",
    "Comment now",
    "Used in",
];

/// How many leading columns every template has.
pub const REQUIRED_COLUMNS: usize = 6;

/// The expected header as an error message shows it.
pub fn expected_header() -> String {
    "Address ; Tag ; Type ; Description ; Device ; Sheet [; Symbol now ; Comment now ; Used in]"
        .into()
}

/// One error of a refused list, for text and JSON (`{row, column, reason}`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RowError {
    pub row: usize,
    pub column: String,
    pub reason: String,
}

/// A list refused with all its errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub errors: Vec<RowError>,
}

impl ParseError {
    pub fn one(row: usize, column: impl Into<String>, reason: impl Into<String>) -> Self {
        ParseError {
            errors: vec![RowError {
                row,
                column: column.into(),
                reason: reason.into(),
            }],
        }
    }
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, error) in self.errors.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            match error.column.is_empty() {
                true => write!(f, "row {}: {}", error.row, error.reason)?,
                false => write!(f, "row {}: {}: {}", error.row, error.column, error.reason)?,
            }
        }
        Ok(())
    }
}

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
    /// Designation in the wiring diagram (`-B12`), empty for none.
    pub device: String,
    /// The drawing sheet/page, empty for none.
    pub sheet: String,
    /// A data type the list gives (an `.sdf`'s, or a template `Type` other
    /// than the address's own width type), empty for none.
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
    /// The header columns read, or the symbol table's fixed columns.
    pub columns: String,
    /// How the columns were found.
    pub found: Found,
    pub rows: Vec<IoRow>,
    pub skipped: Vec<Skipped>,
    pub duplicates: Vec<Duplicate>,
    /// Template rows left with neither Tag nor Description: not an entry
    /// anywhere, only counted.
    pub blank: usize,
    /// Rows naming a block (a symbol table's FC, DB): no IO, counted only.
    pub blocks: usize,
}

/// How the columns of a list were found.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// The strict template header.
    #[default]
    Header,
    /// A symbol table (`.sdf`): its columns are fixed.
    Sdf,
    /// A STEP 7 fixed-width symbol table export (`Symbols.asc`): its columns are fixed.
    Asc,
}

impl Found {
    pub fn code(self) -> &'static str {
        match self {
            Found::Header => "header",
            Found::Sdf => "sdf",
            Found::Asc => "asc",
        }
    }
}

/// Fixed columns of a STEP 7 symbol table; the strict template has no
/// column numbers of its own.
#[derive(Debug, Clone, Copy)]
struct Columns {
    address: usize,
    name: Option<usize>,
    comment: Option<usize>,
    data_type: Option<usize>,
}

/// The elementary types a template `Type` may give, by the width they take.
const TYPE_WIDTHS: &[(&str, u32)] = &[
    ("BOOL", 1),
    ("BYTE", 8),
    ("CHAR", 8),
    ("WORD", 16),
    ("INT", 16),
    ("S5TIME", 16),
    ("DATE", 16),
    ("DWORD", 32),
    ("DINT", 32),
    ("REAL", 32),
    ("TIME", 32),
    ("TIME_OF_DAY", 32),
    ("TOD", 32),
];

/// The width of a type name, in bits.
fn type_width(ty: &str) -> Option<u32> {
    TYPE_WIDTHS
        .iter()
        .find(|(name, _)| *name == ty)
        .map(|(_, bits)| *bits)
}

/// The width of an address, in bits.
fn address_width(span: &Span) -> Option<u32> {
    match span.width() {
        Width::Bit => Some(1),
        Width::Byte => Some(8),
        Width::Word | Width::Number => Some(16),
        Width::Dword => Some(32),
    }
}

/// Parses `bytes`: an `.sdf` or fixed-width `Symbols.asc` by its name or
/// shape, else the strict template table. Every error is collected.
pub fn parse(file: &str, bytes: &[u8]) -> Result<Parsed, ParseError> {
    let (encoding, body) = encoding_of(bytes);
    if is_sdf(file, bytes) {
        return Ok(sdf(bytes, encoding));
    }
    if is_step7_asc(body) {
        return Ok(asc(body, encoding));
    }
    let (text, _, _) = encoding.decode(body);
    let text = text.into_owned();
    template(&text, encoding.name())
}

/// Trim empty trailing cells (a spreadsheet may save empty trailing columns).
fn trim_trailing(row: &[String]) -> &[String] {
    let mut end = row.len();
    while end > 0 && row[end - 1].trim().is_empty() {
        end -= 1;
    }
    &row[..end]
}

/// The delimiter whose first non-empty row matches the header best.
fn delimiter(text: &str) -> Option<char> {
    let mut best: Option<(char, usize, usize)> = None;
    for delimiter in [';', ',', '\t'] {
        let Some((_, row)) = split(text, delimiter, 1).into_iter().next() else {
            continue;
        };
        let cells = trim_trailing(&row);
        let common = cells
            .iter()
            .zip(HEADER.iter())
            .take_while(|(got, want)| got.trim() == want.trim())
            .count();
        let score = (common, cells.len());
        if best.is_none_or(|(_, best_common, best_len)| score > (best_common, best_len)) {
            best = Some((delimiter, score.0, score.1));
        }
    }
    best.map(|(delimiter, _, _)| delimiter)
}

/// The strict CSV/TSV template.
fn template(text: &str, encoding: &str) -> Result<Parsed, ParseError> {
    let Some(delimiter) = delimiter(text) else {
        return Err(ParseError::one(
            1,
            "header",
            format!(
                "the file has no header row; expected header: {}",
                expected_header()
            ),
        ));
    };
    let rows = split(text, delimiter, usize::MAX);
    let (header_row_no, header_row) = rows.first().expect("delimiter found a non-empty row");
    let data: Vec<(usize, Vec<String>)> = rows
        .iter()
        .skip(1)
        .map(|(n, row)| (*n, row.clone()))
        .collect();
    parse_grid(
        header_row,
        *header_row_no,
        &data,
        encoding,
        delimiter_format(delimiter),
        true,
    )
}

fn delimiter_format(delimiter: char) -> &'static str {
    match delimiter {
        ';' => ";",
        ',' => ",",
        _ => "tab",
    }
}

/// The strict template from a header row and numbered data rows, shared by the
/// CSV/TSV reader and the `.xlsx` reader. `csv` also refuses the values Excel
/// makes of `-B12` when a CSV is saved from a spreadsheet.
pub(crate) fn parse_grid(
    header_row: &[String],
    header_row_no: usize,
    rows: &[(usize, Vec<String>)],
    encoding: &str,
    format: &str,
    csv: bool,
) -> Result<Parsed, ParseError> {
    let header = trim_trailing(header_row);
    let width = validate_header(header, header_row_no)?;
    let mut errors = Vec::new();
    let mut parsed = Parsed {
        encoding: encoding.to_owned(),
        format: format.to_owned(),
        columns: header
            .iter()
            .map(|c| c.trim().to_owned())
            .collect::<Vec<_>>()
            .join(";"),
        found: Found::Header,
        ..Parsed::default()
    };
    let mut seen = std::collections::BTreeMap::<String, usize>::new();
    for (row_no, row) in rows {
        let extra = row
            .get(width..)
            .is_some_and(|rest| rest.iter().any(|c| !c.trim().is_empty()));
        if extra {
            errors.push(RowError {
                row: *row_no,
                column: format!("column {}", width + 1),
                reason: format!(
                    "more cells than columns: the row has more than the {width} columns of the header"
                ),
            });
        }
        let cell = |n: usize| row.get(n).map(|c| one_line(c)).unwrap_or_default();
        let (address, tag, ty, description, device, sheet) =
            (cell(0), cell(1), cell(2), cell(3), cell(4), cell(5));
        if address.is_empty()
            && tag.is_empty()
            && ty.is_empty()
            && description.is_empty()
            && device.is_empty()
            && sheet.is_empty()
        {
            continue;
        }
        if csv {
            for (value, column) in [(&tag, "Tag"), (&device, "Device")] {
                if matches!(value.trim(), "#NAME?" | "0" | "#REF!") {
                    errors.push(RowError {
                        row: *row_no,
                        column: column.into(),
                        reason: format!(
                            "Excel saved \"{value}\" for a cell meant as text; use the .xlsx template (it keeps text), or quote it as text in CSV"
                        ),
                    });
                }
            }
        }
        let mut key = None;
        match address::parse(&address) {
            Ok(read) => {
                if let Some(first) = seen.get(&read) {
                    errors.push(RowError {
                        row: *row_no,
                        column: "Address".into(),
                        reason: format!("address {read} is listed twice (first at row {first})"),
                    });
                } else {
                    seen.insert(read.clone(), *row_no);
                }
                key = Some(read);
            }
            Err(Refusal::Block) => errors.push(RowError {
                row: *row_no,
                column: "Address".into(),
                reason: format!("'{address}' is a block, not an IO address"),
            }),
            Err(Refusal::Unreadable(reason)) => errors.push(RowError {
                row: *row_no,
                column: "Address".into(),
                reason,
            }),
        }
        let ty = ty.trim().to_ascii_uppercase();
        let timer_ok = ty == "TIMER"
            && key
                .as_deref()
                .and_then(Span::of)
                .is_some_and(|span| span.area() == "T");
        let counter_ok = ty == "COUNTER"
            && key
                .as_deref()
                .and_then(Span::of)
                .is_some_and(|span| span.area() == "C");
        if !timer_ok && !counter_ok {
            match type_width(&ty) {
                None => errors.push(RowError {
                    row: *row_no,
                    column: "Type".into(),
                    reason: match ty.is_empty() {
                        true => "no Type (expected BOOL, BYTE, WORD or DWORD for the width)".into(),
                        false => format!("unknown type \"{ty}\""),
                    },
                }),
                Some(bits) => {
                    if let Some(span) = key.as_deref().and_then(Span::of)
                        && let Some(address_bits) = address_width(&span)
                        && address_bits != bits
                    {
                        errors.push(RowError {
                            row: *row_no,
                            column: "Type".into(),
                            reason: format!(
                                "type {ty} is {}; address {} is {}",
                                bit_count(bits),
                                key.as_deref().unwrap_or_default(),
                                bit_count(address_bits)
                            ),
                        });
                    }
                }
            }
        }
        if tag.is_empty() && description.is_empty() && (!device.is_empty() || !sheet.is_empty()) {
            errors.push(RowError {
                row: *row_no,
                column: match device.is_empty() {
                    true => "Sheet".into(),
                    false => "Device".into(),
                },
                reason: "text in Device or Sheet without a Tag or Description".into(),
            });
        }
        if tag.is_empty() && description.is_empty() {
            // not filled in yet: no entry, only counted
            parsed.blank += 1;
            continue;
        }
        if let Some(key) = key {
            parsed.rows.push(IoRow {
                line: *row_no,
                data_type: given_type(&ty, &key),
                key,
                tag,
                comment: description,
                device,
                sheet,
            });
        }
    }
    if !errors.is_empty() {
        return Err(ParseError { errors });
    }
    Ok(parsed)
}

/// `n bits`, or `1 bit`.
fn bit_count(bits: u32) -> String {
    match bits {
        1 => "1 bit".into(),
        n => format!("{n} bits"),
    }
}

/// Checks the strict header and gives its column count (6 to 9).
fn validate_header(cells: &[String], line: usize) -> Result<usize, ParseError> {
    let got: Vec<&str> = cells.iter().map(|c| c.trim()).collect();
    if got.len() >= REQUIRED_COLUMNS
        && got.len() <= HEADER.len()
        && got
            .iter()
            .zip(HEADER.iter())
            .all(|(got, want)| *got == *want)
    {
        return Ok(got.len());
    }
    for i in 0..got.len().max(HEADER.len()) {
        let expected = HEADER.get(i).copied();
        let actual = got.get(i).copied();
        if expected == actual {
            continue;
        }
        let (column, detail) = match (expected, actual) {
            (Some(expected), Some(actual)) => (
                expected.to_owned(),
                format!("column {} is \"{actual}\", expected \"{expected}\"", i + 1),
            ),
            (Some(expected), None) => (
                expected.to_owned(),
                format!("column {} is missing, expected \"{expected}\"", i + 1),
            ),
            (None, Some(actual)) => (
                format!("column {}", i + 1),
                format!(
                    "column {} is \"{actual}\", the header ends at column {}",
                    i + 1,
                    HEADER.len()
                ),
            ),
            (None, None) => unreachable!("loop bound"),
        };
        return Err(ParseError::one(
            line,
            column,
            format!("expected header: {}; {detail}", expected_header()),
        ));
    }
    if got.len() < REQUIRED_COLUMNS {
        return Err(ParseError::one(
            line,
            HEADER[got.len()],
            format!(
                "expected header: {}; column {} is missing, expected \"{}\"",
                expected_header(),
                got.len() + 1,
                HEADER[got.len()]
            ),
        ));
    }
    Ok(got.len())
}

/// The rows of a STEP 7 symbol table (`fill_tables`): the old reading of
/// `.sdf` and `.asc` stays as it was.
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
            device: String::new(),
            sheet: String::new(),
        });
    }
}

/// The type a type cell gives the address `key`: an elementary type in any
/// case, empty when it is the width the address has anyway (`WORD` for
/// `PQW 256`) or names none.
fn given_type(cell: &str, key: &str) -> String {
    let ty = cell.trim().to_ascii_uppercase();
    match type_width(&ty).is_some() && ty != crate::symbols::symbol_type(key) {
        true => ty,
        false => String::new(),
    }
}

/// The text as one line, blanks collapsed.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `text` split into at most `limit` non-empty rows of fields: a field may
/// be quoted, hold the delimiter, a doubled quote and a line break; a row
/// carries its number as the spreadsheet shows it (a line break inside a
/// quoted cell does not move the next row).
fn split(text: &str, delimiter: char, limit: usize) -> Vec<(usize, Vec<String>)> {
    let (mut rows, mut row, mut field) = (Vec::new(), Vec::new(), String::new());
    let (mut record, mut quoted, mut chars) = (1, false, text.chars().peekable());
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
                    rows.push((record, std::mem::take(&mut row)));
                }
                row.clear();
                record += 1;
                if rows.len() >= limit {
                    return rows;
                }
            }
            (c, _) => field.push(c),
        }
    }
    row.push(field);
    if row.iter().any(|f| !f.trim().is_empty()) {
        rows.push((record, row));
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
