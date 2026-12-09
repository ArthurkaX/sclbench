//! `sclbench project ...`: commands on a STEP 7 project folder.

pub mod addr;
pub mod blocks;
pub mod build;
pub mod call_sites;
pub mod callers;
pub mod chain;
pub mod context;
pub mod context_filter;
mod db_actuals;
mod db_layout;
pub(crate) mod db_names;
mod db_source;
mod declarations;
pub mod dump;
pub mod edit;
pub mod equivalence;
pub mod export;
mod fc_return;
pub mod folder_view;
pub mod folders;
pub mod globals;
pub mod grep;
pub(crate) mod instance_names;
pub(crate) mod interfaces;
mod known_blocks;
pub mod lift;
pub mod lift_check;
pub mod merge;
pub mod name_check;
pub mod name_counts;
pub mod names;
pub(crate) mod names_from;
mod ob_start;
pub mod offline_names;
pub mod platform;
mod program;
pub mod reconcile;
pub mod runs;
mod scl_members;
pub(crate) mod scl_names;
pub mod scope_variables;
mod set_values;
pub mod stl;
mod stl_calls;
mod stl_instance_inputs;
mod stl_members;
mod stl_staging;
mod struct_actuals;
mod subblocks;
mod symbol_overlap;
mod symbol_sdf;
mod udt_layout;
mod udt_shape;
mod udt_source;
mod udt_synth;
mod use_groups;
pub mod var_uses;
pub mod variables;
pub mod verify;
pub mod view;
pub mod vm;

use crate::exit::Failure;
use sclbench_s7p::{Block, Files, Project};
use std::{fmt::Display, path::Path, sync::Arc};

pub(crate) fn open(path: &Path) -> Result<Project, Failure> {
    let project = open_project(path).map_err(Failure::input)?;
    for folder in &project.folders {
        for problem in &folder.problems {
            eprintln!("warning: {problem}");
        }
    }
    Ok(project)
}

/// A STEP 7 project: its folder (or a file in it, the `.s7p`), or a
/// `.sclb` that keeps a copy of one.
pub fn open_project(path: &Path) -> Result<Project, String> {
    if !is_store(path) {
        return Project::open(path).map_err(|e| e.to_string());
    }
    let store = sclbench_db::Store::open(path).map_err(|e| e.to_string())?;
    let files = store
        .step7_files()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("{}: holds no STEP 7 project", path.display()))?;
    Project::from_files(Files::Stored {
        label: path.to_owned(),
        files: Arc::new(files),
    })
    .map_err(|e| e.to_string())
}

/// The accepted names of the program `folder` selects (the only live
/// one when `None`) when `path` is a `.sclb`.
fn program_names(
    path: &Path,
    project: &Project,
    folder: Option<&str>,
) -> Result<names::Names, Failure> {
    let mut programs = names::accepted(path).map_err(Failure::input)?;
    if programs.is_empty() {
        return Ok(names::Names::default());
    }
    let id = program_id(project, folder)?;
    Ok(programs.remove(&id).unwrap_or_default())
}

/// The id of the block folder `folder` names, or of the only live one.
fn program_id(project: &Project, folder: Option<&str>) -> Result<String, Failure> {
    let mut live = project.folders.iter().filter(|f| !f.deleted);
    match folder {
        Some(folder) => live
            .find(|f| {
                f.id.eq_ignore_ascii_case(&sclbench_s7p::normalize_folder_id(folder))
            })
            .map(|f| f.id.clone())
            .ok_or_else(|| Failure::input(format!("folder {folder} not found"))),
        None => match (live.next(), live.next()) {
            (Some(only), None) => Ok(only.id.clone()),
            (None, _) => Err(Failure::input("the project has no block folder")),
            (Some(_), Some(_)) => Err(Failure::input(
                "the project has several block folders: give --folder (see `project folders`)",
            )),
        },
    }
}

/// Whether `path` names a `.sclb` rather than a STEP 7 project.
pub fn is_store(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("sclb"))
}

/// The blocks of one folder, or of the whole project for `None`.
pub(crate) fn blocks_in(project: &Project, folder: Option<&str>) -> Result<Vec<Block>, Failure> {
    let blocks = project_blocks(project, folder)?;
    for block in &blocks {
        for problem in &block.problems {
            eprintln!("warning: {problem}");
        }
    }
    Ok(blocks)
}

/// The blocks of `folder`, those without a declaration text named from
/// `names_from`'s blocks: a folder of the project or another project
/// (see `names_from`).
fn named_blocks_in(
    project: &Project,
    folder: Option<&str>,
    names_from: Option<&str>,
) -> Result<Vec<Block>, Failure> {
    let mut blocks = blocks_in(project, folder)?;
    if let Some(spec) = names_from {
        let (donors, label) = names_from::donor_blocks(project, spec)?;
        let borrowed = names_from::borrow_names(&mut blocks, &donors);
        if borrowed > 0 {
            eprintln!("note: {borrowed} blocks named from {label}");
        }
    }
    Ok(blocks)
}

/// The blocks of `folder` without reporting their damaged fields, for
/// reading what other blocks borrow from them.
pub(crate) fn project_blocks(
    project: &Project,
    folder: Option<&str>,
) -> Result<Vec<Block>, Failure> {
    project.blocks(folder).map_err(display_failure)
}

/// The block named like `FC12`, case-insensitively.
fn find_block<'a>(blocks: &'a [Block], name: &str) -> Option<&'a Block> {
    blocks
        .iter()
        .find(|b| format!("{}{}", b.kind, b.number).eq_ignore_ascii_case(name))
}

pub(crate) fn display_failure(error: impl Display) -> Failure {
    Failure::input(error.to_string())
}
