//! The tray icon: added, its picture and tip while a run goes, its balloons.

use super::{WM_TRAY, with};
use crate::desktop::wnd::fixed;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_ERROR, NIIF_INFO, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, HICON, IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTCOLOR, LR_SHARED, LoadIconW,
    LoadImageW, SM_CXSMICON, SM_CYSMICON,
};

fn tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = hwnd;
    d.uID = 1;
    d
}

/// The exe's icon resource `id` (s7daemon-app's `res/s7daemon.rc`: 1 the icon, 2 while a run
/// goes) at the tray's size, which is the DPI's; the system's application icon when the exe has
/// none (s7daemon-cli, a build without a resource compiler).
fn tray_icon(id: u16) -> HICON {
    unsafe {
        let icon = LoadImageW(
            GetModuleHandleW(std::ptr::null()),
            id as usize as *const u16,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            // shared: loaded once per size, not a new handle on each run
            LR_SHARED | LR_DEFAULTCOLOR,
        );
        if icon.is_null() {
            LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)
        } else {
            icon as HICON
        }
    }
}

const ICON: u16 = 1;
const ICON_BUSY: u16 = 2;

/// Enter or Space on the icon (Win+B, then the arrows): `NIN_SELECT | NINF_KEY`.
pub(super) const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

/// The icon, in version 4: its messages name the event (`NIN_SELECT` for the left click or the
/// keyboard, `WM_CONTEXTMENU` for the right click or Shift+F10) instead of the raw mouse buttons,
/// so the right click and the keyboard get the menu Windows' own icons give. The tip is drawn
/// by the shell only with `NIF_SHOWTIP` in this version.
pub(super) fn add_tray(hwnd: HWND) {
    let mut d = tray_data(hwnd);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
    d.uCallbackMessage = WM_TRAY;
    let busy = with(|s| s.run.is_some());
    d.hIcon = tray_icon(if busy { ICON_BUSY } else { ICON });
    d.szTip = fixed(TIP);
    unsafe { Shell_NotifyIconW(NIM_ADD, &d) };
    d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    unsafe { Shell_NotifyIconW(NIM_SETVERSION, &d) };
}

/// The icon in the run's colour while one goes, back after it.
pub(super) fn set_icon(hwnd: HWND, busy: bool) {
    let mut d = tray_data(hwnd);
    d.uFlags = NIF_ICON | NIF_SHOWTIP;
    d.hIcon = tray_icon(if busy { ICON_BUSY } else { ICON });
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
}

/// The icon's tip when nothing runs.
pub(super) const TIP: &str = "s7daemon: STEP 7 sync";

pub(super) fn set_tip(hwnd: HWND, tip: &str) {
    let mut d = tray_data(hwnd);
    d.uFlags = NIF_TIP | NIF_SHOWTIP;
    d.szTip = fixed(tip);
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
}

pub(super) fn remove_tray(hwnd: HWND) {
    let d = tray_data(hwnd);
    unsafe { Shell_NotifyIconW(NIM_DELETE, &d) };
}

pub(super) fn balloon(hwnd: HWND, title: &str, text: &str, error: bool) {
    let mut d = tray_data(hwnd);
    d.uFlags = NIF_INFO | NIF_SHOWTIP;
    d.szInfoTitle = fixed(title);
    d.szInfo = fixed(text);
    d.dwInfoFlags = if error { NIIF_ERROR } else { NIIF_INFO };
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
}
