//! Independent proof that a renamed block text changed only the names it
//! was asked to change (and the comments copied from the backup). It reads
//! both texts with the declaration parser and its own layout walker and
//! `BEGIN` reader; it neither calls nor shares code with the renamer.

use sclbench_awl::{
    Decl, DeclParse, DeclSection, DeclarationTree, Unit, UnitKind, parse_declarations,
};
use sclbench_decl::{Comments, Kind, lexemes};
use sclbench_mc7::DataType;
use std::collections::BTreeSet;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Default)]
pub struct Expected {
    /// Old path (`STAT0.STAT1`) to its new leaf name.
    pub names: BTreeMap<String, String>,
    /// Old path to the comment copied from the backup.
    pub comments: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    pub comments_copied: Vec<String>,
}

fn unit(text: &str) -> Unit {
    let source = text.as_bytes().to_vec();
    Unit {
        kind: UnitKind::DataBlock,
        identifier: Vec::new(),
        attributes: Vec::new(),
        line_start: 1,
        line_end: text.lines().count().max(1),
        byte_start: 0,
        byte_end: source.len(),
        source,
    }
}

fn parse(text: &str) -> Result<DeclParse, String> {
    let u = unit(text);
    let parsed = parse_declarations(&u, &[]);
    if !parsed.diagnostics.is_empty() {
        let first = &parsed.diagnostics[0];
        return Err(format!("line {}: {}", first.line, first.message));
    }
    Ok(parsed)
}

fn norm_bytes(bytes: &[u8]) -> Vec<u8> {
    let s = String::from_utf8_lossy(bytes);
    let mut out = String::new();
    let mut space = false;
    for c in s.trim().chars() {
        if c.is_whitespace() {
            space = true;
        } else {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(c.to_ascii_uppercase());
        }
    }
    out.into_bytes()
}

fn type_kind(ty: &[u8]) -> TypeNorm {
    let norm = norm_bytes(ty);
    let text = String::from_utf8_lossy(&norm).into_owned();
    if text == "BOOL" {
        return TypeNorm::Bool;
    }
    if let Some(cap) = parse_string_cap(&text) {
        return TypeNorm::String(cap);
    }
    if text == "STRUCT" {
        return TypeNorm::Struct;
    }
    if let Some(n) = text
        .strip_prefix("UDT ")
        .and_then(|r| r.trim().parse::<u16>().ok())
    {
        return TypeNorm::Udt(n);
    }
    if let Some((bounds, element)) = parse_array(&text) {
        return TypeNorm::Array(bounds, Box::new(type_kind(element.as_bytes())));
    }
    if let Some(dt) = scalar_type(&text) {
        return TypeNorm::Scalar(dt);
    }
    TypeNorm::Unknown(text)
}

fn parse_string_cap(text: &str) -> Option<u16> {
    if text == "STRING" {
        return Some(254);
    }
    let rest = text.strip_prefix("STRING")?.trim();
    let inner = rest.strip_prefix('[')?.strip_suffix(']')?.trim();
    inner.parse().ok()
}

fn parse_array(text: &str) -> Option<(Vec<(i32, i32)>, String)> {
    let upper = text.to_ascii_uppercase();
    let start = upper.strip_prefix("ARRAY")?;
    let of = start.find(" OF ")?;
    let dims = start[..of]
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']');
    let mut bounds = Vec::new();
    for part in dims.split(',') {
        let (a, b) = part.trim().split_once("..")?;
        bounds.push((a.trim().parse().ok()?, b.trim().parse().ok()?));
    }
    let element = start[of + 4..].trim().to_owned();
    Some((bounds, element))
}

fn scalar_type(text: &str) -> Option<DataType> {
    Some(match text {
        "BYTE" => DataType::Byte,
        "CHAR" => DataType::Char,
        "WORD" => DataType::Word,
        "INT" => DataType::Int,
        "DWORD" => DataType::DWord,
        "DINT" => DataType::DInt,
        "REAL" => DataType::Real,
        "DATE" => DataType::Date,
        "TIME_OF_DAY" | "TOD" => DataType::TimeOfDay,
        "TIME" => DataType::Time,
        "S5TIME" => DataType::S5Time,
        "DATE_AND_TIME" | "DT" => DataType::DateAndTime,
        "POINTER" => DataType::Pointer,
        "ANY" => DataType::Any,
        _ => return None,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TypeNorm {
    Bool,
    String(u16),
    Struct,
    Array(Vec<(i32, i32)>, Box<TypeNorm>),
    Udt(u16),
    Scalar(DataType),
    Unknown(String),
}

impl TypeNorm {
    fn display(&self) -> String {
        match self {
            Self::Bool => "BOOL".into(),
            Self::String(n) => format!("STRING[{n}]"),
            Self::Struct => "STRUCT".into(),
            Self::Array(bounds, e) => format!("ARRAY{bounds:?}OF{}", e.display()),
            Self::Udt(n) => format!("UDT {n}"),
            Self::Scalar(dt) => dt.declaration_name().to_owned(),
            Self::Unknown(s) => s.clone(),
        }
    }
    fn named(&self) -> bool {
        match self {
            Self::Struct | Self::Udt(_) => true,
            Self::Array(_, e) => e.named(),
            _ => false,
        }
    }
}

#[derive(Debug, Clone)]
struct Placed {
    name: String,
    byte: usize,
    bit: u8,
    size: usize,
    kind: TypeNorm,
    children: Vec<Placed>,
    array: Option<ArrayInfo>,
}

#[derive(Debug, Clone)]
struct ArrayInfo {
    bounds: Vec<(i32, i32)>,
    stride: usize,
    /// Rows of a BOOL array start at a byte; `Some(row)` holds the last
    /// bound's extent (the row length), `None` for the other elements.
    bool_row: Option<usize>,
}

#[derive(Clone, Copy, Default)]
struct Cur {
    byte: usize,
    bools: u8,
}

impl Cur {
    fn close_bools(&mut self) {
        if self.bools > 0 {
            self.byte += 1;
            self.bools = 0;
        }
    }
    fn align(&mut self, a: usize) {
        self.close_bools();
        let a = a.max(1);
        self.byte = self.byte.div_ceil(a) * a;
    }
    fn width(&mut self, dt: DataType) -> usize {
        let w = match dt {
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
            DataType::Marker | DataType::Other(_) => 1,
            DataType::Bool
            | DataType::String
            | DataType::Array
            | DataType::Struct
            | DataType::FbInstance => 1,
            DataType::PointerStruct | DataType::InOutPointer => 6,
        };
        self.byte += w;
        w
    }
}

fn align_of(kind: &TypeNorm) -> usize {
    match kind {
        TypeNorm::Bool => 0,
        TypeNorm::Scalar(DataType::Byte | DataType::Char) => 1,
        _ => 2,
    }
}

fn count_bounds(bounds: &[(i32, i32)]) -> Result<usize, String> {
    let mut n = 1usize;
    for (a, b) in bounds {
        let extent = b
            .checked_sub(*a)
            .and_then(|d| d.checked_add(1))
            .unwrap_or(0);
        if extent <= 0 {
            return Err("ARRAY bounds run backwards".into());
        }
        n = n.checked_mul(extent as usize).ok_or("ARRAY is too large")?;
    }
    Ok(n)
}

fn udt_numbers(ty: &[u8]) -> Vec<u16> {
    let text = String::from_utf8_lossy(ty).to_ascii_uppercase();
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 <= bytes.len() {
        if &bytes[i..i + 3] == b"UDT" && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric()) {
            let mut j = i + 3;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            let start = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > start
                && let Ok(n) = text[start..j].parse::<u16>()
            {
                out.push(n);
            }
            i = j.max(i + 3);
        } else {
            i += 1;
        }
    }
    out
}

fn collect_udt_refs(decls: &[Decl], ids: &mut BTreeSet<u16>) {
    for d in decls {
        for n in udt_numbers(&d.ty) {
            ids.insert(n);
        }
        collect_udt_refs(&d.children, ids);
    }
}

fn tree_udt_refs(tree: &DeclarationTree, ids: &mut BTreeSet<u16>) {
    for section in &tree.sections {
        collect_udt_refs(&section.declarations, ids);
    }
    if let Some(reference) = &tree.reference {
        for n in udt_numbers(reference) {
            ids.insert(n);
        }
    }
}

/// Parses only the UDTs the two texts refer to (and the UDTs those refer
/// to): an unreadable UDT no declaration here names refuses nothing.
fn udt_decls(
    udts: &BTreeMap<u16, String>,
    roots: &[&DeclarationTree],
) -> Result<HashMap<u16, Vec<Decl>>, String> {
    let mut queue: Vec<u16> = Vec::new();
    let mut wanted = BTreeSet::new();
    for tree in roots {
        tree_udt_refs(tree, &mut wanted);
    }
    queue.extend(wanted.iter().copied());
    let mut out = HashMap::new();
    while let Some(n) = queue.pop() {
        if out.contains_key(&n) {
            continue;
        }
        let Some(text) = udts.get(&n) else {
            continue;
        };
        let parsed = parse(text).map_err(|e| format!("UDT {n}: {e}"))?;
        let decls = parsed
            .tree
            .sections
            .iter()
            .flat_map(|s| s.declarations.clone())
            .collect::<Vec<_>>();
        let mut nested = BTreeSet::new();
        collect_udt_refs(&decls, &mut nested);
        for id in nested {
            if wanted.insert(id) {
                queue.push(id);
            }
        }
        out.insert(n, decls);
    }
    Ok(out)
}

fn place_decl(
    decl: &Decl,
    children: &[Decl],
    cur: &mut Cur,
    shift: usize,
    udts: &HashMap<u16, Vec<Decl>>,
) -> Result<Placed, String> {
    let kind = type_kind(&decl.ty);
    let name = String::from_utf8_lossy(&decl.name).into_owned();
    let a = align_of(&kind);
    if a != 0 {
        cur.align(a);
    }
    let start = cur.byte;
    let start_bit = cur.bools;
    if kind == TypeNorm::Bool {
        let (byte, bit) = (cur.byte, cur.bools);
        cur.bools += 1;
        if cur.bools == 8 {
            cur.byte += 1;
            cur.bools = 0;
        }
        return Ok(Placed {
            name,
            byte: byte + shift,
            bit,
            size: 0,
            kind,
            children: Vec::new(),
            array: None,
        });
    }
    let mut array = None;
    let mut kids = Vec::new();
    match &kind {
        TypeNorm::String(cap) => {
            cur.byte += usize::from(*cap) + 2;
        }
        TypeNorm::Scalar(dt) => {
            cur.width(*dt);
        }
        TypeNorm::Struct => {
            for c in children {
                kids.push(place_decl(c, &c.children, cur, shift, udts)?);
            }
            cur.align(2);
        }
        TypeNorm::Udt(n) => {
            let body = udts
                .get(n)
                .ok_or_else(|| format!("member {name}: UDT {n} missing"))?;
            for c in body {
                kids.push(place_decl(c, &c.children, cur, shift, udts)?);
            }
            cur.align(2);
        }
        TypeNorm::Array(bounds, element) => {
            let count = count_bounds(bounds)?;
            if element.named() {
                let mut first = Cur {
                    byte: cur.byte,
                    bools: 0,
                };
                let body: &[Decl] = match &**element {
                    TypeNorm::Udt(n) => udts
                        .get(n)
                        .map(Vec::as_slice)
                        .ok_or_else(|| format!("member {name}: UDT {n} missing"))?,
                    _ => children,
                };
                for c in body {
                    kids.push(place_decl(c, &c.children, &mut first, shift, udts)?);
                }
                first.align(2);
                let stride = first.byte - start;
                array = Some(ArrayInfo {
                    bounds: bounds.clone(),
                    stride,
                    bool_row: None,
                });
                cur.byte = start + stride * count;
                cur.align(2);
            } else if **element == TypeNorm::Bool {
                let row = bounds
                    .last()
                    .map_or(1, |(a, b)| (b - a + 1).max(1) as usize);
                for i in 0..count {
                    if i % row == 0 {
                        cur.close_bools();
                    }
                    cur.bools += 1;
                    if cur.bools == 8 {
                        cur.byte += 1;
                        cur.bools = 0;
                    }
                }
                cur.align(2);
                array = Some(ArrayInfo {
                    bounds: bounds.clone(),
                    stride: 1,
                    bool_row: Some(row),
                });
            } else {
                let stride = match &**element {
                    TypeNorm::String(cap) => usize::from(*cap) + 2,
                    TypeNorm::Scalar(dt) => match dt {
                        DataType::Byte | DataType::Char => 1,
                        DataType::Word
                        | DataType::Int
                        | DataType::Date
                        | DataType::S5Time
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
                        _ => return Err(format!("member {name}: type has no width")),
                    },
                    _ => return Err(format!("member {name}: unsupported ARRAY element")),
                };
                let al = align_of(element).max(1);
                for _ in 0..count {
                    cur.align(al);
                    cur.byte += stride;
                }
                cur.align(2);
                array = Some(ArrayInfo {
                    bounds: bounds.clone(),
                    stride,
                    bool_row: None,
                });
            }
        }
        TypeNorm::Unknown(ty) => {
            return Err(format!("member {name}: type {ty} cannot be laid out"));
        }
        TypeNorm::Bool => unreachable!("BOOL returns above"),
    }
    Ok(Placed {
        name,
        byte: start + shift,
        bit: if kind == TypeNorm::Bool { start_bit } else { 0 },
        size: cur.byte - start,
        kind,
        children: kids,
        array,
    })
}

fn layout_of(
    tree: &DeclarationTree,
    udts: &HashMap<u16, Vec<Decl>>,
) -> Result<Vec<Placed>, String> {
    let mut cur = Cur::default();
    let mut out = Vec::new();
    for section in &tree.sections {
        if section.name.eq_ignore_ascii_case(b"CONST") {
            continue;
        }
        for decl in &section.declarations {
            out.push(place_decl(decl, &decl.children, &mut cur, 0, udts)?);
        }
    }
    Ok(out)
}

fn layout_equal(a: &[Placed], b: &[Placed]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).all(|(x, y)| {
        x.byte == y.byte
            && x.bit == y.bit
            && x.size == y.size
            && x.kind == y.kind
            && layout_equal(&x.children, &y.children)
    })
}

fn layout_difference(a: &[Placed], b: &[Placed], path: &str) -> String {
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        let here = if path.is_empty() {
            y.name.clone()
        } else {
            format!("{path}.{}", y.name)
        };
        if x.byte != y.byte || x.bit != y.bit || x.size != y.size || x.kind != y.kind {
            return format!(
                "{} at {}: {} byte {}..{} against {} byte {}..{}",
                here,
                i + 1,
                x.kind.display(),
                x.byte,
                x.byte + x.size,
                y.kind.display(),
                y.byte,
                y.byte + y.size
            );
        }
        if x.children.len() != y.children.len() || !layout_equal(&x.children, &y.children) {
            return layout_difference(&x.children, &y.children, &here);
        }
    }
    format!("member count {} against {}", a.len(), b.len())
}

fn decl_equal_tree(a: &[Decl], b: &[Decl], expected: &Expected, path: &str) -> Result<(), String> {
    if a.len() != b.len() {
        return Err(format!(
            "{path}: member count {} against {}",
            a.len(),
            b.len()
        ));
    }
    for (x, y) in a.iter().zip(b) {
        let old_name = String::from_utf8_lossy(&x.name).into_owned();
        let new_name = String::from_utf8_lossy(&y.name).into_owned();
        let old_leaf = old_name.trim_matches('"');
        let old_path = if path.is_empty() {
            old_leaf.to_owned()
        } else {
            format!("{path}.{old_leaf}")
        };
        let want_name = expected
            .names
            .get(&old_path)
            .map(|s| s.as_str())
            .unwrap_or(old_name.as_str());
        if new_name != want_name {
            return Err(format!(
                "{}: name is {new_name}, expected {want_name}",
                old_path
            ));
        }
        if norm_bytes(&x.ty) != norm_bytes(&y.ty) {
            return Err(format!(
                "{old_path}: type changed from {} to {}",
                String::from_utf8_lossy(&x.ty),
                String::from_utf8_lossy(&y.ty)
            ));
        }
        if x.initial != y.initial {
            return Err(format!(
                "{old_path}: initial value changed from {:?} to {:?}",
                x.initial.as_deref().map(String::from_utf8_lossy),
                y.initial.as_deref().map(String::from_utf8_lossy)
            ));
        }
        if x.attributes != y.attributes {
            return Err(format!("{old_path}: attributes changed"));
        }
        let before_c = x
            .comment
            .as_deref()
            .map(|c| String::from_utf8_lossy(c).trim().to_owned());
        let after_c = y
            .comment
            .as_deref()
            .map(|c| String::from_utf8_lossy(c).trim().to_owned());
        let want_c = match &before_c {
            Some(c) if !c.is_empty() => before_c.clone(),
            _ => expected
                .comments
                .get(&old_path)
                .cloned()
                .or(before_c.clone()),
        };
        if after_c != want_c {
            return Err(format!(
                "{old_path}: comment changed to {:?}, expected {:?}",
                after_c, want_c
            ));
        }
        decl_equal_tree(&x.children, &y.children, expected, &old_path)?;
    }
    Ok(())
}

fn resolve<'a>(
    nodes: &'a [Placed],
    shift: usize,
    segments: &[Seg],
    at: usize,
) -> Result<(usize, u8, &'a Placed), String> {
    let seg = segments.get(at).ok_or("empty path")?;
    let node = nodes
        .iter()
        .find(|n| n.name.eq_ignore_ascii_case(&seg.name))
        .ok_or_else(|| format!("{}: no such member", seg.name))?;
    let mut extra = shift;
    let mut bit = node.bit;
    if let Some(info) = &node.array {
        if seg.indices.is_empty() {
            return Err(format!("{}: ARRAY needs an index", seg.name));
        }
        let mut flat = 0usize;
        let mut mul = 1usize;
        for (dim, idx) in seg.indices.iter().enumerate().rev() {
            let (lo, hi) = *info
                .bounds
                .get(dim)
                .ok_or_else(|| format!("{}: too many indexes", seg.name))?;
            if *idx < lo || *idx > hi {
                return Err(format!("{}: index {idx} outside {lo}..{hi}", seg.name));
            }
            flat += (idx - lo) as usize * mul;
            let extent = (hi - lo + 1) as usize;
            mul *= extent;
        }
        match info.bool_row {
            Some(row) if row > 0 => {
                let row_bytes = row.div_ceil(8);
                extra += (flat / row) * row_bytes + (flat % row) / 8;
                bit = ((flat % row) % 8) as u8;
            }
            _ => extra += flat * info.stride,
        }
    } else if !seg.indices.is_empty() {
        return Err(format!("{}: not an ARRAY", seg.name));
    }
    if at + 1 == segments.len() {
        if !node.children.is_empty() && !node.kind.named() {
            return Err(format!("{}: not a value", seg.name));
        }
        if node.kind.named() && node.size > 0 && node.children.is_empty() {
            // a STRUCT/ARRAY value itself cannot be a BEGIN target
            return Err(format!("{}: a container", seg.name));
        }
        return Ok((node.byte + extra, bit, node));
    }
    if node.kind.named() {
        let child = resolve(&node.children, extra, segments, at + 1)?;
        return Ok(child);
    }
    Err(format!("{}: no member path below it", seg.name))
}

struct Seg {
    name: String,
    indices: Vec<i32>,
}

fn parse_path(path: &str) -> Result<Vec<Seg>, String> {
    let mut out = Vec::new();
    let mut rest = path.trim();
    while !rest.is_empty() {
        let mut name_end = rest.len();
        let mut bracket = None;
        for (i, c) in rest.char_indices() {
            if c == '.' {
                name_end = i;
                break;
            }
            if c == '[' && bracket.is_none() {
                name_end = i;
                bracket = Some(i);
                break;
            }
        }
        let name = rest[..name_end].trim().trim_matches('"').to_owned();
        let mut indices = Vec::new();
        let mut next = name_end;
        if bracket.is_some() {
            while rest[next..].starts_with('[') {
                let close = rest[next..]
                    .find(']')
                    .ok_or_else(|| format!("path {path}: unclosed ["))?;
                let inner = &rest[next + 1..next + close];
                for part in inner.split(',') {
                    let part = part.trim();
                    indices.push(
                        part.parse::<i32>()
                            .map_err(|_| format!("path {path}: bad index {inner}"))?,
                    );
                }
                next += close + 1;
            }
        }
        out.push(Seg { name, indices });
        if next >= rest.len() {
            break;
        }
        if rest[next..].starts_with('.') {
            next += 1;
        }
        rest = &rest[next..];
    }
    if out.is_empty() {
        return Err(format!("empty BEGIN path {path}"));
    }
    Ok(out)
}

fn begin_map(
    actuals: &[(Vec<u8>, Vec<u8>)],
    tree: &[Placed],
) -> Result<BTreeMap<(usize, u8), Vec<u8>>, String> {
    let mut out = BTreeMap::new();
    for (path, value) in actuals {
        let path_s = String::from_utf8_lossy(path).into_owned();
        let segs = parse_path(&path_s)?;
        let (byte, bit, node) =
            resolve(tree, 0, &segs, 0).map_err(|e| format!("BEGIN path {path_s}: {e}"))?;
        if node.kind.named() && !node.children.is_empty() {
            return Err(format!("BEGIN path {path_s} names a container"));
        }
        if out.insert((byte, bit), value.clone()).is_some() {
            return Err(format!(
                "BEGIN path {path_s}: two values at address {byte}.{bit}"
            ));
        }
    }
    Ok(out)
}

fn expected_path(path: &str, expected: &Expected) -> Result<String, String> {
    let segs = parse_path(path)?;
    let mut before_path = String::new();
    let mut out = String::new();
    for seg in &segs {
        if !out.is_empty() {
            out.push('.');
        }
        let key = if before_path.is_empty() {
            seg.name.clone()
        } else {
            format!("{before_path}.{}", seg.name)
        };
        let want = expected
            .names
            .get(&key)
            .cloned()
            .unwrap_or_else(|| seg.name.clone());
        out.push_str(&want);
        if !seg.indices.is_empty() {
            out.push('[');
            out.push_str(
                &seg.indices
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
            );
            out.push(']');
        }
        before_path = key;
    }
    Ok(out)
}

fn normalize_begin_path(path: &str) -> String {
    match parse_path(path) {
        Ok(segs) => segs
            .iter()
            .map(|s| {
                let mut p = s.name.clone();
                if !s.indices.is_empty() {
                    p.push('[');
                    p.push_str(
                        &s.indices
                            .iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join(","),
                    );
                    p.push(']');
                }
                p
            })
            .collect::<Vec<_>>()
            .join("."),
        Err(_) => path.to_owned(),
    }
}

fn collect_copied(
    sections: &[DeclSection],
    prefix: &str,
    expected: &Expected,
    report: &mut Report,
) {
    for section in sections {
        collect_decl_copied(&section.declarations, prefix, expected, report);
    }
}

fn collect_decl_copied(decls: &[Decl], prefix: &str, expected: &Expected, report: &mut Report) {
    for d in decls {
        let name = String::from_utf8_lossy(&d.name)
            .trim_matches('"')
            .to_owned();
        let path = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}.{name}")
        };
        if expected.names.contains_key(&path)
            && d.comment.as_deref().is_none_or(|c| c.is_empty())
            && let Some(comment) = expected.comments.get(&path)
        {
            report.comments_copied.push(format!("{path}: {comment}"));
        }
        collect_decl_copied(&d.children, &path, expected, report);
    }
}

/// The names and comments that differ between two texts of one block,
/// paired by declaration position; `prove` then checks the rest (types,
/// layout, values, lines) independently of the renamer.
pub fn expected_between(before: &str, after: &str) -> Result<Expected, String> {
    let before_parse = parse(before)?;
    let after_parse = parse(after)?;
    if before_parse.tree.sections.len() != after_parse.tree.sections.len() {
        return Err("the declaration sections differ".into());
    }
    let mut expected = Expected::default();
    for (a, b) in before_parse
        .tree
        .sections
        .iter()
        .zip(&after_parse.tree.sections)
    {
        if a.name != b.name {
            return Err(format!(
                "section {} became {}",
                String::from_utf8_lossy(&a.name),
                String::from_utf8_lossy(&b.name)
            ));
        }
        expected_walk(&a.declarations, &b.declarations, "", &mut expected)?;
    }
    Ok(expected)
}

fn expected_walk(
    a: &[Decl],
    b: &[Decl],
    prefix: &str,
    expected: &mut Expected,
) -> Result<(), String> {
    if a.len() != b.len() {
        return Err(format!(
            "{prefix}: member count {} against {}",
            a.len(),
            b.len()
        ));
    }
    for (x, y) in a.iter().zip(b) {
        let old_name = String::from_utf8_lossy(&x.name).into_owned();
        let new_name = String::from_utf8_lossy(&y.name).into_owned();
        let old_leaf = old_name.trim_matches('"');
        let old_path = if prefix.is_empty() {
            old_leaf.to_owned()
        } else {
            format!("{prefix}.{old_leaf}")
        };
        if old_name != new_name {
            expected.names.insert(old_path.clone(), new_name);
        }
        let before_c = x
            .comment
            .as_deref()
            .map(|c| String::from_utf8_lossy(c).trim().to_owned())
            .filter(|c| !c.is_empty());
        let after_c = y
            .comment
            .as_deref()
            .map(|c| String::from_utf8_lossy(c).trim().to_owned())
            .filter(|c| !c.is_empty());
        if before_c.is_none()
            && let Some(c) = after_c
        {
            expected.comments.insert(old_path.clone(), c);
        }
        expected_walk(&x.children, &y.children, &old_path, expected)?;
    }
    Ok(())
}

/// Proves that `after` is `before` with only declaration names and copied
/// comments changed (the check a repeated `M` runs on a take-names edit).
pub fn prove_names_only(
    before: &str,
    after: &str,
    udts: &BTreeMap<u16, String>,
) -> Result<Report, String> {
    let expected = expected_between(before, after)?;
    prove(before, after, udts, &expected)
}

#[derive(Debug, Clone)]
struct LineTok {
    kind: Kind,
    text: String,
}

fn line_tokens(line: &str) -> Vec<LineTok> {
    lexemes(line.as_bytes(), Comments::All)
        .filter(|l| !matches!(l.kind, Kind::Space | Kind::LineComment | Kind::BlockComment))
        .map(|l| LineTok {
            kind: l.kind,
            text: line[l.start..l.end].to_owned(),
        })
        .collect()
}

fn tok_punct(toks: &[LineTok], at: usize, ch: &str) -> bool {
    toks.get(at)
        .is_some_and(|t| t.kind == Kind::Punct && t.text == ch)
}

fn tok_word(toks: &[LineTok], at: usize, word: &str) -> bool {
    toks.get(at)
        .is_some_and(|t| t.kind == Kind::Word && t.text.eq_ignore_ascii_case(word))
}

fn decl_name(tok: &LineTok) -> Option<String> {
    matches!(tok.kind, Kind::Word | Kind::Symbol).then(|| tok.text.trim_matches('"').to_owned())
}

fn opens_struct(toks: &[LineTok]) -> bool {
    let Some(colon) = toks
        .iter()
        .position(|t| t.kind == Kind::Punct && t.text == ":")
    else {
        return false;
    };
    if toks.iter().any(|t| t.kind == Kind::Punct && t.text == ";") {
        return false;
    }
    let mut ty_end = toks.len();
    for (i, t) in toks.iter().enumerate().skip(colon + 1) {
        if t.kind == Kind::Pragma || (t.kind == Kind::Punct && t.text == ":") {
            ty_end = i;
            break;
        }
    }
    toks[..ty_end]
        .last()
        .is_some_and(|t| t.kind == Kind::Word && t.text.eq_ignore_ascii_case("STRUCT"))
}

fn path_in_expected(open: &[String], name: &str, expected: &Expected) -> bool {
    let path = if open.is_empty() {
        name.to_owned()
    } else {
        format!("{}.{name}", open.join("."))
    };
    expected.names.contains_key(&path)
}

fn begin_path_renamed(toks: &[LineTok], expected: &Expected) -> bool {
    let mut at = None;
    for i in 0..toks.len().saturating_sub(1) {
        if tok_punct(toks, i, ":") && tok_punct(toks, i + 1, "=") {
            at = Some(i);
            break;
        }
    }
    let Some(colon) = at else {
        return false;
    };
    begin_path_segments(&toks[..colon], expected)
}

fn begin_path_segments(toks: &[LineTok], expected: &Expected) -> bool {
    let mut open: Vec<String> = Vec::new();
    let mut depth = 0usize;
    for t in toks {
        if t.kind == Kind::Punct && t.text == "[" {
            depth += 1;
            continue;
        }
        if t.kind == Kind::Punct && t.text == "]" {
            depth = depth.saturating_sub(1);
            continue;
        }
        if depth > 0 {
            continue;
        }
        if t.kind == Kind::Punct && t.text == "." {
            continue;
        }
        if !matches!(t.kind, Kind::Word | Kind::Symbol) {
            continue;
        }
        let name = t.text.trim_matches('"').to_owned();
        open.push(name);
        let path = open.join(".");
        if expected.names.contains_key(&path) {
            return true;
        }
    }
    false
}

/// Line indices (0-based) that hold a renamed declaration or a BEGIN path
/// referring to one, found by scanning `before` independently of the renamer.
fn renamed_lines(before: &str, expected: &Expected) -> Result<BTreeSet<usize>, String> {
    let mut allowed = BTreeSet::new();
    let mut stack: Vec<String> = Vec::new();
    let mut pending: Vec<LineTok> = Vec::new();
    let mut pending_lines: Vec<usize> = Vec::new();
    let mut root_open = false;
    let mut in_begin = false;
    for (idx, raw) in before.split_inclusive('\n').enumerate() {
        let line = raw.trim_end_matches('\n').trim_end_matches('\r');
        let toks = line_tokens(line);
        if in_begin {
            if toks.is_empty() {
                continue;
            }
            if tok_word(&toks, 0, "END_DATA_BLOCK") {
                break;
            }
            pending.extend(toks);
            pending_lines.push(idx);
            let done = pending
                .iter()
                .any(|t| t.kind == Kind::Punct && t.text == ";");
            if done {
                if begin_path_renamed(&pending, expected) {
                    allowed.extend(pending_lines.iter().copied());
                }
                pending.clear();
                pending_lines.clear();
            }
            continue;
        }
        if toks.is_empty() {
            continue;
        }
        if toks
            .iter()
            .any(|t| tok_word(std::slice::from_ref(t), 0, "BEGIN"))
        {
            in_begin = true;
            pending.clear();
            pending_lines.clear();
            continue;
        }
        if !root_open {
            if toks.len() == 1 && tok_word(&toks, 0, "STRUCT")
                || (toks.len() == 2 && tok_word(&toks, 0, "STRUCT") && tok_punct(&toks, 1, ";"))
            {
                root_open = true;
            }
            continue;
        }
        if tok_word(&toks, 0, "END_STRUCT") {
            if !stack.is_empty() {
                stack.pop();
            } else {
                root_open = false;
            }
            pending.clear();
            pending_lines.clear();
            continue;
        }
        pending.extend(toks);
        pending_lines.push(idx);
        let done = pending
            .iter()
            .any(|t| t.kind == Kind::Punct && t.text == ";");
        let opens = opens_struct(&pending);
        if !(done || opens) {
            continue;
        }
        if let Some(first) = pending.first()
            && let Some(name) = decl_name(first)
            && !name.eq_ignore_ascii_case("END_DATA_BLOCK")
        {
            if path_in_expected(&stack, &name, expected) {
                allowed.extend(pending_lines.iter().copied());
            }
            if opens {
                stack.push(name);
            }
        }
        pending.clear();
        pending_lines.clear();
    }
    Ok(allowed)
}

fn check_lines(before: &str, after: &str, expected: &Expected) -> Result<(), String> {
    let before_lines: Vec<&str> = before.split_inclusive('\n').collect();
    let after_lines: Vec<&str> = after.split_inclusive('\n').collect();
    if before_lines.len() != after_lines.len() {
        return Err(format!(
            "the number of lines changed from {} to {}",
            before_lines.len(),
            after_lines.len()
        ));
    }
    let allowed = renamed_lines(before, expected)?;
    for (i, (a, b)) in before_lines.iter().zip(&after_lines).enumerate() {
        if a == b {
            continue;
        }
        if allowed.contains(&i) {
            continue;
        }
        return Err(format!(
            "line {} changed outside a renamed declaration or BEGIN path: {:?} against {:?}",
            i + 1,
            a.trim_end_matches(['\r', '\n']),
            b.trim_end_matches(['\r', '\n'])
        ));
    }
    Ok(())
}

/// Checks that `after` is `before` with only the selected names, their
/// `BEGIN` references and the listed comments changed.
pub fn prove(
    before: &str,
    after: &str,
    udts: &BTreeMap<u16, String>,
    expected: &Expected,
) -> Result<Report, String> {
    let before_parse = parse(before)?;
    let after_parse = parse(after)?;
    let udts = udt_decls(udts, &[&before_parse.tree, &after_parse.tree])?;
    check_lines(before, after, expected)?;

    if before_parse.tree.sections.len() != after_parse.tree.sections.len() {
        return Err("the declaration sections differ".into());
    }
    for (a, b) in before_parse
        .tree
        .sections
        .iter()
        .zip(&after_parse.tree.sections)
    {
        if a.name != b.name {
            return Err(format!(
                "section {} became {}",
                String::from_utf8_lossy(&a.name),
                String::from_utf8_lossy(&b.name)
            ));
        }
        decl_equal_tree(&a.declarations, &b.declarations, expected, "")?;
    }
    if norm_bytes(before_parse.tree.reference.as_deref().unwrap_or(&[]))
        != norm_bytes(after_parse.tree.reference.as_deref().unwrap_or(&[]))
    {
        return Err("the block's reference changed".into());
    }
    let before_placed = layout_of(&before_parse.tree, &udts)?;
    let after_placed = layout_of(&after_parse.tree, &udts)?;
    if !layout_equal(&before_placed, &after_placed) {
        return Err(format!(
            "the member layout changed: {}",
            layout_difference(&before_placed, &after_placed, "")
        ));
    }
    let before_values = begin_map(&before_parse.tree.actuals, &before_placed)?;
    let after_values = begin_map(&after_parse.tree.actuals, &after_placed)?;
    if before_values != after_values {
        let key = before_values
            .keys()
            .chain(after_values.keys())
            .find(|k| before_values.get(*k) != after_values.get(*k))
            .copied();
        return Err(match key {
            Some((byte, bit)) => format!(
                "BEGIN value at byte {byte}.{bit} changed from {:?} to {:?}",
                before_values
                    .get(&(byte, bit))
                    .map(|v| String::from_utf8_lossy(v).into_owned()),
                after_values
                    .get(&(byte, bit))
                    .map(|v| String::from_utf8_lossy(v).into_owned())
            ),
            None => "BEGIN values differ".into(),
        });
    }
    if before_parse.tree.actuals.len() != after_parse.tree.actuals.len() {
        let n = after_parse.tree.actuals.len();
        return Err(format!(
            "BEGIN has {n} assignments, expected {}",
            before_parse.tree.actuals.len()
        ));
    }
    for ((old_path, old_val), (new_path, new_val)) in before_parse
        .tree
        .actuals
        .iter()
        .zip(&after_parse.tree.actuals)
    {
        let old_s = String::from_utf8_lossy(old_path).into_owned();
        let new_s = String::from_utf8_lossy(new_path).into_owned();
        let want = expected_path(&old_s, expected)?;
        if normalize_begin_path(&new_s) != normalize_begin_path(&want) {
            return Err(format!(
                "BEGIN line {old_s} became {new_s}, expected {want}"
            ));
        }
        if old_val != new_val {
            return Err(format!("BEGIN value of {old_s} changed"));
        }
    }
    let mut report = Report::default();
    collect_copied(&before_parse.tree.sections, "", expected, &mut report);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::core::layout::parse_declarations_text;
    use crate::project::edit::take_names::text::rename_text;

    const SRC: &str = "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n\
        s : STRUCT\n a : INT ;\n b : BOOL ;\nEND_STRUCT ;\n\
        arr : ARRAY [1 .. 2] OF STRUCT\n x : INT := 5;\n y : BOOL ;\nEND_STRUCT ;\n\
        END_STRUCT ;\nBEGIN\n s.a := 7;\n arr[2].x := 9;\n arr[1].y := TRUE;\nEND_DATA_BLOCK\n";

    fn renamed() -> (String, String, Expected) {
        let parsed = parse_declarations_text(SRC).unwrap();
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        let mut names = BTreeMap::new();
        names.insert("s".to_string(), "Header".to_string());
        names.insert("s.a".to_string(), "Amount".to_string());
        names.insert("arr.x".to_string(), "Value".to_string());
        let mut comments = BTreeMap::new();
        comments.insert("s.a".to_string(), "copied note".to_string());
        let new = rename_text(&parsed, &names, &comments).unwrap();
        let expected = Expected { names, comments };
        (SRC.to_string(), new, expected)
    }

    #[test]
    fn a_name_only_rename_proves_equal_and_reports_copied_comments() {
        let (old, new, expected) = renamed();
        let report = prove(&old, &new, &BTreeMap::new(), &expected).unwrap();
        assert_eq!(report.comments_copied.len(), 1);
        assert!(
            report.comments_copied[0].contains("s.a"),
            "{:?}",
            report.comments_copied
        );
    }

    #[test]
    fn a_swapped_type_refuses_the_proof() {
        let (old, new, expected) = renamed();
        let broken = new.replacen("Amount : INT", "Amount : DINT", 1);
        let why = prove(&old, &broken, &BTreeMap::new(), &expected).unwrap_err();
        assert!(!why.is_empty());
    }

    #[test]
    fn a_changed_value_refuses_the_proof() {
        let (old, new, expected) = renamed();
        let broken = new.replacen(":= 9;", ":= 10;", 1);
        let why = prove(&old, &broken, &BTreeMap::new(), &expected).unwrap_err();
        assert!(why.contains("value") || why.contains("BEGIN"), "{why}");
    }

    #[test]
    fn a_lost_member_refuses_the_proof() {
        let (old, new, expected) = renamed();
        let broken = new.replacen(" b : BOOL ;\n", "", 1);
        let why = prove(&old, &broken, &BTreeMap::new(), &expected).unwrap_err();
        assert!(!why.is_empty());
    }

    #[test]
    fn a_changed_initial_value_refuses_the_proof() {
        let (old, new, expected) = renamed();
        let broken = new.replacen(":= 5;", ":= 6;", 1);
        let why = prove(&old, &broken, &BTreeMap::new(), &expected).unwrap_err();
        assert!(why.contains("initial"), "{why}");
    }

    #[test]
    fn bool_array_begin_values_key_by_their_real_bit_address() {
        let src = "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n\
            bits : ARRAY [0 .. 15] OF BOOL ;\n\
            tail : INT := 5;\n\
            END_STRUCT ;\nBEGIN\n bits[2] := TRUE;\n bits[9] := TRUE;\n tail := 7;\nEND_DATA_BLOCK\n";
        let parsed = parse(src).unwrap();
        let placed = layout_of(&parsed.tree, &HashMap::new()).unwrap();
        let map = begin_map(&parsed.tree.actuals, &placed).unwrap();
        assert_eq!(map.len(), 3, "{:?}", map.keys().collect::<Vec<_>>());
        assert!(
            map.contains_key(&(0, 2)),
            "{:?}",
            map.keys().collect::<Vec<_>>()
        );
        assert!(
            map.contains_key(&(1, 1)),
            "{:?}",
            map.keys().collect::<Vec<_>>()
        );
        assert!(
            map.contains_key(&(2, 0)),
            "{:?}",
            map.keys().collect::<Vec<_>>()
        );
        let parsed_text = parse_declarations_text(src).unwrap();
        let mut names = BTreeMap::new();
        names.insert("bits".to_string(), "Flags".to_string());
        let new = rename_text(&parsed_text, &names, &BTreeMap::new()).unwrap();
        prove(
            src,
            &new,
            &BTreeMap::new(),
            &Expected {
                names,
                comments: BTreeMap::new(),
            },
        )
        .unwrap();
    }

    #[test]
    fn two_dimensional_bool_array_rows_begin_at_a_byte() {
        let src = "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n\
            grid : ARRAY [0 .. 1, 0 .. 4] OF BOOL ;\n\
            tail : INT := 5;\n\
            END_STRUCT ;\nBEGIN\n grid[0, 0] := TRUE;\n grid[1, 0] := TRUE;\n grid[1, 2] := TRUE;\n tail := 7;\nEND_DATA_BLOCK\n";
        let parsed = parse(src).unwrap();
        let placed = layout_of(&parsed.tree, &HashMap::new()).unwrap();
        let map = begin_map(&parsed.tree.actuals, &placed).unwrap();
        assert_eq!(map.len(), 4, "{:?}", map.keys().collect::<Vec<_>>());
        assert!(map.contains_key(&(0, 0)));
        assert!(
            map.contains_key(&(1, 0)),
            "{:?}",
            map.keys().collect::<Vec<_>>()
        );
        assert!(
            map.contains_key(&(1, 2)),
            "{:?}",
            map.keys().collect::<Vec<_>>()
        );
        assert!(
            map.contains_key(&(2, 0)),
            "{:?}",
            map.keys().collect::<Vec<_>>()
        );
    }

    const HDR: &str = "DATA_BLOCK DB 1\nTITLE = Sample\nAUTHOR : Me\nFAMILY : TEST\nVERSION : 0.1\nSTRUCT\n\
        s : STRUCT\n a : INT ;\n b : BOOL ; // old note\nEND_STRUCT ;\n\
        END_STRUCT ;\nBEGIN\n s.a := 7;\nEND_DATA_BLOCK\n";

    fn renamed_hdr() -> (String, String, Expected) {
        let parsed = parse_declarations_text(HDR).unwrap();
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        let mut names = BTreeMap::new();
        names.insert("s".to_string(), "Header".to_string());
        names.insert("s.a".to_string(), "Amount".to_string());
        let new = rename_text(&parsed, &names, &BTreeMap::new()).unwrap();
        (
            HDR.to_string(),
            new,
            Expected {
                names,
                comments: BTreeMap::new(),
            },
        )
    }

    #[test]
    fn a_changed_header_line_refuses_the_proof() {
        let (old, new, expected) = renamed_hdr();
        prove(&old, &new, &BTreeMap::new(), &expected).unwrap();
        let broken = new.replace("AUTHOR : Me", "AUTHOR : Someone");
        let why = prove(&old, &broken, &BTreeMap::new(), &expected).unwrap_err();
        assert!(why.contains("line 3"), "{why}");
        let broken = new.replace("FAMILY : TEST", "FAMILY : OTHER");
        let why = prove(&old, &broken, &BTreeMap::new(), &expected).unwrap_err();
        assert!(why.contains("outside"), "{why}");
        let broken = new.replace("VERSION : 0.1", "VERSION : 0.2");
        assert!(prove(&old, &broken, &BTreeMap::new(), &expected).is_err());
    }

    #[test]
    fn a_changed_comment_line_outside_the_renamed_spans_refuses_the_proof() {
        let (old, new, expected) = renamed_hdr();
        let broken = new.replace("// old note", "// other note");
        let why = prove(&old, &broken, &BTreeMap::new(), &expected).unwrap_err();
        assert!(why.contains("outside"), "{why}");
    }

    #[test]
    fn a_changed_line_count_refuses_the_proof() {
        let (old, new, expected) = renamed_hdr();
        let broken = format!("{new}\n");
        let why = prove(&old, &broken, &BTreeMap::new(), &expected).unwrap_err();
        assert!(why.contains("number of lines"), "{why}");
    }

    #[test]
    fn only_the_udts_the_text_refers_to_are_parsed() {
        let src = "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n h : UDT 5 ;\nEND_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n";
        let parsed_text = parse_declarations_text(src).unwrap();
        let mut names = BTreeMap::new();
        names.insert("h".to_string(), "Header".to_string());
        let new = rename_text(&parsed_text, &names, &BTreeMap::new()).unwrap();
        let mut udts = BTreeMap::new();
        udts.insert(
            5u16,
            "TYPE UDT 5\nVERSION : 0.1\nSTRUCT\n x : INT ;\nEND_STRUCT ;\nEND_TYPE\n".to_string(),
        );
        udts.insert(
            99u16,
            "TYPE UDT 99\nVERSION : 0.1\nSTRUCT\n bad : ;\nEND_STRUCT ;\nEND_TYPE\n".to_string(),
        );
        prove(
            src,
            &new,
            &udts,
            &Expected {
                names,
                comments: BTreeMap::new(),
            },
        )
        .unwrap();
        // A referenced unreadable UDT still refuses.
        let mut bad = BTreeMap::new();
        bad.insert(
            5u16,
            "TYPE UDT 5\nVERSION : 0.1\nSTRUCT\n x : ;\nEND_STRUCT ;\nEND_TYPE\n".to_string(),
        );
        bad.insert(
            99u16,
            "TYPE UDT 99\nVERSION : 0.1\nSTRUCT\n bad : ;\nEND_STRUCT ;\nEND_TYPE\n".to_string(),
        );
        let parsed_text = parse_declarations_text(src).unwrap();
        let mut names = BTreeMap::new();
        names.insert("h".to_string(), "Header".to_string());
        let new = rename_text(&parsed_text, &names, &BTreeMap::new()).unwrap();
        assert!(
            prove(
                src,
                &new,
                &bad,
                &Expected {
                    names,
                    comments: BTreeMap::new()
                },
            )
            .is_err()
        );
    }
}
