//! What a `name` run reports: a line per unit, the refusals, a summary, and the run in the ledger.

use super::{chat::Usage, proposer::Checked};
use crate::exit::Failure;
use sclbench_db::{RunItem, RunKind, Verdict};
use std::{path::Path, time::Duration};

/// What came of one unit.
#[derive(Debug, Default)]
pub struct Outcome {
    pub label: String,
    /// Names that passed the checks (stored unless a dry run) with the ids stored.
    pub proposed: Vec<Checked>,
    pub ids: Vec<i64>,
    /// `FB10 STAT3 → Min` and the reason, after the model's second try.
    pub refused: Vec<(String, String)>,
    /// Why the unit could not be done at all.
    pub failed: Option<String>,
    pub usage: Usage,
    /// The model that answered last.
    pub model: String,
    /// Turns of the model's conversation (agent mode).
    pub turns: usize,
    /// The conversation ran to its turn limit without `done` (agent mode).
    pub ended_at_limit: bool,
    /// Variables of the unit with no name stored at its end (agent mode).
    pub left: usize,
    /// The unit's second pass, after a first that ended at the turn limit (agent mode).
    pub second_pass: bool,
}

#[derive(Debug, Default)]
pub struct Totals {
    pub units: usize,
    pub failed: usize,
    pub proposed: usize,
    pub refused: usize,
    pub usage: Usage,
    /// Units that ended at the turn limit, and the variables they left.
    pub at_limit: usize,
    pub left_at_limit: usize,
    pub second_passes: usize,
}

impl Totals {
    pub fn of(outcomes: &[Outcome]) -> Totals {
        let mut t = Totals::default();
        for o in outcomes {
            t.units += 1;
            t.failed += usize::from(o.failed.is_some());
            t.proposed += o.proposed.len();
            t.refused += o.refused.len();
            t.usage.add(o.usage);
            if o.ended_at_limit {
                t.at_limit += 1;
                t.left_at_limit += o.left;
            }
            t.second_passes += usize::from(o.second_pass);
        }
        t
    }

    /// The summary line, also the ledger's.
    pub fn summary(&self, model: &str, seconds: f64, dry_run: bool) -> String {
        let verb = if dry_run {
            "would be proposed, nothing written"
        } else {
            "proposed"
        };
        let limit = match (self.at_limit, self.second_passes) {
            (0, 0) => String::new(),
            (n, passes) => format!(
                ", {n} ended at the turn limit with {} variables left, {passes} second passes",
                self.left_at_limit
            ),
        };
        format!(
            "{} {verb}, {} refused, {} of {} units failed{limit}; model {model}, {} requests ({} from cache), tokens {}/{} (cached {}), {seconds:.0} s",
            self.proposed,
            self.refused,
            self.failed,
            self.units,
            self.usage.requests,
            self.usage.cached,
            self.usage.prompt_tokens,
            self.usage.completion_tokens,
            self.usage.cached_tokens,
        )
    }
}

/// The lines of one unit on stdout.
pub fn print_unit(o: &Outcome, dry_run: bool) -> Result<(), Failure> {
    let verb = if dry_run { "would" } else { "proposed" };
    match &o.failed {
        Some(why) => outln!("failed\t{}\t{why}", o.label)?,
        None => outln!(
            "unit\t{}\t{} {verb}, {} refused{}",
            o.label,
            o.proposed.len(),
            o.refused.len(),
            at_limit(o)
        )?,
    }
    for (n, c) in o.proposed.iter().enumerate() {
        let id = o.ids.get(n).map_or(String::new(), |id| format!("#{id}"));
        outln!("{verb}\t{id}\t{}\t// {}\t{}", c.label(), c.comment, c.why)?;
    }
    for (label, why) in &o.refused {
        outln!("refused\t{label}\t{why}")?;
    }
    Ok(())
}

/// Records the run: kind `name`, one item per unit.
pub fn record(
    path: &Path,
    args: &str,
    outcomes: &[Outcome],
    totals: &Totals,
    summary: &str,
) -> Result<(), Failure> {
    let items = outcomes
        .iter()
        .map(|o| RunItem {
            item: o.label.clone(),
            outcome: match &o.failed {
                Some(_) => "failed".to_owned(),
                None => format!(
                    "{} proposed, {} refused{}",
                    o.proposed.len(),
                    o.refused.len(),
                    at_limit(o)
                ),
            },
            note: o.failed.clone().unwrap_or_default(),
        })
        .collect();
    let verdict = if totals.failed > 0 {
        Verdict::Failed
    } else {
        Verdict::Ok
    };
    crate::project::runs::record(path, RunKind::Name, args, verdict, summary, items)
}

/// `, at the turn limit with 12 left` for a unit that ended there.
fn at_limit(o: &Outcome) -> String {
    match o.ended_at_limit {
        true => format!(", at the turn limit with {} left", o.left),
        false => String::new(),
    }
}

pub fn seconds(since: std::time::Instant) -> f64 {
    Duration::as_secs_f64(&since.elapsed())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_counts_units_requests_and_tokens() {
        let usage = Usage {
            requests: 5,
            cached: 2,
            prompt_tokens: 1000,
            completion_tokens: 300,
            cached_tokens: 400,
        };
        let t = Totals {
            units: 4,
            failed: 1,
            proposed: 9,
            refused: 2,
            usage,
            ..Totals::default()
        };
        assert_eq!(
            t.summary("p/m", 12.4, false),
            "9 proposed, 2 refused, 1 of 4 units failed; model p/m, 5 requests (2 from cache), tokens 1000/300 (cached 400), 12 s"
        );
        assert!(
            t.summary("p/m", 1.0, true)
                .contains("would be proposed, nothing written")
        );
        let outcomes = [
            Outcome {
                usage,
                ..Outcome::default()
            },
            Outcome {
                failed: Some("x".into()),
                ..Outcome::default()
            },
        ];
        let totals = Totals::of(&outcomes);
        assert_eq!(
            (totals.units, totals.failed, totals.usage.requests),
            (2, 1, 5)
        );
        assert!(!totals.summary("p/m", 1.0, false).contains("turn limit"));
    }

    #[test]
    fn units_at_the_turn_limit_and_second_passes_are_counted() {
        let outcomes = [
            Outcome {
                ended_at_limit: true,
                left: 7,
                ..Outcome::default()
            },
            Outcome {
                second_pass: true,
                ended_at_limit: true,
                left: 2,
                ..Outcome::default()
            },
            Outcome {
                second_pass: true,
                ..Outcome::default()
            },
        ];
        let totals = Totals::of(&outcomes);
        assert_eq!(
            (totals.at_limit, totals.left_at_limit, totals.second_passes),
            (2, 9, 2)
        );
        assert!(
            totals
                .summary("p/m", 1.0, false)
                .starts_with("0 proposed, 0 refused, 0 of 3 units failed, 2 ended at the turn limit with 9 variables left, 2 second passes; model p/m"),
            "{}",
            totals.summary("p/m", 1.0, false)
        );
        assert_eq!(at_limit(&outcomes[0]), ", at the turn limit with 7 left");
    }
}
