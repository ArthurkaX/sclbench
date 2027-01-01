//! `sclbench tia-verify`: compares the texts of a TIA build with the
//! sources TIA Portal gives back after taking them. Texts only, not
//! behaviour and not compiled code.

mod block_names;
mod db;
pub(crate) mod layout;
mod lexer;
mod rules;
mod tags;
mod timer;

#[cfg(test)]
mod tests;

use crate::exit::Failure;
use crate::io::card::cycles::INTERFACE_DIR;
use block_names::{export_stem, read_block_names, restore_block_names};
use layout::{BuildSources, Resolved};
use lexer::{Normalized, SpanTok, Tok, normalize, round7, token_name};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use tags::TagTable;

pub struct Options {
    pub json: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Diff {
    pub build_line: usize,
    pub export_line: usize,
    pub reason: String,
}

#[derive(Clone, Debug)]
enum Status {
    Equal {
        automatic_tags: usize,
        named_tags: usize,
        moved_comments: usize,
    },
    Rounded {
        automatic_tags: usize,
        named_tags: usize,
        rounded_values: usize,
        moved_comments: usize,
    },
    Differs {
        automatic_tags: usize,
        named_tags: usize,
        rounded_values: usize,
        moved_comments: usize,
        diff: Diff,
    },
    Missing,
    Extra,
}

#[derive(Clone, Debug)]
struct BlockResult {
    block: String,
    file: String,
    status: Status,
}

struct Report {
    build: PathBuf,
    export: PathBuf,
    blocks: Vec<BlockResult>,
    automatic_tags: usize,
    named_tags: usize,
    moved_comments: usize,
}

struct TagUse {
    block: String,
    tag: String,
    addr: String,
    build_line: usize,
    export_line: usize,
}

struct CompareCtx<'a> {
    sources: &'a BuildSources,
    tag_table: &'a TagTable,
    block: &'a str,
    build_source: &'a str,
    tag_uses: &'a mut Vec<TagUse>,
    moved_comments: usize,
}

fn read_text(path: &Path) -> Result<String, Failure> {
    let bytes = std::fs::read(path)
        .map_err(|e| Failure::input(format!("cannot read {}: {e}", path.display())))?;
    match String::from_utf8(bytes) {
        Ok(s) => Ok(s),
        Err(err) => {
            let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(err.as_bytes());
            Ok(cow.into_owned())
        }
    }
}

struct OrderEntry {
    name: String,
    file: String,
}

fn read_order(build_dir: &Path) -> Result<Vec<OrderEntry>, Failure> {
    let path = build_dir.join("tia-order.txt");
    let text = read_text(&path)?;
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r').trim();
        if line.is_empty() {
            continue;
        }
        let (name, file) = match line.split_once('\t') {
            Some((n, f)) => (n.trim(), f.trim()),
            None => (line, line),
        };
        if name.is_empty() || file.is_empty() {
            continue;
        }
        // an FB's declarations alone, imported ahead of the FB itself
        if file.starts_with(&format!("{INTERFACE_DIR}/")) {
            continue;
        }
        out.push(OrderEntry {
            name: name.to_owned(),
            file: file.to_owned(),
        });
    }
    Ok(out)
}

fn collect_export_files(
    dir: &Path,
    out: &mut BTreeMap<String, Vec<PathBuf>>,
) -> Result<(), Failure> {
    let read = std::fs::read_dir(dir)
        .map_err(|e| Failure::input(format!("cannot read {}: {e}", dir.display())))?;
    let mut entries: Vec<_> = read
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| Failure::input(format!("cannot read {}: {e}", dir.display())))?;
    entries.sort_by_key(|e| e.path());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect_export_files(&path, out)?;
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !matches!(ext.as_str(), "scl" | "awl" | "db" | "udt") {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            out.entry(stem.to_ascii_uppercase()).or_default().push(path);
        }
    }
    Ok(())
}

fn version_ok(ext: &str, build: &Normalized, export: &Normalized) -> bool {
    let b = build.version.as_ref().map(|(v, _)| v.as_str());
    let e = export.version.as_ref().map(|(v, _)| v.as_str());
    match (b, e) {
        (Some(x), Some(y)) => x == y || (ext == "udt" && x == "0.0" && y == "0.1"),
        (None, Some("0.1")) => ext == "scl" || ext == "udt",
        (None, None) => true,
        _ => false,
    }
}

fn local_addr(addr: &str) -> Option<(char, u32, Option<u8>)> {
    if let Some(rest) = addr.strip_prefix("LB")
        && !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_digit())
    {
        return Some(('B', rest.parse().ok()?, None));
    }
    if let Some(rest) = addr.strip_prefix("LW")
        && !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_digit())
    {
        return Some(('W', rest.parse().ok()?, None));
    }
    if let Some(rest) = addr.strip_prefix("LD")
        && !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_digit())
    {
        return Some(('D', rest.parse().ok()?, None));
    }
    if let Some(rest) = addr.strip_prefix('L')
        && let Some((byte, bit)) = rest.split_once('.')
        && !byte.is_empty()
        && !bit.is_empty()
        && byte.bytes().all(|b| b.is_ascii_digit())
        && bit.bytes().all(|b| b.is_ascii_digit())
    {
        let bit: u8 = bit.parse().ok()?;
        if bit < 8 {
            return Some(('X', byte.parse().ok()?, Some(bit)));
        }
    }
    None
}

fn resolved_matches(width: char, byte: u32, bit: Option<u8>, res: &Resolved) -> bool {
    if res.container {
        return false;
    }
    match width {
        'B' => !res.is_bool && res.size == 1 && res.byte == byte as usize && bit.is_none(),
        'W' => !res.is_bool && res.size == 2 && res.byte == byte as usize && bit.is_none(),
        'D' => !res.is_bool && res.size == 4 && res.byte == byte as usize && bit.is_none(),
        'X' => res.is_bool && res.byte == byte as usize && bit.is_some_and(|b| b == res.bit),
        _ => false,
    }
}

fn prev_code_token(tokens: &[SpanTok], at: usize) -> Option<&Tok> {
    let mut j = at;
    while j > 0 {
        j -= 1;
        if !matches!(tokens[j].tok, Tok::Comment(_) | Tok::Pragma(_)) {
            return Some(&tokens[j].tok);
        }
    }
    None
}

fn is_safety_header_comment(text: &str) -> bool {
    let t = text.trim_end();
    t.starts_with("//CRC=") || t.starts_with("//Build ")
}

fn is_before_author_header(build: &[SpanTok], at: usize, export: &[SpanTok], eat: usize) -> bool {
    let mut j = at;
    while j < build.len() {
        match &build[j].tok {
            Tok::Comment(c) if is_safety_header_comment(c) => j += 1,
            Tok::Ident(v) if v == "AUTHOR" => break,
            _ => return false,
        }
    }
    j < build.len()
        && export
            .get(eat)
            .is_some_and(|t| matches!(&t.tok, Tok::Ident(v) if v == "AUTHOR"))
}

fn is_allowed_export_pragma(pragma: &str, export: &[SpanTok], at: usize) -> bool {
    if pragma == "s7_optimized_access=false"
        || pragma == "externalaccessible=false;externalvisible=false;externalwritable=false"
        || pragma == "time_type=time"
        || pragma == "ob_type=int"
        || pragma == "obnr_type=int"
    {
        return true;
    }
    let prev = prev_code_token(export, at);
    // Call-site type and member attributes emitted by TIA Portal on standard
    // instructions and HMI setpoint members; the instruction, its operands and
    // the declared type remain compared as tokens.
    if matches!(
        (pragma, prev),
        (
            "s7_setpoint=true" | "s7_setpoint=false",
            Some(Tok::Ident(_))
        )
    ) || matches!(
        (pragma, prev),
        ("blk_type=any" | "blk_type=variant", Some(Tok::Ident(v))) if v == "BLKMOV"
    ) || matches!(
        (pragma, prev),
        ("ptr_type=any" | "ptr_type=variant", Some(Tok::Ident(v))) if v == "FILL"
    ) || matches!(
        (pragma, prev),
        ("laddr_type=word;ptr_type=any", Some(Tok::Ident(v))) if v == "RD_REC" || v == "WR_REC"
    ) || matches!(
        (pragma, prev),
        ("date_type=date_and_time", Some(Tok::Ident(v)))
            if v == "RD_SYS_T" || v == "RD_LOC_T"
    ) || matches!(
        (pragma, prev),
        ("dest_type=real;src_type=lreal", Some(Tok::Ident(v))) if v == "CONVERT"
    ) || matches!(
        (pragma, prev),
        ("dest_type=dtl;src_type=date_and_time", Some(Tok::Ident(v))) if v == "T_CONV"
    ) || matches!(
        (pragma, prev),
        ("loctime_type=dtl", Some(Tok::Ident(v))) if v == "WR_LOC_T"
    ) || matches!(
        (pragma, prev),
        ("number_type=dint", Some(Tok::Ident(v))) if v == "POKE_BLK"
    ) {
        return true;
    }
    if let Some(rest) = pragma.strip_prefix("instructionname=")
        && let Some(colon) = rest.find(';')
        && &rest[colon..] == ";libversion=1.0"
    {
        let name = rest[..colon].to_ascii_uppercase();
        if matches!(
            name.as_str(),
            "TON" | "TOF" | "TP" | "CTU" | "RDREC" | "DTL" | "IEC_TIMER"
        ) {
            let mut j = at + 1;
            while j < export.len() && matches!(export[j].tok, Tok::Comment(_) | Tok::Pragma(_)) {
                j += 1;
            }
            return export
                .get(j)
                .is_some_and(|t| matches!(&t.tok, Tok::Punct(p) if p == ":"))
                && export
                    .get(j + 1)
                    .is_some_and(|t| matches!(&t.tok, Tok::Ident(v) if v == &name));
        }
    }
    false
}

// TIA V18 in r5t drops no header attribute that the build has; every
// attribute present only in the build therefore differs.
const BUILD_ATTRIBUTES_DROPPED_IN_R5T: &[&str] = &[];

fn in_call_of(tokens: &[SpanTok], at: usize, name: &str) -> bool {
    let mut depth = 0i32;
    let mut j = at;
    while j > 0 {
        j -= 1;
        match &tokens[j].tok {
            Tok::Punct(p) if p == ")" => depth += 1,
            Tok::Punct(p) if p == "(" => {
                if depth == 0 {
                    return matches!(prev_code_token(tokens, j), Some(Tok::Ident(v)) if v == name);
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    false
}

fn has_rdrec_pragma_before_type(export: &[SpanTok], at: usize) -> bool {
    if !matches!(prev_code_token(export, at), Some(Tok::Punct(p)) if p == ":") {
        return false;
    }
    let mut j = at;
    while j > 0 {
        j -= 1;
        match &export[j].tok {
            Tok::Pragma(p) => return p == "instructionname=rdrec;libversion=1.0",
            Tok::Punct(p) if p == ":" => continue,
            _ => return false,
        }
    }
    false
}

fn compare_tokens(
    build: &[SpanTok],
    export: &[SpanTok],
    ctx: &mut CompareCtx<'_>,
    purpose: &str,
) -> (Option<Diff>, usize, usize, usize) {
    let mut dropped = Vec::new();
    compare_tokens_opts(build, export, ctx, purpose, false, &mut dropped)
}

fn line_comment_body(c: &str) -> Option<&str> {
    c.strip_prefix("//").map(|rest| rest.trim())
}

fn is_empty_line_comment(tok: &Tok) -> bool {
    matches!(tok, Tok::Comment(c) if line_comment_body(c) == Some(""))
}

fn collapse_ws(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn block_title_text(tokens: &[SpanTok]) -> Option<String> {
    let title = tokens
        .iter()
        .position(|t| matches!(&t.tok, Tok::Ident(v) if v == "TITLE"))?;
    let eq = tokens.get(title + 1)?;
    if eq.tok != Tok::Punct("=".to_owned()) {
        return None;
    }
    let line = eq.line;
    let words: Vec<String> = tokens[title + 2..]
        .iter()
        .take_while(|t| t.line == line)
        .filter_map(|t| match &t.tok {
            Tok::Ident(v) => Some(v.clone()),
            Tok::Int(v) => Some(v.to_string()),
            Tok::Punct(p) => Some(p.clone()),
            _ => None,
        })
        .collect();
    let text = collapse_ws(&words.join(" "));
    (!text.is_empty()).then_some(text)
}

fn ob_system_input_len(build: &[SpanTok], bi: usize) -> Option<usize> {
    if !matches!(build.first().map(|t| &t.tok), Some(Tok::Ident(v)) if v == "ORGANIZATION_BLOCK") {
        return None;
    }
    if !matches!(build.get(bi).map(|t| &t.tok), Some(Tok::Ident(v)) if v == "VAR_INPUT") {
        return None;
    }
    let mut j = bi + 1;
    let mut code: Vec<String> = vec!["VAR_INPUT".to_owned()];
    while j < build.len() {
        match &build[j].tok {
            Tok::Comment(_) | Tok::Pragma(_) => {}
            Tok::Ident(v) => {
                let upper = v.to_ascii_uppercase();
                code.push(upper.clone());
                if upper == "END_VAR" {
                    let expected = [
                        "VAR_INPUT",
                        "INITIAL_CALL",
                        ":",
                        "BOOL",
                        ";",
                        "REMANENCE",
                        ":",
                        "BOOL",
                        ";",
                        "END_VAR",
                    ];
                    if code.len() == expected.len()
                        && code.iter().zip(expected.iter()).all(|(a, b)| a == b)
                    {
                        return Some(j + 1);
                    }
                    return None;
                }
            }
            Tok::Punct(p) => code.push(p.clone()),
            _ => return None,
        }
        j += 1;
    }
    None
}

fn compare_tokens_opts(
    build: &[SpanTok],
    export: &[SpanTok],
    ctx: &mut CompareCtx<'_>,
    purpose: &str,
    allow_dropped_decl_init: bool,
    dropped_inits: &mut Vec<usize>,
) -> (Option<Diff>, usize, usize, usize) {
    let mut diff: Option<Diff> = None;
    let mut rounded = 0usize;
    let mut tags = 0usize;
    let mut named_tags = 0usize;
    let mut moved_header_comments: Vec<String> = Vec::new();
    let record = |diff: &mut Option<Diff>, d: Diff| {
        if diff.is_none() {
            *diff = Some(d);
        }
    };
    let mut bi = 0usize;
    let mut ei = 0usize;
    let build_title = block_title_text(build);
    let export_title = block_title_text(export);
    let export_body_start = export
        .iter()
        .position(|t| {
            matches!(&t.tok, Tok::Ident(v) if matches!(v.as_str(), "STRUCT" | "VAR" | "VAR_INPUT" | "VAR_OUTPUT" | "VAR_IN_OUT" | "VAR_TEMP" | "BEGIN"))
        })
        .unwrap_or(export.len());
    while bi < build.len() || ei < export.len() {
        while bi < build.len() && is_empty_line_comment(&build[bi].tok) {
            bi += 1;
        }
        while ei < export.len() && is_empty_line_comment(&export[ei].tok) {
            ei += 1;
        }
        if bi < build.len()
            && let Some(skip) = ob_system_input_len(build, bi)
            && !matches!(export.get(ei).map(|t| &t.tok), Some(Tok::Ident(v)) if v == "VAR_INPUT")
        {
            bi = skip;
            continue;
        }
        if ei < export.len()
            && ei < export_body_start
            && let Tok::Comment(c) = &export[ei].tok
            && let Some(body) = line_comment_body(c)
            && !body.is_empty()
            && (export_title
                .as_deref()
                .is_some_and(|t| t.eq_ignore_ascii_case(body))
                || build_title
                    .as_deref()
                    .is_some_and(|t| t.eq_ignore_ascii_case(body)))
            && !matches!(build.get(bi).map(|t| &t.tok), Some(Tok::Comment(_)))
        {
            ei += 1;
            continue;
        }
        if bi >= build.len() {
            let e = &export[ei];
            if let Tok::Pragma(ep) = &e.tok
                && is_allowed_export_pragma(ep, export, ei)
            {
                ei += 1;
                continue;
            }
            record(
                &mut diff,
                Diff {
                    build_line: build.last().map(|t| t.line).unwrap_or(1),
                    export_line: e.line,
                    reason: format!("{purpose}: export has extra {}", token_name(&e.tok)),
                },
            );
            break;
        }
        if ei >= export.len() {
            let b = &build[bi];
            if let Tok::Pragma(bp) = &b.tok
                && BUILD_ATTRIBUTES_DROPPED_IN_R5T.contains(&bp.as_str())
            {
                bi += 1;
                continue;
            }
            record(
                &mut diff,
                Diff {
                    build_line: b.line,
                    export_line: export.last().map(|t| t.line).unwrap_or(1),
                    reason: format!("{purpose}: build has extra {}", token_name(&b.tok)),
                },
            );
            break;
        }
        let b = &build[bi];
        let e = &export[ei];
        match (&b.tok, &e.tok) {
            (Tok::Pragma(bp), Tok::Pragma(ep)) => {
                if bp == ep {
                    bi += 1;
                    ei += 1;
                    continue;
                }
                record(
                    &mut diff,
                    Diff {
                        build_line: b.line,
                        export_line: e.line,
                        reason: format!("{purpose}: attribute differs: build {bp} != export {ep}"),
                    },
                );
                break;
            }
            (Tok::Pragma(bp), _) => {
                if BUILD_ATTRIBUTES_DROPPED_IN_R5T.contains(&bp.as_str()) {
                    bi += 1;
                    continue;
                }
                record(
                    &mut diff,
                    Diff {
                        build_line: b.line,
                        export_line: e.line,
                        reason: format!(
                            "{purpose}: attribute {bp} is in the build but not in the export"
                        ),
                    },
                );
                break;
            }
            (_, Tok::Pragma(ep)) => {
                if is_allowed_export_pragma(ep, export, ei) {
                    ei += 1;
                    continue;
                }
                record(
                    &mut diff,
                    Diff {
                        build_line: b.line,
                        export_line: e.line,
                        reason: format!(
                            "{purpose}: attribute {ep} is in the export but not in the build"
                        ),
                    },
                );
                break;
            }
            _ => {}
        }
        if b.tok == e.tok {
            bi += 1;
            ei += 1;
            continue;
        }
        if rules::empty_export_network(build, bi, export, ei) {
            ei += 1;
            continue;
        }
        match (&b.tok, &e.tok) {
            (Tok::Comment(bc), Tok::Comment(ec))
                if line_comment_body(bc).is_some()
                    && line_comment_body(bc) == line_comment_body(ec) =>
            {
                bi += 1;
                ei += 1;
                continue;
            }
            (Tok::Comment(c), _)
                if (is_safety_header_comment(c)
                    && is_before_author_header(build, bi, export, ei))
                    || rules::build_header_comment_moves(build, bi, export, ei) =>
            {
                moved_header_comments.push(c.trim_end().to_owned());
                bi += 1;
                continue;
            }
            (_, Tok::Comment(_))
                if !moved_header_comments.is_empty()
                    && rules::export_is_moved_comment(export, ei, &moved_header_comments[0]) =>
            {
                moved_header_comments.remove(0);
                ctx.moved_comments += 1;
                ei += 1;
                continue;
            }
            (Tok::Punct(bp), Tok::Punct(ep))
                if allow_dropped_decl_init && bp == ":=" && ep == ";" =>
            {
                // TIA Portal strips `:= <initial>` from global DB STRUCT declarations while
                // keeping start values in `BEGIN`; record `bi` so `compare_db` proves every
                // dropped initializer is either the type's default or preserved in `BEGIN`.
                let mut end = bi + 1;
                while end < build.len() && !matches!(&build[end].tok, Tok::Punct(p) if p == ";") {
                    end += 1;
                }
                if end < build.len() {
                    dropped_inits.push(bi);
                    bi = end + 1;
                    ei += 1;
                    continue;
                }
            }
            (Tok::Ident(bv), Tok::Ident(ev))
                if bv == "SFB52" && ev == "RDREC" && has_rdrec_pragma_before_type(export, ei) =>
            {
                bi += 1;
                ei += 1;
                continue;
            }
            (Tok::Ident(bv), Tok::Ident(ev))
                if bv == "CDT"
                    && ev == "OUT"
                    && in_call_of(build, bi, "READ_CLK")
                    && in_call_of(export, ei, "RD_SYS_T") =>
            {
                bi += 1;
                ei += 1;
                continue;
            }
            (Tok::Punct(bp), Tok::Punct(ep)) if bp == "," && ep == "]" => {
                // Handled by the array initializer branch below when `[` opens the list.
            }
            (_, Tok::Punct(ep))
                if ep == "["
                    && matches!(prev_code_token(export, ei), Some(Tok::Punct(p)) if p == ":=") =>
            {
                // TIA wraps array declaration initializers in `[ ... ]`.
                let mut depth = 1usize;
                let mut close = ei + 1;
                while close < export.len() && depth > 0 {
                    match &export[close].tok {
                        Tok::Punct(p) if p == "[" => depth += 1,
                        Tok::Punct(p) if p == "]" => depth -= 1,
                        _ => {}
                    }
                    if depth == 0 {
                        break;
                    }
                    close += 1;
                }
                if depth == 0
                    && export
                        .get(close + 1)
                        .is_some_and(|t| matches!(&t.tok, Tok::Punct(p) if p == ";"))
                {
                    let inner = &export[ei + 1..close];
                    let len = inner.len();
                    if bi + len < build.len()
                        && matches!(&build[bi + len].tok, Tok::Punct(p) if p == ";")
                        && build[bi..bi + len]
                            .iter()
                            .zip(inner.iter())
                            .all(|(x, y)| x.tok == y.tok)
                    {
                        bi += len;
                        ei = close + 1;
                        continue;
                    }
                }
            }
            (Tok::Ident(bv), Tok::Ident(ev))
                if bv == "READ_CLK"
                    && ev == "RD_SYS_T"
                    && matches!(prev_code_token(build, bi), Some(Tok::Ident(p)) if p == "CALL")
                    && matches!(prev_code_token(export, ei), Some(Tok::Ident(p)) if p == "CALL") =>
            {
                bi += 1;
                ei += 1;
                continue;
            }
            (Tok::Real(a), Tok::Real(c)) if round7(*a) == round7(*c) => {
                rounded += 1;
            }
            (
                Tok::DirectDb {
                    db,
                    width,
                    byte,
                    bit,
                },
                Tok::Path(path),
            ) => {
                let matched = match path.split_once('.') {
                    Some((pdb, member)) if pdb.eq_ignore_ascii_case(db) => {
                        layout::resolve_db_member(ctx.sources, db, member).map(|res| (member, res))
                    }
                    _ => Err(format!(
                        "exported path {} is not a member of {db}",
                        token_name(&e.tok)
                    )),
                };
                match matched {
                    Ok((_member, res)) if resolved_matches(*width, *byte, *bit, &res) => {}
                    Ok((member, res)) => record(
                        &mut diff,
                        Diff {
                            build_line: b.line,
                            export_line: e.line,
                            reason: format!(
                                "{purpose}: direct address {db}.DB{width} {byte} does not name exported member {member} (member at byte {}, size {}, bit {})",
                                res.byte, res.size, res.bit
                            ),
                        },
                    ),
                    Err(why) => record(
                        &mut diff,
                        Diff {
                            build_line: b.line,
                            export_line: e.line,
                            reason: format!(
                                "{purpose}: {} does not resolve to {}: {why}",
                                token_name(&b.tok),
                                token_name(&e.tok)
                            ),
                        },
                    ),
                }
            }
            (Tok::Addr(addr), Tok::Path(path)) | (Tok::Addr(addr), Tok::Ident(path))
                if local_addr(addr).is_some() =>
            {
                let (width, byte, bit) = local_addr(addr).expect("checked");
                match layout::resolve_temp_member(ctx.sources, ctx.build_source, path) {
                    Ok(res) if resolved_matches(width, byte, bit, &res) => {}
                    Ok(res) => record(
                        &mut diff,
                        Diff {
                            build_line: b.line,
                            export_line: e.line,
                            reason: format!(
                                "{purpose}: local address {addr} is not exported temporary {path} (temporary at byte {}, size {}, bit {})",
                                res.byte, res.size, res.bit
                            ),
                        },
                    ),
                    Err(why) => record(
                        &mut diff,
                        Diff {
                            build_line: b.line,
                            export_line: e.line,
                            reason: format!("{purpose}: local address {addr} vs {path}: {why}"),
                        },
                    ),
                }
            }
            (Tok::Addr(addr), Tok::Ident(name))
                if !e.from_hash
                    && !matches!(prev_code_token(export, ei), Some(Tok::Punct(p)) if p == ".")
                    && ctx.tag_table.lookup_name(name).is_some() =>
            {
                let listed_addr = ctx.tag_table.lookup_name(name).expect("checked");
                let addr_periph = addr.ends_with(":P");
                let base_addr = addr.strip_suffix(":P").unwrap_or(addr);
                let has_p_suffix = export
                    .get(ei + 1)
                    .is_some_and(|t| t.tok == Tok::Punct(":".to_owned()))
                    && export
                        .get(ei + 2)
                        .is_some_and(|t| matches!(&t.tok, Tok::Ident(v) if v == "P"));
                if addr_periph != has_p_suffix {
                    record(
                        &mut diff,
                        Diff {
                            build_line: b.line,
                            export_line: e.line,
                            reason: format!(
                                "{purpose}: named tag {name} peripheral suffix does not match address {addr}"
                            ),
                        },
                    );
                } else if base_addr != listed_addr {
                    record(
                        &mut diff,
                        Diff {
                            build_line: b.line,
                            export_line: e.line,
                            reason: format!(
                                "{purpose}: named tag {name} is mapped to {listed_addr} in tia-tags.txt, not {base_addr}"
                            ),
                        },
                    );
                } else {
                    named_tags += 1;
                    if has_p_suffix {
                        bi += 1;
                        ei += 3;
                        continue;
                    }
                }
            }
            (Tok::Addr(addr), Tok::Tag { name, periph }) => {
                let addr_periph = addr.ends_with(":P");
                if addr_periph != *periph {
                    record(
                        &mut diff,
                        Diff {
                            build_line: b.line,
                            export_line: e.line,
                            reason: format!(
                                "{purpose}: automatic tag {name} peripheral suffix does not match address {addr}"
                            ),
                        },
                    );
                } else if let Some(listed_name) = ctx.tag_table.lookup_addr(addr) {
                    record(
                        &mut diff,
                        Diff {
                            build_line: b.line,
                            export_line: e.line,
                            reason: format!(
                                "{purpose}: automatic tag {name} used for address {addr}, which has named tag '{listed_name}' in tia-tags.txt"
                            ),
                        },
                    );
                } else {
                    tags += 1;
                    ctx.tag_uses.push(TagUse {
                        block: ctx.block.to_owned(),
                        tag: name.clone(),
                        addr: addr.clone(),
                        build_line: b.line,
                        export_line: e.line,
                    });
                }
            }
            (Tok::Real(a), Tok::Real(c)) => record(
                &mut diff,
                Diff {
                    build_line: b.line,
                    export_line: e.line,
                    reason: format!(
                        "{purpose}: REAL {a} and {c} are not equal in 7 significant digits"
                    ),
                },
            ),
            _ => record(
                &mut diff,
                Diff {
                    build_line: b.line,
                    export_line: e.line,
                    reason: format!(
                        "{purpose}: build {} != export {}",
                        token_name(&b.tok),
                        token_name(&e.tok)
                    ),
                },
            ),
        }
        if diff.is_some() {
            break;
        }
        bi += 1;
        ei += 1;
    }
    if diff.is_none() && !moved_header_comments.is_empty() {
        record(
            &mut diff,
            Diff {
                build_line: build.first().map(|t| t.line).unwrap_or(1),
                export_line: export.first().map(|t| t.line).unwrap_or(1),
                reason: format!(
                    "{purpose}: header comment {} moved out of build was not found in export",
                    moved_header_comments[0]
                ),
            },
        );
    }
    (diff, rounded, tags, named_tags)
}

fn compare_values(path: &str, build: &[SpanTok], export: &[SpanTok]) -> (Option<Diff>, usize) {
    let mut rounded = 0usize;
    let min_len = build.len().min(export.len());
    for i in 0..min_len {
        let b = &build[i];
        let e = &export[i];
        if b.tok == e.tok {
            continue;
        }
        if let (Tok::Real(a), Tok::Real(c)) = (&b.tok, &e.tok) {
            if round7(*a) == round7(*c) {
                rounded += 1;
                continue;
            }
            return (
                Some(Diff {
                    build_line: b.line,
                    export_line: e.line,
                    reason: format!(
                        "DB value {path}: REAL {a} and {c} are not equal in 7 significant digits"
                    ),
                }),
                rounded,
            );
        }
        return (
            Some(Diff {
                build_line: b.line,
                export_line: e.line,
                reason: format!(
                    "DB value {path}: build {} != export {}",
                    token_name(&b.tok),
                    token_name(&e.tok)
                ),
            }),
            rounded,
        );
    }
    if build.len() != export.len() {
        if build.len() > export.len() {
            let extra = &build[min_len];
            return (
                Some(Diff {
                    build_line: extra.line,
                    export_line: export.last().map(|t| t.line).unwrap_or(1),
                    reason: format!(
                        "DB value {path}: build has extra {}",
                        token_name(&extra.tok)
                    ),
                }),
                rounded,
            );
        }
        let extra = &export[min_len];
        return (
            Some(Diff {
                build_line: build.last().map(|t| t.line).unwrap_or(1),
                export_line: extra.line,
                reason: format!(
                    "DB value {path}: export has extra {}",
                    token_name(&extra.tok)
                ),
            }),
            rounded,
        );
    }
    (None, rounded)
}

fn compare_comments(build: &[db::BodyComment], export: &[db::BodyComment]) -> Option<Diff> {
    let min_len = build.len().min(export.len());
    for i in 0..min_len {
        let b = &build[i];
        let e = &export[i];
        if b.text != e.text {
            return Some(Diff {
                build_line: b.line,
                export_line: e.line,
                reason: format!("DB BEGIN comment: build {} != export {}", b.text, e.text),
            });
        }
        if b.after != e.after {
            return Some(Diff {
                build_line: b.line,
                export_line: e.line,
                reason: format!(
                    "DB BEGIN comment {} moved relative to assignments: build after {:?}, export after {:?}",
                    b.text, b.after, e.after
                ),
            });
        }
    }
    if build.len() != export.len() {
        if build.len() > export.len() {
            let extra = &build[min_len];
            return Some(Diff {
                build_line: extra.line,
                export_line: export.last().map(|c| c.line).unwrap_or(1),
                reason: format!(
                    "DB BEGIN comment {} is in the build but not in the export",
                    extra.text
                ),
            });
        }
        let extra = &export[min_len];
        return Some(Diff {
            build_line: build.last().map(|c| c.line).unwrap_or(1),
            export_line: extra.line,
            reason: format!(
                "DB BEGIN comment {} is in the export but not in the build",
                extra.text
            ),
        });
    }
    None
}

enum BlockOutcome {
    Equal {
        automatic_tags: usize,
        named_tags: usize,
        moved_comments: usize,
    },
    Rounded {
        automatic_tags: usize,
        named_tags: usize,
        rounded_values: usize,
        moved_comments: usize,
    },
    Differs {
        automatic_tags: usize,
        named_tags: usize,
        rounded_values: usize,
        moved_comments: usize,
        diff: Diff,
    },
}

fn compare_db(
    build: &[SpanTok],
    export: &[SpanTok],
    ctx: &mut CompareCtx<'_>,
    version_diff: Option<Diff>,
) -> BlockOutcome {
    let build_begin = build
        .iter()
        .position(|t| matches!(&t.tok, Tok::Ident(v) if v == "BEGIN"));
    let export_begin = export
        .iter()
        .position(|t| matches!(&t.tok, Tok::Ident(v) if v == "BEGIN"));
    let build_decl = build_begin.map_or(build, |i| &build[..i]);
    let export_decl = export_begin.map_or(export, |i| &export[..i]);
    let mut diff = version_diff;
    let mut dropped_inits = Vec::new();
    let (decl_diff, mut rounded, tags, named_tags) = compare_tokens_opts(
        build_decl,
        export_decl,
        ctx,
        "DB declaration",
        true,
        &mut dropped_inits,
    );
    if diff.is_none() {
        diff = decl_diff;
    }
    let build_body = build_begin.map_or(&[][..], |i| &build[i + 1..]);
    let export_body = export_begin.map_or(&[][..], |i| &export[i + 1..]);
    let build_assigns = db::assignments(build_body);
    let export_assigns = db::assignments(export_body);
    let decl_map = db::decl_map(build_decl);
    let fb_decl_map = if decl_map.is_empty() {
        layout::instance_fb_source(ctx.sources, ctx.build_source).map(|fb_src| {
            let fb_norm = normalize(fb_src.as_bytes());
            db::fb_decl_map(&fb_norm.tokens)
        })
    } else {
        None
    };
    let export_missing_line = export_begin
        .and_then(|i| export.get(i))
        .map(|t| t.line)
        .unwrap_or(1);
    let mut covered_by_decl: BTreeSet<String> = BTreeSet::new();
    if diff.is_none() && !dropped_inits.is_empty() {
        let inits = db::decl_inits(build_decl);
        let fmt_val = |toks: &[SpanTok]| {
            toks.iter()
                .map(|t| token_name(&t.tok))
                .collect::<Vec<_>>()
                .join(" ")
        };
        for assign_idx in dropped_inits {
            let Some(info) = inits.get(&assign_idx) else {
                diff = Some(Diff {
                    build_line: build_decl.get(assign_idx).map(|t| t.line).unwrap_or(1),
                    export_line: export_missing_line,
                    reason:
                        "DB declaration initializer dropped in export could not be mapped to a member"
                            .to_owned(),
                });
                break;
            };
            if db::is_default_init(info.kind, &info.init) {
                continue;
            }
            if let Some(bounds) = &info.array_bounds {
                let Some(elements) = db::array_init_elements(&info.path, bounds, &info.init) else {
                    diff = Some(Diff {
                        build_line: info.line,
                        export_line: export_missing_line,
                        reason: format!(
                            "DB declaration initializer {} = {} is dropped in the export and array bounds cannot be checked",
                            info.path,
                            fmt_val(&info.init)
                        ),
                    });
                    break;
                };
                for (elem_path, elem_val) in elements {
                    match export_assigns.map.get(&elem_path) {
                        Some(e_assign) => {
                            if !build_assigns.map.contains_key(&elem_path) {
                                let (vd, vr) =
                                    compare_values(&elem_path, &elem_val, &e_assign.value);
                                rounded += vr;
                                if vd.is_some() {
                                    diff = vd;
                                    break;
                                }
                                covered_by_decl.insert(elem_path);
                            }
                        }
                        None => {
                            diff = Some(Diff {
                                build_line: info.line,
                                export_line: export_missing_line,
                                reason: format!(
                                    "DB declaration initializer {elem_path} = {} is dropped in the export and not assigned in BEGIN",
                                    fmt_val(&elem_val)
                                ),
                            });
                            break;
                        }
                    }
                }
                if diff.is_some() {
                    break;
                }
            } else {
                match export_assigns.map.get(&info.path) {
                    Some(e_assign) => {
                        if !build_assigns.map.contains_key(&info.path) {
                            let (vd, vr) = compare_values(&info.path, &info.init, &e_assign.value);
                            rounded += vr;
                            if vd.is_some() {
                                diff = vd;
                                break;
                            }
                            covered_by_decl.insert(info.path.clone());
                        }
                    }
                    None => {
                        diff = Some(Diff {
                            build_line: info.line,
                            export_line: export_missing_line,
                            reason: format!(
                                "DB declaration initializer {} = {} is dropped in the export and not assigned in BEGIN",
                                info.path,
                                fmt_val(&info.init)
                            ),
                        });
                        break;
                    }
                }
            }
        }
    }
    let build_missing_line = build_begin
        .and_then(|i| build.get(i))
        .map(|t| t.line)
        .unwrap_or(1);
    if diff.is_none() {
        if let Some((path, line)) = &build_assigns.duplicate {
            diff = Some(Diff {
                build_line: *line,
                export_line: export_assigns
                    .map
                    .get(path)
                    .map(|a| a.line)
                    .unwrap_or(export_missing_line),
                reason: format!("DB BEGIN has a duplicate assignment of {path} in the build"),
            });
        } else if let Some((path, line)) = &export_assigns.duplicate {
            diff = Some(Diff {
                build_line: build_assigns
                    .map
                    .get(path)
                    .map(|a| a.line)
                    .unwrap_or(build_missing_line),
                export_line: *line,
                reason: format!("DB BEGIN has a duplicate assignment of {path} in the export"),
            });
        }
    }
    let keys: BTreeSet<&String> = build_assigns
        .map
        .keys()
        .chain(export_assigns.map.keys())
        .collect();
    for key in keys {
        match (build_assigns.map.get(key), export_assigns.map.get(key)) {
            (Some(b), Some(e)) => {
                let (value_diff, value_rounded) = compare_values(key, &b.value, &e.value);
                rounded += value_rounded;
                if diff.is_none() {
                    diff = value_diff;
                }
            }
            (Some(b), None) => {
                let char_default = fb_decl_map.as_ref().is_some_and(|m| {
                    let k = db::strip_indices(key);
                    m.get(&k)
                        .is_some_and(|i| i.kind == db::DefaultKind::Char && !i.has_init)
                        && db::is_default_omission(m, key, &b.value)
                });
                if !db::is_default_omission(&decl_map, key, &b.value)
                    && !char_default
                    && diff.is_none()
                {
                    let value = b
                        .value
                        .iter()
                        .map(|t| token_name(&t.tok))
                        .collect::<Vec<_>>()
                        .join(" ");
                    diff = Some(Diff {
                        build_line: b.line,
                        export_line: export_missing_line,
                        reason: format!(
                            "DB start value {key} = {value} is not the type's default (or the declaration has an initial value) and is left out in the export"
                        ),
                    });
                }
            }
            (None, Some(e)) => {
                if !covered_by_decl.contains(key)
                    && !timer::is_timer_read_only_default(
                        ctx.sources,
                        ctx.build_source,
                        &decl_map,
                        key,
                        &e.value,
                    )
                    && diff.is_none()
                {
                    let value = e
                        .value
                        .iter()
                        .map(|t| token_name(&t.tok))
                        .collect::<Vec<_>>()
                        .join(" ");
                    diff = Some(Diff {
                        build_line: build_missing_line,
                        export_line: e.line,
                        reason: format!("DB start value {key} = {value} is added in the export"),
                    });
                }
            }
            (None, None) => {}
        }
    }
    if diff.is_none() {
        diff = compare_comments(&build_assigns.comments, &export_assigns.comments);
    }
    let moved_comments = ctx.moved_comments;
    match diff {
        Some(diff) => BlockOutcome::Differs {
            automatic_tags: tags,
            named_tags,
            rounded_values: rounded,
            moved_comments,
            diff,
        },
        None if rounded > 0 => BlockOutcome::Rounded {
            automatic_tags: tags,
            named_tags,
            rounded_values: rounded,
            moved_comments,
        },
        None => BlockOutcome::Equal {
            automatic_tags: tags,
            named_tags,
            moved_comments,
        },
    }
}

fn compare_block(
    block: &str,
    build_source: &str,
    export_source: &str,
    ext: &str,
    sources: &BuildSources,
    tag_table: &TagTable,
    tag_uses: &mut Vec<TagUse>,
) -> BlockOutcome {
    let build = normalize(build_source.as_bytes());
    let export = normalize(export_source.as_bytes());
    let version_diff = if version_ok(ext, &build, &export) {
        None
    } else {
        let bv = build
            .version
            .as_ref()
            .map(|(v, _)| v.as_str())
            .unwrap_or("(none)");
        let ev = export
            .version
            .as_ref()
            .map(|(v, _)| v.as_str())
            .unwrap_or("(none)");
        Some(Diff {
            build_line: build.version.as_ref().map(|(_, l)| *l).unwrap_or(1),
            export_line: export.version.as_ref().map(|(_, l)| *l).unwrap_or(1),
            reason: format!("header VERSION: build {bv} != export {ev}"),
        })
    };
    let mut ctx = CompareCtx {
        sources,
        tag_table,
        block,
        build_source,
        tag_uses,
        moved_comments: 0,
    };
    if ext == "db" {
        return compare_db(&build.tokens, &export.tokens, &mut ctx, version_diff);
    }
    let (tok_diff, rounded, tags, named_tags) =
        compare_tokens(&build.tokens, &export.tokens, &mut ctx, "text");
    let diff = version_diff.or(tok_diff);
    let moved_comments = ctx.moved_comments;
    match diff {
        Some(diff) => BlockOutcome::Differs {
            automatic_tags: tags,
            named_tags,
            rounded_values: rounded,
            moved_comments,
            diff,
        },
        None if rounded > 0 => BlockOutcome::Rounded {
            automatic_tags: tags,
            named_tags,
            rounded_values: rounded,
            moved_comments,
        },
        None => BlockOutcome::Equal {
            automatic_tags: tags,
            named_tags,
            moved_comments,
        },
    }
}

fn validate_tag_bijection(results: &mut [BlockResult], tag_uses: &[TagUse]) {
    let mut tag_to_addrs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut addr_to_tags: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for use_ in tag_uses {
        tag_to_addrs
            .entry(use_.tag.clone())
            .or_default()
            .insert(use_.addr.clone());
        addr_to_tags
            .entry(use_.addr.clone())
            .or_default()
            .insert(use_.tag.clone());
    }
    let bad_tags: BTreeSet<String> = tag_to_addrs
        .iter()
        .filter(|(_, addrs)| addrs.len() > 1)
        .map(|(tag, _)| tag.clone())
        .collect();
    let bad_addrs: BTreeSet<String> = addr_to_tags
        .iter()
        .filter(|(_, tags)| tags.len() > 1)
        .map(|(addr, _)| addr.clone())
        .collect();
    if bad_tags.is_empty() && bad_addrs.is_empty() {
        return;
    }
    let mut by_block: BTreeMap<String, Vec<&TagUse>> = BTreeMap::new();
    for use_ in tag_uses {
        if bad_tags.contains(&use_.tag) || bad_addrs.contains(&use_.addr) {
            by_block.entry(use_.block.clone()).or_default().push(use_);
        }
    }
    for result in results.iter_mut() {
        if matches!(result.status, Status::Differs { .. }) {
            continue;
        }
        let Some(uses) = by_block.get(&result.block) else {
            continue;
        };
        let first = uses[0];
        let reason = if bad_tags.contains(&first.tag) {
            let addrs = tag_to_addrs
                .get(&first.tag)
                .map(|s| s.iter().cloned().collect::<Vec<_>>().join(", "))
                .unwrap_or_default();
            format!(
                "automatic tag {} names more than one address ({addrs}); the tags are not a bijection across the program",
                first.tag
            )
        } else {
            let tags = addr_to_tags
                .get(&first.addr)
                .map(|s| s.iter().cloned().collect::<Vec<_>>().join(", "))
                .unwrap_or_default();
            format!(
                "address {} has more than one automatic tag ({tags}); the tags are not a bijection across the program",
                first.addr
            )
        };
        result.status = Status::Differs {
            automatic_tags: uses.len(),
            named_tags: 0,
            rounded_values: 0,
            moved_comments: 0,
            diff: Diff {
                build_line: first.build_line,
                export_line: first.export_line,
                reason,
            },
        };
    }
}

fn compare_dirs(build_dir: &Path, export_dir: &Path) -> Result<Report, Failure> {
    let order = read_order(build_dir)?;
    let block_names = read_block_names(build_dir)?;
    let renamed_to_block: BTreeMap<String, String> = block_names
        .iter()
        .map(|(block, name)| (name.to_ascii_uppercase(), block.clone()))
        .collect();
    let tag_table = TagTable::load(build_dir)?;
    let mut sources = BuildSources::new();
    let mut build_texts: BTreeMap<String, String> = BTreeMap::new();
    for entry in &order {
        let path = build_dir.join(&entry.file);
        let text = read_text(&path)?;
        sources.insert(&entry.name, text.clone());
        build_texts.insert(entry.name.to_ascii_uppercase(), text);
    }
    let mut export_files: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    collect_export_files(export_dir, &mut export_files)?;
    let mut normalized_export: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for key in export_files.keys() {
        normalized_export
            .entry(key.replace('.', "_"))
            .or_default()
            .push(key.clone());
    }
    let mut used_export: BTreeSet<String> = BTreeSet::new();
    let mut build_names: BTreeSet<String> =
        order.iter().map(|e| e.name.to_ascii_uppercase()).collect();
    for block in order.iter().map(|e| e.name.to_ascii_uppercase()) {
        if let Some(name) = block_names.get(&block) {
            build_names.insert(name.to_ascii_uppercase());
            build_names.insert(export_stem(name).to_ascii_uppercase());
            build_names.insert(name.replace('.', "_").to_ascii_uppercase());
        }
    }
    let mut tag_uses = Vec::new();
    let mut results = Vec::new();
    for entry in &order {
        let key = entry.name.to_ascii_uppercase();
        let build_text = build_texts.get(&key).map(String::as_str).unwrap_or("");
        let ext = Path::new(&entry.file)
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let mut candidates = vec![key.clone()];
        if let Some(name) = block_names.get(&key) {
            let name_key = name.to_ascii_uppercase();
            candidates.push(export_stem(name).to_ascii_uppercase());
            candidates.push(name_key.replace('.', "_"));
            candidates.push(name_key);
        }
        let mut export_key = None;
        for candidate in &candidates {
            if export_files.contains_key(candidate) {
                export_key = Some(candidate.clone());
                break;
            }
        }
        if export_key.is_none() {
            for candidate in &candidates {
                if let Some(keys) = normalized_export
                    .get(&candidate.replace('.', "_"))
                    .filter(|keys| keys.len() == 1)
                {
                    export_key = Some(keys[0].clone());
                    break;
                }
            }
        }
        let Some(export_key) = export_key else {
            results.push(BlockResult {
                block: entry.name.clone(),
                file: entry.file.clone(),
                status: Status::Missing,
            });
            continue;
        };
        used_export.insert(export_key.clone());
        let export_paths = &export_files[&export_key];
        if export_paths.len() > 1 {
            let names = export_paths
                .iter()
                .map(|p| {
                    p.strip_prefix(export_dir)
                        .unwrap_or(p)
                        .display()
                        .to_string()
                })
                .collect::<Vec<_>>()
                .join(", ");
            results.push(BlockResult {
                block: entry.name.clone(),
                file: entry.file.clone(),
                status: Status::Differs {
                    automatic_tags: 0,
                    named_tags: 0,
                    rounded_values: 0,
                    moved_comments: 0,
                    diff: Diff {
                        build_line: 1,
                        export_line: 1,
                        reason: format!(
                            "export has {} files with block name {}: {names}",
                            export_paths.len(),
                            entry.name
                        ),
                    },
                },
            });
            continue;
        }
        let export_path = &export_paths[0];
        let export_text = read_text(export_path)?;
        let export_text = restore_block_names(&export_text, &renamed_to_block);
        let outcome = compare_block(
            &entry.name,
            build_text,
            &export_text,
            &ext,
            &sources,
            &tag_table,
            &mut tag_uses,
        );
        let status = match outcome {
            BlockOutcome::Equal {
                automatic_tags,
                named_tags,
                moved_comments,
            } => Status::Equal {
                automatic_tags,
                named_tags,
                moved_comments,
            },
            BlockOutcome::Rounded {
                automatic_tags,
                named_tags,
                rounded_values,
                moved_comments,
            } => Status::Rounded {
                automatic_tags,
                named_tags,
                rounded_values,
                moved_comments,
            },
            BlockOutcome::Differs {
                automatic_tags,
                named_tags,
                rounded_values,
                moved_comments,
                diff,
            } => Status::Differs {
                automatic_tags,
                named_tags,
                rounded_values,
                moved_comments,
                diff,
            },
        };
        results.push(BlockResult {
            block: entry.name.clone(),
            file: entry.file.clone(),
            status,
        });
    }
    validate_tag_bijection(&mut results, &tag_uses);
    for (name, paths) in &export_files {
        if build_names.contains(name)
            || used_export.contains(name)
            || build_names.contains(&name.replace('.', "_"))
        {
            continue;
        }
        for path in paths {
            let file = path
                .file_name()
                .and_then(|f| f.to_str())
                .unwrap_or(name)
                .to_owned();
            results.push(BlockResult {
                block: name.clone(),
                file,
                status: Status::Extra,
            });
        }
    }
    let automatic_tags = results
        .iter()
        .map(|r| match &r.status {
            Status::Equal { automatic_tags, .. }
            | Status::Rounded { automatic_tags, .. }
            | Status::Differs { automatic_tags, .. } => *automatic_tags,
            Status::Missing | Status::Extra => 0,
        })
        .sum();
    let named_tags = results
        .iter()
        .map(|r| match &r.status {
            Status::Equal { named_tags, .. }
            | Status::Rounded { named_tags, .. }
            | Status::Differs { named_tags, .. } => *named_tags,
            Status::Missing | Status::Extra => 0,
        })
        .sum();
    let moved_comments = results
        .iter()
        .map(|r| match &r.status {
            Status::Equal { moved_comments, .. }
            | Status::Rounded { moved_comments, .. }
            | Status::Differs { moved_comments, .. } => *moved_comments,
            Status::Missing | Status::Extra => 0,
        })
        .sum();
    Ok(Report {
        build: build_dir.to_path_buf(),
        export: export_dir.to_path_buf(),
        blocks: results,
        automatic_tags,
        named_tags,
        moved_comments,
    })
}

impl Report {
    fn counts(&self) -> (usize, usize, usize, usize, usize) {
        let (mut equal, mut rounded, mut differs, mut missing, mut extra) = (0, 0, 0, 0, 0);
        for b in &self.blocks {
            match b.status {
                Status::Equal { .. } => equal += 1,
                Status::Rounded { .. } => rounded += 1,
                Status::Differs { .. } => differs += 1,
                Status::Missing => missing += 1,
                Status::Extra => extra += 1,
            }
        }
        (equal, rounded, differs, missing, extra)
    }

    fn failed(&self) -> bool {
        let (_, _, differs, missing, extra) = self.counts();
        differs + missing + extra > 0
    }

    fn render_text(&self) -> String {
        let mut lines = vec!["Text comparison only: not behaviour or compiled code.".to_owned()];
        for block in &self.blocks {
            match &block.status {
                Status::Equal {
                    automatic_tags,
                    named_tags,
                    moved_comments,
                } => {
                    let mut notes = Vec::new();
                    if *named_tags > 0 {
                        notes.push(format!("{} named tags", named_tags));
                    }
                    if *automatic_tags > 0 {
                        notes.push(format!("{} automatic tags", automatic_tags));
                    }
                    if *moved_comments > 0 {
                        notes.push(format!(
                            "{} moved header comment{}",
                            moved_comments,
                            if *moved_comments == 1 { "" } else { "s" }
                        ));
                    }
                    if notes.is_empty() {
                        lines.push(format!("equal    {}", block.block));
                    } else {
                        lines.push(format!("equal    {}  ({})", block.block, notes.join(", ")));
                    }
                }
                Status::Rounded {
                    automatic_tags,
                    named_tags,
                    rounded_values,
                    moved_comments,
                } => {
                    let mut notes = vec![format!(
                        "{} REAL value{} rounded to 7 significant digits",
                        rounded_values,
                        if *rounded_values == 1 { "" } else { "s" }
                    )];
                    if *named_tags > 0 {
                        notes.push(format!("{} named tags", named_tags));
                    }
                    if *automatic_tags > 0 {
                        notes.push(format!("{} automatic tags", automatic_tags));
                    }
                    if *moved_comments > 0 {
                        notes.push(format!(
                            "{} moved header comment{}",
                            moved_comments,
                            if *moved_comments == 1 { "" } else { "s" }
                        ));
                    }
                    lines.push(format!("rounded  {}  ({})", block.block, notes.join("; ")));
                }
                Status::Differs {
                    automatic_tags,
                    named_tags,
                    moved_comments,
                    diff,
                    ..
                } => {
                    lines.push(format!(
                        "differs  {}  line {} (build) / line {} (export): {}",
                        block.block, diff.build_line, diff.export_line, diff.reason
                    ));
                    let mut notes = Vec::new();
                    if *named_tags > 0 {
                        notes.push(format!("{} named tags", named_tags));
                    }
                    if *automatic_tags > 0 {
                        notes.push(format!("{} automatic tags", automatic_tags));
                    }
                    if *moved_comments > 0 {
                        notes.push(format!(
                            "{} moved header comment{}",
                            moved_comments,
                            if *moved_comments == 1 { "" } else { "s" }
                        ));
                    }
                    if !notes.is_empty() {
                        lines.push(format!("         ({})", notes.join(", ")));
                    }
                }
                Status::Missing => lines.push(format!("missing  {}", block.block)),
                Status::Extra => lines.push(format!("extra    {}", block.file)),
            }
        }
        let (equal, rounded, differs, missing, extra) = self.counts();
        lines.push(format!(
            "{} blocks: {} equal, {} rounded, {} differs, {} missing, {} extra",
            self.blocks.len(),
            equal,
            rounded,
            differs,
            missing,
            extra
        ));
        if self.named_tags > 0 {
            lines.push(format!(
                "{} named tags, matched against tia-tags.txt",
                self.named_tags
            ));
        }
        if self.automatic_tags > 0 {
            lines.push(format!(
                "{} automatic tags, their addresses not checked (the tag table is not read; one tag per address and one address per tag are checked across the program)",
                self.automatic_tags
            ));
        }
        if self.moved_comments > 0 {
            lines.push(format!(
                "{} moved header comments, matched where TIA Portal put them",
                self.moved_comments
            ));
        }
        let mut text = lines.join("\n");
        text.push('\n');
        text
    }

    fn print_text(&self) -> Result<(), Failure> {
        out!("{}", self.render_text())
    }

    fn json_value(&self) -> serde_json::Value {
        let (equal, rounded, differs, missing, extra) = self.counts();
        let blocks: Vec<serde_json::Value> = self
            .blocks
            .iter()
            .map(|b| match &b.status {
                Status::Equal {
                    automatic_tags,
                    named_tags,
                    moved_comments,
                } => serde_json::json!({
                    "block": b.block,
                    "file": b.file,
                    "status": "equal",
                    "automatic_tags": automatic_tags,
                    "named_tags": named_tags,
                    "moved_comments": moved_comments,
                }),
                Status::Rounded {
                    automatic_tags,
                    named_tags,
                    rounded_values,
                    moved_comments,
                } => serde_json::json!({
                    "block": b.block,
                    "file": b.file,
                    "status": "rounded",
                    "rounded_values": rounded_values,
                    "automatic_tags": automatic_tags,
                    "named_tags": named_tags,
                    "moved_comments": moved_comments,
                }),
                Status::Differs {
                    automatic_tags,
                    named_tags,
                    rounded_values,
                    moved_comments,
                    diff,
                } => serde_json::json!({
                    "block": b.block,
                    "file": b.file,
                    "status": "differs",
                    "build_line": diff.build_line,
                    "export_line": diff.export_line,
                    "reason": diff.reason,
                    "automatic_tags": automatic_tags,
                    "named_tags": named_tags,
                    "rounded_values": rounded_values,
                    "moved_comments": moved_comments,
                }),
                Status::Missing => serde_json::json!({
                    "block": b.block,
                    "file": b.file,
                    "status": "missing",
                }),
                Status::Extra => serde_json::json!({
                    "block": b.block,
                    "file": b.file,
                    "status": "extra",
                }),
            })
            .collect();
        serde_json::json!({
            "note": "text comparison only; behaviour and compiled code are not checked",
            "build": self.build.display().to_string(),
            "export": self.export.display().to_string(),
            "blocks": blocks,
            "moved_comments": self.moved_comments,
            "automatic_tags_note": format!(
                "{} automatic tags, their addresses not checked",
                self.automatic_tags
            ),
            "counts": {
                "equal": equal,
                "rounded": rounded,
                "differs": differs,
                "missing": missing,
                "extra": extra,
                "automatic_tags": self.automatic_tags,
                "named_tags": self.named_tags,
            },
            "exit": if self.failed() { 1 } else { 0 },
        })
    }

    fn print_json(&self) -> Result<(), Failure> {
        let text = serde_json::to_string_pretty(&self.json_value())
            .map_err(|e| Failure::input(format!("cannot encode JSON: {e}")))?;
        outln!("{text}")
    }
}

pub fn run(build_dir: &Path, export_dir: &Path, options: &Options) -> Result<(), Failure> {
    let report = compare_dirs(build_dir, export_dir)?;
    if options.json {
        report.print_json()?;
    } else {
        report.print_text()?;
    }
    if report.failed() {
        Err(Failure::input_reported())
    } else {
        Ok(())
    }
}
