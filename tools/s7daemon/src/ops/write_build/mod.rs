//! `write_build`: a build of a `.sclb` written into STEP 7 as a new copy of the original (SPEC
//! the link spec: scenario 1 steps 4–7, 3.3, 4.1–4.6). In this order, each step only after the last one ended well:
//!
//! 1. refusals before anything is written: a target folder that is not empty or lies in a
//!    project, a merged build, an order file other than `order.txt`, a target that is a project
//!    already there (written into in a later round);
//! 2. the checks `sclbench vm` makes of its guest, here with the Manager open (`checks.rs`);
//! 3. `sclbench project restore`: the original project as the `.sclb` keeps it, into the folder;
//! 4. the copy put into STEP 7's list (`Projects.Add`, never a Remove);
//! 5. `ops::import_build` writes the build into it over the session helper; its log becomes the
//!    progress (`log.rs`);
//! 6. the import recorded in the `.sclb`'s ledger (`runs add`), then `sclbench verify` of the copy
//!    against the original, recorded too;
//! 7. 2 STEP 7 → Disk of the copy: its sync folder with the link to the `.sclb` and the commit
//!    `written from X.sclb, build N`.
//!
//! A project already there is written into in two ways (SPEC gint 2.2, rules 1 and 2): the
//! user's own copy of the original (`order.txt`, `verify` of it against the `.sclb` equal first)
//! as a new copy is, without the restore; the copy this `.sclb` wrote before gets `patch.txt`
//! through the daemon's own import (`patch.rs`). Both first copy the project into its sync folder
//! (`before.rs`).
//!
//! The host (`Host`: the tray or the console program on Windows, a fake in the tests) does what
//! needs STEP 7; sclbench's commands go through [`sclbench::Cli`].

pub mod args;
mod beat;
pub mod before;
pub mod checks;
pub mod keep;
pub mod log;
pub mod online_restore;
pub mod order;
mod patch;
pub mod sclbench;

use crate::desktop::title::ProjectRef;
use crate::ops::import_build::{self, ImportRequest};
use crate::ops::sclbench_exe::lay_out_original_of;
pub use crate::ops::sclbench_exe::{is_project, originals_root};
use crate::ops::{self, Always, Resolution};
use crate::progress::{self, Meter, Phase, Stage};
use crate::step7::Step7;
use crate::sync::SyncDir;
pub use crate::sync::originals_in;
pub use before::prune_runs;
use sclbench::{Cli, Verified};
use sclbench_link as link;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// The order file of a first write.
pub const FIRST_ORDER: &str = "order.txt";
/// The order file of the changes since a write (`sclbench build --patch`): into the copy that
/// write made.
pub const PATCH_ORDER: &str = "patch.txt";

/// The import's summary in the build's program folder (a patch's own as well).
pub const IMPORT_JSON: &str = "import.json";

/// How a request writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// A new copy laid out from the `.sclb`, `order.txt` written into it.
    NewCopy,
    /// `order.txt` into a project there, the user's own copy of the original.
    UserCopy,
    /// `patch.txt` into the copy this `.sclb` wrote before.
    Patch,
}

/// What to write, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub sclb: PathBuf,
    /// `sclbench build`'s OUT.
    pub build: PathBuf,
    /// The program folder under it (`PLC`).
    pub plc: String,
    /// The new project folder, or the project written into (`existing`).
    pub copy_to: PathBuf,
    /// `copy_to` is a project already there (the open one), not a new copy.
    pub existing: bool,
    /// Its name in the Manager's list (`Plant_A_R`).
    pub name: String,
    pub order: String,
    pub verify: bool,
    /// The original project (the one open in the Manager): a block that fails to compile gets
    /// its original back from it.
    pub original: Option<PathBuf>,
}

impl Request {
    /// The channel's request.
    pub fn from_link(w: &link::WriteBuild) -> Result<Request, String> {
        let (copy_to, name, existing) = match &w.target {
            link::Target::Copy { copy_to, name } => (copy_to.clone(), name.clone(), false),
            link::Target::Path { path } => (path.clone(), folder_name(path), true),
        };
        Ok(Request {
            sclb: w.sclb.clone().into(),
            build: w.build.clone().into(),
            plc: w.plc.clone(),
            copy_to: copy_to.into(),
            existing,
            name,
            order: w.order.clone(),
            verify: w.verify,
            original: w.original.as_ref().map(PathBuf::from),
        })
    }

    pub fn mode(&self) -> Mode {
        match (self.existing, self.order == PATCH_ORDER) {
            (false, _) => Mode::NewCopy,
            (true, false) => Mode::UserCopy,
            (true, true) => Mode::Patch,
        }
    }

    pub fn plc_dir(&self) -> PathBuf {
        self.build.join(&self.plc)
    }

    /// The import's log: `import.log` in the program folder, as it writes it by default.
    pub fn log(&self) -> PathBuf {
        self.plc_dir().join("import.log")
    }

    /// The copy's sync folder, beside it.
    pub fn sync_dir(&self) -> PathBuf {
        let mut name = self.copy_to.file_name().unwrap_or_default().to_os_string();
        name.push(crate::sync::SYNC_SUFFIX);
        self.copy_to.with_file_name(name)
    }

    /// `Plant_A_R from plant.sclb`: the run as the tray shows it.
    pub fn what(&self) -> String {
        let sclb = self.sclb.file_name().unwrap_or_default().to_string_lossy();
        format!("write {sclb} into {}", self.name)
    }
}

/// The last part of a Windows or Unix path: a project's name from its folder.
pub fn folder_name(path: &str) -> String {
    let trimmed = path.trim_end_matches(['\\', '/']);
    trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(trimmed)
        .to_string()
}

/// What the import needs: the copy, the build, the original, its log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportJob {
    pub copy: PathBuf,
    pub plc_dir: PathBuf,
    pub original: Option<PathBuf>,
    pub order: String,
    pub log: PathBuf,
    /// The language line already fixed before `Projects.Add`: written into the run's log.
    pub language_line: Option<String>,
    /// Whether the import may change the project copy's `Global\Language`.
    pub fix_project_language: bool,
}

impl ImportJob {
    /// The same job for the import in this process (`ops::import_build`).
    pub fn request(&self) -> ImportRequest {
        let mut req = ImportRequest::new(self.copy.clone(), self.plc_dir.clone());
        req.original = self.original.clone();
        req.order_file = self.order.clone();
        req.log = Some(self.log.clone());
        req.language_line = self.language_line.clone();
        req.fix_project_language = self.fix_project_language;
        req.step7_dir = import_build::step7_dir();
        req
    }
}

/// What needs STEP 7 (the tray, the console program; a fake in the tests).
pub trait Host {
    /// The session's STEP 7 processes and windows, and STEP 7's files.
    fn look(&mut self) -> checks::Seen;
    /// The copy into STEP 7's list (`Projects.Add`; never a Remove).
    fn add_project(&mut self, copy: &ProjectRef, work: &Path) -> Result<String, String>;
    /// STEP 7 for the import of the job (`ops::import_build`).
    fn importer(&mut self, job: &ImportJob) -> Result<Box<dyn Step7>, String>;
    /// STEP 7 seen through the copy: its 2 STEP 7 → Disk.
    fn step7(&mut self, copy: &ProjectRef) -> Box<dyn Step7>;
    fn git(&self) -> String;
    /// The blocks' and sources' stamps of a project as one text: equal before and after a copy
    /// of its folder, nothing was compiled meanwhile.
    fn stamps(&mut self, project: &Path) -> Result<String, String> {
        before::stamps_of(project)
    }
    /// The checks before each object of a patch is written (dialogs, editors).
    fn guard(&self) -> Box<dyn ops::Guard> {
        Box::new(ops::NoGuard)
    }
    /// Who answers a patch's conflicts: the conflict window on Windows.
    fn resolver(&mut self, _sync: &SyncDir, _copy: &ProjectRef) -> Box<dyn ops::Resolver> {
        Box::new(Always(Resolution::Skip))
    }
}

/// Cancel of a run, asked from another thread. Taken between the steps; while the import runs it
/// is remembered and the run stops before verify: the import has no point between its batches
/// where it could stop, and a stopped one leaves a block removed and its source not compiled.
#[derive(Debug, Default)]
pub struct Stop {
    asked: AtomicBool,
    importing: AtomicBool,
}

pub const IMPORT_GOES_ON: &str =
    "The import cannot be stopped halfway. The remaining steps will be skipped.";

impl Stop {
    pub fn cancel(&self) -> Result<(), String> {
        self.asked.store(true, Ordering::Release);
        if self.importing.load(Ordering::Acquire) {
            return Err(IMPORT_GOES_ON.into());
        }
        Ok(())
    }

    fn asked(&self) -> bool {
        self.asked.load(Ordering::Acquire)
    }
}

/// How the write ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// Refused before anything was written.
    Refused,
    /// Stopped by a step: the copy may be half written.
    Failed,
    Cancelled,
    /// The import ran to its end (blocks may have failed: `failed`).
    Written,
}

impl End {
    pub fn name(self) -> &'static str {
        match self {
            End::Refused => "refused",
            End::Failed => "failed",
            End::Cancelled => "cancelled",
            End::Written => "written",
        }
    }
}

/// The run's report: the JSON the channel's `done` carries and `s7daemon-cli` prints.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub run: String,
    pub end: End,
    /// Why it was refused, failed or cancelled.
    pub why: Option<String>,
    pub request: Request,
    pub steps: Vec<(String, String)>,
    pub progress: log::Progress,
    /// The failed blocks' originals were put back (an original was there).
    pub put_back: bool,
    /// The copy of the project before the write (`before.rs`), the ORIG of its verify.
    pub before: Option<PathBuf>,
    pub exit: Option<i32>,
    /// The ledger's run of the import.
    pub ledger: Option<String>,
    pub verified: Option<Verified>,
    pub sync: Option<String>,
    pub commit: Option<String>,
    pub problems: Vec<String>,
    pub seconds: u64,
}

impl Outcome {
    /// Written, no block failed, and verify ran when asked. A copy's verify against the original
    /// (a new copy, the user's copy) is the write's result, not its verdict: blocks that differ
    /// (holdout D's known 6 or 7) are a warning (`warned`), as `chain run` goes on after
    /// `differs`; a block missing from the copy fails it. A patch's verify says the write changed
    /// exactly what it wrote: one that does not pass fails it.
    pub fn ok(&self) -> bool {
        let verdict = |v: &Verified| match self.request.mode() {
            Mode::Patch => v.passes,
            Mode::NewCopy | Mode::UserCopy => v.missing.is_empty(),
        };
        self.end == End::Written
            && self.progress.failed.is_empty()
            && self.verified.as_ref().is_none_or(verdict)
            && (self.verified.is_some() || !self.request.verify)
    }

    /// Ok, and verify found blocks that differ from the original.
    pub fn warned(&self) -> bool {
        self.ok() && self.verified.as_ref().is_some_and(|v| !v.passes)
    }

    pub fn summary(&self) -> String {
        let r = &self.request;
        match self.end {
            End::Written => {
                let mut s = format!(
                    "{} written into {}: {} compiled",
                    r.plc,
                    r.copy_to.display(),
                    self.progress.done - self.progress.failed.len() as u64
                );
                if !self.progress.failed.is_empty() {
                    let kept = if self.put_back {
                        "original kept"
                    } else {
                        "not put back"
                    };
                    s += &format!(
                        ", {} failed ({kept}): {}",
                        self.progress.failed.len(),
                        self.progress.failed.join(" ")
                    );
                }
                if let Some(v) = &self.verified {
                    s += &format!("; verify: {}", v.line());
                }
                s
            }
            end => format!(
                "{}: {}",
                end.name(),
                self.why.as_deref().unwrap_or("no reason given")
            ),
        }
    }

    pub fn json(&self) -> Value {
        let r = &self.request;
        let p = &self.progress;
        let verify = self.verified.as_ref().map(|v| {
            json!({"equal": v.equal, "total": v.total, "notes": v.notes,
                   "differ": v.differ, "missing": v.missing, "line": v.line()})
        });
        json!({
            "action": "write_build",
            "run": self.run,
            "ok": self.ok(),
            "warned": self.warned(),
            "end": self.end.name(),
            "why": self.why,
            "summary": self.summary(),
            "sclb": r.sclb.display().to_string(),
            "build": r.build.display().to_string(),
            "plc": r.plc,
            "copy": r.copy_to.display().to_string(),
            "name": r.name,
            "log": r.log().display().to_string(),
            "import_json": r.plc_dir().join(IMPORT_JSON).display().to_string(),
            "exit": self.exit,
            "compiled": p.done - p.failed.len() as u64,
            "total": p.total,
            "failed": p.failed,
            "put_back": self.put_back,
            "before": self.before.as_ref().map(|b| b.display().to_string()),
            "mode": match r.mode() {
                Mode::NewCopy => "new-copy",
                Mode::UserCopy => "user-copy",
                Mode::Patch => "patch",
            },
            "errors": p.errors.iter().map(|(b, e)| json!([b, e])).collect::<Vec<_>>(),
            "ledger": self.ledger,
            "verify": verify,
            "sync": self.sync,
            "commit": self.commit,
            "steps": self.steps.iter().map(|(n, o)| json!([n, o])).collect::<Vec<_>>(),
            "problems": self.problems,
            "seconds": self.seconds,
        })
    }

    pub fn text(&self) -> String {
        let verdict = match (self.ok(), self.warned()) {
            (true, false) => "ok",
            (true, true) => "ok, verify: blocks differ from the original (a warning)",
            (false, _) => "FAILED",
        };
        let mut s = format!("write_build {verdict}\n{}\n", self.summary());
        for (name, outcome) in &self.steps {
            s += &format!("  {name:<8} {outcome}\n");
        }
        s += &format!("log {}\n", self.request.log().display());
        for (b, e) in &self.progress.errors {
            s += &format!("  {b}: {e}\n");
        }
        if !self.problems.is_empty() {
            s += "problems:\n";
            for p in &self.problems {
                s += &format!("  {p}\n");
            }
        }
        s
    }
}

/// A folder that is not there or holds nothing.
fn is_empty_dir(dir: &Path) -> bool {
    match std::fs::read_dir(dir) {
        Ok(mut entries) => entries.next().is_none(),
        Err(_) => !dir.exists(),
    }
}

/// The folder the `.sclb`'s original is laid out in for a write: beside the runs' folders, named
/// by the `.sclb`'s file and a hash of its path (two `.sclb` of one name apart).
pub fn originals_dir(work: &Path, sclb: &Path) -> PathBuf {
    originals_in(&originals_root(work), sclb)
}

/// The refusals before anything is written; the order file's sources counted.
pub fn validate(r: &Request) -> Result<u64, String> {
    crate::sync::refuse_keep_failed_beside(&r.copy_to)?;
    if !r.sclb.is_file() {
        return Err(format!("{}: no such .sclb", r.sclb.display()));
    }
    if r.order != FIRST_ORDER && r.order != PATCH_ORDER {
        return Err(format!(
            "{}: a build is written with {FIRST_ORDER} (a new copy, your copy of the original) or {PATCH_ORDER} (the copy this .sclb wrote before)",
            r.order
        ));
    }
    let order_file = r.plc_dir().join(&r.order);
    let text = std::fs::read_to_string(&order_file)
        .map_err(|e| format!("{}: {e} (build the program first)", order_file.display()))?;
    let lines = order::parse(&text).map_err(|what| {
        format!(
            "{what} copies blocks from the upload beside the offline project: write it with sclbench vm import --other"
        )
    })?;
    if r.name.trim().is_empty() {
        return Err("the copy has no name".into());
    }
    if let Some(original) = &r.original
        && (r.copy_to.starts_with(original) || original.starts_with(&r.copy_to))
    {
        return Err(format!(
            "{} is the original {}: the original is never written into",
            r.copy_to.display(),
            original.display()
        ));
    }
    match r.mode() {
        Mode::NewCopy => new_copy_refusal(r)?,
        Mode::UserCopy => existing_refusal(r, false)?,
        Mode::Patch => {
            existing_refusal(r, true)?;
            patch::refusal(&lines)?;
        }
    }
    Ok(log::sources_in(&text))
}

/// A new copy goes into an empty folder outside any project, beside an empty sync folder.
fn new_copy_refusal(r: &Request) -> Result<(), String> {
    if r.order != FIRST_ORDER {
        return Err(format!(
            "{} goes into the copy this .sclb wrote before: a new copy takes {FIRST_ORDER}",
            r.order
        ));
    }
    let copy = &r.copy_to;
    if copy.is_file() || !is_empty_dir(copy) {
        return Err(format!(
            "{} is not empty: a new copy goes into an empty or new folder, nothing is written over",
            copy.display()
        ));
    }
    if let Some(project) = copy.ancestors().skip(1).find(|a| is_project(a)) {
        return Err(format!(
            "{} lies in the project folder {}: the copy goes beside the original, never into it",
            copy.display(),
            project.display()
        ));
    }
    if !is_empty_dir(&r.sync_dir()) {
        return Err(format!(
            "{} (the copy's sync folder) is not empty: choose another name for the copy",
            r.sync_dir().display()
        ));
    }
    Ok(())
}

/// A project there: `patch.txt` only into the copy this `.sclb` wrote (its sync folder says so),
/// `order.txt` only into one it did not write.
fn existing_refusal(r: &Request, patch: bool) -> Result<(), String> {
    let target = &r.copy_to;
    if !is_project(target) {
        return Err(format!(
            "{} is no STEP 7 project folder (no .s7p in it)",
            target.display()
        ));
    }
    let settings = crate::sync::SyncDir::new(&r.sync_dir(), "git").settings();
    let ours = settings
        .sclb
        .as_deref()
        .is_some_and(|s| crate::sync::same_path(s, &r.sclb.display().to_string()));
    match (patch, ours) {
        (true, false) => Err(format!(
            "{} was not written from {}: its sync folder {} has no link to it; write into a new copy",
            r.name,
            r.sclb.display(),
            r.sync_dir().display()
        )),
        (false, true) => Err(format!(
            "{} was written from this .sclb before: write the changes since that write ({PATCH_ORDER}, sclbench build --patch)",
            r.name
        )),
        _ => Ok(()),
    }
}

/// Where the events go: the channel's subscribers, the console. Called from the run's thread
/// and from its heartbeat's (`beat.rs`), one at a time.
pub type Emit<'a> = &'a (dyn Fn(link::Event) + Sync);

/// One run of the steps.
pub struct Run<'a> {
    pub run: String,
    pub host: &'a mut dyn Host,
    pub cli: &'a mut dyn Cli,
    pub stop: &'a Stop,
    /// The run's own folder (scripts, helper output).
    pub work: PathBuf,
    /// A file that says a write is going on, removed at its end: left at the daemon's start, it
    /// says the daemon stopped during a write.
    pub marker: Option<PathBuf>,
}

struct Steps<'a, 'b> {
    run: String,
    emit: Emit<'b>,
    out: &'a mut Outcome,
    /// What the heartbeat sent last; a step's own event goes out under its lock.
    beat: &'a Mutex<beat::Beat>,
    meter: &'a Meter,
}

impl Steps<'_, '_> {
    fn ended(&mut self, name: &str, outcome: impl Into<String>) {
        let outcome = outcome.into();
        let _order = self.beat.lock().unwrap_or_else(|e| e.into_inner());
        (self.emit)(link::Event::Step(link::Step {
            run: self.run.clone(),
            name: name.into(),
            outcome: outcome.clone(),
        }));
        self.out.steps.push((name.into(), outcome));
    }

    /// Where the step is: the import's count from its log (done only while it compiles: before,
    /// `0/446` would stand still through the symbols and the generated sources), else the phase.
    fn progress(&mut self, phase: &'static str, p: Option<&log::Progress>) {
        let stage = Stage {
            phase: Phase::Named(phase),
            done: p.filter(|p| p.phase == "compile").map(|p| p.done as usize),
            total: p.map(|p| p.total as usize),
        };
        self.report(stage, p.and_then(|p| p.item.clone()));
    }

    /// The stage set on the run's meter (the tray's tip shows it, the heartbeat sends it again
    /// while the step runs on) and sent.
    fn report(&mut self, stage: Stage, item: Option<String>) {
        let p = link::Progress {
            run: self.run.clone(),
            phase: stage.phase.id().into(),
            done: stage.done.map(|d| d as u64),
            total: stage.total.map(|t| t as u64),
            item: item.clone(),
        };
        progress::set(stage, item);
        beat::Beat::send(self.beat, p, self.meter.reading().seq, self.emit);
    }

    fn stop(&mut self, end: End, step: &str, why: String) {
        self.ended(step, end.name());
        self.out.end = end;
        self.out.why = Some(why);
    }
}

impl Run<'_> {
    pub fn go(mut self, request: Request, emit: Emit) -> Outcome {
        let started = Instant::now();
        let mut out = Outcome {
            run: self.run.clone(),
            end: End::Refused,
            why: None,
            request,
            steps: Vec::new(),
            progress: log::Progress::default(),
            put_back: false,
            before: None,
            exit: None,
            ledger: None,
            verified: None,
            sync: None,
            commit: None,
            problems: Vec::new(),
            seconds: 0,
        };
        // the meter the window reads; a run without one (the tests) gets its own for the heartbeat
        let (meter, _attached) = match progress::meter() {
            Some(m) => (m, None),
            None => {
                let m = Meter::new();
                (m.clone(), Some(progress::attach(m)))
            }
        };
        let beat = Mutex::new(beat::Beat::new(&self.run));
        let (hang_up, stop) = std::sync::mpsc::channel::<()>();
        std::thread::scope(|scope| {
            let (beat, meter): (&Mutex<beat::Beat>, &Arc<Meter>) = (&beat, &meter);
            scope.spawn(move || beat::run(beat, meter, &stop, emit));
            let mut steps = Steps {
                run: self.run.clone(),
                emit,
                out: &mut out,
                beat,
                meter,
            };
            if let Err(e) = std::fs::create_dir_all(&self.work) {
                steps.stop(
                    End::Refused,
                    "checks",
                    format!("{}: {e}", self.work.display()),
                );
            } else {
                self.steps(&mut steps);
            }
            drop(hang_up);
        });
        if let Some(m) = &self.marker {
            let _ = std::fs::remove_file(m);
        }
        out.seconds = started.elapsed().as_secs();
        out
    }

    fn steps(&mut self, s: &mut Steps) {
        let r = s.out.request.clone();
        s.progress("checks", None);
        let total = match validate(&r) {
            Ok(n) => n,
            Err(why) => return s.stop(End::Refused, "checks", why),
        };
        if let Some(why) = checks::refusal(&self.host.look(), r.mode() != Mode::Patch) {
            return s.stop(End::Refused, "checks", why);
        }
        s.ended("checks", "ok");
        if let Some(m) = &self.marker {
            let text = format!(
                "{}\t{}\t{}\n",
                self.run,
                r.copy_to.display(),
                r.log().display()
            );
            if let Err(e) = std::fs::write(m, text) {
                return s.stop(End::Refused, "checks", format!("{}: {e}", m.display()));
            }
        }
        match r.mode() {
            Mode::NewCopy => self.new_copy(s, &r, total),
            Mode::UserCopy => self.user_copy(s, &r, total),
            Mode::Patch => self.patch(s, &r),
        }
    }

    /// The project written into, as STEP 7's list names it.
    fn target(r: &Request) -> ProjectRef {
        ProjectRef {
            name: r.name.clone(),
            path: Some(r.copy_to.display().to_string()),
            online: false,
        }
    }

    fn new_copy(&mut self, s: &mut Steps, r: &Request, total: u64) {
        let Some((original, language_line)) = self.copy(s, r) else {
            return;
        };
        let copy = Self::target(r);
        if !self.go_on(s, "list") {
            return;
        }
        s.progress("list", None);
        if let Err(why) = self.host.add_project(&copy, &self.work.join("list")) {
            return s.stop(
                End::Failed,
                "list",
                format!("Projects.Add of the copy: {why}"),
            );
        }
        s.ended("list", "ok");
        if !self.import(s, r, original, total, language_line)
            || !self.go_on_after_import(s, r, "verify")
        {
            return;
        }
        self.verify(s, r);
        if self.go_on(s, "sync") {
            self.sync(s, r, &copy);
        }
    }

    /// `order.txt` into the user's own copy of the original (rule 2): only after `verify` finds
    /// it equal to the original the `.sclb` keeps, its folder copied first; no restore, as the
    /// project is there.
    fn user_copy(&mut self, s: &mut Steps, r: &Request, total: u64) {
        if !self.go_on(s, "same") {
            return;
        }
        s.progress("same", None);
        match self.cli.verify(&r.sclb, &r.copy_to, None, &[]) {
            Ok(v) => {
                let v = Verified::of(&v);
                if !v.passes {
                    return s.stop(
                        End::Refused,
                        "same",
                        format!(
                            "{} is not a copy of the original the .sclb keeps (verify: {}): write into a new copy",
                            r.name,
                            v.line()
                        ),
                    );
                }
                s.ended("same", format!("equal to the original: {}", v.line()));
            }
            Err(why) => return s.stop(End::Refused, "same", why),
        }
        if self.before(s, r).is_none() {
            return;
        }
        let original = self.put_back_from(s, r, None);
        if !self.import(s, r, original, total, None) || !self.go_on_after_import(s, r, "verify") {
            return;
        }
        self.verify(s, r);
        if self.go_on(s, "sync") {
            self.sync(s, r, &Self::target(r));
        }
    }

    /// The copy of the project before the write, in its sync folder (made when it is not
    /// there); none when the run stops here (refused: nothing is written yet).
    fn before(&mut self, s: &mut Steps, r: &Request) -> Option<PathBuf> {
        if !self.go_on(s, "before") {
            return None;
        }
        s.progress("before", None);
        let sync = SyncDir::new(&r.sync_dir(), &self.host.git());
        if let Err(why) = sync.prepare(&r.copy_to.display().to_string()) {
            s.stop(End::Refused, "before", format!("sync folder: {why}"));
            return None;
        }
        let host = &mut *self.host;
        let taken = before::take(&r.copy_to, &sync.root, &self.run, &mut || {
            host.stamps(&r.copy_to)
        });
        match taken {
            Ok((dir, files)) => {
                s.ended(
                    "before",
                    format!("{files} files copied into {}", dir.display()),
                );
                s.out.before = Some(dir.clone());
                Some(dir)
            }
            Err(why) => {
                s.stop(End::Refused, "before", why);
                None
            }
        }
    }

    /// Whether the run goes on to `step`: not after a cancel.
    fn go_on(&self, s: &mut Steps, step: &str) -> bool {
        if !self.stop.asked() {
            return true;
        }
        s.stop(End::Cancelled, step, format!("cancelled before {step}"));
        false
    }

    /// After the import wrote its blocks: a cancel asked meanwhile stops the run before `step`,
    /// and the result says the copy is written but not compared.
    fn go_on_after_import(&self, s: &mut Steps, r: &Request, step: &str) -> bool {
        if !self.stop.asked() {
            return true;
        }
        s.stop(
            End::Cancelled,
            step,
            format!(
                "written into {}, not compared: cancelled by the user",
                r.copy_to.display()
            ),
        );
        false
    }

    /// The copy laid out; the original to put failed blocks back from, when one is here, and
    /// the `Global\Language` line when the copy needed an installed language first.
    fn copy(&mut self, s: &mut Steps, r: &Request) -> Option<(Option<PathBuf>, Option<String>)> {
        if !self.go_on(s, "copy") {
            return None;
        }
        s.progress("copy", None);
        let restored = match self.cli.restore(&r.sclb, &r.copy_to) {
            Ok(restored) => restored,
            Err(why) => {
                s.stop(End::Failed, "copy", why);
                return None;
            }
        };
        let language_line = match crate::step7::language::fix_copy(&r.copy_to) {
            Ok(line) => line,
            Err(why) => {
                s.stop(End::Failed, "copy", why);
                return None;
            }
        };
        s.ended("copy", format!("{} files", restored.files));
        let imported_from = restored.imported_from.map(PathBuf::from);
        Some((self.put_back_from(s, r, imported_from), language_line))
    }

    /// The original blocks go back from: the one given or the folder the `.sclb` was imported
    /// from, when it is a project here; else the `.sclb`'s own kept original laid out again
    /// (`project restore`) in the daemon's folder, one folder per `.sclb`, so STEP 7 lists it
    /// once (the import adds it when it reads it). Without any, a kept block compiled from its
    /// generated source stays so: an empty body where STEP 7 generates no source.
    fn put_back_from(
        &mut self,
        s: &mut Steps,
        r: &Request,
        also: Option<PathBuf>,
    ) -> Option<PathBuf> {
        let here = r.original.clone().into_iter().chain(also);
        if let Some(found) = here.into_iter().find(|p| is_project(p)) {
            return Some(found);
        }
        let dir = originals_dir(&self.work, &r.sclb);
        s.progress("original", None);
        match lay_out_original_of(
            &mut |s, d| self.cli.restore(s, d).map(|_| ()),
            &r.sclb,
            &dir,
            false,
        ) {
            Ok(dir) => {
                s.out.problems.push(format!(
                    "the original laid out from the project file into {}: blocks go back from it",
                    dir.display()
                ));
                Some(dir)
            }
            Err(why) => {
                s.out.problems.push(format!(
                    "no original project here, and {why}: a kept block compiled from its generated source, or one failing to compile, is not put back"
                ));
                None
            }
        }
    }

    /// The import (`ops::import_build`); false when the run stops here.
    fn import(
        &mut self,
        s: &mut Steps,
        r: &Request,
        original: Option<PathBuf>,
        total: u64,
        language_line: Option<String>,
    ) -> bool {
        if !self.go_on(s, "import") {
            return false;
        }
        let job = ImportJob {
            copy: r.copy_to.clone(),
            plc_dir: r.plc_dir(),
            original: original.clone(),
            order: r.order.clone(),
            log: r.log(),
            language_line,
            fix_project_language: r.mode() != Mode::UserCopy,
        };
        s.out.put_back = original.is_some();
        // an earlier write's log would be read as this one's until the import writes it anew
        let _ = std::fs::remove_file(&job.log);
        // from here on a cancel waits for the import's end
        self.stop.importing.store(true, Ordering::Release);
        let mut s7 = match self.host.importer(&job) {
            Ok(s7) => s7,
            Err(why) => {
                self.stop.importing.store(false, Ordering::Release);
                s.stop(End::Failed, "import", why);
                return false;
            }
        };
        let mut p = log::Progress::new(total);
        s.progress(p.phase, Some(&p));
        let report = import_build::run(&job.request(), s7.as_mut());
        drop(s7);
        let text = std::fs::read(&job.log).unwrap_or_default();
        for line in log::new_lines(&text, 0).0 {
            p.take(&line);
        }
        if p.error.is_none() {
            p.error = report.error.clone();
        }
        self.stop.importing.store(false, Ordering::Release);
        s.out.progress = p.clone();
        let exit = Some(report.exit_code());
        s.out.exit = exit;
        // 0: every source compiled; 1: some failed, the rest written; else the script stopped
        if !matches!(exit, Some(0 | 1)) || p.error.is_some() {
            let why = p.error.clone().unwrap_or_else(|| match exit {
                Some(code) => format!("the import ended with {code}"),
                None => "the import was stopped".into(),
            });
            s.stop(
                End::Failed,
                "import",
                format!("{why}; the copy stays as the import left it, the original is untouched"),
            );
            return false;
        }
        s.out.end = End::Written;
        let outcome = match p.failed.len() {
            0 => format!("{} compiled", p.done),
            n => format!("{} compiled, {n} failed", p.done - n as u64),
        };
        s.ended("import", outcome);
        s.progress("ledger", None);
        let note = format!("s7daemon: written into {}", r.copy_to.display());
        let import_json = r.plc_dir().join(IMPORT_JSON);
        match self.cli.record(&r.sclb, &import_json, &note) {
            Ok(id) => s.out.ledger = Some(id),
            Err(why) => s.out.problems.push(format!("not in the ledger: {why}")),
        }
        true
    }

    fn verify(&mut self, s: &mut Steps, r: &Request) {
        if !r.verify {
            return s.ended("verify", "skipped");
        }
        s.progress("verify", None);
        match self.cli.verify(&r.sclb, &r.copy_to, Some(&r.sclb), &[]) {
            Ok(v) => {
                let v = Verified::of(&v);
                s.ended("verify", v.line());
                s.out.verified = Some(v);
            }
            Err(why) => {
                s.ended("verify", "failed");
                s.out.problems.push(format!("verify: {why}"));
            }
        }
    }

    fn sync(&mut self, s: &mut Steps, r: &Request, copy: &ProjectRef) {
        s.progress("sync", None);
        match sync_copy(&mut *self.host, r, copy, s.out.ledger.as_deref()) {
            Ok(synced) => {
                let outcome = match &synced.no_text {
                    Some(line) => format!("sync folder made; {line}"),
                    None => (synced.commit.clone()).unwrap_or_else(|| "nothing to commit".into()),
                };
                s.ended("sync", outcome);
                s.out.sync = Some(synced.dir);
                s.out.commit = synced.commit;
            }
            Err(why) => {
                s.ended("sync", "failed");
                s.out.problems.push(format!("sync folder: {why}"));
            }
        }
    }
}

/// 2 STEP 7 → Disk of the new copy into its sync folder (a first base), linked to the `.sclb`
/// (`sclb`, `build`, `target_of` in `s7sync.ini`), committed.
fn sync_copy(
    host: &mut dyn Host,
    r: &Request,
    copy: &ProjectRef,
    ledger: Option<&str>,
) -> Result<Synced, String> {
    let sync = SyncDir::new(&r.sync_dir(), &host.git());
    let project = r.copy_to.display().to_string();
    sync.prepare(&project)?;
    let mut settings = sync.settings();
    settings.sclb = Some(r.sclb.display().to_string());
    settings.build = Some(r.build.display().to_string());
    settings.target_of = ledger.map(str::to_string);
    sync.save_settings(&settings)?;
    let mut s7 = host.step7(copy);
    let exported = ops::export(
        &sync,
        copy,
        s7.as_mut(),
        &mut Always(Resolution::Skip),
        None,
    )?;
    // blocks STEP 7 gives no text for (E_FAIL on OB10, OB80 … of an upload) leave the rest
    // written and its base made: committed as `2` leaves them, said on the card
    let no_text = ops::no_text_line(&ops::no_text(&exported));
    if !exported.ok && !exported.ok_but_no_text() {
        return Err(exported.summary);
    }
    let sclb = r.sclb.file_name().unwrap_or_default().to_string_lossy();
    let message = format!(
        "written from {sclb}, build {}",
        ledger.unwrap_or("not in the ledger")
    );
    let committed = ops::commit(&sync, copy, &message)?;
    let commit = committed
        .facts
        .iter()
        .find(|(k, _)| *k == "commit")
        .map(|(_, c)| c.clone());
    Ok(Synced {
        dir: sync.root.display().to_string(),
        commit,
        no_text,
    })
}

/// The copy's sync folder made: where, its commit, the blocks STEP 7 gave no text for.
struct Synced {
    dir: String,
    commit: Option<String>,
    no_text: Option<String>,
}

/// A marker a write left (the daemon stopped during it): its run, copy and log.
pub fn left_marker(marker: &Path) -> Option<String> {
    let text = std::fs::read_to_string(marker).ok()?;
    let mut f = text.trim().split('\t');
    let (run, copy, log) = (f.next()?, f.next()?, f.next()?);
    // the import is a process of its own: seen in the guest, it went on to its end without the
    // daemon, so the copy may as well be whole; what is sure is that nothing after it ran
    Some(format!(
        "s7daemon stopped during the write {run}: the copy {copy} is not verified nor in the ledger, and \
         may be half written (an import already started goes on alone); its log: {log}"
    ))
}

#[cfg(test)]
pub(crate) fn test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("s7daemon-{tag}-{}", crate::util::unique()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests;
