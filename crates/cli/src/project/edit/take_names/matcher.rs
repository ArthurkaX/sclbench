//! Matching the taken, positional DB tree against the backup DB tree by
//! address and type, within paired parents. Up to the first structural
//! difference of the two layouts a match is sure; from there on, and
//! whenever a shift cannot be ruled out, it is unsure.

use super::text::positional_name;
use crate::project::core::declarations::declaration_rows;
use crate::project::core::layout::{self, Field, Shape};
use crate::project::core::subblocks::declaration_text;
use crate::project::names::offline_names::Donors;
use sclbench_mc7::DataType;
use sclbench_s7p::{Block, BlockType};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub var: String,
    pub old: String,
    pub old_path: String,
    pub ty: String,
    pub size: usize,
    pub byte: usize,
    pub bit: u8,
    pub address: String,
    pub comment: Option<String>,
    pub sure: bool,
    pub reason: Option<String>,
    pub left: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Matched {
    pub offers: Vec<Offer>,
    pub sure: usize,
    pub unsure: usize,
    pub left: usize,
    pub first_difference: Option<String>,
}

pub fn backup_block(donors: &Donors, number: u32) -> Option<&Block> {
    donors
        .blocks
        .iter()
        .find(|b| b.kind == BlockType::Db && b.number == number)
}

pub fn backup_text(donor: &Block) -> Option<String> {
    declaration_text(donor)
}

pub fn backup_comments(donor: &Block, udts: &BTreeMap<u16, String>) -> BTreeMap<String, String> {
    let Some(text) = declaration_text(donor) else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    let mut open: Vec<String> = Vec::new();
    for row in declaration_rows(&text) {
        let path = match row.kind {
            crate::project::core::declarations::RowKind::Section => {
                open.clear();
                continue;
            }
            crate::project::core::declarations::RowKind::Structure => {
                open.truncate(row.depth.saturating_sub(1));
                let p = join(&open, &row.name);
                open.push(row.name.clone());
                p
            }
            crate::project::core::declarations::RowKind::Leaf => {
                open.truncate(row.depth.saturating_sub(1));
                join(&open, &row.name)
            }
        };
        if let Some(c) = crate::project::core::naming::one_line(&row.comment) {
            out.insert(path.clone(), c);
        }
        if let Some(number) = udt_number(&row.ty)
            && let Some(udt) = udts.get(&number)
        {
            let udt_comments = comments_of_text(udt);
            for (member, c) in udt_comments {
                out.entry(format!("{path}.{member}")).or_insert(c);
            }
        }
    }
    out
}

fn comments_of_text(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut open: Vec<String> = Vec::new();
    for row in declaration_rows(text) {
        match row.kind {
            crate::project::core::declarations::RowKind::Section => open.clear(),
            crate::project::core::declarations::RowKind::Structure => {
                open.truncate(row.depth.saturating_sub(1));
                open.push(row.name.clone());
            }
            crate::project::core::declarations::RowKind::Leaf => {
                open.truncate(row.depth.saturating_sub(1));
                let path = join(&open, &row.name);
                if let Some(c) = crate::project::core::naming::one_line(&row.comment) {
                    out.insert(path, c);
                }
            }
        }
    }
    out
}

fn join(open: &[String], name: &str) -> String {
    match open.is_empty() {
        true => name.to_owned(),
        false => format!("{}.{name}", open.join(".")),
    }
}

fn udt_number(ty: &str) -> Option<u16> {
    let words: Vec<&str> = ty.split_whitespace().collect();
    words.windows(2).find_map(|pair| {
        if pair[0].eq_ignore_ascii_case("UDT") {
            pair[1]
                .trim_matches(|c: char| !c.is_ascii_digit())
                .parse::<u16>()
                .ok()
        } else {
            None
        }
    })
}

pub fn old_fields(
    donor: &Block,
    donors: &Donors,
    comments: &BTreeMap<String, String>,
) -> Result<Vec<Field>, String> {
    let text = declaration_text(donor).ok_or("the backup block has no declaration text")?;
    let parsed = layout::parse_declarations_text(&text)
        .map_err(|e| format!("the backup declaration text: {e}"))?;
    if !parsed.errors.is_empty() {
        return Err(format!(
            "the backup declaration text: {}",
            parsed.errors.join("; ")
        ));
    }
    let mut fields = layout::fields(&parsed, &donors.udts)?;
    fn apply_comments(fields: &mut [Field], comments: &BTreeMap<String, String>) {
        for f in fields {
            if let Some(c) = comments.get(&f.path) {
                f.comment = Some(c.clone());
            }
            apply_comments(&mut f.children, comments);
        }
    }
    apply_comments(&mut fields, comments);
    // UDT-expanded members are old names too: unlock them for matching.
    fn unlock(fields: &mut [Field]) {
        for f in fields {
            f.locked = false;
            unlock(&mut f.children);
        }
    }
    unlock(&mut fields);
    Ok(fields)
}

fn container_key(f: &Field) -> Option<String> {
    match &f.shape {
        Shape::Struct => Some("STRUCT".into()),
        Shape::Array { bounds, element } if element.is_named_container() => {
            let dims = bounds
                .iter()
                .map(|(a, b)| format!("{a}:{b}"))
                .collect::<Vec<_>>()
                .join(",");
            Some(format!(
                "ARRAY[{dims}]OF{}",
                container_key_of_element(element)
            ))
        }
        _ => None,
    }
}

fn type_key(f: &Field) -> String {
    match container_key(f) {
        Some(k) => format!("C:{k}"),
        None => format!("L:{:?}:{}:{}", f.ty, f.size, shape_text(&f.shape)),
    }
}

fn shape_text(shape: &Shape) -> String {
    match shape {
        Shape::Scalar(ty) => ty.declaration_name().to_owned(),
        Shape::String(cap) => format!("STRING [{cap}]"),
        Shape::Struct => "STRUCT".into(),
        Shape::Array { bounds, element } => {
            let dims = bounds
                .iter()
                .map(|(a, b)| format!("{a}..{b}"))
                .collect::<Vec<_>>()
                .join(", ");
            format!("ARRAY [{dims}] OF {}", shape_text(element))
        }
    }
}

fn container_key_of_element(shape: &Shape) -> String {
    match shape {
        Shape::Struct => "STRUCT".into(),
        Shape::Array { element, .. } if element.is_named_container() => {
            format!("ARRAY[{}]", container_key_of_element(element))
        }
        _ => "OTHER".into(),
    }
}

fn same_match(old: &Field, new: &Field) -> bool {
    if old.byte != new.byte {
        return false;
    }
    match (container_key(old), container_key(new)) {
        (Some(a), Some(b)) => return a == b,
        (Some(_), None) | (None, Some(_)) => return false,
        (None, None) => {}
    }
    old.bit == new.bit && old.size == new.size && old.ty == new.ty && old.shape == new.shape
}

fn field_label(f: &Field) -> String {
    format!("{} @ byte {} ({})", f.path, f.byte, f.ty_text)
}

#[derive(Default)]
struct WalkState {
    diverged: bool,
    reason: String,
    first_difference: Option<String>,
    matches: BTreeMap<String, (String, bool, Option<String>)>,
}

fn mark_diverged(state: &mut WalkState, reason: String) {
    if !state.diverged {
        state.diverged = true;
        state.reason = reason.clone();
        if state.first_difference.is_none() {
            state.first_difference = Some(reason);
        }
    }
}

fn padding_type(f: &Field) -> bool {
    match &f.shape {
        Shape::Scalar(DataType::Bool | DataType::Byte | DataType::Char) => true,
        Shape::Array { element, .. } => padding_shape(element),
        _ => false,
    }
}

fn padding_shape(shape: &Shape) -> bool {
    match shape {
        Shape::Scalar(DataType::Bool | DataType::Byte | DataType::Char) => true,
        Shape::Array { element, .. } => padding_shape(element),
        _ => false,
    }
}

fn end_byte(f: &Field) -> usize {
    match &f.shape {
        Shape::Scalar(DataType::Bool) => f.byte + 1,
        _ => f.byte + f.size,
    }
}

fn extent(fields: &[Field]) -> usize {
    let max = fields.iter().map(end_byte).max().unwrap_or(0);
    max.div_ceil(2) * 2
}

/// A mismatch where the parent keeps its total size and a member after the
/// differing window sits at its old address again: a member (or several) was
/// replaced in place and nothing shifted. The window must not hold the
/// displaced member's type on the other side: one inserted early and one of
/// the same size dropped later look like that.
fn replacement_in_place(old: &[Field], new: &[Field], mismatch: usize) -> bool {
    if padding_type(&old[mismatch]) || padding_type(&new[mismatch]) {
        return false;
    }
    if extent(old) != extent(new) {
        return false;
    }
    let (old_rest, new_rest) = (&old[mismatch + 1..], &new[mismatch + 1..]);
    let resync = old_rest.iter().enumerate().find_map(|(i, o)| {
        let k = new_rest.iter().position(|n| same_match(o, n))?;
        Some((i, k))
    });
    let Some((i, k)) = resync else {
        return false;
    };
    let holds = |window: &[Field], f: &Field| {
        let key = type_key(f);
        window.iter().any(|w| type_key(w) == key)
    };
    !holds(&new_rest[..k], &old[mismatch]) && !holds(&old_rest[..i], &new[mismatch])
}

/// For a shift by `k` that makes the shorter layout's types equal the
/// longer one's up to and including `limit_index`, the earliest member from
/// which the shift fits; it may have moved.
fn group_shift_limit(
    old: &[Field],
    new: &[Field],
    limit_index: usize,
    insertion: bool,
    k: usize,
) -> Option<usize> {
    let shorter = old.len().min(new.len());
    let longer = old.len().max(new.len());
    if shorter == 0 || k >= longer {
        return None;
    }
    let max_m = limit_index.min(shorter - 1).min(longer - 1 - k);
    let mut j = max_m + 1;
    while j > 0 {
        let m = j - 1;
        let same = if insertion {
            type_key(&old[m]) == type_key(&new[m + k])
        } else {
            type_key(&new[m]) == type_key(&old[m + k])
        };
        if !same {
            break;
        }
        j -= 1;
    }
    (j <= max_m).then_some(j)
}

/// Members earlier in the prefix that share the inserted or removed type
/// may be the ones that moved, and a repeated type pattern can make a shift
/// by the length difference fit too.
fn shifted_sure_limit(old: &[Field], new: &[Field], mismatch: usize) -> usize {
    let mut limit = mismatch;
    let insertion = new.len() > old.len();
    let removal = old.len() > new.len();
    let (was, now) = (type_key(&old[mismatch]), type_key(&new[mismatch]));
    let next_is =
        |fields: &[Field], key: &str| fields.get(mismatch + 1).is_some_and(|f| type_key(f) == key);
    // With equal counts an insert and a removal can still stand in one
    // parent: the member displaced by one is then the next on the other side.
    let mut moved = Vec::new();
    if insertion || (!removal && next_is(new, &was)) {
        moved.push(&now);
    }
    if removal || (!insertion && next_is(old, &now)) {
        moved.push(&was);
    }
    for kind in moved {
        let run = old[..mismatch]
            .iter()
            .rev()
            .take_while(|f| type_key(f) == *kind)
            .count();
        limit = limit.min(mismatch - run);
    }
    let d = old.len().abs_diff(new.len());
    for k in 1..=d {
        if let Some(j) = group_shift_limit(old, new, mismatch, insertion, k) {
            limit = limit.min(j);
        }
    }
    limit
}

fn match_parent(old: &[Field], new: &[Field], parent_path: &str, state: &mut WalkState) {
    let min = old.len().min(new.len());
    let mut first_mismatch = None;
    for i in 0..min {
        if !same_match(&old[i], &new[i]) {
            first_mismatch = Some(i);
            break;
        }
    }
    let equal_len = old.len() == new.len();
    let prefix_pairs = first_mismatch.unwrap_or(min);
    let mut sure_limit = prefix_pairs;
    let replacement = first_mismatch.is_some_and(|i| replacement_in_place(old, new, i));
    if let Some(i) = first_mismatch {
        if !replacement {
            sure_limit = sure_limit.min(shifted_sure_limit(old, new, i));
        }
        // Without a mismatch at the end, the prefix-extension rule below
        // still covers an extra member of the same type.
    } else if !equal_len {
        // With one layout a prefix of the other, a member of a type that
        // also ends the longer layout could have been inserted or removed
        // anywhere in that trailing run of the same type: nothing proves
        // those matches did not move. A member of a new type can only sit
        // at the end, so the whole common prefix stays sure.
        let longer: &[Field] = if new.len() > old.len() { new } else { old };
        let extra = &longer[min];
        let extra_key = type_key(extra);
        let mut p = min;
        while p > 0 && type_key(&longer[p - 1]) == extra_key {
            p -= 1;
        }
        if p < min {
            sure_limit = p.min(prefix_pairs);
        }
        let d = old.len().abs_diff(new.len());
        let insertion = new.len() > old.len();
        for k in 1..=d {
            if let Some(j) = group_shift_limit(old, new, min, insertion, k) {
                sure_limit = sure_limit.min(j);
            }
        }
    }
    let where_ = if parent_path.is_empty() {
        "the DB".to_owned()
    } else {
        parent_path.to_owned()
    };
    let structural_reason = if let Some(i) = first_mismatch {
        let what = match (old.get(i), new.get(i)) {
            (Some(o), Some(n)) => format!("{} against {}", field_label(o), field_label(n)),
            _ => "member count".into(),
        };
        Some(format!("{where_}: at member {}: {what}", i + 1))
    } else if !equal_len {
        let (o, n) = (old.len(), new.len());
        Some(format!(
            "{where_}: backup has {o} members, the taken layout {n}"
        ))
    } else {
        None
    };
    let mut used_old = vec![false; old.len()];
    for i in 0..prefix_pairs {
        let is_sure = !state.diverged && i < sure_limit;
        if !is_sure && !state.diverged {
            let reason = structural_reason.clone().unwrap_or_else(|| {
                format!(
                    "a member may have been inserted or removed in {where_}: this match could have moved"
                )
            });
            mark_diverged(state, reason);
        }
        used_old[i] = true;
        register_pair(&old[i], &new[i], is_sure, state);
        if old[i].is_container() && new[i].is_container() {
            match_parent(&old[i].children, &new[i].children, &new[i].path, state);
        }
    }
    if !state.diverged
        && let Some(reason) = structural_reason
    {
        mark_diverged(state, reason);
    }
    // match remaining new members by address and type within this parent
    for (i, n) in new.iter().enumerate() {
        if i < prefix_pairs {
            continue;
        }
        let found = old
            .iter()
            .enumerate()
            .find(|(j, o)| !used_old[*j] && same_match(o, n));
        if let Some((j, o)) = found {
            used_old[j] = true;
            register_pair(o, n, false, state);
            if o.is_container() && n.is_container() {
                match_parent(&o.children, &n.children, &n.path, state);
            }
        }
    }
}
fn register_pair(old: &Field, new: &Field, sure: bool, state: &mut WalkState) {
    if state.matches.contains_key(&new.path) {
        return;
    }
    let reason = if sure {
        None
    } else {
        Some(if state.reason.is_empty() {
            "structure differs from the backup before this member".into()
        } else {
            state.reason.clone()
        })
    };
    state
        .matches
        .insert(new.path.clone(), (old.path.clone(), sure, reason));
}

fn all_fields<'a>(fields: &'a [Field], out: &mut Vec<&'a Field>) {
    for f in fields {
        f.walk(out);
    }
}

pub fn match_trees(old: &[Field], new: &[Field], comments: &BTreeMap<String, String>) -> Matched {
    let mut state = WalkState::default();
    match_parent(old, new, "", &mut state);
    let mut flat = Vec::new();
    all_fields(new, &mut flat);
    let mut offers = Vec::new();
    let mut left = 0usize;
    for f in &flat {
        let matched = state.matches.get(&f.path);
        let old_leaf = matched
            .and_then(|(p, _, _)| p.rsplit('.').next())
            .map(str::to_owned);
        let still_positional = positional_name(&f.name);
        let same_old_name = old_leaf
            .as_deref()
            .is_some_and(|o| o.eq_ignore_ascii_case(&f.name));
        if still_positional && !same_old_name {
            left += 1;
        }
        let Some((old_path, sure, reason)) = matched else {
            continue;
        };
        if f.locked || same_old_name {
            continue;
        }
        let old_name = old_path.rsplit('.').next().unwrap_or(old_path).to_owned();
        let comment = comments
            .get(old_path)
            .cloned()
            .filter(|c| !c.trim().is_empty());
        offers.push(Offer {
            var: f.path.clone(),
            old: old_name,
            old_path: old_path.clone(),
            ty: f.ty_text.clone(),
            size: f.size,
            byte: f.byte,
            bit: f.bit,
            address: f.address(),
            comment,
            sure: *sure,
            reason: reason.clone(),
            left: still_positional && !same_old_name,
        });
    }
    let sure = offers.iter().filter(|o| o.sure).count();
    let unsure = offers.len().saturating_sub(sure);
    Matched {
        offers,
        sure,
        unsure,
        left,
        first_difference: state.first_difference,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::core::layout::{fields, parse_declarations_text};

    fn db(body: &str) -> String {
        format!(
            "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n{body}END_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n"
        )
    }

    fn fields_of(body: &str) -> Vec<Field> {
        let text = db(body);
        let parsed = parse_declarations_text(&text).unwrap();
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        fields(&parsed, &BTreeMap::new()).unwrap()
    }

    fn offers(old: &str, new: &str) -> Matched {
        let old = fields_of(old);
        let new = fields_of(new);
        let comments = BTreeMap::new();
        match_trees(&old, &new, &comments)
    }

    fn names(m: &Matched) -> Vec<(&str, &str, bool)> {
        m.offers
            .iter()
            .map(|o| (o.var.as_str(), o.old.as_str(), o.sure))
            .collect()
    }

    #[test]
    fn an_int_inserted_after_a_leaves_the_wrong_matches_unsure() {
        let m = offers(
            "a : INT ;\nb : INT ;\nc : INT ;\n",
            "STAT0 : INT ;\nSTAT1 : INT ;\nSTAT2 : INT ;\nSTAT3 : INT ;\n",
        );
        assert_eq!(
            names(&m),
            vec![
                ("STAT0", "a", false),
                ("STAT1", "b", false),
                ("STAT2", "c", false)
            ]
        );
        assert_eq!((m.sure, m.unsure), (0, 3));
        for o in &m.offers {
            assert!(o.reason.is_some(), "{o:?}");
        }
        assert!(
            m.first_difference
                .as_deref()
                .is_some_and(|r| r.contains("backup has 3 members, the taken layout 4")),
            "{:?}",
            m.first_difference
        );
    }

    #[test]
    fn an_insert_of_another_type_at_the_end_keeps_the_prefix_sure() {
        let m = offers(
            "a : INT ;\nb : INT ;\n",
            "STAT0 : INT ;\nSTAT1 : INT ;\nSTAT2 : DINT ;\n",
        );
        assert_eq!(names(&m), vec![("STAT0", "a", true), ("STAT1", "b", true)]);
        assert_eq!((m.sure, m.unsure), (2, 0));
    }

    #[test]
    fn an_insert_inside_a_nested_struct_keeps_the_struct_and_prefix_sure() {
        let m = offers(
            "s : STRUCT\n a : INT ;\n b : INT ;\nEND_STRUCT ;\nz : INT ;\n",
            "STAT0 : STRUCT\n STAT1 : INT ;\n STAT2 : DINT ;\n STAT3 : INT ;\nEND_STRUCT ;\nSTAT4 : INT ;\n",
        );
        let by = |var: &str| m.offers.iter().find(|o| o.var == var);
        let s = by("STAT0").expect("the parent struct is offered");
        assert!(s.sure, "{s:?}");
        assert_eq!((s.old.as_str(), s.old_path.as_str()), ("s", "s"));
        let a = by("STAT0.STAT1").expect("a is offered");
        assert!(a.sure, "{a:?}");
        assert_eq!(a.old, "a");
        // The inserted DINT and the old b after it cannot be matched.
        assert!(by("STAT0.STAT2").is_none());
        assert!(by("STAT0.STAT3").is_none());
        assert!(m.first_difference.is_some());
    }

    #[test]
    fn an_insert_of_the_same_type_inside_a_nested_struct_is_unsure() {
        let m = offers(
            "s : STRUCT\n a : INT ;\n b : INT ;\n c : INT ;\nEND_STRUCT ;\n",
            "STAT0 : STRUCT\n STAT1 : INT ;\n STAT2 : INT ;\n STAT3 : INT ;\n STAT4 : INT ;\nEND_STRUCT ;\n",
        );
        let by = |var: &str| m.offers.iter().find(|o| o.var == var);
        let s = by("STAT0").expect("the parent struct is offered");
        assert!(s.sure, "{s:?}");
        assert_eq!(s.old, "s");
        for (var, old) in [
            ("STAT0.STAT1", "a"),
            ("STAT0.STAT2", "b"),
            ("STAT0.STAT3", "c"),
        ] {
            let o = by(var).unwrap_or_else(|| panic!("{var} offered: {:?}", m.offers));
            assert_eq!(o.old, old);
            assert!(!o.sure, "{o:?}");
        }
        assert!(by("STAT0.STAT4").is_none());
    }

    #[test]
    fn a_removed_member_makes_the_rest_unsure() {
        let m = offers(
            "a : INT ;\nb : INT ;\nc : INT ;\n",
            "STAT0 : INT ;\nSTAT1 : INT ;\n",
        );
        assert_eq!(
            names(&m),
            vec![("STAT0", "a", false), ("STAT1", "b", false)]
        );
        assert_eq!((m.sure, m.unsure), (0, 2));
        assert!(
            m.first_difference
                .as_deref()
                .is_some_and(|r| r.contains("backup has 3 members, the taken layout 2")),
            "{:?}",
            m.first_difference
        );
    }

    #[test]
    fn a_struct_at_the_same_address_as_its_first_member_pairs_by_tree() {
        let m = offers(
            "Outer : STRUCT\n Header : STRUCT\n  Empty : BOOL ;\n END_STRUCT ;\nEND_STRUCT ;\n",
            "STAT0 : STRUCT\n STAT1 : STRUCT\n  STAT2 : BOOL ;\n END_STRUCT ;\nEND_STRUCT ;\n",
        );
        assert_eq!(
            names(&m),
            vec![
                ("STAT0", "Outer", true),
                ("STAT0.STAT1", "Header", true),
                ("STAT0.STAT1.STAT2", "Empty", true)
            ]
        );
        let first = m.offers.iter().find(|o| o.var == "STAT0").unwrap();
        assert_eq!((first.byte, first.bit), (0, 0));
        let second = m.offers.iter().find(|o| o.var == "STAT0.STAT1").unwrap();
        assert_eq!((second.byte, second.bit), (0, 0));
    }

    #[test]
    fn a_struct_whose_members_differ_later_is_still_offered() {
        let m = offers(
            "s : STRUCT\n a : INT ;\n b : INT ;\nEND_STRUCT ;\n",
            "STAT0 : STRUCT\n STAT1 : INT ;\n STAT2 : DINT ;\nEND_STRUCT ;\n",
        );
        let s = m.offers.iter().find(|o| o.var == "STAT0").unwrap();
        assert!(s.sure);
        assert_eq!(s.old, "s");
        assert_eq!(s.ty, "STRUCT");
        let a = m.offers.iter().find(|o| o.var == "STAT0.STAT1").unwrap();
        assert!(a.sure);
        assert_eq!(a.old, "a");
        assert!(
            m.first_difference
                .as_deref()
                .is_some_and(|r| r.contains("STAT0: at member 2")),
            "{:?}",
            m.first_difference
        );
    }

    #[test]
    fn left_counts_only_positional_names_that_differ_from_the_old_name() {
        let m = offers(
            "STAT5 : INT ;\nb : INT ;\n",
            "STAT5 : INT ;\nSTAT6 : INT ;\n",
        );
        assert_eq!(m.left, 1);
        assert!(m.offers.iter().all(|o| o.var != "STAT5"));
        let o = m.offers.iter().find(|o| o.var == "STAT6").unwrap();
        assert_eq!((o.old.as_str(), o.left), ("b", true));
    }

    #[test]
    fn an_int_inserted_before_a_real_makes_the_int_run_unsure() {
        let m = offers(
            "a : INT ;\nb : INT ;\nr : REAL ;\n",
            "STAT0 : INT ;\nSTAT1 : INT ;\nSTAT2 : INT ;\nSTAT3 : REAL ;\n",
        );
        assert_eq!(
            names(&m),
            vec![("STAT0", "a", false), ("STAT1", "b", false)]
        );
        assert_eq!((m.sure, m.unsure), (0, 2));
    }

    #[test]
    fn a_removed_int_before_a_real_makes_the_int_run_unsure() {
        let m = offers(
            "a : INT ;\nb : INT ;\nc : INT ;\nr : REAL ;\n",
            "STAT0 : INT ;\nSTAT1 : INT ;\nSTAT2 : REAL ;\n",
        );
        assert_eq!(
            names(&m),
            vec![("STAT0", "a", false), ("STAT1", "b", false)]
        );
        assert_eq!((m.sure, m.unsure), (0, 2));
    }

    #[test]
    fn a_bool_inserted_in_a_byte_with_room_is_swallowed_not_sure() {
        let m = offers(
            "a : BOOL ;\nb : BOOL ;\nc : BOOL ;\nx : INT ;\n",
            "STAT0 : BOOL ;\nSTAT1 : BOOL ;\nSTAT2 : BOOL ;\nSTAT3 : BOOL ;\nSTAT4 : INT ;\n",
        );
        for var in ["STAT0", "STAT1", "STAT2"] {
            let o = m.offers.iter().find(|o| o.var == var).expect(var);
            assert!(!o.sure, "{o:?}");
        }
        assert_eq!(m.sure, 0);
    }

    #[test]
    fn a_byte_swallowed_by_padding_is_not_a_replacement_in_place() {
        let m = offers(
            "a : BYTE ;\nc : INT ;\n",
            "STAT0 : BYTE ;\nSTAT1 : BYTE ;\nSTAT2 : INT ;\n",
        );
        assert_eq!(m.sure, 0, "{:?}", m.offers);
        let a = m.offers.iter().find(|o| o.var == "STAT0").unwrap();
        assert!(!a.sure);
        assert_eq!(a.old, "a");
    }

    #[test]
    fn an_inserted_pair_in_a_repeated_pattern_makes_every_member_unsure() {
        let m = offers(
            "a : INT ;\nb : REAL ;\nc : INT ;\nd : REAL ;\n",
            "STAT0 : INT ;\nSTAT1 : REAL ;\nSTAT2 : INT ;\nSTAT3 : REAL ;\nSTAT4 : INT ;\nSTAT5 : REAL ;\n",
        );
        assert_eq!(m.offers.len(), 4, "{:?}", m.offers);
        assert_eq!(m.sure, 0, "{:?}", m.offers);
        for o in &m.offers {
            assert!(!o.sure, "{o:?}");
        }
    }

    #[test]
    fn an_insert_and_a_removal_of_one_size_are_not_a_replacement_in_place() {
        let m = offers(
            "a : INT ;\nb : INT ;\nr : REAL ;\nc : INT ;\n",
            "STAT0 : INT ;\nSTAT1 : INT ;\nSTAT2 : INT ;\nSTAT3 : REAL ;\n",
        );
        assert_eq!(
            names(&m),
            vec![("STAT0", "a", false), ("STAT1", "b", false)]
        );
    }

    #[test]
    fn an_insert_and_a_removal_with_equal_counts_leave_the_run_unsure() {
        let m = offers(
            "a : INT ;\nb : INT ;\nr : REAL ;\nc : DINT ;\n",
            "STAT0 : INT ;\nSTAT1 : INT ;\nSTAT2 : INT ;\nSTAT3 : REAL ;\n",
        );
        assert_eq!(m.sure, 0, "{:?}", m.offers);
    }

    #[test]
    fn a_shift_that_ends_at_an_old_address_is_not_a_replacement_in_place() {
        let m = offers(
            "a : INT ;\nb : INT ;\nr : REAL ;\nc : INT ;\nd : INT ;\ne : INT ;\n",
            "STAT0 : INT ;\nSTAT1 : INT ;\nSTAT2 : INT ;\nSTAT3 : REAL ;\nSTAT4 : INT ;\nSTAT5 : INT ;\n",
        );
        assert_eq!(m.sure, 0, "{:?}", m.offers);
    }

    #[test]
    fn a_replacement_in_place_keeps_the_prefix_sure_when_the_last_member_differs_too() {
        let m = offers(
            "a : INT ;\nblock : STRUCT\n x : DINT ;\nEND_STRUCT ;\nb : DINT ;\nlast : REAL ;\n",
            "STAT0 : INT ;\nSTAT1 : INT ;\nSTAT2 : INT ;\nSTAT3 : DINT ;\nSTAT4 : DINT ;\n",
        );
        assert_eq!(names(&m), vec![("STAT0", "a", true), ("STAT3", "b", false)]);
    }

    #[test]
    fn a_replacement_in_place_of_the_same_total_size_keeps_the_prefix_sure() {
        let m = offers(
            "a : INT ;\nblock : STRUCT\n x : INT ;\n y : INT ;\n z : DINT ;\n w : DINT ;\nEND_STRUCT ;\ntail : INT ;\n",
            "STAT0 : INT ;\nSTAT1 : INT ;\nSTAT2 : INT ;\nSTAT3 : DINT ;\nSTAT4 : DINT ;\nSTAT5 : INT ;\n",
        );
        let a = m
            .offers
            .iter()
            .find(|o| o.var == "STAT0")
            .expect("a offered");
        assert!(a.sure, "{a:?}");
        assert_eq!((m.sure, m.unsure), (1, 1), "{:?}", m.offers);
        let tail = m.offers.iter().find(|o| o.var == "STAT5").expect("tail");
        assert_eq!(tail.old, "tail");
        assert!(!tail.sure);
    }
}
