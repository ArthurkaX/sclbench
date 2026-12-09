//! An IF whose condition the compiler folded: FALSE, which is a `JU` over
//! code no jump reaches (oracle lift454 FC10510), or TRUE, whose dead ELSE
//! the `JU` behind it names (`folded_then`). Which of the folds a dead
//! `JU` is, and where the IF it opens ends, its JCN threaded past other
//! `JU`s or stopping at them.

use super::{Parser, emit, numbered};
use crate::{
    ast::{Expr, Stmt},
    exec::LiftedExit,
};

impl Parser<'_> {
    /// A folded IF FALSE without ELSE after the statements of block `at`,
    /// `A; IF FALSE THEN B; END_IF`, is `IF TRUE THEN A; ELSE B; END_IF`
    /// when the labels' numbers say so: the two are the same code, but the
    /// IF TRUE takes the label of its ELSE before A and the end's after it,
    /// so the labels from B on are one further (`numbered`). `count` is
    /// the number the next label takes after A. The label at the `JU`'s
    /// target names the last one placed there: `x := x + 1; JU A7d1`, the
    /// ELSIF `JCN A7d2` and its ELSE's `JCN A7d3` in `IF w = (w AND w)
    /// THEN .. ELSIF d THEN .. ELSE .. END_IF` (oracle lift522 FC12945),
    /// which as IF FALSE would be named A7d0, the IF's own label. Where
    /// the target is past the sequence, an enclosing IF's end may be named
    /// there by a later label, and nothing is told.
    pub(super) fn folded_then(
        &self,
        at: usize,
        target: usize,
        (count, gap): (Option<u32>, Option<usize>),
        stmt: Stmt,
        stmts: &mut Vec<Stmt>,
    ) -> Stmt {
        let Stmt::If {
            cond: Expr::Bool(false),
            then,
            otherwise: None,
            ..
        } = &stmt
        else {
            return stmt;
        };
        let (Some(count), Some(seen)) = (count, self.numbers[target]) else {
            return stmt;
        };
        let head = self.blocks[target].latch.is_some();
        let seen = u32::from(seen);
        // The unseen label before a loop of A is counted already: as IF
        // FALSE the fold would take one more.
        let (form, first) = match gap {
            Some(gap) => (
                numbered::folded_form(then, count - 1, seen, head, self.continue_label()),
                Some(gap),
            ),
            None => (
                numbered::folded_form(then, count, seen, head, self.continue_label()),
                stmts.len().checked_sub(self.own(at).max(1)),
            ),
        };
        let (Some(form), Some(first)) = (form, first) else {
            return stmt;
        };
        if stmts.is_empty()
            || stmts[first..]
                .iter()
                .any(|stmt| matches!(stmt, Stmt::Label(_)))
        {
            return stmt;
        }
        let live = stmts.split_off(first);
        let otherwise = match (form, then.as_slice()) {
            (
                numbered::Folded::Chained,
                [
                    Stmt::If {
                        cond,
                        then,
                        otherwise,
                        ..
                    },
                ],
            ) => vec![Stmt::If {
                cond: cond.clone(),
                then: then.clone(),
                otherwise: otherwise.clone(),
                chained: true,
            }],
            _ => then.clone(),
        };
        Stmt::If {
            cond: Expr::Bool(true),
            then: live,
            otherwise: Some(otherwise),
            chained: false,
        }
    }

    /// A folded IF FALSE with ELSE whose THEN ends in a folded IF FALSE
    /// jumping to where the ELSE starts is two folded IFs, the dead ELSE
    /// of an `IF TRUE` and an `IF FALSE THEN .. ELSIF`: `A; IF TRUE THEN B;
    /// ELSE C; END_IF; IF FALSE THEN D; ELSIF b THEN ..` is `A; B; JU t; C;
    /// JU t; D; JU end; t: A #b ..`, where `IF FALSE THEN C; IF FALSE THEN
    /// D; END_IF; ELSE ..` jumps from C's end to the end (oracle lift524
    /// FC12952, with ELSE FC12955, in a FOR FC12956; FC12953 written so).
    /// The `IF TRUE` takes the statements of block `at`, or the last one
    /// before it: either compiles to the same code.
    pub(super) fn folded_else(
        &self,
        at: usize,
        target: usize,
        stmt: Stmt,
        stmts: &mut Vec<Stmt>,
    ) -> Stmt {
        let Stmt::If {
            cond: Expr::Bool(false),
            then,
            otherwise: Some(rest),
            ..
        } = &stmt
        else {
            return stmt;
        };
        let Some((
            Stmt::If {
                cond: Expr::Bool(false),
                then: dead,
                otherwise: None,
                ..
            },
            before,
        )) = then.split_last()
        else {
            return stmt;
        };
        let splits = (at + 1..target.saturating_sub(1)).any(|block| {
            matches!(self.blocks[block].exit, LiftedExit::Goto(to) if to == target)
                && self.roles[block].heads_fold()
        });
        let own = self.own(at).max(1);
        if before.is_empty()
            || !splits
            || stmts.len() < own
            || stmts[stmts.len() - own..]
                .iter()
                .any(|stmt| matches!(stmt, Stmt::Label(_)))
        {
            return stmt;
        }
        let live = stmts.split_off(stmts.len() - own);
        stmts.push(Stmt::If {
            cond: Expr::Bool(true),
            then: live,
            otherwise: Some(before.to_vec()),
            chained: false,
        });
        let otherwise = match rest.as_slice() {
            [
                Stmt::If {
                    cond,
                    then,
                    otherwise,
                    ..
                },
            ] => vec![Stmt::If {
                cond: cond.clone(),
                then: then.clone(),
                otherwise: otherwise.clone(),
                chained: true,
            }],
            _ => rest.clone(),
        };
        Stmt::If {
            cond: Expr::Bool(false),
            then: dead.clone(),
            otherwise: Some(otherwise),
            chained: false,
        }
    }

    /// A folded IF FALSE whose THEN is an IF with ELSE is the dead ELSIF
    /// of a folded `IF TRUE THEN .. ELSIF ..`, the statements of block `at`
    /// its THEN, when the jumps out of it go where the live `JU` goes past
    /// the end (its last block's `JU` is the way out of the arm or the
    /// IF around, not one of them): an ELSIF chain lets them go on, a THEN of an IF without
    /// ELSE or an `ELSE IF` stops them at its end, a CASE arm's `JU`
    /// (oracle lift522 FC12942, chained; FC12943 `ELSE IF` and FC12944 IF
    /// FALSE stop). Where the end is the `JU`'s target the two are the
    /// same code, told by the labels' numbers only (`folded_then`: FC12945
    /// against FC12947).
    pub(super) fn folded_true(
        &self,
        at: usize,
        target: usize,
        after: usize,
        stmt: Stmt,
        stmts: &mut Vec<Stmt>,
    ) -> Stmt {
        let Stmt::If {
            cond: Expr::Bool(false),
            then,
            otherwise: None,
            ..
        } = &stmt
        else {
            return stmt;
        };
        let [
            Stmt::If {
                cond,
                then: inner,
                otherwise: rest,
                ..
            },
        ] = then.as_slice()
        else {
            return stmt;
        };
        let goes_on = match rest.as_deref() {
            Some(rest) if !emit::without_else(rest) => {
                after < self.blocks.len()
                    && after != target
                    && self.blocks[at + 1..after - 1].iter().any(|block| {
                        matches!(block.exit, LiftedExit::Goto(to) | LiftedExit::Branch { target: to, .. } if to == target)
                    })
            }
            // Without ELSE the chain's last JCN is threaded past the `JU`
            // that ends the IF, where the live `JU` stops; a nested IF's
            // JCN stops there too: `JU A7e3; ..; JCN A7dd; ..; A7e3: JU
            // A7dd` at the end of a WHILE's body (oracle lift735; the
            // pairwise fuzzer, seed 307's FC20520); a chain of ELSIFs
            // without ELSE ends alike, its last JCN threaded on (lift735
            // FC16545 `JCN A7d4; ..; JU A7d3; A7d4: ..; JCN A7d0; ..; A7d3:
            // JU A7d0`).
            _ => {
                after == target
                    && self.blocks[at + 1..after].iter().any(|block| {
                        matches!(block.exit, LiftedExit::Branch { target: to, .. } if to != after && self.same(to, after))
                    })
            }
        };
        if !goes_on {
            return stmt;
        }
        let own = self.own(at).min(stmts.len());
        let then = stmts.split_off(stmts.len() - own);
        let elsif = Stmt::If {
            cond: cond.clone(),
            then: inner.clone(),
            otherwise: rest.clone(),
            chained: true,
        };
        Stmt::If {
            cond: Expr::Bool(true),
            then,
            otherwise: Some(vec![elsif]),
            chained: false,
        }
    }

    /// The ELSE of an IF ending in a folded IF FALSE whose dead code is
    /// closed by a `JU` of its own is an `ELSIF TRUE` (see the tests).
    pub(super) fn folded_elsif_true(&self, stmts: &mut Vec<Stmt>, from: usize, end: usize) {
        let Some((
            Stmt::If {
                cond: Expr::Bool(false),
                then,
                otherwise: None,
                ..
            },
            before,
        )) = stmts.split_last()
        else {
            return;
        };
        let (before, dead) = (before.to_vec(), then.clone());
        // The dead ELSE the compiler wrote ends in a `JU` of its own, to
        // where the IF goes on; a plain ELSE that happens to end in a
        // folded IF FALSE falls where the IF ends (oracle lift729 FC16485).
        if before.is_empty()
            || end <= from + 1
            || !matches!(self.blocks[end - 1].exit, LiftedExit::Goto(_))
            || !self.blocks[from..end].iter().any(|block| block.unreached)
        {
            return;
        }
        stmts.truncate(stmts.len() - 1 - before.len());
        stmts.push(Stmt::If {
            cond: Expr::Bool(true),
            then: before,
            otherwise: Some(dead),
            chained: true,
        });
    }

    /// Whether block `at` is the `JU` of an ELSIF whose condition the
    /// compiler folded to FALSE, skipping code no jump reaches to where the
    /// JCN before it goes: the JCN is threaded past it, `A #a; JCN A7d2;
    /// ..; JU A7d3; JU A7d2; L 1; ..; A7d2:` is `IF a THEN .. ELSIF FALSE
    /// THEN ..` (oracle lift454 FC10515); in a loop `ELSIF FALSE THEN
    /// EXIT` skips a dead EXIT to the latch (lift460 FC10574). At the end
    /// of a loop's body the JCN goes to the header, past the latch, and
    /// so does the `JU`: `JU A7e1; JU A7de; L #n; T #kidx; A7e1: JU A7de`
    /// (the pairwise fuzzer, seed 38's FC20011).
    pub(super) fn folds(&self, at: usize, target: usize) -> bool {
        // A live `JU` there ends a THEN whose ELSE was folded away, `IF
        // TRUE THEN .. ELSE .. END_IF` (lift453 FB10500).
        let Some(skip) = self.roles[at].orphan() else {
            return false;
        };
        self.same(skip, target)
            && (skip != at + 1 && self.roles[at].heads_fold()
                || self.folds_jump(at, skip, self.blocks.len()))
    }

    /// Whether the `JU target` ending block `at` skips a dead EXIT or
    /// CONTINUE to another loop target, landing on a block that leads to
    /// `target` itself, the latch or the code after the IF (`JU A7d2; JU
    /// A7d1; A7d2:` at the start of a WHILE, lift460 FC10573): `JU inc; JU
    /// inc` is CONTINUE and the end of a THEN (lift7h FC 1872), not this.
    /// A third dead `JU` there is the WHILE's latch after the folded IF's
    /// CONTINUE, `JU head; JU head; JU head` for `IF FALSE THEN CONTINUE;
    /// END_IF` at the end of the body (oracle lift511 FC11961), where a
    /// CONTINUE alone is two.
    pub(super) fn folds_jump(&self, at: usize, target: usize, to: usize) -> bool {
        at + 2 <= to
            && self.roles[at + 1].orphan().is_some_and(|skipped| {
                self.jump(skipped).is_some()
                    && (!self.same(skipped, target)
                        || at + 2 < to
                            && self.roles[at + 2]
                                .orphan()
                                .is_some_and(|latch| self.same(latch, target)))
            })
            && self.same(at + 2, target)
    }

    /// Whether block `start` is the `JU` of an IF folded to FALSE right
    /// after the IF opened at block `at`, where jumps of its THEN stop: the
    /// IF's JCN is threaded past the `JU` to where it goes, and the ends of
    /// the statements last in the THEN stay at it, `JCN A7d4; ..; JCN
    /// A7d3; L 3; T #ko; A7d3: JU A7d4; CLR; A L 0.1; SAVE; BEU; A7d4:` for
    /// `IF xa THEN ..; IF xd THEN ko := 3; END_IF; END_IF; IF xe XOR xe
    /// THEN RETURN; END_IF` (oracle lift694 FC15383-FC15397; the pairwise
    /// fuzzer, seed 188's FC20233). In the THEN such an IF has those ends
    /// threaded past it too. Where an enclosing THEN ends right after the
    /// folded IF, its `JU` to where the JCN goes is dead past the folded
    /// code (`dead_then_end`) and nothing need stop at the folded `JU`;
    /// where the folded IF has an ELSE the JCN lands at (`folded_else`
    /// below), nothing need either. A jump of the THEN threaded past the
    /// folded `JU` says the IF goes on past it (`threaded` below).
    pub(super) fn folded_after(&self, at: usize, start: usize, target: usize) -> bool {
        let reached = (at + 1..start).any(|from| {
            matches!(self.blocks[from].exit,
                LiftedExit::Goto(to) | LiftedExit::Branch { target: to, .. } if to == start)
        });
        // The ends of the statements last in the THEN would stop at the
        // folded `JU` (the emitter's `if_stmt` fences them): a jump of the
        // THEN that goes on past it, not out of a loop, ends a statement
        // that goes on past the folded IF, inside the same THEN. `IF NOT
        // (NOT outbo6) THEN IF outbo6 XOR outbo6 THEN IF .. ELSIF .. ELSE ..
        // END_IF; END_IF; IF inbo5 XOR inbo5 THEN RETURN; END_IF; END_IF` is
        // `JCN A7fa; JU A7fa; ..; JU A7fd; ..; A7fd: JU A7fa; CLR; ..; BEU;
        // A7fa:`, the first folded IF's own `JU` threaded past the second
        // (the pairwise fuzzer, seed 439's FB20264).
        let threaded = (at + 1..start).any(|from| {
            matches!(self.blocks[from].exit,
                LiftedExit::Goto(to) | LiftedExit::Branch { target: to, .. }
                    if to > start && self.same(to, target) && self.jump(to).is_none())
        });
        // The folded code ends with the `JU` of a THEN past `target`: the
        // folded IF has an ELSE there, which is not this IF's ELSE, as no
        // `JU` inside a THEN goes to its own IF's ELSE; so this IF ends at
        // the folded `JU`, its JCN threaded past it. `IF NOT outbo12 OR
        // outbo12 THEN tmpbo19 := ..; END_IF; IF FALSE THEN ..; ELSIF NOT
        // outbo12 THEN ..` is `JCN A7e8; ..; = #tmpbo19; JU A7e8; ..; BEU;
        // JU A7ed; A7e8: CLR`, where taking A7e8 for this IF's ELSE made the
        // ELSIF one of this IF, which never runs (seed 1271's FB20646). A
        // folded `JU` opening the IF is the THEN's end of an `IF TRUE`
        // whose dead ELSE comes before the folded IF: `folded_else` makes
        // the two IFs of it (lift524 FC12952).
        let folded_else = matches!(self.blocks[at].exit, LiftedExit::Branch { .. })
            && target > start + 1
            && matches!(self.blocks[target - 1].exit,
                LiftedExit::Goto(end) if end > target && self.jump(end).is_none());
        // Unless the folded IF is the THEN's last statement, the `JU` must
        // land where the folded code it skips ends: FC20908's `JU A7e0`
        // skips one dead block and lands on the CASE's end, past the folded
        // code ending before the ELSE at A7df, so that `JU` is the arm's
        // own, not a folded IF's. A THEN's last statement is the other way
        // round -- there the `JU` goes past the folded code to the THEN's
        // end (lift730 FC16491, FC16493, FC16499, FC16501; the pairwise
        // fuzzer, seed 551's FC20521 and seed 1271's FB20646).
        let dead_end = self.dead_then_end(start, target);
        let lands_on_the_fold = dead_end
            || folded_else
            || self.roles[start]
                .fold
                .and_then(|fold| fold.past)
                .is_some_and(|past| past == target);
        self.roles[start].live() == Some(target)
            && self.roles[start].heads_fold()
            && lands_on_the_fold
            && !threaded
            && (reached || dead_end || folded_else)
    }

    /// Whether the code no jump reaches after the folded `JU` at `start`
    /// ends with the `JU target` of an enclosing THEN, dead or falling from
    /// that code: the folded IF is the THEN's last statement, after the IF
    /// whose JCN goes past both to `target`. `IF NOT ca THEN IF cb THEN xo
    /// := 1; END_IF; IF cd XOR cd THEN RETURN; END_IF; ELSE ..` is `JCN
    /// A7d3; L 1; T #xo; JU A7d3; A L 0.1; SAVE; BEU; JU A7d3; A7d0:`, and
    /// with the folded IF inside the inner THEN that `JU` would stop at the
    /// outer one, `JU A7d2; ..; A7d2: JU A7d3` (oracle lift730 FC16491,
    /// FC16492, FC16499-FC16502; FC16493 falls into the outer `JU`; the
    /// pairwise fuzzer, seed 563's FC20521).
    pub(super) fn dead_then_end(&self, start: usize, target: usize) -> bool {
        let Some(past) = self.roles[start].fold.and_then(|fold| fold.past) else {
            return false;
        };
        matches!(self.blocks[past - 1].exit, LiftedExit::Goto(to) if self.same(to, target))
            || self.roles[past]
                .orphan()
                .is_some_and(|to| self.same(to, target))
    }

    /// Whether block `at` is a live bare `JU target` over a block no jump
    /// reaches: the jump of an IF whose condition was folded to FALSE.
    pub(super) fn skips_unreached(&self, at: usize, target: usize) -> bool {
        self.roles[at].live() == Some(target) && target > at + 1 && self.roles[at].heads_fold()
    }

    /// Whether the dead `JU` at `end`, over code no jump reaches, is the
    /// folded ELSIF FALSE of an IF in `from..end` whose JCN goes past it to
    /// where it leads: inside the ELSE, not the end of it. `ELSE REPEAT ..
    /// END_REPEAT; IF b THEN .. ELSIF x XOR x THEN .. END_IF; END_IF` at
    /// the end of an ELSIF chain is `A #b; JCN A7d7; ..; JU A7d7; JU A7d7;
    /// L DBD 14; T DBD 14; A7d7:` (the pairwise fuzzer, seed 377's
    /// FC20114), where taking that `JU` for the end left an `IF FALSE`
    /// after the IF, whose JCN would stop at it. A THEN ending in a loop
    /// leaves its own `JU` dead too, the loop's exit threaded past both:
    /// `IF b THEN WHILE .. END_WHILE; ELSIF x XOR x THEN REPEAT ..` is
    /// `JCN A7d5; A7dc: ..; JCN A7d5; ..; JU A7dc; JU A7d5; JU A7d5; A7e0:
    /// ..; JCN A7e0; A7d5:`, the first of the two the THEN's end (oracle
    /// lift752b FB17801-FB17825; the pairwise fuzzer, seed 887's FB20556).
    pub(super) fn folded_elsif(&self, from: usize, end: usize) -> bool {
        let role = self.roles[end];
        let Some(skip) = role.orphan() else {
            return false;
        };
        // Only the head itself or the orphan right before it: a longer run
        // has not been seen.
        role.run_head.is_some_and(|head| head <= end + 1)
            && (from..end).any(|at| {
                matches!(self.blocks[at].exit, LiftedExit::Branch { target, .. } if target == skip)
            })
    }
}
