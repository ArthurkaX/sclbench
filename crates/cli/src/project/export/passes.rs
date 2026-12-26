//! Where the code passes one STRUCT into another: a call's actual to a
//! STRUCT formal, a block move (`SFC20`, `BLKMOV`) from one to the other,
//! an assignment of the whole STRUCT. Two places laid out alike only may
//! mean different things (two setpoint records of four REALs); two places
//! passed into each other hold the same data, so a name carries over
//! (holdout D: the global DB's pump records passed to the pump group FB's
//! IN_OUT, copied there into its statics and passed on to the pump FB).
//!
//! An actual is read as the caller shows it (`DB201.STAT28`, a symbol's
//! `"Data".Pump1`, the caller's own `#Pump1` or a view of it) and looked up
//! among the variables of the blocks [`super::layouts`] reads: an instance
//! DB's member is its FB's variable. One that names no STRUCT of them
//! (an absolute access, an element of an array) gives no link.

use super::layouts::{Link, Place};
use crate::project::{
    call_sites::{ActualsFrom, CallSite},
    variables::Variable,
};
use sclbench_lift::{Block, DeclType, Expr, VarDecl};
use std::collections::BTreeMap;

/// The system functions that copy a block of memory: SFC 20 under its
/// number and its name.
const BLOCK_MOVES: [&str; 2] = ["SFC20", "BLKMOV"];

/// The variables of the blocks whose STRUCTs are places, and the names an
/// actual may give a block by.
pub(super) struct Resolver<'a> {
    /// Each block's variables, by block name (`FB10`, `DB20`).
    pub vars: BTreeMap<&'a str, &'a [Variable]>,
    /// The block each symbol names, by the symbol in upper case.
    pub symbols: &'a BTreeMap<String, String>,
    /// The FB of each instance DB, both by name (`DB30` → `FB10`).
    pub instances: BTreeMap<String, String>,
}

impl Resolver<'_> {
    /// The STRUCT or variable `text` names in block `context`: `DB20.STAT1`,
    /// `"Data".rec`, `#rec` or `rec` of the context itself.
    pub(super) fn place(&self, context: &str, text: &str) -> Option<Place> {
        let text = text.trim().trim_start_matches('#');
        let (block, path) = if let Some(quoted) = text.strip_prefix('"') {
            let (symbol, rest) = quoted.split_once('"')?;
            let block = self.symbols.get(&symbol.to_ascii_uppercase())?;
            (block.clone(), rest.strip_prefix('.')?)
        } else {
            match text.split_once('.') {
                Some((head, rest)) if is_db(head) => (head.to_ascii_uppercase(), rest),
                _ => (context.to_owned(), text),
            }
        };
        let block = self.instances.get(&block).cloned().unwrap_or(block);
        let path = path.trim_start_matches('#');
        let found = self
            .vars
            .get(block.as_str())?
            .iter()
            .find(|v| v.name.eq_ignore_ascii_case(path) || v.var.eq_ignore_ascii_case(path))?;
        Some(Place {
            block,
            path: found.name.clone(),
        })
    }

    /// The links the calls of `callers` give: each actual against the
    /// formal it is passed to.
    pub(super) fn call_links(&self, callers: &BTreeMap<String, Vec<CallSite>>) -> Vec<Link> {
        let mut links = Vec::new();
        for (callee, sites) in callers {
            for site in sites {
                for arg in site.args.iter().flatten() {
                    let Some(formal) = self.place(callee, &arg.formal) else {
                        continue;
                    };
                    let actual = self.place(&site.caller, &arg.actual).or_else(|| {
                        // a padded view's member (SCL) is the caller's; an
                        // absolute access's (STL) names its DB
                        let member = arg.member.as_deref()?;
                        match site.from {
                            ActualsFrom::Scl => self.place(&site.caller, member),
                            _ => self.place("", member),
                        }
                    });
                    let Some(actual) = actual else {
                        continue;
                    };
                    let via = site
                        .instance
                        .as_ref()
                        .map_or(String::new(), |i| format!(" via {i}"));
                    links.push(Link {
                        a: actual,
                        b: formal,
                        why: format!(
                            "{} calls {callee}{via} ({} := {})",
                            site.caller, arg.formal, arg.actual
                        ),
                    });
                }
            }
        }
        links
    }

    /// The links the lifted SCL of `block` gives: a block move from one
    /// STRUCT to another, a STRUCT assigned whole.
    pub(super) fn code_links(&self, block: &str, ast: &Block) -> Vec<Link> {
        let views = views(ast);
        let place = |e: &Expr| match e {
            Expr::Var(name) => self.place(block, &seen_through(&views, name)),
            _ => None,
        };
        let mut links = Vec::new();
        for invoke in ast.invokes() {
            if !BLOCK_MOVES
                .iter()
                .any(|m| invoke.block.eq_ignore_ascii_case(m))
            {
                continue;
            }
            let arg = |formal: &str| {
                invoke
                    .args
                    .iter()
                    .find(|a| a.formal.eq_ignore_ascii_case(formal))
            };
            let (Some(src), Some(dst)) = (arg("SRCBLK"), arg("DSTBLK")) else {
                continue;
            };
            if let (Some(a), Some(b)) = (place(&src.actual), place(&dst.actual)) {
                links.push(Link {
                    a,
                    b,
                    why: format!(
                        "{block} moves it ({}(SRCBLK := {}, DSTBLK := {}))",
                        invoke.block, src.actual, dst.actual
                    ),
                });
            }
        }
        for (target, value) in ast.assignments() {
            if let (Some(a), Some(b)) = (place(value), place(target)) {
                links.push(Link {
                    a,
                    b,
                    why: format!("{block} assigns it whole ({target} := {value})"),
                });
            }
        }
        links
    }
}

/// `DB20`, `db7`: a DB by its number.
fn is_db(text: &str) -> bool {
    let upper = text.to_ascii_uppercase();
    upper
        .strip_prefix("DB")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The variable each AT view of `ast` overlays, by the view's name.
fn views(ast: &Block) -> BTreeMap<&str, &str> {
    fn add<'a>(decls: &'a [VarDecl], found: &mut BTreeMap<&'a str, &'a str>) {
        for d in decls {
            if let Some(at) = &d.at {
                found.insert(&d.name, at);
            }
            if let DeclType::Struct { members, .. } = &d.ty {
                add(members, found);
            }
        }
    }
    let mut found = BTreeMap::new();
    for decls in [
        &ast.inputs,
        &ast.outputs,
        &ast.in_outs,
        &ast.statics,
        &ast.temps,
    ] {
        add(decls, &mut found);
    }
    found
}

/// `name` with a view at its root replaced by what the view overlays: a
/// lifted block copies a STRUCT through a view of another when the two
/// lie apart (`rec_view := cur`).
fn seen_through(views: &BTreeMap<&str, &str>, name: &str) -> String {
    let (root, rest) = match name.split_once('.') {
        Some((root, rest)) => (root, Some(rest)),
        None => (name, None),
    };
    match (views.get(root), rest) {
        (Some(at), Some(rest)) => format!("{at}.{rest}"),
        (Some(at), None) => (*at).to_owned(),
        (None, _) => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::call_sites::CallArg;
    use sclbench_lift::{Arg, Flow, Head, Invoke, Options, Stmt};

    fn var(path: &str, name: &str, section: &'static str, ty: &str) -> Variable {
        Variable {
            var: path.to_owned(),
            section,
            declared: path.to_owned(),
            name: name.to_owned(),
            ty: ty.to_owned(),
            named_by: None,
        }
    }

    fn place(block: &str, path: &str) -> Place {
        Place {
            block: block.to_owned(),
            path: path.to_owned(),
        }
    }

    /// A DB with two records, an FB with an IN_OUT record and a static one.
    fn program() -> (Vec<Variable>, Vec<Variable>) {
        let db = vec![
            var("STAT0", "Rec1", "VAR", "STRUCT"),
            var("STAT0.STAT1", "Rec1.STAT1", "VAR", "BOOL"),
            var("STAT0.STAT2", "Rec1.STAT2", "VAR", "INT"),
            var("STAT3", "STAT3", "VAR", "STRUCT"),
            var("STAT3.STAT4", "STAT3.STAT4", "VAR", "BOOL"),
            var("STAT3.STAT5", "STAT3.STAT5", "VAR", "INT"),
        ];
        let fb = vec![
            var("IO0", "Cur", "VAR_IN_OUT", "STRUCT"),
            var("IO0.IO1", "Cur.IO1", "VAR_IN_OUT", "BOOL"),
            var("IO0.IO2", "Cur.IO2", "VAR_IN_OUT", "INT"),
            var("STAT3", "Copy", "VAR", "STRUCT"),
            var("STAT3.STAT4", "Copy.STAT4", "VAR", "BOOL"),
            var("STAT3.STAT5", "Copy.STAT5", "VAR", "INT"),
        ];
        (db, fb)
    }

    fn resolver<'a>(
        db: &'a [Variable],
        fb: &'a [Variable],
        symbols: &'a BTreeMap<String, String>,
    ) -> Resolver<'a> {
        Resolver {
            vars: BTreeMap::from([("DB20", db), ("FB10", fb)]),
            symbols,
            instances: BTreeMap::from([("DB30".to_owned(), "FB10".to_owned())]),
        }
    }

    #[test]
    fn an_actual_is_found_by_db_symbol_instance_or_own_name() {
        let (db, fb) = program();
        let symbols = BTreeMap::from([("DATA".to_owned(), "DB20".to_owned())]);
        let r = resolver(&db, &fb, &symbols);
        // (context, text, place)
        let cases = [
            ("OB1", "DB20.Rec1", Some(("DB20", "Rec1"))),
            ("OB1", "db20.STAT0", Some(("DB20", "Rec1"))),
            ("OB1", "\"Data\".STAT3", Some(("DB20", "STAT3"))),
            ("OB1", "\"data\".rec1", Some(("DB20", "Rec1"))),
            // an instance DB's member is its FB's variable
            ("OB1", "DB30.Copy", Some(("FB10", "Copy"))),
            ("FB10", "#Cur", Some(("FB10", "Cur"))),
            ("FB10", "Copy", Some(("FB10", "Copy"))),
            ("OB1", "DB20.DBX 0.0", None),
            ("OB1", "\"Other\".Rec1", None),
            ("OB1", "DB21.Rec1", None),
            ("FB10", "Rec1", None),
        ];
        for (context, text, want) in cases {
            let want = want.map(|(b, p)| place(b, p));
            assert_eq!(r.place(context, text), want, "{context} {text}");
        }
    }

    #[test]
    fn a_call_links_each_actual_with_its_formal() {
        let (db, fb) = program();
        let symbols = BTreeMap::new();
        let r = resolver(&db, &fb, &symbols);
        let arg = |formal: &str, actual: &str, member: Option<&str>| CallArg {
            formal: formal.to_owned(),
            actual: actual.to_owned(),
            member: member.map(str::to_owned),
        };
        let mut stl = CallSite::new(
            Some("DB30".to_owned()),
            Some(vec![
                arg("Cur", "DB20.Rec1", None),
                arg("IN0", "M 1.0", None),
            ]),
            ActualsFrom::Stl,
        );
        stl.caller = "OB1".to_owned();
        // a lifted caller passing its static through a padded view
        let mut scl = CallSite::new(
            Some("#inst".to_owned()),
            Some(vec![arg("Cur", "Copy_view", Some("STAT3"))]),
            ActualsFrom::Scl,
        );
        scl.caller = "FB10".to_owned();
        let callers = BTreeMap::from([("FB10".to_owned(), vec![stl, scl])]);
        let got: Vec<_> = r
            .call_links(&callers)
            .into_iter()
            .map(|l| (l.a, l.b, l.why))
            .collect();
        assert_eq!(
            got,
            [
                (
                    place("DB20", "Rec1"),
                    place("FB10", "Cur"),
                    "OB1 calls FB10 via DB30 (Cur := DB20.Rec1)".to_owned()
                ),
                (
                    place("FB10", "Copy"),
                    place("FB10", "Cur"),
                    "FB10 calls FB10 via #inst (Cur := Copy_view)".to_owned()
                ),
            ]
        );
    }

    fn decl(name: &str, at: Option<&str>) -> VarDecl {
        VarDecl {
            name: name.to_owned(),
            ty: DeclType::Named("INT".to_owned()),
            init: None,
            at: at.map(str::to_owned),
            comment: None,
        }
    }

    #[test]
    fn a_block_move_and_a_whole_assignment_are_links() {
        let (db, fb) = program();
        let symbols = BTreeMap::from([("DATA".to_owned(), "DB20".to_owned())]);
        let r = resolver(&db, &fb, &symbols);
        let v = |name: &str| Expr::Var(name.to_owned());
        let blkmov = Invoke {
            block: "SFC20".to_owned(),
            conversion: None,
            args: vec![
                Arg {
                    formal: "SRCBLK".to_owned(),
                    actual: v("\"Data\".Rec1"),
                    flow: Flow::In,
                },
                Arg {
                    formal: "DSTBLK".to_owned(),
                    actual: v("\"Data\".STAT3"),
                    flow: Flow::Out,
                },
            ],
        };
        let ast = Block {
            name: "FB10".to_owned(),
            head: Head::FunctionBlock,
            inputs: Vec::new(),
            outputs: Vec::new(),
            in_outs: Vec::new(),
            statics: vec![decl("Copy_view", Some("Copy"))],
            temps: Vec::new(),
            labels: Vec::new(),
            body: vec![
                Stmt::Call(blkmov),
                Stmt::Assign {
                    target: v("Copy_view"),
                    value: v("Cur"),
                },
                // a member, not the whole STRUCT: a leaf of no layout
                Stmt::Assign {
                    target: v("Copy.STAT4"),
                    value: v("Cur.IO1"),
                },
            ],
            options: Options::default(),
            debug_signs: Vec::new(),
        };
        let got: Vec<_> = r
            .code_links("FB10", &ast)
            .into_iter()
            .map(|l| (l.a, l.b, l.why))
            .collect();
        assert_eq!(
            got,
            [
                (
                    place("DB20", "Rec1"),
                    place("DB20", "STAT3"),
                    "FB10 moves it (SFC20(SRCBLK := \"Data\".Rec1, DSTBLK := \"Data\".STAT3))"
                        .to_owned()
                ),
                (
                    place("FB10", "Cur"),
                    place("FB10", "Copy"),
                    "FB10 assigns it whole (Copy_view := Cur)".to_owned()
                ),
                (
                    place("FB10", "Cur.IO1"),
                    place("FB10", "Copy.STAT4"),
                    "FB10 assigns it whole (Copy.STAT4 := Cur.IO1)".to_owned()
                ),
            ]
        );
    }
}
