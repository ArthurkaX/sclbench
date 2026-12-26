//! What the decoder needs of the other blocks.

use super::super::core::subblocks::code_subblock;
use super::super::interfaces::block_interface;
use super::super::names::{InstanceNames, Names};
use super::db_source;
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
    let instances = InstanceNames::of(names, blocks, udt_texts);
    known_blocks_with_instances(blocks, udt_texts, interface_texts, names, &instances)
}

/// [`known_blocks`] with the layer's instance names already read.
pub fn known_blocks_with_instances(
    blocks: &[Block],
    udt_texts: &BTreeMap<u16, String>,
    interface_texts: &BTreeMap<String, String>,
    names: &Names,
    instances: &InstanceNames,
) -> Blocks {
    let read = |block: &Block| -> Option<KnownBlock> {
        let number = u16::try_from(block.number).ok()?;
        let kind = match block.kind {
            BlockType::Fc => BlockKind::Fc,
            BlockType::Sfc => BlockKind::Sfc,
            BlockType::Fb => BlockKind::Fb,
            BlockType::Sfb => BlockKind::Sfb,
            BlockType::Db => {
                let code = code_subblock(block)?;
                let members = db_source::declared_members(
                    block,
                    code,
                    interface_texts,
                    instances.of_db(block.number, &code.interface),
                );
                return Some(KnownBlock::Data(number, members));
            }
            _ => return None,
        };
        let interface = code_subblock(block)
            .map(|subblock| block_interface(block, subblock, udt_texts, names))
            .unwrap_or_default();
        Some(KnownBlock::Interface(kind, number, Box::new(interface)))
    };
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(8)
        .min(blocks.len());
    let mut known = Blocks::default();
    if threads < 2 {
        for entry in blocks.iter().filter_map(read) {
            insert_known(&mut known, entry);
        }
        return known;
    }
    let chunk = blocks.len().div_ceil(threads);
    let parts: Vec<Vec<KnownBlock>> = std::thread::scope(|scope| {
        let workers: Vec<_> = blocks
            .chunks(chunk)
            .map(|part| scope.spawn(|| part.iter().filter_map(&read).collect::<Vec<_>>()))
            .collect();
        workers
            .into_iter()
            .map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });
    for entry in parts.into_iter().flatten() {
        insert_known(&mut known, entry);
    }
    known
}

enum KnownBlock {
    Interface(BlockKind, u16, Box<sclbench_mc7::Interface>),
    Data(u16, sclbench_mc7::DbMembers),
}

fn insert_known(known: &mut Blocks, entry: KnownBlock) {
    match entry {
        KnownBlock::Interface(kind, number, interface) => {
            known.insert_interface(kind, number, *interface)
        }
        KnownBlock::Data(number, members) => known.insert_data_block(number, members),
    }
}
