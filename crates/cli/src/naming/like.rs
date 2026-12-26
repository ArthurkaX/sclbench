//! `sclbench propose --like SOURCE TARGET`: the names of one block proposed
//! for another declared alike. A plant has many FBs and FCs copied from
//! one another (one per conveyor, per drive) whose variables mean the same
//! by position: the names worked out once for SOURCE carry over to TARGET,
//! each checked as `propose --file` checks its entries.

use super::{canonical, failure, open, propose};
use crate::{
    exit::Failure,
    project::{
        names::NONE,
        scope_variables::variables,
        variables::{Variable, scope},
    },
};
use sclbench_db::{NameRow, NameStatus};
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
};

/// Substring replacement applied to copied names and comments (`--sub FROM TO`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sub<'a> {
    pub from: &'a str,
    pub to: &'a str,
}

/// Options for `propose --like`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options<'a> {
    pub folder: Option<&'a str>,
    pub output: propose::Output,
    pub sub: Option<Sub<'a>>,
    /// Check and print every entry as a real run does, storing nothing.
    pub dry_run: bool,
}

/// What part of a block one side of `--like` names: the whole block
/// (`FB10`), the members under a STRUCT (`DB40.STAT1`), or an inclusive
/// range of sibling variables (`DB26.STAT0..STAT13`,
/// `DB40.STAT1.STAT2..STAT5`).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Scope {
    Block,
    /// The STRUCT's path (positional once resolved).
    Struct(String),
    /// An inclusive range of siblings (positional once resolved); `parent`
    /// is their enclosing STRUCT's positional path, empty at top level.
    Range {
        start: String,
        end: String,
        parent: String,
    },
}

/// One side of `--like`: a block (`FB10`), the members under one of its
/// STRUCTs (`DB40.STAT1`, also by the name shown: `DB40.rec_01`), or an
/// inclusive range of sibling variables (`DB26.STAT0..STAT13`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Side {
    block: String,
    scope: Scope,
}

impl Side {
    fn parse(text: &str) -> Result<Side, String> {
        let text = text.trim();
        let Some((block, rest)) = text.split_once('.') else {
            return Ok(Side {
                block: canonical(text),
                scope: Scope::Block,
            });
        };
        let rest = rest.trim();
        let scope = match rest.split_once("..") {
            Some((start, end)) => {
                let (start, end) = (start.trim(), end.trim());
                if start.is_empty() || end.is_empty() {
                    return Err(format!(
                        "{text}: a range needs both ends (e.g. DB26.STAT0..STAT13)"
                    ));
                }
                Scope::Range {
                    start: start.to_owned(),
                    end: end.to_owned(),
                    parent: String::new(),
                }
            }
            None => {
                if rest.is_empty() {
                    return Err(format!("{text}: missing variable name after `.`"));
                }
                Scope::Struct(rest.to_owned())
            }
        };
        Ok(Side {
            block: canonical(block),
            scope,
        })
    }

    fn is_part(&self) -> bool {
        !matches!(self.scope, Scope::Block)
    }

    /// `DB40.STAT1`, `DB26.STAT0..STAT13`, `FB10`: the why of each entry
    /// says `as in` it.
    fn label(&self) -> String {
        match &self.scope {
            Scope::Block => self.block.clone(),
            Scope::Struct(path) => format!("{}.{path}", self.block),
            Scope::Range { start, end, .. } => format!("{}.{start}..{end}", self.block),
        }
    }

    /// The layer's variable of the member at `relative` under this side.
    fn full(&self, relative: &str) -> String {
        match &self.scope {
            Scope::Block => relative.to_owned(),
            Scope::Struct(path) => format!("{path}.{relative}"),
            Scope::Range { parent, .. } if parent.is_empty() => relative.to_owned(),
            Scope::Range { parent, .. } => format!("{parent}.{relative}"),
        }
    }

    /// The members of `list` under this side, their paths relative to it;
    /// any path or range is resolved to positional names.
    fn members(&mut self, list: &[Variable]) -> Result<Vec<Variable>, String> {
        match self.scope.clone() {
            Scope::Block => Ok(list.to_vec()),
            Scope::Struct(asked) => self.struct_members(list, &asked),
            Scope::Range { start, end, .. } => self.range_members(list, &start, &end),
        }
    }

    fn struct_members(&mut self, list: &[Variable], asked: &str) -> Result<Vec<Variable>, String> {
        let idx = find_var(list, asked).ok_or_else(|| {
            format!(
                "{} has no variable {asked} (see `sclbench vars`)",
                self.block
            )
        })?;
        let path = list[idx].var.clone();
        let prefix = format!("{path}.");
        let members: Vec<Variable> = list
            .iter()
            .filter_map(|v| {
                let relative = v.var.strip_prefix(&prefix)?;
                Some(Variable {
                    var: relative.to_owned(),
                    ..v.clone()
                })
            })
            .collect();
        if members.is_empty() {
            return Err(format!("{}.{path} has no members", self.block));
        }
        self.scope = Scope::Struct(path);
        Ok(members)
    }

    fn range_members(
        &mut self,
        list: &[Variable],
        start: &str,
        end: &str,
    ) -> Result<Vec<Variable>, String> {
        let start_idx = find_var(list, start).ok_or_else(|| {
            format!(
                "{} has no variable {start} (see `sclbench vars`)",
                self.block
            )
        })?;
        let start_var = &list[start_idx];
        let parent = start_var.parent();
        let end_idx = find_end(list, start_var, end)
            .ok_or_else(|| format!("{} has no variable {end} (see `sclbench vars`)", self.block))?;
        let end_var = &list[end_idx];
        if end_var.parent() != parent {
            return Err(format!(
                "{}: {} and {} are not siblings",
                self.block, start_var.var, end_var.var
            ));
        }
        if start_idx > end_idx {
            return Err(format!(
                "{}: empty range {}..{}",
                self.block, start_var.var, end_var.var
            ));
        }
        // Include descendants when the last element of the range is a STRUCT.
        let end_prefix = format!("{}.", end_var.var);
        let mut stop = end_idx + 1;
        while list
            .get(stop)
            .is_some_and(|v| v.var.starts_with(&end_prefix))
        {
            stop += 1;
        }
        let prefix = (!parent.is_empty()).then(|| format!("{parent}."));
        let members: Vec<Variable> = list[start_idx..stop]
            .iter()
            .map(|v| Variable {
                var: match &prefix {
                    Some(p) => v.var.strip_prefix(p).unwrap_or(&v.var).to_owned(),
                    None => v.var.clone(),
                },
                ..v.clone()
            })
            .collect();
        self.scope = Scope::Range {
            start: start_var.var.clone(),
            end: end_var.var.clone(),
            parent: parent.to_owned(),
        };
        Ok(members)
    }
}

fn find_var(list: &[Variable], asked: &str) -> Option<usize> {
    list.iter()
        .position(|v| v.var.eq_ignore_ascii_case(asked))
        .or_else(|| list.iter().position(|v| v.name.eq_ignore_ascii_case(asked)))
}

/// Finds `end` directly or, when `start` is inside a STRUCT and `end` is a
/// leaf name (`DB40.STAT1.STAT2..STAT5`), under `start`'s parent.
fn find_end(list: &[Variable], start: &Variable, end: &str) -> Option<usize> {
    if let Some(idx) = find_var(list, end) {
        return Some(idx);
    }
    if end.contains('.') {
        return None;
    }
    let parent = start.parent();
    if !parent.is_empty()
        && let Some(idx) = find_var(list, &format!("{parent}.{end}"))
    {
        return Some(idx);
    }
    let (shown_parent, _) = start.name.rsplit_once('.')?;
    find_var(list, &format!("{shown_parent}.{end}"))
}

/// Proposes for `target` the names `source` has, accepted or proposed,
/// for the variables `target` has no name for yet: two FBs, FCs or DBs
/// declared alike, two STRUCTs laid out alike (`DB40.STAT1`), or two
/// sibling ranges laid out alike (`DB26.STAT0..STAT13`).
pub fn run(path: &Path, source: &str, target: &str, options: Options<'_>) -> Result<(), Failure> {
    if let Some(sub) = options.sub
        && sub.from.is_empty()
    {
        return Err(Failure::input(
            "--sub: pattern to replace must not be empty",
        ));
    }
    let mut source = Side::parse(source).map_err(Failure::input)?;
    let mut target = Side::parse(target).map_err(Failure::input)?;
    let scope = scope(path, options.folder)?;
    kinds(&source, &target).map_err(Failure::input)?;
    let source_list = variables(&scope, &source.block, &NONE)?;
    let target_list = variables(&scope, &target.block, &NONE)?;
    let source_list = source.members(&source_list).map_err(Failure::input)?;
    let target_list = target.members(&target_list).map_err(Failure::input)?;
    if source == target {
        return Err(Failure::input(format!(
            "{}: --like takes two different blocks, STRUCTs or ranges",
            source.label()
        )));
    }
    if source.block == target.block {
        let from: HashSet<String> = source_list.iter().map(|v| source.full(&v.var)).collect();
        if target_list
            .iter()
            .any(|v| from.contains(&target.full(&v.var)))
        {
            return Err(Failure::input(format!(
                "{} and {} overlap",
                source.label(),
                target.label()
            )));
        }
    }
    let compare = Compare::of(&source, &target);
    if let Some(difference) = first_difference(&source_list, &target_list, compare) {
        let (alike, between) = match compare {
            Compare::Declarations => ("declared", "blocks or ranges with the same declarations"),
            Compare::Layout => (
                "laid out",
                "STRUCTs whose members have the same types in the same order and nesting",
            ),
        };
        return Err(Failure::input(format!(
            "{} and {} are not {alike} alike (first difference: {difference}): --like copies names by position only between {between}",
            source.label(),
            target.label(),
        )));
    }
    let rows = open(path)?.names(None).map_err(failure)?;
    let like = Like {
        rows: &rows,
        program: &scope.program,
        source: &source,
        target: &target,
        sub: options.sub,
    };
    let (entries, left) = like.entries(&source_list, &target_list);
    outln!(
        "like\t{} → {}\t{} names to propose, {} named in {} already, {} rejected there before",
        source.label(),
        target.label(),
        entries.len(),
        left.named,
        target.label(),
        left.rejected
    )?;
    let batch = propose::Batch {
        output: options.output,
        replace: false,
        dry_run: options.dry_run,
    };
    propose::propose_all(path, &entries, Some(&scope.program), batch)
}

/// Why `source` and `target` cannot be compared: a side that is no FB, FC
/// or DB, or two whole blocks of different kinds.
fn kinds(source: &Side, target: &Side) -> Result<(), String> {
    fn kind(side: &Side) -> Option<&str> {
        let block = side.block.as_str();
        let number = block.get(2..).unwrap_or_default();
        let kind = block.get(..2).filter(|k| matches!(*k, "FB" | "FC" | "DB"));
        kind.filter(|_| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
    }
    let usage = "--like takes two FBs, FCs or DBs, two STRUCTs (DB40.STAT1) or two ranges (DB26.STAT0..STAT13)";
    match (kind(source), kind(target)) {
        (Some(a), Some(b)) if a == b || source.is_part() || target.is_part() => Ok(()),
        _ => Err(format!("{}, {}: {usage}", source.label(), target.label())),
    }
}

/// What `--like` compares of the two sides' declarations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Compare {
    /// Two whole blocks or two ranges: depth, section and type. An FB's
    /// input and its static of one type at one place mean different things.
    Declarations,
    /// A STRUCT on either side: the members' layout only (depth and type in
    /// order, array bounds in the type). One layout lies as an FB's
    /// VAR_IN_OUT, an FB's static, a DB's member or a UDT: the section is
    /// the holder's, not the members' (holdout D: an FB's IN_OUT STRUCT and
    /// the global DB's record its caller passes to it).
    Layout,
}

impl Compare {
    fn of(source: &Side, target: &Side) -> Compare {
        match (&source.scope, &target.scope) {
            (Scope::Struct(_), _) | (_, Scope::Struct(_)) => Compare::Layout,
            _ => Compare::Declarations,
        }
    }
}

/// The first declaration where two blocks or STRUCTs differ: depth,
/// section (when `compare` counts it) or type, or one side's declarations
/// going on past the other's. The positional names are not compared: a DB
/// without declaration text numbers its members on through its STRUCTs, so
/// two records alike differ in every one; in an FB or FC the same shape
/// gives the same names. A member holding members is a STRUCT whatever its
/// type is spelled (`STRUCT`, a UDT's name): its members say the layout.
fn first_difference(source: &[Variable], target: &[Variable], compare: Compare) -> Option<String> {
    let sections = compare == Compare::Declarations;
    let describe = |v: &Variable| match sections {
        true => format!("{} {} {}", v.var, v.section, v.ty),
        false => format!("{} {}", v.var, v.ty),
    };
    let (source_types, target_types) = (layout_types(source), layout_types(target));
    let shape = |v: &Variable, ty: &String| {
        let section = if sections { v.section } else { "" };
        (v.var.matches('.').count(), section, ty.clone())
    };
    let pair = source
        .iter()
        .zip(&source_types)
        .zip(target.iter().zip(&target_types))
        .find(|((s, st), (t, tt))| shape(s, st) != shape(t, tt));
    if let Some(((s, _), (t, _))) = pair {
        return Some(format!("{} against {}", describe(s), describe(t)));
    }
    let shared = source.len().min(target.len());
    match (source.get(shared), target.get(shared)) {
        (Some(s), None) => Some(format!("{} has no counterpart", describe(s))),
        (None, Some(t)) => Some(format!("nothing against {}", describe(t))),
        _ => None,
    }
}

/// The type of each of `list` as a layout compares it: without spaces and
/// case, and `STRUCT` (or `ARRAY[..] OF STRUCT`) for a variable whose
/// members follow it, whatever its type is spelled.
fn layout_types(list: &[Variable]) -> Vec<String> {
    list.iter()
        .enumerate()
        .map(|(at, v)| {
            let ty: String =
                v.ty.chars()
                    .filter(|c| !c.is_whitespace())
                    .collect::<String>()
                    .to_ascii_uppercase();
            let prefix = format!("{}.", v.var);
            let holds = list
                .get(at + 1)
                .is_some_and(|next| next.var.starts_with(&prefix));
            match (holds, ty.split_once("]OF")) {
                (false, _) => ty,
                (true, Some((bounds, _))) => format!("{bounds}]OFSTRUCT"),
                (true, None) => "STRUCT".to_owned(),
            }
        })
        .collect()
}

/// The source's names not proposed again for the target: its variable is
/// named there already, or the same name was rejected there.
#[derive(Debug, Default, PartialEq)]
struct Left {
    named: usize,
    rejected: usize,
}

/// The name layer's rows of one program, and the two sides.
struct Like<'a> {
    rows: &'a [NameRow],
    program: &'a str,
    source: &'a Side,
    target: &'a Side,
    sub: Option<Sub<'a>>,
}

impl Like<'_> {
    /// The entries for `target`, a member of `targets` for the one of
    /// `sources` at the same place (each relative to its side), and the
    /// source's names left out.
    fn entries(&self, sources: &[Variable], targets: &[Variable]) -> (Vec<propose::Entry>, Left) {
        let source = self.names(&self.source.block);
        let target = self.names(&self.target.block);
        let mut left = Left::default();
        let mut entries = Vec::new();
        let why = match self.sub {
            Some(sub) => format!("as in {} ({} -> {})", self.source.label(), sub.from, sub.to),
            None => format!("as in {}", self.source.label()),
        };
        for (s, t) in sources.iter().zip(targets) {
            let (from, to) = (self.source.full(&s.var), self.target.full(&t.var));
            let Some(row) = source.get(from.as_str()) else {
                continue;
            };
            if target.contains_key(to.as_str()) {
                left.named += 1;
                continue;
            }
            let (name, comment) = match self.sub {
                Some(sub) => (
                    row.name.replace(sub.from, sub.to),
                    row.comment.replace(sub.from, sub.to),
                ),
                None => (row.name.clone(), row.comment.clone()),
            };
            // the reviewer said no to this name here once: asking again
            // with nothing but the likeness as evidence is noise
            if self.rejected(&to, &name) {
                left.rejected += 1;
                continue;
            }
            entries.push(propose::Entry {
                block: self.target.block.clone(),
                var: to,
                name,
                why: why.clone(),
                comment,
                folder: None,
                data_type: None,
            });
        }
        (entries, left)
    }

    fn rejected(&self, var: &str, name: &str) -> bool {
        self.rows.iter().any(|r| {
            r.status == NameStatus::Rejected
                && r.var.program == self.program
                && r.var.block == self.target.block
                && r.var.var == var
                && r.name == name
        })
    }

    /// The name each variable of `block` has in the layer: the accepted
    /// one, else the latest proposed.
    fn names(&self, block: &str) -> BTreeMap<&str, &NameRow> {
        let mut names: BTreeMap<&str, &NameRow> = BTreeMap::new();
        let rows = self.rows.iter().filter(|r| {
            r.var.program == self.program
                && r.var.block == block
                && matches!(r.status, NameStatus::Accepted | NameStatus::Proposed)
        });
        for row in rows {
            let better = names.get(row.var.var.as_str()).is_none_or(|kept| {
                let rank = |r: &NameRow| (r.status == NameStatus::Accepted, r.id);
                rank(row) > rank(kept)
            });
            if better {
                names.insert(&row.var.var, row);
            }
        }
        names
    }
}

#[cfg(test)]
mod tests {
    use super::{Compare, Left, Like, Side, Sub, first_difference, kinds};
    use crate::project::variables::Variable;
    use sclbench_db::{NameRow, NameSource, NameStatus, VarRef};

    fn variable(var: &str, section: &'static str, ty: &str) -> Variable {
        Variable {
            var: var.into(),
            section,
            declared: var.into(),
            name: var.into(),
            ty: ty.into(),
            named_by: None,
        }
    }

    fn row(id: i64, block: &str, var: &str, name: &str, status: NameStatus) -> NameRow {
        NameRow {
            id,
            var: VarRef {
                program: "00000001".into(),
                block: block.into(),
                var: var.into(),
            },
            name: name.into(),
            comment: format!("{name} comment"),
            why: String::new(),
            source: NameSource::Agent,
            status,
            at: String::new(),
            superseded_by: None,
            data_type: String::new(),
        }
    }

    #[test]
    fn the_first_difference_names_both_declarations() {
        let fb = [
            variable("IN0", "VAR_INPUT", "BOOL"),
            variable("STAT0", "VAR", "INT"),
        ];
        let cases: [(&[Variable], Option<&str>); 4] = [
            (&fb, None),
            (
                &[
                    variable("IN0", "VAR_INPUT", "BOOL"),
                    variable("STAT0", "VAR", "REAL"),
                ],
                Some("STAT0 VAR INT against STAT0 VAR REAL"),
            ),
            (
                &[variable("IN0", "VAR_INPUT", "BOOL")],
                Some("STAT0 VAR INT has no counterpart"),
            ),
            (
                &[
                    variable("IN0", "VAR_INPUT", "BOOL"),
                    variable("STAT0", "VAR", "INT"),
                    variable("STAT1", "VAR", "INT"),
                ],
                Some("nothing against STAT1 VAR INT"),
            ),
        ];
        for (other, expected) in cases {
            assert_eq!(
                first_difference(&fb, other, Compare::Declarations).as_deref(),
                expected
            );
        }
    }

    #[test]
    fn the_target_gets_the_names_it_lacks() {
        use NameStatus::{Accepted, Proposed, Rejected};
        let list = [
            variable("IN0", "VAR_INPUT", "BOOL"),
            variable("IN1", "VAR_INPUT", "BOOL"),
            variable("STAT0", "VAR", "INT"),
            variable("STAT1", "VAR", "INT"),
            variable("STAT2", "VAR", "INT"),
        ];
        let rows = [
            // IN0: accepted over the later proposal
            row(1, "FB10", "IN0", "start", Accepted),
            row(2, "FB10", "IN0", "begin", Proposed),
            row(3, "FB10", "IN1", "stop", Proposed),
            row(4, "FB10", "STAT0", "count", Accepted),
            row(5, "FB10", "STAT1", "limit", Accepted),
            row(6, "FB10", "STAT2", "old", Rejected),
            // the target names STAT0 already and was refused `limit`
            row(7, "FB11", "STAT0", "pieces", Proposed),
            row(8, "FB11", "STAT1", "limit", Rejected),
            // another block's names stay there
            row(9, "FB12", "STAT2", "speed", Accepted),
        ];
        let (source, target) = (Side::parse("FB10").unwrap(), Side::parse("fb11").unwrap());
        let like = Like {
            rows: &rows,
            program: "00000001",
            source: &source,
            target: &target,
            sub: None,
        };
        let (entries, left) = like.entries(&list, &list);
        let got: Vec<_> = entries
            .iter()
            .map(|e| {
                (
                    e.block.as_str(),
                    e.var.as_str(),
                    e.name.as_str(),
                    e.why.as_str(),
                    e.comment.as_str(),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                ("FB11", "IN0", "start", "as in FB10", "start comment"),
                ("FB11", "IN1", "stop", "as in FB10", "stop comment"),
            ]
        );
        assert_eq!(
            left,
            Left {
                named: 1,
                rejected: 1
            }
        );
    }

    /// Two records of one DB: the members under one STRUCT carry their
    /// names to the same members under the other; the STRUCTs themselves
    /// keep theirs.
    #[test]
    fn a_struct_gives_its_members_names_to_a_struct_laid_out_alike() {
        let db = [
            variable("STAT0", "VAR", "BOOL"),
            variable("STAT1", "VAR", "STRUCT"),
            variable("STAT1.STAT2", "VAR", "INT"),
            variable("STAT1.STAT3", "VAR", "BOOL"),
            variable("STAT4", "VAR", "STRUCT"),
            variable("STAT4.STAT5", "VAR", "INT"),
            variable("STAT4.STAT6", "VAR", "BOOL"),
        ];
        let mut first = Side::parse("DB40.STAT1").unwrap();
        let mut second = Side::parse("db40.STAT4").unwrap();
        let (a, b) = (first.members(&db).unwrap(), second.members(&db).unwrap());
        let relative =
            |list: &[super::Variable]| list.iter().map(|v| v.var.clone()).collect::<Vec<_>>();
        assert_eq!(relative(&a), ["STAT2", "STAT3"]);
        assert_eq!(relative(&b), ["STAT5", "STAT6"]);
        // positional paths of a DB without declaration text go on counting
        // through the STRUCTs: two records alike differ in every name
        assert_eq!(first_difference(&a, &b, Compare::Layout), None);
        let rows = [
            row(1, "DB40", "STAT1.STAT2", "speed", NameStatus::Proposed),
            row(2, "DB40", "STAT1", "rec_01", NameStatus::Proposed),
        ];
        let like = Like {
            rows: &rows,
            program: "00000001",
            source: &first,
            target: &second,
            sub: None,
        };
        let (entries, _) = like.entries(&a, &b);
        let got: Vec<_> = entries
            .iter()
            .map(|e| {
                (
                    e.block.as_str(),
                    e.var.as_str(),
                    e.name.as_str(),
                    e.why.as_str(),
                )
            })
            .collect();
        assert_eq!(got, [("DB40", "STAT4.STAT5", "speed", "as in DB40.STAT1")]);
        let other = [
            variable("STAT1", "VAR", "STRUCT"),
            variable("STAT1.STAT2", "VAR", "REAL"),
        ];
        assert!(
            first_difference(
                &a,
                &Side::parse("DB1.STAT1").unwrap().members(&other).unwrap(),
                Compare::Layout
            )
            .is_some()
        );
        assert!(Side::parse("DB40.STAT9").unwrap().members(&db).is_err());
        assert!(Side::parse("DB40.STAT0").unwrap().members(&db).is_err());
    }

    #[test]
    fn whole_blocks_are_of_one_kind_structs_of_any() {
        // (source, target, taken)
        let cases = [
            ("FB10", "FB11", true),
            ("DB5", "DB6", true),
            ("FB10", "FC11", false),
            ("DB5", "FB6", false),
            ("FB10.STAT2", "DB6.STAT1", true),
            ("DB26.STAT0..STAT3", "DB26.STAT4..STAT7", true),
            ("OB1", "OB2", false),
            ("SYMBOLS", "DB6.STAT1", false),
        ];
        for (source, target, taken) in cases {
            let got = kinds(&Side::parse(source).unwrap(), &Side::parse(target).unwrap());
            assert_eq!(got.is_ok(), taken, "{source} {target}: {got:?}");
        }
    }

    #[test]
    fn a_range_with_sub_copies_one_half_of_a_block_to_another() {
        let db = [
            variable("STAT0", "VAR", "INT"),
            variable("STAT1", "VAR", "REAL"),
            variable("STAT2", "VAR", "BOOL"),
            variable("STAT3", "VAR", "INT"),
            variable("STAT4", "VAR", "REAL"),
            variable("STAT5", "VAR", "BOOL"),
        ];
        let mut first = Side::parse("DB26.STAT0..STAT2").unwrap();
        let mut second = Side::parse("DB26.STAT3..STAT5").unwrap();
        let (a, b) = (first.members(&db).unwrap(), second.members(&db).unwrap());
        assert_eq!(first_difference(&a, &b, Compare::Layout), None);
        let rows = [
            row(1, "DB26", "STAT0", "Bay1Step", NameStatus::Proposed),
            row(2, "DB26", "STAT1", "Bay1Flow", NameStatus::Proposed),
            row(3, "DB26", "STAT2", "Bay1Ok", NameStatus::Proposed),
            // rejected substituted name on target is skipped
            row(4, "DB26", "STAT5", "Bay2Ok", NameStatus::Rejected),
        ];
        let like = Like {
            rows: &rows,
            program: "00000001",
            source: &first,
            target: &second,
            sub: Some(Sub {
                from: "Bay1",
                to: "Bay2",
            }),
        };
        let (entries, left) = like.entries(&a, &b);
        let got: Vec<_> = entries
            .iter()
            .map(|e| {
                (
                    e.block.as_str(),
                    e.var.as_str(),
                    e.name.as_str(),
                    e.why.as_str(),
                    e.comment.as_str(),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                (
                    "DB26",
                    "STAT3",
                    "Bay2Step",
                    "as in DB26.STAT0..STAT2 (Bay1 -> Bay2)",
                    "Bay2Step comment",
                ),
                (
                    "DB26",
                    "STAT4",
                    "Bay2Flow",
                    "as in DB26.STAT0..STAT2 (Bay1 -> Bay2)",
                    "Bay2Flow comment",
                ),
            ]
        );
        assert_eq!(
            left,
            Left {
                named: 0,
                rejected: 1
            }
        );
    }

    #[test]
    fn nested_ranges_resolve_shorthand_and_reject_bad_bounds() {
        let db = [
            variable("STAT0", "VAR", "STRUCT"),
            variable("STAT0.STAT1", "VAR", "INT"),
            variable("STAT0.STAT2", "VAR", "BOOL"),
            variable("STAT0.STAT3", "VAR", "INT"),
            variable("STAT0.STAT4", "VAR", "BOOL"),
            variable("STAT5", "VAR", "INT"),
        ];
        let mut a = Side::parse("DB40.STAT0.STAT1..STAT2").unwrap();
        let mut b = Side::parse("DB40.STAT0.STAT3..STAT0.STAT4").unwrap();
        let (ma, mb) = (a.members(&db).unwrap(), b.members(&db).unwrap());
        assert_eq!(first_difference(&ma, &mb, Compare::Declarations), None);
        assert_eq!(a.full(&ma[0].var), "STAT0.STAT1");
        assert_eq!(b.full(&mb[1].var), "STAT0.STAT4");

        // reversed, non-siblings, malformed
        assert!(
            Side::parse("DB40.STAT0.STAT4..STAT1")
                .unwrap()
                .members(&db)
                .is_err()
        );
        assert!(
            Side::parse("DB40.STAT0.STAT1..STAT5")
                .unwrap()
                .members(&db)
                .is_err()
        );
        assert!(Side::parse("DB40.STAT0..").is_err());
        assert!(Side::parse("DB40...STAT2").is_err());
    }

    /// One layout held three ways: an FB's VAR_IN_OUT, a global DB's
    /// record and an FB's static of a UDT type. The members' layout counts,
    /// not the section of the variable holding it; a member that differs is
    /// named.
    #[test]
    fn a_struct_is_alike_by_its_members_whatever_section_holds_it() {
        let fb = [
            variable("IN0", "VAR_INPUT", "BOOL"),
            variable("IO1", "VAR_IN_OUT", "STRUCT"),
            variable("IO1.IO2", "VAR_IN_OUT", "BOOL"),
            variable("IO1.IO3", "VAR_IN_OUT", "ARRAY[1..4] OF INT"),
            variable("IO1.IO4", "VAR_IN_OUT", "STRUCT"),
            variable("IO1.IO4.IO5", "VAR_IN_OUT", "REAL"),
        ];
        let db = [
            variable("STAT0", "VAR", "INT"),
            variable("STAT1", "VAR", "STRUCT"),
            variable("STAT1.STAT2", "VAR", "BOOL"),
            variable("STAT1.STAT3", "VAR", "ARRAY[1..4]  OF INT"),
            variable("STAT1.STAT4", "VAR", "UDT7"),
            variable("STAT1.STAT4.STAT5", "VAR", "REAL"),
            // another record: the array's bounds differ
            variable("STAT6", "VAR", "STRUCT"),
            variable("STAT6.STAT7", "VAR", "BOOL"),
            variable("STAT6.STAT8", "VAR", "ARRAY[0..3] OF INT"),
            variable("STAT6.STAT9", "VAR", "STRUCT"),
            variable("STAT6.STAT9.STAT10", "VAR", "REAL"),
            // and one whose nested STRUCT is flat
            variable("STAT11", "VAR", "STRUCT"),
            variable("STAT11.STAT12", "VAR", "BOOL"),
            variable("STAT11.STAT13", "VAR", "ARRAY[1..4] OF INT"),
            variable("STAT11.STAT14", "VAR", "REAL"),
        ];
        let members = |side: &str, list: &[Variable]| {
            let mut side = Side::parse(side).unwrap();
            let found = side.members(list).unwrap();
            (side, found)
        };
        let (formal, io) = members("FB10.IO1", &fb);
        let (record, stat1) = members("DB20.STAT1", &db);
        let (_, stat6) = members("DB20.STAT6", &db);
        let (_, stat11) = members("DB20.STAT11", &db);
        let compare = Compare::of(&formal, &record);
        assert_eq!(compare, Compare::Layout);
        // (target, first difference)
        let cases: [(&[Variable], Option<&str>); 3] = [
            (&stat1, None),
            (
                &stat6,
                Some("IO3 ARRAY[1..4] OF INT against STAT8 ARRAY[0..3] OF INT"),
            ),
            (&stat11, Some("IO4 STRUCT against STAT14 REAL")),
        ];
        for (target, expected) in cases {
            assert_eq!(first_difference(&io, target, compare).as_deref(), expected);
        }
        // whole blocks still count the section: an input is no static
        let whole = |list: &[Variable]| Side::parse("FB1").unwrap().members(list).unwrap();
        let statics = [variable("STAT0", "VAR", "BOOL")];
        let inputs = [variable("STAT0", "VAR_INPUT", "BOOL")];
        let (a, b) = (Side::parse("FB1").unwrap(), Side::parse("FB2").unwrap());
        assert_eq!(Compare::of(&a, &b), Compare::Declarations);
        assert_eq!(
            first_difference(&whole(&statics), &whole(&inputs), Compare::Declarations).as_deref(),
            Some("STAT0 VAR BOOL against STAT0 VAR_INPUT BOOL")
        );
    }
}
