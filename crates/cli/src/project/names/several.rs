//! Merging the names of several offline donors: a pure choice over what
//! each donor's own [`super::offline_names::found`] returned. One donor
//! gives a block all its names; donors are never mixed inside a block.
//! Exact beats Moved beats InterfaceOnly, and an earlier donor in the
//! command wins a tie. An instance DB follows the donor chosen for its FB
//! when that donor also named the DB. Symbol-table addresses are chosen
//! one address at a time, first donor first, except that a symbol naming
//! a block follows the block's chosen donor when that donor names it too.

use super::{
    SYMBOLS,
    matching::MatchKind,
    offline_names::{Candidate, Found, UsedPair},
};
use crate::symbols::symbol_key;
use sclbench_mc7::{DbOrigin, db_origin};
use sclbench_s7p::{Block, BlockType};
use std::collections::{BTreeMap, BTreeSet};

/// One donor's `found` result and the label its rows say in `why`.
pub(crate) struct Donor {
    pub label: String,
    pub found: Found,
}

/// A candidate together with the donor that gave it.
pub(crate) struct Chosen {
    pub candidate: Candidate,
    pub donor: usize,
}

/// A moved pair together with the donor that chose it.
pub(crate) struct ChosenPair {
    pub pair: UsedPair,
    pub donor: usize,
}

/// Another donor's different name for a variable, at the same match class.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct Alternative {
    pub var: String,
    pub name: String,
    pub donor: String,
}

/// The result of merging the donors' results.
pub(crate) struct Merged {
    pub chosen: Vec<Chosen>,
    pub pairs: Vec<ChosenPair>,
    pub alternatives: BTreeMap<String, Vec<Alternative>>,
}

/// Per-donor lookup tables, built in one pass over its candidates.
struct Index {
    /// Block key (`FB10`) to its candidates' indices, in their order.
    blocks: BTreeMap<String, Vec<usize>>,
    /// Block key and positional variable to the first candidate's index.
    block_var: BTreeMap<(String, String), usize>,
    /// Symbol address key to its candidates' indices.
    symbols: BTreeMap<String, Vec<usize>>,
    /// Upload block key to its used moved pair's index.
    pair_by_block: BTreeMap<String, usize>,
}

impl Index {
    fn of(found: &Found) -> Self {
        let mut index = Index {
            blocks: BTreeMap::new(),
            block_var: BTreeMap::new(),
            symbols: BTreeMap::new(),
            pair_by_block: BTreeMap::new(),
        };
        for (i, candidate) in found.candidates.iter().enumerate() {
            if candidate.block == SYMBOLS && candidate.symbol_table {
                index
                    .symbols
                    .entry(candidate.var.clone())
                    .or_default()
                    .push(i);
            } else {
                index
                    .blocks
                    .entry(candidate.block.clone())
                    .or_default()
                    .push(i);
                index
                    .block_var
                    .entry((candidate.block.clone(), candidate.var.clone()))
                    .or_insert(i);
            }
        }
        for (i, pair) in found.pairs.iter().enumerate() {
            index.pair_by_block.insert(pair.block.clone(), i);
        }
        index
    }
}

/// Exact first, then Moved, then InterfaceOnly.
fn rank(kind: MatchKind) -> u8 {
    match kind {
        MatchKind::Exact => 0,
        MatchKind::Moved => 1,
        MatchKind::InterfaceOnly => 2,
    }
}

/// Rule 2: the donor with the best class for `block`, earlier donor on a tie.
fn class_in_donor(
    di: usize,
    block: &str,
    indexes: &[Index],
    donors: &[Donor],
) -> Option<MatchKind> {
    if !indexes[di].blocks.contains_key(block) {
        return None;
    }
    donors[di].found.classes.get(block).copied()
}

/// The instance FB of every DB block in `blocks`, keyed `DB<n>`.
pub(crate) fn instance_owners(blocks: &[Block]) -> BTreeMap<String, u16> {
    let mut owners = BTreeMap::new();
    for block in blocks.iter().filter(|b| b.kind == BlockType::Db) {
        if let Some(fb) = instance_fb(block) {
            owners.insert(format!("DB{}", block.number), fb);
        }
    }
    owners
}

/// Chooses the winning donor index and match class for each block key:
/// Exact beats Moved beats InterfaceOnly, earlier donor wins a tie, and
/// an instance DB follows the donor chosen for its FB when that donor
/// also matches the DB.
pub(crate) fn choose_block_donors(
    keys: &[String],
    owners: &BTreeMap<String, u16>,
    donor_count: usize,
    class_of: impl Fn(usize, &str) -> Option<MatchKind>,
) -> BTreeMap<String, (usize, MatchKind)> {
    let mut rule_two_choices: BTreeMap<String, (usize, MatchKind)> = BTreeMap::new();
    for key in keys {
        let mut best: Option<(usize, MatchKind)> = None;
        for di in 0..donor_count {
            let Some(kind) = class_of(di, key) else {
                continue;
            };
            if best.is_none_or(|(_, kind_best)| rank(kind) < rank(kind_best)) {
                best = Some((di, kind));
            }
        }
        if let Some(choice) = best {
            rule_two_choices.insert(key.clone(), choice);
        }
    }
    let mut out = BTreeMap::new();
    for key in keys {
        let Some(&(rule_donor, rule_kind)) = rule_two_choices.get(key) else {
            continue;
        };
        let mut donor = rule_donor;
        if let Some(fb) = owners.get(key) {
            let fb_key = format!("FB{fb}");
            if let Some(&(fb_donor, _)) = rule_two_choices.get(&fb_key)
                && class_of(fb_donor, key).is_some()
            {
                donor = fb_donor;
            }
        }
        let kind = class_of(donor, key).unwrap_or(rule_kind);
        out.insert(key.clone(), (donor, kind));
    }
    out
}

/// `FB 12` (as the layer keys a block symbol) as `FB12`.
fn block_key_of_symbol(var: &str) -> Option<String> {
    let key = symbol_key(var)?;
    Some(key.replace(' ', ""))
}

/// The instance FB of an upload DB, from its interface record's origin
/// (`sclbench_mc7::db_origin`, the same call `Program::instance_fb` makes).
fn instance_fb(block: &Block) -> Option<u16> {
    let code = super::super::core::subblocks::code_subblock(block)?;
    match db_origin(&code.interface)? {
        DbOrigin::Fb(fb) => Some(fb),
        DbOrigin::Global | DbOrigin::Udt(_) | DbOrigin::Sfb(_) => None,
    }
}

/// Merges the donors' results. `blocks` is the upload folder, for the
/// instance FB of its DBs; only the results of `found` are otherwise read.
pub(crate) fn merge(blocks: &[Block], donors: &[Donor]) -> Merged {
    let indexes: Vec<Index> = donors.iter().map(|d| Index::of(&d.found)).collect();
    let mut chosen = Vec::new();
    let mut pairs = Vec::new();
    let mut alternatives: BTreeMap<String, Vec<Alternative>> = BTreeMap::new();
    let mut chosen_block: BTreeMap<String, usize> = BTreeMap::new();

    // The upload blocks that some donor named, in upload order.
    let mut named: BTreeSet<String> = BTreeSet::new();
    for index in &indexes {
        named.extend(index.blocks.keys().cloned());
    }
    let mut order: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for block in blocks {
        let key = format!("{}{}", block.kind, block.number);
        if named.contains(&key) && seen.insert(key.clone()) {
            order.push(key);
        }
    }
    for index in &indexes {
        for key in index.blocks.keys() {
            if seen.insert(key.clone()) {
                order.push(key.clone());
            }
        }
    }

    let owners = instance_owners(blocks);
    let choices = choose_block_donors(&order, &owners, donors.len(), |di, key| {
        class_in_donor(di, key, &indexes, donors)
    });

    for key in &order {
        let Some(&(donor, kind)) = choices.get(key) else {
            continue;
        };
        chosen_block.insert(key.clone(), donor);
        let Some(indices) = indexes[donor].blocks.get(key) else {
            continue;
        };
        for &ci in indices {
            let candidate = donors[donor].found.candidates[ci].clone();
            // Different names at the same match class are reported; a
            // weaker class donor is not shown.
            for (other, other_index) in indexes.iter().enumerate() {
                if other == donor {
                    continue;
                }
                let Some(other_kind) = donors[other].found.classes.get(key).copied() else {
                    continue;
                };
                if other_kind != kind {
                    continue;
                }
                let Some(&oi) = other_index
                    .block_var
                    .get(&(key.clone(), candidate.var.clone()))
                else {
                    continue;
                };
                let alternative = &donors[other].found.candidates[oi];
                if alternative.name != candidate.name {
                    alternatives
                        .entry(key.clone())
                        .or_default()
                        .push(Alternative {
                            var: candidate.var.clone(),
                            name: alternative.name.clone(),
                            donor: donors[other].label.clone(),
                        });
                }
            }
            chosen.push(Chosen { candidate, donor });
        }
        if let Some(&pi) = indexes[donor].pair_by_block.get(key) {
            pairs.push(ChosenPair {
                pair: donors[donor].found.pairs[pi].clone(),
                donor,
            });
        }
    }
    pairs.sort_by(|a, b| a.pair.block.cmp(&b.pair.block));

    // Rule 4: each symbol address is its own choice, first donor first.
    let mut symbol_order: Vec<String> = Vec::new();
    let mut seen_symbols: BTreeSet<String> = BTreeSet::new();
    for donor in donors {
        for candidate in &donor.found.candidates {
            if candidate.block == SYMBOLS
                && candidate.symbol_table
                && seen_symbols.insert(candidate.var.clone())
            {
                symbol_order.push(candidate.var.clone());
            }
        }
    }
    for var in symbol_order {
        let Some(first) = (0..donors.len()).find(|&di| indexes[di].symbols.contains_key(&var))
        else {
            continue;
        };
        let mut donor = first;
        if let Some(block) = block_key_of_symbol(&var)
            && let Some(&block_donor) = chosen_block.get(&block)
            && block_donor != donor
            && indexes[block_donor].symbols.contains_key(&var)
        {
            donor = block_donor;
        }
        let Some(indices) = indexes[donor].symbols.get(&var) else {
            continue;
        };
        let names: BTreeSet<&str> = indices
            .iter()
            .map(|&i| donors[donor].found.candidates[i].name.as_str())
            .collect();
        for &ci in indices {
            chosen.push(Chosen {
                candidate: donors[donor].found.candidates[ci].clone(),
                donor,
            });
        }
        for (other, other_index) in indexes.iter().enumerate() {
            if other == donor {
                continue;
            }
            let Some(other_indices) = other_index.symbols.get(&var) else {
                continue;
            };
            for &oi in other_indices {
                let alternative = &donors[other].found.candidates[oi];
                if !names.contains(alternative.name.as_str()) {
                    alternatives
                        .entry(SYMBOLS.to_owned())
                        .or_default()
                        .push(Alternative {
                            var: var.clone(),
                            name: alternative.name.clone(),
                            donor: donors[other].label.clone(),
                        });
                }
            }
        }
    }
    alternatives.retain(|_, list| !list.is_empty());
    Merged {
        chosen,
        pairs,
        alternatives,
    }
}

#[cfg(test)]
mod tests {
    use super::{Alternative, Donor, merge};
    use crate::project::names::{
        matching::MatchKind,
        offline_names::{Candidate, Found},
    };
    use sclbench_s7p::{Block, BlockType, Language, Subblock, SubblockKind};

    fn candidate(block: &str, var: &str, name: &str, symbol: bool) -> Candidate {
        Candidate {
            block: block.into(),
            var: var.into(),
            name: name.into(),
            comment: String::new(),
            same_code: false,
            layout: false,
            symbol_table: symbol,
            donor: None,
        }
    }

    fn found(candidates: Vec<Candidate>, classes: &[(&str, MatchKind)]) -> Found {
        Found {
            candidates,
            pairs: Vec::new(),
            classes: classes.iter().map(|(b, k)| ((*b).into(), *k)).collect(),
        }
    }

    fn donor(label: &str, found: Found) -> Donor {
        Donor {
            label: label.into(),
            found,
        }
    }

    fn subblock(kind: u32, interface: &[u8], code: &[u8]) -> Subblock {
        Subblock {
            attributes: 0,
            password: 0,
            kind: SubblockKind::from_code(kind),
            instance_access: None,
            language: Language::Other(0),
            code: code.to_vec(),
            interface: interface.to_vec(),
            extra: Vec::new(),
            lengths: [code.len(), interface.len(), 0],
            local_data_length: 0,
            timestamp1: Vec::new(),
            timestamp2: Vec::new(),
            author: Vec::new(),
            family: Vec::new(),
            name: Vec::new(),
            version: Vec::new(),
        }
    }

    fn db_block(number: u32, fb: u16) -> Block {
        let mut interface = vec![0x0a];
        interface.extend_from_slice(&fb.to_le_bytes());
        interface.extend_from_slice(&[7, 0, 0, 0, 0x11, 4, 2, 5, 4, 5, 4]);
        Block {
            problems: Vec::new(),
            id: String::new(),
            kind: BlockType::Db,
            number,
            language: Language::Other(0),
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks: vec![subblock(10, &interface, &[0; 8])],
        }
    }

    #[test]
    fn one_donor_wins_by_class_then_command_order() {
        let cases = [
            (
                vec![
                    donor(
                        "A",
                        found(
                            vec![candidate("FB10", "IN0", "A", false)],
                            &[("FB10", MatchKind::Moved)],
                        ),
                    ),
                    donor(
                        "B",
                        found(
                            vec![candidate("FB10", "IN0", "B", false)],
                            &[("FB10", MatchKind::Exact)],
                        ),
                    ),
                ],
                "B",
            ),
            (
                vec![
                    donor(
                        "B",
                        found(
                            vec![candidate("FB10", "IN0", "B", false)],
                            &[("FB10", MatchKind::Exact)],
                        ),
                    ),
                    donor(
                        "A",
                        found(
                            vec![candidate("FB10", "IN0", "A", false)],
                            &[("FB10", MatchKind::Moved)],
                        ),
                    ),
                ],
                "B",
            ),
            (
                vec![
                    donor(
                        "A",
                        found(
                            vec![candidate("FB10", "IN0", "A", false)],
                            &[("FB10", MatchKind::InterfaceOnly)],
                        ),
                    ),
                    donor(
                        "B",
                        found(
                            vec![candidate("FB10", "IN0", "B", false)],
                            &[("FB10", MatchKind::Exact)],
                        ),
                    ),
                ],
                "B",
            ),
            (
                vec![
                    donor(
                        "A",
                        found(
                            vec![candidate("FB10", "IN0", "A", false)],
                            &[("FB10", MatchKind::Moved)],
                        ),
                    ),
                    donor(
                        "B",
                        found(
                            vec![candidate("FB10", "IN0", "B", false)],
                            &[("FB10", MatchKind::InterfaceOnly)],
                        ),
                    ),
                ],
                "A",
            ),
        ];
        for (donors, want) in cases {
            let merged = merge(&[], &donors);
            assert_eq!(merged.chosen.len(), 1);
            assert_eq!(merged.chosen[0].candidate.name, want);
        }
    }

    #[test]
    fn equal_classes_report_other_names_and_weaker_ones_do_not() {
        let exact = |label: &str, name: &str| {
            donor(
                label,
                found(
                    vec![candidate("FB10", "IN0", name, false)],
                    &[("FB10", MatchKind::Exact)],
                ),
            )
        };
        let merged = merge(&[], &[exact("A", "First"), exact("B", "Second")]);
        assert_eq!(merged.chosen[0].candidate.name, "First");
        assert_eq!(
            merged.alternatives.get("FB10"),
            Some(&vec![Alternative {
                var: "IN0".into(),
                name: "Second".into(),
                donor: "B".into(),
            }])
        );
        let merged = merge(&[], &[exact("B", "Second"), exact("A", "First")]);
        assert_eq!(merged.chosen[0].candidate.name, "Second");
        assert_eq!(merged.alternatives["FB10"][0].name, "First");
        let same = merge(&[], &[exact("A", "Same"), exact("B", "Same")]);
        assert!(same.alternatives.is_empty());
        let moved = donor(
            "B",
            found(
                vec![candidate("FB10", "IN0", "Other", false)],
                &[("FB10", MatchKind::Moved)],
            ),
        );
        let weaker = merge(&[], &[exact("A", "First"), moved]);
        assert_eq!(weaker.chosen[0].candidate.name, "First");
        assert!(weaker.alternatives.is_empty());
    }

    #[test]
    fn an_instance_db_follows_its_fb_donor_even_when_its_db_class_is_weaker() {
        let blocks = vec![db_block(10, 1)];
        let donors = [
            donor(
                "A",
                found(
                    vec![
                        candidate("FB1", "IN0", "FbA", false),
                        candidate("DB10", "STAT0", "DbA", false),
                    ],
                    &[
                        ("FB1", MatchKind::InterfaceOnly),
                        ("DB10", MatchKind::Exact),
                    ],
                ),
            ),
            donor(
                "B",
                found(
                    vec![
                        candidate("FB1", "IN0", "FbB", false),
                        candidate("DB10", "STAT0", "DbB", false),
                    ],
                    &[
                        ("FB1", MatchKind::Exact),
                        ("DB10", MatchKind::InterfaceOnly),
                    ],
                ),
            ),
        ];
        let merged = merge(&blocks, &donors);
        let db = merged
            .chosen
            .iter()
            .find(|c| c.candidate.block == "DB10")
            .unwrap();
        assert_eq!(db.candidate.name, "DbB");
        assert_eq!(db.donor, 1);
        assert!(!merged.alternatives.contains_key("DB10"));
    }

    #[test]
    fn symbols_choose_per_address_and_follow_a_block_donor() {
        let donors = [
            donor(
                "A",
                found(
                    vec![
                        candidate("FB12", "IN0", "RoleA", false),
                        candidate("SYMBOLS", "FB 12", "RoleA", true),
                        candidate("SYMBOLS", "M 10.3", "FlagA", true),
                        candidate("SYMBOLS", "M 20.0", "OnlyA", true),
                    ],
                    &[("FB12", MatchKind::InterfaceOnly)],
                ),
            ),
            donor(
                "B",
                found(
                    vec![
                        candidate("FB12", "IN0", "RoleB", false),
                        candidate("SYMBOLS", "FB 12", "RoleB", true),
                        candidate("SYMBOLS", "M 10.3", "FlagB", true),
                        candidate("SYMBOLS", "M 30.0", "OnlyB", true),
                    ],
                    &[("FB12", MatchKind::Exact)],
                ),
            ),
        ];
        let merged = merge(&[], &donors);
        let symbol = |var: &str| {
            merged
                .chosen
                .iter()
                .find(|c| c.candidate.block == "SYMBOLS" && c.candidate.var == var)
                .unwrap()
        };
        assert_eq!(symbol("M 10.3").candidate.name, "FlagA");
        assert_eq!(symbol("M 20.0").candidate.name, "OnlyA");
        assert_eq!(symbol("M 30.0").candidate.name, "OnlyB");
        // FB12's block donor is B, so its block symbol comes from B too.
        assert_eq!(symbol("FB 12").candidate.name, "RoleB");
        assert_eq!(symbol("FB 12").donor, 1);
    }
}
