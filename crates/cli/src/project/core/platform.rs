//! Where the per-user files live. Linux (the development host): `~/.config/sclbench/` and
//! `$XDG_CACHE_HOME/sclbench` (else `~/.cache/sclbench`). Windows (the users' PCs beside STEP 7):
//! `%APPDATA%\sclbench\` and `%LOCALAPPDATA%\sclbench\cache`. The key file is only read, never
//! written, so its 0600 mode is a matter for the user (a Unix notion; on Windows the folder under
//! %APPDATA% is already private to the user).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

fn var(name: &str) -> Option<OsString> {
    std::env::var_os(name).filter(|v| !v.is_empty())
}

/// The environment as these functions see it; a test gives its own.
type Env<'a> = &'a dyn Fn(&str) -> Option<OsString>;

fn userprofile(env: Env<'_>) -> Option<PathBuf> {
    env("USERPROFILE").map(PathBuf::from)
}

/// `%APPDATA%`; an unset one is not "no home folder": the profile has the same folder.
fn appdata(env: Env<'_>) -> Option<PathBuf> {
    match env("APPDATA") {
        Some(dir) => Some(PathBuf::from(dir)),
        None => userprofile(env).map(|home| home.join("AppData").join("Roaming")),
    }
}

/// `%LOCALAPPDATA%`, else the same folder under the profile.
fn local_appdata(env: Env<'_>) -> Option<PathBuf> {
    match env("LOCALAPPDATA") {
        Some(dir) => Some(PathBuf::from(dir)),
        None => userprofile(env).map(|home| home.join("AppData").join("Local")),
    }
}

/// The folder of the settings files (`llm.toml`, `llm.key`, `vm.toml`).
pub fn config_dir() -> Option<PathBuf> {
    config_dir_in(&|n| var(n), cfg!(windows))
}

fn config_dir_in(env: Env<'_>, windows: bool) -> Option<PathBuf> {
    if windows {
        Some(appdata(env)?.join("sclbench"))
    } else {
        Some(PathBuf::from(env("HOME")?).join(".config/sclbench"))
    }
}

/// The folder of the reply cache of `name`.
pub fn cache_dir() -> Option<PathBuf> {
    cache_dir_in(&|n| var(n), cfg!(windows))
}

fn cache_dir_in(env: Env<'_>, windows: bool) -> Option<PathBuf> {
    if windows {
        return Some(local_appdata(env)?.join("sclbench").join("cache"));
    }
    let base = match env("XDG_CACHE_HOME") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env("HOME")?).join(".cache"),
    };
    Some(base.join("sclbench"))
}

/// The working folder of the STEP 7 steps run on this PC (`sclbench vm` in local mode): copies of
/// the original project and the scripts. Not the cache: a copy of a project is not to be dropped
/// by cleaning caches, and it is large.
pub fn work_dir() -> Option<PathBuf> {
    work_dir_in(&|n| var(n), cfg!(windows))
}

fn work_dir_in(env: Env<'_>, windows: bool) -> Option<PathBuf> {
    if windows {
        return Some(local_appdata(env)?.join("sclbench").join("work"));
    }
    cache_dir_in(env, windows).map(|d| d.with_file_name("sclbench-work"))
}

/// `fs::canonicalize` for paths that are shown to the user or stored: Windows answers with the
/// verbatim form `\\?\C:\dir`, which no one types and tools such as `cmd` mishandle; the plain
/// `C:\dir` is returned when the verbatim path holds a drive letter (the forms that need the
/// prefix, UNC and very long paths, are kept).
pub fn canonicalize(path: &Path) -> std::io::Result<PathBuf> {
    std::fs::canonicalize(path).map(plain)
}

/// The length limit is in UTF-16 code units, as Windows counts a path: 140 Cyrillic letters are
/// 280 bytes of UTF-8 but 140 units, and the prefix is not needed for them.
fn plain(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest)
            if rest.len() >= 3
                && rest.as_bytes()[1..3] == *b":\\"
                && rest.encode_utf16().count() < 260 =>
        {
            PathBuf::from(rest)
        }
        _ => path,
    }
}

/// The user's home folder.
fn home() -> Option<PathBuf> {
    var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// A path of a settings file: `~/` (and `~\` on Windows) stands for the home folder.
pub fn expand_home(path: &str) -> PathBuf {
    let rest = path
        .strip_prefix("~/")
        .or_else(|| cfg!(windows).then(|| path.strip_prefix("~\\")).flatten());
    match (rest, home()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => Path::new(path).to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| OsString::from(v))
        }
    }

    #[test]
    fn linux_places() {
        let e = env(&[("HOME", "/h")]);
        assert_eq!(config_dir_in(&e, false), Some("/h/.config/sclbench".into()));
        assert_eq!(cache_dir_in(&e, false), Some("/h/.cache/sclbench".into()));
        let e = env(&[("HOME", "/h"), ("XDG_CACHE_HOME", "/c")]);
        assert_eq!(cache_dir_in(&e, false), Some("/c/sclbench".into()));
        assert_eq!(config_dir_in(&env(&[]), false), None);
        // the Windows variables mean nothing here
        let e = env(&[("APPDATA", "/a")]);
        assert_eq!(config_dir_in(&e, false), None);
    }

    #[test]
    fn linux_work_dir_is_not_the_cache() {
        let e = env(&[("HOME", "/h")]);
        assert_eq!(
            work_dir_in(&e, false),
            Some("/h/.cache/sclbench-work".into())
        );
    }

    #[test]
    fn windows_places() {
        let e = env(&[
            ("APPDATA", r"C:\A"),
            ("LOCALAPPDATA", r"C:\L"),
            ("USERPROFILE", r"C:\U"),
        ]);
        assert_eq!(
            config_dir_in(&e, true),
            Some(PathBuf::from(r"C:\A").join("sclbench"))
        );
        assert_eq!(
            cache_dir_in(&e, true),
            Some(PathBuf::from(r"C:\L").join("sclbench").join("cache"))
        );
        assert_eq!(
            work_dir_in(&e, true),
            Some(PathBuf::from(r"C:\L").join("sclbench").join("work"))
        );
    }

    #[test]
    fn a_missing_appdata_comes_from_the_profile() {
        let e = env(&[("USERPROFILE", r"C:\Users\a b")]);
        let profile = PathBuf::from(r"C:\Users\a b");
        // `join` separates as this host does: the folders, not their spelling, are asserted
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
        assert_eq!(
            work_dir_in(&e, true),
            Some(
                profile
                    .join("AppData")
                    .join("Local")
                    .join("sclbench")
                    .join("work")
            )
        );
        // neither profile nor AppData is still no home folder
        assert_eq!(config_dir_in(&env(&[]), true), None);
        assert_eq!(cache_dir_in(&env(&[]), true), None);
    }

    #[test]
    fn the_verbatim_prefix_goes_only_before_a_drive() {
        for (from, to) in [
            (r"\\?\C:\a\b", r"C:\a\b"),
            (r"\\?\UNC\srv\share", r"\\?\UNC\srv\share"),
            (r"\\?\\.\pipe\x", r"\\?\\.\pipe\x"),
            ("/home/a", "/home/a"),
        ] {
            assert_eq!(plain(PathBuf::from(from)), PathBuf::from(to), "{from}");
        }
    }

    #[test]
    fn the_260_limit_counts_utf16_units() {
        // 140 Cyrillic letters: 280 bytes of UTF-8, 143 UTF-16 units: plain
        let narrow = format!(r"\\?\C:\{}", "\u{44f}".repeat(140));
        assert_eq!(plain(PathBuf::from(&narrow)), PathBuf::from(&narrow[4..]));
        // 258 + 3 = 261 units: the prefix stays
        let wide = format!(r"\\?\C:\{}", "\u{44f}".repeat(258));
        assert_eq!(plain(PathBuf::from(&wide)), PathBuf::from(&wide));
        // 256 + 3 = 259 units: still plain
        let edge = format!(r"\\?\C:\{}", "\u{44f}".repeat(256));
        assert_eq!(plain(PathBuf::from(&edge)), PathBuf::from(&edge[4..]));
    }

    #[test]
    fn plain_paths_stay() {
        assert_eq!(expand_home("rel/x"), PathBuf::from("rel/x"));
    }
}
