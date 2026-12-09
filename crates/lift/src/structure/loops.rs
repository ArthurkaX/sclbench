//! Loops: WHILE, REPEAT and FOR read off a header and the latch that
//! jumps back to it (the templates in the module doc of `structure`).

use super::{Loop, Parser};
use crate::{
    ast::{BinOp, Expr, Stmt},
    error::Unsupported,
    exec::LiftedExit,
};

impl Parser<'_> {
    /// The loop headed by block `header`, pushed onto `stmts` (a FOR takes
    /// its start assignment back from them); returns the block after it.
    pub(super) fn cycle(
        &mut self,
        header: usize,
        stmts: &mut Vec<Stmt>,
    ) -> Result<usize, Unsupported> {
        let latch = self.blocks[header]
            .latch
            .ok_or_else(|| self.unsupported(header))?;
        self.open.insert(header);
        let stmt = self.loop_stmt(header, latch, stmts);
        self.open.remove(&header);
        stmts.push(stmt?);
        Ok(latch + 1)
    }

    fn loop_stmt(
        &mut self,
        header: usize,
        latch: usize,
        stmts: &mut Vec<Stmt>,
    ) -> Result<Stmt, Unsupported> {
        let exit = latch + 1;
        let last = &self.blocks[latch];
        if let LiftedExit::Branch {
            cond,
            target,
            on: false,
            ..
        } = &last.exit
            && *target == header
        {
            let until = cond.clone();
            let next = self.stmts(latch).is_empty().then_some(latch);
            self.until.insert(latch);
            let body = self.inside(exit, next, |parser| parser.sequence(header, exit, exit));
            self.until.remove(&latch);
            return Ok(Stmt::Repeat { body: body?, until });
        }
        if last.exit != LiftedExit::Goto(header) {
            return Err(self.unsupported(latch));
        }
        if let Some(stmt) = self.for_by(header, latch, stmts)? {
            return Ok(stmt);
        }
        let head = &self.blocks[header];
        if head.stmts.is_empty()
            && let LiftedExit::Branch {
                cond,
                target,
                on: false,
                spilled_bound,
            } = &head.exit
            && self.same(*target, exit)
        {
            let cond = cond.clone();
            if let Some(stmt) = self.for_loop(header, latch, &cond, *spilled_bound, stmts)? {
                return Ok(stmt);
            }
            // A spilled end value is evaluated once: only FOR does that.
            if *spilled_bound {
                return Err(self.unsupported(header));
            }
            // The head's label and the exit's come before the body's.
            let entry = self.numbers[header].map(|head| u32::from(head) + 2);
            let body = self.inside(exit, Some(header), |parser| {
                parser.entry = entry;
                parser.sequence(header + 1, exit, header)
            })?;
            return Ok(Stmt::While { cond, body });
        }
        // WHILE TRUE: the body starts at the header (lift6 FC 1863).
        let body = self.inside(exit, Some(header), |parser| {
            parser.sequence(header, exit, header)
        })?;
        Ok(Stmt::While {
            cond: Expr::Bool(true),
            body,
        })
    }

    /// The WHILE headed by `header` as a FOR, when its test, the statement
    /// before it and its last statement are the FOR template. A body the
    /// FOR does not account for gives `None` when a WHILE could stand
    /// instead (a constant end value).
    fn for_loop(
        &mut self,
        header: usize,
        latch: usize,
        cond: &Expr,
        spilled: bool,
        stmts: &mut Vec<Stmt>,
    ) -> Result<Option<Stmt>, Unsupported> {
        let last = &self.blocks[latch];
        let Some(mut shape) = ForShape::of(cond, &last.stmts, last.kept_addend, stmts) else {
            return Ok(None);
        };
        // A FOR spills an end value held in a plain variable before the
        // loop and tests against the spill (lift10 FC 1939; lift223 FC 3885
        // with Scl_CreateDebugInfo too): a test against the variable itself
        // is a WHILE (lift228h FC 3902). A member of an FC's STRUCT formal
        // is read through its pointer on each test instead (lift40h FC 2405).
        if !spilled
            && matches!(&shape.end, Expr::Var(name) if name.chars().all(|c| c.is_alphanumeric() || c == '_'))
        {
            if !self.cleared_exit(latch) {
                return Ok(None);
            }
            // An end value computed from the variable is not spilled, `TO t
            // + 0` tests `L #i; L #t; <=I` as the WHILE does, but its exit
            // is a FOR's: a lone `CLR` with Scl_CreateDebugInfo when a label
            // follows (oracle lift806 FB24601, FB24603, FC24607; the WHILE,
            // FB24605, jumps past). Without the option both are the same code.
            shape.end = Expr::Binary {
                op: BinOp::Add,
                left: Box::new(shape.end),
                right: Box::new(Expr::Int(0)),
            };
        }
        self.for_stmt(
            shape,
            Body {
                header,
                first: header + 1,
                latch,
            },
            spilled,
            stmts,
        )
    }

    /// Whether the block after `latch` is a lone `CLR` only the loop's
    /// test jumps to.
    fn cleared_exit(&self, latch: usize) -> bool {
        let exit = latch + 1;
        let jumps = self
            .blocks
            .iter()
            .filter(|block| match block.exit {
                LiftedExit::Goto(target) | LiftedExit::Branch { target, .. } => target == exit,
                LiftedExit::Fall | LiftedExit::End => false,
            })
            .count();
        self.blocks.get(exit).is_some_and(|block| block.cleared) && jumps == 1
    }

    /// A FOR whose step is not a constant: the header picks the test by
    /// the step's sign, kept in a scratch bit set before the loop to
    /// `ABS(step) = step`, `CLR; A L 10.2; JC up; L #i; L LW 14; >=I; JCN
    /// exit; JU body; up: L #i; L LW 14; <=I; JCN exit; body: ..` (oracle
    /// lift28 FC 2160). The step is spilled, evaluated once, so only a FOR
    /// fits.
    fn for_by(
        &mut self,
        header: usize,
        latch: usize,
        stmts: &mut Vec<Stmt>,
    ) -> Result<Option<Stmt>, Unsupported> {
        let exit = latch + 1;
        let body = header + 4;
        let Some(test) = self.blocks.get(header..body).filter(|_| body <= latch) else {
            return Ok(None);
        };
        let to_exit = |at: usize| match &test[at].exit {
            LiftedExit::Branch {
                cond,
                target,
                on: false,
                ..
            } if self.same(*target, exit) => Some(cond),
            _ => None,
        };
        let shape = match (&test[0].exit, to_exit(1), &test[2].exit, to_exit(3)) {
            (
                LiftedExit::Branch {
                    cond: direction,
                    target,
                    on: true,
                    ..
                },
                Some(falling),
                LiftedExit::Goto(to_body),
                Some(rising),
            ) if *target == header + 3
                && self.same(*to_body, body)
                && test.iter().all(|block| block.stmts.is_empty()) =>
            {
                let tests = Tests {
                    direction,
                    falling,
                    rising,
                };
                ForShape::by(&tests, &self.blocks[latch].stmts, stmts)
            }
            _ => None,
        };
        match shape {
            Some(shape) => {
                let blocks = Body {
                    header,
                    first: body,
                    latch,
                };
                self.for_stmt(shape, blocks, true, stmts)
            }
            None => Ok(None),
        }
    }

    /// The FOR of `shape` with the body's blocks less the increment; the
    /// start assignment is taken back from `stmts`.
    fn for_stmt(
        &mut self,
        shape: ForShape,
        Body {
            header,
            first,
            latch,
        }: Body,
        spilled: bool,
        stmts: &mut Vec<Stmt>,
    ) -> Result<Option<Stmt>, Unsupported> {
        let exit = latch + 1;
        let next = (self.blocks[latch].stmts.len() == 1).then_some(latch);
        // A FOR's CONTINUE goes to the increment, a block of its own; with
        // the increment after other statements in the latch there is none,
        // and a jump to the head from the body is a WHILE's CONTINUE (oracle
        // lift808 FB25462, `WHILE .. DO IF f THEN CONTINUE; END_IF; ..; i :=
        // i + 2; END_WHILE`).
        if !spilled && next.is_none() && self.jumps_to_head(header, latch) {
            return Ok(None);
        }
        self.trimmed.insert(latch);
        // A FOR takes the labels of a WHILE (`numbered`), whatever its
        // step: the head's, the exit's and the body's from the head's.
        let entry = self.numbers[header].map(|head| u32::from(head) + 2);
        let body = self.inside(exit, next, |parser| {
            parser.entry = entry;
            parser.sequence(first, exit, header)
        });
        self.trimmed.remove(&latch);
        // With a constant end value a WHILE may stand instead (its CONTINUE
        // goes to the test, not to the increment); a spilled one is FOR
        // only, and the body's own refusal says why.
        let body = match body {
            Ok(body) if !assigns(&body, &shape.counter) => body,
            Err(error) if spilled => return Err(error),
            _ => return Ok(None),
        };
        stmts.pop();
        Ok(Some(Stmt::For {
            counter: shape.counter,
            start: shape.start,
            end: shape.end,
            step: shape.step,
            body,
        }))
    }

    /// Whether a block of the body before `latch` jumps to the loop's head.
    fn jumps_to_head(&self, header: usize, latch: usize) -> bool {
        self.blocks[header + 1..latch].iter().any(|block| {
            matches!(block.exit,
                LiftedExit::Goto(target) | LiftedExit::Branch { target, .. } if self.same(target, header))
        })
    }

    fn inside<T>(
        &mut self,
        exit: usize,
        next: Option<usize>,
        parse: impl FnOnce(&mut Self) -> Result<T, Unsupported>,
    ) -> Result<T, Unsupported> {
        self.loops.push(Loop { exit, next });
        let result = parse(self);
        self.loops.pop();
        result
    }
}

/// The blocks of a FOR's body: from `first` to the `latch` that jumps
/// back to the `header`.
struct Body {
    header: usize,
    first: usize,
    latch: usize,
}

/// The tests in the header of a FOR with a step that is not a constant
/// ([`Parser::for_by`]).
struct Tests<'e> {
    direction: &'e Expr,
    falling: &'e Expr,
    rising: &'e Expr,
}

/// The parts of a FOR read off a WHILE: `counter <= end` (`>=` for a
/// negative step) as the test, `counter := start` before the loop and
/// `counter := counter + step` as the body's last statement (lift2 FC 1710,
/// lift6 FC 1850 `BY -1`: `>=I`, `L -1; +I`).
struct ForShape {
    counter: String,
    start: Expr,
    end: Expr,
    step: Expr,
}

impl ForShape {
    /// A constant step, whose sign the test agrees with.
    fn of(cond: &Expr, body: &[Stmt], kept: bool, before: &[Stmt]) -> Option<Self> {
        let (op, counter, end) = test(cond)?;
        let rising = match op {
            BinOp::Le => true,
            BinOp::Ge => false,
            _ => return None,
        };
        let (shape, Increment::CounterFirst) = Self::parts(counter, end, body, kept, before)?
        else {
            return None;
        };
        let Expr::Int(step) = shape.step else {
            return None;
        };
        (step != 0 && (step > 0) == rising).then_some(shape)
    }

    /// A step that is not a constant: `counter >= end` while the step is
    /// negative, `counter <= end` while `ABS(step) = step`.
    fn by(tests: &Tests<'_>, body: &[Stmt], before: &[Stmt]) -> Option<Self> {
        let (BinOp::Ge, counter, end) = test(tests.falling)? else {
            return None;
        };
        if test(tests.rising)? != (BinOp::Le, counter, end) {
            return None;
        }
        // The step is a spill, the left operand of `+I` as lifted (`L #i;
        // L LW 12; +I` is `s + i`), which only a FOR's increment can be.
        let (shape, _) = Self::parts(counter, end, body, false, before)?;
        let Expr::Binary {
            op: BinOp::Eq,
            left,
            right,
        } = tests.direction
        else {
            return None;
        };
        let abs = Expr::Call {
            name: "ABS",
            args: vec![shape.step.clone()],
        };
        (**left == abs && **right == shape.step).then_some(shape)
    }

    /// The start before the loop and the step of the increment; `kept`:
    /// the increment loads the counter alone ([`crate::exec::kept_addend`]).
    fn parts(
        counter: &str,
        end: &Expr,
        body: &[Stmt],
        kept: bool,
        before: &[Stmt],
    ) -> Option<(Self, Increment)> {
        let Some(Stmt::Assign { target, value }) = body.last() else {
            return None;
        };
        let Expr::Binary {
            op: BinOp::Add,
            left,
            right,
        } = value
        else {
            return None;
        };
        let var = Expr::Var(counter.to_owned());
        // When the body's last statement stores the counter, the counter
        // stays in ACCU for the increment and the rendered operand order
        // carries no evidence; the store's target may stand for the counter
        // (lift362 FC8406; FC8810, FC8814 in lift366).
        let alias = kept_counter(body, counter);
        let is_counter = |operand: &Expr| {
            *operand == var
                || matches!((operand, alias), (Expr::Var(name), Some(target)) if target.is_var(name))
        };
        let (step, order) = if is_counter(left) {
            (right.as_ref().clone(), Increment::CounterFirst)
        } else if is_counter(right)
            && kept
            && let Some(step) = kept_step(body, left)
        {
            (step, Increment::CounterFirst)
        } else if is_counter(right) {
            let order = if alias.is_some() {
                Increment::CounterFirst
            } else {
                Increment::StepFirst
            };
            (left.as_ref().clone(), order)
        } else {
            return None;
        };
        let Some(Stmt::Assign {
            target: started,
            value: start,
        }) = before.last()
        else {
            return None;
        };
        let shape = ForShape {
            counter: counter.to_owned(),
            start: start.clone(),
            end: end.clone(),
            step,
        };
        (target.is_var(counter) && started.is_var(counter)).then_some((shape, order))
    }
}

/// The target of the body's last statement before the latch when that
/// statement stores the counter, `x := i; i := i + 1`.
fn kept_counter<'b>(body: &'b [Stmt], counter: &str) -> Option<&'b Expr> {
    let Some(Stmt::Assign {
        target,
        value: Expr::Var(source),
    }) = body.get(body.len().checked_sub(2)?)
    else {
        return None;
    };
    (source == counter).then_some(target)
}

/// The constant step an increment that loads the counter alone takes from
/// ACCU, as `operand` names it: the literal, or the variable the body last
/// stored it in. The body leaves it there by storing it, `FOR i := 1 TO 4
/// DO t := 1; END_FOR` is `L 1; T #t; L #i; +I` (oracle lift481 FC11203,
/// FC11204, FC11206; lift480 FC11182), by comparing with it, `b := x <> 1`
/// is `L #x; L 1; <>I; = #b; L #i; +I`, or takes it back after one copy,
/// `L 1; T #ti; L #rec.mreal; T #kq; TAK; L #i; +I` (oracle lift697
/// FC15501-FC15512; the pairwise fuzzer, seed 221's FB20237, seed 95's
/// FC20236, seed 519's FB20172). A DINT folded to a constant is stored
/// through its conversion, `DINT_TO_INT(d / d)` is `L 1; T #t` (seed 2's
/// FB20027).
fn kept_step(body: &[Stmt], operand: &Expr) -> Option<Expr> {
    let value = match operand {
        Expr::Var(_) => body
            .split_last()?
            .1
            .iter()
            .rev()
            .find_map(|stmt| match stmt {
                Stmt::Assign { target, value } if target == operand => Some(value),
                _ => None,
            })?,
        _ => operand,
    };
    integer(value).map(Expr::Int)
}

/// An INT or DINT constant, also through a conversion between the two.
pub(super) fn integer(expr: &Expr) -> Option<i32> {
    match expr {
        Expr::Int(value) => Some(*value),
        Expr::Call {
            name: "DINT_TO_INT" | "INT_TO_DINT",
            args,
        } => match args.as_slice() {
            [arg] => integer(arg),
            _ => None,
        },
        _ => None,
    }
}

/// Which operand of a FOR's increment `counter + step` is the counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Increment {
    CounterFirst,
    StepFirst,
}

/// `counter op end`, a FOR's test.
fn test(cond: &Expr) -> Option<(BinOp, &str, &Expr)> {
    let Expr::Binary { op, left, right } = cond else {
        return None;
    };
    let Expr::Var(counter) = left.as_ref() else {
        return None;
    };
    Some((*op, counter, right))
}

/// Whether any statement assigns `name`: a FOR body may not.
fn assigns(stmts: &[Stmt], name: &str) -> bool {
    stmts.iter().any(|stmt| match stmt {
        Stmt::Assign {
            target,
            value: Expr::Invoke(invoke),
        } => target.is_var(name) || invoke.writes(name),
        Stmt::Assign { target, .. } => target.is_var(name),
        Stmt::Call(invoke) => invoke.writes(name),
        Stmt::If {
            then, otherwise, ..
        } => {
            assigns(then, name)
                || otherwise
                    .as_deref()
                    .is_some_and(|stmts| assigns(stmts, name))
        }
        Stmt::While { body, .. } | Stmt::Repeat { body, .. } => assigns(body, name),
        Stmt::For { counter, body, .. } => counter == name || assigns(body, name),
        Stmt::Case {
            arms, otherwise, ..
        } => {
            arms.iter().any(|arm| assigns(&arm.body, name))
                || otherwise
                    .as_deref()
                    .is_some_and(|stmts| assigns(stmts, name))
        }
        Stmt::Exit | Stmt::Continue | Stmt::Return | Stmt::Goto(_) | Stmt::Label(_) => false,
    })
}
