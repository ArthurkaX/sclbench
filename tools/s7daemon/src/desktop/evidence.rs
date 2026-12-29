//! Project evidence page model: the HMI panel backups, IO lists and documents kept in the
//! project's `.sclb`, an offline project whose names are proposed, the names and paths the
//! page shows, the notice, the confirmation and the line an agent restoring the plant starts
//! from. The operations run in `ops::evidence`.

use crate::desktop::title::{join, last_component, parent};
use std::path::Path;

/// The extensions the file dialog offers (`A Add HMI panel…`).
pub const FILTER: &str = "*.psb;*.fwx;*.hmi";

/// The sentence the page says once after an add: the whole panel file or `.hmi`
/// project database is kept in the `.sclb`.
pub const PAGE_NOTICE: &str = "The whole panel file or .hmi project database is kept in the .sclb, its user administration included; it may hold passwords, so share the .sclb accordingly.";

/// A panel as `sclbench hmi list --json` reports it: what the page lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub name: String,
    pub device: String,
    /// The date part of `imported_at` (`YYYY-MM-DD`).
    pub date: String,
}

impl Kept {
    pub fn text(&self) -> String {
        format!("{} · {} · {}", self.name, self.device, self.date)
    }
}

/// An IO list kept as an original of the project, as `status --json` reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IoKept {
    pub name: String,
    pub bytes: usize,
    /// The date part of `at` (`YYYY-MM-DD`).
    pub date: String,
}

impl IoKept {
    pub fn text(&self) -> String {
        format!("{} · {} bytes · {}", self.name, self.bytes, self.date)
    }
}

/// A project document kept as an original, as `status --json` reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocKept {
    pub name: String,
    pub bytes: usize,
    pub encoding: String,
    pub lines: usize,
}

impl DocKept {
    pub fn text(&self) -> String {
        format!(
            "{} · {} · {} lines · {} bytes",
            self.name, self.encoding, self.lines, self.bytes
        )
    }
}

/// Everything the evidence page lists for the linked `.sclb`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EvidenceLists {
    pub panels: Vec<Kept>,
    pub io_lists: Vec<IoKept>,
    pub documents: Vec<DocKept>,
}

/// One file's outcome in an add, one line on the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddLine {
    Kept {
        replaced: bool,
        name: String,
        format: String,
        device: String,
        tags: usize,
        connections: usize,
    },
    Refused {
        name: String,
        reason: String,
    },
}

impl AddLine {
    /// The line on the page: name, device, tags, connections; or the reason.
    pub fn text(&self) -> String {
        match self {
            AddLine::Kept {
                replaced,
                name,
                format,
                device,
                tags,
                connections,
            } => {
                let what = if *replaced { "replaced" } else { "" };
                let prefix = if what.is_empty() {
                    String::new()
                } else {
                    format!("{what} ")
                };
                if format == "hmi-project" {
                    format!(
                        "{prefix}{name} · {device} · {tags} tag{}",
                        if *tags == 1 { "" } else { "s" },
                    )
                } else {
                    format!(
                        "{prefix}{name} · {device} · {tags} tag{} · {connections} connection{}",
                        if *tags == 1 { "" } else { "s" },
                        if *connections == 1 { "" } else { "s" },
                    )
                }
            }
            AddLine::Refused { name, reason } => format!("{name}: {reason}"),
        }
    }
}

/// What an add of several files made of the page: one line per file, whether anything was
/// kept (the notice then shows once), the export's failure if any, and the panels read again.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AddOutcome {
    pub lines: Vec<AddLine>,
    pub added: bool,
    pub export_error: Option<String>,
    pub panels: Option<Vec<Kept>>,
    pub list_error: Option<String>,
}

/// One result line of an evidence operation other than a panel add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultLine {
    pub text: String,
    pub warn: bool,
}

impl ResultLine {
    pub fn info(text: impl Into<String>) -> Self {
        ResultLine {
            text: text.into(),
            warn: false,
        }
    }
    pub fn warn(text: impl Into<String>) -> Self {
        ResultLine {
            text: text.into(),
            warn: true,
        }
    }
}

/// What an IO list, document or offline-project operation left: its result lines,
/// whether the `.sclb` changed (so the export was refreshed), and the lists read again.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExtraOutcome {
    pub lines: Vec<ResultLine>,
    pub changed: bool,
    pub export_error: Option<String>,
    pub lists: Option<EvidenceLists>,
    pub list_error: Option<String>,
}

/// The path `names-from` is given for an offline project picked in the dialog:
/// a `.sclb` as it is, a `.s7p` file as its project folder.
pub fn offline_spec(path: &Path) -> String {
    let text = path.to_string_lossy();
    let trimmed = text.trim();
    if trimmed.to_ascii_lowercase().ends_with(".s7p") {
        match trimmed.rfind(['\\', '/']) {
            Some(at) if at > 0 => trimmed[..at].to_string(),
            _ => trimmed.to_string(),
        }
    } else {
        trimmed.to_string()
    }
}

/// A panel's name from the backup's path: the file's stem; for a `PDATA.FWX` the folder's name.
pub fn panel_name(path: &Path) -> Option<String> {
    let text = path.to_string_lossy();
    let trimmed = text.trim().trim_end_matches(['\\', '/']);
    let (parent, file) = match trimmed.rfind(['\\', '/']) {
        Some(at) => (&trimmed[..at], &trimmed[at + 1..]),
        None => ("", trimmed),
    };
    let chosen = if file.eq_ignore_ascii_case("PDATA.FWX") {
        last_component(parent).trim()
    } else {
        match file.rsplit_once('.') {
            Some((stem, _)) if !stem.is_empty() => stem,
            _ => file,
        }
    };
    (!chosen.is_empty()).then(|| chosen.to_string())
}

/// The `.sclb` a new import of `project` makes: `<parent>\<project folder name>.sclb`.
pub fn new_sclb_path(project: &str) -> Option<String> {
    let project = project.trim().trim_end_matches(['\\', '/']);
    let dir = parent(project)?;
    let name = last_component(project);
    (!name.is_empty()).then(|| join(dir, &format!("{name}.sclb")))
}

/// The export folder beside the `.sclb` (`sclbench export`'s default).
pub fn export_dir(sclb: &str) -> String {
    match parent(sclb.trim()) {
        Some(dir) => join(dir, "export"),
        None => "export".into(),
    }
}

/// The `.sclb`'s file name, as the page's first line shows it.
pub fn sclb_name(sclb: &str) -> &str {
    last_component(sclb.trim().trim_end_matches(['\\', '/']))
}

/// The line for an agent: the `.sclb`, the export folder, the commands to start with, that
/// `.fwx` panels and `.hmi` project databases both give tag names, and that the names are
/// proposed, not accepted.
pub fn agent_line(sclb: &str) -> String {
    let dir = export_dir(sclb);
    format!(
        "sclbench project: {sclb}\n\
         export folder: {dir}\n\
         start with:\n\
         \x20 sclbench export \"{sclb}\" \"{dir}\"\n\
         \x20 sclbench context \"{sclb}\" BLOCK --only hmi\n\
         \x20 sclbench hmi propose \"{sclb}\" --dry-run\n\
         Kept .fwx panels and .hmi project databases both give tag names for proposals.\n\
         Names are proposed, not accepted."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn panel_name_from_path() {
        assert_eq!(
            panel_name(Path::new(r"D:\backup\line1.psb")).as_deref(),
            Some("line1")
        );
        assert_eq!(
            panel_name(Path::new(r"D:\backup\line2.FWX")).as_deref(),
            Some("line2")
        );
        assert_eq!(
            panel_name(Path::new(r"D:\panels\Panel A\PDATA.FWX")).as_deref(),
            Some("Panel A")
        );
        assert_eq!(
            panel_name(Path::new("/tmp/line3.psb")).as_deref(),
            Some("line3")
        );
        assert_eq!(panel_name(Path::new("plain.psb")).as_deref(), Some("plain"));
        assert_eq!(
            panel_name(Path::new(r"D:\S7\plant\HmiEs\PROJECT_1\PROJECT_1.hmi")).as_deref(),
            Some("PROJECT_1")
        );
        assert_eq!(panel_name(Path::new("")), None);
    }

    #[test]
    fn offline_project_paths_and_list_lines() {
        assert_eq!(
            offline_spec(Path::new(r"D:\S7\plant\Plant.s7p")),
            r"D:\S7\plant"
        );
        assert_eq!(
            offline_spec(Path::new(r"D:\S7\plant.sclb")),
            r"D:\S7\plant.sclb"
        );
        assert_eq!(offline_spec(Path::new("/tmp/plant")), "/tmp/plant");
        assert_eq!(
            Kept {
                name: "line1".into(),
                device: "PanelOne".into(),
                date: "2026-12-19".into(),
            }
            .text(),
            "line1 · PanelOne · 2026-12-19"
        );
        assert_eq!(
            IoKept {
                name: "io.csv".into(),
                bytes: 1234,
                date: "2026-12-19".into(),
            }
            .text(),
            "io.csv · 1234 bytes · 2026-12-19"
        );
        assert_eq!(
            DocKept {
                name: "manual.txt".into(),
                bytes: 90,
                encoding: "utf-8".into(),
                lines: 3,
            }
            .text(),
            "manual.txt · utf-8 · 3 lines · 90 bytes"
        );
    }

    #[test]
    fn paths_and_agent_line() {
        assert_eq!(
            new_sclb_path(r"D:\S7\plant").as_deref(),
            Some(r"D:\S7\plant.sclb")
        );
        assert_eq!(
            new_sclb_path(r"D:\S7\plant.s7p").as_deref(),
            Some(r"D:\S7\plant.s7p.sclb")
        );
        assert_eq!(new_sclb_path("plant"), None);
        let line = agent_line(r"D:\S7\My Plant\plant.sclb");
        assert!(
            line.contains(r#"sclbench export "D:\S7\My Plant\plant.sclb" "D:\S7\My Plant\export""#),
            "{line}"
        );
        assert!(
            line.contains(r#"sclbench context "D:\S7\My Plant\plant.sclb" BLOCK --only hmi"#),
            "{line}"
        );
        assert!(
            line.contains(r#"sclbench hmi propose "D:\S7\My Plant\plant.sclb" --dry-run"#),
            "{line}"
        );
        assert!(line.contains("Names are proposed, not accepted"), "{line}");
    }
}
