//! The selection of the Manager's active project window: TVM_/LVM_ messages with a buffer in the
//! Manager's memory (`selection::layout`), read and set from another process.

use crate::desktop::selection::{Selection, layout};
use crate::desktop::wnd::{class_name, descendants, from_wide, pid_of, visible};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAllocEx, VirtualFreeEx,
};
use windows_sys::Win32::System::Threading::{
    IsWow64Process, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_OPERATION,
    PROCESS_VM_READ, PROCESS_VM_WRITE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::BOOL;

const TVM_GETNEXTITEM: u32 = 0x110A;
const TVM_GETITEMW: u32 = 0x113E;
const TVGN_PARENT: usize = 3;
const TVGN_CARET: usize = 9;
const LVM_GETNEXTITEM: u32 = 0x100C;
const LVM_GETITEMTEXTW: u32 = 0x1073;
const LVNI_SELECTED: isize = 2;
const TEXT_AT: usize = 128;
const CCH: usize = 260;

/// The Manager's memory: a page for one message's structure and text.
struct Remote {
    process: HANDLE,
    buf: *mut core::ffi::c_void,
    /// The Manager is a 64-bit process (it is a 32-bit one: STEP 7 V5.x).
    wide: bool,
}

impl Remote {
    fn open(pid: u32) -> Result<Remote, String> {
        unsafe {
            let process = OpenProcess(
                PROCESS_VM_OPERATION
                    | PROCESS_VM_READ
                    | PROCESS_VM_WRITE
                    | PROCESS_QUERY_LIMITED_INFORMATION,
                0,
                pid,
            );
            if process.is_null() {
                return Err(format!("OpenProcess({pid}) failed: {}", GetLastError()));
            }
            let mut wow: BOOL = 0;
            IsWow64Process(process, &mut wow);
            let wide = wow == 0 && cfg!(target_pointer_width = "64");
            let buf = VirtualAllocEx(
                process,
                std::ptr::null(),
                4096,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_READWRITE,
            );
            if buf.is_null() {
                CloseHandle(process);
                return Err(format!("VirtualAllocEx failed: {}", GetLastError()));
            }
            let r = Remote { process, buf, wide };
            if !wide && buf as usize > u32::MAX as usize {
                return Err(
                    "the buffer in the Manager lies above 4 GB: a 32-bit Manager cannot address it"
                        .into(),
                );
            }
            Ok(r)
        }
    }

    fn put(&self, bytes: &[u8]) -> bool {
        let mut n = 0usize;
        unsafe {
            WriteProcessMemory(
                self.process,
                self.buf,
                bytes.as_ptr().cast(),
                bytes.len(),
                &mut n,
            ) != 0
        }
    }

    fn text(&self) -> String {
        let mut b = vec![0u16; CCH];
        let mut n = 0usize;
        unsafe {
            ReadProcessMemory(
                self.process,
                (self.buf as usize + TEXT_AT) as *const _,
                b.as_mut_ptr().cast(),
                CCH * 2,
                &mut n,
            )
        };
        from_wide(&b)
    }

    fn text_addr(&self) -> u64 {
        (self.buf as usize + TEXT_AT) as u64
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        unsafe {
            VirtualFreeEx(self.process, self.buf, 0, MEM_RELEASE);
            CloseHandle(self.process);
        }
    }
}

/// A message with a timeout: a hung Manager does not hang the daemon.
fn send(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> Option<isize> {
    let mut result: usize = 0;
    let ok = unsafe {
        SendMessageTimeoutW(
            hwnd,
            msg,
            wparam,
            lparam,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            2000,
            &mut result,
        )
    };
    (ok != 0).then_some(result as isize)
}

fn read_tree(r: &Remote, tv: HWND) -> Vec<String> {
    let mask = |v: isize| {
        if r.wide {
            v as u64
        } else {
            u64::from(v as u32)
        }
    };
    let mut path = Vec::new();
    let mut item = send(tv, TVM_GETNEXTITEM, TVGN_CARET, 0).map_or(0, mask);
    while item != 0 && path.len() < 32 {
        if r.put(&layout::tvitem(r.wide, item, r.text_addr(), CCH as i32))
            && send(tv, TVM_GETITEMW, 0, r.buf as isize).is_some_and(|v| v != 0)
        {
            path.insert(0, r.text());
        }
        item = send(tv, TVM_GETNEXTITEM, TVGN_PARENT, item as isize).map_or(0, mask);
    }
    path
}

fn read_list(r: &Remote, lv: HWND) -> Vec<String> {
    let mut out = Vec::new();
    let mut i: isize = -1;
    while out.len() < 500 {
        i = match send(lv, LVM_GETNEXTITEM, i as usize, LVNI_SELECTED) {
            Some(n) if n as i32 >= 0 => n as i32 as isize,
            _ => break,
        };
        if r.put(&layout::lvitem(r.wide, i as i32, r.text_addr(), CCH as i32))
            && send(lv, LVM_GETITEMTEXTW, i as usize, r.buf as isize).is_some()
        {
            out.push(r.text());
        }
    }
    out
}

/// The tree's selected path and the list's selected items of a project window of the Manager:
/// its visible `SysTreeView32` and `SysListView32` (a hidden pair, `Generic1/2`, is skipped).
pub(crate) fn read_selection(mdi: HWND) -> Result<Selection, String> {
    let kids = descendants(mdi);
    let find = |class: &str| {
        kids.iter()
            .copied()
            .find(|&k| visible(k) && class_name(k) == class)
    };
    let (tv, lv) = (find("SysTreeView32"), find("SysListView32"));
    if tv.is_none() && lv.is_none() {
        return Err("no tree or list in the window".into());
    }
    let r = Remote::open(pid_of(mdi))?;
    Ok(Selection {
        tree: tv.map(|t| read_tree(&r, t)).unwrap_or_default(),
        list: lv.map(|l| read_list(&r, l)).unwrap_or_default(),
    })
}

// ---- after a write: the list's selection put back ----

const LVM_GETITEMCOUNT: u32 = 0x1004;
const LVM_SETITEMSTATE: u32 = 0x102B;

/// The texts of all items of a list.
fn list_texts(r: &Remote, lv: HWND) -> Vec<String> {
    let n = send(lv, LVM_GETITEMCOUNT, 0, 0)
        .unwrap_or(0)
        .clamp(0, 20_000) as i32;
    (0..n)
        .map(|i| {
            let ok = r.put(&layout::lvitem(r.wide, i, r.text_addr(), CCH as i32))
                && send(lv, LVM_GETITEMTEXTW, i as usize, r.buf as isize).is_some();
            if ok { r.text() } else { String::new() }
        })
        .collect()
}

fn visible_list(mdi: HWND) -> Option<HWND> {
    descendants(mdi)
        .into_iter()
        .find(|&k| visible(k) && class_name(k) == "SysListView32")
}

/// Selects the list items named `wanted` again (the first one focused too); how many.
pub(crate) fn select_again(mdi: HWND, wanted: &[String]) -> Option<usize> {
    let lv = visible_list(mdi)?;
    let r = Remote::open(pid_of(mdi)).ok()?;
    let texts = list_texts(&r, lv);
    if texts.is_empty() {
        return None; // the list is being rebuilt
    }
    let mut n = 0;
    for (i, _) in texts.iter().enumerate().filter(|(_, t)| wanted.contains(t)) {
        let mut item = layout::lvitem(r.wide, i as i32, 0, 0);
        let state: u32 = if n == 0 { 3 } else { 2 }; // LVIS_SELECTED, the first LVIS_FOCUSED too
        item[12..16].copy_from_slice(&state.to_le_bytes());
        item[16..20].copy_from_slice(&3u32.to_le_bytes());
        if r.put(&item) && send(lv, LVM_SETITEMSTATE, i, r.buf as isize).is_some_and(|v| v != 0) {
            n += 1;
        }
    }
    Some(n)
}
