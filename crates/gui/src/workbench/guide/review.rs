//! Step 5 of the guide, review of the names: what waits per block, Accept all
//! after a question that names the count, and the undo of the last batch of
//! decisions (the store keeps both the decisions and the undo).

use crate::guide::review::{
    BlockProposals, LISTED, accept_all_question, summarize, totals_line, undo_label, undo_question,
    waiting_ids,
};
use crate::names::Changed;
use crate::summary::Reading;
use crate::sys::text::plural;
use crate::workbench::Workbench;
use crate::workbench::widgets::{muted, section};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use sclbench_db::NameRow;

impl Workbench {
    fn waiting_rows(&self) -> &[NameRow] {
        match &self.summary.reading {
            Reading::Ready(report) => &report.rows,
            _ => &[],
        }
    }

    /// Entering step 5: the summary is read again when the proposals the
    /// step 4 poll counted are not the ones it holds (an agent proposed
    /// meanwhile). Asked once per count, so a count the summary never
    /// reaches does not read it on every frame.
    pub(in crate::workbench) fn refresh_review_if_stale(&mut self, cx: &mut Context<Self>) {
        let Some(counted) = self.guide.names.waiting else {
            // no poll has answered yet (the model way has none): read the
            // count once, off the UI thread, and judge again when it lands;
            // its own task, as `read_task` holds the undo read. A store that
            // gives no count keeps the mark: asked once, not on every frame.
            if self.guide.review.read_for.is_none() && self.project.keeps_names() {
                self.guide.review.read_for = Some(usize::MAX);
                let path = self.project.path.clone();
                self.guide.tasks.push(cx.spawn(async move |this, cx| {
                    let counted = cx
                        .background_executor()
                        .spawn(async move { crate::guide::agent::count_waiting(&path) })
                        .await;
                    this.update(cx, |this, cx| {
                        if let Some(n) = counted {
                            this.guide.review.read_for = None;
                            this.guide.names.waiting.get_or_insert(n);
                            this.refresh_review_if_stale(cx);
                        }
                        cx.notify();
                    })
                    .ok();
                }));
            }
            return;
        };
        let held = self.guide_facts(cx).names.map(|n| n.proposed);
        let stale = held != Some(counted) && self.guide.review.read_for != Some(counted);
        if stale && !matches!(self.summary.reading, Reading::Loading) {
            self.guide.review.read_for = Some(counted);
            self.read_summary(cx);
        }
    }

    fn accept_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.guide.review.confirm = false;
        let decisions: Vec<(i64, bool)> = waiting_ids(self.waiting_rows())
            .into_iter()
            .map(|id| (id, true))
            .collect();
        self.decide_rows(decisions, window, cx);
        self.guide.review.message = None;
    }

    /// Takes the last batch back on a background thread, then reads the
    /// project again under the names it has now.
    fn undo_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.guide.review.undo_confirm = false;
        if self.guide.review.busy || self.naming_running() || self.chain_running() {
            return;
        }
        self.guide.review.busy = true;
        let project = self.project.clone();
        self.guide.review.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { project.undo_last_decision() })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.guide.review.busy = false;
                this.guide.review.message = Some(match result {
                    Ok(Some(batch)) => format!(
                        "undone: {} accepted and {} rejected wait again",
                        batch.accepted, batch.rejected
                    ),
                    Ok(None) => "nothing to undo".to_owned(),
                    Err(why) => format!("not undone: {why}"),
                });
                this.reopen_changed(Changed::All, window, cx);
            })
            .ok();
        }));
        cx.notify();
    }

    pub(super) fn review_card(&self, cx: &mut Context<Self>) -> Div {
        let rows = self.waiting_rows();
        let blocks = summarize(rows);
        let waiting: usize = blocks.iter().map(|b| b.waiting).sum();
        let review = &self.guide.review;
        let busy = review.busy || self.naming_running() || self.chain_running();
        let message = review
            .message
            .clone()
            .or_else(|| self.panel.message.clone());
        v_flex()
            .gap_3()
            .child(muted(
                "Nothing is changed until you accept: a name taken goes into the code, a name \
                 rejected is left out. The original STEP 7 project is never touched.",
                cx,
            ))
            .child(div().text_sm().child(totals_line(rows)))
            .child(self.review_buttons(waiting, blocks.len(), busy, cx))
            .children(self.accept_question(waiting, blocks.len(), cx))
            .children(self.undo_question(cx))
            .when_some(message, |card, text| {
                card.child(div().text_sm().child(text))
            })
            .child(self.waiting_list(&blocks, waiting, cx))
    }

    fn review_buttons(
        &self,
        waiting: usize,
        blocks: usize,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let undo = self.guide.review.undo.as_ref();
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(
                Button::new("guide-review-open")
                    .label("Review in Proposals")
                    .primary()
                    .small()
                    .disabled(waiting == 0 || !self.project.keeps_names())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.panel.this_block = false;
                        this.open_proposals_fresh(window, cx)
                    })),
            )
            .child(
                Button::new("guide-accept-all")
                    .label(format!("Accept all {waiting}"))
                    .small()
                    .disabled(waiting == 0 || busy || blocks == 0)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.guide.review.confirm = true;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("guide-undo")
                    .label(undo.map_or("Nothing to undo".to_owned(), undo_label))
                    .small()
                    .disabled(undo.is_none() || busy)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.guide.review.undo_confirm = true;
                        cx.notify();
                    })),
            )
    }

    /// The question the undo asks first: what goes back, and when it was
    /// decided (the command line's own accept is a batch too).
    fn undo_question(&self, cx: &mut Context<Self>) -> Option<Div> {
        let batch = self
            .guide
            .review
            .undo
            .as_ref()
            .filter(|_| self.guide.review.undo_confirm)?;
        Some(
            v_flex()
                .gap_2()
                .child(div().text_sm().child(undo_question(batch)))
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new("guide-undo-yes")
                                .label("Undo it")
                                .primary()
                                .small()
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.undo_last(window, cx)),
                                ),
                        )
                        .child(
                            Button::new("guide-undo-no")
                                .label("Keep it")
                                .small()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.guide.review.undo_confirm = false;
                                    cx.notify();
                                })),
                        ),
                ),
        )
    }

    fn accept_question(
        &self,
        waiting: usize,
        blocks: usize,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        self.guide.review.confirm.then(|| {
            h_flex()
                .gap_2()
                .items_center()
                .flex_wrap()
                .child(div().text_sm().child(accept_all_question(waiting, blocks)))
                .child(
                    Button::new("guide-accept-yes")
                        .label(format!("Accept {waiting}"))
                        .primary()
                        .small()
                        .on_click(cx.listener(|this, _, window, cx| this.accept_all(window, cx))),
                )
                .child(
                    Button::new("guide-accept-no")
                        .label("Not now")
                        .small()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.guide.review.confirm = false;
                            cx.notify();
                        })),
                )
        })
    }

    fn waiting_list(
        &self,
        blocks: &[BlockProposals],
        waiting: usize,
        cx: &mut Context<Self>,
    ) -> Div {
        let (border, faint) = (cx.theme().border, cx.theme().muted_foreground);
        let mut list = section("Waiting, per block", cx);
        if blocks.is_empty() {
            return list.child(muted("No proposals wait. Names come from step 4.", cx));
        }
        let rows = blocks.iter().take(LISTED).enumerate().map(|(i, b)| {
            let (program, block) = (b.program.clone(), b.block.clone());
            let samples = b
                .samples
                .iter()
                .map(|(var, name)| format!("{var} \u{2192} {name}"))
                .collect::<Vec<_>>()
                .join(",  ");
            h_flex()
                .id(("guide-waiting", i))
                .gap_3()
                .py_1()
                .text_sm()
                .border_b_1()
                .border_color(border)
                .child(div().w(px(90.)).flex_none().child(b.block.clone()))
                .child(
                    div()
                        .w(px(100.))
                        .flex_none()
                        .whitespace_nowrap()
                        .child(format!("{} waiting", b.waiting)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(faint)
                        .child(samples),
                )
                .child(
                    Button::new(("guide-review-block", i))
                        .label("Review")
                        .small()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_proposals_fresh(window, cx);
                            this.review_block(&program, &block, window, cx);
                        })),
                )
        });
        list = list.child(muted(
            format!(
                "{} in {}",
                plural(waiting, "proposal"),
                plural(blocks.len(), "block")
            ),
            cx,
        ));
        list.child(
            div()
                .id("guide-waiting-list")
                .max_h(px(420.))
                .overflow_y_scroll()
                .child(v_flex().children(rows)),
        )
        .when(blocks.len() > LISTED, |l| {
            l.child(muted(
                format!(
                    "and {} more: the Proposals view lists them all",
                    plural(blocks.len() - LISTED, "block")
                ),
                cx,
            ))
        })
    }
}
