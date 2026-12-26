//! The way in (SPEC gint 3.1): `sclbench-gui --open PATH [BLOCK]` (what s7daemon's row 9 starts),
//! and one GUI per session on Windows: the mutex `Local\sclbench-gui` tells a second start that
//! one runs, which hands its `open` over `\\.\pipe\sclbench-gui-<session>` and ends. The running
//! one takes `open` and nothing else on that pipe.

use sclbench_link::{Client, Connector, Handler, Hello, Listener, Op, Open, Reply};
use std::ffi::OsString;
use std::path::PathBuf;

/// What the command line asks to open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Launch {
    pub path: Option<PathBuf>,
    pub block: Option<String>,
}

/// `[--open] [PATH [BLOCK]]`.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Launch, String> {
    let mut args = args.into_iter().peekable();
    let flagged = args.next_if(|a| a == "--open").is_some();
    let path = args.next().map(PathBuf::from);
    if flagged && path.is_none() {
        return Err("--open: the path of a .sclb or of a STEP 7 project folder is missing".into());
    }
    let block = args.next().map(|b| b.to_string_lossy().into_owned());
    if let Some(extra) = args.next() {
        return Err(format!(
            "{}: one PATH and one BLOCK at most (sclbench-gui [--open] PATH [BLOCK])",
            extra.to_string_lossy()
        ));
    }
    Ok(Launch { path, block })
}

/// The GUI that runs takes `launch`, and may come to the front (this start is the user's).
pub fn hand_over(connector: &dyn Connector, me: Hello, launch: &Launch) -> Result<(), String> {
    let mut client = Client::connect(connector, me).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    sclbench_link::pipe::let_take_foreground(client.peer.pid);
    let open = Open {
        path: launch
            .path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned()),
        block: launch.block.clone(),
    };
    client
        .call(Op::Open(open))
        .map(drop)
        .map_err(|e| e.to_string())
}

/// The running GUI's side of its pipe: each `open` to the window, through `to_window`.
pub struct Opens {
    pub to_window: async_channel::Sender<Launch>,
}

impl Handler for Opens {
    fn hello(&self) -> Hello {
        super::me()
    }

    fn call(&self, op: &Op) -> Result<Reply, String> {
        match op {
            Op::Open(open) => {
                let launch = Launch {
                    path: open.path.as_ref().map(PathBuf::from),
                    block: open.block.clone(),
                };
                self.to_window
                    .try_send(launch)
                    .map(|()| Reply::Done)
                    .map_err(|_| "sclbench-gui is closing".into())
            }
            other => Err(format!("{}: sclbench-gui takes only open", other.name())),
        }
    }
}

/// This start is the session's first GUI (always where there is no single instance, Linux).
pub fn first() -> bool {
    #[cfg(windows)]
    return sclbench_link::pipe::first_instance(r"Local\sclbench-gui");
    #[cfg(not(windows))]
    true
}

/// The first GUI's pipe, as a second start reaches it; none off Windows.
fn connector() -> Option<Box<dyn Connector>> {
    #[cfg(windows)]
    return Some(Box::new(sclbench_link::pipe::PipeConnector::of(
        sclbench_link::GUI,
    )));
    #[cfg(not(windows))]
    None
}

/// The first GUI's pipe, served; none off Windows.
fn listener() -> Option<Box<dyn Listener + Send>> {
    #[cfg(windows)]
    return match sclbench_link::pipe::PipeListener::bind(sclbench_link::GUI) {
        Ok(listener) => Some(Box::new(listener)),
        Err(e) => {
            eprintln!("{}: {e}", sclbench_link::pipe::name(sclbench_link::GUI));
            None
        }
    };
    #[cfg(not(windows))]
    None
}

/// A second start: its `launch` handed to the first GUI. `true`: taken, this one ends.
pub fn handed_over(launch: &Launch) -> bool {
    let Some(connector) = connector() else {
        return false;
    };
    match hand_over(&*connector, super::me(), launch) {
        Ok(()) => true,
        // the first one is still starting, or hangs: this window opens beside it
        Err(e) => {
            eprintln!("the sclbench-gui running did not take it: {e}");
            false
        }
    }
}

/// The pipe of the first GUI served on a thread of its own; its opens come out of the receiver.
pub fn serve() -> Option<async_channel::Receiver<Launch>> {
    let listener = listener()?;
    let (to_window, opens) = async_channel::unbounded();
    let handler = std::sync::Arc::new(Opens { to_window });
    let hub = std::sync::Arc::new(sclbench_link::Hub::default());
    std::thread::spawn(move || sclbench_link::serve(&*listener, handler, hub));
    Some(opens)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<OsString> {
        line.split_whitespace().map(OsString::from).collect()
    }

    #[test]
    fn command_lines() {
        let launch = |path: Option<&str>, block: Option<&str>| Launch {
            path: path.map(PathBuf::from),
            block: block.map(str::to_owned),
        };
        let table = [
            ("", launch(None, None)),
            ("plant.sclb", launch(Some("plant.sclb"), None)),
            ("plant.sclb FB10", launch(Some("plant.sclb"), Some("FB10"))),
            ("--open plant.sclb", launch(Some("plant.sclb"), None)),
            (
                "--open D:/S7/plant FC3",
                launch(Some("D:/S7/plant"), Some("FC3")),
            ),
        ];
        for (line, want) in table {
            assert_eq!(parse(args(line)), Ok(want), "{line}");
        }
        assert!(parse(args("--open")).is_err());
        assert!(parse(args("a b c")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_second_start_hands_its_open_over() {
        use sclbench_link::GUI;
        use sclbench_link::transport::{SocketConnector, SocketListener};
        use std::sync::Arc;
        let dir = std::env::temp_dir().join(format!("sclbench-gui-gate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("gui.sock");
        let _ = std::fs::remove_file(&path);
        let listener = SocketListener::bind(&path).unwrap();
        let (to_window, opens) = async_channel::unbounded();
        let handler = Arc::new(Opens { to_window });
        let hub = Arc::new(sclbench_link::Hub::default());
        std::thread::spawn(move || sclbench_link::serve(&listener, handler, hub));

        let connector = SocketConnector(path.clone());
        let me = Hello::new(GUI, "0.3.0", 0);
        let launch = Launch {
            path: Some(PathBuf::from("D:/S7/plant.sclb")),
            block: Some("FB110".into()),
        };
        hand_over(&connector, me.clone(), &launch).unwrap();
        assert_eq!(opens.recv_blocking().unwrap(), launch);
        // a start without a path only brings the window to the front
        hand_over(&connector, me.clone(), &Launch::default()).unwrap();
        assert_eq!(opens.recv_blocking().unwrap(), Launch::default());
        // the pipe takes nothing but open
        let mut client = Client::connect(&connector, me).unwrap();
        let refused = client.call(Op::Projects).unwrap_err().to_string();
        assert_eq!(refused, "projects: sclbench-gui takes only open");
        // nothing serves: the second start opens its own window
        let none = SocketConnector(dir.join("none.sock"));
        assert!(hand_over(&none, Hello::new(GUI, "0.3.0", 0), &launch).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
