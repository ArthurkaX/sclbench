//! The guest as the host sees it: PowerShell run through the QEMU guest agent (`virsh
//! qemu-agent-command`, `guest-exec` and `guest-exec-status`), its output decoded from the guest's
//! console code page. The guest agent runs in session 0, so STEP 7's COM never runs from here: a
//! scheduled task of the interactive user starts it (see `job`).

use super::config::VmConfig;
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Output {
    pub exit: i64,
    pub out: String,
}

/// What a step needs of the guest; tests give it a scripted one.
pub trait Guest {
    fn exec(&self, script: &str, timeout: Duration) -> Result<Output, String>;
}

pub fn base64_decode(text: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
    {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err(format!("not base64: byte {c}")),
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(bytes)
}

pub fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |acc, (i, b)| acc | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..4 {
            match i <= chunk.len() {
                true => out.push(TABLE[(n >> (18 - 6 * i) & 63) as usize] as char),
                false => out.push('='),
            }
        }
    }
    out
}

/// The `guest-exec` request for `powershell -Command script`.
pub fn exec_request(script: &str) -> String {
    serde_json::json!({"execute": "guest-exec", "arguments": {
        "path": "powershell.exe",
        "arg": ["-NoProfile", "-NonInteractive", "-Command", script],
        "capture-output": true}})
    .to_string()
}

pub fn status_request(pid: i64) -> String {
    serde_json::json!({"execute": "guest-exec-status", "arguments": {"pid": pid}}).to_string()
}

pub fn parse_pid(reply: &str) -> Result<i64, String> {
    let v: serde_json::Value = serde_json::from_str(reply).map_err(|e| format!("reply: {e}"))?;
    v["return"]["pid"]
        .as_i64()
        .ok_or_else(|| format!("no pid in the agent's reply: {reply}"))
}

/// `Some(output)` once the command has exited, `None` while it runs.
pub fn parse_status(reply: &str, codepage: &str) -> Result<Option<Output>, String> {
    let v: serde_json::Value = serde_json::from_str(reply).map_err(|e| format!("reply: {e}"))?;
    let r = &v["return"];
    if r["exited"].as_bool() != Some(true) {
        return Ok(None);
    }
    let encoding = super::config::encoding(codepage)?;
    let mut out = String::new();
    for key in ["out-data", "err-data"] {
        if let Some(data) = r[key].as_str() {
            out.push_str(&encoding.decode(&base64_decode(data)?).0);
        }
    }
    Ok(Some(Output {
        exit: r["exitcode"].as_i64().unwrap_or(-1),
        out,
    }))
}

/// Whether qemu-ga kept only part of an exited command's output (`out-truncated`,
/// `err-truncated`: past `GUEST_EXEC_MAX_OUTPUT`).
fn truncated(reply: &str) -> bool {
    let v: serde_json::Value = serde_json::from_str(reply).unwrap_or_default();
    ["out-truncated", "err-truncated"]
        .iter()
        .any(|key| v["return"][key].as_bool() == Some(true))
}

/// The last 200 characters of an output, for an error.
fn tail(text: &str) -> &str {
    let text = text.trim_end();
    let from = text.char_indices().rev().nth(199).map_or(0, |(at, _)| at);
    &text[from..]
}

/// Why a request to the guest agent got no reply.
#[derive(Debug, Clone, PartialEq)]
pub enum CallError {
    /// The agent answered with an error of its own (libvirt: "unable to execute QEMU agent
    /// command"): it runs, the request was refused, e.g. a `guest-exec-status` of a pid it no
    /// longer holds.
    Refused(String),
    /// No answer: the agent or the VM is down.
    Down(String),
}

impl CallError {
    fn text(self) -> String {
        match self {
            CallError::Refused(e) => format!("the guest agent refused the request: {e}"),
            CallError::Down(e) => format!("{DOWN}\nvirsh: {e}"),
        }
    }
}

/// One request to the guest agent and its reply; tests give it a scripted one.
pub trait Agent {
    fn call(&self, request: &str) -> Result<String, CallError>;
}

/// How often a command's status is asked for, how many answers of other commands one exec takes
/// before giving up, and how long a command given up on has to be stopped and then to report.
pub struct Polling {
    pub interval: Duration,
    pub foreign_limit: usize,
    pub stop: Duration,
    pub reap: Duration,
}

const POLLING: Polling = Polling {
    interval: Duration::from_millis(500),
    foreign_limit: 16,
    stop: Duration::from_secs(30),
    reap: Duration::from_secs(15),
};

/// The line the command prints first, so that its status can be told from another command's.
///
/// qemu-ga (qga/commands.c) keeps every `guest-exec`'s status in a list until a
/// `guest-exec-status` reports it exited, finds a status by the first entry with that numeric
/// pid, and on Windows that pid is `GetProcessId`, which Windows hands out again soon. A status
/// left unfetched (a call that timed out on our side, a host command interrupted) is therefore
/// what a later command with the same pid is answered with: 12-07 a kill answered "" and then
/// the `schtasks /Query` output of an earlier `vm status`; each such answer leaves the new
/// command's own status unfetched in turn. Fetching the old status reaps it, so the next ask
/// for the pid gets ours. libvirt itself syncs the channel (`guest-sync`) before every command,
/// so a stale reply on the wire is not the cause.
pub fn marker(nonce: &str) -> String {
    format!("sclb-exec-{nonce}")
}

/// The script with the marker written first, straight to stdout (`[Console]::Out` and not the
/// pipeline, so the formatting of the script's own output is not changed).
pub fn tagged(script: &str, marker: &str) -> String {
    format!("[Console]::Out.WriteLine('{marker}'); {script}")
}

/// The command's own output without the marker line, or the output as it came when it lacks the
/// marker (another command's, or ours when PowerShell did not run the first statement).
pub fn untagged(mut out: Output, marker: &str) -> Result<Output, Output> {
    let Some(at) = out.out.find(marker) else {
        return Err(out);
    };
    let mut end = at + marker.len();
    for eol in ["\r\n", "\n"] {
        if out.out[end..].starts_with(eol) {
            end += eol.len();
            break;
        }
    }
    out.out.replace_range(at..end, "");
    Ok(out)
}

/// A nonce no earlier command of this or another host process printed: the per-process random
/// keys of the standard hasher over the time and a counter.
pub fn nonce() -> String {
    use std::hash::{BuildHasher, Hasher};
    static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
    );
    h.write_u32(std::process::id());
    format!("{:016x}", h.finish())
}

/// A command started in the guest: the pid its status is asked by, and the marker that tells the
/// status from another command's.
struct Started {
    pid: i64,
    marker: String,
}

fn start(agent: &dyn Agent, script: &str, nonce: &str) -> Result<Started, String> {
    let marker = marker(nonce);
    let request = exec_request(&tagged(script, &marker));
    let pid = parse_pid(&agent.call(&request).map_err(CallError::text)?)?;
    Ok(Started { pid, marker })
}

/// How waiting for a status ended, when the agent kept answering.
enum Waited {
    Done(Output),
    /// Gave up with the status still in the agent's list; the text says why.
    GivenUp(String),
}

/// Waits for the command's own status: an exited status without the marker is another command's
/// (now reaped), and the pid is asked for again. When the agent then holds no status for the
/// pid, the one without the marker may have been ours (PowerShell that cannot parse the script
/// runs no statement of it) or another host process's, whose look reaped ours as not its own
/// (two `sclbench vm` at once, a pid handed out again in between): never taken for this
/// command's answer, the command fails with it.
fn await_status(
    agent: &dyn Agent,
    command: &Started,
    timeout: Duration,
    codepage: &str,
    polling: &Polling,
) -> Result<Waited, String> {
    let pid = command.pid;
    let deadline = Instant::now() + timeout;
    let mut unmarked: Option<Output> = None;
    let mut foreign = 0;
    // after another command's status the pid is asked again even past the deadline (bounded by
    // `foreign_limit`): ours may have ended meanwhile, and its status is the next one
    while Instant::now() < deadline || unmarked.is_some() {
        let reply = match (agent.call(&status_request(pid)), unmarked.take()) {
            (Ok(reply), _) => reply,
            (Err(CallError::Refused(_)), Some(last)) => return Err(unclaimed(pid, &last)),
            (Err(e), _) => return Err(e.text()),
        };
        let Some(out) = parse_status(&reply, codepage)? else {
            std::thread::sleep(polling.interval);
            continue;
        };
        match untagged(out, &command.marker) {
            Ok(ours) if truncated(&reply) => {
                return Err(format!(
                    "the guest agent cut the command's output at its limit (16 MiB a stream): \
                     exit {}, {} characters kept, ending: {}",
                    ours.exit,
                    ours.out.len(),
                    tail(&ours.out)
                ));
            }
            Ok(ours) => return Ok(Waited::Done(ours)),
            Err(other) => {
                foreign += 1;
                if foreign > polling.foreign_limit {
                    return Ok(Waited::GivenUp(format!(
                        "the guest agent answered pid {pid} with {foreign} outputs, none of this command"
                    )));
                }
                eprintln!(
                    "guest: pid {pid} was answered with an output not of this command (exit {}, {} characters: \
                     an earlier command's status left unfetched); asking again",
                    other.exit,
                    other.out.len()
                );
                unmarked = Some(other);
            }
        }
    }
    Ok(Waited::GivenUp(format!(
        "guest command timed out after {} s",
        timeout.as_secs()
    )))
}

fn unclaimed(pid: i64, last: &Output) -> String {
    format!(
        "the guest agent holds no status of pid {pid} any more, and the last it gave was without \
         this command's marker (PowerShell could not parse the script, or another command's): \
         exit {}: {}",
        last.exit,
        last.out.trim()
    )
}

/// Stops the process of a command given up on and everything it started. The pid alone is not
/// enough: a process that has ended leaves its number to another one, so only a process whose
/// command line holds the command's marker is stopped (never the stopping shell itself, whose
/// command line holds it too). No double quotes: the text goes through the agent's command line.
fn stop_script(command: &Started) -> String {
    let Started { pid, marker } = command;
    format!(
        "if ($PID -ne {pid} -and (Get-CimInstance Win32_Process -Filter 'ProcessId={pid}' | \
         Where-Object {{ $_.CommandLine -like '*{marker}*' }})) {{ taskkill.exe /F /T /PID {pid} 2>&1 | Out-Null; \
         if ($LASTEXITCODE -eq 0) {{ 'stopped' }} else {{ 'taskkill exit ' + $LASTEXITCODE }} }} else {{ 'gone' }}"
    )
}

/// Stops a command given up on and fetches its status, so that qemu-ga drops it instead of
/// answering a later command with the same pid with it. Returns what became of it, for the
/// error text. Bounded: neither the stop nor the fetch is itself stopped or retried.
fn reap(agent: &dyn Agent, command: &Started, codepage: &str, polling: &Polling) -> String {
    let pid = command.pid;
    let stopped =
        start(agent, &stop_script(command), &nonce()).and_then(|kill| {
            match await_status(agent, &kill, polling.stop, codepage, polling)? {
                Waited::Done(out) => Ok(out.out.trim().to_string()),
                Waited::GivenUp(why) => Err(why),
            }
        });
    let stopped = match stopped.as_deref() {
        Ok("stopped") => format!("its process {pid} was stopped"),
        Ok("gone") => format!("its process {pid} was no longer running"),
        Ok(other) => format!("its process {pid} was not stopped ({other})"),
        Err(e) => format!("its process {pid} could not be stopped ({e})"),
    };
    match fetch_status(agent, command, codepage, polling) {
        Ok(()) => format!("{stopped}, its status fetched"),
        Err(why) => format!("{stopped}, its status stays in the guest agent ({why})"),
    }
}

/// `Ok` once the agent holds the command's status no longer: it was reported exited here, or
/// the agent knows no such pid.
fn fetch_status(
    agent: &dyn Agent,
    command: &Started,
    codepage: &str,
    polling: &Polling,
) -> Result<(), String> {
    let deadline = Instant::now() + polling.reap;
    loop {
        match agent.call(&status_request(command.pid)) {
            Ok(reply) => match parse_status(&reply, codepage)? {
                Some(out) if untagged(out.clone(), &command.marker).is_ok() => return Ok(()),
                // another command's, now reaped: ask again at once
                Some(_) => {}
                None => std::thread::sleep(polling.interval),
            },
            Err(CallError::Refused(_)) => return Ok(()),
            Err(e) => return Err(e.text()),
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "not reported ended in {} s",
                polling.reap.as_secs()
            ));
        }
    }
}

/// Runs `script` through `guest-exec` and waits for its output. A command given up on (the time
/// limit, too many answers of other commands) is stopped and its status fetched (see [`marker`]).
/// An agent that stops answering is not asked again.
pub fn exec_on(
    agent: &dyn Agent,
    script: &str,
    timeout: Duration,
    codepage: &str,
    nonce: &str,
    polling: &Polling,
) -> Result<Output, String> {
    let agent = &Answering {
        agent,
        silent: std::cell::RefCell::new(None),
    };
    let command = start(agent, script, nonce)?;
    match await_status(agent, &command, timeout, codepage, polling)? {
        Waited::Done(out) => Ok(out),
        Waited::GivenUp(why) => Err(format!(
            "{why}; {}",
            reap(agent, &command, codepage, polling)
        )),
    }
}

/// The agent until it fails to answer once: then every later request of the same exec gets that
/// answer without a call (the reap's stop and fetch would each wait out virsh's timeout again).
struct Answering<'a> {
    agent: &'a dyn Agent,
    silent: std::cell::RefCell<Option<String>>,
}

impl Agent for Answering<'_> {
    fn call(&self, request: &str) -> Result<String, CallError> {
        if let Some(e) = self.silent.borrow().as_ref() {
            return Err(CallError::Down(format!("{e} (not asked again)")));
        }
        let reply = self.agent.call(request);
        if let Err(CallError::Down(e)) = &reply {
            *self.silent.borrow_mut() = Some(e.clone());
        }
        reply
    }
}

pub struct Virsh<'a> {
    pub config: &'a VmConfig,
}

const DOWN: &str =
    "the guest agent does not answer: the VM has to be restarted by the user (not waiting)";

/// virsh's stderr for an error the agent itself answered (libvirt's `qemuAgentCheckError`).
fn call_error(stderr: &str) -> CallError {
    match stderr.contains("unable to execute QEMU agent command") {
        true => CallError::Refused(stderr.to_string()),
        false => CallError::Down(stderr.to_string()),
    }
}

impl Agent for Virsh<'_> {
    fn call(&self, request: &str) -> Result<String, CallError> {
        let out = Command::new("virsh")
            .args([
                "-c",
                &self.config.connect,
                "qemu-agent-command",
                "--timeout",
                "30",
            ])
            .args([&self.config.domain, request])
            .output()
            .map_err(|e| CallError::Down(e.to_string()))?;
        match out.status.success() {
            true => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
            false => Err(call_error(String::from_utf8_lossy(&out.stderr).trim())),
        }
    }
}

impl Virsh<'_> {
    pub fn ping(&self) -> Result<(), String> {
        self.call(r#"{"execute":"guest-ping"}"#)
            .map(|_| ())
            .map_err(CallError::text)
    }
}

impl Guest for Virsh<'_> {
    fn exec(&self, script: &str, timeout: Duration) -> Result<Output, String> {
        exec_on(
            self,
            script,
            timeout,
            &self.config.codepage,
            &nonce(),
            &POLLING,
        )
    }
}

/// A PowerShell single-quoted string; a line break cannot be quoted this way and is refused.
pub fn quote(text: &str) -> Result<String, String> {
    if text.chars().any(char::is_control) {
        return Err(format!(
            "{text:?}: control characters cannot go into a guest command"
        ));
    }
    Ok(format!("'{}'", text.replace('\'', "''")))
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::cell::RefCell;

    /// Answers each `exec` from a script of replies and keeps the commands it was given.
    pub struct Scripted {
        pub replies: RefCell<std::collections::VecDeque<Result<Output, String>>>,
        pub seen: RefCell<Vec<String>>,
    }

    pub fn scripted(replies: Vec<Result<Output, String>>) -> Scripted {
        Scripted {
            replies: RefCell::new(replies.into()),
            seen: RefCell::default(),
        }
    }

    pub fn ok(text: &str) -> Result<Output, String> {
        Ok(Output {
            exit: 0,
            out: text.into(),
        })
    }

    impl Guest for Scripted {
        fn exec(&self, script: &str, _: Duration) -> Result<Output, String> {
            self.seen.borrow_mut().push(script.to_string());
            self.replies
                .borrow_mut()
                .pop_front()
                .unwrap_or_else(|| Err("script ran out".into()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    #[test]
    fn base64_roundtrip_known() {
        assert_eq!(base64_decode("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(base64_decode("aGk=\n").unwrap(), b"hi");
        assert!(base64_decode("a*b").is_err());
    }

    #[test]
    fn request_and_replies() {
        let r = exec_request("Get-Date");
        assert!(r.contains("guest-exec") && r.contains("Get-Date") && r.contains("capture-output"));
        assert_eq!(parse_pid(r#"{"return":{"pid":42}}"#).unwrap(), 42);
        assert!(parse_pid("{}").is_err());
        assert_eq!(
            parse_status(r#"{"return":{"exited":false}}"#, "ibm866").unwrap(),
            None
        );
        // "ok" then a cp866 Cyrillic small "a" (0xA0) on stderr
        let done = r#"{"return":{"exited":true,"exitcode":3,"out-data":"b2s=","err-data":"oA=="}}"#;
        let o = parse_status(done, "ibm866").unwrap().unwrap();
        assert_eq!((o.exit, o.out.as_str()), (3, "ok\u{430}"));
    }

    #[test]
    fn a_code_page_encoding_rs_does_not_know_is_an_error_not_cp866() {
        // cp437 and cp850 (an English or Western guest's OEM page) are no WHATWG labels: read as
        // cp866 every byte above 0x7F would come out Cyrillic
        let done = r#"{"return":{"exited":true,"exitcode":0,"out-data":"gQ=="}}"#;
        let e = parse_status(done, "cp437").unwrap_err();
        assert!(e.contains("cp437"), "{e}");
        assert_eq!(parse_status(done, "cp866").unwrap().unwrap().out, "\u{411}");
    }

    #[test]
    fn quoting() {
        assert_eq!(quote(r"C:\a b\it's").unwrap(), r"'C:\a b\it''s'");
        assert!(quote("a\nb").is_err());
    }

    #[test]
    fn base64_known() {
        for (plain, coded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
        ] {
            assert_eq!(base64_encode(plain.as_bytes()), coded);
            assert_eq!(base64_decode(coded).unwrap(), plain.as_bytes());
        }
    }

    #[test]
    fn base64_of_the_tests_decodes() {
        for text in ["", "a", "ab", "abc", "abcd", "sclb-exec-1\r\n2\r\n"] {
            assert_eq!(
                base64_decode(&base64_encode(text.as_bytes())).unwrap(),
                text.as_bytes()
            );
        }
    }

    /// qemu-ga's exec bookkeeping as qga/commands.c has it: statuses in a list in the order the
    /// commands started, found by the first entry with the pid, removed only when reported
    /// exited. A command "runs" at once: its output is the marker it writes first (when it got
    /// one) and the answer given to the fake. With `hangs` the first command stays running until
    /// a later one stops it (`taskkill`), when `killable`.
    struct Qga {
        statuses: RefCell<Vec<(i64, Option<String>)>>,
        pids: RefCell<VecDeque<i64>>,
        answer: String,
        requests: RefCell<Vec<String>>,
        hangs: bool,
        killable: bool,
        running: std::cell::Cell<Option<i64>>,
        execs: std::cell::Cell<usize>,
    }

    fn qga(stale: &[(i64, &str)], pids: &[i64], answer: &str) -> Qga {
        Qga {
            statuses: RefCell::new(
                stale
                    .iter()
                    .map(|(pid, out)| (*pid, Some(out.to_string())))
                    .collect(),
            ),
            pids: RefCell::new(pids.iter().copied().collect()),
            answer: answer.into(),
            requests: RefCell::default(),
            hangs: false,
            killable: true,
            running: Default::default(),
            execs: Default::default(),
        }
    }

    impl Agent for Qga {
        fn call(&self, request: &str) -> Result<String, CallError> {
            self.requests.borrow_mut().push(request.into());
            let v: serde_json::Value = serde_json::from_str(request).unwrap();
            match v["execute"].as_str().unwrap() {
                "guest-exec" => {
                    let script = v["arguments"]["arg"][3].as_str().unwrap();
                    let marker = script
                        .strip_prefix("[Console]::Out.WriteLine('")
                        .and_then(|rest| rest.split_once("')"))
                        .map(|(m, _)| format!("{m}\r\n"))
                        .unwrap_or_default();
                    let pid = self.pids.borrow_mut().pop_front().unwrap();
                    let first = self.execs.replace(self.execs.get() + 1) == 0;
                    let mut answer = self.answer.clone();
                    if self.hangs && first {
                        self.running.set(Some(pid));
                    }
                    if let Some((_, rest)) = script.split_once("taskkill.exe /F /T /PID ") {
                        let target = rest.split(' ').next().unwrap().parse::<i64>().unwrap();
                        answer = match (self.running.get() == Some(target), self.killable) {
                            (true, true) => "stopped\r\n".into(),
                            (true, false) => "taskkill exit 1\r\n".into(),
                            (false, _) => "gone\r\n".into(),
                        };
                        if self.killable {
                            self.running.set(None);
                        }
                    }
                    let out = format!("{marker}{answer}");
                    self.statuses.borrow_mut().push((pid, Some(out)));
                    Ok(format!(r#"{{"return":{{"pid":{pid}}}}}"#))
                }
                "guest-exec-status" => {
                    let pid = v["arguments"]["pid"].as_i64().unwrap();
                    let mut statuses = self.statuses.borrow_mut();
                    let Some(at) = statuses.iter().position(|(p, _)| *p == pid) else {
                        return Err(CallError::Refused(
                            "error: internal error: unable to execute QEMU agent command \
                             'guest-exec-status': PID does not exist"
                                .into(),
                        ));
                    };
                    // the running command is the first one with its pid in these tests
                    if self.running.get() == Some(pid) {
                        return Ok(r#"{"return":{"exited":false}}"#.into());
                    }
                    let out = statuses.remove(at).1.unwrap();
                    Ok(format!(
                        r#"{{"return":{{"exited":true,"exitcode":0,"out-data":"{}"}}}}"#,
                        base64_encode(out.as_bytes())
                    ))
                }
                other => panic!("{other}"),
            }
        }
    }

    const FAST: Polling = Polling {
        interval: Duration::from_millis(1),
        foreign_limit: 3,
        stop: Duration::from_millis(200),
        reap: Duration::from_millis(30),
    };

    fn timed_out(agent: &dyn Agent) -> String {
        let timeout = Duration::from_millis(30);
        exec_on(agent, "Start-Sleep 99", timeout, "ibm866", "slow", &FAST).unwrap_err()
    }

    fn hanging(pids: &[i64]) -> Qga {
        Qga {
            hangs: true,
            ..qga(&[], pids, "")
        }
    }

    #[test]
    fn a_command_that_times_out_is_stopped_and_its_status_fetched() {
        let agent = hanging(&[70, 71]);
        let e = timed_out(&agent);
        assert!(
            e.contains("timed out") && e.contains("process 70 was stopped, its status fetched"),
            "{e}"
        );
        assert!(agent.statuses.borrow().is_empty());
        let requests = agent.requests.borrow();
        let stop = requests
            .iter()
            .find(|r| r.contains("taskkill.exe"))
            .unwrap();
        // only the process that is still this command, never the stopping shell
        assert!(
            stop.contains("$PID -ne 70")
                && stop.contains("ProcessId=70")
                && stop.contains("-like '*sclb-exec-slow*'"),
            "{stop}"
        );
    }

    #[test]
    fn a_command_that_ended_at_the_deadline_is_not_stopped_but_reaped() {
        let agent = qga(&[], &[70, 71], "late\r\n");
        let e = exec_on(&agent, "x", Duration::ZERO, "ibm866", "n", &FAST).unwrap_err();
        assert!(
            e.contains("process 70 was no longer running, its status fetched"),
            "{e}"
        );
        assert!(agent.statuses.borrow().is_empty());
    }

    #[test]
    fn a_command_that_cannot_be_stopped_is_reported_as_left() {
        let agent = Qga {
            killable: false,
            ..hanging(&[70, 71])
        };
        let e = timed_out(&agent);
        assert!(
            e.contains("not stopped (taskkill exit 1)") && e.contains("stays in the guest agent"),
            "{e}"
        );
        assert_eq!(agent.statuses.borrow().len(), 1);
    }

    #[test]
    fn an_agent_gone_while_reaping_ends_it() {
        let running = || Ok(r#"{"return":{"exited":false}}"#.to_string());
        let down = || Err(CallError::Down("gone".into()));
        // one call that gets no answer: the status is not asked for after it (each costs virsh's
        // 30 s, and an agent that stops answering is not asked again)
        let agent = scripted(vec![
            Ok(r#"{"return":{"pid":5}}"#.to_string()),
            running(),
            down(),
        ]);
        let e = exec_on(
            &agent,
            "x",
            Duration::from_micros(500),
            "ibm866",
            "n",
            &FAST,
        )
        .unwrap_err();
        assert!(
            e.contains("could not be stopped") && e.contains("stays in the guest agent"),
            "{e}"
        );
        assert!(agent.0.borrow().is_empty());
    }

    fn run(agent: &dyn Agent, nonce: &str) -> Result<Output, String> {
        exec_on(
            agent,
            "$p.Count",
            Duration::from_secs(5),
            "ibm866",
            nonce,
            &FAST,
        )
    }

    /// 12-07: `vm smoke`'s kill answered the `schtasks /Query` of an earlier `vm status`.
    const SCHTASKS: &str = "\r\nFolder: \\\r\nHostName:      WIN-TIA\r\nTaskName:      \\sclbimp\r\n\
                            Next Run Time: N/A\r\nStatus:        Ready\r\nLogon Mode:    Interactive only\r\n";

    #[test]
    fn a_status_left_by_an_earlier_command_with_the_same_pid_is_reaped_and_skipped() {
        let agent = qga(&[(1234, SCHTASKS)], &[1234], "0\r\n");
        let out = run(&agent, "n1").unwrap();
        assert_eq!(out.out, "0\r\n");
        assert!(agent.statuses.borrow().is_empty(), "both statuses reaped");
        let requests = agent.requests.borrow();
        assert_eq!(requests.len(), 3);
        assert!(requests[0].contains("sclb-exec-n1") && requests[0].contains("$p.Count"));
    }

    #[test]
    fn a_left_status_answered_at_the_deadline_does_not_hide_the_commands_own() {
        // the answer of the earlier command comes when the time is up; ours has ended meanwhile
        // and is the next status of the pid: it is asked for, not given up on
        struct Slow(Qga);
        impl Agent for Slow {
            fn call(&self, request: &str) -> Result<String, CallError> {
                std::thread::sleep(Duration::from_millis(20));
                self.0.call(request)
            }
        }
        let agent = Slow(qga(&[(1234, SCHTASKS)], &[1234, 1235], "0\r\n"));
        let out = exec_on(
            &agent,
            "$p.Count",
            Duration::from_millis(10),
            "ibm866",
            "n8",
            &FAST,
        )
        .unwrap();
        assert_eq!(out.out, "0\r\n");
    }

    #[test]
    fn an_empty_left_status_and_several_of_one_pid_are_skipped_too() {
        // the first failure answered "": an empty output (e.g. `schtasks /End ... | Out-Null`)
        let agent = qga(&[(8, ""), (12, "x"), (8, SCHTASKS)], &[8], "2\r\n");
        assert_eq!(run(&agent, "n2").unwrap().out, "2\r\n");
        assert_eq!(
            agent.statuses.borrow().as_slice(),
            &[(12, Some("x".into()))]
        );
    }

    #[test]
    fn the_kill_reads_its_own_count_past_a_left_status() {
        struct Shell(Qga);
        impl Guest for Shell {
            fn exec(&self, script: &str, timeout: Duration) -> Result<Output, String> {
                exec_on(&self.0, script, timeout, "ibm866", &nonce(), &FAST)
            }
        }
        let shell = Shell(qga(&[(40, SCHTASKS)], &[40], "3\r\n"));
        assert_eq!(super::super::hygiene::kill_processes(&shell).unwrap(), 3);
    }

    #[test]
    fn without_the_marker_and_no_status_left_the_output_is_an_error_that_shows_it() {
        // PowerShell that does not run the first statement (a script it cannot parse) prints
        // no marker; the agent then holds nothing more for the pid
        let agent = Scripted(RefCell::new(
            vec![
                Ok(r#"{"return":{"pid":5}}"#.to_string()),
                Ok(r#"{"return":{"exited":false}}"#.to_string()),
                Ok(r#"{"return":{"exited":true,"exitcode":1,"err-data":"cGFyc2U="}}"#.into()),
                Err(CallError::Refused("PID does not exist".into())),
            ]
            .into(),
        ));
        let e = run(&agent, "n3").unwrap_err();
        assert!(
            e.contains("exit 1: parse") && e.contains("could not parse"),
            "{e}"
        );
    }

    #[test]
    fn an_output_without_the_marker_is_never_taken_for_this_commands() {
        // Another host process (`vm status` beside a `vm import`'s watch) whose command ended
        // with the pid our command then got: each process reaps the other's status as not its
        // own, and the agent holds nothing more for the pid. The output last seen is the other
        // command's: it must not come back as this command's answer.
        let foreign = format!(
            r#"{{"return":{{"exited":true,"exitcode":0,"out-data":"{}"}}}}"#,
            base64_encode(b"3\r\n")
        );
        let agent = scripted(vec![
            Ok(r#"{"return":{"pid":5}}"#.to_string()),
            Ok(foreign),
            Err(CallError::Refused("PID does not exist".into())),
        ]);
        let e = run(&agent, "n6").unwrap_err();
        assert!(
            e.contains("without this command's marker") && e.contains('3'),
            "{e}"
        );
    }

    #[test]
    fn an_output_the_agent_cut_short_is_an_error() {
        // qemu-ga keeps at most 16 MiB of each stream (GUEST_EXEC_MAX_OUTPUT) and says so
        let cut = format!(
            r#"{{"return":{{"exited":true,"exitcode":0,"out-data":"{}","out-truncated":true}}}}"#,
            base64_encode(b"sclb-exec-n7\r\npart")
        );
        let agent = scripted(vec![Ok(r#"{"return":{"pid":5}}"#.to_string()), Ok(cut)]);
        let e = run(&agent, "n7").unwrap_err();
        assert!(e.contains("cut") && e.contains("part"), "{e}");
    }

    struct Scripted(RefCell<VecDeque<Result<String, CallError>>>);

    impl Agent for Scripted {
        fn call(&self, request: &str) -> Result<String, CallError> {
            let reply = self.0.borrow_mut().pop_front();
            reply.unwrap_or_else(|| panic!("asked past the script: {request}"))
        }
    }

    fn scripted(replies: Vec<Result<String, CallError>>) -> Scripted {
        Scripted(RefCell::new(replies.into()))
    }

    #[test]
    fn a_refusal_or_no_answer_is_an_error() {
        let pid = || Ok(r#"{"return":{"pid":5}}"#.to_string());
        let refused = scripted(vec![pid(), Err(CallError::Refused("gone".into()))]);
        let e = run(&refused, "n4").unwrap_err();
        assert!(e.contains("refused") && e.contains("gone"), "{e}");
        let down = scripted(vec![pid(), Err(CallError::Down("timeout".into()))]);
        let e = run(&down, "n4").unwrap_err();
        assert!(e.starts_with(DOWN) && e.contains("timeout"), "{e}");
        // a refusal after an exit that was not ours and an own running status: an error
        let later = scripted(vec![
            pid(),
            Ok(format!(
                r#"{{"return":{{"exited":true,"out-data":"{}"}}}}"#,
                base64_encode(b"old")
            )),
            Ok(r#"{"return":{"exited":false}}"#.to_string()),
            Err(CallError::Refused("gone".into())),
        ]);
        assert!(run(&later, "n4").unwrap_err().contains("refused"));
    }

    #[test]
    fn endless_foreign_outputs_and_a_command_that_never_ends_are_errors() {
        let stale: Vec<(i64, &str)> = (0..5).map(|_| (9, "old")).collect();
        let agent = qga(&stale, &[9, 10], "x");
        let e = run(&agent, "n5").unwrap_err();
        assert!(
            e.contains("none of this command") && e.contains("its status fetched"),
            "{e}"
        );
        assert!(agent.statuses.borrow().is_empty(), "ours reaped too");
        let running = scripted(
            std::iter::once(Ok(r#"{"return":{"pid":5}}"#.to_string()))
                .chain((0..10_000).map(|_| Ok(r#"{"return":{"exited":false}}"#.to_string())))
                .collect(),
        );
        let e = exec_on(
            &running,
            "x",
            Duration::from_millis(30),
            "ibm866",
            "n",
            &FAST,
        );
        assert!(e.unwrap_err().contains("timed out"));
    }

    #[test]
    fn the_marker_line_is_taken_out_wherever_it_is() {
        let out = |text: &str| Output {
            exit: 0,
            out: text.into(),
        };
        let m = marker("ab");
        assert_eq!(
            tagged("Get-Date", &m),
            "[Console]::Out.WriteLine('sclb-exec-ab'); Get-Date"
        );
        assert_eq!(
            untagged(out("sclb-exec-ab\r\nx\r\n"), &m).unwrap().out,
            "x\r\n"
        );
        assert_eq!(untagged(out("a\nsclb-exec-ab\nb"), &m).unwrap().out, "a\nb");
        assert_eq!(untagged(out("sclb-exec-ab"), &m).unwrap().out, "");
        assert!(untagged(out("sclb-exec-a\r\n"), &m).is_err());
        assert_ne!(nonce(), nonce());
    }

    /// The stop script is PowerShell, which the fake agent does not run: this one asks the VM
    /// of the settings (`cargo test ... -- --ignored --nocapture in_the_vm`).
    #[test]
    #[ignore = "needs the VM of vm.toml"]
    fn in_the_vm_a_timed_out_command_and_its_child_are_stopped() {
        let config = super::super::config::load(None).unwrap();
        let virsh = Virsh { config: &config };
        let e = virsh
            .exec("ping.exe -n 600 127.0.0.1", Duration::from_secs(5))
            .unwrap_err();
        println!("{e}");
        assert!(e.contains("was stopped, its status fetched"), "{e}");
        let left = virsh
            .exec(
                "@(Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -like '*-n 600 127.0.0.1*' \
                 -and $_.ProcessId -ne $PID }).Count",
                Duration::from_secs(60),
            )
            .unwrap();
        assert_eq!(left.out.trim(), "0");
    }

    #[test]
    fn virsh_errors_tell_a_refusal_from_a_dead_agent() {
        assert!(matches!(
            call_error(
                "error: internal error: unable to execute QEMU agent command 'guest-exec-status': Invalid parameter 'pid'"
            ),
            CallError::Refused(_)
        ));
        assert!(matches!(
            call_error("error: Guest agent is not responding: QEMU guest agent is not connected"),
            CallError::Down(_)
        ));
    }
}
