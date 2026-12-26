//! A program's symbol table: `YDBs/<dir>/SYMLIST.DBF`, one record per
//! symbol. Which `<dir>` belongs to which S7 program is kept in
//! `YDBs/YLNKLIST.DBF` (program → symbol list id) and `YDBs/SYMLISTS.DBF`
//! (symbol list id → directory). The rows are given as raw bytes: the
//! fields hold the ANSI code page of the PC that wrote them, and each
//! caller decodes them as it shows them.

use crate::{Dbf, Files, Record, Value};
use std::path::{Path, PathBuf};

/// One symbol: the four fields an SDF export of the table writes, as the
/// record holds them (padded with blanks to the field widths 24, 12, 10
/// and 80).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolRow {
    pub name: Vec<u8>,
    /// `_OPIEC`: the address as STEP 7 spells it (`M       1.0`).
    pub address: Vec<u8>,
    pub data_type: Vec<u8>,
    pub comment: Vec<u8>,
}

/// `YLNKLIST.DBF` record kinds linking an S7 program (`TOT`) to its symbol
/// list (`SOT`), as STEP 7 writes them.
const LINK_PROGRAM: u32 = 1_327_361;
const LINK_SYMBOL_LIST: u32 = 1_126_401;

/// The rows of a parsed `SYMLIST.DBF` in its record order, deleted records
/// left out. A record without a `_SKZ` field names nothing and is skipped;
/// another field it lacks is empty.
pub fn symbol_rows(dbf: &Dbf) -> Vec<SymbolRow> {
    let field = |record: &Record, name: &str| field_bytes(record, name).map(<[u8]>::to_vec);
    (dbf.records.iter())
        .filter(|record| !record.deleted)
        .filter_map(|record| {
            Some(SymbolRow {
                name: field(record, "_SKZ")?,
                address: field(record, "_OPIEC").unwrap_or_default(),
                data_type: field(record, "_DATATYP").unwrap_or_default(),
                comment: field(record, "_COMMENT").unwrap_or_default(),
            })
        })
        .collect()
}

/// A character or number field's bytes; `None` for a memo field or a
/// field the record lacks.
pub fn field_bytes<'a>(record: &'a Record, name: &str) -> Option<&'a [u8]> {
    let value = (record.fields.iter())
        .find(|(field, _)| field.eq_ignore_ascii_case(name))?
        .1;
    match value {
        Value::Bytes(bytes) | Value::Number(bytes) => Some(bytes),
        Value::MemoPointer { .. } => None,
    }
}

/// Every `SYMLIST.DBF` under the project's `YDBs`, whichever program it
/// belongs to.
pub fn symbol_lists(files: &Files) -> Vec<PathBuf> {
    let Ok(Some(ydbs)) = files.locate(Path::new(""), "YDBs") else {
        return Vec::new();
    };
    (files.subdirs(&ydbs).iter())
        .filter_map(|dir| files.locate(dir, "SYMLIST.DBF").ok().flatten())
        .collect()
}

/// The `SYMLIST.DBF` of the S7 program `program_id`: through the project's
/// links, else the only symbol list there is when the project has one
/// program (a project copied without its link table).
pub fn program_symbol_list(
    files: &Files,
    program_id: u32,
    single_program: bool,
) -> Option<PathBuf> {
    let ydbs = files.locate(Path::new(""), "YDBs").ok()??;
    let dir = linked_dir(files, &ydbs, program_id).or_else(|| {
        let subdirs = files.subdirs(&ydbs);
        match subdirs.as_slice() {
            [only] if single_program => Some(only.clone()),
            _ => None,
        }
    })?;
    files.locate(&dir, "SYMLIST.DBF").ok()?
}

fn linked_dir(files: &Files, ydbs: &Path, program_id: u32) -> Option<PathBuf> {
    let table = |name: &str| -> Option<Dbf> {
        let path = files.locate(ydbs, name).ok()??;
        Dbf::parse(&files.read(&path).ok()?).ok()
    };
    let text = |record: &Record, name: &str| -> String {
        let bytes = field_bytes(record, name).unwrap_or_default();
        let bytes = bytes.split(|b| *b == 0).next().unwrap_or_default();
        String::from_utf8_lossy(bytes).trim().to_owned()
    };
    let number = |record: &Record, name: &str| text(record, name).parse::<u32>().ok();
    let links = table("YLNKLIST.DBF")?;
    let list_id = (links.records.iter())
        .filter(|record| !record.deleted)
        .find(|record| {
            number(record, "TOT") == Some(LINK_PROGRAM)
                && number(record, "TOI") == Some(program_id)
                && number(record, "SOT") == Some(LINK_SYMBOL_LIST)
        })
        .map(|record| text(record, "SOI"))?;
    let lists = table("SYMLISTS.DBF")?;
    let dir = (lists.records.iter())
        .filter(|record| !record.deleted)
        .find(|record| text(record, "_ID") == list_id)
        .map(|record| text(record, "_DBPATH"))?;
    files.locate(ydbs, &dir).ok()?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    /// A dBase III table of character fields: (name, width) and the rows'
    /// values, `*` in front of a deleted row's name.
    fn dbf(fields: &[(&str, usize)], rows: &[&[&str]]) -> Vec<u8> {
        let record_len = 1 + fields.iter().map(|(_, w)| w).sum::<usize>();
        let header_len = 32 + 32 * fields.len() + 1;
        let mut b = vec![0x03, 0, 0, 0];
        b.extend((rows.len() as u32).to_le_bytes());
        b.extend((header_len as u16).to_le_bytes());
        b.extend((record_len as u16).to_le_bytes());
        b.resize(32, 0);
        for (name, width) in fields {
            let mut f = [0u8; 32];
            f[..name.len()].copy_from_slice(name.as_bytes());
            f[11] = b'C';
            f[16] = *width as u8;
            b.extend(f);
        }
        b.push(0x0D);
        for row in rows {
            let (deleted, first) = match row[0].strip_prefix('*') {
                Some(rest) => (true, rest),
                None => (false, row[0]),
            };
            b.push(if deleted { b'*' } else { b' ' });
            for (i, (_, width)) in fields.iter().enumerate() {
                let value = if i == 0 { first } else { row[i] };
                b.extend(format!("{value:<width$}").as_bytes());
            }
        }
        b.push(0x1A);
        b
    }

    fn files(entries: &[(&str, Vec<u8>)]) -> Files {
        let map: BTreeMap<String, Vec<u8>> = (entries.iter())
            .map(|(path, bytes)| ((*path).to_owned(), bytes.clone()))
            .collect();
        Files::Stored {
            label: PathBuf::from("p"),
            files: Arc::new(map),
        }
    }

    const SYMLIST: [(&str, usize); 4] = [
        ("_SKZ", 24),
        ("_OPIEC", 12),
        ("_DATATYP", 10),
        ("_COMMENT", 80),
    ];

    #[test]
    fn rows_keep_the_record_order_and_bytes() {
        let bytes = dbf(
            &SYMLIST,
            &[
                &["pump_on", "Q       4.0", "BOOL", "says \"on\""],
                &["*gone", "M       0.0", "BOOL", ""],
                &["Motor", "FB     10", "FB     10", ""],
            ],
        );
        let rows = symbol_rows(&Dbf::parse(&bytes).unwrap());
        let names: Vec<_> = rows.iter().map(|r| r.name.trim_ascii_end()).collect();
        assert_eq!(names, [b"pump_on".as_slice(), b"Motor"]);
        assert_eq!(rows[0].address, format!("{:<12}", "Q       4.0").as_bytes());
        assert_eq!(rows[0].comment.trim_ascii_end(), b"says \"on\"");
    }

    /// (links, lists, program, single) → the folder found
    #[test]
    fn a_program_finds_its_symbol_list() {
        let links = dbf(
            &[("TOT", 10), ("TOI", 10), ("SOT", 10), ("SOI", 10)],
            &[
                &["1327361", "7", "1126401", "2"],
                &["1327361", "8", "1126401", "1"],
            ],
        );
        let lists = dbf(
            &[("_ID", 10), ("_DBPATH", 20)],
            &[&["1", "S7_PROGR.001"], &["2", "S7_PROGR.002"]],
        );
        let list = dbf(&SYMLIST, &[&["a", "M       0.0", "BOOL", ""]]);
        let both = files(&[
            ("YDBs/YLNKLIST.DBF", links.clone()),
            ("YDBs/SYMLISTS.DBF", lists.clone()),
            ("YDBs/S7_PROGR.001/SYMLIST.DBF", list.clone()),
            ("YDBs/S7_PROGR.002/SYMLIST.DBF", list.clone()),
        ]);
        let one = files(&[("YDBs/S7_PROGR.001/SYMLIST.DBF", list.clone())]);
        let cases: [(&Files, u32, bool, Option<&str>); 5] = [
            (&both, 7, false, Some("YDBs/S7_PROGR.002/SYMLIST.DBF")),
            (&both, 8, false, Some("YDBs/S7_PROGR.001/SYMLIST.DBF")),
            (&both, 9, false, None),
            (&one, 3, true, Some("YDBs/S7_PROGR.001/SYMLIST.DBF")),
            (&one, 3, false, None),
        ];
        for (files, program, single, want) in cases {
            let got = program_symbol_list(files, program, single);
            assert_eq!(got.as_deref(), want.map(Path::new), "program {program}");
        }
        assert_eq!(symbol_lists(&both).len(), 2);
    }
}
