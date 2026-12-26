//! The steps the compiler emits for assignments of numbers and for
//! comparisons, forward, from the lifted tree.
//!
//! Covered: variables of the block, INT, DINT and REAL (and WORD and DWORD
//! for bit logic) literals, arithmetic, bit logic, unary minus, comparisons
//! of numbers and the conversion functions. Everything else is outside
//! ([`Outside`]): a call of a block, an array element, a STRING, a BOOL
//! expression, a spill.

use crate::{
    ast::{BinOp, Expr, Stmt},
    exec::LiftedExit,
    frame::Frame,
    machine::{
        Arith, BitCell, Bits, Cell, Compare, Convert, Literal, Located, Logic, Num, Step, Temporal,
        Ty,
    },
};
use sclbench_mc7::Width;
use std::fmt;

mod bits;

/// Why the model does not cover a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Outside(pub(super) String);

impl fmt::Display for Outside {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

type Covered<T> = Result<T, Outside>;

fn outside<T>(reason: &str) -> Covered<T> {
    Err(Outside(reason.to_owned()))
}

/// The type of an operand before its partner's picks the literal's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flex {
    Fixed(Ty),
    /// An INT or DINT literal: the type of the other operand when that is a
    /// number.
    Literal(i32),
}

/// What ACCU1 holds after a statement: the value as an expression and as
/// any variable it was stored in.
#[derive(Clone)]
pub(super) struct Held {
    exprs: Vec<Expr>,
    /// The expression stored, whether or not the variable is held.
    value: Expr,
    ty: Ty,
    /// The variable the value was stored in, when its value is taken from an
    /// accumulator again: an operand named so is also served from ACCU2 by a
    /// `TAK`, one only equal to the value is loaded again (`kv := kx; kr :=
    /// kv - kx` is `L #kv; L #kx`, oracle c10e FC18690, but `kv := 5; kr :=
    /// 7 - kv` is `L 7; TAK`, FC18701).
    stored: Option<Expr>,
}

/// The accumulators a basic block starts with when the code falls into it.
#[derive(Clone, Default)]
pub(super) struct Carry {
    held: Option<Held>,
    held2: Option<Held>,
    rlo_held: Vec<Expr>,
    rlo_known: Option<bool>,
}

pub(super) struct Emitter<'f> {
    frame: &'f Frame<'f>,
    unoptimized: bool,
    steps: Vec<Step>,
    held: Option<Held>,
    /// What ACCU2 holds: what ACCU1 held before the last single load.
    held2: Option<Held>,
    /// Where the statement in progress began in `steps`.
    started: usize,
    /// What each load of the statement in progress loaded, in order.
    loaded: Vec<Held>,
    /// A comparison is in progress: its second operand is never taken from
    /// ACCU2 by `TAK` (`kv := 5; IF 7 = kv` is `L 7; L #kv; ==I`, oracle c10e
    /// FB18963, FB19006, FB19046, against `7 - kv`: `L 7; TAK; -I`), its first
    /// is (`outin := outin + 2; t := b; IF outin > 7` is `T #t; TAK; L 7; >I`,
    /// c10b FC20163).
    comparing: bool,
    /// ACCU1's value went into an operand already.
    spent: bool,
    /// The block is one a jump lands on and its RLO chain is not begun: the
    /// first check is preceded by a `CLR` (oracle fz1117n31 FC20036, FB20032,
    /// FC20046, FB20040).
    landing: bool,
    /// How many scratch bits hold the RLO of an operation in progress.
    spills: usize,
    /// The scratch bit the left operand's RLO is to be stored in, before the
    /// right operand's first step that writes the RLO.
    pending: Option<BitCell>,
    /// What the RLO holds after the last bit assignment: the value assigned
    /// and the variable it went to. `= x` leaves the RLO, and the integer
    /// statements between do not touch it.
    rlo_held: Vec<Expr>,
    /// The statement in progress has written the RLO.
    rlo_written: bool,
    /// The operand just read was the RLO as it stood.
    served: bool,
    /// The RLO holds a constant: the prologue's `SET`, or a `SET` or `CLR`
    /// since.
    rlo_known: Option<bool>,
}

const INT: Ty = Ty::Num(Num::Int);
const DINT: Ty = Ty::Num(Num::DInt);
const REAL: Ty = Ty::Num(Num::Real);

impl<'f> Emitter<'f> {
    pub(super) fn new(
        frame: &'f Frame<'f>,
        unoptimized: bool,
        carry: Carry,
        landing: bool,
    ) -> Self {
        Emitter {
            frame,
            unoptimized,
            steps: Vec::new(),
            held: carry.held,
            held2: carry.held2,
            started: 0,
            loaded: Vec::new(),
            comparing: false,
            spent: false,
            landing,
            spills: 0,
            pending: None,
            rlo_held: carry.rlo_held,
            rlo_written: false,
            served: false,
            rlo_known: carry.rlo_known,
        }
    }

    /// Starts the first block with the prologue's `SET; SAVE`.
    pub(super) fn start_block(&mut self) {
        self.steps.extend([Step::Set, Step::Save]);
        self.rlo_known = Some(true);
    }

    /// The `CLR` of an empty block a jump lands on.
    pub(super) fn landing_clr(&mut self) {
        self.steps.push(Step::Clr);
    }

    /// The first position the emitted steps differ from `actual`, `None`
    /// when they are equal.
    pub(super) fn difference(&self, actual: &[Located]) -> Option<usize> {
        let found = self
            .steps
            .iter()
            .zip(actual)
            .position(|(a, b)| *a != b.step);
        match found {
            None if self.steps.len() == actual.len() => None,
            _ => Some(found.unwrap_or(self.steps.len().min(actual.len()))),
        }
    }

    /// The step at `at` as text, `end` past the steps.
    pub(super) fn expected(&self, at: usize) -> String {
        match self.steps.get(at) {
            Some(step) => format!("{step:?}"),
            None => "end".into(),
        }
    }

    /// Every step emitted, as text.
    pub(super) fn expected_all(&self) -> Vec<String> {
        let mut all = Vec::new();
        for step in &self.steps {
            all.push(format!("{step:?}"));
        }
        all
    }

    pub(super) fn landing_pending(&self) -> bool {
        self.landing
    }

    /// The first check of an RLO chain: after a jump landed, `CLR` first.
    fn start_chain(&mut self) {
        if std::mem::take(&mut self.landing) {
            self.steps.push(Step::Clr);
        }
    }

    pub(super) fn carry(&self) -> Carry {
        Carry {
            held: self.held.clone(),
            held2: self.held2.clone(),
            rlo_held: self.rlo_held.clone(),
            rlo_known: self.rlo_known,
        }
    }

    /// The steps of the block's statements and of the condition it ends in.
    pub(super) fn block(&mut self, stmts: &[Stmt], exit: &LiftedExit) -> Covered<()> {
        for stmt in stmts {
            self.started = self.steps.len();
            self.loaded.clear();
            self.rlo_written = false;
            self.served = false;
            self.statement(stmt)?;
        }
        if let LiftedExit::Branch { cond, .. } = exit {
            self.started = self.steps.len();
            self.loaded.clear();
            self.rlo_written = false;
            self.condition(cond)?;
        }
        Ok(())
    }

    /// The end of the block: the OK flag is ANDed into the BR bit (`A #ok;
    /// SAVE`).
    pub(super) fn epilogue(&mut self, reads_flag: bool) {
        let flag = self.frame.flag().filter(|_| reads_flag);
        let landing = std::mem::take(&mut self.landing);
        self.steps.extend(epilogue_steps(flag, landing));
    }

    fn statement(&mut self, stmt: &Stmt) -> Covered<()> {
        let Stmt::Assign {
            target: Expr::Var(name),
            value,
        } = stmt
        else {
            return outside(&format!("statement {}", head(&format!("{stmt:?}"))));
        };
        let var = self
            .frame
            .var_named(name)
            .ok_or(Outside("unknown target".into()))?;
        if self.frame.is_bool(var) {
            return self.assign_bool(name, value);
        }
        let Some(want) = self.frame.value_ty(var) else {
            return outside(&format!("target type {:?}", self.frame.ty(var)));
        };
        let natural = self.value_as(value, want)?;
        self.reach(var)?;
        let (_, behind) = self.accumulators();
        self.held = None;
        self.steps.push(Step::Transfer(Cell::Var(var)));
        // A variable the compiler does not take as held leaves nothing to
        // reuse as an operand: `kv := kx; kr := kx * 90000` loads `kx` again
        // when `kv` is an FC's output (oracle c10e FC18740, FC18824, FC18935).
        // A loaded variable stays in ACCU1 only where a load leaves it
        // (`held_after_load`: not an FC's formal); a literal or a computed
        // value does (`outin4 := tmpinres; tmpinres := tmpinres` is `L #tmpinres;
        // T #outin4; T #tmpinres`, oracle c10a FC20036).
        let held_var = self.frame.held_after_store(var);
        let mut exprs = Vec::new();
        if self.keeps_value(value) {
            exprs.push(value.clone());
        }
        if held_var {
            exprs.push(Expr::Var(name.clone()));
        }
        self.held2 = behind;
        let stored = held_var.then(|| Expr::Var(name.clone()));
        self.held = Some(Held {
            exprs,
            value: value.clone(),
            ty: natural,
            stored,
        });
        Ok(())
    }

    fn condition(&mut self, cond: &Expr) -> Covered<()> {
        self.rlo(cond)
    }

    /// The comparison `cond` in the RLO.
    fn comparison(&mut self, cond: &Expr) -> Covered<()> {
        let Expr::Binary { op, left, right } = cond else {
            return outside("condition is not a comparison");
        };
        let Some(compare) = compare_of(*op) else {
            return outside("condition is not a comparison");
        };
        self.landing = false;
        self.rlo_known = None;
        self.rlo_held.clear();
        self.rlo_written = true;
        let common = self.common(left, right)?;
        let num = match common {
            Ty::Num(num) => num,
            // A TIME is compared as a DINT (`<D`).
            Ty::Time(Temporal::Time) => Num::DInt,
            other => return outside(&format!("comparison of {}", head(&format!("{other:?}")))),
        };
        self.comparing = true;
        let paired = self.pair(left, right, common, false);
        self.comparing = false;
        paired?;
        self.store_pending();
        self.steps.push(Step::Compare {
            op: compare,
            ty: num,
        });
        Ok(())
    }

    /// The value of `expr` as ACCU1 holds it for a variable of type `want`:
    /// widened by the code, narrowed or retyped with none.
    fn value_as(&mut self, expr: &Expr, want: Ty) -> Covered<Ty> {
        match self.flex(expr)? {
            Flex::Literal(_) => self.load(expr, want),
            Flex::Fixed(ty) => {
                let natural = self.value(expr)?;
                debug_assert_eq!(natural, ty);
                self.widen(natural, want)?;
                Ok(natural)
            }
        }
    }

    /// The value of `expr` of type `want`, a literal in that type.
    fn operand(&mut self, expr: &Expr, want: Ty) -> Covered<()> {
        match self.flex(expr)? {
            Flex::Literal(_) => self.load(expr, want).map(drop),
            Flex::Fixed(_) => {
                let natural = self.value(expr)?;
                self.widen(natural, want)
            }
        }
    }

    /// The code that takes a value of type `from` for one of `to`.
    fn widen(&mut self, from: Ty, to: Ty) -> Covered<()> {
        match (from, to) {
            (INT, DINT) => self.steps.push(Step::Convert(Convert::IntToDInt)),
            (INT, REAL) => self.steps.extend([
                Step::Convert(Convert::IntToDInt),
                Step::Convert(Convert::DIntToReal),
            ]),
            (DINT, REAL) => self.steps.push(Step::Convert(Convert::DIntToReal)),
            (from, to) if from == to => {}
            (from, to) => match Convert::implicit(from, to) {
                Ok(_) => {}
                Err(_) => return outside("no conversion between the types"),
            },
        }
        Ok(())
    }

    /// A literal loaded as `want`.
    fn load(&mut self, expr: &Expr, want: Ty) -> Covered<Ty> {
        let Expr::Int(n) = expr else {
            return outside("literal");
        };
        let literal = match want {
            INT if i16::try_from(*n).is_ok() => Literal::Int(*n as i16),
            DINT | INT => Literal::DInt(*n),
            REAL => Literal::Real((*n as f32).to_bits()),
            _ => return outside("literal of another type"),
        };
        let ty = match literal {
            Literal::Int(_) => INT,
            Literal::DInt(_) => DINT,
            _ => REAL,
        };
        if !self.held_is(expr, ty) {
            self.load_value(Step::LoadConst(literal), expr, ty);
        }
        Ok(ty)
    }

    /// Whether ACCU1 holds the value of `expr` after it was computed and stored.
    fn keeps_value(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Var(name) => self
                .frame
                .var_named(name)
                .is_some_and(|var| self.frame.held_after_load(var)),
            _ => true,
        }
    }

    /// Whether ACCU1 still holds `expr` as a value of type `ty`, which no
    /// code of the statement in progress has touched yet.
    fn held_is(&self, expr: &Expr, ty: Ty) -> bool {
        !self.spent
            && self.steps.len() == self.started
            && self
                .held
                .as_ref()
                .is_some_and(|held| held.ty == ty && held.exprs.contains(expr))
    }

    fn flex(&self, expr: &Expr) -> Covered<Flex> {
        match expr {
            Expr::Var(name) => {
                let var = self
                    .frame
                    .var_named(name)
                    .ok_or(Outside("unknown variable".into()))?;
                match self.frame.value_ty(var) {
                    Some(ty @ (Ty::Num(_) | Ty::Bits(_) | Ty::Time(_) | Ty::Char)) => {
                        Ok(Flex::Fixed(ty))
                    }
                    _ => outside(&format!("variable type {:?}", self.frame.ty(var))),
                }
            }
            Expr::Int(n) => Ok(Flex::Literal(*n)),
            Expr::Real(_) => Ok(Flex::Fixed(REAL)),
            Expr::BitString {
                bits: bits @ (Bits::Word | Bits::DWord),
                ..
            } => Ok(Flex::Fixed(Ty::Bits(*bits))),
            Expr::Neg(inner) => match self.flex(inner)? {
                Flex::Literal(_) => outside("folded constant"),
                fixed => Ok(fixed),
            },
            Expr::Binary { op, left, right }
                if arith_of(*op).is_some() || logic_of(*op).is_some() =>
            {
                Ok(Flex::Fixed(self.common(left, right)?))
            }
            Expr::Call { name, args } if args.len() == 1 => {
                let convert = convert_named(name).ok_or(Outside("function".into()))?;
                Ok(Flex::Fixed(convert.to()))
            }
            other => outside(&format!("expression {}", head(&format!("{other:?}")))),
        }
    }

    /// The type both operands are computed in.
    fn common(&self, left: &Expr, right: &Expr) -> Covered<Ty> {
        match (self.flex(left)?, self.flex(right)?) {
            (Flex::Literal(_), Flex::Literal(_)) => outside("folded constant"),
            (Flex::Literal(n), Flex::Fixed(ty)) | (Flex::Fixed(ty), Flex::Literal(n)) => match ty {
                INT if i16::try_from(n).is_err() => Ok(DINT),
                Ty::Num(_) => Ok(ty),
                _ => outside("literal beside a bit string"),
            },
            (Flex::Fixed(a), Flex::Fixed(b)) => match (a, b) {
                (a, b) if a == b => Ok(a),
                (Ty::Num(x), Ty::Num(y)) => Ok(Ty::Num(if rank(x) >= rank(y) { x } else { y })),
                _ => outside("operands of unlike types"),
            },
        }
    }

    /// The expression's value in its own type.
    fn value(&mut self, expr: &Expr) -> Covered<Ty> {
        match expr {
            Expr::Var(name) => {
                let ty = match self.flex(expr)? {
                    Flex::Fixed(ty) => ty,
                    Flex::Literal(_) => return outside("variable"),
                };
                if !self.held_is(expr, ty) {
                    let var = self
                        .frame
                        .var_named(name)
                        .ok_or(Outside("unknown variable".into()))?;
                    self.reach(var)?;
                    self.load_value(Step::Load(Cell::Var(var)), expr, ty);
                }
                Ok(ty)
            }
            Expr::Real(bits) => {
                if !self.held_is(expr, REAL) {
                    self.load_value(Step::LoadConst(Literal::Real(*bits)), expr, REAL);
                }
                Ok(REAL)
            }
            Expr::BitString { bits, value } => {
                let ty = Ty::Bits(*bits);
                if !self.held_is(expr, ty) {
                    let step = Step::LoadConst(Literal::Bits {
                        bits: *bits,
                        value: *value,
                    });
                    self.load_value(step, expr, ty);
                }
                Ok(ty)
            }
            Expr::Neg(inner) => {
                let ty = self.value(inner)?;
                let Ty::Num(num) = ty else {
                    return outside("negation of other than a number");
                };
                self.steps.push(Step::Negate(num));
                Ok(ty)
            }
            Expr::Binary { op, left, right } => self.binary(expr, *op, left, right),
            Expr::Call { name, args } => self.convert(name, &args[0]),
            other => outside(&format!("expression {}", head(&format!("{other:?}")))),
        }
    }

    fn convert(&mut self, name: &str, arg: &Expr) -> Covered<Ty> {
        let convert = convert_named(name).ok_or(Outside("function".into()))?;
        if matches!(self.flex(arg)?, Flex::Literal(_)) {
            return outside("conversion of a constant");
        }
        let natural = self.value(arg)?;
        if natural != convert.from() {
            return outside("argument of another type");
        }
        match mask_of(convert) {
            Some((width, ones)) => self.steps.push(Step::Mask { width, ones }),
            None if !convert.codeless() => self.steps.push(Step::Convert(convert)),
            None => {}
        }
        Ok(convert.to())
    }

    fn binary(&mut self, whole: &Expr, op: BinOp, left: &Expr, right: &Expr) -> Covered<Ty> {
        let common = self.common(left, right)?;
        if self.held_is(whole, common) {
            return Ok(common);
        }
        let commutative = matches!(
            op,
            BinOp::Add | BinOp::Mul | BinOp::And | BinOp::Or | BinOp::Xor
        );
        self.pair(left, right, common, commutative)?;
        let step = match (arith_of(op), logic_of(op), common) {
            (Some(op), _, Ty::Num(ty)) => Step::Arith { op, ty },
            // TIME plus or minus TIME is `+D`, `-D`.
            (Some(op @ (Arith::Add | Arith::Sub)), _, Ty::Time(Temporal::Time)) => {
                Step::Arith { op, ty: Num::DInt }
            }
            (_, Some(op), Ty::Bits(bits)) if bits != Bits::Byte => Step::BitLogic {
                op,
                width: bits.width(),
            },
            _ => return outside("operation on these types"),
        };
        self.steps.push(step);
        Ok(common)
    }

    /// The operands of a binary operation in the order the compiler
    /// computes them, both as `common`.
    fn pair(&mut self, left: &Expr, right: &Expr, common: Ty, commutative: bool) -> Covered<()> {
        let (left_depth, right_depth) = (depth(left), depth(right));
        if left_depth > 0 && right_depth > 0 {
            return outside("two composite operands");
        }
        // `a XOR (a OR b)` is `L a; L b; OD; XOD`: ACCU2 still holds the
        // first operand's `a` after the inner operation (oracle c10b FC20818,
        // FC21430, c10a FB20060).
        if !self.unoptimized
            && commutative
            && matches!(left, Expr::Var(_) | Expr::BitString { .. })
            && let Expr::Binary {
                left: inner,
                right: other,
                ..
            } = right
            && inner.as_ref() == left
            && other.as_ref() != left
            && depth(other) == 0
            && self.flex_ty(left)? == common
        {
            return self.operand(right, common);
        }
        // A plain variable is loaded after a composite right operand
        // (exec/order.rs function_first), optimized code only.
        if !self.unoptimized
            && right_depth > 0
            && matches!(left, Expr::Var(_) | Expr::Int(_) | Expr::Real(_))
        {
            self.operand(right, common)?;
            // The left operand held by name was pushed to ACCU2 by the right
            // operand's first load and is still there when the rest of it only
            // converts: `kv := kx; kr := kv / DINT_TO_REAL(kyc)` is `L #kyc;
            // DTR; /R`, against `kr := kv / (ky + kz)`: `L #ky; L #kz; +I; L
            // #kv; TAK; /I` (oracle c10e FC18802, FB18736 against FC18848).
            let behind = self.accumulators().1;
            if matches!(left, Expr::Var(_) | Expr::Int(_) | Expr::Real(_))
                && behind.is_some_and(|held| held.ty == common && served_from(&held, left, true))
            {
                return Ok(());
            }
            match left {
                Expr::Var(_) => {
                    if let Cell::Var(var) = self.cell(left)? {
                        self.reach(var)?;
                    }
                    let step = Step::Load(self.cell(left)?);
                    self.load_value(step, left, self.flex_ty(left)?);
                    self.widen(self.flex_ty(left)?, common)?;
                }
                _ => self.operand(left, common)?,
            }
            self.steps.push(Step::Swap);
            return Ok(());
        }
        self.operand(left, common)?;
        // `ti + ti` is `L #ti; PUSH; +D` (oracle lift82 FB 2829).
        if left == right && self.holds_after_load(left) {
            self.steps.push(Step::Push);
            return Ok(());
        }
        // A left operand served from ACCU1 is spent: an arithmetic right
        // operand held too is `PUSH` (`kv := 2.5; kr := kv + 2.5`, oracle c10e
        // FC18646, FB18630), a comparison's is loaded (FB18975, FC19132).
        if self.steps.len() == self.started && self.held.is_some() {
            if !self.comparing && self.flex_ty(right).is_ok_and(|ty| self.held_is(right, ty)) {
                self.steps.push(Step::Push);
                return Ok(());
            }
            self.spent = true;
        }
        let right_operand = self.operand(right, common);
        self.spent = false;
        right_operand
    }

    /// A global DB's member or one of an instance DB: the compiler opens the DB
    /// first, in the DB or the DI register by what the other holds, which the
    /// model does not follow (oracle lift20 FB 1832).
    fn reach(&self, var: usize) -> Covered<()> {
        if self.frame.data_byte(var).is_some() || self.frame.instance_member(self.frame.name(var)) {
            return outside("global DB access: DB register allocation");
        }
        Ok(())
    }

    /// A load of `expr`, or the `TAK` that brings it to ACCU1 when ACCU2
    /// holds it (S7-300: an operation leaves ACCU2 as it was, so after
    /// `a AND (a OR b)` it holds `a`; oracle c10b FB20743, c10e FC18701).
    fn load_value(&mut self, step: Step, expr: &Expr, ty: Ty) {
        if !(self.comparing && !self.loaded.is_empty())
            && self
                .accumulators()
                .1
                .is_some_and(|held| held.ty == ty && served_from(&held, expr, false))
        {
            self.steps.push(Step::Swap);
        } else {
            self.steps.push(step);
            self.loaded.push(Held {
                exprs: vec![expr.clone()],
                value: expr.clone(),
                ty,
                stored: None,
            });
        }
    }

    /// What ACCU1 and ACCU2 hold after the steps of the statement in
    /// progress, by their effect on the accumulators: a load pushes ACCU1
    /// into ACCU2, `PUSH` copies it, `TAK` swaps, an operation or a
    /// conversion leaves ACCU2 and replaces ACCU1.
    fn accumulators(&self) -> (Option<Held>, Option<Held>) {
        let (mut first, mut second) = (self.held.clone(), self.held2.clone());
        let mut loaded = self.loaded.iter();
        for step in &self.steps[self.started..] {
            match step {
                Step::Load(_) | Step::LoadConst(_) => {
                    second = first.take();
                    first = loaded.next().cloned();
                }
                Step::Swap => std::mem::swap(&mut first, &mut second),
                Step::Push => second = first.clone(),
                // Bit logic and the bit assignment leave the accumulators.
                Step::Transfer(_)
                | Step::Logic { .. }
                | Step::Assign(_)
                | Step::OrTerm
                | Step::Not
                | Step::Open { .. }
                | Step::Close
                | Step::Set
                | Step::Clr
                | Step::Save => {}
                // An operation of two operands leaves ACCU2 as it was on
                // S7-300, but the compiler never takes a value from it.
                Step::Arith { .. } | Step::BitLogic { .. } | Step::Compare { .. } => {
                    first = None;
                    second = None;
                }
                _ => first = None,
            }
        }
        (first, second)
    }

    fn holds_after_load(&self, expr: &Expr) -> bool {
        matches!(expr, Expr::Var(name) if self.frame.var_named(name).is_some_and(|var| self.frame.held_after_load(var)))
    }

    fn cell(&self, expr: &Expr) -> Covered<Cell> {
        let Expr::Var(name) = expr else {
            return outside("operand is not a variable");
        };
        let var = self
            .frame
            .var_named(name)
            .ok_or(Outside("unknown variable".into()))?;
        Ok(Cell::Var(var))
    }

    fn flex_ty(&self, expr: &Expr) -> Covered<Ty> {
        match self.flex(expr)? {
            Flex::Fixed(ty) => Ok(ty),
            Flex::Literal(_) => outside("literal"),
        }
    }
}

/// Whether the block's code writes the RLO: a bit assignment, a comparison
/// or a conditional jump. Code that never does leaves the RLO the prologue's
/// `SET`, which `SAVE` copies as it is; code that does ends in `A flag; SAVE`
/// (oracle c10e FC18933, FC19129, FC19141: one block, no jump, a comparison
/// stored in a BOOL).
pub(super) fn writes_rlo(frame: &Frame<'_>, lifted: &crate::exec::Lifted) -> bool {
    matches!(lifted.exit, LiftedExit::Branch { .. })
        || lifted.stmts.iter().any(|stmt| match stmt {
            Stmt::Assign {
                target: Expr::Var(name),
                value,
            } => {
                // `SET` is the prologue's RLO again (oracle c10e FB18986).
                (frame.var_named(name).is_some_and(|var| frame.is_bool(var))
                    && *value != Expr::Bool(true))
                    || bits::has_comparison(value)
            }
            _ => false,
        })
}

/// The end of a block: `[CLR;] A flag; SAVE` with the flag, `SAVE` alone
/// without. Not after a conditional jump with nothing between: the RLO is
/// set. A block a jump lands on and that has code: a `CLR` after it, besides
/// the landing's (oracle c10a FC20019, c10b FC20163).
fn epilogue_steps(flag: Option<usize>, rlo_set: bool) -> Vec<Step> {
    let mut steps = Vec::new();
    if let Some(flag) = flag {
        if rlo_set {
            steps.push(Step::Clr);
        }
        steps.push(Step::Logic {
            op: Logic::And,
            negate: false,
            cell: BitCell::Var(flag),
        });
    }
    steps.push(Step::Save);
    steps
}

/// Whether ACCU2's `held` serves `expr` to an operation: the variable it was
/// stored in when that is held, a literal equal to the value stored
/// (`kv := 5; kr := WORD_BCD_TO_INT(kyc) - 5` is `L #kyc; BTI; TAK; -I` with
/// `kv` an FC's output, oracle c10e FC18706, FC18764), a variable's value never
/// (FC18691) as a second operand, but as the first of a pair whose second
/// operand only converts (`kv := kx; kr := kx + DWORD_TO_DINT(kys)` is `L #kys;
/// DTR; +D`, oracle c11_09 FC18615).
fn served_from(held: &Held, expr: &Expr, first: bool) -> bool {
    held.stored.as_ref() == Some(expr)
        || (first || matches!(expr, Expr::Int(_) | Expr::Real(_) | Expr::BitString { .. }))
            && held.value == *expr
}

/// The variant name of a value's `Debug` text.
fn head(debug: &str) -> &str {
    debug
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .next()
        .unwrap_or(debug)
}

/// How much code an operand computes: 0 for a variable or a constant.
fn depth(expr: &Expr) -> usize {
    match expr {
        Expr::Var(_) | Expr::Int(_) | Expr::Real(_) | Expr::BitString { .. } => 0,
        Expr::Neg(inner) | Expr::Param(_, inner) => 1 + depth(inner),
        Expr::Binary { left, right, .. } => 1 + depth(left).max(depth(right)),
        Expr::Call { args, .. } => 1 + args.iter().map(depth).max().unwrap_or(0),
        _ => 1,
    }
}

/// The conversions that are a mask of low ones (`Convert::masked`, oracle
/// lift29 FC 2183, 2187; lift38 FC 2360, 2362; lift58 FC 2585).
fn mask_of(convert: Convert) -> Option<(Width, u32)> {
    match convert {
        Convert::WordToByte | Convert::IntToByte | Convert::IntToChar => Some((Width::Word, 0xFF)),
        Convert::DWordToByte | Convert::DIntToByte => Some((Width::Dword, 0xFF)),
        Convert::IntToDWord => Some((Width::Dword, 0xFFFF)),
        _ => None,
    }
}

fn rank(num: Num) -> u8 {
    match num {
        Num::Int => 0,
        Num::DInt => 1,
        Num::Real => 2,
    }
}

fn convert_named(name: &str) -> Option<Convert> {
    Convert::ALL
        .into_iter()
        .find(|convert| convert.function() == name)
}

fn arith_of(op: BinOp) -> Option<Arith> {
    Some(match op {
        BinOp::Add => Arith::Add,
        BinOp::Sub => Arith::Sub,
        BinOp::Mul => Arith::Mul,
        BinOp::Div => Arith::Div,
        BinOp::Mod => Arith::Mod,
        _ => return None,
    })
}

fn logic_of(op: BinOp) -> Option<Logic> {
    Some(match op {
        BinOp::And => Logic::And,
        BinOp::Or => Logic::Or,
        BinOp::Xor => Logic::Xor,
        _ => return None,
    })
}

fn compare_of(op: BinOp) -> Option<Compare> {
    Some(match op {
        BinOp::Eq => Compare::Eq,
        BinOp::Ne => Compare::Ne,
        BinOp::Gt => Compare::Gt,
        BinOp::Lt => Compare::Lt,
        BinOp::Ge => Compare::Ge,
        BinOp::Le => Compare::Le,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(value: Expr, stored: Option<Expr>) -> Held {
        Held {
            exprs: Vec::new(),
            value,
            ty: Ty::Num(Num::Int),
            stored,
        }
    }

    #[test]
    fn epilogue_reads_the_flag_only_where_the_code_branches() {
        let flag = |rlo_set| {
            let mut steps = Vec::new();
            if rlo_set {
                steps.push(Step::Clr);
            }
            steps.push(Step::Logic {
                op: Logic::And,
                negate: false,
                cell: BitCell::Var(7),
            });
            steps.push(Step::Save);
            steps
        };
        // (flag read, RLO set, steps). One basic block without Scl_SetOKFlag
        // ends in a bare `SAVE` (oracle c10a FC20028, c10b FC20306 as
        // the single block); with branches `A flag; SAVE`, and after a landing
        // that has code `CLR; A flag; SAVE` (c10a FC20019, c10b FC20163).
        for (read, rlo_set, want) in [
            (None, false, vec![Step::Save]),
            (None, true, vec![Step::Save]),
            (Some(7), false, flag(false)),
            (Some(7), true, flag(true)),
        ] {
            assert_eq!(epilogue_steps(read, rlo_set), want, "{read:?} {rlo_set}");
        }
    }

    #[test]
    fn accu2_serves_stored_name_or_literal() {
        let var = |n: &str| Expr::Var(n.into());
        // (held value, held stored, wanted, as first operand, served)
        for (value, stored, want, first, served) in [
            (Expr::Int(5), Some(var("kv")), var("kv"), false, true),
            (Expr::Int(5), None, Expr::Int(5), false, true),
            (var("kx"), None, var("kx"), false, false),
            (var("kx"), None, var("kx"), true, true),
            (Expr::Int(5), None, Expr::Int(6), true, false),
        ] {
            assert_eq!(
                served_from(&held(value, stored), &want, first),
                served,
                "{want:?} first={first}"
            );
        }
    }
}
