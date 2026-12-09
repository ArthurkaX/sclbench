//! SCL text of a lifted block. Parentheses follow the tree: a right
//! operand of equal strength keeps its parentheses (`a - (b - c)` compiles
//! differently from `a - b - c`, oracle lift3 FC 1727/1728).

use crate::{
    ast::{Arm, BinOp, Block, DeclType, Expr, Head, Init, Invoke, Label, Options, Stmt, VarDecl},
    machine::Bits,
};
use sclbench_mc7::{Width, duration_units, format_date, format_tod};
use std::fmt::{self, Write};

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
}
