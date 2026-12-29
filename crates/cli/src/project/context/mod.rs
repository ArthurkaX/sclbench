//! `sclbench context`: what an agent reads before naming a block's
//! variables, in one call: the variables with the names shown and the
//! proposals waiting, the code (lifted SCL, or STL when the block does not
//! lift), and every call of the block with its instance and actuals.

pub mod addr;
pub mod context_filter;
pub mod grep;
pub(in crate::project) mod use_groups;
use self::use_groups::printed;
use super::{
    context_filter::{Filter, Section, Selected, Shown, stl_networks},
    core::ob_start::{self, StartInfo},
    db::set_values::SetValues,
    view::{
        ActualsFrom, BlockEntry, CallSite, Header, NameRow, NameStatus, ProgramView, ProjectView,
        Status, SymbolFacts, SymbolUse, UseLine, Variable,
    },
};
use crate::exit::Failure;
use sclbench_s7p::BlockType;
use std::path::Path;

#[derive(Debug, serde::Serialize)]
struct Context {
    program: String,
    block: String,
    /// `scl` when lifted, `stl` otherwise.
    code_kind: &'static str,
    header: Header,
    /// Why an SCL block does not lift, when it does not.
    refusal: Option<String>,
    code: String,
    /// With `--var` or `--lines`: the selected lines of the code, instead
    /// of `code`.
    #[serde(skip_serializing_if = "Option::is_none")]
    code_lines: Option<Vec<CodeLine>>,
    /// With `--networks`: how many STL networks the block has in all.
    #[serde(skip_serializing_if = "Option::is_none")]
    networks_total: Option<usize>,
    /// With `--lines`: how many lines the code has in all.
    #[serde(skip_serializing_if = "Option::is_none")]
    code_total_lines: Option<usize>,
    variables: Vec<Commented>,
    /// For an OB: the standard names of its start information over its
    /// TEMPs, as evidence.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    start_info: Vec<StartInfo>,
    callers: Vec<CallSite>,
    /// What the callers pass to each formal with members.
    passed: Vec<Passed>,
    /// For a DB: where each block using it uses it.
    uses: Vec<SymbolUse>,
    /// For a DB: its values set apart from its declarations.
    #[serde(skip_serializing_if = "Option::is_none")]
    values: Option<SetValues>,
    /// For an FB: its instance DBs and where other blocks use them.
    instances: Vec<Instance>,
    proposed: Vec<Proposal>,
    /// WinCC flexible panel evidence at the addresses the block uses.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    hmi: Vec<crate::hmi::context::ContextHit>,
    #[serde(skip_serializing_if = "is_zero")]
    hmi_left_out: usize,
    #[serde(skip_serializing_if = "is_zero")]
    hmi_differences_left_out: usize,
    #[serde(skip)]
    kind: BlockType,
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}

/// A line of the code, numbered from 1 as the whole code prints.
#[derive(Debug, serde::Serialize)]
struct CodeLine {
    line: usize,
    text: String,
}

/// A variable with the layer's comment on it.
#[derive(Debug, serde::Serialize)]
struct Commented {
    #[serde(flatten)]
    variable: Variable,
    #[serde(skip_serializing_if = "String::is_empty")]
    comment: String,
}

/// An instance DB of the block and where each block using it uses it:
/// an FB without parameters is known by what others read and write there.
#[derive(Debug, serde::Serialize)]
struct Instance {
    db: String,
    header: Header,
    uses: Vec<SymbolUse>,
    /// Its values set apart from the FB's declarations: what the program
    /// or the DB editor put there.
    #[serde(skip_serializing_if = "Option::is_none")]
    values: Option<SetValues>,
}

/// What a caller passes to a formal with members (a STRUCT, a UDT, an
/// ARRAY OF STRUCT): the formal's members are the actual's, by position.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
struct Passed {
    formal: String,
    caller: String,
    /// The caller's variable or the DB member passed: `STAT3.STAT5`.
    actual: String,
    /// Where a static of the caller lives: its FB's instance DBs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    dbs: Vec<String>,
}

#[derive(Debug, serde::Serialize)]
struct Proposal {
    id: i64,
    var: String,
    name: String,
    why: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    comment: String,
}

/// What `context` is asked for.
#[derive(Debug, Clone, Copy)]
pub struct Ask<'a> {
    pub folder: Option<&'a str>,
    pub json: bool,
    /// The proposals waiting shown in the code and variables as if accepted.
    pub proposed: bool,
}

/// The project under its accepted names, or with the proposals too.
pub(crate) fn open(path: &Path, proposed: bool) -> Result<ProjectView, Failure> {
    match proposed {
        true => ProjectView::open_proposed(path),
        false => ProjectView::open(path),
    }
    .map_err(Failure::input)
}

/// `sclbench context plant.sclb FB10`: everything an agent reads before
/// naming the block's variables, or the part `filter` asks for.
pub fn run(path: &Path, block: &str, ask: Ask<'_>, filter: &Filter) -> Result<(), Failure> {
    let project = open(path, ask.proposed)?;
    let program = program(&project, ask.folder)?;
    let (mut context, roots) = gather(path, &project, program, block)?;
    let selected = match filter.vars.is_empty() {
        true => None,
        false => Some(selection(&context, program, &filter.vars).map_err(Failure::input)?),
    };
    narrow(&mut context, filter, selected.as_ref(), &|db: &str| {
        roots
            .get(db)
            .cloned()
            .unwrap_or_else(|| vec![db.to_owned()])
    })
    .map_err(Failure::input)?;
    if ask.json {
        let text = serde_json::to_string(&context).map_err(|e| Failure::input(e.to_string()))?;
        return outln!("{text}");
    }
    let mut out = Vec::new();
    if ask.proposed {
        out.push("note\tthe proposals waiting are shown as if accepted".to_owned());
    }
    print(&context, filter, &mut out);
    for line in out {
        outln!("{line}")?;
    }
    Ok(())
}

/// What `context --json` prints for `block`, as a value: the request
/// `sclbench name` puts to a model.
pub(crate) fn block_value(
    path: &Path,
    project: &ProjectView,
    program: &ProgramView,
    block: &str,
) -> Result<serde_json::Value, Failure> {
    let (context, _) = gather(path, project, program, block)?;
    serde_json::to_value(&context).map_err(|e| Failure::input(e.to_string()))
}

/// The same as `context plant.sclb SYMBOLS M10.3 --json` for a symbol the
/// caller found already (`overlaps` are left out: a group of symbols asks
/// for many).
pub(crate) fn symbol_value(
    program: &ProgramView,
    symbol: super::globals::Symbol,
    uses: Vec<SymbolUse>,
    proposed: &[NameRow],
) -> Result<serde_json::Value, Failure> {
    let key = symbol.variable.var.clone();
    let proposed = proposals(proposed, program.id(), super::core::naming::SYMBOLS)
        .into_iter()
        .filter(|p| p.var == key)
        .collect();
    let context = SymbolContext {
        program: program.id().to_owned(),
        symbol,
        uses,
        proposed,
        overlaps: Vec::new(),
        hmi: Vec::new(),
        hmi_left_out: 0,
        hmi_differences_left_out: 0,
    };
    serde_json::to_value(&context).map_err(|e| Failure::input(e.to_string()))
}

/// Everything `context` knows of `block`.
fn gather(
    path: &Path,
    project: &ProjectView,
    program: &ProgramView,
    block: &str,
) -> Result<(Context, std::collections::BTreeMap<String, Vec<String>>), Failure> {
    let block = block.trim().to_ascii_uppercase();
    let entry = program
        .entry(&block)
        .ok_or_else(|| Failure::input(format!("{block}: no such block")))?;
    let BlockCode {
        kind: code_kind,
        refusal,
        text: code,
    } = code_of(program, entry)?;
    let facts = program.context_facts(entry);
    let start_info = facts.start_info;
    let code = match start_info.is_empty() {
        true => code,
        false => ob_start::annotate(&code, &start_info),
    };
    let proposed = match project.keeps_names() {
        true => project
            .names(NameStatus::Proposed)
            .map_err(Failure::input)?,
        false => Vec::new(),
    };
    // a DB's values say little about its members' names, its uses and the
    // values set apart from the declarations more
    let (code, uses, values) = match entry.kind {
        BlockType::Db => {
            let (uses, values) = facts.db.map(|db| (db.uses, db.values)).unwrap_or_default();
            (declaration_only(&code, path, &block), uses, values)
        }
        _ => (code, Vec::new(), None),
    };
    let instances = facts
        .instances
        .into_iter()
        .map(|db| Instance {
            header: program.header(&db.db).unwrap_or_default(),
            uses: db.uses,
            values: db.values,
            db: db.db,
        })
        .collect();
    let variables = program.variables(&block).unwrap_or_default();
    let callers = program.callers(&block);
    let hmi = crate::hmi::context::block(path, program, &block, crate::hmi::context::CAP)?;
    Ok((
        Context {
            program: program.id().to_owned(),
            passed: passed(program, &variables, &callers, &facts.instance_dbs),
            variables: variables
                .into_iter()
                .map(|variable| Commented {
                    comment: program.comment(&block, &variable.var).to_owned(),
                    variable,
                })
                .collect(),
            uses,
            values,
            instances,
            start_info,
            callers,
            proposed: proposals(&proposed, program.id(), &block),
            header: program.header(&block).unwrap_or_default(),
            block,
            code_kind,
            refusal,
            code,
            code_lines: None,
            networks_total: None,
            code_total_lines: None,
            hmi: hmi.lines,
            hmi_left_out: hmi.left_out,
            hmi_differences_left_out: hmi.differences_left_out,
            kind: entry.kind,
        },
        facts.roots,
    ))
}

struct BlockCode {
    kind: &'static str,
    refusal: Option<String>,
    text: String,
}

/// The block's code: `scl` lifted, else `stl` with why it does not lift.
fn code_of(program: &ProgramView, entry: &BlockEntry) -> Result<BlockCode, Failure> {
    match program.lift(entry) {
        Status::Lifted(source) => Ok(BlockCode {
            kind: "scl",
            refusal: None,
            text: source,
        }),
        status => {
            let text = program.stl(&entry.name).map_err(Failure::input)?;
            let refusal = match status {
                Status::Unsupported(why) => Some(why),
                _ => None,
            };
            Ok(BlockCode {
                kind: "stl",
                refusal,
                text: format!("{}\n\n{}", text.declarations, text.code),
            })
        }
    }
}

/// `c` cut to what `filter` asks for: the sections left out emptied, and
/// with `--var`, `--networks` or `--lines` the code narrowed to what was
/// asked for.
fn narrow(
    c: &mut Context,
    filter: &Filter,
    sel: Option<&Selected>,
    roots_of: &dyn Fn(&str) -> Vec<String>,
) -> Result<(), String> {
    if !filter.shows(Section::Hmi) {
        c.hmi.clear();
        c.hmi_left_out = 0;
        c.hmi_differences_left_out = 0;
    }
    if !filter.shows(Section::Header) {
        c.header = Header::default();
        c.refusal = None;
    }
    match (filter.shows(Section::Vars), sel) {
        (false, _) => c.variables.clear(),
        (true, Some(sel)) => c.variables.retain(|v| sel.contains(&v.variable.var)),
        (true, None) => {}
    }
    match (filter.shows(Section::Proposed), sel) {
        (false, _) => c.proposed.clear(),
        (true, Some(sel)) => c.proposed.retain(|p| sel.contains(&p.var)),
        (true, None) => {}
    }
    narrow_callers(&mut c.callers, filter, sel);
    match (filter.shows(Section::Passed), sel) {
        (false, _) => c.passed.clear(),
        (true, Some(sel)) => c.passed.retain(|p| sel.covers_formal(&p.formal)),
        (true, None) => {}
    }
    narrow_uses(&mut c.uses, filter, sel, &roots_of(&c.block));
    narrow_values(&mut c.values, filter, sel);
    let instances = [Section::Instances, Section::Uses, Section::Values];
    if !instances.iter().any(|&s| filter.shows(s)) {
        c.instances.clear();
    }
    for instance in &mut c.instances {
        let roots = roots_of(&instance.db);
        narrow_uses(&mut instance.uses, filter, sel, &roots);
        narrow_values(&mut instance.values, filter, sel);
    }
    narrow_code(c, filter, sel)
}

/// The variables `asked` selects among the block's, an instance DB's among
/// its FB's (its members are the FB's variables).
fn selection(c: &Context, program: &ProgramView, asked: &[String]) -> Result<Selected, String> {
    let mut variables: Vec<Variable> = c.variables.iter().map(|v| v.variable.clone()).collect();
    let fb = c
        .block
        .strip_prefix("DB")
        .and_then(|n| n.parse().ok())
        .and_then(|db| program.instance_fb(db));
    if let Some(fb) = fb.filter(|_| variables.is_empty()) {
        variables = program.variables(&format!("FB{fb}")).unwrap_or_default();
    }
    Selected::of(&variables, asked, &c.block)
}

/// The calls kept for the caller lines or their use lines; with `--var`
/// only the actuals of the variables asked for and the uses naming them.
fn narrow_callers(callers: &mut Vec<CallSite>, filter: &Filter, sel: Option<&Selected>) {
    if !filter.shows(Section::Callers) && !filter.shows(Section::Uses) {
        callers.clear();
    }
    for call in callers.iter_mut() {
        if !filter.shows(Section::Uses) {
            call.uses.clear();
        }
        let Some(sel) = sel else {
            continue;
        };
        // the caller names the instance as its lifted code does
        let roots: Vec<String> = call
            .instance
            .iter()
            .map(|i| i.trim_start_matches('#').to_owned())
            .collect();
        call.uses.retain(|u| sel.named_in(&u.line, Some(&roots)));
        if let Some(args) = &mut call.args {
            let before = args.len();
            args.retain(|a| sel.covers_formal(&a.formal));
            call.left_out = before - args.len();
        }
    }
}

/// The uses of a DB named `roots` in lifted SCL, with `--var` only the
/// lines naming the variables asked for.
fn narrow_uses(
    uses: &mut Vec<SymbolUse>,
    filter: &Filter,
    sel: Option<&Selected>,
    roots: &[String],
) {
    if !filter.shows(Section::Uses) {
        uses.clear();
        return;
    }
    let Some(sel) = sel else {
        return;
    };
    for u in uses.iter_mut() {
        if let Some(lines) = &mut u.lines {
            lines.retain(|l| sel.named_in(&l.line, Some(roots)));
        }
        u.stl.retain(|l| sel.named_in(l, Some(roots)));
    }
    uses.retain(|u| {
        u.lines
            .as_ref()
            .map_or(!u.stl.is_empty(), |l| !l.is_empty())
    });
}

fn narrow_values(values: &mut Option<SetValues>, filter: &Filter, sel: Option<&Selected>) {
    if !filter.shows(Section::Values) {
        *values = None;
    }
    if let (Some(sel), Some(set)) = (sel, values.as_mut()) {
        set.values
            .retain(|v| sel.covers_value(&v.path) || sel.covers_value(&v.shown));
    }
}

/// With `--networks`, the selected STL `NETWORK` sections; with `--lines`,
/// the selected code lines numbered from 1; with `--var`, the lines of the
/// code naming the variables, numbered. A DB's declaration names a member
/// by its last name only, so `--var` leaves it out (the var lines give
/// each member's type).
fn narrow_code(c: &mut Context, filter: &Filter, sel: Option<&Selected>) -> Result<(), String> {
    if !filter.shows(Section::Code) {
        c.code.clear();
        return Ok(());
    }
    if let Some(ranges) = &filter.networks {
        let nets = stl_networks(&c.code);
        if nets.is_empty() {
            return Err(format!(
                "{}: no STL NETWORK sections (this block is {}; use --lines to page its code)",
                c.block, c.code_kind
            ));
        }
        let total = nets.len();
        let chosen: Vec<String> = nets
            .iter()
            .enumerate()
            .filter(|(i, _)| ranges.contains(i + 1))
            .map(|(i, text)| format!("// network {}\n{text}", i + 1))
            .collect();
        if chosen.is_empty() {
            return Err(format!(
                "{} has {total} network(s) (requested {})",
                c.block,
                ranges.spec()
            ));
        }
        c.networks_total = Some(total);
        c.code = chosen.join("\n");
        return Ok(());
    }
    if let Some(ranges) = &filter.lines {
        let all: Vec<&str> = c.code.lines().collect();
        let total = all.len();
        let chosen: Vec<CodeLine> = all
            .into_iter()
            .enumerate()
            .filter(|(i, _)| ranges.contains(i + 1))
            .map(|(i, text)| CodeLine {
                line: i + 1,
                text: text.to_owned(),
            })
            .collect();
        if chosen.is_empty() {
            return Err(format!(
                "{} has {total} code line(s) (requested {})",
                c.block,
                ranges.spec()
            ));
        }
        c.code_total_lines = Some(total);
        c.code_lines = Some(chosen);
        c.code.clear();
        return Ok(());
    }
    let Some(sel) = sel else {
        return Ok(());
    };
    let lines = match c.kind {
        BlockType::Db => Vec::new(),
        _ => c
            .code
            .lines()
            .enumerate()
            .filter(|(_, text)| sel.named_in(text, None))
            .map(|(n, text)| CodeLine {
                line: n + 1,
                text: text.to_owned(),
            })
            .collect(),
    };
    c.code_lines = Some(lines);
    c.code.clear();
    Ok(())
}

#[derive(Debug, serde::Serialize)]
struct SymbolContext {
    program: String,
    symbol: super::globals::Symbol,
    uses: Vec<super::view::SymbolUse>,
    proposed: Vec<Proposal>,
    /// Other operands in use whose bytes or bits intersect this one's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    overlaps: Vec<Overlap>,
    /// WinCC flexible panel evidence at the symbol's address.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    hmi: Vec<crate::hmi::context::ContextHit>,
    #[serde(skip_serializing_if = "is_zero")]
    hmi_left_out: usize,
    #[serde(skip_serializing_if = "is_zero")]
    hmi_differences_left_out: usize,
}

/// An operand sharing bytes or bits with the symbol asked about, with its
/// name, its proposals and the blocks using it: code naming it reaches
/// the symbol too.
#[derive(Debug, serde::Serialize)]
struct Overlap {
    var: String,
    #[serde(rename = "type")]
    ty: String,
    name: String,
    relation: super::names::symbol_overlap::Relation,
    /// `FC69 (3)`: the blocks using it and how often.
    users: Vec<super::globals::User>,
    proposed: Vec<Proposal>,
}

fn overlaps(
    program: &ProgramView,
    found: Vec<(
        super::globals::Symbol,
        super::names::symbol_overlap::Relation,
    )>,
    proposed: &[NameRow],
    shown: bool,
) -> Vec<Overlap> {
    found
        .into_iter()
        .map(|(symbol, relation)| Overlap {
            proposed: match shown {
                true => proposals(proposed, program.id(), super::core::naming::SYMBOLS)
                    .into_iter()
                    .filter(|p| p.var == symbol.variable.var)
                    .collect(),
                false => Vec::new(),
            },
            var: symbol.variable.var,
            ty: symbol.variable.ty,
            name: symbol.variable.name,
            relation,
            users: symbol.users,
        })
        .collect()
}

/// `overlap M 104.0 BOOL RecSilo1CipAct inside FC69 (3)`, then a
/// `proposed` line per proposal waiting for it.
fn print_overlap(o: &Overlap, out: &mut Vec<String>) {
    let users: Vec<String> = o
        .users
        .iter()
        .map(|u| format!("{} ({})", u.block, u.times))
        .collect();
    out.push(format!(
        "overlap\t{}\t{}\t{}\t{}\t{}",
        o.var,
        o.ty,
        o.name,
        o.relation.word(),
        users.join(", ")
    ));
    for p in &o.proposed {
        out.push(format!(
            "overlap-proposed\t{}\t#{}\t{}",
            o.var, p.id, p.name
        ));
    }
}

/// `context plant.sclb SYMBOLS M10.3`: the symbol, the proposals for it and
/// where each block using it uses it; `--only` keeps the symbol line.
pub fn symbol(
    path: &Path,
    block: &str,
    var: &str,
    ask: Ask<'_>,
    filter: &Filter,
) -> Result<(), Failure> {
    if !block
        .trim()
        .eq_ignore_ascii_case(super::core::naming::SYMBOLS)
    {
        return Err(Failure::input(format!(
            "{block} {var}: a second argument names a symbol, after SYMBOLS"
        )));
    }
    if !filter.vars.is_empty() {
        return Err(Failure::input(
            "--var selects variables of a block; a symbol has none",
        ));
    }
    if filter.networks.is_some() {
        return Err(Failure::input(
            "--networks selects STL networks of a block; a symbol has none",
        ));
    }
    if filter.lines.is_some() {
        return Err(Failure::input(
            "--lines pages a block's code; a symbol has none",
        ));
    }
    let project = open(path, ask.proposed)?;
    let program = program(&project, ask.folder)?;
    let SymbolFacts {
        symbol,
        mut uses,
        overlaps: found,
    } = program
        .symbol_facts(var)
        .ok_or_else(|| Failure::input(format!("{var}: no such symbol")))?;
    let proposed = match project.keeps_names() && filter.shows(Section::Proposed) {
        true => project
            .names(NameStatus::Proposed)
            .map_err(Failure::input)?,
        false => Vec::new(),
    };
    let mut overlaps = overlaps(program, found, &proposed, filter.shows(Section::Proposed));
    let proposed = proposals(&proposed, program.id(), super::core::naming::SYMBOLS)
        .into_iter()
        .filter(|p| p.var == symbol.variable.var)
        .collect();
    if !filter.shows(Section::Uses) {
        uses.clear();
        overlaps.clear();
    }
    let hmi = match filter.shows(Section::Hmi) {
        true => crate::hmi::context::symbol(
            path,
            program,
            &symbol.variable.var,
            crate::hmi::context::CAP,
        )?,
        false => crate::hmi::context::ContextHits::empty(),
    };
    let context = SymbolContext {
        program: program.id().to_owned(),
        symbol,
        uses,
        proposed,
        overlaps,
        hmi: hmi.lines,
        hmi_left_out: hmi.left_out,
        hmi_differences_left_out: hmi.differences_left_out,
    };
    if ask.json {
        let text = serde_json::to_string(&context).map_err(|e| Failure::input(e.to_string()))?;
        return outln!("{text}");
    }
    let mut out = Vec::new();
    if ask.proposed {
        out.push("note\tthe proposals waiting are shown as if accepted".to_owned());
    }
    print_symbol(&context, &mut out);
    print_hmi(
        &context.hmi,
        context.hmi_left_out,
        context.hmi_differences_left_out,
        &mut out,
    );
    for line in out {
        outln!("{line}")?;
    }
    Ok(())
}

/// Tab-separated records: the symbol, the proposals, one `use` line per
/// statement of a lifted block and one `stl` line per block that does not
/// lift.
fn print_symbol(c: &SymbolContext, out: &mut Vec<String>) {
    let v = &c.symbol.variable;
    let mut line = format!("symbol\t{}\t{}\t{}\t{}", c.program, v.var, v.ty, v.name);
    if v.name != v.declared {
        line += &format!("\t(was {})", v.declared);
    }
    if let Some(note) = super::globals::stored_note(&c.symbol) {
        line += &format!("\t({note})");
    }
    if !c.symbol.comment.is_empty() {
        line += &format!("\t// {}", c.symbol.comment);
    }
    out.push(line);
    print_proposed(&c.proposed, out);
    for overlap in &c.overlaps {
        print_overlap(overlap, out);
    }
    print_uses(&c.uses, &mut Seen::default(), out);
}

fn print_proposed(proposed: &[Proposal], out: &mut Vec<String>) {
    for p in proposed {
        let mut line = format!("proposed\t#{}\t{}\t{}\t{}", p.id, p.var, p.name, p.why);
        if !p.comment.is_empty() {
            line += &format!("\t// {}", p.comment);
        }
        out.push(line);
    }
}

/// The `use` lines printed, by block, line and the control flow around
/// it: a statement using several instances of a block, or one instance
/// twice, is printed once; the same statement in another branch is
/// another use.
#[derive(Default)]
struct Seen(std::collections::HashSet<(String, UseLine)>);

impl Seen {
    /// Whether `line` of `block` is to be printed: not printed before.
    fn first(&mut self, block: &str, line: &UseLine) -> bool {
        self.0.insert((block.to_owned(), line.clone()))
    }
}

/// The `use` lines of each lifted block, grouped under `within` lines
/// ([`printed`]); for a block that does not lift, one `stl` line, then
/// its STL lines naming the symbol.
fn print_uses(uses: &[SymbolUse], seen: &mut Seen, out: &mut Vec<String>) {
    for u in uses {
        match &u.lines {
            Some(lines) => {
                let fresh: Vec<&UseLine> = lines
                    .iter()
                    .filter(|line| seen.first(&u.block, line))
                    .collect();
                out.extend(printed(&u.block, &format!("use\t{}\t", u.block), &fresh));
            }
            None => {
                out.push(format!(
                    "stl\t{}\t×{}\t(does not lift: `sclbench context <path> {}`)",
                    u.block, u.times, u.block
                ));
                for line in &u.stl {
                    out.push(format!("stl\t{}\t{line}", u.block));
                }
            }
        }
    }
}

/// The `value` lines of DB `db`: each value set apart from the
/// declarations, its positional path, the name shown when it differs, and
/// the value; at most `shown`, then a count of the rest.
fn print_values(db: &str, values: Option<&SetValues>, shown: Shown, out: &mut Vec<String>) {
    let Some(set) = values else {
        return;
    };
    if !set.initial_known && !set.values.is_empty() {
        out.push(format!(
            "value\t{db}\t-\t(the declarations' initial values unread: compared with the types' defaults)"
        ));
    }
    for v in set.values.iter().take(shown.limit()) {
        match v.shown == v.path {
            true => out.push(format!("value\t{db}\t{}\t{}", v.path, v.value)),
            false => out.push(format!(
                "value\t{db}\t{} ({})\t{}",
                v.path, v.shown, v.value
            )),
        }
    }
    let more = set.values.len().saturating_sub(shown.limit());
    if more > 0 {
        out.push(format!(
            "value\t{db}\t… {more} more\t(all of them: --values all)"
        ));
    }
}

/// A DB's source up to `BEGIN`, its values left out: the ones set apart
/// from the declarations are the `value` lines.
fn declaration_only(code: &str, path: &Path, block: &str) -> String {
    match code.split_once("\nBEGIN\n") {
        Some((declaration, _)) => format!(
            "{declaration}\nBEGIN\n   // the values other than the declared start: the value lines; all: sclbench project stl {} {block}\nEND_DATA_BLOCK",
            path.display()
        ),
        None => code.to_owned(),
    }
}

pub(in crate::project) fn program<'a>(
    project: &'a ProjectView,
    folder: Option<&str>,
) -> Result<&'a ProgramView, Failure> {
    match folder {
        Some(folder) => project
            .programs
            .iter()
            .find(|p| p.is_folder(folder))
            .ok_or_else(|| Failure::input(format!("folder {folder} not found"))),
        None => match project.programs.as_slice() {
            [only] => Ok(only),
            [] => Err(Failure::input("the project has no block folder")),
            _ => {
                let nonempty: Vec<_> = project
                    .programs
                    .iter()
                    .filter(|p| p.entries().next().is_some())
                    .collect();
                match nonempty.as_slice() {
                    [only] => Ok(*only),
                    _ => Err(Failure::input(
                        "the project has several block folders: give --folder (see `project folders`)",
                    )),
                }
            }
        },
    }
}

fn proposals(rows: &[NameRow], program: &str, block: &str) -> Vec<Proposal> {
    rows.iter()
        .filter(|r| r.var.program == program && r.var.block == block)
        .map(|r| Proposal {
            id: r.id,
            var: r.var.var.clone(),
            name: r.name.clone(),
            why: r.why.clone(),
            comment: super::core::naming::one_line(&r.comment).unwrap_or_default(),
        })
        .collect()
}

/// Tab-separated records, then the code after a `code` line.
fn print(c: &Context, filter: &Filter, out: &mut Vec<String>) {
    out.push(format!(
        "block\t{}\t{}\t{}",
        c.program, c.block, c.code_kind
    ));
    let header = c.header.line();
    if !header.is_empty() {
        out.push(format!("header\t{header}"));
    }
    if let Some(why) = &c.refusal {
        out.push(format!("refusal\t{why}"));
    }
    out.extend(c.variables.iter().map(var_line));
    out.extend(c.start_info.iter().map(start_line));
    print_proposed(&c.proposed, out);
    let mut seen = Seen::default();
    print_callers(c, filter, &mut seen, out);
    out.extend(c.passed.iter().map(passed_line));
    print_uses(&c.uses, &mut seen, out);
    print_values(&c.block, c.values.as_ref(), filter.values, out);
    for instance in &c.instances {
        let header = instance.header.line();
        match (filter.shows(Section::Instances), header.is_empty()) {
            (false, _) => {}
            (true, true) => out.push(format!("instance\t{}", instance.db)),
            (true, false) => out.push(format!("instance\t{}\t{header}", instance.db)),
        }
        print_values(&instance.db, instance.values.as_ref(), filter.values, out);
        print_uses(&instance.uses, &mut seen, out);
    }
    print_code(c, filter, out);
    print_hmi(&c.hmi, c.hmi_left_out, c.hmi_differences_left_out, out);
}

fn print_hmi(
    hmi: &[crate::hmi::context::ContextHit],
    left_out: usize,
    differences_left_out: usize,
    out: &mut Vec<String>,
) {
    for hit in hmi {
        out.push(hit.line());
    }
    if left_out > 0 && differences_left_out > 0 {
        out.push(format!(
            "hmi\t-\t{left_out} more left out, {differences_left_out} with a difference (the full list is in the export's hmi/ folder)"
        ));
    } else if left_out > 0 {
        out.push(format!(
            "hmi\t-\t{left_out} more left out (the full list is in the export's hmi/ folder)"
        ));
    }
}

/// `start TEMP6 OB82_MDL_ADDR WORD`: what STEP 7 calls these bytes of an
/// OB's start information, no name of the project's.
fn start_line(info: &StartInfo) -> String {
    let ty = info
        .ty
        .as_deref()
        .map_or(String::new(), |ty| format!("\t{ty}"));
    format!("start\t{}\t{}{ty}", info.var, info.standard)
}

fn var_line(commented: &Commented) -> String {
    let Commented {
        variable: v,
        comment,
    } = commented;
    let mut line = format!("var\t{}\t{}\t{}\t{}", v.var, v.section, v.name, v.ty);
    if v.name != v.declared {
        line += &format!("\t(was {})", v.declared);
    }
    if let Some(formal) = &v.named_by {
        line += &format!("\t(named as {formal})");
    }
    if !comment.is_empty() {
        line += &format!("\t// {comment}");
    }
    line
}

/// The `caller` lines, each followed by the `use` lines of its instance.
fn print_callers(c: &Context, filter: &Filter, seen: &mut Seen, out: &mut Vec<String>) {
    let callable = matches!(c.kind, BlockType::Fb | BlockType::Fc);
    if filter.shows(Section::Callers) && callable && c.callers.is_empty() {
        out.push("caller\t-\t(none: no block of the program calls it)".to_owned());
    }
    for call in &c.callers {
        let instance = match (&call.instance, c.kind) {
            (Some(instance), _) => instance.as_str(),
            (None, BlockType::Fb) => "?",
            (None, _) => "-",
        };
        if filter.shows(Section::Callers) {
            out.push(caller_line(call, instance));
        }
        let fresh: Vec<&UseLine> = call
            .uses
            .iter()
            .filter(|line| seen.first(&call.caller, line))
            .collect();
        let lead = format!("use\t{}\t{instance}\t", call.caller);
        out.extend(printed(&call.caller, &lead, &fresh));
    }
}

/// What the callers pass to the formals of `variables` with members, once
/// per formal, caller and actual.
fn passed(
    program: &ProgramView,
    variables: &[Variable],
    callers: &[CallSite],
    instance_dbs: &std::collections::BTreeMap<u16, Vec<String>>,
) -> Vec<Passed> {
    let structured = |formal: &str| {
        variables.iter().find(|v| {
            matches!(v.section, "VAR_INPUT" | "VAR_OUTPUT" | "VAR_IN_OUT")
                && (v.var == formal || v.name == formal)
                && variables.iter().any(|m| m.parent() == v.var)
        })
    };
    let mut found: Vec<Passed> = Vec::new();
    for call in callers {
        for arg in call.args.iter().flatten() {
            let Some(formal) = structured(&arg.formal) else {
                continue;
            };
            let actual = match (call.from, &arg.member) {
                (ActualsFrom::Scl, Some(member)) => member.as_str(),
                _ => arg.actual.trim_start_matches('#'),
            };
            let passed = Passed {
                formal: formal.name.clone(),
                caller: call.caller.clone(),
                actual: actual.to_owned(),
                dbs: static_dbs(program, &call.caller, actual, instance_dbs),
            };
            if !found.contains(&passed) {
                found.push(passed);
            }
        }
    }
    found
}

/// The instance DBs of FB `caller` when `actual` is one of its statics;
/// none otherwise.
fn static_dbs(
    program: &ProgramView,
    caller: &str,
    actual: &str,
    instance_dbs: &std::collections::BTreeMap<u16, Vec<String>>,
) -> Vec<String> {
    let Some(fb) = caller.strip_prefix("FB").and_then(|n| n.parse().ok()) else {
        return Vec::new();
    };
    let root = actual.split(['.', '[']).next().unwrap_or(actual);
    let is_static = program.variables(caller).is_some_and(|list| {
        list.iter()
            .any(|v| v.section == "VAR" && (v.var == root || v.name == root))
    });
    match is_static {
        true => instance_dbs.get(&fb).cloned().unwrap_or_default(),
        false => Vec::new(),
    }
}

/// `caller FB20 DB15 IN0 := M12.0, …`: `…` stands for the actuals
/// `--var` left out.
fn caller_line(call: &CallSite, instance: &str) -> String {
    let times = match call.times {
        1 => String::new(),
        n => format!("\t(×{n})"),
    };
    // `#dbp = DB 12 (OB1)`: the caller's formal, and what its callers pass
    let through: Vec<String> = call
        .through
        .iter()
        .map(|t| format!("{} ({})", t.actual, t.caller))
        .collect();
    let instance = match through.is_empty() {
        true => instance.to_owned(),
        false => format!("{instance} = {}", through.join(", ")),
    };
    format!(
        "caller\t{}\t{instance}\t{}{times}",
        call.caller,
        actuals(call)
    )
}

/// A call's actuals as a column: `IN0 := M 12.0, IN1 := DB15.DBW 6
/// (DB15.speed)`, `…` for the ones `--var` left out, then where they
/// come from when not lifted SCL; or why the caller does not show them.
fn actuals(call: &CallSite) -> String {
    let listed = call.args.as_ref().map(|args| {
        let mut parts: Vec<String> = args
            .iter()
            .map(|a| match &a.member {
                Some(member) => format!("{} := {} ({member})", a.formal, a.actual),
                None => format!("{} := {}", a.formal, a.actual),
            })
            .collect();
        if call.left_out > 0 {
            parts.push("…".to_owned());
        }
        match parts.is_empty() {
            true => "(no actuals)".to_owned(),
            false => parts.join(", "),
        }
    });
    match (listed, call.from) {
        (Some(listed), ActualsFrom::Stl) => format!("{listed}\t(from STL)"),
        (Some(listed), _) => listed,
        (None, ActualsFrom::Declared) => "(a multi-instance declared, never called)".to_owned(),
        (None, _) => "(actuals unknown: a UC/CC in STL, the code around it passes them)".to_owned(),
    }
}

/// `passed IO1 FB10 STAT3.STAT5 (in DB10)`.
fn passed_line(p: &Passed) -> String {
    let mut line = format!("passed\t{}\t{}\t{}", p.formal, p.caller, p.actual);
    if !p.dbs.is_empty() {
        line += &format!("\t(in {})", p.dbs.join(", "));
    }
    line
}

/// The code after a `code` line; with `--networks`, `--lines` or `--var`,
/// the `code` line names what was selected and the total.
fn print_code(c: &Context, filter: &Filter, out: &mut Vec<String>) {
    if !filter.shows(Section::Code) {
        return;
    }
    match &c.code_lines {
        None => {
            match (c.networks_total, &filter.networks) {
                (Some(total), Some(ranges)) => {
                    out.push(format!("code\tnetworks {} of {total}", ranges.spec()));
                }
                _ => out.push("code".to_owned()),
            }
            out.push(c.code.clone());
        }
        Some(lines) if c.code_total_lines.is_some() => {
            let total = c.code_total_lines.unwrap_or(0);
            let spec = filter.lines.as_ref().map_or("", |r| r.spec());
            out.push(format!("code\tlines {spec} of {total}"));
            out.extend(lines.iter().map(|l| format!("{}\t{}", l.line, l.text)));
        }
        Some(_) if c.kind == BlockType::Db => out.push(
            "code\t(a DB's declaration is left out with --var: the var lines give each member's type)"
                .to_owned(),
        ),
        Some(lines) => {
            out.push(format!(
                "code\t{} lines of the {} naming {}",
                lines.len(),
                c.code_kind,
                filter.vars.join(", ")
            ));
            out.extend(lines.iter().map(|l| format!("{}\t{}", l.line, l.text)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::call_sites::CallArg;
    use crate::project::db::set_values::SetValue;

    fn variable(var: &str, ty: &str) -> Commented {
        Commented {
            variable: Variable {
                var: var.into(),
                section: "VAR",
                declared: var.into(),
                name: var.into(),
                ty: ty.into(),
                named_by: None,
            },
            comment: String::new(),
        }
    }

    #[test]
    fn a_call_shows_its_actuals_or_why_not() {
        let arg = |formal: &str, actual: &str, member: Option<&str>| CallArg {
            formal: formal.into(),
            actual: actual.into(),
            member: member.map(Into::into),
        };
        let site = |args, from| CallSite {
            caller: "FC7".into(),
            instance: None,
            args,
            from,
            uses: Vec::new(),
            times: 1,
            left_out: 0,
            instance_formal: None,
            through: Vec::new(),
        };
        let listed = vec![
            arg("IN0", "M 12.0", None),
            arg("IN1", "DB15.DBW 6", Some("DB15.speed")),
        ];
        let cases = [
            (
                site(Some(listed.clone()), ActualsFrom::Scl),
                "IN0 := M 12.0, IN1 := DB15.DBW 6 (DB15.speed)",
            ),
            (
                site(Some(listed), ActualsFrom::Stl),
                "IN0 := M 12.0, IN1 := DB15.DBW 6 (DB15.speed)\t(from STL)",
            ),
            (
                site(Some(Vec::new()), ActualsFrom::Stl),
                "(no actuals)\t(from STL)",
            ),
            (
                site(None, ActualsFrom::Unrolled),
                "(actuals unknown: a UC/CC in STL, the code around it passes them)",
            ),
            (
                site(None, ActualsFrom::Declared),
                "(a multi-instance declared, never called)",
            ),
        ];
        for (call, want) in cases {
            assert_eq!(actuals(&call), want);
        }
    }

    /// An FB whose caller opens a BLOCK_DB formal for it: the instance is
    /// the formal, and what the caller's callers pass for it.
    #[test]
    fn an_instance_through_a_formal_names_what_is_passed() {
        let through = |caller: &str, actual: &str| crate::project::call_sites::Through {
            caller: caller.into(),
            actual: actual.into(),
        };
        let site = CallSite {
            caller: "FC7".into(),
            through: vec![through("OB1", "DB 12"), through("FC9", "DB 13")],
            ..CallSite::new(Some("#dbp".into()), None, ActualsFrom::Unrolled)
        };
        assert_eq!(
            caller_line(&site, "#dbp"),
            "caller\tFC7\t#dbp = DB 12 (OB1), DB 13 (FC9)\t(actuals unknown: a UC/CC in STL, the code around it passes them)"
        );
    }

    #[test]
    fn an_overlap_shows_its_name_relation_users_and_proposals() {
        let overlap = Overlap {
            var: "M 104.3".into(),
            ty: "BOOL".into(),
            name: "M 104.3".into(),
            relation: super::super::names::symbol_overlap::Relation::Inside,
            users: vec![super::super::globals::User {
                block: "FC7".into(),
                times: 2,
            }],
            proposed: vec![Proposal {
                id: 9,
                var: "M 104.3".into(),
                name: "Run".into(),
                why: String::new(),
                comment: String::new(),
            }],
        };
        let mut out = Vec::new();
        print_overlap(&overlap, &mut out);
        assert_eq!(
            out,
            [
                "overlap\tM 104.3\tBOOL\tM 104.3\tinside\tFC7 (2)",
                "overlap-proposed\tM 104.3\t#9\tRun"
            ]
        );
    }

    #[test]
    fn a_start_line_gives_the_standard_name_and_type() {
        let info = StartInfo {
            var: "TEMP6".into(),
            standard: "OB82_MDL_ADDR".into(),
            ty: Some("WORD".into()),
        };
        assert_eq!(start_line(&info), "start\tTEMP6\tOB82_MDL_ADDR\tWORD");
    }

    fn line(text: &str, within: &[&str]) -> UseLine {
        UseLine {
            line: text.into(),
            within: within.iter().map(|head| (*head).into()).collect(),
        }
    }

    fn value(path: &str, value: &str) -> SetValue {
        SetValue {
            path: path.into(),
            shown: path.into(),
            value: value.into(),
        }
    }

    /// FB10 with a STRUCT STAT1, called by FB20 through DB15, which FB30
    /// reads.
    fn fb10() -> Context {
        let set = |values| SetValues {
            values,
            initial_known: true,
        };
        Context {
            start_info: Vec::new(),
            program: "00000001".into(),
            block: "FB10".into(),
            code_kind: "scl",
            header: Header::default(),
            refusal: None,
            code: "FUNCTION_BLOCK FB10\nVAR_INPUT\n  IN0 : BOOL;\nEND_VAR\nIF IN0 THEN\n  STAT1.STAT2 := STAT3 + 1;\nEND_IF;\nEND_FUNCTION_BLOCK".into(),
            code_lines: None,
            networks_total: None,
            code_total_lines: None,
            variables: vec![
                variable("IN0", "BOOL"),
                variable("STAT1", "STRUCT"),
                variable("STAT1.STAT2", "INT"),
                variable("STAT3", "INT"),
                variable("IN1", "STRUCT"),
                variable("IN1.IN2", "INT"),
            ],
            callers: vec![CallSite {
                caller: "FB20".into(),
                instance: Some("DB15".into()),
                args: Some(vec![CallArg {
                    formal: "IN0".into(),
                    actual: "M12.0".into(),
                    member: None,
                }]),
                from: ActualsFrom::Scl,
                uses: vec![
                    line("x := DB15.STAT3;", &["IF y THEN"]),
                    line("DB15.STAT1.STAT2 := 0;", &["IF y THEN"]),
                ],
                times: 1,
                left_out: 0,
                instance_formal: None,
                through: Vec::new(),
            }],
            passed: vec![Passed {
                formal: "IN1".into(),
                caller: "FB20".into(),
                actual: "STAT4".into(),
                dbs: vec!["DB20".into()],
            }],
            uses: Vec::new(),
            values: None,
            instances: vec![Instance {
                db: "DB15".into(),
                header: Header::default(),
                uses: vec![SymbolUse {
                    block: "FB30".into(),
                    times: 2,
                    lines: Some(vec![
                        line("z := DB15.STAT1.STAT2;", &["FOR i := 1 TO 4 DO"]),
                        line("DB15.STAT3 := z;", &["FOR i := 1 TO 4 DO"]),
                    ]),
                    stl: Vec::new(),
                }],
                values: Some(set(vec![value("STAT1.STAT2", "7"), value("STAT3", "1")])),
            }],
            proposed: Vec::new(),
            hmi: Vec::new(),
            hmi_left_out: 0,
        hmi_differences_left_out: 0,
            kind: BlockType::Fb,
        }
    }

    fn printed_with(filter: &Filter) -> Vec<String> {
        let mut c = fb10();
        let selected = match filter.vars.is_empty() {
            true => None,
            false => {
                let vars: Vec<Variable> = c.variables.iter().map(|v| v.variable.clone()).collect();
                Some(Selected::of(&vars, &filter.vars, "FB10").expect("FB10's variable"))
            }
        };
        narrow(&mut c, filter, selected.as_ref(), &|db: &str| {
            vec![db.to_owned()]
        })
        .expect("narrow");
        let mut out = Vec::new();
        print(&c, filter, &mut out);
        out
    }

    /// `--var STAT1` keeps STAT1 and its member, the uses naming them,
    /// their values and the code lines naming them, numbered; the caller's
    /// actual of another variable is `…`.
    #[test]
    fn a_var_keeps_the_lines_naming_it() {
        let filter = Filter {
            vars: vec!["STAT1".into()],
            ..Filter::default()
        };
        let want = [
            "block\t00000001\tFB10\tscl",
            "var\tSTAT1\tVAR\tSTAT1\tSTRUCT",
            "var\tSTAT1.STAT2\tVAR\tSTAT1.STAT2\tINT",
            "caller\tFB20\tDB15\t…",
            "use\tFB20\tDB15\tDB15.STAT1.STAT2 := 0;\tin IF y THEN",
            "instance\tDB15",
            "value\tDB15\tSTAT1.STAT2\t7",
            "use\tFB30\tz := DB15.STAT1.STAT2;\tin FOR i := 1 TO 4 DO",
            "code\t1 lines of the scl naming STAT1",
            "6\t  STAT1.STAT2 := STAT3 + 1;",
        ];
        assert_eq!(printed_with(&filter), want);
    }

    /// `--only` prints the sections asked for; use lines sharing their
    /// chain get a `within` line when that prints shorter (not for two
    /// lines in `IF y THEN`).
    #[test]
    fn only_prints_the_sections_asked_for() {
        let filter = Filter {
            only: vec![Section::Uses, Section::Values],
            values: Shown::First(1),
            ..Filter::default()
        };
        let want = [
            "block\t00000001\tFB10\tscl",
            "use\tFB20\tDB15\tx := DB15.STAT3;\tin IF y THEN",
            "use\tFB20\tDB15\tDB15.STAT1.STAT2 := 0;\tin IF y THEN",
            "value\tDB15\tSTAT1.STAT2\t7",
            "value\tDB15\t… 1 more\t(all of them: --values all)",
            "within\tFB30\tFOR i := 1 TO 4 DO",
            "use\tFB30\tz := DB15.STAT1.STAT2;\tin …",
            "use\tFB30\tDB15.STAT3 := z;\tin …",
        ];
        assert_eq!(printed_with(&filter), want);
    }

    /// The `passed` lines are a section of their own and follow `--var`.
    #[test]
    fn passed_lines_follow_only_and_var() {
        let passed = Filter {
            only: vec![Section::Callers, Section::Passed],
            ..Filter::default()
        };
        let want = [
            "block\t00000001\tFB10\tscl",
            "caller\tFB20\tDB15\tIN0 := M12.0",
            "passed\tIN1\tFB20\tSTAT4\t(in DB20)",
        ];
        assert_eq!(printed_with(&passed), want);
        let var = |name: &str| Filter {
            vars: vec![name.into()],
            ..passed.clone()
        };
        let want = [
            "block\t00000001\tFB10\tscl",
            "caller\tFB20\tDB15\t…",
            "passed\tIN1\tFB20\tSTAT4\t(in DB20)",
        ];
        assert_eq!(printed_with(&var("IN1")), want);
        let want = [
            "block\t00000001\tFB10\tscl",
            "caller\tFB20\tDB15\tIN0 := M12.0",
        ];
        assert_eq!(printed_with(&var("IN0")), want);
    }

    /// The same statement is printed once per place: another branch is
    /// another use, another instance in the same place is not.
    #[test]
    fn a_statement_is_seen_once_per_place() {
        let mut seen = Seen::default();
        let then = line("DB15.a := 1;", &["IF #b THEN"]);
        let otherwise = line("DB15.a := 1;", &["IF #b .. ELSE"]);
        assert!(seen.first("FB10", &then));
        assert!(!seen.first("FB10", &then));
        assert!(seen.first("FB10", &otherwise));
        assert!(seen.first("FB11", &then));
    }

    #[test]
    fn a_db_is_shown_without_its_values() {
        let source = "DATA_BLOCK DB 5\n  STRUCT\n   a : INT ;\n  END_STRUCT ;\nBEGIN\n   a := 1;\nEND_DATA_BLOCK";
        let shown = declaration_only(source, Path::new("p.sclb"), "DB5");
        assert!(
            shown.starts_with("DATA_BLOCK DB 5\n  STRUCT\n   a : INT ;\n  END_STRUCT ;\nBEGIN\n")
        );
        assert!(!shown.contains("a := 1"));
        assert!(shown.contains("sclbench project stl p.sclb DB5"));
        assert_eq!(
            declaration_only("FUNCTION FC1", Path::new("p"), "FC1"),
            "FUNCTION FC1"
        );
    }

    #[test]
    fn lines_pages_code_with_total_and_numbers() {
        let filter = Filter {
            only: vec![Section::Code],
            lines: Some("5-7".parse().unwrap()),
            ..Filter::default()
        };
        let want = [
            "block\t00000001\tFB10\tscl",
            "code\tlines 5-7 of 8",
            "5\tIF IN0 THEN",
            "6\t  STAT1.STAT2 := STAT3 + 1;",
            "7\tEND_IF;",
        ];
        assert_eq!(printed_with(&filter), want);

        let mut c = fb10();
        let oob = Filter {
            only: vec![Section::Code],
            lines: Some("20-30".parse().unwrap()),
            ..Filter::default()
        };
        assert!(narrow(&mut c, &oob, None, &|_| Vec::new()).is_err());
    }

    #[test]
    fn networks_selects_stl_networks_with_total() {
        let stl = Context {
            code_kind: "stl",
            code: "VAR_TEMP\n  x : BOOL;\nEND_VAR\n\nNETWORK\nTITLE =\n  SET\nNETWORK\nTITLE =\n  CLR\nNETWORK\nTITLE =\n  NOP 0".into(),
            ..fb10()
        };
        let filter = Filter {
            only: vec![Section::Code],
            networks: Some("2-3".parse().unwrap()),
            ..Filter::default()
        };
        let mut c = stl;
        narrow(&mut c, &filter, None, &|_| Vec::new()).unwrap();
        let mut out = Vec::new();
        print(&c, &filter, &mut out);
        assert_eq!(
            out,
            [
                "block\t00000001\tFB10\tstl",
                "code\tnetworks 2-3 of 3",
                "// network 2\nNETWORK\nTITLE =\n  CLR\n// network 3\nNETWORK\nTITLE =\n  NOP 0",
            ]
        );
        // SCL blocks have no NETWORK sections: refused with a hint for --lines
        let mut scl = fb10();
        let err = narrow(&mut scl, &filter, None, &|_| Vec::new()).unwrap_err();
        assert!(err.contains("--lines"), "{err}");
    }
}
