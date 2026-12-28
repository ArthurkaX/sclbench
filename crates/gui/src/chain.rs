//! The Chain panel of the Pipeline view: the six steps of `sclbench chain
//! run` with their state, and the button that starts it.
//!
//! The chain runs as a child process, `sclbench chain run`, not through the
//! library entry point: `chain::run` reports nothing until it ends, writes to
//! the process's stdout and cannot be stopped, while a child can be killed
//! and leaves its progress where any other `chain run` leaves it, in
//! `WORK/chain.json` and the ledger. The panel reads those once a second, so
//! a chain started from a terminal shows the same way.

use crate::process::{GRACE, terminate};
use gpui_kit::component::input::InputState;
use gpui_kit::*;
use sclbench_cli::project::chain::{
    Step,
    status::{Active, StepRow, own_state, read_state, step_rows},
};
use sclbench_db::{Run, Store};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{Arc, Mutex};

pub struct ChainPanel {
    pub(crate) work: Entity<InputState>,
    pub(crate) guest: Entity<InputState>,
    pub(crate) template: Entity<InputState>,
    pub(crate) iface: Entity<InputState>,
    pub(crate) proposed: bool,
    pub(crate) from: Option<Step>,
    pub(crate) only: Option<Step>,
    pub(crate) rows: Vec<StepRow>,
    /// The process of the chain this window started.
    pub(crate) child: Option<Arc<Mutex<Child>>>,
    /// The steps that run asked for, kept after it for the steps it skipped.
    pub(crate) plan: Option<Vec<Step>>,
    pub(crate) since: i64,
    /// When this window started the chain going on (its bar's time).
    pub(crate) started: Option<std::time::Instant>,
    pub(crate) message: Option<String>,
    /// The reading in flight, and the watch over the process: a task dropped
    /// is a task cancelled, so each has its own place.
    pub(crate) task: Option<Task<()>>,
    pub(crate) watch: Option<Task<()>>,
    /// What the last run of this window was asked, for running it again.
    pub(crate) last: Option<Ask>,
    /// The last run stopped because STEP 7 or PLCSIM runs on this PC: the
    /// refusal's own words, kept until the chain runs again.
    pub(crate) refused: Option<String>,
    /// Stopping STEP 7 was offered once: the click that follows confirms.
    pub(crate) kill_confirm: bool,
    pub(crate) _subscriptions: Vec<Subscription>,
}

impl Drop for ChainPanel {
    /// The process may end right after this, taking any thread with it: the
    /// SIGKILL has to be sent, and the child reaped, before `drop` returns.
    fn drop(&mut self) {
        if let Some(child) = &self.child {
            terminate(child, GRACE);
        }
    }
}

/// A chain going on as its bar shows it: `Step 3 of 6 · verify · 4 min 10 s`, and the share of
/// its steps ended (0–100). Each step is a process of its own that says no count: the bar counts
/// the steps ended.
pub fn progress_words(rows: &[StepRow], secs: u64) -> (String, f32) {
    use sclbench_cli::project::chain::status::StepState;
    let planned: Vec<&StepRow> = rows
        .iter()
        .filter(|r| r.state != StepState::Skipped)
        .collect();
    let of = planned.len().max(1);
    let ended = (planned.iter())
        .filter(|r| !matches!(r.state, StepState::NotRun | StepState::Running))
        .count();
    let now = (planned.iter()).find(|r| r.state == StepState::Running);
    let took = crate::sys::text::elapsed(secs);
    let words = match now {
        Some(r) => format!(
            "Step {} of {of} · {} · {took}",
            (ended + 1).min(of),
            r.step.code()
        ),
        None => format!("Starting the chain · {took}"),
    };
    (words, ended as f32 * 100.0 / of as f32)
}

/// The step after `step` in the choosers' cycle: none, build ... compare, none.
pub fn next_step(step: Option<Step>) -> Option<Step> {
    match step {
        None => Some(Step::ALL[0]),
        Some(step) => Step::ALL.get(step as usize + 1).copied(),
    }
}

/// What the user asked for in the panel.
#[derive(Clone)]
pub(crate) struct Ask {
    pub(crate) store: PathBuf,
    pub(crate) work: Option<PathBuf>,
    pub(crate) proposed: bool,
    pub(crate) guest: String,
    pub(crate) template: String,
    pub(crate) iface: String,
    pub(crate) from: Option<Step>,
    pub(crate) only: Option<Step>,
    /// `--kill-step7`: the VM steps stop the STEP 7 helpers and PLCSIM that
    /// run on this PC instead of refusing. Never given unless the user asks:
    /// what they hold unsaved is lost.
    pub(crate) kill_step7: bool,
}

impl Ask {
    pub(crate) fn args(&self) -> Vec<String> {
        let mut args = vec![
            "chain".into(),
            "run".into(),
            self.store.display().to_string(),
        ];
        if let Some(work) = &self.work {
            args.extend(["--work".into(), work.display().to_string()]);
        }
        if self.proposed {
            args.push("--proposed".into());
        }
        let options = [
            ("--original-guest", &self.guest),
            ("--template", &self.template),
            ("--iface", &self.iface),
        ];
        for (flag, value) in options {
            if !value.is_empty() {
                args.extend([flag.into(), value.clone()]);
            }
        }
        for (flag, step) in [("--from", self.from), ("--only", self.only)] {
            if let Some(step) = step {
                args.extend([flag.into(), step.code().into()]);
            }
        }
        if self.kill_step7 {
            args.push("--kill-step7".into());
        }
        args
    }
}

/// The refusal of a VM step in the local mode, as the chain's log holds it
/// (the words `vm::hygiene::running_refusal` prints), or `None`.
pub(crate) fn refusal_text(log: &str) -> Option<String> {
    const MARK: &str = "STEP 7 or PLCSIM is running on this PC";
    const HINT: &str = "--kill-step7";
    let mut lines = log.lines().skip_while(|l| !l.contains(MARK));
    if !lines.next()?.contains(MARK) {
        return None;
    }
    // its own lines: what runs, then the way out
    let mut text = vec![MARK.to_owned()];
    for line in lines.take(MAX_REFUSAL_LINES) {
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        text.push(line.to_owned());
        if line.contains(HINT) {
            return Some(text.join("\n"));
        }
    }
    None
}

/// Lines of a refusal kept at most, so a log that never says how to go on
/// does not paste itself into the card.
const MAX_REFUSAL_LINES: usize = 40;

pub(crate) fn newest_run(runs: &[Run]) -> i64 {
    runs.iter().map(|r| r.id).max().unwrap_or(0)
}

pub(crate) fn read_runs(store: &Path) -> Vec<Run> {
    Store::open(store)
        .and_then(|s| s.runs())
        .unwrap_or_default()
}

/// The panel's rows from disk: `chain.json` of `work` and the ledger.
pub(crate) fn read_rows(
    store: &Path,
    work: &Path,
    active: Active<'_>,
) -> Result<Vec<StepRow>, String> {
    let state = own_state(read_state(work)?, store)?;
    Ok(step_rows(state.as_ref(), &read_runs(store), active))
}

/// What the finished process says: its exit code and the last line it wrote.
pub(crate) fn finished(status: Option<std::process::ExitStatus>, log: &str) -> String {
    let last = log
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("");
    match status {
        Some(s) if s.success() => format!("Chain finished. {last}"),
        Some(s) => format!("Chain ended ({s}). {last}"),
        None => "Chain process lost.".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    // not a glob: gpui's own `test` would shadow the attribute
    #[cfg(unix)]
    use super::terminate;
    use super::{Ask, Step, next_step, progress_words};
    use sclbench_cli::project::chain::status::{StepRow, StepState};

    #[test]
    fn a_chain_going_on_by_its_steps() {
        let row = |step, state| StepRow {
            step,
            state,
            run: None,
            seconds: None,
            summary: String::new(),
        };
        let mut rows = vec![
            row(Step::Build, StepState::Ok),
            row(Step::Import, StepState::Ok),
            row(Step::Verify, StepState::Running),
            row(Step::Compare, StepState::NotRun),
        ];
        let (words, share) = progress_words(&rows, 250);
        assert_eq!(words, "Step 3 of 4 · verify · 4 min 10 s");
        assert_eq!(share, 50.0);
        // a step outside the plan does not count; before the first row runs, the chain starts
        rows[3].state = StepState::Skipped;
        rows[2].state = StepState::NotRun;
        let (words, share) = progress_words(&rows, 3);
        assert_eq!(words, "Starting the chain · 3 s");
        assert!((share - 66.6).abs() < 0.1, "{share}");
    }
    #[cfg(unix)]
    use std::os::unix::process::CommandExt as _;
    #[cfg(unix)]
    use std::process::Command;
    #[cfg(unix)]
    use std::sync::Mutex;
    #[cfg(unix)]
    use std::time::{Duration, Instant};

    #[test]
    fn the_chooser_goes_round_the_six_steps() {
        let mut step = None;
        let mut seen = Vec::new();
        for _ in 0..7 {
            step = next_step(step);
            seen.push(step.map_or("-", Step::code));
        }
        assert_eq!(
            seen,
            [
                "build",
                "import",
                "verify",
                "smoke-orig",
                "smoke-new",
                "compare",
                "-"
            ]
        );
    }

    #[test]
    fn the_command_line_carries_what_was_asked() {
        let ask = Ask {
            store: "/p/a.sclb".into(),
            work: Some("/p/chain".into()),
            proposed: true,
            guest: "C:\\orig".into(),
            template: String::new(),
            iface: "1".into(),
            from: None,
            only: Some(Step::Build),
            kill_step7: false,
        };
        let want = "chain run /p/a.sclb --work /p/chain --proposed --original-guest C:\\orig \
                    --iface 1 --only build";
        assert_eq!(ask.args().join(" "), want);
        // the kill is never given unless it was asked for
        assert!(!ask.args().iter().any(|a| a == "--kill-step7"));
        let again = Ask {
            kill_step7: true,
            ..ask
        };
        assert_eq!(
            again.args().last().map(String::as_str),
            Some("--kill-step7")
        );
    }

    #[test]
    fn the_running_refusal_is_read_from_the_log() {
        let log = "build\tok\trun 7\t3 s\twritten\n\
                   STEP 7 or PLCSIM is running on this PC:\n  \
                   s7sclapx [12]\n  s7wsvapx [34]\n\
                   Close SIMATIC Manager and the SCL editor, or pass --kill-step7 (a job stops \
                   them, and with them any change not saved)\n";
        let refusal = super::refusal_text(log).expect("the refusal");
        assert!(
            refusal.starts_with("STEP 7 or PLCSIM is running on this PC"),
            "{refusal}"
        );
        assert!(refusal.contains("s7sclapx [12]"), "{refusal}");
        assert!(
            refusal.ends_with("them, and with them any change not saved)"),
            "{refusal}"
        );
        // another failure is not that refusal
        let other = "import\tfailed\trun 8\t1 s\tschtasks /Run a failed\n";
        assert_eq!(super::refusal_text(other), None);
        // the marker without the way out is not the refusal either
        assert_eq!(
            super::refusal_text("STEP 7 or PLCSIM is running on this PC:\n"),
            None
        );
    }

    #[cfg(unix)]
    fn group_child(script: &str) -> Mutex<std::process::Child> {
        Mutex::new(
            Command::new("sh")
                .args(["-c", script])
                .process_group(0)
                .spawn()
                .expect("sh"),
        )
    }

    #[cfg(unix)]
    #[test]
    fn a_child_deaf_to_sigterm_is_killed_before_terminate_returns() {
        // the shell ignores TERM and publishes its readiness only after the trap is in place
        let dir = std::env::temp_dir().join(format!("sclbench-chain-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let ready = dir.join("ready");
        let _ = std::fs::remove_file(&ready);
        let script = format!(
            "trap '' TERM; : > '{}'; while :; do sleep 1; done",
            ready.display()
        );
        let child = group_child(&script);
        let since = Instant::now();
        while !ready.exists() {
            assert!(
                since.elapsed() < Duration::from_secs(5),
                "the shell did not install its trap"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let start = Instant::now();
        terminate(&child, Duration::from_millis(300));
        assert!(start.elapsed() < Duration::from_secs(5));
        let status = child.lock().expect("lock").try_wait().expect("wait");
        assert!(status.is_some(), "child still running");
        std::fs::remove_dir_all(&dir).expect("clean");
    }

    #[cfg(unix)]
    #[test]
    fn an_ended_child_is_not_signalled_or_waited_for() {
        let child = group_child("exit 0");
        child.lock().expect("lock").wait().expect("wait");
        let start = Instant::now();
        terminate(&child, Duration::from_secs(5));
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
