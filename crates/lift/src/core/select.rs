//! LIMIT, MAX, MIN and SEL have no instruction: the compiler writes each
//! as a comparison and jumps that store the chosen operand in a scratch cell
//! and read it back. Each becomes one step, as the templates of
//! [`crate::template`] do; the operands' own steps stay where they are or
//! travel inside the step ([`Step::Extreme`], [`Step::Select`]).
//!
//! Optimized code loads both operands, compares and stores the one it
//! keeps (oracle mega11 FB50, `MAX(IN1 := cycle_s, IN2 := 0.0)`): `>=R; TAK;
//! T LD 2; TAK; JC e; T LD 2; e: L LD 2`. Unoptimized code stages the first
//! operand, reloads it and writes the second operand's steps twice, once
//! to compare and once to store (FC431, `LIMIT(MN := 2, IN := n, MX := 8)`):
//! `L #n; T LW 14; L LW 14; L 2; >=I; JC a; L 2; T LW 14; JU e; a: L LW 14;
//! L 8; <=I; JC e; L 8; T LW 14; e: L LW 14`. LIMIT is the two comparisons
//! in a row where a value under MN skips the second (FC413, FC430).
//! SEL jumps on its condition over two arms that each store their operand
//! (FC79, FC108).

use crate::machine::{BitCell, Cell, Compare, Extreme, Located, Num, Step, When};
use std::collections::BTreeSet;

/// The steps with every LIMIT, MAX, MIN and SEL fused.
pub(crate) fn fuse(steps: Vec<Located>) -> Vec<Located> {
    let landings = steps
        .iter()
        .filter_map(|located| match located.step {
            Step::Jump { target, .. } => Some((target, located.offset)),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    let mut fused = Vec::with_capacity(steps.len());
    let mut at = 0;
    while at < steps.len() {
        let found = extreme(&steps, at)
            .or_else(|| select(&steps, at))
            .filter(|found| !entered(&steps[at..at + found.len], &landings));
        match found {
            Some(found) => {
                let offset = steps[at].offset;
                let last = steps[at + found.len - 1].offset;
                fused.extend(
                    found
                        .before
                        .into_iter()
                        .map(|step| Located { offset, step }),
                );
                fused.push(Located {
                    offset,
                    step: found.step,
                });
                fused.extend(
                    found
                        .after
                        .into_iter()
                        .map(|step| Located { offset: last, step }),
                );
                at += found.len;
            }
            None => {
                fused.push(steps[at].clone());
                at += 1;
            }
        }
    }
    fused
}

/// A function where it starts: the steps it becomes and how many it takes.
struct Found {
    /// Steps that run before it as they stand.
    before: Vec<Step>,
    step: Step,
    /// The store a result takes that no reload follows.
    after: Vec<Step>,
    len: usize,
}

/// Whether a jump from outside lands inside the steps taken: fused, it
/// would land on another step than the one it goes to.
fn entered(taken: &[Located], landings: &BTreeSet<(usize, usize)>) -> bool {
    let inside = |offset: usize| taken.iter().any(|located| located.offset == offset);
    landings
        .iter()
        .any(|&(target, from)| target != taken[0].offset && inside(target) && !inside(from))
}

fn step(steps: &[Located], at: usize) -> Option<&Step> {
    steps.get(at).map(|located| &located.step)
}

/// The scratch cell the step at `at` stores ACCU1 in.
fn store(steps: &[Located], at: usize) -> Option<Cell> {
    match step(steps, at) {
        Some(Step::Transfer(cell @ Cell::Scratch { .. })) => Some(*cell),
        _ => None,
    }
}

fn loads(steps: &[Located], at: usize, cell: &Cell) -> bool {
    step(steps, at) == Some(&Step::Load(*cell))
}

/// The offset of the step at `at` is `target`.
fn lands(steps: &[Located], at: usize, target: usize) -> bool {
    steps
        .get(at)
        .is_some_and(|located| located.offset == target)
}

/// The jump `when` at `at`: where it goes.
fn jump(steps: &[Located], at: usize, when: When) -> Option<usize> {
    match step(steps, at) {
        Some(&Step::Jump {
            when: found,
            target,
        }) if found == when => Some(target),
        _ => None,
    }
}

/// Scl_CreateDebugInfo's copy of a comparison's RLO, `= L n.m; A L n.m`,
/// which unoptimized code writes before the jump: how many steps it is.
fn debug_pair(steps: &[Located], at: usize) -> usize {
    match (step(steps, at), step(steps, at + 1)) {
        (
            Some(Step::Assign(BitCell::Scratch { .. })),
            Some(Step::Logic {
                cell: BitCell::Scratch { .. },
                ..
            }),
        ) => 2,
        _ => 0,
    }
}

/// A step that belongs inside an operand: none that jumps, ends, calls,
/// compares or stores in the scratch area.
fn plain(step: &Step) -> bool {
    !matches!(
        step,
        Step::Jump { .. }
            | Step::End
            | Step::Call(_)
            | Step::Compare { .. }
            | Step::Transfer(Cell::Scratch { .. })
    )
}

/// The index past the operand's steps that start at `from`.
fn operand_end(steps: &[Located], from: usize) -> usize {
    (from..steps.len())
        .find(|&at| !plain(&steps[at].step))
        .unwrap_or(steps.len())
}

fn copy(steps: &[Located]) -> Vec<Step> {
    steps.iter().map(|located| located.step.clone()).collect()
}

/// The comparison at `at` of `op`, its type, and the index past it and its
/// debug copy.
fn compare(steps: &[Located], at: usize, op: Compare) -> Option<(Num, usize)> {
    match step(steps, at) {
        Some(&Step::Compare { op: found, ty }) if found == op => {
            Some((ty, at + 1 + debug_pair(steps, at + 1)))
        }
        _ => None,
    }
}

fn compare_op(steps: &[Located], at: usize) -> Option<(Compare, Extreme)> {
    match step(steps, at)? {
        Step::Compare {
            op: Compare::Ge, ..
        } => Some((Compare::Ge, Extreme::Max)),
        Step::Compare {
            op: Compare::Le, ..
        } => Some((Compare::Le, Extreme::Min)),
        _ => None,
    }
}

/// Where a function ends: its result is read back from the cell where the
/// jump lands, `e: L LW 10`, or stays there for a later load, a FOR's
/// limit or a divisor (FC84, FB62), which then gets its store as a step.
/// How many steps the end takes, and that store.
fn settle(steps: &[Located], at: usize, cell: &Cell, end: usize) -> Option<(usize, Vec<Step>)> {
    if loads(steps, at, cell) && lands(steps, at, end) {
        Some((1, Vec::new()))
    } else if lands(steps, at, end) {
        Some((0, vec![Step::Transfer(*cell)]))
    } else {
        None
    }
}

/// How a function starts: the first operand stored in `cell`, the steps of
/// the second, the comparison, and the jump on it past the second's store.
struct Head {
    before: Vec<Step>,
    cell: Cell,
    low: Vec<Step>,
    /// The steps that load the second operand, which the arm that stores it
    /// may write again.
    operand: Vec<Step>,
    kind: Extreme,
    num: Num,
    jump_at: usize,
    keep: usize,
}

/// Optimized code loads both operands, compares and stores the one it keeps
/// (oracle mega11 FB50): `>=R; TAK; T LD 2; TAK; JC e`.
fn swapped_head(steps: &[Located], at: usize) -> Option<Head> {
    let (op, kind) = compare_op(steps, at)?;
    let (num, swap) = compare(steps, at, op)?;
    let cell = store(steps, swap + 1)?;
    if step(steps, swap) != Some(&Step::Swap) || step(steps, swap + 2) != Some(&Step::Swap) {
        return None;
    }
    let keep = jump(steps, swap + 3, When::Set)?;
    Some(Head {
        before: Vec::new(),
        cell,
        low: Vec::new(),
        operand: copy(&steps[at.saturating_sub(4)..at]),
        kind,
        num,
        jump_at: swap + 3,
        keep,
    })
}

/// The first operand spilled while the second was computed comes back last,
/// stored again and swapped for the comparison (FC108, `MIN(IN1 := ABS(d),
/// IN2 := ABS(r) * c)`): `L LD 10; T LD 10; TAK; <=R; T LD 14; JC e`. The
/// store of ACCU1 after the comparison is no part of the function.
fn spilled_head(steps: &[Located], at: usize) -> Option<Head> {
    let cell = store(steps, at)?;
    if step(steps, at + 1) != Some(&Step::Swap) {
        return None;
    }
    let (op, kind) = compare_op(steps, at + 2)?;
    let (num, mut jump_at) = compare(steps, at + 2, op)?;
    if store(steps, jump_at).is_some() {
        jump_at += 1;
    }
    let keep = jump(steps, jump_at, When::Set)?;
    Some(Head {
        before: vec![Step::Swap],
        cell,
        low: Vec::new(),
        operand: Vec::new(),
        kind,
        num,
        jump_at,
        keep,
    })
}

/// The first operand staged before the second is loaded. Unoptimized code
/// reloads it, `T LW 14; L LW 14`, and writes the second one's steps twice
/// (oracle mega11 FC431, FC430, FC434); optimized code does so for an
/// operand it computed, `+I; T LW 12; L 1; >=I; JC a; T LW 12`, and keeps
/// the second in ACCU1 (FC305).
fn staged_head(steps: &[Located], at: usize) -> Option<Head> {
    let cell = store(steps, at)?;
    let reloaded = loads(steps, at + 1, &cell);
    // A computed operand is staged once by the compiler for the function
    // it stands in and once by this one (FB308: `+I; T LW 12; L LW 12; T LW
    // 12; L LW 12; L 1; >=I`), where a variable is staged once.
    let twice =
        reloaded && store(steps, at + 2).as_ref() == Some(&cell) && loads(steps, at + 3, &cell);
    let from = at + 1 + usize::from(reloaded) + 2 * usize::from(twice);
    let low_end = operand_end(steps, from);
    let (op, kind) = compare_op(steps, low_end)?;
    let (num, jump_at) = compare(steps, low_end, op)?;
    let keep = jump(steps, jump_at, When::Set)?;
    Some(Head {
        before: Vec::new(),
        cell,
        low: copy(&steps[from..low_end]),
        operand: copy(&steps[from..low_end]),
        kind,
        num,
        jump_at,
        keep,
    })
}

/// The operand's last steps again after the jump, which the arm that
/// stores it loads once more when something between made the accumulators
/// unusable (unoptimized code, or a formal parameter's pointer bound: FB55's
/// `BindFormal; L #par.out_min` and the store `L #par.out_min; T LD 18`):
/// the index past them.
fn again(steps: &[Located], from: usize, operand: &[Step]) -> Option<usize> {
    let end = operand_end(steps, from);
    let repeated = steps[from.min(end)..end]
        .iter()
        .map(|located| &located.step);
    let skipped = operand.len().checked_sub(end - from)?;
    let kept = &operand[skipped..];
    let same = repeated.zip(kept).all(|(a, b)| same_step(a, b));
    same.then_some(end)
}

/// Two steps that load the same operand: a formal's pointer bound again
/// does not keep the pointer it kept the first time (oracle mega11 FC432,
/// `MN := xs[0]` of an unoptimized block).
fn same_step(a: &Step, b: &Step) -> bool {
    match (a, b) {
        (Step::BindFormal { scratch: a, .. }, Step::BindFormal { scratch: b, .. }) => a == b,
        _ => a == b,
    }
}

/// MAX or MIN of the two values in the accumulators, or LIMIT, which goes
/// on to the upper bound when the value is no less than the lower:
/// `>=I; TAK; T LW 10; TAK; JC a; T LW 10; JU e; a: L LW 10; L 64; <=I; JC
/// e; T LW 10; e: L LW 10` (oracle mega11 FC413).
fn extreme(steps: &[Located], at: usize) -> Option<Found> {
    let head = swapped_head(steps, at)
        .or_else(|| spilled_head(steps, at))
        .or_else(|| staged_head(steps, at))?;
    let Head {
        before,
        cell,
        low,
        operand,
        kind,
        num,
        jump_at,
        keep,
    } = head;
    let cell = &cell;
    let store_at = again(steps, jump_at + 1, &operand)?;
    if store(steps, store_at).as_ref() != Some(cell) {
        return None;
    }
    let after = store_at + 1;
    if let Some((taken, tail)) = settle(steps, after, cell, keep) {
        return Some(Found {
            before,
            step: Step::Extreme {
                kind,
                num,
                low,
                high: Vec::new(),
            },
            after: tail,
            len: after + taken - at,
        });
    }
    if kind != Extreme::Max {
        return None;
    }
    // LIMIT: a value under the lower bound is the result.
    let end = jump(steps, after, When::Always)?;
    let upper = after + 1;
    if !loads(steps, upper, cell) || !lands(steps, upper, keep) {
        return None;
    }
    let high_end = operand_end(steps, upper + 1);
    let high = copy(&steps[upper + 1..high_end]);
    let (_, at_jump) = compare(steps, high_end, Compare::Le)?;
    if jump(steps, at_jump, When::Set)? != end {
        return None;
    }
    let store_at = again(steps, at_jump + 1, &high)?;
    if store(steps, store_at).as_ref() != Some(cell) {
        return None;
    }
    let (taken, tail) = settle(steps, store_at + 1, cell, end)?;
    Some(Found {
        before,
        step: Step::Extreme {
            kind: Extreme::Limit,
            num,
            low,
            high,
        },
        after: tail,
        len: store_at + 1 + taken - at,
    })
}

/// SEL: a jump on the condition over two arms that each store their
/// operand, `JC a; L #b; T LW 2; JU e; a: L #a; T LW 2; e: L LW 2` for
/// `SEL(G := a > b, IN0 := b, IN1 := a)` (oracle mega11 FC79). A jump when
/// the condition holds goes to the arm of IN1; JCN to the arm of IN0.
fn select(steps: &[Located], at: usize) -> Option<Found> {
    let (when, target) = match step(steps, at)? {
        &Step::Jump {
            when: when @ (When::Set | When::Clear),
            target,
        } => (when, target),
        _ => return None,
    };
    let fall_end = operand_end(steps, at + 1);
    let cell = store(steps, fall_end)?;
    let end = jump(steps, fall_end + 1, When::Always)?;
    let jumped = fall_end + 2;
    if !lands(steps, jumped, target) {
        return None;
    }
    let jumped_end = operand_end(steps, jumped);
    if store(steps, jumped_end).as_ref() != Some(&cell) {
        return None;
    }
    let (taken, tail) = settle(steps, jumped_end + 1, &cell, end)?;
    let fall = copy(&steps[at + 1..fall_end]);
    let jumped = copy(&steps[jumped..jumped_end]);
    let (zero, one) = match when {
        When::Set => (fall, jumped),
        _ => (jumped, fall),
    };
    Some(Found {
        before: Vec::new(),
        step: Step::Select { zero, one },
        after: tail,
        len: jumped_end + 1 + taken - at,
    })
}
