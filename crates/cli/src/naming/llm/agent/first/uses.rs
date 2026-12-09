//! The lines of the export folder's block files that touch a name: a DB member (`DB5.Member`,
//! also under the DB's symbol in quotes) or a symbol address (`M110.1`, `M 110.1`). They are the
//! evidence a model otherwise collects by opening every writer and reader one file at a time.

use std::path::Path;

/// One line of code that names a key.
pub struct Hit {
    pub block: String,
    pub line: usize,
    pub write: bool,
    pub text: String,
}

/// What to look for: a label for the output and the spellings that mean it in code.
pub struct Key {
    pub label: String,
    pub pattern: Pattern,
}

/// How a key is matched in code.
pub enum Pattern {
    /// Whole-name matches for any of these spellings (symbol addresses or top-level DB members).
    Exact(Vec<String>),
    /// A nested DB member: any DB root spelling followed by `parents` `.ident[...]` segments,
    /// then `.leaf`.
    Nested {
        roots: Vec<String>,
        parents: usize,
        leaf: String,
    },
}

impl Key {
    pub fn exact(label: String, needles: Vec<String>) -> Self {
        Self {
            label,
            pattern: Pattern::Exact(needles),
        }
    }

    pub fn nested(label: String, roots: Vec<String>, parents: usize, leaf: String) -> Self {
        Self {
            label,
            pattern: Pattern::Nested {
                roots,
                parents,
                leaf,
            },
        }
    }
}

/// The longest code line kept in a hit.
const TEXT_CHARS: usize = 150;

fn is_ident(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric() || c == '_')
}

fn whole_before(code: &str, at: usize) -> bool {
    let before = code[..at].chars().next_back();
    !is_ident(before) && before != Some('.')
}

fn whole_after(code: &str, end: usize) -> bool {
    let mut after = code[end..].chars();
    let next = after.next();
    // `M1.0` must not match inside `M1.05`'s address or `DB5.A` inside `DB5.AB`
    let decimal = next == Some('.') && after.next().is_some_and(|c| c.is_ascii_digit());
    !is_ident(next) && !decimal
}

/// The occurrences of `needle` in `code` that are whole names (not a prefix of a longer one);
/// each is the byte offset of the first character after the match.
fn ends_of(code: &str, needle: &str) -> Vec<usize> {
    let mut ends = Vec::new();
    for (at, _) in code.match_indices(needle) {
        let end = at + needle.len();
        if whole_before(code, at) && whole_after(code, end) {
            ends.push(end);
        }
    }
    ends
}

/// Skips one balanced `[...]` group at the start of `s`.
fn skip_brackets(s: &str) -> Option<&str> {
    if !s.starts_with('[') {
        return None;
    }
    let mut depth = 0;
    let close = s.char_indices().find(|&(_, c)| {
        depth += i32::from(c == '[') - i32::from(c == ']');
        depth == 0
    })?;
    Some(&s[close.0 + 1..])
}

/// Skips `.ident` followed by any `[...]` index groups.
fn skip_parent(s: &str) -> Option<&str> {
    let rest = s.strip_prefix('.')?;
    let ident_len = rest
        .char_indices()
        .find(|&(_, c)| !is_ident(Some(c)))
        .map_or(rest.len(), |(i, _)| i);
    if ident_len == 0 {
        return None;
    }
    let mut rest = &rest[ident_len..];
    while rest.starts_with('[') {
        rest = skip_brackets(rest)?;
    }
    Some(rest)
}

/// The occurrences of a nested DB member (`root.p1.p2.leaf`, with optional `[...]` on parents)
/// as byte offsets of the first character after `leaf`.
fn nested_ends(code: &str, roots: &[String], parents: usize, leaf: &str) -> Vec<usize> {
    if !code.contains(leaf) {
        return Vec::new();
    }
    let mut ends = Vec::new();
    for root in roots {
        for (at, _) in code.match_indices(root.as_str()) {
            if !whole_before(code, at) {
                continue;
            }
            let mut rest = &code[at + root.len()..];
            let Some(after_parents) = (0..parents).try_fold(rest, |s, _| skip_parent(s)) else {
                continue;
            };
            rest = after_parents;
            let Some(after_leaf) = rest.strip_prefix('.').and_then(|s| s.strip_prefix(leaf)) else {
                continue;
            };
            let end = code.len() - after_leaf.len();
            if whole_after(code, end) {
                ends.push(end);
            }
        }
    }
    ends
}

/// An SCL assignment target: the name, an optional index, then `:=`.
fn assigned_scl(rest: &str) -> bool {
    let mut rest = rest.trim_start();
    while let Some(after) = skip_brackets(rest) {
        rest = after.trim_start();
    }
    rest.starts_with(":=")
}

/// STL stores into an operand with `T`, sets and resets it with `S` and `R`, `=` assigns the RLO.
fn stl_write(code: &str) -> bool {
    matches!(code.split_whitespace().next(), Some("T" | "S" | "R" | "="))
}

/// The hit of one line for one key, if the line names it.
fn line_hit(code: &str, key: &Key, stl: bool) -> Option<bool> {
    let mut found = false;
    let mut write = false;
    let mut record = |ends: Vec<usize>| {
        for end in ends {
            found = true;
            write |= if stl {
                stl_write(code)
            } else {
                assigned_scl(&code[end..])
            };
        }
    };
    match &key.pattern {
        Pattern::Exact(needles) => {
            for needle in needles {
                record(ends_of(code, needle));
            }
        }
        Pattern::Nested {
            roots,
            parents,
            leaf,
        } => {
            record(nested_ends(code, roots, *parents, leaf));
        }
    }
    found.then_some(write)
}

/// The hits of each key in the block files of `dir/blocks` (a block in order of its name, a hit
/// per line). A comment is not code: it is cut off before looking.
pub fn scan(dir: &Path, keys: &[Key]) -> Vec<Vec<Hit>> {
    let mut hits: Vec<Vec<Hit>> = keys.iter().map(|_| Vec::new()).collect();
    let mut files: Vec<_> = std::fs::read_dir(dir.join("blocks"))
        .map(|d| d.filter_map(Result::ok).map(|e| e.path()).collect())
        .unwrap_or_default();
    files.sort();
    for path in files {
        let stl = path.extension().is_some_and(|e| e == "awl");
        let (Some(block), Ok(text)) = (
            path.file_stem().and_then(|s| s.to_str()),
            std::fs::read_to_string(&path),
        ) else {
            continue;
        };
        for (n, line) in text.lines().enumerate() {
            let code = sclbench_mc7::split_comment(line).0;
            for (key, list) in keys.iter().zip(&mut hits) {
                if let Some(write) = line_hit(code, key, stl) {
                    let shown: String = line.trim().chars().take(TEXT_CHARS).collect();
                    list.push(Hit {
                        block: block.to_owned(),
                        line: n + 1,
                        write,
                        text: shown,
                    });
                }
            }
        }
    }
    hits
}

/// Alternates two lists, the first one first.
fn interleave<'a>(a: Vec<&'a Hit>, b: Vec<&'a Hit>) -> Vec<&'a Hit> {
    let (mut a, mut b) = (a.into_iter(), b.into_iter());
    let mut out = Vec::new();
    loop {
        let (x, y) = (a.next(), b.next());
        if x.is_none() && y.is_none() {
            return out;
        }
        out.extend(x.into_iter().chain(y));
    }
}

/// At most `cap` hits: writers and readers by turns, the first line of each block before a second
/// of the same block, shown in the order write, block, line.
pub fn pick(hits: &[Hit], cap: usize) -> Vec<&Hit> {
    let (mut first, mut rest) = ([Vec::new(), Vec::new()], [Vec::new(), Vec::new()]);
    let mut seen: Vec<(bool, &str)> = Vec::new();
    for h in hits {
        let class = usize::from(!h.write);
        if seen.contains(&(h.write, h.block.as_str())) {
            rest[class].push(h);
        } else {
            seen.push((h.write, &h.block));
            first[class].push(h);
        }
    }
    let [fw, fr] = first;
    let [rw, rr] = rest;
    let mut chosen = interleave(fw, fr);
    chosen.extend(interleave(rw, rr));
    chosen.truncate(cap);
    chosen.sort_by_key(|h| (!h.write, h.block.as_str(), h.line));
    chosen
}

/// One key's lines: `W FC5:12  text`, and how many more there are.
fn render_key(label: &str, hits: &[Hit], cap: usize, grep: &str) -> String {
    let mut out = format!("{label}\n");
    for h in pick(hits, cap) {
        let mark = if h.write { 'W' } else { 'R' };
        out += &format!("  {mark} {}:{}  {}\n", h.block, h.line, h.text);
    }
    if hits.len() > cap {
        out += &format!("  (+{} more lines: {grep})\n", hits.len() - cap);
    }
    out
}

/// The keys with hits as sections of at most `cap` lines each, as many as fit in `budget`
/// characters; the keys left out are named with a hint to grep for them. `grep` makes the
/// command for one label. Keys without a hit are returned apart.
pub struct Rendered {
    pub text: String,
    pub unseen: Vec<String>,
    pub none: Vec<String>,
}

pub fn render(
    keys: &[Key],
    hits: &[Vec<Hit>],
    cap: usize,
    budget: usize,
    grep: &dyn Fn(&str) -> String,
) -> Rendered {
    let mut out = Rendered {
        text: String::new(),
        unseen: Vec::new(),
        none: Vec::new(),
    };
    for (key, list) in keys.iter().zip(hits) {
        if list.is_empty() {
            out.none.push(key.label.clone());
            continue;
        }
        let part = render_key(&key.label, list, cap, &grep(&key.label));
        let full = out.text.chars().count() + part.chars().count() > budget;
        if full || !out.unseen.is_empty() {
            out.unseen.push(key.label.clone());
        } else {
            out.text += &part;
        }
    }
    out
}
