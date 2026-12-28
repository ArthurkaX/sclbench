//! The guide's face of the window: the six steps on the left, the card of
//! the step chosen on the right (docs/DESIGN.md, "Guide (GUI)").

use super::docs::BrowseFor;
use crate::guide::JobKind;
use crate::guide::save::{self, PlcFiles};
use crate::guide::state::{self, Reconstruction};
use crate::guide::{ShellRequest, Shown, Standing, Step, StepId, first_open, io};
use crate::process::cli_binary;
use crate::summary::{Reading, group_reasons, original_kind};
use crate::sys::daemon;
use crate::sys::text::{file_name, plural};
use crate::tree::language_label;
use crate::workbench::guide_state::typed_path;
use crate::workbench::guide_state::{ManualSteps, VerifyReport, Way, manual_steps};
use crate::workbench::job::Ended;
use crate::workbench::widgets::field_text;
use crate::workbench::widgets::{bar, busy, field_row, heading, label_row, muted, section};
use crate::workbench::{BlockKey, View, Workbench};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use sclbench_cli::project::verify::accept;
use sclbench_cli::project::view::{Language, Status};
use std::path::PathBuf;

const STEPPER_WIDTH: f32 = 300.;
/// Rows of step 3's list at most: the tree of the Workbench has them all.
const LISTED: usize = 400;

impl Workbench {
    pub fn render_guide(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let steps = state::steps(&self.guide_facts(cx));
        let chosen = self.guide.selected.unwrap_or_else(|| first_open(&steps));
        // read again when another folder is typed: the files shown are
        // always those of the folder the field names
        let typed = self.build_dir(cx);
        let stale = match &self.guide.built {
            None => true,
            Some(Ok((dir, _))) => *dir != typed,
            Some(Err(_)) => false,
        };
        if chosen == StepId::Save && stale {
            self.read_build_dir(cx);
        }
        if chosen == StepId::Review {
            self.refresh_review_if_stale(cx);
        }
        if chosen == StepId::Symbols {
            self.open_symbols_preview(cx);
        }
        // step 5 reads the count too: an agent proposing while it is open
        // brings its rows and numbers up to date without leaving it
        let polled = match chosen {
            StepId::Names => self.guide.names.way == Way::Agent,
            StepId::Review => true,
            _ => false,
        };
        match polled {
            true => self.start_poll(cx),
            false => self.guide.names.stop_poll(),
        }
        let border = cx.theme().border;
        let stepper = v_flex()
            .w(px(STEPPER_WIDTH))
            .flex_none()
            .h_full()
            .p_3()
            .gap_1()
            .border_r_1()
            .border_color(border)
            .children(
                steps
                    .iter()
                    .enumerate()
                    .map(|(i, step)| self.step_row(i, step, step.id == chosen, cx)),
            );
        let step = steps.iter().find(|s| s.id == chosen).cloned();
        if chosen == StepId::Save {
            let sclb = self.project.path.display().to_string();
            let key = daemon::keep_state(cx)
                .and_then(|(_, card)| card.for_project(&sclb))
                .and_then(|card| card.scroll_key());
            if key != self.guide.keep_scroll_seen {
                self.guide.keep_scroll_seen = key.clone();
                self.guide.keep_scroll_pending = key.is_some();
            }
            if self.guide.keep_scroll_pending && key.is_some() {
                self.guide.keep_scroll_pending = false;
                self.guide.keep_anchor.scroll_to(window, cx);
                // the anchor's callback only moves the offset; notify right after it so the
                // next frame is drawn at the new offset
                let view = cx.entity_id();
                window.on_next_frame(move |_, cx| cx.notify(view));
            }
        }
        h_flex().flex_1().min_h_0().child(stepper).child(
            div()
                .id("guide-card")
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_y_scroll()
                .track_scroll(&self.guide.guide_scroll)
                .p_4()
                .pb_8()
                .child(
                    v_flex()
                        .gap_3()
                        .max_w(px(920.))
                        .pb_8()
                        .when_some(step, |card, step| card.child(self.card(&step, cx))),
                ),
        )
    }

    fn step_row(
        &self,
        i: usize,
        step: &Step,
        chosen: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let (word, color) = match step.standing {
            Standing::Done => ("done", theme.success),
            Standing::NeedsYou => ("needs you", theme.warning),
            Standing::Running => ("running", theme.primary),
            Standing::Blocked => ("blocked", theme.muted_foreground),
        };
        let id = step.id;
        div()
            .id(("guide-step", i))
            .p_2()
            .rounded_md()
            .cursor_pointer()
            .when(chosen, |row| row.bg(theme.accent))
            .hover(|row| row.bg(theme.accent))
            .on_click(cx.listener(move |this, _, window, cx| this.choose_step(id, window, cx)))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_none()
                            .w(px(22.))
                            .h(px(22.))
                            .rounded_full()
                            .border_2()
                            .border_color(color)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .child(format!("{}", i + 1)),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(step.id.title()))
                    .child(div().flex_none().text_xs().text_color(color).child(word)),
            )
            .child(
                div()
                    .pl(px(30.))
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(step.detail.clone()),
            )
    }
}

impl Workbench {
    pub(super) fn card(&self, step: &Step, cx: &mut Context<Self>) -> AnyElement {
        let number = StepId::ALL.iter().position(|s| *s == step.id).unwrap_or(0) + 1;
        let head = v_flex()
            .gap_1()
            .child(heading(format!("{number}. {}", step.id.title()), cx))
            .child(muted(step.detail.clone(), cx));
        let body = match step.id {
            StepId::Project => self.project_card(cx),
            StepId::Symbols => self.symbols_card(cx),
            StepId::Reconstruction => self.reconstruction_card(cx),
            StepId::Names => self.names_card(cx),
            StepId::Review => self.review_card(cx),
            StepId::Save => self.save_card(cx),
        };
        let danger = cx.theme().danger;
        v_flex()
            .gap_3()
            .child(head)
            .when_some(self.guide.message.clone(), |card, message| {
                card.child(div().text_sm().text_color(danger).child(message))
            })
            .child(body)
            .into_any_element()
    }

    fn project_card(&self, cx: &mut Context<Self>) -> Div {
        let store = self.project.path.clone();
        let mut file =
            section("Project file", cx).child(label_row("File", store.display().to_string()));
        if let Reading::Ready(report) = &self.summary.reading {
            for original in &report.originals {
                file = file.child(label_row(
                    original_kind(original.kind),
                    format!(
                        "{} ({} files, {:.1} MB, kept {})",
                        original.imported_from,
                        original.files,
                        original.bytes as f64 / 1e6,
                        crate::sys::text::at_text(&original.imported_at)
                    ),
                ));
            }
        }
        let mut programs = section("Stations, CPUs and programs", cx);
        for program in &self.tree.read(cx).info().programs {
            let place = match &program.placement {
                Some((station, cpu)) => format!("{station} / {cpu}"),
                None => "no station".to_owned(),
            };
            let blocks = format!("{place}, {}", plural(program.blocks.len(), "block"));
            programs = programs.child(label_row(&program.name, blocks));
        }
        let create = !self.project.keeps_names();
        v_flex()
            .gap_3()
            .children(self.manager_lines(cx))
            .child(file)
            .child(programs)
            .child(muted(
                "The original STEP 7 project is never changed: it is kept whole in the project \
                 file, and names are a layer over it that can be taken back.",
                cx,
            ))
            .child(
                h_flex()
                    .gap_2()
                    .when(create, |row| {
                        row.child(
                            Button::new("guide-create")
                                .label("Create project file")
                                .primary()
                                .small()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.emit(ShellRequest::Open(this.project.path.clone()))
                                })),
                        )
                    })
                    .child(
                        Button::new("guide-switch")
                            .label("Open another project...")
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| this.switch_project(cx))),
                    ),
            )
            .children(self.offline_section(cx))
    }

    fn symbols_card(&self, cx: &mut Context<Self>) -> Div {
        let mut found = section("Found in the project", cx);
        if let Reading::Ready(report) = &self.summary.reading {
            found = found.child(label_row("Symbol table", report.symbol_table.line()));
            for (program, s) in &report.io {
                found = found.child(label_row(
                    &format!("IO list ({program})"),
                    format!(
                        "{} lists, {} entries: {} accepted, {} proposed",
                        s.lists, s.entries, s.accepted, s.proposed
                    ),
                ));
            }
        }
        let border = cx.theme().border;
        let preview = (!self.project.programs.is_empty()).then(|| {
            div()
                .h(px(300.))
                .border_1()
                .border_color(border)
                .rounded_md()
                .overflow_hidden()
                .child(self.symbols.clone())
        });
        v_flex()
            .gap_3()
            .child(muted(
                "Optional. The tags and descriptions of an IO list are proposed as names and \
                 comments of the symbols at their addresses; nothing is taken until you \
                 review it (step 5).",
                cx,
            ))
            .child(found)
            .children(preview)
            .child(self.template_form(cx))
            .child(self.io_form(cx))
            .child(self.docs_form(cx))
    }

    fn io_form(&self, cx: &mut Context<Self>) -> Div {
        let running = self.guide.job.as_ref().map(|j| j.kind);
        let typed = typed_path(&self.guide.io_file, cx);
        let refusal = typed.as_deref().and_then(io::refusal);
        let warning = cx.theme().warning;
        let mut form = section("Read an IO list", cx)
            .child(muted(
                ".csv, .tsv or .txt with a header row (address, name, comment), or a STEP 7 \
                 symbol table export (.sdf). An Excel file: Save As CSV in Excel first.",
                cx,
            ))
            .child(field_row(
                &self.guide.io_file,
                [
                    Button::new("guide-io-browse")
                        .label("Browse...")
                        .small()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.browse_into(BrowseFor::IoFile, window, cx)
                        })),
                    Button::new("guide-io-run")
                        .label("Read IO list")
                        .primary()
                        .small()
                        .disabled(running.is_some() || typed.is_none() || refusal.is_some())
                        .on_click(cx.listener(|this, _, window, cx| this.read_io(window, cx))),
                ],
            ))
            .when_some(
                refusal.filter(|_| typed.as_ref().is_some_and(|p| p.extension().is_some())),
                |form, why| form.child(div().text_sm().text_color(warning).child(why)),
            );
        if let Some(program) = self.io_program_name(cx) {
            form = form.child(muted(format!("into program {program}"), cx));
        }
        form = form.children(self.running_row(JobKind::Io, cx));
        match self.guide.ended_of(JobKind::Io) {
            Some(end) if end.ok => form.child(self.io_outcome(end, cx)),
            Some(end) => form.child(self.failure(end, cx)),
            None => form,
        }
    }

    fn io_outcome(&self, end: &Ended, cx: &mut Context<Self>) -> Div {
        let outcome = io::outcome(&end.output);
        let mut out = v_flex().gap_1().text_sm();
        if let Some(summary) = outcome.summary {
            out = out.child(div().child(summary));
        }
        for (words, n) in outcome.counts {
            out = out.child(label_row(&n.to_string(), words));
        }
        if !outcome.problems.is_empty() {
            out = out.child(muted("Rows to look at:", cx)).child(
                v_flex()
                    .font_family("monospace")
                    .text_xs()
                    .children(outcome.problems.into_iter().map(|p| div().child(p))),
            );
        }
        if outcome.more_problems > 0 {
            out = out.child(muted(format!("and {} more", outcome.more_problems), cx));
        }
        out
    }

    fn reconstruction_card(&self, cx: &mut Context<Self>) -> Div {
        let r = self.reconstruction();
        let theme = cx.theme();
        let (ok, warn, gray) = (theme.success, theme.warning, theme.muted_foreground);
        let total = r.done + r.kept + r.not_yet + r.waiting;
        let reasons = group_reasons(self.statuses.iter().flatten().filter_map(|s| match s {
            Some(Status::Unsupported(reason)) => Some(reason.as_str()),
            _ => None,
        }));
        let mut counts = section("Blocks with code (FCs and FBs)", cx)
            .child(bar(
                [(r.done, ok), (r.kept, gray), (r.not_yet, warn)],
                total,
            ))
            .child(label_row(&r.done.to_string(), "reconstructed as SCL"))
            .child(label_row(
                &r.kept.to_string(),
                "STL, LAD or FBD: kept as they are",
            ))
            .child(label_row(
                &r.not_yet.to_string(),
                "SCL not reconstructed yet: kept as they are",
            ));
        if r.waiting > 0 {
            // each block lifted draws the card again: the bar shows the blocks done
            let share = (total - r.waiting) as f32 * 100.0 / total.max(1) as f32;
            counts = counts.child(busy(
                "lift-busy",
                format!(
                    "{} still being reconstructed · {} of {total} done",
                    plural(r.waiting, "block"),
                    total - r.waiting
                ),
                Some(share),
                cx,
            ));
        }
        let mut why = section("Why blocks are not reconstructed yet", cx);
        for (reason, n) in reasons.iter().take(8) {
            why = why.child(label_row(&format!("{n} \u{00d7}"), reason.clone()));
        }
        v_flex()
            .gap_3()
            .child(muted(
                "Runs by itself when the project opens. A block kept as it is goes into STEP 7 \
                 unchanged, so the project stays complete.",
                cx,
            ))
            .child(counts)
            .when(!reasons.is_empty(), |card| card.child(why))
            .child(self.block_list(r, cx))
    }

    fn block_list(&self, r: Reconstruction, cx: &mut Context<Self>) -> Div {
        let shown = self.guide.shown;
        let tab = |id: &'static str, label: String, which: Shown, cx: &mut Context<Self>| {
            Button::new(id)
                .label(label)
                .ghost()
                .small()
                .selected(shown == which)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.guide.shown = which;
                    cx.notify();
                }))
        };
        let wanted = |status: Option<&Status>| {
            matches!(
                (shown, status),
                (Shown::NotYet, Some(Status::Unsupported(_)))
                    | (Shown::Scl, Some(Status::Lifted(_)))
                    | (Shown::Kept, Some(Status::Native))
            )
        };
        let info = self.tree.read(cx).info();
        let rows: Vec<_> = info
            .programs
            .iter()
            .flat_map(|p| p.blocks.iter())
            .filter(|b| wanted(self.status(b.key)))
            .map(|b| (b.key, b.name.clone(), b.symbol.clone(), b.language))
            .collect();
        let more = rows.len().saturating_sub(LISTED);
        let list = self.block_rows(rows, cx);
        section("Blocks", cx)
            .child(
                h_flex()
                    .gap_1()
                    .child(tab(
                        "guide-shown-notyet",
                        format!("Not yet ({})", r.not_yet),
                        Shown::NotYet,
                        cx,
                    ))
                    .child(tab(
                        "guide-shown-scl",
                        format!("As SCL ({})", r.done),
                        Shown::Scl,
                        cx,
                    ))
                    .child(tab(
                        "guide-shown-kept",
                        format!("STL, LAD, FBD ({})", r.kept),
                        Shown::Kept,
                        cx,
                    )),
            )
            .child(muted(Self::list_hint(shown), cx))
            .child(
                div()
                    .id("guide-blocks")
                    .max_h(px(360.))
                    .overflow_y_scroll()
                    .child(v_flex().children(list)),
            )
            .when(more > 0, |s| {
                s.child(muted(
                    format!("and {more} more: the Workbench's tree lists them all"),
                    cx,
                ))
            })
    }

    /// The hint under step 3's block list, fitting the blocks the chosen tab shows.
    fn list_hint(shown: Shown) -> &'static str {
        match shown {
            Shown::Kept => {
                "A click opens the block in its own language; STL, LAD and FBD blocks are kept as they are."
            }
            Shown::NotYet => {
                "A click opens the block with its STL and, side by side, why it is not SCL yet."
            }
            Shown::Scl => "A click opens the block with its STL and SCL side by side.",
        }
    }

    /// The reason column of step 3's block list.
    fn block_reason(status: Option<&Status>) -> String {
        match status {
            Some(Status::Unsupported(reason)) => reason.clone(),
            Some(Status::Native) => "kept as it is: not SCL".into(),
            _ => String::new(),
        }
    }

    /// The first `LISTED` of `rows` (key, name, symbol, language), each with its
    /// language and reason, opening its block.
    fn block_rows(
        &self,
        rows: Vec<(BlockKey, String, Option<String>, Language)>,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let theme = cx.theme().clone();
        let list =
            rows.into_iter()
                .take(LISTED)
                .enumerate()
                .map(|(i, (key, name, symbol, language))| {
                    let reason = Self::block_reason(self.status(key));
                    h_flex()
                        .id(("guide-block", i))
                        .px_2()
                        .gap_3()
                        .text_sm()
                        .cursor_pointer()
                        .hover(|row| row.bg(theme.accent))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_side_by_side(key, window, cx)
                        }))
                        .child(div().w(px(70.)).flex_none().child(name))
                        .child(div().w(px(50.)).flex_none().child(language_label(language)))
                        .child(
                            div()
                                .w(px(180.))
                                .flex_none()
                                .truncate()
                                .child(symbol.unwrap_or_default()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(theme.muted_foreground)
                                .child(reason),
                        )
                });
        list.collect()
    }
}

impl Workbench {
    fn save_card(&self, cx: &mut Context<Self>) -> Div {
        v_flex()
            .gap_3()
            .child(muted(
                "Writes what your own STEP 7 needs: the new symbol table (Symbols.sdf, to import \
                 over the old one), the sources to compile (SCL, DB and UDT sources) and \
                 order.txt, the order to compile them in. No VM and no connection to STEP 7 is \
                 needed.",
                cx,
            ))
            .child(self.build_form(cx))
            // the write above the build's files: they appear as it starts, and would push its
            // progress out of sight
            .child(self.write_card(cx))
            .children(self.built_files(cx))
            .child(self.report_form(cx))
            .child(self.advanced(cx))
    }

    /// The build writes accepted names only: proposals still waiting would
    /// otherwise be missed without a word.
    fn waiting_note(&self, cx: &mut Context<Self>) -> Option<Div> {
        let waiting = self.guide_facts(cx).names.map_or(0, |n| n.proposed);
        (waiting > 0).then(|| {
            muted(
                format!(
                    "Only accepted names are written: {} still wait (step 5).",
                    plural(waiting, "proposal")
                ),
                cx,
            )
        })
    }

    fn build_form(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.guide.job.is_some();
        let waiting = self.reconstruction().waiting > 0;
        let dir = self.build_dir(cx);
        let mut form = section("Sources for STEP 7", cx)
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.guide.build_dir).small()),
                    )
                    .child(
                        Button::new("guide-build-browse")
                            .label("Browse...")
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.browse_into(BrowseFor::BuildDir, window, cx)
                            })),
                    )
                    .child(
                        Button::new("guide-build")
                            .label("Write sources")
                            .primary()
                            .small()
                            .disabled(busy || waiting || !self.project.keeps_names())
                            .on_click(cx.listener(|this, _, window, cx| {
                                let dir = this.build_dir(cx);
                                let args = save::build_args(&this.project.path, &dir);
                                this.start_job(JobKind::Build, args, window, cx);
                                // by hand: the steps in SIMATIC Manager are what is left to do
                                this.guide.built_for_write = false;
                            })),
                    ),
            )
            .child(muted(format!("into {}", dir.display()), cx))
            .children(self.waiting_note(cx))
            .children(self.running_row(JobKind::Build, cx));
        if let Some(end) = self.guide.ended_of(JobKind::Build).filter(|e| !e.ok) {
            form = form.child(self.failure(end, cx));
        }
        form
    }

    fn built_files(&self, cx: &mut Context<Self>) -> Option<Div> {
        let built = self.guide.built.as_ref()?;
        let (dir, plcs) = match built {
            Ok((dir, plcs)) if !plcs.is_empty() => (dir.clone(), plcs),
            Ok(_) => return None,
            Err(error) => {
                return Some(
                    div()
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(error.clone()),
                );
            }
        };
        // files a build left earlier in a folder this project file never
        // built into are not "written" by it
        let title = match self.built_here(cx)
            || self.guide.ended_of(JobKind::Build).is_some_and(|e| e.ok)
        {
            true => "Written",
            false => "Already there",
        };
        let mut out = section(title, cx)
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .child(dir.display().to_string()),
                    )
                    .child(self.open_button("guide-open-build", "Open folder", dir.clone(), cx)),
            )
            .children(self.open_note(&["guide-open-build"], cx));
        let manual = manual_steps(self.guide.built_for_write, self.guide.manual_shown);
        for plc in plcs {
            out = out.child(Self::plc_files(plc, manual));
        }
        if manual != ManualSteps::Shown {
            let opened = manual == ManualSteps::Unfolded;
            out = out.child(
                h_flex().pt_1().child(
                    Button::new("guide-manual-steps")
                        .label(match opened {
                            true => "Hide the steps by hand",
                            false => "Do it by hand in SIMATIC Manager",
                        })
                        .small()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.guide.manual_shown = !this.guide.manual_shown;
                            cx.notify();
                        })),
                ),
            );
        }
        out = out.child(self.check_compiled_form(cx));
        Some(out)
    }

    /// Runs `sclbench verify ORIG NEW --json --record ORIG` on a background thread.
    fn check_compiled_project(&mut self, cx: &mut Context<Self>) {
        let new_dir = field_text(&self.guide.verify_project, cx);
        let new_dir = new_dir.trim();
        if new_dir.is_empty() || self.guide.verify_running {
            return;
        }
        let folder = field_text(&self.guide.verify_folder, cx);
        let new_folder = field_text(&self.guide.verify_new_folder, cx);
        let orig = self.project.path.clone();
        let is_store = self.project.keeps_names();
        let record = is_store.then(|| orig.clone());
        let checked = PathBuf::from(new_dir);
        let args = crate::workbench::guide_state::verify_args(
            &orig,
            &checked,
            Some(&folder),
            Some(&new_folder),
            record.as_deref(),
        );
        let project = orig.clone();
        self.guide.verify_running = true;
        self.guide.verify_result = None;
        cx.notify();

        let task = cx.spawn(async move |this, cx| {
            let (result, checked_copy) = cx
                .background_executor()
                .spawn(async move {
                    let result = match std::process::Command::new(cli_binary())
                        .args(&args)
                        .output()
                    {
                        Ok(out) => {
                            let stdout = String::from_utf8_lossy(&out.stdout);
                            match crate::workbench::guide_state::VerifyReport::parse(&stdout) {
                                Ok(report) => Ok(report),
                                Err(parse_err) => {
                                    let stderr = String::from_utf8_lossy(&out.stderr);
                                    let msg = stderr.trim();
                                    if msg.is_empty() {
                                        Err(parse_err)
                                    } else {
                                        Err(msg.to_owned())
                                    }
                                }
                            }
                        }
                        Err(error) => Err(error.to_string()),
                    };
                    let checked_copy = is_store
                        && result.is_ok()
                        && accept::is_written_copy(&project, &checked).unwrap_or(false);
                    (result, checked_copy)
                })
                .await;
            this.update(cx, |this, cx| {
                this.guide.verify_running = false;
                let missing = match (&result, checked_copy) {
                    (Ok(report), true) => report.missing_blocks.clone(),
                    _ => Vec::new(),
                };
                this.guide.verify_result = Some(result);
                this.refresh_tree(cx);
                if checked_copy {
                    this.close_missing_views(&missing, cx);
                    this.read_summary(cx);
                }
                cx.notify();
            })
            .ok();
        });
        self.guide.verify_task = Some(task);
    }

    fn check_compiled_form(&self, cx: &mut Context<Self>) -> Div {
        let running = self.guide.verify_running;
        let has_path = !field_text(&self.guide.verify_project, cx).trim().is_empty();
        let mut form = self.check_compiled_inputs(running, has_path, cx);
        if running {
            form = form.child(muted("Checking...", cx));
        }
        form.children(self.check_compiled_result(&self.guide.verify_result, cx))
    }

    fn check_compiled_inputs(&self, running: bool, has_path: bool, cx: &mut Context<Self>) -> Div {
        v_flex()
            .gap_2()
            .pt_2()
            .child(div().text_sm().child("Check the compiled project"))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.guide.verify_project).small()),
                    )
                    .child(
                        Button::new("guide-verify-browse")
                            .label("Browse...")
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.browse_into(BrowseFor::VerifyProject, window, cx)
                            })),
                    )
                    .child(
                        Button::new("guide-verify-run")
                            .label("Check")
                            .primary()
                            .small()
                            .disabled(running || !has_path)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.check_compiled_project(cx);
                            })),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.guide.verify_folder).small()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.guide.verify_new_folder).small()),
                    ),
            )
    }

    fn check_compiled_result(
        &self,
        result: &Option<Result<VerifyReport, String>>,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let Some(result) = result else {
            return Vec::new();
        };
        match result {
            Ok(r) => {
                let mut children = Vec::new();
                let mut summary = format!(
                    "code: {}/{} equal · data: {}/{} equal",
                    r.code_equal, r.code_total, r.data_equal, r.data_total
                );
                if r.missing > 0 {
                    summary.push_str(&format!(" · {} missing", r.missing));
                }
                if r.extra > 0 {
                    summary.push_str(&format!(" · {} extra", r.extra));
                }
                let color = if r.passes {
                    cx.theme().foreground
                } else {
                    cx.theme().warning
                };
                children.push(div().text_sm().text_color(color).child(summary));
                if !r.differ.is_empty() {
                    children.push(
                        div()
                            .text_sm()
                            .text_color(cx.theme().warning)
                            .child(format!("differ: {}", r.differ.join(", "))),
                    );
                }
                if !r.missing_blocks.is_empty() {
                    children.push(
                        div()
                            .text_sm()
                            .text_color(cx.theme().warning)
                            .child(format!("missing: {}", r.missing_blocks.join(", "))),
                    );
                }
                if !r.extra_blocks.is_empty() {
                    children.push(
                        div()
                            .text_sm()
                            .text_color(cx.theme().warning)
                            .child(format!("extra: {}", r.extra_blocks.join(", "))),
                    );
                }
                let mut stamps_line = format!("stamps: {}", plural(r.stamp_conflicts, "conflict"));
                if !r.stamps_open.is_empty() {
                    stamps_line
                        .push_str(&format!(" · open and save: {}", r.stamps_open.join(", ")));
                }
                children.push(muted(stamps_line, cx));
                children
            }
            Err(err) => vec![
                div()
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .child(err.clone()),
            ],
        }
    }

    fn plc_files(plc: &PlcFiles, manual: ManualSteps) -> Div {
        let name = file_name(&plc.dir);
        let o = &plc.order;
        let symbols = match plc.symbols {
            true => "Symbols.sdf, the new symbol table",
            false => "none written",
        };
        let steps = save::steps(plc).into_iter().enumerate().map(|(i, step)| {
            h_flex()
                .gap_2()
                .text_sm()
                .child(div().w(px(18.)).flex_none().child(format!("{}.", i + 1)))
                .child(div().flex_1().min_w_0().child(step))
        });
        v_flex()
            .gap_1()
            .pt_2()
            .child(div().text_sm().child(format!("Folder {name}")))
            .child(label_row("Symbols", symbols))
            .child(label_row(
                "Sources",
                format!(
                    "{} SCL (FCs and FBs), {} DB and UDT sources",
                    plc.scl, plc.awl
                ),
            ))
            .child(label_row(
                "order.txt",
                format!(
                    "{} to compile, {} copy, {} generate, {} library",
                    o.compile, o.copy, o.generate, o.library
                ),
            ))
            .when(manual != ManualSteps::Folded, |col| {
                col.child(div().pt_1().text_sm().child("In SIMATIC Manager:"))
                    .children(steps)
            })
    }

    fn report_form(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.guide.job.is_some();
        let file = typed_path(&self.guide.report_file, cx)
            .unwrap_or_else(|| save::report_file(&self.project.path));
        let mut form = section("HTML report", cx)
            .child(muted(
                "One self-contained file to show colleagues: the summary, every block with \
                 its STL and SCL, the names.",
                cx,
            ))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.guide.report_file).small()),
                    )
                    .child(
                        Button::new("guide-report")
                            .label("Save HTML report")
                            .small()
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let file = typed_path(&this.guide.report_file, cx)
                                    .unwrap_or_else(|| save::report_file(&this.project.path));
                                let args = save::report_args(&this.project.path, &file);
                                this.start_job(JobKind::Report, args, window, cx);
                            })),
                    ),
            )
            .child(muted(format!("to {}", file.display()), cx))
            .children(self.running_row(JobKind::Report, cx));
        match self.guide.ended_of(JobKind::Report) {
            Some(end) if end.ok => {
                let folder = file.parent().map(PathBuf::from).unwrap_or_default();
                form = form
                    .child(
                        h_flex()
                            .gap_2()
                            .text_sm()
                            .child(format!("written: {}", file.display()))
                            .child(self.open_button(
                                "guide-open-report",
                                "Open report",
                                file.clone(),
                                cx,
                            ))
                            .child(self.open_button(
                                "guide-open-report-dir",
                                "Open folder",
                                folder,
                                cx,
                            )),
                    )
                    .children(self.open_note(&["guide-open-report", "guide-open-report-dir"], cx));
            }
            Some(end) => form = form.child(self.failure(end, cx)),
            None => {}
        }
        form
    }

    fn advanced(&self, cx: &mut Context<Self>) -> Div {
        let open = self.guide.advanced;
        v_flex()
            .gap_1()
            .child(
                h_flex().child(
                    Button::new("guide-advanced")
                        .label(match open {
                            true => "Advanced: verify in a VM \u{25be}",
                            false => "Advanced: verify in a VM \u{25b8}",
                        })
                        .ghost()
                        .small()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.guide.advanced = !this.guide.advanced;
                            cx.notify();
                        })),
                ),
            )
            .when(open, |col| {
                col.child(muted(
                    "With a STEP 7 virtual machine set up: import the sources into a copy of \
                     the project, compare every block with the original and run both in PLCSIM.",
                    cx,
                ))
                .child(
                    h_flex().child(
                        Button::new("guide-chain")
                            .label("Open the VM verification")
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_in_workbench(View::Pipeline, window, cx)
                            })),
                    ),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::Workbench;
    use crate::guide::Shown;
    use crate::tree::language_label;
    use sclbench_cli::project::view::{Language, Status};

    #[test]
    fn kept_blocks_have_a_reason_and_a_fitting_hint() {
        assert_eq!(
            Workbench::block_reason(Some(&Status::Native)),
            "kept as it is: not SCL"
        );
        assert_eq!(
            Workbench::block_reason(Some(&Status::Unsupported("no code".into()))),
            "no code"
        );
        assert!(!Workbench::list_hint(Shown::Kept).contains("STL and SCL"));
        assert!(Workbench::list_hint(Shown::Scl).contains("STL and SCL"));
        assert!(!Workbench::list_hint(Shown::NotYet).contains("STL and SCL"));
        assert_eq!(language_label(Language::Stl), "STL");
        assert_eq!(language_label(Language::Lad), "LAD");
        assert_eq!(language_label(Language::Fbd), "FBD");
    }
}
