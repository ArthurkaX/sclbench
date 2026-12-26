//! `sclbench project dump`: hex dump of one subblock's three memo fields.

use super::subblocks::code_subblock;
use crate::exit::Failure;
use std::path::Path;

pub fn run(
    project: &Path,
    folder: Option<&str>,
    block: &str,
    subblock: Option<usize>,
) -> Result<(), Failure> {
    let p = super::super::open(project)?;
    let blocks = super::super::blocks_in(&p, folder)?;
    let b = super::super::find_block(&blocks, block)
        .ok_or_else(|| Failure::input("block not found"))?;
    let selected = match subblock {
        Some(n) => b.subblocks.iter().find(|s| s.kind.code() == n as u32),
        None => code_subblock(b),
    };
    let s = selected.ok_or_else(|| Failure::input("subblock not found"))?;
    outln!("subblock {}", s.kind.code())?;
    hex_dump("MC5CODE", &s.code)?;
    hex_dump("SSBPART", &s.interface)?;
    hex_dump("ADDINFO", &s.extra)?;
    Ok(())
}

fn hex_dump(label: &str, bytes: &[u8]) -> Result<(), Failure> {
    outln!("{label} ({} bytes):", bytes.len())?;
    for (i, chunk) in bytes.chunks(16).enumerate() {
        out!("{:08x}  ", i * 16)?;
        for byte in chunk {
            out!("{byte:02x} ")?;
        }
        outln!()?;
    }
    Ok(())
}
