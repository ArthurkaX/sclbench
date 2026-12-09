//! The calls a lifted block makes, as statements and inside expressions,
//! and where it uses an instance besides calling it, for the tools that
//! list a block's callers with their actuals. Each is found with the
//! control flow it stands in: the CASE label or the FOR loop around a use
//! is often what tells what it is for.

use crate::{
    ast::{Block, Expr, Invoke, Stmt},
    print::{Note, line_notes},
};
use std::collections::BTreeSet;

/// A line of a block using a variable, with the control flow it stands in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    /// The line as the source has it: `QW1200 := STAT154.OUT27;`,
    /// `IF STAT154.OUT3 THEN`, the actual of another call
    /// `STAT0(IN0 := STAT154.OUT28)`.
    pub line: String,
    /// The statements around it from the outside in, each by its head:
    /// `CASE mode OF 5:`, `FOR i := 1 TO 20 DO`, `IF a THEN`, an ELSIF
    /// with the conditions before it `IF a .. ELSIF b THEN`, an ELSE
    /// with the ones it negates `IF a .. ELSE`; empty at the top level.
    pub within: Vec<String>,
}

/// A call with the control flow it stands in, as for a [`Use`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed<'a> {
    pub invoke: &'a Invoke,
    pub within: Vec<String>,
}

impl Block {
    /// Every call of an FC or FB in the body, in source order.
    pub fn invokes(&self) -> Vec<&Invoke> {
        self.placed_invokes()
            .into_iter()
            .map(|placed| placed.invoke)
            .collect()
    }

    /// Calls `each` on every call of an FC or FB in the body, in source
    /// order, a call in an actual before the call it is passed to: a tool
    /// passing an actual through a view of it changes the call.
    pub fn each_invoke_mut(&mut self, each: &mut impl FnMut(&mut Invoke)) {
        stmts_invokes_mut(&mut self.body, each);
    }

    /// Every call of an FC or FB in the body, in source order, with the
    /// control flow around it.
    pub fn placed_invokes(&self) -> Vec<Placed<'_>> {
        placed(&self.body)
    }

    /// Every assignment `target := value` in the body, in source order.
    pub fn assignments(&self) -> Vec<(&Expr, &Expr)> {
        let mut found = Vec::new();
        walk(&self.body, &mut Vec::new(), &mut |line, _| {
            if let Line::Assign { target, value } = line {
                found.push((target, value));
            }
        });
        found
    }

    /// The lines that use variable `root` (an instance: a static or
    /// `DB15`) other than its own calls, in source order.
    pub fn uses_of(&self, root: &str) -> Vec<Use> {
        uses(&self.body, root, None)
    }

    /// [`Self::uses_of`] with each line's notes after it, as
    /// [`Block::noted`] writes them; a call's line has the notes of the
    /// actual it shows.
    pub fn uses_of_noted(&self, root: &str, note: &Note<'_>) -> Vec<Use> {
        uses(&self.body, root, Some(note))
    }
}

fn placed(body: &[Stmt]) -> Vec<Placed<'_>> {
    let mut found = Vec::new();
    walk(body, &mut Vec::new(), &mut |line, within| {
        let mut calls = Vec::new();
        match line {
            Line::Call(invoke) => call(invoke, &mut calls),
            line => line.exprs().into_iter().for_each(|e| expr(e, &mut calls)),
        }
        found.extend(calls.into_iter().map(|invoke| Placed {
            invoke,
            within: within.to_vec(),
        }));
    });
    found
}

fn stmts_invokes_mut(stmts: &mut [Stmt], each: &mut impl FnMut(&mut Invoke)) {
    for stmt in stmts {
        match stmt {
            Stmt::Assign { target, value } => {
                expr_invokes_mut(target, each);
                expr_invokes_mut(value, each);
            }
            Stmt::If {
                cond,
                then,
                otherwise,
                ..
            } => {
                expr_invokes_mut(cond, each);
                stmts_invokes_mut(then, each);
                if let Some(otherwise) = otherwise {
                    stmts_invokes_mut(otherwise, each);
                }
            }
            Stmt::While { cond, body } => {
                expr_invokes_mut(cond, each);
                stmts_invokes_mut(body, each);
            }
            Stmt::Repeat { body, until } => {
                stmts_invokes_mut(body, each);
                expr_invokes_mut(until, each);
            }
            Stmt::For {
                start,
                end,
                step,
                body,
                ..
            } => {
                [start, end, step]
                    .into_iter()
                    .for_each(|e| expr_invokes_mut(e, each));
                stmts_invokes_mut(body, each);
            }
            Stmt::Case {
                selector,
                arms,
                otherwise,
            } => {
                expr_invokes_mut(selector, each);
                for arm in arms {
                    stmts_invokes_mut(&mut arm.body, each);
                }
                if let Some(otherwise) = otherwise {
                    stmts_invokes_mut(otherwise, each);
                }
            }
            Stmt::Call(invoke) => invoke_mut(invoke, each),
            Stmt::Exit | Stmt::Continue | Stmt::Return | Stmt::Goto(_) | Stmt::Label(_) => {}
        }
    }
}

fn invoke_mut(invoke: &mut Invoke, each: &mut impl FnMut(&mut Invoke)) {
    for arg in &mut invoke.args {
        expr_invokes_mut(&mut arg.actual, each);
    }
    each(invoke);
}

fn expr_invokes_mut(e: &mut Expr, each: &mut impl FnMut(&mut Invoke)) {
    match e {
        Expr::Invoke(invoke) => invoke_mut(invoke, each),
        Expr::Not(of) | Expr::Neg(of) | Expr::Param(_, of) => expr_invokes_mut(of, each),
        Expr::Call { args, .. } => args.iter_mut().for_each(|a| expr_invokes_mut(a, each)),
        Expr::Binary { left, right, .. } => {
            expr_invokes_mut(left, each);
            expr_invokes_mut(right, each);
        }
        Expr::Shift { of, count, .. } => {
            expr_invokes_mut(of, each);
            expr_invokes_mut(count, each);
        }
        Expr::Index { groups, .. } => groups
            .iter_mut()
            .flat_map(|group| group.subscripts.iter_mut())
            .for_each(|sub| expr_invokes_mut(sub, each)),
        Expr::Through { db, subscripts, .. } => {
            expr_invokes_mut(db, each);
            subscripts
                .iter_mut()
                .for_each(|sub| expr_invokes_mut(sub, each));
        }
        _ => {}
    }
}

fn uses(body: &[Stmt], root: &str, note: Option<&Note<'_>>) -> Vec<Use> {
    let mut found = Vec::new();
    walk(body, &mut Vec::new(), &mut |line, within| {
        found.extend(line.using(root).into_iter().map(|(text, exprs)| Use {
            line: match note {
                Some(note) => text + &line_notes(note, exprs),
                None => text,
            },
            within: within.to_vec(),
        }));
    });
    found
}

fn mentions(e: &Expr, root: &str) -> bool {
    let mut names = BTreeSet::new();
    e.named_vars(&mut names);
    names.contains(root)
}

/// A line of the source holding expressions, as a walk meets it.
#[derive(Clone, Copy)]
enum Line<'a> {
    Assign {
        target: &'a Expr,
        value: &'a Expr,
    },
    Call(&'a Invoke),
    /// `IF cond THEN`, or `ELSIF cond THEN` for a later IF of a chain.
    If {
        cond: &'a Expr,
        elsif: bool,
    },
    While(&'a Expr),
    Until(&'a Expr),
    Case(&'a Expr),
    For(For<'a>),
}

/// A FOR statement's head.
#[derive(Clone, Copy)]
struct For<'a> {
    counter: &'a str,
    start: &'a Expr,
    end: &'a Expr,
    step: &'a Expr,
}

impl For<'_> {
    /// `FOR i := 1 TO n DO`, `BY` only for a step other than 1 as the
    /// printer writes it; each expression through `show`.
    fn head(&self, show: impl Fn(&Expr) -> String) -> String {
        let mut text = format!(
            "FOR {} := {} TO {}",
            self.counter,
            show(self.start),
            show(self.end)
        );
        if *self.step != Expr::Int(1) {
            text += &format!(" BY {}", show(self.step));
        }
        text + " DO"
    }
}

impl<'a> Line<'a> {
    /// Its expressions in the order the source writes them; a call's are
    /// its actuals.
    fn exprs(self) -> Vec<&'a Expr> {
        match self {
            Line::Assign { target, value } => vec![target, value],
            Line::Call(invoke) => invoke.args.iter().map(|arg| &arg.actual).collect(),
            Line::If { cond: e, .. } | Line::While(e) | Line::Until(e) | Line::Case(e) => vec![e],
            Line::For(f) => vec![f.start, f.end, f.step],
        }
    }

    /// The text of the line once if it names `root`; for a call of
    /// another block, one `FC2(formal := actual)` per actual naming it,
    /// and nothing for a call of `root` itself. Each with the
    /// expressions it shows.
    fn using(self, root: &str) -> Vec<(String, Vec<&'a Expr>)> {
        let named = self.exprs().into_iter().any(|e| mentions(e, root));
        match self {
            Line::Call(invoke) if invoke.block == root => Vec::new(),
            Line::Call(invoke) => invoke
                .args
                .iter()
                .filter(|arg| mentions(&arg.actual, root))
                .map(|arg| {
                    let text = format!("{}({} := {})", invoke.block, arg.formal, arg.actual);
                    (text, vec![&arg.actual])
                })
                .collect(),
            Line::For(f) if named || mentions(&Expr::Var(f.counter.to_owned()), root) => {
                vec![(f.head(Expr::to_string), self.exprs())]
            }
            line if named => vec![(line.text(), line.exprs())],
            _ => Vec::new(),
        }
    }

    /// The line as the printer writes it, for any but a call.
    fn text(self) -> String {
        match self {
            Line::Assign { target, value } => format!("{target} := {value};"),
            Line::Call(invoke) => format!("{invoke};"),
            Line::If { cond, elsif: false } => format!("IF {cond} THEN"),
            Line::If { cond, elsif: true } => format!("ELSIF {cond} THEN"),
            Line::While(cond) => format!("WHILE {cond} DO"),
            Line::Until(until) => format!("UNTIL {until}"),
            Line::Case(selector) => format!("CASE {selector} OF"),
            Line::For(f) => f.head(Expr::to_string),
        }
    }
}

/// More of a condition is noise in the head of the control flow around a
/// line: cut there.
const SHOWN: usize = 120;

/// `e` as the source writes it, cut after [`SHOWN`] characters.
fn shown(e: &Expr) -> String {
    let text = e.to_string();
    match text.char_indices().nth(SHOWN) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text,
    }
}

type Visit<'v, 'a> = dyn FnMut(Line<'a>, &[String]) + 'v;

/// Every line of `list` and of the bodies nested in it in source order,
/// each with the heads of the statements around it (`within` holds the
/// ones around `list`).
fn walk<'a>(list: &'a [Stmt], within: &mut Vec<String>, visit: &mut Visit<'_, 'a>) {
    for s in list {
        statement(s, within, visit);
    }
}

fn statement<'a>(s: &'a Stmt, within: &mut Vec<String>, visit: &mut Visit<'_, 'a>) {
    match s {
        Stmt::Assign { target, value } => visit(Line::Assign { target, value }, within),
        Stmt::Call(invoke) => visit(Line::Call(invoke), within),
        Stmt::If {
            cond,
            then,
            otherwise,
            ..
        } => if_chain(cond, then, otherwise.as_deref(), within, visit),
        Stmt::While { cond, body } => {
            visit(Line::While(cond), within);
            nest(body, format!("WHILE {} DO", shown(cond)), within, visit);
        }
        Stmt::Repeat { body, until } => {
            let head = format!("REPEAT .. UNTIL {}", shown(until));
            nest(body, head, within, visit);
            visit(Line::Until(until), within);
        }
        Stmt::For {
            counter,
            start,
            end,
            step,
            body,
        } => {
            let head = For {
                counter,
                start,
                end,
                step,
            };
            visit(Line::For(head), within);
            nest(body, head.head(shown), within, visit);
        }
        Stmt::Case {
            selector,
            arms,
            otherwise,
        } => {
            visit(Line::Case(selector), within);
            let selector = shown(selector);
            for arm in arms {
                let labels = crate::print::labels(&arm.labels);
                nest(
                    &arm.body,
                    format!("CASE {selector} OF {labels}:"),
                    within,
                    visit,
                );
            }
            if let Some(otherwise) = otherwise {
                nest(otherwise, format!("CASE {selector} OF ELSE"), within, visit);
            }
        }
        Stmt::Exit | Stmt::Continue | Stmt::Return | Stmt::Goto(_) | Stmt::Label(_) => {}
    }
}

fn nest<'a>(body: &'a [Stmt], head: String, within: &mut Vec<String>, visit: &mut Visit<'_, 'a>) {
    within.push(head);
    walk(body, within, visit);
    within.pop();
}

/// An IF and the ELSIFs chained to it as the printer writes them (an IF
/// marked `chained` alone in an ELSE): a branch's head names the
/// conditions before it, which it stands after.
fn if_chain<'a>(
    mut cond: &'a Expr,
    mut then: &'a [Stmt],
    mut otherwise: Option<&'a [Stmt]>,
    within: &mut Vec<String>,
    visit: &mut Visit<'_, 'a>,
) {
    let mut heads: Vec<String> = Vec::new();
    loop {
        let elsif = !heads.is_empty();
        if elsif {
            within.push(format!("{} ..", heads.join(" .. ")));
        }
        visit(Line::If { cond, elsif }, within);
        if elsif {
            within.pop();
        }
        let keyword = if elsif { "ELSIF" } else { "IF" };
        heads.push(format!("{keyword} {}", shown(cond)));
        nest(then, format!("{} THEN", heads.join(" .. ")), within, visit);
        match otherwise {
            Some(
                [
                    Stmt::If {
                        cond: next,
                        then: body,
                        otherwise: rest,
                        chained: true,
                    },
                ],
            ) => (cond, then, otherwise) = (next, body, rest.as_deref()),
            Some(rest) => {
                let head = format!("{} .. ELSE", heads.join(" .. "));
                return nest(rest, head, within, visit);
            }
            None => return,
        }
    }
}

/// The call, then the calls in its actuals: a call's actuals are evaluated
/// before it, but it is the one written first.
fn call<'a>(invoke: &'a Invoke, found: &mut Vec<&'a Invoke>) {
    found.push(invoke);
    invoke.args.iter().for_each(|arg| expr(&arg.actual, found));
}

fn expr<'a>(e: &'a Expr, found: &mut Vec<&'a Invoke>) {
    match e {
        Expr::Invoke(invoke) => call(invoke, found),
        Expr::Not(of) | Expr::Neg(of) | Expr::Param(_, of) => expr(of, found),
        Expr::Call { args, .. } => args.iter().for_each(|a| expr(a, found)),
        Expr::Binary { left, right, .. } => {
            expr(left, found);
            expr(right, found);
        }
        Expr::Shift { of, count, .. } => {
            expr(of, found);
            expr(count, found);
        }
        Expr::Index { groups, .. } => groups
            .iter()
            .flat_map(|g| &g.subscripts)
            .for_each(|sub| expr(sub, found)),
        Expr::Through { db, subscripts, .. } => {
            expr(db, found);
            subscripts.iter().for_each(|sub| expr(sub, found));
        }
        Expr::Var(_)
        | Expr::Int(_)
        | Expr::Real(_)
        | Expr::BitString { .. }
        | Expr::Time(_)
        | Expr::TimeOfDay(_)
        | Expr::Date(_)
        | Expr::Char(_)
        | Expr::Text(_)
        | Expr::DateAndTime(_)
        | Expr::Bool(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::{Use, placed, uses};
    use crate::ast::{Arg, Arm, BinOp, Expr, Flow, Invoke, Label, Stmt};

    fn invoke(block: &str, actual: Expr) -> Invoke {
        Invoke {
            block: block.into(),
            conversion: None,
            args: vec![Arg {
                formal: "x".into(),
                actual,
                flow: Flow::In,
            }],
        }
    }

    /// A call is found where it stands: a statement, a nested body, an
    /// operand, the actual of another call.
    #[test]
    fn calls_are_found_in_statements_and_expressions() {
        let var = |name: &str| Expr::Var(name.into());
        let body = [
            Stmt::Call(invoke("FC1", Expr::Invoke(invoke("FC2", var("a"))))),
            Stmt::If {
                cond: Expr::Binary {
                    op: BinOp::Gt,
                    left: Box::new(Expr::Invoke(invoke("FC3", var("b")))),
                    right: Box::new(Expr::Int(0)),
                },
                then: vec![Stmt::Call(invoke("STAT0", var("c")))],
                otherwise: Some(vec![Stmt::Assign {
                    target: var("d"),
                    value: Expr::Not(Box::new(Expr::Invoke(invoke("FC4", var("e"))))),
                }]),
                chained: false,
            },
            Stmt::While {
                cond: var("f"),
                body: vec![Stmt::Call(invoke("FB5.DB6", var("g"))), Stmt::Exit],
            },
        ];
        let found = placed(&body);
        let names = found
            .iter()
            .map(|p| p.invoke.block.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, ["FC1", "FC2", "FC3", "STAT0", "FC4", "FB5.DB6"]);
    }

    /// An instance is used where an expression reads or writes one of its
    /// members, its own call aside; a nested body is searched too.
    #[test]
    fn the_uses_of_an_instance_are_its_members_outside_its_call() {
        let var = |name: &str| Expr::Var(name.into());
        let body = [
            Stmt::Call(invoke("inst", var("x.y"))),
            Stmt::Assign {
                target: var("inst.a"),
                value: Expr::Int(1),
            },
            Stmt::Assign {
                target: var("instance2.a"),
                value: Expr::Int(2),
            },
            Stmt::If {
                cond: var("inst.done"),
                then: vec![
                    Stmt::Assign {
                        target: var("q"),
                        value: Expr::Not(Box::new(var("inst.busy"))),
                    },
                    Stmt::Call(invoke("other", var("inst.out[1]"))),
                ],
                otherwise: None,
                chained: false,
            },
        ];
        let found = uses(&body, "inst", None);
        let lines = found.iter().map(|u| u.line.as_str()).collect::<Vec<_>>();
        assert_eq!(
            lines,
            [
                "inst.a := 1;",
                "IF inst.done THEN",
                "q := NOT inst.busy;",
                "other(x := inst.out[1])",
            ]
        );
    }

    fn var(name: &str) -> Expr {
        Expr::Var(name.into())
    }

    fn assign(target: &str, value: Expr) -> Stmt {
        Stmt::Assign {
            target: var(target),
            value,
        }
    }

    fn when(cond: Expr, then: Vec<Stmt>, otherwise: Option<Vec<Stmt>>, chained: bool) -> Stmt {
        Stmt::If {
            cond,
            then,
            otherwise,
            chained,
        }
    }

    /// A use carries the heads of the statements around it from the outside
    /// in: the CASE label, the FOR loop, an ELSIF with the conditions before
    /// it, an ELSE with the ones it negates; a condition naming the root is
    /// a use where it stands.
    #[test]
    fn a_use_carries_the_control_flow_around_it() {
        let both = Expr::Binary {
            op: BinOp::And,
            left: Box::new(var("a")),
            right: Box::new(var("b")),
        };
        // IF a AND b THEN .. ELSIF c THEN .. ELSIF inst.ok THEN ; ELSE ..
        let chain = when(
            both,
            vec![assign("x", var("inst.v"))],
            Some(vec![when(
                var("c"),
                vec![assign("y", var("inst.w"))],
                Some(vec![when(
                    var("inst.ok"),
                    Vec::new(),
                    Some(vec![assign("z", var("inst.z"))]),
                    true,
                )]),
                true,
            )]),
            false,
        );
        let body = [
            Stmt::Case {
                selector: var("mode"),
                arms: vec![
                    Arm {
                        labels: vec![Label::Value(1), Label::Range(3, 4)],
                        body: vec![assign("inst.one", Expr::Int(1))],
                    },
                    Arm {
                        labels: vec![Label::Value(5)],
                        body: vec![Stmt::For {
                            counter: "i".into(),
                            start: Expr::Int(1),
                            end: Expr::Int(20),
                            step: Expr::Int(1),
                            body: vec![chain],
                        }],
                    },
                ],
                otherwise: Some(vec![Stmt::While {
                    cond: var("w"),
                    body: vec![assign("q", var("inst.q"))],
                }]),
            },
            Stmt::Repeat {
                body: vec![assign("r", var("inst.r"))],
                until: var("inst.done"),
            },
            assign("inst.top", Expr::Int(1)),
        ];
        let (five, for_i) = ("CASE mode OF 5:", "FOR i := 1 TO 20 DO");
        // (line, within)
        let want: [(&str, &[&str]); 9] = [
            ("inst.one := 1;", &["CASE mode OF 1, 3..4:"]),
            ("x := inst.v;", &[five, for_i, "IF a AND b THEN"]),
            ("y := inst.w;", &[five, for_i, "IF a AND b .. ELSIF c THEN"]),
            (
                "ELSIF inst.ok THEN",
                &[five, for_i, "IF a AND b .. ELSIF c .."],
            ),
            (
                "z := inst.z;",
                &[
                    five,
                    for_i,
                    "IF a AND b .. ELSIF c .. ELSIF inst.ok .. ELSE",
                ],
            ),
            ("q := inst.q;", &["CASE mode OF ELSE", "WHILE w DO"]),
            ("r := inst.r;", &["REPEAT .. UNTIL inst.done"]),
            ("UNTIL inst.done", &[]),
            ("inst.top := 1;", &[]),
        ];
        let want = want
            .iter()
            .map(|(line, within)| Use {
                line: (*line).into(),
                within: within.iter().map(|head| (*head).into()).collect(),
            })
            .collect::<Vec<_>>();
        assert_eq!(uses(&body, "inst", None), want);
    }

    /// A FOR naming the root in its head is one use, written as the printer
    /// writes it; a condition past 120 characters is cut in a head, never in
    /// the line used.
    #[test]
    fn a_loop_head_is_one_use_and_a_long_condition_is_cut_in_heads() {
        let long = var(&"v".repeat(130));
        let body = [Stmt::For {
            counter: "i".into(),
            start: Expr::Int(0),
            end: var("inst.count"),
            step: Expr::Int(2),
            body: vec![Stmt::While {
                cond: long.clone(),
                body: vec![Stmt::Call(invoke("FC7", var("inst.v")))],
            }],
        }];
        let found = uses(&body, "inst", None);
        let head = "FOR i := 0 TO inst.count BY 2 DO";
        assert_eq!(found[0].line, head);
        assert!(found[0].within.is_empty());
        assert_eq!(found[1].line, "FC7(x := inst.v)");
        let cut = format!("WHILE {}… DO", "v".repeat(120));
        assert_eq!(found[1].within, [head.to_owned(), cut]);
        assert_eq!(found.len(), 2);
    }

    /// An address is used where its bit is named: `M2.0` is no member of
    /// `M2`, and `M2.0` is not `M2.1` (the root of an address keeps its
    /// bit, `ast::root`).
    #[test]
    fn an_address_is_used_where_its_bit_is_named() {
        let either = Expr::Binary {
            op: BinOp::Or,
            left: Box::new(var("a")),
            right: Box::new(var("M2.0")),
        };
        let body = [
            when(either, vec![assign("M2.1", Expr::Bool(true))], None, false),
            assign("M2.0", Expr::Bool(false)),
            Stmt::Call(invoke("FC5", var("M2.0"))),
        ];
        let lines = |root: &str| {
            uses(&body, root, None)
                .into_iter()
                .map(|u| u.line)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            lines("M2.0"),
            ["IF a OR M2.0 THEN", "M2.0 := FALSE;", "FC5(x := M2.0)"]
        );
        assert_eq!(lines("M2.1"), ["M2.1 := TRUE;"]);
        assert!(lines("M2").is_empty());
    }

    /// A call is placed in the control flow as a use is.
    #[test]
    fn a_call_carries_the_control_flow_around_it() {
        let body = [
            Stmt::Call(invoke("FC1", var("a"))),
            when(
                var("b"),
                Vec::new(),
                Some(vec![Stmt::Call(invoke("FB5.DB6", var("c")))]),
                false,
            ),
        ];
        let found = placed(&body)
            .into_iter()
            .map(|p| (p.invoke.block.as_str(), p.within))
            .collect::<Vec<_>>();
        assert_eq!(
            found,
            [
                ("FC1", vec![]),
                ("FB5.DB6", vec!["IF b .. ELSE".to_owned()])
            ]
        );
    }

    /// A noted use ends with the notes of the expressions it shows: a call's
    /// line those of the actual naming the root only.
    #[test]
    fn a_noted_use_ends_with_the_notes_of_what_it_shows() {
        let through = |byte| Expr::Through {
            db: Box::new(var("DB15")),
            width: sclbench_mc7::Width::Byte,
            subscripts: vec![Expr::Int(byte)],
        };
        let both = |left, right| Expr::Binary {
            op: BinOp::Add,
            left: Box::new(left),
            right: Box::new(right),
        };
        let mut call = invoke("FC2", var("inst.a"));
        call.args.push(Arg {
            formal: "y".into(),
            actual: through(6),
            flow: Flow::In,
        });
        let body = [
            assign("x", both(var("inst.b"), through(4))),
            Stmt::Call(call),
            assign("z", through(8)),
        ];
        let note = |e: &Expr| match e {
            Expr::Through { subscripts, .. } => Some(format!("DB15.at{}", subscripts[0])),
            _ => None,
        };
        let found = super::uses(&body, "inst", Some(&note));
        let lines = found.iter().map(|u| u.line.as_str()).collect::<Vec<_>>();
        assert_eq!(
            lines,
            ["x := inst.b + DB15.DB[4];  // DB15.at4", "FC2(x := inst.a)"]
        );
    }
}
