//! The codeless conversions: what SCL writes as a function that the
//! compiler folds into no code at all, and how a value of one type is read
//! as one of another where the code keeps its bits — the operand an
//! operation takes, the value a store leaves in ACCU1, the pair of
//! conversions no one function names. The code that writes the conversion
//! into the text is recover.rs.

use super::{Composed, Machine, State, Syntax, Uses, Value, ValueId, recover::literal_expr};
use crate::{
    ast::Expr,
    error::Reason,
    machine::{Cell, Convert, Num, Temporal, Ty},
};

impl Machine<'_> {
    /// A constant a variable still holds, converted by code, as that
    /// variable: SCL folds a constant's conversion, so code converting one
    /// converts the variable it was just stored to. `d := 2; FC1391(a :=
    /// DINT_TO_INT(d), ..)` is `L L#2; T #d; PUSH; AD DW#16#FFFF8000; ..`,
    /// `DINT_TO_INT(2)` is `L 2` (oracle lift639 FC1396); a mask likewise,
    /// `i := 0; c := INT_TO_CHAR(i)` is `L 0; T #i; AW W#16#FF; T #c`,
    /// `INT_TO_CHAR(0)` is `L B#16#0`, and so INT_TO_BYTE, WORD_TO_BYTE,
    /// DINT_TO_BYTE, DWORD_TO_BYTE and INT_TO_DWORD (oracle lift681
    /// FC14920-FC14925, FC14927, FC14928; the pairwise fuzzer, seed 90's
    /// FC20197).
    pub(super) fn held(&mut self, state: &State, of: ValueId) -> Result<ValueId, Reason> {
        if matches!(self.nodes[of].value, Value::Const(_))
            && let Some(var) = self.holder(&state.vars.holders, of)
            && self.frame.value_ty(var) == Some(self.nodes[of].ty)
        {
            return self.load(state, Cell::Var(var));
        }
        Ok(of)
    }

    /// `value` as stored into a cell of type `target`.
    /// The same code read as a value of type `to`, where the use picks
    /// the type: a BYTE constant is the CHAR of its bits where a CHAR goes
    /// (oracle lift82 FC 2826 `L B#16#41; T #ch`, lift85 FC 2875 `L
    /// B#16#61; >=I`), INT_TO_BYTE's mask INT_TO_CHAR's (lift85 FC 2873
    /// `+I; AW W#16#FF; T #c`).
    pub(super) fn retype(&self, value: ValueId, to: Ty) -> Option<Value> {
        match self.nodes[value].value {
            Value::Const(literal) => literal.retyped(to).map(Value::Const),
            Value::Convert {
                convert: Convert::IntToByte,
                of,
                syntax,
            } if to == Ty::Char => Some(Value::Convert {
                convert: Convert::IntToChar,
                of,
                syntax,
            }),
            _ => None,
        }
    }

    pub(super) fn converted(
        &self,
        state: &State,
        value: ValueId,
        target: Ty,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        match self.retype(value, target) {
            Some(Value::Const(literal)) => return Ok(literal_expr(literal)),
            Some(Value::Convert { convert, of, .. })
                if self.holder(&state.vars.holders, value).is_none() =>
            {
                return Ok(Expr::Call {
                    name: convert.function(),
                    args: vec![self.expr(&state.vars, of, uses)?],
                });
            }
            _ => {}
        }
        if let Some(Composed { start, converts }) = self.composed(value, target) {
            let expr = match start {
                Some(Value::Convert { convert, of, .. })
                    if self.holder(&state.vars.holders, value).is_none() =>
                {
                    Expr::Call {
                        name: convert.function(),
                        args: vec![self.expr(&state.vars, of, uses)?],
                    }
                }
                Some(_) => return Err(Reason::Mixed),
                None => self.expr(&state.vars, value, uses)?,
            };
            return Ok(converts.into_iter().fold(expr, |expr, convert| Expr::Call {
                name: convert.function(),
                args: vec![expr],
            }));
        }
        // A constant a variable holds, converted, is the variable, as SCL
        // folds the conversion of a constant: `d := DINT#3; k :=
        // DINT_TO_INT(d)` is `L L#3; T #d; T #k`, `DINT_TO_INT(DINT#3)`
        // is `L 3` (oracle lift474 FC10974).
        let expr = match self.holder(&state.vars.holders, value) {
            Some(var)
                if matches!(self.nodes[value].value, Value::Const(_))
                    && self.nodes[value].ty != target =>
            {
                Expr::Var(self.frame.name(var).to_owned())
            }
            _ => self.expr(&state.vars, value, uses)?,
        };
        // DINT_TO_DATE stores the DINT as it is when the code checks nothing
        // (no OK flag, optimized, no debug info): `d2 := DINT_TO_DATE(days +
        // 7)` is `L #days; L L#7; +D; T #d2` (mega upload FC148). It has no
        // implicit form: the mask and the range check of the other options
        // are code ([`Convert::DIntToDate`]).
        if self.nodes[value].ty == Ty::Num(Num::DInt)
            && target == Ty::Time(Temporal::Date)
            && !(self.ok_flag || self.unoptimized || self.debug_info)
        {
            return Ok(Expr::Call {
                name: Convert::DIntToDate.function(),
                args: vec![expr],
            });
        }
        Ok(match Convert::implicit(self.nodes[value].ty, target)? {
            None => expr,
            Some(convert) if self.unoptimized && !self.staged_operands(state, value) => {
                Expr::Call {
                    name: convert.function(),
                    args: vec![expr],
                }
            }
            // With the option the code computes the difference itself, `L
            // #ta; L #ta; -D` is `TIME_TO_DINT(ta - ta)` and the conversions
            // of both are `TAK; TAK` after the right one (oracle lift695
            // FC15447-FC15462; the pairwise fuzzer, seed 214's FC20634).
            Some(convert) if self.debug_info => Expr::Call {
                name: convert.function(),
                args: vec![expr],
            },
            Some(convert) => converted_operands(convert, expr),
        })
    }

    /// Whether unoptimized code staged both operands of the arithmetic
    /// `value` and read them back, as it does for each conversion without
    /// code an operand takes: `L #ka; T LD 2; L #ka; T LD 6; L LD 2; L LD
    /// 6; -D` for `TIME_TO_DINT(ka) - TIME_TO_DINT(ka)` (oracle lift691
    /// FC15190, FC15191).
    pub(super) fn staged_operands(&self, state: &State, value: ValueId) -> bool {
        let Value::Arith { left, right, .. } = self.nodes[value].value else {
            return false;
        };
        let staged = |operand: ValueId| {
            state
                .scratch
                .values()
                .any(|spill| spill.value == operand && spill.reread)
        };
        staged(left) && staged(right)
    }
    /// An operand of arithmetic or a comparison in `ty`: an INT operation
    /// may take a DINT ([`Convert::implicit`]). The conversion node
    /// ([`Machine::narrowed`]) comes after the spill order is settled, which
    /// looks at the operands as loaded. A mask is the INT_TO_CHAR of the use
    /// that names a CHAR, `L #i; AW W#16#FF; L #i; +I` for
    /// `CHAR_TO_INT(INT_TO_CHAR(i)) + i`, so the CHAR [`Machine::retype`]
    /// puts between them counts as convertible too (oracle lift742 FC16724;
    /// the pairwise fuzzer, seed 865's FC20417). Only that bridge: the pairs
    /// [`Convert::composed`] takes without a retype have no such evidence.
    pub(super) fn checked_operand(&self, accu: Option<ValueId>, ty: Ty) -> Result<ValueId, Reason> {
        let value = accu.ok_or(Reason::UnknownState)?;
        let masks = |composed: Composed| composed.start.is_some();
        if self.retype(value, ty).is_none()
            && self.unconverted(value, ty).is_none()
            && !self.composed(value, ty).is_some_and(masks)
        {
            Convert::implicit(self.nodes[value].ty, ty)?;
        }
        Ok(value)
    }

    pub(super) fn narrowed(&mut self, value: ValueId, ty: Ty) -> Result<ValueId, Reason> {
        if let Some(of) = self.unconverted(value, ty) {
            return Ok(of);
        }
        // A store's codeless conversion leaves its operand's bits in ACCU1,
        // so a narrowing right after such a store narrows those bits and not
        // the variable converted back: `outdw11 := DINT_TO_DWORD(indi3);
        // inst(a := DINT_TO_INT(indi3))` is `L #indi3; T #outdw11; ..; T
        // #inst.a`, where narrowing the DWORD composes
        // `DINT_TO_INT(DWORD_TO_DINT(outdw11))`, whose DWORD_TO_DINT no
        // source has and which recompiles with a second `SAVE` (the pairwise
        // fuzzer, seed 1231's FB20593; run c8_04). Unoptimized code stages
        // the conversion's value and reloads it, so the chain stays:
        // `TIME_TO_DINT(DINT_TO_TIME(ixd))` is `L #ixd; T LD 16; L LD 16; ..`
        // and lifts as `DWORD_TO_DINT(DINT_TO_DWORD(ixd))`, which recompiles
        // equal (oracle lift678 FC14804-FC14810).
        if let Some(of) = self.codeless_store(value, ty) {
            return Ok(of);
        }
        if let Some(retyped) = self.retype(value, ty) {
            return Ok(self.value(retyped, ty));
        }
        if let Some(Composed { start, converts }) = self.composed(value, ty) {
            let mut value = match start {
                Some(start) => self.value(start, Ty::Char),
                None => value,
            };
            for convert in converts {
                value = self.convert(convert, value, Syntax::Function);
            }
            return Ok(value);
        }
        Ok(match Convert::implicit(self.nodes[value].ty, ty)? {
            None => value,
            Some(convert) => self.convert(convert, value, Syntax::Function),
        })
    }

    /// Whether the source can name `value` again where ACCU1 holds it: a
    /// variable or a constant. A computed value stored (`tdv :=
    /// DINT_TO_TOD(ABS(d))`) is named by the variable it was stored into,
    /// the next operation on it is `TOD_TO_DINT(tdv) / 1000` — SCL never
    /// reuses ACCU1 for a second `ABS(d)` (mega upload FC148: `..; M001: T
    /// #TEMP8; L L#1000; /D`, the lift that repeated the ABS recompiled
    /// with a second one).
    fn rereadable(&self, value: ValueId) -> bool {
        matches!(
            self.nodes[value].value,
            Value::Load { .. } | Value::Const(_)
        )
    }

    /// The operand of a codeless conversion ACCU1 holds, when the narrowing
    /// `ty` is that operand's own type ([`Machine::narrowed`]).
    pub(super) fn codeless_store(&self, value: ValueId, ty: Ty) -> Option<ValueId> {
        let Value::Convert {
            convert,
            of,
            syntax: syntax @ (Syntax::Function | Syntax::Held),
        } = self.nodes[value].value
        else {
            return None;
        };
        // A conversion whose range check is in the code is the source's,
        // also where the operation takes it back to the argument's type:
        // `TOD_TO_DINT(DINT_TO_TOD(INT_TO_DINT(ki))) - kd` under
        // Scl_SetOKFlag is `L #ki; ITD; <the day's check>; ..; L #kd; -D`,
        // which without the round trip has no check (the pairwise fuzzer,
        // fz1126s1641 FC20259, FC20916 against their recompile). One a store
        // left in ACCU1 is still the store's.
        if syntax == Syntax::Function
            && self.checked.contains(&value)
            && !self.stored.contains(&value)
        {
            return None;
        }
        if syntax == Syntax::Held && !self.rereadable(of) {
            return None;
        }
        (!self.unoptimized
            && convert.codeless()
            && self.nodes[value].ty == convert.to()
            && self.nodes[of].ty == ty
            && self.nodes[of].ty != self.nodes[value].ty)
            .then_some(of)
    }

    /// The value a conversion without code of `value` converted, when `ty`
    /// is that value's type: ACCU1 holds it unchanged, and SCL reuses it
    /// for the variable it came from. `w := INT_TO_WORD(n); x :=
    /// a[n].r` is `L #n; T #w; SAVE; ITD; ..` with the index taken from
    /// ACCU1, where `a[WORD_TO_INT(w)]` copies the flag once more (oracle
    /// lift610 FC13864, FC13863). A narrowing keeps the whole value in
    /// ACCU1 too, `n := DINT_TO_INT(d); d := (k + d) - ..` is `L #d; T #n;
    /// L #k; +D` (the pairwise fuzzer, seed 47's FB20037).
    pub(super) fn unconverted(&self, value: ValueId, ty: Ty) -> Option<ValueId> {
        // A conversion the code staged stays: `T LW 26; L LW 26; T LW 26`
        // is `WORD_TO_INT(INT_TO_WORD(av[ki]))` (oracle lift662 FC14171).
        let Value::Convert {
            convert,
            of,
            syntax: Syntax::Held,
        } = self.nodes[value].value
        else {
            return None;
        };
        let from = self.nodes[of].ty;
        let (Some(wide), Some(narrow)) = (from.width(), self.nodes[value].ty.width()) else {
            return None;
        };
        (from == ty
            && self.rereadable(of)
            && wide >= narrow
            && Convert::implicit(from, self.nodes[value].ty) == Ok(Some(convert)))
        .then_some(of)
    }

    /// The conversions without code that take `value` where a `to` goes
    /// and no one function does ([`Convert::composed`]), starting from
    /// INT_TO_BYTE's mask read as INT_TO_CHAR's: `CHAR_TO_INT(INT_TO_CHAR(n))`
    /// is `L #n; AW W#16#FF; T #k` (the pairwise fuzzer, seed 63's FC20170).
    pub(super) fn composed(&self, value: ValueId, to: Ty) -> Option<Composed> {
        let from = self.nodes[value].ty;
        if let Some(converts) = Convert::composed(from, to) {
            return Some(Composed {
                start: None,
                converts: converts.to_vec(),
            });
        }
        let start @ Value::Convert { .. } = self.retype(value, Ty::Char)? else {
            return None;
        };
        if to == Ty::Char || Convert::implicit(from, to).is_ok() {
            return None;
        }
        let converts = match Convert::implicit(Ty::Char, to) {
            Ok(Some(convert)) => vec![convert],
            _ => Convert::composed(Ty::Char, to)?.to_vec(),
        };
        Some(Composed {
            start: Some(start),
            converts,
        })
    }

    /// `value` as a value of `target` with the same bits in ACCU1, which
    /// then holds the variable stored: `c := INT_TO_CHAR(n); IF c = 'a'` is
    /// `L #n; AW W#16#FF; T #c; L B#16#61; ==I`, BYTE_TO_CHAR `L #b; AD
    /// DW#16#FF; T #e; L B#16#62; ==I` (oracle lift89 FB 2910).
    pub(super) fn same_bits(&self, value: ValueId, target: Ty) -> Option<Value> {
        if let Some(retyped) = self.retype(value, target) {
            return Some(retyped);
        }
        match Convert::implicit(self.nodes[value].ty, target) {
            Ok(Some(convert @ Convert::ByteToChar)) => Some(Value::Convert {
                convert,
                of: value,
                syntax: Syntax::Function,
            }),
            _ => None,
        }
    }

    /// Whether `value` is a CHAR a conversion made, not a CHAR variable:
    /// ACCU1 holds it stored as a BYTE, `AW W#16#FF; ..; T #sxb; SAVE; T
    /// #oxb` for `sxb := CHAR_TO_BYTE(INT_TO_CHAR(i)); oxb := sxb` (oracle
    /// lift678 FB14776), where a variable stays a CHAR (lift88h FB 2894).
    pub(super) fn converted_char(&self, value: ValueId) -> bool {
        self.nodes[value].ty == Ty::Char && matches!(self.nodes[value].value, Value::Convert { .. })
    }
    /// `value` through the conversions without code to the bit string of
    /// its width and back, the function the code shows only by its order
    /// ([`Machine::function_first`]): `DWORD_TO_DINT(DINT_TO_DWORD(x))`,
    /// `WORD_TO_INT(INT_TO_WORD(x))`, `DWORD_TO_REAL(REAL_TO_DWORD(x))`.
    /// A TIME has no bit string of its own and goes through the DINT,
    /// `DINT_TO_TIME(TIME_TO_DINT(t)) <= DINT_TO_TIME(ROUND(r))` is `L #t;
    /// L #r; RND; TAK; TAK; <=D` with Scl_CreateDebugInfo (the pairwise
    /// fuzzer, fz1125s1601 FB20450, recompiled equal as `TIME_TO_DINT(t) <=
    /// ROUND(r)` in a round before the right operand's argument was read).
    pub(super) fn round_trip(&mut self, value: ValueId) -> ValueId {
        let (there, back) = match self.nodes[value].ty {
            Ty::Time(Temporal::Time) => (Convert::TimeToDInt, Convert::DIntToTime),
            Ty::Num(Num::DInt) => (Convert::DIntToDWord, Convert::DWordToDInt),
            Ty::Num(Num::Int) => (Convert::IntToWord, Convert::WordToInt),
            Ty::Num(Num::Real) => (Convert::RealToDWord, Convert::DWordToReal),
            _ => return value,
        };
        let there = self.convert(there, value, Syntax::Function);
        self.convert(back, there, Syntax::Function)
    }

    /// The INT the compiler widened itself for `time * n` or `time / n`:
    /// its `ITD` runs after the TIME is loaded, `L #ta; L #n; ITD; *D` and
    /// `L #n; L 1; +I; L #ta; TAK; ITD; TAK; *D` for `ta * (n + 1)`, while
    /// `ta / INT_TO_DINT(n)` is `L #n; ITD; L #ta; TAK; /D` (oracle lift85
    /// FC 2860, lift89 FC 2900, 2901, 2904). Ids grow as the code runs; a
    /// spilled TIME was loaded again later, and a widened value a variable
    /// holds is that variable (FC 2906).
    /// `value` as the TIME a conversion without code made of it where it
    /// is added to or subtracted from a TIME, which SCL does only with a
    /// TIME: the conversion recasting it ([`FlagHint::Recast`]) was
    /// DINT_TO_TIME, not the one its type goes through, `L #rec.d; T LD
    /// 48; CLR; A L 36.1; SAVE; L LD 40; L LD 48; -D` for `(t - T#2M) -
    /// DINT_TO_TIME(rec.d)` (the pairwise fuzzer, seed 65's FB20226). A
    /// plain DINT is TIME_TO_DINT's sum, `TIME_TO_DINT(ta) + k` (oracle
    /// lift85 FC 2863).
    ///
    /// [`FlagHint::Recast`]: crate::checks::FlagHint::Recast
    pub(super) fn recast_time(&mut self, value: ValueId, other: ValueId) -> ValueId {
        let time = Ty::Time(Temporal::Time);
        if self.nodes[other].ty != time {
            return value;
        }
        // A variable held as its conversion is that variable (`transfer`).
        let Value::Convert {
            convert,
            of,
            syntax: Syntax::Function | Syntax::Implicit,
        } = self.nodes[value].value
        else {
            return value;
        };
        let from = self.nodes[of].ty;
        match (
            Convert::implicit(from, convert.to()),
            Convert::implicit(from, time),
        ) {
            (Ok(Some(codeless)), Ok(Some(to_time))) if codeless == convert => {
                self.convert(to_time, of, Syntax::Function)
            }
            _ => value,
        }
    }
}

/// `convert` of `expr`. A difference of a variable with itself the code
/// computes is of two conversions: SCL folds `d - d` and `t - t` of a
/// plain variable to `L L#0`, `L T#0MS` without Scl_CreateDebugInfo
/// (oracle lift555, lift691 FC15185, FC15193), but computes
/// `DINT_TO_TIME(d) - DINT_TO_TIME(d)` and `TIME_TO_DINT(t) -
/// TIME_TO_DINT(t)`, `L #d; L #d; -D`, either way (lift691 FC15181,
/// FC15189; the pairwise fuzzer, seed 143's FC20337), the same code as
/// the option's `d - d`. Unoptimized code stages the conversion of the
/// difference, `-D; T LD 2; L LD 2; T #kt` for `DINT_TO_TIME(kd - kd)`
/// with the option (lift691 FC15186), and each conversion's operand
/// either way ([`Machine::staged_operands`]).
fn converted_operands(convert: Convert, expr: Expr) -> Expr {
    let call = |expr| Expr::Call {
        name: convert.function(),
        args: vec![expr],
    };
    match expr {
        Expr::Binary {
            op: crate::BinOp::Sub,
            left,
            right,
        } if matches!(convert, Convert::DIntToTime | Convert::TimeToDInt)
            && left == right
            && matches!(*left, Expr::Var(_)) =>
        {
            Expr::Binary {
                op: crate::BinOp::Sub,
                left: Box::new(call(*left)),
                right: Box::new(call(*right)),
            }
        }
        expr => call(expr),
    }
}
