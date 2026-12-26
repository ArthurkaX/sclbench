//! Temporary Standard Library swap and put-back for `SFB`/`SFC` upload stubs that lack an
//! offline ASCII type description (`write_build::patch`, `ops::import`, `sclb::first`).

use crate::desktop::selection::ProgramRef;
use crate::ops::Report;
use crate::progress::{self, Phase};
use crate::step7::{BlockFrom, Step7};
use crate::sync::{File, Key, SyncDir, is_symbols_key, split_key};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

mod interface_graph;

/// Outcome of putting an original block back from `original`.
pub(crate) enum PutBack {
    Restored,
    NotInOriginal,
    Failed(String),
}

/// Copies `block` from STEP 7's Standard Library into `program`.
pub(crate) fn copy_from_library(
    s7: &mut dyn Step7,
    program: &ProgramRef,
    block: &str,
    helper: &Path,
) -> Result<String, String> {
    s7.copy_block(program, block, None, helper)
}

/// Puts `block` back from `original` into `program`, distinguishing a block absent from
/// `original` (`BLOCK is not in ...`) from an actual copy failure.
pub(crate) fn put_back_from(
    s7: &mut dyn Step7,
    program: &ProgramRef,
    block: &str,
    original: &Path,
    helper: &Path,
) -> PutBack {
    match s7.copy_block(program, block, Some(original), helper) {
        Ok(_) => PutBack::Restored,
        Err(why) if why.starts_with(&format!("{block} is not in ")) => PutBack::NotInOriginal,
        Err(why) => PutBack::Failed(why),
    }
}

/// The blocks one compile needs swapped: the transitive closure of the source's names through
/// project block interfaces, intersected with the undeclared system blocks, or all of them with
/// the reason when anything is uncertain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Selection {
    pub blocks: Vec<String>,
    pub fallback: Option<String>,
}

pub(crate) fn fallback(undeclared: &[String], why: String) -> Selection {
    crate::ops::sclbench_exe::daemon_log(&format!("library swap: {why}"));
    Selection {
        blocks: undeclared.to_vec(),
        fallback: Some(why),
    }
}

/// The program's block symbols from the sync folder's `Symbols.sdf` (`view/<plc>/Symbols/Symbols.sdf`),
/// lower-case symbol -> block; a table that does not parse is an error, an absent one an empty map.
pub(crate) fn symbols_on_disk(
    files: &BTreeMap<Key, File>,
    plc: &str,
) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for (key, file) in files {
        if !is_symbols_key(key) || split_key(key).0 != plc {
            continue;
        }
        let rows =
            crate::symbols::parse(&file.text).map_err(|why| format!("{}: {why}", file.path))?;
        for row in rows {
            let address: String = row.address.split_whitespace().collect();
            if let Some(block) = crate::blocks::parse_any_block(&address) {
                out.insert(row.name.to_ascii_lowercase(), block);
            }
        }
    }
    Ok(out)
}

/// Selects the system blocks a compile of `sources` (texts of the sources this program compiles)
/// needs: their direct block names and symbols, the blocks they define, then the transitive
/// closure over project block interfaces (multi-instances, UDTs, DB bases), intersected with
/// `undeclared`. Any unreadable source or interface falls back to all `undeclared`, with the
/// reason.
pub(crate) fn select(
    undeclared: &[String],
    sources: &[String],
    symbols: &BTreeMap<String, String>,
    project: Option<&Path>,
    program: &ProgramRef,
) -> Selection {
    if undeclared.is_empty() {
        return Selection {
            blocks: Vec::new(),
            fallback: None,
        };
    }
    let mut initial = BTreeSet::new();
    let mut defined = BTreeSet::new();
    for (index, text) in sources.iter().enumerate() {
        let split = sclbench_awl::split_source(text.as_bytes());
        if let Some(d) = split.diagnostics.first() {
            return fallback(
                undeclared,
                format!(
                    "source {} of {} does not parse at line {}: {}",
                    index + 1,
                    program.name,
                    d.line,
                    d.message
                ),
            );
        }
        initial.extend(interface_graph::references(text, symbols));
        for block in crate::sources::resolve_defined_blocks(text, symbols) {
            defined.insert(block.clone());
            initial.insert(block);
        }
    }
    let Some(dir) = project else {
        return fallback(
            undeclared,
            format!("the folder of {} is not known", program.name),
        );
    };
    let graph = match interface_graph::project_refs(dir, program, symbols) {
        Ok(graph) => graph,
        Err(why) => {
            return fallback(
                undeclared,
                format!("interfaces of {} could not be read: {why}", program.name),
            );
        }
    };
    let targets: BTreeSet<&str> = undeclared.iter().map(String::as_str).collect();
    let mut seen = BTreeSet::new();
    let mut queue: VecDeque<String> = initial.into_iter().collect();
    while let Some(name) = queue.pop_front() {
        if !seen.insert(name.clone()) {
            continue;
        }
        let target_or_defined = targets.contains(name.as_str()) || defined.contains(&name);
        match graph.get(&name) {
            Some(Some(refs)) => {
                for block in refs {
                    if !seen.contains(block) {
                        queue.push_back(block.clone());
                    }
                }
            }
            Some(None) if target_or_defined => {}
            Some(None) => {
                return fallback(
                    undeclared,
                    format!(
                        "the interface of {name} in {} could not be read",
                        program.name
                    ),
                );
            }
            None if target_or_defined => {}
            None => {
                return fallback(
                    undeclared,
                    format!(
                        "{name}, named by a source or interface, is not in {} with an interface",
                        program.name
                    ),
                );
            }
        }
    }
    Selection {
        blocks: (undeclared.iter())
            .filter(|block| seen.contains(*block))
            .cloned()
            .collect(),
        fallback: None,
    }
}

/// Upload-stub `SFB`/`SFC` blocks temporarily replaced from the Standard Library for one
/// `ops::import` compile, together with the original folder they are put back from.
pub(crate) struct Swap {
    pub original: PathBuf,
    pub taken: Vec<String>,
    /// Why every undeclared block was taken, when the selection fell back.
    pub fallback: Option<String>,
}

impl Swap {
    /// Copies `blocks` from the Standard Library when non-empty, laying out `original` first so
    /// every taken block can go back afterwards even if compilation fails.
    pub(crate) fn prepare(
        s7: &mut dyn Step7,
        sync: &SyncDir,
        program: &ProgramRef,
        selection: &Selection,
        original: impl FnOnce() -> Result<PathBuf, String>,
    ) -> Result<Option<Self>, String> {
        let blocks = &selection.blocks;
        if blocks.is_empty() {
            return Ok(None);
        }
        let original = original().map_err(|why| {
            format!(
                "{} must be taken from the Standard Library for the compile and put back from the \
                 original; no original here: {why}",
                blocks.join(", ")
            )
        })?;
        let helper = sync.scratch("lib-swap");
        let _ = std::fs::create_dir_all(&helper);
        progress::step(Phase::Named("prepare"), None, blocks.len());
        let mut answers = match s7.copy_blocks(program, BlockFrom::Library, blocks, &helper) {
            Ok(answers) => answers.into_iter(),
            Err(why) => return Err(format!("{} COPY FAILED {why}", blocks.join(", "))),
        };
        let mut taken = Vec::new();
        let mut failed = Vec::new();
        for b in blocks {
            progress::item(b);
            match answers.next() {
                Some(Ok(_)) => taken.push(b.clone()),
                Some(Err(why)) if why.starts_with(&format!("{b} is not in ")) => {}
                Some(Err(why)) => failed.push(format!("{b} COPY FAILED {why}")),
                None => failed.push(format!("{b} COPY FAILED no answer from copy_blocks")),
            }
        }
        if !failed.is_empty() {
            let swap = Self {
                original,
                taken,
                fallback: selection.fallback.clone(),
            };
            let back = swap.put_back(s7, sync, program);
            let mut why = failed.join("; ");
            if !back.is_empty() {
                why += &format!("; rollback: {}", back.join("; "));
            }
            return Err(why);
        }
        Ok((!taken.is_empty()).then_some(Self {
            original,
            taken,
            fallback: selection.fallback.clone(),
        }))
    }

    /// Restores every block taken from the Standard Library back from `self.original`.
    pub(crate) fn put_back(
        self,
        s7: &mut dyn Step7,
        sync: &SyncDir,
        program: &ProgramRef,
    ) -> Vec<String> {
        if self.taken.is_empty() {
            return Vec::new();
        }
        let helper = sync.scratch("lib-put-back");
        let _ = std::fs::create_dir_all(&helper);
        progress::step(Phase::Named("put-back"), None, self.taken.len());
        let from = BlockFrom::Project {
            project: &self.original,
            program: &program.name,
            station: "",
            cpu: "",
        };
        let mut answers = match s7.copy_blocks(program, from, &self.taken, &helper) {
            Ok(answers) => answers.into_iter(),
            Err(why) => {
                return self
                    .taken
                    .iter()
                    .map(|b| format!("{b}: PUT BACK FAILED {why}"))
                    .collect();
            }
        };
        let mut failed = Vec::new();
        for (i, b) in self.taken.iter().enumerate() {
            progress::step(Phase::Named("put-back"), Some(i + 1), self.taken.len());
            progress::item(b);
            match answers.next() {
                Some(Ok(_)) => {}
                Some(Err(why)) if why.starts_with(&format!("{b} is not in ")) => {}
                Some(Err(why)) => failed.push(format!("{b}: PUT BACK FAILED {why}")),
                None => failed.push(format!("{b}: PUT BACK FAILED no answer from copy_blocks")),
            }
        }
        failed
    }
}

/// Appends the library swap + put-back summary to `r`'s item `k`.
pub(crate) fn report(
    r: &mut Report,
    k: &str,
    taken: &[String],
    back_errors: &[String],
    fallback: Option<&str>,
) {
    let Some(item) = r.items.iter_mut().rev().find(|i| i.key == k) else {
        return;
    };
    if !taken.is_empty() {
        item.note += &format!(
            "; {} taken from the Standard Library for the compile and put back",
            taken.join(", ")
        );
    }
    if let Some(why) = fallback {
        item.note += &format!("; fallback to every undeclared system block: {why}");
    }
    if !back_errors.is_empty() {
        item.note += &format!("; {}", back_errors.join("; "));
        item.outcome = "error";
    }
}
