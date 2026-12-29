//! `sclbench status`: what a project holds and what is left to do, for the
//! user and for an agent dropped into it: the originals, per program the
//! FCs and FBs and how many of their variables still carry only the
//! positional name STEP 7 gives without a declaration text, the proposals
//! waiting, what the symbol table names, and the commands to run next.

use super::base_name_of_str;
use crate::project::{
    lift_check::Lifter,
    name_counts::{Counts, Layer},
    names::{Names, SYMBOLS},
    variables::Variable,
    view::{ProgramView, ProjectView},
};
use crate::{exit::Failure, text::text};
use sclbench_db::{NameRow, NameStatus, OriginalKind, Store};
use sclbench_s7p::{Block, BlockType};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Summary of a project as `sclbench status` and `sclbench report` compute it.
pub struct StatusReport {
    pub is_store: bool,
    pub originals: Vec<sclbench_db::Original>,
    pub symbol_table: TableSummary,
    pub programs: Vec<Program>,
    pub io: Vec<(String, crate::io::Summary)>,
    /// The plant's documents (`sclbench docs add`), each as `docs` lists it.
    pub documents: Vec<Document>,
    /// The panel projects kept (`sclbench hmi add`).
    pub panels: Vec<Panel>,
    pub rows: Vec<NameRow>,
    /// The last run of each kind in the ledger, newest first.
    pub runs: Vec<sclbench_db::Run>,
    /// When the name layer last changed by an acceptance or by an undo that
    /// gave an accepted name back (an undo of rejections only changes none).
    pub names_changed_at: Option<String>,
    /// The blocks that differ after the last write and their decisions.
    pub accept: crate::project::verify::accept::Overview,
    /// Blocks whose original the user keeps.
    pub kept: usize,
}

/// One document of the plant, as `status` counts it.
#[derive(Debug, serde::Serialize)]
pub struct Document {
    pub name: String,
    pub bytes: usize,
    pub encoding: String,
    pub lines: usize,
}

/// One WinCC flexible panel or `.hmi` project database kept in the project,
/// as `status` counts it.
#[derive(Debug, serde::Serialize)]
pub struct Panel {
    pub name: String,
    pub bytes: usize,
    /// `hmi-panel` (PDATA.FWX) or `hmi-project` (`.hmi`).
    pub format: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connections: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarms: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_lists: Option<usize>,
    pub imported_at: String,
}

impl Panel {
    /// What the panel line says beside its name; never `?` or `0 connections`
    /// for a `.hmi` project database whose device and connections are unknown.
    pub fn detail(&self) -> String {
        match self.format {
            "hmi-project" => match (self.tags, self.alarms, self.text_lists) {
                (Some(tags), Some(alarms), Some(text_lists)) => {
                    let plural = |n: usize, one: &str, many: &str| match n {
                        1 => one.to_owned(),
                        _ => many.to_owned(),
                    };
                    format!(
                        "hmi-project, {tags} {}, {alarms} {}, {text_lists} {}",
                        plural(tags, "tag", "tags"),
                        plural(alarms, "alarm", "alarms"),
                        plural(text_lists, "text list", "text lists"),
                    )
                }
                _ => "hmi-project, unreadable".to_owned(),
            },
            "hmi-panel" => match (&self.device, self.connections) {
                (Some(device), Some(connections)) => {
                    format!("{device}, {connections} connection(s)")
                }
                _ => "hmi-panel, unreadable".to_owned(),
            },
            other => other.to_owned(),
        }
    }
}

/// One program as `status` reports it. The variables are counted as the
/// export's `INDEX.md` counts them ([`crate::project::name_counts`]).
#[derive(Debug, serde::Serialize)]
pub struct Program {
    pub id: String,
    pub name: String,
    pub blocks: usize,
    /// FCs and FBs with code: the blocks whose variables are named.
    pub named_blocks: usize,
    pub variables: usize,
    /// Variables with no name in the project yet: positional or only
    /// proposed (`counts.positional + counts.proposed`).
    pub unnamed: usize,
    /// Of those, the ones with no proposal the checks take either: what an
    /// agent still has to name (`counts.positional`).
    pub unproposed: usize,
    /// The FCs' and FBs' variables by class.
    pub counts: Counts,
    /// Rows of the name layer of the program (every block and the
    /// symbols): accepted, and waiting for the reviewer.
    pub accepted: usize,
    pub proposed: usize,
    /// The blocks with the most variables left to name (positional), most
    /// first.
    pub most_unnamed: Vec<Unnamed>,
    /// Every FC, FB and global DB with its counts, in the project's order
    /// (`status --by-block`, the table of `INDEX.md`).
    #[serde(skip)]
    pub by_block: Vec<BlockCounts>,
    /// The program's symbols, and those shown under their address.
    pub symbols: usize,
    pub unnamed_symbols: usize,
    pub unproposed_symbols: usize,
    /// The global DBs' members at every depth.
    pub data: DataBlocks,
    /// The blocks a build writes no source for, so the names the layer gives
    /// them are left out of the sources: the block and how many names it
    /// has (accepted or waiting).
    pub left_out: Vec<LeftOut>,
}

/// The global DBs with code and their members, as `vars` lists them.
#[derive(Debug, Default, serde::Serialize)]
pub struct DataBlocks {
    pub dbs: usize,
    pub members: usize,
    /// Members with no name in the project yet, positional or only
    /// proposed (a DB without declaration text), as [`Program::unnamed`].
    pub unnamed: usize,
    pub unproposed: usize,
    pub counts: Counts,
    pub most_unnamed: Vec<Unnamed>,
}

/// One block's variables by class.
#[derive(Debug, serde::Serialize)]
pub struct BlockCounts {
    pub block: String,
    #[serde(flatten)]
    pub counts: Counts,
}

/// The project's symbol table by area: an agent learns at once whether the
/// inputs, outputs and flags have names to go by, or only the blocks.
#[derive(Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct TableSummary {
    pub symbols: usize,
    /// Most first.
    pub areas: Vec<AreaCount>,
    /// Rows with a comment.
    pub commented: usize,
}

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct AreaCount {
    pub area: String,
    pub count: usize,
}

#[derive(Debug, serde::Serialize)]
pub struct Unnamed {
    pub block: String,
    pub unnamed: usize,
}

/// A block whose names a build leaves out: the block and how many names it
/// has, and why (it does not lift).
#[derive(Debug, serde::Serialize)]
pub struct LeftOut {
    pub block: String,
    pub names: usize,
    pub why: String,
}

const SHOWN: usize = 5;

/// Collects the full status summary of `path` (`.sclb` or STEP 7 folder).
pub fn collect(path: &Path) -> Result<StatusReport, Failure> {
    let project = crate::project::open(path)?;
    let store = match crate::project::is_store(path) {
        true => Some(Store::open(path).map_err(crate::project::display_failure)?),
        false => None,
    };
    let rows = match &store {
        Some(store) => store.names(None).map_err(crate::project::display_failure)?,
        None => Vec::new(),
    };
    let symbol_table = table_summary(crate::symbols::SymbolTable::for_project(&project).each_row());
    // the names shown as the export shows them: accepted, and the proposals
    // waiting that today's checks take
    let view = ProjectView::open_proposed(path).map_err(Failure::input)?;
    let program_names = crate::project::s7_program_names(&project);
    let mut programs = Vec::new();
    for folder in project.live_folders() {
        let name = program_names
            .get(&folder.id)
            .cloned()
            .unwrap_or_else(|| text(&folder.name, "windows-1251").trim().to_owned());
        let Some(shown) = view.programs.iter().find(|p| p.id() == folder.id) else {
            continue;
        };
        programs.push(program(&project, shown, name, &rows)?);
    }
    // Empty live folders are not what `programs[0]` must mean: a project
    // kept in a `.sclb` can have several, with one holding the blocks.
    programs.sort_by_key(|p| p.blocks == 0);
    let mut io = Vec::new();
    if let Some(store) = &store {
        for p in &programs {
            // an empty block folder has no code to compare the lists with and
            // would repeat the same summary for every such folder
            if p.blocks == 0 {
                continue;
            }
            let names = Names::of_rows(&rows, &p.id, &[NameStatus::Accepted]);
            if let Some(summary) = crate::io::summary(store, &project, &p.id, &rows, &names)? {
                io.push((p.id.clone(), summary));
            }
        }
    }
    let originals = match &store {
        Some(store) => store.originals().map_err(crate::project::display_failure)?,
        None => Vec::new(),
    };
    let documents = match &store {
        Some(store) => store
            .documents()
            .map_err(crate::project::display_failure)?
            .iter()
            .map(|document| {
                let read = crate::text::read(&document.bytes);
                Document {
                    name: document.name.clone(),
                    bytes: document.bytes.len(),
                    encoding: read.encoding.name().to_owned(),
                    lines: read.lines,
                }
            })
            .collect(),
        None => Vec::new(),
    };
    let panels = match &store {
        Some(store) => {
            let mut panels = Vec::new();
            for original in store
                .hmi_originals()
                .map_err(crate::project::display_failure)?
            {
                let bytes = store
                    .hmi_original_bytes(original.id)
                    .map_err(crate::project::display_failure)?
                    .unwrap_or_default();
                let panel = match original.kind {
                    sclbench_db::OriginalKind::HmiPanel => match sclbench_hmi::parse(&bytes) {
                        Ok(data) => Panel {
                            name: original.name.clone(),
                            bytes: bytes.len(),
                            format: "hmi-panel",
                            device: Some(data.device),
                            connections: Some(data.connections.len()),
                            tags: None,
                            alarms: None,
                            text_lists: None,
                            imported_at: original.imported_at.clone(),
                        },
                        Err(_) => Panel {
                            name: original.name.clone(),
                            bytes: bytes.len(),
                            format: "hmi-panel",
                            device: None,
                            connections: None,
                            tags: None,
                            alarms: None,
                            text_lists: None,
                            imported_at: original.imported_at.clone(),
                        },
                    },
                    sclbench_db::OriginalKind::HmiProject => {
                        match sclbench_hmi::wincc::parse(&bytes) {
                            Ok(data) => Panel {
                                name: original.name.clone(),
                                bytes: bytes.len(),
                                format: "hmi-project",
                                device: None,
                                connections: None,
                                tags: Some(data.tags.len()),
                                alarms: Some(data.alarms.len()),
                                text_lists: Some(data.text_lists.len()),
                                imported_at: original.imported_at.clone(),
                            },
                            Err(_) => Panel {
                                name: original.name.clone(),
                                bytes: bytes.len(),
                                format: "hmi-project",
                                device: None,
                                connections: None,
                                tags: None,
                                alarms: None,
                                text_lists: None,
                                imported_at: original.imported_at.clone(),
                            },
                        }
                    }
                    _ => continue,
                };
                panels.push(panel);
            }
            panels
        }
        None => Vec::new(),
    };
    let runs = match &store {
        Some(store) => crate::project::runs::last_of_each(store)?,
        None => Vec::new(),
    };
    let names_changed_at = match &store {
        Some(store) => store
            .names_changed_at()
            .map_err(crate::project::display_failure)?,
        None => None,
    };
    let accept = match &store {
        Some(_) => crate::project::verify::accept::overview(path).unwrap_or_else(|failure| {
            crate::project::verify::accept::Overview {
                problem: Some(failure.message()),
                ..Default::default()
            }
        }),
        None => crate::project::verify::accept::Overview::default(),
    };
    let kept = match &store {
        Some(store) => store
            .keep_decisions()
            .map_err(crate::project::display_failure)?
            .len(),
        None => 0,
    };
    Ok(StatusReport {
        is_store: store.is_some(),
        kept,
        accept,
        names_changed_at,
        originals,
        symbol_table,
        programs,
        io,
        documents,
        panels,
        rows,
        runs,
    })
}

/// What `status` prints besides its summary.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    pub json: bool,
    /// The table of every FC, FB and global DB with its counts.
    pub by_block: bool,
    /// Where each original was imported from: a path outside the `.sclb`,
    /// which may lead an agent naming the blocks to the project the upload
    /// came from, so it is printed only when asked.
    pub paths: bool,
}

pub fn run(path: &Path, options: Options) -> Result<(), Failure> {
    let report = collect(path)?;
    if options.json {
        return print_json(&report, path, options);
    }
    for o in &report.originals {
        outln!("{}", original_line(o, options.paths))?;
    }
    for r in &report.runs {
        outln!(
            "run\t{}\t{}\t{}\t{}",
            r.kind.code(),
            r.verdict.code(),
            r.at,
            r.summary
        )?;
    }
    outln!("symtable\t{}", report.symbol_table.line())?;
    if report.kept > 0 {
        outln!("keep\t{}\tkept as the original", report.kept)?;
    }
    if report.programs.iter().map(|p| p.blocks).sum::<usize>() == 0 {
        outln!("warning\tproject is empty: no blocks in any live block folder")?;
    }
    for p in &report.programs {
        print_program(p, path)?;
        if options.by_block {
            print_blocks(p)?;
        }
    }
    if let Some(view) = crate::project::rendered::state(path) {
        match view.changed.as_slice() {
            [] if view.names_changed => outln!(
                "view\t{}\tnames accepted since rendered: its files show the old ones",
                view.dir.display()
            )?,
            [] => outln!("view\t{}\tas rendered", view.dir.display())?,
            changed => outln!(
                "view\t{}\t{} files changed since rendered (not taken into the project): {}",
                view.dir.display(),
                changed.len(),
                changed.join(", ")
            )?,
        }
    }
    for (id, summary) in &report.io {
        outln!("io\t{id}\t{}", summary.line())?;
    }
    print_documents(&report.documents)?;
    print_panels(&report.panels)?;
    let has_io = report
        .originals
        .iter()
        .any(|o| o.kind == OriginalKind::IoList);
    print_next(
        path,
        report.is_store,
        &report.programs,
        has_io,
        !report.documents.is_empty(),
    )
}

fn print_json(report: &StatusReport, path: &Path, options: Options) -> Result<(), Failure> {
    let runs = report
        .runs
        .iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id, "at": r.at, "kind": r.kind.code(),
                "verdict": r.verdict.code(), "summary": r.summary,
            })
        })
        .collect::<Vec<_>>();
    let originals = report
        .originals
        .iter()
        .map(|o| {
            let mut original = serde_json::json!({
                "kind": o.kind.code(), "at": o.imported_at,
                "files": o.files, "bytes": o.bytes,
            });
            if o.kind == OriginalKind::IoList {
                original["name"] = base_name_of_str(&o.imported_from).into();
            }
            if options.paths {
                original["from"] = o.imported_from.clone().into();
            }
            original
        })
        .collect::<Vec<_>>();
    let view = crate::project::rendered::state(path);
    let mut json = serde_json::json!({
        "originals": originals, "runs": runs, "symbol_table": report.symbol_table, "programs": report.programs, "view": view,
        "kept": report.kept,
        "io": report.io.iter().map(|(id, s)| serde_json::json!({"program": id, "summary": s})).collect::<Vec<_>>(),
        "documents": report.documents, "document_count": report.documents.len(),
        "panels": report.panels, "panel_count": report.panels.len(),
    });
    if options.by_block {
        for (at, p) in report.programs.iter().enumerate() {
            json["programs"][at]["by_block"] = serde_json::json!(p.by_block);
        }
    }
    outln!("{json}")
}

fn program(
    project: &sclbench_s7p::Project,
    shown: &ProgramView,
    name: String,
    rows: &[NameRow],
) -> Result<Program, Failure> {
    let id = shown.id();
    let blocks = crate::project::project_blocks(project, Some(id))?;
    let udts = crate::project::interfaces::udt_texts_for_project(project, Some(id), None)?;
    let names = Names::of_rows(rows, id, &[NameStatus::Accepted]);
    let mut p = Program {
        id: id.to_owned(),
        name,
        blocks: blocks.len(),
        named_blocks: 0,
        variables: 0,
        unnamed: 0,
        unproposed: 0,
        counts: Counts::default(),
        accepted: count(rows, id, NameStatus::Accepted),
        proposed: count(rows, id, NameStatus::Proposed),
        most_unnamed: Vec::new(),
        by_block: Vec::new(),
        left_out: Vec::new(),
        symbols: 0,
        unnamed_symbols: 0,
        unproposed_symbols: 0,
        data: DataBlocks::default(),
    };
    let symbols = crate::project::globals::program_symbols(project, id, &names)?;
    let waiting = waiting_proposals(rows, id);
    let unproposed = |block: &str, v: &Variable| {
        v.is_unnamed() && !waiting.contains(&(block.to_owned(), v.var.clone()))
    };
    p.symbols = symbols.len();
    p.unproposed_symbols = symbols
        .iter()
        .filter(|s| s.variable.name == s.variable.var && unproposed(SYMBOLS, &s.variable))
        .count();
    p.unnamed_symbols = symbols
        .iter()
        .filter(|s| s.variable.name == s.variable.var)
        .count();
    let layer = Layer::of(rows, id);
    collect_program_blocks(&mut p, shown, &layer);
    // a project folder has no names: nothing to leave out
    if !rows.is_empty() {
        p.left_out = left_out_blocks(&blocks, &udts, rows, id, &names);
    }
    Ok(p)
}

fn collect_program_blocks(p: &mut Program, shown: &ProgramView, layer: &Layer) {
    let mut dbs = Vec::new();
    for entry in shown.entries() {
        let is_db = match entry.kind {
            BlockType::Fc | BlockType::Fb => false,
            BlockType::Db => true,
            _ => continue,
        };
        // an instance DB's members are its FB's variables: none here
        let Some(variables) = shown.variables(&entry.name) else {
            continue;
        };
        let counts = layer.counts(&entry.name, &variables);
        let block = BlockCounts {
            block: entry.name.clone(),
            counts,
        };
        if !is_db {
            p.named_blocks += 1;
            p.counts.sum(&counts);
        }
        // a block without variables has no row in INDEX.md either
        match (is_db, counts.variables) {
            (true, _) => dbs.push(block),
            (false, 0) => {}
            (false, _) => p.by_block.push(block),
        }
    }
    p.variables = p.counts.variables;
    p.unnamed = p.counts.positional + p.counts.proposed;
    p.unproposed = p.counts.positional;
    p.most_unnamed = most_positional(&p.by_block);
    p.data = data_blocks(&dbs);
    p.by_block
        .extend(dbs.into_iter().filter(|db| db.counts.variables > 0));
}

/// The blocks of `list` with the most variables left to name, the first
/// few.
fn most_positional(list: &[BlockCounts]) -> Vec<Unnamed> {
    let mut most: Vec<Unnamed> = list
        .iter()
        .filter(|b| b.counts.positional > 0)
        .map(|b| Unnamed {
            block: b.block.clone(),
            unnamed: b.counts.positional,
        })
        .collect();
    most_first(&mut most);
    most
}

/// The blocks of `blocks` a build writes no source for that the layer names
/// (an accepted name or one waiting), with the count of those names: the
/// names are decided like any other and then left out of the sources, so an
/// agent reading `status` learns to check a block's `context` kind first.
fn left_out_blocks(
    blocks: &[Block],
    udts: &BTreeMap<u16, String>,
    rows: &[NameRow],
    program: &str,
    names: &Names,
) -> Vec<LeftOut> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for row in rows.iter().filter(|row| {
        row.var.program == program
            && matches!(row.status, NameStatus::Accepted | NameStatus::Proposed)
    }) {
        *counts.entry(row.var.block.clone()).or_default() += 1;
    }
    if counts.is_empty() {
        return Vec::new();
    }
    let wanted: Vec<String> = counts.keys().cloned().collect();
    let lifter = Lifter::of(blocks, udts, names);
    lifter
        .left_out_many(&wanted)
        .into_iter()
        .map(|(block, why)| LeftOut {
            names: counts.get(&block).copied().unwrap_or_default(),
            block,
            why,
        })
        .collect()
}

/// The global DBs of a program, counted as the FCs and FBs are.
fn data_blocks(dbs: &[BlockCounts]) -> DataBlocks {
    let mut counts = Counts::default();
    for db in dbs {
        counts.sum(&db.counts);
    }
    DataBlocks {
        dbs: dbs.len(),
        members: counts.variables,
        unnamed: counts.positional + counts.proposed,
        unproposed: counts.positional,
        counts,
        most_unnamed: most_positional(dbs),
    }
}

/// The rows of the symbol table counted by area.
fn table_summary<'a>(rows: impl Iterator<Item = &'a crate::symbols::TableRow>) -> TableSummary {
    let mut areas: BTreeMap<String, usize> = BTreeMap::new();
    let (mut symbols, mut commented) = (0, 0);
    for row in rows {
        *areas.entry(area(&row.address)).or_default() += 1;
        symbols += 1;
        commented += usize::from(!row.comment.trim().is_empty());
    }
    let mut areas: Vec<AreaCount> = areas
        .into_iter()
        .map(|(area, count)| AreaCount { area, count })
        .collect();
    areas.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.area.cmp(&b.area)));
    TableSummary {
        symbols,
        areas,
        commented,
    }
}

/// The area of a symbol's address, its width left out: `MW 4` and `M
/// 1.0` are both M, `PIW 256` is PI; a block's kind (`FB`, `DB`), a timer
/// `T`, a counter `C` as they are.
fn area(address: &str) -> String {
    let letters: String = address
        .chars()
        .take_while(|c| !c.is_ascii_digit())
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    let sized = ["I", "Q", "M", "PI", "PQ", "E", "A", "PE", "PA"];
    match letters.strip_suffix(['B', 'W', 'D']) {
        Some(area) if sized.contains(&area) => area.to_owned(),
        _ if letters.is_empty() => "?".to_owned(),
        _ => letters,
    }
}

impl TableSummary {
    /// `93 symbols (DB 60, FB 20, FC 13; no I/Q/M), 0 with comments`.
    pub fn line(&self) -> String {
        if self.symbols == 0 {
            return "no symbol table file; symbols are read from the blocks".to_owned();
        }
        let has = |area: &str| self.areas.iter().any(|a| a.area == area);
        let areas = match self.areas.as_slice() {
            [only] => format!("all {}", only.area),
            areas => areas
                .iter()
                .map(|a| format!("{} {}", a.area, a.count))
                .collect::<Vec<_>>()
                .join(", "),
        };
        let signals = ["I", "Q", "M", "E", "A"];
        let note = match signals.iter().any(|area| has(area)) {
            true => "",
            false => "; no I/Q/M",
        };
        format!(
            "{} symbols ({areas}{note}), {} with comments",
            self.symbols, self.commented
        )
    }
}

/// The blocks with the most unnamed variables first, the first few kept.
fn most_first(list: &mut Vec<Unnamed>) {
    list.sort_by(|a, b| {
        b.unnamed
            .cmp(&a.unnamed)
            .then_with(|| a.block.cmp(&b.block))
    });
    list.truncate(SHOWN);
}

/// The (block, variable) pairs with a proposal waiting.
pub fn waiting_proposals(rows: &[NameRow], program: &str) -> BTreeSet<(String, String)> {
    rows.iter()
        .filter(|row| row.var.program == program && row.status == NameStatus::Proposed)
        .map(|row| (row.var.block.clone(), row.var.var.clone()))
        .collect()
}

fn count(rows: &[NameRow], program: &str, status: NameStatus) -> usize {
    rows.iter()
        .filter(|row| row.var.program == program && row.status == status)
        .count()
}

fn print_program(p: &Program, path: &Path) -> Result<(), Failure> {
    outln!(
        "program\t{}\t{}\t{} blocks, {} FC/FB\tvariables {}: {}\tname layer: {} accepted, {} proposals waiting",
        p.id,
        p.name,
        p.blocks,
        p.named_blocks,
        p.variables,
        p.counts.classes(),
        p.accepted,
        p.proposed
    )?;
    if !p.most_unnamed.is_empty() {
        let list = p
            .most_unnamed
            .iter()
            .map(|u| format!("{} {}", u.block, u.unnamed))
            .collect::<Vec<_>>();
        outln!("positional\t{}\t{}", p.id, list.join(", "))?;
    }
    let data = &p.data;
    let list = data
        .most_unnamed
        .iter()
        .map(|u| format!("{} {}", u.block, u.unnamed))
        .collect::<Vec<_>>();
    outln!(
        "dbs\t{}\t{} global DBs\tmembers {}: {}\t{}",
        p.id,
        data.dbs,
        data.members,
        data.counts.classes(),
        list.join(", ")
    )?;
    outln!(
        "symbols\t{}\t{} used or in the symbol table, {} shown under their address (no proposal either {})",
        p.id,
        p.symbols,
        p.unnamed_symbols,
        p.unproposed_symbols
    )?;
    // one line, however many blocks: the full list is `--json`'s
    if !p.left_out.is_empty() {
        let names: usize = p.left_out.iter().map(|b| b.names).sum();
        let blocks: Vec<String> = p.left_out.iter().map(|b| b.block.clone()).collect();
        outln!(
            "kept\t{}\t{}; `sclbench names {} --block {}` lists them",
            p.id,
            crate::project::lift_check::left_out_summary(names, &blocks),
            path.display(),
            blocks[0],
        )?;
    }
    Ok(())
}

/// `original\tKIND\tN files, M MB\tAT`, and the path it came from only
/// when asked. An IO list shows its file name alone, so two lists are told
/// apart without exposing where either came from.
fn original_line(o: &sclbench_db::Original, paths: bool) -> String {
    let from = match (o.kind == OriginalKind::IoList, paths) {
        (_, true) => format!("\t{}", o.imported_from),
        (true, false) => format!("\t{}", base_name_of_str(&o.imported_from)),
        (false, false) => String::new(),
    };
    format!(
        "original\t{}\t{} files, {:.1} MB\t{}{from}",
        o.kind.code(),
        o.files,
        o.bytes as f64 / 1e6,
        o.imported_at
    )
}

/// `status --by-block`: a header, then one line per FC, FB and global DB,
/// the columns of the export's `INDEX.md` table.
fn print_blocks(p: &Program) -> Result<(), Failure> {
    outln!(
        "blocks\t{}\tblock\tvariables\tpositional\tproposed\taccepted\tinherited\town",
        p.id
    )?;
    for b in &p.by_block {
        let c = &b.counts;
        outln!(
            "block\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            p.id,
            b.block,
            c.variables,
            c.positional,
            c.proposed,
            c.accepted,
            c.inherited,
            c.own
        )?;
    }
    Ok(())
}

/// `docs`\tN\tdocuments, the first few by name and lines.
fn print_documents(documents: &[Document]) -> Result<(), Failure> {
    if documents.is_empty() {
        return Ok(());
    }
    let shown = documents
        .iter()
        .take(SHOWN)
        .map(|d| {
            let lines = match d.lines {
                1 => "1 line".to_owned(),
                n => format!("{n} lines"),
            };
            format!("{} {lines}", d.name)
        })
        .collect::<Vec<_>>();
    let more = documents.len().saturating_sub(shown.len());
    let tail = match more {
        0 => String::new(),
        n => format!(", {n} more"),
    };
    outln!(
        "docs\t{}\t{} lines, {} kB\t{}{tail}",
        documents.len(),
        documents.iter().map(|d| d.lines).sum::<usize>(),
        documents.iter().map(|d| d.bytes).sum::<usize>() / 1000,
        shown.join(", "),
    )
}

/// The `hmi` line: N panels, names and device.
fn print_panels(panels: &[Panel]) -> Result<(), Failure> {
    if panels.is_empty() {
        return Ok(());
    }
    let shown = panels
        .iter()
        .take(SHOWN)
        .map(|p| format!("{} ({})", p.name, p.detail()))
        .collect::<Vec<_>>();
    let more = panels.len().saturating_sub(shown.len());
    let tail = match more {
        0 => String::new(),
        n => format!(", {n} more"),
    };
    outln!(
        "hmi\t{}\t{} bytes\t{}{tail}",
        match panels.len() {
            1 => "1 panel".to_owned(),
            n => format!("{n} panels"),
        },
        panels.iter().map(|p| p.bytes).sum::<usize>(),
        shown.join(", "),
    )
}

fn print_next(
    file: &Path,
    store: bool,
    programs: &[Program],
    has_io_list: bool,
    has_documents: bool,
) -> Result<(), Failure> {
    let path = file.display();
    if !store {
        return outln!("next\tsclbench import --step7 {path} plant.sclb  (names live in a .sclb)");
    }
    let folder = |p: &Program| match programs.len() {
        1 => String::new(),
        _ => format!(" --folder {}", p.id),
    };
    for p in programs {
        if p.proposed > 0 {
            outln!("next\tsclbench names {path} --status proposed  (then accept/reject ids)")?;
            break;
        }
    }
    for p in programs {
        let first = p.most_unnamed.first().or(p.data.most_unnamed.first());
        if let Some(Unnamed { block, .. }) = first {
            outln!("next\tsclbench context {path} {block}{}", folder(p))?;
            outln!("next\tsclbench propose {path} --file names.json  (see propose --help)")?;
        }
        if p.unnamed_symbols > 0 {
            outln!("next\tsclbench symbols {path}{} --unnamed", folder(p))?;
        }
    }
    if !has_io_list && programs.iter().any(|p| p.unnamed_symbols > 0) {
        outln!(
            "next\tsclbench io template {path} IO.csv  (the IO the code uses, for the user to fill; `io import {path} IO.csv` reads it back)"
        )?;
    }
    if !has_documents {
        outln!(
            "next\tsclbench docs {path} add FILE...  (the plant's manuals and descriptions as text: they name equipment, modes and sequences the code only implies; see docs --help)"
        )?;
    }
    match crate::project::rendered::state(file) {
        None => outln!(
            "next\tsclbench view {path} [DIR]  (the project as text for git and editors; DIR defaults to view/ beside the .sclb)"
        )?,
        Some(view) if !view.changed.is_empty() => {
            outln!("next\tsclbench view {path} --diff  (what the view changed)")?;
            outln!("next\tsclbench view {path} --apply  (take the names changed in the view)")?;
        }
        Some(view) if view.names_changed => {
            outln!("next\tsclbench view {path}  (render the names accepted since)")?;
        }
        Some(_) => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        BlockCounts, base_name_of_str, data_blocks, original_line, table_summary, waiting_proposals,
    };
    use crate::project::name_counts::Counts;
    use sclbench_db::{NameRow, NameSource, NameStatus, Original, OriginalKind, VarRef};

    /// The path an original came from lies outside the `.sclb`: printed only
    /// with `--paths`.
    #[test]
    fn an_original_is_shown_by_kind_and_size_its_path_when_asked() {
        let original = Original {
            id: 1,
            kind: OriginalKind::Step7Project,
            imported_from: "/elsewhere/plant".into(),
            imported_at: "2026-01-02T03:04:05Z".into(),
            files: 160,
            bytes: 700_000,
        };
        assert_eq!(
            original_line(&original, false),
            "original\tstep7-project\t160 files, 0.7 MB\t2026-01-02T03:04:05Z"
        );
        assert!(original_line(&original, true).ends_with("\t/elsewhere/plant"));

        let list = Original {
            id: 2,
            kind: OriginalKind::IoList,
            imported_from: "/elsewhere/io.csv".into(),
            imported_at: "2026-01-02T03:04:05Z".into(),
            files: 2,
            bytes: 120,
        };
        assert_eq!(
            original_line(&list, false),
            "original\tio-list\t2 files, 0.0 MB\t2026-01-02T03:04:05Z\tio.csv"
        );
        assert!(
            original_line(&list, true).ends_with("\t/elsewhere/io.csv"),
            "{}",
            original_line(&list, true)
        );
        assert_eq!(base_name_of_str("/elsewhere/io.csv"), "io.csv");
    }

    /// The global DBs add up as the FCs and FBs do; the old figures are the
    /// classes' sums (unnamed = positional + proposed, unproposed =
    /// positional), the most positional first.
    #[test]
    fn the_dbs_are_counted_by_class() {
        let db = |block: &str, positional, proposed| BlockCounts {
            block: block.into(),
            counts: Counts {
                variables: positional + proposed + 1,
                positional,
                proposed,
                accepted: 1,
                ..Counts::default()
            },
        };
        let data = data_blocks(&[db("DB1", 1, 2), db("DB2", 3, 0), db("DB3", 0, 4)]);
        assert_eq!((data.dbs, data.members), (3, 13));
        assert_eq!((data.unnamed, data.unproposed), (10, 4));
        assert_eq!(data.counts.accepted, 3);
        let most: Vec<_> = data
            .most_unnamed
            .iter()
            .map(|u| (u.block.as_str(), u.unnamed))
            .collect();
        assert_eq!(most, [("DB2", 3), ("DB1", 1)]);
    }

    fn name_row(program: &str, var: &str, status: NameStatus) -> NameRow {
        NameRow {
            id: 1,
            var: VarRef {
                program: program.into(),
                block: "FB1".into(),
                var: var.into(),
            },
            name: "n".into(),
            comment: String::new(),
            why: String::new(),
            source: NameSource::Agent,
            status,
            data_type: String::new(),
            at: String::new(),
            superseded_by: None,
        }
    }

    /// Only the proposals still waiting, of this program, mean a variable
    /// has a name coming; a rejected or withdrawn one does not.
    #[test]
    fn only_the_waiting_proposals_of_the_program_count() {
        let rows = [
            name_row("p1", "STAT0", NameStatus::Proposed),
            name_row("p1", "STAT1", NameStatus::Rejected),
            name_row("p1", "STAT2", NameStatus::Withdrawn),
            name_row("p2", "STAT3", NameStatus::Proposed),
        ];
        let waiting = waiting_proposals(&rows, "p1");
        assert_eq!(waiting.len(), 1);
        assert!(waiting.contains(&("FB1".to_owned(), "STAT0".to_owned())));
    }
    use crate::symbols::TableRow;

    fn row(address: &str, comment: &str) -> TableRow {
        TableRow {
            name: format!("s_{}", address.replace(' ', "_")),
            address: address.to_owned(),
            data_type: String::new(),
            comment: comment.to_owned(),
        }
    }

    /// (addresses with a comment flag, the line): areas by count with the
    /// width left out, a table of blocks only said to have no I/Q/M.
    #[test]
    fn the_symbol_table_is_counted_by_area() {
        let cases: [(&[(&str, bool)], &str); 4] = [
            (
                &[],
                "no symbol table file; symbols are read from the blocks",
            ),
            (
                &[("DB    15", false), ("DB    16", true), ("FB    10", false)],
                "3 symbols (DB 2, FB 1; no I/Q/M), 1 with comments",
            ),
            (
                &[("FC     7", false), ("FC     8", false)],
                "2 symbols (all FC; no I/Q/M), 0 with comments",
            ),
            (
                &[
                    ("M      12.0", true),
                    ("MW     14", true),
                    ("I       0.1", false),
                    ("PIW   256", false),
                    ("T       5", false),
                ],
                "5 symbols (M 2, I 1, PI 1, T 1), 2 with comments",
            ),
        ];
        for (rows, line) in cases {
            let rows: Vec<TableRow> = rows
                .iter()
                .map(|(address, commented)| row(address, if *commented { "x" } else { "" }))
                .collect();
            assert_eq!(table_summary(rows.iter()).line(), line);
        }
    }
}
