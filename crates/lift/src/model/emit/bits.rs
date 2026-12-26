//! The steps the compiler emits for BOOL values: a chain of `AND`, `OR`,
//! `XOR` and `NOT` over BOOL variables and comparisons, forward, as the status
//! word's RLO builds it, and its assignment (`= x`).
//!
//! The compiler writes a BOOL variable as `A x` (the first check) or `A x`,
//! `O x`, `X x` onto an RLO there already; it never writes `AN`: `NOT x` is
//! `A x; NOT` (oracle fz1117n31 FC20019, FC20023, FB20060). An operand that
//! is not a variable on the right of an operation is computed after the left
//! one's RLO went to a scratch bit, `= L n.m`, and joined with `A L n.m`
//! (fz1117n31 FB20011, FB20027).
//!
//! BOOL literals and BOOL elements are outside.

use super::{Covered, Emitter, Outside, logic_of, outside};
use crate::{
    ast::{BinOp, Expr},
    machine::{BitCell, Logic, Step},
};

/// Whether `expr` holds a comparison.
pub(super) fn has_comparison(expr: &Expr) -> bool {
    match expr {
        Expr::Binary { op, left, right } => {
            super::compare_of(*op).is_some() || has_comparison(left) || has_comparison(right)
        }
        Expr::Not(inner) | Expr::Neg(inner) | Expr::Param(_, inner) => has_comparison(inner),
        Expr::Call { args, .. } => args.iter().any(has_comparison),
        _ => false,
    }
}

impl Emitter<'_> {
    /// The RLO of the left operand goes to its scratch bit before the right
    /// operand writes the RLO.
    pub(super) fn store_pending(&mut self) {
        if let Some(spill) = self.pending.take() {
            self.steps.push(Step::Assign(spill));
        }
    }

    /// The variable of a BOOL operand the model reads with `A`: nothing the
    /// compiler opens a DB for.
    pub(super) fn bit_cell(&self, name: &str) -> Covered<BitCell> {
        let var = self
            .frame
            .var_named(name)
            .ok_or(Outside("unknown variable".into()))?;
        if !self.frame.is_bool(var) {
            return outside("bit operand is not a BOOL");
        }
        if self.frame.in_global_db(var) || self.frame.instance_member(name) {
            return outside("global DB access: DB register allocation");
        }
        Ok(BitCell::Var(var))
    }

    /// A check of `cell` with `op`, the first one of a chain when `op` is
    /// `None`, which a block a jump lands on starts with a `CLR`.
    fn check(&mut self, op: Option<Logic>, cell: BitCell) {
        if op.is_none() {
            self.store_pending();
            self.start_chain();
            self.rlo_known = None;
            self.rlo_held.clear();
            self.rlo_written = true;
        }
        self.steps.push(Step::Logic {
            op: op.unwrap_or(Logic::And),
            negate: false,
            cell,
        });
    }

    /// The steps that leave `expr` in the RLO.
    pub(super) fn rlo(&mut self, expr: &Expr) -> Covered<()> {
        // The RLO still holds what the last bit assignment stored, which
        // `NOT`, a next operation or another `=` takes as it is: `a := b; IF
        // NOT a` is `A b; = a; NOT` (oracle fz1117s28 FC20061, fz1117n47
        // FB20037, fz1117n37 FC20002).
        if !self.rlo_written && self.pending.is_none() && self.rlo_held.contains(expr) {
            self.served = true;
            return Ok(());
        }
        match expr {
            Expr::Var(name) => {
                let cell = self.bit_cell(name)?;
                self.check(None, cell);
                Ok(())
            }
            // A constant is `SET` or `CLR` (oracle lift4 FC 1750 family).
            Expr::Bool(value) if self.pending.is_none() && self.spills == 0 => {
                self.store_pending();
                self.rlo_held.clear();
                self.rlo_written = true;
                // The `CLR` a landing starts with is this one (oracle fz1117n31
                // FC21425, FC21500); after `SET` no `CLR` follows (FB20929). A
                // constant the RLO holds already is not written again: the
                // prologue's `SET` serves `kb := TRUE` (c10e FB18986).
                self.landing = false;
                if self.rlo_known != Some(*value) {
                    self.steps.push(if *value { Step::Set } else { Step::Clr });
                }
                self.rlo_known = Some(*value);
                Ok(())
            }
            Expr::Not(inner) => {
                self.rlo(inner)?;
                self.steps.push(Step::Not);
                Ok(())
            }
            Expr::Binary { op, left, right } if logic_of(*op).is_some() => {
                // No bracket for a looser operation on the left: `A`, `O` and `X` take
                // the RLO as it stands, `(a OR b) AND c` is `A a; O b; A c` and
                // `(a XOR b) AND c` is `A a; X b; A c` (oracle fz1117n46 FC20452,
                // FC20500, FB21395, FC21342).
                self.rlo(left)?;
                // The `=` before left the status word at a first check, which
                // an operation after it would load alone: the RLO goes to a
                // scratch bit and comes back (`= x; A L 30.2; X y`, oracle
                // fz1117n46 FB20030, FC20103, FC21435).
                if std::mem::take(&mut self.served) {
                    let spill = self.frame.spill_bit(self.spills);
                    self.steps.push(Step::Assign(spill));
                    self.steps.push(Step::Logic {
                        op: Logic::And,
                        negate: false,
                        cell: spill,
                    });
                }
                self.join(*op, right)
            }
            Expr::Binary { .. } => self.comparison(expr),
            other => outside(&format!(
                "bit expression {}",
                super::head(&format!("{other:?}"))
            )),
        }
    }

    /// `right` joined onto the RLO by `op`: a variable as it stands, anything
    /// else after the RLO went to a scratch bit.
    fn join(&mut self, op: BinOp, right: &Expr) -> Covered<()> {
        let op = logic_of(op).ok_or(Outside("bit operation".into()))?;
        if let Expr::Var(name) = right {
            let cell = self.bit_cell(name)?;
            self.check(Some(op), cell);
            return Ok(());
        }
        // The store waits for the first step of `right` that writes the RLO: a
        // comparison's operands are loaded before it, `L x; L y; = L 38.2; >I`
        // (oracle fz1117n31 FC20050, FB20014, FB20061, FC20046).
        let spill = self.frame.spill_bit(self.spills);
        self.pending = Some(spill);
        self.spills += 1;
        let done = self.rlo(right);
        self.spills -= 1;
        self.pending = None;
        done?;
        self.steps.push(Step::Logic {
            op,
            negate: false,
            cell: spill,
        });
        Ok(())
    }

    /// `x := expr` for a BOOL `x`: the RLO, then `= x`.
    pub(super) fn assign_bool(&mut self, target: &str, value: &Expr) -> Covered<()> {
        self.rlo(value)?;
        let cell = self.bit_cell(target)?;
        self.steps.push(Step::Assign(cell));
        let var = self.frame.var_named(target);
        // Only the variable is served, not the expression assigned: `tmpbo16 :=
        // inbo5; IF inbo5` loads `inbo5` again (oracle c10b FC21060), and the
        // result of a comparison is computed again by the next use (c10e
        // FC19129, FC19141: `kb := kx < ky; kc := NOT (kx < ky)`).
        // A plain variable is served too where the compiler keeps it: `rec.mbool :=
        // tmpbo11; IF tmpbo11` is `A tmpbo11; = rec.mbool` and nothing for the
        // condition (oracle c10b FC21603), an FC's input is read again (FC21060).
        self.rlo_held = Vec::new();
        if matches!(value, Expr::Var(_)) && self.keeps_value(value) {
            self.rlo_held.push(value.clone());
        }
        if var.is_some_and(|var| self.frame.held_after_store(var)) {
            self.rlo_held.push(Expr::Var(target.to_owned()));
        }
        // A comparison in the statement loaded the accumulators.
        if self.steps[self.started..]
            .iter()
            .any(|step| matches!(step, Step::Load(_) | Step::LoadConst(_)))
        {
            self.held = None;
            self.held2 = None;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(name: &str) -> Box<Expr> {
        Box::new(Expr::Var(name.into()))
    }

    #[test]
    fn comparison_is_found_through_bit_logic_not_arithmetic() {
        // (expression, holds a comparison): arithmetic is not one (the epilogue
        // of oracle c10b single-block code stayed `SAVE` for it).
        for (expr, want) in [
            (Expr::Var("a".into()), false),
            (
                Expr::Binary {
                    op: BinOp::Add,
                    left: var("a"),
                    right: var("b"),
                },
                false,
            ),
            (
                Expr::Binary {
                    op: BinOp::Lt,
                    left: var("a"),
                    right: var("b"),
                },
                true,
            ),
            (
                Expr::Not(Box::new(Expr::Binary {
                    op: BinOp::Or,
                    left: var("a"),
                    right: Box::new(Expr::Binary {
                        op: BinOp::Ge,
                        left: var("a"),
                        right: var("b"),
                    }),
                })),
                true,
            ),
        ] {
            assert_eq!(has_comparison(&expr), want, "{expr:?}");
        }
    }
}
