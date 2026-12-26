//! `s7daemon-cli plcsim-smoke` and `plcsim-diag`: the PLCSIM smoke test and the read-only
//! diagnostic buffer through `s7com32.exe` (`s7com::protocol`), in place of the former PowerShell
//! scripts. The smoke test writes the same text log (`HH:mm:ss OK|ERR step : note`, `done`),
//! diag file (`OUT.diag.txt`) and JSON (`OUT.json`) as those scripts did; download and state
//! changes go only through the helper's guarded PLCSIM commands.

use crate::config::HelperKind;
use crate::progress::Pace;
use crate::step7::ComSetup;
use s7com::client::{ComSession, Limits};
use s7com::protocol::PlcsimNames;
use s7com::rules::{count_by_kind, diag_lines, is_connection_error, one_line};
use sclbench_link::lock::{WriteLock, Writer};
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const USAGE: &str =
    "usage: s7daemon-cli plcsim-smoke --project DIR --out LOG [--seconds N] [--program-path P]
                               [--template DIR] [--iface N] [--keep] [--test-abort BLOCK]
       s7daemon-cli plcsim-diag --project DIR --out FILE [--program-path P]
  plcsim-smoke  memory reset, download and RUN of a project in PLCSIM, then its mode and diagnostic
                buffer; LOG.diag.txt and LOG.json are written beside LOG
  plcsim-diag   the CPU's diagnostic buffer of a project already online, into FILE";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmokeArgs {
    pub project: String,
    pub out: PathBuf,
    pub seconds: u32,
    pub program_path: String,
    pub template: Option<String>,
    pub iface: i32,
    pub keep: bool,
    pub test_abort: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagArgs {
    pub project: String,
    pub out: PathBuf,
    pub program_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    Smoke(SmokeArgs),
    Diag(DiagArgs),
}

#[cfg(test)]
fn args_of(line: &str) -> Vec<String> {
    line.split_whitespace().map(String::from).collect()
}

/// Parses `plcsim-smoke` / `plcsim-diag`; the first argument is the command.
pub fn parse(args: &[String]) -> Result<Parsed, String> {
    let mut it = args.iter();
    let command = it.next().ok_or("no command")?.to_ascii_lowercase();
    if command != "plcsim-smoke" && command != "plcsim-diag" {
        return Err(format!("unknown plcsim command {command:?}"));
    }
    let smoke = command == "plcsim-smoke";
    let mut project = String::new();
    let mut out: Option<PathBuf> = None;
    let mut seconds = 20u32;
    let mut program_path = String::new();
    let mut template = None;
    let mut iface = 0i32;
    let mut keep = false;
    let mut test_abort = String::new();
    while let Some(flag) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--project" => project = value()?,
            "--out" => out = Some(PathBuf::from(value()?)),
            "--program-path" => program_path = value()?,
            "--seconds" if smoke => {
                let v = value()?;
                seconds = v
                    .parse()
                    .map_err(|_| format!("--seconds {v}: a whole number"))?;
            }
            "--template" if smoke => template = Some(value()?),
            "--iface" if smoke => {
                let v = value()?;
                iface = v
                    .parse()
                    .ok()
                    .filter(|n: &i32| *n >= 0)
                    .ok_or_else(|| format!("--iface {v}: a non-negative number"))?;
            }
            "--keep" if smoke => keep = true,
            "--test-abort" if smoke => test_abort = value()?,
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    if project.is_empty() {
        return Err("--project PATH is needed".into());
    }
    let out = out.ok_or("--out FILE is needed")?;
    Ok(match smoke {
        true => Parsed::Smoke(SmokeArgs {
            project,
            out,
            seconds,
            program_path,
            template,
            iface,
            keep,
            test_abort,
        }),
        false => Parsed::Diag(DiagArgs {
            project,
            out,
            program_path,
        }),
    })
}

/// The helper session forced to `s7com32.exe` beside the CLI (or in the configured folder).
fn connect(setup: &ComSetup, what: &str) -> Result<ComSession, (String, i32)> {
    let setup = ComSetup {
        helper: HelperKind::Rust,
        ..setup.clone()
    };
    let Some(exe) = setup.session_helper() else {
        return Err((
            format!(
                "{what} needs the session helper {} beside it",
                s7com::protocol::HELPER_EXE
            ),
            2,
        ));
    };
    let mut com = ComSession::spawn(&exe).map_err(|e| (e.to_string(), 1))?;
    com.set_limits(Limits {
        base: Duration::from_secs(3600),
        per_item: Duration::from_secs(1),
        whole: Duration::from_secs(3600),
    });
    com.hello().map_err(|e| (e.to_string(), 1))?;
    Ok(com)
}

/// The text log the smoke test writes and the job watches: `start`, `HH:mm:ss OK|ERR ...`,
/// `retry`, progress lines and the final `HH:mm:ss done`.
#[derive(Clone)]
struct Log {
    path: PathBuf,
}

impl Log {
    fn create(path: &Path, project: &str) -> Result<Log, String> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let line = format!(
            "start {} {project}\r\n",
            chrono::Local::now().format("%H:%M:%S")
        );
        let mut last = String::new();
        for _ in 0..10 {
            match OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(path)
                .and_then(|mut f| f.write_all(line.as_bytes()))
            {
                Ok(()) => {
                    return Ok(Log {
                        path: path.to_path_buf(),
                    });
                }
                Err(e) => {
                    last = e.to_string();
                    std::thread::sleep(Duration::from_millis(300));
                }
            }
        }
        Err(format!("{}: {last}", path.display()))
    }

    /// Appends a line, tried again while another program holds the file; never thrown.
    fn say(&self, text: &str) {
        let line = format!("{} {text}\r\n", chrono::Local::now().format("%H:%M:%S"));
        for _ in 0..10 {
            if OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.path)
                .and_then(|mut f| f.write_all(line.as_bytes()))
                .is_ok()
            {
                return;
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StepItem {
    item: String,
    outcome: String,
    note: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Retry {
    NotConnection,
    GiveUp,
    Again,
}

/// What a failed download does: another attempt after a reopened project, giving up (the
/// connection is gone after two tries or when three blocks have already given up), or the
/// error belongs to the block itself.
fn retry_decision(attempt: u32, gave_up: u32, message: &str) -> Retry {
    if !is_connection_error(message) {
        Retry::NotConnection
    } else if attempt >= 2 || gave_up >= 3 {
        Retry::GiveUp
    } else {
        Retry::Again
    }
}

struct Smoke {
    com: ComSession,
    log: Log,
    steps: Vec<StepItem>,
    download_ok: usize,
    download_failed: usize,
    retries: u32,
    gave_up: u32,
    state_end: String,
    module_state: Option<i64>,
    test_abort: String,
}

impl Smoke {
    fn step(&mut self, name: &str, body: impl FnOnce(&mut Smoke) -> Result<String, String>) {
        match body(self) {
            Ok(note) => {
                self.log.say(&format!("OK  {name} : {note}"));
                self.steps.push(StepItem {
                    item: name.to_string(),
                    outcome: "ok".to_string(),
                    note,
                });
            }
            Err(e) => {
                self.log.say(&format!("ERR {name} : {e}"));
                self.steps.push(StepItem {
                    item: name.to_string(),
                    outcome: "fail".to_string(),
                    note: e,
                });
            }
        }
    }

    fn download_block(&mut self, name: &str) -> Result<(), String> {
        let mut attempt = 0u32;
        loop {
            let result = if name.eq_ignore_ascii_case(&self.test_abort) && attempt == 0 {
                Err("Online: Connection aborted (-TestAbort)".to_string())
            } else {
                self.com
                    .plcsim_download(name)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            };
            let Err(message) = result else {
                return Ok(());
            };
            match retry_decision(attempt, self.gave_up, &message) {
                Retry::NotConnection => return Err(message),
                Retry::GiveUp => {
                    self.gave_up += 1;
                    return Err(message);
                }
                Retry::Again => {
                    self.retries += 1;
                    self.log
                        .say(&format!("retry {name}: {}", one_line(&message)));
                    std::thread::sleep(Duration::from_secs(5));
                    if let Err(e) = self.com.plcsim_reopen() {
                        self.log.say(&format!("  reopen failed: {e}"));
                    }
                    attempt += 1;
                }
            }
        }
    }
}

fn read_diag(path: &Path) -> Vec<String> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    let text = match bytes.as_slice() {
        [0xFF, 0xFE, rest @ ..] => {
            let units: Vec<u16> = rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect();
            String::from_utf16_lossy(&units)
        }
        [0xFE, 0xFF, rest @ ..] => {
            let units: Vec<u16> = rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_be_bytes(*c))
                .collect();
            String::from_utf16_lossy(&units)
        }
        other => String::from_utf8_lossy(other).into_owned(),
    };
    diag_lines(&text)
}

#[derive(Clone, Copy)]
struct Report<'a> {
    steps: &'a [StepItem],
    download_ok: usize,
    download_failed: usize,
    retries: u32,
    state_end: &'a str,
    module_state: Option<i64>,
}

fn summary_json(
    args: &SmokeArgs,
    started: &str,
    finished: &str,
    report: Report<'_>,
    diag: &[String],
) -> serde_json::Value {
    let steps: Vec<serde_json::Value> = report
        .steps
        .iter()
        .map(|s| serde_json::json!({"item": s.item, "outcome": s.outcome, "note": s.note}))
        .collect();
    serde_json::json!({
        "kind": "smoke",
        "project": args.project,
        "started": started,
        "finished": finished,
        "download": {
            "ok": report.download_ok,
            "failed": report.download_failed,
            "retries": report.retries,
        },
        "state_end": report.state_end,
        "module_state": report.module_state,
        "steps": steps,
        "diag": diag,
    })
}

fn iso_now() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn run_smoke(setup: &ComSetup, args: &SmokeArgs) -> Result<(), (String, i32)> {
    let started = iso_now();
    let log = Log::create(&args.out, &args.project).map_err(|e| (e, 1))?;
    let mut com = match connect(setup, "plcsim-smoke") {
        Ok(com) => com,
        Err((message, code)) => {
            log.say(&format!("ERR start : {message}"));
            log.say("done");
            return Err((message, code));
        }
    };
    // A long COM batch (template copy, system data) reports progress through the helper's
    // protocol lines; the smoke log is what `sclbench vm smoke` watches for a stall.
    let progress_log = log.clone();
    let mut pace = Pace::new();
    com.on_progress(move |p| {
        let label = p.phase.name();
        if pace.due(label, p.done, p.total, std::time::Instant::now()) {
            progress_log.say(&format!("  {label}: {}/{}", p.done, p.total));
        }
    });
    let mut smoke = Smoke {
        com,
        log,
        steps: Vec::new(),
        download_ok: 0,
        download_failed: 0,
        retries: 0,
        gave_up: 0,
        state_end: String::new(),
        module_state: None,
        test_abort: args.test_abort.clone(),
    };
    let project = args.project.clone();
    let out = args.out.display().to_string();
    let diag_path = format!("{out}.diag.txt");

    reset_plcsim_cpu(&mut smoke);
    let (online_project, online_program) = prepare_smoke_program(&mut smoke, args, &project);
    download_smoke_blocks(&mut smoke);
    run_and_collect_diag(
        &mut smoke,
        args,
        &online_project,
        &online_program,
        &diag_path,
    );
    let diag = read_diag(Path::new(&diag_path));
    smoke.log.say(&format!("diag lines {}", diag.len()));
    let report = Report {
        steps: &smoke.steps,
        download_ok: smoke.download_ok,
        download_failed: smoke.download_failed,
        retries: smoke.retries,
        state_end: &smoke.state_end,
        module_state: smoke.module_state,
    };
    let json = summary_json(args, &started, &iso_now(), report, &diag);
    let json_path = format!("{out}.json");
    match serde_json::to_string_pretty(&json) {
        Ok(mut text) => {
            text.push('\n');
            smoke.log.say(&format!("summary {} characters", text.len()));
            match fs::write(&json_path, text.as_bytes()) {
                Ok(()) => smoke.log.say("summary written"),
                Err(e) => smoke.log.say(&format!("ERR summary : {e}")),
            }
        }
        Err(e) => smoke.log.say(&format!("ERR summary : {e}")),
    }
    smoke.log.say("done");
    smoke.com.quit();
    Ok(())
}

fn reset_plcsim_cpu(smoke: &mut Smoke) {
    smoke.step("stop old PLCSIM", |s| {
        let n = s.com.plcsim_stop().map_err(|e| e.to_string())?.count;
        std::thread::sleep(Duration::from_secs(3));
        Ok(format!("{n} stopped"))
    });
    smoke.step("prosim", |s| {
        s.com.plcsim_start().map_err(|e| e.to_string())
    });
    std::thread::sleep(Duration::from_secs(3));
    smoke.step("connect", |s| {
        let st = s.com.plcsim_connect().map_err(|e| e.to_string())?.state;
        Ok(format!("state {st}"))
    });
    smoke.step("stop", |s| {
        s.com.plcsim_set_state("STOP").map_err(|e| e.to_string())?;
        s.com
            .plcsim_get_state()
            .map(|st| st.state)
            .map_err(|e| e.to_string())
    });
    smoke.step("mres", |s| {
        s.com.plcsim_set_state("MRES").map_err(|e| e.to_string())?;
        std::thread::sleep(Duration::from_secs(3));
        s.com
            .plcsim_get_state()
            .map(|st| st.state)
            .map_err(|e| e.to_string())
    });
    smoke.step("stop2", |s| {
        s.com.plcsim_set_state("STOP").map_err(|e| e.to_string())?;
        s.com
            .plcsim_get_state()
            .map(|st| st.state)
            .map_err(|e| e.to_string())
    });
}

fn prepare_smoke_program(smoke: &mut Smoke, args: &SmokeArgs, project: &str) -> (String, String) {
    let mut online_project = project.to_string();
    let mut online_program = args.program_path.clone();
    let pick_iface = |s: &mut Smoke| -> Result<String, String> {
        let combo = s.com.plcsim_combo(args.iface).map_err(|e| e.to_string())?;
        Ok(combo.lines.join(" ## "))
    };
    smoke.step("iface", pick_iface);
    smoke.step("simatic", |s| {
        s.com.plcsim_simatic().map_err(|e| e.to_string())
    });
    smoke.step("open", |s| {
        s.com
            .plcsim_open_project(project)
            .map_err(|e| e.to_string())
    });
    smoke.step("program", |s| {
        let p = s
            .com
            .plcsim_pick_program(&args.program_path)
            .map_err(|e| e.to_string())?;
        online_program = p.log_path.clone();
        Ok(format!("{} blocks {}", p.log_path, p.blocks))
    });
    if let Some(template) = &args.template {
        let template_name = template.clone();
        smoke.step("template", |s| {
            let t = s
                .com
                .plcsim_template(&template_name)
                .map_err(|e| e.to_string())?;
            for f in &t.failures {
                s.log.say(&format!("  copy failed {f}"));
            }
            online_project = template_name.clone();
            online_program = t.program.clone();
            Ok(format!(
                "{} copied {} failed {} now {}",
                t.program, t.copied, t.failed, t.now
            ))
        });
    } else {
        smoke.step("download sysdata", |s| {
            let n = s.com.plcsim_sys_data().map_err(|e| e.to_string())?.count;
            Ok(format!("{n} items"))
        });
        smoke.step("iface after sysdata", pick_iface);
    }
    smoke.step("module", |s| {
        s.com
            .plcsim_module()
            .map(|m| m.name)
            .map_err(|e| e.to_string())
    });
    (online_project, online_program)
}

fn download_smoke_blocks(smoke: &mut Smoke) {
    smoke.step("download blocks", |s| {
        let PlcsimNames { names } = s.com.plcsim_block_names().map_err(|e| e.to_string())?;
        let (mut ok, mut bad) = (0usize, 0usize);
        let mut failures = Vec::new();
        let mut pace = Pace::new();
        for name in &names {
            match s.download_block(name) {
                Ok(()) => ok += 1,
                Err(msg) => {
                    bad += 1;
                    if failures.len() < 20 {
                        failures.push(format!("{name}: {msg}"));
                    }
                }
            }
            let done = ok + bad;
            if pace.due("download", done, names.len(), std::time::Instant::now()) {
                s.log.say(&format!("  download: {done}/{}", names.len()));
            }
        }
        for line in failures {
            s.log.say(&format!("  failed {line}"));
        }
        if ok == 0 {
            s.log.say(
                "WARNING no block was downloaded: RUN and the buffer below say nothing of the program",
            );
        }
        s.download_ok = ok;
        s.download_failed = bad;
        Ok(format!("ok {ok} failed {bad} retries {}", s.retries))
    });
    smoke.step("online count by kind", |s| {
        let names = s
            .com
            .plcsim_online_blocks()
            .map_err(|e| e.to_string())?
            .names;
        Ok(count_by_kind(&names))
    });
}

fn run_and_collect_diag(
    smoke: &mut Smoke,
    args: &SmokeArgs,
    online_project: &str,
    online_program: &str,
    diag_path: &str,
) {
    smoke.step("scanmode", |s| {
        let mode = s
            .com
            .plcsim_set_scan_mode(1)
            .map_err(|e| e.to_string())?
            .mode;
        Ok(mode.to_string())
    });
    smoke.step("run", |s| {
        s.com.plcsim_set_state("RUN_P").map_err(|e| e.to_string())?;
        std::thread::sleep(Duration::from_secs(2));
        s.com
            .plcsim_get_state()
            .map(|st| st.state)
            .map_err(|e| e.to_string())
    });
    std::thread::sleep(Duration::from_secs(u64::from(args.seconds)));
    smoke.step("state end", |s| {
        let st = s.com.plcsim_get_state().map_err(|e| e.to_string())?.state;
        s.state_end = st.clone();
        Ok(st)
    });
    smoke.step("modstate end", |s| {
        let raw = s
            .com
            .plcsim_module_state()
            .map_err(|e| e.to_string())?
            .state;
        s.module_state = Some(raw.unwrap_or(0));
        Ok(raw.map(|n| n.to_string()).unwrap_or_default())
    });
    smoke.step("stop end", |s| {
        s.com.plcsim_set_state("STOP").map_err(|e| e.to_string())?;
        s.com
            .plcsim_get_state()
            .map(|st| st.state)
            .map_err(|e| e.to_string())
    });
    smoke.step("close", |s| s.com.plcsim_close().map_err(|e| e.to_string()));
    smoke.step("diag buffer", |s| {
        let d = s
            .com
            .plcsim_diag(online_project, online_program, diag_path)
            .map_err(|e| e.to_string())?;
        Ok(format!(
            "{} {}: {}, {} events in {}",
            d.program, d.module, d.result, d.events, d.out
        ))
    });
    if !args.keep {
        smoke.step("stop PLCSIM", |s| {
            let n = s.com.plcsim_stop().map_err(|e| e.to_string())?.count;
            Ok(format!("{n} stopped"))
        });
    }
}

fn run_diag(setup: &ComSetup, args: &DiagArgs) -> Result<(), (String, i32)> {
    let mut com = connect(setup, "plcsim-diag")?;
    let out = args.out.display().to_string();
    let d = com
        .plcsim_diag(&args.project, &args.program_path, &out)
        .map_err(|e| (e.to_string(), 1))?;
    println!(
        "{} {}: {}, {} events in {}",
        d.program, d.module, d.result, d.events, d.out
    );
    com.quit();
    Ok(())
}

/// Runs `plcsim-smoke` or `plcsim-diag` with the binary's streams; returns the exit code.
pub fn main(args: &[String], setup: &ComSetup, lock: &WriteLock) -> i32 {
    let parsed = match parse(args) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("s7daemon: {e}\n{USAGE}");
            return 2;
        }
    };
    let _held = match &parsed {
        Parsed::Smoke(a) => {
            let name = crate::desktop::title::ProjectRef::from_path(&a.project).name;
            match lock.take(&Writer::new("s7daemon-cli", &name)) {
                Ok(held) => Some(held),
                Err(e) => {
                    eprintln!("s7daemon: {e}");
                    return 2;
                }
            }
        }
        // the diagnostic buffer reads the CPU and project; it writes only the local file
        Parsed::Diag(_) => None,
    };
    let result = match &parsed {
        Parsed::Smoke(a) => run_smoke(setup, a),
        Parsed::Diag(a) => run_diag(setup, a),
    };
    match result {
        Ok(()) => 0,
        Err((message, code)) => {
            eprintln!("s7daemon: {message}");
            code
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsing_both_commands() {
        let p = parse(&args_of(
            "plcsim-smoke --project C:\\p --out C:\\o.txt --seconds 5 --program-path P --template T --iface 1 --keep --test-abort OB1",
        ))
        .unwrap();
        let Parsed::Smoke(a) = p else {
            panic!("not smoke")
        };
        assert_eq!(a.project, r"C:\p");
        assert_eq!(a.out, PathBuf::from(r"C:\o.txt"));
        assert_eq!((a.seconds, a.iface), (5, 1));
        assert_eq!(a.program_path, "P");
        assert_eq!(a.template.as_deref(), Some("T"));
        assert!(a.keep);
        assert_eq!(a.test_abort, "OB1");
        let p = parse(&args_of("plcsim-smoke --project p --out o")).unwrap();
        let Parsed::Smoke(a) = p else {
            panic!("not smoke")
        };
        assert_eq!((a.seconds, a.iface), (20, 0));
        assert!(!a.keep);
        let p = parse(&args_of("plcsim-diag --project p --out d --program-path P")).unwrap();
        let Parsed::Diag(d) = p else {
            panic!("not diag")
        };
        assert_eq!(d.program_path, "P");
        for bad in [
            "frob --project p --out o",
            "plcsim-smoke --project p",
            "plcsim-smoke --out o",
            "plcsim-smoke --project p --out o --iface -1",
            "plcsim-diag --project p --out o --keep",
            "plcsim-smoke --project p --out o --maybe",
        ] {
            assert!(parse(&args_of(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_download_retry_stops_at_its_limit_or_for_another_error() {
        let table = [
            ("Online: Connection aborted", 0, 0, Retry::Again),
            ("Online: Connection aborted", 1, 0, Retry::Again),
            ("Online: Connection aborted", 2, 0, Retry::GiveUp),
            ("Online: Connection aborted", 0, 3, Retry::GiveUp),
            ("Online: the block is protected", 0, 0, Retry::NotConnection),
            ("The operation timed out", 0, 2, Retry::Again),
        ];
        for (message, attempt, gave_up, want) in table {
            assert_eq!(
                retry_decision(attempt, gave_up, message),
                want,
                "{message} {attempt} {gave_up}"
            );
        }
    }

    #[test]
    fn the_summary_has_the_old_json_shape() {
        let args = SmokeArgs {
            project: r"C:\p".into(),
            out: "o.txt".into(),
            seconds: 1,
            program_path: String::new(),
            template: None,
            iface: 0,
            keep: false,
            test_abort: String::new(),
        };
        let steps = [
            StepItem {
                item: "connect".into(),
                outcome: "ok".into(),
                note: "state STOP".into(),
            },
            StepItem {
                item: "download blocks".into(),
                outcome: "fail".into(),
                note: "lost".into(),
            },
        ];
        let report = Report {
            steps: &steps,
            download_ok: 5,
            download_failed: 1,
            retries: 2,
            state_end: "RUN_P",
            module_state: Some(7),
        };
        let diag = vec!["</EVENT_ID/>".to_string(), "Event 1 of 2 x".to_string()];
        let got = summary_json(
            &args,
            "2026-12-15T01:02:03Z",
            "2026-12-15T01:02:04Z",
            report,
            &diag,
        );
        let want = serde_json::json!({
            "kind": "smoke",
            "project": r"C:\p",
            "started": "2026-12-15T01:02:03Z",
            "finished": "2026-12-15T01:02:04Z",
            "download": {"ok": 5, "failed": 1, "retries": 2},
            "state_end": "RUN_P",
            "module_state": 7,
            "steps": [
                {"item": "connect", "outcome": "ok", "note": "state STOP"},
                {"item": "download blocks", "outcome": "fail", "note": "lost"}
            ],
            "diag": ["</EVENT_ID/>", "Event 1 of 2 x"]
        });
        assert_eq!(got, want);
        let report = Report {
            module_state: None,
            ..report
        };
        assert!(
            summary_json(&args, "", "", report, &[])
                .get("module_state")
                .unwrap()
                .is_null()
        );
    }

    #[test]
    fn diag_lines_are_read_from_a_file() {
        let dir = std::env::temp_dir().join(format!("s7daemon-diag-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("d.txt");
        fs::write(
            &file,
            "</EVENT_ID/>\r\nEvent 1 of 1 x\r\n01:02:03.456 AM\t12/07/2026\r\n",
        )
        .unwrap();
        assert_eq!(read_diag(&file), vec!["</EVENT_ID/>", "Event 1 of 1 x"]);
        assert!(read_diag(&dir.join("absent")).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
