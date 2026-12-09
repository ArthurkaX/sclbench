//! Step 2's two extra cards: the IO table to fill (`io template`) and the
//! manuals and descriptions kept as documents (`docs add`).

use crate::guide::JobKind;
use crate::guide::docs::{self, Document, Report};
use crate::workbench::Workbench;
use crate::workbench::guide_state::{Step2Row, typed_path};
use crate::workbench::widgets::{focus_row, label_row, muted, section};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent},
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use std::path::PathBuf;

impl Workbench {
    /// Fills the table's default place and reads the documents kept.
    pub(in crate::workbench) fn init_docs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let place = docs::default_template(&self.project.path)
            .display()
            .to_string();
        self.guide
            .template_out
            .update(cx, |input, cx| input.set_value(place, window, cx));
        // a row of step 2 sets the field of its card: the whole row is the
        // field, so a click beside the box types into it too
        let rows = [
            (&self.guide.template_out, Step2Row::Template),
            (&self.guide.io_file, Step2Row::Io),
            (&self.guide.docs_file, Step2Row::Docs),
        ];
        let mut subscriptions: Vec<Subscription> = rows
            .into_iter()
            .map(|(field, row)| {
                let field = field.clone();
                cx.subscribe_in(
                    &field,
                    window,
                    move |this, _, event: &InputEvent, window, cx| {
                        if let InputEvent::PressEnter { .. } = event {
                            this.run_step2_row(row, window, cx);
                        }
                    },
                )
            })
            .collect();
        // the question about replacing the file belongs to one path; typing
        // another path must drop it, not leave it about a file no longer named
        let out = self.guide.template_out.clone();
        subscriptions.push(cx.observe(&out, |this, field, cx| {
            let now = typed_path(&field, cx);
            if this.guide.template_confirm != now {
                this.guide.template_confirm = None;
                cx.notify();
            }
        }));
        self.guide.enter = subscriptions;
        self.read_docs(cx);
    }

    /// Reads the IO list typed into step 2 (`io import`).
    pub(in crate::workbench) fn read_io(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = typed_path(&self.guide.io_file, cx) else {
            return;
        };
        // the table's question was about the card left behind
        self.guide.template_confirm = None;
        let folder = self.io_program_name(cx);
        let args = crate::guide::io::args(&self.project.path, &file, folder.as_deref());
        self.start_job(JobKind::Io, args, window, cx);
    }

    /// Enter in one of step 2's fields runs what its button runs.
    fn run_step2_row(&mut self, row: Step2Row, window: &mut Window, cx: &mut Context<Self>) {
        match row {
            Step2Row::Template => self.ask_or_write_template(window, cx),
            Step2Row::Io => self.read_io(window, cx),
            Step2Row::Docs => self.keep_docs(window, cx),
        }
    }

    /// The click on the table's button: a file there is asked about first,
    /// the question bound to this very path; a free path is written at once.
    fn ask_or_write_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
        let args = docs::template_args(&self.project.path, &out, folder.as_deref(), overwrite);
        self.guide.template_made = Some(out);
        self.start_job(JobKind::Template, args, window, cx);
    }

    fn keep_docs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(super) fn template_form(&self, cx: &mut Context<Self>) -> Div {
        let running = self.guide.job.is_some();
        let typed = typed_path(&self.guide.template_out, cx);
        let over = typed.as_ref().is_some_and(|p| p.exists());
        let mut form = section("IO table to fill", cx)
            .child(muted(
                "One row per input and output address the code uses, with Tag and Description \
                 empty. Fill those two from your wiring diagrams or the plant, then read the \
                 file back with \"Read IO list\" below.",
                cx,
            ))
            .child(focus_row(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.guide.template_out).small()),
                    )
                    .child(
                        Button::new("guide-template-browse")
                            .label("Choose...")
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.browse_into(BrowseFor::Template, window, cx)
                            })),
                    )
                    .child(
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
                    ),
                {
                    let field = self.guide.template_out.clone();
                    move |window: &mut Window, cx: &mut App| {
                        // a click that landed on the field itself already focused it
                        if !field.read(cx).focus_handle(cx).is_focused(window) {
                            field.update(cx, |input, cx| input.focus(window, cx));
                        }
                    }
                },
            ))
            .children(
                typed
                    .as_ref()
                    .filter(|p| over && self.guide.template_confirm.as_ref() == Some(*p))
                    .map(|file| self.replace_question(file, cx)),
            );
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
                    "Fill Tag and Description, save as CSV, then choose the file in \"Read an IO \
                     list\" below.",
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
        let mut form = section("Add manuals and descriptions", cx)
            .child(muted(
                "Text only (.txt, .md, .csv ...): they are kept whole in the project file and \
                 read by whoever proposes names. A PDF or Word file is refused: save it as text \
                 first. Several files: apart by ;",
                cx,
            ))
            .child(focus_row(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.guide.docs_file).small()),
                    )
                    .child(
                        Button::new("guide-docs-browse")
                            .label("Browse...")
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.browse_into(BrowseFor::Docs, window, cx)
                            })),
                    )
                    .child(
                        Button::new("guide-docs-run")
                            .label("Add documents")
                            .primary()
                            .small()
                            .disabled(running || !typed)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.keep_docs(window, cx)),
                            ),
                    ),
                {
                    let field = self.guide.docs_file.clone();
                    move |window: &mut Window, cx: &mut App| {
                        // a click that landed on the field itself already focused it
                        if !field.read(cx).focus_handle(cx).is_focused(window) {
                            field.update(cx, |input, cx| input.focus(window, cx));
                        }
                    }
                },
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
                    kept = kept.child(label_row(name, detail.clone(), cx));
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
    Template,
    Docs,
    BuildDir,
}

impl Workbench {
    /// The system's file dialog; the choice goes into the card's field.
    pub fn browse_into(&mut self, what: BrowseFor, window: &mut Window, cx: &mut Context<Self>) {
        let (files, field) = match what {
            BrowseFor::IoFile | BrowseFor::Docs => (true, self.guide.io_file.clone()),
            BrowseFor::Template => (true, self.guide.template_out.clone()),
            BrowseFor::BuildDir => (false, self.guide.build_dir.clone()),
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
        let text = super::replace_question(std::path::Path::new("/w/Plant-io.csv"));
        assert!(text.starts_with("Replace /w/Plant-io.csv?"), "{text}");
        assert!(text.contains("Tag and Description"), "{text}");
    }
}
