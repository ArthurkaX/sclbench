use super::model::prefetch;
use super::*;

// ---- the hotkey and the menu ----

/// What the daemon knows of the foreground window's process (`front`); `run_started`: a run goes,
/// since then (FILETIME).
pub(super) fn seen(hwnd: HWND, run_started: Option<u64>) -> Seen {
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    let pid = pid_of(root);
    let class = class_name(root);
    let ghost_of = (class == front::GHOST_CLASS)
        .then(|| ghost_target(root))
        .flatten()
        .and_then(|h| process_name(pid_of(h)));
    let me = unsafe { GetCurrentProcessId() };
    let (child, since_run) = match run_started {
        Some(t) if pid != 0 && pid != me => (
            parent_pid(pid) == Some(me),
            process_started(pid).is_some_and(|s| s >= t),
        ),
        _ => (false, false),
    };
    Seen {
        exe: process_name(pid),
        class,
        ours: pid == me,
        child,
        since_run,
        ghost_of,
    }
}

struct FrontState {
    win: HWND,
    hotkey: Option<Hotkey>,
    on: bool,
    run_started: Option<u64>,
}

fn note_stray(event: Option<HWND>, hwnd: HWND, running: bool, root: &dyn Fn(HWND) -> HWND) {
    if running
        && let Some(e) = event
        && !e.is_null()
        && root(e) != root(hwnd)
    {
        let what = format!(
            "[{}] {}",
            class_name(root(e)),
            process_name(pid_of(root(e))).unwrap_or("?".into())
        );
        with(|s| {
            s.stray_events += 1;
            s.stray_last = what;
        });
    }
}

/// The hotkey is ours while the Manager is in front and, while a run goes, while a window the run
/// brought up is (`front::Front::hotkey`); never while another program is. The window in front is
/// asked for (`GetForegroundWindow`), not taken from the event (`event`): during a run of 2 STEP 7
/// starts its LAD/STL/FBD editor as a COM server for every block, and each one sends
/// EVENT_SYSTEM_FOREGROUND for its windows while the Manager stays in front (on the VM, polled
/// every 15 ms, the front never left the Manager; dhot). Taken from the event, the Manager seemed
/// to leave the front a few seconds into a run, and a click on it sent no event to bring it back.
pub(super) fn follow_foreground(event: Option<HWND>) {
    let hwnd = unsafe { GetForegroundWindow() };
    let FrontState {
        win,
        hotkey,
        on,
        run_started,
    } = with(|s| FrontState {
        win: s.hwnd,
        hotkey: s.hotkey,
        on: s.hotkey_on,
        run_started: s.run_started,
    });
    let Some(h) = hotkey else { return };
    let running = run_started.is_some();
    let root = |w: HWND| unsafe { GetAncestor(w, GA_ROOT) };
    note_stray(event, hwnd, running, &root);
    // nothing in front (the window in front just closed): no program gets the key, nothing changes
    if hwnd.is_null() {
        return;
    }
    let seen = seen(hwnd, run_started);
    let front = Front::of(&seen);
    let want = front.hotkey(running);
    let new_front = with(|s| std::mem::replace(&mut s.front_logged, root(hwnd) as isize))
        != root(hwnd) as isize;
    if running && new_front {
        log(&format!(
            "front during the run: [{}] '{}' {} pid {}{}: {}; hotkey {}",
            seen.class,
            window_text(root(hwnd)).chars().take(60).collect::<String>(),
            seen.exe.as_deref().unwrap_or("?"),
            pid_of(root(hwnd)),
            seen.ghost_of
                .as_deref()
                .map_or(String::new(), |g| format!(" (ghost of {g})")),
            front.label(),
            if want { "on" } else { "off" }
        ));
    }
    match (want, on) {
        (true, false) => {
            let ok =
                unsafe { RegisterHotKey(win, HOTKEY_ID, h.modifiers | MOD_NOREPEAT, h.vk) } != 0;
            let first_error = with(|s| {
                s.hotkey_on = ok;
                s.hotkey_problem = (!ok).then(|| "taken by another program".into());
                let first = !ok && !s.hotkey_error_shown;
                s.hotkey_error_shown |= !ok;
                first
            });
            if ok {
                log(&format!("{} in front: hotkey registered", front.label()));
                if front == Front::Manager {
                    // the states the next show needs, read before it is asked for
                    prefetch();
                }
            }
            if first_error {
                log("RegisterHotKey failed: the key is taken by another program");
                balloon(
                    win,
                    "s7daemon",
                    "The hotkey is taken by another program: set another in s7daemon.ini. The tray icon's menu works.",
                    true,
                );
            }
        }
        (false, true) => {
            unsafe { UnregisterHotKey(win, HOTKEY_ID) };
            log(&format!("{} in front: hotkey released", front.label()));
            with(|s| s.hotkey_on = false);
        }
        _ => {}
    }
}

pub(super) unsafe extern "system" fn on_foreground(
    _: HWINEVENTHOOK,
    _: u32,
    hwnd: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    follow_foreground(Some(hwnd));
}

pub(super) unsafe extern "system" fn on_menu_start(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    // a submenu's start comes too: only the first after the hotkey is logged (taken)
    if let Some(t) = with(|s| s.menu_asked.take()) {
        log(&format!(
            "menu: shown {:.1} ms after the hotkey (EVENT_SYSTEM_MENUPOPUPSTART)",
            since_ms(t)
        ));
    }
}
