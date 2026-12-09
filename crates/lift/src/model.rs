//! A forward model of the compiler's code for expressions: the statements
//! the lifter read from one basic block, written out as the steps the
//! compiler emits for them, and compared with the steps the block has. The
//! lifter reads expressions backwards, by symbolic execution and many rules
//! that guess the source from indirect traces; this goes the other way, so a
//! lifted block whose model differs from its code is a guess the compiler
//! would not have made.
//!
//! Pilot: only a report; the lifter's text does not depend on it. A block
//! with a statement or a condition the model does not cover is outside it,
//! counted neither equal nor different (`emit` says what is covered).

mod emit;

use crate::{
    ast::{Options, Stmt},
    cfg::{Blocks, Exit},
    exec::{Executed, Lifted, LiftedExit},
    frame::Frame,
    machine::{Located, Step},
};
use emit::{Carry, Emitter};

/// What the model says of one basic block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The model's steps are the block's.
    Equal,
    /// The first position they differ at.
    Differs {
        at: usize,
        expected: String,
        actual: String,
        /// The block's statements and condition as SCL text.
        source: String,
        /// Every step each side has, as text.
        expected_all: Vec<String>,
        actual_all: Vec<String>,
    },
    /// A statement or condition the model does not cover, and which.
    Outside { reason: String },
}

/// One basic block of the report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockModel {
    pub offset: usize,
    pub verdict: Verdict,
}

/// The model's verdicts for every basic block of a lifted block, with the
/// options the lifter read: the pilot's slice is optimized code without the
/// OK flag and without debug info.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub options: Options,
    pub blocks: Vec<BlockModel>,
}

impl Report {
    /// Whether the block is in the slice of the pilot.
    pub fn in_slice(&self) -> bool {
        let options = self.options;
        !options.ok_flag && !options.debug_info && !options.unoptimized
    }
}

pub(crate) fn report(
    blocks: &Blocks<'_>,
    executed: &Executed,
    frame: &Frame<'_>,
    options: Options,
) -> Report {
    let mut carry = Carry::default();
    let writes_any = executed
        .lifted
        .iter()
        .any(|lifted| emit::writes_rlo(frame, lifted));
    let verdicts = blocks
        .blocks
        .iter()
        .enumerate()
        .zip(&executed.lifted)
        .map(|((number, block), lifted)| {
            let place = Place {
                first: number == 0,
                ends: block.exit == Exit::End,
                branching: blocks.blocks.len() > 1 || writes_any,
                after_branch: number > 0
                    && matches!(blocks.blocks[number - 1].exit, Exit::Branch { .. }),
                unreached: number > 0 && block.preds.is_empty(),
                jumped_to: block.preds.iter().any(|&pred| {
                    matches!(blocks.blocks[pred].exit,
                        Exit::Goto(target) | Exit::Branch { target, .. } if target == number)
                }),
            };
            let start = if enters_with_carry(place.jumped_to, number == 0) {
                std::mem::take(&mut carry)
            } else {
                Carry::default()
            };
            let (verdict, next) = judge(
                &blocks.steps[block.steps.clone()],
                lifted,
                frame,
                options,
                place,
                start,
            );
            // The compiler follows the code as written: a block no jump reaches,
            // after a `JU`, goes on with what the accumulators held before it
            // (oracle c10b FC20306 `T #tmpdires; JU; JU; L #rec.mdint; TAK; -D`).
            carry = if leaves_carry(block.exit) {
                next
            } else {
                Carry::default()
            };
            BlockModel {
                offset: lifted.offset,
                verdict,
            }
        })
        .collect();
    Report {
        options,
        blocks: verdicts,
    }
}

/// Whether the accumulators go on into a block the code falls into: not into
/// one a jump lands on, where they are the merge of the paths, nor into the
/// first.
fn enters_with_carry(jumped_to: bool, first: bool) -> bool {
    !jumped_to && !first
}

/// Whether the code after a block goes on with what the block left in the
/// accumulators: after a fall or a `JU`, not after a conditional jump or the
/// end.
fn leaves_carry(exit: Exit) -> bool {
    matches!(exit, Exit::Fall | Exit::Goto(_))
}

/// Where a basic block lies in the code: the prologue and the epilogue are
/// the compiler's own.
#[derive(Clone, Copy)]
struct Place {
    first: bool,
    ends: bool,
    /// The code has a jump (more than one basic block) or writes the RLO
    /// elsewhere ([`emit::writes_rlo`]): the epilogue reads the OK flag.
    branching: bool,
    /// No block jumps or falls into it: code after a `JU` that nothing reaches.
    unreached: bool,
    /// A jump lands on it.
    jumped_to: bool,
    /// The code falls into it from a conditional jump, which leaves the RLO set.
    after_branch: bool,
}

fn judge(
    steps: &[Located],
    lifted: &Lifted,
    frame: &Frame<'_>,
    options: Options,
    place: Place,
    carry: Carry,
) -> (Verdict, Carry) {
    // The scratch words a FOR's bound and a CASE's selector live in, and
    // an INT the compiler spills: the templates are not modelled.
    if lifted.scratch.loaded.is_some() || lifted.scratch.stored.is_some() {
        return (
            outside_verdict("scratch word: FOR or CASE template, INT spill"),
            Carry::default(),
        );
    }
    let mut emitter = Emitter::new(
        frame,
        options.unoptimized,
        carry,
        place.jumped_to && !place.first,
    );
    if place.first {
        // `SET; SAVE`: the OK flag's start, also without Scl_SetOKFlag.
        emitter.steps.extend([Step::Set, Step::Save]);
        emitter.start_known();
    }
    if let Err(outside) = emitter.block(&lifted.stmts, &lifted.exit) {
        return (outside_verdict(&outside.to_string()), Carry::default());
    }
    // A RETURN no jump reaches ends in `SAVE; BEU` alone in some blocks and in
    // `CLR; A flag; SAVE; BEU` in others (oracle c10a FC20032, c10b FC20319,
    // FC21077 and FC21194), by nothing the lifted tree shows.
    // A block a jump lands on that holds nothing and falls into the next
    // starts with `CLR` (oracle fz1117n31 FB20011), one that holds a `JU`
    // does not.
    if emitter.landing_pending()
        && lifted.stmts.is_empty()
        && matches!(lifted.exit, LiftedExit::Fall)
    {
        emitter.steps.push(Step::Clr);
    }
    if place.ends && place.unreached {
        return (
            outside_verdict("RETURN no jump reaches: epilogue varies"),
            Carry::default(),
        );
    }
    if place.ends {
        emitter.epilogue(options.ok_flag || place.branching);
    }
    let actual = code_steps(steps);
    let carry = emitter.carry();
    let verdict = match emitter
        .steps
        .iter()
        .zip(actual)
        .position(|(a, b)| *a != b.step)
    {
        None if emitter.steps.len() == actual.len() => Verdict::Equal,
        found => {
            let at = found.unwrap_or(emitter.steps.len().min(actual.len()));
            Verdict::Differs {
                at,
                expected: emitter
                    .steps
                    .get(at)
                    .map_or("end".into(), |s| format!("{s:?}")),
                actual: actual
                    .get(at)
                    .map_or("end".into(), |s| format!("{:?}", s.step)),
                source: format!(
                    "{} {{first={} ends={} jumped={} afterbranch={} exit={}}}",
                    source_text(lifted),
                    place.first as u8,
                    place.ends as u8,
                    place.jumped_to as u8,
                    place.after_branch as u8,
                    match lifted.exit {
                        LiftedExit::Fall => "fall",
                        LiftedExit::Goto(_) => "goto",
                        LiftedExit::Branch { .. } => "branch",
                        LiftedExit::End => "end",
                    }
                ),
                expected_all: emitter.steps.iter().map(|s| format!("{s:?}")).collect(),
                actual_all: actual.iter().map(|s| format!("{:?}", s.step)).collect(),
            }
        }
    };
    (verdict, carry)
}

fn outside_verdict(reason: &str) -> Verdict {
    Verdict::Outside {
        reason: reason.to_owned(),
    }
}

/// The block's steps without the jump or `BE` that ends it: a jump is the
/// structure's, which `structure::emit` models.
fn code_steps(steps: &[Located]) -> &[Located] {
    match steps.last().map(|located| &located.step) {
        Some(Step::Jump { .. } | Step::End) => &steps[..steps.len() - 1],
        _ => steps,
    }
}

fn source_text(lifted: &Lifted) -> String {
    let mut parts = lifted
        .stmts
        .iter()
        .map(|stmt| match stmt {
            Stmt::Assign { target, value } => format!("{target} := {value}"),
            other => format!("{other:?}"),
        })
        .collect::<Vec<_>>();
    if let LiftedExit::Branch { cond, on, .. } = &lifted.exit {
        parts.push(format!("branch on {on}: {cond}"));
    }
    parts.join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carry_follows_the_code_as_written() {
        // (jumped to, first, enters with the carry): oracle c10b FC20306, a
        // block no jump reaches after `JU` goes on with the accumulators of
        // the code before it (`T #tmpdires; JU; JU; L #rec.mdint; TAK; -D`);
        // a landing of a jump does not (c10a FC20019, c10b FC20163).
        for (jumped, first, want) in [
            (false, false, true),
            (true, false, false),
            (false, true, false),
            (true, true, false),
        ] {
            assert_eq!(enters_with_carry(jumped, first), want, "{jumped} {first}");
        }
        // (exit, leaves a carry)
        for (exit, want) in [
            (Exit::Fall, true),
            (Exit::Goto(3), true),
            (
                Exit::Branch {
                    target: 3,
                    on: true,
                },
                false,
            ),
            (Exit::End, false),
        ] {
            assert_eq!(leaves_carry(exit), want, "{exit:?}");
        }
    }

    #[test]
    fn slice_is_optimized_without_flag_or_debug() {
        // (ok_flag, debug_info, unoptimized, in slice)
        for (ok, debug, unopt, want) in [
            (false, false, false, true),
            (true, false, false, false),
            (false, true, false, false),
            (false, false, true, false),
        ] {
            let report = Report {
                options: Options {
                    ok_flag: ok,
                    debug_info: debug,
                    unoptimized: unopt,
                    ..Options::default()
                },
                blocks: Vec::new(),
            };
            assert_eq!(report.in_slice(), want);
        }
    }
}
