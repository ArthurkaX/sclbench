//! The heartbeat of a write: while a step runs (a restore, a verify, STEP 7 compiling one block
//! for a minute) the run's thread sits in one call and sends nothing, and a card that hears
//! nothing looks hung. A thread beside it reads the run's meter (`progress.rs`, which the
//! operations set as they go: the patch's import per item, the sync folder's export per block)
//! and sends what changed there; with nothing new for [`EVERY`] it sends the last progress
//! again, so the other side knows the run is alive.

use crate::progress::{Meter, Reading};
use sclbench_link as link;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// At most this long between two progress events while a run goes on.
pub const EVERY: Duration = Duration::from_secs(2);
/// How often the meter is looked at: a compile takes a second or more.
pub const LOOK: Duration = Duration::from_millis(250);

/// What was sent last and when; a pure state, the clock given by the caller.
#[derive(Debug)]
pub struct Beat {
    run: String,
    last: Option<link::Progress>,
    sent_at: Option<Instant>,
    /// The meter's count of changes when it was read last (or a step sent its own progress).
    seq: u64,
}

impl Beat {
    pub fn new(run: &str) -> Beat {
        Beat {
            run: run.into(),
            last: None,
            sent_at: None,
            seq: 0,
        }
    }

    /// The run sent `p` itself at `now`, after setting the meter to the count `seq`.
    fn sent(&mut self, p: &link::Progress, now: Instant, seq: u64) {
        self.last = Some(p.clone());
        self.sent_at = Some(now);
        self.seq = seq;
    }

    /// A step's own progress `p` sent, the meter at the count `seq` after it: under the beat's
    /// lock, so a step's event and the beat's go out in the order they were made.
    pub fn send(
        beat: &Mutex<Beat>,
        p: link::Progress,
        seq: u64,
        emit: &(dyn Fn(link::Event) + Sync),
    ) {
        let mut b = beat.lock().unwrap_or_else(|e| e.into_inner());
        b.sent(&p, Instant::now(), seq);
        emit(link::Event::Progress(p));
    }

    /// What to send at `now` with the meter `reading`: its change, else the last progress
    /// again after [`EVERY`] of silence; nothing before the run's first stage.
    pub fn tick(&mut self, now: Instant, reading: &Reading) -> Option<link::Progress> {
        let quiet = self
            .sent_at
            .is_none_or(|at| now.duration_since(at) >= EVERY);
        let p = match reading.stage {
            Some(stage) if reading.seq != self.seq => link::Progress {
                run: self.run.clone(),
                phase: stage.phase.id().into(),
                done: stage.done.map(|d| d as u64),
                total: stage.total.map(|t| t as u64),
                item: reading.item.clone(),
            },
            _ if quiet => self.last.clone()?,
            _ => return None,
        };
        self.sent(&p, now, reading.seq);
        Some(p)
    }
}

/// The heartbeat's loop on its own thread: until `stop` hangs up (the run's end), the meter read
/// every [`LOOK`], what [`Beat::tick`] says sent.
pub fn run(
    beat: &Mutex<Beat>,
    meter: &Arc<Meter>,
    stop: &Receiver<()>,
    emit: &(dyn Fn(link::Event) + Sync),
) {
    while let Err(RecvTimeoutError::Timeout) = stop.recv_timeout(LOOK) {
        let reading = meter.reading();
        let mut b = beat.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = b.tick(Instant::now(), &reading) {
            // under the lock: a step's own event and the beat's go out in the order they were made
            emit(link::Event::Progress(p));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progress::{Phase, Stage};

    fn reading(phase: Phase, done: Option<usize>, item: Option<&str>, seq: u64) -> Reading {
        Reading {
            stage: Some(Stage {
                phase,
                done,
                total: done.map(|_| 3),
            }),
            item: item.map(str::to_string),
            seq,
        }
    }

    #[test]
    fn changes_then_the_same_again_every_two_seconds() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut b = Beat::new("write-1");
        // nothing before the run's first stage
        assert_eq!(b.tick(at(0), &Reading::default()), None);
        assert_eq!(b.tick(at(5000), &Reading::default()), None);
        // a step's own event: the meter it set is no news
        let own = link::Progress {
            run: "write-1".into(),
            phase: "copy".into(),
            ..Default::default()
        };
        b.sent(&own, at(0), 1);
        let copy = reading(Phase::Named("copy"), None, None, 1);
        assert_eq!(b.tick(at(250), &copy), None);
        assert_eq!(b.tick(at(1999), &copy), None);
        // two seconds of silence: the same again
        assert_eq!(b.tick(at(2000), &copy), Some(own.clone()));
        assert_eq!(b.tick(at(2250), &copy), None);
        assert_eq!(b.tick(at(4000), &copy), Some(own));
        // the operation moved the meter: sent at once, with its item
        let compiling = reading(Phase::Compile, Some(2), Some("fb5_Motor"), 4);
        let p = b.tick(at(4250), &compiling).unwrap();
        assert_eq!(
            (p.phase.as_str(), p.done, p.total, p.item.as_deref()),
            ("compile", Some(2), Some(3), Some("fb5_Motor"))
        );
        assert_eq!(b.tick(at(4500), &compiling), None);
        // the same numbers set again (the next item read back) is a change all the same
        let again = Reading {
            seq: 5,
            ..compiling.clone()
        };
        assert_eq!(b.tick(at(4750), &again), Some(p.clone()));
        assert_eq!(b.tick(at(6750), &again), Some(p));
        // the conflict window's phase goes out under its channel id
        let ask = reading(Phase::Ask, None, None, 6);
        assert_eq!(b.tick(at(7000), &ask).unwrap().phase, "ask");
    }

    #[test]
    fn the_loop_ends_with_the_run() {
        let meter = Meter::new();
        let beat = Mutex::new(Beat::new("write-2"));
        let (hang_up, stop) = std::sync::mpsc::channel::<()>();
        let sent = Mutex::new(Vec::new());
        let emit = |e: link::Event| sent.lock().unwrap().push(e);
        std::thread::scope(|scope| {
            let (beat, meter, emit) = (&beat, &meter, &emit);
            scope.spawn(move || run(beat, meter, &stop, emit));
            let _run = crate::progress::attach(meter.clone());
            let stage = Stage {
                phase: Phase::Compile,
                done: Some(1),
                total: Some(2),
            };
            crate::progress::set(stage, Some("FB1".into()));
            // seen by the loop within a few looks
            let started = Instant::now();
            while sent.lock().unwrap().is_empty() {
                assert!(started.elapsed() < Duration::from_secs(5), "no beat");
                std::thread::sleep(Duration::from_millis(20));
            }
            drop(hang_up);
        });
        let sent = sent.into_inner().unwrap();
        let link::Event::Progress(p) = &sent[0] else {
            panic!("{sent:?}")
        };
        assert_eq!((p.done, p.item.as_deref()), (Some(1), Some("FB1")));
    }
}
