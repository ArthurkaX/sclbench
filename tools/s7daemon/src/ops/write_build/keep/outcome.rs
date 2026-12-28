use crate::blocks;
use crate::sources::SourceKind;
use serde_json::Value;
use std::path::Path;

/// A confirmed keep must carry the fingerprint of its dry run: a check without one cannot be
/// confirmed (the command line's own keep has no check to confirm).
pub fn require_fingerprint(dry_run: bool, fingerprint: Option<&str>) -> Result<(), String> {
    if !dry_run && fingerprint.is_none_or(|f| f.trim().is_empty()) {
        return Err("keep-original needs the fingerprint of its dry run: check again".into());
    }
    Ok(())
}

/// One keep-original request, for the command line or the link.
pub struct KeepRequest<'a> {
    pub sclb: &'a Path,
    pub block: &'a str,
    pub reason: &'a str,
    /// The program folder (or program name) to use when the copy has several programs.
    pub plc: Option<&'a str>,
    pub dry_run: bool,
    /// The plan fingerprint the dry run returned: when given, the plan built under the write
    /// lock must still have this one before any backup is made.
    pub expect_fingerprint: Option<&'a str>,
    pub progress: &'a mut dyn FnMut(&str),
    pub step: &'a mut dyn FnMut(&str, &str),
}

/// The block name as `sclbench` names it (`FC100`, `FB20`).
pub(super) fn norm_block(block: &str) -> String {
    blocks::parse_block(block).unwrap_or_else(|| block.trim().to_ascii_uppercase())
}

/// One source with every unit of the block cut out of it.
#[derive(Debug, Clone)]
pub(super) struct SourcePlan {
    pub(super) source: String,
    pub(super) kind: SourceKind,
    pub(super) raw: Vec<u8>,
    pub(super) cut: Vec<u8>,
    /// One line per removed unit: `unit 2 of 58 (lines 20-40)`.
    pub(super) units: Vec<String>,
    /// The removed units joined for one-line displays.
    pub(super) unit: String,
    pub(super) remaining_units: usize,
}

/// One source whose units defining the block are cut.
#[derive(Debug, Clone, Default)]
pub struct KeepSource {
    pub source: String,
    pub kind: String,
    /// One line per removed unit: `unit 2 of 58 (lines 20-40)`.
    pub units: Vec<String>,
    /// The removed units joined for one-line displays.
    pub unit: String,
    pub remaining: usize,
}

/// What the operation found and did, as the command and the channel report it.
#[derive(Debug, Clone, Default)]
pub struct KeepOutcome {
    pub dry_run: bool,
    pub ok: bool,
    pub block: String,
    pub copy: String,
    pub folder: String,
    pub plc: String,
    pub sources: Vec<KeepSource>,
    pub callers: Vec<String>,
    pub backup: String,
    pub sync: String,
    pub warnings: Vec<String>,
    pub refused: Option<String>,
    /// A digest of what the plan was built from (the copy, program, source cuts, callers and
    /// their content), excluding the backup's name. Sent by the dry run and checked again under
    /// the write lock before the backup.
    pub fingerprint: String,
}

impl KeepOutcome {
    pub fn summary(&self) -> String {
        if let Some(why) = &self.refused {
            return format!("keep-original refused: {why}");
        }
        if self.dry_run {
            let names: Vec<&str> = self.sources.iter().map(|s| s.source.as_str()).collect();
            let cut = match names.as_slice() {
                [] => String::new(),
                [one] => format!(", cutting its unit from {one}"),
                many => format!(", cutting its units from {}", many.join(", ")),
            };
            return format!("would keep {} in {}{cut}", self.block, self.copy);
        }
        format!("{} kept as the original in {}", self.block, self.copy)
    }

    pub fn json(&self) -> Value {
        let sources: Vec<Value> = self
            .sources
            .iter()
            .map(|s| {
                serde_json::json!({
                    "source": s.source,
                    "kind": s.kind,
                    "unit": s.unit,
                    "units": s.units,
                    "remaining": s.remaining,
                })
            })
            .collect();
        serde_json::json!({
            "action": "keep_original",
            "ok": self.ok,
            "dry_run": self.dry_run,
            "block": self.block,
            "copy": self.copy,
            "folder": self.folder,
            "plc": self.plc,
            "sources": sources,
            "callers": self.callers,
            "backup": self.backup,
            "sync": self.sync,
            "warnings": self.warnings,
            "fingerprint": self.fingerprint,
            "summary": self.summary(),
            "refused": self.refused,
        })
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("{}\n", self.summary()));
        out.push_str(&format!("block\t{}\n", self.block));
        out.push_str(&format!("copy\t{}\n", self.copy));
        if self.sources.is_empty() {
            out.push_str("source\tnone\n");
        }
        for src in &self.sources {
            out.push_str(&format!("source\t{}\n", src.source));
            for unit in &src.units {
                out.push_str(&format!("unit\t{unit}\n"));
            }
        }
        out.push_str(&format!("callers\t{}\n", self.callers.join(", ")));
        out.push_str(&format!("backup\t{}\n", self.backup));
        for w in &self.warnings {
            out.push_str(&format!("warning\t{w}\n"));
        }
        out
    }
}
