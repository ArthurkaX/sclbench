//! What the messages go over: on Windows the session's named pipe (`pipe`), elsewhere a Unix
//! socket, which the tests of both sides use (the same code over another stream).

use crate::Error;
use std::io::{Read, Write};
use std::time::Duration;

/// One connection, both ways. A connection whose peer may hold it without answering bounds its
/// reads and writes with `set_timeout`; one that cannot reports an error.
pub trait Duplex: Read + Write + Send {
    /// Bound each blocking read and write, or unbounded with `None`.
    fn set_timeout(&mut self, _timeout: Option<Duration>) -> std::io::Result<()> {
        Ok(())
    }
}

/// The asking side's way to the serving side.
pub trait Connector: Send + Sync {
    /// A new connection; `Error::NotRunning` when nothing serves.
    fn connect(&self) -> Result<Box<dyn Duplex>, Error>;

    /// A new connection within `limit`, when the transport can bound its wait.
    fn connect_within(&self, _limit: Duration) -> Result<Box<dyn Duplex>, Error> {
        self.connect()
    }
}

/// The serving side: one connection per `accept`.
pub trait Listener: Send {
    fn accept(&self) -> Result<Box<dyn Duplex>, Error>;
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;

    /// A Unix socket's path: the tests' stand-in for the pipe.
    pub struct SocketConnector(pub PathBuf);

    impl Connector for SocketConnector {
        fn connect(&self) -> Result<Box<dyn Duplex>, Error> {
            match UnixStream::connect(&self.0) {
                Ok(s) => Ok(Box::new(s)),
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
                    ) =>
                {
                    Err(Error::NotRunning)
                }
                Err(e) => Err(e.into()),
            }
        }
    }

    pub struct SocketListener(pub UnixListener);

    impl SocketListener {
        pub fn bind(path: &std::path::Path) -> Result<SocketListener, Error> {
            Ok(SocketListener(UnixListener::bind(path)?))
        }
    }

    impl Listener for SocketListener {
        fn accept(&self) -> Result<Box<dyn Duplex>, Error> {
            let (s, _) = self.0.accept()?;
            Ok(Box::new(s))
        }
    }
}

#[cfg(unix)]
impl Duplex for std::os::unix::net::UnixStream {
    fn set_timeout(&mut self, timeout: Option<Duration>) -> std::io::Result<()> {
        self.set_read_timeout(timeout)?;
        self.set_write_timeout(timeout)
    }
}

#[cfg(unix)]
pub use unix::{SocketConnector, SocketListener};
