//! STEP 7's editors around a compile: the error pane of the window holding the source compiled,
//! that window closed after it is read, the editor a compile started closed when nothing of the
//! user's is open in it; the Notepad a symbol import opens; the `stop_editors` step of
//! `ops::import_build`.
//! A port of `helper/s7write.c`; the VM findings it cites are in that file's comments.

use super::com::{from_wide, wide};
use super::project::Log;
use super::win::{
    self, alive, children, class, descendants, exe_names, is_child, owned, pid, post_close, send,
    style, title, top_windows, visible, wait_until, window_text,
};
use s7com::protocol::Editor;
use s7com::rules::EditorProcess;
use s7com::rules::{PaneControl, pane_control, pane_text, printable, title_holds};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ffi::c_void;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar};
use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAllocEx, VirtualFreeEx,
};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteTreeW};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_TERMINATE, PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE,
    TerminateProcess,
};
use windows_sys::Win32::UI::Controls::{
    HDM_GETITEMCOUNT, LVITEMW, LVM_GETHEADER, LVM_GETITEMCOUNT, LVM_GETITEMTEXTW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    LB_ERR, LB_GETCOUNT, LB_GETITEMDATA, LB_GETTEXT, LB_GETTEXTLEN, LBS_HASSTRINGS,
    LBS_OWNERDRAWFIXED, LBS_OWNERDRAWVARIABLE, WM_CLOSE,
};

/// Every process of `editor` running now, with the titles of its visible main windows.
pub fn processes(editor: Editor) -> Vec<(EditorProcess, Vec<String>)> {
    let mut map: BTreeMap<u32, Vec<String>> = win::pids_of(editor.exe())
        .into_iter()
        .map(|pid| (pid, Vec::new()))
        .collect();
    for frame in editor_tops(editor, true) {
        map.entry(pid(frame)).or_default().push(title(frame));
    }
    map.into_iter()
        .map(|(pid, windows)| {
            let process = EditorProcess {
                pid,
                windowed: !windows.is_empty(),
            };
            (process, windows)
        })
        .collect()
}

fn describe_processes(editor: Editor, states: &[(EditorProcess, Vec<String>)]) -> String {
    if states.is_empty() {
        return format!("{}: no process", editor.exe());
    }
    let items: Vec<String> = states
        .iter()
        .map(|(process, windows)| {
            if windows.is_empty() {
                format!("pid {} (no visible window)", process.pid)
            } else {
                format!(
                    "pid {} (window \"{}\")",
                    process.pid,
                    windows.join("\" / \"")
                )
            }
        })
        .collect();
    format!("{}: {}", editor.exe(), items.join(", "))
}

fn show_pids(editor: Editor, states: &[(EditorProcess, Vec<String>)], pids: &[u32]) -> String {
    let shown: Vec<(EditorProcess, Vec<String>)> = states
        .iter()
        .filter(|(process, _)| pids.contains(&process.pid))
        .cloned()
        .collect();
    if shown.is_empty() {
        format!("{}: pid(s) {pids:?}", editor.exe())
    } else {
        describe_processes(editor, &shown)
    }
}

/// Logs the editor's processes running now with the visible windows they have.
pub fn log_processes(
    editor: Editor,
    label: &str,
    states: &[(EditorProcess, Vec<String>)],
    log: &Log,
) {
    log.say(&format!("{label}: {}", describe_processes(editor, states)));
}

/// Records the editor processes a compile started (not in `before`) or saw windowless, and
/// forgets gone ones.
pub fn track(
    before: &BTreeSet<u32>,
    tracked: &mut BTreeSet<u32>,
    states: &[(EditorProcess, Vec<String>)],
) {
    let alive: BTreeSet<u32> = win::processes().iter().map(|p| p.pid).collect();
    let running: Vec<EditorProcess> = states.iter().map(|(process, _)| *process).collect();
    s7com::rules::track_editor_pids(tracked, before, &running, &alive);
}

/// Waits up to `limit` for the `wanted` processes of `editor` to exit, taking messages; the
/// PIDs still running at the end.
fn await_gone(editor: Editor, wanted: &[u32], limit: Duration) -> Vec<u32> {
    let start = Instant::now();
    let mut alive = win::pids_of(editor.exe());
    while s7com::rules::editor_waiting(wanted, &alive, start.elapsed(), limit) {
        win::pump(Duration::from_millis(100));
        alive = win::pids_of(editor.exe());
    }
    wanted
        .iter()
        .copied()
        .filter(|p| alive.contains(p))
        .collect()
}

/// Waits up to `limit` for `wanted` editor processes to exit, with a log of what runs and what
/// is still there; never ends a process.
pub fn wait_gone(
    editor: Editor,
    wanted: &[u32],
    limit: Duration,
    reason: &str,
    log: &Log,
) -> Vec<u32> {
    if wanted.is_empty() {
        return Vec::new();
    }
    let start = Instant::now();
    let before = processes(editor);
    log.say(&format!(
        "waiting up to {} s {reason} for {}",
        limit.as_secs(),
        show_pids(editor, &before, wanted)
    ));
    let left = await_gone(editor, wanted, limit);
    let after = processes(editor);
    if left.is_empty() {
        log.say(&format!(
            "editor pid(s) {wanted:?} gone after {:.1} s ({reason})",
            start.elapsed().as_secs_f64()
        ));
    } else {
        log.say(&format!(
            "editor pid(s) still running after {} s ({reason}), going on: {}",
            limit.as_secs(),
            show_pids(editor, &after, &left)
        ));
    }
    left
}

/// The MDI window holding `source` and the editor's main window it is in.
struct Holding {
    child: HWND,
    frame: HWND,
}

fn mdi_clients(h: HWND) -> impl Iterator<Item = HWND> {
    descendants(h)
        .into_iter()
        .filter(|&c| class(c).eq_ignore_ascii_case("MDIClient"))
}

/// The top-level windows of the editor's processes (`main`: only its visible main windows).
fn editor_tops(editor: Editor, main: bool) -> Vec<HWND> {
    let names = exe_names();
    top_windows()
        .into_iter()
        .filter(|&h| {
            let is_editor = names
                .get(&pid(h))
                .is_some_and(|e| e.eq_ignore_ascii_case(editor.exe()));
            is_editor && (!main || (visible(h) && !owned(h)))
        })
        .collect()
}

fn holding(editor: Editor, source: &str) -> Option<Holding> {
    let mut found = None;
    for frame in editor_tops(editor, true) {
        for mdi in mdi_clients(frame) {
            let child = children(mdi)
                .into_iter()
                .filter(|&c| visible(c) && title_holds(&title(c), source))
                .last();
            if let Some(child) = child {
                found = Some(Holding { child, frame });
            }
        }
    }
    found
}

/// The visible MDI windows under a main window.
fn open_in(main: HWND) -> usize {
    mdi_clients(main)
        .map(|m| children(m).into_iter().filter(|&c| visible(c)).count())
        .sum()
}

/// After the errors are read: the source's window closed (by its handle), then the editor this
/// compile started when nothing else is open in it. The user's windows and an editor running
/// before stay. The text in the window is the one compiled: no save question.
pub fn close_leftover(editor: Editor, source: &str, before: &BTreeSet<u32>, log: &Log) {
    if let Some(Holding { child, .. }) = holding(editor, source) {
        send(child, WM_CLOSE, 0, 0, 5000);
        let closed = wait_until(Duration::from_secs(3), || !alive(child));
        let words = editor.words();
        if !closed {
            log.say(&format!(
                "{source} still open in the {words} after WM_CLOSE"
            ));
            return;
        }
        log.say(&format!(
            "closed {source} in the {words} (Compile() leaves it open)"
        ));
    }
    close_started(editor, before, log);
}

/// The editor's main windows of a process the compile started with nothing open in them: an
/// `.awl` that compiles opens no window of its source and leaves S7kafapx with its empty main
/// window, and the GUI then sees the project busy.
fn close_started(editor: Editor, before: &BTreeSet<u32>, log: &Log) {
    let words = editor.words();
    for frame in editor_tops(editor, true) {
        let p = pid(frame);
        if before.contains(&p) {
            continue;
        }
        let t = title(frame);
        let left = open_in(frame);
        if left > 0 {
            log.say(&format!(
                "{words} (pid {p}, \"{t}\") kept: {left} window(s) open in it"
            ));
            continue;
        }
        post_close(frame);
        let closed = wait_until(Duration::from_secs(5), || !alive(frame));
        log.say(&if closed {
            format!("{words} (pid {p}, \"{t}\") closed (Compile() started it)")
        } else {
            format!("{words} (pid {p}, \"{t}\") still open after WM_CLOSE")
        });
        if !await_gone(editor, &[p], Duration::from_secs(15)).is_empty() {
            log.say(&format!(
                "{words} (pid {p}) still running 15 s after {}",
                if closed {
                    "its window closed"
                } else {
                    "WM_CLOSE left its window open"
                }
            ));
        }
    }
}

/// The error pane of the main window that holds `source`, with the message boxes of its process.
/// The pane belongs to the main window, not to the source's MDI window: a pane read from another
/// window keeps an earlier source's errors. No window holds the source: nothing is read.
pub fn compile_pane(editor: Editor, source: &str, log: &Log) -> Result<String, String> {
    let Some(Holding { frame, .. }) = holding(editor, source) else {
        let why = format!("no {} window of {source}", editor.words());
        log.say(&format!("{why}: no compile output read"));
        return Err(why);
    };
    let frame_pid = pid(frame);
    let mut lines = Vec::new();
    let mut unread = Vec::new();
    for h in top_windows() {
        if !visible(h) {
            continue;
        }
        let dialog = class(h) == "#32770";
        if h != frame && (pid(h) != frame_pid || !dialog) {
            continue;
        }
        read_window(h, dialog, log, &mut lines, &mut unread);
    }
    let text = pane_text(&lines);
    if !text.is_empty() {
        return Ok(text);
    }
    let why = match unread.is_empty() {
        true => format!(
            "no compile pane text in the {} window of {source}",
            editor.words()
        ),
        false => format!(
            "no compile pane text readable in the {} window of {source}: {}",
            editor.words(),
            unread.join("; ")
        ),
    };
    log.say(&format!("{why}: no compile output read"));
    Err(why)
}

/// The panes under `h` (its MDI client's windows left out: they hold the sources' text).
fn read_window(
    h: HWND,
    dialog: bool,
    log: &Log,
    lines: &mut Vec<String>,
    unread: &mut Vec<String>,
) {
    let mdi = mdi_clients(h).next();
    let p = pid(h);
    for c in descendants(h) {
        if mdi.is_some_and(|m| c == m || is_child(m, c)) {
            continue;
        }
        let cls = class(c);
        match pane_control(&cls, dialog) {
            Some(PaneControl::Text) => match window_text(c, 262_144) {
                Some(t) => {
                    log.say(&format!(
                        "compile pane ({cls}): {} chars",
                        t.chars().count()
                    ));
                    lines.push(t);
                }
                None => unread.push(format!("{cls} text not readable")),
            },
            Some(PaneControl::ListBox) => read_listbox(c, p, &cls, log, lines, unread),
            Some(PaneControl::ListView) => read_listview(c, p, &cls, log, lines, unread),
            None => {}
        }
    }
}

/// A process handle closed when dropped.
struct Process(HANDLE);

impl Process {
    fn open(pid: u32, access: u32) -> Option<Process> {
        // SAFETY: a handle owned by the result
        let h = unsafe { OpenProcess(access, 0, pid) };
        (!h.is_null()).then_some(Process(h))
    }

    fn read(&self, addr: usize, buf: &mut [u8]) -> usize {
        let mut n = 0usize;
        // SAFETY: at most `buf.len()` bytes into `buf`
        let ok = unsafe {
            ReadProcessMemory(
                self.0,
                addr as *const c_void,
                buf.as_mut_ptr().cast(),
                buf.len(),
                &mut n,
            )
        };
        if ok != 0 { n } else { 0 }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: owned handle
        unsafe { CloseHandle(self.0) };
    }
}

/// ANSI text (the editors' code page) as a string.
pub fn ansi(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let mut w = vec![0u16; bytes.len() + 1];
    // SAFETY: lengths given; at most one unit per byte from an ANSI code page
    let n = unsafe {
        MultiByteToWideChar(
            CP_ACP,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            w.as_mut_ptr(),
            w.len() as i32,
        )
    };
    from_wide(&w[..n.max(0) as usize])
}

/// The ANSI string at `addr` of another process, up to its zero.
fn remote_ansi(proc: &Process, addr: usize) -> Option<String> {
    let mut want = 1023;
    while want >= 16 {
        let mut buf = vec![0u8; want];
        let n = proc.read(addr, &mut buf);
        if n > 0 {
            buf.truncate(n);
            let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            buf.truncate(end);
            return printable(&buf).then(|| ansi(&buf));
        }
        // a read crossing into an unmapped page fails as a whole: a shorter one may not
        want /= 2;
    }
    None
}

/// A list box. Owner-drawn without `LBS_HASSTRINGS` (both editors' error panes, VM vmtest3) it
/// keeps no text: its item data points to an object whose field at +4 points to the line as ANSI
/// text, read from the editor's memory (both are 32-bit processes).
fn read_listbox(
    h: HWND,
    p: u32,
    cls: &str,
    log: &Log,
    lines: &mut Vec<String>,
    unread: &mut Vec<String>,
) {
    let Some(count) = send(h, LB_GETCOUNT, 0, 0, 2000).filter(|&n| n > 0) else {
        unread.push(format!("listbox ({cls}) item count not readable"));
        return;
    };
    let count = count.min(2000);
    let st = style(h);
    log.say(&format!(
        "compile pane ({cls}, style 0x{st:08x}): {count} items"
    ));
    let owner_drawn = st & (LBS_OWNERDRAWFIXED | LBS_OWNERDRAWVARIABLE) as u32 != 0;
    if owner_drawn && st & LBS_HASSTRINGS as u32 == 0 {
        let Some(proc) = Process::open(p, PROCESS_VM_READ) else {
            log.say(&format!(
                "compile pane ({cls}, owner-drawn): process not readable"
            ));
            unread.push(format!("listbox ({cls}) owner-drawn process not readable"));
            return;
        };
        let mut got = 0;
        for i in 0..count {
            let Some(data) = send(h, LB_GETITEMDATA, i, 0, 2000) else {
                continue;
            };
            if data == 0 || data == LB_ERR as usize {
                continue;
            }
            let mut ptr = [0u8; 4];
            if proc.read(data + 4, &mut ptr) != 4 {
                continue;
            }
            let text_at = u32::from_le_bytes(ptr) as usize;
            if let Some(line) = (text_at != 0)
                .then(|| remote_ansi(&proc, text_at))
                .flatten()
            {
                lines.push(line);
                got += 1;
            }
        }
        log.say(&format!(
            "compile pane ({cls}, owner-drawn): {got} of {count} lines read through the item data"
        ));
        if got == 0 {
            unread.push(format!("listbox ({cls}) lines not readable"));
        }
        return;
    }
    let mut got = 0;
    for i in 0..count {
        let Some(len) = send(h, LB_GETTEXTLEN, i, 0, 2000) else {
            continue;
        };
        let mut buf = vec![0u16; len.min(16_384) + 1];
        if send(h, LB_GETTEXT, i, buf.as_mut_ptr() as isize, 2000).is_some() {
            lines.push(from_wide(&buf));
            got += 1;
        }
    }
    if got == 0 {
        unread.push(format!("listbox ({cls}) lines not readable"));
    }
}

/// A list view of another process: each cell through a buffer allocated in that process.
fn read_listview(
    h: HWND,
    p: u32,
    cls: &str,
    log: &Log,
    lines: &mut Vec<String>,
    unread: &mut Vec<String>,
) {
    let Some(count) = send(h, LVM_GETITEMCOUNT, 0, 0, 2000).filter(|&n| n > 0) else {
        unread.push(format!("listview ({cls}) item count not readable"));
        return;
    };
    let count = count.min(500);
    let cols = match send(h, LVM_GETHEADER, 0, 0, 2000).filter(|&hd| hd != 0) {
        Some(header) => send(header as HWND, HDM_GETITEMCOUNT, 0, 0, 2000)
            .filter(|&n| n > 0 && n < 0x8000_0000)
            .unwrap_or(1),
        // no header: up to 6 columns tried
        None => 6,
    }
    .min(12);
    let access = PROCESS_VM_OPERATION | PROCESS_VM_READ | PROCESS_VM_WRITE;
    let Some(proc) = Process::open(p, access) else {
        unread.push(format!("listview ({cls}) process not readable"));
        return;
    };
    // SAFETY: a page in the other process, freed below
    let remote = unsafe {
        VirtualAllocEx(
            proc.0,
            std::ptr::null(),
            4096,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        )
    };
    if remote.is_null() {
        unread.push(format!("listview ({cls}) buffer not allocatable"));
        return;
    }
    log.say(&format!("compile pane ({cls}): {count} rows x {cols} cols"));
    for r in 0..count {
        let mut row = Vec::new();
        for c in 0..cols {
            if let Some(cell) = listview_cell(h, &proc, remote, r, c) {
                row.push(cell);
            }
        }
        if !row.is_empty() {
            lines.push(row.join("\t"));
        }
    }
    // SAFETY: the page allocated above
    unsafe { VirtualFreeEx(proc.0, remote, 0, MEM_RELEASE) };
}

fn listview_cell(
    h: HWND,
    proc: &Process,
    remote: *mut c_void,
    r: usize,
    c: usize,
) -> Option<String> {
    const TEXT_AT: usize = 256;
    // SAFETY: a plain struct, zeroed as the API takes it
    let mut item: LVITEMW = unsafe { std::mem::zeroed() };
    item.iItem = r as i32;
    item.iSubItem = c as i32;
    item.pszText = (remote as usize + TEXT_AT) as *mut u16;
    item.cchTextMax = 512;
    let mut n = 0usize;
    // SAFETY: the struct written into the page allocated for it (4096 bytes)
    let ok = unsafe {
        WriteProcessMemory(
            proc.0,
            remote,
            (&item as *const LVITEMW).cast(),
            size_of::<LVITEMW>(),
            &mut n,
        )
    };
    if ok == 0 {
        return None;
    }
    send(h, LVM_GETITEMTEXTW, r, remote as isize, 2000)?;
    let mut bytes = vec![0u8; 1022];
    let got = proc.read(remote as usize + TEXT_AT, &mut bytes);
    let units: Vec<u16> = bytes[..got]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&b| u16::from_le_bytes(b))
        .collect();
    let cell = from_wide(&units);
    (!cell.is_empty()).then_some(cell)
}

/// Every window of the editor's processes, with the text of its panes, edits, lists and dialog
/// texts: what `editor_text` dumps, for a compile whose errors went to no window of its own.
pub fn editor_text(editor: Editor, log: &Log) -> String {
    let mut out = String::new();
    for h in editor_tops(editor, false) {
        let cls = class(h);
        let shown = if visible(h) { "visible" } else { "hidden" };
        out.push_str(&format!(
            "window pid {} {cls} {shown} \"{}\"\r\n",
            pid(h),
            title(h)
        ));
        let mut lines = Vec::new();
        let mut unread = Vec::new();
        read_window(h, cls == "#32770", log, &mut lines, &mut unread);
        for line in lines.iter().flat_map(|l| l.lines()) {
            out.push_str("  ");
            out.push_str(line);
            out.push_str("\r\n");
        }
    }
    out
}

/// After a symbol import: the Notepad windows of processes that did not run before it (STEP 7
/// opened them on its log; the file is unchanged, so WM_CLOSE asks nothing), waited for up to 5 s.
pub fn close_new_notepads(before: &HashSet<u32>) -> usize {
    let mut closed = 0;
    wait_until(Duration::from_secs(5), || {
        let names = exe_names();
        for h in top_windows() {
            let p = pid(h);
            let is_notepad = names
                .get(&p)
                .is_some_and(|e| e.eq_ignore_ascii_case("notepad.exe"));
            if visible(h) && !owned(h) && !before.contains(&p) && is_notepad {
                post_close(h);
                closed += 1;
            }
        }
        closed > 0
    });
    closed
}

/// The editors stopped for `ops::import_build`, by PID, in this Windows session
/// only. A killed LAD/STL/FBD editor can leave its window state corrupt, and then every STL
/// compile fails: that state goes too.
pub fn stop_editors(all: bool, log: &Log) -> Vec<String> {
    let mut exes = vec!["s7elonls64.exe", "S7kafapx.exe"];
    if all {
        exes.push("s7sclapx.exe");
    }
    let mine = win::own_session();
    let mut out = Vec::new();
    for p in win::processes() {
        if !exes.iter().any(|e| p.exe.eq_ignore_ascii_case(e)) || win::session_of(p.pid) != mine {
            continue;
        }
        let done = match Process::open(p.pid, PROCESS_TERMINATE) {
            // SAFETY: a handle with the right to end the process
            Some(h) if unsafe { TerminateProcess(h.0, 1) } != 0 => "stopped",
            _ => "not stopped",
        };
        let line = format!("{} (pid {}) {done}", p.exe, p.pid);
        log.say(&line);
        out.push(line);
    }
    let key = wide(r"Software\Siemens\STEP7\2.0\Applications\S7KAFAPX");
    // SAFETY: a zero-ended key name under the user's hive
    let r = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) };
    if r == 0 {
        out.push("the LAD/STL/FBD editor's window state cleared".into());
    }
    out
}
