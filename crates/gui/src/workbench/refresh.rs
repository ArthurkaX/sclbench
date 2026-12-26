//! Reading the views again: what a change of the project, the names or the
//! ledger asks of the panels. Every panel and the guide call these; they call
//! none of them back.

use super::Workbench;
use crate::names::{Changed, affected};
use crate::pipeline::Ledger;
use crate::proposals::matches;
use crate::summary::Reading;
use crate::sys::daemon::{self, Daemon, drift, write};
use gpui_kit::*;
use sclbench_cli::project::view::ProjectView;
use sclbench_cli::project::{equivalence, open_project as open_tables};
use sclbench_cli::report::pipeline::{block_outcomes, load_runs, program_keys};
use sclbench_db::OriginalKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(crate) fn open_project(path: &Path, preview: bool) -> Result<ProjectView, String> {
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
        self.pipeline.since = Some(std::time::Instant::now());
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
        self.summary.start();
        self.summary_task = Some(cx.spawn(async move |this, cx| {
            let report = cx
                .background_executor()
                .spawn(async move {
                    sclbench_cli::status::collect(&path).map_err(|failure| failure.message())
                })
                .await;
            this.update(cx, |this, cx| {
                this.summary.end(match report {
                    Ok(report) => Reading::Ready(Box::new(report)),
                    Err(error) => Reading::Failed(error),
                });
                cx.notify();
                // the last decision may have changed with the project
                this.read_undo(cx);
                // the folder it was made from is known now: open in the Manager, it is compared
                this.daemon_changed(cx);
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

    /// Each answer of the daemon is looked at for the comparison, outside any frame.
    pub(crate) fn init_drift(&mut self, cx: &mut Context<Self>) {
        if !self.project.keeps_names() {
            return;
        }
        self.guide.daemon = Some(cx.observe_global::<Daemon>(|this, cx| this.daemon_changed(cx)));
    }

    /// The folder the project file was made from (its upload's), as the summary read it.
    pub(crate) fn original_folder(&self) -> Option<String> {
        let Reading::Ready(report) = &self.summary.reading else {
            return None;
        };
        (report.originals.iter())
            .find(|o| o.kind == OriginalKind::Step7Project)
            .map(|o| o.imported_from.clone())
    }

    /// The daemon answered (or the summary was read): the comparisons start when their folders
    /// are open in the Manager and quiet.
    pub(crate) fn daemon_changed(&mut self, cx: &mut Context<Self>) {
        self.read_if_written(cx);
        self.copy_changed(cx);
        let Some(folder) = self.original_folder() else {
            return;
        };
        let open = drift::open_state(daemon::projects(cx), &folder);
        match self.guide.drift.seen(open) {
            drift::Next::Start => {
                self.start_drift(PathBuf::from(folder), cx);
                cx.notify();
            }
            drift::Next::Redraw => cx.notify(),
            drift::Next::Nothing => {}
        }
    }

    /// The project file written since the last answer (an edit the daemon recorded from a sync
    /// folder linked to it, `s7daemon` `ops::sclb`): its numbers and ledger read again. The
    /// daemon answers at the start and the end of each run anyway, so a look at the file's time
    /// costs a `stat`, where a watch of its own would be one more thread and the link one more
    /// event; it sees `sclbench edit` typed by hand too.
    fn read_if_written(&mut self, cx: &mut Context<Self>) {
        // a reading going on looks again when it is in (`read_summary` ends here)
        if matches!(self.summary.reading, Reading::Loading) {
            return;
        }
        let written = crate::naming_run::store_written(&self.project.path);
        let seen = std::mem::replace(&mut self.guide.store_written, written);
        if seen.is_some() && seen != written {
            self.read_summary(cx);
            self.read_pipeline(cx);
        }
    }

    /// Step 6's rule 2: the project active in the Manager, when it may be the user's copy of the
    /// original, compared with the original the project file keeps; another project active
    /// starts over.
    fn copy_changed(&mut self, cx: &mut Context<Self>) {
        let here = std::path::absolute(&self.project.path).unwrap_or_default();
        let from = self.original_folder();
        let folder = write::candidate(daemon::projects(cx), &here, from.as_deref())
            .and_then(|q| q.path.clone());
        if folder != self.guide.copy_folder {
            self.guide.copy_folder = folder.clone();
            self.guide.copy_drift = Default::default();
            self.guide.copy_task = None;
            cx.notify();
        }
        let Some(folder) = folder else {
            return;
        };
        let open = drift::open_state(daemon::projects(cx), &folder);
        match self.guide.copy_drift.seen(open) {
            drift::Next::Start => {
                let store = self.project.path.clone();
                self.guide.copy_task = Some(cx.spawn(async move |this, cx| {
                    let path = PathBuf::from(&folder);
                    let result = cx
                        .background_executor()
                        .spawn(async move { copy_differs(&store, &path) })
                        .await;
                    this.update(cx, |this, cx| {
                        // a result for a project no longer active is not this one's
                        if this.guide.copy_folder.as_deref() == Some(folder.as_str()) {
                            this.guide.copy_drift.checked(result);
                            this.copy_changed(cx);
                            cx.notify();
                        }
                    })
                    .ok();
                }));
                cx.notify();
            }
            drift::Next::Redraw => cx.notify(),
            drift::Next::Nothing => {}
        }
    }

    fn start_drift(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        let store = self.project.path.clone();
        self.guide.drift_task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { changed_blocks(&store, &folder) })
                .await;
            this.update(cx, |this, cx| {
                this.guide.drift.checked(result);
                // the project may have changed while it was compared
                this.daemon_changed(cx);
                cx.notify();
            })
            .ok();
        }));
    }
}

/// The blocks of `folder` that are not as `store` keeps its original, program by program: the
/// folder is the original itself (`same_ids`: its block folders keep their ids) or a copy of it
/// made by Save As (compared with its only live block folder, or the one of the same name).
fn differs(store: &Path, folder: &Path, same_ids: bool) -> Result<Vec<String>, String> {
    let kept = open_tables(store)?;
    let mut differ = Vec::new();
    for program in kept.live_folders() {
        let id = Some(program.id.as_str());
        let new_id = id.filter(|_| same_ids);
        let compared =
            equivalence::compare(store, folder, id, new_id).map_err(|failure| failure.message())?;
        differ.extend(
            (compared.items().into_iter())
                .filter(|item| item.outcome != "equal")
                .map(|item| format!("{} {}", item.item, item.outcome)),
        );
    }
    Ok(differ)
}

fn changed_blocks(store: &Path, folder: &Path) -> Result<Vec<String>, String> {
    differs(store, folder, true)
}

fn copy_differs(store: &Path, folder: &Path) -> Result<Vec<String>, String> {
    differs(store, folder, false)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_folder_that_cannot_be_read_is_a_failure() {
        let missing = std::env::temp_dir().join(format!("sclbench-drift-{}", std::process::id()));
        assert!(super::changed_blocks(&missing.join("none.sclb"), &missing).is_err());
    }
}
