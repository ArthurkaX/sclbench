//! The "project against CPU" window, drawn with gpui in the quick window's look: the project,
//! the connection, the four counters, the filter "differences only" (on by default) and F5 at
//! the top; the blocks with their status on the left; the selected block's CPU and offline
//! fields on the right. For a differing or only-CPU block, Enter or "Show difference" uploads
//! the block from the CPU into a scratch copy and shows the two decoded texts side by side
//! (project | CPU) with differing lines highlighted, synchronized scrolling and N/P jumping;
//! nearly identical changed lines keep the whole-line highlight and mark their differing
//! characters with a second, low-contrast tint.
//! Loaded differences are cached for the window session; F5 clears the cache and reads the CPU
//! again, Esc closes the window and the tray drops its scratch copies.

use gpui_kit::*;
use s7daemon::desktop::online_diff::{
    Block, BlockTexts, CodeNamesList, DiffState, Origin, RestoreState, State, Status, Summary,
};
use s7daemon::ops::review::{self, Line};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

mod render;
mod render_controls;
mod render_panels;
mod restore;
pub use restore::{
    RestoreEffect, RestoreStatus, RestoreUi, TakeNameUi, apply_restore_update,
    comment_loss_warning, rechecked_names, take_list_summary,
};

/// The selected row in the list, as in `conflicts.rs`.
const CHOSEN: u32 = 0x2c3e5a;
/// A differing line in the two-column text, and the difference N/P is on.
const DIFFERS: u32 = 0x58481e;
const DIFF_ACTIVE: u32 = 0x6e5a22;
/// The differing characters inside a mostly alike pair: a slightly stronger tint of the
/// whole-line amber, low-contrast like the line it sits on.
const DIFF_INLINE: u32 = 0x7a6226;
const DIFF_INLINE_ACTIVE: u32 = 0x94772d;
/// A line whose only difference is a comment: weaker than a code difference.
const DIFF_COMMENT: u32 = 0x25272c;
const DIFF_COMMENT_INLINE: u32 = 0x34373d;
const WELL: u32 = 0x15171b;
const BAD: u32 = 0xf85149;

pub const WIDTH: f32 = 1240.;
pub const HEIGHT: f32 = 720.;
const LIST: f32 = 360.;
const FOOT: f32 = 36.;
const HEAD: f32 = 30.;
const DIFF_LINE: f32 = 17.;

/// What the window asks of the program around it.
pub trait Host {
    /// Esc, the close box: hide the window.
    fn close(&self, window: &mut Window);
    /// F5: compare the project with the CPU again.
    fn refresh(&self);
    /// Enter or "Show difference": upload `block` from the CPU and decode both sides. `offline`
    /// is false for a block only in the CPU (its project side stays empty).
    fn show_diff(&self, block: &str, offline: bool, ignore_label_names: bool)
    -> Result<(), String>;
    /// "Take from CPU": replace `block` in the project with the CPU's block. `keep_startup` is
    /// the DB checkbox (project startup values for matching paths/types), `update_source` the
    /// source checkbox (AWL or SCL).
    fn restore_from_cpu(
        &self,
        block: &str,
        keep_startup: bool,
        update_source: bool,
        source_only: bool,
    ) -> Result<(), String>;
    /// The merge a DB take would write, read before the confirmation: `(kept, from_cpu)`, the
    /// project's startup values that would be kept and those that would come from the CPU.
    /// `false`: this window cannot read it, so the confirmation asks with the hints alone.
    fn preview_restore(&self, block: &str) -> Result<bool, String>;
    /// List the old names for `block`, taken from the CPU with positional names.
    fn name_block(&self, block: &str) -> Result<(), String>;
    /// Write the confirmed names from the list with the list's text hash.
    fn write_taken_names(
        &self,
        block: &str,
        selected: Vec<String>,
        expect: String,
    ) -> Result<(), String>;
    /// Persist the "Ignore time stamps" checkbox (`ignore_time` in `s7daemon.ini`).
    fn save_ignore_time(&self, on: bool) -> Result<(), String>;
    /// Persist the "Ignore label names" checkbox (`ignore_label_names` in `s7daemon.ini`).
    fn save_ignore_label_names(&self, on: bool) -> Result<(), String>;
    /// Persist the "Ignore comments" checkbox (`ignore_comments` in `s7daemon.ini`).
    fn save_ignore_comments(&self, on: bool) -> Result<(), String>;
    /// `Change…` in the upload comparison picked another upload project file (`.s7p`):
    /// remember its folder and compare again.
    fn change_upload(&self, file: &Path) -> Result<(), String>;
}

/// One block's difference as the session cache holds it.
enum CachedDiff {
    Loading,
    Ready {
        lines: Vec<Line>,
        /// First row of each hunk of differing code lines, for N/P (comments only skipped).
        changes: Vec<usize>,
        /// Number of differing code lines in all hunks.
        diff_lines: usize,
        /// Some paired line differs only in its comment.
        comment_changed: bool,
        /// The loaded texts had comments on the project / taken side (for the take warning).
        project_has_comments: bool,
        taken_has_comments: bool,
        /// The decoded texts, paired again when "Ignore comments" changes.
        texts: BlockTexts,
    },
    Failed(String),
}

pub struct OnlineDiffView {
    project: String,
    state: State,
    /// Project against CPU (row 6), or STEP 7 against disk (row 3); the window is shared.
    origin: Origin,
    differences_only: bool,
    /// Show DBs whose actual values differ too (hidden by "Differences only" otherwise).
    show_values: bool,
    /// Show only blocks whose source is stale (out of step with its block).
    stale_source_only: bool,
    /// "Ignore time stamps": time-only blocks count as equal (on by default).
    ignore_time: bool,
    /// "Ignore label names": one side's generated labels render both sides neutrally (on by
    /// default).
    ignore_label_names: bool,
    /// "Ignore comments": lines differing only in comments and titles are no difference (on by
    /// default; a CPU and an upload keep none).
    ignore_comments: bool,
    selected: usize,
    /// Search text above the list (`Ctrl+F` or `/` opens the field); filters by block name.
    search: String,
    search_open: bool,
    search_select_all: bool,
    focus: FocusHandle,
    list: UniformListScrollHandle,
    details: ScrollHandle,
    diff_scroll: ScrollHandle,
    /// The name list's rows and the confirm panel's body, scrollable.
    take_scroll: ScrollHandle,
    restore_scroll: ScrollHandle,
    /// Loaded block differences, by block name, for this window session. F5 clears it.
    diffs: BTreeMap<String, CachedDiff>,
    /// The differing row N/P last jumped to.
    diff_at: Option<usize>,
    /// The next frame scrolls to `diff_at`: a pane shown for the first time has no place yet, and
    /// a scroll asked for before it is laid out lands rows past the target.
    scroll_to_first: bool,
    /// "Take from CPU": confirmation or busy.
    restore: RestoreUi,
    /// The old-name list of a positional block, while it is shown.
    take: Option<TakeNameUi>,
    /// The merged-source offer of a taken STL FB/FC/OB, while it is shown.
    code: Option<CodeNamesList>,
    /// The last restore's result and warnings, in the status line.
    status: Option<RestoreStatus>,
    /// The visible blocks and counters, rebuilt only when the state, filters or search change:
    /// a key press and a frame read them without walking all 1366 blocks again.
    visible: Vec<usize>,
    summary: Summary,
    /// After a take, the block to keep selected when the refreshed report arrives.
    keep_selected: Option<String>,
    host: Rc<dyn Host>,
}

impl OnlineDiffView {
    /// The right-hand column's heading: `upload <name>` for the upload comparison.
    fn right_heading(&self) -> String {
        self.state
            .report()
            .map(|r| r.right_label(self.origin))
            .unwrap_or_else(|| self.origin.right().to_string())
    }

    pub fn new(
        host: Rc<dyn Host>,
        ignore_time: bool,
        ignore_label_names: bool,
        ignore_comments: bool,
        cx: &mut Context<Self>,
    ) -> OnlineDiffView {
        OnlineDiffView {
            project: String::new(),
            state: State::Loading,
            origin: Origin::Cpu,
            differences_only: true,
            show_values: false,
            stale_source_only: false,
            ignore_time,
            ignore_label_names,
            ignore_comments,
            selected: 0,
            search: String::new(),
            search_open: false,
            search_select_all: false,
            focus: cx.focus_handle(),
            list: UniformListScrollHandle::new(),
            details: ScrollHandle::new(),
            diff_scroll: ScrollHandle::new(),
            take_scroll: ScrollHandle::new(),
            restore_scroll: ScrollHandle::new(),
            diffs: BTreeMap::new(),
            diff_at: None,
            scroll_to_first: false,
            restore: RestoreUi::Idle,
            take: None,
            code: None,
            status: None,
            visible: Vec::new(),
            summary: Summary::default(),
            keep_selected: None,
            host,
        }
    }

    /// Unticks one member of the shown name list (the demo's "some taken out" view).
    #[cfg(not(windows))]
    pub fn untick_take(&mut self, var: &str) {
        if let Some(take) = self.take.as_mut() {
            take.chosen.remove(var);
        }
    }

    /// Selects the visible block named `block` (the demo's opening view).
    #[cfg(not(windows))]
    pub fn select_named(&mut self, block: &str) {
        let visible = self.visible();
        if let Some(pos) = visible.iter().position(|&i| {
            self.state
                .report()
                .and_then(|r| r.block(i))
                .is_some_and(|b| b.block.eq_ignore_ascii_case(block))
        }) {
            self.selected = pos;
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// The project and its comparison state: a show, F5's loading or its result. A new
    /// comparison starts a fresh difference cache (F5 resets it).
    #[cfg_attr(windows, allow(dead_code))]
    pub fn update(&mut self, project: String, state: State) {
        self.update_from(project, Origin::Cpu, state);
    }

    pub fn update_from(&mut self, project: String, origin: Origin, state: State) {
        let same = self.project == project && self.origin == origin;
        let clears = clears_status_for(same, &state);
        self.origin = origin;
        if clears {
            self.restore = RestoreUi::Idle;
            self.status = None;
            self.keep_selected = None;
        }
        self.project = project;
        self.state = state;
        self.rebuild_visible();
        if !same || matches!(self.state, State::Connected(_)) {
            let keep = if same {
                self.keep_selected.take()
            } else {
                None
            };
            self.selected = 0;
            if let Some(block) = keep
                && let Some(pos) = self.visible_position(&block)
            {
                self.selected = pos;
            }
            // the kept block may be far down the list: show it, not the top
            self.list.scroll_to_item(self.selected, ScrollStrategy::Top);
            self.details.set_offset(point(px(0.), px(0.)));
            self.take_scroll.set_offset(point(px(0.), px(0.)));
            self.restore_scroll.set_offset(point(px(0.), px(0.)));
        }
        self.diffs.clear();
        self.reset_diff_view();
        self.clamp();
    }

    /// The visible index of `block` in the current cache, if it is shown.
    fn visible_position(&self, block: &str) -> Option<usize> {
        self.state
            .report()
            .and_then(|r| position_of(r, &self.visible, block))
    }

    /// Rebuilds the visible indices and counters once per state/filter/search change.
    fn rebuild_visible(&mut self) {
        let summary = self
            .state
            .report()
            .map(|r| r.summary_when(self.ignore_time()))
            .unwrap_or_default();
        let visible = self
            .state
            .report()
            .map(|r| {
                r.visible_with_search(
                    self.differences_only,
                    self.ignore_time(),
                    self.source_filter(),
                    self.show_values(),
                    &self.search,
                )
            })
            .unwrap_or_default();
        self.summary = summary;
        self.visible = visible;
    }

    /// One block's difference from the tray's background run. A stale answer (for a block not
    /// loading now, e.g. after F5 reset the cache) is ignored.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn apply_diff(&mut self, project: &str, block: &str, state: DiffState) {
        if !project.is_empty() && project != self.project {
            return;
        }
        if !matches!(self.diffs.get(block), Some(CachedDiff::Loading)) {
            return;
        }
        match state {
            DiffState::Loading => return,
            DiffState::Ready(texts) => self.seed_diff(block, texts),
            DiffState::Failed(why) => {
                self.diffs
                    .insert(block.to_string(), CachedDiff::Failed(why));
            }
        }
        if self
            .selected_block()
            .is_some_and(|b| b.block.eq_ignore_ascii_case(block))
        {
            self.show_first_change(block);
        }
    }

    /// Opens a loaded difference at its first differing code line.
    fn show_first_change(&mut self, block: &str) {
        self.reset_diff_view();
        if let Some(CachedDiff::Ready { changes, .. }) = self.diffs.get(block)
            && let Some(&first) = changes.first()
        {
            self.diff_at = Some(first);
            self.scroll_to_first = true;
        }
    }

    /// Puts decoded texts into the cache as ready (also the made-up demo's diff).
    pub fn seed_diff(&mut self, block: &str, texts: BlockTexts) {
        // STEP 7 against disk are two edited texts: there a comment is a change like another
        let (lines, comments_differ) = if self.origin == Origin::Step7 {
            (review::full(&texts.project, &texts.cpu), false)
        } else {
            let diff = review::by_code(&texts.project, &texts.cpu, self.ignore_comments);
            (diff.lines, diff.comments_differ)
        };
        let changes = change_hunks(&lines);
        let diff_lines = changed_rows(&lines).len();
        let comment_changed = comments_differ
            || lines.iter().any(|l| {
                matches!(
                    l,
                    Line::Pair {
                        differs: true,
                        comment_only: true,
                        ..
                    }
                )
            });
        let project_has_comments = review::has_comment(&texts.project);
        let taken_has_comments = review::has_comment(&texts.cpu);
        self.diffs.insert(
            block.to_string(),
            CachedDiff::Ready {
                lines,
                changes,
                diff_lines,
                comment_changed,
                project_has_comments,
                taken_has_comments,
                texts,
            },
        );
    }

    /// Esc or the close box.
    pub fn close(&mut self, window: &mut Window) {
        self.diffs.clear();
        self.reset_diff_view();
        self.host.close(window);
    }

    fn reset_diff_view(&mut self) {
        self.diff_at = None;
        self.scroll_to_first = false;
        self.diff_scroll.set_offset(point(px(0.), px(0.)));
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.diffs.clear();
        self.reset_diff_view();
        self.status = None;
        self.host.refresh();
        cx.notify();
    }

    /// `Change…`: pick another upload project and compare it (the project and program stay).
    fn change_upload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.origin != Origin::Upload {
            return;
        }
        let initial = self
            .state
            .report()
            .and_then(|r| r.upload_compared.as_ref())
            .map(|u| PathBuf::from(&u.path));
        let owner = crate::pick_owner(window);
        let (tx, rx) = async_channel::bounded(1);
        // The system's file dialog has a modal message loop: run it on a thread of its own, not
        // inside gpui's update, where the loop meets gpui's App already borrowed (see `win::resize`).
        std::thread::spawn(move || {
            let _ = tx.send_blocking(crate::pick_upload(owner, initial.as_deref()));
        });
        cx.spawn_in(window, async move |this, cx| {
            let answer = rx.recv().await;
            let _ = this.update_in(cx, |v, _window, cx| {
                let picked: Result<Option<PathBuf>, String> = match answer {
                    Ok(Ok(files)) => Ok(files.into_iter().next()),
                    Ok(Err(why)) => Err(why),
                    Err(_) => return,
                };
                match picked {
                    Ok(Some(file)) => {
                        if let Err(why) = v.host.change_upload(&file) {
                            v.status = Some(RestoreStatus {
                                block: "upload".into(),
                                summary: format!("error: {why}"),
                                warnings: Vec::new(),
                                error: true,
                            });
                        }
                    }
                    Ok(None) => {}
                    Err(why) => {
                        v.status = Some(RestoreStatus {
                            block: "upload".into(),
                            summary: format!("error: {why}"),
                            warnings: Vec::new(),
                            error: true,
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Enter or "Show difference": load the selected block unless it is cached (or already
    /// loading). A previous failure is retried.
    fn show_selected(&mut self, cx: &mut Context<Self>) {
        let Some((block, offline)) = self
            .selected_block()
            .and_then(|b| self.sides(b).map(|offline| (b.block.clone(), offline)))
        else {
            return;
        };
        if matches!(
            self.diffs.get(&block),
            Some(CachedDiff::Loading | CachedDiff::Ready { .. })
        ) {
            return;
        }
        self.diffs.insert(block.clone(), CachedDiff::Loading);
        self.reset_diff_view();
        if let Err(why) = self
            .host
            .show_diff(&block, offline, self.ignore_label_names)
        {
            self.diffs.insert(block, CachedDiff::Failed(why));
        }
        cx.notify();
    }

    /// Starts the confirmation for the selected differing / only-CPU block ("Take from CPU").
    /// A DB of the project first reads the merge of its startup values, so the confirmation
    /// says what would be kept before anything is written. A block equal to the CPU/upload
    /// whose source is stale gets the reduced "Update source" confirmation (no block copy).
    fn ask_restore(&mut self, cx: &mut Context<Self>) {
        if self.origin == Origin::Step7 || self.restore != RestoreUi::Idle {
            return;
        }
        let Some(block) = self.selected_block().cloned() else {
            return;
        };
        if self.sides(&block).is_none() {
            if block.can_update_source_only(self.origin) {
                self.restore_scroll.set_offset(point(px(0.), px(0.)));
                self.restore = RestoreUi::confirm_source(&block);
                cx.notify();
            }
            return;
        }
        self.restore_scroll.set_offset(point(px(0.), px(0.)));
        if block.restore.db && block.restore.in_project {
            self.restore = RestoreUi::Preparing {
                block: block.block.clone(),
            };
            match self.host.preview_restore(&block.block) {
                Ok(true) => {}
                // the window cannot read the merge: ask with the hints alone
                Ok(false) => self.restore = self.confirm_for(&block),
                Err(why) => {
                    self.restore = RestoreUi::Idle;
                    self.status = Some(RestoreStatus {
                        block: block.block,
                        summary: format!("error: {why}"),
                        warnings: Vec::new(),
                        error: true,
                    });
                }
            }
        } else {
            self.restore = self.confirm_for(&block);
        }
        cx.notify();
    }

    /// Starts naming the selected block marked with positional names: the
    /// backup's older names for the same offsets/types, then `sclbench name`.
    fn name_selected(&mut self, cx: &mut Context<Self>) {
        if self.origin == Origin::Step7 || self.restore != RestoreUi::Idle {
            return;
        }
        let Some(block) = self
            .selected_block()
            .filter(|b| b.positional.is_some())
            .map(|b| b.block.clone())
        else {
            return;
        };
        match self.host.name_block(&block) {
            Ok(()) => {
                self.status = Some(RestoreStatus {
                    block,
                    summary: "listing the older names…".into(),
                    warnings: Vec::new(),
                    error: false,
                });
            }
            Err(why) => {
                self.status = Some(RestoreStatus {
                    block,
                    summary: format!("error: {why}"),
                    warnings: Vec::new(),
                    error: true,
                });
            }
        }
        cx.notify();
    }

    fn toggle_take_at(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(take) = self.take.as_mut() else {
            return;
        };
        if index < take.list.members.len() {
            take.cursor = index;
            take.toggle();
        }
        self.scroll_take_cursor();
        cx.notify();
    }

    fn toggle_take_member(&mut self, cx: &mut Context<Self>) {
        let Some(take) = self.take.as_mut() else {
            return;
        };
        take.toggle();
        cx.notify();
    }

    fn move_take_cursor(&mut self, down: bool, cx: &mut Context<Self>) {
        let Some(take) = self.take.as_mut() else {
            return;
        };
        if down {
            take.down();
        } else {
            take.up();
        }
        self.scroll_take_cursor();
        cx.notify();
    }

    /// Keeps the cursor row of the name list in view (scrolls when Up/Down
    /// pass an edge).
    fn scroll_take_cursor(&self) {
        if let Some(take) = &self.take
            && !take.list.members.is_empty()
        {
            self.take_scroll.scroll_to_item(take.cursor_row());
        }
    }

    fn cancel_take(&mut self, cx: &mut Context<Self>) {
        if let Some(take) = self.take.take() {
            self.status = Some(RestoreStatus {
                block: take.list.block,
                summary: "nothing written".into(),
                warnings: Vec::new(),
                error: false,
            });
        }
        cx.notify();
    }

    fn confirm_take(&mut self, cx: &mut Context<Self>) {
        let Some(take) = self.take.as_ref() else {
            return;
        };
        let block = if take.list.block.is_empty() {
            self.selected_block()
                .map(|b| b.block.clone())
                .unwrap_or_default()
        } else {
            take.list.block.clone()
        };
        let selected = take.selected();
        if selected.is_empty() && !take.list.sync_only {
            self.status = Some(RestoreStatus {
                block,
                summary: "no member selected: tick one with Space".into(),
                warnings: Vec::new(),
                error: true,
            });
            cx.notify();
            return;
        }
        let expect = take.list.text_hash.clone();
        match self.host.write_taken_names(&block, selected, expect) {
            Ok(()) => {
                self.status = Some(RestoreStatus {
                    block,
                    summary: "writing the chosen names…".into(),
                    warnings: Vec::new(),
                    error: false,
                });
            }
            Err(why) => {
                self.status = Some(RestoreStatus {
                    block,
                    summary: format!("error: {why}"),
                    warnings: Vec::new(),
                    error: true,
                });
            }
        }
        cx.notify();
    }

    fn cancel_code(&mut self, cx: &mut Context<Self>) {
        if let Some(list) = self.code.take() {
            self.status = Some(RestoreStatus {
                block: list.block,
                summary: "nothing written".into(),
                warnings: Vec::new(),
                error: false,
            });
        }
        cx.notify();
    }

    fn confirm_code(&mut self, cx: &mut Context<Self>) {
        let Some(list) = self.code.as_ref() else {
            return;
        };
        let block = if list.block.is_empty() {
            self.selected_block()
                .map(|b| b.block.clone())
                .unwrap_or_default()
        } else {
            list.block.clone()
        };
        let expect = list.hash.clone();
        match self.host.write_taken_names(&block, Vec::new(), expect) {
            Ok(()) => {
                self.status = Some(RestoreStatus {
                    block,
                    summary: "writing the merged source…".into(),
                    warnings: Vec::new(),
                    error: false,
                });
            }
            Err(why) => {
                self.code = None;
                self.status = Some(RestoreStatus {
                    block,
                    summary: format!("error: {why}"),
                    warnings: Vec::new(),
                    error: true,
                });
            }
        }
        cx.notify();
    }

    fn toggle_keep_startup(&mut self, cx: &mut Context<Self>) {
        self.restore.toggle();
        cx.notify();
    }

    fn toggle_update_source(&mut self, cx: &mut Context<Self>) {
        self.restore.toggle_source();
        cx.notify();
    }

    fn toggle_primary(&mut self, cx: &mut Context<Self>) {
        self.restore.toggle_primary();
        cx.notify();
    }

    fn cancel_restore(&mut self, cx: &mut Context<Self>) {
        if self.restore.cancel() {
            cx.notify();
        }
    }

    fn confirm_restore(&mut self, cx: &mut Context<Self>) {
        let source_only = self.restore.is_source_only();
        let Some((block, keep_startup, update_source)) = self.restore.start() else {
            return;
        };
        if let Err(why) =
            self.host
                .restore_from_cpu(&block, keep_startup, update_source, source_only)
        {
            self.restore.finish();
            self.status = Some(RestoreStatus {
                block,
                summary: format!("error: {why}"),
                warnings: Vec::new(),
                error: true,
            });
        } else {
            self.status = Some(RestoreStatus {
                block,
                summary: "writing…".into(),
                warnings: Vec::new(),
                error: false,
            });
        }
        cx.notify();
    }

    /// One update of "Take from CPU" from the tray (progress, success or failure).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn apply_restore(&mut self, project: &str, block: &str, state: RestoreState) {
        if !project.is_empty() && project != self.project {
            return;
        }
        if let RestoreState::CodeList { list } = &state {
            self.code = if list.is_empty() {
                None
            } else {
                Some(list.clone())
            };
            self.take = None;
            self.take_scroll.set_offset(point(px(0.), px(0.)));
            self.status = Some(RestoreStatus {
                block: block.to_string(),
                summary: list.summary_line(),
                warnings: Vec::new(),
                error: false,
            });
            return;
        }
        if let RestoreState::NameList { list } = &state {
            let ui = TakeNameUi::new(list.clone());
            let mut summary = take_list_summary(list);
            let empty = list.members.is_empty() && !list.sync_only;
            if empty {
                summary = list
                    .reason
                    .clone()
                    .or_else(|| list.first_difference.clone())
                    .unwrap_or_else(|| "no member matches the backup".into());
            }
            self.take = (!empty).then_some(ui);
            self.take_scroll.set_offset(point(px(0.), px(0.)));
            if !empty {
                self.scroll_take_cursor();
            }
            self.status = Some(RestoreStatus {
                block: block.to_string(),
                summary,
                warnings: Vec::new(),
                error: false,
            });
            return;
        }
        if matches!(state, RestoreState::NameWritten(_)) {
            self.take = None;
        }
        if matches!(
            state,
            RestoreState::Done(_) | RestoreState::NameWritten(_) | RestoreState::Failed(_)
        ) {
            self.code = None;
        }
        let done = matches!(&state, RestoreState::Done(_));
        let rechecked: Vec<String> = match &state {
            RestoreState::Done(outcome) => rechecked_names(outcome),
            _ => Vec::new(),
        };
        if apply_restore_update(
            &mut self.restore,
            &mut self.status,
            &mut self.state,
            block,
            state,
            self.origin,
        ) == RestoreEffect::Refresh
        {
            self.keep_selected = Some(block.to_string());
            self.diffs.retain(|key, _| !key.eq_ignore_ascii_case(block));
            self.reset_diff_view();
            self.clamp();
            self.host.refresh();
        } else {
            if done {
                // The take writes only the taken block; a dependent's decoded text can be
                // named from its interface, so all rechecked rows lose their cached text.
                // Every other block was not written and its row stayed as read, so its cached
                // text still holds.
                self.diffs.retain(|key, _| !key.eq_ignore_ascii_case(block));
                for name in &rechecked {
                    self.diffs.retain(|key, _| !key.eq_ignore_ascii_case(name));
                }
                self.reset_diff_view();
            }
            // names written change the block's mark, and with it the filtered list
            self.refilter_keeping_selection();
            self.append_comment_warning();
        }
    }

    /// Adds the lost-comments warning to a confirmation when both texts of the block were
    /// already loaded in the diff cache; without them nothing is said about comments.
    fn append_comment_warning(&mut self) {
        let Some(block) = self.restore.confirming_block().map(str::to_string) else {
            return;
        };
        let Some(CachedDiff::Ready {
            project_has_comments,
            taken_has_comments,
            ..
        }) = self.diffs.get(&block)
        else {
            return;
        };
        let warning = comment_loss_warning(
            self.origin,
            true,
            *project_has_comments,
            *taken_has_comments,
        );
        let Some(warning) = warning else {
            return;
        };
        if let RestoreUi::Confirm { warnings, .. } = &mut self.restore
            && !warnings.contains(&warning)
        {
            warnings.push(warning);
        }
    }

    /// The confirmation for `block`, with the comment warning when the diff is loaded.
    fn confirm_for(&self, block: &Block) -> RestoreUi {
        let warning = match self.diffs.get(&block.block) {
            Some(CachedDiff::Ready {
                project_has_comments,
                taken_has_comments,
                ..
            }) => comment_loss_warning(
                self.origin,
                true,
                *project_has_comments,
                *taken_has_comments,
            ),
            _ => None,
        };
        RestoreUi::confirm_for(block, self.origin, warning.as_deref())
    }

    /// N or P: jump to the next/previous differing row, wrapping around.
    fn jump_diff(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(block) = self.selected_block().map(|b| b.block.clone()) else {
            return;
        };
        let cur = self.diff_at;
        let target = match self.diffs.get(&block) {
            Some(CachedDiff::Ready { changes, .. }) => step_change(changes, cur, forward),
            _ => None,
        };
        if let Some(target) = target {
            self.diff_at = Some(target);
            self.diff_scroll.scroll_to_item(target);
            cx.notify();
        }
    }

    /// The CPU comparison's saved filters; STEP 7 against disk always compares full text.
    fn ignore_time(&self) -> bool {
        self.origin == Origin::Cpu && self.ignore_time
    }

    fn source_filter(&self) -> bool {
        matches!(self.origin, Origin::Cpu | Origin::Upload) && self.stale_source_only
    }

    fn show_values(&self) -> bool {
        matches!(self.origin, Origin::Cpu | Origin::Upload) && self.show_values
    }

    fn visible(&self) -> &[usize] {
        &self.visible
    }

    fn clamp(&mut self) {
        let n = self.visible.len();
        self.selected = self.selected.min(n.saturating_sub(1));
    }

    fn selected_block(&self) -> Option<&Block> {
        let report = self.state.report()?;
        let index = *self.visible.get(self.selected)?;
        report.block(index)
    }

    /// Whether the block can show a side-by-side diff, and whether the left side exists.
    /// STEP 7 against disk can diff a block present on one side only (the other side is empty).
    fn sides(&self, block: &Block) -> Option<bool> {
        match self.origin {
            Origin::Cpu | Origin::Upload => block.difference_sides_when(self.ignore_time()),
            Origin::Step7 => match block.status_when(false) {
                Status::Equal => None,
                Status::OnlyCpu => Some(false),
                _ => Some(true),
            },
        }
    }

    fn toggle_filter(&mut self) {
        self.differences_only = !self.differences_only;
        self.after_visibility_change();
    }

    fn toggle_source_filter(&mut self) {
        if self.origin == Origin::Step7 {
            return;
        }
        self.stale_source_only = !self.stale_source_only;
        self.after_visibility_change();
    }

    /// "Show DB value differences": the DBs whose actual values differ join the list under
    /// "Differences only".
    fn toggle_values(&mut self) {
        if self.origin == Origin::Step7 {
            return;
        }
        self.show_values = !self.show_values;
        self.after_visibility_change();
    }

    fn toggle_ignore_time(&mut self) {
        if self.origin != Origin::Cpu {
            return;
        }
        self.ignore_time = !self.ignore_time;
        if let Err(why) = self.host.save_ignore_time(self.ignore_time) {
            self.status = Some(RestoreStatus {
                block: "s7daemon.ini".into(),
                summary: format!("setting not saved: {why}"),
                warnings: Vec::new(),
                error: true,
            });
        }
        self.after_visibility_change();
    }

    fn toggle_ignore_label_names(&mut self, cx: &mut Context<Self>) {
        if self.origin == Origin::Step7 {
            return;
        }
        self.ignore_label_names = !self.ignore_label_names;
        if let Err(why) = self.host.save_ignore_label_names(self.ignore_label_names) {
            self.status = Some(RestoreStatus {
                block: "s7daemon.ini".into(),
                summary: format!("setting not saved: {why}"),
                warnings: Vec::new(),
                error: true,
            });
        }
        let reload = self.selected_block().is_some_and(|block| {
            matches!(
                self.diffs.get(&block.block),
                Some(CachedDiff::Ready { .. } | CachedDiff::Loading)
            )
        });
        self.diffs.clear();
        self.reset_diff_view();
        if reload {
            self.show_selected(cx);
        }
    }

    fn toggle_ignore_comments(&mut self) {
        if self.origin == Origin::Step7 {
            return;
        }
        self.ignore_comments = !self.ignore_comments;
        if let Err(why) = self.host.save_ignore_comments(self.ignore_comments) {
            self.status = Some(RestoreStatus {
                block: "s7daemon.ini".into(),
                summary: format!("setting not saved: {why}"),
                warnings: Vec::new(),
                error: true,
            });
        }
        for (block, diff) in std::mem::take(&mut self.diffs) {
            match diff {
                CachedDiff::Ready { texts, .. } => self.seed_diff(&block, texts),
                other => {
                    self.diffs.insert(block, other);
                }
            }
        }
        if let Some(block) = self.selected_block().map(|b| b.block.clone()) {
            self.show_first_change(&block);
        }
    }

    fn after_visibility_change(&mut self) {
        self.rebuild_visible();
        self.clamp();
        self.list
            .scroll_to_item(self.selected, ScrollStrategy::Nearest);
        self.details.set_offset(point(px(0.), px(0.)));
        self.reset_diff_view();
    }

    /// Opens the search field above the list; the current text stays for editing.
    fn open_search(&mut self) {
        self.search_open = true;
        self.search_select_all = false;
    }

    /// Rebuilds the list, keeping the selected block when it is still shown.
    fn refilter_keeping_selection(&mut self) {
        let name = self.selected_block().map(|b| b.block.clone());
        self.rebuild_visible();
        if let Some(block) = name
            && let Some(pos) = self.visible_position(&block)
        {
            self.selected = pos;
        }
        self.clamp();
    }

    /// Refilters after a query or clear.
    fn refilter_search(&mut self) {
        self.refilter_keeping_selection();
        self.list
            .scroll_to_item(self.selected, ScrollStrategy::Nearest);
        self.details.set_offset(point(px(0.), px(0.)));
        self.reset_diff_view();
    }

    fn move_selection(&mut self, key: &str) {
        if self.visible.is_empty() {
            return;
        }
        match key {
            "up" => self.selected = (self.selected + self.visible.len() - 1) % self.visible.len(),
            "down" => self.selected = (self.selected + 1) % self.visible.len(),
            "home" => self.selected = 0,
            "end" => self.selected = self.visible.len() - 1,
            _ => return,
        }
        self.details.set_offset(point(px(0.), px(0.)));
        self.reset_diff_view();
        self.list
            .scroll_to_item(self.selected, ScrollStrategy::Nearest);
    }

    /// Keys while the search field is open: typing edits it, Esc clears and closes it (the
    /// next Esc closes the window), arrows and Enter use the narrowed list.
    fn search_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = event.keystroke.key.to_ascii_lowercase();
        match key.as_str() {
            "up" | "down" | "home" | "end" => {
                self.move_selection(&key);
                cx.notify();
            }
            "enter" => self.show_selected(cx),
            _ => {
                let ch = typed_char(&event.keystroke).filter(|c| !c.is_control());
                match search_text_action(&mut self.search, &mut self.search_select_all, &key, ch) {
                    SearchEdit::Close => {
                        self.search_open = false;
                        self.refilter_search();
                        cx.notify();
                    }
                    SearchEdit::Changed => {
                        self.refilter_search();
                        cx.notify();
                    }
                    SearchEdit::None => {}
                }
            }
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let key = k.key.to_ascii_lowercase();
        if self.restore.busy() {
            return;
        }
        if k.modifiers.control && !k.modifiers.alt && !k.modifiers.platform {
            if search_control_key(&key, self.search_open, &mut self.search_select_all) {
                cx.notify();
                return;
            }
            if key == "f"
                && self.take.is_none()
                && self.code.is_none()
                && self.restore.confirming_block().is_none()
            {
                self.open_search();
                cx.notify();
            }
            return;
        }
        if k.modifiers.alt || k.modifiers.platform {
            return;
        }
        if self.code.is_some() {
            match key.as_str() {
                "enter" | "y" => self.confirm_code(cx),
                "escape" => self.cancel_code(cx),
                _ => {}
            }
            return;
        }
        if self.take.is_some() {
            match key.as_str() {
                "enter" => self.confirm_take(cx),
                "escape" => self.cancel_take(cx),
                " " | "space" => self.toggle_take_member(cx),
                "up" => self.move_take_cursor(false, cx),
                "down" => self.move_take_cursor(true, cx),
                _ => {}
            }
            return;
        }
        if self.restore.confirming_block().is_some() {
            match key.as_str() {
                "enter" | "y" => self.confirm_restore(cx),
                "escape" => self.cancel_restore(cx),
                " " | "space" => self.toggle_primary(cx),
                "s" => self.toggle_update_source(cx),
                _ => {}
            }
            return;
        }
        if key == "f5" {
            self.refresh(cx);
            return;
        }
        // after the panels: a confirmation opened by a click keeps its own Enter and Esc
        if self.search_open {
            self.search_key(event, cx);
            return;
        }
        if key == "escape" {
            self.close(window);
            cx.notify();
            return;
        }
        match key.as_str() {
            "/" => {
                self.open_search();
                cx.notify();
                return;
            }
            "d" => self.toggle_filter(),
            "v" => self.toggle_values(),
            "s" => self.toggle_source_filter(),
            "r" => self.ask_restore(cx),
            "m" => self.name_selected(cx),
            "enter" => self.show_selected(cx),
            "n" => self.jump_diff(true, cx),
            "p" => self.jump_diff(false, cx),
            "up" | "down" | "home" | "end" => self.move_selection(&key),
            _ => return,
        }
        self.list
            .scroll_to_item(self.selected, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn select(&mut self, i: usize, cx: &mut Context<Self>) {
        if matches!(
            self.restore,
            RestoreUi::Confirm { .. } | RestoreUi::ConfirmSource { .. }
        ) {
            self.restore = RestoreUi::Idle;
        }
        leave_search(&mut self.search_open, &mut self.search_select_all);
        if i < self.visible().len() && i != self.selected {
            self.selected = i;
            self.details.set_offset(point(px(0.), px(0.)));
            self.reset_diff_view();
        }
        self.list
            .scroll_to_item(self.selected, ScrollStrategy::Nearest);
        cx.notify();
    }
}

/// The visible row of `block`, if the block is still shown after a refresh (for example
/// after a take the block became equal, or its positional mark keeps it visible).
fn position_of(
    report: &s7daemon::desktop::online_diff::Report,
    visible: &[usize],
    block: &str,
) -> Option<usize> {
    visible.iter().position(|&i| {
        report
            .block(i)
            .is_some_and(|b| b.block.eq_ignore_ascii_case(block))
    })
}

/// The diff header's note about declaration names taken from the offline block, once per
/// block; `None` when no names were borrowed and no interface mismatch is reported.
fn names_header_note(names_from_offline: bool, interface_differs: bool) -> Option<&'static str> {
    match (names_from_offline, interface_differs) {
        (true, _) => Some("names from offline"),
        (false, true) => Some("interface differs: no names applied"),
        (false, false) => None,
    }
}

/// A new comparison (another project, or the loading state of a fresh compare) starts with
/// no old status line hanging under it.
fn clears_status_for(same: bool, state: &State) -> bool {
    !same || matches!(state, State::Loading)
}

/// A click on a row takes the focus out of Search: the filter stays, the next key is a
/// window key (for example M) again.
fn leave_search(search_open: &mut bool, select_all: &mut bool) {
    *search_open = false;
    *select_all = false;
}

/// Ctrl+A inside Search: true when it selected the field's whole text.
fn search_control_key(key: &str, search_open: bool, select_all: &mut bool) -> bool {
    if search_open && key == "a" {
        *select_all = true;
        return true;
    }
    false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SearchEdit {
    None,
    Changed,
    Close,
}

/// Edits the search text: Esc clears and closes, Backspace deletes the selection or one
/// character, any other printable character (including `/`) is typed, replacing a selection.
fn search_text_action(
    search: &mut String,
    select_all: &mut bool,
    key: &str,
    ch: Option<char>,
) -> SearchEdit {
    match key {
        "escape" => {
            search.clear();
            *select_all = false;
            SearchEdit::Close
        }
        "backspace" => {
            if *select_all {
                *select_all = false;
                if search.is_empty() {
                    SearchEdit::None
                } else {
                    search.clear();
                    SearchEdit::Changed
                }
            } else if search.pop().is_some() {
                SearchEdit::Changed
            } else {
                SearchEdit::None
            }
        }
        _ => {
            if let Some(ch) = ch {
                if *select_all {
                    search.clear();
                    *select_all = false;
                }
                search.push(ch);
                SearchEdit::Changed
            } else {
                SearchEdit::None
            }
        }
    }
}

/// A typed character from a keystroke (`key_char`, else a one-character key), with Ctrl/Alt/Win
/// held giving none.
fn typed_char(k: &Keystroke) -> Option<char> {
    let m = &k.modifiers;
    if m.control || m.alt || m.platform {
        return None;
    }
    if let Some(text) = &k.key_char {
        return text.chars().next();
    }
    let mut chars = k.key.chars();
    let c = chars.next()?;
    (chars.next().is_none()).then_some(c)
}

/// The row indices of differing code lines (not comment-only lines) in a side-by-side diff.
fn changed_rows(lines: &[Line]) -> Vec<usize> {
    lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| {
            matches!(
                l,
                Line::Pair {
                    differs: true,
                    comment_only: false,
                    ..
                }
            )
            .then_some(i)
        })
        .collect()
}

/// The first row of each hunk (a run of consecutive differing code rows), for N/P.
fn change_hunks(lines: &[Line]) -> Vec<usize> {
    let mut hunks = Vec::new();
    let mut previous: Option<usize> = None;
    for row in changed_rows(lines) {
        if previous.is_none_or(|p| row > p + 1) {
            hunks.push(row);
        }
        previous = Some(row);
    }
    hunks
}

/// The diff header's counts: `K differences (M lines)`, or that only comments differ; `ignored`:
/// the differing comments are not shown.
fn diff_header(hunks: usize, lines: usize, comment_changed: bool, ignored: bool) -> String {
    if hunks == 0 {
        return if comment_changed {
            "only comments differ"
        } else {
            "no differences"
        }
        .into();
    }
    let dw = if hunks == 1 {
        "difference"
    } else {
        "differences"
    };
    let lw = if lines == 1 { "line" } else { "lines" };
    let note = if comment_changed && ignored {
        " · comments ignored"
    } else {
        ""
    };
    format!("{hunks} {dw} ({lines} {lw}){note}")
}

/// Next/previous differing row after `current` (or first/last when none), wrapping around.
fn step_change(changes: &[usize], current: Option<usize>, forward: bool) -> Option<usize> {
    if changes.is_empty() {
        return None;
    }
    Some(if forward {
        changes
            .iter()
            .copied()
            .find(|&i| current.is_none_or(|c| i > c))
            .unwrap_or(changes[0])
    } else {
        changes
            .iter()
            .rev()
            .copied()
            .find(|&i| current.is_none_or(|c| i < c))
            .unwrap_or(*changes.last().unwrap_or(&0))
    })
}

#[cfg(test)]
mod tests;
