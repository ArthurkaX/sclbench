//! Windows and processes as plain lists: the enumerations collected into vectors, so the editor's
//! logic (`editors.rs`) reads as Rust rather than as callbacks.

use super::com::from_wide;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{
    CloseHandle, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, WAIT_OBJECT_0, WPARAM,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentProcessId, INFINITE, SetEvent,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EnumChildWindows, EnumThreadWindows, EnumWindows, GW_CHILD, GW_HWNDNEXT,
    GW_OWNER, GWL_STYLE, GetClassNameW, GetDlgCtrlID, GetParent, GetWindow, GetWindowLongW,
    GetWindowTextW, GetWindowThreadProcessId, IsChild, IsWindow, IsWindowVisible, MSG,
    MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, PostMessageW, QS_ALLINPUT,
    SMTO_ABORTIFHUNG, SendMessageTimeoutW, TranslateMessage, WM_CLOSE,
};

/// A process running now: its id and its file name.
#[derive(Debug, Clone)]
pub struct Process {
    pub pid: u32,
    pub exe: String,
}

/// Every process, from one snapshot.
pub fn processes() -> Vec<Process> {
    let mut out = Vec::new();
    // SAFETY: a snapshot handle, closed below; the entry's size set as the API wants
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap, &mut pe);
        while more != 0 {
            out.push(Process {
                pid: pe.th32ProcessID,
                exe: from_wide(&pe.szExeFile),
            });
            more = Process32NextW(snap, &mut pe);
        }
        CloseHandle(snap);
    }
    out
}

/// The processes of the file `exe` (any case).
pub fn pids_of(exe: &str) -> Vec<u32> {
    processes()
        .into_iter()
        .filter(|p| p.exe.eq_ignore_ascii_case(exe))
        .map(|p| p.pid)
        .collect()
}

/// Each process's file name, looked up many times during one scan of the windows.
pub fn exe_names() -> HashMap<u32, String> {
    processes().into_iter().map(|p| (p.pid, p.exe)).collect()
}

/// The Terminal Services session of a process (`None` when it cannot be read).
pub fn session_of(pid: u32) -> Option<u32> {
    let mut s = 0u32;
    // SAFETY: one number out
    (unsafe { ProcessIdToSessionId(pid, &mut s) } != 0).then_some(s)
}

pub fn own_session() -> Option<u32> {
    // SAFETY: no arguments
    session_of(unsafe { GetCurrentProcessId() })
}

unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> i32 {
    // SAFETY: `l` is the vector `top_windows`/`descendants` lent for the enumeration
    unsafe { (*(l as *mut Vec<HWND>)).push(h) };
    1
}

/// The top-level windows, in Z order.
pub fn top_windows() -> Vec<HWND> {
    let mut v: Vec<HWND> = Vec::new();
    // SAFETY: the callback only pushes into `v`, which outlives the call
    unsafe { EnumWindows(Some(collect), &mut v as *mut Vec<HWND> as LPARAM) };
    v
}

/// The top-level windows of one thread (the COM STA's dialogs live on its own thread).
pub fn thread_windows(tid: u32) -> Vec<HWND> {
    let mut v: Vec<HWND> = Vec::new();
    // SAFETY: the callback only pushes into `v`, which outlives the call
    unsafe { EnumThreadWindows(tid, Some(collect), &mut v as *mut Vec<HWND> as LPARAM) };
    v
}

/// Every window under `h`, at any depth.
pub fn descendants(h: HWND) -> Vec<HWND> {
    let mut v: Vec<HWND> = Vec::new();
    // SAFETY: as `top_windows`
    unsafe { EnumChildWindows(h, Some(collect), &mut v as *mut Vec<HWND> as LPARAM) };
    v
}

/// The direct children of `h` (an MDI client's windows), in Z order.
pub fn children(h: HWND) -> Vec<HWND> {
    let mut out = Vec::new();
    // SAFETY: plain window queries
    let mut c = unsafe { GetWindow(h, GW_CHILD) };
    while !c.is_null() {
        out.push(c);
        c = unsafe { GetWindow(c, GW_HWNDNEXT) };
    }
    out
}

pub fn class(h: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: the buffer's length given
    let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) };
    from_wide(&buf[..n.max(0) as usize])
}

pub fn title(h: HWND) -> String {
    let mut buf = [0u16; 512];
    // SAFETY: the buffer's length given
    let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
    from_wide(&buf[..n.max(0) as usize])
}

pub fn pid(h: HWND) -> u32 {
    let mut p = 0u32;
    // SAFETY: one number out
    unsafe { GetWindowThreadProcessId(h, &mut p) };
    p
}

pub fn visible(h: HWND) -> bool {
    // SAFETY: a plain query
    unsafe { IsWindowVisible(h) != 0 }
}

pub fn owned(h: HWND) -> bool {
    // SAFETY: a plain query
    !unsafe { GetWindow(h, GW_OWNER) }.is_null()
}

pub fn alive(h: HWND) -> bool {
    // SAFETY: a plain query
    unsafe { IsWindow(h) != 0 }
}

pub fn is_child(parent: HWND, h: HWND) -> bool {
    // SAFETY: a plain query
    unsafe { IsChild(parent, h) != 0 }
}

pub fn style(h: HWND) -> u32 {
    // SAFETY: a plain query
    unsafe { GetWindowLongW(h, GWL_STYLE) as u32 }
}

pub fn dlg_ctrl_id(h: HWND) -> i32 {
    // SAFETY: a plain query
    unsafe { GetDlgCtrlID(h) }
}

pub fn parent(h: HWND) -> HWND {
    // SAFETY: a plain query
    unsafe { GetParent(h) }
}

/// A message sent with a limit (a hung window does not hang the helper); its result.
pub fn send(h: HWND, msg: u32, w: WPARAM, l: LPARAM, ms: u32) -> Option<usize> {
    let mut r = 0usize;
    // SAFETY: the message's own contract is the caller's: only numbers and buffers of ours pass
    let ok = unsafe { SendMessageTimeoutW(h, msg, w, l, SMTO_ABORTIFHUNG, ms, &mut r) };
    (ok != 0).then_some(r)
}

pub fn post_close(h: HWND) {
    // SAFETY: a posted message
    unsafe { PostMessageW(h, WM_CLOSE, 0, 0) };
}

/// Waits up to `limit` for `gone` to hold, looking every 100 ms (messages pumped meanwhile).
pub fn wait_until(limit: Duration, mut gone: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + limit;
    while !gone() {
        if Instant::now() >= end {
            return false;
        }
        pump(Duration::from_millis(100));
    }
    true
}

/// An auto-reset event that wakes the COM thread when the stdin reader has a line or the end.
pub struct Wake(HANDLE);

// SAFETY: a Win32 event handle may be used from any thread; SetEvent and waits are thread-safe.
unsafe impl Send for Wake {}
unsafe impl Sync for Wake {}

impl Wake {
    pub fn new() -> Option<Arc<Wake>> {
        // SAFETY: an unnamed, initially unsignaled, auto-reset event; null attributes and name
        let h = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
        (!h.is_null()).then_some(Arc::new(Wake(h)))
    }

    pub fn signal(&self) {
        // SAFETY: the handle is valid while `self` lives
        unsafe {
            SetEvent(self.0);
        }
    }

    /// Blocks until `signal` or a queued window message, taking the messages as they come.
    pub fn wait(&self) {
        let handles = [self.0];
        loop {
            // SAFETY: one valid handle, no wait-all, INFINITE never times out; the queue is ours
            let r =
                unsafe { MsgWaitForMultipleObjects(1, handles.as_ptr(), 0, INFINITE, QS_ALLINPUT) };
            if r == WAIT_OBJECT_0 {
                return;
            }
            // a queued message wakes the wait too: dispatch it, then keep waiting for input
            if r == WAIT_OBJECT_0 + 1 {
                pump(Duration::ZERO);
                continue;
            }
            // a failed wait is not a reason to spin: take messages, let the caller see the state
            pump(Duration::from_millis(5));
            return;
        }
    }
}

impl Drop for Wake {
    fn drop(&mut self) {
        // SAFETY: this `Wake` owns the handle; closed once here
        unsafe {
            CloseHandle(self.0);
        }
    }
}

/// Sleeps for `d` while taking this thread's messages: the session's thread is a COM STA, whose
/// hidden window must answer (a program broadcasting a message to every window waits for it, and
/// STEP 7's server may call back), during a wait as between commands.
pub fn pump(d: Duration) {
    let end = Instant::now() + d;
    loop {
        // SAFETY: the thread's own message queue
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        let ms = left.as_millis().min(u128::from(u32::MAX - 1)) as u32;
        // SAFETY: no handles, only the queue
        unsafe { MsgWaitForMultipleObjects(0, std::ptr::null(), 0, ms, QS_ALLINPUT) };
    }
}

/// Text of a window through `WM_GETTEXT` (edit controls of another process too), with limits.
pub fn window_text(h: HWND, cap: usize) -> Option<String> {
    const WM_GETTEXT: u32 = 0x000D;
    const WM_GETTEXTLENGTH: u32 = 0x000E;
    let len = send(h, WM_GETTEXTLENGTH, 0, 0, 2000)?.min(cap);
    if len == 0 {
        return None;
    }
    let mut buf = vec![0u16; len + 1];
    send(h, WM_GETTEXT, len + 1, buf.as_mut_ptr() as LPARAM, 2000)?;
    Some(from_wide(&buf))
}
