//! What the Manager and the STEP 7 editors show: the projects open, the selection, and the
//! checks before a write.

use super::{SYMBOL_EDITOR_EXE, com_setup, load_config};
use crate::desktop::front::MANAGER_EXE;
use crate::desktop::remote::{read_selection, select_again};
use crate::desktop::selection;
use crate::desktop::title::{
    ProjectRef, Step7, TitleParser, editor_blocks, editor_has_source, editor_source_in, projects,
};
use crate::desktop::tray::local_app_dir;
use crate::desktop::wnd::{class_name, descendants, pid_of, process_name, visible, window_text};
use crate::ops::Guard;
use crate::sync::sync_folder;
use std::collections::HashMap;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetParent, SMTO_ABORTIFHUNG, SMTO_BLOCK, SendMessageTimeoutW, WM_MDIGETACTIVE,
};
use windows_sys::core::BOOL;

/// A STEP 7 program other than the Manager (the LAD/STL/FBD editor `S7kafapx`, SCL, …).
fn is_step7_editor(name: &str) -> bool {
    name.starts_with("s7") && name != MANAGER_EXE
}

/// What the Manager and the STEP 7 editors show.
#[derive(Default)]
pub(super) struct Found {
    pub(super) managers: Vec<HWND>,
    pub(super) main_titles: Vec<String>,
    /// The Manager's MDI children: window and title.
    pub(super) children: Vec<(HWND, String)>,
    pub(super) active: Option<HWND>,
    /// Modal dialogs (`#32770`) of the Manager.
    pub(super) manager_dialogs: Vec<String>,
    /// Top-level and MDI child `(exe, title)` of the editors.
    pub(super) editor_titles: Vec<(String, String)>,
    /// Dialogs of the editors.
    pub(super) editor_dialogs: Vec<String>,
}

struct Top {
    windows: Vec<(HWND, String)>,
    names: HashMap<u32, Option<String>>,
}

unsafe extern "system" fn enum_top(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let top = unsafe { &mut *(lparam as *mut Top) };
    if visible(hwnd) {
        let pid = pid_of(hwnd);
        let name = top
            .names
            .entry(pid)
            .or_insert_with(|| process_name(pid))
            .clone();
        if let Some(n) = name.filter(|n| n.starts_with("s7")) {
            top.windows.push((hwnd, n));
        }
    }
    1
}

/// The MDI children of a frame, and the active one.
fn mdi_children(frame: HWND) -> (Vec<HWND>, Option<HWND>) {
    let mut kids = Vec::new();
    let mut active = None;
    for c in descendants(frame) {
        let parent = unsafe { GetParent(c) };
        if !parent.is_null() && class_name(parent).eq_ignore_ascii_case("MDIClient") {
            kids.push(c);
            if active.is_none() {
                // with a time limit: a Manager that does not answer (busy in a run's COM call)
                // must not stop the tray's thread; the titles are read without it
                let mut a: usize = 0;
                let ok = unsafe {
                    SendMessageTimeoutW(
                        parent,
                        WM_MDIGETACTIVE,
                        0,
                        0,
                        SMTO_ABORTIFHUNG | SMTO_BLOCK,
                        300,
                        &mut a,
                    )
                } != 0;
                active = (ok && a != 0).then_some(a as HWND);
            }
        }
    }
    (kids, active)
}

pub(super) fn scan() -> Found {
    let mut top = Top {
        windows: Vec::new(),
        names: HashMap::new(),
    };
    unsafe { EnumWindows(Some(enum_top), &mut top as *mut Top as LPARAM) };
    let mut f = Found::default();
    for (hwnd, name) in top.windows {
        let title = window_text(hwnd);
        let dialog = class_name(hwnd) == "#32770";
        if name == MANAGER_EXE {
            if dialog {
                f.manager_dialogs.push(title);
            } else if class_name(hwnd).eq_ignore_ascii_case("s7tgtopx") {
                f.managers.push(hwnd);
                f.main_titles.push(title);
                let (kids, active) = mdi_children(hwnd);
                f.children.extend(
                    kids.into_iter()
                        .map(|k| (k, window_text(k)))
                        .filter(|(_, t)| !t.is_empty()),
                );
                f.active = f.active.or(active);
            }
        } else if is_step7_editor(&name) {
            if dialog {
                f.editor_dialogs.push(format!("{name}: {title}"));
            }
            f.editor_titles.push((name.clone(), title));
            let (kids, _) = mdi_children(hwnd);
            f.editor_titles
                .extend(kids.into_iter().map(|k| (name.clone(), window_text(k))));
        }
    }
    f
}

/// The projects open in SIMATIC Manager, and which of them is in its active window.
pub(super) fn detect_in(found: &Found) -> (Vec<ProjectRef>, Option<usize>) {
    let parser = Step7;
    // a maximized child's title is in the main window's as well: the same folder, once
    let titles = found
        .children
        .iter()
        .map(|(_, t)| t.as_str())
        .chain(found.main_titles.iter().map(String::as_str));
    let list = projects(&parser, titles);
    let active = found
        .active
        .map(window_text)
        .and_then(|t| parser.parse(&t))
        .and_then(|a| list.iter().position(|p| p.key() == a.key()));
    (list, active)
}

/// `s7daemon --detect`: what the daemon sees. Written to `%LOCALAPPDATA%\s7daemon\detect.txt` and
/// to stdout.
pub fn detect_report() {
    let found = scan();
    let (list, active) = detect_in(&found);
    let mut text = format!(
        "{} SIMATIC Manager window(s) ({MANAGER_EXE})\n",
        found.managers.len()
    );
    for t in &found.main_titles {
        text += &format!("main  {t:?}\n");
    }
    for (_, t) in &found.children {
        text += &format!("mdi   {t:?}\n");
    }
    text += &format!("active {:?}\n", found.active.map(window_text));
    for t in &found.manager_dialogs {
        text += &format!("dialog {t:?} (the Manager is busy)\n");
    }
    for (exe, t) in &found.editor_titles {
        let blocks = editor_blocks(t);
        let is_scl = exe == "s7sclapx.exe";
        if let Some(src) = editor_source_in(t, is_scl) {
            text += &format!("editor {t:?} source {src:?} blocks {blocks:?}\n");
        } else {
            text += &format!("editor {t:?} blocks {blocks:?}\n");
        }
    }
    for t in &found.editor_dialogs {
        text += &format!("editor dialog {t:?}\n");
    }
    for (i, p) in list.iter().enumerate() {
        let mark = if Some(i) == active { "*" } else { " " };
        text += &format!(
            "{mark}project {:?} path {:?} online {} sync {:?}\n",
            p.name,
            p.path,
            p.online,
            sync_folder(p)
        );
    }
    if let Some(a) = found.active {
        match read_selection(a) {
            Ok(sel) => {
                text += &format!("tree  {}\nlist  {:?}\n", sel.tree.join(" / "), sel.list);
                text += &format!("selected {}\n", selection::context(&sel).describe());
            }
            Err(e) => text += &format!("selection not read: {e}\n"),
        }
    }
    text += &format!("step7 {}\n", com_setup(&load_config()).describe());
    let dir = local_app_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(format!("{dir}\\detect.txt"), &text);
    use std::io::Write as _;
    let _ = std::io::stdout().write_all(text.as_bytes());
}

/// The selected list items of the Manager's active project window.
pub fn remember_selection() -> Vec<String> {
    scan()
        .active
        .and_then(|a| read_selection(a).ok())
        .map(|s| s.list)
        .unwrap_or_default()
}

/// After a write: for up to 4 s, the active window's list watched: when the Manager's refresh
/// cleared the selection remembered before, it is selected again. F5 updates the active project
/// window only.
pub fn after_write(_project: &ProjectRef, before: &[String]) -> String {
    let f = scan();
    if f.managers.is_empty() {
        return "no SIMATIC Manager window".into();
    }
    let mut note = Vec::new();
    let Some(a) = f.active else {
        return note.join("; ");
    };
    if !before.is_empty() {
        let mut outcome = format!("selection kept ({})", before.len());
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(200));
            let now = read_selection(a).map(|s| s.list).unwrap_or_default();
            if now == before {
                continue;
            }
            // cleared (or changed) by the refresh: put back
            std::thread::sleep(std::time::Duration::from_millis(300));
            outcome = match select_again(a, before) {
                Some(n) => format!(
                    "selection cleared by the Manager's refresh, put back {n}/{}",
                    before.len()
                ),
                None => {
                    "selection cleared by the Manager's refresh, not put back (list empty)".into()
                }
            };
            break;
        }
        note.push(outcome);
    }
    note.join("; ")
}

// ---- before a write: the Manager not busy, the block in no editor ----

/// Checks the windows anew for each block.
pub struct WinGuard;

impl Guard for WinGuard {
    fn check(&self, block: &str) -> Result<(), String> {
        let f = scan();
        if let Some(d) = f.manager_dialogs.first() {
            return Err(format!("SIMATIC Manager is busy: its dialog {d:?} is open"));
        }
        if let Some(d) = f.editor_dialogs.first() {
            return Err(format!(
                "a STEP 7 editor shows a dialog ({d}): close it first"
            ));
        }
        if !block.is_empty()
            && let Some((_, t)) = f
                .editor_titles
                .iter()
                .find(|(_, t)| editor_blocks(t).iter().any(|b| b == block))
        {
            return Err(format!(
                "{block} is open in an editor ({t:?}): close it there first (a write would fail and open an error window)"
            ));
        }
        Ok(())
    }

    fn check_source(&self, name: &str, defined_blocks: &[String]) -> Result<(), String> {
        let f = scan();
        if let Some(d) = f.manager_dialogs.first() {
            return Err(format!("SIMATIC Manager is busy: its dialog {d:?} is open"));
        }
        if let Some(d) = f.editor_dialogs.first() {
            return Err(format!(
                "a STEP 7 editor shows a dialog ({d}): close it first"
            ));
        }
        if let Some((_, t)) = f
            .editor_titles
            .iter()
            .find(|(_, t)| editor_has_source(t, name))
        {
            return Err(format!(
                "source {name} is open in an editor ({t:?}): close it there first"
            ));
        }
        for block in defined_blocks {
            if let Some((_, t)) = f
                .editor_titles
                .iter()
                .find(|(_, t)| editor_blocks(t).iter().any(|b| b == block))
            {
                return Err(format!(
                    "{block} (from source {name}) is open in an editor ({t:?}): close it there first"
                ));
            }
        }
        Ok(())
    }

    fn check_symbols(&self) -> Result<(), String> {
        let f = scan();
        if let Some(d) = f.manager_dialogs.first() {
            return Err(format!("SIMATIC Manager is busy: its dialog {d:?} is open"));
        }
        if let Some(d) = f.editor_dialogs.first() {
            return Err(format!(
                "a STEP 7 editor shows a dialog ({d}): close it first"
            ));
        }
        // the title does not tell the program reliably: any open Symbol Editor refuses
        if let Some((_, t)) = f
            .editor_titles
            .iter()
            .find(|(exe, _)| exe == SYMBOL_EDITOR_EXE)
        {
            return Err(format!(
                "the Symbol Editor is open ({t:?}): close it first, the table it shows is not imported into"
            ));
        }
        Ok(())
    }
}
