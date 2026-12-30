//! `sclbench vm status`: does the agent answer, what STEP 7 and PLCSIM processes live, may the user
//! write STEP 7's notification files, what the two scheduled tasks are doing.

use super::config::{Mode, VmConfig};
use super::dialogs;
use super::guest::{Guest, Output, quote};
use super::hygiene::{self, Right};
use std::time::Duration;

const SHORT: Duration = Duration::from_secs(60);

/// STEP 7 keeps every project it opened in this list and walks the whole list on
/// every COM Remove and Copy of a block (about 0.8 ms per entry).
const PROJECT_LIST_KEY: &str = r"Software\Siemens\STEP7\2.0\ObjectManagers\s7apromx";
const PROJECT_LIST_SLOW_FROM: usize = 300;
const PROJECT_LIST_MS_EACH: f64 = 0.8;

/// Reads the project list, counting through PowerShell so no project path leaves
/// the guest; read only.
const PROJECT_LIST_BODY: &str = r#"
try {
  $base = $root + '\__KEY__'
  if (-not (Test-Path -LiteralPath $base)) {
    [Console]::Out.WriteLine('unknown key absent')
    exit 0
  }
  $key = Get-Item -LiteralPath $base
  $n = 0
  foreach ($sub in @($key.GetSubKeyNames())) {
    if ($sub -notmatch '^T.{8}$') { continue }
    $k = $key.OpenSubKey($sub)
    if ($null -eq $k) { continue }
    foreach ($name in @($k.GetValueNames())) {
      if ($k.GetValueKind($name) -eq [Microsoft.Win32.RegistryValueKind]::Binary) { $n++ }
    }
    $k.Close()
  }
  [Console]::Out.WriteLine("$n")
} catch {
  $m = $_.Exception.Message
  if ($null -eq $m) { $m = 'registry read failed' }
  $m = ($m -replace '\s+', ' ').Trim()
  if ($m.Length -gt 120) { $m = $m.Substring(0, 120) }
  [Console]::Out.WriteLine('unknown ' + $m)
}
exit 0
"#;

/// The script for `vm status`: in the guest the agent runs as SYSTEM, so the
/// user's hive is under HKEY_USERS by SID; locally it is HKCU.
fn project_list_script(cfg: &VmConfig) -> Result<String, String> {
    let prefix = match cfg.mode {
        Mode::Local => "$root = 'Registry::HKEY_CURRENT_USER'".to_string(),
        Mode::Guest => {
            let user = quote(&cfg.user)?;
            format!(
                "$u={user}; $n=$u; if ($n -notmatch '\\\\') {{ $n=\"$env:COMPUTERNAME\\$n\" }}; \
                 try {{ $sid=([System.Security.Principal.NTAccount]::new($n)).Translate([System.Security.Principal.SecurityIdentifier]).Value }} \
                 catch {{ $sid='' }}; \
                 if (-not $sid) {{ [Console]::Out.WriteLine('unknown no user SID'); exit 0 }}; \
                 $root=\"Registry::HKEY_USERS\\$sid\"; \
                 if (-not (Test-Path -LiteralPath $root)) {{ [Console]::Out.WriteLine('unknown user hive not loaded'); exit 0 }}"
            )
        }
    };
    Ok(format!(
        "{prefix}\n{}",
        PROJECT_LIST_BODY.replace("__KEY__", PROJECT_LIST_KEY)
    ))
}

/// Reads the count from the script's answer (or why it could not be read).
fn parse_project_list(out: &Output) -> Result<usize, String> {
    let text = out.out.trim();
    if out.exit != 0 {
        return Err(format!("exit {}", out.exit));
    }
    if let Ok(count) = text.parse::<usize>() {
        return Ok(count);
    }
    if let Some(rest) = text.strip_prefix("unknown") {
        let reason = rest
            .trim()
            .trim_start_matches([':', '(', ' '])
            .trim_end_matches(')')
            .trim();
        return Err(match reason.is_empty() {
            true => "unreadable answer".into(),
            false => reason.to_string(),
        });
    }
    Err("unreadable answer".into())
}

fn project_list(guest: &dyn Guest, cfg: &VmConfig) -> Result<usize, String> {
    let script = project_list_script(cfg)?;
    let out = guest.exec(&script, SHORT)?;
    parse_project_list(&out)
}

fn project_list_line(result: Result<usize, String>) -> String {
    match result {
        Err(reason) => format!("project list: unknown ({reason})"),
        Ok(count) if count < PROJECT_LIST_SLOW_FROM => {
            format!("project list: {count} projects")
        }
        Ok(count) => {
            let ms = (count as f64 * PROJECT_LIST_MS_EACH).round() as u64;
            format!(
                "project list: {count} projects (STEP 7 walks the list on every change of a block, about {ms} ms each)"
            )
        }
    }
}

/// `name  state` lines of `schtasks /Query /FO LIST` output: the `Status:` field.
pub fn task_state(text: &str) -> String {
    text.lines()
        .find_map(|l| {
            let (key, value) = l.split_once(':')?;
            // the field's name is localized; its value is the third line group, so take by position below
            (key.trim().eq_ignore_ascii_case("Status")).then(|| value.trim().to_string())
        })
        .unwrap_or_else(|| "unknown".into())
}

/// Returns the lines of the report and whether the guest is fit for a job.
pub fn report(guest: &dyn Guest, cfg: &VmConfig) -> Result<(Vec<String>, bool), String> {
    let mut lines = vec![];
    let mut fit = true;
    let names = hygiene::PROCESSES.join(",");
    let alive = guest.exec(&format!("Get-Process {names} -EA 0 | ForEach-Object {{ \"$($_.ProcessName) [$($_.Id)] session $($_.SessionId)\" }}"), SHORT)?;
    match alive.out.trim() {
        "" => lines.push("processes: no STEP 7 helper or PLCSIM running".to_string()),
        list => {
            lines.push(format!(
                "processes running (s7wsvapx is PLCSIM; it holds the SCL licence):\n  {}",
                list.lines().map(str::trim).collect::<Vec<_>>().join("\n  ")
            ));
        }
    }
    let rights = hygiene::check_acl(guest, cfg).unwrap_or_else(|e| {
        fit = false;
        lines.push(format!("rights: UNKNOWN: {e}"));
        vec![]
    });
    for (name, right) in rights {
        let word = match right {
            Right::Writable => "Users can write",
            Right::Absent => "absent (STEP 7 makes it; the folder grants Users inheritably)",
            Right::NotWritable => {
                fit = false;
                "Users CANNOT write"
            }
        };
        lines.push(format!("{name}: {word}"));
    }
    if !fit {
        lines.push(format!(
            "  fix: {}",
            hygiene::icacls_command(&cfg.step7_dir)
        ));
    }
    let tasks: &[&String] = match cfg.mode {
        Mode::Local => &[],
        Mode::Guest => &[&cfg.import_task, &cfg.smoke_task],
    };
    for task in tasks {
        let out = guest.exec(
            &format!("schtasks /Query /TN {} /FO LIST 2>&1", quote(task)?),
            SHORT,
        )?;
        lines.push(format!("task {task}: {}", task_state(&out.out)));
    }
    lines.push(project_list_line(project_list(guest, cfg)));
    match hygiene::list_windows(guest, cfg) {
        Ok(list) => {
            let shown = match list.trim() {
                "" => "(no windows)".to_string(),
                list => list.replace('\n', "\n  "),
            };
            lines.push(format!("windows of {}:\n  {shown}", cfg.user));
            let open = dialogs::blocking(&list);
            let licence = dialogs::no_licence(&list);
            if let Some(window) = &licence {
                lines.push(format!("LICENCE: {}", dialogs::licence_advice(window)));
            }
            if !open.is_empty() {
                fit = false;
                let closes = match cfg.mode {
                    _ if licence.is_some() => "a job refuses to start",
                    Mode::Local => "close them, or give a job --kill-step7",
                    Mode::Guest => "a job closes them by PID before it starts",
                };
                lines.push(format!(
                    "BLOCKING windows ({closes}):\n{}",
                    dialogs::lines(&open)
                ));
            }
        }
        Err(e) => {
            fit = false;
            lines.push(format!("windows: UNKNOWN: {e}"));
        }
    }
    Ok((lines, fit))
}

#[cfg(test)]
mod tests {
    use super::super::config;
    use super::super::guest::fake::{ok, scripted};
    use super::*;

    #[test]
    fn task_status_field() {
        assert_eq!(
            task_state("TaskName: \\x\r\nStatus:        Running\r\n"),
            "Running"
        );
        assert_eq!(task_state("ERROR: no such task"), "unknown");
    }

    #[test]
    fn report_is_not_fit_when_rights_cannot_be_read() {
        let cfg = config::parse("domain=\"d\"\nshared_host=\"/s\"\nshared_guest='X:\\s'\nwork_guest='C:\\w'\nuser=\"dev\"\nimport_task=\"a\"\nsmoke_task=\"b\"\n").unwrap();
        let g = scripted(vec![
            ok(""),
            ok("Get-Acl : no such path"),
            ok("Status: Ready"),
            ok("Status: Ready"),
            ok("0"),
            ok(""),
        ]);
        let (lines, fit) = report(&g, &cfg).unwrap();
        assert!(!fit && lines.join("\n").contains("rights: UNKNOWN"));
    }

    #[test]
    fn report_flags_a_missing_right() {
        let cfg = config::parse("domain=\"d\"\nshared_host=\"/s\"\nshared_guest='X:\\s'\nwork_guest='C:\\w'\nuser=\"dev\"\nimport_task=\"a\"\nsmoke_task=\"b\"\n").unwrap();
        let g = scripted(vec![
            ok("s7wsvapx [12] session 1\r\n"),
            ok("NotiFile.dat NOT-WRITABLE\r\nRegFile.dat writable\r\n"),
            ok("Status: Ready"),
            ok("Status: Running"),
            ok("0"),
            ok(""),
        ]);
        let (lines, fit) = report(&g, &cfg).unwrap();
        assert!(!fit);
        let text = lines.join("\n");
        assert!(
            text.contains("s7wsvapx [12]") && text.contains("NotiFile.dat: Users CANNOT write")
        );
        assert!(
            text.contains("task a: Ready")
                && text.contains("task b: Running")
                && text.contains("(no windows)")
        );
    }

    #[test]
    fn report_names_a_blocking_window() {
        let cfg = config::parse("domain=\"d\"\nshared_host=\"/s\"\nshared_guest='X:\\s'\nwork_guest='C:\\w'\nuser=\"dev\"\nimport_task=\"a\"\nsmoke_task=\"b\"\n").unwrap();
        let with = |windows| {
            let g = scripted(vec![
                ok(""),
                ok("NotiFile.dat writable\nRegFile.dat writable"),
                ok("Status: Ready"),
                ok("Status: Ready"),
                ok("0"),
                ok(windows),
            ]);
            let (lines, fit) = report(&g, &cfg).unwrap();
            (lines.join("\n"), fit)
        };
        let (text, fit) = with("SCSDialogX [5664]: Communication Settings");
        assert!(!fit && !text.contains("icacls"), "{text}");
        assert!(
            text.contains("BLOCKING windows") && text.contains("  SCSDialogX [5664]:"),
            "{text}"
        );
        let (text, fit) = with("TextInputHost [9]: Microsoft Text Input Application");
        assert!(fit && !text.contains("BLOCKING"), "{text}");
    }

    #[test]
    fn project_list_short_and_long_show_the_cost_only_from_three_hundred() {
        let cfg = config::parse("domain=\"d\"\nshared_host=\"/s\"\nshared_guest='X:\\s'\nwork_guest='C:\\w'\nuser=\"dev\"\nimport_task=\"a\"\nsmoke_task=\"b\"\n").unwrap();
        let run = |project: Result<Output, String>| {
            let g = scripted(vec![
                ok(""),
                ok("NotiFile.dat writable\nRegFile.dat writable"),
                ok("Status: Ready"),
                ok("Status: Ready"),
                project,
                ok(""),
            ]);
            let (lines, fit) = report(&g, &cfg).unwrap();
            (lines.join("\n"), fit)
        };
        let (short, fit) = run(ok("42\r\n"));
        assert!(short.contains("project list: 42 projects"), "{short}");
        assert!(!short.contains("walks the list"), "{short}");
        assert!(fit);
        let (below, _) = run(ok("299"));
        assert!(below.contains("project list: 299 projects"), "{below}");
        assert!(!below.contains("walks the list"), "{below}");
        let (long, fit) = run(ok("820"));
        assert!(
            long.contains(
                "project list: 820 projects (STEP 7 walks the list on every change of a block, about 656 ms each)"
            ),
            "{long}"
        );
        assert!(fit, "slow is not unfit: {long}");
        let (edge, fit) = run(ok("300"));
        assert!(edge.contains("about 240 ms each"), "{edge}");
        assert!(fit);
    }

    #[test]
    fn project_list_unknown_is_one_line_and_never_an_error() {
        let cfg = config::parse("domain=\"d\"\nshared_host=\"/s\"\nshared_guest='X:\\s'\nwork_guest='C:\\w'\nuser=\"dev\"\nimport_task=\"a\"\nsmoke_task=\"b\"\n").unwrap();
        let run = |project: Result<Output, String>| {
            let g = scripted(vec![
                ok(""),
                ok("NotiFile.dat writable\nRegFile.dat writable"),
                ok("Status: Ready"),
                ok("Status: Ready"),
                project,
                ok(""),
            ]);
            let (lines, fit) = report(&g, &cfg).unwrap();
            (lines.join("\n"), fit)
        };
        let (absent, fit) = run(ok("unknown key absent\r\n"));
        assert!(
            absent.contains("project list: unknown (key absent)"),
            "{absent}"
        );
        assert!(fit);
        let (hive, fit) = run(ok("unknown: user hive not loaded"));
        assert!(
            hive.contains("project list: unknown (user hive not loaded)"),
            "{hive}"
        );
        assert!(fit);
        let (broken, fit) = run(ok("not a count"));
        assert!(
            broken.contains("project list: unknown (unreadable answer)"),
            "{broken}"
        );
        assert!(fit);
        let (down, fit) = run(Err("agent down".into()));
        assert!(
            down.contains("project list: unknown (agent down)"),
            "{down}"
        );
        assert!(fit);
    }

    #[test]
    fn project_list_script_reads_only_and_chooses_the_hive_by_mode() {
        let guest = config::parse("domain=\"d\"\nshared_host=\"/s\"\nshared_guest='X:\\s'\nwork_guest='C:\\w'\nuser=\"dev\"\nimport_task=\"a\"\nsmoke_task=\"b\"\n").unwrap();
        let script = project_list_script(&guest).unwrap();
        assert!(script.contains("HKEY_USERS"), "{script}");
        assert!(script.contains("$u='dev'"), "{script}");
        assert!(!script.contains("HKEY_CURRENT_USER"), "{script}");
        let local = config::parse("mode=\"local\"\nwork_guest='C:\\w'\n").unwrap();
        let script = project_list_script(&local).unwrap();
        assert!(script.contains("HKEY_CURRENT_USER"), "{script}");
        assert!(!script.contains("HKEY_USERS"), "{script}");
        for write in [
            "Set-Item",
            "New-Item",
            "Remove-Item",
            "DeleteSubKey",
            "SetValue",
            "Copy-Item",
            "Move-Item",
        ] {
            assert!(!script.contains(write), "{write} in {script}");
        }
    }

    #[test]
    fn project_list_accepts_a_number_and_refuses_other_answers() {
        assert_eq!(
            parse_project_list(&Output {
                exit: 0,
                out: " 12 \r\n".into()
            }),
            Ok(12)
        );
        assert_eq!(
            parse_project_list(&Output {
                exit: 0,
                out: "unknown (key absent)".into()
            }),
            Err("key absent".into())
        );
        assert_eq!(
            parse_project_list(&Output {
                exit: 1,
                out: "1".into()
            }),
            Err("exit 1".into())
        );
        assert_eq!(
            parse_project_list(&Output {
                exit: 0,
                out: "oops".into()
            }),
            Err("unreadable answer".into())
        );
    }
}
