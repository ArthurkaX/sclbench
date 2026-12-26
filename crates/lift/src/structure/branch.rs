//! The IF statement: where its ELSE starts, the `JU` that ends its THEN,
//! and the ELSIFs the compiler leaves with the same bytes: an IF written
//! `ELSE IF` and an `ELSIF` compile alike, told by the jumps and the
//! labels (`if_start`, `settle_else`).

use super::{Parser, numbered};
use crate::{
    ast::{Expr, Stmt},
    error::Unsupported,
    exec::LiftedExit,
};

/// What an IF takes before its THEN and ELSE are read: the labels it
/// counts (`before`, `counts_else`), where its ELSE starts and the jump
/// the THEN's last `JU` makes (`if_start`).
pub(super) struct Start {
    before: Option<u32>,
    counts_else: bool,
    otherwise: usize,
    jump: Option<usize>,
    threaded: bool,
}

impl Parser<'_> {
    /// The IF that a `JU` over code no jump reaches opens, `stmt`: its dead
    /// THEN and ELSE (`folded`), and the labels it takes, `counts` being
    /// the number the next label takes after it and the gap before them
    /// (`numbered`).
    pub(super) fn folded_if(
        &self,
        at: usize,
        target: usize,
        after: usize,
        counts: (Option<u32>, Option<usize>),
        stmt: Stmt,
        stmts: &mut Vec<Stmt>,
    ) -> Stmt {
        let stmt = self.folded_true(at, target, after, stmt, stmts);
        let stmt = self.folded_else(at, target, stmt, stmts);
        self.folded_then(at, target, counts, stmt, stmts)
    }

    /// The IF that block `at` opens with its `JCN target`; returns it and
    /// the block after it.
    pub(super) fn branch(
        &mut self,
        at: usize,
        cond: Expr,
        target: usize,
        to: usize,
        next: usize,
    ) -> Result<(Stmt, usize), Unsupported> {
        let Start {
            before,
            counts_else,
            otherwise,
            jump,
            threaded,
        } = self.if_start(at, &cond, target, to, next)?;
        if let Some(stmt) = self.jumped_then(at, &cond, to, otherwise, jump, threaded) {
            return Ok((stmt, otherwise));
        }
        let empty_else = self.empty_else(at, to, otherwise, jump);
        // A REPEAT's UNTIL test is no ELSE, whether or not statements come
        // before it: with none, a THEN whose `JU` goes to the loop's exit is
        // an EXIT past the test, not a jump over an empty ELSE (oracle
        // lcase1204b FC25517: the EXIT's `JU` is the join of a CASE, `A7d2:
        // JU A7d7`, the test's `JCN` going to the block after it).
        let latch_else = |join: usize| {
            self.until.contains(&otherwise)
                && (!self.stmts(otherwise).is_empty()
                    || matches!(self.jump(join), Some(Stmt::Exit)))
        };
        let join = jump
            .filter(|&join| !latch_else(join))
            .and_then(|join| self.joined_end(otherwise, join, to, next));
        let Some(end) = join.or(empty_else.then_some(otherwise)) else {
            self.entry = before.map(|count| count + 1);
            let then = self.sequence(at + 1, otherwise, otherwise)?;
            return Ok((
                Stmt::If {
                    cond,
                    then,
                    otherwise: None,
                    chained: threaded,
                },
                otherwise,
            ));
        };
        let after = if end == to { next } else { end };
        self.entry = before.map(|count| count + 1);
        let then = self.sequence(at + 1, otherwise, after)?;
        let mut rest = self.else_chain(
            (before, counts_else),
            (otherwise, then.as_slice()),
            (end, empty_else),
            after,
        )?;
        self.settle_else(&mut rest, (otherwise, end), to, empty_else, (jump, &then));
        // Without ELSE, a THEN whose last statement jumps (a nested IF's
        // CONTINUE) ends where its JCN goes on, at the enclosing IF's end:
        // the last branch of an ELSIF chain all the same (lift504 FB11700:
        // `ELSIF a THEN IF b THEN CONTINUE; END_IF; END_IF` before a
        // WHILE's latch, `JCN A7d2` threaded to the head).
        let chained = rest.is_none() && threaded;
        Ok((
            Stmt::If {
                cond,
                then,
                otherwise: rest,
                chained,
            },
            end,
        ))
    }

    /// The IF of an empty THEN whose one jump is EXIT, CONTINUE or a GOTO,
    /// when the block after the JCN is empty too; `None` otherwise. A THEN
    /// that only jumps is EXIT or CONTINUE (lift2 FC 1713). With
    /// `Scl_CreateDebugInfo` a CONTINUE's `JU` goes to the step's own label,
    /// past a `CLR` where the enclosing IFs end: a THEN that jumps right
    /// where the enclosing IF ends, over an ELSE, is empty, `ELSIF b THEN ;
    /// ELSE` (oracle lift619 FB941, FB943, FB945, FB946; FB942, FB944,
    /// FB947 with CONTINUE, `JCN A7d5; JU A7d6; .. A7d4: CLR; A7d6: L #i`).
    /// Without the option both compile alike (landclr1 FB1011, FB1012). An
    /// EXIT's jump is the loop's exit either way (lift492 FC11411: `IF c
    /// THEN EXIT` in a REPEAT, whose region ends at the exit). A REPEAT's
    /// CONTINUE goes to its UNTIL test, where the IFs end too, with no `CLR`
    /// between: the label there is the loop's, `IF b THEN CONTINUE; END_IF;
    /// ..` last in an IF (the pairwise fuzzer, seed 16's FB20012: `JCN
    /// A7d4` of the outer IF, `JU A7d4` past the inner IF's A7d3; an `ELSE`
    /// would end at A7d4 too, but the outer IF's A7d2 would name the place).
    pub(super) fn jumped_then(
        &self,
        at: usize,
        cond: &Expr,
        to: usize,
        otherwise: usize,
        jump: Option<usize>,
        threaded: bool,
    ) -> Option<Stmt> {
        let empty_then = self.debug
            && jump.is_some_and(|join| {
                join == to
                    && !self.until.contains(&join)
                    && !self.same(join, otherwise)
                    && matches!(self.jump(join), Some(Stmt::Continue))
            });
        if otherwise != at + 2 || !self.stmts(at + 1).is_empty() || empty_then {
            return None;
        }
        let stmt = jump.and_then(|join| self.jump(join))?;
        Some(Stmt::If {
            cond: cond.clone(),
            then: vec![stmt],
            otherwise: None,
            chained: threaded,
        })
    }

    /// Marks the ELSE of the IF, `rest`: a latch alone is no `ELSE ;`, and
    /// an ELSIF differs from an `ELSE IF` by its jumps.
    pub(super) fn settle_else(
        &self,
        rest: &mut Option<Vec<Stmt>>,
        (otherwise, end): (usize, usize),
        to: usize,
        empty_else: bool,
        (jump, then): (Option<usize>, &[Stmt]),
    ) {
        // A THEN that jumps to the loop's head, ending where the JCN goes:
        // what lies between is the latch alone, no `ELSE ;`, whose own `JU`
        // would come before the latch and make it two (lift514 FC12910, `ELSE IF b THEN IF
        // d THEN CONTINUE; END_IF; END_IF` in a WHILE: `JCN A7d4; A #d;
        // JCN A7d4; JU A7d0; A7d4: JU A7d0`).
        let latch = otherwise + 1 == to
            && matches!(self.blocks[otherwise].exit,
                LiftedExit::Goto(head) if matches!(self.jump(head), Some(Stmt::Continue)));
        if latch && !empty_else && rest.as_ref().is_some_and(Vec::is_empty) {
            *rest = None;
        }
        if let Some(stmts) = rest.as_mut() {
            self.mark_elsif(stmts, otherwise, jump);
            self.mark_numbered_elsif(stmts, then, otherwise, jump.filter(|&join| join == end));
            self.folded_elsif_true(stmts, otherwise, end);
        }
    }

    /// Where the IF that block `at` opens takes its labels and its ELSE,
    /// and the jump the THEN's last `JU` makes.
    pub(super) fn if_start(
        &mut self,
        at: usize,
        cond: &Expr,
        target: usize,
        to: usize,
        next: usize,
    ) -> Result<Start, Unsupported> {
        // The IF takes the label of its ELSE at its condition (`numbered`);
        // an IF where an ELSE starts may be an ELSIF, whose ELSE is counted
        // otherwise, and nothing here is counted inside a folded IF.
        let before = self.before.take().filter(|_| *cond != Expr::Bool(false));
        let counts_else = self.else_head != Some(at);
        let otherwise = self.else_start(at, target, to, next)?;
        let then_last = &self.blocks[otherwise - 1];
        // A JCN inside the THEN to where the ELSE would start falls into
        // it: the THEN's last `JU` is then a statement of a nested IF, a
        // GOTO, EXIT or CONTINUE, and the IF has no ELSE (oracle lift518
        // FC12926: `IF a THEN IF c THEN ..; GOTO l; END_IF; END_IF; IF d
        // THEN ..`; a nested IF ending with the THEN goes to its end).
        let falls_in = self.branches_to_outside_loops(at + 1, otherwise);
        let jump = match then_last.exit {
            LiftedExit::Goto(join) if !self.until.contains(&(otherwise - 1)) && !falls_in => {
                Some(join)
            }
            _ => None,
        };
        if let Some(join) = jump {
            self.then_jumps.insert(at, join);
        }
        // The JCN of an ELSIF chain's last branch, without ELSE, is
        // threaded past the enclosing IF's `JU` after the chain, where the
        // branches' `JU`s stop; a nested IF's JCN stops at it and the outer
        // THEN's `JU` goes past (lift79 FC 2791, 2792, 2796, 2797; lift81
        // FC 2810, 2811 with EXIT as the branch).
        let threaded = target != otherwise && self.same(otherwise, target);
        Ok(Start {
            before,
            counts_else,
            otherwise,
            jump,
            threaded,
        })
    }

    /// Whether the ELSE starting at `otherwise` is empty: the THEN's `JU`
    /// goes right there, and it is no nested IF's jump or a CASE arm's.
    pub(super) fn empty_else(
        &self,
        at: usize,
        to: usize,
        otherwise: usize,
        jump: Option<usize>,
    ) -> bool {
        // A THEN that jumps to the block right after it, where the JCN
        // goes too, ends with an empty ELSE (lift75 FC 2757 `ELSE ;`,
        // lift76h FC 2761 at the end of an ELSIF chain); a THEN without
        // ELSE falls there (FB 1709: the JU of a CASE arm goes further).
        // A THEN ending in a nested IF whose THEN only jumps there too has
        // that jump as the nested IF's EXIT or CONTINUE, `JCN c; JU c; c:`
        // for `IF a THEN ..; IF b THEN CONTINUE; END_IF; END_IF` at the
        // end of a loop's body (oracle lift507 FB11810); `ELSE ;` would
        // add a JU of its own.
        let nested_jump = otherwise >= at + 3
            && self.stmts(otherwise - 1).is_empty()
            && matches!(
                self.blocks[otherwise - 2].exit,
                LiftedExit::Branch { target, .. } if target == otherwise
            )
            && jump.is_some_and(|join| self.jump(join).is_some());
        // The last arm before a CASE's empty ELSE jumps to it, right after
        // the arm: that `JU` is the arm's, an IF ending the arm has no
        // `ELSE ;` of its own, which would add one more (oracle lift520
        // FC12936; FC12937 has both).
        let arm_end = otherwise == to && self.arm_ends.contains(&(otherwise - 1));
        // A dead `JU` over the latch, which the JCN goes to: the ELSE is
        // empty, the THEN's `JU` threaded on to the loop's head (oracle
        // lift515 FC12914).
        let before_latch = otherwise == to && self.empty_else_latch(otherwise).is_some();
        (jump == Some(otherwise) && !nested_jump && !arm_end) || before_latch
    }

    /// The ELSE of an IF at `otherwise`, its THEN `then`, from `otherwise`
    /// to `end`; `empty_else`: the THEN jumps to where the ELSE starts.
    pub(super) fn else_chain(
        &mut self,
        (before, counts_else): (Option<u32>, bool),
        (otherwise, then): (usize, &[Stmt]),
        (end, empty_else): (usize, bool),
        after: usize,
    ) -> Result<Option<Vec<Stmt>>, Unsupported> {
        if end > otherwise || empty_else {
            // The end's label comes after the THEN's.
            self.entry = before.filter(|_| counts_else).and_then(|count| {
                numbered::count(count + 1, then, &mut self.continue_label()).map(|end| end + 1)
            });
            let outer = self.else_head.replace(otherwise);
            let rest = self.sequence(otherwise, end, after);
            self.else_head = outer;
            Ok(Some(rest?))
        } else {
            Ok(None)
        }
    }
}
