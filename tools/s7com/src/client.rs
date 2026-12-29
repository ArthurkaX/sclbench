//! The daemon's side: `s7com32.exe` started once, kept for a run, asked command after command.
//!
//! The helper's stdout is read on a thread of its own and handed over line by line, so a call
//! waits with a limit: a modal dialog of SIMATIC Manager or of an editor blocks the COM call it
//! answers, and the helper then says nothing. A call that hears nothing for its limit stops the
//! helper and fails with words for the report; a helper that ends or writes something that is no
//! protocol line fails the call likewise. After such a failure the session takes no command.

use crate::protocol::{
    self, Body, Compiled, Done, EditKind, Editor, Garbled, GeneratedBlock, Hello, Item, Listed,
    Meta, NewSource, OnlineList, OnlineUpload, Op, Opened, Outcome, PlcsimCombo, PlcsimCount,
    PlcsimDiag, PlcsimModule, PlcsimModuleState, PlcsimNames, PlcsimProgram, PlcsimScanMode,
    PlcsimState, PlcsimStopped, PlcsimTemplate, Program, Progress, Reply, Request, SymbolMode,
    SymbolsImported,
};
use serde::de::DeserializeOwned;
use std::fmt;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Why a call has no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The helper did not start.
    Start { exe: String, why: String },
    /// Nothing heard for the limit: the helper was stopped.
    NoAnswer { op: &'static str, waited: Duration },
    /// The helper ended (or closed its output) before it answered.
    Ended { op: &'static str, why: String },
    /// A line that is no answer to this call.
    Garbled { op: &'static str, why: String },
    /// The helper answered `err`: the command failed or was refused, in its words.
    Refused(String),
    /// An earlier failure ended the session.
    Closed(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Start { exe, why } => write!(f, "{exe} did not start: {why}"),
            Error::NoAnswer { op, waited } => write!(
                f,
                "{} gave no answer to {op} in {} s and was stopped: a dialog of SIMATIC Manager or of an editor may be waiting",
                protocol::HELPER_EXE,
                waited.as_secs()
            ),
            Error::Ended { op, why } => {
                write!(f, "{} ended during {op}: {why}", protocol::HELPER_EXE)
            }
            Error::Garbled { op, why } => write!(
                f,
                "{} answered {op} with something else: {why}",
                protocol::HELPER_EXE
            ),
            Error::Refused(why) => f.write_str(why),
            Error::Closed(why) => write!(
                f,
                "the {} session ended earlier: {why}",
                protocol::HELPER_EXE
            ),
        }
    }
}

impl std::error::Error for Error {}

/// How long a call may go without a line from the helper. A `progress` line starts the wait anew.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// A command of one item.
    pub base: Duration,
    /// Added per item of a batch.
    pub per_item: Duration,
    /// A command over the whole project (`generate` of everything, `meta`).
    pub whole: Duration,
}

impl Default for Limits {
    /// As the one-shot helpers were given: 5 min and 5 s an item, an hour for the whole project.
    fn default() -> Limits {
        Limits {
            base: Duration::from_secs(300),
            per_item: Duration::from_secs(5),
            whole: Duration::from_secs(3600),
        }
    }
}

impl Limits {
    pub fn items(&self, n: usize) -> Duration {
        self.base + self.per_item * u32::try_from(n).unwrap_or(u32::MAX)
    }
}

/// The last bytes the helper wrote to stderr, for the words of an `Ended`.
const STDERR_KEPT: usize = 2048;

/// One `s7com32.exe` and its conversation.
pub struct ComSession {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<Option<String>>,
    stderr: Arc<Mutex<Vec<u8>>>,
    stderr_done: Receiver<()>,
    next_id: u64,
    closed: Option<String>,
    limits: Limits,
    on_progress: Option<OnProgress>,
}

type OnProgress = Box<dyn FnMut(&Progress)>;

impl ComSession {
    /// The helper at `exe`, hidden (no console window flashes on Windows).
    pub fn spawn(exe: &Path) -> Result<ComSession, Error> {
        #[cfg(windows)]
        let cmd = {
            use std::os::windows::process::CommandExt as _;
            let mut cmd = Command::new(exe);
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
            cmd
        };
        #[cfg(not(windows))]
        let cmd = Command::new(exe);
        ComSession::start(cmd)
    }

    /// The conversation with the program `cmd` starts (a fake helper in the tests).
    pub fn start(mut cmd: Command) -> Result<ComSession, Error> {
        let exe = cmd.get_program().to_string_lossy().into_owned();
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::Start {
                exe: exe.clone(),
                why: e.to_string(),
            })?;
        let (tx, lines) = channel();
        if let Some(out) = child.stdout.take() {
            std::thread::spawn(move || {
                for line in BufReader::new(out).lines() {
                    let Ok(l) = line else { break };
                    if tx.send(Some(l)).is_err() {
                        break;
                    }
                }
                let _ = tx.send(None);
            });
        }
        let stderr = Arc::new(Mutex::new(Vec::new()));
        let (stderr_done, stderr_finished) = channel();
        if let Some(mut err) = child.stderr.take() {
            let kept = Arc::clone(&stderr);
            // drained all along: a helper writing more than the pipe holds would block otherwise
            std::thread::spawn(move || {
                let mut buf = [0u8; 1024];
                while let Ok(n) = err.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    if let Ok(mut k) = kept.lock() {
                        k.extend_from_slice(&buf[..n]);
                        let cut = k.len().saturating_sub(STDERR_KEPT);
                        k.drain(..cut);
                    }
                }
                let _ = stderr_done.send(());
            });
        } else {
            drop(stderr_done);
        }
        Ok(ComSession {
            stdin: child.stdin.take(),
            child,
            lines,
            stderr,
            stderr_done: stderr_finished,
            next_id: 1,
            closed: None,
            limits: Limits::default(),
            on_progress: None,
        })
    }

    pub fn set_limits(&mut self, limits: Limits) {
        self.limits = limits;
    }

    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Called with each `progress` line of a call, on the caller's thread.
    pub fn on_progress(&mut self, f: impl FnMut(&Progress) + 'static) {
        self.on_progress = Some(Box::new(f));
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Why the session takes no more commands, if it does not.
    pub fn closed(&self) -> Option<&str> {
        self.closed.as_deref()
    }

    /// One command and its answer, read as `T`; `limit`: the longest silence.
    pub fn call<T: DeserializeOwned>(&mut self, op: Op, limit: Duration) -> Result<T, Error> {
        if let Some(why) = &self.closed {
            return Err(Error::Closed(why.clone()));
        }
        let name = op.name();
        let id = self.next_id;
        self.next_id += 1;
        let line = Request { id, op }.encode();
        let sent = match self.stdin.as_mut() {
            Some(s) => writeln!(s, "{line}").and_then(|()| s.flush()),
            None => Err(std::io::Error::other("no input")),
        };
        if let Err(e) = sent {
            let err = Error::Ended {
                op: name,
                why: self.ended_words(&format!("its input is closed ({e})")),
            };
            return Err(self.close(err));
        }
        match self.answer(id, name, limit) {
            Ok(v) => protocol::answer(v).map_err(|e| {
                let err = Error::Garbled {
                    op: name,
                    why: e.to_string(),
                };
                self.close(err)
            }),
            Err(e @ Error::Refused(_)) => Err(e),
            Err(e) => Err(self.close(e)),
        }
    }

    /// The lines up to the answer to `id`: progress handed on, the answer's value or its `err`.
    fn answer(
        &mut self,
        id: u64,
        op: &'static str,
        limit: Duration,
    ) -> Result<serde_json::Value, Error> {
        let mut since = Instant::now();
        loop {
            let wait = limit.saturating_sub(since.elapsed());
            let line = match self.lines.recv_timeout(wait) {
                Ok(Some(line)) => line,
                Ok(None) | Err(RecvTimeoutError::Disconnected) => {
                    return Err(Error::Ended {
                        op,
                        why: self.ended_words("its output closed"),
                    });
                }
                Err(RecvTimeoutError::Timeout) => {
                    let _ = self.child.kill();
                    let _ = self.child.wait();
                    return Err(Error::NoAnswer { op, waited: limit });
                }
            };
            let reply = Reply::decode(&line).map_err(|e: Garbled| Error::Garbled {
                op,
                why: e.to_string(),
            })?;
            if reply.id != id {
                return Err(Error::Garbled {
                    op,
                    why: format!("an answer to request {} while {id} waits: {line}", reply.id),
                });
            }
            match reply.body {
                Body::Ok(v) => return Ok(v),
                Body::Err(why) => return Err(Error::Refused(why)),
                Body::Progress(p) => {
                    if let Some(f) = self.on_progress.as_mut() {
                        f(&p);
                    }
                    since = Instant::now();
                }
            }
        }
    }

    /// The words for a helper that ended: its exit code (waited for briefly) and stderr's tail.
    fn ended_words(&mut self, what: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(2);
        let status = loop {
            match self.child.try_wait() {
                Ok(Some(s)) => break Some(s),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                _ => break None,
            }
        };
        // the stderr reader may still be taking the last bytes: wait for its EOF, bounded
        let _ = self.stderr_done.recv_timeout(Duration::from_secs(2));
        let tail = self
            .stderr
            .lock()
            .map(|b| String::from_utf8_lossy(&b).trim().to_string())
            .unwrap_or_default();
        let code = match status.and_then(|s| s.code()) {
            Some(c) => format!("exit code {c}"),
            None if status.is_some() => "ended by a signal".to_string(),
            None => "still running".to_string(),
        };
        if tail.is_empty() {
            format!("{what}, {code}")
        } else {
            format!("{what}, {code}: {tail}")
        }
    }

    fn close(&mut self, err: Error) -> Error {
        self.closed = Some(err.to_string());
        self.stdin = None;
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        err
    }

    /// `quit` answered and the helper gone (stopped after 5 s otherwise).
    pub fn quit(mut self) {
        self.finish();
    }

    fn finish(&mut self) {
        if self.closed.is_none() {
            let _ = self.call::<serde_json::Value>(Op::Quit, Duration::from_secs(5));
            self.closed = Some("quit".into());
        }
        self.stdin = None;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if matches!(self.child.try_wait(), Ok(Some(_)) | Err(_)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    pub fn hello(&mut self) -> Result<Hello, Error> {
        let limit = self.limits.base;
        let h: Hello = self.call(Op::Hello, limit)?;
        if h.protocol != protocol::PROTOCOL {
            let err = Error::Garbled {
                op: "hello",
                why: format!(
                    "protocol {} where {} is spoken (an older or newer {} beside the exe?)",
                    h.protocol,
                    protocol::PROTOCOL,
                    protocol::HELPER_EXE
                ),
            };
            return Err(self.close(err));
        }
        Ok(h)
    }

    pub fn open(&mut self, project: &str, add: bool) -> Result<Opened, Error> {
        let limit = self.limits.base;
        let op = Op::Open {
            project: project.into(),
            add,
        };
        self.call(op, limit)
    }

    pub fn list_project(&mut self, project: &str) -> Result<Listed, Error> {
        let limit = self.limits.base;
        self.call(
            Op::ListProject {
                project: project.into(),
            },
            limit,
        )
    }

    pub fn meta(&mut self) -> Result<Meta, Error> {
        let limit = self.limits.whole;
        self.call(Op::Meta, limit)
    }

    pub fn generate(
        &mut self,
        only: Option<Vec<Item>>,
        out: &str,
    ) -> Result<protocol::Generated, Error> {
        let limit = match &only {
            Some(items) => self.limits.items(items.len()),
            None => self.limits.whole,
        };
        let op = Op::Generate {
            out: out.into(),
            only,
        };
        self.call(op, limit)
    }

    pub fn write_block(
        &mut self,
        program: &Program,
        block: &str,
        file: &str,
        out: &str,
        precheck: bool,
    ) -> Result<String, Error> {
        let limit = self.limits.items(1);
        let op = Op::WriteBlock {
            program: program.clone(),
            block: block.into(),
            file: file.into(),
            out: out.into(),
            precheck,
        };
        self.call(op, limit)
    }

    pub fn write_source(
        &mut self,
        program: &Program,
        name: &str,
        file: &str,
        out: &str,
    ) -> Result<String, Error> {
        let limit = self.limits.items(1);
        let op = Op::WriteSource {
            program: program.clone(),
            name: name.into(),
            file: file.into(),
            out: out.into(),
        };
        self.call(op, limit)
    }

    pub fn remove_sources(
        &mut self,
        program: &Program,
        names: &[String],
    ) -> Result<Vec<Outcome>, Error> {
        let limit = self.limits.items(names.len());
        let op = Op::RemoveSources {
            program: program.clone(),
            names: names.to_vec(),
        };
        self.call(op, limit)
    }

    pub fn import_symbols(
        &mut self,
        program: &Program,
        file: &str,
        mode: SymbolMode,
        out: &str,
    ) -> Result<SymbolsImported, Error> {
        let limit = self.limits.items(1);
        let op = Op::ImportSymbols {
            program: program.clone(),
            file: file.into(),
            mode,
            out: out.into(),
        };
        self.call(op, limit)
    }

    /// Blocks copied from `from` (the Standard Library when `None`) in one call: the originals
    /// put back after an import, the library's system blocks before it.
    pub fn copy_blocks(
        &mut self,
        program: &Program,
        blocks: &[String],
        from: Option<&str>,
        from_program: Option<&str>,
    ) -> Result<Vec<Outcome>, Error> {
        self.copy_blocks_from(program, blocks, from, from_program, None, None)
    }

    pub fn copy_blocks_from(
        &mut self,
        program: &Program,
        blocks: &[String],
        from: Option<&str>,
        from_program: Option<&str>,
        from_station: Option<&str>,
        from_cpu: Option<&str>,
    ) -> Result<Vec<Outcome>, Error> {
        let limit = self.limits.items(blocks.len());
        let op = Op::CopyBlocks {
            program: program.clone(),
            blocks: blocks.to_vec(),
            from: from.map(str::to_string),
            from_program: from_program.map(str::to_string),
            from_station: from_station.map(str::to_string),
            from_cpu: from_cpu.map(str::to_string),
        };
        self.call(op, limit)
    }

    pub fn add_sources(
        &mut self,
        program: &Program,
        sources: &[NewSource],
    ) -> Result<Vec<Outcome>, Error> {
        let limit = self.limits.items(sources.len());
        let op = Op::AddSources {
            program: program.clone(),
            sources: sources.to_vec(),
        };
        self.call(op, limit)
    }

    /// Sources compiled one after the other, each with its result and error pane.
    pub fn compile_sources(
        &mut self,
        program: &Program,
        names: &[String],
        out: &str,
    ) -> Result<Compiled, Error> {
        let limit = self.limits.items(names.len());
        let op = Op::CompileSources {
            program: program.clone(),
            names: names.to_vec(),
            out: out.into(),
        };
        self.call(op, limit)
    }

    /// Resolves a program by `(station, cpu, name)` against `LogPath` in the open project
    /// (`project` is `None`) or in another project (`project` is `Some`), without writing.
    pub fn resolve_program(
        &mut self,
        project: Option<&str>,
        program: &str,
        station: &str,
        cpu: &str,
    ) -> Result<String, Error> {
        let op = Op::ResolveProgram {
            project: project.map(String::from),
            program: program.into(),
            station: station.into(),
            cpu: cpu.into(),
        };
        self.call(op, self.limits.base)
    }

    pub fn remove_blocks(
        &mut self,
        program: &Program,
        names: &[String],
    ) -> Result<Vec<Outcome>, Error> {
        let limit = self.limits.items(names.len());
        let op = Op::RemoveBlocks {
            program: program.clone(),
            names: names.to_vec(),
        };
        self.call(op, limit)
    }

    /// `GenerateSource` of each block; a block STEP 7 gives no text of is its result.
    pub fn generate_blocks(
        &mut self,
        program: &Program,
        blocks: &[String],
        out: &str,
    ) -> Result<Vec<GeneratedBlock>, Error> {
        let limit = self.limits.items(blocks.len());
        let op = Op::GenerateBlocks {
            program: program.clone(),
            blocks: blocks.to_vec(),
            out: out.into(),
        };
        self.call(op, limit)
    }

    pub fn list_blocks(&mut self, program: &Program) -> Result<Vec<String>, Error> {
        let limit = self.limits.whole;
        let op = Op::ListBlocks {
            program: program.clone(),
        };
        self.call(op, limit)
    }

    /// Removes every `s7sync_` temporary source from every program's Sources folder.
    pub fn clean_temp_sources(&mut self) -> Result<Vec<Outcome>, Error> {
        let limit = self.limits.whole;
        self.call(Op::CleanTempSources, limit)
    }

    pub fn block_info(
        &mut self,
        program: &Program,
        blocks: Option<&[String]>,
    ) -> Result<Vec<protocol::BlockInfo>, Error> {
        let limit = blocks.map_or(self.limits.whole, |b| self.limits.items(b.len()));
        let op = Op::BlockInfo {
            program: program.clone(),
            blocks: blocks.map(<[String]>::to_vec),
        };
        self.call(op, limit)
    }

    /// The CPU's blocks beside the offline project's, read-only (with STEP 7's compare
    /// unless `no_compare`).
    pub fn online_list(
        &mut self,
        program: Option<&Program>,
        no_compare: bool,
        only: &[String],
    ) -> Result<OnlineList, Error> {
        let limit = self.limits.whole;
        let op = Op::OnlineList {
            program: program.cloned(),
            no_compare,
            only: (!only.is_empty()).then(|| only.to_vec()),
        };
        self.call(op, limit)
    }

    /// `Upload(1)` of `blocks` from the CPU into the scratch project `into`.
    pub fn online_upload(
        &mut self,
        program: Option<&Program>,
        blocks: &[String],
        into: &str,
    ) -> Result<OnlineUpload, Error> {
        let limit = self.limits.items(blocks.len());
        let op = Op::OnlineUpload {
            program: program.cloned(),
            blocks: blocks.to_vec(),
            into: into.into(),
        };
        self.call(op, limit)
    }

    /// Stops every PLCSIM (`s7wsvapx.exe`) process of this session by PID.
    pub fn plcsim_stop(&mut self) -> Result<PlcsimStopped, Error> {
        self.call(Op::PlcsimStop, self.limits.base)
    }

    pub fn plcsim_start(&mut self) -> Result<String, Error> {
        self.call(Op::PlcsimStart, self.limits.base)
    }

    pub fn plcsim_connect(&mut self) -> Result<PlcsimState, Error> {
        self.call(Op::PlcsimConnect, self.limits.base)
    }

    pub fn plcsim_set_state(&mut self, state: &str) -> Result<(), Error> {
        let limit = self.limits.base;
        self.call(
            Op::PlcsimSetState {
                state: state.into(),
            },
            limit,
        )
    }

    pub fn plcsim_get_state(&mut self) -> Result<PlcsimState, Error> {
        self.call(Op::PlcsimGetState, self.limits.base)
    }

    pub fn plcsim_set_scan_mode(&mut self, mode: i32) -> Result<PlcsimScanMode, Error> {
        self.call(Op::PlcsimSetScanMode { mode }, self.limits.base)
    }

    pub fn plcsim_combo(&mut self, index: i32) -> Result<PlcsimCombo, Error> {
        self.call(Op::PlcsimCombo { index }, self.limits.base)
    }

    pub fn plcsim_simatic(&mut self) -> Result<String, Error> {
        self.call(Op::PlcsimSimatic, self.limits.base)
    }

    pub fn plcsim_open_project(&mut self, project: &str) -> Result<String, Error> {
        self.call(
            Op::PlcsimOpenProject {
                project: project.into(),
            },
            self.limits.base,
        )
    }

    pub fn plcsim_pick_program(&mut self, program_path: &str) -> Result<PlcsimProgram, Error> {
        self.call(
            Op::PlcsimPickProgram {
                program_path: program_path.into(),
            },
            self.limits.whole,
        )
    }

    pub fn plcsim_template(&mut self, template: &str) -> Result<PlcsimTemplate, Error> {
        let limit = self.limits.whole;
        self.call(
            Op::PlcsimTemplate {
                template: template.into(),
            },
            limit,
        )
    }

    pub fn plcsim_reopen(&mut self) -> Result<(), Error> {
        let limit = self.limits.whole;
        self.call(Op::PlcsimReopen, limit)
    }

    pub fn plcsim_close(&mut self) -> Result<String, Error> {
        self.call(Op::PlcsimClose, self.limits.base)
    }

    pub fn plcsim_module(&mut self) -> Result<PlcsimModule, Error> {
        self.call(Op::PlcsimModule, self.limits.base)
    }

    pub fn plcsim_module_state(&mut self) -> Result<PlcsimModuleState, Error> {
        self.call(Op::PlcsimModuleState, self.limits.base)
    }

    pub fn plcsim_online_blocks(&mut self) -> Result<PlcsimNames, Error> {
        self.call(Op::PlcsimOnlineBlocks, self.limits.base)
    }

    pub fn plcsim_sys_data(&mut self) -> Result<PlcsimCount, Error> {
        self.call(Op::PlcsimSysData, self.limits.items(1024))
    }

    pub fn plcsim_block_names(&mut self) -> Result<PlcsimNames, Error> {
        self.call(Op::PlcsimBlockNames, self.limits.base)
    }

    pub fn plcsim_download(&mut self, block: &str) -> Result<String, Error> {
        let limit = self.limits.base;
        self.call(
            Op::PlcsimDownload {
                block: block.into(),
            },
            limit,
        )
    }

    pub fn plcsim_diag(
        &mut self,
        project: &str,
        program_path: &str,
        out: &str,
    ) -> Result<PlcsimDiag, Error> {
        let limit = self.limits.whole;
        self.call(
            Op::PlcsimDiag {
                project: project.into(),
                program_path: program_path.into(),
                out: out.into(),
            },
            limit,
        )
    }

    pub fn editor_text(&mut self, editor: Editor) -> Result<String, Error> {
        let limit = self.limits.base;
        self.call(Op::EditorText { editor }, limit)
    }

    pub fn stop_editors(&mut self, all: bool) -> Result<Vec<String>, Error> {
        let limit = self.limits.base;
        self.call(Op::StopEditors { all }, limit)
    }

    pub fn edit(&mut self, program: Program, name: &str, kind: EditKind) -> Result<(), Error> {
        let limit = self.limits.base;
        self.call(
            Op::Edit {
                program,
                name: name.to_string(),
                kind,
            },
            limit,
        )
    }
}

impl Drop for ComSession {
    fn drop(&mut self) {
        self.finish();
    }
}

/// The items of a batch answer that failed: `name: why` each, for a report.
pub fn failures(outcomes: &[Outcome]) -> Vec<String> {
    outcomes
        .iter()
        .filter_map(|o| match &o.done {
            Done::Error(e) => Some(format!("{}: {e}", o.name)),
            Done::Ok(_) => None,
        })
        .collect()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A fake helper: `sh` running `body` for each request line, `$id` its number and `$line` it.
    fn fake(body: &str) -> ComSession {
        let script = format!(
            "while IFS= read -r line; do id=$(printf '%s' \"$line\" | sed -n 's/^{{\"id\":\\([0-9]*\\).*/\\1/p'); {body}\ndone"
        );
        let mut cmd = Command::new("sh");
        cmd.args(["-c", &script]);
        let mut s = ComSession::start(cmd).unwrap();
        s.set_limits(Limits {
            base: Duration::from_millis(1500),
            per_item: Duration::from_millis(10),
            whole: Duration::from_millis(1500),
        });
        s
    }

    const SERVER: &str = r#"case "$line" in
  *'"op":"hello"'*) printf '{"id":%s,"ok":{"protocol":2,"version":"t","pointer_bits":32,"os":"6.2"}}\n' "$id";;
  *'"op":"open"'*) printf '{"id":%s,"ok":{"name":"plant","path":"D:\\\\S7\\\\plant","programs":[{"name":"P1","parent":""}],"added":false}}\n' "$id";;
  *'"op":"remove_blocks"'*) printf '{"id":%s,"ok":[{"name":"FC1","ok":"removed"},{"name":"FC2","error":"FC2 not removed: open in an editor?"}]}\n' "$id";;
  *'"op":"generate"'*) for n in 1 2 3; do printf '{"id":%s,"progress":{"phase":"generate","done":%s,"total":3}}\n' "$id" "$n"; sleep 0.8; done
     printf '{"id":%s,"ok":{"programs":[],"blocks":[],"sources":[],"symbols":[]}}\n' "$id";;
  *'"op":"quit"'*) printf '{"id":%s,"ok":"bye"}\n' "$id"; exit 0;;
  *) printf '{"id":%s,"err":"STEP 7 does not list D:\\\\S7\\\\x"}\n' "$id";;
esac"#;

    #[test]
    fn a_conversation() {
        let mut s = fake(SERVER);
        assert_eq!(s.hello().unwrap().os, "6.2");
        let o = s.open(r"D:\S7\plant", false).unwrap();
        assert_eq!((o.name.as_str(), o.programs.len()), ("plant", 1));
        let p = Program {
            name: "P1".into(),
            parent: String::new(),
            station: String::new(),
            cpu: String::new(),
        };
        let r = s.remove_blocks(&p, &["FC1".into(), "FC2".into()]).unwrap();
        assert_eq!(failures(&r), ["FC2: FC2 not removed: open in an editor?"]);
        // a refusal is the command's answer, not the end of the session
        let e = s.list_blocks(&p).unwrap_err();
        assert_eq!(e.to_string(), r"STEP 7 does not list D:\S7\x");
        assert!(s.closed().is_none());
        assert!(s.hello().is_ok());
        s.quit();
    }

    #[test]
    fn progress_is_handed_on_and_keeps_the_call_alive() {
        let mut s = fake(SERVER);
        // three progress lines 0.8 s apart: 2.4 s in all, more than a limit of 2 s of silence, which
        // leaves a loaded machine 1.2 s to deliver a line
        s.set_limits(Limits {
            base: Duration::from_secs(2),
            per_item: Duration::ZERO,
            whole: Duration::from_secs(2),
        });
        let seen = Rc::new(RefCell::new(Vec::new()));
        let into = Rc::clone(&seen);
        s.on_progress(move |p| into.borrow_mut().push((p.done, p.total)));
        let g = s.generate(None, "out").unwrap();
        assert!(g.blocks.is_empty());
        assert_eq!(*seen.borrow(), [(1, 3), (2, 3), (3, 3)]);
    }

    #[test]
    fn silence_stops_the_helper() {
        let mut s = fake("sleep 30");
        s.set_limits(Limits {
            base: Duration::from_millis(300),
            ..s.limits()
        });
        let started = Instant::now();
        let e = s.hello().unwrap_err();
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(matches!(e, Error::NoAnswer { op: "hello", .. }), "{e:?}");
        assert!(e.to_string().contains("a dialog of SIMATIC Manager"), "{e}");
        // the session is over: no second wait
        let again = s.open("x", false).unwrap_err();
        assert!(matches!(again, Error::Closed(_)), "{again:?}");
        assert!(again.to_string().contains("gave no answer to hello"));
    }

    #[test]
    fn a_helper_that_ends_says_how() {
        let mut s = fake("echo 'COM init failed' >&2; exit 3");
        let e = s.hello().unwrap_err();
        let Error::Ended { op, why } = &e else {
            panic!("{e:?}")
        };
        assert_eq!(*op, "hello");
        assert!(why.contains("exit code 3"), "{why}");
        assert!(why.contains("COM init failed"), "{why}");
        assert!(matches!(s.hello(), Err(Error::Closed(_))));
    }

    #[test]
    fn foreign_lines_end_the_session() {
        let table = [
            ("echo 'hello there'", "not a protocol line"),
            (
                r#"printf '{"id":99,"ok":1}\n'"#,
                "an answer to request 99 while 1 waits",
            ),
            (
                r#"printf '{"id":%s,"ok":{"x":1}}\n' "$id""#,
                "missing field",
            ),
        ];
        for (body, words) in table {
            let mut s = fake(body);
            let e = s.hello().unwrap_err();
            assert!(matches!(e, Error::Garbled { .. }), "{body}: {e:?}");
            assert!(e.to_string().contains(words), "{body}: {e}");
            assert!(s.closed().is_some());
        }
    }

    #[test]
    fn another_protocol_is_refused() {
        for bad in [1, 7] {
            let mut s = fake(&format!(
                r#"printf '{{"id":%s,"ok":{{"protocol":{bad},"version":"t","pointer_bits":32,"os":"6.2"}}}}\n' "$id""#
            ));
            let e = s.hello().unwrap_err();
            assert!(
                e.to_string()
                    .contains(&format!("protocol {bad} where {}", protocol::PROTOCOL)),
                "{e}"
            );
        }
    }

    #[test]
    fn a_missing_helper() {
        let e = ComSession::spawn(Path::new("/nonexistent/s7com32.exe"))
            .err()
            .unwrap();
        assert!(matches!(e, Error::Start { .. }), "{e:?}");
        assert!(
            e.to_string()
                .starts_with("/nonexistent/s7com32.exe did not start")
        );
    }

    #[test]
    fn dropped_sessions_say_quit() {
        let dir = std::env::temp_dir().join(format!("s7com-quit-{}", std::process::id()));
        let _ = std::fs::remove_file(&dir);
        {
            let mut s = fake(&format!(
                r#"case "$line" in *'"op":"quit"'*) echo bye > '{}'; printf '{{"id":%s,"ok":"bye"}}\n' "$id"; exit 0;; *) printf '{{"id":%s,"ok":{{"protocol":2,"version":"t","pointer_bits":32,"os":"6.2"}}}}\n' "$id";; esac"#,
                dir.display()
            ));
            s.hello().unwrap();
        }
        assert_eq!(std::fs::read_to_string(&dir).unwrap().trim(), "bye");
        let _ = std::fs::remove_file(&dir);
    }
}
