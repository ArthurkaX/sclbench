//! The variables of an FC or FB as the name layer sees them: the
//! positional name that identifies each, the name the project gives it,
//! and the name it is shown under once the layer's names apply.

use super::{
    db_layout::shape_text,
    instance_names::global_db_roots,
    interfaces::block_interface,
    names::{NONE, Names, plain_path, rename_root},
    struct_actuals::MemberName,
    subblocks::code_subblock,
};
use crate::exit::Failure;
use sclbench_mc7::{Interface, Section, TypeShape};
use sclbench_s7p::{Block, Project};
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, Clone, serde::Serialize)]
pub struct Variable {
    /// The positional name (`STAT3`, `RET_VAL`): what names refer to.
    pub var: String,
    /// `VAR_INPUT`, ..., `RETURN` for an FC's result.
    pub section: &'static str,
    /// The name the project's own texts give, or the positional one.
    pub declared: String,
    /// The name shown: `declared` or the accepted name.
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    /// The callee member a STRUCT member is called as, being passed whole to
    /// that formal (`OUT1.OUT4 of FC7`): its name is given there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named_by: Option<String>,
}

impl Variable {
    /// A symbol of the program, not a variable of a block.
    pub fn is_symbol(&self) -> bool {
        self.section == super::names::SYMBOL
    }

    /// Shown under the positional name, and one a name can be given to: an
    /// FC's result keeps `RET_VAL`.
    pub fn is_unnamed(&self) -> bool {
        self.shown_leaf() == self.var_leaf() && self.section != "RETURN"
    }

    /// The path of the STRUCT a member is in; empty for a variable or a
    /// symbol, whose key (`M 10.3`) is no path.
    pub fn parent(&self) -> &str {
        match self.is_symbol() {
            true => "",
            false => self.var.rsplit_once('.').map_or("", |(parent, _)| parent),
        }
    }

    /// The name a new name replaces: a member's last one.
    pub fn shown_leaf(&self) -> &str {
        match self.is_symbol() {
            true => &self.name,
            false => leaf(&self.name),
        }
    }

    /// The positional name a new name may not take: a member's last one.
    pub fn var_leaf(&self) -> &str {
        match self.is_symbol() {
            true => &self.var,
            false => leaf(&self.var),
        }
    }

    /// The name shown once the leaf is `name`.
    pub fn renamed(&self, name: &str) -> String {
        match (self.is_symbol(), self.name.rsplit_once('.')) {
            (false, Some((parent, _))) => format!("{parent}.{name}"),
            _ => name.to_owned(),
        }
    }
}

/// The last name of a path.
fn leaf(path: &str) -> &str {
    path.rsplit_once('.').map_or(path, |(_, leaf)| leaf)
}

/// The program a command works on and its blocks.
pub struct Scope {
    pub program: String,
    pub project: Project,
}

/// The program `folder` selects, or the only live one.
pub fn scope(path: &Path, folder: Option<&str>) -> Result<Scope, Failure> {
    let project = super::open(path)?;
    let program = super::program_id(&project, folder)?;
    Ok(Scope { program, project })
}

/// The members of global DB `b` at every depth under `names`, each shown
/// by the path its declaration text gives with the layer's names in it;
/// none for an instance DB, whose members are its FB's.
pub fn db_variables(
    b: &Block,
    texts: &BTreeMap<String, String>,
    names: &Names,
) -> Option<Vec<Variable>> {
    let s = code_subblock(b)?;
    if !sclbench_mc7::db_origin(&s.interface)?.is_global() {
        return None;
    }
    let roots = global_db_roots(names, b, texts).unwrap_or_default();
    let variables = super::db_source::db_variables(b, s, texts)
        .into_iter()
        .map(|v| {
            let mut name = v.declared.clone();
            rename_root(&mut name, &roots, true);
            let member = &v.member;
            Variable {
                var: v.positional,
                section: "VAR",
                declared: v.declared,
                name,
                ty: member
                    .shape
                    .as_ref()
                    .map_or_else(|| member.ty.declaration_name().to_owned(), shape_text),
                named_by: None,
            }
        });
    Some(variables.collect())
}

/// The variables of block `b` under `names`, in record order; `None` for
/// a block without code. The members of a STRUCT passed whole to a formal
/// are called as `formal` names them, as the lifted code calls them.
pub(crate) fn block_variables(
    b: &Block,
    udts: &BTreeMap<u16, String>,
    names: &Names,
    formal: &[MemberName],
) -> Option<Vec<Variable>> {
    let s = code_subblock(b)?;
    let positional = Interface::from_ssbpart(&s.interface);
    let mut declared = block_interface(b, s, udts, &NONE);
    let mut named = block_interface(b, s, udts, names);
    for f in formal {
        // `root` is the name the lifted code shows: the layer's
        let Some(index) = named.declarations().iter().position(|d| d.name == f.root) else {
            continue;
        };
        if let Some(root) = declared.declarations().get(index).map(|d| d.name.clone()) {
            declared.rename_member(&root, &f.position, &f.name);
        }
        named.rename_member(&f.root, &f.position, &f.name);
    }
    let mut variables = Vec::new();
    for (index, var) in positional.declarations().iter().enumerate() {
        let (Some(d), Some(n)) = (
            declared.declarations().get(index),
            named.declarations().get(index),
        ) else {
            continue;
        };
        variables.push(Variable {
            var: var.name.clone(),
            section: match var.section {
                Section::Return => "RETURN",
                section => section.heading().unwrap_or("?"),
            },
            declared: d.name.clone(),
            name: n.name.clone(),
            ty: named.declared_type(index).unwrap_or_default(),
            named_by: None,
        });
    }
    let mut members = members(&positional, &declared, &named, &variables);
    let mut ordered = Vec::new();
    for root in variables {
        let prefix = format!("{}.", root.var);
        let (own, rest): (Vec<_>, Vec<_>) = members
            .into_iter()
            .partition(|m| m.var.starts_with(&prefix));
        members = rest;
        ordered.push(root);
        ordered.extend(own);
    }
    mark_named_by(&mut ordered, &positional, &named, formal);
    Some(ordered)
}

/// Marks the members whose names `formal` gives.
fn mark_named_by(
    variables: &mut [Variable],
    positional: &Interface,
    named: &Interface,
    formal: &[MemberName],
) {
    let members = positional.struct_members();
    for f in formal {
        let Some(index) = named.declarations().iter().position(|d| d.name == f.root) else {
            continue;
        };
        let Some(root) = positional.declarations().get(index).map(|d| &d.name) else {
            continue;
        };
        let Some(member) = members
            .iter()
            .find(|m| &m.root == root && m.position == f.position)
        else {
            continue;
        };
        let var = plain_path(&member.path);
        if let Some(v) = variables.iter_mut().find(|v| v.var == var) {
            v.named_by = Some(f.formal.clone());
        }
    }
}

/// The STRUCT members of the block's variables, each under its positional
/// path without array indices (`IO2.IO6`, `STAT3.STAT8.STAT9`), as the
/// layer keys it; listed once though reached in several spaces.
fn members(
    positional: &Interface,
    declared: &Interface,
    named: &Interface,
    roots: &[Variable],
) -> Vec<Variable> {
    let mut found: Vec<Variable> = Vec::new();
    for m in positional.struct_members() {
        let var = plain_path(&m.path);
        if found.iter().any(|v| v.var == var) {
            continue;
        }
        let Some(root) = roots.iter().find(|r| r.var == m.root) else {
            continue;
        };
        // a multi-instance's members are the instanced FB's variables, named
        // there; the record lists only some of them, under wrong types
        if is_multi_instance(positional, &m.root) {
            continue;
        }
        let path_in = |interface: &Interface, root_name: &str| {
            interface
                .struct_members()
                .into_iter()
                .find(|other| other.root == root_name && other.position == m.position)
                .map(|other| plain_path(&other.path))
                .unwrap_or_else(|| var.clone())
        };
        found.push(Variable {
            declared: path_in(declared, &root.declared),
            name: path_in(named, &root.name),
            var,
            section: root.section,
            ty: positional
                .declarations()
                .iter()
                .find(|d| d.name == m.root)
                .and_then(|d| d.shape.as_ref())
                .and_then(|shape| shape_at(shape, &m.position))
                .map_or_else(|| m.ty.declaration_name().to_owned(), shape_text),
            named_by: None,
        });
    }
    found
}

/// Whether declaration `root` of `interface` is a multi-instance.
fn is_multi_instance(interface: &Interface, root: &str) -> bool {
    interface
        .declarations()
        .iter()
        .position(|d| d.name == root)
        .is_some_and(|index| interface.multi_instance_of(index).is_some())
}

/// The shape of the member at `position` below a declaration of `shape`;
/// an ARRAY OF STRUCT's members are its element's.
fn shape_at<'a>(shape: &'a TypeShape, position: &[usize]) -> Option<&'a TypeShape> {
    let Some((&first, rest)) = position.split_first() else {
        return Some(shape);
    };
    match shape {
        TypeShape::Struct(fields) => shape_at(fields.get(first)?, rest),
        TypeShape::Array { element, .. } => shape_at(element, position),
        TypeShape::Scalar(_) | TypeShape::String { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(var: &str) -> Variable {
        Variable {
            var: var.to_owned(),
            section: "VAR",
            declared: var.to_owned(),
            name: var.to_owned(),
            ty: String::new(),
            named_by: None,
        }
    }

    /// A variable is unnamed while it shows its positional name; an FC's
    /// result and a member renamed (`OUT1.OUT2` shown as `OUT1.speed`)
    /// are not.
    #[test]
    fn a_variable_is_unnamed_until_its_name_differs() {
        let mut v = root("STAT3");
        assert!(v.is_unnamed());
        v.name = "speed".into();
        assert!(!v.is_unnamed());
        let mut member = root("STRUCT1.STAT2");
        assert!(member.is_unnamed());
        member.name = "STRUCT1.rpm".into();
        assert!(!member.is_unnamed());
        let mut result = root("RET_VAL");
        result.section = "RETURN";
        assert!(!result.is_unnamed());
    }

    /// A multi-instance `STAT0 : FB 400` (BOOL IN, a STRUCT static of two
    /// INTs) and an INT static after it. The record lists the STRUCT's
    /// members below STAT0, but they are FB 400's variables, named there:
    /// the outer block lists none of them.
    #[test]
    fn a_multi_instance_lists_no_members() {
        let interface = Interface::from_ssbpart(&[
            1, 0, 0, 19, 0, 0, 0, 0x15, 0x90, 1, 0x11, 4, 2, 1, 1, 0x11, 4, 2, 5, 4, 5, 4, 5, 4,
        ]);
        let instance = interface.declarations()[0].name.clone();
        assert!(is_multi_instance(&interface, &instance));
        assert!(
            interface
                .struct_members()
                .iter()
                .any(|m| m.root == instance),
            "the record lists members below {instance}"
        );
        let roots = interface
            .declarations()
            .iter()
            .map(|d| root(&d.name))
            .collect::<Vec<_>>();
        let found = members(&interface, &interface, &interface, &roots);
        assert!(found.is_empty(), "{found:?}");
    }
}
