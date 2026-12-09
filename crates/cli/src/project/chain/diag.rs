//! The diagnostic buffers of two PLCSIM smoke tests compared (`LOG.diag.txt`
//! of `tools/step7/plcsim_smoke.ps1`): the original's and the rebuild's must
//! hold the same events, in the same order, once their time stamps are gone.
//! A buffer is STEP 7's text: events after a `</EVENT_ID/>` line, each
//! opening with `Event N of M Event ID 16# XXXX` and closing with a line of
//! its time and date (`04:39:18.961 PM<TAB>11/30/2026`).

use regex::Regex;
use sclbench_db::{RunItem, Verdict};
use std::sync::LazyLock;

/// A line of time and date only, in the 12- or 24-hour form and any date
/// order the guest's locale writes.
static STAMP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\d{1,2}:\d\d:\d\d(\.\d+)?(\s*[AP]M)?\s+\d{1,4}[./-]\d{1,2}[./-]\d{1,4}$")
        .expect("a fixed pattern")
});
/// An event's first line; its number and the count are left out, as one
/// event more or less renumbers the rest, and the item names the place.
static HEADER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Event \d+ of \d+\s*").expect("a fixed pattern"));
const SEPARATOR: &str = "</EVENT_ID/>";

/// One event of a buffer: its lines without the time stamp.
#[derive(Debug, PartialEq, Eq)]
struct Event {
    lines: Vec<String>,
}

/// Two buffers compared.
#[derive(Debug, PartialEq, Eq)]
pub struct Buffers {
    pub verdict: Verdict,
    /// One line, for the ledger.
    pub summary: String,
    /// One item per event (`event 3`): `equal`, `differs` (note: the first
    /// lines apart), `missing` (only in the original) or `extra`.
    pub items: Vec<RunItem>,
}

/// The events of a buffer's text, in order. Lines before the first event
/// header (none in STEP 7's text) are an event of their own, so they are
/// compared too.
fn events(text: &str) -> Vec<Event> {
    let mut events: Vec<Event> = Vec::new();
    let lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && *l != SEPARATOR && !STAMP.is_match(l));
    for line in lines {
        match (HEADER.find(line), events.last_mut()) {
            (None, Some(event)) => event.lines.push(line.to_owned()),
            (header, _) => events.push(Event {
                lines: vec![line[header.map_or(0, |h| h.end())..].to_owned()],
            }),
        }
    }
    events
}

/// The first lines where two events part, as a note.
fn first_difference(orig: &Event, new: &Event) -> String {
    let at = (orig.lines.iter().zip(&new.lines))
        .position(|(o, n)| o != n)
        .unwrap_or(orig.lines.len().min(new.lines.len()));
    let line = |e: &Event| e.lines.get(at).map_or("(end)", String::as_str).to_owned();
    format!(
        "line {}: original `{}`, rebuild `{}`",
        at + 1,
        line(orig),
        line(new)
    )
}

/// Compares the original's buffer with the rebuild's, without time stamps.
pub fn compare(orig: &str, new: &str) -> Buffers {
    let (orig, new) = (events(orig), events(new));
    let item = |n: usize, outcome: &str, note: String| RunItem {
        item: format!("event {}", n + 1),
        outcome: outcome.to_owned(),
        note,
    };
    let items: Vec<RunItem> = (0..orig.len().max(new.len()))
        .map(|n| match (orig.get(n), new.get(n)) {
            (Some(o), Some(m)) if o == m => item(n, "equal", String::new()),
            (Some(o), Some(m)) => item(n, "differs", first_difference(o, m)),
            (Some(o), None) => item(n, "missing", o.lines[0].clone()),
            (None, Some(m)) => item(n, "extra", m.lines[0].clone()),
            (None, None) => unreachable!("n is below the longer length"),
        })
        .collect();
    let apart = items.iter().filter(|i| i.outcome != "equal").count();
    let (verdict, summary) = match (apart, orig.is_empty() && new.is_empty()) {
        // a buffer that could not be read is no proof of anything
        (_, true) => (Verdict::Failed, "both buffers are empty".to_owned()),
        (0, _) => (
            Verdict::Ok,
            format!(
                "diag buffers equal without time stamps, {} events",
                orig.len()
            ),
        ),
        (n, _) => (
            Verdict::Differs,
            format!(
                "diag buffers differ: {n} of {} events (original {}, rebuild {})",
                items.len(),
                orig.len(),
                new.len()
            ),
        ),
    };
    Buffers {
        verdict,
        summary,
        items,
    }
}

/// A buffer file as text: UTF-8, else the guest's cp1252.
pub fn decode(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_owned(),
        Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIG: &str = "\
</EVENT_ID/>\r
Event 1 of 2 Event ID 16# 530D \r
New startup information in STOP mode\r
Operating mode: STOP (internal)\r
Incoming event\r
04:39:18.961 PM\t11/30/2026\r
\r
\r
</EVENT_ID/>\r
Event 2 of 2 Event ID 16# 4303 \r
STOP caused by stop switch being activated\r
Incoming event\r
04:38:57.052 PM\t11/30/2026\r
";

    #[test]
    fn buffers_apart_only_in_their_stamps_are_equal() {
        let new = ORIG
            .replace("04:39:18.961 PM\t11/30/2026", "06:09:11.767 PM\t12/01/2026")
            .replace("04:38:57.052 PM", "18:08:49.917   ");
        let buffers = compare(ORIG, &new);
        assert_eq!(buffers.verdict, Verdict::Ok);
        assert_eq!(
            buffers.summary,
            "diag buffers equal without time stamps, 2 events"
        );
        assert_eq!(buffers.items.len(), 2);
        assert!(buffers.items.iter().all(|i| i.outcome == "equal"));
    }

    #[test]
    fn a_changed_line_and_a_missing_event_are_told() {
        let new = ORIG.replace(
            "STOP caused by stop switch",
            "STOP caused by programming error",
        );
        let buffers = compare(ORIG, &new);
        assert_eq!(buffers.verdict, Verdict::Differs);
        assert_eq!(buffers.items[0].outcome, "equal");
        assert_eq!(buffers.items[1].outcome, "differs");
        assert_eq!(
            buffers.items[1].note,
            "line 2: original `STOP caused by stop switch being activated`, \
             rebuild `STOP caused by programming error being activated`"
        );
        let cut = &ORIG[..ORIG.find("</EVENT_ID/>\r\nEvent 2").expect("event 2")];
        let buffers = compare(ORIG, cut);
        assert_eq!(buffers.verdict, Verdict::Differs);
        assert_eq!(
            (
                buffers.items[1].outcome.as_str(),
                buffers.items[1].note.as_str()
            ),
            ("missing", "Event ID 16# 4303")
        );
        assert_eq!(compare(cut, ORIG).items[1].outcome, "extra");
        assert!(compare(cut, ORIG).summary.contains("original 1, rebuild 2"));
    }

    #[test]
    fn empty_buffers_prove_nothing() {
        assert_eq!(compare("", "\r\n").verdict, Verdict::Failed);
    }

    #[test]
    fn a_buffer_is_utf8_or_cp1252() {
        assert_eq!(decode(b"\xef\xbb\xbfab"), "ab");
        assert_eq!(decode(b"Temp \xb0C"), "Temp \u{b0}C");
    }
}
