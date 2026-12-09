//! The name layer of a `.sclb` on the block interfaces: a variable named
//! there is shown under that name in its block and wherever another block
//! reaches it (a call's formals, an instance's members). Names are known by
//! the positional name of the variable (`STAT3`), which the interface
//! record gives whatever text the block keeps.

use sclbench_db::{NameRow, NameStatus, Store};
use sclbench_mc7::{Interface, MemberRename};
use sclbench_s7p::{Block, BlockType, Subblock};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::Path,
};

/// The block name the layer keeps the program's symbols under.
pub const SYMBOLS: &str = "SYMBOLS";

/// The section a symbol is listed in.
pub const SYMBOL: &str = "SYMBOL";

/// The names of one program's variables: block (`FB105`) → positional name
/// → name.
#[derive(Debug, Clone, Default)]
pub struct Names {
    pub(super) blocks: BTreeMap<String, BTreeMap<String, String>>,
    /// The comments given with the names, keyed as the names.
    comments: BTreeMap<String, BTreeMap<String, String>>,
    /// The data types given with symbols' names (`MW 12` → `INT`), by
    /// symbol key.
    types: BTreeMap<String, String>,
}

/// No names: a project folder, an oracle comparison.
pub static NONE: Names = Names {
    blocks: BTreeMap::new(),
    comments: BTreeMap::new(),
    types: BTreeMap::new(),
};

/// A comment as one line of text, none when it is blank: it is printed
/// after a declaration's `//`.
pub fn one_line(comment: &str) -> Option<String> {
    let line = comment.split_whitespace().collect::<Vec<_>>().join(" ");
    (!line.is_empty()).then_some(line)
}

/// `IO2.STAT17[1].STAT18` as `IO2.STAT17.STAT18`: the elements of an
/// ARRAY OF STRUCT share their members' names.
pub fn plain_path(path: &str) -> String {
    path.split('.')
        .map(|segment| segment.split_once('[').map_or(segment, |(name, _)| name))
        .collect::<Vec<_>>()
        .join(".")
}

/// No symbol names.
static NO_GLOBALS: BTreeMap<String, String> = BTreeMap::new();

/// A symbol the layer names.
pub struct LayerSymbol<'a> {
    /// `MW 12`, `FB 10`.
    pub key: &'a str,
    pub name: &'a str,
    pub data_type: Option<&'a str>,
}

impl Names {
    /// Leaves out the names and comments of the FCs and FBs `kept` rejects
    /// and of the DBs `copied` takes, each with how many names it had. A
    /// build copies such a block as the project holds it, under its
    /// positional names, and a caller or an instance DB naming its variables
    /// by the layer then compiles to no block (upload round e2e6: an STL FB's
    /// formals named by an agent, the instance DB of an FB holding it as a
    /// multi-instance gave none).
    pub fn drop_copied(
        &mut self,
        kept: impl Fn(&str) -> bool,
        copied: impl Fn(&str) -> bool,
    ) -> Vec<(String, usize)> {
        let code = |block: &str| block.starts_with("FC") || block.starts_with("FB");
        let gone: Vec<String> = (self.blocks.keys())
            .filter(|block| (code(block) && !kept(block)) || copied(block))
            .cloned()
            .collect();
        let mut dropped = Vec::new();
        for block in gone {
            let count = self.blocks.remove(&block).map_or(0, |names| names.len());
            self.comments.remove(&block);
            dropped.push((block, count));
        }
        dropped
    }

    /// Leaves out every name and comment of the blocks `gone` selects; the
    /// symbols' (`SYMBOLS`) take their types with them. Returns the blocks
    /// whose names were left out.
    pub fn forget(&mut self, gone: impl Fn(&str) -> bool) -> Vec<String> {
        let blocks: Vec<String> = (self.blocks.keys().chain(self.comments.keys()))
            .filter(|block| gone(block))
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        for block in &blocks {
            self.blocks.remove(block);
            self.comments.remove(block);
        }
        if gone(SYMBOLS) {
            self.types.clear();
        }
        blocks
    }

    /// Gives variable `var` of `block` the name `name` where the layer has
    /// none for it; true when it was given.
    pub fn name_derived(&mut self, block: &str, var: &str, name: &str) -> bool {
        let names = self.blocks.entry(block.to_owned()).or_default();
        match names.contains_key(var) {
            true => false,
            false => names.insert(var.to_owned(), name.to_owned()).is_none(),
        }
    }

    /// Gives variable `var` of `block` the name `name` over the layer's,
    /// for a build whose source compiles only so; the name it had.
    pub fn name_forced(&mut self, block: &str, var: &str, name: &str) -> Option<String> {
        let names = self.blocks.entry(block.to_owned()).or_default();
        names.insert(var.to_owned(), name.to_owned())
    }

    /// Gives symbol `key` the data type `ty` where the layer gives it none;
    /// true when it was given.
    pub fn type_derived(&mut self, key: &str, ty: &str) -> bool {
        match self.types.contains_key(key) {
            true => false,
            false => self.types.insert(key.to_owned(), ty.to_owned()).is_none(),
        }
    }

    /// The name the layer gives variable `var` of `block`, if it does.
    pub fn layer_name(&self, block: &str, var: &str) -> Option<&str> {
        self.blocks.get(block)?.get(var).map(String::as_str)
    }

    /// The names of the program's symbols, by symbol key (`M 10.3`).
    pub fn globals(&self) -> &BTreeMap<String, String> {
        self.blocks.get(SYMBOLS).unwrap_or(&NO_GLOBALS)
    }

    /// The program's symbols the layer names, with the types given, in key
    /// order.
    pub fn layer_symbols(&self) -> impl Iterator<Item = LayerSymbol<'_>> {
        (self.globals().iter()).map(|(key, name)| LayerSymbol {
            key,
            name,
            data_type: self.symbol_type(key),
        })
    }

    /// The rows of `program` with one of `statuses`; a later row wins. A
    /// comment stays with the variable: one given with a name since
    /// replaced holds until another is given; so does a symbol's type.
    pub fn of_rows(rows: &[NameRow], program: &str, statuses: &[NameStatus]) -> Self {
        let mut names = Names::default();
        let replaced = statuses.contains(&NameStatus::Accepted);
        for row in rows.iter().filter(|row| {
            row.var.program == program
                && (statuses.contains(&row.status)
                    || replaced && row.status == NameStatus::Replaced)
        }) {
            if statuses.contains(&row.status) {
                names
                    .blocks
                    .entry(row.var.block.clone())
                    .or_default()
                    .insert(row.var.var.clone(), row.name.clone());
            }
            // a comment explains the variable: a later name without one
            // keeps it
            if let Some(comment) = one_line(&row.comment) {
                names
                    .comments
                    .entry(row.var.block.clone())
                    .or_default()
                    .insert(row.var.var.clone(), comment);
            }
            if !row.data_type.is_empty() && row.var.block == SYMBOLS {
                names
                    .types
                    .insert(row.var.var.clone(), row.data_type.clone());
            }
        }
        names
    }

    /// The data type given with symbol `key`'s name (`MW 12` → `INT`).
    pub fn symbol_type(&self, key: &str) -> Option<&str> {
        self.types.get(key).map(String::as_str)
    }

    /// The comment of variable `var` of `block`, empty for none.
    pub fn comment(&self, block: &str, var: &str) -> &str {
        self.comments
            .get(block)
            .and_then(|c| c.get(var))
            .map_or("", String::as_str)
    }

    /// The comments of block `block`'s variables (`FB105`), by positional
    /// name.
    pub fn comments(&self, block: &str) -> Option<&BTreeMap<String, String>> {
        self.comments.get(block).filter(|c| !c.is_empty())
    }

    /// Renames the declarations of `b` named in the layer. A system block
    /// keeps its names: its formals are the library's.
    pub fn apply(&self, b: &Block, code: &Subblock, interface: &mut Interface) {
        if matches!(b.kind, BlockType::Sfc | BlockType::Sfb) {
            return;
        }
        let Some(names) = self.blocks.get(&format!("{}{}", b.kind, b.number)) else {
            return;
        };
        // the record's declarations in the order the interface lists them
        let positional = Interface::from_ssbpart(&code.interface);
        // members first: they are found under the root's name before it
        // changes
        let mut index_of: HashMap<&str, usize> = HashMap::new();
        for (index, d) in positional.declarations().iter().enumerate() {
            index_of.entry(d.name.as_str()).or_insert(index);
        }
        let members = positional.struct_members();
        let renames = (members.iter())
            .filter_map(|member| {
                let name = names.get(&plain_path(&member.path))?;
                let root = interface
                    .declarations()
                    .get(*index_of.get(member.root.as_str())?)?;
                Some((root.name.clone(), member, name))
            })
            .collect::<Vec<_>>();
        let renames = (renames.iter())
            .map(|(root, member, name)| MemberRename {
                root,
                position: &member.position,
                name,
            })
            .collect::<Vec<_>>();
        interface.rename_members(&renames);
        let comments = self.comments(&format!("{}{}", b.kind, b.number));
        for (index, declaration) in positional.declarations().iter().enumerate() {
            if let Some(name) = names.get(&declaration.name) {
                interface.rename_declaration(index, name);
            }
            if let Some(comment) = comments.and_then(|c| c.get(&declaration.name)) {
                interface.comment_declaration(index, comment);
            }
        }
    }
}

/// The accepted names of every program of the `.sclb` at `path`, by block
/// folder id; none for a project folder.
pub fn accepted(path: &Path) -> Result<BTreeMap<String, Names>, String> {
    accepted_among(path, None)
}

/// The accepted names of the `.sclb` among the ids `only`, when given:
/// the names as they were when those were the accepted ones.
pub fn accepted_among(
    path: &Path,
    only: Option<&BTreeSet<i64>>,
) -> Result<BTreeMap<String, Names>, String> {
    if !crate::project::is_store(path) {
        return Ok(BTreeMap::new());
    }
    let store = Store::open(path).map_err(|e| e.to_string())?;
    // a name accepted then may be replaced by now
    let mut rows = store.names(None).map_err(|e| e.to_string())?;
    rows.retain(|row| match only {
        None => matches!(row.status, NameStatus::Accepted | NameStatus::Replaced),
        Some(ids) => ids.contains(&row.id),
    });
    if only.is_some() {
        rows.iter_mut()
            .for_each(|row| row.status = NameStatus::Accepted);
    }
    let mut programs = BTreeMap::new();
    for row in &rows {
        programs
            .entry(row.var.program.clone())
            .or_insert_with(|| Names::of_rows(&rows, &row.var.program, &[NameStatus::Accepted]));
    }
    Ok(programs)
}

/// The ids of the names accepted and the proposals waiting, for a view
/// that shows the proposals as if accepted (a later one over an earlier).
pub fn with_proposals(path: &Path) -> Result<BTreeSet<i64>, String> {
    if !crate::project::is_store(path) {
        return Ok(BTreeSet::new());
    }
    let store = Store::open(path).map_err(|e| e.to_string())?;
    let rows = store.names(None).map_err(|e| e.to_string())?;
    Ok(rows
        .iter()
        .filter(|row| matches!(row.status, NameStatus::Accepted | NameStatus::Proposed))
        .map(|row| row.id)
        .collect())
}

/// A top-level variable of an FB as its instance DBs show it, and the name
/// the layer gives it.
#[derive(Debug, Clone)]
pub struct RootName {
    /// `STAT3`: what an instance DB without a declaration text shows.
    pub positional: String,
    /// The name the FB's texts give, what a named instance DB shows.
    pub declared: String,
    pub name: String,
}

/// The renamed top-level variables of the FBs named in the layer, by FB
/// number: an instance DB's values and members start with them.
#[derive(Debug, Clone, Default)]
pub struct InstanceNames {
    pub(super) fbs: BTreeMap<u16, Vec<RootName>>,
    /// The global DBs the layer names members of, by number.
    pub(super) dbs: BTreeMap<u32, Vec<RootName>>,
    /// The interface stamps of the project's FBs, which number the members of
    /// an instance nested in another instance; `None` when not known.
    pub(super) stamps: Option<sclbench_mc7::InstanceStamps>,
}

impl InstanceNames {
    /// The renamed variables of FB `number`, which a multi-instance of it
    /// shows below its own name.
    pub fn of_fb(&self, number: u16) -> &[RootName] {
        self.fbs.get(&number).map_or(&[], Vec::as_slice)
    }

    /// The renamed roots of DB `number`, whose interface record is
    /// `ssbpart`: its FB's for an instance, its own for a global DB.
    pub fn of_db(&self, number: u32, ssbpart: &[u8]) -> &[RootName] {
        match sclbench_mc7::db_origin(ssbpart) {
            Some(sclbench_mc7::DbOrigin::Fb(fb)) => self.fbs.get(&fb).map_or(&[], Vec::as_slice),
            Some(sclbench_mc7::DbOrigin::Global | sclbench_mc7::DbOrigin::Udt(_)) => {
                self.dbs.get(&number).map_or(&[], Vec::as_slice)
            }
            _ => &[],
        }
    }
}

/// `path` with each segment renamed whose path from the root (indices
/// left out) `roots` name; its index stays. `declared` picks which name
/// of a variable the path is written in.
pub fn rename_root(path: &mut String, roots: &[RootName], declared: bool) {
    if roots.is_empty() {
        return;
    }
    let mut plain = String::new();
    let mut out = Vec::new();
    for segment in path.split('.') {
        let end = segment.find('[').unwrap_or(segment.len());
        if !plain.is_empty() {
            plain.push('.');
        }
        plain.push_str(&segment[..end]);
        let found = roots.iter().find(|r| match declared {
            true => r.declared == plain,
            false => r.positional == plain,
        });
        out.push(match found {
            Some(found) => format!("{}{}", found.name, &segment[end..]),
            None => segment.to_owned(),
        });
    }
    *path = out.join(".");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copied_blocks_names_are_left_out() {
        let names = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
            pairs
                .iter()
                .map(|(v, n)| (v.to_string(), n.to_string()))
                .collect()
        };
        let mut layer = Names::default();
        layer.blocks.insert(
            "FB10".into(),
            names(&[("IN0", "start"), ("STAT1", "count")]),
        );
        layer
            .blocks
            .insert("FB12".into(), names(&[("IN0", "conn_id")]));
        layer.blocks.insert("FC7".into(), names(&[("IN0", "num")]));
        layer
            .blocks
            .insert("DB12".into(), names(&[("STAT0", "speed")]));
        layer
            .blocks
            .insert(super::SYMBOLS.into(), names(&[("FB 12", "tcon")]));
        layer
            .comments
            .insert("FB12".into(), names(&[("IN0", "connection")]));
        let dropped = layer.drop_copied(|block| block == "FB10", |_| false);
        assert_eq!(dropped, [("FB12".to_owned(), 1), ("FC7".to_owned(), 1)]);
        let left: Vec<&str> = layer.blocks.keys().map(String::as_str).collect();
        assert_eq!(left, ["DB12", "FB10", super::SYMBOLS]);
        assert!(layer.comments.is_empty());
    }

    /// Only the first segment is renamed, and only under the name the DB
    /// shows: declared when its values were named from a text.
    #[test]
    fn an_instance_path_takes_the_name_of_its_root() {
        let roots = [RootName {
            positional: "STAT1".into(),
            declared: "cfg".into(),
            name: "recipe".into(),
        }];
        let roots = [
            roots[0].clone(),
            RootName {
                positional: "STAT1.STAT4".into(),
                declared: "cfg.limit".into(),
                name: "top".into(),
            },
        ];
        let cases = [
            ("STAT1.STAT2", false, "recipe.STAT2"),
            ("STAT1[2].STAT4", false, "recipe[2].top"),
            ("cfg.limit", true, "recipe.top"),
            ("STAT1.STAT4.STAT5", false, "recipe.top.STAT5"),
            ("STAT1[3]", false, "recipe[3]"),
            ("STAT1", false, "recipe"),
            ("STAT10.x", false, "STAT10.x"),
            ("cfg.speed", false, "cfg.speed"),
            ("cfg.speed", true, "recipe.speed"),
            ("STAT1.STAT2", true, "STAT1.STAT2"),
        ];
        for (path, declared, expected) in cases {
            let mut renamed = path.to_owned();
            rename_root(&mut renamed, &roots, declared);
            assert_eq!(renamed, expected, "{path} declared={declared}");
        }
    }
}
