//! Statements over the lifted blocks, by the compiler's templates
//! (lift-notes; oracle lift3 FC 1726, 1730, 1732, lift2 FC 1710-1713,
//! lift6 FC 1850-1869):
//!
//! - IF: `cond; JCN else; then; JU end; else: ...; end:`, without ELSE
//!   `cond; JCN end; then; end:`.
//! - WHILE: `head: cond; JCN exit; body; JU head; exit:`; with a constant
//!   condition TRUE the head has no test.
//! - REPEAT: `body: ...; cond; JCN body`.
//! - FOR: a WHILE whose test compares the counter with a constant or with
//!   the end value spilled before the loop, after `counter := start`, and
//!   whose body ends with `counter := counter + step`.
//! - EXIT, CONTINUE: `JU` to the loop's exit or continue point; RETURN:
//!   `BEU`.
//! - CASE (lift8 FC 1890-1909): per arm its labels' tests, each `JC body`
//!   (a value `L v; ==I`, a range `lo <= sel AND hi >= sel`), then `JU` to
//!   the next arm's tests; the body follows and ends with `JU end`; the
//!   last `JU` goes to the ELSE or the end. The selector is evaluated once
//!   (`T LW n` after the first test).
//!
//! The compiler threads a jump to a `JU` straight to that `JU`'s target
//! (FC 1732: an inner IF jumps to the outer IF's end; lift6 FC 1857: an
//! IF's JCN goes to the loop exit its ELSE jumps to) and leaves the `JU`
//! behind, dead. So targets are compared by where they lead: through
//! blocks that only jump on. Every jump must be accounted for by a
//! template; anything else is `Unsupported`. The one exception is a jump
//! to a label of the source that no template explains: a GOTO (see
//! [`user_labels`]).
//!
//! The templates are read by statement kind: `loops` for WHILE, REPEAT and
//! FOR, `case` for CASE, `branch` for IF and `folded` for the conditions the
//! compiler folded to TRUE or FALSE; `ends` says where a statement ends and
//! `case::label` reads a CASE test. `emit` checks a body by writing the
//! jumps the templates would compile to.

use crate::{
    ast::{Expr, Stmt},
    error::{Reason, Unsupported},
    exec::{Lifted, LiftedExit},
};
use std::collections::{BTreeMap, BTreeSet};

mod branch;
mod case;
mod emit;
mod ends;
mod folded;
mod labels;
mod loops;
mod numbered;
use numbered::Counted;
mod roles;
pub(crate) use emit::check;
pub(crate) use labels::{compiler_labels, user_labels};
use roles::Role;

/// The statements of `blocks`; `labels` names the blocks, by offset, that
/// start at a label of the source. `debug`: `Scl_CreateDebugInfo` as the
/// lifter read it, which tells some templates apart (`Parser::debug`).
pub(crate) fn body(
    blocks: &[Lifted],
    labels: &BTreeMap<usize, String>,
    numbers: &BTreeMap<usize, u16>,
    debug: bool,
) -> Result<Vec<Stmt>, Unsupported> {
    let named = blocks
        .iter()
        .map(|block| labels.get(&block.offset).cloned())
        .collect::<Vec<_>>();
    let numbers = blocks
        .iter()
        .map(|block| numbers.get(&block.offset).copied())
        .collect::<Vec<_>>();
    let named = Named {
        labels: &named,
        numbers: &numbers,
    };
    // The first pass finds the GOTOs; the second writes their labels,
    // which a FOR's start before its header must not separate from it.
    let first = parse(blocks, named, BTreeSet::new(), debug)?;
    let wanted = first.gotos;
    if wanted.is_empty() {
        return Ok(first.stmts);
    }
    let second = parse(blocks, named, wanted.clone(), debug)?;
    let mut written = Vec::new();
    collect_labels(&second.stmts, &mut written);
    written.sort();
    if second.gotos != wanted || written != wanted.iter().cloned().collect::<Vec<_>>() {
        return Err(Unsupported::at(
            blocks.first().map_or(0, |block| block.offset),
            Reason::Structure,
        ));
    }
    Ok(second.stmts)
}

/// Whether `body` jumps as the code does, with `Scl_CreateDebugInfo` or
/// without it (see [`check`]).
pub(crate) fn fits(body: &[Stmt], blocks: &[Lifted], debug: bool) -> bool {
    check(body, blocks, debug).is_none() || check(body, blocks, true).is_none()
}

/// The statements of code without stored label names (an upload), where
/// only the jumps tell where a GOTO of the source lands: the first block
/// that, as the one label, gives a body whose jumps are the code's, else
/// every block as a possible label. A label is named by its offset as
/// `project stl --offsets` shows it; the compiler numbers it A000 again.
pub(crate) fn body_without_labels(
    blocks: &[Lifted],
    numbers: &BTreeMap<usize, u16>,
    debug: bool,
) -> Option<Vec<Stmt>> {
    let label = |block: &Lifted| (block.offset, format!("label_{:04x}", block.offset));
    blocks
        .iter()
        .map(|block| BTreeMap::from([label(block)]))
        .chain([blocks.iter().map(label).collect()])
        .find_map(|labels| {
            body(blocks, &labels, numbers, debug)
                .ok()
                .filter(|body| fits(body, blocks, debug))
        })
}

struct Parsed {
    stmts: Vec<Stmt>,
    gotos: BTreeSet<String>,
}

/// What the labels say of each block: the label of the source it starts
/// at, and the number of the compiler's label there.
#[derive(Clone, Copy)]
struct Named<'b> {
    labels: &'b [Option<String>],
    numbers: &'b [Option<u16>],
}

fn parse(
    blocks: &[Lifted],
    named: Named<'_>,
    wanted: BTreeSet<String>,
    debug: bool,
) -> Result<Parsed, Unsupported> {
    let end = blocks.len();
    let mut parser = Parser {
        blocks,
        leads: leads(blocks),
        roles: roles::of(blocks),
        loops: Vec::new(),
        open: BTreeSet::new(),
        trimmed: BTreeSet::new(),
        until: BTreeSet::new(),
        then_jumps: BTreeMap::new(),
        arm_ends: BTreeSet::new(),
        named: named.labels,
        numbers: named.numbers,
        wanted,
        gotos: BTreeSet::new(),
        flat: BTreeSet::new(),
        debug,
        entry: Some(u32::from(labels::FIRST_OWN)),
        before: None,
        else_head: None,
    };
    parser.flat = parser.goto_loops();
    let stmts = parser.sequence(0, end, end)?;
    Ok(Parsed {
        stmts,
        gotos: parser.gotos,
    })
}

/// The labels the body declares: those it writes, in order.
pub(crate) fn goto_labels(stmts: &[Stmt]) -> Vec<String> {
    let mut labels = Vec::new();
    collect_labels(stmts, &mut labels);
    labels.sort();
    labels
}

/// The labels written in `stmts`, nested ones included.
fn collect_labels(stmts: &[Stmt], into: &mut Vec<String>) {
    for stmt in stmts {
        match stmt {
            Stmt::Label(label) => into.push(label.clone()),
            Stmt::If {
                then, otherwise, ..
            } => {
                collect_labels(then, into);
                collect_labels(otherwise.as_deref().unwrap_or(&[]), into);
            }
            Stmt::While { body, .. } | Stmt::Repeat { body, .. } | Stmt::For { body, .. } => {
                collect_labels(body, into);
            }
            Stmt::Case {
                arms, otherwise, ..
            } => {
                for arm in arms {
                    collect_labels(&arm.body, into);
                }
                collect_labels(otherwise.as_deref().unwrap_or(&[]), into);
            }
            Stmt::Assign { .. }
            | Stmt::Call(_)
            | Stmt::Exit
            | Stmt::Continue
            | Stmt::Return
            | Stmt::Goto(_) => {}
        }
    }
}

/// Where a jump to each block, and to the end, leads: past blocks that
/// have no statements and only jump on.
fn leads(blocks: &[Lifted]) -> Vec<usize> {
    (0..=blocks.len())
        .map(|start| {
            let mut at = start;
            // A ring of bare jumps is an endless loop; the bound stops it.
            for _ in 0..blocks.len() {
                match blocks.get(at) {
                    Some(block) if block.stmts.is_empty() => match block.exit {
                        LiftedExit::Goto(target) => at = target,
                        _ => break,
                    },
                    _ => break,
                }
            }
            at
        })
        .collect()
}

struct Parser<'b> {
    blocks: &'b [Lifted],
    leads: Vec<usize>,
    /// What each block is to the templates (`roles`).
    roles: Vec<Role>,
    /// The loops around the block being parsed, innermost last.
    loops: Vec<Loop>,
    /// Headers whose loop is being parsed: their body starts there again.
    open: BTreeSet<usize>,
    /// Latches whose last statement a FOR took as its increment.
    trimmed: BTreeSet<usize>,
    /// REPEAT latches: the back branch is the UNTIL, so the body falls off
    /// its end.
    until: BTreeSet<usize>,
    /// Where the `JU` that ends a THEN goes, by the block whose JCN opens
    /// the IF.
    then_jumps: BTreeMap<usize, usize>,
    /// Blocks whose `JU` is a CASE arm's jump to the end, not a statement
    /// of the arm's body.
    arm_ends: BTreeSet<usize>,
    /// The label of the source each block starts at, if any.
    named: &'b [Option<String>],
    /// The number of the compiler's label each block starts at, if any
    /// (see [`compiler_labels`]).
    numbers: &'b [Option<u16>],
    /// The labels to write: those the GOTOs of a first pass go to.
    wanted: BTreeSet<String>,
    /// The labels the GOTOs found so far go to.
    gotos: BTreeSet<String>,
    /// Headers at a label of the source whose loop no template explains:
    /// they are ordinary blocks, the back jump a GOTO.
    flat: BTreeSet<usize>,
    /// `Scl_CreateDebugInfo`: with it a CONTINUE goes to a label of its
    /// own, apart from where IFs end before the loop's step (`branch`).
    debug: bool,
    /// The number the compiler's next label takes where the sequence about
    /// to be parsed starts, when the labels before it are counted
    /// (`numbered`); `sequence` takes it.
    entry: Option<u32>,
    /// The same for the IF about to be parsed; `branch` takes it.
    before: Option<u32>,
    /// Where the ELSE being parsed starts: an IF there may be an ELSIF,
    /// which takes no label for its end, so its ELSE is not counted.
    else_head: Option<usize>,
}

struct Loop {
    /// The block after the loop: EXIT.
    exit: usize,
    /// Where CONTINUE goes, when it has a block of its own.
    next: Option<usize>,
}

impl Parser<'_> {
    fn same(&self, a: usize, b: usize) -> bool {
        self.leads[a] == self.leads[b]
    }

    fn stmts(&self, at: usize) -> &[Stmt] {
        let stmts = &self.blocks[at].stmts;
        if self.trimmed.contains(&at) {
            &stmts[..stmts.len() - 1]
        } else {
            stmts
        }
    }

    /// The number of statements block `at` ends: its own, and those of
    /// the blocks that only fall into it when it is a bare `JU` cut off
    /// them (`cfg::blocks` cuts the `JU` of a folded IF).
    fn own(&self, at: usize) -> usize {
        let mut own = self.stmts(at).len();
        if own > 0 {
            return own;
        }
        let jumped_to = |block: usize| {
            self.blocks.iter().any(|lifted| {
                matches!(lifted.exit, LiftedExit::Goto(to) | LiftedExit::Branch { target: to, .. } if to == block)
            })
        };
        let mut block = at;
        while block > 0 && !jumped_to(block) && self.blocks[block - 1].exit == LiftedExit::Fall {
            block -= 1;
            own += self.stmts(block).len();
        }
        own
    }

    /// The statements of blocks `from..to`; control goes on to `next`
    /// when they complete, by falling into `to` or jumping to where `next`
    /// leads.
    fn sequence(&mut self, from: usize, to: usize, next: usize) -> Result<Vec<Stmt>, Unsupported> {
        let mut stmts = Vec::new();
        let mut at = from;
        let mut counted = Counted::new(self.entry.take(), self.continue_label());
        // Past the sequence only the root has nothing around it.
        let root = from == 0 && to == self.blocks.len();
        while at < to {
            if !self.open.contains(&at)
                && let Some(label) = self.named[at]
                    .as_ref()
                    .filter(|label| self.wanted.contains(*label))
            {
                stmts.push(Stmt::Label(label.clone()));
            }
            if self.blocks[at].latch.is_some()
                && !self.open.contains(&at)
                && !self.flat.contains(&at)
            {
                let header = at;
                at = self.cycle(at, &mut stmts)?;
                counted.after_loop(&stmts, self.numbers[header]);
                continue;
            }
            stmts.extend(self.stmts(at).iter().cloned());
            let exit = if self.until.contains(&at) {
                LiftedExit::Fall
            } else {
                self.blocks[at].exit.clone()
            };
            match self.step(at, exit, (to, next), root, &mut stmts, &mut counted)? {
                Some(after) => {
                    at = after;
                    continue;
                }
                // Control left the sequence: what follows must be dead.
                None if (at + 1..to)
                    .all(|rest| self.roles[rest].orphan().is_some() || self.epilogue(rest)) =>
                {
                    at = to;
                }
                // Code after a GOTO that a label of the source starts is
                // reached by that label (megaupl2 FC208: `GOTO Fin; Lb2:
                // o := 2`).
                None if at + 1 < to
                    && matches!(stmts.last(), Some(Stmt::Goto(_)))
                    && self.label_at(at + 1).is_some() =>
                {
                    at += 1;
                }
                // Statements after a GOTO stay in the code, no jump reaches
                // them (oracle lgoto1204 FC33056: `GOTO retry; acc := acc + 9`).
                None if at + 1 < to
                    && matches!(stmts.last(), Some(Stmt::Goto(_)))
                    && self.blocks[at + 1].unreached
                    && !self.blocks[at + 1].stmts.is_empty() =>
                {
                    at += 1;
                }
                None => return Err(self.unsupported(at)),
            }
        }
        Ok(stmts)
    }

    /// The statements and the control of block `at`'s exit, appended to
    /// `stmts`: `Some(at)` where the sequence goes on there, `None` where
    /// control left it. `up_to`: where the sequence ends and goes on;
    /// `root`: it is the whole block's.
    fn step(
        &mut self,
        at: usize,
        exit: LiftedExit,
        up_to: (usize, usize),
        root: bool,
        stmts: &mut Vec<Stmt>,
        counted: &mut Counted,
    ) -> Result<Option<usize>, Unsupported> {
        let (to, next) = up_to;
        match exit {
            LiftedExit::Fall if at + 1 < to => Ok(Some(at + 1)),
            LiftedExit::Fall if self.same(to, next) => Ok(None),
            LiftedExit::Goto(target) => self.jump_step(at, target, up_to, root, stmts, counted),
            // The last statement is a RETURN when its `BEU` is followed by
            // the epilogue the compiler copies behind it.
            LiftedExit::End if to == self.blocks.len() && next == to && !self.epilogue(at + 1) => {
                Ok(None)
            }
            LiftedExit::End => {
                stmts.push(Stmt::Return);
                Ok(None)
            }
            LiftedExit::Branch { on: true, .. } => {
                let (stmt, after) = self.case(at, to, next)?;
                stmts.push(stmt);
                Ok(Some(after))
            }
            LiftedExit::Branch { cond, target, .. } => {
                self.branch_step(at, cond, target, up_to, stmts, counted)
            }
            LiftedExit::Fall => Err(self.unsupported(at)),
        }
    }

    /// The statement the `JU target` at block `at` is: a folded IF, or where
    /// control leaves the sequence, an EXIT, a CONTINUE or a GOTO; `None`
    /// where it goes on where the sequence does.
    fn jump_step(
        &mut self,
        at: usize,
        target: usize,
        up_to: (usize, usize),
        root: bool,
        stmts: &mut Vec<Stmt>,
        counted: &mut Counted,
    ) -> Result<Option<usize>, Unsupported> {
        let (to, next) = up_to;
        // A `JU` over code no jump reaches is an IF whose condition the
        // compiler folded to FALSE (oracle lift454 FC10510); at the end of
        // a loop's body it goes to the header, past the dead latch: `T #ix;
        // JU A7d0; L #ia; T #iy; JU A7d0` for `IF b XOR b THEN iy := ia;
        // END_IF; END_WHILE` (oracle lift653 FC1585, FC1595).
        if at + 1 < to
            && (target > at + 1 || self.same(target, next))
            && self.roles[at].heads_fold()
            && self.folded_inside(at, to)
        {
            let (stmt, after) = self.branch(at, Expr::Bool(false), target, to, next)?;
            let count = counted
                .at(stmts)
                .filter(|_| target < to || root)
                // A `JU` threaded on past B's end names a later label.
                .filter(|_| after == target);
            let gap = counted.take_gap();
            let stmt = self.folded_if(at, target, after, (count, gap), stmt, stmts);
            stmts.push(stmt);
            return Ok(Some(after));
        }
        // A `JU` over one dead EXIT or CONTINUE to a block that leads where
        // it goes is a folded IF too, at the end of a loop threaded to its
        // latch: `IF FALSE THEN EXIT; END_IF` there is `JU head; JU end; JU
        // head` (oracle lift455 FC10523, lift460 FC10572). Where the block
        // after the dead jump ends this sequence, the IF's end is where the
        // sequence goes on: a THEN's EXIT, the dead `JU end` and an ELSE
        // that is EXIT as well (`ELSIF b THEN EXIT; ELSE EXIT`, lift513
        // FC12901) leave the loop, they fold nothing.
        if self.folds_jump(at, target, to) && (at + 2 < to || self.same(to, next)) {
            let skipped = match self.blocks[at + 1].exit {
                LiftedExit::Goto(skipped) => self.jump(skipped),
                _ => None,
            }
            .ok_or_else(|| self.unsupported(at + 1))?;
            stmts.push(Stmt::If {
                cond: Expr::Bool(false),
                then: vec![skipped],
                otherwise: None,
                // As an ELSE's only statement, its `JU` threaded to the
                // latch like the JCN before it: ELSIF (lift460 FC10574).
                chained: true,
            });
            return Ok(Some(at + 2));
        }
        // A jump followed by dead blocks is a statement of its own: the dead
        // `JU` after it is the end of its IF's THEN (lift7h FC 1872: `JU
        // inc; JU inc` is CONTINUE where the IF also ends at the increment).
        let dead_after =
            at + 1 < to && (self.jump(target).is_some() || self.label_at(target).is_some());
        if !dead_after && self.same(target, next) {
            return Ok(None);
        }
        let stmt = self
            .jump(target)
            .or_else(|| self.goto(target))
            .ok_or_else(|| self.unsupported(at))?;
        stmts.push(stmt);
        Ok(None)
    }

    /// The IF a `JCN` at block `at` opens, its labels counted.
    fn branch_step(
        &mut self,
        at: usize,
        cond: Expr,
        target: usize,
        up_to: (usize, usize),
        stmts: &mut Vec<Stmt>,
        counted: &mut Counted,
    ) -> Result<Option<usize>, Unsupported> {
        let (to, next) = up_to;
        if let Some(own) = self.numbers.get(target).copied().flatten() {
            counted.continue_exit(stmts, own.into());
        }
        let state = counted.state(stmts);
        self.before = state.map(|(own, _)| own);
        let (mut stmt, after) = self.branch(at, cond, target, to, next)?;
        let seen = self.numbers.get(after).copied().flatten();
        let moved = state.zip(seen).and_then(|((own, cont), seen)| {
            numbered::fold_after(&mut stmt, own, seen.into(), cont)
        });
        stmts.push(stmt);
        stmts.extend(moved);
        // Where a statement follows, the label at the IF's end is the IF's, a
        // loop's head aside (`numbered`).
        if let Some(seen) = seen.filter(|_| after < to && self.blocks[after].latch.is_none()) {
            counted.anchor(stmts, seen.into());
        }
        Ok(Some(after))
    }

    /// Headers at a label of the source whose latch `JU`s back with a dead
    /// `JU` after it: `head: IF c THEN ...; GOTO head; ELSE ...; END_IF`,
    /// the dead `JU` the end of the THEN; a WHILE has none (oracle lift400
    /// FB9940 against FB9941, FB9942).
    fn goto_loops(&self) -> BTreeSet<usize> {
        let blocks = self.blocks;
        (0..blocks.len())
            .filter(|&header| {
                self.named[header].is_some()
                    && blocks[header].latch.is_some_and(|latch| {
                        blocks[latch].exit == LiftedExit::Goto(header)
                            && (self
                                .roles
                                .get(latch + 1)
                                .is_some_and(|after| after.orphan().is_some())
                                || self.guarded_goto(latch)
                                || self.shared_goto(header, latch)
                                || self.then_goto(header, latch))
                    })
            })
            .collect()
    }

    /// Whether block `latch` is the bare `JU` of an IF without ELSE whose
    /// THEN is that jump alone: the `JCN` before it goes right past it,
    /// `JCN A7d1; JU head; A7d1:` for `IF c THEN GOTO head; END_IF`, with
    /// no dead `JU` behind (megaupl2 FC164, FC210; mega11 gen/FC164). A
    /// WHILE's latch is reached by falling through, not by a `JCN` over it.
    fn guarded_goto(&self, latch: usize) -> bool {
        let blocks = self.blocks;
        blocks[latch].stmts.is_empty()
            && latch > 0
            && matches!(
                blocks[latch - 1].exit,
                LiftedExit::Branch { target, on: false, .. } if target == latch + 1
            )
    }

    /// Whether block `latch` is the GOTO a THEN's CASE shares its end
    /// with: a bare `JU head` that blocks inside the loop jump to (the
    /// arms), where the header's own `JCN` goes right past it, `head:
    /// ..; IF c THEN CASE .. END_CASE; GOTO head; END_IF` (oracle lift808
    /// FC25432). A WHILE TRUE's jumps are threaded to its head instead.
    fn shared_goto(&self, header: usize, latch: usize) -> bool {
        let blocks = self.blocks;
        blocks[latch].stmts.is_empty()
            && !blocks[header].stmts.is_empty()
            && matches!(
                blocks[header].exit,
                LiftedExit::Branch { target, on: false, .. } if target == latch + 1
            )
            && (header + 1..latch).any(|at| {
                matches!(blocks[at].exit,
                    LiftedExit::Goto(target) | LiftedExit::Branch { target, .. } if target == latch || target == header)
            })
    }

    /// Whether block `latch` ends a THEN with statements that jumps back to the
    /// header's label of the source, the header's own `JCN` landing right behind it (a
    /// FOR's or WHILE's header holds no statements before its test):
    /// `head: ..; IF c THEN ..; GOTO head; END_IF; ..`, no dead `JU` after it (dead statements the source
    /// kept after the GOTO may, the compiler keeps them: FC33056 ..). A
    /// WHILE TRUE with an EXIT in an ELSE compiles alike, but its head has no
    /// label of the source (`goto_loops` asks for one; oracle lgoto1204 FC33016
    /// FC33017 .. FC33023, the source GOTOs `retry`).
    fn then_goto(&self, header: usize, latch: usize) -> bool {
        let blocks = self.blocks;
        let dead = blocks.get(latch + 1).is_some_and(|after| after.unreached);
        (!blocks[latch].stmts.is_empty() || dead)
            && !blocks[header].stmts.is_empty()
            && matches!(
                blocks[header].exit,
                LiftedExit::Branch { target, on: false, .. }
                    if target > latch
                        && (latch + 1..target).all(|dead| blocks[dead].unreached)
            )
    }

    /// Whether the code no jump reaches after the fold's head `at` starts
    /// inside the sequence ending at `to`: a CASE arm's GOTO and its dead
    /// `JU end` are followed by the CASE's end, which only those dead jumps
    /// lead to, but that code is no part of the arm (megaupl2 FC208, mega11
    /// gen/FC208: `JC A002; JU A83d; JU A002; JU A83b; ..; A83b: CLR`).
    fn folded_inside(&self, at: usize, to: usize) -> bool {
        (at + 1..self.blocks.len())
            .find(|&block| self.blocks[block].unreached)
            .is_some_and(|first| first < to)
    }

    /// The label of the source that block `target` starts at.
    fn label_at(&self, target: usize) -> Option<&String> {
        self.named.get(target)?.as_ref()
    }

    /// GOTO to the label of the source that block `target` starts at.
    fn goto(&mut self, target: usize) -> Option<Stmt> {
        let label = self.label_at(target)?.clone();
        self.gotos.insert(label.clone());
        Some(Stmt::Goto(label))
    }

    /// The innermost loop's CONTINUE label as the labels are counted: the
    /// number of the label its CONTINUE goes to, a WHILE's head included.
    fn continue_label(&self) -> numbered::Continue {
        self.loops
            .last()
            .and_then(|innermost| self.numbers[innermost.next?])
            .map_or(numbered::Continue::Unknown, |label| {
                numbered::Continue::At(u32::from(label))
            })
    }

    /// EXIT or CONTINUE of the innermost loop.
    fn jump(&self, target: usize) -> Option<Stmt> {
        let innermost = self.loops.last()?;
        if self.same(target, innermost.exit) {
            Some(Stmt::Exit)
        } else if innermost.next.is_some_and(|next| self.same(target, next)) {
            Some(Stmt::Continue)
        } else {
            None
        }
    }

    /// The `SAVE; BE` behind the last `BEU` (`Walk::epilogue_copy`): the
    /// block's last block, marked unreached, with nothing in it.
    fn epilogue(&self, at: usize) -> bool {
        let Some(block) = self.blocks.get(at) else {
            return false;
        };
        at + 1 == self.blocks.len()
            && block.unreached
            && block.stmts.is_empty()
            && matches!(block.exit, LiftedExit::End)
    }

    fn unsupported(&self, at: usize) -> Unsupported {
        Unsupported::at(self.blocks[at].offset, Reason::Structure)
    }
}
