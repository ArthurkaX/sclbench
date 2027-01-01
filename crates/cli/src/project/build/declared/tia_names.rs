//! Names for full DB operands in the STL written for TIA Portal: `DBn.DBW 2`
//! becomes `"DB name".member` only when the member is proven from the written
//! DB texts and the access is exactly its whole elementary value.

use crate::compare::tia_verify::layout::{self, BuildSources};
use regex::Regex;
use sclbench_mc7::DataType;
use sclbench_mc7::Width;
use sclbench_mc7::layout::{Field, Shape};
use sclbench_s7card::text::quote_if_needed;
use std::collections::BTreeMap;
use std::sync::LazyLock;

static DB_OPERAND: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bDB(\d+)\.(DBX|DBB|DBW|DBD)\s+(\d+)(?:\.(\d+))?").expect("a valid pattern")
});

#[derive(Clone, Debug)]
struct Member {
    path: Option<String>,
    byte: usize,
    bit: u8,
    size: usize,
    is_bool: bool,
    ty: DataType,
    container: bool,
}

#[derive(Clone, Debug)]
struct DbLayout {
    name: Option<String>,
    members: Vec<Member>,
    by_bit: BTreeMap<(usize, u8), Vec<usize>>,
    by_size: BTreeMap<(usize, usize), Vec<usize>>,
    container_size: BTreeMap<(usize, usize), usize>,
    covered: Vec<(usize, usize)>,
    conflicts: Vec<bool>,
    size: usize,
}

impl DbLayout {
    fn new(name: Option<String>, members: Vec<Member>, size: usize) -> Self {
        let mut by_bit: BTreeMap<(usize, u8), Vec<usize>> = BTreeMap::new();
        let mut by_size: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
        let mut container_size: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        let mut raw: Vec<(usize, usize)> = Vec::new();
        for (index, member) in members.iter().enumerate() {
            if member.container {
                *container_size
                    .entry((member.byte, member.size))
                    .or_default() += 1;
            } else if member.is_bool {
                by_bit
                    .entry((member.byte, member.bit))
                    .or_default()
                    .push(index);
            } else {
                by_size
                    .entry((member.byte, member.size))
                    .or_default()
                    .push(index);
            }
            let start = member.byte * 8 + usize::from(member.bit);
            let end = if member.is_bool {
                start + 1
            } else {
                (member.byte + member.size.max(1)) * 8
            };
            raw.push((start, end));
        }
        raw.sort_unstable();
        let mut covered: Vec<(usize, usize)> = Vec::new();
        for (start, end) in raw {
            match covered.last_mut() {
                Some(last) if start <= last.1 => last.1 = last.1.max(end),
                _ => covered.push((start, end)),
            }
        }
        let mut intervals: Vec<(usize, usize, usize)> = members
            .iter()
            .enumerate()
            .filter(|(_, m)| !m.container)
            .map(|(i, m)| {
                let start = m.byte * 8 + usize::from(m.bit);
                let end = if m.is_bool {
                    start + 1
                } else {
                    (m.byte + m.size.max(1)) * 8
                };
                (start, end, i)
            })
            .collect();
        intervals.sort_unstable();
        let mut conflicts = vec![false; members.len()];
        let mut active: Vec<(usize, usize)> = Vec::new();
        for (start, end, index) in intervals {
            active.retain(|&(active_end, _)| active_end > start);
            for &(_, active_index) in &active {
                conflicts[index] = true;
                conflicts[active_index] = true;
            }
            active.push((end, index));
        }
        Self {
            name,
            members,
            by_bit,
            by_size,
            container_size,
            covered,
            conflicts,
            size,
        }
    }
}

#[derive(Clone, Debug)]
enum DbState {
    Missing,
    Unreadable,
    Known(DbLayout),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AccessWidth {
    Bit,
    Byte,
    Word,
    Dword,
}

impl AccessWidth {
    fn from_code(code: &str) -> Self {
        match code {
            "DBX" => Self::Bit,
            "DBB" => Self::Byte,
            "DBW" => Self::Word,
            _ => Self::Dword,
        }
    }

    fn bytes(self) -> usize {
        match self {
            Self::Bit => 1,
            Self::Byte => 1,
            Self::Word => 2,
            Self::Dword => 4,
        }
    }

    fn tia_width(self) -> Option<Width> {
        match self {
            Self::Bit => None,
            Self::Byte => Some(Width::Byte),
            Self::Word => Some(Width::Word),
            Self::Dword => Some(Width::Dword),
        }
    }
}

#[derive(Clone, Debug)]
struct Replacement {
    block: String,
    line: usize,
    db: u16,
    byte: usize,
    bit: u8,
    width: AccessWidth,
    original: String,
    written: String,
    member_path: String,
}

#[derive(Default)]
struct Counts {
    total: usize,
    named: usize,
    kept: BTreeMap<String, usize>,
    replacements: Vec<Replacement>,
}

impl Counts {
    fn prove(&self, texts: &BTreeMap<String, (String, String)>) -> Result<(), String> {
        let mut sources = BuildSources::new();
        for (name, (_, text)) in texts {
            sources.insert(name, text.clone());
        }
        type GroupCache = BTreeMap<u16, Result<Vec<(usize, Vec<Field>)>, String>>;
        let mut groups: GroupCache = BTreeMap::new();
        for rec in &self.replacements {
            let key = format!("DB{}", rec.db);
            let source = sources.get(&key).ok_or_else(|| {
                format!(
                    "{}: {} names {key}, which is not written",
                    rec.block, rec.written
                )
            })?;
            let header = header_name(source)
                .ok_or_else(|| format!("{}: {key} has no readable DATA_BLOCK header", rec.block))?;
            let prefix = format!("\"{header}\".");
            let member_path = rec.written.strip_prefix(&prefix).ok_or_else(|| {
                format!(
                    "{}: written name {} does not start with {key}'s header \"{header}\".\"",
                    rec.block, rec.written
                )
            })?;
            if member_path != rec.member_path {
                return Err(format!(
                    "{}: written member path {member_path} differs from recorded {}",
                    rec.block, rec.member_path
                ));
            }
            if rec.db != 0 {
                groups
                    .entry(rec.db)
                    .or_insert_with(|| layout::db_path_groups(&sources, &key));
            }
            let resolved = match groups.get(&rec.db).and_then(|entry| entry.as_ref().ok()) {
                Some(fields) => layout::resolve_path_in_groups(&key, fields, member_path),
                None => layout::resolve_db_member(&sources, &key, member_path),
            }
            .map_err(|why| {
                format!(
                    "{}: written name {} does not resolve in {key}: {why}",
                    rec.block, rec.written
                )
            })?;
            let ok = match rec.width {
                AccessWidth::Bit => {
                    resolved.is_bool
                        && resolved.byte == rec.byte
                        && resolved.bit == rec.bit
                        && resolved.size == 0
                }
                _ => {
                    !resolved.is_bool
                        && !resolved.container
                        && resolved.byte == rec.byte
                        && resolved.bit == 0
                        && resolved.size == rec.width.bytes()
                }
            };
            if !ok {
                return Err(format!(
                    "{} line {}: {} resolves to byte {}, bit {}, size {}, is_bool {} in {key}, not original {}",
                    rec.block,
                    rec.line,
                    rec.written,
                    resolved.byte,
                    resolved.bit,
                    resolved.size,
                    resolved.is_bool,
                    rec.original
                ));
            }
        }
        Ok(())
    }

    fn operand(&mut self) {
        self.total += 1;
    }

    fn record(&mut self, replacement: Replacement) {
        self.named += 1;
        self.replacements.push(replacement);
    }

    fn keep(&mut self, reason: &str) {
        *self.kept.entry(reason.to_owned()).or_default() += 1;
    }

    fn line(&self) -> String {
        let kept: usize = self.kept.values().sum();
        let mut out = format!(
            "full DB operands: {}; named: {}; kept: {}",
            self.total, self.named, kept
        );
        if !self.kept.is_empty() {
            let reasons: Vec<String> = self
                .kept
                .iter()
                .map(|(reason, count)| format!("{reason}: {count}"))
                .collect();
            out.push_str(&format!(" ({})", reasons.join(", ")));
        }
        out
    }
}

fn quote_member(name: &str) -> Option<String> {
    if name.is_empty()
        || name.starts_with(['"', '#', '%'])
        || name.contains('"')
        || name.chars().any(char::is_control)
    {
        return None;
    }
    Some(quote_if_needed(name))
}

fn header_name(text: &str) -> Option<String> {
    let first = text.lines().find(|line| !line.trim().is_empty())?;
    let rest = first.trim_start().strip_prefix("DATA_BLOCK")?.trim_start();
    if let Some(inner) = rest.strip_prefix('"') {
        let close = inner.find('"')?;
        let name = &inner[..close];
        if !inner[close + 1..].trim().is_empty() {
            return None;
        }
        return Some(name.to_owned());
    }
    let mut parts = rest.split_whitespace();
    let head = parts.next()?;
    if head.eq_ignore_ascii_case("DB") {
        let number = parts.next()?;
        if parts.next().is_none() && number.bytes().all(|b| b.is_ascii_digit()) {
            return Some(format!("DB{number}"));
        }
    } else if let Some(number) = head.strip_prefix("DB").or_else(|| head.strip_prefix("db"))
        && !number.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit())
    {
        return Some(format!("DB{number}"));
    }
    if parts.next().is_some() {
        return None;
    }
    Some(head.to_owned())
}

fn legal_db_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['"', '#', '%'])
        && !name.contains('"')
        && !name.chars().any(char::is_control)
}

fn coords(mut flat: usize, extents: &[usize]) -> Vec<i64> {
    let mut out = vec![0i64; extents.len()];
    for i in (0..extents.len()).rev() {
        let extent = extents[i].max(1);
        out[i] = (flat % extent) as i64;
        flat /= extent;
    }
    out
}

type ArrayBounds = (Vec<(i32, i32)>, Vec<usize>, usize);

fn bounds_of(shape: &Shape) -> Option<ArrayBounds> {
    let Shape::Array { bounds, .. } = shape else {
        return None;
    };
    let extents = bounds
        .iter()
        .map(|(lo, hi)| usize::try_from(hi - lo + 1).ok())
        .collect::<Option<Vec<_>>>()?;
    let count = extents.iter().try_fold(1usize, |a, &b| a.checked_mul(b))?;
    Some((bounds.clone(), extents, count))
}

fn array_offset(
    bounds: &[(i32, i32)],
    extents: &[usize],
    count: usize,
    size: usize,
    indices: &[i64],
) -> Option<usize> {
    let mut remaining = count;
    let mut offset = 0usize;
    for (dim, &(lo, _)) in bounds.iter().enumerate() {
        let rel = indices.get(dim)?.checked_sub(i64::from(lo))?;
        if rel < 0 || rel as usize >= extents[dim] {
            return None;
        }
        remaining /= extents[dim];
        let stride = (size / count.max(1)) * remaining;
        offset = offset.checked_add((rel as usize).checked_mul(stride)?)?;
    }
    Some(offset)
}

fn emit_fields(fields: &[Field], add: usize, prefix: &str, out: &mut Vec<Member>) -> Option<usize> {
    let mut end = add;
    for field in fields {
        let name = quote_member(&field.name);
        let path = match (&name, prefix.is_empty()) {
            (Some(name), true) => Some(name.clone()),
            (Some(name), false) => Some(format!("{prefix}.{name}")),
            (None, true) => None,
            (None, false) => Some(format!("{prefix}.{}", field.name)),
        };
        let child_prefix = match &path {
            Some(path) => path.clone(),
            None => {
                if prefix.is_empty() {
                    field.name.clone()
                } else {
                    format!("{prefix}.{}", field.name)
                }
            }
        };
        let field_end = emit_occurrence(field, add, &path, &child_prefix, out);
        end = end.max(field_end);
    }
    Some(end)
}

fn emit_occurrence(
    field: &Field,
    add: usize,
    path: &Option<String>,
    child_prefix: &str,
    out: &mut Vec<Member>,
) -> usize {
    match &field.shape {
        Shape::Scalar(ty) => {
            let is_bool = *ty == DataType::Bool;
            let size = if is_bool {
                0
            } else {
                ty.db_width().unwrap_or(field.size)
            };
            out.push(Member {
                path: path.clone(),
                byte: field.byte + add,
                bit: if is_bool { field.bit } else { 0 },
                size,
                is_bool,
                ty: *ty,
                container: false,
            });
            if is_bool {
                field.byte + add + 1
            } else {
                field.byte + add + field.size
            }
        }
        Shape::String(cap) => {
            out.push(Member {
                path: path.clone(),
                byte: field.byte + add,
                bit: 0,
                size: usize::from(*cap) + 2,
                is_bool: false,
                ty: DataType::String,
                container: false,
            });
            field.byte + add + field.size
        }
        Shape::Struct => {
            if field.size == 0 && field.children.is_empty() {
                return field.byte + add;
            }
            out.push(Member {
                path: path.clone(),
                byte: field.byte + add,
                bit: 0,
                size: field.size,
                is_bool: false,
                ty: DataType::Struct,
                container: true,
            });
            let mut end = field.byte + add + field.size;
            if let Some(inner) = emit_fields(&field.children, add, child_prefix, out) {
                end = end.max(inner);
            }
            end
        }
        Shape::Array { element, .. } => {
            out.push(Member {
                path: path.clone(),
                byte: field.byte + add,
                bit: 0,
                size: field.size,
                is_bool: false,
                ty: DataType::Array,
                container: true,
            });
            let Some((bounds, extents, count)) = bounds_of(&field.shape) else {
                return field.byte + add + field.size;
            };
            let mut end = field.byte + add + field.size;
            if matches!(**element, Shape::Scalar(DataType::Bool)) {
                let row = extents.last().copied().unwrap_or(1).max(1);
                let row_bytes = row.div_ceil(8);
                for flat in 0..count {
                    let indices = coords(flat, &extents);
                    let idx: Vec<String> = indices
                        .iter()
                        .enumerate()
                        .map(|(dim, value)| {
                            let lo = i64::from(bounds[dim].0);
                            (value + lo).to_string()
                        })
                        .collect();
                    let elem_path = path.as_ref().map(|p| format!("{p}[{}]", idx.join(", ")));
                    let row_i = flat / row;
                    let bit_in_row = flat % row;
                    let byte = field.byte + add + row_i * row_bytes + bit_in_row / 8;
                    let bit = (bit_in_row % 8) as u8;
                    out.push(Member {
                        path: elem_path,
                        byte,
                        bit,
                        size: 0,
                        is_bool: true,
                        ty: DataType::Bool,
                        container: false,
                    });
                    end = end.max(byte + 1);
                }
                return end;
            }
            let elem_size = match &**element {
                Shape::Scalar(ty) => ty.db_width().unwrap_or(0),
                Shape::String(cap) => usize::from(*cap) + 2,
                Shape::Struct | Shape::Array { .. } => field.size / count.max(1),
            };
            if matches!(**element, Shape::Struct) {
                for flat in 0..count {
                    let indices = coords(flat, &extents);
                    let idx: Vec<String> = indices
                        .iter()
                        .enumerate()
                        .map(|(dim, value)| {
                            let lo = i64::from(bounds[dim].0);
                            (value + lo).to_string()
                        })
                        .collect();
                    let elem_path = match &path {
                        Some(p) => format!("{p}[{}]", idx.join(", ")),
                        None => format!("{child_prefix}[{}]", idx.join(", ")),
                    };
                    let Some(offset) = array_offset(
                        &bounds,
                        &extents,
                        count,
                        field.size,
                        &indices
                            .iter()
                            .enumerate()
                            .map(|(dim, value)| value + i64::from(bounds[dim].0))
                            .collect::<Vec<_>>(),
                    ) else {
                        continue;
                    };
                    if let Some(inner) = emit_fields(&field.children, add + offset, &elem_path, out)
                    {
                        end = end.max(inner);
                    }
                }
            } else if matches!(**element, Shape::Array { .. }) {
                // Nested arrays of arrays are left as addresses.
            } else {
                for flat in 0..count {
                    let indices = coords(flat, &extents);
                    let idx: Vec<String> = indices
                        .iter()
                        .enumerate()
                        .map(|(dim, value)| {
                            let lo = i64::from(bounds[dim].0);
                            (value + lo).to_string()
                        })
                        .collect();
                    let elem_path = path.as_ref().map(|p| format!("{p}[{}]", idx.join(", ")));
                    let Some(offset) = array_offset(
                        &bounds,
                        &extents,
                        count,
                        field.size,
                        &indices
                            .iter()
                            .enumerate()
                            .map(|(dim, value)| value + i64::from(bounds[dim].0))
                            .collect::<Vec<_>>(),
                    ) else {
                        continue;
                    };
                    let (ty, is_bool, size) = match &**element {
                        Shape::Scalar(ty) => (*ty, false, elem_size),
                        _ => (DataType::String, false, elem_size),
                    };
                    out.push(Member {
                        path: elem_path,
                        byte: field.byte + add + offset,
                        bit: 0,
                        size,
                        is_bool,
                        ty,
                        container: false,
                    });
                    end = end.max(field.byte + add + offset + size.max(1));
                }
            }
            end
        }
    }
}

fn load_db_state(sources: &BuildSources, db: u16) -> DbState {
    let key = format!("DB{db}");
    let Some(source) = sources.get(&key) else {
        return DbState::Missing;
    };
    let name = header_name(source);
    let groups = match layout::db_field_groups(sources, &key) {
        Ok(groups) => groups,
        Err(_) => return DbState::Unreadable,
    };
    let mut members = Vec::new();
    let mut size = 0usize;
    for (base, fields) in groups {
        if let Some(end) = emit_fields(&fields, base, "", &mut members) {
            size = size.max(end);
        }
    }
    DbState::Known(DbLayout::new(name, members, size))
}

fn masks(line: &str) -> (String, usize) {
    let bytes = line.as_bytes();
    let mut masked = bytes.to_vec();
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    let mut block_depth = 0usize;
    let mut comment_at = line.len();
    while i < bytes.len() {
        let b = bytes[i];
        if block_depth > 0 {
            masked[i] = b' ';
            if b == b'(' && bytes.get(i + 1) == Some(&b'*') {
                masked[i + 1] = b' ';
                block_depth += 1;
                i += 2;
                continue;
            }
            if b == b'*' && bytes.get(i + 1) == Some(&b')') {
                masked[i + 1] = b' ';
                block_depth -= 1;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if let Some(q) = quote {
            masked[i] = b' ';
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' | b'"' => {
                quote = Some(b);
                masked[i] = b' ';
                i += 1;
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                comment_at = i;
                break;
            }
            b'(' if bytes.get(i + 1) == Some(&b'*') => {
                masked[i] = b' ';
                masked[i + 1] = b' ';
                block_depth += 1;
                i += 2;
            }
            _ => i += 1,
        }
    }
    let masked = String::from_utf8_lossy(&masked[..comment_at]).into_owned();
    (masked, comment_at)
}

fn find_member(
    state: &DbLayout,
    byte: usize,
    bit: u8,
    width: AccessWidth,
) -> Result<Option<&Member>, &'static str> {
    let indices = match width {
        AccessWidth::Bit => state.by_bit.get(&(byte, bit)),
        _ => state.by_size.get(&(byte, width.bytes())),
    };
    if let Some(indices) = indices {
        if indices.len() > 1 {
            return Err("two members at address");
        }
        if let Some(&index) = indices.first() {
            if state.conflicts[index] {
                return Err("two members at address");
            }
            return Ok(Some(&state.members[index]));
        }
    }
    if width != AccessWidth::Bit
        && state
            .container_size
            .get(&(byte, width.bytes()))
            .copied()
            .unwrap_or(0)
            > 0
    {
        return Err("member is not elementary");
    }
    let bit_start = byte * 8 + usize::from(bit);
    let bit_end = match width {
        AccessWidth::Bit => bit_start + 1,
        _ => (byte + width.bytes()) * 8,
    };
    let at = state.covered.partition_point(|&(_, end)| end <= bit_start);
    if state
        .covered
        .get(at)
        .is_some_and(|&(start, end)| start < bit_end && end > bit_start)
    {
        return Err("not a whole member");
    }
    if width != AccessWidth::Bit && byte + width.bytes() > state.size.max(1) {
        return Err("address outside DB");
    }
    Ok(None)
}

fn apply_line(
    block: &str,
    line_no: usize,
    line: &str,
    states: &BTreeMap<u16, DbState>,
    in_call: &mut usize,
    counts: &mut Counts,
) -> String {
    let (masked, comment_at) = masks(line);
    let trimmed = masked.trim_start();
    let code = &line[..comment_at];
    let trailing = &line[comment_at..];
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("network") || lower.starts_with("title") {
        return line.to_owned();
    }
    let before_calls = *in_call;
    if lower.starts_with("call ") || lower.starts_with("call\t") {
        *in_call += masked
            .bytes()
            .filter(|&b| b == b'(')
            .count()
            .saturating_sub(masked.bytes().filter(|&b| b == b')').count());
    } else if *in_call > 0 {
        let opens = masked.bytes().filter(|&b| b == b'(').count();
        let closes = masked.bytes().filter(|&b| b == b')').count();
        *in_call = in_call.saturating_add(opens).saturating_sub(closes);
    }
    let mut replacements: Vec<(usize, usize, String)> = Vec::new();
    for caps in DB_OPERAND.captures_iter(&masked) {
        let whole = caps.get(0).expect("whole match");
        let db: u16 = match caps.get(1).and_then(|m| m.as_str().parse().ok()) {
            Some(db) => db,
            None => {
                counts.operand();
                counts.keep("bad operand");
                continue;
            }
        };
        let width = AccessWidth::from_code(caps.get(2).expect("width").as_str());
        let byte: usize = match caps.get(3).and_then(|m| m.as_str().parse().ok()) {
            Some(byte) => byte,
            None => {
                counts.operand();
                counts.keep("bad operand");
                continue;
            }
        };
        let bit: u8 = match caps.get(4).and_then(|m| m.as_str().parse().ok()) {
            Some(bit) if bit < 8 => bit,
            _ if width != AccessWidth::Bit => 0,
            _ => {
                counts.operand();
                counts.keep("bad operand");
                continue;
            }
        };
        counts.operand();
        let before = &masked[..whole.start()];
        let pointer = before.trim_end().ends_with("P#");
        let parameter = before_calls > 0 || before.contains(":=");
        if pointer {
            counts.keep("pointer P#DB");
            continue;
        }
        if parameter {
            counts.keep("block parameter");
            continue;
        }
        let Some(state) = states.get(&db) else {
            counts.keep("db not in build");
            continue;
        };
        let known = match state {
            DbState::Missing => {
                counts.keep("db not in build");
                continue;
            }
            DbState::Unreadable => {
                counts.keep("db layout not known");
                continue;
            }
            DbState::Known(layout) => layout,
        };
        let Some(db_name) = known.name.as_deref().filter(|name| legal_db_name(name)) else {
            counts.keep("db name not legal");
            continue;
        };
        match find_member(known, byte, bit, width) {
            Ok(Some(member)) => {
                let Some(member_path) = member.path.as_deref() else {
                    counts.keep("member name not legal");
                    continue;
                };
                let type_ok = match width {
                    AccessWidth::Bit => member.ty == DataType::Bool,
                    width => member.ty.load_width() == width.tia_width(),
                };
                if !type_ok {
                    counts.keep("type not accepted in STL");
                    continue;
                }
                let written = format!("\"{db_name}\".{member_path}");
                let original = whole.as_str().to_owned();
                counts.record(Replacement {
                    block: block.to_owned(),
                    line: line_no,
                    db,
                    byte,
                    bit,
                    width,
                    original,
                    written: written.clone(),
                    member_path: member_path.to_owned(),
                });
                replacements.push((whole.start(), whole.end(), written));
            }
            Ok(None) => counts.keep("no member at address"),
            Err(reason) => counts.keep(reason),
        }
    }
    if replacements.is_empty() {
        return line.to_owned();
    }
    let mut out = code.to_owned();
    for (start, end, replacement) in replacements.into_iter().rev() {
        out.replace_range(start..end, &replacement);
    }
    out.push_str(trailing);
    out
}

/// Rewrites full DB operands in the written STL texts, proves every written
/// name back to its address, and returns the one counts line for `tia-notes.txt`.
pub(in crate::project::build) fn rewrite(
    texts: &mut BTreeMap<String, (String, String)>,
) -> Result<String, String> {
    let mut sources = BuildSources::new();
    for (name, (_, text)) in texts.iter() {
        sources.insert(name, text.clone());
    }
    let mut states = BTreeMap::new();
    for name in texts.keys() {
        if let Some(number) = name
            .strip_prefix("DB")
            .and_then(|rest| rest.parse::<u16>().ok())
        {
            states.insert(number, load_db_state(&sources, number));
        }
    }
    let mut counts = Counts::default();
    for (name, (file, text)) in texts.iter_mut() {
        if !file.eq_ignore_ascii_case(&format!("{name}.awl")) {
            continue;
        }
        if name.starts_with("DB") || name.starts_with("UDT") {
            continue;
        }
        let mut out = String::with_capacity(text.len());
        let mut in_code = false;
        let mut in_call = 0usize;
        for (index, line) in text.split_inclusive('\n').enumerate() {
            let body = line.strip_suffix('\n').unwrap_or(line);
            let trimmed = body.trim_start();
            if !in_code {
                out.push_str(line);
                if trimmed.eq_ignore_ascii_case("BEGIN") || trimmed.eq_ignore_ascii_case("begin") {
                    in_code = true;
                }
                continue;
            }
            if trimmed
                .split_whitespace()
                .next()
                .is_some_and(|word| word.to_ascii_uppercase().starts_with("END_"))
            {
                out.push_str(line);
                in_code = false;
                continue;
            }
            let rewritten = apply_line(name, index + 1, body, &states, &mut in_call, &mut counts);
            out.push_str(&rewritten);
            if line.ends_with('\n') {
                out.push('\n');
            }
        }
        *text = out;
    }
    counts.prove(texts)?;
    Ok(counts.line())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db(text: &str) -> (String, String) {
        ("DB1.db".to_owned(), text.to_owned())
    }

    fn block(name: &str, body: &str) -> (String, (String, String)) {
        (
            name.to_owned(),
            (
                format!("{name}.awl"),
                format!(
                    "FUNCTION FC 1 : VOID\nVAR_TEMP\n  TMP : INT;\nEND_VAR\nBEGIN\n{body}\nEND_FUNCTION\n"
                ),
            ),
        )
    }

    fn run(db_text: &str, body: &str) -> (BTreeMap<String, (String, String)>, String) {
        let mut texts = BTreeMap::from([("DB1".to_owned(), db(db_text))]);
        texts.extend([block("FC1", body)]);
        let line = rewrite(&mut texts).expect("rewrite");
        (texts, line)
    }

    #[test]
    fn names_exact_elementary_members_arrays_nested_and_quoted() {
        let db_text = "DATA_BLOCK DB 1\nSTRUCT\n  x : INT;\n  flag : BOOL;\n  arr : ARRAY[1..2] OF INT;\n  inner : STRUCT\n    y : DINT;\n  END_STRUCT;\n  \"My Member\" : BYTE;\n  b : ARRAY[1..2] OF BOOL;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
        let body = "      L DB1.DBW 0;\n      A DB1.DBX 2.0;\n      L DB1.DBW 4;\n      L DB1.DBD 8;\n      L DB1.DBB 12;\n      A DB1.DBX 14.1;\n";
        let (texts, line) = run(db_text, body);
        let text = &texts["FC1"].1;
        assert!(text.contains("L \"DB1\".x;"), "{text}");
        assert!(text.contains("A \"DB1\".flag;"), "{text}");
        assert!(text.contains("L \"DB1\".arr[1];"), "{text}");
        assert!(text.contains("L \"DB1\".inner.y;"), "{text}");
        assert!(text.contains("L \"DB1\".\"My Member\";"), "{text}");
        assert!(text.contains("A \"DB1\".b[2];"), "{text}");
        assert!(
            line.contains("full DB operands: 6; named: 6; kept: 0"),
            "{line}"
        );
    }

    #[test]
    fn keeps_partial_overlap_outside_unsupported_type_and_missing_db_by_reason() {
        let db_text = "DATA_BLOCK DB 1\nSTRUCT\n  x : INT;\n  big : DINT;\n  s : STRING[2];\n  t : TIMER;\n  a : ARRAY[1..3] OF BYTE;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
        let body = "      L DB1.DBW 0;\n      L DB1.DBB 1;\n      L DB1.DBW 2;\n      L DB1.DBD 6;\n      L DB1.DBW 10;\n      L DB1.DBB 12;\n      L DB1.DBW 18;\n      L DB2.DBW 0;\n";
        let mut texts = BTreeMap::from([("DB1".to_owned(), db(db_text))]);
        texts.insert(
            "DB3".to_owned(),
            (
                "DB3.db".to_owned(),
                "DATA_BLOCK DB 3\nTITLE =\nVERSION : 0.0\n\nUDT 9\nBEGIN\nEND_DATA_BLOCK\n"
                    .to_owned(),
            ),
        );
        let (name, content) = block("FC1", &format!("{body}      L DB3.DBW 0;\n"));
        texts.insert(name, content);
        let line = rewrite(&mut texts).expect("rewrite");
        let text = &texts["FC1"].1;
        assert!(text.contains("L \"DB1\".x;"), "{text}");
        assert!(text.contains("L DB1.DBB 1;"), "{text}");
        assert!(text.contains("L DB1.DBW 2;"), "{text}");
        assert!(text.contains("L DB1.DBD 6;"), "{text}");
        assert!(text.contains("L DB1.DBW 10;"), "{text}");
        assert!(text.contains("L \"DB1\".a[1];"), "{text}");
        assert!(text.contains("L DB1.DBW 18;"), "{text}");
        assert!(text.contains("L DB2.DBW 0;"), "{text}");
        assert!(text.contains("L DB3.DBW 0;"), "{text}");
        assert!(
            line.contains("full DB operands: 9; named: 2; kept: 7"),
            "{line}"
        );
        for reason in [
            "not a whole member",
            "type not accepted in STL",
            "db layout not known",
            "db not in build",
            "address outside DB",
        ] {
            assert!(line.contains(reason), "{line}");
        }
    }

    #[test]
    fn keeps_pointer_and_block_parameter_and_does_not_touch_comments() {
        let db_text = "DATA_BLOCK DB 1\nSTRUCT\n  x : INT;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
        let body = "      L DB1.DBW 0;\n      L P#DB1.DBX 2.0 BYTE 1;\n      CALL FC 2 (\nIN0 := DB1.DBW 0);\n      L DB1.DBW 0; // DB1.DBW 0\n";
        let (texts, line) = run(db_text, body);
        let text = &texts["FC1"].1;
        assert!(text.contains("L \"DB1\".x;"), "{text}");
        assert!(text.contains("P#DB1.DBX 2.0 BYTE 1"), "{text}");
        assert!(text.contains("IN0 := DB1.DBW 0"), "{text}");
        assert!(text.contains("// DB1.DBW 0"), "{text}");
        assert_eq!(text.matches("L \"DB1\".x;").count(), 2, "{text}");
        assert!(
            line.contains("full DB operands: 4; named: 2; kept: 2"),
            "{line}"
        );
        assert!(line.contains("pointer P#DB: 1"), "{line}");
        assert!(line.contains("block parameter: 1"), "{line}");
    }

    #[test]
    fn names_udt_db_and_instance_db_members() {
        let udt = (
            "UDT9".to_owned(),
            (
                "UDT9.udt".to_owned(),
                "TYPE UDT 9\nVERSION : 0.0\nSTRUCT\n  val : INT;\nEND_STRUCT\nEND_TYPE\n"
                    .to_owned(),
            ),
        );
        let fb = (
            "FB2".to_owned(),
            (
                "FB2.awl".to_owned(),
                "FUNCTION_BLOCK FB 2\nVAR_INPUT\n  in1 : WORD;\nEND_VAR\nVAR\n  stat : INT;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n".to_owned(),
            ),
        );
        let mut texts = BTreeMap::from([
            (
                "DB2".to_owned(),
                (
                    "DB2.db".to_owned(),
                    "DATA_BLOCK DB 2\nTITLE =\nVERSION : 0.0\n\nFB 2\nBEGIN\nEND_DATA_BLOCK\n"
                        .to_owned(),
                ),
            ),
            (
                "DB3".to_owned(),
                (
                    "DB3.db".to_owned(),
                    "DATA_BLOCK DB 3\nTITLE =\nVERSION : 0.0\n\nUDT 9\nBEGIN\nEND_DATA_BLOCK\n"
                        .to_owned(),
                ),
            ),
            udt,
            fb,
            block("FC1", "      L DB2.DBW 0;\n      L DB3.DBW 0;\n"),
        ]);
        let line = rewrite(&mut texts).expect("rewrite");
        let text = &texts["FC1"].1;
        assert!(text.contains("L \"DB2\".in1;"), "{text}");
        assert!(text.contains("L \"DB3\".val;"), "{text}");
        assert!(line.contains("named: 2"), "{line}");
    }

    #[test]
    fn proof_rejects_a_mismatched_record() {
        let db_text = "DATA_BLOCK DB 1\nSTRUCT\n  x : INT;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
        let (texts, _) = run(db_text, "      L DB1.DBW 0;\n");
        let mut counts = Counts::default();
        let mut rec = Replacement {
            block: "FC1".to_owned(),
            line: 6,
            db: 1,
            byte: 2,
            bit: 0,
            width: AccessWidth::Word,
            original: "DB1.DBW 0".to_owned(),
            written: "\"DB1\".x".to_owned(),
            member_path: "x".to_owned(),
        };
        counts.record(rec.clone());
        assert!(counts.prove(&texts).is_err());
        rec.byte = 0;
        rec.original = "DB1.DBW 0".to_owned();
        let mut good = Counts::default();
        good.record(rec);
        assert!(good.prove(&texts).is_ok());
    }

    #[test]
    fn refuses_two_members_at_one_address_and_non_elementary_names() {
        let state = DbLayout::new(
            Some("DB1".to_owned()),
            vec![
                Member {
                    path: Some("x".to_owned()),
                    byte: 0,
                    bit: 0,
                    size: 2,
                    is_bool: false,
                    ty: DataType::Int,
                    container: false,
                },
                Member {
                    path: Some("y".to_owned()),
                    byte: 0,
                    bit: 0,
                    size: 2,
                    is_bool: false,
                    ty: DataType::Word,
                    container: false,
                },
            ],
            2,
        );
        assert_eq!(
            find_member(&state, 0, 0, AccessWidth::Word).unwrap_err(),
            "two members at address"
        );
        assert_eq!(
            find_member(
                &DbLayout::new(
                    Some("DB2".to_owned()),
                    vec![Member {
                        path: Some("s".to_owned()),
                        byte: 0,
                        bit: 0,
                        size: 4,
                        is_bool: false,
                        ty: DataType::String,
                        container: false,
                    }],
                    4,
                ),
                0,
                0,
                AccessWidth::Dword
            )
            .unwrap()
            .map(|m| m.ty),
            Some(DataType::String)
        );
        let quoted = quote_member("My Member").unwrap();
        assert_eq!(quoted, "\"My Member\"");
        assert!(quote_member("bad\"name").is_none());
    }
    #[test]
    fn multi_instance_sections_keep_their_word_boundaries() {
        let fb1 = (
            "FB1.awl".to_owned(),
            "FUNCTION_BLOCK FB 1\nVAR_INPUT\n  IN0 : INT;\n  IN1 : BOOL;\nEND_VAR\nVAR_OUTPUT\n  OUT1 : BOOL;\nEND_VAR\nVAR\n  STAT0 : BOOL;\n  STAT1 : INT;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n".to_owned(),
        );
        let fb2 = (
            "FB2.awl".to_owned(),
            "FUNCTION_BLOCK FB 2\nVAR\n  INST0 : FB1;\n  INST1 : FB1;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n".to_owned(),
        );
        let db2 = db("DATA_BLOCK DB 2\nTITLE =\nVERSION : 0.0\n\nFB 2\nBEGIN\nEND_DATA_BLOCK\n");
        let mut texts = BTreeMap::from([
            ("FB1".to_owned(), fb1),
            ("FB2".to_owned(), fb2),
            ("DB2".to_owned(), db2),
            block(
                "FC1",
                "      L DB2.DBW 0;\n      A DB2.DBX 2.0;\n      A DB2.DBX 4.0;\n      A DB2.DBX 6.0;\n      L DB2.DBW 8;\n      A DB2.DBX 12.0;\n",
            ),
        ]);
        let line = rewrite(&mut texts).expect("rewrite");
        let text = &texts["FC1"].1;
        assert!(text.contains("L \"DB2\".INST0.IN0;"), "{text}");
        assert!(text.contains("A \"DB2\".INST0.IN1;"), "{text}");
        assert!(text.contains("A \"DB2\".INST0.OUT1;"), "{text}");
        assert!(text.contains("A \"DB2\".INST0.STAT0;"), "{text}");
        assert!(text.contains("L \"DB2\".INST0.STAT1;"), "{text}");
        assert!(text.contains("A \"DB2\".INST1.IN1;"), "{text}");
        assert!(line.contains("named: 6"), "{line}");
    }

    #[test]
    fn keeps_overlapping_at_members_and_names_the_member_after_the_overlay() {
        let db_text = "DATA_BLOCK DB 1\nSTRUCT\n  x : WORD;\n  bits AT x : ARRAY[0..15] OF BOOL;\n  y : INT;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
        let (texts, line) = run(
            db_text,
            "      L DB1.DBW 0;\n      A DB1.DBX 0.0;\n      L DB1.DBW 2;\n",
        );
        let text = &texts["FC1"].1;
        assert!(text.contains("L DB1.DBW 0;"), "{text}");
        assert!(text.contains("A DB1.DBX 0.0;"), "{text}");
        assert!(text.contains("L \"DB1\".y;"), "{text}");
        assert!(
            line.contains("full DB operands: 3; named: 1; kept: 2"),
            "{line}"
        );
        assert!(line.contains("two members at address: 2"), "{line}");
    }

    #[test]
    fn keeps_bad_names_container_gap_outside_and_bad_operands() {
        let db_text = "DATA_BLOCK DB 1\nSTRUCT\n  b : BOOL;\n  i : INT;\n  s : STRUCT\n    v : INT;\n  END_STRUCT;\n  a : ARRAY[1..2] OF BYTE;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
        let (texts, line) = run(
            db_text,
            "      L DB1.DBB 1;\n      L DB1.DBW 4;\n      L DB1.DBW 6;\n      L DB1.DBB 8;\n      L DB99999999999999999999.DBW 0;\n      L DB1.DBX 0.9;\n      L DB1.DBW 2;\n",
        );
        let text = &texts["FC1"].1;
        assert!(text.contains("L DB1.DBB 1;"), "{text}");
        assert!(text.contains("L \"DB1\".s.v;"), "{text}");
        assert!(text.contains("L DB1.DBW 6;"), "{text}");
        assert!(text.contains("L DB1.DBB 8;"), "{text}");
        assert!(text.contains("L DB99999999999999999999.DBW 0;"), "{text}");
        assert!(text.contains("L DB1.DBX 0.9;"), "{text}");
        assert!(text.contains("L \"DB1\".i;"), "{text}");
        assert!(
            line.contains("full DB operands: 7; named: 2; kept: 5"),
            "{line}"
        );
        for reason in [
            "bad operand: 2",
            "member is not elementary: 1",
            "no member at address: 1",
            "address outside DB: 1",
        ] {
            assert!(line.contains(reason), "{line}");
        }
    }

    #[test]
    fn keeps_illegal_db_and_member_names() {
        let bad_db =
            db("DATA_BLOCK \"#BadDB\"\nSTRUCT\n  x : INT;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n");
        let bad_member = (
            "DB2".to_owned(),
            (
                "DB2.db".to_owned(),
                "DATA_BLOCK DB 2\nSTRUCT\n  \"#BadMember\" : INT;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n".to_owned(),
            ),
        );
        let mut texts = BTreeMap::from([
            ("DB1".to_owned(), bad_db),
            bad_member,
            block("FC1", "      L DB1.DBW 0;\n      L DB2.DBW 0;\n"),
        ]);
        let line = rewrite(&mut texts).expect("rewrite");
        let text = &texts["FC1"].1;
        assert!(text.contains("L DB1.DBW 0;"), "{text}");
        assert!(text.contains("L DB2.DBW 0;"), "{text}");
        assert!(
            line.contains("full DB operands: 2; named: 0; kept: 2"),
            "{line}"
        );
        assert!(line.contains("db name not legal: 1"), "{line}");
        assert!(line.contains("member name not legal: 1"), "{line}");
    }

    #[test]
    fn leaves_scl_bare_dbw_opn_strings_and_comments_alone() {
        let db_text = "DATA_BLOCK DB 1\nSTRUCT\n  x : INT;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
        let mut texts = BTreeMap::from([
            ("DB1".to_owned(), db(db_text)),
            (
                "FC2".to_owned(),
                (
                    "FC2.scl".to_owned(),
                    "FUNCTION FC 2 : VOID\nBEGIN\n  \"DB1\".x := 1;\n  DB1.DBW 0;\nEND_FUNCTION\n"
                        .to_owned(),
                ),
            ),
            block(
                "FC3",
                "      OPN DB 1;\n      L DBW 0;\n      L 'DB1.DBW 0';\n      (* DB1.DBW 0 *)\n      L DB1.DBW 0; // DB1.DBW 0\n",
            ),
        ]);
        let scl_before = texts["FC2"].1.clone();
        let line = rewrite(&mut texts).expect("rewrite");
        assert_eq!(texts["FC2"].1, scl_before);
        let text = &texts["FC3"].1;
        assert!(text.contains("OPN DB 1;"), "{text}");
        assert!(text.contains("L DBW 0;"), "{text}");
        assert!(text.contains("L 'DB1.DBW 0';"), "{text}");
        assert!(text.contains("(* DB1.DBW 0 *)"), "{text}");
        assert!(text.contains("// DB1.DBW 0"), "{text}");
        assert!(text.contains("L \"DB1\".x;"), "{text}");
        assert!(
            line.contains("full DB operands: 1; named: 1; kept: 0"),
            "{line}"
        );
    }

    #[test]
    fn quotes_db_and_member_names_with_dots_spaces_and_keywords() {
        let db_text = "DATA_BLOCK \"Line 1.2\"\nSTRUCT\n  \"A.B\" : INT;\n  TIME : INT;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
        let (texts, line) = run(db_text, "      L DB1.DBW 0;\n      L DB1.DBW 2;\n");
        let text = &texts["FC1"].1;
        assert!(text.contains("L \"Line 1.2\".\"A.B\";"), "{text}");
        assert!(text.contains("L \"Line 1.2\".\"TIME\";"), "{text}");
        assert!(line.contains("named: 2"), "{line}");
    }

    #[test]
    fn names_multi_dim_arrays_struct_arrays_and_bool_rows() {
        let db_text = "DATA_BLOCK DB 1\nSTRUCT\n  m : ARRAY[1..2, 1..2] OF INT;\n  s : ARRAY[1..2] OF STRUCT\n    a : BOOL;\n    b : INT;\n  END_STRUCT;\n  bs : ARRAY[1..10] OF BOOL;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n";
        let (texts, line) = run(
            db_text,
            "      L DB1.DBW 0;\n      L DB1.DBW 6;\n      A DB1.DBX 12.0;\n      L DB1.DBW 14;\n      A DB1.DBX 17.1;\n",
        );
        let text = &texts["FC1"].1;
        assert!(text.contains("L \"DB1\".m[1, 1];"), "{text}");
        assert!(text.contains("L \"DB1\".m[2, 2];"), "{text}");
        assert!(text.contains("A \"DB1\".s[2].a;"), "{text}");
        assert!(text.contains("L \"DB1\".s[2].b;"), "{text}");
        assert!(text.contains("A \"DB1\".bs[10];"), "{text}");
        assert!(
            line.contains("full DB operands: 5; named: 5; kept: 0"),
            "{line}"
        );
    }
}
