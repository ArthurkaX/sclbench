//! Text and JSON output of a panel proposal run: one line per tag, the
//! proposals, the skips with their reason and detail, and counts.

use super::Report;
use crate::exit::Failure;
use crate::hmi::join::escape_quoted;
use std::collections::BTreeMap;

fn report_row(line: &Report) -> serde_json::Value {
    let mut value = serde_json::json!({
        "kind": line.kind,
        "tag": line.tag,
        "address": line.address,
    });
    if let Some(connection) = &line.connection {
        value["connection"] = connection.clone().into();
    }
    if let Some(comment) = &line.comment {
        value["comment"] = comment.clone().into();
    }
    if let Some(id) = line.id {
        value["id"] = id.into();
    }
    if line.kind == "skipped" {
        value["reason"] = line.reason.into();
        value["detail"] = line.detail.clone().into();
    } else {
        value["block"] = line.block.clone().into();
        value["var"] = line.var.clone().into();
        value["target"] = line.target.clone().into();
        value["name"] = line.name.clone().into();
        value["why"] = line.why.clone().into();
        value["source"] = "hmi".into();
    }
    value
}

pub(super) fn output(
    panel: &str,
    program: &str,
    reports: &[Report],
    dry_run: bool,
    json: bool,
) -> Result<(), Failure> {
    let proposed = reports
        .iter()
        .filter(|r| matches!(r.kind, "proposed" | "would-propose"))
        .count();
    let skipped = reports.iter().filter(|r| r.kind == "skipped").count();
    let mut by_reason: BTreeMap<String, usize> = BTreeMap::new();
    for report in reports.iter().filter(|r| r.kind == "skipped") {
        *by_reason.entry(report.reason.to_owned()).or_default() += 1;
    }
    if json {
        let lines: Vec<serde_json::Value> = reports.iter().map(report_row).collect();
        let proposals: Vec<serde_json::Value> = reports
            .iter()
            .filter(|r| matches!(r.kind, "proposed" | "would-propose"))
            .map(report_row)
            .collect();
        let skips: Vec<serde_json::Value> = reports
            .iter()
            .filter(|r| r.kind == "skipped")
            .map(report_row)
            .collect();
        let mut counts = serde_json::Map::new();
        counts.insert("proposed".into(), proposed.into());
        counts.insert("skipped".into(), skipped.into());
        let reasons: serde_json::Map<String, serde_json::Value> = by_reason
            .iter()
            .map(|(reason, count)| (reason.clone(), (*count).into()))
            .collect();
        counts.insert(
            "by_reason".into(),
            serde_json::Value::Object(reasons.clone()),
        );
        for (reason, count) in &by_reason {
            counts.insert(reason.clone(), (*count).into());
        }
        return outln!(
            "{}",
            serde_json::json!({
                "panel": panel,
                "program": program,
                "dry_run": dry_run,
                "tags": reports.len(),
                "proposed": proposed,
                "skipped": skipped,
                "counts": serde_json::Value::Object(counts),
                "by_reason": serde_json::Value::Object(reasons),
                "lines": lines,
                "proposals": proposals,
                "skips": skips,
            })
        );
    }
    for report in reports {
        let comment = report
            .comment
            .as_ref()
            .map(|text| format!(" | comment \"{}\"", escape_quoted(text)))
            .unwrap_or_default();
        match report.kind {
            "proposed" => outln!(
                "proposed\t#{}\t{}\t{}\t{}\t{}\t{}{}",
                report.id.unwrap_or(0),
                report.block,
                report.var,
                report.name,
                report.location(),
                report.why,
                comment
            )?,
            "would-propose" => outln!(
                "would-propose\t{}\t{}\t{}\t{}\t{}{}",
                report.block,
                report.var,
                report.name,
                report.location(),
                report.why,
                comment
            )?,
            "skipped" => outln!(
                "skipped\t{}\t{}\t{}{}",
                report.reason,
                report.location(),
                report.detail,
                comment
            )?,
            _ => {}
        }
    }
    let reasons = match by_reason.is_empty() {
        true => "none".to_owned(),
        false => by_reason
            .iter()
            .map(|(reason, count)| format!("{reason} {count}"))
            .collect::<Vec<_>>()
            .join(", "),
    };
    let verb = match dry_run {
        true => "would be proposed",
        false => "proposed",
    };
    outln!(
        "{panel}: {} tags: {proposed} {verb}, {skipped} skipped ({reasons})",
        reports.len()
    )
}
