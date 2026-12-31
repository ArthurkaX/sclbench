//! The steps of the chain that run here: the build and the verification.
//! [`Here`] calls the code of `sclbench build` and `sclbench verify`; the
//! chain's tests stand in for it, as a build needs a whole project.

use super::Outcome;
use crate::project::{build, equivalence};
use sclbench_db::Verdict;
use std::{fs, path::Path};

/// A build asked of the chain.
pub struct BuildAsk<'a> {
    pub store: &'a Path,
    pub out: &'a Path,
    pub folder: Option<&'a str>,
    pub proposed: bool,
    /// Write plain STL FCs and FBs as AWL sources.
    pub stl_sources: bool,
    /// Ignore the ledger's results for the STL sources.
    pub retry_stl_sources: bool,
    /// Where the build's report goes.
    pub report: &'a Path,
}

/// A verification asked of the chain: the original the store holds against
/// the imported project.
pub struct VerifyAsk<'a> {
    pub store: &'a Path,
    pub imported: &'a Path,
    pub folder: Option<&'a str>,
    /// Where `verify`'s output goes.
    pub report: &'a Path,
}

/// The local steps. An `Err` is a step that did not run to its end.
pub trait LocalSide {
    fn build(&mut self, ask: &BuildAsk<'_>) -> Result<Outcome, String>;
    fn verify(&mut self, ask: &VerifyAsk<'_>) -> Result<Outcome, String>;
}

/// The real build and verification.
pub struct Here;

impl LocalSide for Here {
    fn build(&mut self, ask: &BuildAsk<'_>) -> Result<Outcome, String> {
        let done = build::build(
            ask.store,
            &build::Ask {
                out: Some(ask.out),
                target: build::Target::Step7,
                folder: ask.folder,
                proposed: ask.proposed,
                patch: None,
                stl_sources: ask.stl_sources,
                retry_stl_sources: ask.retry_stl_sources,
                // a chain imports what it builds: a stale caller is a
                // decision for the user, by hand
                allow_stale_callers: false,
            },
        )
        .map_err(|f| f.message())?;
        write(ask.report, &(done.lines().join("\n") + "\n"))?;
        Ok(Outcome {
            verdict: Verdict::Ok,
            summary: done.summary().to_owned(),
            args: done.args().to_owned(),
            items: done.into_items(),
        })
    }

    fn verify(&mut self, ask: &VerifyAsk<'_>) -> Result<Outcome, String> {
        let compared = equivalence::compare(ask.store, ask.imported, ask.folder, None)
            .map_err(|f| f.message())?;
        write(ask.report, &compared.text())?;
        Ok(Outcome {
            verdict: compared.verdict(),
            summary: compared.summary(),
            // `folder=` names the program the report puts this run's badges on
            args: format!(
                "orig={} new={} folder={}",
                ask.store.display(),
                ask.imported.display(),
                compared.orig_folder
            ),
            items: compared.items(),
        })
    }
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}
