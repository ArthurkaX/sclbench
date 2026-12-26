//! The lines a script writes when it is done, and what an older script writes instead.
//!
//! A job ends when its log holds one of these. Every other way of telling was a matter of the
//! console's language (`Stop-Transcript` writes its footer in it, so an English `transcript end`
//! never comes on a Russian Windows) or of what the script printed before it wrote its results.
//! The markers now are unlocalized lines of the scripts themselves; the old ones stay accepted, so
//! a copy made before them still ends a job.
//!
//! Pure: this host's own regex and the guest's probe command are built from the same table, and
//! tested without Windows.

/// What ends a job's log. A `$` is written `\r?$`: the scripts write CRLF, and in multi-line
/// mode neither this host's regex nor .NET's takes `$` before a `\r`.
pub struct Marker {
    /// The line the script prints once its results are whole (a regex, matched anywhere).
    pub done: &'static str,
    /// What the scripts before this line wrote instead; an older copy in the guest writes only this.
    pub older: &'static [&'static str],
}

/// the import prints `sclb-import-done` once `import.json` is whole, before
/// `Stop-Transcript`, whose footer is `transcript end` in English only.
pub const IMPORT: Marker = Marker {
    done: r"^sclb-import-done\r?$",
    older: &["transcript end"],
};

/// A smoke test (`s7daemon-cli plcsim-smoke`, and the PowerShell ones of older copies) prints
/// `HH:mm:ss done` once its JSON is whole. The line is the same as the one older copies wrote,
/// only written after the JSON instead of before it; a smoke log read into the ledger is finished
/// by the same line.
pub const SMOKE: Marker = Marker {
    done: crate::project::runs::SMOKE_DONE,
    older: &[],
};

impl Marker {
    /// The pattern a log is watched for: the script's own line, else what an older script wrote.
    pub fn end_pattern(&self) -> String {
        std::iter::once(self.done)
            .chain(self.older.iter().copied())
            .collect::<Vec<_>>()
            .join("|")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matches(pattern: &str, text: &str) -> bool {
        regex::Regex::new(&format!("(?m){pattern}"))
            .unwrap()
            .is_match(text)
    }

    #[test]
    fn the_markers_are_lines_of_their_own() {
        assert!(matches(IMPORT.done, "sclb-import-done"));
        assert!(!matches(IMPORT.done, "x sclb-import-done"));
        assert!(matches(SMOKE.done, "12:00:01 done"));
        assert!(!matches(SMOKE.done, "12:00:01 not done"));
        assert!(!matches(SMOKE.done, "done"));
    }

    #[test]
    fn an_older_script_still_ends_its_job() {
        let import = IMPORT.end_pattern();
        // the new line, then the English footer of an older copy, whole
        assert!(matches(&import, "sclb-import-done"));
        assert!(matches(
            &import,
            "compiled 180, failed 0, kept 42\r\n\r\n**********\r\ntranscript end"
        ));
        // the footer `Stop-Transcript` writes in another language is not a marker
        assert!(!matches(
            &import,
            "compiled 180\r\n\u{41a}\u{43e}\u{43d}\u{435}\u{446} \u{437}\u{430}\u{43f}\u{438}\u{441}\u{438} \u{43f}\u{440}\u{43e}\u{442}\u{43e}\u{43a}\u{43e}\u{43b}\u{430} Windows PowerShell"
        ));
        assert!(!matches(&import, "Get-Process: no such name"));
        let smoke = SMOKE.end_pattern();
        assert!(matches(&smoke, "12:00:01 done"));
        assert!(!matches(&smoke, "12:00:01 starting"));
    }

    /// The logs are PowerShell's, with CRLF line ends, here and in the guest.
    #[test]
    fn a_marker_ends_a_crlf_log() {
        for (marker, log) in [
            (
                &IMPORT,
                "compiled 1, failed 0, kept 0\r\nsclb-import-done\r\n**********\r\n",
            ),
            (&SMOKE, "12:00:00 diag buffer ok\r\n12:00:01 done\r\n"),
        ] {
            assert!(matches(&marker.end_pattern(), log), "{log:?}");
        }
        assert!(!matches(SMOKE.done, "12:00:01 done twice\r\n"));
    }

    #[test]
    fn a_combined_pattern_is_the_alternative() {
        assert_eq!(SMOKE.end_pattern(), SMOKE.done);
        assert_eq!(
            IMPORT.end_pattern(),
            format!("{}|transcript end", IMPORT.done)
        );
    }
}
