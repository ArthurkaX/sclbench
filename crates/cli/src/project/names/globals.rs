//! The program's symbols as the name layer sees them: every input,
//! output, memory, peripheral, timer and counter address and every FC,
//! FB and DB the code uses or the symbol table names. The layer keys them
//! under the block `SYMBOLS` by the address as the table spells it
//! (`M 10.3`, `FB 315`), so `rename`, `propose` and `accept` name them as
//! they name a block's variables.

use super::super::{
    core::subblocks::{code_subblock, network_table},
    interfaces::{block_interface, udt_texts_for_project},
    names::{NONE, Names},
    stl::Selection,
    variables::{Scope, Variable},
};
use crate::{
    exit::Failure,
    symbols::{SymbolTable, symbol_key, symbol_type},
};
use sclbench_mc7::{Area, BlockKind, CallTarget, Constant, Instr, InstrKind, Mnemonic, Operand};
use sclbench_s7p::{Block, BlockType, Language, Project};
use std::collections::BTreeMap;

pub use super::super::names::{SYMBOL, SYMBOLS};

/// One symbol and the blocks whose code uses it.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Symbol {
    #[serde(flatten)]
    pub variable: Variable,
    /// The layer's comment, else the table's; empty for none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub comment: String,
    /// The code blocks that use it, in block order, and how often.
    pub users: Vec<User>,
    /// The constants SCL blocks store into it, by the type their format
    /// is (`INT` for `L 50`): see [`stored_type`].
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub stored: BTreeMap<&'static str, usize>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct User {
    pub block: String,
    pub times: usize,
}

/// The symbols of the program, in key order, named by the project's
/// table and then by `names`.
pub fn symbols(scope: &Scope, names: &Names) -> Result<Vec<Symbol>, Failure> {
    program_symbols(&scope.project, &scope.program, names)
}

/// [`symbols`] of block folder `program` of `project`.
pub fn program_symbols(
    project: &Project,
    program: &str,
    names: &Names,
) -> Result<Vec<Symbol>, Failure> {
    let blocks = super::super::project_blocks(project, Some(program))?;
    let udts = udt_texts_for_project(project, Some(program), None)?;
    let table = SymbolTable::for_project(project);
    Ok(symbols_of(&blocks, &udts, &table, names))
}

/// [`symbols`] of the program whose blocks, UDT texts and symbol table
/// these are.
pub fn symbols_of(
    blocks: &[Block],
    udts: &BTreeMap<u16, String>,
    table: &SymbolTable,
    names: &Names,
) -> Vec<Symbol> {
    let selection = Selection::new(blocks, udts, table, &NONE);
    let mut users: BTreeMap<String, Vec<User>> = BTreeMap::new();
    let mut stored: BTreeMap<String, BTreeMap<&'static str, usize>> = BTreeMap::new();
    for b in blocks {
        let block = format!("{}{}", b.kind, b.number);
        let uses = block_uses(b, &selection);
        for (key, ty) in uses.stores {
            *stored.entry(key).or_default().entry(ty).or_default() += 1;
        }
        for key in uses.keys {
            let list = users.entry(key).or_default();
            match list.last_mut() {
                Some(last) if last.block == block => last.times += 1,
                _ => list.push(User {
                    block: block.clone(),
                    times: 1,
                }),
            }
        }
    }
    for key in table
        .keys()
        .into_iter()
        .chain(names.globals().keys().cloned())
    {
        if let Some(key) = symbol_key(&key) {
            users.entry(key).or_default();
        }
    }
    let named = table.with_layer(names.globals());
    let table_comments = table.comments_by_key();
    let mut users = users.into_iter().collect::<Vec<_>>();
    users.sort_by_cached_key(|(key, _)| order(key));
    users
        .into_iter()
        .map(|(key, users)| {
            let declared = table.name_of(&key).unwrap_or(&key).to_owned();
            let name = named.name_of(&key).unwrap_or(&declared).to_owned();
            let comment = match names.comment(SYMBOLS, &key) {
                "" => table_comments.get(&key).copied().unwrap_or_default(),
                layer => layer,
            }
            .to_owned();
            let ty = names
                .symbol_type(&key)
                .map(str::to_owned)
                .or_else(|| table.data_type_of(&key))
                .unwrap_or_else(|| symbol_type(&key).to_owned());
            Symbol {
                comment,
                stored: stored.remove(&key).unwrap_or_default(),
                variable: Variable {
                    section: SYMBOL,
                    ty,
                    var: key,
                    declared,
                    name,
                    named_by: None,
                },
                users,
            }
        })
        .collect()
}

/// Adds to `list` the FCs, FBs and DBs of `blocks` it lacks, unused and
/// unnamed: a block nothing calls and the table does not name is still
/// one an agent names (`symbols` lists it, `rename SYMBOLS FB12` takes it).
pub fn add_every_block(list: &mut Vec<Symbol>, blocks: &[Block]) {
    let missing = blocks
        .iter()
        .filter(|b| matches!(b.kind, BlockType::Fc | BlockType::Fb | BlockType::Db))
        .filter_map(|b| symbol_key(&format!("{}{}", b.kind, b.number)))
        .filter(|key| !list.iter().any(|s| s.variable.var == *key))
        .collect::<Vec<_>>();
    for key in missing {
        list.push(Symbol {
            comment: String::new(),
            stored: BTreeMap::new(),
            variable: Variable {
                section: SYMBOL,
                ty: symbol_type(&key).to_owned(),
                declared: key.clone(),
                name: key.clone(),
                var: key,
                named_by: None,
            },
            users: Vec::new(),
        });
    }
    list.sort_by_cached_key(|s| order(&s.variable.var));
}

pub use crate::project::core::naming::lifted_name;

/// Adds the address `var` names to the symbols of `list` when `block` is
/// [`SYMBOLS`] and the code does not use it yet: an agent may name an
/// address from the wiring before any block uses it.
pub fn admit_symbol(list: &mut Vec<Variable>, block: &str, var: &str) {
    if !block.trim().eq_ignore_ascii_case(SYMBOLS) {
        return;
    }
    let Some(symbol) = symbol_variable(var) else {
        return;
    };
    if list.iter().any(|v| v.var == symbol.var) {
        return;
    }
    list.push(symbol);
}

/// The variable of the symbol address `var` names, when it parses as one.
pub fn symbol_variable(var: &str) -> Option<Variable> {
    let key = symbol_key(var)?;
    Some(Variable {
        section: SYMBOL,
        ty: symbol_type(&key).to_owned(),
        declared: key.clone(),
        name: key.clone(),
        var: key,
        named_by: None,
    })
}

/// `PIW 256` after `PIW 64`, `DB 100` after `DB 20`: area, then numbers.
fn order(key: &str) -> (String, Vec<u32>) {
    let (area, address) = key.split_once(' ').unwrap_or((key, ""));
    let numbers = address.split('.').filter_map(|n| n.parse().ok()).collect();
    (area.to_owned(), numbers)
}

/// What a block's code does with the symbols.
#[derive(Default)]
struct BlockUses {
    /// The keys of the symbols it uses, once per use.
    keys: Vec<String>,
    /// A constant stored into a symbol by an SCL block, and its type.
    stores: Vec<(String, &'static str)>,
}

/// The symbols block `b`'s code uses, and the constants it stores into
/// them when it is SCL.
fn block_uses(b: &Block, selection: &Selection<'_>) -> BlockUses {
    if !matches!(b.kind, BlockType::Ob | BlockType::Fc | BlockType::Fb) {
        return BlockUses::default();
    }
    let Some(s) = code_subblock(b) else {
        return BlockUses::default();
    };
    let interface = block_interface(b, s, selection.udts, selection.names);
    let decoded = selection.decode(&s.code, &interface, network_table(b, s).as_ref());
    let code = &decoded.instructions;
    BlockUses {
        keys: code.iter().flat_map(instr_keys).collect(),
        stores: match b.language {
            Language::Scl => constant_stores(code),
            _ => Vec::new(),
        },
    }
}

/// `L constant` and the `T address` of each symbol right after it: the
/// address's key and the constant's type. `T` leaves ACCU1 as it is, so
/// S7-SCL stores one constant into several addresses with one `L`
/// (`ID44 := 50; QD40 := 50;` compiled `L L#50`, `T ID 44`, `T QD 40`,
/// oracle lq38a FC50248); a label ends the run, as a jump may reach it
/// with another value.
fn constant_stores(code: &[Instr]) -> Vec<(String, &'static str)> {
    let loads = code
        .iter()
        .enumerate()
        .filter_map(|(at, load)| match &load.kind {
            InstrKind::Op {
                mnemonic: Mnemonic::L,
                operand: Some(Operand::Const(constant)),
            } => Some((at, stored_type(constant)?)),
            _ => None,
        });
    loads
        .flat_map(|(at, ty)| {
            (code[at + 1..].iter())
                .take_while(|store| store.label.is_none())
                .map_while(|store| match &store.kind {
                    InstrKind::Op {
                        mnemonic: Mnemonic::T,
                        operand: Some(target),
                    } => Some(target),
                    _ => None,
                })
                .filter_map(move |target| match target {
                    Operand::Cell { area, .. } if global(*area) => {
                        Some((symbol_key(&target.to_string())?, ty))
                    }
                    _ => None,
                })
        })
        .collect()
}

/// The type a constant's format is. SCL writes a constant into an address
/// in the format of the address's type: into an absolute memory word, a
/// WORD, `W#16#32` whether the source gives `50`, `16#32`,
/// `INT_TO_WORD(50)` or `WORD#50` (oracle lift618); `L 50` stored into
/// one is the INT its symbol makes it. Arithmetic and comparisons tell
/// nothing: `WORD_TO_INT` is no instruction, an absolute word compared as
/// an INT compiles as an INT symbol does.
fn stored_type(constant: &Constant) -> Option<&'static str> {
    let ty = match constant {
        Constant::Int(_) => "INT",
        Constant::Dint(_) => "DINT",
        Constant::Real(_) => "REAL",
        Constant::Time(_) => "TIME",
        Constant::TimeOfDay(_) => "TOD",
        Constant::S5Time(_) => "S5TIME",
        Constant::Date(_) => "DATE",
        Constant::Byte(_) => "BYTE",
        Constant::Word(_) => "WORD",
        Constant::Dword(_) => "DWORD",
        Constant::Char(_) => "CHAR",
        _ => return None,
    };
    Some(ty)
}

/// `stored INT ×2`: the stores of `s` of a type other than the one it
/// shows, the sign that its symbol has another; none when all agree.
pub fn stored_note(s: &Symbol) -> Option<String> {
    let other = s
        .stored
        .iter()
        .filter(|(ty, _)| **ty != s.variable.ty)
        .map(|(ty, n)| match n {
            1 => (*ty).to_owned(),
            n => format!("{ty} ×{n}"),
        })
        .collect::<Vec<_>>();
    (!other.is_empty()).then(|| format!("stored {}", other.join(", ")))
}

fn instr_keys(i: &Instr) -> Vec<String> {
    match &i.kind {
        InstrKind::Op {
            operand: Some(operand),
            ..
        }
        | InstrKind::BlockCall { block: operand, .. } => operand_keys(operand),
        InstrKind::Call(call) => {
            let mut keys = match call.target {
                CallTarget::Block { kind, number } => block_key(kind, number).into_iter().collect(),
                CallTarget::Instance { kind, number, db } => block_key(kind, number)
                    .into_iter()
                    .chain(block_key(BlockKind::Db, db))
                    .collect(),
                CallTarget::Formal { kind, number, .. } => {
                    block_key(kind, number).into_iter().collect()
                }
                CallTarget::Local(_) => Vec::new(),
            };
            keys.extend(call.args.iter().flat_map(|a| operand_keys(&a.actual)));
            keys
        }
        _ => Vec::new(),
    }
}

/// A type a build gives a word the table and the layer leave untyped, as
/// the constants SCL stored into it show; `name` is the symbol it adds
/// when nothing names the word, as STEP 7 types an address only by a row.
#[derive(Debug, PartialEq, Eq)]
pub struct StoredType {
    pub key: String,
    pub ty: &'static str,
    pub stores: usize,
    pub name: Option<String>,
}

/// The types a build gives the untyped words of `symbols` whose every
/// constant store is of one type a word's symbol can give: S7-SCL writes a
/// constant into an absolute word as a WORD (`L W#16#32`) and into one an
/// INT row types, the absolute operand too, as `L 50`; no source without
/// the row compiles that, and with it `INT_TO_WORD` into the word is an
/// error (clean room Q36, oracle lq36a: FC50200, FC50203, FC50205,
/// FC50207, FC50209-13, FC50225, FC50227). The same holds for a double
/// word: untyped it takes `L DW#16#32` and refuses a DINT, TIME or TOD
/// constant, and `DINT_TO_DWORD` of one folds to `L DW#16#..`; only a row
/// of that type compiles `L L#50`, `L T#1S`, `L TOD#12:0:0.000` (clean
/// room Q38, oracle lq38a FC50230-35, FC50238, FC50240, FC50242-43). A
/// REAL is no sign: `REAL_TO_DWORD(1.5)` into an untyped one compiles to
/// `L 1.500000e+00` too (FC50236-37), and a CHAR row's `'A'` is the
/// `L B#16#41` of a byte (FC50255). A word stored once as a WORD and once
/// as an INT is left as it is.
pub fn stored_types(symbols: &[Symbol], table: &SymbolTable, names: &Names) -> Vec<StoredType> {
    let taken = |name: &str| {
        table.names_a_row(name) || (names.globals().values()).any(|n| n.eq_ignore_ascii_case(name))
    };
    symbols
        .iter()
        .filter(|s| !row_types(symbol_type(&s.variable.var)).is_empty())
        .filter(|s| names.symbol_type(&s.variable.var).is_none())
        .filter(|s| table.data_type_of(&s.variable.var).is_none())
        .filter_map(|s| {
            let [(ty, stores)] = s.stored.iter().collect::<Vec<_>>()[..] else {
                return None;
            };
            if !row_types(symbol_type(&s.variable.var)).contains(ty) {
                return None;
            }
            let key = &s.variable.var;
            let named = names.globals().contains_key(key) || table.name_of(key).is_some();
            let name = match named {
                true => None,
                false => Some(format!("Sym_{}", lifted_name(key))).filter(|n| !taken(n)),
            };
            (named || name.is_some()).then(|| StoredType {
                key: key.clone(),
                ty,
                stores: *stores,
                name,
            })
        })
        .collect()
}

/// The types a symbol of an address of `width` (its untyped type) gives
/// that a constant store shows: the formats of `L` into a word an INT,
/// S5TIME or DATE row types (oracle lq36a FC50200, FC50205, FC50207), into
/// a double word a DINT, TIME or TOD row types (lq38a FC50240,
/// FC50242-43); none for a byte.
fn row_types(width: &str) -> &'static [&'static str] {
    match width {
        "WORD" => &["INT", "S5TIME", "DATE"],
        "DWORD" => &["DINT", "TIME", "TOD"],
        _ => &[],
    }
}

/// The symbol keys an operand names: its address, or the DB it is in.
fn operand_keys(operand: &Operand) -> Vec<String> {
    match operand {
        Operand::Bit { area, .. } | Operand::Cell { area, .. } if global(*area) => {
            symbol_key(&operand.to_string()).into_iter().collect()
        }
        Operand::TimerCounter { .. } => symbol_key(&operand.to_string()).into_iter().collect(),
        Operand::Block { kind, number } => block_key(*kind, *number).into_iter().collect(),
        Operand::Qualified { db, .. } => block_key(BlockKind::Db, *db).into_iter().collect(),
        _ => Vec::new(),
    }
}

fn global(area: Area) -> bool {
    matches!(area, Area::I | Area::Q | Area::M | Area::Pi | Area::Pq)
}

fn block_key(kind: BlockKind, number: u16) -> Option<String> {
    let kind = match kind {
        BlockKind::Fb => "FB",
        BlockKind::Fc => "FC",
        BlockKind::Db | BlockKind::Di => "DB",
        _ => return None,
    };
    Some(format!("{kind} {number}"))
}

#[cfg(test)]
mod tests {
    use super::{
        SYMBOL, SYMBOLS, StoredType, Symbol, admit_symbol, constant_stores, order, stored_types,
        symbols_of,
    };
    use crate::project::names::NONE;
    use crate::project::variables::Variable;
    use crate::symbols::{SymbolTable, TableRow};
    use std::collections::BTreeMap;

    /// A symbol the table names has the table's type, which for a memory
    /// word may be `INT`; one only the code or the layer names has its
    /// width's.
    #[test]
    fn a_symbol_has_the_type_the_table_gives_it() {
        let row = |name: &str, address: &str, data_type: &str| TableRow {
            name: name.into(),
            address: address.into(),
            data_type: data_type.into(),
            comment: String::new(),
        };
        let table = SymbolTable::of_rows([
            row("Rate", "MW    12", "INT"),
            row("Mask", "MW    14", "WORD"),
            row("Total", "MD    20", "real"),
            row("Lamp", "M       1.0", "BOOL"),
            row("Drive", "FB     10", "FB     10"),
            row("DriveData", "DB     10", "FB     10"),
        ]);
        let types = symbols_of(&[], &BTreeMap::new(), &table, &NONE)
            .into_iter()
            .map(|s| (s.variable.var, s.variable.ty))
            .collect::<Vec<_>>();
        let want = [
            ("DB 10", "DB"),
            ("FB 10", "FB"),
            ("M 1.0", "BOOL"),
            ("MD 20", "REAL"),
            ("MW 12", "INT"),
            ("MW 14", "WORD"),
        ];
        let want = want
            .iter()
            .map(|(k, t)| ((*k).to_owned(), (*t).to_owned()))
            .collect::<Vec<_>>();
        assert_eq!(types, want);
    }

    #[test]
    fn symbols_are_in_address_order() {
        let mut keys = ["PIW 256", "DB 100", "M 10.3", "DB 20", "M 2.0", "M 10.1"];
        keys.sort_by_cached_key(|key| order(key));
        assert_eq!(
            keys,
            ["DB 20", "DB 100", "M 2.0", "M 10.1", "M 10.3", "PIW 256"]
        );
    }

    #[test]
    fn an_unused_address_can_be_named() {
        // (block, var, listed after)
        let cases = [
            (SYMBOLS, "q4.0", Some("Q 4.0")),
            ("symbols", "FB 7", Some("FB 7")),
            (SYMBOLS, "M 10.3", Some("M 10.3")),
            (SYMBOLS, "speed", None),
            ("FB1", "M 1.0", None),
        ];
        for (block, var, listed) in cases {
            let mut list = Vec::new();
            admit_symbol(&mut list, block, var);
            let got = list.first().map(|v| v.var.as_str());
            assert_eq!(got, listed, "{block} {var}");
        }
    }

    /// A word every constant store shows as one type a word's row gives is
    /// typed and, unnamed, named; one the table types, one stored as two
    /// types, a WORD store and a double word are not (oracle lq36a).
    /// One `L` stores its constant into each address the `T`s right after
    /// it name, up to a label or another instruction (oracle lq38a
    /// FC50248: `L L#50`, `T ID 44`, `T QD 40`); a local or DB cell is no
    /// symbol but keeps the run going.
    #[test]
    fn one_load_is_stored_by_each_transfer_after_it() {
        use sclbench_mc7::{Area, Constant, Instr, InstrKind, Labels, Mnemonic, Operand, Width};
        let op = |mnemonic, operand, label: Option<&str>| Instr {
            offset: 0,
            bytes: Vec::new(),
            label: label.map(Labels::from),
            kind: InstrKind::Op {
                mnemonic,
                operand: Some(operand),
            },
        };
        let cell = |area, offset| Operand::Cell {
            area,
            width: Width::Dword,
            offset,
        };
        let (l, t) = (Mnemonic::L, Mnemonic::T);
        let code = [
            op(l, Operand::Const(Constant::Dint(50)), None),
            op(t, cell(Area::I, 44), None),
            op(t, cell(Area::L, 0), None),
            op(t, cell(Area::Q, 40), None),
            op(t, cell(Area::M, 8), Some("M001")),
            op(l, Operand::Const(Constant::Time(1000)), None),
            op(l, cell(Area::M, 12), None),
            op(t, cell(Area::M, 16), None),
        ];
        assert_eq!(
            constant_stores(&code),
            [("ID 44".to_owned(), "DINT"), ("QD 40".to_owned(), "DINT")]
        );
    }

    #[test]
    fn a_word_stored_as_an_int_is_typed() {
        let table = SymbolTable::of_rows([TableRow {
            name: "Mask".into(),
            address: "MW    14".into(),
            data_type: "WORD".into(),
            comment: String::new(),
        }]);
        let symbol = |key: &str, stored: &[(&'static str, usize)]| Symbol {
            comment: String::new(),
            stored: stored.iter().copied().collect(),
            variable: Variable {
                section: SYMBOL,
                ty: crate::symbols::symbol_type(key).to_owned(),
                var: key.into(),
                declared: key.into(),
                name: key.into(),
                named_by: None,
            },
            users: Vec::new(),
        };
        let symbols = [
            symbol("MW 270", &[("INT", 2)]),
            symbol("PQW 256", &[("INT", 1)]),
            symbol("MW 12", &[("S5TIME", 1)]),
            symbol("MW 14", &[("INT", 1)]),
            symbol("MW 16", &[("INT", 1), ("WORD", 1)]),
            symbol("MW 18", &[("WORD", 3)]),
            symbol("MD 20", &[("REAL", 1)]),
            symbol("MW 22", &[]),
            symbol("MD 24", &[("DINT", 2)]),
            symbol("PQD 260", &[("TIME", 1)]),
            symbol("MD 28", &[("TOD", 1)]),
            symbol("MD 32", &[("DINT", 1), ("DWORD", 1)]),
            symbol("MB 5", &[("CHAR", 1)]),
        ];
        let got = stored_types(&symbols, &table, &NONE);
        let want = |key: &str, ty, stores, name: &str| StoredType {
            key: key.into(),
            ty,
            stores,
            name: Some(name.into()),
        };
        assert_eq!(
            got,
            [
                want("MW 270", "INT", 2, "Sym_MW270"),
                want("PQW 256", "INT", 1, "Sym_PQW256"),
                want("MW 12", "S5TIME", 1, "Sym_MW12"),
                want("MD 24", "DINT", 2, "Sym_MD24"),
                want("PQD 260", "TIME", 1, "Sym_PQD260"),
                want("MD 28", "TOD", 1, "Sym_MD28"),
            ]
        );
    }
}
