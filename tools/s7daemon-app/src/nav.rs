//! The keys and the mouse of the quick window, as cds-text-sync's: the key of a row runs it, ↑↓
//! select, Enter runs the selected row, → opens the page a row leads to, ← and Esc go back up (Esc
//! on the menu hides the window), Tab shows the next open project. A letter of the other page runs
//! its row too, as the Win32 menu's mnemonics do (O and Q from the menu). The mouse moves the same
//! selection (a row under the pointer is selected when the pointer moves) and a click is the row's
//! key: one model for both, so a row chosen either way does the same.

use s7daemon::desktop::evidence::{self, AddOutcome, EvidenceLists, ExtraOutcome};
use s7daemon::desktop::menu::{Command, SILENT};
use s7daemon::desktop::quick::{self, Act, Confirm, EvidenceState, Note, Page, Row, Sub};
use s7daemon::desktop::selection::ProgramRef;
use s7daemon::ops::evidence::Prepare;
use s7daemon::s7p_read::upload::{self, UploadChoice, UploadPick};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The editable commit message of the quick window: a prefilled default at first,
/// Enter accepts the trimmed non-empty text, Esc cancels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitPrompt {
    pub value: String,
}

impl CommitPrompt {
    pub fn new(default: impl Into<String>) -> Self {
        Self {
            value: default.into(),
        }
    }

    pub fn insert(&mut self, ch: char) {
        if !ch.is_control() {
            self.value.push(ch);
        }
    }

    pub fn backspace(&mut self) {
        self.value.pop();
    }

    pub fn message(&self) -> Option<&str> {
        let text = self.value.trim();
        (!text.is_empty()).then_some(text)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Up,
    Down,
    Enter,
    Left,
    Right,
    Esc,
    Tab,
}

impl Key {
    /// A key as gpui names it (`Keystroke::key`).
    pub fn from_name(name: &str) -> Option<Key> {
        Some(match name {
            "up" => Key::Up,
            "down" => Key::Down,
            "enter" => Key::Enter,
            "left" => Key::Left,
            "right" => Key::Right,
            "escape" => Key::Esc,
            "tab" => Key::Tab,
            _ => {
                let mut chars = name.chars();
                let c = chars.next()?;
                if chars.next().is_some() || !c.is_ascii_alphanumeric() {
                    return None;
                }
                Key::Char(c.to_ascii_uppercase())
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing to do.
    Ignored,
    /// The window shows something else now.
    Redraw,
    Hide,
    /// Hide and run the command.
    Run(Command),
    /// Read the branches of project `0` for its page, shown waiting meanwhile.
    LoadBranches(usize),
    /// Check the branch out in the sync folder of project `0`; the window stays and shows what
    /// changed.
    Checkout(usize, String),
    /// Read the panel list of project `0`'s `.sclb` for the evidence page.
    LoadEvidence(usize),
    /// Pick panel backup files (the system's file dialog) for project `0`.
    PickPanels(usize),
    /// Pick IO list files for project `0`.
    PickIoList(usize),
    /// Pick document files for project `0`.
    PickDocuments(usize),
    /// Pick an offline project for project `0`.
    PickOffline(usize),
    /// The line for an agent goes to the clipboard.
    CopyAgent(String),
    /// Check the `.sclb` path for row N: ask to create it, or offer to link the existing one.
    PrepareSclb(usize),
    /// Row N's confirmation (Enter): import and link, or link the existing `.sclb`.
    ConfirmSclb(usize),
    /// Pick an upload project (`.s7p`) for project `0`.
    PickUpload(usize),
    /// Run the upload comparison with the upload program the quick window chose.
    RunUpload {
        command: Command,
        choice: UploadChoice,
    },
    /// Open the text report of the last failed run (a click on its line; Enter stays the
    /// selected row's).
    OpenReport(String),
    /// Esc while the last failure's line shows: close the window as always and forget the line.
    DismissReport,
}

pub struct Nav {
    pages: Vec<Page>,
    /// The project shown: an index into `pages`.
    project: usize,
    /// The page shown in place of the menu.
    view: Option<Sub>,
    selected: usize,
    /// The settings page (the same for every project) and its line.
    settings: Vec<Row>,
    settings_note: Option<Note>,
    /// The branch page of `project`, once read.
    branches: Vec<Row>,
    branches_note: Option<Note>,
    /// A checkout runs: the rows wait for it.
    waiting: bool,
    /// The evidence page's state and its rows.
    evidence: EvidenceState,
    evidence_rows: Vec<Row>,
    /// sclbench.exe, for the evidence page's rows and its runs.
    sclbench: Result<PathBuf, String>,
    /// Each project's evidence operation and last result, by its folder, so hiding and showing
    /// the window or refreshing other projects keeps them.
    evidence_memory: BTreeMap<String, EvidenceState>,
    /// The busy each page was made with, before the evidence operation is laid over its rows.
    base_busy: Vec<s7daemon::desktop::menu::Busy>,
    /// The upload-program chooser (`Sub::Upload`): its rows and line, and one choice per row.
    upload_rows: Vec<Row>,
    upload_note: Option<Note>,
    upload_picks: Vec<UploadChoice>,
    /// When the project has several programs and the Manager named none: the upload waiting
    /// for one of `upload_project_programs` to be chosen in the same chooser.
    upload_pending: Option<PathBuf>,
    upload_project_programs: Vec<upload::UploadProgram>,
    /// The line row `U` left (a bad pick), shown on the main page until the next run.
    upload_said: Option<Note>,
}

fn project_key(page: &Page) -> String {
    page.info
        .project
        .path
        .clone()
        .or_else(|| page.info.sync.clone())
        .unwrap_or_else(|| format!("#{}", page.info.project.name))
}

fn kept_evidence(ev: &EvidenceState) -> EvidenceState {
    let mut kept = ev.clone();
    kept.confirm = None;
    kept.loading = false;
    kept.load_error = None;
    kept
}

fn first_enabled(rows: &[Row]) -> usize {
    rows.iter().position(Row::enabled).unwrap_or(0)
}

impl Nav {
    pub fn new(pages: Vec<Page>, first: usize) -> Nav {
        let project = first.min(pages.len().saturating_sub(1));
        let selected = pages.get(project).map_or(0, |p| first_enabled(&p.rows));
        let base_busy = pages.iter().map(|p| p.busy.clone()).collect();
        Nav {
            pages,
            project,
            view: None,
            selected,
            settings: Vec::new(),
            settings_note: None,
            branches: Vec::new(),
            branches_note: None,
            waiting: false,
            evidence: EvidenceState::default(),
            evidence_rows: Vec::new(),
            sclbench: Err("sclbench.exe not beside s7daemon.exe".into()),
            evidence_memory: BTreeMap::new(),
            base_busy,
            upload_rows: Vec::new(),
            upload_note: None,
            upload_picks: Vec::new(),
            upload_pending: None,
            upload_project_programs: Vec::new(),
            upload_said: None,
        }
    }

    /// The model again while the window shows (a sync folder's state read, a run ended): the
    /// same projects keep the page shown, More or a page of their own and the selection; other
    /// projects start again, with the settings kept.
    pub fn refresh(&mut self, pages: Vec<Page>, first: usize) {
        let same = pages.len() == self.pages.len()
            && pages
                .iter()
                .zip(&self.pages)
                .all(|(a, b)| a.project == b.project);
        if !same {
            let settings = std::mem::take(&mut self.settings);
            let note = self.settings_note.take();
            let memory = std::mem::take(&mut self.evidence_memory);
            let sclbench = self.sclbench.clone();
            *self = Nav::new(pages, first)
                .with_settings(settings, note)
                .with_sclbench(sclbench)
                .with_evidence_memory(memory);
            return;
        }
        self.pages = pages;
        self.base_busy = self.pages.iter().map(|p| p.busy.clone()).collect();
        if self.view == Some(Sub::Evidence)
            && let Some(key) = self.current_key()
        {
            if let Some(page) = self.pages.get_mut(self.project)
                && page.info.sclb.is_none()
                && let Some(sclb) = self.evidence_memory.get(&key).and_then(|m| m.sclb.clone())
            {
                page.info.sclb = Some(sclb);
            }
            if let Some(page) = self.pages.get(self.project)
                && page.info.sclb != self.evidence.sclb
            {
                self.evidence.sclb = page.info.sclb.clone();
                self.evidence.loaded = false;
                self.evidence.loading = self.evidence.sclb.is_some();
                self.evidence.load_error = None;
            }
            self.remember_current(&key);
        }
        self.overlay_rows();
        self.sync_evidence_rows();
        self.selected = self.selected.min(self.rows().len().saturating_sub(1));
    }

    /// Whether `key` is the evidence page shown now.
    fn showing_evidence(&self, key: &str) -> bool {
        self.view == Some(Sub::Evidence) && self.current_key().as_deref() == Some(key)
    }

    fn current_key(&self) -> Option<String> {
        self.pages.get(self.project).map(project_key)
    }

    /// The project folder key of project `project`; the async operations keep it, not the index.
    pub fn evidence_key(&self, project: usize) -> Option<String> {
        self.pages.get(project).map(project_key)
    }

    /// Any evidence operation running in this window, whatever its project.
    fn evidence_busy_any(&self) -> Option<String> {
        self.evidence_memory.values().find_map(|ev| ev.busy.clone())
    }

    fn with_evidence_memory(mut self, memory: BTreeMap<String, EvidenceState>) -> Nav {
        self.evidence_memory = memory;
        self.overlay_rows();
        self
    }

    /// A new show: new pages and settings, the evidence operations and results of the projects
    /// kept by their folders.
    pub fn refill(
        &mut self,
        pages: Vec<Page>,
        first: usize,
        settings: Vec<Row>,
        note: Note,
        sclbench: Result<PathBuf, String>,
    ) {
        let memory = std::mem::take(&mut self.evidence_memory);
        *self = Nav::new(pages, first)
            .with_settings(settings, Some(note))
            .with_sclbench(sclbench)
            .with_evidence_memory(memory);
    }

    fn remember_current(&mut self, key: &str) {
        if self.showing_evidence(key) {
            let kept = kept_evidence(&self.evidence);
            self.evidence_memory.insert(key.to_string(), kept);
        }
    }

    /// Lays a running evidence operation over the pages' rows, as a run does: the rows that
    /// touch STEP 7 or the sync folder wait, and N waits everywhere.
    fn overlay_rows(&mut self) {
        let extra = self.evidence_busy_any();
        let base = self.base_busy.clone();
        for (i, page) in self.pages.iter_mut().enumerate() {
            if page.absent {
                continue;
            }
            let mut busy = base.get(i).cloned().unwrap_or_default();
            if busy.running.is_none()
                && let Some(what) = &extra
            {
                busy.running = Some(what.clone());
            }
            let made = quick::page(page.index, &page.info, &busy);
            page.rows = made.rows;
            page.more = made.more;
        }
    }

    /// Changes one project's evidence state, shown or kept for its next show.
    fn change_evidence(&mut self, key: &str, change: impl FnOnce(&mut EvidenceState)) {
        let shown = self.showing_evidence(key);
        if shown {
            change(&mut self.evidence);
            let kept = kept_evidence(&self.evidence);
            self.evidence_memory.insert(key.to_string(), kept);
            self.sync_evidence_rows();
        } else {
            let entry = self.evidence_memory.entry(key.to_string()).or_default();
            change(entry);
            entry.confirm = None;
            entry.loading = false;
            entry.load_error = None;
        }
        self.overlay_rows();
    }

    fn open_evidence(&mut self) -> Outcome {
        let Some(page) = self.pages.get(self.project) else {
            return Outcome::Redraw;
        };
        let key = project_key(page);
        let memory = self.evidence_memory.get(&key).cloned();
        let sclb = page
            .info
            .sclb
            .clone()
            .or_else(|| memory.as_ref().and_then(|m| m.sclb.clone()));
        let mut ev = EvidenceState::new(sclb.clone());
        if let Some(m) = memory {
            ev.busy = m.busy;
            ev.results = m.results;
            ev.extra_results = m.extra_results;
            ev.notice = m.notice;
            ev.export_error = m.export_error;
            ev.said = m.said;
            ev.panels = m.panels;
            ev.io_lists = m.io_lists;
            ev.documents = m.documents;
            ev.loaded = m.loaded || sclb.is_none();
            ev.loading = sclb.is_some();
            ev.load_error = None;
        }
        self.evidence = ev;
        if sclb.is_some()
            && let Some(page) = self.pages.get_mut(self.project)
            && page.info.sclb.is_none()
        {
            page.info.sclb = sclb.clone();
        }
        self.remember_current(&key);
        self.sync_evidence_rows();
        self.selected = first_enabled(&self.evidence_rows);
        if sclb.is_some() {
            Outcome::LoadEvidence(self.project)
        } else {
            Outcome::Redraw
        }
    }

    /// The settings' rows again (read again, or as they stand at a refresh), and their line when
    /// there is a new one.
    pub fn settings_again(&mut self, rows: Vec<Row>, note: Option<Note>) {
        self.settings = rows;
        if note.is_some() {
            self.settings_note = note;
        }
    }

    /// A run's line in place of the one each header shows for it (`running: …`).
    pub fn running(&mut self, line: &str) {
        for p in &mut self.pages {
            if let Some(n) = p.note.as_deref().filter(|n| n.starts_with("running:")) {
                // the Manager's silence as the show found it, kept on the line
                p.note = Some(if n.ends_with(SILENT) {
                    format!("{line} · {SILENT}")
                } else {
                    line.to_string()
                });
            }
        }
    }

    /// The rows of 8 Settings and the line over them.
    pub fn with_settings(mut self, rows: Vec<Row>, note: Option<Note>) -> Nav {
        self.settings = rows;
        self.settings_note = note;
        self
    }

    /// sclbench.exe for the evidence page's rows.
    pub fn with_sclbench(mut self, tool: Result<PathBuf, String>) -> Nav {
        self.sclbench = tool;
        self
    }

    pub fn page(&self) -> Option<&Page> {
        self.pages.get(self.project)
    }

    /// The sclbench.exe the evidence page runs, or why not.
    pub fn sclbench(&self) -> &Result<PathBuf, String> {
        &self.sclbench
    }

    /// Set sclbench.exe (settings read or reloaded).
    pub fn set_sclbench(&mut self, tool: Result<PathBuf, String>) {
        if self.sclbench != tool {
            self.sclbench = tool;
            self.sync_evidence_rows();
        }
    }

    /// The evidence page's first line and its lines, as they show.
    pub fn evidence_lines(&self) -> (String, Vec<(String, bool)>) {
        (self.evidence.header_line(), self.evidence.lines())
    }

    /// The `.sclb` the evidence page works with, when linked.
    pub fn evidence_sclb(&self) -> Option<String> {
        self.evidence.sclb.clone()
    }

    /// What the evidence page asks to confirm (row N), while it shows.
    pub fn evidence_confirm(&self) -> Option<Confirm> {
        self.evidence.confirm.clone()
    }

    fn sync_evidence_rows(&mut self) {
        if self.view != Some(Sub::Evidence) {
            return;
        }
        let Some(page) = self.pages.get(self.project) else {
            return;
        };
        let any = self.evidence_busy_any();
        let tool = match &self.sclbench {
            Ok(path) => Ok(path.as_path()),
            Err(why) => Err(why.as_str()),
        };
        let mut state = self.evidence.clone();
        if state.busy.is_none() {
            state.busy = any;
        }
        self.evidence_rows = quick::evidence_rows(&page.info, &page.busy, &state, tool);
        self.selected = self
            .selected
            .min(self.evidence_rows.len().saturating_sub(1));
    }

    /// The page of project `project`, shown or not (a branch read finishing for it).
    pub fn page_of(&self, project: usize) -> Option<&Page> {
        self.pages.get(project)
    }

    /// The project shown and how many there are.
    pub fn projects(&self) -> (usize, usize) {
        (self.project, self.pages.len())
    }

    pub fn view(&self) -> Option<Sub> {
        self.view
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn rows(&self) -> &[Row] {
        match (self.page(), self.view) {
            (None, _) => &[],
            (Some(p), None) => &p.rows,
            (Some(p), Some(Sub::More)) => &p.more,
            (Some(_), Some(Sub::Branches)) => &self.branches,
            (Some(_), Some(Sub::Settings)) => &self.settings,
            (Some(_), Some(Sub::Evidence)) => &self.evidence_rows,
            (Some(_), Some(Sub::Upload)) => &self.upload_rows,
        }
    }

    /// The line under the header: the page's (selection, a dialog, a run) on the menu, the sub
    /// page's own on 4 and 8.
    pub fn note(&self) -> Option<Note> {
        match self.view {
            Some(Sub::Branches) => self.branches_note.clone(),
            Some(Sub::Settings) => self.settings_note.clone(),
            Some(Sub::Evidence) => None,
            Some(Sub::Upload) => self.upload_note.clone(),
            _ => {
                if let Some(note) = &self.upload_said {
                    return Some(note.clone());
                }
                self.page()?.note.as_ref().map(|n| {
                    if n.starts_with("selected") || n.starts_with("ok:") {
                        Note::info(n.clone())
                    } else {
                        Note::warn(n.clone())
                    }
                })
            }
        }
    }

    fn open(&mut self, sub: Sub) -> Outcome {
        self.upload_said = None;
        self.view = Some(sub);
        match sub {
            Sub::Branches => {
                self.branches.clear();
                self.branches_note = Some(Note::info("reading the branches…"));
                self.selected = 0;
                Outcome::LoadBranches(self.project)
            }
            Sub::Evidence => self.open_evidence(),
            _ => {
                self.selected = first_enabled(self.rows());
                Outcome::Redraw
            }
        }
    }

    /// Back to the page that opened `from`: More for rows of More (4, 8, E), the menu for
    /// More itself, and for the absent page's Settings the absent page. The opening row is
    /// selected.
    fn parent_view(&self, from: Sub) -> Option<Sub> {
        match from {
            Sub::More | Sub::Upload => None,
            _ => self
                .page()
                .filter(|p| !p.more.is_empty())
                .map(|_| Sub::More),
        }
    }

    pub fn back(&mut self) -> Outcome {
        let Some(from) = self.view.take() else {
            return Outcome::Ignored;
        };
        if from == Sub::Upload {
            self.upload_note = None;
            self.upload_pending = None;
            self.upload_picks.clear();
            self.upload_project_programs.clear();
        }
        self.waiting = false;
        self.view = self.parent_view(from);
        self.selected = self
            .rows()
            .iter()
            .position(|r| r.act == Act::Open(from))
            .unwrap_or(0);
        Outcome::Redraw
    }

    /// Runs `row` (`index` into the page shown when `here`, else a row of the other page).
    fn choose(&mut self, row: Row, index: usize, here: bool) -> Outcome {
        if self.waiting || (self.view == Some(Sub::Evidence) && self.evidence.confirm.is_some()) {
            return Outcome::Ignored;
        }
        if here {
            self.selected = index;
        }
        match row.act {
            Act::Open(sub) if row.enabled() => self.open(sub),
            Act::Run(Command::CompareUpload(_)) if row.enabled() => self.start_upload(),
            Act::Run(c) if row.enabled() => Outcome::Run(c),
            Act::UploadProgram(i) if row.enabled() => self.choose_upload_program(i),
            Act::Checkout(name) if row.enabled() => {
                self.waiting = true;
                self.branches_note = Some(Note::info(format!("switching the disk to {name}…")));
                Outcome::Checkout(self.project, name)
            }
            Act::AddPanels if row.enabled() => Outcome::PickPanels(self.project),
            Act::AddIoList if row.enabled() => Outcome::PickIoList(self.project),
            Act::AddDocuments if row.enabled() => Outcome::PickDocuments(self.project),
            Act::AddOffline if row.enabled() => Outcome::PickOffline(self.project),
            Act::CopyAgent if row.enabled() => self.evidence_copied(),
            Act::CreateSclb if row.enabled() => Outcome::PrepareSclb(self.project),
            // greyed: it stays selected, its reason is its hint
            _ if here => Outcome::Redraw,
            _ => Outcome::Ignored,
        }
    }

    fn choose_at(&mut self, index: usize) -> Outcome {
        match self.rows().get(index).cloned() {
            Some(row) => self.choose(row, index, true),
            None => Outcome::Ignored,
        }
    }

    /// `U Compare with upload…`: a remembered upload compares at once; none (or one no
    /// longer on disk) opens the file dialog. `Shift+U` always opens the dialog.
    fn start_upload(&mut self) -> Outcome {
        let Some(page) = self.page() else {
            return Outcome::Redraw;
        };
        let remembered = page
            .info
            .upload
            .as_deref()
            .map(PathBuf::from)
            .filter(|p| p.is_dir());
        match remembered {
            Some(upload) => self.resolve_upload(upload),
            None => Outcome::PickUpload(self.project),
        }
    }

    /// `Shift+U`: choose another upload project, whatever `upload =` remembers now.
    pub fn shift_u(&mut self) -> Outcome {
        if self.view.is_some() {
            return Outcome::Ignored;
        }
        let Some(page) = self.page() else {
            return Outcome::Ignored;
        };
        let row = page
            .rows
            .iter()
            .find(|r| r.act == Act::Run(Command::CompareUpload(page.index)));
        match row {
            Some(row) if row.enabled() => Outcome::PickUpload(self.project),
            Some(_) => Outcome::Redraw,
            None => Outcome::Ignored,
        }
    }

    /// The upload folder picked (or remembered): resolves the project's program first (the
    /// Manager selection, its only program with blocks, else the chooser), then the upload's.
    fn resolve_upload(&mut self, upload_path: PathBuf) -> Outcome {
        let Some(page) = self.page().cloned() else {
            return Outcome::Redraw;
        };
        let Some(dir) = page.info.project.path.clone() else {
            self.upload_said = Some(Note::warn(
                "the window title gave no project folder".to_string(),
            ));
            return Outcome::Redraw;
        };
        if let Some(program) = page.info.context.as_ref().and_then(|c| c.program.clone()) {
            return self.resolve_upload_for(Path::new(&dir), upload_path, program);
        }
        let programs = match upload::project_programs(Path::new(&dir)) {
            Ok(programs) => programs,
            Err(why) => return self.upload_warning(format!("upload: {why}")),
        };
        match programs.as_slice() {
            [only] => {
                let program = only.program.clone();
                self.resolve_upload_for(Path::new(&dir), upload_path, program)
            }
            [] => {
                self.upload_warning("upload: the project has no S7 program with blocks".to_string())
            }
            _ => {
                self.show_project_chooser(upload_path, programs);
                Outcome::Redraw
            }
        }
    }

    fn upload_warning(&mut self, text: String) -> Outcome {
        self.upload_said = Some(Note::warn(text));
        self.view = None;
        Outcome::Redraw
    }

    /// Several project programs with blocks and none selected in the Manager: list them for
    /// the chooser, remembering the upload already picked.
    fn show_project_chooser(&mut self, upload_path: PathBuf, programs: Vec<upload::UploadProgram>) {
        self.upload_rows = programs
            .iter()
            .enumerate()
            .take(9)
            .map(|(i, p)| Row {
                key: char::from_digit(1 + i as u32, 10).unwrap_or('1'),
                label: p.label(),
                hint: "choose the project program".into(),
                act: Act::UploadProgram(i),
                unavailable: None,
                current: false,
            })
            .collect();
        self.upload_project_programs = programs;
        self.upload_pending = Some(upload_path);
        self.upload_picks.clear();
        self.upload_note = Some(Note::info("choose the project program".to_string()));
        self.view = Some(Sub::Upload);
        self.selected = 0;
    }

    /// Resolves the upload's program for `program` of the project: one ready program returns
    /// the run, several open the upload-program chooser.
    fn resolve_upload_for(
        &mut self,
        dir: &Path,
        upload_path: PathBuf,
        program: ProgramRef,
    ) -> Outcome {
        let Some(page) = self.page().cloned() else {
            return Outcome::Redraw;
        };
        let resolved = match upload::resolve_upload_target(dir, Some(&program), &upload_path) {
            Ok(r) => r,
            Err(why) => return self.upload_warning(format!("upload: {why}")),
        };
        self.upload_said = None;
        self.upload_pending = None;
        match resolved.pick {
            UploadPick::Ready(up) => {
                self.view = None;
                let choice = UploadChoice::new(&upload_path, &resolved.project_program, &up);
                Outcome::RunUpload {
                    command: Command::CompareUpload(page.index),
                    choice,
                }
            }
            UploadPick::Choose(programs) => {
                self.upload_picks = programs
                    .iter()
                    .map(|p| UploadChoice::new(&upload_path, &resolved.project_program, p))
                    .collect();
                self.upload_rows = programs
                    .iter()
                    .enumerate()
                    .take(9)
                    .map(|(i, p)| Row {
                        key: char::from_digit(1 + i as u32, 10).unwrap_or('1'),
                        label: p.label(),
                        hint: "compare with this program".into(),
                        act: Act::UploadProgram(i),
                        unavailable: None,
                        current: false,
                    })
                    .collect();
                self.upload_note = Some(Note::info(format!(
                    "choose the upload program in {}",
                    s7daemon::util::folder_name(&upload_path)
                )));
                self.view = Some(Sub::Upload);
                self.selected = 0;
                Outcome::Redraw
            }
        }
    }

    fn choose_upload_program(&mut self, index: usize) -> Outcome {
        if let Some(choice) = self.upload_picks.get(index).cloned() {
            let Some(index) = self.page().map(|p| p.index) else {
                return Outcome::Redraw;
            };
            self.view = None;
            return Outcome::RunUpload {
                command: Command::CompareUpload(index),
                choice,
            };
        }
        if let (Some(upload_path), Some(program)) = (
            self.upload_pending.clone(),
            self.upload_project_programs
                .get(index)
                .map(|p| p.program.clone()),
        ) {
            let Some(dir) = self.page().and_then(|p| p.info.project.path.clone()) else {
                return Outcome::Redraw;
            };
            return self.resolve_upload_for(Path::new(&dir), upload_path, program);
        }
        Outcome::Redraw
    }

    /// The file dialog answered for row `U`: a chosen `.s7p` gives its project folder, an
    /// empty answer (cancel) changes nothing, a bad pick is a warning line.
    pub fn upload_picked(&mut self, picked: Result<Vec<PathBuf>, String>) -> Outcome {
        let files = match picked {
            Ok(files) => files,
            Err(why) => {
                self.upload_said = Some(Note::warn(format!("file dialog: {why}")));
                return Outcome::Redraw;
            }
        };
        let Some(file) = files.first() else {
            return Outcome::Redraw;
        };
        match upload::upload_folder_of(file) {
            Ok(folder) => self.resolve_upload(folder),
            Err(why) => {
                self.upload_said = Some(Note::warn(format!("upload: {why}")));
                Outcome::Redraw
            }
        }
    }

    /// Enter on the confirmation: check the rows and the target again, as the confirmation may
    /// have stood for minutes; a changed state is refused with its reason, not started.
    fn confirm_evidence(&mut self) -> Outcome {
        let Some(key) = self.current_key() else {
            return Outcome::Ignored;
        };
        self.evidence_rows = Vec::new();
        self.sync_evidence_rows();
        let Some(row) = self
            .evidence_rows
            .iter()
            .find(|r| r.act == Act::CreateSclb)
            .cloned()
        else {
            let why = "the project has a .sclb already".to_string();
            self.refuse_confirm(&key, why);
            return Outcome::Redraw;
        };
        if !row.enabled() {
            let why = row.unavailable.unwrap_or(row.hint);
            self.refuse_confirm(&key, why);
            return Outcome::Redraw;
        }
        if let Some(Confirm::Create { path, .. }) = self.evidence.confirm.clone()
            && Path::new(&path).exists()
        {
            self.refuse_confirm(&key, format!("{path} exists; not replaced"));
            return Outcome::Redraw;
        }
        if let Some(Confirm::Link { path }) = self.evidence.confirm.clone()
            && !Path::new(&path).exists()
        {
            self.refuse_confirm(&key, format!("{path} is gone; not linked"));
            return Outcome::Redraw;
        }
        Outcome::ConfirmSclb(self.project)
    }

    fn refuse_confirm(&mut self, key: &str, why: String) {
        self.evidence.confirm = None;
        self.change_evidence(key, |ev| ev.said = Some(why));
    }

    pub fn press(&mut self, key: Key) -> Outcome {
        if self.view == Some(Sub::Evidence) && self.evidence.confirm.is_some() {
            return match key {
                Key::Enter => self.confirm_evidence(),
                Key::Esc | Key::Left => {
                    self.evidence.confirm = None;
                    if let Some(key) = self.current_key() {
                        self.remember_current(&key);
                    }
                    self.sync_evidence_rows();
                    Outcome::Redraw
                }
                _ => Outcome::Ignored,
            };
        }
        if self.view.is_none() && key == Key::Esc && self.page().is_some_and(|p| p.report.is_some())
        {
            return Outcome::DismissReport;
        }
        let n = self.rows().len();
        match key {
            Key::Left | Key::Esc if self.view.is_some() => return self.back(),
            Key::Esc => return Outcome::Hide,
            _ if n == 0 => return Outcome::Ignored,
            _ => {}
        }
        match key {
            Key::Up => {
                self.selected = (self.selected + n - 1) % n;
                Outcome::Redraw
            }
            Key::Down => {
                self.selected = (self.selected + 1) % n;
                Outcome::Redraw
            }
            Key::Enter => self.choose_at(self.selected.min(n - 1)),
            Key::Right
                if self
                    .rows()
                    .get(self.selected)
                    .is_some_and(|r| matches!(r.act, Act::Open(_))) =>
            {
                self.choose_at(self.selected)
            }
            Key::Tab if self.pages.len() > 1 => {
                self.project = (self.project + 1) % self.pages.len();
                self.view = None;
                self.waiting = false;
                self.selected = first_enabled(self.rows());
                Outcome::Redraw
            }
            Key::Char(c) => self.letter(c),
            _ => Outcome::Ignored,
        }
    }

    fn letter(&mut self, c: char) -> Outcome {
        if let Some(i) = self.rows().iter().position(|r| r.key == c) {
            return self.choose_at(i);
        }
        // a row of the other page: letters both ways (O, S, Q from the menu), and from the
        // main page the digits 4, 7 and 8 that moved into More keep doing what they did
        let other = match (self.page(), self.view) {
            (Some(p), None) => &p.more,
            (Some(p), Some(Sub::More)) => &p.rows,
            _ => return Outcome::Ignored,
        };
        let allowed = c.is_ascii_alphabetic() || (self.view.is_none() && c.is_ascii_digit());
        match other.iter().find(|r| r.key == c && allowed).cloned() {
            Some(row) => self.choose(row, 0, false),
            None => Outcome::Ignored,
        }
    }

    /// The pointer moved over row `index`: it is selected.
    pub fn hover(&mut self, index: usize) -> Outcome {
        if index < self.rows().len() && index != self.selected && !self.waiting {
            self.selected = index;
            Outcome::Redraw
        } else {
            Outcome::Ignored
        }
    }

    /// A click on row `index`: as its key.
    pub fn click(&mut self, index: usize) -> Outcome {
        self.choose_at(index)
    }

    /// A click on the sync folder's line: `O Open sync folder`, when it can run.
    pub fn open_folder(&mut self) -> Outcome {
        let open = self
            .page()
            .and_then(|p| p.more.iter().find(|r| r.key == 'O' && r.enabled()).cloned());
        match open {
            Some(row) => self.choose(row, 0, false),
            None => Outcome::Ignored,
        }
    }

    /// The branch page of `project` read (`Err`: why not); kept only while it is still shown.
    pub fn branches_read(
        &mut self,
        project: usize,
        read: Result<(Vec<Row>, Option<Note>), String>,
    ) -> Outcome {
        if project != self.project || self.view != Some(Sub::Branches) {
            return Outcome::Ignored;
        }
        let (rows, note) = match read {
            Ok(r) => r,
            Err(e) => (Vec::new(), Some(Note::warn(e))),
        };
        self.selected = rows.iter().position(|r| r.current).unwrap_or(0);
        self.branches = rows;
        self.branches_note = note;
        Outcome::Redraw
    }

    fn evidence_copied(&mut self) -> Outcome {
        match self.evidence.sclb.as_deref() {
            Some(sclb) => Outcome::CopyAgent(evidence::agent_line(sclb)),
            None => Outcome::Ignored,
        }
    }

    /// Marks an evidence operation as running for `key`; refuses a second one beside it.
    pub fn begin_evidence(&mut self, key: &str, what: &str) -> Result<(), String> {
        if self.evidence_busy_any().is_some() {
            return Err("wait: busy".into());
        }
        if let Some(page) = self.pages.iter().find(|p| project_key(p) == key)
            && page.busy.running.is_some()
        {
            return Err("wait: busy".into());
        }
        self.change_evidence(key, |ev| {
            ev.confirm = None;
            ev.busy = Some(what.to_string());
            ev.said = None;
        });
        Ok(())
    }

    /// Refuses a start of row N with its reason, clearing the confirmation.
    pub fn evidence_refused(&mut self, key: &str, why: &str) -> Outcome {
        let shown = self.showing_evidence(key);
        self.change_evidence(key, |ev| {
            ev.confirm = None;
            ev.said = Some(why.to_string());
        });
        if shown {
            Outcome::Redraw
        } else {
            Outcome::Ignored
        }
    }

    /// The evidence lists read for `key` (`Err`: why not); kept for its project's next show.
    pub fn evidence_loaded(&mut self, key: &str, read: Result<EvidenceLists, String>) -> Outcome {
        let shown = self.showing_evidence(key);
        self.change_evidence(key, |ev| {
            ev.loading = false;
            ev.loaded = true;
            match read {
                Ok(lists) => {
                    ev.panels = lists.panels;
                    ev.io_lists = lists.io_lists;
                    ev.documents = lists.documents;
                    ev.load_error = None;
                }
                Err(why) => ev.load_error = Some(why),
            }
        });
        if shown {
            Outcome::Redraw
        } else {
            Outcome::Ignored
        }
    }

    /// What the add of panel files made: the lines stay on the page, the notice once, the panels
    /// read again.
    pub fn evidence_added(&mut self, key: &str, out: AddOutcome) -> Outcome {
        let shown = self.showing_evidence(key);
        self.change_evidence(key, |ev| {
            ev.busy = None;
            ev.loaded = true;
            ev.loading = false;
            ev.results = out.lines;
            ev.extra_results.clear();
            if out.added {
                ev.notice = true;
            }
            ev.export_error = out.export_error;
            if let Some(panels) = out.panels {
                ev.panels = panels;
                ev.load_error = None;
            }
            if let Some(e) = out.list_error {
                ev.load_error = Some(e);
            }
        });
        if shown {
            Outcome::Redraw
        } else {
            Outcome::Ignored
        }
    }

    /// What an IO list, document or offline-project operation left: its result lines, the
    /// lists read again, a failed export and what failed to read.
    pub fn evidence_extra_added(&mut self, key: &str, out: ExtraOutcome) -> Outcome {
        let shown = self.showing_evidence(key);
        self.change_evidence(key, |ev| {
            ev.busy = None;
            ev.loaded = true;
            ev.loading = false;
            ev.extra_results = out.lines;
            ev.results.clear();
            ev.notice = false;
            ev.export_error = out.export_error;
            if let Some(lists) = out.lists {
                ev.panels = lists.panels;
                ev.io_lists = lists.io_lists;
                ev.documents = lists.documents;
                ev.load_error = None;
            }
            if let Some(e) = out.list_error {
                ev.load_error = Some(e);
            }
        });
        if shown {
            Outcome::Redraw
        } else {
            Outcome::Ignored
        }
    }

    /// A line the evidence page of `key` says.
    pub fn evidence_said_key(&mut self, key: &str, text: &str) -> Outcome {
        let shown = self.showing_evidence(key);
        self.change_evidence(key, |ev| ev.said = Some(text.to_string()));
        if shown {
            Outcome::Redraw
        } else {
            Outcome::Ignored
        }
    }

    /// A line the evidence page shown says (the clipboard got the agent's line).
    pub fn evidence_said(&mut self, text: &str) -> Outcome {
        let Some(key) = self.current_key() else {
            return Outcome::Ignored;
        };
        self.evidence_said_key(&key, text)
    }

    /// Row N's check: ask to create the `.sclb`, or offer to link the existing one; an existing
    /// file of another project or one that cannot be read is said on the page.
    pub fn evidence_prepared(&mut self, key: &str, result: Result<Prepare, String>) -> Outcome {
        let shown = self.showing_evidence(key);
        let folder = self
            .pages
            .iter()
            .find(|p| project_key(p) == key)
            .and_then(|p| p.info.project.path.clone())
            .unwrap_or_else(|| key.to_string());
        self.change_evidence(key, |ev| {
            ev.busy = None;
            match result {
                Ok(Prepare::Create { path }) => {
                    ev.confirm = Some(Confirm::Create {
                        path,
                        project: folder,
                    });
                }
                Ok(Prepare::Link { path }) => {
                    ev.confirm = Some(Confirm::Link { path });
                }
                Err(why) => {
                    ev.confirm = None;
                    ev.said = Some(why);
                }
            }
        });
        if shown {
            Outcome::Redraw
        } else {
            Outcome::Ignored
        }
    }

    /// Row N's action ended: on success `sclb =` is linked (the page shows it and its panels);
    /// on failure nothing stays and the page says why.
    pub fn evidence_linked(
        &mut self,
        key: &str,
        result: Result<(String, Option<Vec<evidence::Kept>>), String>,
    ) -> Outcome {
        let shown = self.showing_evidence(key);
        let mut linked: Option<String> = None;
        self.change_evidence(key, |ev| {
            ev.busy = None;
            match result {
                Ok((path, panels)) => {
                    linked = Some(path.clone());
                    ev.sclb = Some(path.clone());
                    ev.loaded = true;
                    ev.loading = false;
                    ev.load_error = None;
                    if let Some(panels) = panels {
                        ev.panels = panels;
                    }
                    ev.said = Some(format!("linked {}", evidence::sclb_name(&path)));
                }
                Err(why) => ev.said = Some(why),
            }
        });
        if let Some(path) = linked {
            for page in &mut self.pages {
                if project_key(page) == key {
                    page.info.sclb = Some(path.clone());
                }
            }
            self.overlay_rows();
            if shown {
                self.sync_evidence_rows();
            }
        }
        if shown {
            Outcome::Redraw
        } else {
            Outcome::Ignored
        }
    }

    /// A checkout ended: the project's page made again (`page`, when its state was read), the
    /// branches read again, `said` what happened over them.
    pub fn switched(
        &mut self,
        project: usize,
        page: Option<Page>,
        read: Result<(Vec<Row>, Option<Note>), String>,
        said: Note,
    ) -> Outcome {
        if let Some(p) = page {
            let busy = p.busy.clone();
            if let Some(slot) = self.pages.get_mut(project) {
                *slot = p;
            }
            if let Some(base) = self.base_busy.get_mut(project) {
                *base = busy;
            }
            self.overlay_rows();
        }
        if project != self.project || self.view != Some(Sub::Branches) {
            return Outcome::Redraw;
        }
        self.waiting = false;
        self.branches_read(project, read);
        // what the switch said first, the branches' own line (uncommitted, detached) after it
        self.branches_note = Some(match self.branches_note.take() {
            Some(n) => Note {
                text: format!("{}; {}", said.text, n.text),
                warn: said.warn || n.warn,
            },
            None => said,
        });
        Outcome::Redraw
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use s7daemon::desktop::branches::Branches;
    use s7daemon::desktop::menu::{Action, Busy, ProjectInfo, RunResult};
    use s7daemon::desktop::quick;
    use s7daemon::desktop::title::ProjectRef;

    fn info(name: &str, changed: usize) -> ProjectInfo {
        ProjectInfo {
            project: ProjectRef {
                name: name.into(),
                path: Some(format!(r"C:\p\{name}")),
                online: false,
            },
            sync: Some(format!(r"C:\p\{name}-s7sync")),
            status: "main".into(),
            branch: "main".into(),
            changed,
            synced: true,
            context: None,
            freshness: Default::default(),
            sclb: None,
            sclbench: None,
            build: None,
            upload: None,
        }
    }

    fn nav(changed: usize) -> Nav {
        let (pages, first) = quick::pages(
            &[info("a", changed), info("b", 0)],
            Some(0),
            &Busy::default(),
            true,
        );
        let settings = quick::settings_rows(&quick::Settings {
            ini: r"C:\bin\s7daemon.ini".into(),
            config: Default::default(),
            hotkey_problem: None,
            reloaded: None,
            sclbench: Ok(PathBuf::from(r"C:\bin\sclbench.exe")),
        });
        Nav::new(pages, first)
            .with_settings(settings, Some(Note::info("ini")))
            .with_sclbench(Ok(PathBuf::from(r"C:\bin\sclbench.exe")))
    }

    #[test]
    fn a_failed_runs_line_leaves_enter_to_the_row_and_goes_with_esc() {
        let i = info("a", 0);
        let report = r"C:\p\a-s7sync\reports\import-1.txt";
        let busy = Busy {
            result: Some(RunResult {
                what: "Import of a".into(),
                ok: false,
                text: "fc100: line 1: Unknown identifier\nClick for the report.".into(),
                project: Some(i.project.key()),
                open: Some(report.into()),
            }),
            ..Busy::default()
        };
        let (pages, first) = quick::pages(&[i], Some(0), &busy, false);
        assert_eq!(pages[0].report.as_deref(), Some(report));
        assert!(pages[0].note.as_deref().unwrap().contains("fc100: line 1"));
        let mut n = Nav::new(pages, first).with_sclbench(Ok(PathBuf::from(r"C:\bin\sclbench.exe")));
        assert_eq!(n.press(Key::Esc), Outcome::DismissReport);
        assert!(matches!(n.press(Key::Enter), Outcome::Run(_)));
        n.pages[0].report = None;
        assert_eq!(n.press(Key::Esc), Outcome::Hide);
    }
    #[test]
    fn no_project_page() {
        let (pages, first) = quick::pages(&[], None, &Busy::default(), false);
        let mut n = Nav::new(pages, first);
        assert_eq!(key(&n), '8');
        assert_eq!(n.press(Key::Down), Outcome::Redraw);
        assert_eq!(n.click(1), Outcome::Run(Command::Quit));
        assert_eq!(n.press(Key::Char('Q')), Outcome::Run(Command::Quit));
        assert_eq!(n.press(Key::Char('8')), Outcome::Redraw);
        assert_eq!(n.view, Some(Sub::Settings));
        assert_eq!(n.press(Key::Left), Outcome::Redraw);
        assert_eq!((n.view, key(&n)), (None, '8'));
        // no More page, no branches, no folder to open
        assert_eq!(n.press(Key::Char('0')), Outcome::Ignored);
        assert_eq!(n.open_folder(), Outcome::Ignored);
    }

    fn key(n: &Nav) -> char {
        n.rows()[n.selected].key
    }

    #[test]
    fn key_names() {
        let table = [
            ("1", Some(Key::Char('1'))),
            ("o", Some(Key::Char('O'))),
            ("escape", Some(Key::Esc)),
            ("enter", Some(Key::Enter)),
            ("f5", None),
            ("-", None),
        ];
        for (name, want) in table {
            assert_eq!(Key::from_name(name), want, "{name}");
        }
    }

    #[test]
    fn digits_letters_and_greyed_rows() {
        // nothing changed: 1 is greyed, the first enabled row (2) is selected
        let mut n = nav(0);
        assert_eq!(key(&n), '2');
        assert_eq!(n.press(Key::Char('1')), Outcome::Redraw);
        assert_eq!(key(&n), '1');
        assert_eq!(
            n.press(Key::Char('2')),
            Outcome::Run(Command::Run(0, Action::Export))
        );
        assert_eq!(
            n.press(Key::Char('3')),
            Outcome::Run(Command::Run(0, Action::Compare))
        );
        // 6 compares with the CPU (read-only), enabled on an open project
        assert_eq!(
            n.press(Key::Char('6')),
            Outcome::Run(Command::Run(0, Action::OnlineCompare))
        );
        assert_eq!(key(&n), '6');
        n.press(Key::Down);
        assert_eq!(key(&n), 'U');
        n.press(Key::Down);
        assert_eq!(key(&n), '9');
        n.press(Key::Down);
        assert_eq!(key(&n), '0');
        n.press(Key::Up);
        // O and Q live on the second page and run from the first, as the Win32 mnemonics do
        assert_eq!(
            n.press(Key::Char('O')),
            Outcome::Run(Command::Run(0, Action::OpenSync))
        );
        assert_eq!(n.press(Key::Char('Q')), Outcome::Run(Command::Quit));
        assert_eq!(n.press(Key::Char('Z')), Outcome::Ignored);
        // 4, 7 and 8 moved into More but their digits on the main page go on doing what they did
        assert_eq!(
            n.press(Key::Char('7')),
            Outcome::Run(Command::Run(0, Action::OpenGit))
        );
        assert_eq!(n.press(Key::Char('8')), Outcome::Redraw);
        assert_eq!(n.view, Some(Sub::Settings));
        assert_eq!(n.press(Key::Esc), Outcome::Redraw);
        assert_eq!((n.view, key(&n)), (Some(Sub::More), '8'));
        assert_eq!(n.press(Key::Esc), Outcome::Redraw);
        assert_eq!(n.view, None);
        assert_eq!(n.press(Key::Char('4')), Outcome::LoadBranches(0));
        assert_eq!(n.view, Some(Sub::Branches));
        assert_eq!(n.press(Key::Esc), Outcome::Redraw);
        assert_eq!((n.view, key(&n)), (Some(Sub::More), '4'));
        assert_eq!(n.press(Key::Esc), Outcome::Redraw);
        assert_eq!(n.view, None);
        assert_eq!(n.press(Key::Esc), Outcome::Hide);
    }

    #[test]
    fn arrows_pages_and_projects() {
        let mut n = nav(2);
        assert_eq!(n.selected, 0);
        n.press(Key::Up);
        assert_eq!(key(&n), '0');
        assert_eq!(n.press(Key::Right), Outcome::Redraw);
        assert_eq!(n.view, Some(Sub::More));
        // More keeps 4, 7, 8, E, O and Q
        assert_eq!(key(&n), '4');
        n.press(Key::Down);
        n.press(Key::Down);
        n.press(Key::Down);
        n.press(Key::Down);
        n.press(Key::Down);
        assert_eq!(key(&n), 'Q');
        assert_eq!(n.press(Key::Enter), Outcome::Run(Command::Quit));
        // a digit of the first page is not a letter: not run from the second
        assert_eq!(n.press(Key::Char('2')), Outcome::Ignored);
        assert_eq!(n.press(Key::Esc), Outcome::Redraw);
        assert_eq!(n.view, None);
        assert_eq!(key(&n), '0');
        assert_eq!(
            n.press(Key::Char('1')),
            Outcome::Run(Command::Run(0, Action::Import))
        );
        assert_eq!(n.press(Key::Tab), Outcome::Redraw);
        assert_eq!(n.project, 1);
        assert_eq!(
            n.press(Key::Char('5')),
            Outcome::Run(Command::Run(1, Action::Commit))
        );
        let mut empty = Nav::new(Vec::new(), 3);
        assert_eq!(empty.press(Key::Char('1')), Outcome::Ignored);
        assert_eq!(empty.press(Key::Esc), Outcome::Hide);
    }

    #[test]
    fn mouse_and_keys_share_the_selection() {
        let mut n = nav(2);
        // the pointer over 6, then a key goes on from there
        assert_eq!(n.hover(4), Outcome::Redraw);
        assert_eq!(key(&n), '6');
        assert_eq!(n.hover(4), Outcome::Ignored);
        n.press(Key::Down);
        assert_eq!(key(&n), 'U');
        assert_eq!(n.hover(99), Outcome::Ignored);
        // a click on 6 compares with the CPU, as its key does
        assert_eq!(
            n.click(4),
            Outcome::Run(Command::Run(0, Action::OnlineCompare))
        );
        assert_eq!(key(&n), '6');
        assert_eq!(n.click(0), Outcome::Run(Command::Run(0, Action::Import)));
        assert_eq!(n.click(42), Outcome::Ignored);
        // 0 More by a click, ← back by a click
        assert_eq!(n.click(7), Outcome::Redraw);
        assert_eq!(n.view, Some(Sub::More));
        assert_eq!(n.back(), Outcome::Redraw);
        assert_eq!((n.view, key(&n)), (None, '0'));
        assert_eq!(n.back(), Outcome::Ignored);
        assert_eq!(
            n.open_folder(),
            Outcome::Run(Command::Run(0, Action::OpenSync))
        );
    }

    #[test]
    fn upload_row_picks_once_or_asks_for_a_missing_upload() {
        let mut n = nav(0);
        // no upload remembered: U opens the file dialog; Shift+U opens it too
        assert_eq!(n.press(Key::Char('U')), Outcome::PickUpload(0));
        assert_eq!(n.shift_u(), Outcome::PickUpload(0));
        assert_eq!(n.upload_picked(Ok(Vec::new())), Outcome::Redraw);
        let tmp = std::env::temp_dir().join(format!("s7nav-upload-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let txt = tmp.join("not.zip");
        std::fs::write(&txt, b"x").unwrap();
        assert_eq!(n.upload_picked(Ok(vec![txt])), Outcome::Redraw);
        assert!(n.note().unwrap().text.starts_with("upload:"));
        // a picked .s7p whose folder is no readable project is a warning, not a run
        let upload = tmp.join("upl_PLC1");
        std::fs::create_dir_all(&upload).unwrap();
        let s7p = upload.join("upl_PLC1.s7p");
        std::fs::write(&s7p, b"x").unwrap();
        assert_eq!(n.upload_picked(Ok(vec![s7p])), Outcome::Redraw);
        assert!(n.note().unwrap().text.starts_with("upload:"));
        // a remembered folder that still exists is tried at once; a missing one opens the picker
        n.pages[0].info.upload = Some(upload.display().to_string());
        assert_eq!(n.press(Key::Char('U')), Outcome::Redraw);
        assert!(n.note().unwrap().text.starts_with("upload:"));
        n.pages[0].info.upload = Some(tmp.join("gone").display().to_string());
        assert_eq!(n.press(Key::Char('U')), Outcome::PickUpload(0));
        assert_eq!(n.shift_u(), Outcome::PickUpload(0));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn branch_page() {
        let mut n = nav(0);
        assert_eq!(n.press(Key::Char('4')), Outcome::LoadBranches(0));
        assert_eq!(n.view, Some(Sub::Branches));
        assert!(n.rows().is_empty());
        assert_eq!(n.note(), Some(Note::info("reading the branches…")));
        // nothing to choose while it reads; Esc still goes back
        assert_eq!(n.press(Key::Enter), Outcome::Ignored);
        let b = Branches {
            current: Some("main".into()),
            names: vec!["feature".into(), "main".into()],
            uncommitted: Vec::new(),
        };
        let read = || Ok(quick::branch_rows(&b, &Busy::default()));
        // a page left meanwhile keeps nothing
        assert_eq!(n.branches_read(1, read()), Outcome::Ignored);
        assert_eq!(n.branches_read(0, read()), Outcome::Redraw);
        assert_eq!(n.note(), None);
        // the branch on disk selected first
        assert_eq!((key(&n), n.rows()[n.selected].current), ('2', true));
        assert_eq!(n.press(Key::Char('2')), Outcome::Redraw);
        assert_eq!(n.click(0), Outcome::Checkout(0, "feature".into()));
        // while it runs, the rows wait
        assert_eq!(n.press(Key::Char('1')), Outcome::Ignored);
        assert_eq!(n.hover(1), Outcome::Ignored);
        let after = Branches {
            current: Some("feature".into()),
            ..b.clone()
        };
        let mut page = n.pages[0].clone();
        page.changed = "changed: disk 3".into();
        assert_eq!(
            n.switched(
                0,
                Some(page),
                Ok(quick::branch_rows(&after, &Busy::default())),
                Note::info("switched to feature")
            ),
            Outcome::Redraw
        );
        assert_eq!(n.pages[0].changed, "changed: disk 3");
        assert_eq!(n.note(), Some(Note::info("switched to feature")));
        assert_eq!(key(&n), '1');
        assert!(n.rows()[0].current);
        assert_eq!(n.press(Key::Left), Outcome::Redraw);
        assert_eq!((n.view, key(&n)), (Some(Sub::More), '4'));
        // a read that failed: its reason over an empty page
        n.press(Key::Char('4'));
        assert_eq!(n.branches_read(0, Err("no git".into())), Outcome::Redraw);
        assert_eq!(n.note(), Some(Note::warn("no git")));
    }

    #[test]
    fn settings_page() {
        let mut n = nav(0);
        // 8 from the main page opens the settings page (the row is in More)
        assert_eq!(n.press(Key::Char('8')), Outcome::Redraw);
        assert_eq!(n.view, Some(Sub::Settings));
        assert_eq!(n.note(), Some(Note::info("ini")));
        assert_eq!(key(&n), '1');
        assert_eq!(n.press(Key::Char('1')), Outcome::Run(Command::OpenSettings));
        assert_eq!(
            n.press(Key::Char('8')),
            Outcome::Run(Command::ReloadSettings)
        );
        // no letter of the menu's pages from here
        assert_eq!(n.press(Key::Char('Q')), Outcome::Ignored);
        assert_eq!(n.press(Key::Esc), Outcome::Redraw);
        // back goes to More, the row that opened the page selected
        assert_eq!((n.view, key(&n)), (Some(Sub::More), '8'));
        // Tab from a page: the next project's menu
        n.press(Key::Char('8'));
        assert_eq!(n.view, Some(Sub::Settings));
        assert_eq!(n.press(Key::Tab), Outcome::Redraw);
        assert_eq!((n.project, n.view), (1, None));
    }

    #[test]
    fn refresh_keeps_the_page_of_the_same_projects() {
        let mut n = nav(0);
        n.press(Key::Char('8'));
        assert_eq!(n.view, Some(Sub::Settings));
        n.hover(3);
        let again = |changed| {
            quick::pages(
                &[info("a", changed), info("b", 0)],
                Some(0),
                &Busy::default(),
                true,
            )
        };
        // a state read while the settings show: the page and the selection stay
        let (pages, first) = again(2);
        n.refresh(pages, first);
        assert_eq!((n.view, n.selected), (Some(Sub::Settings), 3));
        assert_eq!(n.pages[0].info.changed, 2);
        // other projects: the menu again, the settings still there
        let (pages, first) = quick::pages(&[info("c", 0)], Some(0), &Busy::default(), true);
        n.refresh(pages, first);
        assert_eq!((n.project, n.view), (0, None));
        n.press(Key::Char('8'));
        assert_eq!(n.view, Some(Sub::Settings));
        assert_eq!(n.note(), Some(Note::info("ini")));
        // 8 Reload: the rows again, the line says what it said; a later refresh keeps that line
        let rows = n.settings.clone();
        n.settings_again(rows.clone(), Some(Note::info("read again: hotkey Alt+Q")));
        assert_eq!(n.note(), Some(Note::info("read again: hotkey Alt+Q")));
        n.settings_again(rows, None);
        assert_eq!(n.note(), Some(Note::info("read again: hotkey Alt+Q")));
        assert_eq!(n.view, Some(Sub::Settings));
    }

    #[test]
    fn a_runs_line_follows_it() {
        let busy = Busy {
            running: Some("Compare of a".into()),
            ..Busy::default()
        };
        let (pages, first) = quick::pages(&[info("a", 0)], Some(0), &busy, true);
        let mut n = Nav::new(pages, first);
        n.running("running: Compare of a · git · 3 s");
        assert_eq!(
            n.pages[0].note.as_deref(),
            Some("running: Compare of a · git · 3 s")
        );
    }

    #[test]
    fn a_commit_prompt_edits_trims_and_rejects_empty_text() {
        let mut p = CommitPrompt::new("sync: plant");
        assert_eq!(p.message(), Some("sync: plant"));
        while !p.value.is_empty() {
            p.backspace();
        }
        assert_eq!(p.message(), None);
        p.insert(' ');
        assert_eq!(p.message(), None);
        p.insert('x');
        p.insert('\n');
        assert_eq!(p.value, " x");
        assert_eq!(p.message(), Some("x"));
        let spaced = CommitPrompt::new("  fix plant  ");
        assert_eq!(spaced.message(), Some("fix plant"));
    }

    #[test]
    fn an_ok_result_is_an_information_line() {
        let mut n = nav(0);
        let mut page = n.pages[0].clone();
        page.note = Some("ok: Export of plant · written 3".into());
        n.refresh(vec![page], 0);
        assert_eq!(
            n.note(),
            Some(Note::info("ok: Export of plant · written 3"))
        );
    }

    #[test]
    fn evidence_page_flows() {
        let mut n = nav(0);
        let a = n.evidence_key(0).unwrap();
        let b = n.evidence_key(1).unwrap();
        // E in More opens the page; without a .sclb no list is read
        assert_eq!(n.press(Key::Char('0')), Outcome::Redraw);
        assert_eq!(n.view, Some(Sub::More));
        assert_eq!(n.press(Key::Char('E')), Outcome::Redraw);
        assert_eq!(n.view, Some(Sub::Evidence));
        assert_eq!(n.evidence.header_line(), "nothing yet · no .sclb linked");
        let keys: String = n.rows().iter().map(|r| r.key).collect();
        assert_eq!(keys, "AIDOCN");
        for row in &n.rows()[..5] {
            assert_eq!(row.hint, "no .sclb linked", "{}", row.key);
        }
        assert!(n.rows()[5].enabled());
        // back returns to More, E selected
        assert_eq!(n.press(Key::Esc), Outcome::Redraw);
        assert_eq!((n.view, key(&n)), (Some(Sub::More), 'E'));
        // C copies the line for an agent when there is a .sclb
        n.pages[0].info.sclb = Some(r"D:\S7\plant.sclb".into());
        assert_eq!(n.press(Key::Char('E')), Outcome::LoadEvidence(0));
        assert_eq!(n.view, Some(Sub::Evidence));
        assert_eq!(
            n.press(Key::Char('C')),
            Outcome::CopyAgent(s7daemon::desktop::evidence::agent_line(r"D:\S7\plant.sclb"))
        );
        // the evidence lists read: the first line says what is kept
        let kept = vec![s7daemon::desktop::evidence::Kept {
            name: "line1".into(),
            device: "PanelOne".into(),
            date: "2026-12-19".into(),
        }];
        let lists = s7daemon::desktop::evidence::EvidenceLists {
            panels: kept.clone(),
            ..Default::default()
        };
        assert_eq!(n.evidence_loaded(&b, Ok(lists.clone())), Outcome::Ignored);
        assert_eq!(n.evidence_loaded(&a, Ok(lists)), Outcome::Redraw);
        assert_eq!(n.evidence.header_line(), "1 HMI panel · plant.sclb");
        assert_eq!(n.rows().len(), 5);
        // A picks files (the dialog); an add keeps its lines and the notice on the page
        assert_eq!(n.press(Key::Char('A')), Outcome::PickPanels(0));
        assert_eq!(n.press(Key::Char('I')), Outcome::PickIoList(0));
        assert_eq!(n.press(Key::Char('D')), Outcome::PickDocuments(0));
        assert_eq!(n.press(Key::Char('O')), Outcome::PickOffline(0));
        let out = s7daemon::desktop::evidence::AddOutcome {
            lines: vec![s7daemon::desktop::evidence::AddLine::Kept {
                replaced: false,
                name: "line2".into(),
                format: "hmi-panel".into(),
                device: "PanelTwo".into(),
                tags: 3,
                connections: 1,
            }],
            added: true,
            export_error: None,
            panels: Some(kept),
            list_error: None,
        };
        assert_eq!(n.evidence_added(&a, out), Outcome::Redraw);
        assert_eq!(n.evidence.results.len(), 1);
        assert!(n.evidence.notice);
        assert_eq!(n.rows().len(), 5);

        // without a .sclb, row N asks first: Enter confirms, Esc cancels, and a failure says so
        n.pages[0].info.sclb = None;
        n.evidence_memory.clear();
        n.press(Key::Esc);
        assert_eq!(n.press(Key::Char('E')), Outcome::Redraw);
        assert_eq!(n.press(Key::Char('N')), Outcome::PrepareSclb(0));
        assert_eq!(
            n.evidence_prepared(
                &a,
                Ok(Prepare::Create {
                    path: r"D:\S7\plant.sclb".into()
                })
            ),
            Outcome::Redraw
        );
        assert!(n.evidence.confirm.is_some());
        assert!(
            n.evidence
                .confirm
                .as_ref()
                .unwrap()
                .text()
                .contains(r"D:\S7\plant.sclb")
        );
        assert_eq!(n.press(Key::Char('A')), Outcome::Ignored);
        assert_eq!(n.press(Key::Esc), Outcome::Redraw);
        assert!(n.evidence.confirm.is_none());
        // N again, Enter: the import runs
        assert_eq!(n.press(Key::Char('N')), Outcome::PrepareSclb(0));
        n.evidence_prepared(
            &a,
            Ok(Prepare::Create {
                path: r"D:\S7\plant.sclb".into(),
            }),
        );
        assert_eq!(n.press(Key::Enter), Outcome::ConfirmSclb(0));
        // a failed create leaves the page without a .sclb and says why
        assert_eq!(n.begin_evidence(&a, "creating the .sclb"), Ok(()));
        assert_eq!(
            n.evidence_linked(&a, Err("STEP 7 not running".into())),
            Outcome::Redraw
        );
        assert!(n.evidence.sclb.is_none());
        assert_eq!(n.evidence.said.as_deref(), Some("STEP 7 not running"));
        // success links it: the page first line has it and N is gone
        assert_eq!(
            n.evidence_linked(&a, Ok((r"D:\S7\plant.sclb".into(), Some(Vec::new())))),
            Outcome::Redraw
        );
        assert_eq!(n.evidence.header_line(), "nothing yet · plant.sclb");
        let keys: String = n.rows().iter().map(|r| r.key).collect();
        assert_eq!(keys, "AIDOC");
    }

    fn evidence_out() -> AddOutcome {
        AddOutcome {
            lines: vec![s7daemon::desktop::evidence::AddLine::Kept {
                replaced: false,
                name: "line2".into(),
                format: "hmi-panel".into(),
                device: "PanelTwo".into(),
                tags: 3,
                connections: 1,
            }],
            added: true,
            export_error: None,
            panels: None,
            list_error: None,
        }
    }

    #[test]
    fn evidence_state_is_kept_by_folder_across_fill_and_refresh() {
        let mut n = nav(0);
        let a = n.evidence_key(0).unwrap();
        n.pages[0].info.sclb = Some(r"D:\S7\plant.sclb".into());
        assert_eq!(n.press(Key::Char('E')), Outcome::LoadEvidence(0));
        assert_eq!(n.begin_evidence(&a, "adding 2 panel backups"), Ok(()));
        assert_eq!(
            n.begin_evidence(&a, "adding 2 panel backups"),
            Err("wait: busy".into())
        );
        assert_eq!(n.rows()[0].hint, "wait: busy");
        // a refresh with other projects keeps project a's operation by its folder
        let (pages, first) = quick::pages(&[info("c", 0)], Some(0), &Busy::default(), true);
        n.refresh(pages, first);
        assert_eq!(n.view, None);
        let (pages, first) = quick::pages(
            &[info("a", 0), info("b", 0)],
            Some(0),
            &Busy::default(),
            true,
        );
        n.refresh(pages, first);
        assert_eq!(n.press(Key::Char('E')), Outcome::LoadEvidence(0));
        assert_eq!(n.evidence.busy.as_deref(), Some("adding 2 panel backups"));
        assert_eq!(n.rows()[0].hint, "wait: busy");
        // the result finishes while the page shows
        let out = evidence_out();
        assert_eq!(n.evidence_added(&a, out), Outcome::Redraw);
        assert_eq!(n.evidence.results.len(), 1);
        assert!(n.evidence.notice);
        let extra = s7daemon::desktop::evidence::ExtraOutcome {
            lines: vec![s7daemon::desktop::evidence::ResultLine::info(
                "io.csv: 3 rows, 2 names proposed",
            )],
            changed: true,
            export_error: None,
            lists: Some(s7daemon::desktop::evidence::EvidenceLists {
                panels: vec![],
                io_lists: vec![s7daemon::desktop::evidence::IoKept {
                    name: "io.csv".into(),
                    bytes: 120,
                    date: "2026-12-19".into(),
                }],
                documents: vec![],
            }),
            list_error: None,
        };
        assert_eq!(n.evidence_extra_added(&a, extra), Outcome::Redraw);
        assert_eq!(n.evidence.extra_results.len(), 1);
        assert_eq!(n.evidence.io_lists.len(), 1);
        assert!(n.evidence.results.is_empty());
        assert!(!n.evidence.notice);
        // hiding and showing (a new Nav fed the memory) keeps the last result
        let mut pages = quick::pages(
            &[info("a", 0), info("b", 0)],
            Some(0),
            &Busy::default(),
            true,
        )
        .0;
        pages[0].info.sclb = Some(r"D:\S7\plant.sclb".into());
        n.refill(
            pages,
            0,
            Vec::new(),
            Note::info("ini"),
            Ok(PathBuf::from(r"C:\bin\sclbench.exe")),
        );
        let mut shown = n;
        assert_eq!(shown.press(Key::Char('E')), Outcome::LoadEvidence(0));
        assert_eq!(shown.evidence.extra_results.len(), 1);
        assert!(shown.evidence.results.is_empty());
        // a completion arriving after a refresh with reordered projects goes by folder, not index
        let a = shown.evidence_key(0).unwrap();
        assert_eq!(shown.begin_evidence(&a, "creating the .sclb"), Ok(()));
        let mut reordered = quick::pages(
            &[info("b", 0), info("a", 0)],
            Some(0),
            &Busy::default(),
            true,
        )
        .0;
        reordered[1].info.sclb = Some(r"D:\S7\plant.sclb".into());
        let (_, first) = quick::pages(
            &[info("b", 0), info("a", 0)],
            Some(0),
            &Busy::default(),
            true,
        );
        shown.refresh(reordered, first);
        // currently shows project b: finishing a's create must not land on b
        let key_a = r"C:\p\a".to_string();
        assert_eq!(
            shown.evidence_linked(&key_a, Ok((r"D:\S7\plant.sclb".into(), Some(Vec::new())))),
            Outcome::Ignored
        );
        assert_eq!(shown.pages[0].info.sclb, None);
        assert_eq!(shown.press(Key::Tab), Outcome::Redraw);
        assert_eq!(shown.press(Key::Char('E')), Outcome::LoadEvidence(1));
        assert_eq!(shown.evidence.sclb.as_deref(), Some(r"D:\S7\plant.sclb"));
    }

    #[test]
    fn while_n_imports_step7_and_sync_rows_wait_and_enter_checks_again() {
        let mut n = nav(2);
        let a = n.evidence_key(0).unwrap();
        // main page rows that touch STEP 7 or the sync folder wait; 7, 8, 9, 0 stay usable
        assert_eq!(n.begin_evidence(&a, "creating the .sclb"), Ok(()));
        let row = |n: &Nav, key: char| {
            n.pages[0]
                .rows
                .iter()
                .chain(&n.pages[0].more)
                .find(|r| r.key == key)
                .unwrap()
                .clone()
        };
        for k in ['1', '2', '3', '5', '6', '4'] {
            let r = row(&n, k);
            assert!(!r.enabled(), "{k}: {r:?}");
            assert_eq!(r.hint, "wait: busy", "{k}");
        }
        for k in ['7', '8', '9', '0'] {
            assert!(row(&n, k).enabled(), "{k}");
        }
        n.pages[0].info.sclb = None;
        assert_eq!(n.press(Key::Char('E')), Outcome::Redraw);
        let keys: String = n.rows().iter().map(|r| r.key).collect();
        assert_eq!(keys, "AIDOCN");
        assert_eq!(n.rows()[0].hint, "no .sclb linked");
        assert_eq!(n.rows()[5].hint, "wait: busy");
        // a second N is refused with its reason
        assert_eq!(n.press(Key::Char('N')), Outcome::Redraw);
        assert_eq!(n.rows()[5].hint, "wait: busy");
        assert_eq!(n.press(Key::Char('A')), Outcome::Redraw);
        assert_eq!(n.evidence.said, None);

        // a confirmation that stood while another run started is refused at Enter
        let mut n3 = nav(2);
        let a3 = n3.evidence_key(0).unwrap();
        let b3 = n3.evidence_key(1).unwrap();
        assert_eq!(n3.press(Key::Char('E')), Outcome::Redraw);
        assert_eq!(n3.press(Key::Char('N')), Outcome::PrepareSclb(0));
        assert_eq!(
            n3.evidence_prepared(
                &a3,
                Ok(Prepare::Create {
                    path: r"D:\S7\plant.sclb".into()
                })
            ),
            Outcome::Redraw
        );
        assert!(n3.evidence.confirm.is_some());
        assert_eq!(n3.begin_evidence(&b3, "Compare of plant"), Ok(()));
        assert_eq!(n3.press(Key::Enter), Outcome::Redraw);
        assert!(n3.evidence.confirm.is_none());
        assert_eq!(n3.evidence.said.as_deref(), Some("wait: busy"));

        // a target that appeared meanwhile also refuses at Enter, without running
        let mut n2 = nav(0);
        let key = n2.evidence_key(0).unwrap();
        assert_eq!(n2.press(Key::Char('E')), Outcome::Redraw);
        assert_eq!(n2.press(Key::Char('N')), Outcome::PrepareSclb(0));
        let seen =
            std::env::temp_dir().join(format!("s7daemon-target-{}.sclb", std::process::id()));
        let _ = std::fs::remove_file(&seen);
        n2.evidence_prepared(
            &key,
            Ok(Prepare::Create {
                path: seen.to_string_lossy().into_owned(),
            }),
        );
        assert!(n2.evidence.confirm.is_some());
        std::fs::write(&seen, b"someone else").unwrap();
        assert_eq!(n2.press(Key::Enter), Outcome::Redraw);
        assert!(n2.evidence.confirm.is_none());
        assert_eq!(
            n2.evidence.said.as_deref(),
            Some(format!("{} exists; not replaced", seen.display()).as_str())
        );
        let _ = std::fs::remove_file(&seen);

        // a link whose file is gone is refused at Enter too
        let missing =
            std::env::temp_dir().join(format!("s7daemon-gone-{}.sclb", std::process::id()));
        let _ = std::fs::remove_file(&missing);
        n2.evidence_prepared(
            &key,
            Ok(Prepare::Link {
                path: missing.to_string_lossy().into_owned(),
            }),
        );
        assert_eq!(n2.press(Key::Enter), Outcome::Redraw);
        assert!(n2.evidence.confirm.is_none());
        assert!(
            n2.evidence
                .said
                .as_deref()
                .unwrap_or("")
                .contains("is gone; not linked")
        );
    }
}
