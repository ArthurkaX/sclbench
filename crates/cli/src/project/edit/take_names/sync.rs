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
    if current == ctx.text {
        return SyncState::Match;
    }
    if sclbench_awl::split_source(current.as_bytes()).units.len() > 1 {
        return SyncState::Mismatch(format!(
            "the sync file {} holds several blocks, not only {}'s source: take-names updates \
             only a file holding this block alone",
            path.display(),
            req.block
        ));
    }
    let mismatch = || {
        SyncState::Mismatch(format!(
            "the sync file {} does not hold the block text in force: {}",
            path.display(),
            describe_file_holds(&current, ctx)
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
    if current != previous_text {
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
    old_text: &str,
    new_text: &str,
) -> Result<PendingSync, String> {
    let bytes = sync_bytes(new_text)?;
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
        let pending = prepare_sync(&target, "old text\n", "new text\n").unwrap();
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
}
