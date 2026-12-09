//! The instructions the sign tests of [`super`] build and read.

use sclbench_mc7::{Area, Instr, InstrKind, Mnemonic, Operand, Width};

pub(super) fn op(offset: usize, mnemonic: Mnemonic, operand: Option<Operand>) -> Instr {
    Instr {
        offset,
        bytes: vec![0, 0],
        label: None,
        kind: InstrKind::Op { mnemonic, operand },
    }
}

/// A jump to `target`, a label the tests need no resolution of.
pub(super) fn jump(offset: usize, mnemonic: Mnemonic, target: usize) -> Instr {
    Instr {
        offset,
        bytes: vec![0, 0],
        label: None,
        kind: InstrKind::Op {
            mnemonic,
            operand: Some(Operand::Jump(sclbench_mc7::Jump::Relative {
                words: i32::try_from((target as i64 - offset as i64) / 2).unwrap(),
            })),
        },
    }
}

pub(super) fn local(offset: u16) -> Operand {
    Operand::Cell {
        area: Area::L,
        width: Width::Word,
        offset,
    }
}
/// fz1120s1191 FC20545's record: its ten TEMPs, `tmpdi12` in L 16 and
/// `tmpti17` in L 14, the last `tmpinres` in L 26.
pub(super) const FC20545_SSB: [u8; 58] = [
    0x01, 0x00, 0x00, 0x32, 0x00, 0x00, 0x00, 0x01, 0x01, 0x06, 0x01, 0x03, 0x01, 0x0b, 0x01, 0x01,
    0x01, 0x05, 0x01, 0x07, 0x01, 0x08, 0x01, 0x04, 0x01, 0x02, 0x01, 0x01, 0x02, 0x08, 0x02, 0x04,
    0x02, 0x02, 0x02, 0x03, 0x02, 0x07, 0x05, 0x08, 0x05, 0x06, 0x05, 0x02, 0x05, 0x03, 0x05, 0x0b,
    0x05, 0x01, 0x05, 0x05, 0x05, 0x07, 0x05, 0x05, 0x05, 0x00,
];
