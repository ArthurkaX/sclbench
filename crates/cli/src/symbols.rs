//! The project symbol table (SYMLIST.DBF) and its use on STL text: block
//! numbers and absolute operands become their quoted symbol names.

use crate::text::encoding_of;
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};

#[derive(Default, Clone)]
pub struct SymbolTable {
    blocks: BTreeMap<(String, u32), String>,
    operands: BTreeMap<String, BTreeSet<String>>,
    /// The table's rows as SYMLIST keeps them, padding trimmed.
    rows: Vec<TableRow>,
    /// Each address key's data type as its first row gives it, empty when
    /// that row has none.
    data_types: BTreeMap<String, String>,
}

/// One row of SYMLIST: the four fields an SDF export writes, whose widths
/// (24, 12, 10, 80) are SYMLIST's field widths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRow {
    pub name: String,
    /// As STEP 7 spells it, `M       1.0`, `DB    315`.
    pub address: String,
    /// As the user gave it: `BOOL`, `INT` for a PIW, `FB    315` for an
    /// instance DB.
    pub data_type: String,
    pub comment: String,
}

impl SymbolTable {
    fn add_dbf(&mut self, dbf: &sclbench_s7p::Dbf) {
        for row in sclbench_s7p::symbol_rows(dbf) {
            let name = symlist_text(&row.name);
            let name = name.trim();
            if name.is_empty() {
                continue;
            }
            let field = |bytes: &[u8]| symlist_text(bytes).trim_end().to_owned();
            self.add(TableRow {
                name: name.to_owned(),
                address: field(&row.address),
                data_type: field(&row.data_type),
                comment: field(&row.comment),
            });
        }
    }

    /// A table of `rows`, as SYMLIST would hold them.
    pub fn of_rows(rows: impl IntoIterator<Item = TableRow>) -> Self {
        let mut table = Self::default();
        for row in rows {
            table.add(row);
        }
        table
    }

    fn add(&mut self, row: TableRow) {
        // A block is named by its address (`DB 8`); its data type is
        // the FB for an instance DB (`FB 12`), which would name the FB.
        if let Some(block) = block_address(&row.address) {
            self.blocks.insert(block, row.name.clone());
        }
        // SYMLIST's _OPIEC stores STEP 7's address spelling (for example,
        // an M bit or a PIW word). Use it directly instead of inferring an
        // area from the undocumented numeric _OPCODE field.
        let address = row
            .address
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_uppercase();
        if is_absolute_operand(&address) {
            self.operands
                .entry(address)
                .or_default()
                .insert(row.name.clone());
        }
        if let Some(key) = symbol_key(&row.address) {
            self.data_types
                .entry(key)
                .or_insert_with(|| row.data_type.trim().to_ascii_uppercase());
        }
        self.rows.push(row);
    }

    /// Every row, in SYMLIST's order.
    pub fn each_row(&self) -> impl Iterator<Item = &TableRow> {
        self.rows.iter()
    }

    /// Whether some row names its address `name`, ignoring case.
    pub fn names_a_row(&self, name: &str) -> bool {
        (self.rows.iter()).any(|row| row.name.trim().eq_ignore_ascii_case(name))
    }

    /// The comments of the rows that have one, by symbol key.
    pub fn comments_by_key(&self) -> BTreeMap<String, &str> {
        (self.rows.iter())
            .filter_map(|row| Some((symbol_key(&row.address)?, row.comment.trim())))
            .filter(|(_, comment)| !comment.is_empty())
            .collect()
    }

    /// Reads every SYMLIST.DBF under the project's YDBs directory. A
    /// project without symbols yields an empty table.
    pub fn for_project(project: &sclbench_s7p::Project) -> Self {
        let mut table = Self::default();
        for path in project.symbol_lists() {
            let Ok(bytes) = project.read(&path) else {
                continue;
            };
            let Ok(dbf) = sclbench_s7p::Dbf::parse(&bytes) else {
                continue;
            };
            table.add_dbf(&dbf);
        }
        table
    }

    /// The table for one block: the symbols the STL editor saved with it
    /// fill the addresses and blocks the project does not name. A project
    /// copied without its symbol table (an oracle run) still shows the
    /// names its blocks were written with; where the project names an
    /// address, its own name stands.
    pub fn with_editor_symbols(&self, symbols: &[sclbench_mc7::EditorSymbol]) -> Cow<'_, Self> {
        let mut table = Cow::Borrowed(self);
        for symbol in symbols {
            match &symbol.operand {
                sclbench_mc7::Operand::Block { kind, number } => {
                    let key = (kind.to_string(), u32::from(*number));
                    if !self.blocks.contains_key(&key) {
                        table.to_mut().blocks.insert(key, symbol.name.clone());
                    }
                }
                operand => {
                    let key = operand.to_string().to_ascii_uppercase();
                    if is_absolute_operand(&key) && !self.operands.contains_key(&key) {
                        table
                            .to_mut()
                            .operands
                            .entry(key)
                            .or_default()
                            .insert(symbol.name.clone());
                    }
                }
            }
        }
        table
    }

    /// The table as typed keys, for decoded instructions to be rendered
    /// with (`Instr::text_named`). Organisation blocks are never an
    /// instruction's operand; an address the table spells some other way
    /// is left out.
    pub fn global(&self) -> sclbench_mc7::GlobalSymbols {
        let mut global = sclbench_mc7::GlobalSymbols::default();
        for ((kind, number), name) in &self.blocks {
            if let (Some(kind), Ok(number)) = (block_kind(kind), u16::try_from(*number)) {
                global.name_block(kind, number, name.clone());
            }
        }
        for (address, names) in &self.operands {
            if let Some(address) = global_address(address) {
                for name in names {
                    global.name_address(address, name.clone());
                }
            }
        }
        global
    }

    /// The table with the name layer's names (`key` as [`symbol_key`]
    /// spells it → name) in place of its own.
    pub fn with_layer(&self, names: &BTreeMap<String, String>) -> Cow<'_, Self> {
        if names.is_empty() {
            return Cow::Borrowed(self);
        }
        let mut table = self.clone();
        for (key, name) in names {
            if let Some(block) = block_address(key) {
                table.blocks.insert(block, name.clone());
            } else if is_absolute_operand(key) {
                table
                    .operands
                    .insert(key.clone(), BTreeSet::from([name.clone()]));
            }
        }
        Cow::Owned(table)
    }

    /// The one name the table gives `key`.
    pub fn name_of(&self, key: &str) -> Option<&str> {
        if let Some(block) = block_address(key) {
            return self.blocks.get(&block).map(String::as_str);
        }
        let mut names = self.operands.get(key)?.iter();
        let name = names.next()?;
        names.next().is_none().then_some(name.as_str())
    }

    /// The data type the table gives address `key` (`MW 12` → `INT`),
    /// as its first row naming it has it; `None` for a block, whose type
    /// is its kind or an instance DB's FB, and for an address the table
    /// does not name. STEP 7 types a memory word `WORD` or `INT` as the
    /// user chose: the code alone does not tell the two apart.
    pub fn data_type_of(&self, key: &str) -> Option<String> {
        if block_address(key).is_some() {
            return None;
        }
        self.data_types
            .get(key)
            .filter(|ty| !ty.is_empty())
            .cloned()
    }

    /// The keys of the addresses and blocks the table names.
    pub fn keys(&self) -> Vec<String> {
        let blocks = self.blocks.keys().map(|(kind, n)| format!("{kind} {n}"));
        blocks.chain(self.operands.keys().cloned()).collect()
    }

    /// Block symbol names (upper case) to the numbered block they name.
    pub fn blocks_by_name(&self) -> BTreeMap<String, (String, u32)> {
        self.blocks
            .iter()
            .map(|((kind, number), name)| (name.to_ascii_uppercase(), (kind.clone(), *number)))
            .collect()
    }

    /// Replaces block numbers and absolute operands in STL text with their
    /// symbols. The lines are joined with `\n` whatever they ended with.
    pub fn render(&self, source: &str) -> String {
        source
            .lines()
            .map(|line| {
                let line = self.call_target(line);
                let line = self.instance_db(line);
                let line = self.opened_db(line);
                let line = self.actual(line);
                self.operand(line)
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The symbol of DB `number`.
    pub fn db_symbol(&self, number: u16) -> Option<String> {
        self.blocks
            .get(&("DB".to_owned(), u32::from(number)))
            .cloned()
    }

    /// Text written with absolute DB addresses (`L DB3.DBW 2`) read as
    /// decoded ones are shown ([`sclbench_mc7::symbolic_db_path`]): `"symbol".path`
    /// where the DB has a symbol and a declared member there. A pointer
    /// constant (`P#DB3.DBX 0.0`) keeps its address.
    pub fn name_db_addresses(&self, source: &str, blocks: &sclbench_mc7::Blocks) -> String {
        source
            .lines()
            .map(|line| {
                let mut out = String::with_capacity(line.len());
                let mut rest = line;
                while let Some(found) = next_db_address(rest) {
                    let named = self.db_symbol(found.address.db).and_then(|symbol| {
                        let path = blocks.db_member_path(found.address)?;
                        Some(sclbench_mc7::symbolic_db_path(&symbol, path))
                    });
                    out.push_str(&rest[..found.span.start]);
                    match named {
                        Some(named) => out.push_str(&named),
                        None => out.push_str(&rest[found.span.clone()]),
                    }
                    rest = &rest[found.span.end..];
                }
                out.push_str(rest);
                out
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// `CALL FC 54` → `CALL "name"`; the last matching call in the line wins.
    fn call_target(&self, line: &str) -> String {
        let words = word_spans(line);
        let target = words.windows(3).rev().find_map(|window| {
            let [call, kind, number] = [0, 1, 2].map(|i| &line[window[i].clone()]);
            let name = self.block_name(kind, number)?;
            (matches!(call, "CALL" | "UC" | "CC") && kind != "DB" && kind != "DI")
                .then_some((window[1].start..window[2].end, name))
        });
        replace_span(line, target)
    }

    /// The instance DB of an FB call: `CALL "fb" , DB 7`.
    fn instance_db(&self, line: String) -> String {
        let words = word_spans(&line);
        let target = words.windows(3).find_map(|window| {
            let [comma, kind, number] = [0, 1, 2].map(|i| &line[window[i].clone()]);
            let name = self.block_name(kind, number)?;
            (comma == "," && kind == "DB").then_some((window[1].start..window[2].end, name))
        });
        replace_span(&line, target)
    }

    /// `OPN DB 7`, after a jump label too (`M1: OPN DB 7`); `OPN DI n`
    /// keeps its numeric operand, as STEP 7's exports write it.
    fn opened_db(&self, line: String) -> String {
        let words = word_spans(&line);
        let target = words.windows(3).find_map(|window| {
            let [opn, area, number] = [0, 1, 2].map(|i| &line[window[i].clone()]);
            let name = self.block_name("DB", number)?;
            (opn == "OPN" && area == "DB").then_some((window[1].start..window[2].end, name))
        });
        replace_span(&line, target)
    }

    /// The symbol of block `kind number`. Sources align the number in
    /// columns and end the statement with a semicolon (`OPN   DI    42;`).
    fn block_name(&self, kind: &str, number: &str) -> Option<&str> {
        let number = number.trim_end_matches(';').parse::<u32>().ok()?;
        let kind = if kind == "DI" { "DB" } else { kind };
        matches!(kind, "DB" | "FC" | "FB" | "SFC" | "SFB")
            .then(|| self.blocks.get(&(kind.to_owned(), number)))
            .flatten()
            .map(String::as_str)
    }

    /// The actual of a CALL parameter line, `IN1 := I 0.1` or the last one,
    /// `IN1 := I 0.1)`.
    fn actual(&self, line: String) -> String {
        let Some(assign) = line.find(":=") else {
            return line;
        };
        let after = assign + 2;
        let tail = &line[after..];
        let start = after + (tail.len() - tail.trim_start().len());
        // `a := I 0.1,` in a list, `b := MW 10)` at its end, `;` in AWL.
        let end = after
            + tail
                .trim_end()
                .trim_end_matches(';')
                .trim_end_matches([')', ','])
                .trim_end()
                .len();
        let Some(name) = self.operand_name(&line[start..end.max(start)]) else {
            return line;
        };
        format!(
            "{}{}{}",
            &line[..start],
            sclbench_mc7::symbol_reference(name),
            &line[end..]
        )
    }

    /// The one symbol naming an absolute address; none when two do. Sources
    /// align the address in columns (`I      0.3`), the table keys do not.
    fn operand_name(&self, address: &str) -> Option<&str> {
        let key = address
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_uppercase();
        self.operands
            .get(&key)
            .filter(|names| names.len() == 1)
            .and_then(|names| names.first())
            .map(String::as_str)
    }

    /// The absolute operand of a bit logic, load or transfer instruction,
    /// when exactly one symbol names that address.
    fn operand(&self, line: String) -> String {
        let mut words = line.split_whitespace().collect::<Vec<_>>();
        // A jump label before the mnemonic: `M001: A I 0.1`.
        let mut from = 0;
        if let Some(label) = words.first().filter(|word| word.ends_with(':')) {
            from = line.find(label).map_or(0, |i| i + label.len());
            words.remove(0);
        }
        if words.len() < 2 || !is_mnemonic(words[0]) {
            return line;
        }
        // AWL exports terminate their statements with a semicolon;
        // the address itself never contains one.
        let address = words[1..].join(" ");
        self.operand_name(address.trim_end_matches(';'))
            .map_or(line.clone(), |name| {
                // The operand keeps the source's column alignment, so
                // it cannot be matched as a normalized substring.
                let after = line[from..]
                    .find(words[0])
                    .map_or(from, |i| from + i + words[0].len());
                let start = line[after..]
                    .find(words[1])
                    .map_or(line.len(), |i| after + i);
                let end = line.trim_end_matches(';').trim_end().len();
                format!(
                    "{}{}{}",
                    &line[..start],
                    sclbench_mc7::symbol_reference(name),
                    &line[end..]
                )
            })
    }
}

/// An STL mnemonic: `A`, `=`, `SF`, `LAR1`, `+AR1`; not a declaration's
/// name or a keyword of the source's frame, which are longer or carry
/// lower case.
fn is_mnemonic(word: &str) -> bool {
    word.len() <= 4
        && word
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || matches!(c, '=' | '+'))
}

/// An absolute DB address in text: `DB3.DBX 3.1`, `DB3.DBW2`.
/// An absolute DB address in a line of text and where it is.
struct DbAddressAt {
    span: std::ops::Range<usize>,
    address: sclbench_mc7::DbAddress,
}

/// The first absolute DB address in `text` that is not part of a word,
/// a quoted name or a pointer constant.
fn next_db_address(text: &str) -> Option<DbAddressAt> {
    let mut from = 0;
    while let Some(at) = text[from..].find("DB").map(|i| from + i) {
        from = at + 2;
        let stands_alone = text[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '#' | '"' | '_' | '.')));
        if let Some(found) = stands_alone.then(|| db_address_at(text, at)).flatten() {
            return Some(found);
        }
    }
    None
}

fn db_address_at(text: &str, start: usize) -> Option<DbAddressAt> {
    use sclbench_mc7::Width;
    let digits = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let mut at = start + 2;
    let db_len = digits(&text[at..]);
    let db = text[at..at + db_len].parse().ok()?;
    at += db_len;
    let width = match text[at..].strip_prefix(".DB")?.chars().next()? {
        'X' => Width::Bit,
        'B' => Width::Byte,
        'W' => Width::Word,
        'D' => Width::Dword,
        _ => return None,
    };
    at += 4;
    at += text[at..].len() - text[at..].trim_start_matches(' ').len();
    let byte_len = digits(&text[at..]);
    let byte = text[at..at + byte_len].parse().ok()?;
    at += byte_len;
    let bit = if width == Width::Bit {
        let bit = text[at..].strip_prefix('.')?.chars().next()?.to_digit(10)?;
        at += 2;
        u8::try_from(bit).ok().filter(|bit| *bit < 8)?
    } else {
        0
    };
    let ends_word = text[at..]
        .chars()
        .next()
        .is_none_or(|c| !(c.is_alphanumeric() || c == '.'));
    ends_word.then_some(DbAddressAt {
        span: start..at,
        address: sclbench_mc7::DbAddress {
            db,
            width,
            byte,
            bit,
        },
    })
}

/// The byte ranges of the whitespace-separated words of `line`.
fn word_spans(line: &str) -> Vec<std::ops::Range<usize>> {
    let mut spans = Vec::new();
    let mut start = None;
    for (i, c) in line.char_indices().chain([(line.len(), ' ')]) {
        match (c.is_whitespace(), start) {
            (true, Some(s)) => {
                spans.push(s..i);
                start = None;
            }
            (false, None) => start = Some(i),
            _ => {}
        }
    }
    spans
}

/// `line` with the words in `span` replaced by the quoted symbol; a
/// semicolon glued to the last word stays.
fn replace_span(line: &str, target: Option<(std::ops::Range<usize>, &str)>) -> String {
    let Some((span, name)) = target else {
        return line.to_owned();
    };
    let end = span.start + line[span.clone()].trim_end_matches(';').len();
    format!(
        "{}{}{}",
        &line[..span.start],
        sclbench_mc7::symbol_reference(name),
        &line[end..]
    )
}

/// `FC 54`, `DB    7`: a block's kind and number.
fn block_address(value: &str) -> Option<(String, u32)> {
    let mut parts = value.split_whitespace();
    let kind = parts
        .next()
        .filter(|kind| matches!(*kind, "DB" | "FC" | "FB" | "SFC" | "SFB" | "OB"))?;
    let number = parts.next()?.parse().ok()?;
    parts.next().is_none().then(|| (kind.to_owned(), number))
}

fn block_kind(kind: &str) -> Option<sclbench_mc7::BlockKind> {
    use sclbench_mc7::BlockKind;
    Some(match kind {
        "DB" => BlockKind::Db,
        "FC" => BlockKind::Fc,
        "FB" => BlockKind::Fb,
        "SFC" => BlockKind::Sfc,
        "SFB" => BlockKind::Sfb,
        _ => return None,
    })
}

/// A key of the operand table (`MW 10`, `I 0.1`, `T 5`, as
/// [`is_absolute_operand`] admits it) as the address it spells.
fn global_address(key: &str) -> Option<sclbench_mc7::GlobalAddress> {
    use sclbench_mc7::{Area, GlobalAddress, TimerCounter, Width};
    let (area, address) = key.split_once(' ')?;
    let number = || address.parse::<u16>().ok();
    let bit = |area| {
        let (byte, bit) = address.split_once('.')?;
        Some(GlobalAddress::Bit {
            area,
            byte: byte.parse().ok()?,
            bit: bit.parse().ok().filter(|bit| *bit < 8)?,
        })
    };
    let cell = |area, width| {
        Some(GlobalAddress::Cell {
            area,
            width,
            offset: number()?,
        })
    };
    let timer_counter = |kind| {
        Some(GlobalAddress::TimerCounter {
            kind,
            number: number()?,
        })
    };
    match area {
        "I" => bit(Area::I),
        "Q" => bit(Area::Q),
        "M" => bit(Area::M),
        "DBX" => bit(Area::Db),
        "DIX" => bit(Area::Di),
        "T" => timer_counter(TimerCounter::Timer),
        "C" => timer_counter(TimerCounter::Counter),
        _ => {
            let (area, width) = area.split_at(area.len().checked_sub(1)?);
            let width = match width {
                "B" => Width::Byte,
                "W" => Width::Word,
                "D" => Width::Dword,
                _ => return None,
            };
            let area = match area {
                "I" => Area::I,
                "Q" => Area::Q,
                "M" => Area::M,
                "DB" => Area::Db,
                "DI" => Area::Di,
                "PI" => Area::Pi,
                "PQ" => Area::Pq,
                _ => return None,
            };
            cell(area, width)
        }
    }
}

/// `m10.3`, `MW 20`, `fb315` as the symbol table spells an address or a
/// block of the program: `M 10.3`, `MW 20`, `FB 315`. An address in a DB
/// has no symbol of its own; a system block's name is the library's.
pub fn symbol_key(text: &str) -> Option<String> {
    let compact = text
        .split_whitespace()
        .collect::<String>()
        .to_ascii_uppercase();
    let digits = compact.find(|c: char| c.is_ascii_digit())?;
    let key = format!("{} {}", &compact[..digits], &compact[digits..]);
    let block =
        block_address(&key).is_some_and(|(kind, _)| matches!(kind.as_str(), "FB" | "FC" | "DB"));
    let address = is_absolute_operand(&key) && !key.starts_with('D');
    (block || address).then_some(key)
}

/// Whether `key` names the external wiring: an I, Q, PI or PQ address,
/// bit, byte, word or double word. A donor project's wiring is another
/// plant's, not evidence for the plant a name is proposed to.
pub(crate) fn is_io_key(key: &str) -> bool {
    let area = key.split_whitespace().next().unwrap_or_default();
    let area = area.trim_end_matches(['B', 'W', 'D']);
    matches!(area, "I" | "Q" | "PI" | "PQ")
}

/// What a [`symbol_key`] names: `BOOL`, `WORD`, `TIMER`, `FB`, ...
pub fn symbol_type(key: &str) -> &'static str {
    let area = key.split_whitespace().next().unwrap_or_default();
    match area {
        "FB" => "FB",
        "FC" => "FC",
        "DB" => "DB",
        "T" => "TIMER",
        "C" => "COUNTER",
        "I" | "Q" | "M" => "BOOL",
        _ => match area.chars().last() {
            Some('B') => "BYTE",
            Some('W') => "WORD",
            Some('D') => "DWORD",
            _ => "",
        },
    }
}

fn is_absolute_operand(value: &str) -> bool {
    let mut parts = value.split_whitespace();
    let Some(area) = parts.next() else {
        return false;
    };
    let Some(address) = parts.next() else {
        return false;
    };
    let recognized = matches!(
        area,
        "I" | "Q"
            | "M"
            | "IB"
            | "IW"
            | "ID"
            | "QB"
            | "QW"
            | "QD"
            | "MB"
            | "MW"
            | "MD"
            | "DBX"
            | "DBB"
            | "DBW"
            | "DBD"
            | "DIX"
            | "DIB"
            | "DIW"
            | "DID"
            | "PIB"
            | "PIW"
            | "PID"
            | "PQB"
            | "PQW"
            | "PQD"
            | "T"
            | "C"
    );
    if parts.next().is_some() || !recognized {
        return false;
    }
    if let Some((byte, bit)) = address.split_once('.') {
        matches!(area, "I" | "Q" | "M" | "DBX" | "DIX")
            && byte.parse::<u32>().is_ok()
            && bit.parse::<u8>().is_ok_and(|bit| bit < 8)
    } else {
        address.parse::<u32>().is_ok()
    }
}

/// A SYMLIST field as text: STEP 7 stores its fields in the ANSI code page of
/// the PC that wrote the project, so the same table can hold cp1252 umlauts
/// (German comments) or cp1251 Cyrillic (Russian comments). `encoding_of`
/// reads the code page from the bytes: cp1251 only when they read as Cyrillic
/// words, else cp1252, so German umlauts do not turn into Cyrillic mojibake
/// and Cyrillic comments stay Cyrillic.
fn symlist_text(bytes: &[u8]) -> String {
    let (encoding, body) = encoding_of(bytes);
    let (decoded, _, _) = encoding.decode(body);
    decoded.replace('\0', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_symbol_key_is_spelled_as_the_table_spells_it() {
        // (text, key, type)
        let cases = [
            ("m10.3", Some("M 10.3"), "BOOL"),
            (" MW 20", Some("MW 20"), "WORD"),
            ("piw256", Some("PIW 256"), "WORD"),
            ("fb315", Some("FB 315"), "FB"),
            ("DB 15", Some("DB 15"), "DB"),
            ("t5", Some("T 5"), "TIMER"),
            ("M10.8", None, ""),
            ("DBW2", None, ""),
            ("SFC20", None, ""),
            ("speed", None, ""),
        ];
        for (text, key, ty) in cases {
            let got = symbol_key(text);
            assert_eq!(got.as_deref(), key, "{text}");
            if let Some(key) = got {
                assert_eq!(symbol_type(&key), ty, "{text}");
            }
        }
    }

    #[test]
    fn io_keys_are_the_external_wiring() {
        for key in [
            "I 0.0", "IB 0", "IW 256", "ID 8", "Q 1.2", "QB 1", "QW 4", "QD 8", "PIW 260", "PIB 2",
            "PID 8", "PQW 64", "PQB 2", "PQD 4",
        ] {
            assert!(super::is_io_key(key), "{key}");
        }
        for key in ["M 10.3", "MW 20", "T 5", "C 1", "FB 12", "DB 15"] {
            assert!(!super::is_io_key(key), "{key}");
        }
    }

    #[test]
    fn an_operand_key_reads_as_the_address_it_spells() {
        use sclbench_mc7::{Area, GlobalAddress, TimerCounter, Width};
        let cell = |area, width, offset| {
            Some(GlobalAddress::Cell {
                area,
                width,
                offset,
            })
        };
        let rows = [
            (
                "I 0.1",
                Some(GlobalAddress::Bit {
                    area: Area::I,
                    byte: 0,
                    bit: 1,
                }),
            ),
            (
                "DBX 4.7",
                Some(GlobalAddress::Bit {
                    area: Area::Db,
                    byte: 4,
                    bit: 7,
                }),
            ),
            ("MW 10", cell(Area::M, Width::Word, 10)),
            ("PIW 256", cell(Area::Pi, Width::Word, 256)),
            ("PQD 8", cell(Area::Pq, Width::Dword, 8)),
            ("DIB 3", cell(Area::Di, Width::Byte, 3)),
            (
                "C 3",
                Some(GlobalAddress::TimerCounter {
                    kind: TimerCounter::Counter,
                    number: 3,
                }),
            ),
            ("I 0.8", None),
            ("LW 2", None),
            ("FC 5", None),
        ];
        for (key, expected) in rows {
            assert_eq!(global_address(key), expected, "{key}");
        }
    }

    fn synthetic_symbol_dbf() -> Vec<u8> {
        let fields = [
            ("_SKZ", b'C', 24u8),
            ("_OPBYTEO", b'N', 10),
            ("_DATATYP", b'C', 10),
            ("_OPIEC", b'C', 12),
            ("_OPTYPE", b'N', 10),
            ("_OPBITO", b'N', 10),
        ];
        let header_len = 32 + fields.len() * 32 + 1;
        let record_len = 1 + fields.iter().map(|field| field.2 as usize).sum::<usize>();
        let mut bytes = vec![0; 32];
        bytes[0] = 3;
        bytes[4..8].copy_from_slice(&7u32.to_le_bytes());
        bytes[8..10].copy_from_slice(&(header_len as u16).to_le_bytes());
        bytes[10..12].copy_from_slice(&(record_len as u16).to_le_bytes());
        for (name, kind, length) in fields {
            let mut field = [0u8; 32];
            field[..name.len()].copy_from_slice(name.as_bytes());
            field[11] = kind;
            field[16] = length;
            bytes.extend_from_slice(&field);
        }
        bytes.push(0x0d);
        for (name, number, kind, opiec, optype, bit) in [
            (
                "SYNTHETIC_FC",
                "        54",
                "FC      54",
                "FC 54       ",
                "         5",
                "        -1",
            ),
            (
                "SYNTHETIC_FB",
                "        12",
                "FB      12",
                "FB 12       ",
                "         5",
                "        -1",
            ),
            (
                "SYNTHETIC_DB",
                "         7",
                "DB       7",
                "DB 7        ",
                "         5",
                "        -1",
            ),
            // An instance DB: its data type is the FB it belongs to.
            (
                "SYNTHETIC_IDB",
                "         8",
                "FB      12",
                "DB 8        ",
                "         5",
                "        -1",
            ),
            (
                "SYNTHETIC_M",
                "       100",
                "BOOL      ",
                "M     100.0 ",
                "         1",
                "         0",
            ),
            (
                "SYNTHETIC_PIW",
                "      2602",
                "WORD      ",
                "PIW  2602   ",
                "         3",
                "        -1",
            ),
            (
                "SYNTHETIC_MW",
                "        12",
                "WORD      ",
                "MW  12      ",
                "         3",
                "        -1",
            ),
        ] {
            bytes.push(b' ');
            bytes.extend_from_slice(name.as_bytes());
            bytes.extend(std::iter::repeat_n(b' ', 24 - name.len()));
            bytes.extend_from_slice(number.as_bytes());
            bytes.extend_from_slice(kind.as_bytes());
            bytes.extend_from_slice(opiec.as_bytes());
            bytes.extend_from_slice(optype.as_bytes());
            bytes.extend_from_slice(bit.as_bytes());
        }
        bytes.push(0x1a);
        bytes
    }

    /// A DBF with one symbol row given as raw field bytes (name, address,
    /// type, comment), padded to SYMLIST's field widths.
    fn raw_symbol_dbf(rows: &[[&[u8]; 4]]) -> Vec<u8> {
        let fields = [
            ("_SKZ", b'C', 24usize),
            ("_OPIEC", b'C', 12),
            ("_DATATYP", b'C', 10),
            ("_COMMENT", b'C', 80),
        ];
        let header_len = 32 + fields.len() * 32 + 1;
        let record_len = 1 + fields.iter().map(|(_, _, l)| *l).sum::<usize>();
        let mut bytes = vec![0; 32];
        bytes[0] = 3;
        bytes[4..8].copy_from_slice(&(rows.len() as u32).to_le_bytes());
        bytes[8..10].copy_from_slice(&(header_len as u16).to_le_bytes());
        bytes[10..12].copy_from_slice(&(record_len as u16).to_le_bytes());
        for (name, kind, length) in fields {
            let mut field = [0u8; 32];
            field[..name.len()].copy_from_slice(name.as_bytes());
            field[11] = kind;
            field[16] = length as u8;
            bytes.extend_from_slice(&field);
        }
        bytes.push(0x0d);
        for row in rows {
            bytes.push(b' ');
            for (&value, width) in row.iter().zip([24usize, 12, 10, 80]) {
                bytes.extend_from_slice(value);
                bytes.extend(std::iter::repeat_n(b' ', width - value.len()));
            }
        }
        bytes.push(0x1a);
        bytes
    }

    #[test]
    fn symlist_reads_cp1252_umlauts_and_cp1251_cyrillic() {
        // German cp1252: 0xC4 = A-umlaut, 0xDC = U-umlaut;
        // Russian cp1251: "Pusk" (start) = CF F3 F1 EA.
        let dbf = raw_symbol_dbf(&[
            [
                b"SACKGL\xc4TTBAND",
                b"M     100.0",
                b"BOOL",
                b"F\xdcR LAUF\xdcBERWACHUNG",
            ],
            [
                b"\xcf\xf3\xf1\xea",
                b"M     100.1",
                b"BOOL",
                b"\xcf\xf3\xf1\xea \xed\xe0\xf1\xee\xf1\xe0",
            ],
        ]);
        let mut symbols = SymbolTable::default();
        symbols.add_dbf(&sclbench_s7p::Dbf::parse(&dbf).unwrap());
        let rows: Vec<TableRow> = symbols.each_row().cloned().collect();
        assert_eq!(rows[0].name, "SACKGL\u{00c4}TTBAND", "{}", rows[0].name);
        assert_eq!(rows[0].comment, "F\u{00dc}R LAUF\u{00dc}BERWACHUNG");
        assert_eq!(rows[1].name, "\u{41f}\u{443}\u{441}\u{43a}");
        assert_eq!(
            rows[1].comment,
            "\u{41f}\u{443}\u{441}\u{43a} \u{43d}\u{430}\u{441}\u{43e}\u{441}\u{430}"
        );
    }

    #[test]
    fn reads_synthetic_dbf_block_symbols_for_stl_calls() {
        let dbf = sclbench_s7p::Dbf::parse(&synthetic_symbol_dbf()).unwrap();
        let mut symbols = SymbolTable::default();
        symbols.add_dbf(&dbf);
        assert_eq!(
            symbols.render("      CALL FC 54\n      CALL FB 12\n      CALL FB 12 , DB 7\n      OPN DB 7\n      OPN DI 7\n      CALL FB 12 , DB 8\nM1:   OPN DB 7"),
            "      CALL \"SYNTHETIC_FC\"\n      CALL \"SYNTHETIC_FB\"\n      CALL \"SYNTHETIC_FB\" , \"SYNTHETIC_DB\"\n      OPN \"SYNTHETIC_DB\"\n      OPN DI 7\n      CALL \"SYNTHETIC_FB\" , \"SYNTHETIC_IDB\"\nM1:   OPN \"SYNTHETIC_DB\""
        );
    }

    #[test]
    fn block_numbers_aligned_in_columns_get_their_symbols() {
        let dbf = sclbench_s7p::Dbf::parse(&synthetic_symbol_dbf()).unwrap();
        let mut symbols = SymbolTable::default();
        symbols.add_dbf(&dbf);
        assert_eq!(
            symbols.render("      CALL FC    54 ;\n      CALL FB    12 , DB     7 (\n      OPN   DI     7; \n      CALL DB     7"),
            "      CALL \"SYNTHETIC_FC\" ;\n      CALL \"SYNTHETIC_FB\" , \"SYNTHETIC_DB\" (\n      OPN   DI     7; \n      CALL DB     7"
        );
    }

    #[test]
    fn reads_synthetic_operand_symbols_by_explicit_area_address() {
        let dbf = sclbench_s7p::Dbf::parse(&synthetic_symbol_dbf()).unwrap();
        let mut symbols = SymbolTable::default();
        symbols.add_dbf(&dbf);
        assert_eq!(
            symbols.render(
                "      A M 100.0\n      = M 100.0\n      L PIW 2602\n      T MW 12\n      L PIW 2604\n           x := M    100.0);",
            ),
            "      A \"SYNTHETIC_M\"\n      = \"SYNTHETIC_M\"\n      L \"SYNTHETIC_PIW\"\n      T \"SYNTHETIC_MW\"\n      L PIW 2604\n           x := \"SYNTHETIC_M\");"
        );
    }

    /// STEP 7 names a labelled line, a timer or pointer operation and every
    /// actual of a list; a declaration line stays as written.
    #[test]
    fn every_absolute_operand_gets_its_symbol() {
        let dbf = sclbench_s7p::Dbf::parse(&synthetic_symbol_dbf()).unwrap();
        let mut symbols = SymbolTable::default();
        symbols.add_dbf(&dbf);
        assert_eq!(
            symbols.render(concat!(
                "A001: A     M    100.0;\n",
                "M1:   L MW 12\n",
                "      LAR1  MW    12;\n",
                "           x := M    100.0,\n",
                "           y := MW 12);\n",
                "  MW : WORD ;",
            )),
            concat!(
                "A001: A     \"SYNTHETIC_M\";\n",
                "M1:   L \"SYNTHETIC_MW\"\n",
                "      LAR1  \"SYNTHETIC_MW\";\n",
                "           x := \"SYNTHETIC_M\",\n",
                "           y := \"SYNTHETIC_MW\");\n",
                "  MW : WORD ;",
            )
        );
    }

    #[test]
    fn editor_symbols_fill_what_the_project_does_not_name() {
        use sclbench_mc7::{Area, BlockKind, EditorSymbol, Operand, Width};
        let dbf = sclbench_s7p::Dbf::parse(&synthetic_symbol_dbf()).unwrap();
        let mut project = SymbolTable::default();
        project.add_dbf(&dbf);
        let symbol = |operand, name: &str| EditorSymbol {
            operand,
            name: name.to_string(),
        };
        let editor = [
            symbol(
                Operand::Bit {
                    area: Area::I,
                    byte: 0,
                    bit: 1,
                },
                "Sorting switch",
            ),
            symbol(
                Operand::Cell {
                    area: Area::M,
                    width: Width::Word,
                    offset: 12,
                },
                "Stale name",
            ),
            symbol(
                Operand::Block {
                    kind: BlockKind::Sfc,
                    number: 46,
                },
                "STP",
            ),
        ];
        let table = project.with_editor_symbols(&editor);
        assert_eq!(
            table.render(
                "      A I 0.1\n      UC SFC 46\n      X := I 0.1)\n      Y   := MW 12 ;\n      Z := I 0.2"
            ),
            "      A \"Sorting switch\"\n      UC \"STP\"\n      X := \"Sorting switch\")\n      Y   := \"SYNTHETIC_MW\" ;\n      Z := I 0.2"
        );
        assert!(matches!(
            project.with_editor_symbols(&editor[1..2]),
            Cow::Borrowed(_)
        ));
    }

    /// The editor record names members of the block's own declarations with
    /// L and DI entries (`t_u.st.b` at `L 0.1`, `u_io.st.b` behind the
    /// pointer at `DIX 10.0`); the project symbol table names neither.
    #[test]
    fn editor_members_never_become_symbols() {
        let entries = [
            ("00 00 27 00 00 01 00 01 00 01 00 01 00 00", "t_u.st.b"),
            ("00 00 67 0e 00 00 00 02 00 01 00 04 00 00", "t_s.u.w"),
            ("00 00 26 0a 00 00 00 01 00 01 00 01 00 00", "s_u.st.a"),
            ("00 00 66 16 00 00 00 02 00 01 00 04 00 00", "s_arr[2].w"),
            ("00 00 86 0a 00 00 00 04 00 01 00 08 00 00", "s_u.sub.r"),
            ("01 00 26 0a 00 00 00 01 00 01 00 01 00 00", "u_io.st.b"),
            ("20 00 6b 00 00 01 00 02 00 01 00 05 00 00", "u_out.sub.i"),
        ];
        let hex = |text: &str| {
            text.split_whitespace()
                .map(|byte| u8::from_str_radix(byte, 16).unwrap())
                .collect::<Vec<_>>()
        };
        for (entry, name) in entries {
            // The magic, the fixed part up to the network count at 0x74, no
            // network, no id, no block reference, one symbol-list entry.
            let mut record = vec![0xf7, 0xfc, 0xf7, 0xfc];
            record.resize(0x74 + 12, 0);
            record.push(0xf3);
            record.extend(hex(entry));
            record.extend(name.bytes().chain([0, 0xf4]));
            let parsed = sclbench_mc7::EditorRecord::parse(&record).expect("record");
            assert_eq!(parsed.members.len(), 1, "{name}");
            let project = SymbolTable::default();
            assert!(matches!(
                project.with_editor_symbols(&parsed.symbols),
                Cow::Borrowed(_)
            ));
            assert_eq!(
                project
                    .with_editor_symbols(&parsed.symbols)
                    .render("      L DID 10\n      A L 0.1\n      A DIX 10.0"),
                "      L DID 10\n      A L 0.1\n      A DIX 10.0"
            );
        }
    }

    /// DB 891 of oracle run cat_esc2: s : STRUCT (m : STRUCT (p BOOL)), k
    /// INT at 2.
    #[test]
    fn an_absolute_db_address_reads_as_the_member_under_the_db_symbol() {
        let ssb = [
            0x05, 0x7b, 0x03, 0x0d, 0, 0, 0, 0x11, 4, 2, 0x11, 4, 1, 0x11, 4, 1, 1, 4, 5, 4,
        ];
        let mut contents = sclbench_mc7::db_contents(&ssb, &[0; 4]);
        assert!(contents.name(sclbench_mc7::DeclaredName::paths(["s.m.p", "k"])));
        let mut blocks = sclbench_mc7::Blocks::default();
        blocks.insert_data_block(891, sclbench_mc7::DbMembers::Declared(contents.members));
        let mut table = SymbolTable::default();
        table
            .blocks
            .insert(("DB".to_owned(), 891), "SYM_DB".to_owned());
        for (line, expected) in [
            ("      L     DB891.DBW    2;", "      L     \"SYM_DB\".k;"),
            ("      L DB891.DBW2", "      L \"SYM_DB\".k"),
            ("      A DB891.DBX 0.0", "      A \"SYM_DB\".s.m.p"),
            ("      L DB891.DBB 2", "      L DB891.DBB 2"),
            ("      L P#DB891.DBX 0.0", "      L P#DB891.DBX 0.0"),
            ("      L DB892.DBW 2", "      L DB892.DBW 2"),
            ("      L XDB891.DBW 2", "      L XDB891.DBW 2"),
        ] {
            assert_eq!(table.name_db_addresses(line, &blocks), expected);
        }
    }
    #[test]
    fn an_editor_quoted_path_is_not_quoted_again() {
        use sclbench_mc7::{Area, EditorSymbol, Operand, Width};
        let symbol = |operand, name: &str| EditorSymbol {
            operand,
            name: name.to_string(),
        };
        let editor = [
            symbol(
                Operand::Cell {
                    area: Area::Db,
                    width: Width::Word,
                    offset: 0,
                },
                "\"DB_X\".common.Member",
            ),
            symbol(
                Operand::Bit {
                    area: Area::Db,
                    byte: 2,
                    bit: 1,
                },
                "\"DB_X\".flag",
            ),
        ];
        let project = SymbolTable::default();
        let table = project.with_editor_symbols(&editor);
        assert_eq!(
            table.render(
                "      L DBW 0\n      T DBW 0\n      A DBX 2.1\n      = DBX 2.1\n      x := DBW 0,\n      y := DBX 2.1);"
            ),
            concat!(
                "      L \"DB_X\".common.Member\n",
                "      T \"DB_X\".common.Member\n",
                "      A \"DB_X\".flag\n",
                "      = \"DB_X\".flag\n",
                "      x := \"DB_X\".common.Member,\n",
                "      y := \"DB_X\".flag);",
            )
        );
    }
}
