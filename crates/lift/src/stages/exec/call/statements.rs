use super::super::{Called, Machine, State};
use super::{
    CallId, {Binding, Emitted},
};
use crate::{
    ast::{Expr, Invoke, Stmt},
    error::Reason,
};

impl Machine<'_> {
    /// Ends a timer call whose optional outputs nothing copied: they leave
    /// its statement.
    pub(in crate::exec) fn close_optional(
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
    pub(in crate::exec) fn stage_timer(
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
    /// A new call, computed after every value so far.
    pub(in crate::exec) fn called(&mut self, state: &State, invoke: Invoke) -> CallId {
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
}
