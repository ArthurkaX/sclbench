//! The compiler's jumps for a statement tree, forward: each statement by
//! its template (the module doc of `structure`), the jumps threaded past
//! `JU`s as the compiler does, the result cut into blocks by the rule of
//! `cfg::blocks`. The lifted blocks of a body the parser structured must
//! be what its tree emits: a difference is a template the parser guessed
//! and the compiler does not have, or one the model lacks.
//!
//! Stage one only reports the difference; the lifter's text does not
//! depend on it. Code a template computes for itself, a FOR's test and
//! increment and a CASE's tests, matches any statement or condition.

use crate::{
    ast::{Expr, Stmt},
    exec::{Lifted, LiftedExit},
};
use std::collections::{BTreeMap, BTreeSet};

/// Where a jump goes before the items are cut into blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Mark(usize);

/// A statement or condition a template computes itself.
#[derive(Debug, Clone, PartialEq)]
enum Part {
    Stmt(Stmt),
    Cond(Expr),
    Any,
}

#[derive(Debug, Clone)]
enum Item {
    Leaf(Part),
    /// To `to` when `cond` is `on`, else on.
    Branch {
        cond: Part,
        on: bool,
        to: Mark,
    },
    Goto(Mark),
    /// `BEU`.
    End,
    Place(Mark),
}

struct Loop {
    exit: Mark,
    next: Mark,
}

#[derive(Default)]
struct Emitter {
    items: Vec<Item>,
    marks: usize,
    loops: Vec<Loop>,
    /// Marks a jump to them stays at, though a `JU` follows: the end of an
    /// ELSIF chain without ELSE (`if_stmt`).
    stops: BTreeSet<Mark>,
    /// Marks no jump is threaded past, also one to a mark placed just
    /// before them: a CASE's ELSE and end (lift175 FC3704: `A7d1: JU A7da`,
    /// the arms' `JU A7d1` stay; lift173h FC3693, whose empty last arm
    /// `2, 4: ;` lies at the end, and its tests' `JC` stay there), and
    /// what ends where an IF's ELSE or THEN without ELSE ends (`if_stmt`).
    fences: BTreeSet<Mark>,
    labels: BTreeMap<String, Mark>,
    /// `Scl_CreateDebugInfo`, as the lifter read it: the compiler threads
    /// less (`while_stmt`).
    debug: bool,
    /// The ways out of IFs: the ELSE of one without ELSE, the end of one
    /// with.
    if_ends: BTreeSet<Mark>,
    /// The exits of REPEATs: only an EXIT goes there, as the test jumps
    /// back (`while_stmt`).
    repeat_exits: BTreeSet<Mark>,
}

impl Emitter {
    fn mark(&mut self) -> Mark {
        self.marks += 1;
        Mark(self.marks - 1)
    }

    fn place(&mut self, mark: Mark) {
        self.items.push(Item::Place(mark));
    }

    fn label(&mut self, name: &str) -> Mark {
        if let Some(&mark) = self.labels.get(name) {
            return mark;
        }
        let mark = self.mark();
        self.labels.insert(name.to_owned(), mark);
        mark
    }

    fn stmts(&mut self, stmts: &[Stmt]) {
        for (at, stmt) in stmts.iter().enumerate() {
            self.stmt(stmt);
            // With `Scl_CreateDebugInfo` the THEN's `JU end` of an IF with
            // ELSE stays at its end when an EXIT or CONTINUE follows the
            // IF: `JU A7d9; ..; A7d9: JU A7d6` (megaupl2 FC431, mega11
            // gen/FC431, opt=n debug=y: the THEN's `JU` lands on the
            // EXIT's own); so does a GOTO's (oracle lgoto1204 FC33024: `JU
            // A7d2; ..; A7d2: JU A000`, threaded to `JU A000` without the
            // option, FC33025).
            let jumps_next = matches!(
                stmts.get(at + 1),
                Some(Stmt::Exit | Stmt::Continue | Stmt::Goto(_))
            );
            if self.debug
                && jumps_next
                && matches!(
                    stmt,
                    Stmt::If {
                        otherwise: Some(_),
                        ..
                    }
                )
            {
                self.fence_ending();
            }
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Assign { .. } | Stmt::Call(_) => {
                self.items.push(Item::Leaf(Part::Stmt(stmt.clone())))
            }
            Stmt::If { .. } => self.if_stmt(stmt, false),
            Stmt::While { cond, body } => self.while_stmt(cond, body),
            Stmt::Repeat { body, until } => self.repeat(body, until),
            Stmt::For {
                counter,
                start,
                step,
                body,
                ..
            } => self.for_stmt(counter, start, step, body),
            Stmt::Case {
                arms, otherwise, ..
            } => self.case(arms, otherwise.as_deref()),
            Stmt::Exit | Stmt::Continue => {
                let target = self.loops.last().map(|innermost| match stmt {
                    Stmt::Exit => innermost.exit,
                    _ => innermost.next,
                });
                // EXIT outside a loop: the comparison fails on the jump.
                let target = target.unwrap_or_else(|| self.mark());
                self.items.push(Item::Goto(target));
            }
            Stmt::Return => self.items.push(Item::End),
            Stmt::Goto(name) => {
                let mark = self.label(name);
                self.items.push(Item::Goto(mark));
            }
            Stmt::Label(name) => {
                let mark = self.label(name);
                self.place(mark);
            }
        }
    }

    /// `cond; JCN else; then; JU end; else: ..; end:`; a condition the
    /// compiler folded to FALSE is a `JU` over the THEN (lift454 FC10510).
    /// `in_else`: the IF is the only statement of an ELSE.
    ///
    /// Where the jumps stop: the `JU`s of an ELSIF chain without ELSE stay
    /// at its end and its last JCN goes on (lift460 FC10574: `JU A7d3; ..
    /// A7d3: JU A7d0`, the latch; lift80h FC2800, all the chain's `JU`s);
    /// an IF written `ELSE IF .. END_IF` (not `chained`) fences its way
    /// out, no jump from inside it goes on (lift79 FC 2791 and FC2792,
    /// lift80h FC2805 and FC2806), where the IF around's own `JU` does;
    /// what ends with an ELSE, or with the THEN of an IF without ELSE, goes
    /// no further, where the IF's own JCN does (lift460 FC10576, lift171h
    /// FC3685 and FB3688, lift467 FC10694, lift507 FC11784: a FOR's exit
    /// `A7d6: JU A7d8`). What ends with a THEN before its `JU end` goes on.
    fn if_stmt(&mut self, stmt: &Stmt, in_else: bool) {
        let Stmt::If {
            cond,
            then,
            otherwise,
            chained,
        } = stmt
        else {
            return self.stmt(stmt);
        };
        let other = self.mark();
        if *cond == Expr::Bool(false) {
            self.items.push(Item::Goto(other));
        } else if *cond == Expr::Bool(true) {
            // Folded to TRUE: no test, the ELSE is dead code after the
            // THEN's `JU end` (lift522 FC12942).
        } else {
            self.items.push(Item::Branch {
                cond: Part::Cond(cond.clone()),
                on: false,
                to: other,
            });
        }
        self.stmts(then);
        let nested = in_else && !chained;
        let Some(otherwise) = otherwise else {
            if nested {
                self.fences.insert(other);
            }
            self.if_ends.insert(other);
            self.fence_ending();
            return self.place(other);
        };
        let end = self.mark();
        self.if_ends.insert(end);
        let chain_ends = without_else(otherwise);
        if nested {
            self.fences.insert(end);
        } else if chain_ends {
            self.stops.insert(end);
        }
        self.items.push(Item::Goto(end));
        // With `Scl_CreateDebugInfo` the JCN to an ELSE that starts with
        // EXIT stays at its `JU` (lift513 FC12902: `JCN A7d4; .. A7d4: JU
        // A7d1`), without it it goes on to the loop's exit (FC12901).
        if self.debug && matches!(otherwise.first(), Some(Stmt::Exit)) {
            self.fences.insert(other);
        }
        self.place(other);
        match otherwise.as_slice() {
            [only @ Stmt::If { .. }] => self.if_stmt(only, true),
            otherwise => {
                self.stmts(otherwise);
                self.fence_ending();
            }
        }
        self.place(end);
    }

    /// `head: cond; JCN exit; body; JU head; exit:`, WHILE TRUE without
    /// the test. With `Scl_CreateDebugInfo` the jumps to an IF's way out
    /// just before `JU head` stay there (lift483 FC11224, lift492 FB11431,
    /// lift502 FC11654: `JCN A7d5; .. A7d5: JU A7d0`), without it they go
    /// on (lift436 FC10256); so does an EXIT's out of a REPEAT there, `JU
    /// A7d8; .. A7d8: JU A7d4` (the pairwise fuzzer, seed 52's FC20020),
    /// where one out of a FOR or a WHILE goes on (lift502 FB11655, lift504
    /// FC11709), and so does a loop's own test (lift504 FB11717, lift480
    /// FC11172).
    fn while_stmt(&mut self, cond: &Expr, body: &[Stmt]) {
        let (head, exit) = (self.mark(), self.mark());
        self.place(head);
        if *cond != Expr::Bool(true) {
            self.items.push(Item::Branch {
                cond: Part::Cond(cond.clone()),
                on: false,
                to: exit,
            });
        }
        self.inside(exit, head, body);
        if self.debug {
            let ifs = self
                .ending()
                .into_iter()
                .filter(|mark| self.if_ends.contains(mark) || self.repeat_exits.contains(mark));
            self.fences.extend(ifs.collect::<Vec<_>>());
        }
        self.items.push(Item::Goto(head));
        self.place(exit);
    }

    /// `head: body; until; JCN head`; CONTINUE goes to the test.
    fn repeat(&mut self, body: &[Stmt], until: &Expr) {
        let (head, test, exit) = (self.mark(), self.mark(), self.mark());
        self.repeat_exits.insert(exit);
        self.place(head);
        self.inside(exit, test, body);
        self.place(test);
        self.items.push(Item::Branch {
            cond: Part::Cond(until.clone()),
            on: false,
            to: head,
        });
        self.place(exit);
    }

    /// `counter := start; head: test; JCN exit; body; next: counter :=
    /// counter + step; JU head; exit:`. A step that is not a constant
    /// picks the test by its sign: `JC up; test; JCN exit; JU body; up:
    /// test; JCN exit; body: ..` (lift28 FC 2160).
    fn for_stmt(&mut self, counter: &str, start: &Expr, step: &Expr, body: &[Stmt]) {
        let (head, next, exit) = (self.mark(), self.mark(), self.mark());
        self.items.push(Item::Leaf(Part::Stmt(Stmt::Assign {
            target: Expr::Var(counter.to_owned()),
            value: start.clone(),
        })));
        self.place(head);
        let test = |to| Item::Branch {
            cond: Part::Any,
            on: false,
            to,
        };
        if matches!(step, Expr::Int(_)) {
            self.items.push(test(exit));
        } else {
            let (up, first) = (self.mark(), self.mark());
            // The two tests' `JCN exit` stay at the exit (lift113 FC3243:
            // `A7d3: JU A7d5`), where a constant step's goes on.
            self.fences.insert(exit);
            self.items.push(Item::Branch {
                cond: Part::Any,
                on: true,
                to: up,
            });
            self.items.push(test(exit));
            self.items.push(Item::Goto(first));
            self.place(up);
            self.items.push(test(exit));
            self.place(first);
        }
        self.inside(exit, next, body);
        self.place(next);
        self.items.push(Item::Leaf(Part::Any));
        self.items.push(Item::Goto(head));
        self.place(exit);
    }

    /// Per arm its labels' tests, each `JC body`, then `JU` to the next
    /// arm's tests; the body follows and ends with `JU end`; the last
    /// arm's `JU` goes to the ELSE or the end, and without ELSE its body
    /// falls to the end (lift8 FC 1890-1909, lift75 FC 2756). Only the
    /// end is fenced: the last arm's `JU` to the ELSE goes on through the
    /// ELSE's first jump, an EXIT, CONTINUE, RETURN or a folded IF's
    /// (lift527 FC12998-13004).
    fn case(&mut self, arms: &[crate::ast::Arm], otherwise: Option<&[Stmt]>) {
        let (other, end) = (self.mark(), self.mark());
        self.fences.insert(end);
        for (index, arm) in arms.iter().enumerate() {
            let last = index + 1 == arms.len();
            let (body, following) = (self.mark(), if last { other } else { self.mark() });
            for _ in &arm.labels {
                self.items.push(Item::Branch {
                    cond: Part::Any,
                    on: true,
                    to: body,
                });
            }
            self.items.push(Item::Goto(following));
            self.place(body);
            self.stmts(&arm.body);
            if !last || otherwise.is_some() {
                self.items.push(Item::Goto(end));
            }
            if !last {
                self.place(following);
            }
        }
        self.place(other);
        self.stmts(otherwise.unwrap_or_default());
        self.place(end);
    }

    /// Fences the marks placed last, where nothing follows them yet.
    fn fence_ending(&mut self) {
        let ending = self.ending();
        self.fences.extend(ending);
    }

    /// The marks placed last, where nothing follows them yet.
    fn ending(&self) -> Vec<Mark> {
        let placed = self.items.iter().rev().map_while(|item| match item {
            Item::Place(mark) => Some(*mark),
            _ => None,
        });
        placed.collect()
    }

    fn inside(&mut self, exit: Mark, next: Mark, body: &[Stmt]) {
        self.loops.push(Loop { exit, next });
        self.stmts(body);
        self.loops.pop();
    }

    /// Finishes the items with the code's `BE` and cuts them into blocks.
    fn finish(mut self) -> (Vec<Cut>, BTreeMap<Mark, usize>) {
        // The code ends with `BE`.
        self.items.push(Item::End);
        thread(&mut self.items, &self.stops, &self.fences);
        cut(&self.items)
    }
}

/// Whether an ELSE is an ELSIF chain that ends without ELSE.
pub(super) fn without_else(otherwise: &[Stmt]) -> bool {
    match otherwise {
        [
            Stmt::If {
                otherwise,
                chained: true,
                ..
            },
        ] => otherwise.as_deref().is_none_or(without_else),
        _ => false,
    }
}

/// The items with every jump to a `JU` sent on to that `JU`'s target: the
/// compiler leaves the `JU` behind (lift3 FC 1732, lift6 FC 1857).
fn thread(items: &mut [Item], stops: &BTreeSet<Mark>, fences: &BTreeSet<Mark>) {
    let mut at = BTreeMap::new();
    for (index, item) in items.iter().enumerate() {
        if let Item::Place(mark) = item {
            at.insert(*mark, index);
        }
    }
    let lead = |mut mark: Mark, items: &[Item]| {
        // A ring of `JU`s is an endless loop; the bound stops it.
        for _ in 0..items.len() {
            // A GOTO to a label the body does not place goes nowhere.
            let Some(&start) = at.get(&mark) else { break };
            let mut placed = items[start..].iter().map_while(|item| match item {
                Item::Place(placed) => Some(placed),
                _ => None,
            });
            if stops.contains(&mark) || placed.any(|placed| fences.contains(placed)) {
                break;
            }
            match items[start..]
                .iter()
                .find(|item| !matches!(item, Item::Place(_)))
            {
                Some(Item::Goto(next)) if *next != mark => mark = *next,
                _ => break,
            }
        }
        mark
    };
    for index in 0..items.len() {
        let led = match &items[index] {
            Item::Goto(to) | Item::Branch { to, .. } => lead(*to, items),
            _ => continue,
        };
        match &mut items[index] {
            Item::Goto(to) | Item::Branch { to, .. } => *to = led,
            _ => {}
        }
    }
}

/// A block the items are cut into, like a lifted one.
#[derive(Debug)]
struct Cut {
    stmts: Vec<Part>,
    exit: Item,
}

/// The blocks of the items: a block starts where a jump goes and after
/// each jump, as `cfg::blocks` cuts the code; each mark gives the block
/// it starts or lies in. The items end with `Item::End` (`emit`), which
/// closes the last block.
fn cut(items: &[Item]) -> (Vec<Cut>, BTreeMap<Mark, usize>) {
    let targets: BTreeSet<Mark> = items
        .iter()
        .filter_map(|item| match item {
            Item::Goto(to) | Item::Branch { to, .. } => Some(*to),
            _ => None,
        })
        .collect();
    let mut blocks = Vec::new();
    let mut block_of = BTreeMap::new();
    // The open block's statements; none before its first.
    let mut open: Option<Vec<Part>> = None;
    for (at, item) in items.iter().enumerate() {
        // The `JU` of an IF folded to FALSE is a block of its own, as the
        // lifter cuts it (`cfg::blocks`): no jump reaches the code after.
        let unreached = || {
            items[at + 1..]
                .iter()
                .find(|item| !matches!(item, Item::Place(mark) if !targets.contains(mark)))
                .is_some_and(|item| matches!(item, Item::Leaf(_) | Item::Branch { .. } | Item::End))
        };
        if let Item::Goto(to) = item
            && open.as_ref().is_some_and(|stmts| !stmts.is_empty())
            && unreached()
            && let Some(stmts) = open.take()
        {
            blocks.push(Cut {
                stmts,
                exit: Item::Place(*to),
            });
        }
        match item {
            Item::Place(mark) => {
                if targets.contains(mark)
                    && let Some(stmts) = open.take()
                {
                    blocks.push(Cut {
                        stmts,
                        exit: Item::Place(*mark),
                    });
                }
                block_of.insert(*mark, blocks.len());
            }
            Item::Leaf(part) => open.get_or_insert_with(Vec::new).push(part.clone()),
            Item::Goto(_) | Item::Branch { .. } | Item::End => blocks.push(Cut {
                stmts: open.take().unwrap_or_default(),
                exit: item.clone(),
            }),
        }
    }
    (blocks, block_of)
}

/// Where the jumps `body` emits differ from those of the lifted blocks:
/// the first block that differs, with both sides, or `None` when they
/// agree. A lifted block without statements that falls on is steps the
/// lifter folded away (a spill, a scratch word), no boundary of the
/// compiler's.
pub(crate) fn check(body: &[Stmt], lifted: &[Lifted], debug: bool) -> Option<String> {
    let (cuts, block_of) = emit(body, debug);
    let bare = |block: &Lifted| block.stmts.is_empty() && block.exit == LiftedExit::Fall;
    // Each lifted block's index among the kept ones, a bare one that of
    // the block it falls into. A call's EN has no jump in the lifted code:
    // the block of the jump, the call's and the join after it are one.
    let mut index = Vec::with_capacity(lifted.len() + 1);
    let mut kept: Vec<Lifted> = Vec::new();
    let mut joining = 0;
    for (number, block) in lifted.iter().enumerate() {
        let at = kept.len();
        // A jump that lands on the guard's block makes it the join of an IF,
        // not the `EN := FALSE` block the statements before fall into.
        let targeted = lifted.iter().any(|other| {
            matches!(&other.exit, LiftedExit::Branch { target, .. } | LiftedExit::Goto(target) if *target == number)
        });
        match kept.last_mut() {
            Some(last) if joining > 0 => {
                index.push(at - 1);
                last.stmts.extend(block.stmts.iter().cloned());
                last.exit = block.exit.clone();
                joining = joining - 1 + if block.guard { 2 } else { 0 };
                continue;
            }
            // `EN := FALSE` has its `CLR; SAVE; JU` in a block of its own,
            // which the statements before fall into (oracle en1128a
            // FC30402): that block, the call's and the join are one.
            Some(last)
                if block.guard
                    && block.stmts.is_empty()
                    && last.exit == LiftedExit::Fall
                    && !targeted =>
            {
                index.push(at - 1);
                joining = 2;
                continue;
            }
            _ => index.push(at),
        }
        if block.guard {
            joining = 2;
            kept.push(block.clone());
        } else if !bare(block) {
            kept.push(block.clone());
        }
    }
    index.push(kept.len());
    if kept.is_empty() && body.is_empty() {
        return None;
    }
    for (at, (cut, block)) in cuts.iter().zip(&kept).enumerate() {
        if !agrees(cut, block, &block_of, &index) {
            return Some(format!(
                "block {at} at {}: emitted {} {}, lifted {} {}",
                block.offset,
                cut.stmts.len(),
                describe(&cut.exit, &block_of),
                block.stmts.len(),
                describe_lifted(&block.exit, &index),
            ));
        }
    }
    (cuts.len() != kept.len())
        .then(|| format!("{} blocks emitted, {} lifted", cuts.len(), kept.len()))
}

/// The blocks `body` compiles to, with the block of each mark.
fn emit(body: &[Stmt], debug: bool) -> (Vec<Cut>, BTreeMap<Mark, usize>) {
    let mut emitter = Emitter {
        debug,
        ..Emitter::default()
    };
    emitter.stmts(body);
    emitter.finish()
}

/// Whether the cut block is the lifted one: the same statements, but
/// those a template computes, and the same exit to the same block.
fn agrees(cut: &Cut, block: &Lifted, block_of: &BTreeMap<Mark, usize>, index: &[usize]) -> bool {
    let exit = match (&cut.exit, &block.exit) {
        // A block cut before a mark falls into the next.
        (Item::Place(_), LiftedExit::Fall) | (Item::End, LiftedExit::End) => true,
        (Item::Goto(to), LiftedExit::Goto(target)) => block_of.get(to) == index.get(*target),
        (
            Item::Branch { cond, on, to },
            LiftedExit::Branch {
                cond: lifted,
                target,
                on: lifted_on,
                ..
            },
        ) => {
            on == lifted_on
                && block_of.get(to) == index.get(*target)
                && part_agrees(cond, &Part::Cond(lifted.clone()))
        }
        _ => false,
    };
    exit && cut.stmts.len() == block.stmts.len()
        && cut
            .stmts
            .iter()
            .zip(&block.stmts)
            .all(|(part, stmt)| part_agrees(part, &Part::Stmt(stmt.clone())))
}

fn part_agrees(emitted: &Part, lifted: &Part) -> bool {
    *emitted == Part::Any || emitted == lifted
}

/// A block index, or `?` for a mark the body never places.
fn block_text(block: Option<&usize>) -> String {
    block.map_or_else(|| "?".to_owned(), usize::to_string)
}

fn describe(exit: &Item, block_of: &BTreeMap<Mark, usize>) -> String {
    match exit {
        Item::Place(_) => "fall".to_owned(),
        Item::Goto(to) => format!("goto {}", block_text(block_of.get(to))),
        Item::Branch { on, to, .. } => format!("branch {on} {}", block_text(block_of.get(to))),
        Item::End | Item::Leaf(_) => "end".to_owned(),
    }
}

fn describe_lifted(exit: &LiftedExit, index: &[usize]) -> String {
    match exit {
        LiftedExit::Fall => "fall".to_owned(),
        LiftedExit::Goto(to) => format!("goto {}", block_text(index.get(*to))),
        LiftedExit::Branch { on, target, .. } => {
            format!("branch {on} {}", block_text(index.get(*target)))
        }
        LiftedExit::End => "end".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{Arm, Label};

    fn var(name: &str) -> Expr {
        Expr::Var(name.to_owned())
    }

    fn set(name: &str) -> Stmt {
        Stmt::Assign {
            target: var(name),
            value: Expr::Int(1),
        }
    }

    fn if_(cond: Expr, then: Vec<Stmt>, otherwise: Option<Vec<Stmt>>, chained: bool) -> Stmt {
        Stmt::If {
            cond,
            then,
            otherwise,
            chained,
        }
    }

    fn while_(cond: &str, body: Vec<Stmt>) -> Stmt {
        Stmt::While {
            cond: var(cond),
            body,
        }
    }

    /// Per block its statements and exit, the targets as block indices.
    fn shape(body: &[Stmt], debug: bool) -> Vec<String> {
        let (cuts, block_of) = emit(body, debug);
        let cuts = cuts.iter();
        cuts.map(|cut| format!("{} {}", cut.stmts.len(), describe(&cut.exit, &block_of)))
            .collect()
    }

    /// One row per oracle run, its source cut down to the jumps that tell
    /// the rule, and the blocks of its STL.
    #[test]
    fn jumps_stop_where_the_compiler_leaves_them() {
        let rows: Vec<(&str, Vec<Stmt>, &[&str])> = vec![
            // WHILE c DO x; IF a THEN x ELSIF FALSE THEN EXIT END_IF END_WHILE; x
            (
                "lift460 FC10574",
                vec![
                    while_(
                        "c",
                        vec![
                            set("x"),
                            if_(
                                var("a"),
                                vec![set("x")],
                                Some(vec![if_(Expr::Bool(false), vec![Stmt::Exit], None, true)]),
                                false,
                            ),
                        ],
                    ),
                    set("x"),
                ],
                &[
                    "0 branch false 6",
                    "1 branch false 0",
                    "1 goto 5",
                    "0 goto 0",
                    "0 goto 6",
                    "0 goto 0",
                    "1 end",
                ],
            ),
            // IF a THEN IF b THEN x ELSE IF c THEN x END_IF END_IF ELSE x END_IF
            (
                "lift79 FC2792",
                vec![if_(
                    var("a"),
                    vec![if_(
                        var("b"),
                        vec![set("x")],
                        Some(vec![if_(var("c"), vec![set("x")], None, false)]),
                        false,
                    )],
                    Some(vec![set("x")]),
                    false,
                )],
                &[
                    "0 branch false 6",
                    "0 branch false 3",
                    "1 goto 7",
                    "0 branch false 5",
                    "1 fall",
                    "0 goto 7",
                    "1 fall",
                    "0 end",
                ],
            ),
            // x; IF p THEN CASE k OF 1: x; 2, 4: ; END_CASE ELSE x END_IF
            (
                "lift173h FC3693",
                vec![
                    set("x"),
                    if_(
                        var("p"),
                        vec![Stmt::Case {
                            selector: var("k"),
                            arms: vec![
                                Arm {
                                    labels: vec![Label::Value(1)],
                                    body: vec![set("x")],
                                },
                                Arm {
                                    labels: vec![Label::Value(2), Label::Value(4)],
                                    body: vec![],
                                },
                            ],
                            otherwise: None,
                        }],
                        Some(vec![set("x")]),
                        false,
                    ),
                ],
                &[
                    "1 branch false 8",
                    "0 branch true 3",
                    "0 goto 4",
                    "1 goto 7",
                    "0 branch true 7",
                    "0 branch true 7",
                    "0 goto 7",
                    "0 goto 9",
                    "1 fall",
                    "0 end",
                ],
            ),
            // x; IF p THEN IF q THEN x; IF r THEN IF k THEN x END_IF END_IF
            // ELSE x END_IF ELSIF r THEN x END_IF
            (
                "lift171h FC3685",
                vec![
                    set("x"),
                    if_(
                        var("p"),
                        vec![if_(
                            var("q"),
                            vec![
                                set("x"),
                                if_(
                                    var("r"),
                                    vec![if_(var("k"), vec![set("x")], None, false)],
                                    None,
                                    false,
                                ),
                            ],
                            Some(vec![set("x")]),
                            false,
                        )],
                        Some(vec![if_(var("r"), vec![set("x")], None, true)]),
                        false,
                    ),
                ],
                &[
                    "1 branch false 7",
                    "0 branch false 6",
                    "1 branch false 9",
                    "0 branch false 5",
                    "1 fall",
                    "0 goto 9",
                    "1 goto 9",
                    "0 branch false 9",
                    "1 fall",
                    "0 end",
                ],
            ),
            // WHILE c DO IF a THEN x ELSE FOR i := 1 TO 2 DO x END_FOR END_IF END_WHILE
            (
                "lift507 FC11784",
                vec![while_(
                    "c",
                    vec![if_(
                        var("a"),
                        vec![set("x")],
                        Some(vec![Stmt::For {
                            counter: "i".to_owned(),
                            start: Expr::Int(1),
                            end: Expr::Int(2),
                            step: Expr::Int(1),
                            body: vec![set("x")],
                        }]),
                        false,
                    )],
                )],
                &[
                    "0 branch false 7",
                    "0 branch false 3",
                    "1 goto 0",
                    "1 fall",
                    "0 branch false 6",
                    "2 goto 4",
                    "0 goto 0",
                    "0 end",
                ],
            ),
        ];
        for (run, body, blocks) in rows {
            assert_eq!(shape(&body, false), blocks, "{run}");
        }
    }

    /// WHILE c DO x; IF a THEN RETURN END_IF END_WHILE; x: the IF's JCN
    /// goes to `JU head` with `Scl_CreateDebugInfo` (lift483 FC11224), on
    /// to the head without it (lift436 FC10256).
    #[test]
    fn debug_info_keeps_an_if_at_the_latch() {
        let body = [
            while_(
                "c",
                vec![set("x"), if_(var("a"), vec![Stmt::Return], None, false)],
            ),
            set("x"),
        ];
        let blocks = |jcn: &'static str| ["0 branch false 4", jcn, "0 end", "0 goto 0", "1 end"];
        assert_eq!(shape(&body, true), blocks("1 branch false 3"));
        assert_eq!(shape(&body, false), blocks("1 branch false 0"));
    }

    /// WHILE c DO IF a THEN x ELSIF b THEN EXIT ELSE EXIT END_IF END_WHILE;
    /// x: the JCN of `b` stays at the ELSE's EXIT with
    /// `Scl_CreateDebugInfo` (lift513 FC12902), goes on to the exit without
    /// it (FC12901).
    #[test]
    fn debug_info_keeps_a_jump_to_an_else_that_exits() {
        let elsif = if_(var("b"), vec![Stmt::Exit], Some(vec![Stmt::Exit]), true);
        let body = [
            while_(
                "c",
                vec![if_(var("a"), vec![set("x")], Some(vec![elsif]), false)],
            ),
            set("x"),
        ];
        // `x; JU A7d3` stays too: the end of the IF before the latch.
        let debug = [
            "0 branch false 8",
            "0 branch false 3",
            "1 goto 7",
            "0 branch false 6",
        ];
        let debug_rest = ["0 goto 8", "0 goto 7", "0 goto 8", "0 goto 0", "1 end"];
        assert_eq!(shape(&body, true), [&debug[..], &debug_rest[..]].concat());
        let plain = [
            "0 branch false 8",
            "0 branch false 3",
            "1 goto 0",
            "0 branch false 8",
        ];
        let plain_rest = ["0 goto 8", "0 goto 0", "0 goto 8", "0 goto 0", "1 end"];
        assert_eq!(shape(&body, false), [&plain[..], &plain_rest[..]].concat());
    }

    #[test]
    fn a_goto_to_a_label_never_placed_does_not_panic() {
        assert_eq!(
            shape(&[Stmt::Goto("m".to_owned())], false),
            ["0 goto ?", "0 end"]
        );
    }
}
