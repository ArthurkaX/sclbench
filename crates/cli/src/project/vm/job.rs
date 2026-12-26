//! A job of the interactive session: a launcher is put where the scheduled task looks for it, the
//! task is started, and the log is watched until it ends, stalls or the time is out. The Rust
//! programs a job runs are put into the shared folder by `put_tools` and copied by its prepare.

use super::config::VmConfig;
use super::dialogs;
use super::guest::quote;
use super::hygiene;
use super::site::{
    Context, READY, Site, Spec, StagedBuild, check_launch_prepared, copy_tree, stale_removal,
};
use super::stall;
use super::watch::{CRASH_AFTER, Ended, Limits, probe_script, wait};
use std::path::{Path, PathBuf};

/// A guest path of the shared folder for the host path `relative` under it.
pub fn shared_guest(cfg: &VmConfig, relative: &str) -> String {
    format!("{}\\{}", cfg.shared_guest, relative.replace('/', "\\"))
}

/// Writes `content` at `relative` under the shared folder; returns the guest path of it.
pub fn put_shared(cfg: &VmConfig, relative: &str, content: &str) -> Result<String, String> {
    let path = cfg.shared_host.join(relative);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(&path, content).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(shared_guest(cfg, relative))
}

const SHORT: std::time::Duration = std::time::Duration::from_secs(120);
const COPY: std::time::Duration = std::time::Duration::from_secs(1800);

/// Guest command that keeps the launcher the task is about to replace: other local workflows own
/// that file. A copy left by an earlier run that died is the original and is kept.
pub fn save_launcher_script(launcher: &str) -> Result<String, String> {
    let (l, saved) = (quote(launcher)?, quote(&format!("{launcher}.sclb-saved"))?);
    Ok(format!(
        "if ((Test-Path {l}) -and !(Test-Path {saved})) {{ Copy-Item {l} {saved} -Force }}"
    ))
}

/// Puts the saved launcher back; prints `restored` or `nothing saved`.
pub fn restore_launcher_script(launcher: &str) -> Result<String, String> {
    let (l, saved) = (quote(launcher)?, quote(&format!("{launcher}.sclb-saved"))?);
    Ok(format!(
        "if (Test-Path {saved}) {{ Move-Item {saved} {l} -Force; if ($?) {{ 'restored' }} else {{ 'RESTORE-FAILED' }} }} else {{ 'nothing saved' }}"
    ))
}

fn restore(cx: &Context, launcher: &str) {
    let result = restore_launcher_script(launcher)
        .and_then(|s| cx.guest.exec(&s, SHORT))
        .map(|o| o.out.trim().to_string());
    match result.as_deref() {
        Ok("restored") | Ok("nothing saved") => {}
        other => eprintln!(
            "WARNING: the launcher {launcher} was NOT restored ({}): put back {launcher}.sclb-saved by hand",
            other.unwrap_or_else(|e| e.as_str())
        ),
    }
}

/// The guest command before `schtasks /Run`: prepare, keep the old launcher, put ours, remove the
/// old results. Any failing step stops it (`Stop`) before the marker is printed.
fn launch_script(spec: &Spec, staged: &str) -> Result<String, String> {
    let launcher_dir = spec.launcher.rsplit_once('\\').map_or(".", |(d, _)| d);
    let mut script = format!(
        "$ErrorActionPreference='Stop'; {}; {}; New-Item -ItemType Directory -Force {} | Out-Null; Copy-Item {} {} -Force;",
        spec.prepare,
        save_launcher_script(spec.launcher)?,
        quote(launcher_dir)?,
        quote(staged)?,
        quote(spec.launcher)?
    );
    script += &stale_removal(spec.stale)?;
    script += &format!(" '{READY}'");
    Ok(script)
}

fn run(cx: &Context, spec: &Spec) -> Result<(), String> {
    let result = run_job(cx, spec);
    restore(cx, spec.launcher);
    result
}

fn run_job(cx: &Context, spec: &Spec) -> Result<(), String> {
    let (guest, cfg) = (cx.guest, cx.cfg);
    hygiene::before_job(
        guest,
        cfg,
        &hygiene::BeforeJob {
            fix_acl: cx.fix_acl,
            kill: cx.kill_step7,
            tasks: cx.all_tasks,
        },
    )?;
    let staged = put_shared(
        cfg,
        &format!("vm-in/launcher-{}.ps1", spec.tag),
        spec.launcher_text,
    )?;
    let prepared = guest.exec(&launch_script(spec, &staged)?, COPY)?;
    check_launch_prepared(&prepared)?;
    let run = guest.exec(
        &format!("schtasks /Run /TN {} 2>&1", quote(spec.task)?),
        SHORT,
    )?;
    if run.exit != 0 {
        return Err(format!(
            "schtasks /Run {} failed: {}",
            spec.task,
            run.out.trim()
        ));
    }
    let limits = Limits {
        poll: cfg.poll,
        stall: cfg.stall,
        max: cfg.max,
        crash: CRASH_AFTER,
    };
    let started = std::time::Instant::now();
    let ended = wait(
        guest,
        &probe_script(spec.log, spec.end_pattern, spec.progress_log)?,
        &limits,
        spec.progress_log.is_some(),
        |len, line| match line {
            Some(line) => eprintln!("[{:>4} s] {line}", started.elapsed().as_secs()),
            None => eprintln!("[{:>4} s] log {len} bytes", started.elapsed().as_secs()),
        },
        || hygiene::crash_box(guest, cfg, None),
    )
    .map_err(|e| {
        // the job may still run: stop it if the guest lets us
        let _ = hygiene::after_stall(guest, cfg, cx.all_tasks);
        format!("{e}; STEP 7 and PLCSIM processes stopped if the guest still answered")
    })?;
    match ended {
        Ended::Done => Ok(()),
        Ended::Crashed(crash) => {
            let result = crash_message(cx, spec, &crash);
            let _ = hygiene::after_stall(guest, cfg, cx.all_tasks);
            result
        }
        Ended::Stalled(len) => on_stall(cx, spec, len),
        Ended::TimedOut => {
            let rescued = stall::rescue(cx, &spec.results);
            let _ = hygiene::after_stall(guest, cfg, cx.all_tasks);
            Err(format!(
                "not done in {} min; processes stopped\n{}",
                cfg.max.as_secs() / 60,
                rescued.said()
            ))
        }
    }
}

/// A log that stopped growing: the job's files are fetched first. With a whole summary the job is
/// over and only its end line is missing, so its task is ended and it counts as done; else
/// everything is stopped.
fn on_stall(cx: &Context, spec: &Spec, len: u64) -> Result<(), String> {
    let rescued = stall::rescue(cx, &spec.results);
    if rescued.finished {
        stall::warn_finished(cx.cfg, len);
        if let Err(e) = hygiene::end_tasks(cx.guest, cx.all_tasks) {
            eprintln!("WARNING: the job's task was not ended: {e}");
        }
        return Ok(());
    }
    Err(format!(
        "{}\nSTEP 7 and PLCSIM processes stopped.\n{}",
        hygiene::stalled(cx.guest, cx.cfg, cx.all_tasks, spec.log, len),
        rescued.said()
    ))
}

/// The helper showing a crash box is ended first (its PID only); its daemon then sees the closed
/// pipe and writes `import.json`. Wait up to `cx.crash_wait` for it, fetch the summary, transcript
/// and `import.log`, and build the error with the box's text and the summary's `error`
/// (`stopped at BLOCK`). The caller stops what is left of the job after this returns.
pub(super) fn crash_message(
    cx: &Context,
    spec: &Spec,
    crash: &dialogs::Crash,
) -> Result<(), String> {
    if let Err(e) = hygiene::end_pid(cx.guest, crash.pid) {
        eprintln!("WARNING: the process showing the crash box was not ended: {e}");
    }
    let summary = wait_summary(cx, spec, cx.crash_wait);
    let log_name = format!(
        "{}-import.log",
        spec.tag.strip_prefix("import-").unwrap_or(spec.tag)
    );
    let mut files = spec.results.files();
    if let Some(path) = spec.progress_log {
        files.push((path, &log_name));
    }
    let fetched = match cx.site.fetch(cx, &files, spec.results.dir) {
        Ok(paths) => paths,
        Err(e) => {
            eprintln!("WARNING: the job's files were not fetched: {e}");
            vec![]
        }
    };
    let summary_file = summary.clone().or_else(|| {
        fetched
            .iter()
            .find(|p| p.file_name().and_then(|n| n.to_str()) == Some(spec.results.summary.1))
            .cloned()
    });
    let error = summary_file
        .as_deref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| {
            v.get("error")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
        })
        .filter(|e| !e.trim().is_empty());
    let mut lines = vec![format!("the helper showed a crash box: {}", crash.text())];
    match (summary_file.is_some(), error) {
        (_, Some(why)) => lines.push(format!("the import stopped: {why}")),
        (true, None) => lines.push("the import wrote its summary without an error".into()),
        (false, None) => {
            let wait = match cx.crash_wait.subsec_millis() == 0 {
                true => format!("{} s", cx.crash_wait.as_secs()),
                false => format!("{} ms", cx.crash_wait.as_millis()),
            };
            lines.push(format!(
                "the import wrote no import.json within {wait} after the helper was ended"
            ));
            if let Some(log) = fetched
                .iter()
                .find(|p| p.file_name().and_then(|n| n.to_str()) == Some(log_name.as_str()))
                && let Ok(text) = std::fs::read_to_string(log)
                && let Some(last) = text.lines().map(str::trim).rfind(|l| !l.is_empty())
            {
                lines.push(format!("last line of import.log: {last}"));
            }
        }
    }
    if !fetched.is_empty() {
        let names: Vec<String> = fetched.iter().map(|p| p.display().to_string()).collect();
        lines.push(format!("Fetched: {}", names.join(", ")));
    }
    Err(lines.join("\n"))
}

/// Waits for the daemon's `import.json` to be whole (a summary with `finished`, error or not).
fn wait_summary(cx: &Context, spec: &Spec, wait: std::time::Duration) -> Option<PathBuf> {
    let one = [spec.results.summary];
    let deadline = std::time::Instant::now() + wait;
    loop {
        if let Ok(got) = cx.site.fetch(cx, &one, spec.results.dir)
            && let Some(path) = got.first().filter(|p| stall::written(p))
        {
            return Some(path.clone());
        }
        let now = std::time::Instant::now();
        if now >= deadline {
            return None;
        }
        std::thread::sleep((deadline - now).min(std::time::Duration::from_millis(200)));
    }
}

/// Copies guest files to the shared folder (`vm-out/`) and then to `out_dir`; returns the host paths.
fn fetch(cx: &Context, files: &[(&str, &str)], out_dir: &Path) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let mut got = vec![];
    // an earlier run's copy in vm-out/ is removed first: after a failed copy it would pass for
    // this run's (a stale summary would call a stalled job finished)
    for (guest_path, host_name) in files {
        let staged = format!("vm-out/{host_name}");
        let to = shared_guest(cx.cfg, &staged);
        let script = format!(
            "New-Item -ItemType Directory -Force (Split-Path {to}) | Out-Null; Remove-Item {to} -Force -EA 0; \
             if (Test-Path {from}) {{ Copy-Item {from} {to} -Force; if ($?) {{ 'copied' }} }} else {{ 'absent' }}",
            to = quote(&to)?,
            from = quote(guest_path)?
        );
        if cx.guest.exec(&script, SHORT)?.out.trim() != "copied" {
            continue;
        }
        let target = out_dir.join(host_name);
        std::fs::copy(cx.cfg.shared_host.join(&staged), &target)
            .map_err(|e| format!("{}: {e}", target.display()))?;
        got.push(target);
    }
    Ok(got)
}

/// The VM: the shared folder carries the files, a scheduled task of the interactive user runs them.
pub struct GuestSite;

impl Site for GuestSite {
    fn is_local(&self) -> bool {
        false
    }

    fn put_tools(&self, cfg: &VmConfig, files: &[&Path]) -> Result<(), String> {
        let dir = cfg.shared_host.join("vm-step7");
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for file in files {
            let to = dir.join(file.file_name().unwrap_or_default());
            std::fs::copy(file, &to)
                .map_err(|e| format!("{} to {}: {e}", file.display(), to.display()))?;
        }
        Ok(())
    }

    fn shared_root(&self, cfg: &VmConfig) -> Result<PathBuf, String> {
        cfg.shared_host
            .canonicalize()
            .map_err(|e| format!("shared_host: {e}"))
    }

    /// The guest path of the build, copied into the shared folder unless it is already in it.
    fn stage_build(&self, cfg: &VmConfig, build: &Path, name: &str) -> Result<StagedBuild, String> {
        let build = build
            .canonicalize()
            .map_err(|e| format!("{}: {e}", build.display()))?;
        let shared = self.shared_root(cfg)?;
        match build.strip_prefix(&shared) {
            Ok(rel) => Ok(StagedBuild {
                guest_path: shared_guest(cfg, &rel.to_string_lossy()),
                shared_root: shared,
                staged_dir: None,
            }),
            Err(_) => {
                let rel = format!("vm-in/{name}bld");
                // an older build of the same name may hold files this one has not
                let staged = shared.join(&rel);
                if staged.exists() {
                    std::fs::remove_dir_all(&staged)
                        .map_err(|e| format!("{}: {e}", staged.display()))?;
                }
                copy_tree(&build, &staged)?;
                Ok(StagedBuild {
                    guest_path: shared_guest(cfg, &rel),
                    shared_root: shared,
                    staged_dir: Some(staged),
                })
            }
        }
    }

    fn run(&self, cx: &Context, spec: &Spec) -> Result<(), String> {
        run(cx, spec)
    }

    fn fetch(
        &self,
        cx: &Context,
        files: &[(&str, &str)],
        out_dir: &Path,
    ) -> Result<Vec<PathBuf>, String> {
        fetch(cx, files, out_dir)
    }

    /// Copies the guest's project folder `copy` to `vm-out/<staged>` of the shared folder and from
    /// there into `dir`; returns `dir`.
    fn fetch_project(
        &self,
        cx: &Context,
        copy: &str,
        staged: &str,
        dir: &Path,
    ) -> Result<PathBuf, String> {
        let relative = format!("vm-out/{staged}");
        // robocopy: below 8 is success; /MIR drops what an older fetch left in the stage
        let script = format!(
            "robocopy {from} {to} /MIR /NFL /NDL /NJH /NJS | Out-Null; \
             if ($LASTEXITCODE -ge 8) {{ 'robocopy ' + $LASTEXITCODE }} else {{ 'copied' }}",
            from = quote(copy)?,
            to = quote(&shared_guest(cx.cfg, &relative))?,
        );
        let copied = cx
            .guest
            .exec(&script, std::time::Duration::from_secs(1800))?;
        if copied.out.trim() != "copied" {
            return Err(format!("fetching {copy} failed: {}", copied.out.trim()));
        }
        copy_tree(&cx.cfg.shared_host.join(&relative), dir)?;
        Ok(dir.to_path_buf())
    }
}

#[cfg(test)]
mod tests {
    use super::super::site::Results;
    use super::*;

    #[test]
    fn shared_paths_use_backslashes() {
        let cfg = super::super::config::parse("domain=\"d\"\nshared_host=\"/s\"\nshared_guest='X:\\s'\nwork_guest='C:\\w'\nuser=\"dev\"\nimport_task=\"a\"\nsmoke_task=\"b\"\n").unwrap();
        assert_eq!(shared_guest(&cfg, "vm-out/a.json"), r"X:\s\vm-out\a.json");
    }

    #[test]
    fn launcher_is_saved_and_restored() {
        let save = save_launcher_script(r"C:\w\up.ps1").unwrap();
        assert!(save.contains(r"Copy-Item 'C:\w\up.ps1' 'C:\w\up.ps1.sclb-saved'"));
        assert!(
            save.contains("!(Test-Path 'C:\\w\\up.ps1.sclb-saved')"),
            "an older copy is the original"
        );
        let back = restore_launcher_script(r"C:\w\up.ps1").unwrap();
        assert!(back.contains(r"Move-Item 'C:\w\up.ps1.sclb-saved' 'C:\w\up.ps1' -Force"));
        assert!(back.contains("RESTORE-FAILED"));
    }

    fn cfg() -> VmConfig {
        super::super::config::parse("domain=\"d\"\nshared_host=\"/tmp/sclb-job-test\"\nshared_guest='X:\\s'\nwork_guest='C:\\w'\nuser=\"dev\"\nimport_task=\"a\"\nsmoke_task=\"b\"\n").unwrap()
    }

    fn spec(stale: &[String]) -> Spec<'_> {
        Spec {
            task: "t",
            launcher: r"C:\w\l.ps1",
            launcher_text: "x",
            log: r"C:\w\log.txt",
            progress_log: None,
            end_pattern: "done",
            prepare: "$null=1",
            stale,
            tag: "tst",
            results: Results {
                dir: Path::new("unused"),
                summary: (r"C:\w\log.txt.json", "s.json"),
                others: &[],
            },
        }
    }

    #[test]
    fn launch_script_stops_on_error_removes_and_verifies_old_results() {
        let stale = vec![
            r"C:\w\log.txt".to_string(),
            r"C:\w\log.txt.json".to_string(),
        ];
        let s = launch_script(&spec(&stale), r"X:\s\a.ps1").unwrap();
        assert!(s.starts_with("$ErrorActionPreference='Stop'"));
        assert!(
            s.contains("Remove-Item 'C:\\w\\log.txt.json'")
                && s.contains("if (Test-Path 'C:\\w\\log.txt.json') { throw")
        );
        assert!(s.ends_with("'sclb-launch-ready'"));
    }

    #[test]
    fn a_failed_launch_preparation_never_reaches_schtasks() {
        use super::super::guest::{
            Output,
            fake::{ok, scripted},
        };
        let cfg = cfg();
        for reply in [
            Ok(Output {
                exit: 1,
                out: "Copy-Item: share gone".into(),
            }),
            ok("no marker, exit 0"),
        ] {
            // rights check, end_tasks x2, the kill, the windows, then the launch preparation
            let g = scripted(vec![
                ok("NotiFile.dat writable\nRegFile.dat writable"),
                ok(""),
                ok(""),
                ok("0"),
                ok(""),
                reply,
            ]);
            let cx = Context {
                guest: &g,
                cfg: &cfg,
                site: &GuestSite,
                fix_acl: false,
                kill_step7: true,
                all_tasks: &["a", "b"],
                crash_wait: std::time::Duration::from_millis(50),
            };
            let e = run_job(&cx, &spec(&[])).unwrap_err();
            assert!(e.contains("nothing started"), "{e}");
            assert!(g.seen.borrow().iter().all(|c| !c.contains("schtasks /Run")));
        }
    }

    fn test_cfg(shared_host: &Path) -> VmConfig {
        let toml = format!(
            "domain=\"d\"\nshared_host={:?}\nshared_guest='X:\\s'\nwork_guest='C:\\w'\nuser=\"dev\"\nimport_task=\"a\"\nsmoke_task=\"b\"\n",
            shared_host.to_str().unwrap()
        );
        super::super::config::parse(&toml).unwrap()
    }

    #[test]
    fn stage_build_records_only_its_own_copy() {
        use super::super::share::TempDir;
        let tmp = TempDir::new("stage");
        let shared = tmp.0.join("shared");
        let outside = tmp.0.join("outside-build");
        let inside = shared.join("caller-build");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::write(outside.join("a.scl"), "x").unwrap();
        std::fs::write(inside.join("b.scl"), "y").unwrap();

        let cfg = test_cfg(&shared);
        let shared_canon = shared.canonicalize().unwrap();

        // Build outside shared_host: copied into vm-in/<name>bld and marked for cleanup.
        let staged_out = GuestSite.stage_build(&cfg, &outside, "demo").unwrap();
        let expected_copy = shared_canon.join("vm-in/demobld");
        assert_eq!(
            staged_out.staged_dir.as_deref(),
            Some(expected_copy.as_path())
        );
        assert!(expected_copy.join("a.scl").exists());

        // Build already inside shared_host: used in place and NEVER marked for cleanup.
        let staged_in = GuestSite.stage_build(&cfg, &inside, "demo").unwrap();
        assert_eq!(staged_in.staged_dir, None);
        assert_eq!(staged_in.guest_path, r"X:\s\caller-build");
    }

    /// `on_stall` over a share where the guest's copies of the summary and the log "arrive".
    fn stalled_with(
        summary: Option<&str>,
        replies: Vec<Result<super::super::guest::Output, String>>,
    ) -> (Result<(), String>, Vec<String>, bool) {
        use super::super::guest::fake::scripted;
        use super::super::share::TempDir;
        let tmp = TempDir::new(&format!("on-stall-{}", summary.map_or(0, str::len)));
        let (shared, out) = (tmp.0.join("shared"), tmp.0.join("out"));
        std::fs::create_dir_all(shared.join("vm-out")).unwrap();
        std::fs::write(shared.join("vm-out/p.txt"), "12:00:00 stop PLCSIM").unwrap();
        if let Some(text) = summary {
            std::fs::write(shared.join("vm-out/p.json"), text).unwrap();
        }
        let cfg = test_cfg(&shared);
        let g = scripted(replies);
        let cx = Context {
            guest: &g,
            cfg: &cfg,
            site: &GuestSite,
            fix_acl: false,
            kill_step7: false,
            all_tasks: &["a"],
            crash_wait: std::time::Duration::from_millis(50),
        };
        let others = [(r"C:\w\p.txt", "p.txt")];
        let spec = Spec {
            results: Results {
                dir: &out,
                summary: (r"C:\w\p.txt.json", "p.json"),
                others: &others,
            },
            ..spec(&[])
        };
        let result = on_stall(&cx, &spec, 20);
        let log_fetched = out.join("p.txt").exists();
        (result, g.seen.take(), log_fetched)
    }

    #[test]
    fn a_stall_with_a_whole_summary_is_a_finished_job() {
        use super::super::guest::fake::ok;
        let (result, seen, log_fetched) = stalled_with(
            Some(r#"{"kind":"smoke","finished":"2026-12-07T00:00:00Z"}"#),
            vec![ok("copied"), ok("copied"), ok("")],
        );
        result.unwrap();
        assert!(log_fetched);
        assert!(seen.last().unwrap().starts_with("schtasks /End"));
        assert!(seen.iter().all(|c| !c.contains("Stop-Process")), "{seen:?}");
    }

    #[test]
    fn a_stall_with_a_finished_time_and_an_error_stops_the_job() {
        use super::super::guest::fake::ok;
        let (result, seen, log_fetched) = stalled_with(
            Some(
                r#"{"kind":"import","finished":"2026-12-07T00:00:00Z","compiled":2,"failed":1,"kept":0,"error":"s7com32.exe ended during compile_sources: the pipe closed; stopped at DB1078"}"#,
            ),
            vec![
                ok("copied"),
                ok("copied"),
                ok("12:00:00 compile DB1078"),
                ok("TextInputHost [9]: x"),
                ok("0"),
                ok(""),
            ],
        );
        let e = result.unwrap_err();
        assert!(
            e.contains("stopped growing at 20 bytes") && e.contains("p.txt"),
            "{e}"
        );
        assert!(log_fetched);
        let stop = seen
            .iter()
            .position(|c| c.contains("Stop-Process"))
            .unwrap();
        let copy = seen.iter().rposition(|c| c.contains("Copy-Item")).unwrap();
        assert!(copy < stop, "{seen:?}");
        assert!(
            seen.iter().any(|c| c.starts_with("schtasks /End")),
            "{seen:?}"
        );
    }

    #[test]
    fn a_stall_without_a_whole_summary_fetches_then_stops() {
        use super::super::guest::fake::ok;
        // (the summary in the share, the guest's answer to its copy)
        for (summary, answer) in [(None, "absent"), (Some(r#"{"kind":"smo"#), "copied")] {
            let (result, seen, log_fetched) = stalled_with(
                summary,
                vec![
                    ok(answer),
                    ok("copied"),
                    ok("12:00:00 stop PLCSIM"),
                    ok("TextInputHost [9]: x"),
                    ok("0"),
                    ok(""),
                ],
            );
            let e = result.unwrap_err();
            assert!(
                e.contains("stopped growing at 20 bytes") && e.contains("p.txt"),
                "{e}"
            );
            assert!(log_fetched);
            let stop = seen
                .iter()
                .position(|c| c.contains("Stop-Process"))
                .unwrap();
            let copy = seen.iter().rposition(|c| c.contains("Copy-Item")).unwrap();
            assert!(copy < stop, "{seen:?}");
        }
    }
    struct WritingGuest {
        summary: PathBuf,
        body: String,
        seen: std::cell::RefCell<Vec<String>>,
    }

    impl super::super::guest::Guest for WritingGuest {
        fn exec(
            &self,
            script: &str,
            _: std::time::Duration,
        ) -> Result<super::super::guest::Output, String> {
            self.seen.borrow_mut().push(script.to_string());
            if script.contains("Stop-Process -Id 4242") {
                // the daemon writes its summary after the helper's pipe closes
                std::fs::write(&self.summary, &self.body).unwrap();
            }
            Ok(super::super::guest::Output {
                exit: 0,
                out: String::new(),
            })
        }
    }

    #[test]
    fn a_crash_ends_the_helper_first_waits_for_the_summary_then_fetches_its_files() {
        use super::super::config::{Mode, parse_in};
        use super::super::share::TempDir;
        let tmp = TempDir::new("crash-message");
        let work = tmp.0.join("work");
        let out = tmp.0.join("out");
        let bld = work.join("imp/mbld/00000001");
        std::fs::create_dir_all(&bld).unwrap();
        let summary_path = bld.join("import.json");
        let transcript = work.join("imp/m.txt");
        let import_log = bld.join("import.log");
        std::fs::write(&transcript, "12:00:00 run\r\n").unwrap();
        std::fs::write(&import_log, "12:00:01 block DB1078\r\n").unwrap();
        let cfg = parse_in("", Mode::Local, Some(work.display().to_string())).unwrap();
        let g = WritingGuest {
            summary: summary_path.clone(),
            body: r#"{"kind":"import","finished":"2026-12-07T00:00:00Z","compiled":2,"failed":1,"kept":0,"error":"s7com32.exe ended during compile_sources: the pipe closed; stopped at DB1078"}"#.into(),
            seen: std::cell::RefCell::new(vec![]),
        };
        let cx = Context {
            guest: &g,
            cfg: &cfg,
            site: &super::super::local::LocalSite {
                program: "unused".into(),
            },
            fix_acl: false,
            kill_step7: false,
            all_tasks: &[],
            crash_wait: std::time::Duration::from_millis(500),
        };
        let summary_guest = summary_path.to_string_lossy().into_owned();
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
            results: Results {
                dir: &out,
                summary: (summary_guest.as_str(), "m-import.json"),
                others: &others,
            },
        };
        let crash = dialogs::Crash {
            process: "s7com32".into(),
            pid: 4242,
            class: "#32770".into(),
            title: "Microsoft Visual C++ Runtime Library".into(),
            body: "Runtime Error! Program: C:\\S7\\s7com32.exe abnormal program termination".into(),
        };
        let e = crash_message(&cx, &spec, &crash).unwrap_err();
        let seen = g.seen.borrow();
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert!(
            seen[0].starts_with("Stop-Process -Id 4242 -Force"),
            "{}",
            seen[0]
        );
        assert!(
            e.contains("Microsoft Visual C++ Runtime Library")
                && e.contains("abnormal program termination")
                && e.contains("stopped at DB1078"),
            "{e}"
        );
        for name in ["m-import.json", "m.txt", "m-import.log"] {
            assert!(out.join(name).is_file(), "{name}: {e}");
        }
    }

    #[test]
    fn a_crash_without_a_summary_says_none_was_written_in_time() {
        use super::super::config::{Mode, parse_in};
        use super::super::share::TempDir;
        let tmp = TempDir::new("crash-no-summary");
        let work = tmp.0.join("work");
        let out = tmp.0.join("out");
        let bld = work.join("imp/mbld/00000001");
        std::fs::create_dir_all(&bld).unwrap();
        let summary = bld.join("import.json");
        let import_log = bld.join("import.log");
        std::fs::write(
            &import_log,
            "12:00:01 block DB1078\r\n12:00:02 block DB5996\r\n",
        )
        .unwrap();
        let cfg = parse_in("", Mode::Local, Some(work.display().to_string())).unwrap();
        let g = WritingGuest {
            summary: summary.clone(),
            body: String::new(),
            seen: std::cell::RefCell::new(vec![]),
        };
        let cx = Context {
            guest: &g,
            cfg: &cfg,
            site: &super::super::local::LocalSite {
                program: "unused".into(),
            },
            fix_acl: false,
            kill_step7: false,
            all_tasks: &[],
            crash_wait: std::time::Duration::from_millis(30),
        };
        let summary_guest = summary.to_string_lossy().into_owned();
        let log_guest = import_log.to_string_lossy().into_owned();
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
            results: Results {
                dir: &out,
                summary: (summary_guest.as_str(), "m-import.json"),
                others: &[],
            },
        };
        let crash = dialogs::Crash {
            process: "s7com32".into(),
            pid: 4243,
            class: "#32770".into(),
            title: "Microsoft Visual C++ Runtime Library".into(),
            body: "abnormal program termination".into(),
        };
        let e = crash_message(&cx, &spec, &crash).unwrap_err();
        assert!(
            e.contains("wrote no import.json within 30 ms")
                && e.contains("abnormal program termination")
                && e.contains("last line of import.log: 12:00:02 block DB5996"),
            "{e}"
        );
        assert!(!out.join("m-import.json").exists());
        assert!(out.join("m-import.log").is_file());
    }
}
