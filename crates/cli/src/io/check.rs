//! `sclbench io check`: the IO list against what the code uses. An IO the
//! code uses that the list lacks (and, unless the project's table names it,
//! that has no name) is a missing material; an entry of the list no code
//! uses is a spare channel or a wrong address. Addresses are compared by the
//! bytes they cover (`IB 0` in code is `I 0.3` in a list) or by the
//! peripheral area (`PIW 256` is `IW 256`), naming the rule that matched.

use super::{
    EARLIER_NOTE, Stored,
    address::{IO_AREAS, MatchRule, Span},
    stored,
};
use crate::{
    exit::Failure,
    naming,
    project::{
        globals::{SYMBOLS, Symbol, program_symbols, symbols},
        names::Names,
        variables::scope,
    },
};
use sclbench_db::{NameRow, NameSource, NameStatus};
use std::{collections::BTreeMap, path::Path};

/// One entry of the lists, the last list giving an address winning.
struct Entry {
    key: String,
    span: Span,
    tag: String,
    comment: String,
    device: String,
    sheet: String,
    from: String,
}

/// The entries of `lists` that name an address, by key.
fn entries(lists: &[Stored]) -> Vec<Entry> {
    let mut by_key = BTreeMap::new();
    for stored in lists {
        for row in &stored.parsed.rows {
            let Some(span) = Span::of(&row.key) else {
                continue;
            };
            by_key.insert(
                row.key.clone(),
                Entry {
                    key: row.key.clone(),
                    span,
                    tag: row.tag.clone(),
                    comment: row.comment.clone(),
                    device: row.device.clone(),
                    sheet: row.sheet.clone(),
                    from: format!("{}:{}", stored.file, row.line),
                },
            );
        }
    }
    by_key.into_values().collect()
}

/// One code address matched to one list entry by a rule.
struct Matched<'a> {
    symbol: &'a Symbol,
    entry: &'a Entry,
    rule: MatchRule,
}

/// What the code and the lists say about the same IO.
struct Comparison<'a> {
    /// IO the code uses, the lists do not name.
    code_only: Vec<&'a Symbol>,
    /// Entries of the lists no code uses.
    list_only: Vec<&'a Entry>,
    /// Every pair of code address and list entry that matched, with its rule.
    matches: Vec<Matched<'a>>,
    /// IO addresses the code uses in the areas compared.
    used: usize,
}

fn compare<'a>(symbols: &'a [Symbol], entries: &'a [Entry]) -> Comparison<'a> {
    let areas: Vec<&str> = IO_AREAS
        .iter()
        .copied()
        .chain(entries.iter().map(|e| e.span.area()))
        .collect();
    let used: Vec<(&Symbol, Span)> = symbols
        .iter()
        .filter(|s| !s.users.is_empty())
        .filter_map(|s| Some((s, Span::of(&s.variable.var)?)))
        .filter(|(_, span)| areas.contains(&span.area()))
        .collect();
    let mut matches = Vec::new();
    for (symbol, span) in &used {
        for entry in entries {
            if let Some(rule) = span.matched(&entry.span) {
                matches.push(Matched {
                    symbol,
                    entry,
                    rule,
                });
            }
        }
    }
    Comparison {
        code_only: used
            .iter()
            .filter(|(s, _)| !matches.iter().any(|m| std::ptr::eq(m.symbol, *s)))
            .map(|(s, _)| *s)
            .collect(),
        list_only: entries
            .iter()
            .filter(|e| !matches.iter().any(|m| std::ptr::eq(m.entry, *e)))
            .collect(),
        matches,
        used: used.len(),
    }
}

fn rule_count(found: &Comparison<'_>, rule: MatchRule) -> usize {
    found.matches.iter().filter(|m| m.rule == rule).count()
}

fn unnamed(s: &Symbol) -> bool {
    s.variable.name == s.variable.var
}

fn users(s: &Symbol) -> String {
    s.users
        .iter()
        .map(|u| match u.times {
            1 => u.block.clone(),
            n => format!("{} ×{n}", u.block),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn check(path: &Path, folder: Option<&str>, json: bool) -> Result<(), Failure> {
    let store = naming::open(path)?;
    let lists = stored(&store)?;
    if lists.read.is_empty() && lists.earlier.is_empty() {
        return Err(Failure::input(
            "no IO list in the project (see `sclbench io import`)",
        ));
    }
    let scope = scope(path, folder)?;
    let rows = store.names(None).map_err(naming::failure)?;
    let names = Names::of_rows(&rows, &scope.program, &[NameStatus::Accepted]);
    let symbols = symbols(&scope, &names)?;
    let entries = entries(&lists.read);
    let found = compare(&symbols, &entries);
    let missing_names = found.code_only.iter().filter(|s| unnamed(s)).count();
    let earlier_note = match lists.earlier.is_empty() {
        true => String::new(),
        false => format!("; {EARLIER_NOTE}: {}", lists.earlier.join(", ")),
    };
    let summary = format!(
        "io check: {} list entries ({} lists), {} IO addresses used in code; in code, not in the list: {} ({missing_names} unnamed); in the list, not in code: {}{earlier_note}",
        entries.len(),
        lists.read.len(),
        found.used,
        found.code_only.len(),
        found.list_only.len(),
    );
    let rule_counts = |rule: MatchRule| rule_count(&found, rule);
    let earlier_json = lists
        .earlier
        .iter()
        .map(|file| serde_json::json!({"file": file, "note": EARLIER_NOTE}))
        .collect::<Vec<_>>();
    if json {
        let code_only = found.code_only.iter().map(|s| {
            serde_json::json!({
                "address": s.variable.var, "name": s.variable.name,
                "named": !unnamed(s), "users": s.users,
            })
        });
        let list_only = found.list_only.iter().map(|e| {
            serde_json::json!({
                "address": e.key, "tag": e.tag, "comment": e.comment,
                "device": e.device, "sheet": e.sheet, "from": e.from,
            })
        });
        let matches = found.matches.iter().map(|m| {
            serde_json::json!({
                "code": m.symbol.variable.var,
                "list": m.entry.key,
                "tag": m.entry.tag,
                "comment": m.entry.comment,
                "device": m.entry.device,
                "sheet": m.entry.sheet,
                "from": m.entry.from,
                "rule": m.rule.key(),
                "rule_text": m.rule.label(),
            })
        });
        return outln!(
            "{}",
            serde_json::json!({
                "entries": entries.len(), "lists": lists.read.len(), "used": found.used,
                "unnamed_unlisted": missing_names,
                "code_only": code_only.collect::<Vec<_>>(),
                "list_only": list_only.collect::<Vec<_>>(),
                "matches": matches.collect::<Vec<_>>(),
                "earlier": earlier_json,
                "rule_counts": {
                    "exact": rule_counts(MatchRule::Exact),
                    "peripheral": rule_counts(MatchRule::Peripheral),
                    "width_split": rule_counts(MatchRule::WidthSplit),
                    "peripheral_width_split": rule_counts(MatchRule::PeripheralWidthSplit),
                },
            })
        );
    }
    for file in &lists.earlier {
        outln!("earlier\t{file}\t{EARLIER_NOTE}")?;
    }
    for m in found.matches.iter().filter(|m| m.rule != MatchRule::Exact) {
        let comment = match m.entry.comment.is_empty() {
            true => String::new(),
            false => format!("\t// {}", m.entry.comment),
        };
        outln!(
            "matched\t{}\t{}\t{} ({}){comment}\t{}",
            m.symbol.variable.var,
            m.entry.key,
            m.rule.label(),
            m.rule.key(),
            m.entry.from
        )?;
    }
    for s in &found.code_only {
        let state = match unnamed(s) {
            true => "unnamed".to_owned(),
            false => format!("named {}", s.variable.name),
        };
        outln!("code-only\t{}\t{state}\t{}", s.variable.var, users(s))?;
    }
    for e in &found.list_only {
        let comment = match e.comment.is_empty() {
            true => String::new(),
            false => format!("\t// {}", e.comment),
        };
        outln!("list-only\t{}\t{}{comment}\t{}", e.key, e.tag, e.from)?;
    }
    outln!(
        "matched: {} pairs (exact {}, peripheral {}, width split {}, peripheral, width split {})",
        found.matches.len(),
        rule_counts(MatchRule::Exact),
        rule_counts(MatchRule::Peripheral),
        rule_counts(MatchRule::WidthSplit),
        rule_counts(MatchRule::PeripheralWidthSplit),
    )?;
    outln!("{summary}")
}

/// `status`' line on the IO list: how much of the program's IO the list
/// names, and what is left.
#[derive(Debug, serde::Serialize)]
pub struct Summary {
    pub lists: usize,
    pub entries: usize,
    /// Kept lists from an earlier version, not read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub earlier: Vec<String>,
    /// Names given from the list: accepted, waiting.
    pub accepted: usize,
    pub proposed: usize,
    /// IO the code uses.
    pub used: usize,
    /// Of them: not in the list, and of those under their address only.
    pub unlisted: usize,
    pub unlisted_unnamed: usize,
    /// Entries of the list no code uses.
    pub unused_entries: usize,
}

impl Summary {
    pub fn line(&self) -> String {
        let earlier = match self.earlier.is_empty() {
            true => String::new(),
            false => format!("; {EARLIER_NOTE}: {}", self.earlier.join(", ")),
        };
        format!(
            "{} entries in {} lists; names from it: accepted {}, proposed {}; code IO {}: not in the list {} ({} unnamed), list entries not in code {}{earlier}",
            self.entries,
            self.lists,
            self.accepted,
            self.proposed,
            self.used,
            self.unlisted,
            self.unlisted_unnamed,
            self.unused_entries,
        )
    }
}

/// The summary for `program`, none when the project holds no IO list.
pub fn summary(
    store: &sclbench_db::Store,
    project: &sclbench_s7p::Project,
    program: &str,
    rows: &[NameRow],
    names: &Names,
) -> Result<Option<Summary>, Failure> {
    let lists = stored(store)?;
    if lists.read.is_empty() && lists.earlier.is_empty() {
        return Ok(None);
    }
    let symbols = program_symbols(project, program, names)?;
    let entries = entries(&lists.read);
    let found = compare(&symbols, &entries);
    let from_list = |status: NameStatus| {
        rows.iter()
            .filter(|r| {
                r.source == NameSource::IoTruth
                    && r.status == status
                    && r.var.program == program
                    && r.var.block == SYMBOLS
            })
            .count()
    };
    Ok(Some(Summary {
        lists: lists.read.len(),
        entries: entries.len(),
        earlier: lists.earlier.clone(),
        accepted: from_list(NameStatus::Accepted),
        proposed: from_list(NameStatus::Proposed),
        used: found.used,
        unlisted: found.code_only.len(),
        unlisted_unnamed: found.code_only.iter().filter(|s| unnamed(s)).count(),
        unused_entries: found.list_only.len(),
    }))
}
