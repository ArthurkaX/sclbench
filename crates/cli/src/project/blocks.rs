//! `sclbench project blocks`: the block records of a folder with their
//! subblock lengths.

use crate::{exit::Failure, symbols::SymbolTable, text::text};
use sclbench_s7p::{Block, BlockType, Subblock};
use std::path::Path;

pub fn run(project: &Path, folder: Option<&str>, json: bool) -> Result<(), Failure> {
    let p = super::open(project)?;
    let blocks = super::blocks_in(&p, folder)?;
    let symbols = SymbolTable::for_project(&p);
    // A generated source names a block by its symbol (`"F_GLOBDB".MODE`):
    // the listing gives it, so a tool reading such text finds the block.
    let symbol = |b: &Block| {
        symbols
            .name_of(&format!("{} {}", b.kind, b.number))
            .map(str::to_owned)
    };
    if json {
        let rows = blocks
            .iter()
            .map(|b| block_json(b, symbol(b)))
            .collect::<Vec<_>>();
        outln!("{}", serde_json::Value::from(rows))?;
    } else {
        for b in &blocks {
            print_block(b, symbol(b))?;
        }
    }
    Ok(())
}

/// A stored text field for display: windows-1251, padding trimmed.
pub(super) fn field(bytes: &[u8]) -> String {
    text(bytes, "windows-1251").trim().to_owned()
}

/// The block version as STEP 7 shows it: stored as a decimal byte whose
/// nibbles are major and minor (`18` = 0x12 → `1.2`); anything that is not
/// a number stays as stored.
pub(super) fn display_version(bytes: &[u8]) -> String {
    let raw = String::from_utf8_lossy(bytes).trim().to_string();
    raw.parse::<u8>()
        .map(|value| format!("{}.{}", value >> 4, value & 0x0f))
        .unwrap_or(raw)
}

fn block_json(b: &Block, symbol: Option<String>) -> serde_json::Value {
    serde_json::json!({
        "symbol": symbol,
        "id": b.id, "type": b.kind, "type_code": b.kind.code(), "number": b.number,
        "language": b.language.code(), "name": field(&b.name),
        "family": field(&b.family), "author": field(&b.author),
        "version": display_version(&b.version), "version_code": field(&b.version),
        "subblocks": b.subblocks.iter().map(subblock_json).collect::<Vec<_>>()
    })
}

fn subblock_json(s: &Subblock) -> serde_json::Value {
    serde_json::json!({
        "type": s.kind.code(),
        "lengths": {"MC5CODE": s.lengths[0], "SSBPART": s.lengths[1], "ADDINFO": s.lengths[2]},
        "timestamp1": field(&s.timestamp1), "timestamp2": field(&s.timestamp2),
        "author": field(&s.author), "family": field(&s.family),
        "name": field(&s.name), "version": field(&s.version)
    })
}

fn print_block(b: &Block, symbol: Option<String>) -> Result<(), Failure> {
    let kind = match b.kind {
        BlockType::Unknown(code) => format!("UNKNOWN({code})"),
        known => known.to_string(),
    };
    outln!(
        "{}{} lang={} subblocks={} name={} family={} author={} version={}",
        kind,
        b.number,
        b.language.code(),
        b.subblocks.len(),
        field(&b.name),
        field(&b.family),
        field(&b.author),
        display_version(&b.version)
    )?;
    if let Some(symbol) = symbol {
        outln!("  symbol \"{symbol}\"")?;
    }
    for s in &b.subblocks {
        outln!(
            "  subblock {} MC5CODE={} SSBPART={} ADDINFO={}",
            s.kind.code(),
            s.lengths[0],
            s.lengths[1],
            s.lengths[2]
        )?;
    }
    Ok(())
}
