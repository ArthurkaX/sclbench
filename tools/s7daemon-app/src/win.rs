//! The Windows side: s7daemon's tray loop (icon, hotkey while SIMATIC Manager is in front, the
//! runs, the balloons) on its own thread; gpui on the main thread with one window made at start and
//! kept hidden. On the hotkey the tray thread builds the model and sends it through a channel
//! (which wakes gpui's loop); the window fills in, is placed over the Manager, owned by its main
//! window, shown and focused. A chosen row goes back to the tray thread as the Win32 menu's
//! command (`tray::choose`). When gpui cannot start (`start`), or with `menu = classic`, the tray
//! loop runs on the main thread with the Win32 menu. All of it is logged with times in
//! `%LOCALAPPDATA%\s7daemon\daemon.log`.

use crate::nav::Outcome;
use crate::popup::{self, Host, Popup};
use gpui_kit::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use s7daemon::config::Menu;
use s7daemon::desktop::menu::Command;
use s7daemon::desktop::tray::{
    self, OnlineDiffUpdate, OnlineUpdate, RestoreUpdate, Shown, Variant, log, since_ms,
    since_process_start_ms,
};
use s7daemon::ops::review::Request;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateRoundRectRgn, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    MonitorFromWindow, SetWindowRgn,
};
use windows_sys::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows_sys::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST,
    OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Set to make gpui's start fail on purpose: the fallback seen where every PC has a renderer.
const FAIL_RENDERER: &str = "S7DAEMON_FAIL_RENDERER";

/// The tray thread runs: a second tray loop cannot start (one window class, one icon).
static TRAY_STARTED: AtomicBool = AtomicBool::new(false);

enum Msg {
    Show(Box<Shown>),
    /// A run's conflicts: the conflict window shows them, the run waits for its answer.
    Review(Box<Request>),
    /// The online-diff window's state from row 6 or F5.
    Online(Box<OnlineUpdate>),
    /// One block's difference for the online-diff window.
    OnlineDiff(Box<OnlineDiffUpdate>),
    /// One "Take from CPU" update for the online-diff window.
    OnlineRestore(Box<RestoreUpdate>),
    Quit,
}

/// gpui's own log lines (the renderer's among them) into the daemon's log.
struct GpuiLog;

impl log::Log for GpuiLog {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Info
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            log(&format!("gpui {} {}: {}", r.level(), r.target(), r.args()));
        }
    }
    fn flush(&self) {}
}

pub fn hwnd_of(window: &Window) -> Option<HWND> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get() as HWND),
        _ => None,
    }
}

/// The window a file dialog is owned by, as an integer for the dialog thread.
pub fn pick_owner(window: &Window) -> usize {
    hwnd_of(window).map_or(0, |h| h as usize)
}

fn pick_files(
    owner: usize,
    title_text: &str,
    filter_label: &str,
    pattern: &str,
    multi: bool,
    initial_dir: Option<&Path>,
) -> Result<Vec<PathBuf>, String> {
    let filter_text = format!("{filter_label}\0{pattern}\0All files (*.*)\0*.*\0\0");
    let filter: Vec<u16> = filter_text.encode_utf16().collect();
    let initial: Vec<u16> = initial_dir
        .filter(|p| p.is_dir())
        .map(|p| {
            p.display()
                .to_string()
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect()
        })
        .unwrap_or_default();
    let title: Vec<u16> = title_text
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut buf = vec![0u16; 32768];
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner as HWND;
    ofn.lpstrFilter = filter.as_ptr();
    if !initial.is_empty() {
        ofn.lpstrInitialDir = initial.as_ptr();
    }
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = buf.as_mut_ptr();
    ofn.nMaxFile = buf.len() as u32;
    ofn.lpstrTitle = title.as_ptr();
    ofn.Flags = (if multi { OFN_ALLOWMULTISELECT } else { 0 })
        | OFN_EXPLORER
        | OFN_FILEMUSTEXIST
        | OFN_PATHMUSTEXIST
        | OFN_NOCHANGEDIR
        | OFN_HIDEREADONLY;
    let com = unsafe {
        CoInitializeEx(
            std::ptr::null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        )
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    let err = if ok == 0 {
        unsafe { CommDlgExtendedError() }
    } else {
        0
    };
    if com >= 0 {
        unsafe { CoUninitialize() };
    }
    if ok == 0 {
        return if err == 0 {
            Ok(Vec::new())
        } else {
            Err(format!("the file dialog failed (0x{err:x})"))
        };
    }
    Ok(crate::picker::parse_multi(&buf))
}

/// The system's file dialog for panel backups and `.hmi` project databases (several files,
/// `*.psb;*.fwx;*.hmi`), run on its own thread (not inside gpui's update), owned by `owner`;
/// an empty answer is Cancel.
pub fn pick_panels(owner: usize, initial_dir: Option<&Path>) -> Result<Vec<PathBuf>, String> {
    pick_files(
        owner,
        "Add HMI panel backup or .hmi project",
        "HMI panels and project databases (*.psb;*.fwx;*.hmi)",
        "*.psb;*.fwx;*.hmi",
        true,
        initial_dir,
    )
}

pub fn pick_io(owner: usize, initial_dir: Option<&Path>) -> Result<Vec<PathBuf>, String> {
    pick_files(
        owner,
        "Add IO list",
        "IO lists (*.xlsx;*.csv;*.sdf;*.asc)",
        "*.xlsx;*.csv;*.sdf;*.asc",
        true,
        initial_dir,
    )
}

pub fn pick_documents(owner: usize, initial_dir: Option<&Path>) -> Result<Vec<PathBuf>, String> {
    pick_files(
        owner,
        "Add documents",
        "Text files (*.txt;*.md;*.csv;*.log;*.sdf;*.asc)",
        "*.txt;*.md;*.csv;*.log;*.sdf;*.asc",
        true,
        initial_dir,
    )
}

pub fn pick_offline(owner: usize) -> Result<Vec<PathBuf>, String> {
    pick_files(
        owner,
        "Add offline project (.sclb or .s7p)",
        "sclbench or STEP 7 project (*.sclb;*.s7p)",
        "*.sclb;*.s7p",
        false,
        None,
    )
}

/// The system's file dialog for row `U`: one STEP 7 project (`*.s7p`), opening at the parent
/// of the remembered upload when there is one.
pub fn pick_upload(
    owner: usize,
    initial_dir: Option<&std::path::Path>,
) -> Result<Vec<PathBuf>, String> {
    pick_files(
        owner,
        "Compare with upload: choose the upload project (.s7p)",
        "STEP 7 project (*.s7p)",
        "*.s7p",
        false,
        initial_dir,
    )
}

pub fn pick_tia_order(
    owner: usize,
    initial_dir: Option<&std::path::Path>,
) -> Result<Vec<PathBuf>, String> {
    pick_files(
        owner,
        "New TIA project: choose tia-order.txt",
        "TIA order file (tia-order.txt)",
        "tia-order.txt",
        false,
        initial_dir,
    )
}

/// How long ago the key message being handled was posted (`GetMessageTime`, 16 ms steps).
pub fn key_age_ms() -> Option<u32> {
    Some(tray::message_age_ms())
}

/// Takes the focus back to the quick window after its file dialog answers; scheduled outside
/// gpui's update, as the window messages the Win32 call may send meet the App free.
pub fn focus_back(window: &mut Window, cx: &mut App) {
    let Some(hwnd) = hwnd_of(window) else {
        return;
    };
    let hwnd = hwnd as usize;
    window
        .spawn(cx, async move |_| unsafe {
            SetForegroundWindow(hwnd as HWND);
        })
        .detach();
}

/// The window's height for a page of another length (gpui resizes it on its executor); the corners
/// again after that, outside the update: a Win32 call that sends the window messages inside an
/// update meets gpui's App already borrowed, and gpui drops those messages (seen on the VM).
pub fn resize(window: &mut Window, height: f32, cx: &mut App) {
    window.resize(size(px(popup::WIDTH), px(height)));
    let Some(hwnd) = hwnd_of(window) else { return };
    let scale = window.scale_factor();
    let (w, h) = (
        (popup::WIDTH * scale).round() as i32,
        (height * scale).round() as i32,
    );
    let hwnd = hwnd as usize;
    window
        .spawn(cx, async move |_| round(hwnd as HWND, w, h, scale))
        .detach();
}

/// Rounded corners as cts cuts them (`Region`): a window region, whatever the renderer does.
fn round(hwnd: HWND, w: i32, h: i32, scale: f32) {
    let d = (2. * crate::theme::RADIUS * scale).round() as i32;
    unsafe {
        let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, d, d);
        SetWindowRgn(hwnd, rgn, 1);
    }
}

/// The work area of the monitor of `hwnd` (or of the cursor).
pub fn work_area(hwnd: Option<HWND>) -> RECT {
    unsafe {
        let monitor = match hwnd {
            Some(h) => MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST),
            None => {
                let mut p = POINT { x: 0, y: 0 };
                GetCursorPos(&mut p);
                MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST)
            }
        };
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(monitor, &mut info);
        info.rcWork
    }
}

/// Centred over the Manager's window, in its upper third, as cts places its window over the IDE;
/// kept inside the work area.
fn place(manager: Option<HWND>, w: i32, h: i32) -> (i32, i32) {
    place_at(manager, w, h, 3)
}

/// Centred across the Manager's window, its top `1/part` of the space left above it; kept inside
/// the work area.
pub fn place_at(manager: Option<HWND>, w: i32, h: i32, part: i32) -> (i32, i32) {
    let area = work_area(manager);
    let mut over = area;
    if let Some(m) = manager {
        let mut r: RECT = unsafe { std::mem::zeroed() };
        if unsafe { GetWindowRect(m, &mut r) } != 0 && unsafe { IsIconic(m) } == 0 {
            over = r;
        }
    }
    let x = over.left + (over.right - over.left - w) / 2;
    let y = over.top + (over.bottom - over.top - h) / part;
    (
        x.clamp(area.left, (area.right - w).max(area.left)),
        y.clamp(area.top, (area.bottom - h).max(area.top)),
    )
}

/// The window, hidden after a choice or Esc or when it loses the focus (unless a file dialog of
/// its own is open).
struct WinHost {
    visible: Cell<bool>,
    dialog: Cell<bool>,
}

impl Host for WinHost {
    fn hide(&self, window: &mut Window) {
        // posted, not sent: this runs inside gpui's update (see `resize`)
        if let Some(h) = hwnd_of(window) {
            unsafe { ShowWindowAsync(h, SW_HIDE) };
        }
        self.visible.set(false);
        tray::showing(false);
    }

    fn hand(&self, outcome: Outcome, key_ms: Option<u32>) {
        let what = match outcome {
            Outcome::Run(c) if tray::choose(c) => format!("command {}", c.id()),
            Outcome::Run(c) => format!("command {} not handed to the tray", c.id()),
            _ => "closed".into(),
        };
        log(&format!(
            "window: {what}; key handled {} ms after it was posted",
            key_ms.map_or("?".into(), |k| k.to_string())
        ));
    }

    fn tia_build(&self, path: &std::path::Path) {
        let text = path.to_string_lossy();
        let ok = tray::choose_upload(Command::TiaNewProject, &text);
        log(&format!(
            "window: tia build {text} -> {}",
            if ok { "handed to tray" } else { "not handed" }
        ));
    }

    fn upload(&self, command: Command, choice: &s7daemon::s7p_read::upload::UploadChoice) {
        let what = match choice.encode() {
            Ok(text) if tray::choose_upload(command, &text) => format!(
                "upload {} program {} for command {}",
                choice.upload,
                choice.program,
                command.id()
            ),
            Ok(_) => format!("upload command {} not handed to the tray", command.id()),
            Err(why) => format!("upload choice not encoded: {why}"),
        };
        log(&format!("window: {what}"));
    }

    fn commit(&self, command: Command, message: String) {
        let what = if tray::choose_commit(command, &message) {
            format!("commit message {:?} for command {}", message, command.id())
        } else {
            format!("commit command {} not handed to the tray", command.id())
        };
        log(&format!("window: {what}"));
    }

    fn visible(&self) -> bool {
        self.visible.get()
    }

    fn ended(&self) {
        if !tray::refresh() {
            log("window: the run ended; the tray did not take the refresh");
        }
    }

    fn double_click(&self) -> Duration {
        Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }))
    }

    fn dialog_open(&self, open: bool) {
        self.dialog.set(open);
    }

    fn open_report(&self, path: &str) {
        log(&format!("window: report {}", path));
        s7daemon::desktop::win::open_path(path);
    }

    fn dismiss_report(&self) {
        if !tray::dismiss_result() {
            log("window: dismiss; the tray did not take it");
        }
    }
}

/// The window, made hidden at start.
fn open_popup(
    cx: &mut App,
    host: Rc<dyn Host>,
) -> Result<(AnyWindowHandle, Entity<Popup>), String> {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(popup::WIDTH), px(500.)),
        })),
        titlebar: None,
        focus: false,
        show: false,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    };
    let mut entity = None;
    let handle = cx
        .open_window(options, |_, cx| {
            let e = cx.new(|cx| Popup::new(host, cx));
            entity = Some(e.clone());
            e
        })
        .map_err(|e| format!("window not made: {e:#}"))?;
    let entity = entity.ok_or("window made without its view")?;
    Ok((handle.into(), entity))
}

/// What the Win32 show needs, read from the window inside an update.
struct Prepared {
    hwnd: usize,
    scale: f32,
    height: f32,
}

/// The hotkey's model into the hidden window, inside gpui's update.
fn fill(
    window: &mut Window,
    view: &Entity<Popup>,
    shown: &mut Shown,
    cx: &mut App,
) -> Option<Prepared> {
    let pages = std::mem::take(&mut shown.pages);
    let live = shown.live.take();
    let height = view.update(cx, |p, cx| {
        p.fill(pages, shown.first, &shown.settings);
        p.follow(live, cx);
        cx.notify();
        p.height()
    });
    Some(Prepared {
        hwnd: hwnd_of(window)? as usize,
        scale: window.scale_factor(),
        height,
    })
}

/// The window's size in device pixels at `scale`.
fn device_size(p: &Prepared, scale: f32) -> (i32, i32) {
    (
        (popup::WIDTH * scale).round() as i32,
        (p.height * scale).round() as i32,
    )
}

/// Placed, owned, rounded, shown and brought to the front: Win32 only, outside gpui's update
/// (the window's messages reach gpui's window procedure with the App free). Whether the owner was
/// set and the foreground taken.
fn present(p: &Prepared, manager: Option<HWND>) -> (bool, bool) {
    let hwnd = p.hwnd as HWND;
    // a minimized Manager would hide the window it owns: then no owner, the cursor's monitor
    let manager = manager.filter(|&m| unsafe { IsIconic(m) } == 0);
    let (w, h) = device_size(p, p.scale);
    let (x, y) = place(manager, w, h);
    unsafe {
        // moved first: on a monitor of another DPI the window takes that DPI (gpui scales with
        // it), and the size is computed for it
        SetWindowPos(hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        let dpi = GetDpiForWindow(hwnd);
        let scale = if dpi > 0 { dpi as f32 / 96. } else { p.scale };
        let (w, h) = device_size(p, scale);
        let (x, y) = place(manager, w, h);
        // the owner: above the Manager, minimized with it; not an error when it fails
        let owner = manager.map_or(0, |m| m as isize);
        SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, owner);
        let owned = manager.is_some_and(|m| GetWindow(hwnd, GW_OWNER) == m);
        SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
        round(hwnd, w, h, scale);
        ShowWindow(hwnd, SW_SHOW);
        (owned, SetForegroundWindow(hwnd) != 0)
    }
}

/// After the show, inside gpui's update: the keys to the view, the time of the first frame.
fn focus(window: &mut Window, view: &Entity<Popup>, shown: &Shown, cx: &mut App) {
    let focus = view.read(cx).focus_handle().clone();
    window.focus(&focus, cx);
    let t = shown.received;
    // the callbacks run at the start of a frame request, before its draw: the second one comes
    // after the first frame was drawn and presented
    window.on_next_frame(move |w, _| {
        w.on_next_frame(move |_, _| {
            log(&format!(
                "window: first frame drawn {:.0} ms after the hotkey",
                since_ms(t)
            ));
        });
    });
}

/// The model again into the window showing, in place: no new show, the height as it needs.
fn refill(window: &mut Window, view: &Entity<Popup>, shown: &mut Shown, cx: &mut App) {
    let pages = std::mem::take(&mut shown.pages);
    let live = shown.live.take();
    let (before, after) = view.update(cx, |p, cx| {
        let before = p.height();
        p.refresh(pages, shown.first, &shown.settings);
        p.follow(live, cx);
        cx.notify();
        (before, p.height())
    });
    if after != before {
        crate::resize(window, after, cx);
    }
    log(&format!(
        "window: filled again in place {:.0} ms after it was asked",
        since_ms(shown.received)
    ));
}

async fn show(
    cx: &mut AsyncApp,
    handle: AnyWindowHandle,
    view: &Entity<Popup>,
    host: &WinHost,
    mut shown: Shown,
) {
    if shown.hide {
        let _ = handle.update(cx, |_, window, _| {
            if s7daemon::desktop::front::hide_on_foreign_front(
                host.visible.get(),
                window.is_window_active(),
                host.dialog.get(),
                false,
                false,
            ) {
                host.hide(window);
                log("window: foreground moved to another program, hidden");
            }
        });
        return;
    }
    if shown.refresh {
        if host.visible.get() {
            let _ = handle.update(cx, |_, window, cx| refill(window, view, &mut shown, cx));
        }
        return;
    }
    // During a TIA run the popup may stay open without focus while TIA flickers helper forms;
    // pressing the hotkey again toggles it closed instead of re-presenting it.
    if shown.hotkey && host.visible.get() && tray::foreground_is_active_tia_run() {
        let _ = handle.update(cx, |_, window, _| host.hide(window));
        log("window: hotkey toggled closed during TIA run");
        return;
    }
    let Ok(Some(prepared)) = handle.update(cx, |_, window, cx| fill(window, view, &mut shown, cx))
    else {
        return;
    };
    let manager = shown.manager.map(|m| m as HWND);
    let (owned, front) = present(&prepared, manager);
    host.visible.set(true);
    tray::showing(true);
    log(&format!(
        "window: {} shown {:.0} ms after it (model {:.0} ms); owner {}; foreground {}",
        if shown.hotkey { "hotkey" } else { "tray click" },
        since_ms(shown.received),
        shown.built_ms,
        if owned { "Manager" } else { "none" },
        if front { "taken" } else { "REFUSED" }
    ));
    let _ = handle.update(cx, |_, window, cx| focus(window, view, &shown, cx));
}

/// The renderer gpui runs on, for the log.
fn renderer(window: &Window) -> String {
    window.gpu_specs().map_or("unknown".into(), |g| {
        format!(
            "{} ({}, {}){}",
            g.device_name,
            g.driver_name,
            g.driver_info,
            if g.is_software_emulated {
                ", software"
            } else {
                ""
            }
        )
    })
}

/// The tray loop on its thread, with the window in place of the Win32 menu; gpui quits when it
/// ends (Quit).
fn start_tray(tx: async_channel::Sender<Msg>) {
    TRAY_STARTED.store(true, Ordering::Release);
    std::thread::spawn(move || {
        let (popup_tx, review_tx, online_tx, online_diff_tx, online_restore_tx) =
            (tx.clone(), tx.clone(), tx.clone(), tx.clone(), tx.clone());
        let variant = Variant {
            popup: Box::new(move |shown| {
                let _ = popup_tx.send_blocking(Msg::Show(Box::new(shown)));
            }),
            review: std::sync::Arc::new(move |request| {
                if let Err(e) = review_tx.send_blocking(Msg::Review(Box::new(request))) {
                    // the request dropped with it: the run's wait ends, every conflict skipped
                    log(&format!("conflict window: not reached ({e})"));
                }
            }),
            online: std::sync::Arc::new(move |update| {
                if let Err(e) = online_tx.send_blocking(Msg::Online(Box::new(update))) {
                    log(&format!("online diff window: not reached ({e})"));
                }
            }),
            online_diff: std::sync::Arc::new(move |update| {
                if let Err(e) = online_diff_tx.send_blocking(Msg::OnlineDiff(Box::new(update))) {
                    log(&format!("online diff window: difference not reached ({e})"));
                }
            }),
            online_restore: std::sync::Arc::new(move |update| {
                if let Err(e) =
                    online_restore_tx.send_blocking(Msg::OnlineRestore(Box::new(update)))
                {
                    log(&format!("online diff window: restore not reached ({e})"));
                }
            }),
        };
        if let Err(e) = s7daemon::desktop::win::run_with(Some(variant)) {
            log(&format!("tray: {e}"));
        }
        let _ = tx.send_blocking(Msg::Quit);
    });
}

/// The window made hidden, then the tray started: the tray runs only once the window exists, so a
/// start that fails leaves the Win32 menu to the main thread.
fn launch(cx: &mut App) -> Result<(), String> {
    gpui_kit::init(cx);
    if std::env::var_os(FAIL_RENDERER).is_some() {
        panic!("{FAIL_RENDERER} is set");
    }
    let host = Rc::new(WinHost {
        visible: Cell::new(false),
        dialog: Cell::new(false),
    });
    let (handle, view) = open_popup(cx, host.clone())?;
    let (review_handle, review) = crate::review_win::open(cx)?;
    let (online_handle, online) = crate::online_win::open(cx)?;
    let _ = handle.update(cx, |_, window, cx| {
        log(&format!(
            "window made hidden {:.0} ms after the process started; renderer: {}; scale {}",
            since_process_start_ms(),
            renderer(window),
            window.scale_factor()
        ));
        // Alt+F4 would destroy the one window the tray shows: it hides instead
        let h = host.clone();
        window.on_window_should_close(cx, move |window, _| {
            h.hide(window);
            false
        });
        let h = host.clone();
        view.update(cx, |_, cx| {
            cx.observe_window_activation(window, move |_, window, _| {
                if !window.is_window_active()
                    && popup::hide_on_focus_lost(
                        h.visible.get(),
                        h.dialog.get(),
                        tray::foreground_is_active_tia_run(),
                    )
                {
                    h.hide(window);
                    log("window: focus lost, hidden");
                }
            })
            .detach();
        });
    });
    let (tx, rx) = async_channel::unbounded::<Msg>();
    start_tray(tx);
    cx.spawn(async move |cx| {
        while let Ok(msg) = rx.recv().await {
            match msg {
                Msg::Show(shown) => show(cx, handle, &view, &host, *shown).await,
                Msg::Review(request) => {
                    crate::review_win::show(cx, review_handle, &review, *request).await
                }
                Msg::Online(update) => {
                    crate::online_win::show(cx, online_handle, &online, *update).await
                }
                Msg::OnlineDiff(update) => {
                    crate::online_win::show_diff(cx, online_handle, &online, *update).await
                }
                Msg::OnlineRestore(update) => {
                    crate::online_win::show_restore(cx, online_handle, &online, *update).await
                }
                Msg::Quit => {
                    cx.update(|cx| cx.quit());
                    break;
                }
            }
        }
    })
    .detach();
    Ok(())
}

/// gpui's whole run: `Ok` after Quit, the reason when the window could not be made.
fn window() -> Result<(), String> {
    let failed = Rc::new(RefCell::new(None));
    let failed_in = failed.clone();
    application().run(move |cx| {
        if let Err(e) = launch(cx) {
            *failed_in.borrow_mut() = Some(e);
            cx.quit();
        }
    });
    failed.take().map_or(Ok(()), Err)
}

pub fn run() {
    let _ = log::set_logger(&GpuiLog).map(|()| log::set_max_level(log::LevelFilter::Info));
    s7daemon::desktop::win::log_panics();
    let fallback = match s7daemon::desktop::win::load_config().menu {
        Menu::Classic => {
            log("menu = classic: the Win32 menu");
            true
        }
        Menu::Window => match crate::start::window(window) {
            Ok(()) => false,
            Err(e) if TRAY_STARTED.load(Ordering::Acquire) => {
                log(&format!(
                    "gpui ended after the tray started: {e}; s7daemon ends"
                ));
                false
            }
            Err(e) => {
                log(&format!("renderer: {e}; falling back to the Win32 menu"));
                true
            }
        },
    };
    if fallback && let Err(e) = s7daemon::desktop::win::run_with(None) {
        log(&format!("tray: {e}"));
    }
}
