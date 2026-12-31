//! The Windows side: a hidden window owning the tray icon, the hotkey (registered only while
//! SIMATIC Manager is the foreground window, so other programs keep the key), the Win32 menu (the
//! quick window's fallback; the window itself is drawn by `s7daemon-app`); the
//! scan of the Manager's and the editors' windows (their selection is read by `remote`); the
//! checks before a write; the conflict dialog; the runs in a worker thread.

use crate::config::{Config, Hotkey, command_line};
use crate::desktop::front::{self, Front, Seen};
use crate::desktop::menu::Freshness;
use crate::desktop::menu::{self, Action, Busy, Command, Item, ProjectInfo, RunResult};
use crate::desktop::online_diff::{DiffState, RestoreState, RestoreUpdate, State as OnlineState};
use crate::desktop::partner;
use crate::desktop::quick;
use crate::desktop::remote::read_selection;
use crate::desktop::selection::{self, ProgramRef};
use crate::desktop::title::ProjectRef;
use crate::desktop::tray::{
    DiffAsk, Online, OnlineDiff, OnlineDiffUpdate, OnlineRestore, OnlineUpdate, RestoreAsk, Review,
    Shown, TRAY, Variant, WM_CHOOSE, WM_DISMISS, WM_ONLINE_CLOSE, WM_ONLINE_DIFF,
    WM_ONLINE_REFRESH, WM_ONLINE_RESTORE, WM_ONLINE_UPLOAD, WM_REFRESH, changed, is_showing,
    local_app_dir, log, message_age_ms, sent, since_ms, since_process_start_ms, stamp,
};
use crate::desktop::wnd::{
    class_name, ghost_target, now_filetime, parent_pid, pid_of, process_name, process_started,
    wide, window_text,
};
use crate::ops::state::{self as sync_state, SyncState};
use crate::ops::{self, Report};
use crate::progress::{self, Live};
use crate::step7::{ComSetup, ManagerHooks, Wanted};
use crate::sync::SyncDir;
use crate::sync::{linked_sclb, linked_upload, sync_folder};
use sclbench_link::lock::{WriteLock, Writer};
use sclbench_link::{Event, Finished, MenuFor, MenuLine, Progress};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcessId};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};
use windows_sys::Win32::UI::Shell::{NIN_SELECT, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

mod app;
mod ask;
mod done;
mod foreground;
mod icon;
mod menus;
mod model;
mod online;
mod run;
mod scan;
mod serve;
mod settings;
mod wndproc;
mod write;
pub(crate) use write::look_seen;

pub use app::{
    attach_console, cli, com_setup, first_instance, load_config, log_panics, run_with,
    save_ignore_comments, save_ignore_label_names, save_ignore_time,
};
use app::{exe_dir, spawn_template};
use ask::Ask;
pub use ask::{open_diff, open_in_editor};
use done::{Done, OnlineTarget};
use icon::{NIN_KEYSELECT, TIP, add_tray, balloon, remove_tray, set_icon, set_tip};
use menus::{execute_command, show};
use model::{Scene, gather, scene};
use run::begin_run;
pub use scan::{WinGuard, after_write, detect_report, remember_selection};
use scan::{detect_in, scan};
pub use settings::open_path;
use settings::open_text;

const WM_TRAY: u32 = WM_APP + 1;
const WM_DONE: u32 = WM_APP + 2;
/// A sync folder's state read in the background (`read_later`): lparam is a `Read`.
const WM_STATE: u32 = WM_APP + 5;
/// A TIA Portal `processes()` read finished in the background (`read_tia_later`).
const WM_TIA_STATE: u32 = WM_APP + 20;
const EVENT_SYSTEM_MENUPOPUPSTART: u32 = 6;
const HOTKEY_ID: i32 = 1;
const NIN_BALLOONUSERCLICK: u32 = WM_USER + 5;
const EVENT_SYSTEM_FOREGROUND: u32 = 3;
const WINEVENT_OUTOFCONTEXT: u32 = 0;
/// The Symbol Editor (`S7SYM/S7symapx.exe` on the VM).
const SYMBOL_EDITOR_EXE: &str = "s7symapx.exe";
/// The icon's tip follows a run's progress, once a second.
const TIP_TIMER: usize = 1;
/// Permanent 500 ms foreground poll (`front::FRONT_POLL_MS`): catches TIA Portal V18 restored
/// from the taskbar when Windows sends no `EVENT_SYSTEM_FOREGROUND`.
const FRONT_TIMER: usize = 3;

struct State {
    hwnd: HWND,
    cfg: Config,
    hotkey: Option<Hotkey>,
    hotkey_on: bool,
    hotkey_error_shown: bool,
    /// Why the hotkey does not work, for 8 Settings: not understood, or taken.
    hotkey_problem: Option<String>,
    /// Last foreground root window whose owner process was named (`0` = none or unnamed).
    front_root: isize,
    setup: ComSetup,
    /// What is running, since when and how far, shown in the menu, the window and the icon's tip.
    run: Option<Live>,
    /// The sync folder the run writes into: not read in the background while it runs.
    run_dir: Option<PathBuf>,
    /// When the run began (FILETIME): a STEP 7 program started since is one it brought up.
    run_started: Option<u64>,
    /// What `front during the run:` logged last during a run.
    front_logged: Option<front::LoggedFront>,
    /// EVENT_SYSTEM_FOREGROUND during the run for a window not in front, and the last one's
    /// class and program: logged at the run's end.
    stray_events: u32,
    stray_last: String,
    /// The sync folders' states read, kept between shows.
    states: sync_state::Cache,
    /// The file or folder a click on the last balloon opens.
    last_open: Option<String>,
    /// The last finished run's result, shown by the quick window until a new show or run.
    last_result: Option<RunResult>,
    taskbar_created: u32,
    /// The quick window in place of the Win32 menu (`run_with`).
    popup: Option<Box<dyn Fn(Shown)>>,
    /// The conflict window in place of the message boxes (`run_with`).
    review: Option<Review>,
    /// The project-against-CPU window (`run_with`).
    online: Option<Online>,
    /// A block's difference in that window (`run_with`).
    online_diff: Option<OnlineDiff>,
    /// A block taken from the CPU in that window (`run_with`).
    online_restore: Option<OnlineRestore>,
    /// The project the online-diff window compares, for F5 and block differences.
    online_target: Option<OnlineTarget>,
    /// The project and upload row `U` compares, for F5, block differences and takes.
    upload_target: Option<done::UploadTarget>,
    /// Which comparison window is open: CPU (row 6) or STEP 7 against disk (row 3).
    online_origin: crate::desktop::online_diff::Origin,
    /// Row 3's folders and notes while its comparison window is open (F5 and block diffs use them).
    compare_target: Option<done::CompareTarget>,
    /// Scratch copies made by block differences in this window session; removed on F5 and
    /// when the window closes.
    online_scratches: Vec<PathBuf>,
    /// The scratch copies that already hold a block uploaded from the CPU, by uppercase block.
    online_uploads: std::collections::BTreeMap<String, PathBuf>,
    /// A block difference's background run is going on.
    online_diff_running: bool,
    /// The newest "Show difference" asked while a run was going on: started when it ends.
    online_diff_pending: Option<DiffAsk>,
    /// A "Take from CPU" run is going on in the online-diff window.
    online_restore_running: bool,
    /// The window closed while a block difference ran: clean up after its WM_DONE.
    online_cleanup: bool,
    /// The projects the last popup showed: its commands' indices point into them.
    shown: Vec<ProjectInfo>,
    /// Per-PID cache and active-sync guard for TIA Portal.
    tia: menu::TiaCache,
    /// Last foreground TIA Portal root window handle (for restoring focus to its dialog).
    tia_hwnd: isize,
    /// Which scene the currently shown quick window displays (`Manager` or `Tia`).
    shown_kind: menu::SceneKind,
    /// When the Win32 menu's hotkey or click came, for the time its menu takes to show.
    menu_asked: Option<Instant>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| {
        f(s.borrow_mut()
            .as_mut()
            .expect("state set before the message loop"))
    })
}
