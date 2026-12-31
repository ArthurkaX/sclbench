//! How far a run is: its phase and, where it goes item by item, the count. A run (2 on a large
//! project takes minutes) sets it on its own thread; the tray's tip, the quick window's header and
//! the console program read it from theirs. The read helper goes block by block in another
//! process: it appends a line per item to `progress.txt` in its run folder (`phase<TAB>done<TAB>
//! total`), read back while it runs; a helper that crashes leaves its last line, and a line cut in
//! the middle of its write is not read until it ends.

use std::cell::RefCell;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// The file the read helper appends its progress to, in its run folder.
pub const HELPER_FILE: &str = "progress.txt";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Reading the project's tables: what changed since the last sync.
    Snapshot,
    /// The read helper generating blocks and exporting sources.
    Generate,
    /// The write helper writing and compiling one block or source.
    Compile,
    /// The written item read back and compared.
    Verify,
    /// Files written into the sync folder.
    Write,
    /// The base (or a commit) written in git.
    Git,
    /// The run's conflicts shown, nothing written until the person answers (the conflict window
    /// may wait for minutes: the header says why the run stands still).
    Ask,
    /// A step of a write from sclbench (`write_build`): its phase id as the channel's events
    /// carry it (`copy`, `list`, `before`…).
    Named(&'static str),
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::Snapshot => "snapshot",
            Phase::Generate => "generate",
            Phase::Compile => "compile",
            Phase::Verify => "verify",
            Phase::Write => "write",
            Phase::Git => "git",
            Phase::Ask => "waiting for your choice",
            Phase::Named(id) => id,
        }
    }

    /// Its id on the channel (`link::Progress::phase`), the key of the words both sides show.
    pub fn id(self) -> &'static str {
        match self {
            Phase::Ask => "ask",
            other => other.name(),
        }
    }
}

/// A phase, with how many of how many items when it goes item by item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stage {
    pub phase: Phase,
    /// Items done; `None` while nothing counted them (the C helpers report none).
    pub done: Option<usize>,
    pub total: Option<usize>,
}

impl fmt::Display for Stage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = self.phase.name();
        match (self.done, self.total) {
            (_, Some(t)) if self.phase == Phase::Ask => write!(f, "{name} on {t} conflict(s)"),
            (Some(d), Some(t)) => write!(f, "{name} {d}/{t}"),
            (None, Some(t)) => write!(f, "{name} ({t})"),
            (Some(d), None) => write!(f, "{name} {d}"),
            (None, None) => f.write_str(name),
        }
    }
}

impl Stage {
    /// As a person reads it, with the item it is on, in the words sclbench-gui's card shows
    /// (`sclbench_link::words::doing`): `Compiling FB12 · 3 of 12`.
    pub fn words(&self, item: Option<&str>) -> String {
        let id = self.phase.id();
        match self.total {
            Some(t) if self.phase == Phase::Ask => {
                format!("{} on {t} conflict(s)", sclbench_link::words::phase(id))
            }
            _ => {
                let (done, total) = (self.done.map(|d| d as u64), self.total.map(|t| t as u64));
                sclbench_link::words::doing(id, item, done, total)
            }
        }
    }
}

/// What a meter holds: the stage, the item it is on, and how often it was set (a reader on
/// another thread sees a change by the count, the same numbers set again included).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    pub stage: Option<Stage>,
    /// The object being written or read (`FB12`, a source's name).
    pub item: Option<String>,
    pub seq: u64,
}

/// One run's progress, shared between the run's thread and those showing it.
#[derive(Debug, Default)]
pub struct Meter {
    state: Mutex<Reading>,
    finished: AtomicBool,
}

impl Meter {
    pub fn new() -> Arc<Meter> {
        Arc::new(Meter::default())
    }

    /// The stage now; `None` before the run's first.
    pub fn stage(&self) -> Option<Stage> {
        self.reading().stage
    }

    /// The stage, its item and the count of changes, read together.
    pub fn reading(&self) -> Reading {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn update(&self, f: impl FnOnce(&mut Reading)) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut s);
        s.seq += 1;
    }

    /// A new stage: the item of the last one is not this one's.
    fn set(&self, stage: Stage) {
        self.update(|s| (s.stage, s.item) = (Some(stage), None));
    }

    /// Sets both stage and item atomically (without attaching or finishing the meter).
    pub fn set_stage(&self, stage: Stage, item: Option<String>) {
        self.update(|s| (s.stage, s.item) = (Some(stage), item));
    }

    /// The helper's count, taken only while the run is in its generate phase: the read-back of
    /// one written item (phase verify) also runs the read helper, and its `1/1` is not the run's.
    fn count(&self, done: usize, total: usize) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(st) = s.stage.as_mut().filter(|st| st.phase == Phase::Generate) {
            st.done = Some(done);
            st.total = Some(total.max(done));
            s.seq += 1;
        }
    }

    /// The run ended (whatever its result).
    pub fn finish(&self) {
        self.finished.store(true, Ordering::Release);
    }

    pub fn is_finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }
}

thread_local! {
    /// The meter of the run on this thread: the operations set it without one passed down to them.
    static CURRENT: RefCell<Option<Arc<Meter>>> = const { RefCell::new(None) };
}

/// The run's meter on this thread until the guard drops; the run's end (`finish`) with it.
pub struct Attached(());

impl Drop for Attached {
    fn drop(&mut self) {
        if let Some(m) = CURRENT.with(|c| c.borrow_mut().take()) {
            m.finish();
        }
    }
}

/// Makes `meter` the one this thread's run reports to.
pub fn attach(meter: Arc<Meter>) -> Attached {
    CURRENT.with(|c| *c.borrow_mut() = Some(meter));
    Attached(())
}

fn with(f: impl FnOnce(&Meter)) {
    CURRENT.with(|c| {
        if let Some(m) = c.borrow().as_deref() {
            f(m);
        }
    });
}

/// The meter of this thread's run, for a thread that reports it while the run goes on.
pub fn meter() -> Option<Arc<Meter>> {
    CURRENT.with(|c| c.borrow().clone())
}

/// The stage of this thread's run.
pub fn current() -> Option<Stage> {
    CURRENT.with(|c| c.borrow().as_deref().and_then(Meter::stage))
}

/// A phase without a count.
pub fn phase(phase: Phase) {
    with(|m| {
        m.set(Stage {
            phase,
            done: None,
            total: None,
        })
    });
}

/// A phase with `total` items, `done` of them done (`None`: the count comes later, from a helper).
pub fn step(phase: Phase, done: Option<usize>, total: usize) {
    with(|m| {
        m.set(Stage {
            phase,
            done,
            total: Some(total),
        })
    });
}

/// Another phase on the same item: `compile 3/12` → `verify 3/12`.
pub fn switch(phase: Phase) {
    with(|m| {
        m.update(|s| {
            let (done, total) = s.stage.map_or((None, None), |s| (s.done, s.total));
            s.stage = Some(Stage { phase, done, total });
        })
    });
}

/// The item the stage is on now (`FB12`): after its `step`, which clears the last one.
pub fn item(name: &str) {
    with(|m| m.update(|s| s.item = Some(name.to_string())));
}

/// A stage and its item at once (a write's step reporting where it is).
pub fn set(stage: Stage, item: Option<String>) {
    with(|m| m.update(|s| (s.stage, s.item) = (Some(stage), item)));
}

/// A helper's count of items, as it reports it while it runs (`s7com32.exe`'s `progress` lines).
pub fn count(done: usize, total: usize) {
    with(|m| m.count(done, total));
}

/// The most progress lines in a row without a new block: a log line every 50 items or every
/// 30 s keeps a watcher that treats silence as a hang seeing that a long COM step is alive.
pub const PROGRESS_BLOCKS: usize = 50;
pub const PROGRESS_GAP: std::time::Duration = std::time::Duration::from_secs(30);

/// When a progress line is due: on the first run, after 50 items since the last line, or after
/// 30 s without one.
#[derive(Debug, Default)]
pub struct Pace {
    label: Option<&'static str>,
    done: usize,
    total: usize,
    at: Option<std::time::Instant>,
}

impl Pace {
    pub fn new() -> Pace {
        Pace::default()
    }

    /// Records `done` of `total` and says whether that item should be written to the log.
    pub fn due(
        &mut self,
        label: &'static str,
        done: usize,
        total: usize,
        now: std::time::Instant,
    ) -> bool {
        let started = self.label != Some(label) || self.total != total || done < self.done;
        if started {
            self.label = Some(label);
            self.total = total;
            self.done = 0;
            self.at = Some(now);
        }
        let gap = self
            .at
            .is_none_or(|at| now.duration_since(at) >= PROGRESS_GAP);
        let count = done >= self.done.saturating_add(PROGRESS_BLOCKS);
        if count || gap {
            self.done = done;
            self.at = Some(now);
            true
        } else {
            false
        }
    }
}

/// The read helper's progress file, read while it runs: its last complete line taken.
pub fn helper_file(text: &str) {
    if let Some((done, total)) = last_count(text) {
        count(done, total);
    }
}

/// The count of the last complete line of a helper's progress file: `generate<TAB>12<TAB>446`.
pub fn last_count(text: &str) -> Option<(usize, usize)> {
    // only lines ended by a newline: the helper may be in the middle of the last one
    let complete = &text[..text.rfind('\n')?];
    complete.lines().rev().find_map(|line| {
        let mut f = line.trim_end_matches('\r').split('\t');
        let (_, done, total) = (f.next()?, f.next()?, f.next()?);
        Some((done.trim().parse().ok()?, total.trim().parse().ok()?))
    })
}

/// The header's line of a run, in the words sclbench-gui's card shows: `running: STEP 7 → Disk
/// of plant · Reading blocks from STEP 7 · 120 of 446 · 18 s`.
pub fn running_line(what: &str, stage: Option<Stage>, item: Option<&str>, seconds: u64) -> String {
    match stage {
        Some(s) => {
            let mut words = s.words(item);
            if what.starts_with("TIA ") && s.phase == Phase::Generate {
                words = words.replacen(
                    "Reading blocks from STEP 7",
                    "Reading blocks from TIA Portal",
                    1,
                );
            }
            format!("running: {what} · {words} · {seconds} s")
        }
        None => format!("running: {what} · {seconds} s"),
    }
}

/// A run as a window shows it while it goes: what it is, since when, its meter.
#[derive(Debug, Clone)]
pub struct Live {
    pub what: String,
    pub started: Instant,
    pub meter: Arc<Meter>,
    /// The run's id (`write-…`, `keep-…`) when it has one, for the `projects` answer.
    pub run: Option<String>,
}

impl Live {
    pub fn new(what: &str) -> Live {
        Live {
            what: what.into(),
            started: Instant::now(),
            meter: Meter::new(),
            run: None,
        }
    }

    /// The same live run, with the id the channel accepted it as.
    pub fn with_run(mut self, run: &str) -> Live {
        self.run = Some(run.into());
        self
    }

    pub fn seconds(&self) -> u64 {
        self.started.elapsed().as_secs()
    }

    /// The header's line now.
    pub fn line(&self) -> String {
        let r = self.meter.reading();
        running_line(&self.what, r.stage, r.item.as_deref(), self.seconds())
    }

    /// The icon's tip now: `s7daemon: STEP 7 → Disk of plant · Reading blocks from STEP 7
    /// 120/446 · 18 s`.
    pub fn tip(&self) -> String {
        let line = self.line();
        format!(
            "s7daemon: {}",
            line.strip_prefix("running: ").unwrap_or(&line)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_lines() {
        let table: [(&str, Option<(usize, usize)>); 8] = [
            ("", None),
            ("generate\t1\t446", None),
            ("generate\t1\t446\n", Some((1, 446))),
            ("generate\t1\t446\ngenerate\t2\t44", Some((1, 446))),
            ("generate\t1\t446\r\ngenerate\t2\t446\r\n", Some((2, 446))),
            ("generate\t1\t446\nretry\t0\t3\n", Some((0, 3))),
            ("generate\t7\t9\ngarbage\n", Some((7, 9))),
            ("generate\tx\t9\n", None),
        ];
        for (text, want) in table {
            assert_eq!(last_count(text), want, "{text:?}");
        }
    }

    #[test]
    fn stages_as_text() {
        let s = |phase, done, total| Stage { phase, done, total };
        let table = [
            (s(Phase::Generate, Some(120), Some(446)), "generate 120/446"),
            (s(Phase::Generate, None, Some(446)), "generate (446)"),
            (s(Phase::Compile, Some(3), None), "compile 3"),
            (s(Phase::Git, None, None), "git"),
            (
                s(Phase::Ask, None, Some(3)),
                "waiting for your choice on 3 conflict(s)",
            ),
        ];
        for (stage, want) in table {
            assert_eq!(stage.to_string(), want);
        }
        assert_eq!(
            running_line("STEP 7 → Disk of plant", Some(table[0].0), None, 18),
            "running: STEP 7 → Disk of plant · Reading blocks from STEP 7 · 120 of 446 · 18 s"
        );
        // a write's step: the words of sclbench-gui's card
        let copy = s(Phase::Named("copy"), None, None);
        assert_eq!(copy.to_string(), "copy");
        assert_eq!(copy.words(None), "Laying out the copy");
        assert_eq!(
            s(Phase::Compile, Some(3), Some(12)).words(Some("FB12")),
            "Compiling FB12 · 3 of 12"
        );
        assert_eq!(
            s(Phase::Ask, None, Some(2)).words(None),
            "Waiting for your choice on 2 conflict(s)"
        );
        assert_eq!(
            running_line("Commit of plant", None, None, 0),
            "running: Commit of plant · 0 s"
        );
    }

    #[test]
    fn a_run_on_its_thread() {
        let meter = Meter::new();
        let m = meter.clone();
        std::thread::spawn(move || {
            let _run = attach(m);
            phase(Phase::Snapshot);
            step(Phase::Generate, None, 446);
            helper_file("generate\t120\t446\n");
            step(Phase::Compile, Some(1), 2);
            switch(Phase::Verify);
            // a read-back's helper does not count over the run's own phase
            helper_file("generate\t1\t1\n");
        })
        .join()
        .unwrap();
        assert_eq!(
            meter.stage(),
            Some(Stage {
                phase: Phase::Verify,
                done: Some(1),
                total: Some(2)
            })
        );
        assert!(meter.is_finished());
        // a thread without a run: nothing to report to, nothing breaks
        phase(Phase::Git);
        helper_file("generate\t1\t1\n");
    }

    #[test]
    fn the_helper_counts_its_phase() {
        let meter = Meter::new();
        let _run = attach(meter.clone());
        step(Phase::Generate, None, 10);
        helper_file("generate\t3\t9\n");
        assert_eq!(meter.stage().unwrap().to_string(), "generate 3/9");
        // a count past the total stretches it: the helper found more items than were asked for
        helper_file("generate\t3\t9\ngenerate\t12\t9\n");
        assert_eq!(meter.stage().unwrap().to_string(), "generate 12/12");
    }

    #[test]
    fn the_item_and_the_count_of_changes() {
        let meter = Meter::new();
        let _run = attach(meter.clone());
        assert!(Arc::ptr_eq(&super::meter().unwrap(), &meter));
        step(Phase::Compile, Some(1), 3);
        item("fb5_Motor");
        let r = meter.reading();
        assert_eq!((r.item.as_deref(), r.seq), (Some("fb5_Motor"), 2));
        // the same item, another phase: the item stays
        switch(Phase::Verify);
        assert_eq!(meter.reading().item.as_deref(), Some("fb5_Motor"));
        // a new stage clears it; the same numbers set again still count as news
        step(Phase::Compile, Some(2), 3);
        step(Phase::Compile, Some(2), 3);
        let r = meter.reading();
        assert_eq!((r.item, r.seq), (None, 5));
        // the helper's count is no news outside its phase
        helper_file("generate\t1\t1\n");
        assert_eq!(meter.reading().seq, 5);
    }
}

#[cfg(test)]
mod pace_tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn progress_lines_come_every_fifty_blocks_or_every_thirty_seconds() {
        let t = Instant::now();
        let mut pace = Pace::new();
        assert!(!pace.due("template", 1, 1342, t));
        assert!(!pace.due("template", 49, 1342, t));
        assert!(pace.due("template", 50, 1342, t));
        assert!(!pace.due("template", 51, 1342, t));
        assert!(pace.due("template", 52, 1342, t + Duration::from_secs(30)));
        assert!(!pace.due("template", 60, 1342, t + Duration::from_secs(31)));
        assert!(!pace.due("template", 100, 1342, t + Duration::from_secs(31)));
        assert!(pace.due("template", 102, 1342, t + Duration::from_secs(31)));
        assert!(pace.due("template", 110, 1342, t + Duration::from_secs(61)));
        // a new phase or a restarted count is a new run, not a jump backwards
        assert!(!pace.due("download", 1, 20, t + Duration::from_secs(62)));
        assert!(pace.due("download", 50, 1342, t + Duration::from_secs(62)));
        assert!(!pace.due("template", 1, 1342, t + Duration::from_secs(63)));
        assert!(pace.due("template", 50, 1342, t + Duration::from_secs(63)));
    }

    #[test]
    fn tia_generate_line_names_tia_portal() {
        let stage = Stage {
            phase: Phase::Generate,
            done: Some(12),
            total: Some(40),
        };
        assert_eq!(
            running_line("TIA export of plant", Some(stage), Some("FC1"), 5),
            "running: TIA export of plant · Reading blocks from TIA Portal FC1 · 12 of 40 · 5 s"
        );
        assert_eq!(
            running_line("STEP 7 → Disk of plant", Some(stage), Some("FC1"), 5),
            "running: STEP 7 → Disk of plant · Reading blocks from STEP 7 FC1 · 12 of 40 · 5 s"
        );
    }
}
