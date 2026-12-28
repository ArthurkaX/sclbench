//! A DB source that takes its structure and attributes from the CPU's uploaded DB and the
//! initial values of the project's DB where path and type agree; a member the project lacks
//! starts with the CPU's value (its actual value as a declaration's initial value). A DB whose
//! structure is a UDT has no declarations, only `BEGIN` assignments: the project's values are
//! kept there by assignment path (after `--names-from`) where the path and its decoded type
//! agree.

use sclbench_awl::{parse_declarations, split_source};
use sclbench_mc7::db_match::match_trees;
use sclbench_mc7::layout::{Field, fields, parse_declarations_text};
use std::collections::BTreeMap;

/// Decoded elementary types of a DB's `BEGIN` assignment paths, upper-cased path → type, as
/// the source's text and the DB record agree on them. Empty when the two do not line up: the
/// merge then compares paths only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BeginTypes {
    pub cpu: BTreeMap<String, String>,
    pub project: BTreeMap<String, String>,
}

impl BeginTypes {
    fn same_paths(&self, cpu_key: &str, project_key: &str) -> bool {
        if self.cpu.is_empty() && self.project.is_empty() {
            return true;
        }
        match (self.cpu.get(cpu_key), self.project.get(project_key)) {
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            _ => false,
        }
    }
}

/// The UDT texts each side refers to, by UDT number: the CPU upload's and the project's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UdtMaps {
    pub cpu: BTreeMap<u16, String>,
    pub project: BTreeMap<u16, String>,
}

/// What the merge did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merged {
    /// The source to compile: CPU structure, merged initial values, empty `BEGIN`.
    pub source: String,
    /// CPU members the project lacks or declares with another type: their paths (as the CPU
    /// names them), the values they start with from the CPU.
    pub missing: Vec<String>,
    /// Members whose initial value came from the project.
    pub kept: usize,
    /// Their paths and expected initial values (checked after the write).
    pub kept_values: Vec<(String, Option<String>)>,
    /// Declared members of the written structure that are not in the project
    /// and keep the CPU's positional names (`STAT0`, `STAT0.STAT1`, ...).
    pub positional: usize,
    /// The source lists members of its own (declarations, or `BEGIN` actuals of a UDT DB).
    /// An instance DB has none: its structure comes from its FB, so an empty merge is not a
    /// source to compile, and the block is copied instead (even when `kept == 0`).
    pub has_members: bool,
}

impl Merged {
    /// Whether compiling the merged source is needed. A merge with no member list and no kept
    /// value would only rewrite the CPU block without its structure; copy the block instead.
    /// A global DB with members keeps the merge route even when `kept == 0` (its members from
    /// the CPU keep positional names, marked for the write).
    pub fn uses_merged_source(&self) -> bool {
        self.kept > 0 || self.has_members
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProjectMember {
    ty: String,
    initial: Option<String>,
}

fn compact(ty: &str) -> String {
    ty.chars()
        .filter(|c| !c.is_whitespace() && *c != ';')
        .collect::<String>()
        .to_ascii_uppercase()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim().to_string()
}

/// Merges a CPU DB source (`cpu_source`, from `project stl` on the scratch copy) with the
/// project's (`project_source`, from `project stl` on the project before the write).
pub fn merge_db_source(cpu_source: &str, project_source: &str, types: &BeginTypes) -> Merged {
    merge_db_source_with(cpu_source, project_source, types, &UdtMaps::default())
}

/// [`merge_db_source`] with the UDT texts each side refers to, so a positional layout is matched
/// by address and type.
pub fn merge_db_source_with(
    cpu_source: &str,
    project_source: &str,
    types: &BeginTypes,
    udts: &UdtMaps,
) -> Merged {
    let lines: Vec<&str> = cpu_source.lines().collect();
    let prelude_end = lines
        .iter()
        .position(|l| {
            let u = l.trim().to_ascii_uppercase();
            u == "BEGIN" || u.starts_with("END_DATA_BLOCK")
        })
        .unwrap_or(lines.len());
    if !has_declarations(&lines[..prelude_end]) && is_udt_db(&lines[..prelude_end]) {
        return merge_udt_begin(cpu_source, project_source, types, udts);
    }
    let project = project_members(project_source);
    let actuals = cpu_actuals(cpu_source);
    let cpu_layout = parse_declarations_text(cpu_source)
        .ok()
        .and_then(|p| fields(&p, &udts.cpu).ok());
    let project_layout = parse_declarations_text(project_source)
        .ok()
        .and_then(|p| fields(&p, &udts.project).ok());
    let cpu_positional = cpu_layout
        .as_ref()
        .is_some_and(|fs| fs.iter().any(|f| is_positional_name(&f.name)))
        || positional_members(cpu_source) > 0;
    let matched = if cpu_positional {
        match (&project_layout, &cpu_layout) {
            (Some(old), Some(new)) => Some(match_trees(old, new, &BTreeMap::new())),
            _ => None,
        }
    } else {
        None
    };
    let sure_old: BTreeMap<String, String> = matched
        .as_ref()
        .map(|m| {
            m.sure_pairs
                .iter()
                .map(|(new_path, old_path)| (new_path.to_ascii_uppercase(), old_path.clone()))
                .collect()
        })
        .unwrap_or_default();
    let offer_reason: BTreeMap<String, String> = matched
        .as_ref()
        .map(|m| {
            m.offers
                .iter()
                .filter_map(|o| o.reason.clone().map(|r| (o.var.to_ascii_uppercase(), r)))
                .collect()
        })
        .unwrap_or_default();
    let decl_start = lines[..prelude_end].iter().position(|l| is_decl_start(l));
    let (header, declarations) = match decl_start {
        Some(i) => (&lines[..i], &lines[i..prelude_end]),
        None => (&lines[..prelude_end], &[][..]),
    };
    let mut out: Vec<String> = header.iter().map(|s| (*s).to_string()).collect();
    let mut stack: Vec<String> = Vec::new();
    let mut missing = Vec::new();
    let mut kept = 0;
    let mut kept_values = Vec::new();
    let mut positional = 0;
    let mut has_members = false;
    for line in declarations {
        let trimmed = line.trim();
        let upper = trimmed.to_ascii_uppercase();
        if upper.starts_with("END_STRUCT") || upper == "END_VAR" {
            if !stack.is_empty() {
                stack.pop();
            }
            out.push((*line).to_string());
            continue;
        }
        if upper == "STRUCT" || upper == "STRUCT;" {
            out.push((*line).to_string());
            continue;
        }
        let Some(parsed) = parse_decl_line(line) else {
            out.push((*line).to_string());
            continue;
        };
        has_members = true;
        let path = {
            let mut parts = stack.clone();
            parts.push(parsed.name.clone());
            parts.join(".")
        };
        let key = path.to_ascii_uppercase();
        // the written declaration itself carries the CPU's positional name,
        // whether or not an earlier take wrote the same names into the project
        if is_positional_name(&parsed.name) {
            positional += 1;
        }
        if parsed.is_struct {
            stack.push(parsed.name.clone());
            out.push((*line).to_string());
            continue;
        }
        let ty_key = compact(&parsed.ty);
        let lookup = if cpu_positional && is_positional_name(&parsed.name) {
            sure_old.get(&key).map(|p| p.to_ascii_uppercase())
        } else {
            Some(key.clone())
        };
        let found = lookup.as_ref().and_then(|k| project.get(k));
        let chosen = match found {
            Some(p) if p.ty == ty_key => {
                kept += 1;
                kept_values.push((path.clone(), p.initial.clone()));
                p.initial.clone()
            }
            other => {
                if other.is_some() {
                    missing.push(format!("{path} (type does not match)"));
                } else if let Some(reason) = offer_reason.get(&key) {
                    missing.push(format!("{path} ({reason})"));
                } else {
                    missing.push(path.clone());
                }
                actuals
                    .get(&key)
                    .cloned()
                    .or_else(|| parsed.initial.clone())
            }
        };
        out.push(parsed.line(chosen));
    }
    out.push("BEGIN".to_string());
    out.push("END_DATA_BLOCK".to_string());
    Merged {
        source: out.join("\r\n") + "\r\n",
        missing,
        kept,
        kept_values,
        positional,
        has_members,
    }
}

/// How many declared members of a DB text have the positional names an upload carries.
pub fn positional_members(text: &str) -> usize {
    let parsed = match parse_declarations_text(text) {
        Ok(p) => p,
        Err(_) => return 0,
    };
    fn walk(nodes: &[sclbench_mc7::layout::Node]) -> usize {
        nodes
            .iter()
            .map(|n| usize::from(is_positional_name(&n.name)) + walk(&n.children))
            .sum()
    }
    walk(&parsed.roots)
}

/// A declaration name STEP 7 gives an upload's member (`STAT0`, `IN3`,
/// `TEMP1`); a source's own names are never positional.
fn is_positional_name(name: &str) -> bool {
    ["STAT", "IN", "OUT", "IO", "TEMP"]
        .into_iter()
        .any(|prefix| {
            name.strip_prefix(prefix)
                .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
        })
}

fn is_decl_start(line: &str) -> bool {
    let u = line.trim().to_ascii_uppercase();
    u.starts_with("STRUCT") || u.starts_with("VAR_") || u == "VAR" || u == "VAR ;"
}

fn has_declarations(prelude: &[&str]) -> bool {
    prelude.iter().any(|l| is_decl_start(l))
}

/// The DB is declared from a UDT (` UDT n` in the header before `BEGIN`): its source has no
/// declaration section, the values are the `BEGIN` assignments.
fn is_udt_db(prelude: &[&str]) -> bool {
    prelude.iter().any(|l| {
        let u = l.trim().to_ascii_uppercase();
        u.starts_with("UDT ") && !u.starts_with("UDT ;")
    })
}

fn udt_number(text: &str) -> Option<u16> {
    text.lines().find_map(|l| {
        let t = l.trim();
        let rest = t.strip_prefix("UDT").or_else(|| t.strip_prefix("udt"))?;
        let rest = rest.trim();
        rest.split(|c: char| !c.is_ascii_digit())
            .next()
            .filter(|d| !d.is_empty())
            .and_then(|d| d.parse().ok())
    })
}

/// A BEGIN assignment path as its layout field path: array indexes dropped, upper case.
fn layout_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut depth = 0usize;
    for c in path.chars() {
        match c {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.to_ascii_uppercase()
}

/// The segments of a BEGIN assignment path, split at dots outside array indexes.
fn actual_segments(path: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut depth = 0usize;
    for (i, c) in path.char_indices() {
        match c {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            '.' if depth == 0 => {
                out.push(&path[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&path[start..]);
    out
}

/// The project's BEGIN path for a CPU path from its sure layout match, renaming every path
/// segment and keeping each segment's array indexes as written.
fn remap_actual_path(path: &str, old_layout_path: &str) -> Option<String> {
    let old_segments: Vec<&str> = old_layout_path.split('.').collect();
    let segments = actual_segments(path);
    if segments.len() != old_segments.len() {
        return None;
    }
    let remapped: Vec<String> = segments
        .iter()
        .zip(&old_segments)
        .map(|(segment, old)| {
            let bracket = segment.find('[').unwrap_or(segment.len());
            format!("{old}{}", &segment[bracket..])
        })
        .collect();
    Some(remapped.join("."))
}

/// The `path := value;` assignments of a DB source in order: the paths as written and their
/// values, trimmed.
pub(crate) fn ordered_actuals(source: &str) -> Vec<(String, String)> {
    let split = split_source(source.as_bytes());
    let mut out = Vec::new();
    for unit in &split.units {
        let parsed = parse_declarations(unit, source.as_bytes());
        for (path, value) in &parsed.tree.actuals {
            let p = text(path);
            let v = text(value);
            if !p.is_empty() {
                out.push((p, v));
            }
        }
    }
    out
}

/// A UDT-declared DB: the CPU's structure and header are kept, the `BEGIN` values are the
/// CPU's assignments with each path the project also assigns (and whose decoded type agrees)
/// taking the project's value. Counts as the declaration merge: `kept` members from the
/// project, the rest in `missing` with the CPU's values.
fn merge_udt_begin(
    cpu_source: &str,
    project_source: &str,
    types: &BeginTypes,
    udts: &UdtMaps,
) -> Merged {
    let project: BTreeMap<String, String> = ordered_actuals(project_source)
        .into_iter()
        .map(|(path, value)| (path.to_ascii_uppercase(), value))
        .collect();
    let udt_layout = |text: &str, map: &BTreeMap<u16, String>| -> Option<Vec<Field>> {
        let n = udt_number(text)?;
        let udt = map.get(&n)?;
        let parsed = parse_declarations_text(udt).ok()?;
        fields(&parsed, map).ok()
    };
    let old_layout = udt_layout(project_source, &udts.project);
    let new_layout = udt_layout(cpu_source, &udts.cpu);
    let sure_old: BTreeMap<String, String> = match (&old_layout, &new_layout) {
        (Some(old), Some(new)) => match_trees(old, new, &BTreeMap::new())
            .sure_pairs
            .into_iter()
            .map(|(new_path, old_path)| (new_path.to_ascii_uppercase(), old_path))
            .collect(),
        _ => BTreeMap::new(),
    };
    let lines: Vec<&str> = cpu_source.lines().collect();
    let begin = lines
        .iter()
        .position(|l| l.trim().eq_ignore_ascii_case("BEGIN"))
        .unwrap_or(lines.len());
    let mut out: Vec<String> = lines[..begin].iter().map(|s| (*s).to_string()).collect();
    out.push("BEGIN".to_string());
    let mut missing = Vec::new();
    let mut kept = 0;
    let mut kept_values = Vec::new();
    let actuals = ordered_actuals(cpu_source);
    let has_members = !actuals.is_empty();
    for (path, cpu_value) in actuals {
        let key = path.to_ascii_uppercase();
        let layout_key = layout_path(&path);
        let has_positional = actual_segments(&path)
            .iter()
            .any(|segment| is_positional_name(segment.split('[').next().unwrap_or(segment)));
        let mapped = match sure_old.get(&layout_key) {
            Some(old_path) => remap_actual_path(&path, old_path),
            None if has_positional => None,
            None => Some(path.clone()),
        };
        let project_key = mapped.as_ref().map(|p| p.to_ascii_uppercase());
        let found = project_key
            .as_ref()
            .and_then(|k| project.get(k).map(|v| (k.clone(), v)));
        let chosen = match found {
            Some((pk, value)) if types.same_paths(&key, &pk) => {
                kept += 1;
                kept_values.push((path.clone(), Some(value.clone())));
                value.clone()
            }
            other => {
                if other.is_some() {
                    missing.push(format!("{path} (type does not match)"));
                } else {
                    missing.push(path.clone());
                }
                cpu_value
            }
        };
        out.push(format!("   {path} := {chosen};"));
    }
    out.push("END_DATA_BLOCK".to_string());
    Merged {
        source: out.join("\r\n") + "\r\n",
        missing,
        kept,
        kept_values,
        positional: 0,
        has_members,
    }
}

struct DeclLine {
    indent: String,
    name: String,
    ty: String,
    initial: Option<String>,
    comment: String,
    is_struct: bool,
}

impl DeclLine {
    fn line(&self, initial: Option<String>) -> String {
        let init = initial.map_or_else(String::new, |v| format!(" := {v}"));
        format!(
            "{}{} : {}{} ;{}",
            self.indent, self.name, self.ty, init, self.comment
        )
    }
}

/// One declaration line `name : type [:= initial] ; // comment`.
fn parse_decl_line(line: &str) -> Option<DeclLine> {
    let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
    let rest = line.trim();
    let (code, comment) = match rest.find("//") {
        Some(at) => (&rest[..at], rest[at..].to_string()),
        None => (rest, String::new()),
    };
    let code = code.trim().trim_end_matches(';').trim();
    let colon = code.find(':')?;
    let name = code[..colon].trim().to_string();
    if name.is_empty() || name.contains('{') {
        return None;
    }
    let rhs = code[colon + 1..].trim();
    let (ty, initial) = match rhs.find(":=") {
        Some(at) => (
            rhs[..at].trim().to_string(),
            Some(rhs[at + 2..].trim().to_string()),
        ),
        None => (rhs.to_string(), None),
    };
    if ty.is_empty() {
        return None;
    }
    let is_struct =
        ty.eq_ignore_ascii_case("STRUCT") || (ty.to_ascii_uppercase().contains(" OF STRUCT"));
    Some(DeclLine {
        indent,
        name,
        ty,
        initial: initial.filter(|v| !v.is_empty()),
        comment,
        is_struct,
    })
}

fn project_members(source: &str) -> BTreeMap<String, ProjectMember> {
    let split = split_source(source.as_bytes());
    let mut out = BTreeMap::new();
    for unit in &split.units {
        let parsed = parse_declarations(unit, source.as_bytes());
        for section in &parsed.tree.sections {
            collect(&section.declarations, "", &mut out);
        }
    }
    out
}

fn collect(decls: &[sclbench_awl::Decl], prefix: &str, out: &mut BTreeMap<String, ProjectMember>) {
    for d in decls {
        let name = text(&d.name);
        if name.is_empty() || name.contains(' ') {
            continue;
        }
        let path = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}.{name}")
        };
        let key = path.to_ascii_uppercase();
        let initial = d
            .initial
            .as_ref()
            .map(|b| text(b))
            .filter(|v| !v.is_empty());
        out.insert(
            key,
            ProjectMember {
                ty: compact(&String::from_utf8_lossy(&d.ty)),
                initial,
            },
        );
        if !d.children.is_empty() {
            collect(&d.children, &path, out);
        }
    }
}

fn cpu_actuals(source: &str) -> BTreeMap<String, String> {
    let split = split_source(source.as_bytes());
    let mut out = BTreeMap::new();
    for unit in &split.units {
        let parsed = parse_declarations(unit, source.as_bytes());
        for (path, value) in &parsed.tree.actuals {
            let p = text(path);
            let v = text(value);
            if !p.is_empty() && !v.is_empty() {
                out.insert(p.to_ascii_uppercase(), v);
            }
        }
    }
    out
}

/// Checks the initial values the merge kept are still in `after_source` (the written DB decoded
/// again): same paths, values equal after trimming and case folding.
pub fn check_kept(expected: &[(String, Option<String>)], after_source: &str) -> Result<(), String> {
    let after = project_members(after_source);
    let actuals: BTreeMap<String, String> = ordered_actuals(after_source)
        .into_iter()
        .map(|(path, value)| (path.to_ascii_uppercase(), value))
        .collect();
    for (path, want) in expected {
        let key = path.to_ascii_uppercase();
        let got = match after.get(&key) {
            Some(member) => member.initial.clone(),
            None => match actuals.get(&key) {
                Some(value) => Some(value.clone()),
                None => return Err(format!("member {path} is gone")),
            },
        };
        if !same_value(want.as_deref(), got.as_deref()) {
            return Err(format!("member {path} has {:?}, expected {:?}", got, want));
        }
    }
    Ok(())
}

fn same_value(a: Option<&str>, b: Option<&str>) -> bool {
    let norm = |v: Option<&str>| {
        v.map(|s| {
            s.chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>()
                .to_ascii_lowercase()
        })
    };
    norm(a) == norm(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CPU: &str = "DATA_BLOCK DB 15\r\nTITLE =\r\nVERSION : 0.1\r\n\r\n  STRUCT \t\r\n   a : INT ;\t\r\n   b : BOOL ;\t\r\n   c : INT ;\t\r\n  END_STRUCT ;\t\r\nBEGIN\r\n   a := 1;\r\n   b := FALSE;\r\n   c := 42;\r\nEND_DATA_BLOCK\r\n";
    const PROJECT: &str = "DATA_BLOCK DB 15\nTITLE =\nVERSION : 0.1\n\n  STRUCT\n   a : INT := 5;\n   b : INT := 9;\n  END_STRUCT ;\nBEGIN\n   a := 1;\nEND_DATA_BLOCK\n";

    #[test]
    fn matching_paths_and_types_keep_project_startups_others_take_the_cpu() {
        let m = merge_db_source(CPU, PROJECT, &BeginTypes::default());
        assert!(m.source.contains("a : INT := 5 ;"), "{}", m.source);
        assert!(m.source.contains("b : BOOL := FALSE ;"), "{}", m.source);
        assert!(m.source.contains("c : INT := 42 ;"), "{}", m.source);
        assert_eq!(m.missing, ["b (type does not match)", "c"]);
        assert_eq!(m.kept, 1);
        assert!(m.source.trim_end().ends_with("BEGIN\r\nEND_DATA_BLOCK"));
        assert!(!m.source.contains("a := 1;"));
    }

    #[test]
    fn nested_structs_match_by_their_path() {
        let cpu = "DATA_BLOCK DB 2\r\n  STRUCT \t\r\n   cfg : STRUCT \t\r\n    gain : REAL ;\r\n    on : BOOL ;\r\n   END_STRUCT ;\t\r\n  END_STRUCT ;\t\r\nBEGIN\r\n   cfg.gain := 2.0;\r\n   cfg.on := TRUE;\r\nEND_DATA_BLOCK\r\n";
        let project = "DATA_BLOCK DB 2\nSTRUCT\n cfg : STRUCT\n  gain : REAL := 1.5;\n  on : BOOL;\n END_STRUCT ;\nEND_STRUCT ;\nEND_DATA_BLOCK\n";
        let m = merge_db_source(cpu, project, &BeginTypes::default());
        assert!(m.source.contains("gain : REAL := 1.5 ;"), "{}", m.source);
        assert!(m.source.contains("on : BOOL ;"), "{}", m.source);
        assert_eq!(m.kept, 2);
        assert!(m.missing.is_empty());
    }

    #[test]
    fn a_source_without_declarations_is_compiled_as_it_is_with_an_empty_begin() {
        let cpu = "DATA_BLOCK DB 126\nTITLE =\nVERSION : 0.0\n FB 114\nBEGIN\n   IN0 := W#16#420;\nEND_DATA_BLOCK\n";
        let m = merge_db_source(cpu, "", &BeginTypes::default());
        assert_eq!(
            m.source,
            "DATA_BLOCK DB 126\r\nTITLE =\r\nVERSION : 0.0\r\n FB 114\r\nBEGIN\r\nEND_DATA_BLOCK\r\n"
        );
        assert!(m.missing.is_empty());
        assert!(!m.has_members);
        assert!(
            !m.uses_merged_source(),
            "an instance DB has no member list to merge"
        );
    }

    /// A global DB with members from the CPU keeps the merge route even when none matches the
    /// project (`kept == 0`): its positional names must be marked. Only a source without a
    /// member list (an instance DB) copies instead of merging.
    #[test]
    fn a_global_db_with_no_kept_values_still_merges_its_cpu_members() {
        let cpu = "DATA_BLOCK DB 15\r\n  STRUCT \t\r\n   STAT0 : INT ;\r\n   STAT1 : BOOL ;\r\n  END_STRUCT ;\t\r\nBEGIN\r\nEND_DATA_BLOCK\r\n";
        let project =
            "DATA_BLOCK DB 15\nSTRUCT\n older : DINT := 5;\nEND_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n";
        let m = merge_db_source(cpu, project, &BeginTypes::default());
        assert_eq!(m.kept, 0);
        assert_eq!(m.missing, ["STAT0", "STAT1"]);
        assert_eq!(m.positional, 2);
        assert!(m.has_members);
        assert!(m.uses_merged_source());
        assert!(m.source.contains("STAT0 : INT"), "{}", m.source);
        assert!(m.source.contains("STAT1 : BOOL"), "{}", m.source);
    }

    /// A DB whose structure is a UDT has no declarations: the CPU's `UDT n` header is kept
    /// and the `BEGIN` assignments take the project's values for matching paths (and equal
    /// types); paths the project lacks keep the CPU's value and are counted as from the CPU.
    #[test]
    fn a_udt_db_merges_begin_paths_by_path_and_type() {
        let cpu = "DATA_BLOCK DB 100\r\nTITLE =\r\nVERSION : 0.0\r\n\r\n UDT 1001\r\nBEGIN\r\n   ECS := 1;\r\n   LIC := 2;\r\n   NEW := 3;\r\nEND_DATA_BLOCK\r\n";
        let project = "DATA_BLOCK DB 100\nTITLE =\nVERSION : 0.0\n\n UDT 1001\nBEGIN\n   ECS := 10;\n   LIC := W#16#20;\n   GONE := 99;\nEND_DATA_BLOCK\n";
        let mut types = BeginTypes::default();
        for (path, ty) in [("ECS", "Int"), ("LIC", "Int"), ("NEW", "Int")] {
            types.cpu.insert(path.into(), ty.into());
        }
        for (path, ty) in [("ECS", "Int"), ("LIC", "DInt"), ("GONE", "Int")] {
            types.project.insert(path.into(), ty.into());
        }
        let m = merge_db_source(cpu, project, &types);
        assert!(m.source.contains(" UDT 1001\r\nBEGIN\r\n"), "{}", m.source);
        assert!(m.source.contains("   ECS := 10;"), "{}", m.source);
        assert!(m.source.contains("   LIC := 2;"), "{}", m.source);
        assert!(m.source.contains("   NEW := 3;"), "{}", m.source);
        assert!(!m.source.contains("GONE"), "{}", m.source);
        assert_eq!(m.kept, 1);
        assert_eq!(m.kept_values, [("ECS".to_string(), Some("10".to_string()))]);
        assert_eq!(m.missing, ["LIC (type does not match)", "NEW"]);
        assert!(m.source.trim_end().ends_with("END_DATA_BLOCK"));

        // without decoded types only the path decides
        let m = merge_db_source(cpu, project, &BeginTypes::default());
        assert!(m.source.contains("   ECS := 10;"), "{}", m.source);
        assert!(m.source.contains("   LIC := W#16#20;"), "{}", m.source);
        assert_eq!(m.kept, 2);
        assert_eq!(m.missing, ["NEW"]);

        // check_kept reads the BEGIN values of a UDT DB too
        assert!(check_kept(&m.kept_values, &m.source).is_ok());
        let wrong = m.source.replace("ECS := 10;", "ECS := 11;");
        assert!(
            check_kept(&m.kept_values, &wrong)
                .unwrap_err()
                .contains("member ECS has Some(\"11\")")
        );
        let gone = m.source.replace("   ECS := 10;\r\n", "");
        assert!(
            check_kept(&m.kept_values, &gone)
                .unwrap_err()
                .contains("member ECS is gone")
        );
    }

    /// A CPU layout the project did not have: its `STATn` declarations are
    /// counted for the positional-name warning, named declarations are not,
    /// and an earlier take's `STAT` names in the project do not hide them.
    #[test]
    fn cpu_positional_declarations_are_counted() {
        let cpu = "DATA_BLOCK DB 9\r\n  STRUCT \t\r\n   STAT0 : STRUCT \t\r\n    STAT1 : BOOL ;\r\n   END_STRUCT ;\t\r\n   STAT2 : INT ;\r\n   named : INT ;\r\n  END_STRUCT ;\t\r\nBEGIN\r\n   STAT0.STAT1 := TRUE;\r\n   STAT2 := 1;\r\n   named := 2;\r\nEND_DATA_BLOCK\r\n";
        let m = merge_db_source(cpu, "", &BeginTypes::default());
        assert_eq!(m.positional, 3);
        let project = "DATA_BLOCK DB 9\nSTRUCT\n STAT0 : STRUCT\n  STAT1 : BOOL;\n END_STRUCT ;\n STAT2 : INT;\n named : INT;\nEND_STRUCT ;\nEND_DATA_BLOCK\n";
        let m = merge_db_source(cpu, project, &BeginTypes::default());
        assert_eq!(m.positional, 3);
        assert_eq!(m.kept, 3);
        let named = "DATA_BLOCK DB 9\r\n  STRUCT \t\r\n   header : INT ;\r\n   count : BOOL ;\r\n  END_STRUCT ;\t\r\nBEGIN\r\nEND_DATA_BLOCK\r\n";
        assert_eq!(
            merge_db_source(named, "", &BeginTypes::default()).positional,
            0
        );
    }

    #[test]
    fn kept_values_are_checked_after_the_write() {
        let m = merge_db_source(CPU, PROJECT, &BeginTypes::default());
        let after = "DATA_BLOCK DB 15\nSTRUCT\n a : INT := 5;\n b : BOOL := FALSE;\n c : INT := 42;\nEND_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n";
        assert!(check_kept(&m.kept_values, after).is_ok());
        let wrong = after.replace("a : INT := 5", "a : INT := 6");
        assert!(
            check_kept(&m.kept_values, &wrong)
                .unwrap_err()
                .contains("member a")
        );
        let gone = after.replace(" a : INT := 5;\n", "");
        assert!(
            check_kept(&m.kept_values, &gone)
                .unwrap_err()
                .contains("is gone")
        );
    }

    #[test]
    fn positional_members_counts_the_uploads_declaration_names() {
        let text = "DATA_BLOCK DB 1\n  STRUCT\n    STAT0 : INT ;\n    STAT1 : REAL ;\n  END_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n";
        assert_eq!(positional_members(text), 2);
        let named =
            "DATA_BLOCK DB 1\n  STRUCT\n    a : INT ;\n  END_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n";
        assert_eq!(positional_members(named), 0);
    }

    #[test]
    fn a_positional_prefix_keeps_project_values_and_an_added_middle_member_keeps_none() {
        let project = "DATA_BLOCK DB 113\nTITLE =\nVERSION : 0.1\n\n  STRUCT\n   a : INT := 10;\n   b : REAL := 2.5;\n   c : BOOL := TRUE;\n  END_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n";
        let added_end = "DATA_BLOCK DB 113\r\nTITLE =\r\nVERSION : 0.1\r\n\r\n  STRUCT\r\n   STAT0 : INT ;\r\n   STAT1 : REAL ;\r\n   STAT2 : BOOL ;\r\n   STAT3 : DINT ;\r\n  END_STRUCT ;\r\nBEGIN\r\nEND_DATA_BLOCK\r\n";
        let m = merge_db_source(added_end, project, &BeginTypes::default());
        assert_eq!(m.kept, 3, "{:?}", m.missing);
        assert_eq!(m.missing, ["STAT3"]);
        assert!(m.source.contains("STAT0 : INT := 10 ;"), "{}", m.source);
        assert!(m.source.contains("STAT1 : REAL := 2.5 ;"), "{}", m.source);
        assert!(m.source.contains("STAT2 : BOOL := TRUE ;"), "{}", m.source);

        let added_middle = "DATA_BLOCK DB 113\r\nTITLE =\r\nVERSION : 0.1\r\n\r\n  STRUCT\r\n   STAT0 : INT ;\r\n   STAT1 : INT ;\r\n   STAT2 : INT ;\r\n   STAT3 : REAL ;\r\n   STAT4 : BOOL ;\r\n  END_STRUCT ;\r\nBEGIN\r\nEND_DATA_BLOCK\r\n";
        let project2 = "DATA_BLOCK DB 113\nTITLE =\nVERSION : 0.1\n\n  STRUCT\n   a : INT := 10;\n   b : REAL := 2.5;\n   c : BOOL := TRUE;\n  END_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n";
        let m = merge_db_source(added_middle, project2, &BeginTypes::default());
        assert_eq!(
            m.kept, 0,
            "a middle insert must not shift values: {}\n{:?}",
            m.source, m.missing
        );
        assert!(!m.source.contains(":= 10"), "{}", m.source);
        assert!(!m.source.contains(":= 2.5"), "{}", m.source);
        assert!(!m.source.contains(":= TRUE"), "{}", m.source);
    }

    fn udt_maps(cpu_udt: &str, project_udt: &str) -> UdtMaps {
        UdtMaps {
            cpu: BTreeMap::from([(1001, cpu_udt.to_string())]),
            project: BTreeMap::from([(1001, project_udt.to_string())]),
        }
    }

    #[test]
    fn a_udt_begin_path_maps_every_segment_of_a_nested_struct() {
        let cpu_udt = "TYPE UDT 1001\r\nVERSION : 0.1\r\nSTRUCT\r\n STAT0 : STRUCT\r\n  STAT1 : INT ;\r\n  STAT2 : REAL ;\r\n END_STRUCT ;\r\nEND_STRUCT ;\r\nEND_TYPE\r\n";
        let project_udt = "TYPE UDT 1001\nVERSION : 0.1\nSTRUCT\n outer : STRUCT\n  a : INT ;\n  b : REAL ;\n END_STRUCT ;\nEND_STRUCT ;\nEND_TYPE\n";
        let cpu = "DATA_BLOCK DB 100\r\nTITLE =\r\nVERSION : 0.0\r\n\r\n UDT 1001\r\nBEGIN\r\n   STAT0.STAT1 := 1;\r\n   STAT0.STAT2 := 2.0;\r\nEND_DATA_BLOCK\r\n";
        let project = "DATA_BLOCK DB 100\nTITLE =\nVERSION : 0.0\n\n UDT 1001\nBEGIN\n   outer.a := 10;\n   outer.b := 20.0;\nEND_DATA_BLOCK\n";
        let maps = udt_maps(cpu_udt, project_udt);
        let m = merge_db_source_with(cpu, project, &BeginTypes::default(), &maps);
        assert_eq!(m.kept, 2, "{} {:?}", m.source, m.missing);
        assert!(m.missing.is_empty(), "{:?}", m.missing);
        assert!(m.source.contains("   STAT0.STAT1 := 10;"), "{}", m.source);
        assert!(m.source.contains("   STAT0.STAT2 := 20.0;"), "{}", m.source);

        let mut types = BeginTypes::default();
        types.cpu.insert("STAT0.STAT1".into(), "Int".into());
        types.cpu.insert("STAT0.STAT2".into(), "Real".into());
        types.project.insert("OUTER.A".into(), "DInt".into());
        types.project.insert("OUTER.B".into(), "Real".into());
        let m = merge_db_source_with(cpu, project, &types, &maps);
        assert_eq!(m.kept, 1, "{} {:?}", m.source, m.missing);
        assert!(
            m.missing
                .contains(&"STAT0.STAT1 (type does not match)".into()),
            "{:?}",
            m.missing
        );
        assert!(m.source.contains("   STAT0.STAT1 := 1;"), "{}", m.source);
        assert!(m.source.contains("   STAT0.STAT2 := 20.0;"), "{}", m.source);
    }

    #[test]
    fn a_udt_begin_path_maps_an_array_of_struct_keeping_each_segments_indexes() {
        let cpu_udt = "TYPE UDT 1001\r\nVERSION : 0.1\r\nSTRUCT\r\n STAT0 : ARRAY [0 .. 1] OF STRUCT\r\n  STAT1 : INT ;\r\n END_STRUCT ;\r\nEND_STRUCT ;\r\nEND_TYPE\r\n";
        let project_udt = "TYPE UDT 1001\nVERSION : 0.1\nSTRUCT\n rows : ARRAY [0 .. 1] OF STRUCT\n  value : INT ;\n END_STRUCT ;\nEND_STRUCT ;\nEND_TYPE\n";
        let cpu = "DATA_BLOCK DB 100\r\nTITLE =\r\nVERSION : 0.0\r\n\r\n UDT 1001\r\nBEGIN\r\n   STAT0[0].STAT1 := 1;\r\n   STAT0[1].STAT1 := 2;\r\nEND_DATA_BLOCK\r\n";
        let project = "DATA_BLOCK DB 100\nTITLE =\nVERSION : 0.0\n\n UDT 1001\nBEGIN\n   rows[0].value := 10;\n   rows[1].value := 20;\nEND_DATA_BLOCK\n";
        let m = merge_db_source_with(
            cpu,
            project,
            &BeginTypes::default(),
            &udt_maps(cpu_udt, project_udt),
        );
        assert_eq!(m.kept, 2, "{} {:?}", m.source, m.missing);
        assert!(m.missing.is_empty(), "{:?}", m.missing);
        assert!(
            m.source.contains("   STAT0[0].STAT1 := 10;"),
            "{}",
            m.source
        );
        assert!(
            m.source.contains("   STAT0[1].STAT1 := 20;"),
            "{}",
            m.source
        );
    }

    #[test]
    fn an_unsure_udt_parent_keeps_no_begin_value() {
        let cpu_udt = "TYPE UDT 1001\r\nVERSION : 0.1\r\nSTRUCT\r\n STAT0 : WORD ;\r\n STAT1 : STRUCT\r\n  STAT2 : INT ;\r\n END_STRUCT ;\r\nEND_STRUCT ;\r\nEND_TYPE\r\n";
        let project_udt = "TYPE UDT 1001\nVERSION : 0.1\nSTRUCT\n a : INT ;\n outer : STRUCT\n  x : INT ;\n END_STRUCT ;\nEND_STRUCT ;\nEND_TYPE\n";
        let cpu = "DATA_BLOCK DB 100\r\nTITLE =\r\nVERSION : 0.0\r\n\r\n UDT 1001\r\nBEGIN\r\n   STAT1.STAT2 := 5;\r\nEND_DATA_BLOCK\r\n";
        let project = "DATA_BLOCK DB 100\nTITLE =\nVERSION : 0.0\n\n UDT 1001\nBEGIN\n   outer.x := 50;\nEND_DATA_BLOCK\n";
        let m = merge_db_source_with(
            cpu,
            project,
            &BeginTypes::default(),
            &udt_maps(cpu_udt, project_udt),
        );
        assert_eq!(m.kept, 0, "{} {:?}", m.source, m.missing);
        assert_eq!(m.missing, ["STAT1.STAT2"]);
        assert!(m.source.contains("   STAT1.STAT2 := 5;"), "{}", m.source);
        assert!(!m.source.contains(":= 50"), "{}", m.source);
    }
}
