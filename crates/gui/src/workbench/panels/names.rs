//! The Workbench side of the names panel: what it draws and does with the window.

use crate::names::{NameState, Target};
use crate::workbench::Workbench;
use crate::workbench::refresh::open_project;
use crate::workbench::widgets::field_text;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use sclbench_cli::project::view::{ProjectView, Variable};
use std::sync::Arc;

impl Workbench {
    pub fn name_state(
        project: &ProjectView,
        window: &mut Window,
        cx: &mut Context<Workbench>,
    ) -> NameState {
        let input = cx.new(|cx| InputState::new(window, cx));
        let events = cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.submit_name(window, cx);
            }
        });
        let mut state = NameState {
            vars: Vec::new(),
            taken: Vec::new(),
            proposals: Vec::new(),
            target: None,
            input,
            error: None,
            row: None,
            focus: cx.focus_handle(),
            _input: events,
        };
        state.read_layer(project);
        state
    }
}

impl Workbench {
    /// The variable declaration row `ix` declares, a member of a STRUCT
    /// too; none for a section.
    pub fn variable(&self, ix: usize) -> Option<&Variable> {
        let path = self.decls.path(ix)?;
        self.names.vars.iter().find(|v| v.name == path)
    }

    /// Starts renaming the variable of declaration row `ix`.
    pub fn start_rename(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.selected else {
            return;
        };
        let Some(v) = self.variable(ix).cloned() else {
            return;
        };
        if self.chain_running() {
            self.names.error = Some("a chain runs: names wait until it ends".into());
            cx.notify();
            return;
        }
        if !self.project.keeps_names() {
            self.names.error = Some("names live in a .sclb: `sclbench import` makes one".into());
            cx.notify();
            return;
        }
        if self.project.preview {
            self.names.error = Some("turn the preview of proposed names off to rename".into());
            cx.notify();
            return;
        }
        self.names.target = Some(Target {
            program: key.program,
            block: self.entry(key).name.clone(),
            var: v.var,
            shown: v.name.clone(),
        });
        self.names.error = None;
        let shown = v.name;
        self.names.input.update(cx, |input, cx| {
            input.set_value(shown, window, cx);
            input.select_all(window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    fn submit_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.names.target.clone() else {
            return;
        };
        if self.chain_running() {
            self.names.error = Some("a chain runs: names wait until it ends".into());
            return cx.notify();
        }
        let name = field_text(&self.names.input, cx);
        if name == target.shown {
            return self.cancel_rename(window, cx);
        }
        match self
            .project
            .give_name(target.program, &target.block, &target.var, &name)
        {
            Ok(_) => {
                self.names.target = None;
                self.reopen(window, cx);
            }
            Err(error) => {
                self.names.error = Some(error);
                cx.notify();
            }
        }
    }

    pub fn cancel_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.names.target = None;
        self.names.error = None;
        self.names.focus.focus(window, cx);
        cx.notify();
    }

    /// Switches the preview of the waiting proposals as names: every text
    /// shows other names, so everything is lifted again.
    pub fn set_preview(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.project.preview == on || !self.project.keeps_names() {
            return;
        }
        match open_project(&self.project.path, on) {
            Ok(project) => {
                self.names.error = None;
                self.project = Arc::new(project);
                self.relift(window, cx);
                self.refresh_tree(cx);
            }
            Err(error) => self.names.error = Some(error),
        }
        cx.notify();
    }

    /// The rename line under the declarations, while a variable is renamed.
    pub fn render_rename(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let target = self.names.target.as_ref()?;
        let theme = cx.theme();
        Some(
            v_flex()
                .px_2()
                .py_1()
                .gap_1()
                .border_t_1()
                .border_color(theme.border)
                .text_sm()
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        this.cancel_rename(window, cx);
                    }
                }))
                .child(
                    h_flex()
                        .gap_2()
                        .child(format!(
                            "{} {} ({}) →",
                            target.block, target.shown, target.var
                        ))
                        .child(
                            div()
                                .w(px(260.))
                                .child(Input::new(&self.names.input).small()),
                        )
                        .child(Button::new("rename-ok").label("Rename").small().on_click(
                            cx.listener(|this, _, window, cx| this.submit_name(window, cx)),
                        ))
                        .child(
                            Button::new("rename-cancel")
                                .label("Cancel")
                                .small()
                                .ghost()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.cancel_rename(window, cx)
                                })),
                        ),
                )
                .when_some(self.names.error.clone(), |col, error| {
                    col.child(div().text_color(theme.danger).child(error))
                }),
        )
    }
}
