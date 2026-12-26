//! `sclbench chain run`: the whole way from a `.sclb` back to a PLC program
//! that runs as the original (docs/DESIGN.md, Chain): build, import into a
//! copy of the original in the STEP 7 VM, verify the import against the
//! original, smoke-test the original and the rebuild in PLCSIM and compare
//! their diagnostic buffers. Each step is a run in the store's ledger; the
//! first failed step stops the chain, and `--from` resumes it there with
//! what the steps before it left in the work folder.

mod diag;
mod local;
pub mod status;
mod vm;
mod work;

#[cfg(test)]
mod tests;

use crate::exit::Failure;
use crate::project::runs;
pub use local::{BuildAsk, Here, LocalSide, VerifyAsk};
use sclbench_db::{RunItem, RunKind, Store, Verdict};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
pub use vm::{Driver, ImportAsk, Imported, SmokeAsk, Smoked, VmSide};
pub use work::State;
use work::{StepRun, Work};

/// A step of the chain, in the order the chain runs them.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, clap::ValueEnum, Serialize, Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    /// `sclbench build` into WORK/build.
    Build,
    /// The build imported into a copy of the original project (VM).
    Import,
    /// `sclbench verify` of the original in the store against the import.
    Verify,
    /// PLCSIM smoke test of the original project (VM).
    SmokeOrig,
    /// PLCSIM smoke test of the imported project (VM).
    SmokeNew,
    /// The two diagnostic buffers compared without their time stamps.
    Compare,
}

impl Step {
    pub const ALL: [Step; 6] = [
        Step::Build,
        Step::Import,
        Step::Verify,
        Step::SmokeOrig,
        Step::SmokeNew,
        Step::Compare,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Step::Build => "build",
            Step::Import => "import",
            Step::Verify => "verify",
            Step::SmokeOrig => "smoke-orig",
            Step::SmokeNew => "smoke-new",
            Step::Compare => "compare",
        }
    }

    /// The ledger's kind of the step's run.
    fn kind(self) -> RunKind {
        match self {
            Step::Build => RunKind::Build,
            Step::Import => RunKind::Import,
            Step::Verify => RunKind::Verify,
            Step::SmokeOrig | Step::SmokeNew => RunKind::Smoke,
            Step::Compare => RunKind::Compare,
        }
    }

    /// The steps whose outputs this one reads.
    fn inputs(self) -> &'static [Step] {
        match self {
            Step::Build | Step::SmokeOrig => &[],
            Step::Import => &[Step::Build],
            Step::Verify | Step::SmokeNew => &[Step::Import],
            Step::Compare => &[Step::SmokeOrig, Step::SmokeNew],
        }
    }

    /// Whether this step is `step` or reads, through its inputs, what
    /// `step` left.
    pub fn depends_on(self, step: Step) -> bool {
        self == step || self.inputs().iter().any(|input| input.depends_on(step))
    }
}

/// What a step came to, as the ledger records it.
pub struct Outcome {
    pub verdict: Verdict,
    pub summary: String,
    /// The step's own `args` (the chain's id and the step go before them).
    pub args: String,
    pub items: Vec<RunItem>,
}

impl Outcome {
    fn failed(reason: String) -> Self {
        Self {
            verdict: Verdict::Failed,
            summary: reason,
            args: String::new(),
            items: Vec::new(),
        }
    }
}

/// What `chain run` is asked.
#[derive(Default, Clone)]
pub struct Options {
    /// The work folder; `chain/` beside the `.sclb` when `None`.
    pub work: Option<PathBuf>,
    pub from: Option<Step>,
    pub only: Option<Step>,
    pub proposed: bool,
    /// Write plain STL FCs and FBs as AWL sources.
    pub stl_sources: bool,
    /// Ignore the ledger's results for the STL sources.
    pub retry_stl_sources: bool,
    pub folder: Option<String>,
    pub original_guest: Option<String>,
    pub imported: Option<PathBuf>,
    pub imported_guest: Option<String>,
    /// Smoke tests made outside the chain: their diagnostic buffers.
    pub diag_orig: Option<PathBuf>,
    pub diag_new: Option<PathBuf>,
    /// `--template` and `--iface` of both smoke tests.
    pub template: Option<String>,
    pub iface: Option<u32>,
    /// A line of the user's own on every run.
    pub note: String,
    /// Its VM steps: stop the STEP 7 helpers and PLCSIM that run on this PC (mode local) instead of
    /// refusing; the guest mode always stops them.
    pub kill_step7: bool,
}

/// The two sides the steps run on.
pub struct Sides<'a> {
    pub local: &'a mut dyn LocalSide,
    pub vm: &'a mut dyn VmSide,
}

/// A step run and recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ran {
    pub step: Step,
    pub run: i64,
    pub verdict: Verdict,
    pub summary: String,
    /// How long the step took.
    pub seconds: u64,
}

/// Why the chain stopped before its last step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stop {
    pub step: Step,
    pub reason: String,
    /// The failed run; `None` when the step lacked an input and did not run.
    pub run: Option<i64>,
}

/// What a chain did.
#[derive(Debug)]
pub struct Chain {
    pub id: String,
    pub work: PathBuf,
    pub ran: Vec<Ran>,
    pub stopped: Option<Stop>,
}

impl Chain {
    /// The worst verdict of the steps run; a stop is a failure.
    pub fn verdict(&self) -> Verdict {
        let rank = |v: Verdict| match v {
            Verdict::Ok => 0,
            Verdict::Differs => 1,
            Verdict::Failed => 2,
        };
        match self.stopped {
            Some(_) => Verdict::Failed,
            None => (self.ran.iter().map(|r| r.verdict))
                .max_by_key(|v| rank(*v))
                .unwrap_or(Verdict::Ok),
        }
    }
}

/// `sclbench chain run STORE`: the VM's steps through `sclbench vm`'s
/// driver with the local VM settings.
pub fn run(store: &Path, options: &Options) -> Result<(), Failure> {
    let store = &crate::project::platform::canonicalize(store)
        .map_err(|e| Failure::input(format!("{}: {e}", store.display())))?;
    if !crate::project::is_store(store) {
        return Err(Failure::input(format!(
            "{}: a chain runs on a .sclb",
            store.display()
        )));
    }
    // a file that is no store is refused before the build writes anything
    Store::open(store).map_err(|e| Failure::input(e.to_string()))?;
    let mut driver = Driver {
        common: crate::project::vm::Common {
            config: None,
            fix_acl: false,
            kill_step7: options.kill_step7,
        },
    };
    let sides = Sides {
        local: &mut Here,
        vm: &mut driver,
    };
    // a resumed chain may run from another folder
    let options = &Options {
        work: options.work.as_deref().map(absolute).transpose()?,
        imported: options.imported.as_deref().map(absolute).transpose()?,
        diag_orig: options.diag_orig.as_deref().map(absolute).transpose()?,
        diag_new: options.diag_new.as_deref().map(absolute).transpose()?,
        ..options.clone()
    };
    let chain = run_with(store, options, sides)?;
    for ran in &chain.ran {
        outln!(
            "{}\t{}\trun {}\t{} s\t{}",
            ran.step.code(),
            ran.verdict.code(),
            ran.run,
            ran.seconds,
            ran.summary
        )?;
    }
    if let Some(stop) = &chain.stopped
        && stop.run.is_none()
    {
        outln!("{}\tnot run\t\t\t{}", stop.step.code(), stop.reason)?;
    }
    outln!(
        "chain\t{}\t{}\t{}",
        chain.id,
        chain.verdict().code(),
        chain.work.display()
    )?;
    match (&chain.stopped, chain.verdict()) {
        // the reason is on the step's line above
        (Some(stop), _) => Err(Failure::input(match stop.run {
            Some(run) => format!("chain stopped at {} (run {run})", stop.step.code()),
            None => format!("chain stopped before {}", stop.step.code()),
        })),
        (None, Verdict::Ok) => Ok(()),
        (None, _) => Err(Failure::input_reported()),
    }
}

fn absolute(path: &Path) -> Result<PathBuf, Failure> {
    std::path::absolute(path).map_err(|e| Failure::input(format!("{}: {e}", path.display())))
}

/// The steps `options` asks for, in order.
fn plan(options: &Options) -> Vec<Step> {
    match (options.only, options.from) {
        (Some(only), _) => vec![only],
        (None, from) => (Step::ALL.into_iter())
            .filter(|s| from.is_none_or(|from| *s >= from))
            .collect(),
    }
}

/// Runs the chain on `sides`, recording each step in the ledger of `store`,
/// the `.sclb` (canonical) the build reads and the verification compares with.
pub fn run_with(store: &Path, options: &Options, mut sides: Sides<'_>) -> Result<Chain, Failure> {
    let steps = plan(options);
    made_outside(options, &steps)?;
    let work = match &options.work {
        Some(dir) => Work::new(dir.clone()),
        None => Work::beside(store),
    };
    let mut state = start(&work, store, steps[0])?;
    take_options(&mut state, options);
    work.save(&state)?;
    let mut chain = Chain {
        id: state.chain.clone(),
        work: work.dir().to_owned(),
        ran: Vec::new(),
        stopped: None,
    };
    for step in steps {
        if let Some(reason) = missing(step, &state) {
            chain.stopped = Some(Stop {
                step,
                reason,
                run: None,
            });
            break;
        }
        state.invalidate(step);
        let started = std::time::Instant::now();
        let outcome =
            perform(step, &work, &mut state, options, &mut sides).unwrap_or_else(Outcome::failed);
        let seconds = started.elapsed().as_secs();
        let run = record(store, &state.chain, step, &outcome, &options.note)?;
        state.runs.insert(
            step,
            StepRun {
                run,
                verdict: outcome.verdict.code().to_owned(),
                summary: outcome.summary.clone(),
                seconds,
            },
        );
        work.save(&state)?;
        chain.ran.push(Ran {
            step,
            run,
            verdict: outcome.verdict,
            summary: outcome.summary.clone(),
            seconds,
        });
        if outcome.verdict == Verdict::Failed {
            chain.stopped = Some(Stop {
                step,
                reason: outcome.summary,
                run: Some(run),
            });
            break;
        }
    }
    Ok(chain)
}

/// How a smoke test is made by hand: said where `compare` finds no buffer,
/// as a user reaching for the last step meets the VM only there.
const SMOKE_BY_HAND: &str = "sclbench vm smoke --project GUEST_DIR --out DIR (or s7daemon-cli plcsim-smoke --project DIR --out LOG)";

/// Refuses an output made outside the chain given with a step that makes it
/// again: the chain would forget the one given.
fn made_outside(options: &Options, steps: &[Step]) -> Result<(), Failure> {
    let given = [
        (
            options.imported.is_some() || options.imported_guest.is_some(),
            Step::Import,
            "--imported and --imported-guest name an import made outside the chain: \
             give them with --from verify or a later step, not with the build or the import",
        ),
        (
            options.diag_orig.is_some(),
            Step::SmokeOrig,
            "--diag-orig is the buffer of a smoke test made outside the chain: \
             give it with a plan without smoke-orig (--from smoke-new, --only compare)",
        ),
        (
            options.diag_new.is_some(),
            Step::SmokeNew,
            "--diag-new is the buffer of a smoke test made outside the chain: \
             give it with --only compare",
        ),
    ];
    for (given, maker, refusal) in given {
        if given && steps.iter().any(|s| maker.depends_on(*s)) {
            return Err(Failure::input(refusal));
        }
    }
    Ok(())
}

/// The state the chain goes on from: a new chain when it starts with the
/// build or the work folder holds none, else the one there. A work folder
/// belongs to one store.
fn start(work: &Work, store: &Path, first: Step) -> Result<State, Failure> {
    let old = work.load()?;
    if let Some(old) = &old
        && old.store != store
    {
        return Err(Failure::input(format!(
            "{} holds the chain of {}: give another --work",
            work.dir().display(),
            old.store.display()
        )));
    }
    Ok(match old {
        // a new build makes a new chain; what does not depend on it (the
        // original's smoke test) stays for it
        Some(old) if first != Step::Build => old,
        Some(old) => State {
            chain: new_id(&old.chain),
            runs: Default::default(),
            ..old
        },
        None => State::new(chain_id(), store.to_owned()),
    })
}

/// Takes the options into the state. What an option changes makes the outputs
/// and run records that came from the old value stale: they are dropped, not
/// kept, so a later step refuses with "needs ..." (see `missing`) instead of
/// running on, or comparing with, what another input produced. An output given
/// in the same call is the user's and stays.
fn take_options(state: &mut State, options: &Options) {
    let new_original = options
        .original_guest
        .as_ref()
        .is_some_and(|g| state.original_guest.as_ref() != Some(g));
    let new_smoke_setup = options
        .template
        .as_ref()
        .is_some_and(|t| state.template.as_ref() != Some(t))
        || options.iface.is_some_and(|i| state.iface != Some(i));
    let new_imported = options
        .imported
        .as_ref()
        .is_some_and(|d| state.outputs.imported.as_ref() != Some(d));
    if new_original || new_smoke_setup {
        forget(state, &[Step::SmokeOrig, Step::Compare]);
        state.outputs.diag_orig = None;
    }
    if new_smoke_setup || new_imported {
        forget(state, &[Step::SmokeNew, Step::Compare]);
        state.outputs.diag_new = None;
    }
    if new_imported {
        forget(state, &[Step::Verify]);
        state.outputs.imported_guest = None;
    }
    if let Some(folder) = &options.folder {
        state.folder = Some(folder.clone());
    }
    if let Some(guest) = &options.original_guest {
        state.original_guest = Some(guest.clone());
    }
    if let Some(dir) = &options.imported {
        state.outputs.imported = Some(dir.clone());
    }
    if let Some(guest) = &options.imported_guest {
        state.outputs.imported_guest = Some(guest.clone());
    }
    if let Some(diag) = &options.diag_orig {
        state.outputs.diag_orig = Some(diag.clone());
    }
    if let Some(diag) = &options.diag_new {
        state.outputs.diag_new = Some(diag.clone());
    }
    if let Some(template) = &options.template {
        state.template = Some(template.clone());
    }
    if options.iface.is_some() {
        state.iface = options.iface;
    }
}

fn forget(state: &mut State, steps: &[Step]) {
    for step in steps {
        state.runs.remove(step);
    }
}

/// What `step` lacks to run, with where it comes from.
fn missing(step: Step, state: &State) -> Option<String> {
    let out = &state.outputs;
    let no_dir = |p: &Option<PathBuf>| p.as_ref().is_none_or(|p| !p.is_dir());
    let no_file = |p: &Option<PathBuf>| p.as_ref().is_none_or(|p| !p.is_file());
    let original = "the original project in the guest: give --original-guest GUEST_DIR";
    match step {
        Step::Build => None,
        Step::Import if no_dir(&out.build) => Some("import needs the build: run --from build".into()),
        Step::Import | Step::SmokeOrig if state.original_guest.is_none() => {
            Some(format!("{} needs {original}", step.code()))
        }
        Step::Verify if no_dir(&out.imported) => Some(
            "verify needs the imported project on the host: run --from import, or give --imported DIR"
                .into(),
        ),
        Step::SmokeNew if out.imported_guest.is_none() => Some(
            "smoke-new needs the imported project in the guest: run --from import, \
             or give --imported-guest GUEST_DIR"
                .into(),
        ),
        Step::Compare if no_file(&out.diag_orig) => Some(format!(
            "compare needs the original's diagnostic buffer: a PLCSIM smoke test leaves it in \
             `vm-out` as LOG.diag.txt. The smoke tests run in the STEP 7 VM, or on this PC with \
             STEP 7 installed (mode local): run --from smoke-orig, or make the smoke by hand \
             ({SMOKE_BY_HAND}) and give the buffer with --diag-orig FILE"
        )),
        Step::Compare if no_file(&out.diag_new) => Some(format!(
            "compare needs the rebuild's diagnostic buffer: run --from smoke-new, or make the \
             smoke by hand ({SMOKE_BY_HAND}) and give the buffer with --diag-new FILE"
        )),
        _ => None,
    }
}

/// Runs `step`, keeping what it leaves in `state`; an `Err` is a step that
/// did not run to its end.
fn perform(
    step: Step,
    work: &Work,
    state: &mut State,
    options: &Options,
    sides: &mut Sides<'_>,
) -> Result<Outcome, String> {
    let need = |what: &Option<String>| {
        what.clone()
            .ok_or_else(|| format!("{} lacks an input", step.code()))
    };
    match step {
        Step::Build => {
            let out = work.path("build");
            let outcome = sides.local.build(&BuildAsk {
                store: &state.store,
                out: &out,
                folder: state.folder.as_deref(),
                proposed: options.proposed,
                stl_sources: options.stl_sources,
                retry_stl_sources: options.retry_stl_sources,
                report: &work.path("build.txt"),
            })?;
            state.outputs.build = Some(out);
            Ok(outcome)
        }
        Step::Import => import(work, state, sides.vm),
        Step::Verify => {
            let imported = state.outputs.imported.clone().unwrap_or_default();
            sides.local.verify(&VerifyAsk {
                store: &state.store,
                imported: &imported,
                folder: state.folder.as_deref(),
                report: &work.path("verify.txt"),
            })
        }
        Step::SmokeOrig => {
            let project = need(&state.original_guest)?;
            let (outcome, diag) = smoke(work, step, state, &project, sides.vm)?;
            state.outputs.diag_orig = diag;
            Ok(outcome)
        }
        Step::SmokeNew => {
            let project = need(&state.outputs.imported_guest)?;
            let (outcome, diag) = smoke(work, step, state, &project, sides.vm)?;
            state.outputs.diag_new = diag;
            Ok(outcome)
        }
        Step::Compare => compare(work, state),
    }
}

fn import(work: &Work, state: &mut State, vm: &mut dyn VmSide) -> Result<Outcome, String> {
    let (Some(build), Some(original)) = (&state.outputs.build, &state.original_guest) else {
        return Err("import lacks an input".into());
    };
    let out = work.folder(Step::Import)?;
    let imported = vm.import(&ImportAsk {
        original,
        build,
        folder: state.folder.as_deref(),
        name: &vm::guest_name(&state.store),
        out: &out,
    })?;
    let parsed = runs::read_summary(&imported.summary, RunKind::Import)?;
    // an import with failed blocks is a project still: it is verified and
    // tested, and the verification says what it lacks
    if parsed.verdict != Verdict::Failed {
        state.outputs.imported = imported.host;
        state.outputs.imported_guest = Some(imported.guest);
    }
    Ok(Outcome {
        verdict: parsed.verdict,
        summary: parsed.summary,
        // `plc=` names the program the report puts this run's badges on
        args: match &parsed.plc {
            Some(plc) => format!(
                "original={original} from={} plc={plc}",
                imported.summary.display()
            ),
            None => format!("original={original} from={}", imported.summary.display()),
        },
        items: parsed.items,
    })
}

/// A smoke test and the buffer it left, when it ran to its end.
fn smoke(
    work: &Work,
    step: Step,
    state: &State,
    project: &str,
    vm: &mut dyn VmSide,
) -> Result<(Outcome, Option<PathBuf>), String> {
    let out = work.folder(step)?;
    let smoked = vm.smoke(&SmokeAsk {
        project,
        template: state.template.as_deref(),
        iface: state.iface,
        out: &out,
    })?;
    let parsed = runs::read_summary(&smoked.summary, RunKind::Smoke)?;
    let diag = smoked.diag.filter(|_| parsed.verdict != Verdict::Failed);
    let outcome = Outcome {
        verdict: parsed.verdict,
        summary: parsed.summary,
        args: format!("project={project} from={}", smoked.summary.display()),
        items: parsed.items,
    };
    Ok((outcome, diag))
}

fn compare(work: &Work, state: &State) -> Result<Outcome, String> {
    let (Some(orig), Some(new)) = (&state.outputs.diag_orig, &state.outputs.diag_new) else {
        return Err("compare lacks an input".into());
    };
    let read = |p: &PathBuf| {
        fs::read(p)
            .map(|b| diag::decode(&b))
            .map_err(|e| format!("{}: {e}", p.display()))
    };
    let buffers = diag::compare(&read(orig)?, &read(new)?);
    let mut text: String = (buffers.items.iter())
        .map(|i| format!("{}\t{}\t{}\n", i.item, i.outcome, i.note))
        .collect();
    text += &buffers.summary;
    let path = work.path("compare.txt");
    fs::write(&path, text + "\n").map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Outcome {
        verdict: buffers.verdict,
        summary: buffers.summary,
        args: format!("orig={} new={}", orig.display(), new.display()),
        items: buffers.items,
    })
}

/// Records a step; its `args` start with the chain's id and the step, which
/// tie the runs of one chain together.
fn record(
    store: &Path,
    chain: &str,
    step: Step,
    outcome: &Outcome,
    note: &str,
) -> Result<i64, Failure> {
    let args = format!("chain={chain} step={} {}", step.code(), outcome.args);
    runs::record_noted(
        store,
        step.kind(),
        args.trim_end(),
        outcome.verdict,
        &outcome.summary,
        note,
        outcome.items.clone(),
    )
}

/// A new chain's id: the UTC time it started to the millisecond,
/// `20261130T181500.123Z`, never the id of the chain before it.
fn new_id(before: &str) -> String {
    loop {
        let id = chain_id();
        if id != before {
            return id;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

fn chain_id() -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    stamp(u64::try_from(millis).unwrap_or(u64::MAX))
}

/// Milliseconds since 1970 as a UTC stamp (the civil date of H. Hinnant's
/// `civil_from_days`).
fn stamp(millis: u64) -> String {
    let (secs, milli) = (millis / 1000, millis % 1000);
    let (days, rest) = (secs / 86_400, secs % 86_400);
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}.{milli:03}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}
