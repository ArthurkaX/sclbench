//! Step 2, "Evidence": everything known of the plant besides the code, by
//! kind. Each section lists the files kept with what they gave, says what is
//! missing, and takes one more file; the step is optional as a whole.

use super::docs::BrowseFor;
use crate::guide::evidence;
use crate::guide::{JobKind, docs, io};
use crate::process::cli_binary;
use crate::summary::Reading;
use crate::workbench::Workbench;
use crate::workbench::guide_state::{ListKind, Step2Row, typed_path};
use crate::workbench::job::Ended;
use crate::workbench::widgets::{field_row, kept_rows, label_row, muted, section, set};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::InputEvent,
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};

impl Workbench {
    /// Gives step 2's fields their Enter, fills the table's default place and reads the
    /// documents kept.
    pub(in crate::workbench) fn init_docs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let place = docs::default_template(&self.project.path);
        set(
            &self.guide.template_out,
            &place.display().to_string(),
            window,
            cx,
        );
        // a row of step 2 sets the field of its card: the whole row is the
        // field, so a click beside the box types into it too
        let rows = [
            (&self.guide.template_out, Step2Row::Template),
            (&self.guide.io_file, Step2Row::List(ListKind::Io)),
            (&self.guide.symbols_file, Step2Row::List(ListKind::Symbols)),
            (&self.guide.panel_file, Step2Row::Panel),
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

    /// Enter in one of step 2's fields runs what its button runs.
    fn run_step2_row(&mut self, row: Step2Row, window: &mut Window, cx: &mut Context<Self>) {
        match row {
            Step2Row::Template => self.ask_or_write_template(window, cx),
            Step2Row::List(kind) => self.read_list(kind, window, cx),
            Step2Row::Panel => self.add_panel(window, cx),
            Step2Row::Docs => self.keep_docs(window, cx),
        }
    }

    /// Reads the evidence in the background when the project file changed
    /// since it was read; one reading at a time.
    pub(super) fn refresh_evidence(&mut self, cx: &mut Context<Self>) {
        let card = &mut self.guide.evidence;
        if !self.project.keeps_names() || card.task.is_some() || card.read_at == Some(card.changes)
        {
            return;
        }
        card.read_at = Some(card.changes);
        let store = self.project.path.clone();
        card.task = Some(cx.spawn(async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async move { evidence::read(&cli_binary(), &store) })
                .await;
            this.update(cx, |this, cx| {
                this.guide.evidence.last = Some(read);
                this.guide.evidence.task = None;
                cx.notify();
            })
            .ok();
        }));
    }

    pub(super) fn evidence_card(&self, cx: &mut Context<Self>) -> Div {
        let danger = cx.theme().danger;
        let reading = self.guide.evidence.task.is_some();
        let shown = self.guide.evidence.shown();
        let names_from = kept_rows(shown.map_or(&[], |e| &e.names_from));
        v_flex()
            .gap_3()
            .child(muted(
                "Optional: give what you have, skip what you have not. Names found here are \
                 proposals; nothing is taken until you review it (step 5).",
                cx,
            ))
            .when(reading, |card| {
                card.child(muted("reading what the kept files give ...", cx))
            })
            .when_some(
                self.guide
                    .evidence
                    .last
                    .as_ref()
                    .and_then(|r| r.as_ref().err()),
                |card, why| card.child(div().text_sm().text_color(danger).child(why.clone())),
            )
            .children(self.conflicts_section(cx))
            .children(self.offline_section(names_from, cx))
            .child(self.panels_section(cx))
            .child(self.io_section(cx))
            .child(self.symbols_section(cx))
            .child(self.docs_form(cx))
    }

    fn conflicts_section(&self, cx: &mut Context<Self>) -> Option<Div> {
        let e = self.guide.evidence.shown()?;
        if e.conflicts.is_empty() {
            return None;
        }
        let more = match e.more_conflicts {
            0 => None,
            n => Some(muted(format!("and {n} more"), cx)),
        };
        Some(
            section("Sources that disagree", cx)
                .child(muted(
                    "Two sources give one address different names. None is picked for you: \
                     check the plant, then decide in step 5.",
                    cx,
                ))
                .children(e.conflicts.iter().map(|c| div().text_sm().child(c.clone())))
                .children(more),
        )
    }

    fn panels_section(&self, cx: &mut Context<Self>) -> Div {
        let running = self.guide.job.is_some();
        let typed = typed_path(&self.guide.panel_file, cx);
        let mut form = v_flex()
            .gap_1()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_color(cx.theme().primary)
                            .child("Panels"),
                    )
                    .child(
                        Button::new("compare-panels")
                            .label("Compare panels…")
                            .small()
                            .disabled(running)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_panel_diff(window, cx)
                            })),
                    ),
            )
            .child(muted(
                "The backup of a WinCC flexible panel (.psb, .fwx) or its project (.hmi): its tags \
                 name DB members and signals. Kept whole. Panel users and passwords are never shown.",
                cx,
            ));
        if let Some(e) = self.guide.evidence.shown() {
            let m = e.missing;
            form = form.when(m.db_members > 0, |form| {
                form.child(muted(
                    format!(
                        "{} of {} DB members have neither a name nor a comment.",
                        m.db_members_bare, m.db_members
                    ),
                    cx,
                ))
            });
            for (at, panel) in e.panels.iter().enumerate() {
                let name = panel.kept.name.clone();
                let propose = panel.can_propose.then(|| {
                    h_flex().child(
                        Button::new(("guide-panel-names", at))
                            .label("Propose names from it")
                            .small()
                            .disabled(running)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let args = evidence::propose_args(&this.project.path, &name);
                                this.start_job(JobKind::PanelNames, args, window, cx);
                            })),
                    )
                });
                form = form
                    .child(label_row(&panel.kept.name, panel.kept.gave.clone()))
                    .children(propose);
            }
        }
        form = form.child(field_row(
            &self.guide.panel_file,
            [
                Button::new("guide-panel-browse")
                    .label("Browse...")
                    .small()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.browse_into(BrowseFor::Panel, window, cx)
                    })),
                Button::new("guide-panel-run")
                    .label("Add panel")
                    .primary()
                    .small()
                    .disabled(running || typed.is_none())
                    .on_click(cx.listener(|this, _, window, cx| this.add_panel(window, cx))),
            ],
        ));
        for kind in [JobKind::Panel, JobKind::PanelNames] {
            form = form.children(self.running_row(kind, cx));
            form = form.children(
                self.guide
                    .ended_of(kind)
                    .map(|end| self.panel_outcome(end, cx)),
            );
        }
        form
    }

    fn panel_outcome(&self, end: &Ended, cx: &mut Context<Self>) -> Div {
        let (ok, warning) = (cx.theme().success, cx.theme().warning);
        let line = |color, text: String| div().text_sm().text_color(color).child(text);
        match end.kind {
            JobKind::Panel if end.ok => line(ok, "Panel kept.".to_owned()),
            JobKind::PanelNames if end.ok => line(
                ok,
                evidence::proposed_line(&end.output).unwrap_or_else(|| end.last_lines(1)),
            ),
            _ => match evidence::name_taken(&end.output) {
                Some(why) => line(warning, why.to_owned()),
                None => self.failure(end, cx),
            },
        }
    }

    /// Keeps the panel typed into step 2 (`hmi add`).
    pub(in crate::workbench) fn add_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = typed_path(&self.guide.panel_file, cx) else {
            return;
        };
        self.guide.template_confirm = None;
        let args = evidence::add_args(&self.project.path, &file);
        self.start_job(JobKind::Panel, args, window, cx);
    }

    fn io_section(&self, cx: &mut Context<Self>) -> Div {
        let mut form = section("IO list", cx);
        if let Some(e) = self.guide.evidence.shown() {
            let m = e.missing;
            form = form
                .child(muted(
                    format!(
                        "{} of {} input and output addresses the code uses are described.",
                        m.io_described, m.io_used
                    ),
                    cx,
                ))
                .children(kept_rows(&e.io_lists));
        }
        form.child(self.template_form(cx))
            .child(self.list_form(ListKind::Io, cx))
    }

    fn symbols_section(&self, cx: &mut Context<Self>) -> Div {
        let mut form = section("Symbols", cx);
        if let Reading::Ready(report) = &self.summary.reading {
            form = form.child(label_row("In the project", report.symbol_table.line()));
        }
        if let Some(e) = self.guide.evidence.shown() {
            form = form.children(kept_rows(&e.symbol_tables));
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
        form.children(preview)
            .child(self.list_form(ListKind::Symbols, cx))
    }

    /// The field that reads a list: both kinds go through `io import`.
    fn list_form(&self, kind: ListKind, cx: &mut Context<Self>) -> Div {
        let running = self.guide.job.is_some();
        let words = kind.words();
        let field = match kind {
            ListKind::Io => &self.guide.io_file,
            ListKind::Symbols => &self.guide.symbols_file,
        };
        let typed = typed_path(field, cx);
        let refusal = typed.as_deref().and_then(io::refusal);
        let warning = cx.theme().warning;
        let mut form =
            v_flex()
                .gap_1()
                .child(muted(words.what, cx))
                .child(field_row(
                    field,
                    [
                        Button::new(words.browse)
                            .label("Browse...")
                            .small()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.browse_into(kind.browse(), window, cx)
                            })),
                        Button::new(words.run)
                            .label(words.button)
                            .primary()
                            .small()
                            .disabled(running || typed.is_none() || refusal.is_some())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.read_list(kind, window, cx)
                            })),
                    ],
                ))
                .when_some(
                    refusal.filter(|_| typed.as_ref().is_some_and(|p| p.extension().is_some())),
                    |form, why| form.child(div().text_sm().text_color(warning).child(why)),
                );
        if let Some(program) = self.io_program_name(cx) {
            form = form.child(muted(format!("into program {program}"), cx));
        }
        form = form.children(self.running_row(kind.job(), cx));
        match self.guide.ended_of(kind.job()) {
            Some(end) if end.ok => form.child(self.io_outcome(end, cx)),
            Some(end) => form.child(self.failure(end, cx)),
            None => form,
        }
    }

    /// Reads the list typed into its field (`io import`).
    pub(in crate::workbench) fn read_list(
        &mut self,
        kind: ListKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let field = match kind {
            ListKind::Io => &self.guide.io_file,
            ListKind::Symbols => &self.guide.symbols_file,
        };
        let Some(file) = typed_path(field, cx) else {
            return;
        };
        // the table's question was about the card left behind
        self.guide.template_confirm = None;
        let folder = self.io_program_name(cx);
        let args = io::args(&self.project.path, &file, folder.as_deref());
        self.start_job(kind.job(), args, window, cx);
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
}

/// What a list's field says, and the ids of its buttons.
struct Words {
    what: &'static str,
    button: &'static str,
    browse: &'static str,
    run: &'static str,
}

impl ListKind {
    fn job(self) -> JobKind {
        match self {
            ListKind::Io => JobKind::Io,
            ListKind::Symbols => JobKind::Symbols,
        }
    }

    fn browse(self) -> BrowseFor {
        match self {
            ListKind::Io => BrowseFor::IoFile,
            ListKind::Symbols => BrowseFor::Symbols,
        }
    }

    fn words(self) -> Words {
        match self {
            ListKind::Io => Words {
                what: "The table filled in (.xlsx or CSV): Address, Tag, Type, Description, \
                       Device, Sheet, in this order.",
                button: "Read IO list",
                browse: "guide-io-browse",
                run: "guide-io-run",
            },
            ListKind::Symbols => Words {
                what: "A symbol table exported by STEP 7's Symbol Editor (.sdf or .asc).",
                button: "Read symbol table",
                browse: "guide-symbols-browse",
                run: "guide-symbols-run",
            },
        }
    }
}
