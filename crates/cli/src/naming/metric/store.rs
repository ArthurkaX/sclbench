//! The items of one `.sclb` as `name_metric.py` reads them through
//! `symbols --json` and `vars --json`: every symbol and every FC, FB and DB
//! by its address, and the variables of each FC, FB and global DB, each
//! with the name shown and the newest proposal waiting, else the name the
//! layer accepted (a variant's name stays its own once it is accepted).

use super::{Entry, ItemKey, Kind, StoreNames};
use crate::project::{
    names::SYMBOLS,
    variables::Variable,
    view::{NameRow, NameStatus, ProgramView, ProjectView},
};
use crate::symbols::{symbol_key, symbol_type};
use sclbench_s7p::BlockType;
use std::{collections::HashMap, path::Path};

/// The newest proposal waiting per program, block and variable.
type Waiting = HashMap<(String, String, String), NameRow>;

/// The items of the store at `path`, under its accepted names.
pub fn read_store(path: &Path) -> Result<StoreNames, String> {
    let view = ProjectView::open(path)?;
    let mut waiting = Waiting::new();
    for row in view.names(NameStatus::Proposed)? {
        let at = (
            row.var.program.clone(),
            row.var.block.clone(),
            row.var.var.clone(),
        );
        match waiting.get(&at) {
            Some(newer) if newer.id > row.id => {}
            _ => {
                waiting.insert(at, row);
            }
        }
    }
    let mut out = StoreNames::default();
    for program in &view.programs {
        read_program(program, &waiting, &mut out);
    }
    Ok(out)
}

fn read_program(program: &ProgramView, waiting: &Waiting, out: &mut StoreNames) {
    let proposal = |block: &str, var: &str| {
        waiting.get(&(program.id().to_owned(), block.to_owned(), var.to_owned()))
    };
    let entry = |ty: &str, shown: &str, row: Option<&NameRow>| Entry {
        ty: ty.to_owned(),
        shown: shown.to_owned(),
        proposed: row.map_or_else(String::new, |r| last_segment(&r.name).to_owned()),
        comment: row.map_or_else(String::new, |r| r.comment.clone()),
    };
    // a name accepted from the layer is the variant's own as a waiting one is
    let named = |ty: &str, v: &Variable, row: Option<&NameRow>, comment: &str| {
        let mut found = entry(ty, last_segment(&v.name), row);
        if let (None, Some(given)) = (row, given_name(&v.declared, &v.name)) {
            found.proposed = given.to_owned();
            found.comment = comment.to_owned();
        }
        found
    };
    for s in program.symbols() {
        let v = &s.variable;
        let mut found = named(&v.ty, v, proposal(SYMBOLS, &v.var), &s.comment);
        found.shown = v.name.clone();
        out.insert(ItemKey::new(Kind::of_address(&v.var), v.var.clone()), found);
    }
    let blocks = program
        .entries()
        .filter(|e| matches!(e.kind, BlockType::Fc | BlockType::Fb | BlockType::Db));
    // every FC, FB and DB is a symbol, one the table has or not (`symbols`)
    for e in blocks.clone() {
        if let Some(key) = symbol_key(&e.name) {
            let found = entry(symbol_type(&key), &key, proposal(SYMBOLS, &key));
            out.insert(ItemKey::new(Kind::Block, key), found);
        }
    }
    for e in blocks {
        // an instance DB has no variables of its own: its FB's are named
        for v in program.variables(&e.name).unwrap_or_default() {
            let comment = program.comment(&e.name, &v.var);
            let found = named(&v.ty, &v, proposal(&e.name, &v.var), comment);
            out.insert(
                ItemKey::new(Kind::Var, format!("{}.{}", e.name, v.var)),
                found,
            );
        }
    }
}

/// The name the layer gave an item, from the name it shows and the one its
/// project declares: none where they end alike (a STRUCT member keeps its
/// own while its parent was named).
pub fn given_name<'a>(declared: &str, shown: &'a str) -> Option<&'a str> {
    let given = last_segment(shown);
    (given != last_segment(declared)).then_some(given)
}

fn last_segment(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}
