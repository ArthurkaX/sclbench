//! A UDT as STEP 7's "Generate source" writes it: `TYPE UDT n`, the block
//! record's fields, the stored STRUCT text, `END_TYPE`.

use super::super::core::subblocks::declaration_text_subblock;
use super::db_source::{header_fields, stored_lines};
use crate::text::stored_text;
use sclbench_s7p::Block;

/// The whole UDT source, lines joined with `\n`; `None` when the project
/// keeps no declaration text for it (uploaded blocks have no UDTs).
pub fn render(b: &Block) -> Option<String> {
    let stored = stored_text(&declaration_text_subblock(b)?.code);
    let mut lines = vec![format!("TYPE UDT {}", b.number)];
    lines.extend(header_fields(b));
    lines.push(String::new());
    lines.extend(stored_lines(&stored));
    lines.push("END_TYPE".to_string());
    Some(lines.join("\n"))
}
