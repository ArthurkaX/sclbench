//! The SCL source the lifter produces: the interface and a body of
//! assignments, IF statements and loops. Expressions keep the tree the code
//! evaluated, operand order included: the compiler's operand order follows
//! from it, so the printer never reorders.

use crate::date_time::DateAndTime;
use crate::machine::{Bits, Shift};
use sclbench_mc7::Width;
use std::collections::BTreeSet;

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
    pub debug_signs: Vec<crate::DebugSign>,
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
