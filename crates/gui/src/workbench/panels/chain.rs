//! The Workbench side of the chain panel: what it draws and does with the window.

use crate::chain::{Ask, ChainPanel, finished, newest_run, next_step, read_rows, read_runs};
use crate::process::{cli_binary, kill, spawn_logged};
use crate::workbench::Workbench;
use crate::workbench::widgets::{busy, field_text, input, muted, set};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use sclbench_cli::project::chain::{
    Step,
    status::{Active, StepRow, StepState, default_work, own_state, plan_of, read_state, step_rows},
};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

impl Workbench {
    pub fn chain_panel(window: &mut Window, cx: &mut Context<Workbench>) -> ChainPanel {
        let work = input("work folder (default: chain/ beside the .sclb)", window, cx);
        let reload = cx.subscribe_in(&work, window, |this, _, event, _, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.refresh_chain(cx);
            }
        });
        ChainPanel {
            work,
            guest: input("guest path of the original, C:\\work\\orig", window, cx),
            template: input("template (optional)", window, cx),
            iface: input("iface (optional)", window, cx),
            proposed: false,
            from: None,
            only: None,
            rows: step_rows(None, &[], Active::default()),
            child: None,
            plan: None,
            since: 0,
            started: None,
            message: None,
            task: None,
            watch: None,
            last: None,
            refused: None,
            kill_confirm: false,
            _subscriptions: vec![reload],
        }
    }
}

impl Workbench {
    fn is_store(&self) -> bool {
        sclbench_cli::project::is_store(&self.project.path)
    }

    /// The remembered values of this store, `--proposed` on when the store
    /// has proposals and no accepted names, and the steps as they stand.
    pub fn init_chain(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.project.path.clone();
        let remembered = |key| crate::settings::remembered(&store, key).unwrap_or_default();
        // what the last chain run here was given stands in for a forgotten value
        let state = read_state(&self.work_dir(cx))
            .and_then(|s| own_state(s, &store))
            .ok()
            .flatten();
        let guest = Some(remembered("guest"))
            .filter(|g| !g.is_empty())
            .or_else(|| state.and_then(|s| s.original_guest))
            .unwrap_or_default();
        set(&self.chain.guest, &guest, window, cx);
        set(&self.chain.template, &remembered("template"), window, cx);
        set(&self.chain.iface, &remembered("iface"), window, cx);
        self.chain.proposed = !self.names.proposals.is_empty() && self.names.taken.is_empty();
        self.refresh_chain(cx);
    }

    pub(crate) fn work_dir(&self, cx: &App) -> PathBuf {
        let typed = field_text(&self.chain.work, cx);
        match typed.is_empty() {
            true => default_work(&self.project.path),
            false => PathBuf::from(typed),
        }
    }

    /// Reads `chain.json` and the ledger on a background thread.
    pub fn refresh_chain(&mut self, cx: &mut Context<Self>) {
        let (store, work) = (self.project.path.clone(), self.work_dir(cx));
        let (plan, running, since) = (
            self.chain.plan.clone(),
            self.chain_running(),
            self.chain.since,
        );
        self.chain.task = Some(cx.spawn(async move |this, cx| {
            let rows = cx
                .background_executor()
                .spawn(async move {
                    let active = Active {
                        plan: plan.as_deref(),
                        running,
                        since,
                    };
                    read_rows(&store, &work, active)
                })
                .await;
            this.update(cx, |this, cx| {
                match rows {
                    Ok(rows) => {
                        this.chain.rows = rows;
                    }
                    // chain.json may be half written while a step records
                    // no rows of another chain stay on screen
                    Err(error) if !this.chain_running() => {
                        this.chain.rows = step_rows(None, &[], Active::default());
                        this.chain.message = Some(error);
                    }
                    Err(_) => {}
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn run_chain(&mut self, cx: &mut Context<Self>) {
        if self.chain_running() || self.naming_running() || !self.is_store() {
            return;
        }
        let ask = self.chain_ask(cx);
        self.spawn_chain(ask, cx);
    }

    /// What the panel's fields say now.
    fn chain_ask(&self, cx: &App) -> Ask {
        Ask {
            store: self.project.path.clone(),
            work: Some(self.work_dir(cx)),
            proposed: self.chain.proposed,
            guest: field_text(&self.chain.guest, cx),
            template: field_text(&self.chain.template, cx),
            iface: field_text(&self.chain.iface, cx),
            from: self.chain.from,
            only: self.chain.only,
            kill_step7: false,
        }
    }

    /// The same chain once more after the refusal, stopping the STEP 7 that
    /// runs on this PC: only the click on the offered button comes here.
    fn run_chain_killing_step7(&mut self, cx: &mut Context<Self>) {
        self.chain.kill_confirm = false;
        let Some(ask) = self.chain.last.clone() else {
            return;
        };
        if self.chain_running() || self.naming_running() || !self.is_store() {
            return;
        }
        self.spawn_chain(
            Ask {
                kill_step7: true,
                ..ask
            },
            cx,
        );
    }

    fn spawn_chain(&mut self, ask: Ask, cx: &mut Context<Self>) {
        let work = ask
            .work
            .clone()
            .unwrap_or_else(|| default_work(&self.project.path));
        for (key, value) in [
            ("guest", &ask.guest),
            ("template", &ask.template),
            ("iface", &ask.iface),
        ] {
            let _ = crate::settings::remember(&ask.store, key, value);
        }
        // before the spawn: a step of a quick run must not count as old
        let since = newest_run(&read_runs(&ask.store));
        let child = spawn_logged(
            &cli_binary(),
            &ask.args(),
            &work.join("gui-chain.log"),
            false,
        );
        match child {
            Ok(child) => {
                self.chain.since = since;
                self.chain.started = Some(std::time::Instant::now());
                self.chain.plan = Some(plan_of(ask.from, ask.only));
                self.chain.child = Some(Arc::new(Mutex::new(child)));
                self.chain.message = None;
                // this run's refusal is not the one just read
                self.chain.refused = None;
                self.chain.kill_confirm = false;
                self.chain.last = Some(ask);
                self.watch_chain(work, cx);
            }
            Err(error) => self.chain.message = Some(format!("cannot start sclbench: {error}")),
        }
        cx.notify();
    }

    /// Once a second: has the process ended, what do the files say.
    fn watch_chain(&mut self, work: PathBuf, cx: &mut Context<Self>) {
        self.chain.watch = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let Ok(ended) = this.update(cx, |this, cx| {
                    let status = this
                        .chain
                        .child
                        .as_ref()
                        .and_then(|c| c.lock().ok()?.try_wait().ok().flatten());
                    // a lost child counts as ended
                    let gone = this.chain.child.is_none();
                    if status.is_some() || gone {
                        this.chain.child = None;
                        let log =
                            std::fs::read_to_string(work.join("gui-chain.log")).unwrap_or_default();
                        this.chain.message = Some(finished(status, &log));
                        // the local mode's refusal: the way out is a button,
                        // never the flag on its own
                        this.chain.refused = crate::chain::refusal_text(&log);
                        this.chain.kill_confirm = false;
                        this.read_pipeline(cx);
                    }
                    this.refresh_chain(cx);
                    status.is_some() || gone
                }) else {
                    return;
                };
                if ended {
                    return;
                }
            }
        }));
    }

    fn cancel_chain(&mut self, cx: &mut Context<Self>) {
        if let Some(child) = &self.chain.child {
            kill(child);
            self.chain.message = Some(
                "Cancelled. A VM step already started finishes in the guest on its own.".into(),
            );
        }
        cx.notify();
    }

    pub fn render_chain(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme_border, muted, primary) = {
            let t = cx.theme();
            (t.border, t.muted_foreground, t.primary)
        };
        let running = self.chain_running();
        let body = match self.is_store() {
            false => v_flex().child(
                div()
                    .text_color(muted)
                    .child("A chain runs on a .sclb store; this is a project folder."),
            ),
            true => v_flex()
                .gap_2()
                .children(self.chain.rows.iter().map(|row| step_line(row, cx)))
                .child(self.chain_options(running, cx)),
        };
        v_flex()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(theme_border)
            .child(div().text_color(primary).child("Chain"))
            .child(body)
            .when(running, |col| {
                let secs = self.chain.started.map_or(0, |at| at.elapsed().as_secs());
                let (words, share) = crate::chain::progress_words(&self.chain.rows, secs);
                // the chain's watch reads its rows every second: the time moves on with them
                col.child(busy("chain-busy", words, Some(share)))
                    .child(div().text_xs().text_color(muted).child(
                    "Renaming and accepting names wait while the chain runs: the build reads them. \
                     Cancel stops the process here; a VM step already started finishes in the guest.",
                ))
            })
            .when_some(self.chain.refused.clone(), |col, refusal| {
                col.child(self.kill_question(refusal, running, cx))
            })
            .when_some(self.chain.message.clone(), |col, message| {
                col.child(div().text_sm().child(message))
            })
    }

    /// The way out of the local mode's refusal: the same chain again with
    /// `--kill-step7`, asked once (what SIMATIC holds unsaved is lost).
    fn kill_question(&self, refusal: String, running: bool, cx: &mut Context<Self>) -> Div {
        let danger = cx.theme().danger;
        let mut out = v_flex()
            .gap_1()
            .child(div().text_sm().text_color(danger).child(refusal))
            .child(muted(
                "The chain stopped there. Stopping STEP 7 and PLCSIM lets this PC run the step; \
                 SIMATIC Manager is closed, and with it any change not saved.",
                cx,
            ));
        if running {
            return out;
        }
        out = out.child(match self.chain.kill_confirm {
            false => h_flex().child(
                Button::new("chain-kill-step7")
                    .label("Stop STEP 7 and run again")
                    .small()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.chain.kill_confirm = true;
                        cx.notify();
                    })),
            ),
            true => h_flex()
                .gap_2()
                .child(
                    Button::new("chain-kill-step7-yes")
                        .label("Close STEP 7 and run")
                        .small()
                        .on_click(cx.listener(|this, _, _, cx| this.run_chain_killing_step7(cx))),
                )
                .child(
                    Button::new("chain-kill-step7-no")
                        .label("Keep it open")
                        .small()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.chain.kill_confirm = false;
                            this.chain.refused = None;
                            cx.notify();
                        })),
                ),
        });
        out
    }

    fn chain_options(&self, running: bool, cx: &mut Context<Self>) -> impl IntoElement {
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
        let choose = |id: &'static str, label: &'static str, step: Option<Step>, from: bool| {
            let text = format!("{label}: {}", step.map_or("-", Step::code));
            Button::new(id)
                .label(text)
                .small()
                .ghost()
                .disabled(running)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let next = next_step(step);
                    match from {
                        true => (this.chain.from, this.chain.only) = (next, None),
                        false => (this.chain.only, this.chain.from) = (next, None),
                    }
                    cx.notify();
                }))
        };
        let action = match running {
            true => Button::new("chain-cancel")
                .label("Cancel")
                .small()
                .on_click(cx.listener(|this, _, _, cx| this.cancel_chain(cx))),
            false => Button::new("chain-run")
                .label("Run chain")
                .small()
                .on_click(cx.listener(|this, _, _, cx| this.run_chain(cx))),
        };
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(action)
                    .child(
                        Button::new("chain-proposed")
                            .label("--proposed")
                            .small()
                            .ghost()
                            .disabled(running)
                            .selected(self.chain.proposed)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.chain.proposed = !this.chain.proposed;
                                cx.notify();
                            })),
                    )
                    .child(choose("chain-from", "from", self.chain.from, true))
                    .child(choose("chain-only", "only", self.chain.only, false))
                    .child(
                        Button::new("chain-reload")
                            .label("Reload")
                            .small()
                            .ghost()
                            .on_click(cx.listener(|this, _, _, cx| this.refresh_chain(cx))),
                    ),
            )
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .flex_wrap()
                    .child(field("original (guest)", &self.chain.guest, 260.))
                    .child(field("template", &self.chain.template, 200.))
                    .child(field("iface", &self.chain.iface, 70.))
                    .child(field("work", &self.chain.work, 280.)),
            )
    }
}

fn state_color(state: StepState, cx: &App) -> Hsla {
    let theme = cx.theme();
    match state {
        StepState::Ok => theme.success,
        StepState::Differs => theme.warning,
        StepState::Failed => theme.danger,
        StepState::Running => theme.primary,
        StepState::NotRun | StepState::Skipped => theme.muted_foreground,
    }
}

fn step_line(row: &StepRow, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    let color = state_color(row.state, cx);
    h_flex()
        .gap_2()
        .items_center()
        .text_sm()
        .child(div().w(px(90.)).flex_none().child(row.step.code()))
        .child(
            div()
                .w(px(70.))
                .flex_none()
                .text_center()
                .rounded_full()
                .text_xs()
                .text_color(color)
                .border_1()
                .border_color(color)
                .child(row.state.label()),
        )
        .child(
            div()
                .w(px(60.))
                .flex_none()
                .text_color(muted)
                .child(row.run.map(|r| format!("run {r}")).unwrap_or_default()),
        )
        .child(
            div()
                .w(px(50.))
                .flex_none()
                .text_color(muted)
                .child(row.seconds.map(|s| format!("{s} s")).unwrap_or_default()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(row.summary.clone()),
        )
}
