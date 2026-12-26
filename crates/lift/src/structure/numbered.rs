//! ELSIF told from `ELSE IF` by the numbers of the compiler's labels.
//!
//! Without an enclosing IF's `JU` after the chain the two have the same
//! code, `JCN f1; ..; JU end; f1: ..; JCN end; ..; end:`, but not the same
//! labels. The compiler numbers its labels in the order it takes them,
//! seen or not: an IF takes the label of its ELSE at its condition, the
//! statements of its THEN take theirs, and then come the end's and the
//! nested IF's. With `ELSE IF b THEN .. END_IF; END_IF` the end is the
//! first label after the THEN's, `JCN A7d0; ..; JU A7d1; A7d0: ..; JCN
//! A7d1`, and with `ELSIF b THEN .. END_IF` the second, A7d2 (oracle
//! lift604 FB13785, FB13792, FB13793). The THEN's own labels are counted,
//! not looked for: a nested IF's label threaded away is never seen (lift605
//! FB13797/FB13798 with an IF ending the THEN, FB13799/FB13800 with an
//! ELSIF chain, FB13805/FB13806 with a WHILE, FB13807/FB13808 with a FOR,
//! FB13809/FB13810 with an EXIT, FB13811/FB13812 for a second chain;
//! lift604 FB13787, FB13788, FB13789, FB13786 and FB13796 for three
//! branches).

use super::Parser;
use crate::ast::{Expr, Stmt};
use std::slice;

impl Parser<'_> {
    /// Marks the last IF of the chain in `stmts`, the ELSE of the IF at
    /// block `at` whose THEN is `then` and whose ELSE starts at
    /// `otherwise`, jumping to block `jump`, the IF's end, as an ELSIF when
    /// the labels' numbers say so. A `JU` threaded past the end goes to an
    /// enclosing IF's label, and the code tells ELSIF there (lift604
    /// FB13794, FB13795).
    pub(super) fn mark_numbered_elsif(
        &self,
        stmts: &mut [Stmt],
        then: &[Stmt],
        otherwise: usize,
        jump: Option<usize>,
    ) {
        let number = |block: usize| self.numbers.get(block).copied().flatten();
        let (Some(end), Some(own)) = (jump.and_then(number), number(otherwise)) else {
            return;
        };
        let Some(taken) = labels_of(then) else {
            return;
        };
        let Some((between, chained)) = last_unchained(stmts) else {
            return;
        };
        // The end's label is taken after the THEN, each ELSIF's at its
        // condition after the THEN before it, and the last ELSIF's names
        // the end: `JCN A7d0; JU A7d3; A7d0: ..; JCN A7d2; JU A7d3; A7d2:
        // ..; JCN A7d3` for three branches, A7d1 unseen (lift604 FB13796).
        if u32::from(end) == u32::from(own) + taken + between + 2 {
            *chained = true;
        }
    }
}

/// The labels counted in a sequence: the number the compiler's next label
/// takes after the statements from `from` on is `first` plus theirs. A
/// loop's head names its header, which counts the labels before it anew;
/// one more than counted is a label taken unseen before the loop, as an IF
/// TRUE's ELSE is, at `gap`. `cont` is the innermost loop's CONTINUE
/// label as `Parser::continue_label` gives it, by number or unknown: a
/// count from a later anchor keeps it as it is.
pub(super) struct Counted {
    from: usize,
    first: Option<u32>,
    gap: Option<usize>,
    cont: Continue,
    /// The loop last counted, by its place in the statements and its head.
    looped: Option<(usize, u32)>,
}

impl Counted {
    pub(super) fn new(entry: Option<u32>, cont: Continue) -> Self {
        Self {
            from: 0,
            first: entry,
            gap: None,
            cont,
            looped: None,
        }
    }

    /// The number the next label takes after `stmts`.
    pub(super) fn at(&self, stmts: &[Stmt]) -> Option<u32> {
        self.state(stmts).map(|(at, _)| at)
    }

    /// [`Counted::at`] and the CONTINUE label as `stmts` leave it.
    pub(super) fn state(&self, stmts: &[Stmt]) -> Option<(u32, Continue)> {
        let mut cont = self.cont;
        let at = count(self.first?, stmts.get(self.from..)?, &mut cont)?;
        Some((at, cont))
    }

    /// Where in `stmts` an unseen label was taken, which no fold has
    /// claimed yet; claims it.
    pub(super) fn take_gap(&mut self) -> Option<usize> {
        match self.gap {
            Some(gap) => {
                self.gap = None;
                Some(gap)
            }
            None => None,
        }
    }

    /// After the IF last in `stmts`, whose end is named by the label
    /// numbered `seen`, when the labels before it are not counted: the IF
    /// names its end (`named_end`), so its first label and all after it
    /// are known. `IF a THEN ..; END_IF; IF b THEN ..; END_IF; IF x XOR x
    /// THEN RETURN; END_IF` after a FOR by 3 is `A7d9: L ..; JCN A7db; ..;
    /// JU A7db; ..; BEU; A7db:`, the second IF A7da (the pairwise fuzzer,
    /// seed 40's FB20053). An IF ending in a folded IF FALSE may end before
    /// it, where the fold's label names the address (`fold_after`).
    pub(super) fn anchor(&mut self, stmts: &[Stmt], seen: u32) {
        let Some(last) = stmts.last() else {
            return;
        };
        if self.at(stmts).is_some() || last_folded(last) {
            return;
        }
        // Counted from 0 with no CONTINUE of this loop in it: a number
        // past the loop's own CONTINUE label would be absolute.
        let Some(offset) = named_end(last, 0, Continue::Unknown).filter(|&offset| offset <= seen)
        else {
            return;
        };
        let Some(own) = count(0, slice::from_ref(last), &mut Continue::Unknown) else {
            return;
        };
        self.from = stmts.len();
        self.first = Some(seen - offset + own);
        self.gap = None;
        self.looped = None;
    }

    /// After the loop last in `stmts`, headed by a label numbered `head`.
    pub(super) fn after_loop(&mut self, stmts: &[Stmt], head: Option<u16>) {
        let (Some((last, before)), Some(head)) = (stmts.split_last(), head) else {
            return;
        };
        let head = u32::from(head);
        // The loop's own CONTINUE label is counted inside it.
        let Some(after) = count(head, slice::from_ref(last), &mut Continue::Unknown) else {
            return;
        };
        match self.at(before) {
            Some(counted) if counted == head => {}
            Some(counted) if counted + 1 == head && self.gap.is_none() => {
                self.gap = Some(before.len());
            }
            _ => self.gap = None,
        }
        self.from = stmts.len();
        self.first = Some(after);
        self.looped = Some((before.len(), head));
    }

    /// Before an IF whose own label is numbered `seen`, one less than
    /// counted after a WHILE whose body ends in `IF FALSE THEN EXIT`: the
    /// body ended in `CONTINUE; EXIT;`. Both are `JU head; JU exit; JU
    /// head` there, but the IF takes a label and a WHILE's CONTINUE none:
    /// the IFs after the loop are A7d2 and A7d3 for `CONTINUE; EXIT;`,
    /// A7d3 and A7d4 for the IF FALSE (oracle pr1123v FC23800, FC23801;
    /// `IF a THEN CONTINUE` there A7d3 too, FC23803). With no label after
    /// the loop the two are not told apart (lift460 FC10575).
    pub(super) fn continue_exit(&mut self, stmts: &mut [Stmt], seen: u32) {
        let Some((index, head)) = self.looped.filter(|&(index, _)| index + 1 == self.from) else {
            return;
        };
        if self.at(stmts) != Some(seen + 1) {
            return;
        }
        let Some(Stmt::While { cond, body }) = stmts.get(index) else {
            return;
        };
        let Some((
            Stmt::If {
                cond: Expr::Bool(false),
                then,
                otherwise: None,
                ..
            },
            rest,
        )) = body.split_last()
        else {
            return;
        };
        if !matches!(then.as_slice(), [Stmt::Exit]) {
            return;
        }
        let looped = Stmt::While {
            cond: cond.clone(),
            body: [rest, &[Stmt::Continue, Stmt::Exit]].concat(),
        };
        let Some(after) = count(head, slice::from_ref(&looped), &mut Continue::Unknown) else {
            return;
        };
        let first = self.first.replace(after);
        if self.at(stmts) == Some(seen) {
            stmts[index] = looped;
        } else {
            self.first = first;
        }
    }
}

/// The innermost loop's CONTINUE label while labels are counted. A FOR's
/// or a REPEAT's CONTINUE goes to a label of the step or the test, which
/// the first CONTINUE takes where it stands: `FOR .. BY 2 DO IF a THEN
/// CONTINUE; END_IF; ..; IF b THEN REPEAT ..` headed by A7d2/A7d3 numbers
/// the IF A7d4, the step A7d5, the next IF A7d6 and the REPEAT A7d7 (the
/// pairwise fuzzer, seed 31's FC20040); the REPEAT A7d0 around `IF a
/// THEN .. ELSIF .. ELSE IF b THEN CONTINUE; END_IF; ..; FOR ..` names
/// the IF A7d6, the test A7d7 and the FOR A7d8 (seed 263's FB20127). A
/// WHILE's CONTINUE goes to its head and takes none: the IF of `IF b
/// THEN CONTINUE; END_IF` in a WHILE A7e9, the FOR after the WHILE A7ea
/// (seed 16's FB20012).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Continue {
    /// Taken already, or a WHILE's head.
    Taken,
    /// Not taken yet: the next CONTINUE takes it.
    Free,
    /// Named by this number where the jumps go: the CONTINUE counted at
    /// it takes it, one counted past it finds it taken.
    At(u32),
    /// Not known: a CONTINUE is not counted.
    Unknown,
}

impl Continue {
    /// The number after a CONTINUE counted at `at`.
    fn take(&mut self, at: u32) -> Option<u32> {
        match *self {
            Self::Taken => Some(at),
            Self::At(label) if label < at => Some(at),
            Self::Free => {
                *self = Self::Taken;
                Some(at + 1)
            }
            Self::At(label) if label == at => {
                *self = Self::Taken;
                Some(at + 1)
            }
            Self::At(_) | Self::Unknown => None,
        }
    }
}

/// The number the compiler's next label takes after `stmts` counted from
/// `at`, as [`labels_of`] but with the statements the fold's count needs,
/// `None` where no oracle run has counted them; `cont` is the innermost
/// loop's CONTINUE label ([`Continue`]). A function's call and a RETURN
/// take none: `IF TRUE THEN WHILE ..; ELSE x := FC20001(..); END_IF; IF a
/// THEN RETURN; END_IF; IF b THEN ..` numbers the ELSE A7d0, the WHILE
/// A7d1/A7d2, the end A7d3 and the IFs after it A7d4, A7d5 (pairwise
/// fuzzer, seed 103's FB20315), and in lift464 FB10647 an ELSIF chain with
/// calls in its THENs takes its end's label right after its first
/// condition's. A CASE takes its end's label, then for each arm the body's
/// and the next test's, the body's own labels after them, a range no more
/// than a value: `CASE .. OF 2: IF ..; 0: ..; 8..10: WHILE ..` in an IF
/// numbered A7d8 puts the arms' bodies at A7da, A7dd and A7e1, the head of
/// the WHILE, and the IF's end at A7e4 (FB10647); one arm with ELSE takes
/// A7d0 to A7d2 (seed 47's FC20033). A REPEAT without EXIT takes its
/// head's, and its CONTINUE's: the IF after it in FB10647 is A7ea, the head
/// A7e9. A WHILE TRUE has no test to take one at.
pub(super) fn count(at: u32, stmts: &[Stmt], cont: &mut Continue) -> Option<u32> {
    stmts
        .iter()
        .try_fold(at, |at, stmt| count_one(at, stmt, cont))
}

fn count_one(at: u32, stmt: &Stmt, cont: &mut Continue) -> Option<u32> {
    match stmt {
        Stmt::Assign { .. } | Stmt::Call(_) | Stmt::Exit | Stmt::Return => Some(at),
        Stmt::Continue => cont.take(at),
        Stmt::While { cond, body } if !invokes(cond) => count(at + 2, body, &mut Continue::Taken),
        Stmt::For {
            start, end, body, ..
        } if !invokes(start) && !invokes(end) => count(at + 2, body, &mut Continue::Free),
        // With an EXIT the loop's end takes a label of its own, after the
        // head and before the body's (seed 727's FB20364: head A7d0, the
        // EXIT's target A7d2, the body from A7d1).
        Stmt::Repeat { body, .. } if exits(body) => count(at + 2, body, &mut Continue::Free),
        Stmt::Repeat { body, .. } => count(at + 1, body, &mut Continue::Free),
        Stmt::Case {
            arms, otherwise, ..
        } if arms.iter().all(|arm| arm.labels.len() == 1) => {
            let arms = arms
                .iter()
                .try_fold(at + 1, |at, arm| count(at + 2, &arm.body, cont))?;
            count(arms, otherwise.as_deref().unwrap_or_default(), cont)
        }
        Stmt::If { .. } => count_chain(at, stmt, cont),
        _ => None,
    }
}

/// [`labels_of_chain`] with [`count`] for the statements inside, in the
/// order the labels are taken: the end's after the first THEN.
fn count_chain(at: u32, stmt: &Stmt, cont: &mut Continue) -> Option<u32> {
    count_chain_as(at, stmt, cont, false)
}

/// [`count_chain`], an ELSE that is a lone IF with ELSE counted as an
/// ELSIF where `told` and it is marked so.
fn count_chain_as(mut at: u32, stmt: &Stmt, cont: &mut Continue, told: bool) -> Option<u32> {
    let mut link = stmt;
    let mut first = true;
    while let Stmt::If {
        cond,
        then,
        otherwise,
        ..
    } = link
    {
        if invokes(cond) {
            return None;
        }
        at = count(at + 1, then, cont)?;
        if std::mem::take(&mut first) && otherwise.is_some() {
            at += 1;
        }
        match otherwise.as_deref() {
            None => return Some(at),
            // ELSIF and `ELSE IF` with ELSE take one label more or less in
            // the same code (`mark_elsif`): which one was read is not known.
            Some(
                [
                    Stmt::If {
                        otherwise: Some(_),
                        chained,
                        ..
                    },
                ],
            ) if !(told && *chained) => return None,
            Some([next @ Stmt::If { chained: true, .. }]) => link = next,
            Some(rest) => return count(at, rest, cont),
        }
    }
    None
}

/// Whether an EXIT in `stmts` leaves the loop they are the body of.
fn exits(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|stmt| match stmt {
        Stmt::Exit => true,
        Stmt::If {
            then, otherwise, ..
        } => exits(then) || exits(otherwise.as_deref().unwrap_or_default()),
        Stmt::Case {
            arms, otherwise, ..
        } => {
            arms.iter().any(|arm| exits(&arm.body))
                || exits(otherwise.as_deref().unwrap_or_default())
        }
        _ => false,
    })
}

/// The number of the label that names the end of the IF `stmt`, its
/// ELSIFs included, whose first label is numbered `at`. Of the labels the
/// compiler places at one address the outermost statement's names it: an IF
/// with ELSE its end's, taken after the first THEN, over those of the IFs
/// ending its ELSE (`JU A7dc` from the THEN of `IF TRUE THEN .. ELSIF ..
/// ELSE IF .. END_IF; END_IF`, the inner IF's JCN threaded to A7dc as well:
/// seed 63's FC20200), an IF without ELSE its own (`JCN A7d4` from the IF
/// in an IF FALSE numbered A7d4: seed 871's FB20633). An ELSIF chain
/// without ELSE ends at its last condition's label, which its `JU`s name
/// (`JU A7d5` for the end A7d4 and the ELSIF's A7d5 in FC20200).
fn named_end(stmt: &Stmt, mut at: u32, mut cont: Continue) -> Option<u32> {
    let mut link = stmt;
    let mut end = None;
    while let Stmt::If {
        cond,
        then,
        otherwise,
        ..
    } = link
    {
        if invokes(cond) {
            return None;
        }
        let own = at;
        at = count(at + 1, then, &mut cont)?;
        if end.is_none() {
            end = Some(at);
            at += 1;
        }
        match otherwise.as_deref() {
            None => return Some(own),
            Some([next @ Stmt::If { chained: true, .. }]) => link = next,
            Some(_) => return end,
        }
    }
    None
}

/// The folded `IF FALSE` last in the IF `stmt`, whose first label is
/// numbered `own`, taken out of it when the label `seen` at its end is the
/// one the folded IF takes after it. Both end there, the IF's JCN and
/// `JU`s threaded past the folded `JU`: inside, the IF names the address
/// as the outermost statement ending there (`named_end`); after it, the
/// folded IF's own label does, the next after the IF's. `IF a THEN x :=
/// 1; ELSIF b THEN x := 2; ELSE x := 3; END_IF; IF c XOR c THEN RETURN;
/// END_IF` is `JCN A7d0; ..; JU A7d3; A7d0: ..; JCN A7d2; ..; JU A7d3;
/// A7d2: L 3; T #x; JU A7d3; ..; BEU; A7d3:`, inside the ELSE A7d1 (oracle
/// lift683 FC14950, FC14953). `cont` is the loop's CONTINUE label at it.
pub(super) fn fold_after(stmt: &mut Stmt, own: u32, seen: u32, cont: Continue) -> Option<Stmt> {
    if named_end(stmt, own, cont)? == seen {
        return None;
    }
    let mut without = stmt.clone();
    let (branch, is_else) = last_branch(&mut without)?;
    if branch.len() < 2
        || !matches!(
            branch.last(),
            Some(Stmt::If {
                cond: Expr::Bool(false),
                otherwise: None,
                ..
            })
        )
    {
        return None;
    }
    let fold = branch.pop()?;
    // Left alone in an ELSE, an IF with ELSE is ELSIF or `ELSE IF`, the
    // same code; only ELSIF is counted, which the fold's label then tells
    // (FC14950: A7d3, `ELSE IF` would take A7d4).
    if let [
        Stmt::If {
            otherwise: Some(_),
            chained,
            ..
        },
    ] = branch.as_mut_slice()
        && is_else
    {
        *chained = true;
    }
    if count_chain_as(own, &without, &mut cont.clone(), true)? != seen {
        return None;
    }
    *stmt = without;
    Some(fold)
}

/// Whether the IF `stmt` ends with a folded IF FALSE, in its last branch
/// or in the IF ending that branch.
fn last_folded(stmt: &Stmt) -> bool {
    let mut stmt = stmt.clone();
    match last_branch(&mut stmt).and_then(|(branch, _)| branch.last()) {
        Some(Stmt::If {
            cond: Expr::Bool(false),
            otherwise: None,
            ..
        }) => true,
        Some(last @ Stmt::If { .. }) => last_folded(last),
        _ => false,
    }
}

/// The statements of the branch that ends the IF `stmt`, its ELSIFs
/// followed: they run last before its end. True for an ELSE.
fn last_branch(stmt: &mut Stmt) -> Option<(&mut Vec<Stmt>, bool)> {
    let Stmt::If {
        then, otherwise, ..
    } = stmt
    else {
        return None;
    };
    let chained = matches!(otherwise.as_deref(), Some([Stmt::If { chained: true, .. }]));
    match otherwise {
        None => Some((then, false)),
        Some(rest) => match chained {
            true => rest.first_mut().and_then(last_branch),
            false => Some((rest, true)),
        },
    }
}

/// The source of a folded `A; IF FALSE THEN B; END_IF` told by labels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Folded {
    /// `IF TRUE THEN A; ELSE B; END_IF`.
    Else,
    /// `IF TRUE THEN A; ELSIF ..`, B being one IF.
    Chained,
}

/// Which IF TRUE the labels say `A; IF FALSE THEN B; END_IF` was, the
/// next label after A numbered `count` and the one naming the fold's
/// target `seen`; `None` for the IF FALSE or when it fits as well. As IF
/// FALSE, its label is `count` and B's follow; as IF TRUE, the ELSE's is
/// `count`, the end's comes after A's and B's after it (lift522 FC12945:
/// `x := x + 1; JU A7d1` with A7d0 unseen, IF FALSE would be named A7d0).
/// B being one IF with ELSE, `ELSE IF` and ELSIF are the same code and
/// labels, and the ELSIF is read as where the code tells nothing
/// (`mark_elsif`). Where a loop's head is at the target, its label is taken
/// after the fold's and names the address: `JU A7d6` over the ELSIF to the
/// WHILE after it, the chain's labels A7d3 to A7d5 (seed 47's FC20033).
pub(super) fn folded_form(
    then: &[Stmt],
    at: u32,
    seen: u32,
    head: bool,
    cont: Continue,
) -> Option<Folded> {
    let fold = |otherwise: Option<Vec<Stmt>>| Stmt::If {
        cond: Expr::Bool(otherwise.is_some()),
        then: match &otherwise {
            Some(_) => Vec::new(),
            None => then.to_vec(),
        },
        otherwise,
        chained: false,
    };
    let fits = |stmt: Stmt| {
        let number = match head {
            true => count(at, slice::from_ref(&stmt), &mut cont.clone()),
            false => named_end(&stmt, at, cont),
        };
        number == Some(seen)
    };
    if fits(fold(None)) {
        return None;
    }
    if let [
        Stmt::If {
            cond,
            then,
            otherwise,
            ..
        },
    ] = then
    {
        let link = Stmt::If {
            cond: cond.clone(),
            then: then.clone(),
            otherwise: otherwise.clone(),
            chained: true,
        };
        if fits(fold(Some(vec![link]))) {
            return Some(Folded::Chained);
        }
    }
    fits(fold(Some(then.to_vec()))).then_some(Folded::Else)
}

/// How many labels the compiler takes for `stmts`, `None` for a statement
/// no oracle run has counted yet (CASE, REPEAT, calls, RETURN, GOTO).
fn labels_of(stmts: &[Stmt]) -> Option<u32> {
    stmts
        .iter()
        .try_fold(0, |sum, stmt| Some(sum + labels_of_stmt(stmt)?))
}

fn labels_of_stmt(stmt: &Stmt) -> Option<u32> {
    match stmt {
        // A function's call is not counted: its block's numbers fit neither
        // form (lift464 FB10647, `x := FC10631(..)` in each THEN).
        Stmt::Assign { target, value } => (!invokes(target) && !invokes(value)).then_some(0),
        Stmt::Exit | Stmt::Continue => Some(0),
        // The head and the exit (lift605 FB13805, FB13807).
        Stmt::While { cond, body } if !invokes(cond) => Some(2 + labels_of(body)?),
        Stmt::For {
            start,
            end,
            step,
            body,
            ..
        } if *step == Expr::Int(1) && !invokes(start) && !invokes(end) => {
            Some(2 + labels_of(body)?)
        }
        Stmt::If { .. } => labels_of_chain(stmt),
        _ => None,
    }
}

/// An IF takes a label at each condition of its chain and, with an ELSIF or
/// an ELSE, one for the end: an ELSIF chain of two branches takes three
/// like `IF .. ELSE IF .. END_IF; END_IF` (lift605 FB13799, FB13800).
fn labels_of_chain(stmt: &Stmt) -> Option<u32> {
    let mut sum = 0;
    let mut link = stmt;
    let mut branches = 0;
    while let Stmt::If {
        cond,
        then,
        otherwise,
        ..
    } = link
    {
        if invokes(cond) {
            return None;
        }
        branches += 1;
        sum += 1 + labels_of(then)?;
        match otherwise.as_deref() {
            None => return Some(sum + u32::from(branches > 1)),
            Some([next @ Stmt::If { chained: true, .. }]) => link = next,
            Some(rest) => return Some(sum + 1 + labels_of(rest)?),
        }
    }
    None
}

/// The flag of the IF without ELSE that ends the chain of `stmts`, with
/// the labels the ELSIFs before it take: each one's own and its THEN's.
fn last_unchained(stmts: &mut [Stmt]) -> Option<(u32, &mut bool)> {
    match stmts {
        [
            Stmt::If {
                cond,
                then,
                otherwise: Some(next),
                chained: true,
            },
        ] if !invokes(cond) => {
            let own = 1 + labels_of(then)?;
            let (between, chained) = last_unchained(next)?;
            Some((own + between, chained))
        }
        [
            Stmt::If {
                cond,
                otherwise: None,
                chained,
                ..
            },
        ] if !invokes(cond) => Some((0, chained)),
        _ => None,
    }
}

/// Whether `expr` calls a function, which no oracle run has counted.
fn invokes(expr: &Expr) -> bool {
    let mut found = false;
    expr.each(&mut |part| found |= matches!(part, Expr::Invoke(_)));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(name: &str) -> Expr {
        Expr::Var(name.to_owned())
    }

    fn set(name: &str) -> Stmt {
        Stmt::Assign {
            target: var(name),
            value: Expr::Int(1),
        }
    }

    fn if_(cond: Expr, then: Vec<Stmt>) -> Stmt {
        Stmt::If {
            cond,
            then,
            otherwise: None,
            chained: false,
        }
    }

    fn while_(cond: Expr, body: Vec<Stmt>) -> Stmt {
        Stmt::While { cond, body }
    }

    /// Every `WHILE TRUE` form takes two labels, the same as a live-condition
    /// WHILE, and the CONTINUE inside one goes to the head. The numbers are
    /// the ones run pr1124g's twelve blocks gave, each block one loop followed
    /// by two `IF`s of one label each (`A #bin1; JCN A7dN`); FC24511 is the
    /// live-condition control with its body at `head+2`.
    ///
    /// This test is the rule's only check: no corpus block numbers a
    /// statement after a `WHILE TRUE` (`count` runs when a fold or an ELSIF
    /// after the loop needs the number), so dropping the guard moves no
    /// lifted text — the run is what says the number, and these are its rows.
    #[test]
    fn a_while_true_takes_two_labels_like_a_live_one() {
        let head = 0x7d0;
        // FC24501/FC24502: `WHILE TRUE DO itmp; END_WHILE` — the first IF's
        // label is A7d2, so the loop took the head and one more.
        let plain = [
            set("a"),
            while_(Expr::Bool(true), vec![set("b")]),
            if_(var("c"), vec![set("d")]),
        ];
        assert_eq!(count(head, &plain, &mut Continue::Taken), Some(0x7d3));
        // FC24503/FC24504: an EXIT in an IF, lift6 FC1863's shape.
        let exit = [
            set("a"),
            while_(
                Expr::Bool(true),
                vec![set("b"), if_(var("c"), vec![Stmt::Exit])],
            ),
            if_(var("d"), vec![set("e")]),
        ];
        assert_eq!(count(head, &exit, &mut Continue::Taken), Some(0x7d4));
        // FC24505/FC24506: a CONTINUE instead, the same two labels.
        let cont = [
            set("a"),
            while_(
                Expr::Bool(true),
                vec![set("b"), if_(var("c"), vec![Stmt::Continue])],
            ),
            if_(var("d"), vec![set("e")]),
        ];
        assert_eq!(count(head, &cont, &mut Continue::Taken), Some(0x7d4));
        // FC24507/FC24508: both, lift7h FC1876's shape.
        let both = [
            set("a"),
            while_(
                Expr::Bool(true),
                vec![
                    set("b"),
                    if_(var("c"), vec![Stmt::Exit]),
                    if_(var("d"), vec![Stmt::Continue]),
                ],
            ),
            if_(var("e"), vec![set("f")]),
        ];
        assert_eq!(count(head, &both, &mut Continue::Taken), Some(0x7d5));
        // FC24509/FC24510: an EXIT with no IF around it.
        let direct = [
            set("a"),
            while_(Expr::Bool(true), vec![set("b"), Stmt::Exit]),
            if_(var("c"), vec![set("d")]),
        ];
        assert_eq!(count(head, &direct, &mut Continue::Taken), Some(0x7d3));
        // FC24511/FC24512: the live-condition control, head+2 as known.
        let live = [
            set("a"),
            while_(var("c"), vec![set("b"), if_(var("d"), vec![Stmt::Exit])]),
            if_(var("e"), vec![set("f")]),
        ];
        assert_eq!(count(head, &live, &mut Continue::Taken), Some(0x7d4));
    }
}
