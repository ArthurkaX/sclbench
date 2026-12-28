//! Step 6's write into STEP 7 as the window sees it (SPEC gint 2.2, 3.3, 3.5): where the copy
//! goes (the target rules), whether the write can start, and the card's state from the daemon's
//! answers and events. No window here: values, each with its test.

use super::status::{Seen, same_path};
use crate::sys::text::elapsed;
use sclbench_link::{Event, Finished, Project, Projects, Target, WriteBuild, words};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A new copy of the original to write into (SPEC 2.2 rule 3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewCopy {
    pub copy_to: PathBuf,
    /// Its name in the Manager's list: `<original>_R`.
    pub name: String,
    /// The original open in the Manager: failed blocks get their originals back from it.
    pub original: Option<String>,
}

/// A project open in the Manager the write goes into (SPEC 2.2 rules 1 and 2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct There {
    pub path: String,
    /// Its name in the Manager's list.
    pub name: String,
    pub how: How,
}

/// What goes into a project there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum How {
    /// Rule 1: the copy this project file wrote before gets what changed since
    /// (`sclbench build --patch BASE`, BASE the build written into it last).
    Changes { base: String },
    /// Rule 2: the user's own copy of the original (verify found it equal) gets the build as a
    /// new copy would.
    UserCopy,
}

/// Where the write can go: a project there by the first rule that holds, else the new copy;
/// the rules not taken (with why).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub copy: NewCopy,
    pub there: Option<There>,
    /// Lines under the target: a project file made elsewhere, a project that is not this one's
    /// (rule 4), a comparison going on.
    pub notes: Vec<String>,
}

/// The last part of a Windows or Unix path.
fn last(path: &str) -> &str {
    let trimmed = path.trim_end_matches(['\\', '/']);
    trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed)
}

/// A path that names its folder wherever it is read: `D:\…`, `\\server\…`, `/…`.
fn absolute(path: &str) -> bool {
    let b = path.as_bytes();
    path.starts_with(['\\', '/']) || (b.len() > 2 && b[1] == b':' && b[0].is_ascii_alphabetic())
}

/// The original among the Manager's projects: the one at the folder the project file was
/// imported from, else one whose folder has that name (a project file made on another PC, or
/// from a copy).
fn original<'a>(listed: &'a [Project], imported_from: Option<&str>) -> Option<&'a Project> {
    let at = |q: &&Project, same: &dyn Fn(&str, &str) -> bool| {
        q.path
            .as_deref()
            .zip(imported_from)
            .is_some_and(|(p, from)| same(p, from))
    };
    let exact = |p: &str, from: &str| same_path(p, Path::new(from));
    let named = |p: &str, from: &str| last(p).eq_ignore_ascii_case(last(from));
    (listed.iter().find(|q| at(q, &exact))).or_else(|| listed.iter().find(|q| at(q, &named)))
}

/// Whether the sync folder of `q` names the project file `here`: a copy it wrote.
fn written_from(q: &Project, here: &Path) -> bool {
    q.sclb.as_deref().is_some_and(|s| same_path(s, here))
}

/// The project rule 2 asks about: the active one in the Manager when it is neither the
/// original, nor a copy this project file wrote, nor online. Its folder is compared with the
/// original the project file keeps (in the background, while the daemon says it is quiet).
pub fn candidate<'a>(
    projects: Option<&'a Projects>,
    here: &Path,
    imported_from: Option<&str>,
) -> Option<&'a Project> {
    // without the project file's summary read, the original is not known: none is asked about
    let (projects, _) = projects.zip(imported_from)?;
    let original = original(&projects.projects, imported_from).and_then(|q| q.path.clone());
    projects
        .active()
        .filter(|a| a.path.is_some() && !a.online && a.path != original)
        .filter(|a| !written_from(a, here))
}

/// The target rules for the project `here` (its `.sclb`) imported from `imported_from`, with the
/// Manager's `projects`; `taken`: a folder there already (not empty); `equal`: what the
/// comparison of rule 2's [`candidate`] found (`None`: not compared yet).
pub fn choose(
    projects: Option<&Projects>,
    here: &Path,
    imported_from: Option<&str>,
    taken: &dyn Fn(&Path) -> bool,
    equal: Option<bool>,
) -> Choice {
    let mut notes = Vec::new();
    let listed = projects.map(|p| p.projects.as_slice()).unwrap_or_default();
    // rule 1: a copy this project file was written into (its sync folder names it), the active
    // one first
    let mut written: Vec<&Project> = listed.iter().filter(|q| written_from(q, here)).collect();
    written.sort_by_key(|q| !q.active);
    let mut there = None;
    if let Some(q) = written.first() {
        match (&q.path, &q.build) {
            (Some(path), Some(base)) if !q.online => {
                there = Some(There {
                    path: path.clone(),
                    name: q.name.clone(),
                    how: How::Changes { base: base.clone() },
                })
            }
            _ => notes.push(format!(
                "{} was written from this project file, but its sync folder names no build to \
                 patch: a new copy is made",
                q.name
            )),
        }
    }
    let original = original(listed, imported_from);
    if let Some((q, from)) = original.zip(imported_from)
        && !q
            .path
            .as_deref()
            .is_some_and(|p| same_path(p, Path::new(from)))
    {
        notes.push(format!(
            "{} is taken as the original: its folder has the name of the one the project file \
             was imported from ({from})",
            q.name
        ));
    }
    let original_path = original.and_then(|q| q.path.clone());
    // rule 2, or else rule 4: the active project, not the original, when verify found it equal
    if let Some(a) = candidate(projects, here, imported_from).filter(|_| there.is_none()) {
        match equal {
            Some(true) => {
                there = Some(There {
                    path: a.path.clone().unwrap_or_default(),
                    name: a.name.clone(),
                    how: How::UserCopy,
                })
            }
            Some(false) => notes.push(format!(
                "{} is not this project's original nor a copy of it: a new copy is made",
                a.name
            )),
            None => notes.push(format!(
                "{} is compared with the original the project file keeps once nothing runs in \
                 SIMATIC Manager: when equal, the write can go into it",
                a.name
            )),
        }
    }
    let copy = new_copy(here, imported_from, original_path, taken);
    Choice { copy, there, notes }
}

/// The new copy beside the original, or beside the project file when the original is elsewhere.
fn new_copy(
    here: &Path,
    imported_from: Option<&str>,
    original_path: Option<String>,
    taken: &dyn Fn(&Path) -> bool,
) -> NewCopy {
    // beside the original; a folder of another PC (a relative path) is no place: beside the file
    let from = original_path
        .clone()
        .or(imported_from.filter(|f| absolute(f)).map(str::to_string));
    let (parent, stem) = match &from {
        Some(f) => {
            let cut = f.trim_end_matches(['\\', '/']);
            let stem = last(cut);
            (cut[..cut.len() - stem.len()].to_string(), stem.to_string())
        }
        None => (
            here.parent()
                .map(|p| format!("{}{}", p.display(), std::path::MAIN_SEPARATOR))
                .unwrap_or_default(),
            imported_from
                .map(|f| last(f).to_string())
                .unwrap_or_else(|| {
                    here.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                }),
        ),
    };
    // `D:\S7\` + name: the original's own separator, whatever this program runs on
    let at = |name: &str| PathBuf::from(format!("{parent}{name}"));
    let free = |name: &str| !taken(&at(name)) && !taken(&at(&format!("{name}-s7sync")));
    let name = std::iter::once(format!("{stem}_R"))
        .chain((2..).map(|n| format!("{stem}_R{n}")))
        .find(|n| free(n))
        .unwrap_or_default();
    NewCopy {
        copy_to: at(&name),
        name,
        original: original_path,
    }
}

/// What the button does: the build (with `--patch BASE` for rule 1), then the request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub target: Target,
    /// `order.txt`, or `patch.txt` for rule 1.
    pub order: &'static str,
    /// The build written into the project last: `sclbench build … --patch BASE`.
    pub base: Option<String>,
    /// The original open in the Manager: a failed block (and a `restore` line) takes its block.
    pub original: Option<String>,
    /// The project written into, as the card shows it.
    pub shown: String,
}

/// After this long without a change of the phase, its count or its item, the card says what the
/// write waits for: the daemon answers (its heartbeat comes every 2 s), the work does not move.
pub const QUIET: Duration = Duration::from_secs(20);

impl Choice {
    /// The project there when a rule found one, else the new copy.
    pub fn plan(&self) -> Plan {
        match &self.there {
            Some(t) => Plan {
                target: Target::Path {
                    path: t.path.clone(),
                },
                order: match t.how {
                    How::Changes { .. } => "patch.txt",
                    How::UserCopy => "order.txt",
                },
                base: match &t.how {
                    How::Changes { base } => Some(base.clone()),
                    How::UserCopy => None,
                },
                original: self.copy.original.clone(),
                shown: t.path.clone(),
            },
            None => self.new_copy_plan(),
        }
    }

    /// The new copy, even when a rule found a project there: the choice "make a new copy instead".
    pub fn new_copy_plan(&self) -> Plan {
        Plan {
            target: Target::Copy {
                copy_to: self.copy.copy_to.display().to_string(),
                name: self.copy.name.clone(),
            },
            order: "order.txt",
            base: None,
            original: self.copy.original.clone(),
            shown: self.copy.copy_to.display().to_string(),
        }
    }
}

impl Plan {
    /// `sclbench build`'s arguments after STORE DIR.
    pub fn build_args(&self) -> Vec<String> {
        match &self.base {
            Some(base) => vec!["--patch".into(), base.clone()],
            None => Vec::new(),
        }
    }

    /// The request of the build in `build` (its program folder `plc`) for the project file `sclb`.
    /// The steps the daemon goes through for it (`Step 4 of 6`).
    pub fn steps(&self) -> &'static [&'static str] {
        words::steps(&self.request(String::new(), String::new(), String::new()))
    }

    pub fn request(&self, sclb: String, build: String, plc: String) -> WriteBuild {
        WriteBuild {
            sclb,
            build,
            plc,
            target: self.target.clone(),
            order: self.order.into(),
            verify: true,
            original: self.original.clone(),
        }
    }
}

/// Why the write cannot start; `start`: the Start s7daemon button helps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blocked {
    pub why: String,
    pub start: bool,
}

/// the link spec's line (scenario 5) where no daemon can be: this is not the PC with STEP 7.
pub const NO_DAEMON_HERE: &str = "Writing into STEP 7 needs s7daemon on the PC with STEP 7. Here: \
    save the build folder; the VM import is in Workbench > Chain.";

/// Whether the write can start: `seen` is what the watcher saw last (none: no daemon on this
/// platform), `card` what the card shows.
pub fn blocked(seen: Option<&Seen>, has_daemon: bool, card: &Card) -> Option<Blocked> {
    let why = |why: String, start: bool| Some(Blocked { why, start });
    if !has_daemon {
        return why(NO_DAEMON_HERE.into(), false);
    }
    if matches!(card, Card::Asking { .. } | Card::Running(_)) {
        return why("the write goes on".into(), false);
    }
    match seen {
        None => why("looking for s7daemon…".into(), false),
        Some(Seen::NotRunning { can_start }) => why(
            "s7daemon does not run in this session: start it; SIMATIC Manager need only run, opening the original is not needed (the project file keeps it)".into(),
            *can_start,
        ),
        Some(Seen::Failed(e)) => why(format!("s7daemon does not answer: {e}"), false),
        Some(Seen::Other(h)) => why(
            format!("s7daemon {} is of another pack: writing is off until both are of one", h.version),
            false,
        ),
        Some(Seen::Up { projects, .. }) if !projects.manager => why(
            "SIMATIC Manager is not running: start STEP 7; opening the original is not needed (the project file keeps it)".into(),
            false,
        ),
        Some(Seen::Up { projects, .. }) => projects
            .running
            .as_ref()
            .and_then(|r| why(format!("s7daemon runs {}: wait for its end", r.what), false)),
    }
}

/// The write going on, from its events.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    pub run: String,
    pub copy: String,
    pub log: String,
    pub phase: String,
    pub done: Option<u64>,
    pub total: Option<u64>,
    pub item: Option<String>,
    pub started: Instant,
    /// When the phase, its count or its item changed last (the start, at first).
    pub changed: Instant,
    /// The steps the write goes through, as the request's mode gives them.
    pub plan: &'static [&'static str],
    /// Steps ended: name and outcome.
    pub steps: Vec<(String, String)>,
    /// The daemon's answer to Cancel.
    pub cancel: Option<String>,
}

/// What the card shows of a write going on: two bars and their words.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// `Step 4 of 6 · Import`.
    pub step: String,
    /// The whole write, 0–100: the steps ended and the count of the one going on.
    pub whole: f32,
    /// `Compiling FB12 · 34 of 103`.
    pub inner: String,
    /// The step's own bar, 0–100, when the daemon counts its items; none: an indeterminate bar.
    pub count: Option<f32>,
    /// `1 min 05 s`.
    pub elapsed: String,
    /// `waiting for STEP 7 (no news for 25 s)`, after [`QUIET`] without a change.
    pub quiet: Option<String>,
}

/// Who a write's phase waits for, for the note after [`QUIET`].
fn waits_for(phase: &str) -> &'static str {
    match phase {
        "copy" | "same" | "ledger" | "verify" => "sclbench",
        "ask" => "your choice in the conflict window",
        "before" | "sources" => "the disk",
        _ => "STEP 7",
    }
}

impl Running {
    /// The card at `now` (a pure function of the events heard and the clock, for the tests).
    pub fn view(&self, now: Instant) -> View {
        let of = self.plan.len().max(1);
        // the steps go one after the other: the one going on follows those ended
        let at = self.steps.len().min(of - 1);
        let name = self.plan.get(at).map_or("", |s| words::step(s));
        let count = match (self.done, self.total) {
            (Some(d), Some(t)) if t > 0 => Some((d.min(t) as f32) * 100.0 / t as f32),
            _ => None,
        };
        let whole = (at as f32 + count.unwrap_or(0.0) / 100.0) * 100.0 / of as f32;
        let inner = words::doing(&self.phase, self.item.as_deref(), self.done, self.total);
        let still = now.saturating_duration_since(self.changed);
        let quiet = (still >= QUIET).then(|| {
            format!(
                "waiting for {} (no news for {})",
                waits_for(&self.phase),
                elapsed(still.as_secs())
            )
        });
        View {
            step: format!("Step {} of {of} · {name}", at + 1),
            whole,
            inner,
            count,
            elapsed: elapsed(now.saturating_duration_since(self.started).as_secs()),
            quiet,
        }
    }
}

/// How the write ended, from its report.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Written {
    pub ok: bool,
    /// `written`, `failed`, `refused`, `cancelled`.
    pub end: String,
    pub summary: String,
    pub why: Option<String>,
    pub name: String,
    pub copy: String,
    pub log: String,
    pub compiled: u64,
    pub failed: Vec<String>,
    /// The compiler's first message per failed block.
    pub errors: Vec<(String, String)>,
    pub put_back: bool,
    /// `440 of 446 equal · 4 notes · 2 differ`.
    pub verify: Option<String>,
    pub differ: Vec<String>,
    pub problems: Vec<String>,
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

impl Written {
    pub fn of(report: &Value) -> Written {
        let s = |k: &str| report[k].as_str().unwrap_or_default().to_string();
        let errors = report["errors"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|e| Some((e[0].as_str()?.into(), e[1].as_str()?.into())))
                    .collect()
            })
            .unwrap_or_default();
        Written {
            ok: report["ok"].as_bool().unwrap_or(false),
            end: s("end"),
            summary: s("summary"),
            why: report["why"].as_str().map(str::to_string),
            name: s("name"),
            copy: s("copy"),
            log: s("log"),
            compiled: report["compiled"].as_u64().unwrap_or(0),
            failed: strings(&report["failed"]),
            errors,
            put_back: report["put_back"].as_bool().unwrap_or(false),
            verify: report["verify"]["line"].as_str().map(str::to_string),
            differ: strings(&report["verify"]["differ"]),
            problems: strings(&report["problems"]),
        }
    }
}

/// The card's state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Card {
    #[default]
    Idle,
    /// The build before the write, or the request sent and not answered yet: the copy and the
    /// import's log it will write.
    Asking {
        what: String,
        copy: String,
        log: String,
        /// The steps of the write it asks for.
        plan: &'static [&'static str],
    },
    Running(Running),
    /// The daemon refused at once (a target not empty, STEP 7 busy, another writer).
    Refused(String),
    Done(Written),
    /// The daemon stopped during the write: the copy may be half written.
    Lost {
        run: String,
        copy: String,
        log: String,
    },
}

impl Card {
    /// The daemon took the write as `run`; whether the card was asking for it.
    pub fn accepted(&mut self, run: String) -> bool {
        let (copy, log, plan) = match self {
            Card::Asking {
                copy, log, plan, ..
            } => (copy.clone(), log.clone(), *plan),
            _ => return false,
        };
        let now = Instant::now();
        *self = Card::Running(Running {
            run,
            copy,
            log,
            phase: "checks".into(),
            done: None,
            total: None,
            item: None,
            started: now,
            changed: now,
            plan,
            steps: Vec::new(),
            cancel: None,
        });
        true
    }

    /// One event of the daemon; one of another run is not this card's. Whether it changed.
    pub fn take(&mut self, event: &Event) -> bool {
        let lost_run = match self {
            Card::Lost { run, .. } => Some(run.clone()),
            _ => None,
        };
        if let Some(lost) = lost_run {
            if let Event::Done(Finished { run, report }) = event
                && *run == lost
            {
                *self = Card::Done(Written::of(report));
                return true;
            }
            return false;
        }
        let Card::Running(r) = self else {
            return false;
        };
        match event {
            Event::Progress(p) if p.run == r.run => {
                let news =
                    (&r.phase, r.done, r.total, &r.item) != (&p.phase, p.done, p.total, &p.item);
                if !news {
                    // the heartbeat: the daemon lives, the work stands where it stood
                    return false;
                }
                r.phase = p.phase.clone();
                (r.done, r.total, r.item) = (p.done, p.total, p.item.clone());
                r.changed = Instant::now();
            }
            Event::Step(s) if s.run == r.run => {
                r.steps.push((s.name.clone(), s.outcome.clone()));
                r.changed = Instant::now();
            }
            Event::Done(Finished { run, report }) if *run == r.run => {
                *self = Card::Done(Written::of(report))
            }
            _ => return false,
        }
        true
    }

    /// The accepted run this card follows, if any.
    pub fn running_run(&self) -> Option<&str> {
        match self {
            Card::Running(r) => Some(r.run.as_str()),
            _ => None,
        }
    }

    /// The fresh probes of an accepted run saw the daemon no longer running it: the copy may be
    /// half written and the run's `Done` was not seen. A `Done` arriving later still sets its end.
    pub fn lost(&mut self, run: &str) -> bool {
        match self {
            Card::Running(r) if r.run == run => {
                *self = Card::Lost {
                    run: r.run.clone(),
                    copy: r.copy.clone(),
                    log: r.log.clone(),
                };
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests;
