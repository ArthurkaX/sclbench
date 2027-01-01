//! `sclbench project failsafe`: a list and printable HTML page of a
//! program's failsafe blocks, decoded from compiled blocks and marked as
//! not verified. It never generates failsafe blocks or their source.

use super::super::core::blocks::{failsafe_language, field, siemens_author};
use super::super::core::interfaces::udt_texts_for_project_many;
use super::super::core::subblocks::{block_info, code_subblock, network_table};
use crate::exit::Failure;
use crate::project::stl::{Annotations, Selection};
use crate::symbols::SymbolTable;
use sclbench_mc7::{BlockKind, CallTarget, DbOrigin, InstrKind, Operand, db_origin};
use sclbench_s7p::{Block, BlockType, Project};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const NOT_VERIFIED: &str =
    "NOT VERIFIED - NOT SAFETY SOURCE. Decoded from compiled blocks for a safety engineer to read";

pub(crate) const UNKNOWN_NOTE: &str = "Blocks whose origin is not known are listed before the user groups and shown in full so no safety logic is hidden; only blocks with a Siemens author are shown without code.";

pub(crate) const GROUPS: [(&str, &str); 5] = [
    ("unknown", "origin not known"),
    ("user_logic", "user logic"),
    ("user_f_db", "user F-DB"),
    ("siemens_library", "Siemens library"),
    ("generated", "made by the safety compiler"),
];

pub(crate) fn group_label(key: &str) -> &'static str {
    GROUPS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, label)| *label)
        .unwrap_or("origin not known")
}

fn group_rank(key: &str) -> usize {
    GROUPS
        .iter()
        .position(|(k, _)| *k == key)
        .unwrap_or(GROUPS.len())
}

#[derive(Debug, Clone, Serialize)]
pub struct BlockReport {
    pub block: String,
    pub kind: String,
    pub number: u32,
    pub symbol: Option<String>,
    pub group: String,
    pub language: u32,
    pub author: String,
    pub family: String,
    pub name: String,
    pub version: String,
    pub title: String,
    pub networks: usize,
    pub unknown_instructions: usize,
    pub calls_library: Vec<String>,
    pub called_by: Vec<String>,
    /// Password 3: the mark this command calls KNOW_HOW_PROTECT.
    pub protected: bool,
    /// Raw header fact: the code subblock's attribute bit 0x40 is set.
    pub attribute_0x40: bool,
    pub siemens_author: bool,
    pub status: Option<String>,
    #[serde(skip)]
    pub text: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FioRow {
    pub db: String,
    pub symbol: Option<String>,
    pub name: String,
    pub family: String,
    pub pass_on: Option<String>,
    pub ack_nec: Option<String>,
    pub ack_rei: Option<String>,
    pub ipar_en: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FioTable {
    pub rows: Vec<FioRow>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub total: usize,
    pub counts: BTreeMap<String, usize>,
    pub blocks: Vec<BlockReport>,
    pub f_io: FioTable,
}

/// The one program folder `folder` names, or the only live folder holding
/// failsafe blocks. Several such folders are refused with their ids.
fn choose_folder(project: &Project, folder: Option<&str>) -> Result<Option<String>, Failure> {
    if let Some(folder) = folder {
        return Ok(Some(folder.to_owned()));
    }
    let mut holding = Vec::new();
    for f in project.live_folders() {
        let blocks = super::super::project_blocks(project, Some(&f.id))?;
        if blocks.iter().any(failsafe_language) {
            holding.push(f.id.clone());
        }
    }
    match holding.len() {
        0 => Ok(None),
        1 => Ok(holding.pop()),
        _ => Err(Failure::input(format!(
            "failsafe blocks are in several block folders: {}: give --folder (see `project folders`)",
            holding.join(", ")
        ))),
    }
}

fn empty_counts() -> BTreeMap<String, usize> {
    GROUPS
        .iter()
        .map(|(key, _)| ((*key).to_owned(), 0usize))
        .collect()
}

fn no_fio_note() -> String {
    "F-I/O table left out: no generated DB interface is an instance of an FB with PASS_ON, ACK_NEC, ACK_REI and IPAR_EN".to_owned()
}

fn empty_report() -> Report {
    Report {
        total: 0,
        counts: empty_counts(),
        blocks: Vec::new(),
        f_io: FioTable {
            rows: Vec::new(),
            note: Some(no_fio_note()),
        },
    }
}

/// Build the report of the project or one folder.
pub(crate) fn for_project(project: &Path, folder: Option<&str>) -> Result<Report, Failure> {
    let p = super::super::open(project)?;
    // None: no live folder holds one; a deleted folder's blocks are not the program.
    let Some(folder) = choose_folder(&p, folder)? else {
        return Ok(empty_report());
    };
    let folder = Some(folder);
    let blocks = super::super::blocks_in(&p, folder.as_deref())?;
    if !blocks.iter().any(failsafe_language) {
        return Ok(empty_report());
    }
    let symbols = SymbolTable::for_project(&p);
    let udts = udt_texts_for_project_many(&p, folder.as_deref(), &[])?;
    let names = super::super::program_names(project, &p, folder.as_deref())?;
    let selection = Selection::new(&blocks, &udts, &symbols, &names);
    let annotations = Annotations {
        offsets: false,
        registers: false,
        exact_reals: false,
        ignore_label_names: false,
        written_calls: true,
    };
    Ok(build_report(&blocks, &selection, &symbols, &annotations))
}

fn block_label(b: &Block) -> String {
    format!("{}{}", b.kind, b.number)
}

fn classify(b: &Block, blocks: &[Block]) -> &'static str {
    let lang = b.language.code();
    let author = field(&b.author);
    let author = author.trim();
    if author.eq_ignore_ascii_case("DSAFETY1") {
        return "siemens_library";
    }
    if author.eq_ignore_ascii_case("FALG0001") || author.eq_ignore_ascii_case("FALG----") {
        return match (b.kind, lang) {
            (BlockType::Fb, 31) | (BlockType::Fc, 35) | (BlockType::Db, 34) => "generated",
            _ => "unknown",
        };
    }
    if author.is_empty() && b.kind == BlockType::Fb && lang == 33 {
        return "user_logic";
    }
    if author.is_empty() && b.kind == BlockType::Db && lang == 34 {
        let origin_fb = code_subblock(b).and_then(|s| db_origin(&s.interface));
        let is_fb = match origin_fb {
            Some(DbOrigin::Fb(n)) => blocks
                .iter()
                .any(|x| x.kind == BlockType::Fb && x.number == u32::from(n)),
            _ => false,
        };
        if !is_fb {
            return "user_f_db";
        }
    }
    "unknown"
}

fn is_protected(b: &Block) -> bool {
    code_subblock(b).is_some_and(|s| s.password == 3)
}

fn has_attribute_0x40(b: &Block) -> bool {
    code_subblock(b).is_some_and(|s| s.attributes & 0x40 != 0)
}

fn title_of(b: &Block) -> String {
    block_info(b).map(|info| info.title).unwrap_or_default()
}

fn count_networks(text: &str) -> usize {
    text.lines().filter(|l| l.trim() == "NETWORK").count()
}

fn operand_block(op: &Operand) -> Option<(BlockKind, u16)> {
    match op {
        Operand::Block { kind, number } => Some((*kind, *number)),
        Operand::InRegister { inner, .. } => operand_block(inner),
        Operand::Qualified { inner, .. } => operand_block(inner),
        _ => None,
    }
}

#[derive(Debug, Clone, Default)]
struct CodeFacts {
    calls: Vec<String>,
    unknown_instructions: usize,
    networks: Option<usize>,
}

fn code_facts(b: &Block, selection: &Selection<'_>) -> CodeFacts {
    if !matches!(b.kind, BlockType::Ob | BlockType::Fc | BlockType::Fb) {
        return CodeFacts::default();
    }
    let Some(code) = code_subblock(b) else {
        return CodeFacts::default();
    };
    let interface = selection.interface(b, code);
    let table = network_table(b, code);
    let decoded = selection.decode(&code.code, &interface, table.as_ref());
    let unknown_instructions = decoded
        .instructions
        .iter()
        .filter(|instr| matches!(instr.kind, InstrKind::Unknown))
        .count();
    let networks = table.as_ref().map(|t| t.code_lengths.len());
    let mut out = BTreeSet::new();
    for instr in &decoded.instructions {
        let target = match &instr.kind {
            InstrKind::Call(call) => match &call.target {
                CallTarget::Block { kind, number }
                | CallTarget::Instance { kind, number, .. }
                | CallTarget::Formal { kind, number, .. } => Some((*kind, *number)),
                CallTarget::Local(name) => {
                    let name = name.trim_start_matches('#');
                    interface
                        .declarations()
                        .iter()
                        .position(|d| d.name == name)
                        .and_then(|index| {
                            interface
                                .multi_instance_of(index)
                                .map(|m| (m.block.kind, m.block.number))
                        })
                }
            },
            InstrKind::BlockCall { block, .. } => operand_block(block),
            InstrKind::Op { .. } | InstrKind::Unknown => None,
        };
        if let Some((kind, number)) = target {
            out.insert(format!("{kind}{number}"));
        }
    }
    CodeFacts {
        calls: out.into_iter().collect(),
        unknown_instructions,
        networks,
    }
}

fn db_has_fields(interface: &sclbench_mc7::Interface) -> bool {
    const FIELDS: [&str; 4] = ["PASS_ON", "ACK_NEC", "ACK_REI", "IPAR_EN"];
    FIELDS.iter().all(|name| {
        interface
            .declarations()
            .iter()
            .any(|d| d.section.is_formal() && d.name.eq_ignore_ascii_case(name))
    })
}

fn field_values(text: &str) -> [Option<String>; 4] {
    const FIELDS: [&str; 4] = ["PASS_ON", "ACK_NEC", "ACK_REI", "IPAR_EN"];
    let mut out: [Option<String>; 4] = [None, None, None, None];
    for line in text.lines() {
        let line = line.trim();
        for (slot, name) in out.iter_mut().zip(FIELDS) {
            if let Some(rest) = line.strip_prefix(name)
                && let Some(value) = rest.trim_start().strip_prefix(":=")
            {
                *slot = Some(value.trim().trim_end_matches(';').trim().to_owned());
            }
        }
    }
    out
}

/// Decode every code block once for call targets, unknown instructions and
/// network counts, and record who calls each failsafe block.
fn collect_code_facts(
    blocks: &[Block],
    selection: &Selection<'_>,
    failsafe_set: &BTreeSet<String>,
) -> (
    BTreeMap<String, CodeFacts>,
    BTreeMap<String, BTreeSet<String>>,
) {
    let mut facts_by = BTreeMap::new();
    let mut called_by: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for b in blocks {
        if !matches!(b.kind, BlockType::Ob | BlockType::Fc | BlockType::Fb) {
            continue;
        }
        let caller = block_label(b);
        let facts = code_facts(b, selection);
        for target in &facts.calls {
            if failsafe_set.contains(target) && *target != caller {
                called_by
                    .entry(target.clone())
                    .or_default()
                    .insert(caller.clone());
            }
        }
        facts_by.insert(caller, facts);
    }
    (facts_by, called_by)
}

fn driver_fbs(blocks: &[Block], selection: &Selection<'_>) -> BTreeSet<u32> {
    let mut out = BTreeSet::new();
    for b in blocks {
        if b.kind != BlockType::Fb {
            continue;
        }
        let Some(code) = code_subblock(b) else {
            continue;
        };
        let interface = selection.interface(b, code);
        if db_has_fields(&interface) {
            out.insert(b.number);
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn block_report(
    b: &Block,
    group: &str,
    selection: &Selection<'_>,
    symbols: &SymbolTable,
    annotations: &Annotations,
    facts_by: &BTreeMap<String, CodeFacts>,
    called_by: &BTreeMap<String, BTreeSet<String>>,
    library_set: &BTreeSet<String>,
) -> BlockReport {
    let label = block_label(b);
    let author = field(&b.author);
    let protected = is_protected(b);
    let attribute_0x40 = has_attribute_0x40(b);
    let mut statuses = Vec::new();
    if protected {
        statuses.push("KNOW_HOW_PROTECT".to_owned());
    }
    let mut text = None;
    if matches!(
        b.kind,
        BlockType::Fb | BlockType::Fc | BlockType::Ob | BlockType::Db
    ) {
        match super::super::stl::render(b, selection, annotations) {
            Ok(rendered) => text = Some(rendered),
            Err(error) => statuses.push(format!("code does not decode: {}", error.message())),
        }
    } else {
        statuses.push("no text for this block kind".to_owned());
    }
    if !b.problems.is_empty() {
        statuses.push("damaged block record".to_owned());
    }
    let facts = facts_by.get(&label);
    let networks = facts
        .and_then(|f| f.networks)
        .unwrap_or_else(|| text.as_deref().map(count_networks).unwrap_or(0));
    let unknown_instructions = facts.map(|f| f.unknown_instructions).unwrap_or(0);
    let calls_library = facts
        .map(|f| {
            f.calls
                .iter()
                .filter(|target| library_set.contains(*target))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let callers = called_by
        .get(&label)
        .map(|s| s.iter().cloned().collect())
        .unwrap_or_default();
    BlockReport {
        block: label,
        kind: b.kind.to_string(),
        number: b.number,
        symbol: symbols
            .name_of(&format!("{} {}", b.kind, b.number))
            .map(str::to_owned),
        group: group.to_owned(),
        language: b.language.code(),
        author,
        family: field(&b.family),
        name: field(&b.name),
        version: field(&b.version),
        title: title_of(b),
        networks,
        unknown_instructions,
        calls_library,
        called_by: callers,
        protected,
        attribute_0x40,
        siemens_author: siemens_author(b),
        status: (!statuses.is_empty()).then(|| statuses.join("; ")),
        text,
    }
}

/// F-I/O rows: generated DBs whose interface is an instance of an FB whose
/// interface carries the four F-I/O driver parameters.
fn fio_table(blocks: &[Block], reports: &[BlockReport], driver_fbs: &BTreeSet<u32>) -> FioTable {
    let mut rows = Vec::new();
    for r in reports {
        if r.group != "generated" || r.kind != "DB" {
            continue;
        }
        let Some(b) = blocks.iter().find(|b| block_label(b) == r.block) else {
            continue;
        };
        let Some(code) = code_subblock(b) else {
            continue;
        };
        let Some(DbOrigin::Fb(fb)) = db_origin(&code.interface) else {
            continue;
        };
        if !driver_fbs.contains(&u32::from(fb)) {
            continue;
        }
        let values = r
            .text
            .as_deref()
            .map(field_values)
            .unwrap_or([None, None, None, None]);
        let [pass_on, ack_nec, ack_rei, ipar_en] = values;
        rows.push(FioRow {
            db: r.block.clone(),
            symbol: r.symbol.clone(),
            name: r.name.clone(),
            family: r.family.clone(),
            pass_on,
            ack_nec,
            ack_rei,
            ipar_en,
        });
    }
    if rows.is_empty() {
        FioTable {
            rows,
            note: Some(no_fio_note()),
        }
    } else {
        FioTable { rows, note: None }
    }
}

fn build_report(
    blocks: &[Block],
    selection: &Selection<'_>,
    symbols: &SymbolTable,
    annotations: &Annotations,
) -> Report {
    let mut failsafe: Vec<(&Block, &'static str)> = blocks
        .iter()
        .filter(|b| failsafe_language(b))
        .map(|b| (b, classify(b, blocks)))
        .collect();
    failsafe.sort_by_key(|(b, group)| (group_rank(group), b.kind.code(), b.number));
    let mut counts = empty_counts();
    for (_, group) in &failsafe {
        *counts.entry((*group).to_owned()).or_default() += 1;
    }
    let group_of: BTreeMap<String, &'static str> = failsafe
        .iter()
        .map(|(b, group)| (block_label(b), *group))
        .collect();
    let failsafe_set: BTreeSet<String> = group_of.keys().cloned().collect();
    let library_set: BTreeSet<String> = group_of
        .iter()
        .filter(|(_, g)| **g == "siemens_library")
        .map(|(label, _)| label.clone())
        .collect();
    let (facts_by, called_by) = collect_code_facts(blocks, selection, &failsafe_set);
    let drivers = driver_fbs(blocks, selection);
    let reports: Vec<BlockReport> = failsafe
        .iter()
        .map(|(b, group)| {
            block_report(
                b,
                group,
                selection,
                symbols,
                annotations,
                &facts_by,
                &called_by,
                &library_set,
            )
        })
        .collect();
    let f_io = fio_table(blocks, &reports, &drivers);
    Report {
        total: reports.len(),
        counts,
        blocks: reports,
        f_io,
    }
}

pub(crate) fn protection_line(attribute_0x40: usize, total: usize) -> String {
    format!(
        "the protection attribute is set on {attribute_0x40} of {total} blocks; the safety compiler sets it too"
    )
}

pub(crate) fn total_unknown_instructions(report: &Report) -> usize {
    report
        .blocks
        .iter()
        .map(|r| r.unknown_instructions)
        .sum::<usize>()
}

fn block_line(r: &BlockReport) -> String {
    let symbol = r.symbol.as_deref().unwrap_or("");
    let calls = if r.calls_library.is_empty() {
        "-".to_owned()
    } else {
        r.calls_library.join(",")
    };
    let callers = if r.called_by.is_empty() {
        "-".to_owned()
    } else {
        r.called_by.join(",")
    };
    let author = if r.author.is_empty() { "-" } else { &r.author };
    let title = r.title.replace(['\n', '\r'], " ");
    let mut line = format!(
        "{}\t{}\tsymbol={}\tlanguage={}\tauthor={}\ttitle={}\tnetworks={}\tunknown_instructions={}\tcalls_library={}\tcalled_by={}",
        r.block,
        group_label(&r.group),
        symbol,
        r.language,
        author,
        title,
        r.networks,
        r.unknown_instructions,
        calls,
        callers
    );
    if let Some(status) = &r.status {
        line.push_str(&format!("\tstatus={status}"));
    }
    line
}

pub(crate) fn print_text(report: &Report, all: bool) -> Result<(), Failure> {
    if report.total == 0 {
        outln!("no failsafe blocks")?;
        return Ok(());
    }
    outln!("{NOT_VERIFIED}")?;
    outln!(
        "unknown instructions: {} in {} blocks",
        total_unknown_instructions(report),
        report.total
    )?;
    outln!("failsafe blocks: {}", report.total)?;
    for (key, label) in GROUPS {
        let n = report.counts.get(key).copied().unwrap_or(0);
        outln!("  {label}: {n}")?;
    }
    outln!("total: {}", report.total)?;
    let attr = report.blocks.iter().filter(|r| r.attribute_0x40).count();
    if attr > 0 {
        outln!("{}", protection_line(attr, report.total))?;
    }
    if report.counts.get("unknown").copied().unwrap_or(0) > 0 {
        outln!("{UNKNOWN_NOTE}")?;
    }
    for r in &report.blocks {
        let detailed = all || matches!(r.group.as_str(), "user_logic" | "user_f_db" | "unknown");
        if detailed {
            outln!("{}", block_line(r))?;
        }
    }
    if !all {
        for (key, label) in [
            ("siemens_library", "Siemens library"),
            ("generated", "made by the safety compiler"),
        ] {
            let names: Vec<&str> = report
                .blocks
                .iter()
                .filter(|r| r.group == key)
                .map(|r| r.block.as_str())
                .collect();
            outln!("{label}: {}", names.join(", "))?;
        }
    }
    Ok(())
}
