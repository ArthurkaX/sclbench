//! A zero spilled or kept on the left of a product or a sum.
//!
//! Part of [`super`], which weighs every sign this finds.

use super::super::{constant, is, jumps_to};
use sclbench_mc7::{Constant, Instr, mn};

/// A division, the operation `kept_zero` finds a zero dividend or spilled zero
/// under, `L 0.000000e+00; TAK; T LD 44; TAK; L #tmpre15; /R` for
/// `(tmpre15 - outre10) + (0.0 / tmpre15)` (fz1121s919 FC20771; its recompiled
/// code folds the quotient away), and that `absorbed` reads as the operation
/// a zero's statement ends in (oracle lift664 FC14221-FC14222).
pub(super) fn quotient(instruction: &Instr) -> bool {
    is(instruction, mn!("/I")) || is(instruction, mn!("/D")) || is(instruction, mn!("/R"))
}

/// A quotient of a constant 0 or a word logic with the constant that
/// decides it, kept with the option, optimized or not, folded to the
/// constant without it: `L 0; L #ia; /I` for `0 / ia`, `L 0.000000e+00;
/// TAK; /R` for `0.0 / (ra + rb)` (oracle lift664 FC14221-FC14236), `L
/// W#16#0; AW` for `(wa AND wb) AND 16#0`, `L W#16#0; L LW 2; AW` for `16#0
/// AND (wa AND wb)` unoptimized, `AD` with DW#16#0 and `OW` with
/// W#16#FFFF (oracle lift663 FC14191-FC14220; the pairwise fuzzer found
/// both, seed 58's FB20021 and seed 62's FC20020).
pub(super) fn absorbed(instructions: &[Instr], zero: impl Fn(&Instr) -> bool) -> Option<usize> {
    let landed = |at: &Instr| instructions.iter().any(|jump| jumps_to(jump, at));
    // A template's mask is no source's logic: it combines with its own
    // operand, `AD DW#16#FFFF`, or after a label, `I007: L DW#16#0; I008:
    // L LW 32; AW` (lift29 FC2188, lift469 FB10806).
    let decides = |load: &Instr, operation: &Instr| {
        let bits = match constant(load) {
            Some(Constant::Word(bits)) => u32::from(*bits),
            Some(Constant::Dword(bits)) => *bits,
            _ => return false,
        };
        is(load, mn!("L"))
            && operation.operand().is_none()
            && !landed(load)
            && !landed(operation)
            && (bits == 0 && (is(operation, mn!("AW")) || is(operation, mn!("AD")))
                || bits == 0xFFFF && is(operation, mn!("OW")))
    };
    let quotient_of_zero = |window: &[Instr]| {
        let [first, second, third] = window else {
            return false;
        };
        let between = is(second, mn!("L")) || is(second, mn!("TAK"));
        zero(first) && between && quotient(third)
    };
    // A DB divisor written as its own statement has the open between the
    // zero and the load, `L 0.000000e+00; OPN DB 20000; L DB20000.DBD 8;
    // /R` for `0.0 / DB20000.greal` (the pairwise fuzzer, seed 579's
    // FB20490, whose lifted text without the option recompiled to `L
    // 0.000000e+00; T LD 36`, the quotient folded away).
    instructions
        .windows(3)
        .position(|window| {
            let [first, second, third] = window else {
                return false;
            };
            decides(first, second)
                || decides(first, third) && is(second, mn!("L")) && !landed(second)
                || quotient_of_zero(window)
        })
        .or_else(|| {
            instructions.windows(4).position(|window| {
                let [first, open, divisor, operation] = window else {
                    return false;
                };
                is(open, mn!("OPN"))
                    && zero(first)
                    && is(divisor, mn!("L"))
                    && quotient(operation)
                    && !landed(open)
            })
        })
}

/// Whether `code` starts with a DINT remainder or quotient of a constant
/// the compiler folds without the option, `L L#0; L #s; MOD` for `0 MOD s`
/// (0), `L L#1; L #s; MOD` for `1 MOD s` (1), `L L#0; L #s; /D` for `0 /
/// s`, with the divisor still in ACCU1 `L L#0; TAK; /D`, a DB member's
/// opened between; a static, a TEMP, an input or a DB member, optimized or
/// not (oracle lift634b FB1285-FB1288; folded without, lift634
/// FB1281-FC1284; the pairwise fuzzer found it).
pub(super) fn kept_dint_left(code: &[Instr]) -> bool {
    let [first, rest @ ..] = code else {
        return false;
    };
    let rest = match rest {
        [open, rest @ ..] if is(open, mn!("OPN")) => rest,
        _ => rest,
    };
    let [second, third, ..] = rest else {
        return false;
    };
    let dint = |wanted: i32| {
        is(first, mn!("L")) && matches!(constant(first), Some(Constant::Dint(v)) if *v == wanted)
    };
    let operand = is(second, mn!("L")) || is(second, mn!("TAK"));
    operand && (is(third, mn!("MOD")) && (dint(0) || dint(1)) || is(third, mn!("/D")) && dint(0))
}
