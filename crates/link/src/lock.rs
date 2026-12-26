//! The one writer into STEP 7 of a session (SPEC 3.4): the tray for each of its runs and
//! `s7daemon-cli import|export|compare` and a local `sclbench vm import` take it, and a second writer is refused with the first's
//! name and project (`wait: s7daemon is writing plant`), read from the note the holder leaves
//! beside the lock. On Windows the lock is the named mutex `Local\s7daemon-write` (released by
//! Windows when its holder dies: an abandoned mutex is taken over); elsewhere a file lock, which
//! the tests use. The logic does not depend on which: `Mutex` is the seam.
//!
//! The note names the holder's process id as its third field: a local `sclbench vm import`
//! holds the lock and starts `s7daemon-cli import-build` through PowerShell, so the child
//! finds its ancestor in the note and goes on without taking it again (`take_or_parent`); a
//! call by hand has no writer among its ancestors and is refused as before.

use std::any::Any;
use std::path::PathBuf;

/// Who writes, into which project: the note beside the lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Writer {
    /// `s7daemon`, `s7daemon-cli`, `sclbench vm import`.
    pub who: String,
    /// The project's name (or folder).
    pub project: String,
}

impl Writer {
    pub fn new(who: &str, project: &str) -> Writer {
        Writer {
            who: who.into(),
            project: project.into(),
        }
    }

    fn render(&self, pid: u32) -> String {
        format!("{}\t{}\t{pid}\n", self.who, self.project)
    }

    fn parse(text: &str) -> Option<Writer> {
        let mut parts = text.lines().next()?.split('\t');
        let (who, project) = (parts.next()?, parts.next()?);
        Some(Writer::new(who.trim(), project.trim()))
    }
}

/// The lock itself: taken, or held by another (`None`).
pub trait Mutex: Send + Sync {
    /// Its guard while taken (dropping it releases the lock), `None` while another holds it.
    fn try_lock(&self) -> std::io::Result<Option<Box<dyn Any>>>;

    /// Blocks until the lock is free and takes it: the guard is released when dropped. The
    /// default polls [`try_lock`]; a Windows mutex waits on the object itself, so a holder
    /// that dies wakes it at once with the abandoned mutex.
    fn lock(&self) -> std::io::Result<Box<dyn Any>> {
        loop {
            if let Some(guard) = self.try_lock()? {
                return Ok(guard);
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
}

/// Why the lock was not taken.
#[derive(Debug)]
pub enum Refused {
    /// Another writer holds it: who, when its note says so.
    Busy(Option<Writer>),
    Io(std::io::Error),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::Busy(Some(w)) => write!(f, "wait: {} is writing {}", w.who, w.project),
            Refused::Busy(None) => write!(f, "wait: another program is writing into STEP 7"),
            Refused::Io(e) => write!(f, "the lock of writes into STEP 7: {e}"),
        }
    }
}

impl std::error::Error for Refused {}

pub struct WriteLock {
    mutex: Box<dyn Mutex>,
    note: PathBuf,
}

/// What [`WriteLock::take_or_parent`] found: this process took the lock, or an ancestor holds
/// it and the caller runs under that holder.
#[derive(Debug)]
pub enum Taken {
    /// This process took it: the guard must be kept.
    Owned(Held),
    /// One of the ancestor processes named holds it (the note names it).
    Parent,
}

/// The lock while held: the note goes, then the lock.
pub struct Held {
    note: PathBuf,
    _guard: Box<dyn Any>,
}

impl std::fmt::Debug for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Held({})", self.note.display())
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.note);
    }
}

impl WriteLock {
    pub fn new(mutex: Box<dyn Mutex>, note: PathBuf) -> WriteLock {
        WriteLock { mutex, note }
    }

    /// The lock of this session: `Local\s7daemon-write` with its note in
    /// `%LOCALAPPDATA%\s7daemon\writing.txt` on Windows; a file lock in the temporary folder
    /// elsewhere.
    pub fn system() -> WriteLock {
        #[cfg(windows)]
        {
            let base = std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir);
            WriteLock::new(
                Box::new(NamedMutex::new(r"Local\s7daemon-write")),
                base.join("s7daemon").join("writing.txt"),
            )
        }
        #[cfg(not(windows))]
        {
            let dir = std::env::temp_dir();
            WriteLock::new(
                Box::new(FileLock(dir.join("s7daemon-write.lock"))),
                dir.join("s7daemon-writing.txt"),
            )
        }
    }

    /// Taken for `me`, or refused with who holds it. The guard must be dropped on the thread
    /// that took it: a Windows mutex belongs to its thread.
    pub fn take(&self, me: &Writer) -> Result<Held, Refused> {
        match self.mutex.try_lock().map_err(Refused::Io)? {
            Some(guard) => Ok(self.note_guard(me, guard)),
            None => Err(Refused::Busy(self.holder())),
        }
    }

    /// Taken for `me`, or, when the note names one of `ancestors` as the holder (process ids,
    /// nearest first), [`Taken::Parent`]: the child of a local `sclbench vm import` goes on
    /// under its parent's lock instead of waiting on itself.
    pub fn take_or_parent(&self, me: &Writer, ancestors: &[u32]) -> Result<Taken, Refused> {
        match self.take(me) {
            Ok(held) => Ok(Taken::Owned(held)),
            Err(Refused::Busy(_)) if self.held_by(ancestors) => Ok(Taken::Parent),
            Err(e) => Err(e),
        }
    }

    /// Blocks until the lock is free (a Windows mutex its holder died with is taken as
    /// abandoned), takes it for `me` and returns its guard.
    pub fn take_waiting(&self, me: &Writer) -> Result<Held, Refused> {
        let guard = self.mutex.lock().map_err(Refused::Io)?;
        Ok(self.note_guard(me, guard))
    }

    fn note_guard(&self, me: &Writer, guard: Box<dyn Any>) -> Held {
        if let Some(dir) = self.note.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // the note is a courtesy for the refused: the lock holds without it
        let _ = std::fs::write(&self.note, me.render(std::process::id()));
        Held {
            note: self.note.clone(),
            _guard: guard,
        }
    }

    /// Who the note says holds the lock.
    pub fn holder(&self) -> Option<Writer> {
        Writer::parse(&std::fs::read_to_string(&self.note).ok()?)
    }

    /// The process id the note names as the holder's, when it records one.
    pub fn holder_pid(&self) -> Option<u32> {
        let text = std::fs::read_to_string(&self.note).ok()?;
        text.lines().next()?.split('\t').nth(2)?.trim().parse().ok()
    }

    /// Whether the note names one of `ancestors` (process ids, nearest first) as the holder.
    pub fn held_by(&self, ancestors: &[u32]) -> bool {
        self.holder_pid()
            .is_some_and(|pid| ancestors.contains(&pid))
    }
}

/// This process's parents, nearest first: a child of a lock holder finds it in its chain.
/// Empty when the process table cannot be read.
pub fn parent_pids() -> Vec<u32> {
    #[cfg(windows)]
    {
        win::parent_pids()
    }
    #[cfg(target_os = "linux")]
    {
        let mut out = Vec::new();
        let mut at = std::process::id();
        for _ in 0..64 {
            let Some(parent) = linux_parent(at) else {
                break;
            };
            if parent == 0 || parent == at || out.contains(&parent) {
                break;
            }
            out.push(parent);
            at = parent;
        }
        out
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Vec::new()
    }
}

/// `PPid` of `pid` from `/proc/<pid>/stat` (after the command's parentheses).
#[cfg(target_os = "linux")]
fn linux_parent(pid: u32) -> Option<u32> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rest = text.rsplit_once(')')?.1;
    rest.split_whitespace().nth(1)?.parse().ok()
}

/// A lock file (`File::try_lock`): released when the file closes, the process's end included.
pub struct FileLock(pub PathBuf);

impl Mutex for FileLock {
    fn try_lock(&self) -> std::io::Result<Option<Box<dyn Any>>> {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&self.0)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Box::new(file))),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(e)) => Err(e),
        }
    }
}

#[cfg(windows)]
pub use win::NamedMutex;

#[cfg(windows)]
mod win {
    use super::Mutex;
    use crate::pipe::wide;
    use std::any::Any;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

    /// A named mutex of the session (`Local\…`).
    pub struct NamedMutex(String);

    impl NamedMutex {
        pub fn new(name: &str) -> NamedMutex {
            NamedMutex(name.into())
        }
    }

    /// The mutex owned: released and closed when dropped, on the thread that took it.
    struct Owned(HANDLE);

    impl Drop for Owned {
        fn drop(&mut self) {
            unsafe {
                ReleaseMutex(self.0);
                CloseHandle(self.0);
            }
        }
    }

    impl Mutex for NamedMutex {
        fn try_lock(&self) -> std::io::Result<Option<Box<dyn Any>>> {
            let h = unsafe { CreateMutexW(std::ptr::null(), 0, wide(&self.0).as_ptr()) };
            if h.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            match unsafe { WaitForSingleObject(h, 0) } {
                // abandoned: its holder ended without releasing it; it is ours now
                WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Some(Box::new(Owned(h)))),
                _ => {
                    unsafe { CloseHandle(h) };
                    Ok(None)
                }
            }
        }

        fn lock(&self) -> std::io::Result<Box<dyn Any>> {
            use windows_sys::Win32::System::Threading::INFINITE;
            let h = unsafe { CreateMutexW(std::ptr::null(), 0, wide(&self.0).as_ptr()) };
            if h.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            match unsafe { WaitForSingleObject(h, INFINITE) } {
                // an abandoned mutex is taken as owned: its holder died
                WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Box::new(Owned(h))),
                _ => {
                    let e = std::io::Error::last_os_error();
                    unsafe { CloseHandle(h) };
                    Err(e)
                }
            }
        }
    }

    /// This process's parents, nearest first, from the process snapshot.
    pub fn parent_pids() -> Vec<u32> {
        use std::collections::HashMap;
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        };
        let mut parents = HashMap::<u32, u32>::new();
        // SAFETY: a process snapshot handle is closed before returning; the entry's dwSize is
        // the struct's size as the API requires.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return Vec::new();
            }
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(snap, &mut e) != 0;
            while more {
                parents.insert(e.th32ProcessID, e.th32ParentProcessID);
                more = Process32NextW(snap, &mut e) != 0;
            }
            CloseHandle(snap);
        }
        let mut out = Vec::new();
        let mut at = std::process::id();
        for _ in 0..64 {
            let Some(&parent) = parents.get(&at) else {
                break;
            };
            if parent == 0 || parent == at || out.contains(&parent) {
                break;
            }
            out.push(parent);
            at = parent;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lock in memory: taken while its guard lives.
    #[derive(Default)]
    struct Fake(std::sync::Arc<std::sync::atomic::AtomicBool>);

    struct FakeGuard(std::sync::Arc<std::sync::atomic::AtomicBool>);
    impl Drop for FakeGuard {
        fn drop(&mut self) {
            self.0.store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }

    impl Mutex for Fake {
        fn try_lock(&self) -> std::io::Result<Option<Box<dyn Any>>> {
            let taken = self.0.swap(true, std::sync::atomic::Ordering::SeqCst);
            Ok((!taken).then(|| Box::new(FakeGuard(self.0.clone())) as Box<dyn Any>))
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sclbench-link-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn second_writer_is_told_who_writes() {
        let dir = scratch("fake");
        let state = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let lock = WriteLock::new(Box::new(Fake(state.clone())), dir.join("writing.txt"));
        let other = WriteLock::new(Box::new(Fake(state)), dir.join("writing.txt"));
        let held = lock.take(&Writer::new("s7daemon", "plant")).unwrap();
        let refused = other
            .take(&Writer::new("s7daemon-cli", "plant"))
            .unwrap_err();
        assert_eq!(refused.to_string(), "wait: s7daemon is writing plant");
        drop(held);
        // released: the note is gone with it, the next writer takes the lock
        assert_eq!(other.holder(), None);
        let held = other.take(&Writer::new("s7daemon-cli", "plant_R")).unwrap();
        assert_eq!(lock.holder(), Some(Writer::new("s7daemon-cli", "plant_R")));
        drop(held);
    }

    /// A lock another process always holds.
    struct Never;
    impl Mutex for Never {
        fn try_lock(&self) -> std::io::Result<Option<Box<dyn Any>>> {
            Ok(None)
        }
    }

    #[test]
    fn a_holder_without_a_note_is_named_vaguely() {
        let dir = scratch("note");
        let lock = WriteLock::new(Box::new(Never), dir.join("writing.txt"));
        let refused = lock.take(&Writer::new("s7daemon", "plant")).unwrap_err();
        assert_eq!(
            refused.to_string(),
            "wait: another program is writing into STEP 7"
        );
        // a note in a shape it does not know reads as none
        std::fs::write(dir.join("writing.txt"), "garbage").unwrap();
        assert_eq!(lock.holder(), None);
    }

    #[test]
    fn a_child_of_the_holder_goes_on_under_its_lock() {
        let dir = scratch("parent");
        let state = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let held_lock = WriteLock::new(Box::new(Fake(state.clone())), dir.join("writing.txt"));
        let child_lock = WriteLock::new(Box::new(Fake(state)), dir.join("writing.txt"));
        let _held = held_lock
            .take(&Writer::new("sclbench vm import", "plantimp"))
            .unwrap();
        let pid = std::process::id();
        assert_eq!(held_lock.holder_pid(), Some(pid));
        let child = Writer::new("s7daemon-cli", "plantimp");
        // the holder is the child's ancestor: it goes on, once
        assert!(matches!(
            child_lock.take_or_parent(&child, &[pid]),
            Ok(Taken::Parent)
        ));
        // a call by hand has no writer among its ancestors: refused as before
        let refused = child_lock.take_or_parent(&child, &[pid + 1]).unwrap_err();
        assert_eq!(
            refused.to_string(),
            "wait: sclbench vm import is writing plantimp"
        );
        // also a note from a holder without a pid does not pass
        std::fs::write(dir.join("writing.txt"), "sclbench vm import\tplantimp\n").unwrap();
        assert_eq!(child_lock.holder_pid(), None);
        assert!(!child_lock.held_by(&[pid]));
    }

    #[test]
    fn a_waiting_child_takes_the_lock_once_its_parent_lets_go() {
        let dir = scratch("waiting");
        let state = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let make = || WriteLock::new(Box::new(Fake(state.clone())), dir.join("writing.txt"));
        let parent = make();
        let child = make();
        let held = parent
            .take(&Writer::new("sclbench vm import", "plantimp"))
            .unwrap();
        let (took, took_rx) = std::sync::mpsc::channel();
        let (end, end_rx) = std::sync::mpsc::channel::<()>();
        let waiter = std::thread::spawn(move || {
            let guard = child
                .take_waiting(&Writer::new("s7daemon-cli", "plantimp"))
                .unwrap();
            took.send(()).unwrap();
            let _: () = end_rx.recv().unwrap();
            drop(guard);
        });
        assert_eq!(
            parent.holder(),
            Some(Writer::new("sclbench vm import", "plantimp"))
        );
        // the parent dies (its guard drops, as Windows does when its process ends)
        drop(held);
        took_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        assert_eq!(
            parent.holder(),
            Some(Writer::new("s7daemon-cli", "plantimp"))
        );
        end.send(()).unwrap();
        waiter.join().unwrap();
    }

    #[test]
    fn file_lock_excludes_a_second_holder() {
        let dir = scratch("file");
        let lock = |_: ()| {
            WriteLock::new(
                Box::new(FileLock(dir.join("write.lock"))),
                dir.join("writing.txt"),
            )
        };
        let (a, b) = (lock(()), lock(()));
        let held = a.take(&Writer::new("s7daemon", "plant")).unwrap();
        assert_eq!(
            b.take(&Writer::new("s7daemon-cli", "x"))
                .unwrap_err()
                .to_string(),
            "wait: s7daemon is writing plant"
        );
        drop(held);
        assert!(b.take(&Writer::new("s7daemon-cli", "x")).is_ok());
    }
}
