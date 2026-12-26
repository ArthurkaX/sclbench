//! Which blocks a block depends on for its stamps: the blocks its code
//! calls, the FB of an instance DB, the FBs held as multi-instances and the
//! UDTs its declarations use, read with the decoders the other commands use
//! (typed instructions, the interface record, the declaration text).

use super::Kind;
use encoding_rs::WINDOWS_1252;
use sclbench_mc7::{
    BlockKind, DbOrigin, DeclaredType, EditorRecord, InstrKind, Interface, NetworkTable, Operand,
    db_origin, decode_machine, parse_interface_text,
};
use sclbench_s7p::{Block, BlockType, Subblock, SubblockKind};
use std::collections::BTreeSet;

/// The block a reference names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Used {
    /// An SFC or SFB: implemented by the CPU, not checked.
    System,
    Block(BlockType, u32),
}

/// One block depending on another.
pub(crate) struct Reference<'a> {
    pub user: &'a Block,
    pub used: Used,
    pub kind: Kind,
}

fn code_subblock(b: &Block) -> Option<&Subblock> {
    let Some(expected_kind) = SubblockKind::code_of(b.kind) else {
        return b.subblocks.first();
    };
    b.subblocks
        .iter()
        .find(|s| s.kind == expected_kind)
        .or_else(|| b.subblocks.first())
}

fn info_subblock(b: &Block) -> Option<&Subblock> {
    let kind = SubblockKind::info_of(b.kind)?;
    b.subblocks.iter().find(|subblock| subblock.kind == kind)
}

fn declaration_text_subblock(b: &Block) -> Option<&Subblock> {
    let kind = SubblockKind::text_of(b.kind)?;
    b.subblocks.iter().find(|subblock| subblock.kind == kind)
}

fn declaration_text(b: &Block) -> Option<String> {
    declaration_text_subblock(b).map(|text| {
        let (decoded, _, _) = WINDOWS_1252.decode(&text.code);
        decoded.replace('\0', "")
    })
}

fn network_table(b: &Block, code: &Subblock) -> Option<NetworkTable> {
    let mut table = NetworkTable::parse(&code.extra)?;
    if let Some(info) = info_subblock(b) {
        if info.timestamp1 == code.timestamp1 {
            table = table.with_labels(NetworkTable::label_names(&info.extra));
        }
        table = table.with_statement_records(&info.code, &info.extra);
    }
    let editor = declaration_text_subblock(b).and_then(|s| EditorRecord::parse(&s.extra));
    Some(table.with_written_calls(editor))
}

/// The subblock whose stamps are the block's: the code subblock of an OB,
/// FC, FB or DB (a DB's data), a UDT's text subblock.
pub(crate) fn stamped_subblock(b: &Block) -> Option<&Subblock> {
    match b.kind {
        BlockType::Udt => declaration_text_subblock(b),
        _ => code_subblock(b),
    }
}

/// Every reference of `b`, each once.
pub(crate) fn references(b: &Block) -> Vec<Reference<'_>> {
    let mut used: BTreeSet<(Kind, Used)> = BTreeSet::new();
    let code = code_subblock(b);
    match b.kind {
        BlockType::Ob | BlockType::Fc | BlockType::Fb => {
            if let Some(code) = code {
                used.extend(calls(b, code).into_iter().map(|u| (Kind::Call, u)));
            }
        }
        BlockType::Db => {
            let origin = code.and_then(|code| db_origin(&code.interface));
            match origin {
                Some(DbOrigin::Fb(fb)) => {
                    used.insert((Kind::Instance, Used::Block(BlockType::Fb, fb.into())));
                }
                Some(DbOrigin::Sfb(_)) => {
                    used.insert((Kind::Instance, Used::System));
                }
                Some(DbOrigin::Udt(udt)) => {
                    used.insert((Kind::Udt, Used::Block(BlockType::Udt, udt.into())));
                }
                Some(DbOrigin::Global) | None => {}
            }
        }
        _ => {}
    }
    if b.kind == BlockType::Fb
        && let Some(code) = code
    {
        let interface = Interface::from_ssbpart(&code.interface);
        used.extend(multi_instances(&interface).map(|u| (Kind::MultiInstance, u)));
    }
    if matches!(
        b.kind,
        BlockType::Ob | BlockType::Fc | BlockType::Fb | BlockType::Db | BlockType::Udt
    ) {
        used.extend(udts(b).map(|u| (Kind::Udt, u)));
    }
    used.into_iter()
        .map(|(kind, used)| Reference {
            user: b,
            used,
            kind,
        })
        .collect()
}

/// The FCs and FBs the code calls (`UC`/`CC`, under every CALL), and the
/// system blocks.
fn calls(b: &Block, code: &Subblock) -> BTreeSet<Used> {
    let interface = Interface::from_ssbpart(&code.interface);
    let table = network_table(b, code);
    let decoded = decode_machine(&code.code, &interface, table.as_ref());
    (decoded.instructions.iter())
        .filter_map(|i| match &i.kind {
            InstrKind::BlockCall {
                block: Operand::Block { kind, number },
                ..
            } => called(*kind, *number),
            _ => None,
        })
        .collect()
}

fn called(kind: BlockKind, number: u16) -> Option<Used> {
    Some(match kind {
        BlockKind::Fc => Used::Block(BlockType::Fc, number.into()),
        BlockKind::Fb => Used::Block(BlockType::Fb, number.into()),
        BlockKind::Sfc | BlockKind::Sfb => Used::System,
        BlockKind::Db | BlockKind::Di => return None,
    })
}

/// The FBs (and SFBs) an FB's interface record holds as multi-instances.
fn multi_instances(interface: &Interface) -> impl Iterator<Item = Used> + '_ {
    (0..interface.declarations().len())
        .filter_map(|index| interface.multi_instance_of(index))
        .filter_map(|multi| called(multi.block.kind, multi.block.number))
}

/// The UDTs the declaration text names (`x : UDT 5`, an array of them).
fn udts(b: &Block) -> impl Iterator<Item = Used> {
    let text = declaration_text(b).unwrap_or_default();
    let parsed = parse_interface_text(&text);
    let numbers: BTreeSet<u16> = (parsed.nodes.iter())
        .filter_map(|node| DeclaredType::parse(&node.ty).udt())
        .collect();
    numbers
        .into_iter()
        .map(|udt| Used::Block(BlockType::Udt, udt.into()))
}
