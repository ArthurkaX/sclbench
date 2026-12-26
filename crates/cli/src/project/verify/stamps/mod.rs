//! `sclbench project stamps`: STEP 7's time stamp conflicts of a program,
//! from the project's files alone: the blocks STEP 7 would show a conflict
//! for when they are opened, and which the user then opens and saves.

use super::super::{blocks_in, open, program_id};
use crate::exit::Failure;
pub use sclbench_stamps::{Conflict, Kind, Stamp, Stamps};
use std::path::Path;

pub struct Options {
    pub folder: Option<String>,
    pub json: bool,
}

pub fn run(project: &Path, opts: &Options) -> Result<(), Failure> {
    let proj = open(project)?;
    let folder = program_id(&proj, opts.folder.as_deref())?;
    let stamps = Stamps::of(&blocks_in(&proj, Some(&folder))?);
    if opts.json {
        let mut value = stamps.json();
        value["folder"] = serde_json::json!(folder);
        outln!("{value}")?;
    } else {
        for conflict in &stamps.conflicts {
            outln!("{}", conflict.line())?;
        }
        outln!("{}", stamps.summary())?;
    }
    match stamps.conflicts.is_empty() {
        true => Ok(()),
        false => Err(Failure::input_reported()),
    }
}
