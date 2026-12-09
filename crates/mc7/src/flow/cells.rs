//! Local double words that hold a saved address register: `TAR2 LD n`
//! keeps AR2 there, `LAR2 LD n` takes it back. A cell keeps its fact until
//! something may write over it.

use super::fact::RegisterFact;
use crate::Mnemonic;
use crate::instr::*;
use std::collections::BTreeMap;

/// Known facts by the byte offset of their double word in L.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct SavedCells {
    cells: BTreeMap<u16, RegisterFact>,
}

/// What an instruction may write in the block's own L.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LocalWrite {
    Nothing,
    Bytes {
        start: u16,
        len: u16,
    },
    /// An address taken from a register or a cell, which may lie in L.
    Anywhere,
}

impl SavedCells {
    /// The cells both paths hold with the same fact.
    pub(super) fn join(&self, other: &SavedCells) -> SavedCells {
        SavedCells {
            cells: self
                .cells
                .iter()
                .filter(|(offset, fact)| other.cells.get(offset) == Some(fact))
                .map(|(offset, fact)| (*offset, *fact))
                .collect(),
        }
    }

    pub(super) fn store(&mut self, offset: u16, fact: RegisterFact) {
        self.forget(LocalWrite::Bytes {
            start: offset,
            len: 4,
        });
        if fact != RegisterFact::Unknown {
            self.cells.insert(offset, fact);
        }
    }

    pub(super) fn load(&self, offset: u16) -> RegisterFact {
        self.cells
            .get(&offset)
            .copied()
            .unwrap_or(RegisterFact::Unknown)
    }

    pub(super) fn forget(&mut self, write: LocalWrite) {
        match write {
            LocalWrite::Nothing => {}
            LocalWrite::Anywhere => self.cells.clear(),
            LocalWrite::Bytes { start, len } => {
                let (start, end) = (u32::from(start), u32::from(start) + u32::from(len));
                self.cells.retain(|&cell, _| {
                    let cell = u32::from(cell);
                    cell + 4 <= start || end <= cell
                });
            }
        }
    }

    /// Across a call, only the cell the caller restores AR2 from right
    /// after it keeps its fact.
    pub(super) fn keep_only(&mut self, cell: Option<u16>) {
        self.cells.retain(|&offset, _| Some(offset) == cell);
    }
}

/// The local double word `TAR1`/`TAR2`/`LAR1`/`LAR2` stores to or loads
/// from, if that is the operand.
pub(crate) fn local_dword(operand: Option<&Operand>) -> Option<u16> {
    match *operand? {
        Operand::Local {
            width: Width::Dword,
            offset,
        }
        | Operand::Cell {
            area: Area::L,
            width: Width::Dword,
            offset,
        } => Some(offset),
        _ => None,
    }
}

/// Operations that only read their operand.
const READS: &[Mnemonic] = &[
    mn!("L"),
    mn!("LC"),
    mn!("A"),
    mn!("AN"),
    mn!("O"),
    mn!("ON"),
    mn!("X"),
    mn!("XN"),
    mn!("LAR1"),
    mn!("LAR2"),
    mn!("OPN"),
];

/// What `instruction` may write in L; a call is the caller's concern.
pub(super) fn local_write(instruction: &Instr) -> LocalWrite {
    let InstrKind::Op { mnemonic, operand } = &instruction.kind else {
        return LocalWrite::Anywhere;
    };
    if READS.contains(mnemonic) {
        return LocalWrite::Nothing;
    }
    let bytes = |start: u16, width: Width| LocalWrite::Bytes {
        start,
        len: match width {
            Width::Bit | Width::Byte => 1,
            Width::Word => 2,
            Width::Dword => 4,
        },
    };
    match operand.as_ref() {
        Some(&Operand::Local { width, offset })
        | Some(&Operand::Cell {
            area: Area::L,
            width,
            offset,
        }) => bytes(offset, width),
        Some(&Operand::Bit {
            area: Area::L,
            byte,
            ..
        }) => bytes(byte, Width::Bit),
        // `TAR1 #x`: a double word.
        Some(&Operand::LocalName { offset }) => bytes(offset, Width::Dword),
        Some(Operand::RegisterIndirect {
            area: None | Some(Area::L),
            ..
        })
        | Some(Operand::MemoryIndirect {
            target: IndirectTarget::Area(Area::L, _),
            ..
        }) => LocalWrite::Anywhere,
        _ => LocalWrite::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(mnemonic: Mnemonic, operand: Operand) -> Instr {
        Instr::op(0, vec![0; 4], mnemonic, Some(operand))
    }

    #[test]
    fn writes_into_l_are_found_by_operand_and_operation() {
        let indirect = |area| Operand::RegisterIndirect {
            area,
            width: Width::Word,
            register: AddressRegister::Ar1,
            byte: 0,
            bit: 0,
        };
        let cases = [
            (
                op(mn!("T"), Operand::local(Width::Word, 6)),
                LocalWrite::Bytes { start: 6, len: 2 },
            ),
            (
                op(mn!("L"), Operand::local(Width::Dword, 6)),
                LocalWrite::Nothing,
            ),
            (
                op(
                    mn!("="),
                    Operand::Bit {
                        area: Area::L,
                        byte: 9,
                        bit: 3,
                    },
                ),
                LocalWrite::Bytes { start: 9, len: 1 },
            ),
            (
                op(
                    mn!("S"),
                    Operand::Bit {
                        area: Area::M,
                        byte: 9,
                        bit: 3,
                    },
                ),
                LocalWrite::Nothing,
            ),
            (op(mn!("T"), indirect(None)), LocalWrite::Anywhere),
            (op(mn!("T"), indirect(Some(Area::L))), LocalWrite::Anywhere),
            (op(mn!("T"), indirect(Some(Area::Di))), LocalWrite::Nothing),
            (op(mn!("L"), indirect(None)), LocalWrite::Nothing),
            (
                op(
                    mn!("T"),
                    Operand::MemoryIndirect {
                        target: IndirectTarget::Area(Area::L, Width::Word),
                        via: Box::new(Operand::local(Width::Dword, 0)),
                    },
                ),
                LocalWrite::Anywhere,
            ),
            (
                Instr {
                    kind: InstrKind::Unknown,
                    ..op(mn!("T"), Operand::local(Width::Word, 0))
                },
                LocalWrite::Anywhere,
            ),
        ];
        for (instruction, expected) in cases {
            assert_eq!(local_write(&instruction), expected, "{instruction:?}");
        }
    }

    #[test]
    fn a_write_forgets_the_cells_it_overlaps() {
        let fact = RegisterFact::Known {
            base: super::super::RegisterBase::Entry(AddressRegister::Ar2),
            bits: 0,
        };
        let mut cells = SavedCells::default();
        for offset in [0, 4, 8, 12] {
            cells.store(offset, fact);
        }
        cells.forget(LocalWrite::Bytes { start: 7, len: 2 });
        assert_eq!(
            [0, 4, 8, 12].map(|offset| cells.load(offset) == fact),
            [true, false, false, true]
        );
        cells.store(2, fact);
        assert_eq!(cells.load(0), RegisterFact::Unknown);
        cells.keep_only(Some(12));
        assert_eq!(cells.load(2), RegisterFact::Unknown);
        assert_eq!(cells.load(12), fact);
    }
}
