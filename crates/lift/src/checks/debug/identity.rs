//! An operation on an operand and itself, kept instead of folded.
//!
//! Part of [`super`], which weighs every sign this finds.

use super::super::copies::local_offset;
use super::super::{constant, is};
use sclbench_mc7::{AddressRegister, Area, Constant, Instr, Mnemonic, Operand, mn};

/// An identity on a computed value, kept only with the option
/// ([`DebugSign::KeptIdentity`]).
pub(super) fn kept_identity(instructions: &[Instr]) -> Option<usize> {
    // The label pass has not run: a jump's target is its offset.
    let targets: std::collections::BTreeSet<i64> =
        instructions.iter().filter_map(Instr::jump_target).collect();
    (1..instructions.len().saturating_sub(1)).find(|&at| identity_at(instructions, &targets, at))
}

/// The mnemonics of the operations an identity belongs to, by group.
const SUMS: [Mnemonic; 6] = [
    mn!("+I"),
    mn!("+D"),
    mn!("+R"),
    mn!("-I"),
    mn!("-D"),
    mn!("-R"),
];
const PRODUCTS: [Mnemonic; 6] = [
    mn!("*I"),
    mn!("*D"),
    mn!("*R"),
    mn!("/I"),
    mn!("/D"),
    mn!("/R"),
];
const LOGIC: [Mnemonic; 6] = [
    mn!("AW"),
    mn!("OW"),
    mn!("XOW"),
    mn!("AD"),
    mn!("OD"),
    mn!("XOD"),
];
const ORS: [Mnemonic; 4] = [mn!("OW"), mn!("XOW"), mn!("OD"), mn!("XOD")];
/// The operations an identity's constant keeps only of a commutative one:
/// `0 - x` is no `x - 0`.
const COMMUTATIVE: [Mnemonic; 6] = [
    mn!("+I"),
    mn!("+D"),
    mn!("+R"),
    mn!("*I"),
    mn!("*D"),
    mn!("*R"),
];
/// A shifted or rotated word, `SLD 4; L DW#16#0; XOD` for
/// `SHL(IN := statdw10, N := 4) XOR (16#FFFF AND DW#16#10000)`: 8 fuzzer
/// blocks with the option keep it (fz1119n359 FB20303, fz1119n439 FC20513,
/// fz1121s919 FB20291, fz1121s991 FC20085, ...), the 9 without it fold it,
/// `SHR(..)` alone (fz1119n423 FC20163, fz1119n471 FC20130, ...)
const SHIFTS: [Mnemonic; 6] = [
    mn!("SLW"),
    mn!("SRW"),
    mn!("SLD"),
    mn!("SRD"),
    mn!("RLD"),
    mn!("RRD"),
];
const ONE: u32 = 0x3f80_0000;

fn any_of(instruction: &Instr, mnemonics: &[Mnemonic]) -> bool {
    mnemonics.iter().any(|&mnemonic| is(instruction, mnemonic))
}

/// Whether `operand` is a global DB member, whose load is a computed operand
/// (oracle lift625b FC1173).
fn global(operand: &Operand) -> bool {
    matches!(operand, Operand::Cell { area: Area::Db, .. })
}

/// A global DB member's load, `L L#1; L DB15080.DBD 2; *D` for `DINT#1 *
/// DB15080.gdint`, `L DB15080.DBD 2` without the option (oracle lift689
/// FC15114-FC15117).
fn global_load(instruction: &Instr) -> bool {
    is(instruction, mn!("L")) && instruction.operand().is_some_and(global)
}

/// A local's load that stages the constant's operand, `L #ia; T LW 2;
/// CLR; A L 0.1; SAVE; L W#16#0; L LW 2; XOW` (oracle lift656 FB14069);
/// without the option `L #ia; T #ow` (FB14072).
fn scratch(instruction: &Instr) -> bool {
    is(instruction, mn!("L")) && local_offset(instruction).is_some()
}

/// A computed operand, whose constant the option leaves in: a plain local's
/// load is the computed operand the constant follows, `L LW 36; L 1; /I` for
/// `rec.mint / 1` (fz1121s919 FC20604) and `L LW 28; L L#0; -D` for
/// `rec.mdint - DINT#0` (fz1121s951 FC21579) — the sign holds with the
/// option and without it, `KeptIdentity` being no unoptimized-only code.
fn computed(instruction: &Instr) -> bool {
    // A plain local's load is the computed operand the constant
    // follows, `L LW 36; L 1; /I` for `rec.mint / 1` (fz1121s919
    // FC20604) and `L LW 28; L L#0; -D` for `rec.mdint - DINT#0`
    // (fz1121s951 FC21579) — the sign holds with the option and without
    // it, `KeptIdentity` being no unoptimized-only code
    is(instruction, mn!("L"))
        && (local_offset(instruction).is_some()
            // an FB's output read as the computed operand, `L #outdi4;
            // L 0; +I` for `0 + DINT_TO_INT(outdi4)` (oracle
            // fz1120s1271 FC20711): the formal is no L-area cell, so
            // `local_offset` leaves it out
            || matches!(instruction.operand(), Some(Operand::Parameter(_)))
            || instruction.operand().is_some_and(global)
            // an instance-DB member, `L #outdi6` decoding as
            // `[AR2,P#20.0]` (fz1121s1151 FB20842)
            || matches!(
                instruction.operand(),
                Some(Operand::RegisterIndirect {
                    area: Some(Area::Di),
                    register: AddressRegister::Ar2,
                    ..
                })
            ))
        || any_of(instruction, &SUMS)
        || any_of(instruction, &PRODUCTS)
        || any_of(instruction, &LOGIC)
        || any_of(instruction, &SHIFTS)
        || is(instruction, mn!("MOD"))
        // a function's copy of the OK flag, `L #ia; SAVE; L W#16#0; XOW`
        // for `INT_TO_WORD(0) XOR INT_TO_WORD(ia)` (oracle lift656 FB14063)
        || is(instruction, mn!("SAVE"))
        || is(instruction, mn!("="))
            && matches!(
                instruction.operand(),
                Some(Operand::Bit { area: Area::L, .. })
            )
}

/// Unoptimized code stages the computed operand first, `+I; T LW 2; L LW 2;
/// L 0; +I` (oracle lift655 FC14015-FC14024).
fn staged(instructions: &[Instr], at: usize) -> bool {
    let [.., before, store, reload] = &instructions[..at] else {
        return false;
    };
    is(store, mn!("T"))
        && is(reload, mn!("L"))
        && local_offset(store).is_some()
        && store.operand() == reload.operand()
        && computed(before)
}

/// A word shifted by a count the code tests joins its path for a count of 16
/// or more, a zero, right before the constant, `SRW; JU I008; I007: L
/// DW#16#0; I008: L W#16#0; OW` for `SHR(IN := outwo6, N := 5) OR (16#FF AND
/// 16#8000)` (the pairwise fuzzer, seed 1511's FB20529, and fz1119n871
/// FC20010, both with the option).
fn joined(instructions: &[Instr], at: usize) -> bool {
    let [.., shifted, skip, zero] = &instructions[..at] else {
        return false;
    };
    any_of(shifted, &SHIFTS)
        && is(skip, mn!("JU"))
        && skip.jump_target() == Some(instructions[at].offset as i64)
        && is(zero, mn!("L"))
        && matches!(constant(zero), Some(Constant::Dword(0)))
}

/// The computed operand is spilled before the operation, `MOD; L
/// DB15080.DBD 2; TAK; T LD 2; TAK; L L#1; *D; L LD 2; TAK; -D` for
/// `(DINT#1000 MOD kb) - (DB15080.gdint * DINT#1)`, `MOD; L DB15080.DBD 2;
/// -D` without the option (oracle lift688 FC15091, FC15092, lift689
/// FC15122-FC15125; the pairwise fuzzer, seed 119's FC20027).
fn spilled(instructions: &[Instr], at: usize) -> bool {
    let [.., before, swap, store, back] = &instructions[..at] else {
        return false;
    };
    is(swap, mn!("TAK"))
        && is(store, mn!("T"))
        && local_offset(store).is_some()
        && is(back, mn!("TAK"))
        && computed(before)
}

/// A variable's identity is a call's actual, `L #inst.o; L 1; *I; T #inst.a;
/// +AR2 P#6.0; UC FB 14430`, staged in unoptimized code, `*I; T LW 2; L LW 2;
/// T #inst.a`; assigned, it folds either way (oracle lift673
/// FB14450-FB14465; the pairwise fuzzer, seed 73's FB20092).
fn passed(instructions: &[Instr], before: &Instr, after: usize) -> bool {
    let next = instructions.get(after..).unwrap_or_default();
    let call = next
        .iter()
        .take(6)
        .position(|i| any_of(i, &[mn!("UC"), mn!("CC")]));
    is(before, mn!("L"))
        && call.is_some_and(|call| {
            next[..call]
                .iter()
                .all(|i| any_of(i, &[mn!("L"), mn!("T"), mn!("+AR2"), mn!("TAR2")]))
        })
}

/// Whether the constant at `instructions[at]` is an identity of the
/// operation around it, on a computed value.
fn identity_at(
    instructions: &[Instr],
    targets: &std::collections::BTreeSet<i64>,
    at: usize,
) -> bool {
    let [before, load, operation] = &instructions[at - 1..=at + 1] else {
        return false;
    };
    // or a global DB member's load after the constant, opened first,
    // `L L#1; OPN DB 15080; L DBD 2; *D`
    let next = match &instructions[at + 1..] {
        [open, rest @ ..] if is(open, mn!("OPN")) => rest,
        rest => rest,
    };
    // straight on: no jump lands on the load, `I009: L DW#16#0; I00a: L
    // DB10720.DBW 2; XOW` is another path's constant (oracle lift468
    // FC10758, compiled without the option)
    let straight = |instruction: &Instr| !targets.contains(&(instruction.offset as i64));
    // or the constant's own operand is spilled first, the computed value
    // the enclosing expression still needs pushed out of the way, `L
    // #inin7; L #rec.mint; /I; L 1; TAK; T LW 28; TAK; L #rec.mint; *I; L
    // LW 28; *I` for `outin9 := (inin7 / rec.mint) * (1 * rec.mint)`
    // with the option, `/I; L #rec.mint; *I` without it (fz1121s991
    // FB20507, the same text compiled as c17p at debug=n).
    let spilled_first = match next {
        [swap, store, back, reload, after, ..]
            if is(swap, mn!("TAK"))
                && is(store, mn!("T"))
                && local_offset(store).is_some()
                && is(back, mn!("TAK"))
                && is(reload, mn!("L"))
                && constant(reload).is_none()
                && (any_of(after, &COMMUTATIVE) || any_of(after, &LOGIC)) =>
        {
            Some(after)
        }
        _ => None,
    };
    let mut plain_after = spilled_first.is_some() && computed(before);
    let (load, operation, global_after) = match next {
        [reload, after, ..]
            if (scratch(reload) || global_load(reload))
                && constant(load).is_some()
                && (any_of(after, &COMMUTATIVE) || any_of(after, &LOGIC)) =>
        {
            plain_after = scratch(reload) && straight(load) && straight(after);
            (
                load,
                after,
                global_load(reload) && straight(&instructions[at + 1]),
            )
        }
        _ => (load, operation, false),
    };
    (plain_after
        || computed(before)
        || global_after
        || staged(instructions, at)
        || joined(instructions, at)
        || spilled(instructions, at)
        || passed(instructions, before, at + 2))
        && is(load, mn!("L"))
        && match constant(load) {
            Some(Constant::Int(0) | Constant::Dint(0) | Constant::Real(0)) => {
                any_of(spilled_first.unwrap_or(operation), &SUMS)
            }
            Some(Constant::Int(1) | Constant::Dint(1) | Constant::Real(ONE)) => {
                any_of(spilled_first.unwrap_or(operation), &PRODUCTS)
            }
            Some(Constant::Word(0) | Constant::Dword(0)) => any_of(operation, &ORS),
            Some(Constant::Word(0xffff)) => is(operation, mn!("AW")),
            Some(Constant::Dword(0xffff_ffff)) => is(operation, mn!("AD")),
            _ => false,
        }
}

pub(super) fn subtracted(instructions: &[Instr]) -> Option<usize> {
    (0..instructions.len()).find(|&at| {
        let window = &instructions[at..];
        window.len() >= 3
            && is(&window[0], mn!("ITD"))
            && matches!(constant(&window[1]), Some(Constant::Dint(bound)) if *bound > 0)
            && is(&window[1], mn!("L"))
            && is(&window[2], mn!("-D"))
            && !step_of_one(&window[3..])
    })
}

/// `L L#1; *D` at the start of `instructions`.
pub(super) fn step_of_one(instructions: &[Instr]) -> bool {
    matches!(instructions, [step, scale, ..]
        if is(step, mn!("L"))
            && matches!(constant(step), Some(Constant::Dint(1)))
            && is(scale, mn!("*D")))
}

/// A constant added or subtracted and a step of 1 multiplied, `L L#b;
/// +D; L L#1; *D` or `L L#b; -D; L L#1; *D` ([`DebugSign::StepOne`]).
pub(super) fn stepped_one(instructions: &[Instr]) -> Option<usize> {
    (0..instructions.len()).find(|&at| {
        let window = &instructions[at..];
        window.len() >= 4
            && is(&window[0], mn!("L"))
            && matches!(constant(&window[0]), Some(Constant::Dint(_)))
            && (is(&window[1], mn!("+D")) || is(&window[1], mn!("-D")))
            && step_of_one(&window[2..])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::checks::debug::test_support::*;
    use sclbench_mc7::mn;
    use sclbench_mc7::{Constant, Operand};

    use sclbench_mc7::{ParameterRef, ParameterSection};

    /// Oracle fz1120s1271 FC20711, FC20828: a formal's identity kept
    /// because the source wrote it out, `L #outdi4; L 0; +I` for `outin6 :=
    /// 0 + DINT_TO_INT(outdi4)` and `L #inch6; L 1; *I` for `kidx :=
    /// CHAR_TO_INT(inch6) * 1`. Of the 6150 optimized oracle blocks, 115
    /// keep an identity and all of them declare the option; none of the
    /// 4601 without it does. A formal decodes as a parameter, not an L
    /// cell, so it needs its own arm beside `local_offset`'s.
    #[test]
    fn an_identity_kept_on_a_formal_is_a_debug_sign() {
        let formal = |slot: usize| {
            Operand::Parameter(ParameterRef::FcSlot {
                slot,
                section: ParameterSection::Out,
            })
        };
        let kept = vec![
            op(0, mn!("L"), Some(formal(4))),
            op(2, mn!("L"), Some(Operand::Const(Constant::Int(0)))),
            op(4, mn!("+I"), None),
            op(6, mn!("T"), Some(local(10))),
        ];
        assert_eq!(kept_identity(&kept), Some(1));
        // The product's identity the same, `L #inch6; L 1; *I`.
        let scaled = vec![
            op(0, mn!("L"), Some(formal(6))),
            op(2, mn!("L"), Some(Operand::Const(Constant::Int(1)))),
            op(4, mn!("*I"), None),
        ];
        assert_eq!(kept_identity(&scaled), Some(1));
        // A fold no code keeps: the operation leaves no constant behind.
        let folded = vec![
            op(0, mn!("L"), Some(formal(4))),
            op(2, mn!("T"), Some(local(10))),
        ];
        assert_eq!(kept_identity(&folded), None);
    }
    /// A shifted word's identity, kept only with the option (8 fuzzer
    /// blocks with it, 9 without): `SLD 4; L DW#16#0; XOD` (fz1121s919 FB20291), and
    /// after a count the code tests, the out-of-range zero's path joining
    /// right before the constant, `SRW; JU I008; I007: L DW#16#0; I008: L
    /// W#16#0; OW` (fz1124s1511 FB20529, offsets as there).
    #[test]
    fn an_identity_kept_on_a_shifted_word_is_a_debug_sign() {
        let word = |value: u16| Some(Operand::Const(Constant::Word(value)));
        let dword = |value: u32| Some(Operand::Const(Constant::Dword(value)));
        let count = Some(Operand::Const(Constant::Int(4)));
        let joined = |target: usize, operand: Option<Operand>| {
            vec![
                // a count of 16 or more takes the zero's path
                jump(0x116, mn!("JC"), 0x124),
                op(0x11a, mn!("TAK"), None),
                op(0x11c, mn!("TAR1"), None),
                op(0x11e, mn!("SRW"), None),
                jump(0x120, mn!("JU"), target),
                op(0x124, mn!("L"), dword(0)),
                op(0x12a, mn!("L"), operand),
                op(0x12e, mn!("OW"), None),
                op(0x130, mn!("T"), Some(local(2))),
            ]
        };
        let rows: [(&str, Vec<Instr>, Option<usize>); 5] = [
            (
                "fz1121s919 FB20291",
                vec![
                    op(0x92, mn!("SLD"), count.clone()),
                    op(0x94, mn!("L"), dword(0)),
                    op(0x9a, mn!("XOD"), None),
                ],
                Some(1),
            ),
            ("fz1124s1511 FB20529", joined(0x12a, word(0)), Some(6)),
            // the jump lands past the constant: no join
            ("jump elsewhere", joined(0x130, word(0)), None),
            // the joined operand is no constant, `I00a: L DB10720.DBW 2`
            // (oracle lift468 FC10758, without the option)
            (
                "variable after the join",
                joined(0x12a, Some(local(4))),
                None,
            ),
            (
                "no identity",
                vec![
                    op(0x92, mn!("SLD"), count),
                    op(0x94, mn!("L"), dword(0xffff)),
                    op(0x9a, mn!("XOD"), None),
                ],
                None,
            ),
        ];
        for (name, instructions, expected) in rows {
            assert_eq!(kept_identity(&instructions), expected, "{name}");
        }
    }
}
