//! The naming run of the Proposals view: `sclbench name` started from the
//! window, its progress read from what it prints, Cancel, and the proposals
//! read again when it ends.
//!
//! The run is a child process, as the chain is ([`crate::chain`]): the
//! library's `name` writes to the process's stdout and cannot be stopped,
//! while a child is killed with its whole process group. Its stdout and
//! stderr go to one log beside the store (`naming/gui-name.log`), read once
//! a second: `wave N/M: K units` on stderr as a wave starts, a `unit` or
//! `failed` line per unit and a `proposed` or `refused` line per name on
//! stdout as the wave ends, the JSON report last. The agent mode reads the
//! folder `sclbench export` draws: when it is missing or older than the
//! store, `export` runs first, into the same log.
//!
//! The model's settings are the user's `llm.toml`: the panel reads its model
//! and host to show where the code goes, never the key file.

use crate::process::{GRACE, terminate};
use gpui_kit::component::input::InputState;
use gpui_kit::*;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// How the model is asked: a conversation over the export, or one request
/// per unit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Agent,
    Single,
}

impl Mode {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Mode::Agent => "agent",
            Mode::Single => "single",
        }
    }

    pub(crate) fn parse(text: &str) -> Mode {
        match text {
            "single" => Mode::Single,
            _ => Mode::Agent,
        }
    }
}

/// What the user asked the run for.
#[derive(Clone, Debug)]
pub struct NameAsk {
    pub store: PathBuf,
    pub mode: Mode,
    pub export: PathBuf,
    pub model: String,
    pub jobs: String,
    /// `FB10 DB5`, commas or spaces between; empty: every block.
    pub blocks: String,
    pub replace: bool,
    /// The `llm.toml` the form wrote, given to the run so that it reads the
    /// settings file the window shows, not the one the command line would
    /// find by its own default path.
    pub config: Option<PathBuf>,
}

impl NameAsk {
    /// The command line of `sclbench name`.
    pub fn args(&self) -> Vec<String> {
        let mut args = vec!["name".into(), self.store.display().to_string()];
        args.extend(
            self.blocks
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter(|b| !b.is_empty())
                .map(str::to_owned),
        );
        match self.mode {
            Mode::Agent => args.extend(["--agent".into(), self.export.display().to_string()]),
            Mode::Single => args.push("--single".into()),
        }
        for (flag, value) in [("--model", &self.model), ("--jobs", &self.jobs)] {
            if !value.is_empty() {
                args.extend([flag.into(), value.clone()]);
            }
        }
        if self.replace {
            args.push("--replace".into());
        }
        if let Some(config) = &self.config {
            args.extend(["--config".into(), config.display().to_string()]);
        }
        args.push("--json".into());
        args
    }

    pub(crate) fn export_args(&self) -> Vec<String> {
        vec![
            "export".into(),
            self.store.display().to_string(),
            self.export.display().to_string(),
        ]
    }
}

/// Whether the export folder can be read by the model as it is.
#[derive(Debug, PartialEq, Eq)]
pub enum ExportNeed {
    Fresh,
    /// To be drawn first, and why.
    Draw(&'static str),
    /// An export of another store: drawing over it is not this panel's call.
    Foreign(String),
}

/// The record `sclbench export` leaves in its folder.
pub(crate) const RECORD: &str = ".sclbench/export.toml";
/// What the export's own write to the store after drawing may add to the
/// store's time: the store remembers the folder right after the record is written.
pub(crate) const SLACK: u64 = 2;

/// The store and the time `record` (the text of an export's record) names.
pub fn read_record(record: &str) -> (Option<String>, Option<u64>) {
    let field = |key: &str| {
        record
            .lines()
            .find_map(|l| l.strip_prefix(key)?.trim_start().strip_prefix('='))
            .map(str::trim)
    };
    let store = field("store")
        .and_then(|v| v.strip_prefix('"')?.strip_suffix('"'))
        .map(|v| v.replace("\\\\", "\\").replace("\\\"", "\""));
    let written = field("written_unix").and_then(|v| v.parse().ok());
    (store, written)
}

/// What the export in `dir` needs before a run, for `store` last changed at
/// `changed` (seconds since 1970).
pub fn export_need_of(record: Option<&str>, store: &Path, changed: u64) -> ExportNeed {
    let Some(record) = record else {
        return ExportNeed::Draw("no export yet");
    };
    match read_record(record) {
        (Some(of), _) if Path::new(&of) != store => ExportNeed::Foreign(of),
        (_, Some(written)) if written + SLACK >= changed => ExportNeed::Fresh,
        _ => ExportNeed::Draw("names changed since it was drawn"),
    }
}

pub(crate) fn export_need(store: &Path, dir: &Path) -> ExportNeed {
    let record = std::fs::read_to_string(dir.join(RECORD)).ok();
    let store =
        sclbench_cli::project::platform::canonicalize(store).unwrap_or_else(|_| store.to_owned());
    let changed = store_written(&store)
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    export_need_of(record.as_deref(), &store, changed)
}

/// When the project file was last written: SQLite may keep the latest writes in the WAL beside it.
pub(crate) fn store_written(store: &Path) -> Option<SystemTime> {
    let mut wal = store.as_os_str().to_owned();
    wal.push("-wal");
    [store, Path::new(&wal)]
        .iter()
        .filter_map(|p| std::fs::metadata(p).ok()?.modified().ok())
        .max()
}

/// The wave a run is in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wave {
    pub n: usize,
    pub of: usize,
    pub units: usize,
}

/// What the log of a run says so far.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub wave: Option<Wave>,
    /// Units done, the failed ones among them.
    pub units: usize,
    pub failed: usize,
    /// Names stored (or, in a dry run, that would be) and names refused.
    pub proposed: usize,
    pub refused: usize,
    /// Units that ended at their turn limit and run again.
    pub second_pass: Option<usize>,
    /// Why the run stopped before its end (`usage limit of PROVIDER`).
    pub stopped: Option<String>,
    pub nothing: bool,
    /// The line of `sclbench export`, when it drew the folder.
    pub export: Option<String>,
    /// The totals of the JSON report the run ends with.
    pub totals: Option<String>,
}

impl Progress {
    /// The run's share done, 0–100, by its waves (`wave 3 of 4` is half way: two of them ended);
    /// none before the first wave (the export, the plan), the bar indeterminate then.
    pub fn share(&self) -> Option<f32> {
        let w = self.wave.filter(|w| w.of > 0)?;
        Some(w.n.saturating_sub(1).min(w.of) as f32 * 100.0 / w.of as f32)
    }

    fn read(&mut self, line: &str) {
        let (head, rest) = line.split_once('\t').unwrap_or((line, ""));
        match head {
            "unit" => self.units += 1,
            "failed" => {
                self.units += 1;
                self.failed += 1;
                let why = rest.split_once('\t').map_or("", |(_, why)| why);
                if let Some(why) = why.strip_prefix("stopped: ") {
                    self.stopped = Some(why.to_owned());
                }
            }
            "proposed" | "would" => self.proposed += 1,
            "refused" => self.refused += 1,
            "export" => self.export = Some(rest.replace('\t', "  ")),
            _ => self.read_other(line),
        }
    }

    fn read_other(&mut self, line: &str) {
        if let Some(wave) = wave(line) {
            self.wave = Some(wave);
        } else if let Some(n) = line
            .strip_prefix("second pass: ")
            .and_then(|r| r.split(' ').next()?.parse().ok())
        {
            self.second_pass = Some(n);
        } else if let Some(why) = line.strip_prefix("stopped: ") {
            self.stopped = Some(why.to_owned());
        } else if line.starts_with("nothing to name") {
            self.nothing = true;
        } else if let Some(t) = line.starts_with('{').then(|| totals(line)).flatten() {
            // only the report: a later line opening with a brace keeps it
            self.totals = Some(t);
        }
    }
}

/// `wave 3/8: 9 units`.
pub(crate) fn wave(line: &str) -> Option<Wave> {
    let (count, units) = line.strip_prefix("wave ")?.split_once(": ")?;
    let (n, of) = count.split_once('/')?;
    Some(Wave {
        n: n.parse().ok()?,
        of: of.parse().ok()?,
        units: units.strip_suffix(" units")?.parse().ok()?,
    })
}

/// The totals line of the JSON report.
pub(crate) fn totals(line: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(line).ok()?;
    let n = |key: &str| {
        json.get(key)
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0)
    };
    let units = json
        .get("units")
        .and_then(|u| u.as_array())
        .map_or(0, Vec::len);
    let seconds = json.get("seconds").and_then(|s| s.as_f64()).unwrap_or(0.);
    Some(format!(
        "{} proposed, {} refused, {} of {units} units failed, {} requests ({} from cache), {seconds:.0} s",
        n("proposed"),
        n("refused"),
        n("failed"),
        n("requests"),
        n("cached"),
    ))
}

pub fn parse_log(text: &str) -> Progress {
    let mut progress = Progress::default();
    for line in text.lines() {
        progress.read(line.trim_end());
    }
    progress
}

/// The last `n` lines of the log as the panel shows them: tabs as spaces,
/// long lines cut, the JSON report (one long line) named, not shown.
pub fn tail(text: &str, n: usize) -> Vec<String> {
    const WIDTH: usize = 240;
    let mut lines: Vec<String> = text
        .lines()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .take(n)
        .map(|l| match l.starts_with('{') {
            true => "(the run's JSON report)".to_owned(),
            false => {
                let line = l.replace('\t', "  ");
                match line.char_indices().nth(WIDTH) {
                    Some((at, _)) => format!("{} ...", &line[..at]),
                    None => line,
                }
            }
        })
        .collect();
    lines.reverse();
    lines
}

/// The line the panel ends a run with.
pub fn ended(success: Option<bool>, p: &Progress, last: Option<&str>) -> String {
    if let Some(why) = &p.stopped {
        return format!(
            "Stopped: {why}. The names of the units done are stored; run again when the limit resets."
        );
    }
    let totals = p.totals.as_deref();
    match (success, totals) {
        (Some(true), _) if p.nothing => {
            "Nothing to name: every variable asked for has a name or a proposal.".to_owned()
        }
        (Some(true), Some(t)) => format!("Naming finished: {t}."),
        (Some(false), Some(t)) => format!("Naming finished with failed units: {t}."),
        (Some(true), None) => "Naming finished.".to_owned(),
        (Some(false), None) => format!("Naming failed: {}", last.unwrap_or("no output")),
        (None, _) => "The naming process was lost.".to_owned(),
    }
}

pub(crate) fn log_path(store: &Path) -> PathBuf {
    store
        .parent()
        .unwrap_or(Path::new("."))
        .join("naming")
        .join("gui-name.log")
}

pub(crate) fn default_export(store: &Path) -> PathBuf {
    store.parent().unwrap_or(Path::new(".")).join("export")
}

/// The model and host of the user's `llm.toml` (the file the form of step 4
/// writes), or why it cannot be read: its first line, without the format help
/// the command line adds.
pub(crate) fn read_config() -> Result<String, String> {
    let path = config_file();
    match sclbench_cli::naming::llm::config::load(path.as_deref()) {
        Ok(c) => Ok(format!("model {} at {}", c.model, c.host())),
        Err(e) => Err(format!(
            "No model settings: {} (sclbench name --help shows the format of {})",
            e.lines().next().unwrap_or(""),
            path.map_or_else(
                || "the llm.toml of sclbench".to_owned(),
                |p| p.display().to_string()
            )
        )),
    }
}

/// The settings file the run reads: the one the form of step 4 wrote, so that
/// a run started from the window uses what the window showed.
pub(crate) fn config_file() -> Option<PathBuf> {
    crate::platform::config_dir().map(|dir| dir.join("llm.toml"))
}

/// Which process of a run is going.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Phase {
    Export,
    Name,
}

pub struct NamingPanel {
    pub open: bool,
    pub(crate) mode: Mode,
    pub(crate) replace: bool,
    pub(crate) export: Entity<InputState>,
    pub(crate) model: Entity<InputState>,
    pub(crate) jobs: Entity<InputState>,
    pub(crate) blocks: Entity<InputState>,
    pub(crate) config: Result<String, String>,
    pub(crate) child: Option<Arc<Mutex<Child>>>,
    pub(crate) phase: Phase,
    /// The run asked for, kept for the `name` after an `export`.
    pub(crate) ask: Option<NameAsk>,
    pub(crate) started: Option<Instant>,
    /// How long the last run took, once it ended.
    pub(crate) took: Option<Duration>,
    pub(crate) progress: Progress,
    pub(crate) tail: Vec<String>,
    pub(crate) cancelled: bool,
    pub(crate) message: Option<String>,
    pub(crate) watch: Option<Task<()>>,
}

/// Log lines under the progress.
pub(crate) const TAIL: usize = 6;

impl Drop for NamingPanel {
    /// Closing the window stops the run: the SIGKILL has to be sent before
    /// the process ends and takes the threads with it.
    fn drop(&mut self) {
        if let Some(child) = &self.child {
            terminate(child, GRACE);
        }
    }
}

#[cfg(test)]
mod tests {
    // not a glob: gpui's own `test` would shadow the attribute
    use super::{
        ExportNeed, Mode, NameAsk, Progress, Wave, ended, export_need_of, parse_log, read_record,
        tail,
    };

    #[test]
    fn the_share_of_a_run_by_its_waves() {
        let at = |n, of| Progress {
            wave: Some(Wave { n, of, units: 9 }),
            ..Progress::default()
        };
        assert_eq!(Progress::default().share(), None);
        assert_eq!(at(1, 4).share(), Some(0.0));
        assert_eq!(at(3, 4).share(), Some(50.0));
        assert_eq!(at(0, 0).share(), None);
    }
    use crate::process::spawn_logged;
    #[cfg(unix)]
    use crate::process::{Exit, poll};
    use std::path::Path;
    use std::sync::Mutex;
    use std::time::Duration;

    fn ask(mode: Mode) -> NameAsk {
        NameAsk {
            store: "/p/a.sclb".into(),
            mode,
            export: "/p/export".into(),
            model: String::new(),
            jobs: "4".into(),
            blocks: "FB10, DB5".into(),
            replace: false,
            config: Some("/c/llm.toml".into()),
        }
    }

    /// A stub executable published atomically, written through a child process: the test
    /// process never holds a write descriptor another test's fork could inherit (ETXTBSY).
    #[cfg(unix)]
    fn write_script(path: &Path, body: &str) {
        use std::io::Write as _;
        use std::os::unix::fs::PermissionsExt as _;
        let name = path.file_name().expect("name").to_string_lossy();
        let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
        let mut child = std::process::Command::new("sh")
            .args(["-c", "cat > \"$1\"", "sh"])
            .arg(&tmp)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("writer");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(body.as_bytes())
            .expect("write script");
        assert!(child.wait().expect("writer wait").success());
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        std::fs::rename(&tmp, path).expect("rename script");
    }

    #[test]
    fn the_command_line_carries_what_was_asked() {
        let agent = ask(Mode::Agent);
        assert_eq!(
            agent.args().join(" "),
            "name /p/a.sclb FB10 DB5 --agent /p/export --jobs 4 --config /c/llm.toml --json"
        );
        let single = NameAsk {
            model: "p/m".into(),
            blocks: String::new(),
            replace: true,
            ..ask(Mode::Single)
        };
        assert_eq!(
            single.args().join(" "),
            "name /p/a.sclb --single --model p/m --jobs 4 --replace --config /c/llm.toml --json"
        );
        // no settings folder found: the command line's own default stands
        let no_config = NameAsk {
            config: None,
            ..ask(Mode::Agent)
        };
        assert!(!no_config.args().iter().any(|a| a == "--config"));
        assert_eq!(agent.export_args().join(" "), "export /p/a.sclb /p/export");
    }

    /// The run reads the file the form of step 4 wrote, with the path given:
    /// a `llm.toml` of a folder of this test, not the user's own.
    #[test]
    fn the_run_is_given_the_settings_file_it_reads() {
        let dir = std::env::temp_dir().join(format!("sclbench-gui-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let key = dir.join("llm.key");
        std::fs::write(&key, "sk-test\n").expect("key");
        let file = dir.join("llm.toml");
        std::fs::write(
            &file,
            format!(
                "base_url = \"https://llm.example/v1\"\nmodel = \"p/m\"\napi_key_file = \"{}\"\n",
                key.display()
            ),
        )
        .expect("config");
        let loaded = sclbench_cli::naming::llm::config::load(Some(&file)).expect("load");
        assert_eq!(
            (loaded.model.as_str(), loaded.host().as_str()),
            ("p/m", "llm.example")
        );
        let ask = NameAsk {
            config: Some(file.clone()),
            ..ask(Mode::Single)
        };
        let args = ask.args();
        let at = args.iter().position(|a| a == "--config").expect("flag");
        assert_eq!(args.get(at + 1), Some(&file.display().to_string()));
        std::fs::remove_dir_all(&dir).expect("clean");
    }

    #[test]
    fn an_export_is_drawn_when_missing_or_older_than_the_store() {
        let store = Path::new("/p/a.sclb");
        let record = "# Written by sclbench export\nstore = \"/p/a.sclb\"\nwritten_unix = 1000\n";
        let other = "store = \"/q/b.sclb\"\nwritten_unix = 1000\n";
        let cases = [
            (None, 900, ExportNeed::Draw("no export yet")),
            (Some(record), 900, ExportNeed::Fresh),
            // the export's own note in the store comes right after the record
            (Some(record), 1002, ExportNeed::Fresh),
            (
                Some(record),
                1003,
                ExportNeed::Draw("names changed since it was drawn"),
            ),
            (Some(other), 900, ExportNeed::Foreign("/q/b.sclb".into())),
            (
                Some("store = \"/p/a.sclb\"\n"),
                900,
                ExportNeed::Draw("names changed since it was drawn"),
            ),
        ];
        for (record, changed, want) in cases {
            assert_eq!(export_need_of(record, store, changed), want, "{record:?}");
        }
        assert_eq!(
            read_record("store = \"C:\\\\x\"\nwritten_unix = 7"),
            (Some("C:\\x".to_owned()), Some(7))
        );
    }

    /// The lines a run prints, stdout and stderr in one log, as the panel
    /// counts them.
    const RUN: &str = "note: the code of the project goes to llm.example\n\
        wave 1/3: 2 units\n\
        unit\tFB10\t2 proposed, 1 refused\n\
        proposed\t#11\tFB10 STAT0 \u{2192} Motor_On\t// runs the motor\tset in network 2\n\
        proposed\t#12\tFB10 STAT1 \u{2192} Motor_Off\t// \tcleared by the stop\n\
        refused\tFB10 STAT2 \u{2192} INT\ta keyword\n\
        failed\tDB5\tp/m: HTTP 500\n\
        wave 2/3: 1 units\n\
        second pass: 1 units ended at the turn limit\n";

    #[test]
    fn the_log_gives_wave_units_and_names() {
        let cases = [
            ("", Progress::default()),
            (
                RUN,
                Progress {
                    wave: Some(Wave {
                        n: 2,
                        of: 3,
                        units: 1,
                    }),
                    units: 2,
                    failed: 1,
                    proposed: 2,
                    refused: 1,
                    second_pass: Some(1),
                    ..Progress::default()
                },
            ),
            (
                "nothing to name: every variable asked for has a name or a proposal\n",
                Progress {
                    nothing: true,
                    ..Progress::default()
                },
            ),
            (
                "export\t/p/export\t9 files, 9 written, 0 removed, 0.4 s\nwave x/3: 1 units\n",
                Progress {
                    export: Some("/p/export  9 files, 9 written, 0 removed, 0.4 s".into()),
                    ..Progress::default()
                },
            ),
        ];
        for (text, want) in cases {
            assert_eq!(parse_log(text), want, "{text:?}");
        }
    }

    #[test]
    fn a_usage_limit_stops_the_run_and_says_so() {
        let text = "wave 1/2: 2 units\n\
            failed\tFC5\tstopped: usage limit of p\n\
            unit\tFC6\t1 proposed, 0 refused\n\
            proposed\t#3\tFC6 IN0 \u{2192} Start\t// \tread first\n\
            {\"failed\":1,\"proposed\":1,\"refused\":0,\"requests\":4,\"cached\":1,\"seconds\":12.4,\"units\":[{},{}]}\n\
            stopped: usage limit of p\n";
        let p = parse_log(text);
        assert_eq!(p.stopped.as_deref(), Some("usage limit of p"));
        assert_eq!(
            p.totals.as_deref(),
            Some("1 proposed, 0 refused, 1 of 2 units failed, 4 requests (1 from cache), 12 s")
        );
        assert!(ended(Some(false), &p, None).starts_with("Stopped: usage limit of p."));
    }

    #[test]
    fn the_end_of_a_run_is_told_in_a_line() {
        let done = Progress {
            totals: Some("3 proposed".into()),
            ..Progress::default()
        };
        let nothing = Progress {
            nothing: true,
            ..Progress::default()
        };
        let cases = [
            (Some(true), &done, None, "Naming finished: 3 proposed."),
            (
                Some(false),
                &done,
                None,
                "Naming finished with failed units: 3 proposed.",
            ),
            (
                Some(true),
                &nothing,
                None,
                "Nothing to name: every variable asked for has a name or a proposal.",
            ),
            (
                Some(false),
                &nothing,
                Some("x.sclb: no such file"),
                "Naming failed: x.sclb: no such file",
            ),
            (None, &done, None, "The naming process was lost."),
        ];
        for (success, p, last, want) in cases {
            assert_eq!(ended(success, p, last), want);
        }
    }

    #[test]
    fn the_tail_is_short_and_one_line_each() {
        let long = "x".repeat(300);
        let text = format!("a\tb\n\n{{\"units\":[]}}\n{long}\nlast\n");
        let lines = tail(&text, 3);
        assert_eq!(lines[0], "(the run's JSON report)");
        assert_eq!(lines[1].len(), 244);
        assert_eq!(lines[2], "last");
        assert_eq!(tail("a\tb\n", 6), ["a  b"]);
    }

    /// A stub in place of `sclbench`: it prints the lines of a run, on
    /// stdout and stderr as the real one does, and the log holds them all.
    #[cfg(unix)]
    #[test]
    fn a_stub_run_is_logged_and_read() {
        let dir = std::env::temp_dir().join(format!("sclbench-gui-naming-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let stub = dir.join("sclbench");
        let script = "#!/bin/sh\n\
            [ \"$1\" = name ] || exit 3\n\
            echo 'wave 1/1: 1 units' >&2\n\
            printf 'unit\\tFB1\\t1 proposed, 0 refused\\n'\n\
            printf 'proposed\\t#1\\tFB1 STAT0 -> Run\\t// on\\tset in OB1\\n'\n\
            echo '{\"proposed\":1,\"refused\":0,\"failed\":0,\"units\":[{}]}'\n";
        write_script(&stub, script);
        let log = dir.join("naming").join("gui-name.log");
        let args = ask(Mode::Agent).args();
        let mut child = spawn_logged(&stub, &args, &log, false).expect("spawn");
        assert!(child.wait().expect("wait").success());
        let p = parse_log(&std::fs::read_to_string(&log).expect("log"));
        assert_eq!((p.wave.map(|w| w.of), p.units, p.proposed), (Some(1), 1, 1));
        assert_eq!(
            ended(Some(true), &p, None),
            "Naming finished: 1 proposed, 0 refused, 0 of 1 units failed, 0 requests (0 from cache), 0 s."
        );
        // a second process appends: the export's lines stay above
        let mut again = spawn_logged(&stub, &["export".into()], &log, true).expect("spawn");
        assert_eq!(again.wait().expect("wait").code(), Some(3));
        assert_eq!(parse_log(&std::fs::read_to_string(&log).expect("log")), p);
        std::fs::remove_dir_all(&dir).expect("clean");
    }

    /// A stub whose `ready PID` publishes the sleeping process's pid atomically:
    /// the test sees the file only after the pid is written and the signal trap
    /// is in place.
    #[cfg(unix)]
    fn group_stub(dir: &Path, name: &str, script: &str) -> (Mutex<std::process::Child>, String) {
        let stub = dir.join(name);
        let pid_file = dir.join(format!("{name}.pid"));
        let tmp = dir.join(format!("{name}.pid.tmp"));
        let body = format!(
            "#!/bin/sh\nready() {{ echo \"$1\" > '{}' && mv '{}' '{}'; }}\n{script}\n",
            tmp.display(),
            tmp.display(),
            pid_file.display()
        );
        write_script(&stub, &body);
        let log = dir.join(format!("{name}.log"));
        let child = spawn_logged(&stub, &ask(Mode::Agent).args(), &log, false).expect("spawn");
        let started = std::time::Instant::now();
        while !pid_file.exists() && started.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(pid_file.exists(), "the stub published no pid");
        let pid = std::fs::read_to_string(&pid_file).expect("pid");
        (Mutex::new(child), pid.trim().to_owned())
    }

    /// Alive: present and neither a zombie (`Z`) nor being reaped (`X`), waited for a moment to go.
    #[cfg(unix)]
    fn still_alive(pid: &str) -> bool {
        let stat = Path::new("/proc").join(pid).join("stat");
        let alive = || {
            std::fs::read_to_string(&stat).is_ok_and(|s| {
                s.rsplit(')')
                    .next()
                    .is_some_and(|r| !r.trim_start().starts_with(['Z', 'X']))
            })
        };
        let since = std::time::Instant::now();
        while alive() && since.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(20));
        }
        alive()
    }

    #[cfg(unix)]
    #[test]
    fn cancel_stops_the_whole_group_even_a_member_deaf_to_term() {
        let dir = std::env::temp_dir().join(format!("sclbench-gui-cancel-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        // the child deaf to TERM itself; the child going at once, its
        // grandchild deaf to TERM left behind
        let cases = [
            ("deaf", "trap '' TERM\nsleep 30 &\nready $!\nwait"),
            ("orphan", "(trap '' TERM; ready $$; exec sleep 30) &\nwait"),
        ];
        for (name, script) in cases {
            let (child, sleeper) = group_stub(&dir, name, script);
            let started = std::time::Instant::now();
            super::terminate(&child, Duration::from_millis(300));
            assert!(started.elapsed() < Duration::from_secs(10), "{name}");
            let status = child.lock().expect("lock").try_wait().expect("wait");
            assert!(status.is_some_and(|s| !s.success()), "{name}");
            assert!(!still_alive(&sleeper), "{name}: the sleep is left");
        }
        std::fs::remove_dir_all(&dir).expect("clean");
    }

    /// Windows: Cancel ends the child and the process it started.
    #[cfg(windows)]
    #[test]
    fn cancel_ends_a_windows_child_with_its_tree() {
        let dir = std::env::temp_dir().join(format!("sclbench-gui-cancel-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        // A plain relative name keeps the cmd /C line free of inner quotes (Rust quotes the
        // whole argument); the atomic move publishes the marker only once ready.
        let name = format!("sclbench-gui-cancel-{}.ready", std::process::id());
        let tmp = format!("{name}.tmp");
        let marker = std::env::current_dir().expect("cwd").join(&name);
        let _ = std::fs::remove_file(&marker);
        let _ = std::fs::remove_file(&tmp);
        let line =
            format!("echo ready>{tmp} & move /Y {tmp} {name} >nul & ping -n 30 127.0.0.1 >nul");
        let args = ["/C".to_owned(), line];
        let child =
            spawn_logged(Path::new("cmd"), &args, &dir.join("c.log"), false).expect("spawn");
        let child = Mutex::new(child);
        let since = std::time::Instant::now();
        while !marker.exists() {
            assert!(
                since.elapsed() < Duration::from_secs(5),
                "the child never reached ping"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let started = std::time::Instant::now();
        super::terminate(&child, Duration::from_millis(300));
        assert!(started.elapsed() < Duration::from_secs(10));
        let status = child.lock().expect("lock").try_wait().expect("wait");
        assert!(status.is_some_and(|s| !s.success()));
        let _ = std::fs::remove_file(&marker);
        std::fs::remove_dir_all(&dir).expect("clean");
    }

    #[cfg(unix)]
    #[test]
    fn a_process_seen_ended_has_its_last_lines_read() {
        let dir = std::env::temp_dir().join(format!("sclbench-gui-poll-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let log = dir.join("gui-name.log");
        let args = [
            "-c".to_owned(),
            r#"echo '{"proposed":3,"units":[{}]}'"#.to_owned(),
        ];
        let child = spawn_logged(Path::new("/bin/sh"), &args, &log, false).expect("spawn");
        let child = Mutex::new(child);
        let since = std::time::Instant::now();
        let (exit, text) = loop {
            match poll(Some(&child), &log) {
                (Exit::Running, _) if since.elapsed() < Duration::from_secs(5) => {
                    std::thread::sleep(Duration::from_millis(10))
                }
                done => break done,
            }
        };
        assert!(matches!(exit, Exit::Done(s) if s.success()), "{exit:?}");
        assert!(
            parse_log(&text)
                .totals
                .is_some_and(|t| t.starts_with("3 proposed"))
        );
        // no process, or a handle a panic poisoned: ended, not waited for
        assert!(matches!(poll(None, &log).0, Exit::Broken(_)));
        let poisoned = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _held = child.lock().expect("lock");
            panic!("poisons the lock");
        }));
        assert!(poisoned.is_err());
        assert!(matches!(poll(Some(&child), &log).0, Exit::Broken(_)));
        std::fs::remove_dir_all(&dir).expect("clean");
    }

    #[test]
    fn a_later_brace_line_keeps_the_report() {
        let p = parse_log("{\"proposed\":2,\"units\":[{}]}\n{ not the report\n");
        assert!(p.totals.is_some_and(|t| t.starts_with("2 proposed")));
        assert_eq!(parse_log("{ not the report\n").totals, None);
    }

    #[test]
    fn modes_read_back() {
        for mode in [Mode::Agent, Mode::Single] {
            assert_eq!(Mode::parse(mode.code()), mode);
        }
        assert_eq!(Mode::parse(""), Mode::Agent);
    }
}
