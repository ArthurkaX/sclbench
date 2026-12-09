//! Values and conditions back to SCL expressions.
//!
//! A value prints as the expression that made it, except: a value stored
//! into a variable prints as that variable while the variable still holds
//! it (FC 1724 `t := a - 1; q := t - b` keeps `t - 1` in ACCU1 for the
//! second statement), and a constant prints as itself.

use super::{
    Machine, Syntax, Uses, Value, ValueId,
    state::{Key, State, Vars},
    text::LoadedText,
};
use crate::{
    ast::{BinOp, Expr, Subscripts},
    error::Reason,
    frame::Frame,
    machine::{Arith, Bits, Convert, Literal, Logic, TextPart, TextRef},
};
use std::collections::BTreeMap;

/// Whether a constant is zero, which is the one a subtraction of it from
/// itself cannot print on the right: SCL folds `x - 0` and `x - x` away.
pub(super) fn is_zero(literal: Literal) -> bool {
    match literal {
        Literal::Int(constant) => constant == 0,
        Literal::DInt(constant) => constant == 0,
        Literal::Real(bits) => bits == 0,
        Literal::Bits { value, .. } => value == 0,
        _ => false,
    }
}

/// Whether a literal is all ones of its bit-string width (`B#16#FF`,
/// `W#16#FFFF`, `DW#16#FFFFFFFF`): the identity of `AND` and absorbing
/// element of `OR`. `DW#16#FFFF` is not all ones of a DWORD (`fz1117s2
/// FC20047`: `tmpdw12 AND 16#FFFF` keeps `AD`).
fn is_all_ones(literal: Literal) -> bool {
    matches!(
        literal,
        Literal::Bits {
            bits: Bits::Byte,
            value: 0xFF,
        } | Literal::Bits {
            bits: Bits::Word,
            value: 0xFFFF,
        } | Literal::Bits {
            bits: Bits::DWord,
            value: u32::MAX,
        }
    )
}

/// Whether an operation with this constant is an identity or absorbing form
/// that SCL folds away, so that printing it as a literal would lose or alter
/// an operation the code has:
/// - `x + 0`, `x - 0`, `x * 0`, `x * 1`, `x / 1`, `x MOD 1` (oracle lift750b
///   FC17538, FC17542, FC17544, FC17560, FC17563, FC17566),
/// - `0 / x` (`lift750b FC17547`, `lift437 FB10274`, `lift428 FC10085`),
/// - `0 MOD x` and `1 MOD x` without Scl_CreateDebugInfo (`lift750b FC17550`,
///   `FC17565`, `lift655 FC14011/39`, `fz1117s6 FB20027/FC20012`),
/// - `0 OR x`, `0 XOR x`, `0 AND x`, `all-ones AND x`, `all-ones OR x`
///   (`lift750b FC17521-36`, `lift655 FC14001-06/13/27/41/55`, `lift654
///   FC1674-86`, `fz1117a FB20013/FB20038`).
fn folds_with_constant(op: BinOp, literal: Literal, right: bool, debug_info: bool) -> bool {
    let one = is_one(literal);
    let zero = is_zero(literal);
    match op {
        BinOp::Add => zero,
        BinOp::Sub => right && zero,
        BinOp::Mul => zero || one,
        BinOp::Div => (right && one) || (!right && zero),
        BinOp::Mod => (right && one) || (!right && !debug_info && (zero || one)),
        BinOp::Or | BinOp::And => zero || is_all_ones(literal),
        BinOp::Xor => zero,
        _ => false,
    }
}

/// Whether `op` is associative and commutative, so SCL folds two constants
/// anywhere in a chain of `op` (`fz1117s2 FB20011` `(16#FFFF AND x) AND
/// 16#1`, `fz1117s6 FC20006` `16#1 OR (x OR 16#FFFF)`, `fz1117s2 FB20019`
/// `(x XOR 16#1) XOR 16#FF`).
fn is_associative(op: BinOp) -> bool {
    matches!(
        op,
        BinOp::Add | BinOp::Mul | BinOp::And | BinOp::Or | BinOp::Xor
    )
}

/// Whether `expr` is a literal or, along `op`'s associative chain, already
/// contains one.
fn has_literal(op: BinOp, expr: &Expr) -> bool {
    if is_literal(expr) {
        return true;
    }
    is_associative(op)
        && matches!(
            expr,
            Expr::Binary {
                op: inner,
                left,
                right,
            } if *inner == op && (has_literal(op, left) || has_literal(op, right))
        )
}

/// Whether a constant is one, the identity of a multiplication and of a
/// division's right operand.
fn is_one(literal: Literal) -> bool {
    match literal {
        Literal::Int(constant) => constant == 1,
        Literal::DInt(constant) => constant == 1,
        Literal::Real(bits) => bits == 1.0f32.to_bits(),
        Literal::Bits { bits, value } => bits == Bits::Word && value == 1,
        _ => false,
    }
}

/// Whether an expression is a constant, which SCL folds an operation of
/// two of into one value.
fn is_literal(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Int(_)
            | Expr::Real(_)
            | Expr::BitString { .. }
            | Expr::Time(_)
            | Expr::TimeOfDay(_)
            | Expr::Date(_)
            | Expr::Char(_)
            | Expr::Text(_)
            | Expr::DateAndTime(_)
            | Expr::Bool(_)
    )
}

/// A constant as its SCL literal.
pub(super) fn literal_expr(literal: Literal) -> Expr {
    match literal {
        Literal::Int(constant) => Expr::Int(constant.into()),
        Literal::DInt(constant) => Expr::Int(constant),
        Literal::Real(bits) => Expr::Real(bits),
        Literal::Bits { bits, value } => Expr::BitString { bits, value },
        Literal::Time(millis) => Expr::Time(millis),
        Literal::TimeOfDay(millis) => Expr::TimeOfDay(millis),
        Literal::Date(days) => Expr::Date(days),
        Literal::Char(byte) => Expr::Char(byte),
        Literal::Db(number) => Expr::Var(format!("DB{number}")),
        Literal::S5Time(word) => Expr::Time(crate::machine::s5time_millis(word)),
    }
}

pub(super) fn arith_bin_op(op: Arith) -> BinOp {
    match op {
        Arith::Add => BinOp::Add,
        Arith::Sub => BinOp::Sub,
        Arith::Mul => BinOp::Mul,
        Arith::Div => BinOp::Div,
        Arith::Mod => BinOp::Mod,
    }
}

pub(super) fn logic_bin_op(op: Logic) -> BinOp {
    match op {
        Logic::And => BinOp::And,
        Logic::Or => BinOp::Or,
        Logic::Xor => BinOp::Xor,
    }
}

impl Machine<'_> {
    pub(super) fn mark_reused_in_chain(&mut self, op: BinOp, left: ValueId, right: ValueId) {
        if !is_associative(op) {
            return;
        }
        if matches!(self.nodes[left].value, Value::Const(_)) && self.in_same_chain(op, right, left)
        {
            self.reused_in_chain.insert(left);
        }
        if matches!(self.nodes[right].value, Value::Const(_)) && self.in_same_chain(op, left, right)
        {
            self.reused_in_chain.insert(right);
        }
    }

    fn in_same_chain(&self, op: BinOp, tree: ValueId, target: ValueId) -> bool {
        let Some((inner, left, right)) = (match self.nodes[tree].value {
            Value::Arith { op, left, right } => Some((arith_bin_op(op), left, right)),
            Value::BitLogic { op, left, right } => Some((logic_bin_op(op), left, right)),
            _ => None,
        }) else {
            return false;
        };
        inner == op
            && (left == target
                || right == target
                || self.in_same_chain(op, left, target)
                || self.in_same_chain(op, right, target))
    }
    /// The left constant of DINT arithmetic on two constants, typed: no
    /// operand gives the type, and a constant in INT's range is an INT,
    /// `L L#3; L L#0; /D` is `DINT#3 / 0`, `L L#-1; L L#0; /D` is `-DINT#1
    /// / 0` (oracle lift509 FC11892, lift526 FB12989: the compiler keeps a
    /// division by zero).
    fn typed_dint(&self, left: ValueId, right: ValueId) -> Option<Expr> {
        let Value::Const(Literal::DInt(constant)) = self.nodes[left].value else {
            return None;
        };
        let Value::Const(Literal::DInt(_)) = self.nodes[right].value else {
            return None;
        };
        i16::try_from(constant).ok()?;
        let typed = Expr::Var(format!("DINT#{}", constant.unsigned_abs()));
        Some(if constant < 0 {
            Expr::Neg(Box::new(typed))
        } else {
            typed
        })
    }

    /// The value as [`Machine::expr`] prints it from its parts: a constant
    /// as its literal, anything else unless a variable holds it, which
    /// prints as that variable and hides how it was computed.
    pub(super) fn inline_value(&self, vars: &Vars, value: ValueId) -> Option<&Value> {
        let node = &self.nodes[value].value;
        (matches!(node, Value::Const(_)) || self.holder(&vars.holders, value).is_none())
            .then_some(node)
    }

    pub(super) fn expr(
        &self,
        vars: &Vars,
        value: ValueId,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        if let Value::Const(literal) = self.nodes[value].value {
            return Ok(literal_expr(literal));
        }
        // A value used again after `T v` is `v`: the compiler knows ACCU1
        // holds the variable it stored last, not the one it loaded
        // (oracle lift12 FC 1986: `k := i; a[k] := n` reuses ACCU1 after
        // `T #k`, `a[i]` loads `#i` again).
        // The last call is the last one walked, which may lie on another
        // path: a variable that still holds the value here holds it on
        // this one, `T #st; ..; ==I; T LW 36; JC A7e3; JU A7e2; A7e3: ..
        // UC ..; A7e2: L 3; L LW 36` for `st := st MOD 7; CASE st OF 4:
        // .. FC(..) ..; 3:` (the pairwise fuzzer, seed 38's FB20043).
        // A `TAK` brings back a value a store left in ACCU1 as a TIME sum's
        // left operand, and the source has the variable it was loaded from:
        // `L #outti12; T #tmpti18; L #indi26; TAK; +D` is `tmpti18 :=
        // outti12 + DINT_TO_TIME(indi26)`, not the store's variable, which
        // its reload makes a different value (oracle fz1122s1431 FB21156).
        if self.restored.contains(&value)
            && let Value::Load { var, version } = self.nodes[value].value
            && vars.version(Key::Var(var)) == version
        {
            return Ok(Expr::Var(self.frame.name(var).to_owned()));
        }
        if let Some(var) = self
            .holder(&vars.holders, value)
            .or_else(|| self.holder(&self.held_by(vars, value).holders, value))
        {
            return Ok(Expr::Var(self.frame.name(var).to_owned()));
        }
        match self.nodes[value].value {
            Value::Load { var, version }
                if vars.version(Key::Var(var)) == version
                    || self.read_before_last_call(value, var, version) =>
            {
                return Ok(Expr::Var(self.frame.name(var).to_owned()));
            }
            Value::Element { access, version } => {
                return self.element(vars, access, version, uses);
            }
            _ => {}
        }
        self.value_expr(vars, value, uses)
    }

    /// The expression a value's own computation makes, once no variable
    /// holds it and it is no load or element ([`Machine::expr`]).
    fn value_expr(&self, vars: &Vars, value: ValueId, uses: &mut Uses) -> Result<Expr, Reason> {
        match self.nodes[value].value {
            Value::Arith {
                op: Arith::Div,
                left,
                right,
            } if let Some(of) = self.log(vars, left, right) => Ok(Expr::Call {
                name: "LOG",
                args: vec![self.expr(vars, of, uses)?],
            }),
            Value::Arith {
                op: Arith::Mul,
                left,
                right,
            } if let Some(of) = self.square_argument(vars, left, right) => Ok(Expr::Call {
                name: "SQR",
                args: vec![self.expr(vars, of, uses)?],
            }),
            Value::Arith { op, left, right } => self.arith_value(vars, op, left, right, uses),
            // A constant a variable holds is that variable here too, as SCL
            // folds these on a constant: `tw := 16#F0F0; wy := SHL(IN := tw,
            // N := 4)` is `T #tw; L 4; TAK; ..; SLW`, `SHL(IN := 16#F0F0, N :=
            // 4)` is `L W#16#F00` (oracle lift652 FC1562, FC1574; the count
            // FC1564, FC1570, ROL FC1563, NOT FC1565, ABS FC1566, the minus
            // FC1567, SQRT FC1568; in an FB FB1561; the pairwise fuzzer found
            // it, seed 31's FB20045).
            Value::Negate(of) => Ok(Expr::Neg(Box::new(self.operand(vars, of, uses)?))),
            Value::Abs(of) => Ok(Expr::Call {
                name: "ABS",
                args: vec![self.operand(vars, of, uses)?],
            }),
            Value::Math { func, of, ref en } => self.math(vars, func, of, en.as_ref(), uses),
            Value::Extreme { .. } | Value::Limit { .. } | Value::Select { .. } => {
                self.choice_expr(vars, &self.nodes[value].value, uses)
            }
            Value::Not(of) => Ok(Expr::Not(Box::new(self.operand(vars, of, uses)?))),
            Value::Shift { shift, of, count } => Ok(Expr::Shift {
                shift,
                of: Box::new(self.operand(vars, of, uses)?),
                count: Box::new(self.operand(vars, count, uses)?),
            }),
            Value::FromBool(cond) => self.cond(vars, cond, uses),
            Value::BitLogic { op, left, right } => {
                self.bit_logic_value(vars, op, left, right, uses)
            }
            Value::Convert {
                of,
                syntax: Syntax::Implicit,
                ..
            } => self.expr(vars, of, uses),
            Value::Convert { convert, of, .. } => Ok(Expr::Call {
                name: convert.function(),
                args: vec![self.expr(vars, of, uses)?],
            }),
            Value::Call(call) => Ok(self.invoke(call, uses)),
            Value::Out { .. } => Err(Reason::CallOutput),
            Value::Base(_) | Value::AreaPointer { .. } | Value::InstanceDb => {
                Err(Reason::ArrayIndex)
            }
            // Only a whole copy reads a chunk (copy.rs).
            Value::Chunk(_) => Err(Reason::Mixed),
            Value::TextStage { stage, of, .. } => self.stage_expr(vars, stage, of, uses),
            // A byte of a STRING the code read outside a copy: the byte of
            // its view (frame/textview.rs).
            Value::Text(ref loaded) if loaded.current_in(vars) => self.text_byte(loaded),
            Value::Text(ref loaded) if loaded.cell.part == TextPart::Len => {
                Err(Reason::StringLength)
            }
            Value::Text(_) => Err(Reason::Text),
            Value::Entry { ref expr, .. } => Ok(expr.clone()),
            Value::Const(_) | Value::Load { .. } | Value::Element { .. } => Err(Reason::StaleValue),
        }
    }

    /// `view[k]` for the byte a loaded part of a STRING is.
    fn text_byte(&self, loaded: &LoadedText) -> Result<Expr, Reason> {
        self.text_view_expr(loaded.cell.owner, loaded.cell.part)
            .map_err(|reason| match loaded.cell.part {
                // Refused as the length until the view exists (lift-fc201).
                TextPart::Len if reason == Reason::Text => Reason::StringLength,
                _ => reason,
            })
    }

    /// The element of the view over a STRING for one of its byte parts.
    pub(super) fn text_view_expr(&self, owner: TextRef, part: TextPart) -> Result<Expr, Reason> {
        let TextRef::Var(base) = owner else {
            return Err(Reason::Text);
        };
        let (width, index) = Frame::text_view_index(part).ok_or(Reason::Text)?;
        let view = self.frame.text_view(base, width).ok_or(Reason::Text)?;
        Ok(Expr::Index {
            array: self.frame.name(view).to_owned(),
            groups: vec![Subscripts {
                subscripts: vec![Expr::Int(i32::from(index))],
                member: String::new(),
            }],
        })
    }

    /// Arithmetic of two operand values as the source writes it, with the
    /// two spellings its operands may take: a constant of DINT type on the
    /// left, and the operand order and literal spellings
    /// [`Machine::operands`] settles.
    fn arith_value(
        &self,
        vars: &Vars,
        op: Arith,
        left: ValueId,
        right: ValueId,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        // A left constant a variable holds is that variable, as SCL
        // folds two constants: `tmpdires := DINT#5; .. tmpdires /
        // DINT#1000` is `L L#5; T #tmpdires; L L#1000; /D` (the
        // pairwise fuzzer, seed 384's FB20402).
        let held = self.holder(&vars.holders, left).is_some();
        let bin_op = arith_bin_op(op);
        let (left, right) = match self.typed_dint(left, right).filter(|_| !held) {
            Some(typed) => (typed, self.operand(vars, right, uses)?),
            None => self.operands(vars, left, right, bin_op, uses)?,
        };
        Ok(Expr::Binary {
            op: bin_op,
            left: Box::new(left),
            right: Box::new(right),
        })
    }

    /// AND, OR or XOR of two bit strings, its operands spelled as
    /// [`Machine::operands`] settles them for the operation.
    fn bit_logic_value(
        &self,
        vars: &Vars,
        op: Logic,
        left: ValueId,
        right: ValueId,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        let bin_op = logic_bin_op(op);
        let (left, right) = self.operands(vars, left, right, bin_op, uses)?;
        Ok(Expr::Binary {
            op: bin_op,
            left: Box::new(left),
            right: Box::new(right),
        })
    }

    /// Whether the scratch area holds `value` as a spill. A function's
    /// result is not one: the calls run before the expression around them,
    /// which reads their results in its own order (oracle lift11h FC 1965
    /// `n + FC1952()` is `L #n; L LW 18; +I`, FC 1962 `WHILE i <
    /// FC1952()` is no FOR bound).
    pub(super) fn spilled(&self, state: &State, value: ValueId) -> bool {
        !matches!(self.nodes[value].value, Value::Call(_))
            && state.scratch.values().any(|spill| spill.value == value)
    }

    /// The INT a spill held, widened as it is loaded back: the left operand
    /// of `n * 10 + WORD_TO_DINT(w)` is spilled as the INT it is and widened
    /// after the DINT, `T LW 2; ... L LW 2; ITD; +D` (oracle lift186 FC
    /// 3744). The widening is the source's implicit one: an explicit
    /// `INT_TO_DINT` runs before the spill, `*I; ITD; ... T LD 2` (lift188
    /// FC 3749).
    pub(super) fn widened_spill(&self, state: &State, value: ValueId) -> Option<ValueId> {
        match self.nodes[value].value {
            Value::Convert {
                convert: Convert::IntToDInt,
                of,
                ..
            } if self.spilled(state, of) => Some(of),
            _ => None,
        }
    }

    /// Both operands of arithmetic or bit logic. Right after `T v` ACCU1
    /// is both `v` and the value stored, and the compiler takes it for
    /// either operand: `t := 5; r := t + 5` is `L 5; T #t; PUSH; +I`, and
    /// with Scl_CreateDebugInfo `L 5; T #t; L #t; +I`; `t := xa; r := t +
    /// xa` in an FB `L #xa; T #t; PUSH; +I` (oracle lift623 FC1151-FB1154).
    /// Both printed as `v` would be `v - v`, which SCL folds without the
    /// option: the operand that is not `v` itself prints as its value.
    ///
    /// Which value it is matters for a held constant, as SCL folds the
    /// identity away and no `PUSH` comes out: with `t := 0` a subtraction
    /// of `t` from itself prints as `0 - t` (FC16621) where `t - t`
    /// (FC16601), `t - 0` (FC16622) and `0 + t`, `0 * t` (FC16623, FC16624)
    /// fold to `T #r`, and the addition and multiplication that keep the
    /// `PUSH` are `t + t` and `t * t` (FC16603, FC16605; the same on REAL
    /// FC16629-FC16631 and INT FC16633; oracle lift738b).
    fn operands(
        &self,
        vars: &Vars,
        left: ValueId,
        right: ValueId,
        op: BinOp,
        uses: &mut Uses,
    ) -> Result<(Expr, Expr), Reason> {
        let left_expr = self.operand(vars, left, uses)?;
        let right_expr = self.operand(vars, right, uses)?;
        // A held constant that no `TAK` moved is the literal, not the
        // variable: with Scl_CreateDebugInfo the compiler does not reload
        // it, `kv := 5; kr := 5 * ky` being `L 5; T #kv; L #ky; *I` (the
        // probe's FB18759), and the name would be an `L` the code has not.
        // Without the option both spellings are that same code (FB18760).
        // Beside another literal the name stays, as SCL folds two constants
        // into one: `kv + 7` is `L 7; +I` and `5 + 7` is `L 12` (FB18632).
        let (left_expr, right_expr) =
            self.held_literals(vars, left, right, op, left_expr, right_expr);
        if left_expr != right_expr || !matches!(left_expr, Expr::Var(_)) {
            return Ok((left_expr, right_expr));
        }
        if self.folds_a_held_operand(left, right, op) {
            return Ok((left_expr, right_expr));
        }
        // The same question with the two operands held separately, one a
        // literal and one a variable that holds it: `t := 1; r := 1 / t` is
        // `PUSH; /D` (oracle lift750b FC17562, FC17509) and the spelling the
        // source wrote must survive. `t / 1` folds (FC17563) and so does
        // `t / t` (FC17546), where `1 / t` keeps the division, so the literal
        // goes on the left. Only when the literal was on the right and is no
        // one does nothing fold -- and moving a zero across a division would
        // change the value (`t / 0` keeps the operation, FC17548, `0 / t`
        // folds, FC17547) -- so that case is left alone.
        if matches!(op, BinOp::Div | BinOp::Mod)
            && let Value::Const(literal) = self.nodes[left].value
        {
            // A zero is the divisor and not the dividend: `0 / t` folds and
            // never reaches here, so an operation with a zero at the left is
            // `t / 0` in the source (oracle lift750b FC17548 against FC17547),
            // which keeps it (`T #r` is no answer to a division by zero).
            return Ok(if is_zero(literal) {
                (right_expr, literal_expr(literal))
            } else {
                (literal_expr(literal), right_expr)
            });
        }
        self.literal_spelling(vars, left, right, op, left_expr, right_expr)
    }

    /// How an operand prints where a constant is on one side, after
    /// [`Machine::held_literals`] said a constant may be one: a zero's own
    /// spelling, then the literal the source wrote, and last the value
    /// itself, which only a variable ACCU1 still holds after its load is.
    ///
    /// A zero keeps its subtraction, `0 - t`, where `t - 0` folds, and the
    /// rest of the zero identities fold with it (oracle lift738b FC16601,
    /// FC16621-FC16625; FC16603, FC16605).
    fn literal_spelling(
        &self,
        vars: &Vars,
        left: ValueId,
        right: ValueId,
        op: BinOp,
        left_expr: Expr,
        right_expr: Expr,
    ) -> Result<(Expr, Expr), Reason> {
        let zero = if left == right {
            match &self.nodes[left].value {
                Value::Const(literal) if is_zero(*literal) => Some(*literal),
                _ => None,
            }
        } else {
            None
        };
        if let Some(literal) = zero {
            return Ok(match op {
                BinOp::Sub => (literal_expr(literal), right_expr),
                _ => (left_expr, literal_expr(literal)),
            });
        }
        if let Value::Const(literal) = self.nodes[right].value {
            return Ok((left_expr, literal_expr(literal)));
        }
        if let Value::Const(literal) = self.nodes[left].value {
            return Ok((literal_expr(literal), right_expr));
        }
        // Only a variable ACCU1 still holds after its load is the other
        // operand pushed: a multi-instance member is loaded again, `L
        // #inst.o; T #t; PUSH; *I` is `t * t` (the pairwise fuzzer, seed
        // 221's FB20249; oracle lift697).
        let own = match self.nodes[right].value {
            Value::Load { var, version }
                if vars.version(Key::Var(var)) == version && self.frame.held_after_load(var) =>
            {
                Expr::Var(self.frame.name(var).to_owned())
            }
            _ => right_expr,
        };
        Ok((left_expr, own))
    }

    /// Both operands of an operation are the same held value, so the
    /// `PUSH` left one node as both of them and not a `Literal` copied out
    /// of one side: the addition and multiplication of that value keep the
    /// operation whatever the value is, `t + t` and `t * t` are `PUSH;
    /// +I`/`PUSH; *I` holding 0, 1 or 5 and a REAL holding 0.0 or 1.0
    /// (oracle lift750b FC17537, FC17552, FC17567, FC17543, FC17558,
    /// FC17573, FC17513, FC17588). Where the literal spelling would fold the
    /// operation away -- `+ 0`, `* 0`, `* 1` -- the text must print the
    /// value twice instead: `t := 1; r := t * t` is `PUSH; *D`, which `t *
    /// 1` does not compile to (FC17501, FC17513, FC17558). Every other
    /// constant keeps the literal spelling the source wrote, `t := 5; r :=
    /// t + 5` is `PUSH; +I` and stays `t + 5` (oracle lift623 FC1151).
    fn folds_a_held_operand(&self, left: ValueId, right: ValueId, op: BinOp) -> bool {
        let Value::Const(literal) = &self.nodes[left].value else {
            return false;
        };
        left == right
            && matches!(op, BinOp::Add | BinOp::Mul)
            && folds_with_constant(op, *literal, false, self.debug_info)
    }

    /// The two operands of arithmetic or bit logic, each a held constant
    /// that no `TAK` moved as its literal, unless that would make both of
    /// them literals: SCL folds an operation of two constants, so there the
    /// variable that holds one of them is the only spelling the code has.
    /// The same held value on both sides is no such case -- `t := 0; r :=
    /// 0 - t` is `L 0; T #t; PUSH; -D` and `t - t` or `t - 0` would fold
    /// (oracle lift738b FC16621, lift738 FC16603) -- so it keeps the name.
    fn held_literals(
        &self,
        vars: &Vars,
        left: ValueId,
        right: ValueId,
        op: BinOp,
        left_expr: Expr,
        right_expr: Expr,
    ) -> (Expr, Expr) {
        if left == right {
            return (left_expr, right_expr);
        }
        // A literal the operation folds away (`0 * k`, `0 / k`, `0 OR k`,
        // `all-ones AND k`) is no spelling the code has. Also keep the
        // variable where ACCU2 reused the same held constant across `op`
        // (`AD; AD` in `fz1120s1191 FC21417`).
        let literal = |value: ValueId, right: bool| match self.nodes[value].value {
            Value::Const(literal)
                if !self.swapped.contains(&value)
                    && !self.reused_in_chain.contains(&value)
                    && !folds_with_constant(op, literal, right, self.debug_info) =>
            {
                self.holder(&vars.holders, value)
                    .map(|_| literal_expr(literal))
            }
            _ => None,
        };
        // Two constants in the same associative chain fold together (`kv + 7`
        // in FB18632, `DW#16#FFFF OR (tmpdw10 OR DW#16#1)` in FB20135), so
        // keep the variable name when the other side already holds a literal.
        match (literal(left, false), literal(right, true)) {
            (Some(_), _) if has_literal(op, &right_expr) => (left_expr, right_expr),
            (_, Some(_)) if has_literal(op, &left_expr) => (left_expr, right_expr),
            (Some(left), None) => (left, right_expr),
            (None, Some(right)) => (left_expr, right),
            _ => (left_expr, right_expr),
        }
    }

    /// An operand of arithmetic or bit logic: a constant a variable holds
    /// prints as that variable, as SCL folds a constant operand: `o := 0;
    /// f(a := o / t)` is `L 0; T #o; L #t; /I`, `0 / t` is no code at all
    /// (oracle lift437 FB10274).
    pub(super) fn operand(
        &self,
        vars: &Vars,
        value: ValueId,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        if let Value::Const(_) = self.nodes[value].value
            && let Some(var) = self.holder(&vars.holders, value)
        {
            return Ok(Expr::Var(self.frame.name(var).to_owned()));
        }
        // Converted too, as SCL folds the conversion of a constant: `kidx
        // := 255; w := w OR INT_TO_WORD(kidx)` is `L 255; T #kidx; L #w;
        // OW` (oracle lift462 FC10593).
        if let Value::Convert {
            convert,
            of,
            syntax,
        } = self.nodes[value].value
            && let Value::Const(_) = self.nodes[of].value
            && let Some(var) = self.holder(&vars.holders, of)
        {
            let var = Expr::Var(self.frame.name(var).to_owned());
            return Ok(match syntax {
                Syntax::Implicit => var,
                _ => Expr::Call {
                    name: convert.function(),
                    args: vec![var],
                },
            });
        }
        self.expr(vars, value, uses)
    }

    /// An operand of a comparison: a constant a variable holds prints as
    /// that variable only when the other operand is a constant too, which
    /// SCL would fold. The compiler knows ACCU1 holds both: `x := 3;
    /// REPEAT ... UNTIL x > 14` is `L 3; T #x; L 14; >I` (oracle lift434
    /// FB10206), while a CASE label reuses the constant against the
    /// selector, `x := 7; CASE k OF 7..9` is `L 7; T #x; L #k; <=I` (lift433
    /// FB10194), and stays a literal.
    pub(super) fn compared(
        &self,
        vars: &Vars,
        value: ValueId,
        other: ValueId,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        if let Value::Const(_) = self.nodes[other].value {
            return self.operand(vars, value, uses);
        }
        // A loop header's test of a spilled value tests the variable the
        // source named, and the spill holds its value: `n := 4; FOR i := 1
        // TO n` with Scl_OptimizeObjectCode is `L 4; T #n; ..; TAK; T LW 6;
        // TAK; head: L #i; L LW 6; <=I`, so the `4` in the scratch word is
        // `n` (oracle pr1124d FB24313). Only a header: a CASE's selector is
        // spilled and tested too, `ti := 0; CASE ti OF 0:` is `L 0; T #ti;
        // L #ti; TAK; TAK; ==I` (oracle lift697 FC15533), and there the
        // literal is the label, not the selector.
        if self.loop_header
            && matches!(self.nodes[value].value, Value::Const(_))
            && let Some(var) = self.holder(&vars.holders, value)
        {
            return Ok(Expr::Var(self.frame.name(var).to_owned()));
        }
        self.expr(vars, value, uses)
    }

    /// Two operands of a comparison. Two that would print as the same
    /// variable are told apart as arithmetic's are ([`Self::operands`]): the
    /// code holds the variable once, so unless both ACCUs hold its own load
    /// the operand that is no load of it prints as the variable it loads.
    /// `outwo7 := inwo21; outbo8 := (outwo7 = inwo21) & ..` is `L #inwo21; T
    /// #outwo7; L #outwo7; TAK; ==I`, which printed `outwo7 = outwo7` and
    /// recompiled to `L #outwo7; PUSH` in place of the `TAK` (the pairwise
    /// fuzzer, seed 1191's FB21181); `t := xa; r5 := t + xa` is `L #xa; T #t;
    /// L #t; TAK; +I` and prints `t + xa` (oracle lift623 FB1154).
    pub(super) fn compared_pair(
        &self,
        vars: &Vars,
        left: ValueId,
        right: ValueId,
        uses: &mut Uses,
    ) -> Result<(Expr, Expr), Reason> {
        let left_expr = self.compared(vars, left, right, uses)?;
        let right_expr = self.compared(vars, right, left, uses)?;
        if left == right || left_expr != right_expr || !matches!(left_expr, Expr::Var(_)) {
            return Ok((left_expr, right_expr));
        }
        match (self.own_load(vars, left), self.own_load(vars, right)) {
            (Some(own_left), Some(own_right))
                if own_left == left_expr && own_right != right_expr =>
            {
                Ok((left_expr, own_right))
            }
            (Some(own_left), Some(own_right))
                if own_left != left_expr && own_right == right_expr =>
            {
                Ok((own_left, right_expr))
            }
            _ => Ok((left_expr, right_expr)),
        }
    }

    /// The variable `value` loads, while it still holds its value: what a
    /// holder hides behind the name of the variable that keeps it.
    fn own_load(&self, vars: &Vars, value: ValueId) -> Option<Expr> {
        match self.nodes[value].value {
            Value::Load { var, version }
                if vars.version(Key::Var(var)) == version
                    || self.read_before_last_call(value, var, version) =>
            {
                Some(Expr::Var(self.frame.name(var).to_owned()))
            }
            _ => None,
        }
    }

    /// The variables whose holders name `value`: those right before the
    /// last call when the value was computed before it, as the call may
    /// write the variable that held it, `t := m; o := (t - m) / FC(..,
    /// q := t)` is `L #m; T #t; L #m; -I; T LW 4; UC ..` (oracle lift444
    /// FC10355).
    fn held_by<'s>(&'s self, vars: &'s Vars, value: ValueId) -> &'s Vars {
        match self.calls.last() {
            Some(call) if value < call.after => &call.before,
            _ => vars,
        }
    }

    /// Whether a load of `var` the last call then wrote as an IN_OUT or
    /// an output was read before that call ran, unchanged up to it: the
    /// operand left of the call in its statement. SCL evaluates operands
    /// from the left, `n := (n / m) MOD FC(.., io := n)` is `L #n; L #m;
    /// /I; T LW 28; UC ..; L LW 30; T #n; L LW 28` (oracle lift436
    /// FC10242).
    fn read_before_last_call(&self, value: ValueId, var: usize, version: u32) -> bool {
        self.calls
            .last()
            .is_some_and(|call| value < call.after && call.before.version(Key::Var(var)) == version)
    }

    /// The variable that holds `id`, as the compiler knows it.
    pub(super) fn holder(&self, holders: &BTreeMap<usize, usize>, id: usize) -> Option<usize> {
        holders
            .iter()
            .find(|&(&var, &held)| held == id && self.frame.held_after_store(var))
            .map(|(&var, _)| var)
    }
}
