use super::foreground::{follow_foreground, on_foreground, on_menu_start};
use super::wndproc::wndproc;
use super::*;
use sclbench_link::lock::{WriteLock, Writer};

pub(super) fn exe_dir() -> String {
    let mut buf = [0u16; 1024];
    let n = unsafe { GetModuleFileNameW(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) }
        as usize;
    let path = String::from_utf16_lossy(&buf[..n]);
    path.rsplit_once('\\')
        .map_or(".".into(), |(d, _)| d.to_string())
}

fn message(text: &str) {
    let t = wide(text);
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            t.as_ptr(),
            w!("s7daemon"),
            MB_OK | MB_ICONWARNING,
        )
    };
}

/// Startup cleanup of what a crashed tray or run left: online-diff scratch copies in the temp
/// folder, old write work folders, a stale `writing.txt` note (the named mutex itself is
/// released by Windows), and orphaned helpers of this program whose parent died.
fn startup_cleanup() {
    let online = std::env::temp_dir().join("s7daemon-online-scratch");
    if online.is_dir() && std::fs::remove_dir_all(&online).is_ok() {
        log("startup: removed leftover online-diff scratch copies");
    }
    write::clean_startup();
    let had_note = WriteLock::system().holder().is_some();
    match WriteLock::system().take(&Writer::new("s7daemon", "")) {
        Ok(held) => {
            drop(held);
            if had_note {
                log("startup: removed a stale write lock note");
            }
        }
        Err(refused) => {
            if had_note {
                log(&format!("startup: write lock is still held: {refused}"));
            }
        }
    }
    stop_orphan_helpers("startup");
}

/// Stops orphaned helper processes and logs their PIDs when there were any.
fn stop_orphan_helpers(when: &str) {
    let killed = clean_helpers();
    if !killed.is_empty() {
        log(&format!(
            "{when}: stopped leftover helper process(es): {killed:?}"
        ));
    }
}

/// Ends `s7com32.exe`, `s7read32.exe` and `s7write32.exe` processes of this program's helper
/// folder whose parent process is gone: helpers orphaned by a crashed daemon (never a helper of
/// a live process).
fn clean_helpers() -> Vec<u32> {
    use crate::desktop::wnd::from_wide;
    use std::collections::HashSet;
    use windows_sys::Win32::Storage::FileSystem::SYNCHRONIZE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
    };
    let dir = exe_dir();
    let helpers: Vec<(String, String)> = [
        s7com::protocol::HELPER_EXE,
        crate::step7::READ_HELPER,
        crate::step7::WRITE_HELPER,
    ]
    .into_iter()
    .map(|name| {
        (
            name.to_lowercase(),
            format!("{}\\{}", dir.trim_end_matches('\\'), name),
        )
    })
    .collect();
    let mut procs: Vec<(u32, u32, String)> = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Vec::new();
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap, &mut e) != 0;
        while more {
            procs.push((
                e.th32ProcessID,
                e.th32ParentProcessID,
                from_wide(&e.szExeFile).to_lowercase(),
            ));
            more = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    let alive: HashSet<u32> = procs.iter().map(|(pid, _, _)| *pid).collect();
    let mut killed = Vec::new();
    for (pid, parent, name) in procs {
        if alive.contains(&parent) {
            continue;
        }
        let Some(path) = crate::desktop::wnd::process_path(pid) else {
            continue;
        };
        if !helpers
            .iter()
            .any(|(helper, full)| *helper == name && path.eq_ignore_ascii_case(full))
        {
            continue;
        }
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE | SYNCHRONIZE, 0, pid);
            if h.is_null() {
                continue;
            }
            if TerminateProcess(h, 1) != 0 {
                WaitForSingleObject(h, 2000);
                killed.push(pid);
            }
            CloseHandle(h);
        }
    }
    killed
}

/// Logs every panic to `%LOCALAPPDATA%\s7daemon\daemon.log` before it unwinds (or aborts, inside a
/// window procedure). Installed once at startup of the tray and the command line.
pub fn log_panics() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log(&format!("panic: {info}"));
        previous(info);
    }));
}

/// `s7daemon.ini` beside the program.
pub(super) fn ini_path() -> String {
    format!("{}\\s7daemon.ini", exe_dir())
}

/// The settings from `s7daemon.ini` beside the program; problems go to the log.
pub fn load_config() -> Config {
    let ini = ini_path();
    let (cfg, warnings) = match std::fs::read_to_string(&ini) {
        Ok(text) => Config::parse(&text),
        Err(_) => (Config::default(), Vec::new()),
    };
    for w in &warnings {
        log(&format!("{ini}: {w}"));
    }
    cfg
}

/// Writes the online-diff window's "Ignore time stamps" checkbox into `s7daemon.ini`, keeping the
/// rest of the file. The window reads it at the next start (8 Settings reads the file again).
pub fn save_ignore_time(value: bool) -> Result<(), String> {
    save_flag(Config::with_ignore_time, value)
}

/// Writes the online-diff window's "Ignore label names" checkbox into `s7daemon.ini`, keeping
/// the rest of the file.
pub fn save_ignore_label_names(value: bool) -> Result<(), String> {
    save_flag(Config::with_ignore_label_names, value)
}

/// Writes the online-diff window's "Ignore comments" checkbox into `s7daemon.ini`, keeping the
/// rest of the file.
pub fn save_ignore_comments(value: bool) -> Result<(), String> {
    save_flag(Config::with_ignore_comments, value)
}

fn save_flag(update: fn(&str, bool) -> String, value: bool) -> Result<(), String> {
    let ini = ini_path();
    let text = match std::fs::read_to_string(&ini) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{ini}: {e}")),
    };
    let updated = update(&text, value);
    std::fs::write(&ini, updated).map_err(|e| format!("{ini}: {e}"))
}

/// A program of the GUI subsystem started from a console with its output not redirected: print
/// into that console.
pub fn attach_console() {
    unsafe {
        let h = GetStdHandle(STD_OUTPUT_HANDLE);
        if h.is_null() || h == INVALID_HANDLE_VALUE {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

/// The command line (`export|import|compare|status|commit`, `write-build`), with the checks of the
/// menu.
pub fn cli(args: &[String]) -> i32 {
    log_panics();
    stop_orphan_helpers("run");
    let cfg = load_config();
    if args.first().is_some_and(|a| a == "write-build") {
        return write::cli(&args[1..], &cfg);
    }
    let sclbench = partner::sclbench_exe(&cfg.sclbench, Path::new(&exe_dir()), &|p| p.is_file());
    let tools = crate::cli::Tools {
        git: cfg.git.clone(),
        sclbench,
    };
    crate::cli::main(args, &com_setup(&cfg), &tools, &WinGuard)
}

/// The way to STEP 7: the helpers beside the exe (`s7com32.exe` by default, the C helpers as
/// the fallback or with `helper = c`).
pub fn com_setup(cfg: &Config) -> ComSetup {
    ComSetup {
        helpers: Some(PathBuf::from(exe_dir())),
        helper: cfg.helper,
        manager: Some(ManagerHooks {
            remember: remember_selection,
            after: after_write,
        }),
    }
}

/// Whether this is the only tray program of the session (the mutex `Local\s7daemon`); a second
/// one says so and ends. The mutex is held until the process ends.
pub fn first_instance() -> bool {
    unsafe {
        let mutex = CreateMutexW(std::ptr::null(), 0, w!("Local\\s7daemon"));
        if !mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            message("s7daemon is already running (see the tray).");
            return false;
        }
    }
    true
}

/// The tray loop on this thread until Quit; with a `variant`, the quick window in place of the
/// Win32 menu. `first_instance` was asked before.
struct ParsedHotkey {
    hotkey: Option<Hotkey>,
    problem: Option<String>,
}

fn hotkey_from(cfg: &Config) -> ParsedHotkey {
    match Hotkey::parse(&cfg.hotkey) {
        Ok(h) => ParsedHotkey {
            hotkey: Some(h),
            problem: None,
        },
        Err(e) => {
            message(&format!(
                "s7daemon.ini: {e}\nThe tray icon's menu works without it."
            ));
            ParsedHotkey {
                hotkey: None,
                problem: Some(format!("not understood: {e}")),
            }
        }
    }
}

fn create_main_window() -> Result<HWND, String> {
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let class = w!("s7daemon");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: class,
            ..std::mem::zeroed()
        };
        if RegisterClassW(&wc) == 0 {
            return Err("RegisterClassW failed".into());
        }
        // a hidden popup, not a message-only window: TrackPopupMenu needs a window that can come
        // to the foreground
        let hwnd = CreateWindowExW(
            0,
            class,
            w!("s7daemon"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return Err("CreateWindowExW failed".into());
        }
        Ok(hwnd)
    }
}

struct WindowHandlers {
    popup: Option<Box<dyn Fn(Shown)>>,
    review: Option<Review>,
    online: Option<Online>,
    online_diff: Option<OnlineDiff>,
    online_restore: Option<OnlineRestore>,
}

impl WindowHandlers {
    fn from_variant(variant: Option<Variant>) -> Self {
        match variant {
            Some(v) => Self {
                popup: Some(v.popup),
                review: Some(v.review),
                online: Some(v.online),
                online_diff: Some(v.online_diff),
                online_restore: Some(v.online_restore),
            },
            None => Self {
                popup: None,
                review: None,
                online: None,
                online_diff: None,
                online_restore: None,
            },
        }
    }
}

fn install_state(
    hwnd: HWND,
    cfg: Config,
    hotkey: Option<Hotkey>,
    hotkey_problem: Option<String>,
    setup: ComSetup,
    variant: Option<Variant>,
) {
    let handlers = WindowHandlers::from_variant(variant);
    unsafe {
        STATE.with(|s| {
            *s.borrow_mut() = Some(State {
                hwnd,
                cfg,
                hotkey,
                hotkey_on: false,
                hotkey_error_shown: false,
                hotkey_problem,
                front_root: 0,
                setup,
                run: None,
                run_dir: None,
                run_started: None,
                front_logged: None,
                stray_events: 0,
                stray_last: String::new(),
                states: sync_state::Cache::default(),
                last_open: None,
                last_result: None,
                taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
                popup: handlers.popup,
                review: handlers.review,
                online: handlers.online,
                online_diff: handlers.online_diff,
                online_restore: handlers.online_restore,
                online_target: None,
                upload_target: None,
                online_origin: crate::desktop::online_diff::Origin::Cpu,
                compare_target: None,
                online_scratches: Vec::new(),
                online_uploads: std::collections::BTreeMap::new(),
                online_diff_running: false,
                online_diff_pending: None,
                online_restore_running: false,
                online_cleanup: false,
                shown: Vec::new(),
                tia: menu::TiaCache::default(),
                tia_hwnd: 0,
                shown_kind: menu::SceneKind::Manager,
                menu_asked: None,
            })
        });
    }
}

pub fn run_with(variant: Option<Variant>) -> Result<(), String> {
    let cfg = load_config();
    let ParsedHotkey {
        hotkey,
        problem: hotkey_problem,
    } = hotkey_from(&cfg);
    let setup = com_setup(&cfg);
    log(&setup.describe());

    let hwnd = create_main_window()?;
    let hotkey_text = cfg.hotkey.clone();
    install_state(hwnd, cfg, hotkey, hotkey_problem, setup, variant);
    unsafe {
        TRAY.store(hwnd as usize, Ordering::Release);
        add_tray(hwnd);
        log(&format!(
            "tray icon added {:.1} ms after the process started",
            since_process_start_ms()
        ));
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            std::ptr::null_mut(),
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        // the Win32 menu's show, for its time from the hotkey (out of context: delivered by the
        // menu's own modal loop on this thread)
        SetWinEventHook(
            EVENT_SYSTEM_MENUPOPUPSTART,
            EVENT_SYSTEM_MENUPOPUPSTART,
            std::ptr::null_mut(),
            Some(on_menu_start),
            GetCurrentProcessId(),
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        follow_foreground(None);
        SetTimer(hwnd, FRONT_TIMER, front::FRONT_POLL_MS, None);
        serve::start(hwnd);
        SetTimer(hwnd, serve::LINK_TIMER, 2000, None);
        write::left_over(hwnd);
        startup_cleanup();
        log(&format!(
            "started ({}); hotkey {hotkey_text} (while SIMATIC Manager, TIA Portal or a window of a run is in front)",
            env!("CARGO_PKG_VERSION")
        ));

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        TRAY.store(0, Ordering::Release);
        remove_tray(hwnd);
    }
    Ok(())
}

/// A program from a command line template, hidden console, not waited for.
pub(super) fn spawn_template(template: &str, values: &[(&str, &str)]) -> bool {
    let parts = command_line(template, values);
    let Some((program, args)) = parts.split_first() else {
        return false;
    };
    match std::process::Command::new(program).args(args).spawn() {
        Ok(_) => true,
        Err(e) => {
            log(&format!("{program}: {e}"));
            false
        }
    }
}
