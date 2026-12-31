//! Build declaration default literals for composite members (UDT/struct and
//! arrays) from the block's nested `<V p="...">` values.

use super::idpath::collect_direct_block_val_map;
use super::systype::builtin_rid;
use super::systype::{SysField, SysKind, system_fields};
use super::{BlockTextInput, direct_child, direct_members, parse_xml};
use roxmltree::{Document, Node};
use std::collections::{BTreeMap, BTreeSet};

const MAX_LAYOUT_DEPTH: usize = 12;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScalarKind {
    NumberOrBit,
    Other,
}

impl ScalarKind {
    fn missing_text(self) -> (&'static str, bool) {
        match self {
            Self::NumberOrBit => ("0", false),
            Self::Other => ("??", true),
        }
    }
}

enum Layout {
    Scalar(ScalarKind),
    Array {
        lower: i64,
        upper: i64,
        elem: ScalarKind,
    },
    Struct {
        fields: Vec<LayoutField>,
        own_nonzero_defaults: bool,
    },
}

struct LayoutField {
    id: String,
    layout: Layout,
}

fn is_number_or_bit_type(name: &str) -> bool {
    matches!(
        name.trim_matches('"').to_ascii_lowercase().as_str(),
        "bool"
            | "byte"
            | "word"
            | "dword"
            | "lword"
            | "sint"
            | "int"
            | "dint"
            | "lint"
            | "usint"
            | "uint"
            | "udint"
            | "ulint"
            | "real"
            | "lreal"
            | "time"
            | "s5time"
            | "ltime"
    )
}

fn is_scalar_type(name: &str) -> bool {
    let trimmed = name.trim_matches('"');
    let lower = trimmed.to_ascii_lowercase();
    if is_number_or_bit_type(trimmed) {
        return true;
    }
    matches!(
        lower.as_str(),
        "string"
            | "wstring"
            | "char"
            | "wchar"
            | "date"
            | "tod"
            | "time_of_day"
            | "date_and_time"
            | "any"
    )
}

fn scalar_kind_for(name: &str) -> ScalarKind {
    if is_number_or_bit_type(name) {
        ScalarKind::NumberOrBit
    } else {
        ScalarKind::Other
    }
}

fn layout_from_sys(fields: &[SysField]) -> Layout {
    Layout::Struct {
        fields: fields
            .iter()
            .map(|field| LayoutField {
                id: field.id.to_owned(),
                layout: match &field.kind {
                    SysKind::Scalar => Layout::Scalar(ScalarKind::NumberOrBit),
                    SysKind::Array { lower, upper } => Layout::Array {
                        lower: *lower,
                        upper: *upper,
                        elem: ScalarKind::NumberOrBit,
                    },
                    SysKind::Struct(children) => layout_from_sys(children),
                },
            })
            .collect(),
        own_nonzero_defaults: false,
    }
}

fn layout_from_fields(
    members: &[Node<'_, '_>],
    subparts: &[Node<'_, '_>],
    ext_map: &BTreeMap<&str, String>,
    lookup: &BTreeMap<&str, BlockTextInput<'_>>,
    depth: usize,
    own_nonzero_defaults: bool,
) -> Option<Layout> {
    if depth > MAX_LAYOUT_DEPTH {
        return None;
    }
    let mut fields = Vec::new();
    let mut ids = BTreeSet::new();
    for member in members {
        let id = member.attribute("ID").filter(|id| !id.is_empty())?;
        if !ids.insert(id) {
            return None;
        }
        fields.push(LayoutField {
            id: id.to_owned(),
            layout: member_layout(*member, subparts, ext_map, lookup, depth + 1)?,
        });
    }
    Some(Layout::Struct {
        fields,
        own_nonzero_defaults,
    })
}

fn parse_array_element(type_name: &str) -> Option<(i64, i64, &str)> {
    let trimmed = type_name.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("array[") {
        return None;
    }
    let close = trimmed.find(']')?;
    let bounds = trimmed[6..close].trim();
    if bounds.contains(',') {
        return None;
    }
    let (lo, hi) = bounds.split_once("..")?;
    let lower = lo.trim().parse::<i64>().ok()?;
    let upper = hi.trim().parse::<i64>().ok()?;
    if lower > upper {
        return None;
    }
    let after = trimmed[close + 1..].trim_start();
    let after_lower = after.to_ascii_lowercase();
    if !after_lower.starts_with("of") {
        return None;
    }
    let rest = after[2..].trim_start();
    if !after[2..].starts_with(char::is_whitespace) {
        return None;
    }
    let elem = rest.trim().trim_matches('"');
    if elem.is_empty() {
        return None;
    }
    Some((lower, upper, elem))
}

fn member_layout(
    member: Node<'_, '_>,
    subparts: &[Node<'_, '_>],
    ext_map: &BTreeMap<&str, String>,
    lookup: &BTreeMap<&str, BlockTextInput<'_>>,
    depth: usize,
) -> Option<Layout> {
    if depth > MAX_LAYOUT_DEPTH {
        return None;
    }
    let rid = member.attribute("RID").unwrap_or("");
    let raw = member
        .attribute("Type")
        .map(|t| t.trim_matches('"'))
        .filter(|t| !t.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| builtin_rid(rid).map(ToOwned::to_owned))
        .or_else(|| ext_map.get(rid).map(|t| t.trim_matches('"').to_owned()));
    if let Some(raw) = raw.as_deref() {
        if raw.to_ascii_lowercase().starts_with("array[") {
            let (lower, upper, elem_name) = parse_array_element(raw)?;
            if !is_scalar_type(elem_name) {
                // Arrays of structs and arrays of arrays stay unresolved.
                return None;
            }
            return Some(Layout::Array {
                lower,
                upper,
                elem: scalar_kind_for(elem_name),
            });
        }
        if let Some(fields) = system_fields(raw) {
            return Some(layout_from_sys(fields));
        }
        if let Some(target) = lookup.get(raw)
            && let Some(bytes) = target.block_interface
            && let Ok(doc) = parse_xml("layout", "BlockInterface", bytes)
            && let Some(layout) = layout_from_doc(&doc, ext_map, lookup, depth + 1)
        {
            return Some(layout);
        }
        if is_scalar_type(raw) {
            return Some(Layout::Scalar(scalar_kind_for(raw)));
        }
        // A type name the block's own documents do not resolve: keep its values.
        return None;
    }
    if let Some(spi) = member.attribute("SubPartIndex") {
        let idx = spi.parse::<usize>().ok()?;
        let sp = subparts.get(idx)?;
        if sp.attribute("Kind") != Some("Structure") {
            return None;
        }
        let inline_subs = direct_child(*sp, "SubParts")
            .map(|s| s.children().filter(|c| c.is_element()).collect::<Vec<_>>())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| subparts.to_vec());
        return layout_from_fields(
            &direct_members(*sp),
            &inline_subs,
            ext_map,
            lookup,
            depth + 1,
            false,
        );
    }
    // A member with neither a type nor a structure part is not a known scalar.
    Some(Layout::Scalar(ScalarKind::Other))
}

fn layout_from_doc(
    doc: &Document<'_>,
    ext_map: &BTreeMap<&str, String>,
    lookup: &BTreeMap<&str, BlockTextInput<'_>>,
    depth: usize,
) -> Option<Layout> {
    if depth > MAX_LAYOUT_DEPTH {
        return None;
    }
    let main = direct_child(doc.root_element(), "Part")?;
    let own_nonzero_defaults = collect_direct_block_val_map(main)
        .values()
        .any(|value| !is_default_value(value));
    let subparts = direct_child(main, "SubParts")
        .map(|s| s.children().filter(|c| c.is_element()).collect::<Vec<_>>())
        .unwrap_or_default();
    let members = direct_members(main);
    if members.is_empty() {
        return Some(Layout::Struct {
            fields: Vec::new(),
            own_nonzero_defaults,
        });
    }
    layout_from_fields(
        &members,
        &subparts,
        ext_map,
        lookup,
        depth + 1,
        own_nonzero_defaults,
    )
}

fn is_default_value(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("FALSE")
        || trimmed.eq_ignore_ascii_case("T#0MS")
    {
        return true;
    }
    if let Some(hex) = trimmed.strip_prefix("16#") {
        return hex.chars().all(|c| c == '0');
    }
    trimmed.parse::<f64>().is_ok_and(|n| n == 0.0)
}

fn array_indices(prefix: &str, vals: &BTreeMap<String, String>) -> Option<Vec<(i64, String)>> {
    let open = format!("{prefix}[");
    let colon = format!("{prefix}:");
    let mut out = Vec::new();
    for (key, value) in vals {
        if key.starts_with(&colon) {
            return None;
        }
        let Some(rest) = key.strip_prefix(&open) else {
            continue;
        };
        let close = rest.find(']')?;
        if close + 1 != rest.len() {
            return None;
        }
        let idx = rest[..close].parse::<i64>().ok()?;
        out.push((idx, value.clone()));
    }
    out.sort_by_key(|(idx, _)| *idx);
    out.dedup_by_key(|(idx, _)| *idx);
    Some(out)
}

struct Rendered {
    text: String,
    all_default: bool,
    has_any: bool,
    unknown: usize,
    used: Vec<String>,
}

fn render_struct(
    fields: &[LayoutField],
    prefix: &str,
    vals: &BTreeMap<String, String>,
    top: bool,
    _own_nonzero_defaults: bool,
) -> Result<Rendered, ()> {
    let mut parts = Vec::new();
    let mut used = Vec::new();
    let mut all_default = true;
    let mut has_any = false;
    let mut unknown = 0usize;
    for field in fields {
        let child = format!("{prefix}:{}", field.id);
        let rendered = match &field.layout {
            Layout::Scalar(kind) => match vals.get(&child) {
                Some(value) => {
                    used.push(child.clone());
                    Rendered {
                        all_default: is_default_value(value),
                        text: value.clone(),
                        has_any: true,
                        unknown: 0,
                        used: vec![child],
                    }
                }
                None => {
                    let (text, is_unknown) = kind.missing_text();
                    Rendered {
                        all_default: !is_unknown,
                        text: text.to_owned(),
                        has_any: is_unknown,
                        unknown: usize::from(is_unknown),
                        used: Vec::new(),
                    }
                }
            },
            Layout::Array { lower, upper, elem } => {
                let items = array_indices(&child, vals).ok_or(())?;
                if items.is_empty() {
                    Rendered {
                        text: "[]".to_owned(),
                        all_default: true,
                        has_any: false,
                        unknown: 0,
                        used: Vec::new(),
                    }
                } else {
                    let mut expected = *lower;
                    let mut values = Vec::new();
                    let mut default = true;
                    let mut used_keys = Vec::new();
                    for (idx, value) in &items {
                        if *idx != expected || *idx > *upper {
                            return Err(());
                        }
                        used_keys.push(format!("{child}[{idx}]"));
                        default &= is_default_value(value);
                        values.push(value.as_str());
                        expected += 1;
                    }
                    if expected != upper + 1 {
                        return Err(());
                    }
                    let _ = elem;
                    Rendered {
                        all_default: default,
                        text: format!("[{}]", values.join(", ")),
                        has_any: true,
                        unknown: 0,
                        used: used_keys,
                    }
                }
            }
            Layout::Struct {
                fields: children,
                own_nonzero_defaults: child_nonzero,
            } => {
                let r = render_struct(children, &child, vals, false, *child_nonzero)?;
                let can_collapse = !*child_nonzero && r.all_default && r.unknown == 0;
                if can_collapse {
                    Rendered {
                        text: "()".to_owned(),
                        all_default: true,
                        has_any: r.has_any,
                        unknown: 0,
                        used: r.used,
                    }
                } else if !r.has_any {
                    if *child_nonzero {
                        // The nested type has defaults the stored values do
                        // not name; do not invent a literal.
                        return Err(());
                    }
                    Rendered {
                        text: format!("({})", r.text),
                        all_default: false,
                        has_any: false,
                        unknown: r.unknown,
                        used: r.used,
                    }
                } else {
                    r
                }
            }
        };
        all_default &= rendered.all_default;
        has_any |= rendered.has_any;
        unknown += rendered.unknown;
        used.extend(rendered.used);
        parts.push(rendered.text);
    }
    if !has_any && !top {
        return Ok(Rendered {
            text: parts.join(", "),
            all_default,
            has_any: false,
            unknown,
            used,
        });
    }
    Ok(Rendered {
        text: format!("({})", parts.join(", ")),
        all_default,
        has_any,
        unknown,
        used,
    })
}

pub(crate) struct CompositeLiteral {
    pub(crate) text: String,
    pub(crate) used_keys: Vec<String>,
    pub(crate) unknowns: usize,
}

/// Render the default literal of a member whose nested values live under
/// `id_path`, or `None` when no nested values were stored or the layout has a
/// gap the literal cannot represent.
pub(crate) fn composite_default_literal(
    member: Node<'_, '_>,
    subparts: &[Node<'_, '_>],
    ext_map: &BTreeMap<&str, String>,
    lookup: &BTreeMap<&str, BlockTextInput<'_>>,
    id_path: &str,
    vals: &BTreeMap<String, String>,
) -> Option<CompositeLiteral> {
    if id_path.is_empty() {
        return None;
    }
    let descendants = descendant_keys(id_path, vals);
    if descendants.is_empty() {
        return None;
    }
    let layout = member_layout(member, subparts, ext_map, lookup, 0)?;
    let (text, mut used, unknowns) = match layout {
        Layout::Struct {
            fields,
            own_nonzero_defaults,
        } => {
            let r = render_struct(&fields, id_path, vals, true, own_nonzero_defaults).ok()?;
            if !r.has_any {
                return None;
            }
            (r.text, r.used, r.unknown)
        }
        Layout::Array { lower, upper, elem } => {
            let mut items = array_indices(id_path, vals)?;
            if items.is_empty() {
                return None;
            }
            items.sort_by_key(|(idx, _)| *idx);
            let mut expected = lower;
            let mut values = Vec::new();
            let mut used = Vec::new();
            let mut index = 0usize;
            while index < items.len() {
                let (idx, ref value) = items[index];
                if idx != expected || idx > upper {
                    return None;
                }
                if index + 1 < items.len() && items[index + 1].0 == idx {
                    return None;
                }
                used.push(format!("{id_path}[{idx}]"));
                values.push(value.as_str());
                expected += 1;
                index += 1;
            }
            if expected != upper + 1 {
                return None;
            }
            let _ = elem;
            (format!("[{}]", values.join(", ")), used, 0)
        }
        Layout::Scalar(_) => return None,
    };
    let used_set: BTreeSet<String> = used.iter().cloned().collect();
    if descendants.iter().any(|key| !used_set.contains(key)) {
        return None;
    }
    used.sort();
    used.dedup();
    Some(CompositeLiteral {
        text,
        used_keys: used,
        unknowns,
    })
}

pub(crate) fn descendant_keys(prefix: &str, vals: &BTreeMap<String, String>) -> Vec<String> {
    let colon = format!("{prefix}:");
    let bracket = format!("{prefix}[");
    vals.keys()
        .filter(|key| key.starts_with(&colon) || key.starts_with(&bracket))
        .cloned()
        .collect()
}
