use super::super::{
    Machine, State, Uses,
    state::{CopyBack, InstanceArg},
};
use super::{Binding, Emitted};
use crate::{
    ast::{Arg, Expr, Flow, Invoke, Stmt},
    error::Reason,
    frame::{ActualWrite, InstanceId},
    machine::{Cell, Place},
};
use sclbench_mc7::Section;
use std::collections::{BTreeMap, BTreeSet};

impl Machine<'_> {
    /// The call of multi-instance `instance` (oracle lift18). The stores
    /// into its inputs and in/outs that end the statements so far are its
    /// arguments, in the order the code stores them (FB 1798 `v1(x := f,
    /// k := n, acc := s)` stores x, k, acc); an in/out's actual is the
    /// variable it is copied in from, and the code copies it back right
    /// after the call (`L #s; T #v1.acc; ... UC; ..; L #v1.acc; T #s`).
    /// Stores not taken stay statements: `u1.a := i; u1();` is the same
    /// code as `u1(a := i)` (FB 1797, 1792).
    pub(super) fn call_instance(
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
    /// The pointer to `actual` the code stores into the in/out `pointer`
    /// of a called instance (lift130 FB 3457 `L W#16#D7A; T DIW
    /// [AR2,P#16.0]; L DW#16#84000000; T DID [AR2,P#18.0]`): an argument
    /// of the instance's next call, `u(d := DB3450.d)`.
    pub(in crate::exec) fn pass_reference(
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
    pub(in crate::exec) fn unpassed(&self, state: &State) -> Result<(), Reason> {
        if super::super::state::has_pending_reference(state)
            || state
                .instance_args
                .iter()
                .any(|store| self.frame.is_reference(store.var) || self.frame.is_any(store.var))
        {
            return Err(Reason::CallParameter);
        }
        Ok(())
    }
}
