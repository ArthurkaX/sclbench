//! The clearings `Scl_CreateDebugInfo` keeps and the optimized code folds.
//!
//! Part of [`super`], which weighs every sign this finds.

use super::super::copies::local_offset;
use super::super::{constant, is, jumps_to};
use super::zeros::{absorbed, kept_dint_left};
use sclbench_mc7::{Constant, Instr, mn};

pub(super) fn cleared_skip(instructions: &[Instr]) -> Option<usize> {
    // The label pass has not run: a jump's target is its offset.
    let entries = |offset: usize| {
        instructions
            .iter()
            .filter(|instruction| instruction.jump_target() == Some(offset as i64))
            .count()
    };
    instructions.windows(4).position(|window| {
        let [skip, jump, clear, join] = window else {
            return false;
        };
        is(skip, mn!("JCN"))
            && is(jump, mn!("JU"))
            && is(clear, mn!("CLR"))
            && jumps_to(skip, clear)
            && jumps_to(jump, join)
            && entries(clear.offset) == 1
    })
}

pub(super) fn cleared_head(instructions: &[Instr]) -> Option<usize> {
    let landed = |head: &Instr| {
        instructions
            .iter()
            .any(|jump| jump.jump_target() == Some(head.offset as i64))
    };
    if_end_clears(instructions).find(|&at| {
        instructions
            .get(at + 1)
            .is_some_and(|head| !is(head, mn!("CLR")) && landed(head))
    })
}

/// An IF's end on a `CLR` of its own right before a CASE's end, which
/// has its `CLR` either way ([`DebugSign::StackedClear`]), or the `JU`
/// past the ELSE of the IF the CASE is the THEN of: `JCN A7d4; L 1; T
/// #oib; A7d4: CLR; A7d1: JU A7d5` with the option, `JCN A7d1` without,
/// the IF in the CASE's ELSE or last branch, with ELSE or ELSIF around
/// (oracle lift672 FC14360-FB14371; the pairwise fuzzer, seed 67's
/// FC20006).
pub(super) fn stacked_clear(instructions: &[Instr]) -> Option<usize> {
    let landed = |next: &Instr| {
        instructions
            .iter()
            .any(|jump| jump.jump_target() == Some(next.offset as i64))
    };
    if_end_clears(instructions).find(|&at| {
        instructions.get(at + 1).is_some_and(|next| {
            is(next, mn!("CLR"))
                || is(next, mn!("JU"))
                    && landed(next)
                    && next.jump_target().is_some_and(|to| to > next.offset as i64)
        })
    })
}

/// The `CLR`s where an IF ends: the code falls into each, and every jump
/// to it is the IF's `JCN` or the `JU` that ends a THEN.
pub(super) fn if_end_clears(instructions: &[Instr]) -> impl Iterator<Item = usize> + '_ {
    // The label pass has not run: a jump's target is its offset.
    let entries = move |offset: usize| {
        instructions
            .iter()
            .enumerate()
            .filter(move |(_, instruction)| instruction.jump_target() == Some(offset as i64))
    };
    let leaves = |instruction: &Instr| is(instruction, mn!("JU")) || is(instruction, mn!("BEU"));
    // A loop's `JU` back before it ends an IF when a jump from before
    // the loop lands there, the IF's `JCN` or a THEN's `JU` (lift677
    // FC14677, lift678 FC14840 vs FC14841); a WHILE's or FOR's own exit
    // jumps from inside it and has its `CLR` either way.
    let entered = move |at: usize| {
        let before = &instructions[at - 1];
        // An arm ending with RETURN leaves by `BEU`, and the IF's `JCN`
        // lands where the arm would have continued: its end still clears.
        (is(before, mn!("BEU")) && entries(instructions[at].offset).count() > 1)
            || is(before, mn!("JU"))
                && before.jump_target().is_some_and(|head| {
                    head < before.offset as i64
                        && entries(instructions[at].offset)
                            .any(|(_, jump)| (jump.offset as i64) < head)
                })
    };
    // The tests a `JU` to the end skips: a THEN's is followed by the ELSE,
    // where only the IF's `JCN` goes; a CASE's branch by the next branch,
    // where a `JC` or the `JL` table goes, also after the last test of a
    // CASE without ELSE, `JC A7d3; JU A7d0` (lift424 FC10017). A CASE's
    // end has the `CLR` without the option too, also where an IF in its
    // last branch ends (lift142j FB3549).
    // A THEN's `JU` to the end is followed by the ELSE's first test, and the
    // IF's `JCN` lands on it; with no entry at all it is the default of a
    // CASE's jump list, which jumps to the CASE's end (fz1120s1271 FC20457,
    // `JC A7d4; JU A7d1; JU A7d4; JU A7d5` with the option, `JC A7d1`
    // without), and a CASE's end has its `CLR` either way.
    let skipped = move |at: usize| {
        instructions.get(at + 1).is_some_and(|next| {
            let count = entries(next.offset).count();
            count > 0 && entries(next.offset).all(|(_, to)| is(to, mn!("JCN")))
        })
    };
    let if_end = move |offset: usize| {
        entries(offset).any(|(_, jump)| is(jump, mn!("JCN")) || is(jump, mn!("JU")))
            && entries(offset).all(|(at, jump)| !is(jump, mn!("JU")) || skipped(at))
    };
    (1..instructions.len()).filter(move |&at| {
        let offset = instructions[at].offset;
        (!leaves(&instructions[at - 1]) || entered(at))
            && is(&instructions[at], mn!("CLR"))
            && if_end(offset)
    })
}

pub(super) fn cleared_landing(instructions: &[Instr]) -> Option<usize> {
    // The label pass has not run: a jump's target is its offset.
    let entries = |offset: usize| {
        instructions
            .iter()
            .filter(|instruction| instruction.jump_target() == Some(offset as i64))
            .count()
    };
    let leaves = |instruction: &Instr| is(instruction, mn!("JU")) || is(instruction, mn!("BEU"));
    let position = instructions.windows(4).position(|window| {
        let [before, end, clear, join] = window else {
            return false;
        };
        // A FOR's exit is a `CLR` after its `JU` back to the test, with
        // the option or without (lift140 FC3525: `JU A7d0; A7d1: CLR;
        // A7d2: L #x`, a WHILE's head after it); a `JU` no code reaches
        // ends a template before such a `CLR` (a CASE's arm, found on
        // corpus blocks).
        let forward = end.jump_target().is_some_and(|to| to > end.offset as i64);
        !leaves(before)
            && (is(end, mn!("JU")) && forward || is(end, mn!("BEU")))
            && is(clear, mn!("CLR"))
            && entries(clear.offset) == 1
            && entries(join.offset) > 0
    });
    position.map(|at| at + 1)
}

pub(super) fn clobbered(instructions: &[Instr]) -> Option<usize> {
    instructions.windows(2).position(|pair| {
        let [store, save] = pair else {
            return false;
        };
        match (local_offset(store), local_offset(save)) {
            (Some(stored), Some(saved)) => {
                is(store, mn!("T")) && is(save, mn!("TAR2")) && (saved..saved + 4).contains(&stored)
            }
            _ => false,
        }
    })
}

/// A division, the operation `kept_zero` finds a zero dividend or spilled zero
/// under, `L 0.000000e+00; TAK; T LD 44; TAK; L #tmpre15; /R` for
/// `(tmpre15 - outre10) + (0.0 / tmpre15)` (fz1121s919 FC20771; its recompiled
/// code folds the quotient away), and that `absorbed` reads as the operation
/// a zero's statement ends in (oracle lift664 FC14221-FC14222).
pub(super) fn quotient(instruction: &Instr) -> bool {
    is(instruction, mn!("/I")) || is(instruction, mn!("/D")) || is(instruction, mn!("/R"))
}

/// The first place the optimized code keeps a zero the source folded away:
/// a product with `0`, `0 MOD 1`, a spilled zero, or a widening of a
/// constant the remainder by it needs ([`DebugSign::KeptZero`]).
pub(super) fn kept_zero(instructions: &[Instr]) -> Option<usize> {
    product_with_zero(instructions)
        .into_iter()
        .chain(spilled_zero(instructions))
        .chain(widened_left(instructions))
        .chain(kept_left(instructions))
        .chain(absorbed(instructions, zero))
        .min()
}

/// Whether the constant at `instruction` is the value `wanted`.
fn value(instruction: &Instr, wanted: i32) -> bool {
    is(instruction, mn!("L"))
        && (matches!(constant(instruction), Some(Constant::Int(v)) if i32::from(*v) == wanted)
            || matches!(constant(instruction), Some(Constant::Dint(v)) if *v == wanted))
}

/// A REAL zero, `L #xr; L 0.000000e+00; *R` and `L 0.000000e+00; L #xr;
/// *R` (oracle lift564 FC13291, FC13292; folded without the option,
/// lift563 FC13285, FC13286), and a negative one, `L -0.000000e+00; L
/// #ra; *R` for `(-0.5 * ra) * 0.0` and `-0.0 * ra`, `L 0.000000e+00; T
/// #rb` without the option (oracle lift651 FC1531-FC1543; the pairwise
/// fuzzer found it, seed 31's FB20007).
fn zero(instruction: &Instr) -> bool {
    value(instruction, 0)
        || is(instruction, mn!("L"))
            && matches!(constant(instruction), Some(Constant::Real(0 | 0x8000_0000)))
}

fn product(instruction: &Instr) -> bool {
    is(instruction, mn!("*I")) || is(instruction, mn!("*D")) || is(instruction, mn!("*R"))
}

/// A product with a constant zero, and a remainder by a constant 1, whose
/// value the optimized code folds unless the option is on, `L #x; L
/// 0.000000e+00; *R` (oracle lift564, lift651, lift487 FC11295); a DB
/// member's open between the zero and its load, `L 0; OPN DB 20000; L
/// DB20000.DBW 30; *I` for `0 * DB20000.garr[4]` (the pairwise fuzzer, seed
/// 1621's FB20814, whose lifted text without the option recompiled to `L 0;
/// T #statin14`).
fn product_with_zero(instructions: &[Instr]) -> Option<usize> {
    let near = instructions.windows(3).position(|window| {
        let [first, second, third] = window else {
            return false;
        };
        product(second) && zero(first)
            || product(third) && zero(first) && is(second, mn!("L"))
            || is(second, mn!("MOD")) && value(first, 1)
    });
    let opened = instructions.windows(4).position(|window| {
        let [first, open, load, operation] = window else {
            return false;
        };
        zero(first) && is(open, mn!("OPN")) && is(load, mn!("L")) && product(operation)
    });
    near.into_iter().chain(opened).min()
}

/// The zero left in ACCU2 while the operand before it is spilled, `L 0;
/// TAK; T LW 2; TAK; L #n; *I` for `ABS(n) MOD (0 * n)`, `L 0; ITD`
/// without the option (oracle lift648 FC1481-FC1488; the pairwise fuzzer
/// found it, seed 30's FB20016); so is an INT remainder's, `L 0; TAK; T LW
/// 2; TAK; L #kc; ITD; TAK; ITD; TAK; MOD` for `(255 / kb) + (0 MOD kc)`
/// (oracle lift695 FC15399, FC15403; seed 200's FB20045), and a DINT's,
/// `L L#0; TAK; T LD 2; TAK; L #kdc; MOD` (lift696 FC15480). A DINT 1
/// alike, which SCL folds to 1 as it does `1 MOD e`, `L L#1; TAK; T LD 2;
/// TAK; L #e; MOD` for `(d * e) MOD (1 MOD e)`, `L L#0` without the option
/// (oracle lift718 FC16011, FC16012; folded in FC16014, FC16015; the
/// pairwise fuzzer, seed 704's FC20367).
fn spilled_zero(instructions: &[Instr]) -> Option<usize> {
    let remainder = |rest: &[Instr]| {
        [mn!("ITD"), mn!("TAK"), mn!("ITD"), mn!("TAK"), mn!("MOD")]
            .iter()
            .zip(rest)
            .all(|(&mnemonic, instruction)| is(instruction, mnemonic))
    };
    (0..instructions.len()).find(|&at| {
        let [zero_load, swap, spill, back, load, rest @ ..] = &instructions[at..] else {
            return false;
        };
        (zero(zero_load) || value(zero_load, 1))
            && is(swap, mn!("TAK"))
            && is(spill, mn!("T"))
            && local_offset(spill).is_some()
            && is(back, mn!("TAK"))
            && is(load, mn!("L"))
            && (zero(zero_load) && rest.first().is_some_and(|op| product(op) || quotient(op))
                || (value(zero_load, 0) || value(zero_load, 1))
                    && (remainder(rest) || rest.first().is_some_and(|op| is(op, mn!("MOD")))))
    })
}

/// An INT remainder of a constant 0 widens both operands after it, `L 0; L
/// #ia; ITD; TAK; ITD; TAK; MOD` for `0 MOD ia` and `(0 MOD 255) MOD ia`,
/// optimized or not; `L 0; T #yi` without the option (oracle lift655
/// FC14025, FC14026, FC14053, FC14054; FC14011, FC14039; the pairwise
/// fuzzer found it, seed 46's FB20053). So does one of 1, which SCL folds
/// to 1 as the DINT `1 MOD s` (oracle lift659 FC14131-FC14134; the pairwise
/// fuzzer, seed 54's FC20018). A divisor computed first is in ACCU1 already,
/// `/I; L 0; TAK; ITD; TAK; ITD; TAK; MOD` for `(3 MOD 1) MOD (ia / 10)`
/// (oracle lift693 FC15286-FC15305; the pairwise fuzzer, seed 195's
/// FC20517). A DB divisor the compiler writes as its own statement has the
/// `OPN DB n` between the constant and the load, `L 1; OPN DB 20000; L DBW
/// 2; ITD; TAK; ITD; TAK; MOD` for `1 MOD DB20000.gint` with the option
/// (the pairwise fuzzer, seed 340's FB20530, where the lifted text without
/// the option recompiled to `L 1; T #inst.a`); the DINT form skips the open
/// the same way ([`kept_dint_left`]).
fn widened_left(instructions: &[Instr]) -> Option<usize> {
    let widened = |window: &[Instr]| {
        [mn!("ITD"), mn!("TAK"), mn!("ITD"), mn!("TAK"), mn!("MOD")]
            .iter()
            .zip(window)
            .all(|(&mnemonic, instruction)| is(instruction, mnemonic))
    };
    let widened_after = (0..instructions.len()).position(|at| {
        let [load, rest @ ..] = &instructions[at..] else {
            return false;
        };
        let rest = match rest {
            [open, rest @ ..] if is(open, mn!("OPN")) => rest,
            rest => rest,
        };
        let [divisor, rest @ ..] = rest else {
            return false;
        };
        (value(load, 0) || value(load, 1))
            && (is(divisor, mn!("L")) || is(divisor, mn!("TAK")))
            && widened(rest)
    });
    let widened_next = instructions.windows(6).position(|window| {
        // An INT remainder widens both operands, `L 1; ITD; TAK; ITD;
        // TAK; MOD` (lift487 FC11295).
        value(&window[0], 1) && widened(&window[1..])
    });
    widened_after.into_iter().chain(widened_next).min()
}

/// A DINT remainder of a constant the code keeps in ACCU1 ([`kept_dint_left`]).
fn kept_left(instructions: &[Instr]) -> Option<usize> {
    (0..instructions.len()).find(|&at| kept_dint_left(&instructions[at..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::checks::debug::test_support::*;
    use sclbench_mc7::mn;
    use sclbench_mc7::{Area, Constant, Instr, InstrKind, Mnemonic, Operand, Width};

    use sclbench_mc7::{BlockKind, Jump};

    /// The pairwise fuzzer, seed 340's FB20530: its compiled source shows
    /// `inst(a := 1 MOD DB20000.gint);` and the code keeps the remainder,
    /// `L 1; OPN DB 20000; L DBW 2; ITD; TAK; ITD; TAK; MOD`, where the
    /// lifted text without the option recompiled to `L 1; T #inst.a`.
    #[test]
    fn int_remainder_by_a_db_member_past_its_open_is_a_debug_sign() {
        let instructions = vec![
            op(0, mn!("L"), Some(Operand::Const(Constant::Int(1)))),
            op(
                2,
                mn!("OPN"),
                Some(Operand::Block {
                    kind: BlockKind::Db,
                    number: 20000,
                }),
            ),
            op(
                4,
                mn!("L"),
                Some(Operand::Cell {
                    area: Area::Db,
                    width: Width::Word,
                    offset: 2,
                }),
            ),
            op(6, mn!("ITD"), None),
            op(8, mn!("TAK"), None),
            op(10, mn!("ITD"), None),
            op(12, mn!("TAK"), None),
            op(14, mn!("MOD"), None),
        ];
        assert_eq!(kept_zero(&instructions), Some(0));
    }

    /// A product's DB operand opened between the zero and its load, as seed
    /// 1621's FB20814 has it: `L 0; OPN DB 20000; L DB20000.DBW 30; *I`.
    #[test]
    fn int_product_by_a_db_member_past_its_open_is_a_debug_sign() {
        let instructions = vec![
            op(0, mn!("L"), Some(Operand::Const(Constant::Int(0)))),
            op(
                2,
                mn!("OPN"),
                Some(Operand::Block {
                    kind: BlockKind::Db,
                    number: 20000,
                }),
            ),
            op(
                4,
                mn!("L"),
                Some(Operand::Cell {
                    area: Area::Db,
                    width: Width::Word,
                    offset: 30,
                }),
            ),
            op(6, mn!("*I"), None),
        ];
        assert_eq!(kept_zero(&instructions), Some(0));
    }

    /// A DB divisor's open between the zero and its load, as fz1119n567
    /// FB20490 has it: `L 0.000000e+00; OPN DB 20000; L DB20000.DBD 8; /R`.
    #[test]
    fn real_quotient_by_a_db_member_past_its_open_is_a_debug_sign() {
        let instructions = vec![
            op(0, mn!("L"), Some(Operand::Const(Constant::Real(0)))),
            op(
                6,
                mn!("OPN"),
                Some(Operand::Block {
                    kind: BlockKind::Db,
                    number: 20000,
                }),
            ),
            op(
                8,
                mn!("L"),
                Some(Operand::Cell {
                    area: Area::Db,
                    width: Width::Dword,
                    offset: 8,
                }),
            ),
            op(10, mn!("/R"), None),
        ];
        assert_eq!(kept_zero(&instructions), Some(0));
    }

    /// A zero dividend spilled and divided, as fz1121s919 FC20771 has it:
    /// `L 0.000000e+00; TAK; T LD 44; TAK; L #tmpre15; /R`.
    #[test]
    fn a_quotient_of_a_spilled_zero_is_a_debug_sign() {
        let instructions = vec![
            op(0, mn!("L"), Some(Operand::Const(Constant::Real(0)))),
            op(2, mn!("TAK"), None),
            op(
                4,
                mn!("T"),
                Some(Operand::Local {
                    width: Width::Dword,
                    offset: 44,
                }),
            ),
            op(6, mn!("TAK"), None),
            op(
                8,
                mn!("L"),
                Some(Operand::Local {
                    width: Width::Dword,
                    offset: 46,
                }),
            ),
            op(10, mn!("/R"), None),
        ];
        assert_eq!(kept_zero(&instructions), Some(0));
    }

    /// Oracle fz1120s1271 FC20457: a CASE's jump list with the option
    /// (`JC A7d4; JU A7d1; JU A7d4; JU A7d5`) sends a THEN's `JU` to the
    /// CASE's end, which has its `CLR` either way; without the option the
    /// `JC` goes straight to the loop head after it. The CASE's end is
    /// entered by the IF's `JCN` alone, or by no jump at all when the
    /// `JC`/`JU` pair above is the jump list's default.
    #[test]
    fn a_clear_entered_by_one_jump_and_before_a_landed_loop_head() {
        // The label pass has not run: a jump's operand is its distance in
        // words from its own offset.
        let jump = |offset: usize, mnemonic: Mnemonic, target: usize| Instr {
            offset,
            bytes: vec![0, 0],
            label: None,
            kind: InstrKind::Op {
                mnemonic,
                operand: Some(Operand::Jump(Jump::Relative {
                    words: (target as i32 - offset as i32) / 2,
                })),
            },
        };
        let load = op(0x66, mn!("L"), Some(local(6)));
        // `A7d1: CLR` reached by the IF's `JCN`; the loop head after it is
        // landed by the JU that ends the CASE's branch.
        let with = vec![
            jump(0x32, mn!("JC"), 0x42),
            jump(0x36, mn!("JU"), 0x64),
            jump(0x3A, mn!("JU"), 0x42),
            jump(0x3E, mn!("JU"), 0x66),
            op(0x64, mn!("CLR"), None),
            load.clone(),
            jump(0x78, mn!("JCN"), 0x0A),
        ];
        assert_eq!(cleared_head(&with), None);
        // The sign it must still read, oracle lift587 FC13478 byte for
        // byte: `A #ba; JCN A7d0; A #bb; = #bo; A7d0: CLR; A7d1: L #im;
        // L 10; <I; ..` for `IF ba THEN bo := bb; END_IF; WHILE im < 10
        // DO ..`. The `CLR` swallows the IF's `JCN`, so it is that IF's
        // end, and the loop head after it is landed by that same `JCN`.
        let sign = vec![
            op(0x08, mn!("A"), Some(local(8))),
            jump(0x0C, mn!("JCN"), 0x18),
            op(0x10, mn!("A"), Some(local(10))),
            op(0x14, mn!("="), Some(local(12))),
            op(0x18, mn!("CLR"), None),
            op(0x1A, mn!("L"), Some(local(14))),
            op(0x1E, mn!("L"), None),
            op(0x22, mn!("<I"), None),
            jump(0x24, mn!("JCN"), 0x3A),
            op(0x28, mn!("L"), Some(local(14))),
            op(0x2C, mn!("L"), None),
            op(0x30, mn!("+I"), None),
            op(0x32, mn!("T"), Some(local(14))),
            jump(0x36, mn!("JU"), 0x1A),
        ];
        assert_eq!(cleared_head(&sign), Some(4));
    }
}
