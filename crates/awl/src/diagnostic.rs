//! What keeps a source from being read whole: one type for every reader of
//! this crate (the split into blocks, a block's declarations, a DB's values,
//! the rows of a symbol table), so that a front end shows them all alike.
//! The file is the caller's: the readers see bytes only.

use crate::{Unit, UnitKind};
use serde::Serialize;
use std::fmt;

/// The reader that found the problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// Blocks out of a source ([`crate::split_source`]).
    Split,
    /// A block's declaration sections ([`crate::parse_declarations`]).
    Declarations,
    /// A DB's values after its `BEGIN` ([`crate::parse_declarations`]).
    Values,
    /// The rows of a symbol table ([`crate::parse_sdf`]).
    Symbols,
}

impl Stage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Split => "split",
            Self::Declarations => "declarations",
            Self::Values => "values",
            Self::Symbols => "symbols",
        }
    }
}

impl fmt::Display for Stage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for Stage {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DiagnosticKind {
    TruncatedBlock,
    UnsupportedDeclaration,
    MalformedActual,
    MalformedDeclaration,
    MalformedSdfRow,
}

impl DiagnosticKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TruncatedBlock => "truncated_block",
            Self::UnsupportedDeclaration => "unsupported_declaration",
            Self::MalformedActual => "malformed_actual",
            Self::MalformedDeclaration => "malformed_declaration",
            Self::MalformedSdfRow => "malformed_sdf_row",
        }
    }

    /// Each kind is found by one reader only.
    pub fn stage(self) -> Stage {
        match self {
            Self::TruncatedBlock => Stage::Split,
            Self::UnsupportedDeclaration | Self::MalformedDeclaration => Stage::Declarations,
            Self::MalformedActual => Stage::Values,
            Self::MalformedSdfRow => Stage::Symbols,
        }
    }
}

impl fmt::Display for DiagnosticKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for DiagnosticKind {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

/// The block a diagnostic is of: its kind, its name as the source writes
/// it, the line its header is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticUnit {
    pub kind: UnitKind,
    pub identifier: Vec<u8>,
    pub line_start: usize,
}

impl DiagnosticUnit {
    pub fn of(unit: &Unit) -> Self {
        Self {
            kind: unit.kind,
            identifier: unit.identifier.clone(),
            line_start: unit.line_start,
        }
    }
}

/// A problem a reader found, at a one-based line of the source it read
/// (the column, one-based, where the reader knows it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub kind: DiagnosticKind,
    pub line: usize,
    pub column: Option<usize>,
    /// The block, for a problem inside one (none for a symbol table's row).
    pub unit: Option<DiagnosticUnit>,
    pub message: String,
}

impl Diagnostic {
    pub fn stage(&self) -> Stage {
        self.kind.stage()
    }

    /// What a front end shows and writes as JSON, the file it read added
    /// and the block's name in the file's encoding (`decode`).
    pub fn view<'a>(
        &'a self,
        file: Option<&'a str>,
        decode: impl Fn(&[u8]) -> String,
    ) -> DiagnosticView<'a> {
        DiagnosticView {
            kind: self.kind,
            line: self.line,
            message: &self.message,
            stage: self.stage(),
            column: self.column,
            unit: self.unit.as_ref().map(|u| UnitView {
                kind: u.kind,
                id: decode(&u.identifier),
                line: u.line_start,
            }),
            file,
        }
    }
}

/// A diagnostic as shown: JSON fields in this order (the first three are
/// those of the earlier shape), or one text line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiagnosticView<'a> {
    pub kind: DiagnosticKind,
    pub line: usize,
    pub message: &'a str,
    pub stage: Stage,
    pub column: Option<usize>,
    pub unit: Option<UnitView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitView {
    pub kind: UnitKind,
    pub id: String,
    pub line: usize,
}

impl fmt::Display for DiagnosticView<'_> {
    /// `FILE:LINE: MESSAGE (STAGE KIND[, column C][; UNIT ID from line L])`:
    /// the part before the parenthesis is the line front ends wrote before.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.file {
            Some(file) => write!(f, "{file}:{}: ", self.line)?,
            None => write!(f, "line {}: ", self.line)?,
        }
        write!(f, "{} ({} {}", self.message, self.stage, self.kind)?;
        if let Some(column) = self.column {
            write!(f, ", column {column}")?;
        }
        if let Some(unit) = &self.unit {
            write!(f, "; {} {} from line {}", unit.kind, unit.id, unit.line)?;
        }
        f.write_str(")")
    }
}

/// The view without a file, the block's name read as UTF-8.
impl Serialize for Diagnostic {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        (self.view(None, |bytes| String::from_utf8_lossy(bytes).into_owned())).serialize(s)
    }
}

#[cfg(test)]
mod tests {
    use super::{Diagnostic, DiagnosticKind, DiagnosticUnit, Stage};
    use crate::UnitKind;

    #[test]
    fn diagnostic_kinds_round_trip_to_legacy_text() {
        for (text, kind, stage) in [
            ("truncated_block", DiagnosticKind::TruncatedBlock, "split"),
            (
                "unsupported_declaration",
                DiagnosticKind::UnsupportedDeclaration,
                "declarations",
            ),
            (
                "malformed_actual",
                DiagnosticKind::MalformedActual,
                "values",
            ),
            (
                "malformed_declaration",
                DiagnosticKind::MalformedDeclaration,
                "declarations",
            ),
            (
                "malformed_sdf_row",
                DiagnosticKind::MalformedSdfRow,
                "symbols",
            ),
        ] {
            assert_eq!(kind.as_str(), text);
            assert_eq!(serde_json::to_string(&kind).unwrap(), format!("\"{text}\""));
            assert_eq!(kind.stage().as_str(), stage);
        }
        assert_eq!(serde_json::to_string(&Stage::Values).unwrap(), "\"values\"");
    }

    /// The same facts in the text line and in JSON; the earlier keys first.
    #[test]
    fn a_view_shows_the_same_in_text_and_json() {
        let d = Diagnostic {
            kind: DiagnosticKind::TruncatedBlock,
            line: 3,
            column: None,
            unit: Some(DiagnosticUnit {
                kind: UnitKind::Function,
                identifier: b"FC 5".to_vec(),
                line_start: 1,
            }),
            message: "block has no matching END_ terminator".into(),
        };
        let lossy = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        let view = d.view(Some("a.awl"), lossy);
        assert_eq!(
            view.to_string(),
            "a.awl:3: block has no matching END_ terminator \
             (split truncated_block; FUNCTION FC 5 from line 1)"
        );
        assert_eq!(
            serde_json::to_string(&view).unwrap(),
            r#"{"kind":"truncated_block","line":3,"message":"block has no matching END_ terminator","stage":"split","column":null,"unit":{"kind":"FUNCTION","id":"FC 5","line":1},"file":"a.awl"}"#
        );
        // without a file: no key, the line says so
        assert!(!serde_json::to_string(&d).unwrap().contains("file"));
        let row = Diagnostic {
            kind: DiagnosticKind::MalformedSdfRow,
            line: 2,
            column: Some(7),
            unit: None,
            message: "m".into(),
        };
        assert_eq!(
            row.view(None, lossy).to_string(),
            "line 2: m (symbols malformed_sdf_row, column 7)"
        );
    }
}
