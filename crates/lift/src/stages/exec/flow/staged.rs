//! The functions without code that SCL writes and no type in the machine
//! code names: unoptimized code stages an operand it converted and reads
//! it right back, and that staging is the only sign the conversion is
//! there. Each site that reads a staged operand names the function it
//! guesses — DINT_TO_TIME where SCL takes only a TIME (`staged_factor`,
//! `both_arguments`), a refusal where the name no type gives
//! ([`Machine::unstaged`]).

use super::{Machine, State, Syntax, Value, ValueId};
use crate::{
    error::Reason,
    machine::{Arith, Convert, Num, Temporal, Ty},
};

impl Machine<'_> {
    /// Whether the TIME `time` multiplied by `other` was the argument of
    /// TIME_TO_DINT: SCL loads a bare operand after a composite one, `xt *
    /// (zd + yd)` is `L #zd; L #yd; +D; L #xt; *D`, but a function's
    /// argument first, spilled while the other is computed,
    /// `TIME_TO_DINT(xt) * (zd + yd)` `L #xt; L #zd; TAK; T LD 90; TAK; L
    /// #yd; +D; L LD 90; *D`; and a spill comes back after it, `(zd + yd) *
    /// TIME_TO_DINT(at[i])` `L LD [AR1,P#72.0]; L LD 90; *D` (the family
    /// matrix, mx1118b FC22165, FC22167). Of two composite operands the
    /// left one is computed first, and only a TIME takes a number, so a
    /// composite number computed before a composite TIME multiplied the
    /// function, `(zd + yd) * TIME_TO_DINT(xt + yt)` `L #zd; L #yd; +D; L
    /// #xt; TAK; T LD 90; TAK; L #yt; +D; L LD 90; *D` (FC22167). A bare
    /// TIME loaded before a composite number it divides or multiplies was
    /// the function's argument too, where without it the number comes
    /// first: `TIME_TO_DINT(kt) / ROUND(kr)` is `L #kt; L #kr; RND; /D`,
    /// `kt / ROUND(kr)` `L #kr; RND; L #kt; TAK; /D` (oracle lift684
    /// FC14980-FC14983; the pairwise fuzzer, seed 106's FC20132).
    pub(super) fn time_argument(&self, state: &State, time: ValueId, other: ValueId) -> bool {
        let spilled = state.scratch.values().any(|spill| spill.value == time);
        let bare = self.leaf(time) || matches!(self.nodes[time].value, Value::Load { .. });
        let composite = |value| self.origin(value) < value;
        let number_first =
            composite(time) && composite(other) && self.origin(other) < self.origin(time);
        // A widened INT is no composite one: `kt / ki` is `L #kt; L #ki;
        // ITD; /D` (lift684 FC14989).
        let time_first = bare && composite(self.unwidened(other)) && time < self.origin(other);
        self.reload_order(time, other) == Some(true)
            || bare && spilled
            || number_first
            || time_first
            // Scl_CreateDebugInfo's `TAK; TAK` before the division ([`Step::Argument`]).
            || self.arguments.contains(&(time, other))
    }

    /// A number operand unoptimized code staged for a function: one
    /// without code between numbers whose name nothing in the code keeps
    /// ([`Reason::StagedConversion`]), where no type SCL takes there names
    /// it as DINT_TO_TIME ([`Machine::staged_factor`],
    /// [`Machine::staged_times`], `both_arguments`). A staged value of
    /// another type is the conversion its type names. Conversions without
    /// code back to the operation's type that a copy of the OK flag put
    /// around a staged value are a guess at the same unnamed functions.
    pub(super) fn unstaged(&self, state: &State, value: ValueId, ty: Ty) -> Result<(), Reason> {
        self.unstaged_past(state, value, ty, 0)
    }

    /// [`Machine::unstaged`] of an operand the operation itself takes
    /// through `taken` conversions without code, each staged once.
    pub(super) fn unstaged_past(
        &self,
        state: &State,
        value: ValueId,
        ty: Ty,
        taken: u8,
    ) -> Result<(), Reason> {
        if !self.unoptimized
            || !matches!(ty, Ty::Num(_))
            || matches!(self.nodes[value].ty, Ty::Time(_))
        {
            return Ok(());
        }
        // How often the code staged `value` and read it right back: each
        // time a function without code took it.
        let staged = |value: ValueId| {
            state
                .scratch
                .values()
                .filter(|spill| spill.value == value && spill.reread)
                .map(|spill| spill.times)
                .max()
        };
        // Two conversions there and back are the same code whichever they
        // are, `TIME_TO_DINT(DINT_TO_TIME(d)) + k` recompiles as
        // `DWORD_TO_DINT(DINT_TO_DWORD(d)) + k` (lift678 FC14804-FC14810):
        // only an odd count leaves a type the code does not name.
        let odd = |times: u8| times % 2 == 1;
        if self.nodes[value].ty == ty {
            // An operand of the operation's own type keeps the conversions
            // the copies of the OK flag name, one each, `WORD_TO_INT(
            // INT_TO_WORD(a / b)) - 1` (lift559 FC13267).
            // An even count is the same code whichever the functions are,
            // but only where the text names them: a value that is no
            // conversion in the tree has none to name, and the code staged
            // it for the pair, `ABS(a)` of `WORD_TO_INT(INT_TO_WORD(
            // ABS(a))) - ABS(b)` is `T LW 42; ..; L LW 42; T LW 42; ..; L
            // LW 42; T LW 42` (fz1126s1681 FB20536, recompiled without them).
            let named = matches!(self.nodes[value].value, Value::Convert { .. });
            let times = self
                .stagings(state, value)
                .and_then(|times| times.checked_sub(taken));
            let unnamed = staged(value).is_some() && times.is_some_and(odd)
                || times.is_some_and(|times| times > 0 && !odd(times)) && !named;
            return if unnamed {
                Err(Reason::StagedConversion)
            } else {
                Ok(())
            };
        }
        let mut times = staged(value);
        let mut inner = value;
        while let Value::Convert { convert, of, .. } = self.nodes[inner].value {
            // ROUND's or TRUNC's value is the one the chain converts: TRUNC
            // stages its own, `TRUNC; ..; T LD 6; CLR; A L 0.1; SAVE`, and
            // one conversion stages it again, `L LD 6; T LD 6; CLR; A L 0.1;
            // SAVE` for `DINT_TO_TIME(TRUNC(ks))` in `TIME_TO_DINT(
            // DINT_TO_TIME(kx) - DINT_TO_TIME(TRUNC(ks)))` (oracle cc1125a
            // FC26610), a type the code does not name.
            if matches!(convert, Convert::Round | Convert::Trunc) {
                break;
            }
            if Convert::implicit(convert.from(), convert.to()) != Ok(Some(convert)) {
                return Ok(());
            }
            times = times.or(staged(of));
            inner = of;
        }
        if self.nodes[inner].ty == ty && times.is_some_and(odd) {
            return Err(Reason::StagedConversion);
        }
        Ok(())
    }

    /// Two numbers compared for equality that unoptimized code staged an
    /// odd number of times each, with no copy of the OK flag to name the
    /// function: each went through one conversion to the bit string of
    /// its width more than the source's own named ones, and a bit string
    /// compares with `=` and `<>` as it is, `L #d1; T LW 2; L LW 2; T LW
    /// 2; L #i1; T LW 4; L LW 2; L LW 4; ==I` for `INT_TO_WORD(
    /// DINT_TO_INT(d1)) = INT_TO_WORD(i1)` (oracle lnar1204 FC39520,
    /// FC39521, FC39528, FC39529, and with the operands swapped FC39552,
    /// FC39553, FC39560, FC39561). Of the 16-bit conversions without code
    /// from an INT, INT_TO_WORD is the one a comparison takes on both
    /// sides (DWORD for a DINT, the same bytes); one staged side with
    /// the other a bit string already is left to [`Machine::unstaged_past`].
    pub(super) fn staged_bit_strings(
        &mut self,
        state: &State,
        num: Num,
        left: ValueId,
        right: ValueId,
    ) -> (ValueId, ValueId) {
        let convert = match num {
            Num::Int => Convert::IntToWord,
            Num::DInt => Convert::DIntToDWord,
            _ => return (left, right),
        };
        let odd = |value: ValueId| {
            self.nodes[value].ty == Ty::Num(num)
                && self
                    .stagings(state, value)
                    .is_some_and(|times| times % 2 == 1)
        };
        // A side a copy of the OK flag already named is a bit string.
        let named = |value: ValueId| {
            matches!(self.nodes[value].ty, Ty::Bits(bits) if bits.compared_as() == num)
                && matches!(self.nodes[value].value, Value::Convert { .. })
        };
        if !self.unoptimized {
            return (left, right);
        }
        let wrap_left = odd(left) && (odd(right) || named(right));
        let wrap_right = odd(right) && (odd(left) || named(left));
        let left = if wrap_left {
            self.convert(convert, left, Syntax::Function)
        } else {
            left
        };
        if wrap_right {
            (left, self.convert(convert, right, Syntax::Function))
        } else {
            (left, right)
        }
    }

    /// The DINT unoptimized code staged for one function without code: a
    /// DINT staged and read back an odd number of times, or the argument
    /// of the DINT_TO_DWORD a copy of the OK flag guessed for its staging,
    /// which counts that staging as its own.
    pub(super) fn staged_argument(&self, state: &State, value: ValueId) -> Option<ValueId> {
        let dint = Ty::Num(Num::DInt);
        if !self.unoptimized {
            return None;
        }
        let times = self.stagings(state, value);
        match self.nodes[value].value {
            Value::Convert {
                convert: Convert::DIntToDWord,
                of,
                syntax: Syntax::Function,
            } if self.nodes[of].ty == dint
                && (times == Some(0) || times == Some(1) && self.lent(state, of)) =>
            {
                Some(of)
            }
            _ if self.nodes[value].ty == dint && times.is_some_and(|times| times % 2 == 1) => {
                Some(value)
            }
            _ => None,
        }
    }

    /// Whether the DINT_TO_DWORD guessed for the staging of an operation's
    /// value took over the operation's own staging, which went before the
    /// guess's, `*D; T LD 6; L LD 6; T LD 6` for `DINT_TO_TIME(ky * 1000)`
    /// in `DINT_TO_TIME(kx) < DINT_TO_TIME(ky * 1000)` without the OK flag,
    /// where a guess at the first store counts both as its own (oracle
    /// cc1125a FC26482, FC26502).
    fn lent(&self, state: &State, of: ValueId) -> bool {
        self.stagings(state, of).is_none()
    }

    /// The left factor of a DINT product unoptimized code staged for one
    /// function without code, beside a factor it did not: DINT_TO_TIME's,
    /// the one such function from a DINT to a type SCL multiplies by a
    /// number, and only on the left (`d * ta` does not compile, oracle
    /// lift90 FC 2920): `L #ixd; T LD 16; L LD 16; L #iyd; *D` for `oxt :=
    /// DINT_TO_TIME(ixd) * iyd`, with the OK flag's copy after the staging
    /// or without (oracle lift678 FC14796-FC14798).
    pub(super) fn staged_factor(
        &mut self,
        state: &State,
        op: Arith,
        num: Num,
        left: ValueId,
        right: ValueId,
    ) -> ValueId {
        if op != Arith::Mul
            || num != Num::DInt
            || self.nodes[right].ty != Ty::Num(Num::DInt)
            || self.staged_argument(state, right).is_some()
        {
            return left;
        }
        match self.staged_argument(state, left) {
            Some(factor) => self.convert(Convert::DIntToTime, factor, Syntax::Function),
            None => left,
        }
    }

    /// Two DINTs compared that unoptimized code staged each for a function
    /// without code: DINT_TO_TIME's, the one such function from a DINT to
    /// a type SCL compares in order, `L #ixd; T LD 16; L #iyd; T LD 20; L
    /// LD 16; L LD 20; <D` for `DINT_TO_TIME(ixd) < DINT_TO_TIME(iyd)`,
    /// with the OK flag's copies after the stagings or without (oracle
    /// lift678 FC14800-FC14802).
    pub(super) fn staged_times(
        &mut self,
        state: &State,
        left: ValueId,
        right: ValueId,
    ) -> (ValueId, ValueId) {
        match (
            self.staged_argument(state, left),
            self.staged_argument(state, right),
        ) {
            (Some(left), Some(right)) => (
                self.convert(Convert::DIntToTime, left, Syntax::Function),
                self.convert(Convert::DIntToTime, right, Syntax::Function),
            ),
            _ => (left, right),
        }
    }

    /// A DINT added to or subtracted from a TIME as the TIME it was: the
    /// compiler evaluates the operand it converts first, so a DINT
    /// evaluated first was DINT_TO_TIME's, a TIME evaluated first
    /// TIME_TO_DINT's. `DINT_TO_TIME(dv) - tv` is `L #dv; L #tv; -D`,
    /// `tv - DINT_TO_TIME(dv)` is `L #dv; L #tv; TAK; -D`, where
    /// `DINT_TO_TIME(dv - TIME_TO_DINT(tv))` is `L #tv; L #dv; TAK; -D`;
    /// unoptimized code stages the converted one, `L #dv; T LD 2; L #tv;
    /// L LD 2; -D` (oracle lift668 FC14298-FC14321). An operand that is
    /// not a variable is evaluated first whatever converts it (lift667
    /// FB14297), `DINT_TO_TIME(d) - (t + t)` is `L #d; L #t; ..; +D; ..;
    /// -D` (the pairwise fuzzer, seed 63's FB20130). A TIME constant is
    /// the TIME form too: TIME_TO_DINT(T#1S) is folded to `L L#1000`. A
    /// variable staged in a scratch cell is the one converted, whatever
    /// went first: `(tv + tv) - DINT_TO_TIME(dv)` unoptimized is `+D; T LD
    /// 2; L #dv; T LD 6; L LD 2; L LD 6; -D` (oracle lift671 FC14357).
    pub(super) fn timed_first(&mut self, state: &State, value: ValueId, other: ValueId) -> ValueId {
        let mixed = self.nodes[value].ty == Ty::Num(Num::DInt)
            && self.nodes[other].ty == Ty::Time(Temporal::Time);
        let staged = |of: ValueId| {
            matches!(self.nodes[of].value, Value::Load { .. })
                && state.scratch.values().any(|spill| spill.value == of)
        };
        let first = match (staged(value), staged(other)) {
            (true, false) => true,
            (false, true) => false,
            _ => self
                .reload_order(value, other)
                .unwrap_or_else(|| self.origin(value) < self.origin(other)),
        };
        let constant = matches!(self.nodes[other].value, Value::Const(_));
        // An operand the source converts itself is no DINT_TO_TIME's
        // argument: its conversion shows before the operation.
        let converted = matches!(self.nodes[value].value, Value::Convert { .. });
        // The operand ACCU1 holds from a store, which the `TAK` brings back
        // instead of loading it, is not evaluated for this operation: the
        // other one was loaded, so that one is DINT_TO_TIME's argument
        // whatever the ids say, `L #outti12; T #tmpti18; L #indi26; TAK;
        // +D` for `outti12 + DINT_TO_TIME(indi26)` (oracle fz1122s1431
        // FB21156) and `T #tmpti14; L #tmpdires; +D` for
        // `DINT_TO_TIME(tmpdires) + tmpti14` (fz1121s1031 FC20957).
        let held = matches!(self.nodes[value].value, Value::Load { .. })
            && self.holder(&state.vars.holders, other).is_some();
        if mixed && (constant || first || held) && !converted {
            self.convert(Convert::DIntToTime, value, Syntax::Function)
        } else {
            value
        }
    }

    pub(super) fn implicitly_widened(
        &self,
        state: &State,
        time: ValueId,
        number: ValueId,
    ) -> ValueId {
        match self.nodes[number].value {
            Value::Convert {
                convert: Convert::IntToDInt,
                of,
                ..
            } if number > time
                && !self.spilled(state, time)
                && self.holder(&state.vars.holders, number).is_none() =>
            {
                of
            }
            _ => number,
        }
    }
}
