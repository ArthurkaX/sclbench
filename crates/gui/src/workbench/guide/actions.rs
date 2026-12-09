//! The guide's commands and moves: the facts its steps are drawn from, the
//! `sclbench` command a card runs, and the ways between guide and Workbench.

use crate::guide::review::built_since_names;
use crate::guide::save;
use crate::guide::state::{Facts, Names, Reconstruction};
use crate::guide::{JobKind, StepId};
use crate::guide::{Mode, ShellRequest};
use crate::names::Changed;
use crate::process::cli_binary;
use crate::summary::Reading;
use crate::workbench::guide_state::typed_path;
use crate::workbench::job::{Ended, Job};
use crate::workbench::{BlockKey, Pane, View, Workbench};
use gpui_kit::*;
use sclbench_cli::project::view::Status;
use sclbench_db::{NameRow, NameSource, NameStatus};
use std::path::PathBuf;
use std::time::Duration;

impl EventEmitter<ShellRequest> for Workbench {}

impl Workbench {
    /// What the steps are drawn from, as the window knows it now.
    pub fn guide_facts(&self, cx: &App) -> Facts {
        let mut facts = Facts {
            project_file: self.project.keeps_names(),
            reconstruction: self.reconstruction(),
            naming: self.naming_running(),
            naming_ended: self.naming_ended_once(),
            job: self.guide.job.as_ref().map(|j| j.kind),
            ..Facts::default()
        };
        if let Reading::Ready(report) = &self.summary.reading {
            let programs = &report.programs;
            // `symbols` counts the used ones too, which show under their address
            let in_programs: usize = programs
                .iter()
                .map(|p| p.symbols.saturating_sub(p.unnamed_symbols))
                .sum();
            facts.symbols = Some(report.symbol_table.symbols.max(in_programs));
            facts.io_lists = report.io.iter().map(|(_, s)| s.lists).sum();
            facts.documents = report
                .originals
                .iter()
                .filter(|o| o.kind == sclbench_db::OriginalKind::Document)
                .count();
            facts.names = Some(Names {
                without: programs
                    .iter()
                    .map(|p| p.unproposed + p.unproposed_symbols + p.data.unproposed)
                    .sum(),
                proposed: programs.iter().map(|p| p.proposed).sum(),
                accepted: programs.iter().map(|p| p.accepted).sum(),
                rejected: count_rows(&report.rows, |r| r.status == NameStatus::Rejected),
                by_agent: count_rows(&report.rows, |r| {
                    matches!(r.source, NameSource::Agent | NameSource::Llm)
                        && matches!(r.status, NameStatus::Proposed | NameStatus::Accepted)
                }),
                agent_rejected: count_rows(&report.rows, |r| {
                    matches!(r.source, NameSource::Agent | NameSource::Llm)
                        && r.status == NameStatus::Rejected
                }),
            });
            facts.built = built_since_names(
                &report.runs,
                report.names_changed_at.as_deref(),
                &self.build_dir(cx),
            );
        }
        facts
    }

    pub fn reconstruction(&self) -> Reconstruction {
        let mut r = Reconstruction::default();
        for status in self.statuses.iter().flatten() {
            match status {
                Some(Status::Lifted(_)) => r.done += 1,
                Some(Status::Native) => r.kept += 1,
                Some(Status::Unsupported(_)) => r.not_yet += 1,
                None => r.waiting += 1,
                Some(Status::Other) => {}
            }
        }
        r
    }

    /// The first program's symbol table in step 2, unless a table is shown.
    pub(super) fn open_symbols_preview(&mut self, cx: &mut Context<Self>) {
        if self.symbols.read(cx).program().is_some() || self.project.programs.is_empty() {
            return;
        }
        let name = self
            .tree
            .read(cx)
            .info()
            .programs
            .iter()
            .find(|p| p.view == Some(0))
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let project = self.project.clone();
        self.symbols
            .update(cx, |pane, cx| pane.open(project, 0, name, cx));
    }

    pub fn choose_step(&mut self, id: StepId, _: &mut Window, cx: &mut Context<Self>) {
        self.guide.selected = Some(id);
        if id == StepId::Symbols {
            self.open_symbols_preview(cx);
        }
        cx.notify();
    }

    /// Switches between the guide and the Workbench.
    pub fn set_mode(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        self.guide.mode = mode;
        self.guide.names.stop_poll();
        self.guide.from_guide = false;
        self.guide.message = None;
        if mode == Mode::Guide {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    /// A card's link into the Workbench, which then offers the way back.
    pub fn open_in_workbench(&mut self, view: View, window: &mut Window, cx: &mut Context<Self>) {
        self.guide.mode = Mode::Workbench;
        self.guide.names.stop_poll();
        self.guide.from_guide = true;
        self.show_view(view, window, cx);
    }

    /// The Proposals view from the Guide, reading the store again first when
    /// it moved (as "Read again" does): what an agent or the CLI proposed
    /// meanwhile shows.
    pub fn open_proposals_fresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // the project is lifted again only when the store holds other
        // proposals than the panel's rows: the guide's own counts are read
        // on entering step 5, so they match the store and say nothing of
        // what the panel shows (a `propose` from outside left it 6 behind).
        // The count opens the store: a background thread, not the UI.
        let held = self.names.proposals.len();
        let path = self.project.path.clone();
        self.guide
            .tasks
            .push(cx.spawn_in(window, async move |this, cx| {
                let counted = cx
                    .background_executor()
                    .spawn(async move { crate::guide::agent::count_waiting(&path) })
                    .await;
                this.update_in(cx, |this, window, cx| {
                    if counted.is_some_and(|n| n != held) {
                        this.reopen(window, cx);
                    }
                    this.open_in_workbench(View::Proposals, window, cx);
                })
                .ok();
            }));
    }

    /// Block `key` with its STL and SCL side by side.
    pub fn open_side_by_side(
        &mut self,
        key: BlockKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.guide.mode = Mode::Workbench;
        self.guide.names.stop_poll();
        self.guide.from_guide = true;
        self.open_block(key, window, cx);
        self.show_pane(Pane::Both, window, cx);
        self.focus.focus(window, cx);
    }

    /// Reads `docs --json` in the background: the cards list what it says.
    pub(super) fn read_docs(&mut self, cx: &mut Context<Self>) {
        if !self.project.keeps_names() {
            return;
        }
        let store = self.project.path.clone();
        let task = cx.spawn(async move |this, cx| {
            let listed = cx
                .background_executor()
                .spawn(async move { crate::guide::docs::list(&cli_binary(), &store) })
                .await;
            this.update(cx, |this, cx| {
                this.guide.docs = listed;
                cx.notify();
            })
            .ok();
        });
        self.guide.tasks.push(task);
    }

    /// What keeps the window from another project: a command running.
    pub fn busy(&self) -> Option<&'static str> {
        if self.guide.job.is_some() {
            Some("a command of the guide is running")
        } else if self.naming_running() {
            Some("names are being proposed")
        } else if self.chain_running() {
            Some("the VM verification is running")
        } else {
            None
        }
    }

    /// Asks for the welcome screen, unless a command runs.
    pub fn switch_project(&mut self, cx: &mut Context<Self>) {
        match self.busy() {
            Some(why) => self.guide.message = Some(format!("{why}: cancel it first")),
            None => cx.emit(ShellRequest::Welcome),
        }
        cx.notify();
    }

    /// Starts `sclbench args` for a card; one command at a time.
    pub fn start_job(
        &mut self,
        kind: JobKind,
        args: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(why) = self.busy().filter(|_| self.guide.job.is_some()) {
            self.guide.message = Some(format!("{why}: wait for it or cancel it"));
            return cx.notify();
        }
        self.guide.ended.retain(|e| e.kind != kind);
        match Job::start(kind, &cli_binary(), &args) {
            Ok(job) => {
                let watch = job.watch();
                self.guide.job = Some(job);
                self.guide.watch = Some(cx.spawn_in(window, async move |this, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(300))
                            .await;
                        let running = watch.running();
                        let alive = this.update_in(cx, |this, window, cx| {
                            if running {
                                // the elapsed time on the card moves on
                                cx.notify();
                            } else {
                                this.job_ended(window, cx);
                            }
                        });
                        if !running || alive.is_err() {
                            return;
                        }
                    }
                }));
            }
            Err(error) => self.guide.put_ended(Ended {
                kind,
                ok: false,
                cancelled: false,
                output: String::new(),
                broken: Some(format!("cannot start sclbench: {error}")),
            }),
        }
        cx.notify();
    }

    pub fn cancel_job(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = self.guide.job.as_mut() {
            job.cancel();
        }
        cx.notify();
    }

    /// Takes in how the command ended and reads again what it changed.
    fn job_ended(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(job) = self.guide.job.take() else {
            return;
        };
        let end = job.ended().unwrap_or_else(|| Ended {
            kind: job.kind,
            ok: false,
            cancelled: false,
            output: job.output(),
            broken: Some("its state was lost".into()),
        });
        drop(job);
        match end.kind {
            // the list's tags are proposals now: the tree's marks, the
            // counts and the symbols follow
            JobKind::Io if end.ok => {
                self.guide
                    .io_file
                    .update(cx, |input, cx| input.set_value("", window, cx));
                let changed = match self.project.preview {
                    true => Changed::All,
                    false => Changed::Blocks(Default::default()),
                };
                self.reopen_changed(changed, window, cx);
            }
            JobKind::Docs => {
                if end.ok {
                    // kept: a second click on the same file is "already kept" noise
                    self.guide
                        .docs_file
                        .update(cx, |input, cx| input.set_value("", window, cx));
                }
                self.read_docs(cx);
                self.read_summary(cx);
            }
            JobKind::Build => {
                self.read_build_dir(cx);
                self.read_summary(cx);
                self.read_pipeline(cx);
            }
            _ => {}
        }
        self.guide.put_ended(end);
        cx.notify();
    }

    /// The build folder: typed, else beside the project file.
    pub(super) fn build_dir(&self, cx: &App) -> PathBuf {
        typed_path(&self.guide.build_dir, cx).unwrap_or_else(|| save::build_dir(&self.project.path))
    }

    /// Whether the ledger holds a good build into the folder proposed now.
    pub(super) fn built_here(&self, cx: &App) -> bool {
        let Reading::Ready(report) = &self.summary.reading else {
            return false;
        };
        let dir = self.build_dir(cx);
        report.runs.iter().any(|r| save::built_into(r, &dir))
    }

    /// Reads what the build folder holds, for the card.
    pub(super) fn read_build_dir(&mut self, cx: &App) {
        let dir = self.build_dir(cx);
        self.guide.built = Some(match dir.is_dir() {
            true => save::read_build(&dir)
                .map(|plcs| (dir.clone(), plcs))
                .map_err(|e| format!("{}: {e}", dir.display())),
            false => Ok((dir, Vec::new())),
        });
    }
}

fn count_rows(rows: &[NameRow], keep: impl Fn(&NameRow) -> bool) -> usize {
    rows.iter().filter(|r| keep(r)).count()
}
