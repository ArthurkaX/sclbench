//! The messages on the wire, and both sides over a Unix socket.

use crate::frame::{self, MAX_LINE};
use crate::msg::{RawResponse, Request, Response, from_server};
use crate::transport::{Listener as _, SocketConnector, SocketListener};
use crate::*;
use serde_json::{Value, json};
use std::io::{BufReader, Cursor, Write as _};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};

fn projects() -> Projects {
    Projects {
        manager: true,
        projects: vec![
            Project {
                name: "Plant_A_R".into(),
                path: Some(r"D:\S7\Plant_A_R".into()),
                online: false,
                active: true,
                program: Some(Program {
                    name: "S7 Program(1)".into(),
                    parent: "CPU 315-2 DP".into(),
                }),
                selected: vec!["FB110".into()],
                sync: Some(r"D:\S7\Plant_A_R-s7sync".into()),
                sclb: Some(r"D:\S7\Plant_A.sclb".into()),
                build: Some(r"D:\Work\plant-build".into()),
                changed: Some(1),
                quiet: true,
            },
            Project {
                name: "Plant_B".into(),
                ..Project::default()
            },
        ],
        running: Some(Running {
            what: "STEP 7 -> Disk of Plant_A_R".into(),
            line: "running: STEP 7 -> Disk of Plant_A_R · generate 120/446 · 18 s".into(),
            seconds: 18,
            run: Some("write-20261210-140200-0".into()),
        }),
    }
}

fn ops() -> Vec<Op> {
    vec![
        Op::Hello(Hello::new("sclbench-gui", "0.1.0", 3)),
        Op::Projects,
        Op::WriteBuild(WriteBuild {
            sclb: r"D:\S7\Plant_A.sclb".into(),
            build: r"D:\S7\Plant_A-build".into(),
            plc: "PLC".into(),
            target: Target::Copy {
                copy_to: r"D:\S7\Plant_A_R".into(),
                name: "Plant_A_R".into(),
            },
            order: "order.txt".into(),
            verify: true,
            original: Some(r"D:\S7\Plant_A".into()),
        }),
        Op::WriteBuild(WriteBuild {
            sclb: "a.sclb".into(),
            build: "b".into(),
            plc: "PLC".into(),
            target: Target::Path {
                path: r"D:\S7\Plant_A_R".into(),
            },
            order: "patch.txt".into(),
            verify: false,
            original: None,
        }),
        Op::KeepOriginal(KeepOriginal {
            sclb: r"D:\S7\Plant_A.sclb".into(),
            block: "FC100".into(),
            reason: "old logic".into(),
            plc: Some("PLC".into()),
            dry_run: false,
            fingerprint: Some("fp-1".into()),
        }),
        Op::KeepOriginal(KeepOriginal {
            sclb: r"D:\S7\Plant_A.sclb".into(),
            block: "FC100".into(),
            reason: String::new(),
            plc: None,
            dry_run: true,
            fingerprint: None,
        }),
        Op::Cancel(Cancel { run: None }),
        Op::Cancel(Cancel {
            run: Some("20261210-140200".into()),
        }),
        Op::Show(Show::default()),
        Op::Show(Show {
            project: Some(r"D:\S7\Plant_B".into()),
        }),
        Op::Subscribe,
        Op::Open(Open {
            path: Some(r"D:\S7\Plant_A.sclb".into()),
            block: Some("FB110".into()),
        }),
        Op::Open(Open::default()),
        Op::Menu(Menu {
            which: MenuFor::Manager,
        }),
        Op::Menu(Menu {
            which: MenuFor::Tray,
        }),
        Op::Choose(Choose {
            id: Some(100),
            key: None,
            dry_run: false,
        }),
        Op::Choose(Choose {
            id: None,
            key: Some("1".into()),
            dry_run: true,
        }),
    ]
}

/// A value through one line of text and back.
fn through_a_line(value: &Value) -> Value {
    let mut bytes = Vec::new();
    frame::write(&mut bytes, value).unwrap();
    assert_eq!(bytes.iter().filter(|&&b| b == b'\n').count(), 1);
    frame::read(&mut Cursor::new(bytes)).unwrap()
}

#[test]
fn every_request_round_trips() {
    for (i, op) in ops().into_iter().enumerate() {
        let request = Request {
            id: i as u64 + 1,
            op,
        };
        let back = Request::from_value(through_a_line(&request.to_value())).unwrap();
        assert_eq!(back, request);
    }
    // the spelling on the wire is the spec's (SPEC 3.3)
    assert_eq!(
        Request {
            id: 7,
            op: Op::Show(Show::default())
        }
        .to_value(),
        json!({"id":7,"op":"show","project":null})
    );
    assert_eq!(
        Request {
            id: 1,
            op: Op::Projects
        }
        .to_value(),
        json!({"id":1,"op":"projects"})
    );
}

#[test]
fn every_reply_and_event_round_trips() {
    let replies = [
        ("hello", Reply::Hello(Hello::new("s7daemon", "0.1.0", 7200))),
        ("projects", Reply::Projects(projects())),
        ("projects", Reply::Projects(Projects::default())),
        (
            "write_build",
            Reply::Accepted(Accepted {
                run: "20261210-140200".into(),
            }),
        ),
        (
            "keep_original",
            Reply::Accepted(Accepted {
                run: "keep-20261210-140200".into(),
            }),
        ),
        ("show", Reply::Done),
        ("subscribe", Reply::Done),
        ("open", Reply::Done),
        ("cancel", Reply::Done),
        (
            "menu",
            Reply::Menu(MenuReply {
                lines: vec![
                    MenuLine {
                        id: Some(100),
                        key: Some("1".into()),
                        text: "&1  Disk -> STEP 7 (1 changed)".into(),
                        enabled: Some(true),
                        project: Some("Plant_A_R".into()),
                        kind: MenuKind::Entry,
                        ..MenuLine::default()
                    },
                    MenuLine {
                        text: "Running: Commit of Plant_A_R · 2 s".into(),
                        kind: MenuKind::Note,
                        ..MenuLine::default()
                    },
                    MenuLine {
                        text: "Plant_B — D:\\S7\\Plant_B".into(),
                        project: Some("Plant_B".into()),
                        submenu: vec![MenuLine {
                            id: Some(104),
                            key: Some("3".into()),
                            text: "Compare".into(),
                            enabled: Some(true),
                            project: Some("Plant_B".into()),
                            kind: MenuKind::Entry,
                            ..MenuLine::default()
                        }],
                        kind: MenuKind::Submenu,
                        ..MenuLine::default()
                    },
                ],
            }),
        ),
        (
            "choose",
            Reply::Chosen(Chosen {
                run: Some("Disk -> STEP 7 of Plant_A_R".into()),
                command: "Disk -> STEP 7".into(),
                project: Some("Plant_A_R".into()),
                checks: vec![],
                dry_run: false,
            }),
        ),
        (
            "choose",
            Reply::Chosen(Chosen {
                run: None,
                command: "Disk -> STEP 7".into(),
                project: Some("Plant_A_R".into()),
                checks: vec!["s7daemon-write free".into()],
                dry_run: true,
            }),
        ),
    ];
    for (op, reply) in replies {
        let response = Response {
            id: 3,
            result: Ok(reply),
        };
        let raw = from_server(through_a_line(&response.to_value()))
            .unwrap()
            .unwrap();
        assert_eq!(raw.reply(op).unwrap(), response, "{op}");
    }
    let refused = Response {
        id: 4,
        result: Err("wait: s7daemon is writing Plant_A".into()),
    };
    let raw = from_server(through_a_line(&refused.to_value()))
        .unwrap()
        .unwrap();
    assert_eq!(raw.reply("show").unwrap(), refused);

    let events = [
        Event::State(projects()),
        Event::Progress(Progress {
            run: "r".into(),
            phase: "compile".into(),
            done: Some(120),
            total: Some(446),
            item: Some("FB12".into()),
        }),
        Event::Step(Step {
            run: "r".into(),
            name: "symbols".into(),
            outcome: "verified".into(),
        }),
        Event::Done(Finished {
            run: "r".into(),
            report: json!({"action":"write","ok":true,"items":[],"problems":[]}),
        }),
    ];
    for event in events {
        let back = from_server(through_a_line(&event.to_value())).unwrap();
        assert_eq!(back, Err(event));
    }
}

#[test]
fn an_older_side_reads_what_it_knows() {
    // a field this side does not know is skipped, one it lacks takes its default
    let line = json!({"id":2,"ok":true,"manager":true,"projects":[{"name":"P","colour":"red"}],
                      "queue":3});
    let raw: RawResponse = from_server(line).unwrap().unwrap();
    let Reply::Projects(p) = raw.reply("projects").unwrap().result.unwrap() else {
        panic!("projects")
    };
    assert_eq!(p.projects[0].name, "P");
    assert_eq!(p.projects[0].path, None);
    assert!(p.running.is_none());
}

#[test]
fn lines_cut_or_too_long() {
    // the stream ends inside a line
    let err = frame::read(&mut Cursor::new(b"{\"id\":1,\"op\"".to_vec())).unwrap_err();
    assert!(matches!(err, Error::Truncated(12)), "{err:?}");
    // at a line's end
    let err = frame::read(&mut Cursor::new(Vec::new())).unwrap_err();
    assert!(matches!(err, Error::Closed), "{err:?}");
    // a CRLF line reads as the same message
    let v = frame::read(&mut Cursor::new(
        b"{\"id\":1,\"op\":\"projects\"}\r\n".to_vec(),
    ))
    .unwrap();
    assert_eq!(Request::from_value(v).unwrap().op, Op::Projects);
    // longer than allowed: refused before it is read whole
    let mut long = vec![b'"'; MAX_LINE + 10];
    long.push(b'\n');
    let err = frame::read(&mut BufReader::with_capacity(4096, Cursor::new(long))).unwrap_err();
    assert!(matches!(err, Error::TooLong(_)), "{err:?}");
    // not JSON
    let err = frame::read(&mut Cursor::new(b"hello\n".to_vec())).unwrap_err();
    assert!(matches!(err, Error::Message(_)), "{err:?}");
}

#[test]
fn unknown_and_malformed_requests() {
    let err = Request::from_value(json!({"id":9,"op":"frobnicate"})).unwrap_err();
    assert!(
        matches!(&err, Error::UnknownOp { id: 9, op } if op == "frobnicate"),
        "{err:?}"
    );
    for bad in [
        json!({"op":"projects"}),
        json!({"id":"1","op":"projects"}),
        json!({"id":1}),
        json!([1, 2]),
        json!({"id":1,"op":"open","path":5}),
    ] {
        let err = Request::from_value(bad.clone()).unwrap_err();
        assert!(matches!(err, Error::Message(_)), "{bad}: {err:?}");
    }
}

// ---- both sides ----

struct Fake {
    hello: Hello,
    shown: Mutex<Vec<Show>>,
}

impl Handler for Fake {
    fn hello(&self) -> Hello {
        self.hello.clone()
    }
    fn call(&self, op: &Op) -> Result<Reply, String> {
        match op {
            Op::Projects => Ok(Reply::Projects(projects())),
            Op::Show(s) => {
                self.shown.lock().unwrap().push(s.clone());
                Ok(Reply::Done)
            }
            Op::WriteBuild(_) => Err("wait: s7daemon is writing Plant_A".into()),
            Op::Menu(m) => Ok(Reply::Menu(MenuReply {
                lines: vec![MenuLine {
                    id: Some(101),
                    key: Some("2".into()),
                    text: "STEP 7 -> Disk".into(),
                    enabled: Some(true),
                    project: Some(format!("{:?}", m.which)),
                    ..MenuLine::default()
                }],
            })),
            Op::Choose(c) => Ok(Reply::Chosen(Chosen {
                run: c.key.clone(),
                command: "chosen".into(),
                dry_run: c.dry_run,
                ..Chosen::default()
            })),
            _ => Ok(Reply::Done),
        }
    }
    fn state(&self) -> Option<Event> {
        Some(Event::State(Projects::default()))
    }
}

fn socket(name: &str) -> std::path::PathBuf {
    let path =
        std::env::temp_dir().join(format!("sclbench-link-{}-{name}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

fn serving(name: &str, proto: u32) -> (SocketConnector, Arc<Fake>, Arc<Hub>) {
    let path = socket(name);
    let listener = SocketListener::bind(&path).unwrap();
    let fake = Arc::new(Fake {
        hello: Hello {
            proto,
            ..Hello::new(DAEMON, "0.1.0", 60)
        },
        shown: Mutex::new(Vec::new()),
    });
    let hub = Arc::new(Hub::default());
    let (h, b) = (fake.clone(), hub.clone());
    std::thread::spawn(move || serve(&listener, h, b));
    (SocketConnector(path), fake, hub)
}

#[test]
fn client_and_server_over_a_socket() {
    let (connector, fake, hub) = serving("both", PROTO);
    let mut client = Client::connect(&connector, Hello::new(GUI, "0.1.0", 0)).unwrap();
    assert_eq!(client.peer.app, DAEMON);
    assert!(client.same_proto());
    assert_eq!(client.projects().unwrap(), projects());
    let show = Show {
        project: Some(r"D:\S7\Plant_B".into()),
    };
    assert_eq!(client.call(Op::Show(show.clone())).unwrap(), Reply::Done);
    assert_eq!(*fake.shown.lock().unwrap(), [show]);
    // a refusal comes back with its reason
    let err = client.call(ops()[2].clone()).unwrap_err();
    assert_eq!(err.to_string(), "wait: s7daemon is writing Plant_A");

    // a subscriber gets the state first, then what is published
    let mut events = Client::connect(&connector, Hello::new(GUI, "0.1.0", 0))
        .unwrap()
        .subscribe()
        .unwrap();
    assert_eq!(events.wait().unwrap(), Event::State(Projects::default()));
    while hub.subscribers() == 0 {
        std::thread::yield_now();
    }
    hub.publish(&Event::State(Projects::default()));
    hub.publish(&Event::State(projects()));
    assert_eq!(events.wait().unwrap(), Event::State(projects()));
    // the first connection goes on after the other subscribed
    assert_eq!(client.projects().unwrap(), projects());
}

#[test]
fn nothing_serves() {
    let connector = SocketConnector(socket("none"));
    let err = Client::connect(&connector, Hello::new(GUI, "0.1.0", 0))
        .err()
        .unwrap();
    assert!(matches!(err, Error::NotRunning), "{err:?}");
}

/// A peer that holds the connection open without answering cannot hold a bounded probe past its
/// limit: the call returns while the peer still holds the connection.
#[test]
fn a_silent_peer_is_bounded_by_the_call_timeout() {
    let path = socket("silent");
    let listener = SocketListener::bind(&path).unwrap();
    let (opened, open_rx) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel();
    let hold = std::thread::spawn(move || {
        let conn = listener.accept().unwrap();
        let _ = opened.send(());
        let _ = released.recv();
        drop(conn);
    });
    let connector = SocketConnector(path);
    let err = Client::connect_within(
        &connector,
        Hello::new(GUI, "0.1.0", 0),
        std::time::Duration::from_millis(80),
    )
    .err()
    .unwrap();
    assert!(open_rx.try_recv().is_ok());
    match err {
        Error::Io(e) => assert!(
            matches!(
                e.kind(),
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
            ),
            "{e}"
        ),
        other => panic!("not an io timeout: {other:?}"),
    }
    release.send(()).unwrap();
    hold.join().unwrap();
}

#[test]
fn other_protocol_gets_the_status_only() {
    let (connector, _, _) = serving("older", PROTO + 1);
    let mut client = Client::connect(&connector, Hello::new(GUI, "0.1.0", 0)).unwrap();
    assert!(!client.same_proto());
    // the status and the window as ever
    assert_eq!(client.projects().unwrap(), projects());
    assert_eq!(client.call(Op::Show(Show::default())).unwrap(), Reply::Done);
    // menu is read-only: any protocol may ask it
    assert!(matches!(
        client
            .call(Op::Menu(Menu {
                which: MenuFor::Front
            }))
            .unwrap(),
        Reply::Menu(_)
    ));
    // a write is not even asked for
    let err = client.call(ops()[2].clone()).unwrap_err();
    assert!(matches!(err, Error::OtherProto(_)), "{err:?}");
    assert_eq!(
        err.to_string(),
        format!(
            "s7daemon 0.1.0 speaks protocol {}, sclbench-gui 0.1.0 protocol {PROTO}: update both from one pack",
            PROTO + 1
        )
    );
    let err = client
        .call(Op::Choose(Choose {
            key: Some("1".into()),
            ..Choose::default()
        }))
        .unwrap_err();
    assert!(matches!(err, Error::OtherProto(_)), "{err:?}");
}

/// Raw lines to a server: what it answers to each.
fn exchange(connector: &SocketConnector, lines: &[&str]) -> Vec<Value> {
    let mut s = UnixStream::connect(&connector.0).unwrap();
    for l in lines {
        s.write_all(l.as_bytes()).unwrap();
        s.write_all(b"\n").unwrap();
    }
    s.shutdown(std::net::Shutdown::Write).unwrap();
    let mut r = BufReader::new(s);
    let mut out = Vec::new();
    while let Ok(v) = frame::read(&mut r) {
        out.push(v);
    }
    out
}

#[test]
fn server_answers_what_it_cannot_do() {
    let (connector, _, _) = serving("refuse", PROTO);
    let answers = exchange(
        &connector,
        &[
            r#"{"id":1,"op":"frobnicate"}"#,
            r#"not json"#,
            r#"{"id":2,"op":"cancel"}"#,
            &format!(
                r#"{{"id":3,"op":"hello","app":"sclbench-gui","version":"9","proto":{}}}"#,
                PROTO + 1
            ),
            r#"{"id":4,"op":"write_build","sclb":"a","build":"b","plc":"PLC","target":{"path":"p"},"order":"order.txt","verify":true}"#,
            r#"{"id":5,"op":"projects"}"#,
        ],
    );
    let ids: Vec<u64> = answers.iter().map(|a| a["id"].as_u64().unwrap()).collect();
    assert_eq!(ids, [1, 0, 2, 3, 4, 5]);
    let ok: Vec<bool> = answers.iter().map(|a| a["ok"].as_bool().unwrap()).collect();
    assert_eq!(ok, [false, false, false, true, false, true]);
    assert_eq!(
        answers[0]["error"],
        format!("unknown op \"frobnicate\": s7daemon 0.1.0 speaks protocol {PROTO}")
    );
    assert_eq!(answers[2]["error"], "cancel: say hello first");
    assert!(
        answers[4]["error"]
            .as_str()
            .unwrap()
            .starts_with("sclbench-gui 9 speaks protocol"),
        "{}",
        answers[4]
    );
}

#[test]
fn menu_and_choose_wire_names() {
    let choose = Request {
        id: 7,
        op: Op::Choose(Choose {
            id: Some(105),
            key: None,
            dry_run: true,
        }),
    };
    let v = choose.to_value();
    assert_eq!(
        v,
        json!({"id":7,"op":"choose","command":105,"dry_run":true})
    );
    assert_eq!(Request::from_value(v).unwrap(), choose);
    let menu = Request {
        id: 8,
        op: Op::Menu(Menu {
            which: MenuFor::Tray,
        }),
    };
    assert_eq!(menu.to_value(), json!({"id":8,"op":"menu","for":"tray"}));
    assert_eq!(
        Request::from_value(json!({"id":9,"op":"menu","for":"manager"}))
            .unwrap()
            .op,
        Op::Menu(Menu {
            which: MenuFor::Manager
        })
    );
}
