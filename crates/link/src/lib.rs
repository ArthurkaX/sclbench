//! The channel between sclbench-gui and s7daemon (the tray), and the lock of writes into STEP 7.
//!
//! The tray serves `\\.\pipe\s7daemon-<session>`: the GUI asks it who it is (`hello`), which
//! projects SIMATIC Manager has open (`projects`), to show its quick window (`show`), to tell it
//! when that changes (`subscribe`), and in later rounds to write a build (`write_build`,
//! `cancel`, the events `progress`, `step`, `done`). The other way the tray starts the GUI with
//! `--open`, and a GUI already running takes `open` on `\\.\pipe\sclbench-gui-<session>`. JSON
//! lines over the pipe (`frame`, `msg`); on Linux the same over a Unix socket, which is how both
//! sides are tested.

pub mod client;
pub mod frame;
pub mod lock;
pub mod msg;
#[cfg(windows)]
pub mod pipe;
pub mod server;
pub mod transport;
pub mod words;

#[cfg(all(test, unix))]
mod tests;

pub use client::{Client, Events};
pub use msg::{
    Accepted, Cancel, Choose, Chosen, Event, Finished, Hello, KeepOriginal, Menu, MenuFor,
    MenuKind, MenuLine, MenuReply, Op, Open, PROTO, Program, Progress, Project, Projects, Reply,
    Running, Show, Step, Target, WriteBuild,
};
pub use server::{Handler, Hub, serve, serve_conn};
pub use transport::{Connector, Duplex, Listener};

/// The tray's pipe and app name.
pub const DAEMON: &str = "s7daemon";
/// The GUI's pipe and app name.
pub const GUI: &str = "sclbench-gui";

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    /// Nothing serves (no pipe of that name).
    NotRunning,
    /// The other side ended the connection between two lines.
    Closed,
    /// It ended inside a line, after this many bytes.
    Truncated(usize),
    /// A line longer than `frame::MAX_LINE`.
    TooLong(usize),
    /// A line that is no message of this protocol.
    Message(String),
    /// An op this protocol does not know, in the request `id`.
    UnknownOp {
        id: u64,
        op: String,
    },
    /// The other side refused the op, with its reason.
    Refused(String),
    /// The other side speaks another protocol and this op needs the same one.
    OtherProto(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::NotRunning => write!(f, "not running"),
            Error::Closed => write!(f, "the connection was closed"),
            Error::Truncated(n) => write!(f, "the connection ended inside a line ({n} bytes)"),
            Error::TooLong(n) => write!(f, "a line of more than {n} bytes"),
            Error::Message(why) => write!(f, "{why}"),
            Error::UnknownOp { op, .. } => write!(f, "unknown op {op:?}"),
            Error::Refused(why) | Error::OtherProto(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

/// Why `ours` does not ask `theirs` for a write: `s7daemon 0.2 speaks protocol 0, sclbench-gui
/// 0.3 protocol 1: update both from one pack`.
pub fn mismatch(ours: &Hello, theirs: &Hello) -> String {
    format!(
        "{} {} speaks protocol {}, {} {} protocol {}: update both from one pack",
        theirs.app, theirs.version, theirs.proto, ours.app, ours.version, ours.proto
    )
}
