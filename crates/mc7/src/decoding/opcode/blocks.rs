//! Blocks (families.md 7): OPN, UC/CC, block end and MCR.

use super::{Decoded, pointer_cell};
use crate::instr::*;

/// `20 nn` OPN DB n.
pub(super) fn open_short(number: u8) -> Decoded {
    let number = u16::from(number);
    let operand = Operand::Block {
        kind: BlockKind::Db,
        number,
    };
    Decoded::typed(2, mn!("OPN"), operand)
}

/// `3D` UC FC, `1D` CC FC, `75` UC FB, `55` CC FB with a number ≤ 255.
pub(super) fn call_short(opcode: u8, number: u8) -> Decoded {
    let (mnemonic, kind) = match opcode {
        0x3d => (mn!("UC"), BlockKind::Fc),
        0x1d => (mn!("CC"), BlockKind::Fc),
        0x75 => (mn!("UC"), BlockKind::Fb),
        _ => (mn!("CC"), BlockKind::Fb),
    };
    let number = u16::from(number);
    Decoded::typed(2, mnemonic, Operand::Block { kind, number })
}

/// `FB 0ppp xxxx  N16/A16`: ppp 7 a direct number, 3/4/5/6 the number in
/// MW/DBW/DIW/LW. xxxx: `1 00d` OPN DB/DI, `0 0bc` UC/CC (c) FC/FB (b),
/// `0 1b0` UC SFC/SFB (direct only; STEP 7 rejects CC SFC, oracle cat_tcb2).
pub(super) fn page_fb(operation: u8, number: u16) -> Option<Decoded> {
    let ppp = (operation >> 4) & 0x07;
    let (mnemonic, kind) = match operation & 0x0f {
        0x8 => (mn!("OPN"), BlockKind::Db),
        0x9 => (mn!("OPN"), BlockKind::Di),
        0x0 => (mn!("UC"), BlockKind::Fc),
        0x1 => (mn!("CC"), BlockKind::Fc),
        0x2 => (mn!("UC"), BlockKind::Fb),
        0x3 => (mn!("CC"), BlockKind::Fb),
        0x4 if ppp == 7 => (mn!("UC"), BlockKind::Sfc),
        0x6 if ppp == 7 => (mn!("UC"), BlockKind::Sfb),
        _ => return None,
    };
    let operand = if ppp == 7 {
        Operand::Block { kind, number }
    } else {
        Operand::MemoryIndirect {
            target: IndirectTarget::Block(kind),
            via: Box::new(pointer_cell(ppp, Width::Word, number)?),
        }
    };
    Some(Decoded::typed(4, mnemonic, operand))
}

/// `65 00` BE, `65 01` BEU (`05 00` BEC is the area-0 slot of family 1).
pub(super) fn end(operation: u8) -> Option<Decoded> {
    Some(match operation {
        0x00 => Decoded::bare(2, mn!("BE")),
        0x01 => Decoded::bare(2, mn!("BEU")),
        _ => return None,
    })
}

/// `68 3A` MCRA, `68 3B` MCRD, `68 3C` MCR(, `68 3D` )MCR.
pub(super) fn mcr(operation: u8) -> Option<Decoded> {
    let mnemonic = match operation {
        0x3a => mn!("MCRA"),
        0x3b => mn!("MCRD"),
        0x3c => mn!("MCR("),
        0x3d => mn!(")MCR"),
        _ => return None,
    };
    Some(Decoded::bare(2, mnemonic))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{render, render_with};
    use crate::interface::Interface;

    #[test]
    fn decodes_block_instructions_by_their_fields() {
        // Oracles cat_tcb1 and cat_tcb2 (synthetic sources). The local-word
        // forms (ppp 6) are locals, named by the names pass (`pointer_cell`).
        let cases: &[(&[u8], &str)] = &[
            (&[0x20, 0xff], "OPN DB 255"),
            (&[0xfb, 0x78, 0x01, 0x00], "OPN DB 256"),
            (&[0xfb, 0x79, 0x00, 0x01], "OPN DI 1"),
            (&[0xfb, 0x38, 0x00, 0x02], "OPN DB [MW 2]"),
            (&[0xfb, 0x58, 0x00, 0x06], "OPN DB [DIW 6]"),
            (&[0x3d, 0xff], "UC FC 255"),
            (&[0x1d, 0x01], "CC FC 1"),
            (&[0x75, 0xff], "UC FB 255"),
            (&[0x55, 0x01], "CC FB 1"),
            (&[0xfb, 0x70, 0x01, 0x00], "UC FC 256"),
            (&[0xfb, 0x71, 0x01, 0x00], "CC FC 256"),
            (&[0xfb, 0x72, 0x01, 0x00], "UC FB 256"),
            (&[0xfb, 0x73, 0x01, 0x00], "CC FB 256"),
            (&[0xfb, 0x74, 0x00, 0x2e], "UC SFC 46"),
            (&[0xfb, 0x30, 0x01, 0x2c], "UC FC [MW 300]"),
            (&[0xfb, 0x31, 0x00, 0x02], "CC FC [MW 2]"),
            (&[0xfb, 0x32, 0x00, 0x02], "UC FB [MW 2]"),
            (&[0xfb, 0x40, 0x00, 0x04], "UC FC [DBW 4]"),
            (&[0xfb, 0x42, 0x00, 0x04], "UC FB [DBW 4]"),
            (&[0xfb, 0x53, 0x00, 0x06], "CC FB [DIW 6]"),
            (&[0xfb, 0x75, 0x00, 0x2e], "Unknown"),
            (&[0xfb, 0x34, 0x00, 0x02], "Unknown"),
            (&[0x65, 0x00], "BE"),
            (&[0x65, 0x01], "BEU"),
            (&[0x68, 0x3a], "MCRA"),
            (&[0x68, 0x3d], ")MCR"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn block_operands_seen_in_decoded_blocks() {
        let cases: &[(&[u8], &str)] = &[
            (&[0x20, 9], "OPN DB 9"),
            (&[0x3d, 0x01], "UC FC 1"),
            (&[0x1d, 0x01], "CC FC 1"),
            (&[0x75, 0x01], "UC FB 1"),
            (&[0x55, 0x01], "CC FB 1"),
            (&[0xfb, 0x76, 0, 0], "UC SFB 0"),
            (&[0xfb, 0x38, 0, 2], "OPN DB [MW 2]"),
            (&[0xfb, 0x48, 0, 8], "OPN DB [DBW 8]"),
            (&[0xfb, 0x58, 0, 10], "OPN DB [DIW 10]"),
            (&[0x68, 0x3d], ")MCR"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render(bytes), *expected, "{bytes:02X?}");
        }
    }

    #[test]
    fn a_block_numbered_in_a_local_word_is_named_like_a_local_load() {
        // An undeclared local prints its address, as the STL editor shows it;
        // a declared one is named (cat_tcb1).
        let cases: &[(&[u8], &str)] = &[
            (&[0xfb, 0x69, 0x00, 0x02], "OPN DI [LW 2]"),
            (&[0xfb, 0x62, 0x00, 0x00], "UC FB [LW 0]"),
            (&[0xfb, 0x68, 0x00, 0x08], "OPN DB [LW 8]"),
            (&[0xfb, 0x61, 0x00, 0x08], "CC FC [LW 8]"),
            (&[0xfb, 0x63, 0x00, 0x08], "CC FB [LW 8]"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(render_with(bytes, &Interface::default()), *expected);
        }
        assert_eq!(
            render_with(&[0xfb, 0x64, 0x00, 0x08], &Interface::default()),
            "Unknown"
        );
    }
}
