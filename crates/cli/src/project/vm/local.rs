//! The STEP 7 steps on this PC (the users'): a generated launcher runs directly as the current
//! user in 32-bit PowerShell (STEP 7's COM servers are 32-bit), on the paths as given. There is no
//! shared folder, no scheduled task and no session 0: the user's own session is the interactive
//! one. The command lines are built apart from running them (`*_args`), so they are tested on any
//! host.

use super::config::VmConfig;
use super::guest::{Guest, Output, base64_encode};
use super::hygiene;
use super::site::{
    Context, Site, Spec, StagedBuild, check_launch_prepared, copy_tree, stale_removal,
};
use super::stall;
use super::watch::{
    CRASH_AFTER, Ended, Limits, Observation, cpu_probe_script, parse_cpu, wait_with,
};
use crate::project::platform;
#[cfg(windows)]
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const COPY: Duration = Duration::from_secs(1800);

/// How long a launcher that printed its marker may take to leave: the marker comes before the
/// script's last writes are finished (a smoke test writes its JSON after it).
const GRACE: Duration = Duration::from_secs(15);

/// PowerShell and `taskkill` are console programs: without this every one of them flashes a black
/// window in the user's session.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The flags a child starts with here.
fn hidden(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

/// The 32-bit PowerShell: the setting, else the one under `%SystemRoot%\SysWOW64`.
pub fn powershell_path(cfg: &VmConfig, system_root: Option<&str>) -> String {
    match cfg.powershell.is_empty() {
        false => cfg.powershell.clone(),
        true => format!(
            r"{}\SysWOW64\WindowsPowerShell\v1.0\powershell.exe",
            system_root.unwrap_or(r"C:\Windows").trim_end_matches('\\')
        ),
    }
}

/// Arguments that run `script` as a command: encoded (UTF-16LE base64), so no quoting of the
/// script's own quotes and no code page of the console in the way; its output is UTF-8.
pub fn command_args(script: &str) -> Vec<String> {
    // no progress records: a first start ("Preparing modules for first use") writes them to
    // stderr, serialized, and they are not the command's answer
    let text = format!(
        "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ProgressPreference='SilentlyContinue'; {script}"
    );
    let utf16: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    [
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
    ]
    .into_iter()
    .map(String::from)
    .chain(["-EncodedCommand".to_string(), base64_encode(&utf16)])
    .collect()
}

/// Arguments that run the launcher file of a job.
pub fn file_args(launcher: &str) -> Vec<String> {
    let mut args: Vec<String> = [
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    args.extend(["-File".to_string(), launcher.to_string()]);
    args
}

/// `taskkill` of a process and everything it started.
pub fn taskkill_args(pid: u32) -> Vec<String> {
    ["/PID", &pid.to_string(), "/T", "/F"]
        .map(String::from)
        .to_vec()
}

fn taskkill(pid: u32) {
    let mut command = Command::new("taskkill");
    command.args(taskkill_args(pid));
    hidden(&mut command)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok();
}

/// Where a job puts its launcher, under the working folder.
fn finish_ended(
    cx: &Context,
    spec: &Spec<'_>,
    ended: Ended,
    mut job: Running,
    err_log: &str,
) -> Result<(), String> {
    let cfg = cx.cfg;
    match ended {
        Ended::Done => {
            // the marker is printed before the script's last writes are over
            job.wait_ended(GRACE);
            let exit = job.exited();
            let end = regex::Regex::new(&format!("(?m){}", spec.end_pattern))
                .map_err(|e| e.to_string())?;
            // the log may be held open a moment longer: a look that cannot read it is
            // tried again before the run is called one without its marker
            let ended = (0..3).any(|try_| {
                if try_ > 0 {
                    std::thread::sleep(Duration::from_millis(200));
                }
                probe_log(Path::new(spec.log), &end, Probe::MISSING).ended
            });
            match ended {
                true => {
                    // kept only when PowerShell said something: an empty one
                    // left after every job is litter beside the logs
                    if std::fs::metadata(err_log).is_ok_and(|m| m.len() == 0) {
                        let _ = std::fs::remove_file(err_log);
                    }
                    Ok(())
                }
                false => Err(format!(
                    "the script ended (exit {}) without `{}` in {}: see {}",
                    exit.map_or("?".into(), |c| c.to_string()),
                    spec.end_pattern,
                    spec.log,
                    err_log
                )),
            }
        }
        Ended::Stalled(len) => {
            let rescued = stall::rescue(cx, &spec.results);
            drop(job);
            if rescued.finished {
                stall::warn_finished(cfg, len);
                return Ok(());
            }
            Err(format!(
                "{}\nThe job and the STEP 7 and PLCSIM processes were stopped.\n{}",
                hygiene::stalled(cx.guest, cfg, cx.all_tasks, spec.log, len),
                rescued.said()
            ))
        }
        Ended::TimedOut => {
            let rescued = stall::rescue(cx, &spec.results);
            drop(job);
            let _ = hygiene::after_stall(cx.guest, cfg, cx.all_tasks);
            Err(format!(
                "not done in {} min; processes stopped\n{}",
                cfg.max.as_secs() / 60,
                rescued.said()
            ))
        }
        Ended::Crashed(crash) => {
            let result = super::job::crash_message(cx, spec, &crash);
            drop(job);
            result
        }
    }
}

fn launcher_path(cfg: &VmConfig, tag: &str) -> String {
    format!("{}\\run\\launcher-{tag}.ps1", cfg.work_guest)
}

/// The commands before the launch: prepare, remove the old results. Any failing step stops it
/// before the marker is printed.
pub fn prepare_script(spec: &Spec) -> Result<String, String> {
    Ok(format!(
        "$ErrorActionPreference='Stop'; {}; {} '{}'",
        spec.prepare,
        stale_removal(spec.stale)?,
        super::site::READY
    ))
}

/// PowerShell run as the current user; the answer is its output.
pub struct LocalShell {
    pub program: String,
}

impl Guest for LocalShell {
    fn exec(&self, script: &str, timeout: Duration) -> Result<Output, String> {
        let mut command = Command::new(&self.program);
        command.args(command_args(script));
        let child = hidden(&mut command)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{}: {e}", self.program))?;
        let pid = child.id();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(child.wait_with_output());
        });
        match rx.recv_timeout(timeout) {
            Ok(done) => {
                let done = done.map_err(|e| e.to_string())?;
                let mut out = String::from_utf8_lossy(&done.stdout).into_owned();
                out.push_str(&stderr_text(&String::from_utf8_lossy(&done.stderr)));
                Ok(Output {
                    exit: i64::from(done.status.code().unwrap_or(-1)),
                    out,
                })
            }
            Err(_) => {
                taskkill(pid);
                Err(format!("command timed out after {} s", timeout.as_secs()))
            }
        }
    }
}

/// What stderr says. PowerShell started with `-EncodedCommand` writes its error stream as
/// CLIXML (`#< CLIXML` and an `<Objs>` document): only the error strings in it are text for the
/// reader, the progress and other records are dropped. Plain text passes as it is.
pub fn stderr_text(raw: &str) -> String {
    let Some(xml) = raw.trim_start().strip_prefix("#< CLIXML") else {
        return raw.to_string();
    };
    let mut out = String::new();
    let mut rest = xml;
    while let Some(at) = rest.find("<S S=\"Error\">") {
        let body = &rest[at + "<S S=\"Error\">".len()..];
        let end = body.find("</S>").unwrap_or(body.len());
        out.push_str(&clixml_unescape(&body[..end]));
        rest = &body[end..];
    }
    out
}

/// CLIXML's escapes: `_xHHHH_` for a character (CR, LF) and the five XML entities.
fn clixml_unescape(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("_x") {
        out.push_str(&rest[..at]);
        let code = rest
            .get(at + 2..at + 6)
            .filter(|_| rest.get(at + 6..at + 7) == Some("_"));
        match code
            .and_then(|h| u32::from_str_radix(h, 16).ok())
            .and_then(char::from_u32)
        {
            Some(c) => {
                if c != '\r' {
                    out.push(c);
                }
                rest = &rest[at + 7..];
            }
            None => {
                out.push_str("_x");
                rest = &rest[at + 2..];
            }
        }
    }
    out.push_str(rest);
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// The text of a log (a transcript is UTF-8 with a mark, some scripts write UTF-16).
fn log_text(bytes: &[u8]) -> String {
    match bytes {
        [0xFF, 0xFE, rest @ ..] => {
            let units: Vec<u16> = rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect();
            String::from_utf16_lossy(&units)
        }
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// What is known of a log at one look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    pub len: u64,
    pub ended: bool,
}

impl Probe {
    pub const MISSING: Self = Self {
        len: 0,
        ended: false,
    };

    /// The look after one that read nothing: the last length is kept, so that a file another program
    /// holds open for a moment (a sharing violation, the transcript's own writer) does not look like
    /// a log that shrank to nothing and then came back, which would reset the stall watch for ever.
    pub fn after(self, next: Option<Self>) -> Self {
        next.unwrap_or(Self {
            len: self.len,
            ended: false,
        })
    }
}

/// `Some(probe)` when the log could be read; `None` while it is not there or held open.
fn read_probe(log: &Path, end: &regex::Regex) -> Option<Probe> {
    match std::fs::read(log) {
        Ok(bytes) => Some(Probe {
            len: bytes.len() as u64,
            ended: end.is_match(&log_text(&bytes)),
        }),
        Err(_) => None,
    }
}

/// The look at a log; `after` is what the look before found.
pub fn probe_log(log: &Path, end: &regex::Regex, after: Probe) -> Probe {
    after.after(read_probe(log, end))
}

/// The job's own progress log: its length and last nonempty line, when it can be read.
fn progress_probe(path: &Path) -> Option<(u64, Option<String>)> {
    let bytes = std::fs::read(path).ok()?;
    let text = log_text(&bytes);
    let text = text.trim_end_matches(['\r', '\n']);
    let line = text
        .rsplit(['\r', '\n'])
        .next()
        .filter(|line| !line.is_empty())
        .map(str::to_owned);
    Some((bytes.len() as u64, line))
}

/// A started launcher; a job that ends early (an error, Ctrl-C) takes its process tree with it.
struct Running(Child);

impl Running {
    fn exited(&mut self) -> Option<i32> {
        self.0
            .try_wait()
            .ok()
            .flatten()
            .map(|s| s.code().unwrap_or(-1))
    }

    /// Waits up to `grace` for the launcher to leave by itself; `true` when it did. A script that
    /// printed its marker still has its own writing to do (`smoke` writes its JSON after it), so it
    /// is given the time instead of being stopped at once.
    fn wait_ended(&mut self, grace: Duration) -> bool {
        let deadline = Instant::now() + grace;
        loop {
            if self.exited().is_some() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if self.exited().is_none() {
            taskkill(self.0.id());
            let _ = self.0.wait();
        }
    }
}

pub struct LocalSite {
    pub program: String,
}

impl LocalSite {
    pub fn new(cfg: &VmConfig) -> Self {
        let root = std::env::var("SystemRoot").ok();
        Self {
            program: powershell_path(cfg, root.as_deref()),
        }
    }

    fn write(path: &str, text: &str) -> Result<(), String> {
        let path = Path::new(path);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        // with a mark: Windows PowerShell reads a script without one in the ANSI code page
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend(text.as_bytes());
        std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
    }

    fn watch(&self, cx: &Context, spec: &Spec, job: &mut Running) -> Result<Ended, String> {
        let end =
            regex::Regex::new(&format!("(?m){}", spec.end_pattern)).map_err(|e| e.to_string())?;
        let log = PathBuf::from(spec.log);
        let limits = Limits {
            poll: cx.cfg.poll,
            stall: cx.cfg.stall,
            max: cx.cfg.max,
            crash: CRASH_AFTER,
        };
        let root = job.0.id();
        let progress_log = spec.progress_log.map(PathBuf::from);
        let watch_progress = progress_log.is_some();
        let mut last_progress = (0u64, Option::<String>::None);
        let started = Instant::now();
        let mut last = Probe::MISSING;
        wait_with(
            || {
                last = probe_log(&log, &end, last);
                let (progress_len, progress_line) = match &progress_log {
                    Some(path) => match progress_probe(path) {
                        Some(found) => {
                            last_progress = found.clone();
                            found
                        }
                        None => last_progress.clone(),
                    },
                    None => (0, None),
                };
                let busy = cx
                    .guest
                    .exec(&cpu_probe_script(), Duration::from_secs(60))
                    .map(|o| parse_cpu(&o.out))
                    .unwrap_or(0);
                // a finished launcher writes no more: what the log holds is final
                Ok(Observation {
                    len: last.len,
                    ended: last.ended || job.exited().is_some(),
                    busy,
                    progress_len,
                    progress_line,
                })
            },
            &limits,
            watch_progress,
            |len, line| match line {
                Some(line) => eprintln!("[{:>4} s] {line}", started.elapsed().as_secs()),
                None => eprintln!("[{:>4} s] log {len} bytes", started.elapsed().as_secs()),
            },
            || hygiene::crash_box(cx.guest, cx.cfg, Some(root)),
        )
    }
}

impl Site for LocalSite {
    fn is_local(&self) -> bool {
        true
    }

    fn put_tools(&self, _: &VmConfig, _: &[&Path]) -> Result<(), String> {
        Ok(())
    }

    /// Nothing is staged on this PC: the working folder only stands for the root that holds no copies.
    fn shared_root(&self, cfg: &VmConfig) -> Result<PathBuf, String> {
        let root = PathBuf::from(&cfg.work_guest);
        std::fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
        Ok(root)
    }

    fn stage_build(&self, cfg: &VmConfig, build: &Path, _: &str) -> Result<StagedBuild, String> {
        let build =
            platform::canonicalize(build).map_err(|e| format!("{}: {e}", build.display()))?;
        Ok(StagedBuild {
            guest_path: build.to_string_lossy().into_owned(),
            shared_root: self.shared_root(cfg)?,
            staged_dir: None,
        })
    }

    fn run(&self, cx: &Context, spec: &Spec) -> Result<(), String> {
        let cfg = cx.cfg;
        hygiene::before_job(
            cx.guest,
            cfg,
            &hygiene::BeforeJob {
                fix_acl: cx.fix_acl,
                kill: cx.kill_step7,
                tasks: cx.all_tasks,
            },
        )?;
        let launcher = launcher_path(cfg, spec.tag);
        Self::write(&launcher, spec.launcher_text)?;
        let prepared = cx.guest.exec(&prepare_script(spec)?, COPY)?;
        check_launch_prepared(&prepared)?;
        // what PowerShell itself says early (an execution policy of a group policy, a missing
        // parameter) goes beside the log: the job's own log is written by the script, which never
        // starts then
        let err_log = format!("{}.stderr.txt", spec.log);
        if let Some(dir) = Path::new(&err_log).parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let stderr = std::fs::File::create(&err_log).map_err(|e| format!("{}: {e}", err_log))?;
        let mut command = Command::new(&self.program);
        command.args(file_args(&launcher));
        let child = hidden(&mut command)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::from(stderr))
            .spawn()
            .map_err(|e| format!("{}: {e}", self.program))?;
        let mut job = Running(child);
        let ended = self.watch(cx, spec, &mut job)?;
        finish_ended(cx, spec, ended, job, &err_log)
    }

    fn fetch(
        &self,
        _: &Context,
        files: &[(&str, &str)],
        out_dir: &Path,
    ) -> Result<Vec<PathBuf>, String> {
        std::fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
        let mut got = vec![];
        for (from, name) in files {
            let target = out_dir.join(name);
            if Path::new(from).exists() {
                std::fs::copy(from, &target).map_err(|e| format!("{}: {e}", target.display()))?;
                got.push(target);
            }
        }
        Ok(got)
    }

    fn fetch_project(
        &self,
        _: &Context,
        copy: &str,
        _: &str,
        dir: &Path,
    ) -> Result<PathBuf, String> {
        copy_tree(Path::new(copy), dir)?;
        Ok(dir.to_path_buf())
    }
}

#[cfg(test)]
mod tests {
    use super::super::config::{Mode, parse_in};
    use super::super::guest::base64_decode;
    use super::*;

    fn cfg(text: &str) -> VmConfig {
        parse_in(text, Mode::Local, Some(r"C:\L\sclbench\work".into())).unwrap()
    }

    #[test]
    fn the_32_bit_powershell_is_found_under_syswow64() {
        let c = cfg("");
        assert_eq!(
            powershell_path(&c, Some(r"D:\Win\")),
            r"D:\Win\SysWOW64\WindowsPowerShell\v1.0\powershell.exe"
        );
        assert_eq!(
            powershell_path(&c, None),
            r"C:\Windows\SysWOW64\WindowsPowerShell\v1.0\powershell.exe"
        );
        assert_eq!(
            powershell_path(&cfg("powershell = 'X:\\ps.exe'"), None),
            r"X:\ps.exe"
        );
    }

    #[test]
    fn a_script_goes_encoded_and_its_output_is_utf8() {
        let args = command_args("Write-Output \"é 'q'\"");
        assert_eq!(
            &args[..5],
            [
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-EncodedCommand"
            ]
        );
        let bytes = base64_decode(&args[5]).unwrap();
        let units: Vec<u16> = bytes
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let text = String::from_utf16(&units).unwrap();
        assert_eq!(
            text,
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ProgressPreference='SilentlyContinue'; Write-Output \"é 'q'\""
        );
    }

    #[test]
    fn stderr_keeps_the_errors_of_clixml_and_drops_progress() {
        // as a first start in a new session writes it (the guest of 2026-12-03)
        let progress = "#< CLIXML\r\n<Objs Version=\"1.1.0.1\" xmlns=\"http://schemas.microsoft.com/powershell/2004/04\"><Obj S=\"progress\" RefId=\"0\"><TN RefId=\"0\"><T>System.Management.Automation.PSCustomObject</T></TN><MS><PR N=\"Record\"><AV>Preparing modules for first use.</AV></PR></MS></Obj></Objs>";
        assert_eq!(stderr_text(progress), "");
        let error = "#< CLIXML\r\n<Objs Version=\"1.1.0.1\"><S S=\"Error\">Copy-Item : C:\\a &amp; b_x000D__x000A_</S><S S=\"Error\">at line 1_x000D__x000A_</S></Objs>";
        assert_eq!(stderr_text(error), "Copy-Item : C:\\a & b\nat line 1\n");
        assert_eq!(stderr_text("plain words\n"), "plain words\n");
        assert_eq!(clixml_unescape("a_x_b_x0041_"), "a_x_bA");
    }

    #[test]
    fn job_command_lines_and_paths() {
        let c = cfg("");
        assert_eq!(
            file_args(r"C:\L\run\l.ps1"),
            [
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                r"C:\L\run\l.ps1"
            ]
        );
        assert_eq!(taskkill_args(4242), ["/PID", "4242", "/T", "/F"]);
        assert_eq!(
            launcher_path(&c, "import-x"),
            r"C:\L\sclbench\work\run\launcher-import-x.ps1"
        );
    }

    #[test]
    fn the_prepare_script_stops_on_error_and_checks_old_results() {
        let stale = vec![r"C:\w\log.txt".to_string()];
        let spec = Spec {
            task: "",
            launcher: "",
            launcher_text: "",
            log: r"C:\w\log.txt",
            progress_log: None,
            end_pattern: "done",
            prepare: "$null=1",
            stale: &stale,
            tag: "t",
            results: super::super::site::Results {
                dir: Path::new("unused"),
                summary: (r"C:\w\log.txt.json", "s.json"),
                others: &[],
            },
        };
        let s = prepare_script(&spec).unwrap();
        assert!(s.starts_with("$ErrorActionPreference='Stop'; $null=1;"));
        assert!(
            s.contains(r"if (Test-Path 'C:\w\log.txt') { throw")
                && s.ends_with("'sclb-launch-ready'")
        );
    }

    #[test]
    fn logs_are_read_as_utf8_or_utf16() {
        assert_eq!(log_text(b"abc"), "abc");
        assert_eq!(log_text(&[0xFF, 0xFE, b'o', 0, b'k', 0]), "ok");
        let dir = std::env::temp_dir().join(format!("sclb-local-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("l.txt");
        let end = regex::Regex::new(r"(?m)^\d\d:\d\d:\d\d done").unwrap();
        assert_eq!(probe_log(&log, &end, Probe::MISSING), Probe::MISSING);
        std::fs::write(&log, "12:00:00 start\n").unwrap();
        assert_eq!(
            probe_log(&log, &end, Probe::MISSING),
            Probe {
                len: 15,
                ended: false
            }
        );
        std::fs::write(&log, "12:00:00 start\n12:00:01 done\n").unwrap();
        assert!(probe_log(&log, &end, Probe::MISSING).ended);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unreadable_log_keeps_the_length_it_had() {
        let before = Probe {
            len: 120,
            ended: false,
        };
        assert_eq!(before.after(None), before);
        let after = Probe {
            len: 40,
            ended: false,
        };
        assert_eq!(before.after(Some(after)), after);
        // a log held open for a moment by its writer: neither a shrink nor an end
        let dir = std::env::temp_dir().join(format!("sclb-probe-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("gone.txt");
        let end = regex::Regex::new("done").unwrap();
        assert_eq!(probe_log(&log, &end, before), before);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_local_job_shows_no_console_window() {
        // The flag is a Windows one, so it is checked as the code stands: every command of this
        // module starts through `hidden`, which sets it. Only the part above the tests is read.
        let text = include_str!("local.rs");
        let code = text.split("mod tests").next().unwrap();
        assert_eq!(
            code.matches("Command::new").count(),
            3,
            "PS, taskkill, launcher"
        );
        assert_eq!(code.matches("hidden(&mut command)").count(), 3);
        assert!(code.contains("command.creation_flags(CREATE_NO_WINDOW)"));
    }

    /// Runs a real PowerShell when one is reachable (a Windows PC; under wine there is none).
    #[cfg(windows)]
    #[test]
    fn a_trivial_script_runs_as_the_current_user() {
        let c = cfg("");
        let program = powershell_path(&c, std::env::var("SystemRoot").ok().as_deref());
        if !Path::new(&program).exists() {
            eprintln!("skipped: no PowerShell at {program}");
            return;
        }
        let shell = LocalShell { program };
        let out = shell
            .exec("Write-Output 'sclb-ok'", Duration::from_secs(60))
            .unwrap();
        if out.out.trim().is_empty() {
            // wine ships a powershell.exe that runs nothing and prints nothing
            eprintln!("skipped: {} is a stub (exit {})", shell.program, out.exit);
            return;
        }
        assert_eq!(out.exit, 0);
        assert!(out.out.contains("sclb-ok"), "{}", out.out);
    }
    #[test]
    fn a_progress_log_reports_its_length_and_last_nonempty_line() {
        let dir = std::env::temp_dir().join(format!("sclb-progress-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("import.log");
        assert_eq!(progress_probe(&path), None);
        std::fs::write(&path, "12:00:00 one\r\n12:00:01 two\r\n").unwrap();
        assert_eq!(
            progress_probe(&path),
            Some((28, Some("12:00:01 two".to_owned())))
        );
        std::fs::write(&path, "no newline").unwrap();
        assert_eq!(
            progress_probe(&path),
            Some((10, Some("no newline".to_owned())))
        );
        std::fs::write(&path, "").unwrap();
        assert_eq!(progress_probe(&path), Some((0, None)));
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn a_local_crash_ends_only_the_helper_and_its_job() {
        use super::super::guest::fake::{ok, scripted};
        use super::super::share::TempDir;
        let tmp = TempDir::new("local-crash");
        let work = tmp.0.join("work");
        let out = tmp.0.join("out");
        let bld = work.join("imp/mbld/00000001");
        std::fs::create_dir_all(&bld).unwrap();
        let summary = bld.join("import.json");
        std::fs::write(
            &summary,
            r#"{"kind":"import","finished":"2026-12-07T00:00:00Z","compiled":2,"failed":1,"kept":0,"error":"s7com32.exe ended during compile_sources: the pipe closed; stopped at DB1078"}"#,
        )
        .unwrap();
        let transcript = work.join("imp/m.txt");
        std::fs::write(&transcript, "12:00:00 run\r\n").unwrap();
        let import_log = bld.join("import.log");
        std::fs::write(&import_log, "12:00:01 block DB1078\r\n").unwrap();
        let cfg = parse_in("", Mode::Local, Some(work.display().to_string())).unwrap();
        let g = scripted(vec![ok("")]);
        let cx = Context {
            guest: &g,
            cfg: &cfg,
            site: &LocalSite {
                program: "unused".into(),
            },
            fix_acl: false,
            kill_step7: false,
            all_tasks: &[],
            crash_wait: Duration::from_millis(200),
        };
        let summary_guest = summary.to_string_lossy().into_owned();
        let transcript_guest = transcript.to_string_lossy().into_owned();
        let log_guest = import_log.to_string_lossy().into_owned();
        let others = [(transcript_guest.as_str(), "m.txt")];
        let spec = Spec {
            task: "",
            launcher: "",
            launcher_text: "",
            log: "unused",
            progress_log: Some(log_guest.as_str()),
            end_pattern: "done",
            prepare: "$null=1",
            stale: &[],
            tag: "import-m",
            results: super::super::site::Results {
                dir: &out,
                summary: (summary_guest.as_str(), "m-import.json"),
                others: &others,
            },
        };
        let child = Command::new("sh")
            .args(["-c", "sleep 1"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let crash = super::super::dialogs::Crash {
            process: "s7com32".into(),
            pid: 4242,
            class: "#32770".into(),
            title: "Microsoft Visual C++ Runtime Library".into(),
            body: "abnormal program termination".into(),
        };
        let e = finish_ended(
            &cx,
            &spec,
            Ended::Crashed(crash),
            Running(child),
            "unused.err",
        )
        .unwrap_err();
        assert!(
            e.contains("abnormal program termination") && e.contains("stopped at DB1078"),
            "{e}"
        );
        let seen = g.seen.borrow();
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert!(
            seen[0].starts_with("Stop-Process -Id 4242 -Force"),
            "{}",
            seen[0]
        );
        assert!(
            seen.iter()
                .all(|c| !c.contains("s7sclapx") && !c.contains("s7wsvapx")),
            "{seen:?}"
        );
        assert!(out.join("m-import.json").is_file() && out.join("m-import.log").is_file());
    }
}
