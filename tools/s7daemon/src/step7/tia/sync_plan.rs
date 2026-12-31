//! Pure planner for syncing a TIA Portal program's exported files into `view/<plc>/Blocks`.

use crate::step7::tia::protocol::{BlockEntry, ExportOutcome};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileAction {
    /// Write `bytes` to `file` (and stage it if `stage` is true).
    Write {
        file: String,
        bytes: Vec<u8>,
        added: bool,
        stage: bool,
    },
    /// Already matches exported bytes on disk, but differs from HEAD (interrupted run): commit it.
    StageExisting { file: String },
    /// Remove `file` from disk and stage its removal.
    Remove { file: String },
    /// User edited on disk since last commit: never overwrite, remove, or stage.
    KeepEdited { file: String },
}

#[derive(Debug, Default)]
pub struct PlanInput {
    /// Full listing of blocks and UDTs returned by TIA.
    pub blocks: Vec<BlockEntry>,
    /// Per-block export outcomes from `s7tia`.
    pub outcomes: Vec<ExportOutcome>,
    /// Successfully exported files: filename -> raw bytes.
    pub exported: BTreeMap<String, Vec<u8>>,
    /// Existing files in `view/<plc>/Blocks`: filename -> raw bytes.
    pub disk: BTreeMap<String, Vec<u8>>,
    /// Files at the last git commit in `view/<plc>/Blocks`: filename -> raw bytes.
    pub base: BTreeMap<String, Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SyncPlan {
    pub actions: Vec<FileAction>,
    pub added: usize,
    pub changed: usize,
    pub removed: usize,
    pub unchanged: usize,
    pub restored: usize,
    pub protected: Vec<String>,
    pub failed: Vec<(String, String)>,
    pub kept_edited: Vec<String>,
}

impl SyncPlan {
    /// True when at least one planned action should produce a git commit.
    pub fn has_commit_changes(&self) -> bool {
        self.actions.iter().any(|a| {
            matches!(
                a,
                FileAction::Write { stage: true, .. }
                    | FileAction::StageExisting { .. }
                    | FileAction::Remove { .. }
            )
        })
    }

    /// True when any action changes the working tree or commit.
    pub fn has_changes(&self) -> bool {
        self.added > 0 || self.changed > 0 || self.removed > 0 || self.restored > 0
    }

    pub fn has_errors(&self) -> bool {
        !self.failed.is_empty() || !self.kept_edited.is_empty()
    }

    /// Short result line in words: `3 added, 1 changed, 126 unchanged` (zero counts omitted;
    /// `no changes, 130 blocks` when nothing changed).
    pub fn summary_line(&self) -> String {
        if self.added == 0 && self.changed == 0 && self.removed == 0 && self.restored == 0 {
            return format!("no changes, {} blocks", self.unchanged);
        }
        let mut parts = Vec::new();
        if self.added > 0 {
            parts.push(format!("{} added", self.added));
        }
        if self.changed > 0 {
            parts.push(format!("{} changed", self.changed));
        }
        if self.removed > 0 {
            parts.push(format!("{} removed", self.removed));
        }
        if self.restored > 0 {
            parts.push(format!("{} restored", self.restored));
        }
        if self.unchanged > 0 {
            parts.push(format!("{} unchanged", self.unchanged));
        }
        parts.join(", ")
    }

    /// Format kept-edit warnings as `<stem> kept: edited on disk`.
    pub fn kept_edited_lines(&self) -> Vec<String> {
        self.kept_edited
            .iter()
            .map(|f| {
                let stem = f.rsplit_once('.').map(|(s, _)| s).unwrap_or(f);
                format!("{stem} kept: edited on disk")
            })
            .collect()
    }
}

/// Same filename sanitization as `tools/s7tia/Helpers.cs` `ExportPaths.SanitizeStem`.
pub fn sanitize_stem(name: &str) -> String {
    if name.is_empty() {
        return "_block".to_string();
    }
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if (c as u32) < 0x20 || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            out.push('_');
        } else {
            out.push(c);
        }
    }
    let trimmed = out.trim_end_matches(['.', ' ']);
    let mut s = if trimmed.is_empty() {
        "_block".to_string()
    } else {
        trimmed.to_string()
    };
    let head = s.split('.').next().unwrap_or(&s);
    if is_reserved_win_name(head) {
        s.insert(0, '_');
    }
    s
}

fn is_reserved_win_name(head: &str) -> bool {
    matches!(
        head.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Stem of a filename before its last dot, lowercased.
fn stem_lower(file: &str) -> String {
    file.rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(file)
        .to_lowercase()
}

/// `Motor_1_2` for a block whose safe name is `Motor_1`: s7tia numbers a file only when two blocks
/// share a safe name, so with one such block the file is of another block that is gone.
fn is_numbered_duplicate(file_stem: &str, safe: &str, live: &[String]) -> bool {
    let numbered = file_stem
        .strip_prefix(safe)
        .and_then(|rest| rest.strip_prefix('_'))
        .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()));
    numbered && live.iter().filter(|s| *s == safe).count() > 1
}

/// Equal but for line ends: git keeps `.scl` and `.awl` with LF, the disk and TIA have CRLF.
fn same_text(a: &[u8], b: &[u8]) -> bool {
    fn lf(s: &[u8]) -> impl Iterator<Item = u8> + '_ {
        s.iter()
            .enumerate()
            .filter(|&(i, &c)| c != b'\r' || s.get(i + 1) != Some(&b'\n'))
            .map(|(_, &c)| c)
    }
    a == b || lf(a).eq(lf(b))
}

/// True when a file on disk differs from the last committed version (or was added locally).
fn is_edited_on_disk(
    file: &str,
    disk: &BTreeMap<String, Vec<u8>>,
    base: &BTreeMap<String, Vec<u8>>,
) -> bool {
    match (disk.get(file), base.get(file)) {
        (Some(d), Some(b)) => !same_text(d, b),
        (Some(_), None) => true,
        (None, _) => false,
    }
}

pub fn plan(input: &PlanInput) -> SyncPlan {
    let mut out = SyncPlan::default();

    for o in &input.outcomes {
        if o.know_how {
            out.protected.push(o.name.clone());
        } else if let Some(err) = &o.error {
            out.failed.push((o.name.clone(), err.clone()));
        }
    }

    // Safe lowercased stems of ALL blocks currently in TIA (even those with no export outcome).
    let live_safe_stems: Vec<String> = input
        .blocks
        .iter()
        .map(|b| sanitize_stem(&b.name).to_lowercase())
        .collect();

    // Lowercased stems exported successfully this round (for extension changes like FC1.awl -> FC1.scl).
    let exported_stems: BTreeSet<String> = input.exported.keys().map(|f| stem_lower(f)).collect();

    // 1. Handle every successfully exported file.
    for (file, bytes) in &input.exported {
        let on_disk = input.disk.get(file);
        let in_base = input.base.get(file);

        // File already matches what TIA exported: never treat as a user edit.
        if on_disk.is_some_and(|d| same_text(d, bytes)) {
            if in_base.is_some_and(|b| same_text(b, bytes)) {
                out.unchanged += 1;
            } else {
                // Interrupted run: file was written, commit did not finish.
                if in_base.is_some() {
                    out.changed += 1;
                } else {
                    out.added += 1;
                }
                out.actions
                    .push(FileAction::StageExisting { file: file.clone() });
            }
            continue;
        }

        // File missing on disk but HEAD already has identical bytes: restore silently, no commit.
        if on_disk.is_none() && in_base.is_some_and(|b| same_text(b, bytes)) {
            out.restored += 1;
            out.actions.push(FileAction::Write {
                file: file.clone(),
                bytes: bytes.clone(),
                added: false,
                stage: false,
            });
            continue;
        }

        // File on disk differs from both TIA export and HEAD: user edit, keep it!
        if is_edited_on_disk(file, &input.disk, &input.base) {
            out.kept_edited.push(file.clone());
            out.actions
                .push(FileAction::KeepEdited { file: file.clone() });
            continue;
        }

        // Write new or updated file and stage it.
        let added = in_base.is_none();
        if added {
            out.added += 1;
        } else {
            out.changed += 1;
        }
        out.actions.push(FileAction::Write {
            file: file.clone(),
            bytes: bytes.clone(),
            added,
            stage: true,
        });
    }

    // 2. Handle files on disk that were not exported this round.
    for file in input.disk.keys() {
        if input.exported.contains_key(file) {
            continue;
        }
        let stem = stem_lower(file);
        let replaced_by_other_ext = exported_stems.contains(&stem);
        let matches_live_block = live_safe_stems
            .iter()
            .any(|safe| *safe == stem || is_numbered_duplicate(&stem, safe, &live_safe_stems));

        // Keep file if a block still in TIA maps to this stem (protected, failed, or no outcome)
        // UNLESS that exact stem was exported this round under a different extension.
        if matches_live_block && !replaced_by_other_ext {
            continue;
        }
        if is_edited_on_disk(file, &input.disk, &input.base) {
            out.kept_edited.push(file.clone());
            out.actions
                .push(FileAction::KeepEdited { file: file.clone() });
            continue;
        }
        out.removed += 1;
        out.actions.push(FileAction::Remove { file: file.clone() });
    }

    out
}
