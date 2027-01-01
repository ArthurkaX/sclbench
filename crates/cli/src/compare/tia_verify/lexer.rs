//! Lexing of build sources and TIA exports into comparable tokens.
//!
//! The byte lexer of `sclbench_decl` splits STEP 7 texts into whitespace,
//! comments, pragmas, strings, quoted symbols, words, numbers and single
//! characters. On top of it this module assembles the compound tokens those
//! readers do not take whole: typed constants (`L#1`, `T#5S2MS`, `DT#...`),
//! addresses (`%IW288:P`, `LW 72`, `DB200.DBD 0`) and paths
//! (`"DB200".STAT0[1].STAT1`) -- all from the lexemes, not from regular
//! expressions over the raw text.

use sclbench_decl::{Comments, Kind, lexemes};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Tok {
    Ident(String),
    Path(String),
    Addr(String),
    DirectDb {
        db: String,
        width: char,
        byte: u32,
        bit: Option<u8>,
    },
    Tag {
        name: String,
        periph: bool,
    },
    Int(i64),
    TypedInt {
        ty: String,
        val: i64,
    },
    Hex {
        ty: String,
        val: u64,
    },
    Real(f64),
    Time {
        kind: String,
        ms: i64,
    },
    Date(String),
    Tod(String),
    DateTime(String),
    Str(String),
    Comment(String),
    Pragma(String),
    Punct(String),
    RawNumber(String),
}

#[derive(Clone, Debug)]
pub(crate) struct SpanTok {
    pub tok: Tok,
    pub line: usize,
    pub from_hash: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Normalized {
    pub tokens: Vec<SpanTok>,
    pub version: Option<(String, usize)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RawKind {
    Comment,
    Pragma,
    Str,
    Symbol,
    Word,
    Number,
    Punct,
}

#[derive(Clone, Debug)]
struct RawTok {
    kind: RawKind,
    text: String,
    line: usize,
    start: usize,
    end: usize,
}

fn count_newlines(bytes: &[u8]) -> usize {
    bytes.iter().filter(|&&b| b == b'\n').count()
}

fn raw_lexemes(bytes: &[u8]) -> Vec<RawTok> {
    let mut out = Vec::new();
    let mut line = 1usize;
    let mut last = 0usize;
    for lex in lexemes(bytes, Comments::All) {
        line += count_newlines(&bytes[last..lex.start]);
        let start_line = line;
        let text = String::from_utf8_lossy(&bytes[lex.start..lex.end]).into_owned();
        let kind = match lex.kind {
            Kind::Space => {
                line += count_newlines(&bytes[lex.start..lex.end]);
                last = lex.end;
                continue;
            }
            Kind::LineComment | Kind::BlockComment => RawKind::Comment,
            Kind::Pragma => RawKind::Pragma,
            Kind::String => RawKind::Str,
            Kind::Symbol => RawKind::Symbol,
            Kind::Word => RawKind::Word,
            Kind::Number => RawKind::Number,
            Kind::Punct => RawKind::Punct,
        };
        out.push(RawTok {
            kind,
            text,
            line: start_line,
            start: lex.start,
            end: lex.end,
        });
        line += count_newlines(&bytes[lex.start..lex.end]);
        last = lex.end;
    }
    out
}

fn strip_bom(mut bytes: &[u8]) -> &[u8] {
    while let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        bytes = rest;
    }
    bytes
}

fn merge_ops(raw: Vec<RawTok>) -> Vec<RawTok> {
    let mut out: Vec<RawTok> = Vec::with_capacity(raw.len());
    let mut i = 0usize;
    while i < raw.len() {
        let cur = &raw[i];
        if cur.kind == RawKind::Punct
            && i + 1 < raw.len()
            && raw[i + 1].kind == RawKind::Punct
            && cur.end == raw[i + 1].start
        {
            let two = format!("{}{}", cur.text, raw[i + 1].text);
            if matches!(two.as_str(), ":=" | "=>" | "<=" | ">=" | "<>" | ".." | "**") {
                let next = &raw[i + 1];
                out.push(RawTok {
                    kind: RawKind::Punct,
                    text: two,
                    line: cur.line,
                    start: cur.start,
                    end: next.end,
                });
                i += 2;
                continue;
            }
        }
        out.push(cur.clone());
        i += 1;
    }
    out
}

/// Removes the header lines the rules account for and returns the header
/// VERSION (`VERSION : x`, line), when the text has one.
fn prepare_raw(raw: Vec<RawTok>) -> (Vec<RawTok>, Option<(String, usize)>) {
    // Empty `TITLE =` lines (block header and network headers) hold no code.
    let mut by_line: Vec<Vec<usize>> = Vec::new();
    for (idx, tok) in raw.iter().enumerate() {
        if by_line.len() <= tok.line {
            by_line.resize(tok.line + 1, Vec::new());
        }
        by_line[tok.line].push(idx);
    }
    let mut drop = vec![false; raw.len()];
    for (line, idxs) in by_line.iter().enumerate() {
        if idxs.len() == 2
            && raw[idxs[0]].kind == RawKind::Word
            && raw[idxs[0]].text.eq_ignore_ascii_case("TITLE")
            && raw[idxs[1]].kind == RawKind::Punct
            && raw[idxs[1]].text == "="
        {
            let _ = line;
            for &i in idxs {
                drop[i] = true;
            }
        }
    }
    let header_end = raw
        .iter()
        .position(|t| {
            t.kind == RawKind::Word
                && (t.text.eq_ignore_ascii_case("BEGIN") || t.text.eq_ignore_ascii_case("END_TYPE"))
        })
        .unwrap_or(raw.len());
    let mut version = None;
    let mut i = 0usize;
    while i < header_end {
        if raw[i].kind == RawKind::Word
            && raw[i].text.eq_ignore_ascii_case("VERSION")
            && i + 1 < raw.len()
            && raw[i + 1].kind == RawKind::Punct
            && raw[i + 1].text == ":"
        {
            let line = raw[i].line;
            let mut value = String::new();
            let mut j = i + 2;
            while j < raw.len() && raw[j].line == line {
                value.push_str(&raw[j].text);
                drop[j] = true;
                j += 1;
            }
            drop[i] = true;
            drop[i + 1] = true;
            version = Some((value.to_ascii_uppercase(), line));
            i = j;
            continue;
        }
        i += 1;
    }
    let mut out = Vec::with_capacity(raw.len());
    for (idx, tok) in raw.into_iter().enumerate() {
        if !drop[idx] {
            out.push(tok);
        }
    }
    (out, version)
}

fn collapse_ws(text: &str) -> String {
    let mut out = String::new();
    for word in text.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

fn split_pragma_entries(inner: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut in_quote = false;
    let mut start = 0usize;
    for (i, ch) in inner.char_indices() {
        match ch {
            '\'' => in_quote = !in_quote,
            ';' | ',' if !in_quote => {
                parts.push(&inner[start..i]);
                start = i + ch.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&inner[start..]);
    parts
}

fn parse_pragma_parts(text: &str) -> Vec<(String, String)> {
    let inner = text.trim().trim_start_matches('{').trim_end_matches('}');
    let mut out = Vec::new();
    for part in split_pragma_entries(inner) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Some((key, value)) = part.split_once(":=") else {
            continue;
        };
        let value = value.trim();
        let value = value
            .strip_prefix('\'')
            .and_then(|v| v.strip_suffix('\''))
            .unwrap_or(value);
        out.push((
            key.trim().to_ascii_lowercase(),
            value.trim().to_ascii_lowercase(),
        ));
    }
    out
}

fn canonical_pragma(text: &str) -> String {
    let mut parts = parse_pragma_parts(text);
    if parts.is_empty() {
        return format!("raw:{}", collapse_ws(text));
    }
    parts.sort();
    parts
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(";")
}

fn is_all_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn parse_duration_ms(text: &str) -> Option<i64> {
    let mut s = text.replace('_', "");
    let mut neg = false;
    if let Some(rest) = s.strip_prefix('-') {
        neg = true;
        s = rest.to_owned();
    } else if let Some(rest) = s.strip_prefix('+') {
        s = rest.to_owned();
    }
    if s.is_empty() {
        return None;
    }
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let mut total = 0i64;
    while i < bytes.len() {
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return None;
        }
        let n: i64 = s[start..i].parse().ok()?;
        let unit_start = i;
        while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
            i += 1;
        }
        let unit = &s[unit_start..i].to_ascii_uppercase();
        let mult = match unit.as_str() {
            "MS" => 1,
            "S" => 1_000,
            "M" => 60_000,
            "H" => 3_600_000,
            "D" => 86_400_000,
            _ => return None,
        };
        total = total.checked_add(n.checked_mul(mult)?)?;
    }
    Some(if neg { -total } else { total })
}

fn canonical_year(y: &str) -> Option<i32> {
    let n: i32 = y.parse().ok()?;
    Some(if y.len() == 2 {
        if n >= 90 { 1900 + n } else { 2000 + n }
    } else {
        n
    })
}

fn pad_ms(ms: Option<&str>) -> Option<u32> {
    let raw = ms.unwrap_or("0");
    if raw.is_empty() || raw.len() > 3 || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut s = raw.to_owned();
    while s.len() < 3 {
        s.push('0');
    }
    s.parse().ok()
}

fn parse_date_text(s: &str) -> Option<String> {
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    let y = canonical_year(parts[0])?;
    let mo: u32 = parts[1].parse().ok()?;
    let d: u32 = parts[2].parse().ok()?;
    Some(format!("{y:04}-{mo:02}-{d:02}"))
}

fn parse_tod_text(s: &str) -> Option<String> {
    let (main, frac) = match s.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (s, None),
    };
    let parts: Vec<&str> = main.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let h: u32 = parts[0].parse().ok()?;
    let mi: u32 = parts[1].parse().ok()?;
    let sec: u32 = parts[2].parse().ok()?;
    let msi = pad_ms(frac)?;
    Some(format!("{h:02}:{mi:02}:{sec:02}.{msi:03}"))
}

fn parse_dt_text(s: &str) -> Option<String> {
    let (date, rest) = match s.find('-') {
        Some(_) => {
            // y-mo-d-h:mi:s.ms: the 4th '-' separates day from hour
            let mut dashes = Vec::new();
            for (i, c) in s.char_indices() {
                if c == '-' {
                    dashes.push(i);
                }
            }
            if dashes.len() != 3 {
                return None;
            }
            (&s[..dashes[2]], &s[dashes[2] + 1..])
        }
        None => return None,
    };
    // date is y-mo-d; rest is h:mi:s.ms
    let date = parse_date_text(date)?;
    let (main, frac) = match rest.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (rest, None),
    };
    let parts: Vec<&str> = main.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let h: u32 = parts[0].parse().ok()?;
    let mi: u32 = parts[1].parse().ok()?;
    let sec: u32 = parts[2].parse().ok()?;
    let msi = pad_ms(frac)?;
    Some(format!("{date}-{h:02}:{mi:02}:{sec:02}.{msi:03}"))
}

fn hex_type(name: &str) -> Option<&'static str> {
    match name {
        "B" | "BYTE" => Some("BYTE"),
        "W" | "WORD" => Some("WORD"),
        "DW" | "DWORD" => Some("DWORD"),
        _ => None,
    }
}

fn int_type(name: &str) -> Option<&'static str> {
    match name {
        "L" | "DINT" => Some("DINT"),
        "INT" => Some("INT"),
        "UINT" => Some("UINT"),
        "UDINT" => Some("UDINT"),
        _ => None,
    }
}

fn raw_allowed(text: &str, allowed: &[char]) -> bool {
    text.chars().all(|c| allowed.contains(&c))
}

/// Parses a prefixed constant starting at `raw[i]` (the prefix) and its `#`.
fn parse_prefixed(raw: &[RawTok], i: usize, upper: &str) -> Option<(Tok, usize)> {
    let n = raw.len();
    if i + 1 >= n || raw[i + 1].kind != RawKind::Punct || raw[i + 1].text != "#" {
        return None;
    }
    if let Some(ty) = hex_type(upper) {
        // TYPE#16#HEX
        if i + 3 < n
            && raw[i + 2].kind == RawKind::Number
            && raw[i + 2].text == "16"
            && raw[i + 3].kind == RawKind::Punct
            && raw[i + 3].text == "#"
            && i + 4 < n
            && matches!(raw[i + 4].kind, RawKind::Number | RawKind::Word)
        {
            let digits = raw[i + 4].text.replace('_', "");
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_hexdigit()) {
                let val = u64::from_str_radix(&digits, 16).ok()?;
                return Some((
                    Tok::Hex {
                        ty: ty.to_owned(),
                        val,
                    },
                    i + 5,
                ));
            }
        }
        return None;
    }
    if let Some(ty) = int_type(upper) {
        let mut j = i + 2;
        let mut sign = 1i64;
        if j < n && raw[j].kind == RawKind::Punct && (raw[j].text == "-" || raw[j].text == "+") {
            if raw[j].text == "-" {
                sign = -1;
            }
            j += 1;
        }
        if j < n && raw[j].kind == RawKind::Number && is_all_digits(&raw[j].text.replace('_', "")) {
            let val: i64 = raw[j].text.replace('_', "").parse().ok()?;
            return Some((
                Tok::TypedInt {
                    ty: ty.to_owned(),
                    val: sign * val,
                },
                j + 1,
            ));
        }
        return None;
    }
    if matches!(upper, "T" | "TIME" | "S5T" | "S5TIME") {
        let kind = if upper.starts_with("S5") {
            "S5TIME"
        } else {
            "TIME"
        };
        let mut j = i + 2;
        let mut sign = false;
        let mut neg_ok = false;
        if j < n && raw[j].kind == RawKind::Punct && raw[j].text == "-" {
            sign = true;
            neg_ok = true;
            j += 1;
        }
        if j < n && raw[j].kind == RawKind::Number {
            let mut text = raw[j].text.clone();
            if sign {
                text.insert(0, '-');
            }
            if let Some(ms) = parse_duration_ms(&text) {
                let _ = neg_ok;
                return Some((
                    Tok::Time {
                        kind: kind.to_owned(),
                        ms,
                    },
                    j + 1,
                ));
            }
        }
        return None;
    }
    if matches!(upper, "TOD" | "TIME_OF_DAY") {
        let mut j = i + 2;
        let mut s = String::new();
        while j < n
            && (raw[j].kind == RawKind::Number
                || (raw[j].kind == RawKind::Punct && raw_allowed(&raw[j].text, &[':', '.'])))
        {
            s.push_str(&raw[j].text);
            j += 1;
        }
        if let Some(v) = parse_tod_text(&s) {
            return Some((Tok::Tod(v), j));
        }
        return None;
    }
    if matches!(upper, "D" | "DATE") {
        let mut j = i + 2;
        let mut s = String::new();
        while j < n
            && (raw[j].kind == RawKind::Number
                || (raw[j].kind == RawKind::Punct && raw_allowed(&raw[j].text, &['-'])))
        {
            s.push_str(&raw[j].text);
            j += 1;
        }
        if let Some(v) = parse_date_text(&s) {
            return Some((Tok::Date(v), j));
        }
        return None;
    }
    if matches!(upper, "DT" | "DATE_AND_TIME") {
        let mut j = i + 2;
        let mut s = String::new();
        while j < n
            && (raw[j].kind == RawKind::Number
                || (raw[j].kind == RawKind::Punct && raw_allowed(&raw[j].text, &['-', ':', '.'])))
        {
            s.push_str(&raw[j].text);
            j += 1;
        }
        if let Some(v) = parse_dt_text(&s) {
            return Some((Tok::DateTime(v), j));
        }
        return None;
    }
    None
}

fn parse_number_at(raw: &[RawTok], i: usize) -> Option<(Tok, usize)> {
    let n = raw.len();
    let t = &raw[i].text;
    if raw[i].kind != RawKind::Number || t.as_bytes().first().is_none_or(|b| !b.is_ascii_digit()) {
        return None;
    }
    if is_all_digits(t) {
        if i + 2 < n
            && raw[i + 1].kind == RawKind::Punct
            && raw[i + 1].text == "."
            && raw[i + 2].kind == RawKind::Number
        {
            let frac = &raw[i + 2].text;
            if is_all_digits(frac) {
                let s = format!("{t}.{frac}");
                return Some((Tok::Real(s.parse().ok()?), i + 3));
            }
            // `d.frac e +/- exp` (lexer keeps the `e` on the fraction)
            if let Some(digits) = frac.strip_suffix('e').or_else(|| frac.strip_suffix('E'))
                && is_all_digits(digits)
                && i + 4 < n
                && raw[i + 3].kind == RawKind::Punct
                && (raw[i + 3].text == "+" || raw[i + 3].text == "-")
                && raw[i + 4].kind == RawKind::Number
                && is_all_digits(&raw[i + 4].text)
            {
                let s = format!("{t}.{digits}e{}{}", raw[i + 3].text, raw[i + 4].text);
                return Some((Tok::Real(s.parse().ok()?), i + 5));
            }
            // `d.frac e exp` in one token
            if let Some(pos) = frac.find(['e', 'E']) {
                let (digits, rest) = frac.split_at(pos);
                let exp = &rest[1..];
                if is_all_digits(digits) && is_all_digits(exp) {
                    let s = format!("{t}.{digits}e{exp}");
                    return Some((Tok::Real(s.parse().ok()?), i + 3));
                }
            }
        }
        return Some((Tok::Int(t.parse().ok()?), i + 1));
    }
    if let Some(digits) = t.strip_suffix('e').or_else(|| t.strip_suffix('E'))
        && is_all_digits(digits)
        && i + 2 < n
        && raw[i + 1].kind == RawKind::Punct
        && (raw[i + 1].text == "+" || raw[i + 1].text == "-")
        && raw[i + 2].kind == RawKind::Number
        && is_all_digits(&raw[i + 2].text)
    {
        let s = format!("{digits}e{}{}", raw[i + 1].text, raw[i + 2].text);
        return Some((Tok::Real(s.parse().ok()?), i + 3));
    }
    if let Some(pos) = t.find(['e', 'E']) {
        let (digits, rest) = t.split_at(pos);
        let exp = &rest[1..];
        if is_all_digits(digits) && is_all_digits(exp) {
            return Some((Tok::Real(t.parse().ok()?), i + 1));
        }
    }
    Some((Tok::RawNumber(t.to_ascii_uppercase()), i + 1))
}

pub(crate) fn canonical_addr(text: &str) -> String {
    let up = text.to_ascii_uppercase();
    // Peripheral direct addresses PIB/PIW/PID/PQB/PQW/PQD are the same as
    // I/Q addresses with `:P`.
    if let Some(rest) = up.strip_prefix('P')
        && let Some(area) = rest.chars().next()
        && matches!(area, 'I' | 'Q')
    {
        let width = rest.chars().nth(1);
        if matches!(width, Some('B' | 'W' | 'D')) {
            let mut canonical = format!("{}{}", area, &rest[1..]);
            if !canonical.ends_with(":P") {
                canonical.push_str(":P");
            }
            return canonical;
        }
    }
    up
}

/// The TIA Portal name of a system function the build writes by its number
/// name (`SFC20` -> `BLKMOV`), from the lift table the build already uses.
fn system_call_tia_name(name: &str) -> Option<&'static str> {
    sclbench_lift::tia_system_call_name(name)
}

fn is_block_prefix(u: &str) -> bool {
    matches!(u, "DB" | "FB" | "FC" | "OB" | "SFB" | "SFC" | "UDT")
}

fn is_area_width(u: &str) -> bool {
    matches!(
        u,
        "IB" | "IW"
            | "ID"
            | "QB"
            | "QW"
            | "QD"
            | "MB"
            | "MW"
            | "MD"
            | "LB"
            | "LW"
            | "LD"
            | "DBB"
            | "DBW"
            | "DBD"
            | "DBX"
            | "DIB"
            | "DIW"
            | "DID"
            | "DIX"
    )
}

fn is_l_stack_ctx(prev: Option<&Tok>) -> bool {
    match prev {
        Some(Tok::Punct(p)) => matches!(p.as_str(), "=" | ":=" | "(" | "," | "["),
        Some(Tok::Ident(id)) => matches!(
            id.as_str(),
            "A" | "O" | "AN" | "ON" | "X" | "XN" | "S" | "R" | "FP" | "FN" | "T"
        ),
        _ => false,
    }
}

fn split_embedded_addr(word: &str) -> bool {
    let up = word.to_ascii_uppercase();
    let bytes = up.as_bytes();
    let mut area_len = 0usize;
    if bytes
        .first()
        .is_some_and(|b| matches!(b, b'I' | b'Q' | b'M' | b'L'))
    {
        area_len = 1;
        if bytes.len() > 1 && matches!(bytes[1], b'B' | b'W' | b'D') {
            area_len = 2;
        }
    }
    if area_len == 0 || bytes.len() <= area_len {
        return false;
    }
    bytes[area_len..].iter().all(|b| b.is_ascii_digit())
}

/// The tokenizer proper: raw lexemes to normalized tokens.
/// Whether the word at `i` was written `#Name`: the block's own, never a tag.
fn after_hash(raw: &[RawTok], i: usize) -> bool {
    i.checked_sub(1)
        .and_then(|j| raw.get(j))
        .is_some_and(|t| t.text == "#" && t.kind == RawKind::Punct)
}

pub(crate) fn normalize(bytes: &[u8]) -> Normalized {
    let bytes = strip_bom(bytes);
    let raw = merge_ops(raw_lexemes(bytes));
    let (raw, version) = prepare_raw(raw);
    let mut out: Vec<SpanTok> = Vec::new();
    let mut i = 0usize;
    let n = raw.len();
    let next = |j: usize| raw.get(j);
    while i < n {
        let r = &raw[i];
        match r.kind {
            RawKind::Comment => {
                out.push(SpanTok {
                    tok: Tok::Comment(r.text.clone()),
                    line: r.line,
                    from_hash: false,
                });
                i += 1;
            }
            RawKind::Pragma => {
                out.push(SpanTok {
                    tok: Tok::Pragma(canonical_pragma(&r.text)),
                    line: r.line,
                    from_hash: false,
                });
                i += 1;
            }
            RawKind::Str => {
                out.push(SpanTok {
                    tok: Tok::Str(r.text.clone()),
                    line: r.line,
                    from_hash: false,
                });
                i += 1;
            }
            RawKind::Symbol => {
                let inner = r
                    .text
                    .strip_prefix('"')
                    .and_then(|s| s.strip_suffix('"'))
                    .unwrap_or(&r.text);
                out.push(SpanTok {
                    tok: Tok::Ident(inner.trim().to_ascii_uppercase()),
                    line: r.line,
                    from_hash: after_hash(&raw, i),
                });
                i += 1;
            }
            RawKind::Word => {
                let upper = r.text.to_ascii_uppercase();
                // Pointer literal `P#DBX 0.0` / `P#DBX0.0`.
                if upper == "P"
                    && next(i + 1).is_some_and(|t| t.kind == RawKind::Punct && t.text == "#")
                    && let Some(area_tok) = next(i + 2)
                    && area_tok.kind == RawKind::Word
                {
                    let word = area_tok.text.to_ascii_uppercase();
                    // DB pointer literal `P#DB109.DBX 0.0` / `P#DB109.DBX0.0`.
                    if let Some(db_digits) = word.strip_prefix("DB")
                        && !db_digits.is_empty()
                        && is_all_digits(db_digits)
                        && let (Some(dot), Some(member)) = (next(i + 3), next(i + 4))
                        && dot.kind == RawKind::Punct
                        && dot.text == "."
                        && member.kind == RawKind::Word
                    {
                        let member = member.text.to_ascii_uppercase();
                        let split = member
                            .find(|c: char| c.is_ascii_digit())
                            .unwrap_or(member.len());
                        let area = &member[..split];
                        let embedded = &member[split..];
                        if matches!(area, "DBX" | "DBB" | "DBW" | "DBD")
                            && (embedded.is_empty() || is_all_digits(embedded))
                        {
                            let mut j = i + 5;
                            let mut byte = embedded.to_owned();
                            if byte.is_empty()
                                && let Some(nx) = next(j)
                                && nx.kind == RawKind::Number
                                && is_all_digits(&nx.text)
                            {
                                byte = nx.text.clone();
                                j += 1;
                            }
                            let mut bit: Option<String> = None;
                            if area.ends_with('X')
                                && let (Some(dot2), Some(b)) = (next(j), next(j + 1))
                                && dot2.kind == RawKind::Punct
                                && dot2.text == "."
                                && b.kind == RawKind::Number
                                && is_all_digits(&b.text)
                            {
                                bit = Some(b.text.clone());
                                j += 2;
                            }
                            if !byte.is_empty() {
                                let mut addr = format!("P#{word}.{area}{byte}");
                                if let Some(b) = bit {
                                    addr.push('.');
                                    addr.push_str(&b);
                                }
                                out.push(SpanTok {
                                    tok: Tok::Addr(canonical_addr(&addr)),
                                    line: r.line,
                                    from_hash: false,
                                });
                                i = j;
                                continue;
                            }
                        }
                    }
                    let split = word
                        .find(|c: char| c.is_ascii_digit())
                        .unwrap_or(word.len());
                    let area = &word[..split];
                    let embedded = &word[split..];
                    let is_pointer_area = matches!(
                        area,
                        "DBX"
                            | "DBB"
                            | "DBW"
                            | "DBD"
                            | "DIX"
                            | "DIB"
                            | "DIW"
                            | "DID"
                            | "IB"
                            | "IW"
                            | "ID"
                            | "QB"
                            | "QW"
                            | "QD"
                            | "MB"
                            | "MW"
                            | "MD"
                            | "LB"
                            | "LW"
                            | "LD"
                            | "I"
                            | "Q"
                            | "M"
                            | "L"
                    );
                    if is_pointer_area && (embedded.is_empty() || is_all_digits(embedded)) {
                        let mut j = i + 3;
                        let mut byte = embedded.to_owned();
                        if byte.is_empty()
                            && let Some(nx) = next(j)
                            && nx.kind == RawKind::Number
                            && is_all_digits(&nx.text)
                        {
                            byte = nx.text.clone();
                            j += 1;
                        }
                        let mut bit: Option<String> = None;
                        if area.ends_with('X')
                            && let (Some(dot), Some(b)) = (next(j), next(j + 1))
                            && dot.kind == RawKind::Punct
                            && dot.text == "."
                            && b.kind == RawKind::Number
                            && is_all_digits(&b.text)
                        {
                            bit = Some(b.text.clone());
                            j += 2;
                        }
                        if !byte.is_empty() {
                            let mut addr = format!("P#{area}{byte}");
                            if let Some(b) = bit {
                                addr.push('.');
                                addr.push_str(&b);
                            }
                            out.push(SpanTok {
                                tok: Tok::Addr(canonical_addr(&addr)),
                                line: r.line,
                                from_hash: false,
                            });
                            i = j;
                            continue;
                        }
                    }
                }
                // Block name written with a space: `DB 110` -> `DB110`.
                if is_block_prefix(&upper)
                    && let Some(nx) = next(i + 1)
                    && nx.kind == RawKind::Number
                    && is_all_digits(&nx.text)
                {
                    out.push(SpanTok {
                        tok: Tok::Ident(format!("{upper}{}", nx.text)),
                        line: r.line,
                        from_hash: false,
                    });
                    i += 2;
                    continue;
                }
                // Prefixed constants (`L#1`, `T#5S`, `DT#...`, `B#16#F`).
                if let Some((tok, j)) = parse_prefixed(&raw, i, &upper) {
                    out.push(SpanTok {
                        tok,
                        line: r.line,
                        from_hash: false,
                    });
                    i = j;
                    continue;
                }
                // Peripheral direct address with space: `PIW 294`.
                if let Some(m) = peripheral_word(&upper)
                    && let Some(nx) = next(i + 1)
                    && nx.kind == RawKind::Number
                    && is_all_digits(&nx.text)
                {
                    out.push(SpanTok {
                        tok: Tok::Addr(format!("{}{}{}:P", m.0, m.1, nx.text)),
                        line: r.line,
                        from_hash: false,
                    });
                    i += 2;
                    continue;
                }
                // `DB200.DBD 0`, `DB200.DBX 6.1`.
                if upper.starts_with("DB")
                    && upper[2..].bytes().all(|b| b.is_ascii_digit())
                    && upper.len() > 2
                    && let Some(dot) = next(i + 1)
                    && dot.kind == RawKind::Punct
                    && dot.text == "."
                    && let Some(width_tok) = next(i + 2)
                    && width_tok.kind == RawKind::Word
                {
                    let width_word = width_tok.text.to_ascii_uppercase();
                    let (width, byte_start) = if let Some(rest) = width_word.strip_prefix("DB") {
                        let mut chars = rest.chars();
                        match (chars.next(), chars.next()) {
                            (Some(w), None) if matches!(w, 'B' | 'W' | 'D' | 'X') => {
                                (Some(w), i + 3)
                            }
                            (Some(_w), None) => (None, i + 3),
                            _ => (None, i + 3),
                        }
                    } else {
                        (None, i + 3)
                    };
                    if let Some(w) = width
                        && let Some(byte_tok) = next(byte_start)
                        && byte_tok.kind == RawKind::Number
                        && is_all_digits(&byte_tok.text)
                    {
                        let mut j = byte_start + 1;
                        let mut bit = None;
                        if w == 'X'
                            && let (Some(dot2), Some(bit_tok)) = (next(j), next(j + 1))
                            && dot2.kind == RawKind::Punct
                            && dot2.text == "."
                            && bit_tok.kind == RawKind::Number
                            && is_all_digits(&bit_tok.text)
                        {
                            bit = Some(bit_tok.text.parse().unwrap_or(0));
                            j += 2;
                        }
                        out.push(SpanTok {
                            tok: Tok::DirectDb {
                                db: upper.clone(),
                                width: w,
                                byte: byte_tok.text.parse().unwrap_or(0),
                                bit,
                            },
                            line: r.line,
                            from_hash: false,
                        });
                        i = j;
                        continue;
                    }
                }
                // Bare DB/DI width address with a space: `DBD 4`, `DIW 22`.
                if is_area_width(&upper)
                    && matches!(upper.as_bytes()[0], b'D')
                    && let Some(nx) = next(i + 1)
                    && nx.kind == RawKind::Number
                    && is_all_digits(&nx.text)
                {
                    let width = upper.chars().last().unwrap_or('B');
                    let mut addr = format!("{upper}{}", nx.text);
                    let mut j = i + 2;
                    if width == 'X'
                        && let (Some(dot2), Some(bit_tok)) = (next(j), next(j + 1))
                        && dot2.kind == RawKind::Punct
                        && dot2.text == "."
                        && bit_tok.kind == RawKind::Number
                        && is_all_digits(&bit_tok.text)
                    {
                        addr.push('.');
                        addr.push_str(&bit_tok.text);
                        j += 2;
                    }
                    out.push(SpanTok {
                        tok: Tok::Addr(addr),
                        line: r.line,
                        from_hash: false,
                    });
                    i = j;
                    continue;
                }
                // L-stack / address with a space: `LW 72`, `L 70.1`, `T 61`.
                if (is_area_width(&upper)
                    || upper == "L"
                    || upper == "T"
                    || upper == "C"
                    || upper == "I"
                    || upper == "Q"
                    || upper == "M")
                    && let Some(num) = next(i + 1)
                    && num.kind == RawKind::Number
                    && is_all_digits(&num.text)
                {
                    let mut allow = matches!(upper.as_str(), "T" | "C") || is_area_width(&upper);
                    if !allow && upper == "L" {
                        let dot_ok = next(i + 2)
                            .is_some_and(|d| d.kind == RawKind::Punct && d.text == ".")
                            && next(i + 3).is_some_and(|f| {
                                f.kind == RawKind::Number && is_all_digits(&f.text)
                            });
                        let prev = out.last().map(|t| &t.tok);
                        allow = dot_ok && is_l_stack_ctx(prev);
                    }
                    if !allow && matches!(upper.as_str(), "I" | "Q" | "M") {
                        // `A M 201.1`; plain area addresses take a bit part.
                        allow = next(i + 2)
                            .is_some_and(|d| d.kind == RawKind::Punct && d.text == ".")
                            && next(i + 3).is_some_and(|f| {
                                f.kind == RawKind::Number && is_all_digits(&f.text)
                            });
                    }
                    if allow {
                        let mut addr = format!("{upper}{}", num.text);
                        let mut j = i + 2;
                        if let (Some(d), Some(f)) = (next(j), next(j + 1))
                            && d.kind == RawKind::Punct
                            && d.text == "."
                            && f.kind == RawKind::Number
                            && is_all_digits(&f.text)
                        {
                            addr.push('.');
                            addr.push_str(&f.text);
                            j += 2;
                        }
                        if let (Some(colon), Some(p), Some(addr_tok)) =
                            (next(j), next(j + 1), out.last())
                        {
                            let _ = addr_tok;
                            if colon.kind == RawKind::Punct
                                && colon.text == ":"
                                && p.kind == RawKind::Word
                                && p.text.eq_ignore_ascii_case("P")
                            {
                                addr.push_str(":P");
                                j += 2;
                            }
                        }
                        out.push(SpanTok {
                            tok: Tok::Addr(canonical_addr(&addr)),
                            line: r.line,
                            from_hash: false,
                        });
                        i = j;
                        continue;
                    }
                }
                // Embedded address without a space: `I8.7`, `%IW288:P`, `MW102`.
                if split_embedded_addr(&upper) {
                    let mut addr = upper.clone();
                    let mut j = i + 1;
                    if let (Some(d), Some(f)) = (next(j), next(j + 1))
                        && d.kind == RawKind::Punct
                        && d.text == "."
                        && f.kind == RawKind::Number
                        && is_all_digits(&f.text)
                    {
                        addr.push('.');
                        addr.push_str(&f.text);
                        j += 2;
                    }
                    if let (Some(colon), Some(p)) = (next(j), next(j + 1))
                        && colon.kind == RawKind::Punct
                        && colon.text == ":"
                        && p.kind == RawKind::Word
                        && p.text.eq_ignore_ascii_case("P")
                    {
                        addr.push_str(":P");
                        j += 2;
                    }
                    out.push(SpanTok {
                        tok: Tok::Addr(canonical_addr(&addr)),
                        line: r.line,
                        from_hash: false,
                    });
                    i = j;
                    continue;
                }
                out.push(SpanTok {
                    tok: Tok::Ident(upper),
                    line: r.line,
                    from_hash: after_hash(&raw, i),
                });
                i += 1;
            }
            RawKind::Number => {
                if let Some((tok, j)) = parse_number_at(&raw, i) {
                    out.push(SpanTok {
                        tok,
                        line: r.line,
                        from_hash: false,
                    });
                    i = j;
                } else {
                    out.push(SpanTok {
                        tok: Tok::RawNumber(r.text.to_ascii_uppercase()),
                        line: r.line,
                        from_hash: false,
                    });
                    i += 1;
                }
            }
            RawKind::Punct => match r.text.as_str() {
                "+" | "-" => {
                    if let Some(nx) = next(i + 1)
                        && nx.kind == RawKind::Number
                        && let Some((mut tok, j)) = parse_number_at(&raw, i + 1)
                    {
                        match &mut tok {
                            Tok::Int(v) => {
                                if r.text == "-" {
                                    *v = -*v;
                                }
                            }
                            Tok::Real(v) if r.text == "-" => {
                                *v = -*v;
                            }
                            _ => {}
                        }
                        if matches!(tok, Tok::Int(_) | Tok::Real(_)) {
                            out.push(SpanTok {
                                tok,
                                line: r.line,
                                from_hash: false,
                            });
                            i = j;
                            continue;
                        }
                    }
                    out.push(SpanTok {
                        tok: Tok::Punct(r.text.clone()),
                        line: r.line,
                        from_hash: false,
                    });
                    i += 1;
                }
                "%" => {
                    let mut j = i + 1;
                    if let Some(w) = next(j)
                        && matches!(w.kind, RawKind::Word | RawKind::Number)
                    {
                        let mut addr = w.text.to_ascii_uppercase();
                        j += 1;
                        // TIA direct DB access: `%DB219.DBW348`, `%DB30.DBX342.1`.
                        if let Some(db_num) = addr.strip_prefix("DB")
                            && is_all_digits(db_num)
                            && let (Some(d), Some(f)) = (next(j), next(j + 1))
                            && d.kind == RawKind::Punct
                            && d.text == "."
                            && f.kind == RawKind::Word
                        {
                            let fup = f.text.to_ascii_uppercase();
                            if let Some(rest) = fup.strip_prefix("DB")
                                && let Some(width) = rest.chars().next()
                                && matches!(width, 'B' | 'W' | 'D' | 'X')
                                && is_all_digits(&rest[1..])
                                && let Ok(byte) = rest[1..].parse::<u32>()
                            {
                                let mut bit = None;
                                j += 2;
                                if width == 'X'
                                    && let (Some(d2), Some(b2)) = (next(j), next(j + 1))
                                    && d2.kind == RawKind::Punct
                                    && d2.text == "."
                                    && b2.kind == RawKind::Number
                                    && is_all_digits(&b2.text)
                                    && let Ok(bv) = b2.text.parse::<u8>()
                                    && bv < 8
                                {
                                    bit = Some(bv);
                                    j += 2;
                                }
                                out.push(SpanTok {
                                    tok: Tok::DirectDb {
                                        db: addr,
                                        width,
                                        byte,
                                        bit,
                                    },
                                    line: r.line,
                                    from_hash: false,
                                });
                                i = j;
                                continue;
                            }
                        }
                        if let (Some(d), Some(f)) = (next(j), next(j + 1))
                            && d.kind == RawKind::Punct
                            && d.text == "."
                            && f.kind == RawKind::Number
                            && is_all_digits(&f.text)
                        {
                            addr.push('.');
                            addr.push_str(&f.text);
                            j += 2;
                        }
                        if let (Some(colon), Some(p)) = (next(j), next(j + 1))
                            && colon.kind == RawKind::Punct
                            && colon.text == ":"
                            && p.kind == RawKind::Word
                            && p.text.eq_ignore_ascii_case("P")
                        {
                            addr.push_str(":P");
                            j += 2;
                        }
                        // Block reference written with `%` in TIA export: `UC %FB236` vs `UC FB 236`.
                        let is_block_ref = !addr.contains('.')
                            && !addr.contains(':')
                            && ["FB", "FC", "OB", "SFB", "SFC", "DB"]
                                .iter()
                                .any(|p| addr.strip_prefix(p).is_some_and(is_all_digits));
                        out.push(SpanTok {
                            tok: if is_block_ref {
                                Tok::Ident(addr)
                            } else {
                                Tok::Addr(canonical_addr(&addr))
                            },
                            line: r.line,
                            from_hash: false,
                        });
                        i = j;
                        continue;
                    }
                    out.push(SpanTok {
                        tok: Tok::Punct("%".to_owned()),
                        line: r.line,
                        from_hash: false,
                    });
                    i += 1;
                }
                "#" => {
                    let prev_is_p_or_hash = out.last().is_some_and(|t| {
                        matches!(&t.tok, Tok::Ident(v) if v == "P")
                            || matches!(&t.tok, Tok::Punct(v) if v == "#")
                    });
                    let nxt = next(i + 1);
                    if !prev_is_p_or_hash
                        && nxt.is_some_and(|t| matches!(t.kind, RawKind::Word | RawKind::Symbol))
                    {
                        i += 1;
                        continue;
                    }
                    out.push(SpanTok {
                        tok: Tok::Punct("#".to_owned()),
                        line: r.line,
                        from_hash: false,
                    });
                    i += 1;
                }
                ":=" | "=>" => {
                    out.push(SpanTok {
                        tok: Tok::Punct(":=".to_owned()),
                        line: r.line,
                        from_hash: false,
                    });
                    i += 1;
                }
                _ => {
                    out.push(SpanTok {
                        tok: Tok::Punct(r.text.clone()),
                        line: r.line,
                        from_hash: false,
                    });
                    i += 1;
                }
            },
        }
    }

    // Combine paths: Ident, then `[n]` and `.Ident` chains.
    let mut combined: Vec<SpanTok> = Vec::with_capacity(out.len());
    let mut k = 0usize;
    while k < out.len() {
        let t = &out[k];
        if let Tok::Ident(name) = &t.tok {
            let mut path = name.clone();
            let mut j = k + 1;
            let mut touched = false;
            loop {
                if j + 2 < out.len()
                    && out[j].tok == Tok::Punct("[".to_owned())
                    && let Tok::Int(n) = out[j + 1].tok
                    && out[j + 2].tok == Tok::Punct("]".to_owned())
                {
                    path.push('[');
                    path.push_str(&n.to_string());
                    path.push(']');
                    j += 3;
                    touched = true;
                    continue;
                }
                if j + 1 < out.len()
                    && out[j].tok == Tok::Punct(".".to_owned())
                    && let Tok::Ident(next_name) = &out[j + 1].tok
                {
                    path.push('.');
                    path.push_str(next_name);
                    j += 2;
                    touched = true;
                    continue;
                }
                break;
            }
            if touched {
                combined.push(SpanTok {
                    tok: Tok::Path(path),
                    line: t.line,
                    from_hash: false,
                });
                k = j;
                continue;
            }
        }
        combined.push(t.clone());
        k += 1;
    }
    // Tags with the peripheral suffix.
    let mut tags: Vec<SpanTok> = Vec::with_capacity(combined.len());
    let mut k = 0usize;
    while k < combined.len() {
        if let Tok::Ident(name) = &combined[k].tok
            && is_tag_name(name)
        {
            let mut periph = false;
            let mut j = k + 1;
            if j + 1 < combined.len()
                && combined[j].tok == Tok::Punct(":".to_owned())
                && combined[j + 1].tok == Tok::Ident("P".to_owned())
            {
                periph = true;
                j += 2;
            }
            tags.push(SpanTok {
                tok: Tok::Tag {
                    name: name.clone(),
                    periph,
                },
                line: combined[k].line,
                from_hash: false,
            });
            k = j;
            continue;
        }
        tags.push(combined[k].clone());
        k += 1;
    }
    // TIA spells the 254-byte STRING type `String` and the AWL instruction
    // `OPN DI n` as `OPNDI "DBn"`.
    let mut folded: Vec<SpanTok> = Vec::with_capacity(tags.len());
    let mut k = 0usize;
    while k < tags.len() {
        match &tags[k].tok {
            Tok::Path(v) if v == "STRING[254]" && is_type_name_position(folded.last()) => {
                folded.push(SpanTok {
                    tok: Tok::Ident("STRING".to_owned()),
                    line: tags[k].line,
                    from_hash: false,
                });
                k += 1;
                continue;
            }
            Tok::Ident(v)
                if v == "OPN"
                    && tags
                        .get(k + 1)
                        .is_some_and(|t| matches!(&t.tok, Tok::Ident(x) if x == "DI"))
                    && tags
                        .get(k + 2)
                        .is_some_and(|t| matches!(t.tok, Tok::Int(_))) =>
            {
                if let Some(Tok::Int(n)) = tags.get(k + 2).map(|t| &t.tok) {
                    folded.push(SpanTok {
                        tok: Tok::Ident("OPNDI".to_owned()),
                        line: tags[k].line,
                        from_hash: false,
                    });
                    folded.push(SpanTok {
                        tok: Tok::Ident(format!("DB{n}")),
                        line: tags[k].line,
                        from_hash: false,
                    });
                    k += 3;
                    continue;
                }
            }
            _ => {}
        }
        folded.push(tags[k].clone());
        k += 1;
    }
    let mut tags = folded;
    // Standard IEC instruction names and system calls, only as a type name or
    // a call; a variable or member with the same spelling keeps its name.
    for idx in 0..tags.len() {
        let mapped = match &tags[idx].tok {
            Tok::Ident(v) => match v.as_str() {
                "SFB0" => Some("CTU"),
                "SFB1" => Some("CTD"),
                "SFB2" => Some("CTUD"),
                "SFB3" => Some("TP"),
                "SFB4" => Some("TON"),
                "SFB5" => Some("TOF"),
                "SFC30" => Some("ACT_TINT"),
                _ => system_call_tia_name(v),
            },
            _ => None,
        };
        if let Some(new_name) = mapped {
            let prev = previous_code(&tags, idx);
            let next = next_code(&tags, idx);
            if is_type_name_position_tok(prev) || is_call_position(prev, next) {
                tags[idx].tok = Tok::Ident(new_name.to_owned());
            }
        }
    }
    for tok in &mut tags {
        if let Tok::Ident(v) = &mut tok.tok {
            match v.as_str() {
                "DATE_AND_TIME" => *v = "DT".to_owned(),
                "TIME_OF_DAY" => *v = "TOD".to_owned(),
                _ => {}
            }
        }
    }
    // `#RET_VAL` of a FUNCTION is spelled `#<FC>` in TIA only as that
    // function's own result; an explicit RET_VAL or FC-named variable wins.
    let mut fname: Option<String> = None;
    for w in tags.windows(2) {
        if matches!(&w[0].tok, Tok::Ident(v) if v == "FUNCTION")
            && let Tok::Ident(name) = &w[1].tok
        {
            fname = Some(name.clone());
            break;
        }
        if matches!(&w[0].tok, Tok::Ident(v) if v == "FUNCTION_BLOCK") {
            break;
        }
    }
    if let Some(name) = fname {
        let has_ret_val_decl = declares_variable(&tags, "RET_VAL", false);
        let has_fname_decl = declares_variable(&tags, &name, true);
        if !has_ret_val_decl && !has_fname_decl {
            for idx in 0..tags.len() {
                if matches!(&tags[idx].tok, Tok::Ident(v) if v == "RET_VAL") {
                    let next_is_assign = next_code(&tags, idx)
                        .is_some_and(|t| matches!(t, Tok::Punct(p) if p == ":="));
                    let next_is_colon = next_code(&tags, idx)
                        .is_some_and(|t| matches!(t, Tok::Punct(p) if p == ":"));
                    if !next_is_assign && !next_is_colon {
                        tags[idx].tok = Tok::Ident(name.clone());
                    }
                }
            }
        }
    }
    Normalized {
        tokens: tags,
        version,
    }
}

fn previous_code(tokens: &[SpanTok], idx: usize) -> Option<&Tok> {
    tokens[..idx]
        .iter()
        .rev()
        .find(|t| !matches!(t.tok, Tok::Comment(_) | Tok::Pragma(_)))
        .map(|t| &t.tok)
}

fn next_code(tokens: &[SpanTok], idx: usize) -> Option<&Tok> {
    tokens[idx + 1..]
        .iter()
        .find(|t| !matches!(t.tok, Tok::Comment(_) | Tok::Pragma(_)))
        .map(|t| &t.tok)
}

fn is_type_name_position_tok(prev: Option<&Tok>) -> bool {
    match prev {
        Some(Tok::Punct(p)) => p == ":",
        Some(Tok::Ident(v)) => v == "OF" || v == "TO",
        _ => false,
    }
}

fn is_type_name_position(prev: Option<&SpanTok>) -> bool {
    is_type_name_position_tok(prev.map(|t| &t.tok))
}

fn is_call_position(prev: Option<&Tok>, next: Option<&Tok>) -> bool {
    matches!(prev, Some(Tok::Ident(v)) if v == "CALL")
        || matches!(next, Some(Tok::Punct(p)) if p == "(")
}

fn declares_variable(tokens: &[SpanTok], name: &str, skip_function_header: bool) -> bool {
    for idx in 0..tokens.len() {
        if !matches!(&tokens[idx].tok, Tok::Ident(v) if v == name) {
            continue;
        }
        if !next_code(tokens, idx).is_some_and(|t| matches!(t, Tok::Punct(p) if p == ":")) {
            continue;
        }
        if skip_function_header
            && previous_code(tokens, idx).is_some_and(
                |t| matches!(t, Tok::Ident(v) if v == "FUNCTION" || v == "FUNCTION_BLOCK"),
            )
        {
            continue;
        }
        return true;
    }
    false
}

fn peripheral_word(u: &str) -> Option<(char, char)> {
    let bytes = u.as_bytes();
    if bytes.len() == 3
        && bytes[0] == b'P'
        && matches!(bytes[1], b'I' | b'Q')
        && matches!(bytes[2], b'B' | b'W' | b'D')
    {
        Some((bytes[1] as char, bytes[2] as char))
    } else {
        None
    }
}

fn is_tag_name(name: &str) -> bool {
    let up = name.to_ascii_uppercase();
    let Some(rest) = up.strip_prefix("TAG__") else {
        return false;
    };
    !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit())
}

/// Whether two REAL literals are equal in 7 significant digits.
pub(crate) fn round7(value: f64) -> String {
    format!("{value:.6e}")
}

pub(crate) fn token_name(tok: &Tok) -> String {
    match tok {
        Tok::Ident(v) => format!("'{v}'"),
        Tok::Path(v) => format!("path {v}"),
        Tok::Addr(v) => format!("address {v}"),
        Tok::DirectDb {
            db,
            width,
            byte,
            bit,
        } => match bit {
            Some(b) => format!("direct address {db}.DB{width} {byte}.{b}"),
            None => format!("direct address {db}.DB{width} {byte}"),
        },
        Tok::Tag { name, periph } => {
            if *periph {
                format!("automatic tag {name}:P")
            } else {
                format!("automatic tag {name}")
            }
        }
        Tok::Int(v) => format!("{v}"),
        Tok::TypedInt { ty, val } => format!("{ty}#{val}"),
        Tok::Hex { ty, val } => format!("{ty}#16#{val:X}"),
        Tok::Real(v) => format!("{v}"),
        Tok::Time { kind, ms } => format!("{kind}({ms} ms)"),
        Tok::Date(v) => format!("DATE {v}"),
        Tok::Tod(v) => format!("TOD {v}"),
        Tok::DateTime(v) => format!("DT {v}"),
        Tok::Str(v) => format!("string {v}"),
        Tok::Comment(v) => format!("comment {v}"),
        Tok::Pragma(v) => format!("pragma {v}"),
        Tok::Punct(v) => format!("'{v}'"),
        Tok::RawNumber(v) => format!("number {v}"),
    }
}
