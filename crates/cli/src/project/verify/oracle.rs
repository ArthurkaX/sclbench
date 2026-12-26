//! The oracle: STEP 7's own AWL export of the blocks being verified, read
//! from one file or a directory of `.awl` files, keyed by block, and
//! normalized to the lines the comparison looks at.

use crate::{symbols::SymbolTable, text::text};
pub use sclbench_awl::canonical_line;
use sclbench_awl::{SplitSource, Unit, split_source};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

/// The code page of STEP 7's exports on the PCs the oracles come from.
pub const ORACLE_ENCODING: &str = "windows-1251";

/// One file of the oracle split into blocks, with what kept it from being
/// read whole.
pub struct OracleFile {
    pub path: PathBuf,
    pub split: SplitSource,
}

/// The oracle: one file, or the `.awl` files of a directory in name order,
/// each split on its own (a file cut short then takes no block of the next
/// file with it, and its diagnostics name it and its own lines).
pub fn read_oracle(path: &Path) -> io::Result<Vec<OracleFile>> {
    if !path.is_dir() {
        let split = split_source(&fs::read(path)?);
        return Ok(vec![OracleFile {
            path: path.to_owned(),
            split,
        }]);
    }
    let mut files = fs::read_dir(path)?
        .collect::<io::Result<Vec<_>>>()?
        .into_iter()
        .map(|entry| entry.path())
        .filter(|entry| {
            entry.is_file()
                && entry
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("awl"))
        })
        .collect::<Vec<_>>();
    files.sort();
    let mut result = Vec::new();
    for file in files {
        let bytes = fs::read(&file)?;
        if is_header_only(&bytes) {
            continue;
        }
        let split = split_source(&bytes);
        result.push(OracleFile { path: file, split });
    }
    if result.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "oracle directory contains no .awl files",
        ));
    }
    Ok(result)
}

/// A file STEP 7 wrote for a block it rejected: the header and `BEGIN`, no
/// body and no `END_` line (oracle probe s1q6, `00 98 00 0A`). Left out, it
/// is a block missing in the oracle, as it is, and no diagnostic: STEP 7
/// writes it so.
fn is_header_only(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    lines.any(|line| line == "BEGIN") && lines.next().is_none() && !text.contains("END_")
}

/// The key a block is matched by on both sides: `FC12`, `DB3`.
pub fn block_key(kind: &str, number: u32) -> String {
    format!("{}{}", kind.to_ascii_uppercase(), number)
}

/// Oracle unit texts by block key. A later unit with the same key replaces
/// an earlier one.
pub fn units_by_key<'a>(
    units: impl IntoIterator<Item = &'a Unit>,
    symbols: &SymbolTable,
) -> BTreeMap<String, String> {
    // A symbolic export names its units (`FUNCTION "Pump_Ctrl"`)
    // instead of numbering them, so resolve those names through
    // the project symbol table.
    let blocks_by_name = symbols.blocks_by_name();
    let mut oracle_by_key = BTreeMap::new();
    for unit in units {
        let id = String::from_utf8_lossy(&unit.identifier);
        let mut parts = id.split_whitespace();
        if let (Some(kind), Some(number)) = (parts.next(), parts.next())
            && let Ok(number) = number.parse::<u32>()
        {
            oracle_by_key.insert(block_key(kind, number), text(&unit.source, ORACLE_ENCODING));
        } else if id.starts_with('"')
            && let Some((kind, number)) =
                blocks_by_name.get(&id.trim_matches('"').to_ascii_uppercase())
        {
            // The unit header carries only the name; the project
            // symbol table says which numbered block it is.
            oracle_by_key.insert(
                block_key(kind, *number),
                text(&unit.source, ORACLE_ENCODING),
            );
        }
    }
    oracle_by_key
}

/// The statements of an oracle unit: everything after `BEGIN` (from
/// `STRUCT` without one, else the whole text), comments, headers, networks
/// and titles dropped.
pub fn oracle_lines(source: &str) -> Vec<String> {
    let lines = source.lines().collect::<Vec<_>>();
    // Code and DB values follow `BEGIN`; a UDT has none, its content is
    // the STRUCT after the header (whose VERSION often differs from the
    // block record's: the sources were generated at another time).
    let start = lines
        .iter()
        .position(|line| line.trim().eq_ignore_ascii_case("BEGIN"))
        .map(|i| i + 1)
        .or_else(|| {
            lines
                .iter()
                .position(|line| line.trim().eq_ignore_ascii_case("STRUCT"))
        })
        .unwrap_or(0);
    lines[start..]
        .iter()
        .map(|line| canonical_line(line))
        .filter(|line| {
            !line.is_empty()
                && !line.starts_with("ORGANIZATION_BLOCK")
                && !line.starts_with("FUNCTION_BLOCK")
                && !line.starts_with("FUNCTION ")
                && !line.starts_with("DATA_BLOCK")
                && !line.starts_with("NETWORK")
                && !line.starts_with("TITLE")
                && !sclbench_awl::is_end_keyword(line)
                && *line != "BEGIN"
        })
        .collect()
}

/// The statements of decoded text, in the oracle's spelling.
pub fn decoded_lines(rendered: &str) -> Vec<String> {
    rendered
        .lines()
        .map(canonical_line)
        .filter(|line| !line.is_empty())
        .collect()
}

#[cfg(test)]
mod udt_tests {
    use super::{is_header_only, oracle_lines, read_oracle};

    /// Each file of a directory is split on its own: one cut short keeps
    /// the next file's block out of it, and its diagnostic is of its own
    /// lines; a header-only file is left out without one.
    #[test]
    fn a_file_cut_short_takes_nothing_of_the_next() {
        let dir = std::env::temp_dir().join(format!("sclbench-oracle-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files = [
            ("a.awl", "FUNCTION FC 1 : VOID\r\nBEGIN\r\nNOP 0\r\n"),
            (
                "b.awl",
                "FUNCTION FC 2 : VOID\r\nBEGIN\r\nNOP 0\r\nEND_FUNCTION\r\n",
            ),
            ("c.awl", "FUNCTION FC 3 : VOID\r\nBEGIN\r\n"),
        ];
        for (name, text) in files {
            std::fs::write(dir.join(name), text).unwrap();
        }
        let read = read_oracle(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let got = (read.iter())
            .map(|f| {
                let name = f.path.file_name().unwrap().to_string_lossy().into_owned();
                let units = (f.split.units.iter())
                    .map(|u| String::from_utf8_lossy(&u.identifier).into_owned())
                    .collect::<Vec<_>>();
                let lines = (f.split.diagnostics.iter())
                    .map(|d| d.line)
                    .collect::<Vec<_>>();
                (name, units, lines)
            })
            .collect::<Vec<_>>();
        assert_eq!(
            got,
            [
                ("a.awl".to_owned(), vec!["FC 1".to_owned()], vec![4]),
                ("b.awl".to_owned(), vec!["FC 2".to_owned()], vec![]),
            ]
        );
    }

    #[test]
    fn a_header_only_file_is_not_joined_to_the_next() {
        assert!(is_header_only(
            b"FUNCTION FC 9132 : VOID\r\nTITLE =\r\nVERSION : 0.1\r\n\r\nBEGIN\r\n"
        ));
        assert!(!is_header_only(
            b"FUNCTION FC 1 : VOID\r\nBEGIN\r\n      NOP 0; \r\nEND_FUNCTION\r\n"
        ));
        assert!(!is_header_only(
            b"FUNCTION FC 1 : VOID\r\nBEGIN\r\nEND_FUNCTION\r\n"
        ));
    }

    #[test]
    fn a_udt_is_compared_from_its_struct() {
        let source = "TYPE UDT 7\r\nAUTHOR : SOMEONE\r\nVERSION : 1.0\r\n\r\n\r\n  STRUCT \t\r\n   SPEED : INT ;\t//rpm\r\n   STATE : STRUCT \t\r\n    RUN : BOOL ;\t\r\n   END_STRUCT ;\t\r\n  END_STRUCT ;\t\r\nEND_TYPE\r\n";
        assert_eq!(
            oracle_lines(source),
            ["STRUCT", "SPEED : INT", "STATE : STRUCT", "RUN : BOOL"]
        );
    }

    #[test]
    fn a_member_named_like_a_keyword_is_kept() {
        let source = "DATA_BLOCK DB 3\r\n  STRUCT \t\r\n   END_OF_RUN : BOOL ;\t\r\n  END_STRUCT ;\t\r\nBEGIN\r\n   END_OF_RUN := TRUE; \r\nEND_DATA_BLOCK\r\n";
        assert_eq!(oracle_lines(source), ["END_OF_RUN := TRUE"]);
    }
}
