//! Step 6's "Keep the original": the row action, the confirmation in the panel,
//! the run going on, its failure, and the list of kept originals under the
//! differences. The words and states are in [`crate::sys::daemon::keep`]; this
//! file only draws them and sends the commands.

use crate::sys::daemon::keep as state;
use crate::sys::daemon::{self, write};
use crate::sys::text::at_text;
use crate::workbench::Workbench;
use crate::workbench::widgets::{field_text, muted, progress_bar};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use sclbench_cli::project::verify::accept::BlockRow;
use std::time::Instant;

impl Workbench {
    /// Why keeping cannot start now, or none. A keep run or a write of this
    /// window blocks a new one.
    pub(super) fn keep_blocked(&self, cx: &App) -> Option<String> {
        let Some((seen, card)) = daemon::keep_state(cx) else {
            return state::blocked(None, false, None);
        };
        let write_busy = daemon::write_state(cx).is_some_and(|(_, c)| {
            matches!(c, write::Card::Asking { .. } | write::Card::Running(_))
        });
        let busy = match (card.active(), write_busy) {
            (true, _) => Some("keeping the original goes on"),
            (_, true) => Some("the write goes on"),
            _ => None,
        };
        state::blocked(seen, true, busy)
    }

    pub(super) fn keep_active(&self, cx: &App) -> bool {
        daemon::keep_state(cx).is_some_and(|(_, c)| c.active())
    }

    /// The keep/put-back button for `row`, with the reason beside it when it is greyed.
    pub(super) fn keep_action(
        &self,
        row: &BlockRow,
        id: impl Into<ElementId>,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let offer = state::offer(row)?;
        let blocked = self.keep_blocked(cx);
        let muted_color = cx.theme().muted_foreground;
        let block = row.block.clone();
        Some(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    Button::new(id)
                        .label(offer.label())
                        .small()
                        .disabled(blocked.is_some())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.start_keep_dry_run(block.clone(), offer, window, cx)
                        })),
                )
                .when_some(blocked, |row, why| {
                    row.child(div().text_xs().text_color(muted_color).child(why))
                }),
        )
    }

    pub(super) fn start_keep_dry_run(
        &mut self,
        block: String,
        offer: state::Offer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.keep_blocked(cx).is_some() {
            return;
        }
        self.guide.keep_copied = false;
        self.guide.clear_accept_message();
        self.guide
            .keep_reason
            .update(cx, |input, cx| input.set_value(String::new(), window, cx));
        let sclb = self.project.path.display().to_string();
        daemon::keep_dry_run(sclb, block, offer, cx);
        cx.notify();
    }

    pub(super) fn confirm_keep(&mut self, cx: &mut Context<Self>) {
        if self.keep_active(cx) || self.guide.accept_busy {
            return;
        }
        let sclb = self.project.path.display().to_string();
        let confirm = match daemon::keep_state(cx) {
            Some((
                _,
                state::Card::Confirm {
                    sclb: here,
                    block,
                    preview,
                    ..
                },
            )) if here == &sclb && !preview.fingerprint.trim().is_empty() => Some(block.clone()),
            _ => None,
        };
        let Some(block) = confirm else {
            return;
        };
        let reason = field_text(&self.guide.keep_reason, cx);
        daemon::keep_original(sclb, block, reason, cx);
        cx.notify();
    }

    pub(super) fn cancel_keep(&mut self, cx: &mut Context<Self>) {
        if self.keep_active(cx) {
            return;
        }
        daemon::set_keep_card(state::Card::Idle, cx);
        self.guide.keep_copied = false;
        cx.notify();
    }

    /// The keep panel for this project: checking, confirmation, running, refusal,
    /// success or failure.
    pub(super) fn keep_card(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let sclb = self.project.path.display().to_string();
        let (_, card) = daemon::keep_state(cx)?;
        let card = card.for_project(&sclb)?.clone();
        let boxed = v_flex()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .id("guide-keep-card")
            .anchor_scroll(Some(self.guide.keep_anchor.clone()));
        let panel = match card {
            state::Card::Idle => return None,
            state::Card::Checking { block, offer, .. } => boxed
                .child(div().text_sm().child(offer.title(&block)))
                .child(progress_bar("guide-keep-checking", None, cx))
                .child(muted("checking whether the original can be kept…", cx)),
            state::Card::CheckRun(r) => {
                let view = r.view(Instant::now());
                boxed
                    .child(div().text_sm().child(view.title))
                    .child(progress_bar("guide-keep-checking-run", None, cx))
                    .child(div().text_sm().child(view.line))
                    .child(muted(format!("{} · {}", view.elapsed, "checking"), cx))
            }
            state::Card::Confirm {
                block,
                offer,
                preview,
                ..
            } => boxed
                .child(div().text_sm().child(offer.title(&block)))
                .child(muted(state::WHAT_HAPPENS, cx))
                .child(div().text_sm().child("Restored source cut from:"))
                .when(preview.sources.is_empty(), |col| {
                    col.child(muted("no source in the copy defines it", cx))
                })
                .children(
                    preview
                        .source_lines()
                        .into_iter()
                        .map(|line| div().text_sm().child(line)),
                )
                .child(div().text_sm().child(state::callers_text(&preview.callers)))
                .child(muted(state::backup_text(&preview.backup), cx))
                .children(preview.warnings.iter().map(|w| muted(format!("· {w}"), cx)))
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&self.guide.keep_reason).small()),
                        )
                        .child(
                            Button::new("guide-keep-confirm")
                                .label(offer.label())
                                .primary()
                                .small()
                                .disabled(
                                    self.keep_active(cx)
                                        || self.guide.accept_busy
                                        || preview.fingerprint.trim().is_empty(),
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.confirm_keep(cx))),
                        )
                        .child(
                            Button::new("guide-keep-cancel")
                                .label("Cancel")
                                .small()
                                .on_click(cx.listener(|this, _, _, cx| this.cancel_keep(cx))),
                        ),
                ),
            state::Card::Starting { block, offer, .. } => boxed
                .child(div().text_sm().child(offer.title(&block)))
                .child(progress_bar("guide-keep-starting", None, cx))
                .child(muted("waiting for s7daemon…", cx)),
            state::Card::Running(r) => {
                let view = r.view(Instant::now());
                boxed
                    .child(div().text_sm().child(view.title))
                    .child(progress_bar("guide-keep-running", Some(view.share), cx))
                    .child(div().text_sm().child(view.line))
                    .child(muted(view.elapsed, cx))
                    .children(view.steps.into_iter().map(|step| {
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(step)
                    }))
            }
            state::Card::Refused {
                block, offer, text, ..
            } => boxed
                .child(div().text_sm().child(offer.title(&block)))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .whitespace_normal()
                        .child(text),
                )
                .child(
                    h_flex().gap_2().child(
                        Button::new("guide-keep-close")
                            .label("Close")
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_keep(cx))),
                    ),
                ),
            state::Card::Failed {
                block,
                offer,
                failure,
                ..
            } => {
                let full = failure.full_text();
                let copy = full.clone();
                boxed
                    .child(div().text_sm().child(offer.title(&block)))
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().danger)
                            .whitespace_normal()
                            .child(full),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("guide-keep-copy")
                                    .label(match self.guide.keep_copied {
                                        true => "Copied",
                                        false => "Copy the text",
                                    })
                                    .small()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copy.clone(),
                                        ));
                                        this.guide.keep_copied = true;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("guide-keep-close-failed")
                                    .label("Close")
                                    .small()
                                    .on_click(cx.listener(|this, _, _, cx| this.cancel_keep(cx))),
                            ),
                    )
            }
            state::Card::Done {
                block, finished, ..
            } => {
                let summary = match finished.summary.is_empty() {
                    true => format!("{block} kept as the original"),
                    false => finished.summary.clone(),
                };
                boxed
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().success)
                            .child(summary),
                    )
                    .children(
                        finished
                            .warnings
                            .iter()
                            .map(|w| muted(format!("· {w}"), cx)),
                    )
                    .child(
                        h_flex().gap_2().child(
                            Button::new("guide-keep-close-done")
                                .label("Close")
                                .small()
                                .on_click(cx.listener(|this, _, _, cx| this.cancel_keep(cx))),
                        ),
                    )
            }
        };
        Some(panel)
    }

    /// The kept originals under the differences: block, reason, who, when in
    /// local time, and the button that withdraws the keep.
    pub(super) fn kept_originals(&self, cx: &mut Context<Self>) -> Option<Div> {
        let rows = match &self.guide.kept_originals {
            None => return None,
            Some(Ok(rows)) if rows.is_empty() => return None,
            Some(Ok(rows)) => rows.clone(),
            Some(Err(error)) => {
                return Some(
                    div()
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(format!("kept originals cannot be read: {error}")),
                );
            }
        };
        let busy = self.keep_active(cx) || self.guide.accept_busy;
        let mut list = v_flex().gap_1();
        for (index, kept) in rows.into_iter().enumerate() {
            let when = at_text(&kept.kept_at);
            let reason = match kept.reason.trim().is_empty() {
                true => "(no reason)".to_string(),
                false => kept.reason.trim().to_string(),
            };
            let folder = kept.folder.clone();
            let block = kept.block.clone();
            let identity = h_flex()
                .gap_2()
                .items_center()
                .flex_1()
                .min_w(px(200.))
                .child(div().w(px(72.)).flex_none().text_sm().child(kept.block))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .whitespace_normal()
                        .child(reason),
                );
            let details = h_flex()
                .gap_2()
                .items_center()
                .flex_none()
                .child(
                    div()
                        .flex_none()
                        .text_sm()
                        .child(format!("by {}", kept.kept_by)),
                )
                .when(!when.is_empty(), |row| {
                    row.child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("at {when}")),
                    )
                })
                .child(
                    Button::new(("guide-keep-withdraw", index))
                        .label("Use the restored source again")
                        .small()
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.withdraw_keep(folder.clone(), block.clone(), window, cx)
                        })),
                );
            list = list.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(identity)
                    .child(details),
            );
        }
        Some(
            v_flex()
                .gap_1()
                .pt_2()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Kept originals"),
                        )
                        .when(busy, |row| {
                            row.child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("wait: a write goes on"),
                            )
                        }),
                )
                .child(list),
        )
    }

    fn withdraw_keep(
        &mut self,
        folder: String,
        block: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.guide.accept_busy || self.keep_active(cx) {
            return;
        }
        self.guide.accept_busy = true;
        self.guide.clear_accept_message();
        let project = self.project.path.clone();
        self.guide.accept_task = Some(cx.spawn_in(window, async move |this, cx| {
            let folder2 = folder.clone();
            let block2 = block.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    sclbench_cli::project::edit::keep_original::withdraw_with_undo(
                        &project, &folder2, &block2,
                    )
                    .map_err(|e| e.message())
                })
                .await;
            this.update_in(cx, |this, _, cx| {
                this.guide.accept_busy = false;
                match result {
                    Ok(withdrawn) => {
                        this.guide.accept_open = None;
                        this.guide
                            .show_accept_message(state::withdrawn_text(&block), false);
                        this.guide.withdrawn_keep = Some(withdrawn);
                        this.read_summary(cx);
                    }
                    Err(message) => {
                        this.guide.show_accept_message(
                            format!("the keep could not be withdrawn: {message}"),
                            true,
                        );
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Undoes the keep just withdrawn: stores the same decision again (nothing is written in
    /// STEP 7); refuses, saying why, if the block in the written copy changed meanwhile.
    pub(super) fn undo_withdrawn_keep(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.guide.accept_busy || self.keep_active(cx) {
            return;
        }
        let Some(withdrawn) = self.guide.withdrawn_keep.clone() else {
            return;
        };
        self.guide.accept_busy = true;
        self.guide.clear_accept_message();
        let project = self.project.path.clone();
        self.guide.accept_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    sclbench_cli::project::edit::keep_original::undo(&project, &withdrawn)
                        .map(|_| ())
                        .map_err(|e| e.message())
                })
                .await;
            this.update_in(cx, |this, _, cx| {
                this.guide.accept_busy = false;
                match result {
                    Ok(()) => {
                        this.guide.accept_open = None;
                        this.read_summary(cx);
                    }
                    Err(message) => {
                        this.guide.show_accept_message(
                            format!("the keep could not be stored again: {message}"),
                            true,
                        );
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}
