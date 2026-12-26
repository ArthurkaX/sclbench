//! A job in the guest writes a log; a log that stops growing means a hang (a hidden modal window
//! in session 0 is the usual cause), and the job must end with an error instead of waiting.

use super::dialogs::Crash;
use super::guest::Guest;
use std::time::{Duration, Instant};

/// How long the log (and the compilers) may stand still before the job's own windows are looked
/// at for a crash box: a slow compile without such a box keeps waiting as before.
pub const CRASH_AFTER: Duration = Duration::from_secs(60);
/// The CPU time of STEP 7's compilers (`s7kafapx` the STL/DB editor, `s7sclapx` SCL) in 100 ns
/// ticks. A large source compiles inside one `Compile()` call while the log stands still: the
/// compiler doing work is progress too, while a hidden modal dialog leaves its process alive
/// but idle.
const CPU_PROBE: &str = "Get-Process s7kafapx,s7sclapx -EA 0 | ForEach-Object { try { [long]$_.TotalProcessorTime.Ticks } catch {} }";

/// Stall detector over (time, log lengths, compiler CPU ticks) observations; pure, so it is
/// tested without a clock.
pub struct Stall {
    limit: Duration,
    len: u64,
    progress_len: u64,
    changed: Duration,
    busy: u64,
    seen: Option<Duration>,
}

impl Stall {
    pub fn new(limit: Duration) -> Self {
        Self {
            limit,
            len: 0,
            progress_len: 0,
            changed: Duration::ZERO,
            busy: 0,
            seen: None,
        }
    }

    /// `true` when neither log has grown and the compilers' CPU time has not moved for the
    /// limit. Growth of the job's progress log is life too. CPU work counts when it is a real
    /// share of the elapsed time, not the idle message pump of a dialog waiting for an answer.
    pub fn observe(&mut self, now: Duration, len: u64, progress_len: u64, busy: u64) -> bool {
        let mut moved = len != self.len || progress_len != self.progress_len;
        if let Some(prev) = self.seen {
            let elapsed = now.saturating_sub(prev);
            let cpu = Duration::from_nanos(busy.saturating_sub(self.busy).saturating_mul(100));
            if busy >= self.busy
                && elapsed > Duration::ZERO
                && cpu >= elapsed / 20
                && cpu >= Duration::from_millis(50)
            {
                moved = true;
            }
        }
        self.busy = busy;
        self.seen = Some(now);
        if moved {
            self.len = len;
            self.progress_len = progress_len;
            self.changed = now;
        }
        now.saturating_sub(self.changed) >= self.limit
    }

    /// How long nothing has grown or worked.
    pub fn quiet(&self, now: Duration) -> Duration {
        now.saturating_sub(self.changed)
    }
}

#[derive(Debug, PartialEq)]
pub enum Ended {
    Done,
    Stalled(u64),
    TimedOut,
    Crashed(Crash),
}

pub struct Limits {
    pub poll: Duration,
    pub stall: Duration,
    pub max: Duration,
    /// Quiet time after which `check_crash` is asked (and then at most once more each quiet
    /// period of that length).
    pub crash: Duration,
}

/// The local command that prints the compiler processes' CPU ticks, one per line.
pub fn cpu_probe_script() -> String {
    format!("{CPU_PROBE}; exit 0")
}

/// The sum of the CPU ticks `cpu_probe_script` printed.
pub fn parse_cpu(text: &str) -> u64 {
    text.lines()
        .filter_map(|l| l.trim().parse::<u64>().ok())
        .sum()
}

/// One look at the job's logs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Observation {
    /// The transcript's length, 0 while it is not there.
    pub len: u64,
    pub ended: bool,
    pub busy: u64,
    /// The job's own progress log (`import.log`) length, 0 without one.
    pub progress_len: u64,
    /// Its last nonempty line, when it has one.
    pub progress_line: Option<String>,
}

/// One file read by the guest probe: bytes (with ReadWrite sharing, as `Get-Content` did, since
/// the transcript holds the file open) as UTF-8, and as UTF-16 when they start with its mark.
/// The guest's PowerShell 5.1 has no `-Raw`, and `Get-Content` reads a file without a mark in
/// the ANSI code page (the English footer of `Stop-Transcript`, in a log with a Cyrillic path,
/// then fails to match).
fn guest_read(path: &str, bytes: &str, text: &str) -> String {
    format!(
        "$s=[IO.File]::Open({path},'Open','Read','ReadWrite'); $m=New-Object IO.MemoryStream; \
         try {{ $s.CopyTo($m) }} finally {{ $s.Dispose() }}; ${b}=$m.ToArray(); \
         ${t}=$(if (${b}.Length -ge 2 -and ${b}[0] -eq 0xFF -and ${b}[1] -eq 0xFE) \
             {{ [Text.Encoding]::Unicode.GetString(${b}) }} \
             else {{ [Text.Encoding]::UTF8.GetString(${b}) }});",
        path = path,
        b = bytes,
        t = text,
    )
}

/// The guest command that prints `LENGTH FLAG CPU [PROGRESS_LENGTH LAST_LINE]`: FLAG is 1 when
/// `end_pattern` (a regex) matches a line of the transcript, the first length is `-` while the
/// transcript is not there, and with `progress_log` (the import's `import.log`) the second
/// length is its byte count (`-` while missing) and its last nonempty line is UTF-8 base64
/// (`-` while empty). The `(?m)` is what makes `^` and `$` the ends of a line, as they are on
/// this host. A read that fails stops the script before it prints (no `0 0` that would reset
/// the stall clock), and the files are let go of either way.
pub fn probe_script(
    log: &str,
    end_pattern: &str,
    progress_log: Option<&str>,
) -> Result<String, String> {
    let (log, pattern) = (super::guest::quote(log)?, super::guest::quote(end_pattern)?);
    let (progress_setup, progress_fields) = match progress_log {
        Some(path) => {
            let path = super::guest::quote(path)?;
            let read = guest_read("$p", "pb", "pt");
            (
                format!(
                    "$p={path}; $pl='-'; $last='-'; \
                     if (Test-Path $p) {{ {read} \
                     $pl=$pb.Length; $pt=$pt.TrimEnd([char[]]\"`r`n\"); \
                     if ($pt.Length -gt 0) {{ $i=$pt.LastIndexOfAny([char[]]\"`r`n\"); \
                     $line=$(if ($i -ge 0) {{ $pt.Substring($i+1) }} else {{ $pt }}); \
                     if ($line.Length -gt 0) {{ \
                     $last=[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($line)) \
                     }} }} }}; ",
                    path = path,
                    read = read,
                ),
                " $pl $last",
            )
        }
        None => (String::new(), ""),
    };
    let read = guest_read("$f", "b", "t");
    Ok(format!(
        "$ErrorActionPreference='Stop'; $f={log}; {progress_setup}\
         $cpu=0L; {CPU_PROBE} | ForEach-Object {{ $cpu += $_ }}; \
         if (Test-Path $f) {{ {read} \
         $n=$b.Length; $e=[int]($t -match ('(?m)' + {pattern})) \
         }} else {{ $n='-'; $e=0 }}; \
         \"$n $e $cpu{progress_fields}\"; exit 0",
        log = log,
        progress_setup = progress_setup,
        read = read,
        pattern = pattern,
        progress_fields = progress_fields,
    ))
}

pub fn parse_probe(text: &str) -> Result<Observation, String> {
    let fields = text.split_whitespace().collect::<Vec<_>>();
    let bad = || format!("probe answered {text:?}");
    if fields.len() < 2 || fields.len() == 4 || fields.len() > 5 {
        return Err(bad());
    }
    let busy = match fields.get(2) {
        Some(c) => c.parse().map_err(|_| bad())?,
        None => 0,
    };
    let len = match fields[0] {
        "-" => 0,
        l => l.parse().map_err(|_| bad())?,
    };
    let (progress_len, progress_line) = match fields.get(3) {
        Some(pl) => {
            let progress_len = match *pl {
                "-" => 0,
                l => l.parse().map_err(|_| bad())?,
            };
            let progress_line = match fields[4] {
                "-" => None,
                line => {
                    let bytes = super::guest::base64_decode(line).map_err(|_| bad())?;
                    Some(String::from_utf8_lossy(&bytes).into_owned())
                }
            };
            (progress_len, progress_line)
        }
        None => (0, None),
    };
    Ok(Observation {
        len,
        ended: fields[1] == "1",
        busy,
        progress_len,
        progress_line,
    })
}

pub fn wait(
    guest: &dyn Guest,
    probe: &str,
    limits: &Limits,
    watch_progress: bool,
    progress: impl FnMut(u64, Option<&str>),
    check_crash: impl FnMut() -> Option<Crash>,
) -> Result<Ended, String> {
    let mut last = Observation::default();
    wait_with(
        || {
            let out = guest.exec(probe, Duration::from_secs(60))?;
            // the agent answered but PowerShell printed nothing (seen once in a smoke test, a
            // minute in): no news of the log, so a probe that keeps doing so ends as a stall
            let seen = parse_probe(&out.out).unwrap_or_else(|_| Observation {
                ended: false,
                busy: 0,
                ..last.clone()
            });
            last = seen.clone();
            Ok(seen)
        },
        limits,
        watch_progress,
        progress,
        check_crash,
    )
}

/// The wait over any way of looking at the logs. With `watch_progress`, progress is called only
/// when the progress log's last line changed, with that line; without it, every look gives the
/// transcript byte count.
pub fn wait_with(
    mut probe: impl FnMut() -> Result<Observation, String>,
    limits: &Limits,
    watch_progress: bool,
    mut progress: impl FnMut(u64, Option<&str>),
    mut check_crash: impl FnMut() -> Option<Crash>,
) -> Result<Ended, String> {
    let (start, mut stall) = (Instant::now(), Stall::new(limits.stall));
    let mut last_line: Option<String> = None;
    let mut checked: Option<Duration> = None;
    loop {
        let seen = probe()?;
        if seen.ended {
            return Ok(Ended::Done);
        }
        if watch_progress {
            if seen.progress_line != last_line {
                if let Some(line) = seen.progress_line.as_deref() {
                    progress(seen.len, Some(line));
                }
                last_line = seen.progress_line.clone();
            }
        } else {
            progress(seen.len, None);
        }
        let now = start.elapsed();
        let stalled = stall.observe(now, seen.len, seen.progress_len, seen.busy);
        let quiet = stall.quiet(now);
        if quiet < limits.crash {
            checked = None;
        } else if checked.is_none_or(|t| now.saturating_sub(t) >= limits.crash) {
            checked = Some(now);
            if let Some(crash) = check_crash() {
                return Ok(Ended::Crashed(crash));
            }
        }
        if stalled {
            return Ok(Ended::Stalled(seen.len));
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
        assert!(!s.observe(t(0), 0, 0, 0));
        assert!(!s.observe(t(30), 10, 0, 0));
        assert!(!s.observe(t(80), 10, 0, 0));
        assert!(s.observe(t(90), 10, 0, 0));
        assert!(!s.observe(t(100), 11, 0, 0));
        // Growth of the job's own progress log is life too.
        let mut s = Stall::new(t(60));
        assert!(!s.observe(t(0), 0, 0, 0));
        assert!(!s.observe(t(30), 0, 10, 0));
        assert!(!s.observe(t(80), 0, 10, 0));
        assert!(!s.observe(t(90), 0, 20, 0));
        assert!(s.observe(t(151), 0, 20, 0));
    }

    #[test]
    fn a_working_compiler_resets_the_stall_and_a_dialog_does_not() {
        let t = Duration::from_secs;
        // 5 s of CPU over 30 s: the compiler is working, the log may stand still
        let mut s = Stall::new(t(60));
        assert!(!s.observe(t(0), 0, 0, 0));
        assert!(!s.observe(t(30), 10, 0, 0));
        assert!(!s.observe(t(80), 10, 0, 50_000_000));
        // 50 s more with only 0.5 s of CPU (1% of the time, under a fifth): a dialog waits
        assert!(!s.observe(t(130), 10, 0, 55_000_000));
        assert!(s.observe(t(141), 10, 0, 55_000_000));
        // idle CPU never counts as work, however long the dialog is open
        let mut s = Stall::new(t(60));
        assert!(!s.observe(t(0), 10, 0, 1_000_000));
        assert!(!s.observe(t(30), 10, 0, 1_100_000));
        assert!(s.observe(t(61), 10, 0, 1_200_000));
    }

    #[test]
    fn probe_lines() {
        assert_eq!(
            parse_probe("- 0\r\n").unwrap(),
            Observation {
                len: 0,
                ended: false,
                busy: 0,
                progress_len: 0,
                progress_line: None,
            }
        );
        assert_eq!(
            parse_probe("120 1").unwrap(),
            Observation {
                len: 120,
                ended: true,
                ..Observation::default()
            }
        );
        let line = super::super::guest::base64_encode("12:00:00 block FC1".as_bytes());
        assert_eq!(
            parse_probe(&format!("120 0 5000 52 {line}\r\n")).unwrap(),
            Observation {
                len: 120,
                ended: false,
                busy: 5000,
                progress_len: 52,
                progress_line: Some("12:00:00 block FC1".into()),
            }
        );
        assert_eq!(
            parse_probe("- 0 5 - -").unwrap(),
            Observation {
                len: 0,
                ended: false,
                busy: 5,
                progress_len: 0,
                progress_line: None,
            }
        );
        assert!(parse_probe("oops").is_err());
        assert!(parse_probe("1 0 0 4 !!!").is_err());
        assert_eq!(parse_cpu("10\r\n20\r\n"), 30);
        let s = probe_script(r"C:\a\it's.txt", "transcript end", None).unwrap();
        assert!(s.contains(r"'C:\a\it''s.txt'") && s.contains("'transcript end'"));
        assert!(
            s.contains("TotalProcessorTime") && s.contains("$cpu"),
            "{s}"
        );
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
        let s = probe_script(
            r"C:\w\imp\m.txt",
            "sclb-import-done",
            Some(r"C:\w\imp\m'bld\00000001\import.log"),
        )
        .unwrap();
        assert!(
            s.contains(r"$f='C:\w\imp\m.txt'")
                && s.contains(r"$p='C:\w\imp\m''bld\00000001\import.log'")
                && s.contains("LastIndexOfAny")
                && s.contains("ToBase64String")
                && s.contains("$pl $last"),
            "{s}"
        );
    }

    #[test]
    fn wait_ends_done_stalled_or_failed() {
        let fast = Limits {
            poll: Duration::from_millis(1),
            stall: Duration::from_millis(30),
            max: Duration::from_secs(5),
            crash: Duration::from_secs(60),
        };
        let g = scripted(vec![ok("- 0 0"), ok("10 0 0"), ok("20 1 0")]);
        let mut seen = vec![];
        assert_eq!(
            wait(&g, "p", &fast, false, |l, _| seen.push(l), || None).unwrap(),
            Ended::Done
        );
        assert_eq!(seen, [0, 10]);
        let g = scripted(std::iter::repeat_with(|| ok("10 0 0")).take(2000).collect());
        assert_eq!(
            wait(&g, "p", &fast, false, |_, _| {}, || None).unwrap(),
            Ended::Stalled(10)
        );
        let g = scripted(vec![ok("10 0 0"), ok(""), ok("12 0 0"), ok("12 1 0")]);
        let mut seen = vec![];
        assert_eq!(
            wait(&g, "p", &fast, false, |l, _| seen.push(l), || None).unwrap(),
            Ended::Done
        );
        assert_eq!(seen, [10, 10, 12]);
        let g = scripted(std::iter::repeat_with(|| ok("")).take(2000).collect());
        assert_eq!(
            wait(&g, "p", &fast, false, |_, _| {}, || None).unwrap(),
            Ended::Stalled(0)
        );
        let g = scripted(vec![Err("agent down".into())]);
        assert!(wait(&g, "p", &fast, false, |_, _| {}, || None).is_err());
    }

    #[test]
    fn a_quiet_log_with_a_runtime_library_box_ends_crashed() {
        let fast = Limits {
            poll: Duration::from_millis(1),
            stall: Duration::from_secs(5),
            max: Duration::from_secs(5),
            crash: Duration::from_millis(20),
        };
        let probe = scripted(std::iter::repeat_with(|| ok("10 0 0")).take(2000).collect());
        let box_guest = scripted(vec![ok(
            "s7com32 [4242] [#32770]: Microsoft Visual C++ Runtime Library | Runtime Error! Program: C:\\S7\\s7com32.exe abnormal program termination",
        )]);
        let ended = wait(
            &probe,
            "p",
            &fast,
            false,
            |_, _| {},
            || {
                let out = box_guest.exec("crash list", Duration::from_secs(5)).ok()?;
                super::super::dialogs::crash_dialog(&out.out)
            },
        )
        .unwrap();
        let Ended::Crashed(crash) = ended else {
            panic!("expected a crash, got {ended:?}");
        };
        assert_eq!((crash.process.as_str(), crash.pid), ("s7com32", 4242));
        assert!(crash.title.contains("Microsoft Visual C++ Runtime Library"));
        assert!(crash.body.contains("abnormal program termination"));
        assert_eq!(box_guest.seen.borrow().len(), 1);
    }

    #[test]
    fn a_quiet_log_with_werfault_naming_the_helper_ends_crashed() {
        let fast = Limits {
            poll: Duration::from_millis(1),
            stall: Duration::from_secs(5),
            max: Duration::from_secs(5),
            crash: Duration::from_millis(20),
        };
        let probe = scripted(std::iter::repeat_with(|| ok("10 0 0")).take(2000).collect());
        let fault_guest = scripted(vec![ok(
            "WerFault [900] [#32770]: Microsoft Windows | s7com32.exe is not responding",
        )]);
        let ended = wait(
            &probe,
            "p",
            &fast,
            false,
            |_, _| {},
            || {
                let out = fault_guest
                    .exec("crash list", Duration::from_secs(5))
                    .ok()?;
                super::super::dialogs::crash_dialog(&out.out)
            },
        )
        .unwrap();
        let Ended::Crashed(crash) = ended else {
            panic!("expected a crash, got {ended:?}");
        };
        assert_eq!((crash.process.as_str(), crash.pid), ("WerFault", 900));
    }

    #[test]
    fn a_quiet_log_without_a_crash_box_waits_for_the_stall_limit() {
        let fast = Limits {
            poll: Duration::from_millis(1),
            stall: Duration::from_millis(80),
            max: Duration::from_secs(5),
            crash: Duration::from_millis(20),
        };
        let probe = scripted(std::iter::repeat_with(|| ok("10 0 0")).take(2000).collect());
        // a STEP 7 dialog of another kind is no crash: the job waits for the stall limit
        let other = scripted(
            std::iter::repeat_with(|| {
                ok("s7kafapx [77] [#32770]: Automation License Management - STEP 7 | x")
            })
            .take(2000)
            .collect(),
        );
        let ended = wait(
            &probe,
            "p",
            &fast,
            false,
            |_, _| {},
            || {
                let out = other.exec("crash list", Duration::from_secs(5)).ok()?;
                super::super::dialogs::crash_dialog(&out.out)
            },
        )
        .unwrap();
        assert_eq!(ended, Ended::Stalled(10));
        assert!(!other.seen.borrow().is_empty());
    }

    #[test]
    fn a_growing_log_is_never_asked_for_a_crash_box() {
        let fast = Limits {
            poll: Duration::from_millis(2),
            stall: Duration::from_secs(5),
            max: Duration::from_secs(5),
            crash: Duration::from_millis(20),
        };
        let growing = (1..=100u64)
            .map(|n| {
                let done = u8::from(n == 100);
                ok(&format!("{n} {done} 0"))
            })
            .collect();
        let probe = scripted(growing);
        let mut asked = 0;
        let ended = wait(
            &probe,
            "p",
            &fast,
            false,
            |_, _| {},
            || {
                asked += 1;
                None
            },
        )
        .unwrap();
        assert_eq!(ended, Ended::Done);
        assert_eq!(asked, 0);
    }

    #[test]
    fn progress_shows_only_a_changed_last_line_or_keeps_the_job_alive() {
        let fast = Limits {
            poll: Duration::from_millis(1),
            stall: Duration::from_millis(30),
            max: Duration::from_secs(5),
            crash: Duration::from_secs(60),
        };
        let line = |text: &str| super::super::guest::base64_encode(text.as_bytes());
        let one = line("12:00:00 block FC1");
        let two = line("12:00:01 block FC2");
        let out = |len, plen, line: &str, done| ok(&format!("{len} {done} 0 {plen} {line}\r\n"));
        let g = scripted(vec![
            out(10, 10, &one, 0),
            out(20, 10, &one, 0),
            out(30, 20, &two, 0),
            out(35, 20, &two, 1),
        ]);
        let mut seen = vec![];
        assert_eq!(
            wait(
                &g,
                "p",
                &fast,
                true,
                |len, line| seen.push((len, line.map(str::to_owned))),
                || None
            )
            .unwrap(),
            Ended::Done
        );
        assert_eq!(
            seen,
            [
                (10, Some("12:00:00 block FC1".to_owned())),
                (30, Some("12:00:01 block FC2".to_owned())),
            ]
        );
    }
}
