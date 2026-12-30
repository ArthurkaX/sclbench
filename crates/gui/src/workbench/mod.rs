//! The window's state: the project, what is lifted so far, the selected
//! block and the text shown for it.
//!
//! Opening a project only reads its inventory; the FCs and FBs are lifted on
//! background threads, a few at a time, the selected block first, and the
//! tree fills in as results come.

mod guide;
mod guide_state;
pub mod job;
mod merge;
mod panel_diff;
mod panel_diff_window;
mod panels;
mod refresh;
pub mod shell;
mod ui;
pub mod widgets;

use crate::decl_table::DeclTable;
use crate::names::NameState;
use crate::proposals::ProposalPanel;
use crate::settings::{Pane, Settings, reindent};
use crate::summary::SummaryState;
pub use crate::tree::BlockKey;
use crate::tree::highlight::{Lang, code_editor};
use crate::tree::{
    BlockMarks, LiftMark, Marks,
    panel::{TreeEvent, TreePanel},
    source::SourcePane,
    symbols::SymbolsPane,
};
use gpui_kit::component::input::{EditorState, InputEvent, InputState};
use gpui_kit::*;
use sclbench_cli::project::view::{BlockEntry, BlockText, ProjectView, Status};
use sclbench_cli::report::pipeline::Badge;
use sclbench_s7p::{BlockType, Project};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
};

/// What the area right of the tree shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    /// What the project holds and how far the work has come.
    Summary,
    /// The selected block.
    Block,
    /// The agents' proposals waiting.
    Proposals,
    /// The run ledger of the store.
    Pipeline,
    /// Naming variants of the project side by side.
    Compare,
    /// Blind A/B voting on names.
    Ab,
    /// A source of the project's source folder, opened in the tree.
    Source,
    /// The symbol table of a program, opened in the tree.
    Symbols,
    /// The offline project against the upload, block by block.
    Merge,
}

/// How many blocks one background job lifts: small, so the selected block
/// does not wait long behind a batch already running.
const BATCH: usize = 4;

pub struct Workbench {
    pub project: Arc<ProjectView>,
    pub tree: Entity<TreePanel>,
    pub source: Entity<SourcePane>,
    pub symbols: Entity<SymbolsPane>,
    /// The project's STEP 7 tables, for the tree's programs and sources;
    /// none when they do not open again.
    tables: Option<Arc<Project>>,
    pub declarations: Entity<EditorState>,
    /// The same declarations as a table.
    pub decls: DeclTable,
    pub code: Entity<EditorState>,
    /// The STL code right of the SCL code, in [`Pane::Both`].
    pub beside: Entity<EditorState>,
    pub selected: Option<BlockKey>,
    pub view: View,
    /// The window's own focus, under every view: Ctrl+G reaches the window
    /// while nothing in the view shown has the focus.
    pub focus: FocusHandle,
    pub summary: SummaryState,
    pub summary_task: Option<Task<()>>,
    pub pipeline: crate::pipeline::PipelineState,
    pub pipeline_task: Option<Task<()>>,
    /// Redraws a reading once a second while it goes on (its bar is still).
    pub read_clock: Option<Task<()>>,
    pub chain: crate::chain::ChainPanel,
    pub naming: crate::naming_run::NamingPanel,
    pub merge: merge::MergeState,
    pub compare: Entity<crate::compare::ComparePanel>,
    pub ab: Entity<crate::ab::AbPanel>,
    pub panel: ProposalPanel,
    pub panel_task: Option<Task<()>>,
    /// The pane shown for the selected block: the remembered choice, or the
    /// STL fallback while the selected block has no SCL.
    pub pane: Pane,
    pub settings: Settings,
    /// The guide's face of the window and what its cards hold.
    pub guide: guide_state::GuideState,
    /// The panel comparison window, when open, and its background read.
    pub panel_diff: Option<Arc<panel_diff::PanelDiffState>>,
    pub panel_diff_scroll: UniformListScrollHandle,
    pub panel_diff_rail_scroll: ScrollHandle,
    pub panel_diff_detail_scroll: ScrollHandle,
    pub panel_diff_verdict_scroll: ScrollHandle,
    pub panel_diff_section_note_scroll: ScrollHandle,
    pub panel_diff_task: Option<Task<()>>,
    pub panel_diff_dialog: Option<Task<()>>,
    /// The text filter over the active comparison section's rows.
    pub panel_diff_filter: Entity<InputState>,
    _panel_diff_filter: Subscription,
    /// Variables of the selected block, the name being given, proposals.
    pub names: NameState,
    /// Per program, per entry: what the lifter made of it, `None` while it
    /// waits.
    pub statuses: Vec<Vec<Option<Status>>>,
    queue: VecDeque<BlockKey>,
    /// Blocks queued again after a change of names: an old project's result
    /// for one of them is not taken.
    requeued: HashSet<BlockKey>,
    /// Workers that have not run out of work yet.
    running: usize,
    stl: HashMap<BlockKey, BlockText>,
    _workers: Vec<Task<()>>,
    _tree: Subscription,
    /// Rereads the summary when the window regains focus and the copy changed.
    _activation: Option<Subscription>,
}

impl Workbench {
    /// The window on `project`, with block `first` open.
    pub fn new(
        project: Arc<ProjectView>,
        first: Option<BlockKey>,
        settings: Settings,
        mode: crate::guide::Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let tables = sclbench_cli::project::open_project(&project.path)
            .ok()
            .map(Arc::new);
        let info = crate::tree::read::read(&project, tables.as_deref());
        let store = project.path.clone();
        let tree = cx.new(|cx| TreePanel::new(info, store, window, cx));
        if let Some(key) = first {
            tree.update(cx, |tree, cx| tree.reveal_block(key, cx));
        }
        let tree_events = cx.subscribe_in(&tree, window, Self::on_tree);
        let source = cx.new(|cx| SourcePane::new(tables.clone(), window, cx));
        let symbols = cx.new(|_| SymbolsPane::new(project.clone()));
        let (statuses, queue) = initial_statuses(&project);
        let names = Self::name_state(&project, window, cx);
        let panel = Self::proposal_panel(window, cx);
        let panel_diff_filter =
            cx.new(|cx| InputState::new(window, cx).placeholder("Filter rows   Ctrl+F"));
        let panel_diff_filter_events =
            cx.subscribe_in(&panel_diff_filter, window, |this, _, event, _window, cx| {
                if let InputEvent::Change = event {
                    let query = this.panel_diff_filter.read(cx).value().to_string();
                    if let Some(state) = &mut this.panel_diff {
                        Arc::make_mut(state).set_filter(query);
                    }
                    cx.notify();
                }
            });
        let view = match first {
            Some(_) => View::Block,
            None => View::Summary,
        };
        let store = project.path.clone();
        let mut workbench = Workbench {
            project,
            tree,
            source,
            symbols,
            tables,
            declarations: code_editor(Lang::Scl, window, cx),
            decls: DeclTable::default(),
            code: code_editor(Lang::Scl, window, cx),
            beside: code_editor(Lang::Stl, window, cx),
            selected: None,
            view,
            focus: cx.focus_handle(),
            summary: SummaryState::default(),
            summary_task: None,
            pipeline: Default::default(),
            pipeline_task: None,
            read_clock: None,
            chain: Self::chain_panel(window, cx),
            naming: Self::naming_panel(window, cx),
            merge: Self::merge_state(window, cx),
            compare: cx.new(|cx| crate::compare::ComparePanel::new(store.clone(), window, cx)),
            ab: cx.new(|cx| crate::ab::AbPanel::new(store, window, cx)),
            panel,
            panel_task: None,
            pane: Pane::Scl,
            settings,
            guide: guide_state::GuideState::new(mode, window, cx),
            panel_diff: None,
            panel_diff_scroll: UniformListScrollHandle::new(),
            panel_diff_rail_scroll: ScrollHandle::new(),
            panel_diff_detail_scroll: ScrollHandle::new(),
            panel_diff_verdict_scroll: ScrollHandle::new(),
            panel_diff_section_note_scroll: ScrollHandle::new(),
            panel_diff_task: None,
            panel_diff_dialog: None,
            panel_diff_filter,
            _panel_diff_filter: panel_diff_filter_events,
            names,
            statuses,
            queue,
            requeued: HashSet::new(),
            running: 0,
            stl: HashMap::new(),
            _workers: Vec::new(),
            _tree: tree_events,
            _activation: None,
        };
        workbench._activation = Some(cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.copy_changed_on_focus(cx);
            }
        }));
        workbench.start_open(first, window, cx);
        workbench
    }

    fn start_open(&mut self, first: Option<BlockKey>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(key) = first {
            self.select(key, window, cx);
        }
        self.focus.focus(window, cx);
        self.start_workers(window, cx);
        self.read_summary(cx);
        self.read_pipeline(cx);
        self.init_chain(window, cx);
        self.init_naming(window, cx);
        self.init_names_form(window, cx);
        self.init_docs(window, cx);
        self.init_drift(cx);
        self.refilter(cx);
        self.push_marks(cx);
    }

    pub fn entry(&self, key: BlockKey) -> &BlockEntry {
        self.project.programs[key.program].entry_at(key.entry)
    }

    pub fn status(&self, key: BlockKey) -> Option<&Status> {
        self.statuses[key.program][key.entry].as_ref()
    }

    /// Opens block `key`; the block already shown changes nothing. A block
    /// still waiting goes to the front of the lifter's queue.
    pub(crate) fn select(&mut self, key: BlockKey, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected == Some(key) {
            return;
        }
        self.selected = Some(key);
        if let Some(at) = self.queue.iter().position(|k| *k == key) {
            self.queue.remove(at);
            self.queue.push_front(key);
        }
        self.pane = self.pane_for(key);
        self.names.target = None;
        self.read_vars();
        let block = self.entry(key).name.clone();
        self.compare
            .update(cx, |compare, cx| compare.set_block(Some(block), cx));
        self.show(window, cx);
        if self.panel.this_block {
            self.refilter(cx);
        }
    }

    /// Shows `view` and hands it the keys: A/B's letters to its card, the
    /// rest to the window, as what had the focus may have gone with the view
    /// it was in (Ctrl+G then reached nothing).
    pub fn show_view(&mut self, view: View, window: &mut Window, cx: &mut Context<Self>) {
        self.view = view;
        match view {
            View::Ab => self.ab.update(cx, |ab, cx| ab.focus(window, cx)),
            _ => self.focus.focus(window, cx),
        }
        cx.notify();
    }

    /// Opens block `key` in the tree and the block view.
    pub fn open_block(&mut self, key: BlockKey, window: &mut Window, cx: &mut Context<Self>) {
        self.reveal(key, cx);
        self.view = View::Block;
        self.select(key, window, cx);
        cx.notify();
    }

    pub(crate) fn reveal(&mut self, key: BlockKey, cx: &mut Context<Self>) {
        self.tree.update(cx, |tree, cx| tree.reveal_block(key, cx));
    }

    /// SCL for what is lifted or still lifting, STL for the rest.
    fn natural_pane(&self, key: BlockKey) -> Pane {
        match self.status(key) {
            None | Some(Status::Lifted(_)) => Pane::Scl,
            Some(_) => Pane::Stl,
        }
    }

    /// The pane shown for `key`: the remembered choice, falling back to STL
    /// for display when the block has no SCL, without changing that choice.
    fn pane_for(&self, key: BlockKey) -> Pane {
        pane_for(self.settings.pane, self.natural_pane(key))
    }

    /// Takes and saves new settings; the text shown follows them.
    pub fn set(&mut self, settings: Settings, window: &mut Window, cx: &mut Context<Self>) {
        if settings.theme != self.settings.theme {
            crate::settings::apply_theme(settings.theme, window, cx);
        }
        let indent = settings.indent != self.settings.indent;
        // The pane choice has its own setter; a stale settings popover does
        // not revert it.
        let pane = self.settings.pane;
        self.settings = settings;
        self.settings.pane = pane;
        if let Err(error) = self.settings.save() {
            eprintln!("settings not saved: {error}");
        }
        if indent {
            self.show(window, cx);
        }
        cx.notify();
    }

    pub fn show_pane(&mut self, pane: Pane, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.pane != pane {
            self.settings.pane = pane;
            if let Err(error) = self.settings.save() {
                eprintln!("settings not saved: {error}");
            }
        }
        self.pane = match self.selected {
            Some(key) => self.pane_for(key),
            None => pane,
        };
        self.show(window, cx);
    }

    /// Puts the text of the selected block for the current pane in the
    /// editors: declarations above, code below, and in [`Pane::Both`] the
    /// STL code beside the SCL code.
    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (text, beside) = match (self.selected, self.pane) {
            (Some(key), Pane::Both) => self.both(key),
            (Some(key), pane) => (self.text(key, pane), String::new()),
            (None, _) => (note(String::new()), String::new()),
        };
        self.decls.set_text(&text.declarations);
        self.declarations.update(cx, |editor, cx| {
            editor.set_value(text.declarations, window, cx)
        });
        // The code is STL in the STL tab, but a DB's or UDT's source is SCL;
        // the declarations read as SCL in all.
        let source = self
            .selected
            .is_some_and(|key| matches!(self.entry(key).kind, BlockType::Db | BlockType::Udt));
        let code_lang = match self.pane {
            Pane::Stl if !source => Lang::Stl,
            _ => Lang::Scl,
        };
        self.code.update(cx, |editor, cx| {
            if editor.language_name() != code_lang.name() {
                editor.set_highlighter(code_lang.name(), cx);
            }
            editor.set_value(text.code, window, cx);
        });
        self.beside
            .update(cx, |editor, cx| editor.set_value(beside, window, cx));
        cx.notify();
    }

    /// The SCL with the STL code beside it; the declarations are the SCL's
    /// while the block has no SCL yet, the STL's.
    fn both(&mut self, key: BlockKey) -> (BlockText, String) {
        let stl = self.stl_text(key);
        let mut scl = self.text(key, Pane::Scl);
        if scl.declarations.is_empty() {
            scl.declarations = stl.declarations;
        }
        (scl, stl.code)
    }

    fn text(&mut self, key: BlockKey, pane: Pane) -> BlockText {
        match (pane, self.status(key)) {
            (Pane::Scl, Some(Status::Lifted(source))) => {
                BlockText::split(&reindent(source, self.settings.indent))
            }
            (Pane::Scl, None) => note("// lifting ...".to_owned()),
            (Pane::Scl, Some(Status::Unsupported(reason))) => note(format!(
                "// not lifted yet: {reason}\n// the STL tab shows the block"
            )),
            (Pane::Scl, Some(Status::Native)) => {
                note("// not SCL: written in STL, LAD or FBD; see the STL tab".to_owned())
            }
            (Pane::Scl, Some(Status::Other)) => {
                note("// not an FC or FB: see the STL tab".to_owned())
            }
            (Pane::Stl | Pane::Both, _) => self.stl_text(key),
        }
    }

    /// The STL of block `key`, rendered once.
    fn stl_text(&mut self, key: BlockKey) -> BlockText {
        let text = self.stl.entry(key).or_insert_with(|| {
            let program = &self.project.programs[key.program];
            let name = &program.entry_at(key.entry).name;
            program
                .stl(name)
                .unwrap_or_else(|error| note(format!("// {error}")))
        });
        BlockText {
            declarations: text.declarations.clone(),
            code: text.code.clone(),
        }
    }
}

/// The remembered pane for a block whose natural pane is `natural`; a block
/// without SCL shows STL for display only, keeping the remembered choice.
fn pane_for(remembered: Pane, natural: Pane) -> Pane {
    match (remembered, natural) {
        (Pane::Scl | Pane::Both, Pane::Stl) => Pane::Stl,
        (remembered, _) => remembered,
    }
}

fn note(text: String) -> BlockText {
    BlockText {
        declarations: String::new(),
        code: text,
    }
}

/// Everything that is not an FC or FB is known at once; the FCs and FBs
/// wait in the queue in tree order.
fn initial_statuses(project: &ProjectView) -> (Vec<Vec<Option<Status>>>, VecDeque<BlockKey>) {
    let mut queue = VecDeque::new();
    let statuses = project
        .programs
        .iter()
        .enumerate()
        .map(|(program, view)| {
            view.entries()
                .enumerate()
                .map(|(entry, e)| {
                    if e.liftable() {
                        queue.push_back(BlockKey { program, entry });
                        None
                    } else {
                        Some(Status::Other)
                    }
                })
                .collect()
        })
        .collect();
    (statuses, queue)
}

impl Workbench {
    /// Starts workers up to one per core (four at most) while blocks wait:
    /// each takes a batch from the front of the queue, lifts it on the
    /// background executor and hands the results back to the window.
    fn start_workers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
        let wanted = count.min(self.queue.len()).saturating_sub(self.running);
        for _ in 0..wanted {
            self.running += 1;
            self._workers
                .push(cx.spawn_in(window, async move |this, cx| Self::work(this, cx).await));
        }
    }

    /// Everything lifted again from the project now open, the selected
    /// block first; the workers of the old project are dropped with their
    /// batches.
    pub fn relift(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (statuses, mut queue) = initial_statuses(&self.project);
        if let Some(key) = self.selected
            && let Some(at) = queue.iter().position(|k| *k == key)
        {
            queue.remove(at);
            queue.push_front(key);
        }
        self.statuses = statuses;
        self.queue = queue;
        self.requeued.clear();
        self._workers.clear();
        self.running = 0;
        self.stl.clear();
        self.read_vars();
        self.start_workers(window, cx);
        self.show(window, cx);
        self.push_marks(cx);
    }

    /// Only `keys` lifted again, the selected one first, from the project
    /// now open; the other blocks keep their text. Workers busy with a
    /// batch of the old project go on: their results for `keys` are not
    /// taken ([`Self::lifted`]).
    pub fn relift_some(
        &mut self,
        keys: Vec<BlockKey>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for key in keys {
            if !self.entry(key).liftable() {
                continue;
            }
            self.statuses[key.program][key.entry] = None;
            self.requeued.insert(key);
            self.queue.retain(|k| *k != key);
            match self.selected == Some(key) {
                true => self.queue.push_front(key),
                false => self.queue.push_back(key),
            }
        }
        // The STL of an instance DB shows the names too.
        self.stl.clear();
        self.read_vars();
        self.start_workers(window, cx);
        self.show(window, cx);
        self.push_marks(cx);
    }

    fn next_batch(&mut self) -> Vec<BlockKey> {
        let n = self.queue.len().min(BATCH);
        self.queue.drain(..n).collect()
    }

    fn lifted(
        &mut self,
        project: Arc<ProjectView>,
        done: Vec<(BlockKey, Status)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut shown = false;
        let current = Arc::ptr_eq(&project, &self.project);
        for (key, status) in done {
            // Lifted under names a decision changed since: it is queued again.
            if !current && self.requeued.contains(&key) {
                continue;
            }
            self.requeued.remove(&key);
            self.statuses[key.program][key.entry] = Some(status);
            shown |= self.selected == Some(key);
        }
        if shown && let Some(key) = self.selected {
            self.pane = self.pane_for(key);
            self.show(window, cx);
        }
        self.push_marks(cx);
        cx.notify();
    }
}

impl Workbench {
    async fn work(this: WeakEntity<Workbench>, cx: &mut AsyncWindowContext) {
        loop {
            let Ok((project, batch)) =
                this.update(cx, |this, _| (this.project.clone(), this.next_batch()))
            else {
                return;
            };
            if batch.is_empty() {
                this.update(cx, |this, _| this.running = this.running.saturating_sub(1))
                    .ok();
                return;
            }
            let from = project.clone();
            let done = cx
                .background_executor()
                .spawn(async move {
                    batch
                        .into_iter()
                        .map(|key| {
                            let program = &from.programs[key.program];
                            (key, program.lift(program.entry_at(key.entry)))
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            if this
                .update_in(cx, |this, window, cx| {
                    this.lifted(project, done, window, cx)
                })
                .is_err()
            {
                return;
            }
        }
    }
}

impl Workbench {
    /// What the tree opened: a block, a source or a symbol table.
    fn on_tree(
        &mut self,
        _: &Entity<TreePanel>,
        event: &TreeEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TreeEvent::OpenBlock(key) => {
                self.view = view_on_block_open(self.view, self.panel.this_block);
                self.select(*key, window, cx);
            }
            TreeEvent::OpenSource(key) => {
                let info = self.tree.read(cx).info();
                let found = (info.programs.get(key.program)).and_then(|p| match &p.sources {
                    crate::tree::SourceList::Listed(list) => list.get(key.source).cloned(),
                    crate::tree::SourceList::Missing(_) => None,
                });
                if let Some(source) = found {
                    self.source
                        .update(cx, |pane, cx| pane.open(&source, window, cx));
                    self.view = View::Source;
                }
            }
            TreeEvent::OpenSymbols(program) => {
                self.open_symbols(*program, cx);
                self.view = View::Symbols;
            }
            TreeEvent::Query(query) => {
                let query = query.clone();
                self.symbols
                    .update(cx, |pane, cx| pane.set_query(query, cx));
            }
        }
        cx.notify();
    }

    /// The symbol table of the project view's `program`, under the name the
    /// tree gives the program.
    pub(crate) fn open_symbols(&mut self, program: usize, cx: &mut Context<Self>) {
        let project = self.project.clone();
        let name = (self.tree.read(cx).info().programs.iter())
            .find(|p| p.view == Some(program))
            .map_or_else(String::new, |p| p.name.clone());
        (self.symbols).update(cx, |pane, cx| pane.open(project, program, name, cx));
    }

    /// The tree again under the names now shown, and the symbol table.
    pub fn refresh_tree(&mut self, cx: &mut Context<Self>) {
        let info = crate::tree::read::read(&self.project, self.tables.as_deref());
        self.tree.update(cx, |tree, cx| tree.set_info(info, cx));
        let project = self.project.clone();
        self.symbols.update(cx, |pane, cx| pane.reopen(project, cx));
        self.push_marks(cx);
    }

    /// Hands the tree each block's dot, badge and proposals waiting.
    pub fn push_marks(&mut self, cx: &mut Context<Self>) {
        let proposals = crate::tree::proposal_counts(&self.names.proposals);
        let count = |program: &str, block: &str| {
            let key = (program.to_owned(), block.to_owned());
            proposals.get(&key).copied().unwrap_or(0)
        };
        let blocks = (self.project.programs.iter().zip(&self.statuses))
            .map(|(p, statuses)| {
                (p.entries().zip(statuses))
                    .map(|(e, status)| BlockMarks {
                        lift: LiftMark::of(status.as_ref()),
                        badge: (self
                            .pipeline
                            .outcomes
                            .get(&(p.id().to_owned(), e.name.clone())))
                        .map_or(Badge::None, |o| o.worst()),
                        proposals: count(p.id(), &e.name),
                    })
                    .collect()
            })
            .collect();
        let symbols = (self.project.programs.iter())
            .map(|p| count(p.id(), "SYMBOLS"))
            .collect();
        let marks = Marks { blocks, symbols };
        self.tree.update(cx, |tree, cx| tree.set_marks(marks, cx));
    }

    /// Ctrl+G: the tree's filter, to type the block to open.
    pub fn jump_to_block(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tree
            .update(cx, |tree, cx| tree.focus_filter(window, cx));
    }
}

/// The view after the tree opened a block: the views that follow the
/// selected block keep showing it (Compare, the proposals narrowed to the
/// block open), every other gives way to the block view.
pub fn view_on_block_open(view: View, proposals_of_block: bool) -> View {
    match view {
        View::Compare => View::Compare,
        View::Proposals if proposals_of_block => View::Proposals,
        _ => View::Block,
    }
}

impl Workbench {
    /// Program id and name of the block open.
    pub(crate) fn open_block_name(&self) -> Option<(String, String)> {
        let key = self.selected?;
        let program = &self.project.programs[key.program];
        Some((
            program.id().to_owned(),
            program.entry_at(key.entry).name.clone(),
        ))
    }

    pub fn chain_running(&self) -> bool {
        self.chain.child.is_some()
    }

    pub fn naming_running(&self) -> bool {
        self.naming.child.is_some()
    }

    /// A run of the panel ended since it last started.
    pub fn naming_ended_once(&self) -> bool {
        self.naming.took.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::{Pane, View, pane_for, view_on_block_open};

    #[test]
    fn views_following_the_block_stay_when_the_tree_opens_one() {
        let cases = [
            (View::Compare, false, View::Compare),
            (View::Proposals, true, View::Proposals),
            (View::Proposals, false, View::Block),
            (View::Ab, true, View::Block),
            (View::Summary, false, View::Block),
            (View::Symbols, false, View::Block),
            (View::Block, false, View::Block),
        ];
        for (view, narrowed, want) in cases {
            assert_eq!(view_on_block_open(view, narrowed), want, "{view:?}");
        }
    }

    #[test]
    fn selection_keeps_the_chosen_pane_and_falls_back_without_scl() {
        // A block without SCL (natural pane STL) shows STL for display only:
        // SCL and SCL + STL stay remembered and win again on the next lifted block.
        let scl_blocks = [Pane::Scl, Pane::Stl, Pane::Scl, Pane::Stl, Pane::Scl];
        let shown: Vec<Pane> = scl_blocks
            .into_iter()
            .map(|natural| pane_for(Pane::Scl, natural))
            .collect();
        assert_eq!(
            shown,
            [Pane::Scl, Pane::Stl, Pane::Scl, Pane::Stl, Pane::Scl]
        );
        let shown: Vec<Pane> = scl_blocks
            .into_iter()
            .map(|natural| pane_for(Pane::Both, natural))
            .collect();
        assert_eq!(
            shown,
            [Pane::Both, Pane::Stl, Pane::Both, Pane::Stl, Pane::Both]
        );

        // A chosen STL applies to lifted blocks too and is never replaced by SCL.
        for natural in [Pane::Scl, Pane::Stl] {
            assert_eq!(pane_for(Pane::Stl, natural), Pane::Stl);
        }
    }
}
