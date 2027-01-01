//! Spawns `s7tia.exe` and exchanges JSON lines with per-request timeouts.

use crate::step7::tia::protocol::{
    BlockEntry, BlockRename, CreateFileInput, CreateResult, ExportOutcome, HELPER_EXE, Hello,
    ObAttributeInput, PROTOCOL, ProcessInfo, ProgramInfo, Progress, Reply, TagInput,
    TechObjectInput, TechParamInput, TiaError,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);
const EXPORT_TIMEOUT: Duration = Duration::from_secs(600);
const CREATE_TIMEOUT: Duration = Duration::from_secs(900);

pub struct TiaClient {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<Result<String, String>>,
    next_id: u64,
    timeout: Duration,
}

impl TiaClient {
    pub fn helper_beside_exe() -> Result<PathBuf, TiaError> {
        let exe = std::env::current_exe()
            .map_err(|e| TiaError::HelperMissing(format!("cannot locate current exe: {e}")))?;
        let dir = exe
            .parent()
            .ok_or_else(|| TiaError::HelperMissing("current exe has no parent dir".into()))?;
        let path = dir.join(HELPER_EXE);
        if !path.is_file() {
            return Err(TiaError::HelperMissing(path.display().to_string()));
        }
        Ok(path)
    }

    pub fn spawn_beside_exe() -> Result<TiaClient, TiaError> {
        let path = Self::helper_beside_exe()?;
        Self::spawn(&path, &[])
    }

    pub fn spawn(program: &Path, args: &[&str]) -> Result<TiaClient, TiaError> {
        if !program.is_file() {
            return Err(TiaError::HelperMissing(program.display().to_string()));
        }
        let mut command = Command::new(program);
        command
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: it would cover TIA's permission dialog
        }
        let mut child = command
            .spawn()
            .map_err(|e| TiaError::Other(format!("failed to start {}: {e}", program.display())))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| TiaError::Other("failed to open helper stdin".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| TiaError::Other("failed to open helper stdout".into()))?;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                match line {
                    Ok(l) => {
                        if tx.send(Ok(l)).is_err() {
                            return;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(e.to_string()));
                        return;
                    }
                }
            }
        });
        let mut client = TiaClient {
            child,
            stdin: Some(stdin),
            lines: rx,
            next_id: 1,
            timeout: DEFAULT_TIMEOUT,
        };
        let hello = client.hello()?;
        if hello.protocol != PROTOCOL {
            return Err(TiaError::Other(format!(
                "s7tia protocol mismatch: expected {PROTOCOL}, got {}",
                hello.protocol
            )));
        }
        Ok(client)
    }

    pub fn set_timeout(&mut self, timeout: Duration) {
        self.timeout = timeout;
    }

    pub fn hello(&mut self) -> Result<Hello, TiaError> {
        self.call(json!({"op": "hello"}), Some(self.timeout), &mut |_| {})
    }

    pub fn processes(&mut self) -> Result<Vec<ProcessInfo>, TiaError> {
        self.call(json!({"op": "processes"}), Some(self.timeout), &mut |_| {})
    }

    /// Waits for the user's permission dialog without a short timeout.
    pub fn attach(&mut self, pid: u32) -> Result<(), TiaError> {
        let _: Value = self.call(json!({"op": "attach", "pid": pid}), None, &mut |_| {})?;
        Ok(())
    }

    pub fn programs(&mut self) -> Result<Vec<ProgramInfo>, TiaError> {
        self.call(json!({"op": "programs"}), Some(self.timeout), &mut |_| {})
    }

    pub fn blocks(&mut self, program: &str) -> Result<Vec<BlockEntry>, TiaError> {
        self.call(
            json!({"op": "blocks", "program": program}),
            Some(self.timeout),
            &mut |_| {},
        )
    }

    pub fn export(
        &mut self,
        program: &str,
        names: &[String],
        dir: &str,
        on_progress: &mut dyn FnMut(&Progress),
    ) -> Result<Vec<ExportOutcome>, TiaError> {
        self.call(
            json!({"op": "export", "program": program, "names": names, "dir": dir}),
            Some(EXPORT_TIMEOUT),
            on_progress,
        )
    }

    pub fn create(
        &mut self,
        dir: &str,
        name: &str,
        device: &str,
        files: &[CreateFileInput],
        on_progress: &mut dyn FnMut(&Progress),
    ) -> Result<CreateResult, TiaError> {
        self.create_with_tags(dir, name, device, files, &[], &[], on_progress)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_with_tags(
        &mut self,
        dir: &str,
        name: &str,
        device: &str,
        files: &[CreateFileInput],
        tags: &[TagInput],
        renames: &[BlockRename],
        on_progress: &mut dyn FnMut(&Progress),
    ) -> Result<CreateResult, TiaError> {
        self.create_with_objects(dir, name, device, files, tags, renames, &[], on_progress)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_with_objects(
        &mut self,
        dir: &str,
        name: &str,
        device: &str,
        files: &[CreateFileInput],
        tags: &[TagInput],
        renames: &[BlockRename],
        tech_objects: &[TechObjectInput],
        on_progress: &mut dyn FnMut(&Progress),
    ) -> Result<CreateResult, TiaError> {
        self.create_with_ob_attributes(
            dir,
            name,
            device,
            files,
            tags,
            renames,
            tech_objects,
            &[],
            on_progress,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_with_ob_attributes(
        &mut self,
        dir: &str,
        name: &str,
        device: &str,
        files: &[CreateFileInput],
        tags: &[TagInput],
        renames: &[BlockRename],
        tech_objects: &[TechObjectInput],
        ob_attributes: &[ObAttributeInput],
        on_progress: &mut dyn FnMut(&Progress),
    ) -> Result<CreateResult, TiaError> {
        self.create_with_tech_params(
            dir,
            name,
            device,
            files,
            tags,
            renames,
            tech_objects,
            ob_attributes,
            &[],
            on_progress,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_with_tech_params(
        &mut self,
        dir: &str,
        name: &str,
        device: &str,
        files: &[CreateFileInput],
        tags: &[TagInput],
        renames: &[BlockRename],
        tech_objects: &[TechObjectInput],
        ob_attributes: &[ObAttributeInput],
        tech_params: &[TechParamInput],
        on_progress: &mut dyn FnMut(&Progress),
    ) -> Result<CreateResult, TiaError> {
        let mut req = json!({
            "op": "create",
            "dir": dir,
            "name": name,
            "device": device,
            "files": files,
            "tags": tags,
            "renames": renames,
        });
        if !tech_objects.is_empty() {
            req["tech_objects"] = json!(tech_objects);
        }
        if !ob_attributes.is_empty() {
            req["ob_attributes"] = json!(ob_attributes);
        }
        if !tech_params.is_empty() {
            req["tech_params"] = json!(tech_params);
        }
        self.call(req, Some(CREATE_TIMEOUT), on_progress)
    }

    pub fn quit(&mut self) {
        let _ = self.call::<Value>(
            json!({"op": "quit"}),
            Some(Duration::from_secs(5)),
            &mut |_| {},
        );
    }

    fn call<T: DeserializeOwned>(
        &mut self,
        mut req: Value,
        timeout: Option<Duration>,
        on_progress: &mut dyn FnMut(&Progress),
    ) -> Result<T, TiaError> {
        let id = self.next_id;
        self.next_id += 1;
        req.as_object_mut()
            .ok_or_else(|| TiaError::Other("request must be JSON object".into()))?
            .insert("id".into(), json!(id));
        let line = serde_json::to_string(&req)
            .map_err(|e| TiaError::Other(format!("encode request: {e}")))?;
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| TiaError::Other("helper stdin closed".into()))?;
        writeln!(stdin, "{line}")
            .and_then(|_| stdin.flush())
            .map_err(|e| TiaError::Other(format!("helper closed pipe: {e}")))?;

        loop {
            let raw = match timeout {
                Some(dur) => self.lines.recv_timeout(dur).map_err(|e| match e {
                    RecvTimeoutError::Timeout => {
                        TiaError::Other(format!("s7tia timed out after {} s", dur.as_secs()))
                    }
                    RecvTimeoutError::Disconnected => {
                        TiaError::Other("s7tia ended without replying".into())
                    }
                })?,
                None => self
                    .lines
                    .recv()
                    .map_err(|_| TiaError::Other("s7tia ended without replying".into()))?,
            }
            .map_err(|e| TiaError::Other(format!("read from s7tia: {e}")))?;

            let reply: Reply = serde_json::from_str(&raw)
                .map_err(|e| TiaError::Other(format!("bad JSON from s7tia: {e} ({raw})")))?;
            if reply.id != id {
                continue;
            }
            if let Some(p) = &reply.progress {
                on_progress(p);
                continue;
            }
            if let Some(err) = reply.err {
                return Err(TiaError::from_wire_err(&err));
            }
            let val = reply.ok.unwrap_or(Value::Null);
            return serde_json::from_value(val)
                .map_err(|e| TiaError::Other(format!("unexpected s7tia reply shape: {e}")));
        }
    }
}

impl Drop for TiaClient {
    fn drop(&mut self) {
        self.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
