//! Named PLC tags loaded from `tia-tags.txt` in a `build --target tia` folder.

use super::lexer::canonical_addr;
use super::read_text;
use crate::exit::Failure;
use std::collections::BTreeMap;
use std::path::Path;

pub(crate) const TAGS_FILE: &str = "tia-tags.txt";

/// Case-insensitive name -> canonical address (without `:P`) and reverse map.
#[derive(Clone, Debug, Default)]
pub(crate) struct TagTable {
    by_name: BTreeMap<String, String>,
    by_addr: BTreeMap<String, String>,
}

/// Normalizes a `%address` from `tia-tags.txt` to match `Tok::Addr` without `:P`.
pub(crate) fn normalize_tag_addr(raw: &str) -> String {
    let trimmed = raw.trim();
    let no_pct = trimmed.strip_prefix('%').unwrap_or(trimmed);
    let canon = canonical_addr(no_pct);
    canon.strip_suffix(":P").unwrap_or(&canon).to_owned()
}

impl TagTable {
    pub(crate) fn load(build_dir: &Path) -> Result<Self, Failure> {
        let path = build_dir.join(TAGS_FILE);
        if !path.is_file() {
            return Ok(Self::default());
        }
        let text = read_text(&path)?;
        Ok(Self::parse(&text))
    }

    pub(crate) fn parse(text: &str) -> Self {
        let mut table = Self::default();
        for raw_line in text.lines() {
            let line = raw_line.trim_end_matches('\r');
            if line.trim().is_empty() {
                continue;
            }
            let mut cols = line.split('\t');
            let Some(raw_name) = cols.next().map(str::trim).filter(|s| !s.is_empty()) else {
                continue;
            };
            let name = raw_name
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .map(str::trim)
                .unwrap_or(raw_name);
            if name.is_empty() {
                continue;
            }
            let _ty = cols.next();
            let Some(addr) = cols.next().map(str::trim).filter(|s| !s.is_empty()) else {
                continue;
            };
            let norm_addr = normalize_tag_addr(addr);
            if norm_addr.is_empty() {
                continue;
            }
            let key = name.to_ascii_uppercase();
            table
                .by_addr
                .entry(norm_addr.clone())
                .or_insert_with(|| name.to_owned());
            table.by_name.entry(key).or_insert(norm_addr);
        }
        table
    }

    pub(crate) fn lookup_name(&self, name: &str) -> Option<&str> {
        self.by_name
            .get(&name.to_ascii_uppercase())
            .map(String::as_str)
    }

    pub(crate) fn lookup_addr(&self, addr: &str) -> Option<&str> {
        let base = addr.strip_suffix(":P").unwrap_or(addr);
        self.by_addr.get(base).map(String::as_str)
    }
}
