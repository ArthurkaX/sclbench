//! `sclbench grep`: a regular expression over the code an agent reads, the
//! texts `context` and the view show: the lifted SCL of every FC and FB
//! that lifts, the STL of every other block (a DB's or UDT's source), under
//! the names shown and with the STL's DB-member comments. Finding the
//! readers of a DB member or a call pattern then is one command, not a walk
//! through the blocks.

use super::super::{
    context::{open, program},
    view::{BlockCode, CodeKind, Reading},
};
use crate::exit::Failure;
use regex::{Regex, RegexBuilder};
use std::path::Path;

/// What `grep` is asked for.
pub struct Ask<'a> {
    pub folder: Option<&'a str>,
    pub reading: Reading,
    /// Only these blocks (`FB10`), when any.
    pub blocks: &'a [String],
    pub ignore_case: bool,
    /// Per block the number of matching lines instead of the lines.
    pub count: bool,
    pub json: bool,
    /// The proposals waiting shown as if accepted.
    pub proposed: bool,
}

/// A line of a block's text that matches, numbered from 1 as the block's
/// text prints (`context`'s code, the view's file).
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
struct Hit<'a> {
    block: &'a str,
    code: &'static str,
    line: usize,
    text: &'a str,
}

/// `sclbench grep plant.sclb PATTERN`: one `BLOCK\tLINE\tTEXT` line per
/// matching line, or with `--count` one `BLOCK\tN` per block; exit 1
/// when no line matches, as grep does.
pub fn run(path: &Path, pattern: &str, ask: &Ask<'_>) -> Result<(), Failure> {
    let regex = RegexBuilder::new(pattern)
        .case_insensitive(ask.ignore_case)
        .build()
        .map_err(|e| Failure::input(format!("{pattern}: {e}")))?;
    let project = open(path, ask.proposed)?;
    let program = program(&project, ask.folder)?;
    let entries = match ask.blocks.is_empty() {
        true => program.entries().collect::<Vec<_>>(),
        false => ask
            .blocks
            .iter()
            .map(|name| {
                let name = name.trim().to_ascii_uppercase();
                program
                    .entry(&name)
                    .ok_or_else(|| Failure::input(format!("{name}: no such block")))
            })
            .collect::<Result<_, _>>()?,
    };
    let texts = program.code_texts(&entries, ask.reading);
    let hits = texts
        .iter()
        .flat_map(|code| hits(code, &regex))
        .collect::<Vec<_>>();
    print(&hits, ask)?;
    match hits.is_empty() {
        true => Err(Failure::input(format!(
            "no line matches {pattern} in {} blocks",
            texts.len()
        ))),
        false => Ok(()),
    }
}

/// The lines of `code` `regex` matches.
fn hits<'a>(code: &'a BlockCode<'_>, regex: &Regex) -> Vec<Hit<'a>> {
    code.text
        .lines()
        .enumerate()
        .filter(|(_, text)| regex.is_match(text))
        .map(|(n, text)| Hit {
            block: &code.entry.name,
            code: match code.kind {
                CodeKind::Scl => "scl",
                CodeKind::Stl => "stl",
            },
            line: n + 1,
            text: text.trim_end(),
        })
        .collect()
}

/// The matching lines, or the count per block, as text or JSON.
fn print(hits: &[Hit<'_>], ask: &Ask<'_>) -> Result<(), Failure> {
    if ask.count {
        let counts = counts(hits);
        if ask.json {
            let records = counts
                .iter()
                .map(|(hit, n)| serde_json::json!({"block": hit.block, "code": hit.code, "count": n}))
                .collect::<Vec<_>>();
            return outln!("{}", serde_json::Value::Array(records));
        }
        for (hit, n) in counts {
            outln!("{}\t{n}", hit.block)?;
        }
        return Ok(());
    }
    if ask.json {
        let text = serde_json::to_string(hits).map_err(|e| Failure::input(e.to_string()))?;
        return outln!("{text}");
    }
    for hit in hits {
        outln!("{}\t{}\t{}", hit.block, hit.line, hit.text)?;
    }
    Ok(())
}

/// The first hit of each block and how many lines of it match, in block
/// order.
fn counts<'h, 'a>(hits: &'h [Hit<'a>]) -> Vec<(&'h Hit<'a>, usize)> {
    let mut counts: Vec<(&Hit<'_>, usize)> = Vec::new();
    for hit in hits {
        match counts.last_mut() {
            Some((first, n)) if first.block == hit.block => *n += 1,
            _ => counts.push((hit, 1)),
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::{Hit, counts, hits};
    use crate::project::view::{BlockCode, BlockEntry, CodeKind, Language};
    use regex::RegexBuilder;
    use sclbench_s7p::BlockType;

    fn entry(kind: BlockType, number: u32) -> BlockEntry {
        BlockEntry {
            name: format!("{kind}{number}"),
            kind,
            number,
            language: Language::Scl,
        }
    }

    /// Lines are numbered from 1 as the text prints, trailing blanks cut;
    /// `-i` folds case; the count is per block, in block order.
    #[test]
    fn matching_lines_are_numbered_in_their_block() {
        let (fb, fc) = (entry(BlockType::Fb, 10), entry(BlockType::Fc, 7));
        let codes = [
            BlockCode {
                entry: &fb,
                kind: CodeKind::Scl,
                text: "FUNCTION_BLOCK FB10\nBEGIN\n  DB15.speed := 3;  \n  x := db15.speed;\nEND_FUNCTION_BLOCK".into(),
                overruns: Vec::new(),
                ast: None,
            },
            BlockCode {
                entry: &fc,
                kind: CodeKind::Stl,
                text: "      L DB15.DBW 6  // DB15.speed\n      T MW 12\n      L \"DB15\".speed".into(),
                overruns: Vec::new(),
                ast: None,
            },
        ];
        let search = |pattern: &str, fold: bool| {
            let regex = RegexBuilder::new(pattern)
                .case_insensitive(fold)
                .build()
                .unwrap();
            codes
                .iter()
                .flat_map(|c| hits(c, &regex))
                .collect::<Vec<_>>()
        };
        let hit = |block, code, line, text| Hit {
            block,
            code,
            line,
            text,
        };
        assert_eq!(
            search(r"DB15\.speed", false),
            [
                hit("FB10", "scl", 3, "  DB15.speed := 3;"),
                hit("FC7", "stl", 1, "      L DB15.DBW 6  // DB15.speed"),
            ]
        );
        let folded = search(r"DB15\.speed", true);
        assert_eq!(folded.iter().map(|h| h.line).collect::<Vec<_>>(), [3, 4, 1]);
        let counted = counts(&folded)
            .into_iter()
            .map(|(h, n)| (h.block, n))
            .collect::<Vec<_>>();
        assert_eq!(counted, [("FB10", 2), ("FC7", 1)]);
        assert!(search("MW 13", false).is_empty());
    }
}
