//! `sclbench project ...`: commands on a STEP 7 project folder.

pub mod build;
pub mod chain;
pub use self::edit::code_names;
pub mod context;
pub mod core;
pub mod db;
pub mod edit;
pub mod export;
pub mod names;
pub mod runs;
pub mod stl;
pub mod var_uses;
pub mod verify;
pub mod view;
pub mod vm;

// Old paths of the modules that stay public, and of the `pub(crate)` ones.
pub use self::context::{addr, context_filter, grep};
pub(crate) use self::core::interfaces;
pub use self::core::{blocks, dump, folders, platform};
pub use self::db::code::variables;
pub(crate) use self::db::db_names;
pub use self::db::lift;
pub use self::db::lift::check as lift_check;
pub use self::edit::restore;
pub(crate) use self::edit::scl_names;
pub(crate) use self::names::names_from;
pub use self::names::{globals, name_check, name_counts, offline_names, scope_variables};
pub use self::stl::{call_sites, callers};
pub use self::verify::{equivalence, merge, online, reconcile, sources, stamps};
pub use self::view::{folder_view, rendered};

use crate::exit::Failure;
use sclbench_s7p::{Block, Files, Project};
use std::{collections::BTreeMap, fmt::Display, path::Path, sync::Arc};

/// The failed-block mark `vm import` leaves in the project it fetched, a
/// copy of `import.json`: `verify` reads it to tell a restored block from
/// one its source built.
pub(crate) const IMPORT_MARK: &str = ".sclbench/import.json";

/// Loads each donor's UDT declaration texts in order, refusing missing or
/// duplicate donors.
pub(crate) fn donor_udts(
    project: &Project,
    specs: &[String],
) -> Result<Vec<std::collections::BTreeMap<u16, String>>, Failure> {
    Ok(load_donor_list(project, specs)?
        .into_iter()
        .map(|d| d.udts)
        .collect())
}

/// The donor project at `path` and the block folder `folder` picks in it:
/// a STEP 7 project folder or `.sclb`. A `.sclb` keeps an upload and may
/// keep an offline project beside it; `path:FOLDER` addresses the offline
/// project when it holds that folder, else the upload. Without a folder the
/// upload is the default, the offline project when there is no upload.
pub(crate) fn open_donor(path: &Path, folder: Option<&str>) -> Result<(Project, String), Failure> {
    if !is_store(path) {
        let donor = open(path)?;
        let id = program_id(&donor, folder)?;
        return Ok((donor, id));
    }
    let store = sclbench_db::Store::open(path).map_err(|e| Failure::input(e.to_string()))?;
    let upload = store
        .step7_files()
        .map_err(|e| Failure::input(e.to_string()))?;
    let offline = store
        .step7_offline_files()
        .map_err(|e| Failure::input(e.to_string()))?;
    let order = match folder {
        Some(_) => [offline, upload],
        None => [upload, offline],
    };
    let mut last = None;
    for files in order.into_iter().flatten() {
        let donor = Project::from_files(Files::Stored {
            label: path.to_owned(),
            files: Arc::new(files),
        })
        .map_err(|e| Failure::input(e.to_string()))?;
        match program_id(&donor, folder) {
            Ok(id) => return Ok((donor, id)),
            Err(error) => last = Some(error),
        }
    }
    Err(last
        .unwrap_or_else(|| Failure::input(format!("{}: holds no STEP 7 project", path.display()))))
}

/// The block version as STEP 7 shows it: stored as a decimal byte whose
/// nibbles are major and minor (`18` = 0x12 → `1.2`); anything that is not
/// a number stays as stored.
pub(in crate::project) fn display_version(bytes: &[u8]) -> String {
    let raw = String::from_utf8_lossy(bytes).trim().to_string();
    raw.parse::<u8>()
        .map(|value| format!("{}.{}", value >> 4, value & 0x0f))
        .unwrap_or(raw)
}

pub(crate) fn open(path: &Path) -> Result<Project, Failure> {
    let project = open_project(path).map_err(Failure::input)?;
    for folder in project.folders() {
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

/// The live S7 program names by their block folder id, from
/// `hrs/S7RESOFF.DBF` linked to the block folders through `hrs/linkhrs.lnk`
/// ([`Project::programs`]). A project without that table has none, and a
/// folder without a linked program keeps its own name.
pub(crate) fn s7_program_names(project: &Project) -> BTreeMap<String, String> {
    project
        .programs()
        .into_iter()
        .filter_map(|p| {
            let blocks = p.blocks?;
            let (encoding, body) = crate::text::encoding_of(&p.name);
            let (name, _, _) = encoding.decode(body);
            let name = name.trim().to_owned();
            (!name.is_empty()).then_some((blocks, name))
        })
        .collect()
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
/// Several live folders are no ambiguity when only one of them holds blocks:
/// STEP 7 keeps empty live folders beside the program the project uses.
fn program_id(project: &Project, folder: Option<&str>) -> Result<String, Failure> {
    let mut live = project.live_folders();
    match folder {
        Some(folder) => live
            .find(|f| {
                f.id.eq_ignore_ascii_case(&sclbench_s7p::normalize_folder_id(folder))
            })
            .map(|f| f.id.clone())
            .ok_or_else(|| Failure::input(format!("folder {folder} not found"))),
        None => {
            let live: Vec<_> = live.collect();
            match live.as_slice() {
                [] => Err(Failure::input("the project has no block folder")),
                [only] => Ok(only.id.clone()),
                _ => {
                    let mut with_blocks = Vec::new();
                    for f in &live {
                        if !project_blocks(project, Some(&f.id))?.is_empty() {
                            with_blocks.push(f.id.clone());
                            if with_blocks.len() > 1 {
                                break;
                            }
                        }
                    }
                    match with_blocks.as_slice() {
                        [only] => Ok(only.clone()),
                        _ => Err(Failure::input(
                            "the project has several block folders: give --folder (see `project folders`)",
                        )),
                    }
                }
            }
        }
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

/// [`named_blocks_in_used`] with the donation details, for the pair lines
/// `stl`, `lift` and `verify` print to stderr.
pub(crate) fn named_blocks_in_used(
    project: &Project,
    folder: Option<&str>,
    names_from: &[String],
) -> Result<(Vec<Block>, Option<NamedFrom>), Failure> {
    let mut blocks = blocks_in(project, folder)?;
    let applied = apply_names_from_used(project, &mut blocks, names_from)?;
    Ok((blocks, applied))
}

/// What `--names-from` gave the blocks: the labels of the donors and the
/// used moved pairs with the index of the donor that chose each.
pub(crate) struct NamedFrom {
    pub labels: Vec<String>,
    pub pairs: Vec<(names::offline_names::UsedPair, usize)>,
    /// The first donor's symbol table, for a view that shows both sides under one set of names.
    pub table: crate::symbols::SymbolTable,
    /// The first donor's blocks.
    pub blocks: Vec<Block>,
}

impl NamedFrom {
    /// Prints one line per used moved pair whose upload block passes
    /// `filter`, naming the donor that gave its names.
    pub fn print_pairs(&self, filter: impl Fn(&str) -> bool) {
        for (pair, di) in &self.pairs {
            if filter(&pair.block) {
                eprintln!("{}", pair.line(&self.labels[*di]));
            }
        }
    }
}

/// Loads donor specs in order, refusing a missing/unreadable donor or the
/// same resolved donor given twice.
pub(crate) fn load_donor_list(
    project: &Project,
    specs: &[String],
) -> Result<Vec<names::offline_names::Donors>, Failure> {
    let mut out = Vec::with_capacity(specs.len());
    let mut seen = std::collections::BTreeSet::new();
    for spec in specs {
        let donor = names::offline_names::donors(project, spec)?;
        if !seen.insert(donor.identity.clone()) {
            return Err(Failure::input(format!(
                "--names-from {spec}: same donor given twice ({})",
                donor.label
            )));
        }
        out.push(donor);
    }
    Ok(out)
}

/// [`named_blocks_in_used`] keeping the used moved pairs for pair lines.
/// The note still goes to stderr here; the pair lines are the caller's.
/// With one donor, output matches the single-donor format byte for byte.
pub(crate) fn apply_names_from_used(
    project: &Project,
    blocks: &mut [Block],
    names_from: &[String],
) -> Result<Option<NamedFrom>, Failure> {
    if names_from.is_empty() {
        return Ok(None);
    }
    let mut donors = load_donor_list(project, names_from)?;
    let labels: Vec<String> = donors.iter().map(|d| d.label.clone()).collect();
    let table = std::mem::take(&mut donors[0].table);
    let mut donor_blocks: Vec<Vec<Block>> = donors.into_iter().map(|d| d.blocks).collect();
    let borrowed = names_from::borrow_many_used(blocks, &donor_blocks);
    for (block, di, udt, owner) in &borrowed.notes {
        eprintln!(
            "note: {block} not named from {}: its UDT{udt} differs from {}'s",
            labels[*di], labels[*owner]
        );
    }
    for (count, label) in borrowed.counts.iter().zip(&labels) {
        if *count > 0 {
            eprintln!("note: {count} blocks named from {label}");
        }
    }
    Ok(Some(NamedFrom {
        labels,
        pairs: borrowed.pairs,
        table,
        blocks: donor_blocks.swap_remove(0),
    }))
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
