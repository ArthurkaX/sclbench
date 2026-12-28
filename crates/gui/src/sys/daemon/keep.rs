//! Keeping the original of a differing FC or FB from step 6: what is offered, the
//! confirmation texts, and the states of a dry run and a run. No window here:
//! values, each with its test, as `write.rs` beside it.

use super::status::Seen;
use crate::sys::text::elapsed;
use sclbench_cli::project::verify::accept::{BlockRow, State as AcceptState, normalize_block};
use sclbench_link::{Event, Finished, Reply};
use serde_json::Value;
use std::time::Instant;

/// What the action does to a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    /// Put the original into the written copy for the first time.
    Keep,
    /// The block already has `original kept, not in the copy yet`: put it in now.
    PutBack,
}

impl Offer {
    pub fn label(self) -> &'static str {
        match self {
            Offer::Keep => "Keep the original",
            Offer::PutBack => "Put the original back now",
        }
    }

    pub fn title(self, block: &str) -> String {
        match self {
            Offer::Keep => format!("Keep {block} as the original"),
            Offer::PutBack => format!("Put {block} back as the original"),
        }
    }

    pub fn running(self, block: &str) -> String {
        match self {
            Offer::Keep => format!("Keeping {block} as the original…"),
            Offer::PutBack => format!("Putting {block} back as the original…"),
        }
    }
}

fn code_block(name: &str) -> bool {
    let upper = name.trim().to_ascii_uppercase();
    ["FC", "FB"].iter().any(|prefix| {
        upper
            .strip_prefix(prefix)
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
    })
}

/// The action offered on `row`, if any: only a differing FC or FB, to decide,
/// accepted, or already kept. Edited, DB, UDT and OB blocks have none.
pub fn offer(row: &BlockRow) -> Option<Offer> {
    if !code_block(&row.block) {
        return None;
    }
    match row.state {
        AcceptState::ToDecide | AcceptState::Accepted => Some(Offer::Keep),
        AcceptState::Kept => Some(Offer::PutBack),
        AcceptState::Edited => None,
    }
}

/// Why keeping cannot start. `busy` is what else in this window is writing.
pub fn blocked(seen: Option<&Seen>, has_daemon: bool, busy: Option<&str>) -> Option<String> {
    if !has_daemon {
        return Some(
            "Keeping the original needs s7daemon on the PC with STEP 7; this window has no \
             s7daemon."
                .into(),
        );
    }
    if let Some(what) = busy {
        return Some(what.to_string());
    }
    match seen {
        None => Some("looking for s7daemon…".into()),
        Some(Seen::NotRunning { .. }) => {
            Some("s7daemon does not run in this session: start it, then keep the original".into())
        }
        Some(Seen::Failed(e)) => Some(format!("s7daemon does not answer: {e}")),
        Some(Seen::Other(h)) => Some(format!(
            "s7daemon {} is of another pack ({}): update both from one pack; keeping the \
             original is off until then",
            h.version,
            match h.proto {
                p if p < sclbench_link::PROTO => "too old for keeping the original",
                p if p > sclbench_link::PROTO => "newer than this window",
                _ => "another pack",
            }
        )),
        Some(Seen::Up { projects, .. }) => projects
            .running
            .as_ref()
            .map(|r| format!("s7daemon runs {}: wait for its end", r.what)),
    }
}

/// One restored source the block is cut from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceCut {
    pub source: String,
    /// `SCL` or `AWL`.
    pub kind: String,
    /// One description per removed unit.
    pub units: Vec<String>,
    /// Units left in the source after the cut.
    pub remaining: usize,
}

/// What the daemon's dry run answered: what the confirmation shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    pub block: String,
    pub copy: String,
    pub folder: String,
    pub plc: String,
    pub sources: Vec<SourceCut>,
    pub callers: Vec<String>,
    pub backup: String,
    pub warnings: Vec<String>,
    /// The plan the dry run checked; the confirmed request sends it back.
    pub fingerprint: String,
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

fn source_cuts(v: &Value) -> Vec<SourceCut> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|s| {
                    let mut units = strings(&s["units"]);
                    if units.is_empty()
                        && let Some(one) = s["unit"].as_str().filter(|u| !u.trim().is_empty())
                    {
                        units.push(one.to_string());
                    }
                    SourceCut {
                        source: s["source"].as_str().unwrap_or_default().to_string(),
                        kind: s["kind"].as_str().unwrap_or_default().to_string(),
                        units,
                        remaining: s["remaining"].as_u64().unwrap_or(0) as usize,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

impl Preview {
    /// The answer of a successful dry run; a refusal or another answer is an error text.
    pub fn of_report(report: &Value) -> Result<Preview, String> {
        if !report["ok"].as_bool().unwrap_or(false) {
            return Err(failure_of(report).full_text());
        }
        if !report["dry_run"].as_bool().unwrap_or(false) {
            return Err("the daemon answered with a keep run, not a dry run".into());
        }
        let block = report["block"].as_str().unwrap_or_default().to_string();
        if block.is_empty() {
            return Err("the daemon's dry run answer names no block".into());
        }
        let fingerprint = report["fingerprint"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        if fingerprint.trim().is_empty() {
            return Err(
                "the daemon's dry run answer names no plan fingerprint: update s7daemon and \
                 check again"
                    .into(),
            );
        }
        Ok(Preview {
            block,
            copy: report["copy"].as_str().unwrap_or_default().to_string(),
            folder: report["folder"].as_str().unwrap_or_default().to_string(),
            plc: report["plc"].as_str().unwrap_or_default().to_string(),
            sources: source_cuts(&report["sources"]),
            callers: strings(&report["callers"]),
            backup: report["backup"].as_str().unwrap_or_default().to_string(),
            warnings: strings(&report["warnings"]),
            fingerprint,
        })
    }

    /// One line per source: its name, kind, the units removed and what remains.
    pub fn source_lines(&self) -> Vec<String> {
        self.sources.iter().map(source_line).collect()
    }
}

/// `batch004 (SCL): unit 2 of 58 (lines 20-40); 57 units remain`.
pub fn source_line(src: &SourceCut) -> String {
    let units = match src.units.as_slice() {
        [] => "one unit".to_string(),
        [one] => one.clone(),
        many => many.join("; "),
    };
    let remains = match src.remaining {
        0 => "no units remain".to_string(),
        1 => "1 unit remains".to_string(),
        n => format!("{n} units remain"),
    };
    let kind = match src.kind.is_empty() {
        true => String::new(),
        false => format!(" ({})", src.kind),
    };
    format!("{}{kind}: {units} · {remains}", src.source)
}

/// The sentence above the sources.
pub const WHAT_HAPPENS: &str = "The original goes back into the written copy, its restored \
    source is removed from it, and every later build keeps it.";

/// The warning after the callers of the block.
pub const CALLERS_NOTE: &str = "these can no longer be compiled by hand in STEP 7; sclbench's \
    own writes still work";

/// `Callers: FB20, FC30 — these can no longer be compiled by hand…`, or `Callers: none`.
pub fn callers_text(callers: &[String]) -> String {
    match callers {
        [] => "Callers: none".into(),
        names => format!("Callers: {} — {CALLERS_NOTE}", names.join(", ")),
    }
}

/// The line under the action: where the backup goes.
pub fn backup_text(backup: &str) -> String {
    if backup.is_empty() {
        "Backup folder: the copy's backup folder".into()
    } else {
        format!("Backup folder (everything is put back from it if the run fails): {backup}")
    }
}

/// A failure or refusal, with the backup folder when one is known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub text: String,
    pub backup: Option<String>,
}

impl Failure {
    pub fn new(text: impl Into<String>, backup: Option<String>) -> Self {
        Failure {
            text: text.into(),
            backup: backup.filter(|b| !b.trim().is_empty()),
        }
    }

    /// The whole text, including a backup folder line if the text does not name it.
    pub fn full_text(&self) -> String {
        match &self.backup {
            Some(backup) if !self.text.contains(backup) => {
                format!("{}\nBackup folder: {backup}", self.text.trim_end())
            }
            _ => self.text.clone(),
        }
    }
}

fn backup_from_text(text: &str) -> Option<String> {
    for marker in [
        "put back the block, source and sync files from ",
        "The backup is ",
    ] {
        if let Some((_, rest)) = text.split_once(marker) {
            let take = match marker.starts_with("The backup") {
                true => rest
                    .split_once(". Later writes into this copy")
                    .map_or(rest, |x| x.0),
                false => rest.split(';').next().unwrap_or(rest),
            };
            let take = take.trim().trim_end_matches('.');
            if !take.is_empty() {
                return Some(take.to_string());
            }
        }
    }
    None
}

/// A failed keep from its report: the whole error text and the backup folder.
pub fn failure_of(report: &Value) -> Failure {
    let text = ["error", "why", "summary", "refused"]
        .into_iter()
        .find_map(|key| report[key].as_str().filter(|s| !s.trim().is_empty()))
        .unwrap_or("keep-original failed")
        .to_string();
    let backup = report["backup"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .or_else(|| backup_from_text(&text));
    Failure::new(text, backup)
}

/// How the run ended, from its report.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FinishedKeep {
    pub block: String,
    pub copy: String,
    pub summary: String,
    pub warnings: Vec<String>,
}

impl FinishedKeep {
    pub fn of_report(report: &Value) -> Self {
        let block = report["block"].as_str().unwrap_or_default().to_string();
        let copy = report["copy"].as_str().unwrap_or_default().to_string();
        let summary = report["summary"].as_str().unwrap_or_default().to_string();
        let summary = match summary.is_empty() {
            true if !block.is_empty() && !copy.is_empty() => {
                format!("{block} kept as the original in {copy}")
            }
            _ => summary,
        };
        FinishedKeep {
            block,
            copy,
            summary,
            warnings: strings(&report["warnings"]),
        }
    }
}

/// Keeping one block going on, from the daemon's events.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    /// The project file the action belongs to.
    pub sclb: String,
    pub block: String,
    pub offer: Offer,
    pub dry_run: bool,
    pub run: String,
    pub copy: String,
    /// The real backup folder, from the `backup` step (or the dry run's plan).
    pub backup: String,
    pub phase: String,
    pub item: Option<String>,
    /// Steps ended: name and outcome (the backup step's outcome is its path).
    pub steps: Vec<(String, String)>,
    pub started: Instant,
    pub changed: Instant,
}

/// What a run's card shows as it goes on.
#[derive(Clone, Debug, PartialEq)]
pub struct RunView {
    pub title: String,
    pub line: String,
    pub steps: Vec<String>,
    /// Share of the known steps ended (0–100), for the still bar.
    pub share: f32,
    pub elapsed: String,
}

/// The step words a person reads for a keep run, in order.
pub fn steps(dry_run: bool) -> &'static [&'static str] {
    match dry_run {
        true => &["check"],
        false => &[
            "backup", "source", "copy", "check", "record", "commit", "keep",
        ],
    }
}

pub fn step_label(name: &str) -> &'static str {
    match name {
        "backup" => "Backup made",
        "source" => "Restored source cut",
        "copy" => "Original copied",
        "check" => "Result checked",
        "record" => "Run recorded and verified",
        "commit" => "Sync folder committed",
        "keep" => "Keep stored",
        _ => "Step",
    }
}

impl Running {
    pub fn backup_path(&self) -> Option<String> {
        self.steps
            .iter()
            .rev()
            .find(|(name, outcome)| name == "backup" && !outcome.trim().is_empty())
            .map(|(_, outcome)| outcome.clone())
            .or_else(|| (!self.backup.is_empty()).then(|| self.backup.clone()))
    }

    pub fn view(&self, now: Instant) -> RunView {
        let title = match self.dry_run {
            true => format!("Checking whether {} can be kept…", self.block),
            false => self.offer.running(&self.block),
        };
        let line = self
            .item
            .clone()
            .unwrap_or_else(|| "waiting for s7daemon…".into());
        let shown_steps = self
            .steps
            .iter()
            .filter(|(name, _)| name != "backup")
            .map(|(name, outcome)| match outcome == "ok" {
                true => step_label(name).to_string(),
                false => format!("{}: {outcome}", step_label(name)),
            })
            .collect();
        let known = steps(self.dry_run);
        let ended = self
            .steps
            .iter()
            .filter(|(name, outcome)| {
                !outcome.trim().is_empty() && known.iter().any(|known| known == name)
            })
            .count()
            .min(known.len());
        let share = ended as f32 * 100.0 / known.len().max(1) as f32;
        RunView {
            title,
            line,
            steps: shown_steps,
            share,
            elapsed: elapsed(now.saturating_duration_since(self.started).as_secs()),
        }
    }
}

/// The keep card's state, as the daemon answers and its events arrive.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Card {
    #[default]
    Idle,
    /// The dry run request was sent; the daemon's answer is not here yet.
    Checking {
        sclb: String,
        block: String,
        offer: Offer,
    },
    /// The dry run is running; its events come as they happen.
    CheckRun(Running),
    /// The dry run passed: the confirmation in the panel.
    Confirm {
        sclb: String,
        block: String,
        offer: Offer,
        preview: Preview,
    },
    /// The dry run was refused (or failed): shown whole, nothing can be confirmed. `run` is the
    /// accepted check if it was called lost; a late `Done` still sets its true end.
    Refused {
        sclb: String,
        block: String,
        offer: Offer,
        run: String,
        text: String,
    },
    /// The user confirmed; the keep request was sent.
    Starting {
        sclb: String,
        block: String,
        offer: Offer,
        preview: Preview,
    },
    /// The keep runs; its steps come as they happen.
    Running(Running),
    /// The keep finished.
    Done {
        sclb: String,
        block: String,
        offer: Offer,
        run: String,
        finished: FinishedKeep,
    },
    /// The keep failed; the whole text is red and names the backup folder.
    Failed {
        sclb: String,
        block: String,
        offer: Offer,
        run: String,
        failure: Failure,
    },
}

impl Card {
    pub fn checking(sclb: String, block: String, offer: Offer) -> Self {
        Card::Checking { sclb, block, offer }
    }

    pub fn starting(preview: &Preview, sclb: String, block: String, offer: Offer) -> Self {
        Card::Starting {
            sclb,
            block,
            offer,
            preview: preview.clone(),
        }
    }

    /// Whether a dry run or keep is going on (other writes wait).
    pub fn active(&self) -> bool {
        matches!(
            self,
            Card::Checking { .. } | Card::CheckRun(_) | Card::Starting { .. } | Card::Running(_)
        )
    }

    /// The project file the card belongs to, if any.
    pub fn project(&self) -> Option<&str> {
        match self {
            Card::Idle => None,
            Card::Checking { sclb, .. }
            | Card::CheckRun(Running { sclb, .. })
            | Card::Confirm { sclb, .. }
            | Card::Refused { sclb, .. }
            | Card::Starting { sclb, .. }
            | Card::Running(Running { sclb, .. })
            | Card::Done { sclb, .. }
            | Card::Failed { sclb, .. } => Some(sclb),
        }
    }

    /// The daemon took the keep (or its dry run) as `run`.
    pub fn accepted(&mut self, run: String) -> bool {
        let now = Instant::now();
        match self {
            Card::Checking { sclb, block, offer } => {
                let (sclb, block, offer) = (sclb.clone(), block.clone(), *offer);
                *self = Card::CheckRun(Running {
                    sclb,
                    block,
                    offer,
                    dry_run: true,
                    run,
                    copy: String::new(),
                    backup: String::new(),
                    phase: "keep-original".into(),
                    item: None,
                    steps: Vec::new(),
                    started: now,
                    changed: now,
                });
                true
            }
            Card::Starting {
                sclb,
                block,
                offer,
                preview,
            } => {
                let (sclb, block, offer, preview) =
                    (sclb.clone(), block.clone(), *offer, preview.clone());
                *self = Card::Running(Running {
                    sclb,
                    block,
                    offer,
                    dry_run: false,
                    run,
                    copy: preview.copy.clone(),
                    backup: String::new(),
                    phase: "keep-original".into(),
                    item: None,
                    steps: Vec::new(),
                    started: now,
                    changed: now,
                });
                true
            }
            _ => false,
        }
    }

    /// One event of the daemon; one of another run is not this card's. Whether it changed.
    pub fn take(&mut self, event: &Event) -> bool {
        let lost = match self {
            Card::Refused { run, .. } if !run.is_empty() => Some((run.clone(), true, None)),
            Card::Failed { run, failure, .. } if !run.is_empty() => {
                Some((run.clone(), false, failure.backup.clone()))
            }
            _ => None,
        };
        if let Some((lost_run, was_dry, backup)) = lost {
            if let Event::Done(Finished { run, report }) = event
                && *run == lost_run
            {
                let (sclb, block, offer) = match self {
                    Card::Refused {
                        sclb, block, offer, ..
                    }
                    | Card::Failed {
                        sclb, block, offer, ..
                    } => (sclb.clone(), block.clone(), *offer),
                    _ => unreachable!("the lost run's card was read just above"),
                };
                self.finish(was_dry, backup, (sclb, block, offer), &lost_run, report);
                return true;
            }
            return false;
        }
        let Some(run) = self.running_mut() else {
            return false;
        };
        match event {
            Event::Progress(p) if p.run == run.run => {
                let news = (run.phase.as_str(), run.item.as_deref())
                    != (p.phase.as_str(), p.item.as_deref());
                if !news {
                    return false;
                }
                run.phase = p.phase.clone();
                run.item = p.item.clone();
                run.changed = Instant::now();
                true
            }
            Event::Step(s) if s.run == run.run => {
                if s.name == "backup" {
                    run.backup = s.outcome.clone();
                }
                run.steps.push((s.name.clone(), s.outcome.clone()));
                run.changed = Instant::now();
                true
            }
            Event::Done(Finished { run: done, report }) if *done == run.run => {
                let was_dry = run.dry_run;
                let backup = run.backup_path();
                let (sclb, block, offer) = (run.sclb.clone(), run.block.clone(), run.offer);
                let done = done.clone();
                self.finish(was_dry, backup, (sclb, block, offer), &done, report);
                true
            }
            _ => false,
        }
    }

    /// Puts the card at the true end of `run`, whatever state its loss had left it in.
    fn finish(
        &mut self,
        was_dry: bool,
        backup: Option<String>,
        (sclb, block, offer): (String, String, Offer),
        done: &str,
        report: &serde_json::Value,
    ) {
        if was_dry {
            match Preview::of_report(report) {
                Ok(preview) => {
                    *self = Card::Confirm {
                        sclb,
                        block: preview.block.clone(),
                        offer,
                        preview,
                    }
                }
                Err(text) => {
                    *self = Card::Refused {
                        sclb,
                        block,
                        offer,
                        run: String::new(),
                        text,
                    }
                }
            }
        } else if report["ok"].as_bool().unwrap_or(false) {
            *self = Card::Done {
                sclb,
                block,
                offer,
                run: done.to_string(),
                finished: FinishedKeep::of_report(report),
            };
        } else {
            let mut failure = failure_of(report);
            if failure.backup.is_none() {
                failure.backup = backup;
            }
            *self = Card::Failed {
                sclb,
                block,
                offer,
                run: done.to_string(),
                failure,
            };
        }
    }

    fn running_mut(&mut self) -> Option<&mut Running> {
        match self {
            Card::CheckRun(r) | Card::Running(r) => Some(r),
            _ => None,
        }
    }

    /// The daemon's answer to the request. Whether it changed the card.
    pub fn reply(&mut self, dry_run: bool, answer: Result<Reply, String>) -> bool {
        match (dry_run, &*self) {
            (true, Card::Checking { .. }) => match answer {
                Ok(Reply::Accepted(a)) => self.accepted(a.run),
                Ok(_) => {
                    self.refuse("s7daemon gave no run id for the keep-original check".into());
                    true
                }
                Err(why) => {
                    self.refuse(why);
                    true
                }
            },
            (false, Card::Starting { .. }) => match answer {
                Ok(Reply::Accepted(a)) => self.accepted(a.run),
                Ok(_) => {
                    self.fail("s7daemon gave no run id for keep-original".into(), None);
                    true
                }
                Err(why) => {
                    self.fail(why, None);
                    true
                }
            },
            _ => false,
        }
    }

    fn refuse(&mut self, text: String) {
        let next = match self {
            Card::Checking { sclb, block, offer } => {
                Some((sclb.clone(), block.clone(), *offer, String::new()))
            }
            Card::CheckRun(Running {
                sclb,
                block,
                offer,
                run,
                ..
            }) => Some((sclb.clone(), block.clone(), *offer, run.clone())),
            _ => None,
        };
        if let Some((sclb, block, offer, run)) = next {
            *self = Card::Refused {
                sclb,
                block,
                offer,
                run,
                text,
            };
        }
    }

    fn fail(&mut self, text: String, backup: Option<String>) {
        let next = match self {
            Card::Starting {
                sclb, block, offer, ..
            } => Some((sclb.clone(), block.clone(), *offer, String::new(), backup)),
            Card::Running(r) => Some((
                r.sclb.clone(),
                r.block.clone(),
                r.offer,
                r.run.clone(),
                backup.or_else(|| r.backup_path()),
            )),
            _ => None,
        };
        if let Some((sclb, block, offer, run, backup)) = next {
            *self = Card::Failed {
                sclb,
                block,
                offer,
                run,
                failure: Failure::new(text, backup),
            };
        }
    }

    /// What the watcher saw: a daemon gone. An accepted check or keep is settled only by fresh
    /// probes ([`Card::lost`]); while the request is still waiting for its answer, a watcher
    /// connection failure settles nothing — the request's own answer decides.
    pub fn seen(&mut self, seen: &Seen) -> bool {
        if !matches!(seen, Seen::NotRunning { .. } | Seen::Failed(_)) {
            return false;
        }
        let run = self.running_run().map(str::to_string);
        run.is_some_and(|run| self.lost(&run))
    }

    /// The fresh probes of an accepted run saw the daemon no longer running it: the run's `Done`
    /// was not seen, so its outcome is unknown. A `Done` arriving later still sets its true end.
    pub fn lost(&mut self, run: &str) -> bool {
        match self {
            Card::CheckRun(r) if r.run == run => {
                self.refuse(
                    "the end of the run was not seen: s7daemon is no longer running the \
                     keep-original check; nothing was written. Check that no keep-original still \
                     runs, then check again"
                        .into(),
                );
                true
            }
            Card::Running(r) if r.run == run => {
                let (copy, backup) = (r.copy.clone(), r.backup_path());
                let text = match backup.is_some() {
                    true => format!(
                        "the end of the run was not seen: s7daemon is no longer running \
                         keep-original. The written copy {copy} may be half changed. Check the \
                         written copy and the backup folder listed below, put back anything out \
                         of place, and do not write into this copy again until it is checked"
                    ),
                    false => format!(
                        "the end of the run was not seen: s7daemon is no longer running \
                         keep-original. The written copy {copy} may be half changed. Check the \
                         written copy and the backup folder beside it, put back anything out of \
                         place, and do not write into this copy again until it is checked"
                    ),
                };
                self.fail(text, backup);
                true
            }
            _ => false,
        }
    }

    /// A new card the panel scrolls into view once: its confirmation, a refusal or a failure.
    pub fn scroll_key(&self) -> Option<String> {
        match self {
            Card::Confirm { preview, .. } => {
                Some(format!("confirm:{}:{}", preview.block, preview.backup))
            }
            Card::Refused {
                block, run, text, ..
            } => Some(format!("refused:{block}:{run}:{text}")),
            Card::Failed {
                block,
                run,
                failure,
                ..
            } => Some(format!("failed:{block}:{run}:{}", failure.full_text())),
            _ => None,
        }
    }

    /// The accepted run this card follows (`CheckRun` or `Running`), if any.
    pub fn running_run(&self) -> Option<&str> {
        match self {
            Card::CheckRun(r) | Card::Running(r) => Some(r.run.as_str()),
            _ => None,
        }
    }

    /// A new dry run replaces anything but nothing starts while one is active.
    pub fn can_start(&self) -> bool {
        !self.active()
    }

    /// The keep card for `project` when it belongs to it.
    pub fn for_project<'a>(&'a self, project: &str) -> Option<&'a Card> {
        (self.project() == Some(project)).then_some(self)
    }

    /// Clears a confirmation whose block is missing from the written copy now; whether it
    /// closed. A card of another project or another state is left alone.
    pub fn close_missing(&mut self, sclb: &str, missing: &[String]) -> bool {
        let closes = match self {
            Card::Confirm {
                sclb: here, block, ..
            } => {
                here == sclb
                    && missing
                        .iter()
                        .any(|name| normalize_block(name) == normalize_block(block))
            }
            _ => false,
        };
        if closes {
            *self = Card::Idle;
        }
        closes
    }
}

/// A withdrawn keep's line: what the button did and what happens next.
pub fn withdrawn_text(block: &str) -> String {
    format!(
        "{block}: the keep was withdrawn. The restored source returns with the next write; \
         nothing was written now."
    )
}

/// The kept list's columns as plain text, for the tests: block, reason, who, when.
#[cfg(test)]
pub fn kept_line(block: &str, reason: &str, by: &str, when: &str) -> String {
    let reason = match reason.trim().is_empty() {
        true => "(no reason)".to_string(),
        false => reason.trim().to_string(),
    };
    let when = match when.trim().is_empty() {
        true => String::new(),
        false => format!(" · at {when}"),
    };
    format!("{block} · {reason} · by {by}{when}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::daemon::status::Seen;
    use sclbench_cli::project::verify::accept::{BlockRow, State as AcceptState};
    use sclbench_link::{
        Accepted, DAEMON, Event, Finished, Hello, Progress, Projects, Running as LinkRunning, Step,
    };
    use serde_json::json;

    fn row(block: &str, state: AcceptState) -> BlockRow {
        BlockRow {
            folder: "00000001".into(),
            block: block.into(),
            lines: 2,
            state,
            changed: false,
            hash: "h".into(),
            detail: "differs".into(),
            reason: None,
            by: None,
            at: None,
            original_hash: "o".into(),
            new_hash: "n".into(),
            hash_version: 1,
            fields: "MC5CODE".into(),
            original_code: String::new(),
            new_code: String::new(),
        }
    }

    fn up(running: Option<LinkRunning>) -> Seen {
        Seen::Up {
            hello: Hello::new(DAEMON, "0.3.0", 2),
            projects: Projects {
                manager: true,
                projects: Vec::new(),
                running,
            },
        }
    }

    fn preview_report() -> Value {
        json!({
            "action": "keep_original",
            "ok": true,
            "dry_run": true,
            "block": "FC100",
            "copy": r"D:\S7\Plant_R",
            "folder": "00000001",
            "plc": "PLC_1",
            "sources": [
                {
                    "source": "batch004",
                    "kind": "SCL",
                    "unit": "unit 2 of 58 (lines 20-40)",
                    "units": ["unit 2 of 58 (lines 20-40)"],
                    "remaining": 57
                }
            ],
            "callers": ["FB20", "FC30"],
            "backup": r"D:\S7\.plant_R-s7backup\keep-original-FC100-20261228-120000-0",
            "sync": r"D:\S7\Plant_R-s7sync",
            "warnings": ["watch the callers"],
            "fingerprint": "fp-1",
            "summary": "would keep FC100 in D:\\S7\\Plant_R, cutting its unit from batch004",
            "refused": null
        })
    }

    #[test]
    fn only_fc_and_fb_to_decide_accepted_or_kept_are_offered() {
        use AcceptState::*;
        assert_eq!(offer(&row("FC100", ToDecide)), Some(Offer::Keep));
        assert_eq!(offer(&row("FB20", Accepted)), Some(Offer::Keep));
        assert_eq!(offer(&row("fc100", Kept)), Some(Offer::PutBack));
        assert_eq!(offer(&row("FC100", Edited)), None);
        for name in ["DB100", "UDT20", "OB1", "FC", "FCX", "FB12A"] {
            assert_eq!(offer(&row(name, ToDecide)), None, "{name}");
        }
        assert_eq!(Offer::Keep.label(), "Keep the original");
        assert_eq!(Offer::PutBack.label(), "Put the original back now");
        assert_eq!(Offer::Keep.title("FC100"), "Keep FC100 as the original");
        assert_eq!(
            Offer::PutBack.running("FC100"),
            "Putting FC100 back as the original…"
        );
    }

    #[test]
    fn what_blocks_the_action() {
        assert!(blocked(None, false, None).unwrap().contains("no s7daemon"));
        assert_eq!(
            blocked(None, true, None).as_deref(),
            Some("looking for s7daemon…")
        );
        assert!(
            blocked(Some(&Seen::NotRunning { can_start: true }), true, None)
                .unwrap()
                .contains("start it")
        );
        assert!(
            blocked(Some(&Seen::Failed("closed".into())), true, None)
                .unwrap()
                .contains("does not answer")
        );
        let old = Seen::Other(Hello {
            proto: sclbench_link::PROTO - 1,
            ..Hello::new(DAEMON, "0.1.0", 0)
        });
        assert!(blocked(Some(&old), true, None).unwrap().contains("too old"));
        assert!(
            blocked(
                Some(&up(Some(LinkRunning {
                    what: "import".into(),
                    line: String::new(),
                    seconds: 2,
                    run: None,
                }))),
                true,
                None
            )
            .unwrap()
            .contains("wait for its end")
        );
        assert!(blocked(Some(&up(None)), true, None).is_none());
        assert_eq!(
            blocked(Some(&up(None)), true, Some("keeping the original goes on")).as_deref(),
            Some("keeping the original goes on")
        );
    }

    #[test]
    fn the_confirmation_texts() {
        let p = Preview::of_report(&preview_report()).unwrap();
        assert_eq!(p.block, "FC100");
        assert_eq!(p.callers, ["FB20", "FC30"]);
        assert_eq!(
            p.source_lines(),
            ["batch004 (SCL): unit 2 of 58 (lines 20-40) · 57 units remain"]
        );
        assert!(WHAT_HAPPENS.contains("its restored source is removed from it"));
        assert!(WHAT_HAPPENS.contains("every later build keeps it"));
        assert_eq!(
            callers_text(&p.callers),
            "Callers: FB20, FC30 — these can no longer be compiled by hand in STEP 7; sclbench's own writes still work"
        );
        assert_eq!(callers_text(&[]), "Callers: none");
        assert!(backup_text(&p.backup).contains(&p.backup));
        let one = SourceCut {
            source: "fc102".into(),
            kind: "AWL".into(),
            units: vec!["unit 1 of 1 (lines 1-4)".into()],
            remaining: 0,
        };
        assert_eq!(
            source_line(&one),
            "fc102 (AWL): unit 1 of 1 (lines 1-4) · no units remain"
        );
        let two = SourceCut {
            source: "batch001".into(),
            kind: "SCL".into(),
            units: vec!["unit 1".into(), "unit 3".into()],
            remaining: 1,
        };
        assert_eq!(
            source_line(&two),
            "batch001 (SCL): unit 1; unit 3 · 1 unit remains"
        );
    }

    #[test]
    fn a_dry_run_report_must_be_a_successful_dry_run() {
        assert_eq!(
            Preview::of_report(&json!({"ok": false, "refused": "not lifted"})),
            Err("not lifted".into())
        );
        let mut report = preview_report();
        report["dry_run"] = json!(false);
        assert!(
            Preview::of_report(&report)
                .unwrap_err()
                .contains("not a dry run")
        );
        let mut report = preview_report();
        report["block"] = json!("");
        assert!(Preview::of_report(&report).is_err());
        // a dry run answer without a plan fingerprint cannot be confirmed
        for missing in [json!(""), json!("   "), json!(null)] {
            let mut report = preview_report();
            report["fingerprint"] = missing;
            assert!(
                Preview::of_report(&report)
                    .unwrap_err()
                    .contains("fingerprint")
            );
        }
        let mut report = preview_report();
        report.as_object_mut().unwrap().remove("fingerprint");
        assert!(
            Preview::of_report(&report)
                .unwrap_err()
                .contains("fingerprint")
        );
    }

    #[test]
    fn dry_run_events_end_in_the_confirmation() {
        let mut card = Card::checking("P.sclb".into(), "FC100".into(), Offer::Keep);
        assert!(card.active());
        assert!(card.accepted("run-1".into()));
        assert!(card.active());
        let p = Event::Progress(Progress {
            run: "run-1".into(),
            phase: "keep-original".into(),
            done: None,
            total: None,
            item: Some("checking keep-original…".into()),
        });
        assert!(card.take(&p));
        assert!(!card.take(&p)); // the same news changes nothing
        let view = match &card {
            Card::CheckRun(r) => r.view(r.started),
            _ => panic!("not checking: {card:?}"),
        };
        assert_eq!(view.title, "Checking whether FC100 can be kept…");
        assert_eq!(view.line, "checking keep-original…");
        assert!(card.take(&Event::Step(Step {
            run: "run-1".into(),
            name: "check".into(),
            outcome: "ok".into(),
        })));
        assert!(card.take(&Event::Done(Finished {
            run: "run-1".into(),
            report: preview_report(),
        })));
        let Card::Confirm { block, preview, .. } = card else {
            panic!("not confirming")
        };
        assert_eq!(block, "FC100");
        assert_eq!(preview.callers, ["FB20", "FC30"]);
    }

    #[test]
    fn a_confirmation_closes_when_its_block_is_missing_now() {
        let preview = Preview::of_report(&preview_report()).unwrap();
        let mut card = Card::Confirm {
            sclb: "P.sclb".into(),
            block: "FC100".into(),
            offer: Offer::Keep,
            preview: preview.clone(),
        };
        assert!(!card.close_missing("Q.sclb", &["FC100".into()]));
        assert!(!card.close_missing("P.sclb", &["FC101".into()]));
        assert!(matches!(card, Card::Confirm { .. }));
        assert!(card.close_missing("P.sclb", &[" fc 100 ".into()]));
        assert_eq!(card, Card::Idle);
        assert!(!card.close_missing("P.sclb", &["FC100".into()]));
    }

    #[test]
    fn a_refused_dry_run_cannot_be_confirmed() {
        let mut card = Card::checking("P.sclb".into(), "FC100".into(), Offer::Keep);
        assert!(card.reply(true, Err("already kept? no: refused".into())));
        let Card::Refused { text, .. } = &card else {
            panic!("not refused")
        };
        assert!(text.contains("refused"));
        assert!(!card.active());
        // a confirmation button cannot act on a refusal
        assert!(!card.accepted("later".into()));
        // a dry run that the daemon accepted, then ended with an error report
        let mut card = Card::checking("P.sclb".into(), "FC100".into(), Offer::Keep);
        card.reply(true, Ok(Reply::Accepted(Accepted { run: "r".into() })));
        card.take(&Event::Done(Finished {
            run: "r".into(),
            report: json!({"ok": false, "dry_run": true, "error": "no sync folder"}),
        }));
        assert!(matches!(card, Card::Refused { text, .. } if text.contains("no sync folder")));
    }

    #[test]
    fn a_keep_run_shows_its_steps_and_backup_and_finishes() {
        let preview = Preview::of_report(&preview_report()).unwrap();
        let mut card = Card::starting(&preview, "P.sclb".into(), "FC100".into(), Offer::Keep);
        assert!(card.reply(
            false,
            Ok(Reply::Accepted(Accepted {
                run: "run-2".into()
            }))
        ));
        let backup_path = r"D:\S7\.plant_R-s7backup\keep-original-FC100-actual";
        assert!(card.take(&Event::Step(Step {
            run: "run-2".into(),
            name: "backup".into(),
            outcome: backup_path.into(),
        })));
        assert!(card.take(&Event::Step(Step {
            run: "run-2".into(),
            name: "source".into(),
            outcome: "ok".into(),
        })));
        assert!(card.take(&Event::Progress(Progress {
            run: "run-2".into(),
            phase: "keep-original".into(),
            done: None,
            total: None,
            item: Some("copying the original block into the copy…".into()),
        })));
        let Card::Running(r) = &card else {
            panic!("not running")
        };
        assert_eq!(r.backup_path().as_deref(), Some(backup_path));
        let view = r.view(r.started);
        assert_eq!(view.title, "Keeping FC100 as the original…");
        assert_eq!(view.line, "copying the original block into the copy…");
        assert_eq!(view.steps, ["Restored source cut"]);
        assert!((view.share - 200.0 / 7.0).abs() < 0.01, "{}", view.share);
        assert_eq!(steps(false).len(), 7);
        assert!(steps(false).contains(&"backup"));
        assert!(card.take(&Event::Done(Finished {
            run: "run-2".into(),
            report: json!({
                "ok": true,
                "dry_run": false,
                "block": "FC100",
                "copy": r"D:\S7\Plant_R",
                "summary": "FC100 kept as the original in D:\\S7\\Plant_R",
                "warnings": []
            }),
        })));
        let Card::Done { finished, .. } = &card else {
            panic!("not done: {card:?}")
        };
        assert_eq!(finished.block, "FC100");
        assert!(finished.summary.contains("kept as the original"));
        assert!(!card.active());
        // another run's events are ignored
        let mut card = Card::checking("P.sclb".into(), "FC100".into(), Offer::Keep);
        card.reply(true, Err("stop".into()));
        let before = card.clone();
        assert!(!card.take(&Event::Progress(Progress {
            run: "other".into(),
            phase: "keep-original".into(),
            done: None,
            total: None,
            item: None,
        })));
        assert_eq!(card, before);
    }

    #[test]
    fn a_failed_keep_names_its_backup_folder_and_text_is_copyable() {
        // the daemon's error report carries the backup in the text after a returned run
        let report = json!({
            "ok": false,
            "error": "copy failed; put back the block, source and sync files from D:\\S7\\backup\\keep-original-FC100-1"
        });
        let failure = failure_of(&report);
        assert_eq!(
            failure.backup.as_deref(),
            Some(r"D:\S7\backup\keep-original-FC100-1")
        );
        assert_eq!(failure.full_text(), report["error"].as_str().unwrap());
        // a failed return also names it
        let failed_return = json!({
            "ok": false,
            "error": "boom; PUTTING EVERYTHING BACK FAILED: no read. The backup is D:\\S7\\backup\\k. Later writes into this copy are refused until it is dealt with: marker"
        });
        assert_eq!(
            failure_of(&failed_return).backup.as_deref(),
            Some(r"D:\S7\backup\k")
        );
        // a report with a backup field adds the folder line to a text that does not name it
        let f = failure_of(&json!({"ok": false, "error": "refused early", "backup": r"D:\b"}));
        assert_eq!(f.full_text(), "refused early\nBackup folder: D:\\b");
        // the run fails through Done with the daemon's report
        let preview = Preview::of_report(&preview_report()).unwrap();
        let mut card = Card::starting(&preview, "P.sclb".into(), "FC100".into(), Offer::Keep);
        card.reply(false, Ok(Reply::Accepted(Accepted { run: "r".into() })));
        assert!(card.take(&Event::Step(Step {
            run: "r".into(),
            name: "backup".into(),
            outcome: "D:\\actual-backup".into(),
        })));
        assert!(card.take(&Event::Done(Finished {
            run: "r".into(),
            report: json!({"ok": false, "error": "the copy is gone"}),
        })));
        let Card::Failed { failure, .. } = &card else {
            panic!("not failed")
        };
        assert_eq!(failure.backup.as_deref(), Some("D:\\actual-backup"));
        assert!(
            failure
                .full_text()
                .contains("Backup folder: D:\\actual-backup")
        );
        assert!(failure.full_text().contains("the copy is gone"));
        // a lost daemon during the run also keeps the backup folder
        let mut card = Card::starting(&preview, "P.sclb".into(), "FC100".into(), Offer::Keep);
        card.reply(false, Ok(Reply::Accepted(Accepted { run: "r".into() })));
        card.take(&Event::Step(Step {
            run: "r".into(),
            name: "backup".into(),
            outcome: "D:\\actual-backup".into(),
        }));
        // a watcher that saw the daemon gone settles the accepted run as lost too
        assert!(card.seen(&Seen::Failed("pipe closed".into())));
        let Card::Failed { failure, .. } = &card else {
            panic!("not failed")
        };
        assert!(failure.full_text().contains("D:\\actual-backup"));
        assert!(failure.full_text().contains("may be half changed"));
        assert!(
            failure
                .full_text()
                .contains("the end of the run was not seen")
        );
    }

    #[test]
    fn an_unstarted_keep_does_not_claim_a_backup() {
        let preview = Preview::of_report(&preview_report()).unwrap();
        let mut card = Card::starting(&preview, "P.sclb".into(), "FC100".into(), Offer::Keep);
        assert!(card.reply(false, Err("wait: another writer".into())));
        let Card::Failed { failure, .. } = &card else {
            panic!("not failed")
        };
        // the response came before any run: no backup folder was made
        assert_eq!(failure.backup, None);
        assert!(failure.full_text().contains("another writer"));
        assert!(!failure.full_text().contains("Backup folder"));
        // a watcher connection failure while waiting for the answer settles nothing: the
        // request's own answer decides (accepted for the check, a refusal for the keep)
        let mut card = Card::checking("P.sclb".into(), "FC100".into(), Offer::Keep);
        assert!(!card.seen(&Seen::NotRunning { can_start: true }));
        assert!(matches!(card, Card::Checking { .. }));
        assert!(card.reply(true, Ok(Reply::Accepted(Accepted { run: "c1".into() }))));
        assert!(matches!(&card, Card::CheckRun(r) if r.run == "c1"));
        let mut card = Card::checking("P.sclb".into(), "FC100".into(), Offer::Keep);
        assert!(card.reply(true, Err("s7daemon closed the connection".into())));
        assert!(
            matches!(card, Card::Refused { text, .. } if text.contains("closed the connection"))
        );
        let mut card = Card::starting(&preview, "P.sclb".into(), "FC100".into(), Offer::Keep);
        assert!(!card.seen(&Seen::Failed("pipe closed".into())));
        assert!(matches!(card, Card::Starting { .. }));
        assert!(card.reply(false, Ok(Reply::Accepted(Accepted { run: "k1".into() }))));
        assert!(matches!(&card, Card::Running(r) if r.run == "k1"));
    }

    /// A check called lost still takes its late Done to the true end (its confirmation).
    #[test]
    fn a_late_done_after_a_lost_check_sets_its_confirmation() {
        let mut card = Card::checking("P.sclb".into(), "FC100".into(), Offer::Keep);
        assert!(card.reply(true, Ok(Reply::Accepted(Accepted { run: "c1".into() }))));
        assert!(card.lost("c1"));
        assert!(
            matches!(&card, Card::Refused { text, run, .. } if run == "c1" && text.contains("the end of the run was not seen"))
        );
        assert!(card.take(&Event::Done(Finished {
            run: "c1".into(),
            report: preview_report(),
        })));
        assert!(matches!(card, Card::Confirm { preview, .. } if preview.block == "FC100"));
    }

    #[test]
    fn kept_and_withdrawn_texts() {
        assert_eq!(
            kept_line("FC100", "why", "ann", "2026-12-28 12:00:00 +04:00"),
            "FC100 · why · by ann · at 2026-12-28 12:00:00 +04:00"
        );
        assert_eq!(
            kept_line("FC100", "", "ann", ""),
            "FC100 · (no reason) · by ann"
        );
        assert_eq!(
            withdrawn_text("FC100"),
            "FC100: the keep was withdrawn. The restored source returns with the next write; nothing was written now."
        );
    }

    #[test]
    fn a_project_scopes_the_card_and_a_start_is_refused_while_active() {
        let card = Card::checking("P.sclb".into(), "FC100".into(), Offer::Keep);
        assert!(card.for_project("P.sclb").is_some());
        assert!(card.for_project("Q.sclb").is_none());
        assert!(!card.can_start());
        assert!(Card::Idle.can_start());
        assert!(!Card::Idle.active());
    }
}
