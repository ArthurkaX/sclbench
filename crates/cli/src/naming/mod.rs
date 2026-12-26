//! The commands on the name layer of a `.sclb`, for an agent and for the
//! user: `vars` lists a block's variables, `rename` proposes a name (or,
//! with `--accept`, gives it), `names` lists the names, `accept` and
//! `reject` decide proposals, `withdraw` takes a proposal back undecided. A name never touches the logic: the lifted
//! code and the STL show it, the block stays what it is.

pub mod like;
pub mod llm;
pub mod metric;
pub mod offline;
pub mod propose;
pub mod symbols;

use crate::project::name_check;
use crate::{
    exit::Failure,
    project::{
        globals::{SYMBOLS, admit_symbol, symbol_variable},
        names::{Names, name_check::VariableIndex},
        scope_variables::variables,
        var_uses::{Count, Users, VarUse, db_uses, var_uses},
        variables::{Scope, Variable, scope},
    },
};
use sclbench_db::{NameRow, NameSource, NameStatus, NewName, Store, VarRef};
use std::{collections::BTreeMap, path::Path};

/// What `vars` is asked for.
pub struct VarsAsk<'a> {
    pub json: bool,
    /// Only the members down to this depth, 1 being the variables.
    pub depth: Option<usize>,
    /// Only these variables and their members, when any.
    pub under: &'a [String],
    /// Show the proposals waiting as if accepted, as `context` does.
    pub proposed: bool,
    /// Only the variables with no name and no proposal waiting: what is
    /// left to name (the proposals count as names, so it implies the
    /// same view as `proposed`).
    pub unnamed: bool,
}

/// A variable `vars` lists, with how many members it holds below when
/// `--depth` cuts them off.
struct Listed<'a> {
    var: &'a Variable,
    below: usize,
}

/// What every block of one `vars` call shares: the project, the name rows
/// and the names the listing is shown under.
struct VarsContext {
    scope: Scope,
    rows: Vec<NameRow>,
    /// The accepted names: the counts of uses go by them.
    accepted: Names,
    /// The names the listing shows: the accepted ones, with the proposals
    /// waiting when `--proposed` or `--unnamed` ask.
    shown: Names,
}

/// One listed variable, as a JSON record and as a text line.
struct VarsRow {
    json: serde_json::Value,
    line: String,
}

/// `sclbench vars`: the variables of one or more blocks (`FB10 FB11`, or
/// a range `FB10-FB20` of the blocks that exist), with the names the layer
/// gives and the proposals waiting. Over several blocks every line starts
/// with its block and every JSON record has a `block`.
pub fn vars(
    path: &Path,
    folder: Option<&str>,
    blocks: &[String],
    ask: &VarsAsk<'_>,
) -> Result<(), Failure> {
    let scope = scope(path, folder)?;
    let rows = match crate::project::is_store(path) {
        true => open(path)?.names(None).map_err(failure)?,
        false => Vec::new(),
    };
    let accepted = Names::of_rows(&rows, &scope.program, &[NameStatus::Accepted]);
    let shown = match ask.proposed || ask.unnamed {
        true => Names::of_rows(
            &rows,
            &scope.program,
            &[NameStatus::Accepted, NameStatus::Proposed],
        ),
        false => accepted.clone(),
    };
    let context = VarsContext {
        scope,
        rows,
        accepted,
        shown,
    };
    let wanted = vars_blocks(&context.scope, folder, blocks)?;
    let several = show_block_column(&wanted, blocks);
    let mut all_rows = Vec::new();
    for (block, _) in &wanted {
        let found = vars_rows(&context, block, ask)?;
        let label = canonical(block);
        all_rows.extend(found.into_iter().map(|mut row| {
            if several {
                row.json["block"] = label.clone().into();
                row.line = format!("{label}\t{}", row.line);
            }
            row
        }));
    }
    match ask.json {
        true => outln!(
            "{}",
            serde_json::Value::Array(all_rows.into_iter().map(|r| r.json).collect())
        ),
        false => {
            // the columns, as `symbols` gives them: a reader sees which is
            // which without `--help`
            let db = wanted.iter().any(|(block, _)| db_number(block).is_some());
            outln!("{}", header(db, several))?;
            all_rows.iter().try_for_each(|row| outln!("{}", row.line))
        }
    }
}

/// The header row of `vars`, one cell per column the rows below carry: the
/// variable and its section, the name shown and the type, then for an FC or
/// FB the two counts of uses (`own`, `others`; `-` where not known) and for
/// a DB's members the blocks that write, read or may touch each. Prefixes
/// `block` over several blocks, as the rows do.
fn header(db: bool, several: bool) -> String {
    let mut cells = vec!["var", "section", "name", "type"];
    match db {
        true => cells.extend(["writers", "readers", "maybe"]),
        false => cells.extend(["own", "others"]),
    }
    let mut line = cells.join("\t");
    if several {
        line = format!("block\t{line}");
    }
    format!("# {line}")
}

/// Whether `vars` prefixes every line with the block and adds `"block"`
/// to every JSON record: over several blocks, or any range (so a range
/// matching one block keeps the same schema as one matching several).
fn show_block_column(wanted: &[(String, bool)], asked: &[String]) -> bool {
    wanted.len() > 1 || asked.len() > 1 || wanted.iter().any(|(_, from_range)| *from_range)
}

/// The blocks `vars` is asked for, a range expanded to the blocks of the
/// program in it that have declarations; the flag says the block came from
/// a range.
fn vars_blocks(
    scope: &Scope,
    folder: Option<&str>,
    asked: &[String],
) -> Result<Vec<(String, bool)>, Failure> {
    let mut wanted = Vec::new();
    let mut cached_blocks = None;
    for name in asked {
        let Some(range) = BlockRange::parse(name).map_err(Failure::input)? else {
            wanted.push((name.clone(), false));
            continue;
        };
        let blocks = match &cached_blocks {
            Some(b) => b,
            None => cached_blocks.insert(crate::project::project_blocks(&scope.project, folder)?),
        };
        let mut found: Vec<u32> = blocks
            .iter()
            .filter(|b| {
                range.holds(&b.kind.to_string(), b.number)
                    && crate::project::scope_variables::has_declarations(b)
            })
            .map(|b| b.number)
            .collect();
        found.sort_unstable();
        found.dedup();
        if found.is_empty() {
            return Err(Failure::input(format!("{name}: no block in the range")));
        }
        wanted.extend(
            found
                .into_iter()
                .map(|n| (format!("{}{n}", range.kind), true)),
        );
    }
    Ok(wanted)
}

/// `FB10-FB20` or `FB10-20`: the blocks of one kind between two numbers.
#[derive(Debug, PartialEq, Eq)]
struct BlockRange {
    kind: String,
    first: u32,
    last: u32,
}

impl BlockRange {
    fn parse(text: &str) -> Result<Option<Self>, String> {
        let trimmed = canonical(text);
        let Some((from, to)) = trimmed.split_once('-') else {
            return Ok(None);
        };
        let split = |t: &str| {
            let at = t.find(|c: char| c.is_ascii_digit())?;
            let number = t[at..].parse::<u32>().ok()?;
            Some((t[..at].to_owned(), number))
        };
        let Some((kind, first)) = split(from) else {
            return Ok(None);
        };
        if !["FC", "FB", "DB"].contains(&kind.as_str()) {
            return Ok(None);
        }
        let Some(last) = (match to.bytes().all(|c| c.is_ascii_digit()) {
            true => to.parse().ok(),
            false => match split(to) {
                Some((other, last)) if other == kind => Some(last),
                _ => None,
            },
        }) else {
            return Ok(None);
        };
        if first > last {
            return Err(format!(
                "{}: reversed range ({first} > {last})",
                text.trim()
            ));
        }
        Ok(Some(Self { kind, first, last }))
    }

    fn holds(&self, kind: &str, number: u32) -> bool {
        kind == self.kind && (self.first..=self.last).contains(&number)
    }
}

/// Looks up the use counts and DB users of `var` in the `accepted`-based
/// tables; a symbol that exists only because of a waiting proposal (such as
/// an unused IO-list entry under `--proposed`) is absent from `all` and gets
/// empty counts.
fn lookup_use<'a>(
    var: &Variable,
    all: &[Variable],
    uses: &'a [VarUse],
    users: &'a [Users],
) -> (VarUse, Option<&'a Users>) {
    match all.iter().position(|a| a.var == var.var) {
        Some(index) => (
            uses.get(index).cloned().unwrap_or_default(),
            users.get(index),
        ),
        None => (VarUse::default(), None),
    }
}

/// The listed variables of one block.
fn vars_rows(
    context: &VarsContext,
    block: &str,
    ask: &VarsAsk<'_>,
) -> Result<Vec<VarsRow>, Failure> {
    let VarsContext {
        scope,
        rows,
        accepted,
        shown,
    } = context;
    // the counts go by the accepted names, the listing by the shown ones
    let all = variables(scope, block, accepted)?;
    let seen = variables(scope, block, shown)?;
    let db = db_number(block);
    let counted = is_code_block(block) || db.is_some();
    let (uses, users) = match db {
        Some(db) => db_uses(scope, db, accepted, &all)?.into_iter().unzip(),
        None if counted => (var_uses(scope, block, accepted, &all)?, Vec::new()),
        None => (Vec::new(), Vec::new()),
    };
    let block = canonical(block);
    let list = listed(&seen, ask, &block)?;
    let comment = |var: &str| shown.comment(&block, var);
    let waiting = |var: &str| {
        rows.iter()
            .filter(|row| {
                row.status == NameStatus::Proposed
                    && row.var.program == scope.program
                    && row.var.block == block
                    && row.var.var == var
            })
            .collect::<Vec<_>>()
    };
    let mut out = Vec::new();
    for &Listed { var: v, below } in &list {
        let (u, who) = lookup_use(v, &all, &uses, &users);
        out.push(vars_row(
            v,
            below,
            counted,
            u,
            who,
            comment(&v.var),
            &waiting(&v.var),
        ));
    }
    Ok(out)
}

fn vars_row(
    v: &Variable,
    below: usize,
    counted: bool,
    u: VarUse,
    who: Option<&Users>,
    comment: &str,
    waiting: &[&NameRow],
) -> VarsRow {
    let mut record = serde_json::json!({
        "var": v.var, "section": v.section, "name": v.name,
        "declared": v.declared, "type": v.ty, "comment": comment,
        "proposed": waiting.iter().map(|r| row_json(r)).collect::<Vec<_>>(),
    });
    if below > 0 {
        record["below"] = below.into();
    }
    if counted {
        record["own"] = count_json(u.own);
        record["others"] = count_json(u.others);
        record["unused"] = u.unused.into();
    }
    if let Some(who) = who {
        record["writers"] = who.writers.clone().into();
        record["readers"] = who.readers.clone().into();
        record["maybe"] = who.maybe.clone().into();
    }
    let mut line = format!("{}\t{}\t{}\t{}", v.var, v.section, v.name, v.ty);
    if counted {
        line += &format!("\t{}", uses_text(&u));
    }
    if let Some(who) = who {
        line += &users_text(who);
    }
    match below {
        0 => {}
        1 => line += "\t(1 member below)",
        n => line += &format!("\t({n} members below)"),
    }
    if v.name != v.declared {
        line += &format!("\t(was {})", v.declared);
    }
    if let Some(formal) = &v.named_by {
        line += &format!("\t(named as {formal})");
    }
    if !comment.is_empty() {
        line += &format!("\t// {comment}");
    }
    for row in waiting {
        line += &format!("\tproposed #{} {}", row.id, row.name);
    }
    VarsRow { json: record, line }
}

/// The variables of `all` `vars` lists: the ones `ask` names and their
/// members, down to its depth; a variable at that depth counts the
/// members it holds below, at every depth.
fn listed<'a>(
    all: &'a [Variable],
    ask: &VarsAsk<'_>,
    block: &str,
) -> Result<Vec<Listed<'a>>, Failure> {
    use crate::project::context_filter::is_under;
    if let Some(name) = ask
        .under
        .iter()
        .find(|name| !all.iter().any(|v| is_under(v, name)))
    {
        return Err(Failure::input(format!(
            "{block} has no variable {name} (see `sclbench vars`)"
        )));
    }
    let depth = |v: &Variable| match v.is_symbol() {
        true => 1,
        false => v.var.split('.').count(),
    };
    let below = |v: &Variable| {
        let prefix = format!("{}.", v.var);
        all.iter()
            .filter(|m| !m.is_symbol() && m.var.starts_with(&prefix))
            .count()
    };
    Ok(all
        .iter()
        .filter(|v| ask.under.is_empty() || ask.under.iter().any(|name| is_under(v, name)))
        .filter(|v| ask.depth.is_none_or(|max| depth(v) <= max))
        .filter(|v| !ask.unnamed || v.is_unnamed())
        .map(|var| Listed {
            var,
            below: match ask.depth == Some(depth(var)) && !var.is_symbol() {
                true => below(var),
                false => 0,
            },
        })
        .collect())
}

/// Whether `block` names an FC or FB, whose variables code reads and
/// writes (`vars` counts them); a DB's members and the symbols are not
/// counted.
fn is_code_block(block: &str) -> bool {
    let block = canonical(block);
    let number = block
        .strip_prefix("FC")
        .or_else(|| block.strip_prefix("FB"));
    number.is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
}

/// The number of DB `block` (`DB15`), whose members the blocks using it
/// read and write.
fn db_number(block: &str) -> Option<u16> {
    canonical(block)
        .strip_prefix("DB")
        .filter(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))?
        .parse()
        .ok()
}

/// A DB member's users after its counts: `\twriters FC2\treaders FB10,
/// FB12\tmaybe FC7`, each list left out when empty.
fn users_text(who: &Users) -> String {
    [
        ("writers", &who.writers),
        ("readers", &who.readers),
        ("maybe", &who.maybe),
    ]
    .iter()
    .filter(|(_, list)| !list.is_empty())
    .map(|(what, list)| format!("\t{what} {}", list.join(", ")))
    .collect()
}

/// The count columns of `vars`: own, then others'. `r3 w1`; `r3+ w1+` as
/// a lower bound; `-` not known (own: no code to count; others: an FC's
/// variable or a TEMP, which no instance holds); `unused` in both when no
/// code touches the variable.
fn uses_text(u: &VarUse) -> String {
    let count = |c: Option<Count>| match c {
        None => "-".to_owned(),
        Some(c) => {
            let more = if c.at_least { "+" } else { "" };
            format!("r{}{more} w{}{more}", c.rw.reads, c.rw.writes)
        }
    };
    match u.unused {
        true => format!("unused\t{}", u.others.map_or("-", |_| "unused")),
        false => format!("{}\t{}", count(u.own), count(u.others)),
    }
}

/// `{"reads": 3, "writes": 1, "at_least": false}`, or `null`.
fn count_json(count: Option<Count>) -> serde_json::Value {
    match count {
        Some(c) => serde_json::json!({
            "reads": c.rw.reads, "writes": c.rw.writes, "at_least": c.at_least,
        }),
        None => serde_json::Value::Null,
    }
}

/// What `rename` is told.
pub struct Rename<'a> {
    pub folder: Option<&'a str>,
    pub block: &'a str,
    /// The positional name or the name shown now.
    pub var: &'a str,
    pub name: &'a str,
    pub comment: &'a str,
    pub why: &'a str,
    /// A symbol's data type, given with its name (`INT` for `MW 12`).
    pub data_type: Option<&'a str>,
    /// Given by the user and taken at once, not proposed.
    pub accept: bool,
}

/// `sclbench rename`: a checked name for a variable, proposed or given.
pub fn rename(path: &Path, request: &Rename<'_>) -> Result<(), Failure> {
    let mut store = open(path)?;
    let scope = scope(path, request.folder)?;
    let rows = store.names(None).map_err(failure)?;
    let accepted = Names::of_rows(&rows, &scope.program, &[NameStatus::Accepted]);
    let mut list = variables(&scope, request.block, &accepted)?;
    admit_symbol(&mut list, request.block, request.var);
    let var = find(&list, request.var, request.block)?;
    let current = accepted.comment(&canonical(request.block), &var.var);
    let data_type = request
        .data_type
        .map(|ty| name_check::symbol_data_type(ty, var))
        .transpose()
        .map_err(Failure::input)?;
    // the name a symbol has already, with another type, gives it the type
    let type_only =
        var.shown_leaf() == request.name && data_type.as_ref().is_some_and(|ty| *ty != var.ty);
    let proposals = name_check::symbol_proposals(&rows, &scope.program);
    let refusal = name_check::refusal(request.name, var, &list)
        .or_else(|| name_check::proposed_elsewhere(request.name, var, &proposals))
        .filter(|_| !name_check::comment_only(request.name, request.comment, var, current))
        .filter(|_| !type_only)
        .or_else(|| name_check::comment_refusal(request.comment, var));
    if let Some(why) = refusal {
        return Err(Failure::input(why));
    }
    let data_type = data_type.unwrap_or_default();
    let source = match request.accept {
        true => NameSource::User,
        false => NameSource::Agent,
    };
    let var_ref = var_ref(&scope, request.block, var);
    // the same name proposed again is the proposal waiting, not a second
    // one; with another comment it is another proposal
    let waiting = rows.iter().find(|row| {
        row.status == NameStatus::Proposed
            && row.var == var_ref
            && row.name == request.name
            && row.comment == request.comment
            && row.data_type == data_type
    });
    let new = NewName {
        var: &var_ref,
        name: request.name,
        comment: request.comment,
        why: request.why,
        source,
        data_type: &data_type,
    };
    let old = match waiting {
        Some(_) => Vec::new(),
        None => retyped(&rows, &new),
    };
    let id = match (waiting, old.as_slice()) {
        (Some(row), _) => row.id,
        (None, []) => store.propose(&new).map_err(failure)?,
        (None, old) => store.supersede(&new, old).map_err(failure)?,
    };
    let row = match request.accept {
        true => decided(
            store.decide_many(&[(id, true)], source).map_err(failure)?,
            id,
        )?,
        false => store
            .name(id)
            .map_err(failure)?
            .ok_or_else(|| failure(id))?,
    };
    outln!("{}", replacing_line(&row, &var.name, &old))
}

/// The proposals of `new`'s author waiting for its variable under its
/// name and comment with another type: `rename --type` gives that proposal
/// the type, it is withdrawn for `new` rather than left beside it.
fn retyped(rows: &[NameRow], new: &NewName<'_>) -> Vec<i64> {
    rows.iter()
        .filter(|row| {
            row.status == NameStatus::Proposed
                && row.source == new.source
                && row.var == *new.var
                && row.name == new.name
                && row.comment == new.comment
                && row.data_type != new.data_type
                && !new.data_type.is_empty()
        })
        .map(|row| row.id)
        .collect()
}

/// What `names` is asked for.
#[derive(Default)]
pub struct NamesAsk<'a> {
    pub status: Option<NameStatus>,
    /// Only names of these sources (a source is per proposal, `offline` for
    /// `names-from`), when any.
    pub sources: &'a [NameSource],
    /// Only these blocks (`SYMBOLS` for the symbols), when any.
    pub blocks: &'a [String],
    /// Only these variables and their members, when any: positional paths
    /// or a symbol's address as typed (`M10.3`).
    pub vars: &'a [String],
    /// Only this block folder.
    pub folder: Option<&'a str>,
    pub json: bool,
}

impl NamesAsk<'_> {
    fn takes(&self, row: &NameRow) -> bool {
        self.status.is_none_or(|status| row.status == status)
            && self.folder.is_none_or(|f| row.var.program == f)
            && (self.sources.is_empty() || self.sources.contains(&row.source))
            && (self.blocks.is_empty() || self.blocks.iter().any(|b| canonical(b) == row.var.block))
            && (self.vars.is_empty() || self.vars.iter().any(|v| var_matches(&row.var.var, v)))
    }
}

/// Whether the layer's variable `var` is `asked` or a member of it
/// (`STAT2` takes `STAT2.STAT5` and `STAT2[3]`, not `STAT21`); a symbol
/// is asked by its address as typed, `M10.3` for `M 10.3`.
fn var_matches(var: &str, asked: &str) -> bool {
    let asked = asked.trim();
    if crate::symbols::symbol_key(asked).is_some_and(|key| key == var) {
        return true;
    }
    var.eq_ignore_ascii_case(asked)
        || var.len() > asked.len()
            && matches!(var.as_bytes()[asked.len()], b'.' | b'[')
            && var.is_char_boundary(asked.len())
            && var[..asked.len()].eq_ignore_ascii_case(asked)
}

/// `sclbench names`: the names of the project, oldest first; a proposal
/// put in the place of others names them. One warning line per block that
/// does not lift follows the names shown of it: a build copies that block,
/// so the names are decided like any other and then left out of the
/// sources.
pub fn names(path: &Path, ask: &NamesAsk<'_>) -> Result<(), Failure> {
    let all = open(path)?.names(None).map_err(failure)?;
    let replaces = |id: i64| {
        all.iter()
            .filter(|row| row.superseded_by == Some(id))
            .map(|row| row.id)
            .collect::<Vec<_>>()
    };
    let rows: Vec<&NameRow> = all.iter().filter(|row| ask.takes(row)).collect();
    if ask.json {
        let records = rows
            .iter()
            .map(|row| {
                let mut record = row_json(row);
                record["replaces"] = replaces(row.id).into();
                record
            })
            .collect::<Vec<_>>();
        return outln!("{}", serde_json::Value::Array(records));
    }
    for row in &rows {
        outln!("{}", replacing_line(row, &row.var.var, &replaces(row.id)))?;
    }
    // the blocks among the shown rows a build writes no source for, each
    // program read once
    let mut by_program: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for row in &rows {
        by_program
            .entry(row.var.program.clone())
            .or_default()
            .push(row.var.block.clone());
    }
    for (program, blocks) in by_program {
        let (list, udts) = crate::project::lift_check::load(path, Some(&program))?;
        let names = Names::of_rows(&all, &program, &[NameStatus::Accepted]);
        let mut asked = blocks;
        asked.dedup();
        for (block, why) in
            crate::project::lift_check::Lifter::of(&list, &udts, &names).left_out_many(&asked)
        {
            outln!("warning\t{block}\tits names are left out of a build: {why}")?;
        }
    }
    Ok(())
}

/// `sclbench withdraw`: takes proposals back before they are decided, all
/// or none: an id that is no proposal waiting changes nothing. A name
/// accepted or rejected is the reviewer's decision and stays.
pub fn withdraw(path: &Path, ids: &[i64]) -> Result<(), Failure> {
    let mut store = open(path)?;
    let mut rows = Vec::new();
    for &id in ids {
        let row = store
            .name(id)
            .map_err(failure)?
            .ok_or_else(|| Failure::input(format!("no name #{id} (see `sclbench names`)")))?;
        if let Some(why) = not_withdrawn(&row) {
            return Err(Failure::input(format!("#{id}: {why}; nothing withdrawn")));
        }
        rows.push(row);
    }
    for row in rows {
        let row = store.withdraw(row.id, row.source).map_err(failure)?;
        outln!("{}", row_line(&row, &row.var.var))?;
    }
    Ok(())
}

/// `sclbench recheck`: the proposals waiting that the name checks refuse
/// today, one line each; withdrawn with `withdraw`.
pub fn recheck(path: &Path, withdraw: bool) -> Result<(), Failure> {
    let view = crate::project::view::ProjectView::open(path).map_err(Failure::input)?;
    let refused = view.refused_proposals().map_err(Failure::input)?;
    let mut store = open(path)?;
    for (row, why) in &refused {
        outln!(
            "refused\t#{}\t{} {}\t'{}'\t{why}",
            row.id,
            row.var.block,
            row.var.var,
            row.name
        )?;
        if withdraw {
            store.withdraw(row.id, row.source).map_err(failure)?;
        }
    }
    let verb = if withdraw { "withdrawn" } else { "waiting" };
    outln!("recheck\t{} proposals refused, {verb}", refused.len())
}

/// Why name `row` cannot be withdrawn; none for a proposal waiting.
fn not_withdrawn(row: &NameRow) -> Option<String> {
    let why = match row.status {
        NameStatus::Proposed => return None,
        NameStatus::Accepted => {
            "accepted: a name taken is not withdrawn (propose another to change it)"
        }
        NameStatus::Replaced => "accepted once and replaced since: decided, not withdrawn",
        NameStatus::Rejected => "rejected: decided, not withdrawn",
        NameStatus::Withdrawn => "withdrawn already",
    };
    Some(why.to_owned())
}

/// What `accept` / `reject` select besides ids: the rows still waiting that
/// match every given filter.
#[derive(Default)]
pub struct DecideQuery<'a> {
    /// Proposal ids; when given, only these are decided.
    pub ids: &'a [i64],
    /// Sources a name may have (`io-truth`, `offline`, ...).
    pub sources: &'a [NameSource],
    /// Blocks (`FB5`, `SYMBOLS`).
    pub blocks: &'a [String],
    /// Why classes (`code_equal`, `interface_equal`, ...).
    pub why_classes: &'a [String],
    /// Variable kinds (`I`, `Q`, `IN`, `STAT`, ...).
    pub var_kinds: &'a [String],
    /// Select every proposal still waiting when no filter is given.
    pub all_waiting: bool,
    /// Print the count and a sample, changing nothing.
    pub dry_run: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WhyClass {
    CodeEqual,
    InterfaceEqual,
    LayoutEqual,
    DonorSymbolTable,
    IoList,
    PanelTag,
    Like,
    None,
    Other,
}

/// `sclbench accept` / `reject`: decides proposals, all or none checked
/// first so a wrong id changes nothing. A name accepted is checked again
/// against the block as it will be, with the names given since it was
/// proposed and the ones before it in `ids`.
pub fn decide(path: &Path, ids: &[i64], accept: bool) -> Result<(), Failure> {
    decide_query(
        path,
        accept,
        &DecideQuery {
            ids,
            ..DecideQuery::default()
        },
    )
}

/// [`decide`] with the query filters: proposals still waiting that match
/// every filter, or `ids` when given. One call is one transaction; a query
/// run again selects only what is still waiting, so an interrupted batch is
/// finished by repeating the same call.
pub fn decide_query(path: &Path, accept: bool, query: &DecideQuery<'_>) -> Result<(), Failure> {
    let mut store = open(path)?;
    let mut rows = store.names(None).map_err(failure)?;
    let classes = query
        .why_classes
        .iter()
        .map(|class| parse_why_class(class))
        .collect::<Result<Vec<_>, _>>()?;
    let has_filters = !query.sources.is_empty()
        || !query.blocks.is_empty()
        || !classes.is_empty()
        || !query.var_kinds.is_empty();
    if query.ids.is_empty() && !has_filters && !query.all_waiting && !query.dry_run {
        return Err(Failure::input(
            "give proposal ids or a filter (--source, --block, --why-class, --var-kind, --all-waiting)",
        ));
    }
    let at_of: BTreeMap<i64, usize> = rows
        .iter()
        .enumerate()
        .map(|(at, row)| (row.id, at))
        .collect();
    let takes =
        |row: &NameRow| query_takes(row, query.sources, query.blocks, &classes, query.var_kinds);
    let selected: Vec<i64> = match query.ids.is_empty() {
        true => rows
            .iter()
            .filter(|row| row.status == NameStatus::Proposed && (!has_filters || takes(row)))
            .map(|row| row.id)
            .collect(),
        false => {
            for &id in query.ids {
                let Some(&at) = at_of.get(&id) else {
                    return Err(Failure::input(format!("no proposal #{id} waits")));
                };
                if rows[at].status != NameStatus::Proposed {
                    return Err(Failure::input(format!("no proposal #{id} waits")));
                }
            }
            query
                .ids
                .iter()
                .copied()
                .filter(|id| !has_filters || takes(&rows[at_of[id]]))
                .collect()
        }
    };
    if query.dry_run {
        let verb = if accept { "accept" } else { "reject" };
        let noun = if selected.len() == 1 {
            "proposal"
        } else {
            "proposals"
        };
        let sample = selected.len().min(10);
        outln!(
            "dry-run: would {verb} {} {noun}; sample {sample}:",
            selected.len()
        )?;
        for &id in selected.iter().take(10) {
            let row = &rows[at_of[&id]];
            outln!("{}", row_line(row, &row.var.var))?;
        }
        return Ok(());
    }
    if selected.is_empty() {
        return Ok(());
    }
    decide_selected(path, &mut store, &mut rows, &at_of, &selected, accept)
}

fn parse_why_class(text: &str) -> Result<WhyClass, Failure> {
    let key = text.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    let class = match key.as_str() {
        "code_equal" => WhyClass::CodeEqual,
        "interface_equal"
        | "interface_equal_code_differs"
        | "interface_differs"
        | "code_differs" => WhyClass::InterfaceEqual,
        "layout_equal"
        | "db_equal"
        | "db_layout_equal"
        | "same_layout"
        | "same_offsets"
        | "same_offsets_and_types" => WhyClass::LayoutEqual,
        "donor_symbol_table" | "symbol_table" | "donor_table" => WhyClass::DonorSymbolTable,
        "io_list" | "io_truth" | "io" => WhyClass::IoList,
        "panel_tag" | "panel" | "hmi" | "hmi_tag" => WhyClass::PanelTag,
        "like" | "copied" => WhyClass::Like,
        "none" | "no_why" | "empty" => WhyClass::None,
        "other" | "unclassified" => WhyClass::Other,
        _ => {
            return Err(Failure::input(format!(
                "unknown --why-class `{text}` (classes: code_equal, interface_equal, layout_equal, donor_symbol_table, io_list, panel_tag, like, other, none)"
            )));
        }
    };
    Ok(class)
}

fn why_class(why: &str) -> WhyClass {
    let lower = why.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return WhyClass::None;
    }
    if lower.contains("donor symbol table") {
        return WhyClass::DonorSymbolTable;
    }
    if lower.contains("code equal") {
        return WhyClass::CodeEqual;
    }
    if lower.contains("interface equal") {
        return WhyClass::InterfaceEqual;
    }
    if lower.contains("same offsets and types") || lower.contains("layout equal") {
        return WhyClass::LayoutEqual;
    }
    if lower.starts_with("io list") {
        return WhyClass::IoList;
    }
    if lower.starts_with("panel ") || lower.starts_with("panel:") {
        return WhyClass::PanelTag;
    }
    if lower.starts_with("as in ") {
        return WhyClass::Like;
    }
    WhyClass::Other
}

fn query_takes(
    row: &NameRow,
    sources: &[NameSource],
    blocks: &[String],
    classes: &[WhyClass],
    var_kinds: &[String],
) -> bool {
    (sources.is_empty() || sources.contains(&row.source))
        && (blocks.is_empty()
            || blocks
                .iter()
                .any(|block| canonical(block) == row.var.block.to_ascii_uppercase()))
        && (classes.is_empty() || classes.contains(&why_class(&row.why)))
        && (var_kinds.is_empty() || var_kinds.iter().any(|kind| var_kind_matches(row, kind)))
}

/// The area or variable section a row names: `I`/`IW`/`PIW` for a symbol,
/// `IN`/`OUT`/`STAT`/`TEMP` for a block variable.
fn var_kind_of(row: &NameRow) -> String {
    let var = row.var.var.trim();
    let head = if row.var.block.eq_ignore_ascii_case(SYMBOLS) {
        var.split_whitespace().next().unwrap_or("")
    } else {
        var.split(['.', '[']).next().unwrap_or("")
    };
    head.chars()
        .take_while(|c| c.is_ascii_alphabetic() || *c == '_')
        .collect::<String>()
        .to_ascii_uppercase()
}

fn var_kind_matches(row: &NameRow, wanted: &str) -> bool {
    let actual = var_kind_of(row);
    let asked = wanted.trim().to_ascii_uppercase();
    if actual.is_empty() || asked.is_empty() {
        return false;
    }
    actual == asked
        || (matches!(asked.as_str(), "I" | "Q" | "M" | "PI" | "PQ")
            && actual
                .strip_prefix(&asked)
                .is_some_and(|rest| matches!(rest, "B" | "W" | "D")))
}

fn decide_selected(
    path: &Path,
    store: &mut Store,
    rows: &mut [NameRow],
    at_of: &BTreeMap<i64, usize>,
    ids: &[i64],
    accept: bool,
) -> Result<(), Failure> {
    // each program and block is read once for the whole batch, and the
    // accepted names are updated in memory as `ids` gives them: an IO list's
    // thousands of names are accepted in one call, not one project read per
    // id
    let mut programs: BTreeMap<String, ProgramState> = BTreeMap::new();
    for &id in ids {
        let Some(&at) = at_of.get(&id) else {
            return Err(Failure::input(format!("no proposal #{id} waits")));
        };
        if rows[at].status != NameStatus::Proposed {
            return Err(Failure::input(format!("no proposal #{id} waits")));
        }
        if accept {
            let row = rows[at].clone();
            if !programs.contains_key(&row.var.program) {
                let scope = scope(path, Some(&row.var.program))?;
                let names = Names::of_rows(rows, &row.var.program, &[NameStatus::Accepted]);
                programs.insert(
                    row.var.program.clone(),
                    ProgramState {
                        scope,
                        names,
                        blocks: BTreeMap::new(),
                    },
                );
            }
            let state = programs.get_mut(&row.var.program).expect("inserted above");
            if !state.blocks.contains_key(&row.var.block) {
                let list = variables(&state.scope, &row.var.block, &state.names)?;
                let index = VariableIndex::new(&list);
                state
                    .blocks
                    .insert(row.var.block.clone(), BlockState { list, index });
            }
            let block = state
                .blocks
                .get_mut(&row.var.block)
                .expect("inserted above");
            if row.var.block.eq_ignore_ascii_case(SYMBOLS)
                && let Some(symbol) = symbol_variable(&row.var.var)
                && block.index.position(&symbol.var).is_none()
            {
                block.list.push(symbol);
                let at = block.list.len() - 1;
                let var = &block.list[at];
                block.index.add_name(at, var);
            }
            if let Some(why) =
                name_check::stale_indexed(&row, &block.list, &state.names, &block.index)
            {
                return Err(Failure::input(format!("#{id}: {why}")));
            }
            let target = row.var.var.clone();
            if let Some(at) = block.index.position(&target)
                && let Some(v) = block.list.get(at)
            {
                let old = v.name.clone();
                let new = v.renamed(&row.name);
                let prefix = format!("{target}.");
                for (further, v) in block.list.iter_mut().enumerate() {
                    if v.var == target {
                        v.name.clone_from(&new);
                    } else if v.var.starts_with(&prefix) {
                        rename_prefix(&mut v.name, &old, &new);
                    }
                    if further == at {
                        block.index.add_name(at, v);
                    }
                }
            }
            state.names.accept_row(&row);
            rows[at].status = NameStatus::Accepted;
        }
    }
    // one transaction, as the doc says: a failure in the middle leaves every row as it was
    let decisions: Vec<(i64, bool)> = ids.iter().map(|&id| (id, accept)).collect();
    for row in store
        .decide_many(&decisions, NameSource::User)
        .map_err(failure)?
    {
        outln!("{}", row_line(&row, &row.var.var))?;
    }
    Ok(())
}

/// What one program's accepted-name checks share over a batch: its project
/// scope, the accepted names, and the variables of each block checked so far.
struct ProgramState {
    scope: Scope,
    names: Names,
    blocks: BTreeMap<String, BlockState>,
}

/// One block's variables during a decision batch, and where their names are.
struct BlockState {
    list: Vec<Variable>,
    index: VariableIndex,
}

/// `name` with its leading `old` renamed to `new`, only when one path is
/// the whole name or below it (`STAT1.x`, `STAT1[2]`).
fn rename_prefix(name: &mut String, old: &str, new: &str) {
    if name == old {
        *name = new.to_owned();
    } else if let Some(rest) = name.strip_prefix(old)
        && rest.starts_with(['.', '['])
    {
        *name = format!("{new}{rest}");
    }
}

pub(crate) fn open(path: &Path) -> Result<Store, Failure> {
    if !crate::project::is_store(path) {
        return Err(Failure::input(format!(
            "{}: names live in a .sclb (see `sclbench import`)",
            path.display()
        )));
    }
    Store::open(path).map_err(failure)
}

/// The one row `decide_many` gives back for a single decision on `id`.
fn decided(mut rows: Vec<NameRow>, id: i64) -> Result<NameRow, Failure> {
    rows.pop()
        .ok_or_else(|| failure(format!("proposal #{id} not decided")))
}

pub(crate) fn failure(error: impl std::fmt::Display) -> Failure {
    Failure::input(error.to_string())
}

/// `fb105` as the layer keys it, `FB105`.
fn canonical(block: &str) -> String {
    block.trim().to_ascii_uppercase()
}

fn find<'a>(list: &'a [Variable], var: &str, block: &str) -> Result<&'a Variable, Failure> {
    list.iter()
        .find(|v| v.var.eq_ignore_ascii_case(var))
        .or_else(|| list.iter().find(|v| v.name.eq_ignore_ascii_case(var)))
        .or_else(|| {
            // a symbol's address as typed: `M10.3`, `fb 315`
            let key = crate::symbols::symbol_key(var)?;
            list.iter().find(|v| v.is_symbol() && v.var == key)
        })
        .ok_or_else(|| {
            Failure::input(format!(
                "{block} has no variable {var} (see `sclbench vars`)"
            ))
        })
}

fn var_ref(scope: &Scope, block: &str, var: &Variable) -> VarRef {
    VarRef {
        program: scope.program.clone(),
        block: canonical(block),
        var: var.var.clone(),
    }
}

/// `#3  proposed  agent  00000001/FB105/STAT3  speed  (was STAT3)  why`
fn row_line(row: &NameRow, was: &str) -> String {
    replacing_line(row, was, &[])
}

/// [`row_line`] of a proposal put in the place of proposals `replaces`:
/// `(replaces #8, #12)` before the why. A withdrawn one says what took its
/// place: `(superseded by #265)`.
fn replacing_line(row: &NameRow, was: &str, replaces: &[i64]) -> String {
    let v = &row.var;
    let mut line = format!(
        "#{}\t{}\t{}\t{}/{}/{}\t{}",
        row.id,
        row.status.code(),
        row.source.code(),
        v.program,
        v.block,
        v.var,
        row.name
    );
    if !row.data_type.is_empty() {
        line += &format!("\t: {}", row.data_type);
    }
    if was != row.name && was != v.var {
        line += &format!("\t(was {was})");
    }
    if !replaces.is_empty() {
        line += &format!("\t(replaces {})", id_list(replaces));
    }
    if let Some(by) = row.superseded_by {
        line += &format!("\t(superseded by #{by})");
    }
    if !row.why.is_empty() {
        line += &format!("\t{}", row.why);
    }
    if let Some(comment) = crate::project::names::one_line(&row.comment) {
        line += &format!("\t// {comment}");
    }
    line
}

/// `#8, #12`.
fn id_list(ids: &[i64]) -> String {
    ids.iter()
        .map(|id| format!("#{id}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn row_json(row: &NameRow) -> serde_json::Value {
    serde_json::json!({
        "id": row.id, "program": row.var.program, "block": row.var.block,
        "var": row.var.var, "name": row.name, "comment": row.comment, "why": row.why,
        "source": row.source.code(), "status": row.status.code(), "at": row.at,
        "superseded_by": row.superseded_by, "type": row.data_type,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        BlockRange, Count, Names, NamesAsk, Users, VarUse, Variable, db_number, header,
        is_code_block, lookup_use, retyped, show_block_column, users_text, uses_text, var_matches,
    };
    use crate::project::scope_variables::has_declarations;
    use sclbench_db::{NameRow, NameSource, NameStatus, NewName, VarRef};
    use sclbench_lift::ReadWrite;
    use sclbench_s7p::{Block, BlockType, Language, Subblock, SubblockKind};

    /// An id named twice is refused with nothing decided (it used to commit
    /// the first and fail on the second).
    #[test]
    fn accept_and_reject_are_all_or_none() {
        let dir = std::env::temp_dir().join(format!("sclb-decide-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.sclb");
        let mut store = sclbench_db::Store::create(&path).unwrap();
        let v = VarRef {
            program: "00000001".into(),
            block: "FB10".into(),
            var: "IN0".into(),
        };
        let id = store
            .propose(&NewName {
                var: &v,
                name: "start",
                comment: "",
                why: "test",
                source: NameSource::Agent,
                data_type: "",
            })
            .unwrap();
        drop(store);
        assert!(super::decide(&path, &[id, id], false).is_err());
        let store = sclbench_db::Store::open(&path).unwrap();
        assert_eq!(
            store.name(id).unwrap().unwrap().status,
            NameStatus::Proposed
        );
        drop(store);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_block_range_is_one_kind_between_two_numbers() {
        let range = |kind: &str, first, last| {
            Some(BlockRange {
                kind: kind.into(),
                first,
                last,
            })
        };
        let cases = [
            ("FB10-FB20", range("FB", 10, 20)),
            ("fb10-20", range("FB", 10, 20)),
            (" DB1-DB1 ", range("DB", 1, 1)),
            ("FB10-FC20", None),
            ("FB10", None),
            ("SYMBOLS-FB2", None),
            ("FB-FB2", None),
            ("FB10-", None),
        ];
        for (text, expected) in cases {
            assert_eq!(BlockRange::parse(text).unwrap(), expected, "{text}");
        }
        assert!(BlockRange::parse("FB20-FB10").is_err());
        assert!(BlockRange::parse("db20-10").is_err());
        let r = BlockRange::parse("FB10-12").unwrap().unwrap();
        assert!(r.holds("FB", 10) && r.holds("FB", 12));
        assert!(!r.holds("FB", 13) && !r.holds("FC", 11));
    }

    #[test]
    fn a_range_keeps_the_block_column_even_when_one_block_matches() {
        assert!(!show_block_column(
            &[("FB10".into(), false)],
            &["FB10".into()]
        ));
        assert!(show_block_column(
            &[("FB10".into(), true)],
            &["FB10-FB10".into()]
        ));
        assert!(show_block_column(
            &[("FB10".into(), false), ("FB11".into(), false)],
            &["FB10".into(), "FB11".into()]
        ));
    }

    #[test]
    fn lookup_use_defaults_when_shown_has_a_symbol_accepted_lacks() {
        let sym = |key: &str| Variable {
            var: key.into(),
            section: "SYMBOL",
            declared: key.into(),
            name: key.into(),
            ty: "BOOL".into(),
            named_by: None,
        };
        let all = [sym("I 0.0")];
        let extra = sym("I 16.0");
        let (u, who) = lookup_use(&extra, &all, &[], &[]);
        assert_eq!(u, VarUse::default());
        assert!(who.is_none());
    }

    #[test]
    fn range_skips_blocks_without_declarations_only() {
        let block = |kind, number, subblocks| Block {
            problems: Vec::new(),
            id: String::new(),
            kind,
            number,
            language: Language::Other(0),
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks,
        };
        let code = |kind, interface: Vec<u8>| {
            vec![Subblock {
                attributes: 0,

                password: 0,
                kind: SubblockKind::from_code(kind),
                instance_access: None,
                language: Language::Other(0),
                code: Vec::new(),
                interface,
                extra: Vec::new(),
                lengths: [0; 3],
                local_data_length: 0,
                timestamp1: Vec::new(),
                timestamp2: Vec::new(),
                author: Vec::new(),
                family: Vec::new(),
                name: Vec::new(),
                version: Vec::new(),
            }]
        };
        // FB without code is skipped; FB with code is kept
        assert!(!has_declarations(&block(BlockType::Fb, 1, vec![])));
        assert!(has_declarations(&block(BlockType::Fb, 1, code(14, vec![]))));
        // DB without an origin header (or an instance DB) is skipped
        assert!(!has_declarations(&block(
            BlockType::Db,
            1,
            code(10, vec![])
        )));
        // OB has no named variables
        assert!(!has_declarations(&block(BlockType::Ob, 1, code(8, vec![]))));
    }

    #[test]
    fn proposed_names_carry_proposed_comments() {
        let row = NameRow {
            id: 1,
            var: VarRef {
                program: "00000001".into(),
                block: "DB29".into(),
                var: "STAT9".into(),
            },
            name: "SiloSpareCmd".into(),
            comment: "only cleared".into(),
            why: "test".into(),
            source: NameSource::Agent,
            status: NameStatus::Proposed,
            data_type: String::new(),
            at: String::new(),
            superseded_by: None,
        };
        let accepted = Names::of_rows(
            std::slice::from_ref(&row),
            "00000001",
            &[NameStatus::Accepted],
        );
        let shown = Names::of_rows(
            std::slice::from_ref(&row),
            "00000001",
            &[NameStatus::Accepted, NameStatus::Proposed],
        );
        assert_eq!(accepted.comment("DB29", "STAT9"), "");
        assert_eq!(shown.comment("DB29", "STAT9"), "only cleared");
    }

    /// Only the author's own proposal waiting under the same name and
    /// comment with another type is the one `rename --type` retypes.
    #[test]
    fn a_type_given_to_a_name_waiting_replaces_that_proposal() {
        let var = |v: &str| VarRef {
            program: "00000001".into(),
            block: "SYMBOLS".into(),
            var: v.into(),
        };
        let row = |id, v: &str, name: &str, data_type: &str, status, source| NameRow {
            id,
            var: var(v),
            name: name.into(),
            comment: String::new(),
            why: String::new(),
            source,
            status,
            at: String::new(),
            superseded_by: None,
            data_type: data_type.into(),
        };
        use NameSource::{Agent, User};
        use NameStatus::{Accepted, Proposed};
        let rows = [
            row(1, "MW 12", "speed", "", Proposed, Agent),
            row(2, "MW 12", "speed", "", Proposed, User),
            row(3, "MW 12", "rate", "", Proposed, Agent),
            row(4, "MW 12", "speed", "", Accepted, Agent),
            row(5, "MW 14", "speed", "", Proposed, Agent),
            row(6, "MW 12", "speed", "INT", Proposed, Agent),
        ];
        let mw12 = var("MW 12");
        let new = |data_type| NewName {
            var: &mw12,
            name: "speed",
            comment: "",
            why: "",
            source: Agent,
            data_type,
        };
        assert_eq!(retyped(&rows, &new("DINT")), [1, 6]);
        assert_eq!(retyped(&rows, &new("INT")), [1]);
        assert!(retyped(&rows, &new("")).is_empty());
    }

    #[test]
    fn a_db_is_counted_and_its_users_listed() {
        // (block, DB number)
        let cases = [
            ("DB15", Some(15)),
            ("db 7", None),
            ("db7", Some(7)),
            ("DB", None),
            ("FB15", None),
            ("DB70000", None),
        ];
        for (block, number) in cases {
            assert_eq!(db_number(block), number, "{block}");
        }
        let who = Users {
            writers: vec!["FC2".into()],
            readers: vec!["FB10".into(), "FB12".into()],
            maybe: vec![],
        };
        assert_eq!(users_text(&who), "\twriters FC2\treaders FB10, FB12");
        assert_eq!(users_text(&Users::default()), "");
    }

    #[test]
    fn a_var_filter_takes_the_members_and_a_typed_address() {
        // (var of the layer, asked, taken)
        let cases = [
            ("STAT2", "STAT2", true),
            ("STAT2.STAT5", "STAT2", true),
            ("STAT2[3].STAT1", "stat2", true),
            ("STAT21", "STAT2", false),
            ("STAT2", "STAT2.STAT5", false),
            ("M 10.3", "M10.3", true),
            ("M 10.3", "M 10.3", true),
            ("M 10.3", "M10", false),
            ("FB 315", "fb315", true),
            ("DB 15", "DB15", true),
        ];
        for (var, asked, taken) in cases {
            assert_eq!(var_matches(var, asked), taken, "{var} {asked}");
        }
    }

    #[test]
    fn only_code_blocks_are_counted() {
        // (block, counted)
        let cases = [
            ("FB10", true),
            ("fc7", true),
            (" FB10 ", true),
            ("DB15", false),
            ("SYMBOLS", false),
            ("FB", false),
            ("FB1x", false),
        ];
        for (block, want) in cases {
            assert_eq!(is_code_block(block), want, "{block}");
        }
    }

    /// `names --source` takes one source, or several, and none for all:
    /// (sources asked, the sources of the four rows the ask takes).
    #[test]
    fn the_names_of_a_source_are_asked_for_by_name() {
        let row = |id, source| NameRow {
            id,
            var: VarRef {
                program: "p".into(),
                block: "FB1".into(),
                var: "STAT3".into(),
            },
            name: format!("n{id}"),
            comment: String::new(),
            why: String::new(),
            source,
            status: NameStatus::Proposed,
            at: String::new(),
            superseded_by: None,
            data_type: String::new(),
        };
        use NameSource::{Agent, IoTruth, Llm, Offline, User};
        let rows = [
            row(1, User),
            row(2, Agent),
            row(3, Llm),
            row(4, IoTruth),
            row(5, Offline),
        ];
        let taken = |sources: &[NameSource]| {
            let ask = NamesAsk {
                sources,
                ..NamesAsk::default()
            };
            rows.iter()
                .filter(|r| ask.takes(r))
                .map(|r| r.source.code())
                .collect::<Vec<_>>()
        };
        let cases: [(&[NameSource], &[&str]); 5] = [
            (&[], &["user", "agent", "llm", "io-truth", "offline"]),
            (&[IoTruth], &["io-truth"]),
            (&[Offline], &["offline"]),
            (&[Agent, Llm], &["agent", "llm"]),
            (&[User], &["user"]),
        ];
        for (sources, want) in cases {
            assert_eq!(taken(sources), want, "{sources:?}");
        }
    }

    /// The header row of `vars` names the columns the rows below carry: the
    /// use counts of an FC or FB, the users of a DB's members, and the block
    /// over several blocks.
    #[test]
    fn the_header_names_the_columns_of_the_rows() {
        let cases = [
            ((false, false), "# var\tsection\tname\ttype\town\tothers"),
            (
                (true, false),
                "# var\tsection\tname\ttype\twriters\treaders\tmaybe",
            ),
            (
                (false, true),
                "# block\tvar\tsection\tname\ttype\town\tothers",
            ),
        ];
        for ((db, several), want) in cases {
            assert_eq!(header(db, several), want);
        }
    }

    #[test]
    fn the_counts_read_as_columns() {
        let count = |reads, writes, at_least| {
            Some(Count {
                rw: ReadWrite { reads, writes },
                at_least,
            })
        };
        let used = |own, others| VarUse {
            own,
            others,
            unused: false,
        };
        // (uses, text)
        let cases = [
            (used(count(3, 1, false), count(0, 2, false)), "r3 w1\tr0 w2"),
            (used(count(3, 0, true), None), "r3+ w0+\t-"),
            (used(None, None), "-\t-"),
            (
                VarUse {
                    unused: true,
                    ..used(count(0, 0, false), count(0, 0, false))
                },
                "unused\tunused",
            ),
            (
                VarUse {
                    unused: true,
                    ..used(count(0, 0, false), None)
                },
                "unused\t-",
            ),
        ];
        for (u, want) in cases {
            assert_eq!(uses_text(&u), want);
        }
    }
}
