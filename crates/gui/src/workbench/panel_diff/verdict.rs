//! The verdict of a panel comparison and how the structured report maps to
//! the nine sections.

use super::model::{ComparisonView, SectionId, SectionView, SlotSide, Verdict, VerdictKind};
use super::sections::{
    alarms_section, connections_section, events_section, languages_section, limits_section,
    not_understood_row, not_understood_summary, recipes_section, screens_section, tags_section,
    text_lists_section,
};
use sclbench_cli::hmi::diff::{NotCompared, NotUnderstoodRow, Report};

fn verify_not_read(section: SectionId, report: &Report) -> bool {
    match section {
        SectionId::Screens => report.screens.is_none(),
        SectionId::Events => report.events.is_none(),
        SectionId::Limits => report.limits.is_none(),
        SectionId::Recipes => report.recipes.is_none(),
        _ => false,
    }
}

fn section_for_key(key: &str) -> Option<SectionId> {
    match key {
        "screens" | "widget_text_list_links" | "pictures" | "dynamic_links" => {
            Some(SectionId::Screens)
        }
        "events" | "button_events" | "screen_lifecycle_events" => Some(SectionId::Events),
        "tags" | "comments" | "tag_cycle_times_and_scaling" | "tag_access_levels" => {
            Some(SectionId::Tags)
        }
        "alarms" | "alarm_classes" | "area_pointers" | "led_assignments" => Some(SectionId::Alarms),
        "text_lists" | "text_list_types_and_ranges" => Some(SectionId::TextLists),
        "limits" => Some(SectionId::Limits),
        "connections" | "connection_parameters" | "system_areas" => Some(SectionId::Connections),
        "languages" => Some(SectionId::Languages),
        "recipes" => Some(SectionId::Recipes),
        _ => None,
    }
}

fn not_compared_detail(row: &NotCompared) -> String {
    match row.only_in {
        Some(side) => format!("{} (only in {side})", row.what),
        None => row.what.clone(),
    }
}

fn section_note_lines(section: SectionId, not_compared: &[NotCompared]) -> Vec<String> {
    not_compared
        .iter()
        .filter(|row| {
            row.sections
                .iter()
                .any(|key| section_for_key(key) == Some(section))
        })
        .map(not_compared_detail)
        .collect()
}

fn not_compared_summary(rows: &[NotCompared]) -> Option<String> {
    (!rows.is_empty()).then(|| {
        format!(
            "Not compared: {} {}.",
            rows.len(),
            if rows.len() == 1 { "item" } else { "items" }
        )
    })
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn push_explanations(lines: &mut Vec<String>, explanations: &[String]) {
    for explanation in explanations {
        lines.push(explanation.clone());
    }
}

pub fn view_of(report: &Report) -> ComparisonView {
    let project_side = match (report.a.format, report.b.format) {
        ("hmi-project", other) if other != "hmi-project" => Some(SlotSide::A),
        (other, "hmi-project") if other != "hmi-project" => Some(SlotSide::B),
        _ => None,
    };
    let noun = if report.a.format == "hmi-project" || report.b.format == "hmi-project" {
        "files"
    } else {
        "panels"
    };
    let mut sections = Vec::new();
    for id in SectionId::ALL {
        let not_read = verify_not_read(id, report);
        let mut rows = match id {
            SectionId::Screens => report.screens.as_ref().map(screens_section),
            SectionId::Events => report.events.as_ref().map(events_section),
            SectionId::Tags => Some(tags_section(&report.tags)),
            SectionId::Alarms => Some(alarms_section(&report.alarms)),
            SectionId::TextLists => Some(text_lists_section(&report.text_lists, project_side)),
            SectionId::Limits => report
                .limits
                .as_ref()
                .map(|diff| limits_section(diff, project_side)),
            SectionId::Connections => Some(connections_section(&report.connections)),
            SectionId::Languages => Some(languages_section(&report.languages)),
            SectionId::Recipes => report.recipes.as_ref().map(recipes_section),
        }
        .unwrap_or_default();
        let skipped_rows: Vec<&NotUnderstoodRow> = match id {
            SectionId::Tags => report
                .not_understood
                .iter()
                .filter(|row| row.kind == "tag")
                .collect(),
            SectionId::Alarms => report
                .not_understood
                .iter()
                .filter(|row| row.kind == "alarm")
                .collect(),
            SectionId::TextLists => report
                .not_understood
                .iter()
                .filter(|row| row.kind == "text list")
                .collect(),
            _ => Vec::new(),
        };
        let skipped = not_understood_summary(&skipped_rows);
        rows.extend(skipped_rows.iter().map(|row| not_understood_row(row)));
        let count = rows.iter().filter(|row| row.counts).count();
        let note_lines = if not_read {
            Vec::new()
        } else {
            section_note_lines(id, &report.not_compared)
        };
        let note_count = note_lines.len();
        let note = (note_count > 0).then(|| note_lines.join("\n"));
        sections.push(SectionView {
            id,
            not_read,
            count,
            rows,
            note,
            note_count,
            skipped,
        });
    }
    let not_compared_summary = not_compared_summary(&report.not_compared);
    let not_compared_details: Vec<String> = report
        .not_compared
        .iter()
        .map(not_compared_detail)
        .collect();
    let not_understood_a = report
        .not_understood
        .iter()
        .filter(|row| row.side == "A")
        .count();
    let not_understood_b = report.not_understood.len() - not_understood_a;
    let not_understood_line = (!report.not_understood.is_empty()).then(|| {
        format!(
            "Not understood: {} (A {not_understood_a}, B {not_understood_b}).",
            report.not_understood.len()
        )
    });
    let same_file_line =
        (report.a.path == report.b.path).then(|| "A and B are the same file.".to_owned());
    let verdict = if report.alike.different_projects {
        let main = if report.alike.tags_in_both == 0 {
            format!(
                "These look like different {}: no tags in common ({} in A, {} in B).",
                noun, report.alike.tags_a, report.alike.tags_b
            )
        } else {
            format!(
                "These look like different {}: only {} tags in common ({} in A, {} in B).",
                noun, report.alike.tags_in_both, report.alike.tags_a, report.alike.tags_b
            )
        };
        let mut lines = Vec::new();
        if let Some(line) = &same_file_line {
            lines.push(line.clone());
        }
        push_explanations(&mut lines, &report.explanations);
        match (&report.a.device, &report.b.device) {
            (Some(a), Some(b)) if a != b => lines.push(format!(
                "Device types differ ({a} vs {b}). Differences below are listed, but check that you selected the right pair."
            )),
            _ => lines.push(
                "Differences below are listed, but check that you selected the right pair."
                    .to_owned(),
            ),
        }
        if let Some(line) = &not_compared_summary {
            lines.push(line.clone());
        }
        if let Some(line) = &not_understood_line {
            lines.push(line.clone());
        }
        Verdict {
            kind: VerdictKind::Unrelated,
            main,
            sub: lines.join("\n"),
            not_compared: not_compared_details,
        }
    } else if report.differs {
        let parts: Vec<String> = sections
            .iter()
            .filter(|s| !s.not_read && s.count > 0)
            .map(|s| {
                let (one, many) = s.id.unit();
                plural(s.count, one, many)
            })
            .collect();
        let main = if parts.is_empty() {
            format!("The {noun} differ.")
        } else {
            format!("The {noun} differ: {}.", parts.join(", "))
        };
        let mut sub_lines = Vec::new();
        if let Some(line) = &same_file_line {
            sub_lines.push(line.clone());
        }
        push_explanations(&mut sub_lines, &report.explanations);
        if let Some(line) = &not_compared_summary {
            sub_lines.push(line.clone());
        }
        if let Some(line) = &not_understood_line {
            sub_lines.push(line.clone());
        }
        Verdict {
            kind: VerdictKind::Difference,
            main,
            sub: sub_lines.join("\n"),
            not_compared: not_compared_details,
        }
    } else if !report.not_compared.is_empty()
        || !report.not_understood.is_empty()
        || report.screens.is_none()
        || report.events.is_none()
        || report.limits.is_none()
        || report.recipes.is_none()
    {
        let mut sub_lines = Vec::new();
        if let Some(line) = &same_file_line {
            sub_lines.push(line.clone());
        }
        push_explanations(&mut sub_lines, &report.explanations);
        if let Some(line) = &not_compared_summary {
            sub_lines.push(line.clone());
        }
        if let Some(line) = &not_understood_line {
            sub_lines.push(line.clone());
        }
        Verdict {
            kind: VerdictKind::Partial,
            main: "No difference in what was compared, but not everything could be compared."
                .to_owned(),
            sub: sub_lines.join("\n"),
            not_compared: not_compared_details,
        }
    } else {
        let mut lines = Vec::new();
        if let Some(line) = same_file_line {
            lines.push(line);
        }
        push_explanations(&mut lines, &report.explanations);
        Verdict {
            kind: VerdictKind::Equal,
            main: format!("The {noun} are equal."),
            sub: lines.join("\n"),
            not_compared: not_compared_details,
        }
    };
    ComparisonView { sections, verdict }
}
