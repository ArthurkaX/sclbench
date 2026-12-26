//! The steps whose code does more than touch an accumulator: a load and the
//! spill it may read back, the two halves of a `TAK`, the conversions the
//! instruction leaves to the source, a staged pointer. [`Machine::effect`]
//! names them in the order the instructions may come in.

use super::{Machine, State, Syntax, Value, ValueId, logic::TRUE, scratch::span, state::BrOrigin};
use crate::{
    ast::Stmt,
    error::Reason,
    machine::{
        Arith, Bits, Cell, CodelessCopy, Convert, DbRegister, Literal, MathFn, Num, Place, Pointed,
        PointerArea, PointerBase, StagedAddress, StagedDbNumber, Step, Temporal, Ty,
    },
};
use sclbench_mc7::Width;

impl Machine<'_> {
    pub(super) fn load_step(&mut self, state: &mut State, cell: Cell) -> Result<(), Reason> {
        let cell = self.in_copy(state, cell);
        if let Cell::Scratch { offset, .. } = cell
            && self.staged_reload
            && let Some(spill) = state.scratch.get_mut(&offset)
        {
            spill.reread = true;
        }
        let value = match self.load(state, cell) {
            Err(Reason::ArrayIndex) => self
                .whole_element(state, cell)
                .ok_or_else(|| self.stale_stride(state, cell).unwrap_or(Reason::ArrayIndex))?,
            loaded => loaded?,
        };
        if let Cell::Scratch { .. } = cell
            && let Some(before) = state.accu1
            && self.leaf(before)
        {
            self.reloaded_after.insert((value, before));
        }
        if let Cell::Scratch { .. } = cell
            && matches!(self.nodes[value].value, Value::Const(_))
        {
            state.vars.reloaded_in_block.insert(value);
        }
        self.note_piece(state, cell, value);
        state.accu2 = state.accu1.replace(value);
        Ok(())
    }

    pub(super) fn swap_step(&mut self, state: &mut State) -> Result<(), Reason> {
        std::mem::swap(&mut state.accu1, &mut state.accu2);
        if self.operator_swap {
            self.swapped
                .extend(state.accu1.iter().chain(state.accu2.iter()).copied());
        }
        // A constant pushed to ACCU2 and brought back by TAK is no
        // longer held by an FB's VAR_OUTPUT that crossed a branch
        // (fz1119n231 FB20494; oracle lift700, lift701): the
        // constant is the literal, which recompiles to TAK either way.
        // One reloaded from a scratch cell in the block is the
        // value of the cell, a CASE's selector its range test brings
        // back, `L 2; L LW 36; <=I; L 4; TAK` (the pairwise fuzzer,
        // seed 478's FB20288; oracle lift732).
        if let Some(id) = state.accu1
            && matches!(self.nodes[id].value, Value::Const(_))
            && !state.vars.reloaded_in_block.contains(&id)
        {
            state
                .vars
                .holders
                .retain(|var, &mut held| held != id || !state.vars.out_across_branch.contains(var));
        }
        // A constant a variable holds that TAK brings back as a
        // comparison's right operand is that variable: the compiler
        // loads a literal there again, `outin6 := 10; UNTIL outin11 >
        // 10` is `T #outin6; TAK; L 10; >I` (oracle lift434 FB10200),
        // `tmpch13 := 'A'; IF inch19 <> 'A'` is `T #tmpch13; L
        // #inch19; L B#16#41; <>I`, and `IF inch19 <> tmpch13` is `T
        // #tmpch13; L #inch19; TAK; <>I` (the pairwise fuzzer, seed
        // 1162's FC20461, the literal recompiled in fz1121s1151_r). A
        // constant on the left stays, a CASE label (lift433 FB10194),
        // and so does one compared with a constant.
        if self.compares_next
            && let (Some(right), Some(left)) = (state.accu1, state.accu2)
            && matches!(self.nodes[right].value, Value::Const(_))
            && !matches!(self.nodes[left].value, Value::Const(_))
        {
            state.accu1 = Some(self.held(state, right)?);
        }
        Ok(())
    }

    pub(super) fn argument_step(&mut self, state: &mut State) {
        if let (Some(other), Some(argument)) = (state.accu2, state.accu1) {
            self.reloaded_after.insert((other, argument));
            // A CASE label debug compares the same way, `L 1; ..; L
            // #n; TAK; TAK; ==I` (oracle lift501 FC11600, lift238h
            // FB3949): a constant is no conversion's operand.
            if !matches!(self.nodes[other].value, Value::Const(_)) {
                self.arguments.insert((other, argument));
            }
        }
    }

    /// `-x`. `-DWORD_TO_REAL(d)` is `L #d; NEGR` (oracle lift95h FC 3025).
    pub(super) fn negate_step(&mut self, state: &mut State, num: Num) -> Result<(), Reason> {
        // `-ta` of a TIME is `NEGD` (oracle lift86 FC 2865).
        // Unoptimized code stages a TIME's TIME_TO_DINT before the
        // negation, `-TIME_TO_DINT(t)` is `L #t; T LD 34; L LD 34;
        // NEGD` (the pairwise fuzzer, seed 390's FC20626).
        if let Some(of) = state.accu1
            && self.unoptimized
            && num == Num::DInt
            && self.nodes[of].ty == Ty::Time(Temporal::Time)
            && self.stagings(state, of) == Some(1)
        {
            state.accu1 = Some(self.convert(Convert::TimeToDInt, of, Syntax::Function));
        }
        let ty = match state.accu1.map(|of| self.nodes[of].ty) {
            Some(time @ Ty::Time(Temporal::Time)) if num == Num::DInt => time,
            _ => Ty::Num(num),
        };
        let of = self.checked_operand(state.accu1, ty)?;
        let of = self.narrowed(of, ty)?;
        state.accu1 = Some(self.value(Value::Negate(of), ty));
        Ok(())
    }

    pub(super) fn abs_step(&mut self, state: &mut State, num: Num) -> Result<(), Reason> {
        let ty = Ty::Num(num);
        let of = self.checked_operand(state.accu1, ty)?;
        let of = self.narrowed(of, ty)?;
        if num == Num::Real
            && let Some(en) = self.take_enable(state)
        {
            let func = MathFn::Abs;
            state.accu1 = Some(self.value(
                Value::Math {
                    func,
                    of,
                    en: Some(en),
                },
                ty,
            ));
            return Ok(());
        }
        state.accu1 = Some(self.value(Value::Abs(of), ty));
        // The template's jump leaves the RLO set and a new chain
        // ahead, and its constant in ACCU2.
        if num != Num::Real {
            state.accu2 = None;
            Machine::reset(state, true);
        }
        Ok(())
    }

    /// ABS of a folded constant ([`Step::FoldedAbs`]): no code ran, so the
    /// machine state stays as it is.
    pub(super) fn folded_abs_step(&mut self, state: &mut State, num: Num) -> Result<(), Reason> {
        let ty = Ty::Num(num);
        let of = self.checked_operand(state.accu1, ty)?;
        state.accu1 = Some(self.value(Value::Abs(of), ty));
        Ok(())
    }

    pub(super) fn math_step(&mut self, state: &mut State, func: MathFn) -> Result<(), Reason> {
        let ty = Ty::Num(Num::Real);
        // `SQRT(DWORD_TO_REAL(d))` is `L #d; SQRT` (oracle lift94 FC 3010).
        let of = self.checked_operand(state.accu1, ty)?;
        let of = self.narrowed(of, ty)?;
        let en = self.take_enable(state);
        state.accu1 = Some(self.value(Value::Math { func, of, en }, ty));
        Ok(())
    }

    pub(super) fn area_pointer_step(
        &mut self,
        state: &mut State,
        area: PointerArea,
    ) -> Result<(), Reason> {
        let offset = state.accu1.ok_or(Reason::UnknownState)?;
        let pointer = Value::AreaPointer { area, offset };
        state.accu1 = Some(self.value(pointer, Ty::Bits(Bits::DWord)));
        Ok(())
    }

    pub(super) fn add_immediate_step(
        &mut self,
        state: &mut State,
        constant: i32,
    ) -> Result<(), Reason> {
        let left = state.accu1.ok_or(Reason::UnknownState)?;
        if self.nodes[left].ty != Ty::Num(Num::DInt) {
            return Err(Reason::UnknownState);
        }
        let right = self.value(Value::Const(Literal::DInt(constant)), Ty::Num(Num::DInt));
        let sum = Value::Arith {
            op: Arith::Add,
            left,
            right,
        };
        state.accu1 = Some(self.value(sum, Ty::Num(Num::DInt)));
        Ok(())
    }

    /// A value of another type the instruction takes as its own:
    /// `TRUNC(DWORD_TO_REAL(d))` is `L #d; TRUNC` (oracle lift94 FC 3001).
    /// DWORD_TO_INT masks as DWORD_TO_WORD does, so a DWORD stays one and
    /// its use converts it: `k := DWORD_TO_INT(dw)` is `L #dw; PUSH; AD
    /// DW#16#FFFF0000; ..; T #k` (oracle lift490 FC11380, lift669b FC14323).
    pub(super) fn narrow_step(&mut self, state: &mut State, ty: Ty) -> Result<(), Reason> {
        let of = state.accu1.ok_or(Reason::UnknownState)?;
        // A REAL's bits are a DWORD, so the mask leaves them whole as
        // it leaves a DWORD's, and the use converts (DWORD_TO_INT of
        // REAL_TO_DWORD): `oi := DWORD_TO_INT(REAL_TO_DWORD(xr))` is
        // `L #xr; PUSH; AD DW#16#FFFF0000; TAK; JZ b; ..; b: T #oi`.
        if self.dated(state, of, ty) {
            state.accu1 = Some(self.convert(Convert::DIntToDate, of, Syntax::Function));
        } else if self.nodes[of].ty != Ty::Bits(Bits::DWord)
            && self.nodes[of].ty != Ty::Num(Num::Real)
        {
            state.accu1 = Some(self.narrowed(of, ty)?);
        }
        Ok(())
    }

    /// Whether the WORD mask of the DINT `of` is DINT_TO_DATE's: where
    /// unoptimized code did not stage the DINT for DINT_TO_WORD
    /// ([`Convert::DIntToDate`]), `L #kx; PUSH; AD DW#16#FFFF0000` and
    /// `*D; ..; T LD 4; L LD 4; PUSH; AD DW#16#FFFF0000` for
    /// `DINT_TO_DATE(kx) < DINT_TO_DATE(ky * 1000)` (oracle cc1125a
    /// FC26597), where DINT_TO_WORD stages each once more.
    fn dated(&self, state: &State, of: ValueId, ty: Ty) -> bool {
        self.unoptimized
            && ty == Ty::Bits(Bits::Word)
            && self.nodes[of].ty == Ty::Num(Num::DInt)
            && self.stagings(state, of) == Some(0)
    }

    /// The type a use names where the instruction leaves the value as it
    /// is; `otherwise` is the conversion the code would name where the
    /// source wrote none.
    pub(super) fn recast_step(
        &mut self,
        state: &mut State,
        to: Ty,
        otherwise: Option<Convert>,
    ) -> Result<(), Reason> {
        let of = state.accu1.ok_or(Reason::UnknownState)?;
        // INT_TO_BYTE's mask read as INT_TO_CHAR's
        let retyped = self.retype(of, to);
        state.accu1 = Some(
            match (Convert::implicit(self.nodes[of].ty, to), otherwise) {
                _ if let Some(value) = retyped => self.value(value, to),
                (Ok(Some(convert)), _) => self.convert(convert, of, Syntax::Function),
                (_, Some(convert)) => {
                    let of = self.narrowed(of, convert.from())?;
                    self.convert(convert, of, Syntax::Function)
                }
                (_, None) => of,
            },
        );
        Ok(())
    }

    /// The conversion without code a copy of the flag tells
    /// ([`Step::Codeless`]), by the type of ACCU1's value: beside the other
    /// operand one the operation takes, a DINT's TIME, an INT's WORD; there
    /// the bit string of the value's width, and back the type the value had
    /// before. A value no such conversion fits refuses the block.
    pub(super) fn codeless_step(
        &mut self,
        state: &mut State,
        copy: CodelessCopy,
    ) -> Result<(), Reason> {
        let of = state.accu1.ok_or(Reason::UnknownState)?;
        let ty = self.nodes[of].ty;
        // A DINT its WORD mask checked and copied there and back is a DATE:
        // DATE_TO_DINT leaves it whole, `L #kx; PUSH; AD DW#16#FFFF0000; ..;
        // SAVE; SAVE; L #ky; -D` for `DATE_TO_DINT(DINT_TO_DATE(kx)) - ky`
        // (oracle cc1125a FC26117, FC26137), where WORD_TO_DINT would
        // mask it.
        if let (
            CodelessCopy::There,
            Value::Convert {
                convert: Convert::DIntToWord,
                of: dint,
                ..
            },
        ) = (copy, &self.nodes[of].value)
            && let dint = *dint
            && self.nodes[dint].ty == Ty::Num(Num::DInt)
        {
            state.accu1 = Some(self.convert(Convert::DIntToDate, dint, Syntax::Function));
            return Ok(());
        }
        // Beside a DWORD a DINT is its bits too: `+R; ..; SAVE; L #kx; SAVE;
        // TAK; TAK; ==D` for `REAL_TO_DWORD(ks + kr) = DINT_TO_DWORD(kx)`,
        // where DINT_TO_TIME would compare a TIME with the DWORD (oracle
        // tod1126a FC27145, FC27319; tod1126dn FC29201, FC29215 recompiled
        // equal).
        let beside_bits = state
            .accu2
            .is_some_and(|other| self.nodes[other].ty == Ty::Bits(Bits::DWord));
        let convert = match copy {
            CodelessCopy::Beside => match ty {
                Ty::Num(Num::DInt) if beside_bits => Some(Convert::DIntToDWord),
                Ty::Num(Num::DInt) => Some(Convert::DIntToTime),
                Ty::Num(Num::Int) => Some(Convert::IntToWord),
                // A REAL is compared by `==D` only as its bits, `/R; ..;
                // CLR; A L 16.1; SAVE; L #r; SAVE; <>D` for
                // `REAL_TO_DWORD(a / 100.0) <> REAL_TO_DWORD(r)` (the
                // pairwise fuzzer, fz1126s1641 FB20746, fz1125s1601
                // FC20358, FC20516).
                Ty::Num(Num::Real) => Some(Convert::RealToDWord),
                Ty::Time(Temporal::Time) => Some(Convert::TimeToDInt),
                Ty::Bits(Bits::Word) => Some(Convert::WordToInt),
                Ty::Bits(Bits::DWord) => Some(Convert::DWordToDInt),
                _ => None,
            },
            CodelessCopy::There => match ty {
                Ty::Num(Num::DInt) => Some(Convert::DIntToDWord),
                Ty::Num(Num::Int) => Some(Convert::IntToWord),
                Ty::Num(Num::Real) => Some(Convert::RealToDWord),
                Ty::Time(Temporal::Time) => Some(Convert::TimeToDInt),
                Ty::Bits(Bits::Word) => Some(Convert::WordToInt),
                Ty::Bits(Bits::DWord) => Some(Convert::DWordToDInt),
                _ => None,
            },
            CodelessCopy::Back => match self.nodes[of].value {
                Value::Convert { of: before, .. } => {
                    let to = self.nodes[before].ty;
                    Convert::ALL
                        .into_iter()
                        .find(|back| back.codeless() && back.from() == ty && back.to() == to)
                }
                _ => None,
            },
        };
        let convert = convert.ok_or(Reason::Mixed)?;
        self.convert_step(state, &Step::Convert(convert), convert)
    }

    /// A conversion the instruction computes, or the codeless one it
    /// widens with ([`Step::Widen`]).
    pub(super) fn convert_step(
        &mut self,
        state: &mut State,
        step: &Step,
        convert: Convert,
    ) -> Result<(), Reason> {
        let of = self.checked_operand(state.accu1, convert.from())?;
        let mut of = self.narrowed(of, convert.from())?;
        // SCL folds a function of a constant, so `INT_TO_DINT(2)` is `L L#2`:
        // an `ITD` of an INT literal is the widening SCL does itself, `t DIV
        // 2` and `t * 3` for a TIME `t` (oracle megaupl2 FC250, FC251). A
        // literal a variable holds after its store is that variable's value
        // (FC311 `L 76; T #i; ITD; DTR`), and without the OK flag no copy
        // tells an unfolded function, which is no step here at all.
        let syntax = match step {
            Step::Widen(_) => Syntax::Implicit,
            _ => {
                let held = self.held(state, of)?;
                let literal = convert == Convert::IntToDInt
                    && !self.ok_flag
                    && held == of
                    && matches!(self.nodes[of].value, Value::Const(Literal::Int(_)));
                of = held;
                if literal {
                    Syntax::Implicit
                } else {
                    Syntax::Function
                }
            }
        };
        state.accu1 = Some(self.convert(convert, of, syntax));
        Ok(())
    }

    /// The two words of a staged pointer: the DB number, and the address a
    /// constant or the instance's own offset gives. The final `L` before
    /// `T LD` leaves the address in ACCU1 and the DB number in ACCU2;
    /// folding only replaces the stores and address construction, not their
    /// machine state.
    pub(super) fn stage_pointer_step(
        &mut self,
        state: &mut State,
        scratch: u16,
        actual: Option<Pointed>,
        pointer: Option<Place>,
        db_number: StagedDbNumber,
        address: StagedAddress,
    ) -> Result<(), Reason> {
        let number = match db_number {
            StagedDbNumber::Constant(number) => self.value(
                Value::Const(Literal::Bits {
                    bits: Bits::Word,
                    value: u32::from(number),
                }),
                Ty::Bits(Bits::Word),
            ),
            StagedDbNumber::Instance => self.value(Value::InstanceDb, Ty::Bits(Bits::Word)),
        };
        self.spill(state, scratch, Width::Word, number)?;
        let address = match address {
            StagedAddress::Constant(value) => self.value(
                Value::Const(Literal::Bits {
                    bits: Bits::DWord,
                    value,
                }),
                Ty::Bits(Bits::DWord),
            ),
            StagedAddress::InstanceOffset(byte) => {
                let base = self.value(Value::Base(PointerBase::Instance), Ty::Num(Num::DInt));
                let displacement = self.value(
                    Value::Const(Literal::DInt(i32::from(byte) * 8)),
                    Ty::Num(Num::DInt),
                );
                self.value(
                    Value::Arith {
                        op: Arith::Add,
                        left: base,
                        right: displacement,
                    },
                    Ty::Num(Num::DInt),
                )
            }
        };
        self.spill(state, scratch + 2, Width::Dword, address)?;
        state.accu1 = Some(address);
        state.accu2 = Some(number);
        state.pointers.remove(&scratch);
        state.pointer_places.remove(&scratch);
        if let Some(actual) = actual {
            state.pointers.insert(scratch, actual);
        }
        if let Some(place) = pointer {
            state.pointer_places.insert(scratch, place);
        }
        Ok(())
    }

    pub(super) fn load_const_step(&mut self, state: &mut State, literal: Literal) {
        let value = self.value(Value::Const(literal), literal.ty());
        state.accu2 = state.accu1.replace(value);
    }

    /// The value the source wrote first and the code loads after, which a
    /// later operation prints in the source's order ([`Step::WrittenFirst`]).
    pub(super) fn written_first_step(&mut self, state: &State) -> Result<(), Reason> {
        let value = state.accu1.ok_or(Reason::UnknownState)?;
        self.written_first.insert(value);
        Ok(())
    }

    pub(super) fn instance_db_step(&mut self, state: &mut State) {
        let value = self.value(Value::InstanceDb, Ty::Bits(Bits::Word));
        state.accu2 = state.accu1.replace(value);
    }

    /// A formal's own cells are done with: the accumulators and AR1 no
    /// longer hold what it passed, and the staged pointer and ANY words
    /// there are stale.
    pub(super) fn bind_formal_step(&mut self, state: &mut State, scratch: u16, keeps: bool) {
        if !keeps {
            state.accu1 = None;
        }
        state.accu2 = None;
        state.ar1 = None;
        self.forget_scratch(state, span(scratch, 2));
    }

    pub(super) fn store_ar1_step(&mut self, state: &mut State, offset: u16) -> Result<(), Reason> {
        let pointer = state.ar1.ok_or(Reason::UnknownState)?;
        self.spill(state, offset, Width::Dword, pointer)
    }

    pub(super) fn base_step(&mut self, state: &mut State, base: PointerBase) {
        let value = self.value(Value::Base(base), Ty::Num(Num::DInt));
        state.accu2 = state.accu1.replace(value);
    }

    /// `SAVE` puts the RLO into BR, as the epilogue copies it back.
    pub(super) fn save_step(&mut self, state: &mut State) -> Result<(), Reason> {
        let rlo = self.full(state)?;
        // The prologue's `SET; SAVE` leaves BR as it was entered; any
        // other SAVE is explained only by a call's EN, which the branch
        // that follows tells ([`Walk::branch`]).
        let prologue = rlo == TRUE && state.br.is_none() && state.br_origin == BrOrigin::Entry;
        if !prologue {
            state.br_origin = BrOrigin::Stray;
        }
        state.br = Some(rlo);
        Ok(())
    }

    /// `T` of a cell: the store the cell asks for, of the value ACCU1 holds.
    pub(super) fn transfer_step(
        &mut self,
        state: &mut State,
        cell: Cell,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        let value = state.accu1.ok_or(Reason::UnknownState)?;
        self.transfer_cell(state, cell, value, stmts)?;
        // The store may type the value the way the variable is (a byte
        // literal stored into a CHAR): ACCU1 holds that one afterwards.
        // A second store of the same value keeps the first variable: the
        // compiler reads the one the source names first (oracle fz1125s1601
        // FC20266: `kidx := 0 * ..; tmpinres := kidx; f(a := arrv[kidx])`).
        let again = state
            .literal_stored
            .filter(|(held, _)| Some(*held) == state.accu1);
        state.literal_stored = again.or(state
            .accu1
            .filter(|_| {
                state.loaded_before && matches!(cell, Cell::Var(_)) && self.is_literal(value)
            })
            .map(|held| (held, cell)));
        Ok(())
    }

    fn is_literal(&self, value: ValueId) -> bool {
        matches!(self.nodes[value].value, Value::Const(_))
    }

    /// A shift right after the store of a constant shifts the variable it
    /// was stored to: the compiler keeps the stored value in ACCU1 and does
    /// not reload it, and the SCL that gives `L B#16#7A; T #ch; SLW 8` is
    /// `CHAR_TO_STRING(ch)`: the literal would be folded whole, to a
    /// STRING[1] temporary (oracle lchs1205 FC39741, FC39761, opt=y; VM round
    /// lcs1205a: the literal form recompiles with LOCDATALEN 2 -> 24). The
    /// other steps after such a store (ITD, DTR, AW, INVI, NEGI, ... oracle
    /// lchs1205 FC39743 .. FC39767, lift652 FC1565, FC1567, lift681 FC14920)
    /// already lift the variable, so only the shift is routed here.
    pub(super) fn reread_stored_literal(&mut self, state: &mut State, step: &Step) {
        state.loaded_before = state.loading_now;
        state.loading_now = matches!(step, Step::LoadConst(_));
        let Some((held, cell)) = state.literal_stored else {
            return;
        };
        let reads = matches!(step, Step::Shift { .. });
        if matches!(step, Step::Load(_) | Step::LoadConst(_) | Step::Call(_)) {
            state.literal_stored = None;
        } else if reads && state.accu1 == Some(held) {
            state.literal_stored = None;
            if let Ok(value) = self.load(state, cell) {
                state.accu1 = Some(value);
            }
        }
    }

    /// An access through a DB opened by number: lowering resolves it, so the
    /// register no longer holds a DB this code can name.
    pub(super) fn open_db_step(&mut self, state: &mut State, register: DbRegister) {
        match register {
            DbRegister::Db => state.db = None,
            DbRegister::Di => state.di = None,
        }
    }
}
