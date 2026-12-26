//! Where a statement ends: the block a jump to it leads to, dead `JU`s
//! the compiler left to the same place, and the jumps past the end that
//! say it is inside the statement (`joined_end`, `last_end`).

use super::Parser;
use crate::{ast::Stmt, error::Unsupported, exec::LiftedExit};

impl Parser<'_> {
    /// Whether block `at` is the dead `JU` that ends the THEN of a GOTO
    /// loop's IF.
    pub(super) fn ends_goto_then(&self, at: usize) -> bool {
        self.flat.iter().any(|&header| {
            self.blocks[header]
                .latch
                .is_some_and(|latch| latch + 1 == at)
        })
    }

    /// Whether a block in `from..end` branches to `end` itself.
    pub(super) fn branches_to(&self, from: usize, end: usize) -> bool {
        (from..end).any(
            |at| matches!(self.blocks[at].exit, LiftedExit::Branch { target, .. } if target == end),
        )
    }

    /// `branches_to`, except the exit of a WHILE loop that ends the THEN
    /// right before a block of its own at `end - 1`: the loop's latch is
    /// the block before it, and that block is the THEN's `JU` over an empty
    /// ELSE, which the loop's exit is threaded past (oracle lift804 FB1102,
    /// `IF c THEN ..; WHILE .. END_WHILE; ELSE ; END_IF`).
    pub(super) fn branches_to_outside_loops(&self, from: usize, end: usize) -> bool {
        (from..end).any(|at| {
            let block = &self.blocks[at];
            let loop_exit = block.latch.is_some_and(|latch| latch + 2 == end);
            matches!(block.exit, LiftedExit::Branch { target, .. } if target == end) && !loop_exit
        })
    }

    /// Where an IF whose THEN jumps to `join`, or a CASE whose arms do,
    /// ends, its ELSE starting at `otherwise`: at the last block that
    /// leads there; dead `JU`s before it that lead there too end IFs inside
    /// the ELSE (lift7h FC 1872), and the end itself may be a dead `JU` the
    /// jumps were threaded past (lift6 FC 1857, a loop's latch), but not
    /// a live one (`lands`).
    pub(super) fn joined_end(
        &self,
        otherwise: usize,
        join: usize,
        to: usize,
        next: usize,
    ) -> Option<usize> {
        // A live `JU join` past code no jump reaches is a folded IF FALSE
        // after the statement when a jump in the ELSE stops at it: `ELSE
        // WHILE .. END_WHILE; END_IF; IF FALSE THEN RETURN; END_IF` is
        // `JCN A7d3; ..; A7d3: JU A7d4; CLR; ..; BEU; A7d4:`, where inside
        // the ELSE the WHILE's JCN is threaded past a dead `JU` (oracle
        // lift631 FC1231, FC1232). A `JU` that stops there ends an IF
        // nested in the ELSE, whose code no jump reaches is the ELSE of a
        // folded ELSIF TRUE around it (lift428 FB10087). An ELSE without
        // jumps out of it ends there too, the THEN's `JU` threaded past the
        // folded IF's: `IF FALSE THEN .. ELSE iq := 0; END_IF; IF FALSE
        // THEN ..` is `JU A7d0; ..; JU A7d2; A7d0: L 0; T #iq; JU A7d2;
        // ..; A7d2:` (oracle lift649b FC1495, FC1496, FC1498), also with
        // `IF b THEN RETURN; END_IF;` in the ELSE (the pairwise fuzzer,
        // seed 29's FC20046).
        let straight = |end: usize| {
            self.blocks[otherwise..end]
                .iter()
                .all(|block| match block.exit {
                    LiftedExit::Fall | LiftedExit::End => true,
                    LiftedExit::Goto(target) | LiftedExit::Branch { target, .. } => {
                        // The THEN's own `JU` was threaded past the folded
                        // IF's, to where that one goes (oracle fz1125s1601
                        // FB21113): the fold's dead code is the first
                        // unmarked block, right after its head, and the
                        // `JU` goes past it.
                        target > otherwise
                            && (target < end
                                || target == join
                                    && self.roles[end]
                                        .fold
                                        .is_some_and(|fold| fold.past == Some(join))
                                    && self.dead_then_leaves(end, join))
                    }
                })
        };
        // An IF with ELSE nested in the ELSE stops its THEN's `JU` there
        // too, the jumps in the ELSE going no further than it: `ELSE IF b
        // THEN .. ELSE .. END_IF; END_IF; IF FALSE THEN RETURN` is `JU
        // A7d3; A7d2: ..; A7d3: JU A7d4; CLR; ..; BEU; A7d4:` (oracle
        // lift683 FC14951, FC14958; the pairwise fuzzer, seed 87's
        // FC20023), where in the THEN of an ELSIF TRUE that `JU` would go
        // on and a chain's last JCN does.
        let enclosed = |end: usize| {
            self.blocks[otherwise..end]
                .iter()
                .all(|block| match block.exit {
                    LiftedExit::Fall | LiftedExit::End => true,
                    LiftedExit::Goto(target) | LiftedExit::Branch { target, .. } => {
                        target > otherwise && target <= end
                    }
                })
        };
        // The `JU`s of an ELSIF chain without ELSE stop at a folded IF
        // FALSE right after it, where the last branch's JCN goes past:
        // `ELSIF b THEN ..; END_IF; IF FALSE THEN RETURN` is `JU A7d1;
        // A7d0: ..; JCN A7d3; ..; A7d1: JU A7d3; CLR; ..; BEU; A7d3:`
        // (oracle lift683 FC14954, FC14961).
        if join < to
            && let LiftedExit::Goto(past) = self.blocks[join].exit
            && self.skips_unreached(join, past)
            && (otherwise..join).any(|at| {
                matches!(self.blocks[at].exit, LiftedExit::Branch { target, .. } if target == past)
            })
        {
            return Some(join);
        }
        let folded = (otherwise + 1..join.min(to)).find(|&end| {
            let stopped = self.blocks[otherwise..end]
                .iter()
                .any(|block| matches!(block.exit, LiftedExit::Goto(target) if target == end));
            self.skips_unreached(end, join)
                && if stopped {
                    enclosed(end)
                } else {
                    self.branches_to(otherwise, end) || straight(end)
                }
        });
        folded.or_else(|| self.last_end(otherwise, join, to, next))
    }

    pub(super) fn last_end(
        &self,
        otherwise: usize,
        join: usize,
        to: usize,
        next: usize,
    ) -> Option<usize> {
        (otherwise + 1..to)
            .rev()
            .find(|&end| {
                (self.lands(end, join) || self.latch_after_orphan(end, join, to))
                    && !self.latch_back(otherwise, end, join)
                    && !self.jumps_past(otherwise, end, to)
                    && !self.folded_elsif(otherwise, end)
            })
            .or_else(|| self.same(join, next).then_some(to))
    }

    /// Whether the dead block after the fold's head `end` ends in a `JU` past
    /// `join`: the THEN of a folded IF with an ELSIF chain or an ELSE, which
    /// jumps to the chain's end (oracle fz1125s1601 FB21113). A folded IF
    /// without them has a dead THEN that falls into `join` (lift729 FC16484).
    fn dead_then_leaves(&self, end: usize, join: usize) -> bool {
        self.blocks.get(end + 1).is_some_and(|dead| {
            dead.unreached && matches!(dead.exit, LiftedExit::Goto(past) if past > join)
        })
    }

    /// Whether block `end` is the latch of the loop whose head is `join`, last
    /// in the sequence ending at `to`, with the dead `JU` of a THEN right
    /// before it: that `JU` jumps over an ELSE, which is empty (`ELSE ;`),
    /// so the latch the JCNs of the chain go to is where the chain ends
    /// (oracle lift515 FC12914: `JCN A7d4; ..; JU A7d0; JU A7d0; A7d4: JU
    /// A7d0`; FC12913 without ELSE has no dead `JU` there).
    fn latch_after_orphan(&self, end: usize, join: usize, to: usize) -> bool {
        end + 1 == to && self.empty_else_latch(end) == Some(join)
    }

    /// The loop head of the latch at `end` that follows a dead `JU` to the
    /// same head, see [`Self::latch_after_orphan`].
    pub(super) fn empty_else_latch(&self, end: usize) -> Option<usize> {
        let head = self.roles[end].live()?;
        (end > 0
            && self.blocks[head].latch == Some(end)
            && self.roles[end - 1]
                .orphan()
                .is_some_and(|dead| self.same(dead, head)))
        .then_some(head)
    }

    /// Whether block `end` jumps back to `join` inside the ELSE starting at
    /// `otherwise`: it is the latch of a loop that starts at `join`, after
    /// the IF. A WHILE that ends a loop's body with another WHILE goes
    /// from the inner exit straight to its head, and its own latch `JU` is
    /// dead (oracle lift586 FC13472, lift492 FB11418); a loop's head
    /// before the IF is its join and its end (lift515 FC12914).
    pub(super) fn latch_back(&self, otherwise: usize, end: usize, join: usize) -> bool {
        otherwise < join
            && join < end
            && matches!(self.blocks[end].exit, LiftedExit::Goto(head) if head == join)
    }

    /// Whether a block of `from..end` jumps to one of `end + 1..to`: then
    /// `end` is not where the statement starting at `from` ends. The dead
    /// `JU` after an EXIT ending a THEN leads where the IF around ends but
    /// is not its end when the ELSE's code goes on past it (oracle lift413
    /// FB9929: `JCN A7d6; JU A7d1; JU A7d2; A7d6: ..`). A CONTINUE goes
    /// to the loop's increment, past the statement's end but not into a
    /// statement after it: `IF a THEN .. ELSE IF b THEN CONTINUE; END_IF;
    /// END_IF; x := ..` in a FOR (oracle lift480 FC11193).
    pub(super) fn jumps_past(&self, from: usize, end: usize, to: usize) -> bool {
        self.blocks[from..end].iter().any(|block| match block.exit {
            LiftedExit::Goto(target) | LiftedExit::Branch { target, .. } => {
                target > end && target < to && self.jump(target).is_none()
            }
            LiftedExit::Fall | LiftedExit::End => false,
        })
    }

    /// Whether a conditional jump of `from..end` goes between `end` and
    /// `join`, where the dead `JU` at `end` leads: a nested IF's JCN to
    /// its ELSE, so that `JU` is inside the statement starting at `from`.
    /// A JCN threaded to the join itself or past it says nothing.
    pub(super) fn branches_past(&self, from: usize, end: usize, join: usize) -> bool {
        self.blocks[from..end].iter().any(|block| {
            matches!(block.exit, LiftedExit::Branch { target, .. } if target > end && target < join)
        })
    }

    /// Whether a block of `from..end` jumps right past the dead `JU` at
    /// `end` into a loop of the statement, whose latch before `join` goes
    /// back into `from..end`: the `JU` of a folded IF FALSE over its EXIT
    /// or CONTINUE, so `end` is inside the statement. An arm's `JU` to the
    /// CASE's end over a dead ELSE that is EXIT goes on to a latch before
    /// the CASE, `JU A7d2; JU A7d1; A7d2: L #i; ..; JU A7d0` (oracle lift527
    /// FC12999). A REPEAT's latch is its UNTIL's `JCN` back, `JU A7d6; JU
    /// A7d0; A7d6: ..; JCN A7d5` in the last arm without ELSE (oracle
    /// lift731 FC16503, FC16504; the pairwise fuzzer, seed 713's FC20104).
    pub(super) fn skips_past(&self, from: usize, end: usize, join: usize) -> bool {
        let skipped = |at: usize| matches!(self.blocks[at].exit, LiftedExit::Goto(target) if target == end + 1);
        let back = |at: usize| {
            matches!(self.blocks[at].exit,
                LiftedExit::Goto(target) | LiftedExit::Branch { target, .. } if (from..end).contains(&target))
        };
        self.roles[end].orphan().is_some()
            && (from..end).any(skipped)
            && (end + 1..join.min(self.blocks.len())).any(back)
    }

    /// Whether a jump to `target` that the compiler threaded may have
    /// stopped at block `at`: `at` leads to `target`, and is not a live
    /// bare `JU`. Such a `JU` ends a CASE or IF nested further in, which
    /// control falls or jumps into to go on to the end of the enclosing
    /// statement; an outer JCN or `JU` goes past it to that end itself:
    /// a CASE last in an ELSIF branch (lift167 FC 3675, `A7d4: JU A7d0`
    /// is not the end of the outer IF), an IF/ELSIF last in a THEN with
    /// ELSE (lift170 FB 3682, `A7d7: JU A7d0` is not the ELSE of the IF
    /// around).
    pub(super) fn lands(&self, at: usize, target: usize) -> bool {
        // The end of the code, one past the last block, is no `JU`.
        let relay = self.roles.get(at).is_some_and(|role| role.live().is_some());
        self.same(at, target) && (at == target || !relay) && !self.ends_goto_then(at)
    }

    /// Marks an ELSE that is one IF with ELSE as an ELSIF. The compiler
    /// threads the `JU`s that end an ELSIF chain with ELSE past the `JU`
    /// after the chain, and stops at it the `JU` of an IF nested in an
    /// ELSE, where the outer THEN's goes past: the branches of a chain jump
    /// to one place (lift76h FB 2767, lift79 FB 2790, lift80h FC 2800,
    /// 2805). Without that `JU` the bytes are the same.
    pub(super) fn mark_elsif(&self, stmts: &mut [Stmt], head: usize, jump: Option<usize>) {
        if let [
            Stmt::If {
                otherwise: Some(_),
                chained,
                ..
            },
        ] = stmts
        {
            *chained = jump.is_some() && self.then_jumps.get(&head) == jump.as_ref();
        }
    }

    /// Where the ELSE, or the end, of the IF opened at block `at` starts:
    /// at the block the JCN goes to, or else at the first block that leads
    /// where it does; a JCN to where the sequence continues ends the IF with
    /// the sequence, a JCN to the next block has an empty THEN (lift75 FC
    /// 2750, 2753). The bare `JU` of an empty THEN inside leads there too
    /// and is not the ELSE (lift76h FB 2767, FC 2765); a JCN past the
    /// sequence was threaded past the ELSE's dead `JU` (lift6 FC 1857), a
    /// live one ends an IF inside the THEN (`lands`). A dead `JU` the THEN
    /// jumps past is in a statement nested in it: `ELSIF b THEN IF c THEN
    /// RETURN; END_IF; ELSE ..` leaves the dead `JU` of its THEN after the
    /// `BEU` (oracle lift447 FB10405, FB10396 after a FOR's latch). A JCN
    /// threaded back to a loop's head has no ELSE between: a dead `JU` the
    /// THEN jumps past to its own code is inside it, `IF a THEN CASE k OF
    /// 1: IF NOT b THEN EXIT; END_IF; ELSE ..` leaves the dead `JU` of the
    /// arm before the ELSE the arm's tests jump to (lift475 FC10990).
    pub(super) fn else_start(
        &self,
        at: usize,
        target: usize,
        to: usize,
        next: usize,
    ) -> Result<usize, Unsupported> {
        // A dead `JU` to a block a branch inside the THEN goes to is a
        // statement nested in it, `IF a THEN .. ELSE IF FALSE THEN RETURN;
        // END_IF; END_IF` is `JCN c; ..; JU end; JU c; SAVE; BEU; c: JU
        // end` (oracle lift508 FB11824), not this IF's folded ELSIF.
        // A dead `JU` right after a loop nested inside the THEN (whose exit
        // jumps past it to `target`) is a folded `IF TRUE .. ELSE ..` inside
        // the THEN, not this IF's folded ELSIF (oracle lift698 FC15549,
        // FC15551, FC15557, FC15562, FC15564; the pairwise fuzzer, seed 224's
        // FC20377).
        let nested = |start: usize| {
            matches!(self.blocks[start].exit,
                LiftedExit::Goto(skip) if skip > start && skip != target && self.branches_to(at + 1, skip))
                || matches!(
                    self.blocks[start - 1].exit,
                    LiftedExit::Goto(head)
                        if (at + 1..start).contains(&head)
                            && self.blocks[head].latch == Some(start - 1)
                )
        };
        // Such a folded ELSIF's dead `JU` leads where the JCN goes on to,
        // the loop's head, when the nested IF ends the body: `A #ba; JCN
        // A7d0; A #bb; JCN A7d5; ..; JU A7d5; JU A7d5; L #ia; ..; A7d5: JU
        // A7d0` for `IF ba THEN IF bb THEN .. ELSIF FALSE THEN .. END_IF;
        // END_IF` (oracle lift653 FC1587, FC1597).
        let folded_nested = |start: usize| nested(start) && self.roles[start].heads_fold();
        // A folded ELSIF comes after the THEN's own `JU end`, which the
        // compiler writes after a RETURN too (lift730 `BEU; JU A7d3`); a
        // folded `JU` right after the RETURN ending the THEN's last IF, with
        // no second `JU` after it and that IF's JCN going where this one
        // does, is a folded IF inside the THEN, both JCNs threaded past it: `JCN A7d0; A #cb; JCN A7d0; A L 0.1; SAVE; BEU;
        // JU A7d0; SAVE; BEU; A7d0:` for `IF ca THEN IF cb THEN RETURN;
        // END_IF; IF cd XOR cd THEN RETURN; END_IF; END_IF` (oracle lift737
        // FC16578-FC16589; the pairwise fuzzer, seed 837's FC20579).
        let inside = |start: usize| {
            matches!(self.blocks[start - 1].exit, LiftedExit::End)
                && self.roles[start + 1].orphan().is_none()
                && (at + 1..start).any(|from| {
                    matches!(self.blocks[from].exit,
                        LiftedExit::Branch { target: to, .. } if self.same(to, target))
                })
        };
        // A JCN forward goes to the ELSE, or on from it, never into its own
        // THEN: a dead `JU` past `target` belongs to a statement after the
        // IF. `IF NOT b THEN RETURN; END_IF; WHILE .. DO ..; IF x XOR x
        // THEN RETURN; END_IF; END_WHILE` is `JCN A7d1; ..; BEU; A7d1: ..;
        // JU A7d1; A L 40.1; SAVE; BEU; JU A7d1`, the folded IF's dead code
        // ending with the latch back to where the first JCN goes, which
        // took the folded `JU` for a folded ELSIF of the first IF (the
        // pairwise fuzzer, seed 1099's FC21124).
        let before = if target > at { target.min(to) } else { to };
        (at + 1..before)
            .find(|&start| self.folds(start, target) && !nested(start) && !inside(start))
            .or_else(|| (at + 1..before).find(|&start| self.folded_after(at, start, target)))
            .or_else(|| (at + 1..to).find(|&start| start == target))
            // The dead `JU` of the THEN before the latch the JCN goes to is
            // the THEN's own, over an empty ELSE (lift515 FC12914).
            .or_else(|| (target == to && self.empty_else_latch(to).is_some()).then_some(to))
            .or_else(|| {
                (at + 1..=to).find(|&start| {
                    self.lands(start, target)
                        && !(start < to && folded_nested(start))
                        && !self.branches_past(at + 1, start, target)
                        && !(target <= at && self.jumps_past(at + 1, start, to))
                })
            })
            .or_else(|| self.same(target, next).then_some(to))
            .ok_or_else(|| self.unsupported(at))
    }
}
