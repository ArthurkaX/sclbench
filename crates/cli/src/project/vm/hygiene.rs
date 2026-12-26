//! What goes wrong in the guest and costs twenty minutes each time: a leftover STEP 7 or PLCSIM
//! process (a running PLCSIM holds the SCL licence and the next compile waits on a dialog no one
//! sees), a missing write right on STEP 7's notification files (every change of a project then
//! waits 2.6 s), a hang on a hidden modal window. Checked before a job, reported after a stall.

use super::config::{Mode, VmConfig};
use super::dialogs;
use super::guest::{Guest, quote};
use std::time::Duration;

/// STEP 7's SCL compiler, its helpers and PLCSIM (`s7wsvapx`); the Rust import
/// (`s7daemon-cli import-build`) and its session helper, which a stopped task leaves running.
pub const PROCESSES: [&str; 6] = [
    "s7sclapx",
    "s7kafapx",
    "s7wsvapx",
    "s7tgtopx",
    "s7daemon-cli",
    "s7com32",
];
const FILES: [&str; 2] = ["NotiFile.dat", "RegFile.dat"];
const WELL_KNOWN_WRITERS: [&str; 3] = ["S-1-5-32-545", "S-1-5-11", "S-1-1-0"];
const SHORT: Duration = Duration::from_secs(60);

#[derive(Debug, PartialEq)]
pub enum Right {
    Writable,
    NotWritable,
    Absent,
}

fn acl_script(dir: &str) -> Result<String, String> {
    let writers = WELL_KNOWN_WRITERS.map(|s| format!("'{s}'")).join(",");
    let files = FILES.map(|s| format!("'{s}'")).join(",");
    // A file that is not there is made by STEP 7 with the folder's inheritable rights, so the folder's
    // grant to Users must reach files (ObjectInherit); a file that is there needs its own.
    Ok(format!(
        "$d={}; $w=[Security.AccessControl.FileSystemRights]::WriteData; $S=[Security.Principal.SecurityIdentifier]; \
         function Can($acl,$inh) {{ foreach ($r in $acl.GetAccessRules($true,$true,$S)) {{ \
         if (@({writers}) -contains $r.IdentityReference.Value -and $r.AccessControlType -eq 'Allow' -and \
         ($r.FileSystemRights -band $w) -and (!$inh -or ($r.InheritanceFlags -band [Security.AccessControl.InheritanceFlags]::ObjectInherit))) {{ return $true }} }}; $false }}; \
         foreach ($n in {files}) {{ $p=Join-Path $d $n; \
         if (Test-Path $p) {{ $ok=Can (Get-Acl $p) $false; \"$n $(if ($ok) {{'writable'}} else {{'NOT-WRITABLE'}})\" }} \
         else {{ $ok=Can (Get-Acl $d) $true; \"$n $(if ($ok) {{'absent'}} else {{'NOT-WRITABLE'}})\" }} }}",
        quote(dir)?
    ))
}

pub fn parse_acl(text: &str) -> Vec<(String, Right)> {
    text.lines()
        .filter_map(|l| {
            let (name, what) = l.trim().split_once(' ')?;
            let right = match what {
                "writable" => Right::Writable,
                "NOT-WRITABLE" => Right::NotWritable,
                "absent" => Right::Absent,
                _ => return None,
            };
            FILES.contains(&name).then(|| (name.to_string(), right))
        })
        .collect()
}

/// The command that grants Users modify on the folder, inherited by files STEP 7 makes again
/// (a right set on the file alone is lost when STEP 7 recreates it).
pub fn icacls_command(dir: &str) -> String {
    format!("icacls \"{dir}\" /grant *S-1-5-32-545:(OI)(IO)(M)")
}

pub fn check_acl(guest: &dyn Guest, cfg: &VmConfig) -> Result<Vec<(String, Right)>, String> {
    let out = guest.exec(&acl_script(&cfg.step7_dir)?, SHORT)?;
    let rights = parse_acl(&out.out);
    // fail closed: an error text parses to nothing, and nothing must not read as "all writable"
    let missing: Vec<&str> = FILES
        .into_iter()
        .filter(|f| !rights.iter().any(|(n, _)| n == f))
        .collect();
    if out.exit != 0 || !missing.is_empty() {
        return Err(format!(
            "could not check the rights on {} in {} (exit {}, no answer for {}): {}",
            FILES.join("/"),
            cfg.step7_dir,
            out.exit,
            missing.join(", "),
            out.out.trim()
        ));
    }
    Ok(rights)
}

/// Refuses to go on without the right, unless `fix` (then it grants it).
pub fn require_acl(guest: &dyn Guest, cfg: &VmConfig, fix: bool) -> Result<(), String> {
    let bad = |rights: &[(String, Right)]| rights.iter().any(|(_, r)| *r == Right::NotWritable);
    let mut rights = check_acl(guest, cfg)?;
    let local = cfg.mode == Mode::Local;
    if bad(&rights) && fix && !local {
        eprintln!("granting Users modify on {}", cfg.step7_dir);
        guest.exec(&icacls_command(&cfg.step7_dir), SHORT)?;
        rights = check_acl(guest, cfg)?;
    }
    if bad(&rights) {
        // locally nothing is granted by us: that is a change of the PC's rights, for its administrator
        let advice = match local {
            true => {
                "Run in a command prompt as administrator (--fix-acl does not change rights on this PC)"
            }
            false => "Run in the guest, as administrator (or pass --fix-acl)",
        };
        return Err(format!(
            "Users cannot write NotiFile.dat/RegFile.dat in {dir}: STEP 7 would wait 2.6 s on every change.\n\
             {advice}:\n  {cmd}",
            dir = cfg.step7_dir,
            cmd = icacls_command(&cfg.step7_dir)
        ));
    }
    Ok(())
}

/// Stops the STEP 7 helpers and PLCSIM; returns how many were running.
pub fn kill_processes(guest: &dyn Guest) -> Result<usize, String> {
    let names = PROCESSES.join(",");
    let out = guest.exec(
        &format!(
            "$p=@(Get-Process {names} -EA 0); $p | Stop-Process -Force; Start-Sleep 2; $p.Count"
        ),
        SHORT,
    )?;
    out.out
        .trim()
        .parse()
        .map_err(|_| format!("kill answered {:?}", out.out))
}

/// The STEP 7 helpers and PLCSIM that run now, one per line (`Get-Process` prints nothing when
/// there is none).
pub fn running_processes(guest: &dyn Guest) -> Result<String, String> {
    let out = guest.exec(&running_script(), SHORT)?;
    match out.exit {
        0 => Ok(out.out),
        _ => Err(format!(
            "cannot tell whether STEP 7 or PLCSIM runs (exit {}): {}",
            out.exit,
            out.out.trim()
        )),
    }
}

/// `Get-Process` of a name not running fails even with `-EA 0`, and `-Command` gives the last
/// failure as exit 1 (on Windows 2026-12-03: "cannot tell" with no process running): the exit
/// is the script's own, so a nonzero one means PowerShell itself failed.
fn running_script() -> String {
    let names = PROCESSES.join(",");
    format!(
        "Get-Process {names} -EA 0 | ForEach-Object {{ \"$($_.ProcessName) [$($_.Id)]\" }}; exit 0"
    )
}

pub fn end_tasks(guest: &dyn Guest, tasks: &[&str]) -> Result<(), String> {
    for t in tasks {
        guest.exec(
            &format!("schtasks /End /TN {} 2>&1 | Out-Null", quote(t)?),
            SHORT,
        )?;
    }
    Ok(())
}

/// What the guest's list script prints when the user's task did not finish the list.
const NO_LIST: &str = "the window list was not written";

/// Every visible window of the session with a title, as `NAME [PID]: TITLE`. Not a process's
/// `MainWindowTitle`: a dialog a process opens over its main window is not that window (12-08: an
/// import hung on S7kafapx's "Automation License Management - STEP 7", and the list held no
/// window of STEP 7). `Get-Process` names the process: Unicode and unlocalized, where `tasklist`'s
/// CSV header row is in the console's language and its bytes leave a pipe in the OEM code page.
const LIST_WINDOWS: &str = r#"Add-Type -TypeDefinition @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class SclbWindows {
  public delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  public static string[] Titled() {
    var found = new List<string>();
    EnumWindows((h, l) => {
      var title = new StringBuilder(512);
      if (IsWindowVisible(h) && GetWindowText(h, title, 512) > 0) {
        uint pid; GetWindowThreadProcessId(h, out pid); found.Add(pid + "\t" + title);
      }
      return true;
    }, IntPtr.Zero);
    return found.ToArray();
  }
}
"@
[SclbWindows]::Titled() | ForEach-Object { $id, $title = $_ -split "`t", 2; "$((Get-Process -Id $id -ErrorAction SilentlyContinue).ProcessName) [$id]: $title" }"#;

/// The crash boxes of the job's processes: a visible top-level window of one of our processes as
/// `NAME [PID] [CLASS]: TITLE | BODY`, where `BODY` is the text of the dialog's `Static` children
/// (the `Runtime Error! Program: ...` words of a CRT abort box). A `WerFault` window is listed
/// when its text names one of our processes. In local mode the look is limited to the process
/// tree below `root` (the launcher this job started), so a user's own STEP 7 or editor is never
/// touched and its dialogs are never read.
const CRASH_WINDOWS: &str = r##"Add-Type -TypeDefinition @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
public static class SclbCrashWindows {
  public delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, Each f, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  static string One(string s) { return Regex.Replace(s, @"\s+", " ").Trim(); }
  public static string[] Crash() {
    var found = new List<string>();
    EnumWindows((h, l) => {
      var title = new StringBuilder(512);
      var cls = new StringBuilder(256);
      if (IsWindowVisible(h) && GetWindowText(h, title, 512) > 0) {
        GetClassName(h, cls, 256);
        uint pid; GetWindowThreadProcessId(h, out pid);
        var body = new StringBuilder();
        if (cls.ToString() == "#32770") {
          EnumChildWindows(h, (c, cl) => {
            var cc = new StringBuilder(256);
            GetClassName(c, cc, 256);
            if (cc.ToString() == "Static") {
              var t = new StringBuilder(2048);
              if (GetWindowText(c, t, 2048) > 0) { if (body.Length > 0) body.Append(" "); body.Append(t); }
            }
            return true;
          }, IntPtr.Zero);
        }
        found.Add(pid + "\t" + cls + "\t" + One(title.ToString()) + "\t" + One(body.ToString()));
      }
      return true;
    }, IntPtr.Zero);
    return found.ToArray();
  }
}
"@
"##;

fn crash_inner(root: Option<u32>) -> String {
    let (setup, keep) = match root {
        Some(pid) => (
            format!(
                "$all = @(Get-WmiObject Win32_Process | Select-Object ProcessId, ParentProcessId, Name)\n\
                 $ids = @({pid})\n\
                 for ($i = 0; $i -lt 16; $i++) {{\n\
                   $more = @($all | Where-Object {{ ($ids -contains [int]$_.ParentProcessId) -and -not ($ids -contains [int]$_.ProcessId) }} | ForEach-Object {{ [int]$_.ProcessId }})\n\
                   if ($more.Count -eq 0) {{ break }}\n\
                   $ids += $more\n\
                 }}\n\
                 $names = @($all | Where-Object {{ $ids -contains [int]$_.ProcessId }} | ForEach-Object {{ $_.Name.ToLower() }} | Where-Object {{ @('powershell.exe','conhost.exe','cmd.exe','taskkill.exe') -notcontains $_ }} | Sort-Object -Unique)\n"
            ),
            r#"$keep = {
  param($id, $name, $text)
  if ($ids -contains [int]$id) { return $true }
  if ($name -ieq 'WerFault' -and $names.Count -gt 0 -and ($text.ToLower() -match (($names | ForEach-Object { [regex]::Escape($_) }) -join '|'))) { return $true }
  return $false
}
"#,
        ),
        None => (
            format!(
                "$names = @({})\n",
                (PROCESSES.iter())
                    .map(|p| format!("'{p}'"))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            r#"$keep = {
  param($id, $name, $text)
  if ($names -contains $name.ToLower()) { return $true }
  if ($name -ieq 'WerFault' -and ($text.ToLower() -match ($names -join '|'))) { return $true }
  return $false
}
"#,
        ),
    };
    format!(
        r#"{CRASH_WINDOWS}
{setup}{keep}
[SclbCrashWindows]::Crash() | ForEach-Object {{ $id, $cls, $title, $body = $_ -split "`t", 4; $p = Get-Process -Id $id -ErrorAction SilentlyContinue; if ($p -and (& $keep $id $p.ProcessName ($title + ' ' + $body))) {{ "$($p.ProcessName) [$id] [$cls]: $title | $body" }} }}"#
    )
}

fn session_script(mode: Mode, user: &str, work: &str, inner: &str) -> String {
    match mode {
        Mode::Local => inner.into(),
        // The agent runs in session 0, where neither Get-Process nor `tasklist /v` sees a title of
        // the user's session (every one `N/A`: the STEP 7 licence dialog a hung import of 12-05
        // waited on was listed as no windows). A task of the user's, made for the look and
        // removed after it, lists them into the work folder; the script sits there too, as the
        // user cannot read what SYSTEM writes to C:\Windows\Temp (powershell -File: -196608).
        // An earlier look cut short (the host's timeout, a lost agent) can leave the task
        // registered or running: `Start-ScheduledTask` then starts no second instance, and the
        // old one holds the list file. So it is stopped and removed first, and a list that
        // cannot be removed is not read (it would be the earlier look's). The script goes in as
        // base64: its C# quotes would not pass `guest-exec`'s command line whole.
        Mode::Guest => format!(
            "$s = '{work}\\sclbwins.ps1'; $o = '{work}\\sclbwins.txt'; \
             Stop-ScheduledTask -TaskName sclbwins -ErrorAction SilentlyContinue; \
             Unregister-ScheduledTask -TaskName sclbwins -Confirm:$false -ErrorAction SilentlyContinue; \
             Remove-Item $o -Force -ErrorAction SilentlyContinue; if (Test-Path $o) {{ '{NO_LIST}'; exit 0 }}; \
             [IO.File]::WriteAllText($s, [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{list}')) + ' | Set-Content -Encoding UTF8 ' + $o + '; Add-Content ' + $o + ' end'); \
             $a = New-ScheduledTaskAction -Execute 'C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe' -Argument \"-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File $s\"; \
             $p = New-ScheduledTaskPrincipal -UserId '{user}' -LogonType Interactive; \
             Register-ScheduledTask -TaskName sclbwins -Action $a -Principal $p -Force | Out-Null; Start-ScheduledTask -TaskName sclbwins; \
             for ($i = 0; $i -lt 40 -and -not ((Test-Path $o) -and (Select-String -Path $o -Pattern '^end$' -Quiet)); $i++) {{ Start-Sleep -Milliseconds 250 }}; \
             Stop-ScheduledTask -TaskName sclbwins -ErrorAction SilentlyContinue; \
             Unregister-ScheduledTask -TaskName sclbwins -Confirm:$false -ErrorAction SilentlyContinue; \
             if ((Test-Path $o) -and (Select-String -Path $o -Pattern '^end$' -Quiet)) {{ Get-Content $o | Where-Object {{ $_ -ne 'end' }} }} else {{ '{NO_LIST}' }}; exit 0",
            list = super::guest::base64_encode(inner.as_bytes()),
        ),
    }
}

/// The windows of the interactive user's session ([`LIST_WINDOWS`]): the title of a hidden modal
/// dialog shows what a hung job waits on.
pub fn windows_script(mode: Mode, user: &str, work: &str) -> String {
    session_script(mode, user, work, LIST_WINDOWS)
}

/// The crash-box look. `root` (local mode) limits the windows to the process tree below that PID.
pub fn crash_windows_script(mode: Mode, user: &str, work: &str, root: Option<u32>) -> String {
    session_script(mode, user, work, &crash_inner(root))
}

/// Ends one process by its PID: the helper showing the crash box, not its whole tree.
pub fn end_pid(guest: &dyn Guest, pid: u32) -> Result<(), String> {
    guest.exec(
        &format!("Stop-Process -Id {pid} -Force -EA 0; exit 0"),
        SHORT,
    )?;
    Ok(())
}

/// The crash box of one of the job's processes, when one is shown: a `Microsoft Visual C++
/// Runtime Library` dialog of a helper or its `WerFault`. Any other dialog is no crash.
pub fn crash_box(guest: &dyn Guest, cfg: &VmConfig, root: Option<u32>) -> Option<dialogs::Crash> {
    let script = crash_windows_script(cfg.mode, &cfg.user, &cfg.work_guest, root);
    let out = guest.exec(&script, SHORT).ok()?;
    if out.exit != 0 {
        return None;
    }
    dialogs::crash_dialog(&out.out)
}

/// The window list, or why it is not known: an answer that is no list must not read as "no window".
///
/// An answer without an exit code (`guest::parse_status` gives -1; seen once on 12-07, empty, and
/// the next look listed) or without a finished list is asked once more.
pub fn list_windows(guest: &dyn Guest, cfg: &VmConfig) -> Result<String, String> {
    let script = windows_script(cfg.mode, &cfg.user, &cfg.work_guest);
    let mut out = guest.exec(&script, SHORT)?;
    if out.exit == -1 || out.out.contains(NO_LIST) {
        eprintln!(
            "the window list failed (exit {}): {}; trying once more",
            out.exit,
            out.out.trim()
        );
        out = guest.exec(&script, SHORT)?;
    }
    if out.exit != 0 || out.out.contains(NO_LIST) {
        return Err(format!(
            "cannot list the windows (exit {}): {}",
            out.exit,
            out.out.trim()
        ));
    }
    Ok(out.out)
}

/// Stops the processes of these windows, each by its PID.
fn close_windows(guest: &dyn Guest, windows: &[dialogs::Window]) -> Result<(), String> {
    if windows.is_empty() {
        return Ok(());
    }
    let mut ids: Vec<u32> = windows.iter().map(|w| w.pid).collect();
    ids.sort_unstable();
    ids.dedup();
    let ids: Vec<String> = ids.iter().map(u32::to_string).collect();
    guest.exec(
        &format!(
            "Stop-Process -Id {} -Force -EA 0; Start-Sleep 2; exit 0",
            ids.join(",")
        ),
        SHORT,
    )?;
    Ok(())
}

/// After the leftover processes are stopped: closes the blocking windows still open (a dialog's
/// process is none of `PROCESSES`) and refuses to go on if one stays.
fn clear_windows(guest: &dyn Guest, cfg: &VmConfig) -> Result<(), String> {
    let list = list_windows(guest, cfg)?;
    if let Some(window) = dialogs::no_licence(&list) {
        return Err(format!(
            "{}; nothing started",
            dialogs::licence_advice(&window)
        ));
    }
    let found = dialogs::blocking(&list);
    if found.is_empty() {
        return Ok(());
    }
    eprintln!(
        "closing the windows that block a job:\n{}",
        dialogs::lines(&found)
    );
    close_windows(guest, &found)?;
    let left = dialogs::blocking(&list_windows(guest, cfg)?);
    match left.is_empty() {
        true => Ok(()),
        false => Err(format!(
            "windows that block a job are still open, nothing started:\n{}",
            dialogs::lines(&left)
        )),
    }
}

/// After a stall or the time limit: everything stopped, the blocking windows too (one left open
/// fails the next job); returns what the user's session showed before that.
pub fn after_stall(guest: &dyn Guest, cfg: &VmConfig, tasks: &[&str]) -> Result<String, String> {
    let shown = list_windows(guest, cfg);
    let _ = kill_processes(guest);
    let _ = end_tasks(guest, tasks);
    if let Ok(list) = &shown {
        let _ = close_windows(guest, &dialogs::blocking(list));
    }
    shown
}

/// The log's last line that is not blank. Read before anything is stopped, as a script whose
/// PLCSIM or STEP 7 is killed goes on to write more.
fn last_line(guest: &dyn Guest, log: &str) -> String {
    let read = quote(log).and_then(|f| {
        guest.exec(
            &format!(
                "if (Test-Path {f}) {{ Get-Content {f} -Encoding UTF8 | Where-Object {{ $_.Trim() }} | Select-Object -Last 1 }}; exit 0"
            ),
            SHORT,
        )
    });
    match read {
        Ok(o) if o.exit == 0 && !o.out.trim().is_empty() => o.out.trim().to_string(),
        Ok(o) if o.exit == 0 => "(no log)".into(),
        Ok(o) => format!("(not read: {})", o.out.trim()),
        Err(e) => format!("(not read: {e})"),
    }
}

/// A stalled job stopped, and the report of it.
pub fn stalled(guest: &dyn Guest, cfg: &VmConfig, tasks: &[&str], log: &str, len: u64) -> String {
    let last = last_line(guest, log);
    let windows = after_stall(guest, cfg, tasks);
    dialogs::stall_text(len, cfg.stall.as_secs() / 60, &last, &windows)
}

/// What a job needs before it starts.
pub struct BeforeJob<'a> {
    pub fix_acl: bool,
    /// Stop the STEP 7 helpers and PLCSIM that are running. In the guest that is always done (a test
    /// VM holds nothing of the user's); on this PC it needs `--kill-step7`, as these may be the
    /// user's own editors with unsaved work.
    pub kill: bool,
    /// Scheduled tasks to end (guest mode; none locally).
    pub tasks: &'a [&'a str],
}

/// The refusal of running processes and blocking windows on this PC, or `None` when there is
/// neither.
pub fn running_refusal(cfg: &VmConfig, running: &str, windows: &str) -> Option<String> {
    let list = running.trim();
    let open = dialogs::blocking(windows);
    if cfg.mode != Mode::Local || (list.is_empty() && open.is_empty()) {
        return None;
    }
    let mut what = String::new();
    if !list.is_empty() {
        what += "STEP 7 or PLCSIM is running on this PC:\n  ";
        what += &list.lines().map(str::trim).collect::<Vec<_>>().join("\n  ");
        what += "\n";
    }
    if !open.is_empty() {
        what += "Windows that block a job:\n";
        what += &dialogs::lines(&open);
        what += "\n";
    }
    Some(format!(
        "{what}Close SIMATIC Manager, the SCL editor and these windows, or pass --kill-step7 (a job \
         stops them, and with them any change not saved)"
    ))
}

pub fn before_job(
    guest: &dyn Guest,
    cfg: &VmConfig,
    options: &BeforeJob<'_>,
) -> Result<(), String> {
    require_acl(guest, cfg, options.fix_acl)?;
    end_tasks(guest, options.tasks)?;
    // asked first, so that a refusal names what runs and a kill can say how much it took
    // only the local mode refuses before stopping anything: the guest holds nothing of the user's
    if !options.kill && cfg.mode == Mode::Local {
        let running = running_processes(guest)?;
        let windows = list_windows(guest, cfg)?;
        return match running_refusal(cfg, &running, &windows) {
            Some(refusal) => Err(refusal),
            None => Ok(()),
        };
    }
    let n = kill_processes(guest)?;
    if n > 0 {
        eprintln!("stopped {n} old STEP 7/PLCSIM process(es)");
    }
    clear_windows(guest, cfg)
}

#[cfg(test)]
mod tests {
    use super::super::config;
    use super::super::guest::fake::{ok, scripted};
    use super::*;

    fn cfg() -> VmConfig {
        config::parse("domain=\"d\"\nshared_host=\"/s\"\nshared_guest='X:\\s'\nwork_guest='C:\\w'\nuser=\"dev\"\nimport_task=\"a\"\nsmoke_task=\"b\"\n").unwrap()
    }

    #[test]
    fn acl_lines() {
        let got = parse_acl("NotiFile.dat writable\r\nRegFile.dat NOT-WRITABLE\r\nnoise\r\n");
        assert_eq!(
            got,
            [
                ("NotiFile.dat".into(), Right::Writable),
                ("RegFile.dat".into(), Right::NotWritable)
            ]
        );
        assert_eq!(parse_acl("NotiFile.dat absent")[0].1, Right::Absent);
    }

    #[test]
    fn missing_right_refuses_with_the_command() {
        let g = scripted(vec![ok("NotiFile.dat NOT-WRITABLE\nRegFile.dat writable")]);
        let e = require_acl(&g, &cfg(), false).unwrap_err();
        assert!(e.contains(
            "icacls \"C:\\Program Files (x86)\\Siemens\\Step7\" /grant *S-1-5-32-545:(OI)(IO)(M)"
        ));
        assert_eq!(
            g.seen.borrow().len(),
            1,
            "nothing changed without --fix-acl"
        );
    }

    #[test]
    fn unreadable_rights_fail_closed() {
        use super::super::guest::Output;
        let bad = [
            Ok(Output {
                exit: 1,
                out: "NotiFile.dat writable\nRegFile.dat writable".into(),
            }),
            ok("Get-Acl : cannot find path"),
            ok("NotiFile.dat writable"),
        ];
        for reply in bad {
            let g = scripted(vec![reply]);
            assert!(require_acl(&g, &cfg(), false).is_err());
        }
    }

    #[test]
    fn fix_acl_grants_and_rechecks() {
        let g = scripted(vec![
            ok("NotiFile.dat NOT-WRITABLE\nRegFile.dat writable"),
            ok(""),
            ok("NotiFile.dat writable\nRegFile.dat writable"),
        ]);
        require_acl(&g, &cfg(), true).unwrap();
        assert!(g.seen.borrow()[1].starts_with("icacls"));
    }

    #[test]
    fn before_job_kills_after_the_rights_check() {
        // the guest ends its tasks and stops what runs without asking first
        let g = scripted(vec![
            ok("NotiFile.dat writable\nRegFile.dat writable"),
            ok("2\r\n"),
            ok("TextInputHost [9]: Microsoft Text Input Application"),
        ]);
        before_job(
            &g,
            &cfg(),
            &BeforeJob {
                fix_acl: false,
                kill: true,
                tasks: &[],
            },
        )
        .unwrap();
        assert!(
            g.seen.borrow()[1].contains("s7wsvapx") && g.seen.borrow()[1].contains("Stop-Process")
        );
        assert_eq!(g.seen.borrow().len(), 3);
    }

    fn local_cfg() -> VmConfig {
        config::parse_in("", Mode::Local, Some(r"C:\L".to_string())).unwrap()
    }

    /// The commands before_job gives with --kill-step7: ACL, (no tasks locally) the kill.
    fn commands(cfg: &VmConfig) -> Vec<String> {
        let g = scripted(vec![
            ok("NotiFile.dat writable\nRegFile.dat writable"),
            ok("1"),
            ok(""),
        ]);
        before_job(
            &g,
            cfg,
            &BeforeJob {
                fix_acl: false,
                kill: true,
                tasks: &[],
            },
        )
        .unwrap();
        g.seen.borrow().clone()
    }

    #[test]
    fn a_running_step7_is_refused_on_this_pc_but_not_in_the_guest() {
        let refusal = running_refusal(&local_cfg(), "s7sclapx [12]\r\ns7wsvapx [34]\r\n", "")
            .expect("a local job refuses a running STEP 7");
        assert!(
            refusal.contains("s7sclapx [12]")
                && refusal.contains("s7wsvapx [34]")
                && refusal.contains("--kill-step7")
                && refusal.contains("SIMATIC Manager")
                && refusal.contains("and with them any change"),
            "{refusal}"
        );
        // the guest's processes are not the user's: nothing to ask there
        assert_eq!(running_refusal(&cfg(), "s7sclapx [12]", ""), None);
        let harmless = "TextInputHost [9]: x\nexplorer [3]: y";
        assert_eq!(running_refusal(&local_cfg(), "  \r\n", harmless), None);
    }

    const DIALOG: &str = "SCSDialogX [5664]: Communication Settings\r\nTextInputHost [9]: x";
    const WRITABLE: &str = "NotiFile.dat writable\nRegFile.dat writable";

    fn job(kill: bool) -> BeforeJob<'static> {
        BeforeJob {
            fix_acl: false,
            kill,
            tasks: &[],
        }
    }

    #[test]
    fn a_local_job_without_kill_refuses_a_blocking_window() {
        let g = scripted(vec![ok(WRITABLE), ok(""), ok(DIALOG)]);
        let e = before_job(&g, &local_cfg(), &job(false)).unwrap_err();
        assert_eq!(
            e,
            "Windows that block a job:\n  SCSDialogX [5664]: Communication Settings\n\
             Close SIMATIC Manager, the SCL editor and these windows, or pass --kill-step7 (a job \
             stops them, and with them any change not saved)"
        );
        assert!(g.seen.borrow().iter().all(|c| !c.contains("Stop-Process")));
        // nothing runs and nothing blocks: no kill either
        let g = scripted(vec![ok(WRITABLE), ok(""), ok("")]);
        before_job(&g, &local_cfg(), &job(false)).unwrap();
        assert_eq!(g.seen.borrow().len(), 3);
    }

    #[test]
    fn a_blocking_window_is_closed_by_its_pid() {
        let g = scripted(vec![ok(WRITABLE), ok("0"), ok(DIALOG), ok(""), ok("")]);
        before_job(&g, &cfg(), &job(true)).unwrap();
        assert!(g.seen.borrow()[3].starts_with("Stop-Process -Id 5664 -Force"));
    }

    #[test]
    fn no_licence_key_refuses_and_is_not_closed() {
        // closing it helps nothing: the next job opens it again (12-05, 12-08)
        let licence = "S7kafapx [8800]: Automation License Management - STEP 7";
        let g = scripted(vec![ok(WRITABLE), ok("0"), ok(licence)]);
        let e = before_job(&g, &cfg(), &job(true)).unwrap_err();
        assert!(
            e.contains("restart the VM") && e.ends_with("nothing started"),
            "{e}"
        );
        assert!(
            g.seen
                .borrow()
                .iter()
                .all(|c| !c.contains("Stop-Process -Id"))
        );
    }

    #[test]
    fn a_window_that_stays_or_an_unknown_list_refuses() {
        let g = scripted(vec![ok(WRITABLE), ok("0"), ok(DIALOG), ok(""), ok(DIALOG)]);
        let e = before_job(&g, &cfg(), &job(true)).unwrap_err();
        assert!(
            e.contains("nothing started") && e.contains("SCSDialogX [5664]"),
            "{e}"
        );
        let g = scripted(vec![ok(WRITABLE), ok("0"), ok(NO_LIST), ok(NO_LIST)]);
        let e = before_job(&g, &cfg(), &job(true)).unwrap_err();
        assert!(e.contains("cannot list the windows"), "{e}");
    }

    #[test]
    fn a_window_list_without_an_answer_is_asked_once_more() {
        use super::super::guest::Output;
        let answer = |exit, out: &str| {
            Ok(Output {
                exit,
                out: out.into(),
            })
        };
        // (first answer, second answer if asked, the list or what the error says)
        let cases = [
            (answer(-1, ""), Some(ok(DIALOG)), Ok(DIALOG)),
            (ok(NO_LIST), Some(ok("")), Ok("")),
            (answer(-1, ""), Some(answer(-1, "")), Err("(exit -1)")),
            (ok(NO_LIST), Some(answer(-1, "")), Err("(exit -1)")),
            // PowerShell's own failure is no such answer: not asked again
            (answer(1, "boom"), None, Err("(exit 1): boom")),
        ];
        for (first, second, expected) in cases {
            let asked = 1 + usize::from(second.is_some());
            let g = scripted(std::iter::once(first).chain(second).collect());
            let got = list_windows(&g, &cfg());
            assert_eq!(g.seen.borrow().len(), asked);
            match expected {
                Ok(list) => assert_eq!(got.unwrap(), list),
                Err(part) => {
                    let e = got.unwrap_err();
                    assert!(e.contains("cannot list") && e.contains(part), "{e}");
                }
            }
        }
    }

    #[test]
    fn a_stall_names_the_likely_cause_and_closes_it() {
        let g = scripted(vec![ok("12:00:00 run\r\n"), ok(DIALOG), ok("0"), ok("")]);
        let shown = stalled(&g, &cfg(), &[], r"C:\w\log.txt", 10);
        assert!(
            shown.contains("Last line of the log: 12:00:00 run\n")
                && shown.ends_with("Likely cause: SCSDialogX [5664]: Communication Settings"),
            "{shown}"
        );
        let seen = g.seen.borrow();
        assert!(
            seen[0].contains(r"Get-Content 'C:\w\log.txt'"),
            "{}",
            seen[0]
        );
        assert!(seen[3].starts_with("Stop-Process -Id 5664 "));
    }

    #[test]
    fn a_local_job_without_kill_names_what_runs_and_kills_nothing() {
        let g = scripted(vec![
            ok("NotiFile.dat writable\nRegFile.dat writable"),
            ok("s7sclapx [12]"),
            ok(""),
        ]);
        // the question is the one in running_processes
        let e = before_job(
            &g,
            &local_cfg(),
            &BeforeJob {
                fix_acl: false,
                kill: false,
                tasks: &[],
            },
        )
        .unwrap_err();
        assert!(
            e.contains("s7sclapx [12]") && e.contains("--kill-step7"),
            "{e}"
        );
        assert!(g.seen.borrow().iter().all(|c| !c.contains("Stop-Process")));
    }

    #[test]
    fn a_local_job_with_kill_stops_them() {
        // --kill-step7: no question first, the kill
        let seen = commands(&local_cfg());
        assert!(seen[1].contains("Stop-Process") && seen[1].contains("s7sclapx"));
        assert_eq!(seen.len(), 3);
    }

    #[test]
    fn a_crash_look_is_limited_to_the_job() {
        let local = crash_inner(Some(4242));
        assert!(local.contains("$ids = @(4242)"), "{local}");
        assert!(local.contains("Get-WmiObject Win32_Process"), "{local}");
        assert!(!local.contains("'s7sclapx'"), "{local}");
        assert!(local.contains("-ieq 'WerFault'") && local.contains("EnumChildWindows"));
        assert!(local.contains(r#"GetClassName(c, cc, 256)"#));
        // a box's text has line breaks: every run of white space is folded before the line is printed
        assert!(
            local.contains(
                r#"static string One(string s) { return Regex.Replace(s, @"\s+", " ").Trim(); }"#
            ),
            "{local}"
        );
        assert!(
            local.contains(r#"One(title.ToString()) + "\t" + One(body.ToString())"#),
            "{local}"
        );
        let guest = crash_inner(None);
        assert!(guest.contains("'s7com32'") && guest.contains("'s7sclapx'"));
        assert!(guest.contains("-match ($names -join '|')"), "{guest}");
        assert!(guest.contains(r#""$($p.ProcessName) [$id] [$cls]: $title | $body""#));
        let wrapped = crash_windows_script(Mode::Guest, "dev", r"C:\w", None);
        assert!(
            wrapped.contains(r"$s = 'C:\w\sclbwins.ps1'")
                && wrapped.contains("-UserId 'dev'")
                && wrapped.contains("FromBase64String"),
            "{wrapped}"
        );
        let direct = crash_windows_script(Mode::Local, "", "", Some(77));
        assert!(direct.contains("$ids = @(77)"));
    }

    #[test]
    fn ending_the_helper_by_its_pid_is_one_process() {
        let g = scripted(vec![ok("")]);
        end_pid(&g, 4242).unwrap();
        let seen = g.seen.borrow();
        assert_eq!(seen.len(), 1);
        assert!(seen[0].starts_with("Stop-Process -Id 4242 -Force"));
        assert!(!seen[0].contains("/T") && !seen[0].contains("s7com32"));
    }

    #[test]
    fn the_window_list_avoids_tasklist_on_this_pc() {
        let local = windows_script(Mode::Local, "", "");
        assert!(!local.contains("tasklist"), "{local}");
        assert!(local.contains("EnumWindows") && !local.contains("MainWindowTitle"));
        // none running is an answer, not a failure of the look
        assert!(super::running_script().ends_with("; exit 0"));
        let guest = windows_script(Mode::Guest, "dev", r"C:\w");
        // session 0 sees no title of the user's session: a task of the user's lists them
        assert!(
            guest.contains("-UserId 'dev' -LogonType Interactive"),
            "{guest}"
        );
        assert!(guest.contains(r"$s = 'C:\w\sclbwins.ps1'"), "{guest}");
        assert!(
            guest.contains("Unregister-ScheduledTask -TaskName sclbwins"),
            "{guest}"
        );
        assert!(!guest.contains("tasklist"), "{guest}");
        // a task left by an earlier look is stopped and removed before this one registers
        let register = guest.find("| Out-Null; Start-ScheduledTask").unwrap();
        for before in [
            "Stop-ScheduledTask",
            "Unregister-ScheduledTask",
            "Remove-Item $o",
        ] {
            assert!(guest.find(before).unwrap() < register, "{before}: {guest}");
        }
        assert!(guest.ends_with("; exit 0"), "{guest}");
    }
}
