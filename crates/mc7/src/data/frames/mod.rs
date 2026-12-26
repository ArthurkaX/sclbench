//! Call frames folded over the typed instructions, between the scan and the
//! names pass (docs: ~/Scratch r6-plan, catalog/calls.md).
pub(crate) mod actuals;
pub(crate) mod fb;
pub(crate) mod fc;
pub(crate) mod written;

use crate::instr::{
    AddressRegister, BlockKind, Constant, Instr, InstrKind, Jump, Operand, ParamDescriptor,
};

/// The number of a `BLD n` instruction.
pub(crate) fn bld(instruction: &Instr) -> Option<i16> {
    match instruction.kind {
        InstrKind::Op {
            mnemonic: mn!("BLD"),
            operand: Some(Operand::Const(Constant::Int(number))),
        } => Some(number),
        _ => None,
    }
}

/// A relative jump of the scanned code: where it stands and where it lands.
struct Landing {
    from: usize,
    to: usize,
}

/// The jumps of a block, taken before any frame folds. STEP 7 writes a
/// `CALL` as one statement, so code outside a frame never lands inside it;
/// a frame that is landed on is not a call, and folding it would leave the
/// jump with no instruction to land on. The frame's own `JU` over its
/// parameter list lands inside the frame and does not count.
pub(crate) struct Landings(Vec<Landing>);

impl Landings {
    pub(crate) fn of(instructions: &[Instr]) -> Self {
        let landing = |instruction: &Instr| match instruction.jump()? {
            Jump::Relative { words } => {
                let to = instruction.offset as i64 + 2 * i64::from(*words);
                Some(Landing {
                    from: instruction.offset,
                    to: usize::try_from(to).ok()?,
                })
            }
            Jump::Label(_) => None,
        };
        Self(instructions.iter().filter_map(landing).collect())
    }

    /// Whether a jump from outside `frame` lands after its first
    /// instruction; a jump to the first one lands on the call itself.
    pub(crate) fn inside(&self, frame: &[Instr]) -> bool {
        let (Some(first), Some(last)) = (frame.first(), frame.last()) else {
            return false;
        };
        let span = first.offset..last.offset.saturating_add(last.bytes.len());
        self.0.iter().any(|landing| {
            !span.contains(&landing.from) && landing.to > first.offset && span.contains(&landing.to)
        })
    }
}

/// The kind of `+AR2` run the compiler emits (Q23 §1–§4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ar2Kind {
    /// Before a memory access or the pointer's destination save: one or
    /// more full `P#4090.0` steps only; the operand holds the remainder.
    Memory,
    /// Before an entry `UC`, or a pointer's source before a bare `TAR2`:
    /// near is one step up to `P#4090.0`; far is full steps followed by
    /// one remainder step below `P#4090.0`, including zero.
    FarStart,
}

/// A contiguous run of `+AR2 P#..` steps (area `None`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ar2Run {
    /// The slice does not start with an area-internal `+AR2 P#..`.
    None,
    /// The run starts with `+AR2` but is not this kind's compiler form,
    /// or a step is negative when read as signed.
    Refused,
    /// The run's instruction count and checked bit sum.
    Steps { count: usize, bits: u32 },
}

/// The kind of the `+AR2` run at the start of `instructions`: a following
/// bare `TAR2` is a pointer source (far-start), anything else a memory
/// access.
pub(crate) fn ar2_kind(instructions: &[Instr]) -> Ar2Kind {
    let is_step = |instruction: &Instr| {
        matches!(
            &instruction.kind,
            InstrKind::Op {
                mnemonic: mn!("+AR2"),
                operand: Some(Operand::Pointer { area: None, .. }),
            }
        )
    };
    let count = instructions
        .iter()
        .take_while(|instruction| is_step(instruction))
        .count();
    let is_bare_tar2 = instructions.get(count).is_some_and(|instruction| {
        matches!(
            &instruction.kind,
            InstrKind::Op {
                mnemonic: mn!("TAR2"),
                operand: None,
            }
        )
    });
    if is_bare_tar2 {
        Ar2Kind::FarStart
    } else {
        Ar2Kind::Memory
    }
}

/// The largest positive `+AR2` step in bits (P#4095.7).
pub(crate) const AR2_MAX_BITS: u32 = 0x7fff;
/// The STL compiler's step size in bits (P#4090.0).
pub(crate) const AR2_STEP_BITS: u32 = 0x7fd0;

/// Read the run of `+AR2 P#..` at the start of `instructions` as `kind`.
pub(crate) fn ar2_run(instructions: &[Instr], kind: Ar2Kind) -> Ar2Run {
    let mut count = 0usize;
    let mut total = 0u32;
    let mut previous = None;
    let mut last = 0u32;
    while let Some(Instr {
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
    }) = instructions.get(count)
    {
        let Some(bits) = byte
            .checked_mul(8)
            .and_then(|bits| bits.checked_add(u32::from(*bit)))
        else {
            return Ar2Run::Refused;
        };
        if bits > AR2_MAX_BITS {
            return Ar2Run::Refused;
        }
        if let Some(previous) = previous.replace(bits)
            && previous != AR2_STEP_BITS
        {
            return Ar2Run::Refused;
        }
        let Some(next) = total.checked_add(bits) else {
            return Ar2Run::Refused;
        };
        total = next;
        last = bits;
        count += 1;
    }
    if count == 0 {
        return Ar2Run::None;
    }
    let canonical = match kind {
        Ar2Kind::Memory => last == AR2_STEP_BITS,
        Ar2Kind::FarStart => match count {
            1 => last <= AR2_STEP_BITS,
            _ => last < AR2_STEP_BITS && total > AR2_STEP_BITS,
        },
    };
    if !canonical {
        return Ar2Run::Refused;
    }
    Ar2Run::Steps { count, bits: total }
}

/// The start offset of a memory operand under a shifted AR2: its own
/// offset must be below one full step, and with one step it must also be
/// above zero.
pub(crate) fn memory_offset(operand: &Operand, ar2: u32) -> Option<u32> {
    let &Operand::RegisterIndirect {
        register: AddressRegister::Ar2,
        byte,
        bit,
        ..
    } = operand
    else {
        return None;
    };
    let offset = u32::from(byte)
        .checked_mul(8)?
        .checked_add(u32::from(bit))?;
    if offset >= AR2_STEP_BITS || (ar2 == AR2_STEP_BITS && offset == 0) {
        return None;
    }
    Some(offset)
}

/// A `[AR2,P#..]` operand after `+AR2 P#..` addresses the moved position.
pub(crate) fn shifted_ar2(operand: &Operand, ar2: u32) -> Option<Operand> {
    if ar2 == 0 {
        return Some(operand.clone());
    }
    let &Operand::RegisterIndirect {
        area,
        width,
        register: AddressRegister::Ar2,
        ..
    } = operand
    else {
        return None;
    };
    let offset = memory_offset(operand, ar2)?;
    let bits = offset.checked_add(ar2)?;
    Some(Operand::RegisterIndirect {
        area,
        width,
        register: AddressRegister::Ar2,
        byte: u16::try_from(bits / 8).ok()?,
        bit: (bits % 8) as u8,
    })
}

/// A word only a frame stages, left over from a frame no reading took, is
/// no instruction STL can show. A call's parameter list that no frame took
/// stays with a direct `UC`/`CC FC|SFC n` when the STL editor shows each of
/// its entries (`ParamDescriptor::text`): the SCL compiler calls so,
/// without a frame.
pub(crate) fn unfolded_frame_words(instructions: &mut [Instr]) {
    for instruction in instructions {
        if let Some(Operand::Const(Constant::AnyHead(_) | Constant::FramePointer(_))) =
            instruction.operand()
        {
            instruction.kind = InstrKind::Unknown;
        }
        if let InstrKind::BlockCall {
            block,
            parameters: Some(list),
            ..
        } = &instruction.kind
            && !shown_list(block, list)
        {
            instruction.kind = InstrKind::Unknown;
        }
    }
}

fn shown_list(block: &Operand, list: &[ParamDescriptor]) -> bool {
    list.is_empty()
        || matches!(
            block,
            Operand::Block {
                kind: BlockKind::Fc | BlockKind::Sfc,
                ..
            }
        ) && list.iter().all(|entry| entry.text().is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Area, Blocks, Interface, Width};

    /// Memory runs are only full `P#4090.0` steps. Far-start runs are one
    /// near step up to `P#4090.0`, or full steps followed by one remainder
    /// below it (zero included for an exact far multiple); the two-step
    /// exact multiple without its zero remainder refuses.
    #[test]
    fn ar2_runs_follow_the_two_compiler_kinds() {
        let run = |bytes: &str, kind| {
            let code: Vec<u8> = bytes
                .split_whitespace()
                .map(|byte| u8::from_str_radix(byte, 16).unwrap())
                .collect();
            let decoded = crate::test_support::decode_every_prefix(
                &code,
                &Interface::default(),
                &Blocks::default(),
            );
            ar2_run(&decoded, kind)
        };
        let step = "FE 0A 7F D0";
        let zero = "FE 0A 00 00";
        let tail = "FE 0A 00 70";
        let steps = |count, bits| Ar2Run::Steps { count, bits };
        assert_eq!(run(tail, Ar2Kind::Memory), Ar2Run::Refused);
        assert_eq!(run(step, Ar2Kind::Memory), steps(1, 0x7fd0));
        assert_eq!(
            run(&format!("{step} {step}"), Ar2Kind::Memory),
            steps(2, 0xffa0)
        );
        assert_eq!(
            run(&format!("{step} {tail}"), Ar2Kind::Memory),
            Ar2Run::Refused
        );
        assert_eq!(
            run(&format!("{step} {zero}"), Ar2Kind::Memory),
            Ar2Run::Refused
        );
        assert_eq!(run(zero, Ar2Kind::FarStart), steps(1, 0));
        assert_eq!(run(tail, Ar2Kind::FarStart), steps(1, 0x70));
        assert_eq!(run(step, Ar2Kind::FarStart), steps(1, 0x7fd0));
        assert_eq!(
            run(&format!("{step} {zero}"), Ar2Kind::FarStart),
            Ar2Run::Refused
        );
        assert_eq!(
            run(&format!("{step} {step}"), Ar2Kind::FarStart),
            Ar2Run::Refused
        );
        assert_eq!(
            run(&format!("{step} {step} {zero}"), Ar2Kind::FarStart),
            steps(3, 0xffa0)
        );
        assert_eq!(
            run(&format!("{step} {tail}"), Ar2Kind::FarStart),
            steps(2, 0x8040)
        );
        assert_eq!(run("FE 0A 7F D1", Ar2Kind::FarStart), Ar2Run::Refused);
        assert_eq!(
            run(&format!("{tail} {tail}"), Ar2Kind::FarStart),
            Ar2Run::Refused
        );
        // Memory operands: remainder below a step, and above zero when
        // one step was shifted.
        let diw = |byte, bit| Operand::RegisterIndirect {
            area: Some(Area::Di),
            width: Width::Word,
            register: AddressRegister::Ar2,
            byte,
            bit,
        };
        assert_eq!(memory_offset(&diw(16, 0), 0x7fd0), Some(0x80));
        assert_eq!(memory_offset(&diw(0, 0), 0x7fd0), None);
        assert_eq!(memory_offset(&diw(0, 0), 0xffa0), Some(0));
        assert_eq!(memory_offset(&diw(4090, 0), 0x7fd0), None);
    }

    /// A `JU` before the SFC 46 frame of `a_frame_without_parameters_folds`
    /// (its own `JU` over the empty parameter list stays inside it): landing
    /// on the frame's opening or past its end leaves the call; landing on
    /// the `T` inside leaves the frame unfolded.
    #[test]
    fn a_frame_that_a_jump_lands_inside_is_no_call() {
        let rows = [
            ("70 0B 00 02", true),
            ("70 0B 00 0A", true),
            ("70 0B 00 03", false),
            ("70 0B 00 05", false),
        ];
        for (jump, folds) in rows {
            let bytes = format!("{jump} 10 07 41 60 00 14 FB 74 00 2E 70 0B 00 02 10 08 00 00");
            let code: Vec<u8> = bytes
                .split_whitespace()
                .map(|byte| u8::from_str_radix(byte, 16).unwrap())
                .collect();
            let decoded = crate::test_support::decode_every_prefix(
                &code,
                &Interface::default(),
                &Blocks::default(),
            );
            let text: Vec<_> = decoded.iter().map(crate::Instr::text).collect();
            let call = text.iter().any(|line| line.ends_with("CALL SFC 46 ;"));
            assert_eq!(call, folds, "{text:?}");
        }
    }
}
