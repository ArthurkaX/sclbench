//! The program's symbol table as an SDF file, the format STEP 7 exports
//! and imports a symbol table in: one row of four quoted fields per
//! symbol, padded to SYMLIST's field widths (name 24, address 12, type 10,
//! comment 80), CRLF. The rows are the project's table with the name
//! layer's names, comments and types in it, then the symbols only the layer
//! names.

use super::super::{globals::SYMBOLS, names::Names};
use crate::project::core::subblocks::code_subblock;
use crate::symbols::{SymbolTable, TableRow, symbol_key, symbol_type};
use sclbench_awl::sdf_line;
use sclbench_mc7::{DbOrigin, db_origin};
use sclbench_s7p::{Block, BlockType};
use std::collections::BTreeSet;

/// The SDF text of `table` with `layer`'s names and comments on the
/// symbols (`M 10.3` → name); `instance_fb` gives the FB of an instance
/// DB, the type its row has.
pub fn sdf(table: &SymbolTable, layer: &Names, instance_fb: impl Fn(u16) -> Option<u16>) -> String {
    rows(table, layer, instance_fb)
        .into_iter()
        .map(|row| line(&row))
        .collect()
}

/// The rows [`sdf`] writes, in the same order.
pub(in crate::project) fn rows(
    table: &SymbolTable,
    layer: &Names,
    instance_fb: impl Fn(u16) -> Option<u16>,
) -> Vec<TableRow> {
    let names = layer.globals();
    let comment = |key: &str| Some(layer.comment(SYMBOLS, key)).filter(|c| !c.is_empty());
    let mut rows = Vec::new();
    let mut listed = BTreeSet::new();
    for row in table.each_row() {
        let key = symbol_key(&row.address);
        let name = key.as_ref().and_then(|key| names.get(key));
        let data_type = key
            .as_deref()
            .filter(|key| !matches!(symbol_type(key), "FB" | "FC" | "DB"))
            .and_then(|key| layer.symbol_type(key));
        rows.push(TableRow {
            name: name.unwrap_or(&row.name).clone(),
            comment: key
                .as_deref()
                .and_then(comment)
                .unwrap_or(&row.comment)
                .to_owned(),
            data_type: data_type.unwrap_or(&row.data_type).to_owned(),
            ..row.clone()
        });
        listed.extend(key);
    }
    for (key, name) in names.iter().filter(|(key, _)| !listed.contains(*key)) {
        if let Some(row) = layer_row(key, name, &instance_fb) {
            let data_type = (!matches!(symbol_type(key), "FB" | "FC" | "DB"))
                .then(|| layer.symbol_type(key))
                .flatten()
                .unwrap_or(&row.data_type)
                .to_owned();
            rows.push(TableRow {
                comment: comment(key).unwrap_or_default().to_owned(),
                data_type,
                ..row
            });
        }
    }
    rows
}

/// The row of a symbol the table does not have, typed as STEP 7 types it
/// on import (oracle symimp1: `TIMER`, `COUNTER`, an instance DB by its FB).
pub(in crate::project) fn layer_row(
    key: &str,
    name: &str,
    instance_fb: impl Fn(u16) -> Option<u16>,
) -> Option<TableRow> {
    let address = spelled(key)?;
    let data_type = match symbol_type(key) {
        "FB" | "FC" => address.clone(),
        "DB" => {
            let number = key.split_whitespace().nth(1)?.parse().ok()?;
            match instance_fb(number) {
                Some(fb) => spelled(&format!("FB {fb}"))?,
                None => address.clone(),
            }
        }
        ty @ ("BOOL" | "BYTE" | "WORD" | "DWORD" | "TIMER" | "COUNTER") => ty.to_owned(),
        _ => return None,
    };
    Some(TableRow {
        name: name.to_owned(),
        address,
        data_type,
        comment: String::new(),
    })
}

/// The normalized key of a block symbol's address (`DB    182` -> `DB 182`),
/// for every block kind a symbol table can hold.
pub(in crate::project) fn address_block_key(address: &str) -> Option<String> {
    let mut parts = address.split_whitespace();
    let kind = parts.next()?.to_ascii_uppercase();
    let number: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    matches!(
        kind.as_str(),
        "DB" | "FC" | "FB" | "SFC" | "SFB" | "OB" | "UDT" | "VAT"
    )
    .then(|| format!("{kind} {number}"))
}

/// The key of a block in the symbol table (`DB 182`).
pub(in crate::project) fn block_key(kind: BlockType, number: u32) -> Option<String> {
    let area = match kind {
        BlockType::Db => "DB",
        BlockType::Fc => "FC",
        BlockType::Fb => "FB",
        BlockType::Sfc => "SFC",
        BlockType::Sfb => "SFB",
        BlockType::Ob => "OB",
        BlockType::Udt => "UDT",
        BlockType::Vat => "VAT",
        BlockType::Unknown(_) => return None,
    };
    Some(format!("{area} {number}"))
}

/// STEP 7's symbol type of `block`: its kind and number, except a DB, whose
/// type is its origin (`DB n`, `FB n`, `SFB n`, `UDT n`).
pub(in crate::project) fn block_type(block: &Block) -> Option<String> {
    let (area, number) = match block.kind {
        BlockType::Db => {
            let origin = code_subblock(block).and_then(|sub| db_origin(&sub.interface));
            match origin {
                Some(DbOrigin::Fb(fb)) => ("FB", u32::from(fb)),
                Some(DbOrigin::Sfb(sfb)) => ("SFB", u32::from(sfb)),
                Some(DbOrigin::Udt(udt)) => ("UDT", u32::from(udt)),
                Some(DbOrigin::Global) | None => ("DB", block.number),
            }
        }
        BlockType::Fb => ("FB", block.number),
        BlockType::Fc => ("FC", block.number),
        BlockType::Sfc => ("SFC", block.number),
        BlockType::Sfb => ("SFB", block.number),
        BlockType::Ob => ("OB", block.number),
        BlockType::Udt => ("UDT", block.number),
        BlockType::Vat => ("VAT", block.number),
        BlockType::Unknown(_) => return None,
    };
    spelled(&format!("{area} {number}"))
}

/// `M 1.0` as STEP 7 spells it in SYMLIST and SDF: the area, the number
/// right-aligned to the ninth column, then the bit (`M       1.0`,
/// `PIW   256`, `DB    315`; the widths of a STEP 7 export).
fn spelled(key: &str) -> Option<String> {
    let (area, address) = key.split_once(' ')?;
    let (number, bit) = match address.split_once('.') {
        Some((number, bit)) => (number, Some(bit)),
        None => (address, None),
    };
    let width = 9usize.checked_sub(area.len())?;
    let mut out = format!("{area}{number:>width$}");
    if let Some(bit) = bit {
        out += &format!(".{bit}");
    }
    Some(out)
}

/// The row in SDF, as STEP 7 exports and imports it: quotes as they are.
pub(in crate::project) fn line(row: &TableRow) -> String {
    let fields = [&row.name, &row.address, &row.data_type, &row.comment];
    sdf_line(fields.map(String::as_str))
}

#[cfg(test)]
mod tests {
    use super::{layer_row, line, sdf, spelled};
    use crate::project::names::Names;
    use crate::symbols::{SymbolTable, TableRow};
    use sclbench_db::{NameRow, NameSource, NameStatus, VarRef};

    /// The type given with a symbol's name is its row's, in the table's
    /// rows and in the layer's own; a later name without one keeps it.
    #[test]
    fn a_symbol_row_has_the_type_given_with_its_name() {
        let row = |id: i64, key: &str, name: &str, data_type: &str| NameRow {
            id,
            var: VarRef {
                program: "00000001".into(),
                block: "SYMBOLS".into(),
                var: key.into(),
            },
            name: name.into(),
            comment: String::new(),
            why: String::new(),
            source: NameSource::User,
            status: NameStatus::Accepted,
            at: String::new(),
            superseded_by: None,
            data_type: data_type.into(),
        };
        let rows = [
            row(1, "MW 12", "speed", "INT"),
            row(2, "MW 12", "rate", ""),
            row(3, "MD 20", "total", "REAL"),
            row(4, "MW 30", "mask", ""),
        ];
        let layer = Names::of_rows(&rows, "00000001", &[NameStatus::Accepted]);
        let table = SymbolTable::of_rows([TableRow {
            name: "Rate".into(),
            address: "MW    12".into(),
            data_type: "WORD".into(),
            comment: String::new(),
        }]);
        let text = sdf(&table, &layer, |_| None);
        let types = text
            .lines()
            .map(|l| {
                let fields = l
                    .split(',')
                    .map(|f| f.trim_matches('"').trim())
                    .collect::<Vec<_>>();
                (fields[0].to_owned(), fields[2].to_owned())
            })
            .collect::<Vec<_>>();
        let want = [("rate", "INT"), ("total", "REAL"), ("mask", "WORD")];
        let want = want
            .iter()
            .map(|(n, t)| ((*n).to_owned(), (*t).to_owned()))
            .collect::<Vec<_>>();
        assert_eq!(types, want);
    }

    #[test]
    fn an_address_is_spelled_as_step7_exports_it() {
        // (key, spelled) as rows of a STEP 7 SDF export show them
        let cases = [
            ("M 1.0", "M       1.0"),
            ("M 999.7", "M     999.7"),
            ("PIW 256", "PIW   256"),
            ("DB 315", "DB    315"),
            ("FC 9", "FC      9"),
            ("T 99", "T      99"),
        ];
        for (key, want) in cases {
            assert_eq!(spelled(key).as_deref(), Some(want), "{key}");
        }
    }

    #[test]
    fn a_row_is_padded_to_the_field_widths() {
        let row = TableRow {
            name: "pump_on".into(),
            address: "Q       4.0".into(),
            data_type: "BOOL".into(),
            comment: "says \"on\"".into(),
        };
        let text = line(&row);
        let fields = text
            .trim_end()
            .split("\",\"")
            .map(str::len)
            .collect::<Vec<_>>();
        // the quotes at either end count to the first and last field
        assert_eq!(fields, [25, 12, 10, 81]);
        assert!(text.ends_with("\"\r\n"));
    }

    #[test]
    fn a_symbol_only_the_layer_names_gets_a_type() {
        // (key, address, type)
        let cases = [
            ("Q 4.0", Some(("Q       4.0", "BOOL"))),
            ("MW 10", Some(("MW     10", "WORD"))),
            ("FB 7", Some(("FB      7", "FB      7"))),
            ("DB 8", Some(("DB      8", "FB      7"))),
            ("DB 9", Some(("DB      9", "DB      9"))),
            ("T 5", Some(("T       5", "TIMER"))),
            ("C 3", Some(("C       3", "COUNTER"))),
        ];
        let instance_fb = |db: u16| (db == 8).then_some(7);
        for (key, want) in cases {
            let got = layer_row(key, "x", instance_fb);
            let got = got
                .as_ref()
                .map(|r| (r.address.as_str(), r.data_type.as_str()));
            assert_eq!(got, want, "{key}");
        }
    }

    #[test]
    fn a_block_symbol_keeps_its_step7_type_even_when_layer_stores_kind() {
        let row = |id: i64, key: &str, name: &str, data_type: &str| NameRow {
            id,
            var: VarRef {
                program: "00000001".into(),
                block: "SYMBOLS".into(),
                var: key.into(),
            },
            name: name.into(),
            comment: String::new(),
            why: String::new(),
            source: NameSource::Agent,
            status: NameStatus::Accepted,
            at: String::new(),
            superseded_by: None,
            data_type: data_type.into(),
        };
        let rows = [
            row(1, "FB 10", "DriveCtrl", "FB"),
            row(2, "DB 8", "DriveInst", "DB"),
            row(3, "DB 9", "SharedData", "DB"),
        ];
        let layer = Names::of_rows(&rows, "00000001", &[NameStatus::Accepted]);
        let table = SymbolTable::of_rows([TableRow {
            name: "FB10".into(),
            address: "FB     10".into(),
            data_type: "FB     10".into(),
            comment: String::new(),
        }]);
        let text = sdf(&table, &layer, |db| (db == 8).then_some(10));
        let types = text
            .lines()
            .map(|l| {
                let fields = l
                    .split(',')
                    .map(|f| f.trim_matches('"').trim())
                    .collect::<Vec<_>>();
                (fields[0].to_owned(), fields[2].to_owned())
            })
            .collect::<Vec<_>>();
        assert_eq!(
            types,
            [
                ("DriveCtrl".to_owned(), "FB     10".to_owned()),
                ("DriveInst".to_owned(), "FB     10".to_owned()),
                ("SharedData".to_owned(), "DB      9".to_owned()),
            ]
        );
    }
}
