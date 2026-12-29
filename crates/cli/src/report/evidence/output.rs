//! The text of `sclbench evidence`: a line per file by section, then what
//! is missing with the command that gives it, then the conflicts.

use super::{Evidence, List, Missing, Names, panels::Panel};
use crate::exit::Failure;
use std::path::Path;

/// Conflicts printed; `--json` has them all.
const SHOWN: usize = 20;

/// Addresses of a panel the project lacks, printed; `--json` has them all.
const ADDRESSES: usize = 10;

pub(super) fn print(path: &Path, evidence: &Evidence) -> Result<(), Failure> {
    for p in &evidence.projects {
        outln!(
            "project\t{}\t{}\t{} files, {:.1} MB",
            p.name,
            p.kind,
            p.files,
            p.bytes as f64 / 1e6
        )?;
    }
    for n in &evidence.names_from {
        outln!("names-from\t{}\t{}", n.name, names(n.names))?;
    }
    for p in &evidence.panels {
        outln!("panel\t{}\t{}\t{}", p.name, p.format, panel(p))?;
        if !p.not_in_project.is_empty() {
            outln!("not in project\t{}\t{}", p.name, first(&p.not_in_project))?;
        }
    }
    for l in &evidence.io_lists {
        outln!("io-list\t{}\t{}", l.name, list(l))?;
    }
    for l in &evidence.symbol_tables {
        outln!("symbol-table\t{}\t{}", l.name, list(l))?;
    }
    for d in &evidence.documents {
        outln!("document\t{}\t{} lines, {}", d.name, d.lines, d.encoding)?;
    }
    for m in &evidence.missing {
        program(path, m, evidence.missing.len() > 1)?;
    }
    not_given(path, evidence)?;
    for conflict in evidence.conflicts.iter().take(SHOWN) {
        outln!("conflict\t{}", conflict.line())?;
    }
    if evidence.conflicts.len() > SHOWN {
        outln!(
            "conflict\t{} more (--json lists them all)",
            evidence.conflicts.len() - SHOWN
        )?;
    }
    outln!(
        "evidence: {} projects, {} panels, {} IO lists, {} symbol tables, {} documents; {} conflicts between sources",
        evidence.projects.len(),
        evidence.panels.len(),
        evidence.io_lists.len(),
        evidence.symbol_tables.len(),
        evidence.documents.len(),
        evidence.conflicts.len()
    )
}

fn first(addresses: &[String]) -> String {
    let shown = addresses[..addresses.len().min(ADDRESSES)].join(", ");
    match addresses.len().saturating_sub(ADDRESSES) {
        0 => shown,
        more => format!("{shown}, {more} more"),
    }
}

fn names(names: Names) -> String {
    format!(
        "names proposed {}, accepted {}",
        names.proposed, names.accepted
    )
}

fn panel(p: &Panel) -> String {
    if let Some(problem) = &p.problem {
        return format!("not read: {problem}");
    }
    let compared = match p.several_connections {
        true => "several PLC connections, names not compared".to_owned(),
        false => format!("conflicts {}", p.conflicts),
    };
    format!(
        "{} tags, {} alarms, {} text lists; {} of {} addresses in the project; {}; {compared}",
        p.tags,
        p.alarms,
        p.text_lists,
        p.in_project,
        p.addresses,
        names(p.names)
    )
}

fn list(l: &List) -> String {
    let note = l.note.as_ref().map(|n| format!("; {n}"));
    match &l.format {
        None => l.note.clone().unwrap_or_default(),
        Some(_) => format!(
            "{} rows: {} at addresses the code uses, {} spare; {} not filled in; {}; conflicts {}{}",
            l.rows,
            l.used,
            l.spare,
            l.blank,
            names(l.names),
            l.conflicts,
            note.unwrap_or_default()
        ),
    }
}

fn program(path: &Path, m: &Missing, several: bool) -> Result<(), Failure> {
    let path = path.display();
    let (place, folder) = match several {
        true => (
            format!("\t{} {}", m.program, m.name),
            format!(" --folder {}", m.program),
        ),
        false => (String::new(), String::new()),
    };
    let how = match m.io_described < m.io_used {
        true => format!("\tsclbench io template {path} IO.xlsx --missing{folder}"),
        false => String::new(),
    };
    outln!(
        "io{place}\t{} of {} addresses the code uses are described{how}",
        m.io_described,
        m.io_used
    )?;
    outln!(
        "db-members{place}\t{} of {} have neither a name nor a comment",
        m.db_members_bare,
        m.db_members
    )
}

/// The kinds of file not given. None is an error: a plant may have none.
fn not_given(path: &Path, evidence: &Evidence) -> Result<(), Failure> {
    let path = path.display();
    let offline = evidence.projects.iter().any(|p| p.kind == "step7-offline");
    if !offline {
        outln!("not given\toffline project\tsclbench import --step7 FOLDER {path} --role offline")?;
    }
    if evidence.panels.is_empty() {
        outln!("not given\tpanels\tsclbench hmi add {path} FILE.fwx|FILE.psb|FILE.hmi")?;
    }
    if evidence.documents.is_empty() {
        outln!("not given\tdocuments\tsclbench docs {path} add FILE.txt")?;
    }
    Ok(())
}
