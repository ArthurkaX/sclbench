//! Conflicts between the panel's tags and the store: two tags for one
//! target, one name for two targets in a scope, a waiting proposal of
//! another source, and the one-transaction store write.

use super::Report;
use super::name::meaningful;
use super::target::{ProposalVariable, SYMBOLS};
use crate::exit::Failure;
use sclbench_db::{NameRow, NameSource, NameStatus, NewName, Store, VarRef};
use std::collections::{BTreeMap, BTreeSet};

fn same_scope(row: &VarRef, block: &str, parent: &str) -> bool {
    row.block.eq_ignore_ascii_case(block) && var_parent(&row.var, &row.block) == parent
}

fn var_parent<'a>(var: &'a str, block: &str) -> &'a str {
    if block.eq_ignore_ascii_case(SYMBOLS) {
        ""
    } else {
        var.rsplit_once('.').map_or("", |(parent, _)| parent)
    }
}

pub(super) fn place(var: &ProposalVariable) -> &'static str {
    match (var.is_symbol(), var.parent().is_empty()) {
        (true, _) => "symbol table",
        (false, true) => "block",
        (false, false) => "STRUCT",
    }
}

pub(super) fn resolve_conflicts(reports: &mut [Report], rows: &[NameRow]) {
    target_conflicts(reports);
    name_conflicts(reports);
    pending_name_conflicts(reports, rows);
}

fn candidates(reports: &[Report]) -> Vec<usize> {
    reports
        .iter()
        .enumerate()
        .filter(|(_, r)| r.is_candidate())
        .map(|(i, _)| i)
        .collect()
}

// Two tags with different names for one target conflict; the same name
// twice is one proposal.
fn target_conflicts(reports: &mut [Report]) {
    let mut by_target: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
    for i in candidates(reports) {
        by_target
            .entry((reports[i].block.clone(), reports[i].var.clone()))
            .or_default()
            .push(i);
    }
    for group in by_target.values() {
        if group.len() < 2 {
            continue;
        }
        let tags: BTreeSet<String> = group.iter().map(|&i| reports[i].tag.clone()).collect();
        if tags.len() > 1 {
            let detail = group
                .iter()
                .map(|&i| format!("{} as \"{}\"", reports[i].location(), reports[i].name))
                .collect::<Vec<_>>()
                .join(" vs ");
            let target = reports[group[0]].target.clone();
            let detail = format!("tags name {target} differently: {detail}");
            for &i in group {
                skip_now(&mut reports[i], "conflict", detail.clone());
            }
        } else {
            let first = group[0];
            let first_side = reports[first].location();
            let target = reports[first].target.clone();
            let name = reports[first].name.clone();
            for &i in &group[1..] {
                let detail = format!(
                    "{} gives the same target {target} and name \"{name}\" as {first_side}; one proposal",
                    reports[i].location()
                );
                skip_now(&mut reports[i], "duplicate", detail);
            }
        }
    }
}

// One name for two targets in one scope conflicts, listing both sides.
fn name_conflicts(reports: &mut [Report]) {
    let mut by_name: BTreeMap<(String, String, String), Vec<usize>> = BTreeMap::new();
    for i in candidates(reports) {
        by_name
            .entry((
                reports[i].block.clone(),
                reports[i].parent.clone(),
                reports[i].name.to_ascii_lowercase(),
            ))
            .or_default()
            .push(i);
    }
    for group in by_name.values() {
        let targets: BTreeSet<String> = group.iter().map(|&i| reports[i].target.clone()).collect();
        if targets.len() < 2 {
            continue;
        }
        let detail = group
            .iter()
            .map(|&i| format!("{} -> {}", reports[i].location(), reports[i].target))
            .collect::<Vec<_>>()
            .join(" vs ");
        let name = reports[group[0]].name.clone();
        let block = reports[group[0]].block.clone();
        let detail = format!("name \"{name}\" is proposed for two targets in {block}: {detail}");
        for &i in group {
            skip_now(&mut reports[i], "conflict", detail.clone());
        }
    }
}

// A name a waiting proposal of another target in the same scope holds.
fn pending_name_conflicts(reports: &mut [Report], rows: &[NameRow]) {
    for i in candidates(reports) {
        let (block, parent, var_ref, name) = (
            reports[i].block.clone(),
            reports[i].parent.clone(),
            reports[i].var_ref.clone(),
            reports[i].name.clone(),
        );
        let Some(var_ref) = var_ref else {
            continue;
        };
        let other = rows.iter().find(|row| {
            row.status == NameStatus::Proposed
                && row.var != var_ref
                && row.name.eq_ignore_ascii_case(&name)
                && same_scope(&row.var, &block, &parent)
        });
        if let Some(row) = other {
            let detail = format!(
                "name \"{name}\" for {} collides with waiting proposal #{} ({}) for {}.{} in the same scope",
                reports[i].target,
                row.id,
                row.source.code(),
                row.var.block,
                row.var.var
            );
            skip_now(&mut reports[i], "conflict", detail);
        }
    }
}

fn skip_now(report: &mut Report, reason: &'static str, detail: String) {
    report.kind = "skipped";
    report.reason = reason;
    report.detail = detail;
}

pub(super) fn check_store(
    reports: &mut [Report],
    rows: &[NameRow],
    store: &mut Store,
    dry_run: bool,
) -> Result<(), Failure> {
    let mut ready = Vec::new();
    for (index, report) in reports.iter_mut().enumerate() {
        if !report.is_candidate() {
            continue;
        }
        let var_ref = report
            .var_ref
            .clone()
            .ok_or_else(|| Failure::input("internal error: candidate without target"))?;
        if existing_verdict(report, rows, &var_ref) {
            continue;
        }
        if dry_run {
            report.kind = "would-propose";
        } else {
            ready.push(index);
        }
    }
    if dry_run || ready.is_empty() {
        return Ok(());
    }
    store_batch(reports, ready, store)
}

/// A waiting copy, a decided proposal of this name, or another source's
/// waiting proposal under a different meaningful name: skip and say why.
fn existing_verdict(report: &mut Report, rows: &[NameRow], var_ref: &VarRef) -> bool {
    if skip_same_name(report, rows, var_ref) {
        return true;
    }
    skip_other_proposal(report, rows, var_ref)
}

fn skip_same_name(report: &mut Report, rows: &[NameRow], var_ref: &VarRef) -> bool {
    let matching: Vec<&NameRow> = rows
        .iter()
        .filter(|row| row.var == *var_ref && row.name.eq_ignore_ascii_case(&report.name))
        .collect();
    if let Some(row) = matching
        .iter()
        .find(|row| row.status == NameStatus::Proposed)
    {
        let detail = format!(
            "proposal #{} ({}) for {} as \"{}\" waits already; no second copy",
            row.id,
            row.source.code(),
            report.target,
            report.name
        );
        skip_now(report, "already-proposed", detail);
        return true;
    }
    if let Some(row) = latest(&matching, &[NameStatus::Rejected, NameStatus::Withdrawn]) {
        let decided = match row.status {
            NameStatus::Rejected => "rejected",
            NameStatus::Withdrawn => "withdrawn",
            _ => "rejected",
        };
        let mut detail = format!(
            "proposal #{} ({}) for {} as \"{}\" was {}; left alone, a {} name does not come back unasked",
            row.id,
            row.source.code(),
            report.target,
            report.name,
            decided,
            decided
        );
        if let Some(by) = row.superseded_by {
            detail += &format!(" (withdrawn for #{by})");
        }
        skip_now(report, decided, detail);
        return true;
    }
    if let Some(row) = matching
        .iter()
        .find(|row| matches!(row.status, NameStatus::Accepted | NameStatus::Replaced))
    {
        let detail = format!(
            "{} is named \"{}\" by accepted proposal #{}; left alone",
            report.target, row.name, row.id
        );
        skip_now(report, "already-named", detail);
        return true;
    }
    false
}

fn skip_other_proposal(report: &mut Report, rows: &[NameRow], var_ref: &VarRef) -> bool {
    let waiting: Vec<&NameRow> = rows
        .iter()
        .filter(|row| {
            row.status == NameStatus::Proposed
                && row.var == *var_ref
                && !row.name.eq_ignore_ascii_case(&report.name)
        })
        .collect();
    // a waiting name that is itself no meaningful name is no evidence to
    // keep over the panel's; only a meaningful one makes a conflict
    if waiting.iter().any(|row| meaningful(&row.name)) {
        let detail = other_proposal_detail(report, &waiting);
        skip_now(report, "other-proposal", detail);
        return true;
    }
    false
}

fn other_proposal_detail(report: &Report, waiting: &[&NameRow]) -> String {
    let waiting = waiting
        .iter()
        .map(|row| format!("#{} ({}) \"{}\"", row.id, row.source.code(), row.name))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "{} waits for {} already; {} would name it \"{}\"",
        waiting,
        report.target,
        report.location(),
        report.name
    )
}

fn store_batch(
    reports: &mut [Report],
    ready: Vec<usize>,
    store: &mut Store,
) -> Result<(), Failure> {
    let ids = {
        let mut batch = Vec::with_capacity(ready.len());
        for &index in &ready {
            let report = &reports[index];
            let var_ref = report
                .var_ref
                .as_ref()
                .ok_or_else(|| Failure::input("internal error: candidate without target"))?;
            let new = NewName {
                var: var_ref,
                name: &report.name,
                comment: "",
                why: &report.why,
                source: NameSource::Hmi,
                data_type: "",
            };
            batch.push((new, Vec::new()));
        }
        store
            .propose_many(&batch)
            .map_err(|e| Failure::input(e.to_string()))?
    };
    for (index, id) in ready.into_iter().zip(ids) {
        reports[index].kind = "proposed";
        reports[index].id = Some(id);
    }
    Ok(())
}

/// The row of highest id among those with one of `statuses`.
fn latest<'a>(rows: &[&'a NameRow], statuses: &[NameStatus]) -> Option<&'a NameRow> {
    rows.iter()
        .filter(|row| statuses.contains(&row.status))
        .max_by_key(|row| row.id)
        .copied()
}
