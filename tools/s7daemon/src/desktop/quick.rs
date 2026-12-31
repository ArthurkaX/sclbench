//! The quick window as data: one page per open project in the shape of cds-text-sync's quick
//! window (a header with the branch, the project and its sync folder, then rows with a key, a label
//! and a hint), drawn by a toolkit other than the Win32 menu. The rows are UX-SPEC's: fixed keys,
//! a row that cannot run now stays in its place with the reason as its hint. The commands and the
//! reasons are the Win32 menu's (`menu::unavailable`), so both menus grey the same rows. Rows 4
//! and 8 open pages of their own: the sync folder's branches and the settings; 9 starts
//! sclbench-gui on the project (`partner`).

use crate::config::{Config, Menu, command_line};
use crate::desktop::branches::{Branches, refusal};
use crate::desktop::evidence;
use crate::desktop::evidence::{AddLine, DocKept, IoKept, Kept, ResultLine};
use crate::desktop::menu::{
    Absence, Action, Busy, Command, Freshness, Item, Linked, ProjectInfo, RunResult, TiaMenuState,
    tia_menu, unavailable, upload_unavailable,
};
use crate::desktop::partner;
use crate::desktop::title::{ProjectRef, last_component};
use std::path::{Path, PathBuf};

/// The colour of the header's `changed:` line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Nothing changed since the last sync.
    InSync,
    /// Something changed on one side.
    Changed,
    /// Not known (never synced, no sync folder).
    Unknown,
}

/// A page a row opens in the window, in place of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sub {
    /// `0 More`: the sync folder, the selection, quit.
    More,
    /// `4 Switch branch`: the sync folder's local branches.
    Branches,
    /// `8 Settings`.
    Settings,
    /// `E Project evidence`: panel backups, IO lists, documents, an offline names source
    /// and the line for an agent.
    Evidence,
    /// `U Compare with upload…`: choosing the upload's S7 program when several fit.
    Upload,
}

/// What a row does when it is chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    /// Nothing (the branch on disk now, a row not built).
    Nothing,
    /// The Win32 menu's command, run by the tray.
    Run(Command),
    Open(Sub),
    /// This branch checked out on disk (the window does it and stays open).
    Checkout(String),
    /// `A Add HMI panel…`: the file dialog, then each file's add.
    AddPanels,
    /// `I Add IO list…`: the file dialog, then each list's import.
    AddIoList,
    /// `D Add documents…`: the file dialog, then each text's add.
    AddDocuments,
    /// `O Add offline project…`: the file dialog, then propose names from it.
    AddOffline,
    /// `C Copy the line for an agent`.
    CopyAgent,
    /// `N Create .sclb for this project`: ask, then import and link it.
    CreateSclb,
    /// One row of the upload-program chooser: the index into its list.
    UploadProgram(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub key: char,
    pub label: String,
    /// What the row does in a few words; the reason instead while it cannot run.
    pub hint: String,
    pub act: Act,
    /// Why it cannot run now.
    pub unavailable: Option<String>,
    /// The branch on disk now, marked in the list.
    pub current: bool,
}

impl Row {
    pub fn enabled(&self) -> bool {
        self.unavailable.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// The project's name, `(online)` after it when the Manager says so.
    pub project: String,
    pub online: bool,
    /// The sync folder's branch, `—` when there is none.
    pub branch: String,
    /// The line under the title: the sync folder, or why there is none.
    pub place: String,
    /// `changed: disk 2` and its tone; only what the daemon knows now.
    pub changed: String,
    pub tone: Tone,
    /// `sclbench: plant.sclb · edits 3 · built 14:02` after it, for a folder linked to a `.sclb`;
    /// empty else.
    pub sclbench: String,
    /// Edits wait in the queue: the tail is a warning (`sclbench: 2 edits not recorded`).
    pub sclbench_pending: bool,
    /// What is selected in the Manager, or what keeps it from writing.
    pub note: Option<String>,
    /// The text report of the last failed run, when a click on `note` opens it.
    pub report: Option<String>,
    pub rows: Vec<Row>,
    /// The rows of `0 More`.
    pub more: Vec<Row>,
    /// The project's place in the list the commands' indices point into.
    pub index: usize,
    /// What the page was made of, to make it again after a branch switch.
    pub info: ProjectInfo,
    pub busy: Busy,
    /// No project: the page says why (`branch` and `place`), with Settings and Quit only.
    pub absent: bool,
}

fn row(key: char, label: &str, hint: String) -> Row {
    Row {
        key,
        label: label.into(),
        hint,
        act: Act::Nothing,
        unavailable: None,
        current: false,
    }
}

/// A row that cannot run now: the reason is its hint.
fn greyed(mut r: Row, reason: Option<String>) -> Row {
    if let Some(why) = &reason {
        r.hint.clone_from(why);
    }
    r.unavailable = reason;
    r
}

/// A row running `action` on project `i`: greyed with its reason as the Win32 menu greys it.
fn action_row(
    i: usize,
    key: char,
    label: &str,
    hint: String,
    action: Action,
    info: &ProjectInfo,
    busy: &Busy,
) -> Row {
    greyed(
        Row {
            act: Act::Run(Command::Run(i, action)),
            ..row(key, label, hint)
        },
        unavailable(action, info, busy),
    )
}

/// `U Compare with upload…`: the remembered upload's folder name in the hint, else how to
/// choose one; greyed like the menu's other rows.
fn upload_row(i: usize, info: &ProjectInfo, busy: &Busy) -> Row {
    let hint = match info.upload.as_deref() {
        Some(upload) => {
            crate::desktop::online_diff::upload_label(&crate::util::folder_name(Path::new(upload)))
        }
        None => "pick the upload project (.s7p)".into(),
    };
    greyed(
        Row {
            act: Act::Run(Command::CompareUpload(i)),
            ..row('U', "Compare with upload…", hint)
        },
        upload_unavailable(info, busy),
    )
}

/// 4 on the menu: the branch on disk now; greyed where there is no git folder, or while a run
/// reads the disk.
fn branch_row(info: &ProjectInfo, busy: &Busy) -> Row {
    greyed(
        Row {
            act: Act::Open(Sub::Branches),
            ..row('4', "Switch branch", format!("on {}", info.branch))
        },
        crate::desktop::menu::branch_unavailable(info, busy),
    )
}

fn changed(info: &ProjectInfo) -> (String, Tone) {
    let (text, tone) = if info.sync.is_none() {
        return (String::new(), Tone::Unknown);
    } else if info.freshness == Freshness::Unread {
        return ("checking…".into(), Tone::Unknown);
    } else if !info.synced {
        ("not synced yet".to_string(), Tone::Unknown)
    } else if info.changed == 0 {
        // the only side the daemon reads without STEP 7: source, block and CPU are left out
        ("in sync: disk".into(), Tone::InSync)
    } else {
        (format!("changed: disk {}", info.changed), Tone::Changed)
    };
    match info.freshness {
        // the state read last while it is read again: the window is filled in place after it
        Freshness::Stale => (format!("{text} · checking"), tone),
        _ => (text, tone),
    }
}

fn selection_list(info: &ProjectInfo) -> Option<String> {
    let c = info.context.as_ref().filter(|c| c.has_items())?;
    Some(c.items_label(3))
}

fn page_result<'a>(info: &ProjectInfo, busy: &'a Busy) -> Option<&'a RunResult> {
    busy.result
        .as_ref()
        .filter(|r| r.project.as_deref().is_none_or(|k| k == info.project.key()))
}

fn page_note(info: &ProjectInfo, busy: &Busy) -> (Option<String>, Option<String>) {
    if busy.manager {
        (
            Some("SIMATIC Manager shows a dialog: no writing".into()),
            None,
        )
    } else if let Some(line) = busy.running_line() {
        (Some(line), None)
    } else if let Some(result) = page_result(info, busy) {
        let open = (!result.ok).then(|| result.open.clone()).flatten();
        (Some(result.line()), open)
    } else if let Some(note) = busy.silent_note() {
        (Some(note), None)
    } else {
        (
            info.context
                .as_ref()
                .map(|c| format!("selected: {}", c.describe())),
            None,
        )
    }
}

fn import_hint(info: &ProjectInfo, linked: Option<&Linked>) -> String {
    match linked.and_then(|l| l.kept_hint()) {
        Some(kept) if info.changed > 0 => format!("{} changed on disk · {kept}", info.changed),
        _ => format!("{} changed on disk", info.changed),
    }
}

fn primary_rows(i: usize, info: &ProjectInfo, busy: &Busy, import_hint: String) -> Vec<Row> {
    vec![
        action_row(
            i,
            '1',
            "Disk → STEP 7",
            import_hint,
            Action::Import,
            info,
            busy,
        ),
        action_row(
            i,
            '2',
            "STEP 7 → Disk",
            "blocks, sources, symbols".into(),
            Action::Export,
            info,
            busy,
        ),
        action_row(
            i,
            '3',
            "Compare",
            "disk · STEP 7 · last sync".into(),
            Action::Compare,
            info,
            busy,
        ),
    ]
}

fn secondary_rows(i: usize, info: &ProjectInfo, busy: &Busy) -> Vec<Row> {
    vec![
        action_row(
            i,
            '5',
            "Commit",
            "the files on disk, not STEP 7".into(),
            Action::Commit,
            info,
            busy,
        ),
        action_row(
            i,
            '6',
            "Compare with CPU",
            "CPU blocks against the project".into(),
            Action::OnlineCompare,
            info,
            busy,
        ),
        upload_row(i, info, busy),
        action_row(
            i,
            '9',
            "Open in sclbench",
            partner::row_hint(info),
            Action::OpenSclbench,
            info,
            busy,
        ),
        Row {
            act: Act::Open(Sub::More),
            ..row('0', "More", "branch, git, settings, evidence".into())
        },
    ]
}

fn more_rows(i: usize, info: &ProjectInfo, busy: &Busy, linked: Option<&Linked>) -> Vec<Row> {
    let mut more = vec![
        branch_row(info, busy),
        action_row(
            i,
            '7',
            "Open in git program",
            "history, merging branches".into(),
            Action::OpenGit,
            info,
            busy,
        ),
        Row {
            act: Act::Open(Sub::Settings),
            ..row('8', "Settings", "key, programs, s7daemon.ini".into())
        },
        Row {
            act: Act::Open(Sub::Evidence),
            ..row(
                'E',
                "Project evidence",
                "panels kept · line for an agent".into(),
            )
        },
        action_row(
            i,
            'O',
            "Open sync folder",
            "in Explorer".into(),
            Action::OpenSync,
            info,
            busy,
        ),
    ];
    if let Some(list) = selection_list(info) {
        more.push(action_row(
            i,
            'S',
            "STEP 7 → Disk, only the selected",
            list,
            Action::ExportSelection,
            info,
            busy,
        ));
    }
    if let Some(l) = linked.filter(|l| l.pending > 0) {
        let s = if l.pending == 1 { "" } else { "s" };
        more.push(action_row(
            i,
            'R',
            "Record edits in sclbench",
            format!("{} edit{s} not recorded in {}", l.pending, l.sclb),
            Action::RecordEdits,
            info,
            busy,
        ));
    }
    more.push(Row {
        act: Act::Run(Command::Quit),
        ..row('Q', "Quit s7daemon", "the tray icon goes too".into())
    });
    more
}

/// The page of project `i` of the menu's list.
pub fn page(i: usize, info: &ProjectInfo, busy: &Busy) -> Page {
    let (changed, tone) = changed(info);
    let (note, report) = page_note(info, busy);
    let linked = info.sclbench.as_ref();
    let hint = import_hint(info, linked);
    let mut rows = primary_rows(i, info, busy, hint);
    rows.extend(secondary_rows(i, info, busy));
    let more = more_rows(i, info, busy, linked);
    Page {
        project: info.project.name.clone(),
        online: info.project.online,
        branch: if info.branch.is_empty() {
            "—".into()
        } else {
            info.branch.clone()
        },
        place: info
            .sync
            .clone()
            .unwrap_or_else(|| "the window title gave no project folder: no sync folder".into()),
        changed,
        tone,
        sclbench: linked.map(|l| l.line()).unwrap_or_default(),
        sclbench_pending: linked.is_some_and(|l| l.pending > 0),
        note,
        report,
        rows,
        more,
        index: i,
        info: info.clone(),
        busy: busy.clone(),
        absent: false,
    }
}

/// The page without a project: why, then 8 Settings and Q Quit, so the window is never empty
/// and s7daemon can always be ended from it.
fn absent_page(why: Absence, busy: &Busy) -> Page {
    let rows = vec![
        Row {
            act: Act::Open(Sub::Settings),
            ..row('8', "Settings", "key, programs, s7daemon.ini".into())
        },
        Row {
            act: Act::Run(Command::Quit),
            ..row('Q', "Quit s7daemon", "the tray icon goes too".into())
        },
    ];
    Page {
        project: String::new(),
        online: false,
        branch: why.text().into(),
        place: why.hint().into(),
        changed: String::new(),
        tone: Tone::Unknown,
        sclbench: String::new(),
        sclbench_pending: false,
        // a run goes on without the Manager too (a sync it started): its line follows it here
        note: busy.running_line(),
        report: None,
        rows,
        more: Vec::new(),
        index: 0,
        info: ProjectInfo {
            project: ProjectRef {
                name: String::new(),
                path: None,
                online: false,
            },
            sync: None,
            status: String::new(),
            branch: String::new(),
            changed: 0,
            synced: false,
            context: None,
            freshness: Freshness::Current,
            sclb: None,
            sclbench: None,
            build: None,
            upload: None,
        },
        busy: busy.clone(),
        absent: true,
    }
}

/// One page per open project, and the one to show first: the Manager's active project. Without
/// a project, one page saying why (`manager_open`: a SIMATIC Manager runs).
pub fn pages(
    projects: &[ProjectInfo],
    active: Option<usize>,
    busy: &Busy,
    manager_open: bool,
) -> (Vec<Page>, usize) {
    if projects.is_empty() {
        return (vec![absent_page(Absence::of(manager_open), busy)], 0);
    }
    let pages = projects
        .iter()
        .enumerate()
        .map(|(i, p)| page(i, p, busy))
        .collect();
    let first = active.filter(|&a| a < projects.len()).unwrap_or(0);
    (pages, first)
}

/// The most branches the page lists: one per digit.
const MAX_BRANCHES: usize = 9;

/// The line over the rows of a page other than the menu; `warn` in the warning's colour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    pub warn: bool,
}

impl Note {
    pub fn info(text: impl Into<String>) -> Note {
        Note {
            text: text.into(),
            warn: false,
        }
    }
    pub fn warn(text: impl Into<String>) -> Note {
        Note {
            text: text.into(),
            warn: true,
        }
    }
}

/// The page of 4: the local branches, the most recently committed first, the one on disk marked;
/// each a checkout on disk, refused while the disk holds uncommitted changes. Its note says why
/// rows are greyed, or that some branches are left out.
pub fn branch_rows(b: &Branches, busy: &Busy) -> (Vec<Row>, Option<Note>) {
    let wait = busy.running.as_ref().map(|_| "wait: busy".to_string());
    let dirty = (!b.uncommitted.is_empty()).then(|| refusal(b.uncommitted.len()));
    let rows = b
        .names
        .iter()
        .take(MAX_BRANCHES)
        .zip('1'..='9')
        .map(|(name, key)| {
            if b.current.as_ref() == Some(name) {
                return Row {
                    current: true,
                    ..greyed(row(key, name, String::new()), Some("on disk now".into()))
                };
            }
            greyed(
                Row {
                    act: Act::Checkout(name.clone()),
                    ..row(key, name, "switch the disk".into())
                },
                wait.clone().or_else(|| dirty.clone()),
            )
        })
        .collect();
    let note = if let Some(d) = dirty {
        Some(Note::warn(format!(
            "{d} on the menu ({})",
            b.uncommitted
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        )))
    } else if b.current.is_none() {
        Some(Note::warn("HEAD is detached: pick a branch"))
    } else if b.names.len() > MAX_BRANCHES {
        Some(Note::info(format!(
            "{} more: 7 opens the git program",
            b.names.len() - MAX_BRANCHES
        )))
    } else {
        None
    };
    (rows, note)
}

/// What the settings page shows: the settings the tray runs with, from `s7daemon.ini`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The path of `s7daemon.ini`.
    pub ini: String,
    pub config: Config,
    /// Why the hotkey does not work (taken, not understood), when it does not.
    pub hotkey_problem: Option<String>,
    /// What 8 Reload said, in the model right after it only: the window shows it over the rows.
    pub reloaded: Option<String>,
    /// sclbench.exe for the evidence page (`sclbench =` or beside s7daemon.exe), or why not.
    pub sclbench: Result<PathBuf, String>,
}

/// The line over the settings' rows: what 8 Reload said right after it (a warning when the hotkey
/// does not work), else where the file is.
pub fn settings_note(s: &Settings) -> Note {
    match &s.reloaded {
        Some(said) if s.hotkey_problem.is_some() => Note::warn(format!("read again: {said}")),
        Some(said) => Note::info(format!("read again: {said}")),
        None => Note::info(format!(
            "{} · Enter opens it in Notepad · 8 reads it again",
            s.ini
        )),
    }
}

/// A program's file name from a command line template, for a hint.
fn program_name(template: &str) -> Option<String> {
    let parts = command_line(template, &[]);
    let program = parts.first()?;
    Some(
        program
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(program)
            .to_string(),
    )
}

/// The page of 8: each setting with its value; a value row opens `s7daemon.ini` as its last two
/// rows do (an edit there, then Reload). Editing in the window is cds-text-sync's; here the file
/// is the one place a setting lives.
pub fn settings_rows(s: &Settings) -> Vec<Row> {
    let c = &s.config;
    let open = |key: char, label: &str, hint: String| Row {
        act: Act::Run(Command::OpenSettings),
        ..row(key, label, hint)
    };
    let hotkey = match &s.hotkey_problem {
        Some(p) => format!("{} · {p}", c.hotkey),
        None => c.hotkey.clone(),
    };
    vec![
        open('1', "Quick window key", hotkey),
        open(
            '2',
            "Compare program (3)",
            program_name(&c.diff).unwrap_or_else(|| "git diff in Notepad".into()),
        ),
        open(
            '3',
            "Git program (7)",
            program_name(&c.git_program).unwrap_or_else(|| "Explorer".into()),
        ),
        open(
            '4',
            "git",
            if c.git.is_empty() {
                "git on PATH".into()
            } else {
                c.git.clone()
            },
        ),
        open(
            '5',
            "STEP 7 through",
            match c.helper {
                crate::config::HelperKind::Rust => "s7com32.exe, else s7read32/s7write32".into(),
                crate::config::HelperKind::C => "s7read32.exe and s7write32.exe".into(),
            },
        ),
        open(
            '6',
            "Menu",
            match c.menu {
                Menu::Window => "quick window".into(),
                Menu::Classic => "Win32 menu, at the next start".into(),
            },
        ),
        open(
            'T',
            "Ignore time stamps",
            if c.ignore_time {
                "on".into()
            } else {
                "off".into()
            },
        ),
        open(
            'L',
            "Ignore label names",
            if c.ignore_label_names {
                "on".into()
            } else {
                "off".into()
            },
        ),
        open(
            'C',
            "Ignore comments",
            if c.ignore_comments {
                "on".into()
            } else {
                "off".into()
            },
        ),
        open('7', "Open s7daemon.ini", "in Notepad".into()),
        Row {
            act: Act::Run(Command::ReloadSettings),
            ..row(
                '8',
                "Reload s7daemon.ini",
                "read again, the key with it".into(),
            )
        },
    ]
}

/// What the evidence page asks of row N: create the `.sclb` from the project folder, or link
/// the existing one after checking that it holds this project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirm {
    Create { path: String, project: String },
    Link { path: String },
}

impl Confirm {
    /// What the page says before it asks (Enter / Esc).
    pub fn text(&self) -> String {
        match self {
            Confirm::Create { path, .. } => format!(
                "Create {path}?\n\
                 It keeps the project's originals; from then on blocks changed through s7daemon are kept in it as edits too.\n\
                 Enter: create · Esc: cancel"
            ),
            Confirm::Link { path } => format!(
                "{path} exists and holds this project: link it?\n\
                 It keeps the project's originals; from then on blocks changed through s7daemon are kept in it as edits too.\n\
                 Enter: link · Esc: cancel"
            ),
        }
    }
}

/// The evidence page's state: the kept panels, the results of the last add, what N asked, and
/// what is running now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EvidenceState {
    pub sclb: Option<String>,
    pub panels: Vec<Kept>,
    pub io_lists: Vec<IoKept>,
    pub documents: Vec<DocKept>,
    /// The evidence lists were read (or there is no `.sclb` to read).
    pub loaded: bool,
    pub loading: bool,
    pub load_error: Option<String>,
    /// One line per file of the last panel add, kept on the page.
    pub results: Vec<AddLine>,
    /// The result lines of the last IO list, document or offline-project operation.
    pub extra_results: Vec<ResultLine>,
    /// Say once, after a panel add, that the whole panel file or `.hmi` project database is kept.
    pub notice: bool,
    pub export_error: Option<String>,
    /// What row N said: linked, or why not.
    pub said: Option<String>,
    /// An evidence operation is running (`adding 2 panels`, `creating the .sclb`).
    pub busy: Option<String>,
    pub confirm: Option<Confirm>,
}

impl EvidenceState {
    pub fn new(sclb: Option<String>) -> EvidenceState {
        EvidenceState {
            loading: sclb.is_some(),
            loaded: sclb.is_none(),
            sclb,
            ..EvidenceState::default()
        }
    }

    /// The page's first line: what is kept and the linked `.sclb` by name.
    pub fn header_line(&self) -> String {
        let Some(sclb) = &self.sclb else {
            return "nothing yet · no .sclb linked".into();
        };
        let name = evidence::sclb_name(sclb);
        if let Some(err) = &self.load_error {
            return format!("evidence not read: {err} · {name}");
        }
        if !self.loaded {
            return format!("checking evidence… · {name}");
        }
        let mut parts = Vec::new();
        if !self.panels.is_empty() {
            parts.push(match self.panels.len() {
                1 => "1 HMI panel".to_string(),
                n => format!("{n} HMI panels"),
            });
        }
        if !self.io_lists.is_empty() {
            parts.push(match self.io_lists.len() {
                1 => "1 IO list".to_string(),
                n => format!("{n} IO lists"),
            });
        }
        if !self.documents.is_empty() {
            parts.push(match self.documents.len() {
                1 => "1 document".to_string(),
                n => format!("{n} documents"),
            });
        }
        if parts.is_empty() {
            parts.push("nothing yet".to_string());
        }
        format!("{} · {name}", parts.join(" · "))
    }

    /// The lines under the first one: the panels kept (name, device, date), the IO lists
    /// (name, bytes, date), the documents (name, encoding, lines, bytes), the add results of
    /// panels and of the other evidence operations, the notice, a failed export and what N
    /// said, in that order. At most eight of each kind are shown; a warning is shown before a
    /// plain line when results are cut, so a refusal never hides behind a success. A load
    /// error is already the first line.
    pub fn lines(&self) -> Vec<(String, bool)> {
        const MAX: usize = 8;
        let mut out = Vec::new();
        for p in self.panels.iter().take(MAX) {
            out.push((p.text(), false));
        }
        if self.panels.len() > MAX {
            out.push((format!("and {} more", self.panels.len() - MAX), false));
        }
        for io in self.io_lists.iter().take(MAX) {
            out.push((io.text(), false));
        }
        if self.io_lists.len() > MAX {
            out.push((format!("and {} more", self.io_lists.len() - MAX), false));
        }
        for d in self.documents.iter().take(MAX) {
            out.push((d.text(), false));
        }
        if self.documents.len() > MAX {
            out.push((format!("and {} more", self.documents.len() - MAX), false));
        }
        let refused: Vec<usize> = self
            .results
            .iter()
            .enumerate()
            .filter_map(|(i, l)| matches!(l, AddLine::Refused { .. }).then_some(i))
            .collect();
        let kept: Vec<usize> = self
            .results
            .iter()
            .enumerate()
            .filter_map(|(i, l)| matches!(l, AddLine::Kept { .. }).then_some(i))
            .collect();
        let mut shown: Vec<usize> = refused.iter().chain(&kept).take(MAX).copied().collect();
        shown.sort_unstable();
        for i in shown {
            let line = &self.results[i];
            out.push((line.text(), matches!(line, AddLine::Refused { .. })));
        }
        if self.results.len() > MAX {
            out.push((format!("and {} more", self.results.len() - MAX), false));
        }
        let warns: Vec<usize> = self
            .extra_results
            .iter()
            .enumerate()
            .filter_map(|(i, l)| l.warn.then_some(i))
            .collect();
        let plain: Vec<usize> = self
            .extra_results
            .iter()
            .enumerate()
            .filter_map(|(i, l)| (!l.warn).then_some(i))
            .collect();
        let mut shown: Vec<usize> = warns.iter().chain(&plain).take(MAX).copied().collect();
        shown.sort_unstable();
        for i in shown {
            let line = &self.extra_results[i];
            out.push((line.text.clone(), line.warn));
        }
        if self.extra_results.len() > MAX {
            out.push((
                format!("and {} more", self.extra_results.len() - MAX),
                false,
            ));
        }
        if self.notice {
            out.push((evidence::PAGE_NOTICE.to_string(), false));
        }
        if let Some(e) = &self.export_error {
            out.push((format!("export failed: {e}"), true));
        }
        if let Some(s) = &self.said {
            out.push((s.clone(), false));
        }
        if let Some(c) = &self.confirm {
            for line in c.text().lines() {
                out.push((line.to_string(), true));
            }
        }
        if let Some(b) = &self.busy {
            out.push((format!("{b}…"), false));
        }
        out
    }
}

fn wait_reason(busy: &Busy, ev: &EvidenceState) -> Option<String> {
    if busy.running.is_some() {
        return Some("wait: busy".into());
    }
    ev.busy.as_ref().map(|_| "wait: busy".to_string())
}

/// The rows of the evidence page: A, I, D, O, C and (without a `.sclb`) N; the reasons are the
/// same for every window that shows them.
pub fn evidence_rows(
    info: &ProjectInfo,
    busy: &Busy,
    ev: &EvidenceState,
    tool: Result<&Path, &str>,
) -> Vec<Row> {
    let no_sclb = ev.sclb.is_none().then(|| "no .sclb linked".to_string());
    let tool_err = tool.err().map(str::to_string);
    let wait = wait_reason(busy, ev);
    let add_reason = no_sclb
        .clone()
        .or_else(|| tool_err.clone())
        .or_else(|| wait.clone());
    let copy_reason = no_sclb.clone();
    let mut rows = vec![
        greyed(
            Row {
                act: Act::AddPanels,
                ..row(
                    'A',
                    "Add HMI panel…",
                    "backup .psb, .fwx or project .hmi".into(),
                )
            },
            add_reason.clone(),
        ),
        greyed(
            Row {
                act: Act::AddIoList,
                ..row('I', "Add IO list…", "xlsx template or symbol table".into())
            },
            add_reason.clone(),
        ),
        greyed(
            Row {
                act: Act::AddDocuments,
                ..row(
                    'D',
                    "Add documents…",
                    "text files: manuals, descriptions".into(),
                )
            },
            add_reason.clone(),
        ),
        greyed(
            Row {
                act: Act::AddOffline,
                ..row(
                    'O',
                    "Add offline project…",
                    "pick a .sclb or a project .s7p".into(),
                )
            },
            add_reason,
        ),
        greyed(
            Row {
                act: Act::CopyAgent,
                ..row(
                    'C',
                    "Copy the line for an agent",
                    match &ev.sclb {
                        Some(sclb) => format!("for {}", evidence::sclb_name(sclb)),
                        None => "the .sclb, export folder, commands".into(),
                    },
                )
            },
            copy_reason,
        ),
    ];
    if ev.sclb.is_none() {
        let create_reason = if info.sync.is_none() || info.branch.is_empty() {
            Some("2 creates it".to_string())
        } else if info.project.path.is_none() {
            Some("the window title gave no project folder".to_string())
        } else {
            tool_err
                .clone()
                .or_else(|| wait.clone())
                .or_else(|| {
                    busy.manager
                        .then(|| "SIMATIC Manager shows a dialog".to_string())
                })
                .or_else(|| {
                    busy.silent
                        .then(|| "SIMATIC Manager not answering".to_string())
                })
        };
        let hint = info
            .project
            .path
            .as_deref()
            .and_then(evidence::new_sclb_path)
            .map(|path| format!("import into {}", last_component(&path)))
            .unwrap_or_else(|| "make the project's .sclb".into());
        rows.push(greyed(
            Row {
                act: Act::CreateSclb,
                ..row('N', "Create .sclb for this project", hint)
            },
            create_reason,
        ));
    }
    rows
}

/// The TIA Portal quick-window page, built strictly from `menu::tia_menu` so the Win32 menu,
/// `menu --for tia`, and the gpui quick window share one `Item` tree.
pub fn tia_pages(state: &TiaMenuState, busy: &Busy) -> (Vec<Page>, usize) {
    let running = busy.running.is_some();
    let items = tia_menu(state, running);
    let mut rows = Vec::new();
    for item in &items {
        if let Item::Entry {
            text,
            command,
            enabled,
            reason,
            ..
        } = item
        {
            let key = crate::desktop::menu::accelerator(text)
                .and_then(|k| k.chars().next())
                .unwrap_or(' ');
            let label = text
                .split_once("  ")
                .map(|(_, rest)| rest)
                .unwrap_or(text.as_str());
            rows.push(Row {
                key,
                label: label.to_string(),
                hint: if *enabled {
                    String::new()
                } else {
                    reason.clone().unwrap_or_default()
                },
                act: Act::Run(*command),
                unavailable: (!*enabled).then(|| reason.clone().unwrap_or_default()),
                current: false,
            });
        }
    }
    let (project, branch, place, changed, tone, note, absent) = match state {
        TiaMenuState::Reading => (
            "TIA Portal".into(),
            "TIA Portal".into(),
            "reading...".into(),
            String::new(),
            Tone::Unknown,
            None,
            true,
        ),
        TiaMenuState::Disabled {
            project, reason, ..
        } => {
            let title = match project.as_deref().filter(|s| !s.is_empty()) {
                Some(p) => format!("{p} · TIA Portal"),
                None => "TIA Portal".into(),
            };
            (
                title.clone(),
                title,
                reason.clone(),
                String::new(),
                Tone::Unknown,
                None,
                true,
            )
        }
        TiaMenuState::Create {
            build_dir,
            block_count,
            device,
            target_dir,
            note,
            ..
        } => {
            let cpu = device
                .as_deref()
                .unwrap_or("no CPU known: put it into tia-device.txt");
            (
                "New project from a sclbench build".into(),
                format!("CPU: {cpu}"),
                format!("place: {target_dir}"),
                format!("{block_count} blocks from {build_dir}"),
                if device.is_some() {
                    Tone::InSync
                } else {
                    Tone::Unknown
                },
                note.clone(),
                true,
            )
        }
        TiaMenuState::Ready {
            project,
            sync_dir,
            sync_exists,
            note,
            ..
        } => {
            let title = format!("{project} · TIA Portal");
            (
                title.clone(),
                title,
                sync_dir.clone(),
                if *sync_exists {
                    "sync folder ready".into()
                } else {
                    "not synced yet".into()
                },
                if *sync_exists {
                    Tone::InSync
                } else {
                    Tone::Unknown
                },
                note.clone(),
                // Use `page.rows` directly in Popup/Nav instead of regenerating STEP 7 Manager rows.
                true,
            )
        }
    };
    let page = Page {
        project,
        online: false,
        branch,
        place,
        changed,
        tone,
        sclbench: String::new(),
        sclbench_pending: false,
        // while a run goes its progress, not the last run's result
        note: busy.running_line().or(note),
        report: None,
        rows,
        more: Vec::new(),
        index: 0,
        info: ProjectInfo {
            project: ProjectRef {
                name: "TIA Portal".into(),
                path: None,
                online: false,
            },
            sync: None,
            status: String::new(),
            branch: String::new(),
            changed: 0,
            synced: false,
            context: None,
            freshness: Freshness::Current,
            sclb: None,
            build: None,
            sclbench: None,
            upload: None,
        },
        busy: busy.clone(),
        absent,
    };
    (vec![page], 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::menu::RunResult;
    use crate::desktop::selection::{Context, ProgramRef};
    use crate::desktop::title::ProjectRef;
    use crate::progress::{Phase, Stage};

    fn info(changed: usize, synced: bool) -> ProjectInfo {
        ProjectInfo {
            project: ProjectRef {
                name: "plant".into(),
                path: Some(r"C:\p\plant".into()),
                online: false,
            },
            sync: Some(r"C:\p\plant-s7sync".into()),
            status: "main".into(),
            branch: "main".into(),
            changed,
            synced,
            context: None,
            freshness: Freshness::Current,
            sclb: None,
            sclbench: None,
            build: None,
            upload: None,
        }
    }

    fn keyed(rows: &[Row], key: char) -> &Row {
        rows.iter().find(|r| r.key == key).expect("row")
    }

    #[test]
    fn fixed_keys_and_reasons() {
        let p = page(0, &info(0, true), &Busy::default());
        let keys: String = p.rows.iter().map(|r| r.key).collect();
        assert_eq!(keys, "12356U90");
        let one = keyed(&p.rows, '1');
        assert_eq!(one.unavailable.as_deref(), Some("nothing changed on disk"));
        assert_eq!(one.hint, "nothing changed on disk");
        assert_eq!(one.act, Act::Run(Command::Run(0, Action::Import)));
        assert!(keyed(&p.rows, '2').enabled());
        let six = keyed(&p.rows, '6');
        assert_eq!(six.act, Act::Run(Command::Run(0, Action::OnlineCompare)));
        assert!(six.enabled());
        let u = keyed(&p.rows, 'U');
        assert_eq!(u.act, Act::Run(Command::CompareUpload(0)));
        assert!(u.enabled());
        assert_eq!(u.hint, "pick the upload project (.s7p)");
        assert_eq!(keyed(&p.rows, '0').act, Act::Open(Sub::More));
        assert_eq!(
            (p.changed.as_str(), p.tone),
            ("in sync: disk", Tone::InSync)
        );
        // 4, 7, 8 and E live in More, with their same digits
        let more: String = p.more.iter().map(|r| r.key).collect();
        assert_eq!(more, "478EOQ");
        let four = keyed(&p.more, '4');
        assert_eq!(
            (four.act.clone(), four.hint.as_str()),
            (Act::Open(Sub::Branches), "on main")
        );
        assert!(four.enabled());
        assert_eq!(
            keyed(&p.more, '7').act,
            Act::Run(Command::Run(0, Action::OpenGit))
        );
        assert_eq!(keyed(&p.more, '8').act, Act::Open(Sub::Settings));
        assert_eq!(keyed(&p.more, 'E').act, Act::Open(Sub::Evidence));
        assert_eq!(
            keyed(&p.more, 'O').act,
            Act::Run(Command::Run(0, Action::OpenSync))
        );
        assert_eq!(keyed(&p.more, 'Q').act, Act::Run(Command::Quit));
    }

    #[test]
    fn upload_row_shows_the_remembered_folder_and_waits() {
        let mut i = info(0, true);
        i.upload = Some(r"D:\S7\upl_PLC1".into());
        let p = page(0, &i, &Busy::default());
        let u = keyed(&p.rows, 'U');
        assert_eq!(u.act, Act::Run(Command::CompareUpload(0)));
        assert!(u.enabled());
        assert_eq!(u.hint, "upload upl_PLC1");
        let mut no_sync = info(0, true);
        no_sync.sync = None;
        let p = page(0, &no_sync, &Busy::default());
        let u = keyed(&p.rows, 'U');
        assert!(!u.enabled());
        assert_eq!(u.unavailable.as_deref(), Some("no sync folder"));
        let busy = Busy {
            running: Some("Compare of plant".into()),
            ..Busy::default()
        };
        let p = page(0, &i, &busy);
        let u = keyed(&p.rows, 'U');
        assert!(!u.enabled());
        assert_eq!(u.unavailable.as_deref(), Some("wait: busy"));
    }

    #[test]
    fn busy_and_selection() {
        let mut i = info(2, true);
        i.context = Some(Context {
            program: Some(ProgramRef {
                name: "S7 Program".into(),
                parent: "CPU314".into(),
            }),
            folder: Some("Blocks".into()),
            blocks: vec!["FC1".into(), "FB2".into()],
            sources: vec![],
            symbols: false,
        });
        let p = page(3, &i, &Busy::default());
        assert_eq!(
            p.note.as_deref(),
            Some("selected: S7 Program / Blocks: FC1, FB2")
        );
        let busy = Busy {
            running: Some("Compare of plant".into()),
            running_id: None,
            running_s: 12,
            manager: false,
            silent: false,
            stage: Some(Stage {
                phase: Phase::Generate,
                done: Some(120),
                total: Some(446),
            }),
            item: None,
            gui_missing: None,
            result: None,
        };
        let p = page(3, &i, &busy);
        assert_eq!(p.changed, "changed: disk 2");
        // a run in progress takes the selection's line: the rows wait, the header says for what
        assert_eq!(
            p.note.as_deref(),
            Some("running: Compare of plant · Reading blocks from STEP 7 · 120 of 446 · 12 s")
        );
        for k in ['1', '2', '3', '5'] {
            assert_eq!(keyed(&p.rows, k).hint, "wait: busy", "{k}");
        }
        assert!(keyed(&p.more, '7').enabled());
        // the Manager busy in the run's COM call: the window opens all the same and says so
        let silent = Busy {
            silent: true,
            ..busy.clone()
        };
        assert_eq!(
            page(3, &i, &silent).note.as_deref(),
            Some(
                "running: Compare of plant · Reading blocks from STEP 7 · 120 of 446 · 12 s · SIMATIC Manager not answering"
            )
        );
        let s = keyed(&p.more, 'S');
        assert_eq!(s.act, Act::Run(Command::Run(3, Action::ExportSelection)));
        assert_eq!(keyed(&p.more, '4').hint, "wait: busy");
        assert!(!s.enabled());
        let p = page(
            0,
            &info(1, true),
            &Busy {
                manager: true,
                ..Busy::default()
            },
        );
        assert_eq!(
            keyed(&p.rows, '1').unavailable.as_deref(),
            Some("SIMATIC Manager shows a dialog")
        );
        assert!(keyed(&p.rows, '2').enabled());
    }

    #[test]
    fn a_state_being_read() {
        let mut i = info(2, true);
        i.freshness = Freshness::Stale;
        let p = page(0, &i, &Busy::default());
        assert_eq!(
            (p.changed.as_str(), p.tone),
            ("changed: disk 2 · checking", Tone::Changed)
        );
        // the state read last decides the rows until the new one fills the window in place
        assert!(keyed(&p.rows, '1').enabled());
        let mut i = info(0, false);
        i.freshness = Freshness::Unread;
        let p = page(0, &i, &Busy::default());
        assert_eq!((p.changed.as_str(), p.tone), ("checking…", Tone::Unknown));
        assert_eq!(
            keyed(&p.rows, '1').unavailable.as_deref(),
            Some("checking…")
        );
        assert!(keyed(&p.rows, '2').enabled());
    }

    #[test]
    fn no_sync_folder_and_first_page() {
        let mut i = info(0, false);
        i.sync = None;
        let p = page(0, &i, &Busy::default());
        assert!(
            p.rows
                .iter()
                .filter(|r| !matches!(r.act, Act::Open(_)) && r.key != '6' && r.key != '9')
                .all(|r| !r.enabled())
        );
        assert_eq!(keyed(&p.more, '4').hint, "no sync folder");
        // 6 reads the CPU and needs the project folder only, not the sync folder
        let six = keyed(&p.rows, '6');
        assert!(six.enabled());
        assert_eq!(six.act, Act::Run(Command::Run(0, Action::OnlineCompare)));
        assert!(keyed(&p.more, '8').enabled());
        // no project folder in the title: 6 is greyed with why
        let mut no_path = info(0, true);
        no_path.project.path = None;
        assert_eq!(
            keyed(&page(0, &no_path, &Busy::default()).rows, '6')
                .unavailable
                .as_deref(),
            Some("the window title gave no project folder")
        );
        // a run (a write) holds it until it ends
        let running = Busy {
            running: Some("Disk → STEP 7 of plant".into()),
            ..Busy::default()
        };
        assert_eq!(
            keyed(&page(0, &info(0, true), &running).rows, '6').hint,
            "wait: busy"
        );
        // sclbench opens the project folder itself: no sync folder needed
        let nine = keyed(&p.rows, '9');
        assert!(nine.enabled());
        assert_eq!(
            (nine.act.clone(), nine.hint.as_str()),
            (
                Act::Run(Command::Run(0, Action::OpenSclbench)),
                "reconstruct this project"
            )
        );
        let missing = Busy {
            gui_missing: Some("sclbench-gui.exe not beside s7daemon.exe".into()),
            ..Busy::default()
        };
        assert_eq!(
            keyed(&page(0, &i, &missing).rows, '9').hint,
            "sclbench-gui.exe not beside s7daemon.exe"
        );
        i.sync = Some(r"C:\p\plant-s7sync".into());
        i.branch.clear();
        let p = page(0, &i, &Busy::default());
        assert_eq!(keyed(&p.more, '4').hint, "no git folder yet: 2 creates it");
        assert_eq!(p.tone, Tone::Unknown);
        let (all, first) = pages(
            &[info(0, true), info(1, true)],
            Some(1),
            &Busy::default(),
            true,
        );
        assert_eq!((all.len(), first), (2, 1));
    }

    #[test]
    fn no_project_page() {
        for (manager, why) in [
            (false, "SIMATIC Manager is not open"),
            (true, "No project open in SIMATIC Manager"),
        ] {
            let (all, first) = pages(&[], Some(4), &Busy::default(), manager);
            assert_eq!((all.len(), first), (1, 0));
            let p = &all[0];
            assert!(p.absent);
            assert_eq!(p.branch, why);
            // never an empty window: the settings and the way out
            let keys: Vec<(char, &Act)> = p.rows.iter().map(|r| (r.key, &r.act)).collect();
            assert_eq!(
                keys,
                [
                    ('8', &Act::Open(Sub::Settings)),
                    ('Q', &Act::Run(Command::Quit))
                ]
            );
            assert!(p.rows.iter().all(Row::enabled));
        }
    }

    fn branches(current: Option<&str>, names: &[&str], uncommitted: usize) -> Branches {
        Branches {
            current: current.map(Into::into),
            names: names.iter().map(|n| n.to_string()).collect(),
            uncommitted: (0..uncommitted).map(|i| format!("f{i}.awl")).collect(),
        }
    }

    #[test]
    fn branch_page() {
        let (rows, note) = branch_rows(
            &branches(Some("main"), &["feature", "main"], 0),
            &Busy::default(),
        );
        assert_eq!(note, None);
        assert_eq!(rows[0].act, Act::Checkout("feature".into()));
        assert_eq!(
            (rows[0].key, rows[0].hint.as_str()),
            ('1', "switch the disk")
        );
        assert!(rows[0].enabled() && !rows[0].current);
        assert!(rows[1].current && !rows[1].enabled());
        assert_eq!((rows[1].key, rows[1].hint.as_str()), ('2', "on disk now"));

        // uncommitted files: every switch refused, the commit offered
        let (rows, note) = branch_rows(
            &branches(Some("main"), &["main", "feature"], 4),
            &Busy::default(),
        );
        assert_eq!(rows[1].hint, "4 uncommitted on disk: 5 Commit first");
        assert!(!rows[1].enabled());
        assert_eq!(
            note,
            Some(Note::warn(
                "4 uncommitted on disk: 5 Commit first on the menu (f0.awl, f1.awl, f2.awl)"
            ))
        );

        let busy = Busy {
            running: Some("Export of plant".into()),
            ..Busy::default()
        };
        let (rows, _) = branch_rows(&branches(Some("a"), &["a", "b"], 0), &busy);
        assert_eq!(rows[1].hint, "wait: busy");

        let names: Vec<String> = (0..12).map(|i| format!("b{i}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let (rows, note) = branch_rows(&branches(Some("b0"), &refs, 0), &Busy::default());
        assert_eq!(rows.len(), 9);
        assert_eq!(rows[8].key, '9');
        assert_eq!(note, Some(Note::info("3 more: 7 opens the git program")));
        let (_, note) = branch_rows(&branches(None, &["a"], 0), &Busy::default());
        assert_eq!(note, Some(Note::warn("HEAD is detached: pick a branch")));
    }

    #[test]
    fn settings_page() {
        let (config, _) = Config::parse(
            "hotkey = Alt+W\ndiff = \"C:\\Program Files\\WinMerge\\WinMergeU.exe\" /r {left} {right}\nmenu = classic\n",
        );
        let s = Settings {
            ini: r"C:\bin\s7daemon.ini".into(),
            config,
            hotkey_problem: Some("taken by another program".into()),
            reloaded: None,
            sclbench: Ok(PathBuf::from(r"C:\bin\sclbench.exe")),
        };
        let rows = settings_rows(&s);
        let keys: String = rows.iter().map(|r| r.key).collect();
        assert_eq!(keys, "123456TLC78");
        let hints: Vec<&str> = rows.iter().map(|r| r.hint.as_str()).collect();
        assert_eq!(
            hints,
            [
                "Alt+W · taken by another program",
                "WinMergeU.exe",
                "Explorer",
                "git on PATH",
                "s7com32.exe, else s7read32/s7write32",
                "Win32 menu, at the next start",
                "on",
                "on",
                "on",
                "in Notepad",
                "read again, the key with it",
            ]
        );
        assert!(
            rows[..10]
                .iter()
                .all(|r| r.act == Act::Run(Command::OpenSettings))
        );
        assert_eq!(rows[10].act, Act::Run(Command::ReloadSettings));
        let d = settings_rows(&Settings {
            ini: String::new(),
            config: Config::default(),
            hotkey_problem: None,
            reloaded: None,
            sclbench: Ok(PathBuf::from(r"C:\bin\sclbench.exe")),
        });
        assert_eq!(
            (d[0].hint.as_str(), d[1].hint.as_str(), d[4].hint.as_str()),
            (
                "Alt+Q",
                "git diff in Notepad",
                "s7com32.exe, else s7read32/s7write32"
            )
        );
        assert_eq!(
            (
                d[5].hint.as_str(),
                d[6].hint.as_str(),
                d[7].hint.as_str(),
                d[8].hint.as_str()
            ),
            ("quick window", "on", "on", "on")
        );
        let off = Config {
            ignore_time: false,
            ignore_label_names: false,
            ignore_comments: false,
            ..Config::default()
        };
        let rows = settings_rows(&Settings {
            ini: String::new(),
            config: off,
            hotkey_problem: None,
            reloaded: None,
            sclbench: Ok(PathBuf::from(r"C:\bin\sclbench.exe")),
        });
        assert_eq!(
            (
                rows[6].hint.as_str(),
                rows[7].hint.as_str(),
                rows[8].hint.as_str()
            ),
            ("off", "off", "off")
        );
        assert_eq!(
            (
                rows[6].label.as_str(),
                rows[7].label.as_str(),
                rows[8].label.as_str()
            ),
            (
                "Ignore time stamps",
                "Ignore label names",
                "Ignore comments"
            )
        );
    }

    #[test]
    fn settings_note_says_what_reload_said() {
        let mut s = Settings {
            ini: r"C:\bin\s7daemon.ini".into(),
            config: Config::default(),
            hotkey_problem: None,
            reloaded: None,
            sclbench: Ok(PathBuf::from(r"C:\bin\sclbench.exe")),
        };
        assert_eq!(
            settings_note(&s),
            Note::info(r"C:\bin\s7daemon.ini · Enter opens it in Notepad · 8 reads it again")
        );
        s.reloaded = Some("hotkey Alt+Q, over SIMATIC Manager or TIA Portal".into());
        assert_eq!(
            settings_note(&s),
            Note::info("read again: hotkey Alt+Q, over SIMATIC Manager or TIA Portal")
        );
        s.hotkey_problem = Some("taken by another program".into());
        s.reloaded = Some("hotkey Alt+Q: taken by another program".into());
        assert!(settings_note(&s).warn);
    }

    #[test]
    fn evidence_page_rows_and_first_line() {
        let tool = Ok(Path::new(r"C:\bin\sclbench.exe"));
        // no .sclb: A and C greyed with the reason, N offered
        let ev = EvidenceState::new(None);
        assert_eq!(ev.header_line(), "nothing yet · no .sclb linked");
        let p = page(0, &info(0, true), &Busy::default());
        let rows = evidence_rows(&p.info, &p.busy, &ev, tool);
        let keys: String = rows.iter().map(|r| r.key).collect();
        assert_eq!(keys, "AIDOCN");
        assert_eq!(keyed(&rows, 'A').hint, "no .sclb linked");
        assert_eq!(keyed(&rows, 'I').hint, "no .sclb linked");
        assert_eq!(keyed(&rows, 'D').hint, "no .sclb linked");
        assert_eq!(keyed(&rows, 'O').hint, "no .sclb linked");
        assert_eq!(keyed(&rows, 'C').hint, "no .sclb linked");
        assert_eq!(keyed(&rows, 'I').act, Act::AddIoList);
        assert_eq!(keyed(&rows, 'D').act, Act::AddDocuments);
        assert_eq!(keyed(&rows, 'O').act, Act::AddOffline);
        assert!(keyed(&rows, 'N').enabled());
        assert_eq!(keyed(&rows, 'N').act, Act::CreateSclb);

        // without a sync folder: N greyed with the reason 2 creates it
        let mut no_sync = p.info.clone();
        no_sync.sync = None;
        let rows = evidence_rows(&no_sync, &p.busy, &ev, tool);
        assert_eq!(keyed(&rows, 'N').hint, "2 creates it");
        assert!(!keyed(&rows, 'N').enabled());
        // a project folder that names a sync folder which does not exist yet (no git branch):
        // the daemon gives the folder's path, the state says `new: 2 creates it`
        let mut unsynced = p.info.clone();
        unsynced.branch.clear();
        unsynced.status = "new: 2 creates it".into();
        unsynced.synced = false;
        let rows = evidence_rows(&unsynced, &p.busy, &ev, tool);
        assert_eq!(keyed(&rows, 'N').hint, "2 creates it");
        assert!(!keyed(&rows, 'N').enabled());
        let rows = evidence_rows(
            &no_sync,
            &p.busy,
            &ev,
            Err("sclbench.exe not beside s7daemon.exe"),
        );
        assert_eq!(keyed(&rows, 'N').hint, "2 creates it");

        // with a .sclb and panels: the first line and the list
        let mut ev = EvidenceState::new(Some(r"D:\S7\plant.sclb".into()));
        ev.loaded = true;
        ev.loading = false;
        ev.panels = vec![
            Kept {
                name: "line1".into(),
                device: "PanelOne".into(),
                date: "2026-12-19".into(),
            },
            Kept {
                name: "line2".into(),
                device: "PanelTwo".into(),
                date: "2026-12-20".into(),
            },
        ];
        assert_eq!(ev.header_line(), "2 HMI panels · plant.sclb");
        let lines: Vec<String> = ev.lines().into_iter().map(|(l, _)| l).collect();
        assert_eq!(lines[0], "line1 · PanelOne · 2026-12-19");
        assert_eq!(lines[1], "line2 · PanelTwo · 2026-12-20");
        let rows = evidence_rows(&p.info, &p.busy, &ev, tool);
        let keys: String = rows.iter().map(|r| r.key).collect();
        assert_eq!(keys, "AIDOC");
        assert!(keyed(&rows, 'A').enabled());
        assert!(keyed(&rows, 'I').enabled());
        assert!(keyed(&rows, 'D').enabled());
        assert!(keyed(&rows, 'O').enabled());
        assert_eq!(keyed(&rows, 'C').hint, "for plant.sclb");
        assert!(keyed(&rows, 'C').enabled());
        // IO lists and documents add their counts and list lines
        ev.io_lists = vec![IoKept {
            name: "io.csv".into(),
            bytes: 123,
            date: "2026-12-19".into(),
        }];
        ev.documents = vec![DocKept {
            name: "manual.txt".into(),
            bytes: 90,
            encoding: "utf-8".into(),
            lines: 3,
        }];
        assert_eq!(
            ev.header_line(),
            "2 HMI panels · 1 IO list · 1 document · plant.sclb"
        );
        let lines: Vec<String> = ev.lines().into_iter().map(|(l, _)| l).collect();
        assert!(lines.contains(&"io.csv · 123 bytes · 2026-12-19".into()));
        assert!(lines.contains(&"manual.txt · utf-8 · 3 lines · 90 bytes".into()));
        // one panel, then none
        ev.panels.truncate(1);
        assert_eq!(
            ev.header_line(),
            "1 HMI panel · 1 IO list · 1 document · plant.sclb"
        );
        ev.panels.clear();
        ev.io_lists.clear();
        ev.documents.clear();
        assert_eq!(ev.header_line(), "nothing yet · plant.sclb");

        // a missing sclbench greys A with its reason; a run makes A wait
        let rows = evidence_rows(
            &p.info,
            &p.busy,
            &ev,
            Err("sclbench.exe not beside s7daemon.exe"),
        );
        assert_eq!(
            keyed(&rows, 'A').hint,
            "sclbench.exe not beside s7daemon.exe"
        );
        let running = Busy {
            running: Some("Export of plant".into()),
            ..Busy::default()
        };
        let rows = evidence_rows(&p.info, &running, &ev, tool);
        assert_eq!(keyed(&rows, 'A').hint, "wait: busy");
    }

    #[test]
    fn evidence_add_lines_notice_and_confirm() {
        let kept = AddLine::Kept {
            replaced: false,
            name: "line1".into(),
            format: "hmi-panel".into(),
            device: "PanelOne".into(),
            tags: 5,
            connections: 2,
        };
        assert_eq!(kept.text(), "line1 · PanelOne · 5 tags · 2 connections");
        let refused = AddLine::Refused {
            name: "line2".into(),
            reason: "not a WinCC flexible PDATA.FWX file".into(),
        };
        assert_eq!(refused.text(), "line2: not a WinCC flexible PDATA.FWX file");
        let mut ev = EvidenceState::new(Some(r"D:\S7\plant.sclb".into()));
        ev.loaded = true;
        ev.results = vec![kept];
        ev.notice = true;
        ev.export_error = Some("disk full".into());
        let lines: Vec<String> = ev.lines().into_iter().map(|(l, _)| l).collect();
        assert!(lines.iter().any(|l| l.contains("PanelOne")));
        assert!(lines.iter().any(|l| l.contains("whole panel file")));
        assert!(
            lines
                .iter()
                .any(|l| l.contains(".hmi") && l.contains("passwords"))
        );
        assert!(lines.iter().any(|l| l == "export failed: disk full"));

        let c = Confirm::Create {
            path: r"D:\S7\plant.sclb".into(),
            project: r"D:\S7\plant".into(),
        };
        let text = c.text();
        assert!(text.contains(r"D:\S7\plant.sclb"), "{text}");
        assert!(
            text.contains(
                "from then on blocks changed through s7daemon are kept in it as edits too"
            ),
            "{text}"
        );
        assert!(text.contains("Enter") && text.contains("Esc"), "{text}");
        let l = Confirm::Link {
            path: r"D:\S7\plant.sclb".into(),
        };
        assert!(l.text().contains("exists and holds this project"), "{l:?}");
    }

    #[test]
    fn evidence_lines_cap_panels_results_and_warn_refused() {
        let mut ev = EvidenceState::new(Some(r"D:\S7\plant.sclb".into()));
        ev.loaded = true;
        ev.panels = (0..10)
            .map(|i| Kept {
                name: format!("line{i}"),
                device: "PanelOne".into(),
                date: "2026-12-19".into(),
            })
            .collect();
        let lines = ev.lines();
        assert_eq!(lines.len(), 9);
        assert!(lines[7].0.contains("line7"));
        assert_eq!(lines[8].0, "and 2 more");
        // a refusal at the end stays visible while kept results before it are cut
        ev.results = (0..10)
            .map(|i| AddLine::Kept {
                replaced: false,
                name: format!("good{i}"),
                format: "hmi-panel".into(),
                device: "PanelOne".into(),
                tags: 1,
                connections: 1,
            })
            .collect();
        ev.results.push(AddLine::Refused {
            name: "broken".into(),
            reason: "not a panel".into(),
        });
        let lines = ev.lines();
        let result_lines: Vec<_> = lines.iter().filter(|(l, _)| !l.contains("line")).collect();
        assert!(
            result_lines
                .iter()
                .any(|(l, warn)| { l == "broken: not a panel" && *warn })
        );
        assert!(result_lines.iter().any(|(l, _)| l == "and 3 more"));
        // load errors are only the first line, not repeated under it
        ev.load_error = Some("no file".into());
        assert!(ev.header_line().contains("evidence not read: no file"));
        assert!(
            ev.lines()
                .iter()
                .all(|(l, _)| !l.contains("evidence not read"))
        );
    }

    #[test]
    fn evidence_extra_results_keep_refusals_when_cut() {
        let mut ev = EvidenceState::new(Some(r"D:\S7\plant.sclb".into()));
        ev.loaded = true;
        ev.extra_results = (0..10)
            .map(|i| ResultLine::info(format!("good{i}")))
            .collect();
        ev.extra_results
            .push(ResultLine::warn("bad: not an IO list"));
        let lines = ev.lines();
        assert!(lines.contains(&("bad: not an IO list".into(), true)));
        assert!(lines.iter().any(|(l, _)| l == "and 3 more"));
        assert_eq!(lines.len(), 9);
    }

    #[test]
    fn run_result_line_and_page_note() {
        let result = RunResult {
            what: "Export of plant".into(),
            ok: true,
            text: "written 3, kept 1\nClick for the report.".into(),
            project: None,
            open: None,
        };
        assert_eq!(result.line(), "ok: Export of plant · written 3, kept 1");
        let failed = RunResult {
            what: "Import of plant".into(),
            ok: false,
            text: "problems:\nrefused 1".into(),
            project: None,
            open: Some(r"C:\plant\.git\s7sync\reports\import-1.txt".into()),
        };
        assert_eq!(failed.line(), "failed: Import of plant · problems:");
        let empty = RunResult {
            what: "Commit of plant".into(),
            ok: true,
            text: String::new(),
            project: None,
            open: None,
        };
        assert_eq!(empty.line(), "ok: Commit of plant");
        let i = info(1, true);
        let busy = Busy {
            result: Some(result),
            ..Busy::default()
        };
        assert_eq!(
            page(0, &i, &busy).note.as_deref(),
            Some("ok: Export of plant · written 3, kept 1")
        );
        let busy = Busy {
            result: Some(failed),
            ..Busy::default()
        };
        let failed_page = page(0, &i, &busy);
        assert_eq!(
            failed_page.note.as_deref(),
            Some("failed: Import of plant · problems:")
        );
        assert_eq!(
            failed_page.report.as_deref(),
            Some(r"C:\plant\.git\s7sync\reports\import-1.txt")
        );
        // a result of another project does not show on this project's page
        let busy = Busy {
            result: Some(RunResult {
                project: Some("another".into()),
                ..failed_page.busy.result.clone().unwrap()
            }),
            ..Busy::default()
        };
        assert!(page(0, &i, &busy).note.is_none());
    }
}
