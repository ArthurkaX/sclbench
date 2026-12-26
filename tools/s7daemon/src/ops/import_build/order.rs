//! The order file of a build (`order.txt` of `sclbench build`, `patch.txt` of `build --patch`,
//! a merged build's of `merge build`): one line per block, in the order the build compiles them.
//! The format is the build's, not changed here:
//!
//! - `BLOCK<TAB>FILE`: compiled from the build's source FILE; a third word `original` puts the
//!   original back after every compile (an instance DB of a generated FB);
//! - `BLOCK<TAB>copy`: kept as the project holds it (not touched);
//! - `BLOCK<TAB>library`: a system block taken from the Standard Library;
//! - `BLOCK<TAB>restore`: a block the previous import compiled, which this build copies: the
//!   original's block goes back over it;
//! - `BLOCK<TAB>generate`: a copied block without declaration that a compiled source names,
//!   compiled first from the source STEP 7 generates for it, its original put back at the end;
//! - `copy-other`, `generate-other`, `drop`: a merged build's, relative to a copy of the offline
//!   project: taken from the upload beside it, or removed after every compile;
//! - `names<TAB>…`: information only.
//!
//! The same block may come twice (an FB's declarations first, a DB ahead of a cycle): each line
//! compiles in its place.

use std::collections::{BTreeMap, BTreeSet};

/// What a line asks for its block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum How {
    /// Compiled from the build's source file; `put_back`: the original goes back after.
    Source {
        file: String,
        put_back: bool,
    },
    Copy,
    Library,
    Restore,
    /// Compiled from its generated source first, its original put back at the end.
    Generate,
    /// A merged build's block kept as the other project (the upload) holds it.
    CopyOther,
    /// A merged build's `generate` of a block taken from the other project.
    GenerateOther,
    /// Removed after every compile (a synthesized UDT or a merged build's dropped block).
    Drop,
}

impl How {
    /// The verb `import.json` lists the line with: `source` for a source file.
    pub fn verb(&self) -> &'static str {
        match self {
            How::Source { .. } => "source",
            How::Copy => "copy",
            How::Library => "library",
            How::Restore => "restore",
            How::Generate => "generate",
            How::CopyOther => "copy-other",
            How::GenerateOther => "generate-other",
            How::Drop => "drop",
        }
    }

    /// A merged build's verb: it needs the other project beside the offline one.
    pub fn of_merge(&self) -> bool {
        matches!(self, How::CopyOther | How::GenerateOther)
    }

    /// `generate` or `generate-other`.
    pub fn generates(&self) -> bool {
        matches!(self, How::Generate | How::GenerateOther)
    }
}

/// One line of the order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub block: String,
    pub how: How,
}

impl Line {
    /// The build's source file of a compiled line.
    pub fn file(&self) -> Option<&str> {
        match &self.how {
            How::Source { file, .. } => Some(file),
            _ => None,
        }
    }

    /// The name of its source in STEP 7: the file's name without its extension, as
    /// `ops::import_build` names the source it adds for one file.
    pub fn source_name(&self) -> Option<&str> {
        let file = self.file()?;
        Some(stem(file))
    }
}

/// A file's name without its folders and its extension.
pub fn stem(file: &str) -> &str {
    let name = file.rsplit(['\\', '/']).next().unwrap_or(file);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// The first line `sclbench merge build` writes.
pub const MERGED_MARK: &str = "# sclbench merge build";

/// An order file read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Order {
    /// The first line is merge build's: a failed source's block comes back from the upload.
    pub merged: bool,
    pub lines: Vec<Line>,
}

impl Order {
    /// Every line in the file's order.
    pub fn read(text: &str) -> Order {
        let text = text.trim_start_matches('\u{feff}');
        let merged = text
            .lines()
            .next()
            .is_some_and(|l| l.starts_with(MERGED_MARK));
        let mut lines = Vec::new();
        for raw in text.lines() {
            let mut words = raw.split('\t').map(str::trim);
            let (Some(block), Some(verb)) = (words.next(), words.next()) else {
                continue;
            };
            if block.is_empty() || block == "names" || block.starts_with('#') {
                continue;
            }
            let third = words.next().unwrap_or_default();
            let how = match verb {
                "copy" => How::Copy,
                "library" => How::Library,
                "restore" => How::Restore,
                "generate" => How::Generate,
                "copy-other" => How::CopyOther,
                "generate-other" => How::GenerateOther,
                "drop" => How::Drop,
                file => How::Source {
                    file: file.to_string(),
                    put_back: third == "original",
                },
            };
            lines.push(Line {
                block: block.to_string(),
                how,
            });
        }
        Order { merged, lines }
    }

    /// The lines of a merged build's verbs, `FC2 copy-other`.
    pub fn of_merge(&self) -> Vec<String> {
        (self.lines.iter())
            .filter(|l| l.how.of_merge())
            .map(|l| format!("{} {}", l.block, l.how.verb()))
            .collect()
    }
}

/// The blocks each symbol of the build's table names: `"Motor","FB      5   ",...` -> `FB5`.
pub(in super::super) fn block_symbols(sdf: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for line in sdf.lines() {
        let mut fields = line.split("\",\"");
        let (Some(name), Some(address)) = (fields.next(), fields.next()) else {
            continue;
        };
        let name = name.trim_start_matches('"').trim();
        let address: String = address.split_whitespace().collect();
        if KINDS.iter().any(|k| numbered(&address, k).is_some()) {
            out.insert(name.to_string(), address);
        }
    }
    out
}

/// The kinds of block whose newer interface STEP 7 flags in a block naming it (a call, a
/// multi-instance, a declaration): not a global DB, whose data a block only reads and writes.
const KINDS: [&str; 3] = ["FC", "FB", "UDT"];

/// `FB5` from `FB5` or `FB 5`: the kind's number when `word` is that.
fn numbered<'a>(word: &'a str, kind: &str) -> Option<&'a str> {
    let rest = word
        .get(..kind.len())
        .filter(|k| k.eq_ignore_ascii_case(kind))?;
    let n = word[rest.len()..].trim_start();
    (!n.is_empty() && n.chars().all(|c| c.is_ascii_digit())).then_some(n)
}

/// The blocks a generated text names: `FC 5`, `FB5`, `UDT 3`, and quoted symbols the build's
/// table gives one of them for.
pub(in super::super) fn references(
    text: &str,
    symbols: &BTreeMap<String, String>,
) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let words: Vec<&str> = text
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '"' || c == '_'))
        .filter(|w| !w.is_empty())
        .collect();
    for (i, w) in words.iter().enumerate() {
        for kind in KINDS {
            let joined = numbered(w, kind).map(|n| format!("{kind}{n}"));
            let apart = (w.eq_ignore_ascii_case(kind))
                .then(|| words.get(i + 1))
                .flatten()
                .filter(|n| n.chars().all(|c| c.is_ascii_digit()))
                .map(|n| format!("{kind}{n}"));
            out.extend(joined.or(apart));
        }
    }
    let mut at = 0;
    while let Some(start) = text[at..].find('"') {
        let from = at + start + 1;
        let Some(len) = text[from..].find(['"', '\r', '\n']) else {
            break;
        };
        at = from + len + 1;
        if let Some(b) = symbols.get(text[from..from + len].trim()) {
            out.insert(b.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_verb() {
        let text = "# sclbench merge build: verbs copy\r\nSFC20\tlibrary\r\nUDT4\tcopy\r\n\
                    FC1\tgenerate\r\nFB5\tfb5_Speed.scl\r\nDB5\tdb5.awl\toriginal\r\n\
                    FC9\trestore\r\nFC2\tcopy-other\r\nFB3\tgenerate-other\r\nFC4\tdrop\r\n\
                    names\tFB5\tx\r\n\r\n";
        let order = Order::read(text);
        assert!(order.merged);
        let verbs: Vec<(&str, &str)> = (order.lines.iter())
            .map(|l| (l.block.as_str(), l.how.verb()))
            .collect();
        assert_eq!(
            verbs,
            [
                ("SFC20", "library"),
                ("UDT4", "copy"),
                ("FC1", "generate"),
                ("FB5", "source"),
                ("DB5", "source"),
                ("FC9", "restore"),
                ("FC2", "copy-other"),
                ("FB3", "generate-other"),
                ("FC4", "drop"),
            ]
        );
        assert_eq!(
            order.lines[4].how,
            How::Source {
                file: "db5.awl".into(),
                put_back: true
            }
        );
        assert_eq!(order.lines[3].source_name(), Some("fb5_Speed"));
        assert_eq!(order.of_merge(), ["FC2 copy-other", "FB3 generate-other"]);
        assert!(!Order::read("FB1\tfb1.scl\n").merged);
    }
}
