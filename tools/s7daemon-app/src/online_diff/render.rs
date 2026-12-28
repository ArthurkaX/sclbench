//! Rendering of the online-diff window: the top bar, the block list, the details pane, the
//! side-by-side diff, the restore confirmation and the footer.

mod code;
use super::{
    BAD, CHOSEN, CachedDiff, FOOT, HEAD, LIST, OnlineDiffView, RestoreUi, WELL, diff_header,
    names_header_note,
};
use super::{render_controls as controls, render_panels as panels};
use crate::theme::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use s7daemon::desktop::online_diff::{Block, Origin, State, Status};
use s7daemon::ops::review::Line;

impl OnlineDiffView {
    fn top(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let summary = self.summary;
        let filter = self.differences_only;
        let ignore_time = self.ignore_time();
        let check = controls::check_box("filter", filter, "Differences only").on_click(
            cx.listener(|v, _: &ClickEvent, _, cx| {
                v.toggle_filter();
                cx.notify();
            }),
        );
        let show_values = self.show_values();
        let values_check =
            controls::check_box("show-values", show_values, "Show DB value differences").on_click(
                cx.listener(|v, _: &ClickEvent, _, cx| {
                    v.toggle_values();
                    cx.notify();
                }),
            );
        let ignore_check = controls::check_box("ignore-time", ignore_time, "Ignore time stamps")
            .on_click(cx.listener(|v, _: &ClickEvent, _, cx| {
                v.toggle_ignore_time();
                cx.notify();
            }));
        let ignore_label_names = self.ignore_label_names;
        let ignore_label_check = controls::check_box(
            "ignore-label-names",
            ignore_label_names,
            "Ignore label names",
        )
        .on_click(cx.listener(|v, _: &ClickEvent, _, cx| {
            v.toggle_ignore_label_names(cx);
            cx.notify();
        }));
        let comments_check =
            controls::check_box("ignore-comments", self.ignore_comments, "Ignore comments")
                .on_click(cx.listener(|v, _: &ClickEvent, _, cx| {
                    v.toggle_ignore_comments();
                    cx.notify();
                }));
        let source_filter = self.source_filter();
        let source_check =
            controls::check_box("source-filter", source_filter, "Source out of sync").on_click(
                cx.listener(|v, _: &ClickEvent, _, cx| {
                    v.toggle_source_filter();
                    cx.notify();
                }),
            );
        let refresh = controls::bar_button("refresh", "Refresh", "F5", false)
            .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.refresh(cx)));
        let controls = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap_x(px(10.))
            .gap_y(px(6.))
            .child(check)
            .when(matches!(self.origin, Origin::Cpu | Origin::Upload), |d| {
                d.child(values_check)
                    .when(self.origin == Origin::Cpu, |d| d.child(ignore_check))
                    .child(ignore_label_check)
                    .child(comments_check)
                    .child(source_check)
            })
            .when(self.origin == Origin::Upload, |d| {
                d.child(
                    controls::bar_button("change-upload", "Change…", "", true).on_click(
                        cx.listener(|v, _: &ClickEvent, window, cx| {
                            v.change_upload(window, cx);
                            cx.notify();
                        }),
                    ),
                )
            })
            .child(refresh);
        div()
            .flex()
            .flex_col()
            .px(px(SIDE))
            .pt(px(10.))
            .pb(px(8.))
            .border_b_1()
            .border_color(c(RULE))
            .child(
                div()
                    .flex()
                    .items_center()
                    .min_h(px(28.))
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(TITLE_PX))
                            .text_color(c(INK))
                            .child(self.origin.title()),
                    )
                    .child(
                        div()
                            .ml(px(12.))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(BODY_PX))
                            .text_color(c(MUTED))
                            .child(if self.project.is_empty() {
                                "no project".to_string()
                            } else {
                                self.project.clone()
                            }),
                    )
                    .when_some(
                        self.state.report().and_then(|r| r.header_note(self.origin)),
                        |d, note| {
                            d.child(
                                div()
                                    .ml(px(10.))
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(SMALL_PX))
                                    .text_color(c(MUTED))
                                    .child(note),
                            )
                        },
                    )
                    .child(
                        div()
                            .ml(px(10.))
                            .flex_shrink_0()
                            .child(controls::connection_pill(&self.state, self.origin)),
                    ),
            )
            .child(div().mt(px(8.)).child(controls))
            .child(
                div()
                    .flex()
                    .items_center()
                    .min_h(px(30.))
                    .mt(px(6.))
                    .child(controls::counter("equal", summary.equal, GOOD))
                    .child(controls::counter("differs", summary.differs, BAD))
                    .when(matches!(self.origin, Origin::Cpu | Origin::Upload), |d| {
                        d.child(controls::counter("values", summary.values, WARN))
                    })
                    .child(controls::counter(
                        self.origin.only_right(),
                        summary.only_cpu,
                        ACCENT,
                    ))
                    .child(controls::counter(
                        self.origin.only_left(),
                        summary.only_offline,
                        MUTED,
                    ))
                    .when(summary.no_text > 0, |bar| {
                        bar.child(controls::counter(
                            "no source in STEP 7",
                            summary.no_text,
                            MUTED,
                        ))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(MONO)
                            .text_size(px(SMALL_PX))
                            .text_color(c(FAINT))
                            .child(match &self.state {
                                State::Loading => self.origin.loading_list().to_string(),
                                State::Connected(r) => {
                                    let total = r.blocks.len();
                                    let shown = self.visible.len();
                                    format!("{shown} of {total} blocks shown")
                                }
                                State::NoConnection(_) | State::Failed(_) => String::new(),
                            }),
                    ),
            )
    }

    fn list_row(
        &self,
        i: usize,
        block_index: usize,
        block: &Block,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let selected = i == self.selected;
        let status = block.status_when(self.ignore_time());
        let tone = controls::status_tone(status);
        div()
            .id(("block", block_index))
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .justify_center()
            .h(px(ROW + 8.))
            .px(px(SIDE))
            .when(selected, |d| d.bg(c(CHOSEN)))
            .when(!selected, |d| d.hover(|s| s.bg(c(HOVER))))
            .cursor_pointer()
            .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| v.select(i, cx)))
            .when(selected, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .top(px(12.))
                        .w(px(3.))
                        .h(px(ROW - 8.))
                        .bg(c(tone)),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().size(px(7.)).rounded_full().bg(c(tone)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(BODY_PX))
                            .text_color(c(INK))
                            .child(block.block.clone()),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_family(MONO)
                            .text_size(px(SMALL_PX))
                            .text_color(c(tone))
                            .child(self.origin.status_label(status)),
                    ),
            )
            .child(
                div()
                    .ml(px(15.))
                    .mt(px(1.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(MONO)
                            .text_size(px(SMALL_PX))
                            .text_color(c(FAINT))
                            .truncate()
                            .child(controls::block_status_detail(
                                self.origin,
                                block,
                                self.ignore_time(),
                            )),
                    )
                    .when_some(
                        block.positional.as_ref().map(|m| m.short_in(self.origin)),
                        |d, text| {
                            d.child(
                                div()
                                    .flex_shrink_0()
                                    .font_family(MONO)
                                    .text_size(px(SMALL_PX))
                                    .text_color(c(WARN))
                                    .child(text),
                            )
                        },
                    )
                    .when(matches!(self.origin, Origin::Cpu | Origin::Upload), |d| {
                        d.child(
                            div()
                                .flex_shrink_0()
                                .font_family(MONO)
                                .text_size(px(SMALL_PX))
                                .text_color(c(controls::source_tone(block.source.state)))
                                .child(format!("src: {}", block.source.state.label())),
                        )
                    }),
            )
    }

    fn list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let body: AnyElement = match &self.state {
            State::Loading => div()
                .p(px(SIDE))
                .text_size(px(SMALL_PX))
                .text_color(c(MUTED))
                .child(self.origin.loading_list())
                .into_any_element(),
            State::NoConnection(why) => div()
                .p(px(SIDE))
                .text_size(px(SMALL_PX))
                .text_color(c(BAD))
                .child(format!("No connection: {why}"))
                .into_any_element(),
            State::Failed(why) => div()
                .p(px(SIDE))
                .text_size(px(SMALL_PX))
                .text_color(c(BAD))
                .child(why.clone())
                .into_any_element(),
            State::Connected(_) if self.visible.is_empty() => div()
                .p(px(SIDE))
                .text_size(px(SMALL_PX))
                .text_color(c(MUTED))
                .child(if !self.search.trim().is_empty() {
                    "No block name contains the search. Clear it with Esc."
                } else if self.source_filter() {
                    "No blocks with a stale source. Untick “Source out of sync” to see every block."
                } else if self.differences_only {
                    "No differences. “Show DB value differences” adds the DBs whose actual values differ; untick “Differences only” to see every block."
                } else {
                    "No blocks."
                })
                .into_any_element(),
            State::Connected(_) => uniform_list(
                "blocks",
                self.visible.len(),
                cx.processor(|this, range: std::ops::Range<usize>, _window, cx| {
                    let Some(report) = this.state.report() else {
                        return Vec::new();
                    };
                    range
                        .filter_map(|i| {
                            let &block_index = this.visible.get(i)?;
                            let block = report.block(block_index)?;
                            Some(this.list_row(i, block_index, block, cx))
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.list)
            .flex_1()
            .min_h_0()
            .into_any_element(),
        };
        let search_bar = (self.search_open || !self.search.is_empty()).then(|| {
            let shown = if self.search.is_empty() {
                if self.search_open {
                    "type a block name…".to_string()
                } else {
                    String::new()
                }
            } else if self.search_open {
                format!("{}▏", self.search)
            } else {
                self.search.clone()
            };
            div()
                .h(px(34.))
                .px(px(SIDE))
                .flex()
                .items_center()
                .gap(px(8.))
                .border_b_1()
                .border_color(c(RULE))
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(SMALL_PX))
                        .text_color(c(MUTED))
                        .child("Search"),
                )
                .child(
                    div()
                        .id("search-field")
                        .flex_1()
                        .min_w_0()
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(c(if self.search_open { ACCENT } else { EDGE }))
                        .bg(c(
                            if self.search_open && self.search_select_all && !self.search.is_empty()
                            {
                                CHOSEN
                            } else {
                                BACK
                            },
                        ))
                        .cursor_text()
                        .on_click(cx.listener(|v, _: &ClickEvent, _, cx| {
                            v.open_search();
                            cx.notify();
                        }))
                        .font_family(MONO)
                        .text_size(px(SMALL_PX))
                        .text_color(c(if self.search.is_empty() && !self.search_open {
                            MUTED
                        } else {
                            INK
                        }))
                        .truncate()
                        .child(shown),
                )
                .when(self.search_open, |d| {
                    d.child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(SMALL_PX))
                            .text_color(c(FAINT))
                            .child("Esc clear · Ctrl+F /"),
                    )
                })
        });
        div()
            .flex()
            .flex_col()
            .w(px(LIST))
            .flex_shrink_0()
            .border_r_1()
            .border_color(c(RULE))
            .when_some(search_bar, |d, bar| d.child(bar))
            .child(
                div()
                    .h(px(HEAD))
                    .px(px(SIDE))
                    .pt(px(9.))
                    .border_b_1()
                    .border_color(c(RULE))
                    .text_size(px(SMALL_PX))
                    .text_color(c(MUTED))
                    .child(format!(
                        "Blocks ({})",
                        if matches!(self.state, State::Connected(_)) {
                            self.visible.len()
                        } else {
                            0
                        }
                    )),
            )
            .child(body)
    }

    fn details(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pane = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .px(px(SIDE))
            .pt(px(12.));
        match &self.state {
            State::Loading => pane.child(
                div()
                    .text_size(px(BODY_PX))
                    .text_color(c(MUTED))
                    .child(self.origin.loading_details()),
            ),
            State::NoConnection(why) => pane
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(div().size(px(8.)).rounded_full().bg(c(BAD)))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(TITLE_PX))
                                .text_color(c(BAD))
                                .child("No connection"),
                        ),
                )
                .child(
                    div()
                        .mt(px(10.))
                        .p(px(10.))
                        .rounded(px(6.))
                        .bg(c(WELL))
                        .border_1()
                        .border_color(c(RULE))
                        .font_family(MONO)
                        .text_size(px(MONO_PX))
                        .text_color(c(INK))
                        .child(why.clone()),
                )
                .child(
                    div()
                        .mt(px(10.))
                        .text_size(px(SMALL_PX))
                        .text_color(c(MUTED))
                        .child(match self.origin {
                            Origin::Cpu => "Check that the CPU or PLCSIM is running and the PG/PC interface is set. F5 tries again.",
                            Origin::Step7 => "Run Compare again once SIMATIC Manager is open. F5 tries again.",
                            Origin::Upload => "Check the upload project folder. F5 tries again.",
                        }),
                ),
            State::Failed(why) => pane
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(TITLE_PX))
                        .text_color(c(BAD))
                        .child("Comparison failed"),
                )
                .child(
                    div()
                        .mt(px(10.))
                        .p(px(10.))
                        .rounded(px(6.))
                        .bg(c(WELL))
                        .border_1()
                        .border_color(c(RULE))
                        .font_family(MONO)
                        .text_size(px(MONO_PX))
                        .text_color(c(INK))
                        .child(why.clone()),
                ),
            State::Connected(report) => match self.selected_block() {
                None => pane.child(
                    div()
                        .text_size(px(BODY_PX))
                        .text_color(c(MUTED))
                        .child(if report.blocks.is_empty() {
                            match self.origin {
                                Origin::Cpu => "The CPU and the project hold no blocks to compare.",
                                Origin::Step7 => "Nothing differs between STEP 7 and the disk.",
                                Origin::Upload => "The upload and the project hold no blocks to compare.",
                            }
                        } else {
                            "No block selected."
                        }),
                ),
                Some(block) => self.block_details(block, cx),
            },
        }
    }

    /// The selected block's CPU and offline fields, before a difference is shown.
    fn metadata(&self, block: &Block) -> Div {
        let differs = block.status_when(self.ignore_time()) == Status::Differs;
        if self.origin == Origin::Step7 {
            let note = if block.step7.is_empty() {
                block.difference_text_when(self.ignore_time())
            } else {
                block.step7.clone()
            };
            return div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .mt(px(10.))
                        .pb(px(4.))
                        .text_size(px(SMALL_PX))
                        .text_color(c(MUTED))
                        .child(div().w(px(150.)).flex_shrink_0().child("Field"))
                        .child(div().flex_1().px(px(8.)).child(self.origin.right()))
                        .child(div().flex_1().px(px(8.)).child(self.origin.left())),
                )
                .child(controls::field_row(
                    "What differs",
                    note,
                    String::new(),
                    differs,
                ));
        }
        let code_time_differs = block
            .fields
            .iter()
            .any(|f| matches!(f, s7daemon::desktop::online_diff::Field::CodeTime))
            || (block.is_time_only() && !self.ignore_time());
        let size_differs = block
            .fields
            .iter()
            .any(|f| matches!(f, s7daemon::desktop::online_diff::Field::Size));
        let cpu_time = block.cpu.as_ref().and_then(|c| c.modified.as_deref());
        let offline_time = block.offline.as_ref().and_then(|o| o.modified.as_deref());
        let cpu_size = block.cpu.as_ref().and_then(|c| c.size);
        let offline_size = block.offline.as_ref().and_then(|o| o.size);
        let language = block.cpu.as_ref().and_then(|c| c.language.as_deref());
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .mt(px(10.))
                    .pb(px(4.))
                    .text_size(px(SMALL_PX))
                    .text_color(c(MUTED))
                    .child(div().w(px(150.)).flex_shrink_0().child("Field"))
                    .child(div().flex_1().px(px(8.)).child(self.right_heading()))
                    .child(div().flex_1().px(px(8.)).child(self.origin.left())),
            )
            .child(
                div()
                    .id("details")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.details)
                    .child(controls::field_row(
                        "Code time",
                        controls::or_dash(cpu_time),
                        controls::or_dash(offline_time),
                        code_time_differs,
                    ))
                    .child(controls::field_row(
                        "Size",
                        controls::size_text(cpu_size),
                        controls::size_text(offline_size),
                        size_differs,
                    ))
                    .child(controls::field_row(
                        "Language",
                        controls::or_dash(language),
                        "—".into(),
                        false,
                    ))
                    .child(controls::field_row(
                        "Source",
                        controls::source_text(block.source.state, block.source.file.as_deref()),
                        block.source.detail.clone(),
                        block.source.is_stale(),
                    ))
                    .when_some(block.positional.as_ref(), |d, mark| {
                        let (value, note) = mark.field_in(self.origin);
                        d.child(controls::field_row("Positional names", value, note, true))
                    })
                    .child(controls::field_row(
                        "What differs",
                        block.difference_text_when_in(self.origin, self.ignore_time()),
                        String::new(),
                        differs,
                    ))
                    .when(self.origin == Origin::Upload, |d| {
                        d.child(controls::field_row(
                            "Notes",
                            if block.notes.is_empty() {
                                "—".into()
                            } else {
                                block.notes.join("; ")
                            },
                            String::new(),
                            false,
                        ))
                    })
                    .when(self.origin != Origin::Upload, |d| {
                        d.child(controls::field_row(
                            "STEP 7 compare",
                            controls::or_dash(
                                (!block.step7.is_empty()).then_some(block.step7.as_str()),
                            ),
                            String::new(),
                            differs,
                        ))
                    })
                    .when_some(only_offline_action(block, self.origin), |d, line| {
                        d.child(
                            div()
                                .mt(px(8.))
                                .text_size(px(SMALL_PX))
                                .text_color(c(MUTED))
                                .child(line),
                        )
                    }),
            )
    }

    fn block_details(&self, block: &Block, cx: &mut Context<Self>) -> Div {
        let tone = controls::status_tone(block.status_when(self.ignore_time()));
        let sides = self.sides(block);
        let update_only = sides.is_none() && block.can_update_source_only(self.origin);
        let cached = self.diffs.get(&block.block);
        let mut head = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap_x(px(10.))
            .gap_y(px(4.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(TITLE_PX))
                    .text_color(c(INK))
                    .child(block.block.clone()),
            )
            .child(div().text_size(px(SMALL_PX)).text_color(c(tone)).child(
                controls::block_status_label(self.origin, block, self.ignore_time()),
            ));
        if sides.is_some() {
            match cached {
                Some(CachedDiff::Ready {
                    changes,
                    diff_lines,
                    comment_changed,
                    ..
                }) => {
                    head = head
                        .child(div().flex_1())
                        .child(
                            div()
                                .font_family(MONO)
                                .text_size(px(SMALL_PX))
                                .text_color(c(MUTED))
                                .child(diff_header(
                                    changes.len(),
                                    *diff_lines,
                                    *comment_changed,
                                    self.origin != Origin::Step7 && self.ignore_comments,
                                )),
                        )
                        .child(
                            controls::bar_button("diff-prev", "Prev", "P", false).on_click(
                                cx.listener(|v, _: &ClickEvent, _, cx| v.jump_diff(false, cx)),
                            ),
                        )
                        .child(
                            controls::bar_button("diff-next", "Next", "N", false).on_click(
                                cx.listener(|v, _: &ClickEvent, _, cx| v.jump_diff(true, cx)),
                            ),
                        );
                }
                Some(CachedDiff::Loading) => {
                    head = head.child(div().flex_1()).child(
                        div()
                            .text_size(px(SMALL_PX))
                            .text_color(c(WARN))
                            .child("Loading…"),
                    );
                }
                _ => {
                    head = head.child(div().flex_1()).child(
                        controls::bar_button("show-diff", "Show difference", "Enter", true)
                            .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.show_selected(cx))),
                    );
                }
            }
            if matches!(self.origin, Origin::Cpu | Origin::Upload) {
                head = head.child(
                    controls::bar_button(
                        "restore-cpu",
                        &format!("Take from {}", self.origin.take_source()),
                        "R",
                        self.restore == RestoreUi::Idle,
                    )
                    .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.ask_restore(cx))),
                );
            }
        }
        if update_only {
            head = head.child(div().flex_1()).child(
                controls::bar_button(
                    "update-source-only",
                    "Update source",
                    "R",
                    self.restore == RestoreUi::Idle,
                )
                .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.ask_restore(cx))),
            );
        }
        if shows_name_button(block, self.origin) {
            if sides.is_none() && !update_only {
                head = head.child(div().flex_1());
            }
            head = head.child(
                controls::bar_button("name-block", "Name", "M", self.restore == RestoreUi::Idle)
                    .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.name_selected(cx))),
            );
        }
        let mut pane = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(head)
            .when(matches!(self.origin, Origin::Cpu | Origin::Upload), |d| {
                d.child(
                    div()
                        .mt(px(4.))
                        .font_family(MONO)
                        .text_size(px(SMALL_PX))
                        .text_color(c(controls::source_tone(block.source.state)))
                        .child(match &block.source.file {
                            Some(f) if !block.source.detail.is_empty() => format!(
                                "{} — {}: {}",
                                controls::source_text(block.source.state, Some(f.as_str())),
                                block.source.state.label(),
                                block.source.detail
                            ),
                            Some(f) => controls::source_text(block.source.state, Some(f.as_str())),
                            None => controls::source_text(block.source.state, None),
                        }),
                )
            })
            .when_some(
                matches!(self.origin, Origin::Cpu | Origin::Upload)
                    .then(|| block.positional.as_ref().map(|m| m.line_in(self.origin)))
                    .flatten(),
                |d, line| {
                    d.child(
                        div()
                            .mt(px(3.))
                            .font_family(MONO)
                            .text_size(px(SMALL_PX))
                            .text_color(c(WARN))
                            .child(line),
                    )
                },
            );
        if let Some(code) = &self.code
            && (code.block.is_empty() || code.block.eq_ignore_ascii_case(&block.block))
        {
            return pane.child(self.code_panel(code, cx));
        }
        if let Some(take) = &self.take
            && (take.list.block.is_empty() || take.list.block.eq_ignore_ascii_case(&block.block))
        {
            return pane.child(self.take_panel(take, cx));
        }
        if self
            .restore
            .confirming_block()
            .is_some_and(|b| b.eq_ignore_ascii_case(&block.block))
            || matches!(&self.restore, RestoreUi::Busy { block: b, .. } if b.eq_ignore_ascii_case(&block.block))
        {
            pane = pane.child(self.restore_panel(block, cx));
        }
        match sides {
            None => pane.child(self.metadata(block)),
            Some(offline) => match cached {
                Some(CachedDiff::Ready { lines, texts, .. }) => pane.child(self.diff_pane(
                    lines,
                    offline,
                    texts.initial_values_missing,
                    texts.names_from_offline,
                    texts.names_interface_differs,
                )),
                Some(CachedDiff::Loading) => pane.child(panels::loading_panel(block, self.origin)),
                Some(CachedDiff::Failed(why)) => pane
                    .child(self.metadata(block))
                    .child(panels::error_panel(why)),
                None => pane
                    .child(self.metadata(block))
                    .child(panels::hint_panel(block, self.origin)),
            },
        }
    }

    fn take_row(
        &self,
        index: usize,
        chosen: bool,
        cursor: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(take) = self.take.as_ref() else {
            return div().into_any_element();
        };
        let Some(m) = take.list.members.get(index) else {
            return div().into_any_element();
        };
        let mark = if chosen { "✓" } else { "" };
        let line = format!(
            "{} -> {}    {}    {}    {}",
            m.var, m.old, m.old_path, m.ty, m.address
        );
        let mut text = div().flex().flex_col().gap(px(1.)).child(
            div()
                .font_family(MONO)
                .text_size(px(SMALL_PX))
                .text_color(c(INK))
                .child(line),
        );
        if let Some(comment) = &m.comment
            && !comment.trim().is_empty()
        {
            text = text.child(
                div()
                    .text_size(px(SMALL_PX))
                    .text_color(c(MUTED))
                    .child(format!("// {comment}")),
            );
        }
        if let Some(reason) = &m.reason
            && !reason.trim().is_empty()
            && !m.sure
        {
            text = text.child(
                div()
                    .text_size(px(SMALL_PX))
                    .text_color(c(WARN))
                    .child(reason.clone()),
            );
        }
        let mut row = div()
            .id(format!("take-{index}"))
            .flex()
            .items_start()
            .gap(px(7.))
            .px(px(4.))
            .py(px(2.))
            .rounded(px(3.))
            .cursor_pointer()
            .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| v.toggle_take_at(index, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(15.))
                    .flex_shrink_0()
                    .rounded(px(3.))
                    .border_1()
                    .border_color(c(if chosen { ACCENT } else { EDGE }))
                    .bg(c(if chosen { ACCENT } else { BACK }))
                    .text_size(px(11.))
                    .text_color(c(BACK))
                    .child(mark),
            )
            .child(text);
        if cursor {
            row = row.bg(c(CHOSEN));
        }
        row.into_any_element()
    }

    fn take_panel(&self, take: &super::TakeNameUi, cx: &mut Context<Self>) -> AnyElement {
        let list = &take.list;
        let left_after = take.left_after();
        let mut panel = div()
            .mt(px(8.))
            .p(px(10.))
            .rounded(px(6.))
            .bg(c(WELL))
            .border_1()
            .border_color(c(ACCENT))
            .flex()
            .flex_col()
            .gap(px(5.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(BODY_PX))
                    .text_color(c(INK))
                    .child(format!(
                        "Old names from the project backup for {}",
                        list.block
                    )),
            )
            .child(
                div()
                    .font_family(MONO)
                    .text_size(px(SMALL_PX))
                    .text_color(c(MUTED))
                    .child(format!(
                        "sure ({})    unsure ({})    left after write ({left_after})",
                        list.sure, list.unsure
                    )),
            );
        if !list.sync_only {
            panel = panel.child(
                div()
                    .text_size(px(SMALL_PX))
                    .text_color(c(MUTED))
                    .child(format!(
                        "{left_after} left after writing the ticked names: name them with `sclbench edit`"
                    )),
            );
        }
        if list.sync_only && list.members.is_empty() {
            panel = panel.child(
                div()
                    .text_size(px(SMALL_PX))
                    .text_color(c(WARN))
                    .child("the edit in force already has the names; Enter updates the sync file"),
            );
        }
        if let Some(diff) = &list.first_difference
            && !diff.trim().is_empty()
        {
            panel = panel.child(
                div()
                    .font_family(MONO)
                    .text_size(px(SMALL_PX))
                    .text_color(c(WARN))
                    .child(format!("structure: {diff}")),
            );
        }
        if let Some(reason) = &list.reason
            && list.members.is_empty()
            && !list.sync_only
        {
            panel = panel.child(
                div()
                    .text_size(px(SMALL_PX))
                    .text_color(c(WARN))
                    .child(reason.clone()),
            );
        }
        let mut body = div()
            .id("take-list")
            .flex()
            .flex_col()
            .gap(px(5.))
            .max_h(px(240.))
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.take_scroll)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(SMALL_PX))
                    .text_color(c(GOOD))
                    .child(format!("sure ({})", list.sure)),
            );
        let mut any_sure = false;
        for (i, m) in list.members.iter().enumerate() {
            if m.sure {
                any_sure = true;
                let chosen = take.chosen.contains(&m.var);
                body = body.child(self.take_row(i, chosen, take.cursor == i, cx));
            }
        }
        if !any_sure {
            body = body.child(
                div()
                    .text_size(px(SMALL_PX))
                    .text_color(c(MUTED))
                    .child("none"),
            );
        }
        body = body.child(
            div()
                .mt(px(3.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(SMALL_PX))
                .text_color(c(WARN))
                .child(format!("unsure ({})", list.unsure)),
        );
        let mut any_unsure = false;
        for (i, m) in list.members.iter().enumerate() {
            if !m.sure {
                any_unsure = true;
                let chosen = take.chosen.contains(&m.var);
                body = body.child(self.take_row(i, chosen, take.cursor == i, cx));
            }
        }
        if !any_unsure {
            body = body.child(
                div()
                    .text_size(px(SMALL_PX))
                    .text_color(c(MUTED))
                    .child("none"),
            );
        }
        if !list.callers.is_empty() {
            body = body.child(
                div()
                    .mt(px(3.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(SMALL_PX))
                    .text_color(c(WARN))
                    .child(format!(
                        "other sources naming positional members ({})",
                        list.callers.len()
                    )),
            );
            for caller in &list.callers {
                let place = match (&caller.file, caller.edit, &caller.block) {
                    (Some(file), _, _) => format!("{file}:{}", caller.line),
                    (None, Some(id), Some(block)) => format!("{block} edit #{id}:{}", caller.line),
                    (None, Some(id), None) => format!("edit #{id}:{}", caller.line),
                    _ => format!("line {}", caller.line),
                };
                body = body.child(
                    div()
                        .font_family(MONO)
                        .text_size(px(SMALL_PX))
                        .text_color(c(WARN))
                        .child(format!("{}  {}  {}", place, caller.path, caller.text)),
                );
            }
        }
        let buttons = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .mt(px(3.))
            .child(
                controls::bar_button("take-confirm", "Write names", "Enter", true)
                    .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.confirm_take(cx))),
            )
            .child(
                controls::bar_button("take-cancel", "Cancel", "Esc", false)
                    .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.cancel_take(cx))),
            )
            .child(
                div()
                    .ml(px(4.))
                    .font_family(MONO)
                    .text_size(px(SMALL_PX))
                    .text_color(c(MUTED))
                    .child("Space toggles one · Up/Down moves"),
            );
        panel.child(body).child(buttons).into_any_element()
    }

    /// The built-in confirmation of "Take from CPU" or its busy panel.
    fn restore_panel(&self, block: &Block, cx: &mut Context<Self>) -> AnyElement {
        match &self.restore {
            RestoreUi::Confirm {
                block: name,
                keep_startup,
                can_keep_startup,
                update_source,
                can_update_source,
                source_file,
                source_note,
                warnings,
            } if name.eq_ignore_ascii_case(&block.block) => {
                let panel = div()
                    .mt(px(8.))
                    .p(px(10.))
                    .rounded(px(6.))
                    .bg(c(WELL))
                    .border_1()
                    .border_color(c(ACCENT))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(BODY_PX))
                            .text_color(c(INK))
                            .child(format!(
                                "Take {} from {} into the project?",
                                block.block,
                                self.origin.take_source()
                            )),
                    );
                let mut body = div()
                    .id("restore-body")
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .max_h(px(220.))
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.restore_scroll);
                for w in warnings {
                    body = body.child(
                        div()
                            .text_size(px(SMALL_PX))
                            .text_color(c(WARN))
                            .child(format!("• {w}")),
                    );
                }
                if let Some(file) = source_file {
                    if *can_update_source {
                        let mark = if *update_source { "✓" } else { "" };
                        body = body.child(
                            div()
                                .id("update-source")
                                .flex()
                                .items_center()
                                .gap(px(7.))
                                .cursor_pointer()
                                .on_click(cx.listener(|v, _: &ClickEvent, _, cx| {
                                    v.toggle_update_source(cx)
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .size(px(16.))
                                        .rounded(px(3.))
                                        .border_1()
                                        .border_color(c(if *update_source { ACCENT } else { EDGE }))
                                        .bg(c(if *update_source { ACCENT } else { BACK }))
                                        .text_size(px(11.))
                                        .text_color(c(BACK))
                                        .child(mark),
                                )
                                .child(
                                    div()
                                        .text_size(px(SMALL_PX))
                                        .text_color(c(INK))
                                        .child(format!("Update source ({file})")),
                                ),
                        );
                    } else {
                        body = body.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(7.))
                                .child(
                                    div()
                                        .size(px(16.))
                                        .rounded(px(3.))
                                        .border_1()
                                        .border_color(c(EDGE)),
                                )
                                .child(div().text_size(px(SMALL_PX)).text_color(c(MUTED)).child(
                                    format!(
                                        "Update source ({file}) — {}",
                                        source_note.as_deref().unwrap_or("unavailable")
                                    ),
                                )),
                        );
                    }
                }
                if block.restore.db {
                    if *can_keep_startup {
                        let mark = if *keep_startup { "✓" } else { "" };
                        body = body.child(
                            div()
                                .id("keep-startup")
                                .flex()
                                .items_center()
                                .gap(px(7.))
                                .cursor_pointer()
                                .on_click(
                                    cx.listener(|v, _: &ClickEvent, _, cx| {
                                        v.toggle_keep_startup(cx)
                                    }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .size(px(16.))
                                        .rounded(px(3.))
                                        .border_1()
                                        .border_color(c(if *keep_startup { ACCENT } else { EDGE }))
                                        .bg(c(if *keep_startup { ACCENT } else { BACK }))
                                        .text_size(px(11.))
                                        .text_color(c(BACK))
                                        .child(mark),
                                )
                                .child(
                                    div()
                                        .text_size(px(SMALL_PX))
                                        .text_color(c(INK))
                                        .child("Keep project startup values"),
                                ),
                        );
                    } else {
                        let no_match = warnings
                            .iter()
                            .any(|w| w.contains("no member matches the project"));
                        let note = if !block.restore.in_project {
                            format!(
                                "DB only in {}: no project startup values to keep",
                                self.origin.take_source()
                            )
                        } else if no_match {
                            "no startup values to keep: no member matches the project".to_string()
                        } else {
                            format!(
                                "no startup values to keep: the block is copied from the {}",
                                self.origin.take_source()
                            )
                        };
                        body = body.child(
                            div()
                                .text_size(px(SMALL_PX))
                                .text_color(c(MUTED))
                                .child(note),
                        );
                    }
                }
                let buttons = div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        controls::bar_button("restore-confirm", "Confirm", "Enter", true).on_click(
                            cx.listener(|v, _: &ClickEvent, _, cx| v.confirm_restore(cx)),
                        ),
                    )
                    .child(
                        controls::bar_button("restore-cancel", "Cancel", "Esc", false)
                            .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.cancel_restore(cx))),
                    );
                panel.child(body).child(buttons).into_any_element()
            }
            RestoreUi::ConfirmSource {
                block: name,
                source_file,
            } if name.eq_ignore_ascii_case(&block.block) => {
                let line = match source_file {
                    Some(file) => format!(
                        "Only the source {file} is updated from {}.",
                        self.origin.take_source()
                    ),
                    None => format!(
                        "Only the source is updated from {}.",
                        self.origin.take_source()
                    ),
                };
                let panel = div()
                    .mt(px(8.))
                    .p(px(10.))
                    .rounded(px(6.))
                    .bg(c(WELL))
                    .border_1()
                    .border_color(c(ACCENT))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(BODY_PX))
                            .text_color(c(INK))
                            .child(format!(
                                "Update the source of {} from {}?",
                                block.block,
                                self.origin.take_source()
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(SMALL_PX))
                            .text_color(c(MUTED))
                            .child(line),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                controls::bar_button("restore-confirm", "Confirm", "Enter", true)
                                    .on_click(cx.listener(|v, _: &ClickEvent, _, cx| {
                                        v.confirm_restore(cx)
                                    })),
                            )
                            .child(
                                controls::bar_button("restore-cancel", "Cancel", "Esc", false)
                                    .on_click(
                                        cx.listener(|v, _: &ClickEvent, _, cx| {
                                            v.cancel_restore(cx)
                                        }),
                                    ),
                            ),
                    );
                panel.into_any_element()
            }
            RestoreUi::Preparing { block: name } if name.eq_ignore_ascii_case(&block.block) => {
                div()
                    .mt(px(8.))
                    .p(px(10.))
                    .rounded(px(6.))
                    .bg(c(WELL))
                    .border_1()
                    .border_color(c(ACCENT))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(BODY_PX))
                            .text_color(c(INK))
                            .child(format!(
                                "Take {} from {}",
                                block.block,
                                self.origin.take_source()
                            )),
                    )
                    .child(
                        div()
                            .mt(px(5.))
                            .text_size(px(SMALL_PX))
                            .text_color(c(MUTED))
                            .child(format!(
                                "checking the project's startup values against the {}…",
                                self.origin.take_source()
                            )),
                    )
                    .into_any_element()
            }
            RestoreUi::Busy { block: name, phase } if name.eq_ignore_ascii_case(&block.block) => {
                div()
                    .mt(px(8.))
                    .p(px(10.))
                    .rounded(px(6.))
                    .bg(c(WELL))
                    .border_1()
                    .border_color(c(ACCENT))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(BODY_PX))
                            .text_color(c(INK))
                            .child(format!("Writing {} …", block.block)),
                    )
                    .child(
                        div()
                            .mt(px(5.))
                            .text_size(px(SMALL_PX))
                            .text_color(c(WARN))
                            .child(phase.clone()),
                    )
                    .into_any_element()
            }
            _ => div().into_any_element(),
        }
    }

    fn diff_pane(
        &self,
        lines: &[Line],
        offline: bool,
        initial_values_missing: bool,
        names_from_offline: bool,
        names_interface_differs: bool,
    ) -> Div {
        let names_note = names_header_note(names_from_offline, names_interface_differs);
        let project_lines = lines
            .iter()
            .filter(|l| matches!(l, Line::Pair { left: Some(_), .. }))
            .count();
        let cpu_lines = lines
            .iter()
            .filter(|l| matches!(l, Line::Pair { right: Some(_), .. }))
            .count();
        let active = self.diff_at;
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .mt(px(8.))
            .when(names_note.is_some(), |d| {
                d.child(
                    div()
                        .mb(px(4.))
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(4.))
                        .bg(c(WELL))
                        .text_size(px(SMALL_PX))
                        .text_color(c(if names_from_offline { GOOD } else { WARN }))
                        .child(names_note.unwrap_or_default()),
                )
            })
            .when(initial_values_missing, |d| {
                d.child(
                    div()
                        .mb(px(4.))
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(4.))
                        .bg(c(WELL))
                        .text_size(px(SMALL_PX))
                        .text_color(c(WARN))
                        .child("initial values unavailable"),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(24.))
                    .border_b_1()
                    .border_color(c(RULE))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px(px(8.))
                            .truncate()
                            .text_size(px(SMALL_PX))
                            .text_color(c(MUTED))
                            .child(if offline {
                                format!("{} · {project_lines} line(s)", self.origin.left_short())
                            } else {
                                format!(
                                    "{} · no such block ({})",
                                    self.origin.left_short(),
                                    self.origin.only_right()
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px(px(8.))
                            .truncate()
                            .text_size(px(SMALL_PX))
                            .text_color(c(MUTED))
                            .child(format!("{} · {cpu_lines} line(s)", self.right_heading())),
                    ),
            )
            .child(
                div()
                    .id("diff-text")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.diff_scroll)
                    .rounded(px(6.))
                    .border_1()
                    .border_color(c(RULE))
                    .bg(c(WELL))
                    .font_family(MONO)
                    .text_size(px(MONO_PX))
                    .text_color(c(INK))
                    .when(lines.is_empty(), |d| {
                        d.child(
                            div()
                                .p(px(10.))
                                .text_color(c(MUTED))
                                .child("The texts are empty."),
                        )
                    })
                    .children(
                        lines
                            .iter()
                            .enumerate()
                            .map(|(i, line)| panels::diff_row(i, line, active == Some(i))),
                    ),
            )
    }

    fn footer(&self) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .min_h(px(FOOT))
            .px(px(SIDE))
            .py(px(4.))
            .border_t_1()
            .border_color(c(RULE))
            .font_family(MONO)
            .text_size(px(MONO_PX))
            .text_color(c(FAINT))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_normal()
                    .child(if !matches!(self.state, State::Connected(_)) {
                        "F5 refresh · Esc close"
                    } else {
                        match self.origin {
                            Origin::Cpu => "↑↓ select · Enter show difference · R take from CPU · M propose names · N/P next/prev hunk · Ctrl+F or / search · D filter · S source filter · F5 refresh · Esc close",
                            Origin::Step7 => "↑↓ select · Enter show difference · N/P next/prev hunk · Ctrl+F or / search · D filter · F5 refresh · Esc close",
                            Origin::Upload => "↑↓ select · Enter show difference · R take from upload · M propose names · N/P next/prev hunk · Ctrl+F or / search · D filter · S source filter · F5 refresh · Esc close",
                        }
                    }),
            )
    }

    /// The status line of the last "Take from CPU": result and warnings, red on an error,
    /// amber on a warning (the block was written but the `.sclb` did not keep it).
    fn status_bar(&self) -> impl IntoElement {
        let Some(status) = &self.status else {
            return div();
        };
        let tone = if status.error {
            BAD
        } else if status.is_warning() {
            WARN
        } else {
            GOOD
        };
        // a summary that starts with the block names it already
        let mut line = if status.summary.starts_with(&format!("{} ", status.block)) {
            status.summary.clone()
        } else {
            format!("{}: {}", status.block, status.summary)
        };
        for w in &status.warnings {
            line.push_str(&format!(" · {w}"));
        }
        div()
            .flex()
            .items_start()
            .min_h(px(28.))
            .px(px(SIDE))
            .py(px(4.))
            .border_t_1()
            .border_color(c(RULE))
            .bg(c(WELL))
            .font_family(MONO)
            .text_size(px(SMALL_PX))
            .text_color(c(tone))
            .child(div().flex_1().min_w_0().whitespace_normal().child(line))
    }
}

impl Render for OnlineDiffView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.scroll_to_first) {
            cx.on_next_frame(window, |v, _, cx| {
                if let Some(at) = v.diff_at {
                    // a few rows of context above it
                    v.diff_scroll.scroll_to_top_of_item(at.saturating_sub(3));
                    cx.notify();
                }
            });
        }
        div()
            .id("online-diff")
            .key_context("OnlineDiff")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .flex()
            .flex_col()
            .bg(c(BACK))
            .font_family(UI)
            .text_color(c(INK))
            .child(self.top(cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.list(cx))
                    .child(self.details(cx)),
            )
            .child(self.status_bar())
            .child(self.footer())
    }
}

/// The one line for a block only offline: what can be done about it.
pub(super) fn only_offline_action(block: &Block, origin: Origin) -> Option<&'static str> {
    (origin == Origin::Cpu && block.verdict == s7daemon::desktop::online_diff::Verdict::OnlyOffline)
        .then_some("Only offline: download it to the CPU, or delete it in the Manager.")
}

/// A marked block keeps the Name M button even when its take left it equal and the detail
/// pane has no sides to show.
pub(super) fn shows_name_button(block: &Block, origin: Origin) -> bool {
    matches!(origin, Origin::Cpu | Origin::Upload) && block.positional.is_some()
}
