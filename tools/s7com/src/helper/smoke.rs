//! The PLCSIM smoke test's COM side: `S7wspsmx.S7ProSim` (start, connect, state, scan mode),
//! PLCSIM's interface ComboBox, the Simatic project/program of the test (open, template copy,
//! block downloads, module state, online blocks), and the read-only diagnostic buffer through
//! `IS7Module6`'s vtable.
//!
//! Download and state changes are refused unless the target is PLCSIM: the S7ProSim object is
//! connected, a PLCSIM process (`s7wsvapx.exe`) runs in this session, and the picked interface
//! names PLCSIM. The standalone diagnostic read only reads (slot 7 checks the module's name
//! before slot 69 is called). It never sets unattended server mode and never removes a project.

use super::com::{self, Disp, Variant, bstr_text, from_wide, wide};
use super::project::{Session, blocks_folder};
use super::win;
use s7com::protocol::{
    Phase, PlcsimCombo, PlcsimCount, PlcsimDiag, PlcsimModule, PlcsimModuleState, PlcsimNames,
    PlcsimProgram, PlcsimScanMode, PlcsimState, PlcsimStopped, PlcsimTemplate, Progress,
};
use s7com::rules::{
    dialog_button_label, is_connection_error, is_copied_block, is_plcsim_interface, plcsim_code,
    plcsim_download, plcsim_download_prompt,
};
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::Path;
use std::ptr::null_mut;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, SysAllocString, SysFreeString};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows_sys::Win32::System::Threading::{
    GetCurrentThreadId, OpenProcess, PROCESS_TERMINATE, TerminateProcess,
};
use windows_sys::core::{BSTR, GUID, HRESULT};

const PLCSIM_EXE: &str = "s7wsvapx.exe";
const IID_IS7MODULE6: GUID = GUID::from_u128(0xe5501b37_117f_419c_80af_79f073107988);
const SLOT_NAME: usize = 7;
const SLOT_DIAG_BUFFER: usize = 69;

/// The smoke test's state in the helper session.
#[derive(Default)]
pub struct SmokeState {
    prosim: Option<Disp>,
    connected: bool,
    /// Whether PLCSIM's interface ComboBox was found and an item picked.
    interface: bool,
    /// The program picked before a template replaces the target.
    picked: Option<SmokedProgram>,
    online: Option<SmokedProgram>,
    online_project: Option<String>,
}

#[derive(Clone)]
struct SmokedProgram {
    program: Disp,
    folder: Disp,
    log_path: String,
    names: Vec<String>,
    blocks: HashMap<String, Disp>,
}

fn state_text(v: &Variant) -> String {
    v.as_text()
        .filter(|s| !s.is_empty())
        .or_else(|| v.as_int().map(|n| n.to_string()))
        .unwrap_or_default()
}

fn smoked(pr: &Disp) -> Result<SmokedProgram, String> {
    let log_path = pr.text("LogPath");
    let folder =
        blocks_folder(pr).ok_or_else(|| format!("program {log_path} has no Blocks folder"))?;
    let mut names = Vec::new();
    let mut blocks = HashMap::new();
    for b in folder.members("Next") {
        let name = b.text("Name");
        names.push(name.clone());
        blocks.insert(name, b);
    }
    Ok(SmokedProgram {
        program: pr.clone(),
        folder,
        log_path,
        names,
        blocks,
    })
}

fn online(s: &Session) -> Result<&SmokedProgram, String> {
    s.smoke
        .online
        .as_ref()
        .ok_or_else(|| "no online program: open a project and pick its program first".to_string())
}

fn project_folder(project: &str) -> String {
    let p = Path::new(project);
    match p.extension().is_some_and(|e| e.eq_ignore_ascii_case("s7p")) {
        true => p
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .map(|d| d.display().to_string())
            .unwrap_or_else(|| project.to_string()),
        false => project.to_string(),
    }
}

fn block_count(pr: &Disp) -> usize {
    blocks_folder(pr).map_or(0, |b| b.members("Next").len())
}

/// Picks a program by its LogPath when given, else the one with the most blocks (first on a
/// tie, as PowerShell's stable sort).
fn pick<'a>(
    programs: &'a [(s7com::protocol::Program, String, Disp)],
    program_path: &str,
    where_: &str,
) -> Result<&'a Disp, String> {
    if !program_path.is_empty() {
        return programs
            .iter()
            .find(|(_, _, pr)| pr.text("LogPath").eq_ignore_ascii_case(program_path))
            .map(|(_, _, pr)| pr)
            .ok_or_else(|| format!("no S7 program {program_path} in {where_}"));
    }
    let mut best: Option<(&Disp, usize)> = None;
    for (_, _, pr) in programs {
        let n = block_count(pr);
        if best.as_ref().is_none_or(|(_, b)| n > *b) {
            best = Some((pr, n));
        }
    }
    best.map(|(pr, _)| pr)
        .ok_or_else(|| format!("no S7 program in {where_}"))
}

fn own_plcsim_pids(session: Option<u32>) -> Vec<u32> {
    let Some(session) = session else {
        return Vec::new();
    };
    win::processes()
        .into_iter()
        .filter(|p| {
            p.exe.eq_ignore_ascii_case(PLCSIM_EXE) && win::session_of(p.pid) == Some(session)
        })
        .map(|p| p.pid)
        .collect()
}

fn plcsim_running() -> bool {
    !own_plcsim_pids(win::own_session()).is_empty()
}

struct Process(HANDLE);

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: an owned handle
        unsafe { CloseHandle(self.0) };
    }
}

pub fn stop(s: &mut Session) -> PlcsimStopped {
    let pids = own_plcsim_pids(win::own_session());
    let count = pids.len();
    for pid in pids {
        // SAFETY: OpenProcess takes no pointer; the handle is owned by Process
        let h = unsafe { OpenProcess(PROCESS_TERMINATE, 0, pid) };
        if !h.is_null() {
            let owned = Process(h);
            // SAFETY: a handle with the right to end the process
            unsafe { TerminateProcess(owned.0, 1) };
        }
    }
    s.smoke.prosim = None;
    s.smoke.connected = false;
    s.smoke.interface = false;
    PlcsimStopped { count }
}

/// A proof that the target is PLCSIM. Only `require_plcsim` makes one; download and state
/// changes take it, so they cannot run before the check.
struct PlcsimProof<'a> {
    prosim: &'a Disp,
}

/// PLCSIM's selected logical device (`PLCSimLogdev` of this Windows user's STEP 7
/// `RunningCPUs` key): its interface ComboBox is owner-drawn, so the registry value is what
/// says which interface PLCSIM was switched to (`PLCSIM.MPI.1`, `PLCSIM.PROFIBUS.1`, ...).
fn plcsim_logdev() -> Option<String> {
    let key = wide(r"Software\Siemens\STEP7\2.0\Applications\S7WSAAPX\RunningCPUs");
    let value = wide("PLCSimLogdev");
    let mut buf = vec![0u16; 256];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: the buffer's size in bytes given; REG_SZ copied zero-terminated
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (r == 0).then(|| from_wide(&buf)).filter(|s| !s.is_empty())
}

fn require_plcsim<'a>(s: &'a Session, need_interface: bool) -> Result<PlcsimProof<'a>, String> {
    let prosim = s
        .smoke
        .prosim
        .as_ref()
        .ok_or_else(|| "refused: PLCSIM is not running (no S7ProSim object)".to_string())?;
    if !s.smoke.connected {
        return Err("refused: S7ProSim is not connected to PLCSIM".into());
    }
    if !plcsim_running() {
        return Err(format!(
            "refused: no PLCSIM process ({PLCSIM_EXE}) runs in this Windows session"
        ));
    }
    if need_interface {
        if !s.smoke.interface {
            return Err("refused: PLCSIM's interface was not picked".into());
        }
        let device = plcsim_logdev().unwrap_or_default();
        if !is_plcsim_interface(&device) {
            return Err(format!(
                "refused: target interface is not PLCSIM (PLCSimLogdev {device:?})"
            ));
        }
    }
    let state = prosim
        .call("GetState", Vec::new())
        .map_err(|e| format!("refused: PLCSIM does not answer GetState: {e}"))?;
    if state_text(&state).is_empty() {
        return Err("refused: PLCSIM answered no state".into());
    }
    Ok(PlcsimProof { prosim })
}

impl PlcsimProof<'_> {
    fn set_state(&self, state: &str) -> Result<(), String> {
        self.prosim
            .call("SetState", vec![Variant::text(state)])
            .map(|_| ())
            .map_err(String::from)
    }

    fn download(&self, block: &Disp) -> Result<(), String> {
        // STEP 7 asks in a dialog that nobody sees; the old script hid it with
        // UnattendedServerMode, which the helper never sets. Answer only the prompts this
        // helper's own process shows during a download (system data, connection errors), and
        // only while the PLCSIM proof is alive. The channel wakes the watcher when the call
        // returns instead of waiting a poll interval per block.
        let tid = unsafe { GetCurrentThreadId() };
        let (stop, wait) = channel::<()>();
        let worker = std::thread::spawn(move || {
            while let Err(RecvTimeoutError::Timeout) = wait.recv_timeout(Duration::from_millis(300))
            {
                answer_download_dialog(tid);
            }
        });
        let result = block.call("Download", vec![Variant::int(1)]);
        drop(stop);
        let _ = worker.join();
        result.map(|_| ()).map_err(String::from)
    }
}

/// Answers one prompt of a STEP 7 download dialog on the helper's COM thread. Only an exact
/// question and its button are accepted; any other dialog is left for the user.
fn answer_download_dialog(tid: u32) {
    for top in win::thread_windows(tid) {
        if win::class(top) != "#32770" {
            continue;
        }
        let mut text = String::new();
        let mut buttons: Vec<(i32, String, HWND)> = Vec::new();
        for child in win::descendants(top) {
            let class = win::class(child);
            let label = win::title(child);
            match class.as_str() {
                "Static" => {
                    text.push_str(&label);
                    text.push('\n');
                }
                "Button" => {
                    buttons.push((win::dlg_ctrl_id(child), dialog_button_label(&label), child));
                }
                _ => {}
            }
        }
        let Some(prompt) = plcsim_download_prompt(&text) else {
            continue;
        };
        let want = prompt.button();
        if let Some((id, _, button)) = buttons.iter().find(|(_, label, _)| label == want) {
            win::send(top, 0x0111, *id as usize, *button as isize, 2000);
        }
    }
}

pub fn start(s: &mut Session) -> Result<String, String> {
    s.smoke = SmokeState::default();
    let ps = com::instance("S7wspsmx.S7ProSim", true).map_err(String::from)?;
    ps.call("StartPLCSim", vec![Variant::text("")])
        .map_err(String::from)?;
    s.smoke.prosim = Some(ps);
    Ok("started".into())
}

pub fn connect(s: &mut Session) -> Result<PlcsimState, String> {
    let ps = s
        .smoke
        .prosim
        .as_ref()
        .ok_or_else(|| "no S7ProSim object: start PLCSIM first".to_string())?;
    ps.call("Connect", Vec::new()).map_err(String::from)?;
    s.smoke.connected = true;
    get_state(s)
}

pub fn get_state(s: &Session) -> Result<PlcsimState, String> {
    let ps = s
        .smoke
        .prosim
        .as_ref()
        .ok_or_else(|| "no S7ProSim object: start PLCSIM first".to_string())?;
    let v = ps.call("GetState", Vec::new()).map_err(String::from)?;
    Ok(PlcsimState {
        state: state_text(&v),
    })
}

pub fn set_state(s: &mut Session, state: &str) -> Result<(), String> {
    let proof = require_plcsim(s, state == "RUN_P")?;
    proof.set_state(state)
}

pub fn set_scan_mode(s: &mut Session, mode: i32) -> Result<PlcsimScanMode, String> {
    let proof = require_plcsim(s, true)?;
    proof
        .prosim
        .call("SetScanMode", vec![Variant::int(mode)])
        .map_err(String::from)?;
    let v = proof
        .prosim
        .call("GetScanMode", Vec::new())
        .map_err(String::from)?;
    Ok(PlcsimScanMode {
        mode: v.as_int().unwrap_or(-1),
    })
}

/// PLCSIM's main window: the first visible unowned top-level window of the process.
fn plcsim_main_window() -> Result<windows_sys::Win32::Foundation::HWND, String> {
    let pid = *own_plcsim_pids(win::own_session())
        .first()
        .ok_or_else(|| format!("{PLCSIM_EXE} is not running in this Windows session"))?;
    win::top_windows()
        .into_iter()
        .find(|&h| win::pid(h) == pid && win::visible(h) && !win::owned(h))
        .ok_or_else(|| format!("{PLCSIM_EXE} has no main window"))
}

fn combo_text(h: windows_sys::Win32::Foundation::HWND, i: usize) -> String {
    const CB_GETLBTEXTLEN: u32 = 0x149;
    const CB_GETLBTEXT: u32 = 0x148;
    let Some(len) = win::send(h, CB_GETLBTEXTLEN, i, 0, 2000) else {
        return String::new();
    };
    if len == 0 || len > 16_384 {
        return String::new();
    }
    let mut buf = vec![0u16; len + 1];
    let n = win::send(h, CB_GETLBTEXT, i, buf.as_mut_ptr() as isize, 2000).unwrap_or(0);
    let n = n.min(buf.len());
    from_wide(&buf[..n])
}

/// Lists every ComboBox of PLCSIM's window and picks `index` in each, as the old COM helper's
/// interface script did.
pub fn combo(s: &mut Session, index: i32) -> Result<PlcsimCombo, String> {
    const CB_GETCOUNT: u32 = 0x146;
    const CB_GETCURSEL: u32 = 0x147;
    const CB_SETCURSEL: u32 = 0x14E;
    const WM_COMMAND: u32 = 0x111;
    const CBN_SELCHANGE: isize = 1;
    let top = plcsim_main_window()?;
    let mut lines = Vec::new();
    let mut combos = 0usize;
    for h in win::descendants(top) {
        if win::class(h) != "ComboBox" {
            continue;
        }
        combos += 1;
        let n = win::send(h, CB_GETCOUNT, 0, 0, 2000).unwrap_or(0);
        let cur = win::send(h, CB_GETCURSEL, 0, 0, 2000).unwrap_or(0) as isize;
        let id = win::dlg_ctrl_id(h);
        let st = win::style(h);
        let has_strings = (st & 0x0030) == 0 || (st & 0x0200) != 0;
        let texts: Vec<String> = if has_strings {
            (0..n).map(|i| combo_text(h, i)).collect()
        } else {
            Vec::new()
        };
        if has_strings {
            let items: Vec<String> = texts
                .iter()
                .enumerate()
                .map(|(i, t)| format!("{i}={t}"))
                .collect();
            lines.push(format!(
                "combo {} id={id} count={n} cur={cur} items: {}",
                h as isize,
                items.join(" | ")
            ));
        } else {
            lines.push(format!(
                "combo {} id={id} count={n} cur={cur} (owner-drawn)",
                h as isize
            ));
        }
        if index >= 0 {
            let want = index as usize;
            win::send(h, CB_SETCURSEL, want, 0, 2000);
            let w = ((id as isize & 0xFFFF) | (CBN_SELCHANGE << 16)) as usize;
            win::send(win::parent(h), WM_COMMAND, w, h as isize, 2000);
            let now = win::send(h, CB_GETCURSEL, 0, 0, 2000).unwrap_or(0);
            lines.push(format!("picked {index}; cur now {now}"));
        }
    }
    s.smoke.interface = combos > 0 && index >= 0;
    let picked = if s.smoke.interface {
        plcsim_logdev().into_iter().collect()
    } else {
        Vec::new()
    };
    Ok(PlcsimCombo { lines, picked })
}

pub fn simatic(s: &mut Session) -> Result<String, String> {
    s.reset_simatic();
    s.smoke.picked = None;
    s.smoke.online = None;
    s.smoke.online_project = None;
    s.simatic().map(|_| "ok".to_string())
}

pub fn open_project(s: &mut Session, project: &str) -> Result<String, String> {
    let folder = project_folder(project);
    s.smoke.picked = None;
    s.smoke.online = None;
    s.smoke.online_project = None;
    let opened = s.open(&folder, true)?;
    Ok(opened.name)
}

pub fn pick_program(s: &mut Session, program_path: &str) -> Result<PlcsimProgram, String> {
    let opened = s.opened()?;
    let where_ = opened.path.clone();
    let pr = pick(&opened.programs, program_path, &where_)?.clone();
    let sm = smoked(&pr)?;
    let answer = PlcsimProgram {
        log_path: sm.log_path.clone(),
        blocks: sm.names.len(),
    };
    s.smoke.online_project = Some(opened.path.clone());
    s.smoke.online = Some(sm.clone());
    s.smoke.picked = Some(sm);
    Ok(answer)
}

pub fn template(
    s: &mut Session,
    template: &str,
    progress: &mut dyn FnMut(Progress),
) -> Result<PlcsimTemplate, String> {
    let picked = s
        .smoke
        .picked
        .clone()
        .ok_or_else(|| "no program picked to copy from".to_string())?;
    let folder = project_folder(template);
    let tp = s.other_project(&folder)?;
    let programs = tp.members("Programs");
    let hp = programs
        .first()
        .cloned()
        .ok_or_else(|| format!("{folder} has no S7 program"))?;
    let hb = blocks_folder(&hp)
        .ok_or_else(|| format!("the first S7 program of {folder} has no Blocks folder"))?;
    let old: Vec<(String, Disp)> = hb
        .members("Next")
        .into_iter()
        .map(|b| (b.text("Name"), b))
        .filter(|(name, _)| plcsim_code(name))
        .collect();
    for (i, (name, b)) in old.iter().enumerate() {
        b.call("Remove", Vec::new())
            .map_err(|e| format!("{name} not removed from {folder}: {e}"))?;
        progress(Progress {
            phase: Phase::Remove,
            done: i + 1,
            total: old.len(),
            item: Some(name.clone()),
        });
    }
    let copyable: Vec<(String, Disp)> = picked
        .folder
        .members("Next")
        .into_iter()
        .map(|b| (b.text("Name"), b))
        .filter(|(name, _)| is_copied_block(name))
        .collect();
    let (mut copied, mut failed, mut failures) = (0usize, 0usize, Vec::new());
    for (i, (name, b)) in copyable.iter().enumerate() {
        match b.call("Copy", vec![Variant::object(&hb)]) {
            Ok(_) => copied += 1,
            Err(e) => {
                failed += 1;
                if failures.len() < 20 {
                    failures.push(format!("{name}: {e}"));
                }
            }
        }
        progress(Progress {
            phase: Phase::Template,
            done: i + 1,
            total: copyable.len(),
            item: Some(name.clone()),
        });
    }
    let sm = smoked(&hp)?;
    let answer = PlcsimTemplate {
        program: sm.log_path.clone(),
        copied,
        failed,
        now: sm.names.len(),
        failures,
    };
    s.smoke.online_project = Some(folder);
    s.smoke.online = Some(sm);
    Ok(answer)
}

pub fn reopen(s: &mut Session) -> Result<(), String> {
    let folder = s
        .smoke
        .online_project
        .clone()
        .ok_or_else(|| "no online project to reopen".to_string())?;
    let log_path = s
        .smoke
        .online
        .as_ref()
        .map(|o| o.log_path.clone())
        .ok_or_else(|| "no online program to reopen".to_string())?;
    s.reset_simatic();
    s.open(&folder, true)?;
    let programs = s.opened()?.programs.clone();
    let pr = programs
        .iter()
        .find(|(_, _, p)| p.text("LogPath").eq_ignore_ascii_case(&log_path))
        .map(|(_, _, p)| p.clone())
        .ok_or_else(|| format!("no S7 program {log_path} in {folder}"))?;
    let sm = smoked(&pr)?;
    s.smoke.online = Some(sm);
    Ok(())
}

pub fn close(s: &mut Session) -> String {
    let note = match s.take_simatic() {
        Some(s7) => match s7.call("Close", Vec::new()) {
            Ok(_) => "closed".to_string(),
            Err(e) => format!("not closed: {e}"),
        },
        None => "closed".to_string(),
    };
    s.smoke.online = None;
    note
}

pub fn module(s: &Session) -> Result<PlcsimModule, String> {
    let sm = online(s)?;
    let m = sm
        .program
        .object("Module")
        .map_err(|e| format!("Module: {e}"))?;
    Ok(PlcsimModule {
        name: m.text("Name"),
    })
}

pub fn module_state(s: &Session) -> Result<PlcsimModuleState, String> {
    let sm = online(s)?;
    let v = sm.program.get("ModuleState").map_err(String::from)?;
    Ok(PlcsimModuleState { state: v.as_int() })
}

pub fn online_blocks(s: &Session) -> Result<PlcsimNames, String> {
    let sm = online(s)?;
    let items = sm
        .program
        .object("OnlineBlocks")
        .map_err(String::from)?
        .items();
    Ok(PlcsimNames {
        names: items.iter().map(|x| x.text("Name")).collect(),
    })
}

pub fn block_names(s: &Session) -> Result<PlcsimNames, String> {
    let sm = online(s)?;
    Ok(PlcsimNames {
        names: sm
            .names
            .iter()
            .filter(|n| plcsim_download(n))
            .cloned()
            .collect(),
    })
}

pub fn sys_data(
    s: &mut Session,
    progress: &mut dyn FnMut(Progress),
) -> Result<PlcsimCount, String> {
    let proof = require_plcsim(s, true)?;
    let folder = online(s)?.folder.clone();
    let items: Vec<(String, Disp)> = folder
        .members("Next")
        .into_iter()
        .map(|b| (b.text("Name"), b))
        .filter(|(name, _)| !plcsim_code(name))
        .collect();
    let mut count = 0;
    for (i, (name, b)) in items.iter().enumerate() {
        proof.download(b)?;
        count += 1;
        progress(Progress {
            phase: Phase::Download,
            done: i + 1,
            total: items.len(),
            item: Some(name.clone()),
        });
    }
    Ok(PlcsimCount { count })
}

pub fn download(s: &mut Session, block: &str) -> Result<String, String> {
    let proof = require_plcsim(s, true)?;
    let b = online(s)?
        .blocks
        .get(block)
        .cloned()
        .ok_or_else(|| format!("{block} is not in the program"))?;
    proof.download(&b)?;
    Ok("ok".into())
}

fn decode_text(bytes: &[u8]) -> String {
    match bytes {
        [0xFF, 0xFE, rest @ ..] => {
            let units: Vec<u16> = rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect();
            String::from_utf16_lossy(&units)
        }
        [0xFE, 0xFF, rest @ ..] => {
            let units: Vec<u16> = rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_be_bytes(*c))
                .collect();
            String::from_utf16_lossy(&units)
        }
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn event_count(path: &str) -> usize {
    std::fs::read(path)
        .map(|b| {
            decode_text(&b)
                .lines()
                .filter(|l| l.contains("</EVENT_ID/>"))
                .count()
        })
        .unwrap_or(0)
}

type BstrFn = unsafe extern "system" fn(*mut c_void, *mut BSTR) -> HRESULT;
type DiagFn = unsafe extern "system" fn(*mut c_void, BSTR, *mut i32) -> HRESULT;

/// Calls `IS7Module6::GetOnlineDiagBuffer` after slot 7 (Name) confirmed the vtable.
fn diag_buffer(module: &Disp, expected: &str, path: &str) -> Result<String, String> {
    let itf = module
        .query_interface(&IID_IS7MODULE6)
        .ok_or("no IS7Module6")?;
    // SAFETY: `itf` is a live IS7Module6; slots 7 and 69 are its Name and GetOnlineDiagBuffer.
    unsafe {
        let vtable = *(itf.as_ptr() as *const *const *const c_void);
        let name_fn: BstrFn = std::mem::transmute_copy(&*vtable.add(SLOT_NAME));
        let mut bname: BSTR = null_mut();
        let hr = name_fn(itf.as_ptr(), &mut bname);
        let name = if bname.is_null() {
            String::new()
        } else {
            bstr_text(bname)
        };
        if !bname.is_null() {
            SysFreeString(bname);
        }
        if hr != 0 || name != expected {
            return Err(format!(
                "slot {SLOT_NAME} gave 0x{:08X} '{}', not the module's name '{}'",
                hr as u32, name, expected
            ));
        }
        let w = wide(path);
        let bpath = SysAllocString(w.as_ptr());
        if bpath.is_null() {
            return Err("GetOnlineDiagBuffer: path not allocated".into());
        }
        let diag_fn: DiagFn = std::mem::transmute_copy(&*vtable.add(SLOT_DIAG_BUFFER));
        let mut ret = 0i32;
        let hr = diag_fn(itf.as_ptr(), bpath, &mut ret);
        SysFreeString(bpath);
        if hr != 0 {
            return Err(format!("GetOnlineDiagBuffer: 0x{:08X}", hr as u32));
        }
        Ok(format!("ret {ret}"))
    }
}

pub fn diag(
    s: &mut Session,
    project: &str,
    program_path: &str,
    out: &str,
) -> Result<PlcsimDiag, String> {
    s.reset_simatic();
    let folder = project_folder(project);
    s.open(&folder, true)?;
    let programs = s.opened()?.programs.clone();
    let pr = pick(&programs, program_path, &folder)?.clone();
    let log_path = pr.text("LogPath");
    let module_obj = pr
        .object("Module")
        .map_err(|e| format!("{log_path} is under no module: {e}"))?;
    let expected = module_obj.text("Name");
    let _ = std::fs::remove_file(out);
    let result = diag_buffer(&module_obj, &expected, out);
    // Release the Simatic server as the script's finally block did, even when the call failed.
    let _ = close(s);
    let result = result?;
    let events = event_count(out);
    Ok(PlcsimDiag {
        program: log_path,
        module: expected,
        result,
        events,
        out: out.to_string(),
    })
}

/// Kept for rules tests: the helper's connection-error predicate is the rules one.
#[allow(dead_code)]
fn connection_error(text: &str) -> bool {
    is_connection_error(text)
}
