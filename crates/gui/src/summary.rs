//! The summary view: what the project holds and how far the work has come,
//! for the owner and for colleagues shown over the shoulder. The numbers are
//! `sclbench status`' own ([`sclbench_cli::status::collect`]), the lift
//! counts those of the window, the last runs those of the store's ledger.

use sclbench_cli::status::StatusReport as Report;
use sclbench_db::OriginalKind;
use std::collections::BTreeMap;

/// The report of `status`, while it is read on a background thread.
#[derive(Default)]
pub enum Reading {
    #[default]
    Loading,
    Ready(Box<Report>),
    Failed(String),
}

/// What an original kept in the store is, in a word or three.
pub fn original_kind(kind: OriginalKind) -> &'static str {
    match kind {
        OriginalKind::Step7Project => "STEP 7 project",
        OriginalKind::Step7Offline => "STEP 7 offline project",
        OriginalKind::IoList => "IO list",
        OriginalKind::Document => "Document",
        OriginalKind::HmiPanel => "HMI panel",
        OriginalKind::HmiProject => "HMI project database",
    }
}

/// The refusals of the lifter grouped by what they say: the position the
/// message ends with (`(at byte 130 of the code)`) differs per block, the
/// reason does not. Most frequent first, ties by text.
pub fn group_reasons<'a>(reasons: impl IntoIterator<Item = &'a str>) -> Vec<(String, usize)> {
    let mut groups: BTreeMap<String, usize> = BTreeMap::new();
    for reason in reasons {
        let kind = match reason.rfind(" (at ") {
            Some(at) if reason.ends_with(')') => &reason[..at],
            _ => reason,
        };
        *groups.entry(kind.to_owned()).or_default() += 1;
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    groups
}

/// The shares of a bar of named, proposed and unnamed, as fractions of the
/// whole; all zero for an empty whole.
pub fn shares(named: usize, proposed: usize, unnamed: usize) -> [f32; 3] {
    let whole = (named + proposed + unnamed) as f32;
    if whole == 0. {
        return [0.; 3];
    }
    [named, proposed, unnamed].map(|n| n as f32 / whole)
}

/// State of the summary view.
#[derive(Default)]
pub struct SummaryState {
    pub reading: Reading,
    /// When the reading started (its bar's time).
    pub since: Option<std::time::Instant>,
    /// The report read before, while the project file is read again: the guide's steps keep
    /// what they showed (a write or an edit reads the file again; its steps did not change).
    pub before: Option<Box<Report>>,
}

impl SummaryState {
    /// A reading starts: the report in hand, if any, is kept until the new one is in.
    pub fn start(&mut self) {
        if let Reading::Ready(report) = std::mem::take(&mut self.reading) {
            self.before = Some(report);
        }
        self.since = Some(std::time::Instant::now());
    }

    /// The reading ended.
    pub fn end(&mut self, reading: Reading) {
        self.reading = reading;
        self.before = None;
    }

    /// The report the steps go by: the one read, or while it is read again the one before.
    pub fn report(&self) -> Option<&Report> {
        match &self.reading {
            Reading::Ready(report) => Some(report),
            Reading::Loading => self.before.as_deref(),
            Reading::Failed(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Reading, Report, SummaryState, group_reasons, shares};

    fn report(symbols: usize) -> Box<Report> {
        Box::new(Report {
            is_store: true,
            originals: Vec::new(),
            symbol_table: sclbench_cli::status::TableSummary {
                symbols,
                ..Default::default()
            },
            programs: Vec::new(),
            io: Vec::new(),
            documents: Vec::new(),
            panels: Vec::new(),
            rows: Vec::new(),
            runs: Vec::new(),
            names_changed_at: None,
            kept: 0,
            accept: Default::default(),
        })
    }

    fn symbols(state: &SummaryState) -> Option<usize> {
        state.report().map(|r| r.symbol_table.symbols)
    }

    /// Only the very first reading has no report; a reading again keeps the last one until
    /// the new one is in, and a failed one shows none.
    #[test]
    fn a_reading_again_keeps_the_report_before() {
        let mut state = SummaryState::default();
        state.start();
        assert_eq!(symbols(&state), None);
        state.end(Reading::Ready(report(3)));
        assert_eq!(symbols(&state), Some(3));
        state.start();
        assert!(matches!(state.reading, Reading::Loading));
        assert_eq!(symbols(&state), Some(3));
        state.end(Reading::Ready(report(5)));
        assert_eq!(symbols(&state), Some(5));
        assert!(state.before.is_none());
        state.start();
        state.end(Reading::Failed("gone".into()));
        assert_eq!(symbols(&state), None);
    }

    /// The position at the end of a refusal is not part of its reason.
    #[test]
    fn refusals_are_grouped_by_their_reason() {
        let groups = group_reasons([
            "a value used as another type than its own (at byte 130 of the code)",
            "a value used as another type than its own (at byte 8 of the code)",
            "no structure (at byte 4 of the code)",
            "a plain reason",
            "no structure (at byte 9 of the code)",
            "a plain reason",
        ]);
        let want = [
            ("a plain reason", 2),
            ("a value used as another type than its own", 2),
            ("no structure", 2),
        ];
        assert_eq!(
            groups
                .iter()
                .map(|(r, n)| (r.as_str(), *n))
                .collect::<Vec<_>>(),
            want
        );
    }

    #[test]
    fn a_bar_shares_the_whole() {
        assert_eq!(shares(0, 0, 0), [0.; 3]);
        assert_eq!(shares(1, 1, 2), [0.25, 0.25, 0.5]);
    }
}
