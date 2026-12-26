//! The blocks of the selection as the lifter asks for them: their
//! interfaces, the members of the DBs and the names the layer and the
//! symbol table give.

use super::super::super::core::{
    interfaces::{block_interface, iec_named, recorded_interface},
    naming::{Names, RootName},
    subblocks::code_subblock,
};
use super::super::db_source::{DbVariable, db_variables, declared_members, lined_up_renamed};
use super::instance_names::{db_roots, global_db_roots};
use crate::symbols::SymbolTable;
use sclbench_lift::DataMember;
use sclbench_mc7::{BlockKind, DataType, DbMembers, DbOrigin, GlobalAddress, Interface, Operand};
use sclbench_s7p::{Block, BlockType, Subblock};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

/// The blocks of the selection, as the lifter asks for them.
pub(in crate::project) struct Program<'a> {
    blocks: &'a [Block],
    pub udts: &'a BTreeMap<u16, String>,
    /// The declaration texts of the blocks and UDTs, to name a DB's members.
    pub texts: &'a BTreeMap<String, String>,
    /// The name layer of the `.sclb`, if any.
    names: &'a Names,
    /// The project's symbol table, for the names the layer does not give:
    /// only a build sets it, as it compiles with the table imported;
    /// `project lift` shows the layer's names alone.
    table: Option<&'a SymbolTable>,
    /// The members of each global DB asked for so far: naming them from
    /// the declaration was most of the time of a project whose blocks
    /// read the same large DBs.
    data: Mutex<BTreeMap<u16, Option<Arc<[DataMember]>>>>,
    /// The variables of each global DB asked for so far, with the ones
    /// the layer names: the UDT and member-name passes looked them up per
    /// actual, and a build of an upload of 270 SCL blocks reading DBs of
    /// up to 1500 members spent 20 of its 24 minutes doing that again.
    globals: Mutex<BTreeMap<u16, Option<Arc<GlobalDb>>>>,
}

/// A global DB's variables and the ones the layer names.
pub(in crate::project) struct GlobalDb {
    pub variables: Vec<DbVariable>,
    pub roots: Vec<RootName>,
}

impl<'a> Program<'a> {
    pub(in crate::project) fn new(
        blocks: &'a [Block],
        udts: &'a BTreeMap<u16, String>,
        texts: &'a BTreeMap<String, String>,
        names: &'a Names,
    ) -> Self {
        Program {
            blocks,
            udts,
            texts,
            names,
            table: None,
            data: Mutex::default(),
            globals: Mutex::default(),
        }
    }

    /// The program with `table`'s names where the layer gives none.
    pub(in crate::project) fn with_table(self, table: &'a SymbolTable) -> Self {
        Program {
            table: Some(table),
            ..self
        }
    }

    /// Global DB `db`'s variables and the ones the layer names; `None`
    /// for an instance DB or a DB the program lacks.
    pub(in crate::project) fn global_db(&self, db: u16) -> Option<Arc<GlobalDb>> {
        // A poisoned lock only means another block's lift panicked.
        let lock = || {
            self.globals
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        };
        if let Some(known) = lock().get(&db) {
            return known.clone();
        }
        let found = self.find(BlockType::Db, db).and_then(|block| {
            let code = code_subblock(block)?;
            if !sclbench_mc7::db_origin(&code.interface)?.is_global() {
                return None;
            }
            let variables = db_variables(block, code, self.texts);
            let roots = db_roots(self.names, db, &variables);
            Some(Arc::new(GlobalDb { variables, roots }))
        });
        lock().entry(db).or_insert(found).clone()
    }

    /// The name of a block or address (`DB 15`, `M 2.0`): the layer's,
    /// else the table's when there is one.
    fn global_name(&self, key: &str) -> Option<String> {
        match self.names.globals().get(key) {
            Some(name) => Some(name.clone()),
            None => self.table?.name_of(key).map(str::to_owned),
        }
    }
}

impl<'a> Program<'a> {
    /// The FCs and FBs of the selection, in its order.
    pub(in crate::project) fn code_blocks(&self) -> impl Iterator<Item = &Block> {
        (self.blocks.iter()).filter(|b| matches!(b.kind, BlockType::Fc | BlockType::Fb))
    }

    /// The block called `name` (`FB10`).
    pub(in crate::project) fn block_called(&self, name: &str) -> Option<&Block> {
        super::super::super::find_block(self.blocks, name)
    }

    /// The DB lifted code names `symbol`.
    pub(in crate::project) fn db_named(&self, symbol: &str) -> Option<u16> {
        use sclbench_lift::Program as _;
        self.blocks.iter().find_map(|b| {
            let number = u16::try_from(b.number).ok()?;
            let own = self.block_symbol(BlockKind::Db, number)?;
            (b.kind == BlockType::Db && own == symbol).then_some(number)
        })
    }

    /// The FC or FB lifted code names `symbol`.
    pub(in crate::project) fn code_block_named(&self, symbol: &str) -> Option<(BlockKind, u16)> {
        use sclbench_lift::Program as _;
        self.code_blocks().find_map(|b| {
            let kind = match b.kind {
                BlockType::Fc => BlockKind::Fc,
                _ => BlockKind::Fb,
            };
            let number = u16::try_from(b.number).ok()?;
            (self.block_symbol(kind, number)? == symbol).then_some((kind, number))
        })
    }

    /// Block `b`'s interface as its record gives it, under the layer's names.
    pub(in crate::project) fn declared_interface(&self, b: &Block, code: &Subblock) -> Interface {
        block_interface(b, code, self.udts, self.names)
    }

    /// The name layer, for what is built from a block's record under it.
    pub(in crate::project) fn layer(&self) -> &'a Names {
        self.names
    }

    /// The layer's comments on block `block`'s variables.
    pub(in crate::project) fn comments(&self, block: &str) -> Option<&BTreeMap<String, String>> {
        self.names.comments(block)
    }

    /// The name the layer gives variable `var` of `block`.
    pub(in crate::project) fn layer_name(&self, block: &str, var: &str) -> Option<&str> {
        self.names.layer_name(block, var)
    }

    /// An SFC's or SFB's interface: its own record, or, for a folder
    /// without the block or with a stub of it (the source was compiled
    /// elsewhere), the built-in table. A record without formals is a stub
    /// unless the table does not know the block either (SFC 43 has none,
    /// oracle lift122 FC 3386). The record types the members of an SFB's
    /// multi-instance, the table does not (oracle lift155 FB 3620, `tm :
    /// SFB 4`).
    fn system_block(&self, kind: BlockType, number: u16) -> Option<Interface> {
        let recorded = self.find(kind, number).and_then(|callee| {
            let s = code_subblock(callee)?;
            Some(recorded_interface(callee, s, self.udts, self.names))
        });
        let has_formals = |interface: &Interface| {
            interface
                .declarations()
                .iter()
                .any(|declaration| declaration.section.is_formal())
        };
        match recorded {
            Some(interface) if has_formals(&interface) => Some(interface),
            recorded => match kind {
                BlockType::Sfc => Interface::system_function(number)
                    .or_else(|| Interface::library_function(number)),
                BlockType::Sfb => Interface::system_signature(false, number, usize::MAX)
                    .or_else(|| Interface::library_signature(number)),
                _ => None,
            }
            .or(recorded),
        }
    }

    /// The members of global DB `db` as [`sclbench_lift::Program::data_block`]
    /// gives them, built anew.
    fn data_members(&self, db: u16) -> Option<Arc<[DataMember]>> {
        let b = self.find(BlockType::Db, db)?;
        let s = code_subblock(b)?;
        if !sclbench_mc7::db_origin(&s.interface)?.is_global() {
            return None;
        }
        let roots = global_db_roots(self.names, b, self.texts).unwrap_or_default();
        let members = match declared_members(b, s, self.texts, &roots) {
            DbMembers::Declared(members) => members,
            DbMembers::Positional(_) => lined_up_renamed(b, s, self.texts, &roots),
        };
        Some(DataMember::of_db(members).into())
    }

    pub(in crate::project) fn find(&self, kind: BlockType, number: u16) -> Option<&Block> {
        self.blocks
            .iter()
            .find(|b| b.kind == kind && b.number == u32::from(number))
    }
}

impl sclbench_lift::Program for Program<'_> {
    fn interface(&self, kind: BlockKind, number: u16) -> Option<Interface> {
        let kind = match kind {
            BlockKind::Fc => BlockType::Fc,
            BlockKind::Fb => BlockType::Fb,
            BlockKind::Sfc => return self.system_block(BlockType::Sfc, number),
            BlockKind::Sfb => return self.system_block(BlockType::Sfb, number),
            _ => return None,
        };
        let callee = self.find(kind, number)?;
        let s = code_subblock(callee)?;
        Some(iec_named(
            callee,
            block_interface(callee, s, self.udts, self.names),
        ))
    }

    fn instance_fb(&self, db: u16) -> Option<u16> {
        let s = code_subblock(self.find(BlockType::Db, db)?)?;
        match sclbench_mc7::db_origin(&s.interface)? {
            DbOrigin::Fb(number) => Some(number),
            DbOrigin::Global | DbOrigin::Udt(_) | DbOrigin::Sfb(_) => None,
        }
    }

    fn instance_sfb(&self, db: u16) -> Option<u16> {
        let s = code_subblock(self.find(BlockType::Db, db)?)?;
        match sclbench_mc7::db_origin(&s.interface)? {
            DbOrigin::Sfb(number) => Some(number),
            DbOrigin::Global | DbOrigin::Udt(_) | DbOrigin::Fb(_) => None,
        }
    }

    /// The members of a global DB under the names of its declaration, or,
    /// without declaration text (an upload), under the positional names
    /// STEP 7 generates its source with, `STAT0[1].STAT2` (docs/DESIGN.md,
    /// Recovery): the lifted block then names what the generated DB
    /// source declares.
    fn data_block(&self, db: u16) -> Option<Arc<[DataMember]>> {
        let cached = |data: &BTreeMap<_, Option<Arc<[DataMember]>>>| data.get(&db).cloned();
        // A poisoned lock only means another block's lift panicked.
        let lock = || {
            self.data
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        };
        if let Some(members) = cached(&lock()) {
            return members;
        }
        let members = self.data_members(db);
        lock().entry(db).or_insert(members).clone()
    }

    /// The layer's name of the block, or the table's in a build (see
    /// [`Program::with_table`]).
    fn block_symbol(&self, kind: BlockKind, number: u16) -> Option<String> {
        let kind = match kind {
            BlockKind::Fc => "FC",
            BlockKind::Fb => "FB",
            BlockKind::Db | BlockKind::Di => "DB",
            _ => return None,
        };
        self.global_name(&format!("{kind} {number}"))
    }

    /// The name of a direct address, as for a block.
    fn address_symbol(&self, address: GlobalAddress) -> Option<String> {
        self.global_name(&address_key(address)?)
    }

    /// The type given with the layer's name of a direct address, or in a
    /// build the table's: the same sources as its name.
    fn address_type(&self, address: GlobalAddress) -> Option<DataType> {
        let key = address_key(address)?;
        let ty = match self.names.symbol_type(&key) {
            Some(ty) => ty.to_owned(),
            None => self.table?.data_type_of(&key)?,
        };
        scalar_type(&ty)
    }
}

/// The symbol key of a direct address (`MW 12`); none for a timer or
/// counter, which the lifter names by its own.
fn address_key(address: GlobalAddress) -> Option<String> {
    let operand = match address {
        GlobalAddress::Bit { area, byte, bit } => Operand::Bit { area, byte, bit },
        GlobalAddress::Cell {
            area,
            width,
            offset,
        } => Operand::Cell {
            area,
            width,
            offset,
        },
        GlobalAddress::TimerCounter { .. } => return None,
    };
    crate::symbols::symbol_key(&operand.to_string())
}

/// The elementary type a symbol table names (`INT`, `REAL`); none for
/// another (a block's, `TIMER`).
fn scalar_type(name: &str) -> Option<DataType> {
    let ty = match name {
        "BOOL" => DataType::Bool,
        "BYTE" => DataType::Byte,
        "CHAR" => DataType::Char,
        "WORD" => DataType::Word,
        "INT" => DataType::Int,
        "S5TIME" => DataType::S5Time,
        "DATE" => DataType::Date,
        "DWORD" => DataType::DWord,
        "DINT" => DataType::DInt,
        "REAL" => DataType::Real,
        "TIME" => DataType::Time,
        // STEP 7's symbol table writes TOD (oracle lq38a's Symbols.sdf:
        // `MD 32 TOD`, which compiled `L TOD#12:0:0.000`, FC50243).
        "TOD" | "TIME_OF_DAY" => DataType::TimeOfDay,
        _ => return None,
    };
    Some(ty)
}

#[cfg(test)]
mod tests {
    use super::super::super::super::core::naming::Names;
    use super::Program;
    use crate::symbols::{SymbolTable, TableRow};
    use sclbench_lift::Program as _;
    use sclbench_mc7::{Area, BlockKind, GlobalAddress};
    use std::collections::BTreeMap;

    fn row(name: &str, address: &str, data_type: &str) -> TableRow {
        TableRow {
            name: name.into(),
            address: address.into(),
            data_type: data_type.into(),
            comment: String::new(),
        }
    }

    #[test]
    fn only_a_build_names_by_the_symbol_table() {
        let table = SymbolTable::of_rows([
            row("Mixer", "FB     10", "FB     10"),
            row("Lamp", "M      12.0", "BOOL"),
        ]);
        let (udts, texts, names) = (BTreeMap::new(), BTreeMap::new(), Names::default());
        let lift = Program::new(&[], &udts, &texts, &names);
        let build = Program::new(&[], &udts, &texts, &names).with_table(&table);
        let m12 = || GlobalAddress::Bit {
            area: Area::M,
            byte: 12,
            bit: 0,
        };
        assert_eq!(lift.block_symbol(BlockKind::Fb, 10), None);
        assert_eq!(lift.address_symbol(m12()), None);
        assert_eq!(
            build.block_symbol(BlockKind::Fb, 10).as_deref(),
            Some("Mixer")
        );
        assert_eq!(build.address_symbol(m12()).as_deref(), Some("Lamp"));
        assert_eq!(build.block_symbol(BlockKind::Fc, 10), None);
    }

    /// A word is typed as its name's source types it: the layer's type
    /// always, the table's in a build only.
    #[test]
    fn an_address_has_the_type_given_with_its_name() {
        use sclbench_db::{NameRow, NameSource, NameStatus, VarRef};
        use sclbench_mc7::{DataType, Width};
        let table = SymbolTable::of_rows([
            row("Rate", "MW    12", "INT"),
            row("Mask", "MW    14", "WORD"),
            row("Shift", "MD    24", "TOD"),
        ]);
        let named = NameRow {
            id: 1,
            var: VarRef {
                program: "00000001".into(),
                block: "SYMBOLS".into(),
                var: "MD 20".into(),
            },
            name: "total".into(),
            comment: String::new(),
            why: String::new(),
            source: NameSource::User,
            status: NameStatus::Accepted,
            at: String::new(),
            superseded_by: None,
            data_type: "REAL".into(),
        };
        let names = Names::of_rows(&[named], "00000001", &[NameStatus::Accepted]);
        let (udts, texts) = (BTreeMap::new(), BTreeMap::new());
        let lift = Program::new(&[], &udts, &texts, &names);
        let build = Program::new(&[], &udts, &texts, &names).with_table(&table);
        let cell = |width, offset| GlobalAddress::Cell {
            area: Area::M,
            width,
            offset,
        };
        // (address, type in a lift, type in a build)
        let cases = [
            (cell(Width::Word, 12), None, Some(DataType::Int)),
            (cell(Width::Word, 14), None, Some(DataType::Word)),
            (
                cell(Width::Dword, 20),
                Some(DataType::Real),
                Some(DataType::Real),
            ),
            (cell(Width::Word, 16), None, None),
            (cell(Width::Dword, 24), None, Some(DataType::TimeOfDay)),
        ];
        for (address, in_lift, in_build) in cases {
            assert_eq!(lift.address_type(address), in_lift, "{address:?}");
            assert_eq!(build.address_type(address), in_build, "{address:?}");
        }
    }
}
