//! What a chain shows from outside, for the GUI: the state of each of the six
//! steps, from `WORK/chain.json` (what the chain recorded) and the ledger (the
//! run's own verdict and summary), while a chain runs and after it.

use super::work::{State, Work};
use super::{Options, Step, plan};
use sclbench_db::{Run, Verdict};
use std::path::{Path, PathBuf};

/// Where a step stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    NotRun,
    Running,
    Ok,
    Differs,
    Failed,
    /// Outside the plan of the chain that ran or runs, and without a run.
    Skipped,
}

impl StepState {
    pub fn label(self) -> &'static str {
        match self {
            StepState::NotRun => "Not run",
            StepState::Running => "Running",
            StepState::Ok => "OK",
            StepState::Differs => "Differs",
            StepState::Failed => "Failed",
            StepState::Skipped => "Skipped",
        }
    }
}

/// A line of the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepRow {
    pub step: Step,
    pub state: StepState,
    pub run: Option<i64>,
    pub seconds: Option<u64>,
    pub summary: String,
}

/// What the panel knows of the chain being run from it.
#[derive(Clone, Copy, Default)]
pub struct Active<'a> {
    /// The steps the run was asked for; `None` when this panel started none.
    pub plan: Option<&'a [Step]>,
    /// A process is running them now.
    pub running: bool,
    /// The newest run id of the ledger before it started: a recorded step of
    /// the plan with a run up to that id is the old chain's, not yet redone.
    pub since: i64,
}

/// The default work folder of `store`, where `chain run` keeps `chain.json`.
pub fn default_work(store: &Path) -> PathBuf {
    Work::beside(store).dir().to_owned()
}

/// `chain.json` of `work`; `None` when there is none.
pub fn read_state(work: &Path) -> Result<Option<State>, String> {
    Work::new(work.to_owned())
        .load()
        .map_err(|failure| failure.message())
}

/// `state` when it is the chain of `store`; the work folder may be shared with
/// another `.sclb`, whose steps must not show as this one's.
pub fn own_state(state: Option<State>, store: &Path) -> Result<Option<State>, String> {
    let same = |a: &Path, b: &Path| {
        a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
    };
    match state {
        Some(state) if !same(&state.store, store) => Err(format!(
            "this work folder holds the chain of {}: give another work folder",
            state.store.display()
        )),
        other => Ok(other),
    }
}

/// The steps a `--from` / `--only` pair runs.
pub fn plan_of(from: Option<Step>, only: Option<Step>) -> Vec<Step> {
    plan(&Options {
        from,
        only,
        ..Options::default()
    })
}

fn verdict_state(verdict: &str) -> StepState {
    match verdict {
        "ok" => StepState::Ok,
        "differs" => StepState::Differs,
        _ => StepState::Failed,
    }
}

fn ledger_state(verdict: Verdict) -> StepState {
    match verdict {
        Verdict::Ok => StepState::Ok,
        Verdict::Differs => StepState::Differs,
        Verdict::Failed => StepState::Failed,
    }
}

/// The six steps in order. A step's verdict and summary come from its run in
/// the ledger when the ledger has it (a run of this chain), else from
/// `chain.json`.
pub fn step_rows(state: Option<&State>, runs: &[Run], active: Active<'_>) -> Vec<StepRow> {
    let mut running_seen = false;
    Step::ALL
        .into_iter()
        .map(|step| {
            let recorded = state.and_then(|s| s.runs.get(&step)).filter(|r| {
                // also after the process ended: a run that failed or was
                // cancelled before it recorded the step leaves the old
                // chain's record, which is not this run's result
                !(active.plan.is_some_and(|p| p.contains(&step)) && r.run <= active.since)
            });
            let planned = active.plan.is_some_and(|p| p.contains(&step));
            let Some(rec) = recorded else {
                let state = match (planned, active.running) {
                    (true, true) if !running_seen => {
                        running_seen = true;
                        StepState::Running
                    }
                    (false, _) if active.plan.is_some() => StepState::Skipped,
                    _ => StepState::NotRun,
                };
                return StepRow {
                    step,
                    state,
                    run: None,
                    seconds: None,
                    summary: String::new(),
                };
            };
            let ledger = runs.iter().find(|r| r.id == rec.run).filter(|r| {
                let id = state.map(|s| s.chain.as_str()).unwrap_or_default();
                r.args
                    .starts_with(&format!("chain={id} step={}", step.code()))
            });
            StepRow {
                step,
                state: ledger
                    .map_or_else(|| verdict_state(&rec.verdict), |r| ledger_state(r.verdict)),
                run: Some(rec.run),
                seconds: Some(rec.seconds),
                summary: ledger.map_or_else(|| rec.summary.clone(), |r| r.summary.clone()),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_db::RunKind;

    /// chain.json as `Work::save` writes it, the example project's chain
    /// stopped after the import.
    const CHAIN_JSON: &str = r#"{
  "chain": "c9",
  "store": "/p/plant.sclb",
  "original_guest": "C:\\orig",
  "runs": {
    "build": {"run": 8, "verdict": "ok", "summary": "107 lifted", "seconds": 0},
    "import": {"run": 9, "verdict": "differs", "summary": "compiled 180, failed 1", "seconds": 211},
    "verify": {"run": 10, "verdict": "failed", "summary": "json says failed", "seconds": 1}
  },
  "outputs": {}
}"#;

    fn state() -> State {
        serde_json::from_str(CHAIN_JSON).expect("chain.json")
    }

    fn run(id: i64, args: &str, verdict: Verdict, summary: &str) -> Run {
        Run {
            id,
            at: String::new(),
            kind: RunKind::Verify,
            tool: "t".into(),
            args: args.into(),
            verdict,
            summary: summary.into(),
            note: String::new(),
        }
    }

    fn states(rows: &[StepRow]) -> Vec<StepState> {
        rows.iter().map(|r| r.state).collect()
    }

    #[test]
    fn no_chain_json_is_six_steps_not_run() {
        let rows = step_rows(None, &[], Active::default());
        assert_eq!(rows.len(), 6);
        assert!(states(&rows).iter().all(|s| *s == StepState::NotRun));
    }

    #[test]
    fn a_stopped_chain_shows_its_verdicts_and_the_rest_not_run() {
        let rows = step_rows(Some(&state()), &[], Active::default());
        use StepState::*;
        assert_eq!(states(&rows), [Ok, Differs, Failed, NotRun, NotRun, NotRun]);
        assert_eq!(rows[1].run, Some(9));
        assert_eq!(rows[1].seconds, Some(211));
        assert_eq!(rows[1].summary, "compiled 180, failed 1");
    }

    #[test]
    fn the_ledger_of_this_chain_wins_over_chain_json() {
        let runs = [
            run(10, "chain=c9 step=verify x", Verdict::Ok, "ledger says ok"),
            run(9, "chain=other step=import", Verdict::Ok, "another chain"),
        ];
        let rows = step_rows(Some(&state()), &runs, Active::default());
        assert_eq!(rows[2].state, StepState::Ok);
        assert_eq!(rows[2].summary, "ledger says ok");
        assert_eq!(rows[1].state, StepState::Differs);
    }

    #[test]
    fn a_running_chain_marks_the_first_step_not_yet_redone() {
        // --from import: the import's old run (id 9) is stale, the build's
        // (not in the plan) stands, the steps after wait
        let plan = plan_of(Some(Step::Import), None);
        let active = Active {
            plan: Some(&plan),
            running: true,
            since: 10,
        };
        let rows = step_rows(Some(&state()), &[], active);
        use StepState::*;
        assert_eq!(states(&rows), [Ok, Running, NotRun, NotRun, NotRun, NotRun]);
        assert_eq!(rows[1].run, None);
    }

    #[test]
    fn a_new_run_of_a_step_in_the_plan_counts() {
        let plan = plan_of(Some(Step::Import), None);
        let active = Active {
            plan: Some(&plan),
            running: true,
            since: 8,
        };
        let rows = step_rows(Some(&state()), &[], active);
        use StepState::*;
        // import (9) and verify (10) are newer than the ledger was at start
        assert_eq!(
            states(&rows),
            [Ok, Differs, Failed, Running, NotRun, NotRun]
        );
    }

    #[test]
    fn only_one_step_skips_the_others_without_a_run() {
        let plan = plan_of(None, Some(Step::Build));
        let active = Active {
            plan: Some(&plan),
            running: false,
            since: 0,
        };
        let rows = step_rows(Some(&state()), &[], active);
        use StepState::*;
        assert_eq!(
            states(&rows),
            [Ok, Differs, Failed, Skipped, Skipped, Skipped]
        );
    }

    #[test]
    fn the_old_chains_steps_do_not_come_back_when_the_run_ended_without_them() {
        // --from import started at ledger id 10 and ended (failed, cancelled)
        // before recording anything: import and verify stay not run
        let plan = plan_of(Some(Step::Import), None);
        let active = Active {
            plan: Some(&plan),
            running: false,
            since: 10,
        };
        let rows = step_rows(Some(&state()), &[], active);
        use StepState::*;
        assert_eq!(states(&rows), [Ok, NotRun, NotRun, NotRun, NotRun, NotRun]);
    }

    #[test]
    fn the_chain_of_another_store_is_refused() {
        let other = Path::new("/p/other.sclb");
        assert!(own_state(Some(state()), other).is_err());
        assert!(own_state(Some(state()), Path::new("/p/plant.sclb")).is_ok_and(|s| s.is_some()));
        assert!(own_state(None, other).is_ok_and(|s| s.is_none()));
    }

    #[test]
    fn the_default_work_is_chain_beside_the_store() {
        assert_eq!(
            default_work(Path::new("/p/plant.sclb")),
            Path::new("/p/chain")
        );
    }
}
