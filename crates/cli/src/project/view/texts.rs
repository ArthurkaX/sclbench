//! The texts of a block: its STL, what the lifter makes of it, its header.

use super::{BlockEntry, BlockText, Language, Overrun, ProgramView, Status};
use crate::project::{
    db::code::program::Program,
    db::scl_members::MemberNotes,
    lift::lift_ast,
    stl::{Annotations, Selection, render, render_parts},
};
use sclbench_lift::Note;
use sclbench_s7p::Block;
use std::{collections::BTreeMap, rc::Rc};

impl ProgramView {
    /// The one selection a build of this program passes to every phase that
    /// decodes or lays out blocks.
    pub(in crate::project) fn selection(&self) -> Selection<'_> {
        Selection::new(&self.blocks, &self.udts, &self.symbols, &self.names)
    }

    /// What the lifter makes of block `entry`. Every FC and FB is tried: a
    /// block compiled from SCL and saved from the STL editor says STL (the
    /// oracle's unlinked runs) and lifts when its body carries statements;
    /// an empty body proves nothing and is native. Only an SCL block the
    /// lifter refuses is unsupported; another one is native STL, LAD or FBD.
    pub fn lift(&self, entry: &BlockEntry) -> Status {
        if !entry.liftable() {
            return Status::Other;
        }
        let Some(b) = crate::project::find_block(&self.blocks, &entry.name) else {
            return Status::Other;
        };
        let program = Program::new(&self.blocks, &self.udts, &self.texts, &self.names);
        match lift_ast(b, &program) {
            Ok(ast) => Status::Lifted(self.with_notes(|note| ast.noted(note))),
            Err(refusal) if entry.language == Language::Scl => {
                Status::Unsupported(refusal.explain())
            }
            Err(_) => Status::Native,
        }
    }

    /// What `noting` makes with the notes of the members the absolute DB
    /// accesses of lifted code hit.
    pub(super) fn with_notes<T>(&self, noting: impl FnOnce(&Note<'_>) -> T) -> T {
        let layout = |db| self.db_layout(db).ok().map(Rc::new);
        let notes = MemberNotes::new(&self.names, &layout);
        noting(&|e| notes.note(e))
    }

    /// Block `name`'s declarations with their initial values.
    pub(super) fn declarations_with_values(
        &self,
        name: &str,
    ) -> Result<crate::project::stl::Declarations, String> {
        let selection = self.selection();
        self.declarations_with_values_in(&selection, name)
    }

    /// [`Self::declarations_with_values`] with the build's one selection.
    pub(super) fn declarations_with_values_in(
        &self,
        selection: &Selection<'_>,
        name: &str,
    ) -> Result<crate::project::stl::Declarations, String> {
        let b = crate::project::find_block(&self.blocks, name).ok_or("block not found")?;
        crate::project::stl::declarations_with_values(b, selection).map_err(|e| e.message())
    }

    /// Where the code of each block of `names` reaches a DB, and the calls
    /// it makes ([`crate::project::stl::stl_members::db_reaches`]); a block missing, or
    /// holding no code (a DB, a UDT), is not in the map.
    pub(super) fn db_reaches<'n>(
        &self,
        names: impl IntoIterator<Item = &'n String>,
    ) -> BTreeMap<String, crate::project::stl::stl_members::Code> {
        let selection = self.selection();
        self.db_reaches_in(&selection, names)
    }

    /// [`Self::db_reaches`] with the build's one selection.
    pub(super) fn db_reaches_in<'n>(
        &self,
        selection: &Selection<'_>,
        names: impl IntoIterator<Item = &'n String>,
    ) -> BTreeMap<String, crate::project::stl::stl_members::Code> {
        (names.into_iter())
            .filter_map(|name| {
                let b = crate::project::find_block(&self.blocks, name)?;
                Some((name.clone(), crate::project::stl::db_reaches(b, selection)?))
            })
            .collect()
    }

    /// Block `name` as `project stl` prints it, declarations and code apart.
    pub fn stl(&self, name: &str) -> Result<BlockText, String> {
        let b = crate::project::find_block(&self.blocks, name).ok_or("block not found")?;
        let selection = Selection::new(&self.blocks, &self.udts, &self.symbols, &self.names);
        let plain = Annotations {
            offsets: false,
            registers: false,
            exact_reals: false,
            ignore_label_names: false,
            written_calls: true,
        };
        render_parts(b, &selection, &plain).map_err(|e| e.message())
    }

    /// Every block as `project stl` prints it, decoded with one selection
    /// for all, but a DB's REAL values exact, as these texts are sources
    /// to compile; a block that does not render has why.
    pub fn texts(&self) -> Vec<(&BlockEntry, Result<String, String>)> {
        let selection = self.selection();
        self.texts_in(&selection, &std::collections::BTreeSet::new())
    }

    /// The declaration text of every UDT block in the folder rendered straight
    /// from the original block without the naming layer or a new `Selection`.
    pub(in crate::project) fn original_udt_texts(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for entry in self
            .entries
            .iter()
            .filter(|e| e.kind == sclbench_s7p::BlockType::Udt)
        {
            let Some(block) = crate::project::find_block(&self.blocks, &entry.name) else {
                continue;
            };
            if let Some(text) = crate::project::db::udt_source::render(block) {
                out.insert(entry.name.clone(), text);
            }
        }
        out
    }

    /// [`Self::texts`] with the build's one selection, leaving out the text
    /// of blocks whose lifted SCL the build writes instead.
    pub(in crate::project) fn texts_in(
        &self,
        selection: &Selection<'_>,
        lifted: &std::collections::BTreeSet<String>,
    ) -> Vec<(&BlockEntry, Result<String, String>)> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let plain = Annotations {
            offsets: false,
            registers: false,
            exact_reals: true,
            ignore_label_names: false,
            written_calls: true,
        };
        let threads = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(8)
            .min(self.entries.len());
        if threads < 2 {
            return self
                .entries
                .iter()
                .map(|entry| {
                    if lifted.contains(&entry.name) {
                        return (entry, Err(String::new()));
                    }
                    let text = crate::project::find_block(&self.blocks, &entry.name)
                        .ok_or_else(|| "block not found".to_owned())
                        .and_then(|b| render(b, selection, &plain).map_err(|e| e.message()));
                    (entry, text)
                })
                .collect();
        }
        // Workers share the block facts read for this selection, each with
        // its own layout caches; one large block bounds the time.
        let template = selection.template();
        let next = AtomicUsize::new(0);
        let work = || {
            let selection = template.selection();
            let mut done = Vec::new();
            loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                let Some(entry) = self.entries.get(at) else {
                    return done;
                };
                let text = if lifted.contains(&entry.name) {
                    Err(String::new())
                } else {
                    crate::project::find_block(&self.blocks, &entry.name)
                        .ok_or_else(|| "block not found".to_owned())
                        .and_then(|b| render(b, &selection, &plain).map_err(|e| e.message()))
                };
                done.push((at, entry, text));
            }
        };
        let mut texts = std::thread::scope(|scope| {
            let workers = (0..threads).map(|_| scope.spawn(work)).collect::<Vec<_>>();
            workers
                .into_iter()
                .flat_map(|worker| {
                    worker
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                })
                .collect::<Vec<_>>()
        });
        texts.sort_by_key(|(at, _, _)| *at);
        texts
            .into_iter()
            .map(|(_, entry, text)| (entry, text))
            .collect()
    }
}

/// Which text of a block is read (`grep`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// What `context` shows: the lifted SCL of an FC or FB that lifts, the
    /// STL of any other block.
    Code,
    /// The lifted SCL only: the blocks that do not lift are left out.
    Scl,
    /// The STL of every block, lifted or not; nothing is lifted.
    Stl,
}

/// The kind of text a [`BlockCode`] holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeKind {
    Scl,
    Stl,
}

/// A block's text as [`Reading`] picks it: the lifted SCL as the view's
/// `Source/` file holds it, or the STL as its `Blocks/` file does.
pub struct BlockCode<'a> {
    pub entry: &'a BlockEntry,
    pub kind: CodeKind,
    pub text: String,
    /// The accesses by address in `text` that lie past their DB's end.
    pub overruns: Vec<Overrun>,
    /// The lifted block `text` prints, for a reader of its statements
    /// (the export's links between STRUCTs); none for STL.
    pub ast: Option<sclbench_lift::Block>,
}

impl ProgramView {
    /// The text of each of `entries` `reading` picks, in their order; a
    /// block left out by it or that does not render is left out. Lifting
    /// and decoding are all the time of a search over a program: the blocks
    /// are taken on every core, with one [`Program`] whose DB members, named
    /// once, serve them all.
    pub fn code_texts<'a>(
        &self,
        entries: &[&'a BlockEntry],
        reading: Reading,
    ) -> Vec<BlockCode<'a>> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let program = Program::new(&self.blocks, &self.udts, &self.texts, &self.names);
        let next = AtomicUsize::new(0);
        let work = || {
            // a Selection keeps the DB layouts in cells, so each worker has
            // its own, made when a block first needs its STL
            let mut selection = None;
            let mut done = Vec::new();
            loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                let Some(&entry) = entries.get(at) else {
                    return done;
                };
                if let Some(code) = self.code_text(entry, reading, &program, &mut selection) {
                    done.push((at, code));
                }
            }
        };
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        let mut texts = std::thread::scope(|scope| {
            let workers = (0..threads.min(entries.len()))
                .map(|_| scope.spawn(work))
                .collect::<Vec<_>>();
            workers
                .into_iter()
                .flat_map(|worker| {
                    worker
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                })
                .collect::<Vec<_>>()
        });
        texts.sort_by_key(|(at, _)| *at);
        texts.into_iter().map(|(_, code)| code).collect()
    }

    /// The text of `entry` `reading` picks, none when it leaves the block
    /// out or the block does not render; `selection` is made when first
    /// needed.
    fn code_text<'s, 'e>(
        &'s self,
        entry: &'e BlockEntry,
        reading: Reading,
        program: &Program<'_>,
        selection: &mut Option<Selection<'s>>,
    ) -> Option<BlockCode<'e>> {
        let b = crate::project::find_block(&self.blocks, &entry.name)?;
        if reading != Reading::Stl
            && entry.liftable()
            && let Ok(ast) = lift_ast(b, program)
        {
            // the notes as the view's Source/ files carry them
            let layout = |db| self.db_layout(db).ok().map(Rc::new);
            let notes = MemberNotes::new(&self.names, &layout);
            let text = ast.noted(&|e| notes.note(e));
            return Some(BlockCode {
                entry,
                kind: CodeKind::Scl,
                text,
                overruns: notes.take_overruns(),
                ast: Some(ast),
            });
        }
        if reading == Reading::Scl {
            return None;
        }
        let selection = selection.get_or_insert_with(|| {
            Selection::new(&self.blocks, &self.udts, &self.symbols, &self.names)
        });
        let plain = Annotations {
            offsets: false,
            registers: false,
            exact_reals: false,
            ignore_label_names: false,
            written_calls: true,
        };
        let text = render(b, selection, &plain);
        // taken also after a block that does not render, so the next one
        // does not get them
        let overruns = selection.take_overruns();
        Some(BlockCode {
            entry,
            kind: CodeKind::Stl,
            text: text.ok()?,
            overruns,
            ast: None,
        })
    }
}

/// A block's header fields as its record holds them; empty when unset.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Header {
    pub name: String,
    pub family: String,
    pub author: String,
    pub version: String,
}

impl Header {
    fn of(b: &Block) -> Header {
        use crate::project::blocks::field;
        use crate::project::display_version;
        Header {
            name: field(&b.name),
            family: field(&b.family),
            author: field(&b.author),
            version: display_version(&b.version),
        }
    }

    /// `NAME=Belt FAMILY=Conv`: the fields set, as an SCL header writes them.
    pub fn line(&self) -> String {
        [
            ("NAME", &self.name),
            ("FAMILY", &self.family),
            ("AUTHOR", &self.author),
            ("VERSION", &self.version),
        ]
        .iter()
        .filter(|(_, value)| !value.is_empty() && value.as_str() != "0.0")
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join(" ")
    }
}

impl Header {
    /// The block attributes an SCL source sets right after its heading
    /// (S7-SCL V5.3, 6.5), each as printable characters in quotes: the
    /// record's fields without them came out empty in a rebuilt upload
    /// (33 of 35 lifted blocks). VERSION `0.0` is what a source without it
    /// gets.
    pub fn scl_lines(&self) -> Vec<String> {
        let quoted = |value: &str| value.replace('$', "$$").replace('\'', "$'");
        [
            ("VERSION", &self.version),
            ("AUTHOR", &self.author),
            ("NAME", &self.name),
            ("FAMILY", &self.family),
        ]
        .iter()
        .filter(|(_, value)| !value.is_empty() && value.as_str() != "0.0")
        .map(|(key, value)| format!("{key} : '{}'", quoted(value)))
        .collect()
    }
}

impl ProgramView {
    /// The header of block `name` (`FB47`), when the program has it.
    pub fn header(&self, name: &str) -> Option<Header> {
        crate::project::find_block(&self.blocks, name).map(Header::of)
    }
}
