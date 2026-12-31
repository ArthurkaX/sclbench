//! The write from sclbench on Windows (SPEC gint 3.3, 4.1–4.6): the host of
//! `ops::write_build` (the session's STEP 7 processes and windows, STEP 7's files, the write
//! helper's `Projects.Add`, the import: `ops::import_build` over `s7com32.exe`), the tray's run of it (asked
//! over the channel, under the write lock, its events to the subscribers) and `s7daemon-cli
//! write-build`.

use super::serve;
use super::{
    Ask, Done, HWND, LPARAM, PostMessageW, WM_DONE, WinGuard, balloon, begin_run, com_setup,
    exe_dir, with,
};
use crate::config::Config;
use crate::desktop::partner;
use crate::desktop::title::ProjectRef;
use crate::desktop::tray::{Review, local_app_dir, log};
use crate::desktop::wnd::{from_wide, pid_of, process_name, visible, window_text};
use crate::ops::sclbench_exe::Sclbench;
use crate::ops::write_build::checks::{self, NOTIFY_FILES, Seen, step7_dir, writable};
use crate::ops::write_build::{self as wb, Host, ImportJob, Request, Run, Stop, args};
use crate::ops::{Guard, Resolver};
use crate::progress::{self, Live};
use crate::step7::{ComSetup, Step7};
use crate::sync::SyncDir;
use sclbench_link::lock::{WriteLock, Writer};
use sclbench_link::{self as link, Accepted, Event, Finished, Reply, words};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::EnumWindows;
use windows_sys::core::BOOL;

/// The write going on (its run and its cancel): asked from the channel's threads.
static CURRENT: Mutex<Option<(String, Arc<Stop>)>> = Mutex::new(None);

fn current() -> std::sync::MutexGuard<'static, Option<(String, Arc<Stop>)>> {
    CURRENT.lock().unwrap_or_else(|e| e.into_inner())
}

/// The marker a tray's write keeps while it runs: beside the runs' folders, not the write lock's
/// note (`writing.txt`), which every writer leaves and which says who to wait for.
fn marker() -> PathBuf {
    PathBuf::from(format!("{}\\write\\running.txt", local_app_dir()))
}

/// The STEP 7 side of a write.
pub struct WinHost {
    pub setup: ComSetup,
    pub git: String,
    /// The diff program of a conflict (s7sync.ini's `diff`).
    pub diff: String,
    /// The conflict window (the tray's); `None`: a message box per conflict.
    pub review: Option<Review>,
}

/// STEP 7's processes (`s7…`) in this session: exe and PID.
fn session_processes() -> Vec<(String, u32)> {
    let mut found = Vec::new();
    unsafe {
        let mut own = 0u32;
        if ProcessIdToSessionId(GetCurrentProcessId(), &mut own) == 0 {
            return found;
        }
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return found;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap, &mut e) != 0;
        while more {
            let name = from_wide(&e.szExeFile).to_lowercase();
            let mut session = u32::MAX;
            if name.starts_with("s7")
                && ProcessIdToSessionId(e.th32ProcessID, &mut session) != 0
                && session == own
            {
                found.push((name, e.th32ProcessID));
            }
            more = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    found
}

unsafe extern "system" fn enum_titles(
    hwnd: windows_sys::Win32::Foundation::HWND,
    lparam: LPARAM,
) -> BOOL {
    let titles = unsafe { &mut *(lparam as *mut Vec<String>) };
    if visible(hwnd) && process_name(pid_of(hwnd)).is_some_and(|n| n.starts_with("s7")) {
        let title = window_text(hwnd);
        if !title.is_empty() {
            titles.push(title);
        }
    }
    1
}

/// The visible windows of STEP 7's programs.
fn step7_windows() -> Vec<String> {
    let mut titles: Vec<String> = Vec::new();
    unsafe { EnumWindows(Some(enum_titles), &mut titles as *mut Vec<String> as LPARAM) };
    titles
}

/// What the write checks need to know of this session: STEP 7's processes and windows, its
/// folder and whether this user may change its files.
pub(crate) fn look_seen() -> Seen {
    let dir = step7_dir();
    let unwritable = dir
        .iter()
        .flat_map(|d| NOTIFY_FILES.iter().map(move |f| (d.join(f), *f)))
        .filter(|(path, _)| path.is_file() && !writable(path))
        .map(|(_, f)| f.to_string())
        .collect();
    Seen {
        processes: session_processes(),
        windows: step7_windows(),
        step7_dir: dir.map(|d| d.display().to_string()),
        unwritable,
    }
}

impl Host for WinHost {
    fn look(&mut self) -> Seen {
        look_seen()
    }

    fn add_project(&mut self, copy: &ProjectRef, work: &Path) -> Result<String, String> {
        std::fs::create_dir_all(work).map_err(|e| format!("{}: {e}", work.display()))?;
        crate::step7::session::connect(self.setup.clone(), copy.clone()).list_project(work)
    }

    /// `ops::import_build` over one `s7com32.exe` session for the whole of it.
    fn importer(&mut self, job: &ImportJob) -> Result<Box<dyn Step7>, String> {
        let exe = self
            .setup
            .helper(s7com::protocol::HELPER_EXE)
            .ok_or_else(|| {
                format!(
                    "the import needs the 32-bit helper {} beside s7daemon.exe",
                    s7com::protocol::HELPER_EXE
                )
            })?;
        let copy = ProjectRef::from_path(&job.copy.display().to_string());
        Ok(Box::new(crate::step7::session::RustCom::new(
            self.setup.clone(),
            copy,
            exe,
        )))
    }

    fn step7(&mut self, copy: &ProjectRef) -> Box<dyn Step7> {
        crate::step7::session::connect(self.setup.clone(), copy.clone())
    }

    fn git(&self) -> String {
        self.git.clone()
    }

    fn guard(&self) -> Box<dyn Guard> {
        Box::new(WinGuard)
    }

    fn resolver(&mut self, sync: &SyncDir, copy: &ProjectRef) -> Box<dyn Resolver> {
        Box::new(Ask {
            diff: self.diff.clone(),
            scratch: sync.scratch("conflict"),
            owner_cancelled: false,
            project: copy.name.clone(),
            review: self.review.clone(),
        })
    }
}

/// The folder the originals of `.sclb`s are laid out in, beside the runs' folders: a write of a
/// build and 1 Disk -> STEP 7 share it.
pub(super) fn originals_root() -> PathBuf {
    wb::originals_root(&run_dir("x"))
}

fn writes_root() -> PathBuf {
    PathBuf::from(format!("{}\\write", local_app_dir()))
}

fn run_dir(run: &str) -> PathBuf {
    writes_root().join(run)
}

/// `cancel` from a connection's thread.
pub(super) fn cancel(c: &link::Cancel) -> Result<Reply, String> {
    let held = current();
    let Some((run, stop)) = held.as_ref() else {
        return Err("no write runs".into());
    };
    if let Some(asked) = c.run.as_ref().filter(|asked| *asked != run) {
        return Err(format!("{asked} is not the write going on ({run})"));
    }
    stop.cancel()?;
    log(&format!("{run}: cancel asked"));
    Ok(Reply::Done)
}

/// `write_build` on the tray's thread: refused at once when it cannot start (a run going on, a
/// target not empty, STEP 7 busy), else started on a thread of its own under the write lock.
pub(super) fn start(hwnd: HWND, w: &link::WriteBuild) -> Result<Reply, String> {
    if let Some(what) = with(|s| s.run.as_ref().map(|r| r.what.clone())) {
        return Err(format!("wait: s7daemon runs {what}"));
    }
    let request = Request::from_link(w)?;
    let (cfg, setup, review) = with(|s| (s.cfg.clone(), s.setup.clone(), s.review.clone()));
    let exe = partner::sclbench_exe(&cfg.sclbench, Path::new(&exe_dir()), &|p| p.is_file())?;
    wb::validate(&request)?;
    let mut host = WinHost {
        setup,
        git: cfg.git.clone(),
        diff: cfg.diff.clone(),
        review,
    };
    if let Some(why) = checks::refusal(&host.look(), request.mode() != wb::Mode::Patch) {
        return Err(why);
    }
    let run = format!("write-{}", crate::util::unique());
    let what = request.what();
    let live = Live::new(&what).with_run(&run);
    let sync = request.sync_dir().display().to_string();
    log(&format!("{run}: {what} ({})", request.copy_to.display()));
    let (taken, answer) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
    let (target, thread_run, thread_live, thread_what) =
        (hwnd as usize, run.clone(), live.clone(), what.clone());
    std::thread::spawn(move || {
        let writer = Writer::new("s7daemon", &request.name);
        let held = match WriteLock::system().take(&writer) {
            Ok(held) => held,
            Err(refused) => {
                let _ = taken.send(Err(refused.to_string()));
                return;
            }
        };
        // the runs' work folders of the past do not pile up
        wb::prune_runs(&writes_root(), &thread_run);
        let stop = Arc::new(Stop::default());
        *current() = Some((thread_run.clone(), stop.clone()));
        let _ = taken.send(Ok(()));
        let attached = progress::attach(thread_live.meter.clone());
        let work = run_dir(&thread_run);
        let out = Run {
            run: thread_run.clone(),
            host: &mut host,
            cli: &mut Sclbench { exe },
            stop: &stop,
            work: work.clone(),
            marker: Some(marker()),
        }
        .go(request, &|e| serve::send(&e));
        drop(held);
        *current() = None;
        let report = work.join("report.txt");
        let _ = std::fs::write(&report, out.text());
        log(&format!("{thread_run}: {}", out.summary()));
        serve::send(&Event::Done(Finished {
            run: thread_run,
            report: out.json(),
        }));
        let done = Box::new(Done {
            what: thread_what,
            project: None,
            open: Some(report.display().to_string()),
            result: if out.ok() {
                Ok(out.summary())
            } else {
                Err(out.summary())
            },
            quiet: false,
            event: None,
            online: None,
            online_diff: None,
            online_restore: None,
            compare: None,
            tia: None,
        });
        unsafe { PostMessageW(target as HWND, WM_DONE, 0, Box::into_raw(done) as LPARAM) };
        drop(attached);
    });
    match answer.recv() {
        Ok(Ok(())) => {}
        Ok(Err(why)) => return Err(why),
        Err(_) => return Err("the write's thread ended before it started".into()),
    }
    begin_run(hwnd, &live, &what, &sync, false);
    Ok(Reply::Accepted(Accepted { run }))
}

/// At the tray's start: the work folders of old writes do not pile up (the newest few stay).
pub(super) fn clean_startup() {
    wb::prune_runs(&writes_root(), "");
}

/// At the tray's start: a marker left says the last tray stopped during a write.
pub(super) fn left_over(hwnd: HWND) {
    let path = marker();
    let Some(said) = wb::left_marker(&path) else {
        return;
    };
    log(&said);
    let _ = std::fs::rename(&path, path.with_file_name("stopped.txt"));
    balloon(hwnd, "Write from sclbench", &said, true);
}

/// `s7daemon-cli write-build …`: the same run without the tray, its steps on stderr.
pub fn cli(argv: &[String], cfg: &Config) -> i32 {
    let (request, text) = match args::parse(argv) {
        Ok(parsed) => parsed,
        Err(e) => {
            eprintln!("{e}\n{}", args::USAGE);
            return 2;
        }
    };
    let exe = match partner::sclbench_exe(&cfg.sclbench, Path::new(&exe_dir()), &|p| p.is_file()) {
        Ok(exe) => exe,
        Err(why) => {
            eprintln!("{why}");
            return 1;
        }
    };
    let held = match WriteLock::system().take(&Writer::new("s7daemon-cli", &request.name)) {
        Ok(held) => held,
        Err(refused) => {
            eprintln!("{refused}");
            return 1;
        }
    };
    let run = format!("write-{}", crate::util::unique());
    wb::prune_runs(&writes_root(), &run);
    let stop = Stop::default();
    let mut host = WinHost {
        setup: com_setup(cfg),
        git: cfg.git.clone(),
        diff: cfg.diff.clone(),
        review: None,
    };
    // the heartbeat sends the same count again every 2 s: a line only when it changed
    let said = Mutex::new(String::new());
    let emit = |e: Event| match e {
        Event::Step(s) => eprintln!("{}: {}", s.name, s.outcome),
        Event::Progress(p) if p.done.is_none_or(|d| d % 25 == 0) => {
            let line = match (p.done, p.total) {
                (Some(d), Some(t)) => format!("{} {d}/{t}", words::phase(&p.phase)),
                _ => words::phase(&p.phase).to_string(),
            };
            let mut said = said.lock().unwrap_or_else(|e| e.into_inner());
            if *said != line {
                eprintln!("{line}");
                *said = line;
            }
        }
        _ => {}
    };
    let out = Run {
        run: run.clone(),
        host: &mut host,
        cli: &mut Sclbench { exe },
        stop: &stop,
        work: run_dir(&run),
        marker: None,
    }
    .go(request, &emit);
    drop(held);
    if text {
        print!("{}", out.text());
    } else {
        println!("{}", out.json());
    }
    if out.ok() { 0 } else { 1 }
}

/// `keep_original` on the tray's thread: refused at once when a run goes on or STEP 7 is not
/// ready, else started on a thread of its own under the write lock, its progress, steps and
/// done report sent as `write_build`'s.
pub(super) fn start_keep(hwnd: HWND, k: &link::KeepOriginal) -> Result<Reply, String> {
    if let Some(what) = with(|s| s.run.as_ref().map(|r| r.what.clone())) {
        return Err(format!("wait: s7daemon runs {what}"));
    }
    if k.sclb.trim().is_empty() || k.block.trim().is_empty() {
        return Err("keep_original needs sclb and block".into());
    }
    crate::ops::write_build::keep::require_fingerprint(k.dry_run, k.fingerprint.as_deref())?;
    let (cfg, setup) = with(|s| (s.cfg.clone(), s.setup.clone()));
    let exe = partner::sclbench_exe(&cfg.sclbench, Path::new(&exe_dir()), &|p| p.is_file())?;
    let mut host = WinHost {
        setup,
        git: cfg.git.clone(),
        diff: cfg.diff.clone(),
        review: None,
    };
    if let Some(why) = checks::refusal(&host.look(), true) {
        return Err(why);
    }
    let run = format!("keep-{}", crate::util::unique());
    let what = format!("keep-original {}", k.block);
    let live = Live::new(&what).with_run(&run);
    let work = run_dir(&run);
    let _ = std::fs::create_dir_all(&work);
    let report = work.join("report.txt");
    let sync_dir = work.display().to_string();
    log(&format!("{run}: {what}"));
    let (taken, answer) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
    let (target, thread_run, thread_live, thread_what, thread_report) = (
        hwnd as usize,
        run.clone(),
        live.clone(),
        what.clone(),
        report.clone(),
    );
    let sclb = PathBuf::from(&k.sclb);
    let block = k.block.clone();
    let reason = k.reason.clone();
    let plc = k.plc.clone();
    let dry_run = k.dry_run;
    let fingerprint = if dry_run { None } else { k.fingerprint.clone() };
    std::thread::spawn(move || {
        let writer = Writer::new("s7daemon", &block);
        let held = match WriteLock::system().take(&writer) {
            Ok(held) => held,
            Err(refused) => {
                let _ = taken.send(Err(refused.to_string()));
                return;
            }
        };
        let _ = taken.send(Ok(()));
        let attached = progress::attach(thread_live.meter.clone());
        let mut host = WinHost {
            setup: com_setup(&cfg),
            git: cfg.git.clone(),
            diff: cfg.diff.clone(),
            review: None,
        };
        let mut cli = Sclbench { exe };
        let run_for_progress = thread_run.clone();
        let mut progress_cb = |text: &str| {
            serve::send(&Event::Progress(link::Progress {
                run: run_for_progress.clone(),
                phase: "keep-original".into(),
                done: None,
                total: None,
                item: Some(text.to_string()),
            }));
        };
        let run_for_step = thread_run.clone();
        let mut step_cb = |name: &str, outcome: &str| {
            serve::send(&Event::Step(link::Step {
                run: run_for_step.clone(),
                name: name.to_string(),
                outcome: outcome.to_string(),
            }));
        };
        let request = crate::ops::write_build::keep::KeepRequest {
            sclb: &sclb,
            block: &block,
            reason: &reason,
            plc: plc.as_deref(),
            dry_run,
            expect_fingerprint: fingerprint.as_deref(),
            progress: &mut progress_cb,
            step: &mut step_cb,
        };
        let result = crate::ops::write_build::keep::run_keep_locked(request, &mut host, &mut cli);
        drop(held);
        let (report_value, ok, summary) = match result {
            Ok(out) => (out.json(), out.ok, out.summary()),
            Err(why) => (
                serde_json::json!({
                    "action": "keep_original",
                    "ok": false,
                    "block": block,
                    "error": why,
                    "summary": why,
                }),
                false,
                why,
            ),
        };
        let _ = std::fs::write(&thread_report, format!("{summary}\n"));
        log(&format!("{thread_run}: {summary}"));
        // published once, here; the tray's Done carries no event to publish again
        serve::send(&Event::Done(Finished {
            run: thread_run,
            report: report_value,
        }));
        let done = Box::new(Done {
            what: thread_what,
            project: None,
            open: Some(thread_report.display().to_string()),
            result: if ok { Ok(summary) } else { Err(summary) },
            // a dry run the window asked for: its end is shown in the window, not as a balloon
            quiet: dry_run,
            event: None,
            online: None,
            online_diff: None,
            online_restore: None,
            compare: None,
            tia: None,
        });
        unsafe { PostMessageW(target as HWND, WM_DONE, 0, Box::into_raw(done) as LPARAM) };
        drop(attached);
    });
    match answer.recv() {
        Ok(Ok(())) => {}
        Ok(Err(why)) => return Err(why),
        Err(_) => return Err("the keep-original thread ended before it started".into()),
    }
    begin_run(hwnd, &live, &what, &sync_dir, dry_run);
    Ok(Reply::Accepted(Accepted { run }))
}
