//! The steps of mnemonics without an operand to resolve, or with only a
//! jump target, a shift count or a DB number.

use crate::machine::{
    Arith, Bits, Compare, Convert, Logic, MathFn, Num, PointerBase, Shift, ShiftCount, Step, When,
};
use sclbench_mc7::{Mnemonic, Width, mn};

pub(super) fn bare(mnemonic: Mnemonic, open: Option<u16>) -> Option<Step> {
    Some(match mnemonic {
        mn!("SET") => Step::Set,
        mn!("CLR") => Step::Clr,
        mn!("SAVE") => Step::Save,
        // BEU mid-code is RETURN (lift6 FC 1861, 1867): the same end of
        // the block, with BR saved as at BE.
        mn!("BE") | mn!("BEU") => Step::End,
        mn!("TAK") => Step::Swap,
        mn!("PUSH") => Step::Push,
        mn!("NOT") => Step::Not,
        mn!("O") => Step::OrTerm,
        mn!(")") => Step::Close,
        mn!("MOD") => Step::Arith {
            op: Arith::Mod,
            ty: Num::DInt,
        },
        mn!("AW") | mn!("OW") | mn!("XOW") | mn!("AD") | mn!("OD") | mn!("XOD") => {
            let (op, width) = word_logic(mnemonic)?;
            Step::BitLogic { op, width }
        }
        // `ABS(r)` is `L #r; ABS` (oracle lift109 FC 3202).
        mn!("ABS") => Step::Abs(Num::Real),
        mn!("INVI") => Step::Invert(Width::Word),
        mn!("INVD") => Step::Invert(Width::Dword),
        mn!("ITD") => Step::Convert(Convert::IntToDInt),
        mn!("DTR") => Step::Convert(Convert::DIntToReal),
        mn!("RND") => Step::Convert(Convert::Round),
        mn!("TRUNC") => Step::Convert(Convert::Trunc),
        mn!("BTI") => Step::Convert(Convert::WordBcdToInt),
        mn!("ITB") => Step::Convert(Convert::IntToBcdWord),
        mn!("BTD") => Step::Convert(Convert::DWordBcdToDInt),
        mn!("DTB") => Step::Convert(Convert::DIntToBcdDWord),
        mn!("LAR1") => Step::LoadAr1 { spill: None },
        mn!("TAR1") => Step::TakeAr1,
        mn!("SLW") | mn!("SRW") | mn!("SLD") | mn!("SRD") | mn!("RLD") | mn!("RRD") => {
            shift(mnemonic, None)?
        }
        mn!("TAR2") => Step::Base(PointerBase::Instance),
        mn!("CDB") => Step::SwapDb { db: open },
        _ => {
            if let Some(func) = MathFn::of_mnemonic(mnemonic) {
                return Some(Step::Math(func));
            }
            if let Some(step) = numeric(mnemonic) {
                return Some(step);
            }
            let (op, negate) = open_logic(mnemonic)?;
            Step::Open { op, negate }
        }
    })
}

/// A word logic mnemonic: the operation and the width.
pub(super) fn word_logic(mnemonic: Mnemonic) -> Option<(Logic, Width)> {
    Some(match mnemonic {
        mn!("AW") => (Logic::And, Width::Word),
        mn!("OW") => (Logic::Or, Width::Word),
        mn!("XOW") => (Logic::Xor, Width::Word),
        mn!("AD") => (Logic::And, Width::Dword),
        mn!("OD") => (Logic::Or, Width::Dword),
        mn!("XOD") => (Logic::Xor, Width::Dword),
        _ => return None,
    })
}

/// A shift or rotation of the accumulator: the function it computes on a
/// bit string of its width (`SLD` is SHL of a DWORD).
pub(super) fn shift(mnemonic: Mnemonic, count: Option<u8>) -> Option<Step> {
    let (shift, bits) = match mnemonic {
        mn!("SLW") => (Shift::Shl, Bits::Word),
        mn!("SRW") => (Shift::Shr, Bits::Word),
        mn!("SLD") => (Shift::Shl, Bits::DWord),
        mn!("SRD") => (Shift::Shr, Bits::DWord),
        mn!("RLD") => (Shift::Rol, Bits::DWord),
        mn!("RRD") => (Shift::Ror, Bits::DWord),
        _ => return None,
    };
    let count = count.map_or(ShiftCount::Accu2, ShiftCount::Const);
    Some(Step::Shift { shift, bits, count })
}

/// An arithmetic, comparison or negation mnemonic (`+I`, `/D`, `>=R`, `NEGD`).
fn numeric(mnemonic: Mnemonic) -> Option<Step> {
    let arith = |op, ty| Some(Step::Arith { op, ty });
    let compare = |op, ty| Some(Step::Compare { op, ty });
    match mnemonic {
        mn!("+I") => arith(Arith::Add, Num::Int),
        mn!("-I") => arith(Arith::Sub, Num::Int),
        mn!("*I") => arith(Arith::Mul, Num::Int),
        mn!("/I") => arith(Arith::Div, Num::Int),
        mn!("+D") => arith(Arith::Add, Num::DInt),
        mn!("-D") => arith(Arith::Sub, Num::DInt),
        mn!("*D") => arith(Arith::Mul, Num::DInt),
        mn!("/D") => arith(Arith::Div, Num::DInt),
        mn!("+R") => arith(Arith::Add, Num::Real),
        mn!("-R") => arith(Arith::Sub, Num::Real),
        mn!("*R") => arith(Arith::Mul, Num::Real),
        mn!("/R") => arith(Arith::Div, Num::Real),
        mn!("==I") => compare(Compare::Eq, Num::Int),
        mn!("<>I") => compare(Compare::Ne, Num::Int),
        mn!(">I") => compare(Compare::Gt, Num::Int),
        mn!("<I") => compare(Compare::Lt, Num::Int),
        mn!(">=I") => compare(Compare::Ge, Num::Int),
        mn!("<=I") => compare(Compare::Le, Num::Int),
        mn!("==D") => compare(Compare::Eq, Num::DInt),
        mn!("<>D") => compare(Compare::Ne, Num::DInt),
        mn!(">D") => compare(Compare::Gt, Num::DInt),
        mn!("<D") => compare(Compare::Lt, Num::DInt),
        mn!(">=D") => compare(Compare::Ge, Num::DInt),
        mn!("<=D") => compare(Compare::Le, Num::DInt),
        mn!("==R") => compare(Compare::Eq, Num::Real),
        mn!("<>R") => compare(Compare::Ne, Num::Real),
        mn!(">R") => compare(Compare::Gt, Num::Real),
        mn!("<R") => compare(Compare::Lt, Num::Real),
        mn!(">=R") => compare(Compare::Ge, Num::Real),
        mn!("<=R") => compare(Compare::Le, Num::Real),
        mn!("NEGI") => Some(Step::Negate(Num::Int)),
        mn!("NEGD") => Some(Step::Negate(Num::DInt)),
        mn!("NEGR") => Some(Step::Negate(Num::Real)),
        _ => None,
    }
}

/// The operation and negation a logic mnemonic names (`AN` = AND NOT).
pub(super) fn logic(mnemonic: Mnemonic) -> Option<(Logic, bool)> {
    Some(match mnemonic {
        mn!("A") => (Logic::And, false),
        mn!("AN") => (Logic::And, true),
        mn!("O") => (Logic::Or, false),
        mn!("ON") => (Logic::Or, true),
        mn!("X") => (Logic::Xor, false),
        mn!("XN") => (Logic::Xor, true),
        _ => return None,
    })
}

/// The operation and negation of a nesting opening (`AN(` = AND NOT).
fn open_logic(mnemonic: Mnemonic) -> Option<(Logic, bool)> {
    Some(match mnemonic {
        mn!("A(") => (Logic::And, false),
        mn!("AN(") => (Logic::And, true),
        mn!("O(") => (Logic::Or, false),
        mn!("ON(") => (Logic::Or, true),
        mn!("X(") => (Logic::Xor, false),
        mn!("XN(") => (Logic::Xor, true),
        _ => return None,
    })
}

pub(super) fn jump(mnemonic: Mnemonic, target: Option<i64>) -> Option<Step> {
    let when = match mnemonic {
        mn!("JU") => When::Always,
        mn!("JC") => When::Set,
        mn!("JCN") => When::Clear,
        mn!("JM") => When::Minus,
        _ => return None,
    };
    let target = usize::try_from(target?).ok()?;
    Some(Step::Jump { when, target })
}
