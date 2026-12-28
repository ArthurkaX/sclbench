//! One shared place for the two daemon cards (`write_build` and keep-original): local request
//! generations, events that arrive before their run is accepted, and following an accepted run
//! which the daemon no longer shows as running. The daemon answers the running run's id in
//! `projects`, so a run lost with its `Done` (a disconnect, a daemon restarted between two looks)
//! is distinguished from the same run still going on.

use sclbench_link::{Event, Projects};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// How often a fresh `projects` answer is asked while a run is accepted.
pub const CHECK_EVERY: Duration = Duration::from_secs(1);
/// The pause between the two fresh answers which settle a run as no longer running.
pub const CHECK_PAUSE: Duration = Duration::from_millis(150);
/// A short grace after the second answer, for a `Done` already queued on the channel.
pub const DONE_GRACE: Duration = Duration::from_millis(150);

/// Which of the two cards a lost run belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Write,
    Keep,
}

/// A request sent to the daemon and the run it was accepted as.
///
/// The generation of a request is local to the window: a late answer of an older request is
/// noticed and dropped. While the answer is awaited, events are kept by their run id and replayed
/// when the daemon accepts that run (a fast run can publish `Done` before its `Accepted`).
#[derive(Debug, Default)]
pub struct Watch {
    next: u64,
    awaiting: Option<u64>,
    early: BTreeMap<String, Vec<Event>>,
    active: Option<String>,
    /// The accepted run settled as lost; its late `Done` still tells the true end.
    lost: Option<String>,
}

impl Watch {
    /// A new request begins; older answers are stale from now on.
    pub fn start(&mut self) -> u64 {
        self.next += 1;
        self.awaiting = Some(self.next);
        self.lost = None;
        self.next
    }

    /// Whether `generation` is the request whose answer is awaited.
    pub fn waiting(&self, generation: u64) -> bool {
        self.awaiting == Some(generation)
    }

    /// The awaiting request is refused or failed: its answer was taken.
    pub fn refused(&mut self, generation: u64) -> bool {
        if self.awaiting == Some(generation) {
            self.awaiting = None;
            true
        } else {
            false
        }
    }

    /// The daemon accepted `generation` as `run`: the events that came before this answer for
    /// that run, in the order they arrived.
    pub fn accepted(&mut self, generation: u64, run: String) -> Option<Vec<Event>> {
        if self.awaiting != Some(generation) {
            return None;
        }
        self.awaiting = None;
        self.active = Some(run.clone());
        self.lost = None;
        Some(self.early.remove(&run).unwrap_or_default())
    }

    /// One event from the daemon: returned for delivery to the card, kept for an awaited run, or
    /// ignored. Events of another run (an older or an unrelated one) are not this card's.
    pub fn event(&mut self, event: Event) -> Option<Event> {
        let run = match &event {
            Event::Progress(p) => p.run.as_str(),
            Event::Step(s) => s.run.as_str(),
            Event::Done(d) => d.run.as_str(),
            Event::State(_) => return None,
        };
        if self.active.as_deref() == Some(run) {
            if matches!(event, Event::Done(_)) {
                self.active = None;
            }
            return Some(event);
        }
        if self.lost.as_deref() == Some(run) {
            if matches!(event, Event::Done(_)) {
                self.lost = None;
                return Some(event);
            }
            return None;
        }
        if self.awaiting.is_some() {
            let entry = self.early.entry(run.to_string()).or_default();
            // after the run's Done nothing of it matters; a duplicate Done is not kept twice
            if !entry.iter().any(|e| matches!(e, Event::Done(_))) {
                entry.push(event);
                prune(&mut self.early);
            }
        }
        None
    }

    /// The accepted run `run` settled some other way than by its `Done`; whether it was active.
    pub fn clear_active(&mut self, run: &str) -> bool {
        if self.active.as_deref() == Some(run) {
            self.active = None;
            true
        } else {
            false
        }
    }

    /// The accepted run `run` was called lost; whether it was active. Its late `Done` is still
    /// delivered, once, to set the true end.
    pub fn mark_lost(&mut self, run: &str) -> bool {
        if self.active.as_deref() == Some(run) {
            self.active = None;
            self.lost = Some(run.to_string());
            true
        } else {
            false
        }
    }

    /// The accepted run still followed, if any.
    #[cfg(test)]
    pub fn active(&self) -> Option<&str> {
        self.active.as_deref()
    }
}

fn prune(early: &mut BTreeMap<String, Vec<Event>>) {
    const KEPT: usize = 32;
    while early.len() > KEPT {
        let Some(first) = early.keys().next().cloned() else {
            break;
        };
        early.remove(&first);
    }
}

/// A thread following one accepted run, stopped when its card settles or starts another.
pub struct Monitor {
    stop: Arc<AtomicBool>,
}

impl Monitor {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.stop();
    }
}

/// What a fresh `projects` answer says of the followed run: still running, clearly not (idle or
/// another run id), or not known (a timeout, an error or a busy daemon with no run id).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    Running,
    Absent,
    Unknown,
}

/// Classifies one fresh `projects` answer for `run`.
pub fn probe(answer: &Result<Projects, String>, run: &str) -> Probe {
    match answer {
        Ok(projects) => match &projects.running {
            None => Probe::Absent,
            Some(running) if running.run.as_deref() == Some(run) => Probe::Running,
            Some(running) if running.run.is_some() => Probe::Absent,
            Some(_) => Probe::Unknown,
        },
        Err(_) => Probe::Unknown,
    }
}

/// Whether a fresh `projects` answer says `run` is the daemon's run going on now.
#[cfg(test)]
pub fn shows_running(answer: &Result<Projects, String>, run: &str) -> bool {
    probe(answer, run) == Probe::Running
}

/// Asks fresh `projects` answers for `run` independently of the subscription. Only two clear
/// absent answers — `idle` or another run id — after [`CHECK_PAUSE`] settle the run as lost,
/// after [`DONE_GRACE`] for a queued `Done`. A timeout, an error or a busy daemon without a run
/// id is not known: the card goes on and the answer is asked again. The thread stops when the
/// returned monitor is dropped or stopped.
pub fn monitor<F, L>(run: String, fresh: F, lost: L) -> Monitor
where
    F: Fn() -> Result<Projects, String> + Send + 'static,
    L: FnOnce() + Send + 'static,
{
    monitor_with(run, fresh, lost, CHECK_EVERY)
}

fn monitor_with<F, L>(run: String, fresh: F, lost: L, every: Duration) -> Monitor
where
    F: Fn() -> Result<Projects, String> + Send + 'static,
    L: FnOnce() + Send + 'static,
{
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    std::thread::spawn(move || {
        let mut lost = Some(lost);
        loop {
            if stopped(&thread_stop) {
                return;
            }
            let first = probe(&fresh(), &run);
            if stopped(&thread_stop) {
                return;
            }
            match first {
                Probe::Running | Probe::Unknown => {
                    if sleep_stopped(&thread_stop, every) {
                        return;
                    }
                    continue;
                }
                Probe::Absent => {}
            }
            // Not running in the first fresh answer: pause, then ask fresh again (never the
            // subscription's cached state).
            if sleep_stopped(&thread_stop, CHECK_PAUSE) {
                return;
            }
            let second = probe(&fresh(), &run);
            if stopped(&thread_stop) {
                return;
            }
            match second {
                Probe::Absent => {}
                Probe::Running | Probe::Unknown => {
                    if sleep_stopped(&thread_stop, every) {
                        return;
                    }
                    continue;
                }
            }
            // A short grace lets a Done already queued reach the card before settling.
            if sleep_stopped(&thread_stop, DONE_GRACE) {
                return;
            }
            if !stopped(&thread_stop)
                && let Some(lost) = lost.take()
            {
                lost();
            }
            return;
        }
    });
    Monitor { stop }
}

fn stopped(stop: &AtomicBool) -> bool {
    stop.load(Ordering::Relaxed)
}

/// Sleeps at least `total`, in small steps so a stop is noticed soon; whether it was stopped.
fn sleep_stopped(stop: &AtomicBool, total: Duration) -> bool {
    let step = Duration::from_millis(10);
    let mut left = total;
    while !left.is_zero() {
        if stopped(stop) {
            return true;
        }
        let take = left.min(step);
        std::thread::sleep(take);
        left -= take;
    }
    stopped(stop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_link::{Finished, Progress, Running};
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc::channel;

    fn done(run: &str) -> Event {
        Event::Done(Finished {
            run: run.into(),
            report: serde_json::json!({"ok": true}),
        })
    }

    fn progress(run: &str) -> Event {
        Event::Progress(Progress {
            run: run.into(),
            phase: "checks".into(),
            done: None,
            total: None,
            item: None,
        })
    }

    fn project_running(run: Option<&str>) -> Projects {
        Projects {
            manager: true,
            projects: Vec::new(),
            running: run.map(|run| Running {
                what: "write".into(),
                line: String::new(),
                seconds: 1,
                run: Some(run.into()),
            }),
        }
    }

    /// A Done published before the Accepted answer is kept by run id and applied at acceptance.
    #[test]
    fn done_before_accepted() {
        let mut watch = Watch::default();
        let generation = watch.start();
        // the daemon's fast run publishes its Done before its Accepted answer reaches the card
        assert!(watch.event(done("w1")).is_none());
        assert!(watch.active().is_none());
        let events = watch.accepted(generation, "w1".into()).unwrap();
        assert_eq!(events, [done("w1")]);
        // Done was the run's end: nothing remains active afterwards
        assert!(watch.clear_active("w1"));
        assert!(watch.active().is_none());
        // an unrelated run's Done is not replayed for w1
        let mut watch = Watch::default();
        let generation = watch.start();
        assert!(watch.event(done("w0")).is_none());
        assert_eq!(
            watch.accepted(generation, "w1".into()).unwrap(),
            Vec::<Event>::new()
        );
        // a duplicate Done is kept once
        let mut watch = Watch::default();
        let generation = watch.start();
        assert!(watch.event(done("w1")).is_none());
        assert!(watch.event(done("w1")).is_none());
        assert_eq!(watch.accepted(generation, "w1".into()).unwrap().len(), 1);
    }

    /// Events of the accepted run are delivered; after its Done duplicates are ignored.
    #[test]
    fn events_follow_the_accepted_run_only() {
        let mut watch = Watch::default();
        let generation = watch.start();
        let events = watch.accepted(generation, "w1".into()).unwrap();
        assert!(events.is_empty());
        // progress before acceptance was buffered and replayed in order
        let mut watch = Watch::default();
        let generation = watch.start();
        assert!(watch.event(progress("w1")).is_none());
        assert!(watch.event(done("w1")).is_none());
        assert_eq!(
            watch.accepted(generation, "w1".into()).unwrap(),
            [progress("w1"), done("w1")]
        );
        // after acceptance, event for another run is ignored
        let mut watch = Watch::default();
        let generation = watch.start();
        watch.accepted(generation, "w1".into());
        assert!(watch.event(progress("w0")).is_none());
        assert!(matches!(
            watch.event(progress("w1")),
            Some(Event::Progress(_))
        ));
        assert!(matches!(watch.event(done("w1")), Some(Event::Done(_))));
        assert!(watch.active().is_none());
        // done after done: not delivered
        assert!(watch.event(done("w1")).is_none());
    }

    /// A reply of an older request is not taken for a newer one.
    #[test]
    fn a_late_reply_of_an_older_request_is_not_taken_for_a_newer_one() {
        let mut watch = Watch::default();
        let old = watch.start();
        let new = watch.start();
        assert!(!watch.waiting(old));
        assert!(watch.waiting(new));
        assert!(watch.accepted(old, "w1".into()).is_none());
        assert!(watch.accepted(new, "w2".into()).unwrap().is_empty());
        // a late refusal of the old request does not clear the new one
        let mut watch = Watch::default();
        let old = watch.start();
        let new = watch.start();
        assert!(!watch.refused(old));
        assert!(watch.accepted(new, "w2".into()).is_some());
        // and an accepted old run is not followed for the new request
        assert!(watch.active().is_none() || watch.active() == Some("w2"));
    }

    fn busy_without_id() -> Projects {
        Projects {
            manager: true,
            projects: Vec::new(),
            running: Some(Running {
                what: "write".into(),
                line: String::new(),
                seconds: 1,
                run: None,
            }),
        }
    }

    /// A fresh answer showing another run or none counts as absent; the answer showing the run
    /// itself keeps it alive; a timeout, an error or a busy daemon with no id is not known.
    #[test]
    fn fresh_answers_show_the_run_by_id() {
        assert!(shows_running(&Ok(project_running(Some("w1"))), "w1"));
        assert!(!shows_running(&Ok(project_running(Some("w2"))), "w1"));
        assert!(!shows_running(&Ok(project_running(None)), "w1"));
        assert!(!shows_running(&Err("gone".into()), "w1"));
        assert_eq!(
            probe(&Ok(project_running(Some("w1"))), "w1"),
            Probe::Running
        );
        assert_eq!(probe(&Ok(project_running(Some("w2"))), "w1"), Probe::Absent);
        assert_eq!(probe(&Ok(project_running(None)), "w1"), Probe::Absent);
        assert_eq!(probe(&Ok(busy_without_id()), "w1"), Probe::Unknown);
        assert_eq!(probe(&Err("timed out".into()), "w1"), Probe::Unknown);
    }

    /// Two fresh answers not showing the run settle it as lost; the second is asked fresh after
    /// a pause. A run still shown as running is not settled.
    #[test]
    fn lost_after_two_fresh_answers_not_showing_the_run() {
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = calls.clone();
        let (tx, rx) = channel();
        let monitor = monitor(
            "w1".into(),
            move || {
                seen.fetch_add(1, Ordering::SeqCst);
                Ok(project_running(Some("w2")))
            },
            move || {
                let _ = tx.send(());
            },
        );
        rx.recv_timeout(Duration::from_secs(2)).expect("lost");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        drop(monitor);
    }

    #[test]
    fn a_running_run_is_not_settled() {
        let (tx, rx) = channel();
        let monitor = monitor(
            "w1".into(),
            || Ok(project_running(Some("w1"))),
            move || {
                let _ = tx.send(());
            },
        );
        // a couple of fresh checks while it stays running
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
        drop(monitor);
    }

    /// Two timeouts are not known, not lost: the card goes on; two clear absent answers then
    /// settle it, and the run's late Done still tells the true end.
    #[test]
    fn two_timeouts_then_the_true_done() {
        let mut watch = Watch::default();
        let generation = watch.start();
        assert!(watch.accepted(generation, "w1".into()).is_some());
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = calls.clone();
        let (tx, rx) = channel();
        let monitor = monitor_with(
            "w1".into(),
            move || {
                if seen.fetch_add(1, Ordering::SeqCst) < 2 {
                    Err("timed out".into())
                } else {
                    Ok(project_running(None))
                }
            },
            move || {
                let _ = tx.send(());
            },
            Duration::from_millis(20),
        );
        rx.recv_timeout(Duration::from_secs(2)).expect("lost");
        assert!(calls.load(Ordering::SeqCst) >= 4);
        drop(monitor);
        assert!(watch.mark_lost("w1"));
        assert_eq!(watch.event(done("w1")), Some(done("w1")));
        assert!(watch.active().is_none());
        assert!(watch.event(done("w1")).is_none());
    }

    /// A busy daemon without a run id is not a clear answer: the monitor asks again and does
    /// not settle the run.
    #[test]
    fn busy_without_an_id_does_not_settle_the_run() {
        let (tx, rx) = channel();
        let monitor = monitor_with(
            "w1".into(),
            || Ok(busy_without_id()),
            move || {
                let _ = tx.send(());
            },
            Duration::from_millis(20),
        );
        assert!(rx.recv_timeout(Duration::from_millis(250)).is_err());
        drop(monitor);
    }

    #[test]
    fn a_stopped_monitor_does_not_settle_the_run() {
        let (tx, rx) = channel();
        let monitor = monitor(
            "w1".into(),
            || Ok(project_running(None)),
            move || {
                let _ = tx.send(());
            },
        );
        monitor.stop();
        assert!(rx.recv_timeout(Duration::from_millis(500)).is_err());
    }
}
