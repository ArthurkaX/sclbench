//! Which project a window of SIMATIC Manager (`s7tgtopx.exe`) shows, read from its title, and which
//! blocks the STEP 7 editors have open, read from theirs.
//!
//! The format is the one seen on the VM (`com-probe-1210.md`, `raw/daemon-detect.txt`,
//! `raw/q2-*.txt`): an MDI child per open project titled `<name> -- <folder>`, the main window
//! `SIMATIC Manager` or `SIMATIC Manager - <active project's name>`. Two projects may carry one name
//! (both copies were "plant"): a project is told by its folder. The parser sits behind
//! [`TitleParser`], so another one can take its place without touching the window code.

/// A project as a window title names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRef {
    /// The name the title shows (STEP 7's project name, which may differ from the folder's).
    pub name: String,
    /// The project folder (where the `.s7p` lies), when the title carries it.
    pub path: Option<String>,
    /// The window is an online view.
    pub online: bool,
}

impl ProjectRef {
    /// What makes two windows the same project: the folder when known, else the name.
    pub fn key(&self) -> String {
        match &self.path {
            Some(p) => p.trim_end_matches('\\').to_lowercase(),
            None => format!("name:{}", self.name.to_lowercase()),
        }
    }

    /// A project given by its folder (or its `.s7p`), as the command line names it.
    pub fn from_path(path: &str) -> ProjectRef {
        let mut path = path.trim().trim_end_matches(['\\', '/']).to_string();
        if path.to_ascii_lowercase().ends_with(".s7p")
            && let Some(cut) = path.rfind(['\\', '/'])
        {
            path.truncate(cut);
        }
        ProjectRef {
            name: last_component(&path).to_string(),
            path: Some(path),
            online: false,
        }
    }
}

pub trait TitleParser {
    /// The project a title names, or `None` for a window that is not a project's.
    fn parse(&self, title: &str) -> Option<ProjectRef>;
}

/// The format seen on the VM: `<name> -- <folder>`. Also taken, as the clean-room description of the
/// Manager (`spec/Q48-manager-ui.md` §2) has them but the VM did not show them: a window index
/// `<name>: 2 -- <folder>`, a mode after the folder (`ONLINE`, `offline`), and the main window's
/// `SIMATIC Manager - [<child title>]` while a child is maximized.
#[derive(Debug, Default, Clone, Copy)]
pub struct Step7;

const MANAGER: &str = "SIMATIC Manager";
const SEPARATOR: &str = " -- ";

impl TitleParser for Step7 {
    fn parse(&self, title: &str) -> Option<ProjectRef> {
        let mut text = title.trim();
        if let Some(rest) = strip_prefix_ci(text, MANAGER) {
            // the main window: a project only when a maximized child's title is in brackets
            let rest = rest.trim_start().strip_prefix('-')?.trim();
            text = rest.strip_prefix('[')?.strip_suffix(']')?.trim();
        }
        // the first " -- " a folder follows (a name may hold " -- ", a folder hardly)
        let at = text
            .match_indices(SEPARATOR)
            .map(|(i, _)| i)
            .find(|&i| is_path_start(&text[i + SEPARATOR.len()..]))?;
        let mut name = text[..at].trim();
        let mut path = text[at + SEPARATOR.len()..].trim();
        let mut online = false;
        if let Some(p) = path.strip_suffix(" ONLINE") {
            (path, online) = (p.trim_end(), true);
        } else if let Some(p) = path.strip_suffix(" offline") {
            path = p.trim_end();
        }
        // a second window of the project: "<name>: 2"
        if let Some((n, index)) = name.rsplit_once(": ")
            && !index.is_empty()
            && index.bytes().all(|b| b.is_ascii_digit())
        {
            name = n.trim_end();
        }
        let path = path.trim_end_matches('\\');
        if name.is_empty() || path.len() < 3 {
            return None;
        }
        Some(ProjectRef {
            name: name.to_string(),
            path: Some(path.to_string()),
            online,
        })
    }
}

/// The active project's name the main window's title gives (`SIMATIC Manager - plant`).
pub fn active_name(main_title: &str) -> Option<&str> {
    let rest = strip_prefix_ci(main_title.trim(), MANAGER)?
        .trim_start()
        .strip_prefix('-')?
        .trim();
    (!rest.is_empty() && !rest.starts_with('[')).then_some(rest)
}

fn strip_prefix_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    text.get(..prefix.len())
        .filter(|h| h.eq_ignore_ascii_case(prefix))
        .map(|_| &text[prefix.len()..])
}

/// `X:\…` or `\\server\…`.
fn is_path_start(text: &str) -> bool {
    let b = text.as_bytes();
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\';
    let unc = b.len() >= 3 && b[0] == b'\\' && b[1] == b'\\' && b[2] != b'\\';
    drive || unc
}

pub fn last_component(path: &str) -> &str {
    path.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
}

/// The folder part of a path (text, Windows or POSIX); `None` without a separator.
pub(crate) fn parent(path: &str) -> Option<&str> {
    let path = path.trim_end_matches(['\\', '/']);
    let cut = path.rfind(['\\', '/'])?;
    let p = &path[..cut];
    // "C:" alone is the drive's current folder, not its root
    Some(if p.len() == 2 && p.ends_with(':') {
        &path[..=cut]
    } else {
        p
    })
}

/// `dir` joined with `name`, with the separator `dir` uses (backslash for Windows paths and
/// plain names, slash for POSIX paths).
pub(crate) fn join(dir: &str, name: &str) -> String {
    let sep = if dir.contains('\\') || !dir.contains('/') {
        '\\'
    } else {
        '/'
    };
    format!("{}{sep}{name}", dir.trim_end_matches(['\\', '/']))
}

/// The projects of a set of MDI titles, each once (by folder), in the order first seen.
pub fn projects<'a>(
    parser: &dyn TitleParser,
    titles: impl IntoIterator<Item = &'a str>,
) -> Vec<ProjectRef> {
    let mut out: Vec<ProjectRef> = Vec::new();
    for p in titles.into_iter().filter_map(|t| parser.parse(t)) {
        match out.iter_mut().find(|q| q.key() == p.key()) {
            Some(q) => q.online |= p.online,
            None => out.push(p),
        }
    }
    out
}

/// The block names (`FC999`, `DB5`) a title of a STEP 7 editor window carries: the frame
/// `LAD/STL/FBD  - FC999` seen on the VM, or a child `FC999 -- plant\SIMATIC 300\CPU314`. Every word
/// that reads as a block counts: a refusal too many is safe, a write into an open block is not
/// (it fails silently and opens an error window for the user).
pub fn editor_blocks(title: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in title.split(|c: char| !c.is_ascii_alphanumeric()) {
        if let Some(b) = crate::blocks::parse_any_block(word)
            && !out.contains(&b)
        {
            out.push(b);
        }
    }
    out
}

/// Whether a STEP 7 editor title (`s7sclapx`, `S7kafapx`) names the source `name`:
/// e.g. `S7-SCL - [batch001 -- plant\...]` or `batch001.scl -- ...`, without matching a project
/// folder segment like `plant\` in `FC5 -- plant\SIMATIC...`.
pub fn editor_has_source(title: &str, name: &str) -> bool {
    let needle = name.trim();
    if needle.is_empty() {
        return false;
    }
    let t_low = title.to_ascii_lowercase();
    let n_low = needle.to_ascii_lowercase();
    let bytes = t_low.as_bytes();
    let mut start = 0;
    while let Some(pos) = t_low[start..].find(&n_low) {
        let idx = start + pos;
        let end = idx + n_low.len();
        let before_ok = idx == 0 || !is_ident_char(bytes[idx - 1]);
        let after = bytes.get(end).copied();
        let after_ok = match after {
            None => true,
            Some(b'\\') => false, // project/station path component, e.g. `plant\SIMATIC...`
            Some(b'.') => {
                // allow `name.scl` / `name.awl`
                let tail = &t_low[end..];
                tail.starts_with(".scl") || tail.starts_with(".awl")
            }
            Some(c) => !is_ident_char(c),
        };
        if before_ok && after_ok {
            return true;
        }
        start = idx + 1;
    }
    false
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Extracts the source name from a STEP 7 editor window title (`s7sclapx` / `S7kafapx`),
/// e.g. `"SCL  - 90_03_obs"`, `"S7-SCL - [10_02_udt_devices -- plant\\...]"`, or
/// `"90_03_obs -- plant\\SIMATIC S7-300 (english)\\CPU314"`. Returns `None` for block titles
/// (`FC999`) or project windows (`plant -- C:\\...`).
pub fn editor_source(title: &str) -> Option<String> {
    editor_source_inner(title, false)
}

/// Same as [`editor_source`], also treating a block-like name as a source when `is_scl_exe` is true.
pub fn editor_source_in(title: &str, is_scl_exe: bool) -> Option<String> {
    editor_source_inner(title, is_scl_exe)
}

fn editor_source_inner(title: &str, is_scl_exe: bool) -> Option<String> {
    let mut t = title.trim();
    if t.is_empty() {
        return None;
    }
    let mut explicit_scl = false;
    for prefix in ["S7-SCL", "SCL"] {
        if let Some(after) = strip_prefix_ci(t, prefix) {
            let trimmed = after.trim_start();
            if trimmed.is_empty() {
                return None;
            }
            if let Some(rest) = trimmed.strip_prefix('-') {
                t = rest.trim();
                explicit_scl = true;
                break;
            }
        }
    }
    if !explicit_scl
        && let Some(after) = strip_prefix_ci(t, "LAD/STL/FBD")
        && let Some(rest) = after.trim_start().strip_prefix('-')
    {
        t = rest.trim();
    }
    if let Some(inner) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        t = inner.trim();
    }
    if let Some((left, right)) = t.split_once(SEPARATOR) {
        if is_path_start(right.trim()) {
            return None;
        }
        t = left.trim();
    } else if !explicit_scl && !is_scl_exe {
        return None;
    }
    for ext in [".scl", ".SCL", ".awl", ".AWL"] {
        if let Some(stem) = t.strip_suffix(ext) {
            t = stem.trim();
            break;
        }
    }
    if t.is_empty() {
        return None;
    }
    if !explicit_scl && !is_scl_exe && crate::blocks::parse_any_block(t).is_some() {
        return None;
    }
    Some(t.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(t: &str) -> Option<ProjectRef> {
        Step7.parse(t)
    }

    fn pr(name: &str, path: &str, online: bool) -> Option<ProjectRef> {
        Some(ProjectRef {
            name: name.into(),
            path: Some(path.into()),
            online,
        })
    }

    /// Titles seen on the VM: `raw/daemon-detect.txt`, `raw/q2-two-projects.txt`,
    /// `raw/q2-modal-dialog.txt`, `raw/q2-manager-noproject.txt`.
    #[test]
    fn real_titles() {
        assert_eq!(
            parse(r"plant -- C:\S7Proj\plantA"),
            pr("plant", r"C:\S7Proj\plantA", false)
        );
        assert_eq!(
            parse(r"plant -- C:\S7Proj\plantB"),
            pr("plant", r"C:\S7Proj\plantB", false)
        );
        assert_eq!(parse("SIMATIC Manager - plant"), None);
        assert_eq!(parse("SIMATIC Manager"), None);
        assert_eq!(parse("Open Project (256:172)"), None);
        assert_eq!(parse("DDE Server Window"), None);
        assert_eq!(parse("S7TSENVXNotifyWnd"), None);
        assert_eq!(active_name("SIMATIC Manager - plant"), Some("plant"));
        assert_eq!(active_name("SIMATIC Manager"), None);
    }

    /// Two projects named alike are two projects: they differ by folder only.
    #[test]
    fn real_two_projects_one_name() {
        let titles = [
            r"plant -- C:\S7Proj\plantB",
            r"plant -- C:\S7Proj\plantA",
            "SIMATIC Manager - plant",
        ];
        let got = projects(&Step7, titles);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].path.as_deref(), Some(r"C:\S7Proj\plantB"));
        assert_eq!(got[1].path.as_deref(), Some(r"C:\S7Proj\plantA"));
        assert_ne!(got[0].key(), got[1].key());
    }

    /// Forms from the clean-room description (Q48 §2), not seen on the VM.
    #[test]
    fn spec_forms() {
        assert_eq!(
            parse(r"plant: 2 -- C:\S7\plant"),
            pr("plant", r"C:\S7\plant", false)
        );
        assert_eq!(
            parse(r"plant -- C:\S7\plant ONLINE"),
            pr("plant", r"C:\S7\plant", true)
        );
        assert_eq!(
            parse(r"plant -- C:\S7\plant offline"),
            pr("plant", r"C:\S7\plant", false)
        );
        assert_eq!(
            parse(r"SIMATIC Manager - [plant -- C:\S7\plant]"),
            pr("plant", r"C:\S7\plant", false)
        );
        assert_eq!(
            active_name(r"SIMATIC Manager - [plant -- C:\S7\plant]"),
            None
        );
        assert_eq!(
            parse(r"line 3 -- \\srv\s7\line3\"),
            pr("line 3", r"\\srv\s7\line3", false)
        );
        // a name holding the separator: the folder decides where it is
        assert_eq!(parse(r"a -- b -- D:\p\ab"), pr("a -- b", r"D:\p\ab", false));
    }

    #[test]
    fn not_projects() {
        assert_eq!(parse("Accessible Nodes"), None);
        assert_eq!(parse("Accessible Nodes -- MPI = 2 (direct)"), None);
        assert_eq!(parse(r" -- C:\x"), None);
        assert_eq!(parse(r"FC999 -- plant\SIMATIC 300\CPU314"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn same_folder_merges_online() {
        let got = projects(&Step7, [r"p -- C:\S7\p", r"p -- c:\s7\P\ ONLINE"]);
        assert_eq!(
            got,
            vec![ProjectRef {
                name: "p".into(),
                path: Some(r"C:\S7\p".into()),
                online: true
            }]
        );
    }

    #[test]
    fn project_from_command_line() {
        assert_eq!(
            ProjectRef::from_path(r"C:\S7Proj\plantA\"),
            ProjectRef {
                name: "plantA".into(),
                path: Some(r"C:\S7Proj\plantA".into()),
                online: false
            }
        );
        assert_eq!(
            ProjectRef::from_path(r"C:\S7Proj\plantA\PLANT.S7P")
                .path
                .as_deref(),
            Some(r"C:\S7Proj\plantA")
        );
    }

    /// The editor's frame title seen on the VM (`raw/a5-editor-open-write-same.txt`) and the child
    /// form the probe report names.
    #[test]
    fn editor_titles() {
        assert_eq!(editor_blocks("LAD/STL/FBD  - FC999"), vec!["FC999"]);
        assert_eq!(
            editor_blocks(r"FC999 -- plant\SIMATIC 300\CPU314"),
            vec!["FC999"]
        );
        assert_eq!(
            editor_blocks(r"LAD/STL/FBD  - [db5 -- plant\SIMATIC 300(1)\CPU314]"),
            vec!["DB5"]
        );
        assert_eq!(editor_blocks("PLC register contents"), Vec::<String>::new());
        assert_eq!(editor_blocks("Save As"), Vec::<String>::new());
        assert_eq!(
            editor_blocks("FB1 FB1 UDT7 SFC20 VAT_1"),
            vec!["FB1", "UDT7", "SFC20"]
        );
    }

    #[test]
    fn editor_source_titles() {
        assert!(editor_has_source(
            r"S7-SCL - [10_02_udt_devices -- plant\SIMATIC 300\CPU314]",
            "10_02_udt_devices"
        ));
        assert!(editor_has_source(
            r"10_02_udt_devices.scl -- plant\SIMATIC 300\CPU314",
            "10_02_udt_devices"
        ));
        assert!(editor_has_source("S7-SCL - batch001", "batch001"));
        assert!(!editor_has_source("S7-SCL - batch001_extra", "batch001"));
        assert!(!editor_has_source(
            r"LAD/STL/FBD - FC5 -- plant\SIMATIC 300\CPU314",
            "plant"
        ));

        assert_eq!(
            editor_source("SCL  - 90_03_obs").as_deref(),
            Some("90_03_obs")
        );
        assert_eq!(
            editor_source(r"90_03_obs -- plant\SIMATIC S7-300 (english)\CPU314").as_deref(),
            Some("90_03_obs")
        );
        assert_eq!(
            editor_source(r"S7-SCL - [10_02_udt_devices -- plant\SIMATIC 300\CPU314]").as_deref(),
            Some("10_02_udt_devices")
        );
        assert_eq!(
            editor_source(r"10_02_udt_devices.scl -- plant\SIMATIC 300\CPU314").as_deref(),
            Some("10_02_udt_devices")
        );
        assert_eq!(
            editor_source("S7-SCL - batch001").as_deref(),
            Some("batch001")
        );
        assert_eq!(editor_source("SCL"), None);
        assert_eq!(editor_source("LAD/STL/FBD  - FC999"), None);
        assert_eq!(editor_source(r"FC999 -- plant\SIMATIC 300\CPU314"), None);
        assert_eq!(
            editor_source(r"LAD/STL/FBD  - [db5 -- plant\SIMATIC 300(1)\CPU314]"),
            None
        );
        assert_eq!(editor_source(r"plant -- C:\S7Proj\plantA"), None);
        assert_eq!(
            editor_source_in(r"FC5 -- plant\SIMATIC 300\CPU314", true).as_deref(),
            Some("FC5")
        );
    }

    /// The parser is swappable: another one plugs into `projects` as well.
    #[test]
    fn another_parser_plugs_in() {
        struct Bare;
        impl TitleParser for Bare {
            fn parse(&self, t: &str) -> Option<ProjectRef> {
                is_path_start(t).then(|| ProjectRef::from_path(t))
            }
        }
        let got = projects(&Bare, [r"C:\a\b", "no path"]);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].name, "b");
    }
}
