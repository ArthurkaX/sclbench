//! Step 1: the oracle units and the project blocks with everything the
//! decoder needs about them.

use super::{
    Options,
    oracle::{ORACLE_ENCODING, read_oracle, units_by_key},
};
use crate::{
    exit::Failure,
    project::{
        core::subblocks::code_subblock,
        db::known_blocks::known_blocks,
        interfaces::{declaration_texts, udt_texts_for_project_many},
        named_blocks_in_used,
    },
    symbols::SymbolTable,
    text::print_diagnostics,
};
use sclbench_awl::Diagnostic;
use sclbench_mc7::Blocks;
use sclbench_s7p::{Block, Project};
use std::collections::BTreeMap;

pub struct Input {
    /// Number of units in the oracle export.
    pub oracle_units: usize,
    /// Oracle unit texts by block key.
    pub oracle: BTreeMap<String, String>,
    /// What kept the oracle's files from being read whole, by file.
    pub oracle_diagnostics: Vec<(String, Vec<Diagnostic>)>,
    /// The blocks to verify, smallest code first.
    pub blocks: Vec<Block>,
    /// UDT texts for code interfaces (own folder and `--names-from`).
    pub udt_texts: BTreeMap<u16, String>,
    pub known: Blocks,
    /// Declaration texts that name DB values, keyed `FB7`, `UDT5`.
    pub interface_texts: BTreeMap<String, String>,
    /// What numbers the members of nested instances: the FBs' stamps.
    pub instances: crate::project::core::naming::InstanceNames,
}

pub fn load(project: &Project, symbols: &SymbolTable, options: &Options) -> Result<Input, Failure> {
    let files = read_oracle(&options.oracle)
        .map_err(|e| Failure::input(format!("{}: {e}", options.oracle.display())))?;
    // Warned, not refused: STEP 7 writes each block of its export whole, so
    // a block cut short is the oracle's own damage; the block is compared
    // as it stands (its END_ line is no statement, oracle_lines drops it),
    // and one that differs shows so in its row.
    let oracle_diagnostics = (files.iter())
        .filter(|f| !f.split.diagnostics.is_empty())
        .map(|f| (f.path.display().to_string(), f.split.diagnostics.clone()))
        .collect::<Vec<_>>();
    for (file, diagnostics) in &oracle_diagnostics {
        print_diagnostics(file, diagnostics, ORACLE_ENCODING);
    }
    let (mut blocks, applied) =
        named_blocks_in_used(project, Some(&options.folder), &options.names_from)?;
    if let Some(applied) = &applied {
        let keep = options.language.map(|language| {
            blocks
                .iter()
                .filter(|block| block.language.code() == language)
                .map(|block| format!("{}{}", block.kind, block.number))
                .collect::<Vec<_>>()
        });
        applied.print_pairs(|name| {
            keep.as_ref()
                .is_none_or(|keys| keys.iter().any(|key| key.eq_ignore_ascii_case(name)))
        });
    }
    let udts = udt_texts_for_project_many(project, Some(&options.folder), &options.names_from)?;
    let interface_texts = declaration_texts(&blocks, &udts);
    // Calls from a language-filtered sweep may target blocks in
    // another language, so resolve interfaces before filtering.
    let known = known_blocks(
        &blocks,
        &udts,
        &interface_texts,
        &crate::project::core::naming::NONE,
    );
    let instances = crate::project::core::naming::InstanceNames::with_stamps(&blocks);
    if let Some(language) = options.language {
        blocks.retain(|b| b.language.code() == language);
    }
    blocks.sort_by_key(|b| code_subblock(b).map_or(0, |s| s.code.len()));
    Ok(Input {
        oracle_units: files.iter().map(|f| f.split.units.len()).sum(),
        oracle: units_by_key(files.iter().flat_map(|f| &f.split.units), symbols),
        oracle_diagnostics,
        blocks,
        udt_texts: udts,
        known,
        interface_texts,
        instances,
    })
}
