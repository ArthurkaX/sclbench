//! Child processes of the window: each `sclbench` it starts runs in a process
//! group of its own, its output into a log, so that Cancel stops it and every
//! process it started, and closing the window leaves none behind.

#[cfg(unix)]
use std::os::unix::process::CommandExt as _;
#[cfg(windows)]
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Time a group gets between SIGTERM and SIGKILL, on Cancel and when the
/// window closes.
pub(crate) const GRACE: Duration = Duration::from_secs(2);

/// Cancel: stops the child's group without blocking the window.
pub(crate) fn kill(child: &Arc<Mutex<Child>>) {
    let child = Arc::clone(child);
    std::thread::spawn(move || terminate(&child, GRACE));
}

/// A command that runs in a process group of its own (Unix: its own group;
/// Windows: `CREATE_NEW_PROCESS_GROUP`), so that `terminate` reaches it. On
/// Windows it also gets `CREATE_NO_WINDOW`: `sclbench` is a console program,
/// and every job the window starts would otherwise flash a black window.
fn group_command(bin: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(bin);
    #[cfg(unix)]
    command.process_group(0);
    #[cfg(windows)]
    command.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
    command
}

/// No console window for a console program started from the window.
#[cfg(windows)]
pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

/// Stops the child and everything it started. Unix: the child's whole process
/// group, SIGTERM now, SIGKILL after `grace` if any member is still there.
/// A child that has ended before is not signalled: its group id may be
/// another process's by then. `kill` is the program, as the GUI has no
/// `libc` to call.
#[cfg(unix)]
pub(crate) fn terminate(child: &Mutex<Child>, grace: Duration) {
    let Ok(mut guard) = child.lock() else {
        return;
    };
    if !matches!(guard.try_wait(), Ok(None)) {
        return;
    }
    let group = format!("-{}", guard.id());
    signal("-TERM", &group);
    drop(guard);
    let deadline = std::time::Instant::now() + grace;
    while std::time::Instant::now() < deadline {
        // the child reaped, so that only live members keep the group
        if let Ok(mut c) = child.lock() {
            let _ = c.try_wait();
        }
        if !signal("-0", &group) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    signal("-KILL", &group);
    if let Ok(mut c) = child.lock() {
        let _ = c.wait();
    }
}

/// Windows: no signals and no grace; `taskkill /T /F` ends the child's tree
/// (the lifter and VM steps it started too), `Child::kill` is the fallback.
#[cfg(windows)]
pub(crate) fn terminate(child: &Mutex<Child>, _grace: Duration) {
    let Ok(mut guard) = child.lock() else {
        return;
    };
    if !matches!(guard.try_wait(), Ok(None)) {
        return;
    }
    let tree_ended = Command::new("taskkill")
        .args(["/T", "/F", "/PID", &guard.id().to_string()])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !tree_ended {
        let _ = guard.kill();
    }
    let _ = guard.wait();
}

/// Whether the signal reached the group (`-0`: whether any member is left).
#[cfg(unix)]
fn signal(which: &str, group: &str) -> bool {
    Command::new("kill")
        .args([which, "--", group])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// The `sclbench` the window runs: `$SCLBENCH_CLI` when set (a stub in a
/// trial), else the one next to this binary, else the one on `PATH`.
pub(crate) fn cli_binary() -> PathBuf {
    if let Some(path) = std::env::var_os("SCLBENCH_CLI").filter(|p| !p.is_empty()) {
        return PathBuf::from(path);
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| {
            Some(
                exe.parent()?
                    .join(format!("sclbench{}", std::env::consts::EXE_SUFFIX)),
            )
        })
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("sclbench"))
}

/// Starts `bin args` in a process group of its own, stdout and stderr into
/// `log` (from its start, or after what it holds).
pub fn spawn_logged(
    bin: &Path,
    args: &[String],
    log: &Path,
    append: bool,
) -> std::io::Result<Child> {
    if let Some(dir) = log.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(append)
        .truncate(!append)
        .open(log)?;
    group_command(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file)
        .spawn()
}

/// What the watch finds of the process.
#[derive(Debug)]
pub enum Exit {
    Running,
    Done(ExitStatus),
    /// Its state cannot be read (no process, a poisoned lock, a failed
    /// wait): ended, with why, so that the panel does not wait for ever.
    Broken(String),
}

/// The process's state, then its log, in this order: a process seen ended
/// has written all its lines, the report among them.
pub fn poll(child: Option<&Mutex<Child>>, log: &Path) -> (Exit, String) {
    let exit = match child.map(Mutex::lock) {
        None => Exit::Broken("the process was lost".into()),
        Some(Err(_)) => Exit::Broken("its handle was poisoned".into()),
        Some(Ok(mut c)) => match c.try_wait() {
            Ok(None) => Exit::Running,
            Ok(Some(status)) => Exit::Done(status),
            Err(e) => Exit::Broken(format!("cannot wait for it: {e}")),
        },
    };
    (exit, std::fs::read_to_string(log).unwrap_or_default())
}
