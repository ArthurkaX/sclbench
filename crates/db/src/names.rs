//! The name layer: names for the variables of a block, each with who gave
//! it, why, and whether it is taken. A variable is known by its block and
//! its positional name (`IN0`, `STAT3`, `RET_VAL`), the name STEP 7 gives it
//! without a declaration text: it stays while names come and go.

use crate::{Error, Store};
use rusqlite::{OptionalExtension, Row, Transaction, params};

pub(crate) const CREATE: &str = "
CREATE TABLE name (
    id INTEGER PRIMARY KEY,
    program TEXT NOT NULL,      -- the block folder id, '00000001'
    block TEXT NOT NULL,        -- 'FB105'
    var TEXT NOT NULL,          -- the positional name, 'STAT3'
    name TEXT NOT NULL,
    comment TEXT NOT NULL DEFAULT '',
    why TEXT NOT NULL DEFAULT '',
    source TEXT NOT NULL,       -- 'user', 'agent', 'io-truth'
    status TEXT NOT NULL,       -- 'proposed', 'accepted', 'rejected', 'replaced'
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
CREATE INDEX name_var ON name (program, block, var);
";

/// Schema 3: a proposal its author took back is `withdrawn`, and one
/// withdrawn for a newer proposal of the same variable names it.
pub(crate) const SUPERSEDED_BY: &str = "
ALTER TABLE name ADD COLUMN superseded_by INTEGER;  -- the proposal that took a withdrawn one's place
";

/// Schema 4: the data type a symbol's name gives the address it names
/// (`INT` for `MW 12`), empty for none: the table's type, else the one of
/// the address's width, stands.
pub(crate) const DATA_TYPE: &str = "
ALTER TABLE name ADD COLUMN data_type TEXT NOT NULL DEFAULT '';
";

/// Schema 6: the decisions of one `decide_many` are a batch, so that the last
/// one can be taken back. `batch` numbers the decision that accepted or
/// rejected a row; `replaced_by` names the accepted row that took an
/// accepted name's place, which an undo gives the place back to.
pub(crate) const BATCHES: &str = "
ALTER TABLE name ADD COLUMN batch INTEGER;
ALTER TABLE name ADD COLUMN replaced_by INTEGER;
";

/// Schema 7: when a decision was made, so that the last batch is named in the
/// window with its time, not only with its counts; an undo clears it with the
/// batch. A store made before schema 7 has none for its old rows.
pub(crate) const DECIDED_AT: &str = "
ALTER TABLE name ADD COLUMN decided_at TEXT;
";

/// A variable: block folder, block, positional name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct VarRef {
    pub program: String,
    pub block: String,
    pub var: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameSource {
    User,
    Agent,
    /// A row of the IO list the user handed over (`sclbench io import`):
    /// evidence of rank 2, told apart from an agent's guess. A `.sclb`
    /// holding such rows is read by this version on; an older one stops at
    /// the source it does not know.
    IoTruth,
    /// A name a language model proposed (`sclbench name`); the model is in
    /// the run ledger. Told apart from the external agent's.
    Llm,
    /// The name the plant's own offline project gives the variable of a
    /// block whose interface the upload still has (`sclbench names-from`):
    /// evidence of the authors', told apart from an agent's guess.
    Offline,
    /// A name a WinCC flexible panel project's tag gives the thing at its
    /// address (`sclbench hmi propose`): evidence of rank 6, told apart from
    /// an agent's guess.
    Hmi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameStatus {
    Proposed,
    Accepted,
    Rejected,
    /// Was accepted until another name of the variable was.
    Replaced,
    /// A proposal its author took back before it was decided, alone or for
    /// a newer one ([`NameRow::superseded_by`]). Not `Replaced`: a replaced
    /// name was taken once, and its comment holds until another is given;
    /// a withdrawn one never was.
    Withdrawn,
}

impl NameSource {
    pub fn code(self) -> &'static str {
        match self {
            NameSource::User => "user",
            NameSource::Agent => "agent",
            NameSource::IoTruth => "io-truth",
            NameSource::Llm => "llm",
            NameSource::Offline => "offline",
            NameSource::Hmi => "hmi",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        match code {
            "user" => Some(NameSource::User),
            "agent" => Some(NameSource::Agent),
            "io-truth" => Some(NameSource::IoTruth),
            "llm" => Some(NameSource::Llm),
            "offline" => Some(NameSource::Offline),
            "hmi" => Some(NameSource::Hmi),
            _ => None,
        }
    }
}

impl NameStatus {
    pub fn code(self) -> &'static str {
        match self {
            NameStatus::Proposed => "proposed",
            NameStatus::Accepted => "accepted",
            NameStatus::Rejected => "rejected",
            NameStatus::Replaced => "replaced",
            NameStatus::Withdrawn => "withdrawn",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        match code {
            "proposed" => Some(NameStatus::Proposed),
            "accepted" => Some(NameStatus::Accepted),
            "rejected" => Some(NameStatus::Rejected),
            "replaced" => Some(NameStatus::Replaced),
            "withdrawn" => Some(NameStatus::Withdrawn),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameRow {
    pub id: i64,
    pub var: VarRef,
    pub name: String,
    pub comment: String,
    pub why: String,
    pub source: NameSource,
    pub status: NameStatus,
    pub at: String,
    /// For a withdrawn proposal: the proposal that took its place, if any.
    pub superseded_by: Option<i64>,
    /// A symbol's data type given with the name (`INT`), empty for none.
    pub data_type: String,
}

/// A batch of decisions: what one `decide_many` accepted and rejected, and
/// when (a `strftime('%Y-%m-%dT%H:%M:%SZ')` stamp, empty for a store that
/// schema 7 upgraded).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Batch {
    pub id: i64,
    pub accepted: usize,
    pub rejected: usize,
    pub at: String,
}

/// A new name for a variable, before it is stored.
#[derive(Debug, Clone)]
pub struct NewName<'a> {
    pub var: &'a VarRef,
    pub name: &'a str,
    pub comment: &'a str,
    pub why: &'a str,
    pub source: NameSource,
    /// A symbol's data type, empty for none.
    pub data_type: &'a str,
}

const COLUMNS: &str =
    "id, program, block, var, name, comment, why, source, status, at, superseded_by, data_type";

fn row(row: &Row<'_>) -> rusqlite::Result<Option<NameRow>> {
    let source: String = row.get(7)?;
    let status: String = row.get(8)?;
    // a code a newer version wrote is skipped, not misread
    let (Some(source), Some(status)) = (
        NameSource::from_code(&source),
        NameStatus::from_code(&status),
    ) else {
        return Ok(None);
    };
    Ok(Some(NameRow {
        id: row.get(0)?,
        var: VarRef {
            program: row.get(1)?,
            block: row.get(2)?,
            var: row.get(3)?,
        },
        name: row.get(4)?,
        comment: row.get(5)?,
        why: row.get(6)?,
        source,
        status,
        at: row.get(9)?,
        superseded_by: row.get(10)?,
        data_type: row.get(11)?,
    }))
}

impl Store {
    /// Records `new` as proposed; checking the name is the caller's job,
    /// it knows the block.
    pub fn propose(&mut self, new: &NewName<'_>) -> Result<i64, Error> {
        let tx = self.conn.transaction()?;
        let id = insert_proposal(&tx, new)?;
        tx.commit()?;
        Ok(id)
    }

    /// Records `new` as proposed in the place of the proposals `old`, which
    /// are withdrawn and name it: an author correcting a proposal of its
    /// own. All or nothing: an id that is no proposal waiting, or one of
    /// another variable, changes nothing.
    pub fn supersede(&mut self, new: &NewName<'_>, old: &[i64]) -> Result<i64, Error> {
        for &id in old {
            let row = self.name(id)?.ok_or(Error::NoProposal(id))?;
            if row.status != NameStatus::Proposed || row.var != *new.var {
                return Err(Error::NoProposal(id));
            }
        }
        let tx = self.conn.transaction()?;
        let id = insert_proposal(&tx, new)?;
        for &gone in old {
            set_withdrawn(&tx, gone, Some(id), new.source)?;
        }
        tx.commit()?;
        Ok(id)
    }

    /// Records every `new` as proposed, each in the place of its proposals
    /// `old` (withdrawn, naming it), in one transaction: a unit of work that
    /// is interrupted leaves none of it. A proposal that waits no longer
    /// or is another variable's changes nothing.
    pub fn propose_many(&mut self, batch: &[(NewName<'_>, Vec<i64>)]) -> Result<Vec<i64>, Error> {
        let tx = self.conn.transaction()?;
        let mut ids = Vec::with_capacity(batch.len());
        for (new, old) in batch {
            for &id in old {
                let row = find_name(&tx, id)?.ok_or(Error::NoProposal(id))?;
                if row.status != NameStatus::Proposed || row.var != *new.var {
                    return Err(Error::NoProposal(id));
                }
            }
            let id = insert_proposal(&tx, new)?;
            for &gone in old {
                set_withdrawn(&tx, gone, Some(id), new.source)?;
            }
            ids.push(id);
        }
        tx.commit()?;
        Ok(ids)
    }

    /// Takes proposal `id` back before it is decided: a name accepted or
    /// rejected stays as it is. The row after.
    pub fn withdraw(&mut self, id: i64, by: NameSource) -> Result<NameRow, Error> {
        let current = self.name(id)?.ok_or(Error::NoProposal(id))?;
        if current.status != NameStatus::Proposed {
            return Err(Error::NoProposal(id));
        }
        let tx = self.conn.transaction()?;
        set_withdrawn(&tx, id, None, by)?;
        tx.commit()?;
        self.name(id)?.ok_or(Error::NoProposal(id))
    }

    /// Takes each proposal (the name its variable has now is replaced) or
    /// rejects it, in one transaction: all of them or, when one is no longer
    /// waiting, none. The rows after the decisions, in the
    /// order given. A review of thousands of proposals is one commit, not
    /// one per row.
    pub fn decide_many(
        &mut self,
        decisions: &[(i64, bool)],
        by: NameSource,
    ) -> Result<Vec<NameRow>, Error> {
        // Read inside the transaction: a row decided by another process
        // meanwhile, or named twice in the batch, is no longer proposed.
        let tx = self.conn.transaction()?;
        let batch: i64 =
            tx.query_row("SELECT COALESCE(MAX(batch), 0) + 1 FROM name", [], |row| {
                row.get(0)
            })?;
        for (id, accept) in decisions {
            let current = find_name(&tx, *id)?.ok_or(Error::NoProposal(*id))?;
            if current.status != NameStatus::Proposed {
                return Err(Error::NoProposal(*id));
            }
            decide_in(&tx, &current, *id, *accept, (by, batch))?;
        }
        tx.commit()?;
        decisions
            .iter()
            .map(|(id, _)| self.name(*id)?.ok_or(Error::NoProposal(*id)))
            .collect()
    }

    /// How many proposals wait for a decision.
    pub fn count_proposed(&self) -> Result<usize, Error> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM name WHERE status = 'proposed'",
            [],
            |row| row.get(0),
        )?;
        Ok(usize::try_from(count).unwrap_or(0))
    }

    /// When a name was last accepted or an acceptance undone: what a build
    /// written before it does not hold. An undo that takes back rejections
    /// only is no change of names (nothing of it was accepted), so it is
    /// `undo-rejected` and is not read here.
    pub fn names_changed_at(&self) -> Result<Option<String>, Error> {
        Ok(self.conn.query_row(
            "SELECT MAX(at) FROM history WHERE action IN ('accept', 'undo')",
            [],
            |row| row.get(0),
        )?)
    }

    /// The last batch of decisions, which [`Store::undo_last_batch`] takes
    /// back; `None` when no decision is left to take back.
    pub fn last_batch(&self) -> Result<Option<Batch>, Error> {
        let Some(batch) = self
            .conn
            .query_row("SELECT MAX(batch) FROM name", [], |row| {
                row.get::<_, Option<i64>>(0)
            })?
        else {
            return Ok(None);
        };
        let mut select = self
            .conn
            .prepare("SELECT status FROM name WHERE batch = ?1")?;
        let statuses = select.query_map([batch], |row| row.get::<_, String>(0))?;
        let mut found = Batch {
            id: batch,
            accepted: 0,
            rejected: 0,
            at: String::new(),
        };
        for status in statuses {
            match status?.as_str() {
                "rejected" => found.rejected += 1,
                _ => found.accepted += 1,
            }
        }
        found.at = self
            .conn
            .query_row(
                "SELECT MAX(decided_at) FROM name WHERE batch = ?1",
                [batch],
                |row| row.get::<_, Option<String>>(0),
            )?
            .unwrap_or_default();
        Ok(Some(found))
    }

    /// Takes the last batch of decisions back: its rows wait again, the
    /// names they replaced are accepted again. The history keeps the
    /// decisions and the undo. `None` when there is nothing to take back.
    pub fn undo_last_batch(&mut self, by: NameSource) -> Result<Option<Batch>, Error> {
        let tx = self.conn.transaction()?;
        // read under the write lock: a decision made meanwhile is the last
        let Some(batch) = tx.query_row("SELECT MAX(batch) FROM name", [], |row| {
            row.get::<_, Option<i64>>(0)
        })?
        else {
            return Ok(None);
        };
        let ids: Vec<(i64, String)> = {
            let mut select = tx.prepare("SELECT id, status FROM name WHERE batch = ?1")?;
            let rows = select.query_map([batch], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect::<Result<_, _>>()?
        };
        // an accepted name that an acceptance of the batch replaced is
        // accepted again; one the batch itself accepted first is not: it
        // waits, as every row of the batch
        for (id, _) in &ids {
            tx.execute(
                "UPDATE name SET status = 'accepted', replaced_by = NULL
                 WHERE replaced_by = ?1 AND batch IS NOT ?2",
                params![id, batch],
            )?;
        }
        let rejected = ids.iter().filter(|(_, s)| s == "rejected").count();
        let done = Batch {
            id: batch,
            accepted: ids.len() - rejected,
            rejected,
            at: tx
                .query_row(
                    "SELECT MAX(decided_at) FROM name WHERE batch = ?1",
                    [batch],
                    |row| row.get::<_, Option<String>>(0),
                )?
                .unwrap_or_default(),
        };
        tx.execute(
            "UPDATE name SET status = 'proposed', batch = NULL, replaced_by = NULL, decided_at = NULL
             WHERE batch = ?1",
            [batch],
        )?;
        // only an undo that gives an accepted name back changes the names a
        // build holds; one that takes back rejections only does not
        let action = if done.accepted > 0 {
            "undo"
        } else {
            "undo-rejected"
        };
        tx.execute(
            "INSERT INTO history (source, action, detail) VALUES (?1, ?2, ?3)",
            params![
                by.code(),
                action,
                format!(
                    "batch {batch}: {} accepted and {} rejected wait again",
                    done.accepted, done.rejected
                )
            ],
        )?;
        tx.commit()?;
        Ok(Some(done))
    }

    pub fn name(&self, id: i64) -> Result<Option<NameRow>, Error> {
        find_name(&self.conn, id)
    }

    /// The names with `status`, or all of them, oldest first.
    pub fn names(&self, status: Option<NameStatus>) -> Result<Vec<NameRow>, Error> {
        let mut select = self.conn.prepare(&format!(
            "SELECT {COLUMNS} FROM name WHERE ?1 IS NULL OR status = ?1 ORDER BY id"
        ))?;
        let rows = select.query_map([status.map(NameStatus::code)], row)?;
        let mut names = Vec::new();
        for found in rows {
            names.extend(found?);
        }
        Ok(names)
    }
}

fn find_name(conn: &rusqlite::Connection, id: i64) -> Result<Option<NameRow>, Error> {
    let found = conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM name WHERE id = ?1"),
            [id],
            row,
        )
        .optional()?;
    Ok(found.flatten())
}

/// Stores `new` as proposed, with its history line; its id.
fn insert_proposal(tx: &Transaction<'_>, new: &NewName<'_>) -> Result<i64, Error> {
    tx.execute(
        "INSERT INTO name (program, block, var, name, comment, why, source, status, data_type)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'proposed', ?8)",
        params![
            new.var.program,
            new.var.block,
            new.var.var,
            new.name,
            new.comment,
            new.why,
            new.source.code(),
            new.data_type
        ],
    )?;
    let id = tx.last_insert_rowid();
    let v = new.var;
    let typed = match new.data_type {
        "" => String::new(),
        ty => format!(" : {ty}"),
    };
    tx.execute(
        "INSERT INTO history (source, action, detail) VALUES (?1, 'propose', ?2)",
        params![
            new.source.code(),
            format!(
                "#{id} {}/{}/{} {}{typed}",
                v.program, v.block, v.var, new.name
            )
        ],
    )?;
    Ok(id)
}

/// Marks proposal `id` withdrawn, for proposal `by_id` when one takes its
/// place, with its history line.
fn set_withdrawn(
    tx: &Transaction<'_>,
    id: i64,
    by_id: Option<i64>,
    by: NameSource,
) -> Result<(), Error> {
    let changed = tx.execute(
        "UPDATE name SET status = 'withdrawn', superseded_by = ?2
         WHERE id = ?1 AND status = 'proposed'",
        params![id, by_id],
    )?;
    if changed != 1 {
        return Err(Error::NoProposal(id));
    }
    let detail = match by_id {
        Some(new) => format!("#{id} for #{new}"),
        None => format!("#{id}"),
    };
    tx.execute(
        "INSERT INTO history (source, action, detail) VALUES (?1, 'withdraw', ?2)",
        params![by.code(), detail],
    )?;
    Ok(())
}

/// One decision inside the transaction `tx`: the proposal `current` (`id`)
/// taken, the name the variable has now replaced, or rejected.
fn decide_in(
    tx: &rusqlite::Transaction<'_>,
    current: &NameRow,
    id: i64,
    accept: bool,
    (by, batch): (NameSource, i64),
) -> Result<(), Error> {
    let v = &current.var;
    if accept {
        tx.execute(
            "UPDATE name SET status = 'replaced', replaced_by = ?4
             WHERE program = ?1 AND block = ?2 AND var = ?3 AND status = 'accepted'",
            params![v.program, v.block, v.var, id],
        )?;
    }
    let status = if accept {
        NameStatus::Accepted
    } else {
        NameStatus::Rejected
    };
    let changed = tx.execute(
        "UPDATE name SET status = ?1, batch = ?3,
                decided_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
         WHERE id = ?2 AND status = 'proposed'",
        params![status.code(), id, batch],
    )?;
    if changed != 1 {
        return Err(Error::NoProposal(id));
    }
    tx.execute(
        "INSERT INTO history (source, action, detail) VALUES (?1, ?2, ?3)",
        params![
            by.code(),
            if accept { "accept" } else { "reject" },
            format!("#{id} {}/{}/{} {}", v.program, v.block, v.var, current.name)
        ],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(name: &str) -> VarRef {
        VarRef {
            program: "00000001".into(),
            block: "FB10".into(),
            var: name.into(),
        }
    }

    fn propose(store: &mut Store, v: &VarRef, name: &str) -> i64 {
        store
            .propose(&NewName {
                var: v,
                name,
                comment: "",
                why: "test",
                source: NameSource::Agent,
                data_type: "",
            })
            .unwrap()
    }

    /// A symbol's type is kept with its name.
    #[test]
    fn a_symbol_name_keeps_its_type() {
        let mut store = Store::in_memory().unwrap();
        let word = VarRef {
            program: "00000001".into(),
            block: "SYMBOLS".into(),
            var: "MW 12".into(),
        };
        let id = store
            .propose(&NewName {
                var: &word,
                name: "speed",
                comment: "",
                why: "counted down by one",
                source: NameSource::Agent,
                data_type: "INT",
            })
            .unwrap();
        let row = store.name(id).unwrap().unwrap();
        assert_eq!(
            (row.name.as_str(), row.data_type.as_str()),
            ("speed", "INT")
        );
    }

    /// A batch of proposals is stored in one transaction: one that cannot
    /// replace its old proposal leaves none of the batch.
    #[test]
    fn a_batch_of_proposals_is_all_or_nothing() {
        let mut store = Store::in_memory().unwrap();
        let old = propose(&mut store, &var("IN0"), "start");
        fn new<'a>(var: &'a VarRef, name: &'a str) -> NewName<'a> {
            NewName {
                var,
                name,
                comment: "",
                why: "test",
                source: NameSource::Llm,
                data_type: "",
            }
        }
        let (in0, in1) = (&var("IN0"), &var("IN1"));
        let bad = [(new(in1, "stop"), vec![]), (new(in0, "run"), vec![old + 9])];
        assert!(store.propose_many(&bad).is_err());
        assert_eq!(store.names(None).unwrap().len(), 1);
        let good = [(new(in1, "stop"), vec![]), (new(in0, "run"), vec![old])];
        let ids = store.propose_many(&good).unwrap();
        assert_eq!(ids.len(), 2);
        let first = store.name(old).unwrap().unwrap();
        assert_eq!(
            (first.status, first.superseded_by),
            (NameStatus::Withdrawn, Some(ids[1]))
        );
        assert_eq!(store.name(ids[0]).unwrap().unwrap().source, NameSource::Llm);
    }

    /// A batch is decided in one transaction: a row no longer waiting
    /// leaves every other row of the batch as it was.
    #[test]
    fn a_batch_of_decisions_is_all_or_nothing() {
        let mut store = Store::in_memory().unwrap();
        let a = propose(&mut store, &var("IN0"), "start");
        let b = propose(&mut store, &var("IN1"), "stop");
        store.decide_many(&[(b, false)], NameSource::User).unwrap();
        assert!(
            store
                .decide_many(&[(a, true), (b, true)], NameSource::User)
                .is_err()
        );
        assert_eq!(store.name(a).unwrap().unwrap().status, NameStatus::Proposed);
        let c = propose(&mut store, &var("IN2"), "reset");
        let rows = store
            .decide_many(&[(a, true), (c, false)], NameSource::User)
            .unwrap();
        let statuses: Vec<_> = rows.iter().map(|r| r.status).collect();
        assert_eq!(statuses, [NameStatus::Accepted, NameStatus::Rejected]);
    }

    /// A row named twice in a batch is decided once: the second time it is
    /// no longer proposed, and the batch leaves everything as it was.
    #[test]
    fn a_row_twice_in_a_batch_fails_the_batch() {
        let mut store = Store::in_memory().unwrap();
        let a = propose(&mut store, &var("IN0"), "start");
        let first = store.decide_many(&[(a, true)], NameSource::User).unwrap();
        assert_eq!(first[0].status, NameStatus::Accepted);
        let b = propose(&mut store, &var("IN1"), "stop");
        assert!(
            store
                .decide_many(&[(b, true), (b, false)], NameSource::User)
                .is_err()
        );
        assert_eq!(store.name(b).unwrap().unwrap().status, NameStatus::Proposed);
    }

    /// One name of a variable is taken at a time: accepting another
    /// replaces it; a decided row is not decided again.
    #[test]
    fn accepting_a_name_replaces_the_one_taken() {
        let mut store = Store::in_memory().unwrap();
        let stat = var("STAT3");
        let first = propose(&mut store, &stat, "speed");
        let second = propose(&mut store, &stat, "motor_speed");
        let other = propose(&mut store, &var("IN0"), "start");
        store
            .decide_many(&[(first, true)], NameSource::User)
            .unwrap();
        store
            .decide_many(&[(other, false)], NameSource::User)
            .unwrap();
        assert!(
            store
                .decide_many(&[(other, true)], NameSource::User)
                .is_err()
        );
        store
            .decide_many(&[(second, true)], NameSource::User)
            .unwrap();
        let statuses = store
            .names(None)
            .unwrap()
            .into_iter()
            .map(|row| (row.name, row.status))
            .collect::<Vec<_>>();
        assert_eq!(
            statuses,
            [
                ("speed".into(), NameStatus::Replaced),
                ("motor_speed".into(), NameStatus::Accepted),
                ("start".into(), NameStatus::Rejected),
            ]
        );
        assert_eq!(store.names(Some(NameStatus::Accepted)).unwrap().len(), 1);
        assert!(store.decide_many(&[(99, true)], NameSource::User).is_err());
    }

    /// A proposal is withdrawn alone or for a newer one, which it names;
    /// a decided name is not withdrawn, nor superseded, and a failed
    /// supersede stores nothing.
    #[test]
    fn a_waiting_proposal_is_withdrawn() {
        let mut store = Store::in_memory().unwrap();
        let stat = var("STAT3");
        let first = propose(&mut store, &stat, "speed");
        let second = propose(&mut store, &stat, "rate");
        let taken = propose(&mut store, &var("IN0"), "start");
        store
            .decide_many(&[(taken, true)], NameSource::User)
            .unwrap();
        let new = NewName {
            var: &stat,
            name: "motor_speed",
            comment: "rpm",
            why: "the drive's setpoint",
            source: NameSource::Agent,
            data_type: "",
        };
        assert!(store.supersede(&new, &[first, taken]).is_err());
        assert!(store.supersede(&new, &[99]).is_err());
        let other_var = NewName {
            var: &var("IN0"),
            ..new.clone()
        };
        assert!(store.supersede(&other_var, &[first]).is_err());
        assert_eq!(store.names(None).unwrap().len(), 3);
        let third = store.supersede(&new, &[first, second]).unwrap();
        assert!(store.withdraw(taken, NameSource::Agent).is_err());
        assert!(store.withdraw(first, NameSource::Agent).is_err());
        let fourth = propose(&mut store, &stat, "velocity");
        let row = store.withdraw(fourth, NameSource::Agent).unwrap();
        assert_eq!(
            (row.status, row.superseded_by),
            (NameStatus::Withdrawn, None)
        );
        let states = store
            .names(None)
            .unwrap()
            .into_iter()
            .map(|row| (row.id, row.status, row.superseded_by))
            .collect::<Vec<_>>();
        use NameStatus::{Accepted, Proposed, Withdrawn};
        assert_eq!(
            states,
            [
                (first, Withdrawn, Some(third)),
                (second, Withdrawn, Some(third)),
                (taken, Accepted, None),
                (third, Proposed, None),
                (fourth, Withdrawn, None),
            ]
        );
    }

    fn statuses(store: &Store) -> Vec<(i64, NameStatus)> {
        store
            .names(None)
            .unwrap()
            .into_iter()
            .map(|r| (r.id, r.status))
            .collect()
    }

    /// An undo gives the batch's rows back to the waiting list and the
    /// accepted name an acceptance replaced its place; the history keeps
    /// both the decisions and the undo.
    #[test]
    fn the_last_batch_is_taken_back_with_the_name_it_replaced() {
        use NameStatus::{Accepted, Proposed, Rejected, Replaced};
        let mut store = Store::in_memory().unwrap();
        let (in0, in1) = (var("IN0"), var("IN1"));
        let first = propose(&mut store, &in0, "start");
        store
            .decide_many(&[(first, true)], NameSource::User)
            .unwrap();
        let (second, other, spare) = (
            propose(&mut store, &in0, "run"),
            propose(&mut store, &in1, "stop"),
            propose(&mut store, &in1, "halt"),
        );
        store
            .decide_many(
                &[(second, true), (other, true), (spare, false)],
                NameSource::User,
            )
            .unwrap();
        assert_eq!(
            statuses(&store),
            [
                (first, Replaced),
                (second, Accepted),
                (other, Accepted),
                (spare, Rejected)
            ]
        );
        let last = store.last_batch().unwrap().unwrap();
        assert_eq!((last.accepted, last.rejected), (2, 1));
        let undone = store.undo_last_batch(NameSource::User).unwrap().unwrap();
        assert_eq!(undone, last);
        assert_eq!(
            statuses(&store),
            [
                (first, Accepted),
                (second, Proposed),
                (other, Proposed),
                (spare, Proposed)
            ]
        );
        // the earlier batch is the last now, and goes back the same way
        assert_eq!(store.last_batch().unwrap().unwrap().accepted, 1);
        store.undo_last_batch(NameSource::User).unwrap().unwrap();
        assert!(statuses(&store).iter().all(|(_, s)| *s == Proposed));
        assert_eq!(store.last_batch().unwrap(), None);
        assert_eq!(store.undo_last_batch(NameSource::User).unwrap(), None);
        let history: Vec<String> = store
            .conn
            .prepare("SELECT action FROM history ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let count = |what: &str| history.iter().filter(|a| *a == what).count();
        assert_eq!((count("accept"), count("reject"), count("undo")), (3, 1, 2));
        // the time of the decision is in each row, and the undo clears it
        let stamps: i64 = store
            .conn
            .query_row(
                "SELECT COUNT(*) FROM name WHERE decided_at IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stamps, 0);
    }

    /// The last batch says when it was decided, so that the window can name
    /// it: the newest stamp of its rows.
    #[test]
    fn a_batch_carries_the_time_of_its_decision() {
        let mut store = Store::in_memory().unwrap();
        let first = propose(&mut store, &var("IN0"), "start");
        assert!(store.last_batch().unwrap().is_none());
        store
            .decide_many(&[(first, true)], NameSource::User)
            .unwrap();
        let batch = store.last_batch().unwrap().unwrap();
        assert_eq!((batch.accepted, batch.rejected), (1, 0));
        assert!(batch.at.len() == 20 && batch.at.ends_with('Z'), "{batch:?}");
        assert_eq!(store.names_changed_at().unwrap(), Some(batch.at.clone()));
        assert_eq!(
            store.undo_last_batch(NameSource::User).unwrap(),
            Some(batch.clone())
        );
        // the undo is the newest change of names: a build before it is stale
        assert!(store.names_changed_at().unwrap().unwrap() >= batch.at);
    }

    /// An undo that takes back rejections only changes no name, so step 6
    /// stays done: its history line is not the `undo` a build reads.
    #[test]
    fn an_undo_of_rejections_only_is_no_change_of_names() {
        let mut store = Store::in_memory().unwrap();
        let taken = propose(&mut store, &var("IN0"), "start");
        store
            .decide_many(&[(taken, true)], NameSource::User)
            .unwrap();
        let accepted_at = store.names_changed_at().unwrap().unwrap();
        let refused = propose(&mut store, &var("IN1"), "bogus");
        store
            .decide_many(&[(refused, false)], NameSource::User)
            .unwrap();
        let undo = store.undo_last_batch(NameSource::User).unwrap().unwrap();
        assert_eq!((undo.accepted, undo.rejected), (0, 1));
        assert_eq!(store.names_changed_at().unwrap(), Some(accepted_at.clone()));
        let actions: Vec<String> = store
            .conn
            .prepare("SELECT action FROM history ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(actions.last().map(String::as_str), Some("undo-rejected"));
        // an undo with an acceptance in it is a change of names, its own
        // `undo` line (a stamp is in seconds, so not strictly later)
        let before = store.conn.last_insert_rowid();
        let undo = store.undo_last_batch(NameSource::User).unwrap().unwrap();
        assert_eq!(undo.accepted, 1);
        assert!(store.names_changed_at().unwrap().unwrap() >= accepted_at);
        let last: String = store
            .conn
            .query_row(
                "SELECT action FROM history WHERE id > ?1 ORDER BY id DESC LIMIT 1",
                [before],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(last, "undo");
    }

    /// The count of waiting proposals is a count, not a read of each row.
    #[test]
    fn the_proposals_waiting_are_counted() {
        let mut store = Store::in_memory().unwrap();
        assert_eq!(store.count_proposed().unwrap(), 0);
        let a = propose(&mut store, &var("IN0"), "start");
        propose(&mut store, &var("IN1"), "stop");
        assert_eq!(store.count_proposed().unwrap(), 2);
        store.decide_many(&[(a, true)], NameSource::User).unwrap();
        assert_eq!(store.count_proposed().unwrap(), 1);
    }

    /// Two acceptances of one variable in a batch: the undo leaves the
    /// name accepted before the batch, not the batch's first.
    #[test]
    fn a_batch_that_accepts_a_variable_twice_is_taken_back_whole() {
        use NameStatus::{Accepted, Proposed, Replaced};
        let mut store = Store::in_memory().unwrap();
        let v = var("STAT1");
        let old = propose(&mut store, &v, "old");
        store.decide_many(&[(old, true)], NameSource::User).unwrap();
        let (a, b) = (propose(&mut store, &v, "a"), propose(&mut store, &v, "b"));
        store
            .decide_many(&[(a, true), (b, true)], NameSource::User)
            .unwrap();
        assert_eq!(
            statuses(&store),
            [(old, Replaced), (a, Replaced), (b, Accepted)]
        );
        store.undo_last_batch(NameSource::User).unwrap();
        assert_eq!(
            statuses(&store),
            [(old, Accepted), (a, Proposed), (b, Proposed)]
        );
    }
}
