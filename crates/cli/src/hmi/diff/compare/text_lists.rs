//! Text lists paired by their entries: equal entries are the same list, the
//! unique near match on both sides is shown as probably (a named list or
//! `the same list`), and the rest are not paired.

use super::super::model::{ListValue, LocalizedText, Model, TextList};
use super::common::TextRow;
use super::matching::pair_items;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize)]
pub struct ListSummary {
    pub index: usize,
    pub name: Option<String>,
    pub tag: Option<String>,
    pub address: Option<String>,
    pub entries: usize,
}

impl ListSummary {
    fn from_list(list: &TextList) -> Self {
        Self {
            index: list.index,
            name: list.name.clone(),
            tag: list.tag.clone(),
            address: list.address.clone(),
            entries: list.entries.len(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct EntryDiff {
    pub value: String,
    pub a: Option<Vec<TextRow>>,
    pub b: Option<Vec<TextRow>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SameListRow {
    pub a: Option<ListSummary>,
    pub b: Option<ListSummary>,
    pub names: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProbablyRow {
    pub side: &'static str,
    pub list: ListSummary,
    pub name: Option<String>,
    pub other: Option<ListSummary>,
    pub entries: Vec<EntryDiff>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListDifferRow {
    pub name: String,
    pub a: ListSummary,
    pub b: ListSummary,
    pub entries: Vec<EntryDiff>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TextListDiff {
    pub a_count: usize,
    pub b_count: usize,
    pub same: usize,
    pub probably: usize,
    pub not_paired: usize,
    pub only_a: usize,
    pub only_b: usize,
    pub only_in_project: usize,
    pub repeated: usize,
    pub entries_differ: usize,
    pub not_understood_a: usize,
    pub not_understood_b: usize,
    pub same_rows: Vec<SameListRow>,
    pub probably_rows: Vec<ProbablyRow>,
    pub not_paired_a_rows: Vec<ListSummary>,
    pub not_paired_b_rows: Vec<ListSummary>,
    pub only_a_rows: Vec<ListSummary>,
    pub only_b_rows: Vec<ListSummary>,
    pub only_in_project_rows: Vec<ListSummary>,
    pub differ_rows: Vec<ListDifferRow>,
}

type EntryTexts<'a> = BTreeMap<String, &'a LocalizedText>;
type EntryMap<'a> = BTreeMap<ListValue, Vec<EntryTexts<'a>>>;

fn entry_map(list: &TextList) -> EntryMap<'_> {
    let mut map: EntryMap<'_> = BTreeMap::new();
    for entry in &list.entries {
        let texts: EntryTexts<'_> = entry.texts.iter().map(|text| (text.key(), text)).collect();
        map.entry(entry.value).or_default().push(texts);
    }
    map
}

fn entry_signature(entry: &EntryTexts<'_>) -> Vec<(String, String)> {
    entry
        .iter()
        .map(|(key, text)| (key.clone(), text.text.clone()))
        .collect()
}

fn entries_same(left: &[EntryTexts<'_>], right: &[EntryTexts<'_>]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut left: Vec<Vec<(String, String)>> = left.iter().map(entry_signature).collect();
    let mut right: Vec<Vec<(String, String)>> = right.iter().map(entry_signature).collect();
    left.sort();
    right.sort();
    left == right
}

fn entry_rows(entries: &[EntryTexts<'_>]) -> Option<Vec<TextRow>> {
    if entries.is_empty() {
        return None;
    }
    Some(
        entries
            .iter()
            .flat_map(|entry| entry.values().map(|text| TextRow::from_model(text)))
            .collect(),
    )
}

fn diff_entries(a: &TextList, b: &TextList) -> Vec<EntryDiff> {
    let am = entry_map(a);
    let bm = entry_map(b);
    let values: BTreeSet<ListValue> = am.keys().chain(bm.keys()).copied().collect();
    let mut rows = Vec::new();
    for value in values {
        let left = am.get(&value).map(Vec::as_slice).unwrap_or(&[]);
        let right = bm.get(&value).map(Vec::as_slice).unwrap_or(&[]);
        if entries_same(left, right) {
            continue;
        }
        rows.push(EntryDiff {
            value: value.to_string(),
            a: entry_rows(left),
            b: entry_rows(right),
        });
    }
    rows
}

fn entries_equal(a: &TextList, b: &TextList) -> bool {
    let am = entry_map(a);
    let bm = entry_map(b);
    if am.len() != bm.len() {
        return false;
    }
    am.iter()
        .all(|(value, left)| bm.get(value).is_some_and(|right| entries_same(left, right)))
}

fn entry_score(a: &TextList, b: &TextList) -> usize {
    let am = entry_map(a);
    let bm = entry_map(b);
    am.iter()
        .filter(|(value, left)| {
            bm.get(*value)
                .is_some_and(|right| entries_same(left, right))
        })
        .count()
}

fn unique_best(from: &[&TextList], to: &[&TextList]) -> Vec<Option<usize>> {
    from.iter()
        .map(|list| {
            let mut best_score = 0usize;
            let mut best = None;
            let mut tied = false;
            for (index, candidate) in to.iter().enumerate() {
                let score = entry_score(list, candidate);
                if score > best_score {
                    best_score = score;
                    best = Some(index);
                    tied = false;
                } else if score > 0 && score == best_score {
                    tied = true;
                }
            }
            if tied { None } else { best }
        })
        .collect()
}

/// Pairs of indexes `(left, right)` where each side is the other's single
/// best near match; a list already claimed (or claimed by two) is left out.
fn mutual_best(left: &[&TextList], right: &[&TextList]) -> Vec<(usize, usize)> {
    let left_best = unique_best(left, right);
    let right_best = unique_best(right, left);
    let mut pairs = Vec::new();
    for (left_index, best) in left_best.iter().enumerate() {
        if let Some(right_index) = *best
            && right_best[right_index] == Some(left_index)
        {
            pairs.push((left_index, right_index));
        }
    }
    pairs
}

fn remaining<'a>(lists: &[&'a TextList], used: &[bool]) -> Vec<(usize, &'a TextList)> {
    lists
        .iter()
        .enumerate()
        .filter(|(index, _)| !used[*index])
        .map(|(index, list)| (index, *list))
        .collect()
}

fn match_named_named(lists_a: &[&TextList], lists_b: &[&TextList], diff: &mut TextListDiff) {
    let pairing = pair_items(
        lists_a,
        lists_b,
        |list| vec![list.name.clone().unwrap_or_default()],
        |list| vec![list.name.clone().unwrap_or_default()],
    );
    for &(ai, bi) in &pairing.pairs {
        let la = lists_a[ai];
        let lb = lists_b[bi];
        let name = la.name.clone().unwrap_or_default();
        let entries = diff_entries(la, lb);
        if entries.is_empty() {
            diff.same += 1;
            diff.same_rows.push(SameListRow {
                a: Some(ListSummary::from_list(la)),
                b: Some(ListSummary::from_list(lb)),
                names: vec![name],
            });
        } else {
            diff.entries_differ += 1;
            diff.differ_rows.push(ListDifferRow {
                name,
                a: ListSummary::from_list(la),
                b: ListSummary::from_list(lb),
                entries,
            });
        }
    }
    diff.only_a_rows = pairing
        .only_a
        .iter()
        .map(|&index| ListSummary::from_list(lists_a[index]))
        .collect();
    diff.only_b_rows = pairing
        .only_b
        .iter()
        .map(|&index| ListSummary::from_list(lists_b[index]))
        .collect();
}

fn match_unnamed_exact(
    lists_a: &[&TextList],
    lists_b: &[&TextList],
    used_a: &mut [bool],
    used_b: &mut [bool],
    diff: &mut TextListDiff,
) {
    for (ai, la) in lists_a.iter().enumerate() {
        if let Some((bi, lb)) = lists_b
            .iter()
            .enumerate()
            .find(|(bi, list)| !used_b[*bi] && entries_equal(la, list))
        {
            used_a[ai] = true;
            used_b[bi] = true;
            diff.same += 1;
            diff.same_rows.push(SameListRow {
                a: Some(ListSummary::from_list(la)),
                b: Some(ListSummary::from_list(lb)),
                names: Vec::new(),
            });
        }
    }
}

fn match_unnamed_unnamed(lists_a: &[&TextList], lists_b: &[&TextList], diff: &mut TextListDiff) {
    let mut used_a = vec![false; lists_a.len()];
    let mut used_b = vec![false; lists_b.len()];
    match_unnamed_exact(lists_a, lists_b, &mut used_a, &mut used_b, diff);
    let left = remaining(lists_a, &used_a);
    let right = remaining(lists_b, &used_b);
    let left_lists: Vec<&TextList> = left.iter().map(|(_, list)| *list).collect();
    let right_lists: Vec<&TextList> = right.iter().map(|(_, list)| *list).collect();
    let mut paired_left = vec![false; left.len()];
    let mut paired_right = vec![false; right.len()];
    for (li, ri) in mutual_best(&left_lists, &right_lists) {
        paired_left[li] = true;
        paired_right[ri] = true;
        let la = left[li].1;
        let lb = right[ri].1;
        diff.probably += 1;
        diff.probably_rows.push(ProbablyRow {
            side: "A",
            list: ListSummary::from_list(la),
            name: None,
            other: Some(ListSummary::from_list(lb)),
            entries: diff_entries(la, lb),
        });
    }
    for (index, (_, list)) in left.iter().enumerate() {
        if !paired_left[index] {
            diff.not_paired_a_rows.push(ListSummary::from_list(list));
        }
    }
    for (index, (_, list)) in right.iter().enumerate() {
        if !paired_right[index] {
            diff.not_paired_b_rows.push(ListSummary::from_list(list));
        }
    }
    diff.not_paired = diff.not_paired_a_rows.len() + diff.not_paired_b_rows.len();
}

fn match_mixed_exact(
    named: &[&TextList],
    unnamed: &[&TextList],
    named_is_a: bool,
    used_named: &mut [bool],
    diff: &mut TextListDiff,
) -> Vec<bool> {
    let mut unnamed_exact = vec![false; unnamed.len()];
    for (ui, list) in unnamed.iter().enumerate() {
        let equal_indices: Vec<usize> = named
            .iter()
            .enumerate()
            .filter(|(_, candidate)| entries_equal(list, candidate))
            .map(|(index, _)| index)
            .collect();
        if equal_indices.is_empty() {
            continue;
        }
        let names: Vec<String> = equal_indices
            .iter()
            .filter_map(|&index| named[index].name.clone())
            .collect();
        for &index in &equal_indices {
            if used_named[index] {
                diff.repeated += 1;
            } else {
                used_named[index] = true;
            }
        }
        unnamed_exact[ui] = true;
        diff.same += 1;
        diff.same_rows.push(SameListRow {
            a: if named_is_a {
                None
            } else {
                Some(ListSummary::from_list(list))
            },
            b: if named_is_a {
                Some(ListSummary::from_list(list))
            } else {
                None
            },
            names,
        });
    }
    unnamed_exact
}

fn match_mixed(
    named: &[&TextList],
    unnamed: &[&TextList],
    named_is_a: bool,
    diff: &mut TextListDiff,
) {
    let unnamed_side = if named_is_a { "B" } else { "A" };
    let mut used_named = vec![false; named.len()];
    let unnamed_exact = match_mixed_exact(named, unnamed, named_is_a, &mut used_named, diff);
    let left: Vec<(usize, &TextList)> = unnamed
        .iter()
        .enumerate()
        .filter(|(index, _)| !unnamed_exact[*index])
        .map(|(index, list)| (index, *list))
        .collect();
    let right: Vec<(usize, &TextList)> = named
        .iter()
        .enumerate()
        .filter(|(index, _)| !used_named[*index])
        .map(|(index, list)| (index, *list))
        .collect();
    let left_lists: Vec<&TextList> = left.iter().map(|(_, list)| *list).collect();
    let right_lists: Vec<&TextList> = right.iter().map(|(_, list)| *list).collect();
    let mut paired_left = vec![false; left.len()];
    for (li, ri) in mutual_best(&left_lists, &right_lists) {
        paired_left[li] = true;
        let (named_index, candidate) = right[ri];
        used_named[named_index] = true;
        let list = left[li].1;
        diff.probably += 1;
        let entries = if named_is_a {
            diff_entries(candidate, list)
        } else {
            diff_entries(list, candidate)
        };
        diff.probably_rows.push(ProbablyRow {
            side: unnamed_side,
            list: ListSummary::from_list(list),
            name: candidate.name.clone(),
            other: Some(ListSummary::from_list(candidate)),
            entries,
        });
    }
    for (index, (_, list)) in left.iter().enumerate() {
        if !paired_left[index] {
            diff.not_paired += 1;
            if named_is_a {
                diff.not_paired_b_rows.push(ListSummary::from_list(list));
            } else {
                diff.not_paired_a_rows.push(ListSummary::from_list(list));
            }
        }
    }
    for (index, candidate) in named.iter().enumerate() {
        if used_named[index] {
            continue;
        }
        if named_is_a {
            diff.only_a_rows.push(ListSummary::from_list(candidate));
        } else {
            diff.only_b_rows.push(ListSummary::from_list(candidate));
        }
    }
}

pub(super) fn compare_text_lists(a: &Model, b: &Model) -> TextListDiff {
    let lists_a: Vec<&TextList> = a.text_lists.iter().filter(|l| l.understood).collect();
    let lists_b: Vec<&TextList> = b.text_lists.iter().filter(|l| l.understood).collect();
    let named_a = lists_a.iter().all(|list| list.name.is_some());
    let named_b = lists_b.iter().all(|list| list.name.is_some());
    let mut diff = TextListDiff {
        a_count: a.text_lists.len(),
        b_count: b.text_lists.len(),
        same: 0,
        probably: 0,
        not_paired: 0,
        only_a: 0,
        only_b: 0,
        only_in_project: 0,
        repeated: 0,
        entries_differ: 0,
        not_understood_a: super::not_understood_count(a, "text list"),
        not_understood_b: super::not_understood_count(b, "text list"),
        same_rows: Vec::new(),
        probably_rows: Vec::new(),
        not_paired_a_rows: Vec::new(),
        not_paired_b_rows: Vec::new(),
        only_a_rows: Vec::new(),
        only_b_rows: Vec::new(),
        only_in_project_rows: Vec::new(),
        differ_rows: Vec::new(),
    };
    match (named_a, named_b) {
        (true, true) => match_named_named(&lists_a, &lists_b, &mut diff),
        (false, false) => match_unnamed_unnamed(&lists_a, &lists_b, &mut diff),
        _ => {
            if named_a {
                match_mixed(&lists_a, &lists_b, true, &mut diff);
            } else {
                match_mixed(&lists_b, &lists_a, false, &mut diff);
            }
        }
    }
    if !a.format.is_panel() && b.format.is_panel() {
        diff.only_in_project_rows = std::mem::take(&mut diff.only_a_rows);
    } else if a.format.is_panel() && !b.format.is_panel() {
        diff.only_in_project_rows = std::mem::take(&mut diff.only_b_rows);
    }
    diff.only_a = diff.only_a_rows.len();
    diff.only_b = diff.only_b_rows.len();
    diff.only_in_project = diff.only_in_project_rows.len();
    diff
}
