//! A composite IN or OUT of an FB call, moved by a compiler BLKMOV (SFC 20)
//! between the caller's actual and the callee's instance inside the frame
//! (oracle runs cat_call_io1, cat_call_io2).
use std::collections::BTreeMap;

use super::{Cell, Frame, Instance, bld, op};
use crate::{
    blocks::Blocks,
    frames::{Ar2Kind, Ar2Run, actuals::composite_pointer, ar2_run},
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
    /// The formal's start in the callee's instance, in bits.
    pub(super) bits: u16,
}

#[derive(Clone, Copy)]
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
    fn get(&self, offset: u16) -> Option<&Operand> {
        self.values.get(&offset)
    }

    fn ranges(&self) -> Option<Vec<(u16, u16)>> {
        self.widths
            .iter()
            .map(|(&offset, &width)| {
                let size = match width {
                    Width::Bit | Width::Byte => 1,
                    Width::Word => 2,
                    Width::Dword => 4,
                };
                Some((offset, offset.checked_add(size)?))
            })
            .collect()
    }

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
            let rest = instructions.get(at..)?;
            let (value, used) = match ar2_run(rest, Ar2Kind::FarStart) {
                Ar2Run::Steps { count, bits } => {
                    let taken = rest.get(count)?;
                    let restored = rest.get(count + 1)?;
                    (
                        ar2_pointer(bits / 8, (bits % 8) as u8, taken, restored, frame)?,
                        count + 2,
                    )
                }
                Ar2Run::Refused => return None,
                Ar2Run::None => {
                    let [load, ..] = rest else {
                        return None;
                    };
                    let (mn!("L"), Some(source)) = op(load)? else {
                        return None;
                    };
                    (frame.actual(source)?, 1)
                }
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

    fn exactly_two_byte_anys(&self, starts: [u16; 2]) -> Option<[u16; 2]> {
        let mut expected = Vec::new();
        let mut counts = [0u16; 2];
        for (index, start) in starts.into_iter().enumerate() {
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
            let count = u16::try_from(*count).ok().filter(|count| *count > 0)?;
            counts[index] = count;
        }
        expected.sort_unstable();
        (self.values.keys().copied().collect::<Vec<_>>() == expected).then_some(counts)
    }
}

/// The address of a multi-instance cell staged for a BLKMOV: `+AR2 P#n`,
/// `TAR2` into the accumulator, `LAR2` back to the saved AR2 (oracle
/// cat_call_io1 FB 1042). AR2 is the caller's own, so `n` is counted from
/// the caller's instance like the `[AR2,P#n]` writes around it.
fn ar2_pointer(
    byte: u32,
    bit: u8,
    taken: &Instr,
    restored: &Instr,
    frame: &Frame<'_>,
) -> Option<Operand> {
    matches!(op(taken)?, (mn!("TAR2"), None)).then_some(())?;
    let (mn!("LAR2"), Some(saved)) = op(restored)? else {
        return None;
    };
    frame.loads_saved_ar2(saved).then_some(())?;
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
        frame: &mut Frame<'_>,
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
        let mut scratch = staged.ranges()?;
        if let Some(saved) = saved_status {
            scratch.push((saved, saved.checked_add(2)?));
        }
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
        scratch.push((ret_start, ret_end));
        frame.copy_scratch_disjoint(&scratch)?;
        let any_counts = staged.exactly_two_byte_anys(starts)?;
        let db_word = staged.get(instance_start.checked_add(4)?)?;
        let pointer = staged.get(instance_start.checked_add(6)?)?;
        let byte = instance_byte(&frame.instance, start, db_word, pointer)?;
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
        let formal_range = callee
            .fb_formal_ranges
            .iter()
            .find(|range| range.name == *formal_name)?;
        let formal_size = formal_range.end.checked_sub(formal_range.start)?;
        if any_counts[0] != any_counts[1] || any_counts[0] != formal_size {
            return None;
        }
        let tree = callee.formal_type_tree(formal);
        let actual = copy_actual(
            formal,
            tree.as_ref(),
            callee.system_table,
            &staged,
            actual_start,
            caller,
            blocks,
        )?;
        if let Some(saved_status) = saved_status {
            at = status_restore(instructions, at, saved_status)?;
        }
        Some((
            Copy {
                formal: formal.name.clone(),
                actual,
                bits: cell.bits,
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
    instance: &Instance,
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
        ) if i16::try_from(*db).ok()? == *number => u16::try_from(*byte).ok(),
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
    if direction != CopyDirection::Out {
        return Some((1, None));
    }
    matches!(
        op(instructions.get(1)?)?,
        (mn!("L"), Some(Operand::Register(Register::Stw)))
    )
    .then_some(())?;
    let (mn!("T"), Some(target)) = op(instructions.get(2)?)? else {
        return None;
    };
    (local_width(target)? == Width::Word).then_some(())?;
    Some((3, Some(local_offset(target)?)))
}

fn status_restore(instructions: &[Instr], at: usize, saved: u16) -> Option<usize> {
    let (mn!("L"), Some(source)) = op(instructions.get(at)?)? else {
        return None;
    };
    (local_offset(source) == Some(saved) && local_width(source)? == Width::Word).then_some(())?;
    matches!(
        op(instructions.get(at + 1)?)?,
        (mn!("T"), Some(Operand::Register(Register::Stw)))
    )
    .then_some(at + 2)
}

fn copy_actual(
    formal: &CallFormal,
    tree: Option<&crate::interface::TypeTree>,
    system_table: bool,
    staged: &StagedLocals,
    start: u16,
    caller: &Interface,
    blocks: &Blocks,
) -> Option<Operand> {
    composite_pointer(
        formal,
        tree,
        system_table,
        |offset| staged.get(start.checked_add(4)?.checked_add(offset)?),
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

#[cfg(test)]
mod tests {
    use super::super::{Di, Frame, Instance};
    use super::*;
    use crate::{blocks::Blocks, interface::Interface};

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            .collect()
    }

    fn before_call(offsets: &str, restored: &str) -> Option<StagedLocals> {
        let caller = Interface::default();
        let frame = Frame {
            instance: Instance::Multi,
            reopen: Operand::Block {
                kind: BlockKind::Di,
                number: 1,
            },
            di: Di::Instance,
            caller: &caller,
            saved_ar2: 28,
            saved_rlo: None,
            pointer_temps: Vec::new(),
            transfer_scratch: Vec::new(),
        };
        let instructions = crate::test_support::decode_every_prefix(
            &hex(&format!(
                "FB 4C 7E 66 00 10 {offsets} FE 0D {restored} \
                 7E 67 00 12 FB 74 00 14 70 0B 00 08 87 00 00 38 87 00 00 28 87 00 00 88"
            )),
            &caller,
            &Blocks::default(),
        );
        let (staged, _, parameters) = StagedLocals::before_call(&instructions, 0, &frame)?;
        assert_eq!(parameters.len(), 3);
        Some(staged)
    }

    /// Several `+AR2 P#..` in a row add up before `TAR2` and `LAR2 LD`.
    #[test]
    fn consecutive_ar2_offsets_add_before_tar2() {
        let staged = before_call("FE 0A 7F D0 FE 0A 00 C0", "FE 6B 00 1C")
            .expect("compiler form 4090.0 + 24.0 stages");
        assert_eq!(staged.get(16), Some(&Operand::Register(Register::Dino)));
        assert_eq!(
            staged.get(18),
            Some(&Operand::Pointer {
                area: Some(Area::Di),
                byte: 4114,
                bit: 0,
            })
        );
    }

    /// A run whose first step is not P#4090.0 is not a compiler step.
    #[test]
    fn ar2_steps_before_tar2_start_with_the_compiler_step() {
        assert_eq!(
            before_call("FE 0A 03 20 FE 0A 00 C0", "FE 6B 00 1C").map(|_| ()),
            None
        );
    }

    /// A restore must load the cell the prelude's `TAR2` saved.
    #[test]
    fn ar2_restore_before_a_copy_loads_the_saved_cell() {
        assert_eq!(before_call("FE 0A 00 40", "FE 6B 00 1E").map(|_| ()), None);
    }

    /// A step above 0x7fff bits is negative and is refused.
    #[test]
    fn ar2_step_above_the_positive_range_is_refused() {
        assert_eq!(before_call("FE 0A FF C0", "FE 6B 00 1C").map(|_| ()), None);
    }
}
