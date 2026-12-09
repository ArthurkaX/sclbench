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
        (mn!("OPN"), Operand::Block { kind, number })
            if matches!(kind, BlockKind::Db | BlockKind::Di) =>
        {
            symbols.block(*kind, *number)
        }
        (mn!("UC") | mn!("CC"), Operand::Block { kind, number })
            if !matches!(kind, BlockKind::Db | BlockKind::Di) =>
        {
            symbols.block(*kind, *number)
        }
        _ => symbols.address(operand),
    }
}

/// The operand's text, a DB member under its DB's symbol
/// (`"DB_X".s.w`) when there is one.
pub(crate) fn operand_text(operand: &Operand, symbols: Option<&GlobalSymbols>) -> String {
    if let Operand::DbPath { path, address } = operand
        && let Some(symbol) = symbols.and_then(|s| s.block(BlockKind::Db, address.db))
    {
        return symbolic_db_path(symbol, path);
    }
    operand.to_string()
}

/// `"DB_X".s.w`: the member `path` of the DB named `symbol`. A first
/// component that reads as an address is escaped as in `DB891.#ab` (oracle
/// cat_esc2); no oracle run shows the symbolic form with such a name yet.
pub fn symbolic_db_path(symbol: &str, path: &str) -> String {
    let escape = if reads_as_address(path) { "#" } else { "" };
    format!("\"{symbol}\".{escape}{path}")
}

impl Instr {
    /// Label, mnemonic and operand without indentation. An unknown
    /// instruction shows its bytes only, unless it carries a label.
    pub fn text(&self) -> String {
        self.render(None)
    }

    /// The text with the global symbols in place of the blocks and
    /// addresses they name (`symbols` says where).
    pub fn text_named(&self, symbols: &GlobalSymbols) -> String {
        self.render(Some(symbols))
    }

    fn render(&self, symbols: Option<&GlobalSymbols>) -> String {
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
                Some(name) => format!("{mnemonic} \"{name}\""),
                None => format!("{mnemonic} {}", operand_text(operand, symbols)),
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
                let _ = call.write(&mut text, symbols);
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
                    Some(name) => format!("{mnemonic} \"{name}\""),
                    None => format!("{mnemonic} {block}"),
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
        self.write(f, None)
    }
}

impl Call {
    /// The call after `CALL`, with the global symbols of its blocks and
    /// actuals when there are `symbols`.
    fn write(&self, out: &mut impl fmt::Write, symbols: Option<&GlobalSymbols>) -> fmt::Result {
        let block = |kind, number| symbols.and_then(|s| s.block(kind, number));
        let named = match self.target {
            CallTarget::Block { kind, number } => block(kind, number),
            _ => None,
        };
        match (&self.target, self.form) {
            _ if let Some(name) = named => write!(out, "\"{name}\"")?,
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
                    Some(name) => write!(out, "\"{name}\"")?,
                    None => write!(out, "{kind} {number}")?,
                }
                match block(BlockKind::Db, *db) {
                    Some(name) => write!(out, " , \"{name}\"")?,
                    None => write!(out, " , DB {db}")?,
                }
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
                        Some(name) => write!(out, "{} := \"{name}\"", argument.formal)?,
                        None => write!(
                            out,
                            "{} := {}",
                            argument.formal,
                            operand_text(&argument.actual, symbols)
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
                op(mn!("OPN"), block(BlockKind::Di, 7), Some("M002")),
                "M002: OPN \"db_sym\"",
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
}
