//! Copies of the OK flag inside an expression that conversions without
//! code own and nothing else tells: only their number and place show the
//! functions the source wrote.

use super::{Copy, constant, is, local_offset};
use crate::machine::CodelessCopy;
use sclbench_mc7::{Constant, Instr, Mnemonic, Operand, mn};
use std::collections::BTreeMap;

/// The operations whose two operands may each be converted once: a sum,
/// a difference or a comparison of DINTs (TIMEs) or INTs (WORDs).
const PAIRED: [Mnemonic; 16] = [
    mn!("+D"),
    mn!("-D"),
    mn!("==D"),
    mn!("<>D"),
    mn!(">D"),
    mn!("<D"),
    mn!(">=D"),
    mn!("<=D"),
    mn!("+I"),
    mn!("-I"),
    mn!("==I"),
    mn!("<>I"),
    mn!(">I"),
    mn!("<I"),
    mn!(">=I"),
    mn!("<=I"),
];

/// The values with no copy of their own that a round trip's two copies
/// may follow, besides a variable: a sum, a product, a negation. A
/// function with code copies for itself first, TRUNC after its overflow
/// exit, `TRUNC; TAK; T LD 2; TAK; JO ..; CLR; A L 0.1; SAVE; L LD 2; TAK;
/// -D` for `TIME_TO_DINT(DINT_TO_TIME(kx)) - TRUNC(ks)` (oracle cc1125a
/// FC26155), as does a widening (`ITD`, `DTR`). A REAL operation has no
/// copy of its own either, `/R; JO ..; CLR; A L 22.1; SAVE; SAVE; L #b;
/// -R` for `DWORD_TO_REAL(REAL_TO_DWORD(a / 1.5)) - b` (the pairwise
/// fuzzer, fz1125s1601 FC21009).
const ROUND_TRIPPED: [Mnemonic; 15] = [
    mn!("+I"),
    mn!("-I"),
    mn!("*I"),
    mn!("/I"),
    mn!("+D"),
    mn!("-D"),
    mn!("*D"),
    mn!("/D"),
    mn!("MOD"),
    mn!("NEGI"),
    mn!("NEGD"),
    mn!("+R"),
    mn!("-R"),
    mn!("*R"),
    mn!("/R"),
];

/// The instructions an operand of a pair may be computed with: loads, a
/// DB opened, sums, products, negations, and their overflow exits, `JO a;
/// JU b; a: CLR; = L 0.1`, and `PUSH` making a value both operands, `L #b;
/// TAK; T LD 14; TAK; PUSH; +D` for `DINT_TO_TIME(a + a) <> DINT_TO_TIME(b +
/// b)` (the pairwise fuzzer, fz1125s1601 FC21101). A function with code
/// copies the flag itself.
const PAIR_CODE: [Mnemonic; 18] = [
    mn!("L"),
    mn!("PUSH"),
    mn!("OPN"),
    mn!("+I"),
    mn!("-I"),
    mn!("*I"),
    mn!("/I"),
    mn!("+D"),
    mn!("-D"),
    mn!("*D"),
    mn!("/D"),
    mn!("MOD"),
    mn!("NEGI"),
    mn!("NEGD"),
    mn!("JO"),
    mn!("JU"),
    mn!("CLR"),
    mn!("="),
];

/// The indexes of the copies that come in pairs, one after each operand of
/// a sum, difference or comparison whose right operand spills the left
/// one: `L #kx; SAVE; L #ky; TAK; T LD 2; TAK; L L#1000; *D; ..; CLR; A L
/// 0.1; SAVE; L LD 2; TAK; <D` for `DINT_TO_TIME(kx) < DINT_TO_TIME(ky *
/// 1000)` (oracle cc1125a FC26143, FC26148, FC26151), `L #ky; NEGD; TAK;
/// T LD 2; TAK` for `-ky` (FC26178, FC26183, FC26188, FC26191), `L
/// #kb; TAK; T LW 2; TAK; L 7; *I` for `INT_TO_WORD(ka) <>
/// INT_TO_WORD(kb * 7)` (FC26201, FC26206). The right one's copy comes
/// right before the reload of the left, which only the right one's
/// conversion leaves there; a left operand two copies follow is a round
/// trip ([`round_trip`]), not one of a pair.
pub(super) fn converted_pairs(
    instructions: &[Instr],
    flag: &Operand,
    copies: &[Copy],
) -> BTreeMap<usize, CodelessCopy> {
    let mut paired = BTreeMap::new();
    let beside = |paired: &mut BTreeMap<usize, CodelessCopy>, left: usize, right: usize| {
        paired.insert(left, CodelessCopy::Beside);
        paired.insert(right, CodelessCopy::Beside);
    };
    for right in 1..copies.len() {
        if pair(instructions, flag, &copies[right - 1], &copies[right])
            || loaded_between(instructions, flag, &copies[right - 1], &copies[right])
                == Some(Loaded::Plain)
        {
            beside(&mut paired, right - 1, right);
            continue;
        }
        if right < 2 {
            continue;
        }
        // the copy between is ROUND's, TRUNC's or INT_TO_DINT's own, or that
        // of a conversion without code inside the right one's, there to the
        // other type of its width
        match loaded_between(instructions, flag, &copies[right - 2], &copies[right]) {
            Some(Loaded::Converted) => {
                beside(&mut paired, right - 2, right);
                paired.insert(right - 1, CodelessCopy::There);
            }
            Some(Loaded::Widened) => beside(&mut paired, right - 2, right),
            _ if pair(instructions, flag, &copies[right - 2], &copies[right]) => {
                beside(&mut paired, right - 2, right)
            }
            _ => {}
        }
    }
    paired
}

fn pair(instructions: &[Instr], flag: &Operand, left: &Copy, right: &Copy) -> bool {
    // a sum takes the reloaded left one as it comes, `SAVE; SAVE; L LD 32;
    // +D` for `DINT_TO_TIME(kx) + DINT_TO_TIME(ABS(ky))` (oracle ord1126a
    // FC27386)
    let (reload, operation) = match instructions.get(right.save + 1..right.save + 4) {
        Some([reload, swap, operation]) if is(swap, mn!("TAK")) => (reload, operation),
        _ => match instructions.get(right.save + 1..right.save + 3) {
            Some([reload, sum]) if is(sum, mn!("+D")) || is(sum, mn!("+I")) => (reload, sum),
            _ => return false,
        },
    };
    if !is(reload, mn!("L"))
        || local_offset(reload).is_none()
        || !PAIRED.iter().any(|&op| is(operation, op))
        || !left_single(instructions, flag, left)
    {
        return false;
    }
    let (end, rounded) = match single(instructions, flag, right) {
        true => (right.start, false),
        false => match rounded_own(instructions, flag, right) {
            Some(own) => (own, true),
            None => return false,
        },
    };
    if end <= left.save {
        return false;
    }
    // The left one held where the right one's first load pushed it,
    // `TAK; T LD 2; TAK`, and read back from there.
    let spill = (left.save + 2..right.start).find(|&at| {
        is(&instructions[at], mn!("T"))
            && instructions[at].operand() == reload.operand()
            && is(&instructions[at - 1], mn!("TAK"))
            && instructions
                .get(at + 1)
                .is_some_and(|next| is(next, mn!("TAK")))
    });
    let Some(spill) = spill else {
        return false;
    };
    // The right one's code around the spill, its first load right after
    // the left one's copy, `L #ky; NEGD; TAK; T LD 2; TAK` (oracle cc1125a
    // FC26178).
    let code = |at: &Instr| PAIR_CODE.iter().any(|&m| is(at, m));
    let right_code = &instructions[left.save + 1..spill - 1];
    is(&instructions[left.save + 1], mn!("L"))
        && left.save + 2 < spill
        && match rounded {
            false => right_code.iter().all(code) && instructions[spill + 2..end].iter().all(code),
            true => match right_code {
                [load, round] => {
                    is(load, mn!("L"))
                        && (is(round, mn!("RND")) || is(round, mn!("TRUNC")))
                        && instructions[spill + 2..end].iter().all(code)
                }
                _ => right_code.iter().all(code) && absolute(&instructions[spill + 2..end], code),
            },
        }
}

/// Whether ABS ends the right operand's code, its own copy after it: `L
/// #kx; SAVE; L #ky; TAK; T LD 32; TAK; L DW#16#0; >=D; TAK; JC b; NEGD;
/// JO a; JU b; a: CLR; = L 30.1; b: CLR; A L 30.1; SAVE; SAVE; L LD 32;
/// TAK; <D` for `DINT_TO_TIME(kx) < DINT_TO_TIME(ABS(ky))`, `>=I` and
/// `NEGI` for INT_TO_WORD's (oracle ord1126a FC27126, FC27378, FC27382).
fn absolute(right_code: &[Instr], code: impl Fn(&Instr) -> bool) -> bool {
    let Some(at) = right_code.len().checked_sub(9) else {
        return false;
    };
    let (before, tail) = right_code.split_at(at);
    let [zero, test, swap, jump, negate, over, past, clear, exit] = tail else {
        return false;
    };
    let (word, double) = (
        is(test, mn!(">=I")) && is(negate, mn!("NEGI")),
        is(test, mn!(">=D")) && is(negate, mn!("NEGD")),
    );
    before.iter().all(code)
        && is(zero, mn!("L"))
        && (word || double)
        && is(swap, mn!("TAK"))
        && is(jump, mn!("JC"))
        && is(over, mn!("JO"))
        && is(past, mn!("JU"))
        && is(clear, mn!("CLR"))
        && is(exit, mn!("="))
}

/// Whether the right operand of a pair is a variable loaded between the two
/// copies, the operation right after its own: no spill, `MOD; JO ..; CLR; A
/// L 40.1; SAVE; L #b; SAVE; >D` for `DINT_TO_TIME(a MOD DINT#3) >
/// DINT_TO_TIME(b)` (the pairwise fuzzer, fz1125s1601 FC20280, FC20590,
/// FC20975, FB21184).
fn loaded_between(
    instructions: &[Instr],
    flag: &Operand,
    left: &Copy,
    right: &Copy,
) -> Option<Loaded> {
    // Scl_CreateDebugInfo marks the right operand a conversion's argument
    // with `TAK; TAK` before the operation
    let marked = instructions
        .get(right.save + 1..right.save + 3)
        .is_some_and(|swaps| swaps.iter().all(|swap| is(swap, mn!("TAK"))));
    let operation = instructions.get(right.save + 1 + 2 * usize::from(marked))?;
    // INT_TO_DINT copies for itself first, `L #i; ITD; SAVE; SAVE; >=D` for
    // `DINT_TO_TIME(-a) >= DINT_TO_TIME(INT_TO_DINT(i))` (FB20969, FC20298),
    // and so a conversion without code inside the right one's, `L #t; SAVE;
    // SAVE; TAK; TAK; >=D` for `DINT_TO_TIME(a MOD b) >=
    // DINT_TO_TIME(TIME_TO_DINT(t))` (FB20306)
    let inner = right.start == right.save
        && right.start >= 2
        && is(&instructions[right.start - 1], mn!("SAVE"));
    let widened = inner && is(&instructions[right.start - 2], mn!("ITD"));
    let converted = inner && is(&instructions[right.start - 2], mn!("L"));
    let (end, loaded) = match (widened, converted) {
        (true, _) => (right.start - 2, Loaded::Widened),
        (_, true) => (right.start - 1, Loaded::Converted),
        _ => (right.start, Loaded::Plain),
    };
    if end <= left.save {
        return None;
    }
    let operand = match &instructions[left.save + 1..end] {
        [load] => load,
        [open, load] if is(open, mn!("OPN")) => load,
        _ => return None,
    };
    let holds = is(operand, mn!("L"))
        && constant(operand).is_none()
        && PAIRED.iter().any(|&op| is(operation, op))
        && (loaded != Loaded::Plain || single(instructions, flag, right))
        && left_single(instructions, flag, left)
        && value_before(instructions, flag, left.start)
            .is_some_and(|value| ROUND_TRIPPED.iter().any(|&op| is(value, op)));
    holds.then_some(loaded)
}

/// How the right operand [`loaded_between`] two copies is loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Loaded {
    /// A variable alone.
    Plain,
    /// A variable INT_TO_DINT widens, with its own copy.
    Widened,
    /// A variable a conversion without code converts first, with its copy.
    Converted,
}

/// Where the copy of ROUND or TRUNC itself starts when `right` is the second
/// of two right after it: the right operand of a pair converted, `L #r; RND;
/// TAK; T LD 46; TAK; JO ..; CLR; A L 44.1; SAVE; SAVE; L LD 46; ==D` for
/// `DINT_TO_DWORD(a * DINT#5) = DINT_TO_DWORD(ROUND(r))`, `L #r; TRUNC; ..;
/// SAVE; SAVE; L LD 30; <D` for `DINT_TO_TIME(a MOD b) < DINT_TO_TIME(TRUNC(r))`
/// (the pairwise fuzzer, fz1125s1601 FC20025, FC20100).
fn rounded_own(instructions: &[Instr], flag: &Operand, right: &Copy) -> Option<usize> {
    if right.start != right.save {
        return None;
    }
    let before = right.start.checked_sub(1)?;
    if !is(&instructions[before], mn!("SAVE")) {
        return None;
    }
    let own = chain_start(instructions, flag, before);
    let unique = own
        .checked_sub(1)
        .is_some_and(|at| !is(&instructions[at], mn!("SAVE")));
    unique.then_some(own)
}

/// Whether the left operand's copy is a conversion's: the only one after
/// its value, or the second after ROUND's or TRUNC's own, `RND; JO ..;
/// CLR; A L 24.1; SAVE; SAVE; L #b; TAK; T LD 26; TAK` for
/// `DINT_TO_TIME(ROUND(r)) = DINT_TO_TIME(b - c)` (the pairwise fuzzer,
/// fz1125s1601 FB20175), or INT_TO_DINT's, `ITD; A L 24.1; SAVE; SAVE; L
/// L#70000; TAK; T LD 26; TAK` for `DINT_TO_TIME(INT_TO_DINT(i)) >=
/// DINT_TO_TIME(DINT#70000 / d)` (FB20769).
fn left_single(instructions: &[Instr], flag: &Operand, left: &Copy) -> bool {
    if !single(instructions, flag, left) {
        let Some(before) = left.start.checked_sub(1) else {
            return false;
        };
        let start = chain_start(instructions, flag, before);
        return left.start == left.save
            && !start
                .checked_sub(1)
                .is_some_and(|at| is(&instructions[at], mn!("SAVE")))
            && rounded_before(instructions, flag, start);
    }
    !rounded_before(instructions, flag, left.start)
}

/// The first instruction of the copy whose `SAVE` is at `save`: `CLR; A
/// flag; SAVE`, `A flag; SAVE` or a lone `SAVE`.
fn chain_start(instructions: &[Instr], flag: &Operand, save: usize) -> usize {
    let mut start = save;
    if start > 0
        && is(&instructions[start - 1], mn!("A"))
        && instructions[start - 1].operand() == Some(flag)
    {
        start -= 1;
        if start > 0 && is(&instructions[start - 1], mn!("CLR")) {
            start -= 1;
        }
    }
    start
}

/// Whether ROUND, TRUNC or INT_TO_DINT, functions with code that copy the
/// flag for themselves, come right before the copy starting at `start`,
/// with ROUND's or TRUNC's overflow exit.
fn rounded_before(instructions: &[Instr], flag: &Operand, start: usize) -> bool {
    let Some(at) = value_at(instructions, flag, start) else {
        return false;
    };
    let value = &instructions[at];
    // ABS negates only a negative value, `L #i; L W#16#0; >=I; TAK; JC b;
    // NEGI; JO a; JU b; a: CLR; = L 26.1; b: CLR; A L 26.1; SAVE; SAVE` for
    // `INT_TO_WORD(ABS(i)) = ..` (the pairwise fuzzer, fz1125s1601 FB21035),
    // where a negation alone has no jump before it
    let absolute = is(value, mn!("NEGI"))
        && at
            .checked_sub(1)
            .is_some_and(|jump| is(&instructions[jump], mn!("JC")));
    absolute
        || [mn!("RND"), mn!("TRUNC"), mn!("ITD")]
            .into_iter()
            .any(|own| is(value, own))
}

/// The instruction computing the value the copy starting at `start`
/// follows, past its overflow exit `JO a; JU b; a: CLR; = L 0.1`.
fn value_before<'a>(instructions: &'a [Instr], flag: &Operand, start: usize) -> Option<&'a Instr> {
    instructions.get(value_at(instructions, flag, start)?)
}

/// The index of [`value_before`]'s instruction.
fn value_at(instructions: &[Instr], flag: &Operand, start: usize) -> Option<usize> {
    let mut at = start;
    let exit = at >= 4
        && is(&instructions[at - 1], mn!("="))
        && instructions[at - 1].operand() == Some(flag)
        && is(&instructions[at - 2], mn!("CLR"))
        && is(&instructions[at - 3], mn!("JU"))
        && is(&instructions[at - 4], mn!("JO"));
    if exit {
        at -= 4;
    }
    at.checked_sub(1)
}

/// Whether the copy is the only one of its chain.
fn single(instructions: &[Instr], flag: &Operand, copy: &Copy) -> bool {
    let before = copy.start.checked_sub(1).map(|at| &instructions[at]);
    let after = instructions.get(copy.save + 1);
    !before.is_some_and(|at| is(at, mn!("SAVE")))
        && !after
            .is_some_and(|at| is(at, mn!("SAVE")) || is(at, mn!("A")) && at.operand() == Some(flag))
}

/// The index of the first copy's first instruction where `copy` is the
/// second of exactly two right after the value at `value` and the other
/// operand's load follows: a conversion without code there and back,
/// `L #kx; SAVE; SAVE; L #ky; TAK; T LD 2; TAK; L L#1000; *D; ..; -D` for
/// `TIME_TO_DINT(DINT_TO_TIME(kx)) - ky * 1000` (oracle cc1125a FC26135,
/// FC26136), `*D; ..; CLR; A L 38.1; SAVE; SAVE; L #b; -D` for
/// `DWORD_TO_DINT(DINT_TO_DWORD(DINT#70000 * a)) - b` (the pairwise
/// fuzzer, fz1125s1601 FC20013). A constant loaded next may own the second
/// copy as its fold (lift532 FC13057), and a third copy is no round trip.
pub(super) fn round_trip(
    instructions: &[Instr],
    flag: &Operand,
    copy: &Copy,
    value: usize,
) -> Option<usize> {
    if copy.start != copy.save {
        return None;
    }
    let save = copy.start.checked_sub(1)?;
    if !is(&instructions[save], mn!("SAVE")) {
        return None;
    }
    let first = chain_start(instructions, flag, save);
    if first == 0 || is(&instructions[first - 1], mn!("SAVE")) {
        return None;
    }
    let next = instructions.get(copy.save + 1)?;
    let at = &instructions[value];
    if dated(instructions, flag, first) {
        return dint_operand(instructions, copy.save + 1).then_some(first);
    }
    let tripped =
        is(at, mn!("L")) && constant(at).is_none() || ROUND_TRIPPED.iter().any(|&op| is(at, op));
    // a DB operand opens its DB first, `SAVE; SAVE; OPN DB 1; L DBD 8`
    // (fz1125s1601 FC20279, FC21595)
    let next = match is(next, mn!("OPN")) {
        true => instructions.get(copy.save + 2)?,
        false => next,
    };
    let operand = is(next, mn!("L")) && constant(next).is_none()
        || constant_holds_left(instructions, copy.save + 1);
    (operand && tripped).then_some(first)
}

/// Whether a DINT or INT literal at `at` starts a composite right operand that
/// holds the left one, `L L#70000; TAK; T LD 22; TAK; L #b; /D; ..; L LD
/// 22; +D`: no fold of a function of it is left beside an operation the
/// right operand's own code ends, so two copies before it, after a value
/// with none of its own, are the left one's round trip, as before a
/// variable: `L #a; CLR; A L 20.1; SAVE; SAVE; L L#70000; TAK; T LD 22;
/// ..` for `TIME_TO_DINT(DINT_TO_TIME(a)) + DINT#70000 / b` (the pairwise
/// fuzzer, fz1125s1601 FC20146, FB21490), `L LW [AR1,P#20.0]; CLR; A L
/// 32.1; SAVE; SAVE; L 100; TAK; T LW 34; TAK; L #b; /I` for
/// `WORD_TO_INT(INT_TO_WORD(arr[i])) + (100 / b)` (FC20241, FC20424,
/// FB21321), where `DINT_TO_INT(100)` copies once. A right operand converted too
/// copies once more before the reload ([`converted_pairs`]).
pub(super) fn constant_holds_left(instructions: &[Instr], at: usize) -> bool {
    let Some([load, swap, spill, back]) = instructions.get(at..at + 4) else {
        return false;
    };
    is(load, mn!("L"))
        && matches!(constant(load), Some(Constant::Dint(_) | Constant::Int(_)))
        && is(swap, mn!("TAK"))
        && is(spill, mn!("T"))
        && local_offset(spill).is_some()
        && is(back, mn!("TAK"))
}

/// Whether DINT_TO_WORD's mask and its error exit, `PUSH; AD
/// DW#16#FFFF0000; TAK; JZ b; CLR; = flag`, end right before `first`: the
/// copy there is the masking conversion's own, whatever function's value it
/// masks, and a second copy after it before a DINT operand is DATE_TO_DINT's
/// (WORD_TO_DINT would mask the word again), `TRUNC; ..; CLR; A L 24.1;
/// SAVE; PUSH; AD DW#16#FFFF0000; ..; CLR; A L 24.1; SAVE; SAVE; L DB1.DBD
/// 4; -D` for `DATE_TO_DINT(DINT_TO_DATE(TRUNC(r))) - DB1.d` (the pairwise
/// fuzzer, fz1125s1601 FB20527, FC20345, FB20640, FC20465, FB21283).
pub(super) fn dated(instructions: &[Instr], flag: &Operand, first: usize) -> bool {
    let Some(window) = first
        .checked_sub(6)
        .and_then(|start| instructions.get(start..first))
    else {
        return false;
    };
    let [push, mask, swap, jump, clear, assign] = window else {
        return false;
    };
    is(push, mn!("PUSH"))
        && is(mask, mn!("AD"))
        && constant(mask) == Some(&Constant::Dword(0xFFFF_0000))
        && is(swap, mn!("TAK"))
        && is(jump, mn!("JZ"))
        && is(clear, mn!("CLR"))
        && is(assign, mn!("="))
        && assign.operand() == Some(flag)
}

/// Whether the right operand's code starts at `at` with a DINT: a variable,
/// a DB's (`OPN DB 1; L DBD 4`) or a DINT literal, which no fold of a WORD
/// operation loads.
fn dint_operand(instructions: &[Instr], at: usize) -> bool {
    let at = at + usize::from(instructions.get(at).is_some_and(|i| is(i, mn!("OPN"))));
    instructions.get(at).is_some_and(|load| {
        is(load, mn!("L")) && matches!(constant(load), None | Some(Constant::Dint(_)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::found::Checks;
    use sclbench_mc7::{Area, BlockKind, InstrKind, Jump, Width};
    use std::collections::BTreeMap as Map;

    const PROLOGUE: &str = "SET\nSAVE\n= L 24.1\n";

    /// The STL of a fixture as instructions two bytes apart: `#x` a
    /// variable, `LD n`, `LW n`, `DBD n` cells, `L 24.1` the flag's bit,
    /// `L#n`, `DW#16#..`, `W#16#..`, REALs and INTs constants; a jump names
    /// a label written `NAME: ..`.
    fn assemble(stl: &str) -> Vec<Instr> {
        let lines: Vec<(Option<&str>, &str)> = stl
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| match line.split_once(": ") {
                Some((label, rest)) => (Some(label), rest),
                None => (None, line),
            })
            .collect();
        let labels: Map<&str, usize> = lines
            .iter()
            .enumerate()
            .filter_map(|(at, (label, _))| label.map(|label| (label, 2 * at)))
            .collect();
        lines
            .iter()
            .enumerate()
            .map(|(at, (_, text))| {
                let (mnemonic, operand) = text.split_once(' ').unwrap_or((text, ""));
                let mnemonic = Mnemonic::parse(mnemonic).expect("a known mnemonic");
                let operand = match labels.get(operand) {
                    Some(&target) => Some(Operand::Jump(Jump::Relative {
                        words: (target as i32 - 2 * at as i32) / 2,
                    })),
                    None => operand_of(operand),
                };
                Instr {
                    offset: 2 * at,
                    bytes: vec![0, 0],
                    label: None,
                    kind: InstrKind::Op { mnemonic, operand },
                }
            })
            .collect()
    }

    fn operand_of(text: &str) -> Option<Operand> {
        let cell = |area, width, offset: &str| Operand::Cell {
            area,
            width,
            offset: offset.parse().expect("an offset"),
        };
        let hex = |digits: &str| u32::from_str_radix(digits, 16).expect("hex digits");
        Some(match text.split_once(' ') {
            Some(("LD", at)) => cell(Area::L, Width::Dword, at),
            Some(("LW", at)) => cell(Area::L, Width::Word, at),
            Some(("DBD", at)) => cell(Area::Db, Width::Dword, at),
            Some(("DB", number)) => Operand::Block {
                kind: BlockKind::Db,
                number: number.parse().expect("a DB number"),
            },
            Some(("L", bit)) => {
                let (byte, bit) = bit.split_once('.').expect("a bit address");
                Operand::Bit {
                    area: Area::L,
                    byte: byte.parse().expect("a byte"),
                    bit: bit.parse().expect("a bit"),
                }
            }
            Some(_) => panic!("operand {text}"),
            None if text.is_empty() => return None,
            None => {
                if let Some(name) = text.strip_prefix('#') {
                    return Some(Operand::Symbol(name.to_owned()));
                }
                Operand::Const(if let Some(value) = text.strip_prefix("L#") {
                    Constant::Dint(value.parse().expect("a DINT"))
                } else if let Some(digits) = text.strip_prefix("DW#16#") {
                    Constant::Dword(hex(digits))
                } else if let Some(digits) = text.strip_prefix("W#16#") {
                    Constant::Word(hex(digits) as u16)
                } else if text.contains('e') {
                    Constant::Real(text.parse::<f32>().expect("a REAL").to_bits())
                } else {
                    Constant::Int(text.parse().expect("an INT"))
                })
            }
        })
    }

    /// Each copy a conversion without code owns, by the index of its first
    /// instruction in the fixture, the prologue `SET; SAVE; = L 24.1` before
    /// it not counted.
    fn copies(stl: &str) -> Vec<(usize, CodelessCopy)> {
        let instructions = assemble(&format!("{PROLOGUE}{stl}"));
        let flag = Operand::Bit {
            area: Area::L,
            byte: 24,
            bit: 1,
        };
        let checks = Checks::find(&instructions, &flag);
        checks
            .codeless_copies()
            .iter()
            .map(|(&offset, &kind)| (offset / 2 - 3, kind))
            .collect()
    }

    use CodelessCopy::{Back, Beside, There};

    /// The pairwise fuzzer's fz1125s1601 blocks, synthetic: their statement
    /// and its STL as the oracle compiled it, the flag in L 24.1.
    struct Row {
        case: &'static str,
        stl: &'static str,
        copies: &'static [(usize, CodelessCopy)],
    }

    const CASES: &[Row] = &[
        Row {
            case: "FB20527 `DATE_TO_DINT(DINT_TO_DATE(TRUNC(r))) - DB.d`: over DINT_TO_DATE's mask the second copy before a DINT operand is DATE_TO_DINT's",
            stl: r"
        L #inre2
        TRUNC
        JO o1
        JU p1
        o1: CLR
        = L 24.1
        p1: CLR
        A L 24.1
        SAVE
        PUSH
        AD DW#16#FFFF0000
        TAK
        JZ m
        CLR
        = L 24.1
        m: CLR
        A L 24.1
        SAVE
        SAVE
        OPN DB 20000
        L DBD 4
        -D
        JO o2
        JU p2
        o2: CLR
        = L 24.1
        p2: T #tmpdi11
            ",
            copies: &[(15, There), (18, Back)],
        },
        Row {
            case: "FC20146 `TIME_TO_DINT(DINT_TO_TIME(d)) + (DINT#70000 / t)`: a DINT literal the left operand is spilled under is no fold",
            stl: r"
        L #indi2
        CLR
        A L 24.1
        SAVE
        SAVE
        L L#70000
        TAK
        T LD 22
        TAK
        L #tmpdires
        /D
        JO o1
        JU p1
        o1: CLR
        = L 24.1
        p1: L LD 22
        +D
        JO o2
        JU p2
        o2: CLR
        = L 24.1
        p2: T #tmpdires
            ",
            copies: &[(1, There), (4, Back)],
        },
        Row {
            case: "FC20241 `WORD_TO_INT(INT_TO_WORD(a)) + (100 / b)`: an INT literal the left operand is spilled under is no fold either",
            stl: r"
        L #inin2
        CLR
        A L 24.1
        SAVE
        SAVE
        L 100
        TAK
        T LW 34
        TAK
        L #tmpinres
        /I
        JO o1
        JU p1
        o1: CLR
        = L 24.1
        p1: L LW 34
        +I
        JO o2
        JU p2
        o2: CLR
        = L 24.1
        p2: T #tmpinres
            ",
            copies: &[(1, There), (4, Back)],
        },
        Row {
            case: "FC21009 `DWORD_TO_REAL(REAL_TO_DWORD(r / 1.5)) - s`: a REAL quotient round trips",
            stl: r"
        L #tmpre12
        L 1.500000e+00
        /R
        JO o1
        JU p1
        o1: CLR
        = L 24.1
        p1: CLR
        A L 24.1
        SAVE
        SAVE
        L #inre4
        -R
        JO o2
        JU p2
        o2: CLR
        = L 24.1
        p2: T #tmpre12
            ",
            copies: &[(7, There), (10, Back)],
        },
        Row {
            case: "FC20279 `DWORD_TO_REAL(REAL_TO_DWORD(r / s)) + (DB.g - -0.5)`: the OPN of a DB operand next is no operand",
            stl: r"
        L #tmpre12
        L #inre2
        /R
        JO o1
        JU p1
        o1: CLR
        = L 24.1
        p1: CLR
        A L 24.1
        SAVE
        SAVE
        OPN DB 20000
        L DBD 8
        TAK
        T LD 46
        TAK
        L -5.000000e-01
        -R
        JO o2
        JU p2
        o2: CLR
        = L 24.1
        p2: L LD 46
        +R
        JO o3
        JU p3
        o3: CLR
        = L 24.1
        p3: T DBD 8
            ",
            copies: &[(7, There), (10, Back)],
        },
        Row {
            case: "FC20025 `DINT_TO_DWORD(d * DINT#5) = DINT_TO_DWORD(ROUND(r))`: the copy between the pair's is ROUND's own",
            stl: r"
        L #indi2
        L L#5
        *D
        JO o1
        JU p1
        o1: CLR
        = L 24.1
        p1: CLR
        A L 24.1
        SAVE
        L #inre3
        RND
        TAK
        T LD 46
        TAK
        JO o2
        JU p2
        o2: CLR
        = L 24.1
        p2: CLR
        A L 24.1
        SAVE
        SAVE
        L LD 46
        TAK
        ==D
        = #tmpbo13
            ",
            copies: &[(7, Beside), (22, Beside)],
        },
        Row {
            case: "FC20280 `DINT_TO_TIME(d MOD DINT#3) > DINT_TO_TIME(t)`: a right operand loaded between the copies, nothing spilled",
            stl: r"
        L #indi15
        L L#3
        MOD
        JO o1
        JU p1
        o1: CLR
        = L 24.1
        p1: CLR
        A L 24.1
        SAVE
        L #tmpdires
        SAVE
        >D
        = #tmpbo13
            ",
            copies: &[(7, Beside), (11, Beside)],
        },
        Row {
            case: "FB20969 `DINT_TO_TIME(-d) >= DINT_TO_TIME(INT_TO_DINT(i))`: the copy between is INT_TO_DINT's own",
            stl: r"
        L #outdi9
        NEGD
        JO o1
        JU p1
        o1: CLR
        = L 24.1
        p1: CLR
        A L 24.1
        SAVE
        L #outin14
        ITD
        SAVE
        SAVE
        >=D
        = #statbo23
            ",
            copies: &[(6, Beside), (12, Beside)],
        },
        Row {
            case: "FB20306 `DINT_TO_TIME(d MOD e) >= DINT_TO_TIME(TIME_TO_DINT(t))`: the copy between converts the right operand first",
            stl: r"
        L #statdi18
        L #tmpdires
        MOD
        JO o1
        JU p1
        o1: CLR
        = L 24.1
        p1: CLR
        A L 24.1
        SAVE
        L #inti26
        SAVE
        SAVE
        TAK
        TAK
        >=D
        = #statbo21
            ",
            copies: &[(7, Beside), (11, There), (12, Beside)],
        },
        Row {
            case: "FB20769 `DINT_TO_TIME(INT_TO_DINT(i)) >= DINT_TO_TIME(DINT#70000 / d)`: the left copy is the second after INT_TO_DINT's own",
            stl: r"
        L #tmpinres
        ITD
        A L 24.1
        SAVE
        SAVE
        L L#70000
        TAK
        T LD 26
        TAK
        L #statdi14
        /D
        JO o1
        JU p1
        o1: CLR
        = L 24.1
        p1: CLR
        A L 24.1
        SAVE
        L LD 26
        TAK
        >=D
        = #outbo5
            ",
            copies: &[(4, Beside), (15, Beside)],
        },
        Row {
            case: "FC21101 `DINT_TO_TIME(DB.g + DB.g) <> DINT_TO_TIME(t + t)`: PUSH makes a value both operands",
            stl: r"
        OPN DB 20000
        L DBD 4
        L DBD 4
        +D
        JO o1
        JU p1
        o1: CLR
        = L 24.1
        p1: CLR
        A L 24.1
        SAVE
        L #tmpdires
        TAK
        T LD 14
        TAK
        PUSH
        +D
        JO o2
        JU p2
        o2: CLR
        = L 24.1
        p2: CLR
        A L 24.1
        SAVE
        L LD 14
        TAK
        <>D
        = #outbo8
            ",
            copies: &[(8, Beside), (21, Beside)],
        },
        Row {
            case: "FB21035 `INT_TO_WORD(ABS(i)) = INT_TO_WORD(j / 3)`: the left copy is the second after ABS's own",
            stl: r"
        L #statin24
        L W#16#0
        >=I
        TAK
        JC b
        NEGI
        JO a
        JU b
        a: CLR
        = L 24.1
        b: CLR
        A L 24.1
        SAVE
        SAVE
        L #tmpin21
        TAK
        T LW 28
        TAK
        L 3
        /I
        JO o1
        JU p1
        o1: CLR
        = L 24.1
        p1: CLR
        A L 24.1
        SAVE
        L LW 28
        TAK
        ==I
        = #gbool
            ",
            copies: &[(13, Beside), (24, Beside)],
        },
    ];

    #[test]
    fn copies_tell_the_conversions_without_code() {
        let failures: Vec<String> = CASES
            .iter()
            .filter_map(|row| {
                let got = copies(row.stl);
                (got != row.copies)
                    .then(|| format!("{}: got {got:?}, want {:?}", row.case, row.copies))
            })
            .collect();
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// A REAL ABS copies the flag right after it, past the store of an RLO
    /// staged before it: the copy is ABS's and the constant loaded next is
    /// no folded function's, `.. AND ABS(den) > 0.000001` (the mega upload's
    /// FC81, which recompiled equal with the constant bare). Without the ABS
    /// the same copy before the constant is a fold, `SIN(1.0)`-like.
    #[test]
    fn the_copy_after_abs_is_its_own() {
        let flag = Operand::Bit {
            area: Area::L,
            byte: 24,
            bit: 1,
        };
        let stl = |function: &str| {
            format!(
                "{PROLOGUE}
        L #cnt
        L 2
        >=I
        L #den
        {function}
        = L 24.2
        A L 24.1
        SAVE
        L 1.000000e-06
        >R
        A L 24.2"
            )
        };
        let checks = Checks::find(&assemble(&stl("ABS")), &flag);
        assert!(checks.folded_map().is_empty(), "{:?}", checks.folded_map());
        assert!(
            checks.copied_offsets().contains(&14),
            "{:?}",
            checks.copied_offsets()
        );
        let checks = Checks::find(&assemble(&stl("NEGR")), &flag);
        assert_eq!(
            checks.folded_map().get(&22),
            Some(&1),
            "{:?}",
            checks.folded_map()
        );
    }
}
