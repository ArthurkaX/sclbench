//! A job in the guest writes a log; a log that stops growing means a hang (a hidden modal window
//! in session 0 is the usual cause), and the job must end with an error instead of waiting.

use super::guest::Guest;
use std::time::{Duration, Instant};
/// Stall detector over (time, log length) observations; pure, so it is tested without a clock.
pub struct Stall {
    limit: Duration,
    len: u64,
    changed: Duration,
}

impl Stall {
    pub fn new(limit: Duration) -> Self {
        Self {
            limit,
            len: 0,
            changed: Duration::ZERO,
        }
    }

    /// `true` when the length has not changed for the limit.
    pub fn observe(&mut self, now: Duration, len: u64) -> bool {
        if len != self.len {
            self.len = len;
            self.changed = now;
        }
        now.saturating_sub(self.changed) >= self.limit
    }
}

#[derive(Debug, PartialEq)]
pub enum Ended {
    Done,
    Stalled(u64),
    TimedOut,
}

pub struct Limits {
    pub poll: Duration,
    pub stall: Duration,
    pub max: Duration,
}

/// The guest command that prints `LENGTH FLAG` of a log: FLAG is 1 when `end_pattern` (a regex)
/// matches a line of it, and the length is `-` while the file is not there.
///
/// The guest's PowerShell 5.1 has no `-Raw`, and `Get-Content` reads a file without a mark in the
/// ANSI code page (the English footer of `Stop-Transcript`, in a log with a Cyrillic path, then
/// fails to match): the bytes are read (with ReadWrite sharing, as `Get-Content` did, since the
/// transcript holds the file open) as UTF-8, and as UTF-16 when they start with its mark. The
/// `(?m)` is what makes `^` and `$` the ends of a line, as they are on this host. A read that fails
/// stops the script before it prints (no `0 0` that would reset the stall clock), and the file is
/// let go of either way.
pub fn probe_script(log: &str, end_pattern: &str) -> Result<String, String> {
    let (log, pattern) = (super::guest::quote(log)?, super::guest::quote(end_pattern)?);
    Ok(format!(
        "$ErrorActionPreference='Stop'; $f={log}; if (Test-Path $f) {{ \
         $s=[IO.File]::Open($f,'Open','Read','ReadWrite'); $m=New-Object IO.MemoryStream; \
         try {{ $s.CopyTo($m) }} finally {{ $s.Dispose() }}; $b=$m.ToArray(); \
         $t=$(if ($b.Length -ge 2 -and $b[0] -eq 0xFF -and $b[1] -eq 0xFE) \
             {{ [Text.Encoding]::Unicode.GetString($b) }} \
             else {{ [Text.Encoding]::UTF8.GetString($b) }}); \
         \"$($b.Length) $([int]($t -match ('(?m)' + {pattern})))\" \
         }} else {{ '- 0' }}"
    ))
}

pub fn parse_probe(text: &str) -> Result<(u64, bool), String> {
    let mut it = text.split_whitespace();
    let (len, flag) = (it.next(), it.next());
    match (len, flag) {
        (Some("-"), Some("0")) => Ok((0, false)),
        (Some(l), Some(f)) => Ok((
            l.parse().map_err(|_| format!("probe answered {text:?}"))?,
            f == "1",
        )),
        _ => Err(format!("probe answered {text:?}")),
    }
}

pub fn wait(
    guest: &dyn Guest,
    probe: &str,
    limits: &Limits,
    progress: impl FnMut(u64),
) -> Result<Ended, String> {
    let mut last = 0;
    wait_with(
        || {
            let out = guest.exec(probe, Duration::from_secs(60))?;
            // the agent answered but PowerShell printed nothing (seen once in a smoke test, a
            // minute in): no news of the log, so a probe that keeps doing so ends as a stall
            let seen = parse_probe(&out.out).unwrap_or((last, false));
            last = seen.0;
            Ok(seen)
        },
        limits,
        progress,
    )
}

/// The wait over any way of looking at the log: `probe` answers (length, ended).
pub fn wait_with(
    mut probe: impl FnMut() -> Result<(u64, bool), String>,
    limits: &Limits,
    mut progress: impl FnMut(u64),
) -> Result<Ended, String> {
    let (start, mut stall) = (Instant::now(), Stall::new(limits.stall));
    loop {
        let (len, done) = probe()?;
        if done {
            return Ok(Ended::Done);
        }
        progress(len);
        let now = start.elapsed();
        if stall.observe(now, len) {
            return Ok(Ended::Stalled(len));
        }
        if now >= limits.max {
            return Ok(Ended::TimedOut);
        }
        std::thread::sleep(limits.poll);
    }
}

#[cfg(test)]
mod tests {
    use super::super::guest::fake::{ok, scripted};
    use super::*;

    #[test]
    fn stall_counts_from_the_last_change() {
        let mut s = Stall::new(Duration::from_secs(60));
        let t = Duration::from_secs;
        assert!(!s.observe(t(0), 0));
        assert!(!s.observe(t(30), 10));
        assert!(!s.observe(t(80), 10));
        assert!(s.observe(t(90), 10));
        assert!(!s.observe(t(100), 11));
    }

    #[test]
    fn probe_lines() {
        assert_eq!(parse_probe("- 0\r\n").unwrap(), (0, false));
        assert_eq!(parse_probe("120 1").unwrap(), (120, true));
        assert!(parse_probe("oops").is_err());
        let s = probe_script(r"C:\a\it's.txt", "transcript end").unwrap();
        assert!(s.contains(r"'C:\a\it''s.txt'") && s.contains("'transcript end'"));
        // the bytes, not `Get-Content`: its default encoding is the ANSI code page
        // opened with ReadWrite sharing: the transcript holds the log open for writing
        assert!(
            s.contains("'Open','Read','ReadWrite'")
                && s.contains("$ErrorActionPreference='Stop'")
                && s.contains("finally { $s.Dispose() }")
                && s.contains("UTF8")
                && s.contains("Unicode")
        );
        assert!(!s.contains("Get-Content"));
        // `^` and `$` are the ends of a line, as on this host
        assert!(s.contains("'(?m)' + 'transcript end'"), "{s}");
    }

    #[test]
    fn wait_ends_done_stalled_or_failed() {
        let fast = Limits {
            poll: Duration::from_millis(1),
            stall: Duration::from_millis(30),
            max: Duration::from_secs(5),
        };
        let g = scripted(vec![ok("- 0"), ok("10 0"), ok("20 1")]);
        let mut seen = vec![];
        assert_eq!(wait(&g, "p", &fast, |l| seen.push(l)).unwrap(), Ended::Done);
        assert_eq!(seen, [0, 10]);
        let g = scripted(std::iter::repeat_with(|| ok("10 0")).take(2000).collect());
        assert_eq!(wait(&g, "p", &fast, |_| {}).unwrap(), Ended::Stalled(10));
        let g = scripted(vec![ok("10 0"), ok(""), ok("12 0"), ok("12 1")]);
        let mut seen = vec![];
        assert_eq!(wait(&g, "p", &fast, |l| seen.push(l)).unwrap(), Ended::Done);
        assert_eq!(seen, [10, 10, 12]);
        let g = scripted(std::iter::repeat_with(|| ok("")).take(2000).collect());
        assert_eq!(wait(&g, "p", &fast, |_| {}).unwrap(), Ended::Stalled(0));
        let g = scripted(vec![Err("agent down".into())]);
        assert!(wait(&g, "p", &fast, |_| {}).is_err());
    }
}
