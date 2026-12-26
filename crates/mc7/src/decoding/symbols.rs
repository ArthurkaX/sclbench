//! Global symbols: the names a project's symbol table gives blocks and
//! absolute addresses, applied when an instruction is rendered. The
//! instructions keep their typed addresses; only the text shows the name,
//! so whatever reads the operands (the lifter) still sees what they are.
//!
//! A name is printed wherever STEP 7's generated source prints it: a
//! call's block and instance DB, the DB of `OPN DB`/`OPN DI`, every
//! actual, and the absolute operand of any instruction, a labelled one
//! (`M001: A "name"`) and a timer's or counter's (`SF "name"`) included.
//! A DB address that starts a declared member shows the member under the
//! DB's symbol.
use crate::Mnemonic;
use crate::instr::*;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// An address a symbol may name outside any block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GlobalAddress {
    /// `I 0.1`, `DBX 2.0`.
    Bit { area: Area, byte: u16, bit: u8 },
    /// `MW 10`, `PIW 256`, `DBD 4`.
    Cell {
        area: Area,
        width: Width,
        offset: u16,
    },
    /// `T 5`, `C 3`.
    TimerCounter { kind: TimerCounter, number: u16 },
}

impl GlobalAddress {
    /// The address `operand` is, if a symbol can name it: not a local, a
    /// register, a pointer or an address reached through a DB number.
    pub fn of(operand: &Operand) -> Option<Self> {
        match *operand {
            Operand::Bit { area, byte, bit } if names_area(area, Width::Bit) => {
                Some(Self::Bit { area, byte, bit })
            }
            Operand::Cell {
                area,
                width,
                offset,
            } if width != Width::Bit && names_area(area, width) => Some(Self::Cell {
                area,
                width,
                offset,
            }),
            Operand::TimerCounter { kind, number } => Some(Self::TimerCounter { kind, number }),
            _ => None,
        }
    }
}

/// The areas of the symbol table's addresses: bits of I, Q, M, DB and DI,
/// cells of those and of the peripheral areas.
fn names_area(area: Area, width: Width) -> bool {
    match area {
        Area::I | Area::Q | Area::M | Area::Db | Area::Di => true,
        Area::Pi | Area::Pq => width != Width::Bit,
        Area::L | Area::P => false,
    }
}

/// Block and address names, filled by whoever reads the project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GlobalSymbols {
    blocks: BTreeMap<(BlockKind, u16), String>,
    addresses: BTreeMap<GlobalAddress, BTreeSet<String>>,
    /// DB members a staged ANY may point at, by DB, byte, bit, element type
    /// code and count: the name a source keeps as a comment when it writes
    /// the staged pointer instead of the member path.
    db_any_paths: BTreeMap<(u16, u16, u8, u8, u16), BTreeSet<String>>,
}

impl GlobalSymbols {
    /// Names block `kind number`; a later name replaces an earlier one. An
    /// instance DB is a DB (`Di` is the register it is opened in).
    pub fn name_block(&mut self, kind: BlockKind, number: u16, name: String) {
        self.blocks.insert((block_key(kind), number), name);
    }

    /// Adds a name for `address`; an address with two names shows neither.
    pub fn name_address(&mut self, address: GlobalAddress, name: String) {
        self.addresses.entry(address).or_default().insert(name);
    }

    /// Adds the name of a declared DB member a staged ANY points at, by
    /// DB, byte, bit, element type code and count.
    pub fn name_db_any(&mut self, db: u16, byte: u16, bit: u8, ty: u8, count: u16, name: String) {
        self.db_any_paths
            .entry((db, byte, bit, ty, count))
            .or_default()
            .insert(name);
    }

    /// The one declared DB member path an ANY pointer stages exactly.
    fn db_any_path_name(&self, operand: &Operand) -> Option<&str> {
        let Operand::Any { pointer, ty, count } = operand else {
            return None;
        };
        let (db, byte, bit) = match pointer.as_ref() {
            Operand::PointerTo(inner) => match inner.as_ref() {
                Operand::Qualified { db, inner } => match inner.as_ref() {
                    Operand::Bit {
                        area: Area::Db,
                        byte,
                        bit,
                    } => (*db, *byte, *bit),
                    _ => return None,
                },
                _ => return None,
            },
            _ => return None,
        };
        let names = self.db_any_paths.get(&(db, byte, bit, ty.code(), *count))?;
        let mut names = names.iter();
        let name = names.next()?;
        names.next().is_none().then_some(name.as_str())
    }

    pub fn block(&self, kind: BlockKind, number: u16) -> Option<&str> {
        self.blocks
            .get(&(block_key(kind), number))
            .map(String::as_str)
    }

    /// The one name of the address `operand` is.
    pub fn address(&self, operand: &Operand) -> Option<&str> {
        let names = self.addresses.get(&GlobalAddress::of(operand)?)?;
        let mut names = names.iter();
        let name = names.next()?;
        names.next().is_none().then_some(name.as_str())
    }

    /// This table for a source a build writes: a bare DB/DI address
    /// (`DBW 2`, `DBX 2.1`, `DIW 2`) never takes a name that is a DB path,
    /// because STEP 7 would compile that name to an `OPN` of its DB.
    pub(crate) fn for_source(&self) -> Self {
        let mut out = self.clone();
        out.addresses.retain(|address, names| {
            !(bare_db(*address)
                && names.len() == 1
                && names.iter().next().is_some_and(|name| is_db_path(name)))
        });
        out
    }

    /// The DB path name a source leaves out for a bare DB/DI `operand`,
    /// to keep as a comment on its instruction.
    pub(crate) fn db_path_name(&self, operand: &Operand) -> Option<&str> {
        if let Some(name) = self.db_any_path_name(operand) {
            return Some(name);
        }
        let address = GlobalAddress::of(operand)?;
        if !bare_db(address) {
            return None;
        }
        let name = self.address(operand)?;
        is_db_path(name).then_some(name)
    }
}

/// A DB or DI address with no DB of its own.
fn bare_db(address: GlobalAddress) -> bool {
    matches!(
        address,
        GlobalAddress::Bit {
            area: Area::Db | Area::Di,
            ..
        } | GlobalAddress::Cell {
            area: Area::Db | Area::Di,
            ..
        }
    )
}

/// A name that is a DB path (`"DB_X".Member`), which names its DB and
/// compiles to an `OPN` of it when used as an address.
fn is_db_path(name: &str) -> bool {
    name.starts_with('"')
}

fn block_key(kind: BlockKind) -> BlockKind {
    match kind {
        BlockKind::Di => BlockKind::Db,
        kind => kind,
    }
}

/// The name an operation's operand shows instead of its address.
pub(crate) fn operation_name<'a>(
    symbols: &'a GlobalSymbols,
    mnemonic: Mnemonic,
    operand: &Operand,
) -> Option<&'a str> {
    match (mnemonic, operand) {
        (
            mn!("OPN"),
            Operand::Block {
                kind: BlockKind::Db,
                number,
            },
        ) => symbols.block(BlockKind::Db, *number),
        (mn!("UC") | mn!("CC"), Operand::Block { kind, number })
            if !matches!(kind, BlockKind::Db | BlockKind::Di) =>
        {
            symbols.block(*kind, *number)
        }
        _ => symbols.address(operand),
    }
}

/// The operand's text, a DB member under its DB's symbol
/// (`"DB_X".s.w`) when there is one; `source_reals` reaches a nested REAL
/// constant for a source a build writes.
pub(crate) fn operand_text(
    operand: &Operand,
    symbols: Option<&GlobalSymbols>,
    source_reals: bool,
) -> String {
    if let Operand::DbPath { path, address } = operand
        && let Some(symbol) = symbols.and_then(|s| s.block(BlockKind::Db, address.db))
    {
        return symbolic_db_path(symbol, path);
    }
    let mut text = String::new();
    // Writing to a String does not fail.
    let _ = operand.write_text(&mut text, source_reals);
    text
}

/// A symbol name as STL and SCL refer to it: quoted, unless the name is
/// already a quoted path (`"DB_X".member`) from a block's editor symbol
/// record, where quoting the whole again would give `""DB_X".member"`.
pub fn symbol_reference(name: &str) -> String {
    if name.starts_with('"') {
        name.to_owned()
    } else {
        format!("\"{name}\"")
    }
}

/// `"DB_X".s.w`: the member `path` of the DB named `symbol`. A first
/// component that reads as an address is escaped as in `DB891.#ab` (oracle
/// cat_esc2); no oracle run shows the symbolic form with such a name yet.
pub fn symbolic_db_path(symbol: &str, path: &str) -> String {
    let escape = if reads_as_address(path) { "#" } else { "" };
    format!("{}.{escape}{path}", symbol_reference(symbol))
}

impl Instr {
    /// Label, mnemonic and operand without indentation. An unknown
    /// instruction shows its bytes only, unless it carries a label.
    pub fn text(&self) -> String {
        self.render(None, false)
    }

    /// The text with the global symbols in place of the blocks and
    /// addresses they name (`symbols` says where).
    pub fn text_named(&self, symbols: &GlobalSymbols) -> String {
        self.render(Some(symbols), false)
    }

    /// [`Self::text`] for a source a build writes: a REAL constant uses
    /// [`source_real`] when its bits are writable, else STEP 7's text.
    pub(crate) fn source_text(&self) -> String {
        self.render(None, true)
    }

    /// [`Self::text_named`] for a source a build writes.
    pub(crate) fn source_text_named(&self, symbols: &GlobalSymbols) -> String {
        self.render(Some(symbols), true)
    }

    fn render(&self, symbols: Option<&GlobalSymbols>, source_reals: bool) -> String {
        let body = match (&self.kind, &self.label) {
            (InstrKind::Unknown, None) => return self.unknown_text(),
            (InstrKind::Unknown, Some(_)) => format!("Unknown {}", self.unknown_text()),
            (
                InstrKind::Op {
                    mnemonic,
                    operand: Some(operand),
                },
                _,
            ) => match symbols.and_then(|s| operation_name(s, *mnemonic, operand)) {
                Some(name) => format!("{mnemonic} {}", symbol_reference(name)),
                None => format!(
                    "{mnemonic} {}",
                    operand_text(operand, symbols, source_reals)
                ),
            },
            (
                InstrKind::Op {
                    mnemonic,
                    operand: None,
                },
                _,
            ) => mnemonic.text().to_owned(),
            (InstrKind::Call(call), _) => {
                let mut text = "CALL ".to_owned();
                // Writing to a String does not fail.
                let _ = call.write(&mut text, symbols, source_reals);
                text
            }
            (
                InstrKind::BlockCall {
                    conditional,
                    block,
                    parameters,
                },
                _,
            ) => {
                let mnemonic = call_mnemonic(*conditional);
                let call = match symbols.and_then(|s| operation_name(s, mnemonic, block)) {
                    Some(name) => format!("{mnemonic} {}", symbol_reference(name)),
                    None => format!("{mnemonic} {}", operand_text(block, None, source_reals)),
                };
                let list = parameters
                    .iter()
                    .flatten()
                    .map(ParamDescriptor::text)
                    .collect::<Option<Vec<_>>>();
                match list {
                    None => return self.unknown_text(),
                    Some(list) if list.is_empty() => call,
                    // The generated source braces the list, one entry a line
                    // (`UC FC 997 {` / `P#L 2.0,` / `P#L 12.0};`, sclview1
                    // FB 998); the STL editor shows the entries bare.
                    Some(list) => format!("{call} {{\n{}}}", list.join(",\n")),
                }
            }
        };
        match &self.label {
            Some(label) => format!("{label}: {body}"),
            None => body,
        }
    }
}

impl fmt::Display for Call {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write(f, None, false)
    }
}

impl Call {
    /// The call after `CALL`, with the global symbols of its blocks and
    /// actuals when there are `symbols`; `source_reals` reaches a REAL
    /// actual for a source a build writes.
    fn write(
        &self,
        out: &mut impl fmt::Write,
        symbols: Option<&GlobalSymbols>,
        source_reals: bool,
    ) -> fmt::Result {
        let block = |kind, number| symbols.and_then(|s| s.block(kind, number));
        let named = match self.target {
            CallTarget::Block { kind, number } => block(kind, number),
            _ => None,
        };
        match (&self.target, self.form) {
            _ if let Some(name) = named => out.write_str(&symbol_reference(name))?,
            // A system function with parameters has its number right-aligned
            // in five columns after `SFC`, as STEP 7's generated source
            // writes it: `SFC   20`, and `SFC65097` for a five-digit number
            // (oracle probe s1, generated source of know-how protected
            // F-blocks unprotected on a copy).
            (
                CallTarget::Block {
                    kind: BlockKind::Sfc,
                    number,
                },
                CallForm::Parameters,
            ) => write!(out, "SFC{number:5}")?,
            (CallTarget::Instance { kind, number, db }, _) => {
                match block(*kind, *number) {
                    Some(name) => out.write_str(&symbol_reference(name))?,
                    None => write!(out, "{kind} {number}")?,
                }
                match block(BlockKind::Db, *db) {
                    Some(name) => write!(out, " , {}", symbol_reference(name))?,
                    None => write!(out, " , DB {db}")?,
                }
            }
            (CallTarget::Formal { kind, number, name }, _) => {
                match block(*kind, *number) {
                    Some(symbol) => out.write_str(&symbol_reference(symbol))?,
                    None => write!(out, "{kind} {number}")?,
                }
                write!(out, " , #{name}")?;
            }
            (target, _) => write!(out, "{target}")?,
        }
        match self.form {
            CallForm::Bare => Ok(()),
            CallForm::Terminated => out.write_str(" ;"),
            CallForm::Parameters => {
                out.write_str(" (\n")?;
                for (index, argument) in self.args.iter().enumerate() {
                    if index > 0 {
                        out.write_str(",\n")?;
                    }
                    let named = symbols.and_then(|s| s.address(&argument.actual));
                    match named {
                        Some(name) => {
                            write!(out, "{} := {}", argument.formal, symbol_reference(name))?
                        }
                        None => write!(
                            out,
                            "{} := {}",
                            argument.formal,
                            operand_text(&argument.actual, symbols, source_reals)
                        )?,
                    }
                }
                out.write_str(")")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn symbols() -> GlobalSymbols {
        let mut symbols = GlobalSymbols::default();
        symbols.name_block(BlockKind::Fc, 5, "fc_sym".to_owned());
        symbols.name_block(BlockKind::Fb, 6, "fb_sym".to_owned());
        symbols.name_block(BlockKind::Db, 7, "db_sym".to_owned());
        let mw10 = Operand::Cell {
            area: Area::M,
            width: Width::Word,
            offset: 10,
        };
        let i01 = Operand::Bit {
            area: Area::I,
            byte: 0,
            bit: 1,
        };
        let t5 = Operand::TimerCounter {
            kind: TimerCounter::Timer,
            number: 5,
        };
        for (operand, name) in [(&mw10, "mw_sym"), (&i01, "in_sym"), (&t5, "t_sym")] {
            symbols.name_address(GlobalAddress::of(operand).unwrap(), name.to_owned());
        }
        // Two names for one address: neither is shown.
        let q00 = Operand::Bit {
            area: Area::Q,
            byte: 0,
            bit: 0,
        };
        for name in ["q_one", "q_two"] {
            symbols.name_address(GlobalAddress::of(&q00).unwrap(), name.to_owned());
        }
        symbols
    }

    fn op(mnemonic: Mnemonic, operand: Operand, label: Option<&str>) -> Instr {
        let mut instruction = Instr::op(0, Vec::new(), mnemonic, Some(operand));
        instruction.label = label.map(Labels::from);
        instruction
    }

    fn bit(area: Area, byte: u16, bit: u8) -> Operand {
        Operand::Bit { area, byte, bit }
    }

    fn block(kind: BlockKind, number: u16) -> Operand {
        Operand::Block { kind, number }
    }

    /// Where a name is shown, and where not.
    #[test]
    fn an_absolute_operand_shows_its_one_symbol() {
        let timer = Operand::TimerCounter {
            kind: TimerCounter::Timer,
            number: 5,
        };
        let rows = [
            (op(mn!("A"), bit(Area::I, 0, 1), None), "A \"in_sym\""),
            (
                op(mn!("A"), bit(Area::I, 0, 1), Some("M001")),
                "M001: A \"in_sym\"",
            ),
            (op(mn!("A"), bit(Area::Q, 0, 0), None), "A Q 0.0"),
            (op(mn!("L"), timer.clone(), None), "L \"t_sym\""),
            (op(mn!("SF"), timer, None), "SF \"t_sym\""),
            (
                op(mn!("OPN"), block(BlockKind::Db, 7), None),
                "OPN \"db_sym\"",
            ),
            (
                op(mn!("OPN"), block(BlockKind::Di, 7), Some("M002")),
                "M002: OPN DI 7",
            ),
            (
                op(mn!("UC"), block(BlockKind::Fc, 5), None),
                "UC \"fc_sym\"",
            ),
            (op(mn!("UC"), block(BlockKind::Fc, 9), None), "UC FC 9"),
            (
                op(
                    mn!("L"),
                    Operand::Qualified {
                        db: 7,
                        inner: Box::new(Operand::Cell {
                            area: Area::Db,
                            width: Width::Word,
                            offset: 10,
                        }),
                    },
                    None,
                ),
                "L DB7.DBW 10",
            ),
        ];
        let symbols = symbols();
        for (instruction, expected) in rows {
            assert_eq!(instruction.text_named(&symbols), expected);
        }
    }

    #[test]
    fn a_call_names_its_blocks_and_its_actuals() {
        let argument = |formal: &str, actual| Argument {
            formal: formal.to_owned(),
            actual,
        };
        let mw10 = Operand::Cell {
            area: Area::M,
            width: Width::Word,
            offset: 10,
        };
        let call = Instr {
            offset: 0,
            bytes: Vec::new(),
            label: None,
            kind: InstrKind::Call(Call {
                target: CallTarget::Instance {
                    kind: BlockKind::Fb,
                    number: 6,
                    db: 7,
                },
                args: vec![argument("a", bit(Area::I, 0, 1)), argument("b", mw10)],
                form: CallForm::Parameters,
            }),
        };
        assert_eq!(
            call.text_named(&symbols()),
            "CALL \"fb_sym\" , \"db_sym\" (\na := \"in_sym\",\nb := \"mw_sym\")"
        );
    }
    /// A block's editor symbol record keeps a DB member path with the DB's
    /// quotes already around its first name (`"DB_X".member`); quoting the
    /// whole again would give `""DB_X".member"`.
    #[test]
    fn a_quoted_path_name_is_not_quoted_again() {
        let mut symbols = GlobalSymbols::default();
        let word = Operand::Cell {
            area: Area::Db,
            width: Width::Word,
            offset: 0,
        };
        let flag = bit(Area::Db, 2, 1);
        let mw = Operand::Cell {
            area: Area::M,
            width: Width::Word,
            offset: 10,
        };
        for (operand, name) in [
            (&word, "\"DB_X\".common.Member"),
            (&flag, "\"DB_X\".flag"),
            (&mw, "\"DB_X\".word"),
        ] {
            symbols.name_address(GlobalAddress::of(operand).unwrap(), name.to_owned());
        }
        assert_eq!(symbolic_db_path("\"DB_X\"", "part"), "\"DB_X\".part");
        assert_eq!(symbol_reference("\"DB_X\".part"), "\"DB_X\".part");
        assert_eq!(symbol_reference("plain"), "\"plain\"");
        let argument = |formal: &str, actual| Argument {
            formal: formal.to_owned(),
            actual,
        };
        let call = Instr {
            offset: 0,
            bytes: Vec::new(),
            label: None,
            kind: InstrKind::Call(Call {
                target: CallTarget::Block {
                    kind: BlockKind::Fc,
                    number: 12,
                },
                args: vec![argument("a", word.clone()), argument("b", flag.clone())],
                form: CallForm::Parameters,
            }),
        };
        let rows = [
            (op(mn!("L"), word, None), "L \"DB_X\".common.Member"),
            (op(mn!("T"), flag, Some("M001")), "M001: T \"DB_X\".flag"),
            (op(mn!("L"), mw, None), "L \"DB_X\".word"),
            (
                call,
                "CALL FC 12 (\na := \"DB_X\".common.Member,\nb := \"DB_X\".flag)",
            ),
        ];
        for (instruction, expected) in rows {
            assert_eq!(instruction.text_named(&symbols), expected);
        }
    }

    #[test]
    fn a_staged_any_pointer_keeps_its_udt_char_array_name_as_a_comment() {
        let mut symbols = GlobalSymbols::default();
        for ty in [
            crate::datatype::DataType::Byte,
            crate::datatype::DataType::Char,
        ] {
            symbols.name_db_any(6, 12, 0, ty.code(), 5, "DB6.ch".into());
        }
        let any = |ty, count| Operand::Any {
            pointer: Box::new(Operand::PointerTo(Box::new(Operand::Qualified {
                db: 6,
                inner: Box::new(Operand::Bit {
                    area: Area::Db,
                    byte: 12,
                    bit: 0,
                }),
            }))),
            ty,
            count,
        };
        assert_eq!(
            symbols.db_path_name(&any(crate::datatype::DataType::Char, 5)),
            Some("DB6.ch")
        );
        assert_eq!(
            symbols.db_path_name(&any(crate::datatype::DataType::Byte, 5)),
            Some("DB6.ch")
        );
        assert_eq!(
            symbols.db_path_name(&any(crate::datatype::DataType::Char, 1)),
            None
        );
    }
}
