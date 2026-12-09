//! Arithmetic on the accumulators: which of two operands the source wrote
//! first ([`Machine::source_order`]), the conversions without code a DINT
//! pair and a TIME's factor take ([`Machine::both_arguments`]), a TIME's
//! argument in a product or a quotient and a day's own template
//! ([`Machine::day_arith`]). `math.rs` prints the REAL functions the same
//! instructions build.

use super::{Machine, State, Syntax, Value, ValueId, recover::arith_bin_op};
use crate::{
    error::Reason,
    machine::{Arith, Convert, Literal, MathFn, Num, Temporal, Ty},
};

impl Machine<'_> {
    /// SQR of the value in both accumulators: loaded twice, `L #a; L #a`,
    /// or pushed, `L #a; PUSH` (oracle lift146 FB 3588).
    pub(super) fn square(&mut self, state: &mut State) -> Result<(), Reason> {
        let ty = Ty::Num(Num::Real);
        let left = self.checked_operand(state.accu2, ty)?;
        let right = self.checked_operand(state.accu1, ty)?;
        // The flag's copy proved SQR: the operands are one value, pushed
        // or loaded twice, never two different ones.
        let same = |a: ValueId, b: ValueId| self.same_value(a, b);
        // A copy after the store is also the next statement's folded
        // conversion, `*R; JO c; JU b; c: CLR; = L 24.1; b: T #r; CLR; A
        // L 24.1; SAVE; SAVE; L 1.000000e+00` for `r := q * x; r :=
        // SQRT(INT_TO_REAL(1))` (oracle lift505 FC11748), as SQRT's own
        // is, `b: T #r; CLR; A L 0.1; SAVE` (lift140 FC 3529): two
        // values make it a product.
        if left != right && !same(left, right) {
            return self.arith(state, Arith::Mul, Num::Real);
        }
        let of = self.narrowed(left, ty)?;
        let func = MathFn::Sqr;
        let en = state
            .en
            .as_ref()
            .filter(|g| g.inside)
            .map(|g| g.cond.clone());
        state.accu1 = Some(self.value(Value::Math { func, of, en }, ty));
        Ok(())
    }

    fn same_value(&self, a: ValueId, b: ValueId) -> bool {
        self.nodes[a].value == self.nodes[b].value && self.nodes[a].ty == self.nodes[b].ty
    }

    pub(super) fn arith(&mut self, state: &mut State, op: Arith, num: Num) -> Result<(), Reason> {
        // A product under an EN is SQR: SCL's `*` has none. Without the
        // flag's copy (Scl_SetOKFlag off) nothing else tells it from the
        // product, so another product here is refused (oracle lcall1204
        // FB31003: `L #r; PUSH; *R` under `JCN`).
        if op == Arith::Mul && num == Num::Real && self.enable(state).is_some() {
            let left = state.accu2.ok_or(Reason::UnknownState)?;
            let right = state.accu1.ok_or(Reason::UnknownState)?;
            if !self.same_value(left, right) {
                return Err(Reason::EnoSaved);
            }
            return self.square(state);
        }
        let ty = Ty::Num(num);
        let left = state.accu2.ok_or(Reason::UnknownState)?;
        let right = state.accu1.ok_or(Reason::UnknownState)?;
        let (left, right) = self.both_arguments(state, op, num, left, right);
        let left = self.staged_factor(state, op, num, left, right);
        let (mut left, right) = if matches!(op, Arith::Add | Arith::Mul) {
            self.source_order(state, left, right)
        } else {
            (left, right)
        };
        if let Some(of) = self.widened_spill(state, left) {
            left = self.convert(Convert::IntToDInt, of, Syntax::Implicit);
        }
        let argument = self.time_factor(state, op, left, right);
        let (left, right) = match (op, self.nodes[left].ty, self.nodes[right].ty) {
            (Arith::Mul, Ty::Num(_), Ty::Time(_)) if !argument => (right, left),
            _ => (left, right),
        };
        let (left, right) = if matches!(op, Arith::Add | Arith::Sub) {
            let left = self.recast_time(left, right);
            let right = self.recast_time(right, left);
            (
                self.timed_first(state, left, right),
                self.timed_first(state, right, left),
            )
        } else {
            (left, right)
        };
        self.unstaged(state, left, ty)?;
        self.unstaged(state, right, ty)?;
        if let Some(time) = Ty::time_arith(op, num, self.nodes[left].ty, self.nodes[right].ty)
            && !argument
        {
            let right = self.implicitly_widened(state, left, right);
            state.accu1 = Some(self.value(Value::Arith { op, left, right }, time));
            return Ok(());
        }
        self.checked_operand(Some(left), ty)?;
        self.checked_operand(Some(right), ty)?;
        let left = self.narrowed(left, ty)?;
        let right = self.narrowed(right, ty)?;
        // Only the left operand: a function on the right is loaded last as
        // well, `L #d; L #d; *D; L #a; ITD; +D` for `d * d +
        // INT_TO_DINT(a)` (lift139 FC3518, lift601 FB13756), the code an
        // implicit `+ a` gives, so the source's function stays.
        let left = self.widened_last(state, left, right);
        let left = match op {
            Arith::Add | Arith::Sub | Arith::Mul if self.function_first(state, left, right) => {
                self.round_trip(left)
            }
            _ => left,
        };
        let right = match op {
            Arith::Add | Arith::Sub | Arith::Mul if self.function_last(state, left, right) => {
                self.round_trip(right)
            }
            _ => right,
        };
        self.mark_reused_in_chain(arith_bin_op(op), left, right);
        state.accu1 = Some(self.value(Value::Arith { op, left, right }, ty));
        Ok(())
    }

    /// Whether a TIME beside a number is the multiplication's or division's
    /// own function argument (TIME_TO_DINT) rather than the operation's
    /// left operand, or a factor SCL would not multiply.
    ///
    /// SCL multiplies only a TIME by a number, `d * ta` does not compile
    /// (oracle lift90 FC 2920..2924): `d := INT_TO_DINT(n); r := ta * d`
    /// is `L #n; ITD; T #d; L #ta; *D` (lift89 FC 2906).
    /// A DINT constant in INT's range next to a TIME is no TIME's
    /// factor: SCL reads `t * 2000` as INT, `L 2000; ITD`; `L #yt; L
    /// L#2000; *D` is `TIME_TO_DINT(T#2S) * TIME_TO_DINT(yt)` folded
    /// (the family matrix, mx1118b FC22169).
    /// A folded function of a constant is the constant under an
    /// explicit conversion, `d := TIME_TO_DINT(t) / ROUND(1.5)` is `L
    /// #t; SAVE; SAVE; L L#2; /D` for `IntToDInt(2)` where the TIME's
    /// own conversion is the copy before it (oracle pr1123f FC23147;
    /// FC23148 without the fold is the same statement). It is no
    /// dividend's divisor only where the TIME is the code's own
    /// product: `scaled := dur * k / 2` is `.. *D; .. /D` on the TIME
    /// the multiplication left, and the 2 divides that (probe FC2893).
    fn time_factor(&self, state: &State, op: Arith, left: ValueId, right: ValueId) -> bool {
        let short = |value: ValueId| match self.nodes[value].value {
            Value::Const(Literal::DInt(constant)) => i16::try_from(constant).is_ok(),
            // Only a function's own widening of a folded constant is that
            // constant; the implicit `L 2; ITD` of a literal beside a TIME is
            // the INT factor `t / 2` (oracle megaupl2 FC250, FC251, `t DIV 2`
            // and `t * 3`; probe FC2893), where `L L#2` is a DINT.
            Value::Convert {
                convert: Convert::IntToDInt,
                of,
                syntax: Syntax::Function,
            } => matches!(self.nodes[of].value, Value::Const(Literal::Int(_))),
            _ => false,
        };
        let time = Ty::Time(Temporal::Time);
        match (op, self.nodes[left].ty, self.nodes[right].ty) {
            (Arith::Mul, l, _) if l == time => {
                self.time_argument(state, left, right) || short(right)
            }
            (Arith::Mul, _, r) if r == time => {
                self.time_argument(state, right, left) || short(left)
            }
            (Arith::Div, l, _) if l == time => {
                // A DINT constant divides the TIME's DINT, the computed
                // one too (megaupl2 FB73 `(a + b) * k DIV 2` as DINTs is
                // `*D; L L#2; /D`); the INT literal of `dur * k / 2` is
                // `L 2; ITD` (probe FC2893) and a folded function's
                // constant divides the copy's DINT (pr1123f FC23147).
                self.time_argument(state, left, right) || short(right)
            }
            _ => false,
        }
    }

    /// Two DINTs added or subtracted where Scl_CreateDebugInfo marks the
    /// right one a conversion's argument ([`Step::Argument`]): both are
    /// DINT_TO_TIME's, the one conversion without code to a type SCL adds,
    /// `DINT_TO_TIME(x) - DINT_TO_TIME(y)` is `L #x; L #y; TAK; TAK; -D`
    /// (the family matrix, mx1118b FC22140). Unoptimized code stages each
    /// function's argument, `L #ka; T LD 2; L #kb; T LD 6; L LD 2; L LD 6;
    /// -D`, and so TIME_TO_DINT's of two TIMEs (oracle lift694
    /// FC15332-FC15349; the pairwise fuzzer, seed 183's FC20042).
    pub(super) fn both_arguments(
        &mut self,
        state: &State,
        op: Arith,
        num: Num,
        left: ValueId,
        right: ValueId,
    ) -> (ValueId, ValueId) {
        let dint = Ty::Num(Num::DInt);
        let time = Ty::Time(Temporal::Time);
        // `DINT_TO_INT(x) - DINT_TO_INT(y)` is `.. TAK; TAK; -I` (mx1118b
        // FC22254): the operation's INT is the conversion already.
        if !matches!(op, Arith::Add | Arith::Sub) || num != Num::DInt {
            return (left, right);
        }
        let staged = |value: ValueId| {
            self.unoptimized
                && self
                    .stagings(state, value)
                    .is_some_and(|times| times % 2 == 1)
        };
        let (recast_left, recast) = self.recast_beside(&staged, left, right);
        let right = recast.unwrap_or(right);
        let left = recast_left.unwrap_or(left);
        // A copy of the OK flag after each operand's load is a conversion
        // of each, guessed DINT_TO_DWORD, where SCL adds no DWORDs: `L
        // #kda; SAVE; L #kdb; SAVE; +D` is `DINT_TO_TIME(kda) +
        // DINT_TO_TIME(kdb)`, with Scl_CreateDebugInfo or without, where
        // `DINT_TO_TIME(kda + kdb)` copies after `+D` (oracle lift697
        // FC15521-FC15530; the pairwise fuzzer, seed 222's FC20309).
        let recast_of = |value: ValueId| match self.nodes[value].value {
            Value::Convert {
                convert: Convert::DIntToDWord,
                of,
                syntax: Syntax::Function,
            } if self.nodes[of].ty == dint => Some(of),
            _ => None,
        };
        if let (Some(of_left), Some(of_right)) = (recast_of(left), recast_of(right)) {
            // A sum reloads the left one's spill, the copy's value, into
            // ACCU1, `*D; ..; CLR; A L 34.1; SAVE; L LD 36; +D` (oracle
            // cdur1125a FB31178).
            let swapped = op == Arith::Add && self.source_order(state, left, right).0 == right;
            let (left, right) = if swapped {
                (of_right, of_left)
            } else {
                (of_left, of_right)
            };
            return (
                self.convert(Convert::DIntToTime, left, Syntax::Function),
                self.convert(Convert::DIntToTime, right, Syntax::Function),
            );
        }
        if let Some((held, call)) = self.held_beside_call(state, left, right) {
            // a TIME the flag's copies made a round trip already is one
            let held = match self.nodes[held].value {
                _ if self.nodes[held].ty != time => {
                    self.convert(Convert::DIntToTime, held, Syntax::Function)
                }
                Value::Convert { .. } => held,
                _ => self.round_trip(held),
            };
            return (
                held,
                self.convert(Convert::DIntToTime, call, Syntax::Function),
            );
        }
        // Optimized code spills a variable only as a function's result:
        // the left one before a composite right is DINT_TO_TIME's, `L #ka;
        // L #ka; TAK; T LD 2; TAK; L #kb; +D; L LD 2; TAK; -D`, where `ka -
        // (ka + kb)` spills nothing (oracle lift694 FC15346, FC15347).
        // A sum reloads the spill into ACCU1 without TAK, and ROUND or TRUNC
        // is as composite: `L #a; L #r; TRUNC; TAK; T LD 22; TAK; L LD 22;
        // +D` for `DINT_TO_TIME(a) + DINT_TO_TIME(TRUNC(r))`, `.. L L#70000;
        // *D; L LD 22; +D` for a product, where `a + TRUNC(r)` is `L #r;
        // TRUNC; L #a; +D` (oracle cdur1125a FB31018, FC31162, FB31197 and
        // the same lifted without the conversions, recompiled in cdur1125a_r).
        // A constant the compiler folded has no code: `L #a; L L#70000;
        // +D` for `a + ROUND(70000.0)` (oracle lift739 FC16647, FC16648).
        let composite = |value: ValueId| {
            matches!(
                self.nodes[value].value,
                Value::Arith { .. }
                    | Value::Convert {
                        convert: Convert::Round | Convert::Trunc,
                        ..
                    }
            ) && self.reads_any(value)
        };
        // A variable loaded before the composite one's code, held in ACCU2
        // as well: `L #a; L #r; TRUNC; +D` (FB31018). Not one a store left
        // in ACCU1, which any statement after it reuses first: `L #a; T #a;
        // L #r; RND; +D` for `a := a; d := a + ROUND(r)` (the pairwise
        // fuzzer, seed 1351's FC20940).
        // An element read at a variable index computes its address first and
        // holds the left variable in a cell, `L #a; L #slot_in; ITD; TAK; T
        // LD 2; TAK; ..; LAR1; OPN DB 39400; L DBD [AR1,P#0.0]; L LD 2; +D`:
        // `DINT_TO_TIME(a) + DINT_TO_TIME(DB39400.arr[slot_in])`, where the
        // sum `a + arr[slot_in]` the lifter would write has no such cell
        // (oracle lstg1204 FC39432-FC39443, VM round lsg1204a LOCDATALEN 6 ->
        // 2).
        let element = |value: ValueId| matches!(self.nodes[value].value, Value::Element { .. });
        let held = |value: ValueId, other: ValueId| {
            matches!(self.nodes[value].value, Value::Load { .. })
                && !self.stored.contains(&value)
                && (composite(other)
                    && (self.stagings(state, value).is_some_and(|times| times > 0)
                        || value < self.origin(other))
                    // not the loop's `L #i; ITD; L L#32; *D; L #sum; T LD 8;
                    // TAK; ..`, which loads the left variable after the index
                    // (oracle lift130 FB3456)
                    || element(other)
                        && self.index_origin(other).is_some_and(|index| value < index)
                        && self.stagings(state, value).is_some_and(|times| times > 0))
        };
        // An operand Scl_SetOKFlag's copy recast is that DINT as well: ROUND
        // copies once for itself and once for the conversion, `TRUNC; ..;
        // CLR; A L 26.1; SAVE; SAVE; L LD 28; +D` (oracle cdur1125a FC31071).
        let bare = |value: ValueId| recast_of(value).unwrap_or(value);
        let (bare_left, bare_right) = (bare(left), bare(right));
        let dints = self.nodes[bare_left].ty == dint && self.nodes[bare_right].ty == dint;
        let order = if op == Arith::Add && held(bare_right, bare_left) {
            Some((bare_right, bare_left))
        } else if held(bare_left, bare_right) {
            Some((bare_left, bare_right))
        } else {
            None
        };
        if !self.unoptimized
            && dints
            && let Some((first, second)) = order
        {
            return (
                self.convert(Convert::DIntToTime, first, Syntax::Function),
                self.convert(Convert::DIntToTime, second, Syntax::Function),
            );
        }
        let both = |ty: Ty| self.nodes[left].ty == ty && self.nodes[right].ty == ty;
        let convert = if both(dint)
            && (self.arguments.contains(&(left, right))
                || (staged(left) || recast_left.is_some()) && (staged(right) || recast.is_some()))
        {
            Convert::DIntToTime
        } else if both(time) && staged(left) && staged(right) {
            Convert::TimeToDInt
        } else {
            return (left, right);
        };
        (
            self.convert(convert, left, Syntax::Function),
            self.convert(convert, right, Syntax::Function),
        )
    }

    /// Whether `value` reads anything but literals, so that the code
    /// computes it.
    fn reads_any(&self, value: ValueId) -> bool {
        match self.nodes[value].value {
            Value::Const(_) => false,
            Value::Arith { left, right, .. } => self.reads_any(left) || self.reads_any(right),
            Value::Convert { of, .. } => self.reads_any(of),
            _ => true,
        }
    }

    /// A DINT held across a call and loaded back after the function's
    /// result, the two the operands of a sum or difference: optimized code
    /// evaluates DINT_TO_TIME's arguments in the source's order, the left
    /// one first and held, and loads the right one's result first, `L
    /// #ka; L #kb; T LD 2; TAK; T LD 6; TAK; UC FC 4; L LD 10; L LD 6;
    /// TAK; -D` for `DINT_TO_TIME(ka) - DINT_TO_TIME(FC4(a := kb))`, `..;
    /// L LD 10; L LD 6; +D` for the sum and a composite left one alike,
    /// where `ka - FC4(a := kb)` calls first and loads `ka` after, `UC FC
    /// 4; L #ka; L LD 6; -D`, and `(ka / kb) + FC4(..)` loads the held
    /// one first, `L LD 2; L LD 6; +D` (oracle cdur1125a FC31007, FB31004,
    /// FC31012, FB31017 and the same lifted without the conversions,
    /// recompiled in cdur1125a_r). With Scl_SetOKFlag the result's copy
    /// right after its load, guessed DINT_TO_DWORD, says the conversion
    /// itself, `L LD 30; A L 24.1; SAVE; L LD 26; +D` (FC31001, FB31028),
    /// beside a spill no other type than TIME's DINT_TO_TIME adds to. The
    /// held one is the left operand. A TIME held is TIME_TO_DINT's argument
    /// gone there and back, `L #kt; L #ky; T LD 32; TAK; T LD 36; TAK; UC
    /// ..; L LD 40; L LD 36; +D` for `TIME_TO_DINT(DINT_TO_TIME(
    /// TIME_TO_DINT(kt)) + DINT_TO_TIME(FC(a := ky)))`, where
    /// `TIME_TO_DINT(kt) + FC(a := ky)` reloads the spill first, `L LD 36; L
    /// LD 40; +D` (oracle ord1126a FC27440-FC27447).
    fn held_beside_call(
        &self,
        state: &State,
        left: ValueId,
        right: ValueId,
    ) -> Option<(ValueId, ValueId)> {
        let dint = Ty::Num(Num::DInt);
        let time = Ty::Time(Temporal::Time);
        let call = |value: ValueId| matches!(self.nodes[value].value, Value::Call(_));
        // The call's value under its copy's guessed conversion.
        let copied_call = |value: ValueId| match self.nodes[value].value {
            Value::Convert {
                convert: Convert::DIntToDWord,
                of,
                syntax: Syntax::Function,
            } if call(of) => Some(of),
            _ => None,
        };
        let held_after = |held: ValueId, value: ValueId| {
            if call(held) || ![dint, time].contains(&self.nodes[held].ty) {
                return None;
            }
            if call(value) && self.reloaded_after.contains(&(held, value)) {
                return Some(value);
            }
            copied_call(value).filter(|&of| self.nodes[of].ty == dint && self.spilled(state, held))
        };
        if self.unoptimized {
            None
        } else if let Some(call) = held_after(left, right) {
            Some((left, call))
        } else {
            held_after(right, left).map(|call| (right, call))
        }
    }

    /// A composite operand staged once more for the conversion is guessed
    /// a DINT_TO_DWORD ([`Step::Recast`]), no operand of a DINT operation:
    /// beside a staged argument it is the other DINT_TO_TIME's, `L #ka; T
    /// LD 2; L #ka; L #kb; +D; T LD 6; L LD 6; T LD 6; L LD 2; L LD 6; -D`
    /// for `DINT_TO_TIME(ka) - DINT_TO_TIME(ka + kb)` (oracle lift694
    /// FC15348, FC15349). So on the left, `L #ixd; L #iyd; +D; T LD 16; L
    /// LD 16; T LD 16; L #izd; T LD 20; L LD 16; L LD 20; +D` for
    /// `DINT_TO_TIME(ixd + iyd) + DINT_TO_TIME(izd)` (oracle lift678
    /// FC14792, FC14794). The value a recast replaces is what the operand
    /// was guessed to convert.
    fn recast_beside(
        &self,
        staged: &impl Fn(ValueId) -> bool,
        left: ValueId,
        right: ValueId,
    ) -> (Option<ValueId>, Option<ValueId>) {
        let dint = Ty::Num(Num::DInt);
        let beside = |value: ValueId, other: ValueId| match self.nodes[value].value {
            Value::Convert {
                convert: Convert::DIntToDWord,
                of,
                syntax: Syntax::Function,
            } if self.nodes[other].ty == dint && staged(value) && staged(other) => Some(of),
            _ => None,
        };
        (beside(left, right), beside(right, left))
    }

    /// TIME_OF_DAY plus or minus a TIME: the TOD in ACCU2, the TIME in
    /// ACCU1 (oracle lift86 FC 2866). Both operands the source writes as a
    /// codeless conversion — `DINT_TO_TOD(ixd) + ixt`, `DINT_TO_TOD(ixd)`
    /// and the TIME being plain DINT bits — load as the DINT they are, and
    /// the template is chosen by nothing but a TIME_OF_DAY beside a TIME,
    /// so the pair is read as the conversions the source wrote (oracle
    /// lift678 FC14812, FC14814, FC14815).
    pub(super) fn day_arith(&mut self, state: &mut State, op: Arith) -> Result<(), Reason> {
        let left = state.accu2.ok_or(Reason::UnknownState)?;
        let right = state.accu1.ok_or(Reason::UnknownState)?;
        let tod = Ty::Time(Temporal::TimeOfDay);
        // A DINT there is the codeless conversion the source wrote
        // around it, `DINT_TO_TOD(ixd) + ixt` is the template's own
        // `+D; ..; MOD; ..; +D` on the plain variable (oracle lift678
        // FC14812, FC14814, FC14815) — the template is chosen by nothing
        // but a TIME_OF_DAY plus a TIME.
        let time = Ty::Time(Temporal::Time);
        let dint = Ty::Num(Num::DInt);
        // Both DINTs alike, `L #a; L #b; +D; L DW#16#5265C00; MOD; ..` for
        // `DINT_TO_TOD(a) + DINT_TO_TIME(b)`; with Scl_SetOKFlag the TIME's
        // copy, guessed DINT_TO_DWORD, is DINT_TO_TIME's, `L #b; SAVE; +D;
        // JO ..; L DW#16#5265C00; MOD` (oracle cdur1125a FC31214, FB31217).
        let bare = |value: ValueId| match self.nodes[value].value {
            Value::Convert {
                convert: Convert::DIntToDWord,
                of,
                syntax: Syntax::Function,
            } if self.nodes[of].ty == dint => of,
            _ => value,
        };
        let (left, right) = (bare(left), bare(right));
        // A sum's TIME_OF_DAY is evaluated first, its spill reloaded into
        // ACCU1 without TAK: `L #a; L L#70000; TAK; T LD 44; TAK; L #m; /D;
        // L LD 44; +D` for `DINT_TO_TOD(a) + DINT_TO_TIME(70000 / m)`
        // (oracle cdur1125a FC31214).
        // The same where Scl_SetOKFlag's range check made the reload a
        // TIME_OF_DAY already, `L #a; PUSH; AD DW#16#80000000; ..; L
        // DW#16#5265BFF; <=D; ..; L #b; TAK; T LD 46; TAK; L L#5; *D; ..; L
        // LD 46; +D` (FC31220).
        let unordered = self.nodes[right].ty == tod || self.nodes[left].ty == time;
        let (left, right) = if op == Arith::Add
            && (unordered || (self.nodes[left].ty == dint && self.nodes[right].ty == dint))
        {
            self.source_order(state, left, right)
        } else {
            (left, right)
        };
        let left = if self.nodes[left].ty == dint
            && matches!(self.nodes[right].ty, t if t == time || t == dint)
        {
            self.convert(Convert::DIntToTod, left, Syntax::Function)
        } else if self.nodes[left].ty == time && self.nodes[right].ty == time {
            // A TIME as the TIME_OF_DAY is the same bits through a DINT,
            // `DINT_TO_TOD(TIME_TO_DINT(t)) + t` is `L #t; L #t; +D; L
            // DW#16#5265C00; MOD` (the pairwise fuzzer, fz1126s1641
            // FC21071), the one way from TIME to TIME_OF_DAY without code.
            let through = self.convert(Convert::TimeToDInt, left, Syntax::Function);
            self.convert(Convert::DIntToTod, through, Syntax::Function)
        } else {
            left
        };
        let right = if self.nodes[right].ty == Ty::Num(Num::DInt) && self.nodes[left].ty == tod {
            self.convert(Convert::DIntToTime, right, Syntax::Function)
        } else {
            right
        };
        if self.nodes[left].ty != tod || self.nodes[right].ty != Ty::Time(Temporal::Time) {
            return Err(Reason::Mixed);
        }
        state.accu1 = Some(self.value(Value::Arith { op, left, right }, tod));
        // The template's own `L DW#16#5265C00` overwrite ACCU2, with the
        // sum or the remainder by the path taken.
        state.accu2 = None;
        Ok(())
    }

    /// DATE minus DATE, a TIME ([`Step::DateSub`]): a DINT operand is
    /// DINT_TO_DATE's, which has no code without Scl_SetOKFlag (oracle
    /// cdur1125a FC31066). A DATE is a word: a left one held across the
    /// right one's code is spilled with `T LW 36`, as a DINT_TO_INT is
    /// (FB31021, FC31082), and Scl_SetOKFlag checks DINT_TO_DATE's range
    /// with DINT_TO_WORD's mask, `PUSH; AD DW#16#FFFF0000; TAK; JZ b`
    /// (FB31013): either narrowing of a DINT is DINT_TO_DATE's there.
    pub(super) fn date_sub(&mut self, state: &mut State) -> Result<(), Reason> {
        let left = state.accu2.ok_or(Reason::UnknownState)?;
        let right = state.accu1.ok_or(Reason::UnknownState)?;
        let left = self.as_date(left)?;
        let right = self.as_date(right)?;
        let op = Arith::Sub;
        state.accu1 = Some(self.value(Value::Arith { op, left, right }, Ty::Time(Temporal::Time)));
        // ACCU2 holds the days the template's constant pushed there.
        state.accu2 = None;
        Ok(())
    }

    /// A computed DINT's range check copies the flag once, after the mask,
    /// `+D; JO ..; PUSH; AD DW#16#FFFF0000; ..; CLR; A L 22.1; SAVE`, which
    /// the copies' pass reads as DINT_TO_DWORD's, masked to a word or not
    /// (oracle cdur1125a FC31107, FB31070, FC31059): DINT_TO_DATE's there.
    fn as_date(&mut self, value: ValueId) -> Result<ValueId, Reason> {
        let dint = Ty::Num(Num::DInt);
        let mut of = value;
        while let Value::Convert {
            convert:
                Convert::DIntToInt | Convert::DIntToWord | Convert::DIntToDWord | Convert::DWordToWord,
            of: inner,
            ..
        } = self.nodes[of].value
        {
            of = inner;
        }
        if self.nodes[of].ty != dint && self.nodes[of].ty != Ty::Time(Temporal::Date) {
            return Err(Reason::Mixed);
        }
        match self.nodes[of].ty {
            Ty::Time(Temporal::Date) => Ok(of),
            Ty::Num(Num::DInt) => Ok(self.convert(Convert::DIntToDate, of, Syntax::Function)),
            _ => Err(Reason::Mixed),
        }
    }

    /// The operands of a commutative operation, ACCU2 and ACCU1, in the
    /// source's order. The compiler evaluates the left operand first and
    /// spills it when the right one needs the accumulators, then reloads
    /// the spill into ACCU1 without TAK (oracle lift1 FC 1707: `(a + b) *
    /// (c - a)` is `+D; T LD 2; ... -D; L LD 2; *D`; lift32 FC 2240 `(w AND
    /// v) OR (INT_TO_WORD(n) AND W#16#0F0F)` is `AW; L #n; TAK; T LW 12;
    /// TAK; L W#16#F0F; AW; L LW 12; OW`). The code compiled without
    /// optimisation loads both in the source's order, spilled or not:
    /// `a + b * c` is `L #b; L #c; *I; T LW 10; L #a; L LW 10; +I`, and
    /// `a * b + c` is `*I; T LW 10; L LW 10; L #c; +I` (lift484 FC11260,
    /// FC11262). So it loads an element staged for its conversion after
    /// the variable before it in the source: `wa OR INT_TO_WORD(av[ki])`
    /// is `L LW [AR1,..]; T LW 22; L #wa; L LW 22; OW`, where the swapped
    /// operands load `LW 22` first (oracle lift653 FC1631, FC1632; the
    /// pairwise fuzzer, seed 37's FB20014).
    pub(super) fn source_order(
        &mut self,
        state: &State,
        accu2: ValueId,
        accu1: ValueId,
    ) -> (ValueId, ValueId) {
        // A spill widened as it comes back, to DINT or on to REAL, `L LW 90;
        // ITD; DTR; +R` for `(xint + yint) + zreal * yreal` (the family
        // matrix, mx1118b FC22457).
        // A call staging is no spill: a value the call wrote back is in its
        // scratch cell the call put it in, and reading it is no evaluated
        // operand (`a + f(.., o := b)` is `L #b; L #a; +I; L LW 10`, oracle
        // fz1117s6 FB20040's `DINT_TO_REAL(tmpdires) + DINT_TO_REAL(...)`).
        // Nor is a MAX, MIN, LIMIT or SEL one: its arms store the result and
        // the code reads it where the source has the function, `L #cur; L
        // LD 14; +R` for `cur + SEL(..)` (oracle mega11 FC108).
        let spilled = |value| {
            let choice = |value: ValueId| {
                matches!(
                    self.nodes[value].value,
                    Value::Extreme { .. } | Value::Limit { .. } | Value::Select { .. }
                )
            };
            !choice(value)
                && (self.spilled(state, value)
                    || (!matches!(self.nodes[self.unwidened(value)].value, Value::Out { .. })
                        && self.spilled(state, self.unwidened(value))))
        };
        // A value a store left in ACCU1 is not loaded for this operation, so
        // the code's load order says nothing about where the source has it:
        // ACCU1's operand is then the source's left one, `L #outti12; T
        // #tmpti18; L #indi26; TAK; +D` for `outti12 + DINT_TO_TIME(indi26)`
        // — the `TAK` brings the stored value back (oracle fz1122s1431
        // FB21156) — and `T #tmpti14; L #tmpdires; +D` for
        // `DINT_TO_TIME(tmpdires) + tmpti14` (fz1121s1031 FC20957),
        // `L #inti4; T #outti12; L #tmpdi14; TAK; +D` for `inti4 +
        // DINT_TO_TIME(tmpdi14)` (fz1119n167 FC20497). Only a TIME beside a
        // DINT tells it, the one pair whose conversion without code makes
        // the code's order say nothing: of two operands of one width it is
        // already the source's (`L #inch4; TAK; XOW` for
        // `CHAR_TO_BYTE(inch4) XOR tmpby14`, fz1119n135 FC20119). A
        // literal is no such operand: SCL places it, so the code loads it
        // last and `T #outdi5; L T#0MS; +D` stays `DINT_TO_TIME(outdi5) +
        // T#0MS` (fz1119n679 FB20150), while a constant a variable holds is
        // that variable and swaps as one (`tmpdi14 := DINT#1000; .. L
        // #tmpdi14; TAK; +D`, fz1119n167 FC20497).
        let held = |value: ValueId| self.holder(&state.vars.holders, value).is_some();
        // A literal ACCU2 holds is the source's own constant SCL folded and
        // placed, no operand the order tells anything about.
        let literal =
            |value: ValueId| matches!(self.nodes[value].value, Value::Const(_)) && !held(value);
        let timed = matches!(
            (self.nodes[accu1].ty, self.nodes[accu2].ty),
            (Ty::Time(Temporal::Time), Ty::Num(Num::DInt))
                | (Ty::Num(Num::DInt), Ty::Time(Temporal::Time))
        );
        if timed && held(accu1) != held(accu2) && !literal(accu1) && !literal(accu2) {
            self.restored.insert(accu1);
            (accu1, accu2)
        } else if spilled(accu1) && !spilled(accu2) && !self.unoptimized
            // A literal in ACCU2 is loaded where it is needed, after the call,
            // whatever side it stands on, and SCL loads a right-hand one into
            // ACCU1: `L T#0MS; L LD 34; +D` after `UC FC 20004` is
            // `T#0MS + DINT_TO_TIME(FC20004(..))`, the left one folded from
            // `x MOD x` (fz1126s1681 FC20361, unoptimized).
            || self.called_first(accu2, accu1) && !literal(accu2)
            || self.written_first.contains(&accu1)
            || self.pointed_first(accu2, accu1) && !(self.unoptimized && spilled(accu1))
        {
            (accu1, accu2)
        } else {
            (accu2, accu1)
        }
    }
}
