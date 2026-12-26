//! Step 2: one block decoded to instructions (or DB values) and rendered
//! as the text compared with the oracle.

use super::{load::Input, oracle::block_key, report::FirstUnknown};
use crate::{
    project::{
        core::subblocks::{code_subblock, holds_code, network_table},
        db::db_source,
        db::udt_source,
        interfaces::block_interface,
    },
    text::hex_bytes,
};
use sclbench_mc7::{Instr, Interface};
use sclbench_s7p::{Block, BlockType, Subblock};

pub struct DecodedBlock<'a> {
    pub key: String,
    pub code: Option<&'a Subblock>,
    pub interface: Interface,
    /// Empty for a block whose code subblock holds no MC7 (`holds_code`):
    /// a DB's holds values, a UDT has no code, a VAT holds its table, an
    /// SFC or SFB a stub.
    pub instructions: Vec<Instr>,
    /// `DecodedCode::coverage_faults` of the code; none without MC7.
    pub coverage_faults: Vec<sclbench_mc7::CoverageFault>,
}

pub fn decode<'a>(b: &'a Block, input: &Input) -> DecodedBlock<'a> {
    let code = code_subblock(b);
    let mut interface = code
        .map(|s| block_interface(b, s, &input.udt_texts, &crate::project::core::naming::NONE))
        .unwrap_or_default();
    sclbench_mc7::name_instances(&mut interface, &input.known);
    let (instructions, coverage_faults) = code
        .filter(|_| holds_code(b))
        .map(|s| {
            let network_table = network_table(b, s);
            let decoded = sclbench_mc7::decode_code(
                &s.code,
                &interface,
                &input.known,
                network_table.as_ref(),
            );
            let faults = decoded.coverage_faults(s.code.len());
            (decoded.instructions, faults)
        })
        .unwrap_or_default();
    DecodedBlock {
        key: block_key(b.kind.as_str(), b.number),
        code,
        interface,
        instructions,
        coverage_faults,
    }
}

impl DecodedBlock<'_> {
    pub fn unknown_count(&self) -> usize {
        self.instructions.iter().filter(|i| i.is_unknown()).count()
    }

    /// The first instruction the decoder did not recognise, with 8 bytes
    /// of context on either side.
    pub fn first_unknown(&self, block_type: &str) -> Option<FirstUnknown> {
        let index = self.instructions.iter().position(Instr::is_unknown)?;
        let instr = &self.instructions[index];
        let start = instr.offset.saturating_sub(8);
        let end = instr
            .offset
            .saturating_add(instr.bytes.len())
            .saturating_add(8)
            .min(self.code.map_or(0, |s| s.code.len()));
        let window = self
            .code
            .and_then(|s| s.code.get(start..end))
            .unwrap_or(&[]);
        Some(FirstUnknown {
            offset: instr.offset,
            bytes: hex_bytes(window),
            form: hex_bytes(&instr.bytes),
            block_type: block_type.to_owned(),
            resynchronises: self.instructions[index + 1..]
                .iter()
                .any(|next| !next.is_unknown()),
        })
    }
}

/// The text compared with the oracle: `name := value` lines for a DB, the
/// whole source for a UDT, one instruction per line otherwise (an unknown
/// one shows its operand only).
pub fn render(
    b: &Block,
    decoded: &DecodedBlock,
    input: &Input,
    symbols: Option<&sclbench_mc7::GlobalSymbols>,
) -> String {
    match b.kind {
        BlockType::Db => {
            return decoded
                .code
                .map_or_else(String::new, |code| db_values(b, code, input));
        }
        BlockType::Udt => return udt_source::render(b).unwrap_or_default(),
        _ => {}
    }
    decoded
        .instructions
        .iter()
        .map(|instruction| match symbols {
            Some(symbols) => instruction.text_named(symbols),
            None => instruction.text(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The DB's actual values, named from its declaration text when the names
/// line up one to one with the stored values.
fn db_values(b: &Block, code: &Subblock, input: &Input) -> String {
    db_source::named_values(b, code, &input.interface_texts, &input.instances)
        .iter()
        .filter_map(sclbench_mc7::DbValue::line)
        .collect::<Vec<_>>()
        .join("\n")
}
