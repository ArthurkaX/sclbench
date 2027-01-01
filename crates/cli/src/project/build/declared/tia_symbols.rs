//! Block and peripheral symbols in the texts `build --target tia` writes.
//!
//! STEP 7 sources name blocks and I/O by the program's symbol table
//! (`"ZZ#D"`, `"##RDSYSST"`, `"PEW78"`). TIA Portal names an imported block
//! after its number (`"DB20"`, `"FC10"`, `"FB5"`, `"UDT5"`) and its tags by
//! address; a peripheral symbol has no TIA tag (`:P`). Rewrite only those
//! symbols, in code and in quoted block references of DB/UDT headers and
//! declarations, leaving local names, members, comments, strings, metadata
//! lines and ordinary tags alone.

use crate::project::view::ProgramView;
use crate::symbols::TableRow;
use sclbench_decl::{Comments, Kind, lexemes};
use sclbench_lift::tia_address_for_symbol;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlockKind {
    Db,
    Fc,
    Fb,
    Udt,
    Ob,
    Sfc,
    Sfb,
}

impl BlockKind {
    fn from_prefix(prefix: &str) -> Option<Self> {
        Some(match prefix {
            "DB" => Self::Db,
            "FC" => Self::Fc,
            "FB" => Self::Fb,
            "UDT" => Self::Udt,
            "OB" => Self::Ob,
            "SFC" => Self::Sfc,
            "SFB" => Self::Sfb,
            _ => return None,
        })
    }

    fn prefix(self) -> &'static str {
        match self {
            Self::Db => "DB",
            Self::Fc => "FC",
            Self::Fb => "FB",
            Self::Udt => "UDT",
            Self::Ob => "OB",
            Self::Sfc => "SFC",
            Self::Sfb => "SFB",
        }
    }

    fn is_system(self) -> bool {
        matches!(self, Self::Sfc | Self::Sfb)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BlockTarget {
    kind: BlockKind,
    number: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PeripheralKind {
    IByte,
    IWord,
    IDword,
    QByte,
    QWord,
    QDword,
}

impl PeripheralKind {
    fn stl_prefix(self) -> &'static str {
        match self {
            Self::IByte => "PIB",
            Self::IWord => "PIW",
            Self::IDword => "PID",
            Self::QByte => "PQB",
            Self::QWord => "PQW",
            Self::QDword => "PQD",
        }
    }

    fn scl_area(self) -> &'static str {
        match self {
            Self::IByte => "IB",
            Self::IWord => "IW",
            Self::IDword => "ID",
            Self::QByte => "QB",
            Self::QWord => "QW",
            Self::QDword => "QD",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Peripheral {
    kind: PeripheralKind,
    number: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SourceKind {
    Stl,
    Scl,
    Db,
    Udt,
}

impl SourceKind {
    fn of_file(file: &str) -> Self {
        let lower = file.to_ascii_lowercase();
        if lower.ends_with(".awi") || lower.ends_with(".awl") {
            Self::Stl
        } else if lower.ends_with(".scl") {
            Self::Scl
        } else if lower.ends_with(".db") {
            Self::Db
        } else {
            Self::Udt
        }
    }

    fn is_stl(self) -> bool {
        matches!(self, Self::Stl)
    }
}

/// The symbols of one program that the TIA texts rewrite, by upper-case
/// symbol name.
#[derive(Clone, Debug, Default)]
pub(in crate::project::build) struct TiaSymbols {
    blocks: BTreeMap<String, BlockTarget>,
    peripherals: BTreeMap<String, Peripheral>,
    /// Symbols the build added to type untyped words, mapped to the SCL
    /// address spelling `tia_address_for_symbol` gives them (a peripheral to
    /// its key). Only these are also replaced without quotes: any other bare
    /// word may be a local variable of the same name.
    added: BTreeMap<String, String>,
}

impl TiaSymbols {
    pub(in crate::project::build) fn of(program: &ProgramView) -> Self {
        let mut out = Self::default();
        for (symbol, block) in program.blocks_by_symbol() {
            if let Some(target) = parse_block_target(&block) {
                out.insert_block(&symbol, target);
            }
        }
        for row in program.sdf_rows() {
            out.add_row(&row);
        }
        for symbol in program.layer_symbols() {
            if let Some(target) = parse_block_target(symbol.key) {
                out.insert_block(symbol.name, target);
            }
            if let Some(peripheral) = parse_peripheral(symbol.key) {
                out.insert_peripheral(symbol.name, peripheral);
            }
        }
        for (name, key) in program.added_symbols() {
            let Some(address) = tia_address_for_symbol(key) else {
                continue;
            };
            out.insert_added(name, key, address);
        }
        out
    }

    fn insert_block(&mut self, symbol: &str, target: BlockTarget) {
        let symbol = symbol.trim();
        if !symbol.is_empty() && !symbol.contains('"') {
            self.blocks.insert(symbol.to_ascii_uppercase(), target);
        }
    }

    fn insert_peripheral(&mut self, symbol: &str, peripheral: Peripheral) {
        let symbol = symbol.trim();
        if !symbol.is_empty() && !symbol.contains('"') {
            self.peripherals
                .insert(symbol.to_ascii_uppercase(), peripheral);
        }
    }

    /// A peripheral keeps its key: its spelling depends on the language.
    fn insert_added(&mut self, name: &str, key: &str, address: String) {
        let value = parse_peripheral(key).map_or(address, |_| key.to_owned());
        self.added.insert(name.trim().to_ascii_uppercase(), value);
    }

    fn add_row(&mut self, row: &TableRow) {
        if let Some(target) = parse_block_target(&row.address) {
            self.insert_block(&row.name, target);
        }
        if let Some(peripheral) = parse_peripheral(&row.address) {
            self.insert_peripheral(&row.name, peripheral);
        }
    }

    /// Whether the program names any block or peripheral symbol this module
    /// can rewrite; an empty table leaves every written text as it was.
    pub(in crate::project::build) fn is_empty(&self) -> bool {
        self.blocks.is_empty() && self.peripherals.is_empty() && self.added.is_empty()
    }

    /// Rewrites every text of `texts` (block name -> file, text) in place.
    pub(in crate::project::build) fn rewrite(
        &self,
        texts: &mut BTreeMap<String, (String, String)>,
    ) {
        if self.is_empty() {
            return;
        }
        for (file, text) in texts.values_mut() {
            *text = self.rewrite_text(file, text);
        }
    }

    #[cfg(test)]
    fn from_parts(
        blocks: impl IntoIterator<Item = (&'static str, &'static str)>,
        peripherals: impl IntoIterator<Item = (&'static str, &'static str)>,
        added: impl IntoIterator<Item = (&'static str, &'static str)>,
    ) -> Self {
        let mut out = Self::default();
        for (symbol, target) in blocks {
            if let Some(target) = parse_block_target(target) {
                out.insert_block(symbol, target);
            }
        }
        for (symbol, peripheral) in peripherals {
            if let Some(peripheral) = parse_peripheral(peripheral) {
                out.insert_peripheral(symbol, peripheral);
            }
        }
        for (symbol, address) in added {
            out.insert_added(symbol, address, address.to_owned());
        }
        out
    }

    fn rewrite_text(&self, file: &str, text: &str) -> String {
        let source = SourceKind::of_file(file);
        let bytes = text.as_bytes();
        let mut out = String::with_capacity(text.len());
        let mut copied = 0usize;
        for lexeme in lexemes(bytes, Comments::All) {
            let raw = &text[lexeme.start..lexeme.end];
            let replacement = match lexeme.kind {
                Kind::Symbol => self.symbol_replacement(source, text, lexeme.start, raw),
                Kind::Word => self.word_replacement(source, text, lexeme.start, raw),
                _ => None,
            };
            let Some((replacement, start, end)) = replacement else {
                continue;
            };
            out.push_str(&text[copied..start]);
            out.push_str(&replacement);
            copied = end;
        }
        out.push_str(&text[copied..]);
        out
    }

    fn symbol_replacement(
        &self,
        source: SourceKind,
        text: &str,
        start: usize,
        raw: &str,
    ) -> Option<(String, usize, usize)> {
        let inner = raw.strip_prefix('"')?.strip_suffix('"')?;
        if is_local_or_member(text, start) || is_metadata_line(text, start) {
            return None;
        }
        let key = inner.to_ascii_uppercase();
        if let Some(target) = self.blocks.get(&key) {
            let value = block_text(*target, source, text, start + raw.len());
            return Some((value, start, start + raw.len()));
        }
        if let Some(peripheral) = self.peripherals.get(&key) {
            return Some((
                peripheral_text(*peripheral, source),
                start,
                start + raw.len(),
            ));
        }
        self.added_replacement(source, start, raw, inner)
    }

    fn added_replacement(
        &self,
        source: SourceKind,
        start: usize,
        raw: &str,
        name: &str,
    ) -> Option<(String, usize, usize)> {
        let address = self.added.get(&name.to_ascii_uppercase())?;
        let value = match parse_peripheral(address) {
            Some(peripheral) => peripheral_text(peripheral, source),
            None => address.clone(),
        };
        Some((value, start, start + raw.len()))
    }

    fn word_replacement(
        &self,
        source: SourceKind,
        text: &str,
        start: usize,
        raw: &str,
    ) -> Option<(String, usize, usize)> {
        if is_metadata_line(text, start) {
            return None;
        }
        self.added_replacement(source, start, raw, raw)
    }
}

/// A quoted local name (`#"x"`) and a member after a dot (`."x"`) are not
/// global symbols.
fn is_local_or_member(text: &str, start: usize) -> bool {
    matches!(
        text.as_bytes().get(start.wrapping_sub(1)),
        Some(b'#' | b'.')
    )
}

/// TITLE, NAME, AUTHOR and FAMILY lines are block metadata, never code; a
/// member declared with such a name (`Name : "TYPE_A";`) ends with a semicolon.
fn is_metadata_line(text: &str, offset: usize) -> bool {
    let start = text[..offset].rfind('\n').map_or(0, |at| at + 1);
    let end = text[offset..]
        .find('\n')
        .map_or(text.len(), |at| offset + at);
    let line = text[start..end].trim_start_matches('\u{feff}').trim_start();
    let word_end = line
        .find(|c: char| c.is_whitespace() || c == '=' || c == ':')
        .unwrap_or(line.len());
    let word = line[..word_end].to_ascii_uppercase();
    let rest = line[word_end..].trim_start();
    let separator = matches!(rest.chars().next(), Some('=' | ':')) && !rest.starts_with(":=");
    let declaration = rest.starts_with(':') && rest.contains(';');
    separator && !declaration && matches!(word.as_str(), "TITLE" | "NAME" | "AUTHOR" | "FAMILY")
}

/// Whether a call with parameters follows `offset`: the generated STL writes
/// `CALL "name" (`, SCL writes `"name"(...`).
fn is_call_with_parameters(text: &str, offset: usize) -> bool {
    text.get(offset..)
        .and_then(|rest| rest.chars().find(|c| !c.is_whitespace()))
        == Some('(')
}

fn block_text(target: BlockTarget, source: SourceKind, text: &str, after: usize) -> String {
    if target.kind.is_system() {
        let kind = target.kind.prefix();
        if source.is_stl() {
            if target.kind == BlockKind::Sfc && is_call_with_parameters(text, after) {
                return format!("SFC{:5}", target.number);
            }
            return format!("{kind} {}", target.number);
        }
        return format!("{kind}{}", target.number);
    }
    format!("\"{}{}\"", target.kind.prefix(), target.number)
}

fn peripheral_text(peripheral: Peripheral, source: SourceKind) -> String {
    if source.is_stl() {
        format!("{} {}", peripheral.kind.stl_prefix(), peripheral.number)
    } else {
        format!("%{}{}:P", peripheral.kind.scl_area(), peripheral.number)
    }
}

fn parse_block_target(text: &str) -> Option<BlockTarget> {
    let compact: String = text
        .split_whitespace()
        .collect::<String>()
        .trim_start_matches('"')
        .trim_end_matches('"')
        .to_ascii_uppercase();
    for prefix in ["UDT", "SFB", "SFC", "DB", "FC", "FB", "OB"] {
        let Some(rest) = compact.strip_prefix(prefix) else {
            continue;
        };
        if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let number = rest.parse().ok()?;
        return Some(BlockTarget {
            kind: BlockKind::from_prefix(prefix)?,
            number,
        });
    }
    None
}

fn parse_peripheral(text: &str) -> Option<Peripheral> {
    let compact: String = text
        .trim()
        .trim_start_matches('%')
        .split_whitespace()
        .collect::<String>()
        .to_ascii_uppercase();
    let digits = compact.find(|c: char| c.is_ascii_digit())?;
    let (letters, rest) = compact.split_at(digits);
    let rest = rest.strip_suffix(":P").unwrap_or(rest);
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number = rest.parse().ok()?;
    let kind = match letters {
        "PIB" | "PEB" => PeripheralKind::IByte,
        "PIW" | "PEW" => PeripheralKind::IWord,
        "PID" | "PED" => PeripheralKind::IDword,
        "PQB" | "PAB" => PeripheralKind::QByte,
        "PQW" | "PAW" => PeripheralKind::QWord,
        "PQD" | "PAD" => PeripheralKind::QDword,
        _ => return None,
    };
    Some(Peripheral { kind, number })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rewrite(symbols: &TiaSymbols, file: &str, text: &str) -> String {
        symbols.rewrite_text(file, text)
    }

    #[test]
    fn block_symbols_become_the_target_block_names() {
        let symbols = TiaSymbols::from_parts(
            [
                ("ZZ#D", "DB 20"),
                ("START", "FC 10"),
                ("MOTOR", "FB 5"),
                ("SAMPLE", "UDT 7"),
            ],
            [],
            [],
        );
        let stl = concat!(
            "L \"ZZ#D\".DBW_402;\n",
            "CALL \"START\" (\n",
            "CALL \"MOTOR\" , \"ZZ#D\" (\n",
            "\"SAMPLE\".x := 1;\n",
        );
        let out = rewrite(&symbols, "FC1.awl", stl);
        assert!(out.contains("L \"DB20\".DBW_402;"), "{out}");
        assert!(out.contains("CALL \"FC10\" ("), "{out}");
        assert!(out.contains("CALL \"FB5\" , \"DB20\" ("), "{out}");
        assert!(out.contains("\"UDT7\".x := 1;"), "{out}");

        let scl = "\"MOTOR\"(\"ZZ#D\".x);\n\"ZZ#D\".x := \"START\"();\n";
        let out = rewrite(&symbols, "FB5.scl", scl);
        assert_eq!(out, "\"FB5\"(\"DB20\".x);\n\"DB20\".x := \"FC10\"();\n");
    }

    #[test]
    fn system_block_symbols_render_as_the_no_symbol_build_does() {
        let symbols = TiaSymbols::from_parts(
            [
                ("READ_RECORD", "SFC 59"),
                ("RDSYSST", "SFC 51"),
                ("TIMER", "SFB 4"),
            ],
            [],
            [],
        );
        let stl = concat!(
            "CALL \"RDSYSST\" (\nREQ := TRUE);\n",
            "CALL \"TIMER\" , \"ZZ#D\" (\nIN := TRUE);\n",
            "UC \"READ_RECORD\";\n",
        );
        let out = rewrite(&symbols, "FC1.awl", stl);
        assert!(out.contains("CALL SFC   51 (\n"), "{out}");
        assert!(out.contains("CALL SFB 4 , \"ZZ#D\" (\n"), "{out}");
        assert!(out.contains("UC SFC 59;"), "{out}");

        let scl = concat!(
            "\"RDSYSST\"(REQ := TRUE);\n",
            "tm : \"TIMER\";\n",
            "\"TIMER\"(IN := TRUE);\n",
        );
        let out = rewrite(&symbols, "FB1.scl", scl);
        assert_eq!(out, "SFC51(REQ := TRUE);\ntm : SFB4;\nSFB4(IN := TRUE);\n");
    }

    #[test]
    fn peripheral_symbols_become_the_language_address_spelling() {
        let symbols = TiaSymbols::from_parts(
            [],
            [
                ("LEVEL", "PIW 78"),
                ("PEW 79", "PEW 79"),
                ("VALVE", "PQW 12"),
                ("FLAG", "PQB 4"),
            ],
            [("ADDED_IN", "PIW 80"), ("ADDED_OUT", "PQW 32")],
        );
        let stl = concat!(
            "L \"LEVEL\";\nT \"VALVE\";\nL \"PEW 79\";\nT \"FLAG\";\n",
            "L \"ADDED_IN\";\nT \"ADDED_OUT\";\n",
        );
        let out = rewrite(&symbols, "FC1.awl", stl);
        assert_eq!(
            out,
            "L PIW 78;\nT PQW 12;\nL PIW 79;\nT PQB 4;\nL PIW 80;\nT PQW 32;\n"
        );

        let scl = concat!(
            "x := \"LEVEL\";\ny := \"VALVE\";\nz := \"FLAG\";\n",
            "a := \"ADDED_IN\";\nb := \"ADDED_OUT\";\n",
        );
        let out = rewrite(&symbols, "FC1.scl", scl);
        assert_eq!(
            out,
            "x := %IW78:P;\ny := %QW12:P;\nz := %QB4:P;\na := %IW80:P;\nb := %QW32:P;\n"
        );
    }

    #[test]
    fn quoted_locals_members_comments_strings_and_metadata_are_left_alone() {
        let symbols = TiaSymbols::from_parts(
            [("ZZ#D", "DB 20"), ("START", "FC 10"), ("LEVEL", "PIW 78")],
            [],
            [],
        );
        let cases = [
            ("local", "  #\"START\" := 1;\n"),
            ("member", "  db.\"ZZ#D\" := 2;\n"),
            ("line comment", "  // \"START\" and \"LEVEL\"\n"),
            ("block comment", "  (* \"ZZ#D\" and \"START\" *)\n"),
            ("string", "  msg := 'START \"ZZ#D\"';\n"),
            ("title", "TITLE = \"START\" and \"ZZ#D\"\n"),
            ("name", "NAME : 'START'\n"),
            ("author", "AUTHOR : \"LEVEL\"\n"),
            ("family", "FAMILY : \"ZZ#D\"\n"),
            ("ordinary tag", "  TAG := \"TAG\";\n"),
        ];
        for (case, line) in cases {
            let out = rewrite(&symbols, "FC1.scl", line);
            assert_eq!(out, line, "{case}");
        }
        assert_eq!(
            rewrite(&symbols, "FC1.scl", "NAME := \"START\";\n"),
            "NAME := \"FC10\";\n"
        );
    }

    #[test]
    fn a_bare_word_is_a_local_unless_the_build_added_it() {
        let symbols = TiaSymbols::from_parts(
            [("TYPE_A", "UDT 5")],
            [("LEVEL", "PIW 78")],
            [("ADDED_IN", "PIW 80")],
        );
        assert_eq!(
            rewrite(
                &symbols,
                "FC1.scl",
                "level := \"LEVEL\";\nx.level := ADDED_IN;\n"
            ),
            "level := %IW78:P;\nx.level := %IW80:P;\n"
        );
        assert_eq!(
            rewrite(&symbols, "DB1.db", "  Name : \"TYPE_A\"; // n\n"),
            "  Name : \"UDT5\"; // n\n"
        );
    }

    #[test]
    fn ordinary_input_tags_are_not_peripheral_symbols() {
        assert_eq!(parse_peripheral("IW 78"), None);
        assert_eq!(parse_peripheral("EW 78"), None);
        assert_eq!(parse_peripheral("Q 1.0"), None);
        assert_eq!(
            parse_peripheral("PEW 78"),
            Some(Peripheral {
                kind: PeripheralKind::IWord,
                number: 78
            })
        );
        assert_eq!(
            parse_peripheral("PQW 12"),
            Some(Peripheral {
                kind: PeripheralKind::QWord,
                number: 12
            })
        );
    }

    #[test]
    fn db_and_udt_files_rewrite_quoted_block_references_and_instance_headers() {
        let symbols = TiaSymbols::from_parts(
            [("TYPE_A", "UDT 5"), ("UNIT", "FB 10"), ("INST", "DB 20")],
            [],
            [],
        );
        let db = concat!(
            "DATA_BLOCK \"INST\"\n",
            "VERSION : 0.1\n",
            " \"UNIT\"\n",
            "BEGIN\n",
            "  member : \"TYPE_A\"; // \"TYPE_A\" stays in the comment\n",
            "END_DATA_BLOCK\n",
        );
        let out = rewrite(&symbols, "DB20.db", db);
        assert_eq!(
            out,
            concat!(
                "DATA_BLOCK \"DB20\"\n",
                "VERSION : 0.1\n",
                " \"FB10\"\n",
                "BEGIN\n",
                "  member : \"UDT5\"; // \"TYPE_A\" stays in the comment\n",
                "END_DATA_BLOCK\n",
            )
        );
    }
}
