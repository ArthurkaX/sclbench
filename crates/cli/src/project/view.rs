//! The project as a front end shows it: its programs, their blocks, and on
//! demand what the lifter makes of a block and its text. Opening only reads
//! the inventory; lifting is per block, so a front end can do it in the
//! background (the data is plain, `Send` and `Sync`). The command line
//! prints the same data through `project blocks`, `stl` and `lift`; the
//! desktop GUI reads it from here.

pub use super::call_sites::{ActualsFrom, CallArg, CallSite, Target, UseLine};
pub use super::db_layout::{Access, DbLayout, InInstance, Location, Overrun, Placed};
pub use super::declarations::{DeclRow, RowKind, declaration_rows};
pub use super::fc_return::FcReturn;
pub use super::stl::BlockText;
pub use super::variables::Variable;
use super::{
    globals::{Symbol, lifted_name, symbols_of},
    interfaces::{declaration_texts, udt_texts_for_project},
    lift::lift_ast,
    names::{InstanceNames, LayerSymbol, Names},
    program::Program,
    scl_members::MemberNotes,
    set_values::{SetValues, set_values},
    stl::{Annotations, Selection, render, render_parts},
    var_uses::{FormalLinks, Users, VarUse},
    variables::Scope,
};
use crate::{
    exit::Failure,
    symbols::{SymbolTable, symbol_key},
    text::text,
};
pub use sclbench_db::{NameRow, NameSource, NameStatus};
use sclbench_lift::Note;
pub use sclbench_s7p::Language;
use sclbench_s7p::{Block, BlockType};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    rc::Rc,
};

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
    /// The UDTs a build restores from the upload ([`super::udt_synth`]).
    synthesis: super::udt_synth::Synthesis,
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
    /// An FC or FB not marked SCL that does not lift: STL, LAD or FBD
    /// written by hand most likely, kept as it is.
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
    pub fn db_from_source(&self) -> bool {
        self.kind == BlockType::Db && matches!(self.language, Language::Stl | Language::Db)
    }
}

impl ProjectView {
    /// Opens the project: every live block folder and its blocks, nothing
    /// lifted yet.
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::open_as(path, None)
    }

    /// Opens the project under the accepted names among the ids `only`,
    /// when given: as it rendered when those were the accepted ones.
    pub fn open_as(path: &Path, only: Option<&BTreeSet<i64>>) -> Result<Self, String> {
        let project = super::open_project(path)?;
        let symbols = SymbolTable::for_project(&project);
        let mut names = super::names::accepted_among(path, only)?;
        let mut programs = Vec::new();
        for folder in project.folders.iter().filter(|f| !f.deleted) {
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

    /// Opens the project under its accepted names and the proposals waiting,
    /// as `context --proposed` and `build --proposed` read it.
    pub fn open_proposed(path: &Path) -> Result<Self, String> {
        let mut ids = super::names::with_proposals(path)?;
        let refused = Self::open(path)?.refused_proposals()?;
        for (row, _) in &refused {
            ids.remove(&row.id);
        }
        let mut view = Self::open_as(path, Some(&ids))?;
        view.refused = refused
            .iter()
            .map(|(row, why)| {
                format!(
                    "#{}: {} {} '{}' left out: {why}",
                    row.id, row.var.block, row.var.var, row.name
                )
            })
            .collect();
        Ok(view)
    }

    /// The proposals waiting that the name checks refuse now, oldest first,
    /// with the reason: made before a rule existed, or against a block that
    /// changed. Each is checked as `accept` checks it, with the proposals
    /// before it that pass taken. Meant for a project opened under its
    /// accepted names; none for a project folder.
    pub fn refused_proposals(&self) -> Result<Vec<(NameRow, String)>, String> {
        let rows = self.names(NameStatus::Proposed)?;
        let mut lists = BTreeMap::new();
        let mut refused = Vec::new();
        for row in rows {
            if let Some(why) = self.stale_row(&row, None, &mut lists) {
                refused.push((row, why));
            }
        }
        Ok(refused)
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

/// The name layer as it lies over the program.
impl ProgramView {
    /// The layer's comment on variable `var` of `block`, empty for none.
    pub fn comment(&self, block: &str, var: &str) -> &str {
        self.names.comment(block, var)
    }

    /// The layer's name of the symbol `key` (`MW 12`).
    pub fn symbol_name(&self, key: &str) -> Option<&str> {
        self.names.globals().get(key).map(String::as_str)
    }

    /// The symbols the layer names.
    pub(super) fn layer_symbols(&self) -> impl Iterator<Item = LayerSymbol<'_>> {
        self.names.layer_symbols()
    }

    /// [`super::var_uses::formal_links`] under the names shown.
    pub(super) fn formal_links(&self, scope: &Scope) -> Result<FormalLinks, Failure> {
        super::var_uses::formal_links(scope, &self.names)
    }

    /// [`super::var_uses::db_uses_linked`] under the names shown.
    pub(super) fn db_uses(
        &self,
        scope: &Scope,
        db: u16,
        list: &[Variable],
        links: &FormalLinks,
    ) -> Result<Vec<(VarUse, Users)>, Failure> {
        super::var_uses::db_uses_linked(scope, db, &self.names, list, links)
    }
}

/// The UDTs [`Self::synthesize_udts`] restored, over the build's sources.
impl ProgramView {
    pub(super) fn retype_block(&self, key: &str, block: &mut sclbench_lift::Block) {
        self.synthesis.retype_block(key, block);
    }

    pub(super) fn retype_db(&self, key: &str, text: &str) -> String {
        self.synthesis.retype_db(key, text)
    }

    pub(super) fn retype_udt(&self, number: u16, text: &str) -> String {
        self.synthesis.retype_udt(number, text)
    }

    /// The sources of the restored UDTs, by number.
    pub(super) fn synthesized_udts(&self) -> BTreeMap<u16, String> {
        self.synthesis.sources()
    }
}

impl ProgramView {
    /// What the lifter makes of block `entry`. Every FC and FB is tried: a
    /// block compiled from SCL and saved from the STL editor says STL (the
    /// oracle's unlinked runs). Only an SCL block the lifter refuses is
    /// unsupported; another one is native STL, LAD or FBD.
    pub fn lift(&self, entry: &BlockEntry) -> Status {
        if !entry.liftable() {
            return Status::Other;
        }
        let Some(b) = super::find_block(&self.blocks, &entry.name) else {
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
    fn with_notes<T>(&self, noting: impl FnOnce(&Note<'_>) -> T) -> T {
        let layout = |db| self.db_layout(db).ok().map(Rc::new);
        let notes = MemberNotes::new(&self.names, &layout);
        noting(&|e| notes.note(e))
    }

    /// Block `name`'s declarations with their initial values.
    pub fn declarations_with_values(&self, name: &str) -> Result<super::stl::Declarations, String> {
        let b = super::find_block(&self.blocks, name).ok_or("block not found")?;
        let selection = Selection::new(&self.blocks, &self.udts, &self.symbols, &self.names);
        super::stl::declarations_with_values(b, &selection).map_err(|e| e.message())
    }

    /// Where the code of each block of `names` reaches a DB, and the calls
    /// it makes ([`super::stl_members::db_reaches`]); a block missing, or
    /// holding no code (a DB, a UDT), is not in the map.
    pub(super) fn db_reaches<'n>(
        &self,
        names: impl IntoIterator<Item = &'n String>,
    ) -> BTreeMap<String, super::stl_members::Code> {
        let selection = Selection::new(&self.blocks, &self.udts, &self.symbols, &self.names);
        (names.into_iter())
            .filter_map(|name| {
                let b = super::find_block(&self.blocks, name)?;
                Some((name.clone(), super::stl::db_reaches(b, &selection)?))
            })
            .collect()
    }

    /// Block `name` as `project stl` prints it, declarations and code apart.
    pub fn stl(&self, name: &str) -> Result<BlockText, String> {
        let b = super::find_block(&self.blocks, name).ok_or("block not found")?;
        let selection = Selection::new(&self.blocks, &self.udts, &self.symbols, &self.names);
        let plain = Annotations {
            offsets: false,
            registers: false,
            exact_reals: false,
        };
        render_parts(b, &selection, &plain).map_err(|e| e.message())
    }
}

/// The name layer as a front end works it: the user gives names, which
/// are taken at once, and decides the agents' proposals. Only a `.sclb`
/// keeps names; a front end opens the project again to show a change.
impl ProjectView {
    pub fn keeps_names(&self) -> bool {
        crate::project::is_store(&self.path)
    }

    /// Names `var` (the positional name) of block `block` in program
    /// `program` `name`, checked as `sclbench rename` checks it.
    pub fn give_name(
        &self,
        program: usize,
        block: &str,
        var: &str,
        name: &str,
    ) -> Result<NameRow, String> {
        let p = self.programs.get(program).ok_or("no such program")?;
        let list = p
            .variables(block)
            .ok_or("the block has no variables to name")?;
        let variable = list
            .iter()
            .find(|v| v.var == var)
            .ok_or_else(|| format!("{block} has no variable {var}"))?;
        if let Some(why) = super::name_check::refusal(name, variable, &list) {
            return Err(why);
        }
        let mut store = self.store()?;
        let id = store
            .propose(&sclbench_db::NewName {
                var: &sclbench_db::VarRef {
                    program: p.id.clone(),
                    block: block.to_ascii_uppercase(),
                    var: var.to_owned(),
                },
                name,
                comment: "",
                why: "",
                source: NameSource::User,
                data_type: "",
            })
            .map_err(|e| e.to_string())?;
        let mut rows = store
            .decide_many(&[(id, true)], NameSource::User)
            .map_err(|e| e.to_string())?;
        rows.pop()
            .ok_or_else(|| format!("proposal #{id} not decided"))
    }

    /// The names with `status`, oldest first; none for a project folder.
    pub fn names(&self, status: NameStatus) -> Result<Vec<NameRow>, String> {
        if !self.keeps_names() {
            return Ok(Vec::new());
        }
        self.store()?.names(Some(status)).map_err(|e| e.to_string())
    }

    /// Accepts or rejects proposal `id` as the user; a name is checked
    /// again against the block as it is now.
    pub fn decide(&self, id: i64, accept: bool) -> Result<NameRow, String> {
        let done = self.decide_many(&[(id, accept)])?;
        match done.skipped.into_iter().next() {
            Some((_, why)) => Err(why),
            None => done
                .rows
                .into_iter()
                .next()
                .ok_or("no such proposal".into()),
        }
    }

    /// Decides several proposals as the user in one store transaction.
    /// An acceptance that is stale now (the variable is gone, the name
    /// clashes, or an earlier row of the batch took the name) is left
    /// waiting and listed with its reason; the others are decided.
    pub fn decide_many(&self, decisions: &[(i64, bool)]) -> Result<Decided, String> {
        let mut store = self.store()?;
        // A preview shows the waiting names as taken, which the staleness
        // check must not see: it reads the project under its accepted names.
        let plain;
        let project = match self.preview {
            true => {
                plain = ProjectView::open(&self.path)?;
                &plain
            }
            false => self,
        };
        let mut lists = BTreeMap::new();
        let mut go = Vec::new();
        let mut skipped = Vec::new();
        // The names as the batch has taken them so far, per program, as
        // `sclbench accept` sees them: a parent renamed by an earlier row
        // changes what a later one may be called.
        let mut rows = store.names(None).map_err(|e| e.to_string())?;
        let mut names: BTreeMap<String, super::names::Names> = BTreeMap::new();
        let mut seen = std::collections::BTreeSet::new();
        for &(id, accept) in decisions {
            let at = rows
                .iter()
                .position(|r| r.id == id)
                .ok_or_else(|| format!("no proposal #{id}"))?;
            if let Some(why) = not_waiting(&rows[at], seen.insert(id)) {
                skipped.push((id, format!("#{id}: {why}")));
                continue;
            }
            let row = rows[at].clone();
            let taken = names.entry(row.var.program.clone()).or_insert_with(|| {
                super::names::Names::of_rows(&rows, &row.var.program, &[NameStatus::Accepted])
            });
            if accept && let Some(why) = project.stale_row(&row, Some(taken), &mut lists) {
                skipped.push((id, format!("#{id}: {why}")));
                continue;
            }
            if accept {
                rows[at].status = NameStatus::Accepted;
                names.remove(&row.var.program);
            }
            go.push((id, accept));
        }
        let rows = store
            .decide_many(&go, NameSource::User)
            .map_err(|e| e.to_string())?;
        Ok(Decided { rows, skipped })
    }

    /// Why accepting `row` now is refused, or none. `lists` holds the
    /// variables per block as the batch has them so far: a row taken names
    /// its variable there, so the next one sees the name taken as
    /// `sclbench accept` does. A symbol's address the code does not use yet
    /// is admitted to the list, as an agent may name it from the wiring.
    fn stale_row(
        &self,
        row: &NameRow,
        taken: Option<&super::names::Names>,
        lists: &mut BTreeMap<(String, String), Vec<Variable>>,
    ) -> Option<String> {
        let program = self.programs.iter().find(|p| p.id == row.var.program);
        let list = lists
            .entry((row.var.program.clone(), row.var.block.clone()))
            .or_insert_with(|| {
                program
                    .and_then(|p| match row.var.block == super::names::SYMBOLS {
                        true => Some(p.symbol_variables()),
                        false => p.variables(&row.var.block),
                    })
                    .unwrap_or_default()
            });
        super::globals::admit_symbol(list, &row.var.block, &row.var.var);
        let names = taken.unwrap_or_else(|| program.map_or(&super::names::NONE, |p| &p.names));
        if let Some(why) = super::name_check::stale(row, list, names) {
            return Some(why);
        }
        if let Some(var) = list.iter_mut().find(|v| v.var == row.var.var) {
            var.name = var.renamed(&row.name);
        }
        None
    }

    /// The last batch of decisions (an Accept all, a block's Accept), which
    /// [`ProjectView::undo_last_decision`] takes back.
    pub fn last_decision(&self) -> Result<Option<sclbench_db::Batch>, String> {
        self.store()?.last_batch().map_err(|e| e.to_string())
    }

    /// Takes the last batch of decisions back as the user: its names wait
    /// again, the names they replaced are accepted again.
    pub fn undo_last_decision(&self) -> Result<Option<sclbench_db::Batch>, String> {
        self.store()?
            .undo_last_batch(NameSource::User)
            .map_err(|e| e.to_string())
    }

    fn store(&self) -> Result<sclbench_db::Store, String> {
        if !self.keeps_names() {
            return Err("names live in a .sclb: `sclbench import` makes one".to_owned());
        }
        sclbench_db::Store::open(&self.path).map_err(|e| e.to_string())
    }
}

impl ProgramView {
    /// The standard names over the TEMPs of OB `name`, where the table of
    /// start information has the OB; empty for any other block.
    pub fn start_info(&self, name: &str) -> Vec<super::ob_start::StartInfo> {
        let Some(b) = super::find_block(&self.blocks, name).filter(|b| b.kind == BlockType::Ob)
        else {
            return Vec::new();
        };
        let Some(code) = super::subblocks::code_subblock(b) else {
            return Vec::new();
        };
        let interface =
            super::interfaces::block_interface(b, code, &self.udts, &super::names::NONE);
        let slots = interface.locals().unwrap_or_default();
        super::ob_start::start_info(b.number, &slots)
    }

    /// The variables of FC or FB `name` with the names shown; `None` for
    /// another block.
    pub fn variables(&self, name: &str) -> Option<Vec<Variable>> {
        let b = super::find_block(&self.blocks, name)?;
        match b.kind {
            BlockType::Fc | BlockType::Fb => {
                let program = Program::new(&self.blocks, &self.udts, &self.texts, &self.names);
                let formal = super::lift::formal_names(b, &program);
                super::variables::block_variables(b, &self.udts, &self.names, &formal)
            }
            BlockType::Db => super::variables::db_variables(b, &self.texts, &self.names),
            _ => None,
        }
    }
}

impl ProgramView {
    /// Which variables of each `(block, list)` no code touches, by index in
    /// the list ([`super::var_uses::unused_of`]), counted on what the view
    /// holds open.
    pub fn unused(&self, lists: &[(&str, &[Variable])]) -> Vec<Vec<bool>> {
        let parts = super::var_uses::Parts {
            blocks: &self.blocks,
            udts: &self.udts,
            texts: &self.texts,
            table: &self.symbols,
            names: &self.names,
        };
        super::var_uses::unused_of(&parts, lists)
    }
}

impl ProgramView {
    /// The program's symbols under the names shown, with the blocks whose
    /// code uses each (what `sclbench symbols` lists).
    pub fn symbols(&self) -> Vec<Symbol> {
        symbols_of(&self.blocks, &self.udts, &self.symbols, &self.names)
    }

    /// The program's symbols as variables of the block `SYMBOLS`, under the
    /// names shown.
    pub fn symbol_variables(&self) -> Vec<Variable> {
        symbols_of(&self.blocks, &self.udts, &self.symbols, &self.names)
            .into_iter()
            .map(|s| s.variable)
            .collect()
    }
}

impl ProgramView {
    /// The calls of FC or FB `name` (`FB315`) from the program's code
    /// blocks, with the actuals where the caller shows them.
    /// [`Self::callers`] of every FC and FB of the program at once: the
    /// search of each is the decoding of every block, so the targets are
    /// shared among a few threads, each with its own selection (it keeps
    /// DB layouts in cells). By block name.
    pub fn all_callers(&self) -> BTreeMap<String, Vec<CallSite>> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let targets: Vec<(&BlockEntry, Target)> = self
            .entries
            .iter()
            .filter(|e| e.liftable())
            .filter_map(|e| Some((e, Target::of(&e.name)?)))
            .collect();
        let program = Program::new(&self.blocks, &self.udts, &self.texts, &self.names);
        let next = AtomicUsize::new(0);
        let work = || {
            let selection = Selection::new(&self.blocks, &self.udts, &self.symbols, &self.names);
            let mut done = Vec::new();
            loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                let Some((entry, target)) = targets.get(at) else {
                    return done;
                };
                let sites = super::callers::calls(*target, &self.blocks, &selection, &program);
                done.push((entry.name.clone(), sites));
            }
        };
        // a few threads: this runs after every change of names
        let threads = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(8);
        std::thread::scope(|scope| {
            let workers = (0..threads.min(targets.len()))
                .map(|_| scope.spawn(work))
                .collect::<Vec<_>>();
            workers
                .into_iter()
                .flat_map(|worker| {
                    worker
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                })
                .collect()
        })
    }

    pub fn callers(&self, name: &str) -> Vec<CallSite> {
        let Some(target) = Target::of(name) else {
            return Vec::new();
        };
        let selection = Selection::new(&self.blocks, &self.udts, &self.symbols, &self.names);
        let program = Program::new(&self.blocks, &self.udts, &self.texts, &self.names);
        super::callers::calls(target, &self.blocks, &selection, &program)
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

impl CodeKind {
    pub fn code(self) -> &'static str {
        match self {
            CodeKind::Scl => "scl",
            CodeKind::Stl => "stl",
        }
    }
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
        let b = super::find_block(&self.blocks, &entry.name)?;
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

impl ProgramView {
    /// Every block as `project stl` prints it, decoded with one selection
    /// for all, but a DB's REAL values exact, as these texts are sources
    /// to compile; a block that does not render has why.
    pub fn texts(&self) -> Vec<(&BlockEntry, Result<String, String>)> {
        let selection = Selection::new(&self.blocks, &self.udts, &self.symbols, &self.names);
        let plain = Annotations {
            offsets: false,
            registers: false,
            exact_reals: true,
        };
        self.entries
            .iter()
            .map(|entry| {
                let text = super::find_block(&self.blocks, &entry.name)
                    .ok_or_else(|| "block not found".to_owned())
                    .and_then(|b| render(b, &selection, &plain).map_err(|e| e.message()));
                (entry, text)
            })
            .collect()
    }

    /// Leaves out the layer's names of the FCs and FBs that do not lift and
    /// of the DBs another package made, as a build copies them
    /// ([`Names::drop_copied`]): the blocks whose names were left out, with
    /// how many.
    pub fn drop_copied_names(&mut self) -> Vec<(String, usize)> {
        let lifted = self.lifted_blocks();
        let foreign: BTreeSet<&str> = (self.entries.iter())
            .filter(|e| e.kind == BlockType::Db && !e.db_from_source())
            .map(|e| e.name.as_str())
            .collect();
        self.names.drop_copied(
            |block| lifted.contains_key(block),
            |block| foreign.contains(block),
        )
    }

    /// The program as a merge build compiles it into a copy of the offline
    /// project (`sclbench merge build`): the blocks `pick` selects named as
    /// the offline project's same blocks where the interfaces are equal
    /// ([`super::names_from::lend_names`]), the offline UDTs over its own,
    /// and `table` as the symbol table in place of the project's and the
    /// layer's symbols. The merged project holds the offline blocks and the
    /// merged table, and an SCL source naming them by the upload's names or
    /// typing an address as the upload does compiles to no block (pair 3
    /// with drops: "Non-existent component", "Invalid data type"). Returns
    /// the blocks named.
    pub fn as_merged(
        &mut self,
        offline: &[Block],
        offline_udts: BTreeMap<u16, String>,
        table: SymbolTable,
        pick: impl Fn(&Block) -> bool,
    ) -> Vec<String> {
        let lent = super::names_from::lend_names(&mut self.blocks, offline, pick);
        let own = std::mem::take(&mut self.udts);
        self.udts = super::interfaces::udt_texts_in(offline_udts, Some(own));
        self.texts = declaration_texts(&self.blocks, &self.udts);
        self.symbols = table;
        self.names.forget(|block| block == super::globals::SYMBOLS);
        lent
    }

    /// Leaves out the layer's names of the blocks `gone` selects
    /// ([`Names::forget`]); the blocks whose names were left out.
    pub fn forget_names(&mut self, gone: impl Fn(&str) -> bool) -> Vec<String> {
        self.names.forget(gone)
    }

    /// Restores the UDTs the calls show ([`super::udt_synth`]): the names
    /// their members take are derived into the layer, the UDTs kept for the
    /// build's sources; the report lines.
    pub fn synthesize_udts(&mut self) -> Vec<String> {
        let lifted = self.lifted_blocks();
        let program = Program::new(&self.blocks, &self.udts, &self.texts, &self.names)
            .with_table(&self.symbols);
        let mut reserved: BTreeSet<u32> = self.blocks.iter().map(|b| b.number).collect();
        reserved.extend(self.udts.keys().map(|n| u32::from(*n)));
        reserved.extend(self.udt_layouts().sources.keys().map(|n| u32::from(*n)));
        let (synthesis, derive, report) =
            super::udt_synth::synthesize(&lifted, &program, &reserved);
        for d in derive {
            self.names.name_derived(&d.block, &d.var, &d.name);
        }
        self.synthesis = synthesis;
        report
            .into_iter()
            .map(|line| match line.split_once('\t') {
                Some((kind, rest)) => format!("{kind}\t{}\t{rest}", self.id),
                None => line,
            })
            .collect()
    }

    /// Names the members of the global DBs that calls pass whole to STRUCT
    /// formals as the formals name them ([`super::db_actuals`]), over the
    /// layer's names too: S7-SCL takes a whole STRUCT for another only with
    /// the same member names (clean room Q37, oracle lq37a FC60115,
    /// FB60130), so a layer name kept made the source fail and the import
    /// put the original block back (holdout B with names, FB 57: DB 11's
    /// members named by the agent, FB 50's input copied as IN1..IN15). The
    /// layer keeps its names; the build's view only gives them up. The
    /// report lines of what was renamed and what could not be named so.
    pub fn align_db_names(&mut self) -> Vec<String> {
        let lifted = self.lifted_blocks();
        let program = Program::new(&self.blocks, &self.udts, &self.texts, &self.names)
            .with_table(&self.symbols);
        let (found, conflicts) = super::db_actuals::db_member_names(&lifted, &program);
        let mut report = Vec::new();
        // one line per pair of formals, not per member
        let mut apart: BTreeMap<(String, String, String), usize> = BTreeMap::new();
        for c in conflicts {
            let key = (c.wanted.db, c.wanted.formal, c.kept.formal);
            *apart.entry(key).or_default() += 1;
        }
        for ((db, wanted, kept), count) in apart {
            report.push(format!(
                "conflict\t{}\t{db}: {count} members are passed to {wanted} and to {kept} \
                 under other names; the names of {kept} are kept",
                self.id
            ));
        }
        let mut aligned: BTreeMap<(String, String, String), usize> = BTreeMap::new();
        let mut renamed: BTreeMap<(String, String, String), usize> = BTreeMap::new();
        for f in found {
            if self.names.layer_name(&f.db, &f.var) == Some(f.name.as_str()) {
                continue;
            }
            let key = (f.db.clone(), f.caller, f.formal);
            match self.names.name_forced(&f.db, &f.var, &f.name) {
                None => *aligned.entry(key).or_default() += 1,
                Some(_) => *renamed.entry(key).or_default() += 1,
            }
        }
        for ((db, caller, formal), count) in renamed {
            report.push(format!(
                "renamed\t{}\t{db}: {count} members give up the layer's names for those of {formal}, \
                 as {caller} passes them (S7-SCL takes a whole STRUCT only with the same names)",
                self.id
            ));
        }
        for ((db, caller, formal), count) in aligned {
            report.push(format!(
                "aligned\t{}\t{db}: {count} members take the names of {formal}, as {caller} passes them",
                self.id
            ));
        }
        report
    }

    /// Types the untyped words SCL code stores constants of one other type
    /// into (see [`super::globals::stored_types`]), naming a word nothing
    /// names: the lifted blocks then store into it as the original did and
    /// `Symbols.sdf` carries the row that types it.
    pub fn type_stored_words(&mut self) -> Vec<String> {
        let symbols = symbols_of(&self.blocks, &self.udts, &self.symbols, &self.names);
        let typed = super::globals::stored_types(&symbols, &self.symbols, &self.names);
        let mut report = Vec::new();
        for t in typed {
            if let Some(name) = &t.name {
                self.names
                    .name_derived(super::globals::SYMBOLS, &t.key, name);
            }
            self.names.type_derived(&t.key, t.ty);
            let added = t
                .name
                .map(|n| format!(", symbol {n} added"))
                .unwrap_or_default();
            report.push(format!(
                "typed\t{}\t{} {}: SCL stores {} constants of that type into it{added}",
                self.id, t.key, t.ty, t.stores
            ));
        }
        report
    }

    /// Every FC and FB written in SCL that lifts, as `project lift` writes
    /// it (names and comments, no notes) but with the symbol table's names
    /// where the layer gives none, as a build compiles them with the table
    /// imported; by block name (`FB10`); lifted in parallel. The lifter
    /// takes some STL blocks too, and such a block compiled from SCL is
    /// another block (upload round e2e6: two STL FCs differed).
    pub fn lifted_blocks(&self) -> BTreeMap<String, sclbench_lift::Block> {
        let program = Program::new(&self.blocks, &self.udts, &self.texts, &self.names)
            .with_table(&self.symbols);
        let scl: BTreeSet<&str> = (self.entries.iter())
            .filter(|e| e.liftable() && e.language == Language::Scl)
            .map(|e| e.name.as_str())
            .collect();
        let targets = self
            .blocks
            .iter()
            .filter(|b| matches!(b.kind, BlockType::Fc | BlockType::Fb))
            .filter(|b| scl.contains(format!("{}{}", b.kind, b.number).as_str()))
            .collect::<Vec<_>>();
        let results = super::lift::lift_each(&targets, &program);
        targets
            .iter()
            .zip(results)
            .filter_map(|(b, result)| Some((format!("{}{}", b.kind, b.number), result.ok()?)))
            .collect()
    }

    /// The block each symbol names, by the symbol in upper case (`MOTOR` →
    /// `FB10`): the table's names and the layer's, which may rename them.
    pub fn blocks_by_symbol(&self) -> BTreeMap<String, String> {
        let named = |table: &SymbolTable| {
            table
                .blocks_by_name()
                .into_iter()
                .map(|(symbol, (kind, number))| (symbol, format!("{kind}{number}")))
                .collect::<Vec<_>>()
        };
        let mut out: BTreeMap<String, String> = named(&self.symbols).into_iter().collect();
        out.extend(named(&self.symbols.with_layer(self.names.globals())));
        out
    }

    /// The program's symbol table as STEP 7 imports it, with the layer's
    /// names (see [`super::symbol_sdf`]).
    pub fn sdf(&self) -> String {
        super::symbol_sdf::sdf(&self.symbols, &self.names, |db| self.instance_fb(db))
    }

    /// The instance DBs of FB `fb`, `DB47`, in block order.
    pub fn instance_dbs(&self, fb: u16) -> Vec<String> {
        use sclbench_lift::Program as _;
        let program = Program::new(&self.blocks, &self.udts, &self.texts, &self.names);
        self.blocks
            .iter()
            .filter(|b| b.kind == BlockType::Db)
            .filter_map(|b| u16::try_from(b.number).ok())
            .filter(|&db| program.instance_fb(db) == Some(fb))
            .map(|db| format!("DB{db}"))
            .collect()
    }

    /// Whether block `name` (`DB15`) is an instance DB of FB `fb`.
    pub fn instance_of(&self, name: &str, fb: u32) -> bool {
        name.strip_prefix("DB")
            .and_then(|db| db.parse().ok())
            .and_then(|db| self.instance_fb(db))
            .is_some_and(|of| u32::from(of) == fb)
    }

    /// Whether block `name` keeps its declaration text: an upload's FCs and
    /// FBs have none, and SCL calls an FC, or declares an FB as a
    /// multi-instance, only with it (upgprobe5).
    pub fn declared(&self, name: &str) -> bool {
        super::find_block(&self.blocks, name)
            .is_some_and(|b| super::subblocks::declaration_text_subblock(b).is_some())
    }

    /// The UDTs the DBs declared from one need that the folder lacks.
    pub fn udt_layouts(&self) -> super::udt_layout::UdtLayouts {
        super::udt_layout::of(&self.blocks, &self.names, &self.udts)
    }

    /// The values of DB `name` no source compiles to ([`sclbench_mc7::Exact::Copied`]),
    /// which make the DB copied: their paths.
    pub fn uncompilable_values(&self, name: &str) -> Vec<String> {
        let Some(code) =
            super::find_block(&self.blocks, name).and_then(super::subblocks::code_subblock)
        else {
            return Vec::new();
        };
        (sclbench_mc7::db_contents(&code.interface, &code.code)
            .values
            .into_iter())
        .filter(|v| v.exact == Some(sclbench_mc7::Exact::Copied))
        .map(|v| v.path)
        .collect()
    }

    /// The type FC `name` returns, a STRUCT as the UDT of `udts` (the UDTs
    /// the build writes, by number) it lays out as ([`FcReturn::of`]);
    /// `None` for VOID or a block the program does not have.
    pub fn fc_return(&self, name: &str, udts: &BTreeMap<u16, String>) -> Option<FcReturn> {
        use sclbench_lift::Program as _;
        let number = name.strip_prefix("FC")?.parse().ok()?;
        let program = Program::new(&self.blocks, &self.udts, &self.texts, &self.names);
        let interface = program.interface(sclbench_mc7::BlockKind::Fc, number)?;
        let by_symbol = self.blocks_by_symbol();
        let symbol = |name: &str| {
            let block = by_symbol.get(&name.to_ascii_uppercase())?;
            block.strip_prefix("UDT")?.parse().ok()
        };
        Some(FcReturn::of(interface.return_type()?, udts, &symbol))
    }

    /// [`Self::fc_return`] against the UDTs the program holds as they
    /// stand: a merged view's are the offline project's
    /// ([`Self::as_merged`]), which the merged project holds and a merge
    /// build does not write again.
    pub fn fc_return_held(&self, name: &str) -> Option<FcReturn> {
        self.fc_return(name, &self.udts)
    }

    /// The FB whose instance DB `db` is; none for a global DB.
    pub fn instance_fb(&self, db: u16) -> Option<u16> {
        use sclbench_lift::Program as _;
        let program = Program::new(&self.blocks, &self.udts, &self.texts, &self.names);
        program.instance_fb(db)
    }

    /// The values of each DB of `dbs` set apart from its declarations
    /// ([`set_values`]), by DB; a DB without an image is left out.
    pub fn set_values(&self, dbs: &[String]) -> BTreeMap<String, SetValues> {
        let instances = InstanceNames::of(&self.names, &self.blocks, &self.udts);
        dbs.iter()
            .filter_map(|db| {
                let b = super::find_block(&self.blocks, db)?;
                Some((
                    db.clone(),
                    set_values(b, &self.blocks, &self.texts, &instances)?,
                ))
            })
            .collect()
    }

    /// The symbol block `entry` is named by: the layer's, else the table's.
    pub fn block_symbol(&self, entry: &BlockEntry) -> Option<String> {
        let kind = match entry.kind {
            BlockType::Fc => "FC",
            BlockType::Fb => "FB",
            BlockType::Db => "DB",
            BlockType::Ob => "OB",
            BlockType::Udt => "UDT",
            BlockType::Sfc => "SFC",
            BlockType::Sfb => "SFB",
            _ => return None,
        };
        let key = format!("{kind} {}", entry.number);
        match self.names.globals().get(&key) {
            Some(name) => Some(name.clone()),
            None => self.symbols.name_of(&key).map(str::to_owned),
        }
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
        use super::blocks::{display_version, field};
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
        super::find_block(&self.blocks, name).map(Header::of)
    }

    /// DB `db` laid out under the names shown: `Err` says why there is no
    /// layout (no such DB, or one whose declaration list does not parse).
    pub fn db_layout(&self, db: u16) -> Result<DbLayout, String> {
        let b = self
            .blocks
            .iter()
            .find(|b| b.kind == BlockType::Db && b.number == u32::from(db))
            .ok_or_else(|| format!("DB{db}: no such DB in folder {}", self.id))?;
        let instances = InstanceNames::of(&self.names, &self.blocks, &self.udts);
        let symbol = self.symbols.with_layer(self.names.globals()).db_symbol(db);
        DbLayout::of(b, &self.texts, &instances, symbol).ok_or_else(|| {
            format!(
                "DB{db}: its declaration list does not read, so where its members lie is not known"
            )
        })
    }
}

/// The blocks lifted so far for the uses of several symbols, by name.
#[derive(Default)]
pub struct LiftedBlocks(std::cell::RefCell<BTreeMap<String, Option<sclbench_lift::Block>>>);

/// A block using a symbol: the lines of its lifted SCL that use it, or
/// none when it does not lift.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SymbolUse {
    pub block: String,
    /// How often its code names the symbol.
    pub times: usize,
    pub lines: Option<Vec<UseLine>>,
    /// For a block that does not lift: its STL lines naming the symbol.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stl: Vec<String>,
}

/// More is noise for whoever reads the context.
const STL_SHOWN: usize = 20;

impl ProgramView {
    /// Symbol `var` of the program (`M10.3`, `db15`, `FB315`) as `sclbench
    /// symbols` lists it, and where each block using it uses it: the
    /// statements naming an address or DB, the calls of an FC or FB.
    /// The other symbols whose bytes or bits intersect `key`'s, each with
    /// how it lies against it (`M 104.3` inside `MW 104`).
    pub fn overlapping_symbols(&self, key: &str) -> Vec<(Symbol, super::symbol_overlap::Relation)> {
        let Some(asked) = symbol_key(key).and_then(|k| super::symbol_overlap::span(&k)) else {
            return Vec::new();
        };
        symbols_of(&self.blocks, &self.udts, &self.symbols, &self.names)
            .into_iter()
            .filter_map(|s| {
                let other = super::symbol_overlap::span(&s.variable.var)?;
                Some((s, super::symbol_overlap::relation(asked, other)?))
            })
            .collect()
    }

    pub fn symbol(&self, var: &str) -> Option<(Symbol, Vec<SymbolUse>)> {
        let key = symbol_key(var)?;
        let symbol = self.symbols().into_iter().find(|s| s.variable.var == key)?;
        let uses = self.symbol_uses(&symbol);
        Some((symbol, uses))
    }

    /// Where each block using `symbol` uses it, as [`Self::symbol`] gives.
    pub fn symbol_uses(&self, symbol: &Symbol) -> Vec<SymbolUse> {
        self.symbol_uses_in(symbol, &LiftedBlocks::default())
    }

    /// [`Self::symbol_uses`] over symbols that share user blocks: each block
    /// is lifted once, into `lifted`.
    pub fn symbol_uses_in(&self, symbol: &Symbol, lifted: &LiftedBlocks) -> Vec<SymbolUse> {
        let key = symbol.variable.var.clone();
        let root = match self.names.globals().get(&key) {
            Some(name) => format!("\"{name}\""),
            None => lifted_name(&key),
        };
        let program = Program::new(&self.blocks, &self.udts, &self.texts, &self.names);
        let block = matches!(symbol.variable.ty.as_str(), "FB" | "FC");
        let lifted_lines = |user: &str, note: &Note<'_>| {
            let mut memo = lifted.0.borrow_mut();
            memo.entry(user.to_owned())
                .or_insert_with(|| {
                    super::find_block(&self.blocks, user)
                        .filter(|b| matches!(b.kind, BlockType::Fc | BlockType::Fb))
                        .and_then(|b| lift_ast(b, &program).ok())
                })
                .as_ref()
                .map(|ast| match block {
                    true => calls_of(ast, &root),
                    false => {
                        let uses = ast.uses_of_noted(&root, note);
                        uses.into_iter().map(UseLine::from).collect()
                    }
                })
        };
        self.with_notes(|note| {
            symbol
                .users
                .iter()
                .map(|user| {
                    let lines = lifted_lines(&user.block, note);
                    let stl = match lines {
                        Some(_) => Vec::new(),
                        None => self.stl_naming(&user.block, &key, &symbol.variable.name),
                    };
                    SymbolUse {
                        block: user.block.clone(),
                        times: user.times,
                        lines,
                        stl,
                    }
                })
                .collect()
        })
    }
}

impl ProgramView {
    /// The names lifted SCL may give DB `name` (`DB15`) at the root of a
    /// member's path: its address, and its accepted symbol quoted.
    pub fn lifted_roots(&self, name: &str) -> Vec<String> {
        let Some(key) = symbol_key(name) else {
            return vec![name.to_owned()];
        };
        let mut roots = vec![lifted_name(&key)];
        if let Some(global) = self.names.globals().get(&key) {
            roots.push(format!("\"{global}\""));
        }
        roots
    }

    /// The lines of block `user`'s STL naming address `key` (`M 10.3`,
    /// `DB 15`) or its symbol `name`.
    fn stl_naming(&self, user: &str, key: &str, name: &str) -> Vec<String> {
        let Ok(text) = self.stl(user) else {
            return Vec::new();
        };
        let symbol = format!("\"{name}\"");
        text.code
            .lines()
            .filter(|line| names_address(line, key) || (name != key && line.contains(&symbol)))
            .map(|line| line.trim().to_owned())
            .take(STL_SHOWN)
            .collect()
    }
}

/// Whether STL `line` names address `key`: `= M 12.0` names `M 12.0`,
/// `L DB15.DBW 2` names `DB 15`; `M 12.01` and `DBM 1` do not.
fn names_address(line: &str, key: &str) -> bool {
    // a DB opened as the instance DB is `OPN DI 47`
    if let Some(number) = key.strip_prefix("DB ")
        && names_address(line, &format!("DI {number}"))
    {
        return true;
    }
    let (line, key) = (joined(line), joined(key));
    line.match_indices(&key).any(|(at, _)| {
        let before = line[..at].chars().next_back();
        let after = line[at + key.len()..].chars().next();
        !before.is_some_and(|c| c.is_ascii_alphabetic())
            && !after.is_some_and(|c| c.is_ascii_digit())
    })
}

/// `A M 12.0` as `A M12.0`: an area's letters joined to its number,
/// the other words apart.
fn joined(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut out = String::new();
    for (i, word) in words.iter().enumerate() {
        let glued = i > 0
            && words[i - 1].ends_with(|c: char| c.is_ascii_alphabetic())
            && word.starts_with(|c: char| c.is_ascii_digit());
        if i > 0 && !glued {
            out.push(' ');
        }
        out += word;
    }
    out
}

/// The calls of FC or FB `name` in `ast`, with an instance DB or not.
fn calls_of(ast: &sclbench_lift::Block, name: &str) -> Vec<UseLine> {
    let instance = format!("{name}.");
    ast.placed_invokes()
        .into_iter()
        .filter(|p| p.invoke.block == name || p.invoke.block.starts_with(&instance))
        .map(|p| UseLine {
            line: sclbench_lift::Expr::Invoke(p.invoke.clone()).to_string(),
            within: p.within,
        })
        .collect()
}

#[cfg(test)]
impl ProgramView {
    /// A program of `blocks` alone under `names`, without a project
    /// folder: the tests of the commands built on the view.
    pub(super) fn of_blocks(blocks: Vec<Block>, names: Names) -> Self {
        let udts = BTreeMap::new();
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
        }
    }

    /// The program with `symbols` as its project's symbol table.
    #[cfg(test)]
    pub(super) fn with_symbols(self, symbols: SymbolTable) -> Self {
        ProgramView { symbols, ..self }
    }
}

// Front ends lift on worker threads: the view must stay shareable.
const _: fn() = || {
    fn shareable<T: Send + Sync>() {}
    shareable::<ProjectView>();
};

/// Why a decision on `row` is skipped instead of failing the batch: it is
/// decided already (by the CLI, say) or `first` is false, it is named twice.
fn not_waiting(row: &NameRow, first: bool) -> Option<String> {
    match (row.status, first) {
        (_, false) => Some("named twice in the batch".to_owned()),
        (NameStatus::Proposed, true) => None,
        (status, true) => Some(format!("not waiting any more ({})", status.code())),
    }
}

#[cfg(test)]
mod tests {
    use super::{NameRow, NameSource, NameStatus, names_address, not_waiting};
    use sclbench_db::VarRef;

    #[test]
    fn only_a_waiting_row_named_once_is_decided() {
        let row = |status| NameRow {
            id: 1,
            var: VarRef {
                program: "p".into(),
                block: "FB1".into(),
                var: "IN0".into(),
            },
            name: "a".into(),
            comment: String::new(),
            why: String::new(),
            source: NameSource::User,
            status,
            data_type: String::new(),
            superseded_by: None,
            at: String::new(),
        };
        let cases = [
            (NameStatus::Proposed, true, false),
            (NameStatus::Proposed, false, true),
            (NameStatus::Rejected, true, true),
            (NameStatus::Accepted, true, true),
            (NameStatus::Withdrawn, true, true),
        ];
        for (status, first, skipped) in cases {
            assert_eq!(not_waiting(&row(status), first).is_some(), skipped);
        }
    }

    #[test]
    fn an_stl_line_names_an_address() {
        // (line, key, named)
        let cases = [
            ("      = M 12.0", "M 12.0", true),
            ("      A M 12.0", "M 12.0", true),
            ("      A M 12.0", "M 2.0", false),
            ("      A M 12.01", "M 12.0", false),
            ("      A DBM 1.0", "M 1.0", false),
            ("      L DB15.DBW 2", "DB 15", true),
            ("      L DB150.DBW 2", "DB 15", false),
            ("      OPN DI 47", "DB 47", true),
            ("      UC FB 47", "DB 47", false),
        ];
        for (line, key, named) in cases {
            assert_eq!(names_address(line, key), named, "{line} / {key}");
        }
    }
}
