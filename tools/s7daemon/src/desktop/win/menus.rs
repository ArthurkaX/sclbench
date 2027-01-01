use super::model::{Model, gather};
use super::run::start;
use super::settings::{open_settings, open_text, reload_settings, settings};
use super::*;

fn build_menu(items: &[Item]) -> HMENU {
    let menu = unsafe { CreatePopupMenu() };
    append_menu(menu, &menu::wire(items));
    menu
}

fn append_menu(menu: HMENU, lines: &[MenuLine]) {
    use sclbench_link::MenuKind;
    unsafe {
        for line in lines {
            match line.kind {
                MenuKind::Note => {
                    let t = wide(&line.text.replace('&', "&&"));
                    AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, t.as_ptr());
                }
                MenuKind::Separator => {
                    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                }
                MenuKind::Entry => {
                    let t = wide(&menu::classic_text(line));
                    let flags = if line.enabled.unwrap_or(false) {
                        MF_STRING
                    } else {
                        MF_STRING | MF_GRAYED
                    };
                    AppendMenuW(menu, flags, line.id.unwrap_or(0) as usize, t.as_ptr());
                }
                MenuKind::Submenu => {
                    let t = wide(&line.text);
                    let child = CreatePopupMenu();
                    append_menu(child, &line.submenu);
                    AppendMenuW(menu, MF_POPUP, child as usize, t.as_ptr());
                }
            }
        }
    }
}

/// The tray icon's menu lines, from the same builder `tray_menu` shows.
pub(super) fn tray_lines() -> Vec<Item> {
    let has_project = !detect_in(&scan()).0.is_empty();
    let (what, hotkey) = with(|s| {
        (
            if s.popup.is_some() { "window" } else { "menu" },
            s.hotkey.is_some().then(|| s.cfg.hotkey.clone()),
        )
    });
    menu::tray(has_project.then_some((what, hotkey.as_deref())))
}

pub(super) fn show(hwnd: HWND, asked: Instant, hotkey: bool) {
    // a failure of a project stays for its next show until the next run or Esc; a success is
    // shown once, as before
    with(|s| {
        if s.last_result
            .as_ref()
            .is_some_and(|r| r.ok || r.project.is_none())
        {
            s.last_result = None;
        }
    });
    let front_now = if hotkey {
        let fg = unsafe { GetForegroundWindow() };
        if fg.is_null() {
            Front::Other
        } else {
            Front::of(&super::foreground::seen(fg, None))
        }
    } else {
        Front::Manager
    };
    let kind = menu::choose_scene(front_now, None);
    with(|s| s.shown_kind = kind);
    let has_popup = with(|s| s.popup.is_some());
    if kind == menu::SceneKind::Tia {
        let state = super::model::tia_state_now();
        let built_ms = since_ms(asked);
        if !has_popup {
            show_tia_menu(hwnd, &state, asked);
            return;
        }
        hand_over_tia(state, asked, built_ms, hotkey, false, None);
        return;
    }
    let m = gather(!has_popup);
    let built_ms = since_ms(asked);
    log(&format!(
        "menu: {} project(s), active {:?}; model built in {built_ms:.1} ms: {}",
        m.infos.len(),
        m.active,
        m.parts
    ));
    if !has_popup {
        show_menu(hwnd, m, asked);
        return;
    }
    hand_over(m, asked, built_ms, hotkey, false, None);
}

/// The model again for the quick window showing: a run it followed ended, a sync folder's state
/// was read (`read`).
pub(super) fn refresh(read: bool) {
    refresh_saying(if read { "a state read" } else { "asked" }, None);
}

/// The model again for the quick window showing, and why; `reloaded`: what 8 Reload said, for
/// the settings page it stays on.
pub(super) fn refresh_saying(why: &str, reloaded: Option<String>) {
    let asked = Instant::now();
    let kind = with(|s| s.shown_kind);
    if kind == menu::SceneKind::Tia {
        let state = with(|s| {
            s.tia
                .active_pid
                .map(|p| s.tia.current(p))
                .unwrap_or(menu::TiaMenuState::Reading)
        });
        let built_ms = since_ms(asked);
        hand_over_tia(state, asked, built_ms, false, true, reloaded);
        return;
    }
    let m = gather(false);
    let built_ms = since_ms(asked);
    log(&format!(
        "window: model again ({why}) in {built_ms:.1} ms: {}",
        m.parts
    ));
    hand_over(m, asked, built_ms, false, true, reloaded);
}

fn hand_over_tia(
    state: menu::TiaMenuState,
    asked: Instant,
    built_ms: f64,
    hotkey: bool,
    refresh: bool,
    reloaded: Option<String>,
) {
    let (live, tia_hwnd) = with(|s| (s.run.clone(), s.tia_hwnd));
    let busy = super::model::current_busy();
    let (pages, first) = quick::tia_pages(&state, &busy);
    let shown = Shown {
        pages,
        first,
        // Owner is TIA Portal's root window so the popup centers over it and returns focus there.
        manager: (tia_hwnd != 0).then_some(tia_hwnd),
        received: asked,
        built_ms,
        hotkey,
        live,
        refresh,
        hide: false,
        settings: settings(reloaded),
    };
    let popup = with(|s| s.popup.take());
    if let Some(p) = popup {
        p(shown);
        with(|s| s.popup = Some(p));
    }
}

fn show_tia_menu(hwnd: HWND, state: &menu::TiaMenuState, asked: Instant) {
    let running = with(|s| s.run.is_some());
    let menu = build_menu(&menu::tia_menu(state, running));
    let tia_hwnd = with(|s| s.tia_hwnd);
    with(|s| s.menu_asked = Some(asked));
    let chosen = unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        if id == 0 && tia_hwnd != 0 {
            SetForegroundWindow(tia_hwnd as HWND);
        }
        id as u32
    };
    with(|s| s.menu_asked = None);
    if chosen != 0 {
        run_command(hwnd, chosen, &[]);
    }
}

/// The model to the quick window: to show, or (`refresh`) to fill in place if it shows.
fn hand_over(
    m: Model,
    asked: Instant,
    built_ms: f64,
    hotkey: bool,
    refresh: bool,
    reloaded: Option<String>,
) {
    let (pages, first) = quick::pages(&m.infos, m.active, &m.busy, m.manager_open);
    let shown = Shown {
        pages,
        first,
        manager: m.manager.map(|h| h as isize),
        received: asked,
        built_ms,
        hotkey,
        live: m.live,
        refresh,
        hide: false,
        settings: settings(reloaded),
    };
    // the hook outside the state's borrow: it may log, the popup's thread may post back at once
    let popup = with(|s| {
        s.shown = m.infos;
        s.popup.take()
    });
    if let Some(p) = popup {
        p(shown);
        with(|s| s.popup = Some(p));
    }
    // the model holds every state stored before it was built
    sent();
}

fn show_menu(hwnd: HWND, m: Model, asked: Instant) {
    let Model {
        infos,
        active,
        busy,
        manager,
        manager_open,
        ..
    } = m;
    let menu = build_menu(&menu::build(&infos, active, &busy, manager_open));
    with(|s| s.menu_asked = Some(asked));
    let chosen = unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        let key_ms = message_age_ms();
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        // the menu took the foreground for the tray's hidden window: closed without a command, it
        // would stay there, the Manager inactive and the hotkey off until a click on the Manager
        if id == 0
            && let Some(m) = manager
        {
            SetForegroundWindow(m);
        }
        log(&format!(
            "menu: closed {:.1} ms after the hotkey, command {id}; the key that closed it was handled {key_ms} ms after it was posted",
            since_ms(asked)
        ));
        id as u32
    };
    with(|s| s.menu_asked = None);
    run_command(hwnd, chosen, &infos);
}

/// The tray icon's right click: Open window (when a project is open), Open log, Open
/// s7daemon.ini, Exit, whatever the Manager does: without a Manager the left click has nothing
/// to run, and s7daemon must still end. The foreground taken before the menu (or it does not
/// close on a click outside) and the empty message after it, as `TrackPopupMenu`'s remarks say;
/// closed without a command, the foreground goes back where it was.
pub(super) fn tray_menu(hwnd: HWND, at: POINT) {
    let has_project = !detect_in(&scan()).0.is_empty();
    let items = tray_lines();
    let menu = build_menu(&items);
    let chosen = unsafe {
        let before = GetForegroundWindow();
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            at.x,
            at.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        if id == 0 && !before.is_null() {
            SetForegroundWindow(before);
        }
        id as u32
    };
    log(&format!(
        "tray menu: project {has_project}, command {chosen}"
    ));
    run_command(hwnd, chosen, &[]);
}

/// A command of either menu, by its id: the same path as a click; an error goes to the log and
/// a balloon.
pub(super) fn run_command(hwnd: HWND, chosen: u32, infos: &[ProjectInfo]) {
    run_command_with(hwnd, chosen, infos, None);
}

pub(super) fn run_command_with(
    hwnd: HWND,
    chosen: u32,
    infos: &[ProjectInfo],
    message: Option<String>,
) {
    if let Err(e) = execute_command_in(hwnd, chosen, infos, message) {
        let what = command_label(chosen, infos);
        log(&format!("{what}: {e}"));
        balloon(hwnd, &what, &e, true);
        if matches!(Command::from_id(chosen), Some(Command::Run(..))) {
            let project = match Command::from_id(chosen) {
                Some(Command::Run(i, _)) => infos.get(i).map(|info| info.project.key()),
                _ => None,
            };
            with(|s| {
                s.last_result = Some(RunResult {
                    what: what.clone(),
                    ok: false,
                    text: e.clone(),
                    project,
                    open: None,
                })
            });
        }
        if changed() {
            refresh(false);
        }
    }
}

fn command_label(chosen: u32, infos: &[ProjectInfo]) -> String {
    match Command::from_id(chosen) {
        Some(Command::Run(i, action)) => infos.get(i).map_or_else(
            || action.title().to_string(),
            |info| format!("{} of {}", action.title(), info.project.name),
        ),
        Some(command) => command.title().into(),
        None => format!("command {chosen}"),
    }
}

/// Runs a command of the menu; `Ok(Some(run))` when it started a run (its name), `Ok(None)`
/// when it only did something at once.
pub(super) fn execute_command(
    hwnd: HWND,
    chosen: u32,
    infos: &[ProjectInfo],
) -> Result<Option<String>, String> {
    execute_command_in(hwnd, chosen, infos, None)
}

fn execute_command_in(
    hwnd: HWND,
    chosen: u32,
    infos: &[ProjectInfo],
    message: Option<String>,
) -> Result<Option<String>, String> {
    match Command::from_id(chosen) {
        None => Err(format!("unknown command {chosen}")),
        Some(Command::Quit) => {
            unsafe { DestroyWindow(hwnd) };
            Ok(None)
        }
        Some(Command::OpenSettings) => {
            open_settings(hwnd);
            Ok(None)
        }
        Some(Command::OpenWindow) => {
            show(hwnd, Instant::now(), false);
            Ok(None)
        }
        Some(Command::OpenLog) => {
            open_text(&format!("{}\\daemon.log", local_app_dir()));
            Ok(None)
        }
        Some(Command::ReloadSettings) => {
            reload_settings(hwnd);
            Ok(None)
        }
        Some(Command::Run(i, action)) => {
            let info = infos
                .get(i)
                .ok_or_else(|| format!("no project {i} in the menu"))?;
            if action == Action::Compare {
                super::online::start_compare_window(hwnd, info, true)
            } else {
                start(hwnd, action, info, message.as_deref())
            }
        }
        Some(Command::Branch(i)) => {
            let _ = infos
                .get(i)
                .ok_or_else(|| format!("no project {i} in the menu"))?;
            Err(menu::quick_only(Command::Branch(i))
                .unwrap_or_default()
                .into())
        }
        Some(Command::Evidence(i)) => {
            let _ = infos
                .get(i)
                .ok_or_else(|| format!("no project {i} in the menu"))?;
            Err(menu::quick_only(Command::Evidence(i))
                .unwrap_or_default()
                .into())
        }
        Some(Command::CreateSclb(i)) => {
            let _ = infos
                .get(i)
                .ok_or_else(|| format!("no project {i} in the menu"))?;
            Err(menu::quick_only(Command::CreateSclb(i))
                .unwrap_or_default()
                .into())
        }
        Some(Command::CompareUpload(i)) => {
            let info = infos
                .get(i)
                .ok_or_else(|| format!("no project {i} in the menu"))?;
            match message {
                Some(text) => {
                    let choice = crate::s7p_read::upload::UploadChoice::decode(&text)?;
                    super::online::start_upload_choice(hwnd, info, choice, true)
                }
                None => super::online::start_upload(hwnd, info),
            }
        }
        Some(Command::TiaExport) => start_tia_export(hwnd).map(Some),
        Some(Command::TiaOpenSync) => open_tia_sync().map(Some),
        Some(Command::TiaNewProject) => match message {
            Some(path) => select_tia_build(&path).map(Some),
            None => {
                Err("needs the window: open Alt+Q over TIA Portal to pick tia-order.txt".into())
            }
        },
        Some(Command::TiaCreateStart) => start_tia_create(hwnd).map(Some),
        Some(Command::TiaCreateCopyDevicePath) => copy_tia_device_path().map(Some),
        Some(Command::TiaCreateBack) => tia_create_back().map(Some),
    }
}

fn active_tia_free_pid() -> Result<u32, String> {
    let pid = with(|s| s.tia.active_pid).ok_or("no TIA Portal window active")?;
    match with(|s| s.tia.current(pid)) {
        menu::TiaMenuState::Disabled {
            pid: Some(free_pid),
            reason,
            ..
        } if menu::is_free_tia(&reason) => Ok(free_pid),
        menu::TiaMenuState::Create { pid: cpid, .. } => Ok(cpid),
        menu::TiaMenuState::Ready { .. } => Err("close the project in TIA first".into()),
        menu::TiaMenuState::Disabled { reason, .. } => Err(reason),
        menu::TiaMenuState::Reading => Err("reading TIA Portal processes...".into()),
    }
}

fn select_tia_build(path: &str) -> Result<String, String> {
    let pid = active_tia_free_pid()?;
    let plan = crate::step7::tia::create::inspect_build(std::path::Path::new(path))?;
    let target = crate::step7::tia::create::default_project_dir(&plan.dir);
    let device_file = plan.device_file.to_string_lossy().into_owned();
    let target_dir = target.to_string_lossy().into_owned();
    let build_dir = plan.dir.to_string_lossy().into_owned();
    let count = plan.files.len();
    let state = menu::TiaMenuState::Create {
        pid,
        build_dir: build_dir.clone(),
        block_count: count,
        device: plan.device,
        device_file,
        target_dir,
        note: None,
    };
    with(|s| s.tia.pending_create = Some(state));
    refresh(false);
    Ok(build_dir)
}

fn copy_tia_device_path() -> Result<String, String> {
    let pending = with(|s| s.tia.pending_create.clone());
    match pending {
        Some(menu::TiaMenuState::Create { device_file, .. }) => Ok(device_file),
        _ => Err("no build selected".into()),
    }
}

fn tia_create_back() -> Result<String, String> {
    with(|s| s.tia.pending_create = None);
    refresh(false);
    Ok("back".into())
}

fn start_tia_create(hwnd: HWND) -> Result<String, String> {
    let pending = with(|s| s.tia.pending_create.clone());
    let Some(menu::TiaMenuState::Create {
        pid,
        build_dir,
        device,
        target_dir,
        ..
    }) = pending
    else {
        return Err("no build selected".into());
    };
    let device = device.ok_or("no CPU known: put it into tia-device.txt")?;
    if with(|s| s.run.is_some()) {
        return Err("wait: another run is going on".into());
    }
    let plan = crate::step7::tia::create::inspect_build(std::path::Path::new(&build_dir))?;
    let into = std::path::PathBuf::from(&target_dir);
    let proj_name = into
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Project".into());
    let what = format!("TIA create {proj_name}");
    let live = crate::progress::Live::new(&what);
    live.meter.set_stage(
        crate::progress::Stage {
            phase: crate::progress::Phase::Named("import"),
            done: Some(0),
            total: Some(plan.files.len()),
        },
        None,
    );
    let tia_hwnd = with(|s| s.tia_hwnd);
    crate::desktop::tray::set_tia_run_pid(pid);
    super::run::begin_run(hwnd, &live, &what, &target_dir, false);
    super::run::watch_progress(what.clone(), live.meter.clone());
    if tia_hwnd != 0 {
        unsafe { SetForegroundWindow(tia_hwnd as HWND) };
    }
    set_tip(hwnd, "TIA Portal asks for permission: answer Yes there");
    let target = hwnd as usize;
    let run_name = what.clone();
    std::thread::spawn(move || {
        struct ClearTiaRun;
        impl Drop for ClearTiaRun {
            fn drop(&mut self) {
                crate::desktop::tray::set_tia_run_pid(0);
            }
        }
        let _clear_tia = ClearTiaRun;
        let _attached = crate::progress::attach(live.meter.clone());
        let mut announce_cb = |chosen: u32| {
            log(&format!("tia create: attaching to pid {chosen}"));
        };
        let mut prog_cb = |p: &crate::step7::tia::protocol::Progress| {
            crate::progress::set(
                crate::progress::Stage {
                    phase: crate::progress::Phase::Named("import"),
                    done: Some(p.done),
                    total: Some(p.total),
                },
                p.item.clone(),
            );
        };
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            crate::step7::tia::create::run_create(
                Some(pid),
                &plan,
                &into,
                &device,
                &proj_name,
                &mut announce_cb,
                &mut prog_cb,
            )
        }));
        live.meter.finish();
        let (done_res, note, open) = match caught {
            Ok(Ok((res, log_path))) => {
                let line = crate::step7::tia::create::result_with_graphic(
                    crate::step7::tia::create::summary_line(&res, log_path.as_deref()),
                    &plan.graphic,
                    &device,
                );
                let ok = res.error.is_none() && res.errors == 0 && res.blocks.iter().all(|b| b.ok);
                let open_path = log_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned())
                    .or_else(|| (!res.project_path.is_empty()).then_some(res.project_path));
                (
                    if ok {
                        Ok(line.clone())
                    } else {
                        Err(line.clone())
                    },
                    Some(line),
                    open_path,
                )
            }
            Ok(Err(crate::step7::tia::protocol::TiaError::PermissionRefused(_))) => {
                let msg = "not created: TIA Portal refused the access".to_string();
                (Err(msg.clone()), Some(msg), None)
            }
            Ok(Err(e)) => {
                let msg = e.to_string();
                (Err(msg.clone()), Some(msg), None)
            }
            Err(_) => {
                let msg = "TIA create panicked".to_string();
                (Err(msg.clone()), Some(msg), None)
            }
        };
        let ok = done_res.is_ok();
        let message = match &done_res {
            Ok(m) | Err(m) => m.clone(),
        };
        let done = Box::new(Done {
            what: what.clone(),
            project: Some(proj_name),
            open,
            result: done_res,
            quiet: false,
            event: Some(sclbench_link::Finished {
                run: what,
                report: serde_json::json!({ "ok": ok, "message": message }),
            }),
            online: None,
            online_diff: None,
            online_restore: None,
            compare: None,
            tia: Some(done::TiaDone {
                pid,
                sync_dir: None,
                note,
            }),
        });
        unsafe { PostMessageW(target as HWND, WM_DONE, 0, Box::into_raw(done) as LPARAM) };
    });
    Ok(run_name)
}

fn active_tia_ready() -> Result<(u32, String, String), String> {
    let pid = with(|s| s.tia.active_pid).ok_or("no TIA Portal window active")?;
    match with(|s| s.tia.current(pid)) {
        menu::TiaMenuState::Ready {
            project,
            sync_dir,
            pid,
            ..
        } => Ok((pid, project, sync_dir)),
        menu::TiaMenuState::Disabled { reason, .. } => Err(reason),
        menu::TiaMenuState::Create { .. } => Err("creating a project from a build".into()),
        menu::TiaMenuState::Reading => Err("reading TIA Portal processes...".into()),
    }
}

fn open_tia_sync() -> Result<String, String> {
    let (_, _, sync_dir) = active_tia_ready()?;
    if sync_dir.is_empty() || !std::path::Path::new(&sync_dir).is_dir() {
        return Err("sync folder does not exist yet".into());
    }
    open_path(&sync_dir);
    Ok(sync_dir)
}

fn start_tia_export(hwnd: HWND) -> Result<String, String> {
    let (pid, project, sync_dir) = active_tia_ready()?;
    if with(|s| s.run.is_some()) {
        return Err("wait: another run is going on".into());
    }
    let sync_path = std::path::PathBuf::from(&sync_dir);
    if !with(|s| s.tia.try_start_sync(&sync_path)) {
        return Err("wait: sync of this folder is already running".into());
    }
    let what = format!("TIA export of {project}");
    let live = crate::progress::Live::new(&what);
    let git = with(|s| s.cfg.git_program.clone());
    let tia_hwnd = with(|s| s.tia_hwnd);
    crate::desktop::tray::set_tia_run_pid(pid);
    super::run::begin_run(hwnd, &live, &what, &sync_dir, false);
    super::run::watch_progress(what.clone(), live.meter.clone());
    // Hide the quick window and return focus to TIA Portal so its Openness dialog is unobstructed.
    if tia_hwnd != 0 {
        unsafe { SetForegroundWindow(tia_hwnd as HWND) };
    }
    set_tip(hwnd, "TIA Portal asks for permission: answer Yes there");
    let target = hwnd as usize;
    let project_key = project.clone();
    // the name `choose --wait` waits for: the same as the `progress` and `done` events'
    let run_name = what.clone();
    std::thread::spawn(move || {
        struct ClearTiaRun;
        impl Drop for ClearTiaRun {
            fn drop(&mut self) {
                crate::desktop::tray::set_tia_run_pid(0);
            }
        }
        let _clear_tia = ClearTiaRun;
        let _attached = crate::progress::attach(live.meter.clone());
        let mut status_cb = |msg: &str| {
            log(&format!("tia export: {msg}"));
        };
        let mut prog_cb = |p: &crate::step7::tia::protocol::Progress| {
            crate::progress::phase(crate::progress::Phase::Generate);
            crate::progress::count(p.done, p.total);
            if let Some(item) = &p.item {
                crate::progress::item(item);
            }
        };
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            crate::step7::tia::sync::sync_live(Some(pid), None, &git, &mut status_cb, &mut prog_cb)
        }));
        live.meter.finish();
        let (done_res, note, open) = match caught {
            Ok(Ok(sr)) => {
                let mut line = sr.plan.summary_line();
                let mut details = sr.plan.kept_edited_lines();
                for name in &sr.plan.protected {
                    details.push(format!("{name} protected"));
                }
                for (name, err) in &sr.plan.failed {
                    details.push(format!("{name} failed: {err}"));
                }
                if !details.is_empty() {
                    line.push_str(&format!(" ({})", details.join("; ")));
                }
                let ok_msg = line.clone();
                let open_path = Some(sr.sync_root.to_string_lossy().into_owned());
                (
                    if sr.plan.has_errors() {
                        Err(ok_msg)
                    } else {
                        Ok(ok_msg)
                    },
                    Some(line),
                    open_path,
                )
            }
            Ok(Err(crate::step7::tia::protocol::TiaError::PermissionRefused(_))) => {
                let msg = "not exported: TIA Portal refused the access".to_string();
                (Err(msg.clone()), Some(msg), None)
            }
            Ok(Err(e)) => {
                let msg = e.to_string();
                (Err(msg.clone()), Some(msg), None)
            }
            Err(_) => {
                let msg = "TIA export panicked".to_string();
                (Err(msg.clone()), Some(msg), None)
            }
        };
        let ok = done_res.is_ok();
        let message = match &done_res {
            Ok(m) | Err(m) => m.clone(),
        };
        let done = Box::new(Done {
            what: what.clone(),
            project: Some(project_key),
            open,
            result: done_res,
            quiet: false,
            event: Some(sclbench_link::Finished {
                run: what,
                report: serde_json::json!({ "ok": ok, "message": message }),
            }),
            online: None,
            online_diff: None,
            online_restore: None,
            compare: None,
            tia: Some(done::TiaDone {
                pid,
                sync_dir: Some(sync_path),
                note,
            }),
        });
        unsafe { PostMessageW(target as HWND, WM_DONE, 0, Box::into_raw(done) as LPARAM) };
    });
    Ok(run_name)
}
