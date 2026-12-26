//! The decisions on names, the only part of the view that writes to the
//! store, and the project opened with the proposals waiting as if decided.

use super::{Decided, NameRow, NameSource, NameStatus, ProjectView, Variable};
use std::{collections::BTreeMap, path::Path};

/// The proposals waiting, taken as if accepted where the checks pass.
impl ProjectView {
    /// Opens the project under its accepted names and the proposals waiting,
    /// as `context --proposed` and `build --proposed` read it.
    pub fn open_proposed(path: &Path) -> Result<Self, String> {
        let mut ids = crate::project::names::with_proposals(path)?;
        let refused = Self::open(path)?.refused_proposals()?;
        for (row, _) in &refused {
            ids.remove(&row.id);
        }
        let mut view = Self::open_as(path, Some(&ids))?;
        view.refused = refused
            .iter()
            .map(|(row, why)| {
                format!(
                    "#{}: {} {} '{}' left out: {why}",
                    row.id, row.var.block, row.var.var, row.name
                )
            })
            .collect();
        Ok(view)
    }

    /// The proposals waiting that the name checks refuse now, oldest first,
    /// with the reason: made before a rule existed, or against a block that
    /// changed. Each is checked as `accept` checks it, with the proposals
    /// before it that pass taken. Meant for a project opened under its
    /// accepted names; none for a project folder.
    pub fn refused_proposals(&self) -> Result<Vec<(NameRow, String)>, String> {
        let rows = self.names(NameStatus::Proposed)?;
        let mut lists = BTreeMap::new();
        let mut refused = Vec::new();
        for row in rows {
            if let Some(why) = self.stale_row(&row, None, &mut lists) {
                refused.push((row, why));
            }
        }
        Ok(refused)
    }
}

/// The name layer as a front end works it: the user gives names, which
/// are taken at once, and decides the agents' proposals. Only a `.sclb`
/// keeps names; a front end opens the project again to show a change.
impl ProjectView {
    pub fn keeps_names(&self) -> bool {
        crate::project::is_store(&self.path)
    }

    /// Names `var` (the positional name) of block `block` in program
    /// `program` `name`, checked as `sclbench rename` checks it.
    pub fn give_name(
        &self,
        program: usize,
        block: &str,
        var: &str,
        name: &str,
    ) -> Result<NameRow, String> {
        let p = self.programs.get(program).ok_or("no such program")?;
        let list = p
            .variables(block)
            .ok_or("the block has no variables to name")?;
        let variable = list
            .iter()
            .find(|v| v.var == var)
            .ok_or_else(|| format!("{block} has no variable {var}"))?;
        if let Some(why) = crate::project::name_check::refusal(name, variable, &list) {
            return Err(why);
        }
        let mut store = self.store()?;
        let id = store
            .propose(&sclbench_db::NewName {
                var: &sclbench_db::VarRef {
                    program: p.id.clone(),
                    block: block.to_ascii_uppercase(),
                    var: var.to_owned(),
                },
                name,
                comment: "",
                why: "",
                source: NameSource::User,
                data_type: "",
            })
            .map_err(|e| e.to_string())?;
        let mut rows = store
            .decide_many(&[(id, true)], NameSource::User)
            .map_err(|e| e.to_string())?;
        rows.pop()
            .ok_or_else(|| format!("proposal #{id} not decided"))
    }

    /// The names with `status`, oldest first; none for a project folder.
    pub fn names(&self, status: NameStatus) -> Result<Vec<NameRow>, String> {
        if !self.keeps_names() {
            return Ok(Vec::new());
        }
        self.store()?.names(Some(status)).map_err(|e| e.to_string())
    }

    /// Accepts or rejects proposal `id` as the user; a name is checked
    /// again against the block as it is now.
    pub fn decide(&self, id: i64, accept: bool) -> Result<NameRow, String> {
        let done = self.decide_many(&[(id, accept)])?;
        match done.skipped.into_iter().next() {
            Some((_, why)) => Err(why),
            None => done
                .rows
                .into_iter()
                .next()
                .ok_or("no such proposal".into()),
        }
    }

    /// Decides several proposals as the user in one store transaction.
    /// An acceptance that is stale now (the variable is gone, the name
    /// clashes, or an earlier row of the batch took the name) is left
    /// waiting and listed with its reason; the others are decided.
    pub fn decide_many(&self, decisions: &[(i64, bool)]) -> Result<Decided, String> {
        let mut store = self.store()?;
        // A preview shows the waiting names as taken, which the staleness
        // check must not see: it reads the project under its accepted names.
        let plain;
        let project = match self.preview {
            true => {
                plain = ProjectView::open(&self.path)?;
                &plain
            }
            false => self,
        };
        let mut lists = BTreeMap::new();
        let mut go = Vec::new();
        let mut skipped = Vec::new();
        // The names as the batch has taken them so far, per program, as
        // `sclbench accept` sees them: a parent renamed by an earlier row
        // changes what a later one may be called.
        let mut rows = store.names(None).map_err(|e| e.to_string())?;
        let mut names: BTreeMap<String, crate::project::core::naming::Names> = BTreeMap::new();
        let mut seen = std::collections::BTreeSet::new();
        for &(id, accept) in decisions {
            let at = rows
                .iter()
                .position(|r| r.id == id)
                .ok_or_else(|| format!("no proposal #{id}"))?;
            if let Some(why) = not_waiting(&rows[at], seen.insert(id)) {
                skipped.push((id, format!("#{id}: {why}")));
                continue;
            }
            let row = rows[at].clone();
            let taken = names.entry(row.var.program.clone()).or_insert_with(|| {
                crate::project::core::naming::Names::of_rows(
                    &rows,
                    &row.var.program,
                    &[NameStatus::Accepted],
                )
            });
            if accept && let Some(why) = project.stale_row(&row, Some(taken), &mut lists) {
                skipped.push((id, format!("#{id}: {why}")));
                continue;
            }
            if accept {
                rows[at].status = NameStatus::Accepted;
                names.remove(&row.var.program);
            }
            go.push((id, accept));
        }
        let rows = store
            .decide_many(&go, NameSource::User)
            .map_err(|e| e.to_string())?;
        Ok(Decided { rows, skipped })
    }

    /// Why accepting `row` now is refused, or none. `lists` holds the
    /// variables per block as the batch has them so far: a row taken names
    /// its variable there, so the next one sees the name taken as
    /// `sclbench accept` does. A symbol's address the code does not use yet
    /// is admitted to the list, as an agent may name it from the wiring.
    fn stale_row(
        &self,
        row: &NameRow,
        taken: Option<&crate::project::core::naming::Names>,
        lists: &mut BTreeMap<(String, String), Vec<Variable>>,
    ) -> Option<String> {
        let program = self.programs.iter().find(|p| p.id == row.var.program);
        let list = lists
            .entry((row.var.program.clone(), row.var.block.clone()))
            .or_insert_with(|| {
                program
                    .and_then(
                        |p| match row.var.block == crate::project::core::naming::SYMBOLS {
                            true => Some(p.symbol_variables()),
                            false => p.variables(&row.var.block),
                        },
                    )
                    .unwrap_or_default()
            });
        crate::project::globals::admit_symbol(list, &row.var.block, &row.var.var);
        let names = taken
            .unwrap_or_else(|| program.map_or(&crate::project::core::naming::NONE, |p| &p.names));
        if let Some(why) = crate::project::name_check::stale(row, list, names) {
            return Some(why);
        }
        if let Some(var) = list.iter_mut().find(|v| v.var == row.var.var) {
            var.name = var.renamed(&row.name);
        }
        None
    }

    /// The last batch of decisions (an Accept all, a block's Accept), which
    /// [`ProjectView::undo_last_decision`] takes back.
    pub fn last_decision(&self) -> Result<Option<sclbench_db::Batch>, String> {
        self.store()?.last_batch().map_err(|e| e.to_string())
    }

    /// Takes the last batch of decisions back as the user: its names wait
    /// again, the names they replaced are accepted again.
    pub fn undo_last_decision(&self) -> Result<Option<sclbench_db::Batch>, String> {
        self.store()?
            .undo_last_batch(NameSource::User)
            .map_err(|e| e.to_string())
    }

    fn store(&self) -> Result<sclbench_db::Store, String> {
        if !self.keeps_names() {
            return Err("names live in a .sclb: `sclbench import` makes one".to_owned());
        }
        sclbench_db::Store::open(&self.path).map_err(|e| e.to_string())
    }
}

/// Why a decision on `row` is skipped instead of failing the batch: it is
/// decided already (by the CLI, say) or `first` is false, it is named twice.
fn not_waiting(row: &NameRow, first: bool) -> Option<String> {
    match (row.status, first) {
        (_, false) => Some("named twice in the batch".to_owned()),
        (NameStatus::Proposed, true) => None,
        (status, true) => Some(format!("not waiting any more ({})", status.code())),
    }
}

#[cfg(test)]
mod tests {
    use super::{NameRow, NameSource, NameStatus, not_waiting};
    use sclbench_db::VarRef;

    #[test]
    fn only_a_waiting_row_named_once_is_decided() {
        let row = |status| NameRow {
            id: 1,
            var: VarRef {
                program: "p".into(),
                block: "FB1".into(),
                var: "IN0".into(),
            },
            name: "a".into(),
            comment: String::new(),
            why: String::new(),
            source: NameSource::User,
            status,
            data_type: String::new(),
            superseded_by: None,
            at: String::new(),
        };
        let cases = [
            (NameStatus::Proposed, true, false),
            (NameStatus::Proposed, false, true),
            (NameStatus::Rejected, true, true),
            (NameStatus::Accepted, true, true),
            (NameStatus::Withdrawn, true, true),
        ];
        for (status, first, skipped) in cases {
            assert_eq!(not_waiting(&row(status), first).is_some(), skipped);
        }
    }
}
