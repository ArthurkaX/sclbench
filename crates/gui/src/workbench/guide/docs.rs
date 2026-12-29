//! Parts of step 2: the IO table to fill (`io template`) and the
//! manuals and descriptions kept as documents (`docs add`).

use crate::guide::JobKind;
use crate::guide::docs::{self, Document, Report};
use crate::workbench::Workbench;
use crate::workbench::guide_state::typed_path;
use crate::workbench::widgets::{field_row, label_row, muted, section};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use std::path::PathBuf;

impl Workbench {
    /// The click on the table's button: a file there is asked about first,
    /// the question bound to this very path; a free path is written at once.
    pub(super) fn ask_or_write_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(out) = typed_path(&self.guide.template_out, cx) else {
            return;
        };
        match out.exists() {
            true => {
                self.guide.template_confirm = Some(out);
                cx.notify();
            }
            false => self.write_template(out, false, window, cx),
        }
    }

    /// The question's "Replace it": only for the path it was asked for.
    fn confirm_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = typed_path(&self.guide.template_out, cx);
        match (self.guide.template_confirm.take(), typed) {
            (Some(asked), Some(now)) if asked == now => self.write_template(now, true, window, cx),
            _ => cx.notify(),
        }
    }

    fn write_template(
        &mut self,
        out: PathBuf,
        overwrite: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.guide.template_confirm = None;
        let folder = self.io_program_name(cx);
        let missing = self.guide.template_missing && self.some_io_described();
        let args = docs::template_args(
            &self.project.path,
            &out,
            folder.as_deref(),
            docs::Table { overwrite, missing },
        );
        self.guide.template_made = Some(out);
        self.start_job(JobKind::Template, args, window, cx);
    }

    pub(super) fn keep_docs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // a name kept already is replaced by the file given again: the user
        // chose it by giving the file once more
        let typed = self.guide.docs_file.read(cx).value().to_string();
        let Some(args) = docs::add_args(&self.project.path, &typed, true) else {
            return;
        };
        self.guide.template_confirm = None;
        self.start_job(JobKind::Docs, args, window, cx);
    }

    /// The question before a table the user may have filled is written over.
    fn replace_question(&self, file: &std::path::Path, cx: &mut Context<Self>) -> Div {
        v_flex()
            .gap_2()
            .child(div().text_sm().child(replace_question(file)))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("guide-template-yes")
                            .label("Replace it")
                            .small()
                            .on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.confirm_template(window, cx)
                                }),
                            ),
                    )
                    .child(
                        Button::new("guide-template-no")
                            .label("Keep the file")
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.guide.template_confirm = None;
                                cx.notify();
                            })),
                    ),
            )
    }

    /// Whether some addresses the code uses are described and some are not.
    fn some_io_described(&self) -> bool {
        let shown = self.guide.evidence.shown();
        shown.is_some_and(|e| (1..e.missing.io_used).contains(&e.missing.io_described))
    }

    pub(super) fn template_form(&self, cx: &mut Context<Self>) -> Div {
        let running = self.guide.job.is_some();
        let typed = typed_path(&self.guide.template_out, cx);
        let over = typed.as_ref().is_some_and(|p| p.exists());
        let mut form = v_flex()
            .gap_1()
            .child(muted(
                "One row per input and output address the code uses, with Tag, Description, \
                 Device and Sheet empty and Type filled from the width. Fill them from your \
                 wiring diagrams or the plant, then read the file back below.",
                cx,
            ))
            .child(field_row(
                &self.guide.template_out,
                [
                    Button::new("guide-template-browse")
                        .label("Choose...")
                        .small()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.browse_into(BrowseFor::Template, window, cx)
                        })),
                    Button::new("guide-template-run")
                        .label(match over {
                            true => "Replace the file",
                            false => "Save IO table to fill",
                        })
                        .when(!over, |b| b.primary())
                        .small()
                        .disabled(running || typed.is_none())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.ask_or_write_template(window, cx)
                        })),
                ],
            ))
            .children(
                typed
                    .as_ref()
                    .filter(|p| over && self.guide.template_confirm.as_ref() == Some(*p))
                    .map(|file| self.replace_question(file, cx)),
            );
        // some described, some not: the rest alone may be asked for
        if self.some_io_described() {
            let only = self.guide.template_missing;
            form = form.child(
                h_flex().child(
                    Button::new("guide-template-missing")
                        .label("Only addresses not described yet")
                        .small()
                        .selected(only)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.guide.template_missing = !this.guide.template_missing;
                            cx.notify();
                        })),
                ),
            );
        }
        form = form.children(self.running_row(JobKind::Template, cx));
        match self.guide.ended_of(JobKind::Template) {
            Some(end) if end.ok => {
                let made = self.guide.template_made.clone().unwrap_or_default();
                let ok = cx.theme().success;
                form.child(
                    h_flex()
                        .gap_2()
                        .text_sm()
                        .child(
                            div()
                                .text_color(ok)
                                .child(format!("written: {}", made.display())),
                        )
                        .child(self.open_button("guide-template-open", "Open", made, cx)),
                )
                .children(self.open_note(&["guide-template-open"], cx))
                .child(muted(
                    "Fill Tag and Description, save the file, then choose it below.",
                    cx,
                ))
            }
            Some(end) => form.child(self.failure(end, cx)),
            None => form,
        }
    }

    pub(super) fn docs_form(&self, cx: &mut Context<Self>) -> Div {
        let running = self.guide.job.is_some();
        let typed = !self.guide.docs_file.read(cx).value().trim().is_empty();
        let mut form = section("Documents", cx)
            .child(muted(
                "Text only (.txt, .md, .csv ...): they are kept whole in the project file and \
                 read by whoever proposes names. A PDF or Word file is refused: save it as text \
                 first. Several files: apart by ;",
                cx,
            ))
            .child(field_row(
                &self.guide.docs_file,
                [
                    Button::new("guide-docs-browse")
                        .label("Browse...")
                        .small()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.browse_into(BrowseFor::Docs, window, cx)
                        })),
                    Button::new("guide-docs-run")
                        .label("Add documents")
                        .primary()
                        .small()
                        .disabled(running || !typed)
                        .on_click(cx.listener(|this, _, window, cx| this.keep_docs(window, cx))),
                ],
            ));
        form = form.children(self.running_row(JobKind::Docs, cx));
        if let Some(end) = self.guide.ended_of(JobKind::Docs) {
            form = match docs::parse_add(&end.output) {
                Some(report) => form.child(self.docs_outcome(&report, cx)),
                None => form.child(self.failure(end, cx)),
            };
        }
        form.child(self.docs_kept(cx))
    }

    fn docs_outcome(&self, report: &Report, cx: &mut Context<Self>) -> Div {
        let (ok, warn) = (cx.theme().success, cx.theme().warning);
        let mut out = v_flex().gap_1().text_sm().child(report.summary.clone());
        for line in &report.lines {
            let color = if line.refused { warn } else { ok };
            let word = if line.refused { "refused" } else { &line.text };
            out = out.child(
                v_flex()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(div().flex_none().text_color(color).child(word.to_owned()))
                            .child(div().min_w_0().child(line.file.clone())),
                    )
                    .when(line.refused, |row| {
                        row.child(div().pl_4().text_color(color).child(line.text.clone()))
                    }),
            );
        }
        out
    }

    fn docs_kept(&self, cx: &mut Context<Self>) -> Div {
        let mut kept = v_flex().gap_1().text_sm();
        match &self.guide.docs {
            None => kept = kept.child(muted("reading the documents kept ...", cx)),
            Some(list) if list.is_empty() => kept = kept.child(muted("No documents kept yet.", cx)),
            Some(list) => {
                kept = kept.child(muted("Documents kept:", cx));
                for Document { name, detail } in list {
                    kept = kept.child(label_row(name, detail.clone()));
                }
            }
        }
        kept
    }
}

/// What a Browse... button fills.
#[derive(Clone, Copy)]
pub enum BrowseFor {
    IoFile,
    Symbols,
    Panel,
    Template,
    Docs,
    BuildDir,
    VerifyProject,
}

impl Workbench {
    /// The system's file dialog; the choice goes into the card's field.
    pub fn browse_into(&mut self, what: BrowseFor, window: &mut Window, cx: &mut Context<Self>) {
        let (files, field) = match what {
            BrowseFor::IoFile | BrowseFor::Docs => (true, self.guide.io_file.clone()),
            BrowseFor::Symbols => (true, self.guide.symbols_file.clone()),
            BrowseFor::Panel => (true, self.guide.panel_file.clone()),
            BrowseFor::Template => (true, self.guide.template_out.clone()),
            BrowseFor::BuildDir => (false, self.guide.build_dir.clone()),
            BrowseFor::VerifyProject => (false, self.guide.verify_project.clone()),
        };
        let field = match what {
            BrowseFor::Docs => self.guide.docs_file.clone(),
            _ => field,
        };
        let many = matches!(what, BrowseFor::Docs);
        let new_path = matches!(what, BrowseFor::Template).then(|| {
            let dir = self
                .project
                .path
                .parent()
                .map(PathBuf::from)
                .unwrap_or_default();
            cx.prompt_for_new_path(&dir, None)
        });
        let picked = new_path.is_none().then(|| {
            cx.prompt_for_paths(PathPromptOptions {
                files,
                directories: !files,
                multiple: many,
                prompt: Some("Choose".into()),
            })
        });
        let task = cx.spawn_in(window, async move |this, cx| {
            let paths: Vec<PathBuf> = match (new_path, picked) {
                (Some(asked), _) => match asked.await {
                    Ok(Ok(Some(path))) => vec![path],
                    _ => return,
                },
                (_, Some(asked)) => match asked.await {
                    Ok(Ok(Some(paths))) => paths,
                    _ => return,
                },
                _ => return,
            };
            if paths.is_empty() {
                return;
            }
            let text = paths
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join("; ");
            this.update_in(cx, |_, window, cx| {
                field.update(cx, |input, cx| input.set_value(text, window, cx));
                cx.notify();
            })
            .ok();
        });
        self.guide.tasks.push(task);
    }
}

impl Workbench {
    /// The program an IO list goes into: the one the symbols preview shows.
    pub(super) fn io_program_name(&self, cx: &App) -> Option<String> {
        if self.project.programs.len() < 2 {
            return None;
        }
        let ix = self.symbols.read(cx).program().unwrap_or(0);
        self.project.programs.get(ix).map(|p| p.id().to_owned())
    }
}

/// What the question names: the file and what is lost with it.
fn replace_question(file: &std::path::Path) -> String {
    format!(
        "Replace {}? The Tag and Description you filled in it are lost; the file is made \
         again empty.",
        file.display()
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_question_names_the_file_and_the_loss() {
        let text = super::replace_question(std::path::Path::new("/w/Plant-io.xlsx"));
        assert!(text.starts_with("Replace /w/Plant-io.xlsx?"), "{text}");
        assert!(text.contains("Tag and Description"), "{text}");
    }
}
