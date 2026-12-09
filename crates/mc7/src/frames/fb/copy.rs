//! A composite IN or OUT of an FB call, moved by a compiler BLKMOV (SFC 20)
//! between the caller's actual and the callee's instance inside the frame
//! (oracle runs cat_call_io1, cat_call_io2).
use std::collections::BTreeMap;

use super::{Cell, Frame, Instance, bld, local_cell, op};
use crate::{
    blocks::Blocks,
    frames::actuals::composite_pointer,
    instr::*,
    interface::{CallFormal, Interface, Section},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CopyDirection {
    In,
    Out,
}

/// A composite IN or OUT moved by a compiler BLKMOV; its formal is checked
/// against the callee when it is parsed.
pub(super) struct Copy {
    pub(super) formal: String,
    pub(super) actual: Operand,
}

pub(super) struct CopyContext<'a> {
    pub(super) kind: BlockKind,
    pub(super) number: u16,
    /// Where the callee's instance starts in the caller's (a multi-instance).
    pub(super) start: u16,
    pub(super) caller: &'a Interface,
    pub(super) blocks: &'a Blocks,
}

#[derive(Default)]
struct StagedLocals {
    values: BTreeMap<u16, Operand>,
    widths: BTreeMap<u16, Width>,
}

impl StagedLocals {
    fn before_call(
        instructions: &[Instr],
        mut at: usize,
        frame: &Frame<'_>,
    ) -> Option<(Self, usize, Vec<ParamDescriptor>)> {
        let mut staged = Self::default();
        loop {
            let instruction = instructions.get(at)?;
            if let InstrKind::BlockCall {
                conditional: false,
                block:
                    Operand::Block {
                        kind: BlockKind::Sfc,
                        number: 20,
                    },
                parameters: Some(parameters),
            } = &instruction.kind
            {
                (parameters.len() == 3).then_some(())?;
                return Some((staged, at + 1, parameters.clone()));
            }
            let (value, used) = match instructions.get(at..)? {
                [
                    Instr {
                        kind:
                            InstrKind::Op {
                                mnemonic: mn!("+AR2"),
                                operand:
                                    Some(Operand::Pointer {
                                        area: None,
                                        byte,
                                        bit,
                                    }),
                            },
                        ..
                    },
                    taken,
                    restored,
                    ..,
                ] => (ar2_pointer(*byte, *bit, taken, restored)?, 3),
                [load, ..] => {
                    let (mn!("L"), Some(source)) = op(load)? else {
                        return None;
                    };
                    (frame.actual(source)?, 1)
                }
                [] => return None,
            };
            at += used;
            let (mn!("T"), Some(target)) = op(instructions.get(at)?)? else {
                return None;
            };
            let offset = local_offset(target)?;
            let width = local_width(target)?;
            if staged.values.insert(offset, value).is_some()
                || staged.widths.insert(offset, width).is_some()
            {
                return None;
            }
            at += 1;
        }
    }

    fn exactly_two_byte_anys(&self, starts: [u16; 2]) -> Option<()> {
        let mut expected = Vec::new();
        for start in starts {
            for (offset, width) in [
                (0, Width::Word),
                (2, Width::Word),
                (4, Width::Word),
                (6, Width::Dword),
            ] {
                let cell = start.checked_add(offset)?;
                expected.push(cell);
                (self.widths.get(&cell) == Some(&width)).then_some(())?;
            }
            if !matches!(
                self.values.get(&start),
                Some(Operand::Const(Constant::AnyHead(2)))
            ) {
                return None;
            }
            let Some(Operand::Const(Constant::Int(count))) =
                self.values.get(&start.checked_add(2)?)
            else {
                return None;
            };
            (*count > 0).then_some(())?;
        }
        expected.sort_unstable();
        (self.values.keys().copied().collect::<Vec<_>>() == expected).then_some(())
    }
}

/// The address of a multi-instance cell staged for a BLKMOV: `+AR2 P#n`,
/// `TAR2` into the accumulator, `LAR2` back to the saved AR2 (oracle
/// cat_call_io1 FB 1042). AR2 is the caller's own, so `n` is counted from
/// the caller's instance like the `[AR2,P#n]` writes around it.
fn ar2_pointer(byte: u32, bit: u8, taken: &Instr, restored: &Instr) -> Option<Operand> {
    matches!(op(taken)?, (mn!("TAR2"), None)).then_some(())?;
    let (mn!("LAR2"), Some(saved)) = op(restored)? else {
        return None;
    };
    local_cell(saved).then_some(())?;
    Some(Operand::Pointer {
        area: Some(Area::Di),
        byte,
        bit,
    })
}

impl Copy {
    /// One compiler BLKMOV in the frame (oracle cat_call_io2 FC 1132–1136).
    /// The V list identifies its staged ANYs; all other layouts fail closed.
    pub(super) fn parse(
        instructions: &[Instr],
        frame: &Frame<'_>,
        direction: CopyDirection,
        context: CopyContext<'_>,
    ) -> Option<(Self, usize)> {
        let CopyContext {
            kind,
            number,
            start,
            caller,
            blocks,
        } = context;
        if bld(instructions.first()?) != Some(11) {
            return None;
        }
        let (at, saved_status) = status_save(instructions, direction)?;
        let (staged, mut at, parameters) = StagedLocals::before_call(instructions, at, frame)?;
        let [
            ParamDescriptor::Pointer {
                area: ParamArea::V,
                bit_address: src,
            },
            ParamDescriptor::Pointer {
                area: ParamArea::V,
                bit_address: ret,
            },
            ParamDescriptor::Pointer {
                area: ParamArea::V,
                bit_address: dst,
            },
        ] = parameters.as_slice()
        else {
            return None;
        };
        let ret_start = v_byte(*ret)?;
        let (instance_any, actual_any) = match direction {
            CopyDirection::In => (*dst, *src),
            CopyDirection::Out => (*src, *dst),
        };
        let instance_start = v_byte(instance_any)?;
        let actual_start = v_byte(actual_any)?;
        let starts = [instance_start, actual_start];
        let ret_end = ret_start.checked_add(2)?;
        if instance_start == actual_start
            || starts
                .iter()
                .any(|start| ret_start < start.saturating_add(10) && *start < ret_end)
            || *ret == *src
            || *ret == *dst
        {
            return None;
        }
        staged.exactly_two_byte_anys(starts)?;
        let db_word = staged.values.get(&instance_start.checked_add(4)?)?;
        let pointer = staged.values.get(&instance_start.checked_add(6)?)?;
        let byte = instance_byte(frame.instance, start, db_word, pointer)?;
        let cell = Cell::at(byte, 0, Width::Byte)?;
        let callee = blocks.interface(kind, number)?;
        let formal_name = callee.fb_formals.get(&cell.bits)?;
        let formals = callee.call_formals();
        let formal = formals.iter().find(|formal| formal.name == *formal_name)?;
        let expected_section = match direction {
            CopyDirection::In => Section::In,
            CopyDirection::Out => Section::Out,
        };
        if formal.section != expected_section || !formal.ty.is_composite() {
            return None;
        }
        let actual = copy_actual(formal, &staged, actual_start, caller, blocks)?;
        if let Some(saved_status) = saved_status {
            at = status_restore(instructions, at, saved_status)?;
        }
        Some((
            Copy {
                formal: formal.name.clone(),
                actual,
            },
            at,
        ))
    }
}

/// The byte of the instance, counted from its start, that a copy's
/// instance-side ANY addresses: in its own DB the DB number and `P#DBX n`
/// (oracle cat_call_io2 FC 1132–1136); in the caller's instance `DINO` and
/// the `+AR2`-staged `P#DIX n` (oracle cat_call_io1 FB 1042).
fn instance_byte(
    instance: Instance,
    start: u16,
    db_word: &Operand,
    pointer: &Operand,
) -> Option<u16> {
    match (instance, db_word, pointer) {
        (
            Instance::Db(db),
            Operand::Const(Constant::Int(number)),
            Operand::Pointer {
                area: Some(Area::Db),
                byte,
                bit: 0,
            },
        ) if i16::try_from(db).ok()? == *number => u16::try_from(*byte).ok(),
        (
            Instance::Multi,
            Operand::Register(Register::Dino),
            Operand::Pointer {
                area: Some(Area::Di),
                byte,
                bit: 0,
            },
        ) => u16::try_from(*byte).ok()?.checked_sub(start),
        _ => None,
    }
}

fn status_save(instructions: &[Instr], direction: CopyDirection) -> Option<(usize, Option<u16>)> {
    if direction != CopyDirection::Out
        || !matches!(
            op(instructions.get(1)?)?,
            (mn!("L"), Some(Operand::Register(Register::Stw)))
        )
    {
        return Some((1, None));
    }
    let (mn!("T"), Some(target)) = op(instructions.get(2)?)? else {
        return None;
    };
    Some((3, Some(local_offset(target)?)))
}

fn status_restore(instructions: &[Instr], at: usize, saved: u16) -> Option<usize> {
    let (mn!("L"), Some(source)) = op(instructions.get(at)?)? else {
        return None;
    };
    (local_offset(source) == Some(saved)).then_some(())?;
    matches!(
        op(instructions.get(at + 1)?)?,
        (mn!("T"), Some(Operand::Register(Register::Stw)))
    )
    .then_some(at + 2)
}

fn copy_actual(
    formal: &CallFormal,
    staged: &StagedLocals,
    start: u16,
    caller: &Interface,
    blocks: &Blocks,
) -> Option<Operand> {
    composite_pointer(
        formal,
        |offset| {
            staged
                .values
                .get(&start.checked_add(4)?.checked_add(offset)?)
        },
        caller,
        blocks,
    )
}

fn local_offset(operand: &Operand) -> Option<u16> {
    match operand {
        Operand::Local { offset, .. }
        | Operand::Cell {
            area: Area::L,
            offset,
            ..
        } => Some(*offset),
        _ => None,
    }
}

fn local_width(operand: &Operand) -> Option<Width> {
    match operand {
        Operand::Local { width, .. }
        | Operand::Cell {
            area: Area::L,
            width,
            ..
        } => Some(*width),
        _ => None,
    }
}

fn v_byte(bit_address: u32) -> Option<u16> {
    bit_address
        .is_multiple_of(8)
        .then(|| u16::try_from(bit_address / 8).ok())
        .flatten()
}
