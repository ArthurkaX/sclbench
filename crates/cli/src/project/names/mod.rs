//! The name layer of a `.sclb`: the accepted names of its programs and
//! the ids of its accepted and proposed names, read from the store.

pub mod globals;
pub(in crate::project) mod interface_diff;
pub(crate) mod matching;
pub(in crate::project) mod moved;
pub mod name_check;
pub mod name_counts;
pub(crate) mod names_from;
pub mod offline_names;
pub mod scope_variables;
pub(crate) mod several;
pub(in crate::project) mod symbol_overlap;
pub(in crate::project) mod symbol_sdf;
use sclbench_db::{NameStatus, Store};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub use super::core::naming::{
    InstanceNames, LayerSymbol, NONE, Names, RootName, SYMBOL, SYMBOLS, one_line, plain_path,
    rename_root,
};
/// The accepted names of every program of the `.sclb` at `path`, by block
/// folder id; none for a project folder.
pub fn accepted(path: &Path) -> Result<BTreeMap<String, Names>, String> {
    accepted_among(path, None)
}

/// The accepted names of the `.sclb` among the ids `only`, when given:
/// the names as they were when those were the accepted ones.
pub fn accepted_among(
    path: &Path,
    only: Option<&BTreeSet<i64>>,
) -> Result<BTreeMap<String, Names>, String> {
    if !crate::project::is_store(path) {
        return Ok(BTreeMap::new());
    }
    let store = Store::open(path).map_err(|e| e.to_string())?;
    // a name accepted then may be replaced by now
    let mut rows = store.names(None).map_err(|e| e.to_string())?;
    rows.retain(|row| match only {
        None => matches!(row.status, NameStatus::Accepted | NameStatus::Replaced),
        Some(ids) => ids.contains(&row.id),
    });
    if only.is_some() {
        rows.iter_mut()
            .for_each(|row| row.status = NameStatus::Accepted);
    }
    let mut programs = BTreeMap::new();
    for row in &rows {
        programs
            .entry(row.var.program.clone())
            .or_insert_with(|| Names::of_rows(&rows, &row.var.program, &[NameStatus::Accepted]));
    }
    Ok(programs)
}

/// The ids of the names accepted and the proposals waiting, for a view
/// that shows the proposals as if accepted (a later one over an earlier).
pub fn with_proposals(path: &Path) -> Result<BTreeSet<i64>, String> {
    if !crate::project::is_store(path) {
        return Ok(BTreeSet::new());
    }
    let store = Store::open(path).map_err(|e| e.to_string())?;
    let rows = store.names(None).map_err(|e| e.to_string())?;
    Ok(rows
        .iter()
        .filter(|row| matches!(row.status, NameStatus::Accepted | NameStatus::Proposed))
        .map(|row| row.id)
        .collect())
}
