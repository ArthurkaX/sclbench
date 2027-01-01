//! Resolve colon-separated numeric member ID paths across BlockInterface trees
//! (inline structs, array indices, nested UDTs, multi-instance BlockSource FBs,
//! and inline main/Payload/Root/<Member> wrappers).

use super::systype::{SysField, SysKind, system_fields};
use super::{BlockTextInput, direct_child, direct_children, direct_members, quote_if_needed};
use roxmltree::{Document, Node};
use std::collections::BTreeMap;

pub(crate) struct IdTree<'a, 'input> {
    pub(crate) nodes: BTreeMap<&'a str, Node<'a, 'input>>,
    pub(crate) subparts: Vec<Node<'a, 'input>>,
    pub(crate) ext_map: BTreeMap<&'a str, &'a str>,
}

pub(crate) fn direct_values_elements<'a, 'input>(part: Node<'a, 'input>) -> Vec<Node<'a, 'input>> {
    let Some(payload) = direct_child(part, "Payload") else {
        return Vec::new();
    };
    payload
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "V")
        .collect()
}

pub(crate) fn build_external_raw_map<'a, 'input>(
    bi_root: Node<'a, 'input>,
) -> BTreeMap<&'a str, &'a str> {
    let mut map = BTreeMap::new();
    for node in bi_root.descendants() {
        if node.is_element()
            && node.tag_name().name() == "External"
            && let (Some(rid), Some(name)) = (node.attribute("RID"), node.attribute("Name"))
        {
            map.insert(rid, name);
        }
    }
    map
}

pub(crate) fn collect_direct_block_vals(main_part: Node<'_, '_>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut cands = vec![main_part];
    if let Some(subs) = direct_child(main_part, "SubParts") {
        cands.extend(subs.children().filter(|c| c.is_element()));
    }
    for part in cands {
        if part.attribute("Kind") != Some("Values") {
            continue;
        }
        for v in direct_values_elements(part) {
            let key = v
                .attribute("p")
                .or_else(|| v.attribute("ID"))
                .or_else(|| v.attribute("id"))
                .unwrap_or("");
            if key.is_empty() {
                continue;
            }
            if let Some(val) = v.attribute("v") {
                out.push((key.to_owned(), val.to_owned()));
            }
        }
    }
    out
}

pub(crate) fn collect_direct_block_val_map(main_part: Node<'_, '_>) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for (k, v) in collect_direct_block_vals(main_part) {
        map.insert(k, v);
    }
    map
}

const SECTION_KINDS: &[&str] = &[
    "InputSection",
    "OutputSection",
    "InOutSection",
    "StaticSection",
    "TempSection",
    "ConstantSection",
    "ReturnSection",
];

const WRAPPER_NAMES: &[&str] = &[
    "Input", "Output", "InOut", "Static", "Temp", "Constant", "Return",
];

/// A BlockSource part: its section members, plus the members nested inside
/// the interface wrapper members (`Input`, `Output`, ... `Constant`), which
/// value paths address by their own IDs. Nested `Structure`/`DataTypeSource`
/// parts are reached through a member's `SubPartIndex`, not as top-level
/// trees.
fn flatten_blocksource<'a, 'input>(
    sp: Node<'a, 'input>,
    ext_map: &BTreeMap<&'a str, &'a str>,
    fallback_subs: &[Node<'a, 'input>],
) -> IdTree<'a, 'input> {
    let sp_subs = direct_child(sp, "SubParts")
        .map(|s| s.children().filter(|c| c.is_element()).collect::<Vec<_>>())
        .unwrap_or_else(|| fallback_subs.to_vec());
    let mut nodes = BTreeMap::new();
    for member in direct_members(sp) {
        let kids = direct_children(member, "Member");
        if kids.is_empty() {
            let name = member.attribute("Name").unwrap_or("");
            if !WRAPPER_NAMES.contains(&name)
                && let Some(id) = member.attribute("ID")
            {
                nodes.insert(id, member);
            }
        } else {
            for child in kids {
                if let Some(id) = child.attribute("ID") {
                    nodes.insert(id, child);
                }
            }
        }
    }
    for sec in &sp_subs {
        if sec
            .attribute("Kind")
            .is_some_and(|k| SECTION_KINDS.contains(&k))
        {
            for member in direct_members(*sec) {
                if let Some(id) = member.attribute("ID") {
                    nodes.insert(id, member);
                }
            }
        }
    }
    IdTree {
        nodes,
        subparts: sp_subs,
        ext_map: ext_map.clone(),
    }
}

pub(crate) fn build_section_id_trees<'a, 'input>(
    bi_doc: &'a Document<'input>,
) -> Vec<IdTree<'a, 'input>> {
    let root = bi_doc.root_element();
    let Some(main) = direct_child(root, "Part") else {
        return Vec::new();
    };
    let ext_map = build_external_raw_map(root);
    let subparts = direct_child(main, "SubParts")
        .map(|s| s.children().filter(|c| c.is_element()).collect::<Vec<_>>())
        .unwrap_or_default();
    if main.attribute("Kind") == Some("BlockSource") {
        return vec![flatten_blocksource(main, &ext_map, &subparts)];
    }
    let mut nodes = BTreeMap::new();
    for member in direct_members(main) {
        if let Some(id) = member.attribute("ID") {
            nodes.insert(id, member);
        }
    }
    if !nodes.is_empty() {
        return vec![IdTree {
            nodes,
            subparts,
            ext_map,
        }];
    }
    let mut trees = Vec::new();
    for sp in &subparts {
        if sp.attribute("Kind") == Some("BlockSource") {
            trees.push(flatten_blocksource(*sp, &ext_map, &subparts));
            continue;
        }
        let mut sp_nodes = BTreeMap::new();
        for member in direct_members(*sp) {
            if let Some(id) = member.attribute("ID") {
                sp_nodes.insert(id, member);
            }
        }
        let sp_subs = direct_child(*sp, "SubParts")
            .map(|s| s.children().filter(|c| c.is_element()).collect::<Vec<_>>())
            .unwrap_or_else(|| subparts.clone());
        if !sp_nodes.is_empty() {
            trees.push(IdTree {
                nodes: sp_nodes,
                subparts: sp_subs,
                ext_map: ext_map.clone(),
            });
        }
    }
    trees
}

fn split_array_suffix(seg: &str) -> (&str, &str) {
    if let Some(bracket) = seg.find('[')
        && seg.ends_with(']')
        && seg[..bracket].chars().all(|c| c.is_ascii_digit())
    {
        return (&seg[..bracket], &seg[bracket..]);
    }
    (seg, "")
}

fn strip_array_prefix(type_name: &str) -> &str {
    let trimmed = type_name.trim_matches('"');
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("array[")
        && let Some(close) = trimmed.find(']')
    {
        let after = trimmed[close + 1..].trim_start();
        if after.len() >= 3 && after[..2].eq_ignore_ascii_case("of") {
            let rest = after[2..].trim_start();
            if after[2..].starts_with(char::is_whitespace) {
                return rest.trim_matches('"');
            }
        }
    }
    trimmed
}

pub(crate) fn resolve_sys_path(p_str: &str, fields: &[SysField]) -> Option<String> {
    if p_str.is_empty() {
        return None;
    }
    let (seg, rest) = match p_str.split_once(':') {
        Some((s, r)) => (s, r),
        None => (p_str, ""),
    };
    let (mid, sub) = split_array_suffix(seg);
    let field = fields.iter().find(|field| field.id == mid)?;
    let qname = format!("{}{sub}", quote_if_needed(field.name));
    if rest.is_empty() {
        return Some(qname);
    }
    match &field.kind {
        SysKind::Struct(children) => {
            resolve_sys_path(rest, children).map(|tail| format!("{qname}.{tail}"))
        }
        _ => None,
    }
}

pub(crate) fn resolve_id_path(
    p_str: &str,
    nodes: &BTreeMap<&str, Node<'_, '_>>,
    subparts: &[Node<'_, '_>],
    ext_map: &BTreeMap<&str, &str>,
    lookup: &BTreeMap<&str, BlockTextInput<'_>>,
    depth: usize,
) -> Option<String> {
    if p_str.is_empty() || depth > 12 {
        return None;
    }
    let (seg, rest) = match p_str.split_once(':') {
        Some((s, r)) => (s, r),
        None => (p_str, ""),
    };
    let (mid, sub) = split_array_suffix(seg);
    let member = *nodes.get(mid)?;
    let name = member.attribute("Name").unwrap_or("");
    let qname = format!("{}{sub}", quote_if_needed(name));
    if rest.is_empty() {
        return Some(qname);
    }

    let mut inline = BTreeMap::new();
    for child in direct_children(member, "Member") {
        if let Some(id) = child.attribute("ID") {
            inline.insert(id, child);
        }
    }
    if !inline.is_empty()
        && let Some(tail) = resolve_id_path(rest, &inline, subparts, ext_map, lookup, depth + 1)
    {
        return Some(format!("{qname}.{tail}"));
    }

    if let Some(spi) = member.attribute("SubPartIndex")
        && let Ok(idx) = spi.parse::<usize>()
        && let Some(sp) = subparts.get(idx)
    {
        let sp_subs_node = direct_child(*sp, "SubParts");
        let sp_subs = sp_subs_node
            .map(|s| s.children().filter(|c| c.is_element()).collect::<Vec<_>>())
            .unwrap_or_else(|| subparts.to_vec());
        if sp.attribute("Kind") == Some("BlockSource") && sp_subs_node.is_some() {
            for sec in &sp_subs {
                let mut sec_nodes = BTreeMap::new();
                for child in direct_members(*sec) {
                    if let Some(id) = child.attribute("ID") {
                        sec_nodes.insert(id, child);
                    }
                }
                if sec_nodes.is_empty() {
                    continue;
                }
                let sec_subs = direct_child(*sec, "SubParts")
                    .map(|s| s.children().filter(|c| c.is_element()).collect::<Vec<_>>())
                    .unwrap_or_else(|| sp_subs.clone());
                if let Some(tail) =
                    resolve_id_path(rest, &sec_nodes, &sec_subs, ext_map, lookup, depth + 1)
                {
                    return Some(format!("{qname}.{tail}"));
                }
            }
        } else {
            let mut sp_nodes = BTreeMap::new();
            for child in direct_members(*sp) {
                if let Some(id) = child.attribute("ID") {
                    sp_nodes.insert(id, child);
                }
            }
            if let Some(tail) =
                resolve_id_path(rest, &sp_nodes, &sp_subs, ext_map, lookup, depth + 1)
            {
                return Some(format!("{qname}.{tail}"));
            }
        }
    }

    let rid = member.attribute("RID").unwrap_or("");
    let raw_type = member
        .attribute("Type")
        .map(|t| t.trim_matches('"'))
        .filter(|t| !t.is_empty())
        .or_else(|| ext_map.get(rid).copied())
        .unwrap_or("");
    let type_name = strip_array_prefix(raw_type);
    if let Some(target) = lookup.get(type_name)
        && let Some(target_bi) = target.block_interface
        && let Ok(target_text) = std::str::from_utf8(target_bi)
        && let Ok(target_doc) = Document::parse(target_text)
    {
        for tree in build_section_id_trees(&target_doc) {
            if let Some(tail) = resolve_id_path(
                rest,
                &tree.nodes,
                &tree.subparts,
                &tree.ext_map,
                lookup,
                depth + 1,
            ) {
                return Some(format!("{qname}.{tail}"));
            }
        }
    }
    if let Some(fields) = system_fields(type_name)
        && let Some(tail) = resolve_sys_path(rest, fields)
    {
        return Some(format!("{qname}.{tail}"));
    }
    None
}
