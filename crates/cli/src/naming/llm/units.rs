//! What `name` asks the model about: units of work and their order. A unit is a block with
//! variables still to name (an FC, an FB, a global DB; an instance DB is its FB's) or a group of the
//! program's symbols that one block uses. The units go in waves up the call graph: a callee is named
//! before its callers, so a caller's code shows the formal names the callee got.

use crate::project::view::{BlockEntry, ProgramView, ProjectView, Variable};
use sclbench_s7p::BlockType;
use std::collections::{BTreeMap, BTreeSet};

/// The most symbols of one group, and the most variables of one request.
/// Kept small so each conversation finishes within its turn budget.
pub const SYMBOLS_PER_GROUP: usize = 30;
pub const VARS_PER_UNIT: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An FC, an FB or a global DB.
    Block,
    /// Symbols of the program (the block `SYMBOLS`).
    Symbols,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    pub program: String,
    /// `FB10`, or `SYMBOLS`.
    pub block: String,
    /// What the unit is called in the output: `FB10`, `FB10 (2/3)`, `SYMBOLS FC5`.
    pub label: String,
    pub kind: Kind,
    /// The positional names to give: variables, or symbol addresses (`M 10.3`).
    pub vars: Vec<String>,
    /// Variables of the block that no code reads or writes ([`block_units`]): not asked for and not
    /// counted as left, but listed in the first message, so a model may still name one.
    pub unused: Vec<String>,
}

/// The units of the project and their waves. `only` limits it to the blocks named (`FB10`, `DB5`,
/// `SYMBOLS`); empty takes every block that has variables to name.
pub fn waves(view: &ProjectView, only: &[String], folder: Option<&str>) -> Vec<Vec<Unit>> {
    let wanted =
        |block: &str| only.is_empty() || only.iter().any(|o| o.trim().eq_ignore_ascii_case(block));
    let mut code_waves: Vec<Vec<Unit>> = Vec::new();
    let mut dbs = Vec::new();
    let mut symbols = Vec::new();
    for program in &view.programs {
        if folder.is_some_and(|f| !program.is_folder(f)) {
            continue;
        }
        let (code, globals) = block_units(program, &wanted);
        for (level, units) in layers(program, code).into_iter().enumerate() {
            if code_waves.len() <= level {
                code_waves.resize_with(level + 1, Vec::new);
            }
            code_waves[level].extend(units);
        }
        dbs.extend(globals);
        if wanted(crate::project::names::SYMBOLS) {
            symbols.extend(symbol_units(program));
        }
    }
    let mut all = code_waves;
    all.extend([dbs, symbols]);
    all.retain(|wave| !wave.is_empty());
    all
}

/// The variables of `entry` still to name under the view's names, and whether each has evidence:
/// the variables shown under their positional name, apart from an FC's result and a STRUCT passed
/// whole; `unused` is the block's whole list's [`ProgramView::unused`].
fn to_name(all: Vec<Variable>, unused: &[bool]) -> Vec<(Variable, bool)> {
    let idle = |n: usize, v: &Variable| unused.get(n).copied().unwrap_or(false) && !is_formal(v);
    all.into_iter()
        .enumerate()
        .map(|(n, v)| {
            let none = idle(n, &v);
            (v, none)
        })
        .filter(|(v, _)| v.is_unnamed() && v.named_by.is_none())
        .collect()
}

/// A formal parameter: what its callers pass is evidence of it, though the block's own code does
/// not touch it.
fn is_formal(v: &Variable) -> bool {
    matches!(v.section, "VAR_INPUT" | "VAR_OUTPUT" | "VAR_IN_OUT")
}

/// The FC, FB and global DB units of a program, as (code units, DB units). A variable no code reads
/// or writes, a STAT, a TEMP or a DB member, has no evidence: it is not asked for, it goes in
/// [`Unit::unused`] of the part holding its neighbours. Measured on a run, such members cost turns
/// and came back as leftovers every time.
fn block_units(program: &ProgramView, wanted: &dyn Fn(&str) -> bool) -> (Vec<Unit>, Vec<Unit>) {
    let entries: Vec<(&BlockEntry, Vec<Variable>)> = program
        .entries()
        .filter(|e| matches!(e.kind, BlockType::Fc | BlockType::Fb | BlockType::Db))
        .filter(|e| wanted(&e.name))
        .filter_map(|e| Some((e, program.variables(&e.name)?)))
        .filter(|(_, all)| all.iter().any(|v| v.is_unnamed() && v.named_by.is_none()))
        .collect();
    let lists: Vec<(&str, &[Variable])> = entries
        .iter()
        .map(|(e, all)| (e.name.as_str(), all.as_slice()))
        .collect();
    let unused = program.unused(&lists);
    let (mut code, mut dbs) = (Vec::new(), Vec::new());
    for ((entry, all), unused) in entries.into_iter().zip(unused) {
        let (idle, asked): (Vec<_>, Vec<_>) = to_name(all, &unused)
            .into_iter()
            .partition(|(_, none)| *none);
        let asked: Vec<String> = asked.into_iter().map(|(v, _)| v.var).collect();
        let idle: Vec<String> = idle.into_iter().map(|(v, _)| v.var).collect();
        let parts = match entry.kind {
            BlockType::Db => db_parts(&asked, VARS_PER_UNIT),
            _ => asked
                .chunks(VARS_PER_UNIT)
                .map(<[String]>::to_vec)
                .collect(),
        };
        let target = match entry.kind {
            BlockType::Db => &mut dbs,
            _ => &mut code,
        };
        let count = parts.len();
        let idle = attach(&parts, idle);
        for (n, (vars, unused)) in parts.into_iter().zip(idle).enumerate() {
            let label = match count {
                1 => entry.name.clone(),
                _ => format!("{} ({}/{count})", entry.name, n + 1),
            };
            target.push(Unit {
                program: program.id().to_owned(),
                block: entry.name.clone(),
                label,
                kind: Kind::Block,
                vars,
                unused,
            });
        }
    }
    (code, dbs)
}

/// The path of `path`'s first `segments` segments (`STAT4.STAT2` of `STAT4.STAT2.STAT1` for 2).
fn prefix(path: &str, segments: usize) -> &str {
    match path.match_indices('.').nth(segments.saturating_sub(1)) {
        Some((at, _)) => &path[..at],
        None => path,
    }
}

/// A global DB's members to name in parts of about `limit`, cut along its STRUCT and array members:
/// a part holds one sub-structure, or several small ones and plain members side by side, so the
/// readers and writers of a structure come together in one conversation. A sub-structure larger
/// than `limit` is cut along its own members in turn, its container going with its first part;
/// plain members past `limit` are cut by count. Paths stay whole (`STAT4.STAT2`), as the first
/// message finds a member's lines by them. A flat cut at a count split structures between units
/// and gave each a few members of many (a measured run: DB units held most of the wrong names).
pub(super) fn db_parts(vars: &[String], limit: usize) -> Vec<Vec<String>> {
    parts_at(vars, 0, limit.max(1))
}

/// [`db_parts`] of `vars` grouped by their first `depth + 1` segments.
fn parts_at(vars: &[String], depth: usize, limit: usize) -> Vec<Vec<String>> {
    let mut parts = Vec::new();
    let mut current: Vec<String> = Vec::new();
    for group in groups(vars, depth) {
        if group.len() > limit {
            if !current.is_empty() {
                parts.push(std::mem::take(&mut current));
            }
            parts.extend(split_group(group, depth, limit));
            continue;
        }
        if current.len() + group.len() > limit {
            parts.push(std::mem::take(&mut current));
        }
        current.extend(group);
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

/// `vars` grouped by their first `depth + 1` segments, in the order each group first appears.
fn groups(vars: &[String], depth: usize) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = Vec::new();
    let mut at: BTreeMap<&str, usize> = BTreeMap::new();
    for v in vars {
        let key = prefix(v, depth + 1);
        let n = *at.entry(key).or_insert_with(|| {
            out.push(Vec::new());
            out.len() - 1
        });
        out[n].push(v.clone());
    }
    out
}

/// A group larger than the limit: its members one level down in parts, the container itself (the
/// path of `depth + 1` segments, when it is to name) first in the first part.
fn split_group(group: Vec<String>, depth: usize, limit: usize) -> Vec<Vec<String>> {
    let (head, members): (Vec<String>, Vec<String>) = group
        .into_iter()
        .partition(|v| v.matches('.').count() <= depth);
    let mut parts = parts_at(&members, depth + 1, limit);
    match parts.first_mut() {
        Some(first) => {
            first.splice(0..0, head);
        }
        None => parts.push(head),
    }
    parts.retain(|p| !p.is_empty());
    parts
}

/// The variables without evidence of a block, each with the first part holding a member of its
/// top-level member (the first part when none does), as one list per part.
fn attach(parts: &[Vec<String>], idle: Vec<String>) -> Vec<Vec<String>> {
    let mut out = vec![Vec::new(); parts.len()];
    for v in idle {
        let top = prefix(&v, 1);
        let at = parts
            .iter()
            .position(|p| p.iter().any(|a| prefix(a, 1) == top))
            .unwrap_or(0);
        if let Some(list) = out.get_mut(at) {
            list.push(v);
        }
    }
    out
}

/// Code units by level: level 0 calls no unit's block, level n calls a unit of level n-1 at most.
fn layers(program: &ProgramView, units: Vec<Unit>) -> Vec<Vec<Unit>> {
    let blocks: BTreeSet<&str> = units.iter().map(|u| u.block.as_str()).collect();
    // callers[callee] = the unit blocks that call it
    let mut deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for callee in &blocks {
        for site in program.callers(callee) {
            if site.caller != *callee && blocks.contains(site.caller.as_str()) {
                deps.entry(site.caller)
                    .or_default()
                    .insert((*callee).to_owned());
            }
        }
    }
    let levels: BTreeMap<String, usize> = levels(&blocks, &deps)
        .into_iter()
        .map(|(block, level)| (block.to_owned(), level))
        .collect();
    let mut out: Vec<Vec<Unit>> = Vec::new();
    for unit in units {
        let level = levels.get(&unit.block).copied().unwrap_or(0);
        if out.len() <= level {
            out.resize_with(level + 1, Vec::new);
        }
        out[level].push(unit);
    }
    out
}

/// The level of each block: 0 without callees among the units, else one above the highest callee.
/// A cycle (calls through a BLOCK_DB formal can make one) stops at the number of blocks.
pub(super) fn levels<'a>(
    blocks: &BTreeSet<&'a str>,
    deps: &BTreeMap<String, BTreeSet<String>>,
) -> BTreeMap<&'a str, usize> {
    let mut level: BTreeMap<&str, usize> = blocks.iter().map(|b| (*b, 0)).collect();
    for _ in 0..blocks.len() {
        let mut changed = false;
        for block in blocks {
            let above = deps
                .get(*block)
                .into_iter()
                .flatten()
                .filter_map(|callee| level.get(callee.as_str()))
                .map(|l| l + 1)
                .max()
                .unwrap_or(0);
            if above > level[block] && above < blocks.len() {
                level.insert(block, above);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    level
}

/// Groups of the program's unnamed symbols that a block uses, by the first block using them, at most
/// [`SYMBOLS_PER_GROUP`] each. A symbol no code uses has no evidence and is left out.
fn symbol_units(program: &ProgramView) -> Vec<Unit> {
    let mut by_user: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for symbol in program.symbols() {
        let Some(user) = symbol.users.first() else {
            continue;
        };
        if symbol.variable.is_unnamed() {
            by_user
                .entry(user.block.clone())
                .or_default()
                .push(symbol.variable.var.clone());
        }
    }
    let mut units = Vec::new();
    for (user, keys) in by_user {
        let parts = keys.chunks(SYMBOLS_PER_GROUP).count();
        for (n, chunk) in keys.chunks(SYMBOLS_PER_GROUP).enumerate() {
            let part = if parts > 1 {
                format!(" ({}/{parts})", n + 1)
            } else {
                String::new()
            };
            units.push(Unit {
                program: program.id().to_owned(),
                block: crate::project::names::SYMBOLS.to_owned(),
                label: format!("SYMBOLS of {user}{part}"),
                kind: Kind::Symbols,
                vars: chunk.to_vec(),
                unused: Vec::new(),
            });
        }
    }
    units
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|v| (*v).to_owned()).collect()
    }

    /// `prefix` then `n` members `prefix.STATk`, or `n` plain members `STATk` for an empty prefix.
    fn members(prefix: &str, n: usize) -> Vec<String> {
        (0..n)
            .map(|k| match prefix.is_empty() {
                true => format!("STAT{k}"),
                false => format!("{prefix}.STAT{k}"),
            })
            .collect()
    }

    #[test]
    fn a_db_is_cut_along_its_structures_not_at_a_count() {
        // STAT0 plain, STAT1 a STRUCT of 4, STAT2 plain, STAT3 a STRUCT of 3 with a STRUCT inside
        let db = paths(&[
            "STAT0",
            "STAT1",
            "STAT1.STAT0",
            "STAT1.STAT1",
            "STAT1.STAT2",
            "STAT1.STAT3",
            "STAT2",
            "STAT3",
            "STAT3.STAT0",
            "STAT3.STAT1",
            "STAT3.STAT1.STAT0",
        ]);
        // a limit of 6: STAT1 with its members whole beside STAT0, STAT3 whole beside STAT2
        let got = db_parts(&db, 6);
        assert_eq!(got, [db[..6].to_vec(), db[6..].to_vec()]);
        // a small DB is one unit, as it was
        assert_eq!(db_parts(&db, 50), std::slice::from_ref(&db));
        // a flat DB is cut at the count, as before
        let flat = members("", 7);
        assert_eq!(db_parts(&flat, 3), [&flat[..3], &flat[3..6], &flat[6..]]);
    }

    #[test]
    fn a_structure_larger_than_a_unit_is_cut_along_its_own_members() {
        // STAT0: a STRUCT of two STRUCTs of 4 each, then 3 plain members of the DB
        let mut db = paths(&["STAT0"]);
        for inner in ["STAT0.STAT0", "STAT0.STAT1"] {
            db.push(inner.to_owned());
            db.extend(members(inner, 4));
        }
        db.extend(paths(&["STAT1", "STAT2", "STAT3"]));
        let got = db_parts(&db, 5);
        // the container first with its first sub-structure, the second one apart, the rest apart
        assert_eq!(
            got,
            [db[..6].to_vec(), db[6..11].to_vec(), db[11..].to_vec()]
        );
        // every member in exactly one part, in order
        assert_eq!(got.concat(), db);
        // a STRUCT of many plain members is cut by count below its name
        let mut wide = paths(&["STAT5"]);
        wide.extend(members("STAT5", 7));
        let got = db_parts(&wide, 4);
        assert_eq!(got.concat(), wide);
        assert!(got.iter().all(|p| p.len() <= 5), "{got:?}");
        assert!(
            got.iter()
                .flatten()
                .skip(1)
                .all(|v| v.starts_with("STAT5."))
        );
        // a container already named: its members alone
        let named = members("STAT5", 3);
        assert_eq!(db_parts(&named, 2).concat(), named);
    }

    #[test]
    fn members_without_evidence_go_with_their_neighbours() {
        let parts = vec![
            paths(&["STAT0", "STAT1"]),
            paths(&["STAT2.STAT0", "STAT2.STAT1"]),
        ];
        let got = attach(&parts, paths(&["STAT2.STAT5", "STAT9", "STAT1.STAT0"]));
        assert_eq!(
            got,
            [paths(&["STAT9", "STAT1.STAT0"]), paths(&["STAT2.STAT5"])]
        );
    }

    fn variable(var: &str, section: &'static str, name: &str) -> Variable {
        Variable {
            var: var.into(),
            section,
            declared: var.into(),
            name: name.into(),
            ty: "INT".into(),
            named_by: None,
        }
    }

    #[test]
    fn an_unused_static_is_not_asked_and_an_unused_formal_is() {
        let all = vec![
            variable("IN0", "VAR_INPUT", "IN0"),
            variable("STAT0", "VAR", "STAT0"),
            variable("STAT1", "VAR", "STAT1"),
            variable("STAT2", "VAR", "Speed"),
            variable("TEMP0", "VAR_TEMP", "TEMP0"),
        ];
        let unused = [true, true, false, true, true];
        let got: Vec<(String, bool)> = to_name(all, &unused)
            .into_iter()
            .map(|(v, none)| (v.var, none))
            .collect();
        let want = [
            ("IN0", false),
            ("STAT0", true),
            ("STAT1", false),
            ("TEMP0", true),
        ];
        let want: Vec<(String, bool)> = want.iter().map(|(v, n)| ((*v).to_owned(), *n)).collect();
        assert_eq!(got, want);
        // no counts (a block without code): everything is asked
        let all = vec![variable("STAT0", "VAR", "STAT0")];
        assert!(to_name(all, &[]).iter().all(|(_, none)| !none));
    }

    #[test]
    fn a_callee_is_named_before_its_caller() {
        let blocks: BTreeSet<&str> = ["FB1", "FB2", "FB3", "FC9"].into();
        // FB1 calls FB2, FB2 calls FB3; FC9 stands alone
        let deps: BTreeMap<String, BTreeSet<String>> = [
            ("FB1".to_owned(), ["FB2".to_owned()].into()),
            ("FB2".to_owned(), ["FB3".to_owned()].into()),
        ]
        .into();
        let got = levels(&blocks, &deps);
        assert_eq!(
            [got["FB3"], got["FB2"], got["FB1"], got["FC9"]],
            [0, 1, 2, 0]
        );
    }

    #[test]
    fn a_cycle_ends_and_a_diamond_takes_the_longest_way() {
        let blocks: BTreeSet<&str> = ["A", "B", "C"].into();
        let cycle: BTreeMap<String, BTreeSet<String>> = [
            ("A".to_owned(), ["B".to_owned()].into()),
            ("B".to_owned(), ["A".to_owned()].into()),
        ]
        .into();
        let got = levels(&blocks, &cycle);
        assert!(got.values().all(|l| *l < blocks.len()));
        // top calls left and right; left calls bottom
        let blocks: BTreeSet<&str> = ["bottom", "left", "right", "top"].into();
        let deps: BTreeMap<String, BTreeSet<String>> = [
            ("left".to_owned(), ["bottom".to_owned()].into()),
            (
                "top".to_owned(),
                ["left".to_owned(), "right".to_owned()].into(),
            ),
        ]
        .into();
        let got = levels(&blocks, &deps);
        assert_eq!(
            [got["bottom"], got["left"], got["right"], got["top"]],
            [0, 1, 0, 2]
        );
    }
}
