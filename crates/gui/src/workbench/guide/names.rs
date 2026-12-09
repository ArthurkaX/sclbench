//! Step 4 of the guide, names and comments, in its two ways: the built-in
//! model (a form for the endpoint, a key kept in the user's config only, a
//! test, a trial on three blocks and the whole run) and the user's own agent
//! (an export folder, a task to copy, a live count of the proposals).

use crate::guide::agent;
use crate::guide::model::{self, Typed};
use crate::guide::{JobKind, StepId};
use crate::platform;
use crate::workbench::Workbench;
use crate::workbench::guide_state::{Test, Way};
use crate::workbench::job::Ended;
use crate::workbench::widgets::set;
use crate::workbench::widgets::{label_row, muted, section};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputState},
    v_flex,
};
use gpui_kit::*;
use sclbench_cli::project::view::Status;
use std::path::PathBuf;
use std::time::Duration;

/// Blocks the trial runs on.
const TRIAL: usize = 3;
/// How long a connection test waits.
const TEST_WAIT: Duration = Duration::from_secs(15);
/// How often the count of proposals is read while the step is open.
const POLL: Duration = Duration::from_secs(2);

fn text(entity: &Entity<InputState>, cx: &App) -> String {
    entity.read(cx).value().trim().to_owned()
}

impl Workbench {
    /// Fills the form from the user's `llm.toml`, when there is one.
    pub(in crate::workbench) fn init_names_form(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dir) = platform::config_dir() else {
            return;
        };
        let stored = model::load(&dir);
        let card = &mut self.guide.names;
        set(&card.url, &stored.base_url, window, cx);
        set(&card.model, &stored.model, window, cx);
        set(&card.language, &stored.language, window, cx);
        card.key_saved = stored.key_saved;
    }

    fn typed_model(&self, cx: &App) -> Typed {
        let card = &self.guide.names;
        Typed {
            base_url: text(&card.url, cx),
            model: text(&card.model, cx),
            key: text(&card.key, cx),
            language: text(&card.language, cx),
        }
    }

    /// Writes the form; the key leaves the field for good.
    fn save_model(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(dir) = platform::config_dir() else {
            self.guide.names.saved = Some(Err("no home folder to keep the settings in".into()));
            return false;
        };
        let typed = self.typed_model(cx);
        let result = model::save(&dir, &typed);
        let ok = result.is_ok();
        let card = &mut self.guide.names;
        card.saved =
            Some(result.map(|key| format!("saved in {} (key: {})", dir.display(), key.display())));
        if ok {
            set(&card.key, "", window, cx);
            card.key_saved = true;
        }
        cx.notify();
        ok
    }

    fn test_model(&mut self, cx: &mut Context<Self>) {
        let typed = self.typed_model(cx);
        let key = model::key_for_test(platform::config_dir().as_deref(), &typed.key);
        let Some(key) = key else {
            self.guide.names.test = Some(Test::Ended(Err("the API key is missing".into())));
            return cx.notify();
        };
        if model::destination(&typed.base_url).is_none() {
            self.guide.names.test = Some(Test::Ended(Err("the URL is http:// or https://".into())));
            return cx.notify();
        }
        self.guide.names.test = Some(Test::Going);
        let task = cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    model::test_connection(&typed.base_url, &typed.model, &key, TEST_WAIT)
                })
                .await;
            this.update(cx, |this, cx| {
                this.guide.names.test = Some(Test::Ended(result));
                cx.notify();
            })
            .ok();
        });
        self.guide.names.task = Some(task);
        cx.notify();
    }

    /// The first FCs and FBs that were reconstructed, for the trial.
    fn trial_blocks(&self, cx: &App) -> String {
        let info = self.tree.read(cx).info();
        info.programs
            .iter()
            .flat_map(|p| p.blocks.iter())
            .filter(|b| matches!(self.status(b.key), Some(Status::Lifted(_))))
            .take(TRIAL)
            .map(|b| b.name.clone())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Saves the form, then runs naming over `blocks` (empty: the project).
    fn run_model(&mut self, blocks: String, window: &mut Window, cx: &mut Context<Self>) {
        self.guide.names.confirm = false;
        if self.save_model(window, cx) {
            self.guide_name(&blocks, window, cx);
        }
    }

    fn export_dir(&self, cx: &App) -> PathBuf {
        crate::workbench::guide_state::typed_path(&self.guide.names.export, cx)
            .unwrap_or_else(|| agent::default_export(&self.project.path))
    }

    fn prepare_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.export_dir(cx);
        match agent::prepare(&self.project.path, &dir) {
            Ok(args) => {
                self.guide.message = None;
                self.start_job(JobKind::Export, args, window, cx);
            }
            Err(why) => self.guide.message = Some(why),
        }
        cx.notify();
    }

    /// Reads the count of proposals every `POLL` while step 4's own-agent way
    /// or step 5 is open (the caller decides): the built-in model's run
    /// reports its own progress, and a count of a store nothing writes is a
    /// read lock taken for nothing.
    pub(super) fn start_poll(&mut self, cx: &mut Context<Self>) {
        if self.guide.names.poll.is_some() || !self.project.keeps_names() {
            return;
        }
        let store = self.project.path.clone();
        self.guide.names.poll = Some(cx.spawn(async move |this, cx| {
            loop {
                let path = store.clone();
                let count = cx
                    .background_executor()
                    .spawn(async move { agent::count_waiting(&path) })
                    .await;
                let alive = this.update(cx, |this, cx| this.polled(count, cx));
                if alive.is_err() {
                    return;
                }
                cx.background_executor().timer(POLL).await;
            }
        }));
    }

    /// A count read: a change brings the rest of the window (the steps'
    /// numbers, the tree's marks) up to date.
    fn polled(&mut self, count: Option<usize>, cx: &mut Context<Self>) {
        let card = &mut self.guide.names;
        let Some(count) = count else { return };
        card.at_open.get_or_insert(count);
        if card.waiting != Some(count) {
            let first = card.waiting.is_none();
            card.waiting = Some(count);
            if !first {
                self.read_summary(cx);
            }
            cx.notify();
        }
    }

    pub(super) fn names_card(&self, cx: &mut Context<Self>) -> Div {
        let way = self.guide.names.way;
        let choose = |id: &'static str, label: &'static str, which: Way, cx: &mut Context<Self>| {
            Button::new(id)
                .label(label)
                .small()
                .selected(way == which)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.guide.names.way = which;
                    // the count is read while the own-agent way shows, and
                    // not while the model's form does
                    match which {
                        Way::Agent => this.start_poll(cx),
                        Way::Model => this.guide.names.stop_poll(),
                    }
                    cx.notify();
                }))
        };
        v_flex()
            .gap_3()
            .child(muted(
                "Names and comments make the reconstructed code readable. A model proposes them \
                 and you decide in the next step: nothing is changed before you accept it.",
                cx,
            ))
            .child(
                h_flex()
                    .gap_2()
                    .child(choose(
                        "guide-way-model",
                        "A. A model I can reach",
                        Way::Model,
                        cx,
                    ))
                    .child(choose("guide-way-agent", "B. My own agent", Way::Agent, cx)),
            )
            .child(match way {
                Way::Model => self.model_form(cx),
                Way::Agent => self.agent_form(cx),
            })
    }

    fn form_row(&self, label: &str, input: &Entity<InputState>, running: bool) -> Div {
        h_flex()
            .gap_2()
            .items_center()
            .child(
                div()
                    .w(px(120.))
                    .flex_none()
                    .text_sm()
                    .child(label.to_owned()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(input).small().disabled(running)),
            )
    }

    fn model_form(&self, cx: &mut Context<Self>) -> Div {
        let card = &self.guide.names;
        let running = self.naming_running();
        let typed = self.typed_model(cx);
        let (warning, danger, ok) = {
            let t = cx.theme();
            (t.warning, t.danger, t.success)
        };
        let key_note = match (card.key_saved, typed.key.is_empty()) {
            (true, true) => "A key is saved and is not shown again; type a new one to replace it.",
            (false, true) => "No key saved yet. It is kept in a file only you can read.",
            (_, false) => "The key is kept in a file only you can read, never shown again.",
        };
        let destination = model::destination(&typed.base_url);
        let ready = destination.is_some()
            && !typed.model.is_empty()
            && (card.key_saved || !typed.key.is_empty());
        let mut form = section("The model", cx)
            .child(muted(
                "Any server with an OpenAI-compatible API: your own, or a provider's.",
                cx,
            ))
            .child(self.form_row("Endpoint URL", &card.url, running))
            .child(self.form_row("Model", &card.model, running))
            .child(self.form_row("API key", &card.key, running))
            .child(muted(key_note, cx))
            .child(self.form_row("Comments in", &card.language, running));
        form = match &destination {
            Some(d) => form.child(
                div()
                    .text_sm()
                    .text_color(if d.plain_http { warning } else { ok })
                    .child(match d.plain_http {
                        true => format!(
                            "The code of the project goes to {} over plain HTTP, without TLS: \
                             the key and the code can be read on the way.",
                            d.host
                        ),
                        false => format!("The code of the project goes to {}.", d.host),
                    }),
            ),
            None => form.child(muted("Type the endpoint URL (http:// or https://).", cx)),
        };
        form = form
            .child(self.model_buttons(ready, running, cx))
            .children(self.model_outcomes(danger, ok));
        form = form.children(self.confirm_row(destination.map(|d| d.host), cx));
        form.child(self.guide_naming_view(cx))
    }

    fn model_buttons(&self, ready: bool, running: bool, cx: &mut Context<Self>) -> Div {
        let busy = running || self.guide.job.is_some() || self.chain_running();
        let testing = matches!(self.guide.names.test, Some(Test::Going));
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(
                Button::new("guide-save-model")
                    .label("Save settings")
                    .small()
                    .disabled(running)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.save_model(window, cx);
                    })),
            )
            .child(
                Button::new("guide-test-model")
                    .label("Test connection")
                    .small()
                    .disabled(!ready || testing)
                    .on_click(cx.listener(|this, _, _, cx| this.test_model(cx))),
            )
            .child(
                Button::new("guide-try-model")
                    .label(format!("Try on {TRIAL} blocks"))
                    .small()
                    .disabled(!ready || busy || !self.project.keeps_names())
                    .on_click(cx.listener(|this, _, window, cx| {
                        let blocks = this.trial_blocks(cx);
                        match blocks.is_empty() {
                            true => {
                                this.guide.message =
                                    Some("no reconstructed block to try on yet".into())
                            }
                            false => this.run_model(blocks, window, cx),
                        }
                    })),
            )
            .child(match running {
                true => Button::new("guide-cancel-naming")
                    .label("Cancel")
                    .small()
                    .on_click(cx.listener(|this, _, _, cx| this.guide_cancel_naming(cx))),
                false => Button::new("guide-run-model")
                    .label("Run naming")
                    .primary()
                    .small()
                    .disabled(!ready || busy || !self.project.keeps_names())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.guide.names.confirm = true;
                        cx.notify();
                    })),
            })
    }

    /// What the save and the test said.
    fn model_outcomes(&self, danger: Hsla, ok: Hsla) -> Vec<Div> {
        let card = &self.guide.names;
        let line = |result: &Result<String, String>, what: &str| {
            let (color, text) = match result {
                Ok(said) => (ok, format!("{what}: {said}")),
                Err(why) => (danger, format!("{what} failed: {why}")),
            };
            div().text_sm().text_color(color).child(text)
        };
        let mut lines = Vec::new();
        if let Some(saved) = &card.saved {
            lines.push(match saved {
                Ok(said) => div().text_sm().text_color(ok).child(said.clone()),
                Err(why) => div()
                    .text_sm()
                    .text_color(danger)
                    .child(format!("not saved: {why}")),
            });
        }
        match &card.test {
            Some(Test::Going) => lines.push(div().text_sm().child("testing the connection ...")),
            Some(Test::Ended(result)) => lines.push(line(result, "connection")),
            None => {}
        }
        lines
    }

    /// The question the whole run asks first: which host gets the code.
    fn confirm_row(&self, host: Option<String>, cx: &mut Context<Self>) -> Option<Div> {
        let host = host.filter(|_| self.guide.names.confirm)?;
        Some(
            h_flex()
                .gap_2()
                .items_center()
                .flex_wrap()
                .child(div().text_sm().child(format!(
                    "Send the code of the whole project to {host} for naming?"
                )))
                .child(
                    Button::new("guide-confirm-run")
                        .label("Run naming")
                        .primary()
                        .small()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.run_model(String::new(), window, cx)
                        })),
                )
                .child(
                    Button::new("guide-confirm-no")
                        .label("Not now")
                        .small()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.guide.names.confirm = false;
                            cx.notify();
                        })),
                ),
        )
    }

    fn agent_form(&self, cx: &mut Context<Self>) -> Div {
        let card = &self.guide.names;
        let dir = self.export_dir(cx);
        let going = self.guide.job.as_ref().map(|j| j.kind) == Some(JobKind::Export);
        let drawn = dir.join(".sclbench/export.toml").is_file();
        let task = agent::task_text(&self.project.path, &dir);
        let waiting = card.waiting.unwrap_or(0);
        let counter = agent::counter(waiting, card.at_open.unwrap_or(waiting));
        let mut form = section("Your own agent", cx)
            .child(muted(
                "The project is drawn as a read-only folder of texts. Your agent reads it, \
                 proposes names with one command, and you review them in the next step.",
                cx,
            ))
            .child(self.form_row("Export folder", &card.export, going))
            .child(muted(format!("into {}", dir.display()), cx))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("guide-prepare")
                            .label(if drawn {
                                "Draw the folder again"
                            } else {
                                "Prepare folder"
                            })
                            .primary()
                            .small()
                            .disabled(
                                going || self.guide.job.is_some() || !self.project.keeps_names(),
                            )
                            .on_click(
                                cx.listener(|this, _, window, cx| this.prepare_export(window, cx)),
                            ),
                    )
                    .child(
                        self.open_button("guide-open-export", "Open folder", dir.clone(), cx)
                            .disabled(!drawn),
                    ),
            )
            .children(self.open_note(&["guide-open-export"], cx))
            .children(self.running_row(JobKind::Export, cx));
        match self.guide.ended_of(JobKind::Export) {
            Some(end) if end.ok => form = form.child(export_done(end, cx)),
            Some(end) => form = form.child(self.failure(end, cx)),
            None => {}
        }
        if !drawn {
            return form
                .child(muted(
                    "Prepare the folder first: the task for your agent names it.",
                    cx,
                ))
                .child(label_row("Proposals", counter, cx));
        }
        form.child(muted("Give your agent this task:", cx))
            .child(
                div()
                    .id("guide-task")
                    .max_h(px(260.))
                    .overflow_y_scroll()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().border)
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_xs()
                    .child(task.clone()),
            )
            .child(
                h_flex().gap_2().items_center().child(
                    Button::new("guide-copy-task")
                        .label(if card.copied {
                            "Copied"
                        } else {
                            "Copy the task"
                        })
                        .small()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(task.clone()));
                            this.guide.names.copied = true;
                            cx.notify();
                        })),
                ),
            )
            .child(label_row("Proposals", counter, cx))
            .child(
                h_flex().child(
                    Button::new("guide-to-review")
                        .label("Review the proposals")
                        .small()
                        .disabled(waiting == 0)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.choose_step(StepId::Review, window, cx)
                        })),
                ),
            )
    }
}

fn export_done(end: &Ended, cx: &App) -> Div {
    let line = end
        .output
        .lines()
        .rev()
        .find(|l| l.starts_with("export"))
        .map(|l| l.replace('\t', "  "))
        .unwrap_or_else(|| "the folder is ready".into());
    div().text_sm().text_color(cx.theme().success).child(line)
}
