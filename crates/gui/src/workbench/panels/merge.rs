//! The Merge view drawn in the Workbench: the store's offline project against
//! the upload, block by block, with the buttons of `merge set` / `merge unset`
//! and the commands `merge build` and `merge report`. Reading and writing run
//! on the background executor, the commands as processes of their own; the
//! model is `workbench::merge`.

use crate::guide::JobKind;
use crate::process::cli_binary;
use crate::summary::Reading;
use crate::sys::daemon::{
    self,
    manager::{Offer, offline_offers},
};
use crate::tree::highlight::{Lang, code_editor};
use crate::workbench::job::Job;
use crate::workbench::merge::{
    Action, MergeState, Tone, actions, build_args, build_refusal, conflict_lines, counts,
    decision_text, differs_text, groups, import_args, import_hint, is_open, marked, reason,
    report_path, side_text, stl_of,
};
use crate::workbench::widgets::{heading, muted, progress_bar, section};
use crate::workbench::{View, Workbench};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Editor,
    resizable::{h_resizable, resizable_panel},
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use sclbench_cli::project::merge::{
    Decide, set_decisions, unset_decisions,
    view::{BlockState, MergeView, view as merge_view},
};
use sclbench_cli::project::reconcile::Kind;
use sclbench_db::OriginalKind;
use std::path::PathBuf;
use std::sync::Arc;

const NAME_WIDTH: f32 = 90.;
const SIDE_WIDTH: f32 = 230.;
const DIFFERS_WIDTH: f32 = 170.;
const DECISION_WIDTH: f32 = 170.;
const STL_HEIGHT: f32 = 360.;

impl Workbench {
    pub fn merge_state(window: &mut Window, cx: &mut Context<Workbench>) -> MergeState {
        MergeState {
            view: None,
            loading: false,
            error: None,
            selected: None,
            toggled: Default::default(),
            busy: None,
            message: None,
            built: None,
            job: None,
            offline_text: code_editor(Lang::Stl, window, cx),
            upload_text: code_editor(Lang::Stl, window, cx),
            task: None,
            watch: None,
        }
    }

    /// Whether the store holds an offline project: the Merge view is shown
    /// only then, as read by the summary.
    pub(crate) fn holds_offline(&self) -> bool {
        matches!(&self.summary.reading, Reading::Ready(report)
            if report.originals.iter().any(|o| o.kind == OriginalKind::Step7Offline))
    }

    pub fn merge_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        Button::new("view-merge")
            .label("Merge")
            .ghost()
            .small()
            .selected(self.view == View::Merge)
            .on_click(cx.listener(|this, _, window, cx| {
                this.show_view(View::Merge, window, cx);
                this.read_merge(window, cx);
            }))
    }

    /// Reads the merge on a background thread; the table read before stays
    /// on screen meanwhile.
    pub fn read_merge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.merge.busy.is_some() {
            return;
        }
        let store = self.project.path.clone();
        self.merge.loading = true;
        self.merge.task = Some(cx.spawn_in(window, async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async move { merge_view(&store).map_err(|f| f.message()) })
                .await;
            this.update_in(cx, |this, window, cx| this.merged(Ok(()), read, window, cx))
                .ok();
        }));
        cx.notify();
    }

    /// Takes a change's outcome and the merge read after it.
    fn merged(
        &mut self,
        changed: Result<(), String>,
        read: Result<MergeView, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.merge.loading = false;
        self.merge.busy = None;
        self.merge.error = changed.err();
        match read {
            Ok(view) => self.merge.view = Some(Arc::new(view)),
            Err(error) => self.merge.error = Some(error),
        }
        self.show_merge_stl(window, cx);
        cx.notify();
    }

    /// One button of a row: `merge set` or `merge unset` for the block, then
    /// the table read again; one change at a time.
    fn merge_act(
        &mut self,
        block: String,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.merge.busy.is_some() {
            return;
        }
        let store = self.project.path.clone();
        self.merge.busy = Some(format!("{} for {block} ...", action.label()));
        self.merge.error = None;
        self.merge.task = Some(cx.spawn_in(window, async move |this, cx| {
            let (changed, read) = cx
                .background_executor()
                .spawn(async move {
                    let blocks = [block];
                    let changed = match action {
                        Action::Take(choice) => {
                            let ask = Decide {
                                choice,
                                blocks: &blocks,
                                reason: "",
                                folder: None,
                                offline_folder: None,
                            };
                            set_decisions(&store, &ask, |_| Ok(()))
                        }
                        Action::Undo => unset_decisions(&store, &blocks, None, None, |_, _| Ok(())),
                    };
                    let read = merge_view(&store).map_err(|f| f.message());
                    (changed.map_err(|f| f.message()), read)
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.merged(changed, read, window, cx)
            })
            .ok();
        }));
        cx.notify();
    }

    fn select_merge_block(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.merge.selected = Some(name);
        self.show_merge_stl(window, cx);
        cx.notify();
    }

    fn selected_merge_block(&self) -> Option<&BlockState> {
        let name = self.merge.selected.as_ref()?;
        let view = self.merge.view.as_ref()?;
        view.blocks.iter().find(|b| &b.block == name)
    }

    /// The selected block's two STL texts into the editors.
    fn show_merge_stl(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (offline, upload) = match self.selected_merge_block().and_then(stl_of) {
            Some((o, u)) => (o.to_owned(), u.to_owned()),
            None => (String::new(), String::new()),
        };
        for (editor, text) in [
            (self.merge.offline_text.clone(), offline),
            (self.merge.upload_text.clone(), upload),
        ] {
            editor.update(cx, |editor, cx| editor.set_value(text, window, cx));
        }
    }
}

impl Workbench {
    /// Build merged sources...: the folder picked, then `merge build` to it.
    fn build_merge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.project.path.clone();
        self.pick_folder(window, cx, move |this, out, window, cx| {
            this.start_merge_job(JobKind::MergeBuild, build_args(&store, &out), window, cx);
            this.merge.built = Some(out);
        });
    }

    /// Import offline project...: the folder picked, then `import --role offline`.
    pub(crate) fn import_offline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.project.path.clone();
        self.pick_folder(window, cx, move |this, dir, window, cx| {
            this.start_merge_job(
                JobKind::OfflineImport,
                import_args(&dir, &store),
                window,
                cx,
            );
        });
    }

    /// Use project open in SIMATIC Manager (step 1's offline section, the summary's line): that
    /// folder imported as the offline project.
    pub(crate) fn import_offline_at(
        &mut self,
        dir: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.merge.job.is_some() {
            return;
        }
        let store = self.project.path.clone();
        self.start_merge_job(
            JobKind::OfflineImport,
            import_args(&dir, &store),
            window,
            cx,
        );
    }

    fn pick_folder(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, PathBuf, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.merge.job.is_some() {
            return;
        }
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        self.merge.watch = Some(cx.spawn_in(window, async move |this, cx| {
            let chosen = match picked.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(error)) => {
                    this.update(cx, |this, cx| {
                        this.merge.message = Some(format!("no folder dialog here ({error})"));
                        cx.notify();
                    })
                    .ok();
                    None
                }
                _ => None,
            };
            if let Some(dir) = chosen {
                this.update_in(cx, |this, window, cx| then(this, dir, window, cx))
                    .ok();
            }
        }));
    }

    fn start_merge_job(
        &mut self,
        kind: JobKind,
        args: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let job = match Job::start(kind, &cli_binary(), &args) {
            Ok(job) => job,
            Err(error) => {
                self.merge.message = Some(format!("cannot start sclbench: {error}"));
                return cx.notify();
            }
        };
        let watch = job.watch();
        self.merge.job = Some(job);
        self.merge.message = None;
        self.merge.watch = Some(watch.follow(window, cx, Self::merge_job_ended));
        cx.notify();
    }

    fn merge_job_ended(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(job) = self.merge.job.take() else {
            return;
        };
        let end = job.end();
        let what = match end.kind {
            JobKind::OfflineImport => "Offline project imported",
            _ => "Merged sources written",
        };
        let tail = end.broken.clone().unwrap_or_else(|| end.last_lines(6));
        self.merge.message = Some(match (end.ok, end.cancelled) {
            (true, _) => format!("{what}.\n{tail}"),
            (false, true) => "Cancelled.".to_owned(),
            (false, false) => format!("Failed:\n{tail}"),
        });
        if !end.ok || end.kind != JobKind::MergeBuild {
            self.merge.built = None;
        }
        if end.kind == JobKind::OfflineImport && end.ok {
            // the Merge button follows the summary's originals
            self.read_summary(cx);
            self.read_merge(window, cx);
        }
        cx.notify();
    }

    /// Open report: `merge report` into the work folder, then opened.
    fn open_merge_report(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.project.path.clone();
        let path = report_path(&self.work_dir(cx));
        self.merge.message = Some("writing the report ...".into());
        self.merge.watch = Some(cx.spawn_in(window, async move |this, cx| {
            let done = cx
                .background_executor()
                .spawn(async move {
                    if let Some(dir) = path.parent() {
                        std::fs::create_dir_all(dir)
                            .map_err(|e| format!("{}: {e}", dir.display()))?;
                    }
                    sclbench_cli::report::reconcile::run_store(&store, &path, None, None)
                        .map_err(|f| f.message())?;
                    let opened = crate::platform::open_path(&path);
                    Ok::<_, String>((path, opened))
                })
                .await;
            this.update(cx, |this, cx| {
                this.merge.message = Some(match done {
                    Ok((path, opened)) => match crate::platform::open_note(&path, &opened) {
                        Some(note) => format!("Report: {} ({note})", path.display()),
                        None => format!("Report: {}", path.display()),
                    },
                    Err(error) => format!("Report failed: {error}"),
                });
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}

impl Workbench {
    pub fn render_merge(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(view) = self.merge.view.clone() else {
            let line = match &self.merge.error {
                Some(error) => div().text_color(cx.theme().danger).child(error.clone()),
                None => muted("reading the merge ...", cx),
            };
            return v_flex().size_full().p_4().child(line);
        };
        let stl = self.selected_merge_block().and_then(stl_of).is_some();
        v_flex()
            .size_full()
            .child(self.merge_header(&view, cx))
            .children(self.merge_conflicts(&view, cx))
            .child(
                div()
                    .id("merge-table")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_3()
                    .child(self.merge_table(&view, cx)),
            )
            .when(stl, |col| col.child(self.merge_stl(&view, cx)))
    }

    fn merge_header(&self, view: &MergeView, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (danger, muted_color, border) = (theme.danger, theme.muted_foreground, theme.border);
        let c = counts(view);
        let refusal = build_refusal(view);
        let busy = self.merge.busy.is_some() || self.merge.job.is_some();
        let line = format!(
            "decided {}, undecided {}, stale {}, conflicts {}, ready {}",
            c.decided,
            c.undecided,
            c.stale,
            c.conflicts,
            refusal.is_none()
        );
        let buttons = self.merge_header_buttons(refusal.as_deref(), busy, cx);
        let state = match (&self.merge.busy, self.merge.loading) {
            (Some(busy), _) => Some(busy.clone()),
            (None, true) => Some("reading".to_owned()),
            (None, false) => None,
        };
        v_flex()
            .gap_1()
            .p_3()
            .border_b_1()
            .border_color(border)
            .child(heading(
                format!(
                    "Merge: {} (offline) vs {} (upload)",
                    view.offline_label, view.upload_label
                ),
                cx,
            ))
            .child(
                h_flex()
                    .gap_4()
                    .text_sm()
                    .child(line)
                    .children(state.map(|s| {
                        // a merge build or the reading: an indeterminate bar beside its words
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(progress_bar("merge-busy", None).w(px(120.)))
                            .child(div().text_color(muted_color).child(s))
                    })),
            )
            .child(buttons)
            .when(!view.unreferenced_upload.is_empty(), |col| {
                col.child(muted(
                    format!(
                        "added from upload, unreferenced in the merged project: {}",
                        view.unreferenced_upload.join(", ")
                    ),
                    cx,
                ))
            })
            .children(
                (self.merge.error.clone()).map(|e| div().text_sm().text_color(danger).child(e)),
            )
            .children(
                (self.merge.message.clone()).map(|m| div().text_sm().whitespace_normal().child(m)),
            )
    }

    fn merge_header_buttons(
        &self,
        refusal: Option<&str>,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let build_label = match (refusal, &self.merge.job) {
            (_, Some(job)) if job.kind == JobKind::MergeBuild => "Building ...".to_owned(),
            (Some(why), _) => why.to_owned(),
            (None, _) => "Build merged sources...".to_owned(),
        };
        let mut buttons = h_flex()
            .gap_2()
            .child(
                Button::new("merge-refresh")
                    .label("Refresh")
                    .small()
                    .ghost()
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, window, cx| this.read_merge(window, cx))),
            )
            .child(
                Button::new("merge-report")
                    .label("Open report")
                    .small()
                    .ghost()
                    .on_click(
                        cx.listener(|this, _, window, cx| this.open_merge_report(window, cx)),
                    ),
            )
            .child(
                Button::new("merge-build")
                    .label(build_label)
                    .small()
                    .primary()
                    .disabled(busy || refusal.is_some())
                    .on_click(cx.listener(|this, _, window, cx| this.build_merge(window, cx))),
            );
        if let Some(dir) = self
            .merge
            .built
            .clone()
            .filter(|_| self.merge.job.is_none())
        {
            buttons = buttons.child(
                Button::new("merge-open-built")
                    .label("Open folder")
                    .small()
                    .ghost()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Err(error) = crate::platform::open_path(&dir) {
                            this.merge.message = Some(error);
                            cx.notify();
                        }
                    })),
            );
        }
        buttons
    }

    fn merge_conflicts(&self, view: &MergeView, cx: &mut Context<Self>) -> Option<Div> {
        let lines = conflict_lines(view);
        if lines.is_empty() {
            return None;
        }
        let (danger, muted_color) = (cx.theme().danger, cx.theme().muted_foreground);
        let rows = lines.into_iter().map(|line| {
            v_flex()
                .text_sm()
                .child(div().text_color(danger).child(line.problem))
                .when(!line.fix.is_empty(), |col| {
                    col.child(
                        div()
                            .pl_4()
                            .text_color(muted_color)
                            .child(format!("fix: {}", line.fix)),
                    )
                })
        });
        Some(
            div().px_3().pt_3().child(
                section(&format!("Conflicts ({})", view.conflicts.len()), cx).children(rows),
            ),
        )
    }

    fn merge_table(&self, view: &MergeView, cx: &mut Context<Self>) -> Div {
        let mut table = v_flex().gap_1().child(self.merge_columns(cx));
        for group in groups(view) {
            let open = is_open(group.kind, &self.merge.toggled);
            table = table.child(self.merge_group_head(group.kind, group.rows.len(), open, cx));
            if open {
                for ix in group.rows {
                    table = table.child(self.merge_row(ix, &view.blocks[ix], cx));
                }
            }
        }
        table
    }

    fn merge_columns(&self, cx: &App) -> Div {
        let cell = |w: f32, text: &'static str| div().w(px(w)).flex_none().child(text);
        h_flex()
            .gap_2()
            .px_2()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(cell(NAME_WIDTH, "Block"))
            .child(cell(
                SIDE_WIDTH,
                "Offline: language, sizes, code / interface date",
            ))
            .child(cell(SIDE_WIDTH, "Upload"))
            .child(cell(DIFFERS_WIDTH, "Differs"))
            .child(cell(DECISION_WIDTH, "Decision"))
            .child(div().flex_1().child("Take"))
    }

    fn merge_group_head(
        &self,
        kind: Kind,
        count: usize,
        open: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let arrow = match open {
            true => "\u{25be}",
            false => "\u{25b8}",
        };
        div()
            .id(SharedString::from(format!("merge-group-{}", kind.key())))
            .mt_2()
            .px_2()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .text_color(cx.theme().primary)
            .hover(|d| d.bg(cx.theme().accent))
            .child(format!("{arrow} {} ({count})", kind.label()))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.merge.toggled.remove(&kind) {
                    this.merge.toggled.insert(kind);
                }
                cx.notify();
            }))
    }

    fn merge_row(&self, ix: usize, block: &BlockState, cx: &mut Context<Self>) -> AnyElement {
        let buttons = self.merge_row_buttons(ix, block, cx);
        let theme = cx.theme();
        let (tone, text) = decision_text(&block.decision);
        let tone = match tone {
            Tone::Ok => theme.success,
            Tone::Muted => theme.muted_foreground,
            Tone::Warn => theme.warning,
            Tone::Fail => theme.danger,
        };
        let selected = self.merge.selected.as_deref() == Some(block.block.as_str());
        let differs = differs_text(block);
        let side = |text: String| {
            div()
                .w(px(SIDE_WIDTH))
                .flex_none()
                .text_xs()
                .font_family("monospace")
                .child(text)
        };
        let name = block.block.clone();
        h_flex()
            .id(("merge-row", ix))
            .gap_2()
            .px_2()
            .py_1()
            .rounded_md()
            .text_sm()
            .cursor_pointer()
            .when(selected, |row| row.bg(theme.accent))
            .hover(|d| d.bg(theme.accent))
            .child(
                div()
                    .w(px(NAME_WIDTH))
                    .flex_none()
                    .font_family("monospace")
                    .child(block.block.clone()),
            )
            .child(side(side_text(block.offline.as_ref())))
            .child(side(side_text(block.upload.as_ref())))
            .child(
                div()
                    .w(px(DIFFERS_WIDTH))
                    .flex_none()
                    .text_xs()
                    .child(differs),
            )
            .child(
                v_flex()
                    .w(px(DECISION_WIDTH))
                    .flex_none()
                    .child(div().text_color(tone).child(text))
                    .when(!reason(&block.decision).is_empty(), |col| {
                        col.child(muted(reason(&block.decision).to_owned(), cx))
                    }),
            )
            .child(h_flex().flex_1().gap_1().flex_wrap().children(buttons))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select_merge_block(name.clone(), window, cx)
            }))
            .into_any_element()
    }

    fn merge_row_buttons(
        &self,
        ix: usize,
        block: &BlockState,
        cx: &mut Context<Self>,
    ) -> Vec<Button> {
        let busy = self.merge.busy.is_some();
        let mark = marked(&block.decision);
        actions(block)
            .into_iter()
            .enumerate()
            .map(|(n, action)| {
                let name = block.block.clone();
                Button::new(("merge-act", ix * 8 + n))
                    .label(action.label())
                    .xsmall()
                    .ghost()
                    .selected(matches!(action, Action::Take(c) if Some(c) == mark))
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.merge_act(name.clone(), action, window, cx)
                    }))
            })
            .collect()
    }

    /// Both STL texts of the selected block side by side, as `merge report`
    /// shows them.
    fn merge_stl(&self, view: &MergeView, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let name = self.merge.selected.clone().unwrap_or_default();
        let pane = |title: String, editor| {
            v_flex()
                .size_full()
                .child(
                    div()
                        .px_2()
                        .py_1()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(title),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(Editor::new(editor).readonly(true).h_full()),
                )
        };
        div()
            .h(px(STL_HEIGHT))
            .flex_none()
            .border_t_1()
            .border_color(theme.border)
            .child(
                h_resizable("merge-stl")
                    .child(resizable_panel().child(pane(
                        format!("{name} offline ({})", view.offline_label),
                        &self.merge.offline_text,
                    )))
                    .child(resizable_panel().child(pane(
                        format!("{name} upload ({})", view.upload_label),
                        &self.merge.upload_text,
                    ))),
            )
    }

    /// Use project open in SIMATIC Manager as the offline project: each project open there but
    /// this one's original and its working copies. Nothing on Linux.
    pub(crate) fn manager_offline(&self, running: bool, cx: &mut Context<Self>) -> Vec<Div> {
        let Some(seen) = daemon::seen(cx) else {
            return Vec::new();
        };
        let original = self.original_folder();
        let offers = offline_offers(seen, &self.project.path, original.as_deref());
        offers
            .into_iter()
            .map(|offer| self.offline_row(offer, running, cx))
            .collect()
    }

    fn offline_row(&self, offer: Offer, running: bool, cx: &mut Context<Self>) -> Div {
        let folder = PathBuf::from(&offer.place);
        let lines = offer.lines.into_iter().map(|l| muted(l, cx));
        v_flex()
            .gap_1()
            .child(
                h_flex().child(
                    Button::new(("guide-offline-manager", offer.index))
                        .label(format!(
                            "Use project open in SIMATIC Manager: {}",
                            offer.name
                        ))
                        .small()
                        .disabled(running)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.import_offline_at(folder.clone(), window, cx)
                        })),
                ),
            )
            .children(lines)
    }

    /// The summary's line for a store without an offline project: the
    /// command, and a button that runs it on a picked folder.
    pub(crate) fn offline_hint(&self, cx: &mut Context<Self>) -> Option<Div> {
        let no_offline = matches!(&self.summary.reading, Reading::Ready(report)
            if !report.originals.is_empty()
                && !report.originals.iter().any(|o| o.kind == OriginalKind::Step7Offline));
        if !no_offline {
            return None;
        }
        let running = self.merge.job.is_some();
        Some(
            v_flex()
                .gap_1()
                .child(muted(import_hint(&self.project.path), cx))
                .children(self.manager_offline(running, cx))
                .child(
                    h_flex().child(
                        Button::new("import-offline")
                            .label(match running {
                                true => "Importing ...",
                                false => "Import offline project...",
                            })
                            .small()
                            .ghost()
                            .disabled(running)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.import_offline(window, cx)),
                            ),
                    ),
                )
                .children(
                    (self.merge.message.clone())
                        .map(|m| div().text_sm().whitespace_normal().child(m)),
                ),
        )
    }
}
