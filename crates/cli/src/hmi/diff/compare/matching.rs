//! The repeated part of a comparison: pair items on both sides, compare the
//! fields of each pair, and keep what is left over on either side.

use super::common::FieldPair;

pub(crate) struct Pairing {
    pub pairs: Vec<(usize, usize)>,
    pub only_a: Vec<usize>,
    pub only_b: Vec<usize>,
}

/// Pairs the first unused item of `b` that shares one of the keys of an item
/// of `a`, in the order of `a` and then the order of the keys. An item with
/// no keys never pairs.
pub(crate) fn pair_items<A, B>(
    a: &[A],
    b: &[B],
    keys_a: impl Fn(&A) -> Vec<String>,
    keys_b: impl Fn(&B) -> Vec<String>,
) -> Pairing {
    let mut used_a = vec![false; a.len()];
    let mut used_b = vec![false; b.len()];
    let mut pairs = Vec::new();
    for (ai, item_a) in a.iter().enumerate() {
        let keys = keys_a(item_a);
        let mut found = None;
        'keys: for key in &keys {
            for (bi, item_b) in b.iter().enumerate() {
                if !used_b[bi] && keys_b(item_b).contains(key) {
                    found = Some(bi);
                    break 'keys;
                }
            }
        }
        if let Some(bi) = found {
            used_a[ai] = true;
            used_b[bi] = true;
            pairs.push((ai, bi));
        }
    }
    let only_a = a
        .iter()
        .enumerate()
        .filter(|(index, _)| !used_a[*index])
        .map(|(index, _)| index)
        .collect();
    let only_b = b
        .iter()
        .enumerate()
        .filter(|(index, _)| !used_b[*index])
        .map(|(index, _)| index)
        .collect();
    Pairing {
        pairs,
        only_a,
        only_b,
    }
}

pub(crate) struct Match<RA, RB, RD> {
    pub in_both: usize,
    pub only_a: Vec<RA>,
    pub only_b: Vec<RB>,
    pub differs: Vec<RD>,
    pub pairs: Vec<(usize, usize)>,
}

/// Pairs two lists, runs `compare` on each pair and turns the leftovers and
/// differ rows into their rows.
pub(crate) fn match_items<A, B, RA, RB, RD>(
    a: &[A],
    b: &[B],
    keys_a: impl Fn(&A) -> Vec<String>,
    keys_b: impl Fn(&B) -> Vec<String>,
    compare: impl Fn(&A, &B) -> Option<RD>,
    row_a: impl Fn(&A) -> RA,
    row_b: impl Fn(&B) -> RB,
) -> Match<RA, RB, RD> {
    let pairing = pair_items(a, b, keys_a, keys_b);
    let differs = pairing
        .pairs
        .iter()
        .filter_map(|&(ai, bi)| compare(&a[ai], &b[bi]))
        .collect();
    Match {
        in_both: pairing.pairs.len(),
        only_a: pairing.only_a.iter().map(|&ai| row_a(&a[ai])).collect(),
        only_b: pairing.only_b.iter().map(|&bi| row_b(&b[bi])).collect(),
        differs,
        pairs: pairing.pairs,
    }
}

/// Fields of a pair that differ, given `(name, a, b)` triples.
pub(crate) fn differing_fields(
    pairs: impl IntoIterator<Item = (&'static str, String, String)>,
) -> Vec<FieldPair> {
    pairs
        .into_iter()
        .filter(|(_, left, right)| left != right)
        .map(|(name, left, right)| FieldPair {
            name: name.to_owned(),
            a: left,
            b: right,
        })
        .collect()
}

pub(crate) fn optional(value: &Option<String>) -> String {
    value.clone().unwrap_or_else(|| "none".to_owned())
}
