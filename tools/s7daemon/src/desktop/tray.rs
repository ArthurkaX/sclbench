//! What the tray loop shares with the quick window, drawn by gpui on another thread: the command
//! handed back to the loop, the times of a show, the log.

use crate::desktop::menu::Command;
pub use crate::desktop::online_diff::RestoreUpdate;
use crate::desktop::online_diff::{DiffState, State};
use crate::desktop::quick::{Page, Settings};
use crate::ops::state::Showing;
use crate::progress::Live;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;
use windows_sys::Win32::Foundation::{FILETIME, HWND, SYSTEMTIME};
use windows_sys::Win32::System::SystemInformation::{
    GetLocalTime, GetSystemTimeAsFileTime, GetTickCount,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageTime, PostMessageW, WM_APP};

/// A command chosen in the quick window (`choose`, from its thread): wparam is `Command::id`.
pub(crate) const WM_CHOOSE: u32 = WM_APP + 3;
/// The quick window asks for its model again (`refresh`): a run it showed ended.
pub(crate) const WM_REFRESH: u32 = WM_APP + 4;
/// The online-diff window asks for a fresh comparison (F5).
pub(crate) const WM_ONLINE_REFRESH: u32 = WM_APP + 7;
/// The online-diff window asks for one block's difference (Enter or "Show difference").
pub(crate) const WM_ONLINE_DIFF: u32 = WM_APP + 8;
/// The online-diff window was closed: drop its scratch copies.
pub(crate) const WM_ONLINE_CLOSE: u32 = WM_APP + 9;
/// The online-diff window asks to take one block from the CPU ("Take from CPU").
pub(crate) const WM_ONLINE_RESTORE: u32 = WM_APP + 10;
/// The upload comparison's "Change…" button chose another upload project folder.
pub(crate) const WM_ONLINE_UPLOAD: u32 = WM_APP + 11;
/// The quick window's failure line was dismissed (Esc): forget the last run's error.
pub(crate) const WM_DISMISS: u32 = WM_APP + 12;

/// One block's "Show difference" request, posted from the window to the tray thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffAsk {
    pub block: String,
    /// False for a block only in the CPU: the project's side is empty.
    pub offline: bool,
    /// Render labels in neutral order-of-definition form when one side has generated labels.
    pub ignore_label_names: bool,
}

/// One block's "Take from CPU" request, posted from the window to the tray thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreAsk {
    pub block: String,
    /// Keep the project's startup values for a DB (ignored for other blocks).
    pub keep_startup: bool,
    /// Refresh the block's AWL source too (the confirmation's checkbox).
    pub update_source: bool,
    /// Update only the block's source (R on an equal row with a stale source).
    pub source_only: bool,
    /// Only read the merge the write would compile (nothing written): the confirmation's
    /// counts and warnings.
    pub preview: bool,
    /// Name the block (marked with positional names): list the backup's older names.
    pub name: bool,
    /// Write the confirmed names of the list (with its text hash).
    pub take: Option<crate::desktop::online_diff::TakeSelection>,
}

/// What the quick window gets on the hotkey or a click on the tray icon.
pub struct Shown {
    pub pages: Vec<Page>,
    /// The page of the Manager's active project.
    pub first: usize,
    /// The Manager's main window (the popup's owner and where it shows), as an integer.
    pub manager: Option<isize>,
    /// When the hotkey's message was taken from the queue.
    pub received: Instant,
    /// The model took this long to build (windows, selection, sync folders).
    pub built_ms: f64,
    pub hotkey: bool,
    /// The run going on, for the header's line while the window shows.
    pub live: Option<Live>,
    /// The model again for the window showing (`refresh`, a sync folder's state read): filled in
    /// place, not shown when the window is hidden.
    pub refresh: bool,
    /// Hide the popup if it is currently shown without focus and without a file dialog open
    /// (foreground moved away from TIA to another program).
    pub hide: bool,
    /// The settings the tray runs with, for 8 Settings.
    pub settings: Settings,
}

impl Shown {
    /// A request on the existing popup channel to hide an unfocused quick window.
    pub fn hide_unfocused() -> Shown {
        Shown {
            pages: Vec::new(),
            first: 0,
            manager: None,
            received: Instant::now(),
            built_ms: 0.0,
            hotkey: false,
            live: None,
            refresh: false,
            hide: true,
            settings: Settings {
                ini: String::new(),
                config: crate::config::Config::default(),
                hotkey_problem: None,
                reloaded: None,
                sclbench: Err(String::new()),
            },
        }
    }
}

/// Hands a run's conflicts to the conflict window; called on the run's thread, which then waits
/// for the answer (the tray loop goes on).
pub type Review = std::sync::Arc<dyn Fn(crate::ops::review::Request) + Send + Sync>;

/// One update of the online-diff screen: the project, the Manager window that owns it, the
/// comparison state and whether to bring the window forward (`present`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnlineUpdate {
    pub project: String,
    pub manager: Option<isize>,
    pub state: State,
    pub origin: crate::desktop::online_diff::Origin,
    pub present: bool,
}

/// Hands the online-diff screen its state; called on the tray thread.
pub type Online = std::sync::Arc<dyn Fn(OnlineUpdate) + Send + Sync>;

/// One update of a block's difference: the project, the block and what the background upload
/// and decode made of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnlineDiffUpdate {
    pub project: String,
    pub block: String,
    pub state: DiffState,
}

/// Hands the online-diff screen a block's difference; called on the tray thread.
pub type OnlineDiff = std::sync::Arc<dyn Fn(OnlineDiffUpdate) + Send + Sync>;

/// Hands the online-diff screen a restore update; called on the tray thread (progress may come
/// from the restore's own thread through the same callback, which is `Send + Sync`).
pub type OnlineRestore = std::sync::Arc<dyn Fn(RestoreUpdate) + Send + Sync>;

/// The quick window in place of the Win32 menu (`win::run_with`).
pub struct Variant {
    /// Called on the tray thread with the model of a show.
    pub popup: Box<dyn Fn(Shown)>,
    /// The conflict window in place of a message box per conflict.
    pub review: Review,
    /// The project-against-CPU window (row 6).
    pub online: Online,
    /// A block's difference in that window (Enter / "Show difference").
    pub online_diff: OnlineDiff,
    /// A block taken from the CPU in that window.
    pub online_restore: OnlineRestore,
}

/// The tray's window, for `choose` from another thread.
pub(crate) static TRAY: AtomicUsize = AtomicUsize::new(0);

/// The quick window shows: a sync folder's state read in the background or a run that ended
/// fills it in place, and one that finished before the window showed refreshes it then.
static SHOWING: Mutex<Showing> = Mutex::new(Showing::new());
/// PID of the TIA Portal process running our job (`0` when no TIA run goes).
#[cfg(windows)]
static TIA_RUN_PID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[cfg(windows)]
pub(crate) fn set_tia_run_pid(pid: u32) {
    TIA_RUN_PID.store(pid, Ordering::Release);
}

/// `true` while a TIA run of ours goes and the foreground window belongs to that TIA process.
/// Used by the quick window so TIA's flickering helper forms do not hide the progress view.
#[cfg(windows)]
pub fn foreground_is_active_tia_run() -> bool {
    let run_pid = TIA_RUN_PID.load(Ordering::Acquire);
    if run_pid == 0 {
        return false;
    }
    let fg = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
    if fg.is_null() {
        return false;
    }
    let root = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetAncestor(
            fg,
            windows_sys::Win32::UI::WindowsAndMessaging::GA_ROOT,
        )
    };
    crate::desktop::wnd::pid_of(root) == run_pid
}

#[cfg(not(windows))]
pub fn foreground_is_active_tia_run() -> bool {
    false
}

/// The quick window was shown (`true`) or hidden.
pub fn showing(shown: bool) {
    let ask = SHOWING
        .lock()
        .map(|mut s| s.set_visible(shown))
        .unwrap_or(false);
    if ask {
        refresh();
    }
}

pub(crate) fn is_showing() -> bool {
    SHOWING.lock().map(|s| s.visible()).unwrap_or(false)
}

/// Something changed the model: `true` when the quick window shows (refresh now), else it is
/// refreshed once it shows.
pub(crate) fn changed() -> bool {
    SHOWING.lock().map(|mut s| s.changed()).unwrap_or(false)
}

/// A model went to the quick window: it holds what was stored before.
pub(crate) fn sent() {
    if let Ok(mut s) = SHOWING.lock() {
        s.sent();
    }
}

/// Runs a command chosen in the quick window (from any thread): the same code the Win32 menu runs,
/// on the tray's thread.
pub fn choose(command: Command) -> bool {
    let hwnd = TRAY.load(Ordering::Acquire) as HWND;
    !hwnd.is_null() && unsafe { PostMessageW(hwnd, WM_CHOOSE, command.id() as usize, 0) } != 0
}

/// Runs a commit chosen in the quick window with the message the user accepted.
pub fn choose_commit(command: Command, message: &str) -> bool {
    let hwnd = TRAY.load(Ordering::Acquire) as HWND;
    if hwnd.is_null() {
        return false;
    }
    let text = Box::into_raw(Box::new(message.to_string()));
    if unsafe { PostMessageW(hwnd, WM_CHOOSE, command.id() as usize, text as isize) } != 0 {
        true
    } else {
        unsafe { drop(Box::from_raw(text)) };
        false
    }
}

/// Runs row `U` in the quick window with the upload program chosen there: the choice JSON
/// travels to the tray thread on the posted message, which writes `upload =` and compares.
pub fn choose_upload(command: Command, choice: &str) -> bool {
    let hwnd = TRAY.load(Ordering::Acquire) as HWND;
    if hwnd.is_null() {
        return false;
    }
    let text = Box::into_raw(Box::new(choice.to_string()));
    if unsafe { PostMessageW(hwnd, WM_CHOOSE, command.id() as usize, text as isize) } != 0 {
        true
    } else {
        unsafe { drop(Box::from_raw(text)) };
        false
    }
}

/// Forget the last run's error (Esc on the quick window's failure line, from its thread).
pub fn dismiss_result() -> bool {
    let hwnd = TRAY.load(Ordering::Acquire) as HWND;
    !hwnd.is_null() && unsafe { PostMessageW(hwnd, WM_DISMISS, 0, 0) } != 0
}

/// Asks the tray for the model again, for the window showing (from any thread).
pub fn refresh() -> bool {
    let hwnd = TRAY.load(Ordering::Acquire) as HWND;
    !hwnd.is_null() && unsafe { PostMessageW(hwnd, WM_REFRESH, 0, 0) } != 0
}

/// The upload comparison's "Change…" chose another upload project folder (from any thread).
pub fn change_upload(folder: &str) -> bool {
    let hwnd = TRAY.load(Ordering::Acquire) as HWND;
    if hwnd.is_null() {
        return false;
    }
    let text = Box::into_raw(Box::new(folder.to_string()));
    if unsafe { PostMessageW(hwnd, WM_ONLINE_UPLOAD, 0, text as isize) } != 0 {
        true
    } else {
        unsafe { drop(Box::from_raw(text)) };
        false
    }
}

/// Asks the tray to compare the project with the CPU again (F5 in the online-diff window).
pub fn refresh_online() -> bool {
    let hwnd = TRAY.load(Ordering::Acquire) as HWND;
    !hwnd.is_null() && unsafe { PostMessageW(hwnd, WM_ONLINE_REFRESH, 0, 0) } != 0
}

/// Asks the tray for one block's difference (Enter or "Show difference" in the online-diff
/// window): the string and flag go to the tray thread on the posted message.
pub fn show_online_diff(block: &str, offline: bool, ignore_label_names: bool) -> bool {
    let hwnd = TRAY.load(Ordering::Acquire) as HWND;
    if hwnd.is_null() {
        return false;
    }
    let ask = Box::into_raw(Box::new(DiffAsk {
        block: block.to_string(),
        offline,
        ignore_label_names,
    }));
    if unsafe { PostMessageW(hwnd, WM_ONLINE_DIFF, 0, ask as isize) } != 0 {
        true
    } else {
        unsafe { drop(Box::from_raw(ask)) };
        false
    }
}

/// Asks the tray to take one block from the CPU (the "Take from CPU" button / R in the
/// online-diff window): the block and flag go to the tray thread on the posted message.
pub fn restore_online(
    block: &str,
    keep_startup: bool,
    update_source: bool,
    source_only: bool,
) -> bool {
    post_restore(RestoreAsk {
        block: block.to_string(),
        keep_startup,
        update_source,
        source_only,
        preview: false,
        name: false,
        take: None,
    })
}

/// Asks the tray for the merge a DB's take would write (nothing written): the window's
/// confirmation then says what the project's startup values would keep.
pub fn preview_online(block: &str) -> bool {
    post_restore(RestoreAsk {
        block: block.to_string(),
        keep_startup: true,
        update_source: false,
        source_only: false,
        preview: true,
        name: false,
        take: None,
    })
}

/// Asks the tray to propose names for a block marked with positional names (`M` / the Name
/// button in the online-diff window): the backup's older names for the same offsets/types
/// first, then `sclbench name`; every name is a proposal, nothing is written into a block.
pub fn name_online(block: &str) -> bool {
    post_restore(RestoreAsk {
        block: block.to_string(),
        keep_startup: false,
        update_source: false,
        source_only: false,
        preview: false,
        name: true,
        take: None,
    })
}

/// Asks the tray to write the confirmed names from the list as the block's next edit.
pub fn take_names_online(block: &str, selected: Vec<String>, expect: String) -> bool {
    post_restore(RestoreAsk {
        block: block.to_string(),
        keep_startup: false,
        update_source: false,
        source_only: false,
        preview: false,
        name: false,
        take: Some(crate::desktop::online_diff::TakeSelection { selected, expect }),
    })
}

fn post_restore(ask: RestoreAsk) -> bool {
    let hwnd = TRAY.load(Ordering::Acquire) as HWND;
    if hwnd.is_null() {
        return false;
    }
    let ask = Box::into_raw(Box::new(ask));
    if unsafe { PostMessageW(hwnd, WM_ONLINE_RESTORE, 0, ask as isize) } != 0 {
        true
    } else {
        unsafe { drop(Box::from_raw(ask)) };
        false
    }
}

/// Tells the tray the online-diff window closed: its scratch copies are dropped.
pub fn close_online() -> bool {
    let hwnd = TRAY.load(Ordering::Acquire) as HWND;
    !hwnd.is_null() && unsafe { PostMessageW(hwnd, WM_ONLINE_CLOSE, 0, 0) } != 0
}

/// Milliseconds since `t`.
pub fn since_ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// Milliseconds since the process was created (its cold start).
pub fn since_process_start_ms() -> f64 {
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut a, mut b, mut cc, mut now) = (zero, zero, zero, zero, zero);
    let ticks = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
    unsafe {
        GetProcessTimes(GetCurrentProcess(), &mut created, &mut a, &mut b, &mut cc);
        GetSystemTimeAsFileTime(&mut now);
    }
    ticks(now).saturating_sub(ticks(created)) as f64 / 10_000.0
}

/// How long ago the message being handled was posted, in ms (`GetMessageTime`: the tick count,
/// whose step is about 16 ms).
pub fn message_age_ms() -> u32 {
    unsafe { GetTickCount().wrapping_sub(GetMessageTime() as u32) }
}

pub(crate) fn local_app_dir() -> String {
    let base = std::env::var("LOCALAPPDATA")
        .unwrap_or_else(|_| std::env::temp_dir().display().to_string());
    format!("{base}\\s7daemon")
}

/// A line in `%LOCALAPPDATA%\s7daemon\daemon.log`.
pub fn log(line: &str) {
    let dir = local_app_dir();
    let _ = std::fs::create_dir_all(&dir);
    // one write per line: the tray and the window's threads log at once, and an append of one
    // write is not split by another's
    let _ = crate::util::append_log(
        std::path::Path::new(&format!("{dir}\\daemon.log")),
        &format!("{} {line}", stamp_ms()),
    );
}

/// Local time with milliseconds, `YYYYMMDD-HHMMSS.mmm`: the log's times of a menu's show.
fn stamp_ms() -> String {
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}.{:03}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

/// Local time, `YYYYMMDD-HHMMSS`.
pub(crate) fn stamp() -> String {
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}
