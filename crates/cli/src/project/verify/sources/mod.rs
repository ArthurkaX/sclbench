//! `sclbench project sources`: the two truths of a STEP 7 program side by
//! side, its sources (SCL and AWL texts) and its blocks (what was compiled
//! and goes into the CPU), from the project's files alone.
//!
//! Each source's blocks are the block headers of its text; its time is the
//! editor's last save (`RES03`) or its creation (`CRDATE`, kept in UTC).
//! Each block's time is its latest subblock time stamp. On the VM (vmtest3)
//! `Ctrl+S` in the SCL editor wrote the save time and left the creation time,
//! a compile in the editor cleared the source's lead, and no block compiled
//! from an unchanged source was flagged. `state.rs` says what the times
//! tell and what they cannot; `--diff` shows the texts.

mod defined;
mod diff;
mod extract;
mod facts;
mod state;

use super::super::{blocks_in, open, program_id};
use crate::exit::Failure;
use facts::{BlockFacts, SourceFacts, SourceTime};
pub use facts::{Zone, parse_offset};
use sclbench_s7p::BlockType;
use serde_json::json;
use state::{Pair, State};
use std::{collections::BTreeMap, path::Path};

pub struct Options {
    pub folder: Option<String>,
    pub json: bool,
    pub diff: Option<String>,
    pub ignore_missing_initials: bool,
    pub extract: Option<String>,
    pub source: Option<String>,
    pub out: Option<std::path::PathBuf>,
    pub mnemonics: Option<String>,
    pub zone: Zone,
}

/// How many blocks a source's line names before `(+N)`.
const SHOWN: usize = 8;

/// A source with its blocks' pairs and its state.
struct SourceLine<'a> {
    facts: &'a SourceFacts,
    pairs: Vec<(String, Pair)>,
    state: State,
}

/// A block with the sources defining it and its state.
struct BlockLine<'a> {
    facts: BlockFacts,
    sources: Vec<(&'a SourceFacts, Pair)>,
    state: State,
}

pub fn run(project: &Path, opts: &Options) -> Result<(), Failure> {
    let proj = open(project)?;
    let folder = program_id(&proj, opts.folder.as_deref())?;
    if let Some(block) = &opts.extract {
        let out = opts
            .out
            .as_deref()
            .ok_or_else(|| Failure::input("--extract needs --out FILE"))?;
        return extract::run(&proj, project, &folder, block, out, opts);
    }
    if let Some(block) = &opts.diff {
        return diff::run(project, &proj, &folder, block, opts.ignore_missing_initials);
    }
    let sources = facts::sources_of(&proj, &folder, opts.zone)?;
    let blocks: BTreeMap<String, BlockFacts> = (blocks_in(&proj, Some(&folder))?.iter())
        .filter(|b| !matches!(b.kind, BlockType::Sfc | BlockType::Sfb | BlockType::Vat))
        .map(BlockFacts::of)
        .map(|b| (b.name.clone(), b))
        .collect();
    let source_lines = source_lines(&sources, &blocks);
    let block_lines = block_lines(&source_lines, blocks);
    let by_creation = (sources.iter())
        .filter(|s| matches!(s.time, Some(SourceTime::Created(_))))
        .count();
    if by_creation > 0 && !opts.json {
        eprintln!(
            "note: {by_creation} source(s) never saved in the editor are judged by their creation time, kept in UTC and taken as {}: give --utc-offset for the zone of the PC that wrote the project when it is another",
            opts.zone.label()
        );
    }
    if opts.json {
        print_json(&source_lines, &block_lines, opts.zone)?;
    } else {
        print_text(&source_lines, &block_lines)?;
    }
    let fails = (source_lines.iter().map(|l| &l.state))
        .chain(block_lines.iter().map(|l| &l.state))
        .any(State::fails);
    match fails {
        true => Err(Failure::input_reported()),
        false => Ok(()),
    }
}

fn source_lines<'a>(
    sources: &'a [SourceFacts],
    blocks: &BTreeMap<String, BlockFacts>,
) -> Vec<SourceLine<'a>> {
    (sources.iter())
        .map(|facts| {
            let pairs = state::pairs(facts, blocks);
            let state = state::source_state(&pairs);
            SourceLine {
                facts,
                pairs,
                state,
            }
        })
        .collect()
}

fn block_lines<'a>(
    sources: &[SourceLine<'a>],
    blocks: BTreeMap<String, BlockFacts>,
) -> Vec<BlockLine<'a>> {
    let mut definers: BTreeMap<&str, Vec<(&'a SourceFacts, Pair)>> = BTreeMap::new();
    for line in sources {
        for (name, pair) in &line.pairs {
            definers.entry(name).or_default().push((line.facts, *pair));
        }
    }
    let mut out: Vec<BlockLine<'a>> = Vec::new();
    for (name, facts) in blocks {
        let sources = definers.get(name.as_str()).cloned().unwrap_or_default();
        let state = state::block_state(&facts, &sources);
        out.push(BlockLine {
            facts,
            sources,
            state,
        });
    }
    out.sort_by_key(|l| block_order(&l.facts));
    out
}

/// OBs, FCs, FBs, DBs, UDTs, each by number.
fn block_order(b: &BlockFacts) -> (u8, u32) {
    let kind = match b.kind {
        BlockType::Ob => 0,
        BlockType::Fc => 1,
        BlockType::Fb => 2,
        BlockType::Db => 3,
        BlockType::Udt => 4,
        _ => 5,
    };
    (kind, b.number)
}

fn time_text(t: Option<sclbench_s7p::Timestamp>) -> String {
    t.map_or("-".to_owned(), |t| t.to_string())
}

fn source_detail(line: &SourceLine<'_>) -> String {
    let s = line.facts;
    let time = match s.time {
        Some(t) => format!("{} {}", t.key(), t.at()),
        None => "no time".to_owned(),
    };
    let mut parts = vec![format!("{} {time}", s.kind.key())];
    let mut by_pair: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (name, pair) in &line.pairs {
        by_pair.entry(pair_key(*pair)).or_default().push(name);
    }
    for (key, names) in by_pair {
        let shown = names
            .iter()
            .take(SHOWN)
            .copied()
            .collect::<Vec<_>>()
            .join(",");
        let more = names.len().saturating_sub(SHOWN);
        let more = if more > 0 {
            format!(" (+{more})")
        } else {
            String::new()
        };
        parts.push(format!("{key} {}: {shown}{more}", names.len()));
    }
    parts.join("; ")
}

fn pair_key(pair: Pair) -> &'static str {
    match pair {
        Pair::InStep => "in step",
        Pair::SourceNewer => "not compiled",
        Pair::BlockNewer(why) => why.key(),
        Pair::Missing => "missing",
    }
}

fn block_detail(line: &BlockLine<'_>) -> String {
    let b = &line.facts;
    let mut parts = vec![format!("{:?} {}", b.language, time_text(b.time))];
    for (source, pair) in &line.sources {
        let time = match source.time {
            Some(t) => format!("{} {}", t.key(), t.at()),
            None => "no time".to_owned(),
        };
        parts.push(format!(
            "source {} {time} ({})",
            source.name,
            pair_key(*pair)
        ));
    }
    parts.join("; ")
}

fn counts<'a>(states: impl Iterator<Item = &'a State>) -> BTreeMap<&'static str, usize> {
    let mut counts = BTreeMap::new();
    for state in states {
        *counts.entry(state.key()).or_default() += 1;
    }
    counts
}

fn summary(counts: &BTreeMap<&str, usize>) -> String {
    let parts: Vec<String> = counts.iter().map(|(k, n)| format!("{k} {n}")).collect();
    parts.join(", ")
}

fn print_text(sources: &[SourceLine<'_>], blocks: &[BlockLine<'_>]) -> Result<(), Failure> {
    for line in sources {
        outln!(
            "source {}\t{}\t{}",
            line.facts.name,
            line.state.label(),
            source_detail(line)
        )?;
    }
    for line in blocks {
        outln!(
            "{}\t{}\t{}",
            line.facts.name,
            line.state.label(),
            block_detail(line)
        )?;
    }
    outln!(
        "{} sources: {}",
        sources.len(),
        summary(&counts(sources.iter().map(|l| &l.state)))
    )?;
    outln!(
        "{} blocks: {}",
        blocks.len(),
        summary(&counts(blocks.iter().map(|l| &l.state)))
    )
}

fn time_json(t: Option<SourceTime>) -> serde_json::Value {
    t.map_or(
        serde_json::Value::Null,
        |t| json!({"kind": t.key(), "at": t.at().to_string()}),
    )
}

fn print_json(
    sources: &[SourceLine<'_>],
    blocks: &[BlockLine<'_>],
    zone: Zone,
) -> Result<(), Failure> {
    let source_rows: Vec<_> = (sources.iter())
        .map(|l| {
            let pairs: Vec<_> = (l.pairs.iter())
                .map(|(name, pair)| json!({"block": name, "pair": pair_key(*pair)}))
                .collect();
            json!({
                "source": l.facts.name,
                "kind": l.facts.kind.key(),
                "time": time_json(l.facts.time),
                "state": l.state.key(),
                "label": l.state.label(),
                "blocks": pairs,
            })
        })
        .collect();
    let block_rows: Vec<_> = (blocks.iter())
        .map(|l| {
            let by: Vec<_> = (l.sources.iter())
                .map(|(s, pair)| json!({"source": s.name, "pair": pair_key(*pair)}))
                .collect();
            json!({
                "block": l.facts.name,
                "language": format!("{:?}", l.facts.language),
                "time": l.facts.time.map(|t| t.to_string()),
                "state": l.state.key(),
                "label": l.state.label(),
                "sources": by,
            })
        })
        .collect();
    let doc = json!({
        "creation_times_as": zone.label(),
        "counts": {
            "sources": counts(sources.iter().map(|l| &l.state)),
            "blocks": counts(blocks.iter().map(|l| &l.state)),
        },
        "sources": source_rows,
        "blocks": block_rows,
    });
    outln!(
        "{}",
        serde_json::to_string_pretty(&doc).map_err(|e| Failure::input(e.to_string()))?
    )
}
