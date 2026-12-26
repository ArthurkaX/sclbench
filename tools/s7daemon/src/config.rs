//! The settings: `s7daemon.ini` beside the program (`key = value` lines, `#` comments), the
//! hotkey's text, e.g. `Alt+Q`, and the command lines of the diff and git programs.

// Alt alone: the hotkey is registered only while the Manager or a window of a run is in front
// (`desktop::front`), and no menu of the Manager has Q as its access key; Ctrl+Alt is AltGr on
// German and Polish layouts, where Ctrl+Alt+Q types `@`
pub const DEFAULT_HOTKEY: &str = "Alt+Q";

/// `RegisterHotKey`'s modifier bits (MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN).
pub const MOD_ALT: u32 = 0x1;
pub const MOD_CONTROL: u32 = 0x2;
pub const MOD_SHIFT: u32 = 0x4;
pub const MOD_WIN: u32 = 0x8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub vk: u32,
}

impl Hotkey {
    pub fn parse(text: &str) -> Result<Hotkey, String> {
        let mut modifiers = 0;
        let mut vk = None;
        for part in text.split('+').map(str::trim) {
            let upper = part.to_ascii_uppercase();
            let bit = match upper.as_str() {
                "CTRL" | "CONTROL" | "STRG" => Some(MOD_CONTROL),
                "ALT" => Some(MOD_ALT),
                "SHIFT" => Some(MOD_SHIFT),
                "WIN" => Some(MOD_WIN),
                _ => None,
            };
            match bit {
                Some(b) => modifiers |= b,
                None if vk.is_some() => return Err(format!("{text}: more than one key")),
                None => {
                    vk = Some(
                        key_code(&upper).ok_or_else(|| format!("{text}: unknown key {part:?}"))?,
                    )
                }
            }
        }
        let vk = vk.ok_or_else(|| format!("{text}: no key, only modifiers"))?;
        if modifiers & !MOD_SHIFT == 0 && !(0x70..=0x87).contains(&vk) {
            return Err(format!(
                "{text}: a key without Ctrl, Alt or Win would be taken from every program"
            ));
        }
        Ok(Hotkey { modifiers, vk })
    }
}

/// The virtual-key code of a key's name: a letter, a digit, F1–F24, or one of a few named keys.
fn key_code(name: &str) -> Option<u32> {
    let b = name.as_bytes();
    match name {
        _ if b.len() == 1 && (b[0].is_ascii_uppercase() || b[0].is_ascii_digit()) => {
            Some(u32::from(b[0]))
        }
        "SPACE" => Some(0x20),
        "INSERT" | "INS" => Some(0x2D),
        "HOME" => Some(0x24),
        "END" => Some(0x23),
        "PAUSE" => Some(0x13),
        _ => {
            let n: u32 = name.strip_prefix('F')?.parse().ok()?;
            (1..=24).contains(&n).then(|| 0x6F + n)
        }
    }
}

/// What the hotkey and a click on the tray icon open (`menu =`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Menu {
    /// The quick window (gpui); the Win32 menu when it cannot start.
    #[default]
    Window,
    /// The Win32 menu always.
    Classic,
}

/// Which helpers beside the exe reach STEP 7 (`helper =` in s7daemon.ini).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HelperKind {
    /// `s7read32.exe` and `s7write32.exe`, one process a command: the fallback.
    C,
    /// `s7com32.exe`, one process a run (`step7::session`); the C ones when it is missing.
    #[default]
    Rust,
}

/// How an export gets block texts. All write checks always use STEP 7.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Texts {
    #[default]
    Simatic,
    Files,
}

impl Texts {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.to_ascii_lowercase().as_str() {
            "simatic" => Ok(Self::Simatic),
            "files" => Ok(Self::Files),
            _ => Err(format!("expected simatic or files, got {value:?}")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub hotkey: String,
    /// git; empty for `git` on PATH.
    pub git: String,
    /// The diff program 3 opens: a command line with `{left}` (STEP 7) and `{right}` (disk);
    /// empty: a `git diff` of the two written to a file, opened.
    pub diff: String,
    /// The git program 7 opens: a command line with `{dir}`; empty: the folder in Explorer.
    pub git_program: String,
    /// `c` the one-shot `s7read32.exe`/`s7write32.exe`, `rust` (default) the session helper
    /// `s7com32.exe` (the C ones when it is missing).
    pub helper: HelperKind,
    pub texts: Texts,
    pub menu: Menu,
    /// sclbench-gui.exe for 9 Open in sclbench; empty: the one beside s7daemon.exe.
    pub sclbench_gui: String,
    /// sclbench.exe (a write from sclbench: `project restore`, `runs add`, `verify`); empty: beside
    /// s7daemon.exe.
    pub sclbench: String,
    /// "Ignore time stamps" in the online-diff window: blocks that differ only in time count as
    /// equal (the default). Off: they show as differing with the remark "time only".
    pub ignore_time: bool,
    /// "Ignore label names" in the online-diff window: when one side has generated labels
    /// (`Mnnn`), both sides render labels in neutral order-of-definition form (the default).
    pub ignore_label_names: bool,
    /// "Ignore comments" in the online-diff window: a CPU and an upload keep no comments and
    /// titles, so lines differing only in them are no difference (the default).
    pub ignore_comments: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            hotkey: DEFAULT_HOTKEY.into(),
            git: String::new(),
            diff: String::new(),
            git_program: String::new(),
            helper: HelperKind::default(),
            texts: Texts::default(),
            menu: Menu::default(),
            sclbench_gui: String::new(),
            sclbench: String::new(),
            ignore_time: true,
            ignore_label_names: true,
            ignore_comments: true,
        }
    }
}

impl Config {
    /// The text of `s7daemon.ini` with `ignore_time` set, keeping every other line, its
    /// comments and its line endings; the setting is appended when the file lacks it.
    pub fn with_ignore_time(text: &str, value: bool) -> String {
        Self::with_flag(text, "ignore_time", value)
    }

    /// The text of `s7daemon.ini` with `ignore_label_names` set, as [`Self::with_ignore_time`].
    pub fn with_ignore_label_names(text: &str, value: bool) -> String {
        Self::with_flag(text, "ignore_label_names", value)
    }

    /// The text of `s7daemon.ini` with `ignore_comments` set, as [`Self::with_ignore_time`].
    pub fn with_ignore_comments(text: &str, value: bool) -> String {
        Self::with_flag(text, "ignore_comments", value)
    }

    /// `text` with boolean setting `key` set, keeping every other line, its comments and line
    /// endings; the setting is appended when the file lacks it.
    fn with_flag(text: &str, key: &str, value: bool) -> String {
        let val = if value { "true" } else { "false" };
        let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let mut out = String::new();
        let mut seen = false;
        for chunk in text.split_inclusive('\n') {
            let body = chunk
                .strip_suffix('\n')
                .unwrap_or(chunk)
                .strip_suffix('\r')
                .unwrap_or(chunk.strip_suffix('\n').unwrap_or(chunk));
            let bom = body.starts_with('\u{feff}');
            let line = body.trim_start_matches('\u{feff}').trim();
            let is_key = !line.starts_with('#')
                && !line.starts_with(';')
                && line
                    .split_once('=')
                    .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key));
            if is_key {
                seen = true;
                let ending = if chunk.ends_with("\r\n") {
                    "\r\n"
                } else if chunk.ends_with('\n') {
                    "\n"
                } else {
                    ""
                };
                out.push_str(if bom { "\u{feff}" } else { "" });
                out.push_str(&format!("{key} = {val}{ending}"));
            } else {
                out.push_str(chunk);
            }
        }
        if !seen {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push_str(nl);
            }
            out.push_str(&format!("{key} = {val}{nl}"));
        }
        out
    }

    /// The settings a file's text gives; unknown keys are reported, not fatal.
    pub fn parse(text: &str) -> (Config, Vec<String>) {
        let mut cfg = Config::default();
        let mut warnings = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim().trim_start_matches('\u{feff}');
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                warnings.push(format!("line {}: no '='", n + 1));
                continue;
            };
            let raw = value.trim().to_string();
            let value = raw.trim_matches('"').to_string();
            match key.trim().to_ascii_lowercase().as_str() {
                "hotkey" => cfg.hotkey = value,
                "git" => cfg.git = value,
                "sclbench_gui" => cfg.sclbench_gui = value,
                "sclbench" => cfg.sclbench = value,
                // command lines keep their quotes
                "diff" => cfg.diff = raw,
                "git_program" => cfg.git_program = raw,
                "texts" => match Texts::parse(&value) {
                    Ok(texts) => cfg.texts = texts,
                    Err(e) => warnings.push(format!("line {}: texts, {e}", n + 1)),
                },
                "helper" => match value.to_ascii_lowercase().as_str() {
                    "c" => cfg.helper = HelperKind::C,
                    "" | "rust" => cfg.helper = HelperKind::Rust,
                    _ => warnings.push(format!("line {}: helper = c | rust, not {value:?}", n + 1)),
                },
                "menu" => match value.to_ascii_lowercase().as_str() {
                    "" | "window" => cfg.menu = Menu::Window,
                    "classic" => cfg.menu = Menu::Classic,
                    _ => warnings.push(format!(
                        "line {}: menu = window | classic, not {value:?}",
                        n + 1
                    )),
                },
                "ignore_time" => match value.to_ascii_lowercase().as_str() {
                    "" | "true" | "yes" | "on" | "1" => cfg.ignore_time = true,
                    "false" | "no" | "off" | "0" => cfg.ignore_time = false,
                    _ => warnings.push(format!(
                        "line {}: ignore_time = true | false, not {value:?}",
                        n + 1
                    )),
                },
                "ignore_label_names" => match value.to_ascii_lowercase().as_str() {
                    "" | "true" | "yes" | "on" | "1" => cfg.ignore_label_names = true,
                    "false" | "no" | "off" | "0" => cfg.ignore_label_names = false,
                    _ => warnings.push(format!(
                        "line {}: ignore_label_names = true | false, not {value:?}",
                        n + 1
                    )),
                },
                "ignore_comments" => match value.to_ascii_lowercase().as_str() {
                    "" | "true" | "yes" | "on" | "1" => cfg.ignore_comments = true,
                    "false" | "no" | "off" | "0" => cfg.ignore_comments = false,
                    _ => warnings.push(format!(
                        "line {}: ignore_comments = true | false, not {value:?}",
                        n + 1
                    )),
                },
                other => warnings.push(format!("line {}: unknown setting {other:?}", n + 1)),
            }
        }
        (cfg, warnings)
    }
}

/// A command line taken apart (double quotes group, as Windows programs read them) with
/// `{name}` placeholders replaced; a placeholder the line lacks is appended.
pub fn command_line(template: &str, values: &[(&str, &str)]) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let (mut quoted, mut any) = (false, false);
    for c in template.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any || !cur.is_empty() {
                    parts.push(std::mem::take(&mut cur));
                }
                any = false;
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        parts.push(cur);
    }
    for (k, v) in values {
        let mark = format!("{{{k}}}");
        if parts.iter().skip(1).any(|p| p.contains(&mark)) {
            for p in parts.iter_mut().skip(1) {
                *p = p.replace(&mark, v);
            }
        } else if !parts.is_empty() {
            parts.push(v.to_string());
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_hotkey() {
        assert_eq!(
            Hotkey::parse(DEFAULT_HOTKEY),
            Ok(Hotkey {
                modifiers: MOD_ALT,
                vk: u32::from(b'Q')
            })
        );
    }

    #[test]
    fn hotkey_forms() {
        assert_eq!(
            Hotkey::parse("alt + shift + f9").unwrap(),
            Hotkey {
                modifiers: MOD_ALT | MOD_SHIFT,
                vk: 0x78
            }
        );
        assert_eq!(
            Hotkey::parse("Win+1").unwrap(),
            Hotkey {
                modifiers: MOD_WIN,
                vk: 0x31
            }
        );
        assert_eq!(
            Hotkey::parse("F12").unwrap(),
            Hotkey {
                modifiers: 0,
                vk: 0x7B
            }
        );
        assert!(Hotkey::parse("Q").is_err());
        assert!(Hotkey::parse("Shift+Q").is_err());
        assert!(Hotkey::parse("Ctrl+Alt").is_err());
        assert!(Hotkey::parse("Ctrl+Q+W").is_err());
        assert!(Hotkey::parse("Ctrl+Enterr").is_err());
        assert!(Hotkey::parse("Ctrl+F25").is_err());
    }

    #[test]
    fn export_texts() {
        for (line, mode, warnings) in [
            ("", Texts::Simatic, 0),
            ("texts = simatic", Texts::Simatic, 0),
            ("texts = FILES", Texts::Files, 0),
            ("texts = other", Texts::Simatic, 1),
        ] {
            let (cfg, w) = Config::parse(line);
            assert_eq!((cfg.texts, w.len()), (mode, warnings));
        }
    }

    #[test]
    fn config_file() {
        let (cfg, warn) = Config::parse(
            "\u{feff}# comment\nhotkey = Ctrl+Shift+S\n\nfoo=1\nbad\ndiff = \"C:\\WinMerge\\WinMergeU.exe\" /r {left} {right}\n",
        );
        assert_eq!(cfg.hotkey, "Ctrl+Shift+S");
        assert_eq!(cfg.diff, r#""C:\WinMerge\WinMergeU.exe" /r {left} {right}"#);
        assert_eq!(warn.len(), 2);
        assert_eq!(cfg.menu, Menu::Window);
        assert_eq!(Config::parse("").0, Config::default());
        let (cfg, warn) = Config::parse(
            "sclbench_gui = \"D:\\sb\\sclbench-gui.exe\"\nsclbench = D:\\sb\\sclbench.exe\n",
        );
        assert_eq!(
            (cfg.sclbench_gui.as_str(), cfg.sclbench.as_str(), warn.len()),
            (r"D:\sb\sclbench-gui.exe", r"D:\sb\sclbench.exe", 0)
        );
        let table = [
            ("menu = classic", Menu::Classic, 0),
            ("MENU = Classic", Menu::Classic, 0),
            ("menu = window", Menu::Window, 0),
            ("menu =", Menu::Window, 0),
            ("menu = gpui", Menu::Window, 1),
        ];
        for (text, menu, warnings) in table {
            let (cfg, warn) = Config::parse(text);
            assert_eq!((cfg.menu, warn.len()), (menu, warnings), "{text}");
        }
        let table = [
            ("", HelperKind::Rust, 0),
            ("helper = rust", HelperKind::Rust, 0),
            ("HELPER = \"Rust\"", HelperKind::Rust, 0),
            ("helper = c", HelperKind::C, 0),
            ("helper =", HelperKind::Rust, 0),
            ("helper = powershell", HelperKind::Rust, 1),
        ];
        for (text, helper, warnings) in table {
            let (cfg, warn) = Config::parse(text);
            assert_eq!((cfg.helper, warn.len()), (helper, warnings), "{text}");
        }
        assert!(Config::default().ignore_time);
        assert!(Config::default().ignore_label_names);
        let table = [
            ("", true, 0),
            ("ignore_time = true", true, 0),
            ("IGNORE_TIME = YES", true, 0),
            ("ignore_time = false", false, 0),
            ("ignore_time = off", false, 0),
            ("ignore_time = 0", false, 0),
            ("ignore_time = maybe", true, 1),
        ];
        for (text, ignore_time, warnings) in table {
            let (cfg, warn) = Config::parse(text);
            assert_eq!(
                (cfg.ignore_time, warn.len()),
                (ignore_time, warnings),
                "{text}"
            );
        }
        let table = [
            ("", true, 0),
            ("ignore_label_names = true", true, 0),
            ("IGNORE_LABEL_NAMES = ON", true, 0),
            ("ignore_label_names = false", false, 0),
            ("ignore_label_names = no", false, 0),
            ("ignore_label_names = 0", false, 0),
            ("ignore_label_names = maybe", true, 1),
        ];
        for (text, ignore_label_names, warnings) in table {
            let (cfg, warn) = Config::parse(text);
            assert_eq!(
                (cfg.ignore_label_names, warn.len()),
                (ignore_label_names, warnings),
                "{text}"
            );
        }
    }

    #[test]
    fn with_ignore_time_replaces_or_appends_without_losing_the_file() {
        let text =
            "\u{feff}# comment\r\nhotkey = Alt+Q\r\nignore_time = true\r\nmenu = classic\r\n";
        let out = Config::with_ignore_time(text, false);
        assert_eq!(
            out,
            "\u{feff}# comment\r\nhotkey = Alt+Q\r\nignore_time = false\r\nmenu = classic\r\n"
        );
        assert!(!Config::parse(&out).0.ignore_time);
        let appended = Config::with_ignore_time("hotkey = Alt+Q", false);
        assert_eq!(appended, "hotkey = Alt+Q\nignore_time = false\n");
        assert!(!Config::parse(&appended).0.ignore_time);
        assert_eq!(Config::with_ignore_time("", true), "ignore_time = true\n");
        // a comment naming the setting is not the setting
        let commented = "# ignore_time = false\n";
        assert_eq!(
            Config::with_ignore_time(commented, false),
            "# ignore_time = false\nignore_time = false\n"
        );
    }

    #[test]
    fn ignore_comments_is_on_until_switched_off() {
        assert!(Config::default().ignore_comments);
        let off = Config::with_ignore_comments("hotkey = Alt+Q\r\n", false);
        assert_eq!(off, "hotkey = Alt+Q\r\nignore_comments = false\r\n");
        let (cfg, warnings) = Config::parse(&off);
        assert!(!cfg.ignore_comments && warnings.is_empty());
        let (cfg, warnings) = Config::parse("ignore_comments = maybe");
        assert!(cfg.ignore_comments && warnings.len() == 1);
    }

    #[test]
    fn with_ignore_label_names_replaces_or_appends_keeping_the_rest() {
        let text = "hotkey = Alt+Q\r\nignore_label_names = true\r\n";
        let out = Config::with_ignore_label_names(text, false);
        assert_eq!(out, "hotkey = Alt+Q\r\nignore_label_names = false\r\n");
        assert!(!Config::parse(&out).0.ignore_label_names);
        assert_eq!(
            Config::with_ignore_label_names("hotkey = Alt+Q", false),
            "hotkey = Alt+Q\nignore_label_names = false\n"
        );
        assert_eq!(
            Config::with_ignore_label_names("# ignore_label_names = false\n", false),
            "# ignore_label_names = false\nignore_label_names = false\n"
        );
    }

    #[test]
    fn command_lines() {
        assert_eq!(
            command_line(
                r#""C:\Program Files\WinMerge\WinMergeU.exe" /r /u {left} {right}"#,
                &[("left", r"C:\a b"), ("right", r"D:\v")]
            ),
            [
                r"C:\Program Files\WinMerge\WinMergeU.exe",
                "/r",
                "/u",
                r"C:\a b",
                r"D:\v"
            ]
        );
        assert_eq!(command_line("code", &[("dir", r"D:\s")]), ["code", r"D:\s"]);
        assert_eq!(
            command_line(r#"github "--path={dir}""#, &[("dir", r"D:\s")]),
            ["github", r"--path=D:\s"]
        );
        assert_eq!(command_line(r#"x """#, &[]), ["x", ""]);
        assert!(command_line("  ", &[("dir", "d")]).is_empty());
    }
}
