//! `sclbench vm smoke`: a PLCSIM smoke test of a project in the guest (`tools/step7/plcsim_smoke.ps1`),
//! its summary and diagnostic buffer fetched and, with `--record`, put in the run ledger.

use super::guest::quote;
use super::markers;
use super::share::{StagedShare, release};
use super::site::{Context, Results, Spec};
use std::path::PathBuf;

pub struct Options {
    /// A guest path, or a folder name under `<work_guest>\sim`.
    pub project: String,
    pub template: Option<String>,
    pub iface: Option<u32>,
    pub program_path: Option<String>,
    pub seconds: Option<u32>,
    pub keep: bool,
    /// A test of the download's retry: this block's first download fails as a lost connection.
    pub test_abort: Option<String>,
    /// Leave the copies this run staged in the shared folder (`vm-in/`, `vm-out/`) in place.
    pub keep_share: bool,
    pub out: PathBuf,
    pub record: Option<PathBuf>,
    pub note: String,
}

/// What a smoke test left, fetched into `--out`.
pub struct Done {
    pub name: String,
    pub summary: Summary,
    pub json: PathBuf,
    /// The diagnostic buffer, when the CPU gave one.
    pub diag: Option<PathBuf>,
}

pub struct Summary {
    pub downloaded: u64,
    pub failed: u64,
    /// Downloads tried again after a connection error; 0 from a script that did not count them.
    pub retries: u64,
    pub state_end: String,
    pub diag_events: usize,
}

pub fn parse_summary(json: &str) -> Result<Summary, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("smoke json: {e}"))?;
    Ok(Summary {
        downloaded: v["download"]["ok"].as_u64().unwrap_or(0),
        failed: v["download"]["failed"].as_u64().unwrap_or(0),
        retries: v["download"]["retries"].as_u64().unwrap_or(0),
        state_end: v["state_end"].as_str().unwrap_or("").to_string(),
        diag_events: v["diag"].as_array().map_or(0, |d| {
            d.iter()
                .filter(|l| l.as_str().is_some_and(|l| l.starts_with("Event ")))
                .count()
        }),
    })
}

/// What `vm smoke` prints of a test; retries only when there were some.
fn result_line(name: &str, s: &Summary) -> String {
    let retries = match s.retries {
        0 => String::new(),
        n => format!(" retries {n}"),
    };
    format!(
        "smoke {name}: download ok {} failed {}{retries}, state end {}, {} diagnostic events",
        s.downloaded, s.failed, s.state_end, s.diag_events
    )
}

/// The letters and digits of the project folder's name: the files of the smoke test are named
/// after it. A folder named in another script (Cyrillic, say) keeps none, and `smoke` is used.
pub fn plain_name(folder: &str) -> String {
    let name: String = folder
        .chars()
        .filter(|c: &char| c.is_ascii_alphanumeric())
        .collect();
    match name.is_empty() {
        true => "smoke".to_string(),
        false => name,
    }
}

/// The arguments after `-Project` and `-Out` of plcsim_smoke.ps1.
pub fn script_args(options: &Options) -> Result<String, String> {
    let mut args = String::new();
    if let Some(t) = &options.template {
        args += &format!(" -Template {}", quote(t)?);
    }
    if let Some(p) = &options.program_path {
        args += &format!(" -ProgramPath {}", quote(p)?);
    }
    if let Some(i) = options.iface {
        args += &format!(" -Iface {i}");
    }
    if let Some(s) = options.seconds {
        args += &format!(" -Seconds {s}");
    }
    if options.keep {
        args += " -Keep";
    }
    if let Some(block) = &options.test_abort {
        args += &format!(" -TestAbort {}", quote(block)?);
    }
    Ok(args)
}

/// What this run put in the shared folder: its launcher and the copies of the files fetched.
fn staged_files(shared_root: PathBuf, tag: &str, got: &[PathBuf]) -> StagedShare {
    let mut staged = StagedShare::new(shared_root);
    staged.record_rel_file(format!("vm-in/launcher-{tag}.ps1"));
    for name in got.iter().filter_map(|p| p.file_name()) {
        staged.record_rel_file(std::path::Path::new("vm-out").join(name));
    }
    staged
}

/// Runs the smoke test and fetches its files; prints and records nothing.
pub fn perform(cx: &Context, options: &Options) -> Result<Done, String> {
    let cfg = cx.cfg;
    let sim = format!("{}\\sim", cfg.work_guest);
    let project = match options.project.contains(['\\', ':']) {
        true => options.project.clone(),
        false => format!("{sim}\\{}", options.project),
    };
    let name = plain_name(project.rsplit('\\').next().unwrap_or("smoke"));
    let out = format!("{sim}\\{name}.txt");
    let scripts = cx.site.put_scripts(cfg)?;
    let prepare = format!(
        "New-Item -ItemType Directory -Force {step_q} | Out-Null; Copy-Item ({scripts_q}+'\\*') ({step_q}+'\\') -Force",
        step_q = quote(&format!("{sim}\\step7"))?,
        scripts_q = quote(&scripts)?,
    );
    let launcher = format!(
        "& {} -Project {} -Out {}{}\r\n",
        quote(&format!("{sim}\\step7\\plcsim_smoke.ps1"))?,
        quote(&project)?,
        quote(&out)?,
        script_args(options)?
    );
    let tag = format!("smoke-{name}");
    let json_name = format!("{name}-smoke.json");
    let (from_json, from_diag) = (format!("{out}.json"), format!("{out}.diag.txt"));
    let (log_name, diag_name) = (
        format!("{name}-smoke.txt"),
        format!("{name}-smoke.diag.txt"),
    );
    let others = [
        (out.as_str(), log_name.as_str()),
        (from_diag.as_str(), diag_name.as_str()),
    ];
    let results = Results {
        dir: &options.out,
        summary: (&from_json, &json_name),
        others: &others,
    };
    let spec = Spec {
        task: &cfg.smoke_task,
        launcher: &cfg.smoke_launcher,
        launcher_text: &launcher,
        log: &out,
        end_pattern: &markers::SMOKE.end_pattern(),
        prepare: &prepare,
        stale: &[
            out.clone(),
            format!("{out}.json"),
            format!("{out}.diag.txt"),
        ],
        tag: &tag,
        results,
    };
    cx.site.run(cx, &spec)?;
    let fetched = cx.site.fetch(cx, &results.files(), &options.out);
    if let Ok(got) = &fetched {
        let root = cx.site.shared_root(cfg)?;
        release(&staged_files(root, &tag, got), options.keep_share, &fetched);
    }
    let got = fetched?;
    let json = got
        .iter()
        .find(|p| p.ends_with(&json_name))
        .ok_or("the smoke wrote no json (see its log in --out)")?;
    let summary = parse_summary(&std::fs::read_to_string(json).map_err(|e| e.to_string())?)?;
    let diag = got.iter().find(|p| p.ends_with(&diag_name)).cloned();
    Ok(Done {
        json: json.clone(),
        name,
        summary,
        diag,
    })
}

/// `sclbench vm smoke`: the smoke test, its result printed and, with `record`, put in the ledger.
pub fn run(cx: &Context, options: &Options) -> Result<(), String> {
    let done = perform(cx, options)?;
    println!("{}", result_line(&done.name, &done.summary));
    println!("summary: {}", done.json.display());
    super::record(options.record.as_deref(), &done.json, &options.note)?;
    verdict_error(&done.name, &done.json)
}

/// A smoke test whose summary's verdict is `failed` (no block downloaded, a step failed) is an
/// error of `vm smoke`, as the chain takes it: printed and recorded first.
fn verdict_error(name: &str, json: &std::path::Path) -> Result<(), String> {
    let parsed = crate::project::runs::read_summary(json, sclbench_db::RunKind::Smoke)?;
    match parsed.verdict {
        sclbench_db::Verdict::Failed => Err(format!("smoke {name} failed: {}", parsed.summary)),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Options {
        Options {
            project: "p".into(),
            template: None,
            iface: None,
            program_path: None,
            seconds: None,
            keep: false,
            test_abort: None,
            keep_share: false,
            out: ".".into(),
            record: None,
            note: String::new(),
        }
    }

    #[test]
    fn a_name_that_keeps_no_letter_falls_back() {
        assert_eq!(plain_name("p-1"), "p1");
        assert_eq!(plain_name("\u{41f}\u{440}\u{43e}\u{435}\u{43a}\u{442}"), "smoke");
        assert_eq!(plain_name(""), "smoke");
    }

    #[test]
    fn summary_reads_the_log_json() {
        let s = parse_summary(r#"{"kind":"smoke","download":{"ok":217,"failed":0},"state_end":"RUN_P","diag":["Event 1 of 2 x","text","Event 2 of 2 y"]}"#).unwrap();
        assert_eq!(
            (s.downloaded, s.failed, s.state_end.as_str(), s.diag_events),
            (217, 0, "RUN_P", 2)
        );
    }

    #[test]
    fn retries_are_read_and_an_older_json_has_none() {
        // (download object, retries, what the line says of the download)
        let cases = [
            (r#"{"ok":5,"failed":0}"#, 0, "download ok 5 failed 0, "),
            (
                r#"{"ok":5,"failed":0,"retries":0}"#,
                0,
                "download ok 5 failed 0, ",
            ),
            (
                r#"{"ok":5,"failed":1,"retries":2}"#,
                2,
                "failed 1 retries 2, ",
            ),
        ];
        for (download, retries, said) in cases {
            let s = parse_summary(&format!(r#"{{"kind":"smoke","download":{download}}}"#)).unwrap();
            assert_eq!(s.retries, retries, "{download}");
            let line = result_line("p", &s);
            assert!(line.contains(said), "{line}");
        }
    }

    const SCRIPT: &str = include_str!("../../../../../tools/step7/plcsim_smoke.ps1");

    #[test]
    fn the_script_retries_a_download_over_a_reopened_project_and_counts_it() {
        for part in [
            "function Reopen-Online",
            "try { Download-Block $name; $ok++ }",
            "say \"retry ${name}: ",
            "try { Reopen-Online }",
            "$attempt -ge 2",
            "retries $($script:retries)",
            "retries = $script:retries",
            "[string] $TestAbort",
        ] {
            assert!(SCRIPT.contains(part), "{part}");
        }
        assert!(
            !SCRIPT.contains(".Remove($"),
            "Projects.Remove deletes the project"
        );
    }

    /// A line another program's hold on the log refuses is written again, never thrown: `done`
    /// is such a line, and a job without it stalls.
    #[test]
    fn the_scripts_try_a_log_line_again() {
        let import = include_str!("../../../../../tools/step7/import_build.ps1");
        for script in [SCRIPT, import] {
            assert!(
                script.contains("-Encoding UTF8 -ErrorAction Stop; return }")
                    && script.contains("catch { Start-Sleep -Milliseconds"),
            );
            assert_eq!(script.matches("Add-Content -Path").count(), 1);
        }
    }

    /// The script's pattern, which .NET and this regex read alike.
    #[test]
    fn only_a_connection_error_is_retried() {
        let pattern = SCRIPT
            .lines()
            .find_map(|l| l.strip_prefix("$connectionError = '"))
            .and_then(|l| l.trim_end().strip_suffix('\''))
            .unwrap();
        let pattern = regex::Regex::new(pattern).unwrap();
        // (COM error text, retried); the first is holdout C's
        let cases = [
            ("Online: Connection aborted", true),
            ("The connection to the module was lost.", true),
            ("Lost connection", true),
            ("Time-out while waiting for the module", true),
            ("The operation timed out", true),
            ("Timeout", true),
            ("Online: the module is password protected", false),
            ("The block is protected", false),
            ("No connection to the partner is configured", false),
            (
                "Error HRESULT E_FAIL has been returned from a call to a COM component.",
                false,
            ),
        ];
        for (text, retried) in cases {
            assert_eq!(pattern.is_match(text), retried, "{text}");
        }
    }

    #[test]
    fn arguments_are_quoted_and_ordered() {
        assert_eq!(script_args(&options()).unwrap(), "");
        let o = Options {
            template: Some(r"C:\t'x".into()),
            iface: Some(1),
            keep: true,
            test_abort: Some("OB1".into()),
            ..options()
        };
        assert_eq!(
            script_args(&o).unwrap(),
            r" -Template 'C:\t''x' -Iface 1 -Keep -TestAbort 'OB1'"
        );
    }

    fn share_with_smoke_files(tmp: &std::path::Path) -> PathBuf {
        let shared = tmp.join("shared");
        std::fs::create_dir_all(shared.join("vm-in")).unwrap();
        std::fs::create_dir_all(shared.join("vm-out")).unwrap();
        for f in [
            "vm-in/launcher-smoke-demo.ps1",
            "vm-in/launcher-smoke-other.ps1",
            "vm-out/demo-smoke.txt",
            "vm-out/demo-smoke.json",
            "vm-out/demo-smoke.diag.txt",
            "vm-out/other-smoke.json",
        ] {
            std::fs::write(shared.join(f), "x").unwrap();
        }
        shared.canonicalize().unwrap()
    }

    fn got() -> Vec<PathBuf> {
        ["json", "txt", "diag.txt"]
            .iter()
            .map(|e| PathBuf::from(format!("/host/out/demo-smoke.{e}")))
            .collect()
    }

    #[test]
    fn staged_are_the_launcher_and_the_fetched_files() {
        let tmp = crate::project::vm::share::TempDir::new("smoke-staged");
        let shared = share_with_smoke_files(&tmp.0);
        let staged = staged_files(shared.clone(), "smoke-demo", &got());
        let mut files = staged.files.clone();
        files.sort();
        let mut want: Vec<PathBuf> = [
            "vm-in/launcher-smoke-demo.ps1",
            "vm-out/demo-smoke.txt",
            "vm-out/demo-smoke.json",
            "vm-out/demo-smoke.diag.txt",
        ]
        .iter()
        .map(|f| shared.join(f))
        .collect();
        want.sort();
        assert_eq!(files, want);
        assert!(staged.dirs.is_empty());
    }

    #[test]
    fn cleanup_stays_inside_the_share_and_on_own_files() {
        let tmp = crate::project::vm::share::TempDir::new("smoke-clean");
        let shared = share_with_smoke_files(&tmp.0);
        let outside = tmp.0.join("outside.txt");
        std::fs::write(&outside, "keep").unwrap();
        // a fetched file name cannot lead out of vm-out/; the share root itself is refused
        let mut staged = staged_files(shared.clone(), "smoke-demo", &got());
        staged.record_file(shared.clone());
        staged.record_file(outside.clone());
        staged.record_rel_file("../outside.txt");
        release(&staged, false, &Ok::<(), String>(()));
        assert!(!shared.join("vm-in/launcher-smoke-demo.ps1").exists());
        assert!(!shared.join("vm-out/demo-smoke.json").exists());
        assert!(!shared.join("vm-out/demo-smoke.diag.txt").exists());
        assert!(shared.join("vm-in/launcher-smoke-other.ps1").exists());
        assert!(shared.join("vm-out/other-smoke.json").exists());
        assert!(outside.exists());
    }

    #[test]
    fn nothing_is_removed_after_a_failed_fetch_or_with_keep_share() {
        let tmp = crate::project::vm::share::TempDir::new("smoke-keep");
        let shared = share_with_smoke_files(&tmp.0);
        let staged = staged_files(shared.clone(), "smoke-demo", &got());
        release(&staged, false, &Err::<(), String>("fetch failed".into()));
        release(&staged, true, &Ok::<(), String>(()));
        for f in &staged.files {
            assert!(f.exists(), "{}", f.display());
        }
    }

    /// The verdict the ledger and the chain give a summary decides `vm smoke`'s exit: a test that
    /// downloaded no block or failed a step is an error, one with some blocks failed (`differs`,
    /// an upload's F-blocks) is not.
    #[test]
    fn a_failed_smoke_is_an_error() {
        let tmp = crate::project::vm::share::TempDir::new("smoke-verdict");
        let step = |outcome| format!(r#"{{"item":"run","outcome":"{outcome}","note":"x"}}"#);
        // (download, step outcome, an error)
        let cases = [
            (r#"{"ok":5,"failed":0}"#, "ok", false),
            (r#"{"ok":5,"failed":2}"#, "ok", false),
            (r#"{"ok":0,"failed":0}"#, "ok", true),
            (r#"{"ok":0,"failed":5}"#, "ok", true),
            (r#"{"ok":5,"failed":0}"#, "fail", true),
        ];
        for (download, outcome, error) in cases {
            let json = tmp.0.join("p-smoke.json");
            let text = format!(
                r#"{{"kind":"smoke","download":{download},"state_end":"RUN_P","steps":[{}],"diag":[]}}"#,
                step(outcome)
            );
            std::fs::write(&json, text).unwrap();
            let got = verdict_error("p", &json);
            assert_eq!(got.is_err(), error, "{download} {outcome}: {got:?}");
        }
        let missing = verdict_error("p", &tmp.0.join("absent.json"));
        assert!(missing.is_err());
    }
}
