//! What the top bar says of s7daemon (SPEC gint 2.4): the dot, its line, and the popover's
//! lines and buttons, from what the watcher last saw. No window here: the view is a value, and
//! each answer of the daemon has its test.

use sclbench_link::{Hello, Project, Projects, mismatch};
use std::path::Path;

/// What the watcher saw of the daemon.
#[derive(Clone, Debug, PartialEq)]
pub enum Seen {
    /// No pipe: the daemon does not run in this session. `can_start`: `s7daemon.exe` lies beside
    /// this program.
    NotRunning { can_start: bool },
    /// The pipe is there and the daemon answered no hello, or broke the line.
    Failed(String),
    /// It speaks another protocol: its hello only, nothing asked of it.
    Other(Hello),
    /// It answered: who it is and what SIMATIC Manager has open.
    Up { hello: Hello, projects: Projects },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// It answers and nothing writes.
    Green,
    /// Not there, or of another pack.
    Grey,
    /// A run of the daemon goes on.
    Amber,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// The daemon's quick window over the Manager.
    Show,
    /// The sync folder in the file manager.
    OpenSync(String),
    /// `s7daemon.exe` beside this program, started.
    Start,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub tone: Tone,
    /// Beside the dot: `STEP 7: Plant_A_R (offline) · s7daemon`.
    pub label: String,
    pub lines: Vec<String>,
    pub buttons: Vec<(Action, &'static str)>,
}

/// The view of `seen`: `ours` is this program's hello, `here` the project open in the window
/// (a `.sclb` or a STEP 7 folder), `up_s` the daemon's seconds since it started.
pub fn view(seen: &Seen, ours: &Hello, here: Option<&Path>, up_s: u64) -> View {
    match seen {
        Seen::NotRunning { can_start } => View {
            tone: Tone::Grey,
            label: "STEP 7: s7daemon not running".into(),
            lines: vec!["s7daemon does not run in this session.".into()],
            buttons: match can_start {
                true => vec![(Action::Start, "Start s7daemon")],
                false => Vec::new(),
            },
        },
        Seen::Failed(why) => View {
            tone: Tone::Grey,
            label: "STEP 7: s7daemon does not answer".into(),
            lines: vec![why.clone()],
            buttons: Vec::new(),
        },
        Seen::Other(theirs) => View {
            tone: Tone::Grey,
            label: format!(
                "STEP 7: s7daemon {} ({}: writing off)",
                theirs.version,
                match theirs.proto < ours.proto {
                    true => "older",
                    false => "newer",
                }
            ),
            lines: vec![mismatch(ours, theirs)],
            buttons: vec![(Action::Show, "Show s7daemon window")],
        },
        Seen::Up { hello, projects } => up(hello, projects, ours, here, up_s),
    }
}

fn up(hello: &Hello, p: &Projects, ours: &Hello, here: Option<&Path>, up_s: u64) -> View {
    let pack = match hello.version == ours.version {
        true => "same pack".to_string(),
        false => format!("this window {}", ours.version),
    };
    let mut lines = vec![format!(
        "s7daemon {} ({pack}), running {}",
        hello.version,
        duration(up_s)
    )];
    lines.push(format!("SIMATIC Manager: {}", manager(p)));
    let linked = here.and_then(|here| p.projects.iter().find(|q| links_to(q, here)));
    if let Some(q) = linked {
        // linked by its sync folder's `sclb` it was written from this project file; by its own path
        // it is the folder this window opened, which is not a copy of anything
        let copy = (q.sclb.as_deref().zip(here)).is_some_and(|(s, here)| same_path(s, here));
        lines.push(match copy {
            true => format!("{} is this project's working copy", q.name),
            false => format!("{} is the project open here", q.name),
        });
    }
    let shown = linked.or_else(|| p.active());
    let sync = shown.and_then(|q| q.sync.clone());
    if let Some(dir) = &sync {
        lines.push(match shown.and_then(|q| q.changed) {
            Some(0) | None => format!("sync folder {dir}"),
            Some(n) => format!("sync folder {dir} · {n} changed"),
        });
    }
    let (tone, label) = match &p.running {
        Some(run) => {
            // `line` is the tray's header as the run started (`running: what · 0 s`): a state
            // comes at a run's start and end only, so its stage and seconds would stand still
            lines.push(format!("{}: running", run.what));
            (Tone::Amber, format!("STEP 7: {} running", run.what))
        }
        None => (Tone::Green, headline(p)),
    };
    let mut buttons = vec![(Action::Show, "Show s7daemon window")];
    if let Some(dir) = sync {
        buttons.push((Action::OpenSync(dir), "Open sync folder"));
    }
    View {
        tone,
        label,
        lines,
        buttons,
    }
}

/// `Plant_A_R (offline)`, as the Manager's window title says it.
fn named(q: &Project) -> String {
    let state = if q.online { "online" } else { "offline" };
    format!("{} ({state})", q.name)
}

fn manager(p: &Projects) -> String {
    match (p.manager, p.projects.is_empty()) {
        (false, _) => "not running".into(),
        (true, true) => "no project open".into(),
        (true, false) => p.projects.iter().map(named).collect::<Vec<_>>().join(", "),
    }
}

/// The line beside a green dot, short enough for the top bar beside the Workbench's tabs.
fn headline(p: &Projects) -> String {
    match p.active().or(p.projects.first()) {
        Some(q) => format!("STEP 7: {} · s7daemon", named(q)),
        None if p.manager => "STEP 7: no project open · s7daemon".into(),
        None => "STEP 7 not running · s7daemon".into(),
    }
}

/// The Manager's project `q` is the one in this window: its `.sclb` (from its sync folder's
/// `s7sync.ini`) or its folder. Windows paths: case and separators do not count.
fn links_to(q: &Project, here: &Path) -> bool {
    [&q.sclb, &q.path]
        .into_iter()
        .flatten()
        .any(|p| same_path(p, here))
}

pub(super) fn same_path(p: &str, here: &Path) -> bool {
    let norm = |s: &str| s.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    norm(p) == norm(&here.to_string_lossy())
}

/// `40 s`, `5 min`, `2 h`.
pub fn duration(s: u64) -> String {
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min", s / 60),
        _ => format!("{} h", s / 3600),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_link::{DAEMON, GUI, Running};

    fn hello(app: &str, version: &str, proto: u32) -> Hello {
        Hello {
            proto,
            ..Hello::new(app, version, 0)
        }
    }

    fn project(name: &str, active: bool) -> Project {
        Project {
            name: name.into(),
            path: Some(format!(r"D:\S7\{name}")),
            active,
            ..Project::default()
        }
    }

    fn plant() -> Projects {
        let mut a = project("Plant_A_R", true);
        a.sync = Some(r"D:\S7\Plant_A_R-s7sync".into());
        a.sclb = Some(r"D:\S7\Plant_A.sclb".into());
        a.changed = Some(1);
        let mut b = project("Plant_B", false);
        b.online = true;
        Projects {
            manager: true,
            projects: vec![a, b],
            running: None,
        }
    }

    #[test]
    fn each_answer_its_view() {
        let ours = hello(GUI, "0.3.0", 1);
        let here = Path::new("d:/s7/plant_a.sclb");
        let up = |projects| Seen::Up {
            hello: hello(DAEMON, "0.3.0", 1),
            projects,
        };
        let v = view(&up(plant()), &ours, Some(here), 7200);
        assert_eq!(v.tone, Tone::Green);
        assert_eq!(v.label, "STEP 7: Plant_A_R (offline) · s7daemon");
        assert_eq!(
            v.lines,
            [
                "s7daemon 0.3.0 (same pack), running 2 h",
                "SIMATIC Manager: Plant_A_R (offline), Plant_B (online)",
                "Plant_A_R is this project's working copy",
                r"sync folder D:\S7\Plant_A_R-s7sync · 1 changed",
            ]
        );
        assert_eq!(
            v.buttons,
            [
                (Action::Show, "Show s7daemon window"),
                (
                    Action::OpenSync(r"D:\S7\Plant_A_R-s7sync".into()),
                    "Open sync folder"
                ),
            ]
        );

        // a run of the daemon: amber, what and how far
        let mut running = plant();
        running.running = Some(Running {
            what: "Import of Plant_A_R".into(),
            line: "running: Import of Plant_A_R · 0 s".into(),
            seconds: 0,
            run: None,
        });
        let v = view(&up(running), &ours, None, 30);
        assert_eq!(v.tone, Tone::Amber);
        assert_eq!(v.label, "STEP 7: Import of Plant_A_R running");
        assert_eq!(v.lines[0], "s7daemon 0.3.0 (same pack), running 30 s");
        assert_eq!(v.lines.last().unwrap(), "Import of Plant_A_R: running");

        // the Manager without a project, then without the Manager
        let empty = Projects {
            manager: true,
            ..Projects::default()
        };
        let v = view(&up(empty), &ours, None, 0);
        assert_eq!(v.label, "STEP 7: no project open · s7daemon");
        assert_eq!(v.buttons, [(Action::Show, "Show s7daemon window")]);
        let v = view(&up(Projects::default()), &ours, None, 0);
        assert_eq!(v.label, "STEP 7 not running · s7daemon");
        assert_eq!(v.lines[1], "SIMATIC Manager: not running");

        // another pack of the same protocol
        let v = view(
            &Seen::Up {
                hello: hello(DAEMON, "0.2.9", 1),
                projects: Projects::default(),
            },
            &ours,
            None,
            90,
        );
        assert_eq!(
            v.lines[0],
            "s7daemon 0.2.9 (this window 0.3.0), running 1 min"
        );
    }

    #[test]
    fn not_running_other_protocol_and_broken() {
        let ours = hello(GUI, "0.3.0", 1);
        let v = view(&Seen::NotRunning { can_start: true }, &ours, None, 0);
        assert_eq!(
            (v.tone, v.label.as_str()),
            (Tone::Grey, "STEP 7: s7daemon not running")
        );
        assert_eq!(v.buttons, [(Action::Start, "Start s7daemon")]);
        let v = view(&Seen::NotRunning { can_start: false }, &ours, None, 0);
        assert!(v.buttons.is_empty());

        let v = view(&Seen::Other(hello(DAEMON, "0.2", 0)), &ours, None, 0);
        assert_eq!(
            (v.tone, v.label.as_str()),
            (Tone::Grey, "STEP 7: s7daemon 0.2 (older: writing off)")
        );
        assert_eq!(
            v.lines,
            [
                "s7daemon 0.2 speaks protocol 0, sclbench-gui 0.3.0 protocol 1: update both from one pack"
            ]
        );
        assert_eq!(v.buttons, [(Action::Show, "Show s7daemon window")]);
        let v = view(&Seen::Other(hello(DAEMON, "0.4", 2)), &ours, None, 0);
        assert_eq!(v.label, "STEP 7: s7daemon 0.4 (newer: writing off)");

        let v = view(
            &Seen::Failed("the connection was closed".into()),
            &ours,
            None,
            0,
        );
        assert_eq!(v.tone, Tone::Grey);
        assert_eq!(v.lines, ["the connection was closed"]);
    }

    #[test]
    fn this_project_by_its_folder_too() {
        let ours = hello(GUI, "0.3.0", 1);
        let mut p = plant();
        // no .sclb linked: the window shows the STEP 7 folder itself
        p.projects[1].sync = Some(r"D:\S7\Plant_B-s7sync".into());
        let seen = Seen::Up {
            hello: hello(DAEMON, "0.3.0", 1),
            projects: p,
        };
        let v = view(&seen, &ours, Some(Path::new(r"D:\S7\Plant_B\")), 0);
        assert_eq!(v.lines[2], "Plant_B is the project open here");
        assert_eq!(v.lines[3], r"sync folder D:\S7\Plant_B-s7sync");
    }

    #[test]
    fn durations() {
        let table = [
            (0, "0 s"),
            (59, "59 s"),
            (60, "1 min"),
            (3599, "59 min"),
            (7300, "2 h"),
        ];
        for (s, text) in table {
            assert_eq!(duration(s), text);
        }
    }
}
