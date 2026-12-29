//! What each kept IO list gave the project, for `sclbench evidence`: its
//! entries, those at an address the code uses and the spare ones, and the
//! tag it claims for each address.

pub(crate) use super::address::Span;
use super::{
    EARLIER_NOTE,
    address::{IO_AREAS, parse},
    file_name, read,
    table::Found,
};
use crate::{exit::Failure, project::globals::Symbol};
use sclbench_db::Store;

/// One kept list read again by today's rules.
pub(crate) struct Given {
    pub file: String,
    pub imported_at: String,
    /// `None` for a list of an earlier version, which is not read.
    pub read: Option<Entries>,
}

pub(crate) struct Entries {
    pub format: String,
    /// A STEP 7 symbol table (`.sdf`, `.asc`), not the IO template.
    pub symbol_table: bool,
    /// Rows naming an address.
    pub rows: usize,
    /// Template rows not filled in yet.
    pub blank: usize,
    /// Rows at an address the code of some program uses.
    pub used: usize,
    pub claims: Vec<TagClaim>,
}

/// The tag a row gives an address.
pub(crate) struct TagClaim {
    pub key: String,
    pub tag: String,
    pub line: usize,
}

impl Given {
    pub fn note(&self) -> Option<&'static str> {
        self.read.is_none().then_some(EARLIER_NOTE)
    }
}

/// Every kept list, oldest first, against the addresses the code uses.
pub(crate) fn given(store: &Store, used: &[Span]) -> Result<Vec<Given>, Failure> {
    let lists = store
        .io_lists()
        .map_err(|e| Failure::input(e.to_string()))?;
    Ok(lists
        .into_iter()
        .map(|list| {
            let file = file_name(&list.imported_from);
            let read = read::read(&file, &list.bytes).ok().map(|parsed| Entries {
                symbol_table: parsed.found != Found::Header,
                rows: parsed.rows.len(),
                blank: parsed.blank,
                used: parsed
                    .rows
                    .iter()
                    .filter_map(|row| Span::of(&row.key))
                    .filter(|entry| used.iter().any(|span| span.matched(entry).is_some()))
                    .count(),
                claims: parsed
                    .rows
                    .into_iter()
                    .filter(|row| !row.tag.is_empty())
                    .map(|row| TagClaim {
                        key: row.key,
                        tag: row.tag,
                        line: row.line,
                    })
                    .collect(),
                format: parsed.format,
            });
            Given {
                file,
                imported_at: list.imported_at,
                read,
            }
        })
        .collect())
}

/// How many I/Q/PI/PQ addresses `used` holds, and how many of them
/// some readable kept list describes (as `io template --missing` counts).
pub(crate) fn described(store: &Store, used: &[Span]) -> Result<(usize, usize), Failure> {
    let entries: Vec<Span> = super::stored(store)?
        .read
        .iter()
        .flat_map(|list| list.parsed.rows.iter())
        .filter_map(|row| Span::of(&row.key))
        .collect();
    let used: Vec<&Span> = used
        .iter()
        .filter(|span| IO_AREAS.contains(&span.area()))
        .collect();
    let described = used
        .iter()
        .filter(|span| entries.iter().any(|entry| span.matched(entry).is_some()))
        .count();
    Ok((used.len(), described))
}

/// An address another source spells, as the lists and symbols key it.
pub(crate) fn key_of(address: &str) -> Option<String> {
    parse(address).ok()
}

/// The addresses the code of a program with these symbols uses.
pub(crate) fn used_spans(symbols: &[Symbol]) -> Vec<Span> {
    symbols
        .iter()
        .filter(|s| !s.users.is_empty())
        .filter_map(|s| Span::of(&s.variable.var))
        .collect()
}

/// Whether `address` is among `used`, in any width or through the
/// peripheral area.
pub(crate) fn uses(used: &[Span], address: &str) -> bool {
    key_of(address)
        .and_then(|key| Span::of(&key))
        .is_some_and(|span| used.iter().any(|own| own.matched(&span).is_some()))
}
