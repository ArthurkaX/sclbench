//! What the address registers hold before each instruction: a pointer
//! constant or the register's value at block entry, moved by a known number
//! of bits, or unknown.
//!
//! The facts are forward constant propagation over the numeric control
//! flow. Paths that meet keep a fact only when they agree on it, so a loop
//! that moves a register on every pass leaves it unknown. A register saved
//! into a local double word comes back from it (`cells`). Whatever is not
//! modelled forgets: a load from the accumulator or another cell, `+AR` by
//! the accumulator, a call (the callee may change both registers and, through
//! pointers it is handed, the caller's locals), bytes no rule decodes.

use super::{
    cells::{SavedCells, local_dword, local_write},
    cfg::Cfg,
    fact::{RegisterBase, RegisterFact},
};
use crate::instr::*;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Registers {
    pub ar1: RegisterFact,
    pub ar2: RegisterFact,
}

/// The state before an instruction; no path reaches an unreachable one,
/// which is a different thing from reaching it with unknown registers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisterState {
    Unreachable,
    Reachable(Registers),
}

/// The register state before each scanned instruction, by its offset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RegisterFacts {
    before: Vec<(usize, RegisterState)>,
}

impl RegisterFacts {
    /// The state before the instruction that starts at `offset`; `None`
    /// when no scanned instruction starts there.
    pub fn before(&self, offset: usize) -> Option<RegisterState> {
        let index = self
            .before
            .binary_search_by_key(&offset, |(start, _)| *start)
            .ok()?;
        Some(self.before[index].1)
    }

    /// How far AR2 lies past the instance's start before the instruction
    /// at `offset`, when the facts know it.
    pub fn instance_shift(&self, offset: usize) -> Option<u32> {
        match self.before(offset)? {
            RegisterState::Reachable(Registers {
                ar2:
                    RegisterFact::Known {
                        base: RegisterBase::Entry(AddressRegister::Ar2),
                        bits,
                    },
                ..
            }) => Some(bits),
            _ => None,
        }
    }
}

pub(crate) fn register_facts(instructions: &[Instr], code_len: usize) -> RegisterFacts {
    let cfg = Cfg::of(instructions, code_len);
    let mut states: Vec<Option<State>> = vec![None; instructions.len()];
    let Some(first) = states.first_mut() else {
        return RegisterFacts::default();
    };
    *first = Some(State {
        registers: Registers::at_entry(),
        cells: SavedCells::default(),
        accu1: None,
    });
    let mut work = BTreeSet::from([0]);
    while let Some(index) = work.pop_first() {
        let Some(state) = &states[index] else {
            continue;
        };
        let after = state.after(&instructions[index], instructions.get(index + 1));
        for &successor in cfg.successors(index) {
            let joined = match &states[successor] {
                None => after.clone(),
                Some(known) => known.join(&after),
            };
            if states[successor].as_ref() != Some(&joined) {
                states[successor] = Some(joined);
                work.insert(successor);
            }
        }
    }
    RegisterFacts {
        before: instructions
            .iter()
            .zip(states)
            .map(|(instruction, state)| {
                let state = match state {
                    None => RegisterState::Unreachable,
                    Some(state) => RegisterState::Reachable(state.registers),
                };
                (instruction.offset, state)
            })
            .collect(),
    }
}

/// The machine state the propagation carries: the registers and the cells
/// they were saved into.
#[derive(Debug, Clone, PartialEq, Eq)]
struct State {
    registers: Registers,
    cells: SavedCells,
    /// The instance byte whose double word ACCU1 holds, when the
    /// instruction before loaded it (`L DID [AR2,P#36.0]`); only the very
    /// next instruction may use it, so no other accumulator effect matters.
    accu1: Option<u16>,
}

impl State {
    fn join(&self, other: &State) -> State {
        State {
            registers: Registers {
                ar1: self.registers.ar1.join(other.registers.ar1),
                ar2: self.registers.ar2.join(other.registers.ar2),
            },
            cells: self.cells.join(&other.cells),
            accu1: self.accu1.filter(|byte| other.accu1 == Some(*byte)),
        }
    }

    /// The state after `instruction`; `next` is the instruction after it.
    fn after(&self, instruction: &Instr, next: Option<&Instr>) -> State {
        let mut cells = self.cells.clone();
        if is_call(instruction) {
            // A caller that restores AR2 right after the call keeps the cell
            // it restores from, a slot of its own that it passes no callee
            // (STL frames and SCL calls alike: `UC ..`, `LAR2 LD n`).
            cells.keep_only(next.and_then(restored_cell));
            return State {
                registers: Registers::UNKNOWN,
                cells,
                accu1: None,
            };
        }
        let mut registers = self.registers;
        let operand = instruction.operand();
        match (instruction.mnemonic(), local_dword(operand)) {
            (Some(mn!("TAR1")), Some(cell)) => cells.store(cell, registers.ar1),
            (Some(mn!("TAR2")), Some(cell)) => cells.store(cell, registers.ar2),
            (Some(mn!("LAR1")), Some(cell)) => registers.ar1 = cells.load(cell),
            (Some(mn!("LAR2")), Some(cell)) => registers.ar2 = cells.load(cell),
            (Some(mn!("LAR1")), None) if operand.is_none() && self.accu1.is_some() => {
                registers.ar1 = RegisterFact::Known {
                    base: RegisterBase::InstancePointer(self.accu1.unwrap_or_default()),
                    bits: 0,
                };
            }
            _ => {
                cells.forget(local_write(instruction));
                registers = registers.after(instruction);
            }
        }
        State {
            accu1: instance_dword(instruction, self.registers.ar2),
            registers,
            cells,
        }
    }
}

/// The instance byte whose double word `instruction` loads, when it is
/// `L DID [AR2,P#n.0]` and AR2 is at its entry value moved by whole bytes.
fn instance_dword(instruction: &Instr, ar2: RegisterFact) -> Option<u16> {
    let (
        Some(mn!("L")),
        Some(&Operand::RegisterIndirect {
            area: Some(Area::Di),
            width: Width::Dword,
            register: AddressRegister::Ar2,
            byte,
            bit: 0,
        }),
        RegisterFact::Known {
            base: RegisterBase::Entry(AddressRegister::Ar2),
            bits,
        },
    ) = (instruction.mnemonic(), instruction.operand(), ar2)
    else {
        return None;
    };
    if !bits.is_multiple_of(8) {
        return None;
    }
    u16::try_from(bits / 8).ok()?.checked_add(byte)
}

fn is_call(instruction: &Instr) -> bool {
    matches!(
        instruction.kind,
        InstrKind::Call(_) | InstrKind::BlockCall { .. }
    ) || matches!(instruction.mnemonic(), Some(mn!("UC") | mn!("CC")))
}

/// `LAR2 LD n`: the cell AR2 comes back from.
fn restored_cell(instruction: &Instr) -> Option<u16> {
    (instruction.mnemonic() == Some(mn!("LAR2")))
        .then(|| local_dword(instruction.operand()))
        .flatten()
}

impl Registers {
    fn at_entry() -> Registers {
        let entry = |register| RegisterFact::Known {
            base: RegisterBase::Entry(register),
            bits: 0,
        };
        Registers {
            ar1: entry(AddressRegister::Ar1),
            ar2: entry(AddressRegister::Ar2),
        }
    }

    const UNKNOWN: Registers = Registers {
        ar1: RegisterFact::Unknown,
        ar2: RegisterFact::Unknown,
    };

    /// The registers after `instruction` when they held `self` before it;
    /// calls and saved cells are the caller's concern.
    fn after(self, instruction: &Instr) -> Registers {
        let InstrKind::Op { mnemonic, operand } = &instruction.kind else {
            // Bytes no rule decodes.
            return Registers::UNKNOWN;
        };
        let operand = operand.as_ref();
        let ar2_operand = operand == Some(&Operand::AddressRegister(AddressRegister::Ar2));
        match *mnemonic {
            mn!("LAR1") if ar2_operand => Registers {
                ar1: self.ar2,
                ..self
            },
            mn!("TAR1") if ar2_operand => Registers {
                ar2: self.ar1,
                ..self
            },
            mn!("LAR1") => Registers {
                ar1: RegisterFact::load(operand),
                ..self
            },
            mn!("LAR2") => Registers {
                ar2: RegisterFact::load(operand),
                ..self
            },
            mn!("+AR1") => Registers {
                ar1: self.ar1.plus(operand),
                ..self
            },
            mn!("+AR2") => Registers {
                ar2: self.ar2.plus(operand),
                ..self
            },
            mn!("CAR") => Registers {
                ar1: self.ar2,
                ar2: self.ar1,
            },
            _ => self,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mnemonic;

    /// One instruction of a synthetic code: its mnemonic, operand and width.
    /// Jumps name the index they land on; the offsets come from the widths.
    enum Step {
        Op(Mnemonic, Option<Operand>, usize),
        Jump(Mnemonic, usize),
        Call,
        Unknown,
    }

    fn code(steps: &[Step]) -> Vec<Instr> {
        let width = |step: &Step| match step {
            Step::Op(_, _, width) => *width,
            Step::Jump(..) | Step::Call => 4,
            Step::Unknown => 2,
        };
        let offsets = steps
            .iter()
            .scan(0, |offset, step| {
                let start = *offset;
                *offset += width(step);
                Some(start)
            })
            .collect::<Vec<_>>();
        steps
            .iter()
            .zip(&offsets)
            .map(|(step, &offset)| {
                let bytes = vec![0; width(step)];
                let mut instruction = match step {
                    Step::Op(mnemonic, operand, _) => {
                        Instr::op(offset, bytes, *mnemonic, operand.clone())
                    }
                    Step::Jump(mnemonic, target) => {
                        let words = (offsets[*target] as i32 - offset as i32) / 2;
                        let jump = Operand::Jump(Jump::Relative { words });
                        Instr::op(offset, bytes, *mnemonic, Some(jump))
                    }
                    Step::Call => Instr::block_call(
                        offset,
                        bytes,
                        false,
                        Operand::Block {
                            kind: BlockKind::Fc,
                            number: 7,
                        },
                        None,
                    ),
                    Step::Unknown => Instr::op(offset, bytes, mn!("NOP"), None),
                };
                if matches!(step, Step::Unknown) {
                    instruction.kind = InstrKind::Unknown;
                }
                instruction
            })
            .collect()
    }

    fn pointer(area: Option<Area>, byte: u32, bit: u8) -> Option<Operand> {
        Some(Operand::Pointer { area, byte, bit })
    }

    fn plus(register: Mnemonic, byte: u32, bit: u8) -> Step {
        Step::Op(register, pointer(None, byte, bit), 4)
    }

    fn bare(mnemonic: Mnemonic) -> Step {
        Step::Op(mnemonic, None, 2)
    }

    /// `AR1 AR2` before each instruction, `-` where none arrives.
    fn facts(steps: &[Step]) -> Vec<String> {
        let instructions = code(steps);
        let code_len = instructions
            .last()
            .map_or(0, |last| last.offset + last.bytes.len());
        let facts = register_facts(&instructions, code_len);
        instructions
            .iter()
            .map(|instruction| match facts.before(instruction.offset) {
                Some(RegisterState::Reachable(registers)) => {
                    format!("{} {}", registers.ar1, registers.ar2)
                }
                Some(RegisterState::Unreachable) => "-".to_owned(),
                None => "missing".to_owned(),
            })
            .collect()
    }

    #[test]
    fn registers_keep_their_entry_values_until_an_instruction_moves_them() {
        let steps = [
            bare(mn!("NOP")),
            plus(mn!("+AR2"), 2, 0),
            plus(mn!("+AR2"), 0, 1),
            plus(mn!("+AR1"), 10, 0),
            bare(mn!("BE")),
        ];
        assert_eq!(
            facts(&steps),
            [
                "AR1+P#0.0 AR2+P#0.0",
                "AR1+P#0.0 AR2+P#0.0",
                "AR1+P#0.0 AR2+P#2.0",
                "AR1+P#0.0 AR2+P#2.1",
                "AR1+P#10.0 AR2+P#2.1",
            ]
        );
    }

    #[test]
    fn a_pointer_constant_is_loaded_and_moved_with_its_area() {
        let steps = [
            Step::Op(mn!("LAR2"), pointer(Some(Area::Di), 1, 0), 6),
            plus(mn!("+AR2"), 4, 2),
            Step::Op(
                mn!("LAR1"),
                Some(Operand::AddressRegister(AddressRegister::Ar2)),
                2,
            ),
            Step::Op(mn!("LAR2"), pointer(None, 0, 0), 6),
            bare(mn!("CAR")),
            bare(mn!("NOP")),
        ];
        assert_eq!(
            facts(&steps)[1..],
            [
                "AR1+P#0.0 P#DIX 1.0",
                "AR1+P#0.0 P#DIX 5.2",
                "P#DIX 5.2 P#DIX 5.2",
                "P#DIX 5.2 P#0.0",
                "P#0.0 P#DIX 5.2",
            ]
        );
    }

    /// `L DID [AR2,P#n]` right before a bare `LAR1` gives AR1 the pointer
    /// the instance holds at n, counted from the instance's start; anything
    /// between them, or an AR2 not at its entry base, gives nothing.
    #[test]
    fn lar1_right_after_an_instance_double_word_holds_that_pointer() {
        let instance = |byte| {
            Step::Op(
                mn!("L"),
                Some(Operand::RegisterIndirect {
                    area: Some(Area::Di),
                    width: Width::Dword,
                    register: AddressRegister::Ar2,
                    byte,
                    bit: 0,
                }),
                4,
            )
        };
        let rows: [(Vec<Step>, &str); 5] = [
            (
                vec![instance(36), bare(mn!("LAR1"))],
                "[DID 36]+P#0.0 AR2+P#0.0",
            ),
            (
                vec![plus(mn!("+AR2"), 8, 0), instance(36), bare(mn!("LAR1"))],
                "[DID 44]+P#0.0 AR2+P#8.0",
            ),
            (
                vec![instance(36), bare(mn!("LAR1")), plus(mn!("+AR1"), 4, 0)],
                "[DID 36]+P#4.0 AR2+P#0.0",
            ),
            (
                vec![instance(36), bare(mn!("TAK")), bare(mn!("LAR1"))],
                "? AR2+P#0.0",
            ),
            (
                vec![plus(mn!("+AR2"), 0, 1), instance(36), bare(mn!("LAR1"))],
                "? AR2+P#0.1",
            ),
        ];
        for (mut steps, expected) in rows {
            steps.push(bare(mn!("NOP")));
            assert_eq!(facts(&steps).last().map(String::as_str), Some(expected));
        }
    }

    #[test]
    fn tar1_ar2_copies_ar1_into_ar2() {
        let steps = [
            plus(mn!("+AR1"), 3, 0),
            Step::Op(
                mn!("TAR1"),
                Some(Operand::AddressRegister(AddressRegister::Ar2)),
                2,
            ),
            bare(mn!("NOP")),
        ];
        assert_eq!(facts(&steps)[2], "AR1+P#3.0 AR1+P#3.0");
    }

    #[test]
    fn what_is_not_modelled_forgets_the_register_it_writes() {
        let local = Some(Operand::local(Width::Dword, 4));
        let steps = [
            bare(mn!("LAR2")),
            Step::Op(mn!("LAR1"), local.clone(), 4),
            Step::Op(mn!("TAR2"), local, 4),
            bare(mn!("+AR2")),
            plus(mn!("+AR1"), 4096, 0),
            bare(mn!("NOP")),
        ];
        assert_eq!(
            facts(&steps),
            [
                "AR1+P#0.0 AR2+P#0.0",
                "AR1+P#0.0 ?",
                "? ?",
                "? ?",
                "? ?",
                "? ?",
            ]
        );
        // TAR2 stores the register and leaves it as it was; +AR1 beyond
        // P#4095.7 is no immediate addition.
        let steps = [
            Step::Op(mn!("TAR2"), Some(Operand::local(Width::Dword, 4)), 4),
            plus(mn!("+AR1"), 4096, 0),
            bare(mn!("NOP")),
        ];
        assert_eq!(facts(&steps)[1..], ["AR1+P#0.0 AR2+P#0.0", "? AR2+P#0.0"]);
    }

    #[test]
    fn calls_and_unknown_bytes_forget_both_registers() {
        for opaque in [Step::Call, Step::Unknown, bare(mn!("UC"))] {
            let steps = [plus(mn!("+AR2"), 2, 0), opaque, bare(mn!("NOP"))];
            assert_eq!(facts(&steps)[2], "? ?");
        }
    }

    #[test]
    fn paths_that_meet_keep_only_the_facts_they_agree_on() {
        // 0 JC 3; 1 +AR1 P#2.0; 2 JU 5; 3 +AR1 P#2.0; 4 +AR2 P#1.0; 5 NOP
        let steps = [
            Step::Jump(mn!("JC"), 3),
            plus(mn!("+AR1"), 2, 0),
            Step::Jump(mn!("JU"), 5),
            plus(mn!("+AR1"), 2, 0),
            plus(mn!("+AR2"), 1, 0),
            bare(mn!("NOP")),
        ];
        assert_eq!(facts(&steps)[5], "AR1+P#2.0 ?");
    }

    #[test]
    fn a_loop_that_moves_a_register_leaves_it_unknown() {
        // 0 NOP; 1 +AR2 P#2.0; 2 +AR1 P#0.0; 3 LOOP 1; 4 NOP
        let steps = [
            bare(mn!("NOP")),
            plus(mn!("+AR2"), 2, 0),
            plus(mn!("+AR1"), 0, 0),
            Step::Jump(mn!("LOOP"), 1),
            bare(mn!("NOP")),
        ];
        assert_eq!(
            facts(&steps)[1..],
            ["AR1+P#0.0 ?", "AR1+P#0.0 ?", "AR1+P#0.0 ?", "AR1+P#0.0 ?"]
        );
    }

    #[test]
    fn code_after_an_unconditional_end_is_unreachable_unless_a_jump_lands_there() {
        let steps = [
            Step::Jump(mn!("JU"), 3),
            bare(mn!("NOP")),
            bare(mn!("BEU")),
            plus(mn!("+AR2"), 2, 0),
            bare(mn!("BE")),
            bare(mn!("NOP")),
        ];
        assert_eq!(
            facts(&steps),
            [
                "AR1+P#0.0 AR2+P#0.0",
                "-",
                "-",
                "AR1+P#0.0 AR2+P#0.0",
                "AR1+P#0.0 AR2+P#2.0",
                "-",
            ]
        );
    }

    #[test]
    fn a_jump_list_reaches_each_entry_and_its_own_label() {
        // 0 JL (two entries, own label 3); 1 JU 6; 2 JU 8; 3 +AR2 P#1.0;
        // 4 BEU; 5 NOP (unreached); 6 +AR2 P#2.0; 7 BEU; 8 +AR2 P#3.0; 9 NOP
        let entries = Operand::Jump(Jump::Relative { words: 2 + 2 * 2 });
        let steps = [
            Step::Op(mn!("JL"), Some(entries), 4),
            Step::Jump(mn!("JU"), 6),
            Step::Jump(mn!("JU"), 8),
            plus(mn!("+AR2"), 1, 0),
            bare(mn!("BEU")),
            bare(mn!("NOP")),
            plus(mn!("+AR2"), 2, 0),
            bare(mn!("BEU")),
            plus(mn!("+AR2"), 3, 0),
            bare(mn!("NOP")),
        ];
        let facts = facts(&steps);
        // The JL's own label is the instruction right after its entries.
        assert_eq!(facts[3], "AR1+P#0.0 AR2+P#0.0");
        assert_eq!(facts[5], "-");
        assert_eq!(facts[7], "AR1+P#0.0 AR2+P#2.0");
        assert_eq!(facts[9], "AR1+P#0.0 AR2+P#3.0");
    }

    fn local(mnemonic: Mnemonic, width: Width, offset: u16) -> Step {
        Step::Op(mnemonic, Some(Operand::local(width, offset)), 4)
    }

    #[test]
    fn a_register_saved_before_a_call_comes_back_when_restored_right_after_it() {
        // An STL multi-instance frame and an SCL call alike: TAR2 LD n,
        // +AR2 P#start, UC, LAR2 LD n.
        let steps = [
            local(mn!("TAR2"), Width::Dword, 8),
            plus(mn!("+AR2"), 20, 0),
            Step::Call,
            local(mn!("LAR2"), Width::Dword, 8),
            bare(mn!("NOP")),
        ];
        assert_eq!(
            facts(&steps)[2..],
            ["AR1+P#0.0 AR2+P#20.0", "? ?", "? AR2+P#0.0"]
        );
    }

    #[test]
    fn a_call_forgets_the_cells_not_restored_right_after_it() {
        let steps = [
            local(mn!("TAR2"), Width::Dword, 8),
            Step::Call,
            bare(mn!("NOP")),
            local(mn!("LAR2"), Width::Dword, 8),
            bare(mn!("NOP")),
        ];
        assert_eq!(facts(&steps)[4], "? ?");
    }

    #[test]
    fn a_saved_register_is_lost_when_its_cell_may_be_written() {
        let indirect = Operand::RegisterIndirect {
            area: None,
            width: Width::Word,
            register: AddressRegister::Ar1,
            byte: 0,
            bit: 0,
        };
        let writes = [
            local(mn!("T"), Width::Word, 10),
            Step::Op(mn!("T"), Some(indirect.clone()), 4),
            Step::Unknown,
            local(mn!("TAR1"), Width::Dword, 6),
        ];
        for write in writes {
            let steps = [
                local(mn!("TAR2"), Width::Dword, 8),
                write,
                local(mn!("LAR2"), Width::Dword, 8),
                bare(mn!("NOP")),
            ];
            assert_eq!(facts(&steps)[3].split(' ').nth(1), Some("?"));
        }
        // A write next to the cell, a read through a register and a load
        // of the cell leave it.
        let steps = [
            local(mn!("TAR2"), Width::Dword, 8),
            plus(mn!("+AR2"), 1, 0),
            local(mn!("T"), Width::Word, 12),
            Step::Op(mn!("L"), Some(indirect), 4),
            local(mn!("L"), Width::Dword, 8),
            local(mn!("LAR2"), Width::Dword, 8),
            bare(mn!("NOP")),
        ];
        assert_eq!(facts(&steps)[6], "AR1+P#0.0 AR2+P#0.0");
    }

    #[test]
    fn paths_that_meet_keep_only_the_cells_they_agree_on() {
        // 0 TAR2 LD 8; 1 TAR2 LD 12; 2 JC 5; 3 +AR2 P#1.0; 4 TAR2 LD 12;
        // 5 LAR2 LD 8; 6 LAR2 LD 12; 7 NOP
        let steps = [
            local(mn!("TAR2"), Width::Dword, 8),
            local(mn!("TAR2"), Width::Dword, 12),
            Step::Jump(mn!("JC"), 5),
            plus(mn!("+AR2"), 1, 0),
            local(mn!("TAR2"), Width::Dword, 12),
            local(mn!("LAR2"), Width::Dword, 8),
            local(mn!("LAR2"), Width::Dword, 12),
            bare(mn!("NOP")),
        ];
        assert_eq!(facts(&steps)[6..], ["AR1+P#0.0 AR2+P#0.0", "AR1+P#0.0 ?"]);
    }

    #[test]
    fn a_jump_onto_no_instruction_passes_control_nowhere() {
        let steps = [
            Step::Op(
                mn!("JU"),
                Some(Operand::Jump(Jump::Relative { words: 1 })),
                4,
            ),
            bare(mn!("NOP")),
        ];
        assert_eq!(facts(&steps)[1], "-");
    }
}
