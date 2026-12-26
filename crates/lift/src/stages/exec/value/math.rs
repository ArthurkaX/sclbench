//! The SCL spelling of the REAL functions the compiler builds from other
//! instructions (oracle lift146): `EXPD(x)` is `L #x; L 2.302585e+00; *R;
//! EXP` (FC 3583), `LOG(x)` is `LN; L 2.302585e+00; /R`, `a ** b` is `L
//! #a; LN; L #b; *R; EXP`, and with an INT exponent the exponent comes
//! first, `L #i; ITD; DTR; L #a; LN; *R; EXP` (FC 3585). SQR is a product
//! of a value by itself ([`Machine::square_argument`]).

use super::{Machine, Uses, Value, ValueId, state::Vars};
use crate::{
    ast::{BinOp, Expr},
    error::Reason,
    machine::{Arith, Convert, Literal, MathFn, Num, Ty},
};

/// LN 10 as the compiler loads it, IEEE single bits (FC 3583).
const LN_10: u32 = 0x4013_5D8E;

impl Machine<'_> {
    /// `func` of `of`.
    pub(super) fn math(
        &self,
        vars: &Vars,
        func: MathFn,
        of: ValueId,
        en: Option<&Expr>,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        if let Some(en) = en {
            let arg = self.operand(vars, of, uses)?;
            return Ok(Expr::Call {
                name: func.name(),
                args: vec![
                    Expr::Param("EN", Box::new(en.clone())),
                    Expr::Param("IN", Box::new(arg)),
                ],
            });
        }
        if func == MathFn::Exp
            && let Some((left, right)) = self.product(vars, of)
        {
            if self.is_ln_10(right) {
                return Ok(call("EXPD", self.expr(vars, left, uses)?));
            }
            if let Some(base) = self.ln_of(vars, left) {
                let base = self.expr(vars, base, uses)?;
                return Ok(power(base, self.expr(vars, right, uses)?));
            }
            if let (Some(exponent), Some(base)) = (
                self.integer_power_exponent(vars, left),
                self.ln_of(vars, right),
            ) {
                let exponent = self.expr(vars, exponent, uses)?;
                return Ok(power(self.expr(vars, base, uses)?, exponent));
            }
        }
        Ok(call(func.name(), self.operand(vars, of, uses)?))
    }

    /// `SQR(x)` for a REAL product of a value by itself computed once,
    /// `L #a; L #b; +R; T LD 2; PUSH; *R` (oracle lift147h FC 3592): the
    /// product `(a + b) * (a + b)` computes the sum twice. So does an
    /// element, `L #w[1]; T LD 22; PUSH; *R` where `w[1] * w[1]` loads it
    /// again (lift148 FC 3595, FB 3596). A variable loaded once prints as
    /// the product, which is the same code (lift146 FB 3588, `L #a; PUSH;
    /// *R`; lift148 FC 3595 `t * t` of a temporary).
    pub(super) fn square_argument(
        &self,
        vars: &Vars,
        left: ValueId,
        right: ValueId,
    ) -> Option<ValueId> {
        // A variable or a constant loaded twice is the same code as SQR,
        // so nothing tells SQR there; an element is loaded again.
        let computed = !matches!(
            self.inline_value(vars, left)?,
            Value::Load { .. } | Value::Const(_)
        );
        (left == right && computed && self.nodes[left].ty == Ty::Num(Num::Real)).then_some(left)
    }

    /// `LOG(x)` for a quotient `LN(x) / LN 10`.
    pub(super) fn log(&self, vars: &Vars, left: ValueId, right: ValueId) -> Option<ValueId> {
        self.is_ln_10(right)
            .then(|| self.ln_of(vars, left))
            .flatten()
    }

    /// The operands of a product the expression may take apart: one no
    /// variable holds, which prints as itself.
    fn product(&self, vars: &Vars, value: ValueId) -> Option<(ValueId, ValueId)> {
        match self.inline_value(vars, value)? {
            Value::Arith {
                op: Arith::Mul,
                left,
                right,
            } => Some((*left, *right)),
            _ => None,
        }
    }

    fn ln_of(&self, vars: &Vars, value: ValueId) -> Option<ValueId> {
        match self.inline_value(vars, value)? {
            Value::Math {
                func: MathFn::Ln,
                of,
                ..
            } => Some(*of),
            _ => None,
        }
    }

    /// The INT or DINT exponent of `a ** i`, which the compiler converts
    /// to REAL before it takes the logarithm of the base, `ITD; DTR` or
    /// `DTR` (FC 3585); the conversion is the power's, not the source's.
    fn integer_power_exponent(&self, vars: &Vars, value: ValueId) -> Option<ValueId> {
        let Value::Convert {
            convert: Convert::DIntToReal,
            of,
            ..
        } = self.inline_value(vars, value)?
        else {
            return None;
        };
        match self.inline_value(vars, *of) {
            Some(Value::Convert {
                convert: Convert::IntToDInt,
                of,
                ..
            }) => Some(*of),
            _ => Some(*of),
        }
    }

    fn is_ln_10(&self, value: ValueId) -> bool {
        self.nodes[value].value == Value::Const(Literal::Real(LN_10))
    }
}

fn call(name: &'static str, arg: Expr) -> Expr {
    Expr::Call {
        name,
        args: vec![arg],
    }
}

fn power(base: Expr, exponent: Expr) -> Expr {
    Expr::Binary {
        op: BinOp::Pow,
        left: Box::new(base),
        right: Box::new(exponent),
    }
}
