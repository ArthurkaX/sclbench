//! `sclbench propose --file`: an agent's names for many variables at once.
//! Each entry is checked as `rename` checks it, against the block as it
//! would be with the entries before it taken, so two entries of one batch
//! cannot give a block the same name twice. The entries that pass are
//! stored as proposals; the refused ones are listed with the reason, one
//! line per entry in file order, and the command exits 1. An entry without
//! a why is proposed with a warning line: the reviewer decides on the why.
//! An entry for a variable with a proposal waiting is proposed beside it
//! with a note line, or with `--replace` in its place: the earlier one is
//! withdrawn, so the reviewer sees the corrected proposal alone. An entry
//! for a block a build writes no source for is stored as any other; the
//! batch ends with one `kept` line naming the blocks, as a project of a few
//! hundred would otherwise print a line per entry: the decision on the name
//! is not the builder's.

use super::{failure, open, replacing_line, var_ref};
use crate::project::{
    lift_check::{Lifter, Loaded},
    name_check,
    variables::{Scope, Variable, scope},
};
use crate::{
    exit::Failure,
    project::{names::Names, scope_variables::variables},
};
use sclbench_db::{NameRow, NameSource, NameStatus, NewName, VarRef};
use std::{collections::BTreeMap, io::Read as _, path::Path};

/// One entry of the file.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub block: String,
    /// The positional name (STAT3) or the name shown now.
    pub var: String,
    pub name: String,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub comment: String,
    /// The block folder id; needed when the project has several.
    #[serde(default)]
    pub folder: Option<String>,
    /// A symbol's data type, as `rename --type` gives it (`INT` for
    /// `MW 12`); the name it has already with a type changes only the type.
    #[serde(default, rename = "type")]
    pub data_type: Option<String>,
}

/// The variables of one block as the batch leaves them, and the
/// positional names an entry has named already.
#[derive(Clone)]
pub(crate) struct Block {
    list: Vec<Variable>,
    named: Vec<String>,
    /// The names the program's symbols wait for already (key, name).
    proposals: Vec<(String, String)>,
    /// The comments the layer gives, by positional name.
    comments: BTreeMap<String, String>,
    /// Why a build writes no source for the block, so its names are left
    /// out of the sources; none when it does, and for a DB or a UDT.
    left_out: Option<String>,
}

impl Block {
    /// Names variable `var` of the block `name` (with `comment` and, for a
    /// symbol, `data_type`), or says why not; the type checked comes back
    /// with the variable, empty for none. The name a variable has already
    /// is taken with a new comment or type, as `rename` takes it.
    fn take(
        &mut self,
        block: &str,
        var: &str,
        name: &str,
        comment: &str,
        data_type: Option<&str>,
    ) -> Result<(Variable, String), String> {
        crate::project::globals::admit_symbol(&mut self.list, block, var);
        let var = super::find(&self.list, var, block)
            .map_err(|f| f.message())?
            .clone();
        if self.named.contains(&var.var) {
            return Err(format!("{} is named earlier in the file", var.var));
        }
        let current = self.comments.get(&var.var).map_or("", String::as_str);
        let data_type = data_type
            .map(|ty| name_check::symbol_data_type(ty, &var))
            .transpose()?;
        let type_only =
            var.shown_leaf() == name && data_type.as_ref().is_some_and(|ty| *ty != var.ty);
        let refusal = name_check::refusal(name, &var, &self.list)
            .or_else(|| name_check::proposed_elsewhere(name, &var, &self.proposals))
            .filter(|_| !name_check::comment_only(name, comment, &var, current))
            .filter(|_| !type_only)
            .or_else(|| name_check::comment_refusal(comment, &var));
        if let Some(why) = refusal {
            return Err(why);
        }
        self.named.push(var.var.clone());
        if let Some(v) = self.list.iter_mut().find(|v| v.var == var.var) {
            v.name = v.renamed(name);
        }
        Ok((var, data_type.unwrap_or_default()))
    }

    /// Drops the waiting symbol proposals of `var` whose names were
    /// superseded by `--replace`, so a later entry in the same batch can
    /// reuse a freed symbol name.
    pub(crate) fn drop_replaced(&mut self, var: &str, replaced_names: &[&str]) {
        self.proposals.retain(|(other, name)| {
            other != var || !replaced_names.iter().any(|r| r.eq_ignore_ascii_case(name))
        });
    }
}

/// What a batch prints besides its refusals and its summary, which it
/// always prints. Chosen by a flag, not by the batch's length: an agent or a
/// script reads the same lines for the same batch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Output {
    /// A line per entry: its `#id` (`ok` on a dry run), and the warnings
    /// and notes.
    #[default]
    Every,
    /// The warnings and notes (`no-why`, `note`), no line per entry.
    Quiet,
    /// Nothing more: the summary counts the warnings and notes.
    Refused,
}

/// The lines a batch prints for an entry it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    /// `ok` of a dry run, `#id` of a real one.
    Entry,
    /// `no-why` and `note`.
    Note,
}

impl Output {
    fn shows(self, line: Line) -> bool {
        match (self, line) {
            (Output::Every, _) => true,
            (Output::Quiet, Line::Note) => true,
            (Output::Quiet, Line::Entry) | (Output::Refused, _) => false,
        }
    }

    /// `--refused` wins over `--quiet`.
    pub fn of(quiet: bool, refused: bool) -> Self {
        match (refused, quiet) {
            (true, _) => Output::Refused,
            (false, true) => Output::Quiet,
            (false, false) => Output::Every,
        }
    }
}

/// How a batch is stored and told.
#[derive(Debug, Clone, Copy, Default)]
pub struct Batch {
    pub output: Output,
    /// Withdraw the agent's proposals waiting for a variable an entry
    /// names: the entry takes their place.
    pub replace: bool,
    /// Check every entry and tell as a real run would, store nothing: a
    /// file with a refused name is found before any of it is written.
    pub dry_run: bool,
}

pub fn run(path: &Path, file: &Path, folder: Option<&str>, batch: Batch) -> Result<(), Failure> {
    let entries = read_entries(file)?;
    propose_all(path, &entries, folder, batch)
}

/// What a batch came to, for its summary line.
#[derive(Default)]
struct Tally {
    proposed: usize,
    refused: usize,
    without_why: usize,
    /// Entries proposed in the place of earlier proposals.
    replacing: usize,
    /// Entries proposed beside earlier proposals still waiting.
    beside: usize,
    /// Entries for a block a build writes no source for: the names are left
    /// out of the sources (the copy keeps its own). The blocks, each once, in
    /// the order their names come.
    left_out: Vec<String>,
    /// Nothing was stored: the summary says would be proposed.
    dry_run: bool,
}

/// The proposals waiting for an entry's variable when the batch began.
struct Earlier<'a> {
    /// Withdrawn for the entry (`--replace`): the agent's own.
    replaced: Vec<i64>,
    /// Left waiting beside it.
    beside: Vec<&'a NameRow>,
}

impl<'a> Earlier<'a> {
    fn of(rows: &'a [NameRow], var: &VarRef, replace: bool) -> Self {
        let (replaced, beside): (Vec<&NameRow>, Vec<&NameRow>) = rows
            .iter()
            .filter(|row| row.status == NameStatus::Proposed && row.var == *var)
            .partition(|row| replace && row.source == NameSource::Agent);
        Earlier {
            replaced: replaced.iter().map(|row| row.id).collect(),
            beside,
        }
    }
}

/// Checks and stores `entries` in order: a line per refused entry, per
/// entry proposed without a why and per entry proposed beside another
/// proposal waiting, a row line per proposal with `Output::Every`, then the
/// summary; exit 1 when any is refused.
pub(super) fn propose_all(
    path: &Path,
    entries: &[Entry],
    folder: Option<&str>,
    batch: Batch,
) -> Result<(), Failure> {
    let mut store = open(path)?;
    // the proposals waiting before the batch: an entry's own variable is
    // named once in it, so no entry meets another's proposal here
    let rows = store.names(None).map_err(failure)?;
    let mut scopes: BTreeMap<Option<String>, Scope> = BTreeMap::new();
    let mut blocks: BTreeMap<(String, String), Block> = BTreeMap::new();
    let mut lifts: BTreeMap<String, Loaded> = BTreeMap::new();
    let mut tally = Tally {
        dry_run: batch.dry_run,
        ..Tally::default()
    };
    for (at, entry) in entries.iter().enumerate() {
        let CheckedEntry {
            scope,
            var,
            data_type,
            left_out,
        } = match check_entry(
            path,
            entry.folder.as_deref().or(folder),
            entry,
            &rows,
            &mut scopes,
            &mut blocks,
            &mut lifts,
        ) {
            Ok(found) => found,
            Err(why) => {
                tally.refuse();
                outln!("refused\t{}\t{}\t{why}", at + 1, entry.label())?;
                continue;
            }
        };
        let var_ref = var_ref(scope, &entry.block, &var);
        if left_out.is_some() {
            tally.keep(&super::canonical(&entry.block));
        }
        let earlier = Earlier::of(&rows, &var_ref, batch.replace);
        if !earlier.replaced.is_empty() {
            drop_replaced(
                &earlier.replaced,
                &rows,
                &scope.program,
                &entry.block,
                &var.var,
                &mut blocks,
            );
        }
        let notes = Notes::of(entry, &earlier);
        write_proposal(
            &mut store,
            ProposalWrite {
                var_ref: &var_ref,
                entry,
                data_type: &data_type,
                earlier: &earlier,
                notes: &notes,
                var_name: &var.name,
                index: at + 1,
            },
            batch,
            &mut tally,
        )?;
    }
    // the names a build leaves out, one line for the batch
    if let Some(line) = tally.left_out_line() {
        outln!("{line}")?;
    }
    match tally.summary(entries.len()) {
        Ok(line) => outln!("{line}"),
        Err(message) => Err(Failure::input(message)),
    }
}

fn drop_replaced(
    replaced: &[i64],
    rows: &[sclbench_db::NameRow],
    program: &str,
    block_name: &str,
    var: &str,
    blocks: &mut BTreeMap<(String, String), Block>,
) {
    let replaced_names: Vec<&str> = rows
        .iter()
        .filter(|r| replaced.contains(&r.id))
        .map(|r| r.name.as_str())
        .collect();
    let block_key = (program.to_owned(), super::canonical(block_name));
    if let Some(block) = blocks.get_mut(&block_key) {
        block.drop_replaced(var, &replaced_names);
    }
}

struct ProposalWrite<'a> {
    var_ref: &'a sclbench_db::VarRef,
    entry: &'a Entry,
    data_type: &'a str,
    earlier: &'a Earlier<'a>,
    notes: &'a Notes,
    var_name: &'a str,
    index: usize,
}

fn write_proposal(
    store: &mut sclbench_db::Store,
    p: ProposalWrite<'_>,
    batch: Batch,
    tally: &mut Tally,
) -> Result<(), Failure> {
    if batch.dry_run {
        tally.count(p.entry, p.earlier);
        if batch.output.shows(Line::Entry) {
            outln!("{}", p.notes.verdict(p.index, p.entry))?;
        }
        return Ok(());
    }
    let new = NewName {
        var: p.var_ref,
        name: &p.entry.name,
        comment: &p.entry.comment,
        why: &p.entry.why,
        source: NameSource::Agent,
        data_type: p.data_type,
    };
    let id = match p.earlier.replaced.as_slice() {
        [] => store.propose(&new),
        ids => store.supersede(&new, ids),
    }
    .map_err(failure)?;
    let row = store
        .name(id)
        .map_err(failure)?
        .ok_or_else(|| failure(id))?;
    tally.count(p.entry, p.earlier);
    if batch.output.shows(Line::Note) {
        for line in entry_notes(p.index, p.entry, p.notes) {
            outln!("{line}")?;
        }
    }
    if batch.output.shows(Line::Entry) {
        outln!("{}", replacing_line(&row, p.var_name, &p.earlier.replaced))?;
    }
    Ok(())
}

/// What a real run would say about an entry, kept apart from its wording so
/// a dry run gives the same facts in one line: no why, a name beside
/// earlier ones waiting, a block the build leaves out.
#[derive(Default)]
struct Notes {
    /// The entry has no why.
    no_why: bool,
    /// The proposals waiting for the same variable, id and name.
    beside: Vec<(i64, String)>,
}

impl Notes {
    fn of(entry: &Entry, earlier: &Earlier<'_>) -> Self {
        Self {
            no_why: entry.why.trim().is_empty(),
            beside: earlier
                .beside
                .iter()
                .map(|row| (row.id, row.name.clone()))
                .collect(),
        }
    }

    /// The line a dry run prints for entry `n`: its verdict and these notes
    /// as phrases, one line per entry.
    fn verdict(&self, n: usize, entry: &Entry) -> String {
        let mut line = format!("ok\t{n}\t{}", entry.label());
        let mut phrases = Vec::new();
        if self.no_why {
            phrases.push("no why: the reviewer needs the evidence".to_owned());
        }
        if !self.beside.is_empty() {
            let waiting = self
                .beside
                .iter()
                .map(|(id, name)| format!("#{id} {name}"))
                .collect::<Vec<_>>()
                .join(", ");
            phrases.push(format!("beside the proposal waiting {waiting}"));
        }
        if !phrases.is_empty() {
            line += &format!("\t{}", phrases.join("; "));
        }
        line
    }
}

/// The warning and note lines of entry `n` (from 1), proposed: one for a
/// name without a why, one for a block whose names the build leaves out, one
/// for a name proposed beside an earlier one.
fn entry_notes(n: usize, entry: &Entry, notes: &Notes) -> Vec<String> {
    let mut lines = Vec::new();
    if notes.no_why {
        lines.push(format!("no-why\t{n}\t{}\t{NO_WHY}", entry.label()));
    }
    if !notes.beside.is_empty() {
        let waiting = notes
            .beside
            .iter()
            .map(|(id, name)| format!("#{id} {name}"))
            .collect::<Vec<_>>()
            .join(", ");
        lines.push(format!(
            "note\t{n}\t{}\talso waiting for {}: {waiting} ({BESIDE})",
            entry.label(),
            entry.var
        ));
    }
    lines
}

/// The rest of the note on a proposal made beside others waiting.
const BESIDE: &str = "the reviewer sees both; `propose --replace` puts a corrected one in the place of the earlier, `sclbench withdraw` takes one back";

/// The warning on a proposal without a why: the reviewer sees the name
/// and its why, not the agent's reading of the code.
const NO_WHY: &str = "proposed without a why: the reviewer decides on the evidence, give it (the call, the symbol, the use the name rests on)";

impl Tally {
    fn refuse(&mut self) {
        self.refused += 1;
    }

    /// An entry for a block a build writes no source for.
    fn keep(&mut self, block: &str) {
        if !self.left_out.iter().any(|seen| seen == block) {
            self.left_out.push(block.to_owned());
        }
    }

    fn count(&mut self, entry: &Entry, earlier: &Earlier<'_>) {
        self.proposed += 1;
        self.without_why += usize::from(entry.why.trim().is_empty());
        self.replacing += usize::from(!earlier.replaced.is_empty());
        self.beside += usize::from(!earlier.beside.is_empty());
    }

    /// The batch's `kept` line, for the blocks a build writes no source
    /// for; none when the run kept none.
    fn left_out_line(&self) -> Option<String> {
        match self.left_out.is_empty() {
            true => None,
            false => Some(format!(
                "kept\t{}",
                crate::project::lift_check::left_out_summary(self.left_out.len(), &self.left_out)
            )),
        }
    }

    /// The last line: printed, or the failure's message when any entry
    /// was refused.
    fn summary(&self, entries: usize) -> Result<String, String> {
        let mut without = match self.without_why {
            0 => String::new(),
            n => format!(", {n} without why"),
        };
        if self.replacing > 0 {
            without += &format!(", {} in place of earlier ones", self.replacing);
        }
        if self.beside > 0 {
            without += &format!(", {} beside earlier ones waiting", self.beside);
        }

        let (done, others) = match self.dry_run {
            true => (
                "would be proposed, nothing written",
                "the others would pass",
            ),
            false => ("proposed", "the others proposed"),
        };
        match self.refused {
            0 => Ok(format!("{} {done}, 0 refused{without}", self.proposed)),
            refused => Err(format!(
                "{refused} of {entries} names refused, {others}{without}"
            )),
        }
    }
}

impl Entry {
    /// `FB10 STAT3 → speed`, as the warning and refusal lines name it.
    fn label(&self) -> String {
        format!("{} {} → {}", self.block, self.var, self.name)
    }
}

fn read_entries(file: &Path) -> Result<Vec<Entry>, Failure> {
    let mut text = String::new();
    let read = match file.as_os_str() == "-" {
        true => std::io::stdin().read_to_string(&mut text).map(|_| ()),
        false => std::fs::read_to_string(file).map(|t| text = t),
    };
    read.map_err(|e| Failure::input(format!("{}: {e}", file.display())))?;
    serde_json::from_str(&text).map_err(|e| {
        Failure::input(format!(
            "{}: {e} (a JSON array of {{block, var, name, why, comment, folder, type}})",
            file.display()
        ))
    })
}

pub(crate) struct CheckedEntry<'s> {
    pub(crate) scope: &'s Scope,
    pub(crate) var: Variable,
    pub(crate) data_type: String,
    pub(crate) left_out: Option<String>,
}

/// The scope and variable of `entry`, or why its name is refused; a name
/// that passes counts as taken for the entries after it.
pub(crate) fn check_entry<'s>(
    path: &Path,
    folder: Option<&str>,
    entry: &Entry,
    rows: &[sclbench_db::NameRow],
    scopes: &'s mut BTreeMap<Option<String>, Scope>,
    blocks: &mut BTreeMap<(String, String), Block>,
    lifts: &mut BTreeMap<String, Loaded>,
) -> Result<CheckedEntry<'s>, String> {
    let key = folder.map(str::to_owned);
    if !scopes.contains_key(&key) {
        let s = scope(path, folder).map_err(|f| f.message())?;
        scopes.insert(key.clone(), s);
    }
    let scope = &scopes[&key];
    if !lifts.contains_key(&scope.program) {
        let loaded = crate::project::lift_check::load(path, Some(&scope.program))
            .map_err(|f| f.message())?;
        lifts.insert(scope.program.clone(), loaded);
    }
    let block_key = (scope.program.clone(), super::canonical(&entry.block));
    if !blocks.contains_key(&block_key) {
        let names = Names::of_rows(rows, &scope.program, &[NameStatus::Accepted]);
        let list = variables(scope, &entry.block, &names).map_err(|f| f.message())?;
        let comments = names.comments(&block_key.1).cloned().unwrap_or_default();
        let (list_blocks, udts) = &lifts[&scope.program];
        let left_out = Lifter::of(list_blocks, udts, &names).left_out(&entry.block);
        blocks.insert(
            block_key.clone(),
            Block {
                list,
                named: Vec::new(),
                proposals: name_check::symbol_proposals(rows, &scope.program),
                comments,
                left_out,
            },
        );
    }
    let block = blocks
        .get_mut(&block_key)
        .expect("the block was inserted above");
    let (var, data_type) = block.take(
        &entry.block,
        &entry.var,
        &entry.name,
        &entry.comment,
        entry.data_type.as_deref(),
    )?;
    Ok(CheckedEntry {
        scope,
        var,
        data_type,
        left_out: block.left_out.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::{Block, Earlier, Entry, Line, Notes, Output, Tally, entry_notes};
    use crate::project::variables::Variable;
    use sclbench_db::{NameRow, NameSource, NameStatus, VarRef};

    #[test]
    fn replace_frees_a_symbol_name_for_a_later_entry_in_the_batch() {
        let sym = |key: &str| Variable {
            var: key.into(),
            section: "SYMBOL",
            declared: key.into(),
            name: key.into(),
            ty: "BOOL".into(),
            named_by: None,
        };
        let mut block = Block {
            list: vec![sym("M 10.0"), sym("M 10.1")],
            named: Vec::new(),
            proposals: vec![("M 10.0".into(), "OldSym".into())],
            comments: Default::default(),
            left_out: None,
        };
        // without drop_replaced, M 10.1 cannot claim OldSym
        assert!(block.take("SYMBOLS", "M 10.1", "OldSym", "", None).is_err());
        // M 10.0 takes a new name and frees OldSym under --replace
        assert!(block.take("SYMBOLS", "M 10.0", "NewSym", "", None).is_ok());
        block.drop_replaced("M 10.0", &["OldSym"]);
        // now M 10.1 can claim OldSym in the same batch
        assert!(block.take("SYMBOLS", "M 10.1", "OldSym", "", None).is_ok());
    }

    #[test]
    fn the_summary_counts_the_proposals_without_why() {
        let tally = |proposed, refused, without_why| Tally {
            proposed,
            refused,
            without_why,
            ..Tally::default()
        };
        let cases = [
            (tally(3, 0, 0), Ok("3 proposed, 0 refused")),
            (
                Tally {
                    dry_run: true,
                    ..tally(3, 0, 1)
                },
                Ok("3 would be proposed, nothing written, 0 refused, 1 without why"),
            ),
            (
                Tally {
                    dry_run: true,
                    ..tally(2, 1, 0)
                },
                Err("1 of 3 names refused, the others would pass"),
            ),
            (tally(3, 0, 2), Ok("3 proposed, 0 refused, 2 without why")),
            (
                tally(2, 1, 1),
                Err("1 of 3 names refused, the others proposed, 1 without why"),
            ),
            (
                Tally {
                    replacing: 2,
                    beside: 1,
                    ..tally(3, 0, 0)
                },
                Ok(
                    "3 proposed, 0 refused, 2 in place of earlier ones, 1 beside earlier ones waiting",
                ),
            ),
        ];
        for (tally, expected) in cases {
            let entries = tally.proposed + tally.refused;
            assert_eq!(
                tally.summary(entries),
                expected.map(str::to_owned).map_err(str::to_owned)
            );
        }
    }

    #[test]
    fn a_batch_sees_its_earlier_names_taken() {
        let variable = |var: &str| Variable {
            var: var.into(),
            section: "VAR",
            declared: var.into(),
            name: var.into(),
            ty: "INT".into(),
            named_by: None,
        };
        let mut block = Block {
            list: vec![
                variable("STAT0"),
                variable("STAT1"),
                variable("STAT2"),
                variable("STAT3"),
            ],
            named: Vec::new(),
            proposals: Vec::new(),
            comments: [("STAT3".to_owned(), "rpm".to_owned())].into(),
            left_out: None,
        };
        // (var, name, comment, taken)
        let cases = [
            ("STAT0", "speed", "", true),
            ("STAT1", "Speed", "", false),
            ("STAT0", "rate", "", false),
            ("speed", "rate", "", false),
            ("STAT1", "rate", "", true),
            ("STAT2", "STAT0", "", false),
            ("STAT9", "x", "", false),
            // the name it has with a new comment, not with the same one
            ("STAT3", "STAT3", "rpm", false),
            ("STAT3", "STAT3", "1/min", true),
        ];
        for (var, name, comment, taken) in cases {
            let got = block.take("FB1", var, name, comment, None);
            assert_eq!(got.is_ok(), taken, "{var} {name}: {got:?}");
        }
    }

    /// Only the agent's proposals waiting for the same variable are
    /// replaced; without `--replace` they stay beside the new one, noted.
    #[test]
    fn an_entry_meets_the_proposals_waiting_for_its_variable() {
        let var = |var: &str| VarRef {
            program: "00000001".into(),
            block: "FB10".into(),
            var: var.into(),
        };
        let row = |id, v: &str, status, source| NameRow {
            id,
            var: var(v),
            name: format!("name{id}"),
            comment: String::new(),
            why: String::new(),
            source,
            status,
            at: String::new(),
            superseded_by: None,
            data_type: String::new(),
        };
        use NameSource::{Agent, User};
        use NameStatus::{Accepted, Proposed, Rejected};
        let rows = [
            row(1, "STAT3", Proposed, Agent),
            row(2, "STAT3", Accepted, User),
            row(3, "STAT3", Rejected, Agent),
            row(4, "STAT4", Proposed, Agent),
            row(5, "STAT3", Proposed, User),
            row(6, "STAT3", Proposed, Agent),
        ];
        let ids = |e: &Earlier<'_>| e.beside.iter().map(|r| r.id).collect::<Vec<_>>();
        let replacing = Earlier::of(&rows, &var("STAT3"), true);
        assert_eq!(
            (replacing.replaced.clone(), ids(&replacing)),
            (vec![1, 6], vec![5])
        );
        let beside = Earlier::of(&rows, &var("STAT3"), false);
        assert_eq!(
            (beside.replaced.clone(), ids(&beside)),
            (vec![], vec![1, 5, 6])
        );
        let entry = Entry {
            block: "FB10".into(),
            var: "STAT3".into(),
            name: "speed".into(),
            why: "the setpoint".into(),
            comment: String::new(),
            folder: None,
            data_type: None,
        };
        let waiting = Notes::of(&entry, &beside);
        let notes = entry_notes(2, &entry, &waiting);
        assert_eq!(notes.len(), 1);
        assert!(
            notes[0].starts_with("note\t2\tFB10 STAT3 → speed\talso waiting for STAT3: #1 name1, #5 name5, #6 name6 ("),
            "{}",
            notes[0]
        );
        let other = Earlier::of(&rows, &var("STAT9"), false);
        assert!(entry_notes(2, &entry, &Notes::of(&entry, &other)).is_empty());
    }

    /// A dry run prints one line per entry: the verdict, then what a real
    /// run would say about it, each in a phrase.
    /// The refusals and the summary are printed whatever the output; the
    /// rest by the flags, `--refused` over `--quiet`.
    #[test]
    fn each_output_prints_its_lines() {
        let cases = [
            // quiet, refused, entry lines, notes
            (false, false, true, true),
            (true, false, false, true),
            (false, true, false, false),
            (true, true, false, false),
        ];
        for (quiet, refused, entry, note) in cases {
            let output = Output::of(quiet, refused);
            assert_eq!(output.shows(Line::Entry), entry, "{output:?}");
            assert_eq!(output.shows(Line::Note), note, "{output:?}");
        }
    }

    #[test]
    fn a_dry_run_gives_one_line_per_entry() {
        let entry = Entry {
            block: "FB10".into(),
            var: "STAT3".into(),
            name: "speed".into(),
            why: String::new(),
            comment: String::new(),
            folder: None,
            data_type: None,
        };
        let beside = Earlier::of(&[], &multi_var("STAT3"), false);
        let notes = Notes::of(&entry, &beside);
        assert_eq!(
            notes.verdict(2, &entry),
            "ok\t2\tFB10 STAT3 → speed\tno why: the reviewer needs the evidence"
        );
        // a passing entry with nothing to say is its name alone
        let plain = Entry {
            why: "the setpoint".into(),
            ..entry
        };
        let quiet = Notes::of(&plain, &Earlier::of(&[], &multi_var("STAT3"), false));
        assert_eq!(quiet.verdict(1, &plain), "ok\t1\tFB10 STAT3 → speed");
    }

    /// The names a build leaves out come as one line for the batch, the
    /// blocks each once however many entries name them: (blocks, names,
    /// line).
    #[test]
    fn the_batch_says_the_blocks_it_leaves_out_in_one_line() {
        let cases: [(&[&str], usize, &str); 3] = [
            (
                &["FB61"],
                2,
                "2 names in 1 block left out of a build (copied as they are: not SCL, or not lifted): FB61",
            ),
            (
                &["FB61", "FB62"],
                3,
                "3 names in 2 blocks left out of a build (copied as they are: not SCL, or not lifted): FB61, FB62",
            ),
            (
                &["FB1", "FB2", "FB3", "FB4", "FB5", "FB6"],
                7,
                "7 names in 6 blocks left out of a build (copied as they are: not SCL, or not lifted): FB1, FB2, FB3, FB4, FB5 (first 5)",
            ),
        ];
        for (blocks, names, line) in cases {
            let blocks: Vec<String> = blocks.iter().map(|b| (*b).to_owned()).collect();
            assert_eq!(
                crate::project::lift_check::left_out_summary(names, &blocks),
                line
            );
        }
        // one block named twice in a batch is listed once
        let mut tally = Tally::default();
        tally.keep("FB61");
        tally.keep("FB61");
        assert_eq!(
            tally.left_out_line().as_deref(),
            Some(
                "kept\t1 name in 1 block left out of a build (copied as they are: not SCL, or not lifted): FB61"
            )
        );
    }

    fn multi_var(var: &str) -> VarRef {
        VarRef {
            program: "00000001".into(),
            block: "FB61".into(),
            var: var.into(),
        }
    }
}
