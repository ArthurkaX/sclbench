//! The sync file beside a block: matching it to the text in force, the
//! previous edit, and writing the new source without racing a newer file.

use super::proof;
use super::{Context, Listed, Request};
use std::io::Write;
use std::path::{Path, PathBuf};

pub(super) fn sync_text(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(crate::text::read(&bytes).text)
}

fn sync_bytes(text: &str) -> Result<Vec<u8>, String> {
    if let Some(ch) = crate::text::cp1252_missing(text) {
        return Err(format!(
            "the character {ch:?} has no place in cp1252, STEP 7's code page"
        ));
    }
    let crlf = text.replace("\r\n", "\n").replace('\n', "\r\n");
    Ok(crate::text::ansi(&crlf).0)
}

/// The byte span (start of the gap before it to its end) of the unit `block` names in a
/// multi-block source.
fn unit_span(text: &str, block: &str) -> Option<(usize, usize)> {
    let split = sclbench_awl::split_source(text.as_bytes());
    if split.units.len() <= 1 {
        return None;
    }
    let empty = std::collections::BTreeMap::new();
    split
        .units
        .iter()
        .zip(&split.gaps)
        .find_map(|(unit, (from, _))| {
            let ident = crate::text::text(&unit.identifier, "windows-1251");
            sclbench_awl::unit_block_name(&ident, &empty)
                .is_some_and(|n| n.eq_ignore_ascii_case(block))
                .then_some((*from, unit.byte_end))
        })
}

/// The block's piece of a sync file: the whole file when it holds one block, else the unit's
/// own span as the sync's parts rule gives it.
fn block_piece(text: &str, block: &str) -> Option<String> {
    let split = sclbench_awl::split_source(text.as_bytes());
    if split.units.len() <= 1 {
        return Some(text.to_string());
    }
    let (start, end) = unit_span(text, block)?;
    Some(text[start..end].to_string())
}

/// A sync file holding several blocks keeps the others: `new_text` replaces only `block`'s
/// piece.
fn with_block(old_text: &str, block: &str, new_text: &str) -> Result<String, String> {
    let split = sclbench_awl::split_source(old_text.as_bytes());
    if split.units.len() <= 1 {
        return Ok(new_text.to_string());
    }
    let (start, end) = unit_span(old_text, block)
        .ok_or_else(|| format!("the sync file holds several blocks and none is {block}"))?;
    let mut out = String::with_capacity(old_text.len() + new_text.len());
    out.push_str(&old_text[..start]);
    out.push_str(new_text);
    out.push_str(&old_text[end..]);
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SyncState {
    None,
    Match,
    Previous,
    /// The file equals the edit directly before a take-names edit in force;
    /// `proof` must still show that only names changed between the two.
    Candidate {
        previous_id: i64,
        previous_text: String,
    },
    Mismatch(String),
    Missing(String),
}

pub(super) const TAKE_NAMES_NOTE: &str = "take names from backup ";

fn describe_file_holds(text: &str, ctx: &Context) -> String {
    if text == ctx.generated.text {
        return "it holds the generated source".into();
    }
    if let Some(edit) = ctx
        .edits
        .iter()
        .rev()
        .find(|e| e.text.as_deref() == Some(text))
    {
        return format!("it holds edit #{} ({})", edit.id, edit.note);
    }
    "it holds neither the text in force nor an edit of the block (changed meanwhile)".into()
}

pub(super) fn sync_state(req: &Request<'_>, ctx: &Context) -> SyncState {
    let Some(path) = req.sync_file else {
        return SyncState::None;
    };
    let current = match sync_text(path) {
        Ok(text) => text,
        Err(why) => return SyncState::Missing(why),
    };
    let piece = match block_piece(&current, req.block) {
        Some(piece) => piece,
        None => {
            return SyncState::Mismatch(format!(
                "the sync file {} holds several blocks and none is {}",
                path.display(),
                req.block
            ));
        }
    };
    if piece == ctx.text {
        return SyncState::Match;
    }
    let mismatch = || {
        SyncState::Mismatch(format!(
            "the sync file {} does not hold the block text in force: {}",
            path.display(),
            describe_file_holds(&piece, ctx)
        ))
    };
    let Some(force_id) = ctx.force_id else {
        return mismatch();
    };
    let Some(index) = ctx.edits.iter().position(|e| e.id == force_id) else {
        return mismatch();
    };
    if index == 0 || !ctx.edits[index].note.starts_with(TAKE_NAMES_NOTE) {
        return mismatch();
    }
    let previous = &ctx.edits[index - 1];
    let previous_text = previous
        .text
        .clone()
        .unwrap_or_else(|| previous.base.clone());
    if piece != previous_text {
        return mismatch();
    }
    SyncState::Candidate {
        previous_id: previous.id,
        previous_text,
    }
}

pub(super) fn resolve_sync(
    req: &Request<'_>,
    sync: SyncState,
    ctx: &Context,
    listed: &Listed,
) -> SyncState {
    match sync {
        SyncState::Candidate {
            previous_id,
            previous_text,
        } => match proof::prove_names_only(&previous_text, &ctx.text, &listed.udts) {
            Ok(_) => SyncState::Previous,
            Err(why) => {
                let path = req
                    .sync_file
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                let note = ctx
                    .edits
                    .iter()
                    .find(|e| e.id == previous_id)
                    .map(|e| e.note.as_str())
                    .unwrap_or("");
                SyncState::Mismatch(format!(
                    "the sync file {path} holds edit #{previous_id} ({note}), but the edit \
                     in force is not proved to be that edit with only names changed: {why}"
                ))
            }
        },
        other => other,
    }
}

pub(super) fn apply_sync_only(listed: &mut Listed, sync_only: bool) {
    if sync_only {
        // The edit in force already has the names; only the sync file is
        // behind. A repeated M offers only to update the file.
        listed.sync_only = true;
        listed.offers.clear();
        listed.matched.sure = 0;
        listed.matched.unsure = 0;
    }
}

pub(super) struct PendingSync {
    target: PathBuf,
    pub(super) temp: PathBuf,
    old_text: String,
}

pub(super) fn prepare_sync(
    path: &Path,
    block: &str,
    old_text: &str,
    new_text: &str,
) -> Result<PendingSync, String> {
    let full = with_block(old_text, block, new_text)?;
    let bytes = sync_bytes(&full)?;
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("sync");
    let temp = dir.join(format!(".{name}.takenames-{}.tmp", std::process::id()));
    let mut file = std::fs::File::create(&temp).map_err(|e| format!("{}: {e}", temp.display()))?;
    file.write_all(&bytes)
        .map_err(|e| format!("{}: {e}", temp.display()))?;
    file.sync_all()
        .map_err(|e| format!("{}: {e}", temp.display()))?;
    Ok(PendingSync {
        target: path.to_path_buf(),
        temp,
        old_text: old_text.to_owned(),
    })
}

pub(super) fn finish_sync(pending: PendingSync) -> Result<(), String> {
    let current = match sync_text(&pending.target) {
        Ok(text) => text,
        Err(why) => {
            let _ = std::fs::remove_file(&pending.temp);
            return Err(format!("the sync file changed while writing: {why}"));
        }
    };
    if current != pending.old_text {
        let _ = std::fs::remove_file(&pending.temp);
        return Err("the sync file changed meanwhile".into());
    }
    std::fs::rename(&pending.temp, &pending.target).map_err(|e| {
        let _ = std::fs::remove_file(&pending.temp);
        format!("{}: {e}", pending.target.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sync_file_changed_between_prepare_and_finish_is_left_alone() {
        let dir = std::env::temp_dir().join(format!(
            "take-names-sync-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("db1.scl");
        std::fs::write(&target, "old text\n").unwrap();
        let pending = prepare_sync(&target, "DB1", "old text\n", "new text\n").unwrap();
        let temp = pending.temp.clone();
        assert!(temp.is_file());
        std::fs::write(&target, "changed meanwhile\n").unwrap();
        let why = finish_sync(pending).unwrap_err();
        assert!(why.contains("changed meanwhile"), "{why}");
        assert!(!temp.exists());
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            "changed meanwhile\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_multi_block_sync_file_keeps_the_other_blocks_and_its_own_block_piece_matches() {
        let old = "DATA_BLOCK DB 1\n  STRUCT\n    STAT0 : INT ;\n  END_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n\nDATA_BLOCK DB 2\n  STRUCT\n    b : REAL ;\n  END_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n";
        let new =
            "DATA_BLOCK DB 1\n  STRUCT\n    a : INT ;\n  END_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n";
        let piece = block_piece(old, "DB1").unwrap();
        assert!(piece.contains("STAT0"));
        assert!(!piece.contains("DB 2"));
        assert!(block_piece(old, "DB9").is_none());
        let dir =
            std::env::temp_dir().join(format!("take-names-sync-multi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("batch.scl");
        std::fs::write(&target, old).unwrap();
        let pending = prepare_sync(&target, "DB1", old, new).unwrap();
        finish_sync(pending).unwrap();
        let got = std::fs::read_to_string(&target).unwrap();
        assert!(got.contains("a : INT"), "{got}");
        assert!(got.contains("b : REAL"), "{got}");
        assert!(got.contains("DATA_BLOCK DB 2"), "{got}");
        assert!(!got.contains("STAT0"), "{got}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
