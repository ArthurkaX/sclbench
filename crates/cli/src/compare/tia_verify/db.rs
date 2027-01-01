//! DB declarations and start values: the declaration map used by the
//! default-start-value rule, and the assignments of a DB's BEGIN section.

use super::lexer::{SpanTok, Tok};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DefaultKind {
    Bool,
    Integer,
    Char,
    Real,
    String,
    Time,
    S5Time,
    Tod,
    Date,
    DateTime,
    Unknown,
}

#[derive(Clone, Debug)]
pub(crate) struct DeclInfo {
    pub kind: DefaultKind,
    pub has_init: bool,
    pub type_name: String,
}

fn kind_from_name(name: &str) -> DefaultKind {
    match name {
        "BOOL" => DefaultKind::Bool,
        "INT" | "DINT" | "UINT" | "UDINT" | "WORD" | "BYTE" | "DWORD" => DefaultKind::Integer,
        "CHAR" => DefaultKind::Char,
        "REAL" => DefaultKind::Real,
        "STRING" => DefaultKind::String,
        "TIME" => DefaultKind::Time,
        "S5TIME" => DefaultKind::S5Time,
        "TOD" | "TIME_OF_DAY" => DefaultKind::Tod,
        "DATE" => DefaultKind::Date,
        "DT" | "DATE_AND_TIME" => DefaultKind::DateTime,
        _ => DefaultKind::Unknown,
    }
}

fn type_kind(type_tokens: &[String]) -> DefaultKind {
    if let Some(of) = type_tokens.iter().rposition(|t| t == "OF")
        && let Some(name) = type_tokens[of + 1..]
            .iter()
            .find(|t| t.chars().next().is_some_and(|c| c.is_ascii_alphabetic()))
    {
        return kind_from_name(name);
    }
    if let Some(name) = type_tokens
        .iter()
        .find(|t| t.chars().next().is_some_and(|c| c.is_ascii_alphabetic()))
    {
        return kind_from_name(name);
    }
    DefaultKind::Unknown
}

fn parse_decls(
    tokens: &[SpanTok],
    mut i: usize,
    prefix: &str,
    map: &mut BTreeMap<String, DeclInfo>,
) -> usize {
    while i < tokens.len() {
        match &tokens[i].tok {
            Tok::Ident(v) if v == "END_STRUCT" => return i + 1,
            Tok::Punct(p) if p == ";" => {
                i += 1;
                continue;
            }
            Tok::Ident(name)
                if i + 1 < tokens.len() && tokens[i + 1].tok == Tok::Punct(":".to_owned()) =>
            {
                let full = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix}.{name}")
                };
                let mut j = i + 2;
                let mut nested = None;
                let mut has_init = false;
                let mut in_init = false;
                let mut ty_tokens = Vec::new();
                while j < tokens.len() {
                    match &tokens[j].tok {
                        Tok::Punct(p) if p == ";" => break,
                        Tok::Punct(p) if p == ":=" => {
                            has_init = true;
                            in_init = true;
                        }
                        Tok::Ident(v) if v == "STRUCT" && !in_init => {
                            nested = Some(j);
                            break;
                        }
                        Tok::Comment(_) => {}
                        other if !in_init => ty_tokens.push(match other {
                            Tok::Ident(v) => v.clone(),
                            Tok::Path(v) => v.clone(),
                            Tok::Int(n) => n.to_string(),
                            Tok::Punct(p) => p.clone(),
                            _ => String::new(),
                        }),
                        _ => {}
                    }
                    j += 1;
                }
                if let Some(struct_at) = nested {
                    map.insert(
                        full.clone(),
                        DeclInfo {
                            kind: DefaultKind::Unknown,
                            has_init,
                            type_name: "STRUCT".to_owned(),
                        },
                    );
                    let after = parse_decls(tokens, struct_at + 1, &full, map);
                    i = if after < tokens.len() && tokens[after].tok == Tok::Punct(";".to_owned()) {
                        after + 1
                    } else {
                        after
                    };
                    continue;
                }
                map.insert(
                    full,
                    DeclInfo {
                        kind: type_kind(&ty_tokens),
                        has_init,
                        type_name: ty_tokens.join(" "),
                    },
                );
                i = if j < tokens.len() && tokens[j].tok == Tok::Punct(";".to_owned()) {
                    j + 1
                } else {
                    j
                };
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    i
}

/// Reads the DB's declaration map from its normalized declaration tokens.
pub(crate) fn decl_map(decl_tokens: &[SpanTok]) -> BTreeMap<String, DeclInfo> {
    let mut map = BTreeMap::new();
    if let Some(root) = decl_tokens
        .iter()
        .position(|t| matches!(&t.tok, Tok::Ident(v) if v == "STRUCT"))
    {
        parse_decls(decl_tokens, root + 1, "", &mut map);
    }
    map
}

#[derive(Clone, Debug)]
pub(crate) struct DeclInit {
    pub path: String,
    pub kind: DefaultKind,
    pub assign_idx: usize,
    pub line: usize,
    pub array_bounds: Option<Vec<(i64, i64)>>,
    pub init: Vec<SpanTok>,
}

fn parse_array_bounds(ty_tokens: &[String]) -> Option<Vec<(i64, i64)>> {
    let arr_at = ty_tokens.iter().position(|t| t == "ARRAY")?;
    let open = ty_tokens[arr_at + 1..]
        .iter()
        .position(|t| t == "[")
        .map(|o| arr_at + 1 + o)?;
    let close = ty_tokens[open + 1..]
        .iter()
        .position(|t| t == "]")
        .map(|c| open + 1 + c)?;
    let mut bounds = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    for t in &ty_tokens[open + 1..close] {
        if t == "," {
            if cur.len() == 3 && cur[1] == ".." {
                bounds.push((cur[0].parse().ok()?, cur[2].parse().ok()?));
            } else {
                return None;
            }
            cur.clear();
        } else {
            cur.push(t.as_str());
        }
    }
    if cur.len() == 3 && cur[1] == ".." {
        bounds.push((cur[0].parse().ok()?, cur[2].parse().ok()?));
    } else {
        return None;
    }
    (!bounds.is_empty()).then_some(bounds)
}

fn collect_decl_inits(
    tokens: &[SpanTok],
    mut i: usize,
    prefix: &str,
    out: &mut Vec<DeclInit>,
) -> usize {
    while i < tokens.len() {
        match &tokens[i].tok {
            Tok::Ident(v) if v == "END_STRUCT" => return i + 1,
            Tok::Punct(p) if p == ";" => {
                i += 1;
                continue;
            }
            Tok::Ident(name)
                if i + 1 < tokens.len() && tokens[i + 1].tok == Tok::Punct(":".to_owned()) =>
            {
                let full = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix}.{name}")
                };
                let mut j = i + 2;
                let mut nested = None;
                let mut assign_idx = None;
                let mut ty_tokens = Vec::new();
                while j < tokens.len() {
                    match &tokens[j].tok {
                        Tok::Punct(p) if p == ";" => break,
                        Tok::Punct(p) if p == ":=" && assign_idx.is_none() => {
                            assign_idx = Some(j);
                        }
                        Tok::Ident(v) if v == "STRUCT" && assign_idx.is_none() => {
                            nested = Some(j);
                            break;
                        }
                        Tok::Comment(_) => {}
                        other if assign_idx.is_none() => ty_tokens.push(match other {
                            Tok::Ident(v) => v.clone(),
                            Tok::Path(v) => v.clone(),
                            Tok::Int(n) => n.to_string(),
                            Tok::Punct(p) => p.clone(),
                            _ => String::new(),
                        }),
                        _ => {}
                    }
                    j += 1;
                }
                if let Some(struct_at) = nested {
                    let after = collect_decl_inits(tokens, struct_at + 1, &full, out);
                    i = if after < tokens.len() && tokens[after].tok == Tok::Punct(";".to_owned()) {
                        after + 1
                    } else {
                        after
                    };
                    continue;
                }
                if let Some(ai) = assign_idx {
                    let init: Vec<SpanTok> = tokens[ai + 1..j]
                        .iter()
                        .filter(|t| !matches!(t.tok, Tok::Comment(_)))
                        .cloned()
                        .collect();
                    out.push(DeclInit {
                        path: full,
                        kind: type_kind(&ty_tokens),
                        assign_idx: ai,
                        line: tokens[ai].line,
                        array_bounds: parse_array_bounds(&ty_tokens),
                        init,
                    });
                }
                i = if j < tokens.len() && tokens[j].tok == Tok::Punct(";".to_owned()) {
                    j + 1
                } else {
                    j
                };
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    i
}

/// Collects every declaration initializer (`:= ...`) inside a global DB's `STRUCT`,
/// keyed by its token index in `decl_tokens`.
pub(crate) fn decl_inits(decl_tokens: &[SpanTok]) -> BTreeMap<usize, DeclInit> {
    let mut list = Vec::new();
    if let Some(root) = decl_tokens
        .iter()
        .position(|t| matches!(&t.tok, Tok::Ident(v) if v == "STRUCT"))
    {
        collect_decl_inits(decl_tokens, root + 1, "", &mut list);
    }
    list.into_iter().map(|d| (d.assign_idx, d)).collect()
}

/// Splits a declaration initializer token list on top-level commas (`'L', 'D'` -> `[['L'], ['D']]`).
pub(crate) fn split_init_elements(init: &[SpanTok]) -> Vec<Vec<SpanTok>> {
    let mut parts = Vec::new();
    let mut cur = Vec::new();
    let mut depth = 0usize;
    for t in init {
        match &t.tok {
            Tok::Punct(p) if p == "(" || p == "[" => {
                depth += 1;
                cur.push(t.clone());
            }
            Tok::Punct(p) if p == ")" || p == "]" => {
                depth = depth.saturating_sub(1);
                cur.push(t.clone());
            }
            Tok::Punct(p) if p == "," && depth == 0 => {
                if !cur.is_empty() {
                    parts.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(t.clone()),
        }
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    parts
}

/// Whether every value in a declaration initializer equals the type's default.
pub(crate) fn is_default_init(kind: DefaultKind, init: &[SpanTok]) -> bool {
    let elems = split_init_elements(init);
    !elems.is_empty()
        && elems
            .iter()
            .all(|e| e.len() == 1 && is_default(kind, &e[0].tok))
}

/// Expands array bounds into element paths with their corresponding initializer tokens.
/// Returns `None` for non-arrays or when bounds cannot be enumerated reasonably.
pub(crate) fn array_init_elements(
    base_path: &str,
    bounds: &[(i64, i64)],
    init: &[SpanTok],
) -> Option<Vec<(String, Vec<SpanTok>)>> {
    let elems = split_init_elements(init);
    if elems.is_empty() || bounds.is_empty() {
        return None;
    }
    let mut coords = vec![Vec::new()];
    for &(lo, hi) in bounds {
        if hi < lo || hi - lo > 10_000 {
            return None;
        }
        let mut next = Vec::new();
        for prefix in &coords {
            for idx in lo..=hi {
                let mut p = prefix.clone();
                p.push(idx);
                next.push(p);
                if next.len() > 20_000 {
                    return None;
                }
            }
        }
        coords = next;
    }
    let single = elems.len() == 1;
    let mut out = Vec::with_capacity(coords.len());
    for (i, c) in coords.into_iter().enumerate() {
        let val = if single {
            elems[0].clone()
        } else if let Some(v) = elems.get(i) {
            v.clone()
        } else {
            break;
        };
        let suffix = c.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        out.push((format!("{base_path}[{suffix}]"), val));
    }
    Some(out)
}

/// Reads an FB's instance declaration map (`VAR_INPUT`, `VAR_OUTPUT`, `VAR_IN_OUT`, `VAR`).
pub(crate) fn fb_decl_map(tokens: &[SpanTok]) -> BTreeMap<String, DeclInfo> {
    let mut map = BTreeMap::new();
    let mut i = 0usize;
    while i < tokens.len() {
        if matches!(&tokens[i].tok, Tok::Ident(v) if v == "BEGIN") {
            break;
        }
        if matches!(
            &tokens[i].tok,
            Tok::Ident(v) if matches!(v.as_str(), "VAR_INPUT" | "VAR_OUTPUT" | "VAR_IN_OUT" | "VAR")
        ) {
            let mut j = i + 1;
            let mut depth = 0usize;
            while j < tokens.len() {
                match &tokens[j].tok {
                    Tok::Ident(v) if v == "STRUCT" => depth += 1,
                    Tok::Ident(v) if v == "END_STRUCT" => depth = depth.saturating_sub(1),
                    Tok::Ident(v) if v == "END_VAR" && depth == 0 => break,
                    _ => {}
                }
                j += 1;
            }
            parse_decls(&tokens[i + 1..j], 0, "", &mut map);
            i = j + 1;
            continue;
        }
        i += 1;
    }
    map
}

pub(crate) fn strip_indices(path: &str) -> String {
    let mut out = String::new();
    let mut skip = false;
    for part in path.split('.') {
        if !out.is_empty() {
            out.push('.');
        }
        for c in part.chars() {
            if c == '[' {
                skip = true;
            } else if c == ']' {
                skip = false;
            } else if !skip {
                out.push(c);
            }
        }
    }
    out
}

fn generic_default(tok: &Tok) -> bool {
    match tok {
        Tok::Ident(v) => v == "FALSE",
        Tok::Int(0) => true,
        Tok::TypedInt { val, .. } => *val == 0,
        Tok::Hex { val, .. } => *val == 0,
        Tok::Real(v) => *v == 0.0,
        Tok::Time { ms, .. } => *ms == 0,
        Tok::Date(v) => v == "1990-01-01",
        Tok::Tod(v) => v == "00:00:00.000",
        Tok::DateTime(v) => v == "1990-01-01-00:00:00.000",
        Tok::Str(v) => v == "''" || v == "\"\"",
        _ => false,
    }
}

fn is_default(kind: DefaultKind, tok: &Tok) -> bool {
    match kind {
        DefaultKind::Unknown => generic_default(tok),
        DefaultKind::Bool => matches!(tok, Tok::Ident(v) if v == "FALSE"),
        DefaultKind::Integer => matches!(
            tok,
            Tok::Int(0) | Tok::TypedInt { val: 0, .. } | Tok::Hex { val: 0, .. }
        ),
        DefaultKind::Char => matches!(tok, Tok::Str(v) if v == "' '"),
        DefaultKind::Real => matches!(tok, Tok::Real(v) if *v == 0.0),
        DefaultKind::String => matches!(tok, Tok::Str(v) if v == "''" || v == "\"\""),
        DefaultKind::Time => matches!(tok, Tok::Time { kind, ms: 0 } if kind == "TIME"),
        DefaultKind::S5Time => matches!(tok, Tok::Time { kind, ms: 0 } if kind == "S5TIME"),
        DefaultKind::Tod => matches!(tok, Tok::Tod(v) if v == "00:00:00.000"),
        DefaultKind::Date => matches!(tok, Tok::Date(v) if v == "1990-01-01"),
        DefaultKind::DateTime => {
            matches!(tok, Tok::DateTime(v) if v == "1990-01-01-00:00:00.000")
        }
    }
}

/// Whether an omitted start value is the type's default and the declaration
/// carries no other initial value.
pub(crate) fn is_default_omission(
    map: &BTreeMap<String, DeclInfo>,
    path: &str,
    value: &[SpanTok],
) -> bool {
    let tokens: Vec<&SpanTok> = value
        .iter()
        .filter(|t| !matches!(t.tok, Tok::Comment(_)))
        .collect();
    if tokens.len() != 1 {
        return false;
    }
    let key = strip_indices(path);
    match map.get(&key) {
        Some(info) if info.has_init => false,
        Some(info) => is_default(info.kind, &tokens[0].tok),
        None => generic_default(&tokens[0].tok),
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Assignment {
    pub value: Vec<SpanTok>,
    pub line: usize,
}

fn path_string(tokens: &[SpanTok]) -> String {
    let mut out = String::new();
    for t in tokens {
        match &t.tok {
            Tok::Ident(v) | Tok::Path(v) => out.push_str(v),
            Tok::Int(n) => out.push_str(&n.to_string()),
            Tok::Punct(p) => out.push_str(p),
            _ => {}
        }
    }
    out
}

#[derive(Clone, Debug)]
pub(crate) struct BodyComment {
    pub text: String,
    pub line: usize,
    pub after: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct DbAssignments {
    pub map: BTreeMap<String, Assignment>,
    pub duplicate: Option<(String, usize)>,
    pub comments: Vec<BodyComment>,
}

fn collect_comments(cur: &[SpanTok], after: &Option<String>, out: &mut Vec<BodyComment>) {
    for t in cur {
        if let Tok::Comment(text) = &t.tok {
            out.push(BodyComment {
                text: text.clone(),
                line: t.line,
                after: after.clone(),
            });
        }
    }
}

fn finish_chunk(
    cur: &mut Vec<SpanTok>,
    last_path: &mut Option<String>,
    result: &mut DbAssignments,
) {
    if let Some(assign_at) = cur
        .iter()
        .position(|x| x.tok == Tok::Punct(":=".to_owned()))
    {
        collect_comments(&cur[..assign_at], last_path, &mut result.comments);
        let path = path_string(&cur[..assign_at]);
        let value: Vec<SpanTok> = cur[assign_at + 1..cur.len() - 1].to_vec();
        let at_line = cur
            .iter()
            .find(|x| !matches!(x.tok, Tok::Comment(_)))
            .map(|x| x.line)
            .unwrap_or(1);
        if !path.is_empty() {
            if result.map.contains_key(&path) {
                if result.duplicate.is_none() {
                    result.duplicate = Some((path.clone(), at_line));
                }
            } else {
                result.map.insert(
                    path.clone(),
                    Assignment {
                        value,
                        line: at_line,
                    },
                );
            }
            *last_path = Some(path);
        }
    } else {
        collect_comments(cur, last_path, &mut result.comments);
    }
    cur.clear();
}

/// Splits the tokens after BEGIN into `path := value;` assignments, keeping
/// duplicate paths and the comments between assignments.
pub(crate) fn assignments(body: &[SpanTok]) -> DbAssignments {
    let mut result = DbAssignments {
        map: BTreeMap::new(),
        duplicate: None,
        comments: Vec::new(),
    };
    let mut cur: Vec<SpanTok> = Vec::new();
    let mut last_path: Option<String> = None;
    for t in body {
        if matches!(&t.tok, Tok::Ident(v) if v == "END_DATA_BLOCK") {
            break;
        }
        cur.push(t.clone());
        if t.tok == Tok::Punct(";".to_owned()) {
            finish_chunk(&mut cur, &mut last_path, &mut result);
        }
    }
    if !cur.is_empty() {
        finish_chunk(&mut cur, &mut last_path, &mut result);
    }
    result
}
