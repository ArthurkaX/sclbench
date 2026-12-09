//! The scratch area: a `T LW n` spill and what a later write of the words
//! makes stale — the spills, the staged pointers and the ANYs that overlap
//! them. `span` and `bytes` say where a cell of a width lies, `fits` which
//! values a cell of that width holds.

use super::{
    Machine, State, Syntax, Value, ValueId,
    any::ANY,
    call::{DATETIME_RESULT, TEXT_RESULT},
};
use crate::{
    error::Reason,
    machine::{Bits, Convert, Num, Temporal, Ty},
};
use sclbench_mc7::Width;
use std::ops::Range;

/// The bytes of a STRUCT's pointer: the DB number and the area pointer.
pub(super) const POINTER: u16 = 6;

impl Machine<'_> {
    /// The REAL a ROUND narrowed into a word without staging its DINT first:
    /// unoptimized `x := REAL_TO_INT(r)` is `RND; T LW 8; L LW 8`, where
    /// `DINT_TO_INT(ROUND(r))` stages the DINT, `RND; T LD 8; L LD 8; T LW
    /// 8; L LW 8` (oracle lift499 FC11550, lift745b FC16893; the mega
    /// upload's FB101 and its recompile). With the option both are `RND`
    /// alone, so only the unoptimized code tells them apart.
    fn unstaged_round(&self, state: &State, value: ValueId) -> Option<ValueId> {
        let Value::Convert {
            convert: Convert::Round,
            of,
            ..
        } = self.nodes[value].value
        else {
            return None;
        };
        let staged = state.scratch.values().any(|spill| spill.value == value);
        (self.unoptimized && !staged).then_some(of)
    }

    /// `T` into the scratch area: the value replaces every spill it overlaps.
    /// A word takes a DINT as DINT_TO_INT, like an INT variable: `CASE
    /// DINT_TO_INT(d)` spills `d` with `T LW 12` (oracle lift8 FC 1904), and
    /// a DWORD as DWORD_TO_WORD (lift38 FC 2364). A
    /// BOOL's 0 or 1 takes the bit string of the cell: `BOOL_TO_BYTE(a) OR
    /// (b AND c)` spills it with `T LB 11` (lift32 FC 2249), BOOL_TO_WORD
    /// with `T LW 12` (lift31h FC 2227).
    pub(super) fn spill(
        &mut self,
        state: &mut State,
        offset: u16,
        width: Width,
        value: ValueId,
    ) -> Result<(), Reason> {
        let value = match (width, self.nodes[value].ty) {
            // A DINT constant a variable holds is that variable, as SCL
            // folds DINT_TO_INT of a constant: `d := 0; FC(a :=
            // DINT_TO_INT(d))` is `L L#0; T #d; ..; TAK; T LW 10`,
            // `DINT_TO_INT(0)` is `L 0` (oracle lift692 FC15223, FC15227;
            // the pairwise fuzzer, seed 164's FC20536).
            (Width::Word, Ty::Num(Num::DInt)) => {
                let value = self.held(state, value)?;
                match self.unstaged_round(state, value) {
                    Some(real) => self.convert(Convert::RealToInt, real, Syntax::Function),
                    None => self.narrowed(value, Ty::Num(Num::Int))?,
                }
            }
            (Width::Word, Ty::Bits(Bits::DWord)) => self.narrowed(value, Ty::Bits(Bits::Word))?,
            // A REAL staged in a word keeps the word the mask left of its
            // bits, as the DWORD above does: `L #xr; T LD 2; ..; L LD 2;
            // PUSH; AD DW#16#FFFF0000; ..; T LW 2` (pr1123u FC23694).
            (Width::Word, Ty::Num(Num::Real)) => self.narrowed(value, Ty::Bits(Bits::Word))?,
            // A TIME staged in a word is the WORD it goes to: `DB1.w :=
            // DINT_TO_WORD(TIME_TO_DINT(t))` unoptimized is `L #t; T LD 40; ..;
            // L LD 40; T LW 40` (the pairwise fuzzer, seed 66's FB20238).
            (Width::Word, Ty::Time(Temporal::Time)) => {
                self.narrowed(value, Ty::Bits(Bits::Word))?
            }
            // A widened BYTE staged in a byte is the CHAR it went for: `c <>
            // BYTE_TO_CHAR(b)` is `L #b; AD DW#16#FF; T LB 35; L #c; L LB 35`
            // (seed 64's FB20104).
            (Width::Byte, Ty::Widened(Bits::Byte)) => self.narrowed(value, Ty::Char)?,
            // A DINT narrowed to a word and staged in a double word again
            // (`L #d; T LW 38; L LW 38; T LD 38`) took its high half back
            // without code: of the conversions without code between a DINT
            // and 16 bits that widen, DATE_TO_DINT is the only one (INT_TO_DINT
            // is `ITD`, WORD_TO_DINT masks), so the narrowing was DINT_TO_DATE:
            // `outdi8 := DATE_TO_DINT(DINT_TO_DATE(outdi8)) + tmpdires` (oracle
            // fz1126s1681 FB20527; fz1125s1601 FC20748).
            (Width::Dword, Ty::Num(Num::Int))
                if self.unoptimized
                    && matches!(
                        self.nodes[value].value,
                        Value::Convert {
                            convert: Convert::DIntToInt,
                            syntax: Syntax::Function,
                            ..
                        }
                    ) =>
            {
                let Value::Convert { of, .. } = self.nodes[value].value else {
                    return Err(Reason::Mixed);
                };
                self.convert(Convert::DIntToDate, of, Syntax::Function)
            }
            (_, Ty::FromBool) => {
                let bits = Bits::of_width(width).ok_or(Reason::Mixed)?;
                self.narrowed(value, Ty::Bits(bits))?
            }
            _ => value,
        };
        if !fits(self.nodes[value].ty, width) {
            return Err(Reason::Mixed);
        }
        let times = match state.scratch.get(&offset) {
            Some(held) if held.value == value && held.width == width => {
                held.times.saturating_add(1)
            }
            _ => 1,
        };
        self.forget_scratch(state, span(offset, bytes(width)));
        self.spills += 1;
        let seq = self.spills;
        state.scratch.insert(
            offset,
            super::state::Spill {
                value,
                width,
                seq,
                times,
                reread: false,
            },
        );
        Ok(())
    }

    /// How many times unoptimized code staged `value` in a scratch cell
    /// beyond the staging of an expression's own result where a function
    /// takes it: a variable is loaded as it is, `INT_TO_CHAR(i)` is `L #i;
    /// AW W#16#FF`, a sum is staged, `INT_TO_CHAR(a + b)` is `+I; T LW 16;
    /// L LW 16; AW W#16#FF`, and each conversion without code between
    /// stages it once more, `INT_TO_BYTE(i)`, INT_TO_WORD's, is `L #i; T LW
    /// 16; L LW 16; AW W#16#FF` (oracle lift678 FC14724-FC14749). A
    /// function's result is loaded from its own cell like a variable, `L
    /// LW 46; T LW 38; L LW 38; ..; AW W#16#FF` for
    /// `INT_TO_BYTE(FC11941(..))` (lift511 FC11951).
    pub(super) fn stagings(&self, state: &State, value: ValueId) -> Option<u8> {
        let times = state
            .scratch
            .values()
            .filter(|spill| spill.value == value)
            .map(|spill| spill.times)
            .max()
            .unwrap_or(0);
        let own = u8::from(!matches!(
            self.nodes[value].value,
            Value::Load { .. } | Value::Element { .. } | Value::Call(_) | Value::Out { .. }
        ));
        times.checked_sub(own)
    }

    /// What a write of the scratch bytes `range` makes stale: the spills
    /// and staged pointers it overlaps, and the bits in it.
    pub(super) fn forget_scratch(&self, state: &mut State, range: Range<u32>) {
        forget_cells(state, &range);
        state
            .scratch_bits
            .retain(|&(byte, _), _| !range.contains(&u32::from(byte)));
    }

    /// What a write of one scratch bit makes stale: the spills and staged
    /// pointers holding its byte; the byte's other bits keep their values.
    pub(super) fn forget_scratch_bit(&self, state: &mut State, byte: u16, bit: u8) {
        forget_cells(state, &span(byte, 1));
        state.scratch_bits.remove(&(byte, bit));
    }
}

/// The scratch bytes from `start`, counted wide so that no offset wraps.
pub(super) fn span(start: u16, len: u16) -> Range<u32> {
    u32::from(start)..u32::from(start) + u32::from(len)
}

fn overlaps(a: &Range<u32>, b: &Range<u32>) -> bool {
    a.start < b.end && b.start < a.end
}

fn forget_cells(state: &mut State, range: &Range<u32>) {
    state
        .scratch
        .retain(|&offset, spill| !overlaps(&span(offset, bytes(spill.width)), range));
    state
        .pointers
        .retain(|&word, _| !overlaps(&span(word, POINTER), range));
    state
        .pointer_places
        .retain(|&word, _| !overlaps(&span(word, POINTER), range));
    state
        .anys
        .retain(|&byte, _| !overlaps(&span(byte, ANY), range));
    state
        .texts
        .retain(|&byte, _| !overlaps(&span(byte, TEXT_RESULT), range));
    state
        .datetimes
        .retain(|&byte, _| !overlaps(&span(byte, DATETIME_RESULT), range));
}

/// Whether a value of type `ty` fills a scratch cell of `width`: one of
/// that width, or a bit string the code widened by its mask, which is a
/// double word, WORD_TO_DINT for a DINT input is `L #w; AD DW#16#FFFF; T
/// LD 8` (oracle lift125h FC 3406). A double word holds a narrower value
/// too, the whole accumulator, which comes back for an operation that
/// reads its low bits: `a[1] + a[k]` of an FC's ARRAY formal keeps `a[1]`
/// in `LD 6` while AR1 moves to `a[k]` (lift128 FC 3430), `w[k] := .. OR
/// w[0]` the WORD it stores (FC 3432), `o[i] := INT_TO_BYTE(i)` the BYTE
/// (lift130 FC 3453). A word holds a byte the same way and a byte the code
/// widened, which its use converts: BYTE_TO_WORD for a WORD input is `L
/// #bb; AD DW#16#FF; T LW 6` (oracle lift124b FC 3409), `CASE
/// BYTE_TO_INT(b)` tests the selector in `LW 2` with `==I` (lift163 FC
/// 3656), `CASE CHAR_TO_INT(c)` spills the CHAR (FC 3657).
pub(super) fn fits(ty: Ty, width: Width) -> bool {
    let cell = ty.scratch_width();
    let held = match ty {
        Ty::Widened(bits) => Some(bits.width()),
        _ => cell,
    };
    cell == Some(width)
        || match width {
            Width::Dword => matches!(cell, Some(Width::Byte | Width::Word)),
            Width::Word => held == Some(Width::Byte),
            Width::Bit | Width::Byte => false,
        }
}

/// The size of a scratch cell in bytes.
pub(super) fn bytes(width: Width) -> u16 {
    match width {
        Width::Bit | Width::Byte => 1,
        Width::Word => 2,
        Width::Dword => 4,
    }
}

#[cfg(test)]
mod scratch_invalidation_tests {
    use super::*;
    use crate::machine::{Cell, Place};

    #[test]
    fn overlapping_scratch_bit_write_invalidates_pointer_place() {
        let mut state = State::default();
        state.pointer_places.insert(10, Place::Cell(Cell::Var(1)));
        state.pointer_places.insert(20, Place::Cell(Cell::Var(2)));

        // A bit write to byte 15 overlaps bytes 10..16 of the staged address.
        forget_cells(&mut state, &span(15, 1));

        assert!(!state.pointer_places.contains_key(&10));
        assert!(state.pointer_places.contains_key(&20));
    }
}
