//! The STRUCT layouts that lie in more than one place. An upload has lost
//! its UDTs: one type shows as an anonymous STRUCT in a global DB, as an
//! FB's IN_OUT, inside other FBs' statics, and a name given to a member in
//! one place is the name of the same member in the others (the layouts are
//! positional). The export says where else a layout lies, so an agent names
//! the members once and copies the names with a reason.
//!
//! Two STRUCTs lie alike when their members have the same types in the same
//! order and nesting (offsets follow from those); names do not count, as in
//! [`crate::project::db::udt_shape`]. A STRUCT of fewer than two members is not
//! told apart from any other.
//!
//! Alike is no proof of one meaning: two setpoint records of four REALs lie
//! alike and hold different things. The places the code passes into each
//! other ([`super::passes`]: an actual to a formal, a block move, a whole
//! assignment) are told apart from those alike only, each pair with its
//! evidence (holdout D: one DB's two records of 2 and 4 members were each
//! listed with a record they share only the types with).

use crate::project::variables::Variable;
use std::collections::{BTreeMap, BTreeSet};

/// A STRUCT of a block: its path as the export shows it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Place {
    pub block: String,
    pub path: String,
}

/// One layout and where it lies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Group {
    pub id: String,
    /// Leaf members, nested STRUCTs counted by theirs.
    pub members: usize,
    pub places: Vec<Place>,
    /// The sets of places the code passes into each other, largest first;
    /// a place in none is alike only.
    pub passed: Vec<Passed>,
}

/// Places of one layout the code passes into each other, directly or
/// through one another: `L3a`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Passed {
    pub id: String,
    pub places: Vec<Place>,
    /// Each pair passed directly, with what passes it.
    pub pairs: Vec<Pair>,
}

/// Two places passed into each other and every way the code does it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Pair {
    pub a: Place,
    pub b: Place,
    pub why: Vec<String>,
}

/// What one statement or call passes: `a` into `b` (an actual into its
/// formal, a source into its destination), and how, for the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Link {
    pub a: Place,
    pub b: Place,
    pub why: String,
}

/// Every layout lying in two places or more, `L1` the largest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Layouts {
    pub groups: Vec<Group>,
}

/// A STRUCT of one block's variables.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Found {
    path: String,
    members: usize,
    shape: String,
}

/// The STRUCTs of `vars` (in declaration order, a STRUCT before its
/// members) with two members or more, nested ones too.
fn structs(vars: &[Variable]) -> Vec<Found> {
    let mut found = Vec::new();
    for (at, root) in vars.iter().enumerate() {
        if !is_struct(root) {
            continue;
        }
        let prefix = format!("{}.", root.var);
        let below: Vec<&Variable> = vars[at + 1..]
            .iter()
            .take_while(|v| v.var.starts_with(&prefix))
            .collect();
        let members = below.iter().filter(|v| !is_struct(v)).count();
        if members < 2 {
            continue;
        }
        let depth = root.var.matches('.').count();
        let parts: Vec<String> = below
            .iter()
            .map(|v| format!("{}{}", v.var.matches('.').count() - depth, norm(&v.ty)))
            .collect();
        found.push(Found {
            path: root.name.clone(),
            members,
            shape: format!("{}({})", norm(&root.ty), parts.join(",")),
        });
    }
    found
}

fn is_struct(v: &Variable) -> bool {
    v.ty.to_ascii_uppercase().contains("STRUCT")
}

/// A type without its spaces and case.
fn norm(ty: &str) -> String {
    ty.chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase()
}

impl Layouts {
    /// The layouts of `blocks` (name and variables): those in two places
    /// or more, by members then places, the first `L1`; the places of each
    /// that `links` pass into each other told apart. A link between places
    /// of no one layout is no evidence of one.
    pub(super) fn find(blocks: &[(String, Vec<Variable>)], links: &[Link]) -> Layouts {
        let mut by_shape: BTreeMap<String, (usize, Vec<Place>)> = BTreeMap::new();
        for (block, vars) in blocks {
            for s in structs(vars) {
                let entry = by_shape.entry(s.shape).or_insert((s.members, Vec::new()));
                entry.1.push(Place {
                    block: block.clone(),
                    path: s.path,
                });
            }
        }
        let mut groups: Vec<(usize, Vec<Place>)> = by_shape
            .into_values()
            .filter(|(_, places)| places.len() >= 2)
            .collect();
        for (_, places) in &mut groups {
            places.sort();
        }
        groups.sort_by(|(am, ap), (bm, bp)| {
            bm.cmp(am).then(bp.len().cmp(&ap.len())).then(ap.cmp(bp))
        });
        Layouts {
            groups: groups
                .into_iter()
                .enumerate()
                .map(|(n, (members, places))| {
                    let id = format!("L{}", n + 1);
                    Group {
                        passed: passed_sets(&id, &places, links),
                        id,
                        members,
                        places,
                    }
                })
                .collect(),
        }
    }

    /// The note for each STRUCT of `block`, by its path.
    pub(super) fn notes_of(&self, block: &str) -> BTreeMap<String, String> {
        let mut notes = BTreeMap::new();
        for g in &self.groups {
            for p in g.places.iter().filter(|p| p.block == block) {
                let others = g.places.len() - 1;
                let plural = if others == 1 { "other" } else { "others" };
                let passed = match g.passed.iter().find(|s| s.places.contains(p)) {
                    Some(set) => format!(
                        "passed into each other with {} of them ({})",
                        set.places.len() - 1,
                        set.id
                    ),
                    None => "alike only, passed into none".to_owned(),
                };
                notes.insert(
                    p.path.clone(),
                    format!(
                        "same layout as {others} {plural}, {passed}: layout {} in INDEX.md",
                        g.id
                    ),
                );
            }
        }
        notes
    }

    /// The section of INDEX.md; empty without a layout.
    pub(super) fn markdown(&self) -> String {
        if self.groups.is_empty() {
            return String::new();
        }
        let mut out = String::from(
            "\n### Same layouts\n\n\
             A STRUCT of the same member types in the same order and nesting lies in each place of a line: the \
             members are positional, so `propose --like A B` copies the names of one place to another. Places the \
             code passes into each other (an actual to its formal, a block move, an assignment of the whole STRUCT; \
             each pair with what passes it) hold the same data, and a name carries over. Places alike only may mean \
             something else: check the writers and readers of each before copying a name. Each place carries a \
             note at its declaration.\n\n",
        );
        for g in &self.groups {
            out += &group_text(g);
        }
        out
    }
}

/// The lines of one layout: its places, then each set passed into each
/// other with the evidence of its pairs, then the places alike only.
fn group_text(g: &Group) -> String {
    let head = format!(
        "- {}: {} members, {} places",
        g.id,
        g.members,
        g.places.len()
    );
    if g.passed.is_empty() {
        return format!(
            "{head}, alike only (no code passes one into another): {}\n",
            places_text(&g.places)
        );
    }
    let mut out = format!("{head}: {}\n", places_text(&g.places));
    for set in &g.passed {
        out += &format!(
            "  - {} passed into each other: {}\n",
            set.id,
            places_text(&set.places)
        );
        for pair in &set.pairs {
            out += &format!(
                "    - {}.{} and {}.{}: {}\n",
                pair.a.block,
                pair.a.path,
                pair.b.block,
                pair.b.path,
                why_text(&pair.why)
            );
        }
    }
    let alone: Vec<Place> = g
        .places
        .iter()
        .filter(|p| !g.passed.iter().any(|s| s.places.contains(p)))
        .cloned()
        .collect();
    if !alone.is_empty() {
        out += &format!("  - alike only: {}\n", places_text(&alone));
    }
    out
}

/// More is noise: the first ways a pair is passed, then how many more.
const WHY_SHOWN: usize = 2;

fn why_text(why: &[String]) -> String {
    let mut text = why
        .iter()
        .take(WHY_SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    if why.len() > WHY_SHOWN {
        text += &format!("; +{} more", why.len() - WHY_SHOWN);
    }
    text
}

/// The sets of `places` that `links` join, directly or through one
/// another, each of two places or more, largest first: `L3a`, `L3b`.
fn passed_sets(id: &str, places: &[Place], links: &[Link]) -> Vec<Passed> {
    let index: BTreeMap<&Place, usize> = places.iter().enumerate().map(|(i, p)| (p, i)).collect();
    let mut pairs: BTreeMap<(usize, usize), Vec<String>> = BTreeMap::new();
    for link in links {
        let (Some(&a), Some(&b)) = (index.get(&link.a), index.get(&link.b)) else {
            continue;
        };
        if a == b {
            continue;
        }
        let why = pairs.entry((a.min(b), a.max(b))).or_default();
        if !why.contains(&link.why) {
            why.push(link.why.clone());
        }
    }
    // each place's set: the lowest place it is joined to
    let mut root: Vec<usize> = (0..places.len()).collect();
    fn find(root: &mut [usize], at: usize) -> usize {
        let mut at = at;
        while root[at] != at {
            root[at] = root[root[at]];
            at = root[at];
        }
        at
    }
    for &(a, b) in pairs.keys() {
        let (ra, rb) = (find(&mut root, a), find(&mut root, b));
        root[ra.max(rb)] = ra.min(rb);
    }
    let mut sets: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for at in 0..places.len() {
        let r = find(&mut root, at);
        sets.entry(r).or_default().insert(at);
    }
    let mut sets: Vec<BTreeSet<usize>> = sets.into_values().filter(|s| s.len() >= 2).collect();
    sets.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
    sets.into_iter()
        .enumerate()
        .map(|(n, set)| Passed {
            id: format!("{id}{}", set_letter(n)),
            places: set.iter().map(|&i| places[i].clone()).collect(),
            pairs: pairs
                .iter()
                .filter(|((a, _), _)| set.contains(a))
                .map(|(&(a, b), why)| Pair {
                    a: places[a].clone(),
                    b: places[b].clone(),
                    why: why.clone(),
                })
                .collect(),
        })
        .collect()
}

/// `a`..`z`, then `aa`, `ab`: the sets of one layout.
fn set_letter(n: usize) -> String {
    let letter = |i: usize| char::from(b'a' + (i % 26) as u8);
    match n < 26 {
        true => letter(n).to_string(),
        false => format!("{}{}", letter(n / 26 - 1), letter(n)),
    }
}

/// `DB16.Boiler1, DB16.Boiler2, FB73.IO12`.
fn places_text(places: &[Place]) -> String {
    places
        .iter()
        .map(|p| format!("{}.{}", p.block, p.path))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(path: &str, ty: &str) -> Variable {
        Variable {
            var: path.to_owned(),
            section: "VAR",
            declared: path.to_owned(),
            name: path.to_owned(),
            ty: ty.to_owned(),
            named_by: None,
        }
    }

    /// A STRUCT `root` of the member types `tys`, members named `root.M<i>`.
    fn st(root: &str, tys: &[&str]) -> Vec<Variable> {
        let mut vars = vec![var(root, "STRUCT")];
        vars.extend(
            tys.iter()
                .enumerate()
                .map(|(i, ty)| var(&format!("{root}.M{i}"), ty)),
        );
        vars
    }

    fn blocks(list: &[(&str, Vec<Variable>)]) -> Vec<(String, Vec<Variable>)> {
        list.iter()
            .map(|(name, vars)| ((*name).to_owned(), vars.clone()))
            .collect()
    }

    fn at(places: &[Place]) -> Vec<String> {
        places
            .iter()
            .map(|p| format!("{}.{}", p.block, p.path))
            .collect()
    }

    #[test]
    fn a_layout_in_two_places_is_one_group_whatever_the_names() {
        let mut other = st("IO3", &["REAL", "BOOL", "INT"]);
        other[1].name = "IO3.Speed".to_owned();
        let found = Layouts::find(
            &blocks(&[
                ("DB18", st("STAT0", &["REAL", "BOOL", "INT"])),
                ("FB52", other),
                ("FB73", st("IO75", &["REAL", "BOOL", "INT"])),
            ]),
            &[],
        );
        assert_eq!(found.groups.len(), 1);
        let g = &found.groups[0];
        assert_eq!((g.id.as_str(), g.members), ("L1", 3));
        assert_eq!(at(&g.places), ["DB18.STAT0", "FB52.IO3", "FB73.IO75"]);
    }

    #[test]
    fn a_type_or_an_order_that_differs_is_another_layout() {
        let found = Layouts::find(
            &blocks(&[
                ("DB1", st("STAT0", &["REAL", "BOOL", "INT"])),
                ("FB2", st("IO0", &["REAL", "BOOL", "WORD"])),
                ("FB3", st("IO0", &["BOOL", "REAL", "INT"])),
                ("FB4", st("IO0", &["REAL", "BOOL"])),
                ("FB5", st("IO0", &["REAL", "ARRAY[1..2] OF BOOL", "INT"])),
            ]),
            &[],
        );
        assert_eq!(found, Layouts::default());
    }

    /// A STRUCT in a STRUCT is its own place, and the nesting is part of
    /// the shape: the same leaves flat are another layout.
    #[test]
    fn nesting_counts_and_a_nested_struct_is_a_place_too() {
        let mut nested = st("A", &["REAL", "INT"]);
        nested.extend(st("A.B", &["BOOL", "BOOL"]));
        let mut flat = st("A", &["REAL", "INT"]);
        flat.push(var("A.M2", "BOOL"));
        flat.push(var("A.M3", "BOOL"));
        let found = Layouts::find(
            &blocks(&[
                ("DB1", nested.clone()),
                ("DB2", nested),
                ("DB3", flat),
                ("FB4", st("S", &["BOOL", "BOOL"])),
            ]),
            &[],
        );
        let list: Vec<_> = found.groups.iter().map(|g| at(&g.places)).collect();
        assert_eq!(
            list,
            [vec!["DB1.A", "DB2.A"], vec!["DB1.A.B", "DB2.A.B", "FB4.S"]]
        );
    }

    #[test]
    fn a_struct_of_one_member_is_no_layout() {
        let found = Layouts::find(
            &blocks(&[("DB1", st("S", &["REAL"])), ("DB2", st("S", &["REAL"]))]),
            &[],
        );
        assert_eq!(found, Layouts::default());
    }

    #[test]
    fn each_place_has_its_note_and_the_index_its_line() {
        let found = Layouts::find(
            &blocks(&[
                ("DB1", st("S", &["REAL", "INT"])),
                ("FB2", st("IO0", &["REAL", "INT"])),
                ("FB3", st("IO0", &["REAL", "INT"])),
            ]),
            &[],
        );
        let notes = found.notes_of("FB2");
        assert_eq!(
            notes["IO0"],
            "same layout as 2 others, alike only, passed into none: layout L1 in INDEX.md"
        );
        assert!(found.notes_of("FB9").is_empty());
        assert!(found.markdown().contains(
            "- L1: 2 members, 3 places, alike only (no code passes one into another): DB1.S, FB2.IO0, FB3.IO0\n"
        ));
    }

    fn link(a: &str, b: &str, why: &str) -> Link {
        let place = |text: &str| {
            let (block, path) = text.split_once('.').unwrap();
            Place {
                block: block.to_owned(),
                path: path.to_owned(),
            }
        };
        Link {
            a: place(a),
            b: place(b),
            why: why.to_owned(),
        }
    }

    /// A record passed to a formal, copied whole into a static and passed
    /// on: one set, each pair with its evidence; a record alike in types
    /// only stays apart, and a link to a place of another layout or to a
    /// leaf is no evidence.
    #[test]
    fn places_passed_into_each_other_are_told_from_places_alike_only() {
        let found = Layouts::find(
            &blocks(&[
                ("DB1", st("S", &["REAL", "INT"])),
                ("DB2", st("T", &["REAL", "INT"])),
                ("FB3", st("IO0", &["REAL", "INT"])),
                ("FB3", st("Copy", &["REAL", "INT"])),
                ("FB4", st("IO1", &["REAL", "INT"])),
                ("DB5", st("U", &["BOOL", "BOOL"])),
            ]),
            &[
                link("DB1.S", "FB3.IO0", "OB1 calls FB3 via DB30 (IO0 := DB1.S)"),
                link("DB1.S", "FB3.IO0", "FC9 calls FB3 via DB31 (IO0 := DB1.S)"),
                link("DB1.S", "FB3.IO0", "OB1 calls FB3 via DB30 (IO0 := DB1.S)"),
                link(
                    "DB1.S",
                    "FB3.IO0",
                    "OB35 calls FB3 via DB32 (IO0 := \"D\".S)",
                ),
                link("FB3.IO0", "FB3.Copy", "FB3 assigns it whole (Copy := IO0)"),
                link(
                    "FB3.Copy",
                    "FB4.IO1",
                    "FB3 calls FB4 via #inst (IO1 := Copy)",
                ),
                link(
                    "DB2.T",
                    "DB5.U",
                    "FC1 moves it (SFC20(SRCBLK := DB2.T, DSTBLK := DB5.U))",
                ),
                link("DB2.T", "DB2.T.M0", "FC1 assigns it whole (T.M0 := T)"),
            ],
        );
        let g = &found.groups[0];
        assert_eq!(g.passed.len(), 1);
        let set = &g.passed[0];
        assert_eq!(set.id, "L1a");
        assert_eq!(at(&set.places), ["DB1.S", "FB3.Copy", "FB3.IO0", "FB4.IO1"]);
        let text = found.markdown();
        let expected = "\
- L1: 2 members, 5 places: DB1.S, DB2.T, FB3.Copy, FB3.IO0, FB4.IO1
  - L1a passed into each other: DB1.S, FB3.Copy, FB3.IO0, FB4.IO1
    - DB1.S and FB3.IO0: OB1 calls FB3 via DB30 (IO0 := DB1.S); FC9 calls FB3 via DB31 (IO0 := DB1.S); +1 more
    - FB3.Copy and FB3.IO0: FB3 assigns it whole (Copy := IO0)
    - FB3.Copy and FB4.IO1: FB3 calls FB4 via #inst (IO1 := Copy)
  - alike only: DB2.T
";
        assert!(text.contains(expected), "{text}");
        assert_eq!(
            found.notes_of("FB4")["IO1"],
            "same layout as 4 others, passed into each other with 3 of them (L1a): layout L1 in INDEX.md"
        );
        assert_eq!(
            found.notes_of("DB2")["T"],
            "same layout as 4 others, alike only, passed into none: layout L1 in INDEX.md"
        );
    }

    #[test]
    fn two_sets_of_one_layout_are_lettered_largest_first() {
        let found = Layouts::find(
            &blocks(&[
                ("DB1", st("A", &["REAL", "INT"])),
                ("DB1", st("B", &["REAL", "INT"])),
                ("DB2", st("C", &["REAL", "INT"])),
                ("DB2", st("D", &["REAL", "INT"])),
                ("DB2", st("E", &["REAL", "INT"])),
            ]),
            &[
                link("DB1.A", "DB1.B", "x"),
                link("DB2.E", "DB2.D", "y"),
                link("DB2.C", "DB2.D", "z"),
            ],
        );
        let sets: Vec<_> = found.groups[0]
            .passed
            .iter()
            .map(|s| (s.id.as_str(), at(&s.places)))
            .collect();
        assert_eq!(
            sets,
            [
                (
                    "L1a",
                    vec!["DB2.C".to_owned(), "DB2.D".to_owned(), "DB2.E".to_owned()]
                ),
                ("L1b", vec!["DB1.A".to_owned(), "DB1.B".to_owned()]),
            ]
        );
        assert_eq!(set_letter(25), "z");
        assert_eq!(set_letter(26), "aa");
        assert_eq!(set_letter(27), "ab");
    }
}
