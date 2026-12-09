//! An FC's argument as the call passes it: an input's or in/out's actual by
//! value or by its cell, an aggregate by the pointer staged for it
//! ([`Machine::argument`]). The reference side is one function per kind of
//! actual — a STRING, a DATE_AND_TIME, an element of an ARRAY OF STRUCT,
//! an ANY, a pointer — because each reads a different part of the staged
//! scratch area to name what it passes.

use super::{
    Machine, State, Uses,
    call::{CallId, DATETIME_RESULT, Effect, Resolved, TEXT_RESULT, scratch_any_direction},
    scratch::span,
};
use crate::{
    ast::Expr,
    error::Reason,
    frame::{ActualWrite, Aggregate, Wanted},
    machine::{Bits, Cell, Param, Pass, Place, Pointed, TextCell, TextPart, TextRef},
};
use sclbench_mc7::Section;
use std::sync::Arc;

use sclbench_mc7::TypeShape;

/// The formal's aggregate and the shape it declares, for the reference
/// side of an argument.
struct Reference {
    aggregate: Aggregate,
    shape: Option<Arc<TypeShape>>,
}

/// The ANY header of one DATE_AND_TIME: `L DW#16#100E0001`.
const DATE_AND_TIME_ONE: u32 = 0x100E_0001;

impl Machine<'_> {
    pub(super) fn argument(
        &mut self,
        state: &State,
        param: &Param,
        uses: &mut Uses,
    ) -> Result<Resolved, Reason> {
        let (actual, effect) = match param.pass.clone() {
            Pass::Value { kind, place } => {
                let (actual, binding) =
                    self.value_argument(state, param.section, kind, place, uses)?;
                return Ok(Resolved {
                    actual,
                    binding,
                    effect: None,
                });
            }
            Pass::Reference {
                scratch,
                aggregate,
                shape,
            } => {
                let reference = Reference { aggregate, shape };
                self.reference_argument(state, param, &reference, scratch, uses)?
            }
            // A BLOCK_DB actual is the number of its DB (oracle lift91
            // FC 2939 `dbp := DB2940`).
            Pass::Db(number) => {
                return Ok(Resolved {
                    actual: Expr::Var(format!("DB{number}")),
                    binding: None,
                    effect: None,
                });
            }
            Pass::Object { prefix, number } => {
                return Ok(Resolved {
                    actual: Expr::Var(format!("{prefix}{number}")),
                    binding: None,
                    effect: None,
                });
            }
            Pass::Any { scratch } => self.any_argument(state, param, scratch, uses)?,
            Pass::Pointer { scratch } => {
                return self.pointer_argument(state, param, scratch, uses);
            }
        };
        Ok(Resolved {
            actual,
            binding: None,
            effect: Some(effect),
        })
    }

    /// An aggregate passed by the pointer staged for it: the actual its
    /// scratch words name, and what the callee may write through it.
    fn reference_argument(
        &mut self,
        state: &State,
        param: &Param,
        reference: &Reference,
        scratch: u16,
        uses: &mut Uses,
    ) -> Result<(Expr, Effect), Reason> {
        match state.pointers.get(&scratch) {
            // A STRING element (oracle lift367 FC8701); a whole STRING
            // variable keeps the aggregate path below.
            Some(&Pointed::Vars(actual))
                if matches!(reference.aggregate, Aggregate::Text { .. })
                    && let Some(owner @ TextRef::Element(_)) = actual.text_ref() =>
            {
                let cell = TextCell {
                    owner,
                    part: TextPart::Header,
                };
                let expression = self.text_expr(state, owner, uses)?;
                Ok((
                    expression,
                    Effect::Written(ActualWrite::Any(Place::Cell(Cell::Text(cell)))),
                ))
            }
            Some(&Pointed::Scratch(byte))
                if matches!(reference.aggregate, Aggregate::Text { .. })
                    && param.section == Section::In =>
            {
                if let Some(&call) = state.texts.get(&byte) {
                    let spent = Effect::Spent(span(byte, TEXT_RESULT));
                    Ok((self.invoke(call, uses), spent))
                } else if let Some((expr, extent)) = self.scratch_char(state, byte, uses) {
                    Ok((expr, Effect::Spent(extent)))
                } else {
                    let text = self.scratch_text(state, byte)?;
                    Ok((self.text_literal(text.chars)?, Effect::Spent(text.extent)))
                }
            }
            None if matches!(reference.aggregate, Aggregate::Text { .. }) => {
                let named = self.staged_text(state, scratch)?;
                let actual = self.any_actual(state, named, uses)?;
                Ok((actual, Effect::Written(ActualWrite::Any(named))))
            }
            _ if reference.aggregate == Aggregate::DateAndTime
                && state.scratch.contains_key(&scratch)
                && state.scratch.contains_key(&(scratch + 2)) =>
            {
                self.datetime_argument(state, reference, scratch, uses)
            }
            // An element of an ARRAY OF STRUCT staged at run time,
            // `DB3919.units[i].enc` (oracle lift232 FC 3921).
            _ if reference
                .shape
                .as_deref()
                .and_then(crate::shape::struct_bytes)
                .is_some()
                && state.scratch.contains_key(&scratch)
                && state.scratch.contains_key(&(scratch + 2)) =>
            {
                self.struct_argument(state, reference, scratch, uses)
            }
            _ => {
                let var = self.pointee(
                    state,
                    scratch,
                    reference.aggregate,
                    Wanted::Shape(reference.shape.as_deref()),
                )?;
                let actual = Expr::Var(self.frame.name(var).to_owned());
                Ok((actual, Effect::Written(ActualWrite::Aggregate(var))))
            }
        }
    }

    /// A DATE_AND_TIME staged in scratch: the place its words name, or the
    /// variable its pointer does.
    fn datetime_argument(
        &mut self,
        state: &State,
        reference: &Reference,
        scratch: u16,
        uses: &mut Uses,
    ) -> Result<(Expr, Effect), Reason> {
        if let Ok(named) = self.staged_datetime(state, scratch) {
            let actual = self.any_actual(state, named, uses)?;
            return Ok((actual, Effect::Written(ActualWrite::Any(named))));
        }
        let var = self.pointee(
            state,
            scratch,
            reference.aggregate,
            Wanted::Shape(reference.shape.as_deref()),
        )?;
        let actual = Expr::Var(self.frame.name(var).to_owned());
        Ok((actual, Effect::Written(ActualWrite::Aggregate(var))))
    }

    /// The STRUCT of an ARRAY OF STRUCT staged at run time: the place its
    /// words describe, or the variable its pointer does.
    fn struct_argument(
        &mut self,
        state: &State,
        reference: &Reference,
        scratch: u16,
        uses: &mut Uses,
    ) -> Result<(Expr, Effect), Reason> {
        let bytes = reference
            .shape
            .as_deref()
            .and_then(crate::shape::struct_bytes)
            .ok_or(Reason::CallParameter)?;
        if let Ok(named) = self.staged_struct(
            state,
            scratch,
            bytes,
            Wanted::Shape(reference.shape.as_deref()),
        ) {
            let actual = self.any_actual(state, named, uses)?;
            return Ok((actual, Effect::Written(ActualWrite::Any(named))));
        }
        let var = self.pointee(
            state,
            scratch,
            reference.aggregate,
            Wanted::Shape(reference.shape.as_deref()),
        )?;
        let actual = Expr::Var(self.frame.name(var).to_owned());
        Ok((actual, Effect::Written(ActualWrite::Aggregate(var))))
    }

    /// An ANY passed by its pointer: what the ANY names, which the callee
    /// may write unless the formal is an input.
    fn any_argument(
        &mut self,
        state: &State,
        param: &Param,
        scratch: u16,
        uses: &mut Uses,
    ) -> Result<(Expr, Effect), Reason> {
        if let Some((call, byte)) = self.held_datetime(state, scratch) {
            let spent = Effect::Spent(span(byte, DATETIME_RESULT));
            return Ok((self.invoke(call, uses), spent));
        }
        let named = match state.anys.get(&scratch) {
            Some(named) => *named,
            None => self.indexed_any(state, scratch)?,
        };
        scratch_any_direction(named, param.section)?;
        let actual = self.any_actual(state, named, uses)?;
        Ok((actual, Effect::Written(ActualWrite::Any(named))))
    }

    /// The call whose DATE_AND_TIME result the ANY staged at `scratch`
    /// names: header `DW#16#100E0001`, pointer to the scratch bytes the
    /// call's result went to (oracle lcp1205 FC40110, lift808 FC25224).
    fn held_datetime(&self, state: &State, scratch: u16) -> Option<(CallId, u16)> {
        let spilled = |byte: u16| state.scratch.get(&byte).map(|spill| spill.value);
        let header = self.bits_constant(spilled(scratch)?, Bits::DWord)?;
        if header != DATE_AND_TIME_ONE {
            return None;
        }
        let Some(&Pointed::Scratch(byte)) = state.pointers.get(&(scratch + 4)) else {
            return None;
        };
        Some((*state.datetimes.get(&byte)?, byte))
    }

    /// A POINTER formal: the variable or element the staged pointer names.
    fn pointer_argument(
        &mut self,
        state: &State,
        param: &Param,
        scratch: u16,
        uses: &mut Uses,
    ) -> Result<Resolved, Reason> {
        let named = match state.pointer_places.get(&scratch) {
            Some(place) => *place,
            None => match state.pointers.get(&scratch) {
                Some(Pointed::Vars(vars)) => {
                    let mut vars = vars.vars();
                    let var = vars.next().ok_or(Reason::CallParameter)?;
                    if vars.next().is_some() {
                        return Err(Reason::CallParameter);
                    }
                    Place::Cell(Cell::Var(var))
                }
                _ => return Err(Reason::CallParameter),
            },
        };
        let actual = self.any_actual(state, named, uses)?;
        let effect =
            (param.section != Section::In).then_some(Effect::Written(ActualWrite::Any(named)));
        Ok(Resolved {
            actual,
            binding: None,
            effect,
        })
    }
}
