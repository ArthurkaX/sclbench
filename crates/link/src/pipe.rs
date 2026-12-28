//! The session's named pipe (`\\.\pipe\<app>-<session id>`): pipes are named machine-wide, the
//! session id keeps each user's session to its own. Remote clients are rejected
//! (`PIPE_REJECT_REMOTE_CLIENTS`) and the DACL lets only the user who made it in; the first
//! instance is made with `FILE_FLAG_FIRST_PIPE_INSTANCE`, so a pipe of that name made before by
//! anyone else is an error at the start, not a channel to a stranger. A client opens it with
//! identification only (`SECURITY_IDENTIFICATION`): the serving side cannot act as the client.

use crate::Error;
use crate::transport::{Connector, Duplex, Listener};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::fs::OpenOptionsExt as _;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::sync::Mutex;
use std::time::Duration;
use windows_sys::Win32::Foundation::{
    ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GetLastError,
    HANDLE, INVALID_HANDLE_VALUE, LocalFree, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FlushFileBuffers, PIPE_ACCESS_DUPLEX,
    ReadFile, SECURITY_IDENTIFICATION, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, WaitNamedPipeW,
};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, GetCurrentProcessId, INFINITE, OpenProcessToken,
    WaitForSingleObject,
};

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// The Terminal Services session of this process (0 when it cannot be read).
pub fn session_id() -> u32 {
    let mut id = 0;
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut id) };
    id
}

/// `\\.\pipe\<app>-<session id>`.
pub fn name(app: &str) -> String {
    format!(r"\\.\pipe\{app}-{}", session_id())
}

/// The client's side of a pipe.
pub struct PipeConnector {
    pub name: String,
}

impl PipeConnector {
    pub fn of(app: &str) -> PipeConnector {
        PipeConnector { name: name(app) }
    }

    fn open(&self) -> std::io::Result<PipeClient> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .security_qos_flags(SECURITY_IDENTIFICATION)
            .custom_flags(FILE_FLAG_OVERLAPPED)
            .open(&self.name)?;
        PipeClient::new(file)
    }

    fn open_within(&self, wait: Duration) -> Result<Box<dyn Duplex>, Error> {
        let opened = match self.open() {
            // every instance is serving a client: wait for one to be free, once
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => {
                let ms = wait.as_millis().clamp(1, u32::MAX as u128) as u32;
                unsafe { WaitNamedPipeW(wide(&self.name).as_ptr(), ms) };
                self.open()
            }
            other => other,
        };
        match opened {
            Ok(c) => Ok(Box::new(c)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(Error::NotRunning),
            Err(e) => Err(e.into()),
        }
    }
}

impl Connector for PipeConnector {
    fn connect(&self) -> Result<Box<dyn Duplex>, Error> {
        self.open_within(Duration::from_millis(2000))
    }

    fn connect_within(&self, limit: Duration) -> Result<Box<dyn Duplex>, Error> {
        self.open_within(limit)
    }
}

/// The client's side of a pipe, opened overlapped so each read and write can wait with a limit:
/// a peer that holds it open without answering cannot strand the thread.
struct PipeClient {
    file: File,
    event: OwnedHandle,
    timeout: Option<Duration>,
}

impl PipeClient {
    fn new(file: File) -> std::io::Result<PipeClient> {
        let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
        if event.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        Ok(PipeClient {
            file,
            event: unsafe { OwnedHandle::from_raw_handle(event as _) },
            timeout: None,
        })
    }

    fn transfer(&mut self, buf: *mut u8, len: usize, writing: bool) -> std::io::Result<usize> {
        if len == 0 {
            return Ok(0);
        }
        let len = len.min(u32::MAX as usize) as u32;
        let handle = self.file.as_raw_handle();
        let mut ov = OVERLAPPED {
            hEvent: self.event.as_raw_handle(),
            ..Default::default()
        };
        let ok = unsafe {
            if writing {
                WriteFile(handle, buf, len, std::ptr::null_mut(), &mut ov)
            } else {
                ReadFile(handle, buf, len, std::ptr::null_mut(), &mut ov)
            }
        };
        if ok != 0 {
            let mut done = 0u32;
            if unsafe { GetOverlappedResult(handle, &ov, &mut done, 0) } != 0 {
                return Ok(done as usize);
            }
            return Ok(ov.InternalHigh);
        }
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
            if !writing && err.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) {
                return Ok(0);
            }
            return Err(err);
        }
        let wait_ms = match self.timeout {
            Some(timeout) => timeout.as_millis().min(u32::MAX as u128) as u32,
            None => INFINITE,
        };
        let waited = unsafe { WaitForSingleObject(self.event.as_raw_handle(), wait_ms) };
        if waited == WAIT_TIMEOUT {
            unsafe { CancelIoEx(handle, &ov) };
            let mut done = 0u32;
            unsafe { GetOverlappedResult(handle, &ov, &mut done, 1) };
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "the connection timed out",
            ));
        }
        if waited != WAIT_OBJECT_0 {
            let err = std::io::Error::last_os_error();
            // the system writes into `ov` and `buf` until the cancelled call has ended
            let mut done = 0u32;
            unsafe { CancelIoEx(handle, &ov) };
            unsafe { GetOverlappedResult(handle, &ov, &mut done, 1) };
            return Err(err);
        }
        let mut done = 0u32;
        if unsafe { GetOverlappedResult(handle, &ov, &mut done, 0) } != 0 {
            return Ok(done as usize);
        }
        let err = std::io::Error::last_os_error();
        if !writing && err.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) {
            return Ok(0);
        }
        Err(err)
    }
}

impl Read for PipeClient {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.transfer(buf.as_mut_ptr(), buf.len(), false)
    }
}

impl Write for PipeClient {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.transfer(buf.as_ptr() as *mut u8, buf.len(), true)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Duplex for PipeClient {
    fn set_timeout(&mut self, timeout: Option<Duration>) -> std::io::Result<()> {
        self.timeout = timeout;
        Ok(())
    }
}

/// A security descriptor made by `ConvertStringSecurityDescriptorToSecurityDescriptorW`, freed
/// with it.
struct Descriptor(PSECURITY_DESCRIPTOR);

// the descriptor is only read (by CreateNamedPipeW), from whichever thread accepts
unsafe impl Send for Descriptor {}

impl Drop for Descriptor {
    fn drop(&mut self) {
        unsafe { LocalFree(self.0) };
    }
}

/// The SID of the process's user, as text (`S-1-5-21-…`).
fn user_sid() -> Result<String, Error> {
    let last = || Error::Io(std::io::Error::last_os_error());
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(last());
        }
        let token = OwnedHandle::from_raw_handle(token);
        let mut len = 0u32;
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            std::ptr::null_mut(),
            0,
            &mut len,
        );
        // u64 words: TOKEN_USER holds pointers, the buffer must be aligned for them
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buf.as_mut_ptr().cast(),
            len,
            &mut len,
        ) == 0
        {
            return Err(last());
        }
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut text: *mut u16 = std::ptr::null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut text) == 0 {
            return Err(last());
        }
        let n = (0..).take_while(|&i| *text.add(i) != 0).count();
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
        LocalFree(text.cast());
        Ok(sid)
    }
}

/// A DACL with one entry: the process's user, all rights; inherited ones dropped (`P`).
fn only_this_user() -> Result<Descriptor, Error> {
    let sddl = wide(&format!("D:P(A;;GA;;;{})", user_sid()?));
    let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    let ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &mut sd,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(Error::Io(std::io::Error::last_os_error()));
    }
    Ok(Descriptor(sd))
}

/// The serving side: an instance always waits for the next client.
pub struct PipeListener {
    name: Vec<u16>,
    dacl: Descriptor,
    /// The instance the next `accept` waits on.
    waiting: Mutex<Option<OwnedHandle>>,
}

impl PipeListener {
    /// The pipe `\\.\pipe\<app>-<session id>`; an error when another process holds that name.
    pub fn bind(app: &str) -> Result<PipeListener, Error> {
        let listener = PipeListener {
            name: wide(&name(app)),
            dacl: only_this_user()?,
            waiting: Mutex::new(None),
        };
        let first = listener.instance(true)?;
        *listener.waiting.lock().unwrap_or_else(|p| p.into_inner()) = Some(first);
        Ok(listener)
    }

    fn instance(&self, first: bool) -> Result<OwnedHandle, Error> {
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.dacl.0,
            bInheritHandle: 0,
        };
        let open = PIPE_ACCESS_DUPLEX
            | if first {
                FILE_FLAG_FIRST_PIPE_INSTANCE
            } else {
                0
            };
        let h = unsafe {
            CreateNamedPipeW(
                self.name.as_ptr(),
                open,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                64 << 10,
                64 << 10,
                0,
                &sa,
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(Error::Io(std::io::Error::last_os_error()));
        }
        Ok(unsafe { OwnedHandle::from_raw_handle(h) })
    }
}

impl Listener for PipeListener {
    fn accept(&self) -> Result<Box<dyn Duplex>, Error> {
        let taken = self
            .waiting
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        let h = match taken {
            Some(h) => h,
            None => self.instance(false)?,
        };
        let ok = unsafe { ConnectNamedPipe(h.as_raw_handle(), std::ptr::null_mut()) } != 0;
        if !ok && unsafe { GetLastError() } != ERROR_PIPE_CONNECTED {
            return Err(Error::Io(std::io::Error::last_os_error()));
        }
        // the next client finds an instance while this one is served
        if let Ok(next) = self.instance(false) {
            *self.waiting.lock().unwrap_or_else(|p| p.into_inner()) = Some(next);
        }
        Ok(Box::new(Served(File::from(h))))
    }
}

/// A served connection: what was written is read by the client before the instance closes
/// (closing without a flush may drop an answer not yet read).
struct Served(File);

impl Read for Served {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        // std reads ERROR_BROKEN_PIPE (the client closed its end) as the stream's end
        self.0.read(buf)
    }
}

impl Write for Served {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        unsafe { FlushFileBuffers(self.0.as_raw_handle()) };
    }
}

impl Duplex for Served {}

/// Lets process `pid` bring a window to the front: Windows gives that only to the program the
/// user touched last, which is the asking side (a click in the GUI, the daemon's hotkey).
pub fn let_take_foreground(pid: u32) {
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(pid) };
}

/// The session's one instance of a program: a named mutex held until the process ends. `false`
/// when another process of the session holds it already.
pub fn first_instance(mutex: &str) -> bool {
    use windows_sys::Win32::Foundation::ERROR_ALREADY_EXISTS;
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let name = wide(mutex);
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if handle.is_null() {
        // no mutex to be had (a name another kind of object holds): run, as without the check
        return true;
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        drop(unsafe { OwnedHandle::from_raw_handle(handle) });
        return false;
    }
    // held for the process's life: the handle closes when it ends
    std::mem::forget(unsafe { OwnedHandle::from_raw_handle(handle) });
    true
}
