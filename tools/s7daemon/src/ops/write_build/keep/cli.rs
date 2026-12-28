use crate::desktop::title::ProjectRef;
use crate::ops::sclbench_exe::Sclbench;
use crate::ops::write_build::Host;
use crate::ops::write_build::checks::Seen;
use crate::step7::Step7;
use std::path::{Path, PathBuf};

use super::outcome::KeepRequest;
use super::run::run_keep_with_lock;

/// The STEP 7 host of `s7daemon-cli keep-original` and of a test through the command line.
pub struct CliKeepHost {
    pub setup: crate::step7::ComSetup,
    pub seen: Seen,
    pub git: String,
}

impl CliKeepHost {
    pub fn new(setup: crate::step7::ComSetup, git: &str) -> CliKeepHost {
        #[cfg(windows)]
        let seen = crate::desktop::win::look_seen();
        #[cfg(not(windows))]
        let seen = Seen {
            processes: Vec::new(),
            windows: Vec::new(),
            step7_dir: Some("STEP 7".into()),
            unwritable: Vec::new(),
        };
        CliKeepHost {
            setup,
            seen,
            git: git.into(),
        }
    }
}

impl Host for CliKeepHost {
    fn look(&mut self) -> Seen {
        self.seen.clone()
    }

    fn add_project(&mut self, _: &ProjectRef, _: &Path) -> Result<String, String> {
        Err("keep-original does not add projects".into())
    }

    fn importer(
        &mut self,
        _: &crate::ops::write_build::ImportJob,
    ) -> Result<Box<dyn Step7>, String> {
        Err("keep-original does not import".into())
    }

    fn step7(&mut self, copy: &ProjectRef) -> Box<dyn Step7> {
        crate::step7::session::connect(self.setup.clone(), copy.clone())
    }

    fn git(&self) -> String {
        self.git.clone()
    }
}

pub const USAGE: &str =
    "usage: s7daemon-cli keep-original --sclb PLANT.sclb --block FC100 [--reason T] [--plc ID] [--dry-run] [--text]
  keep-original    put the stored original of one block into the written copy, cut its source units,
                   and record the keep; --dry-run checks and prints what would happen
Exit code 0: done (or the dry run passed); 1: failed or refused; 2: usage.";

struct CliArgs {
    sclb: PathBuf,
    block: String,
    reason: String,
    plc: Option<String>,
    dry_run: bool,
    text: bool,
}

fn parse_cli(args: &[String]) -> Result<CliArgs, String> {
    let mut sclb: Option<PathBuf> = None;
    let mut block: Option<String> = None;
    let mut reason = String::new();
    let mut plc = None;
    let mut dry_run = false;
    let mut text = false;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        let mut value = || -> Result<String, String> {
            i += 1;
            args.get(i)
                .cloned()
                .ok_or_else(|| format!("{arg} needs a value"))
        };
        match arg {
            "--sclb" => sclb = Some(PathBuf::from(value()?)),
            "--block" => block = Some(value()?),
            "--reason" => reason = value()?,
            "--plc" => plc = Some(value()?),
            "--dry-run" => dry_run = true,
            "--text" => text = true,
            other => return Err(format!("unknown argument {other:?}")),
        }
        i += 1;
    }
    let sclb = sclb.ok_or("--sclb PATH is needed")?;
    let block = block.ok_or("--block NAME is needed")?;
    if block.trim().is_empty() {
        return Err("--block NAME is needed".into());
    }
    Ok(CliArgs {
        sclb,
        block,
        reason,
        plc,
        dry_run,
        text,
    })
}

/// `s7daemon-cli keep-original …`: prints JSON (or text) and returns the exit code.
pub fn cli_main_with(
    args: &[String],
    setup: crate::step7::ComSetup,
    sclbench: Result<PathBuf, String>,
    git: &str,
    lock: &sclbench_link::lock::WriteLock,
) -> i32 {
    let parsed = match parse_cli(args) {
        Ok(parsed) => parsed,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return 2;
        }
    };
    let exe = match sclbench {
        Ok(exe) => exe,
        Err(why) => {
            eprintln!("{why}");
            return 1;
        }
    };
    let mut host = CliKeepHost::new(setup, git);
    let mut scl = Sclbench { exe };
    let mut progress = |line: &str| eprintln!("{line}");
    let mut step = |name: &str, outcome: &str| eprintln!("{name}: {outcome}");
    let request = KeepRequest {
        sclb: &parsed.sclb,
        block: &parsed.block,
        reason: &parsed.reason,
        plc: parsed.plc.as_deref(),
        dry_run: parsed.dry_run,
        expect_fingerprint: None,
        progress: &mut progress,
        step: &mut step,
    };
    let result = run_keep_with_lock(request, &mut host, &mut scl, lock);
    match result {
        Ok(out) => {
            if parsed.text {
                print!("{}", out.text());
            } else {
                println!("{}", out.json());
            }
            if out.ok { 0 } else { 1 }
        }
        Err(why) => {
            let value = serde_json::json!({
                "action": "keep_original",
                "ok": false,
                "block": parsed.block,
                "dry_run": parsed.dry_run,
                "error": why,
                "summary": why,
            });
            if parsed.text {
                eprintln!("keep-original FAILED\n{why}");
            } else {
                println!("{value}");
            }
            1
        }
    }
}
