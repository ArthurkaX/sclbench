//! LIMIT, MAX, MIN and SEL ([`crate::select`]): the operands the steps
//! leave in the accumulators, and the call they print as with the
//! parameters named, as every source writes them.

use super::{Machine, State, Stmt, Uses, Value, ValueId, state::Vars};
use crate::{
    ast::Expr,
    error::Reason,
    machine::{Extreme, Num, Step, Ty},
};

impl Machine<'_> {
    fn run_inner(
        &mut self,
        state: &mut State,
        steps: &[Step],
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        steps
            .iter()
            .try_for_each(|step| self.step(state, step, stmts))
    }

    /// An operand of the type the function compares, as it stands.
    fn numeric(&mut self, operand: Option<ValueId>, ty: Ty) -> Result<ValueId, Reason> {
        let value = self.checked_operand(operand, ty)?;
        self.narrowed(value, ty)
    }

    /// MAX, MIN or LIMIT of the first operand in ACCU2 and the second in
    /// ACCU1, once `low` has computed it. The jumps leave the RLO set and
    /// the accumulators as the last load left them.
    pub(super) fn extreme_step(
        &mut self,
        state: &mut State,
        kind: Extreme,
        num: Num,
        (low, high): (&[Step], &[Step]),
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        let ty = Ty::Num(num);
        self.run_inner(state, low, stmts)?;
        let left = self.numeric(state.accu2, ty)?;
        let right = self.numeric(state.accu1, ty)?;
        let value = match kind {
            Extreme::Max | Extreme::Min => Value::Extreme {
                max: kind == Extreme::Max,
                left,
                right,
            },
            Extreme::Limit => {
                let lower = Value::Extreme {
                    max: true,
                    left,
                    right,
                };
                state.accu1 = Some(self.value(lower, ty));
                self.run_inner(state, high, stmts)?;
                let max = self.numeric(state.accu1, ty)?;
                Value::Limit {
                    min: right,
                    input: left,
                    max,
                }
            }
        };
        state.accu1 = Some(self.value(value, ty));
        state.accu2 = None;
        Machine::reset(state, true);
        Ok(())
    }

    /// SEL: the arms run from the accumulators as they were at the jump.
    pub(super) fn select_step(
        &mut self,
        state: &mut State,
        (zero, one): (&[Step], &[Step]),
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        let rlo = self.full(state)?;
        let mut uses = Uses::new();
        self.operand_cond(&state.vars, rlo, &mut uses)?;
        state.staging.consume_test(&uses)?;
        let (accu1, accu2) = (state.accu1, state.accu2);
        let mut arm = |machine: &mut Self, state: &mut State, steps: &[Step]| {
            (state.accu1, state.accu2) = (accu1, accu2);
            machine.run_inner(state, steps, stmts)?;
            state.accu1.ok_or(Reason::UnknownState)
        };
        let zero = arm(self, state, zero)?;
        let one = arm(self, state, one)?;
        let ty = self.nodes[zero].ty;
        if self.nodes[one].ty != ty {
            return Err(Reason::Mixed);
        }
        let value = Value::Select {
            cond: rlo,
            zero,
            one,
        };
        state.accu1 = Some(self.value(value, ty));
        state.accu2 = None;
        Machine::reset(state, true);
        Ok(())
    }

    /// The function as SCL: a call with named parameters.
    pub(super) fn choice_expr(
        &self,
        vars: &Vars,
        value: &Value,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        let named = |name: &'static str, of: ValueId, uses: &mut Uses| {
            Ok(Expr::Param(name, Box::new(self.expr(vars, of, uses)?)))
        };
        match *value {
            Value::Extreme { max, left, right } => Ok(Expr::Call {
                name: if max { "MAX" } else { "MIN" },
                args: vec![named("IN1", left, uses)?, named("IN2", right, uses)?],
            }),
            Value::Limit { min, input, max } => Ok(Expr::Call {
                name: "LIMIT",
                args: vec![
                    named("MN", min, uses)?,
                    named("IN", input, uses)?,
                    named("MX", max, uses)?,
                ],
            }),
            Value::Select { cond, zero, one } => Ok(Expr::Call {
                name: "SEL",
                args: vec![
                    Expr::Param("G", Box::new(self.cond(vars, cond, uses)?)),
                    named("IN0", zero, uses)?,
                    named("IN1", one, uses)?,
                ],
            }),
            _ => Err(Reason::Mixed),
        }
    }
}
