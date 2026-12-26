//! What differs between systems, in one place: the folders of the user's
//! config and cache, `~/` in a typed path, and opening a folder or a file in
//! the system's own program. New code asks here instead of reading `HOME` or
//! running `xdg-open` itself; the older spots move to it as they are touched.
//! Opening a file on Windows goes through the shell (`shell`, a thread of its own).

#[cfg(windows)]
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The user's home folder.
pub fn home() -> Option<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var)
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

/// The environment as these functions see it; a test gives its own.
type Env<'a> = &'a dyn Fn(&str) -> Option<std::ffi::OsString>;

fn home_in(env: Env<'_>, windows: bool) -> Option<PathBuf> {
    env(if windows { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// `%APPDATA%`; an unset one is not "no home folder": the profile has the same folder.
fn appdata_in(env: Env<'_>) -> Option<PathBuf> {
    match env("APPDATA") {
        Some(dir) => Some(PathBuf::from(dir)),
        None => home_in(env, true).map(|home| home.join("AppData").join("Roaming")),
    }
}

/// `%LOCALAPPDATA%`, else the same folder under the profile.
fn local_appdata_in(env: Env<'_>) -> Option<PathBuf> {
    match env("LOCALAPPDATA") {
        Some(dir) => Some(PathBuf::from(dir)),
        None => home_in(env, true).map(|home| home.join("AppData").join("Local")),
    }
}

fn env(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name).filter(|v| !v.is_empty())
}

/// Where sclbench keeps the user's settings (`llm.toml`, its key file):
/// `~/.config/sclbench`, which is where the command line reads
/// `llm.toml` from; `%APPDATA%\sclbench` on Windows.
pub fn config_dir() -> Option<PathBuf> {
    config_dir_in(&env, cfg!(windows))
}

fn config_dir_in(env: Env<'_>, windows: bool) -> Option<PathBuf> {
    if windows {
        return Some(appdata_in(env)?.join("sclbench"));
    }
    Some(home_in(env, windows)?.join(".config").join("sclbench"))
}

/// Where sclbench keeps what can be made again (the model's reply cache, the
/// logs of the window's jobs): `$XDG_CACHE_HOME/sclbench` or
/// `~/.cache/sclbench`; `%LOCALAPPDATA%\sclbench\cache` on Windows, as the
/// command line's own module says.
pub fn cache_dir() -> Option<PathBuf> {
    cache_dir_in(&env, cfg!(windows))
}

fn cache_dir_in(env: Env<'_>, windows: bool) -> Option<PathBuf> {
    if windows {
        return Some(local_appdata_in(env)?.join("sclbench").join("cache"));
    }
    let base = env("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| home_in(env, windows).map(|h| h.join(".cache")))?;
    Some(base.join("sclbench"))
}

/// A typed path with a leading `~/` (or `~\`) read as the home folder.
pub fn expand_home(text: &str) -> PathBuf {
    let rest = text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\"));
    match (rest, home()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(text),
    }
}

/// The program that opens a folder in the system's own: the file manager or
/// the file's default program. `$SCLBENCH_OPENER` stands in for it in a trial.
pub fn opener() -> PathBuf {
    if let Some(program) = std::env::var_os("SCLBENCH_OPENER").filter(|p| !p.is_empty()) {
        return PathBuf::from(program);
    }
    PathBuf::from(if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    })
}

/// How [`open_path`] showed the path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opened {
    /// In the file manager, or the file in its own program.
    Itself,
    /// No program opens such a file: Windows asked which one should (the
    /// association is not changed); `chosen` is false when the user closed it.
    #[cfg_attr(not(windows), allow(dead_code, reason = "only the Windows shell asks"))]
    AskedWhichProgram { chosen: bool },
    /// Neither: the file is shown selected in its folder.
    #[cfg_attr(not(windows), allow(dead_code, reason = "only the Windows shell asks"))]
    InFolder,
}

/// Opens `path`: a folder in the file manager, a file in its own program.
/// How it was shown, or why it could not be.
///
/// It may block while Windows asks which program to use, so the window calls
/// it off its own thread: on Windows a file goes through the shell, which
/// pumps the window's messages while it works, and a click handler that does
/// so is entered again by its own window (12-09: "Open" on the IO table ended
/// the GUI with 0xc0000409, `panic_cannot_unwind` in gpui's window procedure
/// under `ShellExecuteW`).
pub fn open_path(path: &Path) -> Result<Opened, String> {
    #[cfg(windows)]
    if !path.is_dir() {
        // `explorer` is for folders: on a file (an `.html` report) it may
        // fail, as it may on a path with `/` between its parts
        return shell::open_file(path);
    }
    open_with(&opener(), path).map(|()| Opened::Itself)
}

#[cfg(windows)]
mod shell;

/// The shell found no program for a file that exists: no association
/// (`ERROR_NO_ASSOCIATION`, `SE_ERR_NOASSOC`, `SE_ERR_ASSOCINCOMPLETE`), or one
/// whose program is gone (file or path not found, for a file checked to be
/// there). 12-09: an `.html` report in a VM without a browser answered 31.
#[cfg(any(windows, test))]
fn no_program(error: i32, inst_app: isize) -> bool {
    const NOT_FOUND: [i32; 2] = [2, 3];
    const ERROR_NO_ASSOCIATION: i32 = 1155;
    const SE_ERR_ASSOCINCOMPLETE: isize = 27;
    const SE_ERR_NOASSOC: isize = 31;
    NOT_FOUND.contains(&error)
        || error == ERROR_NO_ASSOCIATION
        || matches!(inst_app, SE_ERR_ASSOCINCOMPLETE | SE_ERR_NOASSOC)
}

/// The line for the user beside the button that opened `path`; `None` when
/// it simply opened.
pub fn open_note(path: &Path, done: &Result<Opened, String>) -> Option<String> {
    let kind = match path.extension() {
        Some(ext) => format!(".{} files", ext.to_string_lossy()),
        None => "this file".to_owned(),
    };
    match done {
        Ok(Opened::Itself | Opened::AskedWhichProgram { chosen: true }) => None,
        Ok(Opened::AskedWhichProgram { chosen: false }) => Some(format!(
            "No program opens {kind} here, and none was chosen: {}",
            path.display()
        )),
        Ok(Opened::InFolder) => Some(format!(
            "No program opens {kind} here: the file is shown in its folder."
        )),
        Err(why) => Some(why.clone()),
    }
}

/// [`open_path`] with the program given.
pub fn open_with(program: &Path, path: &Path) -> Result<(), String> {
    let mut command = Command::new(program);
    command.arg(path);
    spawn_reaped(command, program)
}

/// Starts `command`, its output dropped, and waits for it in the background so
/// that it is reaped. No console window comes with it on Windows.
fn spawn_reaped(mut command: Command, program: &Path) -> Result<(), String> {
    #[cfg(windows)]
    command.creation_flags(crate::sys::process::CREATE_NO_WINDOW);
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", program.display()))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_program_is_told_from_other_errors() {
        assert!(no_program(1155, 0));
        assert!(no_program(0, 31));
        assert!(no_program(0, 27));
        assert!(no_program(2, 2));
        assert!(!no_program(5, 5));
        assert!(!no_program(1223, 0));
    }

    #[test]
    fn the_note_says_what_happened_instead() {
        let report = Path::new("/r/a b.html");
        assert_eq!(open_note(report, &Ok(Opened::Itself)), None);
        let chosen = Opened::AskedWhichProgram { chosen: true };
        assert_eq!(open_note(report, &Ok(chosen)), None);
        let closed = Opened::AskedWhichProgram { chosen: false };
        assert_eq!(
            open_note(report, &Ok(closed)).as_deref(),
            Some("No program opens .html files here, and none was chosen: /r/a b.html")
        );
        assert_eq!(
            open_note(report, &Ok(Opened::InFolder)).as_deref(),
            Some("No program opens .html files here: the file is shown in its folder.")
        );
        assert_eq!(
            open_note(Path::new("/r/x"), &Err("cannot open /r/x".into())).as_deref(),
            Some("cannot open /r/x")
        );
    }

    #[test]
    fn a_typed_home_path_is_expanded_and_others_are_not() {
        let plain = expand_home("/data/p.sclb");
        assert_eq!(plain, PathBuf::from("/data/p.sclb"));
        if let Some(home) = home() {
            assert_eq!(expand_home("~/p.sclb"), home.join("p.sclb"));
        }
        assert_eq!(expand_home("~x/p"), PathBuf::from("~x/p"));
    }

    fn env<'a>(
        pairs: &'a [(&'a str, &'a str)],
    ) -> impl Fn(&str) -> Option<std::ffi::OsString> + 'a {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| std::ffi::OsString::from(v))
        }
    }

    #[test]
    fn linux_folders_are_the_command_lines() {
        let e = env(&[("HOME", "/h"), ("XDG_CACHE_HOME", "/c")]);
        assert_eq!(config_dir_in(&e, false), Some("/h/.config/sclbench".into()));
        assert_eq!(cache_dir_in(&e, false), Some("/c/sclbench".into()));
        let e = env(&[("HOME", "/h")]);
        assert_eq!(cache_dir_in(&e, false), Some("/h/.cache/sclbench".into()));
        assert_eq!(config_dir_in(&env(&[]), false), None);
    }

    #[test]
    fn windows_folders_fall_back_to_the_profile() {
        let e = env(&[
            ("APPDATA", r"C:\A"),
            ("LOCALAPPDATA", r"C:\L"),
            ("USERPROFILE", r"C:\Users\a b"),
        ]);
        assert_eq!(
            config_dir_in(&e, true),
            Some(PathBuf::from(r"C:\A").join("sclbench"))
        );
        assert_eq!(
            cache_dir_in(&e, true),
            Some(PathBuf::from(r"C:\L").join("sclbench").join("cache"))
        );
        // AppData unset, the profile set: the same folders, not an error (`join` separates as this
        // host does, so the parts are compared)
        let e = env(&[("USERPROFILE", r"C:\Users\a b")]);
        let profile = PathBuf::from(r"C:\Users\a b");
        assert_eq!(
            config_dir_in(&e, true),
            Some(profile.join("AppData").join("Roaming").join("sclbench"))
        );
        assert_eq!(
            cache_dir_in(&e, true),
            Some(
                profile
                    .join("AppData")
                    .join("Local")
                    .join("sclbench")
                    .join("cache")
            )
        );
        assert_eq!(config_dir_in(&env(&[]), true), None);
        assert_eq!(cache_dir_in(&env(&[]), true), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_opener_is_started_with_the_path() {
        let dir = std::env::temp_dir().join(format!("sclbench-platform-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("seen.txt");
        let tmp = dir.join("seen.tmp");
        let stub = dir.join("opener.sh");
        // Other tests in this process spawn commands while this test runs: a
        // write descriptor open here would be inherited by their forked child
        // and make exec of the script fail with ETXTBSY. A separate process
        // writes and closes it before this one starts it.
        let mut writer = Command::new("sh")
            .args(["-c", "cat > \"$1\"", "sh"])
            .arg(&stub)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        {
            use std::io::Write as _;
            let mut stdin = writer.stdin.take().unwrap();
            stdin
                .write_all(
                    format!(
                        "#!/bin/sh\nprintf '%s\\n' \"$1\" > '{}' && mv '{}' '{}'\n",
                        tmp.display(),
                        tmp.display(),
                        log.display()
                    )
                    .as_bytes(),
                )
                .unwrap();
        }
        assert!(writer.wait().unwrap().success());
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        open_with(&stub, Path::new("/some/folder")).unwrap();
        let started = std::time::Instant::now();
        while !log.exists() {
            assert!(
                started.elapsed() < std::time::Duration::from_secs(5),
                "the opener published no path"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(
            std::fs::read_to_string(&log).unwrap().trim(),
            "/some/folder"
        );
        assert!(open_with(&dir.join("missing"), Path::new("/x")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
