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
use sclbench_s7p::{Block, BlockType, Language, Project};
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
    let mut differs = false;
    for source in &sources {
        let (a, b) = (normalized(source), normalized(&own));
        let ops = diff(&a, &b);
        let changed = ops.iter().filter(|op| !matches!(op, Op::Same(..))).count();
        outln!("--- {}", source.label)?;
        outln!("+++ {}", own.label)?;
        print_hunks(&ops, &a, &b)?;
        outln!(
            "{changed} line(s) apart of {} and {} after normalization",
            a.len(),
            b.len()
        )?;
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
    let own = normalized(&block_side(path, project, folder, blocks, block, symbolic)?);
    Ok(sides.iter().map(|s| normalized(s) == own).collect())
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
fn normalized(side: &Side) -> Vec<String> {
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
            _ => kept.push_str(piece),
        }
    }
    let lines = kept
        .lines()
        .map(canonical_line)
        .filter(|l| !l.is_empty() && !l.starts_with("TITLE ="));
    without_frame(lines)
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
}
