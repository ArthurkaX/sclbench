//! The Workbench side of the naming_run panel: what it draws and does with the window.

use crate::naming_run::{
    ExportNeed, Mode, NameAsk, NamingPanel, Phase, Progress, TAIL, config_file, default_export,
    ended, export_need, log_path, parse_log, read_config, tail,
};
use crate::process::{Exit, cli_binary, kill, poll, spawn_logged};
use crate::sys::text::elapsed;
use crate::workbench::Workbench;
use crate::workbench::widgets::{field_text, input, progress_bar, set};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputState},
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use std::path::PathBuf;
use std::process::ExitStatus;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The keys this panel remembers per store in `gui.conf`.
const KEYS: [&str; 6] = [
    "name-mode",
    "name-export",
    "name-model",
    "name-jobs",
    "name-blocks",
    "name-replace",
];

impl Workbench {
    pub fn naming_panel(window: &mut Window, cx: &mut App) -> NamingPanel {
        NamingPanel {
            open: false,
            mode: Mode::Agent,
            replace: false,
            export: input("export/ beside the .sclb", window, cx),
            model: input("llm.toml's", window, cx),
            jobs: input("jobs", window, cx),
            blocks: input("all, or FB10 DB5", window, cx),
            config: Err(String::new()),
            child: None,
            phase: Phase::Name,
            ask: None,
            started: None,
            took: None,
            progress: Progress::default(),
            tail: Vec::new(),
            cancelled: false,
            message: None,
            watch: None,
        }
    }

    /// The values remembered for this store, and the settings file read.
    pub fn init_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.project.path.clone();
        let remembered = |key| crate::settings::remembered(&store, key).unwrap_or_default();
        let [mode, export, model, jobs, blocks, replace] = KEYS.map(remembered);
        self.naming.mode = Mode::parse(&mode);
        self.naming.replace = replace == "yes";
        set(&self.naming.export, &export, window, cx);
        set(&self.naming.model, &model, window, cx);
        set(&self.naming.jobs, &jobs, window, cx);
        set(&self.naming.blocks, &blocks, window, cx);
        self.naming.config = read_config();
    }

    fn naming_ask(&self, cx: &App) -> NameAsk {
        let store = self.project.path.clone();
        let export = match field_text(&self.naming.export, cx) {
            typed if typed.is_empty() => default_export(&store),
            typed => PathBuf::from(typed),
        };
        NameAsk {
            mode: self.naming.mode,
            export,
            model: field_text(&self.naming.model, cx),
            jobs: field_text(&self.naming.jobs, cx),
            blocks: field_text(&self.naming.blocks, cx),
            replace: self.naming.replace,
            config: config_file(),
            store,
        }
    }

    fn remember_naming(&self, ask: &NameAsk, cx: &App) {
        let typed = field_text(&self.naming.export, cx);
        let replace = if ask.replace { "yes" } else { "" };
        let values = [
            ask.mode.code(),
            &typed,
            &ask.model,
            &ask.jobs,
            &ask.blocks,
            replace,
        ];
        for (key, value) in KEYS.iter().zip(values) {
            let _ = crate::settings::remember(&ask.store, key, value);
        }
    }

    /// The run of the guide's step 4: one request per unit to the model
    /// `llm.toml` names, over `blocks` (`FB10 FB11`; empty: every block).
    pub(crate) fn guide_name(&mut self, blocks: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.naming.mode = Mode::Single;
        self.naming.replace = false;
        set(&self.naming.model, "", window, cx);
        set(&self.naming.jobs, "", window, cx);
        set(&self.naming.blocks, blocks, window, cx);
        self.start_naming(window, cx);
    }

    /// Stops the run going, for the guide's Cancel.
    pub(crate) fn guide_cancel_naming(&mut self, cx: &mut Context<Self>) {
        self.cancel_naming(cx);
    }

    /// Where the run is, the last lines of its log and how it ended, for the
    /// card of step 4: nothing before a run was started.
    pub(crate) fn guide_naming_view(&self, cx: &mut Context<Self>) -> Div {
        let (muted, primary) = (cx.theme().muted_foreground, cx.theme().primary);
        let naming = &self.naming;
        v_flex()
            .gap_1()
            .children(self.naming_line(primary, cx))
            .children(
                naming
                    .tail
                    .iter()
                    .filter(|_| self.naming_running())
                    .map(|line| {
                        div()
                            .text_xs()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(muted)
                            .truncate()
                            .child(line.clone())
                    }),
            )
            .when_some(naming.message.clone(), |col, message| {
                col.child(div().text_sm().child(message))
            })
    }

    fn start_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.naming_running() || !sclbench_cli::project::is_store(&self.project.path) {
            return;
        }
        if self.chain_running() {
            self.naming.message = Some("A chain runs: naming waits until it ends.".into());
            return cx.notify();
        }
        self.naming.config = read_config();
        if let Err(error) = &self.naming.config {
            self.naming.message = Some(error.clone());
            return cx.notify();
        }
        let ask = self.naming_ask(cx);
        self.remember_naming(&ask, cx);
        let phase = match ask.mode {
            Mode::Single => Phase::Name,
            Mode::Agent => match export_need(&ask.store, &ask.export) {
                ExportNeed::Fresh => Phase::Name,
                ExportNeed::Draw(_) => Phase::Export,
                ExportNeed::Foreign(of) => {
                    self.naming.message = Some(format!(
                        "{} is the export of {of}: choose another folder.",
                        ask.export.display()
                    ));
                    return cx.notify();
                }
            },
        };
        self.naming.progress = Progress::default();
        self.naming.tail.clear();
        self.naming.cancelled = false;
        self.naming.took = None;
        self.naming.started = Some(Instant::now());
        self.naming.ask = Some(ask);
        if self.start_phase(phase, false) {
            self.watch_naming(window, cx);
        }
        cx.notify();
    }

    /// Starts the process of `phase`; `append` keeps the log of the export.
    /// Whether it started.
    fn start_phase(&mut self, phase: Phase, append: bool) -> bool {
        let Some(ask) = self.naming.ask.clone() else {
            return false;
        };
        let args = match phase {
            Phase::Export => ask.export_args(),
            Phase::Name => ask.args(),
        };
        match spawn_logged(&cli_binary(), &args, &log_path(&ask.store), append) {
            Ok(child) => {
                self.naming.phase = phase;
                self.naming.child = Some(Arc::new(Mutex::new(child)));
                self.naming.message = None;
                true
            }
            Err(error) => {
                self.naming.message = Some(format!("cannot start sclbench: {error}"));
                self.naming.took = self.naming.started.map(|s| s.elapsed());
                false
            }
        }
    }

    /// Once a second: has the process ended, what does its log say.
    fn watch_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let log = log_path(&self.project.path);
        self.naming.watch = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let Ok(child) = this.update(cx, |this, _| this.naming.child.clone()) else {
                    return;
                };
                let path = log.clone();
                let (exit, text) = cx
                    .background_executor()
                    .spawn(async move { poll(child.as_deref(), &path) })
                    .await;
                let Ok(ended) = this.update_in(cx, |this, window, cx| {
                    this.naming_read(exit, &text, window, cx)
                }) else {
                    return;
                };
                if ended {
                    return;
                }
            }
        }));
    }
}

impl Workbench {
    /// Takes in the log read; when the process has ended, the export goes on
    /// to the naming, the naming to its message and the proposals read again.
    /// Whether the watch is over.
    fn naming_read(
        &mut self,
        exit: Exit,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.naming.progress = parse_log(text);
        self.naming.tail = tail(text, TAIL);
        let status = match exit {
            Exit::Running => {
                cx.notify();
                return false;
            }
            Exit::Done(status) => Ok(status),
            Exit::Broken(why) => Err(why),
        };
        self.naming.child = None;
        let success = status.as_ref().is_ok_and(|s| s.success());
        if self.naming.phase == Phase::Export && success && !self.naming.cancelled {
            let going = self.start_phase(Phase::Name, true);
            cx.notify();
            return !going;
        }
        self.naming_ended(status, window, cx);
        true
    }

    fn naming_ended(
        &mut self,
        status: Result<ExitStatus, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let naming = &mut self.naming;
        naming.took = naming.started.map(|s| s.elapsed());
        let last = naming.tail.last().map(String::as_str);
        naming.message = Some(match (naming.cancelled, naming.phase) {
            (true, _) => "Cancelled. The proposals of the units done before are stored.".to_owned(),
            (false, phase) => match (&status, phase) {
                (Err(why), _) => {
                    format!("The process cannot be watched any more ({why}): see its log.")
                }
                (Ok(_), Phase::Export) => format!("The export failed: {}", last.unwrap_or("")),
                (Ok(s), Phase::Name) => ended(Some(s.success()), &naming.progress, last),
            },
        });
        self.read_pipeline(cx);
        let changed = crate::names::Changed::by_proposals(self.project.preview);
        self.reopen_changed(changed, window, cx);
    }

    fn cancel_naming(&mut self, cx: &mut Context<Self>) {
        if let Some(child) = &self.naming.child {
            kill(child);
            self.naming.cancelled = true;
            self.naming.message = Some("Cancelling ...".into());
        }
        cx.notify();
    }

    pub fn render_naming(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (border, muted, primary) = {
            let t = cx.theme();
            (t.border, t.muted_foreground, t.primary)
        };
        let naming = &self.naming;
        let running = self.naming_running();
        let toggle = Button::new("naming-toggle")
            .label(match naming.open {
                true => "Naming run \u{25be}",
                false => "Naming run \u{25b8}",
            })
            .small()
            .ghost()
            .on_click(cx.listener(|this, _, _, cx| {
                this.naming.open = !this.naming.open;
                // a settings file written or fixed since shows on opening
                if this.naming.open && !this.naming_running() {
                    this.naming.config = read_config();
                }
                cx.notify();
            }));
        let open = naming.open || running;
        v_flex()
            .gap_1()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(border)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(toggle)
                    .child(self.naming_action(running, cx))
                    .when(open, |row| {
                        row.child(div().flex_1().min_w_0().text_xs().text_color(muted).child(
                            match &naming.config {
                                Ok(model) => model.clone(),
                                Err(error) => error.clone(),
                            },
                        ))
                    })
                    .when(!open, |row| row.children(self.naming_line(primary, cx))),
            )
            .when(open, |col| {
                col.child(self.naming_options(running, cx))
                    .children(self.naming_line(primary, cx))
                    .children(naming.tail.iter().map(|line| {
                        div()
                            .text_xs()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(muted)
                            .truncate()
                            .child(line.clone())
                    }))
            })
            .when_some(naming.message.clone(), |col, message| {
                col.child(div().text_sm().child(message))
            })
    }

    fn naming_action(&self, running: bool, cx: &mut Context<Self>) -> Button {
        match running {
            true => Button::new("naming-cancel")
                .label("Cancel")
                .small()
                .on_click(cx.listener(|this, _, _, cx| this.cancel_naming(cx))),
            false => Button::new("naming-run")
                .label("Run naming")
                .small()
                // not disabled by the settings: a click reads them again
                .disabled(self.chain_running())
                .on_click(cx.listener(|this, _, window, cx| this.start_naming(window, cx))),
        }
    }

    /// Where the run is: the process, the wave, the counts, the time.
    fn naming_line(&self, color: Hsla, cx: &App) -> Option<Div> {
        let naming = &self.naming;
        let started = naming.started?;
        let took = naming.took.unwrap_or_else(|| started.elapsed());
        let p = &naming.progress;
        let mut parts = Vec::new();
        match (self.naming_running(), naming.phase) {
            (true, Phase::Export) => parts.push("drawing the export".to_owned()),
            _ => {
                if let Some(w) = p.wave {
                    parts.push(format!("wave {} of {} ({} units)", w.n, w.of, w.units));
                }
                if let Some(n) = p.second_pass {
                    parts.push(format!("second pass of {n} units"));
                }
                parts.push(format!("{} units done, {} failed", p.units, p.failed));
                parts.push(format!("{} proposed, {} refused", p.proposed, p.refused));
            }
        }
        parts.push(elapsed(took.as_secs()));
        let line = div()
            .text_sm()
            .text_color(color)
            .child(parts.join("  \u{b7}  "));
        // its watch reads the log every second: the bar and the time move on with it
        let share = (naming.phase == Phase::Name).then(|| p.share()).flatten();
        Some(match self.naming_running() {
            true => v_flex()
                .gap_1()
                .child(progress_bar("naming-busy", share, cx).w(px(320.)))
                .child(line),
            false => line,
        })
    }

    fn naming_options(&self, running: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let field = |label: &'static str, e: &Entity<InputState>, width: f32| {
            h_flex()
                .gap_1()
                .items_center()
                .child(div().text_xs().child(label))
                .child(
                    div()
                        .w(px(width))
                        .child(Input::new(e).small().disabled(running)),
                )
        };
        let mode = |id: &'static str, label: &'static str, mode: Mode| {
            Button::new(id)
                .label(label)
                .small()
                .ghost()
                .disabled(running)
                .selected(self.naming.mode == mode)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.naming.mode = mode;
                    cx.notify();
                }))
        };
        h_flex()
            .gap_3()
            .items_center()
            .flex_wrap()
            .child(mode("naming-agent", "--agent", Mode::Agent))
            .child(mode("naming-single", "--single", Mode::Single))
            .child(
                Button::new("naming-replace")
                    .label("--replace")
                    .small()
                    .ghost()
                    .disabled(running)
                    .selected(self.naming.replace)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.naming.replace = !this.naming.replace;
                        cx.notify();
                    })),
            )
            .when(self.naming.mode == Mode::Agent, |row| {
                row.child(field("export", &self.naming.export, 280.))
            })
            .child(field("model", &self.naming.model, 200.))
            .child(field("jobs", &self.naming.jobs, 50.))
            .child(field("blocks", &self.naming.blocks, 160.))
    }
}
