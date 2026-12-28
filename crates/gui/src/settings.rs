//! What the user sets once and keeps: the theme and the indent of the SCL
//! shown. Kept in `$XDG_CONFIG_HOME/sclbench/gui.conf` (or
//! `~/.config/sclbench/gui.conf`; `%APPDATA%\sclbench\gui.conf` on Windows) as `key = value` lines, so a new setting
//! is one more line and an old file still reads.

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, Window};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeChoice {
    /// Light or dark as the desktop is when the window opens.
    System,
    Light,
    Dark,
}

/// How the declarations of a block are shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeclView {
    /// Name, type, initial value, comment, as the SIMATIC editor shows them.
    Table,
    Text,
}

/// Which text of the selected block is shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pane {
    Scl,
    Stl,
    /// The lifted SCL beside the STL it came from.
    Both,
}

/// The indent steps the SCL can be shown with.
pub const INDENTS: [usize; 2] = [2, 4];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub theme: ThemeChoice,
    /// The block text pane last chosen (STL, SCL or SCL + STL).
    pub pane: Pane,
    /// Spaces per level in the SCL shown; the lifter writes 2.
    pub indent: usize,
    pub declarations: DeclView,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: ThemeChoice::System,
            pane: Pane::Scl,
            indent: 2,
            declarations: DeclView::Table,
        }
    }
}

impl Settings {
    /// The saved settings; defaults for a missing file and for lines this
    /// version does not know.
    pub fn load() -> Self {
        path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map(|text| Settings::parse(&text))
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        rewrite(|old| {
            // what is remembered per store, and the recent stores, stay: they
            // are not settings of the window
            let kept = old
                .lines()
                .filter(|l| l.starts_with(REMEMBERED) || is_recent(l));
            let mut text = self.to_text();
            for line in kept {
                text.push_str(line);
                text.push('\n');
            }
            text
        })
    }

    fn parse(text: &str) -> Self {
        let mut settings = Settings::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match (key.trim(), value.trim()) {
                ("theme", "system") => settings.theme = ThemeChoice::System,
                ("theme", "light") => settings.theme = ThemeChoice::Light,
                ("theme", "dark") => settings.theme = ThemeChoice::Dark,
                ("declarations", "table") => settings.declarations = DeclView::Table,
                ("declarations", "text") => settings.declarations = DeclView::Text,
                ("pane", "scl") => settings.pane = Pane::Scl,
                ("pane", "stl") => settings.pane = Pane::Stl,
                ("pane", "both") => settings.pane = Pane::Both,
                ("indent", n) => {
                    if let Some(n) = n.parse().ok().filter(|n| INDENTS.contains(n)) {
                        settings.indent = n;
                    }
                }
                _ => {}
            }
        }
        settings
    }

    fn to_text(self) -> String {
        let theme = match self.theme {
            ThemeChoice::System => "system",
            ThemeChoice::Light => "light",
            ThemeChoice::Dark => "dark",
        };
        let declarations = match self.declarations {
            DeclView::Table => "table",
            DeclView::Text => "text",
        };
        let pane = match self.pane {
            Pane::Scl => "scl",
            Pane::Stl => "stl",
            Pane::Both => "both",
        };
        format!(
            "theme = {theme}\npane = {pane}\nindent = {}\ndeclarations = {declarations}\n",
            self.indent
        )
    }
}

/// Lines of `gui.conf` that belong to one store: `chain-KEY = STORE<TAB>VALUE`.
const REMEMBERED: &str = "chain-";

/// What was remembered for `store` under `key` (`guest`, `template`, `iface`).
pub fn remembered(store: &std::path::Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(path()?).ok()?;
    remembered_in(&text, store, key)
}

fn remembered_in(text: &str, store: &std::path::Path, key: &str) -> Option<String> {
    let want = format!("{REMEMBERED}{key}");
    let store = store.to_string_lossy();
    // the last line wins
    text.lines().rev().find_map(|line| {
        let (k, rest) = line.split_once('=')?;
        let (s, value) = rest.trim_start().split_once('\t')?;
        (k.trim() == want && s == store).then(|| value.trim_end().to_owned())
    })
}

/// Remembers `value` for `store` under `key`; an empty value forgets it.
pub fn remember(store: &std::path::Path, key: &str, value: &str) -> std::io::Result<()> {
    rewrite(|old| with_remembered(old, store, key, value))
}

fn with_remembered(text: &str, store: &std::path::Path, key: &str, value: &str) -> String {
    let (name, store) = (format!("{REMEMBERED}{key}"), store.to_string_lossy());
    let mut out: String = text
        .lines()
        .filter(|line| {
            let own = line.split_once('=').is_some_and(|(k, rest)| {
                k.trim() == name
                    && rest
                        .trim_start()
                        .split_once('\t')
                        .is_some_and(|(s, _)| s == store)
            });
            !own
        })
        .map(|line| format!("{line}\n"))
        .collect();
    if !value.is_empty() {
        out.push_str(&format!("{name} = {store}\t{value}\n"));
    }
    out
}

/// Stores opened lately, newest first, at most this many.
const RECENT_MAX: usize = 8;

fn is_recent(line: &str) -> bool {
    line.split_once('=')
        .is_some_and(|(k, _)| k.trim() == "recent")
}

/// The stores opened lately (`recent = PATH` lines), newest first.
pub fn recent() -> Vec<PathBuf> {
    path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| recent_in(&text))
        .unwrap_or_default()
}

/// The recent stores of a settings text. An older build wrote some in the
/// verbatim form (`\\?\C:\...`): read back plain, as the window shows
/// paths everywhere else.
fn recent_in(text: &str) -> Vec<PathBuf> {
    let mut list: Vec<PathBuf> = Vec::new();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let v = v.trim();
        if k.trim() != "recent" || v.is_empty() {
            continue;
        }
        let plain = v
            .strip_prefix(r"\\?\")
            .filter(|rest| !rest.starts_with(r"UNC\"))
            .unwrap_or(v);
        let store = PathBuf::from(plain);
        if !list.contains(&store) {
            list.push(store);
        }
    }
    list
}

/// Puts `store` first among the recent stores.
pub fn add_recent(store: &std::path::Path) -> std::io::Result<()> {
    edit_recent(|list| {
        list.retain(|p| p != store);
        list.insert(0, store.to_path_buf());
    })
}

/// Takes `store` off the recent stores (it is gone or does not open).
pub fn forget_recent(store: &std::path::Path) -> std::io::Result<()> {
    edit_recent(|list| list.retain(|p| p != store))
}

fn edit_recent(change: impl FnOnce(&mut Vec<PathBuf>)) -> std::io::Result<()> {
    rewrite(|old| with_recent(old, change))
}

/// Writes `gui.conf` as `change` makes it from its text now (empty when there
/// is none yet); nothing without a config folder.
fn rewrite(change: impl FnOnce(&str) -> String) -> std::io::Result<()> {
    let Some(path) = path() else {
        return Ok(());
    };
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, change(&old))
}

fn with_recent(text: &str, change: impl FnOnce(&mut Vec<PathBuf>)) -> String {
    let mut list = recent_in(text);
    change(&mut list);
    list.truncate(RECENT_MAX);
    let mut out: String = text
        .lines()
        .filter(|line| !is_recent(line))
        .map(|line| format!("{line}\n"))
        .collect();
    for store in list {
        out.push_str(&format!("recent = {}\n", store.display()));
    }
    out
}

fn path() -> Option<PathBuf> {
    #[cfg(windows)]
    return Some(crate::platform::config_dir()?.join("gui.conf"));
    #[cfg(not(windows))]
    {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        Some(config.join("sclbench").join("gui.conf"))
    }
}

/// The lifter's SCL with `width` spaces per level instead of its 2: each
/// line's leading spaces scale, the rest of the line stays.
pub fn reindent(text: &str, width: usize) -> String {
    if width == 2 {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len() + text.len() / 4);
    for line in text.split_inclusive('\n') {
        let body = line.trim_start_matches(' ');
        let lead = line.len() - body.len();
        out.extend(std::iter::repeat_n(' ', lead / 2 * width + lead % 2));
        out.push_str(body);
    }
    out
}

/// Applies the theme the user chose to the window.
pub fn apply_theme(choice: ThemeChoice, window: &mut Window, cx: &mut App) {
    match choice {
        ThemeChoice::System => Theme::sync_system_appearance(Some(window), cx),
        ThemeChoice::Light => Theme::change(ThemeMode::Light, Some(window), cx),
        ThemeChoice::Dark => Theme::change(ThemeMode::Dark, Some(window), cx),
    }
}

/// CLI output in plain words: the `--sheet-cols` flag the command prints is not shown as a
/// flag; the columns it names stay visible. Line endings are kept.
pub(crate) fn plain_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let newline = line.ends_with('\n');
        let raw = line.trim_end_matches('\n');
        out.push_str(&plain_line(raw));
        if newline {
            out.push('\n');
        }
    }
    out
}

fn plain_line(raw: &str) -> String {
    match raw.find("; --sheet-cols ") {
        Some(at) => match raw[at..].find(" gives them)") {
            Some(end) => {
                let cols = &raw[at + "; --sheet-cols ".len()..at + end];
                format!(
                    "{}; columns read from the cells: {}){}",
                    &raw[..at],
                    cols,
                    &raw[at + end + " gives them)".len()..]
                )
            }
            None => raw.replace("--sheet-cols ", "columns "),
        },
        None => plain_columns(raw),
    }
}

fn plain_columns(raw: &str) -> String {
    raw.replace("the columns with --sheet-cols ", "the columns with ")
        .replace("try --sheet-cols ", "try ")
        .replace("--sheet-cols ", "")
        .replace("--sheet-cols", "columns")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_stores_newest_first_without_doubles_and_bounded() {
        let text =
            "theme = dark\nrecent = /a.sclb\nchain-guest = /a.sclb\tC:\\X\nrecent = /b.sclb\n";
        assert_eq!(
            recent_in(text),
            [PathBuf::from("/a.sclb"), PathBuf::from("/b.sclb")]
        );
        let out = with_recent(text, |l| {
            l.retain(|p| p != std::path::Path::new("/b.sclb"));
            l.insert(0, PathBuf::from("/b.sclb"));
        });
        assert_eq!(
            out,
            "theme = dark\nchain-guest = /a.sclb\tC:\\X\nrecent = /b.sclb\nrecent = /a.sclb\n"
        );
        let mut many = String::new();
        for i in 0..12 {
            many.push_str(&format!("recent = /{i}.sclb\n"));
        }
        let out = with_recent(&many, |_| {});
        assert_eq!(recent_in(&out).len(), RECENT_MAX);
        assert_eq!(recent_in(&out)[0], PathBuf::from("/0.sclb"));
        // a setting does not read a recent line as its own
        assert_eq!(Settings::parse("recent = /x.sclb\n"), Settings::default());
        // an older build's verbatim path reads plain, once
        let text = "recent = \\\\?\\C:\\w\\p.sclb\nrecent = C:\\w\\p.sclb\nrecent = \\\\?\\UNC\\s\\p.sclb\n";
        assert_eq!(
            recent_in(text),
            [
                PathBuf::from("C:\\w\\p.sclb"),
                PathBuf::from("\\\\?\\UNC\\s\\p.sclb")
            ]
        );
    }

    #[test]
    fn settings_read_back_and_skip_what_they_do_not_know() {
        let cases = [
            ("", Settings::default()),
            (
                "theme = dark\npane = both\nindent = 4\ndeclarations = text\n",
                Settings {
                    theme: ThemeChoice::Dark,
                    pane: Pane::Both,
                    indent: 4,
                    declarations: DeclView::Text,
                },
            ),
            // an unknown key, an indent not offered, a line without `=`
            (
                "font = 12\nindent = 3\ntheme\ntheme=light\npane = side",
                Settings {
                    theme: ThemeChoice::Light,
                    pane: Pane::Scl,
                    indent: 2,
                    declarations: DeclView::Table,
                },
            ),
        ];
        for (text, settings) in cases {
            assert_eq!(Settings::parse(text), settings, "{text:?}");
            assert_eq!(Settings::parse(&settings.to_text()), settings);
        }
    }

    #[test]
    fn what_is_remembered_per_store_is_no_setting_and_stays() {
        let store = std::path::Path::new("/p/a.sclb");
        let other = std::path::Path::new("/p/b.sclb");
        let mut text = Settings::default().to_text();
        text = with_remembered(&text, store, "guest", "C:\\orig");
        text = with_remembered(&text, other, "guest", "C:\\other");
        text = with_remembered(&text, store, "guest", "C:\\again");
        assert_eq!(
            remembered_in(&text, store, "guest").as_deref(),
            Some("C:\\again")
        );
        assert_eq!(
            remembered_in(&text, other, "guest").as_deref(),
            Some("C:\\other")
        );
        assert_eq!(remembered_in(&text, store, "iface"), None);
        assert_eq!(Settings::parse(&text), Settings::default());
        text = with_remembered(&text, store, "guest", "");
        assert_eq!(remembered_in(&text, store, "guest"), None);
        assert_eq!(
            remembered_in(&text, other, "guest").as_deref(),
            Some("C:\\other")
        );
    }

    #[test]
    fn reindent_scales_leading_spaces_only() {
        let cases = [
            (
                "IF a THEN\n  b := 1;\nEND_IF;\n",
                2,
                "IF a THEN\n  b := 1;\nEND_IF;\n",
            ),
            (
                "IF a THEN\n  IF b THEN\n    c := 'x  y';\n  END_IF;\nEND_IF;",
                4,
                "IF a THEN\n    IF b THEN\n        c := 'x  y';\n    END_IF;\nEND_IF;",
            ),
            ("   odd\r\n", 4, "     odd\r\n"),
        ];
        for (text, width, expected) in cases {
            assert_eq!(reindent(text, width), expected);
        }
    }
}
