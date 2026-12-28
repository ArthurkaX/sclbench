//! Keeping the original of a lifted FC or FB: the user decides that the block
//! stays as the `.sclb`'s original in every later build and patch. The decision
//! (schema 11) is stored apart from `accept_decision`; keeping an accepted
//! block removes nothing.

use super::super::verify::accept::{HASH_VERSION, content_hash, latest_verify, normalize_block};
use super::super::verify::equivalence::{self, Outcome};
use crate::exit::Failure;
use crate::project::core::blocks::siemens_author;
use crate::project::view::{ProgramView, ProjectView, Status};
use sclbench_db::{KeepDecision, Rows, Store};
use sclbench_s7p::{Block, BlockType};
use serde::Serialize;
use std::path::Path;

/// One stored keep as `keep-original list` prints it.
#[derive(Debug, Serialize)]
struct Listed {
    folder: String,
    block: String,
    content_hash: String,
    hash_version: u32,
    reason: String,
    kept_by: String,
    kept_at: String,
}

impl From<&KeepDecision> for Listed {
    fn from(k: &KeepDecision) -> Self {
        Listed {
            folder: k.folder.clone(),
            block: k.block.clone(),
            content_hash: k.content_hash.clone(),
            hash_version: k.hash_version,
            reason: k.reason.clone(),
            kept_by: k.kept_by.clone(),
            kept_at: k.kept_at.clone(),
        }
    }
}

/// The project's original blocks and its view, opened once.
fn open_view(project: &Path) -> Result<ProjectView, Failure> {
    ProjectView::open(project).map_err(Failure::input)
}

/// The folder and canonical entry of `block` in `view`, asking `--folder`
/// when several folders hold it.
fn find_entry<'a>(
    view: &'a ProjectView,
    block: &str,
    folder: Option<&str>,
) -> Result<(&'a ProgramView, &'a crate::project::view::BlockEntry), Failure> {
    let wanted = normalize_block(block);
    if let Some(folder) = folder {
        let program = view
            .programs
            .iter()
            .find(|p| p.is_folder(folder))
            .ok_or_else(|| Failure::input(format!("folder {folder} not found")))?;
        let index = program
            .entry_index(&wanted)
            .ok_or_else(|| Failure::input(format!("{wanted} is not a block of folder {folder}")))?;
        return Ok((program, program.entry_at(index)));
    }
    let mut found = Vec::new();
    for program in &view.programs {
        if let Some(index) = program.entry_index(&wanted) {
            found.push((program, program.entry_at(index)));
        }
    }
    match found.as_slice() {
        [one] => Ok(*one),
        [] => Err(Failure::input(format!(
            "{wanted} is not a block of the project"
        ))),
        _ => Err(Failure::input(format!(
            "{wanted} is in more than one folder: give --folder"
        ))),
    }
}

fn is_system_block(block: &Block) -> bool {
    siemens_author(block)
        || block.subblocks.iter().any(|s| s.attributes & 0x02 != 0)
        || crate::project::core::subblocks::code_subblock(block)
            .is_some_and(|s| s.attributes & 0x02 != 0)
}

/// Why the lifted interface of `block` is not provably the original's,
/// using verify's own comparison of the original and the written copy.
fn interface_refusal(
    project: &Path,
    store: &Store,
    folder: &str,
    block: &str,
) -> Result<Option<String>, Failure> {
    let Some((copy, _)) = latest_verify(store)? else {
        return Ok(Some(
            "no written copy is recorded in this project: run verify after a write so the \
             interface can be compared with the original"
                .to_owned(),
        ));
    };
    let copy_text = copy.display().to_string();
    if !copy.exists() {
        return Ok(Some(format!(
            "the written copy is gone: {copy_text}; its interface cannot be compared with the original"
        )));
    }
    let pair = equivalence::load_pair(project, &copy, Some(folder), None).map_err(|e| {
        Failure::input(format!(
            "the written copy cannot be compared with the original: {}",
            e.message()
        ))
    })?;
    let rows = equivalence::compare_blocks(&pair.orig, &pair.new);
    let Some(row) = rows
        .iter()
        .find(|r| normalize_block(&r.name) == normalize_block(block))
    else {
        return Ok(Some(format!(
            "{block} is not in the verify comparison with the written copy: its interface is \
             not provable"
        )));
    };
    match &row.outcome {
        Outcome::Equal { .. } | Outcome::UnreachableBe { .. } => Ok(None),
        Outcome::Differs { fields, notes } => {
            // LOCDATALEN is the block's own local stack, not part of the
            // interface callers or instance DBs depend on; only SSBPART refuses.
            let interface: Vec<&str> = fields.iter().copied().filter(|f| *f == "SSBPART").collect();
            if interface.is_empty() {
                return Ok(None);
            }
            let detail = match notes.is_empty() {
                true => interface.join(","),
                false => format!("{} ({})", interface.join(","), notes.join(", ")),
            };
            Ok(Some(format!(
                "its lifted interface is not provably the original's: verify reports differs {detail}"
            )))
        }
        Outcome::Missing => Ok(Some(format!(
            "{block} is missing in the written copy: its interface is not provable"
        ))),
        Outcome::Extra => Ok(Some(format!(
            "{block} is only in the written copy: its interface is not provable"
        ))),
        Outcome::Restored { .. } => Ok(Some(format!(
            "{block} was restored after a failed compile: its interface is not provable"
        ))),
    }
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

/// A store refusal of a keep that collided with an edit, said as the CLI always has.
fn keep_store_error(project: &Path, e: sclbench_db::Error) -> Failure {
    match e {
        sclbench_db::Error::KeepWhileEdited { block, .. } => Failure::input(format!(
            "{block} has an edit in force and cannot be kept; take it back with \
             `sclbench edit {} {block} --revert`",
            project.display()
        )),
        other => Failure::input(other.to_string()),
    }
}

/// The block itself, checked against every refusal of `sclbench keep-original`: the store, its
/// folder and canonical name, and the hash of its original as it is now.
fn checked(
    project: &Path,
    block: &str,
    folder: Option<&str>,
) -> Result<(Store, String, String, String), Failure> {
    if !crate::project::is_store(project) {
        return Err(Failure::input(format!(
            "{}: keeps are kept in a .sclb",
            project.display()
        )));
    }
    let store = Store::open(project).map_err(|e| Failure::input(e.to_string()))?;
    let view = open_view(project)?;
    let (program, entry) = find_entry(&view, block, folder)?;
    let folder = program.id().to_owned();
    let wanted = entry.name.clone();
    if !matches!(entry.kind, BlockType::Fc | BlockType::Fb) {
        return Err(Failure::input(format!(
            "only FC and FB blocks can be kept: {wanted} is {}",
            entry.kind
        )));
    }
    let raw = program
        .block(&wanted)
        .ok_or_else(|| Failure::input(format!("{wanted} cannot be read in folder {folder}")))?;
    if is_system_block(raw) {
        return Err(Failure::input(format!(
            "{wanted} is a Siemens system block and cannot be kept"
        )));
    }
    if !matches!(program.lift(entry), Status::Lifted(_)) {
        return Err(Failure::input(format!(
            "{wanted} is not lifted and is copied already: nothing to keep"
        )));
    }
    let edits = store
        .edits(Some(&folder), Rows::InForce)
        .map_err(|e| Failure::input(e.to_string()))?;
    if edits
        .iter()
        .any(|e| e.block.eq_ignore_ascii_case(&wanted) && e.text.is_some())
    {
        return Err(Failure::input(format!(
            "{wanted} has an edit in force and cannot be kept; take it back with \
             `sclbench edit {} {wanted} --revert`",
            project.display()
        )));
    }
    let hash = content_hash(raw);
    Ok((store, folder, wanted, hash))
}

/// Every refusal of `sclbench keep-original`, without storing anything.
fn validated(
    project: &Path,
    block: &str,
    reason: &str,
    folder: Option<&str>,
) -> Result<(Store, KeepDecision), Failure> {
    let (store, folder, wanted, hash) = checked(project, block, folder)?;
    if let Some(why) = interface_refusal(project, &store, &folder, &wanted)? {
        return Err(Failure::input(format!("{wanted}: {why}")));
    }
    let decision = KeepDecision {
        folder,
        block: wanted,
        content_hash: hash,
        hash_version: HASH_VERSION,
        reason: reason.trim().to_owned(),
        kept_by: os_user(),
        kept_at: String::new(),
    };
    Ok((store, decision))
}

/// What the block looked like in the written copy when a keep was withdrawn.
#[derive(Debug, Clone, PartialEq, Eq)]
enum CopyState {
    /// Its content hash in the copy.
    Block(String),
    Missing,
    NoCopy,
    Unreadable(String),
}

impl CopyState {
    fn describe(&self, original_hash: &str) -> String {
        match self {
            CopyState::Block(hash) if hash == original_hash => "it now equals the original".into(),
            CopyState::Block(_) => "it now differs from the original".into(),
            CopyState::Missing => "it is now missing".into(),
            CopyState::NoCopy => "no written copy is recorded now".into(),
            CopyState::Unreadable(why) => format!("the written copy cannot be read now: {why}"),
        }
    }
}

/// The state of `block` in the latest written copy.
fn copy_state(
    project: &Path,
    store: &Store,
    folder: &str,
    block: &str,
) -> Result<CopyState, Failure> {
    let Some((copy, _)) = latest_verify(store)? else {
        return Ok(CopyState::NoCopy);
    };
    if !copy.exists() {
        return Ok(CopyState::Unreadable(format!(
            "the written copy is gone: {}",
            copy.display()
        )));
    }
    let pair = match equivalence::load_pair(project, &copy, Some(folder), None) {
        Ok(pair) => pair,
        Err(failure) => return Ok(CopyState::Unreadable(failure.message())),
    };
    let wanted = normalize_block(block);
    Ok(pair
        .new
        .iter()
        .find(|b| normalize_block(&format!("{}{}", b.kind, b.number)) == wanted)
        .map_or(CopyState::Missing, |b| CopyState::Block(content_hash(b))))
}

/// A keep taken back by the window: the exact decision and the block's state in the written copy
/// when it was taken back. Undo stores the decision again only while the copy still has that state.
#[derive(Debug, Clone)]
pub struct WithdrawnKeep {
    decision: KeepDecision,
    copy_state: CopyState,
}

/// Takes a keep back and keeps what undo needs: the decision as it was (reason, who, time) and
/// the block's state in the written copy at the moment of the withdrawal. Nothing is written in
/// STEP 7.
pub fn withdraw_with_undo(
    project: &Path,
    folder: &str,
    block: &str,
) -> Result<WithdrawnKeep, Failure> {
    if !crate::project::is_store(project) {
        return Err(Failure::input(format!(
            "{}: keeps are kept in a .sclb",
            project.display()
        )));
    }
    let wanted = normalize_block(block);
    let mut store = Store::open(project).map_err(|e| Failure::input(e.to_string()))?;
    let Some(decision) = store
        .keep_decision(folder, &wanted)
        .map_err(|e| Failure::input(e.to_string()))?
    else {
        return Err(Failure::input(format!(
            "{wanted} has no keep stored in folder {folder}"
        )));
    };
    let copy_state = copy_state(project, &store, folder, &wanted)?;
    if !store
        .unset_keep_decision(folder, &wanted)
        .map_err(|e| Failure::input(e.to_string()))?
    {
        return Err(Failure::input(format!(
            "{wanted} has no keep stored in folder {folder}"
        )));
    }
    Ok(WithdrawnKeep {
        decision,
        copy_state,
    })
}

/// Undoes a withdrawal: stores the same decision again (reason, who and time as they were) while
/// the block's state in the written copy is still the one it had when the keep was withdrawn.
/// Nothing is written in STEP 7.
pub fn undo(project: &Path, withdrawn: &WithdrawnKeep) -> Result<KeepDecision, Failure> {
    let decision = &withdrawn.decision;
    let (mut store, folder, block, hash) =
        checked(project, &decision.block, Some(&decision.folder))?;
    if !folder.eq_ignore_ascii_case(&decision.folder)
        || !block.eq_ignore_ascii_case(&decision.block)
    {
        return Err(Failure::input(format!(
            "{} changed since it was kept: keep it again",
            decision.block
        )));
    }
    if hash != decision.content_hash || decision.hash_version != HASH_VERSION {
        return Err(Failure::input(format!(
            "{block} changed since its original was kept: the keep no longer matches; keep it again"
        )));
    }
    let now = copy_state(project, &store, &folder, &block)?;
    if now != withdrawn.copy_state {
        return Err(Failure::input(format!(
            "{block}: the block changed in the written copy since the keep was withdrawn ({})",
            now.describe(&decision.content_hash)
        )));
    }
    if let Some(why) = interface_refusal(project, &store, &folder, &block)? {
        return Err(Failure::input(format!("{block}: {why}")));
    }
    let restored = KeepDecision {
        folder: folder.clone(),
        block: block.clone(),
        content_hash: decision.content_hash.clone(),
        hash_version: decision.hash_version,
        reason: decision.reason.clone(),
        kept_by: decision.kept_by.clone(),
        kept_at: decision.kept_at.clone(),
    };
    if let Some(existing) = store
        .keep_decision(&folder, &block)
        .map_err(|e| Failure::input(e.to_string()))?
    {
        if existing == restored {
            return Ok(existing);
        }
        return Err(Failure::input(format!(
            "{block} has been kept again since the withdrawal; take that keep back first"
        )));
    }
    store
        .restore_keep_decision(&restored)
        .map_err(|e| keep_store_error(project, e))?;
    store
        .keep_decision(&folder, &block)
        .map_err(|e| Failure::input(e.to_string()))?
        .ok_or_else(|| Failure::input("the keep was not stored"))
}

/// `sclbench keep-original PLANT.sclb BLOCK --dry-run`: checks every refusal, stores nothing.
pub fn dry_run(
    project: &Path,
    block: &str,
    reason: &str,
    folder: Option<&str>,
    json: bool,
) -> Result<(), Failure> {
    let (_, decision) = validated(project, block, reason, folder)?;
    if json {
        let text = serde_json::to_string_pretty(&serde_json::json!({
            "dry_run": true,
            "folder": decision.folder,
            "block": decision.block,
            "content_hash": decision.content_hash,
            "hash_version": decision.hash_version,
        }))
        .map_err(|e| Failure::input(e.to_string()))?;
        return outln!("{text}");
    }
    outln!(
        "would keep\t{}\t{}\thash\t{}",
        decision.folder,
        decision.block,
        decision.content_hash
    )
}

/// `sclbench keep-original PLANT.sclb BLOCK [--reason T] [--folder ID]`:
/// checks every refusal, then stores the decision.
pub fn keep(
    project: &Path,
    block: &str,
    reason: &str,
    folder: Option<&str>,
    json: bool,
) -> Result<(), Failure> {
    let (mut store, decision) = validated(project, block, reason, folder)?;
    let folder = decision.folder.clone();
    let wanted = decision.block.clone();
    store
        .set_keep_decision(&decision)
        .map_err(|e| keep_store_error(project, e))?;
    let saved = store
        .keep_decision(&folder, &wanted)
        .map_err(|e| Failure::input(e.to_string()))?
        .ok_or_else(|| Failure::input("the keep was not stored"))?;
    if json {
        let text = serde_json::to_string_pretty(&Listed::from(&saved))
            .map_err(|e| Failure::input(e.to_string()))?;
        return outln!("{text}");
    }
    outln!(
        "kept\t{}\t{}\thash\t{}\tby\t{}\tat\t{}",
        saved.folder,
        saved.block,
        saved.content_hash,
        saved.kept_by,
        saved.kept_at
    )
}

/// `sclbench keep-original PLANT.sclb BLOCK --withdraw`: takes the keep back.
pub fn withdraw(
    project: &Path,
    block: &str,
    folder: Option<&str>,
    json: bool,
) -> Result<(), Failure> {
    if !crate::project::is_store(project) {
        return Err(Failure::input(format!(
            "{}: keeps are kept in a .sclb",
            project.display()
        )));
    }
    let wanted = normalize_block(block);
    let mut store = Store::open(project).map_err(|e| Failure::input(e.to_string()))?;
    let folder = match folder {
        Some(folder) => folder.to_owned(),
        None => {
            let matching: Vec<_> = store
                .keep_decisions()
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
                        return no_decision(&wanted, false, json);
                    }
                }
                _ => {
                    return Err(Failure::input(format!(
                        "{wanted} is kept in more than one folder; pass --folder"
                    )));
                }
            }
        }
    };
    let withdrawn = store
        .unset_keep_decision(&folder, &wanted)
        .map_err(|e| Failure::input(e.to_string()))?;
    no_decision(&wanted, withdrawn, json)
}

fn no_decision(block: &str, withdrawn: bool, json: bool) -> Result<(), Failure> {
    if json {
        outln!(
            "{}",
            serde_json::json!({ "block": block, "withdrawn": withdrawn })
        )?;
    } else if withdrawn {
        outln!("withdrawn\t{block}")?;
    } else {
        outln!("no keep\t{block}")?;
    }
    Ok(())
}

/// `sclbench keep-original list [PLANT.sclb] [--json]`: lists the kept blocks.
pub fn list(project: &Path, folder: Option<&str>, json: bool) -> Result<(), Failure> {
    if !crate::project::is_store(project) {
        return Err(Failure::input(format!(
            "{}: keeps are kept in a .sclb",
            project.display()
        )));
    }
    let store = Store::open(project).map_err(|e| Failure::input(e.to_string()))?;
    let rows: Vec<Listed> = (store
        .keep_decisions()
        .map_err(|e| Failure::input(e.to_string()))?)
    .iter()
    .filter(|k| folder.is_none_or(|f| k.folder.eq_ignore_ascii_case(f)))
    .map(Listed::from)
    .collect();
    if json {
        let text = serde_json::to_string_pretty(&serde_json::json!({
            "blocks": rows,
            "count": rows.len(),
        }))
        .map_err(|e| Failure::input(e.to_string()))?;
        return outln!("{text}");
    }
    for row in &rows {
        outln!(
            "kept\t{}\t{}\thash\t{}\treason\t{}\tby\t{}\tat\t{}",
            row.folder,
            row.block,
            row.content_hash,
            row.reason,
            row.kept_by,
            row.kept_at
        )?;
    }
    outln!("kept\t{}", rows.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_store_refusal_keeps_the_keep_message() {
        let err = keep_store_error(
            Path::new("PLANT.sclb"),
            sclbench_db::Error::KeepWhileEdited {
                folder: "00000001".into(),
                block: "FC1".into(),
            },
        );
        assert_eq!(
            err.message(),
            "FC1 has an edit in force and cannot be kept; take it back with `sclbench edit PLANT.sclb FC1 --revert`"
        );
    }
}
