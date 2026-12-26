//! Fail-closed: every bounds check taken out stands for a subscript of
//! the lifted text. With `Scl_MonitorArrayLimits` the compiler checks each
//! variable subscript of each element the source names, so a check whose
//! index reaches no element of the lifted text means an element was lost:
//! its address went into a cell nothing reads, or nowhere. The text would
//! compile to code without the check and the element, as `count_out := 0`
//! did for `count_out := stock_vals[slot_in] * 0` in a WHILE (oracle lift808
//! FB25127, before the folded element of a dead index was found there). The
//! rules that read the checks ([`super::FlagHint::DeadIndex`],
//! [`super::FlagHint::FoldedElement`]) decide where an index goes; this
//! counts what came out, whatever rule took it.

use super::CheckedIndex;
use crate::ast::{Block, Expr, each_expr};
use crate::error::{Reason, Unsupported};

/// A variable subscript of the lifted text and the bounds it may be
/// checked against: those of its dimension in each array of its name;
/// none known (an absolute address, a name no array has, `DW[i]` through a
/// DB number) takes any check, also one of bounds no array declares.
struct Slot {
    bounds: Option<Vec<(i32, i32)>>,
}

impl Slot {
    fn answers(&self, check: &CheckedIndex) -> bool {
        match (&self.bounds, check.bounds) {
            (Some(bounds), Some(checked)) => bounds.contains(&checked),
            _ => true,
        }
    }
}

/// Refuses `block` when a check of `checked` is left without a variable
/// subscript of its bounds in the body: each check takes a subscript of its
/// own, as each subscript the source writes has its own check. A check of
/// bounds no array of the frame declares is left so when only named arrays
/// could take it: the block was compiled against an older declaration of a
/// global DB (a real upload's FC checks `Bytes_Count` up to 30, its DB
/// declares 1..20), and its source compiled now checks the bounds of now,
/// other code; a copy keeps it.
pub(crate) fn every_check_indexed(
    block: &Block,
    checked: &[CheckedIndex],
    arrays: impl Fn(&str) -> Vec<Vec<(i32, i32)>>,
    declares_bounds: impl Fn((i32, i32)) -> bool,
) -> Result<(), Unsupported> {
    if checked.is_empty() {
        return Ok(());
    }
    let Some(check) = unanswered(checked, &slots(block, arrays)) else {
        return Ok(());
    };
    let reason = match check.bounds {
        Some(bounds) if !declares_bounds(bounds) => Reason::StaleBounds {
            lower: bounds.0,
            upper: bounds.1,
        },
        _ => Reason::LostElement,
    };
    Err(Unsupported::at(check.offset, reason))
}

/// The first check, in order, that no slot is left for once the checks
/// before it took theirs.
fn unanswered<'c>(checked: &'c [CheckedIndex], slots: &[Slot]) -> Option<&'c CheckedIndex> {
    let mut owner: Vec<Option<usize>> = vec![None; slots.len()];
    checked.iter().enumerate().find_map(|(at, check)| {
        let mut seen = vec![false; slots.len()];
        (!take(at, checked, slots, &mut owner, &mut seen)).then_some(check)
    })
}

/// The variable subscripts of the body, each with the bounds of its
/// dimension. A subscript's dimension is its place among all the element's
/// subscripts, `tabs[k].arr[i]` takes dimensions 0 and 1 of its projection.
fn slots(block: &Block, arrays: impl Fn(&str) -> Vec<Vec<(i32, i32)>>) -> Vec<Slot> {
    let mut slots = Vec::new();
    each_expr(&block.body, &mut |expr| match expr {
        Expr::Index { array, groups } => {
            let subscripts = groups.iter().flat_map(|group| &group.subscripts);
            for (dim, subscript) in subscripts.enumerate() {
                if matches!(subscript, Expr::Int(_)) {
                    continue;
                }
                let bounds: Vec<(i32, i32)> = arrays(array)
                    .into_iter()
                    .filter_map(|dims| dims.get(dim).copied())
                    .collect();
                slots.push(Slot {
                    bounds: (!bounds.is_empty()).then_some(bounds),
                });
            }
        }
        Expr::Through { subscripts, .. } => {
            let variable = subscripts.iter().filter(|sub| !matches!(sub, Expr::Int(_)));
            slots.extend(variable.map(|_| Slot { bounds: None }));
        }
        _ => {}
    });
    slots
}

/// Finds check `at` a slot of its own, moving the checks that hold the
/// slots it may take to others (a bipartite matching by augmenting paths).
fn take(
    at: usize,
    checked: &[CheckedIndex],
    slots: &[Slot],
    owner: &mut [Option<usize>],
    seen: &mut [bool],
) -> bool {
    for slot in 0..slots.len() {
        if seen[slot] || !slots[slot].answers(&checked[at]) {
            continue;
        }
        seen[slot] = true;
        let free = match owner[slot] {
            None => true,
            Some(other) => take(other, checked, slots, owner, seen),
        };
        if free {
            owner[slot] = Some(at);
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks by their bounds against slots by the bounds they may have
    /// (`None`: any), and the offset of the check left over. A slot two
    /// checks could take goes to the one only it answers.
    #[test]
    fn each_check_takes_a_slot_of_its_bounds() {
        type Row = (
            &'static [Option<(i32, i32)>],
            &'static [Option<&'static [(i32, i32)]>],
            Option<usize>,
        );
        let rows: &[Row] = &[
            (&[Some((1, 4))], &[Some(&[(1, 4)])], None),
            (&[Some((1, 4))], &[], Some(0)),
            (&[Some((1, 4))], &[Some(&[(0, 9)])], Some(0)),
            (&[Some((1, 4))], &[None], None),
            (&[None], &[Some(&[(0, 9)])], None),
            (&[Some((1, 4)), Some((1, 4))], &[Some(&[(1, 4)])], Some(1)),
            (
                &[Some((1, 4)), Some((0, 9))],
                &[Some(&[(1, 4)]), Some(&[(1, 4)])],
                Some(1),
            ),
            (
                &[None, Some((1, 4))],
                &[Some(&[(1, 4)]), Some(&[(0, 9)])],
                None,
            ),
            (
                &[Some((1, 4)), Some((0, 9))],
                &[Some(&[(1, 4), (0, 9)]), Some(&[(1, 4)])],
                None,
            ),
        ];
        for (number, (checks, slots, left)) in rows.iter().enumerate() {
            let checked: Vec<CheckedIndex> = checks
                .iter()
                .enumerate()
                .map(|(offset, &bounds)| CheckedIndex { offset, bounds })
                .collect();
            let slots: Vec<Slot> = slots
                .iter()
                .map(|bounds| Slot {
                    bounds: bounds.map(<[(i32, i32)]>::to_vec),
                })
                .collect();
            let found = unanswered(&checked, &slots).map(|check| check.offset);
            assert_eq!(found, *left, "row {number}");
        }
    }
}
