//! The scan: each instruction of the code as the typed steps it becomes,
//! the recognisers of instruction sequences first (a text copy, a formal
//! binding, a staged pointer, an ANY's moves), then `lower` for one
//! instruction.

use super::{
    AnyMove, DbRegisters, Kept, Located, PROLOGUE, Registers, Spill, Staged, StagedAddress,
    StagedDbNumber, Step, Width, binding, call, entered, formal_element, formal_pointer_call_uses,
    landings, lower, prologue, qualified, staged_pointer, text,
};
use crate::{
    error::Unsupported,
    frame::Frame,
    machine::{Callees, Cell, PointerBase},
};
use sclbench_mc7::{Instr, Operand};

/// The code being scanned, what the scan shows of it before each
/// instruction, and the frame the steps name their storage in.
pub(super) struct Scan<'a> {
    pub(super) code: &'a [Instr],
    pub(super) frame: &'a Frame<'a>,
    pub(super) callees: Callees<'a>,
    /// The DB and DI registers before each instruction.
    pub(super) open: Vec<DbRegisters>,
}

impl Scan<'_> {
    /// The steps of the code in order.
    pub(super) fn lowered(&self) -> Result<Vec<Located>, Unsupported> {
        let mut lowered = Vec::with_capacity(self.code.len());
        let mut at = 0;
        if let Some(steps) = prologue(self.code, self.frame) {
            lowered.extend(steps);
            at = PROLOGUE;
        }
        let landings = landings(self.code);
        let mut registers = Registers::default();
        while let Some(instruction) = self.code.get(at) {
            if landings.contains(&instruction.offset) {
                registers = Registers::default();
            }
            let qualify = |next: usize, operand: &Operand| {
                qualified(operand, self.open[at + next], self.frame.block).ok()
            };
            if let Some(found) = text::copy(
                &self.code[at..],
                qualify,
                |next| self.open[at + next],
                self.frame,
            ) && !entered(self.code, at, found.len)
            {
                lowered.push(Located {
                    offset: instruction.offset,
                    step: Step::TextMove(found.moved),
                });
                registers = Registers::default();
                at += found.len;
                continue;
            }
            if let Some(bound) = binding(&self.code[at..], self.frame) {
                // The spill goes first; each step keeps an offset of its own.
                let mut offset = instruction.offset;
                if let Some(spill) = bound.spill {
                    let step = match spill {
                        Spill::Accu1(offset) => Step::Transfer(Cell::Scratch {
                            offset,
                            width: Width::Dword,
                        }),
                        Spill::Held(offset) => Step::Transfer(Cell::Scratch {
                            offset,
                            width: Width::Word,
                        }),
                        Spill::Ar1(offset) => Step::StoreAr1(offset),
                    };
                    lowered.push(Located { offset, step });
                    offset = self.code[at + 1].offset;
                }
                lowered.push(Located {
                    offset,
                    step: Step::BindFormal {
                        scratch: bound.scratch,
                        keeps: bound.keeps,
                    },
                });
                if !bound.loads_ar1 {
                    lowered.push(Located {
                        offset: self.code[at + bound.len - 1].offset,
                        step: Step::Base(PointerBase::Formal(bound.formal)),
                    });
                }
                registers.bound(&bound);
                at += bound.len;
                continue;
            }
            if registers.rebind(instruction) {
                lowered.push(Located {
                    offset: instruction.offset,
                    step: Step::RebindFormal,
                });
                at += 1;
                continue;
            }
            // Constants staged elsewhere than at a STRUCT stay steps of their
            // own.
            if let Some(staged) = formal_element(&self.code[at..], self.frame)
                && !entered(self.code, at, staged.len)
                && formal_pointer_call_uses(
                    &self.code[at + staged.len..],
                    self.frame,
                    self.callees,
                    staged.scratch,
                )
            {
                lowered.push(Located {
                    offset: instruction.offset,
                    step: Step::StagePointer {
                        scratch: staged.scratch,
                        actual: staged.actual(self.frame),
                        pointer: staged.place(self.frame),
                        db_number: StagedDbNumber::Constant(0),
                        address: StagedAddress::Constant(0),
                    },
                });
                at += staged.len;
                continue;
            }
            if let Some(staged) = Staged::of(&self.code[at..])
                && let Some(step) = staged_pointer(&staged, self.frame)
            {
                lowered.push(Located {
                    offset: instruction.offset,
                    step,
                });
                registers.staged();
                at += staged.len;
                continue;
            }
            // No jump lands inside the moves of an ANY.
            let straight = self.code[at + 1..]
                .iter()
                .position(|next| landings.contains(&next.offset))
                .map_or(self.code.len(), |next| at + 1 + next);
            if let Some(moved) = AnyMove::of(&self.code[at..straight], qualify, self.frame) {
                lowered.push(Located {
                    offset: instruction.offset,
                    step: Step::AnyMove {
                        from: moved.from,
                        to: moved.to,
                    },
                });
                registers = Registers::default();
                at += moved.len;
                continue;
            }
            if let Some(kept) = Kept::of(&self.code[at..], qualify, self.frame) {
                lowered.push(Located {
                    offset: instruction.offset,
                    step: Step::PassReference {
                        pointer: kept.pointer,
                        actual: kept.actual,
                    },
                });
                registers.staged();
                at += kept.len;
                continue;
            }
            if let Some(bits) = call::far_ar2_move(&self.code[at..])
                && !entered(self.code, at, 3)
            {
                lowered.push(Located {
                    offset: instruction.offset,
                    step: Step::MoveAr2(bits),
                });
                registers.staged();
                at += 3;
                continue;
            }
            let qualified = instruction
                .operand()
                .and_then(|operand| qualify(0, operand));
            if let Some(step) = call::built_part(instruction, qualified, self.frame, self.callees) {
                registers.after(instruction, &step);
                lowered.push(Located {
                    offset: instruction.offset,
                    step,
                });
                at += 1;
                continue;
            }
            let step = lower(
                instruction,
                self.open[at],
                registers.pointee(),
                self.frame,
                self.callees,
            )?;
            registers.after(instruction, &step.step);
            lowered.push(step);
            at += 1;
        }
        Ok(lowered)
    }
}
