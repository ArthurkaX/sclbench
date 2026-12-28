//! Step 6's table of blocks that differ from the original, the code-only
//! side-by-side comparison and the accept/withdraw controls.
//!
//! The rows, hashes and decisions come from `sclbench_cli::project::verify::accept`
//! (the same functions as `sclbench accept-diff`), stored in the `.sclb`.

use crate::sys::daemon;
use crate::sys::daemon::keep as keep_state;
use crate::sys::text::plural;
use crate::workbench::Workbench;
use crate::workbench::widgets::{field_text, muted};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use sclbench_cli::project::verify::accept::{self, BlockRow, Comparison, State as AcceptState};
use std::path::PathBuf;

impl Workbench {
    /// The differing-blocks table and, when opened, the comparison.
    pub(super) fn acceptance_panel(&self, cx: &mut Context<Self>) -> Option<Div> {
        let accept = self.summary.report()?.accept.clone();
        let open = self.guide.accept_open.clone();
        let sclb = self.project.path.display().to_string();
        let keep_present = daemon::keep_state(cx).is_some_and(|(_, card)| {
            card.for_project(&sclb)
                .is_some_and(|card| !matches!(card, keep_state::Card::Idle))
        });
        let has_kept = matches!(
            self.guide.kept_originals,
            Some(Ok(ref rows)) if !rows.is_empty()
        ) || matches!(self.guide.kept_originals, Some(Err(_)));
        if accept.copy.is_none()
            && accept.problem.is_none()
            && accept.rows.is_empty()
            && accept.missing.is_empty()
            && accept.failed.is_empty()
            && open.is_none()
            && self.guide.accept_message.is_none()
            && !self.guide.accept_busy
            && !keep_present
            && !has_kept
        {
            return None;
        }
        let mut panel = v_flex().gap_2().pt_2();
        if self.guide.accept_busy {
            panel = panel.child(muted("reading…", cx));
        }
        if let Some(message) = &self.guide.accept_message {
            let undo = self.guide.withdrawn_keep.is_some();
            panel = panel.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .text_sm()
                            .when(self.guide.accept_message_error, |d| {
                                d.text_color(cx.theme().warning)
                            })
                            .child(message.clone()),
                    )
                    .when(undo, |row| {
                        row.child(
                            Button::new("guide-keep-undo")
                                .label("Undo")
                                .small()
                                .disabled(self.guide.accept_busy)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.undo_withdrawn_keep(window, cx)
                                })),
                        )
                    }),
            );
        }
        if let Some(problem) = &accept.problem {
            panel = panel.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().warning)
                    .child(problem.clone()),
            );
        }
        if accept.kept > 0 && !accept.rows.iter().any(|r| r.state == AcceptState::Kept) {
            panel = panel.child(muted(
                format!("{} kept", plural(accept.kept, "original")),
                cx,
            ));
        }
        if !accept.rows.is_empty() {
            panel = panel
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Blocks that differ from the original"),
                )
                .child(self.accept_rows(&accept.rows, accept.copy.as_deref(), cx));
        }
        if !accept.missing.is_empty() || !accept.failed.is_empty() {
            panel = panel.child(self.accept_unacceptable(&accept.missing, &accept.failed, cx));
        }
        if let Some(card) = self.keep_card(cx) {
            panel = panel.child(card);
        }
        if let Some(kept) = self.kept_originals(cx) {
            panel = panel.child(kept);
        }
        if let Some(comparison) = open {
            panel = panel.child(self.comparison_panel(&comparison, cx));
        }
        Some(panel)
    }

    fn accept_rows(&self, rows: &[BlockRow], copy: Option<&str>, cx: &mut Context<Self>) -> Div {
        let mut table = v_flex().gap_1();
        for (index, row) in rows.iter().enumerate() {
            let state = match (row.state, row.changed) {
                (AcceptState::Accepted, _) => "accepted".to_owned(),
                (AcceptState::Edited, _) => "edited by you".to_owned(),
                (AcceptState::Kept, _) => "original kept, not in the copy yet".to_owned(),
                (AcceptState::ToDecide, true) => "to decide · block changed".to_owned(),
                (AcceptState::ToDecide, false) => "to decide".to_owned(),
            };
            let block = row.block.clone();
            let folder = row.folder.clone();
            let copy = copy.map(PathBuf::from);
            let keep_button = self.keep_action(row, ("guide-keep-row", index), cx);
            table = table.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(
                        div()
                            .w(px(72.))
                            .flex_none()
                            .text_sm()
                            .child(row.block.clone()),
                    )
                    .child(
                        div()
                            .w(px(84.))
                            .flex_none()
                            .text_sm()
                            .child(plural(row.lines, "line")),
                    )
                    .child(
                        div()
                            .flex_grow_1()
                            .text_sm()
                            .whitespace_nowrap()
                            .child(state),
                    )
                    .when_some(keep_button, |row, button| row.child(button))
                    .child(
                        Button::new(("guide-accept-compare", index))
                            .label("Compare")
                            .small()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_accept_compare(
                                    block.clone(),
                                    copy.clone(),
                                    folder.clone(),
                                    window,
                                    cx,
                                )
                            })),
                    ),
            );
        }
        table
    }

    /// Blocks that cannot be accepted: missing from the written copy or
    /// whose source failed in the import. Shown by name, without Accept.
    fn accept_unacceptable(
        &self,
        missing: &[String],
        failed: &[String],
        cx: &mut Context<Self>,
    ) -> Div {
        let mut list = v_flex().gap_1();
        for name in missing {
            list = list.child(
                h_flex()
                    .gap_2()
                    .child(div().w(px(72.)).text_sm().child(name.clone()))
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .child("missing from the written copy"),
                    ),
            );
        }
        for name in failed {
            list = list.child(
                h_flex()
                    .gap_2()
                    .child(div().w(px(72.)).text_sm().child(name.clone()))
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .child("source failed in the import"),
                    ),
            );
        }
        v_flex()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Blocks that cannot be accepted"),
            )
            .child(list)
    }

    fn open_accept_compare(
        &mut self,
        block: String,
        copy: Option<PathBuf>,
        folder: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.guide.accept_busy {
            return;
        }
        self.guide.accept_busy = true;
        self.guide.clear_accept_message();
        let project = self.project.path.clone();
        self.guide.accept_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    accept::compare(&project, &block, copy.as_deref(), Some(&folder))
                        .map_err(|f| f.message())
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.guide.accept_busy = false;
                match result {
                    Ok(comparison) => {
                        let at = comparison.lines.iter().position(|line| line.differs);
                        this.guide.accept_at = at;
                        this.guide.accept_scroll = UniformListScrollHandle::new();
                        if let Some(at) = at {
                            this.guide
                                .accept_scroll
                                .scroll_to_item(at, ScrollStrategy::Center);
                        }
                        this.guide.accept_open = Some(comparison);
                        this.guide.clear_accept_message();
                        this.guide
                            .accept_reason
                            .update(cx, |input, cx| input.set_value(String::new(), window, cx));
                    }
                    Err(message) => {
                        this.guide.accept_open = None;
                        this.guide.show_accept_message(message, true);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn comparison_panel(&self, comparison: &Comparison, cx: &mut Context<Self>) -> Div {
        let row = &comparison.row;
        let mut panel = v_flex()
            .gap_2()
            .p_2()
            .rounded(px(6.))
            .border_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .text_sm()
                            .child(format!("{}: {}", row.block, row.detail)),
                    )
                    .child(muted(
                        format!("{} different", plural(comparison.diff_lines, "code line")),
                        cx,
                    )),
            );
        if comparison.diff_lines == 0 {
            panel = panel.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().warning)
                    .child(format!("no code line differs: {}", row.detail)),
            );
        } else {
            panel = panel
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new("guide-accept-prev")
                                .label("Previous difference")
                                .small()
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.step_accept_diff(false, cx)),
                                ),
                        )
                        .child(
                            Button::new("guide-accept-next")
                                .label("Next difference")
                                .small()
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.step_accept_diff(true, cx)),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .gap_1()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(div().w(px(36.)))
                                .child("Original"),
                        )
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(div().w(px(36.)))
                                .child("Written copy"),
                        ),
                )
                .child(self.diff_text(comparison, cx));
        }
        let state = match (row.state, row.changed) {
            (AcceptState::Accepted, _) => "accepted".to_owned(),
            (AcceptState::Edited, _) => "edited by you".to_owned(),
            (AcceptState::Kept, _) => "original kept, not in the copy yet".to_owned(),
            (AcceptState::ToDecide, true) => "block changed: to decide again".to_owned(),
            (AcceptState::ToDecide, false) => "to decide".to_owned(),
        };
        panel = panel.child(div().text_sm().whitespace_nowrap().child(state));
        if let (Some(by), Some(at)) = (&row.by, &row.at) {
            let reason = row.reason.as_deref().unwrap_or("");
            let at = crate::sys::text::at_text(at);
            let when = if at.is_empty() {
                String::new()
            } else {
                format!(" at {at}")
            };
            panel = panel.child(muted(
                format!(
                    "{} by {by}{when}{}",
                    match row.state {
                        AcceptState::Kept => "kept",
                        _ => "accepted",
                    },
                    if reason.is_empty() {
                        String::new()
                    } else {
                        format!(": {reason}")
                    }
                ),
                cx,
            ));
        }
        let busy = self.guide.accept_busy || self.keep_active(cx);
        match row.state {
            AcceptState::Edited => {
                panel = panel.child(muted(Self::edited_note(), cx));
            }
            AcceptState::Kept => {
                let keep_button = self.keep_action(row, "guide-keep-put-back", cx);
                panel = panel.child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(muted(
                            "this block stays the original in every build; write into STEP 7 again to put it in the copy",
                            cx,
                        ))
                        .when_some(keep_button, |row, button| row.child(button)),
                );
            }
            AcceptState::Accepted => {
                let keep_button = self.keep_action(row, "guide-keep-current", cx);
                panel = panel.child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            Button::new("guide-accept-withdraw")
                                .label("Withdraw")
                                .small()
                                .disabled(busy)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.withdraw_current_diff(window, cx)
                                })),
                        )
                        .when_some(keep_button, |row, button| row.child(button)),
                );
            }
            AcceptState::ToDecide => {
                let keep_button = self.keep_action(row, "guide-keep-current", cx);
                panel = panel.child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&self.guide.accept_reason).small()),
                        )
                        .child(
                            Button::new("guide-accept-take")
                                .label("Accept")
                                .primary()
                                .small()
                                .disabled(busy)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.accept_current_diff(window, cx)
                                })),
                        )
                        .when_some(keep_button, |row, button| row.child(button)),
                );
            }
        }
        panel
    }

    fn diff_text(&self, comparison: &Comparison, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let height = comparison.lines.len().clamp(1, 20) as f32 * 18.;
        uniform_list(
            "guide-accept-diff",
            comparison.lines.len(),
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                let active = this.guide.accept_at;
                let theme = cx.theme().clone();
                let Some(comparison) = &this.guide.accept_open else {
                    return Vec::new();
                };
                range
                    .map(|index| {
                        let line = &comparison.lines[index];
                        let cell = |cell: &Option<accept::LineCell>| {
                            let text = cell.as_ref().map_or_else(String::new, |c| c.text.clone());
                            let number = cell
                                .as_ref()
                                .map_or_else(String::new, |c| c.number.to_string());
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(
                                    div()
                                        .w(px(36.))
                                        .text_color(theme.muted_foreground)
                                        .child(number),
                                )
                                .child(div().min_w_0().whitespace_nowrap().child(text))
                        };
                        h_flex()
                            .id(("guide-accept-row", index))
                            .w_full()
                            .h(px(18.))
                            .when(line.differs, |row| row.bg(theme.warning))
                            .when(active == Some(index), |row| {
                                row.border_l_2().border_color(theme.accent)
                            })
                            .child(cell(&line.left))
                            .child(cell(&line.right))
                            .into_any_element()
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .h(px(height))
        .track_scroll(&self.guide.accept_scroll)
        .rounded(px(4.))
        .border_1()
        .border_color(theme.border)
        .font_family(theme.mono_font_family.clone())
        .text_xs()
    }

    fn step_accept_diff(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(comparison) = &self.guide.accept_open else {
            return;
        };
        let groups = Self::differing_groups(&comparison.lines);
        let current = self
            .guide
            .accept_at
            .and_then(|at| Self::group_position(&comparison.lines, &groups, at));
        let Some(target) = Self::next_group(&groups, current, forward) else {
            return;
        };
        self.guide.accept_at = Some(target);
        self.guide
            .accept_scroll
            .scroll_to_item(target, ScrollStrategy::Center);
        cx.notify();
    }

    fn accept_current_diff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.guide.accept_busy || self.keep_active(cx) {
            return;
        }
        let Some(comparison) = self.guide.accept_open.clone() else {
            return;
        };
        let reason = field_text(&self.guide.accept_reason, cx);
        let copy = self
            .summary
            .report()
            .and_then(|report| report.accept.copy.clone())
            .map(PathBuf::from);
        let project = self.project.path.clone();
        let block = comparison.row.block.clone();
        let folder = comparison.row.folder.clone();
        let hash = comparison.row.hash.clone();
        self.guide.accept_busy = true;
        self.guide.clear_accept_message();
        self.guide.accept_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    accept::accept(
                        &project,
                        &block,
                        &reason,
                        &hash,
                        copy.as_deref(),
                        Some(&folder),
                    )
                    .map_err(|f| f.message())
                })
                .await;
            this.update_in(cx, |this, _, cx| {
                this.guide.accept_busy = false;
                match result {
                    Ok(accepted) => {
                        this.guide.accept_open = Some(accepted);
                        this.guide
                            .show_accept_message("The difference was accepted.", false);
                        this.read_summary(cx);
                    }
                    Err(message) => {
                        this.guide.show_accept_message(message, true);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn withdraw_current_diff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.guide.accept_busy || self.keep_active(cx) {
            return;
        }
        let Some(comparison) = self.guide.accept_open.clone() else {
            return;
        };
        let project = self.project.path.clone();
        let block = comparison.row.block.clone();
        let folder = comparison.row.folder.clone();
        let copy = self
            .summary
            .report()
            .and_then(|report| report.accept.copy.clone())
            .map(PathBuf::from);
        self.guide.accept_busy = true;
        self.guide.clear_accept_message();
        self.guide.accept_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    accept::withdraw(&project, &block, Some(&folder)).map_err(|f| f.message())?;
                    accept::compare(&project, &block, copy.as_deref(), Some(&folder))
                        .map_err(|f| f.message())
                })
                .await;
            this.update_in(cx, |this, _, cx| {
                this.guide.accept_busy = false;
                match result {
                    Ok(refreshed) => {
                        this.guide.accept_open = Some(refreshed);
                        this.guide
                            .show_accept_message("The decision was withdrawn.", false);
                        this.read_summary(cx);
                    }
                    Err(message) => {
                        this.guide.show_accept_message(message, true);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}

impl Workbench {
    /// What the comparison says for a block the user edited in the `.sclb`: it is the user's
    /// own change, not an unaccepted difference.
    fn edited_note() -> &'static str {
        "this is your own change; nothing has to be accepted"
    }

    /// The first line of each run of adjacent differing lines.
    fn differing_groups(lines: &[accept::DiffLine]) -> Vec<usize> {
        let mut starts = Vec::new();
        let mut previous_differs = false;
        for (index, line) in lines.iter().enumerate() {
            if line.differs && !previous_differs {
                starts.push(index);
            }
            previous_differs = line.differs;
        }
        starts
    }

    /// The index of the group holding `at`, if that line differs.
    fn group_position(lines: &[accept::DiffLine], groups: &[usize], at: usize) -> Option<usize> {
        let line = lines.get(at)?;
        if !line.differs {
            return None;
        }
        groups.iter().rposition(|&start| start <= at)
    }

    /// The first line of the next (or previous) group, wrapping at the ends.
    fn next_group(groups: &[usize], current: Option<usize>, forward: bool) -> Option<usize> {
        if groups.is_empty() {
            return None;
        }
        let index = match (current, forward) {
            (None, true) => 0,
            (None, false) => groups.len() - 1,
            (Some(pos), true) => (pos + 1) % groups.len(),
            (Some(pos), false) => (pos + groups.len() - 1) % groups.len(),
        };
        Some(groups[index])
    }
}

#[cfg(test)]
mod tests {
    use super::Workbench;
    use sclbench_cli::project::verify::accept;

    fn lines(diff: &[bool]) -> Vec<accept::DiffLine> {
        diff.iter()
            .map(|&differs| accept::DiffLine {
                left: None,
                right: None,
                differs,
            })
            .collect()
    }

    #[test]
    fn an_edited_block_is_your_own_change_not_an_unaccepted_difference() {
        let note = super::Workbench::edited_note();
        assert!(note.contains("your own change"), "{note}");
        assert!(note.contains("nothing has to be accepted"), "{note}");
        assert!(!note.contains("not accepted"), "{note}");
    }

    #[test]
    fn next_and_previous_move_by_groups_of_adjacent_lines() {
        let text = lines(&[false, true, true, false, true, false, true, true]);
        let groups = Workbench::differing_groups(&text);
        assert_eq!(groups, vec![1, 4, 6]);
        assert_eq!(Workbench::group_position(&text, &groups, 2), Some(0));
        assert_eq!(Workbench::group_position(&text, &groups, 4), Some(1));
        assert_eq!(Workbench::group_position(&text, &groups, 5), None);
        assert_eq!(Workbench::group_position(&text, &groups, 3), None);
        assert_eq!(Workbench::group_position(&text, &groups, 7), Some(2));
        assert_eq!(Workbench::next_group(&groups, None, true), Some(1));
        assert_eq!(Workbench::next_group(&groups, Some(0), true), Some(4));
        assert_eq!(Workbench::next_group(&groups, Some(1), true), Some(6));
        assert_eq!(Workbench::next_group(&groups, Some(2), true), Some(1));
        assert_eq!(Workbench::next_group(&groups, None, false), Some(6));
        assert_eq!(Workbench::next_group(&groups, Some(0), false), Some(6));
        assert_eq!(Workbench::next_group(&groups, Some(1), false), Some(1));
        assert_eq!(Workbench::next_group(&[], None, true), None);
    }
}
