//! The SCL source the lifter produces: the interface and a body of
//! assignments, IF statements and loops. Expressions keep the tree the code
//! evaluated, operand order included: the compiler's operand order follows
//! from it, so the printer never reorders.

use crate::date_time::DateAndTime;
use crate::types::{Bits, Shift};
use sclbench_mc7::{Width, duration_units, format_date, format_tod};
use std::collections::BTreeSet;
use std::fmt::{self, Write};

/// A lifted FUNCTION or FUNCTION_BLOCK.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub name: String,
    pub head: Head,
    pub inputs: Vec<VarDecl>,
    pub outputs: Vec<VarDecl>,
    pub in_outs: Vec<VarDecl>,
    /// An FB's statics (`VAR`); empty for a function.
    pub statics: Vec<VarDecl>,
    pub temps: Vec<VarDecl>,
    /// The labels the body's GOTOs go to (`LABEL ... END_LABEL`).
    pub labels: Vec<String>,
    pub body: Vec<Stmt>,
    /// The compiler options the code shows; the source compiles with them.
    pub options: Options,
    /// The signs of `Scl_CreateDebugInfo` the lifter read beyond the
    /// checks' ([`crate::DebugSign::UnthreadedJumps`]).
    pub debug_signs: Vec<DebugSign>,
}

/// The options of `Scl_SetOKFlag` and `Scl_MonitorArrayLimits`: the code
/// shows them by the checks they add (`checks`), and one that adds none
/// leaves the code as it is without it. `Scl_CreateDebugInfo` shows by
/// the loads it keeps (`checks::debug_info`), `Scl_OptimizeObjectCode:='n'`
/// by its prologue (`checks::optimized`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    pub ok_flag: bool,
    pub array_limits: bool,
    pub debug_info: bool,
    pub unoptimized: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Head {
    /// The return type, `None` for VOID.
    Function {
        result: Option<String>,
    },
    FunctionBlock,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarDecl {
    pub name: String,
    pub ty: DeclType,
    /// A STRUCT's values are its members'.
    pub init: Option<Init>,
    /// The variable an AT view overlays.
    pub at: Option<String>,
    /// Said after the declaration (`// ...`): the explanation the name
    /// layer keeps with a name, one line. The lifter gives none.
    pub comment: Option<String>,
}

/// A declared type: a name (`INT`, `ARRAY[1..3] OF INT`, `FB1790`) or a
/// STRUCT spelled out, alone or as the element of an ARRAY.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclType {
    Named(String),
    Struct {
        /// `ARRAY[1..2] OF` before the STRUCT.
        array: Option<String>,
        members: Vec<VarDecl>,
    },
}

/// A declaration's initial value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Init {
    Value(Expr),
    /// An ARRAY's first elements as runs: `1, 3(0)`.
    Runs(Vec<Repeat>),
}

/// `count(value)`, or the value alone for a count of one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repeat {
    pub count: u16,
    pub value: Expr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    /// `target := value`; the target is a variable or an array element.
    Assign {
        target: Expr,
        value: Expr,
    },
    /// `IF cond THEN then ELSE otherwise END_IF`; `None` has no ELSE, an
    /// empty list is `ELSE ;`, which the compiler keeps as a `JU` to the
    /// next instruction.
    If {
        cond: Expr,
        then: Vec<Stmt>,
        otherwise: Option<Vec<Stmt>>,
        /// As an ELSE's only statement it is an ELSIF: the compiler threads
        /// the jumps that end an ELSIF chain past the enclosing IF's `JU`
        /// and stops a nested IF's at it (lift76h FB 2767, lift79 FB 2790,
        /// FC 2791, lift80h FC 2800).
        chained: bool,
    },
    /// `WHILE cond DO body END_WHILE`; `WHILE TRUE` has `Expr::Bool(true)`.
    While {
        cond: Expr,
        body: Vec<Stmt>,
    },
    /// `REPEAT body UNTIL until END_REPEAT`.
    Repeat {
        body: Vec<Stmt>,
        until: Expr,
    },
    /// `FOR counter := start TO end BY step DO body END_FOR`; a step of 1
    /// is not written.
    For {
        counter: String,
        start: Expr,
        end: Expr,
        step: Expr,
        body: Vec<Stmt>,
    },
    /// `CASE selector OF labels: body ... ELSE otherwise END_CASE`; no
    /// ELSE is `None`.
    Case {
        selector: Expr,
        arms: Vec<Arm>,
        otherwise: Option<Vec<Stmt>>,
    },
    /// A call of a function without a result: `FC2(a := x, b := y);`.
    Call(Invoke),
    Exit,
    Continue,
    Return,
    /// `GOTO label;` to a label of the source, only where no statement
    /// template explains the jump (oracle lift394 FB9880, lift398 FB9921).
    Goto(String),
    /// `label:` before the statements of the block it names, written only
    /// for a label some GOTO goes to.
    Label(String),
}

/// A call of FC `block` with every formal assigned, in the callee's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invoke {
    pub block: String,
    /// The conversion SCL compiles to this FC, written in its place with
    /// the one actual: `S5TIME_TO_TIME(s5)` calls FC 33 (mega upload FB92).
    pub conversion: Option<&'static str>,
    pub args: Vec<Arg>,
}

/// `formal := actual`; for an output or in/out the actual is a variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arg {
    pub formal: String,
    pub actual: Expr,
    pub flow: Flow,
}

/// What a call does with an actual, by its formal's section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    /// An input (or a block passed by number): the call reads it.
    In,
    /// An output: the call writes it.
    Out,
    /// An in/out: the call reads it and writes it back.
    InOut,
}

impl Arg {
    /// The callee writes the actual: an output or in/out.
    pub fn writes(&self) -> bool {
        matches!(self.flow, Flow::Out | Flow::InOut)
    }
}

impl Invoke {
    /// Whether the call writes variable `name` through an argument.
    pub(crate) fn writes(&self, name: &str) -> bool {
        self.args
            .iter()
            .any(|arg| arg.writes() && arg.actual.is_var(name))
    }
}

/// The variables statements name, by the name before any member path:
/// `ov.value` names `ov`, `tab[i].v` names `tab` and `i`.
pub(crate) fn named_vars(stmts: &[Stmt], names: &mut BTreeSet<String>) {
    for stmt in stmts {
        match stmt {
            Stmt::Assign { target, value } => {
                target.named_vars(names);
                value.named_vars(names);
            }
            Stmt::If {
                cond,
                then,
                otherwise,
                ..
            } => {
                cond.named_vars(names);
                named_vars(then, names);
                named_vars(otherwise.as_deref().unwrap_or_default(), names);
            }
            Stmt::While { cond: expr, body } | Stmt::Repeat { body, until: expr } => {
                expr.named_vars(names);
                named_vars(body, names);
            }
            Stmt::For {
                counter,
                start,
                end,
                step,
                body,
            } => {
                names.insert(root(counter).to_owned());
                for expr in [start, end, step] {
                    expr.named_vars(names);
                }
                named_vars(body, names);
            }
            Stmt::Case {
                selector,
                arms,
                otherwise,
            } => {
                selector.named_vars(names);
                for arm in arms {
                    named_vars(&arm.body, names);
                }
                named_vars(otherwise.as_deref().unwrap_or_default(), names);
            }
            Stmt::Call(invoke) => invoke.named_vars(names),
            Stmt::Exit | Stmt::Continue | Stmt::Return | Stmt::Goto(_) | Stmt::Label(_) => {}
        }
    }
}

/// Whether the body ANDs, ORs, XORs, subtracts, divides, takes the MOD of or
/// compares a formal, a static or a TEMP with itself, which only
/// `Scl_CreateDebugInfo` computes
/// ([`crate::DebugSign::SelfOperation`]).
///
/// A comparison is never folded — `a = a` is TRUE and `a <> a` FALSE for a
/// REAL's NaN too, so the option's compiler keeps it while the other folds it
/// to the constant: `kb := kv <> kv` is `L #kv; PUSH; <>R` with the option and
/// `CLR` without it, `kb := kx <> kx` alike (oracle lift802 FB19061 against
/// FB19062, FB18951 against FB18952, FC19017 against FC19018, lift800
/// FC19051).
pub(crate) fn self_operation(block: &Block) -> bool {
    let formals = [
        &block.inputs,
        &block.outputs,
        &block.in_outs,
        &block.statics,
        &block.temps,
    ];
    let formal = |name: &str| {
        formals
            .iter()
            .flat_map(|decls| decls.iter())
            .any(|decl| decl.name == name)
    };
    let mut found = false;
    each_expr(&block.body, &mut |expr| {
        if let Expr::Binary {
            op:
                BinOp::And
                | BinOp::Or
                | BinOp::Xor
                | BinOp::Sub
                | BinOp::Div
                | BinOp::Mod
                | BinOp::Eq
                | BinOp::Ne,
            left,
            right,
        } = expr
            && left == right
            && let Expr::Var(name) = left.as_ref()
        {
            found |= formal(name);
        }
    });
    found
}

/// Whether the body adds 0 to a member of a STRUCT of its own, a TEMP's
/// or a static's, `rec.mdint + DINT#0` or `0 + rec.mint`, which only
/// `Scl_CreateDebugInfo` keeps, `L #rec.mdint; L L#0; +D`; a variable of
/// its own is folded either way, `L #txd` (oracle lift678 FC14700-FB14723;
/// the pairwise fuzzer, seed 81's FC20073) ([`crate::DebugSign::KeptIdentity`]).
/// A member of a multi-instance keeps its product and quotient by 1, `L
/// #inst.o; L 1; /I` for `inst.o / 1`, `L #inst.o` without the option,
/// optimized or not, assigned or an operand, where a static's folds either
/// way (oracle lift692 FB15198-FB15221; the pairwise fuzzer, seed 152's
/// FB20072), and its sum with 0 and difference with 0, `L 0; L #inst.o;
/// +I` for `0 + inst.o` (lift695 FB15415-FB15426; seed 205's FB20248).
pub(crate) fn member_identity(block: &Block, instance_member: impl Fn(&str) -> bool) -> bool {
    let structure = |name: &str| {
        name.split_once('.').is_some_and(|(owner, _)| {
            block
                .temps
                .iter()
                .chain(&block.statics)
                .any(|decl| decl.name == owner && matches!(decl.ty, DeclType::Struct { .. }))
        })
    };
    let member =
        |expr: &Expr| matches!(expr, Expr::Var(name) if structure(name) || instance_member(name));
    let mut found = false;
    each_expr(&block.body, &mut |expr| {
        if let Expr::Binary {
            op: BinOp::Add,
            left,
            right,
        } = expr
        {
            // REAL's 0.0 likewise, `L #rec.mreal; L 0.000000e+00; +R`
            // (oracle lift697 FC15485-FC15500; the pairwise fuzzer, seed
            // 216's FC20047).
            let zero = |expr: &Expr| matches!(expr, Expr::Int(0) | Expr::Real(0));
            found |= zero(left) && member(right) || zero(right) && member(left);
        }
        if let Expr::Binary {
            op: BinOp::Sub,
            left,
            right,
        } = expr
            && matches!(**right, Expr::Int(0))
            && matches!(left.as_ref(), Expr::Var(name) if instance_member(name))
        {
            found = true;
        }
        if let Expr::Binary {
            op: BinOp::Mul | BinOp::Div,
            left,
            right,
        } = expr
            && matches!(**right, Expr::Int(1))
            && matches!(left.as_ref(), Expr::Var(name) if instance_member(name))
        {
            found = true;
        }
    });
    found
}

/// Whether the body compares a bit with TRUE, which the lifter writes only
/// where `Scl_CreateDebugInfo` kept the comparison
/// ([`crate::DebugSign::ComparedTrue`]).
pub(crate) fn compared_true(block: &Block) -> bool {
    let mut found = false;
    each_expr(&block.body, &mut |expr| {
        found |= matches!(
            expr,
            Expr::Binary { op: BinOp::Eq, right, .. } if matches!(right.as_ref(), Expr::Bool(true))
        );
    });
    found
}

/// Calls `each` on every expression of the statements and on each of
/// its operands, outer ones first.
pub(crate) fn each_expr(stmts: &[Stmt], each: &mut impl FnMut(&Expr)) {
    for stmt in stmts {
        match stmt {
            Stmt::Assign { target, value } => {
                target.each(each);
                value.each(each);
            }
            Stmt::If {
                cond,
                then,
                otherwise,
                ..
            } => {
                cond.each(each);
                each_expr(then, each);
                each_expr(otherwise.as_deref().unwrap_or_default(), each);
            }
            Stmt::While { cond: expr, body } | Stmt::Repeat { body, until: expr } => {
                expr.each(each);
                each_expr(body, each);
            }
            Stmt::For {
                start,
                end,
                step,
                body,
                ..
            } => {
                for expr in [start, end, step] {
                    expr.each(each);
                }
                each_expr(body, each);
            }
            Stmt::Case {
                selector,
                arms,
                otherwise,
            } => {
                selector.each(each);
                for arm in arms {
                    each_expr(&arm.body, each);
                }
                each_expr(otherwise.as_deref().unwrap_or_default(), each);
            }
            Stmt::Call(invoke) => invoke.args.iter().for_each(|arg| arg.actual.each(each)),
            Stmt::Exit | Stmt::Continue | Stmt::Return | Stmt::Goto(_) | Stmt::Label(_) => {}
        }
    }
}

/// The variable a path names: the name before any member or index (`ov`
/// of `ov.value`, `tab` of `tab[i].v`). An address keeps its bit number
/// (`M2.0`, `I12.5`): no identifier starts with a digit, so a dot before
/// one is no member's, and the bit is part of what the address names.
pub(crate) fn root(path: &str) -> &str {
    let end = path.find(['.', '[']).unwrap_or(path.len());
    match path[end..].strip_prefix('.') {
        Some(bit) if bit.starts_with(|c: char| c.is_ascii_digit()) => {
            let digits = bit.find(|c: char| !c.is_ascii_digit()).unwrap_or(bit.len());
            &path[..end + 1 + digits]
        }
        _ => &path[..end],
    }
}

impl Invoke {
    fn named_vars(&self, names: &mut BTreeSet<String>) {
        for arg in &self.args {
            arg.actual.named_vars(names);
        }
    }
}

impl Expr {
    pub(crate) fn named_vars(&self, names: &mut BTreeSet<String>) {
        match self {
            Expr::Var(name) => {
                names.insert(root(name).to_owned());
            }
            Expr::Not(of) | Expr::Neg(of) | Expr::Param(_, of) => of.named_vars(names),
            Expr::Call { args, .. } => args.iter().for_each(|arg| arg.named_vars(names)),
            Expr::Binary { left, right, .. } => {
                left.named_vars(names);
                right.named_vars(names);
            }
            Expr::Shift { of, count, .. } => {
                of.named_vars(names);
                count.named_vars(names);
            }
            Expr::Invoke(invoke) => invoke.named_vars(names),
            Expr::Index { array, groups } => {
                names.insert(root(array).to_owned());
                for group in groups {
                    group
                        .subscripts
                        .iter()
                        .for_each(|sub| sub.named_vars(names));
                }
            }
            Expr::Through { db, subscripts, .. } => {
                db.named_vars(names);
                subscripts.iter().for_each(|sub| sub.named_vars(names));
            }
            Expr::Int(_)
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

    /// Calls `each` on the expression and on each of its operands, outer
    /// ones first.
    pub(crate) fn each(&self, each: &mut impl FnMut(&Expr)) {
        each(self);
        match self {
            Expr::Not(of) | Expr::Neg(of) | Expr::Param(_, of) => of.each(each),
            Expr::Call { args, .. } => args.iter().for_each(|arg| arg.each(each)),
            Expr::Binary { left, right, .. } => {
                left.each(each);
                right.each(each);
            }
            Expr::Shift { of, count, .. } => {
                of.each(each);
                count.each(each);
            }
            Expr::Invoke(invoke) => invoke.args.iter().for_each(|arg| arg.actual.each(each)),
            Expr::Index { groups, .. } => {
                for group in groups {
                    group.subscripts.iter().for_each(|sub| sub.each(each));
                }
            }
            Expr::Through { db, subscripts, .. } => {
                db.each(each);
                subscripts.iter().for_each(|sub| sub.each(each));
            }
            _ => {}
        }
    }

    /// Whether the expression is variable `name` itself.
    pub(crate) fn is_var(&self, name: &str) -> bool {
        matches!(self, Expr::Var(var) if var == name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arm {
    pub labels: Vec<Label>,
    pub body: Vec<Stmt>,
}

/// A CASE label: a value or a range `low..high`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Label {
    Value(i32),
    Range(i32, i32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Var(String),
    /// An INT or DINT literal.
    Int(i32),
    /// A REAL literal, IEEE single bits.
    Real(u32),
    /// A BYTE, WORD or DWORD literal: `B#16#A5`, `W#16#FF`, `DW#16#FFFF0000`.
    BitString {
        bits: Bits,
        value: u32,
    },
    /// A TIME literal in milliseconds: `T#1S500MS`, `-T#5S`.
    Time(i32),
    /// A TIME_OF_DAY literal in milliseconds since midnight.
    TimeOfDay(u32),
    /// A DATE literal in days since 1990-01-01.
    Date(u16),
    /// A CHAR literal: `'A'`.
    Char(u8),
    /// A STRING literal, its characters as bytes: `'abc'`, `''`.
    Text(Vec<u8>),
    /// A DATE_AND_TIME literal: `DT#2021-05-06-07:08:09`.
    DateAndTime(DateAndTime),
    Bool(bool),
    Not(Box<Expr>),
    /// Unary minus.
    Neg(Box<Expr>),
    /// A named parameter of a call, `MN := 0`: only an argument.
    Param(&'static str, Box<Expr>),
    /// A conversion function: `INT_TO_DINT(i)`, `ROUND(x)`.
    Call {
        name: &'static str,
        args: Vec<Expr>,
    },
    Binary {
        op: BinOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// `SHL(IN := w, N := 3)`: a shift or rotation of a bit string.
    Shift {
        shift: Shift,
        of: Box<Expr>,
        count: Box<Expr>,
    },
    /// The result of a function call.
    Invoke(Invoke),
    /// An array element, `a[i, 2]`, or a member of one, `s[i].v`,
    /// `tabs[k].arr[i]`.
    Index {
        array: String,
        groups: Vec<Subscripts>,
    },
    /// A bit, byte, word or double word of the DB a BLOCK_DB names:
    /// `dbp.DW[i]`, `WORD_TO_BLOCK_DB(w).DX[0, 1]`.
    Through {
        db: Box<Expr>,
        width: Width,
        subscripts: Vec<Expr>,
    },
}

/// One `[..]` of an element and the member path after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subscripts {
    pub subscripts: Vec<Expr>,
    pub member: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    /// `**`, REAL only (oracle lift146 FC 3585).
    Pow,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    Gt,
    Lt,
    Ge,
    Le,
    And,
    Xor,
    Or,
}

impl BinOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Pow => "**",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Mod => "MOD",
            BinOp::Eq => "=",
            BinOp::Ne => "<>",
            BinOp::Gt => ">",
            BinOp::Lt => "<",
            BinOp::Ge => ">=",
            BinOp::Le => "<=",
            BinOp::And => "AND",
            BinOp::Xor => "XOR",
            BinOp::Or => "OR",
        }
    }

    /// SCL binding strength (S7-SCL V5.3 manual, precedence table 11-2):
    /// exponentiation, multiplication, addition, ordering, equality, AND,
    /// XOR, OR.
    pub(crate) fn precedence(self) -> u8 {
        match self {
            BinOp::Pow => 8,
            BinOp::Mul | BinOp::Div | BinOp::Mod => 7,
            BinOp::Add | BinOp::Sub => 6,
            BinOp::Gt | BinOp::Lt | BinOp::Ge | BinOp::Le => 5,
            BinOp::Eq | BinOp::Ne => 4,
            BinOp::And => 3,
            BinOp::Xor => 2,
            BinOp::Or => 1,
        }
    }
}

/// A note on an expression of a body line: the tools that show lifted code
/// to a reader name the member an absolute DB access hits
/// (`DB15.DX[2, 0]` is `DB15.ready`). [`Block::noted`] writes the notes
/// of a line after it as a comment; the lifted source itself has none.
pub type Note<'n> = dyn Fn(&Expr) -> Option<String> + 'n;

impl fmt::Display for Block {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_block(f, self, None)
    }
}

impl Block {
    /// The source with each body line's notes after it, `  // a; b`: every
    /// expression of the line and each of its operands goes to `note`, a
    /// note given twice on a line is written once.
    pub fn noted(&self, note: &Note<'_>) -> String {
        struct Noted<'b, 'n>(&'b Block, &'b Note<'n>);
        impl fmt::Display for Noted<'_, '_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write_block(f, self.0, Some(self.1))
            }
        }
        Noted(self, note).to_string()
    }
}

type Notes<'a, 'n> = Option<&'a Note<'n>>;

/// `  // a; b` with the notes on `exprs` and their operands, empty when
/// there are none.
pub(crate) fn line_notes<'e>(note: &Note<'_>, exprs: impl IntoIterator<Item = &'e Expr>) -> String {
    let mut found: Vec<String> = Vec::new();
    for e in exprs {
        e.each(&mut |e| {
            if let Some(text) = note(e)
                && !found.contains(&text)
            {
                found.push(text);
            }
        });
    }
    match found.is_empty() {
        true => String::new(),
        false => format!("  // {}", found.join("; ")),
    }
}

/// Ends a body line holding `exprs`: their notes, then the newline.
fn end(f: &mut fmt::Formatter<'_>, notes: Notes<'_, '_>, exprs: &[&Expr]) -> fmt::Result {
    if let Some(note) = notes {
        f.write_str(&line_notes(note, exprs.iter().copied()))?;
    }
    writeln!(f)
}

fn write_block(f: &mut fmt::Formatter<'_>, block: &Block, notes: Notes<'_, '_>) -> fmt::Result {
    options(f, block.options)?;
    let closing = match &block.head {
        Head::Function { result } => {
            let result = result.as_deref().unwrap_or("VOID");
            writeln!(f, "FUNCTION {} : {result}", block.name)?;
            "END_FUNCTION"
        }
        Head::FunctionBlock => {
            writeln!(f, "FUNCTION_BLOCK {}", block.name)?;
            "END_FUNCTION_BLOCK"
        }
    };
    for (heading, decls) in [
        ("VAR_INPUT", &block.inputs),
        ("VAR_OUTPUT", &block.outputs),
        ("VAR_IN_OUT", &block.in_outs),
        ("VAR", &block.statics),
        ("VAR_TEMP", &block.temps),
    ] {
        section(f, heading, decls)?;
    }
    if !block.labels.is_empty() {
        writeln!(f, "LABEL")?;
        for label in &block.labels {
            writeln!(f, "  {label};")?;
        }
        writeln!(f, "END_LABEL")?;
    }
    writeln!(f, "BEGIN")?;
    // S7-SCL takes no FB code section without a statement: an empty one is
    // "Unknown statement" at its end, `;` compiles (oracle stubtest1); an
    // FC's empty one compiles (lift290 FC 4190)
    if block.body.is_empty() && block.head == Head::FunctionBlock {
        writeln!(f, "  ;")?;
    }
    statements(f, &block.body, 1, notes)?;
    writeln!(f, "{closing}")
}

/// The pragma of the options the code shows, none for code that shows
/// none.
fn options(f: &mut fmt::Formatter<'_>, options: Options) -> fmt::Result {
    if options == Options::default() {
        return Ok(());
    }
    let flag = |on: bool| if on { 'y' } else { 'n' };
    write!(f, "{{")?;
    if options.unoptimized {
        write!(f, "Scl_OptimizeObjectCode:='n'; ")?;
    }
    write!(
        f,
        "Scl_SetOKFlag:='{}'; Scl_MonitorArrayLimits:='{}'",
        flag(options.ok_flag),
        flag(options.array_limits)
    )?;
    if options.debug_info {
        write!(f, "; Scl_CreateDebugInfo:='y'")?;
    }
    writeln!(f, "}}")
}

fn section(f: &mut fmt::Formatter<'_>, heading: &str, decls: &[VarDecl]) -> fmt::Result {
    if decls.is_empty() {
        return Ok(());
    }
    writeln!(f, "{heading}")?;
    for decl in decls {
        declaration(f, decl, 1)?;
    }
    writeln!(f, "END_VAR")
}

/// `name : type [:= init];` at `depth`, a STRUCT's members one deeper.
fn declaration(f: &mut fmt::Formatter<'_>, decl: &VarDecl, depth: usize) -> fmt::Result {
    let indent = "  ".repeat(depth);
    write!(f, "{indent}{}", decl.name)?;
    if let Some(base) = &decl.at {
        write!(f, " AT {base}")?;
    }
    f.write_str(" : ")?;
    match &decl.ty {
        DeclType::Named(name) => write!(f, "{name}")?,
        DeclType::Struct { array, members } => {
            if let Some(array) = array {
                write!(f, "{array} OF ")?;
            }
            // a STRUCT's comment stands after its opening, as SCL sources
            // give it
            match decl.comment.as_ref() {
                Some(comment) => writeln!(f, "STRUCT // {comment}")?,
                None => writeln!(f, "STRUCT")?,
            }
            for member in members {
                declaration(f, member, depth + 1)?;
            }
            write!(f, "{indent}END_STRUCT")?;
        }
    }
    if let Some(init) = &decl.init {
        write!(f, " := {init}")?;
    }
    match (&decl.comment, &decl.ty) {
        (Some(comment), DeclType::Named(_)) => writeln!(f, "; // {comment}"),
        _ => writeln!(f, ";"),
    }
}

impl fmt::Display for Init {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Init::Value(value) => write!(f, "{value}"),
            Init::Runs(runs) => {
                for (index, run) in runs.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    match run.count {
                        1 => write!(f, "{}", run.value)?,
                        count => write!(f, "{count}({})", run.value)?,
                    }
                }
                Ok(())
            }
        }
    }
}

/// An empty list is the empty statement: SCL does not compile `IF a THEN
/// END_IF`, and `IF a THEN ; END_IF` keeps its `JCN` to the next
/// instruction (lift75 FC 2750, 2751).
fn block(
    f: &mut fmt::Formatter<'_>,
    stmts: &[Stmt],
    depth: usize,
    notes: Notes<'_, '_>,
) -> fmt::Result {
    if stmts.is_empty() {
        return writeln!(f, "{};", "  ".repeat(depth));
    }
    statements(f, stmts, depth, notes)
}

/// The statements one after the other. A label names a statement: one with
/// nothing after it labels an empty one, as the source writes it (`Fin: ;`,
/// megaupl2 FC208).
fn statements(
    f: &mut fmt::Formatter<'_>,
    stmts: &[Stmt],
    depth: usize,
    notes: Notes<'_, '_>,
) -> fmt::Result {
    stmts
        .iter()
        .try_for_each(|stmt| statement(f, stmt, depth, notes))?;
    match stmts.last() {
        Some(Stmt::Label(_)) => writeln!(f, "{};", "  ".repeat(depth)),
        _ => Ok(()),
    }
}

fn statement(
    f: &mut fmt::Formatter<'_>,
    stmt: &Stmt,
    depth: usize,
    notes: Notes<'_, '_>,
) -> fmt::Result {
    let indent = "  ".repeat(depth);
    match stmt {
        Stmt::Assign { target, value } => {
            write!(f, "{indent}{target} := {value};")?;
            end(f, notes, &[target, value])
        }
        Stmt::If {
            cond,
            then,
            otherwise,
            ..
        } => {
            write!(f, "{indent}IF {cond} THEN")?;
            end(f, notes, &[cond])?;
            block(f, then, depth + 1, notes)?;
            let mut otherwise = otherwise.as_deref();
            while let Some(
                [
                    Stmt::If {
                        cond,
                        then,
                        otherwise: next,
                        chained: true,
                    },
                ],
            ) = otherwise
            {
                write!(f, "{indent}ELSIF {cond} THEN")?;
                end(f, notes, &[cond])?;
                block(f, then, depth + 1, notes)?;
                otherwise = next.as_deref();
            }
            if let Some(otherwise) = otherwise {
                writeln!(f, "{indent}ELSE")?;
                block(f, otherwise, depth + 1, notes)?;
            }
            writeln!(f, "{indent}END_IF;")
        }
        Stmt::While { cond, body } => {
            write!(f, "{indent}WHILE {cond} DO")?;
            end(f, notes, &[cond])?;
            block(f, body, depth + 1, notes)?;
            writeln!(f, "{indent}END_WHILE;")
        }
        Stmt::Repeat { body, until } => {
            writeln!(f, "{indent}REPEAT")?;
            block(f, body, depth + 1, notes)?;
            write!(f, "{indent}UNTIL {until}")?;
            end(f, notes, &[until])?;
            writeln!(f, "{indent}END_REPEAT;")
        }
        Stmt::For {
            counter,
            start,
            end: last,
            step,
            body,
        } => {
            write!(f, "{indent}FOR {counter} := {start} TO {last}")?;
            if *step != Expr::Int(1) {
                write!(f, " BY {step}")?;
            }
            f.write_str(" DO")?;
            end(f, notes, &[start, last, step])?;
            block(f, body, depth + 1, notes)?;
            writeln!(f, "{indent}END_FOR;")
        }
        Stmt::Case {
            selector,
            arms,
            otherwise,
        } => {
            write!(f, "{indent}CASE {selector} OF")?;
            end(f, notes, &[selector])?;
            for arm in arms {
                case_arm(f, arm, depth + 1, notes)?;
            }
            if let Some(otherwise) = otherwise {
                writeln!(f, "{indent}ELSE")?;
                block(f, otherwise, depth + 1, notes)?;
            }
            writeln!(f, "{indent}END_CASE;")
        }
        Stmt::Call(invoke) => {
            write!(f, "{indent}{invoke};")?;
            let actuals: Vec<&Expr> = invoke.args.iter().map(|arg| &arg.actual).collect();
            end(f, notes, &actuals)
        }
        Stmt::Exit => writeln!(f, "{indent}EXIT;"),
        Stmt::Continue => writeln!(f, "{indent}CONTINUE;"),
        Stmt::Return => writeln!(f, "{indent}RETURN;"),
        Stmt::Goto(label) => writeln!(f, "{indent}GOTO {label};"),
        Stmt::Label(label) => writeln!(f, "{indent}{label}:"),
    }
}

/// `1, 3..5: x := 1;` on one line when the body is one simple statement,
/// otherwise the body on the lines below.
fn case_arm(
    f: &mut fmt::Formatter<'_>,
    arm: &Arm,
    depth: usize,
    notes: Notes<'_, '_>,
) -> fmt::Result {
    let indent = "  ".repeat(depth);
    let labels = labels(&arm.labels);
    match arm.body.as_slice() {
        [] => writeln!(f, "{indent}{labels}: ;"),
        [
            stmt @ (Stmt::Assign { .. }
            | Stmt::Call(_)
            | Stmt::Exit
            | Stmt::Continue
            | Stmt::Return
            | Stmt::Goto(_)),
        ] => {
            write!(f, "{indent}{labels}: ")?;
            statement(f, stmt, 0, notes)
        }
        body => {
            writeln!(f, "{indent}{labels}:")?;
            block(f, body, depth + 1, notes)
        }
    }
}

/// A CASE arm's labels as the source writes them: `1, 3..5`.
pub(crate) fn labels(labels: &[Label]) -> String {
    labels
        .iter()
        .map(|label| match label {
            Label::Value(value) => value.to_string(),
            Label::Range(low, high) => format!("{low}..{high}"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Expr::Var(name) => f.write_str(name),
            Expr::Int(value) => write!(f, "{value}"),
            Expr::Real(bits) => f.write_str(&real(*bits)),
            Expr::BitString { bits, value } => {
                let prefix = match bits {
                    Bits::Byte => "B",
                    Bits::Word => "W",
                    Bits::DWord => "DW",
                };
                write!(f, "{prefix}#16#{value:X}")
            }
            Expr::Neg(inner) => {
                f.write_char('-')?;
                operand(f, inner, u8::MAX, true)
            }
            Expr::Param(name, value) => write!(f, "{name} := {value}"),
            Expr::Shift { shift, of, count } => {
                write!(f, "{}(IN := {of}, N := {count})", shift.function())
            }
            Expr::Call { name, args } => {
                write!(f, "{name}(")?;
                for (index, arg) in args.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{arg}")?;
                }
                f.write_char(')')
            }
            Expr::Bool(value) => f.write_str(if *value { "TRUE" } else { "FALSE" }),
            // SCL takes no sign inside a TIME literal, `T#-5S` does not
            // compile; `-T#5S` is the constant `T#-5S` (oracle lift84 FC
            // 2850, lift83 FC 2832).
            Expr::Time(millis) => {
                let sign = if *millis < 0 { "-" } else { "" };
                write!(f, "{sign}T#{}", duration_units(millis.unsigned_abs()))
            }
            Expr::TimeOfDay(millis) => f.write_str(&format_tod(*millis)),
            Expr::Date(days) => f.write_str(&format_date(*days)),
            Expr::DateAndTime(value) => write!(f, "{value}"),
            Expr::Char(byte) => quoted(f, &[*byte]),
            Expr::Text(bytes) => quoted(f, bytes),
            Expr::Not(inner) => {
                f.write_str("NOT ")?;
                operand(f, inner, u8::MAX, false)
            }
            Expr::Binary { op, left, right } => {
                operand(f, left, op.precedence(), false)?;
                write!(f, " {} ", op.symbol())?;
                operand(f, right, op.precedence(), true)
            }
            Expr::Invoke(invoke) => write!(f, "{invoke}"),
            Expr::Index { array, groups } => {
                f.write_str(array)?;
                for group in groups {
                    f.write_str("[")?;
                    for (index, subscript) in group.subscripts.iter().enumerate() {
                        if index > 0 {
                            f.write_str(", ")?;
                        }
                        write!(f, "{subscript}")?;
                    }
                    write!(f, "]{}", group.member)?;
                }
                Ok(())
            }
            Expr::Through {
                db,
                width,
                subscripts,
            } => {
                let unit = match width {
                    Width::Bit => "DX",
                    Width::Byte => "DB",
                    Width::Word => "DW",
                    Width::Dword => "DD",
                };
                write!(f, "{db}.{unit}[")?;
                for (index, subscript) in subscripts.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{subscript}")?;
                }
                f.write_str("]")
            }
        }
    }
}

impl fmt::Display for Invoke {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let (Some(name), [arg]) = (self.conversion, self.args.as_slice()) {
            return write!(f, "{name}({})", arg.actual);
        }
        write!(f, "{}(", self.block)?;
        for (index, arg) in self.args.iter().enumerate() {
            if index > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{} := {}", arg.formal, arg.actual)?;
        }
        f.write_char(')')
    }
}

/// An operand of a binary operation of strength `outer`; on the right a
/// negative literal is parenthesised too (`a - (-5)`). A word's AND or OR
/// with itself keeps its parentheses: without them the compiler folds it to
/// the word, in an FB with `Scl_CreateDebugInfo` it computes `(w AND w)`,
/// `L #w; PUSH; AW` (oracle lift551 FB13207, lift508 FB11827); an FC
/// computes it either way, `L #w; L #w; AW` (FC13200, FC13201).
fn operand(f: &mut fmt::Formatter<'_>, expr: &Expr, outer: u8, right: bool) -> fmt::Result {
    let parenthesised = if outer == BinOp::Pow.precedence() {
        power_operand(expr)
    } else {
        match expr {
            Expr::Binary {
                op,
                left,
                right: other,
            } if matches!(op, BinOp::And | BinOp::Or) && left == other => true,
            Expr::Binary { op, .. } => {
                op.precedence() < outer || (right && op.precedence() == outer)
            }
            Expr::Int(value) => right && *value < 0,
            Expr::Time(millis) => right && *millis < 0,
            Expr::Real(bits) => right && f32::from_bits(*bits).is_sign_negative(),
            _ => false,
        }
    };
    if parenthesised {
        f.write_char('(')?;
        write!(f, "{expr}")?;
        f.write_char(')')
    } else {
        write!(f, "{expr}")
    }
}

/// The shortest text that reads back as the same single: `2.5`, `3.0`,
/// `1.0e-7`. SCL wants a digit after the point before an exponent.
fn real(bits: u32) -> String {
    let text = format!("{:?}", f32::from_bits(bits));
    match text.split_once('e') {
        Some((mantissa, exponent)) if !mantissa.contains('.') => {
            format!("{mantissa}.0e{exponent}")
        }
        _ => text,
    }
}

/// A CHAR or STRING between quotes, `$` before a quote or a dollar sign
/// and `$hh` for a byte that is not printable (S7-SCL V5.3 manual,
/// character literals; `'x$'y'` is lift193 FB 3762's `x'y`).
fn quoted(f: &mut fmt::Formatter<'_>, bytes: &[u8]) -> fmt::Result {
    f.write_char('\'')?;
    for &byte in bytes {
        match byte {
            b'\'' | b'$' => write!(f, "${}", char::from(byte))?,
            0x20..=0x7e => f.write_char(char::from(byte))?,
            _ => write!(f, "${byte:02X}")?,
        }
    }
    f.write_char('\'')
}

/// An operand of `**` other than a variable, a call or a literal without
/// a sign goes in parentheses: the binding of `**` against a sign or
/// another `**` is not probed.
fn power_operand(expr: &Expr) -> bool {
    match expr {
        Expr::Var(_)
        | Expr::Param(..)
        | Expr::Call { .. }
        | Expr::Invoke(_)
        | Expr::Index { .. } => false,
        Expr::Int(value) => *value < 0,
        Expr::Real(bits) => f32::from_bits(*bits).is_sign_negative(),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// STRING literals: a quote and a dollar sign after `$`, a byte that
    /// is not printable as `$hh` (lift192 FB 3760 `'$'2105048'`, lift193
    /// FB 3762 `'x$'y'`, `''`).
    #[test]
    fn text_literals() {
        let cases: &[(&[u8], &str)] = &[
            (b"abc", "'abc'"),
            (b"", "''"),
            (b"x'y", "'x$'y'"),
            (b"a$b", "'a$$b'"),
            (b"\n", "'$0A'"),
        ];
        for &(bytes, text) in cases {
            assert_eq!(Expr::Text(bytes.to_vec()).to_string(), text);
        }
    }

    /// A word's AND or OR with itself keeps its parentheses as an operand
    /// (oracle lift551 FB13207); one of two different words does not.
    #[test]
    fn self_logic_operands() {
        let var = |name: &str| Expr::Var(name.into());
        let binary = |op, left, right| Expr::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        };
        let cases = [
            (BinOp::And, "w", "(w AND w) AND (t XOR w)"),
            (BinOp::Or, "w", "(w OR w) AND (t XOR w)"),
            (BinOp::And, "t", "w AND t AND (t XOR w)"),
        ];
        for (op, other, text) in cases {
            let left = binary(op, var("w"), var(other));
            let right = binary(BinOp::Xor, var("t"), var("w"));
            assert_eq!(binary(BinOp::And, left, right).to_string(), text);
        }
    }

    fn through(db: &str, byte: i32, bit: i32) -> Expr {
        Expr::Through {
            db: Box::new(Expr::Var(db.into())),
            width: Width::Bit,
            subscripts: vec![Expr::Int(byte), Expr::Int(bit)],
        }
    }

    /// The note of a DX access: its address, as a tool would name the member.
    fn note(e: &Expr) -> Option<String> {
        match e {
            Expr::Through { db, subscripts, .. } => Some(format!("{db}.{}", subscripts[0])),
            _ => None,
        }
    }

    /// A body line ends with the notes of its expressions, each once and in
    /// the order the line has them; a line without one, a declaration and
    /// the plain text stay as they are.
    #[test]
    fn notes_end_the_lines_of_the_body() {
        let var = |name: &str| Expr::Var(name.into());
        let either = Expr::Binary {
            op: BinOp::Or,
            left: Box::new(through("DB15", 4, 1)),
            right: Box::new(Expr::Not(Box::new(through("DB15", 2, 0)))),
        };
        let body = vec![
            Stmt::If {
                cond: through("DB15", 2, 0),
                then: vec![Stmt::Assign {
                    target: var("M12.0"),
                    value: either,
                }],
                otherwise: Some(vec![Stmt::Assign {
                    target: var("M12.1"),
                    value: Expr::Bool(true),
                }]),
                chained: false,
            },
            Stmt::Case {
                selector: var("mode"),
                arms: vec![Arm {
                    labels: vec![Label::Value(1)],
                    body: vec![Stmt::Assign {
                        target: through("DB16", 0, 3),
                        value: Expr::Bool(false),
                    }],
                }],
                otherwise: None,
            },
        ];
        let block = Block {
            name: "FC7".into(),
            head: Head::Function { result: None },
            inputs: Vec::new(),
            outputs: Vec::new(),
            in_outs: Vec::new(),
            statics: Vec::new(),
            temps: Vec::new(),
            labels: Vec::new(),
            body,
            options: Options::default(),
            debug_signs: Vec::new(),
        };
        let plain = "FUNCTION FC7 : VOID\nBEGIN\n  IF DB15.DX[2, 0] THEN\n    \
            M12.0 := DB15.DX[4, 1] OR NOT DB15.DX[2, 0];\n  ELSE\n    M12.1 := TRUE;\n  \
            END_IF;\n  CASE mode OF\n    1: DB16.DX[0, 3] := FALSE;\n  END_CASE;\nEND_FUNCTION\n";
        assert_eq!(block.to_string(), plain);
        let noted = "FUNCTION FC7 : VOID\nBEGIN\n  IF DB15.DX[2, 0] THEN  // DB15.2\n    \
            M12.0 := DB15.DX[4, 1] OR NOT DB15.DX[2, 0];  // DB15.4; DB15.2\n  ELSE\n    \
            M12.1 := TRUE;\n  END_IF;\n  CASE mode OF\n    1: DB16.DX[0, 3] := FALSE;  \
            // DB16.0\n  END_CASE;\nEND_FUNCTION\n";
        assert_eq!(block.noted(&note), noted);
    }

    /// A lifted REAL constant is the shortest text that reads back as the
    /// same bits (`2.5`, `1.0e-7`), including the special singles.
    #[test]
    fn real_literals_round_back_to_the_same_bits() {
        for (bits, text) in [
            (0x4013_5d8e_u32, "2.3025851"),
            (0x8000_0000, "-0.0"),
            (0x0000_0001, "1.0e-45"),
            (0x0080_0000, "1.1754944e-38"),
            (0x7f7f_ffff, "3.4028235e38"),
            (0x3f80_0000, "1.0"),
        ] {
            assert_eq!(real(bits), text, "{bits:08x}");
            assert_eq!(
                real(bits).parse::<f32>().expect("parses").to_bits(),
                bits,
                "{bits:08x}"
            );
        }
        let mut state = 0x1234_5678_9abc_def0_u64;
        let mut checked = 0usize;
        for _ in 0..300_000 {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let bits = (state >> 32) as u32;
            if !f32::from_bits(bits).is_finite() {
                continue;
            }
            let text = real(bits);
            if let Some((mantissa, _)) = text.split_once('e') {
                assert!(mantissa.contains('.'), "{bits:08x} {text}");
            }
            assert_eq!(
                text.parse::<f32>().expect("parses").to_bits(),
                bits,
                "{bits:08x} {text}"
            );
            checked += 1;
        }
        assert!(checked > 290_000, "checked {checked}");
    }
}

/// A shape of the code that tells `Scl_CreateDebugInfo`: each shows the
/// option on but [`DebugSign::SubtractedBound`], which shows it off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DebugSign {
    /// A load right before a call, `L #c; UC FC 3884` for `cnt := c`
    /// (oracle lift223 FC 3886): of the 1670 blocks the oracle compiled, 8
    /// with the option have it and none without, which pass every value
    /// through the parameter list. A BOOL actual is read with `A` as a
    /// word's with `L`, `A #actual; UC FC 9101` (lift376 FC9100), and an FB
    /// saves AR2 between the load and the call, `L #t; TAR2 LD 18; UC FC
    /// 11460` for a TEMP actual the call is passed a pointer to (lift495
    /// FB11463, FB11464 without the option).
    LoadBeforeCall,
    /// The load of an ANY's actual right before its header, `L DB3883.DBW
    /// 14; L DW#16#10040001; T LD 18` (oracle lift226 FC 3898): the next
    /// load pushes it out of ACCU2 unused. Of 1857 oracle blocks, 17 of the
    /// 25 with the option have it and none of the 1832 without; a BOOL's
    /// is an `A`, `A #items[2]; L DW#16#10010001` (lift379 FC9400; of 2657
    /// blocks, 5 of the 173 with the option, none of the 2484 without).
    LoadBeforeAnyHeader,
    /// A load twice in a row before a store or another load, the dead
    /// reload of a call's result before the next statement loads it, `L
    /// #res; L #res; T #RET_VAL` (oracle lift230h FC 3914), `UC "LEN"; L
    /// #len1; L #len1; L #num; >I` (lift240h FB 3956): followed by a load,
    /// 3 of 40 oracle blocks with the option, none of the 1865 without. A
    /// reload of what a statement stored, `T #x; L #x` (lift222 FC 3879),
    /// does not tell: the code of `Scl_OptimizeObjectCode:='n'` reloads
    /// too (lift219 FC 3862).
    DoubleLoad,
    /// A reload of a variable the compiler holds in ACCU1 after its store
    /// (`Frame::held_after_store`), with nothing or only bit logic between:
    /// `T #sx; A #bb; A #bc; X #ba; = #bo; L #sx` for `sx := sx + 2; bo :=
    /// ba XOR (bb AND bc); oi := sx` (oracle lift577 FB13385-FB13388, a
    /// static; lift578 FC13393 and FC13397, a TEMP, the second with a BOOL
    /// TEMP written between); the optimized code without the option uses
    /// ACCU1 (FB13389-FB13392, FC13394, FC13398, FB13400). A STRUCT
    /// member is loaded again either way (lift578 FB13395, FB13396), and
    /// the unoptimized code reloads every variable. A comparison's second
    /// operand stays in ACCU1 too, past the comparison and a conditional
    /// jump: `L #sa; L #sb; <>I; JCN A7d0; L #sb; T #sa` for `IF sa <> sb
    /// THEN sa := sb` in an FB with the option, `JCN A7d0; T #sa` without,
    /// so with DINTs, REALs, `<`, another target and the result stored
    /// first, `bo := sa <> sb; sc := sb` (oracle lift591 FB13570-FB13591);
    /// an FC's in/out is loaded again either way (FC13568-FC13589). So
    /// is a load stored into another variable, `L #sa; T #sb; L #sa` for
    /// `sb := sa; r := sa MOD 7` with the option, `T #sb; L 7` without
    /// (oracle lift624b FC1161-FB1164). The
    /// lifter reads it, which knows the variables ([`kept_reload`]).
    KeptReload,
    /// The read of a call's output right after it ([`dead_reads`], oracle
    /// lift235h FB 3941).
    OutputRead,
    /// The accumulators swapped back and forth before a DINT division of a
    /// widened INT, `TRUNC; L #i; ITD; TAK; TAK; /D` (oracle lift480
    /// FB11165): of the 3451 optimized oracle blocks, 6 of the 198 with the
    /// option and none of the 3253 without.
    SwappedBack,
    /// A word logic's left operand taken back from ACCU2 for the next word
    /// logic, `L #x; L DW#16#FFFF; AD; TAK; OD` for `x OR (x AND
    /// 16#FFFF)` or `(x AND 16#FFFF) OR x`, which the code without the
    /// option has as `AD; OD` (oracle lift682 FC14930-FC14932 against
    /// FC14937-FC14939; the pairwise fuzzer, seed 89's FB20202): in the
    /// oracle runs only with the option.
    SharedSwap,
    /// A swap before a sum or a product of the value a store left in
    /// ACCU1 and a conversion's argument, `T #tm; L #dv; TAK; *I` for
    /// `tm * DINT_TO_INT(dv)` and `DINT_TO_INT(dv) * tm` alike: without the
    /// option both are `T #tm; L #dv; *I` (oracle lift724b FC16199-FC16201
    /// against FC16203-FC16205; the pairwise fuzzer, seed 748's FC20206,
    /// with bit logic between the store and the load).
    HeldSwap,
    /// The actuals of a call's outputs reloaded right after it, which the
    /// load of an output's staged cell pushes out of the accumulators
    /// unused: `UC FC 11321 {..P#L 50.0..}; LAR2 LD 46; L #tmpdi9; L LW 50;
    /// T #statin14` (oracle lift489 FB11323), and the function value's with
    /// an output's, `UC FC 11471 {..}; L #tmpin13; L #tmpdi11; L LW 26; T
    /// #outin5` (lift496 FC11476, lift498 FC11521). Of the 3505 optimized
    /// oracle blocks, 8 of the 210 with the option have it and none of the
    /// 3295 without, nor any of the 26 unoptimized ones.
    ReloadedActual,
    /// The reloaded actual stored in a cell nothing reads, `UC FC 1600
    /// {.., P#L 4.0, ..}; LAR2 LD 30; L #td; T LD 36; L LW 34; T #iy` for
    /// `iy := FC1600(.., o := td, ..)`, where the code without the option
    /// goes on with `L LW 34` (oracle lift653 FB1642, FC1644 against
    /// FB1647, FC1649; the pairwise fuzzer, seed 38's FB20003), also
    /// optimized for a STRUCT member's, `L #rec.mdint; T LD 16` (lift677
    /// FC14653, FB14661 against FC14654, FB14662; seed 82's FB20121).
    RestagedActual,
    /// An actual staged in the cell an FB then saves AR2 over before the
    /// call, `L #arrv[4]; T LW 38; TAR2 LD 38` (oracle lift492 FB11420,
    /// lift495 FB11461 for a TEMP actual the call is passed a pointer to):
    /// the store is dead. Of the 3521 optimized oracle blocks, 3 of the 221
    /// with the option have it and none of the 3300 without.
    ClobberedStage,
    /// A variable loaded and stored in a staging cell — one past the
    /// block's declared TEMPs — that the call right after it is not
    /// passed, in the code compiled without optimisation: `L #tv; T LW
    /// 16; UC FC 13100 {P#L 10.0, P#L 12.0, P#L 6.0, P#L 0.0, P#L 4.0}`
    /// for `io := tv`, where the code without the option calls at once
    /// (oracle lift536 FC13101-FC13104, recompiled as liftgate5280). Of
    /// the 4127 unoptimized oracle blocks, 149 of the 1434 with the option
    /// have it and none of the 2693 without (`tools/debug_signs.py`);
    /// optimized code stages such cells without the option too (28
    /// blocks), so it is not read there.
    /// A store into a declared TEMP is a statement's own assignment, not
    /// a stage of the call's actual, `L #inti4; T #tmpti17; UC FC 20001
    /// {P#L 20.0, P#L 4.0, ..}` for `tmpti17 := inti4; tmpinres :=
    /// FC20001(..)`; the store names the TEMP, so the sign reads the
    /// block's TEMP layout (`Temps` below; the pairwise fuzzer, seed
    /// 1191's FC20545).
    UnpassedStage,
    /// A local passed to a call by its own address and also copied into
    /// another cell the call is passed, which the call writes: `L #tmpin8;
    /// T LW 16; UC FC 11591 {P#L 10.0, P#L 12.0, P#L 16.0, P#L 18.0, P#L
    /// 4.0}` for `rec.mint := FC11591(.., io := tmpin8)`, where LW 16 is
    /// the RET_VAL and L 4.0 is `tmpin8` (oracle lift501 FC11622); the code
    /// without the option has no such copy (recompiled as liftgate5341).
    DeadCopyIn,
    /// An IF's JCN skips a `JU` to a `CLR` that only it reaches and that
    /// falls into the `JU`'s target, `JCN A7d4; JU A7d5; A7d4: CLR; A7d5: L
    /// #kidx` for `IF a XOR b THEN CONTINUE; END_IF` at the end of a FOR's
    /// body (oracle lift511 FB11963), where the code without the option
    /// jumps there directly. Of the 4623 oracle blocks, 15 of the 332 with
    /// the option and none of the 4291 without.
    ClearedSkip,
    /// A `CLR` after a `BEU` or a forward `JU`, which only one jump reaches
    /// and which falls into the target of another, `JCN A7d5; A L
    /// 4.1; SAVE; BEU; A7d5: CLR; A7d0: L 1` for `5: IF NOT ib THEN
    /// RETURN; END_IF;` as a CASE's last arm (oracle lift556 FC13248,
    /// FC13250; lift502 FC11661): the code without the option jumps to
    /// `A7d0` (FC13247, FC13249).
    ClearedLanding,
    /// A `CLR` where an IF ends, falling into the head of a WHILE or a
    /// REPEAT after it: `JCN A7d0; A #bb; = #bo; A7d0: CLR; A7d1: L #im`
    /// for `IF ba THEN bo := bb; END_IF; WHILE im < 10 DO ..`, also after
    /// ELSIF (oracle lift587 FC13478-FB13493, lift586 FB13473, FB13475):
    /// the code without the option jumps to the loop's head. A CASE's end
    /// there has the `CLR` either way (FC13498-FB13501), and so has a
    /// FOR's exit, after the FOR's `JU` back (lift140 FC3525). Likewise
    /// into a CASE's end without a `CLR` of its own, `A7d4: CLR; A7d0: L
    /// 4` for an IF with ELSIF as a CASE's only branch, and where a WHILE
    /// in the ELSIF ends the IF, after its `JU` back (lift677 FC14683,
    /// FC14677 against FC14684, FC14678; the pairwise fuzzer, seeds 79
    /// and 81: FC20042, FC20106).
    ClearedHead,
    /// A `CLR` where an IF in a CASE's last branch ends, right before the
    /// `CLR` of the CASE's end: `JCN A7d5; L 1; T #oi; A7d5: CLR; A7d0:
    /// CLR` for `2: IF bb THEN oi := 1; END_IF;` before `END_CASE`, also
    /// after ELSIF, in the ELSE and for an IF in an IF there (oracle
    /// lift592 FC13593, FB13595, FC13597, FB13599, FC13601, FB13603,
    /// FC13609, FB13611): the code without the option jumps to the CASE's
    /// end. An IF in another branch jumps there either way
    /// (FC13604-FB13607), so does a plain IF at the block's end
    /// (FC13612-FB13615), and a CASE's end before an IF's lands one `CLR`
    /// each either way (lift583 FC13426).
    StackedClear,
    /// A product with a constant 0 or a remainder by a constant 1, whose
    /// value is the constant 0: the optimized code folds them unless the
    /// option is on, `b + a * 0` is `L #a; L 0; *I; L #b; +I` with it and
    /// `L #b` without (oracle lift487 FC11290, FC11299; also `0 * a`, `a
    /// MOD 1` and their DINT forms; `a * 1`, `a + 0`, `a - 0` and `a / 1`
    /// fold either way). The code compiled without optimisation folds them
    /// as well, `rv := 0 * dv` is `L L#0; L #dv; *D; T #rv` with the option
    /// and `L L#0; T #rv` without (oracle lift536 FC13090, recompiled as
    /// liftgate5280): of the 121 unoptimized oracle blocks, 6 of the 33
    /// with the option have it and none of the 88 without. A REAL product
    /// with 0.0 is kept the same way (lift564, lift565; lift502 FB11667),
    /// also with its zero left in ACCU2 while the other operand is spilled
    /// (lift648 FC1481-FC1488).
    KeptZero,
    /// An identity kept after a computed operand, `+I; L 0; +I`, `L 0; -D`,
    /// `L 1.000000e+00; *R`, `L 1; /I` for `0 + (a + b)`, `(a + b) - 0`,
    /// `1.0 * (a + b)`, `(a + b) / 1`, either side: with the option all of
    /// INT, DINT and REAL in an FC and an FB, the OK flag set or not (oracle
    /// lift621 FC1121-FB1132), folded without it, optimized or not (lift620
    /// FC1101-FC1112). An identity on a block's own variable alone is
    /// folded either way, `0 + xa` is `L #xa`, a TEMP and an input alike;
    /// on a global DB member it is kept with the option, `L DB1170.DBD 4;
    /// L L#0; +D` for `DB1170.gdint + DINT#0`, `+I`, `+R` and `*D` too, in
    /// an FC and an FB (oracle lift625b FC1173, FB1174; folded in FC1171,
    /// FB1172). The fuzzer found both: a block with the option and only
    /// `0.0 + (e)` or `DINT_TO_INT(DB.gdint + DINT#0)` to show it
    /// recompiled without them. A word logic identity alike, `(wa AND wb)
    /// OR W#16#0`, `XOR` and `AND W#16#FFFF`, DWORD too; unoptimized code
    /// keeps them all with the option and stages the computed operand
    /// first, `AW; T LW 2; L LW 2; L W#16#0; OW` (oracle lift655
    /// FC14015-FC14024, FC14043-FC14052; folded without it, FC14001-FC14010,
    /// FC14029-FC14038; `wa OR W#16#0` either way, FC14027; the pairwise
    /// fuzzer found it, seed 45's FB20011).
    KeptIdentity,
    /// A bit an optimized FB assigned read again for the next statement,
    /// its source or its target, `A #xa; = #xq; L #wa; T #wt; A #xa` for
    /// `xq := xa; wt := wa; xq := xa AND xb`: without the option the
    /// RLO is spilled and reused, `= #xq; L #wa; T #wt; = L 2.2; A L 2.2;
    /// A #xb` (oracle lift658 FB14111-FB14120; lift657 FB14098, FB14102).
    /// An FC reads its formal again either way (lift657 FC14081-FC14096),
    /// and so does an FB a combination, `A #xa; A #xb; = #xq; ..; A #xa;
    /// A #xb` (lift658 FB14121, FB14122). The lifter reads it, which knows
    /// the instance's bits ([`reloaded_bit`]).
    ReloadedBit,
    /// A subscript's lower bound of zero added before the element's step,
    /// `ITD; L L#0; +D; L L#16; *D` (oracle lift221 FC 3875, FB 3877): the
    /// optimized code leaves a zero bound out (FC 3874, FB 3876).
    ZeroBound,
    /// A BOOL's step of 1 multiplied, `L L#1; *D` (oracle lift221 FC 3875):
    /// the optimized code leaves it out. It follows the bound, `ITD; L
    /// L#-5; +D; L L#1; *D` for `z[i]` of `ARRAY[5..20] OF BOOL`, which may
    /// also be subtracted, `ITD; L L#1; -D; L L#1; *D; L L#0; +D` of
    /// `ARRAY[1..20] OF BOOL` (oracle lift614 FB967, FB968, FC971; lift613
    /// FB953), or a multi-dimensional array's constant bit, `L L#16; *D; L
    /// L#7; +D; L L#1; *D` for `v[i, 7]` of `ARRAY[1..6, 0..15] OF BOOL`
    /// (lift613 FB951): without the option none of them has it (lift614
    /// FB976-FB980, lift613 FB955).
    StepOne,
    /// A lower bound below zero added before a step, `ITD; L L#-1; +D; L
    /// L#16; *D`: the option adds a bound as its negation, the optimized
    /// code subtracts it. Of a multi-dimensional array it may also be
    /// constant subscripts folded with the bound, scaled by the
    /// dimension's bits, `a[idx, 1]` of `ARRAY[1..3, 1..1] OF INT`, where
    /// the option scales by the elements of the inner dimensions and then
    /// by the element, `.. L L#1; *D; L L#0; +D; L L#16; *D` (oracle
    /// lift386 FC9804; lift376 FC9106, `items[idx, 2]`, `ITD; L L#-1; +D; L
    /// L#2; *D`): the lifter confirms it by the arrays it indexes.
    /// Unoptimized code stages the widened subscript and loads it back
    /// after the bound, `ITD; T LD 14; L L#-1; L LD 14; +D; ..; T LD 14; L
    /// LD 14; L L#16; *D`, where the code without the option subtracts,
    /// `ITD; T LD 14; L LD 14; L L#1; -D` (oracle lift559 FC13263, FC13264).
    NegativeBound,
    /// A subtracted bound, `ITD; L L#1; -D`, which tells the optimized
    /// code: of the 2657 oracle blocks, 347 of the 2484 without the option
    /// have it and none of the 173 with it, but where a step of 1 follows
    /// it ([`DebugSign::StepOne`]). The optimized code adds only
    /// the positive constant it folds constant subscripts into, `ITD; L
    /// L#2; +D; L L#16; *D` for `t[1, i]` of `ARRAY[0..1, 0..1]` (lift35
    /// FC 2305), or, for a BOOL, a constant without a step after it, `ITD;
    /// L L#-1; +D` for `tb[1, x]` (lift145 FC 3581); a sum at a lower bound
    /// may be zero or below, `g[1, idx]` of `ARRAY[1..2, 1..3]` as `ITD; L
    /// L#-1; +D; L L#64; *D` (lift389 FC9836).
    SubtractedBound,
    /// Jumps of the body's templates that only the option leaves
    /// unthreaded, read by the lifter rather than by the checks: the
    /// structure fits the code with the option and not without it (oracle
    /// lift513 FC12902, lift492 FC11408; lift501, lift505, lift511 too,
    /// each compiled with the option). Reported so that `debug_signs.py`
    /// holds it against the oracle's options like the others.
    UnthreadedJumps,
    /// A formal's AND, OR, XOR or subtraction with itself, read by the
    /// lifter of the lifted body: the code without the option folds it to
    /// the formal or to 0, `wv AND
    /// wv` in an FC computed as `L #wv; L #wv; AW` (oracle lift551
    /// FC13200-FC13205; folded without the option, lift550 FC13196,
    /// FC13197), `(wv AND wv)` in an FB as `L #wv; PUSH; AW` (lift551
    /// FB13207, lift508 FB11827; folded without, FB13206). A global DB's
    /// word or a TEMP STRUCT's member is computed without the option too,
    /// `L DB1.DBD 14; L DBD 14; AD` (lift447 FC10392), and so is a
    /// conversion's, `DINT_TO_DWORD(d) OR DINT_TO_DWORD(d)` (lift477
    /// FB11044, lift492 FC11428). `dv - dv`, `wv XOR wv` and `rv - rv`
    /// are `L #dv; L #dv; -D` with the option, `L #dv; PUSH; -D` in an
    /// optimized FB, and `L L#0` without it, optimized or not (oracle
    /// lift555 FC13235-FB13242, lift557 FC13251-FB13254). So are `(dx MOD
    /// dx)` and `(dx / dx)`, `L #dx; PUSH; MOD` in an FB with or without
    /// the parentheses, `L L#0` and `L L#1` without the option (oracle
    /// lift581 FB13412-FC13415, FB13416; lift582 FC13420-FB13422; lift509
    /// FB11872). A TEMP's too, unlike its STRUCT's member: `tw AND tw` is
    /// `L #tw; PUSH; AW` with the option in an FC and an FB, with or
    /// without the parentheses, and folded without it, optimized or not
    /// (oracle lift585 FC13440-FB13471, lift584 FC13429-FC13439; lift504
    /// FC11712).
    SelfOperation,
    /// A comparison of a value with itself that the option computed through
    /// ACCU2, `L #kv; PUSH; <I` for `kb := kv < kv` (oracle lift800 FB19117),
    /// where the code without the option loads the operand again (lift802
    /// FB19127 against FB19128) or is byte-identical (FC19103/FC19104). The
    /// four ordered comparisons reach this one; `=` and `<>` are
    /// [`DebugSign::SelfOperation`]'s already.
    PushedSelf,
    /// A comparison with TRUE, read by the lifter of the lifted body: an
    /// element's or a member's `= TRUE` stays a comparison with the option,
    /// spilled when the other operand is composite too, `sx[32] = TRUE AND
    /// sy[1] = TRUE` is `A #sx[32]; = L 0.2; A #sy[1]; A L 0.2`, and folded
    /// to `A #sx[32]; A #sy[1]` without it (oracle lift596 FB13675,
    /// FB13683; lift597 FB13688-FB13708). The lifter writes `= TRUE` only
    /// for optimized code ([`crate::exec`]); the TEMPs of an FC are bits of
    /// L too, so the code alone does not tell a spill from a TEMP (lift12
    /// FC1976, lift120 FC3366).
    ComparedTrue,
    /// A stored value the option carried in ACCU2 and took back with `TAK`
    /// for a commutative operation, `T #kv; L #kyc; BTI; TAK; +I` for `kv :=
    /// WORD_BCD_TO_INT(kxs); kr := kv + WORD_BCD_TO_INT(kyc)`; without the
    /// option the `TAK` is absent (oracle lift802 FB18645, FB18646). The
    /// lifter reads it, which knows whether the store's target is a variable
    /// the compiler holds: an FC's formal is not (see [`kept_reload`]).
    TakenForCommutative,
    /// A comparison's operand taken from ACCU2 by `TAK` instead of being
    /// loaded again, `T #kv; L #ky; TAK; ==R` (oracle lift801 FB18943).
    TakenForComparison,
    /// A comparison of two operands whose left one a comparison of the same
    /// operator has already loaded, which the option keeps in ACCU1 for the
    /// second comparison instead of loading it again: `L #kx; L #ky; ==R; =
    /// #kb; L #kx; TAK; ==R` against `L #kx; L #ky; ==R; = #kb; L #kx; L #ky;
    /// ==R` for `kb := kx = ky; kc := NOT (kx = ky)` (oracle lift802 FB19149
    /// against FB19150, lift801 FB19139 against FB19140). The stored result
    /// of the first comparison is no anchor: this is no `TAK` out of ACCU2
    /// after a store ([`DebugSign::TakenForComparison`]), but the left
    /// operand the comparison left there. Six blocks show it, all with the
    /// option and none of the 4291 without: lift800 FB19153, lift801
    /// FB19133, FB19139, FB19151, lift802 FB19131, FB19149.
    RecomputedOperand,
    /// A comparison's left operand taken back from ACCU2 for the next
    /// statement's store, `==I; = #ob; TAK; T #sw`, where the code without
    /// the option loads it again ([`super::words::taken_back`]).
    TakenBack,
    /// The returned temp of a call loaded again and dropped at the end of
    /// the block ([`super::calls::dead_result_load`]).
    DeadResultLoad,
    /// `SAVE; CLR; A BR; JCN` ([`super::calls::cleared_branch_test`]).
    ClearedBranchTest,
}

impl DebugSign {
    /// The sign as reports and scripts name it.
    pub fn name(self) -> &'static str {
        match self {
            DebugSign::LoadBeforeCall => "load_before_call",
            DebugSign::LoadBeforeAnyHeader => "load_before_any_header",
            DebugSign::DoubleLoad => "double_load",
            DebugSign::KeptReload => "kept_reload",
            DebugSign::OutputRead => "output_read",
            DebugSign::SwappedBack => "swapped_back",
            DebugSign::SharedSwap => "shared_swap",
            DebugSign::HeldSwap => "held_swap",
            DebugSign::ReloadedActual => "reloaded_actual",
            DebugSign::RestagedActual => "restaged_actual",
            DebugSign::ClobberedStage => "clobbered_stage",
            DebugSign::UnpassedStage => "unpassed_stage",
            DebugSign::DeadCopyIn => "dead_copy_in",
            DebugSign::ClearedSkip => "cleared_skip",
            DebugSign::ClearedLanding => "cleared_landing",
            DebugSign::ClearedHead => "cleared_head",
            DebugSign::StackedClear => "stacked_clear",
            DebugSign::KeptZero => "kept_zero",
            DebugSign::KeptIdentity => "kept_identity",
            DebugSign::ReloadedBit => "reloaded_bit",
            DebugSign::ZeroBound => "zero_bound",
            DebugSign::StepOne => "step_one",
            DebugSign::NegativeBound => "negative_bound",
            DebugSign::SubtractedBound => "subtracted_bound",
            DebugSign::UnthreadedJumps => "unthreaded_jumps",
            DebugSign::SelfOperation => "self_operation",
            DebugSign::PushedSelf => "pushed_self",
            DebugSign::ComparedTrue => "compared_true",
            DebugSign::TakenForCommutative => "taken_for_commutative",
            DebugSign::TakenForComparison => "taken_for_comparison",
            DebugSign::RecomputedOperand => "recomputed_operand",
            DebugSign::TakenBack => "taken_back",
            DebugSign::DeadResultLoad => "dead_result_load",
            DebugSign::ClearedBranchTest => "cleared_branch_test",
        }
    }

    /// A load or store the optimized code leaves out: it outweighs a
    /// subtracted bound.
    pub(crate) fn kept(self) -> bool {
        !matches!(
            self,
            DebugSign::ZeroBound
                | DebugSign::StepOne
                | DebugSign::NegativeBound
                | DebugSign::SubtractedBound
        )
    }
}
