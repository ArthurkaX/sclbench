use super::model::{Model, gather};
use super::run::start;
use super::settings::{open_settings, open_text, reload_settings, settings};
use super::*;

fn build_menu(items: &[Item]) -> HMENU {
    let menu = unsafe { CreatePopupMenu() };
    append_menu(menu, &menu::wire(items));
    menu
}

fn append_menu(menu: HMENU, lines: &[MenuLine]) {
    use sclbench_link::MenuKind;
    unsafe {
        for line in lines {
            match line.kind {
                MenuKind::Note => {
                    let t = wide(&line.text.replace('&', "&&"));
                    AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, t.as_ptr());
                }
                MenuKind::Separator => {
                    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                }
                MenuKind::Entry => {
                    let t = wide(&menu::classic_text(line));
                    let flags = if line.enabled.unwrap_or(false) {
                        MF_STRING
                    } else {
                        MF_STRING | MF_GRAYED
                    };
                    AppendMenuW(menu, flags, line.id.unwrap_or(0) as usize, t.as_ptr());
                }
                MenuKind::Submenu => {
                    let t = wide(&line.text);
                    let child = CreatePopupMenu();
                    append_menu(child, &line.submenu);
                    AppendMenuW(menu, MF_POPUP, child as usize, t.as_ptr());
                }
            }
        }
    }
}

/// The tray icon's menu lines, from the same builder `tray_menu` shows.
pub(super) fn tray_lines() -> Vec<Item> {
    let has_project = !detect_in(&scan()).0.is_empty();
    let (what, hotkey) = with(|s| {
        (
            if s.popup.is_some() { "window" } else { "menu" },
            s.hotkey.is_some().then(|| s.cfg.hotkey.clone()),
        )
    });
    menu::tray(has_project.then_some((what, hotkey.as_deref())))
}

pub(super) fn show(hwnd: HWND, asked: Instant, hotkey: bool) {
    // a failure of a project stays for its next show until the next run or Esc; a success is
    // shown once, as before
    with(|s| {
        if s.last_result
            .as_ref()
            .is_some_and(|r| r.ok || r.project.is_none())
        {
            s.last_result = None;
        }
    });
    let has_popup = with(|s| s.popup.is_some());
    let m = gather(!has_popup);
    let built_ms = since_ms(asked);
    log(&format!(
        "menu: {} project(s), active {:?}; model built in {built_ms:.1} ms: {}",
        m.infos.len(),
        m.active,
        m.parts
    ));
    if !has_popup {
        show_menu(hwnd, m, asked);
        return;
    }
    hand_over(m, asked, built_ms, hotkey, false, None);
}

/// The model again for the quick window showing: a run it followed ended, a sync folder's state
/// was read (`read`).
pub(super) fn refresh(read: bool) {
    refresh_saying(if read { "a state read" } else { "asked" }, None);
}

/// The model again for the quick window showing, and why; `reloaded`: what 8 Reload said, for
/// the settings page it stays on.
pub(super) fn refresh_saying(why: &str, reloaded: Option<String>) {
    let asked = Instant::now();
    let m = gather(false);
    let built_ms = since_ms(asked);
    log(&format!(
        "window: model again ({why}) in {built_ms:.1} ms: {}",
        m.parts
    ));
    hand_over(m, asked, built_ms, false, true, reloaded);
}

/// The model to the quick window: to show, or (`refresh`) to fill in place if it shows.
fn hand_over(
    m: Model,
    asked: Instant,
    built_ms: f64,
    hotkey: bool,
    refresh: bool,
    reloaded: Option<String>,
) {
    let (pages, first) = quick::pages(&m.infos, m.active, &m.busy, m.manager_open);
    let shown = Shown {
        pages,
        first,
        manager: m.manager.map(|h| h as isize),
        received: asked,
        built_ms,
        hotkey,
        live: m.live,
        refresh,
        settings: settings(reloaded),
    };
    // the hook outside the state's borrow: it may log, the popup's thread may post back at once
    let popup = with(|s| {
        s.shown = m.infos;
        s.popup.take()
    });
    if let Some(p) = popup {
        p(shown);
        with(|s| s.popup = Some(p));
    }
    // the model holds every state stored before it was built
    sent();
}

fn show_menu(hwnd: HWND, m: Model, asked: Instant) {
    let Model {
        infos,
        active,
        busy,
        manager,
        manager_open,
        ..
    } = m;
    let menu = build_menu(&menu::build(&infos, active, &busy, manager_open));
    with(|s| s.menu_asked = Some(asked));
    let chosen = unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        let key_ms = message_age_ms();
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        // the menu took the foreground for the tray's hidden window: closed without a command, it
        // would stay there, the Manager inactive and the hotkey off until a click on the Manager
        if id == 0
            && let Some(m) = manager
        {
            SetForegroundWindow(m);
        }
        log(&format!(
            "menu: closed {:.1} ms after the hotkey, command {id}; the key that closed it was handled {key_ms} ms after it was posted",
            since_ms(asked)
        ));
        id as u32
    };
    with(|s| s.menu_asked = None);
    run_command(hwnd, chosen, &infos);
}

/// The tray icon's right click: Open window (when a project is open), Open log, Open
/// s7daemon.ini, Exit, whatever the Manager does: without a Manager the left click has nothing
/// to run, and s7daemon must still end. The foreground taken before the menu (or it does not
/// close on a click outside) and the empty message after it, as `TrackPopupMenu`'s remarks say;
/// closed without a command, the foreground goes back where it was.
pub(super) fn tray_menu(hwnd: HWND, at: POINT) {
    let has_project = !detect_in(&scan()).0.is_empty();
    let items = tray_lines();
    let menu = build_menu(&items);
    let chosen = unsafe {
        let before = GetForegroundWindow();
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            at.x,
            at.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        if id == 0 && !before.is_null() {
            SetForegroundWindow(before);
        }
        id as u32
    };
    log(&format!(
        "tray menu: project {has_project}, command {chosen}"
    ));
    run_command(hwnd, chosen, &[]);
}

/// A command of either menu, by its id: the same path as a click; an error goes to the log and
/// a balloon.
pub(super) fn run_command(hwnd: HWND, chosen: u32, infos: &[ProjectInfo]) {
    run_command_with(hwnd, chosen, infos, None);
}

pub(super) fn run_command_with(
    hwnd: HWND,
    chosen: u32,
    infos: &[ProjectInfo],
    message: Option<String>,
) {
    if let Err(e) = execute_command_in(hwnd, chosen, infos, message) {
        let what = command_label(chosen, infos);
        log(&format!("{what}: {e}"));
        balloon(hwnd, &what, &e, true);
        if matches!(Command::from_id(chosen), Some(Command::Run(..))) {
            let project = match Command::from_id(chosen) {
                Some(Command::Run(i, _)) => infos.get(i).map(|info| info.project.key()),
                _ => None,
            };
            with(|s| {
                s.last_result = Some(RunResult {
                    what: what.clone(),
                    ok: false,
                    text: e.clone(),
                    project,
                    open: None,
                })
            });
        }
        if changed() {
            refresh(false);
        }
    }
}

fn command_label(chosen: u32, infos: &[ProjectInfo]) -> String {
    match Command::from_id(chosen) {
        Some(Command::Run(i, action)) => infos.get(i).map_or_else(
            || action.title().to_string(),
            |info| format!("{} of {}", action.title(), info.project.name),
        ),
        Some(command) => command.title().into(),
        None => format!("command {chosen}"),
    }
}

/// Runs a command of the menu; `Ok(Some(run))` when it started a run (its name), `Ok(None)`
/// when it only did something at once.
pub(super) fn execute_command(
    hwnd: HWND,
    chosen: u32,
    infos: &[ProjectInfo],
) -> Result<Option<String>, String> {
    execute_command_in(hwnd, chosen, infos, None)
}

fn execute_command_in(
    hwnd: HWND,
    chosen: u32,
    infos: &[ProjectInfo],
    message: Option<String>,
) -> Result<Option<String>, String> {
    match Command::from_id(chosen) {
        None => Err(format!("unknown command {chosen}")),
        Some(Command::Quit) => {
            unsafe { DestroyWindow(hwnd) };
            Ok(None)
        }
        Some(Command::OpenSettings) => {
            open_settings(hwnd);
            Ok(None)
        }
        Some(Command::OpenWindow) => {
            show(hwnd, Instant::now(), false);
            Ok(None)
        }
        Some(Command::OpenLog) => {
            open_text(&format!("{}\\daemon.log", local_app_dir()));
            Ok(None)
        }
        Some(Command::ReloadSettings) => {
            reload_settings(hwnd);
            Ok(None)
        }
        Some(Command::Run(i, action)) => {
            let info = infos
                .get(i)
                .ok_or_else(|| format!("no project {i} in the menu"))?;
            if action == Action::Compare {
                super::online::start_compare_window(hwnd, info, true)
            } else {
                start(hwnd, action, info, message.as_deref())
            }
        }
        Some(Command::Branch(i)) => {
            let _ = infos
                .get(i)
                .ok_or_else(|| format!("no project {i} in the menu"))?;
            Err(menu::quick_only(Command::Branch(i))
                .unwrap_or_default()
                .into())
        }
        Some(Command::Evidence(i)) => {
            let _ = infos
                .get(i)
                .ok_or_else(|| format!("no project {i} in the menu"))?;
            Err(menu::quick_only(Command::Evidence(i))
                .unwrap_or_default()
                .into())
        }
        Some(Command::CreateSclb(i)) => {
            let _ = infos
                .get(i)
                .ok_or_else(|| format!("no project {i} in the menu"))?;
            Err(menu::quick_only(Command::CreateSclb(i))
                .unwrap_or_default()
                .into())
        }
        Some(Command::CompareUpload(i)) => {
            let info = infos
                .get(i)
                .ok_or_else(|| format!("no project {i} in the menu"))?;
            match message {
                Some(text) => {
                    let choice = crate::s7p_read::upload::UploadChoice::decode(&text)?;
                    super::online::start_upload_choice(hwnd, info, choice, true)
                }
                None => super::online::start_upload(hwnd, info),
            }
        }
    }
}
