//! `project sources --extract BLOCK --out FILE [--source NAME] [--mnemonics
//! english]`: the exact lines of a block in its AWL source (a slice of the
//! source), or that slice with German STL mnemonics translated to English.

use super::defined::{BlockSymbols, Named, defined, name_of};
use super::facts::{BlockFacts, SourceFacts, SourceKind, SourceTime};
use super::state::{self, Pair};
use super::{Options, Zone};
use crate::exit::Failure;
use crate::symbols::SymbolTable;
use sclbench_awl::{split_source, translate_german_stl};
use sclbench_s7p::{Block, BlockType, Project, S7Program};
use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

struct Found {
    source: String,
    extension: String,
    line_start: usize,
    line_end: usize,
    bytes: Vec<u8>,
    time: Option<SourceTime>,
    pair: Pair,
}

pub(in crate::project) fn run(
    project: &Project,
    path: &Path,
    folder: &str,
    name: &str,
    out: &Path,
    opts: &Options,
) -> Result<(), Failure> {
    if std::fs::symlink_metadata(out).is_ok() {
        return Err(Failure::input(format!(
            "{}: file already exists",
            out.display()
        )));
    }
    let mnemonics = opts.mnemonics.as_deref();
    if let Some(language) = mnemonics
        && !language.eq_ignore_ascii_case("english")
    {
        return Err(Failure::input(format!(
            "--mnemonics {language}: only english is supported"
        )));
    }
    let blocks = super::super::super::blocks_in(project, Some(folder))?;
    let block = super::super::super::find_block(&blocks, name)
        .ok_or_else(|| Failure::input(format!("{name}: no such block in folder {folder}")))?;
    let entry = format!("{}{}", block.kind, block.number);
    let found = find_sources(project, folder, &blocks, &entry, opts.zone)?;
    let one = match opts.source.as_deref() {
        Some(wanted) => choose_source(project, folder, wanted, &entry, &found)?,
        None => choose_without_source(project, path, folder, &blocks, block, &entry, &found)?,
    };
    if one.extension != "AWL" {
        return Err(Failure::input(format!(
            "source {} line {}: {} source: --extract reads AWL only",
            one.source, one.line_start, one.extension
        )));
    }
    if mnemonics.is_none() {
        return write_new(out, &one.bytes);
    }
    let translated = match translate_german_stl(&one.bytes) {
        Ok(translated) => translated,
        Err(errors) => {
            let reasons: Vec<String> = errors
                .iter()
                .map(|error| {
                    format!(
                        "source {} line {}: {}",
                        one.source,
                        one.line_start + error.line - 1,
                        error.message
                    )
                })
                .collect();
            return Err(Failure::input(reasons.join("\n")));
        }
    };
    write_new(out, &translated.bytes)?;
    outln!(
        "{}: {} statements changed",
        entry,
        translated.statements_changed
    )?;
    let mut pairs: Vec<(&String, &String, &usize)> = translated
        .pairs
        .iter()
        .map(|((from, to), count)| (from, to, count))
        .collect();
    pairs.sort_by(|a, b| {
        b.2.cmp(a.2)
            .then_with(|| a.0.cmp(b.0))
            .then_with(|| a.1.cmp(b.1))
    });
    for (from, to, count) in pairs {
        outln!("{from} -> {to} {count}")?;
    }
    Ok(())
}

/// STEP 7's object names are not case sensitive, as source names are
/// compared in `s7com::rules::same_name`.
fn same_source_name(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn choose_source<'a>(
    project: &Project,
    folder: &str,
    wanted: &str,
    entry: &str,
    found: &'a [Found],
) -> Result<&'a Found, Failure> {
    let named = named_sources(project, folder, wanted)?;
    if named.len() > 1 {
        return Err(ambiguous_source(wanted, entry, &named, found));
    }
    let matches: Vec<&Found> = found
        .iter()
        .filter(|one| same_source_name(&one.source, wanted))
        .collect();
    match matches.as_slice() {
        [] => Err(not_defining(wanted, entry, !named.is_empty(), found)),
        [one] => Ok(*one),
        many => {
            if same_line_ends(many) {
                Ok(many[0])
            } else {
                let places: Vec<String> = many
                    .iter()
                    .map(|one| format!("lines {}-{}", one.line_start, one.line_end))
                    .collect();
                Err(Failure::input(format!(
                    "source {wanted}: defines {entry} more than once ({})",
                    places.join("; ")
                )))
            }
        }
    }
}

fn choose_without_source<'a>(
    project: &Project,
    path: &Path,
    folder: &str,
    blocks: &[Block],
    block: &Block,
    entry: &str,
    found: &'a [Found],
) -> Result<&'a Found, Failure> {
    match found {
        [] => Err(Failure::input(format!("{entry}: no source defines it"))),
        [one] => Ok(one),
        many if same_line_ends_of(many) => {
            let names: Vec<&str> = many.iter().map(|one| one.source.as_str()).collect();
            eprintln!(
                "note: {entry}: sources {} agree on the text; extracting source {}",
                names.join(", "),
                many[0].source
            );
            Ok(&many[0])
        }
        many => {
            let slices: Vec<(bool, &[u8])> = many
                .iter()
                .map(|one| (one.extension == "SCL", one.bytes.as_slice()))
                .collect();
            let same =
                super::diff::slices_match_block(path, project, folder, blocks, block, &slices).ok();
            Err(Failure::input(refusal(entry, many, same.as_deref())))
        }
    }
}

fn same_line_ends(found: &[&Found]) -> bool {
    let first = normalized_line_ends(&found[0].bytes);
    found
        .iter()
        .skip(1)
        .all(|one| normalized_line_ends(&one.bytes) == first)
}

fn same_line_ends_of(found: &[Found]) -> bool {
    let refs: Vec<&Found> = found.iter().collect();
    same_line_ends(&refs)
}

/// `bytes` with CRLF and bare CR line ends written LF.
fn normalized_line_ends(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'\r' => {
                at += match bytes.get(at + 1) == Some(&b'\n') {
                    true => 2,
                    false => 1,
                };
                out.push(b'\n');
            }
            byte => {
                out.push(byte);
                at += 1;
            }
        }
    }
    out
}

fn source_time_text(time: Option<SourceTime>) -> String {
    match time {
        Some(time) => format!("{} {}", time.key(), time.at()),
        None => "no time".to_owned(),
    }
}

fn refusal(entry: &str, found: &[Found], same: Option<&[bool]>) -> String {
    let count = match found.len() {
        2 => "two".to_owned(),
        count => count.to_string(),
    };
    let mut lines = vec![format!("{entry}: {count} sources define it:")];
    for (index, one) in found.iter().enumerate() {
        let mut parts = vec![
            format!(
                "source {} lines {}-{}",
                one.source, one.line_start, one.line_end
            ),
            source_time_text(one.time),
            super::pair_key(one.pair).to_owned(),
        ];
        if let Some(same) = same.and_then(|flags| flags.get(index)) {
            parts.push(match same {
                true => "text same as the block".to_owned(),
                false => "text differs from the block".to_owned(),
            });
        }
        lines.push(format!("  {}", parts.join("; ")));
    }
    let names: Vec<&str> = found.iter().map(|one| one.source.as_str()).collect();
    lines.push(format!(
        "give --source NAME to choose one of: {}",
        names.join(", ")
    ));
    lines.join("\n")
}

fn defining_places(found: &[Found]) -> String {
    found
        .iter()
        .map(|one| {
            format!(
                "source {} lines {}-{}",
                one.source, one.line_start, one.line_end
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn not_defining(wanted: &str, entry: &str, known: bool, found: &[Found]) -> Failure {
    let mut message = match known {
        true => format!("source {wanted}: does not define {entry}"),
        false => format!("source {wanted}: no such source"),
    };
    if found.is_empty() {
        message.push_str(&format!("; {entry}: no source defines it"));
    } else {
        message.push_str(&format!(
            "; {entry} is defined by: {}",
            defining_places(found)
        ));
    }
    Failure::input(message)
}

fn ambiguous_source(wanted: &str, entry: &str, places: &[String], found: &[Found]) -> Failure {
    let count = match places.len() {
        2 => "two sources have".to_owned(),
        count => format!("{count} sources have"),
    };
    let mut message = format!(
        "--source {wanted}: {count} this name ({}); not guessing which one",
        places.join("; ")
    );
    if found.is_empty() {
        message.push_str(&format!("; {entry}: no source defines it"));
    } else {
        message.push_str(&format!(
            "; {entry} is defined by: {}",
            defining_places(found)
        ));
    }
    Failure::input(message)
}

fn program_label(program: &S7Program) -> String {
    let name = crate::text::stored_text(&program.name).trim().to_owned();
    let folder = program
        .blocks
        .clone()
        .unwrap_or_else(|| format!("{:08x}", program.id));
    match name.is_empty() {
        true => format!("program {} (folder {folder})", program.id),
        false => format!("program {name} (folder {folder})"),
    }
}

/// The sources called `name` (as the listing prints it) in the program of
/// `folder`, each by its program. Another program's source of that name (a
/// second CPU, a backup) is no candidate: the folder is chosen already.
fn named_sources(project: &Project, folder: &str, name: &str) -> Result<Vec<String>, Failure> {
    let mut out = Vec::new();
    let programs = project.programs();
    for program in (programs.iter()).filter(|p| p.blocks.as_deref() == Some(folder)) {
        let label = program_label(program);
        for source in project
            .sources(program)
            .map_err(super::super::super::display_failure)?
        {
            if same_source_name(&crate::text::stored_text(&source.name), name) {
                out.push(label.clone());
            }
        }
    }
    Ok(out)
}

fn find_sources(
    project: &Project,
    folder: &str,
    blocks: &[Block],
    entry: &str,
    zone: Zone,
) -> Result<Vec<Found>, Failure> {
    let programs = project.programs();
    let Some(program) = (programs.iter()).find(|p| p.blocks.as_deref() == Some(folder)) else {
        return Ok(Vec::new());
    };
    let block_map: BTreeMap<String, BlockFacts> = (blocks.iter())
        .filter(|b| !matches!(b.kind, BlockType::Sfc | BlockType::Sfb | BlockType::Vat))
        .map(BlockFacts::of)
        .map(|b| (b.name.clone(), b))
        .collect();
    let symbols = BlockSymbols::of(&SymbolTable::for_project(project));
    let mut out = Vec::new();
    for source in project
        .sources(program)
        .map_err(super::super::super::display_failure)?
    {
        let extension = source.extension();
        if extension != "AWL" && extension != "SCL" {
            continue;
        }
        let bytes = project
            .source_text(&source)
            .map_err(super::super::super::display_failure)?;
        let time = super::facts::source_time(&source, zone);
        let kind = match extension.as_str() {
            "SCL" => SourceKind::Scl,
            _ => SourceKind::Awl,
        };
        let source_facts = SourceFacts {
            name: crate::text::stored_text(&source.name),
            kind,
            time,
            defines: defined(&bytes, &symbols),
        };
        for unit in split_source(&bytes).units {
            let written = crate::text::text(&unit.identifier, "windows-1251");
            if name_of(unit.kind, written.trim(), &symbols) == Named::Block(entry.to_owned()) {
                let pair = state::pairs(&source_facts, &block_map)
                    .into_iter()
                    .find(|(name, _)| name == entry)
                    .map(|(_, pair)| pair)
                    .unwrap_or(Pair::Missing);
                out.push(Found {
                    source: source_facts.name.clone(),
                    extension: extension.clone(),
                    line_start: unit.line_start,
                    line_end: unit.line_end,
                    bytes: unit.source,
                    time,
                    pair,
                });
            }
        }
    }
    Ok(out)
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), Failure> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| Failure::input(format!("{}: {error}", path.display())))?;
    file.write_all(bytes)
        .map_err(|error| Failure::input(format!("{}: {error}", path.display())))
}
