//! Where a value stands in the code: the id order that says what the code
//! computed first, the order two operands' code began, and whether a value
//! is the last thing an operation's code loads. The accumulators, the
//! statement in progress and the conditions are read here; nothing is
//! written.

use super::Ty;
use super::{
    Machine, Syntax, Value, ValueId,
    call::CallId,
    state::{State, Vars},
};
use crate::machine::{Convert, Num};

impl Machine<'_> {
    /// Whether `accu1` is an element whose address the code computed
    /// before the operand in ACCU2 was evaluated: the compiler stages a
    /// pointer where the source has the element, so it was the left
    /// operand. A composite operand or one converted to the operation's
    /// type is evaluated in its turn, `arr[k] + DINT_TO_INT(d)` is `L #k;
    /// ITD; ..; L #d; TAK; LAR1; TAK; L LW [AR1,..]; +I`, `arr[k] + (n -
    /// k)` spills the pointer for `n - k`; a variable is loaded only when
    /// needed, so `n + arr[k]` computes the pointer before `L #n` too
    /// (oracle lift449 FC10421-FC10427, lift446 FC10377, FC10378).
    pub(super) fn pointed_first(&self, accu2: ValueId, accu1: ValueId) -> bool {
        let Value::Element { access, .. } = self.nodes[self.unwidened(accu1)].value else {
            return false;
        };
        let origin = self.origin(accu2);
        self.evaluated(accu2, accu1)
            && self
                .access_pointers
                .get(&access)
                .is_some_and(|&pointer| self.origin(pointer) < origin)
    }

    /// The first value the code of an element's variable index computes.
    pub(super) fn index_origin(&self, element: ValueId) -> Option<ValueId> {
        let Value::Element { access, .. } = self.nodes[element].value else {
            return None;
        };
        self.accesses[access]
            .subscripts
            .iter()
            .filter_map(|subscript| match subscript {
                super::array::Subscript::Value(index) => Some(self.origin(*index)),
                super::array::Subscript::Const(_) => None,
            })
            .min()
    }

    /// The first value the code of `value` computes: ids grow as the code
    /// runs, so the least id among its operands.
    pub(super) fn origin(&self, value: ValueId) -> ValueId {
        let operands = match self.nodes[value].value {
            Value::Arith { left, right, .. } | Value::BitLogic { left, right, .. } => {
                vec![left, right]
            }
            Value::Shift { of, count, .. } => vec![of, count],
            Value::Extreme { left, right, .. } => vec![left, right],
            Value::Limit { min, input, max } => vec![min, input, max],
            Value::Select { cond, zero, one } => {
                return value
                    .min(self.starts[cond].value)
                    .min(self.origin(zero))
                    .min(self.origin(one));
            }
            Value::Negate(of)
            | Value::Abs(of)
            | Value::Math { of, .. }
            | Value::Not(of)
            | Value::Entry { of, .. }
            | Value::Convert { of, .. } => {
                vec![of]
            }
            Value::FromBool(cond) => return value.min(self.starts[cond].value),
            _ => Vec::new(),
        };
        operands
            .into_iter()
            .map(|operand| self.origin(operand))
            .fold(value, ValueId::min)
    }

    /// The variables as they were right before call `moment`, or as
    /// `vars` holds them when the code has not made it yet.
    pub(super) fn as_of<'s>(&'s self, vars: &'s Vars, moment: CallId) -> &'s Vars {
        self.calls.get(moment).map_or(vars, |call| &call.before)
    }

    /// The first call from `from` on that the code made after computing
    /// value `value`, or the next call when it makes none.
    pub(super) fn next_call(&self, from: CallId, value: ValueId) -> CallId {
        self.calls[from..]
            .iter()
            .position(|call| call.after > value)
            .map_or(self.calls.len(), |offset| from + offset)
    }

    /// The value under its widenings: an element or a call result widened
    /// to the other operand's type is staged where the source has it like
    /// a bare one, `aint[idx] + (zd + yd)` computes the pointer first and
    /// widens the element last, `L LW [AR1,P#0.0]; ITD; +D`; so does a
    /// call (the family matrix, mx1118b FC22437, FC22457).
    pub(super) fn unwidened(&self, mut value: ValueId) -> ValueId {
        while let Value::Convert {
            convert: Convert::IntToDInt | Convert::IntToReal | Convert::DIntToReal,
            of,
            ..
        } = self.nodes[value].value
        {
            value = of;
        }
        value
    }

    /// An element or a call result: the compiler loads it last, after a
    /// spill comes back, unless a function takes it.
    pub(super) fn leaf(&self, value: ValueId) -> bool {
        matches!(
            self.nodes[value].value,
            Value::Element { .. } | Value::Call(_) | Value::Out { .. }
        )
    }

    /// Whether `accu1` is a function's result whose call ran before the
    /// operand in ACCU2 was evaluated: a call runs where the source has
    /// it, so it was the left operand. `FC(..) + (a + b)` is `UC ..; L #a;
    /// L #b; +I; L LW 30; +I`, while `(a + b) + FC(..)` spills `a + b`
    /// before the call (oracle lift437 FC10271); a converted operand is
    /// evaluated in its turn too, `FC(.., o := d) + DINT_TO_INT(d)` is `UC
    /// ..; L #d; L LW 44; +I` (lift447 FC10395). A variable is loaded only
    /// when needed ([`Machine::pointed_first`]).
    pub(super) fn called_first(&self, accu2: ValueId, accu1: ValueId) -> bool {
        let origin = self.origin(accu2);
        matches!(self.nodes[self.unwidened(accu1)].value, Value::Call(call)
            if self.evaluated(accu2, accu1) && self.calls.get(call).is_some_and(|called| called.after <= origin))
    }

    /// Whether the code evaluates operand `accu2` of an operation on
    /// `accu1` where the source has it: a composite one, or one converted
    /// to the type of the other.
    pub(super) fn evaluated(&self, accu2: ValueId, accu1: ValueId) -> bool {
        self.origin(accu2) < accu2 || self.nodes[accu2].ty != self.nodes[accu1].ty
    }

    /// Whether the call result `right` is a conversion's argument beside
    /// `left`: optimized code loads the result before the other operand's
    /// spill comes back only for a function of it, `L LD 40; L LD 36; TAK;
    /// <D` for `DINT_TO_TIME(kx) < DINT_TO_TIME(FC(a := ky))`, `L LW 36; L
    /// LW 34; TAK; ==I` for `INT_TO_WORD(ka) = INT_TO_WORD(FC(a := kb))`,
    /// where `WORD_TO_INT(INT_TO_WORD(ka)) < FC(a := kb)` reloads the spill
    /// first, `L LW 34; L LW 36; <I` (oracle ord1126a FC27424, FC27428,
    /// FC27152, FC27148), as a sum does ([`Machine::held_beside_call`]).
    /// A result of the other type is converted as it is, `zint + yint =
    /// WORD_TO_INT(FC(v := xword))` (the family matrix, mx1118b FC22041).
    pub(super) fn call_argument(&self, left: ValueId, right: ValueId) -> bool {
        !self.unoptimized
            && matches!(self.nodes[right].value, Value::Call(_))
            && self.nodes[left].ty == self.nodes[right].ty
            && self.reloaded_after.contains(&(left, right))
    }

    /// Whether `left`, a bare variable, is the argument of a conversion
    /// without code the source wrote around it, from the order alone. SCL
    /// evaluates a composite right operand before a variable on its left,
    /// `kx - TRUNC(ks)` is `L #ks; TRUNC; L #kx; TAK; -D`, but a function
    /// on the left before it, codeless or not: `TIME_TO_DINT(DINT_TO_TIME(
    /// kx)) - TRUNC(ks)` is `L #kx; L #ks; TRUNC; -D`, and before a right
    /// operand that needs both accumulators the left one is spilled, `L
    /// #kx; L #ky; TAK; T LD 2; TAK; L L#1000; *D; L LD 2; TAK; -D`. The
    /// same holds for a sum, for a comparison, for INT and REAL and with
    /// Scl_SetOKFlag or Scl_CreateDebugInfo (oracle cc1125a FC26042,
    /// FC26047, FC26053, FC26059, FC26086, FC26089, FC26030; the pairwise
    /// fuzzer, seed 1601 on). Every such function compiles the same, so
    /// which one the code does not tell. Unoptimized code loads the
    /// operands in the source's order either way. A variable a store
    /// leaves in ACCU1, converted or not, is no load of the operation's:
    /// `outin8 := DINT_TO_INT(d); d := d + ROUND(r)` is `L #d; T #outin8;
    /// L #r; RND; +D` (the pairwise fuzzer, seed 1431's FC20463, seed
    /// 327's FB20591).
    /// A call on the left of a composite that is no call: a plain call's
    /// result is loaded after the composite's code, `UC ..; L #outin5; ..;
    /// MOD; L LW 34; TAK; -I` (fz1117n32 FC20051), so a result loaded first
    /// and spilled around it, `L LW 28; L 100; TAK; T LW 20; TAK; L #inin3; /I;
    /// L LW 20; TAK; -I`, is the argument of a conversion without code the
    /// source wrote around it: `WORD_TO_INT(INT_TO_WORD(FC(..))) - (100 /
    /// n)` (fz1126s1681 FC20304; where the unwrapped call and the quotient
    /// compile without the spill). Between two calls the source's order is
    /// the code's, `FC(..) - FC(..)` (fz1125s1601 FC20055).
    fn call_before_composite(&self, state: &State, left: ValueId, right: ValueId) -> bool {
        matches!(self.nodes[left].value, Value::Call(_))
            && matches!(self.nodes[right].value, Value::Arith { .. })
            // the result's own cell and the spill's
            && state.scratch.values().filter(|spill| spill.value == left).count() > 1
    }

    /// A stored variable the code spilled around the composite right
    /// operand is no ACCU1 leftover but an evaluated function's argument:
    /// `T #tmpdires; L #indi28; TAK; T LD 30; TAK; PUSH; +D; L LD 30; TAK; >D`
    /// is `DINT_TO_TOD(tmpdires) > DINT_TO_TOD(indi28 + indi28)`, where
    /// the plain `tmpdires > indi28 + indi28` reloads the variable, `L
    /// #tmpdires; TAK; >D` (fz1126s1681 FB20963 against its recompile).
    fn spilled_for_composite(&self, state: &State, left: ValueId) -> bool {
        matches!(self.nodes[left].value, Value::Arith { .. })
            && self.stored.contains(&left)
            && state.scratch.values().any(|spill| spill.value == left)
    }

    /// Whether `value` is a constant under any conversions, which the compiler
    /// folds whole: `INT_TO_DINT(DINT_TO_INT(INT_TO_DINT(0)))` is one `L 0`
    /// loaded after the other operand (oracle lfold1205c FC40200-FC40415, 3 to
    /// 5 nested functions: `L #ixi` first).
    fn constant_beneath(&self, mut value: ValueId) -> bool {
        while let Value::Convert { of, .. } = self.nodes[value].value {
            value = of;
        }
        matches!(self.nodes[value].value, Value::Const(_))
    }

    pub(super) fn function_first(&self, state: &State, left: ValueId, right: ValueId) -> bool {
        self.function_first_of(state, left, right, false)
    }

    /// [`Machine::function_first`] for a comparison, where a left value the
    /// code spilled around the right one is a function's argument too
    /// ([`Machine::spilled_for_composite`]); a sum's index arithmetic spills
    /// the same without any function.
    pub(super) fn function_first_compared(
        &self,
        state: &State,
        left: ValueId,
        right: ValueId,
    ) -> bool {
        self.function_first_of(state, left, right, true)
    }

    /// Whether `right`, a bare INT variable, is the argument of the
    /// conversions without code the source wrote around it, from its place
    /// in the code: the compiler loads it where the pair is, before the
    /// left operand's last load, and holds it there while the element's
    /// pointer or the member is loaded, `L #k; ITD; ..; L #x; TAK; LAR1;
    /// OPN DB 39900; TAK; T LW 2; TAK; L DBW [AR1,P#0.0]; L LW 2; -I` and
    /// `L #x; L DB39900.DBW 0; TAK; -I` for `DB39900.arr[k] -
    /// WORD_TO_INT(INT_TO_WORD(x))`, `DB39900.m - ..` (oracle lrt1205
    /// FC39926, FC39990). A variable on the right is loaded after the left
    /// operand otherwise. A left operand computed before it is the
    /// debug option's `TAK; TAK` after the load ([`Step::Argument`]), `L #y;
    /// L #z; +I; L #x; TAK; TAK; -I` for `(y + z) - ..` (FC40118).
    pub(super) fn function_last(&self, state: &State, left: ValueId, right: ValueId) -> bool {
        matches!(self.nodes[right].value, Value::Load { .. })
            && self.nodes[right].ty == Ty::Num(Num::Int)
            && !self.unoptimized
            && !matches!(self.nodes[left].value, Value::Const(_))
            && !self.stored.contains(&right)
            && self.holder(&state.vars.holders, right).is_none()
            && (self.loaded_late(left) && right < left || self.arguments.contains(&(left, right)))
    }

    /// Whether `value` is read by a load that follows the code of its
    /// address: an element at a variable index, a member of a global DB
    /// (`OPN DB; L DBW`).
    fn loaded_late(&self, value: ValueId) -> bool {
        match self.nodes[value].value {
            Value::Element { .. } => self.index_origin(value).is_some(),
            Value::Load { var, .. } => self.frame.in_global_db(var),
            _ => false,
        }
    }

    fn function_first_of(
        &self,
        state: &State,
        left: ValueId,
        right: ValueId,
        compared: bool,
    ) -> bool {
        let mut inner = right;
        while let Value::Convert { convert, of, .. } = self.nodes[inner].value
            && convert.codeless()
        {
            inner = of;
        }
        // A function of a constant is folded, `a + ROUND(70000.0)` is `L
        // #a; L L#70000; +D` (oracle lift739 FC16647).
        // A widening of a variable is one too, `d - INT_TO_DINT(i)` is `L
        // #i; ITD; L #d; TAK; -D`, and so a conversion without code of a
        // variable, with Scl_CreateDebugInfo or without: `d = TIME_TO_DINT(t)`
        // is `L #t; L #d; TAK; ==D` (the pairwise fuzzer, fz1125s1601
        // FC20244, FC20168 against their recompile), `kx - TIME_TO_DINT(kt)`
        // `L #kt; L #kx; TAK; -D`, and the same for every such conversion to
        // INT or DINT (oracle ord1126a FC27500, FC27512, FC27180-FC27183).
        // ABS, the REAL functions, a call and a shift under its conversion
        // are evaluated first as well: `ka - ABS(kb)` is `L #kb; L W#16#0;
        // >=I; ..; L #ka; TAK; -I`, `kr - SIN(ks)` is `L #ks; SIN; L #kr;
        // TAK; -R`, `ka < FC(a := kb)` calls before `L #ka`, where
        // `WORD_TO_INT(INT_TO_WORD(ka)) - ABS(kb)` spills `ka` around ABS's
        // jumps and `DWORD_TO_REAL(REAL_TO_DWORD(kr)) - SIN(ks)` is `L #kr; L
        // #ks; SIN; -R` (ord1126a FC27108-FC27123, FC27136-FC27151, and the
        // same for DINT, REAL, every REAL function and every option).
        // An array element is such a variable:
        // `arr[i] = n * n` computes the index first, stages it and loads
        // the element after the product, `.. *D; T LD 48; L #n; L #n; *I;
        // LAR1 LD 48; L LW [AR1,P#28.0]; ==I`, where `INT_TO_WORD(arr[i]) =
        // INT_TO_WORD(n * n)` loads it first (FC20424, FB21321).
        let composite = match self.nodes[inner].value {
            Value::Arith { .. }
            | Value::Negate(_)
            | Value::Call(_)
            | Value::Extreme { .. }
            | Value::Limit { .. }
            | Value::Select { .. } => true,
            Value::Abs(of) | Value::Math { of, .. } | Value::Shift { of, .. } => {
                !matches!(self.nodes[of].value, Value::Const(_))
            }
            Value::Convert {
                convert: Convert::Trunc | Convert::Round,
                of,
                ..
            }
            | Value::Convert {
                convert: Convert::IntToDInt | Convert::IntToReal | Convert::DIntToReal,
                of,
                syntax: Syntax::Function,
            } => !self.constant_beneath(of),
            Value::Load { .. } => inner != right,
            // An element at a variable index computes its pointer before a
            // plain variable is loaded, so a variable loaded ahead of that
            // code is the conversion's (below, `start`).
            Value::Element { .. } => self.index_origin(inner).is_some(),
            _ => false,
        };
        let start = self
            .index_origin(inner)
            .map_or(self.origin(right), |index| index.min(self.origin(right)));
        !self.unoptimized
            && composite
            && (matches!(
                self.nodes[left].value,
                Value::Load { .. } | Value::Element { .. }
            ) && !self.stored.contains(&left)
                && self.holder(&state.vars.holders, left).is_none()
                || self.call_before_composite(state, left, inner)
                || compared && self.spilled_for_composite(state, left))
            && left < start
    }
}
