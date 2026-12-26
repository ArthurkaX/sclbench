//! Windows: a file in its own program by the shell, on a thread of its own.
//!
//! The shell is asked from a new single-threaded COM apartment, as
//! `ShellExecuteEx` wants it (its verbs may be shell extensions), and never
//! from the window's thread: it pumps that thread's messages while it works.
//! When no program opens the file, Windows asks which should (`SHOpenWithDialog`,
//! the association left as it is), and when that cannot be shown either, the
//! file is shown selected in its folder.

use super::{Opened, no_program};
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt as _;
use std::path::Path;

#[repr(C)]
struct ShellExecuteInfoW {
    size: u32,
    mask: u32,
    window: *mut c_void,
    verb: *const u16,
    file: *const u16,
    parameters: *const u16,
    directory: *const u16,
    show: i32,
    inst_app: isize,
    id_list: *mut c_void,
    class: *const u16,
    class_key: *mut c_void,
    hot_key: u32,
    icon_or_monitor: *mut c_void,
    process: *mut c_void,
}

// SHELLEXECUTEINFOW is 112 bytes on x64 (shellapi.h); a field out of place
// would hand the shell garbage
#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<ShellExecuteInfoW>() == 112);

#[repr(C)]
struct OpenAsInfo {
    file: *const u16,
    class: *const u16,
    flags: u32,
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteExW(info: *mut ShellExecuteInfoW) -> i32;
    fn SHOpenWithDialog(window: *mut c_void, info: *const OpenAsInfo) -> i32;
    fn ILCreateFromPathW(path: *const u16) -> *mut c_void;
    fn ILFree(list: *mut c_void);
    fn SHOpenFolderAndSelectItems(
        folder: *const c_void,
        count: u32,
        items: *const *const c_void,
        flags: u32,
    ) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, model: u32) -> i32;
    fn CoUninitialize();
}

const COINIT_APARTMENTTHREADED: u32 = 0x2;
const COINIT_DISABLE_OLE1DDE: u32 = 0x4;
/// Return when the program is started, not before: the thread ends after it.
const SEE_MASK_NOASYNC: u32 = 0x100;
/// No message box of the shell's own: a missing program is answered here.
const SEE_MASK_FLAG_NO_UI: u32 = 0x400;
const SW_SHOWNORMAL: i32 = 1;
/// Open the program chosen, without the "always use" choice (no association changes).
const OAIF_EXEC: u32 = 0x4;
/// `HRESULT_FROM_WIN32(ERROR_CANCELLED)`: the user closed the dialog.
const CANCELLED: i32 = 0x8007_04C7_u32 as i32;

/// Opens the file on a thread of its own and waits for it.
pub(super) fn open_file(path: &Path) -> Result<Opened, String> {
    let owned = path.to_owned();
    std::thread::Builder::new()
        .name("open-file".into())
        .spawn(move || in_apartment(|| open_here(&owned)))
        .map_err(|e| format!("cannot open {}: {e}", path.display()))?
        .join()
        .map_err(|_| format!("cannot open {}: the shell failed", path.display()))?
}

fn in_apartment<T>(run: impl FnOnce() -> T) -> T {
    // SAFETY: a thread of our own, initialised once and uninitialised by the
    // same thread only when it succeeded (S_OK or S_FALSE)
    let joined = unsafe {
        CoInitializeEx(
            std::ptr::null_mut(),
            COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE,
        )
    } >= 0;
    let out = run();
    if joined {
        // SAFETY: pairs the successful CoInitializeEx above
        unsafe { CoUninitialize() };
    }
    out
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn open_here(path: &Path) -> Result<Opened, String> {
    if !path.exists() {
        return Err(format!("{}: no such file", path.display()));
    }
    let file = wide(path);
    match execute(&file) {
        Ok(()) => Ok(Opened::Itself),
        Err((error, inst_app)) if no_program(error, inst_app) => ask_which(path, &file),
        Err((error, _)) => Err(format!(
            "cannot open {}: {}",
            path.display(),
            std::io::Error::from_raw_os_error(error)
        )),
    }
}

/// The file's default verb; the error (`GetLastError`) and the shell's own
/// code (`hInstApp`) when it fails.
fn execute(file: &[u16]) -> Result<(), (i32, isize)> {
    let mut info = ShellExecuteInfoW {
        size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
        mask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        window: std::ptr::null_mut(),
        verb: std::ptr::null(),
        file: file.as_ptr(),
        parameters: std::ptr::null(),
        directory: std::ptr::null(),
        show: SW_SHOWNORMAL,
        inst_app: 0,
        id_list: std::ptr::null_mut(),
        class: std::ptr::null(),
        class_key: std::ptr::null_mut(),
        hot_key: 0,
        icon_or_monitor: std::ptr::null_mut(),
        process: std::ptr::null_mut(),
    };
    // SAFETY: `info` is a SHELLEXECUTEINFOW of the right size whose strings
    // are NUL-terminated UTF-16 living past the call; null ones mean the
    // default verb, no parameters, the file's folder
    if unsafe { ShellExecuteExW(&mut info) } != 0 {
        return Ok(());
    }
    let error = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
    Err((error, info.inst_app))
}

/// No program opens the file: Windows asks which should, else the file is
/// shown in its folder.
fn ask_which(path: &Path, file: &[u16]) -> Result<Opened, String> {
    let info = OpenAsInfo {
        file: file.as_ptr(),
        class: std::ptr::null(),
        flags: OAIF_EXEC,
    };
    // SAFETY: `info` points at a NUL-terminated path living past the call
    match unsafe { SHOpenWithDialog(std::ptr::null_mut(), &info) } {
        0 => Ok(Opened::AskedWhichProgram { chosen: true }),
        CANCELLED => Ok(Opened::AskedWhichProgram { chosen: false }),
        _ => select_in_folder(path, file),
    }
}

fn select_in_folder(path: &Path, file: &[u16]) -> Result<Opened, String> {
    // SAFETY: a NUL-terminated path; the list made is freed below
    let item = unsafe { ILCreateFromPathW(file.as_ptr()) };
    if item.is_null() {
        return Err(format!("cannot show {} in its folder", path.display()));
    }
    // SAFETY: `item` is the absolute item list of one file, which this call
    // reads as "open its folder with it selected" when no other is given
    let result = unsafe { SHOpenFolderAndSelectItems(item, 0, std::ptr::null(), 0) };
    // SAFETY: made by ILCreateFromPathW above and used no more
    unsafe { ILFree(item) };
    match result >= 0 {
        true => Ok(Opened::InFolder),
        false => Err(format!(
            "cannot show {} in its folder (0x{result:08x})",
            path.display()
        )),
    }
}
