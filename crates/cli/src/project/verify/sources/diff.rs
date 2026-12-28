//! `project sources --diff BLOCK`: a block's text in its source against the
//! block's own text, lifted SCL for a block compiled from SCL and decoded
//! STL (a DB's or UDT's source) otherwise, both normalized alike.
//!
//! Evidence, not a verdict: a lifted block names what the source named, but
//! spells expressions, constants and layout its own way, so a block in step
//! still shows lines apart; a statement in the block that is nowhere in the
//! source is what to look at.

use super::defined::{BlockSymbols, Named, name_of};
use crate::{exit::Failure, symbols::SymbolTable};
use sclbench_awl::{Comments, Kind, canonical_line, lexemes, split_source};
use sclbench_s7p::{Block, BlockType, Language, Project, SubblockKind};
use std::collections::BTreeMap;
use std::path::Path;

/// Lines of context around each change.
const CONTEXT: usize = 3;
/// The most cells of the diff's table (4 bytes each): two blocks of 5000
/// differing lines.
const MAX_CELLS: usize = 25_000_000;

/// One side of the diff: where its text is from and the text.
struct Side {
    label: String,
    text: String,
    /// Whether `(* *)` is a comment in it (SCL), not only `//` (STL).
    scl: bool,
}

pub(in crate::project) fn run(
    path: &Path,
    project: &Project,
    folder: &str,
    name: &str,
    ignore_missing_initials: bool,
) -> Result<(), Failure> {
    let blocks = super::super::super::blocks_in(project, Some(folder))?;
    let block = super::super::super::find_block(&blocks, name)
        .ok_or_else(|| Failure::input(format!("{name}: no such block in folder {folder}")))?;
    let entry = format!("{}{}", block.kind, block.number);
    let sources = source_sides(project, folder, &entry)?;
    if sources.is_empty() {
        return Err(Failure::input(format!("{entry}: no source defines it")));
    }
    let symbolic = sources.iter().any(|s| quotes_symbols(&s.text));
    let own = block_side(path, project, folder, &blocks, block, symbolic)?;
    let block_symbols = BlockSymbols::of(&SymbolTable::for_project(project));
    let dbs = DbInterfaces::of(&blocks);
    let own_lines = normalized_with_dbs(&own, Some(&block_symbols), &dbs);
    let mut differs = false;
    for source in &sources {
        let (a, source_only_initials) = source_lines_for_diff(
            normalized_with_dbs(source, Some(&block_symbols), &dbs),
            &own_lines,
            ignore_missing_initials,
            block.kind,
        );
        let ops = diff(&a, &own_lines);
        let changed = ops.iter().filter(|op| !matches!(op, Op::Same(..))).count();
        outln!("--- {}", source.label)?;
        outln!("+++ {}", own.label)?;
        print_hunks(&ops, &a, &own_lines)?;
        outln!(
            "{changed} line(s) apart of {} and {} after normalization",
            a.len(),
            own_lines.len()
        )?;
        if let Some(note) = initial_note(source_only_initials) {
            outln!("{note}")?;
        }
        differs |= changed > 0;
    }
    match differs {
        true => Err(Failure::input_reported()),
        false => Ok(()),
    }
}

/// Whether each source slice (its SCL flag and raw bytes) has the same
/// normalized text as `block`'s own text, by this comparison's rule.
pub(super) fn slices_match_block(
    path: &Path,
    project: &Project,
    folder: &str,
    blocks: &[Block],
    block: &Block,
    slices: &[(bool, &[u8])],
) -> Result<Vec<bool>, Failure> {
    let sides: Vec<Side> = slices
        .iter()
        .map(|(scl, bytes)| Side {
            label: String::new(),
            text: crate::text::stored_text(bytes),
            scl: *scl,
        })
        .collect();
    let symbolic = sides.iter().any(|s| quotes_symbols(&s.text));
    let own = block_side(path, project, folder, blocks, block, symbolic)?;
    let block_symbols = BlockSymbols::of(&SymbolTable::for_project(project));
    let dbs = DbInterfaces::of(blocks);
    Ok(sides
        .iter()
        .map(|s| slice_matches_block_text_dbs(s, &own, &block_symbols, &dbs))
        .collect())
}

/// Whether one source slice has the same normalized text as the block's own side by the
/// comparison's rule, without the take-only initial-value option.
#[cfg(test)]
fn slice_matches_block_text(slice: &Side, own: &Side, symbols: &BlockSymbols) -> bool {
    slice_matches_block_text_dbs(slice, own, symbols, &DbInterfaces::default())
}

fn slice_matches_block_text_dbs(
    slice: &Side,
    own: &Side,
    symbols: &BlockSymbols,
    dbs: &DbInterfaces,
) -> bool {
    normalized_with_dbs(slice, Some(symbols), dbs) == normalized_with_dbs(own, Some(symbols), dbs)
}

/// A source's normalized lines for `--diff`: declaration initial values are stripped only when
/// the caller asked for it, the block has none at all, and it is not a DB or UDT.
fn source_lines_for_diff(
    source: Vec<String>,
    block_lines: &[String],
    ignore_missing_initials: bool,
    kind: BlockType,
) -> (Vec<String>, usize) {
    if !ignore_missing_initials
        || matches!(kind, BlockType::Db | BlockType::Udt)
        || declaration_initial_count(block_lines) > 0
    {
        return (source, 0);
    }
    strip_declaration_initials(source)
}

fn initial_note(count: usize) -> Option<String> {
    (count > 0).then(|| format!("initial values of {count} members are in the source only"))
}

/// The text of block `entry` in each source of the program that defines it.
fn source_sides(project: &Project, folder: &str, entry: &str) -> Result<Vec<Side>, Failure> {
    let programs = project.programs();
    let Some(program) = (programs.iter()).find(|p| p.blocks.as_deref() == Some(folder)) else {
        return Ok(Vec::new());
    };
    let symbols = BlockSymbols::of(&SymbolTable::for_project(project));
    let mut out = Vec::new();
    for source in project
        .sources(program)
        .map_err(super::super::super::display_failure)?
    {
        let scl = source.extension() == "SCL";
        if !scl && source.extension() != "AWL" {
            continue;
        }
        let bytes = project
            .source_text(&source)
            .map_err(super::super::super::display_failure)?;
        for unit in split_source(&bytes).units {
            let written = crate::text::text(&unit.identifier, "windows-1251");
            if name_of(unit.kind, written.trim(), &symbols) == Named::Block(entry.to_owned()) {
                out.push(Side {
                    label: format!(
                        "source {} lines {}-{}",
                        crate::text::stored_text(&source.name),
                        unit.line_start,
                        unit.line_end
                    ),
                    text: crate::text::stored_text(&unit.source),
                    scl,
                });
            }
        }
    }
    Ok(out)
}

/// Whether the body of a source's block (past its header line) names an
/// operand by its symbol: the decoded side then spells operands so too.
fn quotes_symbols(text: &str) -> bool {
    let body = text.find('\n').map_or(0, |at| at + 1);
    lexemes(text.as_bytes(), Comments::All).any(|l| l.kind == Kind::Symbol && l.start >= body)
}

/// The block's own text: lifted for an OB, FC or FB in SCL, decoded else
/// (and when the lifter refuses it), its operands as symbols when
/// `symbolic`.
fn block_side(
    path: &Path,
    project: &Project,
    folder: &str,
    blocks: &[Block],
    block: &Block,
    symbolic: bool,
) -> Result<Side, Failure> {
    use super::super::super::{interfaces, lift, stl};
    use crate::project::db::code::program::Program;
    let udts = interfaces::udt_texts_for_project(project, Some(folder), None)?;
    let names = super::super::super::program_names(path, project, Some(folder))?;
    let entry = format!("{}{}", block.kind, block.number);
    let code = matches!(block.kind, BlockType::Ob | BlockType::Fc | BlockType::Fb);
    let mut label = format!("block {entry} (decoded)");
    if code && block.language == Language::Scl {
        let texts = interfaces::declaration_texts(blocks, &udts);
        let program = Program::new(blocks, &udts, &texts, &names);
        match lift::lift_ast(block, &program) {
            Ok(lifted) => {
                return Ok(Side {
                    label: format!("block {entry} (lifted SCL)"),
                    text: lifted.to_string(),
                    scl: true,
                });
            }
            Err(why) => label = format!("block {entry} (decoded STL, not lifted: {why})"),
        }
    }
    let symbols = match symbolic {
        true => SymbolTable::for_project(project),
        false => SymbolTable::default(),
    };
    let selection = stl::Selection::new(blocks, &udts, &symbols, &names);
    let annotations = stl::Annotations {
        offsets: false,
        registers: false,
        exact_reals: false,
        ignore_label_names: false,
        written_calls: true,
    };
    Ok(Side {
        label,
        text: stl::render(block, &selection, &annotations)?,
        scl: false,
    })
}

/// `side`'s lines in the spelling both sides share: comments gone, one
/// statement a line, code upper case with single blanks
/// ([`canonical_line`]), blank lines gone.
#[cfg(test)]
fn normalized(side: &Side) -> Vec<String> {
    normalized_with(side, None)
}

/// The members of the project's DB interfaces by number: `DBn.member` resolves to the byte,
/// bit and width the interface gives it (the positional names the decoder already uses).
#[derive(Default)]
struct DbInterfaces {
    members: BTreeMap<u32, Vec<sclbench_mc7::DbMember>>,
}

impl DbInterfaces {
    fn of(blocks: &[Block]) -> Self {
        let mut members = BTreeMap::new();
        for block in blocks.iter().filter(|b| b.kind == BlockType::Db) {
            let Some(sub) = block
                .subblocks
                .iter()
                .find(|s| s.kind == SubblockKind::DbData)
            else {
                continue;
            };
            let contents = sclbench_mc7::db_contents(&sub.interface, &[]);
            if !contents.members.is_empty() {
                members.insert(block.number, contents.members);
            }
        }
        Self { members }
    }

    fn resolve(&self, number: u32, member: &str) -> Option<(u16, u8, u32)> {
        let member = self
            .members
            .get(&number)?
            .iter()
            .find(|m| m.path.eq_ignore_ascii_case(member))?;
        let bits = if member.ty == sclbench_mc7::DataType::Bool {
            1
        } else {
            u32::try_from(member.size).ok()?.saturating_mul(8)
        };
        (bits > 0)
            .then(|| (u16::try_from(member.byte).ok(), member.bit, bits))
            .and_then(|(byte, bit, bits)| Some((byte?, bit, bits)))
    }
}

/// Normalization with the program's block symbols: a quoted block symbol the table knows is
/// written as its absolute block name, so `"SETDANNYE".X` and `DB201.X` are one operand. A
/// symbol the table lacks stays quoted, array bounds lose only their blanks, and block names
/// are spelled with one blank before their number (`FB 5`, `DB 201`, `SFB 4`, `UDT 3`).
#[cfg(test)]
fn normalized_with(side: &Side, symbols: Option<&BlockSymbols>) -> Vec<String> {
    normalized_with_dbs(side, symbols, &DbInterfaces::default())
}

fn normalized_with_dbs(
    side: &Side,
    symbols: Option<&BlockSymbols>,
    dbs: &DbInterfaces,
) -> Vec<String> {
    let comments = match side.scl {
        true => Comments::All,
        false => Comments::Line,
    };
    let bytes = side.text.as_bytes();
    let mut kept = String::new();
    for lexeme in lexemes(bytes, comments) {
        let piece = &side.text[lexeme.start..lexeme.end];
        match lexeme.kind {
            Kind::LineComment => {}
            // a comment may stand between two words: they stay apart
            Kind::BlockComment => kept.push(' '),
            // a statement or declaration a line, however the text lays them out
            Kind::Punct if piece == ";" => kept.push_str(";\n"),
            Kind::Symbol if symbols.is_some() => {
                let name = piece.trim_matches('"');
                match symbols.and_then(|table| table.block_of(name)) {
                    Some(block) => kept.push_str(block),
                    None => kept.push_str(piece),
                }
            }
            _ => kept.push_str(piece),
        }
    }
    let lines = kept
        .lines()
        .map(canonical_line)
        .map(|l| canonical_array_bounds(&l))
        .map(|l| canonical_block_names(&l))
        .map(|l| canonical_db_accesses(&l, dbs))
        .filter(|l| !l.is_empty() && !l.starts_with("TITLE ="));
    without_frame(lines)
}

/// Blanks inside array bounds do not count: `ARRAY [1 .. 20 ]` is `ARRAY [1..20]`.
/// String literals and quoted symbols are whole lexemes and keep their blanks.
fn canonical_array_bounds(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut depth = 0usize;
    for lexeme in lexemes(line.as_bytes(), Comments::Line) {
        let piece = &line[lexeme.start..lexeme.end];
        if lexeme.kind == Kind::Space && depth > 0 {
            continue;
        }
        match (lexeme.kind, piece) {
            (Kind::Punct, "[") => depth += 1,
            (Kind::Punct, "]") => depth = depth.saturating_sub(1),
            _ => {}
        }
        out.push_str(piece);
    }
    out
}

/// Block names in the one spelling both sides share: one blank between a block keyword and
/// its number (`FB 5`, `DB 201`, `SFB 4`, `UDT 3`, `FC`, `SFC`, `OB`). Outside literals and
/// quoted symbols; this comparison only.
fn canonical_block_names(line: &str) -> String {
    const KINDS: [&str; 7] = ["OB", "FB", "FC", "DB", "UDT", "SFB", "SFC"];
    let tokens: Vec<_> = lexemes(line.as_bytes(), Comments::Line).collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < tokens.len() {
        let token = tokens[i];
        let piece = &line[token.start..token.end];
        if token.kind == Kind::Word {
            if let Some((kind, number)) = attached_block(piece, &KINDS) {
                out.push_str(kind);
                out.push(' ');
                out.push_str(number);
                i += 1;
                continue;
            }
            if KINDS.contains(&piece) {
                let mut j = i + 1;
                while j < tokens.len() && tokens[j].kind == Kind::Space {
                    j += 1;
                }
                if let Some(next) = tokens.get(j)
                    && next.kind == Kind::Number
                {
                    let number = &line[next.start..next.end];
                    if number.bytes().all(|b| b.is_ascii_digit()) {
                        out.push_str(piece);
                        out.push(' ');
                        out.push_str(number);
                        i = j + 1;
                        continue;
                    }
                }
            }
        }
        out.push_str(piece);
        i += 1;
    }
    out
}

fn attached_block<'a>(word: &'a str, kinds: &[&str]) -> Option<(&'a str, &'a str)> {
    let at = word.find(|c: char| c.is_ascii_digit())?;
    let (kind, number) = word.split_at(at);
    (kinds.contains(&kind) && number.bytes().all(|b| b.is_ascii_digit())).then_some((kind, number))
}

/// `DBn.member` resolves through the project's DB interface to its byte, bit and width, and
/// `DBn.DBX...`/`DBB...`/`DBW...`/`DBD...` to the same form; an unresolved name or another
/// address or width stays as written and therefore differs.
fn canonical_db_accesses(line: &str, dbs: &DbInterfaces) -> String {
    let tokens: Vec<_> = lexemes(line.as_bytes(), Comments::Line).collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < tokens.len() {
        if let Some((next, replacement)) = db_access_at(line, &tokens, i, dbs) {
            out.push_str(&replacement);
            i = next;
            continue;
        }
        let token = tokens[i];
        out.push_str(&line[token.start..token.end]);
        i += 1;
    }
    out
}

fn skip_spaces(tokens: &[sclbench_awl::Lexeme], mut i: usize) -> usize {
    while tokens.get(i).is_some_and(|t| t.kind == Kind::Space) {
        i += 1;
    }
    i
}

fn db_access_at(
    line: &str,
    tokens: &[sclbench_awl::Lexeme],
    i: usize,
    dbs: &DbInterfaces,
) -> Option<(usize, String)> {
    let token = tokens.get(i)?;
    if token.kind != Kind::Word || &line[token.start..token.end] != "DB" {
        return None;
    }
    let number_token = tokens.get(skip_spaces(tokens, i + 1))?;
    if number_token.kind != Kind::Number {
        return None;
    }
    let number: u32 = line[number_token.start..number_token.end].parse().ok()?;
    let dot = skip_spaces(tokens, skip_spaces(tokens, i + 1) + 1);
    let dot_token = tokens.get(dot)?;
    if dot_token.kind != Kind::Punct || &line[dot_token.start..dot_token.end] != "." {
        return None;
    }
    let j = skip_spaces(tokens, dot + 1);
    let first = tokens.get(j)?;
    let piece = &line[first.start..first.end];
    if first.kind == Kind::Word {
        let upper = piece.to_ascii_uppercase();
        for (prefix, bits) in [("DBX", 1u32), ("DBB", 8), ("DBW", 16), ("DBD", 32)] {
            let Some(rest) = upper.strip_prefix(prefix) else {
                continue;
            };
            if !rest.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let (byte, after_byte) = if rest.is_empty() {
                let k = skip_spaces(tokens, j + 1);
                let number = tokens.get(k)?;
                if number.kind != Kind::Number {
                    continue;
                }
                (line[number.start..number.end].parse::<u16>().ok()?, k + 1)
            } else {
                (rest.parse::<u16>().ok()?, j + 1)
            };
            let mut bit = 0u8;
            let mut end = after_byte;
            if bits == 1 {
                let k = skip_spaces(tokens, end);
                let point = tokens.get(k)?;
                if point.kind != Kind::Punct || &line[point.start..point.end] != "." {
                    return None;
                }
                let k = skip_spaces(tokens, k + 1);
                let bit_token = tokens.get(k)?;
                if bit_token.kind != Kind::Number {
                    return None;
                }
                bit = line[bit_token.start..bit_token.end].parse().ok()?;
                if bit > 7 {
                    return None;
                }
                end = k + 1;
            }
            return Some((end, format!("DB{number}@{byte}.{bit}/{bits}")));
        }
    }
    if !matches!(first.kind, Kind::Word | Kind::Number) {
        return None;
    }
    let start = first.start;
    let mut end = first.end;
    let mut depth = 0usize;
    let mut k = j + 1;
    while let Some(token) = tokens.get(k) {
        let piece = &line[token.start..token.end];
        if token.kind == Kind::Space {
            if depth == 0 {
                break;
            }
            k += 1;
            continue;
        }
        if token.kind == Kind::Punct {
            match piece {
                "[" => depth += 1,
                "]" => {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                }
                "." => {}
                "," | "-" | "+" if depth > 0 => {}
                _ => break,
            }
        } else if !matches!(token.kind, Kind::Word | Kind::Number) {
            break;
        }
        end = token.end;
        k += 1;
    }
    if depth != 0 {
        return None;
    }
    let member = &line[start..end];
    let (byte, bit, bits) = dbs.resolve(number, member)?;
    Some((k, format!("DB{number}@{byte}.{bit}/{bits}")))
}

/// Whether `line` in a declaration section carries an initial value (`:=`) and where it
/// starts.
fn declaration_initial_pos(line: &str) -> Option<usize> {
    let at = line.find(":=")?;
    let before = &line[..at];
    let colon = before.rfind(':')?;
    let name = before[..colon].trim();
    let ty = before[colon + 1..].trim();
    (!name.is_empty() && !ty.is_empty()).then_some(at)
}

/// How one normalized line changes the declaration nesting depth: `VAR*`/`CONST`/`STRUCT`
/// open a level and `END_VAR`/`END_CONST`/`END_STRUCT` close one.
fn declaration_depth_change(line: &str) -> i32 {
    let mut change = 0;
    for lexeme in lexemes(line.as_bytes(), Comments::Line) {
        if lexeme.kind != Kind::Word {
            continue;
        }
        let word = &line[lexeme.start..lexeme.end];
        if word == "VAR" || word.starts_with("VAR_") || word == "CONST" || word == "STRUCT" {
            change += 1;
        } else if word == "END_VAR" || word == "END_CONST" || word == "END_STRUCT" {
            change -= 1;
        }
    }
    change
}

/// How many declaration members `lines` give an initial value (`:=`).
fn declaration_initial_count(lines: &[String]) -> usize {
    let mut depth: i32 = 0;
    let mut count = 0;
    for line in lines {
        let change = declaration_depth_change(line);
        if change != 0 {
            depth = (depth + change).max(0);
            continue;
        }
        if depth > 0 && declaration_initial_pos(line).is_some() {
            count += 1;
        }
    }
    count
}

/// Removes declaration initial values from a source when the block side has none at all,
/// counting the members whose source value is thus source-only.
fn strip_declaration_initials(lines: Vec<String>) -> (Vec<String>, usize) {
    let mut depth: i32 = 0;
    let mut count = 0;
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let change = declaration_depth_change(&line);
        if change != 0 {
            depth = (depth + change).max(0);
            out.push(line);
            continue;
        }
        match (depth > 0)
            .then(|| declaration_initial_pos(&line))
            .flatten()
        {
            Some(at) => {
                out.push(line[..at].trim_end().to_string());
                count += 1;
            }
            None => out.push(line),
        }
    }
    (out, count)
}

/// The lines without the block's frame, which decoded STL lacks: the header
/// up to the first declaration or code (the block's line, its attributes),
/// `BEGIN` and the `END_` of the block.
fn without_frame(lines: impl Iterator<Item = String>) -> Vec<String> {
    const BLOCKS: [&str; 5] = [
        "FUNCTION",
        "FUNCTION_BLOCK",
        "ORGANIZATION_BLOCK",
        "DATA_BLOCK",
        "TYPE",
    ];
    const ATTRIBUTES: [&str; 11] = [
        "TITLE",
        "AUTHOR",
        "FAMILY",
        "NAME",
        "VERSION",
        "KNOW_HOW_PROTECT",
        "CODE_VERSION1",
        "UNLINKED",
        "READ_ONLY",
        "NON_RETAIN",
        "STANDARD",
    ];
    let mut header = true;
    let mut out = Vec::new();
    for line in lines {
        let word = line.split([' ', ':', '=']).next().unwrap_or_default();
        header &= !(word.starts_with("VAR")
            || matches!(word, "STRUCT" | "BEGIN" | "NETWORK" | "CONST" | "LABEL"));
        let framing = header
            && (BLOCKS.contains(&word) || ATTRIBUTES.contains(&word) || line.starts_with('{'));
        let ends = word == "BEGIN" || BLOCKS.iter().any(|b| word == format!("END_{b}"));
        if !framing && !ends {
            out.push(line);
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    /// Line `a` of the first side is line `b` of the second.
    Same(usize, usize),
    Removed(usize),
    Added(usize),
}

/// A shortest line diff of `a` into `b` (longest common subsequence after
/// the common head and tail).
fn diff(a: &[String], b: &[String]) -> Vec<Op> {
    let head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let tail = (a[head..].iter().rev())
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (ma, mb) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    if ma.len().saturating_mul(mb.len()) > MAX_CELLS {
        // past the table's bound: the middle as removed, then added
        let mut ops: Vec<Op> = (0..head).map(|i| Op::Same(i, i)).collect();
        ops.extend((0..ma.len()).map(|i| Op::Removed(head + i)));
        ops.extend((0..mb.len()).map(|j| Op::Added(head + j)));
        let (ta, tb) = (a.len() - tail, b.len() - tail);
        ops.extend((0..tail).map(|k| Op::Same(ta + k, tb + k)));
        return ops;
    }
    // lcs[i][j]: the longest common subsequence of ma[i..] and mb[j..]
    let width = mb.len() + 1;
    let mut lcs = vec![0u32; (ma.len() + 1) * width];
    for i in (0..ma.len()).rev() {
        for j in (0..mb.len()).rev() {
            lcs[i * width + j] = match ma[i] == mb[j] {
                true => lcs[(i + 1) * width + j + 1] + 1,
                false => lcs[(i + 1) * width + j].max(lcs[i * width + j + 1]),
            };
        }
    }
    let mut ops: Vec<Op> = (0..head).map(|i| Op::Same(i, i)).collect();
    let (mut i, mut j) = (0, 0);
    while i < ma.len() || j < mb.len() {
        if i < ma.len() && j < mb.len() && ma[i] == mb[j] {
            ops.push(Op::Same(head + i, head + j));
            (i, j) = (i + 1, j + 1);
        } else if i < ma.len()
            && (j == mb.len() || lcs[(i + 1) * width + j] >= lcs[i * width + j + 1])
        {
            ops.push(Op::Removed(head + i));
            i += 1;
        } else {
            ops.push(Op::Added(head + j));
            j += 1;
        }
    }
    let (ta, tb) = (a.len() - tail, b.len() - tail);
    ops.extend((0..tail).map(|k| Op::Same(ta + k, tb + k)));
    ops
}

/// The changes of `ops` with [`CONTEXT`] same lines around each.
fn print_hunks(ops: &[Op], a: &[String], b: &[String]) -> Result<(), Failure> {
    let near = |at: usize| {
        let from = at.saturating_sub(CONTEXT);
        let to = (at + CONTEXT + 1).min(ops.len());
        ops[from..to].iter().any(|op| !matches!(op, Op::Same(..)))
    };
    let mut gap = false;
    for (at, op) in ops.iter().enumerate() {
        if !near(at) {
            gap = true;
            continue;
        }
        if gap {
            outln!("@@")?;
            gap = false;
        }
        match *op {
            Op::Same(i, _) => outln!(" {}", a[i])?,
            Op::Removed(i) => outln!("-{}", a[i])?,
            Op::Added(j) => outln!("+{}", b[j])?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_owned).collect()
    }

    /// Each case: both sides and the diff as `-`, `+`, ` ` marks.
    #[test]
    fn line_diffs() {
        let cases = [
            ("a\nb\nc", "a\nb\nc", "   "),
            ("a\nb\nc", "a\nx\nc", " -+ "),
            ("a\nb\nc", "a\nc", " - "),
            ("a\nc", "a\nb\nc", " + "),
            ("", "a", "+"),
            ("a\nb", "", "--"),
            ("x\na\nb\ny", "a\nb", "-  -"),
        ];
        for (a, b, want) in cases {
            let ops = diff(&lines(a), &lines(b));
            let got: String = (ops.iter())
                .map(|op| match op {
                    Op::Same(..) => ' ',
                    Op::Removed(_) => '-',
                    Op::Added(_) => '+',
                })
                .collect();
            assert_eq!(got, want, "{a:?} -> {b:?}");
        }
    }

    #[test]
    fn both_sides_drop_comments_blanks_and_case() {
        let scl = Side {
            label: String::new(),
            text: "FUNCTION FC1 : VOID\nTITLE = 'x'\nVERSION : '0.1'\nVAR_TEMP a : INT; b : INT; END_VAR\n(* a\n   comment *)\nBEGIN\n  x :=  y + 1; // note\n  s := 'a;b';\n\nEND_FUNCTION\n"
                .into(),
            scl: true,
        };
        assert_eq!(
            normalized(&scl),
            [
                "VAR_TEMP A : INT",
                "B : INT",
                "END_VAR",
                "X := Y + 1",
                "S := 'a;b'",
            ]
        );
        let stl = Side {
            label: String::new(),
            text: "NETWORK\nTITLE = first\n      L     #a; // load\n      T     MW    10\n(* not a comment in STL *)\n"
                .into(),
            scl: false,
        };
        assert_eq!(
            normalized(&stl),
            ["NETWORK", "L #A", "T MW 10", "(* NOT A COMMENT IN STL *)"]
        );
        // A stored network title differs without changing a statement.
        let titled = Side {
            label: String::new(),
            text: "NETWORK\nTITLE = first\n      L     #a; // load\n".into(),
            scl: false,
        };
        let other = Side {
            label: String::new(),
            text: "NETWORK\nTITLE = second\n      L     #a; // other\n".into(),
            scl: false,
        };
        assert_eq!(normalized(&titled), normalized(&other));
        // A declaration may still be named TITLE.
        let decl = Side {
            label: String::new(),
            text: "FUNCTION FC1 : VOID\nVAR_TEMP\n  Title : INT;\nEND_VAR\nBEGIN\n  L 1;\nEND_FUNCTION\n"
                .into(),
            scl: true,
        };
        assert_eq!(
            normalized(&decl),
            ["VAR_TEMP", "TITLE : INT", "END_VAR", "L 1"]
        );
        assert!(!quotes_symbols(
            "FUNCTION \"Pump\" : VOID\nBEGIN\n= M 1.0;\n"
        ));
        assert!(quotes_symbols("FUNCTION FC1 : VOID\nBEGIN\n= \"Run\";\n"));
        assert!(!quotes_symbols("FUNCTION FC1 : VOID\nBEGIN\n// \"Run\"\n"));
    }

    fn side(text: &str, scl: bool) -> Side {
        Side {
            label: String::new(),
            text: text.into(),
            scl,
        }
    }

    #[test]
    fn array_bound_blanks_do_not_count_but_different_bounds_do() {
        let source = side(
            "FUNCTION FC1 : VOID\nVAR_TEMP\n TEMP0 : ARRAY [1 .. 20 ] OF BYTE;\nEND_VAR\nBEGIN\nEND_FUNCTION\n",
            true,
        );
        let block = side(
            "FUNCTION FC1 : VOID\nVAR_TEMP\n TEMP0 : ARRAY [1..20] OF BYTE;\nEND_VAR\nBEGIN\nEND_FUNCTION\n",
            true,
        );
        let symbols = BlockSymbols::default();
        assert_eq!(
            normalized_with(&source, Some(&symbols)),
            normalized_with(&block, Some(&symbols))
        );
        assert!(slice_matches_block_text(&source, &block, &symbols));

        let other_bound = side(
            "FUNCTION FC1 : VOID\nVAR_TEMP\n TEMP0 : ARRAY [1 .. 21 ] OF BYTE;\nEND_VAR\nBEGIN\nEND_FUNCTION\n",
            true,
        );
        assert_ne!(
            normalized_with(&other_bound, Some(&symbols)),
            normalized_with(&block, Some(&symbols))
        );
        assert!(!slice_matches_block_text(&other_bound, &block, &symbols));

        let other_type = side(
            "FUNCTION FC1 : VOID\nVAR_TEMP\n TEMP0 : ARRAY [1..20] OF WORD;\nEND_VAR\nBEGIN\nEND_FUNCTION\n",
            true,
        );
        assert!(!slice_matches_block_text(&other_type, &block, &symbols));
        assert_eq!(
            canonical_array_bounds("S := 'a [ 1 .. 2 ] b'"),
            "S := 'a [ 1 .. 2 ] b'"
        );
    }

    #[test]
    fn a_known_block_symbol_equals_its_absolute_name_and_an_unknown_one_does_not() {
        let table = SymbolTable::of_rows([crate::symbols::TableRow {
            name: "SETDANNYE".into(),
            address: "DB 201".into(),
            data_type: "DB 201".into(),
            comment: String::new(),
        }]);
        let symbols = BlockSymbols::of(&table);
        assert_eq!(
            symbols.block_of("setdannye").map(String::as_str),
            Some("DB201")
        );
        let source = side("IO9 := \"SETDANNYE\".NASOS1;\n", false);
        let block = side("IO9 := DB201.NASOS1;\n", false);
        assert_eq!(
            normalized_with(&source, Some(&symbols)),
            normalized_with(&block, Some(&symbols))
        );
        assert!(slice_matches_block_text(&source, &block, &symbols));

        let unknown = side("IO9 := \"OTHER\".NASOS1;\n", false);
        assert_ne!(
            normalized_with(&unknown, Some(&symbols)),
            normalized_with(&block, Some(&symbols))
        );
        assert!(!slice_matches_block_text(&unknown, &block, &symbols));

        let other_member = side("IO9 := \"SETDANNYE\".NASOS2;\n", false);
        assert!(!slice_matches_block_text(&other_member, &block, &symbols));
        // Without the symbol table the spelling stays as written and differs.
        assert_ne!(normalized(&source), normalized(&block));
    }

    fn db_interface_block(number: u32, interface: Vec<u8>) -> Block {
        Block {
            problems: Vec::new(),
            id: String::new(),
            kind: BlockType::Db,
            number,
            language: Language::Stl,
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks: vec![sclbench_s7p::Subblock {
                attributes: 0,
                password: 0,
                kind: SubblockKind::DbData,
                instance_access: None,
                language: Language::Stl,
                lengths: [0, interface.len(), 0],
                local_data_length: 0,
                code: Vec::new(),
                interface,
                extra: Vec::new(),
                timestamp1: Vec::new(),
                timestamp2: Vec::new(),
                author: Vec::new(),
                family: Vec::new(),
                name: Vec::new(),
                version: Vec::new(),
            }],
        }
    }

    fn positional_interface_header(fb: u16, records: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0x0a, fb as u8, (fb >> 8) as u8];
        bytes.extend_from_slice(&(records.len() as u16).to_le_bytes());
        bytes.extend_from_slice(&[0, 0]);
        bytes.extend_from_slice(records);
        bytes
    }

    #[test]
    fn instance_db_member_names_equal_their_addresses_and_widths() {
        // DB 220: IN0..IN3 BOOL in byte 0; OUT4 BOOL starts the OUT area at byte 2.0.
        let out4 = positional_interface_header(220, &[1, 1, 1, 1, 1, 1, 1, 1, 1, 2]);
        // DB 226: IN0..IN9 INT (bytes 0..20), then IN10 DINT at byte 20.
        let mut records = [5, 1].repeat(10);
        records.extend_from_slice(&[7, 1]);
        let in10 = positional_interface_header(226, &records);
        let blocks = [db_interface_block(220, out4), db_interface_block(226, in10)];
        let dbs = DbInterfaces::of(&blocks);
        let symbols = BlockSymbols::default();
        let source = side("ESTRABOTA := DB 220.OUT4;\nT DB 226.IN10;\n", false);
        let block = side("ESTRABOTA := DB 220.DBX2.0;\nT DB 226.DBD20;\n", false);
        assert_eq!(
            normalized_with_dbs(&source, Some(&symbols), &dbs),
            normalized_with_dbs(&block, Some(&symbols), &dbs),
            "source {:?} block {:?}",
            normalized_with_dbs(&source, Some(&symbols), &dbs),
            normalized_with_dbs(&block, Some(&symbols), &dbs)
        );
        assert!(slice_matches_block_text_dbs(
            &source, &block, &symbols, &dbs
        ));

        // Another width or address stays a difference.
        let wrong_width = side("T DB 226.IN10;\n", false);
        let block_word = side("T DB 226.DBW20;\n", false);
        assert_ne!(
            normalized_with_dbs(&wrong_width, Some(&symbols), &dbs),
            normalized_with_dbs(&block_word, Some(&symbols), &dbs)
        );
        let wrong_address = side("ESTRABOTA := DB 220.OUT4;\n", false);
        let block_bit1 = side("ESTRABOTA := DB 220.DBX2.1;\n", false);
        assert_ne!(
            normalized_with_dbs(&wrong_address, Some(&symbols), &dbs),
            normalized_with_dbs(&block_bit1, Some(&symbols), &dbs)
        );
        let wrong_bool_width = side("ESTRABOTA := DB 220.OUT4;\n", false);
        let block_byte = side("ESTRABOTA := DB 220.DBB2;\n", false);
        assert_ne!(
            normalized_with_dbs(&wrong_bool_width, Some(&symbols), &dbs),
            normalized_with_dbs(&block_byte, Some(&symbols), &dbs)
        );

        // An unknown member or a DB the project does not hold does not resolve.
        let unknown = side("ESTRABOTA := DB 220.NOPE;\n", false);
        let known = side("ESTRABOTA := DB 220.DBX2.0;\n", false);
        assert_ne!(
            normalized_with_dbs(&unknown, Some(&symbols), &dbs),
            normalized_with_dbs(&known, Some(&symbols), &dbs)
        );
        let missing_db = side("T DB 999.OUT4;\n", false);
        let missing_address = side("T DB 999.DBD0;\n", false);
        assert_ne!(
            normalized_with_dbs(&missing_db, Some(&symbols), &dbs),
            normalized_with_dbs(&missing_address, Some(&symbols), &dbs)
        );
    }

    #[test]
    fn a_known_time_block_symbol_equals_the_spaced_block_name() {
        let table = SymbolTable::of_rows([crate::symbols::TableRow {
            name: "TON".into(),
            address: "SFB 4".into(),
            data_type: "SFB 4".into(),
            comment: String::new(),
        }]);
        let symbols = BlockSymbols::of(&table);
        assert_eq!(symbols.block_of("ton").map(String::as_str), Some("SFB4"));
        let source = side("STAT18 : \"TON\";\n", false);
        let block = side("STAT18 : SFB 4;\n", false);
        assert_eq!(
            normalized_with(&source, Some(&symbols)),
            normalized_with(&block, Some(&symbols)),
            "source {:?} block {:?}",
            normalized_with(&source, Some(&symbols)),
            normalized_with(&block, Some(&symbols))
        );
        // Quoted symbols and literals keep their own spelling.
        let literal = side("S := 'SFB 4';\n", false);
        let literal_other = side("S := 'SFB4';\n", false);
        assert_ne!(
            normalized_with(&literal, Some(&symbols)),
            normalized_with(&literal_other, Some(&symbols))
        );
    }

    #[test]
    fn source_only_initial_values_are_a_difference_for_slices() {
        let symbols = BlockSymbols::default();
        let block = side(
            "FUNCTION FC1 : VOID\nVAR_INPUT\n IN1 : INT;\n IN2 : REAL;\nEND_VAR\nBEGIN\n NOP 0;\nEND_FUNCTION\n",
            true,
        );
        let source = side(
            "FUNCTION FC1 : VOID\nVAR_INPUT\n IN1 : INT;\n IN2 : REAL := 1.000000E+01;\nEND_VAR\nBEGIN\n NOP 0;\nEND_FUNCTION\n",
            true,
        );
        assert!(!slice_matches_block_text(&source, &block, &symbols));
    }

    #[test]
    fn a_second_difference_beside_source_only_initials_stays_a_difference() {
        let symbols = BlockSymbols::default();
        let block = side(
            "FUNCTION FC1 : VOID\nVAR_INPUT\n IN1 : INT;\n IN2 : REAL;\nEND_VAR\nBEGIN\n NOP 0;\nEND_FUNCTION\n",
            true,
        );
        let source = side(
            "FUNCTION FC1 : VOID\nVAR_INPUT\n IN1 : INT;\n IN2 : REAL := 1.000000E+01;\nEND_VAR\nBEGIN\n SET;\nEND_FUNCTION\n",
            true,
        );
        let own = normalized_with(&block, Some(&symbols));
        let left = normalized_with(&source, Some(&symbols));
        let (stripped, count) = source_lines_for_diff(left, &own, true, BlockType::Fc);
        assert_eq!(count, 1);
        assert_ne!(stripped, own);
        assert_eq!(
            initial_note(count).as_deref(),
            Some("initial values of 1 members are in the source only")
        );
    }

    #[test]
    fn a_member_after_a_nested_struct_still_counts_as_an_initial_value() {
        let symbols = BlockSymbols::default();
        let block = side(
            "FUNCTION FC1 : VOID\nVAR\n S : STRUCT\n  A : INT;\n END_STRUCT;\n B : INT := 5;\nEND_VAR\nBEGIN\n NOP 0;\nEND_FUNCTION\n",
            true,
        );
        let own = normalized_with(&block, Some(&symbols));
        assert_eq!(declaration_initial_count(&own), 1, "{own:?}");
    }

    #[test]
    fn source_only_initial_values_are_ignored_only_with_the_take_option_and_never_for_db_or_udt() {
        let symbols = BlockSymbols::default();
        let block = side(
            "FUNCTION FC1 : VOID\nVAR_INPUT\n IN1 : INT;\n IN2 : REAL;\nEND_VAR\nBEGIN\n NOP 0;\nEND_FUNCTION\n",
            true,
        );
        let source = side(
            "FUNCTION FC1 : VOID\nVAR_INPUT\n IN1 : INT;\n IN2 : REAL := 1.000000E+01;\nEND_VAR\nBEGIN\n NOP 0;\nEND_FUNCTION\n",
            true,
        );
        let own = normalized_with(&block, Some(&symbols));
        assert_eq!(declaration_initial_count(&own), 0);
        let left = normalized_with(&source, Some(&symbols));
        // Off by default: a source that adds a value differs.
        let (kept, count) = source_lines_for_diff(left.clone(), &own, false, BlockType::Fc);
        assert_eq!(count, 0);
        assert_ne!(kept, own);
        // On for a code block with no value in the block: equal, counted.
        let (stripped, count) = source_lines_for_diff(left.clone(), &own, true, BlockType::Fc);
        assert_eq!(count, 1);
        assert_eq!(stripped, own);
        assert_eq!(
            initial_note(count).as_deref(),
            Some("initial values of 1 members are in the source only")
        );
        // Never for a DB or UDT.
        assert_eq!(
            source_lines_for_diff(left.clone(), &own, true, BlockType::Db).1,
            0
        );
        assert_eq!(
            source_lines_for_diff(left.clone(), &own, true, BlockType::Udt).1,
            0
        );

        let two = side(
            "FUNCTION FC1 : VOID\nVAR_INPUT\n IN1 : INT := 2;\n IN2 : REAL := 1.000000E+01;\nEND_VAR\nBEGIN\n NOP 0;\nEND_FUNCTION\n",
            true,
        );
        let (_, count) = source_lines_for_diff(
            normalized_with(&two, Some(&symbols)),
            &own,
            true,
            BlockType::Fc,
        );
        assert_eq!(count, 2);
        assert_eq!(
            initial_note(count).as_deref(),
            Some("initial values of 2 members are in the source only")
        );

        let block_with_value = side(
            "FUNCTION FC1 : VOID\nVAR_INPUT\n IN1 : INT := 3;\n IN2 : REAL;\nEND_VAR\nBEGIN\n NOP 0;\nEND_FUNCTION\n",
            true,
        );
        let source_with_value = side(
            "FUNCTION FC1 : VOID\nVAR_INPUT\n IN1 : INT := 3;\n IN2 : REAL := 1.000000E+01;\nEND_VAR\nBEGIN\n NOP 0;\nEND_FUNCTION\n",
            true,
        );
        let own_value = normalized_with(&block_with_value, Some(&symbols));
        assert!(declaration_initial_count(&own_value) > 0);
        assert!(!slice_matches_block_text(
            &source_with_value,
            &block_with_value,
            &symbols
        ));
        assert_eq!(
            source_lines_for_diff(
                normalized_with(&source_with_value, Some(&symbols)),
                &own_value,
                true,
                BlockType::Fc
            )
            .1,
            0
        );

        let different = side(
            "FUNCTION FC1 : VOID\nVAR_TEMP\n TEMP0 : ARRAY [1..20] OF WORD;\nEND_VAR\nBEGIN\nEND_FUNCTION\n",
            true,
        );
        let block_arrays = side(
            "FUNCTION FC1 : VOID\nVAR_TEMP\n TEMP0 : ARRAY [1..20] OF BYTE;\nEND_VAR\nBEGIN\nEND_FUNCTION\n",
            true,
        );
        assert!(!slice_matches_block_text(
            &different,
            &block_arrays,
            &symbols
        ));
    }
}
