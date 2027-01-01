//! Timer state defaults in a DB declaration: only a parent whose declared
//! type is a timer may take TIA's default state values.

use super::db;
use super::layout::{self, BuildSources};
use super::lexer::{SpanTok, Tok, normalize};
use std::collections::{BTreeMap, BTreeSet};

fn is_timer_decl_type(name: &str) -> bool {
    matches!(
        name.trim().trim_matches('"').to_ascii_uppercase().as_str(),
        "IEC_TIMER" | "TON_TIME" | "TOF_TIME" | "TP_TIME" | "TON" | "TOF" | "TP"
    )
}

fn decl_lookup<'a>(
    map: &'a BTreeMap<String, db::DeclInfo>,
    path: &str,
) -> Option<&'a db::DeclInfo> {
    map.get(path).or_else(|| {
        map.iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(path))
            .map(|(_, info)| info)
    })
}

fn block_decl_map(source: &str) -> Option<BTreeMap<String, db::DeclInfo>> {
    let normalized = normalize(source.as_bytes());
    let mut kind = None;
    for token in &normalized.tokens {
        match &token.tok {
            Tok::Ident(v) if v == "FUNCTION_BLOCK" => {
                kind = Some("FB");
                break;
            }
            Tok::Ident(v) if v == "TYPE" => {
                kind = Some("UDT");
                break;
            }
            Tok::Ident(v) if v == "DATA_BLOCK" => {
                kind = Some("DB");
                break;
            }
            _ => {}
        }
    }
    match kind {
        Some("FB") => Some(db::fb_decl_map(&normalized.tokens)),
        Some("UDT") | Some("DB") => Some(db::decl_map(&normalized.tokens)),
        _ => None,
    }
}

fn type_source<'a>(sources: &'a BuildSources, ty: &str) -> Option<&'a str> {
    let trimmed = ty.trim().trim_matches('"');
    if trimmed.is_empty() {
        return None;
    }
    if let Some(source) = sources.get(trimmed) {
        return Some(source);
    }
    let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    if compact != trimmed {
        sources.get(&compact)
    } else {
        None
    }
}

fn decl_type_in_source(
    sources: &BuildSources,
    map: &BTreeMap<String, db::DeclInfo>,
    path: &str,
    visited: &mut BTreeSet<String>,
) -> Option<String> {
    let key = db::strip_indices(path);
    if let Some(info) = decl_lookup(map, &key) {
        return Some(info.type_name.clone());
    }
    let parts: Vec<&str> = key.split('.').collect();
    for split in (1..parts.len()).rev() {
        let prefix = parts[..split].join(".");
        let Some(info) = decl_lookup(map, &prefix) else {
            continue;
        };
        let ty = info.type_name.trim().trim_matches('"');
        if ty.is_empty() {
            continue;
        }
        let rest = parts[split..].join(".");
        let visit = ty.to_ascii_uppercase();
        if !visited.insert(visit.clone()) {
            continue;
        }
        let result = type_source(sources, ty).and_then(|source| {
            let inner = block_decl_map(source)?;
            decl_type_in_source(sources, &inner, &rest, visited)
        });
        visited.remove(&visit);
        if result.is_some() {
            return result;
        }
    }
    None
}

fn db_referenced_source<'a>(sources: &'a BuildSources, db_source: &str) -> Option<&'a str> {
    if let Some(source) = layout::instance_fb_source(sources, db_source) {
        return Some(source);
    }
    for line in db_source.lines() {
        let trimmed = line.trim().trim_start_matches('\u{feff}');
        if trimmed.eq_ignore_ascii_case("BEGIN") {
            break;
        }
        if let Some(name) = trimmed
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
        {
            let name = name.trim();
            if name.is_empty() {
                continue;
            }
            if let Some(source) = sources.get(name) {
                return Some(source);
            }
            let compact: String = name.chars().filter(|c| !c.is_whitespace()).collect();
            if compact != name
                && let Some(source) = sources.get(&compact)
            {
                return Some(source);
            }
        }
    }
    None
}

fn parent_decl_type(
    sources: &BuildSources,
    db_source: &str,
    own_map: &BTreeMap<String, db::DeclInfo>,
    parent: &str,
) -> Option<String> {
    let mut visited = BTreeSet::new();
    if let Some(ty) = decl_type_in_source(sources, own_map, parent, &mut visited) {
        return Some(ty);
    }
    let source = db_referenced_source(sources, db_source)?;
    let map = block_decl_map(source)?;
    let mut visited = BTreeSet::new();
    decl_type_in_source(sources, &map, parent, &mut visited)
}

pub(crate) fn is_timer_read_only_default(
    sources: &BuildSources,
    db_source: &str,
    own_map: &BTreeMap<String, db::DeclInfo>,
    key: &str,
    value: &[SpanTok],
) -> bool {
    let Some((parent, _)) = key.rsplit_once('.') else {
        return false;
    };
    let Some(parent_type) = parent_decl_type(sources, db_source, own_map, parent) else {
        return false;
    };
    if !is_timer_decl_type(&parent_type) {
        return false;
    }
    let leaf = key.rsplit('.').next().unwrap_or("").to_ascii_uppercase();
    let toks: Vec<&SpanTok> = value
        .iter()
        .filter(|t| !matches!(t.tok, Tok::Comment(_)))
        .collect();
    if toks.len() != 1 {
        return false;
    }
    match leaf.as_str() {
        "ST" | "ET" => matches!(toks[0].tok, Tok::Time { ref kind, ms: 0 } if kind == "TIME"),
        "RU" | "Q" => matches!(&toks[0].tok, Tok::Ident(v) if v == "FALSE"),
        _ => false,
    }
}
