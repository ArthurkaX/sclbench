//! `sclbench project verify`: decode every block of a folder and compare it
//! with STEP 7's own AWL export of the same block (the oracle).
//!
//! The steps, one module each: [`load`] the oracle and the project blocks,
//! [`decode`] a block and render it as text, normalize both sides to
//! comparable lines ([`oracle`]), [`diff`] them, [`classify`] the
//! difference, and [`report`] the rows and totals.

pub mod accept;
mod classify;
mod decode;
mod diff;
pub mod equivalence;
mod load;
pub mod merge;
pub mod online;
mod oracle;
pub mod reconcile;
mod report;
pub mod sources;
pub mod stamps;

use super::core::subblocks::{editor_record, holds_code};
use crate::{exit::Failure, symbols::SymbolTable};
use load::Input;
use oracle::{decoded_lines, oracle_lines};
use report::{BlockRow, DifferingLine, Tally};
use sclbench_mc7::Blocks;
use sclbench_s7p::Block;
use std::{
    borrow::Cow,
    path::{Path, PathBuf},
};

pub struct Options {
    pub folder: String,
    pub oracle: PathBuf,
    pub json: bool,
    /// Report first-mismatch byte windows and oracle lines.
    pub explain: bool,
    /// Verify only blocks with this BLKLANG value.
    pub language: Option<u32>,
    /// Compare absolute operands, without project symbols.
    pub raw: bool,
    /// Borrow declaration names from folders with equal block interfaces.
    pub names_from: Vec<String>,
}

pub fn run(project: &Path, options: &Options) -> Result<(), Failure> {
    let p = super::open(project)?;
    let symbols = SymbolTable::for_project(&p);
    let input = load::load(&p, &symbols, options)?;
    // Symbol substitution belongs to the block text, not to one side of the
    // comparison: an absolute oracle and a symbolic oracle describe the same
    // operand, so symbolize the oracle exactly when the decoded side is
    // symbolized.
    let symbolizer = Symbolizer((!options.raw).then_some(&symbols));
    let mut tally = Tally::default();
    let rows = input
        .blocks
        .iter()
        .map(|block| verify_block(block, &input, &symbolizer, &mut tally))
        .collect::<Vec<_>>();
    report::print(&input, rows, tally, options)
}

/// Project symbols applied to text, or nothing with `--raw`.
struct Symbolizer<'a>(Option<&'a SymbolTable>);

impl Symbolizer<'_> {
    /// The project symbols with those saved with `b` under them.
    fn for_block(&self, b: &Block) -> BlockSymbolizer<'_> {
        BlockSymbolizer(self.0.map(|symbols| {
            let editor_symbols = editor_record(b)
                .map(|record| record.symbols)
                .unwrap_or_default();
            symbols.with_editor_symbols(&editor_symbols)
        }))
    }
}

struct BlockSymbolizer<'a>(Option<Cow<'a, SymbolTable>>);

impl BlockSymbolizer<'_> {
    /// The symbols decoded instructions are rendered with.
    fn global(&self) -> Option<sclbench_mc7::GlobalSymbols> {
        self.0.as_ref().map(|symbols| symbols.global())
    }

    /// The oracle read as the decoded side is shown: an oracle written
    /// with absolute DB addresses names the same members.
    fn apply_oracle(&self, text: String, blocks: &Blocks) -> String {
        match &self.0 {
            Some(symbols) => symbols.render(&symbols.name_db_addresses(&text, blocks)),
            None => text,
        }
    }
}

fn verify_block(b: &Block, input: &Input, symbolizer: &Symbolizer, tally: &mut Tally) -> BlockRow {
    let decoded = decode::decode(b, input);
    tally.count_unknowns(&decoded.instructions);
    let first_unknown = decoded.first_unknown(b.kind.as_str());
    if let Some(first) = &first_unknown {
        tally.count_first_unknown(&first.form);
    }
    let symbolizer = symbolizer.for_block(b);
    let rendered = decode::render(b, &decoded, input, symbolizer.global().as_ref());
    let reference = input.oracle.get(&decoded.key).map(String::as_str);
    let left = reference.map_or_else(Vec::new, |source| {
        oracle_lines(&symbolizer.apply_oracle(source.to_owned(), &input.known))
    });
    // A UDT is source text on both sides, so both go through the oracle's
    // reading (header skipped, END_ lines dropped).
    let right = if b.kind == sclbench_s7p::BlockType::Udt {
        oracle_lines(&rendered)
    } else {
        decoded_lines(&rendered)
    };
    let difference = diff::first_difference(&left, &right);
    let verdict = classify::classify(&classify::Sides {
        is_db: b.kind == sclbench_s7p::BlockType::Db,
        reference,
        interface: &decoded.interface,
        left: &left,
        right: &right,
        difference,
    });
    if holds_code(b)
        && verdict.status == classify::Status::Different
        && let Some(line_index) = difference
        && let Some(code) = decoded.code
    {
        tally.add_mismatch(diff::mismatch_evidence(&decoded, code, line_index, &left));
    }
    BlockRow {
        unknown_instructions: decoded.unknown_count(),
        coverage_faults: decoded.coverage_faults.iter().map(|&f| f.into()).collect(),
        block: decoded.key,
        status: verdict.status,
        class: verdict.class,
        first_unknown,
        first_differing_line: difference.map(|i| DifferingLine {
            line: i + 1,
            oracle: left.get(i).cloned(),
            decoded: right.get(i).cloned(),
        }),
        oracle_lines: left,
        decoded_lines: right,
    }
}
