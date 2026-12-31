//! What a build and a merge build read and change in the view before the
//! sources are written: the layer adapted to what compiles, the UDTs
//! restored, the lifted blocks. `pub(in crate::project)`: not for front ends.

use super::{FcReturn, Language, ProgramView};
use crate::project::{
    db::code::program::Program, db::udt_layout::UdtLayouts, globals::symbols_of,
    interfaces::declaration_texts, stl::Declarations, stl::stl_members::Code,
};
use crate::symbols::SymbolTable;
use sclbench_s7p::{Block, BlockType};
use std::collections::{BTreeMap, BTreeSet};

/// What a build reads of a program once its names and UDTs are settled:
/// the facts every build needs once, and the per-block facts read on demand
/// through it.
type UncompilableValues<'a> = Box<dyn Fn(&str) -> Vec<String> + 'a>;
type BlockDeclarations<'a> = Box<dyn Fn(&str) -> Result<Declarations, String> + 'a>;
type DbReaches<'a> = Box<dyn Fn(&[&String]) -> BTreeMap<String, Code> + 'a>;
type FcReturnHeld<'a> = Box<dyn Fn(&str) -> Option<FcReturn> + 'a>;

/// Why the lifter refused a block: a short key for the summary and the
/// reason in words for the `copy` line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::project) struct LiftRefusal {
    pub key: String,
    pub detail: String,
}

/// The lifted blocks and refusals a build's preparation leaves for its
/// phases, read once after the restored UDTs are in place.
#[derive(Clone)]
pub(in crate::project) struct PreparedLifted {
    pub lifted: BTreeMap<String, sclbench_lift::Block>,
    pub refusals: BTreeMap<String, LiftRefusal>,
}

pub(in crate::project) struct BuildFacts<'a> {
    /// Every FC and FB written in SCL that lifts, by block name.
    pub lifted: BTreeMap<String, sclbench_lift::Block>,
    /// Why the lifter refused each FC or FB written in SCL that does not lift.
    pub refusals: BTreeMap<String, LiftRefusal>,
    /// The UDTs the DBs declared from need that the folder lacks.
    pub layouts: UdtLayouts,
    /// The blocks that keep their declaration text.
    pub declared: BTreeSet<String>,
    /// The per-block facts read on demand, when a phase reaches the block:
    /// the values of DB `name` no source compiles to.
    pub uncompilable: UncompilableValues<'a>,
    /// Block `name`'s declarations with their initial values.
    pub declarations: BlockDeclarations<'a>,
    /// Where the code of each named block reaches a DB.
    pub reaches: DbReaches<'a>,
    /// The type of FC `name`, against the program's own UDTs.
    pub fc_return_held: FcReturnHeld<'a>,
}

/// Which refused SCL blocks a relift includes besides the lifted ones.
enum RefusedRelift<'a> {
    None,
    All,
    ReadingDbs(&'a BTreeSet<u16>),
}

/// The report entry for a block's refusal.
fn lift_refusal(refusal: &crate::project::lift::Refusal) -> LiftRefusal {
    let (key, detail) = match refusal {
        crate::project::lift::Refusal::Lifter(unsupported) => {
            let debug = format!("{:?}", unsupported.reason);
            let variant = debug.split([' ', '{']).next().unwrap_or("Unsupported");
            (
                format!("SCL lifter refusal ({variant})"),
                unsupported.explain(),
            )
        }
        crate::project::lift::Refusal::Block(why) => {
            ("SCL lifter refusal".to_owned(), (*why).to_owned())
        }
        crate::project::lift::Refusal::NotScl { language } => (
            format!(
                "not SCL ({})",
                super::super::verify::equivalence::language(*language)
            ),
            refusal.explain(),
        ),
    };
    LiftRefusal { key, detail }
}

/// What naming the merged upload's blocks gave back.
pub(in crate::project) struct MergeNames {
    /// The blocks named as the offline project's.
    pub named: Vec<String>,
    /// The report lines of the DB members aligned to their callers.
    pub aligned: Vec<String>,
    /// The upload's blocks that held their declaration before the merge.
    pub declared: BTreeSet<String>,
    /// The copied blocks whose layer names were left out, with how many.
    pub dropped: Vec<(String, usize)>,
}

/// The UDTs [`Self::synthesize_udts`] restored, over the build's sources.
impl ProgramView {
    pub(in crate::project) fn retype_block(&self, key: &str, block: &mut sclbench_lift::Block) {
        self.synthesis.retype_block(key, block);
    }

    pub(in crate::project) fn retype_db(&self, key: &str, text: &str) -> String {
        self.synthesis.retype_db(key, text)
    }

    pub(in crate::project) fn retype_udt(&self, number: u16, text: &str) -> String {
        self.synthesis.retype_udt(number, text)
    }

    /// Symbols a build added to type untyped words, by the name it gave
    /// them and the address key (`MW 270`).
    pub(in crate::project) fn added_symbols(&self) -> &BTreeMap<String, String> {
        &self.added_symbols
    }

    /// Why a DB's declaration cannot be rendered (an SSBPART record or
    /// stored declaration that did not decode), else `None`.
    pub(in crate::project) fn db_declaration_error(&self, name: &str) -> Option<String> {
        let b = crate::project::find_block(&self.blocks, name)?;
        let code = crate::project::core::subblocks::code_subblock(b)?;
        crate::project::db::db_source::declaration_error(b, code)
    }

    /// Every `BEGIN` value path of a final DB source that does not exist
    /// in its declaration. Empty when the source is safe to write.
    pub(in crate::project) fn db_source_missing_in(
        &self,
        selection: &crate::project::stl::Selection<'_>,
        name: &str,
        source: &str,
    ) -> Vec<String> {
        let Some(b) = crate::project::find_block(&self.blocks, name) else {
            return Vec::new();
        };
        let Some(code) = crate::project::core::subblocks::code_subblock(b) else {
            return Vec::new();
        };
        selection.db_source_missing(b, code, source)
    }

    /// The sources of the restored UDTs, by number.
    pub(in crate::project) fn synthesized_udts(&self) -> BTreeMap<u16, String> {
        self.synthesis.sources()
    }

    /// The block of the folder named `name` (`FB10`, `UDT5`).
    pub(in crate::project) fn block(&self, name: &str) -> Option<&Block> {
        crate::project::find_block(&self.blocks, name)
    }

    /// The declaration texts of the folder's UDTs and of those restored from the upload.
    pub(in crate::project) fn all_udts(&self) -> BTreeMap<u16, String> {
        let mut out = self.udts.clone();
        out.extend(self.synthesis.sources());
        out
    }
}

impl ProgramView {
    /// Leaves out the layer's names of the FCs and FBs that do not lift and
    /// of the DBs another package made, as a build copies them
    /// ([`crate::project::names::Names::drop_copied`]): the blocks whose names were left out, with
    /// how many.
    #[cfg(test)]
    pub(in crate::project) fn drop_copied_names(&mut self) -> Vec<(String, usize)> {
        let lifted = self.lifted_blocks();
        self.drop_copied_names_with(false, &lifted)
    }

    fn drop_copied_names_with(
        &mut self,
        stl_sources: bool,
        lifted: &BTreeMap<String, sclbench_lift::Block>,
    ) -> Vec<(String, usize)> {
        let stl: BTreeSet<&str> = match stl_sources {
            true => (self.entries.iter())
                .filter(|e| e.liftable() && e.language == Language::Stl)
                .map(|e| e.name.as_str())
                .collect(),
            false => BTreeSet::new(),
        };
        let foreign: BTreeSet<&str> = (self.entries.iter())
            .filter(|e| e.kind == BlockType::Db && !e.db_from_source())
            .map(|e| e.name.as_str())
            .collect();
        self.names.drop_copied(
            |block| lifted.contains_key(block) || stl.contains(block),
            |block| foreign.contains(block),
        )
    }

    /// The source of STL block `name` for `build --stl-sources`, under the
    /// layer's names and with the program's UDTs; its refusal reason.
    pub(in crate::project) fn stl_source_in(
        &self,
        selection: &crate::project::stl::Selection<'_>,
        name: &str,
    ) -> Result<String, String> {
        let block = crate::project::find_block(&self.blocks, name)
            .ok_or_else(|| format!("{name}: block not found"))?;
        crate::project::stl::source::source(block, selection).map(|source| source.text)
    }
    /// The STL source of `name` for `build --target tia`: decoded like
    /// [`Self::stl_source_in`], with notes for constructs TIA refuses or
    /// whose spelling this slice does not know.
    pub(in crate::project) fn tia_stl_source_in(
        &self,
        selection: &crate::project::stl::Selection<'_>,
        name: &str,
    ) -> Result<crate::project::stl::source::Source, String> {
        let block = crate::project::find_block(&self.blocks, name)
            .ok_or_else(|| format!("{name}: block not found"))?;
        crate::project::stl::source::tia_source(block, selection)
    }

    /// The program as a merge build compiles it into a copy of the offline
    /// project (`sclbench merge build`): the blocks `pick` selects named as
    /// the offline project's same blocks where the interfaces are equal
    /// ([`crate::project::names_from::lend_names`]), the offline UDTs over its own,
    /// and `table` as the symbol table in place of the project's and the
    /// layer's symbols. The merged project holds the offline blocks and the
    /// merged table, and an SCL source naming them by the upload's names or
    /// typing an address as the upload does compiles to no block (pair 3
    /// with drops: "Non-existent component", "Invalid data type"). Returns
    /// the blocks named.
    fn as_merged(
        &mut self,
        offline: &[Block],
        offline_udts: BTreeMap<u16, String>,
        table: SymbolTable,
        pick: impl Fn(&Block) -> bool,
    ) -> Vec<String> {
        let lent = crate::project::names_from::lend_names(&mut self.blocks, offline, pick);
        let own = std::mem::take(&mut self.udts);
        self.udts = crate::project::interfaces::udt_texts_in(offline_udts, Some(own));
        self.texts = declaration_texts(&self.blocks, &self.udts);
        self.symbols = table;
        self.names
            .forget(|block| block == crate::project::globals::SYMBOLS);
        lent
    }

    /// Leaves out the layer's names of the blocks `gone` selects
    /// ([`crate::project::names::Names::forget`]); the blocks whose names were left out.
    pub(in crate::project) fn forget_names(&mut self, gone: impl Fn(&str) -> bool) -> Vec<String> {
        self.names.forget(gone)
    }

    /// Restores the UDTs the calls show ([`crate::project::db::udt_synth`]): the names
    /// their members take are derived into the layer, the UDTs kept for the
    /// build's sources; the report lines.
    fn synthesize_udts(&mut self, lifted: &BTreeMap<String, sclbench_lift::Block>) -> Vec<String> {
        let program = Program::new(&self.blocks, &self.udts, &self.texts, &self.names)
            .with_table(&self.symbols);
        let mut reserved: BTreeSet<u32> = self.blocks.iter().map(|b| b.number).collect();
        reserved.extend(self.udts.keys().map(|n| u32::from(*n)));
        reserved.extend(self.udt_layouts().sources.keys().map(|n| u32::from(*n)));
        let crate::project::db::udt_synth::SynthResult {
            synthesis,
            derive,
            report,
        } = crate::project::db::udt_synth::synthesize(lifted, &program, &reserved);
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
    /// formals as the formals name them ([`crate::project::db::db_actuals`]), over the
    /// layer's names too: S7-SCL takes a whole STRUCT for another only with
    /// the same member names (clean room Q37, oracle lq37a FC60115,
    /// FB60130), so a layer name kept made the source fail and the import
    /// put the original block back (holdout B with names, FB 57: DB 11's
    /// members named by the agent, FB 50's input copied as IN1..IN15). The
    /// layer keeps its names; the build's view only gives them up. The
    /// report lines of what was renamed and what could not be named so.
    fn align_db_names(
        &mut self,
        lifted: &BTreeMap<String, sclbench_lift::Block>,
    ) -> (Vec<String>, BTreeSet<u16>) {
        let program = Program::new(&self.blocks, &self.udts, &self.texts, &self.names)
            .with_table(&self.symbols);
        let (found, conflicts) = crate::project::db::db_actuals::db_member_names(lifted, &program);
        let mut report = Vec::new();
        let mut named_dbs = BTreeSet::new();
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
            if let Some(number) = f.db.strip_prefix("DB").and_then(|n| n.parse().ok()) {
                named_dbs.insert(number);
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
        (report, named_dbs)
    }

    /// Types the untyped words SCL code stores constants of one other type
    /// into (see [`crate::project::globals::stored_types`]), naming a word nothing
    /// names: the lifted blocks then store into it as the original did and
    /// `Symbols.sdf` carries the row that types it.
    fn type_stored_words(&mut self) -> Vec<String> {
        let symbols = symbols_of(&self.blocks, &self.udts, &self.symbols, &self.names);
        let typed = crate::project::globals::stored_types(&symbols, &self.symbols, &self.names);
        let mut report = Vec::new();
        for t in typed {
            if let Some(name) = &t.name {
                self.names
                    .name_derived(crate::project::globals::SYMBOLS, &t.key, name);
                self.added_symbols.insert(name.clone(), t.key.clone());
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

    /// Readies each program for a build and returns, with the report lines:
    /// the blocks whose copied names were left out, and the lines of the
    /// stored words typed, the UDTs restored and the DB names aligned.
    pub(in crate::project) fn prepare_for_build(
        &mut self,
        stl_sources: bool,
    ) -> (Vec<(String, usize)>, Vec<String>, PreparedLifted) {
        let (lifted, refusals) = self.lifted_with_refusals();
        let prepared = PreparedLifted { lifted, refusals };
        let dropped = self.drop_copied_names_with(stl_sources, &prepared.lifted);
        let mut report = Vec::new();
        report.extend(self.type_stored_words());
        report.extend(self.synthesize_udts(&prepared.lifted));
        // The FB/UDT declarations the target project will hold: the
        // restored UDTs and the layouts the build writes, so a DB's values
        // are named as its FB/UDT declares them in the target.
        let old_udts = self.udts.clone();
        let restored = self.synthesis.sources();
        self.udts.extend(restored);
        let layouts = self.udt_layouts();
        self.udts.extend(layouts.sources);
        // A UDT a block's declarations read can change whether it lifts, so
        // when one changed (added, edited or removed) every SCL target is
        // lifted again; otherwise only lifted sources show the other names.
        let udts_matter = self.udts_used_since(&old_udts);
        let refused = if udts_matter {
            RefusedRelift::All
        } else {
            RefusedRelift::None
        };
        let prepared = self.relift(prepared, refused);
        let (aligned, named_dbs) = self.align_db_names(&prepared.lifted);
        // Aligning DB names can let a refused whole-STRUCT copy lift as well:
        // its members are now named like the formal's. A refused block reads
        // those names only where its code reads one of the named DBs.
        let refused = RefusedRelift::ReadingDbs(&named_dbs);
        report.extend(aligned);
        let prepared = self.relift(prepared, refused);
        (dropped, report, prepared)
    }

    /// Whether the UDTs changed from `old` are ones a block's interface or a
    /// DB's declarations use: only then can a refused block lift otherwise.
    fn udts_used_since(&self, old: &BTreeMap<u16, String>) -> bool {
        let changed: BTreeSet<u16> = self
            .udts
            .keys()
            .chain(old.keys())
            .copied()
            .filter(|number| old.get(number) != self.udts.get(number))
            .collect();
        if changed.is_empty() {
            return false;
        }
        for number in &changed {
            let plain = format!("UDT{number}");
            let spaced = format!("UDT {number}");
            if self.texts.values().any(|text| {
                let upper = text.to_ascii_uppercase();
                upper.contains(&plain) || upper.contains(&spaced)
            }) {
                return true;
            }
        }
        for b in &self.blocks {
            let Some(s) = crate::project::core::subblocks::code_subblock(b) else {
                continue;
            };
            if !matches!(b.kind, BlockType::Fc | BlockType::Fb | BlockType::Db) {
                continue;
            }
            let before = crate::project::core::interfaces::block_interface(b, s, old, &self.names);
            let after =
                crate::project::core::interfaces::block_interface(b, s, &self.udts, &self.names);
            if before.struct_members() != after.struct_members() {
                return true;
            }
        }
        false
    }

    /// `previous` with the blocks a name or UDT change can alter lifted
    /// again: every block that lifted, and the refused SCL targets
    /// `refused` includes; the other refusals stay.
    fn relift(&self, previous: PreparedLifted, refused: RefusedRelift<'_>) -> PreparedLifted {
        let PreparedLifted {
            mut lifted,
            mut refusals,
        } = previous;
        let program = Program::new(&self.blocks, &self.udts, &self.texts, &self.names)
            .with_table(&self.symbols);
        let targets: Vec<&Block> = self
            .scl_targets()
            .into_iter()
            .filter(|b| {
                let name = format!("{}{}", b.kind, b.number);
                if lifted.contains_key(&name) {
                    return true;
                }
                match refused {
                    RefusedRelift::None => false,
                    RefusedRelift::All => true,
                    RefusedRelift::ReadingDbs(dbs) => self.reads_any_db(b, dbs, &program),
                }
            })
            .collect();
        if targets.is_empty() {
            return PreparedLifted { lifted, refusals };
        }
        let results = crate::project::lift::lift_each(&targets, &program);
        for (b, result) in targets.iter().zip(results) {
            let name = format!("{}{}", b.kind, b.number);
            lifted.remove(&name);
            refusals.remove(&name);
            match result {
                Ok(block) => {
                    lifted.insert(name, block);
                }
                Err(refusal) => {
                    refusals.insert(name, lift_refusal(&refusal));
                }
            }
        }
        PreparedLifted { lifted, refusals }
    }

    /// Whether `b`'s decoded code reads any of `dbs`: a global DB named by
    /// an operand, opened directly or through a pointer.
    fn reads_any_db(&self, b: &Block, dbs: &BTreeSet<u16>, program: &Program<'_>) -> bool {
        if dbs.is_empty() {
            return false;
        }
        let Some(s) = crate::project::core::subblocks::code_subblock(b) else {
            return false;
        };
        let interface = program.declared_interface(b, s);
        let table = crate::project::core::subblocks::network_table(b, s);
        let machine = sclbench_mc7::decode_machine(&s.code, &interface, table.as_ref());
        machine.instructions.iter().any(|instr| match &instr.kind {
            sclbench_mc7::InstrKind::Op {
                operand: Some(op), ..
            } => reads_db_operand(op, dbs),
            sclbench_mc7::InstrKind::Call(call) => {
                matches!(
                    &call.target,
                    sclbench_mc7::CallTarget::Instance { db, .. } if dbs.contains(db)
                ) || call
                    .args
                    .iter()
                    .any(|arg| reads_db_operand(&arg.actual, dbs))
            }
            sclbench_mc7::InstrKind::BlockCall { block, .. } => reads_db_operand(block, dbs),
            _ => false,
        })
    }

    /// Reads the facts every build needs once, after its names and UDTs
    /// are settled; the per-block facts (`declarations_with_values`,
    /// `uncompilable_values`, `db_reaches`, `fc_return_held`) are read on
    /// demand, as each phase asks for a block.
    pub(in crate::project) fn build_facts(&self) -> BuildFacts<'_> {
        let (lifted, refusals, layouts, declared) = self.facts_once();
        BuildFacts {
            lifted,
            refusals,
            layouts,
            declared,
            uncompilable: Box::new(|name| self.uncompilable_values(name)),
            declarations: Box::new(|name| self.declarations_with_values(name)),
            reaches: Box::new(|names| self.db_reaches(names.iter().copied())),
            fc_return_held: Box::new(|name| self.fc_return_held(name)),
        }
    }

    /// [`Self::build_facts`] with the build's one selection for its per-block
    /// declarations and reaches.
    pub(in crate::project) fn build_facts_in<'a>(
        &'a self,
        selection: &'a crate::project::stl::Selection<'a>,
    ) -> BuildFacts<'a> {
        let (lifted, refusals) = self.lifted_with_refusals();
        self.build_facts_with_lifted(selection, lifted, refusals)
    }

    /// [`Self::build_facts_in`] with the lifted blocks and refusals the
    /// preparation of the same build already read.
    pub(in crate::project) fn build_facts_with_lifted<'a>(
        &'a self,
        selection: &'a crate::project::stl::Selection<'a>,
        lifted: BTreeMap<String, sclbench_lift::Block>,
        refusals: BTreeMap<String, LiftRefusal>,
    ) -> BuildFacts<'a> {
        let layouts = self.udt_layouts();
        let declared = self.declared_blocks();
        BuildFacts {
            lifted,
            refusals,
            layouts,
            declared,
            uncompilable: Box::new(|name| self.uncompilable_values(name)),
            declarations: Box::new(|name| self.declarations_with_values_in(selection, name)),
            reaches: Box::new(|names| self.db_reaches_in(selection, names.iter().copied())),
            fc_return_held: Box::new(|name| self.fc_return_held(name)),
        }
    }

    fn facts_once(
        &self,
    ) -> (
        BTreeMap<String, sclbench_lift::Block>,
        BTreeMap<String, LiftRefusal>,
        UdtLayouts,
        BTreeSet<String>,
    ) {
        let (lifted, refusals) = self.lifted_with_refusals();
        (lifted, refusals, self.udt_layouts(), self.declared_blocks())
    }

    /// Names the upload as the merged project holds its blocks, then aligns
    /// the DB member names to their callers; `offline_taken` selects the
    /// blocks the offline project keeps.
    pub(in crate::project) fn merge_names(
        &mut self,
        offline: &[Block],
        offline_udts: BTreeMap<u16, String>,
        table: SymbolTable,
        offline_taken: &dyn Fn(&str) -> bool,
    ) -> MergeNames {
        let declared = self.declared_blocks();
        let named = self.as_merged(offline, offline_udts, table, |b| {
            let name = format!("{}{}", b.kind, b.number);
            !declared.contains(&name) || offline_taken(&name)
        });
        let lifted = self.lifted_blocks();
        let dropped = self.drop_copied_names_with(false, &lifted);
        let (aligned, _) = self.align_db_names(&lifted);
        MergeNames {
            named,
            aligned,
            declared,
            dropped,
        }
    }

    /// Every FC and FB written in SCL that lifts, as `project lift` writes
    /// it (names and comments, no notes) but with the symbol table's names
    /// where the layer gives none, as a build compiles them with the table
    /// imported; by block name (`FB10`); lifted in parallel. The lifter
    /// takes some STL blocks too, and such a block compiled from SCL is
    /// another block (upload round e2e6: two STL FCs differed).
    fn lifted_blocks(&self) -> BTreeMap<String, sclbench_lift::Block> {
        self.lifted_with_refusals().0
    }

    /// The FCs and FBs written in SCL, the targets of the lifter.
    fn scl_targets(&self) -> Vec<&Block> {
        let scl: BTreeSet<&str> = (self.entries.iter())
            .filter(|e| e.liftable() && e.language == Language::Scl)
            .map(|e| e.name.as_str())
            .collect();
        self.blocks
            .iter()
            .filter(|b| matches!(b.kind, BlockType::Fc | BlockType::Fb))
            .filter(|b| scl.contains(format!("{}{}", b.kind, b.number).as_str()))
            .collect()
    }

    fn lifted_with_refusals(
        &self,
    ) -> (
        BTreeMap<String, sclbench_lift::Block>,
        BTreeMap<String, LiftRefusal>,
    ) {
        let program = Program::new(&self.blocks, &self.udts, &self.texts, &self.names)
            .with_table(&self.symbols);
        let targets = self.scl_targets();
        let results = crate::project::lift::lift_each(&targets, &program);
        let mut lifted = BTreeMap::new();
        let mut refusals = BTreeMap::new();
        for (b, result) in targets.iter().zip(results) {
            let name = format!("{}{}", b.kind, b.number);
            match result {
                Ok(block) => {
                    lifted.insert(name, block);
                }
                Err(refusal) => {
                    refusals.insert(name, lift_refusal(&refusal));
                }
            }
        }
        (lifted, refusals)
    }

    /// The blocks that keep their declaration text: an upload's FCs and
    /// FBs have none, and SCL calls an FC, or declares an FB as a
    /// multi-instance, only with it (upgprobe5).
    fn declared_blocks(&self) -> BTreeSet<String> {
        (self.blocks.iter())
            .filter(|b| crate::project::core::subblocks::declaration_text_subblock(b).is_some())
            .map(|b| format!("{}{}", b.kind, b.number))
            .collect()
    }

    /// The author of `name` when it is a Siemens know-how protected block
    /// (PASSWORD 3 and SIMATIC/SIEMENS author): the build copies it as the
    /// project holds it.
    pub(in crate::project) fn protected_siemens_author(&self, name: &str) -> Option<String> {
        let b = crate::project::find_block(&self.blocks, name)?;
        crate::project::core::blocks::protected_siemens(b)
            .then(|| crate::project::core::blocks::field(&b.author))
    }

    /// The UDTs the DBs declared from one need that the folder lacks.
    fn udt_layouts(&self) -> crate::project::db::udt_layout::UdtLayouts {
        crate::project::db::udt_layout::of(&self.blocks, &self.names, &self.udts)
    }

    /// The values and pointer bytes of DB `name` no source compiles to,
    /// named with the member and why: [`sclbench_mc7::db_uncompilable`].
    fn uncompilable_values(&self, name: &str) -> Vec<String> {
        let Some(code) = crate::project::find_block(&self.blocks, name)
            .and_then(crate::project::core::subblocks::code_subblock)
        else {
            return Vec::new();
        };
        sclbench_mc7::db_uncompilable(&code.interface, &code.code)
    }

    /// The type FC `name` returns, a STRUCT as the UDT of `udts` (the UDTs
    /// the build writes, by number) it lays out as ([`FcReturn::of`]);
    /// `None` for VOID or a block the program does not have.
    pub(in crate::project) fn fc_return(
        &self,
        name: &str,
        udts: &BTreeMap<u16, String>,
    ) -> Option<FcReturn> {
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
    fn fc_return_held(&self, name: &str) -> Option<FcReturn> {
        self.fc_return(name, &self.udts)
    }
}

/// Whether operand `op` names or addresses a DB among `dbs`.
fn reads_db_operand(op: &sclbench_mc7::Operand, dbs: &BTreeSet<u16>) -> bool {
    use sclbench_mc7::{BlockKind, Operand};
    match op {
        Operand::Qualified { db, inner } => dbs.contains(db) || reads_db_operand(inner, dbs),
        Operand::Block {
            kind: BlockKind::Db,
            number,
        } => dbs.contains(number),
        Operand::DbMember { db, .. } => dbs.contains(db),
        Operand::DbPath { address, .. } => dbs.contains(&address.db),
        Operand::InRegister { inner, .. } => reads_db_operand(inner, dbs),
        Operand::MemoryIndirect { via, .. } => reads_db_operand(via, dbs),
        Operand::PointerTo(inner) => reads_db_operand(inner, dbs),
        Operand::Any { pointer, .. } => reads_db_operand(pointer, dbs),
        _ => false,
    }
}
