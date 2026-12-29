//! Step 2: the IO table to fill (`sclbench io template`) and the plant's
//! texts kept as documents (`sclbench docs add`), with what the guide shows
//! of their `--json` replies.

use serde_json::Value;
use std::path::{Path, PathBuf};

/// Where the IO table goes unless the user says: beside the project file,
/// `<stem>-io.xlsx`.
pub fn default_template(store: &Path) -> PathBuf {
    let stem = store
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "project".into());
    store.with_file_name(format!("{stem}-io.xlsx"))
}

/// How the IO table is written.
#[derive(Clone, Copy, Default)]
pub struct Table {
    /// Over a file that is there (`--force`).
    pub overwrite: bool,
    /// Only the addresses no kept list describes yet (`--missing`).
    pub missing: bool,
}

/// `sclbench io template STORE OUT [--folder ID] [--force] [--missing]`.
pub fn template_args(store: &Path, out: &Path, folder: Option<&str>, table: Table) -> Vec<String> {
    let mut args = vec![
        "io".to_owned(),
        "template".to_owned(),
        store.display().to_string(),
        out.display().to_string(),
    ];
    if let Some(folder) = folder {
        args.extend(["--folder".to_owned(), folder.to_owned()]);
    }
    if table.overwrite {
        args.push("--force".to_owned());
    }
    if table.missing {
        args.push("--missing".to_owned());
    }
    args
}

/// `sclbench docs STORE add FILE... --json [--replace]` for the paths typed
/// into the field (apart by `;`, `~/` read as home); `None` for none.
pub fn add_args(store: &Path, typed: &str, replace: bool) -> Option<Vec<String>> {
    let files = split_paths(typed);
    if files.is_empty() {
        return None;
    }
    let mut args = vec!["docs".to_owned(), store.display().to_string(), "add".into()];
    args.extend(files.iter().map(|f| f.display().to_string()));
    args.push("--json".into());
    if replace {
        args.push("--replace".into());
    }
    Some(args)
}

/// `sclbench docs STORE --json`.
fn list_args(store: &Path) -> Vec<String> {
    vec!["docs".into(), store.display().to_string(), "--json".into()]
}

/// The paths typed into the field: apart by `;`, `~/` read as home.
fn split_paths(text: &str) -> Vec<PathBuf> {
    text.split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(crate::platform::expand_home)
        .collect()
}

/// What happened to one file of an `add`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Kept,
    Replaced,
    /// Those bytes are kept already.
    Already,
    Refused,
}

impl Action {
    fn word(self) -> &'static str {
        match self {
            Action::Kept => "kept",
            Action::Replaced => "replaced",
            Action::Already => "already kept",
            Action::Refused => "refused",
        }
    }
}

/// One file of an `add` as the card shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Line {
    pub file: String,
    pub refused: bool,
    /// What was done, or why it was refused in plain words (the PDF and
    /// Word hint comes from the command).
    pub text: String,
}

/// The reply of `docs add --json`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Report {
    /// `1 kept, 2 refused`.
    pub summary: String,
    /// A line per file, in the order given.
    pub lines: Vec<Line>,
}

pub fn parse_add(output: &str) -> Option<Report> {
    let reply = json_line(output)?;
    let mut actions = Vec::new();
    let mut lines = Vec::new();
    for l in reply.get("lines")?.as_array()? {
        let text = |key: &str| l.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
        let action = match l.get("action")?.as_str()? {
            "kept" => Action::Kept,
            "replaced" => Action::Replaced,
            "already" => Action::Already,
            "refused" => Action::Refused,
            _ => return None,
        };
        actions.push(action);
        lines.push(Line {
            file: text("file"),
            refused: action == Action::Refused,
            text: match action {
                Action::Refused => text("detail"),
                a => a.word().to_owned(),
            },
        });
    }
    let parts: Vec<String> = [
        Action::Kept,
        Action::Replaced,
        Action::Already,
        Action::Refused,
    ]
    .iter()
    .filter_map(|a| {
        let n = actions.iter().filter(|x| *x == a).count();
        (n > 0).then(|| format!("{n} {}", a.word()))
    })
    .collect();
    Some(Report {
        summary: parts.join(", "),
        lines,
    })
}

/// A document the project keeps.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Document {
    pub name: String,
    /// `2.0 kB, 40 lines`.
    pub detail: String,
}

fn describe(bytes: usize, lines: usize) -> String {
    let size = match bytes {
        n if n >= 1_000_000 => format!("{:.1} MB", n as f64 / 1e6),
        n if n >= 1_000 => format!("{:.1} kB", n as f64 / 1e3),
        n => format!("{n} bytes"),
    };
    let lines = match lines {
        1 => "1 line".to_owned(),
        n => format!("{n} lines"),
    };
    format!("{size}, {lines}")
}

/// The documents the project keeps, by `docs --json`; `None` when the
/// command cannot run or says something else.
pub fn list(cli: &Path, store: &Path) -> Option<Vec<Document>> {
    let mut command = std::process::Command::new(cli);
    command.args(list_args(store));
    // `sclbench` is a console program: without this a window started from no
    // console gets one of its own for the moment it runs
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(
        &mut command,
        crate::sys::process::CREATE_NO_WINDOW,
    );
    let out = command.output().ok()?;
    parse_list(&String::from_utf8_lossy(&out.stdout))
}

/// The reply of `docs --json`.
fn parse_list(output: &str) -> Option<Vec<Document>> {
    let reply = json_line(output)?;
    reply
        .get("documents")?
        .as_array()?
        .iter()
        .map(|d| {
            Some(Document {
                name: d.get("name")?.as_str()?.to_owned(),
                detail: describe(
                    d.get("bytes")?.as_u64()? as usize,
                    d.get("lines")?.as_u64()? as usize,
                ),
            })
        })
        .collect()
}

/// The first line that is a JSON object: a warning may come before it, as
/// stderr is read with stdout.
fn json_line(output: &str) -> Option<Value> {
    output
        .lines()
        .filter(|l| l.trim_start().starts_with('{'))
        .find_map(|l| serde_json::from_str(l).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_template_goes_beside_the_project_file() {
        assert_eq!(
            default_template(Path::new("/w/plant.sclb")),
            Path::new("/w/plant-io.xlsx")
        );
        let a = template_args(
            Path::new("/p.sclb"),
            Path::new("/o.csv"),
            None,
            Table::default(),
        );
        assert_eq!(a, ["io", "template", "/p.sclb", "/o.csv"]);
        let a = template_args(
            Path::new("/p.sclb"),
            Path::new("/o.csv"),
            Some("2"),
            Table {
                overwrite: true,
                missing: true,
            },
        );
        assert_eq!(&a[4..], ["--folder", "2", "--force", "--missing"]);
    }

    #[test]
    fn the_docs_commands_ask_for_json() {
        assert_eq!(
            add_args(Path::new("/p.sclb"), "/a.txt; /b.txt", false).unwrap(),
            ["docs", "/p.sclb", "add", "/a.txt", "/b.txt", "--json"]
        );
        assert_eq!(
            add_args(Path::new("/p.sclb"), "/a.txt", true).unwrap(),
            ["docs", "/p.sclb", "add", "/a.txt", "--json", "--replace"]
        );
        assert_eq!(add_args(Path::new("/p.sclb"), " ; ", true), None);
        assert_eq!(
            list_args(Path::new("/p.sclb")),
            ["docs", "/p.sclb", "--json"]
        );
        assert_eq!(
            split_paths(" /a.txt ;/b b.txt;; "),
            [Path::new("/a.txt"), Path::new("/b b.txt")]
        );
    }

    #[test]
    fn an_add_reply_gives_a_line_per_file() {
        let output = "warning: something\n{\"added\":1,\"replaced\":0,\"already\":1,\"refused\":2,\"lines\":[\
            {\"file\":\"/m/a.txt\",\"name\":\"a.txt\",\"action\":\"kept\",\"detail\":\"\",\"bytes\":10,\"encoding\":\"UTF-8\",\"lines\":2},\
            {\"file\":\"/m/b.txt\",\"name\":\"b.txt\",\"action\":\"already\",\"detail\":\"\",\"bytes\":10,\"encoding\":\"UTF-8\",\"lines\":2},\
            {\"file\":\"/m/c.pdf\",\"name\":\"c.pdf\",\"action\":\"refused\",\"detail\":\"PDF: copy the text out of it\",\"bytes\":0,\"encoding\":\"\",\"lines\":0},\
            {\"file\":\"/m/d.txt\",\"name\":\"d.txt\",\"action\":\"refused\",\"detail\":\"no such file\",\"bytes\":0,\"encoding\":\"\",\"lines\":0}]}\n";
        let report = parse_add(output).unwrap();
        let got: Vec<_> = report
            .lines
            .iter()
            .map(|l| (l.file.as_str(), l.refused, l.text.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("/m/a.txt", false, "kept"),
                ("/m/b.txt", false, "already kept"),
                ("/m/c.pdf", true, "PDF: copy the text out of it"),
                ("/m/d.txt", true, "no such file")
            ]
        );
        assert_eq!(report.summary, "1 kept, 1 already kept, 2 refused");
        assert_eq!(parse_add("error: no such project"), None);
        assert_eq!(parse_add("{\"lines\":[{\"action\":\"odd\"}]}"), None);
    }

    #[test]
    fn a_listing_gives_name_size_and_lines() {
        let output = "{\"count\":2,\"documents\":[\
            {\"name\":\"manual.txt\",\"id\":3,\"bytes\":2048,\"encoding\":\"UTF-8\",\"lines\":40,\"imported_from\":\"/m\",\"imported_at\":\"t\"},\
            {\"name\":\"n.txt\",\"id\":4,\"bytes\":9,\"encoding\":\"UTF-8\",\"lines\":1,\"imported_from\":\"/m\",\"imported_at\":\"t\"}]}";
        let docs = parse_list(output).unwrap();
        assert_eq!(docs[0].detail, "2.0 kB, 40 lines");
        assert_eq!(docs[1].detail, "9 bytes, 1 line");
        assert_eq!(parse_list("{\"documents\":[],\"count\":0}"), Some(vec![]));
        assert_eq!(parse_list("no documents"), None);
    }
}
