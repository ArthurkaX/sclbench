//! `s7daemon-cli menu`: the daemon's menu rows as a show builds them, and a command chosen by
//! its id or key through the same `WM_CHOOSE` path as a click (`menu`, `choose` on the channel).
//!
//! ```text
//! s7daemon-cli menu [--json] [--for manager|tray|front]
//!                   [--choose KEY|id:N [--wait] [--dry-run]]
//!                   [--script FILE]
//! ```
//! A script holds `expect KEY enabled|disabled|absent` and `choose KEY done ok|failed` lines;
//! the exit code is 1 on any mismatch.

#[cfg(windows)]
use sclbench_link::DAEMON;
use sclbench_link::{
    Choose, Client, Connector, Event, Finished, Hello, Menu, MenuFor, MenuKind, MenuLine,
    MenuReply, Op, Reply,
};
use std::io::Write as _;

pub const USAGE: &str = "usage: s7daemon-cli menu [--json] [--for manager|tray|front|tia]
  [--choose KEY|id:N [--wait] [--dry-run]] [--script FILE]
  expect KEY enabled|disabled|absent   script: the row of KEY (absent: no such key)
  choose KEY done ok|failed            script: choose KEY and wait for the run's result";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    pub json: bool,
    pub which: MenuFor,
    pub choose: Option<Selector>,
    pub wait: bool,
    pub dry_run: bool,
    pub script: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selector {
    Id(u32),
    Key(String),
    /// A bare positive integer: matched as a visible menu key first, falling back to an id.
    KeyOrId {
        key: String,
        id: u32,
    },
}

impl Selector {
    fn parse(s: &str) -> Result<Selector, String> {
        if let Some(rest) = s
            .get(..3)
            .filter(|p| p.eq_ignore_ascii_case("id:"))
            .map(|_| &s[3..])
        {
            return match rest.parse::<u32>() {
                Ok(id) if id > 0 && rest.chars().all(|c| c.is_ascii_digit()) => {
                    Ok(Selector::Id(id))
                }
                _ => Err(format!("{s:?}: id:N expects a positive integer")),
            };
        }
        Ok(match s.parse::<u32>() {
            Ok(id) if id > 0 && s.chars().all(|c| c.is_ascii_digit()) => Selector::KeyOrId {
                key: s.to_ascii_uppercase(),
                id,
            },
            _ => Selector::Key(s.to_ascii_uppercase()),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expect {
    Enabled,
    Disabled,
    Absent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptOp {
    Expect { key: String, state: Expect },
    Choose { selector: Selector, ok: bool },
}

/// Parses one script: comments and empty lines skipped, every other line one of the two forms.
pub fn parse_script(text: &str) -> Result<Vec<ScriptOp>, String> {
    let mut ops = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let t: Vec<&str> = line.split_whitespace().collect();
        let at = n + 1;
        let op = match t.as_slice() {
            ["expect", key, state] => ScriptOp::Expect {
                key: key.to_ascii_uppercase(),
                state: match *state {
                    "enabled" => Expect::Enabled,
                    "disabled" => Expect::Disabled,
                    "absent" => Expect::Absent,
                    other => {
                        return Err(format!(
                            "script line {at}: {other:?} is not enabled, disabled or absent"
                        ));
                    }
                },
            },
            ["choose", key, "done", outcome] => {
                let selector =
                    Selector::parse(key).map_err(|e| format!("script line {at}: {e}"))?;
                ScriptOp::Choose {
                    selector,
                    ok: match *outcome {
                        "ok" => true,
                        "failed" => false,
                        other => {
                            return Err(format!("script line {at}: {other:?} is not ok or failed"));
                        }
                    },
                }
            }
            _ => {
                return Err(format!(
                    "script line {at}: {line:?} is not `expect KEY enabled|disabled|absent` or `choose KEY done ok|failed`"
                ));
            }
        };
        ops.push(op);
    }
    Ok(ops)
}

/// Parses the command line of `menu`.
pub fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        json: false,
        which: MenuFor::Front,
        choose: None,
        wait: false,
        dry_run: false,
        script: None,
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--json" => a.json = true,
            "--for" => {
                a.which = match value()?.to_ascii_lowercase().as_str() {
                    "manager" => MenuFor::Manager,
                    "tray" => MenuFor::Tray,
                    "front" => MenuFor::Front,
                    "tia" => MenuFor::Tia,
                    other => {
                        return Err(format!(
                            "--for {other}: manager, tray, front or tia expected"
                        ));
                    }
                };
            }
            "--choose" => a.choose = Some(Selector::parse(&value()?)?),
            "--wait" => a.wait = true,
            "--dry-run" => a.dry_run = true,
            "--script" => a.script = Some(value()?),
            "--help" | "-h" => return Err(USAGE.into()),
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    if a.script.is_some() && a.choose.is_some() {
        return Err("--script and --choose are alternatives".into());
    }
    Ok(a)
}

#[cfg(windows)]
fn connector() -> Result<Box<dyn Connector>, String> {
    Ok(Box::new(sclbench_link::pipe::PipeConnector::of(DAEMON)))
}

#[cfg(not(windows))]
fn connector() -> Result<Box<dyn Connector>, String> {
    if let Some(path) = std::env::var_os("S7DAEMON_SOCKET") {
        return Ok(Box::new(sclbench_link::transport::SocketConnector(
            std::path::PathBuf::from(path),
        )));
    }
    Err("s7daemon serves its channel as a named pipe on Windows (set S7DAEMON_SOCKET to test a Unix socket)".into())
}

fn connect(connector: &dyn Connector) -> Result<Client, String> {
    Client::connect(
        connector,
        Hello::new("s7daemon-cli", env!("CARGO_PKG_VERSION"), 0),
    )
    .map_err(|e| e.to_string())
}

fn menu_call(connector: &dyn Connector, which: MenuFor) -> Result<Vec<MenuLine>, String> {
    let mut client = connect(connector)?;
    match client.call(Op::Menu(Menu { which })) {
        Ok(Reply::Menu(m)) => Ok(m.lines),
        Ok(other) => Err(format!("menu answered with {other:?}")),
        Err(e) => Err(e.to_string()),
    }
}

fn resolve_selector(
    connector: &dyn Connector,
    which: MenuFor,
    selector: Selector,
) -> Result<Choose, String> {
    match selector {
        Selector::Id(id) => Ok(Choose {
            id: Some(id),
            ..Choose::default()
        }),
        Selector::Key(key) => Ok(Choose {
            key: Some(key),
            ..Choose::default()
        }),
        Selector::KeyOrId { key, id } => {
            let lines = menu_call(connector, which)?;
            if let Some(line) = find_key(&lines, &key) {
                return Ok(match line.id {
                    Some(line_id) => Choose {
                        id: Some(line_id),
                        ..Choose::default()
                    },
                    None => Choose {
                        key: Some(key),
                        ..Choose::default()
                    },
                });
            }
            Ok(Choose {
                id: Some(id),
                ..Choose::default()
            })
        }
    }
}

/// A choose, and for `wait` the run's `done` event on a subscription made before the choice.
fn choose_call(
    connector: &dyn Connector,
    which: MenuFor,
    selector: Selector,
    dry_run: bool,
    wait: bool,
) -> Result<(sclbench_link::Chosen, Option<Finished>), String> {
    let mut events = if wait && !dry_run {
        let client = connect(connector)?;
        Some(client.subscribe().map_err(|e| e.to_string())?)
    } else {
        None
    };
    let choose = resolve_selector(connector, which, selector)?;
    let choose = Choose { dry_run, ..choose };
    let mut client = connect(connector)?;
    let chosen = match client.call(Op::Choose(choose)) {
        Ok(Reply::Chosen(c)) => c,
        Ok(other) => return Err(format!("choose answered with {other:?}")),
        Err(e) => return Err(e.to_string()),
    };
    let done = match (&chosen.run, events.as_mut()) {
        (Some(run), Some(ev)) => loop {
            match ev.wait().map_err(|e| e.to_string())? {
                Event::Done(done) if done.run == *run => break Some(done),
                _ => {}
            }
        },
        _ => None,
    };
    Ok((chosen, done))
}

fn find_key<'a>(lines: &'a [MenuLine], key: &str) -> Option<&'a MenuLine> {
    for line in lines {
        if line
            .key
            .as_deref()
            .is_some_and(|k| k.eq_ignore_ascii_case(key))
        {
            return Some(line);
        }
        if let Some(found) = find_key(&line.submenu, key) {
            return Some(found);
        }
    }
    None
}

fn report_ok(done: &Finished) -> bool {
    done.report
        .get("ok")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
}

fn write_line(line: &MenuLine, depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth);
    match line.kind {
        MenuKind::Note => out.push_str(&format!("{pad}# {}\n", line.text)),
        MenuKind::Separator => out.push_str(&format!("{pad}---\n")),
        MenuKind::Submenu => {
            out.push_str(&format!("{pad}v {}\n", line.text));
            for child in &line.submenu {
                write_line(child, depth + 1, out);
            }
        }
        MenuKind::Entry => {
            let id = line.id.map_or("-".to_string(), |i| i.to_string());
            let key = line.key.as_deref().unwrap_or("-");
            let state = match (line.enabled, &line.reason) {
                (Some(true), _) => "enabled".to_string(),
                (Some(false), Some(r)) => format!("disabled ({r})"),
                (Some(false), None) => "disabled".to_string(),
                (None, _) => String::new(),
            };
            let project = line
                .project
                .as_deref()
                .map_or(String::new(), |p| format!(" [{p}]"));
            out.push_str(&format!("{pad}{id} {key} {}{project}\n", line.text));
            if !state.is_empty() {
                let pad2 = "  ".repeat(depth + 1);
                out.push_str(&format!("{pad2}= {state}\n"));
            }
        }
    }
}

fn print_menu(lines: &[MenuLine], json: bool) -> i32 {
    let text = if json {
        match serde_json::to_string(&MenuReply {
            lines: lines.to_vec(),
        }) {
            Ok(s) => format!("{s}\n"),
            Err(e) => {
                eprintln!("s7daemon-cli menu: {e}");
                return 1;
            }
        }
    } else {
        let mut s = String::new();
        for line in lines {
            write_line(line, 0, &mut s);
        }
        s
    };
    print!("{text}");
    let _ = std::io::stdout().flush();
    0
}

fn print_choose(chosen: &sclbench_link::Chosen, done: Option<&Finished>, json: bool) -> i32 {
    let ok = done.is_none_or(report_ok);
    let text = if json {
        serde_json::to_string(chosen).unwrap_or_else(|_| "{}".into()) + "\n"
    } else {
        let mut s = chosen.command.clone();
        if let Some(p) = &chosen.project {
            s += &format!(" [{p}]");
        }
        if chosen.dry_run {
            s += " (dry run)";
        }
        s.push('\n');
        if let Some(run) = &chosen.run {
            s += &format!("run: {run}\n");
        }
        for c in &chosen.checks {
            s += &format!("check: {c}\n");
        }
        if let Some(done) = done {
            s += &format!("done: {}\n", if report_ok(done) { "ok" } else { "failed" });
        }
        s
    };
    print!("{text}");
    let _ = std::io::stdout().flush();
    if ok { 0 } else { 1 }
}

fn script_state(line: Option<&MenuLine>) -> Expect {
    match line {
        None => Expect::Absent,
        Some(l) if l.enabled == Some(true) => Expect::Enabled,
        Some(_) => Expect::Disabled,
    }
}

fn run_script(connector: &dyn Connector, ops: &[ScriptOp], a: &Args) -> i32 {
    for (i, op) in ops.iter().enumerate() {
        let at = i + 1;
        match op {
            ScriptOp::Expect { key, state } => {
                let lines = match menu_call(connector, a.which) {
                    Ok(l) => l,
                    Err(e) => {
                        eprintln!("script line {at}: menu: {e}");
                        return 1;
                    }
                };
                let actual = script_state(find_key(&lines, key));
                if actual != *state {
                    eprintln!("script line {at}: expect {key} {state:?}, got {actual:?}");
                    return 1;
                }
            }
            ScriptOp::Choose { selector, ok } => {
                let wait = !a.dry_run;
                let actual =
                    match choose_call(connector, a.which, selector.clone(), a.dry_run, wait) {
                        Ok((_, Some(done))) => report_ok(&done),
                        Ok((_, None)) => true,
                        Err(e) => {
                            if *ok {
                                eprintln!("script line {at}: choose {selector:?}: {e}");
                                return 1;
                            }
                            false
                        }
                    };
                if actual != *ok {
                    eprintln!("script line {at}: choose {selector:?} done {actual}, expected {ok}");
                    return 1;
                }
            }
        }
    }
    0
}

/// Runs `menu` over `connector`.
pub fn main_with(args: &[String], connector: &dyn Connector) -> i32 {
    let a = match parse(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("s7daemon-cli menu: {e}\n{USAGE}");
            return 2;
        }
    };
    if let Some(path) = &a.script {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("s7daemon-cli menu: {path}: {e}");
                return 2;
            }
        };
        let ops = match parse_script(&text) {
            Ok(o) => o,
            Err(e) => {
                eprintln!("s7daemon-cli menu: {e}");
                return 2;
            }
        };
        return run_script(connector, &ops, &a);
    }
    if let Some(selector) = a.choose.clone() {
        return match choose_call(connector, a.which, selector, a.dry_run, a.wait) {
            Ok((chosen, done)) => print_choose(&chosen, done.as_ref(), a.json),
            Err(e) => {
                if a.json {
                    println!("{}", serde_json::json!({"ok": false, "error": e}));
                } else {
                    eprintln!("s7daemon-cli menu: {e}");
                }
                1
            }
        };
    }
    match menu_call(connector, a.which) {
        Ok(lines) => print_menu(&lines, a.json),
        Err(e) => {
            if a.json {
                println!("{}", serde_json::json!({"ok": false, "error": e}));
            } else {
                eprintln!("s7daemon-cli menu: {e}");
            }
            1
        }
    }
}

/// The command-line entry: the session's daemon channel.
pub fn main(args: &[String]) -> i32 {
    match connector() {
        Ok(c) => main_with(args, c.as_ref()),
        Err(e) => {
            eprintln!("s7daemon-cli menu: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_parsing() {
        let text = "# comment\n\nexpect 1 enabled\nexpect O disabled\nchoose Q done ok\n choose R done failed \nchoose id:3 done ok\n";
        let ops = parse_script(text).unwrap();
        assert_eq!(
            ops,
            [
                ScriptOp::Expect {
                    key: "1".into(),
                    state: Expect::Enabled
                },
                ScriptOp::Expect {
                    key: "O".into(),
                    state: Expect::Disabled
                },
                ScriptOp::Choose {
                    selector: Selector::Key("Q".into()),
                    ok: true
                },
                ScriptOp::Choose {
                    selector: Selector::Key("R".into()),
                    ok: false
                },
                ScriptOp::Choose {
                    selector: Selector::Id(3),
                    ok: true
                },
            ]
        );
        let bad = [
            "expect 1 maybe",
            "expect 1 enabled extra",
            "choose 1 ok",
            "choose 1 done maybe",
            "frobnicate 1 enabled",
        ];
        for line in bad {
            assert!(parse_script(line).is_err(), "{line}");
        }
        assert!(parse_script("").unwrap().is_empty());
    }

    #[test]
    fn argument_parsing() {
        let a = parse(&[
            "--json".into(),
            "--for".into(),
            "tray".into(),
            "--choose".into(),
            "O".into(),
            "--wait".into(),
            "--dry-run".into(),
        ])
        .unwrap();
        assert_eq!(a.which, MenuFor::Tray);
        assert_eq!(a.choose, Some(Selector::Key("O".into())));
        assert!(a.json && a.wait && a.dry_run && a.script.is_none());
        assert_eq!(
            parse(&["--choose".into(), "105".into()]).unwrap().choose,
            Some(Selector::KeyOrId {
                key: "105".into(),
                id: 105
            })
        );
        assert_eq!(
            parse(&["--choose".into(), "id:105".into()]).unwrap().choose,
            Some(Selector::Id(105))
        );
        assert!(parse(&["--choose".into(), "id:0".into()]).is_err());
        assert!(parse(&["--choose".into(), "id:abc".into()]).is_err());
        assert!(parse(&["--for".into(), "maybe".into()]).is_err());
        assert!(parse(&["--script".into(), "x".into(), "--choose".into(), "1".into()]).is_err());
        assert!(parse(&["--help".into()]).is_err());
    }
}

#[cfg(all(test, unix))]
mod socket_tests {
    use super::*;
    use sclbench_link::transport::{SocketConnector, SocketListener};
    use sclbench_link::{Chosen, DAEMON, Handler, Hub, MenuKind, MenuLine, MenuReply, PROTO};
    use std::sync::Arc;

    struct Fake {
        hello: Hello,
        hub: Arc<Hub>,
        lines: Vec<MenuLine>,
    }

    fn line(key: &str, id: u32, enabled: bool, reason: Option<&str>) -> MenuLine {
        MenuLine {
            id: Some(id),
            key: Some(key.into()),
            text: format!("&{key}  command {id}"),
            enabled: Some(enabled),
            reason: reason.map(Into::into),
            project: Some("plant".into()),
            kind: MenuKind::Entry,
            ..MenuLine::default()
        }
    }

    impl Handler for Fake {
        fn hello(&self) -> Hello {
            self.hello.clone()
        }

        fn call(&self, op: &Op) -> Result<Reply, String> {
            match op {
                Op::Menu(_) => Ok(Reply::Menu(MenuReply {
                    lines: self.lines.clone(),
                })),
                Op::Choose(c) => {
                    let line =
                        c.id.and_then(|id| self.lines.iter().find(|l| l.id == Some(id)))
                            .or_else(|| {
                                c.key.as_deref().and_then(|key| {
                                    self.lines.iter().find(|l| {
                                        l.key.as_deref() == Some(key.to_ascii_uppercase().as_str())
                                    })
                                })
                            })
                            .ok_or("no such command")?;
                    if line.enabled == Some(false) {
                        return Err(line.reason.clone().unwrap_or_else(|| "disabled".into()));
                    }
                    let id = line.id.unwrap_or(0);
                    if c.dry_run {
                        return Ok(Reply::Chosen(Chosen {
                            command: format!("command {id}"),
                            project: line.project.clone(),
                            checks: vec!["s7daemon-write free".into()],
                            dry_run: true,
                            ..Chosen::default()
                        }));
                    }
                    let hub = self.hub.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(50));
                        hub.publish(&Event::Done(Finished {
                            run: format!("command {id} of plant"),
                            report: serde_json::json!({"ok": true, "summary": "written"}),
                        }));
                    });
                    Ok(Reply::Chosen(Chosen {
                        run: Some(format!("command {id} of plant")),
                        command: format!("command {id}"),
                        project: line.project.clone(),
                        ..Chosen::default()
                    }))
                }
                _ => Ok(Reply::Done),
            }
        }
    }

    fn serving_with(
        name: &str,
        proto: u32,
        lines: Vec<MenuLine>,
    ) -> (SocketConnector, Arc<Hub>, std::path::PathBuf) {
        let path = std::env::temp_dir().join(format!(
            "s7daemon-menucli-{}-{name}.sock",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let listener = SocketListener::bind(&path).unwrap();
        let hub = Arc::new(Hub::default());
        let fake = Arc::new(Fake {
            hello: Hello {
                proto,
                ..Hello::new(DAEMON, "0.1.0", 3)
            },
            hub: hub.clone(),
            lines,
        });
        let (h, b) = (fake, hub.clone());
        std::thread::spawn(move || {
            let _ = sclbench_link::serve(&listener, h, b);
        });
        (SocketConnector(path.clone()), hub, path)
    }

    fn serving(name: &str, proto: u32) -> (SocketConnector, Arc<Hub>, std::path::PathBuf) {
        serving_with(
            name,
            proto,
            vec![
                MenuLine {
                    text: "plant".into(),
                    project: Some("plant".into()),
                    kind: MenuKind::Note,
                    ..MenuLine::default()
                },
                line("1", 101, false, Some("nothing changed on disk")),
                line("2", 102, true, None),
            ],
        )
    }

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn menu_and_dry_run_over_a_socket() {
        let (conn, hub, path) = serving("dry", PROTO);
        let lines = menu_call(&conn, MenuFor::Manager).unwrap();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[1].key.as_deref(), Some("1"));
        assert_eq!(lines[1].enabled, Some(false));
        assert_eq!(lines[2].reason, None);
        assert_eq!(hub.subscribers(), 0);
        // a dry run says what would happen and publishes nothing
        let (chosen, done) = choose_call(
            &conn,
            MenuFor::Manager,
            Selector::Key("2".into()),
            true,
            false,
        )
        .unwrap();
        assert!(chosen.dry_run);
        assert_eq!(chosen.command, "command 102");
        assert_eq!(chosen.project.as_deref(), Some("plant"));
        assert!(chosen.checks.iter().any(|c| c.contains("s7daemon-write")));
        assert!(chosen.run.is_none() && done.is_none());
        // a disabled row is refused with its reason, dry run or not
        let err = choose_call(
            &conn,
            MenuFor::Manager,
            Selector::Key("1".into()),
            true,
            false,
        )
        .unwrap_err();
        assert_eq!(err, "nothing changed on disk");
        assert_eq!(menu_call(&conn, MenuFor::Front).unwrap()[2].id, Some(102));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn bare_number_prefers_key_over_id_and_id_prefix_selects_id() {
        let (conn, _hub, path) = serving_with(
            "ambig",
            PROTO,
            vec![line("2", 101, true, None), line("I", 2, true, None)],
        );
        // bare "2" matches key "2" (id 101), not id 2 (key "I")
        let (chosen, _) = choose_call(
            &conn,
            MenuFor::Manager,
            Selector::parse("2").unwrap(),
            true,
            false,
        )
        .unwrap();
        assert_eq!(chosen.command, "command 101");
        // explicit "id:2" selects id 2
        let (chosen, _) = choose_call(
            &conn,
            MenuFor::Manager,
            Selector::parse("id:2").unwrap(),
            true,
            false,
        )
        .unwrap();
        assert_eq!(chosen.command, "command 2");
        // bare "101" has no matching key, so it falls back to id 101
        let (chosen, _) = choose_call(
            &conn,
            MenuFor::Manager,
            Selector::parse("101").unwrap(),
            true,
            false,
        )
        .unwrap();
        assert_eq!(chosen.command, "command 101");
        // in a script, `choose 2` also prefers key "2" (id 101) over id 2
        let script = std::env::temp_dir().join(format!(
            "s7daemon-menucli-{}-ambig.script",
            std::process::id()
        ));
        std::fs::write(&script, "choose 2 done ok\nchoose id:2 done ok\n").unwrap();
        assert_eq!(
            main_with(
                &args(&["--script", script.to_str().unwrap(), "--for", "manager"]),
                &conn,
            ),
            0
        );
        let _ = std::fs::remove_file(script);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn choose_waits_for_done_and_script_exit_codes() {
        let (conn, _hub, path) = serving("wait", PROTO);
        let (chosen, done) =
            choose_call(&conn, MenuFor::Manager, Selector::Id(102), false, true).unwrap();
        assert_eq!(chosen.run.as_deref(), Some("command 102 of plant"));
        assert!(report_ok(done.as_ref().unwrap()));
        // script: expectations and choices succeed
        let script =
            std::env::temp_dir().join(format!("s7daemon-menucli-{}-ok.script", std::process::id()));
        std::fs::write(
            &script,
            "expect 1 disabled\nexpect 2 enabled\nexpect Q absent\nchoose 2 done ok\nchoose 1 done failed\n",
        )
        .unwrap();
        let code = main_with(
            &args(&["--script", script.to_str().unwrap(), "--for", "manager"]),
            &conn,
        );
        assert_eq!(code, 0);
        // mismatch: exit 1
        std::fs::write(&script, "expect 1 enabled\n").unwrap();
        let code = main_with(&args(&["--script", script.to_str().unwrap()]), &conn);
        assert_eq!(code, 1);
        std::fs::write(&script, "expect Q enabled\n").unwrap();
        let code = main_with(&args(&["--script", script.to_str().unwrap()]), &conn);
        assert_eq!(code, 1);
        // parsing a bad script is a usage error (2)
        std::fs::write(&script, "expect 1 maybe\n").unwrap();
        let code = main_with(&args(&["--script", script.to_str().unwrap()]), &conn);
        assert_eq!(code, 2);
        let _ = std::fs::remove_file(script);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn foreign_proto_reads_menu_but_not_choose() {
        let (conn, _hub, path) = serving("proto", PROTO + 1);
        let lines = menu_call(&conn, MenuFor::Manager).unwrap();
        assert_eq!(lines.len(), 3);
        let err = choose_call(
            &conn,
            MenuFor::Manager,
            Selector::Key("2".into()),
            false,
            false,
        )
        .unwrap_err();
        assert!(
            err.contains("update both from one pack") || err.contains("speaks protocol"),
            "{err}"
        );
        let _ = std::fs::remove_file(path);
    }
}
