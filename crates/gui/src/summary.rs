//! The summary view: what the project holds and how far the work has come,
//! for the owner and for colleagues shown over the shoulder. The numbers are
//! `sclbench status`' own ([`sclbench_cli::status::collect`]), the lift
//! counts those of the window, the last runs those of the store's ledger.

use sclbench_cli::status::StatusReport as Report;
use std::collections::BTreeMap;

/// The report of `status`, while it is read on a background thread.
#[derive(Default)]
pub enum Reading {
    #[default]
    Loading,
    Ready(Box<Report>),
    Failed(String),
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
}

#[cfg(test)]
mod tests {
    use super::{group_reasons, shares};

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
