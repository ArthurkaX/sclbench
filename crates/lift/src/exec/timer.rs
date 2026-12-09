//! S5 timers: SCL's `bcd := S_ODT(T_NO := T10, S := start, TV := T#10S,
//! R := rst, BI := bin, Q := q)` starts the timer with the RLO and ACCU1,
//! resets it with the next RLO, then reads its value in BCD, its binary
//! value and its bit: `A #start; L S5T#10S; SD T 10; A #rst; R T 10; LC T
//! 10; T #bcd; L T 10; T #bin; A T 10; = #q` (oracle lift249 FB 3986). An
//! S of FALSE leaves the RLO the reset reads too, `CLR; L #tv; SF T 11; R
//! T 11` (FB 3986); BI and Q are optional (lift253 FB 3997, FB 3998).
//! The reset is the call; the result's copy is its statement, and the
//! loads and checks after it fill BI and Q.
//!
//! The S5 counters run the same way, the count inputs first: `A #up; CU
//! C 10; A #s; L #pv; S C 10; A #r; R C 10; LC C 10; T #bcd; L C 10; T
//! #cv; A C 10; = #q` is `bcd := S_CU(C_NO := C10, CU := up, S := s, PV :=
//! pv, R := r, CV := cv, Q := q)`; S_CUD has `CU` then `CD` (megaupl2
//! FB72, FC220; an S of FALSE is a `CLR` before the load, FB109). A TIMER
//! or COUNTER formal is the operand in place of the number (FC107).

use super::{Machine, State, Uses, Value, call::CallId, logic::Cond};
use crate::{
    ast::{Arg, Expr, Flow, Invoke, Stmt},
    error::Reason,
    machine::{Bits, Cell, CounterKind, Logic, TcTarget, Temporal, TimerKind, Ty},
};
use sclbench_mc7::{TimerCounter, Width};

/// The function a timer or counter call is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Func {
    Timer(TimerKind),
    Counter(CounterKind),
}

impl Func {
    fn name(self) -> &'static str {
        match self {
            Func::Timer(kind) => kind.name(),
            Func::Counter(kind) => kind.name(),
        }
    }

    /// The argument BI (CV) of the call; Q is the next one.
    fn binary(self) -> usize {
        match self {
            Func::Timer(_) => 4,
            Func::Counter(CounterKind::Up | CounterKind::Down) => 5,
            Func::Counter(CounterKind::UpDown) => 6,
        }
    }

    /// The type of the result, the value in BCD.
    fn result_ty(self) -> Ty {
        match self {
            Func::Timer(_) => Ty::Time(Temporal::S5Time),
            Func::Counter(_) => Ty::Bits(Bits::Word),
        }
    }

    /// The formals before R, with the actuals the code gives them: S and
    /// TV of a timer, the count inputs and S, PV of a counter.
    fn formals(self) -> &'static [&'static str] {
        match self {
            Func::Timer(_) => &["S", "TV"],
            Func::Counter(CounterKind::Up) => &["CU", "S", "PV"],
            Func::Counter(CounterKind::Down) => &["CD", "S", "PV"],
            Func::Counter(CounterKind::UpDown) => &["CU", "CD", "S", "PV"],
        }
    }

    fn outputs(self) -> [&'static str; 2] {
        match self {
            Func::Timer(_) => ["BI", "Q"],
            Func::Counter(_) => ["CV", "Q"],
        }
    }
}

/// A timer or counter started and not yet reset: its function and
/// operand, and the actuals before R.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Started {
    func: Func,
    target: TcTarget,
    args: Vec<Expr>,
    /// A counter's `S C 10` ran: its call lacks only R.
    set: bool,
    uses: Uses,
}

impl Machine<'_> {
    /// The actual of T_NO or C_NO.
    fn tc_actual(
        &mut self,
        state: &mut State,
        target: TcTarget,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        let (kind, number) = match target {
            TcTarget::Absolute { kind, number } => (kind, number),
            TcTarget::Formal(var) => return Ok(Expr::Var(self.frame.name(var).to_owned())),
            TcTarget::Spilled(offset) => {
                let cell = Cell::Scratch {
                    offset,
                    width: Width::Word,
                };
                let value = self.load(state, cell)?;
                return self.expr(&state.vars, value, uses);
            }
        };
        Ok(Expr::Var(match kind {
            TimerCounter::Timer => format!("T{number}"),
            TimerCounter::Counter => format!("C{number}"),
        }))
    }

    /// `SD T 10`: S is the RLO, TV ACCU1; the RLO stays for a reset that
    /// does not check anything new.
    pub(super) fn timer_start(
        &mut self,
        state: &mut State,
        kind: TimerKind,
        target: TcTarget,
    ) -> Result<(), Reason> {
        if state.timer.is_some() {
            return Err(Reason::CallOrder);
        }
        let mut uses = Uses::new();
        let args = self.rlo_and_accu(state, &mut uses)?;
        state.timer = Some(Started {
            func: Func::Timer(kind),
            target,
            args: args.to_vec(),
            set: true,
            uses,
        });
        Ok(())
    }

    /// `CU C 10` and `CD C 10`: a count input is the RLO. S_CUD is the
    /// `CU` then the `CD`.
    pub(super) fn counter_input(
        &mut self,
        state: &mut State,
        up: bool,
        target: TcTarget,
    ) -> Result<(), Reason> {
        let mut uses = Uses::new();
        let rlo = self.full(state)?;
        let input = self.cond(&state.vars, rlo, &mut uses)?;
        Machine::reset_rlo(state, rlo);
        match state.timer.as_mut() {
            None => {
                let kind = if up {
                    CounterKind::Up
                } else {
                    CounterKind::Down
                };
                state.timer = Some(Started {
                    func: Func::Counter(kind),
                    target,
                    args: vec![input],
                    set: false,
                    uses,
                });
            }
            Some(started)
                if !up
                    && !started.set
                    && started.target == target
                    && started.func == Func::Counter(CounterKind::Up) =>
            {
                started.func = Func::Counter(CounterKind::UpDown);
                started.args.push(input);
                started.uses.extend(uses);
            }
            Some(_) => return Err(Reason::CallOrder),
        }
        Ok(())
    }

    /// `S C 10`: S is the RLO, PV ACCU1.
    pub(super) fn counter_set(
        &mut self,
        state: &mut State,
        target: TcTarget,
    ) -> Result<(), Reason> {
        let mut uses = Uses::new();
        let args = self.rlo_and_accu(state, &mut uses)?;
        let started = state.timer.as_mut().ok_or(Reason::CallOrder)?;
        if started.set || started.target != target {
            return Err(Reason::CallOrder);
        }
        started.set = true;
        started.args.extend(args);
        started.uses.extend(uses);
        Ok(())
    }

    /// The RLO and the value in ACCU1, the two arguments of a start.
    fn rlo_and_accu(&mut self, state: &mut State, uses: &mut Uses) -> Result<[Expr; 2], Reason> {
        let rlo = self.full(state)?;
        let first = self.cond(&state.vars, rlo, uses)?;
        let accu = state.accu1.ok_or(Reason::UnknownState)?;
        let second = self.expr(&state.vars, accu, uses)?;
        Machine::reset_rlo(state, rlo);
        Ok([first, second])
    }

    /// `R T 10`: R is the RLO; the call is made, its result pending.
    pub(super) fn timer_reset(
        &mut self,
        state: &mut State,
        target: TcTarget,
        stmts: &mut [Stmt],
    ) -> Result<(), Reason> {
        // The outputs of a timer before that its code did not read.
        self.close_optional(state, &[], stmts)?;
        state.staging.ready()?;
        let started = state.timer.take().ok_or(Reason::CallOrder)?;
        if started.target != target || !started.set {
            return Err(Reason::CallOrder);
        }
        let Started {
            func,
            args: mut actuals,
            mut uses,
            ..
        } = started;
        let rlo = self.full(state)?;
        let r = self.cond(&state.vars, rlo, &mut uses)?;
        Machine::reset_rlo(state, rlo);
        actuals.push(r);
        let arg = |formal: &str, actual: Expr, flow: Flow| Arg {
            formal: formal.to_owned(),
            actual,
            flow,
        };
        let number = if matches!(func, Func::Timer(_)) {
            "T_NO"
        } else {
            "C_NO"
        };
        let mut args = vec![arg(
            number,
            self.tc_actual(state, target, &mut uses)?,
            Flow::In,
        )];
        let inputs = func.formals().iter().chain(&["R"]);
        args.extend(
            inputs
                .zip(actuals)
                .map(|(formal, actual)| arg(formal, actual, Flow::In)),
        );
        args.extend(
            func.outputs()
                .map(|formal| arg(formal, Expr::Var(String::new()), Flow::Out)),
        );
        let invoke = Invoke {
            block: func.name().to_owned(),
            conversion: None,
            args,
        };
        let id = self.called(state, invoke);
        let binary = func.binary();
        self.stage_timer(state, id, &uses, &[binary, binary + 1])?;
        state.timers.insert(target, (id, func));
        Ok(())
    }

    /// `LC T 10` is the result, the value in BCD; `L T 10` is BI.
    pub(super) fn timer_load(
        &mut self,
        state: &mut State,
        target: TcTarget,
        bcd: bool,
    ) -> Result<(), Reason> {
        let (call, func) = self.timer_call(state, target)?;
        let value = if bcd {
            self.value(Value::Call(call), func.result_ty())
        } else {
            self.value(
                Value::Out {
                    call,
                    arg: func.binary(),
                },
                Ty::Bits(Bits::Word),
            )
        };
        state.accu2 = state.accu1.replace(value);
        Ok(())
    }

    /// `A T 10` is Q, checked first.
    pub(super) fn timer_bit(
        &mut self,
        state: &mut State,
        op: Logic,
        negate: bool,
        target: TcTarget,
    ) -> Result<(), Reason> {
        let (call, func) = self.timer_call(state, target)?;
        if op != Logic::And || state.chain != Some(false) {
            return Err(Reason::LogicChain);
        }
        let mut rlo = self.node(Cond::Out {
            call,
            arg: func.binary() + 1,
        });
        if negate {
            rlo = self.node(Cond::Not(rlo));
        }
        state.rlo = Some(rlo);
        state.chain = Some(true);
        Ok(())
    }

    fn timer_call(&self, state: &State, target: TcTarget) -> Result<(CallId, Func), Reason> {
        state.timers.get(&target).copied().ok_or(Reason::CallOrder)
    }

    /// A timer instruction ends the logic chain and keeps the RLO.
    fn reset_rlo(state: &mut State, rlo: super::logic::CondId) {
        state.rlo = Some(rlo);
        state.chain = Some(false);
        state.or_bit = Some(super::logic::OrBit::Clear);
    }
}
