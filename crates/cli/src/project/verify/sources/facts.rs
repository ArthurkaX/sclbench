//! What the project's files tell of a program's sources and blocks: each
//! source's kind, times and the blocks it defines, each block's language
//! and latest time stamp. Read from the tables alone, in milliseconds.

use super::defined::{BlockSymbols, Named, defined};
use crate::{exit::Failure, symbols::SymbolTable};
use sclbench_s7p::{Block, BlockType, FileTime, Language, Project, Source, Timestamp};

/// The language a source is written in, by its file's extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::project) enum SourceKind {
    Scl,
    Awl,
    /// Another kind of text (a symbol table export, a GRAPH or HiGraph
    /// source): no block of it is compared.
    Other,
}

impl SourceKind {
    fn of(source: &Source) -> Self {
        match source.extension().as_str() {
            "SCL" => Self::Scl,
            "AWL" => Self::Awl,
            _ => Self::Other,
        }
    }

    pub(in crate::project) fn key(self) -> &'static str {
        match self {
            Self::Scl => "SCL",
            Self::Awl => "AWL",
            Self::Other => "other",
        }
    }
}

/// When a source was last written, as the project keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::project) enum SourceTime {
    /// Saved in the editor (`RES03`), local time.
    Saved(Timestamp),
    /// Created and never saved since (`CRDATE`): kept in UTC, shown in this
    /// PC's time zone at that date, as block times are local to the PC that
    /// compiled them.
    Created(Timestamp),
}

impl SourceTime {
    pub(in crate::project) fn at(self) -> Timestamp {
        match self {
            Self::Saved(t) | Self::Created(t) => t,
        }
    }

    pub(in crate::project) fn key(self) -> &'static str {
        match self {
            Self::Saved(_) => "saved",
            Self::Created(_) => "created",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::project) struct SourceFacts {
    pub name: String,
    pub kind: SourceKind,
    pub time: Option<SourceTime>,
    pub defines: Vec<Named>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::project) struct BlockFacts {
    pub name: String,
    pub kind: BlockType,
    pub number: u32,
    pub language: Language,
    /// The latest code or interface time stamp of its subblocks.
    pub time: Option<Timestamp>,
    /// Its author is `SIMATIC`: a block of Siemens' libraries (the IEC
    /// functions, the system blocks' companions), never in a plant's sources.
    pub library: bool,
}

impl BlockFacts {
    pub(in crate::project) fn of(block: &Block) -> Self {
        let time = (block.subblocks.iter())
            .flat_map(|s| [s.code_timestamp(), s.interface_timestamp()])
            .flatten()
            .max();
        Self {
            name: format!("{}{}", block.kind, block.number),
            kind: block.kind,
            number: block.number,
            language: block.language,
            time,
            library: crate::text::stored_text(&block.author)
                .trim()
                .eq_ignore_ascii_case("SIMATIC"),
        }
    }
}

/// The clock a source's creation time (kept in UTC) is read on, to stand
/// beside block times, which are local to the PC that compiled them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    /// This PC's zone at that date (its summer or winter offset): right
    /// when STEP 7 runs here.
    Here,
    /// A fixed offset from UTC in minutes: the zone of the PC that wrote
    /// the project.
    Fixed(i32),
}

impl Zone {
    /// `utc` on this clock.
    fn local(self, utc: FileTime) -> Option<Timestamp> {
        let ms = utc.unix_ms();
        let minutes = match self {
            Self::Fixed(minutes) => minutes,
            Self::Here => {
                use chrono::{Local, TimeZone};
                match Local.timestamp_millis_opt(ms) {
                    chrono::LocalResult::Single(t) => t.offset().local_minus_utc() / 60,
                    _ => 0,
                }
            }
        };
        Timestamp::from_unix_ms(ms + i64::from(minutes) * 60_000)
    }

    /// The offset as `UTC+04:00`, for `Here` this PC's now.
    pub(in crate::project) fn label(self) -> String {
        let minutes = match self {
            Self::Fixed(minutes) => minutes,
            Self::Here => chrono::Local::now().offset().local_minus_utc() / 60,
        };
        let sign = if minutes < 0 { '-' } else { '+' };
        let m = minutes.unsigned_abs();
        format!("UTC{sign}{:02}:{:02}", m / 60, m % 60)
    }
}

/// `+3`, `-8`, `5:30`, `+05:30` as minutes east of UTC.
pub fn parse_offset(text: &str) -> Result<i32, String> {
    let bad = || format!("{text}: not an offset from UTC such as +3, -8 or +5:30");
    let t = text.trim();
    let (sign, rest) = match t.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, t.strip_prefix('+').unwrap_or(t)),
    };
    let (hours, minutes) = rest.split_once(':').unwrap_or((rest, "0"));
    let hours: i32 = hours.parse().map_err(|_| bad())?;
    let minutes: i32 = minutes.parse().map_err(|_| bad())?;
    if !(0..=14).contains(&hours) || !(0..60).contains(&minutes) {
        return Err(bad());
    }
    Ok(sign * (hours * 60 + minutes))
}

/// The source time `source` records: the later of the editor's last save
/// and its creation (a source made again keeps the old record's save).
pub(in crate::project) fn source_time(source: &Source, zone: Zone) -> Option<SourceTime> {
    let created = source.created.and_then(|utc| zone.local(utc));
    match (source.saved, created) {
        (Some(saved), Some(created)) if created > saved => Some(SourceTime::Created(created)),
        (Some(saved), _) => Some(SourceTime::Saved(saved)),
        (None, created) => created.map(SourceTime::Created),
    }
}

/// The sources of the program whose block folder is `folder`.
pub(in crate::project) fn sources_of(
    project: &Project,
    folder: &str,
    zone: Zone,
) -> Result<Vec<SourceFacts>, Failure> {
    let programs = project.programs();
    let Some(program) = (programs.iter()).find(|p| p.blocks.as_deref() == Some(folder)) else {
        return match programs.is_empty() {
            // an oracle run's copy: no program table, no source folder
            true => Ok(Vec::new()),
            false => Err(Failure::input(format!(
                "no S7 program of the project has the block folder {folder}"
            ))),
        };
    };
    let symbols = BlockSymbols::of(&SymbolTable::for_project(project));
    let mut out = Vec::new();
    for source in project
        .sources(program)
        .map_err(super::super::super::display_failure)?
    {
        let kind = SourceKind::of(&source);
        let defines = match kind {
            SourceKind::Other => Vec::new(),
            _ => {
                let text = project
                    .source_text(&source)
                    .map_err(super::super::super::display_failure)?;
                defined(&text, &symbols)
            }
        };
        out.push(SourceFacts {
            name: crate::text::stored_text(&source.name),
            kind,
            time: source_time(&source, zone),
            defines,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_from_utc() {
        let cases = [
            ("+3", Ok(180)),
            ("-8", Ok(-480)),
            ("5:30", Ok(330)),
            ("+05:30", Ok(330)),
            ("0", Ok(0)),
            ("-0:45", Ok(-45)),
            ("15", Err(())),
            ("3:60", Err(())),
            ("east", Err(())),
        ];
        for (text, want) in cases {
            assert_eq!(parse_offset(text).map_err(|_| ()), want, "{text}");
        }
    }

    #[test]
    fn a_creation_time_on_a_fixed_clock() {
        // 2024-10-08 10:20:30 UTC
        let utc = FileTime::from_words(-1_284_723_968, 31_136_107);
        let at = |minutes| {
            utc.and_then(|t| Zone::Fixed(minutes).local(t))
                .map(|t| t.to_string())
        };
        assert_eq!(at(0).as_deref(), Some("2024-10-08 10:20:30"));
        assert_eq!(at(-480).as_deref(), Some("2024-10-08 02:20:30"));
        assert_eq!(at(240).as_deref(), Some("2024-10-08 14:20:30"));
        assert_eq!(Zone::Fixed(-480).label(), "UTC-08:00");
        assert_eq!(Zone::Fixed(330).label(), "UTC+05:30");
    }
}
