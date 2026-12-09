//! An array bound scaled by the steps the optimized code omits.
//!
//! Part of [`super`], which weighs every sign this finds.

use super::super::copies::local_offset;
use super::super::{constant, is};
use super::words::BIT_LOGIC;
use sclbench_mc7::{Constant, Instr, mn};

/// A subscript's widening, a constant bound added and a constant step
/// multiplied, `ITD; L L#b; +D; L L#s; *D`, no jump landing inside.
pub(super) struct Scaled {
    pub(super) at: usize,
    pub(super) bound: i32,
    pub(super) step: i32,
}

/// A subscript unoptimized code stages: `ITD; T LD n; L L#b; L LD n; +D`,
/// then the sum staged again and scaled, `T LD n; L LD n; L L#s; *D`,
/// with only the overflow's checks between (oracle lift559 FC13263).
pub(super) fn staged_bounds(instructions: &[Instr]) -> Vec<Scaled> {
    let dint = |instruction: &Instr| match constant(instruction) {
        Some(Constant::Dint(value)) => Some(*value),
        _ => None,
    };
    instructions
        .windows(5)
        .enumerate()
        .filter_map(|(at, window)| {
            let [widen, stage, bound, reload, add] = window else {
                return None;
            };
            let cell = local_offset(stage)?;
            let staged = is(widen, mn!("ITD"))
                && is(stage, mn!("T"))
                && is(reload, mn!("L"))
                && local_offset(reload) == Some(cell)
                && is(add, mn!("+D"));
            let bound = dint(bound).filter(|_| staged)?;
            // The scale: `T LD n; L LD n; L L#s; *D` right after the sum's
            // overflow check.
            let rest = &instructions[at + 5..];
            let scale = rest.windows(4).take(6).find(|scale| {
                is(&scale[0], mn!("T"))
                    && local_offset(&scale[0]) == Some(cell)
                    && is(&scale[1], mn!("L"))
                    && local_offset(&scale[1]) == Some(cell)
                    && is(&scale[3], mn!("*D"))
            })?;
            let step = dint(&scale[2])?;
            Some(Scaled { at, bound, step })
        })
        .collect()
}

/// The widening may be followed by a spill of the operand under it, `ITD;
/// TAK; T LW 36; TAK; L L#-1; +D; L L#16; *D` for `inin2 - arrv[kidx]`
/// with Scl_MonitorArrayLimits, its check taken out; without the option
/// the same code subtracts, `TAK; L L#1; -D` (the pairwise fuzzer, seed
/// 87's FB20131 and its recompile).
pub(super) fn scaled_bounds(instructions: &[Instr]) -> Vec<Scaled> {
    // The label pass has not run: a jump's target is its offset.
    let targets = instructions
        .iter()
        .filter_map(Instr::jump_target)
        .collect::<std::collections::BTreeSet<_>>();
    let entered = |instruction: &Instr| targets.contains(&(instruction.offset as i64));
    let dint = |instruction: &Instr| match constant(instruction) {
        Some(Constant::Dint(value)) => Some(*value),
        _ => None,
    };
    let spill = |window: &[Instr]| match window {
        [swap, store, back, ..] => {
            is(swap, mn!("TAK"))
                && is(store, mn!("T"))
                && local_offset(store).is_some()
                && is(back, mn!("TAK"))
        }
        _ => false,
    };
    instructions
        .iter()
        .enumerate()
        .filter(|(_, widen)| is(widen, mn!("ITD")))
        .filter_map(|(at, _)| {
            let after = &instructions[at + 1..];
            let spilled = if spill(after) { 3 } else { 0 };
            // Bit logic between the widening and its bound leaves ACCU1 as
            // the widened index the bound adds to: the source's own RLO
            // store there, `ITD; = L 34.2; L L#-1; +D; L L#16; *D` for
            // `(inwo24 = W#16#1) XOR (inin21 > arrv[kidx])`, whose
            // comparison's result the XOR needs (oracle fz1120s1231
            // FC21455, which declares the option).
            let bits = after[spilled..]
                .iter()
                .take_while(|instruction| BIT_LOGIC.iter().any(|&logic| is(instruction, logic)))
                .count();
            let skip = spilled + bits;
            let [bound, add, step, scale, ..] = &after[skip..] else {
                return None;
            };
            let (Some(bound), Some(step)) = (dint(bound), dint(step)) else {
                return None;
            };
            let added = is(add, mn!("+D"))
                && is(scale, mn!("*D"))
                && after[..skip + 4]
                    .iter()
                    .all(|instruction| !entered(instruction));
            added.then_some(Scaled { at, bound, step })
        })
        .collect()
}
