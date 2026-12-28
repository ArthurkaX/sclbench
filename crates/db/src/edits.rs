//! Sources the user wrote for a block (schema 9): the text a build writes
//! for that block in place of the one it generates (a lifted FC or FB, a DB
//! or UDT source), for maintenance after the closure (a comment, a constant,
//! a line of code, an initial value). Each edit is a new row, never changed:
//! the newest row of a block is the one in force, a row without text takes
//! the block back to the generated source, and the rows before it are the
//! block's history. The originals stay as they are.

use crate::{Error, Store};
use rusqlite::{OptionalExtension, TransactionBehavior, params};

pub(crate) const CREATE: &str = "
CREATE TABLE block_edit (
    id INTEGER PRIMARY KEY,
    folder TEXT NOT NULL,           -- the block folder ('00000001')
    block TEXT NOT NULL,            -- 'FB10', 'DB5'
    text TEXT,                      -- the source, LF line ends; NULL: back to the generated one
    base TEXT NOT NULL,             -- the generated source the edit was made over, LF line ends
    note TEXT NOT NULL DEFAULT '',
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
CREATE INDEX block_edit_block ON block_edit (folder, block, id);
";

/// One row of a block's edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub id: i64,
    pub folder: String,
    pub block: String,
    /// The source the build writes; `None` for a row that took the block
    /// back to the generated source.
    pub text: Option<String>,
    /// The source the build generated when the edit was made (LF line ends):
    /// a build generating another one now (a name accepted since, a better
    /// lifter) tells that the edit was made over an older text.
    pub base: String,
    pub note: String,
    pub at: String,
}

/// Which rows [`Store::edits`] gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rows<'a> {
    /// The edits in force: the newest row of each block, when it holds a text.
    InForce,
    /// Every row of this block, oldest first: its versions.
    Of(&'a str),
}

/// Input for [`Store::add_edit`].
pub struct NewEdit<'a> {
    pub folder: &'a str,
    pub block: &'a str,
    pub text: Option<&'a str>,
    pub base: &'a str,
    pub note: &'a str,
}

const COLUMNS: &str = "id, folder, block, text, base, note, at";

fn edit_of(row: &rusqlite::Row<'_>) -> rusqlite::Result<Edit> {
    Ok(Edit {
        id: row.get(0)?,
        folder: row.get(1)?,
        block: row.get(2)?,
        text: row.get(3)?,
        base: row.get(4)?,
        note: row.get(5)?,
        at: row.get(6)?,
    })
}

impl Store {
    /// Keeps a new edit of a block (or, without text, its return to the
    /// generated source) and records it in `history`; returns its id.
    pub fn add_edit(&mut self, edit: &NewEdit<'_>) -> Result<i64, Error> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if edit.text.is_some() {
            let kept: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM keep_original
                     WHERE folder = ?1 COLLATE NOCASE AND block = ?2 COLLATE NOCASE",
                    params![edit.folder, edit.block],
                    |row| row.get(0),
                )
                .optional()?;
            if kept.is_some() {
                return Err(Error::EditWhileKept {
                    folder: edit.folder.to_owned(),
                    block: edit.block.to_owned(),
                });
            }
        }
        tx.execute(
            "INSERT INTO block_edit (folder, block, text, base, note) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![edit.folder, edit.block, edit.text, edit.base, edit.note],
        )?;
        let id = tx.last_insert_rowid();
        let (action, lines) = match edit.text {
            Some(text) => ("edit", format!(", {} lines", text.lines().count())),
            None => ("edit-revert", String::new()),
        };
        let note = match edit.note.is_empty() {
            true => String::new(),
            false => format!(" ({})", edit.note),
        };
        tx.execute(
            "INSERT INTO history (source, action, detail) VALUES ('user', ?1, ?2)",
            params![
                action,
                format!("{} {} #{id}{lines}{note}", edit.folder, edit.block)
            ],
        )?;
        tx.commit()?;
        Ok(id)
    }

    /// The edits of one folder, or of all, that `rows` asks for.
    pub fn edits(&self, folder: Option<&str>, rows: Rows<'_>) -> Result<Vec<Edit>, Error> {
        let (newest, block, order) = match rows {
            Rows::InForce => (
                "id = (SELECT MAX(id) FROM block_edit WHERE folder = e.folder AND block = e.block)
                 AND text IS NOT NULL",
                None,
                "folder, block",
            ),
            Rows::Of(block) => ("1", Some(block), "id"),
        };
        let sql = format!(
            "SELECT {COLUMNS} FROM block_edit e
             WHERE {newest} AND (?1 IS NULL OR folder = ?1) AND (?2 IS NULL OR block = ?2)
             ORDER BY {order}"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![folder, block], edit_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit<'a>(block: &'a str, text: Option<&'a str>) -> NewEdit<'a> {
        NewEdit {
            folder: "00000001",
            block,
            text,
            base: "h0",
            note: "",
        }
    }

    #[test]
    fn the_newest_row_of_a_block_is_in_force() {
        let mut store = Store::in_memory().unwrap();
        store.add_edit(&edit("FB10", Some("one\n"))).unwrap();
        store.add_edit(&edit("FB10", Some("two\n"))).unwrap();
        store.add_edit(&edit("DB5", Some("db\n"))).unwrap();
        let live = store.edits(None, Rows::InForce).unwrap();
        let texts: Vec<_> = live
            .iter()
            .map(|e| (e.block.as_str(), e.text.as_deref()))
            .collect();
        assert_eq!(texts, [("DB5", Some("db\n")), ("FB10", Some("two\n"))]);
        assert!(
            store
                .edits(Some("00000002"), Rows::InForce)
                .unwrap()
                .is_empty()
        );
        // a revert takes the block out of force and keeps its history
        store.add_edit(&edit("FB10", None)).unwrap();
        let live = store.edits(Some("00000001"), Rows::InForce).unwrap();
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].block, "DB5");
        let history = store.edits(Some("00000001"), Rows::Of("FB10")).unwrap();
        let texts: Vec<_> = history.iter().map(|e| e.text.as_deref()).collect();
        assert_eq!(texts, [Some("one\n"), Some("two\n"), None]);
        let actions: Vec<String> = store
            .history(10)
            .unwrap()
            .into_iter()
            .map(|h| h.action)
            .collect();
        assert!(actions.contains(&"edit-revert".to_owned()), "{actions:?}");
    }

    #[test]
    fn an_edit_with_text_is_refused_while_the_original_is_kept() {
        let mut store = Store::in_memory().unwrap();
        store
            .set_keep_decision(&crate::KeepDecision {
                folder: "00000001".into(),
                block: "FC1".into(),
                content_hash: "h".into(),
                hash_version: 1,
                reason: "mine".into(),
                kept_by: "user".into(),
                kept_at: String::new(),
            })
            .unwrap();
        let err = store.add_edit(&edit("FC1", Some("FUNCTION FC1 : VOID\n")));
        assert!(
            matches!(err, Err(Error::EditWhileKept { ref block, .. }) if block == "FC1"),
            "{err:?}"
        );
        assert!(store.edits(None, Rows::InForce).unwrap().is_empty());
        // a revert (no text) writes no edit in force, and keeps stay
        store.add_edit(&edit("FC1", None)).unwrap();
        assert!(store.keep_decisions().unwrap().len() == 1);
    }
}
