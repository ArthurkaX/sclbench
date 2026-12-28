use super::foreground::seen;
use super::menus::tray_lines;
use super::*;

/// The menu a show would assemble for `which`: the lines `menu` answers and a click runs.
pub(super) struct Scene {
    pub(super) lines: Vec<MenuLine>,
    pub(super) infos: Vec<ProjectInfo>,
    pub(super) busy: Busy,
}

fn manager_in_front() -> bool {
    let hwnd = unsafe { GetForegroundWindow() };
    !hwnd.is_null() && Front::of(&seen(hwnd, None)) == Front::Manager
}

/// The menu lines for `which`; `Front` picks the Manager's menu while the Manager is in front,
/// the tray's otherwise.
pub(super) fn scene(which: MenuFor) -> Scene {
    let which = match which {
        MenuFor::Front if manager_in_front() => MenuFor::Manager,
        MenuFor::Front => MenuFor::Tray,
        other => other,
    };
    match which {
        MenuFor::Manager | MenuFor::Front => {
            let m = gather(false);
            let items = menu::build(&m.infos, m.active, &m.busy, m.manager_open);
            Scene {
                lines: menu::wire(&items),
                infos: m.infos,
                busy: m.busy,
            }
        }
        MenuFor::Tray => Scene {
            lines: menu::wire(&tray_lines()),
            infos: Vec::new(),
            busy: Busy::default(),
        },
    }
}

/// A sync folder's state read in the background, back to the tray thread.
pub(super) struct Read {
    pub(super) dir: PathBuf,
    /// Its mark taken before the read.
    pub(super) mark: u64,
    pub(super) state: SyncState,
    pub(super) ms: f64,
}

/// Reads `dir`'s state on a thread of its own (`WM_STATE` when read); not while one read of it
/// goes on, nor while a run writes into it (its end reads it).
fn read_later(dir: &Path, mark: u64, git: &str) {
    let ok = with(|s| s.run_dir.as_deref() != Some(dir) && s.states.begin(dir));
    if !ok {
        return;
    }
    let hwnd = with(|s| s.hwnd) as usize;
    let dir = dir.to_path_buf();
    let git = git.to_string();
    std::thread::spawn(move || {
        let t = Instant::now();
        let state = sync_state::read(&dir, &git);
        let ms = since_ms(t);
        let read = Box::into_raw(Box::new(Read {
            dir,
            mark,
            state,
            ms,
        }));
        if unsafe { PostMessageW(hwnd as HWND, WM_STATE, 0, read as LPARAM) } == 0 {
            drop(unsafe { Box::from_raw(read) });
        }
    });
}

fn prepare_inputs<'a>(
    list: &'a [ProjectRef],
    git: &str,
    wait: bool,
) -> Vec<crate::desktop::info::ProjectInput<'a, SyncState>> {
    list.iter()
        .map(|p| {
            let folder = sync_folder(p).map(|sync| {
                let dir = Path::new(&sync);
                let t = Instant::now();
                let mark = sync_state::mark(dir);
                let mark_ms = since_ms(t);
                let (state, fresh) = with(|s| s.states.lookup(dir, mark));
                if !wait && fresh != Freshness::Current {
                    read_later(dir, mark, git);
                }
                let sclb = linked_sclb(dir);
                crate::desktop::info::CachedFolder {
                    sync,
                    mark,
                    mark_ms,
                    state,
                    fresh,
                    sclb,
                }
            });
            crate::desktop::info::ProjectInput { project: p, folder }
        })
        .collect()
}

/// What a menu shows: the open projects, the active one, what greys commands out; and the
/// Manager's main window.
pub(super) struct Model {
    pub(super) infos: Vec<ProjectInfo>,
    pub(super) active: Option<usize>,
    pub(super) busy: Busy,
    pub(super) manager: Option<HWND>,
    pub(super) live: Option<Live>,
    /// Where its time went, for the log.
    pub(super) parts: String,
    /// A SIMATIC Manager runs (with a project or without).
    pub(super) manager_open: bool,
    /// No run, and neither the Manager nor an editor shows a dialog or a window.
    pub(super) quiet: bool,
}

pub(super) fn gather(wait: bool) -> Model {
    let t = Instant::now();
    let found = scan();
    let (list, active) = detect_in(&found);
    let windows_ms = since_ms(t);
    let t = Instant::now();
    let git = with(|s| s.cfg.git.clone());
    let context = found.active.and_then(|a| match read_selection(a) {
        Ok(sel) => Some(selection::context(&sel)),
        Err(e) => {
            log(&format!("selection not read: {e}"));
            None
        }
    });
    let selection_ms = since_ms(t);
    let t = Instant::now();
    let inputs = prepare_inputs(&list, &git, wait);
    let view_of = |s: &SyncState| crate::desktop::info::FolderView {
        status: s.status.clone(),
        branch: s.branch.clone(),
        changed: s.changed,
        synced: s.synced,
        sclbench: s.sclbench.clone(),
    };
    let ops = crate::desktop::info::InfoOps {
        read_state: &sync_state::read,
        view_of: &view_of,
        read_build: &crate::ops::linked_build,
        read_upload: &crate::sync::linked_upload,
    };
    let gathered = crate::desktop::info::gather_infos(inputs, active, context, &git, wait, &ops);
    if !gathered.to_store.is_empty() {
        with(|s| {
            for (dir, mark, state) in gathered.to_store {
                s.states.store(&dir, mark, state);
            }
        });
    }
    let (infos, notes) = (gathered.infos, gathered.notes);
    let folders_ms = since_ms(t);
    let live = with(|s| s.run.clone());
    let manager = found.managers.first().copied();
    // Windows' own test: no message taken for 5 s. The window then opens without it as owner (an
    // owner that does not answer can hold the show) and says so.
    let silent = manager.is_some_and(|m| unsafe { IsHungAppWindow(m) } != 0);
    let gui_missing = with(|s| {
        partner::gui_exe(&s.cfg.sclbench_gui, Path::new(&exe_dir()), &|p| p.is_file()).err()
    });
    let busy = Busy {
        running: live.as_ref().map(|r| r.what.clone()),
        running_id: live.as_ref().and_then(|r| r.run.clone()),
        running_s: live.as_ref().map_or(0, Live::seconds),
        manager: !found.manager_dialogs.is_empty(),
        silent,
        stage: live.as_ref().and_then(|r| r.meter.stage()),
        item: live.as_ref().and_then(|r| r.meter.reading().item),
        gui_missing,
        result: with(|s| s.last_result.clone()),
    };
    let quiet =
        live.is_none() && found.manager_dialogs.is_empty() && found.editor_titles.is_empty();
    Model {
        infos,
        active,
        busy,
        manager: manager.filter(|_| !silent),
        live,
        manager_open: !found.managers.is_empty(),
        quiet,
        parts: format!(
            "windows {windows_ms:.0} ms, selection {selection_ms:.0} ms, folders {folders_ms:.0} ms ({})",
            notes.join("; ")
        ),
    }
}

/// The states of the open projects' sync folders read in the background where they changed, so
/// that the next show finds them current: when the Manager comes to the front and after a run.
pub(super) fn prefetch() {
    let (list, _) = detect_in(&scan());
    let git = with(|s| s.cfg.git.clone());
    for dir in list.iter().filter_map(sync_folder) {
        let dir = Path::new(&dir);
        let mark = sync_state::mark(dir);
        if with(|s| s.states.lookup(dir, mark).1) != Freshness::Current {
            read_later(dir, mark, &git);
        }
    }
}
