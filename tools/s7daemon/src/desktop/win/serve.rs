//! The tray's side of the channel to sclbench-gui (SPEC gint 3.1–3.3): `\\.\pipe\s7daemon-<session>`
//! served on a thread of its own, a thread per connection (`sclbench_link::serve`). What needs
//! the tray's model (`projects`, `show`, `write_build`) is asked of the tray's thread with a message
//! (`WM_LINK`) and answered through a channel: the Manager's windows and the quick window are
//! the tray thread's, and nothing of the pipe runs inside the window's frame. A subscriber hears
//! `state` when a run starts or ends and, polled every two seconds while one listens, when the
//! projects open in the Manager change.

use super::{
    HWND, LPARAM, PostMessageW, WM_APP, detect_in, execute_command, gather, log, scan, scene, show,
    with,
};
use crate::desktop::menu::{self, Command};
use crate::desktop::partner;
use sclbench_link::lock::WriteLock;
use sclbench_link::pipe::{PipeListener, name};
use sclbench_link::{
    self as link, DAEMON, Event, Handler, Hello, Hub, MenuFor, MenuLine, Op, Reply,
};
use std::cell::RefCell;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// A request for the tray's thread: lparam is a `Box<Ask>`.
pub(super) const WM_LINK: u32 = WM_APP + 6;
/// The poll of the Manager's projects while a subscriber listens.
pub(super) const LINK_TIMER: usize = 2;
/// How long a connection's thread waits for the tray's (a show of the Win32 menu holds it).
const TRAY_WAIT: Duration = Duration::from_secs(5);

static HUB: OnceLock<Arc<Hub>> = OnceLock::new();

thread_local! {
    /// What the last `state` was made of (tray thread): the projects' folders and the run.
    static LAST: RefCell<Option<String>> = const { RefCell::new(None) };
}

struct Ask {
    op: Op,
    reply: SyncSender<Result<Reply, String>>,
}

struct Tray {
    hwnd: usize,
    started: Instant,
}

impl Tray {
    fn ask(&self, op: Op) -> Result<Reply, String> {
        let (reply, answer) = sync_channel(1);
        let ask = Box::into_raw(Box::new(Ask { op, reply }));
        if unsafe { PostMessageW(self.hwnd as HWND, WM_LINK, 0, ask as LPARAM) } == 0 {
            // not posted: the box is still ours
            drop(unsafe { Box::from_raw(ask) });
            return Err("s7daemon is ending".into());
        }
        answer
            .recv_timeout(TRAY_WAIT)
            .map_err(|_| "s7daemon is busy (a menu or a dialog is open): try again".to_string())?
    }
}

impl Handler for Tray {
    fn hello(&self) -> Hello {
        Hello::new(
            DAEMON,
            env!("CARGO_PKG_VERSION"),
            self.started.elapsed().as_secs(),
        )
    }

    fn call(&self, op: &Op) -> Result<Reply, String> {
        match op {
            Op::Projects
            | Op::Show(_)
            | Op::WriteBuild(_)
            | Op::KeepOriginal(_)
            | Op::Menu(_)
            | Op::Choose(_) => self.ask(op.clone()),
            // the run's own flag: no need of the tray's thread, which may be in a menu
            Op::Cancel(c) => super::write::cancel(c),
            Op::Open(_) => Err("open goes to sclbench-gui, not to s7daemon".into()),
            Op::Hello(_) | Op::Subscribe => Ok(Reply::Done),
        }
    }

    fn state(&self) -> Option<Event> {
        match self.ask(Op::Projects) {
            Ok(Reply::Projects(p)) => Some(Event::State(p)),
            _ => None,
        }
    }
}

/// The pipe served from now on, on a thread of its own; a pipe that cannot be made is logged
/// (another program holds the name, or the session refuses it) and the tray goes on without it.
pub(super) fn start(hwnd: HWND) {
    let hub = HUB.get_or_init(|| Arc::new(Hub::default())).clone();
    let tray = Arc::new(Tray {
        hwnd: hwnd as usize,
        started: Instant::now(),
    });
    std::thread::spawn(move || match PipeListener::bind(DAEMON) {
        Ok(listener) => {
            log(&format!("channel: serving {}", name(DAEMON)));
            let e = link::serve(&listener, tray, hub);
            log(&format!("channel: no more connections taken: {e}"));
        }
        Err(e) => log(&format!("channel: {} not made: {e}", name(DAEMON))),
    });
}

/// The tray's model as `projects` answers it.
fn projects_now() -> link::Projects {
    let m = gather(false);
    partner::projects(&m.infos, m.active, &m.busy, m.quiet, m.manager_open)
}

/// A request of a connection's thread, on the tray's (`WM_LINK`).
pub(super) fn answer(hwnd: HWND, lparam: LPARAM) {
    let ask = unsafe { Box::from_raw(lparam as *mut Ask) };
    let result = match &ask.op {
        Op::Projects => Ok(Reply::Projects(projects_now())),
        Op::Show(_) => {
            log("channel: show asked");
            show(hwnd, Instant::now(), false);
            Ok(Reply::Done)
        }
        Op::WriteBuild(w) => {
            let started = super::write::start(hwnd, w);
            if let Err(why) = &started {
                log(&format!("channel: write_build refused: {why}"));
            }
            started
        }
        Op::KeepOriginal(k) => {
            let started = super::write::start_keep(hwnd, k);
            if let Err(why) = &started {
                log(&format!("channel: keep_original refused: {why}"));
            }
            started
        }
        Op::Menu(m) => Ok(Reply::Menu(link::MenuReply {
            lines: scene(m.which).lines,
        })),
        Op::Choose(c) => choose(hwnd, c),
        other => Err(format!("{}: not for the tray's thread", other.name())),
    };
    // the asking thread may have given up waiting: nobody to tell then
    let _ = ask.reply.send(result);
}

fn find_line(lines: &[MenuLine], choose: &link::Choose) -> Option<MenuLine> {
    for line in lines {
        if let Some(id) = choose.id
            && line.id == Some(id)
        {
            return Some(line.clone());
        }
        if let Some(key) = choose.key.as_deref()
            && line
                .key
                .as_deref()
                .is_some_and(|k| k.eq_ignore_ascii_case(key))
        {
            return Some(line.clone());
        }
        if let Some(found) = find_line(&line.submenu, choose) {
            return Some(found);
        }
    }
    None
}

/// Resolves `choose` against the menu a show would build: the front menu for a key, any menu
/// that holds the command id for an id (the Manager's menu carries the project commands).
fn resolve(choose: &link::Choose) -> Result<(MenuLine, super::Scene), String> {
    match (&choose.id, &choose.key) {
        (None, None) => return Err("choose needs an id or a key".into()),
        (Some(_), Some(_)) => return Err("choose takes an id or a key, not both".into()),
        _ => {}
    }
    let front = scene(MenuFor::Front);
    if let Some(line) = find_line(&front.lines, choose) {
        return Ok((line, front));
    }
    if choose.id.is_some() {
        for which in [MenuFor::Manager, MenuFor::Tray, MenuFor::Tia] {
            let sc = scene(which);
            if let Some(line) = find_line(&sc.lines, choose) {
                return Ok((line, sc));
            }
        }
    }
    Err(match (&choose.id, &choose.key) {
        (Some(id), _) => format!("no command {id} in the menu"),
        (_, Some(key)) => format!("no enabled or disabled row with key {key} in the menu"),
        _ => "choose needs an id or a key".into(),
    })
}

fn choose(hwnd: HWND, c: &link::Choose) -> Result<Reply, String> {
    let (line, sc) = resolve(c)?;
    let id = line.id.ok_or("the chosen line is no command")?;
    if line.enabled == Some(false) {
        return Err(line
            .reason
            .unwrap_or_else(|| "the command is disabled".into()));
    }
    let command = Command::from_id(id).ok_or_else(|| format!("unknown command {id}"))?;
    if c.dry_run {
        let holder = WriteLock::system()
            .holder()
            .map(|w| format!("{} ({})", w.who, w.project));
        let chosen = menu::preview(command, &sc.infos, &sc.busy, holder.as_deref())?;
        return Ok(Reply::Chosen(link::Chosen {
            dry_run: true,
            ..chosen
        }));
    }
    log(&format!("menu choose {id} via pipe"));
    let run = execute_command(hwnd, id, &sc.infos)?;
    Ok(Reply::Chosen(link::Chosen {
        run,
        command: command.title().into(),
        project: line.project,
        ..link::Chosen::default()
    }))
}

fn listening() -> Option<&'static Arc<Hub>> {
    HUB.get().filter(|h| h.subscribers() > 0)
}

/// An event of a write to the subscribers (from the write's thread).
pub(super) fn send(event: &Event) {
    if let Some(hub) = listening() {
        hub.publish(event);
    }
}

/// `state` to the subscribers: a run started or ended.
pub(super) fn publish() {
    let Some(hub) = listening() else { return };
    let state = projects_now();
    LAST.with(|l| *l.borrow_mut() = Some(key(&state)));
    hub.publish(&Event::State(state));
}

/// What a change of makes a `state` worth sending: the projects open, the active one, the run,
/// and whether they are quiet (sclbench-gui compares a project with its project file only then,
/// so an editor closed after a compile must reach it).
fn key(p: &link::Projects) -> String {
    let mut k = format!("{}|{}", p.manager, p.running.is_some());
    for project in &p.projects {
        k += &format!(
            "|{}:{:?}:{}:{}:{}",
            project.name, project.path, project.online, project.active, project.quiet
        );
    }
    k
}

/// The poll (`LINK_TIMER`): the projects open in the Manager, read from its windows' titles only
/// (no selection, no sync folder), against those of the last `state`.
pub(super) fn watch() {
    if listening().is_none() {
        return;
    }
    let found = scan();
    let (list, active) = detect_in(&found);
    let running = with(|s| s.run.is_some());
    // as `gather` says it: no run, no dialog of the Manager, no editor open
    let quiet = !running && found.manager_dialogs.is_empty() && found.editor_titles.is_empty();
    let quick = link::Projects {
        manager: !found.managers.is_empty(),
        projects: list
            .iter()
            .enumerate()
            .map(|(i, p)| link::Project {
                name: p.name.clone(),
                path: p.path.clone(),
                online: p.online,
                active: Some(i) == active,
                quiet,
                ..link::Project::default()
            })
            .collect(),
        running: running.then(link::Running::default),
    };
    let changed = LAST.with(|l| l.borrow().as_deref() != Some(key(&quick).as_str()));
    if changed {
        publish();
    }
}
