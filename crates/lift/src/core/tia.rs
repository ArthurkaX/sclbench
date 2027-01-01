//! TIA Portal external SCL text from the lifted syntax tree: no option line,
//! the TIA spelling of addresses, indexed accesses, calls and reserved
//! names, and notes for what this slice cannot write surely.

use super::ast::*;
use sclbench_mc7::Width;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

impl Block {
    /// The block as a TIA Portal external SCL source: no `{Scl_...}` option
    /// line, TIA spellings on the tree, and notes for forms not known to
    /// compile. `callees` maps a called FC's written name to the formal
    /// names in the order its written interface declares them.
    pub fn tia_text(&self) -> (String, Vec<String>) {
        self.tia_text_with(&BTreeMap::new())
    }

    /// [`Self::tia_text`] with the interfaces of the written FCs it calls.
    pub fn tia_text_with(&self, callees: &BTreeMap<String, Vec<String>>) -> (String, Vec<String>) {
        let mut declared = BTreeSet::new();
        for decls in [
            &self.inputs,
            &self.outputs,
            &self.in_outs,
            &self.statics,
            &self.temps,
        ] {
            for decl in decls {
                declared.insert(name_key(&decl.name));
            }
        }
        let mut tia = TiaCtx {
            declared,
            callees,
            notes: BTreeSet::new(),
        };
        let mut out = String::new();
        let closing = match &self.head {
            Head::Function { result } => {
                let result = result.as_deref().unwrap_or("VOID");
                let _ = writeln!(out, "FUNCTION {} : {result}", self.name);
                "END_FUNCTION"
            }
            Head::FunctionBlock => {
                let _ = writeln!(out, "FUNCTION_BLOCK {}", self.name);
                "END_FUNCTION_BLOCK"
            }
        };
        for (heading, decls) in [
            ("VAR_INPUT", &self.inputs),
            ("VAR_OUTPUT", &self.outputs),
            ("VAR_IN_OUT", &self.in_outs),
            ("VAR", &self.statics),
            ("VAR_TEMP", &self.temps),
        ] {
            tia.section(&mut out, heading, decls);
        }
        if !self.labels.is_empty() {
            let _ = writeln!(out, "LABEL");
            for label in &self.labels {
                let _ = writeln!(out, "  {label};");
            }
            let _ = writeln!(out, "END_LABEL");
        }
        let _ = writeln!(out, "BEGIN");
        if self.body.is_empty() && self.head == Head::FunctionBlock {
            let _ = writeln!(out, "  ;");
        }
        tia.statements(&self.body, 1, &mut out);
        let _ = writeln!(out, "{closing}");
        (out, tia.notes.into_iter().collect())
    }
}

/// One supported TIA system function: classic parameter name, TIA parameter
/// name, and whether the call writes it with `=>`.
struct SystemFunction {
    name: &'static str,
    params: &'static [(&'static str, &'static str, bool)],
}

static RD_SYS_T: SystemFunction = SystemFunction {
    name: "RD_SYS_T",
    params: &[("CDT", "OUT", true)],
};
static DPRD_DAT: SystemFunction = SystemFunction {
    name: "DPRD_DAT",
    params: &[("LADDR", "LADDR", false), ("RECORD", "RECORD", true)],
};
static DPWR_DAT: SystemFunction = SystemFunction {
    name: "DPWR_DAT",
    params: &[("LADDR", "LADDR", false), ("RECORD", "RECORD", false)],
};
static BLKMOV: SystemFunction = SystemFunction {
    name: "BLKMOV",
    params: &[("SRCBLK", "SRCBLK", false), ("DSTBLK", "DSTBLK", true)],
};
static FILL: SystemFunction = SystemFunction {
    name: "FILL",
    params: &[("BVAL", "BVAL", false), ("BLK", "BLK", true)],
};
static DPNRM_DG: SystemFunction = SystemFunction {
    name: "DPNRM_DG",
    params: &[
        ("REQ", "REQ", false),
        ("LADDR", "LADDR", false),
        ("RECORD", "RECORD", true),
        ("BUSY", "BUSY", true),
    ],
};
static WR_REC: SystemFunction = SystemFunction {
    name: "WR_REC",
    params: &[
        ("REQ", "REQ", false),
        ("IOID", "IOID", false),
        ("LADDR", "LADDR", false),
        ("RECNUM", "RECNUM", false),
        ("RECORD", "RECORD", false),
        ("BUSY", "BUSY", true),
    ],
};
static RD_REC: SystemFunction = SystemFunction {
    name: "RD_REC",
    params: &[
        ("REQ", "REQ", false),
        ("IOID", "IOID", false),
        ("LADDR", "LADDR", false),
        ("RECNUM", "RECNUM", false),
        ("RECORD", "RECORD", true),
        ("BUSY", "BUSY", true),
    ],
};
static SET_TINT: SystemFunction = SystemFunction {
    name: "SET_TINT",
    params: &[
        ("OB_NR", "OB_NR", false),
        ("SDT", "SDT", false),
        ("PERIOD", "PERIOD", false),
    ],
};
static RDSYSST: SystemFunction = SystemFunction {
    name: "RDSYSST",
    params: &[
        ("REQ", "REQ", false),
        ("SZL_ID", "SZL_ID", false),
        ("SSL_ID", "SZL_ID", false),
        ("INDEX", "INDEX", false),
        ("BUSY", "BUSY", true),
        ("SZL_HEADER", "SZL_HEADER", true),
        ("SSL_HEADER", "SZL_HEADER", true),
        ("DR", "DR", true),
    ],
};
static TIME_TCK: SystemFunction = SystemFunction {
    name: "TIME_TCK",
    params: &[],
};

/// The supported SFC rows, by classic number. All other SFC/SFB calls stay
/// as they are and get a note.
fn system_function(block: &str) -> Option<&'static SystemFunction> {
    let upper = block.to_ascii_uppercase();
    let digits = upper.strip_prefix("SFC")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    match digits.parse::<u16>().ok()? {
        1 => Some(&RD_SYS_T),
        14 => Some(&DPRD_DAT),
        15 => Some(&DPWR_DAT),
        13 => Some(&DPNRM_DG),
        20 => Some(&BLKMOV),
        21 => Some(&FILL),
        28 => Some(&SET_TINT),
        58 => Some(&WR_REC),
        59 => Some(&RD_REC),
        51 => Some(&RDSYSST),
        64 => Some(&TIME_TCK),
        _ => None,
    }
}

/// The TIA Portal name of a system function the build writes by its number
/// name (`SFC20` -> `BLKMOV`), from the table the TIA text builder uses.
pub fn tia_system_call_name(block: &str) -> Option<&'static str> {
    system_function(block).map(|f| f.name)
}

impl SystemFunction {
    fn param(&self, classic: &str) -> Option<(&'static str, bool)> {
        self.params
            .iter()
            .find(|(name, _, _)| name.eq_ignore_ascii_case(classic))
            .map(|(_, tia, output)| (*tia, *output))
    }
}

struct TiaCtx<'a> {
    /// Top-level local declarations of the block, upper-case, no quotes.
    declared: BTreeSet<String>,
    callees: &'a BTreeMap<String, Vec<String>>,
    notes: BTreeSet<String>,
}

impl<'a> TiaCtx<'a> {
    fn section(&mut self, out: &mut String, heading: &str, decls: &[VarDecl]) {
        if decls.is_empty() {
            return;
        }
        let _ = writeln!(out, "{heading}");
        for decl in decls {
            self.declaration(out, decl, 1);
        }
        let _ = writeln!(out, "END_VAR");
    }

    /// `name : type [:= init];` at `depth`; a declaration named `dt` or `w`
    /// is quoted, and a STRUCT's members are quoted too.
    fn declaration(&mut self, out: &mut String, decl: &VarDecl, depth: usize) {
        let indent = "  ".repeat(depth);
        let name = declaration_name(&decl.name);
        let _ = write!(out, "{indent}{name}");
        if let Some(base) = &decl.at {
            let _ = write!(out, " AT {base}");
        }
        let _ = write!(out, " : ");
        match &decl.ty {
            DeclType::Named(name) => {
                let _ = write!(out, "{name}");
            }
            DeclType::Struct { array, members } => {
                if let Some(array) = array {
                    let _ = write!(out, "{array} OF ");
                }
                match decl.comment.as_ref() {
                    Some(comment) => {
                        let _ = writeln!(out, "STRUCT // {comment}");
                    }
                    None => {
                        let _ = writeln!(out, "STRUCT");
                    }
                }
                for member in members {
                    self.declaration(out, member, depth + 1);
                }
                let _ = write!(out, "{indent}END_STRUCT");
            }
        }
        if let Some(init) = &decl.init {
            let init = self.init(init);
            let _ = write!(out, " := {init}");
        }
        match (&decl.comment, &decl.ty) {
            (Some(comment), DeclType::Named(_)) => {
                let _ = writeln!(out, "; // {comment}");
            }
            _ => {
                let _ = writeln!(out, ";");
            }
        }
    }

    fn init(&mut self, init: &Init) -> String {
        match init {
            Init::Value(value) => self.expr(value),
            Init::Runs(runs) => {
                let mut parts = Vec::new();
                for run in runs {
                    let value = self.expr(&run.value);
                    match run.count {
                        1 => parts.push(value),
                        count => parts.push(format!("{count}({value})")),
                    }
                }
                parts.join(", ")
            }
        }
    }

    fn statements(&mut self, stmts: &[Stmt], depth: usize, out: &mut String) {
        for stmt in stmts {
            self.statement(stmt, depth, out);
        }
        if matches!(stmts.last(), Some(Stmt::Label(_))) {
            let _ = writeln!(out, "{};", "  ".repeat(depth));
        }
    }

    fn body_block(&mut self, stmts: &[Stmt], depth: usize, out: &mut String) {
        if stmts.is_empty() {
            let _ = writeln!(out, "{};", "  ".repeat(depth));
        } else {
            self.statements(stmts, depth, out);
        }
    }

    fn statement(&mut self, stmt: &Stmt, depth: usize, out: &mut String) {
        let indent = "  ".repeat(depth);
        match stmt {
            Stmt::Assign { target, value } => {
                let target = self.expr(target);
                let value = self.expr(value);
                let _ = writeln!(out, "{indent}{target} := {value};");
            }
            Stmt::If {
                cond,
                then,
                otherwise,
                ..
            } => {
                let cond = self.expr(cond);
                let _ = writeln!(out, "{indent}IF {cond} THEN");
                self.body_block(then, depth + 1, out);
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
                    let cond = self.expr(cond);
                    let _ = writeln!(out, "{indent}ELSIF {cond} THEN");
                    self.body_block(then, depth + 1, out);
                    otherwise = next.as_deref();
                }
                if let Some(otherwise) = otherwise {
                    let _ = writeln!(out, "{indent}ELSE");
                    self.body_block(otherwise, depth + 1, out);
                }
                let _ = writeln!(out, "{indent}END_IF;");
            }
            Stmt::While { cond, body } => {
                let cond = self.expr(cond);
                let _ = writeln!(out, "{indent}WHILE {cond} DO");
                self.body_block(body, depth + 1, out);
                let _ = writeln!(out, "{indent}END_WHILE;");
            }
            Stmt::Repeat { body, until } => {
                let _ = writeln!(out, "{indent}REPEAT");
                self.body_block(body, depth + 1, out);
                let until = self.expr(until);
                let _ = writeln!(out, "{indent}UNTIL {until}");
                let _ = writeln!(out, "{indent}END_REPEAT;");
            }
            Stmt::For {
                counter,
                start,
                end,
                step,
                body,
            } => {
                let counter = self.counter(counter);
                let start = self.expr(start);
                let end = self.expr(end);
                let _ = write!(out, "{indent}FOR {counter} := {start} TO {end}");
                if *step != Expr::Int(1) {
                    let step = self.expr(step);
                    let _ = write!(out, " BY {step}");
                }
                let _ = writeln!(out, " DO");
                self.body_block(body, depth + 1, out);
                let _ = writeln!(out, "{indent}END_FOR;");
            }
            Stmt::Case {
                selector,
                arms,
                otherwise,
            } => {
                let selector = self.expr(selector);
                let _ = writeln!(out, "{indent}CASE {selector} OF");
                for arm in arms {
                    self.case_arm(arm, depth + 1, out);
                }
                if let Some(otherwise) = otherwise {
                    let _ = writeln!(out, "{indent}ELSE");
                    self.body_block(otherwise, depth + 1, out);
                }
                let _ = writeln!(out, "{indent}END_CASE;");
            }
            Stmt::Call(invoke) => {
                let invoke = self.invoke(invoke);
                let _ = writeln!(out, "{indent}{invoke};");
            }
            Stmt::Exit => {
                let _ = writeln!(out, "{indent}EXIT;");
            }
            Stmt::Continue => {
                let _ = writeln!(out, "{indent}CONTINUE;");
            }
            Stmt::Return => {
                let _ = writeln!(out, "{indent}RETURN;");
            }
            Stmt::Goto(label) => {
                let _ = writeln!(out, "{indent}GOTO {label};");
            }
            Stmt::Label(label) => {
                let _ = writeln!(out, "{indent}{label}:");
            }
        }
    }

    fn counter(&self, name: &str) -> String {
        if !name.starts_with('#') && self.declared.contains(&name_key(name)) && is_reserved(name) {
            format!("#{name}")
        } else {
            name.to_owned()
        }
    }

    fn case_arm(&mut self, arm: &Arm, depth: usize, out: &mut String) {
        let indent = "  ".repeat(depth);
        let labels = labels(&arm.labels);
        match arm.body.as_slice() {
            [] => {
                let _ = writeln!(out, "{indent}{labels}: ;");
            }
            [
                stmt @ (Stmt::Assign { .. }
                | Stmt::Call(_)
                | Stmt::Exit
                | Stmt::Continue
                | Stmt::Return
                | Stmt::Goto(_)),
            ] => {
                let _ = write!(out, "{indent}{labels}: ");
                self.statement(stmt, 0, out);
            }
            body => {
                let _ = writeln!(out, "{indent}{labels}:");
                self.body_block(body, depth + 1, out);
            }
        }
    }

    fn expr(&mut self, expr: &Expr) -> String {
        match expr {
            Expr::Var(name) => self.var_text(name),
            Expr::Int(_)
            | Expr::Real(_)
            | Expr::BitString { .. }
            | Expr::Bool(_)
            | Expr::Time(_)
            | Expr::TimeOfDay(_)
            | Expr::Date(_)
            | Expr::DateAndTime(_)
            | Expr::Char(_)
            | Expr::Text(_) => expr.to_string(),
            Expr::Neg(inner) => format!("-{}", self.operand(inner, u8::MAX, true)),
            Expr::Param(name, value) => format!("{name} := {}", self.expr(value)),
            Expr::Shift { shift, of, count } => {
                let of = self.expr(of);
                let count = self.expr(count);
                format!("{}(IN := {of}, N := {count})", shift.function())
            }
            Expr::Call { name, args } => {
                let mut parts = Vec::new();
                for arg in args {
                    parts.push(self.expr(arg));
                }
                format!("{name}({})", parts.join(", "))
            }
            Expr::Not(inner) => format!("NOT {}", self.operand(inner, u8::MAX, false)),
            Expr::Binary { op, left, right } => {
                let left = self.operand(left, op.precedence(), false);
                let right = self.operand(right, op.precedence(), true);
                format!("{left} {} {right}", op.symbol())
            }
            Expr::Invoke(invoke) => self.invoke(invoke),
            Expr::Index { array, groups } => self.index(array, groups),
            Expr::Through {
                db,
                width,
                subscripts,
            } => self.through(db, *width, subscripts),
        }
    }

    fn operand(&mut self, expr: &Expr, outer: u8, right: bool) -> String {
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
        let text = self.expr(expr);
        match parenthesised {
            true => format!("({text})"),
            false => text,
        }
    }

    fn actual(&mut self, expr: &Expr) -> String {
        if let Expr::Var(name) = expr
            && !name.starts_with('"')
            && !self.declared.contains(&name_key(name))
            && is_timer_counter(name)
        {
            return format!("%{name}");
        }
        self.expr(expr)
    }

    fn invoke(&mut self, invoke: &Invoke) -> String {
        if let (Some(name), [arg]) = (invoke.conversion, invoke.args.as_slice()) {
            return format!("{name}({})", self.actual(&arg.actual));
        }
        if let Some(function) = system_function(&invoke.block) {
            let mut parts = Vec::new();
            for arg in &invoke.args {
                let actual = self.actual(&arg.actual);
                if arg.formal.eq_ignore_ascii_case("EN") {
                    parts.push(format!("EN := {actual}"));
                    continue;
                }
                match function.param(&arg.formal) {
                    Some((formal, output)) => {
                        let arrow = if output { "=>" } else { ":=" };
                        parts.push(format!("{formal} {arrow} {actual}"));
                    }
                    None => {
                        self.notes.insert(format!(
                            "system function parameter not mapped: {}.{}",
                            invoke.block, arg.formal
                        ));
                        parts.push(format!("{} := {actual}", arg.formal));
                    }
                }
            }
            return format!("{}({})", function.name, parts.join(", "));
        }
        if is_system_block(&invoke.block) {
            self.notes
                .insert(format!("system function call: {}", invoke.block));
        }
        let block = tia_call_block(&invoke.block);
        let callee = self.callees.get(&invoke.block).filter(|names| {
            invoke
                .args
                .iter()
                .filter(|arg| !arg.formal.eq_ignore_ascii_case("EN"))
                .count()
                == names.len()
        });
        let mut callee_index = 0usize;
        let mut parts = Vec::new();
        for arg in &invoke.args {
            let formal = if arg.formal.eq_ignore_ascii_case("EN") {
                arg.formal.clone()
            } else if let Some(names) = callee {
                let name = names[callee_index].clone();
                callee_index += 1;
                name
            } else {
                arg.formal.clone()
            };
            let actual = self.actual(&arg.actual);
            parts.push(format!("{formal} := {actual}"));
        }
        format!("{block}({})", parts.join(", "))
    }

    fn index(&mut self, array: &str, groups: &[Subscripts]) -> String {
        let declared = !array.starts_with('"')
            && split_path(array)
                .first()
                .is_some_and(|root| self.declared.contains(&name_key(root)));
        if !declared && let Some(address) = address_index(array) {
            let shape_ok = groups.len() == 1
                && groups[0].member.is_empty()
                && groups[0].subscripts.len() == address.subscripts;
            if shape_ok {
                let mut parts = Vec::new();
                for subscript in &groups[0].subscripts {
                    parts.push(self.expr(subscript));
                }
                return format!("{}({}){}", address.prefix, parts.join(", "), address.suffix);
            }
            self.notes
                .insert(format!("indexed address not written: {array}"));
        }
        let mut out = self.var_text(array);
        for group in groups {
            let mut parts = Vec::new();
            for subscript in &group.subscripts {
                parts.push(self.expr(subscript));
            }
            let _ = write!(out, "[{}]{}", parts.join(", "), group.member);
            self.note_reserved_members(&group.member, &format!("{array}{}", group.member));
        }
        out
    }

    fn through(&mut self, db: &Expr, width: Width, subscripts: &[Expr]) -> String {
        let db_number = match db {
            Expr::Var(name)
                if !name.starts_with('"')
                    && !self.declared.contains(&name_key(name))
                    && is_block_number(name, "DB") =>
            {
                Some(format!("%{name}"))
            }
            _ => None,
        };
        let word_to_block = matches!(
            db,
            Expr::Call { name, args } if *name == "WORD_TO_BLOCK_DB" && args.len() == 1
        );
        let db_text = match &db_number {
            Some(text) => text.clone(),
            None => self.expr(db),
        };
        let unit = match width {
            // Only W was proven as the DB width spelling; DX was proven for
            // bits, and the B and D width families follow the same rule.
            Width::Bit => "DX",
            Width::Byte => "DB",
            Width::Word => "DW",
            Width::Dword => "DD",
        };
        let mut parts = Vec::new();
        for subscript in subscripts {
            parts.push(self.expr(subscript));
        }
        if db_number.is_some() || word_to_block {
            format!("{db_text}.{unit}({})", parts.join(", "))
        } else {
            self.notes
                .insert(format!("DB access not proven: {db_text}.{unit}"));
            format!("{db_text}.{unit}[{}]", parts.join(", "))
        }
    }

    fn var_text(&mut self, name: &str) -> String {
        if name == "OK" {
            return "ENO".to_owned();
        }
        if name.contains(['{', '}']) {
            self.notes.insert(format!("braces in pointer: {name}"));
        }
        let leading_hash = name.starts_with('#');
        let body = name.strip_prefix('#').unwrap_or(name);
        let segments = split_path(body);
        if segments.len() > 1 {
            for segment in &segments[1..] {
                if is_reserved(segment) {
                    self.notes.insert(format!(
                        "member path .{} not proven: {name}",
                        plain_name(segment)
                    ));
                    return name.to_owned();
                }
            }
        }
        if let Some(root) = segments.first() {
            if root.starts_with('"') {
                return name.to_owned();
            }
            if self.declared.contains(&name_key(root)) {
                if is_reserved(root) && !leading_hash {
                    return format!("#{body}");
                }
                return name.to_owned();
            }
        }
        if leading_hash {
            return name.to_owned();
        }
        if let Some(address) = direct_address(body) {
            return address;
        }
        if is_peripheral_prefix(body) {
            self.notes
                .insert(format!("peripheral address not written: {body}"));
        }
        name.to_owned()
    }

    fn note_reserved_members(&mut self, tail: &str, display: &str) {
        let body = tail.strip_prefix('.').unwrap_or(tail);
        for segment in split_path(body) {
            if is_reserved(segment) {
                self.notes.insert(format!(
                    "member path .{} not proven: {display}",
                    plain_name(segment)
                ));
            }
        }
    }
}

fn declaration_name(name: &str) -> String {
    if is_reserved(name) && !name.starts_with('"') {
        format!("\"{name}\"")
    } else {
        name.to_owned()
    }
}

fn plain_name(name: &str) -> &str {
    name.strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(name)
}

fn name_key(name: &str) -> String {
    plain_name(name)
        .trim_start_matches('#')
        .to_ascii_uppercase()
}

fn is_reserved(name: &str) -> bool {
    let name = plain_name(name);
    name.eq_ignore_ascii_case("dt") || name.eq_ignore_ascii_case("w")
}

fn is_quoted_segment(segment: &str) -> bool {
    segment.starts_with('"') && segment.ends_with('"')
}

/// Split a member path at dots outside double quotes.
fn split_path(path: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut quoted = false;
    for (at, ch) in path.char_indices() {
        match ch {
            '"' => quoted = !quoted,
            '.' if !quoted => {
                out.push(&path[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    out.push(&path[start..]);
    out
}

fn is_timer_counter(name: &str) -> bool {
    for prefix in ["T", "C"] {
        if let Some(rest) = name.strip_prefix(prefix)
            && !rest.is_empty()
            && rest.bytes().all(|b| b.is_ascii_digit())
        {
            return true;
        }
    }
    false
}

fn is_block_number(name: &str, prefix: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper
        .strip_prefix(prefix)
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

fn tia_call_block(block: &str) -> String {
    let segments = split_path(block);
    if let [first, rest] = segments.as_slice() {
        let first_ok = is_block_number(first, "FB") || is_quoted_segment(first);
        let rest_ok = is_block_number(rest, "DB") || is_quoted_segment(rest);
        if first_ok && rest_ok {
            return (*rest).to_owned();
        }
    }
    block.to_owned()
}

/// Direct peripheral byte, word and double-word names, written as TIA's
/// `%I...:P` / `%Q...:P`. The probe proved W; B and D follow the same family.
fn tia_peripheral(name: &str) -> Option<String> {
    for (prefix, area) in [
        ("PIB", "%IB"),
        ("PIW", "%IW"),
        ("PID", "%ID"),
        ("PQB", "%QB"),
        ("PQW", "%QW"),
        ("PQD", "%QD"),
    ] {
        if let Some(rest) = name.strip_prefix(prefix)
            && !rest.is_empty()
            && rest.bytes().all(|b| b.is_ascii_digit())
        {
            return Some(format!("{area}{rest}:P"));
        }
    }
    None
}

/// Direct I/Q/M and peripheral addresses. Only W was proven as the TIA width
/// spelling; the B and D width families are written the same way and are not
/// separately proven.
fn direct_address(name: &str) -> Option<String> {
    if let Some(address) = tia_peripheral(name) {
        return Some(address);
    }
    for area in ["I", "Q", "M"] {
        if let Some(rest) = name.strip_prefix(area)
            && let Some((byte, bit)) = rest.split_once('.')
            && !byte.is_empty()
            && !bit.is_empty()
            && byte.bytes().all(|b| b.is_ascii_digit())
            && bit.bytes().all(|b| b.is_ascii_digit())
        {
            return Some(format!("%{name}"));
        }
    }
    for prefix in ["IB", "IW", "ID", "QB", "QW", "QD", "MB", "MW", "MD"] {
        if let Some(rest) = name.strip_prefix(prefix)
            && !rest.is_empty()
            && rest.bytes().all(|b| b.is_ascii_digit())
        {
            return Some(format!("%{name}"));
        }
    }
    None
}

/// The TIA spelling of a direct global address symbol key (`MW 270` ->
/// `%MW270`, `PQW 256` -> `%QW256:P`), for a symbol the build added.
pub fn tia_address_for_symbol(key: &str) -> Option<String> {
    let compact: String = key.split_whitespace().collect();
    direct_address(&compact)
}

struct IndexAddress {
    prefix: &'static str,
    suffix: &'static str,
    subscripts: usize,
}

/// Indexed absolute addresses. Only W was proven as the width spelling
/// (MW, IW, PIW, DW), plus the bit spelling; the B and D width families are
/// written alike but not separately proven.
fn address_index(array: &str) -> Option<IndexAddress> {
    let upper = array.to_ascii_uppercase();
    let (prefix, suffix, subscripts) = match upper.as_str() {
        "M" | "MX" => ("%MX", "", 2),
        "I" | "IX" => ("%IX", "", 2),
        "Q" | "QX" => ("%QX", "", 2),
        "MB" => ("%MB", "", 1),
        "IB" => ("%IB", "", 1),
        "QB" => ("%QB", "", 1),
        "MW" => ("%MW", "", 1),
        "IW" => ("%IW", "", 1),
        "QW" => ("%QW", "", 1),
        "MD" => ("%MD", "", 1),
        "ID" => ("%ID", "", 1),
        "QD" => ("%QD", "", 1),
        "PIB" => ("%IB", ":P", 1),
        "PIW" => ("%IW", ":P", 1),
        "PID" => ("%ID", ":P", 1),
        "PQB" => ("%QB", ":P", 1),
        "PQW" => ("%QW", ":P", 1),
        "PQD" => ("%QD", ":P", 1),
        _ => return None,
    };
    Some(IndexAddress {
        prefix,
        suffix,
        subscripts,
    })
}

fn is_peripheral_prefix(name: &str) -> bool {
    for prefix in ["PIB", "PIW", "PID", "PQB", "PQW", "PQD"] {
        if let Some(rest) = name.strip_prefix(prefix)
            && (rest.is_empty()
                || rest.starts_with(|c: char| c.is_ascii_digit() || c == '[' || c == '(')
                || rest.starts_with(char::is_whitespace))
        {
            return true;
        }
    }
    false
}

fn is_system_block(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    let rest = upper
        .strip_prefix("SFC")
        .or_else(|| upper.strip_prefix("SFB"));
    rest.is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()))
}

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
mod tia_tests {
    use super::*;
    use crate::Bits;

    fn var(name: &str) -> Expr {
        Expr::Var(name.to_owned())
    }

    fn assign(target: &str, value: Expr) -> Stmt {
        Stmt::Assign {
            target: var(target),
            value,
        }
    }

    fn arg(formal: &str, actual: Expr) -> Arg {
        Arg {
            formal: formal.to_owned(),
            actual,
            flow: Flow::In,
        }
    }

    fn call(block: &str, args: Vec<Arg>) -> Stmt {
        Stmt::Call(Invoke {
            block: block.to_owned(),
            conversion: None,
            args,
        })
    }

    fn invoke(block: &str, args: Vec<Arg>) -> Expr {
        Expr::Invoke(Invoke {
            block: block.to_owned(),
            conversion: None,
            args,
        })
    }

    fn decl(name: &str, ty: &str) -> VarDecl {
        VarDecl {
            name: name.into(),
            ty: DeclType::Named(ty.into()),
            init: None,
            at: None,
            comment: None,
        }
    }

    fn block(body: Vec<Stmt>, inputs: Vec<VarDecl>) -> Block {
        Block {
            name: "FC42".into(),
            head: Head::Function { result: None },
            inputs,
            outputs: Vec::new(),
            in_outs: Vec::new(),
            statics: Vec::new(),
            temps: Vec::new(),
            labels: Vec::new(),
            body,
            options: Options::default(),
            debug_signs: Vec::new(),
        }
    }

    #[test]
    fn tia_scl_writes_addresses_and_ok_without_the_option_line() {
        let block = Block {
            name: "FC42".into(),
            head: Head::Function { result: None },
            inputs: Vec::new(),
            outputs: Vec::new(),
            in_outs: Vec::new(),
            statics: Vec::new(),
            temps: Vec::new(),
            labels: Vec::new(),
            body: vec![
                assign("OK", var("PIW262")),
                assign("QW8", var("PQW8")),
                assign("IB3", var("PIB3")),
                assign("QB4", var("PQB4")),
                assign("IW5", var("PIW5")),
                assign("QD6", var("PQD6")),
                assign("I0.0", var("Q0.0")),
                assign("M0.0", var("MW102")),
                assign("MD4", var("IB1")),
                call("SFC52", Vec::new()),
            ],
            options: Options {
                ok_flag: true,
                array_limits: true,
                debug_info: true,
                unoptimized: true,
            },
            debug_signs: Vec::new(),
        };
        let (text, notes) = block.tia_text();
        assert!(!text.contains("{Scl_"), "{text}");
        assert!(text.contains("ENO := %IW262:P;"), "{text}");
        assert!(text.contains("%QW8 := %QW8:P;"), "{text}");
        assert!(text.contains("%IB3 := %IB3:P;"), "{text}");
        assert!(text.contains("%QB4 := %QB4:P;"), "{text}");
        assert!(text.contains("%IW5 := %IW5:P;"), "{text}");
        assert!(text.contains("%QD6 := %QD6:P;"), "{text}");
        assert!(text.contains("%I0.0 := %Q0.0;"), "{text}");
        assert!(text.contains("%M0.0 := %MW102;"), "{text}");
        assert!(text.contains("%MD4 := %IB1;"), "{text}");
        assert!(
            notes.contains(&"system function call: SFC52".to_owned()),
            "{notes:?}"
        );
    }

    #[test]
    fn tia_declared_address_like_names_win() {
        let block = block(
            vec![assign("MW102", var("MW102")), assign("x", var("x"))],
            vec![decl("MW102", "WORD"), decl("x", "WORD")],
        );
        let (text, notes) = block.tia_text();
        assert!(text.contains("MW102 := MW102;"), "{text}");
        assert!(!text.contains("%MW102"), "{text}");
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn tia_writes_direct_addresses_and_timer_counter_actuals() {
        let block = block(
            vec![
                assign("I0.0", var("M0.0")),
                assign("Q1.1", var("MW10")),
                assign("D0", var("ID4")),
                assign("b0", var("IB5")),
                call(
                    "S_ODT",
                    vec![arg("T_NO", var("T5")), arg("C_NO", var("C5"))],
                ),
            ],
            Vec::new(),
        );
        let (text, _) = block.tia_text();
        assert!(text.contains("%I0.0 := %M0.0;"), "{text}");
        assert!(text.contains("%Q1.1 := %MW10;"), "{text}");
        assert!(text.contains("D0 := %ID4;"), "{text}");
        assert!(text.contains("b0 := %IB5;"), "{text}");
        assert!(text.contains("T_NO := %T5, C_NO := %C5"), "{text}");
    }

    #[test]
    fn tia_writes_indexed_addresses_and_db_widths() {
        let index = |array: &str, subs: Vec<Expr>| Expr::Index {
            array: array.into(),
            groups: vec![Subscripts {
                subscripts: subs,
                member: String::new(),
            }],
        };
        let through = |db: Expr, width: Width, subs: Vec<Expr>| Expr::Through {
            db: Box::new(db),
            width,
            subscripts: subs,
        };
        let block = block(
            vec![
                assign("a", index("MW", vec![var("i")])),
                assign("b", index("MX", vec![var("i"), Expr::Int(3)])),
                assign("c", index("PIW", vec![Expr::Int(2)])),
                assign("d", index("QB", vec![Expr::Int(4)])),
                assign("e", through(var("DB5"), Width::Word, vec![Expr::Int(1)])),
                assign(
                    "f",
                    through(var("DB5"), Width::Bit, vec![Expr::Int(2), Expr::Int(3)]),
                ),
                assign(
                    "g",
                    through(
                        Expr::Call {
                            name: "WORD_TO_BLOCK_DB",
                            args: vec![var("x")],
                        },
                        Width::Word,
                        vec![Expr::Int(0)],
                    ),
                ),
                assign(
                    "h",
                    through(
                        Expr::Call {
                            name: "WORD_TO_BLOCK_DB",
                            args: vec![var("x")],
                        },
                        Width::Bit,
                        vec![Expr::Int(1), Expr::Int(2)],
                    ),
                ),
                assign("i", index("MB", vec![Expr::Int(5)])),
                assign("j", index("MD", vec![Expr::Int(6)])),
                assign("k", through(var("DB5"), Width::Byte, vec![Expr::Int(0)])),
                assign("l", through(var("DB5"), Width::Dword, vec![Expr::Int(0)])),
            ],
            vec![decl("i", "INT"), decl("x", "WORD")],
        );
        let (text, _) = block.tia_text();
        assert!(text.contains("a := %MW(i);"), "{text}");
        assert!(text.contains("b := %MX(i, 3);"), "{text}");
        assert!(text.contains("c := %IW(2):P;"), "{text}");
        assert!(text.contains("d := %QB(4);"), "{text}");
        assert!(text.contains("e := %DB5.DW(1);"), "{text}");
        assert!(text.contains("f := %DB5.DX(2, 3);"), "{text}");
        assert!(text.contains("g := WORD_TO_BLOCK_DB(x).DW(0);"), "{text}");
        assert!(
            text.contains("h := WORD_TO_BLOCK_DB(x).DX(1, 2);"),
            "{text}"
        );
        assert!(text.contains("i := %MB(5);"), "{text}");
        assert!(text.contains("j := %MD(6);"), "{text}");
        assert!(text.contains("k := %DB5.DB(0);"), "{text}");
        assert!(text.contains("l := %DB5.DD(0);"), "{text}");
    }

    #[test]
    fn tia_declared_array_wins_over_an_address_like_name() {
        let block = block(
            vec![assign(
                "x",
                Expr::Index {
                    array: "MW".into(),
                    groups: vec![Subscripts {
                        subscripts: vec![Expr::Int(0)],
                        member: String::new(),
                    }],
                },
            )],
            vec![decl("MW", "ARRAY[0..1] OF WORD")],
        );
        let (text, notes) = block.tia_text();
        assert!(text.contains("x := MW[0];"), "{text}");
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn tia_fb_instance_call_drops_the_fb_name() {
        let raw = block(
            vec![call("FB108.DB125", vec![arg("IN0", Expr::Int(1))])],
            Vec::new(),
        );
        let (text, _) = raw.tia_text();
        assert!(text.contains("DB125(IN0 := 1);"), "{text}");
        assert!(!text.contains("FB108.DB125"), "{text}");

        let symbolic = block(
            vec![call(
                "\"Conveyor\".\"ConveyorData\"",
                vec![arg("IN0", Expr::Int(1))],
            )],
            Vec::new(),
        );
        let (text, _) = symbolic.tia_text();
        assert!(text.contains("\"ConveyorData\"(IN0 := 1);"), "{text}");
        assert!(!text.contains("Conveyor\".\""), "{text}");
    }

    #[test]
    fn tia_maps_supported_system_functions_and_notes_others() {
        let block = block(
            vec![
                assign("res", invoke("SFC1", vec![arg("CDT", var("dt"))])),
                call(
                    "SFC14",
                    vec![arg("LADDR", Expr::Int(16)), arg("RECORD", var("buf"))],
                ),
                call(
                    "SFC15",
                    vec![arg("LADDR", Expr::Int(16)), arg("RECORD", var("buf"))],
                ),
                call(
                    "SFC20",
                    vec![arg("SRCBLK", var("src")), arg("DSTBLK", var("dst"))],
                ),
                call(
                    "SFC21",
                    vec![arg("BVAL", var("src")), arg("BLK", var("dst"))],
                ),
                call(
                    "SFC13",
                    vec![
                        arg("REQ", Expr::Bool(true)),
                        arg("LADDR", Expr::Int(256)),
                        arg("RECORD", var("buf")),
                        arg("BUSY", var("busy")),
                    ],
                ),
                call(
                    "SFC58",
                    vec![
                        arg("REQ", Expr::Bool(true)),
                        arg(
                            "IOID",
                            Expr::BitString {
                                bits: Bits::Byte,
                                value: 0x54,
                            },
                        ),
                        arg("LADDR", Expr::Int(256)),
                        arg(
                            "RECNUM",
                            Expr::BitString {
                                bits: Bits::Byte,
                                value: 1,
                            },
                        ),
                        arg("RECORD", var("buf")),
                        arg("BUSY", var("busy")),
                    ],
                ),
                call(
                    "SFC59",
                    vec![
                        arg("REQ", Expr::Bool(true)),
                        arg(
                            "IOID",
                            Expr::BitString {
                                bits: Bits::Byte,
                                value: 0x54,
                            },
                        ),
                        arg("LADDR", Expr::Int(256)),
                        arg(
                            "RECNUM",
                            Expr::BitString {
                                bits: Bits::Byte,
                                value: 1,
                            },
                        ),
                        arg("BUSY", var("busy")),
                        arg("RECORD", var("buf")),
                    ],
                ),
                call(
                    "SFC28",
                    vec![
                        arg("OB_NR", Expr::Int(10)),
                        arg("SDT", var("start")),
                        arg(
                            "PERIOD",
                            Expr::BitString {
                                bits: Bits::Word,
                                value: 0x1001,
                            },
                        ),
                    ],
                ),
                call(
                    "SFC51",
                    vec![
                        arg("REQ", Expr::Bool(true)),
                        arg(
                            "SZL_ID",
                            Expr::BitString {
                                bits: Bits::Word,
                                value: 0x11,
                            },
                        ),
                        arg(
                            "INDEX",
                            Expr::BitString {
                                bits: Bits::Word,
                                value: 1,
                            },
                        ),
                        arg("BUSY", var("busy")),
                        arg("SZL_HEADER", var("header")),
                        arg("DR", var("data")),
                    ],
                ),
                call("SFC64", Vec::new()),
                call("SFC52", vec![arg("SEND", Expr::Bool(true))]),
            ],
            vec![
                decl("dt", "DATE_AND_TIME"),
                decl("buf", "BYTE"),
                decl("src", "ANY"),
                decl("dst", "ANY"),
                decl("start", "DATE_AND_TIME"),
                decl("busy", "BOOL"),
                decl("header", "BYTE"),
                decl("data", "ANY"),
            ],
        );
        let (text, notes) = block.tia_text();
        assert!(text.contains("res := RD_SYS_T(OUT => #dt);"), "{text}");
        assert!(
            text.contains("DPRD_DAT(LADDR := 16, RECORD => buf);"),
            "{text}"
        );
        assert!(
            text.contains("DPWR_DAT(LADDR := 16, RECORD := buf);"),
            "{text}"
        );
        assert!(
            text.contains("BLKMOV(SRCBLK := src, DSTBLK => dst);"),
            "{text}"
        );
        assert!(text.contains("FILL(BVAL := src, BLK => dst);"), "{text}");
        assert!(
            text.contains("DPNRM_DG(REQ := TRUE, LADDR := 256, RECORD => buf, BUSY => busy);"),
            "{text}"
        );
        assert!(
            text.contains(
                "WR_REC(REQ := TRUE, IOID := B#16#54, LADDR := 256, RECNUM := B#16#1, \
                 RECORD := buf, BUSY => busy);"
            ),
            "{text}"
        );
        assert!(
            text.contains(
                "RD_REC(REQ := TRUE, IOID := B#16#54, LADDR := 256, RECNUM := B#16#1, \
                 BUSY => busy, RECORD => buf);"
            ),
            "{text}"
        );
        assert!(
            text.contains("SET_TINT(OB_NR := 10, SDT := start, PERIOD := W#16#1001);"),
            "{text}"
        );
        assert!(
            text.contains(
                "RDSYSST(REQ := TRUE, SZL_ID := W#16#11, INDEX := W#16#1, \
                 BUSY => busy, SZL_HEADER => header, DR => data);"
            ),
            "{text}"
        );
        assert!(text.contains("TIME_TCK();"), "{text}");
        assert!(text.contains("SFC52(SEND := TRUE);"), "{text}");
        assert!(
            notes.contains(&"system function call: SFC52".to_owned()),
            "{notes:?}"
        );
        assert!(!notes.iter().any(|note| note.contains("SFC1")), "{notes:?}");
    }

    #[test]
    fn tia_call_uses_the_written_fc_interface_names() {
        let block = block(
            vec![
                call("FC8", vec![arg("IN", var("x"))]),
                call("FC1", vec![arg("T", var("x")), arg("D", var("y"))]),
            ],
            vec![decl("x", "INT"), decl("y", "TIME")],
        );
        let callees = BTreeMap::from([
            ("FC8".to_owned(), vec!["IN0".to_owned()]),
            ("FC1".to_owned(), vec!["IN0".to_owned(), "IN1".to_owned()]),
        ]);
        let (text, notes) = block.tia_text_with(&callees);
        assert!(text.contains("FC8(IN0 := x);"), "{text}");
        assert!(text.contains("FC1(IN0 := x, IN1 := y);"), "{text}");
        assert!(!text.contains("DT_TO_TOD"), "{text}");
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn tia_quotes_reserved_declarations_and_prefixes_their_uses() {
        let mut struct_decl = decl("s", "STRUCT");
        struct_decl.ty = DeclType::Struct {
            array: None,
            members: vec![decl("dt", "INT"), decl("w", "WORD")],
        };
        let block = block(
            vec![assign("dt", var("w")), assign("x", var("s.dt"))],
            vec![decl("dt", "INT"), decl("w", "WORD"), struct_decl],
        );
        let (text, notes) = block.tia_text();
        assert!(text.contains("\"dt\" : INT;"), "{text}");
        assert!(text.contains("\"w\" : WORD;"), "{text}");
        assert!(text.contains("#dt := #w;"), "{text}");
        assert!(text.contains("x := s.dt;"), "{text}");
        assert!(text.contains("\"dt\" : INT;"), "{text}");
        assert!(
            notes.iter().any(|note| note.contains(".dt not proven")),
            "{notes:?}"
        );
    }

    #[test]
    fn tia_reserved_names_are_case_insensitive() {
        let block = block(
            vec![assign("DT", var("W"))],
            vec![decl("DT", "INT"), decl("W", "WORD")],
        );
        let (text, _) = block.tia_text();
        assert!(text.contains("\"DT\" : INT;"), "{text}");
        assert!(text.contains("\"W\" : WORD;"), "{text}");
        assert!(text.contains("#DT := #W;"), "{text}");
    }

    #[test]
    fn tia_scl_writes_indexed_peripheral_addresses() {
        let block = block(
            vec![assign(
                "x",
                Expr::Index {
                    array: "PIW".into(),
                    groups: vec![Subscripts {
                        subscripts: vec![var("i")],
                        member: String::new(),
                    }],
                },
            )],
            vec![decl("i", "INT"), decl("x", "WORD")],
        );
        let (text, notes) = block.tia_text();
        assert!(text.contains("x := %IW(i):P;"), "{text}");
        assert!(notes.is_empty(), "{notes:?}");
    }
}
