//! The conflict window on Windows: made hidden at start beside the quick window (a dialog with
//! the system's caption, not in the taskbar), filled with a run's conflicts, owned by the
//! Manager's main window, centred over it, shown and brought to the front; hidden again once the
//! run has its answer. It disables nothing: the Manager and the tray stay usable, only the run
//! waits. The Win32 calls that send it messages run outside gpui's update (see `win::resize`).

use crate::conflicts::{self, ConflictView, Host};
use crate::win::{hwnd_of, place_at, work_area};
use gpui_kit::*;
use s7daemon::desktop::tray::{log, since_ms};
use s7daemon::ops::review::Request;
use std::rc::Rc;
use std::time::Instant;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

struct WinHost;

impl Host for WinHost {
    fn finish(&self, window: &mut Window, what: &str) {
        // posted, not sent: this runs inside gpui's update; the owner (the Manager) is activated
        if let Some(h) = hwnd_of(window) {
            unsafe { ShowWindowAsync(h, SW_HIDE) };
        }
        log(&format!("conflict window: {what}"));
    }

    fn open_diff(&self, request: &Request, i: usize) {
        let Some(c) = request.conflicts.get(i).cloned() else {
            return;
        };
        let (diff, scratch) = (request.diff.clone(), request.scratch.clone());
        // ShellExecute (Notepad without a diff program) may pump messages: not inside the update
        std::thread::spawn(move || {
            let shown = s7daemon::desktop::win::open_diff(&diff, &scratch, &c);
            log(&format!(
                "conflict window: diff of {} {}",
                c.key,
                if shown { "opened" } else { "NOT opened" }
            ));
        });
    }

    fn open_editor(&self, request: &Request, i: usize) -> Result<String, String> {
        let Some(c) = request.conflicts.get(i) else {
            return Err("no conflict selected".into());
        };
        s7daemon::desktop::win::open_in_editor(std::path::Path::new(&request.project), c)
    }
}

/// The window, made hidden at start; its close box cancels (every conflict skipped).
pub fn open(cx: &mut App) -> Result<(AnyWindowHandle, Entity<ConflictView>), String> {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(conflicts::WIDTH), px(conflicts::HEIGHT)),
        })),
        titlebar: Some(TitlebarOptions {
            title: Some("s7daemon: conflicts".into()),
            appears_transparent: false,
            ..Default::default()
        }),
        focus: false,
        show: false,
        // a caption and a close box, no taskbar button once owned
        kind: WindowKind::Dialog,
        is_movable: true,
        is_resizable: true,
        is_minimizable: false,
        window_min_size: Some(size(px(760.), px(480.))),
        ..Default::default()
    };
    let mut entity = None;
    let handle = cx
        .open_window(options, |window, cx| {
            let e = cx.new(|cx| ConflictView::new(Rc::new(WinHost), cx));
            let view = e.clone();
            window.on_window_should_close(cx, move |window, cx| {
                view.update(cx, |v, cx| {
                    v.cancel(window);
                    cx.notify();
                });
                false
            });
            entity = Some(e.clone());
            e
        })
        .map_err(|e| format!("conflict window not made: {e:#}"))?;
    let entity = entity.ok_or("conflict window made without its view")?;
    Ok((handle.into(), entity))
}

/// Brings `hwnd` to the front from a process that is not in front (the run asks seconds after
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

/// Owned, titled, sized to fit, centred over the Manager, shown and in front: Win32 only, outside
/// gpui's update.
fn present(hwnd: HWND, scale: f32, manager: Option<HWND>, title: &str) -> (bool, &'static str) {
    let area = work_area(manager);
    let w = ((conflicts::WIDTH * scale).round() as i32).min(area.right - area.left);
    let h = ((conflicts::HEIGHT * scale).round() as i32).min(area.bottom - area.top);
    let (x, y) = place_at(manager, w, h, 2);
    let text: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let owned = match manager {
            Some(m) => {
                SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, m as isize);
                GetWindow(hwnd, GW_OWNER) == m
            }
            None => false,
        };
        SetWindowTextW(hwnd, text.as_ptr());
        SetWindowPos(hwnd, HWND_TOP, x, y, w, h, SWP_NOACTIVATE);
        ShowWindow(hwnd, SW_SHOW);
        (owned, to_front(hwnd))
    }
}

/// A run's conflicts into the window, which then shows and takes the keys.
pub async fn show(
    cx: &mut AsyncApp,
    handle: AnyWindowHandle,
    view: &Entity<ConflictView>,
    request: Request,
) {
    let asked = Instant::now();
    let (title, manager, n) = (
        request.title(),
        request.manager.map(|m| m as HWND),
        request.conflicts.len(),
    );
    let filled = handle.update(cx, |_, window, cx| {
        view.update(cx, |v, cx| {
            v.fill(request);
            cx.notify();
        });
        Some((hwnd_of(window)? as usize, window.scale_factor()))
    });
    let Ok(Some((hwnd, scale))) = filled else {
        log("conflict window: not filled (its window is gone); every conflict skipped");
        return;
    };
    let (owned, front) = present(hwnd as HWND, scale, manager, &title);
    log(&format!(
        "conflict window: {n} conflict(s) shown {:.0} ms after the run asked; owner {}; foreground {front}",
        since_ms(asked),
        if owned { "Manager" } else { "none" },
    ));
    let _ = handle.update(cx, |_, window, cx| {
        let focus = view.read(cx).focus_handle().clone();
        window.focus(&focus, cx);
    });
}
