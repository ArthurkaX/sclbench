//! What one step does to the machine: the accumulators, the scratch area,
//! the staged pointers and the statements a step completes. The step kinds
//! whose code needs more than a line keep it in a function of their own
//! here — a load, the two halves of a `TAK`, a conversion, a staged
//! pointer — while [`Machine::effect`] only names them, in the order the
//! instructions may come in, and leaves each step's comments with it.

use super::{Machine, State};
use crate::{
    ast::Stmt,
    error::Reason,
    machine::{Convert, Step},
};

impl Machine<'_> {
    pub(super) fn effect(
        &mut self,
        state: &mut State,
        step: &Step,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        self.reread_stored_literal(state, step);
        if self.effect_compute(state, step, stmts)? {
            return Ok(());
        }
        self.effect_control(state, step, stmts)
    }

    /// Steps of the accumulators, arithmetic, conversions and bit strings;
    /// returns whether `step` was one of them.
    fn effect_compute(
        &mut self,
        state: &mut State,
        step: &Step,
        stmts: &mut Vec<Stmt>,
    ) -> Result<bool, Reason> {
        match *step {
            Step::Set | Step::Clr => Machine::reset(state, *step == Step::Set),
            Step::Save => self.save_step(state)?,
            Step::End | Step::Jump { .. } => {}
            Step::LoadConst(literal) => self.load_const_step(state, literal),
            Step::Load(cell) => self.load_step(state, cell)?,
            Step::Transfer(cell) => self.transfer_step(state, cell, stmts)?,
            Step::Swap => self.swap_step(state)?,
            Step::Push => state.accu2 = state.accu1,
            Step::DayArith(op) => self.day_arith(state, op)?,
            Step::DateSub => self.date_sub(state)?,
            Step::Arith { op, ty } => self.arith(state, op, ty)?,
            Step::Negate(num) => self.negate_step(state, num)?,
            Step::Abs(num) => self.abs_step(state, num)?,
            Step::FoldedAbs(num) => self.folded_abs_step(state, num)?,
            Step::Square => self.square(state)?,
            Step::Extreme {
                kind,
                num,
                ref low,
                ref high,
            } => self.extreme_step(state, kind, num, (low, high), stmts)?,
            Step::Select { ref zero, ref one } => self.select_step(state, (zero, one), stmts)?,
            Step::Argument => self.argument_step(state),
            Step::WrittenFirst => self.written_first_step(state)?,
            Step::CharToString => self.char_to_string = true,
            Step::FoldedElement(element) => self.folded_element(state, element)?,
            Step::Math(func) => self.math_step(state, func)?,
            Step::BitLogic { op, width } => self.bit_logic(state, op, width)?,
            Step::Mask { width, ones } => self.mask(state, width, ones)?,
            Step::Invert(width) => self.invert(state, width)?,
            Step::OrMask(ones) => self.or_mask_step(state, ones)?,
            Step::AreaPointer(area) => self.area_pointer_step(state, area)?,
            Step::AddImmediateDInt(constant) => self.add_immediate_step(state, constant)?,
            Step::InstanceDbNumber => self.instance_db_step(state),
            Step::Shift { shift, bits, count } => self.shift(state, shift, bits, count)?,
            Step::FromBool => self.bool_as_bits(state)?,
            Step::ToBool => self.bits_as_bool(state)?,
            // The value stays in ACCU1; the rest is a pure check.
            Step::BcdCheck { .. } => state.accu2 = None,
            Step::TakeAr1 | Step::AndNotZero => return Err(Reason::Template),
            Step::Narrow(ty) => self.narrow_step(state, ty)?,
            Step::Recast { to, otherwise } => self.recast_step(state, to, otherwise)?,
            Step::Codeless(copy) => self.codeless_step(state, copy)?,
            Step::Convert(convert) | Step::Widen(convert) => {
                self.convert_step(state, step, convert)?;
                // DINT_TO_TOD as a step stands where Scl_SetOKFlag checked
                // its argument against the day ([`FlagHint::DayTime`]). It
                // is the one conversion with such a check whose way back
                // has no code either: DINT_TO_INT goes back by ITD, and
                // DINT_TO_DATE has code of its own.
                if convert == Convert::DIntToTod
                    && let Some(converted) = state.accu1
                {
                    self.checked.insert(converted);
                }
            }
            Step::Compare { op, ty } => self.compare(state, op, ty)?,
            Step::Assign(cell) => self.assign_bit(state, cell, stmts)?,
            Step::Logic { op, negate, cell } => self.bit_op(state, op, negate, cell)?,
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Steps of timers, calls, pointers and DBs.
    fn effect_control(
        &mut self,
        state: &mut State,
        step: &Step,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        match *step {
            Step::TimerStart { kind, target } => self.timer_start(state, kind, target)?,
            Step::CounterInput { up, target } => self.counter_input(state, up, target)?,
            Step::CounterSet(target) => self.counter_set(state, target)?,
            Step::TimerReset(target) => self.timer_reset(state, target, stmts)?,
            Step::TimerLoad { target, bcd } => self.timer_load(state, target, bcd)?,
            Step::TimerBit { op, negate, target } => self.timer_bit(state, op, negate, target)?,
            Step::Not => self.not(state)?,
            Step::OrTerm => self.or_term(state)?,
            Step::Open { op, negate } => Machine::open(state, op, negate)?,
            Step::Close => self.close(state)?,
            Step::Call(ref site) => self.call(state, site, stmts)?,
            Step::LoadAr1 { spill } => self.load_ar1(state, spill)?,
            Step::PassReference { pointer, actual } => {
                self.pass_reference(state, pointer, actual, stmts)?;
            }
            Step::AnyMove { from, to } => self.any_move(state, from, to, stmts)?,
            Step::BuildReference {
                var,
                byte,
                ref built,
            } => {
                self.build_reference(state, var, byte, built, stmts)?;
            }
            Step::TextMove(ref moved) => self.text_move(state, moved, stmts)?,
            Step::StagePointer {
                scratch,
                actual,
                pointer,
                db_number,
                address,
            } => {
                self.stage_pointer_step(state, scratch, actual, pointer, db_number, address)?;
            }
            Step::BindFormal { scratch, keeps } => self.bind_formal_step(state, scratch, keeps),
            Step::RebindFormal => state.ar1 = None,
            Step::StoreAr1(offset) => self.store_ar1_step(state, offset)?,
            // Lowering resolves accesses through a DB opened by number.
            Step::OpenDb { register, .. } => self.open_db_step(state, register),
            Step::OpenVia { register, cell } => self.open_via(state, register, cell)?,
            Step::Base(base) => self.base_step(state, base),
            // Lowering folds them into the call or refuses the block.
            Step::SaveAr2(_)
            | Step::RestoreAr2(_)
            | Step::ShiftAr2(_)
            | Step::MoveAr2(_)
            | Step::CallInstance { .. }
            | Step::InstanceDbBase
            | Step::SwapDb { .. } => {
                return Err(Reason::Ar2Save);
            }
            _ => {}
        }
        Ok(())
    }
}
