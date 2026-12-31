//! The popup menu as data (built and its command ids decoded here, shown by `win`): numbered as
//! cds-text-sync's quick window, the active project's commands at the top under what is selected
//! in the Manager, the other open projects in submenus.

use crate::desktop::selection::Context;
use crate::desktop::title::ProjectRef;
use crate::progress::{Stage, running_line};
use sclbench_link::{MenuKind, MenuLine};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// 1 Disk -> STEP 7
    Import,
    /// 2 STEP 7 -> Disk, every block
    Export,
    /// 2 STEP 7 -> Disk, the blocks selected in the Manager
    ExportSelection,
    /// 3 Compare
    Compare,
    /// 5 Commit
    Commit,
    /// 6 Compare with CPU
    OnlineCompare,
    /// 7 Open the folder in the git program
    OpenGit,
    OpenSync,
    /// 9 Open in sclbench: sclbench-gui on the linked `.sclb`, or on the project folder
    OpenSclbench,
    /// R Record edits in sclbench: the queue of edits sclbench could not take, replayed
    RecordEdits,
}

const ACTIONS: [Action; 10] = [
    Action::Import,
    Action::Export,
    Action::ExportSelection,
    Action::Compare,
    Action::Commit,
    Action::OpenGit,
    Action::OpenSync,
    Action::OpenSclbench,
    Action::RecordEdits,
    Action::OnlineCompare,
];

impl Action {
    pub fn title(self) -> &'static str {
        match self {
            Action::Import => "Disk -> STEP 7",
            Action::Export => "STEP 7 -> Disk",
            Action::ExportSelection => "STEP 7 -> Disk (selection)",
            Action::Compare => "Compare",
            Action::Commit => "Commit",
            Action::OnlineCompare => "Compare with CPU",
            Action::OpenGit => "Open in git program",
            Action::OpenSync => "Open sync folder",
            Action::OpenSclbench => "Open in sclbench",
            Action::RecordEdits => "Record edits in sclbench",
        }
    }
    /// Whether it runs STEP 7 (one run at a time).
    pub fn uses_step7(self) -> bool {
        matches!(
            self,
            Action::Import
                | Action::Export
                | Action::ExportSelection
                | Action::Compare
                | Action::OnlineCompare
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Run(usize, Action),
    Quit,
    /// `s7daemon.ini` in Notepad (made with the defaults commented out when missing).
    OpenSettings,
    /// `s7daemon.ini` read again; a new hotkey registered.
    ReloadSettings,
    /// The quick window (or the Win32 menu), as the hotkey opens it: from the tray icon's menu.
    OpenWindow,
    /// `daemon.log` in Notepad.
    OpenLog,
    /// 4 Switch branch: the branch page in the quick window.
    Branch(usize),
    /// E Project evidence: the panel backups and the line for an agent.
    Evidence(usize),
    /// N Create .sclb for this project.
    CreateSclb(usize),
    /// U Compare with upload: the quick window's row, choosing an upload project first.
    CompareUpload(usize),
    /// TIA Portal row 1: export all blocks and UDTs into the sync folder.
    TiaExport,
    /// TIA Portal row 9: open the sync folder.
    TiaOpenSync,
    /// TIA Portal row N: create a new TIA project from a sclbench build (opens file dialog).
    TiaNewProject,
    /// TIA Portal create confirmation: run `TiaClient::create`.
    TiaCreateStart,
    /// TIA Portal create confirmation: copy `tia-device.txt` path when CPU is missing.
    TiaCreateCopyDevicePath,
    /// TIA Portal create confirmation: return to the normal TIA page.
    TiaCreateBack,
}

const QUIT: u32 = 1;
const OPEN_SETTINGS: u32 = 2;
const RELOAD_SETTINGS: u32 = 3;
const OPEN_WINDOW: u32 = 4;
const OPEN_LOG: u32 = 5;
const BASE: u32 = 100;
const STRIDE: u32 = 10;
/// Commands added after `ACTIONS` was full live in their own range, so every id a script holds
/// keeps its meaning (`BASE + i * STRIDE + slot` stays as it was). The high bit keeps the ranges
/// apart: `EXTRA_BASE | i << 4 | slot`.
const EXTRA_BASE: u32 = 0x8000_0000;
const EXTRA_SHIFT: u32 = 4;
const EXTRA_BRANCH: u32 = 0;
const EXTRA_EVIDENCE: u32 = 1;
const EXTRA_CREATE_SCLB: u32 = 2;
const EXTRA_COMPARE_UPLOAD: u32 = 3;
const EXTRA_TIA_EXPORT: u32 = 4;
const EXTRA_TIA_OPEN_SYNC: u32 = 5;
const EXTRA_TIA_NEW_PROJECT: u32 = 6;
const EXTRA_TIA_CREATE_START: u32 = 7;
const EXTRA_TIA_CREATE_COPY_DEVICE: u32 = 8;
const EXTRA_TIA_CREATE_BACK: u32 = 9;

impl Command {
    /// The command in a few words, as `choose --dry-run` names it.
    pub fn title(self) -> &'static str {
        match self {
            Command::Run(_, a) => a.title(),
            Command::Quit => "Quit",
            Command::OpenSettings => "Open s7daemon.ini",
            Command::ReloadSettings => "Reload s7daemon.ini",
            Command::OpenWindow => "Open window",
            Command::OpenLog => "Open log",
            Command::Branch(_) => "Switch branch",
            Command::Evidence(_) => "Project evidence",
            Command::CreateSclb(_) => "Create .sclb for this project",
            Command::CompareUpload(_) => "Compare with upload",
            Command::TiaExport => "Export to disk",
            Command::TiaOpenSync => "Open sync folder",
            Command::TiaNewProject => "New project from a sclbench build...",
            Command::TiaCreateStart => "Create TIA project",
            Command::TiaCreateCopyDevicePath => "Copy tia-device.txt path",
            Command::TiaCreateBack => "Back",
        }
    }

    pub fn id(self) -> u32 {
        match self {
            Command::Quit => QUIT,
            Command::OpenSettings => OPEN_SETTINGS,
            Command::ReloadSettings => RELOAD_SETTINGS,
            Command::OpenWindow => OPEN_WINDOW,
            Command::OpenLog => OPEN_LOG,
            Command::Run(i, a) => {
                BASE + i as u32 * STRIDE + ACTIONS.iter().position(|x| *x == a).unwrap() as u32
            }
            Command::Branch(i) => extra_id(i, EXTRA_BRANCH),
            Command::Evidence(i) => extra_id(i, EXTRA_EVIDENCE),
            Command::CreateSclb(i) => extra_id(i, EXTRA_CREATE_SCLB),
            Command::CompareUpload(i) => extra_id(i, EXTRA_COMPARE_UPLOAD),
            Command::TiaExport => extra_id(0, EXTRA_TIA_EXPORT),
            Command::TiaOpenSync => extra_id(0, EXTRA_TIA_OPEN_SYNC),
            Command::TiaNewProject => extra_id(0, EXTRA_TIA_NEW_PROJECT),
            Command::TiaCreateStart => extra_id(0, EXTRA_TIA_CREATE_START),
            Command::TiaCreateCopyDevicePath => extra_id(0, EXTRA_TIA_CREATE_COPY_DEVICE),
            Command::TiaCreateBack => extra_id(0, EXTRA_TIA_CREATE_BACK),
        }
    }
    pub fn from_id(id: u32) -> Option<Command> {
        match id {
            QUIT => return Some(Command::Quit),
            OPEN_SETTINGS => return Some(Command::OpenSettings),
            RELOAD_SETTINGS => return Some(Command::ReloadSettings),
            OPEN_WINDOW => return Some(Command::OpenWindow),
            OPEN_LOG => return Some(Command::OpenLog),
            _ => {}
        }
        if id & EXTRA_BASE != 0 {
            let rest = id & !EXTRA_BASE;
            let i = (rest >> EXTRA_SHIFT) as usize;
            return match rest & ((1 << EXTRA_SHIFT) - 1) {
                EXTRA_BRANCH => Some(Command::Branch(i)),
                EXTRA_EVIDENCE => Some(Command::Evidence(i)),
                EXTRA_CREATE_SCLB => Some(Command::CreateSclb(i)),
                EXTRA_COMPARE_UPLOAD => Some(Command::CompareUpload(i)),
                EXTRA_TIA_EXPORT => Some(Command::TiaExport),
                EXTRA_TIA_OPEN_SYNC => Some(Command::TiaOpenSync),
                EXTRA_TIA_NEW_PROJECT => Some(Command::TiaNewProject),
                EXTRA_TIA_CREATE_START => Some(Command::TiaCreateStart),
                EXTRA_TIA_CREATE_COPY_DEVICE => Some(Command::TiaCreateCopyDevicePath),
                EXTRA_TIA_CREATE_BACK => Some(Command::TiaCreateBack),
                _ => None,
            };
        }
        let n = id.checked_sub(BASE)?;
        let a = *ACTIONS.get((n % STRIDE) as usize)?;
        Some(Command::Run((n / STRIDE) as usize, a))
    }
}

fn extra_id(i: usize, slot: u32) -> u32 {
    let i = u32::try_from(i).unwrap_or(u32::MAX >> EXTRA_SHIFT);
    EXTRA_BASE | ((i & (u32::MAX >> EXTRA_SHIFT)) << EXTRA_SHIFT) | slot
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// Greyed text.
    Note(String),
    Entry {
        text: String,
        command: Command,
        enabled: bool,
        /// Why the command cannot run now, when it cannot.
        reason: Option<String>,
        /// The project the command acts on.
        project: Option<String>,
    },
    Separator,
    Sub(String, Vec<Item>),
}

/// The accelerator key of an entry (`&Open`, `E&xit`), upper case; `None` without one.
pub fn accelerator(text: &str) -> Option<String> {
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '&' {
            continue;
        }
        match chars.next() {
            Some('&') => continue,
            Some(k) => return Some(k.to_ascii_uppercase().to_string()),
            None => return None,
        }
    }
    None
}

/// The lines of an `Item` tree: the Win32 menu appends these and `menu` answers them, one
/// function for both.
pub fn wire(items: &[Item]) -> Vec<MenuLine> {
    items
        .iter()
        .map(|item| match item {
            Item::Note(text) => MenuLine {
                kind: MenuKind::Note,
                text: text.clone(),
                ..MenuLine::default()
            },
            Item::Entry {
                text,
                command,
                enabled,
                reason,
                project,
            } => MenuLine {
                id: Some(command.id()),
                key: accelerator(text),
                text: text.clone(),
                enabled: Some(*enabled),
                reason: reason.clone(),
                project: project.clone(),
                kind: MenuKind::Entry,
                ..MenuLine::default()
            },
            Item::Separator => MenuLine {
                kind: MenuKind::Separator,
                ..MenuLine::default()
            },
            Item::Sub(text, sub) => {
                let children = wire(sub);
                let project = children.iter().find_map(|line| line.project.clone());
                MenuLine {
                    text: text.clone(),
                    project,
                    submenu: children,
                    kind: MenuKind::Submenu,
                    ..MenuLine::default()
                }
            }
        })
        .collect()
}

/// How current the state shown is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Freshness {
    /// Read for this show, or nothing it depends on changed since it was.
    #[default]
    Current,
    /// The state last read; something changed since, and it is being read again.
    Stale,
    /// Never read yet: being read.
    Unread,
}

/// What the menu shows of an open project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectInfo {
    pub project: ProjectRef,
    /// The sync folder (none when the title gave no project folder).
    pub sync: Option<String>,
    /// The sync folder's state in a few words (`main, 2 changed on disk`).
    pub status: String,
    /// The sync folder's branch (empty when unknown).
    pub branch: String,
    /// Blocks changed on disk since the last sync.
    pub changed: usize,
    /// There is a base: the folder was synced once.
    pub synced: bool,
    /// What is selected in the Manager (the active project only).
    pub context: Option<Context>,
    /// How current `status`, `branch`, `changed` and `synced` are (`ops::state`).
    pub freshness: Freshness,
    /// The `.sclb` the sync folder is linked to (`sclb =` in its `s7sync.ini`).
    pub sclb: Option<String>,
    /// The build written into the project last (`build =`): the BASE of the next
    /// `sclbench build --patch`; read only for a folder linked to a `.sclb`.
    pub build: Option<String>,
    /// What the header and row 1 say of that link (`ops::sclb`).
    pub sclbench: Option<Linked>,
    /// The prepared upload project remembered for row `U` (`upload =` in `s7sync.ini`).
    pub upload: Option<String>,
}

/// What the quick window shows of a sync folder linked to a `.sclb` (`ops::sclb`): `sclbench: plant.sclb · edits 3 · built
/// 14:02`, the queue, and the blocks the changes on disk are.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Linked {
    /// The `.sclb`'s file name.
    pub sclb: String,
    /// Edits this folder kept in it.
    pub edits: usize,
    /// When its build was made (`HH:MM`, a date before it when not today).
    pub built: Option<String>,
    /// Edits waiting in the queue.
    pub pending: usize,
    /// The blocks of the items changed on disk that 1 would keep as edits.
    pub blocks: Vec<String>,
}

impl Linked {
    /// The header's tail.
    pub fn line(&self) -> String {
        if self.pending > 0 {
            let s = if self.pending == 1 { "" } else { "s" };
            return format!("sclbench: {} edit{s} not recorded", self.pending);
        }
        let mut parts = vec![format!("sclbench: {}", self.sclb)];
        if self.edits > 0 {
            parts.push(format!("edits {}", self.edits));
        }
        if let Some(built) = &self.built {
            parts.push(format!("built {built}"));
        }
        parts.join(" · ")
    }

    /// Row 1's words after the count: `FB110 kept as its edit`.
    pub fn kept_hint(&self) -> Option<String> {
        let (first, more) = self.blocks.split_first()?;
        Some(match more.len() {
            0 => format!("{first} kept as its edit"),
            1 | 2 => format!("{} kept as their edits", self.blocks.join(", ")),
            n => format!("{}, {} +{} kept as their edits", first, more[0], n - 1),
        })
    }
}

/// The state of the run in progress and of the Manager, which grey commands out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Busy {
    /// A run in progress (one at a time).
    pub running: Option<String>,
    /// Its id in the channel (a write or a keep), when it has one.
    pub running_id: Option<String>,
    /// Seconds since it started, for the header (a long first export looks like nothing happens).
    pub running_s: u64,
    /// SIMATIC Manager shows a modal dialog.
    pub manager: bool,
    /// SIMATIC Manager takes no messages (Windows' "not responding"), as while a run's COM call
    /// keeps it busy.
    pub silent: bool,
    /// How far the run is.
    pub stage: Option<Stage>,
    /// The object it is on (`FB12`).
    pub item: Option<String>,
    /// Why 9 Open in sclbench cannot run: no sclbench-gui.exe where it is looked for.
    pub gui_missing: Option<String>,
    /// The last finished run, shown in the quick window until a new show or run.
    pub result: Option<RunResult>,
}

/// The last finished run, shown in the quick window after its progress line (`ok: ...` or
/// `failed: ...` with the report's first line); a failed run stays until the next run or Esc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunResult {
    pub what: String,
    pub ok: bool,
    pub text: String,
    /// The project the run was of (`ProjectRef::key`), so only its page shows the failure.
    pub project: Option<String>,
    /// The text report a click or Enter on the failure line opens.
    pub open: Option<String>,
}

impl RunResult {
    pub fn line(&self) -> String {
        let first = self.text.lines().next().unwrap_or("").trim();
        let tag = if self.ok { "ok" } else { "failed" };
        if first.is_empty() {
            format!("{tag}: {}", self.what)
        } else {
            format!("{tag}: {} · {first}", self.what)
        }
    }
}

impl Busy {
    /// `running: STEP 7 → Disk of plant · Reading blocks from STEP 7 · 120 of 446 · 18 s`.
    pub fn running_line(&self) -> Option<String> {
        let what = self.running.as_deref()?;
        let line = running_line(what, self.stage, self.item.as_deref(), self.running_s);
        Some(if self.silent {
            format!("{line} · {SILENT}")
        } else {
            line
        })
    }
}

/// What the window says while SIMATIC Manager takes no messages.
pub const SILENT: &str = "SIMATIC Manager not answering";

impl Busy {
    /// The note of a Manager that takes no messages and no run going (a run's line says it).
    pub fn silent_note(&self) -> Option<String> {
        (self.silent && self.running.is_none()).then(|| format!("{SILENT}: wait or look at it"))
    }
}

/// Why `action` cannot run now on the project, in a few words; `None` when it can. The Win32 menu
/// greys such an entry, the quick window shows the reason in its place.
pub fn unavailable(action: Action, info: &ProjectInfo, busy: &Busy) -> Option<String> {
    if action == Action::OnlineCompare {
        // read-only, so it needs no sync folder; only a project folder and no run in progress
        if info.project.path.is_none() {
            return Some("the window title gave no project folder".into());
        }
        return busy.running.as_ref().map(|_| "wait: busy".to_string());
    }
    if action == Action::OpenSclbench {
        // the GUI opens the linked `.sclb`, else the project folder: no sync folder needed
        return busy.gui_missing.clone().or_else(|| {
            (info.sclb.is_none() && info.project.path.is_none())
                .then(|| "the window title gave no project folder".into())
        });
    }
    if info.sync.is_none() {
        return Some("no sync folder".into());
    }
    if matches!(action, Action::OpenGit | Action::OpenSync) {
        return None;
    }
    if busy.running.is_some() {
        return Some("wait: busy".into());
    }
    if action == Action::RecordEdits {
        let waiting = info.sclbench.as_ref().is_some_and(|l| l.pending > 0);
        return (!waiting).then(|| "no edits wait".into());
    }
    if action != Action::Import {
        return None;
    }
    if busy.manager {
        Some("SIMATIC Manager shows a dialog".into())
    } else if info.freshness == Freshness::Unread {
        Some("checking…".into())
    } else if !info.synced {
        Some("run 2 first".into())
    } else if info.changed == 0 {
        Some("nothing changed on disk".into())
    } else {
        None
    }
}

/// Why 4 Switch branch cannot run now, in a few words; both the quick window's row and the
/// Win32/pipe menu grey with this reason.
pub fn branch_unavailable(info: &ProjectInfo, busy: &Busy) -> Option<String> {
    if info.sync.is_none() {
        Some("no sync folder".into())
    } else if info.branch.is_empty() {
        Some("no git folder yet: 2 creates it".into())
    } else {
        busy.running.as_ref().map(|_| "wait: busy".to_string())
    }
}

/// Why `U Compare with upload…` cannot run now: it needs a project folder and a sync folder
/// (where `upload =` is remembered), and no run going on.
pub fn upload_unavailable(info: &ProjectInfo, busy: &Busy) -> Option<String> {
    if info.project.path.is_none() {
        return Some("the window title gave no project folder".into());
    }
    if info.sync.is_none() {
        return Some("no sync folder".into());
    }
    busy.running.as_ref().map(|_| "wait: busy".to_string())
}

/// The Win32 menu's text of an entry: a greyed row carries its reason, as the quick window's
/// row shows it in place of the hint.
pub fn classic_text(line: &MenuLine) -> String {
    match (&line.enabled, &line.reason) {
        (Some(false), Some(reason)) => format!("{} — {reason}", line.text),
        _ => line.text.clone(),
    }
}

/// Why a command that only exists as a row of the quick window cannot run in the Win32 menu or
/// a pipe `choose`: the same text the row shows there and `choose --dry-run` refuses with.
pub fn quick_only(command: Command) -> Option<&'static str> {
    match command {
        Command::Branch(_) => Some("Switch branch is a page of the quick window (menu = window)"),
        Command::Evidence(_) => {
            Some("Project evidence is a page of the quick window (menu = window)")
        }
        Command::CreateSclb(_) => {
            Some("Create .sclb is a row of the quick window's evidence page (menu = window)")
        }
        Command::CompareUpload(_) => {
            Some("Compare with upload is a row of the quick window (menu = window)")
        }
        _ => None,
    }
}

fn label(p: &ProjectRef) -> String {
    let online = if p.online { " (online)" } else { "" };
    match &p.path {
        Some(path) => format!("{}{online} — {path}", p.name),
        None => format!("{}{online}", p.name),
    }
}

fn n_label(numbered: bool, key: char, text: &str) -> String {
    if numbered {
        format!("&{key}  {text}")
    } else {
        text.to_string()
    }
}

fn more_entries(i: usize, info: &ProjectInfo, busy: &Busy, numbered: bool) -> Vec<Item> {
    let mut out = Vec::new();
    let entry = |text: String, command: Command, reason: Option<String>| Item::Entry {
        enabled: reason.is_none(),
        text,
        command,
        reason,
        project: Some(info.project.name.clone()),
    };
    out.push(entry(
        n_label(numbered, '4', "Switch branch"),
        Command::Branch(i),
        quick_only(Command::Branch(i)).map(str::to_string),
    ));
    out.push(entry(
        n_label(numbered, '7', Action::OpenGit.title()),
        Command::Run(i, Action::OpenGit),
        unavailable(Action::OpenGit, info, busy),
    ));
    out.push(entry(
        n_label(numbered, '8', "Settings"),
        Command::OpenSettings,
        None,
    ));
    out.push(entry(
        n_label(numbered, 'E', "Project evidence"),
        Command::Evidence(i),
        quick_only(Command::Evidence(i)).map(str::to_string),
    ));
    out.push(entry(
        n_label(numbered, 'O', Action::OpenSync.title()),
        Command::Run(i, Action::OpenSync),
        unavailable(Action::OpenSync, info, busy),
    ));
    if let Some(c) = info.context.as_ref().filter(|c| c.has_items()) {
        let list = c.items_label(4);
        out.push(entry(
            match numbered {
                true => format!(
                    "&S  {} (only the selected: {list})",
                    Action::ExportSelection.title()
                ),
                false => format!(
                    "{} (only the selected: {list})",
                    Action::ExportSelection.title()
                ),
            },
            Command::Run(i, Action::ExportSelection),
            unavailable(Action::ExportSelection, info, busy),
        ));
    }
    if let Some(l) = info.sclbench.as_ref().filter(|l| l.pending > 0) {
        let n = l.pending;
        out.push(entry(
            match numbered {
                true => format!("&R  {} ({n} waiting)", Action::RecordEdits.title()),
                false => format!("{} ({n} waiting)", Action::RecordEdits.title()),
            },
            Command::Run(i, Action::RecordEdits),
            unavailable(Action::RecordEdits, info, busy),
        ));
    }
    out
}

fn entries(i: usize, info: &ProjectInfo, busy: &Busy, numbered: bool) -> Vec<Item> {
    let mut out = Vec::new();
    let Some(sync) = &info.sync else {
        out.push(Item::Note(
            "The window title gave no project folder: no sync folder".into(),
        ));
        return out;
    };
    let tail = (info.sclbench.as_ref()).map_or(String::new(), |l| format!(" — {}", l.line()));
    out.push(Item::Note(format!("Sync: {sync} — {}{tail}", info.status)));
    if let Some(c) = &info.context {
        out.push(Item::Note(format!("Selected: {}", c.describe())));
    }
    if busy.manager {
        out.push(Item::Note(
            "SIMATIC Manager is busy (a dialog is open): no writing".into(),
        ));
    }
    let entry = |text: String, a: Action| {
        let reason = unavailable(a, info, busy);
        Item::Entry {
            text,
            command: Command::Run(i, a),
            enabled: reason.is_none(),
            reason,
            project: Some(info.project.name.clone()),
        }
    };
    out.push(entry(
        n_label(
            numbered,
            '1',
            &format!(
                "{} ({})",
                Action::Import.title(),
                if info.synced {
                    let kept = (info.sclbench.as_ref()).and_then(|l| l.kept_hint());
                    match kept {
                        Some(kept) if info.changed > 0 => {
                            format!("{} changed · {kept}", info.changed)
                        }
                        _ => format!("{} changed", info.changed),
                    }
                } else {
                    "run 2 first".into()
                }
            ),
        ),
        Action::Import,
    ));
    out.push(entry(
        n_label(
            numbered,
            '2',
            &format!("{} (blocks, sources, symbols)", Action::Export.title()),
        ),
        Action::Export,
    ));
    out.push(entry(
        n_label(numbered, '3', Action::Compare.title()),
        Action::Compare,
    ));
    out.push(entry(
        n_label(numbered, '5', Action::Commit.title()),
        Action::Commit,
    ));
    out.push(entry(
        n_label(numbered, '6', Action::OnlineCompare.title()),
        Action::OnlineCompare,
    ));
    let upload_reason = upload_unavailable(info, busy);
    out.push(Item::Entry {
        text: n_label(numbered, 'U', "Compare with upload…"),
        command: Command::CompareUpload(i),
        enabled: upload_reason.is_none(),
        reason: upload_reason,
        project: Some(info.project.name.clone()),
    });
    out.push(entry(
        n_label(numbered, '9', Action::OpenSclbench.title()),
        Action::OpenSclbench,
    ));
    out.push(Item::Sub(
        n_label(numbered, '0', "More"),
        more_entries(i, info, busy, numbered),
    ));
    out
}

/// The menu for the open projects; `active` is the project of the Manager's active window: its
/// commands are at the top, numbered.
/// Why no project's commands are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Absence {
    /// No SIMATIC Manager runs.
    NoManager,
    /// The Manager runs with no project open.
    NoProject,
}

impl Absence {
    pub fn of(manager_open: bool) -> Absence {
        if manager_open {
            Absence::NoProject
        } else {
            Absence::NoManager
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Absence::NoManager => "SIMATIC Manager is not open",
            Absence::NoProject => "No project open in SIMATIC Manager",
        }
    }

    /// What to do about it.
    pub fn hint(self) -> &'static str {
        match self {
            Absence::NoManager => "start it and open a project: the hotkey works over it",
            Absence::NoProject => "open a project in it: the hotkey works over it",
        }
    }
}

/// The tray icon's right click: a way out whatever the Manager does. `open` names the window
/// (or `menu` in the classic mode) and its hotkey, when there is a project to show.
pub fn tray(open: Option<(&str, Option<&str>)>) -> Vec<Item> {
    let mut items = Vec::new();
    if let Some((what, hotkey)) = open {
        items.push(Item::Entry {
            text: match hotkey {
                Some(key) => format!("&Open {what}\t{key}"),
                None => format!("&Open {what}"),
            },
            command: Command::OpenWindow,
            enabled: true,
            reason: None,
            project: None,
        });
    }
    for (text, command) in [
        ("Open &log", Command::OpenLog),
        ("Open s7daemon.&ini", Command::OpenSettings),
    ] {
        items.push(Item::Entry {
            text: text.into(),
            command,
            enabled: true,
            reason: None,
            project: None,
        });
    }
    items.push(Item::Separator);
    items.push(Item::Entry {
        text: "E&xit".into(),
        command: Command::Quit,
        enabled: true,
        reason: None,
        project: None,
    });
    items
}

/// The Win32 menu of the hotkey and the left click; `manager_open`: a SIMATIC Manager runs.
pub fn build(
    projects: &[ProjectInfo],
    active: Option<usize>,
    busy: &Busy,
    manager_open: bool,
) -> Vec<Item> {
    let mut items = Vec::new();
    if let Some(line) = busy.running_line() {
        let line = line.strip_prefix("running: ").unwrap_or(&line);
        items.push(Item::Note(format!("Running: {line}")));
        items.push(Item::Separator);
    } else if let Some(note) = busy.silent_note() {
        items.push(Item::Note(note));
        items.push(Item::Separator);
    }
    let first = active
        .filter(|&a| a < projects.len())
        .or((!projects.is_empty()).then_some(0));
    match first {
        None => {
            items.push(Item::Note(Absence::of(manager_open).text().into()));
            items.push(Item::Entry {
                text: "&8  Settings".into(),
                command: Command::OpenSettings,
                enabled: true,
                reason: None,
                project: None,
            });
        }
        Some(a) => {
            items.push(Item::Note(label(&projects[a].project)));
            items.extend(entries(a, &projects[a], busy, true));
            let others: Vec<usize> = (0..projects.len()).filter(|&i| i != a).collect();
            if !others.is_empty() {
                items.push(Item::Separator);
                for i in others {
                    items.push(Item::Sub(
                        label(&projects[i].project),
                        entries(i, &projects[i], busy, false),
                    ));
                }
            }
        }
    }
    items.push(Item::Separator);
    items.push(Item::Entry {
        text: "&Quit".into(),
        command: Command::Quit,
        enabled: true,
        reason: None,
        project: None,
    });
    items
}

/// What a dry-run choose would do: the command and project, and the checks it would pass.
/// A command that cannot run now (greyed) is refused with the same reason the menu shows.
pub fn preview(
    command: Command,
    infos: &[ProjectInfo],
    busy: &Busy,
    lock_holder: Option<&str>,
) -> Result<sclbench_link::Chosen, String> {
    let mut checks = Vec::new();
    let project = match command {
        Command::Run(i, action) => {
            let info = infos
                .get(i)
                .ok_or_else(|| format!("no project {i} in the menu"))?;
            if let Some(reason) = unavailable(action, info, busy) {
                return Err(reason);
            }
            let project = Some(info.project.name.clone());
            if action.uses_step7() {
                checks.push(match lock_holder {
                    Some(holder) => format!("s7daemon-write held by {holder}"),
                    None => "s7daemon-write free".into(),
                });
                checks.push(if busy.manager {
                    "SIMATIC Manager shows a dialog".into()
                } else {
                    "SIMATIC Manager has no dialog".into()
                });
                checks.push(if busy.silent {
                    "SIMATIC Manager is not answering".into()
                } else {
                    "SIMATIC Manager answers".into()
                });
            } else if action == Action::OpenSclbench {
                checks.push("sclbench-gui.exe is present".into());
                checks.push(match &info.sclb {
                    Some(sclb) => format!("open {sclb}"),
                    None => match &info.project.path {
                        Some(path) => format!("open {path}"),
                        None => "open window".into(),
                    },
                });
            } else {
                checks.push(format!("sync folder {:?}", info.sync));
            }
            project
        }
        Command::OpenWindow => {
            checks.push("quick window or Win32 menu".into());
            None
        }
        Command::OpenSettings => {
            checks.push("s7daemon.ini in Notepad".into());
            None
        }
        Command::ReloadSettings => {
            checks.push("read s7daemon.ini again".into());
            None
        }
        Command::OpenLog => {
            checks.push("daemon.log in Notepad".into());
            None
        }
        Command::Branch(i)
        | Command::Evidence(i)
        | Command::CreateSclb(i)
        | Command::CompareUpload(i) => {
            let _ = infos
                .get(i)
                .ok_or_else(|| format!("no project {i} in the menu"))?;
            return Err(quick_only(command)
                .unwrap_or("this row runs in the quick window only")
                .into());
        }
        Command::Quit => None,
        Command::TiaExport => {
            checks.push("read-only export from TIA Portal into sync folder".into());
            None
        }
        Command::TiaOpenSync => {
            checks.push("open TIA sync folder".into());
            None
        }
        Command::TiaNewProject => {
            return Err(
                "needs the window: open Alt+Q over TIA Portal to pick tia-order.txt".into(),
            );
        }
        Command::TiaCreateStart => {
            checks.push("create a new TIA Portal project from the chosen build".into());
            None
        }
        Command::TiaCreateCopyDevicePath => {
            checks.push("copy tia-device.txt path".into());
            None
        }
        Command::TiaCreateBack => {
            checks.push("return to the TIA Portal page".into());
            None
        }
    };
    Ok(sclbench_link::Chosen {
        command: command.title().into(),
        project,
        checks,
        dry_run: true,
        ..sclbench_link::Chosen::default()
    })
}

/// State shown by the TIA Portal quick window and Win32 fallback menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TiaMenuState {
    Reading,
    Ready {
        project: String,
        project_path: String,
        sync_dir: String,
        sync_exists: bool,
        pid: u32,
        note: Option<String>,
    },
    Disabled {
        project: Option<String>,
        reason: String,
        pid: Option<u32>,
    },
    Create {
        pid: u32,
        build_dir: String,
        block_count: usize,
        device: Option<String>,
        device_file: String,
        target_dir: String,
        note: Option<String>,
    },
}

/// Which menu scene the quick window is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SceneKind {
    #[default]
    Manager,
    Tia,
}

/// Pure rule deciding which scene to open or refresh:
/// - On `show` (`shown == None`), follow the window in front right now.
/// - On `refresh` (`shown == Some(prev)`), keep `prev` because our own window is in front.
pub fn choose_scene(front: crate::desktop::front::Front, shown: Option<SceneKind>) -> SceneKind {
    if let Some(prev) = shown {
        return prev;
    }
    match front {
        crate::desktop::front::Front::Tia => SceneKind::Tia,
        _ => SceneKind::Manager,
    }
}

/// Pure cleanup at the end of a TIA export or create run: releases guards and updates note.
pub fn apply_tia_done(
    cache: &mut TiaCache,
    pid: u32,
    sync_dir: Option<&std::path::Path>,
    note: Option<String>,
) {
    if let Some(dir) = sync_dir {
        cache.finish_sync(dir);
    } else {
        cache.pending_create = None;
    }
    cache.set_note(pid, note);
}

/// Pure per-PID cache and guard for TIA Portal menu state (tested on Linux without Win32/TIA).
#[derive(Debug, Default)]
pub struct TiaCache {
    pub active_pid: Option<u32>,
    pub in_flight: Option<u32>,
    pub entries: std::collections::BTreeMap<u32, TiaMenuState>,
    pub sync_dir_running: Option<std::path::PathBuf>,
    pub pending_create: Option<TiaMenuState>,
}

impl TiaCache {
    /// Mark `pid` as the shown TIA window. Returns `true` if a background `processes()` read
    /// should be started (kept cached if already known, `Reading` only the first time).
    pub fn begin_query(&mut self, pid: u32) -> bool {
        self.active_pid = Some(pid);
        self.entries.entry(pid).or_insert(TiaMenuState::Reading);
        if self.in_flight == Some(pid) {
            return false;
        }
        self.in_flight = Some(pid);
        true
    }

    /// Apply a completed lookup result for `for_pid`.
    /// When `alive` is `Some`, drops entries for closed TIA processes.
    /// Returns `true` only if `for_pid` is still the active (shown) PID.
    pub fn apply_state(
        &mut self,
        for_pid: u32,
        mut state: TiaMenuState,
        alive: Option<&[u32]>,
    ) -> bool {
        if self.in_flight == Some(for_pid) {
            self.in_flight = None;
        }
        // Pid 0 asks for the only TIA running: from here on it is known by its own pid.
        let for_pid = match &state {
            TiaMenuState::Ready { pid, .. } if for_pid == 0 => {
                self.entries.remove(&0);
                if self.active_pid == Some(0) {
                    self.active_pid = Some(*pid);
                }
                *pid
            }
            TiaMenuState::Disabled { pid: Some(pid), .. } if for_pid == 0 => {
                self.entries.remove(&0);
                if self.active_pid == Some(0) {
                    self.active_pid = Some(*pid);
                }
                *pid
            }
            _ => for_pid,
        };
        if let Some(pids) = alive {
            let set: std::collections::BTreeSet<u32> = pids.iter().copied().collect();
            self.entries.retain(|k, _| set.contains(k));
        }
        if let (
            TiaMenuState::Ready {
                note, project_path, ..
            },
            Some(TiaMenuState::Ready {
                note: prev_note,
                project_path: prev_path,
                ..
            }),
        ) = (&mut state, self.entries.get(&for_pid))
            // another project may be open in the same TIA since
            && project_path == prev_path
        {
            *note = prev_note.clone();
        }
        if !matches!(state, TiaMenuState::Disabled { .. }) || self.active_pid == Some(for_pid) {
            self.entries.insert(for_pid, state);
        }
        self.active_pid == Some(for_pid)
    }

    pub fn current(&self, pid: u32) -> TiaMenuState {
        if let Some(create) = &self.pending_create
            && matches!(create, TiaMenuState::Create { pid: cpid, .. } if *cpid == pid || pid == 0)
        {
            return create.clone();
        }
        self.entries
            .get(&pid)
            .cloned()
            .unwrap_or(TiaMenuState::Reading)
    }

    pub fn set_note(&mut self, pid: u32, note: Option<String>) {
        if let Some(TiaMenuState::Ready { note: n, .. }) = self.entries.get_mut(&pid) {
            *n = note;
        }
    }

    /// Prevent two syncs of the same folder at once without taking `s7daemon-write`.
    pub fn try_start_sync(&mut self, dir: &std::path::Path) -> bool {
        if self.sync_dir_running.as_deref() == Some(dir) {
            return false;
        }
        self.sync_dir_running = Some(dir.to_path_buf());
        true
    }

    pub fn finish_sync(&mut self, dir: &std::path::Path) {
        if self.sync_dir_running.as_deref() == Some(dir) {
            self.sync_dir_running = None;
        }
    }
}

/// Whether `Disabled` represents a running TIA Portal with no project open.
pub fn is_free_tia(reason: &str) -> bool {
    reason.to_ascii_lowercase().contains("no project is open")
}

/// One `Item` tree for TIA Portal, shared by the Win32 menu, `menu --for tia`, and the quick window.
pub fn tia_menu(state: &TiaMenuState, running: bool) -> Vec<Item> {
    match state {
        TiaMenuState::Reading => vec![
            Item::Note("reading... · TIA Portal".into()),
            Item::Separator,
            Item::Entry {
                text: "&1  Export to disk".into(),
                command: Command::TiaExport,
                enabled: false,
                reason: Some("reading TIA Portal processes...".into()),
                project: None,
            },
            Item::Entry {
                text: "&9  Open sync folder".into(),
                command: Command::TiaOpenSync,
                enabled: false,
                reason: Some("no sync folder yet".into()),
                project: None,
            },
            Item::Entry {
                text: "&N  New project from a sclbench build...".into(),
                command: Command::TiaNewProject,
                enabled: false,
                reason: Some("reading TIA Portal processes...".into()),
                project: None,
            },
        ],
        TiaMenuState::Disabled {
            project,
            reason,
            pid,
        } => {
            let header = match project {
                Some(p) if !p.is_empty() => format!("{p} · TIA Portal"),
                _ => "TIA Portal".into(),
            };
            let can_create = !running && pid.is_some() && is_free_tia(reason);
            let create_reason = if running {
                Some("running...".into())
            } else if can_create {
                None
            } else {
                Some(reason.clone())
            };
            vec![
                Item::Note(header),
                Item::Separator,
                Item::Entry {
                    text: "&1  Export to disk".into(),
                    command: Command::TiaExport,
                    enabled: false,
                    reason: Some(reason.clone()),
                    project: project.clone(),
                },
                Item::Entry {
                    text: "&9  Open sync folder".into(),
                    command: Command::TiaOpenSync,
                    enabled: false,
                    reason: Some("no sync folder yet".into()),
                    project: project.clone(),
                },
                Item::Entry {
                    text: "&N  New project from a sclbench build...".into(),
                    command: Command::TiaNewProject,
                    enabled: can_create,
                    reason: create_reason,
                    project: project.clone(),
                },
            ]
        }
        TiaMenuState::Ready {
            project,
            sync_exists,
            note,
            ..
        } => {
            let mut items = vec![Item::Note(format!("{project} · TIA Portal"))];
            if let Some(n) = note {
                items.push(Item::Note(n.clone()));
            }
            items.push(Item::Separator);
            items.push(Item::Entry {
                text: "&1  Export to disk".into(),
                command: Command::TiaExport,
                enabled: !running,
                reason: running.then(|| "running...".into()),
                project: Some(project.clone()),
            });
            items.push(Item::Entry {
                text: "&9  Open sync folder".into(),
                command: Command::TiaOpenSync,
                enabled: *sync_exists,
                reason: (!*sync_exists).then(|| "sync folder does not exist yet".into()),
                project: Some(project.clone()),
            });
            items.push(Item::Entry {
                text: "&N  New project from a sclbench build...".into(),
                command: Command::TiaNewProject,
                enabled: false,
                reason: Some("close the project in TIA first".into()),
                project: Some(project.clone()),
            });
            items
        }
        TiaMenuState::Create {
            build_dir,
            block_count,
            device,
            device_file,
            target_dir,
            note,
            ..
        } => {
            let mut items = vec![
                Item::Note("New project from a sclbench build · TIA Portal".into()),
                Item::Note(format!("build: {build_dir} ({block_count} blocks)")),
                Item::Note(match device {
                    Some(d) => format!("CPU: {d}"),
                    None => "CPU: no CPU known: put it into tia-device.txt".into(),
                }),
                Item::Note(format!("place: {target_dir}")),
            ];
            if let Some(n) = note {
                items.push(Item::Note(n.clone()));
            }
            items.push(Item::Separator);
            let can_start = !running && device.is_some();
            items.push(Item::Entry {
                text: "Enter  Create project".into(),
                command: Command::TiaCreateStart,
                enabled: can_start,
                reason: if running {
                    Some("running...".into())
                } else if device.is_none() {
                    Some("no CPU known: put it into tia-device.txt".into())
                } else {
                    None
                },
                project: None,
            });
            if device.is_none() {
                items.push(Item::Entry {
                    text: "&C  Copy tia-device.txt path".into(),
                    command: Command::TiaCreateCopyDevicePath,
                    enabled: true,
                    reason: Some(device_file.clone()),
                    project: None,
                });
            }
            items.push(Item::Entry {
                text: "Esc  Back".into(),
                command: Command::TiaCreateBack,
                enabled: !running,
                reason: running.then(|| "running...".into()),
                project: None,
            });
            items
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::selection::ProgramRef;

    fn info(name: &str, path: Option<&str>, changed: usize) -> ProjectInfo {
        ProjectInfo {
            project: ProjectRef {
                name: name.into(),
                path: path.map(Into::into),
                online: false,
            },
            sync: path.map(|p| format!("{p}-s7sync")),
            status: "main".into(),
            branch: "main".into(),
            changed,
            synced: true,
            context: None,
            freshness: Freshness::Current,
            sclb: None,
            build: None,
            sclbench: None,
            upload: None,
        }
    }

    fn enabled(m: &[Item], c: Command) -> Option<bool> {
        m.iter().find_map(|i| match i {
            Item::Entry {
                command, enabled, ..
            } if *command == c => Some(*enabled),
            Item::Sub(_, sub) => enabled(sub, c),
            _ => None,
        })
    }

    #[test]
    fn ids_round_trip() {
        for c in [
            Command::Quit,
            Command::OpenSettings,
            Command::ReloadSettings,
            Command::OpenWindow,
            Command::OpenLog,
            Command::Run(0, Action::Import),
            Command::Run(7, Action::OpenSync),
            Command::Run(3, Action::ExportSelection),
            Command::Run(0, Action::OnlineCompare),
            Command::Run(2, Action::RecordEdits),
            Command::Branch(0),
            Command::Branch(4),
            Command::Evidence(0),
            Command::CreateSclb(1),
            Command::CompareUpload(0),
            Command::CompareUpload(3),
        ] {
            assert_eq!(Command::from_id(c.id()), Some(c));
        }
        // the new commands live above the run range; no id an old script held moved
        assert_eq!(Command::Run(0, Action::Import).id(), 100);
        assert_eq!(Command::Run(0, Action::RecordEdits).id(), 108);
        assert_eq!(Command::Run(0, Action::OnlineCompare).id(), 109);
        assert_eq!(Command::Run(1, Action::Import).id(), 110);
        assert_ne!(
            Command::Evidence(0).id(),
            Command::Run(0, Action::Import).id()
        );
        assert_eq!(Command::from_id(0x8000_000f), None);
        assert_eq!(Command::from_id(0), None);
        assert_eq!(Command::from_id(99), None);
        assert_eq!(
            Command::from_id(108),
            Some(Command::Run(0, Action::RecordEdits))
        );
        assert_eq!(
            Command::from_id(109),
            Some(Command::Run(0, Action::OnlineCompare))
        );
        assert_eq!(Command::from_id(110), Some(Command::Run(1, Action::Import)));
    }

    fn commands(items: &[Item]) -> Vec<Command> {
        items
            .iter()
            .filter_map(|i| match i {
                Item::Entry { command, .. } => Some(*command),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn no_project() {
        // no Manager, or one without a project: why, the settings and the way out, never nothing
        for (manager, why) in [
            (true, "No project open in SIMATIC Manager"),
            (false, "SIMATIC Manager is not open"),
        ] {
            let m = build(&[], None, &Busy::default(), manager);
            assert_eq!(m[0], Item::Note(why.into()));
            assert_eq!(
                commands(&m),
                [Command::OpenSettings, Command::Quit],
                "{why}"
            );
        }
    }

    #[test]
    fn tray_menu() {
        let m = tray(Some(("window", Some("Alt+Q"))));
        assert_eq!(
            commands(&m),
            [
                Command::OpenWindow,
                Command::OpenLog,
                Command::OpenSettings,
                Command::Quit
            ]
        );
        assert!(
            matches!(&m[0], Item::Entry { text, .. } if text == "&Open window\tAlt+Q"),
            "{m:?}"
        );
        // without a project: no window to open, the rest always
        let m = tray(None);
        assert_eq!(
            commands(&m),
            [Command::OpenLog, Command::OpenSettings, Command::Quit]
        );
        assert_eq!(m[2], Item::Separator);
        assert!(matches!(&m[3], Item::Entry { text, enabled: true, .. } if text == "E&xit"));
    }

    #[test]
    fn active_first_numbered_with_selection() {
        let mut ps = vec![
            info("plant", Some(r"C:\p\plantB"), 0),
            info("plant", Some(r"C:\p\plantA"), 2),
        ];
        ps[1].context = Some(Context {
            program: Some(ProgramRef {
                name: "S7 Program".into(),
                parent: "CPU314".into(),
            }),
            folder: Some("Blocks".into()),
            blocks: vec!["FC999".into()],
            sources: vec![],
            symbols: false,
        });
        let m = build(&ps, Some(1), &Busy::default(), true);
        assert_eq!(m[0], Item::Note(r"plant — C:\p\plantA".into()));
        assert_eq!(m[1], Item::Note(r"Sync: C:\p\plantA-s7sync — main".into()));
        assert_eq!(
            m[2],
            Item::Note("Selected: S7 Program / Blocks: FC999".into())
        );
        assert!(
            matches!(&m[3], Item::Entry { text, command: Command::Run(1, Action::Import), enabled: true, .. } if text == "&1  Disk -> STEP 7 (2 changed)")
        );
        // the selection row lives in 0 More
        let more = m.iter().find_map(|i| match i {
            Item::Sub(text, sub) if text == "&0  More" => Some(sub),
            _ => None,
        });
        let Some(more) = more else {
            panic!("no More: {m:?}")
        };
        assert_eq!(
            enabled(more, Command::Run(1, Action::ExportSelection)),
            Some(true)
        );
        assert!(
            more.iter()
                .any(|i| matches!(i, Item::Entry { text, .. } if text.contains("FC999")))
        );
        let Some((other, sub)) = m.iter().find_map(|i| match i {
            Item::Sub(t, sub) if t.contains("plantB") => Some((t, sub)),
            _ => None,
        }) else {
            panic!("{m:?}")
        };
        assert_eq!(other, r"plant — C:\p\plantB");
        // nothing changed on disk: nothing for 1; no selection there
        assert_eq!(enabled(sub, Command::Run(0, Action::Import)), Some(false));
        assert_eq!(enabled(sub, Command::Run(0, Action::ExportSelection)), None);
    }

    fn row<'a>(lines: &'a [MenuLine], key: &str) -> &'a MenuLine {
        lines
            .iter()
            .find(|l| l.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("no row {key}"))
    }

    #[test]
    fn menu_lines_are_the_win32_lines() {
        let mut ps = vec![
            info("plant", Some(r"C:\p\plantB"), 0),
            info("plant", Some(r"C:\p\plantA"), 2),
        ];
        ps[1].context = Some(Context {
            program: Some(ProgramRef {
                name: "S7 Program".into(),
                parent: "CPU314".into(),
            }),
            folder: Some("Blocks".into()),
            blocks: vec!["FC999".into()],
            sources: vec![],
            symbols: false,
        });
        let items = build(&ps, Some(1), &Busy::default(), true);
        let rows = wire(&items);
        // the same lines build_menu appends: ids, keys, reasons and projects
        let import = row(&rows, "1");
        assert_eq!(import.kind, MenuKind::Entry);
        assert_eq!(import.id, Some(Command::Run(1, Action::Import).id()));
        assert_eq!(import.text, "&1  Disk -> STEP 7 (2 changed)");
        assert_eq!(import.enabled, Some(true));
        assert_eq!(import.reason, None);
        assert_eq!(import.project.as_deref(), Some("plant"));
        let compare_cpu = row(&rows, "6");
        assert_eq!(
            compare_cpu.id.and_then(Command::from_id),
            Some(Command::Run(1, Action::OnlineCompare))
        );
        assert_eq!(compare_cpu.text, "&6  Compare with CPU");
        assert_eq!(compare_cpu.enabled, Some(true));
        let quit = rows.last().unwrap();
        assert_eq!(quit.key.as_deref(), Some("Q"));
        assert_eq!(quit.id.and_then(Command::from_id), Some(Command::Quit));
        assert_eq!(quit.kind, MenuKind::Entry);
        // notes and separators stay in place, and submenus carry their children
        assert_eq!(rows[0].kind, MenuKind::Note);
        assert!(rows.iter().any(|l| l.kind == MenuKind::Separator));
        let sub = rows.iter().find(|l| l.kind == MenuKind::Submenu).unwrap();
        assert_eq!(sub.text, "&0  More");
        assert_eq!(sub.project.as_deref(), Some("plant"));
        assert!(
            sub.submenu
                .iter()
                .filter(|l| l.kind == MenuKind::Entry)
                .all(|l| l.id.is_some())
        );
        let other = rows
            .iter()
            .find(|l| l.kind == MenuKind::Submenu && l.text.contains("plantB"))
            .unwrap();
        assert!(other.submenu.iter().any(|l| l.key.is_none()));
        // disabled rows carry the reason the greyed menu shows
        let busy = Busy {
            running: Some("Compare of plant".into()),
            running_s: 2,
            ..Busy::default()
        };
        let rows = wire(&build(&ps, Some(1), &busy, true));
        let two = row(&rows, "2");
        assert_eq!(two.enabled, Some(false));
        assert_eq!(two.reason.as_deref(), Some("wait: busy"));
        assert_eq!(two.text, "&2  STEP 7 -> Disk (blocks, sources, symbols)");

        let tray_items = tray(Some(("window", Some("Alt+Q"))));
        let tw = wire(&tray_items);
        assert_eq!(tw[0].key.as_deref(), Some("O"));
        assert_eq!(tw[0].text, "&Open window\tAlt+Q");
        assert_eq!(tw[0].id, Some(Command::OpenWindow.id()));
        assert!(tw.iter().any(|l| l.kind == MenuKind::Separator));
        assert_eq!(accelerator("E&xit").as_deref(), Some("X"));
        assert_eq!(accelerator("a && b &c"), Some("C".into()));
    }

    #[test]
    fn choose_dry_run_previews_the_checks() {
        let ps = [info("plant", Some(r"C:\p\plant"), 1)];
        let busy = Busy::default();
        let import = Command::Run(0, Action::Import);
        let run = preview(import, &ps, &busy, None).unwrap();
        assert!(run.dry_run);
        assert_eq!(run.command, "Disk -> STEP 7");
        assert_eq!(run.project.as_deref(), Some("plant"));
        assert!(run.checks.iter().any(|c| c == "s7daemon-write free"));
        let held = preview(import, &ps, &busy, Some("s7daemon (plant)")).unwrap();
        assert!(held.checks.iter().any(|c| c.contains("held by s7daemon")));
        let busy = Busy {
            manager: true,
            ..Busy::default()
        };
        assert_eq!(
            preview(import, &ps, &busy, None).unwrap_err(),
            "SIMATIC Manager shows a dialog"
        );
        assert_eq!(
            preview(Command::OpenWindow, &[], &Busy::default(), None)
                .unwrap()
                .project,
            None
        );
        assert_eq!(
            preview(Command::Branch(0), &ps, &Busy::default(), None).unwrap_err(),
            "Switch branch is a page of the quick window (menu = window)"
        );
        assert_eq!(
            preview(Command::Evidence(0), &ps, &Busy::default(), None).unwrap_err(),
            "Project evidence is a page of the quick window (menu = window)"
        );
        assert_eq!(
            preview(Command::CreateSclb(0), &ps, &Busy::default(), None).unwrap_err(),
            "Create .sclb is a row of the quick window's evidence page (menu = window)"
        );
        assert_eq!(
            preview(Command::CompareUpload(0), &ps, &Busy::default(), None).unwrap_err(),
            "Compare with upload is a row of the quick window (menu = window)"
        );
    }

    #[test]
    fn wire_entries_know_their_command() {
        let ps = [info("p", Some(r"C:\p"), 0)];
        let lines = wire(&build(&ps, None, &Busy::default(), true));
        let import = lines
            .iter()
            .find(|l| l.key.as_deref() == Some("1"))
            .unwrap();
        assert_eq!(
            import.id.and_then(Command::from_id),
            Some(Command::Run(0, Action::Import))
        );
        // 1 is greyed (nothing changed); in More, 4 and E are rows of the quick window only
        assert_eq!(lines.iter().filter(|l| l.enabled == Some(false)).count(), 1);
        let more = lines
            .iter()
            .find(|l| l.kind == MenuKind::Submenu && l.text.contains("More"))
            .unwrap();
        let four = more
            .submenu
            .iter()
            .find(|l| l.key.as_deref() == Some("4"))
            .unwrap();
        assert_eq!(four.enabled, Some(false));
        assert_eq!(
            four.reason.as_deref(),
            Some("Switch branch is a page of the quick window (menu = window)")
        );
        let evidence = more
            .submenu
            .iter()
            .find(|l| l.key.as_deref() == Some("E"))
            .unwrap();
        assert_eq!(evidence.enabled, Some(false));
        assert_eq!(
            evidence.reason.as_deref(),
            Some("Project evidence is a page of the quick window (menu = window)")
        );
    }

    #[test]
    fn busy_greys_out() {
        let ps = [info("p", Some(r"C:\p"), 1)];
        let m = build(
            &ps,
            None,
            &Busy {
                running: Some("Compare of p".into()),
                running_id: None,
                running_s: 7,
                manager: false,
                silent: false,
                stage: None,
                item: None,
                gui_missing: None,
                result: None,
            },
            true,
        );
        assert_eq!(m[0], Item::Note("Running: Compare of p · 7 s".into()));
        assert_eq!(enabled(&m, Command::Run(0, Action::Export)), Some(false));
        assert_eq!(enabled(&m, Command::Run(0, Action::OpenSync)), Some(true));
        let m = build(
            &ps,
            None,
            &Busy {
                manager: true,
                ..Busy::default()
            },
            true,
        );
        assert_eq!(enabled(&m, Command::Run(0, Action::Import)), Some(false));
        assert_eq!(enabled(&m, Command::Run(0, Action::Export)), Some(true));
        assert!(m.contains(&Item::Note(
            "SIMATIC Manager is busy (a dialog is open): no writing".into()
        )));
        // the Manager takes no messages (a run's COM call): said on the run's line, or alone
        let m = build(
            &ps,
            None,
            &Busy {
                running: Some("Compare of p".into()),
                running_id: None,
                running_s: 7,
                silent: true,
                ..Busy::default()
            },
            true,
        );
        assert_eq!(
            m[0],
            Item::Note("Running: Compare of p · 7 s · SIMATIC Manager not answering".into())
        );
        let m = build(
            &ps,
            None,
            &Busy {
                silent: true,
                ..Busy::default()
            },
            true,
        );
        assert_eq!(
            m[0],
            Item::Note("SIMATIC Manager not answering: wait or look at it".into())
        );
        let m = build(&[info("p", None, 0)], None, &Busy::default(), true);
        assert_eq!(
            m[1],
            Item::Note("The window title gave no project folder: no sync folder".into())
        );
    }
    #[test]
    fn classic_menu_has_compare_with_upload_and_greyed_rows_say_why() {
        let ps = [info("p", Some(r"C:\p"), 0)];
        let items = build(&ps, None, &Busy::default(), true);
        let line = wire(&items)
            .into_iter()
            .find(|l| l.key.as_deref() == Some("U"))
            .expect("U in the classic menu");
        assert_eq!(
            line.id.and_then(Command::from_id),
            Some(Command::CompareUpload(0))
        );
        assert_eq!(line.enabled, Some(true));
        assert_eq!(line.text, "&U  Compare with upload…");
        // greyed rows carry the reason in the Win32 menu, as the quick window shows it
        let busy = Busy {
            running: Some("Import of p".into()),
            running_s: 1,
            ..Busy::default()
        };
        let items = build(&ps, None, &busy, true);
        let lines = wire(&items);
        let u = lines
            .iter()
            .find(|l| l.key.as_deref() == Some("U"))
            .unwrap();
        assert_eq!(u.enabled, Some(false));
        assert_eq!(classic_text(u), "&U  Compare with upload… — wait: busy");
        // the project submenu keeps its own mnemonic, no double escape
        let other = lines
            .iter()
            .find(|l| l.kind == MenuKind::Submenu && l.text.contains("More"))
            .unwrap();
        assert_eq!(other.text, "&0  More");
    }

    #[test]
    fn tia_menu_rows_and_states() {
        assert_eq!(
            Command::from_id(Command::TiaExport.id()),
            Some(Command::TiaExport)
        );
        assert_eq!(
            Command::from_id(Command::TiaOpenSync.id()),
            Some(Command::TiaOpenSync)
        );
        let ready = TiaMenuState::Ready {
            project: "Demo".into(),
            project_path: r"C:\Proj\Demo\Demo.ap18".into(),
            sync_dir: r"C:\Proj\Demo-s7sync".into(),
            sync_exists: false,
            pid: 4242,
            note: None,
        };
        let lines = wire(&tia_menu(&ready, false));
        let keys: Vec<&str> = lines.iter().filter_map(|l| l.key.as_deref()).collect();
        assert_eq!(keys, vec!["1", "9", "N"]);
        assert_eq!(lines[2].enabled, Some(true));
        assert_eq!(lines[3].enabled, Some(false));
        assert_eq!(lines[4].enabled, Some(false));
        assert_eq!(
            lines[4].reason.as_deref(),
            Some("close the project in TIA first")
        );
        let busy_lines = wire(&tia_menu(&ready, true));
        assert_eq!(busy_lines[3].enabled, Some(false));
        let dis = TiaMenuState::Disabled {
            project: None,
            reason: "no project is open in TIA Portal".into(),
            pid: Some(42),
        };
        let dis_lines = wire(&tia_menu(&dis, false));
        assert_eq!(dis_lines[2].enabled, Some(false));
        assert_eq!(
            dis_lines[2].reason.as_deref(),
            Some("no project is open in TIA Portal")
        );
        assert_eq!(dis_lines[4].enabled, Some(true));

        let create_with_cpu = TiaMenuState::Create {
            pid: 42,
            build_dir: "/b".into(),
            block_count: 136,
            device: Some("6ES7 315-2EH14-0AB0/V3.2".into()),
            device_file: "/b/tia-device.txt".into(),
            target_dir: "/b-tia".into(),
            note: None,
        };
        let c_items = tia_menu(&create_with_cpu, false);
        assert!(c_items.iter().any(|it| matches!(
            it,
            Item::Entry {
                command: Command::TiaCreateStart,
                enabled: true,
                ..
            }
        )));
        let create_no_cpu = TiaMenuState::Create {
            pid: 42,
            build_dir: "/b".into(),
            block_count: 136,
            device: None,
            device_file: "/b/tia-device.txt".into(),
            target_dir: "/b-tia".into(),
            note: None,
        };
        let nc_items = tia_menu(&create_no_cpu, false);
        assert!(nc_items.iter().any(|it| matches!(
            it,
            Item::Entry {
                command: Command::TiaCreateStart,
                enabled: false,
                ..
            }
        )));
        assert!(nc_items.iter().any(|it| matches!(
            it,
            Item::Entry {
                command: Command::TiaCreateCopyDevicePath,
                enabled: true,
                ..
            }
        )));
        for cmd in [
            Command::TiaNewProject,
            Command::TiaCreateStart,
            Command::TiaCreateCopyDevicePath,
            Command::TiaCreateBack,
        ] {
            assert_eq!(Command::from_id(cmd.id()), Some(cmd));
        }
    }

    #[test]
    fn tia_cache_rules_and_summary_words() {
        let mut cache = TiaCache::default();
        assert!(cache.begin_query(100));
        assert!(!cache.begin_query(100), "duplicate in-flight suppressed");
        assert!(matches!(cache.current(100), TiaMenuState::Reading));

        let ready = |pid: u32, name: &str| TiaMenuState::Ready {
            project: name.into(),
            project_path: format!(r"C:\Tia\{name}\{name}.ap18"),
            sync_dir: format!(r"C:\Tia\{name}-s7sync"),
            sync_exists: false,
            pid,
            note: None,
        };

        // Switch active PID to 200 before 100 answers: late answer for 100 is NOT drawn
        assert!(cache.begin_query(200));
        assert!(!cache.apply_state(100, ready(100, "One"), Some(&[100, 200])));
        assert!(cache.apply_state(200, ready(200, "Two"), Some(&[100, 200])));
        assert!(matches!(
            cache.current(200),
            TiaMenuState::Ready { pid: 200, .. }
        ));

        // Closed TIA pid 100 is dropped when next process list omits it
        assert!(cache.apply_state(200, ready(200, "Two"), Some(&[200])));
        assert!(!cache.entries.contains_key(&100));

        // Missing s7tia.exe yields clear Disabled reason
        let dis = TiaMenuState::Disabled {
            project: None,
            reason: "s7tia.exe is missing".into(),
            pid: None,
        };
        assert!(cache.apply_state(200, dis, None));
        assert!(matches!(
            cache.current(200),
            TiaMenuState::Disabled { ref reason, .. } if reason == "s7tia.exe is missing"
        ));

        // The last result stays with its project, not with another one opened in the same TIA
        let mut same = TiaCache::default();
        same.begin_query(7);
        same.apply_state(7, ready(7, "One"), Some(&[7]));
        same.set_note(7, Some("130 added".into()));
        let noted = |cache: &TiaCache| match cache.current(7) {
            TiaMenuState::Ready { note, .. } => note,
            _ => None,
        };
        same.apply_state(7, ready(7, "One"), Some(&[7]));
        assert_eq!(noted(&same).as_deref(), Some("130 added"));
        same.apply_state(7, ready(7, "Two"), Some(&[7]));
        assert_eq!(noted(&same), None);

        // Asked without a pid: the only TIA found is kept under its own pid
        let mut only = TiaCache::default();
        assert!(only.begin_query(0));
        assert!(only.apply_state(0, ready(300, "Three"), Some(&[300])));
        assert_eq!(only.active_pid, Some(300));
        assert!(!only.entries.contains_key(&0));
        assert!(matches!(
            only.current(300),
            TiaMenuState::Ready { pid: 300, .. }
        ));

        // Concurrent sync guard for the same folder
        let d = std::path::Path::new(r"C:\Tia\Two-s7sync");
        assert!(cache.try_start_sync(d));
        assert!(!cache.try_start_sync(d));
        cache.finish_sync(d);
        assert!(cache.try_start_sync(d));
    }

    #[test]
    fn choose_scene_keeps_shown_on_refresh() {
        use crate::desktop::front::Front;
        // On show (shown == None): follow foreground
        assert_eq!(choose_scene(Front::Manager, None), SceneKind::Manager);
        assert_eq!(choose_scene(Front::Tia, None), SceneKind::Tia);
        assert_eq!(choose_scene(Front::Other, None), SceneKind::Manager);
        // On refresh (shown == Some): keep what is already shown even when our window is in front
        assert_eq!(
            choose_scene(Front::Ours, Some(SceneKind::Tia)),
            SceneKind::Tia
        );
        assert_eq!(
            choose_scene(Front::Manager, Some(SceneKind::Tia)),
            SceneKind::Tia
        );
        assert_eq!(
            choose_scene(Front::Tia, Some(SceneKind::Manager)),
            SceneKind::Manager
        );
    }

    #[test]
    fn apply_tia_done_releases_guard_on_all_outcomes() {
        let dir = std::path::Path::new(r"C:\Tia\Demo-s7sync");
        for note in [
            Some("3 added, 1 changed, 126 unchanged".into()),
            Some("not exported: TIA Portal refused the access".into()),
            Some("connection lost".into()),
            Some("TIA export panicked".into()),
            None,
        ] {
            let mut cache = TiaCache::default();
            cache.entries.insert(
                42,
                TiaMenuState::Ready {
                    project: "Demo".into(),
                    project_path: r"C:\Tia\Demo\Demo.ap18".into(),
                    sync_dir: dir.to_string_lossy().into_owned(),
                    sync_exists: false,
                    pid: 42,
                    note: None,
                },
            );
            assert!(cache.try_start_sync(dir));
            apply_tia_done(&mut cache, 42, Some(dir), note.clone());
            assert!(cache.sync_dir_running.is_none());
            assert!(matches!(
                cache.current(42),
                TiaMenuState::Ready { note: ref n, .. } if n == &note
            ));
        }
    }
}
