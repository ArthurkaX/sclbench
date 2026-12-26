//! The import's outcome per block and `import.json`, as `ops::import_build` writes it: `sclbench
//! runs add --from`, `vm import`, chain and `build --patch` read it (`kind`, `compiled`, `failed`,
//! `kept`, `blocks[].item/verb/outcome/note`, `error`, `build`).

use serde_json::{Value, json};
use std::collections::BTreeMap;

/// One block's outcome, as `import.json` lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    pub item: String,
    /// The order line's verb: `source`, `copy`, `library`, `restore`, `generate`, `copy-other`,
    /// `generate-other`, `drop`; `symbols` for a patch's table, empty for a block of no line.
    pub verb: &'static str,
    /// `compiled`, `kept`, `failed`, `put-back`, `dropped`.
    pub outcome: &'static str,
    pub note: String,
}

impl Done {
    pub fn new(
        item: &str,
        verb: &'static str,
        outcome: &'static str,
        note: impl Into<String>,
    ) -> Done {
        Done {
            item: item.into(),
            verb,
            outcome,
            note: note.into(),
        }
    }

    pub fn json(&self) -> Value {
        json!({"item": self.item, "verb": self.verb, "outcome": self.outcome, "note": self.note})
    }
}

/// Each block's last outcome, in the order its first was recorded (`Record-Block`: a block
/// recorded again keeps its place).
#[derive(Debug, Default)]
pub(super) struct Records {
    /// The verb of each block's line (the last line of a block named twice).
    pub verbs: BTreeMap<String, &'static str>,
    pub list: Vec<Done>,
}

impl Records {
    pub(super) fn record(&mut self, item: &str, outcome: &'static str, note: impl Into<String>) {
        let verb = self.verbs.get(item).copied().unwrap_or("");
        let done = Done::new(item, verb, outcome, note);
        match self.list.iter_mut().find(|d| d.item == item) {
            Some(d) => *d = done,
            None => self.list.push(done),
        }
    }

    pub(super) fn has(&self, item: &str) -> bool {
        self.list.iter().any(|d| d.item == item)
    }
}

/// The counts `import.json` carries beside the blocks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts {
    /// Sources of the build that wrote their block.
    pub compiled: usize,
    /// Each failure said (a block may fail twice: a copy, then its put-back).
    pub failed: Vec<String>,
    /// Lines that compile no source of the build: copies, library blocks, restores, generated.
    pub kept: usize,
    pub dropped: usize,
    /// Blocks recompiled after the main compile to resolve time stamp conflicts.
    pub recompiled: usize,
    /// Blocks whose time stamp conflict remains after every pass, in `project stamps` order.
    pub in_conflict: Vec<String>,
    /// Why each block in `in_conflict` is still in conflict, by block.
    pub conflict_reasons: BTreeMap<String, String>,
}

/// `import.json`: what `Write-Summary` wrote; `error` only when the import stopped.
pub(super) fn summary(
    project: &str,
    build: &str,
    started: &str,
    counts: &Counts,
    blocks: &[Done],
    error: Option<&str>,
) -> Value {
    let mut v = json!({
        "kind": "import",
        "project": project,
        "build": build,
        "started": started,
        "finished": iso_now(),
        "compiled": counts.compiled,
        "failed": counts.failed.len(),
        "kept": counts.kept,
        "dropped": counts.dropped,
        "recompiled": counts.recompiled,
        "in_conflict": counts.in_conflict,
        "conflict_reasons": counts.conflict_reasons,
        "blocks": blocks.iter().map(Done::json).collect::<Vec<_>>(),
    });
    if let Some(e) = error {
        v["error"] = e.into();
    }
    v
}

/// Now in UTC, `2026-12-11T09:30:00Z`.
pub(super) fn iso_now() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}
