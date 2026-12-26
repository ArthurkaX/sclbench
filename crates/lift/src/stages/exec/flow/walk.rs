//! The walk over the blocks in code order, each loop to its fixed point.

use crate::ast::Stmt;

use super::{
    Kept, Lifted, LiftedExit, Machine, ScratchWords, Start, Uses, Value,
    any::ANY,
    kept_addend,
    logic::{Cond, CondId},
    scratch::{POINTER, span},
    state::{BrOrigin, Guard, Key, State, Written},
};

use crate::{
    cfg::{Block, Blocks, Exit},
    error::{Reason, Unsupported},
    frame::{ActualWrite, AnyHeader, AnySlot, Frame, Home, StructView},
    machine::{AnyFrom, Arith, Built, CallSite, Callee, Cell, Located, Num, Pass, Place, Step},
};
use sclbench_mc7::{Section, Width};
use std::collections::{BTreeMap, BTreeSet};

/// The lifted blocks, and whether every index step of `folded` scales a
/// dimension of a multi-dimensional array (`checks::DebugInfo::Indexed`).
pub(crate) struct Executed {
    pub(crate) lifted: Vec<Lifted>,
    pub(crate) folded: bool,
    pub(crate) views: Vec<StructView>,
}

/// The scratch words a `L LWn; T #var` reads back.
fn returned_words(steps: &[Located]) -> BTreeSet<u16> {
    steps
        .windows(2)
        .filter_map(|pair| match (&pair[0].step, &pair[1].step) {
            (
                Step::Load(Cell::Scratch {
                    offset,
                    width: Width::Word,
                }),
                Step::Transfer(Cell::Var(_)),
            ) => Some(*offset),
            _ => None,
        })
        .collect()
}

pub(crate) fn run(
    blocks: &Blocks<'_>,
    frame: &Frame<'_>,
    options: crate::ast::Options,
    folded: &[i32],
) -> Result<Executed, Unsupported> {
    let machine = Machine {
        frame,
        nodes: Vec::new(),
        conds: vec![Cond::Const(false), Cond::Const(true)],
        starts: vec![Start::before(0); 2],
        next_version: 1,
        spills: 0,
        calls: Vec::new(),
        accesses: Vec::new(),
        access_pointers: BTreeMap::new(),
        statement: None,
        pieces: BTreeMap::new(),
        views: Vec::new(),
        debug_info: options.debug_info,
        ok_flag: options.ok_flag,
        unoptimized: options.unoptimized,
        staged_reload: false,
        returned_words: returned_words(blocks.steps),
        renamed: None,
        loop_setup: false,
        loop_header: false,
        compares_next: false,
        kept_next: None,
        kept: BTreeSet::new(),
        operator_swap: false,
        written_first: BTreeSet::new(),
        char_to_string: false,
        reloaded_after: BTreeSet::new(),
        arguments: BTreeSet::new(),
        swapped: BTreeSet::new(),
        reused_in_chain: BTreeSet::new(),
        stored: BTreeSet::new(),
        checked: BTreeSet::new(),
        restored: BTreeSet::new(),
    };
    let count = blocks.blocks.len();
    let mut walk = Walk {
        blocks,
        machine,
        exits: vec![None; count],
        lifted: (0..count).map(|_| None).collect(),
        guards: BTreeSet::new(),
    };
    walk.span(0, count)?;
    // Every block was executed: a block no path reaches is refused by
    // `entry` before it runs.
    Ok(Executed {
        folded: folded
            .iter()
            .all(|&step| walk.machine.scales_dimension(step)),
        lifted: walk.lifted.into_iter().flatten().collect(),
        views: walk.machine.views,
    })
}

/// The blocks in code order, each loop to its fixed point.
struct Walk<'b, 'f> {
    blocks: &'b Blocks<'b>,
    machine: Machine<'f>,
    /// The state each block leaves with, from its last execution.
    exits: Vec<Option<State>>,
    lifted: Vec<Option<Lifted>>,
    /// The blocks whose jump is a call's EN (`Walk::guard`).
    guards: BTreeSet<usize>,
}

/// Passes over a loop before its header state must have settled: each
/// pass only forgets what the back edges disagree on.
const LOOP_PASSES: usize = 4;

impl Walk<'_, '_> {
    fn span(&mut self, from: usize, to: usize) -> Result<(), Unsupported> {
        let mut at = from;
        while at < to {
            match self.blocks.blocks[at].latch {
                Some(latch) => {
                    self.cycle(at, latch)?;
                    at = latch + 1;
                }
                // The call `EN := FALSE` jumps over runs from the jump's
                // state (`guard_false`).
                None if at > 0 && self.guards.contains(&(at - 1)) && self.preds_none(at) => {
                    let before = self.exits[at - 1]
                        .clone()
                        .ok_or(Unsupported::at(self.blocks.offset(at), Reason::Unreachable))?;
                    let state = self.inside_guard(at - 1, at, &before);
                    self.block(at, state)?;
                    at += 1;
                }
                None if at > 0 && self.all_preds_dead(at) => {
                    self.dead(at)?;
                    at += 1;
                }
                None => {
                    let state = self
                        .entry(at, |_| true)
                        .ok_or(Unsupported::at(self.blocks.offset(at), Reason::Unreachable))?;
                    self.block(at, state)?;
                    at += 1;
                }
            }
        }
        Ok(())
    }

    /// The loop `header..=latch`. The header starts from what the entry
    /// edges agree on, with everything the loop writes forgotten, and the
    /// body runs again until the back edges agree with that state.
    fn cycle(&mut self, header: usize, latch: usize) -> Result<(), Unsupported> {
        // A loop no jump enters is the THEN of an IF the compiler folded
        // to FALSE, `ELSIF a XOR a THEN REPEAT ..` (oracle lift464 FC10649).
        let folded = self.entry(header, |pred| pred < header).is_none();
        let entry = match folded {
            false => self.entry(header, |pred| pred < header),
            true => self.folded_entry(header),
        }
        .ok_or(Unsupported::at(
            self.blocks.offset(header),
            Reason::Unreachable,
        ))?;
        self.settle(header, latch, entry)?;
        if folded {
            self.mark_unreached(header);
        }
        Ok(())
    }

    /// Runs the loop `header..=latch` from `entry` until the back edges
    /// agree with the header's state.
    fn settle(&mut self, header: usize, latch: usize, entry: State) -> Result<(), Unsupported> {
        let mut written = self.written(header, latch);
        let mut assumed = self.machine.widen(entry, &written);
        for _ in 0..LOOP_PASSES {
            self.block(header, assumed.clone())?;
            self.span(header + 1, latch + 1)?;
            // Without a live back edge (every pass leaves by EXIT or
            // RETURN) the header's state stands as assumed.
            let Some(mut back) = self.entry(header, |pred| pred >= header) else {
                return Ok(());
            };
            // A variable the loop writes has the header's version on
            // every edge into the header.
            for key in written.keys() {
                back.vars.versions.set(key, assumed.vars.version(key));
            }
            let next = self.machine.merge(assumed.clone(), &back);
            if next == assumed {
                return Ok(());
            }
            // A variable the body stores that the steps do not name (a
            // call's ANY built at run time resolves to its place only
            // while the body runs: the STRUCT element `sa[k] := sb[k]`
            // copied by SFC 20 stores the ARRAY member that spans it,
            // oracle lq28b FC52203, FB52205) is written all the same:
            // its version is the header's on every edge from the next
            // pass on, else each pass makes a fresh one and the state
            // never settles.
            for key in assumed.vars.versions.differing(&back.vars.versions) {
                if let Key::Var(var) = key {
                    written.vars.insert(var);
                }
            }
            assumed = next;
        }
        Err(Unsupported::at(
            self.blocks.offset(header),
            Reason::LoopState,
        ))
    }

    /// What the predecessors that pass `filter` agree on; `None` when no
    /// such predecessor is live.
    fn entry(&mut self, at: usize, filter: impl Fn(usize) -> bool) -> Option<State> {
        if at == 0 {
            return Some(State::default());
        }
        let block = &self.blocks.blocks[at];
        let mut preds = block
            .preds
            .iter()
            .filter(|&&pred| filter(pred))
            .filter_map(|&pred| self.exits[pred].as_ref().map(|exit| (pred, exit)))
            .map(|(pred, exit)| self.inside_guard(pred, at, exit));
        let first = preds.next()?;
        let others = preds.collect::<Vec<_>>();
        Some(
            others
                .iter()
                .fold(first, |state, other| self.machine.merge(state, other)),
        )
    }

    /// The state `exit` of block `pred` hands to `at`: the code a call's
    /// EN guards, when `at` is the block after the jump that guards it.
    fn inside_guard(&self, pred: usize, at: usize, exit: &State) -> State {
        let mut state = exit.clone();
        if self.guards.contains(&pred)
            && at == pred + 1
            && let Some(guard) = state.en.as_mut()
        {
            guard.inside = true;
        }
        state
    }

    /// Whether no live jump reaches `at`: it has no predecessor, or every
    /// predecessor is a dead `JU`. The compiler threads a folded branch's
    /// jumps, leaving `JU end; JU else` in a row, and the ELSE arm's only
    /// predecessor is then the dead `JU` the compiler wrote in front of it:
    /// `IF b XOR b THEN .. ELSE .. END_IF` is `JU A7d0; JU A7e0; <else>; A7d0:
    /// ..` (the pairwise fuzzer, seed 1231's FC20306, seed 455's FC20541 and
    /// FC20457). Such a block is the folded branch's next arm, started from
    /// the jump the compiler wrote it after, as one with no predecessor is.
    ///
    /// A block no jump reaches. The compiler leaves a `JU` behind when it
    /// threads the jumps to it straight to its target (oracle lift6
    /// FC 1857, 1860, 1863: the `JU` closing a THEN branch or a loop body
    /// after an EXIT); anything else unreachable is refused.
    fn dead(&mut self, at: usize) -> Result<(), Unsupported> {
        let block = &self.blocks.blocks[at];
        let offset = self.blocks.offset(at);
        match (block.exit, block.steps.len()) {
            (Exit::Goto(target), 1) => {
                self.exits[at] = None;
                self.lifted[at] = Some(Lifted {
                    stmts: Vec::new(),
                    exit: LiftedExit::Goto(target),
                    offset,
                    latch: block.latch,
                    dead: true,
                    unreached: false,
                    scratch: ScratchWords::default(),
                    kept_addend: false,
                    cleared: false,
                    guard: false,
                });
                Ok(())
            }
            _ if self.epilogue_copy(at) => {
                self.exits[at] = None;
                self.lifted[at] = Some(Lifted {
                    stmts: Vec::new(),
                    exit: LiftedExit::End,
                    offset,
                    latch: block.latch,
                    dead: false,
                    unreached: true,
                    scratch: ScratchWords::default(),
                    kept_addend: false,
                    cleared: false,
                    guard: false,
                });
                Ok(())
            }
            _ => self.folded_then(at),
        }
    }

    /// The `SAVE; BE` the compiler writes after the last statement of a
    /// block, behind the `BEU` of a `RETURN` that is that statement: the
    /// block's last block, no jump reaches it, the block before ends in
    /// `BEU` (megaupl2 FC210, mega11 gen/FC210: `SAVE; BEU; SAVE; BE`).
    fn epilogue_copy(&self, at: usize) -> bool {
        let blocks = &self.blocks;
        let block = &blocks.blocks[at];
        let Some(before) = at.checked_sub(1).map(|before| &blocks.blocks[before]) else {
            return false;
        };
        let body = |block: &Block| {
            blocks.steps[block.steps.clone()]
                .iter()
                .map(|located| &located.step)
                .filter(|step| !matches!(step, Step::End))
                .collect::<Vec<_>>()
        };
        let tail = body(block);
        let ends = body(before);
        // With the OK flag kept the epilogue is `A L 0.1; SAVE`: the same
        // steps end the block before (oracle lift808 FB25442).
        let copy = match tail[..] {
            [Step::Save] => true,
            [_, Step::Save] => ends.ends_with(&tail),
            _ => false,
        };
        at + 1 == blocks.blocks.len()
            && block.preds.is_empty()
            && matches!(before.exit, Exit::End)
            && copy
    }

    /// Code no jump reaches right after a `JU` over it: an IF whose
    /// condition the compiler folded to FALSE, `IF a XOR a THEN x := 1;
    /// ELSIF b ..` is `JU A7d0; L 1; T #x; JU A7d2; A7d0: ..` as `IF FALSE`
    /// is (oracle lift454 FC10510-FC10517, lift453 FB10489).
    fn folded_then(&mut self, at: usize) -> Result<(), Unsupported> {
        let state = self
            .folded_entry(at)
            .ok_or(Unsupported::at(self.blocks.offset(at), Reason::Unreachable))?;
        self.block(at, state)?;
        if std::env::var("SCLBENCH_GOTO").is_ok() {
            let b = &self.lifted[at];
            eprintln!(
                "folded_then at={at} off={:#x} unreached={:?}",
                self.blocks.offset(at),
                b.as_ref().map(|l| l.unreached)
            );
        }
        self.mark_unreached(at);
        Ok(())
    }

    /// The state code no jump reaches after a `JU` over it starts from:
    /// the state where the `JU` goes, from the jumps there so far. A
    /// folded ELSIF's `JU` is dead itself, the JCN before it threaded past
    /// it (lift454 FC10515). In a loop the `JU` may go back to its
    /// header, `ELSIF b XOR b THEN kidx := n; END_IF; END_WHILE` is `JU
    /// A7e1; JU A7de; L #n; T #kidx; A7e1: JU A7de`: the jumps there from
    /// inside the loop so far tell the state (the pairwise fuzzer, seed
    /// 38's FC20011).
    fn folded_entry(&mut self, at: usize) -> Option<State> {
        let before = at.checked_sub(1)?;
        // After dead `JU`s behind a live one the compiler goes on from
        // the live one's state, the code it wrote last: the ELSE of an IF
        // folded to TRUE after a WHILE in the THEN, `T #statre23; JU A7d1;
        // JU A7d3; L #outre7; TAK; -R` for `outre7 - statre23` (oracle
        // lift686 FB15021; the pairwise fuzzer, seed 110's FB20315). Each
        // dead `JU` passes it on: a FOR in a THEN before a folded ELSIF
        // leaves its own threaded `JU end` and the ELSIF's, `T #kidx; JU
        // A7e7; JU A7df; JU A7eb; ITD` indexes `arrv[kidx]` with no `L
        // #kidx` (the pairwise fuzzer, seed 990's FC21576).
        if self.dead_jump(before)
            && let Some(prior) = (0..before).rev().find(|&at| !self.dead_jump(at))
            && matches!(self.blocks.blocks[prior].exit, Exit::Goto(_))
            && let Some(state) = self.exits[prior].clone()
        {
            return Some(state);
        }
        // A dead ELSIF that starts with its `JCN` alone reads the RLO the
        // compiler knew when it wrote it, the one the code before the `JU`
        // left, which the other jumps to the `JU`'s target need not agree
        // on: `IF cc THEN sb := cb; IF NOT (ca XOR ca) THEN yo := 1; ELSIF
        // cb THEN ..; END_IF; END_IF; yo := 9` in an FB is `A #cc; JCN
        // A7d0; ..; A #cb; = #sb; L 1; T #yo; JU A7d0; JCN A7d0; ..; A7d0:
        // L 9` (oracle lift746 FB16865).
        let block = &self.blocks.blocks[at];
        if block.steps.len() == 1
            && matches!(block.exit, Exit::Branch { .. })
            && matches!(self.blocks.blocks[before].exit, Exit::Goto(_))
            && let Some(state) = self.exits[before].clone()
        {
            return Some(state);
        }
        match self.blocks.blocks[before].exit {
            Exit::Goto(target) if target > at => self.entry(target, |pred| pred < at),
            Exit::Goto(target) => self.entry(target, |pred| pred >= target && pred < at),
            _ => None,
        }
    }

    /// Whether no live jump reaches `at`: it has no predecessor at all, or
    /// every predecessor is a dead `JU`.
    fn all_preds_dead(&self, at: usize) -> bool {
        self.blocks.blocks[at]
            .preds
            .iter()
            .all(|&pred| self.dead_jump(pred))
    }

    /// Whether `at` was lifted as a `JU` no jump reaches.
    fn dead_jump(&self, at: usize) -> bool {
        self.lifted[at].as_ref().is_some_and(|lifted| lifted.dead)
    }

    fn mark_unreached(&mut self, at: usize) {
        if let Some(lifted) = self.lifted[at].as_mut() {
            lifted.unreached = true;
        }
    }

    /// The variables and scratch cells the steps of `from..=to` write.
    fn written(&self, from: usize, to: usize) -> Written {
        let mut written = Written::default();
        let steps = self.blocks.blocks[from].steps.start..self.blocks.blocks[to].steps.end;
        for located in &self.blocks.steps[steps] {
            self.written_step(&mut written, &located.step);
        }
        // A store into a global DB makes the reads through a register
        // stale ([`Machine::store`]).
        if written
            .vars
            .iter()
            .any(|&var| self.machine.frame.is_shared(var))
        {
            written.global = true;
        }
        written
    }

    /// What one step writes: a cell or bit it stores, the scratch words it
    /// uses, the aggregate a reference names, or what a call writes.
    fn written_step(&self, written: &mut Written, step: &Step) {
        match *step {
            Step::Transfer(cell) => written.place(Place::Cell(cell), self.machine.frame),
            Step::Assign(bit) => written.place(Place::Bit(bit), self.machine.frame),
            Step::BindFormal { scratch, .. } => written.scratch.push(span(scratch, 2)),
            Step::StoreAr1(offset) => written.scratch.push(span(offset, 4)),
            Step::TextMove(ref moved) => {
                written
                    .vars
                    .extend(self.machine.frame.text_end_vars(moved.to));
                let scratch = &moved.scratch;
                written
                    .scratch
                    .push(span(scratch.start, scratch.end - scratch.start));
            }
            // The call writes the STRUCT through the pointer.
            Step::StagePointer {
                scratch,
                actual,
                pointer,
                ..
            } => {
                written.scratch.push(span(scratch, POINTER));
                if let Some(actual) = actual {
                    for var in actual.vars() {
                        written.by(ActualWrite::Aggregate(var), self.machine.frame);
                    }
                }
                if let Some(place) = pointer {
                    written.place(place, self.machine.frame);
                }
            }
            Step::PassReference { pointer, actual } => {
                written.vars.insert(pointer);
                written.by(ActualWrite::Aggregate(actual), self.machine.frame);
            }
            // The call may write the element the reference names, by
            // a subscript the loop changes: an ANY whatever it names,
            // a pointer any element of a STRUCT of its bytes.
            Step::BuildReference { var, ref built, .. } => {
                written.vars.insert(var);
                match built {
                    Built::Any => written.by(ActualWrite::Aggregate(var), self.machine.frame),
                    Built::Struct { bytes, .. } => self.elements_written(written, *bytes),
                }
            }
            // A call may write what an ANY names.
            Step::AnyMove { from, to } => {
                if let AnyFrom::Place(named) = from {
                    written.by(ActualWrite::Any(named), self.machine.frame);
                }
                match to {
                    AnySlot::Var(var) => {
                        written.vars.insert(var);
                    }
                    AnySlot::Scratch(byte) => written.scratch.push(span(byte, ANY)),
                }
            }
            Step::Call(ref site) => self.written_call(written, site),
            _ => {}
        }
    }

    /// What a call writes: the cells its writable arguments name, the
    /// elements of a STRUCT its reference arguments may write, and the
    /// variables it clobbers.
    fn written_call(&self, written: &mut Written, site: &CallSite) {
        for (_, param) in site.writes() {
            match param.pass.clone() {
                Pass::Value { place, .. } => written.place(place, self.machine.frame),
                Pass::Reference {
                    shape: Some(shape), ..
                } => {
                    if let Some(bytes) = crate::shape::struct_bytes(&shape) {
                        self.elements_written(written, bytes);
                    }
                }
                _ => {}
            }
        }
        written
            .vars
            .extend(self.machine.frame.clobbered(site.callee));
        // The callee's BR is what ENO reads after the call.
        written.vars.extend(self.machine.frame.eno());
        written.global = true;
    }

    /// The elements of ARRAYs OF STRUCT in the block's own memory a call
    /// may write through a pointer to a STRUCT of `bytes` staged at run
    /// time, which the steps do not name: `cell := own[i MOD 4]` in a
    /// loop (lift234h FB 3934). A DB's are global memory, which every
    /// call changes.
    fn elements_written(&self, written: &mut Written, bytes: u16) {
        let frame = self.machine.frame;
        for home in [Home::Local, Home::Instance] {
            for (array, _) in frame.any_structs(AnyHeader::bytes(bytes), home) {
                written.by(ActualWrite::Aggregate(array.var), frame);
            }
        }
    }

    fn block(&mut self, number: usize, mut state: State) -> Result<(), Unsupported> {
        let blocks = self.blocks;
        let block = &blocks.blocks[number];
        let machine = &mut self.machine;
        machine.statement = None;
        let mut stmts = Vec::new();
        let steps = &blocks.steps[block.steps.clone()];
        // A block falling into a loop header hands the call the FOR's own
        // expressions read to that header (`Staging::consume`); every block
        // of that loop reads the step's one spill again.
        let setup = matches!(block.exit, Exit::Fall)
            && blocks
                .blocks
                .get(number + 1)
                .is_some_and(|next| next.latch.is_some());
        machine.loop_setup = setup;
        // A block with a latch is a loop header, and its test is the only
        // one a FOR's bound is read off (structure/loops.rs `cycle`).
        machine.loop_header = block.latch.is_some();
        let last = blocks.steps[block.steps.end - 1].offset;
        self.run_steps(steps, &mut state, &mut stmts)?;
        // Only a `TAK` of the block itself brings a reload back.
        state.vars.reloaded_in_block.clear();
        let exit = self.exit(number, &mut state, last)?;
        if !state.nest.is_empty() {
            return Err(Unsupported::at(last, Reason::LogicChain));
        }
        self.finish(&mut state, &mut stmts, setup, last)?;
        self.exits[number] = Some(state);
        self.lifted[number] = Some(Lifted {
            stmts,
            exit,
            offset: blocks.offset(number),
            latch: block.latch,
            dead: false,
            unreached: false,
            scratch: ScratchWords::of(&blocks.steps[block.steps.clone()]),
            kept_addend: kept_addend(&blocks.steps[block.steps.clone()]),
            guard: self.guards.contains(&number),
            cleared: matches!(
                blocks.steps[block.steps.clone()],
                [Located {
                    step: Step::Clr,
                    ..
                }]
            ),
        });
        Ok(())
    }

    /// The block's steps in order, each with what its neighbours tell the
    /// machine about it: whether it reads back a cell a function staged,
    /// whether a comparison follows it, whether its `TAK` swaps operands.
    fn run_steps(
        &mut self,
        steps: &[Located],
        state: &mut State,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Unsupported> {
        let machine = &mut self.machine;
        let staged = staged_reloads(steps);
        for (at, located) in steps.iter().enumerate() {
            machine.staged_reload = staged.contains(&at);
            let next_after_rlo = steps[at + 1..]
                .iter()
                .map(|s| &s.step)
                .find(|s| !rlo_only(s));
            machine.compares_next = matches!(next_after_rlo, Some(Step::Compare { .. }));
            machine.kept_next = match located.step {
                Step::Compare { .. } => kept_next(&steps[at + 1..]),
                _ => None,
            };
            machine.operator_swap = is_operator_swap(&steps[at + 1..]);
            machine
                .step(state, &located.step, stmts)
                .map_err(|reason| Unsupported::at(located.offset, reason))?;
        }
        Ok(())
    }

    /// How the block leaves, with the conditions its `BRANCH` tests.
    fn exit(
        &mut self,
        number: usize,
        state: &mut State,
        last: usize,
    ) -> Result<LiftedExit, Unsupported> {
        let block = &self.blocks.blocks[number];
        Ok(match block.exit {
            Exit::Fall => LiftedExit::Fall,
            Exit::Goto(target) if self.guard_false(number, state, target) => LiftedExit::Fall,
            Exit::Goto(target) => LiftedExit::Goto(target),
            Exit::Branch { target, on } => self.branch(number, state, target, on, last)?,
            Exit::End => {
                // SCL cannot assign ENO: the epilogue copies the OK flag
                // to BR, `CLR; A L n.1; SAVE`, or saves an RLO TRUE as the
                // prologue `SET; SAVE; = L n.1` left it.
                // `OK := FALSE; RETURN` is `CLR; = L n.1; SAVE; BEU`: BR holds
                // what the source just wrote to the flag (oracle mega11 FC219).
                let written = self.machine.frame.flag().is_some_and(|flag| {
                    state.br.is_some_and(|br| {
                        state
                            .vars
                            .bit_holders
                            .get(&flag)
                            .is_some_and(|&held| self.machine.same_cond(held, br))
                    })
                });
                if !self.machine.is_eno(state.br) && !written {
                    return Err(Unsupported::at(last, Reason::Eno));
                }
                LiftedExit::End
            }
        })
    }

    /// A conditional jump: the condition its RLO holds, and the machine as
    /// a jump leaves it.
    fn branch(
        &mut self,
        number: usize,
        state: &mut State,
        target: usize,
        on: bool,
        last: usize,
    ) -> Result<LiftedExit, Unsupported> {
        let machine = &mut self.machine;
        let rlo = machine
            .full(state)
            .map_err(|reason| Unsupported::at(last, reason))?;
        // A jump on the SAVE of ENO's own read guards a call when a call
        // alone follows (megaupl2 FC282); with other code after it, it is
        // the source's `IF ENO` (oracle lblk1204f FC37312-FC37323).
        if state.br_origin == BrOrigin::Stray
            && state.br.is_some_and(|br| machine.same_cond(br, rlo))
        {
            let eno_read = machine.is_eno_read(rlo);
            let mut guarded = state.clone();
            match self.guard(number, &mut guarded, (target, on), rlo, last) {
                Err(refused) if eno_read && refused.reason == Reason::EnoSaved => {}
                done => {
                    *state = guarded;
                    return done;
                }
            }
        }
        let machine = &mut self.machine;
        let mut uses = Uses::new();
        let cond = machine
            .operand_cond(&state.vars, rlo, &mut uses)
            .map_err(|reason| Unsupported::at(last, reason))?;
        state
            .staging
            .consume_test(&uses)
            .map_err(|reason| Unsupported::at(last, reason))?;
        let spilled_bound = machine.compares_with_spill(state, rlo);
        // A conditional jump leaves RLO = 1, `/FC` = 0 and the OR
        // bit clear on both edges. An FB's VAR_OUTPUT holding a
        // constant across a branch is not kept held if TAK brings
        // it back (fz1119n231 FB20494; oracle lift701 FB15602,
        // FB15606, FB15619).
        Machine::reset(state, true);
        for (&var, &value) in &state.vars.holders {
            if self.machine.frame.section(var) == Section::Out
                && matches!(self.machine.nodes[value].value, Value::Const(_))
            {
                state.vars.out_across_branch.insert(var);
            }
        }
        Ok(LiftedExit::Branch {
            cond,
            target,
            on,
            spilled_bound,
        })
    }

    /// The jump of a call's EN: `A en; SAVE; CLR; A en; JCN m; <call>; m:`
    /// (megaupl2 FC99, FC282). The lifted code has no jump: the call
    /// carries `EN := en`, and the block after it follows. Only an FC's call
    /// alone in its block, with nothing else jumping to the join, is the
    /// shape the evidence shows; another is refused, as BR then holds a
    /// SAVE the source cannot write.
    fn guard(
        &mut self,
        number: usize,
        state: &mut State,
        (target, on): (usize, bool),
        rlo: CondId,
        last: usize,
    ) -> Result<LiftedExit, Unsupported> {
        let refused = Unsupported::at(last, Reason::EnoSaved);
        let blocks = self.blocks;
        let inside = blocks.blocks.get(number + 1).ok_or(refused.clone())?;
        let calls_last = matches!(
            blocks.steps[inside.steps.end - 1].step,
            Step::Call(ref site) if matches!(site.callee, Callee::Fc(_))
        ) || Self::ends_in_instance_call(&blocks.steps[inside.steps.clone()])
            || Self::ends_in_fc_call_and_load(&blocks.steps[inside.steps.clone()]);
        let calls = blocks.steps[inside.steps.clone()]
            .iter()
            .filter(|located| matches!(located.step, Step::Call(_) | Step::CallInstance { .. }))
            .count();
        let math_guard =
            calls == 0 && Self::ends_in_function_store(&blocks.steps[inside.steps.clone()]);
        let joined = (calls == 1 && calls_last || math_guard)
            && target == number + 2
            && blocks
                .blocks
                .get(target)
                .is_some_and(|join| join.preds == [number, number + 1]);
        if on || !joined || inside.exit != Exit::Fall {
            return Err(refused);
        }
        let mut uses = Uses::new();
        let cond = self
            .machine
            .operand_cond(&state.vars, rlo, &mut uses)
            .map_err(|reason| Unsupported::at(last, reason))?;
        state
            .staging
            .consume_test(&uses)
            .map_err(|reason| Unsupported::at(last, reason))?;
        Machine::reset(state, true);
        state.en = Some(Guard {
            cond,
            inside: false,
        });
        state.br_origin = BrOrigin::Guarded;
        self.guards.insert(number);
        Ok(LiftedExit::Fall)
    }

    /// Whether the guarded code is one FB call through an instance DB: the
    /// inputs stored into it, `LAR2; CDB; UC FB; CDB`, and the in/outs
    /// copied back, `L DBW 2; T #x`, which are all that follows the call
    /// (oracle lblk1204b FC32110, FC32150: the guard of `EN := go` is the
    /// FC's, its ENO test after the join `A BR; JCN`).
    fn ends_in_instance_call(steps: &[Located]) -> bool {
        let Some(call) = steps
            .iter()
            .position(|located| {
                matches!(&located.step, Step::Call(site) if matches!(site.callee, Callee::Instance(_)))
            })
        else {
            return false;
        };
        steps[call + 1..]
            .iter()
            .all(|located| matches!(located.step, Step::Load(_) | Step::Transfer { .. }))
    }

    /// Whether the guarded code is an FC's call followed by loads alone: a
    /// local the next statement reads is loaded before the join, `L #x; L
    /// #z; UC FC 37190; L #y; m:` for `FC37190(EN := go, inI := x, outI :=
    /// y, ioI := z)` under Scl_SetOKFlag (oracle lblk1204e FC37203-FC37206).
    fn ends_in_fc_call_and_load(steps: &[Located]) -> bool {
        let Some(call) = steps.iter().position(
            |located| matches!(&located.step, Step::Call(site) if matches!(site.callee, Callee::Fc(_))),
        ) else {
            return false;
        };
        steps[call + 1..]
            .iter()
            .all(|located| matches!(located.step, Step::Load(_)))
    }

    /// Whether the guarded code is a standard function of one operand whose
    /// result is stored for the code after the join, `L #r; SQRT; T LD 8`
    /// (oracle lcall1204).
    fn ends_in_function_store(steps: &[Located]) -> bool {
        matches!(
            steps,
            [
                ..,
                Located {
                    step: Step::Math(_)
                        | Step::Square
                        | Step::Abs(_)
                        | Step::Arith {
                            op: Arith::Mul,
                            ty: Num::Real
                        },
                    ..
                },
                Located {
                    step: Step::Transfer { .. },
                    ..
                }
            ]
        )
    }

    /// `EN := FALSE`: `CLR; SAVE; JU m; <call>; m:` (oracle en1128a
    /// FC30402, FB30406), the guard's shape with the jump taken always.
    /// The call no jump reaches carries the EN, as a guarded one does.
    fn guard_false(&mut self, number: usize, state: &mut State, target: usize) -> bool {
        let blocks = self.blocks;
        let Some(inside) = blocks.blocks.get(number + 1) else {
            return false;
        };
        let lone_fc_call = matches!(
            blocks.steps[inside.steps.clone()]
                .iter()
                .filter(|located| matches!(located.step, Step::Call(_) | Step::CallInstance { .. }))
                .map(|located| &located.step)
                .collect::<Vec<_>>()[..],
            [Step::Call(site)] if matches!(site.callee, Callee::Fc(_))
        ) && matches!(blocks.steps[inside.steps.end - 1].step, Step::Call(_));
        let joined = target == number + 2
            && inside.preds.is_empty()
            && inside.exit == Exit::Fall
            && blocks
                .blocks
                .get(target)
                .is_some_and(|join| join.preds == [number, number + 1]);
        if state.br_origin != BrOrigin::Stray
            || state.br != Some(super::logic::FALSE)
            || !lone_fc_call
            || !joined
        {
            return false;
        }
        Machine::reset(state, true);
        state.en = Some(Guard {
            cond: crate::ast::Expr::Bool(false),
            inside: false,
        });
        state.br_origin = BrOrigin::Guarded;
        self.guards.insert(number);
        true
    }

    /// Whether no jump at all reaches `at`.
    fn preds_none(&self, at: usize) -> bool {
        self.blocks.blocks[at].preds.is_empty()
    }

    /// What the block's end still has to settle: a whole copy, an optional
    /// copy back, the staged calls and the references still unpassed.
    fn finish(
        &mut self,
        state: &mut State,
        stmts: &mut [Stmt],
        setup: bool,
        last: usize,
    ) -> Result<(), Unsupported> {
        self.machine
            .end_copy(state)
            .map_err(|reason| Unsupported::at(last, reason))?;
        self.machine
            .close_optional(state, &[], stmts)
            .map_err(|reason| Unsupported::at(last, reason))?;
        // The call a guard's EN leaves its result for the code after the
        // join.
        let inside = state.en.as_ref().is_some_and(|guard| guard.inside);
        state
            .staging
            .settled(setup || inside)
            .map_err(|reason| Unsupported::at(last, reason))?;
        // Settled staging has bound every copy back; an in/out still to be
        // copied would be one of a call it no longer knows.
        if !state.instance_outs.is_empty() {
            return Err(Unsupported::at(last, Reason::CallOutput));
        }
        self.machine
            .unpassed(state)
            .map_err(|reason| Unsupported::at(last, reason))?;
        state.instance_args.clear();
        Ok(())
    }
}

/// The steps of a block that read back a cell unoptimized code staged a
/// function's value in: the cell's store comes right before, past the
/// other operand's staging and copies of the OK flag, `L #ixd; T LD 12;
/// L #iyd; T LD 16; L LD 12; L LD 16; +D` for `DINT_TO_TIME(ixd) +
/// DINT_TO_TIME(iyd)` (oracle lift677 FC14641). A CASE's selector is read
/// after the constant it is compared with, `T LW 6; L 1; L LW 6` (lift556
/// FC13250), and a value kept over a call after the call.
fn staged_reloads(steps: &[Located]) -> BTreeSet<usize> {
    let mut staged = BTreeSet::new();
    for (at, located) in steps.iter().enumerate() {
        let Step::Load(Cell::Scratch { offset, width }) = located.step else {
            continue;
        };
        let mut back = at;
        while back > 0 {
            back -= 1;
            match &steps[back].step {
                Step::Transfer(Cell::Scratch {
                    offset: stored,
                    width: wide,
                }) => {
                    if (*stored, *wide) == (offset, width) {
                        staged.insert(at);
                        break;
                    }
                    let other = back
                        .checked_sub(1)
                        .is_some_and(|before| matches!(steps[before].step, Step::Load(_)));
                    if !other {
                        break;
                    }
                    back -= 1;
                }
                Step::Load(Cell::Scratch { .. })
                | Step::Set
                | Step::Clr
                | Step::Save
                | Step::Logic { .. }
                | Step::Recast { .. }
                | Step::Codeless(_) => {}
                _ => break,
            }
        }
    }
    staged
}

/// Steps that read or write only the RLO / BR status bits without touching
/// ACCU1 or ACCU2 (`fz1120s1351 FC20510`: `= L 34.2` between `TAK` and `==R`).
fn rlo_only(step: &Step) -> bool {
    matches!(
        step,
        Step::Set
            | Step::Clr
            | Step::Save
            | Step::Assign(_)
            | Step::TimerBit { .. }
            | Step::Logic { .. }
            | Step::Not
            | Step::OrTerm
            | Step::Open { .. }
            | Step::Close
    )
}

/// What the statement after a comparison does with the right operand it
/// leaves in ACCU1, when it loads nothing first ([`Kept`]). Scl_CreateDebugInfo's
/// `TAK; TAK` after the load is no step of its own: `L #c; TAK; TAK; <>I`
/// (seed 1635's FB21377, debug=y). A conversion of the loaded value before
/// the comparison leaves ACCU2 as well, and so does the pair the option
/// leaves as `TAK; TAK` after a word mask, `L #c; L B#16#12; ==I; = #o;
/// L #w; AW W#16#FF; TAK; TAK; ==I` for `o := CHAR_TO_BYTE(c) = B#16#12;
/// o := B#16#12 = WORD_TO_BYTE(w)` (seed 1641's FC20168, debug=y). A DB
/// opened for the load (`OPN DB 20000; L DBB 19`) leaves the accumulators as
/// they are: `tmpbo22 := tmpby20 = B#16#7E; outbo6 := B#16#7E <>
/// CHAR_TO_BYTE(DB20000.gchar)` is `L #tmpby20; L B#16#7E; ==I; = #tmpbo22; L
/// DBB 19; <>I` (fz1126s1681 FC20790, FB21293).
fn kept_next(rest: &[Located]) -> Option<Kept> {
    let mut next = (rest.iter().map(|s| &s.step))
        .filter(|s| !rlo_only(s) && !matches!(s, Step::Argument | Step::OpenDb { .. }));
    match next.next()? {
        Step::Transfer(cell) => Some(Kept::Stored(*cell)),
        Step::Load(_) => match next.find(|s| !accu1_only(s) && !matches!(s, Step::Swap)) {
            Some(Step::Compare { .. }) => Some(Kept::Compared),
            _ => None,
        },
        _ => None,
    }
}

/// The steps that change ACCU1 alone and leave ACCU2 as it is: conversions,
/// masks, negations, functions of one operand.
fn accu1_only(step: &Step) -> bool {
    matches!(
        step,
        Step::Convert(_)
            | Step::Widen(_)
            | Step::Narrow(_)
            | Step::Recast { .. }
            | Step::Codeless(_)
            | Step::Mask { .. }
            | Step::OrMask(_)
            | Step::Invert(_)
            | Step::Negate(_)
            | Step::Abs(_)
            | Step::FoldedAbs(_)
            | Step::Math(_)
            | Step::Square
            | Step::ToBool
            | Step::BcdCheck { .. }
    )
}

/// Whether a `TAK` at the start of `rest` swaps the two operands of a
/// two-operand operation rather than bringing a held value into ACCU1 before
/// the operator's own load (a leading `TAK`, `fz1119n855 FC20199` / `lift697
/// FC15501`).
fn is_operator_swap(rest: &[Located]) -> bool {
    let next = (rest.iter().map(|s| &s.step))
        .find(|s| !rlo_only(s) && !matches!(s, Step::Swap) && !accu1_only(s));
    matches!(
        next,
        Some(
            Step::Arith { .. }
                | Step::DayArith(_)
                | Step::DateSub
                | Step::BitLogic { .. }
                | Step::Compare { .. }
                | Step::Shift {
                    count: crate::machine::ShiftCount::Accu2 | crate::machine::ShiftCount::Consumed,
                    ..
                }
        )
    )
}

#[cfg(test)]
mod kept_next_tests {
    use super::*;
    use crate::machine::{Cell, DbRegister};
    use sclbench_mc7::Width;

    fn steps(list: Vec<Step>) -> Vec<Located> {
        list.into_iter()
            .enumerate()
            .map(|(offset, step)| Located { offset, step })
            .collect()
    }

    /// A DB opened for the load before a comparison leaves the accumulators
    /// as they are (fz1126s1681 FC20790, FB21293); a store first is kept as
    /// stored.
    #[test]
    fn kept_next_rows() {
        let cell = Cell::Scratch {
            offset: 2,
            width: Width::Dword,
        };
        let open = Step::OpenDb {
            register: DbRegister::Db,
            number: 20000,
        };
        let load = Step::Load(cell);
        let compare = Step::Compare {
            op: crate::machine::Compare::Ne,
            ty: crate::machine::Num::Int,
        };
        let rows = [
            (vec![load.clone(), compare.clone()], true),
            (vec![open.clone(), load.clone(), compare.clone()], true),
            (vec![load.clone(), open.clone(), compare.clone()], true),
            (vec![open, Step::Swap], false),
        ];
        for (list, compared) in rows {
            let got = kept_next(&steps(list));
            assert_eq!(matches!(got, Some(Kept::Compared)), compared);
        }
    }
}
