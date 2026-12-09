//! The program's symbols in a lifted block: an absolute address the code
//! names (`M1.0`) and an FC, FB or DB (`FC12`, `FB315.DB15`, `DB15.total`)
//! shown as the symbol the program gives it, quoted as SCL writes a
//! symbol (`"pump_on"`, `"Conveyor"."ConveyorData"`). The lifter works
//! with the addresses throughout; the symbols are put in at the end.
//!
//! A segment spelled like a block (`FB315`, `DB15`) is the block: SCL
//! takes no variable of that name (an SCL source naming a variable `c1`
//! or `t1` compiled to no block in our oracle runs), so no declared name
//! is mistaken for one.

use crate::ast::{Block, DeclType, Expr, Invoke, Stmt, VarDecl};
use crate::frame::{Absolute, Frame, Memory};
use crate::machine::Program;
use sclbench_mc7::{Area, BlockKind, GlobalAddress, Width};
use std::collections::BTreeMap;

/// What the program's symbols rename in one block.
pub(crate) struct Symbols<'p> {
    program: &'p dyn Program,
    /// The absolute variables of the frame by name, `M1.0` → `"pump_on"`.
    absolutes: BTreeMap<String, String>,
}

impl<'p> Symbols<'p> {
    pub(crate) fn of(frame: &Frame, program: &'p dyn Program) -> Self {
        let absolutes = frame
            .absolute_names()
            .filter_map(|(name, absolute)| {
                let symbol = program.address_symbol(global_address(absolute))?;
                Some((name.to_owned(), quoted(&symbol)))
            })
            .collect();
        Symbols { program, absolutes }
    }

    /// Puts the symbols into `block`.
    pub(crate) fn apply(&self, block: &mut Block) {
        if let Some(name) = self.segment(&block.name) {
            block.name = name;
        }
        for decls in [
            &mut block.inputs,
            &mut block.outputs,
            &mut block.in_outs,
            &mut block.statics,
            &mut block.temps,
        ] {
            self.decls(decls);
        }
        self.stmts(&mut block.body);
    }

    fn decls(&self, decls: &mut [VarDecl]) {
        for decl in decls {
            match &mut decl.ty {
                DeclType::Named(ty) => {
                    if let Some(name) = self.segment(ty) {
                        *ty = name;
                    }
                }
                DeclType::Struct { members, .. } => self.decls(members),
            }
        }
    }

    fn stmts(&self, stmts: &mut [Stmt]) {
        for stmt in stmts {
            self.stmt(stmt);
        }
    }

    fn stmt(&self, stmt: &mut Stmt) {
        match stmt {
            Stmt::Assign { target, value } => {
                self.expr(target);
                self.expr(value);
            }
            Stmt::If {
                cond,
                then,
                otherwise,
                ..
            } => {
                self.expr(cond);
                self.stmts(then);
                self.stmts(otherwise.as_deref_mut().unwrap_or_default());
            }
            Stmt::While { cond: expr, body } | Stmt::Repeat { body, until: expr } => {
                self.expr(expr);
                self.stmts(body);
            }
            Stmt::For {
                start,
                end,
                step,
                body,
                ..
            } => {
                for expr in [start, end, step] {
                    self.expr(expr);
                }
                self.stmts(body);
            }
            Stmt::Case {
                selector,
                arms,
                otherwise,
            } => {
                self.expr(selector);
                for arm in arms {
                    self.stmts(&mut arm.body);
                }
                self.stmts(otherwise.as_deref_mut().unwrap_or_default());
            }
            Stmt::Call(invoke) => self.invoke(invoke),
            Stmt::Exit | Stmt::Continue | Stmt::Return | Stmt::Goto(_) | Stmt::Label(_) => {}
        }
    }

    fn invoke(&self, invoke: &mut Invoke) {
        invoke.block = self.path(&invoke.block);
        for arg in &mut invoke.args {
            self.expr(&mut arg.actual);
        }
    }

    fn expr(&self, expr: &mut Expr) {
        match expr {
            Expr::Var(name) => {
                *name = match self.absolutes.get(name.as_str()) {
                    Some(symbol) => symbol.clone(),
                    None => self.path(name),
                };
            }
            Expr::Index { array, groups } => {
                *array = self.path(array);
                for group in groups {
                    group.subscripts.iter_mut().for_each(|e| self.expr(e));
                }
            }
            Expr::Not(e) | Expr::Neg(e) | Expr::Param(_, e) => self.expr(e),
            Expr::Call { args, .. } => args.iter_mut().for_each(|e| self.expr(e)),
            Expr::Binary { left, right, .. } => {
                self.expr(left);
                self.expr(right);
            }
            Expr::Shift { of, count, .. } => {
                self.expr(of);
                self.expr(count);
            }
            Expr::Invoke(invoke) => self.invoke(invoke),
            Expr::Through { db, subscripts, .. } => {
                // `DB15.DX[i * 4, j]` keeps the number: under the DB's symbol the
                // compiler leaves out the `L L#0; +D` of the DB's start, and with a
                // variable byte the range check of `DB16.DX[k, j]` (a real upload
                // round: two FCs compiled equal only with the numbers)
                if !matches!(&**db, Expr::Var(name) if block_of(name).is_some()) {
                    self.expr(db);
                }
                subscripts.iter_mut().for_each(|e| self.expr(e));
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

    /// `path` with its block segments named: the first (`DB15.total`,
    /// `FC12`) and a DB right after an FB (`FB315.DB15`); any other
    /// segment and every index stays.
    fn path(&self, path: &str) -> String {
        let mut out = String::with_capacity(path.len());
        let mut rest = path;
        let mut may_be_block = true;
        while !rest.is_empty() {
            let end = rest.find(['.', '[']).unwrap_or(rest.len());
            let (segment, tail) = rest.split_at(end);
            let symbol = self.segment(segment).filter(|_| may_be_block);
            out.push_str(symbol.as_deref().unwrap_or(segment));
            may_be_block = may_be_block
                && matches!(block_of(segment), Some((BlockKind::Fb, _)))
                && tail.starts_with('.');
            let next = separators(tail);
            out.push_str(&tail[..next]);
            rest = &tail[next..];
        }
        out
    }

    /// The symbol of block `segment` (`FC12`, `FB315`, `DB15`), quoted.
    fn segment(&self, segment: &str) -> Option<String> {
        let (kind, number) = block_of(segment)?;
        self.program.block_symbol(kind, number).map(|s| quoted(&s))
    }
}

/// The length of the indices and the dot that start `tail`, up to the
/// next segment.
fn separators(tail: &str) -> usize {
    let mut at = 0;
    while tail[at..].starts_with('[') {
        match tail[at..].find(']') {
            Some(close) => at += close + 1,
            None => return tail.len(),
        }
    }
    match tail[at..].starts_with('.') {
        true => at + 1,
        false => at,
    }
}

/// `FC12`, `FB315`, `DB15` as the block they spell.
fn block_of(segment: &str) -> Option<(BlockKind, u16)> {
    let kind = match segment.get(..2)? {
        "FC" => BlockKind::Fc,
        "FB" => BlockKind::Fb,
        "DB" => BlockKind::Db,
        _ => return None,
    };
    let digits = &segment[2..];
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((kind, digits.parse().ok()?))
}

fn quoted(symbol: &str) -> String {
    format!("\"{symbol}\"")
}

pub(crate) fn global_address(absolute: Absolute) -> GlobalAddress {
    let area = match absolute.memory {
        Memory::I => Area::I,
        Memory::Q => Area::Q,
        Memory::M => Area::M,
        Memory::Pi => Area::Pi,
        Memory::Pq => Area::Pq,
    };
    match absolute.width {
        Width::Bit => GlobalAddress::Bit {
            area,
            byte: absolute.byte,
            bit: absolute.bit,
        },
        width => GlobalAddress::Cell {
            area,
            width,
            offset: absolute.byte,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{Symbols, global_address};
    use crate::ast::{Arg, Expr, Flow, Invoke, Stmt};
    use crate::frame::{Absolute, Memory};
    use crate::machine::{DataMember, Program};
    use sclbench_mc7::{Area, BlockKind, GlobalAddress, Interface, Width};

    /// FB 7 `Conveyor`, DB 8 `ConveyorData`, FC 9 `Start`, M 1.0 `pump_on`.
    struct Named;

    impl Program for Named {
        fn interface(&self, _: BlockKind, _: u16) -> Option<Interface> {
            None
        }
        fn instance_fb(&self, _: u16) -> Option<u16> {
            None
        }
        fn data_block(&self, _: u16) -> Option<std::sync::Arc<[DataMember]>> {
            None
        }
        fn block_symbol(&self, kind: BlockKind, number: u16) -> Option<String> {
            match (kind, number) {
                (BlockKind::Fb, 7) => Some("Conveyor".into()),
                (BlockKind::Db, 8) => Some("ConveyorData".into()),
                (BlockKind::Fc, 9) => Some("Start".into()),
                _ => None,
            }
        }
        fn address_symbol(&self, address: GlobalAddress) -> Option<String> {
            let m10 = GlobalAddress::Bit {
                area: Area::M,
                byte: 1,
                bit: 0,
            };
            (address == m10).then(|| "pump_on".into())
        }
    }

    fn symbols() -> Symbols<'static> {
        let m10 = Absolute {
            memory: Memory::M,
            byte: 1,
            bit: 0,
            width: Width::Bit,
        };
        let symbol = Named
            .address_symbol(global_address(m10))
            .map(|s| format!("\"{s}\""));
        Symbols {
            program: &Named,
            absolutes: symbol.map(|s| ("M1.0".to_owned(), s)).into_iter().collect(),
        }
    }

    #[test]
    fn a_path_names_its_block_segments() {
        // (path, shown)
        let cases = [
            ("FC9", "\"Start\""),
            ("FB7.DB8", "\"Conveyor\".\"ConveyorData\""),
            ("DB8.total", "\"ConveyorData\".total"),
            ("DB8.a[3].DB8", "\"ConveyorData\".a[3].DB8"),
            ("DB8.s.x", "\"ConveyorData\".s.x"),
            ("DB5.total", "DB5.total"),
            ("STAT0", "STAT0"),
            ("FC12", "FC12"),
            ("FC9.DB8", "\"Start\".DB8"),
        ];
        let symbols = symbols();
        for (path, shown) in cases {
            assert_eq!(symbols.path(path), shown, "{path}");
        }
    }

    #[test]
    fn a_whole_db_access_keeps_the_db_number() {
        let mut expr = Expr::Through {
            db: Box::new(Expr::Var("DB8".into())),
            width: Width::Bit,
            subscripts: vec![Expr::Var("DB8.total".into()), Expr::Int(3)],
        };
        symbols().expr(&mut expr);
        assert_eq!(expr.to_string(), "DB8.DX[\"ConveyorData\".total, 3]");
    }

    #[test]
    fn a_statement_shows_the_symbols() {
        let mut stmt = Stmt::Assign {
            target: Expr::Var("M1.0".into()),
            value: Expr::Invoke(Invoke {
                block: "FC9".into(),
                conversion: None,
                args: vec![Arg {
                    formal: "x".into(),
                    actual: Expr::Var("DB8.total".into()),
                    flow: Flow::In,
                }],
            }),
        };
        symbols().stmt(&mut stmt);
        let Stmt::Assign { target, value } = stmt else {
            unreachable!("the statement stays an assignment")
        };
        assert_eq!(target, Expr::Var("\"pump_on\"".into()));
        let Expr::Invoke(invoke) = value else {
            unreachable!("the value stays a call")
        };
        assert_eq!(invoke.block, "\"Start\"");
        assert_eq!(
            invoke.args[0].actual,
            Expr::Var("\"ConveyorData\".total".into())
        );
    }
}
