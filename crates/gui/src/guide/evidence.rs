//! Step 2: what each kept file gave and what is missing, from
//! `sclbench evidence --json`, and the panels added with `sclbench hmi add`.

use crate::sys::text::plural;
use serde_json::Value;
use std::path::Path;

/// Conflicts between sources the card lists.
const CONFLICTS: usize = 20;

/// A kept file as its section lists it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Kept {
    pub name: String,
    /// What it gave, in one line.
    pub gave: String,
}

/// A kept panel.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Panel {
    pub kept: Kept,
    /// Its tags can be proposed as names and none is yet.
    pub can_propose: bool,
}

/// What is still unexplained, all programs together.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Missing {
    pub io_used: usize,
    pub io_described: usize,
    pub db_members: usize,
    pub db_members_bare: usize,
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Evidence {
    /// The offline projects names were taken from.
    pub names_from: Vec<Kept>,
    pub panels: Vec<Panel>,
    pub io_lists: Vec<Kept>,
    pub symbol_tables: Vec<Kept>,
    pub missing: Missing,
    /// `I 0.0: "Start" (io.csv:2), "Stop" (backup)`, the first of them.
    pub conflicts: Vec<String>,
    pub more_conflicts: usize,
}

/// What `sclbench evidence STORE --json` says, or why it says nothing.
pub fn read(cli: &Path, store: &Path) -> Result<Evidence, String> {
    let mut command = std::process::Command::new(cli);
    command.arg("evidence").arg(store).arg("--json");
    // no console window of its own for the moment it runs (as `docs::list`)
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(
        &mut command,
        crate::sys::process::CREATE_NO_WINDOW,
    );
    let out = command
        .output()
        .map_err(|e| format!("cannot start sclbench: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    serde_json::from_slice(&out.stdout)
        .ok()
        .as_ref()
        .and_then(parse)
        .ok_or_else(|| "sclbench evidence gave an answer this window cannot read".to_owned())
}

fn parse(reply: &Value) -> Option<Evidence> {
    let list = |key: &str| reply.get(key)?.as_array();
    let mut missing = Missing::default();
    for program in list("missing")? {
        missing.io_used += count(program, "io_used");
        missing.io_described += count(program, "io_described");
        missing.db_members += count(program, "db_members");
        missing.db_members_bare += count(program, "db_members_bare");
    }
    let conflicts = list("conflicts")?;
    Some(Evidence {
        names_from: list("names_from")?
            .iter()
            .map(|n| Kept {
                name: text(n, "name"),
                gave: names(n),
            })
            .collect(),
        panels: list("panels")?.iter().map(panel).collect(),
        io_lists: list("io_lists")?.iter().map(table).collect(),
        symbol_tables: list("symbol_tables")?.iter().map(table).collect(),
        missing,
        conflicts: conflicts.iter().take(CONFLICTS).map(conflict).collect(),
        more_conflicts: conflicts.len().saturating_sub(CONFLICTS),
    })
}

fn count(value: &Value, key: &str) -> usize {
    value.get(key).and_then(Value::as_u64).unwrap_or(0) as usize
}

fn text(value: &Value, key: &str) -> String {
    let text = value.get(key).and_then(Value::as_str);
    text.unwrap_or_default().to_owned()
}

/// `12 names proposed, 3 accepted`.
fn names(value: &Value) -> String {
    let given = value.get("names").unwrap_or(&Value::Null);
    match (count(given, "proposed"), count(given, "accepted")) {
        (0, 0) => "no names from it".to_owned(),
        (proposed, accepted) => {
            format!("{} proposed, {accepted} accepted", plural(proposed, "name"))
        }
    }
}

/// `, 2 conflicts` when there are any.
fn conflicts_of(value: &Value) -> String {
    match count(value, "conflicts") {
        0 => String::new(),
        n => format!(", {}", plural(n, "conflict")),
    }
}

fn panel(p: &Value) -> Panel {
    let name = text(p, "name");
    if let Some(problem) = p.get("problem").and_then(Value::as_str) {
        return Panel {
            kept: Kept {
                name,
                gave: format!("not read: {problem}"),
            },
            can_propose: false,
        };
    }
    let several = p.get("several_connections").and_then(Value::as_bool) == Some(true);
    let in_project = count(p, "in_project");
    let given = p.get("names").unwrap_or(&Value::Null);
    let note = match several {
        true => "; several PLC connections: its names are not compared",
        false => "",
    };
    Panel {
        kept: Kept {
            name,
            gave: format!(
                "{}, {}; {in_project} of {} in the project; {}{}{note}",
                plural(count(p, "tags"), "tag"),
                plural(count(p, "alarms"), "alarm"),
                match count(p, "addresses") {
                    1 => "1 address".to_owned(),
                    n => format!("{n} addresses"),
                },
                names(p),
                conflicts_of(p)
            ),
        },
        can_propose: !several
            && in_project > 0
            && count(given, "proposed") + count(given, "accepted") == 0,
    }
}

fn table(l: &Value) -> Kept {
    let note = l.get("note").and_then(Value::as_str);
    let gave = match l.get("format").and_then(Value::as_str) {
        None => note.unwrap_or("not read").to_owned(),
        Some(_) => {
            let blank = match count(l, "blank") {
                0 => String::new(),
                n => format!(", {n} not filled in"),
            };
            format!(
                "{}: {} used by the code, {} spare{blank}; {}{}{}",
                plural(count(l, "rows"), "row"),
                count(l, "used"),
                count(l, "spare"),
                names(l),
                conflicts_of(l),
                note.map(|n| format!("; {n}")).unwrap_or_default()
            )
        }
    };
    Kept {
        name: text(l, "name"),
        gave,
    }
}

fn conflict(c: &Value) -> String {
    let claims = c.get("claims").and_then(Value::as_array);
    let claims: Vec<String> = claims
        .into_iter()
        .flatten()
        .map(|c| format!("\"{}\" ({})", text(c, "name"), text(c, "from")))
        .collect();
    format!("{}: {}", text(c, "address"), claims.join(", "))
}

/// The name a panel is kept under: its file's, and for a `PDATA.FWX` its
/// folder's, as every compiled panel project is called so (s7daemon's
/// evidence page names them alike).
fn panel_name(file: &Path) -> Option<String> {
    let name = file.file_name()?.to_string_lossy();
    let chosen = match name.eq_ignore_ascii_case("PDATA.FWX") {
        true => file.parent()?.file_name()?,
        false => file.file_stem()?,
    };
    let chosen = chosen.to_string_lossy().trim().to_owned();
    (!chosen.is_empty()).then_some(chosen)
}

/// `sclbench hmi add STORE FILE --json [--name NAME]`.
pub fn add_args(store: &Path, file: &Path) -> Vec<String> {
    let mut args = vec![
        "hmi".to_owned(),
        "add".to_owned(),
        store.display().to_string(),
        file.display().to_string(),
        "--json".to_owned(),
    ];
    if let Some(name) = panel_name(file) {
        args.extend(["--name".to_owned(), name]);
    }
    args
}

/// `sclbench hmi propose STORE --panel NAME`.
pub fn propose_args(store: &Path, panel: &str) -> Vec<String> {
    vec![
        "hmi".to_owned(),
        "propose".to_owned(),
        store.display().to_string(),
        "--panel".to_owned(),
        panel.to_owned(),
    ]
}

/// A refused `hmi add` that found the name taken, without the command line's
/// options the card does not have.
pub fn name_taken(output: &str) -> Option<&'static str> {
    let taken = output.contains("the project holds ") && output.contains(" named ");
    taken.then_some(
        "A panel of this name is kept already and was not replaced. To keep both, rename the \
         file (for a PDATA.FWX its folder) and add it again.",
    )
}

/// The line of `hmi propose` that counts: `op1: 190 tags: 1 proposed, 189
/// skipped (not-meaningful 171)`, the count before each
/// reason and the reason in words. A warning about the
/// export may come after it.
pub fn proposed_line(output: &str) -> Option<String> {
    let counts = |l: &&str| !l.contains('\t') && l.contains(" tags: ") && l.contains(" skipped ");
    let line = output.lines().rev().find(counts)?;
    // the panel's own name keeps its hyphens
    let (name, rest) = line.split_once(" tags: ")?;
    let (counts, reasons) = rest.split_once(" (").unwrap_or((rest, ""));
    let reasons: Vec<String> = reasons
        .trim_end_matches(')')
        .split(", ")
        .filter_map(|r| r.rsplit_once(' '))
        .map(|(code, n)| format!("{n} {}", skipped_as(code)))
        .collect();
    let reasons = match reasons.is_empty() {
        true => String::new(),
        false => format!(": {}", reasons.join(", ")),
    };
    Some(format!("{name} tags: {counts}{reasons}"))
}

/// Why `hmi propose` skipped a tag, in words; a code not known here as it is.
fn skipped_as(code: &str) -> String {
    match code {
        "not-meaningful" => "named by an address only",
        "internal" => "without a PLC address",
        "conflict" => "in conflict with another tag or name",
        "already-named" => "named already",
        "member-in-wider-tag" => "wider than one DB member",
        "invalid-name" => "whose name STEP 7 does not take",
        _ => return code.replace('-', " "),
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn reply() -> Value {
        json!({
            "projects": [], "documents": [],
            "names_from": [{"name": "Plant", "names": {"proposed": 1, "accepted": 2}}],
            "panels": [
                {"name": "op1", "tags": 3, "alarms": 1, "addresses": 4, "in_project": 2,
                 "several_connections": false, "conflicts": 0,
                 "names": {"proposed": 0, "accepted": 0}},
                {"name": "op2", "tags": 3, "alarms": 0, "addresses": 1, "in_project": 1,
                 "several_connections": true, "conflicts": 0,
                 "names": {"proposed": 0, "accepted": 0}},
                {"name": "op3", "problem": "cut short"}
            ],
            "io_lists": [
                {"name": "io.csv", "format": "template", "rows": 5, "used": 4, "spare": 1,
                 "blank": 2, "conflicts": 1, "names": {"proposed": 3, "accepted": 1}},
                {"name": "old.csv", "note": "earlier format, not read"}
            ],
            "symbol_tables": [],
            "missing": [
                {"io_used": 10, "io_described": 4, "db_members": 7, "db_members_bare": 5},
                {"io_used": 1, "io_described": 1, "db_members": 2, "db_members_bare": 0}
            ],
            "conflicts": [{"program": "00000001", "address": "I 0.0", "claims": [
                {"source": "io-list", "from": "io.csv:2", "name": "Start"},
                {"source": "project", "from": "symbol table", "name": "Stop"}
            ]}]
        })
    }

    #[test]
    fn each_file_says_what_it_gave() {
        let e = parse(&reply()).unwrap();
        assert_eq!(e.names_from[0].gave, "1 name proposed, 2 accepted");
        assert_eq!(
            e.panels[0].kept.gave,
            "3 tags, 1 alarm; 2 of 4 addresses in the project; no names from it"
        );
        let can: Vec<bool> = e.panels.iter().map(|p| p.can_propose).collect();
        assert_eq!(can, [true, false, false]);
        assert_eq!(e.panels[2].kept.gave, "not read: cut short");
        assert_eq!(
            e.io_lists[0].gave,
            "5 rows: 4 used by the code, 1 spare, 2 not filled in; 3 names proposed, \
             1 accepted, 1 conflict"
        );
        assert_eq!(e.io_lists[1].gave, "earlier format, not read");
        assert_eq!(
            e.missing,
            Missing {
                io_used: 11,
                io_described: 5,
                db_members: 9,
                db_members_bare: 5
            }
        );
        assert_eq!(
            e.conflicts,
            ["I 0.0: \"Start\" (io.csv:2), \"Stop\" (symbol table)"]
        );
    }

    #[test]
    fn the_first_conflicts_are_listed_and_the_rest_counted() {
        let mut reply = reply();
        let one = reply["conflicts"][0].clone();
        reply["conflicts"] = Value::Array(vec![one; CONFLICTS + 3]);
        let e = parse(&reply).unwrap();
        assert_eq!((e.conflicts.len(), e.more_conflicts), (CONFLICTS, 3));
        assert_eq!(parse(&json!({"panels": []})), None);
    }

    #[test]
    fn a_panel_is_named_by_its_file_or_folder() {
        let cases = [
            ("/b/line1.psb", Some("line1")),
            ("/b/Panel A/pdata.fwx", Some("Panel A")),
            ("/PDATA.FWX", None),
        ];
        for (file, want) in cases {
            assert_eq!(panel_name(Path::new(file)).as_deref(), want, "{file}");
        }
        let args = add_args(Path::new("/p.sclb"), Path::new("/b/line1.psb"));
        assert_eq!(args[4..], ["--json", "--name", "line1"]);
    }

    #[test]
    fn a_name_taken_is_told_in_plain_words() {
        let refused = "the project holds an HMI panel named op1; `--replace` keeps this file";
        assert!(name_taken(refused).is_some());
        assert_eq!(name_taken("op1.psb: not a panel project"), None);
    }

    #[test]
    fn the_counts_of_a_proposal_are_found_before_a_warning() {
        let output = "skipped\tnot-meaningful\ttag \"A tags: 1\" skipped (x)\n\
                      op-1: 9 tags: 1 proposed, 8 skipped (not-meaningful 8)\n\
                      warning: export /w not refreshed\n";
        assert_eq!(
            proposed_line(output).unwrap(),
            "op-1: 9 tags: 1 proposed, 8 skipped: 8 named by an address only"
        );
        assert_eq!(proposed_line("warning: x"), None);
    }
}
