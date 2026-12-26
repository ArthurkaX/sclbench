//! The error exits Scl_SetOKFlag adds, `c: CLR; = flag`, and the checks
//! that jump to them: overflows, narrowings, shift counts.

use super::{constant, is, jumps_to};
use sclbench_mc7::{Constant, Instr, Mnemonic, Operand, mn};

/// An error exit and the checks that go to it.
pub(super) struct ErrorExit {
    /// The indices they take.
    pub(super) dropped: Vec<usize>,
    /// The offset of a `RND` whose overflow goes to a narrowing's exit.
    pub(super) real_to_int: Option<usize>,
    /// The offset of a narrowing's `TAK` when no `RND` goes there.
    pub(super) narrowed: Option<usize>,
    /// The offset of the `TAK` of a check masking a DINT or DWORD to the
    /// WORD it narrows to ([`WORD_MASK`]).
    pub(super) worded: Option<usize>,
    /// The offset of the instruction after a TIME_OF_DAY range check's
    /// exit ([`TOD_BOUND`]).
    pub(super) day_time: Option<usize>,
}

/// The error exit `c: CLR; = flag` at `exit` and the checks that jump to
/// it: entered by a jump only after `JU b`, or by falling out of a
/// narrowing check.
pub(super) fn error_exit(instructions: &[Instr], exit: usize, flag: &Operand) -> Option<ErrorExit> {
    let [clear, assign, after, ..] = instructions.get(exit..)? else {
        return None;
    };
    if !is(clear, mn!("CLR")) || !is(assign, mn!("=")) || assign.operand() != Some(flag) {
        return None;
    }
    let mut dropped = vec![exit, exit + 1];
    let mut worded = None;
    let mut day_time = None;
    let narrows = exit
        .checked_sub(NARROWING.len())
        .filter(|&start| narrowing(&instructions[start..exit], after));
    let start = match narrows {
        Some(start) => {
            if !is(after, mn!("TAK")) {
                return None;
            }
            dropped.extend(start..exit);
            dropped.push(exit + 2);
            start
        }
        None if let Some(start) = exit
            .checked_sub(BOOL_LEN)
            .filter(|&start| bool_check(&instructions[start..exit], after)) =>
        {
            dropped.extend(start..exit);
            dropped.push(exit + 2);
            start
        }
        None if let Some(start) = exit
            .checked_sub(MASKED_LEN)
            .filter(|&start| masked(&instructions[start..exit], after)) =>
        {
            if constant(&instructions[start + 1]) == Some(&Constant::Dword(WORD_MASK)) {
                worded = Some(instructions[start + 2].offset);
            }
            dropped.extend(start..exit);
            start
        }
        // A range check, its upper bound's `JC b` the instruction before
        // the exit and `b` the one after it.
        None if let Some(start) = exit.checked_sub(RANGE_LEN + 1).filter(|&start| {
            let skip = &instructions[exit - 1];
            is(skip, mn!("JC"))
                && jumps_to(skip, after)
                && range_check(&instructions[start..exit - 1], clear)
        }) =>
        {
            day_time = Some(after.offset);
            dropped.extend(start..exit + 2);
            start
        }
        None => {
            let skip = &instructions[exit - 1];
            if !is(skip, mn!("JU")) || !jumps_to(skip, after) {
                return None;
            }
            dropped.push(exit - 1);
            exit - 1
        }
    };
    let mut real_to_int = None;
    for (index, jump) in instructions[..start].iter().enumerate() {
        if jumps_to(jump, clear) {
            dropped.extend(entry(instructions, index)?);
            let round = index.checked_sub(1).map(|before| &instructions[before]);
            if let Some(round) = round
                .filter(|round| narrows.is_some() && is(round, mn!("RND")) && is(jump, mn!("JO")))
            {
                real_to_int = Some(round.offset);
            }
        }
    }
    let narrowed = narrows
        .filter(|_| real_to_int.is_none())
        .map(|_| after.offset);
    Some(ErrorExit {
        dropped,
        real_to_int,
        narrowed,
        worded,
        day_time,
    })
}

/// `PUSH; AD DW#16#FFFF8000; JZ b; XOD DW#16#FFFF8000; JZ b`, `b` the
/// instruction after the error exit.
const NARROWING: [Mnemonic; 5] = [mn!("PUSH"), mn!("AD"), mn!("JZ"), mn!("XOD"), mn!("JZ")];
const INT_RANGE: u32 = 0xFFFF_8000;

fn narrowing(window: &[Instr], after: &Instr) -> bool {
    let shape = window
        .iter()
        .zip(NARROWING)
        .all(|(instruction, mnemonic)| is(instruction, mnemonic));
    let masks = [&window[1], &window[3]]
        .iter()
        .all(|mask| constant(mask) == Some(&Constant::Dword(INT_RANGE)));
    shape && masks && jumps_to(&window[2], after) && jumps_to(&window[4], after)
}

/// A narrowing to BYTE, CHAR or WORD, `PUSH; AW W#16#FF00; TAK; JZ b`
/// before the error exit, `b` the instruction after it, which the code
/// without the option starts with: `L #i; PUSH; AW W#16#FF00; TAK; JZ b;
/// CLR; = L 0.1; b: AW W#16#FF` where it is `L #i; AW W#16#FF` (oracle
/// lift490 FC11360-FC11373, FC11380; INT_TO_WORD and WORD_TO_INT check
/// nothing, FC11376, FC11378).
const MASKED_LEN: usize = 4;

/// Scl_SetOKFlag's check of BYTE_TO_BOOL, WORD_TO_BOOL and DWORD_TO_BOOL,
/// `PUSH; AW W#16#FFFE; JZ b; CLR; = flag; b: TAK; SRW 1`: any bit above
/// the first makes the value no BOOL, and the `TAK` after the exit is
/// the check's own (the code without the option goes `L #b; SRW 1`;
/// oracle lblk1204c FC37000-FC37002, FC37014-FC37016).
const BOOL_LEN: usize = 3;

fn bool_check(window: &[Instr], after: &Instr) -> bool {
    let [push, mask, jump] = window else {
        return false;
    };
    let mask = matches!(
        (mask.mnemonic(), constant(mask)),
        (Some(mn!("AW")), Some(Constant::Word(0xFFFE)))
            | (Some(mn!("AD")), Some(Constant::Dword(0xFFFF_FFFE)))
    );
    is(push, mn!("PUSH"))
        && mask
        && is(jump, mn!("JZ"))
        && jumps_to(jump, after)
        && is(after, mn!("TAK"))
}

/// The mask of DINT_TO_WORD and DWORD_TO_WORD, which leave the value as it
/// is: `L #dv; PUSH; AD DW#16#FFFF0000; TAK; JZ b; ..; b: T #outi` for
/// `outi := WORD_TO_INT(DINT_TO_WORD(dv))`, where `DINT_TO_INT(dv)` checks
/// the range, and `DINT_TO_BYTE(dv)` masks with `DW#16#FFFFFF00` (oracle
/// lift669b FC14322-FC14339).
const WORD_MASK: u32 = 0xFFFF_0000;

fn masked(window: &[Instr], after: &Instr) -> bool {
    let [push, mask, swap, jump] = window else {
        return false;
    };
    let mask = matches!(
        (mask.mnemonic(), constant(mask)),
        (Some(mn!("AW")), Some(Constant::Word(0xFF00)))
            | (
                Some(mn!("AD")),
                Some(Constant::Dword(0xFFFF_FF00 | WORD_MASK))
            )
    );
    is(push, mn!("PUSH"))
        && mask
        && is(swap, mn!("TAK"))
        && is(jump, mn!("JZ"))
        && jumps_to(jump, after)
}

/// The check whose jump into an error exit is at `jump`: an overflow's
/// `JO`, or a shift count's `L DW#16#0; <I; JC c; TAK`, with a rotation's
/// `LAR1; TAK` before it and `TAR1` after it.
fn entry(instructions: &[Instr], jump: usize) -> Option<Vec<usize>> {
    let at = &instructions[jump];
    if is(at, mn!("JO")) {
        return Some(vec![jump]);
    }
    // A range check's lower bound: the sign flip it compares the value
    // against, `PUSH; AD DW#16#80000000; TAK; JP c`.
    if is(at, mn!("JP")) {
        let start = jump.checked_sub(3)?;
        let [push, add, swap, ..] = instructions.get(start..)? else {
            return None;
        };
        let flip = is(push, mn!("PUSH"))
            && is(add, mn!("AD"))
            && constant(add) == Some(&Constant::Dword(SIGN_FLIP))
            && is(swap, mn!("TAK"));
        return flip.then(|| (start..start + 4).collect());
    }
    let start = jump.checked_sub(2)?;
    let [zero, less, _, swap, ..] = instructions.get(start..)? else {
        return None;
    };
    let count = is(zero, mn!("L"))
        && constant(zero) == Some(&Constant::Dword(0))
        && is(less, mn!("<I"))
        && is(at, mn!("JC"))
        && is(swap, mn!("TAK"));
    if !count {
        return None;
    }
    let mut dropped = (start..start + 4).collect::<Vec<_>>();
    if let (Some(load), Some(before), Some(back), Some(rotate)) = (
        start.checked_sub(2).map(|index| &instructions[index]),
        start.checked_sub(1).map(|index| &instructions[index]),
        instructions.get(start + 4),
        instructions.get(start + 5),
    ) && is(load, mn!("LAR1"))
        && is(before, mn!("TAK"))
        && is(back, mn!("TAR1"))
        && ROTATIONS.iter().any(|&mnemonic| is(rotate, mnemonic))
    {
        dropped.extend([start - 2, start - 1, start + 4]);
    }
    Some(dropped)
}

/// Scl_SetOKFlag's range check in front of a conversion to a bounded
/// value, `PUSH; AD DW#16#80000000; TAK; JP c; L DW#16#5265BFF; <=D; TAK;
/// JC b` for `DINT_TO_TOD(x)`: the sign bit flipped makes a negative value
/// jump to the error exit `c`, and the upper bound is the constant SCL
/// compares against, `b` the instruction after the exit (oracle lift678
/// FC14813, whose `Scl_SetOKFlag:='n'` twin FC14812 has neither the check
/// nor the copies it leaves).
const RANGE_LEN: usize = 7;
const SIGN_FLIP: u32 = 0x8000_0000;

/// The last millisecond of a day, the upper bound of DINT_TO_TOD's check
/// and the only one the oracle runs show (lift678 FC14813, lift808
/// FC25120-FC25122, pr1123u FC23666-FC23700). The check names the
/// conversion where nothing else does: `DINT_TO_TOD(a) = DINT_TO_TOD(b)`
/// compares the two DINTs as they are (lift808 FC25120).
const TOD_BOUND: u32 = 0x0526_5BFF;

fn range_check(window: &[Instr], clear: &Instr) -> bool {
    let [push, add, swap, jump, bound, less, taken] = window else {
        return false;
    };
    is(push, mn!("PUSH"))
        && is(add, mn!("AD"))
        && constant(add) == Some(&Constant::Dword(SIGN_FLIP))
        && is(swap, mn!("TAK"))
        && is(jump, mn!("JP"))
        && jumps_to(jump, clear)
        && is(bound, mn!("L"))
        && constant(bound) == Some(&Constant::Dword(TOD_BOUND))
        && is(less, mn!("<=D"))
        && is(taken, mn!("TAK"))
}

/// The rotations by a count in ACCU2 (lift141b FC 3533, `ROL` of a
/// DWORD), and the DWORD right shift by a count computed before its
/// operand, which goes through AR1 too (mega11 FC91: `part := SHR(IN := d,
/// N := (3 - idx) * 8)` is `LAR1; TAK; L DW#16#0; <I; JC c; TAK; TAR1;
/// SRD`).
const ROTATIONS: [Mnemonic; 3] = [mn!("RLD"), mn!("RRD"), mn!("SRD")];
