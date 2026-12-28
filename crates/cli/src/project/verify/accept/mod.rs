//! Accepting blocks that still differ from the original after `Write into
//! STEP 7`: a row per differing block, the code-only comparison, and the
//! stored decision in the `.sclb` (schema 10).
//!
//! The original side is the project the `.sclb` keeps; the new side is the
//! written copy. A decision holds both content hashes and both rendered code
//! sides, so it can be read without STEP 7, stays valid for the same content
//! after another write, and falls away when either side's content changes.

use super::equivalence::{self, Key, Outcome, Row as VerifyRow};
use crate::exit::Failure;
use crate::project::core::blocks::field;
use crate::project::core::subblocks::{code_subblock, declaration_text, holds_code};
use crate::project::display_version;
use sclbench_db::{AcceptDecision, Rows, RunKind, Store};
use sclbench_mc7::{DbOrigin, Interface, NetworkTable, db_contents, db_origin};
use sclbench_s7p::{Block, BlockType, Subblock};
use serde::Serialize;
use sha2::{Digest, Sha256};
use similar::{Algorithm, DiffTag};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Version of [`content_hash`]; a decision from another version asks again.
pub(crate) const HASH_VERSION: u32 = 1;

/// The state of a differing block's decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    ToDecide,
    Accepted,
    /// The user wrote an edit for this block in the `.sclb`; it differs on purpose.
    Edited,
    /// The user keeps the original of this block in every build.
    Kept,
}

impl State {
    /// The words the GUI and text output show.
    pub fn label(self) -> &'static str {
        match self {
            Self::ToDecide => "to decide",
            Self::Accepted => "accepted",
            Self::Edited => "edited by you",
            Self::Kept => "original kept, not in the copy yet",
        }
    }
}

/// One block that differs between the original and the written copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BlockRow {
    pub folder: String,
    pub block: String,
    /// Number of rows with differing code lines (not the raw text diff).
    pub lines: usize,
    pub state: State,
    /// A stored decision no longer matches the current content.
    pub changed: bool,
    /// The hash to pass as `--expect` when accepting this content.
    pub hash: String,
    /// `verify`'s own words for the difference.
    pub detail: String,
    pub reason: Option<String>,
    pub by: Option<String>,
    pub at: Option<String>,
    pub original_hash: String,
    pub new_hash: String,
    pub hash_version: u32,
    /// Sorted differing fields verify gave for this row.
    pub fields: String,
    pub original_code: String,
    pub new_code: String,
}

/// One line pair of the side-by-side code comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiffLine {
    pub left: Option<LineCell>,
    pub right: Option<LineCell>,
    pub differs: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LineCell {
    pub number: usize,
    pub text: String,
}

/// The comparison of one block as the GUI shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Comparison {
    pub row: BlockRow,
    pub lines: Vec<DiffLine>,
    pub diff_lines: usize,
}

/// The differing blocks of the last written copy, for step 6 and `status`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Overview {
    pub copy: Option<String>,
    pub folder: Option<String>,
    pub rows: Vec<BlockRow>,
    pub accepted: usize,
    /// Blocks of this folder whose original the user keeps.
    pub kept: usize,
    /// Kept blocks that still differ from the original in the written copy:
    /// a write is needed before the copy holds their originals.
    pub kept_not_written: usize,
    /// Blocks verify calls missing from the written copy, by name.
    pub missing: Vec<String>,
    /// Blocks whose source failed in the import that wrote the copy, by name.
    pub failed: Vec<String>,
    /// The written copy is gone or cannot be read, in words for the user.
    pub problem: Option<String>,
}

impl Overview {
    pub fn total(&self) -> usize {
        self.rows.len()
    }

    pub fn undecided(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| row.state == State::ToDecide)
            .count()
    }
}

/// A copy an import run of this `.sclb` wrote: `copy=` in the newer
/// ledger, or the copy path in the note of older daemon writes.
fn written_copies(store: &Store) -> Result<Vec<PathBuf>, Failure> {
    let mut out: Vec<PathBuf> = Vec::new();
    for run in store.runs().map_err(|e| Failure::input(e.to_string()))? {
        if run.kind != RunKind::Import {
            continue;
        }
        let copy = arg_path(&run.args, "copy=", &[])
            .map(Path::new)
            .or_else(|| note_copy(&run.note).map(Path::new));
        let Some(copy) = copy else {
            continue;
        };
        if !out.iter().any(|p| same_path(p, copy)) {
            out.push(copy.to_path_buf());
        }
    }
    Ok(out)
}

fn note_copy(note: &str) -> Option<&str> {
    ["s7daemon: changes written into ", "s7daemon: written into "]
        .into_iter()
        .find_map(|prefix| {
            note.strip_prefix(prefix)
                .map(str::trim)
                .filter(|path| !path.is_empty())
        })
}

fn same_path(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    if let (Ok(a), Ok(b)) = (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        return a == b;
    }
    let text = |p: &Path| {
        p.display()
            .to_string()
            .trim_end_matches(['/', '\\'])
            .to_owned()
    };
    let (a, b) = (text(a), text(b));
    match cfg!(windows) {
        true => a.eq_ignore_ascii_case(&b),
        false => a == b,
    }
}

/// A block name (`FC100`, `DB5`, ...) rather than a run item such as `symbols`.
fn is_block_name(name: &str) -> bool {
    let letters = name
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(name.len());
    let (kind, number) = name.split_at(letters);
    ["OB", "FC", "FB", "DB", "UDT", "SFC", "SFB"].contains(&kind)
        && !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit())
}

/// The blocks whose source failed in the import runs that wrote `copy`, by
/// normalized name; the file beside the copy only when the ledger has no items.
/// Only the outcome `failed` counts: a planned put-back is not a failure. With
/// several imports into one copy (a patch) the newest outcome of each block
/// counts, so a later compiled or put-back block is no failure any more.
fn copy_failures(store: &Store, copy: &Path) -> Result<BTreeMap<String, String>, Failure> {
    let runs = store.runs().map_err(|e| Failure::input(e.to_string()))?;
    let mut latest: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut from_ledger = false;
    for run in runs {
        if run.kind != RunKind::Import {
            continue;
        }
        let written = arg_path(&run.args, "copy=", &[])
            .map(Path::new)
            .or_else(|| note_copy(&run.note).map(Path::new));
        let Some(written) = written else {
            continue;
        };
        if !same_path(written, copy) {
            continue;
        }
        let items = store
            .run_items(run.id)
            .map_err(|e| Failure::input(e.to_string()))?;
        if items.is_empty() {
            continue;
        }
        from_ledger = true;
        // within one run the last outcome recorded for a block counts
        let mut per_run: BTreeMap<String, (String, String)> = BTreeMap::new();
        for item in items {
            per_run.insert(normalize_block(&item.item), (item.outcome, item.note));
        }
        for (name, outcome) in per_run {
            latest.entry(name).or_insert(outcome);
        }
    }
    if !from_ledger {
        return equivalence::import_failures(copy, None);
    }
    Ok(latest
        .into_iter()
        .filter(|(name, (outcome, _))| is_block_name(name) && outcome == "failed")
        .map(|(name, (_, note))| (name, note))
        .collect())
}

/// Whether `folder` is one of the copies this `.sclb` wrote. Only a verify of such a copy is
/// the latest verify of the overview (`latest_verify`); a check of another folder is ignored.
pub fn is_written_copy(project: &Path, folder: &Path) -> Result<bool, Failure> {
    let store = Store::open(project).map_err(|e| Failure::input(e.to_string()))?;
    Ok(written_copies(&store)?
        .iter()
        .any(|copy| same_path(copy, folder)))
}

/// The written copy the latest recorded verify names, without reading the project or the copy.
pub fn latest_written_copy(project: &Path) -> Result<Option<PathBuf>, Failure> {
    let store = Store::open(project).map_err(|e| Failure::input(e.to_string()))?;
    Ok(latest_verify(&store)?.map(|(copy, _)| copy))
}

/// The latest recorded verify run of a copy this `.sclb` wrote, and its
/// original folder. A hand verify of another project does not count; a
/// patch's verify names its backup as `orig` and still that copy as `new`.
pub(crate) fn latest_verify(store: &Store) -> Result<Option<(PathBuf, Option<String>)>, Failure> {
    let copies = written_copies(store)?;
    if copies.is_empty() {
        return Ok(None);
    }
    let runs = store.runs().map_err(|e| Failure::input(e.to_string()))?;
    for run in runs {
        if run.kind != RunKind::Verify {
            continue;
        }
        let Some(new) = arg_path(
            &run.args,
            "new=",
            &[" folder=", " original-upload", " expect-changed"],
        ) else {
            continue;
        };
        let new = Path::new(new);
        if !copies.iter().any(|copy| same_path(copy, new)) {
            continue;
        }
        let folder = arg_value(&run.args, "folder=");
        return Ok(Some((new.to_path_buf(), folder.map(str::to_owned))));
    }
    Ok(None)
}

fn edited_blocks(store: &Store, folder: &str) -> Result<BTreeSet<String>, Failure> {
    let mut out = BTreeSet::new();
    for edit in store
        .edits(Some(folder), Rows::InForce)
        .map_err(|e| Failure::input(e.to_string()))?
    {
        if edit.text.is_some() {
            out.insert(normalize_block(&edit.block));
        }
    }
    Ok(out)
}

fn arg_value<'a>(args: &'a str, prefix: &str) -> Option<&'a str> {
    args.split_whitespace()
        .find_map(|word| word.strip_prefix(prefix))
        .filter(|value| !value.is_empty())
}

/// A recorded path, ending at the next key word: paths may hold spaces.
fn arg_path<'a>(args: &'a str, prefix: &str, ends: &[&str]) -> Option<&'a str> {
    let at = args
        .match_indices(prefix)
        .find(|(i, _)| *i == 0 || args.as_bytes()[*i - 1].is_ascii_whitespace())
        .map(|(i, _)| i)?;
    let rest = &args[at + prefix.len()..];
    let end = ends
        .iter()
        .filter_map(|word| rest.find(word))
        .min()
        .unwrap_or(rest.len());
    let value = rest[..end].trim();
    (!value.is_empty()).then_some(value)
}

pub(super) fn resolve_copy(
    project: &Path,
    copy: Option<&Path>,
    folder: Option<&str>,
) -> Result<Option<(PathBuf, Option<String>)>, Failure> {
    if let Some(copy) = copy {
        return Ok(Some((copy.to_path_buf(), folder.map(str::to_owned))));
    }
    let store = Store::open(project).map_err(|e| Failure::input(e.to_string()))?;
    let Some((copy, found)) = latest_verify(&store)? else {
        return Ok(None);
    };
    let folder = folder.map(str::to_owned).or(found);
    Ok(Some((copy, folder)))
}

/// The rows of a given written copy against the `.sclb`'s original.
pub fn overview_at(
    project: &Path,
    copy: Option<&Path>,
    folder: Option<&str>,
) -> Result<Overview, Failure> {
    let Some((copy, folder)) = resolve_copy(project, copy, folder)? else {
        return Ok(Overview::default());
    };
    let copy_text = copy.display().to_string();
    if !copy.exists() {
        return Ok(Overview {
            copy: Some(copy_text.clone()),
            folder,
            problem: Some(format!("the written copy is gone: {copy_text}")),
            ..Overview::default()
        });
    }
    let store = Store::open(project).map_err(|e| Failure::input(e.to_string()))?;
    let decisions = decisions_by_key(&store)?;
    let keeps = keeps_by_key(&store)?;
    let pair = match equivalence::load_pair(project, &copy, folder.as_deref(), None) {
        Ok(pair) => pair,
        Err(failure) => {
            return Ok(Overview {
                copy: Some(copy_text.clone()),
                folder,
                problem: Some(format!(
                    "the written copy cannot be read: {copy_text} ({})",
                    failure.message()
                )),
                ..Overview::default()
            });
        }
    };
    let failed = copy_failures(&store, &copy)?;
    let edits = edited_blocks(&store, &pair.orig_folder)?;
    let mut overview = Overview {
        copy: Some(copy_text),
        folder: Some(pair.orig_folder.clone()),
        kept: keeps
            .keys()
            .filter(|(folder, _)| folder == &pair.orig_folder)
            .count(),
        ..Overview::default()
    };
    let rows = equivalence::compare_blocks(&pair.orig, &pair.new);
    let mut row_names: BTreeMap<String, String> = BTreeMap::new();
    for row in &rows {
        row_names
            .entry(normalize_block(&row.name))
            .or_insert_with(|| row.name.clone());
        if matches!(row.outcome, Outcome::Missing) {
            overview.missing.push(row.name.clone());
        }
    }
    overview.failed = failed
        .keys()
        .map(|name| row_names.get(name).cloned().unwrap_or_else(|| name.clone()))
        .collect();
    for row in &rows {
        if !matches!(row.outcome, Outcome::Differs { .. }) {
            continue;
        }
        let name = normalize_block(&row.name);
        if failed.contains_key(&name) {
            continue;
        }
        let (Some(orig_block), Some(new_block)) = (
            block_by_key(&pair.orig, row.key),
            block_by_key(&pair.new, row.key),
        ) else {
            continue;
        };
        let built = build_row(
            &pair.orig_folder,
            row,
            orig_block,
            new_block,
            decisions.get(&(pair.orig_folder.clone(), row.name.clone())),
            edits.contains(&name),
            keeps.get(&(pair.orig_folder.clone(), row.name.clone())),
        );
        overview.rows.push(built);
    }
    overview.rows.sort_by_key(|row| row.block.clone());
    overview.accepted = overview
        .rows
        .iter()
        .filter(|row| row.state == State::Accepted)
        .count();
    overview.kept_not_written = overview
        .rows
        .iter()
        .filter(|row| row.state == State::Kept)
        .count();
    Ok(overview)
}

/// The differing blocks of the last write recorded in `project`'s `.sclb`.
pub fn overview(project: &Path) -> Result<Overview, Failure> {
    overview_at(project, None, None)
}

fn decisions_by_key(store: &Store) -> Result<BTreeMap<(String, String), AcceptDecision>, Failure> {
    let mut out = BTreeMap::new();
    for decision in store
        .accept_decisions()
        .map_err(|e| Failure::input(e.to_string()))?
    {
        out.insert((decision.folder.clone(), decision.block.clone()), decision);
    }
    Ok(out)
}

fn keeps_by_key(
    store: &Store,
) -> Result<BTreeMap<(String, String), sclbench_db::KeepDecision>, Failure> {
    let mut out = BTreeMap::new();
    for keep in store
        .keep_decisions()
        .map_err(|e| Failure::input(e.to_string()))?
    {
        out.insert((keep.folder.clone(), keep.block.clone()), keep);
    }
    Ok(out)
}

fn block_by_key(blocks: &[Block], key: Key) -> Option<&Block> {
    blocks
        .iter()
        .find(|b| b.kind == key.kind && b.number == key.number)
}

fn fields_key(fields: &[&str]) -> String {
    let mut sorted: Vec<&str> = fields.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    sorted.join(",")
}

fn build_row(
    folder: &str,
    verify_row: &VerifyRow,
    orig: &Block,
    new: &Block,
    decision: Option<&AcceptDecision>,
    edited: bool,
    kept: Option<&sclbench_db::KeepDecision>,
) -> BlockRow {
    let Outcome::Differs { fields, notes } = &verify_row.outcome else {
        unreachable!()
    };
    let original_lines = canonical_code(orig);
    let new_lines = canonical_code(new);
    let diff = diff_lines(&original_lines, &new_lines);
    let original_hash = content_hash(orig);
    let new_hash = content_hash(new);
    let detail = verdict_text(fields, notes);
    let fields = fields_key(fields);
    let hash = decision_hash(&verify_row.name, &original_hash, &new_hash, &fields);
    let (state, changed, reason, by, at) = match (kept, edited, decision) {
        (Some(k), _, _) => (
            State::Kept,
            false,
            Some(k.reason.clone()),
            Some(k.kept_by.clone()),
            Some(k.kept_at.clone()),
        ),
        (None, true, _) => (State::Edited, false, None, None, None),
        (None, false, Some(d))
            if d.hash_version == HASH_VERSION
                && d.fields == fields
                && d.original_hash == original_hash
                && d.new_hash == new_hash =>
        {
            (
                State::Accepted,
                false,
                Some(d.reason.clone()),
                Some(d.decided_by.clone()),
                Some(d.decided_at.clone()),
            )
        }
        (None, false, Some(_)) => (State::ToDecide, true, None, None, None),
        (None, false, None) => (State::ToDecide, false, None, None, None),
    };
    BlockRow {
        folder: folder.to_owned(),
        block: verify_row.name.clone(),
        lines: diff.diff_lines,
        state,
        changed,
        hash,
        detail,
        reason,
        by,
        at,
        original_hash,
        new_hash,
        hash_version: HASH_VERSION,
        fields,
        original_code: original_lines.join("\n"),
        new_code: new_lines.join("\n"),
    }
}

fn verdict_text(fields: &[&str], notes: &[String]) -> String {
    match notes.is_empty() {
        true => format!("differs {}", fields.join(",")),
        false => format!("differs {} ({})", fields.join(","), notes.join(", ")),
    }
}

/// Code-only comparison of one block, refusing blocks that cannot be
/// accepted (missing from either side, equal, or only in the copy).
pub fn compare(
    project: &Path,
    block: &str,
    copy: Option<&Path>,
    folder: Option<&str>,
) -> Result<Comparison, Failure> {
    let wanted = normalize_block(block);
    let Some((copy_path, folder)) = resolve_copy(project, copy, folder)? else {
        return Err(Failure::input(
            "no written copy is recorded in this project; pass --copy DIR",
        ));
    };
    let copy_text = copy_path.display().to_string();
    if !copy_path.exists() {
        return Err(Failure::input(format!(
            "the written copy is gone: {copy_text}"
        )));
    }
    let store = Store::open(project).map_err(|e| Failure::input(e.to_string()))?;
    let decisions = decisions_by_key(&store)?;
    let keeps = keeps_by_key(&store)?;
    let pair = equivalence::load_pair(project, &copy_path, folder.as_deref(), None)?;
    let failed = copy_failures(&store, &copy_path)?;
    let edits = edited_blocks(&store, &pair.orig_folder)?;
    let rows = equivalence::compare_blocks(&pair.orig, &pair.new);
    let Some(row) = rows.iter().find(|row| normalize_block(&row.name) == wanted) else {
        return Err(Failure::input(format!(
            "{wanted} is in neither the original nor the written copy"
        )));
    };
    match &row.outcome {
        Outcome::Missing => {
            return Err(Failure::input(format!(
                "{wanted} is missing in the written copy and cannot be accepted"
            )));
        }
        Outcome::Extra => {
            return Err(Failure::input(format!(
                "{wanted} is only in the written copy and cannot be accepted"
            )));
        }
        Outcome::Differs { .. } => {}
        _ => {
            return Err(Failure::input(format!(
                "{wanted} does not differ from the original"
            )));
        }
    }
    if failed.contains_key(&wanted) {
        return Err(Failure::input(format!(
            "{wanted}: its source failed in the import and cannot be accepted"
        )));
    }
    let (Some(orig), Some(new)) = (
        block_by_key(&pair.orig, row.key),
        block_by_key(&pair.new, row.key),
    ) else {
        return Err(Failure::input(format!(
            "{wanted} cannot be read on both sides"
        )));
    };
    let built = build_row(
        &pair.orig_folder,
        row,
        orig,
        new,
        decisions.get(&(pair.orig_folder.clone(), row.name.clone())),
        edits.contains(&wanted),
        keeps.get(&(pair.orig_folder.clone(), row.name.clone())),
    );
    let diff = diff_lines(
        &built
            .original_code
            .lines()
            .map(str::to_owned)
            .collect::<Vec<_>>(),
        &built
            .new_code
            .lines()
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    );
    Ok(Comparison {
        row: built,
        lines: diff.lines,
        diff_lines: diff.diff_lines,
    })
}

/// Stores an acceptance only when `expect` is the current difference hash.
pub fn accept(
    project: &Path,
    block: &str,
    reason: &str,
    expect: &str,
    copy: Option<&Path>,
    folder: Option<&str>,
) -> Result<Comparison, Failure> {
    let comparison = compare(project, block, copy, folder)?;
    if comparison.row.state == State::Kept {
        return Err(Failure::input(format!(
            "{} has its original kept; take the keep back with \
             `sclbench keep-original {} {} --withdraw`",
            comparison.row.block,
            project.display(),
            comparison.row.block
        )));
    }
    if comparison.row.state == State::Edited {
        return Err(Failure::input(format!(
            "{} is edited by you and cannot be accepted",
            comparison.row.block
        )));
    }
    if expect.trim() != comparison.row.hash {
        return Err(Failure::input(format!(
            "--expect {} does not match the current hash {}: nothing was written",
            expect.trim(),
            comparison.row.hash
        )));
    }
    // both sides are read again right before the decision is saved
    let fresh = compare(project, block, copy, folder)?;
    if fresh.row.state == State::Edited
        || fresh.row.state == State::Kept
        || fresh.row.hash != comparison.row.hash
        || fresh.row.original_hash != comparison.row.original_hash
        || fresh.row.new_hash != comparison.row.new_hash
        || fresh.row.hash_version != comparison.row.hash_version
        || fresh.row.fields != comparison.row.fields
    {
        return Err(Failure::input(
            "the block changed while accepting: nothing was written",
        ));
    }
    let mut store = Store::open(project).map_err(|e| Failure::input(e.to_string()))?;
    let row = &fresh.row;
    let decision = AcceptDecision {
        folder: row.folder.clone(),
        block: row.block.clone(),
        original_hash: row.original_hash.clone(),
        new_hash: row.new_hash.clone(),
        hash_version: row.hash_version,
        fields: row.fields.clone(),
        original_code: row.original_code.clone(),
        new_code: row.new_code.clone(),
        detail: row.detail.clone(),
        reason: reason.trim().to_owned(),
        decided_by: os_user(),
        decided_at: String::new(),
    };
    store
        .set_accept_decision(&decision)
        .map_err(|e| Failure::input(e.to_string()))?;
    let saved = store
        .accept_decision(&row.folder, &row.block)
        .map_err(|e| Failure::input(e.to_string()))?
        .ok_or_else(|| Failure::input("the acceptance was not stored"))?;
    let mut accepted = fresh.clone();
    accepted.row.state = State::Accepted;
    accepted.row.changed = false;
    accepted.row.reason = Some(saved.reason);
    accepted.row.by = Some(saved.decided_by);
    accepted.row.at = Some(saved.decided_at);
    Ok(accepted)
}

/// Takes back the stored acceptance of a block; returns whether one existed.
pub fn withdraw(project: &Path, block: &str, folder: Option<&str>) -> Result<bool, Failure> {
    let wanted = normalize_block(block);
    let mut store = Store::open(project).map_err(|e| Failure::input(e.to_string()))?;
    let folder = match folder {
        Some(folder) => folder.to_owned(),
        None => {
            let matching: Vec<_> = store
                .accept_decisions()
                .map_err(|e| Failure::input(e.to_string()))?
                .into_iter()
                .filter(|decision| decision.block == wanted)
                .map(|decision| decision.folder)
                .collect();
            match matching.as_slice() {
                [one] => one.clone(),
                [] => {
                    if let Some((_, Some(found))) = latest_verify(&store)? {
                        found
                    } else {
                        return Ok(false);
                    }
                }
                _ => {
                    return Err(Failure::input(format!(
                        "{wanted} is accepted in more than one folder; pass --folder"
                    )));
                }
            }
        }
    };
    store
        .unset_accept_decision(&folder, &wanted)
        .map_err(|e| Failure::input(e.to_string()))
}

pub fn normalize_block(block: &str) -> String {
    block
        .split_whitespace()
        .collect::<String>()
        .to_ascii_uppercase()
}

fn os_user() -> String {
    ["USERNAME", "USER", "LOGNAME"]
        .iter()
        .find_map(|name| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.trim().is_empty())
        })
        .unwrap_or_else(|| "unknown".to_owned())
}

fn hash_bytes(hash: &mut Sha256, bytes: &[u8]) {
    hash.update((bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}

fn hash_text(hash: &mut Sha256, text: &str) {
    hash_bytes(hash, text.as_bytes());
}

fn hash_attributes(hash: &mut Sha256, name: &[u8], family: &[u8], author: &[u8], version: &[u8]) {
    hash_text(hash, &field(name));
    hash_text(hash, &field(family));
    hash_text(hash, &field(author));
    hash_text(hash, &display_version(version));
}

/// An interface record with only the differences `interface_note` excuses
/// normalized: the block's own number against 0, and the trailing alignment
/// byte when STEP 7 appends one.
fn normalize_code_interface(number: u32, bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    if out.len() < 7 || !matches!(out[0], 1 | 5) {
        return out;
    }
    let end = 7
        + usize::from(u16::from_le_bytes([out[3], out[4]]))
        + usize::from(u16::from_le_bytes([out[5], out[6]]));
    if end > out.len() {
        return out;
    }
    if let Ok(number) = u16::try_from(number) {
        let own = number.to_le_bytes();
        if out[1..3] == own {
            out[1..3].copy_from_slice(&[0, 0]);
        }
    }
    if end % 2 == 1 && out.len() == end + 1 {
        out[end] = 0;
    }
    out
}

/// A DB interface record with its trailing alignment byte normalized, as
/// `db_layout_note` excuses it.
fn normalize_db_interface(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    if out.len() < 7 {
        return out;
    }
    let end = 7
        + usize::from(u16::from_le_bytes([out[3], out[4]]))
        + usize::from(u16::from_le_bytes([out[5], out[6]]));
    if end <= out.len() && end % 2 == 1 && out.len() == end + 1 {
        out[end] = 0;
    }
    out
}

fn hash_db_origin(hash: &mut Sha256, interface: &[u8]) {
    match db_origin(interface) {
        Some(DbOrigin::Global) => hash_text(hash, "global"),
        Some(DbOrigin::Fb(n)) => hash_text(hash, &format!("fb:{n}")),
        Some(DbOrigin::Sfb(n)) => hash_text(hash, &format!("sfb:{n}")),
        Some(DbOrigin::Udt(n)) => hash_text(hash, &format!("udt:{n}")),
        None => hash_text(hash, "none"),
    }
}

/// The positional layout members verify's `db_layout_note` compares.
fn hash_db_layout(hash: &mut Sha256, sub: &Subblock) {
    let members = db_contents(&sub.interface, &sub.code).members;
    if members.is_empty() {
        hash_bytes(hash, &normalize_db_interface(&sub.interface));
        return;
    }
    hash.update((members.len() as u64).to_le_bytes());
    for member in members {
        hash_text(hash, &format!("{member:?}"));
    }
}

/// SHA-256 of the content verify compares, not of any shown text.
pub(crate) fn content_hash(b: &Block) -> String {
    let mut hash = Sha256::new();
    hash.update(b"accept-diff-content\0");
    hash.update(HASH_VERSION.to_le_bytes());
    hash.update(b.kind.code().to_le_bytes());
    hash.update(b.number.to_le_bytes());
    if let Some(sub) = code_subblock(b) {
        hash.update(sub.language.code().to_le_bytes());
        hash_attributes(&mut hash, &sub.name, &sub.family, &sub.author, &sub.version);
        match b.kind {
            BlockType::Udt => hash_text(&mut hash, &equivalence::udt_shape_key(b)),
            BlockType::Db => {
                hash_db_origin(&mut hash, &sub.interface);
                hash_db_layout(&mut hash, sub);
                hash_bytes(&mut hash, &sub.code);
            }
            _ => {
                hash_bytes(&mut hash, &sub.code);
                hash_bytes(
                    &mut hash,
                    &normalize_code_interface(b.number, &sub.interface),
                );
                hash.update(sub.local_data_length.to_le_bytes());
            }
        }
    } else {
        hash.update(b.language.code().to_le_bytes());
        hash_attributes(&mut hash, &b.name, &b.family, &b.author, &b.version);
        for sub in &b.subblocks {
            hash.update(sub.kind.code().to_le_bytes());
            hash.update(sub.language.code().to_le_bytes());
            hash_bytes(&mut hash, &sub.code);
            hash_bytes(
                &mut hash,
                &normalize_code_interface(b.number, &sub.interface),
            );
            hash.update(sub.local_data_length.to_le_bytes());
            hash_attributes(&mut hash, &sub.name, &sub.family, &sub.author, &sub.version);
        }
    }
    format!("{:x}", hash.finalize())
}

fn decision_hash(block: &str, original: &str, new: &str, fields: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(b"accept-diff-decision\0");
    hash_text(&mut hash, block);
    hash_text(&mut hash, fields);
    hash_text(&mut hash, original);
    hash_text(&mut hash, new);
    format!("{:x}", hash.finalize())
}

/// The code-only rendered lines of a block: decoded instructions without
/// project symbols or declaration names, neutral labels, no comments,
/// titles or network headers.
fn canonical_code(b: &Block) -> Vec<String> {
    if !holds_code(b) {
        return Vec::new();
    }
    let Some(sub) = code_subblock(b) else {
        return Vec::new();
    };
    let mut iface = Interface::from_ssbpart(&sub.interface);
    if let Some(text) = declaration_text(b) {
        iface.apply_declaration_text(&text);
    }
    let table = NetworkTable::parse(&sub.extra);
    let decoded = sclbench_mc7::decode_machine(&sub.code, &iface, table.as_ref());
    let mut instructions = decoded.instructions;
    sclbench_mc7::neutralize_labels(&mut instructions);
    let mut lines = Vec::new();
    for instruction in instructions {
        let text = instruction.text();
        for line in text.lines() {
            let line = line.trim_end();
            if !line.is_empty() {
                lines.push(line.to_owned());
            }
        }
    }
    lines
}

struct LineDiff {
    lines: Vec<DiffLine>,
    diff_lines: usize,
}

fn diff_lines(left: &[String], right: &[String]) -> LineDiff {
    let left_refs: Vec<&str> = left.iter().map(String::as_str).collect();
    let right_refs: Vec<&str> = right.iter().map(String::as_str).collect();
    let ops = similar::capture_diff_slices(Algorithm::Myers, &left_refs, &right_refs);
    let mut lines = Vec::new();
    let mut diff_lines = 0;
    for op in ops {
        let (tag, old, new) = (op.tag(), op.old_range(), op.new_range());
        let differs = tag != DiffTag::Equal;
        let count = old.len().max(new.len());
        for i in 0..count {
            let left = (old.start + i < old.end).then(|| LineCell {
                number: old.start + i + 1,
                text: left_refs[old.start + i].to_owned(),
            });
            let right = (new.start + i < new.end).then(|| LineCell {
                number: new.start + i + 1,
                text: right_refs[new.start + i].to_owned(),
            });
            if differs {
                diff_lines += 1;
            }
            lines.push(DiffLine {
                left,
                right,
                differs,
            });
        }
    }
    LineDiff { lines, diff_lines }
}

/// `accept-diff list`: prints the differing blocks of the written copy.
pub fn list(
    project: &Path,
    copy: Option<&Path>,
    folder: Option<&str>,
    json: bool,
) -> Result<(), Failure> {
    let overview = overview_at(project, copy, folder)?;
    if json {
        let text =
            serde_json::to_string_pretty(&overview).map_err(|e| Failure::input(e.to_string()))?;
        return outln!("{text}");
    }
    if let Some(problem) = &overview.problem {
        outln!("problem\t{problem}")?;
    }
    if let Some(copy) = &overview.copy {
        outln!("copy\t{copy}")?;
    }
    for name in &overview.missing {
        outln!("missing\t{name}")?;
    }
    for name in &overview.failed {
        outln!("source failed\t{name}")?;
    }
    for row in &overview.rows {
        let state = match row.state {
            State::Accepted => "accepted",
            State::Edited => "edited by you",
            State::Kept => State::Kept.label(),
            State::ToDecide if row.changed => "to decide (block changed)",
            State::ToDecide => "to decide",
        };
        outln!(
            "block\t{}\tlines\t{}\tstate\t{}\thash\t{}\tdetail\t{}",
            row.block,
            row.lines,
            state,
            row.hash,
            row.detail
        )?;
    }
    outln!(
        "accepted\t{}\tof\t{}\tto decide\t{}\tkept\t{}\tkept not written\t{}",
        overview.accepted,
        overview.total(),
        overview.undecided(),
        overview.kept,
        overview.kept_not_written
    )
}

/// `accept-diff accept`: stores the acceptance after checking `--expect`.
pub fn run_accept(
    project: &Path,
    block: &str,
    reason: &str,
    expect: &str,
    copy: Option<&Path>,
    folder: Option<&str>,
    json: bool,
) -> Result<(), Failure> {
    let comparison = accept(project, block, reason, expect, copy, folder)?;
    if json {
        let text =
            serde_json::to_string_pretty(&comparison).map_err(|e| Failure::input(e.to_string()))?;
        return outln!("{text}");
    }
    outln!(
        "accepted\t{}\thash\t{}\tby\t{}\tat\t{}",
        comparison.row.block,
        comparison.row.hash,
        comparison.row.by.as_deref().unwrap_or(""),
        comparison.row.at.as_deref().unwrap_or("")
    )
}

/// `accept-diff withdraw`: takes the decision of one block back.
pub fn run_withdraw(
    project: &Path,
    block: &str,
    folder: Option<&str>,
    json: bool,
) -> Result<(), Failure> {
    let block = normalize_block(block);
    let withdrawn = withdraw(project, &block, folder)?;
    if json {
        outln!(
            "{}",
            serde_json::json!({ "block": block, "withdrawn": withdrawn })
        )?;
    } else if withdrawn {
        outln!("withdrawn\t{block}")?;
    } else {
        outln!("no decision\t{block}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
