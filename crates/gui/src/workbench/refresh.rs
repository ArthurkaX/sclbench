//! Reading the views again: what a change of the project, the names or the
//! ledger asks of the panels. Every panel and the guide call these; they call
//! none of them back.

use super::Workbench;
use super::guide_state::{CopyStamp, copy_changed, copy_stamp};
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
use std::time::Duration;

/// Stamps the written copy before reading the summary, so a change while the summary is read
/// is still seen by the next focus walk.
fn read_summary_with_stamp<T>(
    copy: Option<&Path>,
    read: impl FnOnce() -> T,
) -> (T, Option<CopyStamp>) {
    let stamp = copy.map(copy_stamp);
    (read(), stamp)
}

/// Whether a focus walk still belongs to the project and copy the window shows.
fn focus_stamp_applies(
    project: &Path,
    copy: &str,
    current_project: &Path,
    current_copy: Option<&str>,
) -> bool {
    project == current_project && current_copy == Some(copy)
}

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

    /// Redraws the views once a second while the ledger or the summary is read: their bars are
    /// still, and the elapsed time they show moves on with each redraw. Stops when both are in.
    fn tick_reads(&mut self, cx: &mut Context<Self>) {
        self.read_clock = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let busy = this
                    .update(cx, |this, cx| {
                        let busy = matches!(&this.summary.reading, Reading::Loading)
                            || matches!(&this.pipeline.ledger, Ledger::Loading);
                        if busy {
                            cx.notify();
                        }
                        busy
                    })
                    .unwrap_or(false);
                if !busy {
                    return;
                }
            }
        }));
    }

    /// Reads the ledger on a background thread.
    pub fn read_pipeline(&mut self, cx: &mut Context<Self>) {
        let path = self.project.path.clone();
        self.pipeline.ledger = Ledger::Loading;
        self.pipeline.since = Some(std::time::Instant::now());
        self.tick_reads(cx);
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
        let is_store = self.project.keeps_names();
        self.summary.start();
        self.guide.evidence.changed();
        self.tick_reads(cx);
        self.summary_task = Some(cx.spawn(async move |this, cx| {
            let (report, keeps, stamp) = cx
                .background_executor()
                .spawn(async move {
                    let copy = match is_store {
                        true => sclbench_cli::project::verify::accept::latest_written_copy(&path)
                            .ok()
                            .flatten(),
                        false => None,
                    };
                    let (report, stamp) = read_summary_with_stamp(copy.as_deref(), || {
                        sclbench_cli::status::collect(&path).map_err(|failure| failure.message())
                    });
                    let keeps = match is_store {
                        true => sclbench_db::Store::open(&path)
                            .and_then(|store| store.keep_decisions())
                            .map_err(|error| error.to_string()),
                        false => Ok(Vec::new()),
                    };
                    (report, keeps, stamp)
                })
                .await;
            this.update(cx, |this, cx| {
                this.summary.end(match report {
                    Ok(report) => Reading::Ready(Box::new(report)),
                    Err(error) => Reading::Failed(error),
                });
                this.guide.kept_originals = Some(keeps);
                this.guide.copy_stamp = stamp;
                let missing = this
                    .summary
                    .report()
                    .map(|report| report.accept.missing.clone())
                    .unwrap_or_default();
                this.close_missing_views(&missing, cx);
                cx.notify();
                // the last decision may have changed with the project
                this.read_undo(cx);
                // the folder it was made from is known now: open in the Manager, it is compared
                this.daemon_changed(cx);
            })
            .ok();
        }));
    }

    /// Closes an open comparison or keep confirmation for a block missing from the copy now.
    pub(super) fn close_missing_views(&mut self, missing: &[String], cx: &mut Context<Self>) {
        if missing.is_empty() {
            return;
        }
        super::guide_state::close_missing_comparison(&mut self.guide.accept_open, missing);
        let sclb = self.project.path.display().to_string();
        if daemon::close_missing_keep(&sclb, missing, cx) {
            self.guide.keep_copied = false;
        }
    }

    /// When the window regains focus and the copy's metadata stamp changed since the last
    /// overview, walks the copy in the background and reads the summary again. One walk runs
    /// at a time; its answer is dropped if the project or the copy is another when it returns.
    pub(super) fn copy_changed_on_focus(&mut self, cx: &mut Context<Self>) {
        if matches!(self.summary.reading, Reading::Loading) || self.guide.copy_probe.is_some() {
            return;
        }
        let Some(copy) = self
            .summary
            .report()
            .and_then(|report| report.accept.copy.clone())
        else {
            return;
        };
        let project = self.project.path.clone();
        let current_project = project.clone();
        let current_copy = copy.clone();
        self.guide.copy_probe = Some(cx.spawn(async move |this, cx| {
            let path = PathBuf::from(&copy);
            let now = cx
                .background_executor()
                .spawn(async move { copy_stamp(&path) })
                .await;
            this.update(cx, |this, cx| {
                this.guide.copy_probe = None;
                let current = this
                    .summary
                    .report()
                    .and_then(|report| report.accept.copy.as_deref());
                if !focus_stamp_applies(
                    &current_project,
                    &current_copy,
                    &this.project.path,
                    current,
                ) {
                    return;
                }
                if !copy_changed(this.guide.copy_stamp.as_ref(), &now) {
                    return;
                }
                this.guide.copy_stamp = Some(now);
                this.read_summary(cx);
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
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
        self.note_keep_done(cx);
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

    /// A successful keep of this project: the list, the differences and step 6 are read again.
    fn note_keep_done(&mut self, cx: &mut Context<Self>) {
        let here = self.project.path.display().to_string();
        let done = match crate::sys::daemon::keep_state(cx) {
            Some((
                _,
                crate::sys::daemon::keep::Card::Done {
                    sclb,
                    block,
                    run,
                    finished,
                    ..
                },
            )) if sclb == &here => Some((
                run.clone(),
                finished.summary.clone(),
                block.clone(),
                finished.copy.clone(),
            )),
            _ => None,
        };
        let Some((run, _summary, _block, _copy)) = done else {
            return;
        };
        if self.guide.keep_done_seen.as_deref() == Some(run.as_str()) {
            return;
        }
        self.guide.keep_done_seen = Some(run);
        self.guide.keep_copied = false;
        self.guide.accept_open = None;
        let message = match crate::sys::daemon::keep_state(cx) {
            Some((_, crate::sys::daemon::keep::Card::Done { finished, .. })) => {
                finished.summary.clone()
            }
            _ => String::new(),
        };
        self.guide.show_accept_message(message, false);
        self.read_summary(cx);
        cx.notify();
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
    use super::{copy_changed, copy_stamp, focus_stamp_applies, read_summary_with_stamp};
    use std::path::Path;

    #[test]
    fn a_folder_that_cannot_be_read_is_a_failure() {
        let missing = std::env::temp_dir().join(format!("sclbench-drift-{}", std::process::id()));
        assert!(super::changed_blocks(&missing.join("none.sclb"), &missing).is_err());
    }

    #[test]
    fn the_summary_stamp_is_taken_before_reading() {
        let root =
            std::env::temp_dir().join(format!("sclbench-summary-stamp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("BAUSTEIN.DBF");
        std::fs::write(&file, b"before").unwrap();
        let (read, stamped) = read_summary_with_stamp(Some(&root), || {
            // a write into the copy while the summary is read
            std::fs::write(&file, b"after the summary began").unwrap();
            "report"
        });
        assert_eq!(read, "report");
        let now = copy_stamp(&root);
        assert!(copy_changed(stamped.as_ref(), &now));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_focus_stamp_is_dropped_when_the_project_or_copy_is_another() {
        let project = Path::new("/p/one.sclb");
        let other = Path::new("/p/two.sclb");
        assert!(focus_stamp_applies(project, "/c/a", project, Some("/c/a")));
        assert!(!focus_stamp_applies(project, "/c/a", other, Some("/c/a")));
        assert!(!focus_stamp_applies(project, "/c/a", project, Some("/c/b")));
        assert!(!focus_stamp_applies(project, "/c/a", project, None));
    }
}
