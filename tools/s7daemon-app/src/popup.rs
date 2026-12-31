//! The quick window drawn with gpui in the look of cds-text-sync's (`WidgetView`, `Palette`): a
//! dark card 460 px wide, a 64 px header (the branch mark and name, the project and the time, the
//! sync folder under them, a pill with the connection, the `changed:` line), 44 px rows with the
//! key in a badge, the label and a grey monospace hint, a footer with the keys. Keys and the mouse
//! go through one selection (`nav`): the pointer moving over a row selects it, a click is its key.
//! The window itself (hidden, shown, owned, rounded) is the host's: this view draws, takes the
//! input and runs the branch page's git off the UI thread.

use crate::nav::{CommitPrompt, Key, Nav, Outcome};
use crate::theme::*;
use gpui_kit::*;
use s7daemon::config::Hotkey;
use s7daemon::desktop::branches;
use s7daemon::desktop::menu::{Action, Command, ProjectInfo};
use s7daemon::desktop::quick::{self, Act, Confirm, Note, Page, Row, Settings, Sub, Tone};
use s7daemon::git::Git;
use s7daemon::ops::evidence::{self, Prepare};
use s7daemon::progress::Live;
use s7daemon::s7p_read::upload::UploadChoice;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

pub const WIDTH: f32 = 460.;
pub const HEADER: f32 = 64.;
/// The header's third line: what is selected in the Manager, or a page's own line (cts has none).
const NOTE: f32 = 18.;
pub const FOOTER: f32 = 44.;
/// The header's line of a run is drawn again this often while the window shows (its time is
/// whole seconds, so once a second is enough; no frame-by-frame redraw on a processor).
const TICK: Duration = Duration::from_secs(1);
/// The commit message prompt's block: a label and a one-line field.
const COMMIT_H: f32 = 108.;

/// About how many characters of the small font fit the sync folder's line, and of the monospace
/// font a row's hint: a longer text gets its whole self as a tooltip.
const PLACE_CHARS: usize = 62;
const HINT_CHARS: usize = 30;
/// One wrapped line of the evidence page's block.
const EVIDENCE_LINE: f32 = 16.;
const EVIDENCE_WRAP: usize = 64;

/// What the window asks of the program around it.
pub trait Host {
    /// Hide the window.
    fn hide(&self, window: &mut Window);
    /// What was chosen goes to the tray (a command) or to the log (closed).
    fn hand(&self, outcome: Outcome, key_ms: Option<u32>);
    /// How long the window stays after a click ran its row: the second click of a double click
    /// lands on it, not on the Manager under it.
    fn double_click(&self) -> Duration;
    /// The window shows: a hidden one draws nothing, a run's line stops with it.
    fn visible(&self) -> bool {
        true
    }
    /// The run the header followed ended: the model again, its rows no longer waiting.
    fn ended(&self) {}
    /// Runs a commit with the message accepted in the prompt.
    fn commit(&self, command: Command, message: String) {
        let _ = (command, message);
    }
    /// Runs row `U` with the upload program chosen in the quick window (the tray writes
    /// `upload =` and compares against that upload).
    fn upload(&self, command: Command, choice: &UploadChoice) {
        let _ = (command, choice);
    }
    /// Hands the `tia-order.txt` path picked for "New project from a sclbench build" to the tray.
    fn tia_build(&self, path: &std::path::Path) {
        let _ = path;
    }
    /// The system's file dialog (owned by this window) opens or its answer arrived: the window
    /// stays while it is open, though the dialog takes the activation.
    fn dialog_open(&self, open: bool) {
        let _ = open;
    }
    /// Open the text report of the last failed run.
    fn open_report(&self, path: &str) {
        let _ = path;
    }
    /// Forget the last failure line (Esc on it).
    fn dismiss_report(&self) {}
}

/// Whether a lost activation hides the quick window: only while it shows, no file dialog of
/// its own is open, and focus did not just move to a TIA Portal process running our job.
#[cfg(any(windows, test))]
pub fn hide_on_focus_lost(visible: bool, dialog_open: bool, tia_run_front: bool) -> bool {
    visible && !dialog_open && !tia_run_front
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PickKind {
    Io,
    Documents,
    Offline,
}

impl PickKind {
    fn pick(self, owner: usize, initial: Option<&Path>) -> Result<Vec<PathBuf>, String> {
        match self {
            PickKind::Io => crate::pick_io(owner, initial),
            PickKind::Documents => crate::pick_documents(owner, initial),
            PickKind::Offline => crate::pick_offline(owner),
        }
    }

    fn what(self, n: usize) -> String {
        match self {
            PickKind::Io => format!("adding {n} IO list{}", if n == 1 { "" } else { "s" }),
            PickKind::Documents => format!("adding {n} document{}", if n == 1 { "" } else { "s" }),
            PickKind::Offline => "proposing names from the offline project".into(),
        }
    }
}

pub struct Popup {
    nav: Nav,
    focus: FocusHandle,
    host: Rc<dyn Host>,
    time: String,
    /// The run the header's line follows.
    live: Option<Live>,
    /// The loop drawing that line; dropped, it stops.
    tick: Option<Task<()>>,
    /// git as the settings name it, for the branch page.
    git: String,
    /// The hotkey: pressed again over the window, it hides it.
    hotkey: Option<Hotkey>,
    /// Where the pointer was last seen: only a real move selects the row under it (the window
    /// appears under a resting pointer).
    mouse: Option<Point<Pixels>>,
    /// A click ran its row: the window waits out a double click, taking no more input.
    closing: bool,
    /// A command was handed to the tray; its run's refresh clears this.
    waiting: bool,
    /// The commit message prompt, while the user edits the prefilled text.
    commit: Option<CommitUi>,
}

/// The folder that holds the project's folder: the evidence dialogs open
/// there when it exists, else where Windows last left them.
fn project_parent(project: Option<&str>) -> Option<PathBuf> {
    let path = Path::new(project?);
    let parent = path.parent()?;
    parent.is_dir().then(|| parent.to_path_buf())
}

/// The commit command and its editable message.
struct CommitUi {
    command: Command,
    prompt: CommitPrompt,
}

/// The same default the daemon uses when no message is given: `s7sync YYYYMMDD-HHMMSS`.
fn commit_default() -> String {
    format!("s7sync {}", chrono::Local::now().format("%Y%m%d-%H%M%S"))
}

impl Popup {
    pub fn new(host: Rc<dyn Host>, cx: &mut Context<Self>) -> Popup {
        Popup {
            nav: Nav::new(Vec::new(), 0),
            focus: cx.focus_handle(),
            host,
            time: String::new(),
            live: None,
            tick: None,
            git: String::new(),
            hotkey: None,
            mouse: None,
            closing: false,
            waiting: false,
            commit: None,
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// New pages before a show.
    pub fn fill(&mut self, pages: Vec<Page>, first: usize, settings: &Settings) {
        let note = quick::settings_note(settings);
        self.nav.refill(
            pages,
            first,
            quick::settings_rows(settings),
            note,
            settings.sclbench.clone(),
        );
        self.time = chrono::Local::now().format("%H:%M").to_string();
        self.git = settings.config.git.clone();
        self.hotkey = Hotkey::parse(&settings.config.hotkey).ok();
        self.mouse = None;
        self.closing = false;
        self.waiting = false;
        self.commit = None;
    }

    /// The model again while the window shows (a sync folder's state read, a run ended, the
    /// settings read again: then what that said is the settings page's line).
    pub fn refresh(&mut self, pages: Vec<Page>, first: usize, settings: &Settings) {
        self.nav.refresh(pages, first);
        let note = settings
            .reloaded
            .is_some()
            .then(|| quick::settings_note(settings));
        self.nav
            .settings_again(quick::settings_rows(settings), note);
        self.nav.set_sclbench(settings.sclbench.clone());
        self.git = settings.config.git.clone();
        self.hotkey = Hotkey::parse(&settings.config.hotkey).ok();
        self.waiting = false;
    }

    /// The header's line follows `live` while the window shows (once a second); nothing
    /// runs without a run or once the window is hidden, so an idle window costs no CPU.
    pub fn follow(&mut self, live: Option<Live>, cx: &mut Context<Self>) {
        self.live = live;
        self.tick = self.live.is_some().then(|| {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(TICK).await;
                    if !this.update(cx, |p, cx| p.tick(cx)).unwrap_or(false) {
                        return;
                    }
                }
            })
        });
    }

    /// One step of `follow`; whether to go on.
    fn tick(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(live) = &self.live else {
            return false;
        };
        if !self.host.visible() {
            return false;
        }
        if live.meter.is_finished() {
            self.live = None;
            self.host.ended();
            return false;
        }
        self.nav.running(&live.line());
        cx.notify();
        true
    }

    /// The window's height for what it shows, in logical pixels.
    pub fn height(&self) -> f32 {
        let note = if self.commit.is_none() && self.nav.note().is_some() {
            NOTE
        } else {
            0.
        };
        if self.commit.is_some() {
            return HEADER + COMMIT_H + FOOTER;
        }
        let evidence = if self.nav.view() == Some(Sub::Evidence) {
            self.evidence_lines().len() as f32 * EVIDENCE_LINE + 8.
        } else {
            0.
        };
        card_height(false, note, evidence, self.nav.rows().len())
    }

    /// The evidence page's block, wrapped to the card's width: the first line, then the panel
    /// list, the add results, the notice, what failed and what row N asks.
    fn evidence_lines(&self) -> Vec<(String, bool)> {
        if self.nav.view() != Some(Sub::Evidence) {
            return Vec::new();
        }
        let (header, lines) = self.nav.evidence_lines();
        let mut out = vec![(header, false)];
        for (text, warn) in lines {
            for line in wrap(&text, EVIDENCE_WRAP) {
                out.push((line, warn));
            }
        }
        out
    }

    /// The hotkey's chord, from the keystroke (`Alt+Q`), when Ctrl, Alt or Win is held.
    fn chord(k: &Keystroke) -> Option<String> {
        let m = &k.modifiers;
        if !(m.control || m.alt || m.platform) {
            return None;
        }
        let mut parts = Vec::new();
        for (held, name) in [
            (m.control, "Ctrl"),
            (m.alt, "Alt"),
            (m.shift, "Shift"),
            (m.platform, "Win"),
        ] {
            if held {
                parts.push(name);
            }
        }
        parts.push(&k.key);
        Some(parts.join("+"))
    }

    fn typed(k: &Keystroke) -> Option<char> {
        let m = &k.modifiers;
        if m.control || m.alt || m.platform {
            return None;
        }
        if let Some(text) = &k.key_char {
            return text.chars().next();
        }
        let mut chars = k.key.chars();
        let c = chars.next()?;
        (chars.next().is_none()).then_some(c)
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing || self.waiting {
            return;
        }
        let key_ms = crate::key_age_ms();
        if self.commit.is_some() {
            match event.keystroke.key.as_str() {
                "enter" => {
                    let Some(ui) = self.commit.take() else {
                        return;
                    };
                    if let Some(message) = ui.prompt.message().map(str::to_string) {
                        self.waiting = true;
                        self.host.commit(ui.command, message);
                        self.redraw(window, cx);
                    } else {
                        self.commit = Some(ui);
                    }
                    return;
                }
                "escape" => {
                    self.commit = None;
                    self.redraw(window, cx);
                    return;
                }
                "backspace" => {
                    if let Some(ui) = self.commit.as_mut() {
                        ui.prompt.backspace();
                    }
                    cx.notify();
                    return;
                }
                _ => {
                    if let Some(ch) = Self::typed(&event.keystroke)
                        && let Some(ui) = self.commit.as_mut()
                    {
                        ui.prompt.insert(ch);
                        cx.notify();
                    }
                    return;
                }
            }
        }
        // a chord is never a row's key (Alt+Q twice would be Q, quit); the hotkey itself hides
        if let Some(chord) = Self::chord(&event.keystroke) {
            if Hotkey::parse(&chord)
                .ok()
                .is_some_and(|h| Some(h) == self.hotkey)
            {
                self.apply(Outcome::Hide, false, key_ms, window, cx);
            }
            return;
        }
        let m = &event.keystroke.modifiers;
        if m.shift
            && !m.control
            && !m.alt
            && !m.platform
            && event.keystroke.key.eq_ignore_ascii_case("u")
        {
            let outcome = self.nav.shift_u();
            self.apply(outcome, false, key_ms, window, cx);
            return;
        }
        let Some(key) = Key::from_name(&event.keystroke.key) else {
            return;
        };
        let outcome = self.nav.press(key);
        self.apply(outcome, false, key_ms, window, cx);
    }

    /// The pointer over row `index`, at `at`.
    fn moved(
        &mut self,
        index: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // the card's listener, after this one, keeps the position
        if self.closing
            || self.waiting
            || self.commit.is_some()
            || self.mouse.is_none_or(|m| m == at)
        {
            return;
        }
        let outcome = self.nav.hover(index);
        self.apply(outcome, true, None, window, cx);
    }

    fn clicked(
        &mut self,
        outcome: impl FnOnce(&mut Nav) -> Outcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.closing || self.waiting || self.commit.is_some() {
            return;
        }
        let outcome = outcome(&mut self.nav);
        self.apply(outcome, true, None, window, cx);
    }

    /// What a key or a click led to.
    fn apply(
        &mut self,
        outcome: Outcome,
        by_mouse: bool,
        key_ms: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match outcome {
            Outcome::Ignored => {}
            Outcome::Redraw => self.redraw(window, cx),
            Outcome::LoadBranches(project) => {
                self.redraw(window, cx);
                self.load_branches(project, window, cx);
            }
            Outcome::Checkout(project, name) => {
                self.redraw(window, cx);
                self.checkout(project, name, window, cx);
            }
            Outcome::LoadEvidence(project) => {
                self.redraw(window, cx);
                self.load_evidence(project, window, cx);
            }
            Outcome::PickPanels(project) => self.pick_panels(project, window, cx),
            Outcome::PickIoList(project) => self.pick_evidence(project, PickKind::Io, window, cx),
            Outcome::PickDocuments(project) => {
                self.pick_evidence(project, PickKind::Documents, window, cx)
            }
            Outcome::PickOffline(project) => {
                self.pick_evidence(project, PickKind::Offline, window, cx)
            }
            Outcome::CopyAgent(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                let outcome = self.nav.evidence_said("copied the line for an agent");
                self.apply(outcome, by_mouse, key_ms, window, cx);
            }
            Outcome::PrepareSclb(project) => self.prepare_sclb(project, window, cx),
            Outcome::ConfirmSclb(project) => self.confirm_sclb(project, window, cx),
            Outcome::PickUpload(project) => self.pick_upload(project, window, cx),
            Outcome::OpenReport(path) => self.host.open_report(&path),
            Outcome::DismissReport => {
                self.host.dismiss_report();
                self.host.hide(window);
            }
            Outcome::RunUpload { command, choice } => {
                self.host.upload(command, &choice);
                if by_mouse {
                    self.closing = true;
                    let wait = self.host.double_click();
                    let host = self.host.clone();
                    cx.spawn_in(window, async move |_, cx| {
                        cx.background_executor().timer(wait).await;
                        let _ = cx.update(|window, _| host.hide(window));
                    })
                    .detach();
                } else {
                    self.host.hide(window);
                }
            }
            // the window stays on its page: the tray fills it again with what the file said
            Outcome::Run(Command::TiaNewProject) => self.pick_tia_order(window, cx),
            Outcome::Run(Command::TiaCreateCopyDevicePath) => {
                if let Some(path) = self
                    .nav
                    .page()
                    .and_then(|p| {
                        p.rows
                            .iter()
                            .find(|r| r.act == Act::Run(Command::TiaCreateCopyDevicePath))
                    })
                    .map(|r| r.hint.clone())
                    .filter(|s| !s.is_empty())
                {
                    cx.write_to_clipboard(ClipboardItem::new_string(path));
                }
                self.host.hand(outcome, key_ms);
            }
            Outcome::Run(Command::ReloadSettings) => self.host.hand(outcome, key_ms),
            // a run shown in place: ask for the commit message first, or keep the window and let
            // its progress/result line fill it on the tray's refresh
            Outcome::Run(Command::Run(project, Action::Commit)) => {
                self.commit = Some(CommitUi {
                    command: Command::Run(project, Action::Commit),
                    prompt: CommitPrompt::new(commit_default()),
                });
                self.redraw(window, cx);
            }
            Outcome::Run(c) if Self::run_in_place(&c) => {
                self.host.hand(Outcome::Run(c), key_ms);
                self.waiting = true;
                cx.notify();
            }
            Outcome::Run(_) if by_mouse => {
                // the command now, the window after a double click's time: its second click
                // lands here and goes nowhere
                self.host.hand(outcome, None);
                self.closing = true;
                let wait = self.host.double_click();
                cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor().timer(wait).await;
                    let _ = this.update_in(cx, |p, window, _| {
                        if p.closing {
                            p.host.hide(window);
                        }
                    });
                })
                .detach();
            }
            other => {
                self.host.hide(window);
                self.host.hand(other, key_ms);
            }
        }
    }

    fn run_in_place(command: &Command) -> bool {
        matches!(
            command,
            Command::Run(
                _,
                Action::Import
                    | Action::Export
                    | Action::ExportSelection
                    | Action::Compare
                    | Action::RecordEdits
                    | Action::Commit
            ) | Command::TiaExport
                | Command::TiaCreateStart
                | Command::TiaCreateBack
        )
    }

    fn redraw(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        // a page of another length (More, the branches, another project); resizing to the same
        // height costs a frame only
        crate::resize(window, self.height(), cx);
    }

    fn load_branches(&mut self, project: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = self.nav.page_of(project) else {
            return;
        };
        let (dir, busy, git) = (page.info.sync.clone(), page.busy.clone(), self.git.clone());
        cx.spawn_in(window, async move |this, cx| {
            let read = cx
                .background_spawn(async move { branch_rows(dir.as_deref(), &git, &busy) })
                .await;
            let _ = this.update_in(cx, |p, window, cx| {
                let outcome = p.nav.branches_read(project, read);
                p.apply(outcome, false, None, window, cx);
            });
        })
        .detach();
    }

    fn checkout(
        &mut self,
        project: usize,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(page) = self.nav.page_of(project) else {
            return;
        };
        let (info, busy, git) = (page.info.clone(), page.busy.clone(), self.git.clone());
        let index = page.index;
        cx.spawn_in(window, async move |this, cx| {
            let (page, read, said) = cx
                .background_spawn(async move { switch(&info, &busy, index, &git, &name) })
                .await;
            let _ = this.update_in(cx, |p, window, cx| {
                let outcome = p.nav.switched(project, page, read, said);
                p.apply(outcome, false, None, window, cx);
            });
        })
        .detach();
    }

    /// Row `U`'s file dialog: picks one STEP 7 project (`.s7p`) and hands its folder to the
    /// nav; cancel changes nothing and a bad pick becomes a warning line in the window.
    fn pick_tia_order(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let owner = crate::pick_owner(window);
        let (tx, rx) = async_channel::bounded(1);
        self.host.dialog_open(true);
        let host = self.host.clone();
        std::thread::spawn(move || {
            let _ = tx.send_blocking(crate::pick_tia_order(owner, None));
        });
        cx.spawn_in(window, async move |this, cx| {
            let answer = rx.recv().await;
            host.dialog_open(false);
            let picked = match answer {
                Ok(Ok(paths)) => paths.into_iter().next(),
                _ => None,
            };
            let _ = this.update_in(cx, |p, window, cx| {
                crate::focus_back(window, cx);
                if let Some(path) = picked {
                    p.host.tia_build(&path);
                }
            });
        })
        .detach();
    }

    fn pick_upload(&mut self, project: usize, window: &mut Window, cx: &mut Context<Self>) {
        let initial = self
            .nav
            .page_of(project)
            .and_then(|p| p.info.upload.as_deref())
            .map(PathBuf::from)
            .and_then(|p| p.parent().map(Path::to_path_buf));
        let owner = crate::pick_owner(window);
        let (tx, rx) = async_channel::bounded(1);
        self.host.dialog_open(true);
        let host = self.host.clone();
        std::thread::spawn(move || {
            let _ = tx.send_blocking(crate::pick_upload(owner, initial.as_deref()));
        });
        cx.spawn_in(window, async move |this, cx| {
            let answer = rx.recv().await;
            host.dialog_open(false);
            let picked = match answer {
                Ok(picked) => picked,
                Err(_) => {
                    let _ = this.update_in(cx, |_, window, cx| crate::focus_back(window, cx));
                    return;
                }
            };
            let _ = this.update_in(cx, |p, window, cx| {
                crate::focus_back(window, cx);
                let outcome = p.nav.upload_picked(picked);
                p.apply(outcome, false, None, window, cx);
            });
        })
        .detach();
    }

    fn load_evidence(&mut self, project: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.nav.evidence_key(project) else {
            return;
        };
        let Some(sclb) = self.nav.evidence_sclb() else {
            return;
        };
        let tool = self.nav.sclbench().clone();
        cx.spawn_in(window, async move |this, cx| {
            let read = match tool {
                Ok(exe) => {
                    cx.background_spawn(async move { evidence::load(&exe, &sclb) })
                        .await
                }
                Err(why) => Err(why),
            };
            let _ = this.update_in(cx, |p, window, cx| {
                let outcome = p.nav.evidence_loaded(&key, read);
                p.apply(outcome, false, None, window, cx);
            });
        })
        .detach();
    }

    fn pick_panels(&mut self, project: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.nav.evidence_key(project) else {
            return;
        };
        let owner = crate::pick_owner(window);
        let initial = self
            .nav
            .page_of(project)
            .and_then(|p| project_parent(p.info.project.path.as_deref()));
        let (tx, rx) = async_channel::bounded(1);
        self.host.dialog_open(true);
        let host = self.host.clone();
        // the system dialog runs on a thread of its own: not inside gpui's update, owned by
        // the window; cancel changes nothing
        std::thread::spawn(move || {
            let _ = tx.send_blocking(crate::pick_panels(owner, initial.as_deref()));
        });
        let tool = self.nav.sclbench().clone();
        let sclb = self.nav.evidence_sclb();
        cx.spawn_in(window, async move |this, cx| {
            let answer = rx.recv().await;
            host.dialog_open(false);
            let picked = match answer {
                Ok(Ok(files)) => Ok(files),
                Ok(Err(why)) => Err(why),
                Err(_) => {
                    let _ = this.update_in(cx, |_, window, cx| crate::focus_back(window, cx));
                    return;
                }
            };
            let picked = match picked {
                Ok(files) => files,
                Err(why) => {
                    let _ = this.update_in(cx, |p, window, cx| {
                        crate::focus_back(window, cx);
                        let outcome = p
                            .nav
                            .evidence_said_key(&key, &format!("file dialog: {why}"));
                        p.apply(outcome, false, None, window, cx);
                    });
                    return;
                }
            };
            if picked.is_empty() {
                let _ = this.update_in(cx, |_, window, cx| crate::focus_back(window, cx));
                return;
            }
            let (Ok(exe), Some(sclb)) = (tool, sclb) else {
                let _ = this.update_in(cx, |_, window, cx| crate::focus_back(window, cx));
                return;
            };
            let n = picked.len();
            let what = format!("adding {n} panel backup{}", if n == 1 { "" } else { "s" });
            let started = this
                .update_in(cx, |p, window, cx| {
                    crate::focus_back(window, cx);
                    match p.nav.begin_evidence(&key, &what) {
                        Ok(()) => {
                            p.apply(Outcome::Redraw, false, None, window, cx);
                            true
                        }
                        Err(why) => {
                            let outcome = p.nav.evidence_said_key(&key, &why);
                            p.apply(outcome, false, None, window, cx);
                            false
                        }
                    }
                })
                .unwrap_or(false);
            if !started {
                return;
            }
            let key = key.clone();
            let out = cx
                .background_spawn(async move { evidence::add_and_refresh(&exe, &sclb, &picked) })
                .await;
            let _ = this.update_in(cx, |p, window, cx| {
                let outcome = p.nav.evidence_added(&key, out);
                p.apply(outcome, false, None, window, cx);
            });
        })
        .detach();
    }

    fn pick_evidence(
        &mut self,
        project: usize,
        kind: PickKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(key) = self.nav.evidence_key(project) else {
            return;
        };
        let owner = crate::pick_owner(window);
        let initial = self
            .nav
            .page_of(project)
            .and_then(|p| project_parent(p.info.project.path.as_deref()));
        let (tx, rx) = async_channel::bounded(1);
        self.host.dialog_open(true);
        let host = self.host.clone();
        std::thread::spawn(move || {
            let _ = tx.send_blocking(kind.pick(owner, initial.as_deref()));
        });
        let tool = self.nav.sclbench().clone();
        let sclb = self.nav.evidence_sclb();
        cx.spawn_in(window, async move |this, cx| {
            let answer = rx.recv().await;
            host.dialog_open(false);
            let picked = match answer {
                Ok(Ok(files)) => Ok(files),
                Ok(Err(why)) => Err(why),
                Err(_) => {
                    let _ = this.update_in(cx, |_, window, cx| crate::focus_back(window, cx));
                    return;
                }
            };
            let picked = match picked {
                Ok(files) => files,
                Err(why) => {
                    let _ = this.update_in(cx, |p, window, cx| {
                        crate::focus_back(window, cx);
                        let outcome = p
                            .nav
                            .evidence_said_key(&key, &format!("file dialog: {why}"));
                        p.apply(outcome, false, None, window, cx);
                    });
                    return;
                }
            };
            if picked.is_empty() {
                let _ = this.update_in(cx, |_, window, cx| crate::focus_back(window, cx));
                return;
            }
            let (Ok(exe), Some(sclb)) = (tool, sclb) else {
                let _ = this.update_in(cx, |_, window, cx| crate::focus_back(window, cx));
                return;
            };
            let what = kind.what(picked.len());
            let started = this
                .update_in(cx, |p, window, cx| {
                    crate::focus_back(window, cx);
                    match p.nav.begin_evidence(&key, &what) {
                        Ok(()) => {
                            p.apply(Outcome::Redraw, false, None, window, cx);
                            true
                        }
                        Err(why) => {
                            let outcome = p.nav.evidence_said_key(&key, &why);
                            p.apply(outcome, false, None, window, cx);
                            false
                        }
                    }
                })
                .unwrap_or(false);
            if !started {
                return;
            }
            let key = key.clone();
            let out = cx
                .background_spawn(async move {
                    match kind {
                        PickKind::Io => evidence::io_add_and_refresh(&exe, &sclb, &picked),
                        PickKind::Documents => {
                            evidence::documents_add_and_refresh(&exe, &sclb, &picked)
                        }
                        PickKind::Offline => match picked.first() {
                            Some(file) => evidence::offline_names_and_refresh(&exe, &sclb, file),
                            None => s7daemon::desktop::evidence::ExtraOutcome::default(),
                        },
                    }
                })
                .await;
            let _ = this.update_in(cx, |p, window, cx| {
                let outcome = p.nav.evidence_extra_added(&key, out);
                p.apply(outcome, false, None, window, cx);
            });
        })
        .detach();
    }

    fn prepare_sclb(&mut self, project: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.nav.evidence_key(project) else {
            return;
        };
        let Some(folder) = self
            .nav
            .page_of(project)
            .and_then(|p| p.info.project.path.clone())
        else {
            return;
        };
        let tool = self.nav.sclbench().clone();
        let Ok(exe) = tool else {
            return;
        };
        if let Err(why) = self.nav.begin_evidence(&key, "checking the .sclb") {
            let outcome = self.nav.evidence_refused(&key, &why);
            self.apply(outcome, false, None, window, cx);
            return;
        }
        self.redraw(window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { evidence::prepare_sclb(&exe, &folder) })
                .await;
            let _ = this.update_in(cx, |p, window, cx| {
                let outcome = p.nav.evidence_prepared(&key, result);
                p.apply(outcome, false, None, window, cx);
            });
        })
        .detach();
    }

    fn confirm_sclb(&mut self, project: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(confirm) = self.nav.evidence_confirm() else {
            return;
        };
        let Some(key) = self.nav.evidence_key(project) else {
            return;
        };
        let Some(sync) = self.nav.page_of(project).and_then(|p| p.info.sync.clone()) else {
            return;
        };
        let folder = self
            .nav
            .page_of(project)
            .and_then(|p| p.info.project.path.clone());
        let tool = self.nav.sclbench().clone();
        let Ok(exe) = tool else {
            return;
        };
        let Some(folder) = folder else {
            let outcome = self
                .nav
                .evidence_refused(&key, "the window title gave no project folder");
            self.apply(outcome, false, None, window, cx);
            return;
        };
        let what = match &confirm {
            Confirm::Create { .. } => "creating the .sclb",
            Confirm::Link { .. } => "linking the .sclb",
        };
        if let Err(why) = self.nav.begin_evidence(&key, what) {
            let outcome = self.nav.evidence_refused(&key, &why);
            self.apply(outcome, false, None, window, cx);
            return;
        }
        self.redraw(window, cx);
        match &confirm {
            Confirm::Create { .. } => {
                cx.spawn_in(window, async move |this, cx| {
                    let result = cx
                        .background_spawn(async move {
                            match evidence::create_sclb(&exe, &folder, &sync) {
                                Ok(path) => {
                                    let panels = evidence::list(&exe, &path).ok();
                                    Ok((path, panels))
                                }
                                Err(why) => Err(why),
                            }
                        })
                        .await;
                    let _ = this.update_in(cx, |p, window, cx| {
                        let outcome = p.nav.evidence_linked(&key, result);
                        p.apply(outcome, false, None, window, cx);
                    });
                })
                .detach();
            }
            Confirm::Link { path } => {
                let path = path.clone();
                cx.spawn_in(window, async move |this, cx| {
                    let result = cx
                        .background_spawn(async move {
                            let checked = evidence::prepare_sclb(&exe, &folder);
                            let checked = match checked {
                                Ok(Prepare::Link { path: now }) if now == path => Ok(()),
                                Ok(Prepare::Create { .. }) => {
                                    Err(format!("{path} is gone; not linked"))
                                }
                                Ok(Prepare::Link { path: now }) => {
                                    Err(format!("{now} changed; not linked"))
                                }
                                Err(why) => Err(why),
                            };
                            checked.and_then(|()| {
                                evidence::link_sclb(&path, &sync)?;
                                let panels = evidence::list(&exe, &path).ok();
                                Ok((path, panels))
                            })
                        })
                        .await;
                    let _ = this.update_in(cx, |p, window, cx| {
                        let outcome = p.nav.evidence_linked(&key, result);
                        p.apply(outcome, false, None, window, cx);
                    });
                })
                .detach();
            }
        }
    }
}

/// Wraps `text` at spaces to at most `width` characters a line.
fn wrap(text: &str, width: usize) -> Vec<String> {
    if text.chars().count() <= width {
        return vec![text.to_string()];
    }
    let mut out = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let extra = usize::from(!line.is_empty());
        if line.chars().count() + extra + word.chars().count() > width && !line.is_empty() {
            out.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        out.push(line);
    }
    if out.is_empty() {
        vec![String::new()]
    } else {
        out
    }
}

/// The branch page of the sync folder `dir`.
fn branch_rows(
    dir: Option<&str>,
    git: &str,
    busy: &s7daemon::desktop::menu::Busy,
) -> Result<(Vec<Row>, Option<Note>), String> {
    let dir = dir.ok_or("no sync folder")?;
    let b = branches::read(&Git::new(git, Path::new(dir)))?;
    Ok(quick::branch_rows(&b, busy))
}

type Switched = (Option<Page>, Result<(Vec<Row>, Option<Note>), String>, Note);

/// `name` checked out in the project's sync folder, then its state read again: the header and
/// row 1 show what the disk holds against STEP 7 as at the last sync.
fn switch(
    info: &ProjectInfo,
    busy: &s7daemon::desktop::menu::Busy,
    index: usize,
    git: &str,
    name: &str,
) -> Switched {
    let Some(dir) = info.sync.as_deref() else {
        return (
            None,
            Err("no sync folder".into()),
            Note::warn("no sync folder"),
        );
    };
    let said = match branches::switch(&Git::new(git, Path::new(dir)), name) {
        Err(e) => Note::warn(format!("not switched: {e}")),
        Ok(done) => {
            let now = s7daemon::ops::project_info(&info.project, git, info.context.clone());
            let what = if !now.synced {
                "not synced yet: 2 first".to_string()
            } else if now.changed == 0 {
                "the disk as STEP 7 at the last sync".into()
            } else {
                format!(
                    "{} differ from STEP 7 at the last sync: 1 writes them",
                    now.changed
                )
            };
            let page = quick::page(index, &now, busy);
            let read = branch_rows(Some(dir), git, busy);
            return (Some(page), read, Note::info(format!("{done}: {what}")));
        }
    };
    (None, branch_rows(Some(dir), git, busy), said)
}

/// A text in full, under the pointer, for a line cut short with `…`.
struct Tip(SharedString);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(WIDTH - 2. * SIDE))
            .px(px(8.))
            .py(px(5.))
            .rounded(px(6.))
            .bg(c(BADGE))
            .border_1()
            .border_color(c(EDGE))
            .font_family(UI)
            .text_size(px(SMALL_PX))
            .text_color(c(INK))
            .child(self.0.clone())
    }
}

fn tip(text: String) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = SharedString::from(text);
    move |_, cx| cx.new(|_| Tip(text.clone())).into()
}

/// A git branch as cts draws it: a trunk, a side branch joining it, three commits.
fn branch_mark() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |b, _, window, _| {
            let o = b.origin;
            let p = |x: f32, y: f32| point(o.x + px(x), o.y + px(y));
            let mut line = PathBuilder::stroke(px(1.8));
            line.move_to(p(4., 3.));
            line.line_to(p(4., 17.));
            line.move_to(p(13., 7.));
            line.cubic_bezier_to(p(4., 15.), p(13., 12.), p(4., 10.));
            if let Ok(path) = line.build() {
                window.paint_path(path, c(ACCENT));
            }
            for (x, y) in [(4., 3.), (4., 17.), (13., 5.)] {
                let mut ring = PathBuilder::stroke(px(1.8));
                ring.move_to(p(x - 3., y));
                ring.arc_to(point(px(3.), px(3.)), px(0.), false, true, p(x + 3., y));
                ring.arc_to(point(px(3.), px(3.)), px(0.), false, true, p(x - 3., y));
                let mut fill = PathBuilder::fill();
                fill.move_to(p(x - 3., y));
                fill.arc_to(point(px(3.), px(3.)), px(0.), false, true, p(x + 3., y));
                fill.arc_to(point(px(3.), px(3.)), px(0.), false, true, p(x - 3., y));
                if let Ok(path) = fill.build() {
                    window.paint_path(path, c(BACK));
                }
                if let Ok(path) = ring.build() {
                    window.paint_path(path, c(ACCENT));
                }
            }
        },
    )
    .w(px(18.))
    .h(px(20.))
    .flex_shrink_0()
}

fn row_hover() -> impl IntoElement {
    div()
        .absolute()
        .left(px(6.))
        .right(px(6.))
        .top(px(3.))
        .bottom(px(3.))
        .rounded(px(8.))
        .bg(c(HOVER))
}

fn row_bar(enabled: bool) -> impl IntoElement {
    div()
        .absolute()
        .left(px(6.))
        .top(px(12.))
        .w(px(3.))
        .h(px(ROW - 24.))
        .bg(c(if enabled { ACCENT } else { WARN }))
}

fn row_badge(r: &Row, selected: bool, enabled: bool) -> impl IntoElement {
    let text = match r.act {
        Act::Run(Command::TiaCreateStart) => "Enter".to_string(),
        Act::Run(Command::TiaCreateBack) => "Esc".to_string(),
        _ => r.key.to_string(),
    };
    let wide = text.len() > 1;
    let mut badge = div()
        .flex()
        .items_center()
        .justify_center()
        .h(px(26.))
        .rounded(px(6.))
        .flex_shrink_0()
        .bg(c(if selected && enabled { ACCENT } else { BADGE }))
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(if wide { SMALL_PX } else { KEY_PX }))
        .text_color(c(if enabled { INK } else { FAINT }))
        .child(text);
    if wide {
        badge = badge.px(px(6.)).min_w(px(26.));
    } else {
        badge = badge.w(px(26.));
    }
    badge
}

fn row_hint(i: usize, r: &Row, enabled: bool) -> impl IntoElement {
    let mut hint = div()
        .id(("hint", i))
        .ml(px(12.))
        .flex_1()
        .min_w_0()
        .font_family(MONO)
        .text_size(px(MONO_PX))
        .text_color(c(if enabled || r.current { MUTED } else { WARN }))
        .text_right()
        .truncate()
        .child(r.hint.clone());
    if r.hint.chars().count() > HINT_CHARS {
        hint = hint.tooltip(tip(r.hint.clone()));
    }
    hint
}

fn pill(online: bool) -> impl IntoElement {
    let tone = if online { GOOD } else { MUTED };
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .h(px(22.))
        .px(px(9.))
        .rounded(px(11.))
        .bg(rgba((tone << 8) | 40))
        .child(div().size(px(7.)).rounded_full().bg(c(tone)))
        .child(
            div()
                .text_size(px(SMALL_PX))
                .text_color(c(tone))
                .child(if online { "online" } else { "offline" }),
        )
        .flex_shrink_0()
}

/// `Tab 1/2` beside the pill when more than one project is open: Tab is not a secret.
fn projects_chip(shown: usize, of: usize) -> impl IntoElement {
    div()
        .mr(px(8.))
        .flex_shrink_0()
        .h(px(22.))
        .px(px(7.))
        .pt(px(3.))
        .rounded(px(6.))
        .bg(c(BADGE))
        .font_family(MONO)
        .text_size(px(SMALL_PX))
        .text_color(c(MUTED))
        .child(format!("Tab {}/{of}", shown + 1))
}

/// The card's height: header, note line (when it shows), evidence block, rows, footer; a commit
/// prompt drops the note line of the last run.
fn card_height(commit: bool, note: f32, evidence: f32, rows: usize) -> f32 {
    if commit {
        HEADER + COMMIT_H + FOOTER
    } else {
        HEADER + note + evidence + ROW * rows.max(1) as f32 + FOOTER
    }
}

impl Popup {
    fn header(&self, page: &Page, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tone = match page.tone {
            Tone::InSync => GOOD,
            Tone::Changed => INK,
            Tone::Unknown => FAINT,
        };
        // without a project the title says why, the time beside it
        let title = if page.absent {
            self.time.clone()
        } else {
            format!("{} · {}", page.project, self.time)
        };
        let top = self.header_top(page, title);
        let under = self.header_under(page, cx, tone);
        let note = if self.commit.is_some() {
            None
        } else {
            self.nav.note()
        };
        let report = if self.commit.is_some() {
            None
        } else {
            page.report.clone()
        };
        let mut h = div()
            .flex()
            .flex_col()
            .px(px(SIDE))
            .pt(px(9.))
            .h(px(HEADER + if note.is_some() { NOTE } else { 0. }))
            .border_b_1()
            .border_color(c(RULE))
            .child(top)
            .child(under);
        if let Some(note) = note {
            let mut line = div()
                .id("note")
                .mt(px(2.))
                .text_size(px(SMALL_PX))
                .text_color(c(if note.warn { WARN } else { MUTED }))
                .truncate()
                .child(note.text.clone());
            if note.text.chars().count() > PLACE_CHARS {
                line = line.tooltip(tip(note.text));
            }
            if let Some(path) = report {
                line = line
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.apply(Outcome::OpenReport(path.clone()), false, None, window, cx);
                    }));
            }
            h = h.child(line);
        }
        h
    }

    fn header_top(&self, page: &Page, title: String) -> impl IntoElement + use<> {
        let mut project = div()
            .id("project")
            .ml(px(10.))
            .flex_1()
            .min_w_0()
            .text_size(px(SMALL_PX))
            .text_color(c(MUTED))
            .truncate()
            .child(title);
        if page.project.chars().count() > 26 {
            project = project.tooltip(tip(page.project.clone()));
        }
        let mut top = div()
            .flex()
            .items_center()
            .h(px(26.))
            .child(branch_mark())
            .child(
                div()
                    .ml(px(4.))
                    .max_w(px(if page.absent { 340. } else { 180. }))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(TITLE_PX))
                    .text_color(c(INK))
                    .whitespace_nowrap()
                    .truncate()
                    .flex_shrink_0()
                    .child(page.branch.clone()),
            )
            .child(project);
        let (shown, projects) = self.nav.projects();
        if projects > 1 {
            top = top.child(projects_chip(shown, projects));
        }
        if !page.absent {
            top = top.child(pill(page.online));
        }
        top
    }

    fn header_under(
        &self,
        page: &Page,
        cx: &mut Context<Self>,
        tone: u32,
    ) -> impl IntoElement + use<> {
        // the sync folder's line opens it, as O does
        let can_open = page.more.iter().any(|r| r.key == 'O' && r.enabled());
        // On the TIA Create page `place:` holds the destination project path, which matters
        // more than the build path in `changed`: keep `place` full and let `changed` elide.
        let place_first = page.place.starts_with("place: ");
        let mut place = div()
            .id("place")
            .text_color(c(MUTED))
            .whitespace_nowrap()
            .child(page.place.clone());
        place = if place_first {
            place
                .flex_shrink_0()
                .max_w_full()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis_middle()
        } else {
            place
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis_middle()
        };
        if can_open {
            place = place
                .cursor_pointer()
                .hover(|s| s.text_color(c(INK)))
                .on_click(cx.listener(|p, _: &ClickEvent, window, cx| {
                    p.clicked(Nav::open_folder, window, cx)
                }));
        }
        if page.place.chars().count() > PLACE_CHARS {
            place = place.tooltip(tip(page.place.clone()));
        }
        let mut changed = div()
            .ml(px(16.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c(tone))
            .whitespace_nowrap()
            .child(page.changed.clone());
        changed = if place_first {
            changed
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_right()
                .text_ellipsis_middle()
        } else {
            changed.flex_shrink_0()
        };
        let mut under = div()
            .flex()
            .items_center()
            .mt(px(2.))
            .text_size(px(SMALL_PX))
            .child(place)
            .child(changed);
        // the link to a `.sclb` after it; amber while edits wait to be recorded (More > R)
        if !page.sclbench.is_empty() {
            under = under.child(
                div()
                    .ml(px(12.))
                    .flex_shrink_0()
                    .text_color(c(if page.sclbench_pending { WARN } else { MUTED }))
                    .child(format!("· {}", page.sclbench)),
            );
        }
        under
    }

    fn row(&self, i: usize, r: &Row, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let selected = i == self.nav.selected();
        let enabled = r.enabled();
        let mut line = div()
            .id(("row", i))
            .relative()
            .flex()
            .items_center()
            .h(px(ROW))
            .px(px(SIDE + 2.))
            .text_size(px(BODY_PX))
            .on_mouse_move(cx.listener(move |p, e: &MouseMoveEvent, window, cx| {
                p.moved(i, e.position, window, cx)
            }))
            .on_click(cx.listener(move |p, _: &ClickEvent, window, cx| {
                p.clicked(|n| n.click(i), window, cx)
            }));
        if enabled {
            line = line.cursor_pointer();
        }
        if selected {
            // the hover card 6 px in and 3 px down, the bar at its left edge
            line = line.child(row_hover()).child(row_bar(enabled));
        }
        let badge = row_badge(r, selected, enabled);
        // the branch on disk: a dot after its name, as cts marks the current one
        let label_color = if r.current {
            GOOD
        } else if enabled {
            INK
        } else {
            FAINT
        };
        let label = if r.current {
            format!("{}  ●", r.label)
        } else {
            r.label.clone()
        };
        line.child(badge)
            .child(
                div()
                    .ml(px(14.))
                    .flex_shrink_0()
                    .max_w(px((WIDTH - 2. * SIDE - 42.) * 0.6))
                    .truncate()
                    .text_color(c(label_color))
                    .child(label),
            )
            .child(row_hint(i, r, enabled))
    }

    fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let keys = if self.commit.is_some() {
            "Enter: commit   Esc: cancel"
        } else if matches!(self.nav.view(), Some(Sub::Evidence))
            && self.nav.evidence_confirm().is_some()
        {
            "Enter: confirm   Esc: cancel"
        } else {
            "↑↓ Enter: run   → open   Esc close/back"
        };
        let mut line = div()
            .flex()
            .h(px(FOOTER))
            .px(px(SIDE))
            .pt(px(14.))
            .border_t_1()
            .border_color(c(RULE))
            .font_family(MONO)
            .text_size(px(MONO_PX))
            .text_color(c(FAINT))
            .whitespace_nowrap()
            .child(keys);
        if self.nav.view().is_some() {
            line =
                line.child(
                    div()
                        .id("back")
                        .ml(px(18.))
                        .cursor_pointer()
                        .hover(|s| s.text_color(c(INK)))
                        .on_click(cx.listener(|p, _: &ClickEvent, window, cx| {
                            p.clicked(Nav::back, window, cx)
                        }))
                        .child("← back"),
                );
        } else if self.nav.projects().1 > 1 {
            line = line.child(div().ml(px(18.)).child("Tab project"));
        }
        line
    }
}

impl Render for Popup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut card = div()
            .id("quick")
            .key_context("Quick")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            // after the rows' listeners: where the pointer is, for the next move
            .on_mouse_move(cx.listener(|p, e: &MouseMoveEvent, _, _| p.mouse = Some(e.position)))
            .size_full()
            .flex()
            .flex_col()
            .bg(c(BACK))
            .border_1()
            .border_color(c(EDGE))
            .rounded(px(RADIUS))
            .overflow_hidden()
            .font_family(UI)
            .text_color(c(INK));
        match self.nav.page() {
            None => {
                card = card.child(
                    div()
                        .h(px(HEADER + ROW))
                        .px(px(SIDE))
                        .pt(px(22.))
                        .text_size(px(TITLE_PX))
                        .text_color(c(MUTED))
                        .child("No project open in SIMATIC Manager"),
                );
            }
            Some(page) => {
                let page = page.clone();
                card = card.child(self.header(&page, cx));
                if let Some(ui) = &self.commit {
                    card = card.child(
                        div()
                            .flex()
                            .flex_col()
                            .px(px(SIDE))
                            .pt(px(12.))
                            .child(div().text_size(px(SMALL_PX)).text_color(c(MUTED)).child(
                                if ui.prompt.message().is_some() {
                                    "Commit message"
                                } else {
                                    "Commit message (type one)"
                                },
                            ))
                            .child(
                                div()
                                    .id("commit-field")
                                    .mt(px(6.))
                                    .h(px(36.))
                                    .px(px(10.))
                                    .flex()
                                    .items_center()
                                    .rounded(px(6.))
                                    .border_1()
                                    .border_color(c(ACCENT))
                                    .bg(c(HOVER))
                                    .font_family(MONO)
                                    .text_size(px(BODY_PX))
                                    .text_color(c(INK))
                                    .child(format!("{}▏", ui.prompt.value)),
                            ),
                    );
                    return div()
                        .size_full()
                        .bg(c(BACK))
                        .child(card.child(self.footer(cx)));
                }
                if self.nav.view() == Some(Sub::Evidence) {
                    let lines = self.evidence_lines();
                    let mut block = div().flex().flex_col().px(px(SIDE)).pb(px(8.));
                    for (i, (text, warn)) in lines.iter().enumerate() {
                        let color = if *warn {
                            WARN
                        } else if i == 0 {
                            INK
                        } else {
                            MUTED
                        };
                        let mut line = div()
                            .id(("evidence", i))
                            .h(px(EVIDENCE_LINE))
                            .text_size(px(SMALL_PX))
                            .text_color(c(color))
                            .truncate()
                            .child(text.clone());
                        if text.chars().count() > PLACE_CHARS {
                            line = line.tooltip(tip(text.clone()));
                        }
                        block = block.child(line);
                    }
                    card = card.child(block);
                }
                let rows: Vec<Row> = self.nav.rows().to_vec();
                for (i, r) in rows.iter().enumerate() {
                    card = card.child(self.row(i, r, cx));
                }
            }
        }
        // the window behind the card in its colour: the region's corners (win.rs `round`) are not
        // gpui's anti-aliased ones, and the pixels between them showed the window's white
        div()
            .size_full()
            .bg(c(BACK))
            .child(card.child(self.footer(cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        COMMIT_H, Command, FOOTER, HEADER, NOTE, Popup, card_height, commit_default,
        hide_on_focus_lost, project_parent,
    };
    use s7daemon::desktop::menu::Action;

    #[test]
    fn evidence_dialogs_start_in_the_folder_holding_the_project_folder() {
        let base = std::env::temp_dir().join(format!("s7daemon-parent-{}", std::process::id()));
        let plant = base.join("plant");
        std::fs::create_dir_all(&plant).unwrap();
        let path = plant.to_string_lossy().into_owned();
        assert_eq!(project_parent(Some(&path)), Some(base.clone()));
        let missing = base.join("gone").join("plant");
        assert_eq!(project_parent(Some(&missing.to_string_lossy())), None);
        assert_eq!(project_parent(None), None);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn the_commit_default_is_the_usual_stamp() {
        let text = commit_default();
        let (prefix, stamp) = text.split_once(' ').unwrap();
        assert_eq!(prefix, "s7sync");
        assert_eq!(stamp.len(), 15);
        assert_eq!(stamp.as_bytes()[8], b'-');
        assert!(
            stamp
                .chars()
                .enumerate()
                .all(|(i, c)| i == 8 || c.is_ascii_digit())
        );
    }

    #[test]
    fn project_runs_stay_in_the_quick_window() {
        assert!(Popup::run_in_place(&Command::Run(0, Action::Export)));
        assert!(Popup::run_in_place(&Command::Run(0, Action::Import)));
        assert!(Popup::run_in_place(&Command::Run(
            0,
            Action::ExportSelection
        )));
        assert!(Popup::run_in_place(&Command::Run(0, Action::Compare)));
        assert!(Popup::run_in_place(&Command::Run(0, Action::RecordEdits)));
        assert!(Popup::run_in_place(&Command::Run(0, Action::Commit)));
        assert!(!Popup::run_in_place(&Command::Run(
            0,
            Action::OnlineCompare
        )));
        assert!(!Popup::run_in_place(&Command::Run(0, Action::OpenSclbench)));
        assert!(!Popup::run_in_place(&Command::Quit));
    }

    #[test]
    fn the_commit_prompt_has_no_line_of_the_last_run() {
        let plain = card_height(false, NOTE, 0., 7);
        let commit = card_height(true, NOTE, 0., 7);
        assert_eq!(commit, HEADER + COMMIT_H + FOOTER);
        assert!(
            commit < plain,
            "the note line is dropped on the commit page"
        );
    }

    #[test]
    fn lost_focus_hides_only_a_shown_window_without_a_dialog() {
        assert!(hide_on_focus_lost(true, false, false));
        assert!(!hide_on_focus_lost(false, false, false));
        assert!(!hide_on_focus_lost(true, true, false));
        assert!(!hide_on_focus_lost(false, true, false));
        assert!(!hide_on_focus_lost(true, false, true));
    }
}
