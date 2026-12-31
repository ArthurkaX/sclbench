//! The project as a front end shows it: its programs, their blocks, and on
//! demand what the lifter makes of a block and its text. Opening only reads
//! the inventory; lifting is per block, so a front end can do it in the
//! background (the data is plain, `Send` and `Sync`). The command line
//! prints the same data through `project blocks`, `stl` and `lift`; the
//! desktop GUI reads it from here.
//!
//! The contract with the front end (`crates/gui`), which keeps its paths
//! and signatures: the types [`ProjectView`] (with its fields `path`,
//! `programs`, `preview`), [`ProgramView`] (its field `name`), [`BlockEntry`], [`Status`],
//! [`Decided`], [`BlockText`], [`DeclRow`], [`RowKind`], [`Variable`],
//! [`NameRow`], [`NameSource`], [`NameStatus`], [`Language`] and
//! [`declaration_rows`]; and the methods
//! - opening (`open`): [`ProjectView::open`];
//!   [`ProgramView::id`], [`ProgramView::entries`], [`ProgramView::entry_at`],
//!   [`ProgramView::entry_index`], [`ProgramView::entry`],
//!   [`BlockEntry::liftable`];
//! - decisions on names, the only methods writing to the store
//!   (`decisions`): [`ProjectView::open_proposed`] (the proposals as if
//!   accepted), [`ProjectView::keeps_names`], [`ProjectView::give_name`],
//!   [`ProjectView::names`], [`ProjectView::decide_many`],
//!   [`ProjectView::last_decision`], [`ProjectView::undo_last_decision`];
//! - texts and lift (`texts`): [`ProgramView::lift`], [`ProgramView::stl`];
//! - symbols (`symbols`): [`ProgramView::symbols`],
//!   [`ProgramView::block_symbol`];
//! - what the code shows (`queries`): [`ProgramView::variables`],
//!   [`ProgramView::callers`].
//!
//! The other `pub` methods serve the commands of this crate (`context`,
//! `export`, `grep`, `naming`, `report`, `view --apply`). What only a build
//! or a merge build uses (`for_build`: the layer changed before the
//! sources are written, the UDTs restored, the lifted blocks of a build)
//! is `pub(in crate::project)`.

pub(in crate::project) mod fc_return;
pub mod folder_view;
pub mod rendered;
pub use self::fc_return::FcReturn;
pub use super::call_sites::{ActualsFrom, CallArg, CallSite, Target, UseLine};
pub use super::core::declarations::{DeclRow, RowKind, declaration_rows};
use super::core::naming::Names;
pub use super::core::variable::Variable;
pub use super::db::db_layout::{Access, DbLayout, InInstance, Location, Overrun, Placed};
pub use super::stl::BlockText;
use crate::exit::Failure;
use crate::project::{
    core::ob_start::StartInfo,
    db::set_values::SetValues,
    globals::Symbol,
    names::symbol_overlap::Relation,
    var_uses::{Users, VarUse},
};
use crate::symbols::SymbolTable;
pub use sclbench_db::{NameRow, NameSource, NameStatus};
pub use sclbench_s7p::Language;
use sclbench_s7p::{Block, BlockType};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

mod decisions;
mod for_build;
mod open;
mod queries;
mod symbols;
mod texts;

pub(in crate::project) use for_build::{BuildFacts, MergeNames, PreparedLifted};
pub use symbols::{LiftedBlocks, SymbolUse};
pub use texts::{BlockCode, CodeKind, Header, Reading};

/// The facts `context` reads of one block.
pub(in crate::project) struct ContextFacts {
    pub start_info: Vec<StartInfo>,
    /// For a DB: where the program uses it and its values set apart.
    pub db: Option<DbFacts>,
    /// For an FB: its instance DBs, with their uses and values.
    pub instances: Vec<DbFacts>,
    /// The lifted roots the code narrowing needs, by block or DB name.
    pub roots: BTreeMap<String, Vec<String>>,
    /// Every FB's instance DBs, for the static args callers pass.
    pub instance_dbs: BTreeMap<u16, Vec<String>>,
}

/// A DB's uses and values as context shows them.
pub(in crate::project) struct DbFacts {
    pub db: String,
    pub uses: Vec<SymbolUse>,
    pub values: Option<SetValues>,
}

/// A symbol as `sclbench context ... SYMBOLS` shows it.
pub(in crate::project) struct SymbolFacts {
    pub symbol: Symbol,
    pub uses: Vec<SymbolUse>,
    pub overlaps: Vec<(Symbol, Relation)>,
}

/// One DB's member users, or why reading them failed.
type DbMemberUsers = Result<Vec<(VarUse, Users)>, Failure>;

/// What the export reads of a program's calls.
pub(in crate::project) struct ExportCalls {
    pub callers: BTreeMap<String, Vec<CallSite>>,
    pub db_users: BTreeMap<String, Vec<Users>>,
    pub start_info: BTreeMap<String, Vec<StartInfo>>,
    pub instance_dbs: BTreeMap<u16, Vec<String>>,
}

/// The outcome of a batch of decisions.
#[derive(Debug)]
pub struct Decided {
    /// The rows decided, as they are now.
    pub rows: Vec<NameRow>,
    /// The acceptances left waiting: proposal id and why.
    pub skipped: Vec<(i64, String)>,
}

/// A STEP 7 project opened for viewing.
pub struct ProjectView {
    pub root: PathBuf,
    /// What was opened: the `.sclb` or the project folder.
    pub path: PathBuf,
    pub programs: Vec<ProgramView>,
    /// Opened with the waiting proposals as if accepted (`context
    /// --proposed`): a preview, the names shown are not yet the project's.
    pub preview: bool,
    /// For a preview of the proposals: those left out because today's name
    /// checks refuse them, with the reason (`#id: FC109 OUT1 ...`).
    pub refused: Vec<String>,
}

/// One block folder of the project (an S7 program's `Blocks`).
pub struct ProgramView {
    id: String,
    pub name: String,
    entries: Vec<BlockEntry>,
    blocks: Vec<Block>,
    udts: BTreeMap<u16, String>,
    /// The declaration texts the lifter reads callee interfaces from.
    texts: BTreeMap<String, String>,
    symbols: SymbolTable,
    /// The accepted names of the `.sclb`; none for a project folder.
    names: Names,
    /// The UDTs a build restores from the upload ([`super::db::udt_synth`]).
    synthesis: super::db::udt_synth::Synthesis,
    /// Symbols this build added to type untyped words (`Sym_MW270` ->
    /// `MW 270`), with their address keys.
    pub(in crate::project) added_symbols: BTreeMap<String, String>,
}

/// What the lifter made of a block. Lifted is not verified: whether the
/// SCL compiles back to the same code is the oracle's answer, not shown here.
#[derive(Debug, Clone)]
pub enum Status {
    /// An FC or FB lifted back to SCL source.
    Lifted(String),
    /// An FC or FB marked SCL the lifter does not take yet, and why: its STL
    /// is all there is for now.
    Unsupported(String),
    /// An FC or FB not marked SCL that does not lift, or has an empty body:
    /// STL, LAD or FBD, kept as it is.
    Native,
    /// Not an FC or FB, so not for the lifter: DBs, UDTs, OBs, system
    /// blocks.
    Other,
}

pub struct BlockEntry {
    pub name: String,
    pub kind: BlockType,
    pub number: u32,
    pub language: Language,
}

impl BlockEntry {
    /// FCs and FBs are for the lifter; the status of anything else is
    /// [`Status::Other`] without lifting.
    pub fn liftable(&self) -> bool {
        matches!(self.kind, BlockType::Fc | BlockType::Fb)
    }

    /// A DB its STL source makes again: one of the DB editor or of a source.
    /// A DB another package made is not: Distributed Safety's F-DBs (language
    /// 34 in an upload of an F-CPU; compiled from their source they come out
    /// as standard DBs of language 5, which an F-program does not take).
    pub(in crate::project) fn db_from_source(&self) -> bool {
        self.kind == BlockType::Db && matches!(self.language, Language::Stl | Language::Db)
    }
}

// Front ends lift on worker threads: the view must stay shareable.
const _: fn() = || {
    fn shareable<T: Send + Sync>() {}
    shareable::<ProjectView>();
};

/// The command-specific views behind one call each.
impl ProgramView {
    /// What `context` reads of `entry`'s block in one call: start info, DB
    /// uses and values, instance DBs with their uses and values, and lifted
    /// roots for the names the code narrowing asks about.
    pub(in crate::project) fn context_facts(&self, entry: &BlockEntry) -> ContextFacts {
        let block = entry.name.clone();
        let start_info = self.start_info(&block);
        let dbs: Vec<String> = match entry.kind {
            BlockType::Db => vec![block.clone()],
            BlockType::Fb => u16::try_from(entry.number)
                .map(|fb| self.instance_dbs(fb))
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let mut values = self.set_values(&dbs);
        let mut facts = |db: String| DbFacts {
            uses: self.symbol(&db).map(|(_, uses)| uses).unwrap_or_default(),
            values: values.remove(&db),
            db,
        };
        let db = match entry.kind {
            BlockType::Db => Some(facts(block.clone())),
            _ => None,
        };
        let instances = match entry.kind {
            BlockType::Fb => dbs.iter().cloned().map(&mut facts).collect(),
            _ => Vec::new(),
        };
        let mut roots = BTreeMap::new();
        roots.insert(block.clone(), self.lifted_roots(&block));
        for instance in &instances {
            roots
                .entry(instance.db.clone())
                .or_insert_with(|| self.lifted_roots(&instance.db));
        }
        let mut instance_dbs: BTreeMap<u16, Vec<String>> = BTreeMap::new();
        for b in &self.blocks {
            if b.kind == BlockType::Db
                && let Ok(db) = u16::try_from(b.number)
                && let Some(fb) = self.instance_fb(db)
            {
                instance_dbs.entry(fb).or_default().push(format!("DB{db}"));
            }
        }
        ContextFacts {
            start_info,
            db,
            instances,
            roots,
            instance_dbs,
        }
    }

    /// The symbol `var` with where the code uses it and what else overlaps
    /// its bytes or bits, as the symbol context shows it.
    pub(in crate::project) fn symbol_facts(&self, var: &str) -> Option<SymbolFacts> {
        let (symbol, uses) = self.symbol(var)?;
        let overlaps = self.overlapping_symbols(&symbol.variable.var);
        Some(SymbolFacts {
            symbol,
            uses,
            overlaps,
        })
    }

    /// What the export reads of the program's calls, in one call: every FC
    /// and FB's callers, and the global DBs' member users.
    pub(in crate::project) fn export_calls(&self, path: &Path) -> Result<ExportCalls, Failure> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let callers = self.all_callers();
        let start_info = self
            .entries
            .iter()
            .filter(|e| e.kind == BlockType::Ob)
            .map(|e| (e.name.clone(), self.start_info(&e.name)))
            .collect();
        let instance_dbs = self
            .entries
            .iter()
            .filter(|e| e.kind == BlockType::Fb)
            .map(|e| (e.number as u16, self.instance_dbs(e.number as u16)))
            .collect();
        let dbs: Vec<(u16, String, Vec<Variable>)> = self
            .entries
            .iter()
            .filter(|e| e.kind == BlockType::Db)
            .filter_map(|e| {
                Some((
                    u16::try_from(e.number).ok()?,
                    e.name.clone(),
                    self.variables(&e.name)?,
                ))
            })
            .collect();
        let scope = crate::project::core::variable::scope(path, Some(self.id()))?;
        let links = self.formal_links(&scope)?;
        let next = AtomicUsize::new(0);
        let work = || {
            let mut done = Vec::new();
            loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                let Some((db, name, vars)) = dbs.get(at) else {
                    return done;
                };
                let found = self.db_uses(&scope, *db, vars, &links);
                done.push((name.clone(), found));
            }
        };
        let threads = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(8);
        let found: Vec<(String, DbMemberUsers)> = std::thread::scope(|s| {
            let mut workers = Vec::new();
            for _n in 0..threads.min(dbs.len()) {
                workers.push(s.spawn(work));
            }
            workers
                .into_iter()
                .flat_map(|w| w.join().unwrap_or_else(|p| std::panic::resume_unwind(p)))
                .collect()
        });
        let mut db_users = BTreeMap::new();
        for (name, uses) in found {
            let uses = uses?;
            db_users.insert(name, uses.into_iter().map(|(_, who)| who).collect());
        }
        Ok(ExportCalls {
            callers,
            db_users,
            start_info,
            instance_dbs,
        })
    }
}
