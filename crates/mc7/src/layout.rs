//! A DB declaration text read with byte spans and laid out as STEP 7
//! lays a global DB out: field addresses, types, shapes and UDT expansion.
//! The renamer keeps its own span edits; both use this parser.

use crate::{Bounds, DataType, DeclaredType, TypeShape};
use sclbench_decl::{Comments, Kind, lexemes};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shape {
    Scalar(DataType),
    String(u8),
    Struct,
    Array {
        bounds: Vec<(i32, i32)>,
        element: Box<Shape>,
    },
}

impl Shape {
    pub fn is_named_container(&self) -> bool {
        match self {
            Self::Struct => true,
            Self::Array { element, .. } => element.is_named_container(),
            _ => false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Node {
    pub name: String,
    pub name_span: (usize, usize),
    pub ty_text: String,
    pub ty: DeclaredType,
    /// For `name AT base : type`, the base declaration it overlays.
    pub at: Option<String>,
    pub comment: Option<String>,
    pub has_comment: bool,
    pub children: Vec<Node>,
    pub path: String,
    /// Where a copied comment goes: right after the `;`, or at the end of
    /// the opening line for a STRUCT.
    pub comment_at: usize,
    pub locked: bool,
}

#[derive(Debug, Clone)]
pub struct Segment {
    pub name: String,
    pub span: (usize, usize),
}

#[derive(Debug, Clone)]
pub struct Assignment {
    pub segments: Vec<Segment>,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedText {
    pub text: String,
    pub roots: Vec<Node>,
    pub assignments: Vec<Assignment>,
    pub errors: Vec<String>,
    pub has_begin: bool,
}

#[derive(Debug, Clone)]
pub struct Field {
    pub name: String,
    pub path: String,
    pub ty_text: String,
    pub byte: usize,
    pub bit: u8,
    pub size: usize,
    pub ty: DataType,
    pub shape: Shape,
    pub children: Vec<Field>,
    pub comment: Option<String>,
    pub locked: bool,
}

impl Field {
    pub fn is_container(&self) -> bool {
        self.shape.is_named_container()
    }

    pub fn address(&self) -> String {
        if matches!(self.shape, Shape::Scalar(DataType::Bool)) {
            return format!("DBX{}.{}", self.byte, self.bit);
        }
        match self.size {
            1 => format!("DBB{}", self.byte),
            2 => format!("DBW{}", self.byte),
            4 => format!("DBD{}", self.byte),
            n => format!("DB{}..{}", self.byte, self.byte + n.saturating_sub(1)),
        }
    }

    pub fn walk<'a>(&'a self, out: &mut Vec<&'a Field>) {
        out.push(self);
        for child in &self.children {
            child.walk(out);
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Cursor {
    byte: u16,
    bools: u8,
}

impl Cursor {
    fn place_bool(&mut self) -> (usize, u8) {
        let at = (usize::from(self.byte), self.bools);
        self.bools += 1;
        if self.bools == 8 {
            self.byte = self.byte.saturating_add(1);
            self.bools = 0;
        }
        at
    }

    fn align(&mut self, alignment: u16) {
        self.close_bools();
        self.byte = self
            .byte
            .div_ceil(alignment.max(1))
            .saturating_mul(alignment.max(1));
    }

    fn close_bools(&mut self) {
        if self.bools > 0 {
            self.byte = self.byte.saturating_add(1);
            self.bools = 0;
        }
    }

    fn close_word(&mut self) {
        self.align(2);
    }

    fn advance(&mut self, bytes: usize) {
        self.byte = self
            .byte
            .saturating_add(u16::try_from(bytes).unwrap_or(u16::MAX));
    }
}

fn scalar_width(ty: DataType) -> Option<usize> {
    Some(match ty {
        DataType::Bool => return None,
        DataType::String => return None,
        DataType::Byte | DataType::Char => 1,
        DataType::Word
        | DataType::Int
        | DataType::Date
        | DataType::S5Time
        | DataType::BlockFb
        | DataType::BlockFc
        | DataType::BlockDb
        | DataType::BlockSdb
        | DataType::Counter
        | DataType::Timer => 2,
        DataType::DWord
        | DataType::DInt
        | DataType::Real
        | DataType::TimeOfDay
        | DataType::Time => 4,
        DataType::DateAndTime => 8,
        DataType::Pointer => 6,
        DataType::Any => 10,
        DataType::PointerStruct
        | DataType::InOutPointer
        | DataType::Marker
        | DataType::Other(_) => 1,
        DataType::Array | DataType::Struct | DataType::FbInstance => return None,
    })
}

fn alignment_of(ty: &DeclaredType) -> u16 {
    match ty {
        DeclaredType::Keyword(k) if k == "BOOL" => 0,
        DeclaredType::Keyword(k) if k == "BYTE" || k == "CHAR" => 1,
        _ => 2,
    }
}

fn type_display(ty: &DeclaredType) -> String {
    match ty {
        DeclaredType::Struct => "STRUCT".into(),
        DeclaredType::Array { bounds, element } => {
            let dims = bounds
                .iter()
                .map(|(a, b)| format!("{a}..{b}"))
                .collect::<Vec<_>>()
                .join(", ");
            let elem = element
                .as_deref()
                .map(type_display)
                .unwrap_or_else(|| "UNKNOWN".into());
            format!("ARRAY [{dims}] OF {elem}")
        }
        DeclaredType::Udt(n) => format!("UDT {n}"),
        DeclaredType::Fb(n) => format!("FB {n}"),
        DeclaredType::Sfb(n) => format!("SFB {n}"),
        DeclaredType::String(None) => "STRING".into(),
        DeclaredType::String(Some(n)) => format!("STRING [{n}]"),
        DeclaredType::Symbol(s) => format!("\"{s}\""),
        DeclaredType::Keyword(k) => k.clone(),
    }
}

fn shape_of(ty: &DeclaredType) -> Result<Shape, String> {
    Ok(match ty {
        DeclaredType::Struct => Shape::Struct,
        DeclaredType::Array { bounds, element } => Shape::Array {
            bounds: bounds.clone(),
            element: Box::new(shape_of(
                element.as_deref().ok_or("ARRAY with no element type")?,
            )?),
        },
        DeclaredType::String(cap) => Shape::String(u8::try_from(cap.unwrap_or(254)).unwrap_or(254)),
        DeclaredType::Keyword(k) => {
            let dt = DeclaredType::Keyword(k.clone())
                .data_type()
                .ok_or_else(|| format!("type {k} has no DB layout here"))?;
            Shape::Scalar(dt)
        }
        other => {
            return Err(format!(
                "type {} is not laid out from the text",
                type_display(other)
            ));
        }
    })
}

fn scalar_type(ty: &DeclaredType) -> Option<DataType> {
    match ty {
        DeclaredType::Keyword(k) => DeclaredType::Keyword(k.clone()).data_type(),
        _ => None,
    }
}

fn bounds_count(bounds: &[(i32, i32)]) -> Option<usize> {
    if bounds.is_empty() {
        return Some(1);
    }
    bounds.iter().try_fold(1usize, |n, (lo, hi)| {
        let extent = hi.checked_sub(*lo)?.checked_add(1)?;
        if extent <= 0 {
            return None;
        }
        n.checked_mul(usize::try_from(extent).ok()?)
    })
}

fn array_row(bounds: &[(i32, i32)]) -> usize {
    bounds
        .last()
        .map(|(lo, hi)| (hi - lo + 1).max(1) as usize)
        .unwrap_or(1)
}

fn expand_nodes(
    nodes: Vec<Node>,
    udts: &BTreeMap<u16, String>,
    prefix: &str,
) -> Result<Vec<Node>, String> {
    let mut out = Vec::new();
    for mut node in nodes {
        node.path = if prefix.is_empty() {
            node.name.clone()
        } else {
            format!("{prefix}.{}", node.name)
        };
        match &node.ty {
            DeclaredType::Udt(n) => {
                let text = udts.get(n).ok_or_else(|| format!("UDT {n} missing"))?;
                let body = parse_udt_body(text)?;
                node.ty = DeclaredType::Struct;
                node.ty_text = "STRUCT".into();
                node.children = expand_nodes(body, udts, &node.path)?;
                node.locked = true;
            }
            DeclaredType::Array { element, .. }
                if matches!(element.as_deref(), Some(DeclaredType::Udt(_))) =>
            {
                let Some(DeclaredType::Udt(n)) = element.as_deref() else {
                    unreachable!()
                };
                let text = udts.get(n).ok_or_else(|| format!("UDT {n} missing"))?;
                let body = parse_udt_body(text)?;
                if let DeclaredType::Array { element, .. } = &mut node.ty {
                    *element = Some(Box::new(DeclaredType::Struct));
                }
                node.ty_text = type_display(&node.ty);
                node.children = expand_nodes(body, udts, &node.path)?;
                node.locked = true;
            }
            DeclaredType::Struct | DeclaredType::Array { .. } => {
                node.children = expand_nodes(std::mem::take(&mut node.children), udts, &node.path)?;
            }
            _ => {}
        }
        for child in &mut node.children {
            if node.locked {
                child.locked = true;
            }
        }
        out.push(node);
    }
    Ok(out)
}

fn layout_elem(
    node: &Node,
    cursor: &mut Cursor,
    path: &str,
    locked: bool,
) -> Result<Field, String> {
    let ty = &node.ty;
    let name = if node.name.is_empty() {
        path.rsplit('.').next().unwrap_or(path).to_owned()
    } else {
        node.name.clone()
    };
    let ty_text = type_display(ty);
    let shape = shape_of(ty)?;
    let a = alignment_of(ty);
    if a != 0 {
        cursor.align(a);
    }
    let start = usize::from(cursor.byte);
    if matches!(ty, DeclaredType::Keyword(k) if k.eq_ignore_ascii_case("BOOL")) {
        let (byte, bit) = cursor.place_bool();
        return Ok(Field {
            name,
            path: path.to_owned(),
            ty_text,
            byte,
            bit,
            size: 0,
            ty: DataType::Bool,
            shape: Shape::Scalar(DataType::Bool),
            children: Vec::new(),
            comment: node.comment.clone(),
            locked: locked || node.locked,
        });
    }
    let (size, dt, children) = match ty {
        DeclaredType::String(cap) => {
            let width = usize::from(cap.unwrap_or(254)) + 2;
            cursor.advance(width);
            (width, DataType::String, Vec::new())
        }
        DeclaredType::Struct => {
            let kids = layout_children(&node.children, cursor, locked || node.locked)?;
            cursor.close_word();
            (usize::from(cursor.byte) - start, DataType::Struct, kids)
        }
        DeclaredType::Array { bounds, element } => {
            let elem = element.as_deref().ok_or("ARRAY with no element type")?;
            let count = bounds_count(bounds).ok_or("ARRAY bounds run backwards")?;
            let mut kids = Vec::new();
            let elem_shape = shape_of(elem)?;
            if elem_shape.is_named_container() {
                let base_cursor = cursor.byte;
                let mut first = Cursor {
                    byte: base_cursor,
                    bools: 0,
                };
                match elem {
                    DeclaredType::Struct | DeclaredType::Array { .. } => {
                        // an ARRAY OF STRUCT nested in an ARRAY is laid out as a nested array;
                        // its members are the children here
                        kids = layout_children(&node.children, &mut first, locked || node.locked)?;
                    }
                    _ => {}
                }
                first.close_word();
                let stride = usize::from(first.byte) - start;
                cursor.byte = u16::try_from(start.saturating_add(stride.saturating_mul(count)))
                    .unwrap_or(u16::MAX);
                cursor.close_word();
            } else if matches!(elem, DeclaredType::Keyword(k) if k.eq_ignore_ascii_case("BOOL")) {
                let row = array_row(bounds);
                for i in 0..count {
                    if i % row == 0 {
                        cursor.close_bools();
                    }
                    cursor.place_bool();
                }
                cursor.close_word();
            } else if matches!(elem, DeclaredType::Array { .. }) {
                for _ in 0..count {
                    let mut child = node.clone();
                    child.name = String::new();
                    layout_elem(&child, cursor, path, locked)?;
                }
                cursor.close_word();
            } else {
                let width = layout_scalar_width(elem)?;
                let al = alignment_of(elem).max(1);
                for _ in 0..count {
                    cursor.align(al);
                    cursor.advance(width);
                }
                cursor.close_word();
            }
            (usize::from(cursor.byte) - start, DataType::Array, kids)
        }
        DeclaredType::Keyword(k) => {
            let dt = scalar_type(ty).ok_or_else(|| format!("type {k} has no DB layout here"))?;
            let width = scalar_width(dt).ok_or_else(|| format!("type {k} has no DB width"))?;
            cursor.advance(width);
            (width, dt, Vec::new())
        }
        other => {
            return Err(format!(
                "type {} is not laid out from the text",
                type_display(other)
            ));
        }
    };
    Ok(Field {
        name,
        path: path.to_owned(),
        ty_text,
        byte: start,
        bit: 0,
        size,
        ty: dt,
        shape,
        children,
        comment: node.comment.clone(),
        locked: locked || node.locked,
    })
}

fn layout_scalar_width(ty: &DeclaredType) -> Result<usize, String> {
    match ty {
        DeclaredType::String(cap) => Ok(usize::from(cap.unwrap_or(254)) + 2),
        DeclaredType::Keyword(_) => {
            let dt = scalar_type(ty)
                .ok_or_else(|| format!("type {} has no DB width", type_display(ty)))?;
            scalar_width(dt).ok_or_else(|| format!("type {} has no DB width", type_display(ty)))
        }
        other => Err(format!("type {} is not a scalar", type_display(other))),
    }
}

type Aliases = BTreeMap<String, Cursor>;

fn layout_node(
    node: &Node,
    cursor: &mut Cursor,
    locked: bool,
    aliases: &mut Aliases,
) -> Result<Field, String> {
    let saved = *cursor;
    if let Some(base) = &node.at {
        let start = aliases
            .get(&base.to_ascii_uppercase())
            .copied()
            .ok_or_else(|| format!("{}: AT target {base} not found", node.path))?;
        *cursor = start;
    }
    let result = layout_elem_with(node, cursor, locked || node.locked);
    let mut f = match result {
        Ok(f) => f,
        Err(e) => {
            *cursor = saved;
            return Err(format!("{}: {e} (type {:?})", node.path, node.ty_text));
        }
    };
    if !node.children.is_empty() && f.children.is_empty() && !f.is_container() {
        // scalar node with children cannot be laid out
        *cursor = saved;
        return Err(format!("{}: members under a non-STRUCT type", node.path));
    }
    f.comment = node.comment.clone();
    f.locked = locked || node.locked;
    let start = if f.ty == DataType::Bool {
        Cursor {
            byte: f.byte as u16,
            bools: f.bit,
        }
    } else {
        Cursor {
            byte: f.byte as u16,
            bools: 0,
        }
    };
    if node.at.is_some() {
        *cursor = saved;
    }
    aliases.insert(node.name.to_ascii_uppercase(), start);
    if let Some(short) = node.path.rsplit('.').next() {
        aliases.insert(short.to_ascii_uppercase(), start);
    }
    Ok(f)
}

fn layout_children(
    nodes: &[Node],
    cursor: &mut Cursor,
    locked: bool,
) -> Result<Vec<Field>, String> {
    let mut aliases = Aliases::new();
    let mut out = Vec::new();
    for node in nodes {
        out.push(layout_node(node, cursor, locked, &mut aliases)?);
    }
    Ok(out)
}

fn layout_elem_with(node: &Node, cursor: &mut Cursor, locked: bool) -> Result<Field, String> {
    layout_elem(node, cursor, &node.path, locked)
}

/// The layout of a DB declaration text: every field's address, type, shape and children,
/// with UDT references expanded from `udts`. Names, comments and initial values are left out.
/// A DB without members of its own (an instance DB, a DB of a UDT) is an error: its layout
/// is the FB's or the UDT's, and two such texts would compare equal whatever they name.
pub fn layout_text(text: &str, udts: &BTreeMap<u16, String>) -> Result<Vec<Field>, String> {
    let parsed = parse_declarations_text(text)?;
    if !parsed.errors.is_empty() {
        return Err(parsed.errors.join("; "));
    }
    let fields = fields(&parsed, udts)?;
    match fields.is_empty() {
        true => Err("no members declared in the DB itself".into()),
        false => Ok(fields),
    }
}

/// The layout of a record's declaration shape, under the same rules as a DB declaration
/// text: fields at their types, shapes and offsets, with no names.
pub fn layout_shape(shape: &TypeShape) -> Result<Vec<Field>, String> {
    let mut text = String::from("STRUCT\n");
    shape_declaration(shape, "R", &mut text)?;
    text.push_str("END_STRUCT\n");
    layout_text(&text, &BTreeMap::new())
}

fn shape_type_text(shape: &TypeShape) -> Result<String, String> {
    Ok(match shape {
        TypeShape::Scalar(ty) => ty.declaration_name().to_owned(),
        TypeShape::String { capacity } => format!("STRING [{capacity}]"),
        TypeShape::Struct(_) => "STRUCT".to_owned(),
        TypeShape::Array { bounds, element } => format!(
            "ARRAY [{}] OF {}",
            bounds_text(bounds),
            shape_type_text(element)?
        ),
    })
}

fn bounds_text(bounds: &[Bounds]) -> String {
    bounds
        .iter()
        .map(|b| format!("{}..{}", b.lower, b.upper))
        .collect::<Vec<_>>()
        .join(", ")
}

fn shape_declaration(shape: &TypeShape, name: &str, out: &mut String) -> Result<(), String> {
    let mut prefix = format!("{name} : ");
    let mut at = shape;
    while let TypeShape::Array { bounds, element } = at {
        prefix.push_str(&format!("ARRAY [{}] OF ", bounds_text(bounds)));
        at = element;
    }
    match at {
        TypeShape::Struct(children) => {
            prefix.push_str("STRUCT\n");
            out.push_str(&prefix);
            for (i, child) in children.iter().enumerate() {
                shape_declaration(child, &format!("F{i}"), out)?;
            }
            out.push_str("END_STRUCT;\n");
        }
        other => {
            prefix.push_str(&shape_type_text(other)?);
            prefix.push_str(";\n");
            out.push_str(&prefix);
        }
    }
    Ok(())
}

/// Two DB layouts are equal: the same fields at the same addresses with the same types,
/// array bounds and sizes, children included.
pub fn same_layout(a: &[Field], b: &[Field]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.byte == y.byte
                && x.bit == y.bit
                && x.size == y.size
                && x.ty == y.ty
                && x.shape == y.shape
                && same_layout(&x.children, &y.children)
        })
}

/// Whether two DB texts have the same layout, with UDT references resolved through `udts`.
pub fn layout_equal_text(a: &str, b: &str, udts: &BTreeMap<u16, String>) -> Result<bool, String> {
    Ok(same_layout(&layout_text(a, udts)?, &layout_text(b, udts)?))
}

/// Layouts the text's declarations as a global DB: top-level fields with
/// their addresses, types and shapes. UDT references are expanded from
/// `udts` when available and not renamed through.
pub fn fields(parsed: &ParsedText, udts: &BTreeMap<u16, String>) -> Result<Vec<Field>, String> {
    let roots = expand_nodes(parsed.roots.clone(), udts, "")?;
    let mut cursor = Cursor::default();
    let out = layout_children(&roots, &mut cursor, false)?;
    cursor.close_word();
    Ok(out)
}

fn parse_udt_body(text: &str) -> Result<Vec<Node>, String> {
    let mut parsed = parse_declarations_text(text)?;
    if parsed.roots.len() == 1
        && parsed.roots[0].children.is_empty()
        && matches!(parsed.roots[0].ty, DeclaredType::Struct)
    {
        return Ok(parsed.roots.remove(0).children);
    }
    if !parsed.errors.is_empty() {
        return Err(parsed.errors.join("; "));
    }
    Ok(parsed.roots)
}

pub fn unquote_name(raw: &str) -> String {
    if let Some(inner) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        inner.to_owned()
    } else {
        raw.to_owned()
    }
}

#[derive(Debug, Clone, Copy)]
struct Tok {
    kind: Kind,
    start: usize,
    end: usize,
}

fn line_tokens(line: &[u8], offset: usize) -> (Vec<Tok>, bool, Option<String>) {
    let mut toks = Vec::new();
    let mut has_comment = false;
    let mut comment = None;
    for lex in lexemes(line, Comments::All) {
        let tok = Tok {
            kind: lex.kind,
            start: offset + lex.start,
            end: offset + lex.end,
        };
        match tok.kind {
            Kind::LineComment => {
                has_comment = true;
                if comment.is_none() {
                    let raw = &line[lex.start..lex.end];
                    let text = String::from_utf8_lossy(raw)
                        .trim_start_matches("//")
                        .trim()
                        .to_owned();
                    if !text.is_empty() {
                        comment = Some(text);
                    }
                }
            }
            Kind::BlockComment => has_comment = true,
            Kind::Space => {}
            _ => toks.push(tok),
        }
    }
    (toks, has_comment, comment)
}

fn tok_text<'a>(text: &'a str, tok: &Tok) -> &'a str {
    &text[tok.start..tok.end]
}

fn is_word(text: &str, tok: &Tok, word: &str) -> bool {
    tok.kind == Kind::Word && tok_text(text, tok).eq_ignore_ascii_case(word)
}

fn is_punct(text: &str, tok: &Tok, ch: &str) -> bool {
    tok.kind == Kind::Punct && tok_text(text, tok) == ch
}

struct Lines<'a> {
    text: &'a str,
    starts: Vec<(usize, usize)>,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str) -> Self {
        let mut starts = Vec::new();
        let mut at = 0;
        for line in text.split_inclusive('\n') {
            starts.push((at, at + line.len()));
            at += line.len();
        }
        if at < text.len() {
            starts.push((at, text.len()));
        }
        Self { text, starts }
    }

    fn len(&self) -> usize {
        self.starts.len()
    }

    fn line(&self, idx: usize) -> &'a [u8] {
        let (a, b) = self.starts[idx];
        self.text.as_bytes()[a..b]
            .strip_suffix(b"\n")
            .unwrap_or(&self.text.as_bytes()[a..b])
    }

    fn offset(&self, idx: usize) -> usize {
        self.starts[idx].0
    }

    fn line_end_no_nl(&self, idx: usize) -> usize {
        let (a, b) = self.starts[idx];
        let raw = &self.text.as_bytes()[a..b];
        a + raw
            .iter()
            .rposition(|b| *b != b'\r' && *b != b'\n')
            .map_or(0, |p| p + 1)
    }
}

/// Parses the declarations and `BEGIN` assignments of a global DB text.
pub fn parse_declarations_text(text: &str) -> Result<ParsedText, String> {
    let lines = Lines::new(text);
    let mut out = ParsedText {
        text: text.to_owned(),
        ..Default::default()
    };
    let mut root_open = false;
    let mut stack: Vec<Node> = Vec::new();
    let mut in_begin = false;
    let mut pending: Option<Vec<Tok>> = None;
    let mut pending_comment = (false, None);
    for idx in 0..lines.len() {
        let line = lines.line(idx);
        let offset = lines.offset(idx);
        let (toks, has_comment, comment) = line_tokens(line, offset);
        if in_begin {
            if toks.iter().any(|t| is_word(text, t, "END_DATA_BLOCK")) {
                break;
            }
            if toks.is_empty() {
                continue;
            }
            let stmt = match pending.take() {
                Some(mut p) => {
                    p.extend(toks);
                    p
                }
                None => toks,
            };
            let done = stmt.iter().any(|t| is_punct(text, t, ";"));
            if !done {
                pending = Some(stmt);
                continue;
            }
            if let Some(a) = parse_assignment(text, &stmt)? {
                out.assignments.push(a);
            }
            continue;
        }
        if let Some(mut p) = pending.take() {
            p.extend(toks);
            if has_comment {
                pending_comment = (true, comment);
            }
            let done = p.iter().any(|t| is_punct(text, t, ";"));
            let opens = opens_struct_stmt(text, &p);
            if done || opens {
                finish_decl(
                    text,
                    &p,
                    pending_comment.clone(),
                    lines.line_end_no_nl(idx),
                    &mut out,
                    &mut stack,
                )?;
            } else {
                pending = Some(p);
            }
            continue;
        }
        if toks.iter().any(|t| is_word(text, t, "BEGIN")) {
            in_begin = true;
            out.has_begin = true;
            if !stack.is_empty() {
                return Err("STRUCT not closed before BEGIN".into());
            }
            continue;
        }
        if toks.iter().any(|t| is_word(text, t, "END_DATA_BLOCK")) {
            break;
        }
        if !root_open {
            if toks.len() == 1 && is_word(text, &toks[0], "STRUCT")
                || (toks.len() == 2
                    && is_word(text, &toks[0], "STRUCT")
                    && is_punct(text, &toks[1], ";"))
            {
                root_open = true;
            }
            continue;
        }
        if toks.is_empty() {
            continue;
        }
        if is_word(text, &toks[0], "END_STRUCT") {
            if let Some(node) = stack.pop() {
                push_node(&mut out.roots, &mut stack, node);
            } else {
                root_open = false;
            }
            continue;
        }
        let done = toks.iter().any(|t| is_punct(text, t, ";"));
        let opens = opens_struct_stmt(text, &toks);
        if done || opens {
            finish_decl(
                text,
                &toks,
                (has_comment, comment),
                lines.line_end_no_nl(idx),
                &mut out,
                &mut stack,
            )?;
        } else {
            pending = Some(toks);
            pending_comment = (has_comment, comment);
        }
    }
    if pending.is_some() {
        out.errors.push("declaration ends without ;".into());
    }
    if root_open && stack.is_empty() && out.roots.is_empty() {
        out.errors.push("no declarations".into());
    }
    if !stack.is_empty() {
        out.errors.push("STRUCT not closed".into());
    }
    assign_paths(&mut out.roots, "");
    Ok(out)
}

fn opens_struct_stmt(text: &str, toks: &[Tok]) -> bool {
    let Some(colon) = toks.iter().position(|t| is_punct(text, t, ":")) else {
        return false;
    };
    if toks.iter().any(|t| is_punct(text, t, ";")) {
        return false;
    }
    let ty_tokens = &toks[colon + 1..];
    // strip attributes and initial values
    let ty_end = ty_tokens
        .iter()
        .position(|t| t.kind == Kind::Pragma || is_punct(text, t, ":="))
        .unwrap_or(ty_tokens.len());
    let ty = &ty_tokens[..ty_end];
    let Some(last) = ty.last() else {
        return false;
    };
    if !is_word(text, last, "STRUCT") {
        return false;
    }
    // `a : STRUCT` or `a : ARRAY [..] OF STRUCT`
    if ty.iter().any(|t| is_word(text, t, "ARRAY")) {
        return ty.iter().any(|t| is_word(text, t, "OF"));
    }
    ty.len() == 1
}

fn clean_comments(raw: &str) -> String {
    raw.lines()
        .map(|line| crate::split_comment(line).0)
        .collect::<Vec<_>>()
        .join("\n")
}

#[allow(clippy::too_many_arguments)]
fn finish_decl(
    text: &str,
    toks: &[Tok],
    (has_comment, comment): (bool, Option<String>),
    line_end: usize,
    out: &mut ParsedText,
    stack: &mut Vec<Node>,
) -> Result<(), String> {
    let Some(first) = toks.first() else {
        return Ok(());
    };
    if !matches!(first.kind, Kind::Word | Kind::Symbol) {
        return Ok(());
    }
    let raw_name = tok_text(text, first);
    if raw_name.eq_ignore_ascii_case("STRUCT") || raw_name.eq_ignore_ascii_case("END_STRUCT") {
        return Ok(());
    }
    let Some(colon_idx) = toks.iter().position(|t| is_punct(text, t, ":")) else {
        out.errors
            .push(format!("line: no ':' in declaration near {raw_name}"));
        return Ok(());
    };
    let colon = &toks[colon_idx];
    let semi_idx = toks.iter().position(|t| is_punct(text, t, ";"));
    // find := from after colon
    let mut init_tok = None;
    for i in colon_idx + 1..toks.len().saturating_sub(1) {
        if is_punct(text, &toks[i], ":") && is_punct(text, &toks[i + 1], "=") {
            init_tok = Some(i);
            break;
        }
    }
    let ty_end = init_tok
        .or(semi_idx)
        .map(|i| toks[i].start)
        .unwrap_or(line_end);
    let type_raw = clean_comments(&text[colon.end..ty_end]);
    let ty = DeclaredType::parse(type_raw.trim());
    let comment_at = match semi_idx {
        Some(i) => toks[i].end,
        None => line_end,
    };
    let opens = opens_struct_stmt(text, toks);
    let mut at = None;
    let mut i = 1;
    while i + 1 < colon_idx {
        if is_word(text, &toks[i], "AT") {
            at = Some(unquote_name(tok_text(text, &toks[i + 1])));
            break;
        }
        i += 1;
    }
    let node = Node {
        name: unquote_name(raw_name),
        name_span: (first.start, first.end),
        ty_text: type_display(&ty),
        ty,
        at,
        comment,
        has_comment,
        children: Vec::new(),
        path: String::new(),
        comment_at,
        locked: false,
    };
    if opens {
        stack.push(node);
    } else {
        push_node(&mut out.roots, stack, node);
    }
    Ok(())
}

fn push_node(roots: &mut Vec<Node>, stack: &mut [Node], node: Node) {
    match stack.last_mut() {
        Some(parent) => parent.children.push(node),
        None => roots.push(node),
    }
}

fn assign_paths(nodes: &mut [Node], prefix: &str) {
    for node in nodes {
        node.path = if prefix.is_empty() {
            node.name.clone()
        } else {
            format!("{prefix}.{}", node.name)
        };
        let path = node.path.clone();
        assign_paths(&mut node.children, &path);
    }
}

fn parse_assignment(text: &str, toks: &[Tok]) -> Result<Option<Assignment>, String> {
    let mut found = None;
    for i in 0..toks.len().saturating_sub(1) {
        if is_punct(text, &toks[i], ":") && is_punct(text, &toks[i + 1], "=") {
            found = Some(i);
            break;
        }
    }
    match found {
        Some(i) => parse_assignment_at(text, toks, i).map(Some),
        None => Ok(None),
    }
}

fn parse_assignment_at(text: &str, toks: &[Tok], colon: usize) -> Result<Assignment, String> {
    let mut segments = Vec::new();
    let mut i = 0;
    while i < colon {
        let tok = &toks[i];
        if !matches!(tok.kind, Kind::Word | Kind::Symbol) {
            return Err(format!(
                "unexpected token in assignment path: {}",
                tok_text(text, tok)
            ));
        }
        let name = unquote_name(tok_text(text, tok));
        let span = (tok.start, tok.end);
        i += 1;
        if i < colon && is_punct(text, &toks[i], "[") {
            let mut depth = 0usize;
            while i < colon {
                if is_punct(text, &toks[i], "[") {
                    depth += 1;
                } else if is_punct(text, &toks[i], "]") {
                    depth -= 1;
                    if depth == 0 {
                        i += 1;
                        break;
                    }
                }
                i += 1;
            }
        }
        segments.push(Segment { name, span });
        if i < colon {
            if is_punct(text, &toks[i], ".") {
                i += 1;
                continue;
            }
            return Err(format!(
                "unexpected token in assignment path: {}",
                tok_text(text, &toks[i])
            ));
        }
    }
    Ok(Assignment { segments })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> ParsedText {
        let p = parse_declarations_text(text).unwrap();
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        p
    }

    #[test]
    fn bools_pack_and_struct_array_addresses_follow_the_db_layout() {
        let text = "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n a : INT ;\n b : BOOL ;\n c : BOOL ;\n d : ARRAY [1 .. 2] OF INT ;\nEND_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n";
        let p = parsed(text);
        let f = fields(&p, &BTreeMap::new()).unwrap();
        let mut flat = Vec::new();
        for x in &f {
            x.walk(&mut flat);
        }
        let get = |name: &str| flat.iter().find(|x| x.name == name).unwrap();
        assert_eq!(
            (get("a").byte, get("a").bit, get("a").address()),
            (0, 0, "DBW0".to_string())
        );
        assert_eq!(
            (get("b").byte, get("b").bit, get("b").address()),
            (2, 0, "DBX2.0".to_string())
        );
        assert_eq!(
            (get("c").byte, get("c").bit, get("c").address()),
            (2, 1, "DBX2.1".to_string())
        );
        assert_eq!(
            (get("d").byte, get("d").size, get("d").address()),
            (4, 4, "DBD4".to_string())
        );
    }

    #[test]
    fn udt_references_stay_and_their_members_are_locked() {
        let text = "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n h : UDT 10 ;\nEND_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n";
        let p = parsed(text);
        let mut udts = BTreeMap::new();
        udts.insert(
            10u16,
            "TYPE UDT 10\nVERSION : 0.1\nSTRUCT\n old : INT ;\nEND_STRUCT ;\nEND_TYPE\n"
                .to_string(),
        );
        let f = fields(&p, &udts).unwrap();
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].name, "h");
        assert!(f[0].locked);
        assert_eq!(f[0].children.len(), 1);
        assert!(f[0].children[0].locked);
        assert_eq!(f[0].children[0].name, "old");
    }

    #[test]
    fn dbs_without_members_of_their_own_never_compare_equal() {
        let udts = BTreeMap::new();
        let db = |origin: &str| {
            format!("DATA_BLOCK DB 1\nVERSION : 0.1\n{origin}\nBEGIN\nEND_DATA_BLOCK\n")
        };
        for (a, b) in [
            (" FB 10", " FB 11"),
            (" UDT 5", " UDT 6"),
            ("STRUCT\nEND_STRUCT ;", "STRUCT\nEND_STRUCT ;"),
        ] {
            assert!(layout_equal_text(&db(a), &db(b), &udts).is_err(), "{a} {b}");
        }
    }

    #[test]
    fn a_layout_is_equal_under_other_names_and_values_only() {
        let udts = BTreeMap::new();
        let db = |body: &str| {
            format!(
                "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n{body}END_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n"
            )
        };
        let base = db("a : INT ;\nb : ARRAY [1 .. 3] OF BOOL ;\nc : STRING [10] ;\n");
        let same = |body: &str| layout_equal_text(&base, &db(body), &udts).unwrap();
        assert!(same(
            "x : INT := 5; // note\ny : ARRAY [1 .. 3] OF BOOL ;\nz : STRING [10] ;\n"
        ));
        assert!(!same(
            "a : WORD ;\nb : ARRAY [1 .. 3] OF BOOL ;\nc : STRING [10] ;\n"
        ));
        assert!(!same(
            "a : INT ;\nb : ARRAY [0 .. 2] OF BOOL ;\nc : STRING [10] ;\n"
        ));
        assert!(!same(
            "a : INT ;\nb : ARRAY [1 .. 3] OF BOOL ;\nc : STRING [8] ;\n"
        ));
    }
}
