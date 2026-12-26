//! Step 4: where the normalized oracle and decoded lines first differ, and
//! the code bytes behind that line.

use super::{decode::DecodedBlock, report::Evidence};
use crate::text::hex_bytes;
use sclbench_s7p::Subblock;

/// Index of the first line that differs, a missing line on either side
/// included.
pub fn first_difference(left: &[String], right: &[String]) -> Option<usize> {
    (0..left.len().max(right.len())).find(|i| left.get(*i) != right.get(*i))
}

/// The code at the first differing line: decoded line `n` is instruction
/// `n`, so its offset locates the bytes (the end of the code when the
/// decoded side ran out of lines).
pub fn mismatch_evidence(
    decoded: &DecodedBlock,
    code: &Subblock,
    line_index: usize,
    left: &[String],
) -> Evidence {
    let byte_offset = decoded
        .instructions
        .get(line_index)
        .map_or(code.code.len(), |i| i.offset);
    // The block end (BE, `65 00`) is not part of any statement.
    let bytes = code.code.strip_suffix(&[0x65, 0x00]).unwrap_or(&code.code);
    let window = bytes
        .get(byte_offset..byte_offset.saturating_add(16).min(bytes.len()))
        .unwrap_or(&[]);
    let leading = bytes
        .get(byte_offset..byte_offset.saturating_add(2).min(bytes.len()))
        .unwrap_or(&[]);
    Evidence {
        block: decoded.key.clone(),
        byte_offset,
        leading_bytes: hex_bytes(leading),
        bytes: hex_bytes(window),
        oracle_lines: left.iter().skip(line_index).take(5).cloned().collect(),
    }
}
