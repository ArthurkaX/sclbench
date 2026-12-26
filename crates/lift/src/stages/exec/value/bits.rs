//! Bit strings in the accumulators: word logic, NOT and the masks that
//! narrow and widen BYTE, WORD and DWORD (oracle lift29), shifts and the
//! conversions between a BOOL and a bit string (lift30).

use super::{Machine, Syntax, Value, ValueId, logic::Cond, recover::logic_bin_op, state::State};
use crate::{
    error::Reason,
    machine::{Bits, Convert, Literal, Logic, Masked, Num, Shift, ShiftCount, Ty},
};
use sclbench_mc7::Width;

impl Machine<'_> {
    /// `AW`, `OD`: ACCU2 op ACCU1. A word operation of two BYTEs is one of
    /// BYTEs (FC 2182 `b OR c` is `L #b; L #c; OW`), as of a BYTE and a
    /// BOOL's 0 or 1 (lift30 FC 2209 `BOOL_TO_BYTE(a) AND c`); any other
    /// operand takes the operation's type, an INT by INT_TO_WORD (FC 2190),
    /// a widened BYTE by BYTE_TO_WORD; a CHAR is a BYTE by CHAR_TO_BYTE,
    /// `CHAR_TO_BYTE(c) XOR B#16#1` is `L #c; L B#16#1; XOW` (the pairwise
    /// fuzzer, seed 64's FB20078). A spilled left operand comes back in
    /// ACCU1 ([`Machine::source_order`]).
    pub(super) fn bit_logic(
        &mut self,
        state: &mut State,
        op: Logic,
        width: Width,
    ) -> Result<(), Reason> {
        if op == Logic::Or && width == Width::Dword && self.text_join(state).is_some() {
            return Ok(());
        }
        let accu2 = state.accu2.ok_or(Reason::UnknownState)?;
        let accu1 = state.accu1.ok_or(Reason::UnknownState)?;
        let (left, right) = self.source_order(state, accu2, accu1);
        let byte = Ty::Bits(Bits::Byte);
        let types = [self.nodes[left].ty, self.nodes[right].ty];
        let bytes = types
            .iter()
            .all(|&ty| [byte, Ty::Char, Ty::FromBool].contains(&ty))
            && types.iter().any(|&ty| ty == byte || ty == Ty::Char);
        let ty = match width {
            Width::Word if bytes => byte,
            Width::Word => Ty::Bits(Bits::Word),
            Width::Dword => Ty::Bits(Bits::DWord),
            Width::Bit | Width::Byte => return Err(Reason::Mixed),
        };
        let left = self.narrowed(self.held_whole(left, ty), ty)?;
        let right = self.narrowed(self.held_whole(right, ty), ty)?;
        self.mark_reused_in_chain(logic_bin_op(op), left, right);
        state.accu1 = Some(self.value(Value::BitLogic { op, left, right }, ty));
        Ok(())
    }

    /// The value a narrowing without code stored, which ACCU1 still holds
    /// whole, where only it is of a type the logic takes: `ki :=
    /// DINT_TO_INT(kd); kz := DINT_TO_DWORD(kd) OR kx` is `L #kd; T #ki; L
    /// #kx; OD` in an FB (oracle lift694 FB15367, FB15371, FB15375; the
    /// pairwise fuzzer, seed 191's FB20332).
    pub(super) fn held_whole(&self, value: ValueId, ty: Ty) -> ValueId {
        match self.nodes[value].value {
            Value::Convert {
                of,
                syntax: Syntax::Held,
                ..
            } if Convert::implicit(self.nodes[value].ty, ty).is_err()
                && Convert::implicit(self.nodes[of].ty, ty).is_ok() =>
            {
                of
            }
            _ => value,
        }
    }

    /// `AW W#16#FF`, `AD DW#16#FFFF`: a conversion ([`Convert::masked`]).
    pub(super) fn mask(
        &mut self,
        state: &mut State,
        width: Width,
        ones: u32,
    ) -> Result<(), Reason> {
        if self.text_mask(state, width, ones).is_some() {
            return Ok(());
        }
        let of = state.accu1.ok_or(Reason::UnknownState)?;
        let of = self.held(state, of)?;
        let of = self.mask_operand(of, width, ones)?;
        // Unoptimized INT_TO_BYTE stages its INT_TO_WORD before the mask,
        // INT_TO_CHAR masks the INT as it comes; the CHAR's CHAR_TO_BYTE or
        // CHAR_TO_INT follows from its use, `L #i; AW W#16#FF; T LB 15; L
        // LB 15; T #b` for `CHAR_TO_BYTE(INT_TO_CHAR(i))` (oracle lift678
        // FC14759, FC14744).
        if self.unoptimized
            && width == Width::Word
            && ones == 0xFF
            && self.nodes[of].ty == Ty::Num(Num::Int)
            && self.stagings(state, of) == Some(0)
        {
            state.accu1 = Some(self.convert(Convert::IntToChar, of, Syntax::Function));
            return Ok(());
        }
        let masked = Convert::masked(self.nodes[of].ty, width, ones).ok_or(Reason::Mixed)?;
        state.accu1 = Some(match masked {
            Masked::Convert(convert) => self.convert(convert, of, Syntax::Function),
            Masked::Retyped(ty) => {
                let retyped = self.retyped(of, ty);
                if matches!(ty, Ty::Widened(_)) {
                    self.held_again(state, of, retyped);
                }
                retyped
            }
            Masked::Rewidened { convert, bits } => {
                let converted = self.convert(convert, of, Syntax::Function);
                self.retyped(converted, Ty::Widened(bits))
            }
        });
        Ok(())
    }

    /// What the mask takes, read as the type its own mask names: a DINT, a
    /// CHAR or a DWORD masked by a word is the codeless narrowing to INT or
    /// WORD, and a BYTE widened by such a mask its widenings.
    fn mask_operand(&mut self, of: ValueId, width: Width, ones: u32) -> Result<ValueId, Reason> {
        // A DINT masked by a word operation is its DINT_TO_INT, which is no
        // code: `BYTE_TO_WORD(INT_TO_BYTE(DINT_TO_INT(d)))` is `L #d; AW
        // W#16#FF; AD DW#16#FF` (oracle lift459 FC10565).
        if width == Width::Word && self.nodes[of].ty == Ty::Num(Num::DInt) {
            return self.narrowed(of, Ty::Num(Num::Int));
        }
        // A CHAR masked likewise is its CHAR_TO_INT, which is no code:
        // `INT_TO_CHAR(CHAR_TO_INT(c))` is `L #c; AW W#16#FF` (the pairwise
        // fuzzer, seed 64's FC20119).
        if width == Width::Word && self.nodes[of].ty == Ty::Char {
            return self.narrowed(of, Ty::Num(Num::Int));
        }
        // A DWORD is its DWORD_TO_WORD: `WORD_TO_BYTE(DWORD_TO_WORD(dw))`
        // is `L #dw; PUSH; AD DW#16#FFFF0000; ..; AW W#16#FF` (oracle
        // lift669b FC14327).
        if width == Width::Word && self.nodes[of].ty == Ty::Bits(Bits::DWord) {
            return self.narrowed(of, Ty::Bits(Bits::Word));
        }
        // A BYTE widened by its mask is its BYTE_TO_WORD under a word's mask:
        // `WORD_TO_BYTE(BYTE_TO_WORD(b))` is `L #b; AD DW#16#FF; AW W#16#FF`
        // (the pairwise fuzzer, seed 71's FB20037).
        if width == Width::Word && self.nodes[of].ty == Ty::Widened(Bits::Byte) {
            return self.narrowed(of, Ty::Bits(Bits::Word));
        }
        // A CHAR masked to a byte is its CHAR_TO_BYTE, which is no code,
        // under the mask of the BYTE's BYTE_TO_CHAR or BYTE_TO_WORD:
        // `BYTE_TO_CHAR(CHAR_TO_BYTE(c))` is `L #c; AD DW#16#FF`, with the
        // OK flag `L #c; SAVE; AD DW#16#FF` (oracle lift672 FC14410,
        // FC14413, FC14416, FC14419; the pairwise fuzzer, seed 70's
        // FC20104).
        if width == Width::Dword && ones == 0xFF && self.nodes[of].ty == Ty::Char {
            return self.narrowed(of, Ty::Bits(Bits::Byte));
        }
        Ok(of)
    }

    /// `INVI`, `INVD`: NOT of the bit string of the width. NOT of a BYTE is
    /// `INVI` and a mask (FC 2183); an INT is INT_TO_WORD.
    pub(super) fn invert(&mut self, state: &mut State, width: Width) -> Result<(), Reason> {
        let of = state.accu1.ok_or(Reason::UnknownState)?;
        let (of, ty) = match (width, self.nodes[of].ty) {
            (Width::Word, Ty::Bits(Bits::Byte)) => (of, Ty::Inverted),
            (Width::Word, _) => (
                self.narrowed(of, Ty::Bits(Bits::Word))?,
                Ty::Bits(Bits::Word),
            ),
            (Width::Dword, _) => (
                self.narrowed(of, Ty::Bits(Bits::DWord))?,
                Ty::Bits(Bits::DWord),
            ),
            (Width::Bit | Width::Byte, _) => return Err(Reason::Mixed),
        };
        state.accu1 = Some(self.value(Value::Not(of), ty));
        Ok(())
    }

    /// The same expression as a value of another type.
    fn retyped(&mut self, of: ValueId, ty: Ty) -> ValueId {
        let value = self.nodes[of].value.clone();
        self.value(value, ty)
    }

    /// The variable a widened value's source still holds holds the widening
    /// too: a mask without conversion leaves the bits in ACCU1, so the use
    /// that widens them loads nothing, `tmpby := INT_TO_BYTE(n); outwo :=
    /// ROR(IN := BYTE_TO_WORD(tmpby), N := 6)` is `L #n; AW W#16#FF; T
    /// #tmpby; AD DW#16#FF; ..`, where the widening is the stored variable
    /// and not `INT_TO_BYTE(n)` again; a TEMP only, an FC's IN_OUT is
    /// loaded again (oracle lift733c FC16519-FC16528, lift733b; the
    /// pairwise fuzzer, seed 531's FC20497; lift667b FC14288 is the reload
    /// the comparison needs).
    fn held_again(&self, state: &mut State, of: ValueId, retyped: ValueId) {
        if let Some(var) = self.holder(&state.vars.holders, of) {
            state.vars.holders.insert(var, retyped);
        }
    }

    /// SHL, SHR, ROL or ROR of the bit string in ACCU1 by `count` or by
    /// the INT in ACCU2.
    pub(super) fn shift(
        &mut self,
        state: &mut State,
        shift: Shift,
        bits: Bits,
        count: ShiftCount,
    ) -> Result<(), Reason> {
        if let (Shift::Shl | Shift::Shr, ShiftCount::Const(by)) = (shift, count)
            && bits == Bits::Word
            && self.text_shift(state, shift, by).is_some()
        {
            return Ok(());
        }
        let of = state.accu1.ok_or(Reason::UnknownState)?;
        let of = self.narrowed(of, Ty::Bits(bits))?;
        let count = match count {
            ShiftCount::Const(count) => {
                self.value(Value::Const(Literal::Int(count.into())), Ty::Num(Num::Int))
            }
            ShiftCount::Accu2 => state.accu2.ok_or(Reason::UnknownState)?,
            ShiftCount::Consumed => state.accu2.take().ok_or(Reason::UnknownState)?,
        };
        let count = self.narrowed(count, Ty::Num(Num::Int))?;
        let value = self.value(Value::Shift { shift, of, count }, Ty::Bits(bits));
        state.accu1 = Some(value);
        Ok(())
    }

    /// The RLO as a bit string's 0 or 1, loaded into ACCU1. `JC` ends the
    /// chain and leaves the RLO set.
    pub(super) fn bool_as_bits(&mut self, state: &mut State) -> Result<(), Reason> {
        if !state.nest.is_empty() {
            return Err(Reason::LogicChain);
        }
        let rlo = self.full(state)?;
        Machine::reset(state, true);
        let value = self.value(Value::FromBool(rlo), Ty::FromBool);
        state.accu2 = state.accu1.replace(value);
        Ok(())
    }

    /// The lowest bit of the bit string in ACCU1 as the first term of a new
    /// chain; `SRW 1` leaves the rest of it in ACCU1.
    pub(super) fn bits_as_bool(&mut self, state: &mut State) -> Result<(), Reason> {
        let value = state.accu1.take().ok_or(Reason::UnknownState)?;
        let Ty::Bits(bits) = self.nodes[value].ty else {
            return Err(Reason::Mixed);
        };
        if !state.nest.is_empty() {
            return Err(Reason::LogicChain);
        }
        let cond = self.node(Cond::ToBool { bits, of: value });
        Machine::reset(state, false);
        state.rlo = Some(cond);
        state.chain = Some(true);
        Ok(())
    }
}
