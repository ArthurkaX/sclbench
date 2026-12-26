//! A bit stored and read again, which the optimized code reuses.
//!
//! Part of [`super`], which weighs every sign this finds.

use super::super::is;
use super::super::window::neutral;
use super::words::COMPARISONS;
use sclbench_mc7::{Instr, Mnemonic, Operand, mn};

/// Whether an FB's optimized code reads a bit of its instance again that
/// the RLO still holds after it was assigned ([`DebugSign::ReloadedBit`]):
/// `own` tells the block's own formals and statics from a multi-instance's
/// members, `A #tm.Q; = #q; A #tm.Q; NOT` either way (oracle lift156h
/// FB3626, compiled without the option).
pub(crate) fn reloaded_bit(
    instructions: &[Instr],
    source: impl Fn(&Operand) -> bool,
    own: impl Fn(&Operand) -> bool,
) -> bool {
    let bit = |instruction: &Instr| instruction.operand().is_some_and(&own);
    (1..instructions.len()).any(|at| {
        let Some(combination) = combination(instructions, at) else {
            return false;
        };
        let assign = &instructions[at];
        // The bit loaded is read again under the option when either test
        // admits it: `source` takes an FC's TEMP assigned from any bit and
        // an FB's formal or static, `own` takes anything
        // `rereads_with_debug` does, an FB's TEMP among them. An FB's TEMP
        // is the second and not the first, `A #tmpbo12; = #statbo13; A
        // #tmpbo12` for `statbo13 := tmpbo12` (fz1121s1151 FB20360, where
        // the code without the option spills the RLO, `= L 30.2; A L
        // 30.2`), so asking `source` alone refused the statement outright.
        let from = !combination.single
            || combination.load.operand().is_some_and(&source)
            || combination.load.operand().is_some_and(&own);
        if !(combination.start && is(assign, mn!("="))) {
            return false;
        }
        let rest = &instructions[at + 1..];
        let between = rest
            .iter()
            .take_while(|instruction| accumulators(instruction))
            .count();
        rest.get(between).is_some_and(|next| {
            is(next, mn!("A"))
                && rest[..=between]
                    .iter()
                    .all(|instruction| instruction.label.is_none())
                && adjacent(&instructions[at..=at + 1 + between])
                && (combination.single
                    && from
                    && next.operand() == combination.load.operand()
                    && bit(combination.load)
                    || next.operand() == assign.operand() && bit(assign))
        })
    })
}

/// Whether the instructions lie byte after byte. A gap is code the decoder
/// folded away, an array or DB index's range check (`A L 8.1; = L 8.1`),
/// which overwrites the RLO: the bit read again after it is the next
/// statement's own load, `A DBX 2.3; = #tb; L #i; ITD; <range check>; L
/// L#8; *D; A #tb; LAR1; = DBX [AR1,P#0.0]` for `DB15.DX[i, 5] := tb` that
/// compiles the same without the option (FC155 of the mega upload; its
/// recompile with the option reloaded each temp after its store, which the
/// original lacks).
fn adjacent(instructions: &[Instr]) -> bool {
    instructions
        .windows(2)
        .all(|pair| pair[0].offset + pair[0].bytes.len() == pair[1].offset)
}

/// The bit combination an assignment at `at` ends: the bit its chain loads,
/// whether that chain opens a statement, and whether it is a single bit.
struct Combination<'a> {
    load: &'a Instr,
    start: bool,
    single: bool,
}

/// The bit combination the assignment at `at` ends, `None` where none ends
/// there.
fn combination(instructions: &[Instr], at: usize) -> Option<Combination<'_>> {
    // A `NOT` ends the combination it negates without being a bit of one: `A
    // #sa; A #sb; NOT; = #tb` is the `tb := NOT (sa & sb)` whose `A #tb`
    // follows (oracle lift747 FB17207, FC17208). Without the option the same
    // store is followed by `JCN` alone, `A #inbo8; NOT; = #tmpbo15; JCN A7d5`
    // (fz1119n151 FC20637, fz1117s30 FC20015). The store's own block may be
    // opened between the bit and the `=`, `CLR; A #tmpbo16; OPN DB 20000; =
    // DBX 0.0; A #tmpbo16` for `DB20000.gbool := tmpbo16` (fz1121s1031
    // FC21113; without the option the second `A #tmpbo16` is gone). `OPN`
    // touches neither accumulator nor the RLO, so the walk crosses it.
    let first = (0..at)
        .rev()
        .take_while(|&before| {
            any_logic(&instructions[before])
                || is(&instructions[before], mn!("NOT"))
                || is(&instructions[before], mn!("OPN"))
        })
        .filter(|&before| any_logic(&instructions[before]))
        .last();
    match first {
        Some(first) => {
            let load = &instructions[first];
            // The `OPN DB` a store's block needs opens the DB register and
            // touches neither the RLO nor an accumulator, so the statement
            // start is the instruction before it: `T #statre14; OPN DB
            // 20000; A DBX 0.0; A DBX 0.0; NOT; = #outbo6; A #outbo6` for
            // `outbo6 := NOT (DB20000.gbool & DB20000.gbool)` (oracle
            // fz1122s1431 FB20272, compiled with the option).
            let before = (0..first)
                .rev()
                .map(|at| &instructions[at])
                .find(|instruction| !is(instruction, mn!("OPN")));
            // The comparison the chain's first bit combines is part of the
            // combination: `L #indi12; L L#0; >=D; L #tmpdires; L #indi12; =
            // L 16.2; <=D; X L 16.2; = #tmpbo11; A #tmpbo11` is `tmpbo11 :=
            // (indi12 >= 0) XOR (tmpdires <= indi12)`, the `<=D`'s RLO one of
            // the XOR's two operands. So the combination is of more than one
            // bit and only the stored bit is read again (fz1119n503
            // FC20344).
            let compared = before.is_some_and(is_comparison);
            let start = before.is_none() || before.is_some_and(|at| logic_starts(at) || compared);
            let opened = instructions[first + 1..at]
                .iter()
                .all(|instruction| is(instruction, mn!("OPN")));
            Some(Combination {
                load,
                start,
                single: opened && is(load, mn!("A")) && !compared,
            })
        }
        None if is_comparison(&instructions[at - 1]) => Some(Combination {
            load: &instructions[at - 1],
            start: true,
            single: false,
        }),
        // A constant assigned, `CLR; = L 0.3; A L 0.3; = #done` for `OK :=
        // FALSE; done := OK` (oracle lblk1204c FC37009; FC37023 without the
        // option has no `A L 0.3`).
        None if is(&instructions[at - 1], mn!("CLR")) || is(&instructions[at - 1], mn!("SET")) => {
            Some(Combination {
                load: &instructions[at - 1],
                start: true,
                single: false,
            })
        }
        None => None,
    }
}

/// All six bit logic operations of a combination. The first of a chain need
/// not be an `A`: the RLO is started by an `O`, `X`, `ON` or `XN` as well, and
/// with the option the assigned bit is read again after one, `L #indi12; L
/// L#0; >=D; L #tmpdires; L #indi12; = L 16.2; <=D; X L 16.2; = #tmpbo11; A
/// #tmpbo11; = #outbo5` for `tmpbo11 := (indi12 >= 0) XOR (tmpdires <=
/// indi12); outbo5 := tmpbo11` (fz1119n503 FC20344; without the option the `A
/// #tmpbo11` is not there). A chain after a comparison is that comparison's
/// RLO combined with the bit, so it is no single bit either and the stored one
/// is read ([`combination`]).
const LOGIC: [Mnemonic; 6] = [
    mn!("A"),
    mn!("AN"),
    mn!("O"),
    mn!("ON"),
    mn!("X"),
    mn!("XN"),
];

/// Whether `instruction` is one of the bit logic operations of [`LOGIC`].
fn any_logic(instruction: &Instr) -> bool {
    LOGIC.iter().any(|&mnemonic| is(instruction, mnemonic))
}

/// Whether `instruction` is a comparison ([`COMPARISONS`]).
fn is_comparison(instruction: &Instr) -> bool {
    COMPARISONS.iter().any(|&c| is(instruction, c))
}

/// The function `source` a bit is read again from, at a statement's start
/// ([`combination`]): a statement of bits, the `=` or `T` before it ends the
/// last one, or the code starts with it (the OK flag's `SET; SAVE; = L 2.1` is
/// stripped), so its first `A` starts a new combination; a combination of more
/// than one bit is read again by the assigned bit only, `L 1; T #rec.mint; A
/// #xa; A #xb; = #txb; A #txb` (lift678 FC14860) or after a CLR, which a jump
/// lands on, `A7d1: CLR; A #tb; = #xo; A #xo; X #tb` (oracle lift693b; the
/// pairwise fuzzer, seed 198's FB20636); a comparison assigned is read again
/// too, `>D; = #tb; A #tb; JCN` (seed 191's FB20355).
fn logic_starts(instruction: &Instr) -> bool {
    is(instruction, mn!("="))
        || is(instruction, mn!("T"))
        || is(instruction, mn!("CLR"))
        || is(instruction, mn!("JCN"))
        || is(instruction, mn!("JC"))
        || is(instruction, mn!("JCB"))
}

/// ACCU1 and ACCU2 change between, not the RLO, `= #tb; L #ka; L #kb; MOD;
/// NEGD; T #td; A #tb` (seed 189's FC20251).
/// The instructions that leave ACCU1 and ACCU2 as they were, read from
/// `window`'s table: `neutral` is exactly that, an operation with no RLO or
/// /FC effect that falls through. The evidence for the individual members,
/// kept as the reason each is neutral: `OPN` sets the DB register and neither
/// accumulator nor the RLO, so the reload comes after it (`= #tmpbo15; L
/// #inwo16; T DB20000.DBW 12; L #tmpre13; RND; T #kidx; A #tmpbo15`, the
/// pairwise fuzzer, seed 567's FC20072, and `= #tmpbo10; L L#1000; L
/// #tmpdires; MOD; OPN DB 20000; T DBD 4; A #tmpbo10`, seed 899's FB20490);
/// `MOD` is a binary operation on ACCU1; the conversions and the real
/// functions are ACCU1's alone (`Accu::Unary`). Without the option the
/// recompile of the lifted text spills the RLO instead, `..; T #kidx; = L
/// 24.2; A L 24.2` (rc1120m15 FC20072, fz1119n887_r2 FB20490). No instruction
/// in any oracle run tells this set from `neutral`.
fn accumulators(instruction: &Instr) -> bool {
    instruction.mnemonic().is_some_and(neutral)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::checks::debug::test_support::*;
    use sclbench_mc7::mn;
    use sclbench_mc7::{Area, Operand, Width};

    /// A bit reloaded after its own assignment where the assigned-to bit is
    /// another variable and the loaded one is the FB's TEMP, as fz1121s1151
    /// FB20360 has `A #tmpbo12; = #statbo13; A #tmpbo12` for `statbo13 :=
    /// tmpbo12`; without the option the RLO is spilled, `= L 30.2; A L 30.2`.
    /// The loaded TEMP is an FB's own, which `rereads_with_debug` admits and
    /// `own_var` does not: only a formal and a static are `own_var`s, so the
    /// `source` test alone refused the whole statement.
    #[test]
    fn a_temp_bit_reloaded_after_an_assignment_is_a_debug_sign() {
        let instructions = vec![
            op(0, mn!("T"), Some(local(44))),
            op(2, mn!("A"), Some(local(12))),
            op(4, mn!("="), Some(local(32))),
            op(6, mn!("A"), Some(local(12))),
        ];
        // an FB's TEMP is read again with the option only; it is no `own_var`
        let source = |_: &Operand| false;
        let own = |operand: &Operand| *operand == local(12);
        assert!(reloaded_bit(&instructions, source, own));
    }

    /// A bit read again after code the decoder folded away (an index's range
    /// check, a gap in the offsets) is no debug sign: `A DBX 2.3; = #tb; L
    /// #i; ITD; ..; L L#8; *D; A #tb` for `DB15.DX[i, 5] := tb` compiles the
    /// same without the option (the mega upload's FC155).
    #[test]
    fn a_bit_read_after_a_folded_range_check_is_no_debug_sign() {
        let bit = Operand::Cell {
            area: Area::L,
            width: Width::Bit,
            offset: 0,
        };
        let own = |operand: &Operand| *operand == bit;
        let contiguous = vec![
            op(0, mn!("A"), Some(local(2))),
            op(2, mn!("="), Some(bit.clone())),
            op(4, mn!("L"), Some(local(6))),
            op(6, mn!("A"), Some(bit.clone())),
        ];
        assert!(reloaded_bit(&contiguous, |_| false, own));
        let folded = vec![
            op(0, mn!("A"), Some(local(2))),
            op(2, mn!("="), Some(bit.clone())),
            op(4, mn!("L"), Some(local(6))),
            op(40, mn!("A"), Some(bit.clone())),
        ];
        assert!(!reloaded_bit(&folded, |_| false, own));
    }

    /// The chain's first bit may be an `X` the comparison before it starts,
    /// `..; <=D; X L 16.2; = #tmpbo11; A #tmpbo11; = #outbo5` for `tmpbo11 :=
    /// (indi12 >= 0) XOR (tmpdires <= indi12); outbo5 := tmpbo11` (fz1119n503
    /// FC20344), and it may follow an IF's `JCN`, `..; = #tmpbo17; ..; A
    /// #tmpbo17; JCN A7d8` after `JCN A7d7` (fz1121s919 FC20465). A chain of
    /// `A`s after a comparison does not tell: fz1120s1351 FB20866 has `>=I; A
    /// #outbo4; = #tmpbo19; A #outbo4` compiled without the option.
    #[test]
    fn a_bit_reloaded_after_an_xor_or_an_if_jump_is_a_debug_sign() {
        let bit = |offset: u16| Operand::Cell {
            area: Area::L,
            width: Width::Bit,
            offset,
        };
        let own = |operand: &Operand| matches!(operand, Operand::Cell { .. } | Operand::Bit { .. });
        // `<=D; X L 16.2; = #tmpbo11; A #tmpbo11`
        let after_comparison = vec![
            op(0, mn!("<=D"), None),
            op(2, mn!("X"), Some(bit(2))),
            op(4, mn!("="), Some(bit(11))),
            op(6, mn!("A"), Some(bit(11))),
        ];
        assert!(reloaded_bit(&after_comparison, |_| false, own));
        // `JCN A7d7; A #outbo6; = #tmpbo17; L 1; A #tmpbo17`
        let after_jump = vec![
            op(0, mn!("JCN"), None),
            op(2, mn!("A"), Some(bit(6))),
            op(4, mn!("="), Some(bit(17))),
            op(6, mn!("L"), Some(local(4))),
            op(8, mn!("A"), Some(bit(17))),
        ];
        assert!(reloaded_bit(&after_jump, |_| false, own));
        // no option: `>=I; A #outbo4; = #tmpbo19; A #outbo4` must not fire.
        // The comparison's RLO is part of the combination, so the reload must
        // read the stored bit; here it reads the chain's source, `outbo4`.
        let unoptimized = vec![
            op(0, mn!(">=I"), None),
            op(2, mn!("A"), Some(bit(4))),
            op(4, mn!("="), Some(bit(19))),
            op(6, mn!("A"), Some(bit(4))),
        ];
        assert!(!reloaded_bit(&unoptimized, |_| false, own));
        // The same three instructions as the row above, only the reload reads
        // the stored bit. That is what the rule turns on: a comparison's RLO
        // is part of the combination, so no chain after one is a single bit
        // and the stored bit is the only one it can read. This row is the
        // arm's logic alone — no oracle block reaches it, because the operand
        // gates refuse the shape in lift222 FC3878 and FC3879 first.
        let stored = vec![
            op(0, mn!(">I"), None),
            op(2, mn!("A"), Some(bit(4))),
            op(4, mn!("="), Some(bit(19))),
            op(6, mn!("A"), Some(bit(19))),
        ];
        assert!(reloaded_bit(&stored, |_| false, own));
    }
}

#[cfg(test)]
mod opn_tests {
    use super::*;

    use crate::checks::debug::test_support::*;
    use sclbench_mc7::mn;
    use sclbench_mc7::{Area, Width};

    /// The `OPN DB` a store's block needs opens the DB register and touches
    /// neither the RLO nor an accumulator, so the statement before it still
    /// starts the chain: `T #statre14; OPN DB 20000; A DBX 0.0; A DBX 0.0;
    /// NOT; = #outbo6; A #outbo6; JCN` for `outbo6 := NOT (DB20000.gbool &
    /// DB20000.gbool); IF outbo6 THEN RETURN` (oracle fz1122s1431 FB20272,
    /// compiled with the option; without it the `A #outbo6` is gone).
    #[test]
    fn an_opn_open_before_the_chain_is_no_statement_start() {
        let bit = |byte: u16| Operand::Cell {
            area: Area::L,
            width: Width::Bit,
            offset: byte,
        };
        let dbx = {
            let mut operand = bit(0);
            if let Operand::Cell { area, .. } = &mut operand {
                *area = Area::Db;
            }
            operand
        };
        let own = |operand: &Operand| matches!(operand, Operand::Cell { .. } | Operand::Bit { .. });
        let instructions = vec![
            op(0, mn!("T"), Some(local(6))),
            op(
                2,
                mn!("OPN"),
                Some(Operand::Block {
                    kind: sclbench_mc7::BlockKind::Db,
                    number: 20000,
                }),
            ),
            op(4, mn!("A"), Some(dbx.clone())),
            op(6, mn!("A"), Some(dbx.clone())),
            op(8, mn!("NOT"), None),
            op(10, mn!("="), Some(bit(6))),
            op(12, mn!("A"), Some(bit(6))),
            op(14, mn!("JCN"), None),
        ];
        assert!(reloaded_bit(&instructions, |_| false, own));
    }

    /// A constant assigned and the bit read again at once, `CLR; = L 0.3; A
    /// L 0.3; = #done` (oracle lblk1204c FC37009).
    #[test]
    fn a_bit_read_again_after_a_constant_is_a_debug_sign() {
        let bit = Operand::Cell {
            area: Area::L,
            width: Width::Bit,
            offset: 3,
        };
        let own = |operand: &Operand| *operand == bit;
        let code = vec![
            op(0, mn!("CLR"), None),
            op(2, mn!("="), Some(bit.clone())),
            op(4, mn!("A"), Some(bit.clone())),
            op(6, mn!("="), Some(local(8))),
        ];
        assert!(reloaded_bit(&code, |_| false, own));
        assert!(!reloaded_bit(&code[..2], |_| false, own));
    }
}
