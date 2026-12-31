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
        if self.view.is_none() && self.rows().get(self.selected).is_some_and(|r| !r.enabled()) {
            self.selected = first_enabled(self.rows());
        }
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
        if self.view.is_none()
            && key == Key::Esc
            && self.page().is_some_and(|p| {
                p.rows
                    .iter()
                    .any(|r| r.act == Act::Run(Command::TiaCreateBack) && r.enabled())
            })
        {
            return Outcome::Run(Command::TiaCreateBack);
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
mod tests;
