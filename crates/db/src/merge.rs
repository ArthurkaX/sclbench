//! Per-block merge decisions for reconciling an offline STEP 7 project
//! against an upload from the PLC.

use crate::{Error, Store};
use rusqlite::params;
use std::fmt;

pub(crate) const CREATE: &str = "
CREATE TABLE merge_decision (
    folder TEXT NOT NULL,
    block TEXT NOT NULL,
    choice TEXT NOT NULL,
    reason TEXT NOT NULL DEFAULT '',
    decided_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    offline_hash TEXT NOT NULL,
    upload_hash TEXT NOT NULL,
    PRIMARY KEY (folder, block)
) WITHOUT ROWID;
";

/// Which side (or combination) is kept for a block in the merged project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeChoice {
    Offline,
    Upload,
    MergedDb,
    Drop,
}

impl MergeChoice {
    pub fn code(self) -> &'static str {
        match self {
            Self::Offline => "offline",
            Self::Upload => "upload",
            Self::MergedDb => "merged-db",
            Self::Drop => "drop",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "offline" => Some(Self::Offline),
            "upload" => Some(Self::Upload),
            "merged-db" => Some(Self::MergedDb),
            "drop" => Some(Self::Drop),
            _ => None,
        }
    }
}

impl fmt::Display for MergeChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// A stored per-block merge decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeDecision {
    pub folder: String,
    pub block: String,
    pub choice: MergeChoice,
    pub reason: String,
    pub decided_at: String,
    pub offline_hash: String,
    pub upload_hash: String,
}

/// Input for [`Store::set_merge_decision`].
pub struct NewMergeDecision<'a> {
    pub folder: &'a str,
    pub block: &'a str,
    pub choice: MergeChoice,
    pub reason: &'a str,
    pub offline_hash: &'a str,
    pub upload_hash: &'a str,
}

impl Store {
    /// Stores or updates a per-block merge decision and records it in `history`.
    pub fn set_merge_decision(&mut self, decision: &NewMergeDecision<'_>) -> Result<(), Error> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO merge_decision
                (folder, block, choice, reason, offline_hash, upload_hash)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(folder, block) DO UPDATE SET
                choice = excluded.choice,
                reason = excluded.reason,
                decided_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now'),
                offline_hash = excluded.offline_hash,
                upload_hash = excluded.upload_hash",
            params![
                decision.folder,
                decision.block,
                decision.choice.code(),
                decision.reason,
                decision.offline_hash,
                decision.upload_hash,
            ],
        )?;
        let detail = if decision.reason.is_empty() {
            format!(
                "{} {} -> {}",
                decision.folder,
                decision.block,
                decision.choice.code()
            )
        } else {
            format!(
                "{} {} -> {} ({})",
                decision.folder,
                decision.block,
                decision.choice.code(),
                decision.reason
            )
        };
        tx.execute(
            "INSERT INTO history (source, action, detail) VALUES ('user', 'merge-set', ?1)",
            [detail],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Removes a per-block merge decision; returns `true` if a row was removed.
    pub fn unset_merge_decision(&mut self, folder: &str, block: &str) -> Result<bool, Error> {
        let tx = self.conn.transaction()?;
        let changed = tx.execute(
            "DELETE FROM merge_decision WHERE folder = ?1 AND block = ?2",
            params![folder, block],
        )?;
        if changed > 0 {
            tx.execute(
                "INSERT INTO history (source, action, detail) VALUES ('user', 'merge-unset', ?1)",
                [format!("{folder} {block}")],
            )?;
        }
        tx.commit()?;
        Ok(changed > 0)
    }

    /// Lists stored merge decisions, optionally filtered by `folder`.
    pub fn merge_decisions(&self, folder: Option<&str>) -> Result<Vec<MergeDecision>, Error> {
        let sql = match folder {
            Some(_) => {
                "SELECT folder, block, choice, reason, decided_at, offline_hash, upload_hash
                 FROM merge_decision WHERE folder = ?1 ORDER BY folder, block"
            }
            None => {
                "SELECT folder, block, choice, reason, decided_at, offline_hash, upload_hash
                 FROM merge_decision ORDER BY folder, block"
            }
        };
        let mut stmt = self.conn.prepare(sql)?;
        let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<(
            String,
            String,
            String,
            String,
            String,
            String,
            String,
        )> {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
            ))
        };
        let rows = match folder {
            Some(f) => stmt.query_map([f], map_row)?,
            None => stmt.query_map([], map_row)?,
        };
        let mut out = Vec::new();
        for item in rows {
            let (folder, block, choice_str, reason, decided_at, offline_hash, upload_hash) = item?;
            let choice =
                MergeChoice::from_code(&choice_str).ok_or_else(|| Error::UnknownMergeChoice {
                    folder: folder.clone(),
                    block: block.clone(),
                    choice: choice_str,
                })?;
            out.push(MergeDecision {
                folder,
                block,
                choice,
                reason,
                decided_at,
                offline_hash,
                upload_hash,
            });
        }
        Ok(out)
    }
}
