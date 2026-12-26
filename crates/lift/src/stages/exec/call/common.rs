//! What every call shares: the guard an FC's call carries and the state
//! its callee may write; the accumulators and RLO it leaves.

use super::super::{Machine, State, Value, ValueId, state::Key};
use crate::{ast::Expr, frame::ActualWrite};

impl Machine<'_> {
    /// [`Machine::enable`] for a standard function, which takes the SAVE of
    /// a constant EN with it: BR is not that RLO for the statements after,
    /// or a plain function there would carry `EN := TRUE` too.
    pub(in crate::exec) fn take_enable(&self, state: &mut State) -> Option<Expr> {
        let en = self.enable(state);
        if en.is_some() && state.en.is_none() {
            state.br = None;
            state.br_origin = super::super::state::BrOrigin::Called;
        }
        en
    }

    /// The EN a call or a standard function carries: the guard its jump
    /// made, or `TRUE` where only a SAVE of RLO = 1 stands before it.
    pub(in crate::exec) fn enable(&self, state: &State) -> Option<Expr> {
        match state.en.clone().filter(|guard| guard.inside) {
            Some(guard) => Some(guard.cond),
            None => (state.br_origin == super::super::state::BrOrigin::Stray
                && state.br == Some(super::super::logic::TRUE))
            .then_some(Expr::Bool(true)),
        }
    }

    /// What a callee may write through an actual it is given by address.
    pub(super) fn written_by(&mut self, state: &mut State, actual: ActualWrite) {
        for var in self.frame.written_by(actual) {
            self.store(state, var);
        }
    }

    /// The variable whose value `value` is, read now.
    pub(in crate::exec) fn source(&self, state: &State, value: ValueId) -> Option<usize> {
        match self.nodes[value].value {
            Value::Load { var, version } if state.vars.version(Key::Var(var)) == version => {
                Some(var)
            }
            _ => self.holder(&state.vars.holders, value),
        }
    }
}
