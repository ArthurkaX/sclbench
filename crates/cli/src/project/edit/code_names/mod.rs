//! What `M` brings back to a taken STL FB/FC: one AWL source built from the
//! block the project holds now (its code, interface and initial values) and
//! the backup block (its names, declaration comments, title, network titles
//! and line comments). Nothing is written into any project here.

use super::super::core::declarations::{DeclRow, declaration_rows};
use super::super::core::subblocks::{
    code_subblock, declaration_text_subblock, editor_record, info_subblock,
};
use super::super::names::Names;
use super::super::names::moved;
use super::super::stl::Selection;
use super::super::stl::source;
use crate::exit::Failure;
use crate::text::stored_text;
use sclbench_s7p::{Block, BlockType, Language, Subblock, SubblockKind};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// One name left out of the merged source: the backup's name (empty when the
/// present block has a member the backup lacks) and the positional name the
/// present block keeps.
#[derive(Debug, Clone, serde::Serialize, PartialEq, Eq)]
pub struct LeftName {
    pub old: String,
    pub positional: String,
    pub reason: String,
}

/// One comment left out: the backup text and why no equal code line or
/// unchanged member carries it.
#[derive(Debug, Clone, serde::Serialize, PartialEq, Eq)]
pub struct LeftComment {
    pub text: String,
    pub reason: String,
}

/// The merged source and what it brings back.
pub struct Merged {
    pub block: String,
    pub backup: String,
    pub source: String,
    pub hash: String,
    pub names: usize,
    pub comments: usize,
    pub titles: usize,
    pub left_names: Vec<LeftName>,
    pub left_comments: Vec<LeftComment>,
    pub first_difference: Option<String>,
    /// Every top-level and STRUCT member name the merged source declares,
    /// sorted; the write path checks the compiled block against this list.
    pub names_in_source: Vec<String>,
}

fn sha256_hex(text: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(text.as_bytes());
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn type_key(ty: &str) -> String {
    ty.chars()
        .filter(|c| !c.is_ascii_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

#[derive(Debug, Clone)]
struct Node {
    name: String,
    ty: String,
    comment: String,
    kind: super::super::core::declarations::RowKind,
    children: Vec<Node>,
}

#[derive(Debug, Clone)]
struct SectionTree {
    name: String,
    nodes: Vec<Node>,
}

fn parse_nodes(rows: &[DeclRow], at: &mut usize, depth: usize) -> Vec<Node> {
    let mut out = Vec::new();
    while *at < rows.len() {
        let row = &rows[*at];
        if row.depth < depth {
            break;
        }
        if row.depth > depth {
            *at += 1;
            continue;
        }
        *at += 1;
        let children = if *at < rows.len() && rows[*at].depth > depth {
            parse_nodes(rows, at, depth + 1)
        } else {
            Vec::new()
        };
        out.push(Node {
            name: row.name.clone(),
            ty: row.ty.clone(),
            comment: row.comment.clone(),
            kind: row.kind,
            children,
        });
    }
    out
}

fn parse_sections(text: &str) -> Vec<SectionTree> {
    let rows = declaration_rows(text);
    let mut out = Vec::new();
    let mut at = 0;
    while at < rows.len() {
        if rows[at].depth == 0 {
            let name = rows[at].name.clone();
            at += 1;
            let nodes = parse_nodes(&rows, &mut at, 1);
            out.push(SectionTree { name, nodes });
        } else {
            at += 1;
        }
    }
    out
}

struct Match {
    decl: usize,
    position: Vec<usize>,
    name: String,
    comment: String,
}

/// Whether `name` is one of STEP 7's placeholder names (`IN0`, `STAT3`,
/// `TEMP1`, `FIELD0`, `RET_VAL`): a declaration with one still has no name
/// of its own.
fn positional_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    if upper == "RET_VAL" {
        return true;
    }
    ["IN", "OUT", "IO", "STAT", "TEMP", "FIELD"]
        .iter()
        .any(|prefix| {
            upper
                .strip_prefix(prefix)
                .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
        })
}

/// Applies the present block's own declaration text: names, then comments.
fn apply_present_text(interface: &mut sclbench_mc7::Interface, text: &str) {
    interface.apply_declaration_text(text);
    let sections = parse_sections(text);
    let decls = section_declarations(interface);
    let mut used: BTreeMap<String, usize> = BTreeMap::new();
    for section in &sections {
        let Some(indices) = decls.get(&section.name) else {
            continue;
        };
        let nodes: Vec<&Node> = section
            .nodes
            .iter()
            .filter(|n| !(section.name == "VAR_OUTPUT" && n.name.eq_ignore_ascii_case("RET_VAL")))
            .collect();
        let offset = *used.get(&section.name).unwrap_or(&0);
        for (i, node) in nodes.iter().enumerate() {
            let Some(&decl) = indices.get(offset + i) else {
                continue;
            };
            if !node.comment.trim().is_empty() {
                interface.comment_declaration(decl, &node.comment);
            }
            let root = interface
                .declarations()
                .get(decl)
                .map(|d| d.name.clone())
                .unwrap_or_default();
            apply_present_member_comments(interface, &root, &node.children, &[]);
        }
        *used.entry(section.name.clone()).or_default() += nodes.len();
    }
}

fn apply_present_member_comments(
    interface: &mut sclbench_mc7::Interface,
    root: &str,
    nodes: &[Node],
    parent: &[usize],
) {
    for (i, node) in nodes.iter().enumerate() {
        let mut position = parent.to_vec();
        position.push(i);
        if !node.comment.trim().is_empty() {
            interface.comment_member(root, &position, &node.comment);
        }
        apply_present_member_comments(interface, root, &node.children, &position);
    }
}

struct Matched {
    items: Vec<Match>,
    left_names: Vec<LeftName>,
    left_comments: Vec<LeftComment>,
    names: usize,
    comments: usize,
}

fn section_declarations(interface: &sclbench_mc7::Interface) -> BTreeMap<String, Vec<usize>> {
    let mut out: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (index, declaration) in interface.declarations().iter().enumerate() {
        let name = match declaration.section {
            sclbench_mc7::Section::In => "VAR_INPUT",
            sclbench_mc7::Section::Out => "VAR_OUTPUT",
            sclbench_mc7::Section::InOut => "VAR_IN_OUT",
            sclbench_mc7::Section::Stat => "VAR",
            sclbench_mc7::Section::Temp => "VAR_TEMP",
            sclbench_mc7::Section::Return | sclbench_mc7::Section::Other(_) => continue,
        };
        out.entry(name.to_string()).or_default().push(index);
    }
    out
}

fn left_nodes(
    old: &[Node],
    new: &[Node],
    old_prefix: &str,
    new_prefix: &str,
    from: usize,
    reason: &str,
    matched: &mut Matched,
) {
    for i in from..old.len().max(new.len()) {
        let old_node = old.get(i);
        let new_node = new.get(i);
        let old_path = old_node.map(|n| join(old_prefix, &n.name));
        let new_path = new_node.map(|n| join(new_prefix, &n.name));
        let positional = new_node.map(|n| n.name.clone()).unwrap_or_default();
        matched.left_names.push(LeftName {
            old: old_node.map(|n| n.name.clone()).unwrap_or_default(),
            positional,
            reason: reason.to_string(),
        });
        if let Some(node) = old_node
            && !node.comment.is_empty()
        {
            matched.left_comments.push(LeftComment {
                text: format!(
                    "{}: {}",
                    old_path.as_deref().unwrap_or(old_prefix),
                    node.comment
                ),
                reason: reason.to_string(),
            });
        }
        left_nodes(
            old_node.map(|n| n.children.as_slice()).unwrap_or(&[]),
            new_node.map(|n| n.children.as_slice()).unwrap_or(&[]),
            old_path.as_deref().unwrap_or(old_prefix),
            new_path.as_deref().unwrap_or(new_prefix),
            0,
            reason,
            matched,
        );
    }
}

fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        format!("{prefix}.{name}")
    }
}

#[derive(Default)]
struct Layout {
    roots: BTreeMap<usize, (u16, Option<u8>)>,
    members: BTreeMap<(String, Vec<usize>), (u16, Option<u8>)>,
}

fn layout_of(interface: &sclbench_mc7::Interface) -> Layout {
    let mut out = Layout::default();
    for (index, _) in interface.declarations().iter().enumerate() {
        if let Some(address) = interface.declaration_address(index) {
            out.roots.insert(index, address);
        }
    }
    for member in interface.struct_members() {
        out.members.insert(
            (member.root.clone(), member.position),
            (member.byte, member.bit),
        );
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn match_children(
    old: &Node,
    new: &Node,
    old_prefix: &str,
    new_prefix: &str,
    decl: usize,
    parent_position: &[usize],
    old_layout: &Layout,
    new_layout: &Layout,
    matched: &mut Matched,
) {
    let count = old.children.len().min(new.children.len());
    for i in 0..count {
        let a = &old.children[i];
        let b = &new.children[i];
        let old_path = join(old_prefix, &a.name);
        let new_path = join(new_prefix, &b.name);
        let mut position = parent_position.to_vec();
        position.push(i);
        let old_addr = old_layout
            .members
            .get(&(old_prefix.to_string(), position.clone()));
        let new_addr = new_layout
            .members
            .get(&(new_prefix.to_string(), position.clone()));
        let same = type_key(&a.ty) == type_key(&b.ty)
            && a.kind == b.kind
            && old_addr.is_some()
            && old_addr == new_addr;
        if !same {
            left_nodes(
                &old.children[i..=i],
                &new.children[i..=i],
                old_prefix,
                new_prefix,
                0,
                "the interface changed",
                matched,
            );
            continue;
        }
        let own_name = !positional_name(&b.name);
        let restore_name = !own_name && a.name != b.name;
        if restore_name {
            matched.names += 1;
        }
        let name = if restore_name {
            a.name.clone()
        } else {
            b.name.clone()
        };
        let own_comment = !b.comment.trim().is_empty();
        let restore_comment = !own_comment && !a.comment.trim().is_empty();
        if restore_comment {
            matched.comments += 1;
        }
        let comment = if own_comment {
            b.comment.clone()
        } else if restore_comment {
            a.comment.clone()
        } else {
            String::new()
        };
        matched.items.push(Match {
            decl,
            position: position.clone(),
            name,
            comment,
        });
        match_children(
            a, b, &old_path, &new_path, decl, &position, old_layout, new_layout, matched,
        );
    }
    if old.children.len() != new.children.len() {
        left_nodes(
            &old.children[count..],
            &new.children[count..],
            old_prefix,
            new_prefix,
            0,
            "the interface changed",
            matched,
        );
    }
}

fn present_tree(interface: &sclbench_mc7::Interface) -> String {
    interface.var_sections_with_initial_values()
}

fn merge_declarations(
    backup_text: &str,
    interface: &mut sclbench_mc7::Interface,
    backup_interface: &sclbench_mc7::Interface,
    present_text: Option<&str>,
) -> Result<Matched, String> {
    let backup_sections = parse_sections(backup_text);
    if let Some(text) = present_text.filter(|text| !text.trim().is_empty()) {
        apply_present_text(interface, text);
    }
    let present_tree = present_tree(interface);
    let present_sections = parse_sections(&present_tree);
    let decls = section_declarations(interface);
    let old_decls = section_declarations(backup_interface);
    let new_layout = layout_of(interface);
    let old_layout = layout_of(backup_interface);
    let mut matched = Matched {
        items: Vec::new(),
        left_names: Vec::new(),
        left_comments: Vec::new(),
        names: 0,
        comments: 0,
    };
    let mut used: BTreeMap<String, usize> = BTreeMap::new();
    for present in &present_sections {
        let offset = *used.get(&present.name).unwrap_or(&0);
        let Some(indices) = decls.get(&present.name) else {
            continue;
        };
        let old = backup_sections
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(&present.name));
        if let Some(old) = old {
            // `VAR_OUTPUT` carries RET_VAL in a stored text, not in the
            // var_sections output: skip that one entry when matching.
            let old_nodes: Vec<Node> = old
                .nodes
                .iter()
                .filter(|n| {
                    !(present.name == "VAR_OUTPUT" && n.name.eq_ignore_ascii_case("RET_VAL"))
                })
                .cloned()
                .collect();
            let old_indices = old_decls.get(&present.name);
            let count = old_nodes.len().min(present.nodes.len());
            for i in 0..count {
                let a = &old_nodes[i];
                let b = &present.nodes[i];
                let decl = indices.get(offset + i).copied();
                let old_decl = old_indices.and_then(|v| v.get(offset + i)).copied();
                let same_address = decl
                    .zip(old_decl)
                    .and_then(|(decl, old_decl)| {
                        old_layout
                            .roots
                            .get(&old_decl)
                            .zip(new_layout.roots.get(&decl))
                    })
                    .is_some_and(|(a, b)| a == b);
                let same = type_key(&a.ty) == type_key(&b.ty)
                    && a.kind == b.kind
                    && same_address
                    && decl.is_some();
                let Some(decl) = decl.filter(|_| same) else {
                    left_nodes(
                        &old_nodes[i..=i],
                        &present.nodes[i..=i],
                        "",
                        "",
                        0,
                        "the interface changed",
                        &mut matched,
                    );
                    continue;
                };
                let old_path = a.name.clone();
                let new_path = b.name.clone();
                let own_name = !positional_name(&b.name);
                let restore_name = !own_name && a.name != b.name;
                if restore_name {
                    matched.names += 1;
                }
                let name = if restore_name {
                    a.name.clone()
                } else {
                    b.name.clone()
                };
                let own_comment = !b.comment.trim().is_empty();
                let restore_comment = !own_comment && !a.comment.trim().is_empty();
                if restore_comment {
                    matched.comments += 1;
                }
                let comment = if own_comment {
                    b.comment.clone()
                } else if restore_comment {
                    a.comment.clone()
                } else {
                    String::new()
                };
                matched.items.push(Match {
                    decl,
                    position: Vec::new(),
                    name,
                    comment,
                });
                match_children(
                    a,
                    b,
                    &old_path,
                    &new_path,
                    decl,
                    &[],
                    &old_layout,
                    &new_layout,
                    &mut matched,
                );
            }
            if old_nodes.len() != present.nodes.len() {
                left_nodes(
                    &old_nodes[count..],
                    &present.nodes[count..],
                    "",
                    "",
                    0,
                    "the interface changed",
                    &mut matched,
                );
            }
        } else {
            for node in &present.nodes {
                matched.left_names.push(LeftName {
                    old: String::new(),
                    positional: node.name.clone(),
                    reason: "not in the backup".into(),
                });
            }
        }
        *used.entry(present.name.clone()).or_default() += present.nodes.len();
    }
    for section in &backup_sections {
        let Some(indices) = decls.get(&section.name) else {
            continue;
        };
        let _ = indices;
        if present_sections
            .iter()
            .any(|s| s.name.eq_ignore_ascii_case(&section.name))
        {
            continue;
        }
        left_nodes(
            &section.nodes,
            &[],
            "",
            "",
            0,
            "not in the present block",
            &mut matched,
        );
    }
    // Apply names, then comments on the present interface.
    for item in &matched.items {
        if item.position.is_empty() {
            interface.rename_declaration(item.decl, &item.name);
        }
    }
    for item in &matched.items {
        if !item.position.is_empty() {
            let root = matched
                .items
                .iter()
                .find(|m| m.decl == item.decl && m.position.is_empty())
                .map(|m| m.name.as_str());
            if let Some(root) = root {
                interface.rename_member(root, &item.position, &item.name);
            }
        }
    }
    for item in &matched.items {
        if item.comment.trim().is_empty() {
            continue;
        }
        if item.position.is_empty() {
            interface.comment_declaration(item.decl, &item.comment);
        } else if let Some(root) = matched
            .items
            .iter()
            .find(|m| m.decl == item.decl && m.position.is_empty())
            .map(|m| m.name.as_str())
        {
            interface.comment_member(root, &item.position, &item.comment);
        }
    }
    Ok(matched)
}

fn split_comment(line: &str) -> (String, String) {
    let chars: Vec<char> = line.chars().collect();
    let mut code = String::new();
    let mut comment = String::new();
    let mut i = 0;
    let mut quote: Option<char> = None;
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            code.push(c);
            if c == '$' && q == '\'' && i + 1 < chars.len() {
                code.push(chars[i + 1]);
                i += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == '\'' || c == '"' {
            quote = Some(c);
            code.push(c);
            i += 1;
            continue;
        }
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            comment.extend(&chars[i..]);
            break;
        }
        if c == '(' && i + 1 < chars.len() && chars[i + 1] == '*' {
            if let Some(rel) = chars[i + 2..].windows(2).position(|w| w == ['*', ')']) {
                let end = i + 2 + rel + 2;
                comment.extend(&chars[i..end]);
                i = end;
                continue;
            }
            comment.extend(&chars[i..]);
            break;
        }
        code.push(c);
        i += 1;
    }
    (code, comment)
}

#[derive(Clone)]
struct CodeLine {
    lead: std::ops::Range<usize>,
    at: usize,
    code: String,
}

fn code_lines(lines: &[String]) -> (Vec<CodeLine>, std::ops::Range<usize>) {
    let mut out = Vec::new();
    let mut from = 0;
    for (at, line) in lines.iter().enumerate() {
        let code = split_comment(line).0.trim().to_string();
        let title = code
            .strip_prefix("TITLE")
            .is_some_and(|rest| rest.trim_start().starts_with('='));
        if code.is_empty() || title {
            continue;
        }
        out.push(CodeLine {
            lead: from..at,
            at,
            code,
        });
        from = at + 1;
    }
    (out, from..lines.len())
}

fn is_comment_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("//") || trimmed.starts_with("(*")
}

struct CommentTransfer {
    lines: Vec<String>,
    comments: usize,
    titles: usize,
    left: Vec<LeftComment>,
}

fn network_chunks(lines: &[String]) -> Vec<(usize, Option<usize>)> {
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if line.trim().eq_ignore_ascii_case("NETWORK") {
            let mut title = None;
            for (j, next) in lines.iter().enumerate().skip(i + 1) {
                let code = split_comment(next).0.trim().to_string();
                if let Some(rest) = code.strip_prefix("TITLE")
                    && rest.trim_start().starts_with('=')
                {
                    title = Some(j);
                    break;
                }
                if !code.is_empty() {
                    break;
                }
            }
            out.push((i, title));
        }
    }
    out
}

/// The backup network each present network came from, by the code lines both
/// hold: an inserted or deleted network must not shift the titles after it.
/// Networks without a common line pair by number only while the counts agree.
fn pair_networks(
    old: &[CodeLine],
    new: &[CodeLine],
    pairs: &BTreeMap<usize, usize>,
    old_count: usize,
    new_count: usize,
) -> BTreeMap<usize, usize> {
    let numbers = |lines: &[CodeLine]| -> Vec<Option<usize>> {
        let mut network = None;
        lines
            .iter()
            .map(|line| {
                if line.code.eq_ignore_ascii_case("NETWORK") {
                    network = Some(network.map_or(0, |n: usize| n + 1));
                    return None;
                }
                network
            })
            .collect()
    };
    let (old_net, new_net) = (numbers(old), numbers(new));
    let mut votes: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (pi, bi) in pairs {
        if let (Some(n), Some(o)) = (new_net[*pi], old_net[*bi]) {
            *votes.entry((n, o)).or_default() += 1;
        }
    }
    let mut ranked: Vec<_> = votes.into_iter().collect();
    ranked.sort_by_key(|&(pair, count)| (std::cmp::Reverse(count), pair));
    let mut out = BTreeMap::new();
    let mut taken = BTreeSet::new();
    for ((n, o), _) in ranked {
        if !out.contains_key(&n) && taken.insert(o) {
            out.insert(n, o);
        }
    }
    if old_count == new_count {
        for n in 0..new_count {
            if !out.contains_key(&n) && taken.insert(n) {
                out.insert(n, n);
            }
        }
    }
    out
}

/// `present_keys` is the present code under the backup's symbols and block
/// names, `present_original` the present source with its own names, comments
/// and titles, and `present_code` the present code under the backup's names.
/// A comment or title comes back only when the present block lacks one.
fn merge_code_comments(
    backup_code: &[String],
    present_keys: &[String],
    present_original: &[String],
    present_code: &[String],
) -> CommentTransfer {
    let (old, old_tail) = code_lines(backup_code);
    let (new, new_tail) = code_lines(present_code);
    let (original, original_tail) = code_lines(present_original);
    let old_keys: Vec<String> = old.iter().map(|c| c.code.clone()).collect();
    let (keys, _) = code_lines(present_keys);
    let keys = if keys.len() == new.len() { &keys } else { &new };
    let new_keys: Vec<String> = keys.iter().map(|c| c.code.clone()).collect();
    let mut pairs: BTreeMap<usize, usize> = BTreeMap::new();
    for op in similar::capture_diff_slices(similar::Algorithm::Myers, &old_keys, &new_keys) {
        if op.tag() == similar::DiffTag::Equal {
            for i in 0..op.old_range().len() {
                pairs.insert(op.new_range().start + i, op.old_range().start + i);
            }
        }
    }
    let paired_old: BTreeSet<usize> = pairs.values().copied().collect();
    let use_original = original.len() == new.len();
    let (base_lines, base_code, base_tail): (&[String], Vec<CodeLine>, std::ops::Range<usize>) =
        if use_original {
            (present_original, original.clone(), original_tail.clone())
        } else {
            (present_code, new.clone(), new_tail.clone())
        };
    let backup_networks = network_chunks(backup_code);
    let present_networks = network_chunks(present_code);
    let base_networks = network_chunks(base_lines);
    let networks = pair_networks(
        &old,
        &new,
        &pairs,
        backup_networks.len(),
        present_networks.len(),
    );
    let has_title = |text: &str| {
        split_comment(text)
            .0
            .split_once('=')
            .is_some_and(|(_, value)| !value.trim().is_empty())
    };
    let mut titles = 0;
    let mut titled = BTreeSet::new();
    let mut title_replace: BTreeMap<usize, String> = BTreeMap::new();
    for (n, o) in &networks {
        let present_slot = present_networks.get(*n).and_then(|(_, t)| *t);
        let backup_slot = backup_networks.get(*o).and_then(|(_, t)| *t);
        if let (Some(_), Some(backup_at)) = (present_slot, backup_slot) {
            let backup_line = &backup_code[backup_at];
            let backup_has = has_title(backup_line);
            let base_slot = base_networks.get(*n).and_then(|(_, t)| *t);
            let present_own = base_slot.map(|at| base_lines[at].clone());
            let present_has = present_own.as_deref().is_some_and(has_title);
            if present_has {
                if let (Some(at), Some(line)) = (base_slot, present_own) {
                    title_replace.insert(at, line);
                }
            } else if backup_has {
                if let Some(at) = base_slot {
                    title_replace.insert(at, backup_line.clone());
                }
                titles += 1;
            }
            titled.insert(*o);
        }
    }
    let mut inline: Vec<String> = vec![String::new(); new.len()];
    let mut leads: Vec<Vec<String>> = vec![Vec::new(); new.len()];
    let mut comments = 0;
    for pi in 0..new.len() {
        let original_line = base_code.get(pi);
        let original_inline = original_line
            .map(|line| split_comment(&base_lines[line.at]).1)
            .unwrap_or_default();
        let original_leads: Vec<String> = original_line
            .map(|line| {
                base_lines[line.lead.clone()]
                    .iter()
                    .filter(|line| is_comment_line(line))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let (backup_inline, backup_leads) = if let Some(bi) = pairs.get(&pi) {
            let line = &old[*bi];
            let inline = split_comment(&backup_code[line.at]).1;
            let leads = backup_code[line.lead.clone()]
                .iter()
                .filter(|line| is_comment_line(line))
                .cloned()
                .collect();
            (inline, leads)
        } else {
            (String::new(), Vec::new())
        };
        if !original_inline.is_empty() {
            inline[pi] = original_inline;
        } else if !backup_inline.is_empty() {
            inline[pi] = backup_inline;
            comments += 1;
        }
        if !backup_leads.is_empty() && original_leads.is_empty() {
            comments += backup_leads.len();
            leads[pi] = backup_leads;
        }
    }
    let mut left = Vec::new();
    let reason_for = |bi: usize| -> &'static str {
        if new_keys.contains(&old_keys[bi]) {
            "the code differs"
        } else {
            "the line is gone"
        }
    };
    for (bi, line) in old.iter().enumerate() {
        if paired_old.contains(&bi) {
            continue;
        }
        let reason = reason_for(bi);
        let comment = split_comment(&backup_code[line.at]).1;
        if !comment.is_empty() {
            left.push(LeftComment {
                text: comment,
                reason: reason.to_string(),
            });
        }
        for lead in &backup_code[line.lead.clone()] {
            if is_comment_line(lead) {
                left.push(LeftComment {
                    text: lead.trim().to_string(),
                    reason: reason.to_string(),
                });
            }
        }
    }
    for lead in &backup_code[old_tail] {
        if is_comment_line(lead) {
            left.push(LeftComment {
                text: lead.trim().to_string(),
                reason: "no aligned code line".into(),
            });
        }
    }
    for (o, (_, title)) in backup_networks.iter().enumerate() {
        if let Some(at) = title
            && !titled.contains(&o)
            && has_title(&backup_code[*at])
        {
            left.push(LeftComment {
                text: backup_code[*at].trim().to_string(),
                reason: "the network is gone".into(),
            });
        }
    }
    let mut lines =
        Vec::with_capacity(base_lines.len() + leads.iter().map(Vec::len).sum::<usize>());
    for (pi, base_line) in base_code.iter().enumerate() {
        for offset in 0..base_line.lead.len() {
            let at = base_line.lead.start + offset;
            if let Some(replacement) = title_replace.get(&at) {
                lines.push(replacement.clone());
            } else {
                lines.push(base_lines[at].clone());
            }
        }
        lines.extend(leads[pi].iter().cloned());
        let target = &present_code[new[pi].at];
        let code = split_comment(target).0.trim_end().to_string();
        lines.push(if inline[pi].is_empty() {
            code
        } else {
            format!("{code}  {}", inline[pi])
        });
    }
    for offset in 0..base_tail.len() {
        let at = base_tail.start + offset;
        if let Some(replacement) = title_replace.get(&at) {
            lines.push(replacement.clone());
        } else {
            lines.push(base_lines[at].clone());
        }
    }
    CommentTransfer {
        lines,
        comments,
        titles,
        left,
    }
}

fn find_line(lines: &[String], want: &str) -> Option<usize> {
    lines
        .iter()
        .position(|line| line.trim().eq_ignore_ascii_case(want))
}

fn code_region(lines: &[String]) -> Option<(usize, usize)> {
    let begin = find_line(lines, "BEGIN")?;
    let end = lines
        .iter()
        .enumerate()
        .skip(begin + 1)
        .find(|(_, line)| {
            let trim = line.trim();
            trim.starts_with("END_")
        })
        .map(|(i, _)| i)?;
    Some((begin + 1, end))
}

fn label_info(backup: &Block, present_code: &sclbench_s7p::Subblock) -> Option<Vec<u8>> {
    let backup_code = code_subblock(backup)?;
    if backup_code.code.is_empty() || backup_code.code != present_code.code {
        return None;
    }
    let old_net = sclbench_mc7::NetworkTable::parse(&backup_code.extra)?;
    let new_net = sclbench_mc7::NetworkTable::parse(&present_code.extra)?;
    if old_net.code_lengths != new_net.code_lengths || old_net.jump_offsets != new_net.jump_offsets
    {
        return None;
    }
    let info = info_subblock(backup)?;
    if info.timestamp1 != backup_code.timestamp1 {
        return None;
    }
    let labels = sclbench_mc7::NetworkTable::label_names(&info.extra);
    if labels.is_empty() || labels.len() != old_net.jump_offsets.len() {
        return None;
    }
    moved::label_addinfo(&labels)
}

fn info_subblock_for(
    backup: &Block,
    present: &Block,
    present_code: &sclbench_s7p::Subblock,
) -> Option<Subblock> {
    let backup_info = info_subblock(backup);
    if backup_info.is_none() && label_info(backup, present_code).is_none() {
        return None;
    }
    let kind = SubblockKind::info_of(present.kind)?;
    let interface = backup_info
        .map(|info| info.interface.clone())
        .unwrap_or_default();
    let extra = label_info(backup, present_code).unwrap_or_else(|| vec![0, 0]);
    Some(Subblock {
        kind,
        attributes: backup_info.map_or(0, |i| i.attributes),
        instance_access: None,
        language: present.language,
        code: Vec::new(),
        lengths: [0, interface.len(), extra.len()],
        interface,
        extra,
        local_data_length: 0,
        password: 0,
        timestamp1: present_code.timestamp1.clone(),
        timestamp2: present_code.timestamp2.clone(),
        author: Vec::new(),
        family: Vec::new(),
        name: Vec::new(),
        version: Vec::new(),
    })
}

fn backup_name(b: &Block) -> String {
    format!("{}{}", b.kind, b.number)
}

fn refusal(b: &Block) -> Option<String> {
    let name = format!("{}{}", b.kind, b.number);
    if super::super::core::blocks::siemens_author(b) {
        return Some(format!(
            "{name}: Siemens system/standard blocks keep their own source and are not renamed"
        ));
    }
    if matches!(b.kind, BlockType::Sfb | BlockType::Sfc) {
        return Some(format!(
            "{name}: Siemens system block {} keeps its own source and is not renamed",
            b.kind
        ));
    }
    if !matches!(b.kind, BlockType::Fc | BlockType::Fb | BlockType::Ob) {
        return Some(format!(
            "{name}: only an STL FB, FC or OB source can be merged"
        ));
    }
    let Some(code) = code_subblock(b) else {
        return Some(format!("{name}: the block has no code subblock"));
    };
    if code.language != Language::Stl {
        return Some(format!(
            "{name}: the block language is {:?}, not STL (a LAD/FBD block may lose its language and an SCL block its source link)",
            code.language
        ));
    }
    if code.attributes & 0x40 != 0 || super::super::core::blocks::protected_siemens(b) {
        return Some(format!(
            "{name}: KNOW_HOW_PROTECT keeps its source, no names or comments come out of it"
        ));
    }
    if code.attributes & 0x02 != 0 {
        return Some(format!("{name}: standard library blocks are not renamed"));
    }
    None
}

/// Puts the block title and block comment into `lines`: the present block's
/// own when it has one, else the backup's. Returns the titles and comment
/// lines that came back from the backup.
fn merge_block_heading(
    lines: &mut Vec<String>,
    present: Option<&sclbench_mc7::BlockInfo>,
    backup: Option<&sclbench_mc7::BlockInfo>,
) -> (usize, usize) {
    let present_title = present.map(|info| info.title.as_str()).unwrap_or("");
    let backup_title = backup.map(|info| info.title.as_str()).unwrap_or("");
    let (title, title_back) = if !present_title.trim().is_empty() {
        (present_title, 0)
    } else if !backup_title.trim().is_empty() {
        (backup_title, 1)
    } else {
        ("", 0)
    };
    let present_comment = present.map(|info| info.comment.as_str()).unwrap_or("");
    let backup_comment = backup.map(|info| info.comment.as_str()).unwrap_or("");
    let (comment, comment_back) = if !present_comment.trim().is_empty() {
        (present_comment, 0)
    } else if !backup_comment.trim().is_empty() {
        (
            backup_comment,
            backup_comment
                .lines()
                .filter(|line| !line.trim().is_empty())
                .count(),
        )
    } else {
        ("", 0)
    };
    let mut heading = vec![format!("TITLE ={title}")];
    if !comment.is_empty() {
        let body = comment.strip_suffix('\n').unwrap_or(comment);
        for line in body.split('\n') {
            heading.push(format!("//{line}"));
        }
    }
    if let Some(at) = lines
        .iter()
        .position(|line| line.trim_start().starts_with("TITLE ="))
    {
        let mut end = at + 1;
        while end < lines.len() && lines[end].starts_with("//") {
            end += 1;
        }
        lines.splice(at..end, heading);
    }
    (title_back, comment_back)
}

/// Build the merged source of `req.block`; writes nothing to any project.
pub fn merged(req: &Request<'_>) -> Result<Merged, Failure> {
    let project = super::super::open(req.project)?;
    let blocks = super::super::project_blocks(&project, req.folder)?;
    let present = super::super::find_block(&blocks, req.block)
        .cloned()
        .ok_or_else(|| Failure::input(format!("{}: not in the project", req.block)))?;
    if let Some(reason) = refusal(&present) {
        return Err(Failure::input(reason));
    }
    let donor = super::super::offline_names::donors(&project, req.backup)?;
    let backup = donor
        .blocks
        .iter()
        .find(|b| b.kind == present.kind && b.number == present.number)
        .cloned()
        .ok_or_else(|| {
            Failure::input(format!(
                "{}: the backup holds no {}{}",
                req.backup, present.kind, present.number
            ))
        })?;
    if let Some(reason) = refusal(&backup) {
        return Err(Failure::input(format!("backup {reason}")));
    }
    let backup_text_sub = declaration_text_subblock(&backup).cloned().ok_or_else(|| {
        Failure::input(format!(
            "{}: the backup block keeps no declaration text, so there are no names or comments to restore",
            req.backup
        ))
    })?;
    let backup_text = stored_text(&backup_text_sub.code);
    let backup_code = code_subblock(&backup).cloned().ok_or_else(|| {
        Failure::input(format!(
            "{}: the backup block has no code subblock",
            backup_name(&backup)
        ))
    })?;
    let mut backup_interface = sclbench_mc7::Interface::from_ssbpart(&backup_code.interface);
    backup_interface.apply_declaration_text(&backup_text);
    let present_code = code_subblock(&present)
        .cloned()
        .ok_or_else(|| Failure::input(format!("{}: the block has no code subblock", req.block)))?;
    let present_text = declaration_text_subblock(&present).map(|sub| stored_text(&sub.code));
    let present_info = super::super::core::subblocks::block_info(&present);
    let mut interface = sclbench_mc7::Interface::from_ssbpart(&present_code.interface);
    let info = sclbench_mc7::block_info(
        info_subblock(&backup)
            .map(|i| i.interface.as_slice())
            .unwrap_or(&[]),
    );
    let mut matched = merge_declarations(
        &backup_text,
        &mut interface,
        &backup_interface,
        present_text.as_deref(),
    )
    .map_err(Failure::input)?;
    let declaration_text = interface.var_sections_with_initial_values();
    let mut merged_block = present.clone();
    let text_kind = SubblockKind::text_of(present.kind);
    let info_kind = SubblockKind::info_of(present.kind);
    merged_block
        .subblocks
        .retain(|s| Some(s.kind) != text_kind && Some(s.kind) != info_kind);
    let mut text_sub = moved::text_subblock(&present, &declaration_text).ok_or_else(|| {
        Failure::input(format!(
            "{}: the merged declaration text has characters step 7 cannot store",
            req.block
        ))
    })?;
    let same_code = !present_code.code.is_empty()
        && code_subblock(&backup).is_some_and(|b| b.code == present_code.code);
    if same_code {
        text_sub.extra = backup_text_sub.extra.clone();
        text_sub.lengths[2] = text_sub.extra.len();
    }
    merged_block.subblocks.push(text_sub);
    if let Some(info_sub) = info_subblock_for(&backup, &present, &present_code) {
        merged_block.subblocks.push(info_sub);
    }
    let udts = super::super::interfaces::udt_texts_for_project_many(&project, req.folder, &[])?;
    let names = super::super::program_names(req.project, &project, req.folder)?;
    let table = crate::symbols::SymbolTable::for_project(&project);
    let original_selection = Selection::new(&blocks, &udts, &table, &names);
    let original_source = source::source(&present, &original_selection)
        .map_err(Failure::input)?
        .text;
    // What STEP 7 compiles names only what the project holds now: its own
    // symbol table and its blocks' names, positional ones included.
    let mut written_blocks = blocks.clone();
    if let Some(slot) = written_blocks
        .iter_mut()
        .find(|b| b.kind == present.kind && b.number == present.number)
    {
        *slot = merged_block.clone();
    }
    let written = Selection::new(&written_blocks, &udts, &table, &names);
    let present_source = source::source(&merged_block, &written)
        .map_err(Failure::input)?
        .text;
    // The same code under the backup's names, only to find equal lines.
    let mut blocks_with = blocks;
    if let Some(slot) = blocks_with
        .iter_mut()
        .find(|b| b.kind == present.kind && b.number == present.number)
    {
        *slot = merged_block.clone();
    }
    let _borrowed = super::super::names::names_from::borrow_many_used(
        &mut blocks_with,
        std::slice::from_ref(&donor.blocks),
    );
    let editor = super::super::find_block(
        &donor.blocks,
        &format!("{}{}", present.kind, present.number),
    )
    .and_then(editor_record)
    .map(|record| record.symbols)
    .unwrap_or_default();
    let symbols = donor.table.with_editor_symbols(&editor);
    let selection = Selection::new(&blocks_with, &udts, &symbols, &names);
    let key_source = source::source(&merged_block, &selection)
        .map_err(Failure::input)?
        .text;
    let backup_blocks = &donor.blocks;
    let backup_names = Names::default();
    let selection_backup = Selection::new(backup_blocks, &donor.udts, &donor.table, &backup_names);
    let backup_source = source::source(&backup, &selection_backup)
        .map_err(|e| Failure::input(format!("backup: {e}")))?
        .text;

    let mut present_lines: Vec<String> = present_source.lines().map(str::to_string).collect();
    let key_lines: Vec<String> = key_source.lines().map(str::to_string).collect();
    let backup_lines: Vec<String> = backup_source.lines().map(str::to_string).collect();
    let original_lines: Vec<String> = original_source.lines().map(str::to_string).collect();
    let mut codes = 0usize;
    let mut titles = 0usize;
    if let (Some((bs, be)), Some((ps, pe)), Some((os, oe))) = (
        code_region(&backup_lines),
        code_region(&present_lines),
        code_region(&original_lines),
    ) {
        let keys = code_region(&key_lines).map_or(&[][..], |(ks, ke)| &key_lines[ks..ke]);
        let transfer = merge_code_comments(
            &backup_lines[bs..be],
            keys,
            &original_lines[os..oe],
            &present_lines[ps..pe],
        );
        codes = transfer.comments;
        titles += transfer.titles;
        present_lines.splice(ps..pe, transfer.lines);
        matched.left_comments.extend(transfer.left);
    } else {
        // no code region: no line comments can be matched
        for line in &backup_lines {
            let comment = split_comment(line).1;
            if !comment.is_empty() {
                matched.left_comments.push(LeftComment {
                    text: comment,
                    reason: "no aligned code line".into(),
                });
            }
        }
    }
    let (heading_titles, heading_comments) =
        merge_block_heading(&mut present_lines, present_info.as_ref(), info.as_ref());
    let comments = matched.comments + codes + heading_comments;
    let titles_count = titles + heading_titles;
    let mut names_in_source: Vec<String> = interface
        .declarations()
        .iter()
        .map(|d| d.name.clone())
        .collect();
    names_in_source.extend(interface.struct_members().into_iter().map(|m| m.path));
    names_in_source.sort();
    names_in_source.dedup();
    let text = format!("{}\n", present_lines.join("\n"));
    let hash = sha256_hex(&text);
    let first_difference = matched.left_names.first().map(|n| {
        if n.old.is_empty() {
            format!("{} stays positional: {}", n.positional, n.reason)
        } else {
            format!("{} left out: {}", n.old, n.reason)
        }
    });
    Ok(Merged {
        block: format!("{}{}", present.kind, present.number),
        backup: req.backup.to_string(),
        source: text,
        hash,
        names: matched.names,
        comments,
        titles: titles_count,
        left_names: matched.left_names,
        left_comments: matched.left_comments,
        first_difference,
        names_in_source,
    })
}

/// What [`merged`] reads.
pub struct Request<'a> {
    pub project: &'a Path,
    pub block: &'a str,
    pub backup: &'a str,
    pub folder: Option<&'a str>,
}

/// JSON shape for the CLI and the daemon.
pub fn json(m: &Merged) -> serde_json::Value {
    serde_json::json!({
        "block": m.block,
        "backup": m.backup,
        "hash": m.hash,
        "names": m.names,
        "comments": m.comments,
        "titles": m.titles,
        "left_names": m.left_names,
        "left_comments": m.left_comments,
        "first_difference": m.first_difference,
        "names_in_source": m.names_in_source,
        "source": m.source,
    })
}

#[cfg(test)]
mod tests {
    use super::merge_code_comments;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn an_inserted_network_does_not_shift_the_titles_after_it() {
        let old =
            lines("NETWORK\nTITLE =First\nL 1;\nT MW 2;\nNETWORK\nTITLE =Second\nL 3;\nT MW 4;");
        let new = lines(
            "NETWORK\nTITLE =\nL 1;\nT MW 2;\nNETWORK\nTITLE =\nL 9;\nT MW 90;\nNETWORK\nTITLE =\nL 3;\nT MW 4;",
        );
        let merged = merge_code_comments(&old, &new, &new, &new);
        let titles: Vec<&str> = merged
            .lines
            .iter()
            .filter(|l| l.starts_with("TITLE"))
            .map(String::as_str)
            .collect();
        assert_eq!(titles, ["TITLE =First", "TITLE =", "TITLE =Second"]);
        assert_eq!(merged.titles, 2);
        assert!(merged.left.is_empty());
    }

    #[test]
    fn a_deleted_network_leaves_its_title_out() {
        let old =
            lines("NETWORK\nTITLE =First\nL 1;\nT MW 2;\nNETWORK\nTITLE =Second\nL 3;\nT MW 4;");
        let new = lines("NETWORK\nTITLE =\nL 3;\nT MW 4;");
        let merged = merge_code_comments(&old, &new, &new, &new);
        assert_eq!(merged.lines[1], "TITLE =Second");
        assert_eq!(merged.left[0].text, "TITLE =First");
    }

    #[test]
    fn a_line_named_otherwise_now_keeps_its_comment_and_its_present_name() {
        let old = lines("NETWORK\nTITLE =\nL \"Data\".Speed; // speed");
        let keys = lines("NETWORK\nTITLE =\nL \"Data\".Speed;");
        let new = lines("NETWORK\nTITLE =\nL \"Data\".STAT5;");
        let merged = merge_code_comments(&old, &keys, &new, &new);
        assert_eq!(merged.lines[2], "L \"Data\".STAT5;  // speed");
    }
}
