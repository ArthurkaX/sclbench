//! Names of a moved FC/FB pair: the donor's declaration names laid over
//! the upload's own interface record. The donor text is never cloned into
//! the block: its title, comments, initial values, attributes and type
//! spellings stay the donor's. Only names by position, section and type
//! cross, and only where the record's type shape agrees. Labels cross on
//! equal code and networks with a donor info stamp that matches its code,
//! as a label-only info subblock, never the donor's info with its comments
//! and editor record.

use super::super::core::{
    naming::{Names, plain_path},
    subblocks::{code_subblock, declaration_text, info_subblock},
};
use crate::text::cp1252_missing;
use sclbench_mc7::{
    Bounds, DeclaredType, Interface, NetworkTable, ParsedInterfaceText, TypeShape,
    parse_interface_text,
};
use sclbench_s7p::{Block, Subblock, SubblockKind};
use std::collections::{BTreeMap, BTreeSet};

/// The overlay names for upload `block` from `donor`, or `None` when no
/// name differs from the upload's positional one.
pub(super) fn names(
    block: &Block,
    donor: &Block,
    donor_udts: &BTreeMap<u16, String>,
) -> Option<Names> {
    let code = code_subblock(block)?;
    let text = declaration_text(donor)?;
    if text.trim().is_empty() {
        return None;
    }
    let parsed = parse_interface_text(&text);
    let positional = Interface::from_ssbpart(&code.interface);
    let sections_all = ["VAR_INPUT", "VAR_OUTPUT", "VAR_IN_OUT", "VAR", "VAR_TEMP"];
    let mut roots_by_section: BTreeMap<&'static str, Vec<usize>> = BTreeMap::new();
    for section in sections_all {
        let roots = parsed
            .roots
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case(section))
            .map(|&(_, index)| index)
            .collect();
        roots_by_section.insert(section, roots);
    }
    let pos_paths = positional_paths(&positional);
    let block_key = format!("{}{}", block.kind, block.number);
    let mut walker = Walker {
        udts: donor_udts,
        pos_paths: &pos_paths,
        block_key: &block_key,
        layer: Names::default(),
        changed: false,
        open: BTreeSet::new(),
    };
    let mut cursors: BTreeMap<&str, usize> = BTreeMap::new();
    for declaration in positional.declarations() {
        let Some(section) = section_key(declaration.section) else {
            continue;
        };
        let cursor = cursors.entry(section).or_default();
        let index = roots_by_section
            .get(section)
            .and_then(|roots| roots.get(*cursor))
            .copied();
        *cursor += 1;
        if let Some(index) = index {
            walker.walk(
                &parsed,
                index,
                declaration.shape.as_ref(),
                &declaration.name,
                &[],
            );
        }
    }
    walker.changed.then_some(walker.layer)
}

/// Every positional path a declaration or member can be named by, keyed
/// by its root and member positions.
fn positional_paths(positional: &Interface) -> BTreeMap<(String, Vec<usize>), String> {
    let mut paths: BTreeMap<(String, Vec<usize>), String> = BTreeMap::new();
    for declaration in positional.declarations() {
        paths.insert(
            (declaration.name.clone(), Vec::new()),
            declaration.name.clone(),
        );
    }
    for member in positional.struct_members() {
        paths
            .entry((member.root.clone(), member.position.clone()))
            .or_insert_with(|| plain_path(&member.path));
    }
    paths
}

/// The declaration text of `block` with the overlay names applied to its
/// own record: names, types and initial values as the record holds them,
/// no donor text. `None` when it renders empty.
pub(super) fn text(block: &Block, layer: &Names) -> Option<String> {
    let code = code_subblock(block)?;
    let mut interface = Interface::from_ssbpart(&code.interface);
    layer.apply(block, code, &mut interface);
    interface.use_declared_members();
    let text = interface.declaration_text_with_initial_values();
    (!text.trim().is_empty()).then_some(text)
}

/// A minimal info subblock carrying only the donor's label names, when
/// the code and networks are equal and the donor info stamp matches its
/// code. The upload keeps its own info if it has one.
pub(super) fn info(block: &Block, donor: &Block) -> Option<Subblock> {
    if info_subblock(block).is_some() {
        return None;
    }
    let code = code_subblock(block)?;
    let donor_code = code_subblock(donor)?;
    if code.code.is_empty() || code.code != donor_code.code {
        return None;
    }
    let table = NetworkTable::parse(&code.extra)?;
    let donor_table = NetworkTable::parse(&donor_code.extra)?;
    if table.code_lengths != donor_table.code_lengths
        || table.jump_offsets != donor_table.jump_offsets
    {
        return None;
    }
    let donor_info = info_subblock(donor)?;
    if donor_info.timestamp1 != donor_code.timestamp1 {
        return None;
    }
    let labels = NetworkTable::label_names(&donor_info.extra);
    if labels.is_empty() || labels.len() != donor_table.jump_offsets.len() {
        return None;
    }
    let extra = label_addinfo(&labels)?;
    Some(Subblock {
        kind: SubblockKind::info_of(block.kind)?,
        attributes: 0,
        instance_access: None,
        language: block.language,
        code: Vec::new(),
        interface: Vec::new(),
        extra: extra.clone(),
        lengths: [0, 0, extra.len()],
        local_data_length: 0,
        password: 0,
        timestamp1: code.timestamp1.clone(),
        timestamp2: Vec::new(),
        author: Vec::new(),
        family: Vec::new(),
        name: Vec::new(),
        version: Vec::new(),
    })
}

/// An info ADDINFO with a zero network header (no body records of its own)
/// followed by the label count and the five-byte label records. A label is
/// UTF-8 bytes because `NetworkTable::label_names` reads them with
/// `String::from_utf8_lossy`; a label that does not fit four bytes before
/// its NUL gives no labels (never a truncated one).
pub(in crate::project) fn label_addinfo(labels: &[String]) -> Option<Vec<u8>> {
    let count = u16::try_from(labels.len()).ok()?;
    let mut extra = Vec::new();
    extra.extend_from_slice(&0u16.to_le_bytes());
    extra.extend_from_slice(&count.to_le_bytes());
    for label in labels {
        let bytes = label.as_bytes();
        if bytes.is_empty()
            || bytes.len() > 4
            || bytes.contains(&0)
            || std::str::from_utf8(bytes).ok() != Some(label.as_str())
        {
            return None;
        }
        let mut record = [0u8; 5];
        record[..bytes.len()].copy_from_slice(bytes);
        extra.extend_from_slice(&record);
    }
    Some(extra)
}

/// The declaration text subblock of `block` with `text` as its code: a
/// fresh neutral record, no donor metadata or editor record. The code is
/// windows-1252, the code page `declaration_text` reads it back with; a
/// text that page cannot hold gives no subblock (never wrong bytes).
pub(in crate::project) fn text_subblock(block: &Block, text: &str) -> Option<Subblock> {
    let kind = SubblockKind::text_of(block.kind)?;
    let (code, _, unmappable) = encoding_rs::WINDOWS_1252.encode(text);
    if unmappable {
        return None;
    }
    let code = code.into_owned();
    let length = code.len();
    Some(Subblock {
        kind,
        attributes: 0,
        instance_access: None,
        language: block.language,
        code,
        interface: Vec::new(),
        extra: Vec::new(),
        lengths: [length, 0, 0],
        local_data_length: 0,
        password: 0,
        timestamp1: Vec::new(),
        timestamp2: Vec::new(),
        author: Vec::new(),
        family: Vec::new(),
        name: Vec::new(),
        version: Vec::new(),
    })
}

fn section_key(section: sclbench_mc7::Section) -> Option<&'static str> {
    use sclbench_mc7::Section;
    Some(match section {
        Section::In => "VAR_INPUT",
        Section::Out | Section::Return => "VAR_OUTPUT",
        Section::InOut => "VAR_IN_OUT",
        Section::Stat => "VAR",
        Section::Temp => "VAR_TEMP",
        Section::Other(_) => return None,
    })
}

/// The walk over an upload interface against the donor's declaration:
/// positions, shapes, open UDT expansions and the names found.
struct Walker<'a> {
    udts: &'a BTreeMap<u16, String>,
    pos_paths: &'a BTreeMap<(String, Vec<usize>), String>,
    block_key: &'a str,
    layer: Names,
    changed: bool,
    open: BTreeSet<u16>,
}

/// The declarations below a node: its inline children, or the roots of
/// the UDT its type names.
enum Children<'a> {
    Inline {
        indices: &'a [usize],
    },
    Expanded {
        parsed: ParsedInterfaceText,
        indices: Vec<usize>,
        number: u16,
    },
}

impl Walker<'_> {
    fn walk(
        &mut self,
        parsed: &ParsedInterfaceText,
        index: usize,
        upload_shape: Option<&TypeShape>,
        root: &str,
        position: &[usize],
    ) {
        let Some(node) = parsed.nodes.get(index) else {
            return;
        };
        let ty = DeclaredType::parse(&node.ty);
        if !self.agrees(parsed, &node.children, &ty, upload_shape) {
            return;
        }
        self.record(&node.name, root, position);
        let Some(children) = children(&node.children, &ty, self.udts) else {
            return;
        };
        let Some(shapes) = child_shapes(&ty, upload_shape) else {
            return;
        };
        let (source, indices, guard) = match &children {
            Children::Inline { indices } => (parsed, *indices, None),
            Children::Expanded {
                parsed: expanded,
                indices,
                number,
            } => (expanded, indices.as_slice(), Some(*number)),
        };
        if guard.is_some_and(|number| !self.open.insert(number)) {
            return;
        }
        for (pos, &child) in indices.iter().enumerate() {
            let Some(shape) = shapes.get(pos) else {
                break;
            };
            let mut child_position = position.to_vec();
            child_position.push(pos);
            self.walk(source, child, Some(shape), root, &child_position);
        }
        if let Some(number) = guard {
            self.open.remove(&number);
        }
    }

    /// Whether the declaration's type has the upload's own record shape.
    fn agrees(
        &mut self,
        parsed: &ParsedInterfaceText,
        children: &[usize],
        ty: &DeclaredType,
        upload_shape: Option<&TypeShape>,
    ) -> bool {
        match ty {
            DeclaredType::Fb(_) | DeclaredType::Sfb(_) => upload_shape.is_none(),
            _ => {
                let shape = declared_type_shape(ty, parsed, children, self.udts, &mut self.open);
                shape.is_some() && upload_shape == shape.as_ref()
            }
        }
    }

    fn record(&mut self, name: &str, root: &str, position: &[usize]) {
        let Some(path) = self.pos_paths.get(&(root.to_owned(), position.to_vec())) else {
            return;
        };
        let leaf = if position.is_empty() {
            path.as_str()
        } else {
            path.rsplit('.').next().unwrap_or(path)
        };
        if name.is_empty() || name == leaf || cp1252_missing(name).is_some() {
            return;
        }
        self.layer.name_forced(self.block_key, path, name);
        self.changed = true;
    }
}

/// The child list of a declaration: its inline children, or the roots of
/// the UDT its type names.
fn children<'a>(
    inline: &'a [usize],
    ty: &DeclaredType,
    udts: &BTreeMap<u16, String>,
) -> Option<Children<'a>> {
    let number = match ty {
        DeclaredType::Struct => return Some(Children::Inline { indices: inline }),
        DeclaredType::Udt(number) => match inline.is_empty() {
            false => return Some(Children::Inline { indices: inline }),
            true => *number,
        },
        DeclaredType::Array { element, .. } => match element.as_deref()? {
            DeclaredType::Struct => return Some(Children::Inline { indices: inline }),
            DeclaredType::Udt(number) => match inline.is_empty() {
                false => return Some(Children::Inline { indices: inline }),
                true => *number,
            },
            _ => return None,
        },
        _ => return None,
    };
    let parsed = parse_interface_text(udts.get(&number)?);
    let indices = parsed.roots.iter().map(|&(_, index)| index).collect();
    Some(Children::Expanded {
        parsed,
        indices,
        number,
    })
}

/// The member shapes an upload composite offers its donor children.
fn child_shapes<'s>(ty: &DeclaredType, shape: Option<&'s TypeShape>) -> Option<&'s [TypeShape]> {
    let struct_members = |shape: &'s TypeShape| match shape {
        TypeShape::Struct(members) => Some(members.as_slice()),
        _ => None,
    };
    match ty {
        DeclaredType::Struct | DeclaredType::Udt(_) => struct_members(shape?),
        DeclaredType::Array { element, .. } => {
            if !matches!(
                element.as_deref(),
                Some(DeclaredType::Struct | DeclaredType::Udt(_))
            ) {
                return None;
            }
            match shape? {
                TypeShape::Array { element, .. } => struct_members(element),
                _ => None,
            }
        }
        _ => None,
    }
}

fn bounds_of(bounds: &[(i32, i32)]) -> Option<Vec<Bounds>> {
    bounds
        .iter()
        .map(|&(lower, upper)| {
            Some(Bounds {
                lower: i16::try_from(lower).ok()?,
                upper: i16::try_from(upper).ok()?,
            })
        })
        .collect()
}

fn declared_type_shape(
    ty: &DeclaredType,
    parsed: &ParsedInterfaceText,
    children: &[usize],
    udts: &BTreeMap<u16, String>,
    open: &mut BTreeSet<u16>,
) -> Option<TypeShape> {
    Some(match ty {
        DeclaredType::Struct => TypeShape::Struct(
            children
                .iter()
                .map(|&child| declared_node_shape(parsed, child, udts, open))
                .collect::<Option<Vec<_>>>()?,
        ),
        DeclaredType::Array { bounds, element } => TypeShape::Array {
            bounds: bounds_of(bounds)?,
            element: Box::new(declared_type_shape(
                element.as_ref()?,
                parsed,
                children,
                udts,
                open,
            )?),
        },
        DeclaredType::Udt(number) => declared_udt_shape(*number, udts, open)?,
        DeclaredType::String(capacity) => TypeShape::String {
            capacity: u8::try_from(capacity.unwrap_or(254)).ok()?,
        },
        DeclaredType::Keyword(_) => TypeShape::Scalar(ty.data_type()?),
        DeclaredType::Fb(_) | DeclaredType::Sfb(_) | DeclaredType::Symbol(_) => return None,
    })
}

fn declared_node_shape(
    parsed: &ParsedInterfaceText,
    index: usize,
    udts: &BTreeMap<u16, String>,
    open: &mut BTreeSet<u16>,
) -> Option<TypeShape> {
    let node = parsed.nodes.get(index)?;
    let ty = DeclaredType::parse(&node.ty);
    declared_type_shape(&ty, parsed, &node.children, udts, open)
}

fn declared_udt_shape(
    number: u16,
    udts: &BTreeMap<u16, String>,
    open: &mut BTreeSet<u16>,
) -> Option<TypeShape> {
    if !open.insert(number) {
        return None;
    }
    let parsed = parse_interface_text(udts.get(&number)?);
    let members = parsed
        .roots
        .iter()
        .map(|&(_, index)| declared_node_shape(&parsed, index, udts, open))
        .collect::<Option<Vec<_>>>();
    open.remove(&number);
    Some(TypeShape::Struct(members?))
}
