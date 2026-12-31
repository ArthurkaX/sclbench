//! The symbols of a program under the names shown, and where the code uses
//! each.

use super::{BlockEntry, ProgramView, UseLine, Variable};
use crate::project::{
    core::naming::LayerSymbol,
    db::code::program::Program,
    globals::{Symbol, lifted_name, symbols_of},
    lift::lift_ast,
};
use crate::symbols::{SymbolTable, symbol_key};
use sclbench_lift::Note;
use sclbench_s7p::BlockType;
use std::collections::BTreeMap;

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

    /// The layer's name of the symbol `key` (`MW 12`).
    pub fn symbol_name(&self, key: &str) -> Option<&str> {
        self.names.globals().get(key).map(String::as_str)
    }

    /// The symbols the layer names.
    pub(in crate::project) fn layer_symbols(&self) -> impl Iterator<Item = LayerSymbol<'_>> {
        self.names.layer_symbols()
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

    /// The symbol type of every block of the program, by normalized block
    /// key (`DB 182` -> STEP 7's type from the DB's origin).
    pub(in crate::project) fn block_symbol_types(&self) -> BTreeMap<String, String> {
        (self.blocks.iter())
            .filter_map(|block| {
                let key = crate::project::names::symbol_sdf::block_key(block.kind, block.number)?;
                let data_type = crate::project::names::symbol_sdf::block_type(block)?;
                Some((key, data_type))
            })
            .collect()
    }

    /// The program's symbol table as STEP 7 imports it, with the layer's
    /// names (see [`crate::project::names::symbol_sdf`]).
    pub fn sdf(&self) -> String {
        crate::project::names::symbol_sdf::sdf(&self.symbols, &self.names, |db| {
            self.instance_fb(db)
        })
    }

    /// The rows of [`Self::sdf`], for the TIA tag table.
    pub(in crate::project) fn sdf_rows(&self) -> Vec<crate::symbols::TableRow> {
        crate::project::names::symbol_sdf::rows(&self.symbols, &self.names, |db| {
            self.instance_fb(db)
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
    pub(super) fn overlapping_symbols(
        &self,
        key: &str,
    ) -> Vec<(Symbol, crate::project::names::symbol_overlap::Relation)> {
        let Some(asked) =
            symbol_key(key).and_then(|k| crate::project::names::symbol_overlap::span(&k))
        else {
            return Vec::new();
        };
        symbols_of(&self.blocks, &self.udts, &self.symbols, &self.names)
            .into_iter()
            .filter_map(|s| {
                let other = crate::project::names::symbol_overlap::span(&s.variable.var)?;
                Some((
                    s,
                    crate::project::names::symbol_overlap::relation(asked, other)?,
                ))
            })
            .collect()
    }

    pub(super) fn symbol(&self, var: &str) -> Option<(Symbol, Vec<SymbolUse>)> {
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
                    crate::project::find_block(&self.blocks, user)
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

    /// The names lifted SCL may give DB `name` (`DB15`) at the root of a
    /// member's path: its address, and its accepted symbol quoted.
    pub(super) fn lifted_roots(&self, name: &str) -> Vec<String> {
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

/// One variable as the panel proposal checks see it (kept neutral there so
/// the HMI module needs no project import).
fn proposal_variable(v: Variable) -> crate::hmi::propose::ProposalVariable {
    crate::hmi::propose::ProposalVariable {
        var: v.var,
        section: v.section,
        declared: v.declared,
        name: v.name,
        ty: v.ty,
        named_by: v.named_by,
    }
}

fn project_variable(v: &crate::hmi::propose::ProposalVariable) -> Variable {
    Variable {
        var: v.var.clone(),
        section: v.section,
        declared: v.declared.clone(),
        name: v.name.clone(),
        ty: v.ty.clone(),
        named_by: v.named_by.clone(),
    }
}

impl crate::hmi::propose::ProposalProgram for ProgramView {
    fn database_variables(&self, db: u16) -> Option<Vec<crate::hmi::propose::ProposalVariable>> {
        self.variables(&format!("DB{db}"))
            .map(|list| list.into_iter().map(proposal_variable).collect())
    }

    fn symbol_variables(&self) -> Vec<crate::hmi::propose::ProposalVariable> {
        ProgramView::symbol_variables(self)
            .into_iter()
            .map(proposal_variable)
            .collect()
    }

    fn valid_name(
        &self,
        name: &str,
        var: &crate::hmi::propose::ProposalVariable,
    ) -> Option<String> {
        crate::project::names::name_check::valid_name(name, &project_variable(var))
    }

    fn refusal(
        &self,
        name: &str,
        var: &crate::hmi::propose::ProposalVariable,
        variables: &[crate::hmi::propose::ProposalVariable],
    ) -> Option<String> {
        let list: Vec<Variable> = variables.iter().map(project_variable).collect();
        crate::project::names::name_check::refusal(name, &project_variable(var), &list)
    }
}

#[cfg(test)]
mod tests {
    use super::names_address;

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
