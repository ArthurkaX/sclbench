use super::*;
use sclbench_link::{Hello, PROTO, Progress, Project, Running as LinkRunning, Step};
use std::path::Path;

fn project(name: &str, path: &str, active: bool, sclb: Option<&str>) -> Project {
    Project {
        name: name.into(),
        path: Some(path.into()),
        active,
        sclb: sclb.map(str::to_string),
        ..Project::default()
    }
}

fn manager(projects: Vec<Project>) -> Projects {
    Projects {
        manager: true,
        projects,
        running: None,
    }
}

const HERE: &str = r"D:\Work\plant.sclb";

#[test]
fn the_target_rules() {
    let here = Path::new(HERE);
    let from = Some(r"D:\S7\Plant_A");
    let none = |_: &Path| false;
    // rule 3: the original open, the copy beside it
    let open = manager(vec![project("Plant_A", r"D:\S7\Plant_A", true, None)]);
    let c = choose(Some(&open), here, from, &none, None);
    assert_eq!(c.copy.copy_to, PathBuf::from(r"D:\S7\Plant_A_R"));
    assert_eq!(c.copy.name, "Plant_A_R");
    assert_eq!(c.copy.original.as_deref(), Some(r"D:\S7\Plant_A"));
    assert!(c.notes.is_empty(), "{:?}", c.notes);
    // the case and the separators of the title do not count
    let lower = manager(vec![project("Plant_A", "d:/s7/plant_a/", true, None)]);
    assert!(
        choose(Some(&lower), here, from, &none, None)
            .copy
            .original
            .is_some()
    );
    // nothing open: the copy beside the folder the project file came from, no original sent
    let c = choose(Some(&manager(vec![])), here, from, &none, None);
    assert_eq!(
        (c.copy.copy_to, c.copy.original),
        (PathBuf::from(r"D:\S7\Plant_A_R"), None)
    );
    // a name taken (the folder or its sync folder): the next one
    let taken = |p: &Path| {
        let p = p.display().to_string();
        p.ends_with("Plant_A_R") || p.ends_with("Plant_A_R2-s7sync")
    };
    assert_eq!(
        choose(Some(&open), here, from, &taken, None).copy.name,
        "Plant_A_R3"
    );
    // rules 2 and 4: another project active, compared with the original kept: equal, it is
    // the target; not equal, a new copy; not compared yet, said so
    let foreign = manager(vec![
        project("Plant_X", r"D:\S7\Plant_X", true, None),
        project("Plant_A", r"D:\S7\Plant_A", false, None),
    ]);
    assert_eq!(
        candidate(Some(&foreign), here, from).map(|q| q.name.as_str()),
        Some("Plant_X")
    );
    let c = choose(Some(&foreign), here, from, &none, Some(false));
    assert_eq!(
        c.notes,
        ["Plant_X is not this project's original nor a copy of it: a new copy is made"]
    );
    assert_eq!(c.there, None);
    assert_eq!(c.copy.original.as_deref(), Some(r"D:\S7\Plant_A"));
    let c = choose(Some(&foreign), here, from, &none, None);
    assert!(
        c.notes[0].starts_with("Plant_X is compared with the original"),
        "{:?}",
        c.notes
    );
    assert_eq!(c.there, None);
    let c = choose(Some(&foreign), here, from, &none, Some(true));
    assert_eq!(
        c.there,
        Some(There {
            path: r"D:\S7\Plant_X".into(),
            name: "Plant_X".into(),
            how: How::UserCopy
        })
    );
    assert!(c.notes.is_empty(), "{:?}", c.notes);
    // the original active, one online, or the original not known yet: no candidate
    assert!(candidate(Some(&open), here, from).is_none());
    assert!(candidate(Some(&foreign), here, None).is_none());
    let mut online = foreign.clone();
    online.projects[0].online = true;
    assert!(candidate(Some(&online), here, from).is_none());
    // rule 1: a copy written from this project file, active or not, takes the changes since its
    // last build; its sync folder without a build: a new copy, said why
    let mut written = manager(vec![
        project("Plant_A", r"D:\S7\Plant_A", true, None),
        project("Plant_A_R", r"D:\S7\Plant_A_R", false, Some(HERE)),
    ]);
    written.projects[1].build = Some(r"D:\Work\plant-build".into());
    let c = choose(Some(&written), here, from, &none, Some(true));
    assert_eq!(
        c.there,
        Some(There {
            path: r"D:\S7\Plant_A_R".into(),
            name: "Plant_A_R".into(),
            how: How::Changes {
                base: r"D:\Work\plant-build".into()
            }
        })
    );
    assert!(candidate(Some(&written), here, from).is_none());
    written.projects[1].build = None;
    let c = choose(
        Some(&written),
        here,
        from,
        &|p| p.display().to_string().ends_with("_R"),
        None,
    );
    assert_eq!(c.there, None);
    assert_eq!(
        c.notes,
        [
            "Plant_A_R was written from this project file, but its sync folder names no build to \
          patch: a new copy is made"
        ]
    );
    assert_eq!(c.copy.name, "Plant_A_R2");
    // no daemon and no folder of origin: beside the project file, under its name
    let c = choose(None, Path::new("/w/plant.sclb"), None, &none, None);
    assert_eq!(c.copy.copy_to, PathBuf::from("/w/plant_R"));
    // a project file made on another PC: the original known by its folder's name, the copy
    // beside it; nothing open: beside the project file, under the original's name
    let elsewhere = Some("../../oracle/Plant_A");
    let c = choose(Some(&open), here, elsewhere, &none, None);
    assert_eq!(c.copy.copy_to, PathBuf::from(r"D:\S7\Plant_A_R"));
    assert_eq!(c.copy.original.as_deref(), Some(r"D:\S7\Plant_A"));
    assert_eq!(c.notes.len(), 1, "{:?}", c.notes);
    assert!(c.notes[0].starts_with("Plant_A is taken as the original"));
    let c = choose(
        Some(&manager(vec![])),
        Path::new("/w/plant.sclb"),
        elsewhere,
        &none,
        None,
    );
    assert_eq!(c.copy.copy_to, PathBuf::from("/w/Plant_A_R"));
}

/// What each rule's button sends: rule 1 a patch built against the last build, rule 2 the
/// order into the user's copy, rule 3 a new copy; the original always named.
#[test]
fn each_rule_its_request() {
    let here = Path::new(HERE);
    let from = Some(r"D:\S7\Plant_A");
    let none = |_: &Path| false;
    let mut listed = manager(vec![
        project("Plant_A", r"D:\S7\Plant_A", false, None),
        project("Plant_A_R", r"D:\S7\Plant_A_R", true, Some(HERE)),
    ]);
    listed.projects[1].build = Some(r"D:\Work\b".into());
    let plan = choose(Some(&listed), here, from, &none, None).plan();
    assert_eq!(plan.build_args(), ["--patch", r"D:\Work\b"]);
    let w = plan.request("s".into(), "b".into(), "PLC".into());
    assert_eq!(
        (w.target, w.order.as_str(), w.original.as_deref()),
        (
            Target::Path {
                path: r"D:\S7\Plant_A_R".into()
            },
            "patch.txt",
            Some(r"D:\S7\Plant_A")
        )
    );
    let user = manager(vec![
        project("Plant_A", r"D:\S7\Plant_A", false, None),
        project("Mine", r"D:\S7\Mine", true, None),
    ]);
    let plan = choose(Some(&user), here, from, &none, Some(true)).plan();
    assert!(plan.build_args().is_empty());
    assert_eq!(
        (plan.order, plan.shown.as_str()),
        ("order.txt", r"D:\S7\Mine")
    );
    assert!(matches!(plan.target, Target::Path { .. }));
    let plan = choose(Some(&user), here, from, &none, Some(false)).plan();
    assert_eq!(
        plan.target,
        Target::Copy {
            copy_to: r"D:\S7\Plant_A_R".into(),
            name: "Plant_A_R".into()
        }
    );
}

fn hello() -> Hello {
    Hello::new(sclbench_link::DAEMON, "0.1.0", 3)
}

#[test]
fn when_the_write_cannot_start() {
    let idle = Card::Idle;
    let up = |p: Projects| Seen::Up {
        hello: hello(),
        projects: p,
    };
    let mut busy = manager(vec![]);
    busy.running = Some(LinkRunning {
        what: "STEP 7 -> Disk of Plant_B".into(),
        ..LinkRunning::default()
    });
    let other = Hello {
        proto: PROTO + 1,
        ..hello()
    };
    let table: Vec<(Option<Seen>, bool, &str, bool)> = vec![
        (None, false, "needs s7daemon on the PC with STEP 7", false),
        (None, true, "looking for s7daemon", false),
        (
            Some(Seen::NotRunning { can_start: true }),
            true,
            "does not run",
            true,
        ),
        (
            Some(Seen::Failed("pipe".into())),
            true,
            "does not answer: pipe",
            false,
        ),
        (Some(Seen::Other(other)), true, "of another pack", false),
        (
            Some(up(Projects::default())),
            true,
            "SIMATIC Manager is not running",
            false,
        ),
        (
            Some(up(busy)),
            true,
            "runs STEP 7 -> Disk of Plant_B",
            false,
        ),
    ];
    for (seen, has, want, start) in table {
        let b = blocked(seen.as_ref(), has, &idle).expect(want);
        assert!(b.why.contains(want), "{want}: {}", b.why);
        assert_eq!(b.start, start, "{want}");
    }
    assert_eq!(blocked(Some(&up(manager(vec![]))), true, &idle), None);

    // only SIMATIC Manager running is needed: the original need not be opened
    let not_running = blocked(Some(&Seen::NotRunning { can_start: true }), true, &idle).unwrap();
    assert_eq!(
        not_running.why,
        "s7daemon does not run in this session: start it; SIMATIC Manager need only run, \
         opening the original is not needed (the project file keeps it)"
    );
    let no_manager = blocked(Some(&up(Projects::default())), true, &idle).unwrap();
    assert_eq!(
        no_manager.why,
        "SIMATIC Manager is not running: start STEP 7; opening the original is not needed \
         (the project file keeps it)"
    );
}

#[cfg(unix)]
mod on_a_fake_daemon {
    use super::*;
    use crate::sys::daemon::watch::{self, Wake};
    use sclbench_link::transport::{SocketConnector, SocketListener};
    use sclbench_link::{
        Accepted, Cancel, GUI, Handler, Hub, Op, Progress, Reply, Step, Target, WriteBuild, serve,
    };
    use std::sync::mpsc::{Receiver, channel};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    fn write_request() -> WriteBuild {
        WriteBuild {
            sclb: HERE.into(),
            build: r"D:\Work\plant-build".into(),
            plc: "PLC".into(),
            target: Target::Copy {
                copy_to: r"D:\S7\Plant_A_R".into(),
                name: "Plant_A_R".into(),
            },
            order: "order.txt".into(),
            verify: true,
            original: Some(r"D:\S7\Plant_A".into()),
        }
    }

    /// A daemon that takes one write as `w1` and refuses its cancel as the real one does while
    /// the import runs (the new short answer; an older daemon's longer one is just text too).
    struct Fake {
        asked: Mutex<Vec<WriteBuild>>,
    }

    impl Handler for Fake {
        fn hello(&self) -> Hello {
            hello()
        }
        fn call(&self, op: &Op) -> Result<Reply, String> {
            match op {
                Op::Projects => Ok(Reply::Projects(manager(vec![]))),
                Op::WriteBuild(w) => {
                    let mut asked = self.asked.lock().unwrap();
                    if !asked.is_empty() {
                        return Err("wait: s7daemon is writing Plant_A_R".into());
                    }
                    asked.push(w.clone());
                    Ok(Reply::Accepted(Accepted { run: "w1".into() }))
                }
                Op::Cancel(_) => Err(
                    "The import cannot be stopped halfway. The remaining steps will be skipped."
                        .into(),
                ),
                _ => Ok(Reply::Done),
            }
        }
        fn state(&self) -> Option<Event> {
            Some(Event::State(manager(vec![])))
        }
    }

    fn socket(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sclbench-gui-write-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        let _ = std::fs::remove_file(&path);
        path
    }

    fn heard(rx: &Receiver<Event>) -> Event {
        rx.recv_timeout(Duration::from_secs(5)).expect("an event")
    }

    #[test]
    fn the_card_follows_the_events() {
        let path = socket("write.sock");
        let listener = SocketListener::bind(&path).unwrap();
        let fake = Arc::new(Fake {
            asked: Mutex::default(),
        });
        let hub = Arc::new(Hub::default());
        let (handler, served) = (fake.clone(), hub.clone());
        std::thread::spawn(move || serve(&listener, handler, served));
        // the watcher, subscribed: the events come to `hear`
        let (wake, woken) = channel();
        let (events, rx) = channel();
        let connector = SocketConnector(path.clone());
        std::thread::spawn(move || {
            let me = Hello::new(GUI, "0.1.0", 0);
            watch::run(&connector, &me, &woken, &|| true, &|_| true, &|e| {
                events.send(e).is_ok()
            });
        });
        wake.send(Wake::Look).unwrap();
        while hub.subscribers() == 0 {
            std::thread::sleep(Duration::from_millis(10));
        }
        let me = Hello::new(GUI, "0.1.0", 0);
        let connector = SocketConnector(path.clone());
        let mut card = Card::Asking {
            what: "write".into(),
            copy: r"D:\S7\Plant_A_R".into(),
            log: r"D:\Work\plant-build\PLC\import.log".into(),
            plan: &sclbench_link::words::NEW_COPY,
        };
        let Ok(Reply::Accepted(a)) = watch::call(&connector, &me, Op::WriteBuild(write_request()))
        else {
            panic!("not accepted")
        };
        card.accepted(a.run);
        assert_eq!(fake.asked.lock().unwrap()[0], write_request());
        // a second write while one goes: refused with the daemon's words
        let again = watch::call(&connector, &me, Op::WriteBuild(write_request())).unwrap_err();
        assert_eq!(again, "wait: s7daemon is writing Plant_A_R");
        let cancel = watch::call(&connector, &me, Op::Cancel(Cancel::default())).unwrap_err();
        assert_eq!(
            cancel,
            "The import cannot be stopped halfway. The remaining steps will be skipped."
        );

        let progress = |run: &str, done| {
            Event::Progress(Progress {
                run: run.into(),
                phase: "compile".into(),
                done: Some(done),
                total: Some(446),
                item: Some("FB12".into()),
            })
        };
        hub.publish(&Event::Step(Step {
            run: "w1".into(),
            name: "copy".into(),
            outcome: "3 files".into(),
        }));
        hub.publish(&progress("w1", 120));
        // another run's progress: not this card's
        hub.publish(&progress("w0", 7));
        for _ in 0..3 {
            card.take(&heard(&rx));
        }
        let Card::Running(r) = &card else {
            panic!("not running: {card:?}")
        };
        assert_eq!(r.steps, [("copy".to_string(), "3 files".to_string())]);
        let v = r.view(r.started);
        assert_eq!(
            (v.step.as_str(), v.inner.as_str()),
            ("Step 2 of 6 · Copy", "Compiling FB12 · 120 of 446")
        );
        assert_eq!(r.copy, r"D:\S7\Plant_A_R");

        let report = serde_json::json!({"ok": false, "end": "written", "name": "Plant_A_R",
            "copy": r"D:\S7\Plant_A_R", "log": "import.log", "compiled": 444,
            "failed": ["FB12", "FC40"], "put_back": true,
            "errors": [["FB12", "E: L 3 C 1: Syntax error"]],
            "verify": {"line": "440 of 446 equal · 4 notes · 2 differ", "differ": ["FB12", "FC40"]},
            "problems": [], "summary": "PLC written"});
        hub.publish(&Event::Done(Finished {
            run: "w1".into(),
            report,
        }));
        assert!(card.take(&heard(&rx)));
        let Card::Done(w) = &card else {
            panic!("not done: {card:?}")
        };
        assert_eq!((w.compiled, w.failed.len(), w.put_back), (444, 2, true));
        assert_eq!(
            w.verify.as_deref(),
            Some("440 of 446 equal · 4 notes · 2 differ")
        );
        assert_eq!(w.errors[0].0, "FB12");
        drop(wake);
    }
}

#[test]
fn a_cancelled_write_says_written_but_not_compared() {
    let report = serde_json::json!({"ok": false, "end": "cancelled",
        "why": "written into D:\\S7\\Plant_A_R, not compared: cancelled by the user",
        "summary": "cancelled: written into D:\\S7\\Plant_A_R, not compared: cancelled by the user",
        "name": "Plant_A_R", "copy": "D:\\S7\\Plant_A_R", "log": "import.log",
        "compiled": 102, "failed": [], "put_back": false, "problems": []});
    let w = Written::of(&report);
    assert!(!w.ok);
    assert_eq!(w.end, "cancelled");
    assert_eq!(w.compiled, 102);
    assert_eq!(
        w.why.as_deref(),
        Some("written into D:\\S7\\Plant_A_R, not compared: cancelled by the user")
    );
    assert!(w.verify.is_none());
    // an older daemon's answer (before the import's cancel was remembered) reads the same way
    let old = serde_json::json!({"ok": false, "end": "cancelled", "why": "cancelled before verify",
        "summary": "cancelled: cancelled before verify", "name": "Plant_A_R",
        "copy": "D:\\S7\\Plant_A_R", "log": "import.log", "compiled": 0,
        "failed": [], "put_back": false, "problems": []});
    let old = Written::of(&old);
    assert!(!old.ok);
    assert_eq!(old.end, "cancelled");
    assert_eq!(old.why.as_deref(), Some("cancelled before verify"));
}

#[test]
fn a_daemon_gone_during_the_write_is_settled_by_fresh_checks() {
    let mut card = Card::Asking {
        what: "write".into(),
        copy: r"D:\S7\Plant_A_R".into(),
        log: "import.log".into(),
        plan: &[],
    };
    card.accepted("w1".into());
    // cached idle before or after acceptance never settles the card
    assert!(matches!(card, Card::Running(_)));
    assert!(!card.lost("other"));
    // the fresh probes of the accepted run not seeing it end it as lost
    assert!(card.lost("w1"));
    assert_eq!(
        card,
        Card::Lost {
            run: "w1".into(),
            copy: r"D:\S7\Plant_A_R".into(),
            log: "import.log".into()
        }
    );
    // a card not writing does not change
    let mut done = Card::Done(Written::default());
    assert!(!done.lost("w1"));
}

/// The card of a write going on at each state, the clock given: the step of the plan, the
/// step's count or an indeterminate bar, the time, and the note when nothing moves.
#[test]
fn the_card_of_a_write_going_on() {
    let mut card = Card::Asking {
        what: "write".into(),
        copy: r"D:\S7\Plant_A_R".into(),
        log: "import.log".into(),
        plan: &sclbench_link::words::NEW_COPY,
    };
    card.accepted("w1".into());
    let at = |card: &Card, secs: u64| {
        let Card::Running(r) = card else {
            panic!("not running: {card:?}")
        };
        r.view(r.started + Duration::from_secs(secs))
    };
    let v = at(&card, 0);
    assert_eq!(
        (v.step.as_str(), v.inner.as_str(), v.count, v.whole),
        ("Step 1 of 6 · Checks", "Checking STEP 7", None, 0.0)
    );
    assert_eq!((v.elapsed.as_str(), v.quiet), ("0 s", None));
    let step = |name: &str| {
        Event::Step(Step {
            run: "w1".into(),
            name: name.into(),
            outcome: "ok".into(),
        })
    };
    let progress = |phase: &str, done: Option<u64>, total: Option<u64>, item: Option<&str>| {
        Event::Progress(Progress {
            run: "w1".into(),
            phase: phase.into(),
            done,
            total,
            item: item.map(str::to_string),
        })
    };
    for name in ["checks", "copy", "list"] {
        assert!(card.take(&step(name)));
    }
    // the import before its first compile: counted only from there, the bar indeterminate
    assert!(card.take(&progress("prepare", None, Some(103), None)));
    let v = at(&card, 65);
    assert_eq!(
        (v.step.as_str(), v.inner.as_str(), v.count),
        ("Step 4 of 6 · Import", "Preparing the import", None)
    );
    assert_eq!(v.elapsed, "1 min 05 s");
    assert!(card.take(&progress("compile", Some(34), Some(103), Some("FB12"))));
    let v = at(&card, 66);
    assert_eq!(v.inner, "Compiling FB12 · 34 of 103");
    let count = v.count.unwrap();
    assert!((count - 33.0).abs() < 0.1, "{count}");
    assert!(
        (v.whole - (3.0 + 0.33) * 100.0 / 6.0).abs() < 0.1,
        "{}",
        v.whole
    );
    // the heartbeat: the same numbers again change nothing, and the note comes after 20 s of them
    assert!(!card.take(&progress("compile", Some(34), Some(103), Some("FB12"))));
    let Card::Running(r) = &card else {
        unreachable!()
    };
    let quiet = |secs: u64| r.view(r.changed + Duration::from_secs(secs)).quiet;
    assert_eq!(quiet(19), None);
    assert_eq!(
        quiet(25).as_deref(),
        Some("waiting for STEP 7 (no news for 25 s)")
    );
    // a phase sclbench works in, and one the daemon does not know yet: shown as it is
    assert!(card.take(&progress("verify", None, None, None)));
    let Card::Running(r) = &card else {
        unreachable!()
    };
    let v = r.view(r.changed + Duration::from_secs(90));
    assert_eq!(
        v.quiet.as_deref(),
        Some("waiting for sclbench (no news for 1 min 30 s)")
    );
    assert!(card.take(&progress("later-phase", None, None, None)));
    assert_eq!(at(&card, 0).inner, "later-phase");
    // a plan the card does not know (an older daemon's request): the steps counted all the same
    let mut odd = Card::Asking {
        what: "write".into(),
        copy: String::new(),
        log: String::new(),
        plan: &[],
    };
    odd.accepted("w2".into());
    assert_eq!(at(&odd, 0).step, "Step 1 of 1 · ");
}

#[test]
fn a_plan_lists_the_steps_of_its_mode() {
    let copy = Plan {
        target: Target::Copy {
            copy_to: r"D:\S7\A_R".into(),
            name: "A_R".into(),
        },
        order: "order.txt",
        base: None,
        original: None,
        shown: String::new(),
    };
    assert_eq!(copy.steps(), sclbench_link::words::NEW_COPY);
    let patch = Plan {
        target: Target::Path {
            path: r"D:\S7\A_R".into(),
        },
        order: "patch.txt",
        ..copy.clone()
    };
    assert_eq!(patch.steps(), sclbench_link::words::PATCH);
}
