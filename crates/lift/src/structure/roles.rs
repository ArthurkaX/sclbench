//! What each block is to the templates, read once from the walk's marks
//! before the parse: a bare `JU` that a jump stopped on or one the
//! compiler left behind, and the `JU` over code no jump reaches, an IF
//! whose condition the compiler folded to FALSE (`Lifted::dead`,
//! `Lifted::unreached`, set by `exec::walk`). The parser reads these marks
//! only through the roles.

use crate::exec::{Lifted, LiftedExit};

/// A block that is a `JU` alone, no statements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Bare {
    /// A jump reaches it: one the compiler threaded stopped there, so it
    /// ends a statement nested further in (`Parser::lands`), or it is the
    /// `JU` of a folded IF.
    Live(usize),
    /// No jump reaches it: the compiler threaded every jump to it on to
    /// its target and left it behind (oracle lift6 FC 1857).
    Orphan(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Role {
    pub(super) bare: Option<Bare>,
    /// The block right after this one starts code no jump reaches: this
    /// one is the head of a fold, its `JU` the folded IF's (the walk
    /// starts such code only after a `JU`, `Walk::folded_entry`).
    pub(super) fold: Option<Fold>,
    /// An orphan in a run of orphans to one target whose last one heads a
    /// fold: that last one. The others end statements before the folded
    /// IF (`JU A7d5; JU A7d5; L DBD 14; ..`, `Parser::folded_elsif`).
    pub(super) run_head: Option<usize>,
}

/// The code no jump reaches after a fold's head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Fold {
    /// The first block after it that the walk did not mark: the code the
    /// walk started there, or a block falling from it or jumped to from
    /// it. `None` when the marked code runs to the end.
    pub(super) past: Option<usize>,
}

impl Role {
    /// Where an orphan `JU` goes.
    pub(super) fn orphan(&self) -> Option<usize> {
        match self.bare {
            Some(Bare::Orphan(target)) => Some(target),
            _ => None,
        }
    }

    /// Where a live bare `JU` goes.
    pub(super) fn live(&self) -> Option<usize> {
        match self.bare {
            Some(Bare::Live(target)) => Some(target),
            _ => None,
        }
    }

    pub(super) fn heads_fold(&self) -> bool {
        self.fold.is_some()
    }
}

/// The role of each block of `blocks`, in order.
pub(super) fn of(blocks: &[Lifted]) -> Vec<Role> {
    let mut roles = blocks
        .iter()
        .enumerate()
        .map(|(at, block)| Role {
            bare: bare(block),
            fold: fold_after(blocks, at),
            run_head: None,
        })
        .collect::<Vec<_>>();
    for at in (0..roles.len()).rev() {
        let Some(target) = roles[at].orphan() else {
            continue;
        };
        roles[at].run_head = if roles[at].heads_fold() {
            Some(at)
        } else {
            roles
                .get(at + 1)
                .filter(|next| next.orphan() == Some(target))
                .and_then(|next| next.run_head)
        };
    }
    roles
}

/// The fold the jump in block `at` heads: the code no jump reaches starts
/// right after a live jump even when the compiler left its own `JU` in
/// between, `JU A7df; JU A7e0; <folded ELSIF>; <the ELSIF's ELSE>` (the
/// pairwise fuzzer, seed 1231's FC20306). An orphan's run is `run_head`'s,
/// so an orphan heads a fold only when the code starts right after it.
fn fold_after(blocks: &[Lifted], at: usize) -> Option<Fold> {
    let head = blocks.get(at)?;
    if head.unreached {
        return None;
    }
    let mut first = at + 1;
    // A jump that is not an orphan looks past every dead one; an orphan
    // looks past a dead `JU` that goes elsewhere, which the compiler wrote
    // for a statement of the code this one skips (`JU A7d4; JU A7d5;
    // <folded arm>; A7d4:` for `IF TRUE THEN ..; ELSE IF FALSE THEN ..`),
    // but not past one of its own run, which `run_head` speaks for.
    let own = match bare(head) {
        Some(Bare::Orphan(target)) => Some(target),
        _ => None,
    };
    while blocks.get(first).is_some_and(|next| {
        !next.unreached
            && match bare(next) {
                Some(Bare::Orphan(target)) => own != Some(target),
                _ => false,
            }
    }) {
        first += 1;
    }
    blocks.get(first).filter(|next| next.unreached)?;
    Some(Fold {
        past: (first + 1..blocks.len()).find(|&past| !blocks[past].unreached),
    })
}

fn bare(block: &Lifted) -> Option<Bare> {
    // The walk marks a lone `JU` dead and nothing else (`Walk::dead`), so
    // an orphan is exactly a dead block.
    debug_assert!(
        !block.dead || block.stmts.is_empty() && matches!(block.exit, LiftedExit::Goto(_))
    );
    match block.exit {
        LiftedExit::Goto(target) if block.stmts.is_empty() => Some(match block.dead {
            true => Bare::Orphan(target),
            false => Bare::Live(target),
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ast::Stmt, exec::ScratchWords};

    /// A block of the walk: its exit, whether it holds a statement, and
    /// the walk's marks.
    struct Row {
        exit: LiftedExit,
        code: bool,
        dead: bool,
        unreached: bool,
    }

    fn lifted(rows: &[Row]) -> Vec<Lifted> {
        rows.iter()
            .enumerate()
            .map(|(at, row)| Lifted {
                stmts: if row.code { vec![Stmt::Return] } else { vec![] },
                exit: row.exit.clone(),
                offset: at,
                latch: None,
                dead: row.dead,
                unreached: row.unreached,
                scratch: ScratchWords::default(),
                kept_addend: false,
                cleared: false,
                guard: false,
            })
            .collect()
    }

    const fn row(exit: LiftedExit, code: bool, dead: bool, unreached: bool) -> Row {
        Row {
            exit,
            code,
            dead,
            unreached,
        }
    }

    /// `JU A7d5; JU A7d5; L DBD 14; T DBD 14; A7d5:` after a THEN ending
    /// in a loop (the pairwise fuzzer, seed 887's FB20556): two orphans,
    /// the second the head; a live `JU` over folded code heads it too.
    #[test]
    fn a_run_of_orphans_has_its_last_for_the_head() {
        use LiftedExit::{End, Fall, Goto};
        let blocks = lifted(&[
            row(Fall, true, false, false),
            row(Goto(5), false, true, false),
            row(Goto(5), false, true, false),
            row(Fall, true, false, true),
            row(Goto(5), true, false, false),
            row(Goto(7), false, false, false),
            row(End, true, false, true),
            row(End, true, false, false),
        ]);
        let roles = of(&blocks);
        let heads = roles.iter().map(|role| role.run_head).collect::<Vec<_>>();
        assert_eq!(
            heads,
            [None, Some(2), Some(2), None, None, None, None, None]
        );
        let bare = roles.iter().map(|role| role.bare).collect::<Vec<_>>();
        assert_eq!(
            bare,
            [
                None,
                Some(Bare::Orphan(5)),
                Some(Bare::Orphan(5)),
                None,
                None,
                Some(Bare::Live(7)),
                None,
                None,
            ]
        );
        let folds = roles.iter().map(|role| role.fold).collect::<Vec<_>>();
        assert_eq!(
            folds,
            [
                // The live block before the orphans looks past them.
                Some(Fold { past: Some(4) }),
                None,
                Some(Fold { past: Some(4) }),
                None,
                None,
                Some(Fold { past: Some(7) }),
                None,
                None,
            ]
        );
    }

    /// A dead `JU` in front of the code a fold skips that goes elsewhere
    /// than the fold: `JU A7d4; JU A7d5; <the fold>; A7d4:` (oracle
    /// fz1122s1431 FB21102). The first heads the fold, the second its own
    /// code; a jump of the same run is what `run_head` speaks for.
    #[test]
    fn an_orphan_looks_past_a_jump_to_another_target() {
        use LiftedExit::{End, Fall, Goto};
        let blocks = lifted(&[
            row(Fall, true, false, false),
            row(Goto(5), false, true, false),
            row(Goto(4), false, true, false),
            row(Fall, true, false, true),
            row(Fall, true, false, true),
            row(End, true, false, false),
        ]);
        let roles = of(&blocks);
        assert_eq!(roles[1].fold, Some(Fold { past: Some(5) }));
        assert_eq!(roles[2].fold, Some(Fold { past: Some(5) }));
    }

    /// A folded branch whose own `JU` the compiler left in front of the next
    /// arm: `JU A7df; JU A7e0; <folded ELSIF>; <ELSE>; A7df:` (the pairwise
    /// fuzzer, seed 1231's FC20306). The live jump heads the fold past the
    /// dead one, and the dead one heads nothing.
    #[test]
    fn a_live_jump_heads_the_fold_past_a_dead_one() {
        use LiftedExit::{End, Fall, Goto};
        let blocks = lifted(&[
            row(Fall, true, false, false),
            row(Goto(5), false, false, false),
            row(Goto(4), false, true, false),
            row(Fall, true, false, true),
            row(Fall, true, false, true),
            row(End, true, false, false),
        ]);
        let roles = of(&blocks);
        let folds = roles.iter().map(|role| role.fold).collect::<Vec<_>>();
        assert_eq!(
            folds,
            [
                None,
                Some(Fold { past: Some(5) }),
                // The dead `JU` of the folded ELSIF heads the code it wrote,
                // as any orphan does.
                Some(Fold { past: Some(5) }),
                None,
                None,
                None,
            ]
        );
    }
}
