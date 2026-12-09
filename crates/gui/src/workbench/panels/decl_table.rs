//! The Workbench side of the decl_table panel: what it draws and does with the window.

use crate::decl_table::{INITIAL_WIDTH, NAME_WIDTH, ROW_HEIGHT, TYPE_WIDTH};
use crate::settings::DeclView;
use crate::workbench::{Pane, Workbench};
use gpui_kit::component::{
    ActiveTheme as _, h_flex,
    input::Editor,
    resizable::{h_resizable, resizable_panel},
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use sclbench_cli::project::view::RowKind;

impl Workbench {
    /// The code editor, or in [`Pane::Both`] the SCL and STL code side by side.
    pub(crate) fn render_code(&self) -> AnyElement {
        let code = Editor::new(&self.code).readonly(true).h_full();
        if self.pane != Pane::Both {
            return code.into_any_element();
        }
        h_resizable("code")
            .child(resizable_panel().child(code))
            .child(resizable_panel().child(Editor::new(&self.beside).readonly(true).h_full()))
            .into_any_element()
    }

    /// The declarations as a table, or as text when so set or when no row
    /// reads from them (a note, a block without declarations).
    pub(crate) fn render_declarations(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = if self.settings.declarations == DeclView::Table && !self.decls.is_empty() {
            self.render_decl_table(cx).into_any_element()
        } else {
            Editor::new(&self.declarations)
                .readonly(true)
                .h_full()
                .into_any_element()
        };
        v_flex()
            .size_full()
            .child(div().flex_1().min_h_0().child(view))
            .children(self.render_rename(cx))
            .into_any_element()
    }

    pub fn render_decl_table(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let visible = self.decls.visible();
        let count = visible.len();
        let header = h_flex()
            .h(px(ROW_HEIGHT + 4.))
            .px_2()
            .border_b_1()
            .border_color(theme.border)
            .text_color(theme.muted_foreground)
            .child(cell(NAME_WIDTH, "Name"))
            .child(cell(TYPE_WIDTH, "Data type"))
            .child(cell(INITIAL_WIDTH, "Initial value"))
            .child(div().flex_1().child("Comment"));
        let rows = uniform_list(
            "declarations",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|i| this.render_decl_row(visible[i], cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.decls.scroll)
        .flex_1();
        v_flex()
            .size_full()
            .text_sm()
            .font_family(theme.mono_font_family.clone())
            .track_focus(&self.names.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "f2"
                    && let Some(ix) = this.names.row
                {
                    this.start_rename(ix, window, cx);
                }
            }))
            .child(header)
            .child(rows)
    }

    fn render_decl_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let row = &self.decls.rows[ix];
        let marker = match (row.opens(), self.decls.folded.contains(&ix)) {
            (false, _) => " ",
            (true, true) => "▸",
            (true, false) => "▾",
        };
        let name = h_flex()
            .w(px(NAME_WIDTH))
            .flex_none()
            .pl(px(14. * row.depth as f32))
            .gap_1()
            .child(
                div()
                    .w(px(10.))
                    .text_color(theme.muted_foreground)
                    .child(marker),
            )
            .child(div().truncate().child(row.name.clone()))
            .when_some(self.provenance(ix), |name, was| {
                name.child(
                    div()
                        .flex_none()
                        .text_color(theme.muted_foreground)
                        .child(was),
                )
            })
            .when(row.kind == RowKind::Section, |name| {
                name.text_color(theme.primary)
            });
        let nameable = self.variable(ix).is_some();
        let selected = self.names.row == Some(ix);
        h_flex()
            .id(("decl", ix))
            .w_full()
            .h(px(ROW_HEIGHT))
            .px_2()
            .hover(|d| d.bg(theme.accent))
            .when(selected, |r| r.bg(theme.accent))
            .child(name)
            .child(cell(TYPE_WIDTH, row.ty.clone()))
            .child(cell(INITIAL_WIDTH, row.initial.clone()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(theme.muted_foreground)
                    .child(row.comment.clone()),
            )
            .when(row.opens() || nameable, |r| {
                let opens = row.opens();
                r.cursor_pointer().on_click(cx.listener(
                    move |this, event: &ClickEvent, window, cx| {
                        this.names.row = Some(ix);
                        this.names.focus.focus(window, cx);
                        if nameable && event.click_count() == 2 {
                            this.start_rename(ix, window, cx);
                        } else if opens {
                            this.decls.toggle(ix);
                        }
                        cx.notify();
                    },
                ))
            })
            .into_any_element()
    }
}

impl Workbench {
    /// `was STAT3, user` after a variable the layer renamed.
    fn provenance(&self, ix: usize) -> Option<String> {
        let v = self.variable(ix)?;
        if v.name == v.declared {
            return None;
        }
        let key = self.selected?;
        let program = &self.project.programs[key.program];
        let block = &program.entry_at(key.entry).name;
        Some(match self.names.given_by(program.id(), block, v) {
            Some(by) => format!("was {}, {by}", v.declared),
            None => format!("was {}", v.declared),
        })
    }
}

fn cell(width: f32, text: impl Into<SharedString>) -> Div {
    div()
        .w(px(width))
        .flex_none()
        .pr_2()
        .truncate()
        .child(text.into())
}
