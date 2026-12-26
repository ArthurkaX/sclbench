//! Templates: the step sequences the compiler writes for one SCL operation,
//! jumps and labels of their own included. Each becomes one step; one a
//! jump from outside lands inside stays steps, which do not lift.
//! The RLO of the terms before it, or the operand it starts with, the
//! compiler may spill inside one; the spill goes before the step.

use crate::machine::{
    Arith, BitCell, Bits, Cell, Compare, Convert, Literal, Located, Num, Shift, ShiftCount, Step,
    When,
};
use sclbench_mc7::Width;
use std::collections::BTreeSet;

/// One step of a template: a step as it stands, a jump to the step at
/// `to` of the template (its length: the step after it), or where the
/// compiler may write a spill, which then counts too.
enum Part {
    Step(Step),
    Jump {
        when: When,
        to: usize,
    },
    Spill(Spill),
    /// A store of a BOOL variable, which the template's step takes: the
    /// flag cell of a check, `= L 0.1`.
    FlagStore,
}

/// What a spill inside a template keeps.
#[derive(Clone, Copy)]
enum Spill {
    /// The RLO of the terms before, `= L n.m`.
    Rlo,
    /// The operand in ACCU1 where the template has it back, `T LW n`.
    Operand,
}

struct Template {
    parts: Vec<Part>,
    fused: Step,
}

impl Template {
    /// The fused step, with the cell a [`Part::FlagStore`] stored.
    fn fused_with(&self, flag: Option<usize>) -> Step {
        match (&self.fused, flag) {
            (&Step::BcdCheck { timebase, .. }, Some(flag)) => Step::BcdCheck { timebase, flag },
            _ => self.fused.clone(),
        }
    }
}

/// The steps with every template fused.
pub(crate) fn fuse(steps: Vec<Located>) -> Vec<Located> {
    let templates = templates();
    // Each jump's target and where it jumps from.
    let landings = steps
        .iter()
        .filter_map(|located| match located.step {
            Step::Jump { target, .. } => Some((target, located.offset)),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    let mut fused = Vec::with_capacity(steps.len());
    let mut rest = steps.as_slice();
    while let Some(first) = rest.first() {
        let found = templates
            .iter()
            .filter_map(|template| template.matches(rest))
            .find(|found| !found.entered(rest, &landings));
        match found {
            Some(found) => {
                // The spills go first; each step keeps an offset of the
                // template's, the first its first, where a jump to it lands.
                let mut offsets = rest.iter().map(|located| located.offset);
                for &spill in &found.spills {
                    fused.push(Located {
                        offset: offsets.next().unwrap_or(first.offset),
                        step: rest[spill].step.clone(),
                    });
                }
                fused.push(Located {
                    offset: offsets.next().unwrap_or(first.offset),
                    step: found.template.fused_with(found.flag),
                });
                rest = &rest[found.len..];
            }
            None => {
                fused.push(first.clone());
                rest = &rest[1..];
            }
        }
    }
    fused
}

/// A template where it starts some steps: how many it takes and which of
/// them are spills.
struct Found<'t> {
    template: &'t Template,
    len: usize,
    spills: Vec<usize>,
    flag: Option<usize>,
}

impl Found<'_> {
    /// Whether a jump from outside lands inside the steps the template
    /// takes: fused, it would land on another step than the one it goes
    /// to. The template's own jumps land inside it.
    fn entered(&self, steps: &[Located], landings: &BTreeSet<(usize, usize)>) -> bool {
        let taken = &steps[..self.len];
        let inside = |offset: usize| taken.iter().any(|located| located.offset == offset);
        landings
            .iter()
            .any(|&(target, from)| target != taken[0].offset && inside(target) && !inside(from))
    }
}

impl Template {
    /// The template as it starts `steps`. A spill the compiler did not
    /// write is no step: the parts after it, and the jumps' `to`, are one
    /// step earlier.
    fn matches(&self, steps: &[Located]) -> Option<Found<'_>> {
        let mut at = 0;
        let mut skipped = 0;
        let mut spills = Vec::new();
        let mut flag = None;
        for part in &self.parts {
            let step = steps.get(at).map(|located| &located.step);
            match (part, step) {
                (Part::Spill(Spill::Rlo), Some(Step::Assign(BitCell::Scratch { .. })))
                | (Part::Spill(Spill::Operand), Some(Step::Transfer(Cell::Scratch { .. }))) => {
                    spills.push(at)
                }
                (Part::Spill(_), _) => {
                    skipped += 1;
                    continue;
                }
                (Part::FlagStore, Some(&Step::Assign(BitCell::Var(var)))) => flag = Some(var),
                (Part::Step(part), Some(step)) if part == step => {}
                (&Part::Jump { when, to }, Some(&Step::Jump { when: at, target }))
                    if when == at
                        && steps
                            .get(to - skipped)
                            .is_some_and(|step| step.offset == target) => {}
                _ => return None,
            }
            at += 1;
        }
        Some(Found {
            template: self,
            len: at,
            spills,
            flag,
        })
    }
}

fn templates() -> Vec<Template> {
    let mut templates = vec![
        int_mod(),
        from_bool(),
        to_bool(),
        abs(Num::Int),
        abs(Num::DInt),
    ];
    templates.extend([Arith::Add, Arith::Sub].map(day_arith));
    templates.push(date_sub());
    templates.extend([true, false].map(bcd_check));
    for bits in [Bits::Byte, Bits::Word] {
        for shift in [Shift::Shl, Shift::Shr] {
            templates.push(shift_bits(shift, bits));
        }
        for shift in [Shift::Rol, Shift::Ror] {
            templates.push(rotate_bits(shift, bits));
        }
    }
    templates
}

/// INT `MOD` has no instruction of its own: the compiler widens both
/// operands and takes the DINT remainder, `ITD; TAK; ITD; TAK; MOD`
/// (oracle lift5 FC 1819).
fn int_mod() -> Template {
    Template {
        parts: steps([
            Step::Convert(Convert::IntToDInt),
            Step::Swap,
            Step::Convert(Convert::IntToDInt),
            Step::Swap,
            Step::Arith {
                op: Arith::Mod,
                ty: Num::DInt,
            },
        ]),
        fused: Step::Arith {
            op: Arith::Mod,
            ty: Num::Int,
        },
    }
}

/// The milliseconds of a day, 24 h.
const DAY: u32 = 86_400_000;

/// TIME_OF_DAY plus or minus a TIME: the DINT result modulo a day, a day
/// added back when the remainder is negative: `+D; L DW#16#5265C00; MOD;
/// JM n; JU e; n: L DW#16#5265C00; +D; e:` (oracle lift86 FC 2866), `-D`
/// first for minus (lift87 FC 2881). TIME + TOD does not compile.
fn day_arith(op: Arith) -> Template {
    let dint = |op| Step::Arith { op, ty: Num::DInt };
    Template {
        parts: vec![
            Part::Step(dint(op)),
            Part::Step(word(Bits::DWord, DAY)),
            Part::Step(dint(Arith::Mod)),
            Part::Jump {
                when: When::Minus,
                to: 5,
            },
            Part::Jump {
                when: When::Always,
                to: 7,
            },
            Part::Step(word(Bits::DWord, DAY)),
            Part::Step(dint(Arith::Add)),
        ],
        fused: Step::DayArith(op),
    }
}

/// DATE minus DATE, a TIME: the difference of the days times the
/// milliseconds of one, `-D; L DW#16#5265C00; *D` for
/// `TIME_TO_DINT(DINT_TO_DATE(a) - DINT_TO_DATE(b))` (oracle cdur1125a
/// FC31066), where `(a - b) * DWORD_TO_DINT(DW#16#5265C00)` folds the
/// constant to `L L#86400000` (cdur1125a_r FC31066).
fn date_sub() -> Template {
    let dint = |op| Step::Arith { op, ty: Num::DInt };
    Template {
        parts: steps([dint(Arith::Sub), word(Bits::DWord, DAY), dint(Arith::Mul)]),
        fused: Step::DateSub,
    }
}

/// BOOL_TO_BYTE, BOOL_TO_WORD and BOOL_TO_DWORD of the RLO: `JC t; L
/// W#16#0; JU e; t: L W#16#1; e:` (oracle lift30 FC 2207, 2209).
fn from_bool() -> Template {
    Template {
        parts: vec![
            Part::Jump {
                when: When::Set,
                to: 3,
            },
            Part::Step(word(Bits::Word, 0)),
            Part::Jump {
                when: When::Always,
                to: 4,
            },
            Part::Step(word(Bits::Word, 1)),
        ],
        fused: Step::FromBool,
    }
}

/// BYTE_TO_BOOL, WORD_TO_BOOL and DWORD_TO_BOOL: the bit `SRW 1` shifts
/// out, `L #w; SRW 1; CLR; A <>0` (oracle lift29 FC 2193, lift30 FC 2208).
fn to_bool() -> Template {
    Template {
        parts: vec![
            Part::Step(Step::Shift {
                shift: Shift::Shr,
                bits: Bits::Word,
                count: ShiftCount::Const(1),
            }),
            // The RLO of the terms before, kept for the OR the conversion
            // joins: `a OR BYTE_TO_BOOL(b)` is `..; L #b; SRW 1; = L 0.2;
            // CLR; A <>0; O L 0.2` (mega upload FC149).
            Part::Spill(Spill::Rlo),
            Part::Step(Step::Clr),
            Part::Step(Step::AndNotZero),
        ],
        fused: Step::ToBool,
    }
}

/// SHL and SHR of a BYTE or WORD by the INT in ACCU2 (a constant too):
/// zero from a count of its bits on, the word shift below; SHL clears what
/// it shifted past the bit string (oracle lift29 FC 2188, lift30 FC 2200,
/// 2201, 2210):
///
/// ```text
/// LAR1; TAK; L DW#16#10; >=I; JC z; TAK; TAR1; SLW; JU e; z: L DW#16#0;
/// e: AD DW#16#FFFF
/// ```
fn shift_bits(shift: Shift, bits: Bits) -> Template {
    let mut parts = vec![
        Part::Step(Step::LoadAr1 { spill: None }),
        Part::Step(Step::Swap),
        Part::Step(word(Bits::DWord, bits.count())),
        Part::Step(Step::Compare {
            op: Compare::Ge,
            ty: Num::Int,
        }),
        Part::Jump {
            when: When::Set,
            to: 9,
        },
        Part::Step(Step::Swap),
        Part::Step(Step::TakeAr1),
        Part::Step(Step::Shift {
            shift,
            bits: Bits::Word,
            count: ShiftCount::Accu2,
        }),
        Part::Jump {
            when: When::Always,
            to: 10,
        },
        Part::Step(word(Bits::DWord, 0)),
    ];
    if shift == Shift::Shl {
        parts.push(Part::Step(mask(bits)));
    }
    Template {
        parts,
        fused: Step::Shift {
            shift,
            bits,
            count: ShiftCount::Consumed,
        },
    }
}

/// ROL and ROR of a BYTE or WORD by the INT in ACCU2: the count modulo its
/// bits, the double word shifted or rotated, OR the bits that left it
/// shifted back (oracle lift29 FC 2189, lift30 FC 2203). ROL takes `SLD`
/// and `SRD` by its bits, ROR `RRD` and `SRD` by 32 less them:
///
/// ```text
/// LAR1; TAK; L DW#16#10; MOD; L DW#16#0; ==D; JC z; TAK; TAR1; SLD; LAR1;
/// L DW#16#10; TAK; SRD; TAR1; OD; JU e; z: TAR1; e: AD DW#16#FFFF
/// ```
fn rotate_bits(shift: Shift, bits: Bits) -> Template {
    let (rotate, back) = match shift {
        Shift::Ror => (Shift::Ror, 32 - bits.count()),
        _ => (Shift::Shl, bits.count()),
    };
    let dword_shift = |shift| {
        Part::Step(Step::Shift {
            shift,
            bits: Bits::DWord,
            count: ShiftCount::Accu2,
        })
    };
    let parts = vec![
        Part::Step(Step::LoadAr1 { spill: None }),
        Part::Step(Step::Swap),
        Part::Step(word(Bits::DWord, bits.count())),
        Part::Step(Step::Arith {
            op: Arith::Mod,
            ty: Num::DInt,
        }),
        Part::Step(word(Bits::DWord, 0)),
        Part::Step(Step::Compare {
            op: Compare::Eq,
            ty: Num::DInt,
        }),
        Part::Jump {
            when: When::Set,
            to: 17,
        },
        Part::Step(Step::Swap),
        Part::Step(Step::TakeAr1),
        dword_shift(rotate),
        Part::Step(Step::LoadAr1 { spill: None }),
        Part::Step(word(Bits::DWord, back)),
        Part::Step(Step::Swap),
        dword_shift(Shift::Shr),
        Part::Step(Step::TakeAr1),
        Part::Step(Step::BitLogic {
            op: crate::machine::Logic::Or,
            width: Width::Dword,
        }),
        Part::Jump {
            when: When::Always,
            to: 18,
        },
        Part::Step(Step::TakeAr1),
        Part::Step(mask(bits)),
    ];
    Template {
        parts,
        fused: Step::Shift {
            shift,
            bits,
            count: ShiftCount::Consumed,
        },
    }
}

/// ABS of an INT or a DINT negates a negative value: `L W#16#0; >=I;
/// TAK; JC m; NEGI; m:` (oracle lift109 FC 3200), `L DW#16#0; >=D; ..;
/// NEGD` (FC 3201). The constant stays in ACCU2. In a chain of terms the
/// RLO of those before it is spilled ahead of the comparison, `ABS(r) >
/// lim OR ABS(d) = 0` is `..; >R; ..; L DW#16#0; = L 0.2; >=D; ..` (lift110h
/// FC 3212). A FOR with a constant end value spills its step, whose sign
/// it tests, once it is back in ACCU1: `L #s; ..; L W#16#0; >=I; TAK; T LW
/// 18; JC m; NEGI; m:` (lift113 FC 3248).
fn abs(ty: Num) -> Template {
    let zero = match ty {
        Num::DInt => word(Bits::DWord, 0),
        _ => word(Bits::Word, 0),
    };
    Template {
        parts: vec![
            Part::Step(zero),
            Part::Spill(Spill::Rlo),
            Part::Step(Step::Compare {
                op: Compare::Ge,
                ty,
            }),
            Part::Step(Step::Swap),
            Part::Spill(Spill::Operand),
            Part::Jump {
                when: When::Set,
                to: 7,
            },
            Part::Step(Step::Negate(ty)),
        ],
        fused: Step::Abs(ty),
    }
}

fn steps<const N: usize>(steps: [Step; N]) -> Vec<Part> {
    steps.into_iter().map(Part::Step).collect()
}

/// The validity check of a timer's TV or a counter's PV under
/// `Scl_SetOKFlag` (oracle ltim1204, mega11 FB109): the RLO is kept, then
/// every digit of the BCD value is compared with 9 (a timer's fourth, the
/// time base, with 3), the first from AR1 as loaded and each next one
/// shifted down by 4, and a digit too big clears the flag cell:
///
/// ```text
/// = L 0.2; LAR1; AD DW#16#F; L DW#16#9; >D; JC i; L DW#16#4; TAR1; SRD; ..;
/// JU e; i: CLR; = L 0.1; e: TAR1
/// ```
fn bcd_check(timebase: bool) -> Template {
    let digits = if timebase { 4 } else { 3 };
    let mut parts = vec![
        Part::Spill(Spill::Rlo),
        Part::Step(Step::LoadAr1 { spill: None }),
    ];
    // The `JU` comes before the clearing, which the digits' jumps land on.
    let invalid = 2 + digits * 4 + (digits - 1) * 3 + 1;
    for digit in 0..digits {
        if digit > 0 {
            parts.extend(steps([
                word(Bits::DWord, 4 * digit as u32),
                Step::TakeAr1,
                Step::Shift {
                    shift: Shift::Shr,
                    bits: Bits::DWord,
                    count: ShiftCount::Accu2,
                },
            ]));
        }
        let limit = if timebase && digit == 3 { 3 } else { 9 };
        parts.extend(steps([
            Step::Mask {
                width: Width::Dword,
                ones: 0xF,
            },
            word(Bits::DWord, limit),
            Step::Compare {
                op: Compare::Gt,
                ty: Num::DInt,
            },
        ]));
        parts.push(Part::Jump {
            when: When::Set,
            to: invalid,
        });
    }
    parts.push(Part::Jump {
        when: When::Always,
        to: invalid + 2,
    });
    parts.extend([
        Part::Step(Step::Clr),
        Part::FlagStore,
        Part::Step(Step::TakeAr1),
    ]);
    Template {
        parts,
        fused: Step::BcdCheck { timebase, flag: 0 },
    }
}

/// `L W#16#..` or `L DW#16#..`.
fn word(bits: Bits, value: u32) -> Step {
    Step::LoadConst(Literal::Bits { bits, value })
}

/// `AD DW#16#FF`, `AD DW#16#FFFF`: the bits of the bit string kept.
fn mask(bits: Bits) -> Step {
    Step::Mask {
        width: Width::Dword,
        ones: bits.ones(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Steps at their offsets.
    type At = (usize, Step);

    fn located(steps: &[At]) -> Vec<Located> {
        steps
            .iter()
            .map(|(offset, step)| Located {
                offset: *offset,
                step: step.clone(),
            })
            .collect()
    }

    /// ABS of a DINT with and without the RLO or its operand spilled
    /// inside it (oracle lift109 FC 3201, lift110h FC 3212, lift113 FC
    /// 3248): the spill goes first, at the
    /// template's offset; a jump past the label is no ABS, and one into the
    /// spill keeps the steps (sol t884).
    #[test]
    fn abs_takes_the_spill_inside_it() {
        let spill = Step::Assign(BitCell::Scratch { byte: 0, bit: 2 });
        let ge = Step::Compare {
            op: Compare::Ge,
            ty: Num::DInt,
        };
        let jump = |target| Step::Jump {
            when: When::Set,
            target,
        };
        let negate = Step::Negate(Num::DInt);
        let zero = word(Bits::DWord, 0);
        let entered = [
            (100, jump(114)),
            (108, zero.clone()),
            (114, spill.clone()),
            (118, ge.clone()),
            (120, Step::Swap),
            (122, jump(128)),
            (126, negate.clone()),
            (128, Step::End),
        ];
        let store = Step::Transfer(Cell::Scratch {
            offset: 18,
            width: Width::Dword,
        });
        let rows: [(&[At], &[At]); 5] = [
            (&entered, &entered),
            (
                &[
                    (34, zero.clone()),
                    (40, ge.clone()),
                    (42, Step::Swap),
                    (44, store.clone()),
                    (48, jump(54)),
                    (52, negate.clone()),
                    (54, Step::End),
                ],
                &[(34, store), (40, Step::Abs(Num::DInt)), (54, Step::End)],
            ),
            (
                &[
                    (34, zero.clone()),
                    (40, ge.clone()),
                    (42, Step::Swap),
                    (44, jump(50)),
                    (48, negate.clone()),
                    (50, Step::End),
                ],
                &[(34, Step::Abs(Num::DInt)), (50, Step::End)],
            ),
            (
                &[
                    (108, zero.clone()),
                    (114, spill.clone()),
                    (118, ge.clone()),
                    (120, Step::Swap),
                    (122, jump(128)),
                    (126, negate.clone()),
                    (128, Step::End),
                ],
                &[
                    (108, spill.clone()),
                    (114, Step::Abs(Num::DInt)),
                    (128, Step::End),
                ],
            ),
            (
                &[
                    (34, zero.clone()),
                    (40, ge.clone()),
                    (42, Step::Swap),
                    (44, jump(52)),
                    (48, negate.clone()),
                    (50, Step::End),
                    (52, Step::End),
                ],
                &[
                    (34, zero),
                    (40, ge),
                    (42, Step::Swap),
                    (44, jump(52)),
                    (48, negate),
                    (50, Step::End),
                    (52, Step::End),
                ],
            ),
        ];
        for (steps, expected) in rows {
            let fused = fuse(located(steps));
            let fused = fused
                .iter()
                .map(|located| (located.offset, located.step.clone()))
                .collect::<Vec<_>>();
            assert_eq!(fused, expected.to_vec());
        }
    }
}
