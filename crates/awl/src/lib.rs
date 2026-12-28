//! STEP 7 AWL text sources: canonical comparison, lossless block splitting,
//! and symbol table parsing.

mod canonical;
mod decl;
mod diagnostic;
mod encoding;
mod german;
mod sdf;
mod split;
mod unit;

pub use canonical::canonical_line;
pub use decl::{
    Decl, DeclParse, DeclSection, DeclarationTree, Layout, LayoutIssue, is_end_keyword, layout,
    parse_declarations,
};
pub use diagnostic::{Diagnostic, DiagnosticKind, DiagnosticUnit, DiagnosticView, Stage, UnitView};
pub use encoding::{DecodeError, decode};
pub use german::{Translation, TranslationError, translate_german_stl};
pub use sclbench_decl::{Comments, Kind, Lexeme, lexeme_at, lexemes};
pub use sdf::{SDF_WIDTHS, SdfEntry, SdfParse, parse_sdf, sdf_line, step7_sdf_fields};
pub use split::{SplitSource, split_source};
pub use unit::{Attribute, Unit, UnitKind, unit_block_name};
