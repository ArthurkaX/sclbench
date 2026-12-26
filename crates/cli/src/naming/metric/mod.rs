//! The metric of names of `tools/name_metric.py` for a front end: the same
//! project named by several variants (one `.sclb` each), paired item by
//! item, and the judges' verdicts on those pairs. The rules are the
//! script's, so the counts here are the ones its `tally` prints:
//!
//! - an item is a symbol (by its address, `M 10.3`, `DB 120`) or a variable
//!   of an FC, FB or global DB by its positional path (`FB30.STAT3.IN1`);
//! - a variant's name for an item is the newest proposal waiting in its
//!   store (its last segment); the truth's is the name it shows;
//! - a truth without a name of its own (a positional name, the address or a
//!   name made of it) is `none` and not counted;
//! - a proposal equal to the truth letter for letter, case aside, is `same`
//!   without a judge; another takes the verdict file's `(kind, item, truth,
//!   proposed)` verdict, or stays unjudged.
//!
//! [`ab`] is the blind A/B sheet of the same script: its key, the votes and
//! their tally.

pub mod ab;
mod store;
mod tsv;

pub use store::{given_name, read_store};

use regex::Regex;
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

static BLOCK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(FC|FB|DB|OB|UDT|SFC|SFB) ?\d+$").expect("a fixed pattern compiles")
});
static IO_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(I|Q|E|A|PIW|PQW|PEW|PAW|IW|QW|ID|QD|IB|QB|PIB|PQB|PID|PQD) ?\d+")
        .expect("a fixed pattern compiles")
});
/// A name made of the address (`AreaM200_0` for `M 200.0`): the author's
/// placeholder, no more a name than the address itself.
static PLACEHOLDER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z]{0,6}[MTCIQ]\d+(_\d+)?$").expect("a fixed pattern compiles")
});
/// The name a declaration has when no text names it (mc7's positional name).
static POSITIONAL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(IN|OUT|IO|STAT|TEMP)\d+$").expect("a fixed pattern compiles"));

/// What an item is, as the verdict files' `kind` column says.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Kind {
    /// A variable of a block or a member of a global DB.
    Var,
    /// The symbol of an FC, FB, DB, OB or UDT.
    Block,
    /// The symbol of a memory bit, timer, counter and the like.
    Symbol,
    /// The symbol of an input or output.
    Io,
}

impl Kind {
    pub fn code(self) -> &'static str {
        match self {
            Kind::Var => "var",
            Kind::Block => "block",
            Kind::Symbol => "symbol",
            Kind::Io => "io",
        }
    }

    pub fn parse(code: &str) -> Option<Self> {
        [Kind::Var, Kind::Block, Kind::Symbol, Kind::Io]
            .into_iter()
            .find(|k| k.code() == code)
    }

    /// The kind of a symbol of address `address` (`FB 10`, `I 1.0`, `M 5.0`).
    pub fn of_address(address: &str) -> Self {
        if BLOCK_RE.is_match(address) {
            Kind::Block
        } else if IO_RE.is_match(address) {
            Kind::Io
        } else {
            Kind::Symbol
        }
    }
}

/// One item of the project, the same in every store of it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ItemKey {
    pub kind: Kind,
    /// `FB30.STAT3` for a variable, the address (`M 10.3`, `DB 120`) for a
    /// symbol.
    pub item: String,
}

impl ItemKey {
    pub fn new(kind: Kind, item: impl Into<String>) -> Self {
        ItemKey {
            kind,
            item: item.into(),
        }
    }

    /// The block a variable is of (`FB30`); none for a symbol.
    pub fn block(&self) -> Option<&str> {
        match self.kind {
            Kind::Var => self.item.split_once('.').map(|(block, _)| block),
            _ => None,
        }
    }
}

/// What one store says about one item.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub ty: String,
    /// The name the store shows (a member's last segment): the truth's name.
    pub shown: String,
    /// The newest proposal waiting (its last segment), else the name the
    /// layer accepted, empty for none: a variant's name.
    pub proposed: String,
    /// The comment given with that proposal.
    pub comment: String,
}

/// The items of one store, in the order the store lists them.
#[derive(Clone, Debug, Default)]
pub struct StoreNames {
    order: Vec<ItemKey>,
    entries: HashMap<ItemKey, Entry>,
}

impl StoreNames {
    /// Adds `entry` for `key`; a key already there keeps its first entry
    /// (a second program's item of the same name).
    pub fn insert(&mut self, key: ItemKey, entry: Entry) {
        if !self.entries.contains_key(&key) {
            self.order.push(key.clone());
            self.entries.insert(key, entry);
        }
    }

    pub fn get(&self, key: &ItemKey) -> Option<&Entry> {
        self.entries.get(key)
    }

    pub fn keys(&self) -> &[ItemKey] {
        &self.order
    }

    /// The items with their entries, in the order inserted.
    pub fn iter(&self) -> impl Iterator<Item = (&ItemKey, &Entry)> {
        self.order
            .iter()
            .filter_map(|key| Some((key, self.entries.get(key)?)))
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }
}

/// Whether the truth `shown` for `key` is no name of the author's own:
/// nothing, a positional name, the address or a name made of it.
pub fn has_no_name(key: &ItemKey, shown: &str) -> bool {
    if shown.is_empty() {
        return true;
    }
    if key.kind == Kind::Var {
        let leaf = shown.rsplit('.').next().unwrap_or(shown);
        return POSITIONAL_RE.is_match(leaf);
    }
    let compact = |s: &str| s.replace(' ', "");
    compact(shown) == compact(&key.item) || PLACEHOLDER_RE.is_match(shown)
}

/// A judges' verdict on a proposal against the truth.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    Same,
    Close,
    Wrong,
}

/// What a variant's name for an item is worth against the truth.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// The truth has no name of its own: not counted.
    NoTruth,
    /// The variant proposed nothing.
    Unnamed,
    Judged(Verdict),
    /// A proposal no verdict file judges.
    Unjudged,
}

impl Outcome {
    /// The badge text.
    pub fn code(self) -> &'static str {
        match self {
            Outcome::NoTruth => "none",
            Outcome::Unnamed => "unnamed",
            Outcome::Judged(Verdict::Same) => "same",
            Outcome::Judged(Verdict::Close) => "close",
            Outcome::Judged(Verdict::Wrong) => "wrong",
            Outcome::Unjudged => "unjudged",
        }
    }
}

/// The verdicts of the judges' files, by `(kind, item, truth, proposed)`.
#[derive(Clone, Debug, Default)]
pub struct Verdicts {
    pairs: HashMap<(ItemKey, String, String), Verdict>,
    /// The `(kind, item, truth)` judged `none`: the truth has no name of its
    /// own whatever a variant proposed.
    none: HashSet<(ItemKey, String)>,
}

impl Verdicts {
    /// Takes the verdicts of one file's `text` (`kind item truth proposed
    /// majority`, or `verdict` for `majority`); the lines it skips, each
    /// with why.
    pub fn add_tsv(&mut self, text: &str) -> Vec<String> {
        let mut skipped = Vec::new();
        for (line, record) in tsv::records(text).iter().enumerate() {
            let field = |name: &str| record.get(name).map_or("", String::as_str);
            let verdict = match field("majority") {
                "" => field("verdict"),
                given => given,
            }
            .trim()
            .to_lowercase();
            let Some(kind) = Kind::parse(field("kind")) else {
                skipped.push(format!("line {}: kind {:?}", line + 2, field("kind")));
                continue;
            };
            let key = ItemKey::new(kind, field("item"));
            let (truth, proposed) = (field("truth").to_owned(), field("proposed").to_owned());
            match verdict.as_str() {
                "same" => self.pairs.insert((key, truth, proposed), Verdict::Same),
                "close" => self.pairs.insert((key, truth, proposed), Verdict::Close),
                "wrong" => self.pairs.insert((key, truth, proposed), Verdict::Wrong),
                "none" => {
                    self.none.insert((key, truth));
                    None
                }
                "" => None,
                other => {
                    skipped.push(format!("line {}: verdict {other:?}", line + 2));
                    None
                }
            };
        }
        skipped
    }

    pub fn len(&self) -> usize {
        self.pairs.len() + self.none.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn verdict(&self, key: &ItemKey, truth: &str, proposed: &str) -> Option<Verdict> {
        self.pairs
            .get(&(key.clone(), truth.to_owned(), proposed.to_owned()))
            .copied()
    }

    fn says_none(&self, key: &ItemKey, truth: &str) -> bool {
        self.none.contains(&(key.clone(), truth.to_owned()))
    }

    /// Whether the truth `shown` for `key` is not counted: no name of its
    /// own, or the judges said so.
    pub fn no_truth(&self, key: &ItemKey, shown: &str) -> bool {
        has_no_name(key, shown) || self.says_none(key, shown)
    }

    /// What `proposed` is worth against the truth `shown` for `key`.
    pub fn outcome(&self, key: &ItemKey, shown: &str, proposed: &str) -> Outcome {
        if self.no_truth(key, shown) {
            Outcome::NoTruth
        } else if proposed.is_empty() {
            Outcome::Unnamed
        } else if proposed.to_lowercase() == shown.to_lowercase() {
            Outcome::Judged(Verdict::Same)
        } else {
            self.verdict(key, shown, proposed)
                .map_or(Outcome::Unjudged, Outcome::Judged)
        }
    }
}

/// A variant's counts over the whole project. Against a truth, `items` are
/// the items both stores have whose truth is counted; without one, all the
/// variant's items, and only `named` is known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub items: usize,
    pub named: usize,
    pub same: usize,
    pub close: usize,
    pub wrong: usize,
    pub unjudged: usize,
}

/// The counts of `variant` against `truth`, as `name_metric.py tally` sums
/// them over its kinds.
pub fn tally(variant: &StoreNames, truth: Option<&StoreNames>, verdicts: &Verdicts) -> Tally {
    let mut t = Tally::default();
    for (key, entry) in variant.iter() {
        let outcome = match truth {
            None => None,
            Some(truth) => match truth.get(key) {
                None => continue,
                Some(found) => Some(verdicts.outcome(key, &found.shown, &entry.proposed)),
            },
        };
        if outcome == Some(Outcome::NoTruth) {
            continue;
        }
        t.items += 1;
        t.named += usize::from(!entry.proposed.is_empty());
        match outcome {
            Some(Outcome::Judged(Verdict::Same)) => t.same += 1,
            Some(Outcome::Judged(Verdict::Close)) => t.close += 1,
            Some(Outcome::Judged(Verdict::Wrong)) => t.wrong += 1,
            Some(Outcome::Unjudged) => t.unjudged += 1,
            _ => {}
        }
    }
    t
}

/// The rows a comparison shows: the variables of one block, or the
/// program's symbols.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope<'a> {
    /// The variables of block `FB30` (any case, spaces aside).
    Block(&'a str),
    /// The symbols of blocks, addresses and IO.
    Symbols,
}

impl Scope<'_> {
    fn holds(self, key: &ItemKey) -> bool {
        match self {
            Scope::Block(block) => key.block().is_some_and(|b| {
                b.eq_ignore_ascii_case(&block.split_whitespace().collect::<String>())
            }),
            Scope::Symbols => key.kind != Kind::Var,
        }
    }
}

/// One variant's cell of a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    /// Its name, empty when it gave none.
    pub name: String,
    pub comment: String,
    /// Against the truth, when one is marked.
    pub outcome: Option<Outcome>,
}

/// One item across the variants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompareRow {
    pub key: ItemKey,
    pub ty: String,
    /// The truth's name and whether it counts (it has one of its own).
    pub truth: Option<(String, bool)>,
    /// One per variant that is not the truth, in their order.
    pub cells: Vec<Cell>,
}

impl CompareRow {
    /// Whether the names differ, case aside: among the variants (one that
    /// gave none differs from one that gave a name) and against a truth
    /// that counts.
    pub fn differs(&self) -> bool {
        let truth = self
            .truth
            .iter()
            .filter(|(_, counts)| *counts)
            .map(|(name, _)| name.to_lowercase());
        let names: HashSet<String> = self
            .cells
            .iter()
            .map(|c| c.name.to_lowercase())
            .chain(truth)
            .collect();
        names.len() > 1
    }

    /// Whether a verdict file says one of the names is wrong.
    pub fn has_wrong(&self) -> bool {
        self.cells
            .iter()
            .any(|c| c.outcome == Some(Outcome::Judged(Verdict::Wrong)))
    }
}

/// Which rows a comparison keeps.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct RowFilter {
    pub differing: bool,
    pub wrong: bool,
}

impl RowFilter {
    pub fn keeps(self, row: &CompareRow) -> bool {
        (!self.differing || row.differs()) && (!self.wrong || row.has_wrong())
    }
}

/// The rows of `scope` over `variants`, `truth` the index of the one marked
/// truth: every item any variant has, in the order of the first that has
/// it (the truth first).
pub fn compare_rows(
    variants: &[&StoreNames],
    truth: Option<usize>,
    verdicts: &Verdicts,
    scope: Scope<'_>,
    filter: RowFilter,
) -> Vec<CompareRow> {
    let truth_names = truth.and_then(|t| variants.get(t).copied());
    let mut seen = HashSet::new();
    let order = truth_names
        .into_iter()
        .chain(variants.iter().copied())
        .flat_map(|v| v.keys())
        .filter(|key| scope.holds(key) && seen.insert(*key));
    order
        .map(|key| compare_row(key, variants, truth, verdicts))
        .filter(|row| filter.keeps(row))
        .collect()
}

fn compare_row(
    key: &ItemKey,
    variants: &[&StoreNames],
    truth: Option<usize>,
    verdicts: &Verdicts,
) -> CompareRow {
    let truth_entry = truth.and_then(|t| variants.get(t)?.get(key));
    let ty = truth_entry
        .or_else(|| variants.iter().find_map(|v| v.get(key)))
        .map_or_else(String::new, |e| e.ty.clone());
    let cells = variants
        .iter()
        .enumerate()
        .filter(|(ix, _)| Some(*ix) != truth)
        .map(|(_, v)| {
            let entry = v.get(key);
            let name = entry.map_or_else(String::new, |e| e.proposed.clone());
            let outcome = match (truth, truth_entry, entry) {
                (Some(_), Some(t), Some(_)) => Some(verdicts.outcome(key, &t.shown, &name)),
                _ => None,
            };
            Cell {
                comment: entry.map_or_else(String::new, |e| e.comment.clone()),
                name,
                outcome,
            }
        })
        .collect();
    CompareRow {
        key: key.clone(),
        ty,
        truth: truth_entry.map(|t| (t.shown.clone(), !verdicts.no_truth(key, &t.shown))),
        cells,
    }
}

#[cfg(test)]
mod tests;
