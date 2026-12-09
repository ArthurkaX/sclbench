//! Step 5 of the guide, the review of the names, without the window: what
//! waits per block, the question that names the count of Accept all, and the
//! words of the undo of the last batch of decisions.

use super::save;
use crate::sys::text::plural;
use sclbench_db::{Batch, NameRow, NameStatus};
use std::collections::BTreeMap;

/// Renames shown as samples of a block.
const SAMPLES: usize = 3;
/// Rows of the per-block list at most: the Proposals view lists them all.
pub const LISTED: usize = 300;

/// What waits in one block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockProposals {
    pub program: String,
    pub block: String,
    pub waiting: usize,
    /// A few renames: the positional name and the name proposed.
    pub samples: Vec<(String, String)>,
}

/// The proposals waiting, per block, the biggest first.
pub fn summarize(rows: &[NameRow]) -> Vec<BlockProposals> {
    let mut by_block: BTreeMap<(&str, &str), BlockProposals> = BTreeMap::new();
    for row in rows.iter().filter(|r| r.status == NameStatus::Proposed) {
        let entry = by_block
            .entry((&row.var.program, &row.var.block))
            .or_insert_with(|| BlockProposals {
                program: row.var.program.clone(),
                block: row.var.block.clone(),
                waiting: 0,
                samples: Vec::new(),
            });
        entry.waiting += 1;
        if entry.samples.len() < SAMPLES {
            entry.samples.push((row.var.var.clone(), row.name.clone()));
        }
    }
    let mut list: Vec<_> = by_block.into_values().collect();
    list.sort_by(|a, b| {
        b.waiting
            .cmp(&a.waiting)
            .then_with(|| a.block.cmp(&b.block))
    });
    list
}

/// The ids of every waiting proposal, for Accept all.
pub fn waiting_ids(rows: &[NameRow]) -> Vec<i64> {
    rows.iter()
        .filter(|r| r.status == NameStatus::Proposed)
        .map(|r| r.id)
        .collect()
}

/// The question Accept all asks first.
pub fn accept_all_question(count: usize, blocks: usize) -> String {
    format!(
        "Accept all {} in {}? Each is checked again against the \
         code now, and the whole batch can be undone.",
        plural(count, "proposal"),
        plural(blocks, "block")
    )
}

/// What the batch did, as words: `5 accepted`, `2 rejected`, both.
pub fn counts(batch: &Batch) -> String {
    let mut parts = Vec::new();
    if batch.accepted > 0 {
        parts.push(format!("{} accepted", batch.accepted));
    }
    if batch.rejected > 0 {
        parts.push(format!("{} rejected", batch.rejected));
    }
    parts.join(", ")
}

/// The store's own totals, whatever batch made them: names accepted and
/// rejected so far and proposals still waiting.
pub fn totals_line(rows: &[NameRow]) -> String {
    let of = |status| rows.iter().filter(|r| r.status == status).count();
    format!(
        "In the project file: {} accepted, {} rejected, {} waiting.",
        of(NameStatus::Accepted),
        of(NameStatus::Rejected),
        of(NameStatus::Proposed)
    )
}

/// The question the undo asks first: what the last batch was and when it was
/// decided, as the command line's accept is a batch the window did not make.
pub fn undo_question(batch: &Batch) -> String {
    let at = match at_of(&batch.at) {
        Some(at) => format!(", decided {at}"),
        None => String::new(),
    };
    format!(
        "Take back the last batch only: {}{at}. Its rows wait again and the names they replaced \
         are taken again, whichever command or view made it. Earlier decisions stay.",
        counts(batch)
    )
}

/// The label of the undo button: what the last batch was, and when it was
/// decided, so that a decision of the command line is not taken back
/// blindly.
pub fn undo_label(batch: &Batch) -> String {
    let what = counts(batch);
    match at_of(&batch.at) {
        Some(at) => format!("Undo the last batch ({what}, {at})"),
        None => format!("Undo the last batch ({what})"),
    }
}

/// `2026-12-02T10:00:00Z` as the local time with its offset,
/// `2026-12-02 13:00:00 +03:00`; `None` for an empty stamp (a store older
/// than schema 7). A stamp that is not RFC 3339 is shown as it is.
pub fn at_of(stamp: &str) -> Option<String> {
    at_in(stamp, &chrono::Local)
}

fn at_in<Tz: chrono::TimeZone>(stamp: &str, zone: &Tz) -> Option<String>
where
    Tz::Offset: std::fmt::Display,
{
    let stamp = stamp.trim();
    if stamp.is_empty() {
        return None;
    }
    Some(match chrono::DateTime::parse_from_rfc3339(stamp) {
        Ok(at) => at
            .with_timezone(zone)
            .format("%Y-%m-%d %H:%M:%S %:z")
            .to_string(),
        Err(_) => stamp.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::{
        Batch, NameRow, NameStatus, accept_all_question, summarize, undo_label, undo_question,
        waiting_ids,
    };
    use sclbench_db::{NameSource, VarRef};

    fn row(id: i64, block: &str, var: &str, name: &str, status: NameStatus) -> NameRow {
        NameRow {
            id,
            var: VarRef {
                program: "00000001".into(),
                block: block.into(),
                var: var.into(),
            },
            name: name.into(),
            comment: String::new(),
            why: String::new(),
            source: NameSource::Llm,
            status,
            at: String::new(),
            superseded_by: None,
            data_type: String::new(),
        }
    }

    #[test]
    fn waiting_names_are_summed_per_block_with_a_few_samples() {
        use NameStatus::{Accepted, Proposed};
        let rows = [
            row(1, "FB2", "IN0", "Start", Proposed),
            row(2, "FB1", "IN0", "Run", Proposed),
            row(3, "FB1", "IN1", "Stop", Proposed),
            row(4, "FB1", "IN2", "Halt", Accepted),
            row(5, "FB1", "STAT1", "Speed", Proposed),
            row(6, "FB1", "STAT2", "Valve", Proposed),
        ];
        let list = summarize(&rows);
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].block.as_str(), list[0].waiting), ("FB1", 4));
        let samples: Vec<String> = list[0]
            .samples
            .iter()
            .map(|(var, name)| format!("{var}={name}"))
            .collect();
        assert_eq!(samples.join(" "), "IN0=Run IN1=Stop STAT1=Speed");
        assert_eq!((list[1].block.as_str(), list[1].waiting), ("FB2", 1));
        assert_eq!(waiting_ids(&rows), [1, 2, 3, 5, 6]);
        assert!(summarize(&[]).is_empty());
    }

    #[test]
    fn a_stamp_is_shown_in_the_zone_asked_for() {
        use chrono::FixedOffset;
        let plus3 = FixedOffset::east_opt(3 * 3600).unwrap();
        assert_eq!(
            super::at_in("2026-12-02T10:00:00Z", &plus3).as_deref(),
            Some("2026-12-02 13:00:00 +03:00")
        );
        assert_eq!(super::at_in("  ", &plus3), None);
        assert_eq!(super::at_in("soon", &plus3).as_deref(), Some("soon"));
    }

    #[test]
    fn the_totals_count_the_store_not_the_batch() {
        use NameStatus::{Accepted, Proposed, Rejected, Withdrawn};
        let rows = [
            row(1, "FB1", "A", "a", Accepted),
            row(2, "FB1", "B", "b", Accepted),
            row(3, "FB1", "C", "c", Rejected),
            row(4, "FB1", "D", "d", Proposed),
            row(5, "FB1", "E", "e", Withdrawn),
        ];
        assert_eq!(
            super::totals_line(&rows),
            "In the project file: 2 accepted, 1 rejected, 1 waiting."
        );
    }

    #[test]
    fn the_words_state_the_count_and_the_batch() {
        assert!(accept_all_question(280, 12).starts_with("Accept all 280 proposals in 12 blocks?"));
        assert!(accept_all_question(1, 1).starts_with("Accept all 1 proposal in 1 block?"));
        let both = Batch {
            id: 3,
            accepted: 5,
            rejected: 2,
            at: "2026-12-02T10:00:00Z".into(),
        };
        // the zone is the machine's: the words are checked against it
        let local = super::at_of(&both.at).unwrap();
        assert_eq!(
            undo_label(&both),
            format!("Undo the last batch (5 accepted, 2 rejected, {local})")
        );
        assert!(undo_question(&both).starts_with(&format!(
            "Take back the last batch only: 5 accepted, 2 rejected, decided {local}."
        )));
        let one = Batch {
            id: 3,
            accepted: 0,
            rejected: 4,
            at: String::new(),
        };
        assert_eq!(undo_label(&one), "Undo the last batch (4 rejected)");
        assert!(!undo_question(&one).contains("decided"));
        // a rejection-only batch is no change of names (crates/db), but it
        // is a batch the undo takes back, and the words say so
        assert!(undo_question(&one).starts_with("Take back the last batch only: 4 rejected."));
    }
}

/// Whether the newest good build holds the names as they are: none was
/// written after it. A stamp is in seconds, and a build and an acceptance
/// in one second cannot be told apart, so a change at the build's own second
/// counts as after it: the rebuild is the safe side.
pub fn built_since_names(
    runs: &[sclbench_db::Run],
    names_changed_at: Option<&str>,
    target: &std::path::Path,
) -> bool {
    // newest first, as the ledger lists them; only a build into the folder
    // this step proposes counts (a copied store keeps its source's runs)
    let Some(build) = runs.iter().find(|r| save::built_into(r, target)) else {
        return false;
    };
    names_changed_at.is_none_or(|changed| changed < build.at.as_str())
}

#[cfg(test)]
mod built_tests {
    use super::built_since_names;

    fn t() -> &'static std::path::Path {
        std::path::Path::new("/w/b")
    }

    fn build(at: &str, verdict: sclbench_db::Verdict) -> sclbench_db::Run {
        sclbench_db::Run {
            id: 1,
            at: at.into(),
            kind: sclbench_db::RunKind::Build,
            tool: String::new(),
            args: "out=/w/b".into(),
            verdict,
            summary: String::new(),
            note: String::new(),
        }
    }

    /// A build older than the last acceptance or undo no longer holds the
    /// names: step 6 is ready again. One made in the same second as the
    /// change counts as older: the stamps cannot tell.
    #[test]
    fn a_build_before_a_change_of_names_is_stale() {
        use sclbench_db::Verdict::{Failed, Ok};
        let good = [build("2026-12-02T10:00:00Z", Ok)];
        assert!(built_since_names(&good, None, t()));
        assert!(built_since_names(&good, Some("2026-12-02T09:59:59Z"), t()));
        assert!(!built_since_names(&good, Some("2026-12-02T10:00:00Z"), t()));
        assert!(!built_since_names(&good, Some("2026-12-02T10:00:01Z"), t()));
        assert!(!built_since_names(&[], None, t()));
        assert!(!built_since_names(
            &[build("2026-12-02T10:00:00Z", Failed)],
            None,
            t()
        ));
        // a build made elsewhere (a copied store's) is not this step's
        assert!(!built_since_names(
            &good,
            None,
            std::path::Path::new("/w/c")
        ));
    }
}
