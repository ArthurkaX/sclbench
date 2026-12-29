//! `sclbench evidence`: everything known of the plant besides the code, one
//! line per kept file with what it gave, then what is missing and where the
//! sources disagree. Read only; the Guide and s7daemon draw its JSON.

mod conflicts;
mod output;
mod panels;

use super::base_name_of_str;
use crate::{
    exit::Failure,
    io::given::{self, Given, Span},
    naming,
    project::{
        globals::{Symbol, program_symbols},
        name_counts::{Layer, Standing},
        names::{Names as Shown, SYMBOLS},
        view::{ProgramView, ProjectView},
    },
};
use conflicts::{Claim, Claims, Conflict};
use sclbench_db::{NameRow, NameSource, NameStatus, OriginalKind, Store};
use sclbench_s7p::BlockType;
use std::{collections::BTreeMap, path::Path};

/// One program with blocks, and its symbols under the names in force.
struct PlcProgram<'a> {
    view: &'a ProgramView,
    name: String,
    symbols: Vec<Symbol>,
    /// The addresses its code uses.
    used: Vec<Span>,
}

/// The names a file gave: waiting, and accepted.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize)]
struct Names {
    proposed: usize,
    accepted: usize,
}

impl Names {
    /// The rows of `source` whose why begins with `prefix`: the only place
    /// a proposal keeps its file.
    fn from(rows: &[NameRow], source: NameSource, prefix: &str) -> Self {
        let mut names = Names::default();
        for row in rows
            .iter()
            .filter(|r| r.source == source && r.why.starts_with(prefix))
        {
            match row.status {
                NameStatus::Proposed => names.proposed += 1,
                NameStatus::Accepted => names.accepted += 1,
                _ => {}
            }
        }
        names
    }
}

/// A STEP 7 project kept whole.
#[derive(serde::Serialize)]
struct Project {
    /// `step7-project` or `step7-offline`.
    kind: &'static str,
    name: String,
    files: usize,
    bytes: u64,
    imported_at: String,
}

/// The offline project `names-from` read, which need not be the kept one.
#[derive(serde::Serialize)]
struct NamesFrom {
    name: String,
    names: Names,
}

/// An IO list, or a symbol table exported by STEP 7.
#[derive(serde::Serialize)]
struct List {
    name: String,
    imported_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<String>,
    /// Why the counts are 0, or why its names are counted elsewhere.
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
    rows: usize,
    blank: usize,
    /// Rows at an address the code uses, and the others (spare channels).
    used: usize,
    spare: usize,
    names: Names,
    conflicts: usize,
}

#[derive(serde::Serialize)]
struct Document {
    name: String,
    bytes: usize,
    encoding: String,
    lines: usize,
    imported_at: String,
}

/// What of one program is still unexplained.
#[derive(serde::Serialize)]
struct Missing {
    program: String,
    name: String,
    /// The I/Q/PI/PQ addresses the code uses, and those a list describes.
    io_used: usize,
    io_described: usize,
    /// The global DBs' members, and those with neither a name (in force or
    /// waiting) nor a comment.
    db_members: usize,
    db_members_bare: usize,
}

#[derive(serde::Serialize)]
struct Evidence {
    projects: Vec<Project>,
    names_from: Vec<NamesFrom>,
    panels: Vec<panels::Panel>,
    io_lists: Vec<List>,
    symbol_tables: Vec<List>,
    documents: Vec<Document>,
    missing: Vec<Missing>,
    conflicts: Vec<Conflict>,
}

pub fn run(path: &Path, json: bool) -> Result<(), Failure> {
    if !crate::project::is_store(path) {
        return Err(Failure::input(format!(
            "{}: evidence takes a .sclb (`sclbench import` makes one)",
            path.display()
        )));
    }
    let evidence = collect(path)?;
    match json {
        true => outln!("{}", serde_json::json!(evidence)),
        false => output::print(path, &evidence),
    }
}

fn collect(path: &Path) -> Result<Evidence, Failure> {
    let store = naming::open(path)?;
    let rows = store.names(None).map_err(naming::failure)?;
    let project = crate::project::open(path)?;
    let view = ProjectView::open_proposed(path).map_err(Failure::input)?;
    let program_names = crate::project::s7_program_names(&project);
    let mut programs = Vec::new();
    for shown in &view.programs {
        if shown.entries().next().is_none() {
            continue;
        }
        let names = Shown::of_rows(&rows, shown.id(), &[NameStatus::Accepted]);
        let symbols = program_symbols(&project, shown.id(), &names)?;
        programs.push(PlcProgram {
            used: given::used_spans(&symbols),
            symbols,
            view: shown,
            name: program_names.get(shown.id()).cloned().unwrap_or_default(),
        });
    }
    let mut claims = Claims::default();
    let used: Vec<Span> = programs.iter().flat_map(|p| p.used.clone()).collect();
    let given = given::given(&store, &used)?;
    for program in &programs {
        claim_in_force(program, &rows, &mut claims);
        claim_lists(program, &given, &mut claims);
    }
    let mut panels = panels::panels(&store, &programs, &rows, &mut claims)?;
    let (conflicts, by_file) = claims.conflicts();
    for panel in &mut panels {
        let key = format!("panel {}", panel.name);
        panel.conflicts = by_file.get(&key).copied().unwrap_or_default();
    }
    let (symbol_tables, io_lists) = lists(given, &rows, &by_file);
    let missing = programs
        .iter()
        .map(|program| missing(&store, program, &rows))
        .collect::<Result<_, _>>()?;
    Ok(Evidence {
        projects: projects(&store)?,
        names_from: names_from(&rows),
        panels,
        io_lists,
        symbol_tables,
        documents: documents(&store)?,
        missing,
        conflicts,
    })
}

fn projects(store: &Store) -> Result<Vec<Project>, Failure> {
    let originals = store.originals().map_err(naming::failure)?;
    Ok(originals
        .into_iter()
        .filter(|o| {
            matches!(
                o.kind,
                OriginalKind::Step7Project | OriginalKind::Step7Offline
            )
        })
        .map(|o| Project {
            kind: o.kind.code(),
            name: base_name_of_str(&o.imported_from).to_owned(),
            files: o.files,
            bytes: o.bytes,
            imported_at: o.imported_at,
        })
        .collect())
}

/// The names `names-from` gave, by the project it read (its why is
/// `offline project LABEL: ...`).
fn names_from(rows: &[NameRow]) -> Vec<NamesFrom> {
    const PREFIX: &str = "offline project ";
    let mut labels: Vec<&str> = rows
        .iter()
        .filter(|r| r.source == NameSource::Offline)
        .filter_map(|r| Some(r.why.strip_prefix(PREFIX)?.rsplit_once(": ")?.0))
        .collect();
    labels.sort_unstable();
    labels.dedup();
    labels
        .into_iter()
        .map(|label| NamesFrom {
            name: base_name_of_str(label).to_owned(),
            names: Names::from(rows, NameSource::Offline, &format!("{PREFIX}{label}: ")),
        })
        .collect()
}

fn documents(store: &Store) -> Result<Vec<Document>, Failure> {
    let documents = store.documents().map_err(naming::failure)?;
    Ok(documents
        .into_iter()
        .map(|document| {
            let read = crate::text::read(&document.bytes);
            Document {
                name: document.name,
                bytes: document.bytes.len(),
                encoding: read.encoding.name().to_owned(),
                lines: read.lines,
                imported_at: document.imported_at,
            }
        })
        .collect())
}

/// Whether a newer list of the file name of list `at` is kept.
fn has_newer(files: &[String], at: usize) -> bool {
    files[at + 1..].contains(&files[at])
}

/// How a kept list is told apart from another of the same file name.
fn list_key(at: usize) -> String {
    format!("list {at}")
}

/// The kept lists as reported: the symbol tables, then the IO lists. A why
/// keeps the file name alone, so the names of two lists called alike are
/// counted at the newest.
fn lists(
    given: Vec<Given>,
    rows: &[NameRow],
    by_file: &BTreeMap<String, usize>,
) -> (Vec<List>, Vec<List>) {
    let files: Vec<String> = given.iter().map(|g| g.file.clone()).collect();
    let (mut tables, mut io) = (Vec::new(), Vec::new());
    for (at, given) in given.into_iter().enumerate() {
        let newer = has_newer(&files, at);
        let note = given.note().map(str::to_owned).or_else(|| {
            newer.then(|| "a newer list of this name is kept: this one is not compared, its names are counted there".into())
        });
        let names = match newer {
            true => Names::default(),
            false => {
                let prefix = format!("IO list {}:", given.file);
                Names::from(rows, NameSource::IoTruth, &prefix)
            }
        };
        let mut list = List {
            name: given.file,
            imported_at: given.imported_at,
            format: None,
            note,
            rows: 0,
            blank: 0,
            used: 0,
            spare: 0,
            names,
            conflicts: by_file.get(&list_key(at)).copied().unwrap_or_default(),
        };
        let Some(read) = given.read else {
            io.push(list);
            continue;
        };
        list.format = Some(read.format);
        list.rows = read.rows;
        list.blank = read.blank;
        list.used = read.used;
        list.spare = read.rows - read.used;
        match read.symbol_table {
            true => tables.push(list),
            false => io.push(list),
        }
    }
    (tables, io)
}

/// The names the program's symbols have now, from its symbol table or
/// accepted.
fn claim_in_force(program: &PlcProgram<'_>, rows: &[NameRow], claims: &mut Claims) {
    let id = program.view.id();
    let accepted: BTreeMap<&str, NameSource> = rows
        .iter()
        .filter(|r| {
            r.status == NameStatus::Accepted && r.var.program == id && r.var.block == SYMBOLS
        })
        .map(|r| (r.var.var.as_str(), r.source))
        .collect();
    for symbol in &program.symbols {
        let var = &symbol.variable;
        if var.name == var.var {
            continue;
        }
        let from = match accepted.get(var.var.as_str()) {
            Some(source) => format!("accepted name, source {}", source.code()),
            None => "symbol table".to_owned(),
        };
        let claim = Claim {
            source: "project",
            from,
            name: var.name.clone(),
        };
        claims.add(id, &var.var, "project", claim);
    }
}

/// The tags of the lists at addresses the program's code uses. A list a
/// newer one of its file name corrects is no source of its own.
fn claim_lists(program: &PlcProgram<'_>, given: &[Given], claims: &mut Claims) {
    let files: Vec<String> = given.iter().map(|g| g.file.clone()).collect();
    for (at, list) in given.iter().enumerate() {
        let Some(read) = list.read.as_ref().filter(|_| !has_newer(&files, at)) else {
            continue;
        };
        for claim in &read.claims {
            if !given::uses(&program.used, &claim.key) {
                continue;
            }
            let source = match read.symbol_table {
                true => "symbol-table",
                false => "io-list",
            };
            let claimed = Claim {
                source,
                from: format!("{}:{}", list.file, claim.line),
                name: claim.tag.clone(),
            };
            claims.add(program.view.id(), &claim.key, &list_key(at), claimed);
        }
    }
}

fn missing(store: &Store, program: &PlcProgram<'_>, rows: &[NameRow]) -> Result<Missing, Failure> {
    let view = program.view;
    let (io_used, io_described) = given::described(store, &program.used)?;
    let layer = Layer::of(rows, view.id());
    let (mut db_members, mut db_members_bare) = (0, 0);
    for entry in view.entries().filter(|e| e.kind == BlockType::Db) {
        // an instance DB's members are its FB's variables: none here
        for v in view.variables(&entry.name).unwrap_or_default() {
            db_members += 1;
            let unnamed = layer.standing(&entry.name, &v) == Standing::Positional;
            if unnamed && view.comment(&entry.name, &v.var).is_empty() {
                db_members_bare += 1;
            }
        }
    }
    Ok(Missing {
        program: view.id().to_owned(),
        name: program.name.clone(),
        io_used,
        io_described,
        db_members,
        db_members_bare,
    })
}
