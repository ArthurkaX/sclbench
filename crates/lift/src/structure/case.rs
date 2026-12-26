//! CASE: the tests of each arm, each `JC body`, then `JU` to the next
//! arm's tests; the body follows and ends with `JU end`, and the last `JU`
//! goes to the ELSE or the end (lift8 FC 1890-1909).

use super::Parser;
use crate::{
    ast::{Arm, BinOp, Expr, Label, Stmt},
    error::Unsupported,
    exec::LiftedExit,
};

/// One arm's labels and the blocks of its body.
type ArmBody = (Vec<Label>, std::ops::Range<usize>);

impl Parser<'_> {
    /// The CASE whose first test ends block `at`; returns it and the block
    /// after it.
    pub(super) fn case(
        &mut self,
        at: usize,
        to: usize,
        next: usize,
    ) -> Result<(Stmt, usize), Unsupported> {
        let (selector, mut groups, mut rest) = self.case_arms(at, to, next)?;
        let join = self.case_join(&groups);
        let end = self.case_end(&mut groups, &mut rest, join, to, next)?;
        let after = if end == to { next } else { end };
        // The last arm jumps to the block right after it when an empty
        // ELSE follows (lift76h FC 2762 `ELSE ;`); without ELSE it falls
        // to the end (lift75 FC 2756).
        let empty_else = groups.last().is_some_and(|(_, body)| {
            // The dead `JU` after a GOTO loop's latch ends its THEN, not
            // the arm (oracle lift400 FB9941).
            !body.is_empty()
                && !self.ends_goto_then(body.end - 1)
                && matches!(self.blocks[body.end - 1].exit, LiftedExit::Goto(join) if join == body.end)
        });
        if let Some((_, body)) = groups.last().filter(|_| empty_else) {
            self.arm_ends.insert(body.end - 1);
        }
        let mut arms = Vec::new();
        for (labels, body) in groups {
            let body = self.sequence(body.start, body.end, after)?;
            arms.push(Arm { labels, body });
        }
        let otherwise = if rest < end || empty_else {
            Some(self.sequence(rest, end, after)?)
        } else {
            None
        };
        let selector = selector.ok_or_else(|| self.unsupported(at))?;
        Ok((
            Stmt::Case {
                selector,
                arms,
                otherwise,
            },
            end,
        ))
    }

    /// The tests of each arm and its body, up to the next arm's tests, the
    /// ELSE or the end; returns the selector, the arms and where the ELSE
    /// starts.
    fn case_arms(
        &mut self,
        at: usize,
        to: usize,
        next: usize,
    ) -> Result<(Option<Expr>, Vec<ArmBody>, usize), Unsupported> {
        // The first test writes the selector to its scratch word; a call's
        // result is there already, and the first test reads it like the
        // others (`CASE FC3939(..) OF`, oracle lift235h FB 3940).
        let words = self.blocks[at].scratch;
        let cell = words
            .stored
            .or(words.last_loaded)
            .ok_or_else(|| self.unsupported(at))?;
        let mut selector = None;
        let mut groups = Vec::new();
        let mut test = at;
        // The tests of each arm, then its body up to where the arm's `JU`
        // leads: the next arm's tests, the ELSE or the end. An empty last
        // arm without ELSE is `JC end; JU end`, its body empty at the end
        // (oracle lift172 FC 3690); an empty arm before others jumps to
        // the end and has the dead `JU end` for its body. The dead `JU end`
        // of an IF nested in the body, after a loop's latch, is not the
        // body's end when the body jumps past it to its ELSE (lift450
        // FC10433, lift447 FB10396), nor that of an EXIT in a folded IF
        // FALSE the body jumps over, `JU A7d5; JU A7d0; A7d5:` in the WHILE
        // of the only arm without ELSE (oracle lift638 FC1381, FC1385).
        let rest = loop {
            let (labels, body, following) = self.arm_tests(test, &mut selector)?;
            let end = (body..=to)
                .find(|&end| {
                    self.lands(end, following)
                        && !self.branches_past(body, end, following)
                        && !self.skips_past(body, end, following)
                })
                .or_else(|| self.same(following, next).then_some(to))
                .ok_or_else(|| self.unsupported(test))?;
            groups.push((labels, body..end));
            let more = end < to && self.is_test(end, cell);
            if !more {
                break end;
            }
            test = end;
        };
        Ok((selector, groups, rest))
    }

    /// Where the bodies' `JU end` sends the last arm: the CASE's end, or
    /// `None` when no body ends in a jump of its own.
    fn case_join(&self, groups: &[ArmBody]) -> Option<usize> {
        // The bodies' `JU end` (dead after EXIT or RETURN, but there) say
        // where the CASE ends; the ELSE runs from `rest` up to there. A
        // body ending in a loop ends in its latch, which jumps back
        // (oracle lift448 FC10411, lift442 FB10345). The last arm without
        // ELSE has no `JU end`: when a JCN in it goes to its end, its last
        // `JU` is the EXIT of an IF there (lift453 FC10493).
        groups
            .iter()
            .filter(|(_, body)| !self.branches_to(body.start, body.end))
            .find_map(|(_, body)| match self.blocks[body.end - 1].exit {
                LiftedExit::Goto(join)
                    if join >= body.end && !self.until.contains(&(body.end - 1)) =>
                {
                    Some(join)
                }
                _ => None,
            })
    }

    /// Where the CASE ends: the join its arms jump to, else `rest`; a last
    /// arm that is dead code alone has its tests threaded to the join.
    fn case_end(
        &mut self,
        groups: &mut [ArmBody],
        rest: &mut usize,
        join: Option<usize>,
        to: usize,
        next: usize,
    ) -> Result<usize, Unsupported> {
        // A last arm whose body is dead code alone, a folded `IF FALSE
        // THEN RETURN` (or EXIT), has its tests' `JC` threaded past it to
        // the end, where the other arms jump too; were the end at the dead
        // `JU`, the jumps to it would stay there, as a CASE's end fences
        // them (oracle lift516: FC12917, in a WHILE FC12920; after the
        // CASE FC12921).
        if let (Some(join), Some((_, last))) = (join, groups.last_mut())
            && *last == (*rest..*rest)
            && *rest < join
            && self.roles[*rest].orphan().is_some()
            && self.same(*rest, join)
        {
            *last = *rest..join;
            *rest = join;
        }
        Ok(match join {
            // A CASE's end fences the jumps to it: where the arms jump
            // inside the region is the end, also when it is a `JU` that
            // leads further. After a folded `IF TRUE THEN <CASE> ELSE ..`
            // that `JU` skips the dead ELSE, lifted as an IF FALSE after
            // the CASE, which compiles the same (oracle lift517 FC12922,
            // FC12923; at the top FC12925); the ELSE it was read into
            // would end the CASE past the dead code.
            Some(join) if *rest < join && join < to => join,
            Some(join) if !self.same(*rest, join) => self
                .joined_end(*rest, join, to, next)
                .ok_or_else(|| self.unsupported(*rest))?,
            _ => *rest,
        })
    }

    /// The labels tested from block `test` on, all jumping to one body;
    /// returns them, the body's first block and where the closing `JU`
    /// goes.
    pub(super) fn arm_tests(
        &self,
        test: usize,
        selector: &mut Option<Expr>,
    ) -> Result<(Vec<Label>, usize, usize), Unsupported> {
        let LiftedExit::Branch { target: body, .. } = self.blocks[test].exit else {
            return Err(self.unsupported(test));
        };
        let mut labels = Vec::new();
        let mut at = test;
        loop {
            let block = &self.blocks[at];
            match &block.exit {
                LiftedExit::Branch {
                    cond,
                    target,
                    on: true,
                    ..
                } if self.same(*target, body) && (at == test || self.lists(at)) => {
                    let (label, tested) = label(cond).ok_or_else(|| self.unsupported(at))?;
                    if selector.get_or_insert_with(|| tested.clone()) != tested {
                        return Err(self.unsupported(at));
                    }
                    labels.push(label);
                }
                // The arm's `JU`; its body follows.
                LiftedExit::Goto(following) if block.stmts.is_empty() && at > test => {
                    let start = at + 1;
                    if start >= self.blocks.len() || !self.same(start, body) {
                        return Err(self.unsupported(at));
                    }
                    return Ok((labels, start, *following));
                }
                _ => return Err(self.unsupported(at)),
            }
            at += 1;
        }
    }

    /// Whether block `at` tests the next arm: it reads the selector back
    /// from `cell` and computes nothing else.
    pub(super) fn is_test(&self, at: usize, cell: u16) -> bool {
        let block = &self.blocks[at];
        let reads = block.scratch.loaded == Some(cell)
            && block.scratch.last_loaded == Some(cell)
            && block.scratch.stored.is_none();
        reads
            && block.stmts.is_empty()
            && matches!(&block.exit, LiftedExit::Branch { cond, on: true, .. }
                if label(cond).is_some())
    }

    /// Whether block `at` tests one more label of an arm's list: the
    /// selector is still in ACCU1 (`L v; TAK; ==I`).
    pub(super) fn lists(&self, at: usize) -> bool {
        let block = &self.blocks[at];
        let words = block.scratch;
        block.stmts.is_empty() && words.loaded.is_none() && words.stored.is_none()
    }
}

/// A CASE test: `v = selector` (`L v; L LW n; ==I`, or `L v; TAK; ==I`
/// with the selector in ACCU1) or `low <= selector AND high >= selector`
/// (oracle lift8 FC 1894); returns the label and the selector.
fn label(cond: &Expr) -> Option<(Label, &Expr)> {
    let Expr::Binary { op, left, right } = cond else {
        return None;
    };
    match (op, left.as_ref()) {
        (BinOp::Eq, constant) if super::loops::integer(constant).is_some() => {
            Some((Label::Value(super::loops::integer(constant)?), right))
        }
        // Without `Scl_OptimizeObjectCode` the two tests are kept in bits
        // and the conjunction comes out with the upper bound first
        // (oracle lift480 FC11189, `CASE inin1 OF 3..5`).
        (BinOp::And, Expr::Binary { .. }) => {
            let (lower_test, upper_test) = match bound(left, BinOp::Le) {
                Some(_) => (left, right),
                None => (right, left),
            };
            let (low, lower) = bound(lower_test, BinOp::Le)?;
            let (high, upper) = bound(upper_test, BinOp::Ge)?;
            (lower == upper && low <= high).then_some((Label::Range(low, high), lower))
        }
        _ => None,
    }
}

/// `bound op selector` with a literal bound.
fn bound(expr: &Expr, op: BinOp) -> Option<(i32, &Expr)> {
    match expr {
        Expr::Binary {
            op: found,
            left,
            right,
        } if *found == op => Some((super::loops::integer(left)?, right)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn converted(value: i32) -> Expr {
        Expr::Call {
            name: "DINT_TO_INT",
            args: vec![Expr::Int(value)],
        }
    }

    fn cmp(op: BinOp, left: Expr, right: Expr) -> Expr {
        Expr::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        }
    }

    /// A label the compiler's constant folding left behind a conversion is
    /// still the label: `7:` and `3..5:` of oracle fz1126s1641 FB20704 and
    /// fz1126s1681 FC20850 (`DINT_TO_INT(7) = sel`).
    #[test]
    fn a_label_behind_a_conversion_is_a_label() {
        let sel = Expr::Var("sel".to_owned());
        let single = cmp(BinOp::Eq, converted(7), sel.clone());
        assert_eq!(label(&single), Some((Label::Value(7), &sel)));
        let range = cmp(
            BinOp::And,
            cmp(BinOp::Le, converted(3), sel.clone()),
            cmp(BinOp::Ge, Expr::Int(5), sel.clone()),
        );
        assert_eq!(label(&range), Some((Label::Range(3, 5), &sel)));
    }
}
