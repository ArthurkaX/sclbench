//! Which moved DB a copied block may reach without naming it: the DB its
//! caller left open (an STL FC reading `L DBW 18` after its caller's
//! `OPN DB 220; UC FC 5`), the DI of an FC's caller, a DB a caller passes
//! for a BLOCK_DB formal (`OPN #dbp`). Followed from every input over the
//! calls the copies' code shows; a source, or a copy whose code the build
//! does not read, is taken to enter every block it names with any moved DB
//! it names, its own instance DBs, or one its text computes
//! (`WORD_TO_BLOCK_DB`). docs/DESIGN.md "Edits".

use super::order::Input;
use crate::project::stl::stl_members::{CallSite, Callee, Code, DbReach, DbRegister, InDb};
use std::collections::{BTreeMap, BTreeSet};

/// A DB that may come into a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Came {
    Db(u16),
    /// One the code does not show (`OPN DB [LW 4]`, `WORD_TO_BLOCK_DB`).
    NotShown,
}

/// What may come in, each with how it came, as the report says it
/// ("OB1 leaves open"): the first way found.
type Comes = BTreeMap<Came, String>;

/// What a block may be entered with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Inflow {
    db: Comes,
    di: Comes,
    /// For any of its BLOCK_DB formals.
    passed: Comes,
}

/// The facts of the program the inflow is followed over.
pub(super) struct Program<'a> {
    pub inputs: &'a [Input],
    /// Whether an input is copied (its code compiled against the old DB).
    pub copied: &'a dyn Fn(&Input) -> bool,
    /// The copies' code, by block.
    pub codes: &'a BTreeMap<String, Code>,
    /// The DBs an edit moves the variables of, by number.
    pub moved: &'a BTreeSet<u16>,
    /// The instance DBs of each FB.
    pub instances: &'a BTreeMap<String, Vec<String>>,
    /// Whether a source's text opens a DB its code computes.
    pub computes_db: &'a dyn Fn(&Input) -> bool,
}

/// What of a copy's code reaches a moved DB, its entry resolved.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Reading {
    /// Its reaches, a DB it was entered with put as the DB that comes in
    /// (none when no moved DB does).
    pub reaches: Vec<DbReach>,
    /// The moved DBs it reaches without naming them.
    pub comes: BTreeSet<u16>,
    /// Whether a DB the code does not show comes in.
    pub any: bool,
}

/// The reading of each copy with code.
pub(super) fn readings(program: &Program<'_>) -> BTreeMap<String, Reading> {
    let inflows = inflows(program);
    let empty = Inflow::default();
    (program.codes.iter())
        .map(|(block, code)| {
            let inflow = inflows.get(block).unwrap_or(&empty);
            (block.clone(), reading(code, inflow))
        })
        .collect()
}

fn reading(code: &Code, inflow: &Inflow) -> Reading {
    let mut out = Reading::default();
    for reach in &code.reaches {
        let (comes, through) = match &reach.db {
            InDb::Number(_) | InDb::NotKnown => {
                out.reaches.push(reach.clone());
                continue;
            }
            InDb::AtEntry(DbRegister::Db) => (&inflow.db, String::new()),
            InDb::AtEntry(DbRegister::Di) => (&inflow.di, String::new()),
            InDb::Formal(formal) => (&inflow.passed, format!(" through #{formal}")),
        };
        for (came, how) in comes {
            let (db, shown) = match came {
                Came::Db(n) => {
                    out.comes.insert(*n);
                    let shown = format!("{}{through} in DB{n}, which {how}", reach.shown);
                    (InDb::Number(*n), shown)
                }
                Came::NotShown => {
                    out.any = true;
                    let shown = format!("{}{through} in the DB {how}", reach.shown);
                    (InDb::NotKnown, shown)
                }
            };
            out.reaches.push(DbReach {
                db,
                bits: reach.bits.clone(),
                shown,
            });
        }
    }
    out
}

/// What each input may be entered with, to a fixpoint over the calls.
fn inflows(program: &Program<'_>) -> BTreeMap<String, Inflow> {
    let mut inflows: BTreeMap<String, Inflow> = BTreeMap::new();
    loop {
        let mut next = inflows.clone();
        for input in program.inputs {
            let own = inflows.get(&input.block).cloned().unwrap_or_default();
            let code = (program.copied)(input)
                .then(|| program.codes.get(&input.block))
                .flatten();
            let mut covered = BTreeSet::new();
            if let Some(code) = code {
                for site in &code.calls {
                    let entered = entered(program, &input.block, &own, site);
                    match &site.callee {
                        Callee::Block(callee) => {
                            covered.insert(callee.clone());
                            merge(next.entry(callee.clone()).or_default(), &entered);
                        }
                        Callee::Indirect => {
                            for other in program.inputs {
                                merge(next.entry(other.block.clone()).or_default(), &entered);
                            }
                        }
                        // the FB of the multi-instance is among the names
                        Callee::Multi => {}
                    }
                }
            }
            // a DB or a UDT names blocks (its FB, its UDTs) but runs none
            if !runs(&input.block) {
                continue;
            }
            let bag = bag(program, input, &own);
            let all = Inflow {
                db: bag.clone(),
                di: bag.clone(),
                passed: bag,
            };
            for callee in input.needs.iter().filter(|n| !covered.contains(*n)) {
                let mut entered = all.clone();
                if input.file.is_some() && callee.starts_with("FB") {
                    entered.di = source_di(program, &input.block, callee, &own);
                }
                merge(next.entry(callee.clone()).or_default(), &entered);
            }
        }
        if next == inflows {
            return inflows;
        }
        inflows = next;
    }
}

/// What a call enters its callee with, resolved through the caller's own
/// inflow.
fn entered(program: &Program<'_>, caller: &str, own: &Inflow, site: &CallSite) -> Inflow {
    let resolve = |dbs: &BTreeSet<InDb>, verb: &str| {
        let mut comes = Comes::new();
        for db in dbs {
            match db {
                InDb::Number(n) if program.moved.contains(n) => {
                    add(&mut comes, Came::Db(*n), || format!("{caller} {verb}"));
                }
                InDb::Number(_) => {}
                InDb::AtEntry(DbRegister::Db) => extend(&mut comes, &own.db),
                InDb::AtEntry(DbRegister::Di) => {
                    extend(&mut comes, &own.di);
                    for n in moved_instances(program, caller) {
                        add(&mut comes, Came::Db(n), || {
                            format!("{caller} runs with as its instance")
                        });
                    }
                }
                InDb::Formal(_) => extend(&mut comes, &own.passed),
                InDb::NotKnown => add(&mut comes, Came::NotShown, || {
                    format!("{caller} opens, which its code does not show")
                }),
            }
        }
        comes
    };
    Inflow {
        db: resolve(&site.db, "leaves open"),
        di: resolve(&site.di, "leaves open"),
        passed: resolve(&site.passed, "passes"),
    }
}

/// What a block whose calls the build does not follow (a source, a copy
/// without code, a multi-instance) may enter a block it names with.
fn bag(program: &Program<'_>, input: &Input, own: &Inflow) -> Comes {
    let mut comes = Comes::new();
    let caller = &input.block;
    for name in &input.needs {
        if let Some(n) = db_number(name).filter(|n| program.moved.contains(n)) {
            add(&mut comes, Came::Db(n), || {
                format!("{caller} names and may leave open")
            });
        }
    }
    for n in moved_instances(program, caller) {
        add(&mut comes, Came::Db(n), || {
            format!("{caller} runs with as its instance")
        });
    }
    if input.file.is_some() && !(program.copied)(input) && (program.computes_db)(input) {
        add(&mut comes, Came::NotShown, || {
            format!("{caller} opens with WORD_TO_BLOCK_DB")
        });
    }
    for came in [&own.db, &own.di, &own.passed] {
        extend(&mut comes, came);
    }
    comes
}

/// What a source enters FB `callee` with in DI: SCL opens DI only by a
/// call, `CALL FB 3, DB 30` with the FB's instance, a multi-instance with
/// the source's own (or what its caller entered it with), never a global
/// DB it names.
fn source_di(program: &Program<'_>, caller: &str, callee: &str, own: &Inflow) -> Comes {
    let mut comes = Comes::new();
    for n in moved_instances(program, callee) {
        add(&mut comes, Came::Db(n), || {
            format!("{caller} calls {callee} with")
        });
    }
    for n in moved_instances(program, caller) {
        add(&mut comes, Came::Db(n), || {
            format!("{caller} runs with as its instance")
        });
    }
    extend(&mut comes, &own.di);
    comes
}

/// Whether `block` holds code that may enter another: an OB, an FC, an FB.
fn runs(block: &str) -> bool {
    ["OB", "FC", "FB"]
        .iter()
        .any(|kind| block.starts_with(kind))
}

fn moved_instances(program: &Program<'_>, fb: &str) -> Vec<u16> {
    (program.instances.get(fb).into_iter().flatten())
        .filter_map(|db| db_number(db))
        .filter(|n| program.moved.contains(n))
        .collect()
}

fn db_number(name: &str) -> Option<u16> {
    name.strip_prefix("DB")?.parse().ok()
}

fn add(comes: &mut Comes, came: Came, how: impl FnOnce() -> String) {
    comes.entry(came).or_insert_with(how);
}

fn extend(comes: &mut Comes, more: &Comes) {
    for (came, how) in more {
        comes.entry(*came).or_insert_with(|| how.clone());
    }
}

fn merge(into: &mut Inflow, more: &Inflow) {
    extend(&mut into.db, &more.db);
    extend(&mut into.di, &more.di);
    extend(&mut into.passed, &more.passed);
}

#[cfg(test)]
mod tests;
