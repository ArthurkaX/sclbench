//! The VM settings file, `~/.config/sclbench/vm.toml`: local and never committed, as the VM's name and
//! the guest's paths do not belong in the repository. A flat `key = "value"` file (strings, whole
//! numbers, `#` comments); an unknown key is an error, so a typo is not a silent default.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// The format, for `--help` and for the error of a missing file.
pub const FORMAT: &str = r#"vm.toml (default ~/.config/sclbench/vm.toml, on Windows %APPDATA%\sclbench\vm.toml; --config FILE), a flat file.
Where the STEP 7 steps run: mode = "guest" (a VM driven from this host through the qemu guest agent; the
default on Linux) or mode = "local" (32-bit PowerShell on this PC beside STEP 7, as the current user, on local
paths; the default on Windows). In local mode no key is required and the file itself may be absent; only
work_guest (the working folder, default %LOCALAPPDATA%\sclbench\work), step7_dir, powershell,
rust_tools, stall_minutes, poll_seconds and max_minutes apply, the others are ignored. Keys marked [guest] are required in guest mode only.
  mode         = "guest"                # or "local"
  powershell   = 'C:\Windows\SysWOW64\WindowsPowerShell\v1.0\powershell.exe'   # local; this is the default
  domain       = "VMNAME"               # [guest] libvirt domain with the qemu guest agent
  shared_host  = "/path/on/host"        # [guest] a folder the guest sees as shared_guest
  shared_guest = 'X:\share'            # [guest]
  work_guest   = 'C:\work'              # working root (imp\, sim\ under it); [guest] required
  user         = "dev"                  # [guest] the interactive user of the STEP 7 session
  import_task  = "taskname"             # [guest] scheduled task (Run As user, Interactive only, 32-bit
  smoke_task   = "taskname"             #   powershell) that runs the launcher below
  # optional, with their defaults:
  connect         = "qemu:///system"
  import_launcher = '<work_guest>\imp\runimp.ps1'     # the file the import task runs
  smoke_launcher  = '<work_guest>\plcsim_up.ps1'      # the file the smoke task runs
  step7_dir       = 'C:\Program Files (x86)\Siemens\Step7'
  codepage        = "ibm866"            # of the guest's console output
  rust_tools      = "/path/on/host"     # the folder of s7daemon-cli.exe and s7com32.exe for the import;
                                        #   default: beside sclbench, else cargo's target/<triple>/release
  stall_minutes   = 10                  # a log not growing this long means a hang: the job's files are fetched
                                        #   into --out, then all is stopped; with a whole summary JSON it is done
  poll_seconds    = 15
  max_minutes     = 240                 # the whole job"#;

/// Where the STEP 7 steps run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// A VM driven through the qemu guest agent (the development host).
    Guest,
    /// 32-bit PowerShell on this PC (the users').
    Local,
}

impl Mode {
    pub fn platform() -> Self {
        match cfg!(windows) {
            true => Mode::Local,
            false => Mode::Guest,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VmConfig {
    pub mode: Mode,
    /// Local mode: the 32-bit PowerShell; empty for the one under `%SystemRoot%\SysWOW64`.
    pub powershell: String,
    pub domain: String,
    pub connect: String,
    pub shared_host: PathBuf,
    pub shared_guest: String,
    pub work_guest: String,
    pub user: String,
    pub import_task: String,
    pub smoke_task: String,
    pub import_launcher: String,
    pub smoke_launcher: String,
    pub step7_dir: String,
    pub codepage: String,
    /// The folder of the import's programs on this host (`import::rust::find` without it).
    pub rust_tools: Option<PathBuf>,
    pub stall: Duration,
    pub poll: Duration,
    pub max: Duration,
}

pub fn default_path() -> Option<PathBuf> {
    crate::project::platform::config_dir().map(|d| d.join("vm.toml"))
}

pub fn load(path: Option<&Path>) -> Result<VmConfig, String> {
    let path = match path {
        Some(p) => p.to_path_buf(),
        None => default_path().ok_or("no home folder: give --config FILE")?,
    };
    let work = crate::project::platform::work_dir().map(|p| p.to_string_lossy().into_owned());
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        // no file is a complete setting in local mode: nothing in it is required there
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && Mode::platform() == Mode::Local => {
            String::new()
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(no_file(&path, &e));
        }
        Err(e) => return Err(format!("{}: {e}\n\n{FORMAT}", path.display())),
    };
    parse_in(&text, Mode::platform(), work).map_err(|e| format!("{}: {e}", path.display()))
}

/// A missing `vm.toml` stops the VM steps only: the first line says so, and
/// which commands need no VM, before the format. A user reading `vm status`
/// as step 9 of the workflow learns here that steps 1 to 8 and the report go
/// on without a VM.
fn no_file(path: &Path, error: &std::io::Error) -> String {
    format!(
        "no settings file at {} ({error}): the VM steps (10 to 12) need one; import, lift, \
         name, build, verify and report need no VM.\n\n{FORMAT}",
        path.display(),
    )
}

fn unquote(value: &str) -> Result<String, String> {
    let v = value.trim();
    for q in ['"', '\''] {
        if let Some(inner) = v.strip_prefix(q).and_then(|s| s.strip_suffix(q)) {
            // basic strings may escape a backslash; literal ones (single quotes) never
            return Ok(match q {
                '"' => inner.replace("\\\\", "\\"),
                _ => inner.to_string(),
            });
        }
    }
    Ok(v.to_string()).and_then(|s| match s.parse::<u64>() {
        Ok(_) => Ok(s),
        Err(_) => Err(format!("`{v}` is neither a quoted string nor a number")),
    })
}

fn number(key: &str, value: &str) -> Result<u64, String> {
    value
        .parse()
        .map_err(|_| format!("{key}: `{value}` is not a whole number"))
}

pub fn parse(text: &str) -> Result<VmConfig, String> {
    parse_in(text, Mode::Guest, None)
}

fn is_valid_user(user: &str) -> bool {
    user.chars()
        .all(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == '-')
}

/// `platform` is the mode of a file without `mode`; `work` the local working folder it does not name.
fn parse_kv(text: &str) -> Result<std::collections::BTreeMap<String, String>, String> {
    let mut map = std::collections::BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("line {}: expected key = value", n + 1))?;
        let value = value.trim();
        let value = match value.chars().next() {
            Some(q @ ('"' | '\'')) => value[1..].find(q).map_or(value, |end| &value[..end + 2]),
            _ => value.split('#').next().unwrap_or("").trim(),
        };
        map.insert(
            key.trim().to_string(),
            unquote(value).map_err(|e| format!("line {}: {e}", n + 1))?,
        );
    }
    Ok(map)
}

fn parse_mode(raw: Option<&str>, platform: Mode) -> Result<Mode, String> {
    match raw {
        None => Ok(platform),
        Some("guest") => Ok(Mode::Guest),
        Some("local") => Ok(Mode::Local),
        Some(other) => Err(format!(
            "mode: `{other}` is neither \"guest\" nor \"local\""
        )),
    }
}

pub fn parse_in(text: &str, platform: Mode, work: Option<String>) -> Result<VmConfig, String> {
    let mut map = parse_kv(text)?;
    let mut take = |key: &str| map.remove(key);
    let mode = parse_mode(take("mode").as_deref(), platform)?;
    let local = mode == Mode::Local;
    // a key the mode does not use is not required (and, if given, ignored)
    let need = |v: Option<String>, key: &str| match (v, local) {
        (Some(v), _) => Ok(v),
        (None, true) => Ok(String::new()),
        (None, false) => Err(format!("missing `{key}`\n\n{FORMAT}")),
    };
    let domain = need(take("domain"), "domain")?;
    let shared_host = PathBuf::from(need(take("shared_host"), "shared_host")?);
    let shared_guest = need(take("shared_guest"), "shared_guest")?;
    let work_guest = match (take("work_guest"), local) {
        (Some(w), _) => w,
        (None, true) => work.ok_or("no home folder: give work_guest")?,
        (None, false) => return Err(format!("missing `work_guest`\n\n{FORMAT}")),
    };
    let user = match (take("user"), local) {
        (None, true) => std::env::var("USERNAME").unwrap_or_default(),
        (v, _) => need(v, "user")?,
    };
    let import_task = need(take("import_task"), "import_task")?;
    let smoke_task = need(take("smoke_task"), "smoke_task")?;
    let powershell = take("powershell").unwrap_or_default();
    let work = work_guest.trim_end_matches('\\');
    let import_launcher = take("import_launcher").unwrap_or(format!("{work}\\imp\\runimp.ps1"));
    let smoke_launcher = take("smoke_launcher").unwrap_or(format!("{work}\\plcsim_up.ps1"));
    let connect = take("connect").unwrap_or("qemu:///system".into());
    let step7_dir = take("step7_dir").unwrap_or(r"C:\Program Files (x86)\Siemens\Step7".into());
    let codepage = take("codepage").unwrap_or("ibm866".into());
    encoding(&codepage)?;
    // `importer` was a setting while the PowerShell import existed; now the Rust import is the
    // only one.
    if let Some(v) = take("importer")
        && v != "rust"
    {
        return Err(format!(
            "importer = \"{v}\": the setting was removed and the PowerShell import is gone; the Rust import is the only one now. Delete the importer line from vm.toml"
        ));
    }
    let rust_tools = take("rust_tools").map(PathBuf::from);
    let mut secs = |key: &str, scale: u64, default: u64| -> Result<Duration, String> {
        Ok(Duration::from_secs(
            take(key)
                .map(|v| number(key, &v))
                .transpose()?
                .unwrap_or(default)
                * scale,
        ))
    };
    let stall = secs("stall_minutes", 60, 10)?;
    let poll = secs("poll_seconds", 1, 15)?;
    let max = secs("max_minutes", 60, 240)?;
    if let Some(extra) = map.keys().next() {
        return Err(format!("unknown key `{extra}`\n\n{FORMAT}"));
    }
    if !local && !is_valid_user(&user) {
        return Err("user: letters, digits and _ . - only".into());
    }
    Ok(VmConfig {
        mode,
        powershell,
        domain,
        connect,
        shared_host,
        shared_guest: shared_guest.trim_end_matches('\\').to_string(),
        work_guest: work.to_string(),
        user,
        import_task,
        smoke_task,
        import_launcher,
        smoke_launcher,
        step7_dir,
        codepage,
        rust_tools,
        stall,
        poll,
        max,
    })
}

/// The encoding of a `codepage` label (encoding_rs knows the WHATWG ones: `ibm866`/`cp866`,
/// `windows-1251`, `utf-8`, ...; not cp437 or cp850).
pub fn encoding(codepage: &str) -> Result<&'static encoding_rs::Encoding, String> {
    encoding_rs::Encoding::for_label(codepage.as_bytes()).ok_or_else(|| {
        format!(
            "codepage `{codepage}`: not a code page the guest's output can be decoded with \
             (ibm866, windows-1251, utf-8, ...)"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str = "# c\ndomain = \"vm1\"\nshared_host = \"/srv/x\"\nshared_guest = 'X:\\share'\nwork_guest = 'C:\\w\\'\nuser = \"dev\"\nimport_task = \"ti\"\nsmoke_task = \"ts\" # note\n";

    #[test]
    fn defaults_fill_the_rest() {
        let c = parse(MINIMAL).unwrap();
        assert_eq!(c.domain, "vm1");
        assert_eq!(c.connect, "qemu:///system");
        assert_eq!(c.import_launcher, r"C:\w\imp\runimp.ps1");
        assert_eq!(c.smoke_launcher, r"C:\w\plcsim_up.ps1");
        assert_eq!(c.smoke_task, "ts");
        assert_eq!(c.stall, Duration::from_secs(600));
    }

    #[test]
    fn an_old_importer_setting_is_refused() {
        let c = parse(MINIMAL).unwrap();
        assert_eq!(c.rust_tools, None);
        let c = parse(&format!(
            "{MINIMAL}importer = \"rust\"\nrust_tools = \"/r\"\n"
        ))
        .unwrap();
        assert_eq!(c.rust_tools, Some(PathBuf::from("/r")));
        for value in ["ps1", "c"] {
            let err = parse(&format!("{MINIMAL}importer = \"{value}\"\n")).unwrap_err();
            assert!(err.contains("importer") && err.contains("removed"), "{err}");
        }
    }

    #[test]
    fn numbers_override() {
        let c = parse(&format!("{MINIMAL}stall_minutes = 3\npoll_seconds = 2\n")).unwrap();
        assert_eq!((c.stall.as_secs(), c.poll.as_secs()), (180, 2));
    }

    #[test]
    fn errors_name_the_problem() {
        assert!(
            parse(&format!("{MINIMAL}colour = 1\n"))
                .unwrap_err()
                .contains("unknown key `colour`")
        );
        assert!(
            parse("domain = \"x\"\n")
                .unwrap_err()
                .contains("missing `shared_host`")
        );
        assert!(parse(&format!("{MINIMAL}poll_seconds = abc\n")).is_err());
        assert!(parse("junk\n").unwrap_err().contains("line 1"));
        // a code page the guest's output cannot be decoded with is said at once, not at the
        // first command
        assert!(
            parse(&format!("{MINIMAL}codepage = \"cp437\"\n"))
                .unwrap_err()
                .contains("codepage")
        );
        assert!(parse(&format!("{MINIMAL}codepage = \"windows-1251\"\n")).is_ok());
    }

    #[test]
    fn local_mode_requires_nothing() {
        let work = Some(r"C:\L\sclbench\work".to_string());
        let c = parse_in("", Mode::Local, work.clone()).unwrap();
        assert_eq!(
            (c.mode, c.work_guest.as_str()),
            (Mode::Local, r"C:\L\sclbench\work")
        );
        assert_eq!(c.stall, Duration::from_secs(600));
        // the same file in guest mode is incomplete; `mode` in the file wins over the platform
        assert!(parse_in("", Mode::Guest, work.clone()).is_err());
        let c = parse_in(
            "mode = \"local\"\nwork_guest = 'D:\\w'\n",
            Mode::Guest,
            None,
        )
        .unwrap();
        assert_eq!((c.mode, c.work_guest.as_str()), (Mode::Local, r"D:\w"));
        assert!(parse_in("mode = \"vm\"\n", Mode::Guest, None).is_err());
        // guest keys in a local file are accepted and unused
        assert!(parse_in("domain = \"d\"\nstall_minutes = 2\n", Mode::Local, work).is_ok());
    }

    #[test]
    fn a_pc_account_may_hold_anything_local_mode_never_quotes_it() {
        let work = Some(r"C:\L".to_string());
        for user in [
            "Ivan Ivanov",
            "\u{418}\u{432}\u{430}\u{43d} \u{41f}\u{435}\u{442}\u{440}\u{43e}\u{432}",
            "a&b",
            "user$1",
        ] {
            let text = format!("user = '{user}'\n");
            let c = parse_in(&text, Mode::Local, work.clone())
                .unwrap_or_else(|e| panic!("{user}: {e}"));
            assert_eq!(c.user, user);
            // the same name goes to `tasklist /fi` in the guest: refused there
            assert!(
                parse_in(&text, Mode::Guest, work.clone()).is_err(),
                "{user}"
            );
        }
        // a local file without `user` takes the PC's own
        let c = parse_in("", Mode::Local, work).unwrap();
        assert_eq!(c.user, std::env::var("USERNAME").unwrap_or_default());
    }
}
