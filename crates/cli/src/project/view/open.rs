//! Opening a project and the inventory of each program: its blocks in the
//! order of the tree.

use super::{BlockEntry, ProgramView, ProjectView};
#[cfg(test)]
use crate::project::core::naming::Names;
#[cfg(test)]
use crate::project::interfaces::udt_declaration_texts;
use crate::project::interfaces::{declaration_texts, udt_texts_for_project};
use crate::{symbols::SymbolTable, text::text};
use sclbench_s7p::Block;
use std::{collections::BTreeSet, path::Path};

impl ProjectView {
    /// Opens the project: every live block folder and its blocks, nothing
    /// lifted yet.
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::open_as(path, None)
    }

    /// Opens the project under the accepted names among the ids `only`,
    /// when given: as it rendered when those were the accepted ones.
    pub fn open_as(path: &Path, only: Option<&BTreeSet<i64>>) -> Result<Self, String> {
        let project = crate::project::open_project(path)?;
        let symbols = SymbolTable::for_project(&project);
        let mut names = crate::project::names::accepted_among(path, only)?;
        let mut programs = Vec::new();
        for folder in project.live_folders() {
            let blocks = project
                .blocks(Some(&folder.id))
                .map_err(|e| e.to_string())?;
            let udts =
                udt_texts_for_project(&project, Some(&folder.id), None).map_err(|e| e.message())?;
            programs.push(ProgramView {
                id: folder.id.clone(),
                name: text(&folder.name, "windows-1251").trim().to_owned(),
                entries: entries(&blocks),
                texts: declaration_texts(&blocks, &udts),
                blocks,
                udts,
                symbols: symbols.clone(),
                names: names.remove(&folder.id).unwrap_or_default(),
                synthesis: Default::default(),
                added_symbols: Default::default(),
            });
        }
        Ok(ProjectView {
            root: project.root,
            path: path.to_owned(),
            programs,
            preview: only.is_some(),
            refused: Vec::new(),
        })
    }
}

/// The blocks in the order of the tree: by type, then number.
fn entries(blocks: &[Block]) -> Vec<BlockEntry> {
    let mut entries: Vec<BlockEntry> = blocks
        .iter()
        .map(|b| BlockEntry {
            name: format!("{}{}", b.kind, b.number),
            kind: b.kind,
            number: b.number,
            language: b.language,
        })
        .collect();
    entries.sort_by_key(|e| (e.kind.to_string(), e.number));
    entries
}

/// The folder's id and its blocks.
impl ProgramView {
    /// The block folder's id (`00000001`).
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Whether `folder` is this program's id, as a user types it.
    pub fn is_folder(&self, folder: &str) -> bool {
        self.id.eq_ignore_ascii_case(folder)
    }

    /// The blocks in the order of the tree: by type, then number.
    pub fn entries(&self) -> impl Iterator<Item = &BlockEntry> + Clone {
        self.entries.iter()
    }

    /// The block at `index` of [`Self::entries`]; panics past the last.
    pub fn entry_at(&self, index: usize) -> &BlockEntry {
        &self.entries[index]
    }

    /// The block called `name`, as written (`FB10`).
    pub fn entry(&self, name: &str) -> Option<&BlockEntry> {
        self.entries.iter().find(|e| e.name == name)
    }

    /// Where [`Self::entries`] has block `name`, ignoring case.
    pub fn entry_index(&self, name: &str) -> Option<usize> {
        (self.entries.iter()).position(|e| e.name.eq_ignore_ascii_case(name))
    }
}

#[cfg(test)]
impl ProgramView {
    /// A program of `blocks` alone under `names`, without a project
    /// folder: the tests of the commands built on the view.
    pub(in crate::project) fn of_blocks(blocks: Vec<Block>, names: Names) -> Self {
        let udts = udt_declaration_texts(&blocks);
        ProgramView {
            id: "00000001".to_owned(),
            name: "Blocks".to_owned(),
            entries: entries(&blocks),
            texts: declaration_texts(&blocks, &udts),
            blocks,
            udts,
            symbols: SymbolTable::default(),
            names,
            synthesis: Default::default(),
            added_symbols: Default::default(),
        }
    }

    /// The program with `symbols` as its project's symbol table.
    #[cfg(test)]
    pub(in crate::project) fn with_symbols(self, symbols: SymbolTable) -> Self {
        ProgramView { symbols, ..self }
    }
}
