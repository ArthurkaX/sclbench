//! The window's root: the welcome screen without a project, the Workbench
//! (guide or expert views) with one. Opening and switching projects happen
//! here, without a restart.

use super::job::Job;
use super::widgets::muted;
use super::{BlockKey, Workbench};
use crate::guide::JobKind;
use crate::guide::Mode;
use crate::guide::ShellRequest;
use crate::guide::open::{self, Plan};
use crate::process::cli_binary;
use crate::settings::{self, Settings};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use sclbench_cli::project::view::ProjectView;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// A STEP 7 folder whose project file goes where the user says.
struct Asking {
    folder: PathBuf,
    path: Entity<InputState>,
}

pub struct Shell {
    workbench: Option<Entity<Workbench>>,
    path: Entity<InputState>,
    asking: Option<Asking>,
    /// The project file being created, and where it goes.
    import: Option<(Job, PathBuf)>,
    /// The project file being opened.
    opening: Option<PathBuf>,
    message: Option<String>,
    recent: Vec<PathBuf>,
    _workbench_events: Option<Subscription>,
    _path_events: Subscription,
    tasks: Vec<Task<()>>,
}

impl Shell {
    /// The welcome screen.
    pub fn welcome(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let path = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("or type the path of a STEP 7 project folder or a .sclb")
        });
        let path_events = cx.subscribe_in(&path, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.open_typed(window, cx);
            }
        });
        window.set_window_title("sclbench");
        Shell {
            workbench: None,
            path,
            asking: None,
            import: None,
            opening: None,
            message: None,
            recent: settings::recent(),
            _workbench_events: None,
            _path_events: path_events,
            tasks: Vec::new(),
        }
    }

    /// A project given on the command line: the Workbench, as before the guide.
    pub fn with_project(
        project: Arc<ProjectView>,
        first: Option<BlockKey>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut shell = Shell::welcome(window, cx);
        shell.show(project, first, Mode::Workbench, window, cx);
        shell
    }

    fn show(
        &mut self,
        project: Arc<ProjectView>,
        first: Option<BlockKey>,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let store = project.path.clone();
        if project.keeps_names()
            && let Err(error) = settings::add_recent(&store)
        {
            eprintln!("recent projects not saved: {error}");
        }
        let title = store
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        window.set_window_title(&format!("{title} - sclbench"));
        let settings = Settings::load();
        let workbench = cx.new(|cx| Workbench::new(project, first, settings, mode, window, cx));
        self._workbench_events = Some(cx.subscribe_in(&workbench, window, Self::on_request));
        self.workbench = Some(workbench);
        self.opening = None;
        self.message = None;
        self.clear_path(window, cx);
        cx.notify();
    }

    /// The typed path of an earlier visit does not wait on the welcome
    /// screen when the project it named is open, or was closed.
    fn clear_path(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.path
            .update(cx, |input, cx| input.set_value("", window, cx));
    }

    fn on_request(
        &mut self,
        _: &Entity<Workbench>,
        request: &ShellRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // the Workbench goes, and with it whatever it ran (each stops its
        // own commands when dropped)
        self.workbench = None;
        self._workbench_events = None;
        self.recent = settings::recent();
        window.set_window_title("sclbench");
        self.clear_path(window, cx);
        if let ShellRequest::Open(path) = request {
            self.go(path.clone(), window, cx);
        }
        cx.notify();
    }

    fn open_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.path.read(cx).value().trim().to_owned();
        if !typed.is_empty() {
            self.go(crate::platform::expand_home(&typed), window, cx);
        }
    }

    /// Opens `path` after its plan: a project file at once, a STEP 7
    /// folder through its project file.
    fn go(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.import.is_some() || self.opening.is_some() {
            return;
        }
        let path = sclbench_cli::project::platform::canonicalize(&path).unwrap_or(path);
        self.message = None;
        self.asking = None;
        match open::plan(&path) {
            Ok(plan) => self.follow(plan, window, cx),
            Err(why) => self.message = Some(why),
        }
        cx.notify();
    }

    fn follow(&mut self, plan: Plan, window: &mut Window, cx: &mut Context<Self>) {
        match plan {
            Plan::Open(store) => self.open_store(store, window, cx),
            Plan::Import { store, args } => self.import(store, args, window, cx),
            Plan::AskLocation { folder, suggested } => {
                let text = suggested.display().to_string();
                let path = cx.new(|cx| {
                    let mut input = InputState::new(window, cx);
                    input.set_value(text, window, cx);
                    input
                });
                self.message = Some(format!(
                    "The folder beside {} cannot be written: choose where the project file goes.",
                    folder.display()
                ));
                self.asking = Some(Asking { folder, path });
            }
        }
    }

    /// Reads the project on a background thread, then shows its guide.
    fn open_store(&mut self, store: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.opening = Some(store.clone());
        let task = cx.spawn_in(window, async move |this, cx| {
            let path = store.clone();
            let opened = cx
                .background_executor()
                .spawn(async move { ProjectView::open(&path) })
                .await;
            this.update_in(cx, |this, window, cx| match opened {
                Ok(project) => this.show(Arc::new(project), None, Mode::Guide, window, cx),
                Err(error) => {
                    this.opening = None;
                    this.message = Some(format!("{}: {error}", store.display()));
                    if !store.exists() {
                        let _ = settings::forget_recent(&store);
                        this.recent = settings::recent();
                    }
                    cx.notify();
                }
            })
            .ok();
        });
        self.tasks.push(task);
        cx.notify();
    }

    /// `sclbench import --step7 FOLDER STORE` (`args`), then the store opens.
    fn import(
        &mut self,
        store: PathBuf,
        args: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let job = match Job::start(JobKind::Import, &cli_binary(), &args) {
            Ok(job) => job,
            Err(error) => {
                self.message = Some(format!("cannot start sclbench: {error}"));
                return;
            }
        };
        let watch = job.watch();
        self.import = Some((job, store));
        let task = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
                let running = watch.running();
                let alive = this.update_in(cx, |this, window, cx| match running {
                    true => cx.notify(),
                    false => this.imported(window, cx),
                });
                if !running || alive.is_err() {
                    return;
                }
            }
        });
        self.tasks.push(task);
    }

    fn imported(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((job, store)) = self.import.take() else {
            return;
        };
        match job.ended() {
            Some(end) if end.ok => self.open_store(store, window, cx),
            Some(end) if end.cancelled => self.message = Some("cancelled".into()),
            end => {
                let output = end.map(|e| e.output).unwrap_or_default();
                let tail = crate::naming_run::tail(&output, 6).join("\n");
                self.message = Some(format!("The project file was not created:\n{tail}"));
            }
        }
        cx.notify();
    }

    fn browse(&mut self, directories: bool, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: !directories,
            directories,
            multiple: false,
            prompt: Some("Open".into()),
        });
        let task = cx.spawn_in(window, async move |this, cx| {
            let chosen = match picked.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(error)) => {
                    let why = format!("no file dialog here ({error}): type the path instead");
                    this.update(cx, |this, cx| {
                        this.message = Some(why);
                        cx.notify();
                    })
                    .ok();
                    None
                }
                _ => None,
            };
            if let Some(path) = chosen {
                this.update_in(cx, |this, window, cx| this.go(path, window, cx))
                    .ok();
            }
        });
        self.tasks.push(task);
    }

    /// Change location...: the system's save dialog for the project file.
    fn choose_location(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asking) = &self.asking else {
            return;
        };
        let typed = PathBuf::from(asking.path.read(cx).value().trim());
        let dir = typed.parent().map(Path::to_path_buf).unwrap_or_default();
        let name = typed.file_name().map(|n| n.to_string_lossy().into_owned());
        let picked = cx.prompt_for_new_path(&dir, name.as_deref());
        let field = asking.path.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(path))) = picked.await {
                this.update_in(cx, |_, window, cx| {
                    field.update(cx, |input, cx| {
                        input.set_value(path.display().to_string(), window, cx)
                    })
                })
                .ok();
            }
        });
        self.tasks.push(task);
    }

    fn create_at(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asking) = &self.asking else {
            return;
        };
        let store = PathBuf::from(asking.path.read(cx).value().trim());
        match open::plan_at(&asking.folder, &store) {
            Ok(plan) => {
                self.asking = None;
                self.message = None;
                self.follow(plan, window, cx);
            }
            Err(why) => self.message = Some(why),
        }
        cx.notify();
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(workbench) = &self.workbench {
            return div()
                .size_full()
                .child(workbench.clone())
                .into_any_element();
        }
        let theme = cx.theme();
        div()
            .id("welcome")
            .size_full()
            .overflow_y_scroll()
            .bg(theme.background)
            .text_color(theme.foreground)
            .flex()
            .justify_center()
            .child(self.render_welcome(cx))
            .into_any_element()
    }
}

impl Shell {
    /// The two dialog buttons and the field for a typed path.
    fn render_open_buttons(&self, busy: bool, cx: &mut Context<Self>) -> Div {
        v_flex()
            .gap_4()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("open-step7")
                            .label("Open STEP 7 project...")
                            .primary()
                            .disabled(busy)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.browse(true, window, cx)),
                            ),
                    )
                    .child(
                        Button::new("open-sclb")
                            .label("Open .sclb...")
                            .disabled(busy)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.browse(false, window, cx)),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.path).small()),
                    )
                    .child(
                        Button::new("open-typed")
                            .label("Open")
                            .small()
                            .disabled(busy)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_typed(window, cx)),
                            ),
                    ),
            )
    }

    fn render_welcome(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (border, muted_color) = (theme.border, theme.muted_foreground);
        // asking where the file goes is a question, not a failure
        let message_color = match self.asking {
            Some(_) => theme.warning,
            None => theme.danger,
        };
        let busy = self.import.is_some() || self.opening.is_some();
        let recent: Vec<_> = self
            .recent
            .iter()
            .enumerate()
            .map(|(i, store)| recent_row(i, store.clone(), busy, cx))
            .collect();
        v_flex()
            .w(px(640.))
            .max_w_full()
            .px_4()
            .py(px(48.))
            .gap_4()
            .child(div().text_2xl().child("sclbench"))
            .child(muted(
                "From a STEP 7 project to readable SCL with names, and back into STEP 7. The \
                 original project is never changed.",
                cx,
            ))
            .child(self.render_open_buttons(busy, cx))
            .children(self.render_progress(cx))
            .when_some(self.message.clone(), |col, message| {
                col.child(
                    div()
                        .text_sm()
                        .text_color(message_color)
                        .whitespace_normal()
                        .child(message),
                )
            })
            .children(self.render_asking(cx))
            .child(
                v_flex()
                    .gap_1()
                    .pt_2()
                    .border_t_1()
                    .border_color(border)
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted_color)
                            .child("Recent projects"),
                    )
                    .when(self.recent.is_empty(), |col| {
                        col.child(muted("none yet", cx))
                    })
                    .children(recent),
            )
    }

    fn render_progress(&self, cx: &mut Context<Self>) -> Option<Div> {
        if let Some((job, store)) = &self.import {
            let name = store
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            return Some(
                h_flex()
                    .gap_2()
                    .text_sm()
                    .child(format!(
                        "Creating the project file {name} ... {} s",
                        job.started.elapsed().as_secs()
                    ))
                    .child(
                        Button::new("import-cancel")
                            .label("Cancel")
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some((job, _)) = this.import.as_mut() {
                                    job.cancel();
                                }
                                cx.notify();
                            })),
                    ),
            );
        }
        let store = self.opening.as_ref()?;
        Some(
            div()
                .text_sm()
                .child(format!("Opening {} ...", store.display())),
        )
    }

    fn render_asking(&self, cx: &mut Context<Self>) -> Option<Div> {
        let asking = self.asking.as_ref()?;
        Some(
            h_flex()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Input::new(&asking.path).small()),
                )
                .child(
                    Button::new("change-location")
                        .label("Change location...")
                        .small()
                        .on_click(
                            cx.listener(|this, _, window, cx| this.choose_location(window, cx)),
                        ),
                )
                .child(
                    Button::new("create-here")
                        .label("Create")
                        .primary()
                        .small()
                        .on_click(cx.listener(|this, _, window, cx| this.create_at(window, cx))),
                ),
        )
    }
}

fn recent_row(i: usize, store: PathBuf, busy: bool, cx: &mut Context<Shell>) -> Stateful<Div> {
    let theme = cx.theme();
    let name = store
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let dir = store
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let gone = !store.is_file();
    h_flex()
        .id(("recent", i))
        .gap_3()
        .px_2()
        .py_1()
        .rounded_md()
        .text_sm()
        .when(!busy && !gone, |row| {
            row.cursor_pointer()
                .hover(|row| row.bg(theme.accent))
                .on_click(
                    cx.listener(move |this, _, window, cx| this.go(store.clone(), window, cx)),
                )
        })
        .child(div().flex_none().child(name))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(theme.muted_foreground)
                .child(match gone {
                    true => format!("{dir} (missing)"),
                    false => dir,
                }),
        )
}
