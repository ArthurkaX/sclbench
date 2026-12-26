//! The merge as data for a window: per block its class, both sides, the
//! decision and the STL texts `merge report` shows, with the conflicts
//! `merge status` lists. Read only; decisions change through
//! [`super::set_decisions`] and [`super::unset_decisions`].

use super::{
    Resolved, audit_loaded, coupling_conflicts, open_reconciled, resolve_entry, stored_map,
};
use crate::exit::Failure;
use crate::project::{
    equivalence::language,
    reconcile::{Entry, Kind, SideMeta},
};
use std::{collections::BTreeMap, path::Path};

/// One side of a block: what `merge report` prints in its side columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideFacts {
    /// STL, LAD, FBD, SCL, or the code as a number.
    pub language: String,
    pub code_bytes: usize,
    pub interface_bytes: usize,
    pub local_data: u32,
    /// `TIMESTAMP1`, `YYYY-MM-DD`.
    pub code_date: Option<String>,
    /// `TIMESTAMP2`, `YYYY-MM-DD`.
    pub interface_date: Option<String>,
}

impl SideFacts {
    fn of(meta: &SideMeta) -> Self {
        Self {
            language: language(meta.language()),
            code_bytes: meta.code_len(),
            interface_bytes: meta.interface_len(),
            local_data: meta.local_data_len(),
            code_date: meta.code_time().map(|t| t.date()),
            interface_date: meta.interface_time().map(|t| t.date()),
        }
    }
}

/// One block of the merge.
#[derive(Clone, Debug)]
pub struct BlockState {
    pub block: String,
    pub kind: Kind,
    pub offline: Option<SideFacts>,
    pub upload: Option<SideFacts>,
    pub decision: Resolved,
    /// What differs (`MC5CODE`, `SSBPART`, `LAYOUT`, ...).
    pub fields: Vec<String>,
    pub notes: Vec<String>,
    /// The renumber hint text: the other block name, or for a two-sided
    /// block both sides by name, each with its interface match.
    pub renumbered: Option<String>,
    pub offline_stl: Option<String>,
    pub upload_stl: Option<String>,
}

/// The whole merge of a `.sclb`.
#[derive(Clone, Debug, Default)]
pub struct MergeView {
    pub offline_label: String,
    pub upload_label: String,
    pub blocks: Vec<BlockState>,
    /// Coupling and dependency conflicts, each line with its fix, as
    /// `merge status` prints them.
    pub conflicts: Vec<String>,
    /// Upload-only blocks taken that nothing in the merged project names.
    pub unreferenced_upload: Vec<String>,
}

/// Reads the merge of `store_path`: what `merge status` and `merge report`
/// read, the STL of the differing blocks included.
pub fn view(store_path: &Path) -> Result<MergeView, Failure> {
    let loaded = open_reconciled(store_path, None, None, true)?;
    let stored = stored_map(&loaded.store, loaded.reconciled.new_folder())?;
    let mut effective = BTreeMap::new();
    let mut blocks = Vec::new();
    for entry in loaded.reconciled.entries() {
        let decision = resolve_entry(entry, stored.get(entry.name()));
        effective.insert(entry.name().to_owned(), decision.effective_side());
        blocks.push(block_state(entry, decision));
    }
    let mut conflicts = coupling_conflicts(&loaded.reconciled, &effective);
    let audit = audit_loaded(&loaded, &stored)?;
    conflicts.extend(audit.conflicts);
    Ok(MergeView {
        offline_label: loaded.offline_label,
        upload_label: loaded.upload_label,
        blocks,
        conflicts,
        unreferenced_upload: audit.unreferenced_upload,
    })
}

fn block_state(entry: &Entry, decision: Resolved) -> BlockState {
    let detail = entry.detail();
    BlockState {
        block: entry.name().to_owned(),
        kind: entry.kind(),
        offline: entry.offline().map(SideFacts::of),
        upload: entry.upload().map(SideFacts::of),
        decision,
        fields: entry.fields().iter().map(|f| (*f).to_owned()).collect(),
        notes: entry.notes().to_vec(),
        renumbered: entry.renumber_note(),
        offline_stl: detail.and_then(|d| d.offline_stl()).map(str::to_owned),
        upload_stl: detail.and_then(|d| d.upload_stl()).map(str::to_owned),
    }
}
