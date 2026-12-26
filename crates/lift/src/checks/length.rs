//! The length check of STRING_TO_CHAR under `Scl_SetOKFlag`: the character
//! is stored aside, then the length byte is compared with 1 into the flag,
//! `SRW 8; AW W#16#FF; T LW 4; SRD 16; AW W#16#FF; L W#16#1; ==I; A L 3.1;
//! = L 3.1; L LW 4; T #co` where the code without the option is `SRW 8; AW
//! W#16#FF; T #co` (oracle lstr1204: capacities 1, 2, 10 and 254, every
//! kind of operand, optimized or not, with and without `Scl_CreateDebugInfo`).

use super::{constant, is};
use sclbench_mc7::{Constant, Instr, Operand, mn};

/// `SRD 16; AW W#16#FF; L W#16#1; ==I; A flag; = flag`.
const CHECK: usize = 6;

/// The indices of the checks' instructions, one list per check found.
pub(super) fn length_checks(instructions: &[Instr], flag: &Operand) -> Vec<Vec<usize>> {
    let mut found = Vec::new();
    for start in 0..instructions.len().saturating_sub(CHECK) {
        if shifted_byte(&instructions[..start]) && length_one(&instructions[start..], flag) {
            found.push((start..start + CHECK).collect());
        }
    }
    found
}

/// What comes before: `SRW 8; AW W#16#FF; T LW n`, the character set aside.
fn shifted_byte(before: &[Instr]) -> bool {
    let [.., shift, mask, store] = before else {
        return false;
    };
    is(shift, mn!("SRW"))
        && constant(shift) == Some(&Constant::Int(8))
        && is(mask, mn!("AW"))
        && constant(mask) == Some(&Constant::Word(0xFF))
        && is(store, mn!("T"))
}

fn length_one(window: &[Instr], flag: &Operand) -> bool {
    let [shift, mask, one, equal, and, assign, ..] = window else {
        return false;
    };
    is(shift, mn!("SRD"))
        && constant(shift) == Some(&Constant::Int(16))
        && is(mask, mn!("AW"))
        && constant(mask) == Some(&Constant::Word(0xFF))
        && is(one, mn!("L"))
        && constant(one) == Some(&Constant::Word(1))
        && is(equal, mn!("==I"))
        && is(and, mn!("A"))
        && and.operand() == Some(flag)
        && is(assign, mn!("="))
        && assign.operand() == Some(flag)
}
