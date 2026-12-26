//! s7daemon as the window sees it (SPEC gint 2.4, 3.2, 3.5): a dot in the top bar with its line,
//! a popover with what the daemon said and its buttons. The watcher ([`watch`]) runs on a thread
//! of its own and hands each answer over a channel to a task of the window, which keeps the last
//! one as a global and redraws; nothing waits in a frame. On Linux there is no daemon: no global,
//! no dot. [`gate`] is the other way: `--open` and the GUI's single instance.

pub mod drift;
pub mod gate;
pub mod manager;
pub mod status;
pub mod watch;
pub mod write;

use crate::tree::icons::Dot;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    popover::Popover,
    v_flex,
};
use gpui_kit::*;
use sclbench_link::{
    Cancel, Client, Connector, Event, GUI, Hello, Op, Projects, Reply, Show, WriteBuild,
};
use status::{Action, Seen, Tone};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use watch::Wake;
use write::Card;

/// How often the window looks for a daemon while it has the focus and none is subscribed to.
const LOOK_EVERY: Duration = Duration::from_secs(5);
/// How often the card of a write going on is drawn again: its time moves on between events.
const TICK: Duration = Duration::from_secs(1);

static STARTED: OnceLock<Instant> = OnceLock::new();

/// This program's hello.
pub fn me() -> Hello {
    let since = STARTED.get_or_init(Instant::now).elapsed().as_secs();
    Hello::new(GUI, env!("CARGO_PKG_VERSION"), since)
}

/// The daemon's channel in this session; none where there is no daemon (Linux).
fn connector() -> Option<Box<dyn Connector + Send>> {
    #[cfg(windows)]
    return Some(Box::new(sclbench_link::pipe::PipeConnector::of(
        sclbench_link::DAEMON,
    )));
    #[cfg(not(windows))]
    None
}

/// `s7daemon.exe` beside this program, as `win_pack.py` lays them out.
fn daemon_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.join("s7daemon.exe")).filter(|p| p.is_file())
}

/// What the window's task gets from the threads: the watcher's looks and events, the answers to
/// a write and its cancel.
enum Note {
    Seen(Seen),
    Event(Event),
    Write(Result<Reply, String>),
    Cancel(Result<Reply, String>),
}

/// The watcher's last answer, for the top bar and step 1's card, and step 6's write. A window
/// observes it (`observe_global`) to act on each answer outside its frame.
pub struct Daemon {
    seen: Option<Seen>,
    /// Which project files of the Manager's projects are on disk (beside each folder, and the
    /// one its sync folder names), looked at on a background thread after each answer.
    found: HashSet<PathBuf>,
    /// When the daemon of the last hello was seen first: its `since_s` counts on from there.
    hello_at: Instant,
    wake: Sender<Wake>,
    notes: async_channel::Sender<Note>,
    write: Card,
}

impl Global for Daemon {}

impl Daemon {
    fn up_s(&self) -> u64 {
        let since = match &self.seen {
            Some(Seen::Up { hello, .. } | Seen::Other(hello)) => hello.since_s,
            _ => 0,
        };
        since + self.hello_at.elapsed().as_secs()
    }

    /// A note of the threads taken in; whether the window changes.
    fn note(&mut self, note: Note) -> bool {
        match note {
            Note::Seen(seen) => {
                let lost = self.write.seen(&seen);
                self.take(seen) || lost
            }
            Note::Event(event) => self.write.take(&event),
            Note::Write(Ok(Reply::Accepted(a))) => {
                self.write.accepted(a.run);
                true
            }
            Note::Write(Ok(_)) => false,
            Note::Write(Err(why)) => {
                self.write = Card::Refused(why);
                true
            }
            Note::Cancel(answer) => match &mut self.write {
                Card::Running(r) => {
                    r.cancel = Some(match answer {
                        Ok(_) => "cancel asked: the write stops after its step".into(),
                        Err(why) => why,
                    });
                    true
                }
                _ => false,
            },
        }
    }

    fn take(&mut self, seen: Seen) -> bool {
        if self.seen.as_ref() == Some(&seen) {
            return false;
        }
        let hello = |s: &Option<Seen>| match s {
            Some(Seen::Up { hello, .. } | Seen::Other(hello)) => Some(hello.clone()),
            _ => None,
        };
        let fresh = Some(seen);
        if hello(&self.seen) != hello(&fresh) {
            self.hello_at = Instant::now();
        }
        self.seen = fresh;
        true
    }
}

/// The watcher started, its answers kept; a look every 5 s while the window has the focus.
pub fn start(cx: &mut App) {
    let Some(connector) = connector() else { return };
    let (wake, woken) = std::sync::mpsc::channel();
    let (tell, told) = async_channel::unbounded::<Note>();
    let notes = tell.clone();
    std::thread::spawn(move || {
        let can_start = || daemon_exe().is_some();
        let hear = |event| tell.send_blocking(Note::Event(event)).is_ok();
        watch::run(
            &*connector,
            &me(),
            &woken,
            &can_start,
            &|seen| tell.send_blocking(Note::Seen(seen)).is_ok(),
            &hear,
        );
    });
    let _ = wake.send(Wake::Look);
    cx.set_global(Daemon {
        seen: None,
        found: HashSet::new(),
        hello_at: Instant::now(),
        wake: wake.clone(),
        notes,
        write: Card::Idle,
    });
    cx.spawn(async move |cx| {
        while let Ok(note) = told.recv().await {
            cx.update(|cx| {
                if cx.global_mut::<Daemon>().note(note) {
                    cx.refresh_windows();
                    look_at_files(cx);
                }
            });
        }
    })
    .detach();
    // the write's card counts its seconds while it runs, and only then
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(TICK).await;
            cx.update(|cx| {
                let running = cx
                    .try_global::<Daemon>()
                    .is_some_and(|d| matches!(d.write, Card::Running(_)));
                if running {
                    cx.refresh_windows();
                }
            });
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(LOOK_EVERY).await;
            let focused = cx.update(|cx| cx.active_window().is_some());
            if focused && wake.send(Wake::Look).is_err() {
                break;
            }
        }
    })
    .detach();
}

/// What the daemon said last; none on Linux and before its first answer.
pub fn seen(cx: &App) -> Option<&Seen> {
    cx.try_global::<Daemon>()?.seen.as_ref()
}

/// The Manager's projects as the daemon said them last, when it answers.
pub fn projects(cx: &App) -> Option<&Projects> {
    match seen(cx)? {
        Seen::Up { projects, .. } => Some(projects),
        _ => None,
    }
}

/// Step 1's card from the last answer and the project files found for it.
pub fn manager_card(cx: &App) -> Option<manager::Card> {
    let daemon = cx.try_global::<Daemon>()?;
    let seen = daemon.seen.as_ref()?;
    Some(manager::card(seen, &me(), &|p| daemon.found.contains(p)))
}

/// The project files the card may name, looked at again on a background thread (a share may
/// be slow): after each answer, and when the welcome screen shows again (one may have been made).
pub fn look_at_files(cx: &mut App) {
    let Some(projects) = projects(cx).cloned() else {
        return;
    };
    cx.spawn(async move |cx| {
        let found = cx
            .background_executor()
            .spawn(async move { files_of(&projects) })
            .await;
        cx.update(|cx| {
            if let Some(daemon) = cx.try_global::<Daemon>()
                && daemon.found != found
            {
                cx.global_mut::<Daemon>().found = found;
                cx.refresh_windows();
            }
        });
    })
    .detach();
}

/// Those of the project files beside each project's folder and named by its sync folder that
/// are there.
fn files_of(projects: &Projects) -> HashSet<PathBuf> {
    (projects.projects.iter())
        .flat_map(|q| {
            let beside = q
                .path
                .as_deref()
                .map(|p| crate::sys::text::beside(Path::new(p)));
            [beside, q.sclb.as_deref().map(PathBuf::from)]
        })
        .flatten()
        .filter(|p| p.is_file())
        .collect()
}

/// `Start s7daemon` of a card: as the popover's button.
pub fn start_clicked(cx: &mut App) {
    run(Action::Start, cx);
}

/// The dot, its line and the popover; nothing before the first answer, nothing on Linux.
/// `here`: the project open in the window.
pub fn indicator(here: &Path, cx: &App) -> Option<AnyElement> {
    let daemon = cx.try_global::<Daemon>()?;
    let seen = daemon.seen.as_ref()?;
    let view = status::view(seen, &me(), Some(here), daemon.up_s());
    let color = tone_color(view.tone, cx);
    let here = here.to_path_buf();
    // in a narrow bar the line ends in an ellipsis; the tooltip holds it whole
    let trigger = Button::new("step7-status")
        .ghost()
        .small()
        .flex_shrink(1.)
        .min_w_0()
        .tooltip(view.label.clone())
        .child(
            h_flex()
                .min_w_0()
                .gap_1()
                .child(div().flex_none().child(Dot::full(color).render()))
                .child(div().min_w_0().truncate().child(view.label)),
        );
    let popover = Popover::new("step7")
        .trigger_style(StyleRefinement::default().flex_shrink(1.).min_w_0())
        .trigger(trigger)
        .content(move |_, _, cx| popover(&here, cx));
    Some(popover.into_any_element())
}

fn tone_color(tone: Tone, cx: &App) -> Hsla {
    let theme = cx.theme();
    match tone {
        Tone::Green => theme.success,
        Tone::Grey => theme.muted_foreground,
        Tone::Amber => theme.warning,
    }
}

/// The popover's content, read again at each frame from the last answer.
fn popover(here: &Path, cx: &App) -> Div {
    let body = v_flex().gap_2().text_sm().min_w(px(360.)).child("STEP 7");
    let Some(daemon) = cx.try_global::<Daemon>() else {
        return body;
    };
    let Some(seen) = &daemon.seen else {
        return body.child("looking for s7daemon…");
    };
    let view = status::view(seen, &me(), Some(here), daemon.up_s());
    let muted = cx.theme().muted_foreground;
    let lines = view
        .lines
        .into_iter()
        .map(|line| div().text_color(muted).child(line));
    let buttons = view
        .buttons
        .into_iter()
        .enumerate()
        .map(|(i, (act, label))| {
            Button::new(("step7-action", i))
                .label(label)
                .small()
                .on_click(move |_, _, cx| run(act.clone(), cx))
        });
    body.children(lines)
        .child(h_flex().gap_2().children(buttons))
}

fn run(action: Action, cx: &mut App) {
    match action {
        Action::Show => {
            std::thread::spawn(show);
        }
        Action::OpenSync(dir) => {
            // the shell pumps the window's messages while it opens: never from a click handler
            std::thread::spawn(move || {
                if let Err(e) = crate::platform::open_path(Path::new(&dir)) {
                    eprintln!("{dir}: {e}");
                }
            });
        }
        Action::Start => {
            let wake = cx.try_global::<Daemon>().map(|d| d.wake.clone());
            std::thread::spawn(move || start_daemon(wake));
        }
    }
}

/// Step 6's write as the window shows it: what the watcher saw last, and the card; none where
/// there is no daemon (Linux).
pub fn write_state(cx: &App) -> Option<(Option<&Seen>, &Card)> {
    let d = cx.try_global::<Daemon>()?;
    Some((d.seen.as_ref(), &d.write))
}

/// The card set by the window (the build before the write, a new start).
pub fn set_card(card: Card, cx: &mut App) {
    if cx.has_global::<Daemon>() {
        cx.global_mut::<Daemon>().write = card;
    }
}

/// `write_build` sent on a thread of its own; the answer comes to the card.
pub fn write_build(w: WriteBuild, cx: &mut App) {
    let Some(d) = cx.try_global::<Daemon>() else {
        return;
    };
    let notes = d.notes.clone();
    std::thread::spawn(move || {
        let answer = match connector() {
            Some(c) => watch::call(&*c, &me(), Op::WriteBuild(w)),
            None => Err("no s7daemon on this platform".into()),
        };
        let _ = notes.send_blocking(Note::Write(answer));
    });
}

/// `cancel` of the write going on.
pub fn cancel_write(cx: &mut App) {
    let Some(d) = cx.try_global::<Daemon>() else {
        return;
    };
    let Card::Running(r) = &d.write else { return };
    let (notes, run) = (d.notes.clone(), r.run.clone());
    std::thread::spawn(move || {
        let answer = match connector() {
            Some(c) => watch::call(&*c, &me(), Op::Cancel(Cancel { run: Some(run) })),
            None => Err("no s7daemon on this platform".into()),
        };
        let _ = notes.send_blocking(Note::Cancel(answer));
    });
}

/// Start s7daemon (the card's button, as the popover's).
pub fn start_from_card(cx: &mut App) {
    run(Action::Start, cx);
}

/// `show`, the daemon allowed to come to the front first (this click is the user's).
fn show() {
    let Some(connector) = connector() else { return };
    let done = Client::connect(&*connector, me()).and_then(|mut client| {
        #[cfg(windows)]
        sclbench_link::pipe::let_take_foreground(client.peer.pid);
        client.call(Op::Show(Show::default()))
    });
    if let Err(e) = done {
        eprintln!("s7daemon: show: {e}");
    }
}

/// `s7daemon.exe` beside this program, then looks until it answers (it serves its pipe once
/// its tray is up, a second or two).
fn start_daemon(wake: Option<Sender<Wake>>) {
    let Some(exe) = daemon_exe() else { return };
    if let Err(e) = std::process::Command::new(&exe).spawn() {
        eprintln!("{}: {e}", exe.display());
        return;
    }
    for wait in [1, 2, 4] {
        std::thread::sleep(Duration::from_secs(wait));
        if let Some(wake) = &wake {
            let _ = wake.send(Wake::Look);
        }
    }
}
