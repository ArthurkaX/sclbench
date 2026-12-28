//! A block of a source as the readers give it: its kind, its name, its
//! header's attributes and where it stands in the source.

use serde::Serialize;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnitKind {
    Function,
    FunctionBlock,
    OrganizationBlock,
    DataBlock,
    Type,
}

impl UnitKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Function => "FUNCTION",
            Self::FunctionBlock => "FUNCTION_BLOCK",
            Self::OrganizationBlock => "ORGANIZATION_BLOCK",
            Self::DataBlock => "DATA_BLOCK",
            Self::Type => "TYPE",
        }
    }
}

impl fmt::Display for UnitKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for UnitKind {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
/// A raw byte key/value attribute from a block header.
pub struct Attribute {
    pub key: Vec<u8>,
    pub value: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
/// One block and its exact source byte and line span.
pub struct Unit {
    pub kind: UnitKind,
    pub identifier: Vec<u8>,
    pub attributes: Vec<Attribute>,
    pub line_start: usize,
    pub line_end: usize,
    pub byte_start: usize,
    pub byte_end: usize,
    pub source: Vec<u8>,
}

/// The block a unit's identifier names (`FC 110` → `FC110`, `"Motor"` → its block through the
/// symbol table). A DB header goes on with the FB or UDT it is made of and a symbol may be
/// followed by the instance FB (`DB226 FB201`, `DB 226 FB 201`, `DB226 "Sym"`, `"Sym" FB201`,
/// `DB5 UDT3`); only the first word is the unit's own block.
pub fn unit_block_name(
    ident: &str,
    symbols: &std::collections::BTreeMap<String, String>,
) -> Option<String> {
    let id = ident.trim();
    if let Some(sym) = id.strip_prefix('"').and_then(|s| {
        let end = s.find('"')?;
        Some(&s[..end])
    }) {
        return symbols.get(&sym.to_ascii_lowercase()).cloned();
    }
    let word = first_word(id);
    if word.is_empty() {
        return None;
    }
    let norm: String = word.chars().filter(|c| !c.is_whitespace()).collect();
    if norm.chars().any(|c| c.is_ascii_digit()) {
        return Some(norm);
    }
    symbols.get(&norm.to_ascii_lowercase()).cloned()
}

/// A word with the number after it when blanks stand between them (`FB 10`, `DB 226`), not the
/// qualifiers that follow a DB's own name.
fn first_word(text: &str) -> &str {
    let text = text.trim();
    let end = text
        .find(|c: char| !c.is_alphanumeric() && c != '_')
        .unwrap_or(text.len());
    let word = &text[..end];
    if word.chars().all(char::is_alphabetic) {
        let rest = &text[end..];
        let blanks = rest.len() - rest.trim_start().len();
        let digits = rest[blanks..]
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len() - blanks);
        if digits > 0 {
            return &text[..end + blanks + digits];
        }
    }
    word
}

#[cfg(test)]
mod tests {
    use super::UnitKind;

    #[test]
    fn unit_keywords_round_trip_to_legacy_text() {
        for (word, kind) in [
            ("FUNCTION", UnitKind::Function),
            ("FUNCTION_BLOCK", UnitKind::FunctionBlock),
            ("ORGANIZATION_BLOCK", UnitKind::OrganizationBlock),
            ("DATA_BLOCK", UnitKind::DataBlock),
            ("TYPE", UnitKind::Type),
        ] {
            assert_eq!(kind.as_str(), word);
            assert_eq!(serde_json::to_string(&kind).unwrap(), format!("\"{word}\""));
        }
    }
}
