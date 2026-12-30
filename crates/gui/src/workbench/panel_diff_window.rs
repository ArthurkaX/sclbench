//! The panel comparison window on top of the workbench: slots A and B,
//! sections, rows and the A | B detail, drawn from the pure state in
//! [`super::panel_diff`].

use super::panel_diff::{
    ComparisonView, DetailField, PanelDiffState, Pill, Row, SectionId, SectionView, SlotSide,
    Status, VerdictKind,
};
use crate::workbench::Workbench;
use crate::workbench::widgets::progress_bar;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    popover::Popover,
    scroll::{Scrollbar, ScrollbarMode},
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use sclbench_cli::hmi::diff::PanelSource;
use std::sync::Arc;

const SUBTITLE: &str = "Read-only comparison · nothing is written to the project or to either file · \
     Panel users and passwords are never shown";

/// Masks the clipped top part of the first row in the scrolling row list, so a
/// row that is scrolled out above the viewport does not show as a fragment
/// under the section note.
struct TopRowMask {
    background: Hsla,
}

impl UniformListDecoration for TopRowMask {
    fn compute(
        &self,
        _visible_range: std::ops::Range<usize>,
        _bounds: Bounds<Pixels>,
        scroll_offset: Point<Pixels>,
        item_height: Pixels,
        _item_count: usize,
        _window: &mut Window,
        _cx: &mut App,
    ) -> AnyElement {
        let scroll_top = -scroll_offset.y.to_f64();
        let item_height = item_height.to_f64();
        let hide = if scroll_top > 0.0 && item_height > 0.0 {
            let remainder = scroll_top % item_height;
            if remainder > 0.0 {
                item_height - remainder
            } else {
                0.0
            }
        } else {
            0.0
        };
        if hide <= 0.0 {
            return div().into_any_element();
        }
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .absolute()
                    .top(px((-scroll_offset.y).to_f64() as f32))
                    .left_0()
                    .right_0()
                    .h(px(hide as f32))
                    .bg(self.background),
            )
            .into_any_element()
    }
}

impl Workbench {
    pub(in crate::workbench) fn open_panel_diff(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let kept = self
            .guide
            .evidence
            .shown()
            .map_or_else(Vec::new, |evidence| {
                evidence
                    .panels
                    .iter()
                    .map(|panel| panel.kept.name.clone())
                    .collect()
            });
        self.panel_diff = Some(Arc::new(PanelDiffState::new(
            self.project.path.clone(),
            kept,
        )));
        self.panel_diff_filter
            .update(cx, |input, cx| input.set_value(String::new(), window, cx));
        self.panel_diff_scroll = UniformListScrollHandle::new();
        self.panel_diff_rail_scroll = ScrollHandle::new();
        self.panel_diff_detail_scroll = ScrollHandle::new();
        self.panel_diff_verdict_scroll = ScrollHandle::new();
        self.panel_diff_section_note_scroll = ScrollHandle::new();
        self.focus.focus(window, cx);
        self.start_panel_diff_read(window, cx);
        cx.notify();
    }

    pub(in crate::workbench) fn close_panel_diff(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.panel_diff = None;
        self.panel_diff_task = None;
        self.panel_diff_dialog = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub(in crate::workbench) fn start_panel_diff_read(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = &mut self.panel_diff else {
            return;
        };
        let Some((generation, a, b)) = Arc::make_mut(state).begin_read() else {
            cx.notify();
            return;
        };
        cx.notify();
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { sclbench_cli::hmi::diff::compare_sources(&a, &b) })
                .await;
            this.update_in(cx, |this, window, cx| {
                let accepted = this
                    .panel_diff
                    .as_mut()
                    .is_some_and(|state| Arc::make_mut(state).finish_read(generation, result));
                if accepted {
                    this.panel_diff_task = None;
                    this.panel_diff_scroll = UniformListScrollHandle::new();
                    this.panel_diff_verdict_scroll = ScrollHandle::new();
                    this.panel_diff_section_note_scroll = ScrollHandle::new();
                    this.focus.focus(window, cx);
                    cx.notify();
                }
            })
            .ok();
        });
        self.panel_diff_task = Some(task);
    }

    fn browse_panel_diff_slot(
        &mut self,
        side: SlotSide,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(state) = &mut self.panel_diff {
            Arc::make_mut(state).clear_browse_error();
        }
        cx.notify();
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        let task = cx.spawn_in(window, async move |this, cx| match picked.await {
            Ok(Ok(Some(paths))) => {
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                this.update_in(cx, |this, window, cx| {
                    if let Some(state) = &mut this.panel_diff {
                        Arc::make_mut(state).set_path(side, path);
                    }
                    this.start_panel_diff_read(window, cx);
                })
                .ok();
            }
            Ok(Err(error)) => {
                this.update_in(cx, |this, _window, cx| {
                    if let Some(state) = &mut this.panel_diff {
                        Arc::make_mut(state).browse_failed(side, error.to_string());
                    }
                    cx.notify();
                })
                .ok();
            }
            _ => {}
        });
        self.panel_diff_dialog = Some(task);
    }

    fn choose_panel_diff_kept(
        &mut self,
        side: SlotSide,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(state) = &mut self.panel_diff {
            Arc::make_mut(state).set_kept(side, name);
        }
        self.start_panel_diff_read(window, cx);
    }

    fn swap_panel_diff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(state) = &mut self.panel_diff {
            Arc::make_mut(state).swap_slots();
        }
        self.start_panel_diff_read(window, cx);
    }

    fn on_panel_diff_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        if event.keystroke.modifiers.control && key == "f" {
            if self.panel_diff.is_some() {
                self.panel_diff_filter.update(cx, |input, cx| {
                    input.focus(window, cx);
                    input.select_all(window, cx);
                });
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        if key == "escape" {
            let closed_menu = self
                .panel_diff
                .as_mut()
                .is_some_and(|state| Arc::make_mut(state).close_kept_menu());
            if closed_menu {
                cx.notify();
                return;
            }
            let had_filter = self
                .panel_diff
                .as_ref()
                .is_some_and(|state| !state.filter().is_empty());
            if had_filter {
                self.panel_diff_filter
                    .update(cx, |input, cx| input.set_value(String::new(), window, cx));
                if let Some(state) = &mut self.panel_diff {
                    Arc::make_mut(state).clear_filter();
                }
                cx.stop_propagation();
                cx.notify();
                return;
            }
            let closed_details = self
                .panel_diff
                .as_mut()
                .is_some_and(|state| Arc::make_mut(state).close_open_details());
            if closed_details {
                cx.stop_propagation();
                cx.notify();
                return;
            }
            self.close_panel_diff(window, cx);
            return;
        }
        if self
            .panel_diff_filter
            .read(cx)
            .focus_handle(cx)
            .is_focused(window)
        {
            return;
        }
        let Some(state) = &mut self.panel_diff else {
            return;
        };
        let state = Arc::make_mut(state);
        let scroll_to_selected = |state: &PanelDiffState, scroll: &UniformListScrollHandle| {
            if let Some(position) = state.selected_visible_position() {
                scroll.scroll_to_item(position, ScrollStrategy::Top);
            }
        };
        match key {
            "f5" => {
                self.start_panel_diff_read(window, cx);
                return;
            }
            "up" => {
                state.move_row(-1);
                scroll_to_selected(state, &self.panel_diff_scroll);
            }
            "down" => {
                state.move_row(1);
                scroll_to_selected(state, &self.panel_diff_scroll);
            }
            "n" => {
                if state.next_diff(true) {
                    scroll_to_selected(state, &self.panel_diff_scroll);
                }
            }
            "p" => {
                if state.next_diff(false) {
                    scroll_to_selected(state, &self.panel_diff_scroll);
                }
            }
            "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" => {
                if let Some(id) = key
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| n.checked_sub(1))
                    .and_then(|index| SectionId::ALL.get(index))
                {
                    state.select_section(*id);
                    self.panel_diff_scroll
                        .scroll_to_item(0, ScrollStrategy::Top);
                }
            }
            _ => return,
        }
        cx.notify();
    }

    pub(in crate::workbench) fn render_panel_diff(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(state) = self.panel_diff.as_ref().map(Arc::clone) else {
            return div().into_any_element();
        };
        let theme = cx.theme().clone();
        let workbench = cx.entity();
        let body = match &state.status {
            Status::Ready(view) => self.render_panel_diff_ready(&state, view, cx),
            _ => self.render_panel_diff_status(&state, window, cx),
        };
        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(theme.background)
            .text_color(theme.foreground)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_panel_diff_key))
            .child(
                h_flex()
                    .flex_none()
                    .px_4()
                    .py_2()
                    .gap_3()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(div().text_xl().child("Compare panels"))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child(SUBTITLE),
                            ),
                    )
                    .child(
                        Button::new("panel-diff-close-top")
                            .label("Close")
                            .small()
                            .on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.close_panel_diff(window, cx)
                                }),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .flex_none()
                    .w_full()
                    .min_w_0()
                    .px_4()
                    .py_2()
                    .gap_3()
                    .items_center()
                    .child(self.panel_diff_slot(&state, SlotSide::A, workbench.clone(), cx))
                    .child(
                        Button::new("panel-diff-swap")
                            .label("⇄ Swap A/B")
                            .small()
                            .disabled(!state.can_read())
                            .on_click(
                                cx.listener(|this, _, window, cx| this.swap_panel_diff(window, cx)),
                            ),
                    )
                    .child(self.panel_diff_slot(&state, SlotSide::B, workbench.clone(), cx)),
            )
            .children(self.render_panel_diff_verdict(&state, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .child(body),
            )
            .child(self.render_panel_diff_footer(&state, cx))
            .into_any_element()
    }

    fn panel_diff_slot(
        &self,
        state: &PanelDiffState,
        side: SlotSide,
        workbench: Entity<Workbench>,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = cx.theme();
        let side_index = match side {
            SlotSide::A => 0usize,
            SlotSide::B => 1usize,
        };
        let slot = match side {
            SlotSide::A => &state.a,
            SlotSide::B => &state.b,
        };
        let swapped = workbench.clone();
        let kept = state.kept_panels.clone();
        let has_kept = !kept.is_empty();
        let menu_workbench = workbench.clone();
        let kept_menu = Popover::new(("panel-diff-kept", side_index))
            .open(state.kept_menu == Some(side))
            .on_open_change(move |open, _window, cx| {
                let target = menu_workbench.clone();
                target.update(cx, |this, cx| {
                    if let Some(state) = &mut this.panel_diff {
                        Arc::make_mut(state).set_kept_menu(open.then_some(side));
                    }
                    cx.notify();
                });
            })
            .trigger(
                Button::new(("panel-diff-project", side_index))
                    .label("From project")
                    .small()
                    .disabled(!has_kept)
                    .when(!has_kept, |button| {
                        button.tooltip("No panels or .hmi projects are kept in this project yet.")
                    }),
            )
            .content(move |_, _, cx| {
                let names = kept.clone();
                let mut body = v_flex().gap_1().min_w(px(220.));
                if names.is_empty() {
                    body = body.child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child("No panels or .hmi projects are kept in this project yet."),
                    );
                }
                for (index, name) in names.into_iter().enumerate() {
                    let target = swapped.clone();
                    let chosen = name.clone();
                    body = body.child(
                        Button::new(("panel-diff-kept-name", index))
                            .label(name)
                            .small()
                            .ghost()
                            .on_click(move |_, window, cx| {
                                target.update(cx, |this, cx| {
                                    this.choose_panel_diff_kept(side, &chosen, window, cx)
                                });
                            }),
                    );
                }
                body
            });
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_1()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .size(px(20.))
                            .rounded_full()
                            .bg(theme.accent)
                            .text_color(theme.accent_foreground)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .child(side.letter()),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(slot.name())),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .truncate()
                    .child(
                        if matches!(&state.status, Status::Error(error) if error.slot == side) {
                            "cannot be read".to_owned()
                        } else if !slot.meta.is_empty() {
                            slot.meta.clone()
                        } else {
                            match &slot.source {
                                Some(PanelSource::Kept { .. }) => "kept in project".to_owned(),
                                Some(PanelSource::Path(path)) => {
                                    format!("disk · {}", path.display())
                                }
                                None => String::new(),
                            }
                        },
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new(("panel-diff-browse", side_index))
                            .label("Browse...")
                            .small()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.browse_panel_diff_slot(side, window, cx)
                            })),
                    )
                    .child(kept_menu),
            )
            .when_some(
                state
                    .browse_error
                    .as_ref()
                    .filter(|error| error.slot == side)
                    .map(|error| error.message.clone()),
                |card, message| {
                    card.child(
                        div()
                            .text_xs()
                            .text_color(theme.danger)
                            .whitespace_normal()
                            .child(format!(
                                "Could not open the file dialog: {message}. Paste a path or keep the panel in the project instead."
                            )),
                    )
                },
            )
    }

    fn render_panel_diff_status(
        &self,
        state: &PanelDiffState,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        match &state.status {
            Status::Loading => v_flex()
                .p_4()
                .gap_2()
                .child(
                    div()
                        .text_lg()
                        .child("Reading both panels and comparing them…"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child("Running in the background."),
                )
                .child(progress_bar("panel-diff-loading", None, cx)),
            Status::Error(error) => {
                let slot_name = match error.slot {
                    SlotSide::A => state.a.name(),
                    SlotSide::B => state.b.name(),
                };
                let (slot_letter, other) = match error.slot {
                    SlotSide::A => ("A", "B"),
                    SlotSide::B => ("B", "A"),
                };
                v_flex()
                    .p_4()
                    .gap_3()
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .size(px(10.))
                                    .rounded_full()
                                    .bg(theme.danger),
                            )
                            .child(
                                div()
                                    .text_lg()
                                    .child(format!("Could not compare: slot {slot_letter} cannot be read.")),
                            ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .child(format!(
                                "Fix or replace the file in slot {slot_letter}, then click Compare again."
                            )),
                    )
                    .child(
                        v_flex()
                            .p_3()
                            .gap_1()
                            .rounded_md()
                            .border_1()
                            .border_color(theme.border)
                            .child(div().text_sm().child(slot_name))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.danger)
                                    .child(error.message.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "Check that slot {slot_letter} is a WinCC flexible .psb/.fwx backup or .hmi project database; slot {other} stays as it is."
                            )),
                    )
                    .child(
                        h_flex().gap_2().child(
                            Button::new("panel-diff-retry")
                                .label("Compare again")
                                .primary()
                                .small()
                                .disabled(!state.can_read())
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.start_panel_diff_read(window, cx)
                                })),
                        ),
                    )
            }
            Status::Idle | Status::Ready(_) => v_flex()
                .p_4()
                .gap_3()
                .child(
                    div()
                        .text_lg()
                        .child("Choose two panels or .hmi projects, then compare."),
                )
                .child(
                    h_flex().gap_2().child(
                        Button::new("panel-diff-compare")
                            .label("Compare")
                            .primary()
                            .small()
                            .disabled(!state.can_read() || matches!(state.status, Status::Loading))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.start_panel_diff_read(window, cx)
                            })),
                    ),
                ),
        }
        .into_any_element()
    }

    fn render_panel_diff_verdict(
        &self,
        state: &PanelDiffState,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let theme = cx.theme();
        let view = state.view()?;
        let (color, main, sub) = match view.verdict.kind {
            VerdictKind::Equal => (
                theme.success,
                view.verdict.main.clone(),
                view.verdict.sub.clone(),
            ),
            VerdictKind::Difference | VerdictKind::Partial => (
                theme.warning,
                view.verdict.main.clone(),
                view.verdict.sub.clone(),
            ),
            VerdictKind::Unrelated => (
                theme.danger,
                view.verdict.main.clone(),
                view.verdict.sub.clone(),
            ),
        };
        Some(
            v_flex()
                .flex_none()
                .mx_4()
                .mb_1()
                .px_3()
                .py_2()
                .gap_1()
                .rounded_md()
                .border_1()
                .border_color(theme.border)
                .bg(theme.muted.opacity(0.12))
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(div().size(px(10.)).rounded_full().bg(color))
                        .child(div().text_lg().child(main)),
                )
                .when(!sub.is_empty(), |card| {
                    card.child(
                        div()
                            .text_sm()
                            .whitespace_normal()
                            .text_color(theme.muted_foreground)
                            .child(sub),
                    )
                })
                .when(!view.verdict.not_compared.is_empty(), |card| {
                    card.child(
                        h_flex().gap_2().items_center().child(
                            Button::new("panel-diff-not-compared-toggle")
                                .label(if state.not_compared_open {
                                    "Hide details"
                                } else {
                                    "Details"
                                })
                                .small()
                                .ghost()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(state) = &mut this.panel_diff {
                                        Arc::make_mut(state).toggle_not_compared();
                                    }
                                    cx.notify();
                                })),
                        ),
                    )
                })
                .when(
                    state.not_compared_open && !view.verdict.not_compared.is_empty(),
                    |card| {
                        let scroll = &self.panel_diff_verdict_scroll;
                        card.child(
                            div()
                                .relative()
                                .w_full()
                                .max_h(px(88.))
                                .child(
                                    v_flex()
                                        .id("panel-diff-not-compared-list")
                                        .max_h(px(88.))
                                        .overflow_y_scroll()
                                        .track_scroll(scroll)
                                        .gap_1()
                                        .children(view.verdict.not_compared.iter().map(|line| {
                                            div()
                                                .text_xs()
                                                .whitespace_normal()
                                                .text_color(theme.muted_foreground)
                                                .child(format!("• {line}"))
                                        })),
                                )
                                .child(Scrollbar::vertical(scroll).mode(ScrollbarMode::Always)),
                        )
                    },
                ),
        )
    }

    fn render_panel_diff_ready(
        &mut self,
        state: &PanelDiffState,
        view: &ComparisonView,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let active = state.active;
        let sections = &view.sections;
        let rail_scroll = &self.panel_diff_rail_scroll;
        let rail = v_flex()
            .w(px(248.))
            .flex_none()
            .h_full()
            .min_h_0()
            .border_r_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_none()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("SECTIONS"),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        v_flex()
                            .id("panel-diff-section-list")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(rail_scroll)
                            .children(sections.iter().enumerate().map(|(index, section)| {
                                let is_active = section.id == active;
                                let id = section.id;
                                let badge = if section.not_read {
                                    div()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child("not read")
                                } else {
                                    div()
                                        .text_xs()
                                        .when(section.count > 0, |b| {
                                            b.px_2()
                                                .py_0p5()
                                                .rounded_full()
                                                .bg(theme.warning.opacity(0.2))
                                                .text_color(theme.warning)
                                        })
                                        .child(section.count.to_string())
                                };
                                h_flex()
                                    .id(("panel-diff-section", index))
                                    .mx_2()
                                    .px_3()
                                    .py_2()
                                    .gap_2()
                                    .items_center()
                                    .rounded_md()
                                    .when(is_active, |row| {
                                        row.bg(theme.list_active)
                                            .border_1()
                                            .border_color(theme.list_active_border)
                                    })
                                    .when(!is_active, |row| {
                                        row.hover(|style| style.bg(theme.list_hover))
                                    })
                                    .child(
                                        div()
                                            .flex_none()
                                            .w(px(12.))
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .child((index + 1).to_string()),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_sm()
                                            .child(section.id.title()),
                                    )
                                    .child(badge)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(state) = &mut this.panel_diff {
                                            Arc::make_mut(state).select_section(id);
                                        }
                                        this.panel_diff_scroll
                                            .scroll_to_item(0, ScrollStrategy::Top);
                                        this.panel_diff_detail_scroll = ScrollHandle::new();
                                        this.panel_diff_section_note_scroll = ScrollHandle::new();
                                        cx.notify();
                                    }))
                            })),
                    )
                    .child(Scrollbar::vertical(rail_scroll).mode(ScrollbarMode::Always)),
            )
            .into_any_element();
        let active_section = sections.iter().find(|s| s.id == active);
        let middle = self.render_panel_diff_rows(state, active_section, cx);
        let detail = self.render_panel_diff_detail(state, active_section, cx);
        h_flex()
            .size_full()
            .min_h_0()
            .child(rail)
            .child(middle)
            .child(detail)
            .into_any_element()
    }

    fn render_panel_diff_rows(
        &self,
        state: &PanelDiffState,
        section: Option<&SectionView>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let Some(section) = section else {
            return div().flex_1().into_any_element();
        };
        let row_count = section.rows.len();
        let visible_count = state.visible_row_count();
        let mut list = v_flex()
            .w(px(280.))
            .flex_none()
            .h_full()
            .min_h_0()
            .border_r_1()
            .border_color(theme.border);
        list = list.child(
            h_flex()
                .px_3()
                .py_1()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(section.id.title()),
                )
                .child(div().text_xs().text_color(theme.muted_foreground).child(
                    match section.not_read {
                        true => "not read".to_owned(),
                        false if state.filter().is_empty() => format!(
                            "{row_count} {}",
                            if row_count == 1 { "row" } else { "rows" }
                        ),
                        false => format!(
                            "{visible_count} of {row_count} {}",
                            if row_count == 1 { "row" } else { "rows" }
                        ),
                    },
                )),
        );
        if !section.not_read {
            list = list.child(
                div()
                    .mx_2()
                    .mb_0p5()
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "down" {
                            this.focus.focus(window, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }))
                    .child(Input::new(&self.panel_diff_filter).small()),
            );
        }
        if section.note_count > 0 {
            list = list.child(
                h_flex()
                    .mx_3()
                    .mt_1()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "Not compared here: {} {}",
                                section.note_count,
                                if section.note_count == 1 {
                                    "item"
                                } else {
                                    "items"
                                }
                            )),
                    )
                    .child(
                        Button::new("panel-diff-section-note-toggle")
                            .label(if state.section_note_open {
                                "Hide"
                            } else {
                                "Details"
                            })
                            .small()
                            .ghost()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(state) = &mut this.panel_diff {
                                    Arc::make_mut(state).toggle_section_note();
                                }
                                cx.notify();
                            })),
                    ),
            );
        }
        if state.section_note_open
            && let Some(note) = &section.note
        {
            let note_scroll = &self.panel_diff_section_note_scroll;
            list = list.child(
                div()
                    .relative()
                    .mx_3()
                    .mt_0p5()
                    .max_h(px(76.))
                    .child(
                        div()
                            .id("panel-diff-section-note")
                            .max_h(px(76.))
                            .overflow_y_scroll()
                            .track_scroll(note_scroll)
                            .px_2()
                            .py_0p5()
                            .rounded_md()
                            .bg(theme.warning.opacity(0.12))
                            .text_xs()
                            .whitespace_normal()
                            .child(note.clone()),
                    )
                    .child(Scrollbar::vertical(note_scroll).mode(ScrollbarMode::Always)),
            );
        }
        if let Some(skipped) = &section.skipped {
            list = list.child(
                div()
                    .mx_3()
                    .mt_2()
                    .p_2()
                    .rounded_md()
                    .bg(theme.warning.opacity(0.12))
                    .text_sm()
                    .whitespace_normal()
                    .child(skipped.clone()),
            );
        }
        if section.not_read {
            list = list.child(
                div()
                    .p_3()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(format!(
                        "This .hmi project does not give {} (not read).",
                        section.id.title().to_lowercase()
                    )),
            );
        } else if visible_count == 0 {
            list = list.child(
                div()
                    .p_3()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(match state.filter().is_empty() {
                        true => "No differences in this section.".to_owned(),
                        false => "No rows match the filter.".to_owned(),
                    }),
            );
        } else {
            let scroll = &self.panel_diff_scroll;
            list = list.child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        uniform_list(
                            "panel-diff-row-list",
                            visible_count,
                            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                                let selected =
                                    this.panel_diff.as_ref().map_or(0, |state| state.selected);
                                let filtered = this
                                    .panel_diff
                                    .as_ref()
                                    .map(|state| state.filtered_rows().to_vec())
                                    .unwrap_or_default();
                                let rows = this
                                    .panel_diff
                                    .as_ref()
                                    .and_then(|state| state.active_section())
                                    .map(|section| &section.rows);
                                let Some(rows) = rows else {
                                    return Vec::new();
                                };
                                range
                                    .filter_map(|visible_index| {
                                        let row_index = *filtered.get(visible_index)?;
                                        rows.get(row_index).map(|row| {
                                            this.panel_diff_row(
                                                row,
                                                row_index,
                                                row_index == selected,
                                                cx,
                                            )
                                        })
                                    })
                                    .collect::<Vec<_>>()
                            }),
                        )
                        .size_full()
                        .track_scroll(scroll)
                        .with_decoration(TopRowMask {
                            background: theme.background,
                        }),
                    )
                    .child(Scrollbar::vertical(scroll).mode(ScrollbarMode::Always)),
            );
        }
        list.into_any_element()
    }

    fn panel_diff_row(
        &self,
        row: &Row,
        index: usize,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        h_flex()
            .id(("panel-diff-row", index))
            .w_full()
            .min_w_0()
            .px_3()
            .py_0p5()
            .gap_2()
            .items_start()
            .border_b_1()
            .border_color(theme.border)
            .when(selected, |r| {
                r.bg(theme.list_active)
                    .border_color(theme.list_active_border)
            })
            .when(!selected, |r| r.hover(|style| style.bg(theme.list_hover)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(div().text_sm().truncate().child(row.title.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .truncate()
                            .child(row.subtitle.clone()),
                    ),
            )
            .child(self.pill(row.pill, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(state) = &mut this.panel_diff {
                    Arc::make_mut(state).select_row(index);
                }
                cx.notify();
            }))
            .into_any_element()
    }

    fn pill(&self, pill: Pill, cx: &App) -> Div {
        let theme = cx.theme();
        let color = match pill {
            Pill::Changed => theme.warning,
            Pill::OnlyA | Pill::OnlyB => theme.danger,
            Pill::Internal | Pill::ProjectOnly | Pill::NotUnderstood => theme.muted_foreground,
        };
        div()
            .flex_none()
            .px_2()
            .py_0p5()
            .rounded_full()
            .text_xs()
            .bg(color.opacity(0.16))
            .text_color(color)
            .child(pill.label())
    }

    fn render_panel_diff_detail(
        &self,
        state: &PanelDiffState,
        section: Option<&SectionView>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let Some(section) = section else {
            return div().flex_1().into_any_element();
        };
        if section.not_read {
            return v_flex()
                .flex_1()
                .min_w_0()
                .p_4()
                .gap_2()
                .child(div().text_lg().child(section.id.title()))
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(format!(
                            "{} are not read from this file format, so there is nothing to show here.",
                            section.id.title()
                        )),
                )
                .into_any_element();
        }
        let Some(row) = state.selected_row() else {
            let no_match = !section.rows.is_empty() && state.filtered_rows().is_empty();
            if !no_match && section.note.is_none() {
                return div().flex_1().min_w_0().into_any_element();
            }
            return v_flex()
                .flex_1()
                .min_w_0()
                .p_4()
                .gap_2()
                .child(div().text_lg().child(section.id.title()))
                .when(no_match, |pane| {
                    pane.child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child("No rows match the filter."),
                    )
                })
                .when_some(section.note.clone(), |pane, note| {
                    pane.child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .whitespace_normal()
                            .child(note),
                    )
                })
                .into_any_element();
        };
        let fields = row.fields.clone();
        let detail_scroll = &self.panel_diff_detail_scroll;
        let detail = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .child(
                v_flex()
                    .size_full()
                    .id("panel-diff-detail")
                    .overflow_y_scroll()
                    .track_scroll(detail_scroll)
                    .p_4()
                    .gap_3()
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .whitespace_normal()
                                    .text_lg()
                                    .child(row.title.clone()),
                            )
                            .child(self.pill(row.pill, cx)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .whitespace_normal()
                            .child(row.subtitle.clone()),
                    )
                    .when_some(row.note.clone(), |pane, note| {
                        pane.child(
                            div()
                                .p_3()
                                .rounded_md()
                                .bg(theme.muted.opacity(0.12))
                                .text_sm()
                                .whitespace_normal()
                                .child(note),
                        )
                    })
                    .child(
                        h_flex()
                            .gap_0()
                            .border_b_1()
                            .border_color(theme.border)
                            .pb_1()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(div().w(px(128.)).flex_none().child("FIELD"))
                            .child(div().flex_1().min_w_0().px_2().child("A"))
                            .child(div().flex_1().min_w_0().px_2().child("B")),
                    )
                    .children(fields.iter().map(|field| self.detail_field(field, cx))),
            )
            .child(Scrollbar::vertical(detail_scroll).mode(ScrollbarMode::Always));
        detail.into_any_element()
    }

    fn detail_field(&self, field: &DetailField, cx: &App) -> Div {
        let theme = cx.theme();
        let differs = field.differs && field.a != field.b;
        let cell = |value: &Option<String>| {
            let text = match value {
                Some(value) => value.clone(),
                None => "not present".to_owned(),
            };
            div()
                .flex_1()
                .h_full()
                .min_w_0()
                .px_2()
                .py_1()
                .rounded_sm()
                .whitespace_normal()
                .text_sm()
                .when(value.is_none(), |c| c.text_color(theme.muted_foreground))
                .when(differs, |c| c.bg(theme.warning.opacity(0.14)))
                .child(text)
        };
        h_flex()
            .items_stretch()
            .gap_0()
            .py_1()
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .w(px(128.))
                    .flex_none()
                    .pr_2()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .whitespace_normal()
                    .child(field.name.clone()),
            )
            .child(cell(&field.a))
            .child(cell(&field.b))
    }

    fn render_panel_diff_footer(&self, state: &PanelDiffState, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let loading = matches!(state.status, Status::Loading);
        h_flex()
            .flex_none()
            .w_full()
            .min_w_0()
            .px_4()
            .py_2()
            .gap_4()
            .items_center()
            .flex_wrap()
            .border_t_1()
            .border_color(theme.border)
            .text_xs()
            .text_color(theme.muted_foreground)
            .child("Esc Clear filter, close details, then close")
            .child("Ctrl+F Filter")
            .child("1–9 Sections")
            .child("↑/↓ Row")
            .child("N / P Next / prev diff")
            .child("F5 Compare again")
            .child(div().flex_1())
            .child(
                Button::new("panel-diff-footer-compare")
                    .label("Compare again")
                    .small()
                    .disabled(!state.can_read() || loading)
                    .on_click(
                        cx.listener(|this, _, window, cx| this.start_panel_diff_read(window, cx)),
                    ),
            )
    }
}
