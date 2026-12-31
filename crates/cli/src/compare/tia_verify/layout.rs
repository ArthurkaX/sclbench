//! Lays out the member a symbolic path names, using the build's own sources:
//! a global DB through `sclbench_mc7::layout`, an instance DB through its
//! FB's declaration sections, a temporary through the block's VAR_TEMP.

use sclbench_mc7::layout::{Field, Shape, layout_text};
use sclbench_mc7::{DataType, parse_interface_text};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub(crate) struct Resolved {
    pub byte: usize,
    pub bit: u8,
    pub size: usize,
    pub is_bool: bool,
    pub container: bool,
}

pub(crate) struct BuildSources {
    pub files: BTreeMap<String, String>,
}

impl BuildSources {
    pub fn new() -> Self {
        Self {
            files: BTreeMap::new(),
        }
    }

    pub fn insert(&mut self, name: &str, text: String) {
        self.files.insert(name.to_ascii_uppercase(), text);
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.files
            .get(&name.to_ascii_uppercase())
            .map(String::as_str)
    }

    fn udts(&self) -> BTreeMap<u16, String> {
        let mut out = BTreeMap::new();
        for (name, text) in &self.files {
            if let Some(rest) = name.strip_prefix("UDT")
                && let Ok(n) = rest.parse::<u16>()
            {
                out.insert(n, text.clone());
            }
        }
        out
    }
}

/// Returns the source text of the FB an instance DB belongs to, when present.
pub(crate) fn instance_fb_source<'a>(
    sources: &'a BuildSources,
    db_source: &str,
) -> Option<&'a str> {
    let fb = db_instance_fb_number(db_source)?;
    sources.get(&format!("FB{fb}"))
}

fn db_instance_fb_number(source: &str) -> Option<u16> {
    for line in source.lines() {
        let trimmed = line.trim();
        let up = trimmed.to_ascii_uppercase();
        if up.starts_with("BEGIN") {
            break;
        }
        let mut parts = up.split_whitespace();
        if let Some(first) = parts.next()
            && first == "FB"
            && let Some(num) = parts.next()
            && let Ok(n) = num.parse::<u16>()
        {
            return Some(n);
        }
    }
    None
}

fn fb_number_type(ty: &str) -> Option<String> {
    let compact: String = ty.chars().filter(|c| !c.is_whitespace()).collect();
    let up = compact.to_ascii_uppercase();
    let num = up.strip_prefix("FB")?;
    (!num.is_empty() && num.bytes().all(|b| b.is_ascii_digit())).then_some(up)
}

fn render_node(
    parsed: &sclbench_mc7::ParsedInterfaceText,
    idx: usize,
    sources: &BuildSources,
    visiting: &mut BTreeSet<String>,
    out: &mut String,
) {
    let node = &parsed.nodes[idx];
    if node.children.is_empty() {
        if let Some(fb_name) = fb_number_type(&node.ty)
            && !visiting.contains(&fb_name)
            && let Some(fb_src) = sources.get(&fb_name)
        {
            visiting.insert(fb_name.clone());
            let fb_parsed = parse_interface_text(fb_src);
            out.push_str(&format!("{} : STRUCT\n", node.name));
            for section in ["VAR_INPUT", "VAR_OUTPUT", "VAR_IN_OUT", "VAR"] {
                let roots: Vec<usize> = fb_parsed
                    .roots
                    .iter()
                    .filter(|(name, _)| name.eq_ignore_ascii_case(section))
                    .map(|(_, i)| *i)
                    .collect();
                for &child in &roots {
                    render_node(&fb_parsed, child, sources, visiting, out);
                }
            }
            out.push_str("END_STRUCT;\n");
            visiting.remove(&fb_name);
            return;
        }
        out.push_str(&format!("{} : {};\n", node.name, node.ty));
    } else {
        out.push_str(&format!("{} : {}\n", node.name, node.ty));
        for &child in &node.children {
            render_node(parsed, child, sources, visiting, out);
        }
        out.push_str("END_STRUCT;\n");
    }
}

fn render_section(
    parsed: &sclbench_mc7::ParsedInterfaceText,
    roots: &[usize],
    sources: &BuildSources,
    visiting: &mut BTreeSet<String>,
) -> String {
    let mut out = String::from("STRUCT\n");
    for &idx in roots {
        render_node(parsed, idx, sources, visiting, &mut out);
    }
    out.push_str("END_STRUCT\n");
    out
}

fn field_end(field: &Field) -> usize {
    match field.shape {
        Shape::Scalar(DataType::Bool) => field.byte + 1,
        _ => field.byte + field.size,
    }
}

fn section_size(fields: &[Field]) -> usize {
    let end = fields.iter().map(field_end).max().unwrap_or(0);
    (end + 1) & !1
}

type SectionLayouts = Vec<(String, usize, Vec<Field>)>;

fn fb_section_layouts(
    fb_name: &str,
    source: &str,
    sources: &BuildSources,
    udts: &BTreeMap<u16, String>,
) -> (SectionLayouts, Option<String>) {
    let parsed = parse_interface_text(source);
    let order = ["VAR_INPUT", "VAR_OUTPUT", "VAR_IN_OUT", "VAR"];
    let mut out = Vec::new();
    let mut base = 0usize;
    let mut visiting = BTreeSet::new();
    visiting.insert(fb_name.to_ascii_uppercase());
    for section in order {
        let roots: Vec<usize> = parsed
            .roots
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case(section))
            .map(|(_, idx)| *idx)
            .collect();
        if roots.is_empty() {
            continue;
        }
        let text = render_section(&parsed, &roots, sources, &mut visiting);
        match layout_text(&text, udts) {
            Ok(fields) => {
                out.push((section.to_owned(), base, fields.clone()));
                base += section_size(&fields);
            }
            Err(e) => {
                return (
                    out,
                    Some(format!(
                        "the FB's {section} declarations do not lay out: {e}"
                    )),
                );
            }
        }
    }
    (out, None)
}

#[derive(Clone, Debug)]
struct Segment {
    name: String,
    indices: Vec<i64>,
}

fn parse_path(path: &str) -> Option<Vec<Segment>> {
    let mut segments = Vec::new();
    for part in path.split('.') {
        if part.is_empty() {
            return None;
        }
        let name_end = part.find('[').unwrap_or(part.len());
        let name = part[..name_end].to_ascii_uppercase();
        if name.is_empty() {
            return None;
        }
        let mut indices = Vec::new();
        let mut rest = &part[name_end..];
        while !rest.is_empty() {
            let inner = rest.strip_prefix('[')?;
            let close = inner.find(']')?;
            let value: i64 = inner[..close].parse().ok()?;
            indices.push(value);
            rest = &inner[close + 1..];
        }
        segments.push(Segment { name, indices });
    }
    Some(segments)
}

fn array_extent(shape: &Shape) -> Option<Vec<(i32, i32)>> {
    match shape {
        Shape::Array { bounds, .. } => Some(bounds.clone()),
        _ => None,
    }
}

fn resolve_fields(fields: &[Field], add: usize, segs: &[Segment]) -> Option<Resolved> {
    let first = segs.first()?;
    let field = fields
        .iter()
        .find(|f| f.name.eq_ignore_ascii_case(&first.name))?;
    let mut elem_offset = 0usize;
    let mut elem_index = 0usize;
    let mut element_shape: Option<Shape> = None;
    let mut element_count = 1usize;
    if !first.indices.is_empty() {
        let bounds = array_extent(&field.shape)?;
        if bounds.len() != first.indices.len() {
            return None;
        }
        let extents: Vec<usize> = bounds
            .iter()
            .map(|(lo, hi)| usize::try_from(hi - lo + 1).ok())
            .collect::<Option<Vec<_>>>()?;
        let count: usize = extents.iter().try_fold(1usize, |a, &b| a.checked_mul(b))?;
        element_count = count;
        let mut remaining = count;
        for (dim, &(lo, _)) in bounds.iter().enumerate() {
            let rel = first.indices[dim].checked_sub(i64::from(lo))?;
            if rel < 0 || rel as usize >= extents[dim] {
                return None;
            }
            remaining /= extents[dim];
            elem_index = elem_index.checked_add((rel as usize).checked_mul(remaining)?)?;
            let stride = (field.size / count.max(1)) * remaining;
            elem_offset = elem_offset.checked_add((rel as usize).checked_mul(stride)?)?;
        }
        if let Shape::Array { element, .. } = &field.shape {
            element_shape = Some((**element).clone());
        }
    }
    if segs.len() == 1 {
        if !first.indices.is_empty() {
            let shape = element_shape?;
            let size = field.size / element_count.max(1);
            let is_bool = matches!(shape, Shape::Scalar(DataType::Bool));
            let container = matches!(shape, Shape::Struct | Shape::Array { .. });
            if is_bool {
                let total_bit = field.bit as usize + elem_index;
                return Some(Resolved {
                    byte: field.byte + add + total_bit / 8,
                    bit: (total_bit % 8) as u8,
                    size: 0,
                    is_bool: true,
                    container: false,
                });
            }
            return Some(Resolved {
                byte: field.byte + add + elem_offset,
                bit: 0,
                size,
                is_bool: false,
                container,
            });
        }
        let is_bool = matches!(field.shape, Shape::Scalar(DataType::Bool));
        return Some(Resolved {
            byte: field.byte + add,
            bit: if is_bool { field.bit } else { 0 },
            size: if is_bool { 0 } else { field.size },
            is_bool,
            container: field.is_container() || matches!(field.shape, Shape::Array { .. }),
        });
    }
    let child_name = &segs[1].name;
    let child = field
        .children
        .iter()
        .find(|f| f.name.eq_ignore_ascii_case(child_name))?
        .clone();
    let add2 = if first.indices.is_empty() {
        add
    } else {
        add + elem_offset
    };
    resolve_fields(std::slice::from_ref(&child), add2, &segs[1..])
}

fn resolve_in_section(fields: &[Field], base: usize, segments: &[Segment]) -> Option<Resolved> {
    let first = segments.first()?;
    let present = fields
        .iter()
        .any(|f| f.name.eq_ignore_ascii_case(&first.name));
    if !present {
        return None;
    }
    resolve_fields(fields, base, segments)
}

/// Resolves the member `path` of DB `db` from the build's sources.
pub(crate) fn resolve_db_member(
    sources: &BuildSources,
    db: &str,
    path: &str,
) -> Result<Resolved, String> {
    let source = sources
        .get(db)
        .ok_or_else(|| format!("{db} is not in the build folder"))?;
    let segments = parse_path(path).ok_or_else(|| format!("path {path} cannot be read"))?;
    let udts = sources.udts();
    if let Some(fb) = db_instance_fb_number(source) {
        let fb_name = format!("FB{fb}");
        let fb_source = sources.get(&fb_name).ok_or_else(|| {
            format!("{db} is an instance DB of {fb_name}, which is not in the build folder")
        })?;
        let (sections, layout_error) = fb_section_layouts(&fb_name, fb_source, sources, &udts);
        for (_, base, fields) in &sections {
            if let Some(found) = resolve_in_section(fields, *base, &segments) {
                return Ok(found);
            }
        }
        if let Some(why) = layout_error {
            return Err(format!("{db}: {path}: {why}"));
        }
        return Err(format!(
            "{db}: {path} is not a member of {}'s interface",
            fb_name
        ));
    }
    let fields =
        layout_text(source, &udts).map_err(|e| format!("{db} declarations do not lay out: {e}"))?;
    resolve_in_section(&fields, 0, &segments)
        .ok_or_else(|| format!("{db}: {path} is not a member of its declaration"))
}

/// Resolves the temporary `path` of a block's VAR_TEMP section.
pub(crate) fn resolve_temp_member(
    sources: &BuildSources,
    block_source: &str,
    path: &str,
) -> Result<Resolved, String> {
    let segments = parse_path(path).ok_or_else(|| format!("path {path} cannot be read"))?;
    let parsed = parse_interface_text(block_source);
    let roots: Vec<usize> = parsed
        .roots
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("VAR_TEMP"))
        .map(|(_, idx)| *idx)
        .collect();
    if roots.is_empty() {
        return Err("the block has no VAR_TEMP declarations".to_owned());
    }
    let mut visiting = BTreeSet::new();
    let text = render_section(&parsed, &roots, sources, &mut visiting);
    let udts = sources.udts();
    let fields = layout_text(&text, &udts)
        .map_err(|e| format!("the block's VAR_TEMP declarations do not lay out: {e}"))?;
    resolve_in_section(&fields, 0, &segments)
        .ok_or_else(|| format!("{path} is not a temporary of the block"))
}
