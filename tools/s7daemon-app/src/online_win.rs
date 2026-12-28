//! The online-diff window on Windows: made hidden at start beside the quick window (a dialog
//! with the system's caption, not in the taskbar), filled with the tray's comparison state,
//! owned by the Manager's main window when it first opens, centred over it, shown and brought
//! to the front; later updates (F5's loading, the answer) fill it in place. The Win32 calls that
//! send it messages run outside gpui's update (see `win::resize`).

use crate::online_diff::{self, Host, OnlineDiffView};
use crate::win::{hwnd_of, place_at, work_area};
use gpui_kit::*;
use s7daemon::desktop::tray::{
    OnlineDiffUpdate, OnlineUpdate, RestoreUpdate, change_upload, close_online, log, name_online,
    preview_online, refresh_online, restore_online, show_online_diff, since_ms, take_names_online,
};
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

struct WinHost;

impl Host for WinHost {
    fn close(&self, window: &mut Window) {
        // posted, not sent: this runs inside gpui's update
        if let Some(h) = hwnd_of(window) {
            unsafe { ShowWindowAsync(h, SW_HIDE) };
        }
        if !close_online() {
            log("online diff window: close not handed to the tray");
        }
        log("online diff window: closed");
    }

    fn refresh(&self) {
        if !refresh_online() {
            log("online diff window: F5 not handed to the tray");
        }
    }

    fn show_diff(
        &self,
        block: &str,
        offline: bool,
        ignore_label_names: bool,
    ) -> Result<(), String> {
        if show_online_diff(block, offline, ignore_label_names) {
            Ok(())
        } else {
            Err("the tray did not take the difference request".into())
        }
    }

    fn restore_from_cpu(
        &self,
        block: &str,
        keep_startup: bool,
        update_source: bool,
        source_only: bool,
    ) -> Result<(), String> {
        if restore_online(block, keep_startup, update_source, source_only) {
            Ok(())
        } else {
            Err("the tray did not take the restore request".into())
        }
    }

    fn preview_restore(&self, block: &str) -> Result<bool, String> {
        if preview_online(block) {
            Ok(true)
        } else {
            Err("the tray did not take the startup-values request".into())
        }
    }

    fn name_block(&self, block: &str) -> Result<(), String> {
        if name_online(block) {
            Ok(())
        } else {
            Err("the tray did not take the naming request".into())
        }
    }

    fn write_taken_names(
        &self,
        block: &str,
        selected: Vec<String>,
        expect: String,
    ) -> Result<(), String> {
        if take_names_online(block, selected, expect) {
            Ok(())
        } else {
            Err("the tray did not take the write request".into())
        }
    }

    fn save_ignore_time(&self, on: bool) -> Result<(), String> {
        s7daemon::desktop::win::save_ignore_time(on)
    }

    fn save_ignore_label_names(&self, on: bool) -> Result<(), String> {
        s7daemon::desktop::win::save_ignore_label_names(on)
    }

    fn save_ignore_comments(&self, on: bool) -> Result<(), String> {
        s7daemon::desktop::win::save_ignore_comments(on)
    }

    fn change_upload(&self, file: &Path) -> Result<(), String> {
        let folder = s7daemon::s7p_read::upload::upload_folder_of(file)?;
        if change_upload(&folder.display().to_string()) {
            Ok(())
        } else {
            Err("the tray did not take the upload change".into())
        }
    }
}

/// The window, made hidden at start; its close box hides it.
pub fn open(cx: &mut App) -> Result<(AnyWindowHandle, Entity<OnlineDiffView>), String> {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(online_diff::WIDTH), px(online_diff::HEIGHT)),
        })),
        titlebar: Some(TitlebarOptions {
            title: Some("s7daemon: compare".into()),
            appears_transparent: false,
            ..Default::default()
        }),
        focus: false,
        show: false,
        kind: WindowKind::Dialog,
        is_movable: true,
        is_resizable: true,
        is_minimizable: false,
        window_min_size: Some(size(px(760.), px(480.))),
        ..Default::default()
    };
    let config = s7daemon::desktop::win::load_config();
    let ignore_time = config.ignore_time;
    let ignore_label_names = config.ignore_label_names;
    let ignore_comments = config.ignore_comments;
    let mut entity = None;
    let handle = cx
        .open_window(options, |window, cx| {
            let e = cx.new(|cx| {
                OnlineDiffView::new(
                    Rc::new(WinHost),
                    ignore_time,
                    ignore_label_names,
                    ignore_comments,
                    cx,
                )
            });
            let view = e.clone();
            window.on_window_should_close(cx, move |window, cx| {
                view.update(cx, |v, cx| {
                    v.close(window);
                    cx.notify();
                });
                false
            });
            entity = Some(e.clone());
            e
        })
        .map_err(|e| format!("online diff window not made: {e:#}"))?;
    let entity = entity.ok_or("online diff window made without its view")?;
    Ok((handle.into(), entity))
}

/// Brings `hwnd` to the front from a process that is not in front (the tray asks seconds after
/// the hotkey): joined to the foreground window's input for the call when a plain one is refused.
fn to_front(hwnd: HWND) -> &'static str {
    unsafe {
        if SetForegroundWindow(hwnd) != 0 {
            return "taken";
        }
        let front = GetForegroundWindow();
        let theirs = GetWindowThreadProcessId(front, std::ptr::null_mut());
        let ours = GetCurrentThreadId();
        if theirs == 0 || theirs == ours {
            return "REFUSED";
        }
        windows_sys::Win32::System::Threading::AttachThreadInput(ours, theirs, 1);
        BringWindowToTop(hwnd);
        let taken = SetForegroundWindow(hwnd) != 0;
        windows_sys::Win32::System::Threading::AttachThreadInput(ours, theirs, 0);
        if taken {
            "taken through the foreground's input"
        } else {
            "REFUSED"
        }
    }
}

fn set_title(hwnd: HWND, title: &str) {
    let text: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    unsafe { SetWindowTextW(hwnd, text.as_ptr()) };
}

fn present(hwnd: HWND, scale: f32, manager: Option<HWND>, title: &str) -> (bool, &'static str) {
    let area = work_area(manager);
    let w = ((online_diff::WIDTH * scale).round() as i32).min(area.right - area.left);
    let h = ((online_diff::HEIGHT * scale).round() as i32).min(area.bottom - area.top);
    let (x, y) = place_at(manager, w, h, 2);
    unsafe {
        let owned = match manager {
            Some(m) => {
                SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, m as isize);
                GetWindow(hwnd, GW_OWNER) == m
            }
            None => false,
        };
        SetWindowPos(hwnd, HWND_TOP, x, y, w, h, SWP_NOACTIVATE);
        ShowWindow(hwnd, SW_SHOW);
        set_title(hwnd, title);
        (owned, to_front(hwnd))
    }
}

/// A tray update into the window: the first one (or a new row 6 click) shows it, later ones
/// fill it in place; F5's loading keeps it where it is.
pub async fn show(
    cx: &mut AsyncApp,
    handle: AnyWindowHandle,
    view: &Entity<OnlineDiffView>,
    update: OnlineUpdate,
) {
    let asked = Instant::now();
    let project = update.project.clone();
    let manager = update.manager.map(|m| m as HWND);
    let present_now = update.present;
    let origin = update.origin;
    let label = origin.state_label(&update.state);
    let state = update.state;
    let title = format!("s7daemon: {} — {project} ({label})", origin.title());
    let filled = handle.update(cx, |_, window, cx| {
        view.update(cx, |v, cx| {
            v.update_from(project.clone(), origin, state);
            cx.notify();
        });
        Some((hwnd_of(window)? as usize, window.scale_factor()))
    });
    let Ok(Some((hwnd, scale))) = filled else {
        log("online diff window: not filled (its window is gone)");
        return;
    };
    if present_now {
        let (owned, front) = present(hwnd as HWND, scale, manager, &title);
        log(&format!(
            "online diff window: shown {label} {:.0} ms after the tray asked; owner {}; foreground {front}",
            since_ms(asked),
            if owned { "Manager" } else { "none" },
        ));
        let _ = handle.update(cx, |_, window, cx| {
            let focus = view.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
        });
    } else {
        // the caption follows every update (loading, connected, no connection), not only
        // the first show: onlinedemo showed "(checking…)" after the comparison finished
        set_title(hwnd as HWND, &title);
        if unsafe { IsWindowVisible(hwnd as HWND) } != 0 {
            log(&format!(
                "online diff window: updated in place ({label}) {:.0} ms after the tray asked",
                since_ms(asked)
            ));
        }
    }
}

/// One block difference into the window in place; stale answers are ignored by the view.
pub async fn show_diff(
    cx: &mut AsyncApp,
    handle: AnyWindowHandle,
    view: &Entity<OnlineDiffView>,
    update: OnlineDiffUpdate,
) {
    let asked = Instant::now();
    let block = update.block.clone();
    let filled = handle.update(cx, |_, window, cx| {
        view.update(cx, |v, cx| {
            v.apply_diff(&update.project, &update.block, update.state);
            cx.notify();
        });
        hwnd_of(window).map(|h| h as usize)
    });
    let Ok(Some(hwnd)) = filled else {
        log("online diff window: difference not filled (its window is gone)");
        return;
    };
    if unsafe { IsWindowVisible(hwnd as HWND) } != 0 {
        log(&format!(
            "online diff window: block {block} filled in place {:.0} ms after the tray asked",
            since_ms(asked)
        ));
    }
}

/// One "Take from CPU" update into the window in place (progress, success or failure).
pub async fn show_restore(
    cx: &mut AsyncApp,
    handle: AnyWindowHandle,
    view: &Entity<OnlineDiffView>,
    update: RestoreUpdate,
) {
    let asked = Instant::now();
    let block = update.block.clone();
    let state = update.state.clone();
    let filled = handle.update(cx, |_, window, cx| {
        view.update(cx, |v, cx| {
            v.apply_restore(&update.project, &update.block, update.state);
            cx.notify();
        });
        hwnd_of(window).map(|h| h as usize)
    });
    let Ok(Some(hwnd)) = filled else {
        log("online diff window: restore not filled (its window is gone)");
        return;
    };
    if unsafe { IsWindowVisible(hwnd as HWND) } != 0 {
        log(&format!(
            "online diff window: restore {block} filled in place {:.0} ms after the tray asked ({})",
            since_ms(asked),
            match state {
                s7daemon::desktop::online_diff::RestoreState::Progress(t) => t,
                s7daemon::desktop::online_diff::RestoreState::Preview {
                    kept,
                    from_cpu,
                    copy,
                    ..
                } => {
                    if copy {
                        "the block will be copied: no startup values kept".into()
                    } else {
                        s7daemon::desktop::online_diff::RestoreState::startup_line(kept, from_cpu)
                    }
                }
                s7daemon::desktop::online_diff::RestoreState::Done(_) => "done".into(),
                s7daemon::desktop::online_diff::RestoreState::Failed(_) => "failed".into(),
                s7daemon::desktop::online_diff::RestoreState::NameProgress(t) => t,
                s7daemon::desktop::online_diff::RestoreState::Named(o) => o.summary,
                s7daemon::desktop::online_diff::RestoreState::NameList { list } => {
                    list.counts_text()
                }
                s7daemon::desktop::online_diff::RestoreState::CodeList { list } => {
                    list.summary_line()
                }
                s7daemon::desktop::online_diff::RestoreState::NameWritten(o) => o.summary,
            }
        ));
    }
}
