//! `sclbench io check`: the IO list against what the code uses. An IO the
//! code uses that the list lacks (and, unless the project's table names it,
//! that has no name) is a missing material; an entry of the list no code
//! uses is a spare channel or a wrong address. Addresses are compared by the
//! bytes they cover (`IB 0` in code is `I 0.3` in a list).

use super::{
    Stored,
    address::{IO_AREAS, Span},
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
                    from: format!("{}:{}", stored.file, row.line),
                },
            );
        }
    }
    by_key.into_values().collect()
}

/// What the code and the lists say about the same IO.
struct Comparison<'a> {
    /// IO the code uses, the lists do not name.
    code_only: Vec<&'a Symbol>,
    /// Entries of the lists no code uses.
    list_only: Vec<&'a Entry>,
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
    Comparison {
        code_only: used
            .iter()
            .filter(|(_, span)| !entries.iter().any(|e| e.span.overlaps(span)))
            .map(|(s, _)| *s)
            .collect(),
        list_only: entries
            .iter()
            .filter(|e| !used.iter().any(|(_, span)| span.overlaps(&e.span)))
            .collect(),
        used: used.len(),
    }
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
    if lists.is_empty() {
        return Err(Failure::input(
            "no IO list in the project (see `sclbench io import`)",
        ));
    }
    let scope = scope(path, folder)?;
    let rows = store.names(None).map_err(naming::failure)?;
    let names = Names::of_rows(&rows, &scope.program, &[NameStatus::Accepted]);
    let symbols = symbols(&scope, &names)?;
    let entries = entries(&lists);
    let found = compare(&symbols, &entries);
    let missing_names = found.code_only.iter().filter(|s| unnamed(s)).count();
    let summary = format!(
        "io check: {} list entries ({} lists), {} IO addresses used in code; in code, not in the list: {} ({missing_names} unnamed); in the list, not in code: {}",
        entries.len(),
        lists.len(),
        found.used,
        found.code_only.len(),
        found.list_only.len(),
    );
    if json {
        let code_only = found.code_only.iter().map(|s| {
            serde_json::json!({
                "address": s.variable.var, "name": s.variable.name,
                "named": !unnamed(s), "users": s.users,
            })
        });
        let list_only = found.list_only.iter().map(|e| {
            serde_json::json!({
                "address": e.key, "tag": e.tag, "comment": e.comment, "from": e.from,
            })
        });
        return outln!(
            "{}",
            serde_json::json!({
                "entries": entries.len(), "lists": lists.len(), "used": found.used,
                "unnamed_unlisted": missing_names,
                "code_only": code_only.collect::<Vec<_>>(),
                "list_only": list_only.collect::<Vec<_>>(),
            })
        );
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
    outln!("{summary}")
}

/// `status`' line on the IO list: how much of the program's IO the list
/// names, and what is left.
#[derive(Debug, serde::Serialize)]
pub struct Summary {
    pub lists: usize,
    pub entries: usize,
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
        format!(
            "{} entries in {} lists; names from it: accepted {}, proposed {}; code IO {}: not in the list {} ({} unnamed), list entries not in code {}",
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
    if lists.is_empty() {
        return Ok(None);
    }
    let symbols = program_symbols(project, program, names)?;
    let entries = entries(&lists);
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
        lists: lists.len(),
        entries: entries.len(),
        accepted: from_list(NameStatus::Accepted),
        proposed: from_list(NameStatus::Proposed),
        used: found.used,
        unlisted: found.code_only.len(),
        unlisted_unnamed: found.code_only.iter().filter(|s| unnamed(s)).count(),
        unused_entries: found.list_only.len(),
    }))
}
