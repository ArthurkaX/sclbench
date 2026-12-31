use super::done::{
    CompareDone, CompareTarget, Done, OnlineDiffDone, OnlineDone, OnlineRestoreDone,
};
use super::foreground::follow_foreground;
use super::menus::{refresh, run_command_with, show, tray_menu};
use super::model::{Read, prefetch};
use super::online::{
    clean_online_scratches, compare_diff_state, request_online_cleanup, send_online,
    send_online_diff, send_online_restore, start_compare_window, start_online_diff,
    start_online_name, start_online_restore, start_online_take_write, start_online_target,
    start_upload_target,
};
use super::settings::open_path;
use super::*;
use crate::desktop::menu::RunResult;

fn handle_hotkey(hwnd: HWND) -> LRESULT {
    let asked = Instant::now();
    log(&format!(
        "hotkey: WM_HOTKEY taken {} ms after it was posted",
        message_age_ms()
    ));
    show(hwnd, asked, true);
    0
}

/// The upload comparison's `Change…` picked another upload folder: remember it and compare
/// again, or put the failure in the open comparison window.
fn handle_online_upload(hwnd: HWND, lparam: LPARAM) -> LRESULT {
    let folder = unsafe { *Box::from_raw(lparam as *mut String) };
    match super::online::change_upload(hwnd, &folder, true) {
        Ok(_) => {}
        Err(why) => {
            let (project, manager) = with(|s| {
                s.upload_target
                    .as_ref()
                    .map(|t| (t.project.name.clone(), t.manager))
                    .unwrap_or_default()
            });
            log(&format!("change upload: {why}"));
            send_online(OnlineUpdate {
                project,
                manager,
                state: OnlineState::Failed(why),
                origin: crate::desktop::online_diff::Origin::Upload,
                present: true,
            });
        }
    }
    0
}

fn handle_online_refresh(hwnd: HWND) -> LRESULT {
    if with(|s| s.run.is_some() || s.online_diff_running || s.online_restore_running) {
        log("comparison refresh: a run is going on");
    } else {
        with(|s| s.online_cleanup = false);
        clean_online_scratches();
        if with(|s| s.online_origin == crate::desktop::online_diff::Origin::Step7) {
            let target = with(|s| s.compare_target.clone());
            if let Some(t) = target {
                let cfg = with(|s| s.cfg.clone());
                let mut info = crate::ops::state::project_info(&t.project, &cfg.git, None);
                info.sync = t.sync.clone();
                if let Err(e) = start_compare_window(hwnd, &info, false) {
                    log(&format!("compare refresh: {e}"));
                }
            } else {
                log("compare refresh: no project compared yet");
            }
        } else if with(|s| s.online_origin == crate::desktop::online_diff::Origin::Upload) {
            let target = with(|s| s.upload_target.clone());
            if let Some(t) = target {
                if let Err(e) = start_upload_target(hwnd, t, false) {
                    log(&format!("upload compare refresh: {e}"));
                }
            } else {
                log("upload compare refresh: no upload compared yet");
            }
        } else if let Some(t) = with(|s| s.online_target.clone()) {
            if let Err(e) =
                start_online_target(hwnd, t.project, t.program, t.manager, t.sync, false)
            {
                log(&format!("online diff refresh: {e}"));
            }
        } else {
            log("online diff refresh: no project compared yet");
        }
    }
    0
}

fn handle_online_diff(hwnd: HWND, lparam: LPARAM) -> LRESULT {
    let ask = unsafe { *Box::from_raw(lparam as *mut DiffAsk) };
    log(&format!(
        "online difference asked: {} (project side {}, ignore label names {})",
        ask.block,
        if ask.offline { "yes" } else { "none" },
        ask.ignore_label_names
    ));
    if with(|s| s.online_origin == crate::desktop::online_diff::Origin::Step7) {
        let target = with(|s| s.compare_target.clone());
        if let Some(t) = target {
            send_online_diff(OnlineDiffUpdate {
                project: t.project.name.clone(),
                block: ask.block.clone(),
                state: compare_diff_state(&t, &ask.block),
            });
        }
        return 0;
    }
    start_online_diff(hwnd, ask);
    0
}

fn handle_online_restore(hwnd: HWND, lparam: LPARAM) -> LRESULT {
    let ask = unsafe { *Box::from_raw(lparam as *mut RestoreAsk) };
    if with(|s| s.online_origin == crate::desktop::online_diff::Origin::Step7) {
        log(&format!(
            "compare window: restore is not available ({})",
            ask.block
        ));
        return 0;
    }
    if let Some(take) = ask.take.clone() {
        log(&format!("online take names asked: {}", ask.block));
        start_online_take_write(hwnd, ask, take);
        return 0;
    }
    if ask.name {
        log(&format!("online name asked: {}", ask.block));
        start_online_name(hwnd, ask);
        return 0;
    }
    log(&format!(
        "online restore asked: {} (keep startup {}, update source {}, source only {})",
        ask.block, ask.keep_startup, ask.update_source, ask.source_only
    ));
    start_online_restore(hwnd, ask);
    0
}

fn handle_state(lparam: LPARAM) -> LRESULT {
    let read = unsafe { Box::from_raw(lparam as *mut Read) };
    log(&format!(
        "state of {} read in the background in {:.0} ms: {}",
        read.dir.display(),
        read.ms,
        read.state.status
    ));
    with(|s| s.states.store(&read.dir, read.mark, read.state));
    if changed() {
        refresh(true);
    }
    0
}

fn handle_tia_state(lparam: LPARAM) -> LRESULT {
    let read = unsafe { Box::from_raw(lparam as *mut super::model::TiaRead) };
    let (state, alive) = super::model::classify_tia_read(read.pid, read.res);
    let shown = with(|s| s.tia.apply_state(read.pid, state, alive.as_deref()));
    if shown {
        refresh(true);
    }
    0
}

fn handle_tip(hwnd: HWND) -> LRESULT {
    if let Some(run) = with(|s| s.run.clone()) {
        // Keep the TIA permission prompt tip visible until the first progress arrives.
        let waiting_tia = (run.what.starts_with("TIA export of ")
            || run.what.starts_with("TIA create "))
            && run.meter.stage().is_none();
        if !waiting_tia {
            set_tip(hwnd, &run.tip());
        }
    }
    0
}

fn handle_choose(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let infos = with(|s| s.shown.clone());
    let message = if lparam == 0 {
        None
    } else {
        Some(*unsafe { Box::from_raw(lparam as *mut String) })
    };
    log(&format!("popup chose command {wparam}"));
    run_command_with(hwnd, wparam as u32, &infos, message);
    0
}

fn handle_tray(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match (lparam & 0xFFFF) as u32 {
        NIN_SELECT | NIN_KEYSELECT => show(hwnd, Instant::now(), false),
        // the anchor in screen coordinates: the click, or the icon for Shift+F10
        WM_CONTEXTMENU => tray_menu(
            hwnd,
            POINT {
                x: (wparam & 0xFFFF) as u16 as i16 as i32,
                y: ((wparam >> 16) & 0xFFFF) as u16 as i16 as i32,
            },
        ),
        NIN_BALLOONUSERCLICK => {
            if let Some(p) = with(|s| s.last_open.clone()) {
                open_path(&p);
            }
        }
        _ => {}
    }
    0
}

fn log_done(done: &Done) {
    let stage = with(|s| {
        let stage = s.run.as_ref().and_then(|r| r.meter.stage());
        if s.run.as_ref().is_some_and(|r| r.what == done.what) {
            s.run = None;
            s.run_dir = None;
            s.run_started = None;
            if s.stray_events > 0 {
                log(&format!(
                    "{} foreground event(s) during the run for a window not in front (the last {}): not followed",
                    s.stray_events, s.stray_last
                ));
            }
        }
        if let Some(td) = &done.tia {
            menu::apply_tia_done(&mut s.tia, td.pid, td.sync_dir.as_deref(), td.note.clone());
        }
        s.last_open = done.open.clone();
        stage
    });
    if let Some(td) = &done.tia {
        super::model::read_tia_later(td.pid);
    }
    log(&format!(
        "{}: {:?} (last stage {})",
        done.what,
        done.result,
        stage.map_or("none".into(), |s| s.to_string())
    ));
}

fn finish_online(online: Option<OnlineDone>) {
    let Some(online) = online else {
        return;
    };
    if let Some(program) = &online.program {
        with(|s| {
            if let Some(t) = &mut s.online_target
                && t.program.is_none()
            {
                t.program = Some(program.clone());
            }
        });
    }
    send_online(OnlineUpdate {
        project: online.project,
        manager: online.manager,
        state: online.state,
        origin: online.origin,
        present: false,
    });
}

fn finish_compare(compare: Option<CompareDone>) {
    let Some(compare) = compare else {
        return;
    };
    if !matches!(compare.state, OnlineState::Connected(_)) {
        log(&format!(
            "compare: {:?}",
            match &compare.state {
                OnlineState::Failed(e) | OnlineState::NoConnection(e) => e.clone(),
                _ => String::new(),
            }
        ));
        // F5 from an open compare window: replace its loading state with the error.
        if with(|s| s.online_origin == crate::desktop::online_diff::Origin::Step7) {
            send_online(OnlineUpdate {
                project: compare.project,
                manager: compare.manager,
                state: compare.state,
                origin: crate::desktop::online_diff::Origin::Step7,
                present: false,
            });
        }
        return;
    }
    with(|s| {
        s.online_origin = crate::desktop::online_diff::Origin::Step7;
        s.compare_target = Some(CompareTarget {
            project: compare.info_project,
            sync: compare.sync,
            disk_dir: compare.disk_dir,
            step7_dir: compare.step7_dir,
            notes: compare.notes,
            errors: compare.errors,
        });
    });
    send_online(OnlineUpdate {
        project: compare.project,
        manager: compare.manager,
        state: compare.state,
        origin: crate::desktop::online_diff::Origin::Step7,
        present: false,
    });
}

fn finish_online_diff(diff: Option<OnlineDiffDone>) {
    let Some(diff) = diff else {
        return;
    };
    with(|s| {
        s.online_diff_running = false;
        if matches!(diff.state, DiffState::Ready(_)) && diff.scratch.is_dir() {
            s.online_uploads
                .insert(diff.block.to_ascii_uppercase(), diff.scratch.clone());
        }
    });
    let cleanup = with(|s| std::mem::replace(&mut s.online_cleanup, false));
    if cleanup {
        clean_online_scratches();
    }
    send_online_diff(OnlineDiffUpdate {
        project: diff.project,
        block: diff.block,
        state: diff.state,
    });
}

fn finish_online_restore(restore: Option<OnlineRestoreDone>) {
    let Some(restore) = restore else {
        return;
    };
    with(|s| s.online_restore_running = false);
    let cleanup = with(|s| std::mem::replace(&mut s.online_cleanup, false));
    if cleanup {
        clean_online_scratches();
    } else if let Some(scratch) = &restore.scratch
        && scratch.is_dir()
    {
        // the startup-values read's upload serves the write that follows
        with(|s| {
            s.online_uploads
                .insert(restore.block.to_ascii_uppercase(), scratch.clone());
        });
    }
    send_online_restore(RestoreUpdate {
        project: restore.project,
        block: restore.block,
        state: restore.state,
    });
}

fn handle_done(hwnd: HWND, lparam: LPARAM) -> LRESULT {
    let done = unsafe { Box::from_raw(lparam as *mut Done) };
    log_done(&done);
    if !done.quiet {
        let ok = done.result.is_ok();
        let text = match &done.result {
            Ok(text) | Err(text) => text.clone(),
        };
        with(|s| {
            s.last_result = Some(RunResult {
                what: done.what.clone(),
                ok,
                text,
                project: done.project.clone(),
                open: done.open.clone(),
            });
        });
    }
    if done.tia.is_some() {
        crate::desktop::tray::set_tia_run_pid(0);
    }
    unsafe { KillTimer(hwnd, TIP_TIMER) };
    set_tip(hwnd, TIP);
    set_icon(hwnd, with(|s| s.run.is_some()));
    // a window of the run in front kept the hotkey: without the run it is not ours
    follow_foreground(None);
    // the folder the run wrote, read before the next show asks for it
    prefetch();
    let Done {
        what,
        open: _,
        result,
        quiet,
        event,
        online,
        online_diff,
        online_restore,
        compare,
        project: _,
        tia: _,
    } = *done;
    if let Some(event) = &event {
        serve::send(&Event::Done(event.clone()));
    }
    serve::publish();
    finish_online(online);
    finish_compare(compare);
    finish_online_diff(online_diff);
    finish_online_restore(online_restore);
    super::online::start_pending_online_diff(hwnd);
    if !quiet {
        match &result {
            Ok(text) => balloon(hwnd, &what, text, false),
            Err(text) => balloon(hwnd, &format!("{}: problems", what), text, true),
        }
    }
    if changed() {
        refresh(false);
    }
    0
}

pub(super) unsafe extern "system" fn wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_HOTKEY if wparam as i32 == HOTKEY_ID => handle_hotkey(hwnd),
        WM_REFRESH => {
            refresh(false);
            0
        }
        WM_ONLINE_REFRESH => handle_online_refresh(hwnd),
        WM_ONLINE_DIFF => handle_online_diff(hwnd, lparam),
        WM_ONLINE_RESTORE => handle_online_restore(hwnd, lparam),
        WM_ONLINE_UPLOAD => handle_online_upload(hwnd, lparam),
        WM_ONLINE_CLOSE => {
            request_online_cleanup();
            0
        }
        serve::WM_LINK => {
            serve::answer(hwnd, lparam);
            0
        }
        WM_TIMER if wparam == serve::LINK_TIMER => {
            serve::watch();
            0
        }
        WM_STATE => handle_state(lparam),
        WM_TIA_STATE => handle_tia_state(lparam),
        WM_TIMER if wparam == TIP_TIMER => handle_tip(hwnd),
        WM_TIMER if wparam == FRONT_TIMER => super::foreground::handle_front_timer(hwnd),
        WM_CHOOSE => handle_choose(hwnd, wparam, lparam),
        WM_DISMISS => {
            with(|s| s.last_result = None);
            if changed() {
                refresh(false);
            }
            0
        }
        WM_TRAY => handle_tray(hwnd, wparam, lparam),
        WM_DONE => handle_done(hwnd, lparam),
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }
        // Explorer restarted: the icon is gone. (Messages before the state is set, during
        // CreateWindowExW, fall through to DefWindowProcW.)
        _ if msg != 0
            && STATE.with(|s| {
                s.try_borrow()
                    .ok()
                    .and_then(|s| s.as_ref().map(|s| s.taskbar_created))
            }) == Some(msg) =>
        {
            add_tray(hwnd);
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
