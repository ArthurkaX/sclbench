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
