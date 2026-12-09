//! What the decoder needs of the other blocks.

use super::{
    db_source,
    interfaces::block_interface,
    names::{InstanceNames, Names},
    subblocks::code_subblock,
};
use sclbench_mc7::{BlockKind, Blocks};
use sclbench_s7p::{Block, BlockType};
use std::collections::BTreeMap;

/// What the decoder needs of the other blocks: the interfaces of the blocks
/// a call may target and the members of the DBs. `interface_texts` are the
/// [`declaration_texts`] that name DB members.
pub fn known_blocks(
    blocks: &[Block],
    udt_texts: &BTreeMap<u16, String>,
    interface_texts: &BTreeMap<String, String>,
    names: &Names,
) -> Blocks {
    let mut known = Blocks::default();
    let instances = InstanceNames::of(names, blocks, udt_texts);
    for block in blocks {
        let Ok(number) = u16::try_from(block.number) else {
            continue;
        };
        let kind = match block.kind {
            BlockType::Fc => BlockKind::Fc,
            BlockType::Sfc => BlockKind::Sfc,
            BlockType::Fb => BlockKind::Fb,
            BlockType::Sfb => BlockKind::Sfb,
            BlockType::Db => {
                if let Some(code) = code_subblock(block) {
                    let members = db_source::declared_members(
                        block,
                        code,
                        interface_texts,
                        instances.of_db(block.number, &code.interface),
                    );
                    known.insert_data_block(number, members);
                }
                continue;
            }
            _ => continue,
        };
        let interface = code_subblock(block)
            .map(|subblock| block_interface(block, subblock, udt_texts, names))
            .unwrap_or_default();
        known.insert_interface(kind, number, interface);
    }
    known
}
