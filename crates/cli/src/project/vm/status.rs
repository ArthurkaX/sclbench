//! `sclbench vm status`: does the agent answer, what STEP 7 and PLCSIM processes live, may the user
//! write STEP 7's notification files, what the two scheduled tasks are doing.

use super::config::{Mode, VmConfig};
use super::dialogs;
use super::guest::{Guest, quote};
use super::hygiene::{self, Right};
use std::time::Duration;

const SHORT: Duration = Duration::from_secs(60);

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
}
