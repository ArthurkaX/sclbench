//! The bit logic of the status word: RLO, `/FC`, the OR bit and the
//! bracket stack, as the STL manual (STEP 7 V5.3, chapter 1) defines them.
//!
//! - A first check (`/FC` = 0) loads its operand; `A` continues an AND
//!   term, `O` and `X` combine with the whole RLO and clear the OR bit.
//! - The bare `O` (AND before OR) moves the RLO into the OR bit and starts
//!   a new AND term; the RLO is the OR bit's terms OR the current term.
//! - `A(` … `)` saves RLO, OR bit and operation; `)` combines the saved
//!   RLO with the bracket's result and restores the OR bit.
//!
//! The S0 compiler's shapes (oracle lift4, FC 1750-1774): leaf operands
//! are `A`/`O`/`X`, a composite second operand is evaluated after a spill
//! `= L n.m` and combined with `A`/`O`/`X L n.m`, `NOT` inverts. BOOL `=`
//! is `CLR; O(; A a; A b; O; AN a; AN b; )` and `<>` is `CLR; O(; A a;
//! AN b; O; AN a; A b; )` (FC 1773, held-out lift4h FC 1783), a composite
//! operand spilled first and read twice (FC 1784, 1797).

use super::{
    AccessId, Kept, Machine, Start, State, Syntax, Uses, Value, ValueId,
    array::{Access, Base, Region},
    call::Destination,
    state::{BrOrigin, CopyBack, Key, ScratchBit, Vars, Writer},
};
use crate::{
    ast::{BinOp, Expr, Stmt},
    error::Reason,
    machine::{
        At, BitCell, Cell, Compare, Compared, Convert, Element, Logic, Num, Side, Temporal,
        Through, Ty,
    },
};

pub(super) type CondId = usize;

/// The two constants sit at fixed ids, so that RLO TRUE after two jumps
/// is the same condition when the paths merge.
pub(super) const FALSE: CondId = 0;
pub(super) const TRUE: CondId = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Cond {
    Const(bool),
    /// A hidden bit of a loop's entry under the names of the entry
    /// ([`Value::Entry`]): the FOR's direction of its step.
    Entry(crate::ast::Expr),
    Compare {
        op: Compare,
        left: super::ValueId,
        right: super::ValueId,
    },
    Bit {
        var: usize,
        version: u32,
    },
    Not(CondId),
    /// BOOL `=` or, negated, `<>`: only from its bracket template.
    Equal {
        negate: bool,
        left: CondId,
        right: CondId,
    },
    Logic {
        op: Logic,
        left: CondId,
        right: CondId,
    },
    /// The lowest bit of a bit string: BYTE_TO_BOOL, WORD_TO_BOOL or
    /// DWORD_TO_BOOL.
    ToBool {
        bits: crate::machine::Bits,
        of: super::ValueId,
    },
    /// A BOOL function's result the call left in the scratch area.
    Call(super::CallId),
    /// A BOOL output the call left in the scratch area.
    Out {
        call: super::CallId,
        arg: usize,
    },
    /// An element of an ARRAY OF BOOL as read while the array had
    /// `version`.
    Element {
        access: super::AccessId,
        version: u32,
    },
}

/// The OR bit: clear, or set by a bare `O` over the terms before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OrBit {
    Clear,
    Terms(CondId),
}

/// One entry of the bracket stack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Nest {
    op: Logic,
    negate: bool,
    rlo: Option<CondId>,
    or_bit: OrBit,
    chain: bool,
}

impl Machine<'_> {
    pub(super) fn node(&mut self, cond: Cond) -> CondId {
        let start = match cond {
            Cond::Logic { left, right, .. } | Cond::Equal { left, right, .. } => {
                self.starts[left].min(self.starts[right])
            }
            Cond::Not(of) => self.starts[of],
            Cond::Compare { left, right, .. } => {
                Start::at(self.origin(left).min(self.origin(right)))
            }
            Cond::ToBool { of, .. } => Start::at(self.origin(of)),
            _ => Start::before(self.nodes.len()),
        };
        self.started(cond, start)
    }

    pub(super) fn started(&mut self, cond: Cond, start: Start) -> CondId {
        self.conds.push(cond);
        self.starts.push(start);
        self.conds.len() - 1
    }

    /// Whether BR at the end is what the epilogue leaves there: TRUE, or
    /// the OK flag.
    pub(super) fn is_eno(&self, br: Option<CondId>) -> bool {
        match br {
            Some(TRUE) => true,
            Some(cond) => {
                matches!(
                    self.conds[cond],
                    Cond::Bit { var, .. } if Some(var) == self.frame.flag()
                ) || self.is_eno_read(cond)
            }
            None => false,
        }
    }

    /// Whether the condition is a read of ENO's variable.
    pub(super) fn is_eno_read(&self, cond: CondId) -> bool {
        matches!(
            self.conds[cond],
            Cond::Bit { var, .. } if Some(var) == self.frame.eno()
        )
    }

    /// Whether two conditions are the same expression, built twice: the
    /// RLO a call's EN saves and the one it tests again.
    pub(super) fn same_cond(&self, left: CondId, right: CondId) -> bool {
        if left == right {
            return true;
        }
        match (&self.conds[left], &self.conds[right]) {
            (Cond::Const(a), Cond::Const(b)) => a == b,
            (Cond::Bit { var: a, version: x }, Cond::Bit { var: b, version: y }) => {
                a == b && x == y
            }
            (Cond::Not(a), Cond::Not(b)) => self.same_cond(*a, *b),
            (
                Cond::Logic {
                    op,
                    left: a,
                    right: b,
                },
                Cond::Logic {
                    op: other,
                    left: c,
                    right: d,
                },
            ) => op == other && self.same_cond(*a, *c) && self.same_cond(*b, *d),
            _ => false,
        }
    }

    /// `SET`, `CLR`, a jump's edge: a constant RLO, a new chain.
    pub(super) fn reset(state: &mut State, value: bool) {
        state.rlo = Some(if value { TRUE } else { FALSE });
        state.chain = Some(false);
        state.or_bit = Some(OrBit::Clear);
        state.rlo_reset = Some(true);
    }

    /// The RLO as a whole: the OR bit's terms OR the current AND term.
    pub(super) fn full(&mut self, state: &State) -> Result<CondId, Reason> {
        let rlo = state.rlo.ok_or(Reason::UnknownState)?;
        match state.or_bit.ok_or(Reason::UnknownState)? {
            OrBit::Clear => Ok(rlo),
            // Right after the bare `O` the RLO is still the terms.
            OrBit::Terms(terms) if state.chain == Some(false) => Ok(terms),
            OrBit::Terms(terms) => Ok(self.node(Cond::Logic {
                op: Logic::Or,
                left: terms,
                right: rlo,
            })),
        }
    }

    fn read_bit(&mut self, state: &State, cell: BitCell) -> Result<CondId, Reason> {
        match cell {
            BitCell::Var(var)
                if let Some(&CopyBack { call, arg }) = state.instance_outs.get(&var) =>
            {
                Ok(self.node(Cond::Out { call, arg }))
            }
            BitCell::Var(var) if Some(var) == self.frame.eno() => {
                // A SAVE of an earlier ENO read does not make this one
                // stray: the flag copies of a block's functions are
                // each read the same way (oracle mega11 FC225).
                if state.br_origin == BrOrigin::Stray
                    && !state.br.is_some_and(|br| self.is_eno_read(br))
                {
                    return Err(Reason::EnoSaved);
                }
                let version = state.vars.version(Key::Var(var));
                Ok(self.node(Cond::Bit { var, version }))
            }
            BitCell::Var(var) => {
                let version = state.vars.version(Key::Var(var));
                Ok(self.node(Cond::Bit { var, version }))
            }
            BitCell::Element(element) => {
                let access = self.access(state, element)?;
                let version = state.vars.version(self.accesses[access].key());
                let cond = Cond::Element { access, version };
                Ok(match (element.at, state.ar1) {
                    (At::Pointer, Some(pointer)) => {
                        self.started(cond, Start::at(self.origin(pointer)))
                    }
                    _ => self.node(cond),
                })
            }
            BitCell::Through(through) => self.read_bit_through(state, through),
            BitCell::Scratch { byte, bit } => state
                .scratch_bits
                .get(&(byte, bit))
                .map(|held| held.cond)
                .ok_or(Reason::UnknownState),
        }
    }

    /// Whether a leaf computed ahead of its turn ([`Leaf::Early`]) is the
    /// left operand of a composite one evaluated before it. The compiler
    /// computes the pointers of the leaves it is about to combine first, and checks a leaf only after
    /// the composite operand beside it: `e AND NOT b` is `L #k; ITD; ..;
    /// A #b; NOT; LAR1; A DBX [AR1,P#0.0]`, `e AND (b OR u)` `..; A #b; O
    /// #u; LAR1; A ..`, while `NOT b AND e` computes the pointer after `NOT`
    /// and `b AND e` checks `b` first after the pointer (oracle lift42 FC
    /// 2423, lift43 FC 2431, FC 2437, FB 2430). A comparison is composite
    /// too: `e OR x > 100` computes the pointer before `L #x`, `x > 100 OR
    /// e` after `>I` (lift62 FC 2620, FC 2621). A leaf that computes no
    /// value starts where the next value will, so an equal start means it
    /// came first: a call's BOOL result before the `L #a` of `a > 1`
    /// (lift112 FB 3231).
    fn element_first(&self, leaf: Leaf, operand: CondId, left: CondId) -> bool {
        let composite = matches!(
            self.conds[left],
            Cond::Not(_) | Cond::Logic { .. } | Cond::Compare { .. }
        );
        leaf == Leaf::Early && composite && self.starts[operand] < self.starts[left]
    }

    /// A single read on either side of a spilled AND or OR was a comparison
    /// `x = TRUE`. The optimized code computes the composite operand of the
    /// two first and checks a single read after it, `ba AND sx[32] = TRUE`
    /// is `A #sx[32]; A #ba`; it spills the left operand only when both are
    /// composite, `sx[32] = TRUE AND sy[1] = TRUE` is `A #sx[32]; = L 0.2;
    /// A #sy[1]; A L 0.2`, also with `NOT`, an AND, an OR or `ra > rb` on
    /// the other side (oracle lift596 FB13675, FB13676; lift597 FB13688-
    /// FB13705, FB13708, FC13710). `= TRUE` stays a comparison only with
    /// Scl_CreateDebugInfo and for an element or a member (`ba = TRUE` is a
    /// single read, FB13703); `x = FALSE` is `A x; NOT` like `NOT x`
    /// (FB13691, FB13692). The unoptimized code spills a single read too
    /// (lift496 FC11491), and inside a bracket a spill may be read twice
    /// as an operand of BOOL `=` ([`Self::equality`]); neither is taken.
    fn compared_true(&mut self, cond: CondId) -> CondId {
        if !matches!(self.conds[cond], Cond::Bit { .. } | Cond::Element { .. }) {
            return cond;
        }
        let right = self.node(Cond::Const(true));
        self.node(Cond::Equal {
            negate: false,
            left: cond,
            right,
        })
    }

    fn negated(&mut self, cond: CondId, negate: bool) -> CondId {
        if negate {
            self.node(Cond::Not(cond))
        } else {
            cond
        }
    }

    /// `A`, `AN`, `O`, `ON`, `X`, `XN` on a bit.
    pub(super) fn bit_op(
        &mut self,
        state: &mut State,
        op: Logic,
        negate: bool,
        cell: BitCell,
    ) -> Result<(), Reason> {
        let read = self.read_bit(state, cell)?;
        let operand = self.negated(read, negate);
        let mut leaf = Leaf::of(state, cell);
        // A BOOL conversion's result the compiler held in a scratch bit
        // while the flag check ran is checked in its turn: `go AND
        // WORD_TO_BOOL(w)` is `.. = L 0.4; A L 0.3; SAVE; CLR; A #go; A L
        // 0.4`, `WORD_TO_BOOL(w) AND go` `A L 0.4; A #go`; an OR of conversions
        // keeps the spilled one first (mega11 FC149) (oracle lblk1204c
        // FC37006, FC37020: recompiled with the operands swapped).
        if leaf == Leaf::Spilled
            && op == Logic::And
            && let BitCell::Scratch { byte, bit } = cell
            && state
                .scratch_bits
                .get(&(byte, bit))
                .is_some_and(|held| matches!(self.conds[held.cond], Cond::ToBool { .. }))
        {
            leaf = Leaf::Early;
        }
        let compared = leaf == Leaf::Spilled
            && !self.unoptimized
            && !negate
            && op != Logic::Xor
            && state.nest.is_empty();
        let combine = |machine: &mut Self, left: CondId| {
            let (operand, left) = if compared {
                (machine.compared_true(operand), machine.compared_true(left))
            } else {
                (operand, left)
            };
            let spilled_first = leaf == Leaf::Spilled && !machine.unoptimized;
            let first = spilled_first || machine.element_first(leaf, operand, left);
            let (left, right) = if first {
                (operand, left)
            } else {
                (left, operand)
            };
            machine.node(Cond::Logic { op, left, right })
        };
        let chain = state.chain.ok_or(Reason::UnknownState)?;
        let rlo = match (op, chain) {
            // A first check keeps the OR bit: the term after a bare `O`.
            (Logic::And, false) => operand,
            (_, false) if state.or_bit == Some(OrBit::Clear) => operand,
            (_, false) => return Err(Reason::LogicChain),
            (Logic::And, true) => combine(self, state.rlo.ok_or(Reason::UnknownState)?),
            (Logic::Or | Logic::Xor, true) => {
                let current = self.full(state)?;
                combine(self, current)
            }
        };
        if op != Logic::And {
            state.or_bit = Some(OrBit::Clear);
        }
        state.rlo = Some(rlo);
        state.chain = Some(true);
        Ok(())
    }

    /// `NOT` inverts the RLO and leaves `/FC` and the OR bit; with the OR
    /// bit set the RLO is not one expression.
    pub(super) fn not(&mut self, state: &mut State) -> Result<(), Reason> {
        if state.or_bit != Some(OrBit::Clear) {
            return Err(Reason::LogicChain);
        }
        let rlo = state.rlo.ok_or(Reason::UnknownState)?;
        state.rlo = Some(self.node(Cond::Not(rlo)));
        Ok(())
    }

    /// The bare `O`: the RLO goes into the OR bit, the next check starts
    /// a new AND term.
    pub(super) fn or_term(&mut self, state: &mut State) -> Result<(), Reason> {
        let terms = self.full(state)?;
        state.or_bit = Some(OrBit::Terms(terms));
        state.chain = Some(false);
        Ok(())
    }

    pub(super) fn open(state: &mut State, op: Logic, negate: bool) -> Result<(), Reason> {
        state.nest.push(Nest {
            op,
            negate,
            rlo: state.rlo,
            or_bit: state.or_bit.ok_or(Reason::UnknownState)?,
            chain: state.chain.ok_or(Reason::UnknownState)?,
        });
        state.chain = Some(false);
        state.or_bit = Some(OrBit::Clear);
        Ok(())
    }

    /// `)` combines the saved RLO with the bracket's result. Whether it
    /// does so after a first check is not settled, so a bracket opened on
    /// a first check is lifted only when the saved RLO is the operation's
    /// neutral constant (`CLR; O(` in FC 1773), where both readings agree.
    pub(super) fn close(&mut self, state: &mut State) -> Result<(), Reason> {
        let nest = state.nest.pop().ok_or(Reason::LogicChain)?;
        let mut result = self.full(state)?;
        if let Some(equal) = self.equality(result) {
            result = self.node(equal);
        }
        let inner = self.negated(result, nest.negate);
        let neutral = if nest.op == Logic::And { TRUE } else { FALSE };
        let (rlo, or_bit) = match (nest.op, nest.chain) {
            (_, false) if nest.rlo == Some(neutral) && nest.or_bit == OrBit::Clear => {
                (inner, OrBit::Clear)
            }
            (_, false) => return Err(Reason::LogicChain),
            (Logic::And, true) => {
                let left = nest.rlo.ok_or(Reason::UnknownState)?;
                let rlo = self.node(Cond::Logic {
                    op: Logic::And,
                    left,
                    right: inner,
                });
                (rlo, nest.or_bit)
            }
            (Logic::Or | Logic::Xor, true) => {
                let saved = State {
                    rlo: nest.rlo,
                    or_bit: Some(nest.or_bit),
                    chain: Some(true),
                    ..State::default()
                };
                let left = self.full(&saved)?;
                let rlo = self.node(Cond::Logic {
                    op: nest.op,
                    left,
                    right: inner,
                });
                (rlo, OrBit::Clear)
            }
        };
        state.rlo = Some(rlo);
        state.or_bit = Some(or_bit);
        state.chain = Some(true);
        Ok(())
    }

    /// `=`: the full RLO into a BOOL variable (a statement) or a scratch bit.
    pub(super) fn assign_bit(
        &mut self,
        state: &mut State,
        cell: BitCell,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        let rlo = self.full(state)?;
        match cell {
            BitCell::Var(var) => {
                // The RLO still holds the output after its copy, now as
                // `var`, as ACCU1 does after `T`; a second `=` assigns that
                // variable (lift19h FB 1817 `A #v1.flag; = #flg; = L 0.2`,
                // FB 1824 `= #flg; = #g`).
                if let Cond::Out { call, arg } = self.conds[rlo]
                    && self.holder(&state.vars.bit_holders, rlo).is_none()
                {
                    self.copy_out(state, call, arg, Destination::Var(var), stmts)?;
                    state.vars.bit_holders.insert(var, rlo);
                } else {
                    let mut uses = Uses::new();
                    let value = self.cond(&state.vars, rlo, &mut uses)?;
                    let source = self.bit_source(state, rlo);
                    let stmt = self.assign(var, value);
                    self.push(state, stmt, uses, stmts)?;
                    self.store(state, var);
                    self.instance_arg(state, var, source, stmts.len() - 1);
                    state.vars.bit_holders.insert(var, rlo);
                }
                state.rlo_reset = Some(false);
            }
            BitCell::Element(element) => {
                if let Cond::Out { call, arg } = self.conds[rlo]
                    && self.holder(&state.vars.bit_holders, rlo).is_none()
                {
                    self.copy_out(state, call, arg, Destination::Element(element), stmts)?;
                } else {
                    let mut uses = Uses::new();
                    let value = self.cond(&state.vars, rlo, &mut uses)?;
                    self.store_bit_element(state, element, value, uses, stmts)?;
                }
            }
            BitCell::Through(through) => self.assign_through(state, through, rlo, stmts)?,
            BitCell::Scratch { byte, bit } => {
                self.forget_scratch_bit(state, byte, bit);
                let cond = self.spilled_holder(state, rlo);
                let held = ScratchBit {
                    cond,
                    by: Writer::Spill,
                };
                state.scratch_bits.insert((byte, bit), held);
                let next = self.calls.len();
                if let Some(statement) = &mut self.statement {
                    statement.spilled.insert(cond, next);
                }
            }
        }
        // `=` ends the chain and clears the OR bit; the RLO stays.
        state.rlo = Some(rlo);
        state.chain = Some(false);
        state.or_bit = Some(OrBit::Clear);
        Ok(())
    }

    /// The spill of a constant a variable holds is that variable. The
    /// compiler spills the RLO when the first operand of an AND or an OR
    /// is the variable it holds, `tb := TRUE; ox := tb; oy := tb AND kx`
    /// is `SET; = #tb; = #ox; = L 0.2; A L 0.2; A #kx`, also for an
    /// element's target (oracle lift606 FB13813, FB13820); the constant
    /// itself is not spilled, `oy := TRUE AND kx` is `A #kx` (FB13817).
    /// Only the RLO a store left: a `CLR` after `= #qa` is the constant
    /// again, `qa := FALSE; .. FC(ka := FALSE)` is `CLR; = #qa; ..; CLR;
    /// = L 0.2` unoptimized and `FC(ka := qa)` is `A #qa; = L 0.2`, and
    /// optimized code clears the RLO again for the call when other logic
    /// came between (oracle lift809 FB25481-FB25496). With nothing between,
    /// optimized code reuses the RLO for both and the holder is as good.
    fn spilled_holder(&mut self, state: &State, rlo: CondId) -> CondId {
        if !matches!(self.conds[rlo], Cond::Const(_)) || state.rlo_reset == Some(true) {
            return rlo;
        }
        match self.holder(&state.vars.bit_holders, rlo) {
            Some(var) => {
                let version = state.vars.version(Key::Var(var));
                self.node(Cond::Bit { var, version })
            }
            None => rlo,
        }
    }

    /// A CHAR stored as an INT that ACCU1 still holds, compared with what
    /// is no number, is the CHAR: SCL knows ACCU1 holds both, `n :=
    /// CHAR_TO_INT(c); IF c = 'a'` is `L #c; T #n; SAVE; L B#16#61; ==I`
    /// (oracle lift690 FB15149, FB15151), `.. inst(a := n)` passes the INT
    /// (FB15133). Two conversions without code in a row leave the CHAR in
    /// ACCU1 the same way, `w := INT_TO_WORD(CHAR_TO_INT(c)); IF c <> '0'`
    /// is `L #c; T #w; L B#16#30; <>I` (the pairwise fuzzer, seed 831's
    /// FB20358). Only a chain of conversions the store wrote does, and
    /// only the innermost may be the CHAR_TO_INT: another conversion's
    /// value is its own, not the variable's.
    fn held_char(&self, value: ValueId, other: ValueId) -> ValueId {
        if matches!(self.nodes[other].ty, Ty::Num(_)) {
            return value;
        }
        let Value::Convert {
            convert,
            of,
            syntax: Syntax::Held,
        } = self.nodes[value].value
        else {
            return value;
        };
        if convert == Convert::CharToInt {
            return of;
        }
        // A CHAR stored as a BYTE the comparison takes as a CHAR is likewise
        // the CHAR: `key` is a CHAR a store put into the BYTE `code`, `L
        // #key; T #code; L #sep; ==I` for `IF key = sep`, and the store's
        // holder serves the BYTE uses (`code` itself) without turning the
        // comparison into one of BYTEs (oracle lift88h FB 2894, where the
        // pairwise fuzzer, seed 1271's FC21544, holds the same store).
        if convert == Convert::CharToByte && matches!(self.nodes[other].ty, Ty::Char) {
            return of;
        }
        match self.nodes[of].value {
            Value::Convert {
                convert: Convert::CharToInt,
                of: inner,
                syntax: Syntax::Held,
            } => inner,
            _ => value,
        }
    }

    /// A comparison starts a chain: whether it continues one is not
    /// settled by any probe yet.
    pub(super) fn compare(
        &mut self,
        state: &mut State,
        op: Compare,
        num: Num,
    ) -> Result<(), Reason> {
        if state.chain != Some(false) || state.or_bit != Some(OrBit::Clear) {
            return Err(Reason::LogicChain);
        }
        let left = state.accu2.ok_or(Reason::UnknownState)?;
        let right = state.accu1.ok_or(Reason::UnknownState)?;
        let (left, right) = (self.held_char(left, right), self.held_char(right, left));
        // A TIME compares only with a TIME: the conversion a copy of the OK
        // flag recasts beside it was DINT_TO_TIME, `L #dv; T LD 2; A L 0.1;
        // SAVE; L #tv; L LD 2; <>D` for `tv <> DINT_TO_TIME(dv)`
        // unoptimized (oracle lift722 FC16144, lift722b; the pairwise
        // fuzzer, seed 736's FB20403).
        let (left, right) = if num == Num::DInt {
            let (left, right) = self.staged_times(state, left, right);
            (self.recast_time(left, right), self.recast_time(right, left))
        } else {
            (left, right)
        };
        let (left, right) = match op {
            Compare::Eq | Compare::Ne => self.staged_bit_strings(state, num, left, right),
            _ => (left, right),
        };
        // A number compared with a bit string went through the conversion
        // to it the source wrote, staged once more: `T LW 2; L LW 2; T LW
        // 2; L LW 2; L W#16#F0F0; ==I` for `INT_TO_WORD(DINT_TO_INT(
        // TIME_TO_DINT(t))) = W#16#F0F0` (oracle pr1124f FC24410-FC24415).
        let taken = |value: ValueId, other: ValueId| {
            let bits = matches!(self.nodes[other].ty, Ty::Bits(bits) if bits.compared_as() == num);
            u8::from(bits && self.nodes[value].ty == Ty::Num(num))
        };
        // Two bit strings compare for equality as they are, each staged once
        // by its conversion: `L #ka; T LW 2; A L 0.1; SAVE; L #kb; T LW 4;
        // CLR; A L 0.1; SAVE; L LW 2; L LW 4; <>I` for `INT_TO_WORD(ka) <>
        // INT_TO_WORD(kb)` (oracle cc1125a FC26648).
        let bits = |value: ValueId| matches!(self.nodes[value].ty, Ty::Bits(bits) if bits.compared_as() == num);
        if !(matches!(op, Compare::Eq | Compare::Ne) && bits(left) && bits(right)) {
            self.unstaged_past(state, left, Ty::Num(num), taken(left, right))?;
            self.unstaged_past(state, right, Ty::Num(num), taken(right, left))?;
        }
        if self.kept_next.is_some_and(|kept| self.keeps(kept, right)) {
            self.kept.insert(right);
        }
        let retypes = |side: Side, ty: Ty| {
            let (value, other) = match side {
                Side::Left => (left, right),
                Side::Right => (right, left),
            };
            !self.kept_constant(state, value)
                && !self.staged_char(state, other)
                && self.retype(value, ty).is_some()
        };
        // A conversion the source wrote is its own, on the operand it
        // converts: `L #x; ITD` of `INT_TO_DINT(x)` shows before the
        // `TAK; TAK` ([`Compared::both_converted`]).
        let converted = |side: Side| {
            let value = match side {
                Side::Left => left,
                Side::Right => right,
            };
            matches!(self.nodes[value].value, Value::Convert { .. })
        };
        let constant = |side: Side| {
            let value = match side {
                Side::Left => left,
                Side::Right => right,
            };
            matches!(self.nodes[value].value, Value::Const(_))
        };
        // Two constants of different types the code holds in the accumulators, each stored to a
        // variable before, compare as a literal and a variable, `-7 <>
        // WORD_TO_INT(tmpwo)` is `L W#16#FF; T #tmpwo; L -7; T #a; T #b;
        // TAK; <>I`; the code does not say which of the four is which (the
        // pairwise fuzzer, fz1126s1681 FC21469, lifted as `INT_TO_WORD(b) <>
        // W#16#FF`, which compiles without the TAK).
        let both_held = [left, right].into_iter().all(|value| {
            matches!(self.nodes[value].value, Value::Const(_))
                && self.holder(&state.vars.holders, value).is_some()
        });
        // Of one type and value they are one constant, whoever holds it.
        // A widened constant a variable holds, loaded back as that variable on
        // the other side: `L L#4096; T #tmpdires; L #tmpdires; >=D` is
        // `DINT#4096 >= tmpdires`, where the holder named for both sides,
        // `tmpdires >= tmpdires`, compiles with a PUSH the code lacks
        // (fz1126s1681 FB21291).
        let beside_holder = matches!(self.nodes[left].value, Value::Convert { of, .. }
                if matches!(self.nodes[of].value, Value::Const(_)))
            && matches!(self.nodes[right].value, Value::Load { var, .. }
                if self.holder(&state.vars.holders, left) == Some(var));
        if beside_holder || both_held && self.nodes[left].ty != self.nodes[right].ty {
            return Err(Reason::HeldConstants);
        }
        let ty = Compared {
            op,
            num,
            left: self.nodes[left].ty,
            right: self.nodes[right].ty,
            left_first: self.compared_first(state, left, right),
            argument: self.arguments.contains(&(left, right)) || self.call_argument(left, right),
            retypes: &retypes,
            converted: &converted,
            constant: &constant,
        }
        .ty();
        // A call's result loaded before the other operand is a conversion's
        // argument of a type that compares so; none for INT or REAL ordered.
        if ty == Ty::Num(num) && self.call_argument(left, right) {
            return Err(Reason::CallOrder);
        }
        // A TIME compared by an INT operation is its DINT narrowed, two
        // conversions without code: `L #kx; L #kt; <>I` for
        // `DINT_TO_INT(kx) <> DINT_TO_INT(TIME_TO_DINT(kt))`, the same bytes
        // as DINT_TO_DATE in their place under Scl_SetOKFlag:='n' (oracle
        // tod1126cn FC29047, FC29052; the pairwise fuzzer, fz1126s1641
        // FC20193). Only in a comparison: arithmetic has no such probe.
        let through_dint = |value: ValueId| {
            self.nodes[value].ty == Ty::Time(Temporal::Time) && ty == Ty::Num(Num::Int)
        };
        let left = match through_dint(left) {
            true => left,
            false => self.checked_operand(Some(left), ty)?,
        };
        let right = match through_dint(right) {
            true => right,
            false => self.checked_operand(Some(right), ty)?,
        };
        let marked = self.arguments.contains(&(left, right));
        let (before, after) = (left, right);
        let left = self.narrowed(left, ty)?;
        let right = self.narrowed(right, ty)?;
        // The debug marker `TAK; TAK` follows the pair the code loaded, not
        // the narrowing the text adds to its left: `L #d1; L #i1; TAK; TAK;
        // ==I` is `DINT_TO_INT(d1) = WORD_TO_INT(INT_TO_WORD(i1))`, the
        // mirror of `INT_TO_WORD(i1) = INT_TO_WORD(DINT_TO_INT(d1))`'s
        // `WORD_TO_INT(INT_TO_WORD(i1)) = DINT_TO_INT(d1)` (oracle lnar1204
        // FC39516, FC39524, FC39548; fz1125s1601 FC21143).
        if marked && (before, after) != (left, right) && right == after {
            self.arguments.insert((left, right));
        }
        let left = self.widened_last(state, left, right);
        let right = self.widened_last(state, right, left);
        let left = match self.function_first_compared(state, left, right) {
            true => self.round_trip(left),
            false => left,
        };
        let right = match self.function_last(state, left, right) {
            true => self.round_trip(right),
            false => right,
        };
        state.rlo = Some(self.node(Cond::Compare { op, left, right }));
        state.chain = Some(true);
        Ok(())
    }

    /// Whether the statement after the comparison takes the constant `right`
    /// from ACCU1 as it is: compares it, or stores it into a variable of
    /// its type (one of another type, a CHAR for a BYTE literal, holds the
    /// constant as that type, [`Self::kept_after_store`]).
    fn keeps(&self, kept: Kept, right: ValueId) -> bool {
        if !matches!(self.nodes[right].value, Value::Const(_)) {
            return false;
        }
        match kept {
            Kept::Stored(Cell::Var(var)) => self.frame.value_ty(var) == Some(self.nodes[right].ty),
            Kept::Stored(_) => false,
            Kept::Compared => true,
        }
    }

    /// Whether ACCU1 keeps the constant `value` across statements: a store
    /// wrote it, or the statement after the comparison that loaded it takes
    /// it from there ([`Kept`]). SCL takes such a constant from ACCU1 only
    /// as the literal it loaded, so it retypes to nothing: `ob := B#16#12;
    /// b := B#16#12 <> CHAR_TO_BYTE(c)` is `L B#16#12; T #ob; L #c; <>I`,
    /// while `'$12' <> c` loads `B#16#12` again; `b := CHAR_TO_BYTE(c) =
    /// B#16#7E; tb := B#16#7E` is `L #c; L B#16#7E; ==I; = #b; T #tb`,
    /// while `c = '~'` has `L B#16#7E` before the store (the pairwise
    /// fuzzer, seed 1603's FC20120 and seed 1611's FC20434 against their
    /// recompiles). The store counts for an FC's formal too, whose value
    /// the compiler does not hold ([`Frame::held_after_store`]), as the
    /// constant is no variable's (seed 1604's FC20131).
    fn kept_constant(&self, state: &State, value: ValueId) -> bool {
        matches!(self.nodes[value].value, Value::Const(_))
            && (self.kept.contains(&value)
                || state.vars.holders.values().any(|&held| held == value))
    }

    /// Whether unoptimized code staged the CHAR `value` for a conversion
    /// without code, which a constant it is compared with then names as its
    /// literal's own type: `CHAR_TO_BYTE(c) <> B#16#7E` is `L #c; T LB 27; L
    /// LB 27; L B#16#7E; <>I`, `c <> '~'` `L #c; L B#16#7E; <>I` (the
    /// pairwise fuzzer, seed 1611's FB20407 against its recompile).
    fn staged_char(&self, state: &State, value: ValueId) -> bool {
        self.unoptimized
            && self.nodes[value].ty == Ty::Char
            && self
                .stagings(state, value)
                .is_some_and(|times| times % 2 == 1)
    }

    /// Whether the code loads the left operand first. A value a store holds
    /// in ACCU1 and a bare right operand reads from there is never loaded:
    /// the left operand's load pushes it to ACCU2 and `TAK` brings it back,
    /// so the left one is the loaded one and a conversion is its, while a
    /// conversion's argument is loaded again (`kv := WORD_BCD_TO_INT(kxs);
    /// IF WORD_TO_INT(kys) = kv` is `T #kv; L #kys; TAK; ==I`, and `kys =
    /// INT_TO_WORD(kv)` has `L #kv` first; oracle lift800 FB18983, FB19007,
    /// FC19047 against their recompile c10e). Only with the option: without
    /// it the held operand is loaded again and the order is the code's
    /// (fz1119n743 FB20386, fz1120s1351 FC20481 compile equal as they are).
    fn compared_first(&self, state: &State, left: ValueId, right: ValueId) -> bool {
        let held = |value: ValueId| self.holder(&state.vars.holders, value).is_some();
        let loaded = matches!(self.nodes[left].value, Value::Load { .. });
        if self.debug_info && held(right) && !held(left) && loaded {
            return true;
        }
        self.loaded_first(left, right)
    }

    /// An operand widened to REAL after a composite other operand is the
    /// source's implicit widening: the compiler evaluates the composite
    /// operand first and widens the variable in its turn, `L #ra; L
    /// 2.000000e+01; -R; L #ii; ITD; DTR; TAK; <=R` for `ii <= ra - 20.0`
    /// (oracle lift600 FB13736, FB13741-FB13744, FC13745; lift601 FB13760,
    /// FB13761), also without Scl_OptimizeObjectCode (FB13758) and for a
    /// spilled sum, `L LW 2; ITD; DTR; TAK` for `ii + 1 <= ..` (lift600
    /// FB13747). A conversion function runs before the other operand, `L
    /// #ii; ITD; DTR; L #ra; TAK; T LD 2; ..` for `DINT_TO_REAL(INT_TO_DINT(
    /// ii)) <= ra - 20.0` (FB13737, FB13738, FB13746; lift601 FB13752,
    /// FB13753, FB13759). Next to a plain variable both are `L #ii; ITD;
    /// DTR` first (lift601 FB13748, FB13749, FB13751) and stay functions.
    /// Only the part of the chain after the other operand is implicit: `L
    /// #ii; ITD; L #ra; TAK; T LD 2; ..; L LD 2; DTR; TAK` is
    /// `INT_TO_DINT(ii) <= ra - 20.0` (lift600 FB13738).
    pub(super) fn widened_last(
        &mut self,
        state: &State,
        widened: ValueId,
        other: ValueId,
    ) -> ValueId {
        let Value::Convert {
            convert: top @ (Convert::DIntToReal | Convert::IntToReal | Convert::IntToDInt),
            of,
            syntax: Syntax::Function,
        } = self.nodes[widened].value
        else {
            return widened;
        };
        // A constant's widening is a function the compiler folded, `L L#7`
        // for `DINT_TO_REAL(7)`, which an implicit `7` would load as `L 7;
        // ITD; DTR`; Scl_SetOKFlag copies the flag after it (oracle lift509
        // FB11882, lift568 FC13315, lift580 FC13409).
        // A converted variable on the other side is no composite operand
        // any probe settles: `DINT_TO_REAL(da) <> DINT_TO_REAL(db)` stays
        // (oracle lift426 FC10047, lift429 FC10107). Nor is a sum a
        // variable holds, the plain variable it was stored to: `tr := ra
        // + tr; IF tr < INT_TO_REAL(ia)` is `+R; ..; T #tr; L #ia; ITD;
        // DTR; CLR; A L 8.1; SAVE; <R`, the implicit `tr < ia` lacks the
        // copy of the flag (oracle lift652 FC1551-FC1553, FB1556; the
        // pairwise fuzzer found it, seed 32's FC20060).
        if widened < other
            || self.origin(other) == other
            || matches!(self.nodes[other].value, Value::Convert { .. })
            || self.holder(&state.vars.holders, widened).is_some()
            || self.holder(&state.vars.holders, other).is_some()
            || matches!(self.nodes[self.unwidened(of)].value, Value::Const(_))
        {
            return widened;
        }
        let of = match self.nodes[of].value {
            Value::Convert {
                convert: Convert::IntToDInt,
                of: base,
                syntax: Syntax::Function,
            } if top == Convert::DIntToReal && of > other => {
                self.convert(Convert::IntToDInt, base, Syntax::Implicit)
            }
            _ => of,
        };
        self.convert(top, of, Syntax::Implicit)
    }

    /// Whether `id` is a comparison whose right operand the scratch area
    /// holds.
    pub(super) fn compares_with_spill(&self, state: &State, id: CondId) -> bool {
        match self.conds[id] {
            Cond::Compare { right, .. } => self.spilled(state, right),
            _ => false,
        }
    }

    /// The condition as SCL. A bit prints as its variable while the
    /// variable holds it, like a value.
    ///
    /// A condition spilled in the statement in progress prints as the
    /// variables were when the code spilled it ([`super::Statement`]).
    pub(super) fn cond(&self, vars: &Vars, id: CondId, uses: &mut Uses) -> Result<Expr, Reason> {
        let spilled = self
            .statement
            .as_ref()
            .and_then(|statement| statement.spilled.get(&id));
        match spilled {
            Some(&moment) => self.cond_now(self.as_of(vars, moment), id, uses),
            None => self.cond_now(vars, id, uses),
        }
    }

    pub(super) fn cond_now(
        &self,
        vars: &Vars,
        id: CondId,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        if let Cond::Const(value) = self.conds[id] {
            return Ok(Expr::Bool(value));
        }
        // The RLO after `= v` is `v`, as ACCU1 after `T v` (oracle lift12
        // FC 1986: `x := b[2]; IF x` tests the RLO of `= #x`).
        if let Some(var) = self.holder(&vars.bit_holders, id) {
            return Ok(Expr::Var(self.frame.name(var).to_owned()));
        }
        self.cond_value(vars, id, uses)
    }

    /// The condition as SCL without the variable holding it.
    fn cond_value(&self, vars: &Vars, id: CondId, uses: &mut Uses) -> Result<Expr, Reason> {
        match self.conds[id] {
            Cond::Bit { var, version } if vars.version(Key::Var(var)) == version => {
                return Ok(Expr::Var(self.frame.name(var).to_owned()));
            }
            Cond::Element { access, version } => return self.element(vars, access, version, uses),
            _ => {}
        }
        match self.conds[id] {
            Cond::Entry(ref expr) => Ok(expr.clone()),
            Cond::Const(_) | Cond::Bit { .. } | Cond::Element { .. } => Err(Reason::StaleValue),
            Cond::Call(call) => Ok(self.invoke(call, uses)),
            Cond::ToBool { bits, of } => Ok(Expr::Call {
                name: bits.to_bool(),
                args: vec![self.expr(vars, of, uses)?],
            }),
            Cond::Out { .. } => Err(Reason::CallOutput),
            // A constant compared with itself is the one a variable holds
            // and the one pushed for it, a CASE label against a selector
            // just set to it: `L 0; T #ti; PUSH; ==I; T LW 24` for `ti := 0;
            // CASE ti OF 0: ..`, where another selector is `L #ti; L 0; TAK;
            // ==I` (oracle lift697 FC15533-FC15536; the pairwise fuzzer,
            // seed 230's FC20605).
            Cond::Compare { op, left, right }
                if left == right && matches!(self.nodes[left].value, Value::Const(_)) =>
            {
                Ok(binary(
                    compare_op(op),
                    self.expr(vars, left, uses)?,
                    self.operand(vars, right, uses)?,
                ))
            }
            Cond::Compare { op, left, right } => {
                let (left, right) = self.compared_pair(vars, left, right, uses)?;
                Ok(binary(compare_op(op), left, right))
            }
            Cond::Not(inner) => Ok(Expr::Not(Box::new(self.operand_cond(vars, inner, uses)?))),
            Cond::Equal {
                negate,
                left,
                right,
            } => Ok(binary(
                if negate { BinOp::Ne } else { BinOp::Eq },
                self.cond(vars, left, uses)?,
                self.cond(vars, right, uses)?,
            )),
            Cond::Logic { op, left, right } => {
                let op = match op {
                    Logic::And => BinOp::And,
                    Logic::Or => BinOp::Or,
                    Logic::Xor => BinOp::Xor,
                };
                let (left, right) = self.logic_operands(vars, left, right, uses)?;
                Ok(binary(op, left, right))
            }
        }
    }

    /// Both operands of bit logic. Right after `= v` the RLO is both `v`
    /// and the value assigned, and the compiler takes it for either
    /// operand: `ob := ib; ob := ob OR (ib & ob)` is `A #ib; = #ob; ..; =
    /// L 38.2; A L 38.2; A #ob; O #ob` (the pairwise fuzzer, seed 42's
    /// FB20048). Both printed as `ob` would be `ob AND ob`, which only
    /// Scl_CreateDebugInfo computes: the operand that is not `v` itself
    /// prints as its value, as for ACCU1 after `T v` ([`Self::operands`]).
    fn logic_operands(
        &self,
        vars: &Vars,
        left: CondId,
        right: CondId,
        uses: &mut Uses,
    ) -> Result<(Expr, Expr), Reason> {
        let left_expr = self.operand_cond(vars, left, uses)?;
        let right_expr = self.operand_cond(vars, right, uses)?;
        let Expr::Var(name) = &left_expr else {
            return Ok((left_expr, right_expr));
        };
        if left_expr != right_expr {
            return Ok((left_expr, right_expr));
        }
        let own = |id: CondId| match self.conds[id] {
            Cond::Bit { var, version } => {
                self.frame.name(var) == name && vars.version(Key::Var(var)) == version
            }
            _ => false,
        };
        match (own(left), own(right)) {
            (true, false) => Ok((left_expr, self.cond_value(vars, right, uses)?)),
            (false, true) => Ok((self.cond_value(vars, left, uses)?, right_expr)),
            _ => Ok((left_expr, right_expr)),
        }
    }

    /// An operand of a logic operation: a constant a variable holds is that
    /// variable, as SCL folds a constant operand, `ab := TRUE; cb := (NOT
    /// ab) XOR (NOT x)` is `SET; = #ab; NOT; = L 12.2; ..`, `(NOT TRUE) XOR
    /// (NOT x)` is `A #x; NOT` (oracle lift644 FC1421, FC1422, FALSE FC1427;
    /// the pairwise fuzzer, seed 27's FC20020). Assigned, the constant
    /// is the same code, `ab := TRUE; cb := ab` and `cb := TRUE` are both
    /// `= #ab; = #cb` (FC1423, FC1424). So is a jump's condition, as SCL
    /// folds an IF on a constant: `outbo4 := (NOT x) & (x XOR x); IF outbo4
    /// THEN` is `CLR; = #outbo4; JCN` (the pairwise fuzzer, seed 111's
    /// FB20352).
    pub(super) fn operand_cond(
        &self,
        vars: &Vars,
        id: CondId,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        if let Cond::Const(_) = self.conds[id]
            && let Some(var) = self.holder(&vars.bit_holders, id)
        {
            return Ok(Expr::Var(self.frame.name(var).to_owned()));
        }
        self.cond(vars, id, uses)
    }

    /// The content of a bracket that is BOOL `a = b`, `(a AND b) OR (NOT a
    /// AND NOT b)`, or `a <> b`, `(a AND NOT b) OR (NOT a AND b)`; `a` and
    /// `b` are single reads, of a variable, of a spill or of an element.
    /// An element's pointer computed once before the bracket starts before
    /// `NOT a`, which puts it first in the second term ([`Self::element_first`],
    /// oracle lift103 FC 3140, `s.b <> DB3120.arr[i].x`).
    fn equality(&self, id: CondId) -> Option<Cond> {
        let Cond::Logic {
            op: Logic::Or,
            left,
            right,
        } = self.conds[id]
        else {
            return None;
        };
        let (a, b) = self.conjuncts(left)?;
        let (first, second) = self.conjuncts(right)?;
        // A spilled operand is taken for the left one ([`Leaf::Spilled`]),
        // but here the code checks the operands in the source's order:
        // `ba <> (ra > rb)` is `>R; = L 0.2; CLR; O(; A #ba; AN L 0.2; O;
        // AN #ba; A L 0.2; )`, `(ra > rb) <> ba` `O(; A L 0.2; AN #ba; ..`
        // (oracle lift593 FC13621, FC13624, FC13625).
        self.equal_terms(a, b, first, second)
            .or_else(|| self.equal_terms(a, b, second, first))
            .or_else(|| self.equal_terms(b, a, first, second))
            .or_else(|| self.equal_terms(b, a, second, first))
    }

    /// `a AND b` and `na AND nb` as the two terms of `=` or `<>`.
    fn equal_terms(&self, a: CondId, b: CondId, na: CondId, nb: CondId) -> Option<Cond> {
        let same = |x: Option<CondId>, y: Option<CondId>| match (x, y) {
            (Some(x), Some(y)) => self.same(x, y),
            _ => false,
        };
        if !same(Some(a), self.inverted(na)) {
            return None;
        }
        let (negate, b) = if same(Some(b), self.inverted(nb)) {
            (false, b)
        } else if same(self.inverted(b), Some(nb)) {
            (true, nb)
        } else {
            return None;
        };
        Some(Cond::Equal {
            negate,
            left: a,
            right: b,
        })
    }

    fn conjuncts(&self, id: CondId) -> Option<(CondId, CondId)> {
        match self.conds[id] {
            Cond::Logic {
                op: Logic::And,
                left,
                right,
            } => Some((left, right)),
            _ => None,
        }
    }

    fn inverted(&self, id: CondId) -> Option<CondId> {
        match self.conds[id] {
            Cond::Not(inner) => Some(inner),
            _ => None,
        }
    }

    /// Two reads of one operand: the same spill, one variable version, or
    /// one element of one array version.
    fn same(&self, x: CondId, y: CondId) -> bool {
        x == y
            || match (&self.conds[x], &self.conds[y]) {
                (Cond::Bit { var: v, version: n }, Cond::Bit { var: w, version: m }) => {
                    v == w && n == m
                }
                (
                    Cond::Element {
                        access: a,
                        version: n,
                    },
                    Cond::Element {
                        access: b,
                        version: m,
                    },
                ) => n == m && self.same_access(*a, *b),
                _ => false,
            }
    }
    /// Two accesses to the same element. Every `OPN` of a DB makes a value
    /// of its own, so a DB is the same when its number is: `x <> y` of two
    /// absolute bits is `O(; A DBX [AR1,P#0.0]; ..; AN DIX [AR1,P#0.0]; O;
    /// ..; AN DBX [AR1,P#0.0]; ..; A DIX [AR1,P#0.0]; )`, each bit read
    /// twice through the DB opened once (oracle lift602 FC13765).
    fn same_access(&self, a: AccessId, b: AccessId) -> bool {
        let (a, b) = (&self.accesses[a], &self.accesses[b]);
        let region = |access: &Access| match access.base {
            Base::Absolute {
                region: Region::Db(db),
                width,
            } => match self.nodes[db].value {
                Value::Const(literal) => Some((literal, width)),
                _ => None,
            },
            _ => None,
        };
        a == b || a.subscripts == b.subscripts && region(a).is_some() && region(a) == region(b)
    }
}

fn binary(op: BinOp, left: Expr, right: Expr) -> Expr {
    Expr::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    }
}

fn compare_op(op: Compare) -> BinOp {
    match op {
        Compare::Eq => BinOp::Eq,
        Compare::Ne => BinOp::Ne,
        Compare::Gt => BinOp::Gt,
        Compare::Lt => BinOp::Lt,
        Compare::Ge => BinOp::Ge,
        Compare::Le => BinOp::Le,
    }
}

/// How a bit operand was evaluated, which says on which side of the
/// operation the source has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Leaf {
    /// The spilled RLO of the terms before, the left operand: in `a AND b
    /// OR c AND d` the code is `A a; A b; = L 0.2; A c; A d; O L 0.2`
    /// (oracle FC 1754). Without `Scl_OptimizeObjectCode` the operands
    /// are checked in the source's order, a composite one spilled first:
    /// `= L 18.2; ..; = L 18.3; A L 18.2; O L 18.3` (oracle lift504
    /// FB11720, lift480 FC11189's CASE range), `tmpbo9 XOR r <= s` `<=R;
    /// = L 34.2; A #tmpbo9; X L 34.2` (lift480 FC11192), `b & (c & d)`
    /// `A #c; A #d; = L 30.2; A #b; A L 30.2` (lift496 FC11491).
    Spilled,
    /// Computed ahead of its turn: the left operand when it was computed
    /// before a composite operand checked first ([`Machine::element_first`]).
    /// An element through AR1, an absolute bit through AR1 (`DB3040.DX[i,
    /// 0] AND NOT DB3040.DX[i, 1]` checks the second first, lift97h FC
    /// 3060), and a BOOL a call left in a scratch bit: the call runs where
    /// the source has it, `f(..) AND a > 1` is `UC ..; ..; >I; A L 0.2`,
    /// `a > 1 AND f(..)` `>I; ..; = L 0.2; UC ..; A L 0.2; A L 0.3`, and `c
    /// AND f(..)` `UC ..; A #c; A L 0.2` (lift112 FB 3231, FB 3236, lift107
    /// FB 3186).
    Early,
    /// Checked in its turn, the right operand.
    InTurn,
}

impl Leaf {
    fn of(state: &State, cell: BitCell) -> Leaf {
        match cell {
            BitCell::Scratch { byte, bit } => match state.scratch_bits.get(&(byte, bit)) {
                Some(ScratchBit {
                    by: Writer::Call, ..
                }) => Leaf::Early,
                _ => Leaf::Spilled,
            },
            BitCell::Element(Element {
                at: At::Pointer, ..
            })
            | BitCell::Through(Through { indexed: true, .. }) => Leaf::Early,
            BitCell::Var(_) | BitCell::Element(_) | BitCell::Through(_) => Leaf::InTurn,
        }
    }
}
