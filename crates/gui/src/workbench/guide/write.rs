//! Step 6's "Write into STEP 7" (the link spec, scenario 1 steps 4–7, sketch 2.2): the build written by
//! s7daemon into a new copy of the original open in SIMATIC Manager, into the user's own copy of
//! it, or (only what changed) into the copy this project file wrote before. The card reads the
//! daemon's state from its global (`sys::daemon`): nothing here waits for the daemon in a frame.

use crate::guide::JobKind;
use crate::guide::save;
use crate::sys::daemon::{self, status::Seen, write};
use crate::sys::text::plural;
use crate::workbench::Workbench;
use crate::workbench::widgets::{muted, progress_bar, section};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use sclbench_db::OriginalKind;
use std::path::{Path, PathBuf};
use write::{Card, How, Plan, Running, Written};

/// A folder there already, with something in it.
fn taken(path: &Path) -> bool {
    std::fs::read_dir(path).is_ok_and(|mut d| d.next().is_some()) || path.is_file()
}

impl Workbench {
    /// The folder the project file's STEP 7 project was imported from.
    fn imported_from(&self) -> Option<String> {
        // the form keeps its words while the project file is read again
        self.summary
            .report()?
            .originals
            .iter()
            .find(|o| o.kind == OriginalKind::Step7Project)
            .map(|o| o.imported_from.clone())
    }

    fn write_choice(&self, seen: Option<&Seen>) -> write::Choice {
        let projects = match seen {
            Some(Seen::Up { projects, .. }) => Some(projects),
            _ => None,
        };
        let from = self.imported_from();
        let here = std::path::absolute(&self.project.path).unwrap_or_default();
        let equal = (self.guide.copy_folder.is_some())
            .then(|| self.guide.copy_drift.equal())
            .flatten();
        write::choose(projects, &here, from.as_deref(), &taken, equal)
    }

    /// The build folder proposed now holds a good build made after the last change of names.
    fn built_since_names(&self, cx: &App) -> bool {
        self.summary.report().is_some_and(|r| {
            crate::guide::review::built_since_names(
                &r.runs,
                r.names_changed_at.as_deref(),
                &self.build_dir(cx),
            )
        })
    }

    pub(super) fn write_card(&self, cx: &mut Context<Self>) -> Div {
        let (seen, card) = match daemon::write_state(cx) {
            Some((seen, card)) => (seen.cloned(), card.clone()),
            None => (None, Card::Idle),
        };
        // a refusal answers the build it followed: names accepted since leave it stale
        let card = match card {
            Card::Refused(_) if !self.built_since_names(cx) => Card::Idle,
            card => card,
        };
        let has_daemon = daemon::write_state(cx).is_some();
        let body = section("Write into STEP 7", cx);
        match card {
            Card::Asking { what, copy, .. } => {
                let build = self.running_row(JobKind::Build, cx);
                // sent, the daemon's answer not here yet: a bar all the same
                let waiting = build
                    .is_none()
                    .then(|| progress_bar("guide-write-asking", None, cx));
                body.child(div().text_sm().child(format!("{copy}: {what}")))
                    .children(build)
                    .children(waiting)
            }
            Card::Running(r) => body.child(self.write_running(&r, cx)),
            Card::Lost { run, copy, log } => body
                .child(div().text_sm().text_color(cx.theme().danger).child(format!(
                    "the end of the run was not seen: s7daemon no longer runs the write. The copy \
                     {copy} is not verified nor in the ledger, and may be half written (an import \
                     already started goes on alone: its log {log}). Check the copy, its log and \
                     the backup folder .git/s7sync/before/{run} in its sync folder"
                )))
                .child(
                    h_flex()
                        .gap_2()
                        .child(self.open_button("guide-write-lost-log", "Open log", log.into(), cx))
                        .child(again_button(cx)),
                )
                .children(self.open_note(&["guide-write-lost-log"], cx)),
            Card::Done(w) => body.child(self.write_result(&w, cx)).child(
                v_flex()
                    .pt_3()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(self.write_form(seen.as_ref(), has_daemon, &Card::Idle, cx)),
            ),
            Card::Refused(why) => body
                .child(
                    div()
                        .text_sm()
                        .text_color(match sclbench_link::words::nothing_to_write(&why) {
                            true => cx.theme().muted_foreground,
                            false => cx.theme().danger,
                        })
                        .child(why),
                )
                .child(
                    v_flex()
                        .pt_3()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .child(self.write_form(seen.as_ref(), has_daemon, &Card::Idle, cx)),
                ),
            Card::Idle => {
                let form = body.child(self.write_form(seen.as_ref(), has_daemon, &card, cx));
                match self.acceptance_panel(cx) {
                    Some(panel) => form.child(panel),
                    None => form,
                }
            }
        }
    }

    /// The target, the copy, what goes in, and the button; greyed with the reason.
    fn write_form(
        &self,
        seen: Option<&Seen>,
        has_daemon: bool,
        card: &Card,
        cx: &mut Context<Self>,
    ) -> Div {
        let blocked = write::blocked(seen, has_daemon, card).or_else(|| {
            self.keep_active(cx).then(|| write::Blocked {
                why: "keeping the original goes on: wait for its end".into(),
                start: false,
            })
        });
        // a project folder has no originals kept: `project restore` needs the project file
        let keeps = self.project.path.extension().is_some_and(|e| e == "sclb");
        let choice = self.write_choice(seen);
        let busy = self.guide.job.is_some();
        let (about, what, button, plan, toggle) =
            Self::write_target(&choice, self.guide.write_new_copy && choice.there.is_some());
        let original = match &choice.copy.original {
            Some(original) => format!("the original {original} is open in SIMATIC Manager"),
            None => "the original is not open in SIMATIC Manager: blocks go back from the original the project file keeps".into(),
        };
        let notes: Vec<_> = choice
            .notes
            .iter()
            .filter(|n| {
                !self.guide.write_new_copy
                    || !choice.there.as_ref().is_some_and(|t| n.contains(&t.name))
            })
            .collect();
        let form = v_flex()
            .gap_1()
            .child(muted(about, cx))
            .child(div().text_sm().child(what))
            .child(muted(original, cx))
            .children(notes.into_iter().map(|n| muted(format!("· {n}"), cx)))
            .when_some(toggle, |form, label| {
                form.child(
                    h_flex().child(
                        Button::new("guide-write-new-copy")
                            .label(label)
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.guide.write_new_copy = !this.guide.write_new_copy;
                                cx.notify();
                            })),
                    ),
                )
            });
        Self::write_action_form(form, blocked, busy, keeps, button, plan, cx)
    }

    /// The write button, the optional daemon start, and why the button is greyed.
    fn write_action_form(
        mut form: Div,
        blocked: Option<write::Blocked>,
        busy: bool,
        keeps: bool,
        button: String,
        plan: Plan,
        cx: &mut Context<Workbench>,
    ) -> Div {
        let disabled = blocked.is_some() || busy || !keeps;
        form = form.child(
            h_flex()
                .gap_2()
                .child(
                    Button::new("guide-write")
                        .label(button)
                        .primary()
                        .small()
                        .disabled(disabled)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.start_write(plan.clone(), window, cx)
                        })),
                )
                .when(blocked.as_ref().is_some_and(|b| b.start), |row| {
                    row.child(
                        Button::new("guide-write-start")
                            .label("Start s7daemon")
                            .small()
                            .on_click(|_, _, cx| daemon::start_from_card(cx)),
                    )
                }),
        );
        if let Some(b) = blocked {
            form = form.child(muted(b.why, cx));
        } else if !keeps {
            form = form.child(muted("a project folder: open its project file", cx));
        }
        form
    }

    /// The build first (as Write sources does), then the write once it ends.
    fn start_write(&mut self, plan: Plan, window: &mut Window, cx: &mut Context<Self>) {
        if self.keep_active(cx) {
            return;
        }
        let dir = self.build_dir(cx);
        let mut args = save::build_args(&self.project.path, &dir);
        args.extend(plan.build_args());
        self.guide.write_failed_shown = false;
        self.start_job(JobKind::Build, args, window, cx);
        if self
            .guide
            .job
            .as_ref()
            .is_none_or(|j| j.kind != JobKind::Build)
        {
            return;
        }
        self.guide.built_for_write = true;
        self.guide.manual_shown = false;
        self.guide.write_new_copy = false;
        daemon::set_card(
            Card::Asking {
                what: "building the sources first".into(),
                copy: plan.shown.clone(),
                log: String::new(),
                plan: plan.steps(),
            },
            cx,
        );
        // after the build's own reading of its folder (job_ended), outside that update
        let me = cx.entity().downgrade();
        self.guide.after_build = Some(Box::new(move |ok, cx: &mut App| {
            cx.defer(move |cx| {
                me.update(cx, |this, cx| this.write_after_build(plan, ok, cx))
                    .ok();
            })
        }));
    }

    /// The build before a write ended: the write sent, or why not.
    fn write_after_build(&mut self, plan: Plan, ok: bool, cx: &mut Context<Self>) {
        let refuse =
            |why: &str, cx: &mut Context<Self>| daemon::set_card(Card::Refused(why.into()), cx);
        if self.keep_active(cx) {
            return refuse(
                "keeping the original goes on: the write was not started",
                cx,
            );
        }
        if !ok {
            return refuse(
                "the build failed or was cancelled: see Sources for STEP 7 above",
                cx,
            );
        }
        let Some(Ok((dir, plcs))) = &self.guide.built else {
            return refuse("the build folder could not be read", cx);
        };
        let Some(plc) = plcs.first() else {
            return refuse("the build wrote no program folder", cx);
        };
        let plc_name = plc
            .dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let log = std::path::absolute(plc.dir.join("import.log"))
            .unwrap_or_default()
            .display()
            .to_string();
        // the daemon runs in a folder of its own: paths as it can read them
        let full = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
        let request = plan.request(
            full(&self.project.path).display().to_string(),
            full(dir).display().to_string(),
            plc_name,
        );
        let what = match plcs.len() {
            1 => "sent to s7daemon".to_string(),
            n => format!(
                "sent to s7daemon: the first of {} (the others with s7daemon-cli write-build --plc)",
                plural(n, "program")
            ),
        };
        daemon::set_card(
            Card::Asking {
                what,
                plan: plan.steps(),
                copy: plan.shown,
                log,
            },
            cx,
        );
        daemon::write_build(request, cx);
    }

    /// Two bars: the whole write by its steps, and the step going on (counted when the daemon
    /// counts it, else a still bar); the time, redrawn each second (`daemon::start`'s tick).
    fn write_running(&self, r: &Running, cx: &mut Context<Self>) -> Div {
        let v = r.view(std::time::Instant::now());
        let steps = r.steps.iter().map(|(name, outcome)| {
            let name = sclbench_link::words::step(name);
            muted(format!("✓ {name}: {outcome}"), cx)
        });
        v_flex()
            .gap_1()
            .child(div().text_sm().child(r.copy.clone()))
            .child(div().text_sm().child(format!("{} · {}", v.step, v.elapsed)))
            .child(progress_bar("guide-write-whole", Some(v.whole), cx))
            .child(progress_bar("guide-write-step", v.count, cx))
            .child(div().text_sm().child(v.inner))
            .children(v.quiet.map(|q| muted(q, cx)))
            .children(steps)
            .child(
                h_flex().gap_2().child(
                    Button::new("guide-write-cancel")
                        .label("Cancel")
                        .small()
                        .disabled(r.cancel.is_some())
                        .on_click(|_, _, cx| daemon::cancel_write(cx)),
                ),
            )
            .children(r.cancel.clone().map(|c| muted(c, cx)))
    }

    fn write_result(&self, w: &Written, cx: &mut Context<Self>) -> Div {
        let (mark, color) = match (w.end.as_str(), w.ok) {
            (_, true) => ("✓", cx.theme().success),
            ("written", false) => ("!", cx.theme().warning),
            _ => ("✗", cx.theme().danger),
        };
        let mut out = v_flex().gap_1().child(
            div()
                .text_sm()
                .text_color(color)
                .child(format!("{mark} {} {}", w.name, w.end)),
        );
        if w.end == "written" {
            out = out.child(div().text_sm().child(format!(
                "{} written · {} failed{}",
                w.compiled,
                w.failed.len(),
                match (w.failed.is_empty(), w.put_back) {
                    (true, _) => String::new(),
                    (false, true) => format!(", original kept: {}", w.failed.join(" ")),
                    (false, false) => format!(", not put back: {}", w.failed.join(" ")),
                }
            )));
            // blocks that differ from the original are the write's result, not its failure
            // (the daemon's `ok` holds): a warning
            if let Some(v) = &w.verify {
                let line = div().text_sm().child(format!("verify: {v}"));
                out = out.child(match w.differ.is_empty() {
                    true => line,
                    false => line.text_color(cx.theme().warning),
                });
            }
        } else {
            out = out.child(muted(
                w.why.clone().unwrap_or_else(|| w.summary.clone()),
                cx,
            ));
        }
        out = out.children(w.problems.iter().map(|p| muted(format!("· {p}"), cx)));
        out = match self.acceptance_panel(cx) {
            Some(panel) => out.child(panel),
            None if !w.differ.is_empty() => {
                out.child(muted("reading the differences from the original...", cx))
            }
            None => out,
        };
        out.child(self.write_buttons(w, cx))
            .children(self.open_note(&["guide-write-log"], cx))
            .when(self.guide.write_failed_shown, |col| {
                col.children(failed_lines(w, cx))
            })
    }

    fn write_buttons(&self, w: &Written, cx: &mut Context<Self>) -> Div {
        let shown = self.guide.write_failed_shown;
        h_flex()
            .gap_2()
            .when(!w.failed.is_empty(), |row| {
                row.child(
                    Button::new("guide-write-failed")
                        .label(match shown {
                            true => "Hide blocks",
                            false => "Show failed",
                        })
                        .small()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.guide.write_failed_shown = !this.guide.write_failed_shown;
                            cx.notify();
                        })),
                )
            })
            .when(!w.log.is_empty(), |row| {
                row.child(self.open_button(
                    "guide-write-log",
                    "Open log",
                    PathBuf::from(&w.log),
                    cx,
                ))
            })
            .child(
                Button::new("guide-write-report")
                    .label("Report")
                    .small()
                    .disabled(self.guide.job.is_some())
                    .on_click(cx.listener(|this, _, window, cx| {
                        let file = save::report_file(&this.project.path);
                        let args = save::report_args(&this.project.path, &file);
                        this.start_job(JobKind::Report, args, window, cx);
                    })),
            )
    }

    /// The target words, button, plan and the optional switch between the open project and a new
    /// copy. `new_copy` picks a new copy even when the target rules found an open project there.
    fn write_target(
        choice: &write::Choice,
        new_copy: bool,
    ) -> (String, String, String, Plan, Option<String>) {
        let there = choice.there.as_ref().filter(|_| !new_copy);
        let plan = match there {
            Some(_) => choice.plan(),
            None if new_copy && choice.there.is_some() => choice.new_copy_plan(),
            None => choice.plan(),
        };
        let toggle = choice.there.as_ref().map(|t| match new_copy {
            true => format!("Write into {} instead", t.name),
            false => "Make a new copy instead".to_string(),
        });
        let (about, what, button) = match there {
            Some(t) => match &t.how {
                How::Changes { base } => (
                    format!(
                        "Builds again against the build written last ({base}): only the sources \
                         that changed and those naming them go in, one by one; {} is copied into \
                         its sync folder first and compared with that copy after.",
                        t.name
                    ),
                    format!(
                        "Write changes since this write into {} ({})",
                        t.name, t.path
                    ),
                    "Write changes since this write".to_string(),
                ),
                How::UserCopy => (
                    "Builds the sources again, then s7daemon writes them into this project: \
                     verify found it equal to the original the project file keeps. It is \
                     copied into its sync folder first, and compared with the original after."
                        .to_string(),
                    format!(
                        "Write into {} ({}, your copy of the original)",
                        t.name, t.path
                    ),
                    format!("Write into {}", t.name),
                ),
            },
            None => (
                "Builds the sources again, then s7daemon writes them into a new copy of the \
                 original (the original stays as it is), compares the copy with it and keeps \
                 the copy's sync folder."
                    .to_string(),
                format!(
                    "Make the copy {} and write into it",
                    choice.copy.copy_to.display()
                ),
                "Write into STEP 7".to_string(),
            ),
        };
        (about, what, button, plan, toggle)
    }
}

/// Each failed block with the compiler's first message.
fn failed_lines(w: &Written, cx: &App) -> Vec<Div> {
    let line = |text: String| {
        div()
            .text_xs()
            .font_family("monospace")
            .text_color(cx.theme().muted_foreground)
            .child(text)
    };
    w.failed
        .iter()
        .map(|b| {
            let why = w
                .errors
                .iter()
                .find(|(e, _)| e == b)
                .map_or("no message read (see the log)", |(_, m)| m.as_str());
            line(format!("{b}: {why}"))
        })
        .collect()
}

/// After a daemon gone: the card back to its form, a new copy offered (the old one is taken).
fn again_button(_cx: &App) -> Button {
    Button::new("guide-write-again")
        .label("Write again into a new copy")
        .small()
        .on_click(|_, _, cx| {
            daemon::set_card(Card::Idle, cx);
            cx.refresh_windows();
        })
}

#[cfg(test)]
mod tests {
    use super::Workbench;
    use crate::sys::daemon::write::{Choice, How, NewCopy, There};
    use sclbench_link::Target;
    use std::path::PathBuf;

    fn choice(there: Option<There>) -> Choice {
        Choice {
            copy: NewCopy {
                copy_to: PathBuf::from(r"D:\S7\Plant_R"),
                name: "Plant_R".into(),
                original: Some(r"D:\S7\Plant".into()),
            },
            there,
            notes: Vec::new(),
        }
    }

    #[test]
    fn the_open_target_shows_its_full_path_and_a_new_copy_can_be_chosen() {
        let c = choice(Some(There {
            path: r"D:\S7\Other\Mine".into(),
            name: "Mine".into(),
            how: How::UserCopy,
        }));
        let (_, what, _, plan, toggle) = Workbench::write_target(&c, false);
        assert!(
            what.contains(r"D:\S7\Other\Mine"),
            "the target line shows the full path: {what}"
        );
        assert!(what.contains("Mine"), "{what}");
        assert_eq!(toggle.as_deref(), Some("Make a new copy instead"));
        assert_eq!(
            plan.target,
            Target::Path {
                path: r"D:\S7\Other\Mine".into()
            }
        );
        let (_, what, button, plan, toggle) = Workbench::write_target(&c, true);
        assert!(what.contains(r"D:\S7\Plant_R"), "{what}");
        assert_eq!(button, "Write into STEP 7");
        assert!(
            toggle
                .as_deref()
                .unwrap()
                .contains("Write into Mine instead")
        );
        assert_eq!(
            plan.target,
            Target::Copy {
                copy_to: r"D:\S7\Plant_R".into(),
                name: "Plant_R".into()
            }
        );
        let c = choice(Some(There {
            path: r"D:\S7\Plant_R".into(),
            name: "Plant_R".into(),
            how: How::Changes {
                base: r"D:\Work\b".into(),
            },
        }));
        let (_, what, button, plan, _) = Workbench::write_target(&c, false);
        assert!(
            what.contains(r"D:\S7\Plant_R") && button.contains("changes"),
            "{what}"
        );
        assert!(matches!(plan.target, Target::Path { .. }));
        let (_, what, _, plan, _) = Workbench::write_target(&c, true);
        assert!(what.contains("Make the copy"), "{what}");
        assert!(matches!(plan.target, Target::Copy { .. }));
    }
}
