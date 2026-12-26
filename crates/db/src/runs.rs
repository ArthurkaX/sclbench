//! The run ledger: every step of the chain (build, import, verify, smoke)
//! leaves one run with its items, so a report or the GUI shows what was
//! done to the project and with what result.

use crate::{Error, Store};
use rusqlite::{Row, params};

/// Schema 5: runs and their items.
pub(crate) const CREATE: &str = "
CREATE TABLE run (
    id INTEGER PRIMARY KEY,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    kind TEXT NOT NULL,         -- 'build', 'import', 'verify', 'smoke', 'compare', 'name'
    tool TEXT NOT NULL,         -- sclbench version and git hash
    args TEXT NOT NULL,
    verdict TEXT NOT NULL,      -- 'ok', 'differs', 'failed'
    summary TEXT NOT NULL,
    note TEXT NOT NULL
);
CREATE TABLE run_item (
    run INTEGER NOT NULL REFERENCES run(id),
    item TEXT NOT NULL,         -- 'FB20', 'DB5', a smoke step
    outcome TEXT NOT NULL,
    note TEXT NOT NULL
);
CREATE INDEX run_item_run ON run_item (run);
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunKind {
    Build,
    Import,
    Verify,
    Smoke,
    /// The diagnostic buffers of the original's and the rebuild's smoke
    /// tests set side by side.
    Compare,
    /// A run of `sclbench name`: a model's names proposed. Not a step of
    /// the chain, so it is not in [`RunKind::ALL`].
    Name,
}

impl RunKind {
    /// Every kind, in the order of the chain, for one card each.
    pub const ALL: [RunKind; 5] = [
        RunKind::Build,
        RunKind::Import,
        RunKind::Verify,
        RunKind::Smoke,
        RunKind::Compare,
    ];

    pub fn code(self) -> &'static str {
        match self {
            RunKind::Build => "build",
            RunKind::Import => "import",
            RunKind::Verify => "verify",
            RunKind::Smoke => "smoke",
            RunKind::Compare => "compare",
            RunKind::Name => "name",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "build" => Some(RunKind::Build),
            "import" => Some(RunKind::Import),
            "verify" => Some(RunKind::Verify),
            "smoke" => Some(RunKind::Smoke),
            "compare" => Some(RunKind::Compare),
            "name" => Some(RunKind::Name),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Ok,
    Differs,
    Failed,
}

impl Verdict {
    pub fn code(self) -> &'static str {
        match self {
            Verdict::Ok => "ok",
            Verdict::Differs => "differs",
            Verdict::Failed => "failed",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "ok" => Some(Verdict::Ok),
            "differs" => Some(Verdict::Differs),
            "failed" => Some(Verdict::Failed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunItem {
    /// A block name (`FB20`, `DB5`) or a step.
    pub item: String,
    pub outcome: String,
    pub note: String,
}

pub struct NewRun<'a> {
    pub kind: RunKind,
    /// The sclbench version and git hash when known.
    pub tool: &'a str,
    pub args: &'a str,
    pub verdict: Verdict,
    /// One human line.
    pub summary: &'a str,
    pub note: &'a str,
    pub items: &'a [RunItem],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub id: i64,
    /// RFC 3339, UTC.
    pub at: String,
    pub kind: RunKind,
    pub tool: String,
    pub args: String,
    pub verdict: Verdict,
    pub summary: String,
    pub note: String,
}

/// One line of the history table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRow {
    pub id: i64,
    pub at: String,
    pub source: String,
    pub action: String,
    pub detail: String,
}

fn run_row(row: &Row) -> rusqlite::Result<Option<Run>> {
    let (kind, verdict): (String, String) = (row.get(2)?, row.get(5)?);
    // a kind or verdict a newer version wrote is skipped, not misread
    let (Some(kind), Some(verdict)) = (RunKind::from_code(&kind), Verdict::from_code(&verdict))
    else {
        return Ok(None);
    };
    Ok(Some(Run {
        id: row.get(0)?,
        at: row.get(1)?,
        kind,
        tool: row.get(3)?,
        args: row.get(4)?,
        verdict,
        summary: row.get(6)?,
        note: row.get(7)?,
    }))
}

impl Store {
    /// Records a run with its items in one transaction; its id.
    pub fn record_run(&mut self, run: &NewRun) -> Result<i64, Error> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO run (kind, tool, args, verdict, summary, note)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                run.kind.code(),
                run.tool,
                run.args,
                run.verdict.code(),
                run.summary,
                run.note
            ],
        )?;
        let id = tx.last_insert_rowid();
        {
            let mut stmt = tx.prepare(
                "INSERT INTO run_item (run, item, outcome, note) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for item in run.items {
                stmt.execute(params![id, item.item, item.outcome, item.note])?;
            }
        }
        tx.execute(
            "INSERT INTO history (source, action, detail) VALUES ('sclbench', ?1, ?2)",
            params![
                format!("run-{}", run.kind.code()),
                format!("#{id} {}: {}", run.verdict.code(), run.summary)
            ],
        )?;
        tx.commit()?;
        Ok(id)
    }

    /// Every run, newest first.
    pub fn runs(&self) -> Result<Vec<Run>, Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, at, kind, tool, args, verdict, summary, note FROM run ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([], run_row)?;
        let mut out = Vec::new();
        for run in rows {
            out.extend(run?);
        }
        Ok(out)
    }

    /// The items of run `id`, in the order they were recorded.
    pub fn run_items(&self, id: i64) -> Result<Vec<RunItem>, Error> {
        let mut stmt = self
            .conn
            .prepare("SELECT item, outcome, note FROM run_item WHERE run = ?1 ORDER BY rowid")?;
        let rows = stmt.query_map([id], |row| {
            Ok(RunItem {
                item: row.get(0)?,
                outcome: row.get(1)?,
                note: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The last `limit` lines of the history table, newest first.
    pub fn history(&self, limit: usize) -> Result<Vec<HistoryRow>, Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, at, source, action, detail FROM history ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([i64::try_from(limit).unwrap_or(i64::MAX)], |row| {
            Ok(HistoryRow {
                id: row.get(0)?,
                at: row.get(1)?,
                source: row.get(2)?,
                action: row.get(3)?,
                detail: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(item: &str, outcome: &str) -> RunItem {
        RunItem {
            item: item.into(),
            outcome: outcome.into(),
            note: String::new(),
        }
    }

    #[test]
    fn runs_come_back_newest_first_with_their_items() {
        let mut store = Store::in_memory().unwrap();
        let items = [item("FB1", "scl"), item("DB2", "copy")];
        let first = store
            .record_run(&NewRun {
                kind: RunKind::Build,
                tool: "t",
                args: "a",
                verdict: Verdict::Ok,
                summary: "one",
                note: "",
                items: &items,
            })
            .unwrap();
        let second = store
            .record_run(&NewRun {
                kind: RunKind::Verify,
                tool: "t",
                args: "",
                verdict: Verdict::Differs,
                summary: "two",
                note: "n",
                items: &[],
            })
            .unwrap();
        let runs = store.runs().unwrap();
        assert_eq!(
            runs.iter().map(|r| r.id).collect::<Vec<_>>(),
            [second, first]
        );
        assert_eq!(runs[0].verdict, Verdict::Differs);
        assert_eq!(runs[1].kind, RunKind::Build);
        assert!(runs[1].at.ends_with('Z'));
        assert_eq!(store.run_items(first).unwrap(), items);
        assert!(store.run_items(second).unwrap().is_empty());
        let history = store.history(10).unwrap();
        assert_eq!(history[0].action, "run-verify");
        assert_eq!(store.history(1).unwrap().len(), 1);
    }

    /// A schema-4 file gets the tables on open.
    #[test]
    fn an_older_store_is_upgraded() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(crate::CREATE).unwrap();
        for step in &crate::UPGRADES[..3] {
            conn.execute_batch(step).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO meta (key, value) VALUES ('format', 'sclbench project'), ('schema', '4');",
        )
        .unwrap();
        let mut store = Store::checked(conn, std::path::Path::new("old.sclb")).unwrap();
        assert!(store.runs().unwrap().is_empty());
        store
            .record_run(&NewRun {
                kind: RunKind::Smoke,
                tool: "",
                args: "",
                verdict: Verdict::Failed,
                summary: "s",
                note: "",
                items: &[],
            })
            .unwrap();
        assert_eq!(store.runs().unwrap().len(), 1);
    }
}
