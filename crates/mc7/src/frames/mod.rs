//! Call frames folded over the typed instructions, between the scan and the
//! names pass (docs: ~/Scratch r6-plan, catalog/calls.md).
pub(crate) mod actuals;
pub(crate) mod fb;
pub(crate) mod fc;
pub(crate) mod written;

use crate::instr::{BlockKind, Constant, Instr, InstrKind, Jump, Operand, ParamDescriptor};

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
    use crate::{Blocks, Interface};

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
