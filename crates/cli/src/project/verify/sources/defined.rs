//! The blocks a source defines: each block header of its text (as
//! `sclbench_awl::split_source` reads it) named as a block, by number
//! (`FC 12`, `fb3`) or by its symbol (`"Motor"`).

use crate::symbols::SymbolTable;
use sclbench_awl::{UnitKind, split_source};
use std::collections::BTreeMap;

/// What a header of a source names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::project) enum Named {
    /// A block, as `FC12`.
    Block(String),
    /// A symbol the symbol table does not hold, or one naming a block of
    /// another kind than the header's: as the source spells it.
    Unknown(String),
}

/// Block symbols, case-insensitively, to the blocks they name (`FB10`).
#[derive(Debug, Default)]
pub(in crate::project) struct BlockSymbols(BTreeMap<String, String>);

impl BlockSymbols {
    pub(in crate::project) fn of(table: &SymbolTable) -> Self {
        let blocks = table.each_row().filter_map(|row| {
            let block = numbered(&row.address)?;
            Some((row.name.to_uppercase(), block))
        });
        Self(blocks.collect())
    }

    #[cfg(test)]
    pub(in crate::project) fn of_pairs(pairs: &[(&str, &str)]) -> Self {
        Self(
            (pairs.iter())
                .map(|(name, block)| (name.to_uppercase(), (*block).to_owned()))
                .collect(),
        )
    }

    pub(in crate::project) fn block_of(&self, symbol: &str) -> Option<&String> {
        self.0.get(&symbol.to_uppercase())
    }

    fn get(&self, symbol: &str) -> Option<&String> {
        self.block_of(symbol)
    }
}

/// `FC 12`, `fc12`, `UDT 3` as `FC12`, `UDT3`; `None` for anything else.
fn numbered(text: &str) -> Option<String> {
    let compact: String = text.split_whitespace().collect::<String>().to_uppercase();
    let digits = compact.find(|c: char| c.is_ascii_digit())?;
    let (kind, number) = compact.split_at(digits);
    let known = matches!(kind, "OB" | "FC" | "FB" | "DB" | "UDT" | "SFB" | "SFC");
    let number: u32 = number.parse().ok()?;
    known.then(|| format!("{kind}{number}"))
}

/// The block kind a header of `kind` defines, as block names begin.
fn prefix(kind: UnitKind) -> &'static str {
    match kind {
        UnitKind::Function => "FC",
        UnitKind::FunctionBlock => "FB",
        UnitKind::OrganizationBlock => "OB",
        UnitKind::DataBlock => "DB",
        UnitKind::Type => "UDT",
    }
}

/// The blocks of `text`, in its order, each once.
pub(in crate::project) fn defined(text: &[u8], symbols: &BlockSymbols) -> Vec<Named> {
    let mut out: Vec<Named> = Vec::new();
    for unit in split_source(text).units {
        let written = crate::text::text(&unit.identifier, "windows-1251");
        let named = name_of(unit.kind, &written, symbols);
        if !out.contains(&named) {
            out.push(named);
        }
    }
    out
}

/// The block a header of `kind` names with `written`: its first word, as a
/// DB's header goes on with the FB or UDT it is made of (`DB150 FB50`,
/// `"Values" "Recipe"`).
pub(in crate::project) fn name_of(kind: UnitKind, written: &str, symbols: &BlockSymbols) -> Named {
    let of_kind = |block: &String| {
        (block.strip_prefix(prefix(kind)))
            .is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
    };
    let first = first_word(written);
    if !first.starts_with('"')
        && let Some(block) = numbered(first).filter(of_kind)
    {
        return Named::Block(block);
    }
    // SCL takes a symbol without quotes where it reads as an identifier
    let symbol = first.trim_matches('"');
    match symbols.get(symbol).filter(|b| of_kind(b)) {
        Some(block) => Named::Block(block.clone()),
        None => Named::Unknown(first.to_owned()),
    }
}

/// A quoted symbol, or a word with the number after it when blanks stand
/// between them (`FB 10`).
fn first_word(text: &str) -> &str {
    let text = text.trim();
    if let Some(rest) = text.strip_prefix('"') {
        return match rest.find('"') {
            Some(end) => &text[..end + 2],
            None => text,
        };
    }
    let end = (text.find(|c: char| !c.is_alphanumeric() && c != '_')).unwrap_or(text.len());
    let word = &text[..end];
    if word.chars().all(char::is_alphabetic) {
        let rest = &text[end..];
        let blanks = rest.len() - rest.trim_start().len();
        let digits =
            (rest[blanks..].find(|c: char| !c.is_ascii_digit())).unwrap_or(rest.len() - blanks);
        if digits > 0 {
            return &text[..end + blanks + digits];
        }
    }
    word
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_name_blocks_by_number_or_symbol() {
        let symbols = BlockSymbols::of_pairs(&[
            ("Motor", "FB10"),
            ("Recipe", "UDT7"),
            ("Values", "DB3"),
            ("Pump", "FC4"),
        ]);
        let cases: &[(&str, &[Named])] = &[
            ("FUNCTION FC 12 : VOID\nBEGIN\nEND_FUNCTION\n", &[b("FC12")]),
            ("FUNCTION fc12 : INT\nBEGIN\nEND_FUNCTION\n", &[b("FC12")]),
            (
                "FUNCTION_BLOCK \"Motor\"\nBEGIN\nEND_FUNCTION_BLOCK\n",
                &[b("FB10")],
            ),
            (
                "FUNCTION_BLOCK motor\nBEGIN\nEND_FUNCTION_BLOCK\n",
                &[b("FB10")],
            ),
            (
                "TYPE \"Recipe\"\nSTRUCT\nEND_STRUCT\nEND_TYPE\n",
                &[b("UDT7")],
            ),
            ("TYPE UDT 7\nSTRUCT\nEND_STRUCT\nEND_TYPE\n", &[b("UDT7")]),
            (
                "DATA_BLOCK \"Values\"\nSTRUCT\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n",
                &[b("DB3")],
            ),
            // a symbol of an FC on a function block header names no block
            (
                "FUNCTION_BLOCK \"Pump\"\nBEGIN\nEND_FUNCTION_BLOCK\n",
                &[u("\"Pump\"")],
            ),
            (
                "FUNCTION \"Gone\" : VOID\nBEGIN\nEND_FUNCTION\n",
                &[u("\"Gone\"")],
            ),
            (
                "ORGANIZATION_BLOCK OB 1\nBEGIN\nEND_ORGANIZATION_BLOCK\nFUNCTION FC 2 : VOID\nBEGIN\nEND_FUNCTION\nFUNCTION FC2 : VOID\nBEGIN\nEND_FUNCTION\n",
                &[b("OB1"), b("FC2")],
            ),
            ("// nothing here\n", &[]),
            (
                "DATA_BLOCK DB150 FB50\nBEGIN\nEND_DATA_BLOCK\n",
                &[b("DB150")],
            ),
            (
                "DATA_BLOCK DB 151  FB 50\nBEGIN\nEND_DATA_BLOCK\n",
                &[b("DB151")],
            ),
            (
                "DATA_BLOCK \"Values\" \"Motor\"\nBEGIN\nEND_DATA_BLOCK\n",
                &[b("DB3")],
            ),
        ];
        for (text, want) in cases {
            assert_eq!(defined(text.as_bytes(), &symbols), *want, "{text}");
        }
    }

    fn b(name: &str) -> Named {
        Named::Block(name.to_owned())
    }

    fn u(name: &str) -> Named {
        Named::Unknown(name.to_owned())
    }
}
