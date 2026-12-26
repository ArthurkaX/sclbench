//! The two accumulators swapped back, or one kept across a store.
//!
//! Part of [`super`], which weighs every sign this finds.

use super::super::copies::passes;
use super::super::local_offset;
use super::super::{constant, is};
use super::words::is_comparison;
use sclbench_mc7::{
    AddressRegister, Area, Instr, InstrKind, Operand, ParamArea, ParamDescriptor, Width, mn,
};

/// The bits an operand addresses directly: in L, an area, or relative to AR2.
pub(super) struct DirectBits {
    pub(super) place: (Option<Area>, bool),
    pub(super) bits: std::ops::Range<u32>,
}

pub(super) fn direct_bits(operand: &Operand) -> Option<DirectBits> {
    let (place, byte, bit, width) = match *operand {
        Operand::Local { width, offset } => ((Some(Area::L), false), offset, 0, width),
        Operand::Bit { area, byte, bit } => ((Some(area), false), byte, bit, Width::Bit),
        Operand::Cell {
            area,
            width,
            offset,
        } => ((Some(area), false), offset, 0, width),
        Operand::RegisterIndirect {
            area,
            width,
            register: AddressRegister::Ar2,
            byte,
            bit,
        } => ((area, true), byte, bit, width),
        _ => return None,
    };
    let size = match width {
        Width::Bit => 1,
        Width::Byte => 8,
        Width::Word => 16,
        Width::Dword => 32,
    };
    let start = u32::from(byte) * 8 + u32::from(bit);
    Some(DirectBits {
        place,
        bits: start..start + size,
    })
}

pub(super) fn swapped_back(instructions: &[Instr]) -> Option<usize> {
    instructions
        .windows(2)
        .position(|pair| is(&pair[0], mn!("TAK")) && is(&pair[1], mn!("TAK")))
}

pub(super) fn shared_swap(instructions: &[Instr]) -> Option<usize> {
    let logic = |instruction: &Instr| {
        [
            mn!("AW"),
            mn!("OW"),
            mn!("XOW"),
            mn!("AD"),
            mn!("OD"),
            mn!("XOD"),
        ]
        .into_iter()
        .any(|mnemonic| is(instruction, mnemonic))
    };
    instructions
        .windows(3)
        .position(|triple| logic(&triple[0]) && is(&triple[1], mn!("TAK")) && logic(&triple[2]))
}

/// A comparison whose left operand the same operator's earlier comparison
/// already loaded, which the option keeps in ACCU1 for it: `L #kx; L #ky;
/// ==R; = #kb; L #kx; TAK; ==R` for `kb := kx = ky; kc := NOT (kx = ky)`
/// (oracle lift802 FB19149), the code without the option loading it again
/// (FB19150, lift801 FB19139 against FB19140).
///
/// Both the operator and the operand matter: a CASE label after a range's
/// `<=I` has a `TAK` of its own, `L #kx; L 7; TAK; <=I; L 9; TAK; >=I`, in
/// the code with the option **and** without (oracle lift732 FB16511). Six
/// blocks show the shape and all of them have the option: lift800 FB19153,
/// lift801 FB19133, FB19139, FB19151, lift802 FB19131, FB19149.
pub(super) fn recompared_operand(instructions: &[Instr]) -> Option<usize> {
    // What leaves ACCU1 as the comparison did: the store of its flag, the
    // bit logic over it, the jump on it, `NOT`, and the RLO's own work. A
    // load, a swap or a conversion in between puts something else there.
    let keeps_accu1 = |instruction: &Instr| {
        [
            mn!("="),
            mn!("S"),
            mn!("R"),
            mn!("A"),
            mn!("AN"),
            mn!("O"),
            mn!("ON"),
            mn!("X"),
            mn!("XN"),
            mn!("NOT"),
            mn!("CLR"),
            mn!("SET"),
            mn!("SAVE"),
            mn!("T"),
        ]
        .into_iter()
        .any(|mnemonic| is(instruction, mnemonic))
            // A jump leaves both accumulators alone, and the option keeps the
            // comparison's left operand in ACCU1 past it: `IF a = b THEN IF
            // NOT (a = b) THEN` is `L #a; L #b; ==I; JCN A7d3; L #a; TAK;
            // ==I` with the option, `JCN A7d3; L #a; L #b; ==I` without (the
            // pairwise fuzzer, seed 1111's FB21293; seed 263's FC20081,
            // where the jump before the last comparison of a CASE chain is
            // two instructions back).
            || instruction.jump().is_some()
    };
    (0..instructions.len()).find(|&at| {
        let Some(operation) = instructions.get(at).filter(|i| is_comparison(i)) else {
            return false;
        };
        if at < 2 {
            return false;
        }
        let (load, swap) = (&instructions[at - 2], &instructions[at - 1]);
        if !is(swap, mn!("TAK")) || !is(load, mn!("L")) {
            return false;
        }
        let Some(operand) = load.operand() else {
            return false;
        };
        let before = instructions[..at - 2]
            .iter()
            .rposition(|instruction| !keeps_accu1(instruction));
        let Some(before) = before else {
            return false;
        };
        before >= 2
            && instructions[before].mnemonic() == operation.mnemonic()
            && instructions
                .get(before - 2)
                .is_some_and(|earlier| is(earlier, mn!("L")) && earlier.operand() == Some(operand))
    })
}

/// The call whose outputs' actuals are reloaded right after it.
pub(super) fn reloaded_actual(instructions: &[Instr]) -> Option<usize> {
    instructions.iter().enumerate().position(|(at, call)| {
        let InstrKind::BlockCall {
            parameters: Some(parameters),
            ..
        } = &call.kind
        else {
            return false;
        };
        let staged = |instruction: &Instr| {
            local_offset(instruction).is_some_and(|offset| {
                parameters.iter().any(|parameter| {
                    matches!(parameter, ParamDescriptor::Pointer { area: ParamArea::V, bit_address }
                        if *bit_address == u32::from(offset) * 8)
                })
            })
        };
        let after = match instructions.get(at + 1) {
            Some(restore) if is(restore, mn!("LAR2")) => at + 2,
            _ => at + 1,
        };
        let rest = instructions.get(after..).unwrap_or_default();
        // A TEMP actual passed by pointer is staged where it is, so a
        // dead load may read a staged cell too.
        let loads = rest
            .iter()
            .take_while(|load| {
                is(load, mn!("L")) && constant(load).is_none() && load.operand().is_some()
            })
            .count();
        // A global DB's store opens it first, `L #tmpinres; L LD 36; OPN
        // DB 20000; T DBD 4` for `o := DB20000.gdint` (the pairwise fuzzer,
        // seed 27's FC20053).
        // Two staged cells reloaded one right after the other with **no
        // store anywhere** in the run of loads and neither read again: the
        // function value and an `o` actual the call wrote, pushed out of the
        // accumulators unused, `UC FC 20001 {.., P#L 0.0, P#L 18.0, ..}; L
        // LW 0; L LW 18; L #outti8` for `tmpin10 := FC20001(..)` (fz1119n887
        // FC20035; its twin c11_40, the same text compiled at debug=n, has
        // neither load). The program's own statements store what they load
        // and read it, so neither holds here.
        if !rest[..loads].iter().any(|i| is(i, mn!("T")))
            && rest.first().is_some_and(staged)
            && rest.get(1).is_some_and(staged)
            && rest.get(loads).is_some_and(|next| is(next, mn!("L")))
            && rest[..2].iter().all(|dead| {
                !rest[loads..]
                    .iter()
                    .any(|later| later.operand() == dead.operand() && !is(later, mn!("T")))
            })
        {
            return true;
        }
        (1..loads).any(|cell| {
            let store = match rest.get(cell + 1) {
                Some(open) if is(open, mn!("OPN")) => cell + 2,
                _ => cell + 1,
            };
            staged(&rest[cell]) && rest.get(store).is_some_and(|store| is(store, mn!("T")))
        })
    })
}

/// The call one of whose actuals, passed by its own address, is stored
/// right after it in a cell the call is not passed and nothing loads.
pub(super) fn restaged_actual(instructions: &[Instr]) -> Option<usize> {
    instructions.iter().enumerate().position(|(at, call)| {
        let InstrKind::BlockCall { parameters, .. } = &call.kind else {
            return false;
        };
        let after = match instructions.get(at + 1) {
            Some(restore) if is(restore, mn!("LAR2")) => at + 2,
            _ => at + 1,
        };
        let (Some(load), Some(store)) = (instructions.get(after), instructions.get(after + 1))
        else {
            return false;
        };
        let (Some(actual), Some(cell)) = (local_offset(load), local_offset(store)) else {
            return false;
        };
        // The cell is a scratch one past the cells the call is passed: an
        // output's staged value copied to a variable below them, `UC FC
        // 20001 {P#L 38.0, P#L 40.0, P#L 44.0, P#L 14.0, P#L 18.0}; L LW
        // 44; T #rec.mint` for `rec.mint := FC20001(..)`, is the call's
        // (the pairwise fuzzer's FC20049, run lift628r).
        let scratch = parameters
            .iter()
            .flatten()
            .all(|parameter| match parameter {
                ParamDescriptor::Pointer {
                    area: ParamArea::L | ParamArea::V,
                    bit_address,
                } => u32::from(cell) * 8 > *bit_address,
                _ => true,
            });
        let read = instructions[after + 2..]
            .iter()
            .any(|later| later.operand() == store.operand() && !is(later, mn!("T")));
        is(load, mn!("L"))
            && is(store, mn!("T"))
            && scratch
            && passes(parameters, actual)
            && !passes(parameters, cell)
            && !read
    })
}

#[cfg(test)]
mod tests {

    use crate::checks::debug::test_support::*;
    use sclbench_mc7::mn;
    use sclbench_mc7::{Area, BlockKind, Operand};

    use super::super::reloads::*;
    use super::*;

    /// Oracle lift755 FB17872: the same window with `TAK` where the reload
    /// is, which is what the code without the option has.  Oracle lift555
    /// FB13241 is the same span writing the reload back into the first
    /// store's own variable, `L #ix; T #ti; L #dv; T #td; L #ix; T #ti`.
    #[test]
    fn a_swap_two_statements_after_a_load_is_not_a_debug_sign() {
        let taken_back = vec![
            op(0, mn!("L"), Some(local(0))),
            op(2, mn!("T"), Some(local(4))),
            op(4, mn!("L"), Some(local(8))),
            op(6, mn!("T"), Some(local(10))),
            op(8, mn!("TAK"), None),
            op(10, mn!("T"), Some(local(12))),
            op(12, mn!("SAVE"), None),
        ];
        let same_target = vec![
            op(0, mn!("L"), Some(local(0))),
            op(2, mn!("T"), Some(local(4))),
            op(4, mn!("L"), Some(local(8))),
            op(6, mn!("T"), Some(local(10))),
            op(8, mn!("L"), Some(local(0))),
            op(10, mn!("T"), Some(local(4))),
            op(12, mn!("SAVE"), None),
        ];
        let held = |operand: &Operand| matches!(operand, Operand::Cell { area: Area::L, .. });
        for instructions in [&taken_back, &same_target] {
            assert!(!kept_reload(instructions, instructions, held, held));
        }
    }

    /// A comparison of two operands whose left one the same operator's
    /// earlier comparison already loaded, `L #kx; L #ky; ==R; = #kb; L #kx;
    /// TAK; ==R` for `kb := kx = ky; kc := NOT (kx = ky)` (oracle lift802
    /// FB19149 against FB19150).
    /// FC20035: the function value and an `o` actual reloaded right after
    /// the call, neither stored nor read (fz1119n887; c11_40 is the same
    /// text at debug=n, with neither load).
    #[test]
    fn two_staged_cells_reloaded_unused_are_a_debug_sign() {
        let call = |bit_address: &[u32]| Instr {
            offset: 0,
            bytes: vec![0, 0],
            label: None,
            kind: InstrKind::BlockCall {
                conditional: false,
                block: Operand::Block {
                    kind: BlockKind::Fc,
                    number: 20001,
                },
                parameters: Some(
                    bit_address
                        .iter()
                        .map(|bit_address| ParamDescriptor::Pointer {
                            area: ParamArea::V,
                            bit_address: *bit_address,
                        })
                        .collect(),
                ),
            },
        };
        let dead = vec![
            call(&[320, 288, 0, 144, 256]),
            op(2, mn!("L"), Some(local(0))),
            op(4, mn!("L"), Some(local(18))),
            op(
                6,
                mn!("L"),
                Some(Operand::Const(sclbench_mc7::Constant::Time(1000))),
            ),
            op(8, mn!("-D"), None),
        ];
        assert!(reloaded_actual(&dead).is_some());
        // The program's own statement stores what it loads (c11_40).
        let stored = vec![
            call(&[320, 288, 0, 144, 256]),
            op(2, mn!("L"), Some(local(0))),
            op(4, mn!("T"), Some(local(24))),
            op(6, mn!("L"), Some(local(18))),
            op(8, mn!("L"), Some(local(16))),
        ];
        assert_eq!(reloaded_actual(&stored), None);
        // Nor does a reload the next statement reads.
        let read = vec![
            call(&[320, 288, 0, 144, 256]),
            op(2, mn!("L"), Some(local(0))),
            op(4, mn!("L"), Some(local(18))),
            op(6, mn!("L"), Some(local(16))),
            op(8, mn!("L"), Some(local(0))),
            op(10, mn!("+I"), None),
        ];
        assert_eq!(reloaded_actual(&read), None);
    }

    #[test]
    fn a_recompared_operand_taken_from_the_accumulator_is_a_debug_sign() {
        let kept = vec![
            op(0, mn!("L"), Some(local(0))),
            op(2, mn!("L"), Some(local(2))),
            op(4, mn!("==R"), None),
            op(6, mn!("="), Some(local(4))),
            op(8, mn!("L"), Some(local(0))),
            op(10, mn!("TAK"), None),
            op(12, mn!("==R"), None),
            op(14, mn!("NOT"), None),
            op(16, mn!("="), Some(local(6))),
        ];
        // the index of the `==R`, whose offset is 12
        assert_eq!(recompared_operand(&kept), Some(6));
        // Without the option the operand is loaded again (FB19150).
        let folded = vec![
            op(0, mn!("L"), Some(local(0))),
            op(2, mn!("L"), Some(local(2))),
            op(4, mn!("==R"), None),
            op(6, mn!("="), Some(local(4))),
            op(8, mn!("L"), Some(local(0))),
            op(10, mn!("L"), Some(local(2))),
            op(12, mn!("==R"), None),
        ];
        assert_eq!(recompared_operand(&folded), None);
        // Another operator is another comparison: a CASE label after a
        // range's `<=I` keeps its own `TAK` in both modes (oracle lift732
        // FB16511).
        let other_operator = vec![
            op(0, mn!("L"), Some(local(0))),
            op(2, mn!("L"), Some(local(2))),
            op(4, mn!("<=I"), None),
            op(6, mn!("L"), Some(local(0))),
            op(8, mn!("TAK"), None),
            op(10, mn!(">=I"), None),
        ];
        assert_eq!(recompared_operand(&other_operator), None);
        // So is another operand, `L #kv; TAK; ==D` after `L #kx; ...; ==D`
        // (oracle lift800 FB19153's neighbours).
        let other_operand = vec![
            op(0, mn!("L"), Some(local(0))),
            op(2, mn!("L"), Some(local(2))),
            op(4, mn!("==D"), None),
            op(6, mn!("L"), Some(local(8))),
            op(8, mn!("TAK"), None),
            op(10, mn!("==D"), None),
        ];
        assert_eq!(recompared_operand(&other_operand), None);
        // A load between the two comparisons puts something else in ACCU1:
        // no swap of the earlier operand.
        let reloaded = vec![
            op(0, mn!("L"), Some(local(0))),
            op(2, mn!("L"), Some(local(2))),
            op(4, mn!("==R"), None),
            op(6, mn!("L"), Some(local(6))),
            op(8, mn!("L"), Some(local(0))),
            op(10, mn!("TAK"), None),
            op(12, mn!("==R"), None),
        ];
        assert_eq!(recompared_operand(&reloaded), None);
        // A jump leaves both accumulators alone, so the earlier comparison's
        // operand is still in ACCU1 on the other side of it: `IF inwo20 =
        // outwo7 THEN IF NOT (inwo20 = outwo7) THEN` is `L #inwo20; L
        // #outwo7; ==I; JCN A7d3; L #inwo20; TAK; ==I` with the option
        // (fz1121s1111 FB21293), `JCN A7d3; L #inwo20; L #outwo7; ==I`
        // without (c11_46, the same text compiled with the option flipped).
        let across_a_jump = vec![
            op(0, mn!("L"), Some(local(0))),
            op(2, mn!("L"), Some(local(2))),
            op(4, mn!("==I"), None),
            jump(6, mn!("JCN"), 0x10),
            op(8, mn!("L"), Some(local(0))),
            op(10, mn!("TAK"), None),
            op(12, mn!("==I"), None),
            op(14, mn!("NOT"), None),
            op(16, mn!("="), Some(local(4))),
        ];
        assert_eq!(recompared_operand(&across_a_jump), Some(6));
    }
}
