//! The transcript of `tools/step7/import_build.ps1`: `HH:MM:SS BLOCK text`
//! per block, `compiled N, failed M, kept K` and `failed: X Y` at the end.
//! Read as the script writes it today; a later round gives it JSON.

use super::Parsed;
use regex::Regex;
use sclbench_db::{RunItem, Verdict};

/// What one block's line says, by the script's words. The last line of a
/// block wins: a generated source compiles first and the original is put
/// back after, which is the state the project ends in.
fn outcome(rest: &str) -> Option<&'static str> {
    const FAILED: [&str; 6] = [
        "FAILED",
        "NOT ADDED",
        "MISSING SOURCE",
        "PUT BACK FAILED",
        "COPY FAILED",
        "DROP FAILED",
    ];
    if FAILED.iter().any(|w| rest.starts_with(w)) {
        Some("failed")
    } else if rest.starts_with("dropped") {
        // a merged build's block removed after every compile (`drop` in order.txt)
        Some("dropped")
    } else if rest.starts_with("original put back") || rest.starts_with("restored") {
        Some("put-back")
    } else if rest.starts_with("ok (") {
        Some("compiled")
    } else if rest.starts_with("generated:")
        || rest.starts_with("copied from")
        || rest.starts_with("stays as")
        || rest.starts_with("not in the original")
    {
        Some("kept")
    } else {
        None
    }
}

pub(super) fn parse(text: &str) -> Parsed {
    // the block names the script writes: OB, FB, FC, DB, UDT, SFB, SFC
    let line = Regex::new(r"^\d\d:\d\d:\d\d ((?:OB|FB|FC|DB|UDT|SFB|SFC)\d+) (.*)$")
        .expect("a fixed pattern");
    let totals = Regex::new(r"^\d\d:\d\d:\d\d compiled (\d+), failed (\d+), kept (\d+)")
        .expect("a fixed pattern");
    let mut items: Vec<RunItem> = Vec::new();
    let mut summary = None;
    let mut error = None;
    let mut program = String::new();
    for l in text.lines().map(str::trim_end) {
        if let Some(c) = totals.captures(l) {
            summary = Some((
                c[1].to_owned(),
                c[2].parse::<usize>().unwrap_or(0),
                c[3].to_owned(),
            ));
        } else if let Some(c) = line.captures(l) {
            let Some(outcome) = outcome(&c[2]) else {
                continue;
            };
            let item = RunItem {
                item: c[1].to_owned(),
                outcome: outcome.to_owned(),
                note: c[2].to_owned(),
            };
            match items.iter_mut().find(|i| i.item == item.item) {
                Some(old) => *old = item,
                None => items.push(item),
            }
        } else if let Some(rest) = l.get(9..).filter(|_| l.as_bytes().get(2) == Some(&b':')) {
            if rest.starts_with("ERROR") {
                error = Some(rest.to_owned());
            } else if rest.starts_with("program ") {
                program = rest.to_owned();
            }
        }
    }
    let (verdict, line) = match (&summary, &error) {
        (_, Some(e)) => (Verdict::Failed, e.clone()),
        (None, None) => (
            Verdict::Failed,
            "no `compiled N, failed M, kept K` line: the import did not finish".into(),
        ),
        (Some((done, 0, kept)), _) => (
            Verdict::Ok,
            format!("compiled {done}, failed 0, kept {kept}"),
        ),
        (Some((done, failed, kept)), _) => (
            Verdict::Differs,
            format!("compiled {done}, failed {failed}, kept {kept}"),
        ),
    };
    let summary = match program.is_empty() {
        true => line,
        false => format!("{line}; {program}"),
    };
    Parsed {
        verdict,
        summary,
        items,
        plc: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\u{0}junk line\n\
16:54:00 program S7 Program: 217 of 223 blocks of the build there\n\
16:54:03 SFB3 copied from the Standard Library (System Function Blocks)\n\
16:54:04 FB30 copied from the other project\n\
16:54:05 FC25 COPY FAILED: not in the other project\n\
16:54:36 FB61 generated: ok\n\
16:54:54 UDT4 ok (udt4.awl)\n\
16:55:25 FC109 FAILED (fc109.scl): no block written\n\
16:57:21 FB61 original put back\n\
16:57:22 FC7 dropped\n\
16:57:22 FC8 DROP FAILED x\n\
16:57:23 compiled 180, failed 1, kept 42\n\
16:57:23 failed: FC109\n";

    #[test]
    fn blocks_take_their_last_line_and_the_totals_decide() {
        let p = parse(LOG);
        let got: Vec<_> = p
            .items
            .iter()
            .map(|i| (i.item.as_str(), i.outcome.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("SFB3", "kept"),
                ("FB30", "kept"),
                ("FC25", "failed"),
                ("FB61", "put-back"),
                ("UDT4", "compiled"),
                ("FC109", "failed"),
                ("FC7", "dropped"),
                ("FC8", "failed")
            ]
        );
        assert_eq!(p.verdict, Verdict::Differs);
        assert!(
            p.summary
                .starts_with("compiled 180, failed 1, kept 42; program S7 Program")
        );
    }

    #[test]
    fn a_clean_run_is_ok_and_a_cut_one_failed() {
        let ok = parse("16:57:23 compiled 3, failed 0, kept 1\n");
        assert_eq!(ok.verdict, Verdict::Ok);
        assert_eq!(
            parse("16:54:54 UDT4 ok (udt4.awl)\n").verdict,
            Verdict::Failed
        );
        assert_eq!(
            parse("16:54:00 ERROR symbol import: x\n").verdict,
            Verdict::Failed
        );
    }
}
