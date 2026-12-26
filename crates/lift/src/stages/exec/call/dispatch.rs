use super::super::{Machine, State};
use crate::{
    ast::Stmt,
    error::Reason,
    machine::{CallSite, Callee},
};

impl Machine<'_> {
    pub(in crate::exec) fn call(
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
}
