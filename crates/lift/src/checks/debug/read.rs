//! Dispatch: which detector runs for which sign, and what the code shows.
//!
//! Part of [`super`], which weighs every sign this finds.

use super::super::{constant, flag, is};
use super::bounds::{Scaled, scaled_bounds, staged_bounds};
use super::calls::{
    cleared_branch_test, dead_copy_in, dead_result_load, doubled, held_swap, loaded_any,
    loaded_call, unpassed_stage,
};
use super::clears::{
    cleared_head, cleared_landing, cleared_skip, clobbered, kept_zero, stacked_clear,
};
use super::identity::{kept_identity, stepped_one, subtracted};
use super::signs::{Code, DebugInfo, DebugSign, FoundSign, Reading, Temps};
use super::swaps::{
    recompared_operand, reloaded_actual, restaged_actual, shared_swap, swapped_back,
};
use super::words::{pushed_self, taken_back};
use sclbench_mc7::{Instr, mn};

/// A sign's finder: the code alone for every sign but that of an
/// unpassed stage, which reads the block's declared TEMPs too.
pub(super) enum Detector {
    Code(fn(&[Instr]) -> Option<usize>),
    Temps(fn(&[Instr], &Temps) -> Option<usize>),
}

impl Detector {
    fn find(&self, instructions: &[Instr], temps: &Temps) -> Option<usize> {
        match self {
            Detector::Code(find) => find(instructions),
            Detector::Temps(find) => find(instructions, temps),
        }
    }
}

/// The signs found at one place, by the index of its first instruction.
pub(super) const DETECTORS: [(DebugSign, Detector); 25] = [
    (DebugSign::LoadBeforeCall, Detector::Code(loaded_call)),
    (DebugSign::LoadBeforeAnyHeader, Detector::Code(loaded_any)),
    (DebugSign::DoubleLoad, Detector::Code(doubled)),
    (DebugSign::OutputRead, Detector::Code(output_read)),
    (DebugSign::SwappedBack, Detector::Code(swapped_back)),
    (DebugSign::SharedSwap, Detector::Code(shared_swap)),
    (
        DebugSign::RecomputedOperand,
        Detector::Code(recompared_operand),
    ),
    (DebugSign::HeldSwap, Detector::Code(held_swap)),
    (DebugSign::ReloadedActual, Detector::Code(reloaded_actual)),
    (DebugSign::RestagedActual, Detector::Code(restaged_actual)),
    (DebugSign::ClobberedStage, Detector::Code(clobbered)),
    (DebugSign::UnpassedStage, Detector::Temps(unpassed_stage)),
    (DebugSign::DeadCopyIn, Detector::Code(dead_copy_in)),
    (DebugSign::ClearedSkip, Detector::Code(cleared_skip)),
    (DebugSign::ClearedLanding, Detector::Code(cleared_landing)),
    (DebugSign::ClearedHead, Detector::Code(cleared_head)),
    (DebugSign::StackedClear, Detector::Code(stacked_clear)),
    (DebugSign::KeptZero, Detector::Code(kept_zero)),
    (DebugSign::KeptIdentity, Detector::Code(kept_identity)),
    (DebugSign::SubtractedBound, Detector::Code(subtracted)),
    (DebugSign::StepOne, Detector::Code(stepped_one)),
    (DebugSign::PushedSelf, Detector::Code(pushed_self)),
    (DebugSign::TakenBack, Detector::Code(taken_back)),
    (DebugSign::DeadResultLoad, Detector::Code(dead_result_load)),
    (
        DebugSign::ClearedBranchTest,
        Detector::Code(cleared_branch_test),
    ),
];

/// The signs in `instructions` and what they tell: a kept load shows the
/// option, else a subtracted bound hides it, else a zero bound or a step
/// of 1 shows it, else bounds below zero show it by their steps.
pub(crate) fn read(instructions: &[Instr], code: Code, temps: &Temps) -> Reading {
    let at = |index: usize| instructions[index].offset;
    let mut signs: Vec<FoundSign> = DETECTORS
        .iter()
        .filter(|(sign, _)| code.tells(*sign))
        .filter_map(|(sign, find)| {
            find.find(instructions, temps).map(|index| FoundSign {
                sign: *sign,
                offset: at(index),
            })
        })
        .collect();
    let mut steps = Vec::new();
    for scaled in scaled_bounds(instructions)
        .into_iter()
        .chain(staged_bounds(instructions))
    {
        let sign = match scaled {
            Scaled { bound: 0, .. } => DebugSign::ZeroBound,
            Scaled { step: 1, .. } => DebugSign::StepOne,
            Scaled { bound, step, .. } if bound < 0 => {
                steps.push(step);
                DebugSign::NegativeBound
            }
            _ => continue,
        };
        if !signs.iter().any(|found| found.sign == sign) {
            signs.push(FoundSign {
                sign,
                offset: at(scaled.at),
            });
        }
    }
    let has = |wanted: DebugSign| signs.iter().any(|found| found.sign == wanted);
    let info = if signs.iter().any(|found| found.sign.kept()) {
        DebugInfo::Shown
    } else if has(DebugSign::SubtractedBound) {
        DebugInfo::Absent
    } else if has(DebugSign::ZeroBound) || has(DebugSign::StepOne) {
        DebugInfo::Shown
    } else if !steps.is_empty() {
        DebugInfo::Indexed { steps }
    } else {
        DebugInfo::Unknown
    };
    Reading { info, signs }
}

/// The reads `Scl_CreateDebugInfo` makes of a call's outputs right after
/// it: `L #sz` for a WORD, which the next load pushes out of ACCU2, and
/// `A #pr` for a BOOL, whose RLO the next comparison or `CLR` replaces,
/// `UC FC 3936; L #sz; A #pr; L LW 10; L 0; ==I` (oracle lift235 FC
/// 3938). An FB restores AR2 first, `UC FC 3939; LAR2 LD 6; A #x; L LW
/// 12` (lift235h FB 3941). The `A` goes: it would open a chain no
/// statement has. A `CLR` replaces the RLO too when the call ends the
/// block, `UC FC 9201; A #shadow; CLR` (lift381 FC9200; 1 of the 173
/// oracle blocks with the option, none of the 2484 without). Without the
/// option, no `A` follows a call's loads (lift235 FC 3937); an `A` before
/// a load elsewhere is a BOOL's ANY or pointer, `A #bout; L
/// DW#16#10010001` (lift229 FC 3908).
pub(crate) fn dead_reads(instructions: &[Instr]) -> Vec<bool> {
    let targets = instructions
        .iter()
        .filter_map(Instr::jump_target)
        .collect::<std::collections::BTreeSet<_>>();
    // The OK flag's own copy, `A L 36.1`, is no read of an output: the
    // checks' stripping leaves it where it opens a constant's statement
    // (fz1125s1601 FC20205, `Scl_CreateDebugInfo:='n'`, `UC FC 20001; A L
    // 36.1; SAVE; L L#0` for `rec.mdint := ROUND(inre4 * 0.0)`).
    let ok_flag = flag(instructions);
    let read = |instruction: &Instr| {
        is(instruction, mn!("L"))
            && constant(instruction).is_none()
            && instruction.operand().is_some()
    };
    (0..instructions.len())
        .map(|at| {
            let instruction = &instructions[at];
            let Some(next) = instructions.get(at + 1) else {
                return false;
            };
            let loads = instructions[..at]
                .iter()
                .rev()
                .take_while(|i| read(i))
                .count();
            let call = |at: usize| {
                is(&instructions[at], mn!("UC"))
                    || (is(&instructions[at], mn!("LAR2"))
                        && at > 0
                        && is(&instructions[at - 1], mn!("UC")))
            };
            is(instruction, mn!("A"))
                && instruction.operand().is_some()
                && instruction.operand() != ok_flag
                && constant(instruction).is_none()
                && (is(next, mn!("L")) || is(next, mn!("CLR")))
                && at > loads
                && call(at - loads - 1)
                && !targets.contains(&(instruction.offset as i64))
        })
        .collect()
}

pub(super) fn output_read(instructions: &[Instr]) -> Option<usize> {
    dead_reads(instructions).iter().position(|&dead| dead)
}

/// A word read with `L` or a BOOL's with `A`.
pub(super) fn read_of(instruction: &Instr) -> bool {
    (is(instruction, mn!("L")) || is(instruction, mn!("A"))) && constant(instruction).is_none()
}
