//! Blocks the user keeps as the original (schema 11): the original content
//! hash the block had when kept, who kept it and why. The row is keyed by
//! folder and block; keeping again replaces the earlier decision.

use crate::{Error, Store};
use rusqlite::{OptionalExtension, TransactionBehavior, params};

pub(crate) const CREATE: &str = "
CREATE TABLE keep_original (
    folder TEXT NOT NULL,
    block TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    hash_version INTEGER NOT NULL DEFAULT 1,
    reason TEXT NOT NULL DEFAULT '',
    kept_by TEXT NOT NULL,
    kept_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    PRIMARY KEY (folder, block)
) WITHOUT ROWID;
";

/// A block whose original the user keeps, with the hash of that original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeepDecision {
    pub folder: String,
    pub block: String,
    pub content_hash: String,
    /// Version of the content hash that produced `content_hash`.
    pub hash_version: u32,
    pub reason: String,
    pub kept_by: String,
    pub kept_at: String,
}

impl Store {
    /// Stores or replaces the decision to keep one block's original, stamped now.
    pub fn set_keep_decision(&mut self, decision: &KeepDecision) -> Result<(), Error> {
        self.write_keep_decision(decision, None)
    }

    /// Stores a keep decision again with its own `kept_by` and `kept_at`, as they were when it
    /// was first stored (undoing a withdrawal): the history says it was set again.
    pub fn restore_keep_decision(&mut self, decision: &KeepDecision) -> Result<(), Error> {
        let kept_at = (!decision.kept_at.trim().is_empty()).then_some(decision.kept_at.as_str());
        self.write_keep_decision(decision, kept_at)
    }

    fn write_keep_decision(
        &mut self,
        decision: &KeepDecision,
        kept_at: Option<&str>,
    ) -> Result<(), Error> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let newest: Option<Option<String>> = tx
            .query_row(
                "SELECT text FROM block_edit
                 WHERE folder = ?1 COLLATE NOCASE AND block = ?2 COLLATE NOCASE
                 ORDER BY id DESC LIMIT 1",
                params![decision.folder, decision.block],
                |row| row.get(0),
            )
            .optional()?;
        if newest.flatten().is_some() {
            return Err(Error::KeepWhileEdited {
                folder: decision.folder.clone(),
                block: decision.block.clone(),
            });
        }
        tx.execute(
            "INSERT INTO keep_original
                (folder, block, content_hash, hash_version, reason, kept_by, kept_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6,
                     COALESCE(?7, strftime('%Y-%m-%dT%H:%M:%SZ', 'now')))
             ON CONFLICT(folder, block) DO UPDATE SET
                content_hash = excluded.content_hash,
                hash_version = excluded.hash_version,
                reason = excluded.reason,
                kept_by = excluded.kept_by,
                kept_at = excluded.kept_at",
            params![
                decision.folder,
                decision.block,
                decision.content_hash,
                decision.hash_version,
                decision.reason,
                decision.kept_by,
                kept_at,
            ],
        )?;
        let detail = if decision.reason.is_empty() {
            format!("{} {} original kept", decision.folder, decision.block)
        } else {
            format!(
                "{} {} original kept ({})",
                decision.folder, decision.block, decision.reason
            )
        };
        tx.execute(
            "INSERT INTO history (source, action, detail) VALUES ('user', 'keep-original-set', ?1)",
            [detail],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Takes back the decision to keep a block; returns `true` if one was stored.
    pub fn unset_keep_decision(&mut self, folder: &str, block: &str) -> Result<bool, Error> {
        let tx = self.conn.transaction()?;
        let changed = tx.execute(
            "DELETE FROM keep_original WHERE folder = ?1 AND block = ?2",
            params![folder, block],
        )?;
        if changed > 0 {
            tx.execute(
                "INSERT INTO history (source, action, detail)
                 VALUES ('user', 'keep-original-unset', ?1)",
                [format!("{folder} {block}")],
            )?;
        }
        tx.commit()?;
        Ok(changed > 0)
    }

    /// The keep decision stored for one block, if any.
    pub fn keep_decision(&self, folder: &str, block: &str) -> Result<Option<KeepDecision>, Error> {
        let sql = "SELECT folder, block, content_hash, hash_version, reason, kept_by, kept_at
                   FROM keep_original WHERE folder = ?1 AND block = ?2";
        let row = self
            .conn
            .query_row(sql, params![folder, block], keep_row)
            .optional()?;
        Ok(row)
    }

    /// Every stored keep decision, ordered by folder and block.
    pub fn keep_decisions(&self) -> Result<Vec<KeepDecision>, Error> {
        let mut stmt = self.conn.prepare(
            "SELECT folder, block, content_hash, hash_version, reason, kept_by, kept_at
             FROM keep_original ORDER BY folder, block",
        )?;
        let rows = stmt.query_map([], keep_row)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }
}

fn keep_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<KeepDecision> {
    Ok(KeepDecision {
        folder: row.get(0)?,
        block: row.get(1)?,
        content_hash: row.get(2)?,
        hash_version: row.get(3)?,
        reason: row.get(4)?,
        kept_by: row.get(5)?,
        kept_at: row.get(6)?,
    })
}

#[cfg(test)]
mod tests {
    use crate::{KeepDecision, NewEdit, Store};

    fn decision() -> KeepDecision {
        KeepDecision {
            folder: "00000001".into(),
            block: "FC1".into(),
            content_hash: "h".into(),
            hash_version: 1,
            reason: "mine".into(),
            kept_by: "user".into(),
            kept_at: String::new(),
        }
    }

    #[test]
    fn a_keep_and_its_restore_are_refused_while_an_edit_is_in_force() {
        let mut store = Store::in_memory().unwrap();
        let edit = NewEdit {
            folder: "00000001",
            block: "FC1",
            text: Some("FUNCTION FC1 : VOID\n"),
            base: "h",
            note: "",
        };
        store.add_edit(&edit).unwrap();
        let err = store.set_keep_decision(&decision());
        assert!(
            matches!(err, Err(crate::Error::KeepWhileEdited { ref block, .. }) if block == "FC1"),
            "{err:?}"
        );
        assert!(store.keep_decisions().unwrap().is_empty());
        let err = store.restore_keep_decision(&decision());
        assert!(
            matches!(err, Err(crate::Error::KeepWhileEdited { .. })),
            "{err:?}"
        );
        assert!(store.keep_decisions().unwrap().is_empty());
        store.add_edit(&NewEdit { text: None, ..edit }).unwrap();
        store.set_keep_decision(&decision()).unwrap();
        assert_eq!(store.keep_decisions().unwrap().len(), 1);
    }
}
