//! The watcher's thread: it looks for the daemon when asked (at the start, then every 5 s while
//! the window has the focus), and while one answers it stays subscribed, so a run's start and
//! end and a project opened in the Manager come at once. Each look ends in a `Seen` sent to the
//! window, and a write's events (`progress`, `step`, `done`) go to it as they come; nothing here
//! waits inside the window's frame.

use super::status::Seen;
use sclbench_link::{Client, Connector, Error, Event, Hello, Op, Reply};
use std::sync::mpsc::Receiver;

/// What the window asks of the watcher.
pub enum Wake {
    Look,
}

/// Looks on each `Wake` until the window is gone (`tell` false or the channel closed).
/// `can_start`: `s7daemon.exe` lies beside this program; `hear` gets a write's events.
pub fn run(
    connector: &dyn Connector,
    me: &Hello,
    wake: &Receiver<Wake>,
    can_start: &dyn Fn() -> bool,
    tell: &dyn Fn(Seen) -> bool,
    hear: &dyn Fn(Event) -> bool,
) {
    while let Ok(Wake::Look) = wake.recv() {
        // the looks asked for while the last one went on (5 s apart during a subscription) are
        // answered by this one
        while wake.try_recv().is_ok() {}
        if !look(connector, me, can_start, tell, hear) {
            return;
        }
    }
}

/// One look: hello, then for the same protocol the projects and the stream of their changes
/// until it ends. `false`: the window is gone.
pub fn look(
    connector: &dyn Connector,
    me: &Hello,
    can_start: &dyn Fn() -> bool,
    tell: &dyn Fn(Seen) -> bool,
    hear: &dyn Fn(Event) -> bool,
) -> bool {
    let gone = |e: Error| match e {
        Error::NotRunning => Seen::NotRunning {
            can_start: can_start(),
        },
        e => Seen::Failed(e.to_string()),
    };
    let mut client = match Client::connect(connector, me.clone()) {
        Ok(client) => client,
        Err(e) => return tell(gone(e)),
    };
    let hello = client.peer.clone();
    if !client.same_proto() {
        // its projects may not read as ours: what it is, and nothing more
        return tell(Seen::Other(hello));
    }
    let projects = match client.projects() {
        Ok(projects) => projects,
        Err(e) => return tell(Seen::Failed(e.to_string())),
    };
    if !tell(Seen::Up {
        hello: hello.clone(),
        projects,
    }) {
        return false;
    }
    let mut events = match client.subscribe() {
        Ok(events) => events,
        Err(e) => return tell(Seen::Failed(e.to_string())),
    };
    loop {
        match events.wait() {
            Ok(Event::State(projects)) => {
                let seen = Seen::Up {
                    hello: hello.clone(),
                    projects,
                };
                if !tell(seen) {
                    return false;
                }
            }
            Ok(event) => {
                if !hear(event) {
                    return false;
                }
            }
            // the daemon ended (or was stopped): not there until a look finds it again
            Err(_) => {
                return tell(Seen::NotRunning {
                    can_start: can_start(),
                });
            }
        }
    }
}

/// One request on a connection of its own (a write, its cancel): the answer, or why not.
pub fn call(connector: &dyn Connector, me: &Hello, op: Op) -> Result<Reply, String> {
    let mut client = Client::connect(connector, me.clone()).map_err(|e| e.to_string())?;
    client.call(op).map_err(|e| e.to_string())
}

/// One request bounded in its connect and I/O (a fresh probe): the answer, or why not.
pub fn call_within(
    connector: &dyn Connector,
    me: &Hello,
    op: Op,
    limit: std::time::Duration,
) -> Result<Reply, String> {
    let mut client =
        Client::connect_within(connector, me.clone(), limit).map_err(|e| e.to_string())?;
    client.call(op).map_err(|e| e.to_string())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use sclbench_link::transport::{SocketConnector, SocketListener};
    use sclbench_link::{DAEMON, GUI, Handler, Hub, Op, PROTO, Project, Projects, Reply, serve};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::{Sender, channel};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    /// A daemon of `proto` holding `projects`; it counts the `projects` asked.
    struct Fake {
        proto: u32,
        projects: Mutex<Projects>,
        asked: AtomicUsize,
    }

    impl Handler for Fake {
        fn hello(&self) -> Hello {
            Hello {
                proto: self.proto,
                ..Hello::new(DAEMON, "0.3.0", 5)
            }
        }
        fn call(&self, op: &Op) -> Result<Reply, String> {
            match op {
                Op::Projects => {
                    self.asked.fetch_add(1, Ordering::SeqCst);
                    Ok(Reply::Projects(self.projects.lock().unwrap().clone()))
                }
                _ => Ok(Reply::Done),
            }
        }
        fn state(&self) -> Option<Event> {
            Some(Event::State(self.projects.lock().unwrap().clone()))
        }
    }

    fn socket(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sclbench-gui-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        let _ = std::fs::remove_file(&path);
        path
    }

    fn daemon(path: &std::path::Path, proto: u32) -> (Arc<Fake>, Arc<Hub>) {
        let listener = SocketListener::bind(path).unwrap();
        let fake = Arc::new(Fake {
            proto,
            projects: Mutex::new(Projects {
                manager: true,
                projects: vec![Project {
                    name: "Plant_A_R".into(),
                    active: true,
                    ..Project::default()
                }],
                running: None,
            }),
            asked: AtomicUsize::new(0),
        });
        let hub = Arc::new(Hub::default());
        let (handler, served) = (fake.clone(), hub.clone());
        std::thread::spawn(move || serve(&listener, handler, served));
        (fake, hub)
    }

    /// The watcher on `path`, its looks asked through the sender, what it saw through the receiver.
    fn watcher(path: &std::path::Path) -> (Sender<Wake>, std::sync::mpsc::Receiver<Seen>) {
        let (wake, woken) = channel();
        let (seen, saw) = channel();
        let connector = SocketConnector(path.to_path_buf());
        std::thread::spawn(move || {
            let me = Hello::new(GUI, "0.3.0", 0);
            run(
                &connector,
                &me,
                &woken,
                &|| true,
                &|s| seen.send(s).is_ok(),
                &|_| true,
            );
        });
        (wake, saw)
    }

    fn next(saw: &std::sync::mpsc::Receiver<Seen>) -> Seen {
        saw.recv_timeout(Duration::from_secs(5))
            .expect("the watcher tells")
    }

    #[test]
    fn up_then_each_state_then_gone() {
        let path = socket("up.sock");
        let (fake, hub) = daemon(&path, PROTO);
        let (wake, saw) = watcher(&path);
        wake.send(Wake::Look).unwrap();
        let Seen::Up { hello, projects } = next(&saw) else {
            panic!("not up")
        };
        assert_eq!((hello.app.as_str(), projects.projects.len()), (DAEMON, 1));
        // the subscription's first state, then each one published
        assert!(matches!(next(&saw), Seen::Up { .. }));
        while hub.subscribers() == 0 {
            std::thread::sleep(Duration::from_millis(10));
        }
        let mut running = fake.projects.lock().unwrap().clone();
        running.running = Some(Default::default());
        hub.publish(&Event::State(running));
        let Seen::Up { projects, .. } = next(&saw) else {
            panic!("not up")
        };
        assert!(projects.running.is_some());
        drop(wake);
    }

    /// Step 1 as the daemon's answers come: the card for the project open in the Manager, then
    /// the comparison with its project file only once it is quiet, and again after an editor.
    #[test]
    fn the_card_and_the_comparison_follow_the_daemon() {
        use crate::sys::daemon::drift::{DriftWatch, Line, Next, open_state};
        use crate::sys::daemon::manager::{Card, card};
        let path = socket("step1.sock");
        let (fake, hub) = daemon(&path, PROTO);
        let folder = path.with_file_name("Plant_A_R");
        let store = path.with_file_name("Plant_A_R.sclb");
        std::fs::write(&store, "").unwrap();
        {
            let mut p = fake.projects.lock().unwrap();
            p.projects[0].path = Some(folder.display().to_string());
            // an editor is open in the Manager's session
            p.projects[0].quiet = false;
        }
        let (wake, saw) = watcher(&path);
        wake.send(Wake::Look).unwrap();
        let seen = next(&saw);
        let Card::Ready { first, .. } = card(&seen, &Hello::new(GUI, "0.3.0", 0), &|p| p.is_file())
        else {
            panic!("no card: {seen:?}")
        };
        assert_eq!(
            first.lines,
            [format!("project file {} exists: opens it", store.display())]
        );
        let projects = |seen: &Seen| match seen {
            Seen::Up { projects, .. } => Some(projects.clone()),
            _ => None,
        };
        let folder = folder.display().to_string();
        let mut drift = DriftWatch::default();
        let seen_now = |drift: &mut DriftWatch, p: Option<Projects>| {
            drift.seen(open_state(p.as_ref(), &folder))
        };
        assert_eq!(seen_now(&mut drift, projects(&seen)), Next::Redraw);
        // the subscription's first state is the same
        assert!(matches!(next(&saw), Seen::Up { .. }));
        while hub.subscribers() == 0 {
            std::thread::sleep(Duration::from_millis(10));
        }
        let publish = |quiet: bool, running: bool| {
            let mut state = fake.projects.lock().unwrap().clone();
            state.projects[0].quiet = quiet;
            state.running = running.then(Default::default);
            hub.publish(&Event::State(state));
            projects(&next(&saw))
        };
        // the editor closed: compared now
        assert_eq!(seen_now(&mut drift, publish(true, false)), Next::Start);
        drift.checked(Ok(vec!["FB5 differs".into()]));
        assert_eq!(drift.line(), Some(Line::Differs(&["FB5 differs".into()])));
        // a run of the daemon is no quiet moment, and the next quiet one compares again
        assert_eq!(seen_now(&mut drift, publish(true, true)), Next::Nothing);
        assert_eq!(seen_now(&mut drift, publish(true, false)), Next::Start);
        drift.checked(Ok(Vec::new()));
        assert!(matches!(drift.line(), Some(Line::Note(t)) if t.contains("still the one")));
        // the Manager closed the project: nothing to say
        let mut closed = fake.projects.lock().unwrap().clone();
        closed.projects.clear();
        hub.publish(&Event::State(closed));
        assert_eq!(seen_now(&mut drift, projects(&next(&saw))), Next::Redraw);
        assert_eq!(drift.line(), None);
        drop(wake);
    }

    #[test]
    fn another_protocol_is_status_only() {
        let path = socket("other.sock");
        let (fake, _hub) = daemon(&path, PROTO + 1);
        let (wake, saw) = watcher(&path);
        wake.send(Wake::Look).unwrap();
        let Seen::Other(hello) = next(&saw) else {
            panic!("not other")
        };
        assert_eq!(hello.proto, PROTO + 1);
        // nothing asked of it beyond its hello
        assert_eq!(fake.asked.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn nothing_serves() {
        let path = socket("none.sock");
        let (wake, saw) = watcher(&path);
        wake.send(Wake::Look).unwrap();
        assert_eq!(next(&saw), Seen::NotRunning { can_start: true });
        wake.send(Wake::Look).unwrap();
        assert_eq!(next(&saw), Seen::NotRunning { can_start: true });
    }
}
