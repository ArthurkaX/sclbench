use super::{BlockEntry, CallSite, DbLayout, ProgramView, Target, Variable};
use crate::exit::Failure;
use crate::project::{
    core::naming::InstanceNames,
    core::variable::Scope,
    db::code::program::Program,
    db::set_values::{SetValues, set_values},
    stl::Selection,
    var_uses::{FormalLinks, Users, VarUse},
};
use sclbench_s7p::BlockType;
use std::collections::BTreeMap;

/// The name layer as it lies over the program.
impl ProgramView {
    /// The layer's comment on variable `var` of `block`, empty for none.
    pub fn comment(&self, block: &str, var: &str) -> &str {
        self.names.comment(block, var)
    }

    /// [`crate::project::var_uses::formal_links`] under the names shown.
    pub(super) fn formal_links(&self, scope: &Scope) -> Result<FormalLinks, Failure> {
        crate::project::var_uses::formal_links(scope, &self.names)
    }

    /// [`crate::project::var_uses::db_uses_linked`] under the names shown.
    pub(super) fn db_uses(
        &self,
        scope: &Scope,
        db: u16,
        list: &[Variable],
        links: &FormalLinks,
    ) -> Result<Vec<(VarUse, Users)>, Failure> {
        crate::project::var_uses::db_uses_linked(scope, db, &self.names, list, links)
    }
}

impl ProgramView {
    /// The standard names over the TEMPs of OB `name`, where the table of
    /// start information has the OB; empty for any other block.
    pub(super) fn start_info(&self, name: &str) -> Vec<crate::project::core::ob_start::StartInfo> {
        let Some(b) =
            crate::project::find_block(&self.blocks, name).filter(|b| b.kind == BlockType::Ob)
        else {
            return Vec::new();
        };
        let Some(code) = crate::project::core::subblocks::code_subblock(b) else {
            return Vec::new();
        };
        let interface = crate::project::interfaces::block_interface(
            b,
            code,
            &self.udts,
            &crate::project::core::naming::NONE,
        );
        let slots = interface.locals().unwrap_or_default();
        crate::project::core::ob_start::start_info(b.number, &slots)
    }

    /// The variables of FC or FB `name` with the names shown; `None` for
    /// another block.
    pub fn variables(&self, name: &str) -> Option<Vec<Variable>> {
        let b = crate::project::find_block(&self.blocks, name)?;
        match b.kind {
            BlockType::Fc | BlockType::Fb => {
                let program = Program::new(&self.blocks, &self.udts, &self.texts, &self.names);
                let formal = crate::project::lift::formal_names(b, &program);
                crate::project::variables::block_variables(b, &self.udts, &self.names, &formal)
            }
            BlockType::Db => crate::project::variables::db_variables(b, &self.texts, &self.names),
            _ => None,
        }
    }

    /// Which variables of each `(block, list)` no code touches, by index in
    /// the list ([`crate::project::var_uses::unused_of`]), counted on what the view
    /// holds open.
    pub fn unused(&self, lists: &[(&str, &[Variable])]) -> Vec<Vec<bool>> {
        let parts = crate::project::var_uses::Parts {
            blocks: &self.blocks,
            udts: &self.udts,
            texts: &self.texts,
            table: &self.symbols,
            names: &self.names,
        };
        crate::project::var_uses::unused_of(&parts, lists)
    }
}

impl ProgramView {
    /// The calls of FC or FB `name` (`FB315`) from the program's code
    /// blocks, with the actuals where the caller shows them.
    /// [`Self::callers`] of every FC and FB of the program at once: the
    /// search of each is the decoding of every block, so the targets are
    /// shared among a few threads, each with its own selection (it keeps
    /// DB layouts in cells). By block name.
    pub(super) fn all_callers(&self) -> BTreeMap<String, Vec<CallSite>> {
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
                let sites =
                    crate::project::callers::calls(*target, &self.blocks, &selection, &program);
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
        crate::project::callers::calls(target, &self.blocks, &selection, &program)
    }

    /// The instance DBs of FB `fb`, `DB47`, in block order.
    pub(super) fn instance_dbs(&self, fb: u16) -> Vec<String> {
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

    /// The FB whose instance DB `db` is; none for a global DB.
    pub fn instance_fb(&self, db: u16) -> Option<u16> {
        use sclbench_lift::Program as _;
        let program = Program::new(&self.blocks, &self.udts, &self.texts, &self.names);
        program.instance_fb(db)
    }

    /// The values of each DB of `dbs` set apart from its declarations
    /// ([`set_values`]), by DB; a DB without an image is left out.
    pub(super) fn set_values(&self, dbs: &[String]) -> BTreeMap<String, SetValues> {
        let instances = InstanceNames::of(&self.names, &self.blocks, &self.udts);
        dbs.iter()
            .filter_map(|db| {
                let b = crate::project::find_block(&self.blocks, db)?;
                Some((
                    db.clone(),
                    set_values(b, &self.blocks, &self.texts, &instances)?,
                ))
            })
            .collect()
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

/// The area of an address a block's code uses, for joining panel evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum UsedArea {
    Db(u16),
    Memory,
    Input,
    Output,
    PeripheralInput,
    PeripheralOutput,
    Timer,
    Counter,
}

/// One address a block's code uses (a direct operand or a DB access).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct BlockAddress {
    pub area: UsedArea,
    pub byte: u16,
    pub bit: u8,
    pub width_bits: u16,
}

impl ProgramView {
    /// The absolute addresses block `name`'s code uses: direct M/I/Q/PI/PQ
    /// operands and DB accesses qualified or opened before. Empty for a DB
    /// (context asks its whole layout) or a block without code.
    pub(crate) fn block_addresses(&self, name: &str) -> Vec<BlockAddress> {
        use sclbench_mc7::{Area, InstrKind, Operand, TimerCounter, Width};
        let Some(b) = crate::project::find_block(&self.blocks, name) else {
            return Vec::new();
        };
        if b.kind == BlockType::Db {
            return Vec::new();
        }
        let Some(code) = crate::project::core::subblocks::code_subblock(b) else {
            return Vec::new();
        };
        let selection = Selection::new(&self.blocks, &self.udts, &self.symbols, &self.names);
        let interface = selection.interface(b, code);
        let table = crate::project::core::subblocks::network_table(b, code);
        let decoded = selection.decode(&code.code, &interface, table.as_ref());
        let starts = table
            .as_ref()
            .map(sclbench_mc7::NetworkTable::starts)
            .unwrap_or_default();
        let mut found = Vec::new();
        let bits = |width: Width| match width {
            Width::Bit => 1,
            Width::Byte => 8,
            Width::Word => 16,
            Width::Dword => 32,
        };
        let area_of = |area: Area| match area {
            Area::M => Some(UsedArea::Memory),
            Area::I => Some(UsedArea::Input),
            Area::Q => Some(UsedArea::Output),
            Area::Pi => Some(UsedArea::PeripheralInput),
            Area::Pq => Some(UsedArea::PeripheralOutput),
            _ => None,
        };
        fn visit(
            operand: &Operand,
            area_of: &dyn Fn(Area) -> Option<UsedArea>,
            bits: &dyn Fn(Width) -> u16,
            out: &mut Vec<BlockAddress>,
        ) {
            match operand {
                Operand::Bit { area, byte, bit } => {
                    if let Some(area) = area_of(*area) {
                        out.push(BlockAddress {
                            area,
                            byte: *byte,
                            bit: *bit,
                            width_bits: 1,
                        });
                    }
                }
                Operand::Cell {
                    area,
                    width,
                    offset,
                } => {
                    if let Some(area) = area_of(*area) {
                        out.push(BlockAddress {
                            area,
                            byte: *offset,
                            bit: 0,
                            width_bits: bits(*width),
                        });
                    }
                }
                Operand::TimerCounter { kind, number } => out.push(BlockAddress {
                    area: match kind {
                        TimerCounter::Timer => UsedArea::Timer,
                        TimerCounter::Counter => UsedArea::Counter,
                    },
                    byte: *number,
                    bit: 0,
                    width_bits: 16,
                }),
                Operand::Qualified { inner, .. }
                | Operand::InRegister { inner, .. }
                | Operand::PointerTo(inner) => visit(inner, area_of, bits, out),
                Operand::Any { pointer, .. } => visit(pointer, area_of, bits, out),
                _ => {}
            }
        }
        for instr in &decoded.instructions {
            match &instr.kind {
                InstrKind::Op {
                    operand: Some(operand),
                    ..
                }
                | InstrKind::BlockCall { block: operand, .. } => {
                    visit(operand, &area_of, &bits, &mut found)
                }
                InstrKind::Call(call) => {
                    for arg in &call.args {
                        visit(&arg.actual, &area_of, &bits, &mut found);
                    }
                }
                InstrKind::Op { .. } | InstrKind::Unknown => {}
            }
        }
        for access in crate::project::stl::stl_members::db_accesses(&decoded.instructions, &starts)
        {
            for touched in access
                .operand
                .into_iter()
                .chain(access.args.into_iter().map(|(_, t)| t))
            {
                let address = touched.address;
                found.push(BlockAddress {
                    area: UsedArea::Db(address.db),
                    byte: address.byte,
                    bit: address.bit,
                    width_bits: match address.width {
                        Width::Bit => 1,
                        Width::Byte => 8,
                        Width::Word => 16,
                        Width::Dword => 32,
                    },
                });
            }
        }
        found.sort_by_key(|a| {
            (
                match a.area {
                    UsedArea::Db(db) => (0u8, db),
                    UsedArea::Memory => (1, 0),
                    UsedArea::Input => (2, 0),
                    UsedArea::Output => (3, 0),
                    UsedArea::PeripheralInput => (4, 0),
                    UsedArea::PeripheralOutput => (5, 0),
                    UsedArea::Timer => (6, 0),
                    UsedArea::Counter => (7, 0),
                },
                a.byte,
                a.bit,
                a.width_bits,
            )
        });
        found.dedup();
        found
    }
}

impl crate::hmi::join::ProgramLayouts for ProgramView {
    fn program_id(&self) -> &str {
        self.id()
    }

    fn layouts(&self) -> BTreeMap<u16, Option<crate::hmi::join::Layout>> {
        let mut by_db = BTreeMap::new();
        for entry in self.entries() {
            if entry.kind != BlockType::Db {
                continue;
            }
            let Ok(db) = u16::try_from(entry.number) else {
                continue;
            };
            let layout = self
                .db_layout(db)
                .ok()
                .map(|layout| crate::hmi::join::Layout {
                    db: layout.db,
                    symbol: layout.symbol,
                    members: layout
                        .members
                        .into_iter()
                        .map(|member| crate::hmi::join::Member {
                            positional: member.positional,
                            shown: member.shown,
                            byte: member.byte,
                            bit: member.bit,
                            size: member.size,
                            ty: member.ty,
                        })
                        .collect(),
                });
            by_db.insert(db, layout);
        }
        by_db
    }

    fn block_queries(&self, block: &str) -> Vec<crate::hmi::join::QueryAddress> {
        if let Some(db) = block.strip_prefix("DB").and_then(|n| n.parse::<u16>().ok()) {
            return vec![crate::hmi::join::QueryAddress::Db(db)];
        }
        self.block_addresses(block)
            .into_iter()
            .map(|used| {
                let area = match used.area {
                    UsedArea::Db(db) => sclbench_hmi::Area::DataBlock(db),
                    UsedArea::Memory => sclbench_hmi::Area::Memory,
                    UsedArea::Input => sclbench_hmi::Area::Input,
                    UsedArea::Output => sclbench_hmi::Area::Output,
                    UsedArea::PeripheralInput => sclbench_hmi::Area::PeripheralInput,
                    UsedArea::PeripheralOutput => sclbench_hmi::Area::PeripheralOutput,
                    UsedArea::Timer => sclbench_hmi::Area::Timer,
                    UsedArea::Counter => sclbench_hmi::Area::Counter,
                };
                crate::hmi::join::QueryAddress::Address(sclbench_hmi::Address {
                    area,
                    byte: used.byte,
                    bit: u16::from(used.bit),
                    width_bits: used.width_bits,
                    elements: 1,
                    sub_type: 0,
                })
            })
            .collect()
    }
}
