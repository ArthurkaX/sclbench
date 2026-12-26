//! 1 Disk -> STEP 7 of a source whose changed blocks call copied blocks that hold no declaration
//! (an upload's): SCL naming such a block does not compile ("Function not defined"), so the
//! `.sclb` says which of them a patch would compile first (`edit --check`'s `generate_first`).
//! They are compiled from the source STEP 7 generates for them, the changed blocks compile
//! against them, and the original of each goes back from the project laid out of the `.sclb`,
//! whether the compile worked, failed or was rolled back: its bytes and time stamps end as before
//! (`write_build::patch`'s `generate` lines and put-back, here without a build).

use super::Needs;
use crate::desktop::selection::ProgramRef;
use crate::ops::Report;
use crate::ops::import_build;
use crate::ops::import_build::generated::{self, Prepared};
use crate::progress::{self, Phase};
use crate::step7::Step7;
use crate::sync::SyncDir;
use std::path::{Path, PathBuf};

/// What an item's changed blocks need before they compile, and where the originals are.
pub struct First {
    needs: Needs,
    original: Result<PathBuf, String>,
}

impl First {
    /// `None`: nothing to generate first, the item is written as it was.
    pub fn of(needs: Needs, original: impl FnOnce() -> Result<PathBuf, String>) -> Option<First> {
        (!needs.is_empty()).then(|| First {
            original: original(),
            needs,
        })
    }

    /// Why the item is refused before anything is written: no original to put the blocks back
    /// from.
    pub fn refusal(&self) -> Option<String> {
        let why = self.original.as_ref().err()?;
        Some(format!(
            "{} needs {} declared, generated first and put back from the original; no original \
             here: {why}",
            self.needs.blocks.join(", "),
            self.needs.generate_first.join(", ")
        ))
    }
}

/// The blocks compiled from their generated source, and what the others said.
pub struct Made {
    compiled: Vec<String>,
    failed: Vec<String>,
}

/// The `generate_first` blocks compiled, in the order given (an FB after the FBs it holds).
/// One `GenerateSource` call asks for all, before any compile, as an import does.
pub fn generate(s7: &mut dyn Step7, sync: &SyncDir, program: &ProgramRef, first: &First) -> Made {
    let dir = sync.scratch("generate-first");
    let helper = sync.scratch("generate-first-log");
    let _ = std::fs::create_dir_all(&helper);
    let blocks = &first.needs.generate_first;
    progress::step(Phase::Generate, None, blocks.len());
    let scl = import_build::scl_blocks(s7, program, &helper);
    let put_back: std::collections::BTreeSet<String> = first
        .original
        .as_ref()
        .map(|o| generated::held_by(s7, program, o, &helper))
        .unwrap_or_default();
    // the folder's build keeps the declarations STEP 7's text lacks (a know-how protected IEC
    // function, holdout D: FC8); without it STEP 7's text alone
    let plc_dir = (first.needs.declarations.clone()).unwrap_or_else(|| dir.join("plc"));
    let prepared = generated::prepare(
        s7,
        program,
        blocks,
        &scl,
        &put_back,
        &plc_dir,
        &dir.join("src"),
    );
    let mut made = Made {
        compiled: Vec::new(),
        failed: Vec::new(),
    };
    for (i, p) in prepared.iter().enumerate() {
        progress::step(Phase::Named("generated"), Some(i + 1), prepared.len());
        progress::item(&p.block);
        match compile_one(s7, program, p, &plc_dir, &helper) {
            Ok(()) => made.compiled.push(p.block.clone()),
            Err(why) => made.failed.push(format!("{} ({why})", p.block)),
        }
    }
    made
}

fn compile_one(
    s7: &mut dyn Step7,
    program: &ProgramRef,
    p: &Prepared,
    plc_dir: &Path,
    helper: &Path,
) -> Result<(), String> {
    let (done, ok) = generated::compile(s7, program, p, plc_dir, helper);
    match ok {
        true => Ok(()),
        false => Err(done.note),
    }
}

/// The original of each block compiled from its generated source, and of the instance DBs that go
/// with them, back over it. A block the original lacks stays as generated (its answer is `BLOCK
/// is not in FROM`, as in a patch). Each failure is a line `BLOCK: PUT BACK FAILED why`.
pub fn put_back(
    s7: &mut dyn Step7,
    sync: &SyncDir,
    program: &ProgramRef,
    first: &First,
    made: &Made,
) -> Vec<String> {
    let Ok(original) = &first.original else {
        return Vec::new();
    };
    let helper = sync.scratch("put-back");
    let _ = std::fs::create_dir_all(&helper);
    let blocks: Vec<&String> = (made.compiled.iter())
        .chain(&first.needs.with_them)
        .collect();
    let mut failed = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        progress::step(Phase::Named("put-back"), Some(i + 1), blocks.len());
        progress::item(b);
        if let super::library::PutBack::Failed(why) =
            super::library::put_back_from(s7, program, b, original, &helper)
        {
            failed.push(format!("{b}: PUT BACK FAILED {why}"));
        }
    }
    failed
}

/// Puts the blocks callers of another source needed back after they compiled, and says it:
/// the note's part and whether a put back failed.
pub fn put_back_callers(
    s7: &mut dyn Step7,
    sync: &SyncDir,
    program: &ProgramRef,
    first: &First,
    made: &Made,
) -> (String, bool) {
    let back = put_back(s7, sync, program, first, made);
    let mut note = String::new();
    if !made.compiled.is_empty() {
        note += &format!(
            "; {} generated first for callers and put back",
            made.compiled.join(", ")
        );
    }
    if !made.failed.is_empty() {
        note += &format!("; callers not generated first: {}", made.failed.join("; "));
    }
    if !back.is_empty() {
        note += &format!("; {}", back.join("; "));
    }
    (note, !back.is_empty())
}

/// What happened to the blocks, said in the item's own line; a put back that failed makes the
/// item an error, so the user sees it.
pub fn report(r: &mut Report, k: &str, made: &Made, back: &[String]) {
    let Some(item) = r.items.iter_mut().rev().find(|i| i.key == k) else {
        return;
    };
    if !made.compiled.is_empty() {
        item.note += &format!(
            "; {} generated first and put back",
            made.compiled.join(", ")
        );
    }
    if !made.failed.is_empty() {
        item.note += &format!("; not generated first: {}", made.failed.join("; "));
    }
    if !back.is_empty() {
        item.note += &format!("; {}", back.join("; "));
        item.outcome = "error";
    }
}
