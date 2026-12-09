//! The blind A/B sheet of `name_metric.py ab`: `ab-key.tsv` says which
//! variants gave each option (`n item A B ...`, a cell `sonnet,pi` for an
//! option two gave), `ab.md` beside it shows the options without them
//! (`1. \`FB20.IN0\` (BOOL)`, `use: \`...\``, `- A: \`name\`  // comment`).
//! The votes are the TSV `ab-tally` reads (`id choice note`, a choice
//! being an option's letter, `bad` or `unclear`), and their tally is its.

use super::tsv;
use regex::Regex;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::LazyLock,
};

static ITEM_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(\d+)\. `([^`]*)` \((.*)\)\s*$").expect("a fixed pattern compiles")
});
static USE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s+use: `(.*)`\s*$").expect("a fixed pattern compiles"));
static OPTION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s+- ([A-Z]): `([^`]*)`(?:  // (.*))?\s*$").expect("a fixed pattern compiles")
});

/// One option of an item: its letter, the name and the variants that gave
/// it (the truth among them, under `truth`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AbOption {
    pub letter: String,
    pub name: String,
    pub comment: String,
    pub labels: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AbItem {
    /// The sheet's number, the votes' `id`.
    pub id: String,
    pub item: String,
    pub ty: String,
    /// A line of code that uses it, empty when the sheet has none.
    pub use_line: String,
    /// In the sheet's shuffled order.
    pub options: Vec<AbOption>,
}

impl AbItem {
    /// The vote on this item as `ab-tally` counts it: `bad`, `unclear`, or a
    /// letter this item has an option with variants for; a letter it has no
    /// such option for, and a word no choice is, are no vote.
    pub fn choice<'a>(&self, votes: &'a Votes) -> Option<&'a Choice> {
        let choice = votes.choice(&self.id)?;
        match choice {
            Choice::Letter(letter) => self
                .options
                .iter()
                .any(|o| o.letter == *letter && !o.labels.is_empty())
                .then_some(choice),
            Choice::Bad | Choice::Unclear => Some(choice),
        }
    }

    /// `FB`, `FC`, `DB` or `symbol`, as `ab-tally` groups the items.
    pub fn group(&self) -> &'static str {
        group_of(&self.item)
    }

    /// The block the item is in (`FB20`), `SYMBOLS` for a symbol.
    pub fn block(&self) -> String {
        match self.item.split_once('.') {
            Some((block, _)) if super::BLOCK_RE.is_match(block) => block.to_owned(),
            Some(_) => "SYMBOLS".to_owned(),
            None if super::BLOCK_RE.is_match(&self.item) => self.item.clone(),
            None => "SYMBOLS".to_owned(),
        }
    }
}

fn group_of(item: &str) -> &'static str {
    match item.split_once('.') {
        Some((block, _)) if super::BLOCK_RE.is_match(block) => match &block[..2] {
            "FB" => "FB",
            "FC" => "FC",
            "DB" => "DB",
            _ => "other",
        },
        _ => "symbol",
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AbSheet {
    pub items: Vec<AbItem>,
}

/// The `ab.md` beside a key.
pub fn sheet_beside(key: &Path) -> PathBuf {
    key.with_file_name("ab.md")
}

impl AbSheet {
    /// The sheet of key file `key` and the `ab.md` beside it.
    pub fn read(key: &Path) -> Result<Self, String> {
        let read = |path: &Path| {
            std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
        };
        Self::parse(&read(key)?, &read(&sheet_beside(key))?)
    }

    /// The sheet of a key's text and its `ab.md`'s; every item of the key
    /// must be in the sheet under the same number.
    pub fn parse(key: &str, md: &str) -> Result<Self, String> {
        let shown = parse_md(md);
        let header = tsv::header(key);
        let letters: Vec<&String> = header
            .iter()
            .filter(|c| !matches!(c.as_str(), "n" | "item" | "kind"))
            .collect();
        let mut items: Vec<AbItem> = Vec::new();
        for record in tsv::records(key) {
            let field = |name: &str| record.get(name).map_or("", |s| s.trim());
            let id = field("n");
            if items.iter().any(|i| i.id == id) {
                return Err(format!("item {id} is twice in the key"));
            }
            let Some(mut item) = shown.iter().find(|i| i.id == id).cloned() else {
                return Err(format!("item {id} of the key is not in ab.md"));
            };
            if item.item != field("item") {
                return Err(format!(
                    "item {id}: the key says {}, ab.md {}",
                    field("item"),
                    item.item
                ));
            }
            for option in &mut item.options {
                let cell = letters
                    .iter()
                    .find(|l| l.eq_ignore_ascii_case(&option.letter))
                    .map_or("", |l| field(l));
                option.labels = cell
                    .split(',')
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
            items.push(item);
        }
        Ok(AbSheet { items })
    }

    /// The first item without a vote, if any.
    pub fn first_open(&self, votes: &Votes) -> Option<usize> {
        self.items.iter().position(|i| i.choice(votes).is_none())
    }

    pub fn voted(&self, votes: &Votes) -> usize {
        self.items
            .iter()
            .filter(|i| i.choice(votes).is_some())
            .count()
    }
}

/// The items of `ab.md`, the variants not known yet.
fn parse_md(md: &str) -> Vec<AbItem> {
    let mut items: Vec<AbItem> = Vec::new();
    for line in md.lines() {
        if let Some(c) = ITEM_RE.captures(line) {
            items.push(AbItem {
                id: c[1].to_owned(),
                item: c[2].to_owned(),
                ty: c[3].to_owned(),
                use_line: String::new(),
                options: Vec::new(),
            });
        } else if let Some(last) = items.last_mut() {
            if let Some(c) = USE_RE.captures(line) {
                last.use_line = c[1].to_owned();
            } else if let Some(c) = OPTION_RE.captures(line) {
                last.options.push(AbOption {
                    letter: c[1].to_owned(),
                    name: c[2].to_owned(),
                    comment: c.get(3).map_or("", |m| m.as_str()).to_owned(),
                    labels: Vec::new(),
                });
            }
        }
    }
    items
}

/// A vote on one item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    /// The option of this letter is the best name.
    Letter(String),
    /// All are equally bad.
    Bad,
    /// Cannot tell.
    Unclear,
}

impl Choice {
    /// A choice as `ab-tally` reads it; none for an empty cell.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        match text.to_lowercase().as_str() {
            "" => None,
            "bad" | "all_bad" | "-" | "none" => Some(Choice::Bad),
            "unclear" | "?" | "idk" => Some(Choice::Unclear),
            _ => Some(Choice::Letter(text.to_uppercase())),
        }
    }

    pub fn code(&self) -> &str {
        match self {
            Choice::Letter(letter) => letter,
            Choice::Bad => "bad",
            Choice::Unclear => "unclear",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vote {
    pub choice: Option<Choice>,
    pub note: String,
}

/// The votes by item id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Votes(pub BTreeMap<String, Vote>);

impl Votes {
    /// The votes of a TSV `ab-tally` reads (`id` or `n`, `choice`, `note`).
    pub fn parse(text: &str) -> Self {
        let mut votes = BTreeMap::new();
        for record in tsv::records(text) {
            let field = |name: &str| record.get(name).map_or("", |s| s.trim());
            let id = match record.contains_key("id") {
                true => field("id"),
                false => field("n"),
            };
            if id.is_empty() {
                continue;
            }
            let vote = Vote {
                choice: Choice::parse(field("choice")),
                note: field("note").to_owned(),
            };
            votes.insert(id.to_owned(), vote);
        }
        Votes(votes)
    }

    /// The votes in the file at `path`; none for a file not there yet.
    pub fn read(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Ok(Self::parse(&text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Votes::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// The votes of these with `held` over them: the file's votes as it is
    /// now, and those a write that failed left only in memory kept over it.
    pub fn with_held(mut self, held: &Votes) -> Self {
        for (id, vote) in &held.0 {
            self.0.insert(id.clone(), vote.clone());
        }
        self
    }

    pub fn choice(&self, id: &str) -> Option<&Choice> {
        self.0.get(id)?.choice.as_ref()
    }

    /// The note on an item, empty when it has none.
    pub fn note(&self, id: &str) -> &str {
        self.0.get(id).map_or("", |v| v.note.as_str())
    }

    pub fn set_choice(&mut self, id: &str, choice: Choice) {
        self.0.entry(id.to_owned()).or_default().choice = Some(choice);
    }

    pub fn set_note(&mut self, id: &str, note: &str) {
        self.0.entry(id.to_owned()).or_default().note = note.to_owned();
    }

    /// The TSV of the votes, one line per item of `sheet` in its order (as
    /// the HTML sheet downloads it): a cell on one line, trimmed.
    pub fn to_tsv(&self, sheet: &AbSheet) -> String {
        let clean = |s: &str| s.split(['\t', '\r', '\n']).collect::<Vec<_>>().join(" ");
        let mut out = String::from("id\tchoice\tnote\n");
        for item in &sheet.items {
            let vote = self.0.get(&item.id);
            let choice = vote
                .and_then(|v| v.choice.as_ref())
                .map_or("", Choice::code);
            let note = vote.map_or(String::new(), |v| clean(&v.note).trim().to_owned());
            out.push_str(&format!("{}\t{}\t{}\n", item.id, choice, tsv::quote(&note)));
        }
        out
    }

    /// Writes the votes to `path` whole: a new file renamed over the old,
    /// so a crash leaves one or the other.
    pub fn write(&self, path: &Path, sheet: &AbSheet) -> Result<(), String> {
        let fail = |e: std::io::Error| format!("{}: {e}", path.display());
        let mut temporary = path.as_os_str().to_owned();
        temporary.push(".new");
        std::fs::write(&temporary, self.to_tsv(sheet)).map_err(fail)?;
        std::fs::rename(&temporary, path).map_err(fail)
    }
}

/// One variant's wins: options picked that it gave, alone or with others.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LabelWins {
    pub label: String,
    pub wins: usize,
    pub sole: usize,
    pub shared: usize,
}

/// The votes of one group of items (`FB`, `FC`, `DB`, `symbol`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupTally {
    pub group: String,
    pub items: usize,
    pub voted: usize,
    pub bad: usize,
    pub unclear: usize,
    pub wins: BTreeMap<String, usize>,
}

/// What `ab-tally` prints.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AbTally {
    pub total: usize,
    pub voted: usize,
    pub picked: usize,
    pub bad: usize,
    pub unclear: usize,
    /// Picks of an option several variants gave.
    pub shared_votes: usize,
    /// The truth first, then the others by name.
    pub labels: Vec<LabelWins>,
    pub groups: Vec<GroupTally>,
}

/// The tally of `votes` on `sheet`; a pick credits every variant that gave
/// the option picked.
pub fn tally(sheet: &AbSheet, votes: &Votes) -> AbTally {
    let mut t = AbTally {
        total: sheet.items.len(),
        ..Default::default()
    };
    let mut labels: BTreeMap<String, LabelWins> = BTreeMap::new();
    let mut groups: Vec<GroupTally> = ["FB", "FC", "DB", "symbol", "other"]
        .into_iter()
        .filter(|g| sheet.items.iter().any(|i| i.group() == *g))
        .map(|g| GroupTally {
            group: g.to_owned(),
            ..Default::default()
        })
        .collect();
    for item in &sheet.items {
        for label in item.options.iter().flat_map(|o| &o.labels) {
            labels.entry(label.clone()).or_default().label = label.clone();
        }
        let Some(group) = groups.iter_mut().find(|g| g.group == item.group()) else {
            continue;
        };
        group.items += 1;
        let picked = match item.choice(votes) {
            None => continue,
            Some(Choice::Bad) => {
                (t.bad, group.bad) = (t.bad + 1, group.bad + 1);
                None
            }
            Some(Choice::Unclear) => {
                (t.unclear, group.unclear) = (t.unclear + 1, group.unclear + 1);
                None
            }
            // `choice` gives a letter only for an option that has variants
            Some(Choice::Letter(letter)) => item.options.iter().find(|o| o.letter == *letter),
        };
        (t.voted, group.voted) = (t.voted + 1, group.voted + 1);
        let Some(option) = picked else {
            continue;
        };
        t.picked += 1;
        let shared = option.labels.len() > 1;
        t.shared_votes += usize::from(shared);
        for label in &option.labels {
            let wins = labels.entry(label.clone()).or_default();
            wins.wins += 1;
            match shared {
                true => wins.shared += 1,
                false => wins.sole += 1,
            }
            *group.wins.entry(label.clone()).or_default() += 1;
        }
    }
    let (truth, others): (Vec<_>, Vec<_>) = labels.into_values().partition(|l| l.label == "truth");
    t.labels = truth.into_iter().chain(others).collect();
    t.groups = groups;
    t
}

#[cfg(test)]
#[path = "ab_tests.rs"]
mod tests;
