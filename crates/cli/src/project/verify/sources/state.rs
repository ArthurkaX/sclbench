//! The verdicts of `project sources`, from time stamps and languages alone.
//!
//! A source compiles all of its blocks in one run, after its last save: each
//! block it defines then holds a time at or after the source's. A block
//! older than its source was not compiled since the save. A block written
//! again later by another editor or source shows in its language (an SCL
//! source's FC no longer in SCL, an AWL source's FC now in SCL) or, in a
//! source of several blocks, as one block written apart from the run that
//! wrote the others. The time stamps tell nothing more: a single-block
//! source compiled an hour after its save, and the same block edited apart
//! an hour after, look alike; `--diff` shows the texts for that.

use super::defined::Named;
use super::facts::{BlockFacts, SourceFacts, SourceKind, SourceTime};
use sclbench_s7p::{BlockType, Language, Timestamp};
use std::collections::BTreeMap;

/// How long one compile of a source may write its blocks for: a block
/// written later than the first block of its source's run by more than this
/// was written by another run. A generous bound: an SCL source of 256 blocks
/// imported and compiled through COM wrote them within 12 seconds (the test
/// project of 11-27), one of 85 within 3.
const RUN_SECONDS: i64 = 15 * 60;

/// A block against one source that defines it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::project) enum Pair {
    InStep,
    /// Saved after the block was compiled: not compiled since.
    SourceNewer,
    /// Written again after its source's compile, by another editor or
    /// source.
    BlockNewer(Why),
    Missing,
}

/// What shows a block was written apart from its source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::project) enum Why {
    /// Its language is not the source's.
    Language,
    /// Written later than the rest of its source's blocks.
    Apart,
}

impl Why {
    pub(in crate::project) fn key(self) -> &'static str {
        match self {
            Self::Language => "language",
            Self::Apart => "written apart",
        }
    }
}

/// The state of a source or a block, in the order a source takes the
/// worst of its blocks.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::project) enum State {
    InStep,
    /// A source of another kind than SCL or AWL, or one whose text names no
    /// block (a protected source): nothing to compare.
    NothingDefined,
    /// A block made in LAD, FBD or the DB editor, or a DB or UDT: no source
    /// is expected.
    NoSourceNeeded,
    /// A block of Siemens' libraries without a source.
    Library,
    /// An OB, FC or FB in SCL or STL that no source defines.
    NoSource,
    SourceNewer,
    BlockNewer,
    /// Defined by more than one source: their names, the newest first.
    TwoSources(Vec<String>),
    BlockMissing,
}

impl State {
    pub(in crate::project) fn key(&self) -> &'static str {
        match self {
            Self::InStep => "in_step",
            Self::NothingDefined => "defines_nothing",
            Self::NoSourceNeeded => "no_source_needed",
            Self::Library => "library",
            Self::NoSource => "no_source",
            Self::SourceNewer => "source_newer",
            Self::BlockNewer => "block_newer",
            Self::TwoSources(_) => "two_sources",
            Self::BlockMissing => "block_missing",
        }
    }

    pub(in crate::project) fn label(&self) -> String {
        match self {
            Self::InStep => "in step".into(),
            Self::NothingDefined => "defines no block".into(),
            Self::NoSourceNeeded => "no source (none expected)".into(),
            Self::Library => "no source (library block)".into(),
            Self::NoSource => "no source".into(),
            Self::SourceNewer => "source newer (not compiled)".into(),
            Self::BlockNewer => "block newer than its source".into(),
            Self::TwoSources(names) => format!("two sources ({} newer)", names[0]),
            Self::BlockMissing => "block missing".into(),
        }
    }

    /// The states that end the command with exit 1.
    pub(in crate::project) fn fails(&self) -> bool {
        !matches!(
            self,
            Self::InStep | Self::NothingDefined | Self::NoSourceNeeded | Self::Library
        )
    }

    fn of_pair(pair: Pair) -> Self {
        match pair {
            Pair::InStep => Self::InStep,
            Pair::SourceNewer => Self::SourceNewer,
            Pair::BlockNewer(_) => Self::BlockNewer,
            Pair::Missing => Self::BlockMissing,
        }
    }
}

/// Milliseconds from `a` to `b` on one clock.
fn ms_between(a: Timestamp, b: Timestamp) -> i64 {
    ms(b) - ms(a)
}

fn ms(t: Timestamp) -> i64 {
    let days = days_from_civil(i64::from(t.year), i64::from(t.month), i64::from(t.day));
    let in_day = ((i64::from(t.hour) * 60 + i64::from(t.minute)) * 60 + i64::from(t.second)) * 1000
        + i64::from(t.millis);
    days * 86_400_000 + in_day
}

/// Howard Hinnant's `days_from_civil`: days since 1970-01-01.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Whether `block`'s language is not one `kind` of source writes.
fn other_language(kind: SourceKind, block: &BlockFacts) -> bool {
    let code = matches!(block.kind, BlockType::Ob | BlockType::Fc | BlockType::Fb);
    match kind {
        SourceKind::Scl => code && block.language != Language::Scl,
        SourceKind::Awl => code && block.language == Language::Scl,
        SourceKind::Other => false,
    }
}

/// Each block `source` defines against it, in the source's order.
pub(in crate::project) fn pairs(
    source: &SourceFacts,
    blocks: &BTreeMap<String, BlockFacts>,
) -> Vec<(String, Pair)> {
    let time = source.time.map(SourceTime::at);
    let found = |name: &String| blocks.get(name);
    // the run that compiled the source after its save: its first block
    let run = (source.defines.iter())
        .filter_map(|n| match n {
            Named::Block(name) => found(name).and_then(|b| b.time),
            Named::Unknown(_) => None,
        })
        .filter(|t| time.is_none_or(|s| *t >= s))
        .min();
    let mut out = Vec::new();
    for named in &source.defines {
        let (name, block) = match named {
            Named::Block(name) => (name.clone(), found(name)),
            Named::Unknown(written) => (written.clone(), None),
        };
        // a block older than its source was not compiled from it, whatever
        // its language: the source is what changed last
        let pair = match block {
            None => Pair::Missing,
            Some(b) => match (time, b.time) {
                (Some(s), Some(t)) if t < s => Pair::SourceNewer,
                _ if other_language(source.kind, b) => Pair::BlockNewer(Why::Language),
                (_, Some(t)) if run.is_some_and(|r| ms_between(r, t) > RUN_SECONDS * 1000) => {
                    Pair::BlockNewer(Why::Apart)
                }
                _ => Pair::InStep,
            },
        };
        out.push((name, pair));
    }
    out
}

/// A source's state: the worst of its blocks'.
pub(in crate::project) fn source_state(pairs: &[(String, Pair)]) -> State {
    (pairs.iter())
        .map(|(_, pair)| State::of_pair(*pair))
        .max()
        .unwrap_or(State::NothingDefined)
}

/// A block's state from the sources defining it, each with its pair and
/// time.
pub(in crate::project) fn block_state(
    block: &BlockFacts,
    definers: &[(&SourceFacts, Pair)],
) -> State {
    match definers {
        [] if block.library => State::Library,
        [] => {
            let code = matches!(block.kind, BlockType::Ob | BlockType::Fc | BlockType::Fb);
            match code && matches!(block.language, Language::Scl | Language::Stl) {
                true => State::NoSource,
                false => State::NoSourceNeeded,
            }
        }
        [(_, pair)] => State::of_pair(*pair),
        several => {
            let mut by_time: Vec<_> = several.iter().map(|(s, _)| *s).collect();
            by_time.sort_by_key(|s| std::cmp::Reverse(s.time.map(SourceTime::at)));
            State::TwoSources(by_time.iter().map(|s| s.name.clone()).collect())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day: u8, hour: u8, minute: u8) -> Timestamp {
        Timestamp {
            year: 2026,
            month: 12,
            day,
            hour,
            minute,
            second: 0,
            millis: 0,
        }
    }

    fn block(name: &str, language: Language, time: Timestamp) -> BlockFacts {
        let kind = match &name[..2] {
            "OB" => BlockType::Ob,
            "FB" => BlockType::Fb,
            "DB" => BlockType::Db,
            "UD" => BlockType::Udt,
            _ => BlockType::Fc,
        };
        BlockFacts {
            name: name.into(),
            kind,
            number: name
                .trim_start_matches(char::is_alphabetic)
                .parse()
                .unwrap_or(0),
            language,
            time: Some(time),
            library: false,
        }
    }

    fn source(kind: SourceKind, time: Timestamp, defines: &[&str]) -> SourceFacts {
        SourceFacts {
            name: "src".into(),
            kind,
            time: Some(SourceTime::Saved(time)),
            defines: (defines.iter())
                .map(|d| match d.strip_prefix('?') {
                    Some(w) => Named::Unknown(w.into()),
                    None => Named::Block((*d).into()),
                })
                .collect(),
        }
    }

    /// What a case is, the source, its blocks, each block's pair and the
    /// source's state.
    type PairCase = (&'static str, SourceFacts, Vec<BlockFacts>, Vec<Pair>, State);

    /// What a case is, the block, the sources defining it and its state.
    type BlockCase<'a> = (
        &'static str,
        BlockFacts,
        Vec<(&'a SourceFacts, Pair)>,
        State,
    );

    /// One row per case.
    #[test]
    fn pairs_and_source_states() {
        use Language::{Scl, Stl};
        use SourceKind::{Awl, Scl as SclSource};
        let cases: Vec<PairCase> = vec![
            (
                "compiled after its save",
                source(SclSource, at(1, 10, 0), &["FC1", "FB2"]),
                vec![
                    block("FC1", Scl, at(1, 10, 5)),
                    block("FB2", Scl, at(1, 10, 5)),
                ],
                vec![Pair::InStep, Pair::InStep],
                State::InStep,
            ),
            (
                "compiled an hour after its save",
                source(SclSource, at(1, 10, 0), &["FC1"]),
                vec![block("FC1", Scl, at(1, 11, 0))],
                vec![Pair::InStep],
                State::InStep,
            ),
            (
                "saved after the compile",
                source(SclSource, at(2, 9, 0), &["FC1", "FB2"]),
                vec![
                    block("FC1", Scl, at(1, 10, 5)),
                    block("FB2", Scl, at(1, 10, 5)),
                ],
                vec![Pair::SourceNewer, Pair::SourceNewer],
                State::SourceNewer,
            ),
            (
                "one block of a batch edited a day later",
                source(SclSource, at(1, 10, 0), &["FC1", "FB2", "FC3"]),
                vec![
                    block("FC1", Scl, at(1, 10, 1)),
                    block("FB2", Scl, at(2, 8, 0)),
                    block("FC3", Scl, at(1, 10, 2)),
                ],
                vec![Pair::InStep, Pair::BlockNewer(Why::Apart), Pair::InStep],
                State::BlockNewer,
            ),
            (
                "an SCL block rewritten in STL",
                source(SclSource, at(1, 10, 0), &["FC1"]),
                vec![block("FC1", Stl, at(1, 10, 3))],
                vec![Pair::BlockNewer(Why::Language)],
                State::BlockNewer,
            ),
            (
                "an AWL source's block now compiled from SCL",
                source(Awl, at(1, 10, 0), &["FC1", "DB4"]),
                vec![
                    block("FC1", Scl, at(1, 10, 3)),
                    block("DB4", Language::Db, at(1, 10, 3)),
                ],
                vec![Pair::BlockNewer(Why::Language), Pair::InStep],
                State::BlockNewer,
            ),
            (
                "an SCL block older than the AWL source that defines it",
                source(Awl, at(2, 10, 0), &["FC1"]),
                vec![block("FC1", Scl, at(1, 10, 3))],
                vec![Pair::SourceNewer],
                State::SourceNewer,
            ),
            (
                "a block the folder lacks and a symbol the table lacks",
                source(SclSource, at(1, 10, 0), &["FC1", "FC9", "?\"Gone\""]),
                vec![block("FC1", Scl, at(1, 10, 3))],
                vec![Pair::InStep, Pair::Missing, Pair::Missing],
                State::BlockMissing,
            ),
            (
                "the source saved again before one block, another compiled since",
                source(SclSource, at(1, 12, 0), &["FC1", "FC2"]),
                vec![
                    block("FC1", Scl, at(1, 10, 0)),
                    block("FC2", Scl, at(1, 12, 1)),
                ],
                vec![Pair::SourceNewer, Pair::InStep],
                State::SourceNewer,
            ),
        ];
        for (what, src, blocks, want, state) in cases {
            let blocks = blocks.into_iter().map(|b| (b.name.clone(), b)).collect();
            let got = pairs(&src, &blocks);
            let only: Vec<Pair> = got.iter().map(|(_, p)| *p).collect();
            assert_eq!(only, want, "{what}");
            assert_eq!(source_state(&got), state, "{what}");
        }
    }

    #[test]
    fn block_states_by_their_sources() {
        let older = SourceFacts {
            name: "old".into(),
            ..source(SourceKind::Scl, at(1, 9, 0), &["FC1"])
        };
        let newer = SourceFacts {
            name: "new".into(),
            ..source(SourceKind::Scl, at(1, 10, 0), &["FC1"])
        };
        let fc = block("FC1", Language::Scl, at(1, 10, 1));
        let cases: Vec<BlockCase<'_>> = vec![
            (
                "one source",
                fc.clone(),
                vec![(&newer, Pair::SourceNewer)],
                State::SourceNewer,
            ),
            (
                "two",
                fc.clone(),
                vec![(&older, Pair::InStep), (&newer, Pair::InStep)],
                State::TwoSources(vec!["new".into(), "old".into()]),
            ),
            ("SCL without a source", fc.clone(), vec![], State::NoSource),
            (
                "STL without a source",
                block("OB1", Language::Stl, at(1, 1, 0)),
                vec![],
                State::NoSource,
            ),
            (
                "LAD",
                block("FB3", Language::Lad, at(1, 1, 0)),
                vec![],
                State::NoSourceNeeded,
            ),
            (
                "a DB",
                block("DB3", Language::Db, at(1, 1, 0)),
                vec![],
                State::NoSourceNeeded,
            ),
            (
                "a library block",
                BlockFacts {
                    library: true,
                    ..block("FC1", Language::Stl, at(1, 1, 0))
                },
                vec![],
                State::Library,
            ),
        ];
        for (what, b, definers, want) in cases {
            assert_eq!(block_state(&b, &definers), want, "{what}");
        }
    }

    #[test]
    fn states_fail_as_documented() {
        let cases = [
            (State::InStep, false),
            (State::NothingDefined, false),
            (State::NoSourceNeeded, false),
            (State::Library, false),
            (State::NoSource, true),
            (State::SourceNewer, true),
            (State::BlockNewer, true),
            (State::TwoSources(vec!["a".into()]), true),
            (State::BlockMissing, true),
        ];
        for (state, want) in cases {
            assert_eq!(state.fails(), want, "{state:?}");
        }
    }

    #[test]
    fn milliseconds_between_calendar_times() {
        assert_eq!(ms_between(at(1, 23, 0), at(2, 1, 0)), 2 * 3_600_000);
        assert_eq!(ms_between(at(2, 1, 0), at(1, 23, 0)), -2 * 3_600_000);
        assert_eq!(days_from_civil(1984, 1, 1), 5113);
    }
}
