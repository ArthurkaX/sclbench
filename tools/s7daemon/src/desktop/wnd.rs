//! Small helpers over window handles and UTF-16 texts, shared by the tray window and the
//! reading of the Manager's controls.

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::BOOL;

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// A fixed text field of a Windows structure (by value: NOTIFYICONDATAW is packed on 32-bit).
pub(crate) fn fixed<const N: usize>(s: &str) -> [u16; N] {
    let mut dst = [0u16; N];
    for (d, c) in dst.iter_mut().zip(s.encode_utf16().take(N - 1)) {
        *d = c;
    }
    dst
}

pub(crate) fn from_wide(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

pub(crate) fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

/// The full executable path of a process.
pub(crate) fn process_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut n);
        CloseHandle(h);
        (ok != 0).then(|| String::from_utf16_lossy(&buf[..n as usize]))
    }
}

/// The executable's file name of a process, lowercase.
pub(crate) fn process_name(pid: u32) -> Option<String> {
    process_path(pid).map(|path| path.rsplit('\\').next().unwrap_or("").to_lowercase())
}

/// The process that started `pid` (`None` when it is not found; the parent may be gone and its
/// number taken by another process, which the caller's own pid cannot be while it runs).
pub(crate) fn parent_pid(pid: u32) -> Option<u32> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        let mut more = Process32FirstW(snap, &mut e) != 0;
        while more {
            if e.th32ProcessID == pid {
                found = Some(e.th32ParentProcessID);
                break;
            }
            more = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
        found
    }
}

/// When the process started, as a FILETIME in 100 ns units.
pub(crate) fn process_started(pid: u32) -> Option<u64> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut t: [FILETIME; 4] = std::mem::zeroed();
        let [created, exited, kernel, user] = &mut t;
        let ok = GetProcessTimes(h, created, exited, kernel, user);
        CloseHandle(h);
        (ok != 0).then(|| (u64::from(t[0].dwHighDateTime) << 32) | u64::from(t[0].dwLowDateTime))
    }
}

/// Now, as a FILETIME in 100 ns units (`process_started`'s clock).
pub(crate) fn now_filetime() -> u64 {
    let mut t = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    unsafe { GetSystemTimeAsFileTime(&mut t) };
    (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
}

/// The window a ghost window stands for (user32's `HungWindowFromGhostWindow`, exported since
/// Vista but in no SDK header: looked up by name).
pub(crate) fn ghost_target(ghost: HWND) -> Option<HWND> {
    type F = unsafe extern "system" fn(HWND) -> HWND;
    unsafe {
        let user32 = GetModuleHandleW(windows_sys::core::w!("user32.dll"));
        let f = GetProcAddress(user32, windows_sys::core::s!("HungWindowFromGhostWindow"))?;
        // the export's signature: HWND HungWindowFromGhostWindow(HWND)
        let f: F = std::mem::transmute::<unsafe extern "system" fn() -> isize, F>(f);
        let h = f(ghost);
        (!h.is_null()).then_some(h)
    }
}

pub(crate) fn window_text(hwnd: HWND) -> String {
    let mut buf = [0u16; 1024];
    let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) }.max(0) as usize;
    String::from_utf16_lossy(&buf[..n])
}

pub(crate) fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) }.max(0) as usize;
    String::from_utf16_lossy(&buf[..n])
}

pub(crate) fn visible(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd) != 0 }
}

pub(crate) unsafe extern "system" fn enum_all(hwnd: HWND, lparam: LPARAM) -> BOOL {
    unsafe { (*(lparam as *mut Vec<HWND>)).push(hwnd) };
    1
}

pub(crate) fn descendants(hwnd: HWND) -> Vec<HWND> {
    let mut out: Vec<HWND> = Vec::new();
    unsafe { EnumChildWindows(hwnd, Some(enum_all), &mut out as *mut Vec<HWND> as LPARAM) };
    out
}
