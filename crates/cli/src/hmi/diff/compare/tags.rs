//! Tags: paired by exact name, the rest by address and type (and connection
//! where both know it) only when unique on both sides, then only in A/B.

use super::super::model::{Model, Tag};
use super::common::FieldPair;
use super::matching::pair_items;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize)]
pub struct TagRow {
    pub name: String,
    pub address: String,
    #[serde(rename = "type")]
    pub type_text: String,
    pub connection: Option<String>,
    pub internal: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RenamedRow {
    pub old: String,
    pub new: String,
    pub address: String,
    #[serde(rename = "type")]
    pub type_text: String,
    pub connection: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TagDiff {
    pub in_both: usize,
    pub exact: usize,
    pub renamed: usize,
    pub only_a: usize,
    pub only_b: usize,
    pub internal_only_a: usize,
    pub internal_only_b: usize,
    pub address_differs: usize,
    #[serde(rename = "type_differs")]
    pub type_differs: usize,
    pub connection_differs: usize,
    pub not_understood_a: usize,
    pub not_understood_b: usize,
    pub renamed_rows: Vec<RenamedRow>,
    pub only_a_rows: Vec<TagRow>,
    pub only_b_rows: Vec<TagRow>,
    pub internal_only_a_rows: Vec<TagRow>,
    pub internal_only_b_rows: Vec<TagRow>,
    pub address_rows: Vec<FieldPair>,
    pub type_rows: Vec<FieldPair>,
    pub connection_rows: Vec<FieldPair>,
}

fn tag_row(tag: &Tag) -> TagRow {
    TagRow {
        name: tag.name.clone(),
        address: tag.address.clone(),
        type_text: tag.type_text.clone(),
        connection: tag.connection.clone(),
        internal: tag.internal,
    }
}

fn connections_compatible(a: &Tag, b: &Tag) -> bool {
    a.connection == b.connection || a.connection.is_none() || b.connection.is_none()
}

fn connection_text(connection: &Option<String>) -> String {
    connection.clone().unwrap_or_else(|| "internal".to_owned())
}

struct ExactMatch {
    a_matched: Vec<bool>,
    b_used: Vec<bool>,
    in_both: usize,
    address_rows: Vec<FieldPair>,
    type_rows: Vec<FieldPair>,
    connection_rows: Vec<FieldPair>,
}

fn match_exact(a: &Model, b: &Model) -> ExactMatch {
    let pairing = pair_items(
        &a.tags,
        &b.tags,
        |tag| {
            if tag.understood {
                vec![tag.name.clone()]
            } else {
                Vec::new()
            }
        },
        |tag| {
            if tag.understood {
                vec![tag.name.clone()]
            } else {
                Vec::new()
            }
        },
    );
    let mut a_matched = vec![false; a.tags.len()];
    let mut b_used = vec![false; b.tags.len()];
    let mut address_rows = Vec::new();
    let mut type_rows = Vec::new();
    let mut connection_rows = Vec::new();
    for &(ai, bi) in &pairing.pairs {
        a_matched[ai] = true;
        b_used[bi] = true;
        let at = &a.tags[ai];
        let bt = &b.tags[bi];
        if at.address != bt.address {
            address_rows.push(FieldPair {
                name: at.name.clone(),
                a: at.address.clone(),
                b: bt.address.clone(),
            });
        }
        if at.type_text != bt.type_text {
            type_rows.push(FieldPair {
                name: at.name.clone(),
                a: at.type_text.clone(),
                b: bt.type_text.clone(),
            });
        }
        if at.connection != bt.connection {
            connection_rows.push(FieldPair {
                name: at.name.clone(),
                a: connection_text(&at.connection),
                b: connection_text(&bt.connection),
            });
        }
    }
    ExactMatch {
        a_matched,
        b_used,
        in_both: pairing.pairs.len(),
        address_rows,
        type_rows,
        connection_rows,
    }
}

fn match_renamed(
    a: &Model,
    b: &Model,
    a_matched: &mut [bool],
    b_used: &mut [bool],
) -> Vec<RenamedRow> {
    let unpaired_a: Vec<usize> = (0..a.tags.len())
        .filter(|&index| a.tags[index].understood && !a_matched[index])
        .collect();
    let unpaired_b: Vec<usize> = (0..b.tags.len())
        .filter(|&index| b.tags[index].understood && !b_used[index])
        .collect();
    let mut candidates_b: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &ai in &unpaired_a {
        let at = &a.tags[ai];
        for &bi in &unpaired_b {
            let bt = &b.tags[bi];
            if at.address == bt.address
                && at.type_text == bt.type_text
                && connections_compatible(at, bt)
            {
                candidates_b.entry(ai).or_default().push(bi);
            }
        }
    }
    let mut candidates_a: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (&ai, bs) in &candidates_b {
        for &bi in bs {
            candidates_a.entry(bi).or_default().push(ai);
        }
    }
    let mut rows = Vec::new();
    for (&ai, bs) in &candidates_b {
        if bs.len() != 1 {
            continue;
        }
        let bi = bs[0];
        if candidates_a.get(&bi).map_or(0, Vec::len) != 1 {
            continue;
        }
        let at = &a.tags[ai];
        let bt = &b.tags[bi];
        a_matched[ai] = true;
        b_used[bi] = true;
        rows.push(RenamedRow {
            old: at.name.clone(),
            new: bt.name.clone(),
            address: at.address.clone(),
            type_text: at.type_text.clone(),
            connection: at.connection.clone().or_else(|| bt.connection.clone()),
        });
    }
    rows
}

struct Leftovers {
    only_a_rows: Vec<TagRow>,
    only_b_rows: Vec<TagRow>,
    internal_only_a_rows: Vec<TagRow>,
    internal_only_b_rows: Vec<TagRow>,
}

fn tag_leftovers(a: &Model, b: &Model, a_matched: &[bool], b_used: &[bool]) -> Leftovers {
    let mut leftovers = Leftovers {
        only_a_rows: Vec::new(),
        only_b_rows: Vec::new(),
        internal_only_a_rows: Vec::new(),
        internal_only_b_rows: Vec::new(),
    };
    for (index, tag) in a.tags.iter().enumerate() {
        if !tag.understood || a_matched[index] {
            continue;
        }
        if tag.internal && a.format.is_panel() {
            leftovers.internal_only_a_rows.push(tag_row(tag));
        } else {
            leftovers.only_a_rows.push(tag_row(tag));
        }
    }
    for (index, tag) in b.tags.iter().enumerate() {
        if !tag.understood || b_used[index] {
            continue;
        }
        if tag.internal && b.format.is_panel() {
            leftovers.internal_only_b_rows.push(tag_row(tag));
        } else {
            leftovers.only_b_rows.push(tag_row(tag));
        }
    }
    leftovers
}

pub(super) fn compare_tags(a: &Model, b: &Model) -> TagDiff {
    let mut exact = match_exact(a, b);
    let renamed_rows = match_renamed(a, b, &mut exact.a_matched, &mut exact.b_used);
    let leftovers = tag_leftovers(a, b, &exact.a_matched, &exact.b_used);
    let renamed = renamed_rows.len();
    TagDiff {
        in_both: exact.in_both + renamed,
        exact: exact.in_both,
        renamed,
        only_a: leftovers.only_a_rows.len() + leftovers.internal_only_a_rows.len(),
        only_b: leftovers.only_b_rows.len() + leftovers.internal_only_b_rows.len(),
        internal_only_a: leftovers.internal_only_a_rows.len(),
        internal_only_b: leftovers.internal_only_b_rows.len(),
        address_differs: exact.address_rows.len(),
        type_differs: exact.type_rows.len(),
        connection_differs: exact.connection_rows.len(),
        not_understood_a: super::not_understood_count(a, "tag"),
        not_understood_b: super::not_understood_count(b, "tag"),
        renamed_rows,
        only_a_rows: leftovers.only_a_rows,
        only_b_rows: leftovers.only_b_rows,
        internal_only_a_rows: leftovers.internal_only_a_rows,
        internal_only_b_rows: leftovers.internal_only_b_rows,
        address_rows: exact.address_rows,
        type_rows: exact.type_rows,
        connection_rows: exact.connection_rows,
    }
}
