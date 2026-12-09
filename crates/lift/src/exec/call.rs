//! Calls of FCs (oracle lift10). The S7-SCL compiler passes a temporary by
//! its own address and stages every other actual in its scratch area: an
//! input is computed into it before the call, an output or in/out copied
//! from it into its variable right after the call (`A L 10.4; = #z`, `L LW
//! 14; T #r`, FC 1934). A function's result lands in the temporary it is
//! assigned to (FC 1939 `s := FC1930(...)` passes `P#L 4.0`), otherwise in
//! a scratch cell the expression around the call reads (FC 1936 `L LW 16;
//! L LW 18; +I`).
//!
//! A result read from the scratch area is the call itself, so the call
//! moves to where its result is used. That is the source only when nothing
//! runs in between: the results still unused (`pending`) must all be used,
//! in the order the calls ran, by the next statement, branch condition or
//! call; anything else is `CallOrder`.

use super::{
    Called, Machine, State, Uses, Value, ValueId,
    logic::{Cond, CondId},
    scratch::span,
    state::{CopyBack, InstanceArg, Key, ScratchBit, Spill, Writer},
};
use crate::{
    ast::{Arg, Expr, Flow, Invoke, Stmt},
    error::Reason,
    frame::{ActualWrite, Aggregate, InstanceId, Wanted},
    machine::{
        At, BitCell, CallSite, Callee, Cell, Element, Formal, Function, Kind, Num, Param, Pass,
        Place, Pointed, Temporal, TextCell, TextPart, TextRef,
    },
};
use sclbench_mc7::Section;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

pub(super) type CallId = usize;

/// An FC's actual as the call resolves it, against the state before the
/// call: the expression, the copy the call needs after it, and what the
/// call's return does to the actual.
pub(super) struct Resolved {
    pub(super) actual: Expr,
    pub(super) binding: Option<Binding>,
    pub(super) effect: Option<Effect>,
}

/// What a call's return does to an actual passed by its address.
pub(super) enum Effect {
    /// The callee may write it: a STRUCT, ARRAY or STRING through its
    /// pointer, an input's too, or what an ANY names.
    Written(ActualWrite),
    /// A STRING constant built in scratch for the call, or a STRING
    /// result held there, spent by it (oracle lift198 FB 3783 `r := s =
    /// 'ab'`, lift208 FB 3821).
    Spent(Range<u32>),
    /// The anonymous STRING in scratch from this byte takes the call's
    /// STRING result.
    Held(u16),
    /// The anonymous DATE_AND_TIME in scratch from this byte takes the
    /// call's result, an ANY names it later.
    HeldDateTime(u16),
}

/// The bytes of the anonymous STRING[254] a STRING result goes to.
pub(super) const TEXT_RESULT: u16 = 256;

/// The bytes of a DATE_AND_TIME a call's result goes to.
pub(super) const DATETIME_RESULT: u16 = 8;

/// Where a staged output is copied after the call.
#[derive(Debug, Clone, Copy)]
pub(super) enum Destination {
    Var(usize),
    Element(Element),
}

/// The calls whose staging the code has not finished. Two obligations
/// keep the source's order of evaluation: the results left in the scratch
/// area are used exactly once, in the order the calls ran, by the next
/// statement, branch condition or call (`pending`); the outputs of the
/// last call are copied into their variables before anything else runs
/// but the statement using its result (`open`). Neither crosses a block
/// edge.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Staging {
    pending: Vec<CallId>,
    /// The calls of this block already read: a FOR header's test and its
    /// increment read the step's one spill again ([`Staging::consume`]).
    read: Vec<CallId>,
    open: Option<OpenCall>,
}

/// A call whose staged outputs are still to be copied out, each by the
/// next transfer of its scratch cell into a variable.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OpenCall {
    call: CallId,
    emitted: Emitted,
    /// Argument index → what its copy must be.
    missing: BTreeMap<usize, Binding>,
    /// The outputs copied into elements through a pointer: argument index
    /// and the pointer, computed before the call in the source's order.
    pointed: Vec<(usize, ValueId)>,
}

/// What the copy of an output did to its open call.
struct Bound {
    emitted: Emitted,
    /// The copy names the output's actual.
    fill: bool,
    /// When the copy is the call's last: its outputs copied through
    /// pointers, by argument index, in the order of the pointers.
    order: Vec<usize>,
}

/// Where the lifted code has the call while its outputs are copied out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Emitted {
    /// Its result waits in the scratch area; the expression using it
    /// renders the call later.
    Pending,
    /// The block's statement at this index is the call or the assignment
    /// of its result.
    Statement(usize),
}

/// What a staged argument still waits for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Binding {
    /// An output: copied into any variable, which becomes the actual.
    Output,
    /// An in/out: copied back into the variable or element it was copied
    /// in from.
    InOut(Expr),
    /// An S5 timer's BI or Q, which the code copies after the result's
    /// assignment, if at all (oracle lift253 FB 3997).
    Optional,
}

impl Staging {
    /// No call may start while the last one's outputs are copied out.
    pub(super) fn ready(&self) -> Result<(), Reason> {
        match self.open {
            Some(_) => Err(Reason::CallOutput),
            None => Ok(()),
        }
    }

    /// A result left in the scratch area for the expression around the
    /// call: the latest results its arguments used are taken, the call's
    /// own result waits after the others.
    fn defer(&mut self, id: CallId, used: &[CallId]) -> Result<(), Reason> {
        let Some(rest) = self.pending.len().checked_sub(used.len()) else {
            return Err(Reason::CallOrder);
        };
        if self.pending[rest..] != *used {
            return Err(Reason::CallOrder);
        }
        self.pending.truncate(rest);
        self.pending.push(id);
        Ok(())
    }

    /// A later test of a CASE over a call's result reads the result
    /// again from its scratch word, after the first test took it
    /// (oracle lift235h FB 3940): nothing is pending then.
    pub(super) fn consume_test(&mut self, used: &[CallId]) -> Result<(), Reason> {
        match self.consume(used) {
            Err(_) if self.pending.is_empty() && self.open.is_none() => Ok(()),
            result => result,
        }
    }

    /// A timer call whose outputs left are optional ends with anything
    /// else that is not its copy: its statement and the outputs nothing
    /// copied.
    fn close_optional(&mut self, used: &[CallId]) -> Option<(usize, Vec<usize>)> {
        let open = self.open.as_ref()?;
        let Emitted::Statement(index) = open.emitted else {
            return None;
        };
        if used.contains(&open.call) || open.missing.values().any(|b| *b != Binding::Optional) {
            return None;
        }
        let unbound = open.missing.keys().copied().collect();
        self.open = None;
        Some((index, unbound))
    }

    /// The pending results are exactly the ones `used` read, in call
    /// order.
    ///
    /// A value one test reads twice is one use: a FOR's step is one
    /// evaluation whose spill both tests look at (`L LW 6; L W#16#0; >=I`,
    /// `L LW 6; ==I`; oracle pr1123o FC23501, lift113 FC3246).
    pub(super) fn consume(&mut self, used: &[CallId]) -> Result<(), Reason> {
        let mut distinct: Vec<CallId> = Vec::new();
        for &call in used {
            if distinct.last() != Some(&call) {
                distinct.push(call);
            }
        }
        if distinct != self.pending {
            // A call this block already read, met again from its spill.
            let again = !distinct.is_empty()
                && self.pending.is_empty()
                && distinct.iter().all(|call| self.read.contains(call));
            if !again {
                return Err(Reason::CallOrder);
            }
            return Ok(());
        }
        self.read.extend(&self.pending);
        self.pending.clear();
        Ok(())
    }

    /// A statement at `index` in its block: it uses the pending results,
    /// and while a call's outputs are copied out only the statement using
    /// that call's result may run, once no output waits whose actual it
    /// would still need (oracle lift15h FB 1736: `last := FC2021(x := a,
    /// neg := m, acc := keep)` copies `neg`, assigns `last`, then copies
    /// `acc` back: `A L 0.2; = #m; L LW 10; T #last; L LW 4; T #keep`).
    fn admit(&mut self, used: &[CallId], index: usize, setup: bool) -> Result<(), Reason> {
        // A FOR writes its counter before the loop and reads its header's
        // expressions after: that store is the loop's own code, not a
        // statement of the source (oracle pr1123o FC23501, lift113 FC3246).
        if setup && used.is_empty() && !self.pending.is_empty() {
            return Ok(());
        }
        if let Some(open) = &mut self.open {
            if !used.contains(&open.call) || open.missing.values().any(|b| *b == Binding::Output) {
                return Err(Reason::CallOutput);
            }
            open.emitted = Emitted::Statement(index);
        }
        self.consume(used)
    }

    fn open(
        &mut self,
        call: CallId,
        emitted: Emitted,
        missing: BTreeMap<usize, Binding>,
        pointed: Vec<(usize, ValueId)>,
    ) {
        if !missing.is_empty() {
            self.open = Some(OpenCall {
                call,
                emitted,
                missing,
                pointed,
            });
        }
    }

    /// The copy of argument `arg` of `call` into `actual`: where the call
    /// is, when the copy names an output's actual.
    fn bind(
        &mut self,
        call: CallId,
        arg: usize,
        actual: &Expr,
        pointer: Option<ValueId>,
    ) -> Result<Bound, Reason> {
        let open = self.open.as_mut().ok_or(Reason::CallOutput)?;
        if open.call != call {
            return Err(Reason::CallOutput);
        }
        let fill = match open.missing.remove(&arg) {
            Some(Binding::Output | Binding::Optional) => true,
            Some(Binding::InOut(expected)) if *actual == expected => false,
            Some(Binding::InOut(_)) | None => return Err(Reason::CallOutput),
        };
        open.pointed.extend(pointer.map(|pointer| (arg, pointer)));
        let mut bound = Bound {
            emitted: open.emitted,
            fill,
            order: Vec::new(),
        };
        if open.missing.is_empty() {
            bound.order = by_pointer(std::mem::take(&mut open.pointed));
            self.open = None;
        }
        Ok(bound)
    }

    /// At a block edge: no result waits and no output, unless the block
    /// falls into a loop header whose FOR's own expressions read the waiting
    /// call (`setup`, see [`Staging::consume`]).
    pub(super) fn settled(&self, setup: bool) -> Result<(), Reason> {
        if !self.pending.is_empty() && !setup {
            return Err(Reason::CallOrder);
        }
        self.ready()
    }
}

impl Machine<'_> {
    /// [`Machine::enable`] for a standard function, which takes the SAVE of
    /// a constant EN with it: BR is not that RLO for the statements after,
    /// or a plain function there would carry `EN := TRUE` too.
    pub(super) fn take_enable(&self, state: &mut State) -> Option<Expr> {
        let en = self.enable(state);
        if en.is_some() && state.en.is_none() {
            state.br = None;
            state.br_origin = super::state::BrOrigin::Called;
        }
        en
    }

    /// The EN a call or a standard function carries: the guard its jump
    /// made, or `TRUE` where only a SAVE of RLO = 1 stands before it.
    pub(super) fn enable(&self, state: &State) -> Option<Expr> {
        match state.en.clone().filter(|guard| guard.inside) {
            Some(guard) => Some(guard.cond),
            None => (state.br_origin == super::state::BrOrigin::Stray
                && state.br == Some(super::logic::TRUE))
            .then_some(Expr::Bool(true)),
        }
    }
}

impl Machine<'_> {
    pub(super) fn call(
        &mut self,
        state: &mut State,
        site: &CallSite,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        if !state.nest.is_empty() {
            return Err(Reason::LogicChain);
        }
        if let Some(target) = state.text_setup.take() {
            return self.text_copy(state, target, site, stmts);
        }
        if self.text_array_copy(state, site, stmts)? {
            return Ok(());
        }
        // A call ends a whole copy as a statement does: a call whose result
        // goes to a scratch first pushes nothing yet (sol t905).
        self.end_copy(state)?;
        self.close_optional(state, &[], stmts)?;
        state.staging.ready()?;
        match site.callee {
            Callee::Fc(function) => self.call_fc(state, function, site, stmts)?,
            Callee::Instance(instance) => self.call_instance(state, instance, stmts)?,
        }
        for var in self.frame.clobbered(site.callee) {
            self.store(state, var);
        }
        self.store_global(state);
        if let Some(eno) = self.frame.eno() {
            self.store(state, eno);
        }
        Ok(())
    }

    fn call_fc(
        &mut self,
        state: &mut State,
        function: Function,
        site: &CallSite,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        let mut args = Vec::new();
        let mut uses = Uses::new();
        let mut missing = BTreeMap::new();
        let mut effects = Vec::new();
        let mut result = None;
        let mut pointed = Vec::new();
        let mut staged = Vec::new();
        for (formal, param) in site.formals() {
            match (formal, param.pass.clone()) {
                (Formal::Result, Pass::Value { place, .. }) => result = Some(place),
                // A STRING result is written through its pointer into the
                // variable assigned (oracle lift206 FB 3805).
                (
                    Formal::Result,
                    Pass::Reference {
                        scratch,
                        aggregate: aggregate @ Aggregate::Text { .. },
                        ..
                    },
                ) => {
                    let (place, effect) = self.text_result(state, scratch, aggregate)?;
                    result = Some(place);
                    effects.push(effect);
                }
                // A DATE_AND_TIME result likewise, into the variable its
                // pointer names (megaupl2 FC 254, `res_dt := AD_DT_TM(..)`).
                (
                    Formal::Result,
                    Pass::Reference {
                        scratch,
                        aggregate: aggregate @ Aggregate::DateAndTime,
                        ..
                    },
                ) => {
                    // A temporary the code made in scratch for an ANY to name:
                    // the result is the call itself, held until it is read
                    // (oracle lcp1205 FC40110, lift808 FC25224).
                    if let Some(&Pointed::Scratch(byte)) = state.pointers.get(&scratch) {
                        result = Some(Place::Cell(Cell::ScratchText(byte)));
                        effects.push(Effect::HeldDateTime(byte));
                        continue;
                    }
                    let var = self.pointee(state, scratch, aggregate, Wanted::Any)?;
                    result = Some(Place::Cell(Cell::Var(var)));
                    effects.push(Effect::Written(ActualWrite::Aggregate(var)));
                }
                (Formal::Result, _) => return Err(Reason::CallParameter),
                (Formal::Arg(_), _) => {
                    let resolved = self.argument(state, param, &mut uses)?;
                    if let Some(binding) = resolved.binding {
                        missing.insert(args.len(), binding);
                    }
                    // An input STRING is read by the callee, whatever
                    // pointer it gets: the variable stays as it was, so a
                    // loop around the call has no write to forget
                    // (oracle lift808 FB25331, `FC20(IN := text_val, ..)`).
                    let read_only = param.section == Section::In
                        && matches!(
                            param.pass,
                            Pass::Reference {
                                aggregate: Aggregate::Text { .. },
                                ..
                            }
                        );
                    effects.extend(
                        resolved
                            .effect
                            .filter(|effect| !(read_only && matches!(effect, Effect::Written(_)))),
                    );
                    if let Some(pointer) = self.input_pointer(state, param) {
                        pointed.push((args.len(), pointer));
                    }
                    if let Some(input) = self.staged_input(state, param, args.len()) {
                        staged.push(input);
                    }
                    args.push(Arg {
                        formal: param.formal.clone(),
                        actual: resolved.actual,
                        flow: match (param.section, &param.pass) {
                            (_, Pass::Db(_) | Pass::Object { .. }) | (Section::In, _) => Flow::In,
                            (Section::InOut, _) => Flow::InOut,
                            _ => Flow::Out,
                        },
                    });
                }
            }
        }
        if missing.is_empty() {
            if pointed.is_empty() {
                evaluation_order(&mut args, staged);
            }
            in_source_order(&mut args, &by_pointer(std::mem::take(&mut pointed)));
        }
        // The call a jump over it guards, `EN := cond` (walk.rs `guard`).
        // `EN := TRUE` has no jump, only its SAVE of RLO = 1 right before
        // the call: `SET; SAVE` with Scl_SetOKFlag, the prologue's RLO
        // bare without (oracle en1128a FC30401, FC30409, FB30405,
        // FB30413; `checks::found` leaves that SAVE in place).
        let en = self.enable(state);
        if let Some(actual) = en {
            args.insert(
                0,
                Arg {
                    formal: "EN".to_owned(),
                    actual,
                    flow: Flow::In,
                },
            );
        }
        let conversion = conversion(site);
        if conversion.is_some() && args.len() != 1 {
            return Err(Reason::ConversionCallShape);
        }
        let invoke = Invoke {
            block: function.name(),
            conversion,
            args,
        };
        let id = self.called(state, invoke.clone());
        let emitted = self.emit_call(state, result, id, invoke, uses, stmts)?;
        self.returned(state, site, id, effects)?;
        state.staging.open(id, emitted, missing, pointed);
        Ok(())
    }

    /// The pointer an input's element was read through, its value waiting
    /// in the scratch area for the call.
    fn input_pointer(&self, state: &State, param: &Param) -> Option<ValueId> {
        let Pass::Value {
            place: Place::Cell(Cell::Scratch { offset, .. }),
            ..
        } = param.pass
        else {
            return None;
        };
        if param.section != Section::In {
            return None;
        }
        let spill = state.scratch.get(&offset)?;
        let Value::Element { access, .. } = self.nodes[spill.value].value else {
            return None;
        };
        self.access_pointers.get(&access).copied()
    }

    /// The actual of an argument passed by its value's cell: a temporary
    /// by its address, an element by its subscripts, an input staged in
    /// the scratch area by what it holds; an output's actual is the
    /// variable it is copied into after the call, an in/out's the one it
    /// was copied in from and is copied back into.
    pub(super) fn value_argument(
        &mut self,
        state: &State,
        section: Section,
        kind: Kind,
        place: Place,
        uses: &mut Uses,
    ) -> Result<(Expr, Option<Binding>), Reason> {
        Ok(match (section, place) {
            (_, Place::Cell(Cell::Var(var)) | Place::Bit(BitCell::Var(var))) => {
                (Expr::Var(self.frame.name(var).to_owned()), None)
            }
            (_, Place::Cell(Cell::Element(element)) | Place::Bit(BitCell::Element(element))) => {
                let access = self.access(state, element)?;
                (
                    self.target(&state.vars, &self.accesses[access], uses)?,
                    None,
                )
            }
            (Section::In, place) => (self.staged(state, place, kind, uses)?, None),
            (Section::Out, _) => (Expr::Var(String::new()), Some(Binding::Output)),
            (Section::InOut, place) => {
                let actual = self.in_out(state, place, kind, uses)?;
                (actual.clone(), Some(Binding::InOut(actual)))
            }
            _ => return Err(Reason::CallParameter),
        })
    }

    /// The call as the lifted code has it: its result left in the scratch
    /// area for the expression around it, assigned to the temporary it
    /// lands in, or a call statement.
    fn emit_call(
        &mut self,
        state: &mut State,
        result: Option<Place>,
        id: CallId,
        invoke: Invoke,
        uses: Uses,
        stmts: &mut Vec<Stmt>,
    ) -> Result<Emitted, Reason> {
        match result {
            Some(
                Place::Cell(Cell::Scratch { .. } | Cell::ScratchText(_))
                | Place::Bit(BitCell::Scratch { .. }),
            ) => {
                state.staging.defer(id, &uses)?;
                Ok(Emitted::Pending)
            }
            Some(Place::Cell(Cell::Text(_))) => Err(Reason::Text),
            Some(Place::Cell(Cell::Chunk(chunk))) => Err(match chunk.absolute {
                Some(_) => Reason::CallParameter,
                None => Reason::Mixed,
            }),
            Some(Place::Cell(Cell::Var(var)) | Place::Bit(BitCell::Var(var))) => {
                let stmt = self.assign(var, Expr::Invoke(invoke));
                self.push(state, stmt, uses, stmts)?;
                Ok(Emitted::Statement(stmts.len() - 1))
            }
            None => {
                self.push(state, Stmt::Call(invoke), uses, stmts)?;
                Ok(Emitted::Statement(stmts.len() - 1))
            }
            Some(
                Place::Cell(Cell::Element(_) | Cell::Through(_))
                | Place::Bit(BitCell::Element(_) | BitCell::Through(_)),
            ) => Err(Reason::CallParameter),
            Some(Place::ScratchValue { .. }) => Err(Reason::CallParameter),
        }
    }

    /// Where a STRING result goes: the variable assigned, or an anonymous
    /// STRING[254] the code made empty in scratch for a call or a copy
    /// that reads it (oracle lift208 FB 3818: `L W#16#FE00; T LW 10; ..;
    /// L W#16#0; T LW 266; L DW#16#87000050; T LD 268; UC FC 20 {.., P#L
    /// 266.0}`).
    fn text_result(
        &self,
        state: &State,
        scratch: u16,
        aggregate: Aggregate,
    ) -> Result<(Place, Effect), Reason> {
        if let Some(&Pointed::Scratch(byte)) = state.pointers.get(&scratch) {
            self.empty_text(state, byte)?;
            return Ok((Place::Cell(Cell::ScratchText(byte)), Effect::Held(byte)));
        }
        if let Some(&Pointed::Vars(actual)) = state.pointers.get(&scratch)
            && matches!(aggregate, Aggregate::Text { .. })
            && let Some(owner @ TextRef::Element(_)) = actual.text_ref()
        {
            let cell = TextCell {
                owner,
                part: TextPart::Header,
            };
            return Ok((
                Place::Cell(Cell::Text(cell)),
                Effect::Written(ActualWrite::Any(Place::Cell(Cell::Text(cell)))),
            ));
        }
        let var = self.pointee(state, scratch, aggregate, Wanted::Any)?;
        Ok((
            Place::Cell(Cell::Var(var)),
            Effect::Written(ActualWrite::Aggregate(var)),
        ))
    }

    /// The STRUCT, ARRAY or STRING whose pointer is staged at scratch
    /// word `scratch`, for a formal of type `aggregate`.
    pub(super) fn pointee(
        &self,
        state: &State,
        scratch: u16,
        aggregate: Aggregate,
        wanted: Wanted<'_>,
    ) -> Result<usize, Reason> {
        match state.pointers.get(&scratch) {
            Some(Pointed::Vars(actual)) if matches!(aggregate, Aggregate::Text { .. }) => {
                actual.of(aggregate)
            }
            Some(Pointed::Vars(actual)) => self.frame.typed_aggregate(*actual, aggregate, wanted),
            _ => None,
        }
        .ok_or(Reason::CallParameter)
    }

    /// An input or in/out staged in the scratch area: what the cell holds,
    /// converted to the formal's type as a store would be: an INT staged
    /// for a WORD input is INT_TO_WORD, which has no code (oracle lift123h
    /// FB 3392: `L #first; L #i; +I; T LW 2; .. UC SFC 24 {P#L 2.0, ..}`).
    fn staged(
        &mut self,
        state: &State,
        place: Place,
        kind: Kind,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        match (place, kind) {
            (
                Place::Cell(cell @ Cell::Scratch { .. }),
                Kind::Num(_) | Kind::Bits(_) | Kind::Time(_) | Kind::Char,
            ) => {
                let value = self.load(state, cell)?;
                let ty = kind.value().ok_or(Reason::Mixed)?;
                // An elementary actual staged in a cell is the variable the
                // code loaded, never the TEMP that holds the same value: a
                // TEMP, or a member of one, is passed by its own address
                // (`P#L 4.0`) whatever the options and the block, `tmpre14 :=
                // inre20; FC(.., b := inre20)` is `L #inre20; T #tmpre14; ..
                // L #inre20; T LD 16` (the pairwise fuzzer, seed 238's
                // FB20503; oracle lift699 FC15583-FC15590, FB15587-FB15590).
                // An FB's static is staged, and in optimized code with the
                // same bytes as the variable it holds (FB15583, FB15585), so
                // it keeps the holder's name; a global DB member is loaded
                // from its own cell (FC15593).
                if let Value::Load { var, version } = self.nodes[value].value
                    && self.nodes[value].ty == ty
                    && state.vars.version(Key::Var(var)) == version
                    && self
                        .holder(&state.vars.holders, value)
                        .is_some_and(|holder| self.frame.is_temp(holder))
                {
                    return Ok(Expr::Var(self.frame.name(var).to_owned()));
                }
                self.converted(state, value, ty, uses)
            }
            (Place::Bit(BitCell::Scratch { byte, bit }), Kind::Bool) => {
                let held = *state
                    .scratch_bits
                    .get(&(byte, bit))
                    .ok_or(Reason::UnknownState)?;
                self.cond(&state.vars, held.cond, uses)
            }
            _ => Err(Reason::CallParameter),
        }
    }

    /// The variable or array element an in/out staged in the scratch area
    /// was copied in from: the one that holds the value, even a constant
    /// (oracle lift15h FB 1736: `keep := 7; ... acc := keep` stages the 7
    /// still in the accumulators). An element by a variable index is
    /// copied back through the pointer computed before the call (oracle
    /// lift69 FB 2675 `L DIW [AR1,P#18.0]; T LW 4; .. UC ..; L LW 4; LAR1
    /// LD 10; T DIW [AR1,P#18.0]`).
    fn in_out(
        &mut self,
        state: &State,
        place: Place,
        kind: Kind,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        if let (
            Place::Cell(Cell::Scratch { offset, .. }),
            Kind::Num(_) | Kind::Bits(_) | Kind::Time(_) | Kind::Char,
        ) = (place, kind)
            && let Some(&Spill { value, .. }) = state.scratch.get(&offset)
            && let Some(var) = self.holder(&state.vars.holders, value)
        {
            return Ok(Expr::Var(self.frame.name(var).to_owned()));
        }
        match self.staged(state, place, kind, uses)? {
            actual @ (Expr::Var(_) | Expr::Index { .. }) => Ok(actual),
            _ => Err(Reason::CallParameter),
        }
    }

    /// The call of multi-instance `instance` (oracle lift18). The stores
    /// into its inputs and in/outs that end the statements so far are its
    /// arguments, in the order the code stores them (FB 1798 `v1(x := f,
    /// k := n, acc := s)` stores x, k, acc); an in/out's actual is the
    /// variable it is copied in from, and the code copies it back right
    /// after the call (`L #s; T #v1.acc; ... UC; ..; L #v1.acc; T #s`).
    /// Stores not taken stay statements: `u1.a := i; u1();` is the same
    /// code as `u1(a := i)` (FB 1797, 1792).
    fn call_instance(
        &mut self,
        state: &mut State,
        instance: InstanceId,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        let taken = self.arguments(state, instance, stmts.len());
        let first = stmts.len() - taken.len();
        let mut args = Vec::new();
        let mut missing = BTreeMap::new();
        let mut copied = BTreeMap::new();
        let mut passed = Vec::new();
        for (stmt, store) in stmts.drain(first..).zip(&taken) {
            let Stmt::Assign { value, .. } = stmt else {
                return Err(Reason::CallParameter);
            };
            let section = self.frame.section(store.var);
            // The callee works on the actual through the pointer: it is
            // not copied back, the call writes it in place.
            if self.frame.is_reference(store.var) {
                let source = store.source.ok_or(Reason::CallParameter)?;
                passed.push(ActualWrite::Aggregate(source));
            } else if self.frame.is_any(store.var) {
                let source = store.source.ok_or(Reason::CallParameter)?;
                passed.push(ActualWrite::Any(Place::Cell(Cell::Var(source))));
            } else if section == Section::InOut {
                let source = store.source.ok_or(Reason::CallParameter)?;
                let name = self.frame.name(source).to_owned();
                if value != Expr::Var(name.clone()) {
                    return Err(Reason::CallParameter);
                }
                copied.insert(store.var, args.len());
                missing.insert(args.len(), Binding::InOut(Expr::Var(name)));
            }
            args.push(Arg {
                formal: self
                    .frame
                    .formal(store.var)
                    .ok_or(Reason::CallParameter)?
                    .to_owned(),
                actual: value,
                flow: match section {
                    Section::InOut => Flow::InOut,
                    _ => Flow::In,
                },
            });
        }
        state
            .instance_args
            .truncate(state.instance_args.len() - taken.len());
        self.unpassed(state)?;
        state.instance_args.clear();
        // The guard's EN, as for an FC (walk.rs `guard`); no EN := TRUE is
        // written for the SAVE of a call alone, which no oracle run shows.
        if let Some(guard) = state.en.clone().filter(|guard| guard.inside) {
            args.insert(
                0,
                Arg {
                    formal: "EN".to_owned(),
                    actual: guard.cond,
                    flow: Flow::In,
                },
            );
        }
        let invoke = Invoke {
            block: self.frame.instance_name(instance),
            conversion: None,
            args,
        };
        let id = self.called(state, invoke.clone());
        self.push(state, Stmt::Call(invoke), Uses::new(), stmts)?;
        Machine::clobbered(state);
        for actual in passed {
            self.written_by(state, actual);
        }
        for (var, arg) in copied {
            state.instance_outs.insert(var, CopyBack { call: id, arg });
        }
        state
            .staging
            .open(id, Emitted::Statement(stmts.len() - 1), missing, Vec::new());
        Ok(())
    }

    /// The run of stores into inputs and in/outs of `instance` that ends
    /// the `len` statements so far, each member once.
    fn arguments(&self, state: &State, instance: InstanceId, len: usize) -> Vec<InstanceArg> {
        let mut seen = BTreeSet::new();
        let mut taken = state
            .instance_args
            .iter()
            .rev()
            .enumerate()
            .take_while(|(back, store)| {
                store.stmt + back + 1 == len
                    && self.frame.instance_of(store.var) == Some(instance)
                    && seen.insert(store.var)
            })
            .map(|(_, store)| *store)
            .collect::<Vec<_>>();
        taken.reverse();
        taken
    }

    /// A store into `var` as statement `stmt`: an argument of the next
    /// call when `var` is an input or in/out of a multi-instance.
    pub(super) fn instance_arg(
        &self,
        state: &mut State,
        var: usize,
        source: Option<usize>,
        stmt: usize,
    ) {
        if self.frame.instance_of(var).is_some()
            && matches!(self.frame.section(var), Section::In | Section::InOut)
        {
            state.instance_args.push(InstanceArg { stmt, var, source });
        }
    }

    /// The pointer to `actual` the code stores into the in/out `pointer`
    /// of a called instance (lift130 FB 3457 `L W#16#D7A; T DIW
    /// [AR2,P#16.0]; L DW#16#84000000; T DID [AR2,P#18.0]`): an argument
    /// of the instance's next call, `u(d := DB3450.d)`.
    pub(super) fn pass_reference(
        &mut self,
        state: &mut State,
        pointer: usize,
        actual: usize,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        state.accu1 = None;
        state.accu2 = None;
        let stmt = self.assign(pointer, Expr::Var(self.frame.name(actual).to_owned()));
        self.push(state, stmt, Uses::new(), stmts)?;
        self.instance_arg(state, pointer, Some(actual), stmts.len() - 1);
        Ok(())
    }

    /// Refuses a pointer stored into a called instance that no call takes
    /// as its argument: SCL has no statement that stores it.
    pub(super) fn unpassed(&self, state: &State) -> Result<(), Reason> {
        if super::state::has_pending_reference(state)
            || state
                .instance_args
                .iter()
                .any(|store| self.frame.is_reference(store.var) || self.frame.is_any(store.var))
        {
            return Err(Reason::CallParameter);
        }
        Ok(())
    }

    /// What a callee may write through an actual it is given by address.
    fn written_by(&mut self, state: &mut State, actual: ActualWrite) {
        for var in self.frame.written_by(actual) {
            self.store(state, var);
        }
    }

    /// The variable whose value `value` is, read now.
    pub(super) fn source(&self, state: &State, value: ValueId) -> Option<usize> {
        match self.nodes[value].value {
            Value::Load { var, version } if state.vars.version(Key::Var(var)) == version => {
                Some(var)
            }
            _ => self.holder(&state.vars.holders, value),
        }
    }

    /// The BOOL variable whose value `cond` is, read now.
    pub(super) fn bit_source(&self, state: &State, cond: CondId) -> Option<usize> {
        match self.conds[cond] {
            Cond::Bit { var, version } if state.vars.version(Key::Var(var)) == version => Some(var),
            _ => state
                .vars
                .bit_holders
                .iter()
                .find(|&(_, &held)| held == cond)
                .map(|(&var, _)| var),
        }
    }

    /// What any call leaves: the accumulators and the RLO unknown, a new
    /// chain.
    pub(super) fn clobbered(state: &mut State) {
        state.accu1 = None;
        state.accu2 = None;
        state.rlo = None;
        state.br = None;
        state.br_origin = super::state::BrOrigin::Called;
        state.ar1 = None;
        state.db = None;
        state.di = None;
        state.chain = Some(false);
        state.or_bit = Some(super::logic::OrBit::Clear);
    }

    /// What an FC's call leaves: [`Machine::clobbered`], the `effects` of
    /// its return on the actuals passed by address, every output in its
    /// temporary or scratch cell.
    fn returned(
        &mut self,
        state: &mut State,
        site: &CallSite,
        id: CallId,
        effects: Vec<Effect>,
    ) -> Result<(), Reason> {
        Machine::clobbered(state);
        for effect in effects {
            match effect {
                Effect::Written(actual) => {
                    if let ActualWrite::Any(Place::ScratchValue { offset, kind }) = actual {
                        let width = kind
                            .value()
                            .and_then(crate::machine::Ty::width)
                            .ok_or(Reason::CallParameter)?;
                        self.forget_scratch(state, span(offset, super::scratch::bytes(width)));
                    }
                    self.written_by(state, actual)
                }
                Effect::Spent(extent) => self.forget_scratch(state, extent),
                Effect::HeldDateTime(byte) => {
                    self.forget_scratch(state, span(byte, DATETIME_RESULT));
                    state.datetimes.insert(byte, id);
                }
                Effect::Held(byte) => {
                    self.forget_scratch(state, span(byte, TEXT_RESULT));
                    state.texts.insert(byte, id);
                }
            }
        }
        for (formal, param) in site.writes() {
            let Pass::Value { kind, place } = param.pass.clone() else {
                continue;
            };
            match (place, kind) {
                (Place::Cell(Cell::Var(var)) | Place::Bit(BitCell::Var(var)), _) => {
                    self.store(state, var);
                }
                (
                    Place::Cell(Cell::Element(element)) | Place::Bit(BitCell::Element(element)),
                    _,
                ) => {
                    self.store(state, element.array);
                }
                (
                    Place::Cell(Cell::Scratch { offset, width }),
                    Kind::Num(_) | Kind::Bits(_) | Kind::Time(_) | Kind::Char,
                ) => {
                    let ty = kind.value().ok_or(Reason::CallParameter)?;
                    let value = match formal {
                        Formal::Result => Value::Call(id),
                        Formal::Arg(arg) => Value::Out { call: id, arg },
                    };
                    let value = self.value(value, ty);
                    self.spill(state, offset, width, value)?;
                }
                (Place::Bit(BitCell::Scratch { byte, bit }), Kind::Bool) => {
                    let cond = match formal {
                        Formal::Result => Cond::Call(id),
                        Formal::Arg(arg) => Cond::Out { call: id, arg },
                    };
                    let cond = self.node(cond);
                    self.forget_scratch_bit(state, byte, bit);
                    let held = ScratchBit {
                        cond,
                        by: Writer::Call,
                    };
                    state.scratch_bits.insert((byte, bit), held);
                }
                _ => return Err(Reason::CallParameter),
            }
        }
        Ok(())
    }

    /// A statement, admitted by the calls still staged; it ends the
    /// statement in progress ([`super::Statement`]), also when it takes the
    /// place of the stores that were its arguments (`call_instance`).
    pub(super) fn push(
        &mut self,
        state: &mut State,
        stmt: Stmt,
        uses: Uses,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        // A statement between the moves of a whole copy (copy.rs).
        self.end_copy(state)?;
        self.close_optional(state, &uses, stmts)?;
        state.staging.admit(&uses, stmts.len(), self.loop_setup)?;
        stmts.push(stmt);
        self.statement = None;
        Ok(())
    }

    /// Ends a timer call whose optional outputs nothing copied: they leave
    /// its statement.
    pub(super) fn close_optional(
        &mut self,
        state: &mut State,
        used: &[CallId],
        stmts: &mut [Stmt],
    ) -> Result<(), Reason> {
        let Some((index, unbound)) = state.staging.close_optional(used) else {
            return Ok(());
        };
        // Only a timer's call has optional outputs, and its statement assigns
        // the result: no call statement is pushed while it is open (`call`
        // asks `Staging::ready`).
        let Some(Stmt::Assign {
            value: Expr::Invoke(invoke),
            ..
        }) = stmts.get_mut(index)
        else {
            return Err(Reason::CallOutput);
        };
        for arg in unbound.into_iter().rev() {
            invoke.args.remove(arg);
        }
        Ok(())
    }

    /// The pending results of a timer's reset: its result, then its
    /// optional outputs (timer.rs).
    pub(super) fn stage_timer(
        &mut self,
        state: &mut State,
        id: CallId,
        uses: &[CallId],
        optional: &[usize],
    ) -> Result<(), Reason> {
        state.staging.defer(id, uses)?;
        let missing = optional
            .iter()
            .map(|&arg| (arg, Binding::Optional))
            .collect();
        state
            .staging
            .open(id, Emitted::Pending, missing, Vec::new());
        Ok(())
    }

    /// The copy of a staged output into a variable or an element of an
    /// array: the call's argument, filled into the call where it is. An
    /// element by a constant index is addressed directly after the call
    /// (oracle lift65 FB 2631 `A L 0.3; = #fl[3]`, FB 2633 `L LW 8; T
    /// #iv[2]`); one by a variable index takes the pointer computed before
    /// the call (FB 2636 `T LD 8; UC ..; LAR1 LD 8`). SCL computes the
    /// address before the call, so the subscripts must be values computed
    /// before it, and they print as the variables were then, also those
    /// the call or an earlier copy wrote since (FB 2677 `qo := fl[kk], wo
    /// := kk`); a function's result in a subscript is refused.
    pub(super) fn copy_out(
        &mut self,
        state: &mut State,
        call: CallId,
        arg: usize,
        into: Destination,
        stmts: &mut [Stmt],
    ) -> Result<(), Reason> {
        let mut pointer = None;
        let (actual, stored) = match into {
            Destination::Var(var) if self.frame.is_return(var) => return Err(Reason::CallOutput),
            Destination::Var(var) => (Expr::Var(self.frame.name(var).to_owned()), var),
            Destination::Element(element) => {
                if element.at == At::Pointer {
                    pointer = state.ar1;
                }
                let access = self.access(state, element)?;
                let access = &self.accesses[access];
                if !access.indexed_before(self.calls[call].after) {
                    return Err(Reason::CallOutput);
                }
                let mut uses = Uses::new();
                let from = self.calls[call].first_of_statement;
                let actual = self.addressed_from(&state.vars, access, from, &mut uses)?;
                if !uses.is_empty() {
                    return Err(Reason::CallOutput);
                }
                (actual, access.array()?)
            }
        };
        let bound = state.staging.bind(call, arg, &actual, pointer)?;
        if bound.fill || bound.order.len() > 1 {
            let invoke = match bound.emitted {
                Emitted::Pending => &mut self.calls[call].invoke,
                Emitted::Statement(index) => match stmts.get_mut(index) {
                    Some(Stmt::Call(invoke)) => invoke,
                    Some(Stmt::Assign {
                        value: Expr::Invoke(invoke),
                        ..
                    }) => invoke,
                    _ => return Err(Reason::CallOutput),
                },
            };
            if bound.fill {
                invoke.args[arg].actual = actual;
            }
            in_source_order(&mut invoke.args, &bound.order);
        }
        state
            .instance_outs
            .retain(|_, &mut out| out != CopyBack { call, arg });
        self.store(state, stored);
        Ok(())
    }

    /// A new call, computed after every value so far.
    pub(super) fn called(&mut self, state: &State, invoke: Invoke) -> CallId {
        self.calls.push(Called {
            invoke,
            after: self.nodes.len(),
            before: state.vars.clone(),
            first_of_statement: self
                .statement
                .as_ref()
                .map_or(self.calls.len(), |statement| statement.first_call),
        });
        self.calls.len() - 1
    }

    /// The call whose result a value or condition is, for rendering.
    pub(super) fn invoke(&self, call: CallId, uses: &mut Uses) -> Expr {
        uses.push(call);
        Expr::Invoke(self.calls[call].invoke.clone())
    }
}

/// The conversion a call the copy of the OK flag marks stands for, by the
/// types of its one input and its result: S5TIME_TO_TIME is FC 33 and
/// TIME_TO_S5TIME FC 40 (mega upload FB92). After any other call the copy
/// is a conversion without code of its result, which the store's type
/// tells, `L LW 30; T #outwo7; A L 22.1; SAVE` for `outwo7 :=
/// INT_TO_WORD(FC11861(..))` (oracle lift509 FC11868).
fn conversion(site: &CallSite) -> Option<&'static str> {
    if !site.converts {
        return None;
    }
    let kinds: Vec<_> = site
        .params
        .iter()
        .map(|param| match param.pass {
            Pass::Value { kind, .. } => Some((param.section, kind)),
            _ => None,
        })
        .collect();
    use Temporal::{S5Time, Time};
    match kinds.as_slice() {
        [
            Some((Section::In, Kind::Time(S5Time))),
            Some((Section::Return, Kind::Time(Time))),
        ] => Some("S5TIME_TO_TIME"),
        [
            Some((Section::In, Kind::Time(Time))),
            Some((Section::Return, Kind::Time(S5Time))),
        ] => Some("TIME_TO_S5TIME"),
        _ => None,
    }
}

pub(super) fn scratch_any_direction(place: Place, section: Section) -> Result<(), Reason> {
    if matches!(place, Place::ScratchValue { .. }) && section != Section::In {
        Err(Reason::CallParameter)
    } else {
        Ok(())
    }
}

/// An FC's input copied into a scratch cell, with the order of its store.
struct Staged {
    arg: usize,
    seq: u32,
    copied: Copied,
}

/// What the code copied into an input's cell, by the order the compiler
/// copies it in ([`evaluation_order`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Copied {
    /// A constant, also a conversion of one the compiler folded (lift537
    /// FC13109 `rb := INT_TO_REAL(2)` is `L 2.000000e+00` copied after
    /// `ia := ix`).
    Constant,
    /// An INT variable as loaded.
    Int,
    /// A variable of another type as loaded.
    Variable,
    /// A value computed, or a conversion without code.
    Composite,
    /// An element, whose subscripts no probe has placed yet.
    Unplaced,
}

impl Machine<'_> {
    /// An input passed by value through a scratch cell: what the code
    /// copied into it, and when.
    fn staged_input(&self, state: &State, param: &Param, arg: usize) -> Option<Staged> {
        let Pass::Value {
            place: Place::Cell(Cell::Scratch { offset, .. }),
            kind,
        } = param.pass
        else {
            return None;
        };
        if param.section != Section::In {
            return None;
        }
        let spill = state.scratch.get(&offset)?;
        let mut value = spill.value;
        while let Value::Convert { of, .. } = self.nodes[value].value
            && matches!(
                self.nodes[of].value,
                Value::Const(_) | Value::Convert { .. }
            )
        {
            value = of;
        }
        let copied = match self.nodes[value].value {
            Value::Const(_) => Copied::Constant,
            _ if value != spill.value => Copied::Composite,
            Value::Load { .. } if kind == Kind::Num(Num::Int) => Copied::Int,
            Value::Load { .. } => Copied::Variable,
            Value::Element { .. } => Copied::Unplaced,
            _ => Copied::Composite,
        };
        Some(Staged {
            arg,
            seq: spill.seq,
            copied,
        })
    }
}

/// The inputs in the source's order of evaluation. The compiler computes
/// the composite inputs first, in the order the source names them, and
/// copies the plain ones, a variable or a constant, after them in the
/// order of the formals: `FC(d := k + 2, c := 0, b := li, a := k + 1)` is
/// `L #k; L 2; +I; T LW 2; L #k; L 1; +I; T LW 4; L #li; T LW 6; L 0; T
/// LW 8` with `d` in LW 2, and parentheses, `+ 0` or `* 1` do not make a
/// variable composite (oracle lift607 FB13827-FB13835, lift608
/// FB13842-FB13845). A conversion without code does, `c :=
/// WORD_TO_INT(INT_TO_WORD(DB1.gv))` is copied between the composite
/// inputs around it (lift608 FB13838, FB13839, FB13841): an INT variable
/// copied before the plain inputs' run is written so. The composite
/// inputs take the places of their formals in the order the code computes
/// them; an element or a constant before the run leaves the order alone.
fn evaluation_order(args: &mut [Arg], mut staged: Vec<Staged>) {
    staged.sort_by_key(|input| input.seq);
    if staged.iter().any(|input| input.copied == Copied::Unplaced) {
        return;
    }
    let plain = |input: &Staged| {
        matches!(
            input.copied,
            Copied::Constant | Copied::Int | Copied::Variable
        )
    };
    let mut run = staged.len();
    let mut next_formal = usize::MAX;
    while run > 0 && plain(&staged[run - 1]) && staged[run - 1].arg < next_formal {
        run -= 1;
        next_formal = staged[run].arg;
    }
    let composite = &staged[..run];
    let wrapped = |input: &Staged| {
        input.copied == Copied::Int && matches!(args[input.arg].actual, Expr::Var(_))
    };
    if composite
        .iter()
        .any(|input| plain(input) && !wrapped(input))
    {
        return;
    }
    for input in composite.iter().filter(|input| plain(input)) {
        let actual = std::mem::replace(&mut args[input.arg].actual, Expr::Bool(false));
        args[input.arg].actual = codeless_int(actual);
    }
    let order: Vec<usize> = composite.iter().map(|input| input.arg).collect();
    in_source_order(args, &order);
}

/// An INT the compiler takes for composite though the conversions have no
/// code (oracle lift608 FB13838).
fn codeless_int(actual: Expr) -> Expr {
    Expr::Call {
        name: "WORD_TO_INT",
        args: vec![Expr::Call {
            name: "INT_TO_WORD",
            args: vec![actual],
        }],
    }
}

/// Arguments by index, in the order of their pointers.
fn by_pointer(mut pointed: Vec<(usize, ValueId)>) -> Vec<usize> {
    pointed.sort_by_key(|&(_, pointer)| pointer);
    pointed.into_iter().map(|(arg, _)| arg).collect()
}

/// The arguments read from or copied into elements through pointers, in
/// the order the code computed the pointers, which is the order the
/// source names them; the other arguments keep their places (oracle
/// lift390 FB9852 `len => st.ch[i].len, ndr => st.ch[i].ndr, ..`
/// computes the pointer to `len` first, lift391 FB9857 `ndr =>
/// st.ch[i].ndr, id := st.ch[i].id, ..` the output's before the input's).
fn in_source_order(args: &mut [Arg], order: &[usize]) {
    let mut slots = order.to_vec();
    slots.sort_unstable();
    let moved: Vec<Arg> = order.iter().map(|&arg| args[arg].clone()).collect();
    for (slot, arg) in slots.into_iter().zip(moved) {
        args[slot] = arg;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::{Bits, Kind};

    /// A FOR's step is one evaluation read back from its spill: the header
    /// tests its sign and again, and the increment adds it, so the same call
    /// is met three times (oracle pr1123o FC23501, lift113 FC3246).
    #[test]
    fn a_step_read_again_from_its_spill_is_no_second_use() {
        let mut staging = Staging {
            pending: vec![0],
            read: Vec::new(),
            open: None,
        };
        assert_eq!(staging.consume(&[0, 0]), Ok(()));
        assert!(staging.pending.is_empty());
        // The increment reads the spill again: the call was already read.
        assert_eq!(staging.consume(&[0]), Ok(()));
        // A call never read before is still an order violation.
        assert_eq!(staging.consume(&[7]), Err(Reason::CallOrder));
        // The loop's counter setup may stand between the call and the
        // header reading it (oracle pr1123o FC23501).
        let mut staging = Staging {
            pending: vec![0],
            read: Vec::new(),
            open: None,
        };
        assert_eq!(staging.admit(&[], 1, true), Ok(()));
        assert_eq!(staging.pending, vec![0]);
    }

    #[test]
    fn scratch_expression_any_is_input_only() {
        let actual = Place::ScratchValue {
            offset: 12,
            kind: Kind::Bits(Bits::Word),
        };
        assert_eq!(scratch_any_direction(actual, Section::In), Ok(()));
        assert_eq!(
            scratch_any_direction(actual, Section::Out),
            Err(Reason::CallParameter)
        );
        assert_eq!(
            scratch_any_direction(actual, Section::InOut),
            Err(Reason::CallParameter)
        );
    }
}
