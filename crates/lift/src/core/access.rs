//! How often a lifted block reads and writes each variable it names: an
//! agent naming variables leaves alone the ones no code touches, and a
//! variable only written, or only read, says something of what it is.

use crate::ast::{Block, Expr, Flow, Invoke, Stmt};
use sclbench_mc7::Width;
use std::collections::BTreeMap;

/// How often code reads and writes one variable.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReadWrite {
    pub reads: usize,
    pub writes: usize,
}

impl ReadWrite {
    /// One access of an actual passed as `flow`, or of a variable read
    /// (`In`) or assigned (`Out`).
    pub fn of(flow: Flow) -> ReadWrite {
        let (reads, writes) = match flow {
            Flow::In => (1, 0),
            Flow::Out => (0, 1),
            Flow::InOut => (1, 1),
        };
        ReadWrite { reads, writes }
    }

    pub fn add(&mut self, other: ReadWrite) {
        self.reads += other.reads;
        self.writes += other.writes;
    }

    pub fn is_zero(self) -> bool {
        self.reads == 0 && self.writes == 0
    }
}

impl Block {
    /// Every variable path the body names, with how often it is read and
    /// written. A path is written without indices (`tab.v` for `tab[i].v`)
    /// and an access counts once, for the whole path it names: a member's
    /// access is not one of its STRUCT. An assignment's target is written,
    /// an actual read, written or both as its formal's section says, a FOR
    /// counter read and written, the instance a call statement names
    /// (`STAT0(..)`, the callee's name for an FC) read and written, as the
    /// call reads and writes its data; everything else is read. A
    /// function's result is its name (`FC7 := ..`).
    pub fn accesses(&self) -> BTreeMap<String, ReadWrite> {
        let mut tally = Tally::default();
        tally.stmts(&self.body);
        tally.paths
    }

    /// Every access through a DB by address in the body (`DB15.DX[2, 1]`),
    /// in source order, each read or written as [`Self::accesses`] counts
    /// a variable standing there. Each one is also a read of the DB's name
    /// there (`DB15`), which it is not: the tools resolving the address
    /// tell the two apart.
    pub fn absolute_accesses(&self) -> Vec<Absolute<'_>> {
        let mut tally = Tally::default();
        tally.stmts(&self.body);
        tally.absolute
    }
}

/// An access through a DB by address: `db.DX[byte, bit]`, `db.DW[byte]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Absolute<'a> {
    /// The DB: `DB15`, a symbol, a BLOCK_DB parameter.
    pub db: &'a Expr,
    pub width: Width,
    pub subscripts: &'a [Expr],
    pub access: ReadWrite,
}

#[derive(Default)]
struct Tally<'a> {
    paths: BTreeMap<String, ReadWrite>,
    absolute: Vec<Absolute<'a>>,
}

impl<'a> Tally<'a> {
    fn add(&mut self, path: &str, access: ReadWrite) {
        let path = plain(path);
        if !path.is_empty() {
            self.paths.entry(path).or_default().add(access);
        }
    }

    fn stmts(&mut self, list: &'a [Stmt]) {
        list.iter().for_each(|s| self.stmt(s));
    }

    fn stmt(&mut self, s: &'a Stmt) {
        match s {
            Stmt::Assign { target, value } => {
                self.place(target, Flow::Out);
                self.read(value);
            }
            Stmt::If {
                cond,
                then,
                otherwise,
                ..
            } => {
                self.read(cond);
                self.stmts(then);
                self.stmts(otherwise.as_deref().unwrap_or_default());
            }
            Stmt::While { cond, body } => {
                self.read(cond);
                self.stmts(body);
            }
            Stmt::Repeat { body, until } => {
                self.stmts(body);
                self.read(until);
            }
            Stmt::For {
                counter,
                start,
                end,
                step,
                body,
            } => {
                self.add(counter, ReadWrite::of(Flow::InOut));
                [start, end, step].into_iter().for_each(|e| self.read(e));
                self.stmts(body);
            }
            Stmt::Case {
                selector,
                arms,
                otherwise,
            } => {
                self.read(selector);
                arms.iter().for_each(|arm| self.stmts(&arm.body));
                self.stmts(otherwise.as_deref().unwrap_or_default());
            }
            Stmt::Call(invoke) => {
                self.add(&invoke.block, ReadWrite::of(Flow::InOut));
                self.args(invoke);
            }
            Stmt::Exit | Stmt::Continue | Stmt::Return | Stmt::Goto(_) | Stmt::Label(_) => {}
        }
    }

    fn args(&mut self, invoke: &'a Invoke) {
        for arg in &invoke.args {
            self.place(&arg.actual, arg.flow);
        }
    }

    /// `e` accessed as `flow` says when it is a variable or an element of
    /// one, its subscripts read; any other expression is read.
    fn place(&mut self, e: &'a Expr, flow: Flow) {
        match e {
            Expr::Var(name) => self.add(name, ReadWrite::of(flow)),
            Expr::Index { array, groups } => {
                let path = groups
                    .iter()
                    .fold(array.clone(), |path, group| path + group.member.as_str());
                self.add(&path, ReadWrite::of(flow));
                groups
                    .iter()
                    .flat_map(|group| &group.subscripts)
                    .for_each(|sub| self.read(sub));
            }
            Expr::Through {
                db,
                width,
                subscripts,
            } => {
                self.absolute.push(Absolute {
                    db,
                    width: *width,
                    subscripts,
                    access: ReadWrite::of(flow),
                });
                self.read(db);
                subscripts.iter().for_each(|sub| self.read(sub));
            }
            other => self.read(other),
        }
    }

    fn read(&mut self, e: &'a Expr) {
        match e {
            Expr::Var(_) | Expr::Index { .. } | Expr::Through { .. } => self.place(e, Flow::In),
            Expr::Not(of) | Expr::Neg(of) | Expr::Param(_, of) => self.read(of),
            Expr::Call { args, .. } => args.iter().for_each(|arg| self.read(arg)),
            Expr::Binary { left, right, .. } => {
                self.read(left);
                self.read(right);
            }
            Expr::Shift { of, count, .. } => {
                self.read(of);
                self.read(count);
            }
            Expr::Invoke(invoke) => self.args(invoke),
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
}

/// `tab[i, 2].v` as `tab.v`: the elements of an ARRAY share a name.
fn plain(path: &str) -> String {
    let mut depth = 0usize;
    path.chars()
        .filter(|&c| {
            match c {
                '[' => depth += 1,
                ']' => depth = depth.saturating_sub(1),
                _ => return depth == 0,
            }
            false
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{ReadWrite, plain};
    use crate::ast::{Arg, BinOp, Block, Expr, Flow, Head, Invoke, Options, Stmt, Subscripts};
    use sclbench_mc7::Width;

    fn var(name: &str) -> Expr {
        Expr::Var(name.into())
    }

    fn arg(formal: &str, actual: Expr, flow: Flow) -> Arg {
        Arg {
            formal: formal.into(),
            actual,
            flow,
        }
    }

    fn block(body: Vec<Stmt>) -> Block {
        Block {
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
        }
    }

    /// Targets are written, actuals as their formals say, a FOR counter
    /// and a called instance both ways, the rest read; an element counts
    /// for its array, a member for itself alone.
    #[test]
    fn accesses_are_counted_by_where_a_variable_stands() {
        let element = Expr::Index {
            array: "tab".into(),
            groups: vec![Subscripts {
                subscripts: vec![var("i")],
                member: ".v".into(),
            }],
        };
        let sum = Expr::Binary {
            op: BinOp::Add,
            left: Box::new(var("rec.speed")),
            right: Box::new(var("M2.0")),
        };
        let body = vec![
            Stmt::Assign {
                target: element,
                value: sum,
            },
            Stmt::For {
                counter: "i".into(),
                start: Expr::Int(1),
                end: var("n"),
                step: Expr::Int(1),
                body: vec![Stmt::Call(Invoke {
                    block: "FC9".into(),
                    conversion: None,
                    args: vec![
                        arg("a", var("x"), Flow::In),
                        arg("b", var("y"), Flow::Out),
                        arg("c", var("z"), Flow::InOut),
                    ],
                })],
            },
            Stmt::Call(Invoke {
                block: "STAT0".into(),
                conversion: None,
                args: vec![arg("IN0", var("rec"), Flow::In)],
            }),
            Stmt::Assign {
                target: var("FC7"),
                value: var("x"),
            },
        ];
        let rw = |reads, writes| ReadWrite { reads, writes };
        // (path, reads, writes)
        let want = [
            ("FC7", rw(0, 1)),
            ("FC9", rw(1, 1)),
            ("M2.0", rw(1, 0)),
            ("STAT0", rw(1, 1)),
            ("i", rw(2, 1)),
            ("n", rw(1, 0)),
            ("rec", rw(1, 0)),
            ("rec.speed", rw(1, 0)),
            ("tab.v", rw(0, 1)),
            ("x", rw(2, 0)),
            ("y", rw(0, 1)),
            ("z", rw(1, 1)),
        ];
        let got = block(body).accesses();
        let got = got
            .iter()
            .map(|(p, c)| (p.as_str(), *c))
            .collect::<Vec<_>>();
        assert_eq!(got, want);
    }

    /// An access by address is read or written where it stands, and reads
    /// the DB's name as it always did.
    #[test]
    fn absolute_accesses_are_read_or_written_where_they_stand() {
        let through = |byte| Expr::Through {
            db: Box::new(var("DB15")),
            width: Width::Bit,
            subscripts: vec![Expr::Int(byte), Expr::Int(1)],
        };
        let body = vec![
            Stmt::Assign {
                target: through(2),
                value: Expr::Not(Box::new(through(4))),
            },
            Stmt::Call(Invoke {
                block: "FC9".into(),
                conversion: None,
                args: vec![arg("q", through(6), Flow::InOut)],
            }),
        ];
        let block = block(body);
        let rw = |reads, writes| ReadWrite { reads, writes };
        let got = block
            .absolute_accesses()
            .iter()
            .map(|a| (a.subscripts[0].clone(), a.access))
            .collect::<Vec<_>>();
        let want = [
            (Expr::Int(2), rw(0, 1)),
            (Expr::Int(4), rw(1, 0)),
            (Expr::Int(6), rw(1, 1)),
        ];
        assert_eq!(got, want);
        assert_eq!(block.accesses().get("DB15"), Some(&rw(3, 0)));
    }

    #[test]
    fn a_path_drops_its_indices() {
        // (path, plain)
        let cases = [
            ("tab[i, 2].v", "tab.v"),
            ("a[b[1]].c[2]", "a.c"),
            ("DB15.STAT3", "DB15.STAT3"),
            ("M2.0", "M2.0"),
        ];
        for (path, want) in cases {
            assert_eq!(plain(path), want, "{path}");
        }
    }
}
