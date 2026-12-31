use super::done::{CompareDone, Done};
use super::menus::refresh;
use super::online::start_online;
use super::settings::open_path;
use super::*;
use crate::desktop::online_diff::{Report as OnlineReport, State as OnlineState, compare_block};

/// 9 Open in sclbench: sclbench-gui.exe on the linked `.sclb` (else the project folder), on the
/// block selected in the Manager; a GUI already running takes it over (its single instance).
fn open_in_gui(info: &ProjectInfo) -> Result<(), String> {
    const WHAT: &str = "Open in sclbench";
    let configured = with(|s| s.cfg.sclbench_gui.clone());
    let exe = partner::gui_exe(&configured, Path::new(&exe_dir()), &|p| p.is_file())?;
    let target = partner::open_target(info).ok_or("the window title gave no project folder")?;
    let args = target.args();
    log(&format!("{WHAT}: {} {}", exe.display(), args.join(" ")));
    std::process::Command::new(&exe)
        .args(&args)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("{}: {e}", exe.display()))
}

/// A run's start shown: the tray's state, the icon, its tip, a balloon; the channel's
/// subscribers told. A quiet run (the window's keep check) shows no balloon.
pub(super) fn begin_run(hwnd: HWND, live: &Live, what: &str, dir: &str, quiet: bool) {
    with(|s| {
        s.run = Some(live.clone());
        s.run_dir = Some(PathBuf::from(dir));
        s.run_started = Some(now_filetime());
        s.front_logged = None;
        s.stray_events = 0;
        s.last_result = None;
    });
    // the result's balloon comes at the end, a first export of a large project after a minute:
    // without a sign at the start the command looks ignored; the tip follows its progress
    set_tip(hwnd, &live.tip());
    unsafe { SetTimer(hwnd, TIP_TIMER, 1000, None) };
    set_icon(hwnd, true);
    if !quiet {
        balloon(
            hwnd,
            what,
            "started; the result follows in a message like this",
            false,
        );
    }
    serve::publish();
    // A run launched from the showing quick window stays in it: refresh its rows/note to the
    // running line. A run launched elsewhere (tray menu, F5 of a comparison window) leaves the
    // quick window as it was; the tray tip and balloon carry its progress.
    if changed() {
        refresh(false);
    }
}

#[derive(PartialEq, Eq)]
struct SeenStage {
    phase: String,
    done: Option<u64>,
    total: Option<u64>,
    item: Option<String>,
}

/// Sends a run's progress when its phase, count or item changes, until its meter finishes.
pub(super) fn watch_progress(run: String, meter: std::sync::Arc<progress::Meter>) {
    std::thread::spawn(move || {
        let mut last: Option<SeenStage> = None;
        loop {
            let r = meter.reading();
            if let Some(st) = r.stage {
                let current = SeenStage {
                    phase: st.phase.id().to_string(),
                    done: st.done.map(|d| d as u64),
                    total: st.total.map(|t| t as u64),
                    item: r.item.clone(),
                };
                if last.as_ref() != Some(&current) {
                    serve::send(&Event::Progress(Progress {
                        run: run.clone(),
                        phase: current.phase.clone(),
                        done: current.done,
                        total: current.total,
                        item: current.item.clone(),
                    }));
                    last = Some(current);
                }
            }
            if meter.is_finished() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    });
}

fn open_local(action: Action, dir: &str, cfg: &Config) -> bool {
    match action {
        Action::OpenSync => {
            let _ = std::fs::create_dir_all(dir);
            open_path(dir);
            true
        }
        Action::OpenGit => {
            let _ = std::fs::create_dir_all(dir);
            if cfg.git_program.is_empty() || !spawn_template(&cfg.git_program, &[("dir", dir)]) {
                open_path(dir);
            }
            true
        }
        _ => false,
    }
}

fn only_selected(info: &ProjectInfo) -> Option<Vec<Wanted>> {
    info.context.as_ref().and_then(|c| {
        let program = c.program.clone()?;
        let mut items: Vec<Wanted> = c
            .blocks
            .iter()
            .map(|b| Wanted::block(program.clone(), b))
            .collect();
        items.extend(c.sources.iter().map(|s| Wanted::source(program.clone(), s)));
        if c.symbols {
            items.push(Wanted::symbols(program.clone()));
        }
        Some(items)
    })
}

struct RunJob {
    target: usize,
    project: ProjectRef,
    action: Action,
    sync: SyncDir,
    setup: ComSetup,
    cfg: Config,
    review: Option<Review>,
    live: Live,
    only: Option<Vec<Wanted>>,
    what: String,
    message: Option<String>,
    manager: Option<isize>,
    taken: std::sync::mpsc::SyncSender<Result<(), String>>,
}

#[allow(clippy::too_many_arguments)]
fn run_action(
    sync: &SyncDir,
    project: &ProjectRef,
    action: Action,
    setup: ComSetup,
    cfg: &Config,
    review: Option<Review>,
    only: Option<&[Wanted]>,
    message: Option<&str>,
    held: Option<&sclbench_link::lock::Held>,
) -> Result<Report, String> {
    sync.prepare(project.path.as_deref().unwrap_or_default())?;
    let mut s7 = crate::step7::session::connect(setup, project.clone());
    match crate::sync::with_cleanup_guard(
        &WriteLock::system(),
        &Writer::new("s7daemon", &project.name),
        held,
        |held| {
            let gone = sync.clean_scratch(held);
            let names = if action.uses_step7() {
                s7.clean_temp_sources(&sync.scratch("cleanup"), held)
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            (gone, names)
        },
    ) {
        Ok((gone, names)) => {
            if !gone.is_empty() {
                log(&format!(
                    "removed {} leftover scratch item(s): {}",
                    gone.len(),
                    gone.join(", ")
                ));
            }
            if !names.is_empty() {
                log(&format!(
                    "removed leftover temporary source(s): {}",
                    names.join(", ")
                ));
            }
        }
        Err(skip) => log(&skip),
    }
    let s7 = s7.as_mut();
    let mut ask = Ask {
        diff: cfg.diff.clone(),
        scratch: sync.scratch("conflict"),
        owner_cancelled: false,
        project: project.name.clone(),
        review,
    };
    match action {
        Action::Import => ops::import(sync, project, s7, &WinGuard, &mut ask, false),
        Action::Export => ops::export_with_texts(sync, project, s7, &mut ask, None, cfg.texts),
        Action::ExportSelection => {
            ops::export_with_texts(sync, project, s7, &mut ask, only, cfg.texts)
        }
        Action::Compare => ops::compare(sync, project, s7),
        Action::Commit => {
            let default = format!("s7sync {}", stamp());
            let text = message.unwrap_or(default.as_str());
            ops::commit(sync, project, text)
        }
        Action::RecordEdits => Ok(ops::record_pending(sync, project)),
        Action::OpenGit | Action::OpenSync | Action::OpenSclbench | Action::OnlineCompare => {
            unreachable!()
        }
    }
}

fn spawn_run(job: RunJob) {
    let RunJob {
        target,
        project,
        action,
        sync,
        setup,
        cfg,
        review,
        live,
        only,
        what,
        message,
        manager,
        taken,
    } = job;
    std::thread::spawn(move || {
        // the session's one writer into STEP 7 (SPEC gint 3.4): taken and released on this
        // thread, as a Windows mutex belongs to the thread that took it
        let held = if action.uses_step7() {
            match WriteLock::system().take(&Writer::new("s7daemon", &project.name)) {
                Ok(held) => Some(held),
                Err(refused) => {
                    let _ = taken.send(Err(refused.to_string()));
                    return;
                }
            }
        } else {
            None
        };
        let _ = taken.send(Ok(()));
        let attached = progress::attach(live.meter.clone());
        let result = run_action(
            &sync,
            &project,
            action,
            setup,
            &cfg,
            review,
            only.as_deref(),
            message.as_deref(),
            held.as_ref(),
        );
        drop(held);
        let compare =
            (action == Action::Compare).then(|| compare_done(&sync, &project, manager, &result));
        post_result(&sync, target, Some(project.key()), what, result, compare);
        // the run's end after its WM_DONE is queued: a window that sees it ended and asks for its
        // model again (WM_REFRESH) gets one without the run
        drop(attached);
    });
}

fn post_result(
    sync: &SyncDir,
    target: usize,
    project: Option<String>,
    what: String,
    result: Result<Report, String>,
    compare: Option<CompareDone>,
) {
    let (open, result) = match result {
        Ok(r) => {
            let file = sync
                .scratch("reports")
                .join(format!("{}-{}.txt", r.action, stamp()));
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&file, r.text());
            let text = if r.ok {
                format!(
                    "{}{}",
                    r.summary,
                    if r.items.is_empty() {
                        ""
                    } else {
                        "\nClick for the report."
                    }
                )
            } else {
                format!("{}\nClick for the report.", r.failure_brief())
            };
            (
                Some(file.display().to_string()),
                if r.ok { Ok(text) } else { Err(text) },
            )
        }
        Err(e) => (None, Err(e)),
    };
    let event = Some(Finished {
        run: what.clone(),
        report: serde_json::json!({
            "ok": result.is_ok(),
            "summary": match &result {
                Ok(text) | Err(text) => text.clone(),
            },
        }),
    });
    let done = Box::new(Done {
        what,
        project,
        open,
        result,
        quiet: false,
        event,
        online: None,
        online_diff: None,
        online_restore: None,
        compare,
        tia: None,
    });
    unsafe { PostMessageW(target as HWND, WM_DONE, 0, Box::into_raw(done) as LPARAM) };
}

pub(super) fn start(
    hwnd: HWND,
    action: Action,
    info: &ProjectInfo,
    message: Option<&str>,
) -> Result<Option<String>, String> {
    if action == Action::OpenSclbench {
        open_in_gui(info)?;
        return Ok(None);
    }
    if action == Action::OnlineCompare {
        return start_online(hwnd, info);
    }
    let Some(dir) = info.sync.clone() else {
        return Err("no sync folder".into());
    };
    let project = info.project.clone();
    let (cfg, setup) = with(|s| (s.cfg.clone(), s.setup.clone()));
    let sclbench = partner::sclbench_exe(&cfg.sclbench, Path::new(&exe_dir()), &|p| p.is_file());
    let sync = SyncDir::new(Path::new(&dir), &cfg.git)
        .with_sclbench(sclbench)
        .with_originals(write::originals_root());
    if open_local(action, &dir, &cfg) {
        return Ok(None);
    }
    let what = format!("{} of {}", action.title(), project.name);
    let live = Live::new(&what);
    let (shown_live, shown_what) = (live.clone(), what.clone());
    // the selection's blocks/sources, for "only the selected"
    let only = only_selected(info);
    log(&format!("{what}: {dir}"));
    let target = hwnd as usize;
    let manager = scan().managers.first().copied().map(|h| h as isize);
    let review = with(|s| s.review.clone());
    let (taken, lock_answer) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
    spawn_run(RunJob {
        target,
        project,
        action,
        sync,
        setup,
        cfg,
        review,
        live,
        only,
        what,
        message: message.map(str::to_string),
        manager,
        taken,
    });
    // the thread answers at once: the lock is tried, never waited for
    match lock_answer.recv() {
        Ok(Ok(())) => {}
        Ok(Err(why)) => return Err(why),
        Err(_) => return Ok(None),
    }
    begin_run(hwnd, &shown_live, &shown_what, &dir, false);
    serve::send(&Event::Progress(Progress {
        run: shown_what.clone(),
        phase: "start".into(),
        done: None,
        total: None,
        item: None,
    }));
    watch_progress(shown_what.clone(), shown_live.meter.clone());
    Ok(Some(shown_what))
}

/// Row 3's report as the shared comparison window reads it: the blocks that differ, the notes
/// shown beside them, and the two view folders whose block texts are read on demand.
fn compare_done(
    sync: &SyncDir,
    project: &ProjectRef,
    manager: Option<isize>,
    result: &Result<Report, String>,
) -> CompareDone {
    let mut notes = std::collections::BTreeMap::new();
    let mut errors = std::collections::BTreeSet::new();
    let mut disk_dir = PathBuf::new();
    let mut step7_dir = PathBuf::new();
    let state = match result {
        Ok(r) => {
            let fact = |k: &str| {
                r.facts
                    .iter()
                    .find(|(f, _)| *f == k)
                    .map(|(_, v)| PathBuf::from(v))
            };
            if let Some(p) = fact("disk_view") {
                disk_dir = p;
            }
            if let Some(p) = fact("step7_view") {
                step7_dir = p.join(crate::sync::VIEW);
            }
            let mut blocks = Vec::new();
            for item in &r.items {
                if item.outcome == "error" {
                    errors.insert(item.key.clone());
                }
                notes.insert(item.key.clone(), format!("{}: {}", item.outcome, item.note));
                blocks.push(compare_block(&item.key, item.outcome, &item.note));
            }
            OnlineState::Connected(OnlineReport {
                listed: None,
                cpu_project: None,
                program: None,
                module_state: None,
                counts: Default::default(),
                stale_offline_columns: Vec::new(),
                upload: None,
                upload_compared: None,
                blocks,
            })
        }
        Err(e) => OnlineState::Failed(e.clone()),
    };
    CompareDone {
        project: project.name.clone(),
        info_project: project.clone(),
        manager,
        sync: Some(sync.root.display().to_string()),
        disk_dir,
        step7_dir,
        state,
        notes,
        errors,
    }
}
