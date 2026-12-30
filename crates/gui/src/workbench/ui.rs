//! How the window looks: the top bar with the legend, the block tree and the
//! selected block's declarations above its code.

use super::{BlockKey, Pane, View, Workbench};
use crate::guide::Mode;
use crate::settings::{DeclView, INDENTS, Settings, ThemeChoice};
use crate::tree::icons::{Dot, StatusColors, legend};
use crate::tree::{language_label, panel::JumpToBlock};
use gpui_kit::component::{
    ActiveTheme as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    popover::Popover,
    resizable::{resizable_panel, v_resizable},
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use sclbench_cli::project::view::Status;

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(panel_diff) = &self.panel_diff {
            return div()
                .size_full()
                .child(panel_diff.clone())
                .into_any_element();
        }
        let theme = cx.theme();
        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .track_focus(&self.focus)
            .on_action(
                cx.listener(|this, _: &JumpToBlock, window, cx| this.jump_to_block(window, cx)),
            )
            .child(self.render_top(cx))
            .when(self.guide.mode == Mode::Workbench, |root| {
                root.child(self.counts_line(cx))
            })
            .children(self.render_preview_banner(cx))
            .when(self.guide.mode == Mode::Guide, |root| {
                root.child(self.render_guide(window, cx))
            })
            .when(self.guide.mode == Mode::Workbench, |root| {
                root.child(h_flex().flex_1().min_h_0().child(self.tree.clone()).child(
                    match self.view {
                        View::Block => self.render_block(cx).into_any_element(),
                        View::Summary => pane(self.render_summary(cx)),
                        View::Pipeline => pane(self.render_pipeline(cx)),
                        View::Compare => pane(self.compare.clone()),
                        View::Ab => pane(self.ab.clone()),
                        View::Proposals => pane(self.render_proposals(cx)),
                        View::Merge => pane(self.render_merge(cx)),
                        View::Source => pane(self.source.clone()),
                        View::Symbols => pane(self.symbols.clone()),
                    },
                ))
            })
            .into_any_element()
    }
}

impl Workbench {
    /// Guide | Workbench, and the way back to the guide after a card's link.
    fn mode_toggle(&self, cx: &mut Context<Self>) -> Div {
        let mode = self.guide.mode;
        let toggle = |id: &'static str, label: &'static str, to: Mode, cx: &mut Context<Self>| {
            Button::new(id)
                .label(label)
                .small()
                .ghost()
                .selected(mode == to)
                .on_click(cx.listener(move |this, _, window, cx| this.set_mode(to, window, cx)))
        };
        h_flex()
            .flex_none()
            .gap_1()
            .when(mode == Mode::Workbench && self.guide.from_guide, |bar| {
                bar.child(
                    Button::new("back-to-guide")
                        .label("\u{2190} Back to Guide")
                        .small()
                        .primary()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.set_mode(Mode::Guide, window, cx)
                        })),
                )
            })
            .child(toggle("mode-guide", "Guide", Mode::Guide, cx))
            .child(toggle("mode-workbench", "Workbench", Mode::Workbench, cx))
    }

    /// The bar over both faces of the window, starting with the toggle.
    fn top_bar(&self, cx: &mut Context<Self>) -> Div {
        h_flex()
            .px_3()
            .py_2()
            .gap_4()
            .border_b_1()
            .border_color(cx.theme().border)
            .text_sm()
            .child(self.mode_toggle(cx))
    }

    /// The guide's top bar: the toggle, the project, another project, settings.
    fn render_guide_top(&self, cx: &mut Context<Self>) -> Div {
        self.top_bar(cx)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(self.project.path.display().to_string()),
            )
            .children(crate::sys::daemon::indicator(&self.project.path, cx))
            .child(
                Button::new("switch-project")
                    .label("Open another project...")
                    .ghost()
                    .small()
                    .on_click(cx.listener(|this, _, _, cx| this.switch_project(cx))),
            )
            .child(Self::settings_menu(cx))
    }

    fn render_top(&self, cx: &mut Context<Self>) -> Div {
        if self.guide.mode == Mode::Guide {
            return self.render_guide_top(cx);
        }
        self.top_bar(cx)
            .gap_2()
            .child(self.view_button("view-summary", "Summary", View::Summary, cx))
            .child(self.pipeline_button(cx))
            .child(self.view_button("view-block", "Block", View::Block, cx))
            .child(self.view_button("view-compare", "Compare", View::Compare, cx))
            .child(self.view_button("view-ab", "A/B", View::Ab, cx))
            .when(self.holds_offline(), |bar| bar.child(self.merge_button(cx)))
            // the path gives way in a narrow window; the counters are below the bar
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(self.project.path.display().to_string()),
            )
            .children(crate::sys::daemon::indicator(&self.project.path, cx))
            .when(self.project.keeps_names(), |bar| {
                bar.child(self.view_button(
                    "view-proposals",
                    &format!("Names: {} proposed", self.names.proposals.len()),
                    View::Proposals,
                    cx,
                ))
                .child(self.preview_button(cx))
            })
            .child(Self::settings_menu(cx))
    }

    /// The workbench's counters under the top bar: the whole row wraps rather than cutting a
    /// word, from 1000 px up.
    fn counts_line(&self, cx: &mut Context<Self>) -> Div {
        let counts = self.reconstruction();
        let blocks = self.statuses.iter().map(Vec::len).sum();
        let colors = StatusColors::of_theme(cx);
        let mut line = h_flex()
            .px_3()
            .py_1()
            .gap_4()
            .flex_wrap()
            .border_b_1()
            .border_color(cx.theme().border)
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .when(counts.waiting > 0, |bar| {
                bar.child(legend(
                    Dot::waiting(colors.native),
                    "lifting",
                    counts.waiting,
                ))
            })
            .child(legend(
                Dot::full(colors.lifted),
                "lifted to SCL",
                counts.done,
            ))
            .child(legend(
                Dot::full(colors.unsupported),
                "SCL, not yet",
                counts.not_yet,
            ))
            .child(legend(
                Dot::full(colors.native),
                "STL, LAD or FBD",
                counts.kept,
            ))
            .child(
                div()
                    .flex_none()
                    .child(crate::sys::text::plural(blocks, "block")),
            );
        if let Some(error) = self
            .names
            .error
            .clone()
            .filter(|_| self.names.target.is_none())
        {
            line = line.child(div().text_color(cx.theme().danger).child(error));
        }
        line
    }

    fn view_button(
        &self,
        id: &'static str,
        label: &str,
        view: View,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        Button::new(id)
            .label(label.to_owned())
            .ghost()
            .small()
            .selected(self.view == view)
            .on_click(cx.listener(move |this, _, window, cx| this.show_view(view, window, cx)))
    }

    /// The toggle that shows the waiting proposals as names.
    fn preview_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        Button::new("preview")
            .label("Proposed names")
            .ghost()
            .small()
            .selected(self.project.preview)
            .on_click(cx.listener(|this, _, window, cx| {
                let on = !this.project.preview;
                this.set_preview(on, window, cx);
            }))
    }

    /// A strip under the top bar while the texts show names nobody accepted.
    fn render_preview_banner(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let theme = cx.theme();
        self.project.preview.then(|| {
            div()
                .px_3()
                .py_1()
                .bg(theme.warning)
                .text_color(theme.warning_foreground)
                .text_sm()
                .child(
                    "PREVIEW: the proposals waiting are shown as names; nothing is accepted \
                     (switch off \"Proposed names\" for the project as it is)",
                )
        })
    }

    fn render_block(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (title, reason) = match self.selected {
            Some(key) => (self.title(key), self.reason(key)),
            None => ("select a block".to_owned(), None),
        };
        v_flex()
            .flex_1()
            .h_full()
            .min_w_0()
            .child(
                h_flex()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(div().flex_1().child(title))
                    .child(self.tab(Pane::Scl, "SCL", cx))
                    .child(self.tab(Pane::Stl, "STL", cx))
                    .child(self.tab(Pane::Both, "SCL + STL", cx)),
            )
            .when_some(
                self.selected.and_then(|key| {
                    let program = self.project.programs[key.program].id().to_owned();
                    let found =
                        (self.pipeline.outcomes).get(&(program, self.entry(key).name.clone()));
                    crate::pipeline::outcomes_row(found, cx)
                }),
                |col, row| col.child(row),
            )
            .when_some(reason, |col, reason| {
                col.child(
                    div()
                        .px_3()
                        .py_1()
                        .text_sm()
                        .text_color(cx.theme().warning)
                        .child(format!("not lifted yet: {reason}")),
                )
            })
            .child(
                div().flex_1().min_h_0().child(
                    v_resizable("block")
                        .child(
                            resizable_panel()
                                .size(px(260.))
                                .child(self.render_declarations(cx)),
                        )
                        .child(resizable_panel().child(self.render_code())),
                ),
            )
    }

    fn title(&self, key: BlockKey) -> String {
        let entry = self.entry(key);
        format!("{}   {}", entry.name, language_label(entry.language))
    }

    fn reason(&self, key: BlockKey) -> Option<String> {
        match self.status(key) {
            Some(Status::Unsupported(reason)) => Some(reason.clone()),
            _ => None,
        }
    }

    fn tab(&self, pane: Pane, label: &'static str, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.pane == pane;
        div()
            .id(label)
            .px_3()
            .py_1()
            .rounded_md()
            .when(active, |d| d.bg(cx.theme().accent))
            .child(label)
            .on_click(cx.listener(move |this, _, window, cx| this.show_pane(pane, window, cx)))
    }
}

impl Workbench {
    /// The settings button in the top bar and its popover: one row per setting,
    /// one button per choice.
    fn settings_menu(cx: &mut Context<Workbench>) -> impl IntoElement {
        let workbench = cx.entity();
        Popover::new("settings")
            .anchor(Anchor::TopRight)
            .trigger(
                Button::new("settings-button")
                    .label("Settings")
                    .ghost()
                    .small(),
            )
            .content(move |_, _, cx| {
                let settings = workbench.read(cx).settings;
                let themes = [
                    (ThemeChoice::System, "System"),
                    (ThemeChoice::Light, "Light"),
                    (ThemeChoice::Dark, "Dark"),
                ]
                .map(|(theme, label)| (Settings { theme, ..settings }, label));
                let decl_views = [(DeclView::Table, "Table"), (DeclView::Text, "Text")].map(
                    |(declarations, label)| {
                        (
                            Settings {
                                declarations,
                                ..settings
                            },
                            label,
                        )
                    },
                );
                let indents =
                    INDENTS.map(|indent| (Settings { indent, ..settings }, indent.to_string()));
                v_flex()
                    .gap_2()
                    .text_sm()
                    .child(Self::setting_row("Theme", &workbench, settings, themes))
                    .child(Self::setting_row(
                        "SCL indent",
                        &workbench,
                        settings,
                        indents,
                    ))
                    .child(Self::setting_row(
                        "Declarations",
                        &workbench,
                        settings,
                        decl_views,
                    ))
            })
    }
}

impl Workbench {
    fn setting_row<L: Into<SharedString>>(
        name: &'static str,
        workbench: &Entity<Workbench>,
        current: Settings,
        choices: impl IntoIterator<Item = (Settings, L)>,
    ) -> impl IntoElement {
        let buttons = choices.into_iter().map(|(choice, label)| {
            let label: SharedString = label.into();
            let workbench = workbench.clone();
            Button::new(SharedString::from(format!("{name}-{label}")))
                .label(label)
                .small()
                .ghost()
                .selected(choice == current)
                .on_click(move |_, window, cx| {
                    workbench.update(cx, |this, cx| this.set(choice, window, cx));
                })
        });
        h_flex()
            .gap_2()
            // wide enough for "Declarations" in one line
            .child(div().w(px(96.)).flex_none().whitespace_nowrap().child(name))
            .children(buttons)
    }
}

/// A view right of the tree, filling the rest of the window.
fn pane(view: impl IntoElement) -> AnyElement {
    div()
        .flex_1()
        .h_full()
        .min_w_0()
        .child(view)
        .into_any_element()
}
