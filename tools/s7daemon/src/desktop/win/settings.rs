use super::app::{com_setup, ini_path, load_config};
use super::foreground::follow_foreground;
use super::menus::refresh_saying;
use super::*;

// ---- 8 Settings: s7daemon.ini opened, read again ----

/// What 8 Settings shows: the settings the tray runs with.
pub(super) fn settings(reloaded: Option<String>) -> quick::Settings {
    let sclbench =
        with(|s| partner::sclbench_exe(&s.cfg.sclbench, Path::new(&exe_dir()), &|p| p.is_file()));
    with(|s| quick::Settings {
        ini: ini_path(),
        config: s.cfg.clone(),
        hotkey_problem: s.hotkey_problem.clone(),
        reloaded,
        sclbench,
    })
}

/// The file `open_settings` writes where there is none: every setting at its default, commented
/// out (README "Settings").
const INI_TEMPLATE: &str = "# s7daemon settings: key = value, a comment on a line of its own.\r\n\
# After a change: the hotkey, 8 Settings, 8 Reload s7daemon.ini (menu: at the next start).\r\n\
# hotkey = Alt+Q\r\n\
# diff = \"C:\\Program Files\\WinMerge\\WinMergeU.exe\" /u {left} {right}\r\n\
# git_program = \"C:\\Program Files\\TortoiseGit\\bin\\TortoiseGitProc.exe\" /command:log /path:{dir}\r\n\
# git =\r\n\
# texts = simatic\r\n\
# menu = window\r\n\
# ignore_time = true\r\n\
# ignore_label_names = true\r\n\
# ignore_comments = true\r\n\
# sclbench_gui =\r\n\
# sclbench =\r\n";

/// `s7daemon.ini` in Notepad; made from the template first where there is none.
pub(super) fn open_settings(hwnd: HWND) {
    let ini = ini_path();
    if !Path::new(&ini).exists()
        && let Err(e) = std::fs::write(&ini, INI_TEMPLATE)
    {
        log(&format!("{ini}: {e}"));
        balloon(hwnd, "s7daemon.ini", &format!("not made: {e}"), true);
        return;
    }
    open_text(&ini);
}

/// `s7daemon.ini` read again: the hotkey released and registered anew (when the Manager is in
/// front; else when it comes there), the programs and the way to STEP 7 taken from it. The menu's
/// kind is chosen at the start only.
pub(super) fn reload_settings(hwnd: HWND) {
    let cfg = load_config();
    let (hotkey, problem) = match Hotkey::parse(&cfg.hotkey) {
        Ok(h) => (Some(h), None),
        Err(e) => (None, Some(format!("not understood: {e}"))),
    };
    let text = cfg.hotkey.clone();
    let menu_changed = with(|s| s.cfg.menu != cfg.menu);
    if with(|s| s.hotkey_on) {
        unsafe { UnregisterHotKey(hwnd, HOTKEY_ID) };
    }
    let setup = com_setup(&cfg);
    log(&setup.describe());
    with(|s| {
        s.cfg = cfg;
        s.hotkey = hotkey;
        s.hotkey_on = false;
        s.hotkey_error_shown = false;
        s.hotkey_problem = problem.clone();
        s.setup = setup;
    });
    follow_foreground(None);
    let mut said = match &problem {
        Some(p) => format!("hotkey {text}: {p}"),
        None => format!("hotkey {text}, over SIMATIC Manager or TIA Portal"),
    };
    if menu_changed {
        said += "; the menu's kind changes at the next start";
    }
    log(&format!("s7daemon.ini read again: {said}"));
    // the quick window stays on its settings page and says it there; the Win32 menu is gone
    if is_showing() {
        refresh_saying("s7daemon.ini read again", Some(said));
    } else {
        balloon(hwnd, "s7daemon.ini read again", &said, problem.is_some());
    }
}

/// A text file in Notepad, whatever its extension is associated with.
pub(super) fn open_text(path: &str) {
    let d = wide(&format!("\"{path}\""));
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            w!("open"),
            w!("notepad.exe"),
            d.as_ptr(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
}

pub fn open_path(path: &str) {
    let d = wide(path);
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            w!("open"),
            d.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
}
