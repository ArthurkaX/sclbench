//! One `sclbench` command the guide runs: creating the project file, an IO
//! list, the build, the report. It runs as the chain and the naming run do,
//! in a process group of its own with its output in a log, so that Cancel
//! and closing the window stop it and whatever it started.

use crate::guide::JobKind;
use crate::process::{Exit, GRACE, kill, poll, spawn_logged, terminate};
use gpui_kit::{Context, Task, Window};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The log file's name for `kind`.
fn tag(kind: JobKind) -> &'static str {
    match kind {
        JobKind::Import => "import",
        JobKind::Io => "io",
        JobKind::Symbols => "symbols",
        JobKind::Panel => "panel",
        JobKind::PanelNames => "panel-names",
        JobKind::Template => "template",
        JobKind::Docs => "docs",
        JobKind::Build => "build",
        JobKind::Report => "report",
        JobKind::Export => "export",
        JobKind::OfflineImport => "offline-import",
        JobKind::MergeBuild => "merge-build",
    }
}

/// How a command ended.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ended {
    pub kind: JobKind,
    pub ok: bool,
    pub cancelled: bool,
    /// Its whole output, stdout and stderr together.
    pub output: String,
    /// What went wrong when the process itself failed (no exit code read).
    pub broken: Option<String>,
}

impl Ended {
    /// The last `n` lines with text, each whole: the CLI's error lines put the
    /// way out (an option to give) at their end, which a cut line would lose.
    pub fn last_lines(&self, n: usize) -> String {
        const LONGEST: usize = 2000;
        let mut lines: Vec<&str> = self
            .output
            .lines()
            .rev()
            .filter(|l| !l.trim().is_empty())
            .take(n)
            .map(|l| match l.char_indices().nth(LONGEST) {
                Some((at, _)) => &l[..at],
                None => l,
            })
            .collect();
        lines.reverse();
        lines.join("\n")
    }
}

pub struct Job {
    pub kind: JobKind,
    pub started: Instant,
    child: Arc<Mutex<Child>>,
    log: PathBuf,
    cancelled: bool,
}

impl Job {
    /// Starts `bin args`.
    pub fn start(kind: JobKind, bin: &Path, args: &[String]) -> std::io::Result<Job> {
        Job::start_logged(kind, bin, args, log_path(kind))
    }

    fn start_logged(
        kind: JobKind,
        bin: &Path,
        args: &[String],
        log: PathBuf,
    ) -> std::io::Result<Job> {
        let child = spawn_logged(bin, args, &log, false)?;
        Ok(Job {
            kind,
            started: Instant::now(),
            child: Arc::new(Mutex::new(child)),
            log,
            cancelled: false,
        })
    }

    /// The command's state: `None` while it runs.
    pub fn ended(&self) -> Option<Ended> {
        let (exit, output) = poll(Some(&self.child), &self.log);
        let (ok, broken) = match exit {
            Exit::Running => return None,
            Exit::Done(status) => (status.success(), None),
            Exit::Broken(why) => (false, Some(why)),
        };
        Some(Ended {
            kind: self.kind,
            ok: ok && !self.cancelled,
            cancelled: self.cancelled,
            output,
            broken,
        })
    }

    /// How the command ended, once its watch saw it end; a command whose
    /// state cannot be read counts as failed. The job is dropped.
    pub fn end(self) -> Ended {
        self.ended().unwrap_or_else(|| Ended {
            kind: self.kind,
            ok: false,
            cancelled: false,
            output: std::fs::read_to_string(&self.log).unwrap_or_default(),
            broken: Some("its state was lost".into()),
        })
    }

    /// Stops the command's group without blocking the window.
    pub fn cancel(&mut self) {
        self.cancelled = true;
        kill(&self.child);
    }

    /// A handle the watch polls from the background executor.
    pub fn watch(&self) -> Watch {
        Watch {
            child: Arc::clone(&self.child),
        }
    }
}

/// Whether the command still runs, read off the window's thread.
pub struct Watch {
    child: Arc<Mutex<Child>>,
}

impl Watch {
    pub fn running(&self) -> bool {
        self.child
            .lock()
            .is_ok_and(|mut c| matches!(c.try_wait(), Ok(None)))
    }

    /// Looks at the command once a second: while it runs the view is drawn
    /// again (the elapsed time it shows moves on), once it has ended `ended`
    /// runs. The task stops with the view.
    pub fn follow<V: 'static>(
        self,
        window: &mut Window,
        cx: &mut Context<V>,
        ended: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let running = self.running();
                let alive = this.update_in(cx, |this, window, cx| match running {
                    true => cx.notify(),
                    false => ended(this, window, cx),
                });
                if !running || alive.is_err() {
                    return;
                }
            }
        })
    }
}

impl Drop for Job {
    /// A window closed while the command runs leaves nothing behind.
    fn drop(&mut self) {
        terminate(&self.child, GRACE);
    }
}

/// `<cache dir>/gui/KIND-PID.log`: one per window and kind, so
/// two windows do not write into one log.
fn log_path(kind: JobKind) -> PathBuf {
    let cache =
        crate::platform::cache_dir().unwrap_or_else(|| std::env::temp_dir().join("sclbench"));
    cache
        .join("gui")
        .join(format!("{}-{}.log", tag(kind), std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_lines_keep_whole_lines_with_text() {
        let long = format!("{} --force", "x".repeat(300));
        let end = Ended {
            kind: JobKind::Io,
            ok: false,
            cancelled: false,
            output: format!("one\n\ntwo\n{long}\n\n"),
            broken: None,
        };
        assert_eq!(end.last_lines(2), format!("two\n{long}"));
        assert_eq!(end.last_lines(9), format!("one\ntwo\n{long}"));
    }

    #[cfg(unix)]
    fn wait(job: &Job) -> Ended {
        let since = Instant::now();
        loop {
            if let Some(end) = job.ended() {
                return end;
            }
            assert!(since.elapsed() < Duration::from_secs(10), "job hangs");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_command_ends_with_its_output_and_cancel_stops_it() {
        let dir = std::env::temp_dir().join(format!("sclbench-guide-job-{}", std::process::id()));
        let sh = Path::new("/bin/sh");
        let args = |s: &str| vec!["-c".to_owned(), s.to_owned()];
        let start = |kind, script: &str| {
            Job::start_logged(kind, sh, &args(script), dir.join("job.log")).unwrap()
        };
        let job = start(JobKind::Build, "echo written; echo warn >&2");
        let end = wait(&job);
        assert!(end.ok && !end.cancelled, "{end:?}");
        assert!(end.output.contains("written") && end.output.contains("warn"));
        drop(job);
        let job = start(JobKind::Io, "echo no header >&2; exit 3");
        let end = wait(&job);
        assert!(!end.ok && end.output.contains("no header"));
        drop(job);
        let mut job = start(JobKind::Report, "sleep 30");
        assert!(job.ended().is_none() && job.watch().running());
        job.cancel();
        let end = wait(&job);
        assert!(end.cancelled && !end.ok);
        assert!(job.started.elapsed() < Duration::from_secs(10));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// `docs add` exits 1 when a file is refused, but its reply on stdout is
    /// still the card's report: the guide reads it from a failed command.
    #[cfg(unix)]
    #[test]
    fn a_refusing_docs_add_still_reports_its_lines() {
        let dir = std::env::temp_dir().join(format!("sclbench-guide-docs-{}", std::process::id()));
        let reply = r#"{"added":1,"replaced":0,"already":0,"refused":1,"lines":[{"file":"a.txt","name":"a.txt","action":"kept","detail":"","bytes":3,"encoding":"UTF-8","lines":1},{"file":"b.pdf","name":"b.pdf","action":"refused","detail":"PDF: copy the text out of it","bytes":0,"encoding":"","lines":0}]}"#;
        let script = format!("echo '{reply}'; exit 1");
        let args = vec!["-c".to_owned(), script];
        let job = Job::start_logged(
            JobKind::Docs,
            Path::new("/bin/sh"),
            &args,
            dir.join("d.log"),
        )
        .unwrap();
        let end = wait(&job);
        assert!(!end.ok);
        let report = crate::guide::docs::parse_add(&end.output).unwrap();
        assert_eq!(report.lines.len(), 2);
        assert!(report.lines[1].refused && !report.lines[0].refused);
        assert_eq!(report.summary, "1 kept, 1 refused");
        let _ = std::fs::remove_dir_all(dir);
    }
}
