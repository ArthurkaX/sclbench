//! Decisions about blocks that differ from the original after a write
//! (schema 10): the accepted content hashes, both code sides, who decided
//! and why. The row is keyed by folder and block; accepting again replaces
//! the earlier decision for the same block.

use crate::{Error, Store};
use rusqlite::{OptionalExtension, params};

pub(crate) const CREATE: &str = "
CREATE TABLE accept_decision (
    folder TEXT NOT NULL,
    block TEXT NOT NULL,
    original_hash TEXT NOT NULL,
    new_hash TEXT NOT NULL,
    hash_version INTEGER NOT NULL DEFAULT 1,
    fields TEXT NOT NULL DEFAULT '',
    original_code TEXT NOT NULL,
    new_code TEXT NOT NULL,
    detail TEXT NOT NULL DEFAULT '',
    reason TEXT NOT NULL DEFAULT '',
    decided_by TEXT NOT NULL,
    decided_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    PRIMARY KEY (folder, block)
) WITHOUT ROWID;
";

/// A stored acceptance of the difference between the original and the
/// written copy of a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptDecision {
    pub folder: String,
    pub block: String,
    pub original_hash: String,
    pub new_hash: String,
    /// Version of the content hash that produced both side hashes.
    pub hash_version: u32,
    /// Sorted verify fields (MC5CODE, SSBPART, ...) at the decision.
    pub fields: String,
    pub original_code: String,
    pub new_code: String,
    pub detail: String,
    pub reason: String,
    pub decided_by: String,
    pub decided_at: String,
}

impl Store {
    /// Stores or replaces the acceptance of one block's difference.
    pub fn set_accept_decision(&mut self, decision: &AcceptDecision) -> Result<(), Error> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO accept_decision
                (folder, block, original_hash, new_hash, hash_version, fields,
                 original_code, new_code, detail, reason, decided_by, decided_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11,
                     strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
             ON CONFLICT(folder, block) DO UPDATE SET
                original_hash = excluded.original_hash,
                new_hash = excluded.new_hash,
                hash_version = excluded.hash_version,
                fields = excluded.fields,
                original_code = excluded.original_code,
                new_code = excluded.new_code,
                detail = excluded.detail,
                reason = excluded.reason,
                decided_by = excluded.decided_by,
                decided_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
            params![
                decision.folder,
                decision.block,
                decision.original_hash,
                decision.new_hash,
                decision.hash_version,
                decision.fields,
                decision.original_code,
                decision.new_code,
                decision.detail,
                decision.reason,
                decision.decided_by,
            ],
        )?;
        let detail = if decision.reason.is_empty() {
            format!("{} {} accepted", decision.folder, decision.block)
        } else {
            format!(
                "{} {} accepted ({})",
                decision.folder, decision.block, decision.reason
            )
        };
        tx.execute(
            "INSERT INTO history (source, action, detail) VALUES ('user', 'accept-diff-set', ?1)",
            [detail],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Takes back the acceptance of a block; returns `true` if one was stored.
    pub fn unset_accept_decision(&mut self, folder: &str, block: &str) -> Result<bool, Error> {
        let tx = self.conn.transaction()?;
        let changed = tx.execute(
            "DELETE FROM accept_decision WHERE folder = ?1 AND block = ?2",
            params![folder, block],
        )?;
        if changed > 0 {
            tx.execute(
                "INSERT INTO history (source, action, detail)
                 VALUES ('user', 'accept-diff-unset', ?1)",
                [format!("{folder} {block}")],
            )?;
        }
        tx.commit()?;
        Ok(changed > 0)
    }

    /// The acceptance stored for one block, if any.
    pub fn accept_decision(
        &self,
        folder: &str,
        block: &str,
    ) -> Result<Option<AcceptDecision>, Error> {
        let sql = "SELECT folder, block, original_hash, new_hash, hash_version, fields,
                          original_code, new_code, detail, reason, decided_by, decided_at
                   FROM accept_decision WHERE folder = ?1 AND block = ?2";
        let row = self
            .conn
            .query_row(sql, params![folder, block], accept_row)
            .optional()?;
        Ok(row)
    }

    /// Every stored acceptance, ordered by folder and block.
    pub fn accept_decisions(&self) -> Result<Vec<AcceptDecision>, Error> {
        let mut stmt = self.conn.prepare(
            "SELECT folder, block, original_hash, new_hash, hash_version, fields,
                    original_code, new_code, detail, reason, decided_by, decided_at
             FROM accept_decision ORDER BY folder, block",
        )?;
        let rows = stmt.query_map([], accept_row)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }
}

fn accept_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AcceptDecision> {
    Ok(AcceptDecision {
        folder: row.get(0)?,
        block: row.get(1)?,
        original_hash: row.get(2)?,
        new_hash: row.get(3)?,
        hash_version: row.get(4)?,
        fields: row.get(5)?,
        original_code: row.get(6)?,
        new_code: row.get(7)?,
        detail: row.get(8)?,
        reason: row.get(9)?,
        decided_by: row.get(10)?,
        decided_at: row.get(11)?,
    })
}
