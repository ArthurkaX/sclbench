//! s7daemon as the window sees it (SPEC gint 2.4, 3.2, 3.5): a dot in the top bar with its line,
//! a popover with what the daemon said and its buttons. The watcher ([`watch`]) runs on a thread
//! of its own and hands each answer over a channel to a task of the window, which keeps the last
//! one as a global and redraws; nothing waits in a frame. On Linux there is no daemon: no global,
//! no dot. [`gate`] is the other way: `--open` and the GUI's single instance.

pub mod drift;
pub mod gate;
pub mod keep;
pub mod manager;
mod runs;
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
/// The limit of one fresh `projects` probe's connect, hello and answer: a peer holding the pipe
/// open without replying must not keep the monitor's thread alive past its card.
const PROBE_LIMIT: Duration = Duration::from_millis(500);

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

/// A fresh `projects` answer, on a connection of its own (never the subscription's cached one).
fn fresh_projects() -> Result<Projects, String> {
    let connector = connector().ok_or_else(|| "no s7daemon on this platform".to_string())?;
    match watch::call_within(&*connector, &me(), Op::Projects, PROBE_LIMIT)? {
        Reply::Projects(projects) => Ok(projects),
        _ => Err("s7daemon answered projects with another reply".into()),
    }
}

/// `s7daemon.exe` beside this program, as `win_pack.py` lays them out.
fn daemon_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.join("s7daemon.exe")).filter(|p| p.is_file())
}

/// What the window's task gets from the threads: the watcher's looks and events, the answers to
/// a write and its cancel.
#[derive(Debug)]
enum Note {
    Seen(Seen),
    Event(Event),
    Write {
        generation: u64,
        answer: Result<Reply, String>,
    },
    Cancel(Result<Reply, String>),
    Keep {
        generation: u64,
        dry_run: bool,
        answer: Result<Reply, String>,
    },
    /// The fresh probes of an accepted run saw the daemon no longer running it.
    RunLost {
        kind: runs::Kind,
        run: String,
    },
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
    keep: keep::Card,
    write_watch: runs::Watch,
    keep_watch: runs::Watch,
    write_monitor: Option<runs::Monitor>,
    keep_monitor: Option<runs::Monitor>,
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
                // A cached status never settles an accepted run on its own; a watcher that saw
                // the daemon gone does settle it (as lost), while its late Done may still arrive.
                // The request's own answer settles a card still waiting for it.
                let gone = matches!(seen, Seen::NotRunning { .. } | Seen::Failed(_));
                let keep_run = gone
                    .then(|| self.keep.running_run().map(str::to_string))
                    .flatten();
                let keep_lost = keep_run.is_some() && self.keep.seen(&seen);
                let mut changed = self.take(seen) || keep_lost;
                if gone {
                    if let Some(run) = self.write.running_run().map(str::to_string) {
                        self.write_watch.mark_lost(&run);
                        changed |= self.write.lost(&run);
                    }
                    if let Some(run) = keep_run {
                        self.keep_watch.mark_lost(&run);
                    }
                }
                if !matches!(self.write, Card::Running(_)) {
                    self.write_monitor = None;
                }
                if self.keep.running_run().is_none() {
                    self.keep_monitor = None;
                }
                changed
            }
            Note::Event(event) => {
                let mut changed = false;
                if let Some(event) = self.write_watch.event(event.clone()) {
                    changed |= self.write.take(&event);
                }
                if let Some(event) = self.keep_watch.event(event) {
                    changed |= self.keep.take(&event);
                }
                if !matches!(self.write, Card::Running(_)) {
                    self.write_monitor = None;
                }
                if self.keep.running_run().is_none() {
                    self.keep_monitor = None;
                }
                changed
            }
            Note::Write { generation, answer } => {
                if !self.write_watch.waiting(generation) {
                    return false;
                }
                match answer {
                    Ok(Reply::Accepted(a)) => {
                        let run = a.run;
                        let events = self
                            .write_watch
                            .accepted(generation, run.clone())
                            .unwrap_or_default();
                        if !self.write.accepted(run.clone()) {
                            self.write_watch.clear_active(&run);
                            self.write_monitor = None;
                            return false;
                        }
                        let mut changed = true;
                        for event in events {
                            changed |= self.write.take(&event);
                        }
                        if matches!(self.write, Card::Running(_)) {
                            self.follow_write(run);
                        } else {
                            self.write_watch.clear_active(&run);
                            self.write_monitor = None;
                        }
                        changed
                    }
                    other => {
                        self.write_watch.refused(generation);
                        self.write_monitor = None;
                        match other {
                            Ok(_) => false,
                            Err(why) => {
                                self.write = Card::Refused(why);
                                true
                            }
                        }
                    }
                }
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
            Note::Keep {
                generation,
                dry_run,
                answer,
            } => {
                if !self.keep_watch.waiting(generation) {
                    return false;
                }
                match answer {
                    Ok(Reply::Accepted(a)) => {
                        let run = a.run;
                        let events = self
                            .keep_watch
                            .accepted(generation, run.clone())
                            .unwrap_or_default();
                        let mut changed = self.keep.reply(
                            dry_run,
                            Ok(Reply::Accepted(sclbench_link::Accepted {
                                run: run.clone(),
                            })),
                        );
                        for event in events {
                            changed |= self.keep.take(&event);
                        }
                        if self.keep.running_run().is_some() {
                            self.follow_keep(run);
                        } else {
                            self.keep_watch.clear_active(&run);
                            self.keep_monitor = None;
                        }
                        changed
                    }
                    other => {
                        self.keep_watch.refused(generation);
                        self.keep_monitor = None;
                        self.keep.reply(dry_run, other)
                    }
                }
            }
            Note::RunLost { kind, run } => match kind {
                runs::Kind::Write => {
                    if !self.write_watch.mark_lost(&run) {
                        return false;
                    }
                    self.write_monitor = None;
                    self.write.lost(&run)
                }
                runs::Kind::Keep => {
                    if !self.keep_watch.mark_lost(&run) {
                        return false;
                    }
                    self.keep_monitor = None;
                    self.keep.lost(&run)
                }
            },
        }
    }

    /// Fresh `projects` answers for an accepted run, independently of the subscription.
    fn follow_write(&mut self, run: String) {
        self.write_monitor = None;
        let notes = self.notes.clone();
        let lost = run.clone();
        self.write_monitor = Some(runs::monitor(run, fresh_projects, move || {
            let _ = notes.send_blocking(Note::RunLost {
                kind: runs::Kind::Write,
                run: lost,
            });
        }));
    }

    fn follow_keep(&mut self, run: String) {
        self.keep_monitor = None;
        let notes = self.notes.clone();
        let lost = run.clone();
        self.keep_monitor = Some(runs::monitor(run, fresh_projects, move || {
            let _ = notes.send_blocking(Note::RunLost {
                kind: runs::Kind::Keep,
                run: lost,
            });
        }));
    }

    /// A fresh daemon state with no answer yet.
    fn new(wake: std::sync::mpsc::Sender<Wake>, notes: async_channel::Sender<Note>) -> Daemon {
        Daemon {
            seen: None,
            found: HashSet::new(),
            hello_at: Instant::now(),
            wake,
            notes,
            write: Card::Idle,
            keep: keep::Card::Idle,
            write_watch: runs::Watch::default(),
            keep_watch: runs::Watch::default(),
            write_monitor: None,
            keep_monitor: None,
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
    cx.set_global(Daemon::new(wake.clone(), notes));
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
                    .is_some_and(|d| matches!(d.write, Card::Running(_)) || d.keep.active());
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

/// Step 6's keep-original as the window shows it: what the watcher saw last, and the card;
/// none where there is no daemon (Linux).
pub fn keep_state(cx: &App) -> Option<(Option<&Seen>, &keep::Card)> {
    let d = cx.try_global::<Daemon>()?;
    Some((d.seen.as_ref(), &d.keep))
}

/// The keep card set by the window (a confirmation cancelled, a new check).
pub fn set_keep_card(card: keep::Card, cx: &mut App) {
    if cx.has_global::<Daemon>() {
        cx.global_mut::<Daemon>().keep = card;
    }
}

/// Closes the keep confirmation of `sclb` when its block is missing from the written copy now;
/// whether it closed.
pub fn close_missing_keep(sclb: &str, missing: &[String], cx: &mut App) -> bool {
    if !cx.has_global::<Daemon>() {
        return false;
    }
    cx.global_mut::<Daemon>().keep.close_missing(sclb, missing)
}

/// The dry run of keeping `block` asked over the link; its report comes to the card.
pub fn keep_dry_run(sclb: String, block: String, offer: keep::Offer, cx: &mut App) {
    let Some(d) = cx.try_global::<Daemon>() else {
        return;
    };
    if !d.keep.can_start() {
        return;
    }
    let notes = d.notes.clone();
    let generation = {
        let d = cx.global_mut::<Daemon>();
        d.keep = keep::Card::checking(sclb.clone(), block.clone(), offer);
        d.keep_watch.start()
    };
    std::thread::spawn(move || {
        let request = sclbench_link::KeepOriginal {
            sclb,
            block,
            reason: String::new(),
            plc: None,
            dry_run: true,
            fingerprint: None,
        };
        let answer = match connector() {
            Some(c) => watch::call(&*c, &me(), Op::KeepOriginal(request)),
            None => Err("no s7daemon on this platform".into()),
        };
        let _ = notes.send_blocking(Note::Keep {
            generation,
            dry_run: true,
            answer,
        });
    });
}

/// The confirmed keep of `block` asked over the link; the confirmation's preview
/// supplies the copy and backup folder until the run's own events tell more.
pub fn keep_original(sclb: String, block: String, reason: String, cx: &mut App) {
    let Some(d) = cx.try_global::<Daemon>() else {
        return;
    };
    let (preview, offer) = match &d.keep {
        keep::Card::Confirm {
            sclb: here,
            block: named,
            offer,
            preview,
        } if here == &sclb && named.eq_ignore_ascii_case(&block) => (preview.clone(), *offer),
        _ => return,
    };
    let notes = d.notes.clone();
    let generation = {
        let d = cx.global_mut::<Daemon>();
        d.keep = keep::Card::starting(&preview, sclb.clone(), block.clone(), offer);
        d.keep_watch.start()
    };
    std::thread::spawn(move || {
        let request = sclbench_link::KeepOriginal {
            sclb,
            block,
            reason,
            plc: None,
            dry_run: false,
            fingerprint: Some(preview.fingerprint.clone()),
        };
        let answer = match connector() {
            Some(c) => watch::call(&*c, &me(), Op::KeepOriginal(request)),
            None => Err("no s7daemon on this platform".into()),
        };
        let _ = notes.send_blocking(Note::Keep {
            generation,
            dry_run: false,
            answer,
        });
    });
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
    if cx.try_global::<Daemon>().is_none() {
        return;
    }
    let (notes, generation) = {
        let d = cx.global_mut::<Daemon>();
        (d.notes.clone(), d.write_watch.start())
    };
    std::thread::spawn(move || {
        let answer = match connector() {
            Some(c) => watch::call(&*c, &me(), Op::WriteBuild(w)),
            None => Err("no s7daemon on this platform".into()),
        };
        let _ = notes.send_blocking(Note::Write { generation, answer });
    });
}

/// `cancel` of the write going on.
pub fn cancel_write(cx: &mut App) {
    if cx.try_global::<Daemon>().is_none() {
        return;
    }
    let d = cx.global_mut::<Daemon>();
    let Card::Running(r) = &mut d.write else {
        return;
    };
    if r.cancel.is_some() {
        return;
    }
    // the button is disabled and the text says so at once; the daemon's own answer replaces it
    r.cancel = Some("cancelling…".into());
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

#[cfg(test)]
mod tests {
    use super::{Card, Daemon, Note, Seen, keep, runs};
    use sclbench_link::{Accepted, Event, Finished, Hello, Projects, Reply};
    use std::sync::mpsc::channel;

    fn daemon() -> (Daemon, async_channel::Receiver<Note>) {
        let (notes, told) = async_channel::unbounded();
        let (wake, _) = channel();
        (Daemon::new(wake, notes), told)
    }

    fn asking() -> Card {
        Card::Asking {
            what: "write".into(),
            copy: r"D:\S7\Plant_A_R".into(),
            log: "import.log".into(),
            plan: &sclbench_link::words::NEW_COPY,
        }
    }

    fn done(run: &str) -> Event {
        Event::Done(Finished {
            run: run.into(),
            report: serde_json::json!({
                "ok": true, "end": "written", "name": "Plant_A_R",
                "copy": r"D:\S7\Plant_A_R", "log": "import.log", "compiled": 1,
                "failed": [], "put_back": false, "problems": [], "summary": "written"
            }),
        })
    }

    fn up_idle() -> Seen {
        Seen::Up {
            hello: Hello::new(sclbench_link::DAEMON, "0.1.0", 0),
            projects: Projects {
                manager: true,
                projects: Vec::new(),
                running: None,
            },
        }
    }

    /// The daemon's fast Done arrives before its Accepted answer: it is kept by run id and
    /// applied when the run is accepted.
    #[test]
    fn done_before_accepted_is_applied_at_acceptance() {
        let (mut d, _told) = daemon();
        d.write = asking();
        let generation = d.write_watch.start();
        assert!(!d.note(Note::Event(done("w1"))));
        assert!(matches!(d.write, Card::Asking { .. }));
        assert!(d.note(Note::Write {
            generation,
            answer: Ok(Reply::Accepted(Accepted { run: "w1".into() })),
        }));
        let Card::Done(w) = &d.write else {
            panic!("not done: {:?}", d.write)
        };
        assert_eq!(w.compiled, 1);
        assert!(d.write_monitor.is_none());

        // keep alike (dry run: Done before Accepted ends in its confirmation/refusal)
        let preview = keep::Preview {
            block: "FC100".into(),
            copy: r"D:\S7\Plant_R".into(),
            folder: "00000001".into(),
            plc: "PLC".into(),
            sources: Vec::new(),
            callers: Vec::new(),
            backup: String::new(),
            warnings: Vec::new(),
            fingerprint: "fp".into(),
        };
        d.keep = keep::Card::starting(&preview, "P.sclb".into(), "FC100".into(), keep::Offer::Keep);
        let generation = d.keep_watch.start();
        assert!(!d.note(Note::Event(Event::Done(Finished {
            run: "k1".into(),
            report: serde_json::json!({
                "ok": true, "dry_run": false, "block": "FC100",
                "copy": r"D:\S7\Plant_R", "summary": "FC100 kept as the original"
            }),
        }))));
        assert!(d.note(Note::Keep {
            generation,
            dry_run: false,
            answer: Ok(Reply::Accepted(Accepted { run: "k1".into() })),
        }));
        assert!(matches!(d.keep, keep::Card::Done { .. }), "{:?}", d.keep);
        assert!(d.keep_monitor.is_none());
    }

    /// A late answer of an older request is not taken for a newer one.
    #[test]
    fn a_late_reply_is_not_taken_for_a_newer_request() {
        let (mut d, _told) = daemon();
        d.write = asking();
        let old = d.write_watch.start();
        let new = d.write_watch.start();
        assert!(!d.note(Note::Write {
            generation: old,
            answer: Ok(Reply::Accepted(Accepted { run: "w1".into() })),
        }));
        assert!(matches!(d.write, Card::Asking { .. }));
        assert!(d.note(Note::Write {
            generation: new,
            answer: Ok(Reply::Accepted(Accepted { run: "w2".into() })),
        }));
        assert!(matches!(&d.write, Card::Running(r) if r.run == "w2"));
        // a late refusal of the old request does not touch the new card either
        assert!(!d.note(Note::Write {
            generation: old,
            answer: Err("old refusal".into()),
        }));
        assert!(matches!(&d.write, Card::Running(r) if r.run == "w2"));
        d.write_monitor = None;
    }

    /// Cached idle before or after Accepted never settles the card; the fresh probes' lost note
    /// does, and only then its late Done sets the true end.
    #[test]
    fn both_orders_of_idle_and_accepted() {
        for idle_first in [true, false] {
            let (mut d, told) = daemon();
            d.write = asking();
            let generation = d.write_watch.start();
            if idle_first {
                d.note(Note::Seen(up_idle()));
                assert!(matches!(d.write, Card::Asking { .. }));
            }
            assert!(d.note(Note::Write {
                generation,
                answer: Ok(Reply::Accepted(Accepted { run: "w1".into() })),
            }));
            assert!(matches!(d.write, Card::Running(_)));
            // a cached idle before or after acceptance is not the fresh answer
            d.note(Note::Seen(up_idle()));
            assert!(matches!(d.write, Card::Running(_)));
            assert!(told.try_recv().is_err());
            // the fresh probes' note ends it as lost; its late Done still sets the true end
            assert!(d.note(Note::RunLost {
                kind: runs::Kind::Write,
                run: "w1".into(),
            }));
            assert!(matches!(d.write, Card::Lost { .. }), "{:?}", d.write);
            assert!(d.note(Note::Event(done("w1"))));
            let Card::Done(w) = &d.write else {
                panic!("not done: {:?}", d.write)
            };
            assert_eq!(w.compiled, 1);
            assert!(d.write_monitor.is_none());
        }
    }

    /// A watcher connection failure while waiting for a request's answer does not end the card:
    /// the request's own answer decides (accepted runs and lost probes as before).
    #[test]
    fn a_watcher_failure_before_accepted_leaves_the_answer_to_decide() {
        for dry_run in [true, false] {
            let (mut d, _told) = daemon();
            let generation = if dry_run {
                d.keep = keep::Card::checking("P.sclb".into(), "FC100".into(), keep::Offer::Keep);
                d.keep_watch.start()
            } else {
                let preview = keep::Preview {
                    block: "FC100".into(),
                    copy: r"D:\S7\Plant_R".into(),
                    folder: "00000001".into(),
                    plc: "PLC".into(),
                    sources: Vec::new(),
                    callers: Vec::new(),
                    backup: String::new(),
                    warnings: Vec::new(),
                    fingerprint: "fp".into(),
                };
                d.keep = keep::Card::starting(
                    &preview,
                    "P.sclb".into(),
                    "FC100".into(),
                    keep::Offer::Keep,
                );
                d.keep_watch.start()
            };
            d.note(Note::Seen(Seen::Failed("pipe closed".into())));
            assert!(
                matches!(
                    d.keep,
                    keep::Card::Checking { .. } | keep::Card::Starting { .. }
                ),
                "{:?}",
                d.keep
            );
            assert!(d.note(Note::Keep {
                generation,
                dry_run,
                answer: Ok(Reply::Accepted(Accepted { run: "k1".into() })),
            }));
            assert!(
                matches!(&d.keep, keep::Card::CheckRun(r) | keep::Card::Running(r) if r.run == "k1"),
                "{:?}",
                d.keep
            );
            d.keep_monitor = None;
        }
    }

    /// A daemon restarting between a look's answers loses the old run: the cached NotRunning
    /// settles it as lost (as before), the new daemon's idle Up does not undo that, and the
    /// monitor's stale note is ignored.
    #[test]
    fn a_daemon_restarted_within_one_look() {
        let (mut d, _told) = daemon();
        d.write = asking();
        let generation = d.write_watch.start();
        assert!(d.note(Note::Write {
            generation,
            answer: Ok(Reply::Accepted(Accepted { run: "w1".into() })),
        }));
        d.note(Note::Seen(Seen::NotRunning { can_start: true }));
        assert!(matches!(d.write, Card::Lost { .. }), "{:?}", d.write);
        let mut new = up_idle();
        if let Seen::Up { hello, .. } = &mut new {
            *hello = Hello::new(sclbench_link::DAEMON, "0.1.0", 1);
        }
        d.note(Note::Seen(new));
        assert!(matches!(d.write, Card::Lost { .. }), "{:?}", d.write);
        assert!(!d.note(Note::RunLost {
            kind: runs::Kind::Write,
            run: "w1".into(),
        }));
        assert!(matches!(d.write, Card::Lost { .. }), "{:?}", d.write);
    }
}
