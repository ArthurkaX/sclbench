//! The tree on the left of the window: the filter field above the rows of
//! [`super::rows`], each with its picture and marks. It knows nothing of the
//! window around it: what it opens it tells by [`TreeEvent`], and the window
//! hands it the marks ([`TreePanel::set_marks`]).

use super::icons::{self, StatusColors};
use super::nav::{Key, Step, step};
use super::{
    BlockKey, Marks, NodeKind, ProjectInfo, Query, Row, SourceKey, block_id, build, decode_open,
    encode_open, first_open, jump_target, path_to, rows,
};
use gpui_kit::component::{
    ActiveTheme as _, h_flex,
    input::{Input, InputEvent, InputState},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use std::collections::BTreeSet;
use std::path::PathBuf;

actions!(tree, [JumpToBlock]);

/// Ctrl+G anywhere in the window: the filter field, to type a block to open.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("ctrl-g", JumpToBlock, None)]);
}

/// The key of the fold state among the store's remembered values.
const OPEN_KEY: &str = "tree-open";
const ROW_HEIGHT: f32 = 24.;
const INDENT: f32 = 14.;

pub enum TreeEvent {
    OpenBlock(BlockKey),
    OpenSource(SourceKey),
    /// The symbol table of the project view's program.
    OpenSymbols(usize),
    /// The filter text changed; the symbol table filters by it too.
    Query(Query),
}

impl EventEmitter<TreeEvent> for TreePanel {}

pub struct TreePanel {
    info: ProjectInfo,
    root: super::Node,
    open: BTreeSet<String>,
    query: Query,
    rows: Vec<Row>,
    /// The id of the selected node, kept while the rows change.
    selected: Option<String>,
    marks: Marks,
    /// What the fold state is remembered under.
    store: PathBuf,
    filter: Entity<InputState>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    _filter: Subscription,
}

impl TreePanel {
    pub fn new(
        info: ProjectInfo,
        store: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let root = build(&info);
        let open = crate::settings::remembered(&store, OPEN_KEY)
            .and_then(|text| decode_open(&text))
            .unwrap_or_else(|| first_open(&root));
        let filter = cx
            .new(|cx| InputState::new(window, cx).placeholder("FB10, symbol, source ...   Ctrl+G"));
        let events = cx.subscribe_in(&filter, window, |this, _, event, window, cx| match event {
            InputEvent::Change => this.set_query(cx),
            InputEvent::PressEnter { .. } => this.jump(window, cx),
            _ => {}
        });
        let mut panel = TreePanel {
            info,
            root,
            open,
            query: Query::default(),
            rows: Vec::new(),
            selected: None,
            marks: Marks::default(),
            store,
            filter,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            _filter: events,
        };
        panel.refresh();
        panel
    }

    pub fn info(&self) -> &ProjectInfo {
        &self.info
    }

    /// The project again, its symbols renamed; folds and selection stay.
    pub fn set_info(&mut self, info: ProjectInfo, cx: &mut Context<Self>) {
        self.root = build(&info);
        self.info = info;
        self.refresh();
        cx.notify();
    }

    pub fn set_marks(&mut self, marks: Marks, cx: &mut Context<Self>) {
        self.marks = marks;
        cx.notify();
    }

    /// Opens the folders down to block `key` and selects it.
    pub fn reveal_block(&mut self, key: BlockKey, cx: &mut Context<Self>) {
        self.reveal(&block_id(key), cx);
    }

    fn reveal(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(path) = path_to(&self.root, id) {
            let before = self.open.len();
            self.open.extend(path);
            if self.open.len() != before {
                self.remember();
            }
        }
        self.selected = Some(id.to_owned());
        self.refresh();
        if let Some(ix) = self.rows.iter().position(|r| r.id == id) {
            self.scroll.scroll_to_item(ix, ScrollStrategy::Center);
        }
        cx.notify();
    }

    /// The filter field focused with its text selected, for Ctrl+G.
    pub fn focus_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filter.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
    }

    fn refresh(&mut self) {
        self.rows = rows(&self.root, &self.open, &self.query);
    }

    fn set_query(&mut self, cx: &mut Context<Self>) {
        self.query = Query::new(&self.filter.read(cx).value());
        self.refresh();
        if let Some(ix) = self.selected_row() {
            self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
        }
        cx.emit(TreeEvent::Query(self.query.clone()));
        cx.notify();
    }

    /// Enter in the filter: the block it names opens.
    fn jump(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.filter.read(cx).value();
        if let Some(key) = jump_target(&self.info, &text) {
            self.reveal_block(key, cx);
            self.focus.focus(window, cx);
            cx.emit(TreeEvent::OpenBlock(key));
        }
    }

    fn selected_row(&self) -> Option<usize> {
        let id = self.selected.as_deref()?;
        self.rows.iter().position(|r| r.id == id)
    }

    fn fold(&mut self, id: &str, open: bool, cx: &mut Context<Self>) {
        if !self.query.is_empty() {
            return;
        }
        match open {
            true => self.open.insert(id.to_owned()),
            false => self.open.remove(id),
        };
        self.remember();
        self.refresh();
        cx.notify();
    }

    fn remember(&self) {
        if let Err(error) =
            crate::settings::remember(&self.store, OPEN_KEY, &encode_open(&self.open))
        {
            eprintln!("tree folds not saved: {error}");
        }
    }

    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.get(ix) {
            self.selected = Some(row.id.clone());
            self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    /// Opens what row `ix` is: a block, a source, a symbol table.
    fn activate(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(ix) else { return };
        match row.kind {
            NodeKind::Block(key) => cx.emit(TreeEvent::OpenBlock(key)),
            NodeKind::Source(key) => cx.emit(TreeEvent::OpenSource(key)),
            NodeKind::Symbols(Some(view)) => cx.emit(TreeEvent::OpenSymbols(view)),
            _ => {}
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.modifiers.modified() {
            return;
        }
        let Some(key) = Key::of(&keystroke.key) else {
            return;
        };
        match step(&self.rows, self.selected_row(), key, self.query.is_empty()) {
            Step::Select(ix) => self.select(ix, cx),
            Step::Fold { id, open } => self.fold(&id, open, cx),
            Step::Activate(ix) => self.activate(ix, cx),
            Step::Nothing => {}
        }
        cx.stop_propagation();
    }

    fn click(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        self.select(ix, cx);
        let Some(row) = self.rows.get(ix) else { return };
        if row.folder {
            let (id, open) = (row.id.clone(), !row.open);
            self.fold(&id, open, cx);
        } else {
            self.activate(ix, cx);
        }
    }
}

impl Render for TreePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let list = uniform_list(
            "project-tree",
            self.rows.len(),
            cx.processor(|this, range: std::ops::Range<usize>, window, cx| {
                range
                    .map(|ix| this.render_row(ix, window, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        v_flex()
            .w(px(320.))
            .h_full()
            .border_r_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .text_sm()
            .child(
                div()
                    .p_2()
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        // down from the filter goes on in the rows it left
                        if event.keystroke.key == "down" {
                            this.focus.focus(window, cx);
                            if this.selected_row().is_none() {
                                this.select(0, cx);
                            }
                            cx.stop_propagation();
                        }
                    }))
                    .child(Input::new(&self.filter).cleanable(true)),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(|this, event, _, cx| this.on_key(event, cx)))
                    .child(list),
            )
    }
}

impl TreePanel {
    fn render_row(&self, ix: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let row = &self.rows[ix];
        let selected = self.selected.as_deref() == Some(row.id.as_str());
        let focused = self.focus.is_focused(window);
        let muted = theme.muted_foreground;
        let chevron = match (row.folder, row.open) {
            (false, _) => "",
            (true, true) => "▾",
            (true, false) => "▸",
        };
        let label = div()
            .flex_none()
            .child(row.label.clone())
            .when(row.greyed.is_some(), |l| l.text_color(muted));
        h_flex()
            .id(ix)
            .h(px(ROW_HEIGHT))
            .w_full()
            .pl(px(6. + INDENT * row.depth as f32))
            .pr_2()
            .gap_1p5()
            .when(selected, |r| {
                r.bg(theme.list_active).when(focused, |r| {
                    r.border_1().border_color(theme.list_active_border)
                })
            })
            .when(!selected, |r| r.hover(|s| s.bg(theme.list_hover)))
            .child(
                div()
                    .w(px(10.))
                    .flex_none()
                    .text_color(muted)
                    .child(chevron),
            )
            .child(icons::node(row.kind, cx))
            .child(label)
            .when_some(row.detail.clone(), |r, detail| {
                r.child(div().min_w_0().truncate().text_color(muted).child(detail))
            })
            .child(div().flex_1())
            .children(self.render_marks(row, cx))
            .when_some(row.count, |r, count| {
                r.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(muted)
                        .child(count.to_string()),
                )
            })
            .when_some(row.tag.clone(), |r, tag| {
                r.child(div().flex_none().text_xs().text_color(muted).child(tag))
            })
            .when_some(row.greyed.clone(), |r, why| {
                r.tooltip(move |window, cx| Tooltip::new(why.clone()).build(window, cx))
            })
            .on_click(cx.listener(move |this, _, window, cx| this.click(ix, window, cx)))
            .into_any_element()
    }

    /// The lifter's dot, the pipeline's badge and the proposals waiting.
    fn render_marks(&self, row: &Row, cx: &App) -> Vec<AnyElement> {
        let theme = cx.theme();
        let (dot, badge, proposals) = match row.kind {
            NodeKind::Block(key) => {
                let marks = self.marks.block(key);
                let dot = marks.lift.map(|m| StatusColors::of_theme(cx).dot(m));
                (dot, icons::badge_color(marks.badge, cx), marks.proposals)
            }
            NodeKind::Symbols(Some(view)) => (
                None,
                None,
                self.marks.symbols.get(view).copied().unwrap_or(0),
            ),
            _ => (None, None, 0),
        };
        let mut out = Vec::new();
        if proposals > 0 {
            let pill = div()
                .flex_none()
                .px_1()
                .rounded_sm()
                .text_xs()
                .bg(theme.info)
                // the dark theme's info_foreground is as light as info itself
                .text_color(theme.background)
                .child(proposals.to_string());
            out.push(pill.into_any_element());
        }
        if let Some(color) = badge {
            out.push(
                div()
                    .flex_none()
                    .size(px(6.))
                    .rounded_sm()
                    .bg(color)
                    .into_any_element(),
            );
        }
        if let Some(dot) = dot {
            out.push(dot.render().into_any_element());
        }
        out
    }
}
