use super::super::{
    Machine, State, Value,
    logic::Cond,
    scratch::span,
    state::{ScratchBit, Writer},
};
use super::{CallId, DATETIME_RESULT, Effect, TEXT_RESULT};
use crate::{
    error::Reason,
    frame::ActualWrite,
    machine::{BitCell, CallSite, Cell, Formal, Kind, Pass, Place, Temporal},
};
use sclbench_mc7::Section;

impl Machine<'_> {
    /// What an FC's call leaves: [`Machine::clobbered`], the `effects` of
    /// its return on the actuals passed by address, every output in its
    /// temporary or scratch cell.
    pub(super) fn returned(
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
                        self.forget_scratch(
                            state,
                            span(offset, super::super::scratch::bytes(width)),
                        );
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
}

/// The conversion a call the copy of the OK flag marks stands for, by the
/// types of its one input and its result: S5TIME_TO_TIME is FC 33 and
/// TIME_TO_S5TIME FC 40 (mega upload FB92). After any other call the copy
/// is a conversion without code of its result, which the store's type
/// tells, `L LW 30; T #outwo7; A L 22.1; SAVE` for `outwo7 :=
/// INT_TO_WORD(FC11861(..))` (oracle lift509 FC11868).
pub(super) fn conversion(site: &CallSite) -> Option<&'static str> {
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

pub(in crate::exec) fn scratch_any_direction(place: Place, section: Section) -> Result<(), Reason> {
    if matches!(place, Place::ScratchValue { .. }) && section != Section::In {
        Err(Reason::CallParameter)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::{Bits, Kind};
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
