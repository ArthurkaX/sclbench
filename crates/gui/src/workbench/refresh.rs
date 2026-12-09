//! Reading the views again: what a change of the project, the names or the
//! ledger asks of the panels. Every panel and the guide call these; they call
//! none of them back.

use super::Workbench;
use crate::names::{Changed, affected};
use crate::pipeline::Ledger;
use crate::proposals::matches;
use crate::summary::Reading;
use gpui_kit::*;
use sclbench_cli::project::view::ProjectView;
use sclbench_cli::report::pipeline::{block_outcomes, load_runs, program_keys};
use std::sync::Arc;

pub(crate) fn open_project(path: &std::path::Path, preview: bool) -> Result<ProjectView, String> {
    match preview {
        true => ProjectView::open_proposed(path),
        false => ProjectView::open(path),
    }
}

impl Workbench {
    /// The block the panel narrows to, when it is asked to.
    pub(crate) fn panel_block(&self) -> Option<(String, String)> {
        self.open_block_name().filter(|_| self.panel.this_block)
    }

    /// Reads which proposals pass the filters again.
    pub fn refilter(&mut self, cx: &mut Context<Self>) {
        let query = self.panel.text.read(cx).value().trim().to_lowercase();
        let block = self.panel_block();
        let block = block.as_ref().map(|(p, b)| (p.as_str(), b.as_str()));
        self.panel.rows = self
            .names
            .proposals
            .iter()
            .enumerate()
            .filter(|(_, row)| matches(row, &query, self.panel.source, block))
            .map(|(ix, _)| ix)
            .collect();
        cx.notify();
    }

    /// Reads the variables of the selected block again.
    pub fn read_vars(&mut self) {
        self.names.vars = self
            .selected
            .and_then(|key| {
                let program = &self.project.programs[key.program];
                program.variables(&program.entry_at(key.entry).name)
            })
            .unwrap_or_default();
        self.names.row = None;
    }

    /// Opens the project again after a change of names and lifts it anew;
    /// the selected block stays selected (the blocks are the same).
    pub fn reopen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reopen_changed(Changed::All, window, cx);
    }

    /// Opens the project again, under the proposals too in the preview, and
    /// lifts again only what `changed` says shows another name.
    pub fn reopen_changed(
        &mut self,
        changed: Changed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let preview = self.project.preview;
        match open_project(&self.project.path, preview) {
            Ok(project) => {
                self.names.error = None;
                self.names.read_layer(&project);
                self.project = Arc::new(project);
                match affected(&self.project, &changed) {
                    Some(keys) => self.relift_some(keys, window, cx),
                    None => self.relift(window, cx),
                }
                self.refresh_tree(cx);
                self.refilter(cx);
                self.read_summary(cx);
                // the Compare view's first column is this store's proposals
                self.compare
                    .update(cx, |compare, cx| compare.reload_store(cx));
            }
            Err(error) => self.names.error = Some(error),
        }
        cx.notify();
    }

    /// Reads the ledger on a background thread.
    pub fn read_pipeline(&mut self, cx: &mut Context<Self>) {
        let path = self.project.path.clone();
        self.pipeline.ledger = Ledger::Loading;
        self.pipeline_task = Some(cx.spawn(async move |this, cx| {
            let runs = cx
                .background_executor()
                .spawn(async move { load_runs(&path).map_err(|failure| failure.message()) })
                .await;
            this.update(cx, |this, cx| {
                this.pipeline.ledger = match runs {
                    Ok(runs) => {
                        let keys = program_keys(&this.project);
                        this.pipeline.outcomes = block_outcomes(&runs, &keys);
                        this.push_marks(cx);
                        Ledger::Ready(runs)
                    }
                    Err(error) => Ledger::Failed(error),
                };
                cx.notify();
            })
            .ok();
        }));
    }

    /// Reads `status`' numbers on a background thread; the view says so
    /// until they are in.
    pub fn read_summary(&mut self, cx: &mut Context<Self>) {
        let path = self.project.path.clone();
        self.summary.reading = Reading::Loading;
        self.summary_task = Some(cx.spawn(async move |this, cx| {
            let report = cx
                .background_executor()
                .spawn(async move {
                    sclbench_cli::status::collect(&path).map_err(|failure| failure.message())
                })
                .await;
            this.update(cx, |this, cx| {
                this.summary.reading = match report {
                    Ok(report) => Reading::Ready(Box::new(report)),
                    Err(error) => Reading::Failed(error),
                };
                cx.notify();
                // the last decision may have changed with the project
                this.read_undo(cx);
            })
            .ok();
        }));
    }

    /// Reads the last batch of decisions again, after the summary was read.
    pub(crate) fn read_undo(&mut self, cx: &mut Context<Self>) {
        if !self.project.keeps_names() {
            return;
        }
        let project = self.project.clone();
        self.guide.review.read_task = Some(cx.spawn(async move |this, cx| {
            let last = cx
                .background_executor()
                .spawn(async move { project.last_decision() })
                .await;
            this.update(cx, |this, cx| {
                this.guide.review.undo = last.ok().flatten();
                // the question was about the batch read before
                this.guide.review.undo_confirm = false;
                cx.notify();
            })
            .ok();
        }));
    }
}
