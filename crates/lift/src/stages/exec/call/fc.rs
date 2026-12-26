use super::super::{Machine, State, Uses, Value, ValueId};
use super::{
    CallId, Effect, Emitted,
    evaluation::{evaluation_order, in_source_order},
    results::conversion,
};
use crate::exec::callstage::by_pointer;
use crate::{
    ast::{Arg, Expr, Flow, Invoke, Stmt},
    error::Reason,
    frame::{ActualWrite, Aggregate, Wanted},
    machine::{BitCell, CallSite, Cell, Formal, Function, Param, Pass, Place, Pointed},
};
use sclbench_mc7::Section;
use std::collections::BTreeMap;

impl Machine<'_> {
    pub(super) fn call_fc(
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
}
