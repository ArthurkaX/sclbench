//! The variables of an FC, FB or global DB, found in a project folder.

use super::super::{
    core::subblocks::code_subblock,
    db::code::program::Program,
    globals::symbols,
    interfaces::{declaration_texts, udt_texts_for_project},
    lift::formal_names,
    names::{Names, SYMBOLS},
    variables::{Scope, Variable, block_variables, db_variables},
};
use crate::exit::Failure;
use sclbench_s7p::{Block, BlockType};

/// Whether `b` is a block `vars` can list (an FC/FB with code, or a global
/// DB); an instance DB or a block without code is left out of a range.
pub fn has_declarations(b: &Block) -> bool {
    match b.kind {
        BlockType::Db => code_subblock(b)
            .and_then(|s| sclbench_mc7::db_origin(&s.interface))
            .is_some_and(|origin| origin.is_global()),
        BlockType::Fc | BlockType::Fb => code_subblock(b).is_some(),
        _ => false,
    }
}

/// The variables of FC or FB `block` (`FB105`) under `names`, in record
/// order.
pub fn variables(scope: &Scope, block: &str, names: &Names) -> Result<Vec<Variable>, Failure> {
    if block.trim().eq_ignore_ascii_case(SYMBOLS) {
        let symbols = symbols(scope, names)?;
        return Ok(symbols.into_iter().map(|s| s.variable).collect());
    }
    let blocks = super::super::blocks_in(&scope.project, Some(&scope.program))?;
    let b = super::super::find_block(&blocks, block)
        .ok_or_else(|| Failure::input(format!("{block}: no such block")))?;
    if b.kind == BlockType::Db {
        let origin = code_subblock(b).and_then(|s| sclbench_mc7::db_origin(&s.interface));
        match origin {
            Some(sclbench_mc7::DbOrigin::Fb(fb)) => {
                return Err(Failure::input(format!(
                    "{block} is an instance of FB{fb}: its members are named in FB{fb}"
                )));
            }
            Some(sclbench_mc7::DbOrigin::Sfb(sfb)) => {
                return Err(Failure::input(format!(
                    "{block} is an instance of SFB{sfb}: its members are the system block's parameters"
                )));
            }
            _ => {}
        }
    } else if !matches!(b.kind, BlockType::Fc | BlockType::Fb) {
        return Err(Failure::input(format!(
            "{block}: only the variables of FCs, FBs and global DBs are named"
        )));
    }
    let udts = udt_texts_for_project(&scope.project, Some(&scope.program), None)?;
    let texts = declaration_texts(&blocks, &udts);
    let found = match b.kind {
        BlockType::Db => db_variables(b, &texts, names),
        _ => {
            let program = Program::new(&blocks, &udts, &texts, names);
            block_variables(b, &udts, names, &formal_names(b, &program))
        }
    };
    found.ok_or_else(|| Failure::input(format!("{block}: no code")))
}
