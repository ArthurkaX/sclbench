//! The model's names on the way `propose` takes names: each is checked as `rename` checks it, against
//! the block as the names before it leave it, and stored as a proposal whose source is `llm`.
//! One [`Proposer`] serves a whole run, so two units cannot give a block the same name twice.

use super::{reply::Item, units::Unit};
use crate::{
    exit::Failure,
    naming::{
        propose::{Block, CheckedEntry, Entry, check_entry},
        var_ref,
    },
    project::{lift_check::Loaded, variables::Scope},
};
use sclbench_db::{NameRow, NameSource, NameStatus, NewName, VarRef};
use std::{collections::BTreeMap, path::Path};

/// A name that passed the checks, ready to store.
#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    pub var: VarRef,
    pub name: String,
    pub comment: String,
    pub why: String,
    pub data_type: String,
    /// The waiting proposals of the same variable it takes the place of (`--replace`).
    pub replaced: Vec<i64>,
}

impl Checked {
    /// `FB10 STAT3 → FillValveCmd`: how a refusal names it.
    pub fn label(&self) -> String {
        format!("{} {} → {}", self.var.block, self.var.var, self.name)
    }
}

/// What an agent conversation needs of the checks and the store: a seam for tests, which put a
/// scripted one in place of the [`Proposer`] and its project.
pub trait Gate {
    fn check_all<'i>(
        &mut self,
        unit: &Unit,
        items: &'i [Item],
    ) -> (Vec<Checked>, Vec<(&'i Item, String)>);
    fn trial<'i>(
        &mut self,
        unit: &Unit,
        items: &'i [Item],
    ) -> (Vec<Checked>, Vec<(&'i Item, String)>);
    fn store(&self, checked: &[Checked]) -> Result<Vec<i64>, Failure>;
}

impl Gate for Proposer<'_> {
    fn check_all<'i>(
        &mut self,
        unit: &Unit,
        items: &'i [Item],
    ) -> (Vec<Checked>, Vec<(&'i Item, String)>) {
        Proposer::check_all(self, unit, items)
    }
    fn trial<'i>(
        &mut self,
        unit: &Unit,
        items: &'i [Item],
    ) -> (Vec<Checked>, Vec<(&'i Item, String)>) {
        Proposer::trial(self, unit, items)
    }
    fn store(&self, checked: &[Checked]) -> Result<Vec<i64>, Failure> {
        Proposer::store(self, checked)
    }
}

pub struct Proposer<'a> {
    path: &'a Path,
    rows: Vec<NameRow>,
    scopes: BTreeMap<Option<String>, Scope>,
    blocks: BTreeMap<(String, String), Block>,
    /// Each program's blocks and UDTs, read once for the lifter's answers.
    lifts: BTreeMap<String, Loaded>,
    replace: bool,
}

impl<'a> Proposer<'a> {
    pub fn new(path: &'a Path, replace: bool) -> Result<Self, Failure> {
        let rows = crate::naming::open(path)?
            .names(None)
            .map_err(crate::naming::failure)?;
        Ok(Proposer {
            path,
            rows,
            scopes: BTreeMap::new(),
            blocks: BTreeMap::new(),
            lifts: BTreeMap::new(),
            replace,
        })
    }

    /// Checks `item` of `unit`. A name that passes is taken for the ones after it.
    pub fn check(&mut self, unit: &Unit, item: &Item) -> Result<Checked, String> {
        let entry = Entry {
            block: unit.block.clone(),
            var: item.var.clone(),
            name: item.name.clone(),
            why: item.why.clone(),
            comment: item.comment.clone(),
            folder: Some(unit.program.clone()),
            data_type: item.data_type.clone(),
        };
        let folder = Some(unit.program.as_str());
        let CheckedEntry {
            scope,
            var,
            data_type,
            left_out: _,
        } = check_entry(
            self.path,
            folder,
            &entry,
            &self.rows,
            &mut self.scopes,
            &mut self.blocks,
            &mut self.lifts,
        )?;
        let var_ref = var_ref(scope, &unit.block, &var);
        let replaced: Vec<&NameRow> = self
            .rows
            .iter()
            .filter(|r| {
                self.replace
                    && r.status == NameStatus::Proposed
                    && r.var == var_ref
                    && matches!(r.source, NameSource::Agent | NameSource::Llm)
            })
            .collect();
        let names: Vec<&str> = replaced.iter().map(|r| r.name.as_str()).collect();
        if let Some(block) = self
            .blocks
            .get_mut(&(var_ref.program.clone(), var_ref.block.clone()))
        {
            block.drop_replaced(&var.var, &names);
        }
        Ok(Checked {
            replaced: replaced.iter().map(|r| r.id).collect(),
            var: var_ref,
            name: item.name.clone(),
            comment: item.comment.clone(),
            why: item.why.clone(),
            data_type,
        })
    }

    /// [`Self::check`] of every item of a unit, in order: the passed and the refused with the item.
    pub fn check_all<'i>(
        &mut self,
        unit: &Unit,
        items: &'i [Item],
    ) -> (Vec<Checked>, Vec<(&'i Item, String)>) {
        let (mut passed, mut refused) = (Vec::new(), Vec::new());
        for item in items {
            match self.check(unit, item) {
                Ok(checked) => passed.push(checked),
                Err(why) => refused.push((item, why)),
            }
        }
        (passed, refused)
    }

    /// [`Self::check_all`] that leaves no trace: for a dry run, whose names are not taken.
    pub fn trial<'i>(
        &mut self,
        unit: &Unit,
        items: &'i [Item],
    ) -> (Vec<Checked>, Vec<(&'i Item, String)>) {
        let saved = self.blocks.clone();
        let result = self.check_all(unit, items);
        self.blocks = saved;
        result
    }

    /// Stores the names in one transaction; their ids.
    pub fn store(&self, checked: &[Checked]) -> Result<Vec<i64>, Failure> {
        let batch: Vec<(NewName<'_>, Vec<i64>)> = checked
            .iter()
            .map(|c| {
                let new = NewName {
                    var: &c.var,
                    name: &c.name,
                    comment: &c.comment,
                    why: &c.why,
                    source: NameSource::Llm,
                    data_type: &c.data_type,
                };
                (new, c.replaced.clone())
            })
            .collect();
        crate::naming::open(self.path)?
            .propose_many(&batch)
            .map_err(crate::naming::failure)
    }
}
