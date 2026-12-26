//! An S7 program's symbol table in the sync folder: `view/<plc>/Symbols/Symbols.sdf`, the path and
//! format of sclbench's folder view (`<plc>/Symbols/Symbols.sdf`), so one tool reads both.
//!
//! STEP 7 → disk: the rows of the program's `SYMLIST.DBF`, read from the project files
//! (`sclbench_s7p::symbol_rows`), written as STEP 7's `SymbolTable.Export` writes them, a quote
//! in a field as it is (on the VM the export of a test project of 563 symbols equalled the table's
//! records written so, row for row and byte for byte; a comment with quotes too), but
//! sorted by address: STEP 7 exports in the table's record order, which an import reshuffles
//! (seen on the VM: the records of a table after `Import` in no order of name, address or input),
//! so its own order would make a diff of every change. The bytes stay as the table has them: read
//! and written as cp1252, whatever code page the PC that typed them had.
//!
//! Disk → STEP 7: `SymbolTable.Import(file, flag)` with the rows that changed. What a flag does
//! with a row whose name or address the table has (VM, a table of six rows and a file changing
//! each kind):
//!
//! | flag | same name, new address | same address, new name | both, new type or comment | new row |
//! |------|------------------------|------------------------|---------------------------|---------|
//! | 0 (3, 4 alike) | a second row of that name | a second row at that address | a second row | added |
//! | 1 | the row moves to the address | a second row at that address | the row changes | added |
//! | 2 | a second row of that name | the row is renamed | the row changes | added |
//!
//! So a row renamed at its address goes in with flag 2, every other changed or new row with flag
//! 1; a row the file lacks stays in STEP 7, as COM offers no way to delete one symbol (the table
//! has `Import`, `Export` and `Remove` of the whole table, no `Symbols` collection).

use crate::blocks::encode_cp1252;
use crate::sync::File;
use sclbench_awl::{SDF_WIDTHS, sdf_line, step7_sdf_fields};
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// One symbol, its fields without their padding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub address: String,
    pub data_type: String,
    pub comment: String,
}

/// The import mode of `SymbolTable.Import` (`S7SymImportFlags`), see the module's table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportFlag {
    /// 1: a row of the same name takes the file's address, type and comment.
    NameLeading = 1,
    /// 2: a row at the same address takes the file's name, type and comment.
    AddressLeading = 2,
}

impl ImportFlag {
    pub fn code(self) -> u8 {
        self as u8
    }
}

fn compact(s: &str) -> String {
    s.split_whitespace()
        .collect::<String>()
        .to_ascii_uppercase()
}

impl Row {
    fn of_fields(fields: [&[u8]; 4]) -> Row {
        let text = |b: &[u8]| {
            let b = b.split(|c| *c == 0).next().unwrap_or_default();
            crate::blocks::decode_cp1252(b).trim_end().to_string()
        };
        Row {
            name: text(fields[0]).trim_start().to_string(),
            address: text(fields[1]),
            data_type: text(fields[2]),
            comment: text(fields[3]),
        }
    }

    /// The address as compared: `M 1.0` and `m       1.0` are one.
    pub fn address_key(&self) -> String {
        compact(&self.address)
    }

    /// The row as STEP 7 holds it, spelling aside: its name, address, type and comment.
    pub fn same(&self, other: &Row) -> bool {
        self.name == other.name
            && self.address_key() == other.address_key()
            && compact(&self.data_type) == compact(&other.data_type)
            && self.comment == other.comment
    }

    /// `Motor_on (Q 4.0)` for a report.
    pub fn label(&self) -> String {
        format!(
            "{} ({})",
            self.name,
            self.address
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        )
    }

    fn line(&self) -> String {
        let fields = [&self.name, &self.address, &self.data_type, &self.comment];
        sdf_line(fields.map(String::as_str))
    }
}

impl Row {
    /// A `SYMLIST.DBF` record's row; `None` for a record without a name.
    pub fn from_symlist(r: &sclbench_s7p::SymbolRow) -> Option<Row> {
        let row = Row::of_fields([&r.name, &r.address, &r.data_type, &r.comment]);
        (!row.name.is_empty()).then_some(row)
    }
}

/// A program's table as the sync keeps it: its rows, the view's text, and a stamp that changes
/// only when the text does (a reshuffle of the records is no change).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub rows: Vec<Row>,
    pub text: String,
    pub stamp: String,
}

impl Table {
    /// The stamp is the text's hash, read from the files or exported through COM alike.
    pub fn new(rows: Vec<Row>) -> Table {
        let text = render(&rows);
        let mut h = crate::util::Sha256::new();
        h.update(text.as_bytes());
        Table {
            stamp: format!("sdf:{}", h.finish_hex()),
            rows,
            text,
        }
    }
}

/// Area, number, bit of an address (`MW`, 10, none), for the order of the rows.
fn address_order(address: &str) -> (String, u64, i64) {
    let a = compact(address);
    let digits = a.find(|c: char| c.is_ascii_digit()).unwrap_or(a.len());
    let (area, number) = a.split_at(digits);
    let (byte, bit) = number.split_once('.').unwrap_or((number, ""));
    (
        area.to_string(),
        byte.parse().unwrap_or(u64::MAX),
        bit.parse().unwrap_or(-1),
    )
}

fn row_order(a: &Row, b: &Row) -> Ordering {
    address_order(&a.address)
        .cmp(&address_order(&b.address))
        .then_with(|| a.name.cmp(&b.name))
        .then_with(|| a.data_type.cmp(&b.data_type))
        .then_with(|| a.comment.cmp(&b.comment))
}

/// The view's text of a table: one SDF row per symbol, sorted by address (area, number, bit) then
/// name, LF line ends (the file on disk has CRLF).
pub fn render(rows: &[Row]) -> String {
    let mut sorted: Vec<&Row> = rows.iter().collect();
    sorted.sort_by(|a, b| row_order(a, b));
    sorted
        .iter()
        .map(|r| r.line().replace("\r\n", "\n"))
        .collect()
}

/// An SDF file's text (from disk) as rows, each read as STEP 7's import reads it (a quote inside a
/// field is part of it); a malformed line, a field longer than STEP 7 holds, or a character cp1252
/// lacks makes it unreadable as a whole: nothing goes into STEP 7 from it.
pub fn parse(text: &str) -> Result<Vec<Row>, String> {
    let bytes = encode_cp1252(text)
        .map_err(|c| format!("the character {c:?} has no place in STEP 7's code page (cp1252)"))?;
    let mut rows = Vec::new();
    for (i, line) in bytes.split(|b| *b == b'\n').enumerate() {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let fields = step7_sdf_fields(line).ok_or_else(|| {
            format!(
                "line {}: not an SDF row (four quoted fields, \",\" between)",
                i + 1
            )
        })?;
        let row = Row::of_fields(fields);
        let values = [&row.name, &row.address, &row.data_type, &row.comment];
        for ((value, width), what) in values.iter().zip(SDF_WIDTHS).zip(FIELDS) {
            if value.chars().count() > width {
                return Err(format!(
                    "line {}: the {what} is longer than STEP 7 holds ({width} characters)",
                    i + 1
                ));
            }
        }
        if row.name.is_empty() {
            return Err(format!("a row without a name, at {}", row.address));
        }
        rows.push(row);
    }
    Ok(rows)
}

const FIELDS: [&str; 4] = ["name", "address", "type", "comment"];

/// The file the import of `rows` reads: SDF with CRLF, in cp1252.
pub fn import_bytes(rows: &[Row]) -> Result<Vec<u8>, char> {
    encode_cp1252(&rows.iter().map(Row::line).collect::<String>())
}

/// What goes into STEP 7, and with which flag: the file's rows STEP 7 lacks as they are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// Renamed at their address: flag 2.
    pub by_address: Vec<Row>,
    /// Every other changed or new row: flag 1.
    pub by_name: Vec<Row>,
    /// `(old name, new name)` of each row renamed at its address.
    pub renamed: Vec<(String, String)>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.by_address.is_empty() && self.by_name.is_empty()
    }
}

/// The imports that make `table` hold `file`'s rows (see the module's table of flags).
pub fn plan(table: &[Row], file: &[Row]) -> Plan {
    let mut p = Plan::default();
    for r in file.iter().filter(|r| !table.iter().any(|t| t.same(r))) {
        let named = table.iter().any(|t| t.name == r.name);
        let holder = table
            .iter()
            .find(|t| t.address_key() == r.address_key() && t.name != r.name);
        match holder {
            Some(old) if !named => {
                p.renamed.push((old.name.clone(), r.name.clone()));
                p.by_address.push(r.clone());
            }
            _ => p.by_name.push(r.clone()),
        }
    }
    p
}

/// Where STEP 7's table and the file still differ: the file's rows STEP 7 lacks, STEP 7's rows the
/// file lacks (each row counted as often as it occurs); and STEP 7's rows the file has, as STEP 7
/// spells them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mismatch {
    pub not_in_step7: Vec<Row>,
    pub only_in_step7: Vec<Row>,
    pub matched: Vec<Row>,
}

impl Mismatch {
    pub fn is_empty(&self) -> bool {
        self.not_in_step7.is_empty() && self.only_in_step7.is_empty()
    }
}

pub fn mismatch(table: &[Row], file: &[Row]) -> Mismatch {
    let mut left: Vec<Option<&Row>> = table.iter().map(Some).collect();
    let (mut not_in_step7, mut matched) = (Vec::new(), Vec::new());
    for r in file {
        match left.iter_mut().find(|t| t.is_some_and(|t| t.same(r))) {
            Some(slot) => matched.extend(slot.take().cloned()),
            None => not_in_step7.push(r.clone()),
        }
    }
    Mismatch {
        not_in_step7,
        only_in_step7: left.into_iter().flatten().cloned().collect(),
        matched,
    }
}

/// `a (M 1.0), b (M 1.1)`, at most `n` of them.
pub fn labels(rows: &[Row], n: usize) -> String {
    let shown: Vec<String> = rows.iter().take(n).map(Row::label).collect();
    match rows.len().saturating_sub(n) {
        0 => shown.join(", "),
        more => format!("{} (+{more} more)", shown.join(", ")),
    }
}

fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Whether a source's text names the symbol `name`: in quotes (`"Motor on"`), or, for a name
/// that is an identifier, as a whole word in any case.
pub fn mentions(text: &str, name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let lower = text.to_lowercase();
    let quoted = format!("\"{}\"", name.to_lowercase());
    if lower.contains(&quoted) {
        return true;
    }
    if !is_identifier(name) {
        return false;
    }
    let want = name.to_ascii_lowercase();
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    lower.match_indices(&want).any(|(i, _)| {
        let before = lower[..i].chars().next_back();
        let after = lower[i + want.len()..].chars().next();
        !before.is_some_and(word) && !after.is_some_and(word)
    })
}

/// The sources (`name -> file`) whose text names one of the renamed symbols' old names:
/// `old -> new: source, source`.
pub fn renamed_uses<'a>(
    renamed: &[(String, String)],
    sources: impl Iterator<Item = (&'a str, &'a File)> + Clone,
) -> Vec<String> {
    let mut out = Vec::new();
    for (old, new) in renamed {
        let users: Vec<&str> = sources
            .clone()
            .filter(|(_, f)| mentions(&f.text, old))
            .map(|(name, _)| name)
            .collect();
        if !users.is_empty() {
            out.push(format!("{old} -> {new}: {}", users.join(", ")));
        }
    }
    out
}

/// A build's table laid over the table the project holds: the build's rows, and each row of
/// `held` whose address and name the build has neither. COM deletes no symbol, so such a row stays
/// in STEP 7 whatever the file says (the symbol STEP 7 adds with a system block copied from its
/// Standard Library, which no build names: holdout D, 12-11); left out of the view, it would read
/// as a deletion the import cannot do.
pub fn laid_over(build: &[Row], held: &[Row]) -> Vec<Row> {
    let keep = held.iter().filter(|h| {
        !build
            .iter()
            .any(|b| b.address_key() == h.address_key() || b.name == h.name)
    });
    build.iter().chain(keep).cloned().collect()
}

/// Rows by address key, to tell a row's old name in a report.
pub fn by_address(rows: &[Row]) -> BTreeMap<String, Vec<&Row>> {
    let mut out: BTreeMap<String, Vec<&Row>> = BTreeMap::new();
    for r in rows {
        out.entry(r.address_key()).or_default().push(r);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, address: &str, data_type: &str, comment: &str) -> Row {
        Row {
            name: name.into(),
            address: address.into(),
            data_type: data_type.into(),
            comment: comment.into(),
        }
    }

    /// The rows sorted by address, padded as STEP 7 exports them.
    #[test]
    fn a_table_renders_sorted_by_address() {
        let rows = [
            row("speed", "MW     10", "INT", ""),
            row("pump", "Q       4.0", "BOOL", "says \"on\""),
            row("b", "M      10.1", "BOOL", ""),
            row("a", "M       2.7", "BOOL", ""),
            row("Motor", "FB     10", "FB     10", ""),
        ];
        let text = render(&rows);
        let names: Vec<&str> = text
            .lines()
            .map(|l| l[1..].split('"').next().unwrap().trim_end())
            .collect();
        assert_eq!(names, ["Motor", "a", "b", "speed", "pump"]);
        assert!(text.ends_with("\"\n") && !text.contains('\r'));
        let pump = text.lines().last().unwrap();
        assert!(pump.ends_with(&format!("\"says \"on\"{}\"", " ".repeat(71))));
        let back = parse(&text).unwrap();
        assert_eq!(back.len(), rows.len());
        assert!(rows.iter().all(|r| back.iter().any(|b| b == r)));
    }

    /// The build's rows win; a held row stays only where the build has neither its address nor
    /// its name (a renamed row is not kept twice).
    #[test]
    fn a_build_table_is_laid_over_the_held_one() {
        let build = [
            row("Pump_on", "Q 4.0", "BOOL", "new"),
            row("Hdr", "FB 107", "FB 107", ""),
        ];
        let held = [
            row("Pump", "Q       4.0", "BOOL", ""),
            row("FB107", "FB    107", "FB    107", ""),
            row("TON", "SFB     4", "SFB     4", "IEC timer"),
            row("Hdr", "FB 9", "FB 9", ""),
        ];
        let laid = laid_over(&build, &held);
        let names: Vec<&str> = laid.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Pump_on", "Hdr", "TON"]);
        assert_eq!(laid_over(&build, &[]), build);
    }

    #[test]
    fn a_malformed_file_is_refused() {
        // (text, the reason starts with)
        let cases = [
            ("\"a\",\"M 0.0\",\"BOOL\"\n", "line 1"),
            ("\"a\",\"M 0.0\",\"BOOL\",\"\"\nnot a row\n", "line 2"),
            ("\"\",\"M 0.0\",\"BOOL\",\"\"\n", "a row without a name"),
            (
                "\"a\",\"M 0.0\",\"BOOL\",\"\"\n\"b\",\"M 0.0\",\"BOOL\",\"\"\n\"x\"\n",
                "line 3",
            ),
            ("\"a\",\"M 0.0\",\"BOOL\",\"\u{0416}\"\n", "the character"),
        ];
        let long = format!("\"a\",\"M 0.0\",\"BOOL\",\"{}\"\n", "x".repeat(81));
        assert!(parse(&long).unwrap_err().contains("comment is longer"));
        // a quote inside a field is the field's, as STEP 7 reads it
        let quoted = parse("\"a\",\"M 0.0\",\"BOOL\",\"say \"hi\", \"\"x\"\"   \"\r\n").unwrap();
        assert_eq!(quoted[0].comment, "say \"hi\", \"\"x\"\"");
        for (text, want) in cases {
            let e = parse(text).unwrap_err();
            assert!(e.starts_with(want), "{text:?}: {e}");
        }
        assert_eq!(parse("").unwrap(), []);
    }

    /// Each kind of change against a table of four rows: which flag carries it.
    #[test]
    fn a_plan_picks_the_flag_per_row() {
        let table = [
            row("s1", "M       0.0", "BOOL", "c1"),
            row("s2", "M       0.1", "BOOL", "c2"),
            row("s3", "MW     10", "WORD", "c3"),
            row("s4", "M       0.3", "BOOL", "c4"),
        ];
        let file = [
            row("s1", "M 1.0", "BOOL", "c1"),    // moved: by name
            row("s2new", "M 0.1", "BOOL", "c2"), // renamed: by address
            row("s3", "MW 10", "INT", "c3x"),    // retyped: by name
            row("s4", "m 0.3", "bool", "c4"),    // spelled otherwise: nothing
            row("s5", "M 2.0", "BOOL", "c5"),    // new: by name
        ];
        let p = plan(&table, &file);
        let names = |rows: &[Row]| rows.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&p.by_address), ["s2new"]);
        assert_eq!(names(&p.by_name), ["s1", "s3", "s5"]);
        assert_eq!(p.renamed, [("s2".to_string(), "s2new".to_string())]);
        assert!(plan(&table, &table).is_empty());
    }

    #[test]
    fn a_mismatch_counts_rows() {
        let a = row("a", "M 0.0", "BOOL", "");
        let b = row("b", "M 0.1", "BOOL", "");
        let m = mismatch(&[a.clone(), b.clone()], &[a.clone(), a.clone()]);
        assert_eq!(m.not_in_step7, std::slice::from_ref(&a));
        assert_eq!(m.only_in_step7, std::slice::from_ref(&b));
        // the rows matched as STEP 7 spells them
        let spelled = row("a", "M       0.0", "BOOL", "");
        let m = mismatch(std::slice::from_ref(&spelled), std::slice::from_ref(&a));
        assert!(m.is_empty());
        assert_eq!(m.matched, [spelled]);
        assert!(mismatch(&[a.clone(), b.clone()], &[b, a]).is_empty());
    }

    #[test]
    fn a_source_mentions_a_name() {
        // (text, name, mentions)
        let cases = [
            ("x := \"Motor on\";", "Motor on", true),
            ("x := \"motor ON\";", "Motor on", true),
            ("x := Motor_on AND y;", "motor_on", true),
            ("x := Motor_on2;", "Motor_on", false),
            ("x := \"Motor_on\".q;", "Motor_on", true),
            ("x := Motor on;", "Motor on", false),
            ("// nothing", "", false),
        ];
        for (text, name, want) in cases {
            assert_eq!(mentions(text, name), want, "{text:?} {name:?}");
        }
    }

    #[test]
    fn rows_come_from_symlist_bytes() {
        let f = [
            "SetClock                ".as_bytes(),
            b"SFC     0   ",
            b"SFC     0 ",
            &[b' '; 80],
        ];
        let r = Row::of_fields(f);
        assert_eq!(r, row("SetClock", "SFC     0", "SFC     0", ""));
        assert_eq!(r.label(), "SetClock (SFC 0)");
        let cp = Row::of_fields([b"t\xe4st", b"M 0.0", b"BOOL\0\0", b"\xd1\xb8"]);
        assert_eq!(cp.name, "t\u{e4}st");
        assert_eq!(cp.data_type, "BOOL");
        // bytes valid as UTF-8 are still cp1252 (a Russian comment's "\u{0451}" is 0xB8)
        assert_eq!(cp.comment, "\u{d1}\u{b8}");
        assert_eq!(import_bytes(&[cp]).unwrap()[1..5], *b"t\xe4st");
    }
}
