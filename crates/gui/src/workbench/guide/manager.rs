//! The Guide and SIMATIC Manager: what step 1 says of a project taken from the Manager, the
//! offline project step 2 offers from it, and "The project changed since the project file was made"
//! while the folder the project file was made from is open there (compared in `refresh`).

use crate::guide::ShellRequest;
use crate::summary::Reading;
use crate::sys::daemon::drift::{Line, differs_line};
use crate::sys::daemon::manager::{FromManager, pick_program};
use crate::workbench::Workbench;
use crate::workbench::widgets::{busy, muted, section};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, button::Button, h_flex, v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use sclbench_db::OriginalKind;
use std::path::PathBuf;

impl Workbench {
    /// The project was taken from SIMATIC Manager: step 1 says so, and the program selected
    /// there is the one whose symbols step 2 shows (several programs: as the user would choose).
    pub(crate) fn taken_from_manager(&mut self, from: FromManager, cx: &mut Context<Self>) {
        let infos: Vec<_> = (self.tree.read(cx).info().programs.iter())
            .map(|p| (p.name.clone(), p.placement.clone(), p.view))
            .collect();
        let program = from.program.as_ref().and_then(|want| {
            let named: Vec<_> = infos
                .iter()
                .map(|(n, at, _)| (n.clone(), at.clone()))
                .collect();
            pick_program(&named, want).and_then(|i| infos[i].2)
        });
        let made = match from.made {
            true => "Project file made from the project open in SIMATIC Manager.",
            false => "Project file of the project open in SIMATIC Manager.",
        };
        self.guide.from_manager = Some(match (&from.program, program) {
            (Some(want), Some(_)) => {
                format!(
                    "{made} Program {} \u{2014} the one selected there.",
                    want.name
                )
            }
            _ => made.to_owned(),
        });
        if let Some(program) = program
            && self.project.programs.len() > 1
        {
            self.open_symbols(program, cx);
        }
        cx.notify();
    }

    /// Step 1's lines of SIMATIC Manager: how the project was taken, and whether its folder
    /// changed since.
    pub(super) fn manager_lines(&self, cx: &mut Context<Self>) -> Option<Div> {
        let taken = self.guide.from_manager.clone().map(|t| muted(t, cx));
        let drift = self.drift_line(cx);
        if taken.is_none() && drift.is_none() {
            return None;
        }
        Some(v_flex().gap_1().children(taken).children(drift))
    }

    fn drift_line(&self, cx: &mut Context<Self>) -> Option<Div> {
        let text = match self.guide.drift.line()? {
            Line::Note(text) => text,
            Line::Differs(blocks) => return Some(self.drift_differs(blocks, cx)),
        };
        // the comparison reads both projects (seconds on a large one): its bar stays still meanwhile
        if self.guide.drift.checking() {
            return Some(busy("drift-busy", text, None, cx));
        }
        Some(muted(text, cx))
    }

    fn drift_differs(&self, blocks: &[String], cx: &mut Context<Self>) -> Div {
        let warning = cx.theme().warning;
        let listed = self.guide.drift_listed;
        let line = differs_line(blocks.len());
        let buttons = h_flex()
            .gap_2()
            .child(
                Button::new("drift-show")
                    .label(if listed { "Hide" } else { "Show" })
                    .small()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.guide.drift_listed = !this.guide.drift_listed;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("drift-again")
                    .label("Make project file again")
                    .small()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(folder) = this.original_folder() {
                            cx.emit(ShellRequest::MakeAgain {
                                folder: PathBuf::from(folder),
                                store: this.project.path.clone(),
                            });
                        }
                    })),
            );
        v_flex()
            .gap_1()
            .child(div().text_sm().text_color(warning).child(line))
            .child(buttons)
            .when(listed, |col| {
                col.child(muted(blocks.join(", "), cx).whitespace_normal())
            })
    }

    /// Step 2's "PLC projects": the one kept, or how to add one.
    pub(super) fn offline_section(
        &self,
        names_from: Vec<Div>,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let Reading::Ready(report) = &self.summary.reading else {
            return None;
        };
        let section = section("PLC projects", cx).children(names_from);
        if let Some(kept) = (report.originals.iter()).find(|o| o.kind == OriginalKind::Step7Offline)
        {
            return Some(section.child(muted(
                format!(
                    "{}: compared with this upload in the Merge view of the Workbench",
                    kept.imported_from
                ),
                cx,
            )));
        }
        let running = self.merge.job.is_some();
        Some(
            section
                .child(muted(
                    "A project of the plant with its own names and comments (the offline \
                     project) is compared with this upload block by block.",
                    cx,
                ))
                .children(self.manager_offline(running, cx))
                .child(
                    h_flex().child(
                        Button::new("guide-import-offline")
                            .label(match running {
                                true => "Importing ...",
                                false => "Import offline project...",
                            })
                            .small()
                            .disabled(running)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.import_offline(window, cx)),
                            ),
                    ),
                )
                .children(
                    (self.merge.message.clone())
                        .map(|m| div().text_sm().whitespace_normal().child(m)),
                ),
        )
    }
}
