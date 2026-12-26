//! The shape of a STRUCT as a declaration tree, from a lifted declaration
//! or from the lines of a source's STRUCT, and the UDT source of one.
//! Names do not count in a shape: two STRUCTs lie alike when their members
//! have the same types, nesting, array bounds and STRING lengths (initial
//! values ignored).

use sclbench_lift::{DeclType, VarDecl};
use std::collections::BTreeMap;

/// A member, or a whole STRUCT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::project) struct Node {
    pub name: String,
    /// `ARRAY [1 .. 3 ] OF` before a STRUCT: an ARRAY OF STRUCT.
    pub array: Option<String>,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::project) enum Kind {
    /// The type as written, whitespace and case free to differ.
    Leaf(String),
    Struct(Vec<Node>),
}

/// Spaces and case are no part of a type.
fn norm(text: &str) -> String {
    let squeezed: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    squeezed.to_ascii_uppercase()
}

impl Node {
    pub fn of_decl(decl: &VarDecl) -> Node {
        match &decl.ty {
            DeclType::Named(ty) => Node {
                name: decl.name.clone(),
                array: None,
                kind: Kind::Leaf(ty.clone()),
            },
            DeclType::Struct { array, members } => Node {
                name: decl.name.clone(),
                array: array.as_ref().map(|a| format!("{a} OF")),
                kind: Kind::Struct(members.iter().map(Node::of_decl).collect()),
            },
        }
    }

    pub fn members(&self) -> &[Node] {
        match &self.kind {
            Kind::Struct(members) => members,
            Kind::Leaf(_) => &[],
        }
    }

    pub fn is_struct(&self) -> bool {
        matches!(self.kind, Kind::Struct(_))
    }

    /// The member `position` leads to (empty: this one).
    pub fn at(&self, position: &[usize]) -> Option<&Node> {
        match position.split_first() {
            None => Some(self),
            Some((first, rest)) => self.members().get(*first)?.at(rest),
        }
    }

    /// The shape of what the node holds, its ARRAY included.
    pub fn shape(&self) -> String {
        let array = self.array.as_deref().map(norm).unwrap_or_default();
        format!("{array}{}", self.body_shape())
    }

    /// The shape of the node without its own ARRAY: a leaf's type, or a
    /// STRUCT's members.
    pub fn body_shape(&self) -> String {
        match &self.kind {
            Kind::Leaf(ty) => norm(ty),
            Kind::Struct(members) => {
                let parts: Vec<String> = members.iter().map(Node::shape).collect();
                format!("STRUCT({})", parts.join(","))
            }
        }
    }

    /// Whether a `STRING [n]` shorter than the default 254 lies below.
    pub fn holds_short_string(&self) -> bool {
        match &self.kind {
            Kind::Leaf(ty) => short_string(ty),
            Kind::Struct(members) => members.iter().any(Node::holds_short_string),
        }
    }

    /// The name-layer key of every member below by its position relative
    /// to this node: the names from `prefix` down, as the node holds them.
    pub fn keys(&self, prefix: &str) -> BTreeMap<Vec<usize>, String> {
        let mut out = BTreeMap::new();
        self.collect_keys(prefix, &mut Vec::new(), &mut out);
        out
    }

    fn collect_keys(
        &self,
        prefix: &str,
        at: &mut Vec<usize>,
        out: &mut BTreeMap<Vec<usize>, String>,
    ) {
        for (index, member) in self.members().iter().enumerate() {
            at.push(index);
            let key = format!("{prefix}.{}", member.name);
            member.collect_keys(&key, at, out);
            out.insert(at.clone(), key);
            at.pop();
        }
    }

    /// Every member below, with its position relative to this node.
    pub fn below(&self) -> Vec<(Vec<usize>, &Node)> {
        let mut out = Vec::new();
        self.collect_below(&mut Vec::new(), &mut out);
        out
    }

    fn collect_below<'n>(&'n self, at: &mut Vec<usize>, out: &mut Vec<(Vec<usize>, &'n Node)>) {
        for (index, member) in self.members().iter().enumerate() {
            at.push(index);
            out.push((at.clone(), member));
            member.collect_below(at, out);
            at.pop();
        }
    }
}

/// `STRING[12]`, `ARRAY[1..2] OF STRING[8]`; not a plain `STRING`.
fn short_string(ty: &str) -> bool {
    let text = norm(ty);
    let Some(at) = text.find("STRING[") else {
        return false;
    };
    let digits: String = text[at + 7..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse::<u32>().is_ok_and(|n| n < 254)
}

/// The tree of the STRUCT the lines hold (the first line that is just
/// `STRUCT`), with the lines each member takes by its position from the
/// STRUCT. `None` for lines that are not "Generate source"'s STRUCT.
/// The lines each member takes, by position from the STRUCT.
pub(in crate::project) type Spans = BTreeMap<Vec<usize>, (usize, usize)>;

pub(in crate::project) fn parse_lines(lines: &[String]) -> Option<(Node, Spans)> {
    let start = lines
        .iter()
        .position(|l| code(l).eq_ignore_ascii_case("STRUCT"))?;
    let mut spans = BTreeMap::new();
    let mut next = start + 1;
    let members = parse_members(lines, &mut next, &mut Vec::new(), &mut spans)?;
    let root = Node {
        name: String::new(),
        array: None,
        kind: Kind::Struct(members),
    };
    Some((root, spans))
}

fn code(line: &str) -> &str {
    sclbench_mc7::split_comment(line).0.trim()
}

fn parse_members(
    lines: &[String],
    next: &mut usize,
    at: &mut Vec<usize>,
    spans: &mut Spans,
) -> Option<Vec<Node>> {
    let mut out: Vec<Node> = Vec::new();
    while let Some(line) = lines.get(*next) {
        let text = code(line);
        *next += 1;
        if text.to_ascii_uppercase().starts_with("END_STRUCT") {
            return Some(out);
        }
        if text.is_empty() {
            continue;
        }
        let (name, rest) = text.split_once(':')?;
        let (name, rest) = (name.trim().to_owned(), rest.trim());
        let start = *next - 1;
        at.push(out.len());
        let opens = rest.to_ascii_uppercase().ends_with("STRUCT");
        let node = match opens {
            true => {
                let head = rest[..rest.len() - "STRUCT".len()].trim();
                Node {
                    name,
                    array: (!head.is_empty()).then(|| head.to_owned()),
                    kind: Kind::Struct(parse_members(lines, next, at, spans)?),
                }
            }
            false => {
                let ty = rest.split(":=").next().unwrap_or(rest);
                Node {
                    name,
                    array: None,
                    kind: Kind::Leaf(ty.trim().trim_end_matches(';').trim().to_owned()),
                }
            }
        };
        spans.insert(at.clone(), (start, *next - 1));
        at.pop();
        out.push(node);
    }
    None
}

/// The STRUCT as a UDT body, in the spelling of "Generate source": one
/// line a member, a tab after each, `names` (by position from the STRUCT)
/// called as the UDT calls them.
pub(in crate::project) fn udt_lines(
    body: &Node,
    names: &BTreeMap<Vec<usize>, String>,
    init: &BTreeMap<Vec<usize>, String>,
) -> Vec<String> {
    let mut lines = vec!["  STRUCT \t".to_owned()];
    member_lines(body, &mut Vec::new(), names, init, 3, &mut lines);
    lines.push("  END_STRUCT ;\t".to_owned());
    lines
}

fn member_lines(
    parent: &Node,
    at: &mut Vec<usize>,
    names: &BTreeMap<Vec<usize>, String>,
    init: &BTreeMap<Vec<usize>, String>,
    indent: usize,
    lines: &mut Vec<String>,
) {
    let pad = " ".repeat(indent);
    for (index, member) in parent.members().iter().enumerate() {
        at.push(index);
        let name = names.get(at.as_slice()).unwrap_or(&member.name);
        match &member.kind {
            Kind::Leaf(ty) => match init.get(at.as_slice()) {
                Some(value) => lines.push(format!("{pad}{name} : {ty} := {value};\t")),
                None => lines.push(format!("{pad}{name} : {ty} ;\t")),
            },
            Kind::Struct(_) => {
                let array = member
                    .array
                    .as_deref()
                    .map_or(String::new(), |a| format!("{a} "));
                lines.push(format!("{pad}{name} : {array}STRUCT \t"));
                member_lines(member, at, names, init, indent + 1, lines);
                lines.push(format!("{pad}END_STRUCT ;\t"));
            }
        }
        at.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_owned).collect()
    }

    const TEXT: &str = "DATA_BLOCK DB 5\n  STRUCT \t\n   A : STRUCT \t\n    X : INT ;\t\n    Y : STRING  [12 ];\t\n   END_STRUCT ;\t\n   B : ARRAY  [1 .. 2 ] OF STRUCT \t\n    Z : REAL ;\t\n   END_STRUCT ;\t\n  END_STRUCT ;\t\nBEGIN\n";

    #[test]
    fn a_struct_text_parses_to_its_tree_and_lines() {
        let (root, spans) = parse_lines(&lines(TEXT)).expect("a STRUCT");
        assert_eq!(root.members().len(), 2);
        assert_eq!(
            root.members()[1].array.as_deref(),
            Some("ARRAY  [1 .. 2 ] OF")
        );
        assert_eq!(spans[&vec![0]], (2, 5));
        assert_eq!(spans[&vec![1, 0]], (7, 7));
        assert!(root.members()[0].holds_short_string());
        assert!(!root.members()[1].holds_short_string());
    }

    #[test]
    fn shapes_ignore_names_spaces_and_case_but_not_lengths() {
        let (a, _) = parse_lines(&lines(TEXT)).expect("a STRUCT");
        let other = TEXT
            .replace("X :", "P :")
            .replace("STRING  [12 ]", "string[12]");
        let (b, _) = parse_lines(&lines(&other)).expect("a STRUCT");
        assert_eq!(a.shape(), b.shape());
        let longer = TEXT.replace("[12 ]", "[13 ]");
        let (c, _) = parse_lines(&lines(&longer)).expect("a STRUCT");
        assert_ne!(a.shape(), c.shape());
    }

    #[test]
    fn a_udt_body_takes_the_names_given() {
        let (root, _) = parse_lines(&lines(TEXT)).expect("a STRUCT");
        let names = BTreeMap::from([(vec![0, 1], "len".to_owned())]);
        let out = udt_lines(&root, &names, &BTreeMap::new());
        assert_eq!(out[0], "  STRUCT \t");
        assert!(out.contains(&"    len : STRING  [12 ] ;\t".to_owned()));
        assert!(out.contains(&"   B : ARRAY  [1 .. 2 ] OF STRUCT \t".to_owned()));
    }

    #[test]
    fn a_udt_member_with_an_initial_value_is_written_with_it() {
        let (root, _) = parse_lines(&lines(TEXT)).expect("a STRUCT");
        let init = BTreeMap::from([(vec![0, 1], "'ab'".to_owned())]);
        let out = udt_lines(&root, &BTreeMap::new(), &init);
        assert!(
            out.contains(&"    Y : STRING  [12 ] := 'ab';\t".to_owned()),
            "{out:?}"
        );
    }
}
