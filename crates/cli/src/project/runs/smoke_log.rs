//! The log of a PLCSIM smoke test (`s7daemon-cli plcsim-smoke`, and the
//! PowerShell smoke scripts of older copies): `HH:MM:SS OK|ERR|FAIL step : text`
//! lines, `download blocks : ok N failed M`, `state end : STATE`, and the
//! diagnostic buffer in `LOG.diag.txt` beside it.

use super::Parsed;
use regex::Regex;
use sclbench_db::{RunItem, Verdict};
use std::path::{Path, PathBuf};

/// The diagnostic buffer next to a log: the script writes `LOG.diag.txt`;
/// `NAME-diag.txt` is how the runs kept so far were named.
pub(super) fn diag_beside(log: &Path) -> Option<PathBuf> {
    let name = log.file_name()?.to_string_lossy().into_owned();
    let stem = name.strip_suffix(".txt").unwrap_or(&name);
    [format!("{name}.diag.txt"), format!("{stem}-diag.txt")]
        .into_iter()
        .map(|n| log.with_file_name(n))
        .find(|p| p.is_file())
}

/// The last line a smoke test writes, once its JSON is whole: it finishes a log here and
/// ends the job in `vm::markers::SMOKE`. `$` is written `\r?$`: the log is written with CRLF.
pub(crate) const DONE: &str = r"^\d\d:\d\d:\d\d done\r?$";

fn diag_events(path: &Path) -> Option<usize> {
    let text = String::from_utf8_lossy(&std::fs::read(path).ok()?).into_owned();
    let events = Regex::new(r"(?m)^Event \d+ of \d+").expect("a fixed pattern");
    Some(events.find_iter(&text).count())
}

pub(super) fn parse(text: &str, diag: Option<&Path>) -> Parsed {
    let step =
        Regex::new(r"^\d\d:\d\d:\d\d (OK|ERR|FAIL)\s+([^:]+?) : ?(.*)$").expect("a fixed pattern");
    // `retries N` is absent in the logs of an older smoke that did not count them
    let download =
        Regex::new(r"^ok (\d+) failed (\d+)(?: retries (\d+))?").expect("a fixed pattern");
    let mut items = Vec::new();
    let (mut downloaded, mut state, mut done) = (None, None, false);
    let mut retries = 0;
    // the line that ends the job ends the log: ` done` inside a step's note is not it
    let end = Regex::new(DONE).expect("a fixed pattern");
    for l in text.lines().map(str::trim_end) {
        done |= end.is_match(l);
        let Some(c) = step.captures(l) else {
            continue;
        };
        let outcome = if &c[1] == "OK" { "ok" } else { "fail" };
        match &c[2] {
            "download blocks" => {
                let found = download.captures(&c[3]);
                let count = |at| {
                    let m = found.as_ref().and_then(|d| d.get(at));
                    m.and_then(|m| m.as_str().parse::<usize>().ok())
                };
                downloaded = found
                    .as_ref()
                    .map(|_| (count(1).unwrap_or(0), count(2).unwrap_or(0)));
                retries = count(3).unwrap_or(0);
            }
            "state end" => state = Some(c[3].to_owned()),
            _ => {}
        }
        items.push(RunItem {
            item: c[2].to_owned(),
            outcome: outcome.to_owned(),
            note: c[3].to_owned(),
        });
    }
    let failed_steps = items.iter().filter(|i| i.outcome == "fail").count();
    // a download of no block, or of some that failed, proves nothing
    let verdict = match (downloaded, failed_steps, done) {
        (_, n, _) if n > 0 => Verdict::Failed,
        (Some((ok, 0)), _, true) if ok > 0 => Verdict::Ok,
        (Some((ok, _)), _, true) if ok > 0 => Verdict::Differs,
        _ => Verdict::Failed,
    };
    let mut parts = Vec::new();
    if let Some((ok, failed)) = downloaded {
        let again = match retries {
            0 => String::new(),
            n => format!(" retries {n}"),
        };
        parts.push(format!("download ok {ok} failed {failed}{again}"));
    }
    parts.extend(state.map(|s| format!("state end {s}")));
    if failed_steps > 0 {
        parts.push(format!("{failed_steps} steps failed"));
    }
    if let Some(events) = diag.and_then(diag_events) {
        parts.push(format!("diag {events} events"));
    }
    if !done {
        parts.push("no `done` line: the run did not finish".into());
    }
    let summary = match parts.is_empty() {
        true => "no steps read".to_owned(),
        false => parts.join(", "),
    };
    Parsed {
        verdict,
        summary,
        items,
        plc: None,
        copy: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "start 17:01:41 C:\\x\n\
17:01:44 OK  stop old PLCSIM : 0 stopped\n\
17:02:44   ... 50 DB135\n\
17:04:34 OK  download blocks : ok 217 failed 0\n\
17:04:57 OK  state end : RUN_P\n\
17:04:59 done\n";

    #[test]
    fn steps_become_items_and_the_download_decides() {
        let p = parse(LOG, None);
        assert_eq!(p.items.len(), 3);
        assert_eq!(p.items[1].note, "ok 217 failed 0");
        assert_eq!(p.verdict, Verdict::Ok);
        assert_eq!(p.summary, "download ok 217 failed 0, state end RUN_P");
    }

    #[test]
    fn retries_are_said_when_there_were_some() {
        // (the download line's end, the summary's start)
        let cases = [
            ("ok 217 failed 0 retries 0", "download ok 217 failed 0, "),
            (
                "ok 217 failed 0 retries 2",
                "download ok 217 failed 0 retries 2, ",
            ),
        ];
        for (line, said) in cases {
            let log = LOG.replace("ok 217 failed 0", line).replace(
                "17:02:44   ... 50 DB135",
                "17:02:44 retry OB1: Online: Connection aborted",
            );
            let p = parse(&log, None);
            assert_eq!(p.verdict, Verdict::Ok, "{line}");
            assert_eq!(p.items.len(), 3, "{line}");
            assert!(p.summary.starts_with(said), "{}", p.summary);
        }
    }

    #[test]
    fn a_failed_step_a_zero_download_or_a_cut_log_is_failed() {
        for word in ["FAIL", "ERR "] {
            let fail = LOG.replace("OK  state end", &format!("{word} state end"));
            let p = parse(&fail, None);
            assert_eq!(p.verdict, Verdict::Failed, "{word}");
            assert_eq!(p.items[2].outcome, "fail", "{word}");
        }
        let zero = LOG.replace("ok 217 failed 0", "ok 0 failed 0");
        assert_eq!(parse(&zero, None).verdict, Verdict::Failed);
        let some = LOG.replace("ok 217 failed 0", "ok 5 failed 2");
        assert_eq!(parse(&some, None).verdict, Verdict::Differs);
        let cut = LOG.replace("17:04:59 done\n", "");
        assert_eq!(parse(&cut, None).verdict, Verdict::Failed);
    }

    /// Only the script's own last line `HH:MM:SS done` finishes a log, as it ends the job
    /// (`vm::markers::SMOKE`): a step's note holding ` done` (a project's name in `open`, an
    /// error's text in a retry) does not, and a log cut after it stays failed.
    #[test]
    fn a_done_inside_a_line_does_not_finish_the_log() {
        let cut = LOG.replace("17:04:59 done\n", "");
        for line in [
            "17:01:45 OK  open : Line done\n",
            "17:02:50 retry OB1: Online: done with errors\n",
            "17:04:59 done twice\n",
        ] {
            let log = format!("{cut}{line}");
            let p = parse(&log, None);
            assert_eq!(p.verdict, Verdict::Failed, "{line}");
            assert!(p.summary.ends_with("the run did not finish"), "{line}");
        }
        let crlf = LOG.replace('\n', "\r\n");
        assert_eq!(parse(&crlf, None).verdict, Verdict::Ok);
    }
}
