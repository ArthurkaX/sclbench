use super::done::{
    CompareTarget, Done, OnlineDiffDone, OnlineDone, OnlineRestoreDone, OnlineTarget, UploadTarget,
};
use super::run::{begin_run, watch_progress};
use super::*;
use crate::desktop::online_diff::{BlockTexts, DiffState, Origin};
use crate::ops::write_build::checks::Seen as ChecksSeen;
use crate::s7p_read::upload::{self, UploadChoice, UploadPick};

/// Row 6: read the CPU's blocks beside the project and compare them in the background.
pub(super) fn start_online(hwnd: HWND, info: &ProjectInfo) -> Result<Option<String>, String> {
    let project = info.project.clone();
    if project.path.is_none() {
        return Err("the window title gave no project folder".into());
    }
    let program = info.context.as_ref().and_then(|c| c.program.clone());
    let manager = scan().managers.first().copied();
    start_online_target(
        hwnd,
        project,
        program,
        manager.map(|h| h as isize),
        info.sync.clone(),
        true,
    )
}

/// Removes the online-diff window's scratch copies (F5, close, a new row 6 show).
pub(super) fn clean_online_scratches() {
    with(|s| {
        s.online_uploads.clear();
    });
    let dirs = with(|s| std::mem::take(&mut s.online_scratches));
    for dir in &dirs {
        let _ = std::fs::remove_dir_all(dir);
    }
    if !dirs.is_empty() {
        log(&format!(
            "online diff: removed {} scratch copy(s)",
            dirs.len()
        ));
    }
}

/// The window closed: drop the scratch copies now, or after the running block difference ends.
pub(super) fn request_online_cleanup() {
    with(|s| s.online_diff_pending = None);
    if with(|s| s.online_diff_running || s.online_restore_running) {
        with(|s| s.online_cleanup = true);
        log("online diff: cleanup waits for the block difference's run");
    } else {
        with(|s| s.online_cleanup = false);
        clean_online_scratches();
    }
}

fn online_busy() -> Option<String> {
    with(|s| {
        s.run.as_ref().map(|r| r.what.clone()).or_else(|| {
            (s.online_diff_running || s.online_restore_running)
                .then(|| "an online block operation".to_string())
        })
    })
}

fn new_online_scratch() -> PathBuf {
    let path = std::env::temp_dir()
        .join("s7daemon-online-scratch")
        .join(crate::util::unique());
    with(|s| s.online_scratches.push(path.clone()));
    path
}

fn start_online_run(hwnd: HWND, live: &Live, what: &str, dir: &str) {
    begin_run(hwnd, live, what, dir, false);
    serve::send(&Event::Progress(Progress {
        run: what.to_string(),
        phase: "start".into(),
        done: None,
        total: None,
        item: None,
    }));
    watch_progress(what.to_string(), live.meter.clone());
}

struct RestoreEnd {
    state: RestoreState,
    ok: bool,
    summary: String,
}

/// Starts one comparison of `project` with the CPU: opens the screen in its loading state, runs
/// the read-only listing and `sclbench online compare --json` on a thread with the run's meter,
/// and hands the result back through `WM_DONE` for the screen and the tray's balloon.
struct OnlineCompareJob {
    target: usize,
    project: ProjectRef,
    program: Option<ProgramRef>,
    manager: Option<isize>,
    upload: Option<String>,
    setup: ComSetup,
    sclbench: Result<PathBuf, String>,
    what: String,
    live: Live,
    taken: std::sync::mpsc::SyncSender<Result<(), String>>,
}

struct OnlineCompareOutcome {
    state: OnlineState,
    program: Option<ProgramRef>,
}

fn run_online_compare(
    project: &ProjectRef,
    program: Option<&ProgramRef>,
    upload: Option<&str>,
    setup: ComSetup,
    sclbench: Result<PathBuf, String>,
) -> OnlineCompareOutcome {
    let sclbench_for_annotate = sclbench.clone();
    let mut state =
        crate::ops::sclbench_exe::online_compare(project, program, upload, setup, sclbench);
    // The program STEP 7 compared names the block folder a project with several has: the
    // window keeps it, so a block's difference and a take use the same program.
    let resolved = program.cloned().or_else(|| {
        state
            .report()
            .and_then(|r| r.program.as_deref())
            .and_then(ProgramRef::from_log_path)
    });
    if let OnlineState::Connected(report) = &mut state {
        let exe = sclbench_for_annotate
            .as_ref()
            .map(|p| p.as_path())
            .map_err(|e| e.as_str());
        crate::ops::write_build::online_restore::hints::annotate_report(
            project,
            resolved.as_ref(),
            exe,
            report,
            crate::desktop::online_diff::Origin::Cpu,
        );
    }
    OnlineCompareOutcome {
        state,
        program: resolved,
    }
}

fn spawn_online_compare(job: OnlineCompareJob) {
    let OnlineCompareJob {
        target,
        project,
        program,
        manager,
        upload,
        setup,
        sclbench,
        what,
        live,
        taken,
    } = job;
    std::thread::spawn(move || {
        let writer = Writer::new("s7daemon", &project.name);
        let held = match WriteLock::system().take(&writer) {
            Ok(held) => Some(held),
            Err(refused) => {
                let _ = taken.send(Err(refused.to_string()));
                return;
            }
        };
        let _ = taken.send(Ok(()));
        let attached = progress::attach(live.meter.clone());
        let outcome = run_online_compare(
            &project,
            program.as_ref(),
            upload.as_deref(),
            setup,
            sclbench,
        );
        drop(held);
        post_online_compare(
            target,
            what,
            project.name,
            manager,
            outcome.state,
            outcome.program,
            Origin::Cpu,
        );
        drop(attached);
    });
}

fn post_online_compare(
    target: usize,
    what: String,
    project: String,
    manager: Option<isize>,
    state: OnlineState,
    program: Option<ProgramRef>,
    origin: Origin,
) {
    let ok = matches!(state, OnlineState::Connected(_));
    let summary = state.summary_for(origin);
    let event = Some(Finished {
        run: what.clone(),
        report: serde_json::json!({
            "action": "online_compare",
            "ok": ok,
            "summary": summary,
        }),
    });
    let done = Box::new(Done {
        what: what.clone(),
        project: None,
        open: None,
        result: if ok { Ok(summary) } else { Err(summary) },
        quiet: false,
        event,
        online: Some(OnlineDone {
            project,
            manager,
            state,
            program,
            origin,
        }),
        online_diff: None,
        online_restore: None,
        compare: None,
        tia: None,
    });
    unsafe { PostMessageW(target as HWND, WM_DONE, 0, Box::into_raw(done) as LPARAM) };
}

/// Row 3 Compare in the shared comparison window: opens it (or keeps it, on F5) in its loading
/// state and starts the compare run.
pub(super) fn start_compare_window(
    hwnd: HWND,
    info: &ProjectInfo,
    present: bool,
) -> Result<Option<String>, String> {
    let manager = scan().managers.first().copied().map(|h| h as isize);
    with(|s| {
        s.online_origin = Origin::Step7;
        s.upload_target = None;
        s.compare_target = Some(CompareTarget {
            project: info.project.clone(),
            sync: info.sync.clone(),
            disk_dir: std::path::PathBuf::new(),
            step7_dir: std::path::PathBuf::new(),
            notes: Default::default(),
            errors: Default::default(),
        });
    });
    send_online(OnlineUpdate {
        project: info.project.name.clone(),
        manager,
        state: OnlineState::Loading,
        origin: Origin::Step7,
        present,
    });
    match super::run::start(hwnd, Action::Compare, info, None) {
        Ok(v) => Ok(v),
        Err(e) => {
            send_online(OnlineUpdate {
                project: info.project.name.clone(),
                manager,
                state: OnlineState::Failed(e.clone()),
                origin: Origin::Step7,
                present: false,
            });
            Err(e)
        }
    }
}

/// Reads a block's view text from one compare view folder (`<view>/<plc>/...`).
fn view_text(dir: &Path, block: &str) -> Option<String> {
    fn walk(dir: &Path, rel: &str, block: &str) -> Option<String> {
        for entry in std::fs::read_dir(dir).ok()?.flatten() {
            let name = entry.file_name();
            let name = name.to_str()?;
            let rel_path = if rel.is_empty() {
                name.to_string()
            } else {
                format!("{rel}/{name}")
            };
            let path = entry.path();
            if entry.file_type().ok()?.is_dir() {
                if let Some(text) = walk(&path, &rel_path, block) {
                    return Some(text);
                }
            } else {
                let key_path = format!("{}/{}", crate::sync::VIEW, rel_path);
                if crate::sync::key_of_path(&key_path).as_deref() == Some(block)
                    && let Ok(bytes) = std::fs::read(&path)
                {
                    return Some(crate::sync::decode_view(&key_path, &bytes));
                }
            }
        }
        None
    }
    walk(dir, "", block)
}

/// One block's two texts for row 3 Compare: the disk copy on the left, STEP 7 on the right.
pub(super) fn compare_diff_state(target: &CompareTarget, block: &str) -> DiffState {
    if target.errors.contains(block) {
        return DiffState::Failed(
            target
                .notes
                .get(block)
                .cloned()
                .unwrap_or_else(|| "STEP 7 could not read the block".into()),
        );
    }
    let left = view_text(&target.disk_dir, block);
    let right = view_text(&target.step7_dir, block);
    if left.is_none() && right.is_none() {
        return DiffState::Failed(
            target
                .notes
                .get(block)
                .cloned()
                .unwrap_or_else(|| format!("no text for {block} on disk or in STEP 7")),
        );
    }
    DiffState::Ready(BlockTexts {
        project: left.unwrap_or_default(),
        cpu: right.unwrap_or_default(),
        initial_values_missing: false,
        names_from_offline: false,
        names_interface_differs: false,
    })
}

/// Row `U` with the upload remembered in `s7sync.ini` (or passed directly): compares the
/// project against the prepared upload project on disk, reading no CPU.
pub(super) fn start_upload(hwnd: HWND, info: &ProjectInfo) -> Result<Option<String>, String> {
    let dir = info
        .project
        .path
        .as_deref()
        .ok_or("the window title gave no project folder")?;
    let sync = info
        .sync
        .clone()
        .ok_or("no sync folder: upload = cannot be remembered")?;
    let upload = linked_upload(Path::new(&sync))
        .ok_or("no upload project remembered: choose it in the quick window with U")?;
    let upload_path = PathBuf::from(upload);
    let project_program = info.context.as_ref().and_then(|c| c.program.clone());
    let resolved =
        upload::resolve_upload_target(Path::new(dir), project_program.as_ref(), &upload_path)?;
    match resolved.pick {
        UploadPick::Ready(program) => {
            let target = UploadTarget {
                project: info.project.clone(),
                program: resolved.project_program,
                upload_program: program.program,
                upload_folder: program.folder,
                upload: upload_path.clone(),
                manager: scan().managers.first().copied().map(|h| h as isize),
                sync: Some(sync),
            };
            start_upload_target(hwnd, target, true)
        }
        UploadPick::Choose(_) => {
            Err("the upload has several S7 programs: choose one in the quick window with U".into())
        }
    }
}

/// Starts row `U` with the upload program the quick window chose: the upload folder is
/// validated and written to `upload =` on the tray thread, then compared.
pub(super) fn start_upload_choice(
    hwnd: HWND,
    info: &ProjectInfo,
    choice: UploadChoice,
    present: bool,
) -> Result<Option<String>, String> {
    let sync = info
        .sync
        .clone()
        .ok_or("no sync folder: upload = cannot be remembered")?;
    let upload_path = choice.upload_path();
    let programs = upload::upload_programs(&upload_path)?;
    let program = programs
        .into_iter()
        .find(|p| {
            p.program.name.eq_ignore_ascii_case(&choice.program)
                && p.program.parent.eq_ignore_ascii_case(&choice.parent)
                && p.folder == choice.folder
        })
        .ok_or_else(|| {
            format!(
                "{} no longer holds the chosen program {}",
                upload_path.display(),
                choice.program
            )
        })?;
    crate::sync::save_upload(Path::new(&sync), &choice.upload)?;
    log(&format!("upload remembered: {}", choice.upload));
    let target = UploadTarget {
        project: info.project.clone(),
        program: choice.project_program(),
        upload_program: program.program,
        upload_folder: program.folder,
        upload: upload_path.clone(),
        manager: scan().managers.first().copied().map(|h| h as isize),
        sync: Some(sync),
    };
    start_upload_target(hwnd, target, present)
}

/// Re-opens the picker's choice for the open upload comparison (its Change… button): the
/// project and its program stay, the upload folder and program are resolved anew.
pub(super) fn change_upload(
    hwnd: HWND,
    folder: &str,
    present: bool,
) -> Result<Option<String>, String> {
    let Some(target) = with(|s| s.upload_target.clone()) else {
        return Err("no upload comparison is open".into());
    };
    let Some(dir) = target.project.path.as_deref() else {
        return Err("the project title names no folder".into());
    };
    let upload_path = PathBuf::from(folder);
    let resolved =
        upload::resolve_upload_target(Path::new(dir), Some(&target.program), &upload_path)?;
    let program = match resolved.pick {
        UploadPick::Ready(program) => program,
        UploadPick::Choose(_) => {
            return Err(
                "the upload has several S7 programs: choose one in the quick window with U".into(),
            );
        }
    };
    if let Some(sync) = &target.sync {
        crate::sync::save_upload(Path::new(sync), folder)?;
        log(&format!("upload remembered: {folder}"));
    }
    let next = UploadTarget {
        upload_program: program.program,
        upload_folder: program.folder,
        upload: upload_path.clone(),
        ..target
    };
    start_upload_target(hwnd, next, present)
}

struct UploadCompareJob {
    target: usize,
    project: ProjectRef,
    project_program: ProgramRef,
    upload: PathBuf,
    upload_program: ProgramRef,
    upload_folder: Option<String>,
    manager: Option<isize>,
    sclbench: Result<PathBuf, String>,
    what: String,
    live: Live,
}

fn spawn_upload_compare(job: UploadCompareJob) {
    let UploadCompareJob {
        target,
        project,
        project_program,
        upload,
        upload_program,
        upload_folder,
        manager,
        sclbench,
        what,
        live,
    } = job;
    std::thread::spawn(move || {
        let attached = progress::attach(live.meter.clone());
        let sclbench_for_annotate = sclbench.clone();
        let mut state = crate::ops::sclbench_exe::upload_compare(
            &crate::ops::sclbench_exe::UploadReportInfo {
                project: &project,
                project_program: &project_program,
                upload: &upload,
                upload_program: &upload_program,
            },
            upload_folder.as_deref(),
            sclbench,
        );
        if let OnlineState::Connected(report) = &mut state {
            let exe = sclbench_for_annotate
                .as_ref()
                .map(|p| p.as_path())
                .map_err(|e| e.as_str());
            crate::ops::write_build::online_restore::hints::annotate_report(
                &project,
                Some(&project_program),
                exe,
                report,
                Origin::Upload,
            );
        }
        drop(attached);
        post_online_compare(
            target,
            what,
            project.name,
            manager,
            state,
            Some(project_program),
            Origin::Upload,
        );
    });
}

/// Starts the upload comparison from `target`, opening the shared comparison window in its
/// loading state. No COM and no CPU: the project and the upload are two project folders.
pub(super) fn start_upload_target(
    hwnd: HWND,
    target: UploadTarget,
    present: bool,
) -> Result<Option<String>, String> {
    if let Some(what) = online_busy() {
        return Err(format!("another run is going on: {what}"));
    }
    if present && !with(|s| s.online_diff_running || s.online_restore_running) {
        with(|s| s.online_cleanup = false);
        clean_online_scratches();
    }
    let what = format!("{} of {}", Origin::Upload.title(), target.project.name);
    log(&format!(
        "{what}: {} against {}",
        target.project.path.as_deref().unwrap_or(""),
        target.upload.display()
    ));
    with(|s| {
        s.online_origin = Origin::Upload;
        s.compare_target = None;
        s.online_target = None;
        s.upload_target = Some(target.clone());
    });
    send_online(OnlineUpdate {
        project: target.project.name.clone(),
        manager: target.manager,
        state: OnlineState::Loading,
        origin: Origin::Upload,
        present,
    });
    let cfg = with(|s| s.cfg.clone());
    let sclbench = partner::sclbench_exe(&cfg.sclbench, Path::new(&exe_dir()), &|p| p.is_file());
    let live = Live::new(&what);
    let shown_live = live.clone();
    spawn_upload_compare(UploadCompareJob {
        target: hwnd as usize,
        project: target.project.clone(),
        project_program: target.program.clone(),
        upload: target.upload.clone(),
        upload_program: target.upload_program.clone(),
        upload_folder: target.upload_folder.clone(),
        manager: target.manager,
        sclbench,
        what: what.clone(),
        live,
    });
    start_online_run(
        hwnd,
        &shown_live,
        &what,
        target.sync.as_deref().unwrap_or(""),
    );
    Ok(Some(what))
}

pub(super) fn start_online_target(
    hwnd: HWND,
    project: ProjectRef,
    program: Option<ProgramRef>,
    manager: Option<isize>,
    sync: Option<String>,
    present: bool,
) -> Result<Option<String>, String> {
    if present && !with(|s| s.online_diff_running || s.online_restore_running) {
        with(|s| s.online_cleanup = false);
        clean_online_scratches();
    }
    let what = format!("{} of {}", Action::OnlineCompare.title(), project.name);
    log(&format!(
        "{what}: {}",
        project.path.as_deref().unwrap_or("")
    ));
    with(|s| {
        s.online_origin = Origin::Cpu;
        s.compare_target = None;
        s.upload_target = None;
        s.online_target = Some(OnlineTarget {
            project: project.clone(),
            program: program.clone(),
            manager,
            sync: sync.clone(),
        })
    });
    send_online(OnlineUpdate {
        project: project.name.clone(),
        manager,
        state: OnlineState::Loading,
        origin: crate::desktop::online_diff::Origin::Cpu,
        present,
    });
    let (cfg, setup) = with(|s| (s.cfg.clone(), s.setup.clone()));
    let sclbench = partner::sclbench_exe(&cfg.sclbench, Path::new(&exe_dir()), &|p| p.is_file());
    let live = Live::new(&what);
    let shown_live = live.clone();
    let (taken, lock_answer) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
    let upload = sync
        .as_deref()
        .and_then(|dir| linked_upload(Path::new(dir)));
    spawn_online_compare(OnlineCompareJob {
        target: hwnd as usize,
        project: project.clone(),
        program,
        manager,
        upload,
        setup,
        sclbench,
        what: what.clone(),
        live,
        taken,
    });
    match lock_answer.recv() {
        Ok(Ok(())) => {}
        Ok(Err(why)) => {
            send_online(OnlineUpdate {
                project: project.name,
                manager,
                state: OnlineState::Failed(why.clone()),
                origin: crate::desktop::online_diff::Origin::Cpu,
                present: false,
            });
            return Err(why);
        }
        Err(_) => return Ok(None),
    }
    start_online_run(hwnd, &shown_live, &what, sync.as_deref().unwrap_or(""));
    Ok(Some(what))
}

/// Starts one block's difference: copies the project to a fresh marked scratch copy, uploads
/// `block` from the CPU into that copy (the CPU is only read) and decodes both sides with
/// `sclbench project stl` on a thread with the run's meter. The result comes back through
/// `WM_DONE` for the online-diff window and the tray's balloon.
#[derive(Clone)]
struct UploadProgramSide {
    upload: PathBuf,
    program: ProgramRef,
    folder: Option<String>,
}

struct OnlineDiffJob {
    target: usize,
    project: ProjectRef,
    program: Option<ProgramRef>,
    block: String,
    offline: bool,
    ignore_label_names: bool,
    scratch: PathBuf,
    upload: Option<UploadProgramSide>,
    setup: ComSetup,
    sclbench: Result<PathBuf, String>,
    what: String,
    live: Live,
    taken: std::sync::mpsc::SyncSender<Result<(), String>>,
}

fn spawn_online_diff(job: OnlineDiffJob) {
    let OnlineDiffJob {
        target,
        project,
        program,
        block,
        offline,
        ignore_label_names,
        scratch,
        upload,
        setup,
        sclbench,
        what,
        live,
        taken,
    } = job;
    std::thread::spawn(move || {
        let held = if upload.is_some() {
            None
        } else {
            let writer = Writer::new("s7daemon", &project.name);
            match WriteLock::system().take(&writer) {
                Ok(held) => Some(held),
                Err(refused) => {
                    let _ = taken.send(Err(refused.to_string()));
                    return;
                }
            }
        };
        let _ = taken.send(Ok(()));
        let attached = progress::attach(live.meter.clone());
        let options = crate::ops::sclbench_exe::DiffOptions {
            offline,
            ignore_label_names,
        };
        let state = match &upload {
            Some(side) => match program.as_ref() {
                Some(project_program) => crate::ops::sclbench_exe::upload_block_diff(
                    &crate::ops::sclbench_exe::UploadDiffInfo {
                        project: &project,
                        project_program,
                        upload: &side.upload,
                        upload_program: &side.program,
                        folder: side.folder.as_deref(),
                    },
                    &block,
                    options,
                    sclbench,
                ),
                None => DiffState::Failed("the project program is not known".into()),
            },
            None => crate::ops::sclbench_exe::online_block_diff(
                &project,
                program.as_ref(),
                &block,
                options,
                &scratch,
                setup,
                sclbench,
            ),
        };
        drop(held);
        let origin = if upload.is_some() {
            Origin::Upload
        } else {
            Origin::Cpu
        };
        post_online_diff(target, what, project.name, block, state, scratch, origin);
        drop(attached);
    });
}

fn post_online_diff(
    target: usize,
    what: String,
    project: String,
    block: String,
    state: DiffState,
    scratch: PathBuf,
    origin: Origin,
) {
    let ok = matches!(state, DiffState::Ready(_));
    let summary = state.summary_in(origin);
    let event = Some(Finished {
        run: what.clone(),
        report: serde_json::json!({
            "action": "online_diff",
            "ok": ok,
            "summary": summary,
        }),
    });
    let done = Box::new(Done {
        what: what.clone(),
        project: None,
        open: None,
        result: if ok { Ok(summary) } else { Err(summary) },
        quiet: false,
        event,
        online: None,
        online_diff: Some(OnlineDiffDone {
            project,
            block,
            state,
            scratch,
        }),
        online_restore: None,
        compare: None,
        tia: None,
    });
    unsafe { PostMessageW(target as HWND, WM_DONE, 0, Box::into_raw(done) as LPARAM) };
}

fn fail_online_diff(target: &OnlineTarget, block: String, scratch: &Path, why: String) {
    with(|s| {
        if let Some(pos) = s.online_scratches.iter().position(|d| d == scratch) {
            s.online_scratches.remove(pos);
        }
    });
    let _ = std::fs::remove_dir_all(scratch);
    send_online_diff(OnlineDiffUpdate {
        project: target.project.name.clone(),
        block,
        state: DiffState::Failed(why),
    });
}

pub(super) fn start_online_diff(hwnd: HWND, ask: DiffAsk) {
    let origin = with(|s| s.online_origin);
    let upload_target = with(|s| s.upload_target.clone());
    let cpu_target = with(|s| s.online_target.clone());
    let (project, program, sync, upload, scratch) = match origin {
        Origin::Upload => {
            let Some(target) = upload_target else {
                send_online_diff(OnlineDiffUpdate {
                    project: String::new(),
                    block: ask.block,
                    state: DiffState::Failed("compare the project with the upload first".into()),
                });
                return;
            };
            (
                target.project.clone(),
                Some(target.program.clone()),
                target.sync.clone(),
                Some(UploadProgramSide {
                    upload: target.upload.clone(),
                    program: target.upload_program.clone(),
                    folder: target.upload_folder.clone(),
                }),
                PathBuf::new(),
            )
        }
        _ => {
            let Some(target) = cpu_target else {
                send_online_diff(OnlineDiffUpdate {
                    project: String::new(),
                    block: ask.block,
                    state: DiffState::Failed("compare the project with the CPU first".into()),
                });
                return;
            };
            (
                target.project.clone(),
                target.program.clone(),
                target.sync.clone(),
                None,
                new_online_scratch(),
            )
        }
    };
    if online_busy().is_some() {
        let ask = with(|s| {
            crate::desktop::online_diff::admit_diff(true, &mut s.online_diff_pending, ask)
        });
        if let Some(ask) = ask {
            start_online_diff(hwnd, ask);
        } else {
            log("online difference waits for the running operation");
        }
        return;
    }
    let ask =
        with(|s| crate::desktop::online_diff::admit_diff(false, &mut s.online_diff_pending, ask))
            .expect("idle admits a diff");
    let what = format!("Difference {} of {}", ask.block, project.name);
    log(&format!(
        "{what}: {} ({})",
        project.path.as_deref().unwrap_or(""),
        if let Some(side) = &upload {
            side.upload.display().to_string()
        } else {
            scratch.display().to_string()
        }
    ));
    let (cfg, setup) = with(|s| (s.cfg.clone(), s.setup.clone()));
    let sclbench = partner::sclbench_exe(&cfg.sclbench, Path::new(&exe_dir()), &|p| p.is_file());
    let live = Live::new(&what);
    let shown_live = live.clone();
    let (taken, lock_answer) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
    spawn_online_diff(OnlineDiffJob {
        target: hwnd as usize,
        project: project.clone(),
        program,
        block: ask.block.clone(),
        offline: ask.offline,
        ignore_label_names: ask.ignore_label_names,
        scratch: scratch.clone(),
        upload,
        setup,
        sclbench,
        what: what.clone(),
        live,
        taken,
    });
    match lock_answer.recv() {
        Ok(Ok(())) => {
            with(|s| s.online_diff_running = true);
        }
        Ok(Err(why)) => {
            fail_online_diff(
                &OnlineTarget {
                    project,
                    program: None,
                    manager: None,
                    sync,
                },
                ask.block,
                &scratch,
                why,
            );
            return;
        }
        Err(_) => return,
    }
    start_online_run(hwnd, &shown_live, &what, sync.as_deref().unwrap_or(""));
}

/// Starts the newest "Show difference" that waited for a running operation, once idle.
pub(super) fn start_pending_online_diff(hwnd: HWND) {
    let busy = with(|s| s.online_diff_running || s.online_restore_running || s.run.is_some());
    let ask =
        with(|s| crate::desktop::online_diff::take_pending_diff(busy, &mut s.online_diff_pending));
    if let Some(ask) = ask {
        start_online_diff(hwnd, ask);
    }
}

/// Takes one block from the CPU into the project on a thread of its own, with the run's meter:
/// the online-diff window shows its progress, then the result through `WM_DONE`.
struct OnlineRestoreJob {
    target: usize,
    project: ProjectRef,
    program: Option<ProgramRef>,
    block: String,
    keep_startup: bool,
    update_source: bool,
    source_only: bool,
    scratch: PathBuf,
    upload: Option<UploadProgramSide>,
    /// The upload project linked to the sync folder, for the CPU comparison's `--upload`
    /// layout check on the single-block recheck.
    upload_compare: Option<String>,
    origin: Origin,
    backup: PathBuf,
    setup: ComSetup,
    sclbench: Result<PathBuf, String>,
    seen: ChecksSeen,
    progress_cb: Option<OnlineRestore>,
    what: String,
    live: Live,
}

fn spawn_online_restore(job: OnlineRestoreJob) {
    let OnlineRestoreJob {
        target,
        project,
        program,
        block,
        keep_startup,
        update_source,
        source_only,
        scratch,
        upload,
        upload_compare,
        origin,
        backup,
        setup,
        sclbench,
        seen,
        progress_cb,
        what,
        live,
    } = job;
    std::thread::spawn(move || {
        let attached = progress::attach(live.meter.clone());
        let mut progress = |text: &str| {
            if let Some(cb) = &progress_cb {
                cb(RestoreUpdate {
                    project: project.name.clone(),
                    block: block.clone(),
                    state: RestoreState::Progress(text.to_string()),
                });
            }
        };
        let setup_recheck = setup.clone();
        let sclbench_recheck = sclbench.clone();
        let request = crate::ops::write_build::online_restore::RestoreRequest {
            project: &project,
            program: program.as_ref(),
            block: &block,
            keep_startup,
            update_source,
            source_only,
            scratch: &scratch,
            backup: &backup,
            setup,
            sclbench,
            seen: &seen,
            progress: &mut progress,
        };
        let result = match &upload {
            Some(side) => crate::ops::write_build::online_restore::restore_from_upload(
                request,
                crate::ops::write_build::online_restore::UploadRestore {
                    folder: &side.upload,
                    program: &side.program,
                    program_folder: side.folder.as_deref(),
                },
            ),
            None => crate::ops::write_build::online_restore::restore_from_cpu(request),
        };
        let result = match result {
            Ok(mut outcome) => {
                let started = std::time::Instant::now();
                let recheck = crate::ops::write_build::online_restore::recheck_after_take(
                    crate::ops::write_build::online_restore::RecheckRequest {
                        project: &project,
                        program: program.as_ref(),
                        block: &block,
                        origin,
                        sclbench: sclbench_recheck.as_deref().map_err(String::as_str),
                        stamp_conflicts: &outcome.stamp_conflicts,
                        stamp_pairs: outcome.stamp_pairs.as_deref(),
                        stamp_failure: outcome.stamp_failure.as_deref(),
                        progress: &mut progress,
                    },
                    |names| match origin {
                        Origin::Cpu => crate::ops::sclbench_exe::online_check_blocks(
                            &project,
                            program.as_ref(),
                            upload_compare.as_deref(),
                            setup_recheck.clone(),
                            sclbench_recheck.clone(),
                            names,
                        ),
                        Origin::Upload => {
                            let side = upload
                                .as_ref()
                                .ok_or_else(|| "no upload side for the recheck".to_string())?;
                            let project_program = program
                                .as_ref()
                                .ok_or_else(|| "no project program for the recheck".to_string())?;
                            let info = crate::ops::sclbench_exe::UploadReportInfo {
                                project: &project,
                                project_program,
                                upload: &side.upload,
                                upload_program: &side.program,
                            };
                            crate::ops::sclbench_exe::upload_check_blocks(
                                &info,
                                side.folder.as_deref(),
                                sclbench_recheck.clone(),
                                names,
                            )
                        }
                        Origin::Step7 => {
                            Err("no single-block check for the STEP 7 comparison".into())
                        }
                    },
                );
                let ms = started.elapsed().as_millis();
                match recheck {
                    Ok(rows) => {
                        log(
                            &crate::ops::write_build::online_restore::recheck_timing_line(
                                &block, ms,
                            ),
                        );
                        outcome.rechecked = Some(rows);
                    }
                    Err(why) => {
                        log(
                            &crate::ops::write_build::online_restore::recheck_failure_line(
                                &block, ms, &why,
                            ),
                        );
                        outcome.recheck_failure = Some(why);
                    }
                }
                Ok(outcome)
            }
            Err(why) => Err(why),
        };
        drop(attached);
        let end = restore_end(result);
        post_online_restore(target, what, project.name, block, end);
    });
}

fn restore_end(result: Result<crate::desktop::online_diff::RestoreOutcome, String>) -> RestoreEnd {
    match result {
        Ok(outcome) => {
            let mut summary = outcome.summary.clone();
            if let Some(b) = &outcome.backup {
                summary.push_str(&format!("; project backup: {b}"));
            }
            for w in &outcome.warnings {
                summary.push_str(&format!("; {w}"));
            }
            RestoreEnd {
                state: RestoreState::Done(outcome),
                ok: true,
                summary,
            }
        }
        Err(why) => RestoreEnd {
            state: RestoreState::Failed(why.clone()),
            ok: false,
            summary: why,
        },
    }
}

fn post_online_restore(
    target: usize,
    what: String,
    project: String,
    block: String,
    end: RestoreEnd,
) {
    let RestoreEnd { state, ok, summary } = end;
    let event = Some(Finished {
        run: what.clone(),
        report: serde_json::json!({
            "action": "online_restore",
            "ok": ok,
            "summary": summary,
        }),
    });
    let done = Box::new(Done {
        what: what.clone(),
        project: None,
        open: None,
        result: if ok { Ok(summary) } else { Err(summary) },
        quiet: false,
        event,
        online: None,
        online_diff: None,
        online_restore: Some(OnlineRestoreDone {
            project,
            block,
            state,
            scratch: None,
        }),
        compare: None,
        tia: None,
    });
    unsafe { PostMessageW(target as HWND, WM_DONE, 0, Box::into_raw(done) as LPARAM) };
}

/// The project and its program the open comparison takes into: the upload target for row
/// `U`, the CPU target for row 6.
fn restore_project() -> Option<(ProjectRef, Option<ProgramRef>, Option<String>)> {
    if with(|s| s.online_origin) == Origin::Upload {
        let t = with(|s| s.upload_target.clone())?;
        Some((t.project, Some(t.program), t.sync))
    } else {
        let t = with(|s| s.online_target.clone())?;
        Some((t.project, t.program, t.sync))
    }
}

pub(super) fn start_online_restore(hwnd: HWND, ask: RestoreAsk) {
    let origin = with(|s| s.online_origin);
    let upload_target = with(|s| s.upload_target.clone());
    let cpu_target = with(|s| s.online_target.clone());
    let (project, program, sync, upload) = match origin {
        Origin::Upload => {
            let Some(target) = upload_target else {
                send_online_restore(RestoreUpdate {
                    project: String::new(),
                    block: ask.block,
                    state: RestoreState::Failed("compare the project with the upload first".into()),
                });
                return;
            };
            (
                target.project,
                Some(target.program),
                target.sync,
                Some(UploadProgramSide {
                    upload: target.upload,
                    program: target.upload_program,
                    folder: target.upload_folder,
                }),
            )
        }
        _ => {
            let Some(target) = cpu_target else {
                send_online_restore(RestoreUpdate {
                    project: String::new(),
                    block: ask.block,
                    state: RestoreState::Failed("compare the project with the CPU first".into()),
                });
                return;
            };
            (target.project, target.program, target.sync, None)
        }
    };
    if let Some(what) = online_busy() {
        send_online_restore(RestoreUpdate {
            project: project.name.clone(),
            block: ask.block,
            state: RestoreState::Failed(format!("another run is going on: {what}")),
        });
        return;
    }
    let key = ask.block.to_ascii_uppercase();
    let cached = with(|s| s.online_uploads.remove(&key));
    let scratch = cached.unwrap_or_else(new_online_scratch);
    if ask.preview {
        start_online_preview(
            hwnd,
            &project,
            program.as_ref(),
            upload.as_ref(),
            &ask.block,
            &scratch,
            origin,
        );
        return;
    }
    let backup =
        match crate::sync::new_backup_path(&project, &format!("{}-{}", crate::util::unique(), key))
        {
            Ok(path) => path,
            Err(why) => {
                send_online_restore(RestoreUpdate {
                    project: project.name.clone(),
                    block: ask.block,
                    state: RestoreState::Failed(why),
                });
                return;
            }
        };
    let word = origin.take_source();
    let what = if ask.source_only {
        format!("Update source of {} in {}", ask.block, project.name)
    } else {
        format!("Take {} from {} of {}", ask.block, word, project.name)
    };
    log(&format!(
        "{what}: {} (backup {})",
        project.path.as_deref().unwrap_or(""),
        backup.display()
    ));
    let (cfg, setup) = with(|s| (s.cfg.clone(), s.setup.clone()));
    let sclbench = partner::sclbench_exe(&cfg.sclbench, Path::new(&exe_dir()), &|p| p.is_file());
    let upload_compare = sync
        .as_deref()
        .and_then(|dir| linked_upload(Path::new(dir)));
    let seen = write::look_seen();
    let progress_cb = with(|s| s.online_restore.clone());
    let live = Live::new(&what);
    let shown_live = live.clone();
    with(|s| s.online_restore_running = true);
    spawn_online_restore(OnlineRestoreJob {
        target: hwnd as usize,
        project,
        program,
        block: ask.block.clone(),
        keep_startup: ask.keep_startup,
        update_source: ask.update_source,
        source_only: ask.source_only,
        scratch,
        upload,
        upload_compare,
        origin,
        backup,
        setup,
        sclbench,
        seen,
        progress_cb,
        what: what.clone(),
        live,
    });
    start_online_run(hwnd, &shown_live, &what, sync.as_deref().unwrap_or(""));
}

/// The merge a DB's "Take from CPU" or "Take from upload" would write, read before the
/// confirmation: nothing is written into the project; a CPU take uploads the block into
/// `scratch` (the write then reuses it), an upload take reads the two folders directly.
/// The answer is a [`RestoreState::Preview`] on the restore channel, no run and no balloon.
#[allow(clippy::too_many_arguments)]
fn start_online_preview(
    hwnd: HWND,
    project: &ProjectRef,
    program: Option<&ProgramRef>,
    upload: Option<&UploadProgramSide>,
    block: &str,
    scratch: &Path,
    origin: Origin,
) {
    let what = format!("Startup values of {} in {}", block, project.name);
    log(&format!(
        "{what}: {} ({})",
        project.path.as_deref().unwrap_or(""),
        match upload {
            Some(side) => side.upload.display().to_string(),
            None => format!("scratch {}", scratch.display()),
        }
    ));
    let (cfg, setup) = with(|s| (s.cfg.clone(), s.setup.clone()));
    let sclbench = partner::sclbench_exe(&cfg.sclbench, Path::new(&exe_dir()), &|p| p.is_file());
    let seen = write::look_seen();
    let target_hwnd = hwnd as usize;
    with(|s| s.online_restore_running = true);
    spawn_online_preview(OnlinePreviewJob {
        target: target_hwnd,
        project: project.clone(),
        program: program.cloned(),
        block: block.to_string(),
        scratch: scratch.to_path_buf(),
        upload: upload.cloned(),
        origin,
        setup,
        sclbench,
        seen,
        what,
    });
}

struct OnlinePreviewJob {
    target: usize,
    project: ProjectRef,
    program: Option<ProgramRef>,
    block: String,
    scratch: PathBuf,
    upload: Option<UploadProgramSide>,
    origin: Origin,
    setup: ComSetup,
    sclbench: Result<PathBuf, String>,
    seen: ChecksSeen,
    what: String,
}

fn spawn_online_preview(job: OnlinePreviewJob) {
    let OnlinePreviewJob {
        target,
        project,
        program,
        block,
        scratch,
        upload,
        origin,
        setup,
        sclbench,
        seen,
        what,
    } = job;
    std::thread::spawn(move || {
        let (result, scratch) = match &upload {
            Some(side) => {
                let result = crate::ops::write_build::online_restore::preview_upload_startup_values(
                    crate::ops::write_build::online_restore::UploadPreviewRequest {
                        project: &project,
                        program: program.as_ref(),
                        block: &block,
                        upload: crate::ops::write_build::online_restore::UploadPreview {
                            folder: &side.upload,
                            program: &side.program,
                            program_folder: side.folder.as_deref(),
                        },
                        sclbench,
                    },
                );
                (result, PathBuf::new())
            }
            None => {
                let result = crate::ops::write_build::online_restore::preview_startup_values(
                    crate::ops::write_build::online_restore::PreviewRequest {
                        project: &project,
                        program: program.as_ref(),
                        block: &block,
                        scratch: &scratch,
                        setup,
                        sclbench,
                        seen: &seen,
                    },
                );
                (result, scratch)
            }
        };
        let _ = origin;
        let end = preview_end(result);
        post_online_preview(target, what, project.name, block, scratch, end);
    });
}

fn preview_end(
    result: Result<crate::ops::write_build::online_restore::PreviewCounts, String>,
) -> RestoreEnd {
    match result {
        Ok(counts) => {
            let state = RestoreState::Preview {
                kept: counts.kept,
                from_cpu: counts.from_cpu,
                positional: counts.positional,
                copy: counts.copy,
                instance_fb: counts.instance_fb,
            };
            let summary = crate::ops::write_build::online_restore::progress_text(&state);
            RestoreEnd {
                state,
                ok: true,
                summary,
            }
        }
        Err(why) => RestoreEnd {
            state: RestoreState::Failed(why.clone()),
            ok: false,
            summary: why,
        },
    }
}

fn post_online_preview(
    target: usize,
    what: String,
    project: String,
    block: String,
    scratch: PathBuf,
    end: RestoreEnd,
) {
    let RestoreEnd { state, ok, summary } = end;
    let done = Box::new(Done {
        what,
        project: None,
        open: None,
        result: if ok { Ok(summary) } else { Err(summary) },
        quiet: true,
        event: None,
        online: None,
        online_diff: None,
        online_restore: Some(OnlineRestoreDone {
            project,
            block,
            state,
            scratch: (ok && scratch.is_dir()).then_some(scratch),
        }),
        compare: None,
        tia: None,
    });
    unsafe { PostMessageW(target as HWND, WM_DONE, 0, Box::into_raw(done) as LPARAM) };
}

/// Proposes names for a block marked with positional names, on a thread of its own: the
/// backup's older names for the same offsets/types first, then `sclbench name`; the window
/// gets progress and the outcome on the restore channel. Nothing is applied to the block.
pub(super) fn start_online_name(hwnd: HWND, ask: RestoreAsk) {
    let Some((project, program, _)) = restore_project() else {
        send_online_restore(RestoreUpdate {
            project: String::new(),
            block: ask.block,
            state: RestoreState::Failed(format!(
                "compare the project with the {} first",
                with(|s| s.online_origin).take_source()
            )),
        });
        return;
    };
    let target = OnlineTarget {
        project,
        program,
        manager: None,
        sync: None,
    };
    if let Some(what) = online_busy() {
        send_online_restore(RestoreUpdate {
            project: target.project.name.clone(),
            block: ask.block,
            state: RestoreState::Failed(format!("another run is going on: {what}")),
        });
        return;
    }
    let (cfg, _setup) = with(|s| (s.cfg.clone(), s.setup.clone()));
    let sclbench = partner::sclbench_exe(&cfg.sclbench, Path::new(&exe_dir()), &|p| p.is_file());
    let progress_cb = with(|s| s.online_restore.clone());
    with(|s| s.online_restore_running = true);
    log(&format!(
        "Name {} of {}: proposing names",
        ask.block, target.project.name
    ));
    spawn_online_name(OnlineNameJob {
        target: hwnd as usize,
        project: target.project.clone(),
        program: target.program.clone(),
        block: ask.block.clone(),
        sclbench,
        progress_cb,
    });
}

struct OnlineNameJob {
    target: usize,
    project: ProjectRef,
    program: Option<ProgramRef>,
    block: String,
    sclbench: Result<PathBuf, String>,
    progress_cb: Option<OnlineRestore>,
}

fn spawn_online_name(job: OnlineNameJob) {
    let OnlineNameJob {
        target,
        project,
        program,
        block,
        sclbench,
        progress_cb,
    } = job;
    std::thread::spawn(move || {
        let mut progress = |text: &str| {
            if let Some(cb) = &progress_cb {
                cb(RestoreUpdate {
                    project: project.name.clone(),
                    block: block.clone(),
                    state: RestoreState::NameProgress(text.to_string()),
                });
            }
        };
        let result = crate::ops::write_build::online_restore::names::take_list(
            crate::ops::write_build::online_restore::names::NameRequest {
                project: &project,
                block: &block,
                backup: None,
                program: program.as_ref(),
                folder: None,
                dry_run: false,
                sclbench,
                progress: &mut progress,
            },
        );
        let end = name_list_end(result);
        post_online_name(target, project.name, block, end);
    });
}

fn name_list_end(
    result: Result<crate::ops::write_build::online_restore::names::NameListing, String>,
) -> RestoreEnd {
    match result {
        Ok(crate::ops::write_build::online_restore::names::NameListing::Db(out)) => {
            let mut summary = out.summary.clone();
            for w in &out.warnings {
                summary.push_str(&format!("; {w}"));
            }
            RestoreEnd {
                state: RestoreState::NameList { list: out.list },
                ok: !out.error,
                summary,
            }
        }
        Ok(crate::ops::write_build::online_restore::names::NameListing::Code(out)) => {
            let mut summary = out.summary.clone();
            for w in &out.warnings {
                summary.push_str(&format!("; {w}"));
            }
            RestoreEnd {
                state: RestoreState::CodeList { list: out.list },
                ok: !out.error,
                summary,
            }
        }
        Err(why) => RestoreEnd {
            state: RestoreState::Failed(why.clone()),
            ok: false,
            summary: why,
        },
    }
}

/// Starts writing the confirmed names from the list on a thread of its own,
/// holding `s7daemon-write` while the `.sclb` edit and sync file are written.
pub(super) fn start_online_take_write(
    hwnd: HWND,
    ask: RestoreAsk,
    take: crate::desktop::online_diff::TakeSelection,
) {
    let Some((project, program, _)) = restore_project() else {
        send_online_restore(RestoreUpdate {
            project: String::new(),
            block: ask.block,
            state: RestoreState::Failed(format!(
                "compare the project with the {} first",
                with(|s| s.online_origin).take_source()
            )),
        });
        return;
    };
    let target = OnlineTarget {
        project,
        program,
        manager: None,
        sync: None,
    };
    if let Some(what) = online_busy() {
        send_online_restore(RestoreUpdate {
            project: target.project.name.clone(),
            block: ask.block,
            state: RestoreState::Failed(format!("another run is going on: {what}")),
        });
        return;
    }
    let origin = with(|s| s.online_origin);
    let upload = if origin == Origin::Upload {
        with(|s| s.upload_target.clone()).map(|t| UploadProgramSide {
            upload: t.upload,
            program: t.upload_program,
            folder: t.upload_folder,
        })
    } else {
        None
    };
    let (cfg, setup) = with(|s| (s.cfg.clone(), s.setup.clone()));
    let sclbench = partner::sclbench_exe(&cfg.sclbench, Path::new(&exe_dir()), &|p| p.is_file());
    let progress_cb = with(|s| s.online_restore.clone());
    with(|s| s.online_restore_running = true);
    log(&format!(
        "Name {} of {}: writing confirmed names",
        ask.block, target.project.name
    ));
    spawn_online_take_write(OnlineTakeJob {
        target: hwnd as usize,
        project: target.project.clone(),
        program: target.program.clone(),
        block: ask.block.clone(),
        selected: take.selected,
        expect: take.expect,
        sclbench,
        progress_cb,
        origin,
        upload,
        setup,
    });
}

struct OnlineTakeJob {
    target: usize,
    project: ProjectRef,
    program: Option<ProgramRef>,
    block: String,
    selected: Vec<String>,
    expect: String,
    sclbench: Result<PathBuf, String>,
    progress_cb: Option<OnlineRestore>,
    origin: Origin,
    upload: Option<UploadProgramSide>,
    setup: ComSetup,
}

fn spawn_online_take_write(job: OnlineTakeJob) {
    let OnlineTakeJob {
        target,
        project,
        program,
        block,
        selected,
        expect,
        sclbench,
        progress_cb,
        origin,
        upload,
        setup,
    } = job;
    std::thread::spawn(move || {
        let mut progress = |text: &str| {
            if let Some(cb) = &progress_cb {
                cb(RestoreUpdate {
                    project: project.name.clone(),
                    block: block.clone(),
                    state: RestoreState::NameProgress(text.to_string()),
                });
            }
        };
        if !crate::ops::write_build::online_restore::names::is_db_block(&block) {
            let scratch = std::env::temp_dir()
                .join("s7daemon-online-name-scratch")
                .join(crate::util::unique());
            let backup = match crate::sync::new_backup_path(&project, &crate::util::unique()) {
                Ok(path) => path,
                Err(why) => {
                    let end = RestoreEnd {
                        state: RestoreState::Failed(why.clone()),
                        ok: false,
                        summary: why,
                    };
                    post_online_name(target, project.name, block, end);
                    return;
                }
            };
            let seen = write::look_seen();
            let result = crate::ops::write_build::online_restore::write_code_names(
                crate::ops::write_build::online_restore::CodeWriteRequest {
                    project: &project,
                    program: program.as_ref(),
                    block: &block,
                    backup: None,
                    folder: None,
                    origin,
                    upload: upload.as_ref().map(|side| {
                        crate::ops::write_build::online_restore::UploadRestore {
                            folder: &side.upload,
                            program: &side.program,
                            program_folder: side.folder.as_deref(),
                        }
                    }),
                    scratch: &scratch,
                    backup_dir: &backup,
                    setup,
                    sclbench,
                    seen: &seen,
                    expect: &expect,
                    progress: &mut progress,
                },
            );
            let end = match result {
                Ok(outcome) => {
                    let mut summary = outcome.summary.clone();
                    if let Some(b) = &outcome.backup {
                        summary.push_str(&format!("; project backup: {b}"));
                    }
                    for w in &outcome.warnings {
                        summary.push_str(&format!("; {w}"));
                    }
                    RestoreEnd {
                        state: RestoreState::Done(outcome),
                        ok: true,
                        summary,
                    }
                }
                Err(why) => RestoreEnd {
                    state: RestoreState::Failed(why.clone()),
                    ok: false,
                    summary: why,
                },
            };
            post_online_name(target, project.name, block, end);
            return;
        }
        let req = crate::ops::write_build::online_restore::names::NameRequest {
            project: &project,
            block: &block,
            backup: None,
            program: program.as_ref(),
            folder: None,
            dry_run: false,
            sclbench,
            progress: &mut progress,
        };
        let result = crate::ops::write_build::online_restore::names::take_write(
            &req, &selected, &expect, false, false,
        );
        let end = take_write_end(result);
        post_online_name(target, project.name, block, end);
    });
}

fn take_write_end(
    result: Result<crate::desktop::online_diff::NameWriteOutcome, String>,
) -> RestoreEnd {
    match result {
        Ok(outcome) => {
            let mut summary = outcome.summary.clone();
            for w in &outcome.warnings {
                summary.push_str(&format!("; {w}"));
            }
            let ok = !outcome.error;
            RestoreEnd {
                state: RestoreState::NameWritten(outcome),
                ok,
                summary,
            }
        }
        Err(why) => RestoreEnd {
            state: RestoreState::Failed(why.clone()),
            ok: false,
            summary: why,
        },
    }
}

fn post_online_name(target: usize, project: String, block: String, end: RestoreEnd) {
    let RestoreEnd { state, ok, summary } = end;
    let event = Some(Finished {
        run: format!("Name {} of {}", block, project),
        report: serde_json::json!({
            "action": "online_name",
            "ok": ok,
            "summary": summary,
        }),
    });
    let done = Box::new(Done {
        what: format!("Name {} of {}", project, block),
        project: None,
        open: None,
        result: if ok { Ok(summary) } else { Err(summary) },
        quiet: true,
        event,
        online: None,
        online_diff: None,
        online_restore: Some(OnlineRestoreDone {
            project,
            block,
            state,
            scratch: None,
        }),
        compare: None,
        tia: None,
    });
    unsafe { PostMessageW(target as HWND, WM_DONE, 0, Box::into_raw(done) as LPARAM) };
}

/// One update to the online-diff window; without the gpui window (the classic menu) it goes to
/// the log only.
pub(super) fn send_online(update: OnlineUpdate) {
    match with(|s| s.online.clone()) {
        Some(online) => online(update),
        None => log(&format!(
            "online diff: {} ({})",
            update.project,
            update.state.summary()
        )),
    }
}

/// One block difference update to the online-diff window; without the gpui window the log only.
pub(super) fn send_online_diff(update: OnlineDiffUpdate) {
    match with(|s| s.online_diff.clone()) {
        Some(diff) => diff(update),
        None => log(&format!(
            "online difference {}: {}",
            update.block,
            update.state.summary()
        )),
    }
}

/// One "Take from CPU" update to the online-diff window; without the gpui window the log only.
pub(super) fn send_online_restore(update: RestoreUpdate) {
    match with(|s| s.online_restore.clone()) {
        Some(restore) => restore(update),
        None => log(&format!(
            "online restore {}: {}",
            update.block,
            crate::ops::write_build::online_restore::progress_text(&update.state)
        )),
    }
}
