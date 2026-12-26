//! The Workbench side of the proposals panel: what it draws and does with the window.

use crate::names::Changed;
use crate::proposals::{
    BLOCK_WIDTH, BUTTONS_WIDTH, NAME_WIDTH, PickedView, ProposalPanel, ROW_HEIGHT, SOURCE_WIDTH,
    SourceFilter, TYPE_WIDTH, VAR_WIDTH, decision_message, of_block, picked_view, shown_block,
};
use crate::tree::locate;
use crate::workbench::Workbench;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    resizable::{resizable_panel, v_resizable},
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use sclbench_cli::project::view::{Decided, NameRow};

impl Workbench {
    pub fn proposal_panel(window: &mut Window, cx: &mut Context<Workbench>) -> ProposalPanel {
        let text =
            cx.new(|cx| InputState::new(window, cx).placeholder("block, variable, name, why ..."));
        let events = cx.subscribe_in(&text, window, |this, _, event, _, cx| {
            if let InputEvent::Change = event {
                this.refilter(cx);
            }
        });
        ProposalPanel {
            source: SourceFilter::All,
            this_block: false,
            text,
            rows: Vec::new(),
            message: None,
            picked: None,
            focus: None,
            busy: false,
            _text: events,
        }
    }
}

impl Workbench {
    fn set_source(&mut self, source: SourceFilter, cx: &mut Context<Self>) {
        self.panel.source = source;
        self.refilter(cx);
    }

    fn toggle_this_block(&mut self, cx: &mut Context<Self>) {
        self.panel.this_block = !self.panel.this_block;
        self.refilter(cx);
    }

    /// The block of the guide's review: selected, with the list of proposals
    /// narrowed to it. The layer's symbols have no block to select.
    pub(crate) fn review_block(
        &mut self,
        program: &str,
        block: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = locate(&self.project, program, block);
        if let Some(key) = key {
            self.select(key, window, cx);
            self.reveal(key, cx);
        }
        self.panel.this_block = key.is_some();
        self.refilter(cx);
    }

    /// Accepts or rejects every row the filters show.
    fn decide_filtered(&mut self, accept: bool, window: &mut Window, cx: &mut Context<Self>) {
        let decisions = self
            .panel
            .rows
            .iter()
            .map(|&ix| (self.names.proposals[ix].id, accept))
            .collect();
        self.decide_rows(decisions, window, cx);
    }

    /// Decides `decisions` on a background thread, in one transaction, and
    /// lifts again the blocks they changed.
    pub(crate) fn decide_rows(
        &mut self,
        decisions: Vec<(i64, bool)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.panel.busy || self.chain_running() || self.naming_running() || decisions.is_empty()
        {
            return;
        }
        self.panel.busy = true;
        self.panel.message = Some(format!("deciding {} proposals ...", decisions.len()));
        let project = self.project.clone();
        self.panel_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { project.decide_many(&decisions) })
                .await;
            this.update_in(cx, |this, window, cx| this.decided(result, window, cx))
                .ok();
        }));
        cx.notify();
    }

    fn decided(
        &mut self,
        result: Result<Decided, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.panel.busy = false;
        match result {
            Ok(done) => {
                self.panel.message = Some(decision_message(&done));
                let changed = Changed::of(&done.rows, self.project.preview);
                self.reopen_changed(changed, window, cx);
            }
            Err(error) => {
                self.panel.message = Some(error);
                cx.notify();
            }
        }
    }

    /// Accepts or rejects every proposal of the block open.
    fn decide_block(&mut self, accept: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((program, block)) = self.open_block_name() else {
            return;
        };
        let decisions = of_block(&self.names.proposals, &program, &block)
            .into_iter()
            .map(|id| (id, accept))
            .collect();
        self.decide_rows(decisions, window, cx);
    }

    /// Opens the block of proposal `ix` under the list, its variable's
    /// declaration row to be selected.
    fn pick(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let row = &self.names.proposals[ix];
        self.panel.picked = Some(row.id);
        let var = row.var.var.clone();
        match locate(&self.project, &row.var.program, &row.var.block) {
            Some(key) => {
                self.select(key, window, cx);
                self.reveal(key, cx);
                self.panel.focus = Some((key, var));
                self.settle_focus();
            }
            None => self.panel.focus = None,
        }
        cx.notify();
    }

    /// Selects the declaration row asked for, once the block's declarations
    /// show it; a block opened since drops the wish.
    fn settle_focus(&mut self) {
        let Some((key, var)) = self.panel.focus.clone() else {
            return;
        };
        if self.selected != Some(key) {
            self.panel.focus = None;
            return;
        }
        let path = self.names.vars.iter().find(|v| v.var == var);
        let Some(ix) = path.and_then(|v| self.decls.row_of(&v.name)) else {
            return;
        };
        self.decls.reveal(ix);
        self.names.row = Some(ix);
        self.panel.focus = None;
    }

    pub fn render_proposals(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        self.settle_focus();
        let picked = self.panel.picked.and_then(|id| {
            let row = self.names.proposals.iter().find(|r| r.id == id)?;
            let own = locate(&self.project, &row.var.program, &row.var.block);
            Some((row.clone(), picked_view(own, self.selected)))
        });
        // another block opened since: the proposal is no longer the one shown
        let picked = match picked {
            Some((_, PickedView::Gone)) => {
                self.panel.picked = None;
                None
            }
            other => other,
        };
        let list = self.render_list(cx);
        let body = match picked {
            None => div().flex_1().min_h_0().child(list).into_any_element(),
            Some((row, view)) => div()
                .flex_1()
                .min_h_0()
                .child(
                    v_resizable("proposals-split")
                        .child(resizable_panel().child(list))
                        .child(
                            resizable_panel()
                                .size(px(380.))
                                .child(self.render_picked(&row, view, cx)),
                        ),
                )
                .into_any_element(),
        };
        v_flex()
            .size_full()
            .text_sm()
            .child(self.render_naming(cx))
            .child(self.render_filters(cx))
            .child(body)
    }

    fn render_list(&self, cx: &mut Context<Self>) -> Div {
        let (border, muted) = (cx.theme().border, cx.theme().muted_foreground);
        let shown = self.panel.rows.len();
        let list = uniform_list(
            "proposals",
            shown,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|i| this.render_proposal(this.panel.rows[i], cx))
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1();
        let header = h_flex()
            .h(px(ROW_HEIGHT + 4.))
            .px_2()
            .border_b_1()
            .border_color(border)
            .text_color(muted)
            .child(cell(BLOCK_WIDTH, "Block"))
            .child(cell(VAR_WIDTH, "Variable"))
            .child(cell(NAME_WIDTH, "Name"))
            .child(cell(TYPE_WIDTH, "Data type"))
            .child(cell(SOURCE_WIDTH, "Source"))
            .child(wide("Comment"))
            .child(wide("Why"))
            .child(div().w(px(BUTTONS_WIDTH)).flex_none());
        v_flex()
            .size_full()
            .child(header)
            .when(shown == 0, |col| {
                col.child(div().p_4().text_color(muted).child(
                    match self.names.proposals.is_empty() {
                        true => "no proposals wait",
                        false => "no proposal passes the filters",
                    },
                ))
            })
            .child(list)
    }

    /// The proposal clicked in full, its block's declarations and code below
    /// when it has a block (a symbol has none).
    fn render_picked(
        &self,
        row: &NameRow,
        view: PickedView,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        let line = |label: &'static str, text: &str| {
            h_flex()
                .gap_2()
                .items_start()
                .child(div().w(px(70.)).flex_none().text_color(muted).child(label))
                .child(div().flex_1().min_w_0().child(text.to_owned()))
        };
        let block = match view {
            PickedView::Block(key) => self.entry(key).name.clone(),
            _ => row.var.block.clone(),
        };
        let shown_block = format!("{block}   {}", row.var.var);
        v_flex()
            .size_full()
            .border_t_1()
            .border_color(border)
            .child(
                v_flex()
                    .px_3()
                    .py_2()
                    .gap_1()
                    .border_b_1()
                    .border_color(border)
                    .child(line(
                        "Name",
                        &format!(
                            "{} \u{2192} {}   ({})",
                            shown_block,
                            row.name,
                            row.source.code()
                        ),
                    ))
                    .when(!row.comment.is_empty(), |col| {
                        col.child(line("Comment", &row.comment))
                    })
                    .when(!row.why.is_empty(), |col| col.child(line("Why", &row.why))),
            )
            .when(matches!(view, PickedView::Block(_)), |col| {
                col.child(
                    div().flex_1().min_h_0().child(
                        v_resizable("proposal-block")
                            .child(
                                resizable_panel()
                                    .size(px(170.))
                                    .child(self.render_declarations(cx)),
                            )
                            .child(resizable_panel().child(self.render_code())),
                    ),
                )
            })
    }

    fn render_filters(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let border = cx.theme().border;
        let shown = self.panel.rows.len();
        let total = self.names.proposals.len();
        let busy = self.panel.busy || self.chain_running() || self.naming_running();
        let block_label = match self.selected {
            Some(key) => format!("Block {}", self.entry(key).name),
            None => "Block (none open)".to_owned(),
        };
        v_flex()
            .gap_1()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(border)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        Button::new("filter-block")
                            .label(block_label)
                            .small()
                            .ghost()
                            .selected(self.panel.this_block)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_this_block(cx))),
                    )
                    .child(self.source_filter_button("all", SourceFilter::All, cx))
                    .child(self.source_filter_button("agent", SourceFilter::Agent, cx))
                    .child(self.source_filter_button("io-truth", SourceFilter::IoTruth, cx))
                    .child(
                        div()
                            .w(px(280.))
                            .min_w(px(120.))
                            .child(Input::new(&self.panel.text).small().cleanable(true)),
                    )
                    .child(div().flex_1())
                    .child(format!("{shown} of {total} shown")),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    // a narrow window puts the block's buttons on a line of their own
                    .flex_wrap()
                    .child(
                        Button::new("accept-shown")
                            .label(format!("Accept {shown} shown"))
                            .small()
                            .disabled(busy || shown == 0)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.decide_filtered(true, window, cx)
                            })),
                    )
                    .child(
                        Button::new("reject-shown")
                            .label(format!("Reject {shown} shown"))
                            .small()
                            .disabled(busy || shown == 0)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.decide_filtered(false, window, cx)
                            })),
                    )
                    .children(self.block_buttons(busy, cx))
                    .child(
                        Button::new("proposals-refresh")
                            .label("Read again")
                            .small()
                            .ghost()
                            .on_click(cx.listener(|this, _, window, cx| this.reopen(window, cx))),
                    )
                    .when_some(self.panel.message.clone(), |bar, message| {
                        bar.child(div().flex_1().min_w_0().truncate().child(message))
                    }),
            )
    }

    fn source_filter_button(
        &self,
        label: &'static str,
        filter: SourceFilter,
        cx: &mut Context<Self>,
    ) -> Button {
        Button::new(SharedString::from(format!("source-{label}")))
            .label(label)
            .small()
            .ghost()
            .selected(self.panel.source == filter)
            .on_click(cx.listener(move |this, _, _, cx| this.set_source(filter, cx)))
    }

    /// Accept and reject for every proposal of the block open, filters or not.
    fn block_buttons(&self, busy: bool, cx: &mut Context<Self>) -> Vec<Button> {
        let Some((program, block)) = self.open_block_name() else {
            return Vec::new();
        };
        let count = of_block(&self.names.proposals, &program, &block).len();
        if count == 0 {
            return Vec::new();
        }
        let button = |id: &'static str, verb: &str, accept: bool| {
            Button::new(id)
                .label(format!("{verb} all {count} of {block}"))
                .small()
                .ghost()
                .disabled(busy)
                .on_click(
                    cx.listener(move |this, _, window, cx| this.decide_block(accept, window, cx)),
                )
        };
        vec![
            button("accept-block", "Accept", true),
            button("reject-block", "Reject", false),
        ]
    }

    fn render_proposal(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let row = &self.names.proposals[ix];
        let id = row.id;
        let busy = self.chain_running() || self.naming_running();
        let button = |label: &'static str, accept: bool| {
            Button::new(SharedString::from(format!("{label}-{id}")))
                .label(label)
                .xsmall()
                .ghost()
                .disabled(busy)
                .on_click(cx.listener(move |this, _, window, cx| {
                    // the row's own click opens the block
                    cx.stop_propagation();
                    this.decide_rows(vec![(id, accept)], window, cx)
                }))
        };
        h_flex()
            .id(("proposal", ix))
            .w_full()
            .h(px(ROW_HEIGHT))
            .px_2()
            .cursor_pointer()
            .hover(|d| d.bg(theme.accent))
            .when(self.panel.picked == Some(id), |r| r.bg(theme.accent))
            .on_click(cx.listener(move |this, _, window, cx| this.pick(ix, window, cx)))
            .child(cell(BLOCK_WIDTH, shown_block(&row.var.block).to_owned()))
            .child(cell(VAR_WIDTH, row.var.var.clone()))
            .child(cell(NAME_WIDTH, format!("\u{2192} {}", row.name)))
            .child(cell(TYPE_WIDTH, row.data_type.clone()))
            .child(cell(SOURCE_WIDTH, row.source.code()))
            .child(wide(row.comment.clone()))
            .child(wide(row.why.clone()).text_color(theme.muted_foreground))
            .child(
                h_flex()
                    .w(px(BUTTONS_WIDTH))
                    .flex_none()
                    .gap_1()
                    .child(button("Accept", true))
                    .child(button("Reject", false)),
            )
            .into_any_element()
    }
}

/// A column that takes its share of the width left: the comment and the
/// evidence, the longest texts of a row.
fn wide(text: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w(px(40.))
        .pr_2()
        .truncate()
        .child(text.into())
}

/// A column of its own width, narrower in a narrow window (down to 3/5 of
/// it) before the Accept and Reject of the row would be cut off.
fn cell(width: f32, text: impl Into<SharedString>) -> Div {
    div()
        .w(px(width))
        .min_w(px(width * 0.6))
        .pr_2()
        .truncate()
        .child(text.into())
}
