//! `sclbench hmi diff A B`: compare two WinCC flexible panel files or a
//! `.hmi` project database with a panel backup, read only.

mod compare;
mod model;
#[cfg(test)]
mod tests;

use crate::exit::Failure;
use compare::{AlarmTextDiff, EntryDiff, FieldPair, ListSummary, Report, TextRow};
use std::path::Path;

const ROW_LIMIT: usize = 20;

pub fn run(a: &Path, b: &Path, json: bool, all: bool) -> Result<(), Failure> {
    let input_a = super::extract::read_input(a)?;
    let input_b = super::extract::read_input(b)?;
    let model_a = model::from_input(&a.display().to_string(), input_a);
    let model_b = model::from_input(&b.display().to_string(), input_b);
    let report = compare::compare(&model_a, &model_b);
    if json {
        let text = serde_json::to_string_pretty(&report)
            .map_err(|error| Failure::input(format!("cannot write JSON: {error}")))?;
        outln!("{text}")?;
    } else {
        out!("{}", text(&report, all))?;
    }
    if report.differs {
        Err(Failure::input_reported())
    } else {
        Ok(())
    }
}

fn one_line(text: &str) -> String {
    text.replace('\n', "\\n")
}

fn field_pairs(fields: &[FieldPair]) -> String {
    fields
        .iter()
        .map(|field| format!("{}: {} -> {}", field.name, field.a, field.b))
        .collect::<Vec<_>>()
        .join("; ")
}

fn text_rows(texts: &[TextRow]) -> String {
    if texts.is_empty() {
        return "<none>".to_owned();
    }
    texts
        .iter()
        .map(|text| format!("{}: \"{}\"", text.label(), one_line(&text.text)))
        .collect::<Vec<_>>()
        .join(" | ")
}

fn entry_diff_line(entry: &EntryDiff) -> String {
    let left = entry
        .a
        .as_ref()
        .map_or_else(|| "<absent>".to_owned(), |texts| text_rows(texts));
    let right = entry
        .b
        .as_ref()
        .map_or_else(|| "<absent>".to_owned(), |texts| text_rows(texts));
    format!("{}: {left} -> {right}", entry.value)
}

fn entry_diffs(entries: &[EntryDiff]) -> String {
    entries
        .iter()
        .map(entry_diff_line)
        .collect::<Vec<_>>()
        .join("; ")
}

fn summary_text(summary: &ListSummary) -> String {
    match (&summary.name, &summary.tag, &summary.address) {
        (Some(name), Some(tag), Some(address)) => {
            format!("{name} ({tag} {address}, {} entries)", summary.entries)
        }
        (Some(name), Some(tag), None) => format!("{name} ({tag}, {} entries)", summary.entries),
        (Some(name), None, Some(address)) => {
            format!("{name} ({address}, {} entries)", summary.entries)
        }
        (Some(name), None, None) => format!("{name} ({} entries)", summary.entries),
        (None, Some(tag), Some(address)) => {
            format!("{tag} ({address}, {} entries)", summary.entries)
        }
        (None, Some(tag), None) => format!("{tag} ({} entries)", summary.entries),
        (None, None, Some(address)) => format!("{address} ({} entries)", summary.entries),
        (None, None, None) => format!("#{} ({} entries)", summary.index, summary.entries),
    }
}

fn alarm_text_diff(row: &AlarmTextDiff) -> String {
    let left = row.a.as_ref().map_or_else(
        || "<absent>".to_owned(),
        |text| format!("\"{}\"", one_line(text)),
    );
    let right = row.b.as_ref().map_or_else(
        || "<absent>".to_owned(),
        |text| format!("\"{}\"", one_line(text)),
    );
    format!("alarm {} [{}]: {left} -> {right}", row.number, row.label())
}

fn print_rows(out: &mut String, rows: &[String], all: bool) {
    let shown = match all {
        true => rows.len(),
        false => rows.len().min(ROW_LIMIT),
    };
    for row in &rows[..shown] {
        out.push_str("  ");
        out.push_str(row);
        out.push('\n');
    }
    if shown < rows.len() {
        out.push_str(&format!("  ... and {} more (--all)\n", rows.len() - shown));
    }
}

pub fn text(report: &Report, all: bool) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "A: {} ({})\nB: {} ({})\n",
        report.a.path, report.a.format_text, report.b.path, report.b.format_text
    ));
    out.push_str(&format!(
        "Tags: {} of {} / {} tags in both",
        report.alike.tags_in_both, report.alike.tags_a, report.alike.tags_b
    ));
    if report.alike.tags_renamed > 0 {
        out.push_str(&format!(
            " ({} renamed, {} paired by address and type)",
            report.alike.tags_renamed, report.alike.tags_paired
        ));
    }
    out.push('\n');
    if report.alike.different_projects {
        out.push_str("These look like different projects: few tags are common.\n");
    }
    out.push('\n');

    let tags = &report.tags;
    out.push_str(&format!(
        "Tags: {} in both ({} renamed), {} only in A{}, {} only in B{}, {} address differs, {} type differs, {} connection differs, {} not understood (A {}, B {})\n",
        tags.in_both,
        tags.renamed,
        tags.only_a,
        internal_note(tags.internal_only_a),
        tags.only_b,
        internal_note(tags.internal_only_b),
        tags.address_differs,
        tags.type_differs,
        tags.connection_differs,
        tags.not_understood_a + tags.not_understood_b,
        tags.not_understood_a,
        tags.not_understood_b
    ));
    let mut rows = Vec::new();
    for row in &tags.renamed_rows {
        rows.push(format!(
            "renamed: {} -> {} | {} | {} | connection {}",
            row.old,
            row.new,
            row.address,
            row.type_text,
            row.connection.as_deref().unwrap_or("internal")
        ));
    }
    for row in &tags.only_a_rows {
        rows.push(format!(
            "only in A: {} | {} | {} | connection {}",
            row.name,
            row.address,
            row.type_text,
            row.connection.as_deref().unwrap_or("internal")
        ));
    }
    for row in &tags.only_b_rows {
        rows.push(format!(
            "only in B: {} | {} | {} | connection {}",
            row.name,
            row.address,
            row.type_text,
            row.connection.as_deref().unwrap_or("internal")
        ));
    }
    for row in &tags.internal_only_a_rows {
        rows.push(format!(
            "internal only in A: {} | {} | {}",
            row.name, row.address, row.type_text
        ));
    }
    for row in &tags.internal_only_b_rows {
        rows.push(format!(
            "internal only in B: {} | {} | {}",
            row.name, row.address, row.type_text
        ));
    }
    for row in &tags.address_rows {
        rows.push(format!(
            "address differs: {} | {} -> {}",
            row.name, row.a, row.b
        ));
    }
    for row in &tags.type_rows {
        rows.push(format!(
            "type differs: {} | {} -> {}",
            row.name, row.a, row.b
        ));
    }
    for row in &tags.connection_rows {
        rows.push(format!(
            "connection differs: {} | {} -> {}",
            row.name, row.a, row.b
        ));
    }
    print_rows(&mut out, &rows, all);
    out.push('\n');

    let alarms = &report.alarms;
    out.push_str(&format!(
        "Alarms: {} in both, {} only in A, {} only in B, {} trigger differs, {} acknowledge differs, {} text differs, {} spaces only ({} text differences), {} not understood (A {}, B {})\n",
        alarms.in_both,
        alarms.only_a,
        alarms.only_b,
        alarms.trigger_differs,
        alarms.acknowledge_differs,
        alarms.text_differs,
        alarms.spaces_only,
        alarms.text_differs + alarms.spaces_only,
        alarms.not_understood_a + alarms.not_understood_b,
        alarms.not_understood_a,
        alarms.not_understood_b
    ));
    let mut rows = Vec::new();
    for row in &alarms.only_a_rows {
        rows.push(format!(
            "only in A: alarm {} | trigger {} | acknowledge {} | texts {}",
            row.number,
            row.trigger.as_deref().unwrap_or("none"),
            row.acknowledge.as_deref().unwrap_or("none"),
            text_rows(&row.texts)
        ));
    }
    for row in &alarms.only_b_rows {
        rows.push(format!(
            "only in B: alarm {} | trigger {} | acknowledge {} | texts {}",
            row.number,
            row.trigger.as_deref().unwrap_or("none"),
            row.acknowledge.as_deref().unwrap_or("none"),
            text_rows(&row.texts)
        ));
    }
    for row in &alarms.trigger_rows {
        rows.push(format!(
            "trigger differs: alarm {}: {} -> {}",
            row.number,
            row.a.as_deref().unwrap_or("none"),
            row.b.as_deref().unwrap_or("none")
        ));
    }
    for row in &alarms.acknowledge_rows {
        rows.push(format!(
            "acknowledge differs: alarm {}: {} -> {}",
            row.number,
            row.a.as_deref().unwrap_or("none"),
            row.b.as_deref().unwrap_or("none")
        ));
    }
    for row in &alarms.text_rows {
        rows.push(format!("text differs: {}", alarm_text_diff(row)));
    }
    for row in &alarms.spaces_only_rows {
        rows.push(format!("spaces only: {}", alarm_text_diff(row)));
    }
    print_rows(&mut out, &rows, all);
    out.push('\n');

    let lists = &report.text_lists;
    out.push_str(&format!(
        "Text lists: {} in A, {} in B, {} same, {} probably, {} not paired, {} only in A, {} only in B, {} entries differ, {} not understood (A {}, B {})\n",
        lists.a_count,
        lists.b_count,
        lists.same,
        lists.probably,
        lists.not_paired,
        lists.only_a,
        lists.only_b,
        lists.entries_differ,
        lists.not_understood_a + lists.not_understood_b,
        lists.not_understood_a,
        lists.not_understood_b
    ));
    let mut rows = Vec::new();
    for row in &lists.probably_rows {
        let target = match &row.name {
            Some(name) => format!("probably {name}"),
            None => "probably the same list".to_owned(),
        };
        let lists_desc = match (&row.name, &row.other) {
            (None, Some(other)) => format!(
                "A list {} and B list {}",
                summary_text(&row.list),
                summary_text(other)
            ),
            _ => format!(
                "{} list #{} {}",
                row.side,
                row.list.index,
                summary_text(&row.list)
            ),
        };
        rows.push(format!(
            "{target}: {lists_desc} | differing entries: {}",
            entry_diffs(&row.entries)
        ));
    }
    for row in &lists.not_paired_a_rows {
        rows.push(format!("not paired: A list {}", summary_text(row)));
    }
    for row in &lists.not_paired_b_rows {
        rows.push(format!("not paired: B list {}", summary_text(row)));
    }
    for row in &lists.only_a_rows {
        rows.push(format!("only in A: {}", summary_text(row)));
    }
    for row in &lists.only_b_rows {
        rows.push(format!("only in B: {}", summary_text(row)));
    }
    for row in &lists.differ_rows {
        rows.push(format!(
            "entries differ: {}: {}",
            row.name,
            entry_diffs(&row.entries)
        ));
    }
    print_rows(&mut out, &rows, all);
    out.push('\n');

    let languages = &report.languages;
    out.push_str(&format!(
        "Languages: {} in both, {} only in A, {} only in B, {} name differs\n",
        languages.in_both, languages.only_a, languages.only_b, languages.name_differs
    ));
    let mut rows = Vec::new();
    for row in &languages.only_a_rows {
        rows.push(format!("only in A: {}", row.label()));
    }
    for row in &languages.only_b_rows {
        rows.push(format!("only in B: {}", row.label()));
    }
    for row in &languages.differ_rows {
        rows.push(format!(
            "name differs: {} | {} -> {}",
            row.name, row.a, row.b
        ));
    }
    print_rows(&mut out, &rows, all);
    out.push('\n');

    let connections = &report.connections;
    out.push_str(&format!(
        "Connections: {} in both, {} only in A, {} only in B, {} differs\n",
        connections.in_both, connections.only_a, connections.only_b, connections.differs
    ));
    let mut rows = Vec::new();
    let connection_line = |row: &compare::ConnectionRow| {
        let details = row.details.as_ref().map_or_else(String::new, |details| {
            format!(
                " | device={} network type={} PLC address={} rack={} slot={}",
                details.device_index,
                details.network_type,
                details.plc_address,
                details.rack,
                details.slot
            )
        });
        format!("\"{}\"{details}", row.name)
    };
    for row in &connections.only_a_rows {
        rows.push(format!("only in A: {}", connection_line(row)));
    }
    for row in &connections.only_b_rows {
        rows.push(format!("only in B: {}", connection_line(row)));
    }
    for row in &connections.differ_rows {
        rows.push(format!(
            "differs: {} | {}",
            row.name,
            field_pairs(&row.fields)
        ));
    }
    print_rows(&mut out, &rows, all);
    out.push('\n');

    if let Some(screens) = &report.screens {
        out.push_str(&format!(
            "Screens: {} in both, {} only in A, {} only in B, {} differs\n",
            screens.in_both, screens.only_a, screens.only_b, screens.differs
        ));
        let mut rows = Vec::new();
        for row in &screens.only_a_rows {
            rows.push(format!(
                "only in A: {} | {}x{} | {} widgets",
                row.who(),
                row.width,
                row.height,
                row.widgets
            ));
        }
        for row in &screens.only_b_rows {
            rows.push(format!(
                "only in B: {} | {}x{} | {} widgets",
                row.who(),
                row.width,
                row.height,
                row.widgets
            ));
        }
        for row in &screens.differ_rows {
            let who = match row.number {
                Some(number) => format!("{number} {}", row.name),
                None => row.name.clone(),
            };
            rows.push(format!("differs: {} | {}", who, field_pairs(&row.fields)));
        }
        print_rows(&mut out, &rows, all);
        out.push('\n');
    }
    if let Some(limits) = &report.limits {
        out.push_str(&format!(
            "Limits: {} in both, {} only in A, {} only in B, {} differs\n",
            limits.in_both, limits.only_a, limits.only_b, limits.differs
        ));
        let mut rows = Vec::new();
        for row in &limits.only_a_rows {
            rows.push(format!(
                "only in A: {} | {} | {} | {} | type {} | auth {}",
                row.who(),
                row.tag.as_deref().unwrap_or("-"),
                row.address.as_deref().unwrap_or("-"),
                row.range,
                row.value_type,
                row.auth_level
                    .map_or_else(|| "none".to_owned(), |value| value.to_string())
            ));
        }
        for row in &limits.only_b_rows {
            rows.push(format!(
                "only in B: {} | {} | {} | {} | type {} | auth {}",
                row.who(),
                row.tag.as_deref().unwrap_or("-"),
                row.address.as_deref().unwrap_or("-"),
                row.range,
                row.value_type,
                row.auth_level
                    .map_or_else(|| "none".to_owned(), |value| value.to_string())
            ));
        }
        for row in &limits.differ_rows {
            rows.push(format!(
                "differs: {} | {}",
                row.name.as_deref().unwrap_or("?"),
                field_pairs(&row.fields)
            ));
        }
        print_rows(&mut out, &rows, all);
        out.push('\n');
    }
    if let Some(recipes) = &report.recipes {
        out.push_str(&format!(
            "Recipes: {} in both, {} only in A, {} only in B, {} differs\n",
            recipes.in_both, recipes.only_a, recipes.only_b, recipes.differs
        ));
        let mut rows = Vec::new();
        let recipe_line = |row: &compare::RecipeRow| {
            format!(
                "{} | tag {} | address {} | type {}",
                row.element,
                row.tag.as_deref().unwrap_or("-"),
                row.address.as_deref().unwrap_or("-"),
                row.type_text.as_deref().unwrap_or("-")
            )
        };
        for row in &recipes.only_a_rows {
            rows.push(format!("only in A: {}", recipe_line(row)));
        }
        for row in &recipes.only_b_rows {
            rows.push(format!("only in B: {}", recipe_line(row)));
        }
        for row in &recipes.differ_rows {
            rows.push(format!(
                "differs: {} | {}",
                row.element,
                field_pairs(&row.fields)
            ));
        }
        print_rows(&mut out, &rows, all);
        out.push('\n');
    }

    for row in &report.not_compared {
        match row.only_in {
            Some(side) => out.push_str(&format!("not compared: {} (only in {side})\n", row.what)),
            None => out.push_str(&format!("not compared yet: {}\n", row.what)),
        }
    }
    if !report.not_compared.is_empty() {
        out.push('\n');
    }

    let count_a = report
        .not_understood
        .iter()
        .filter(|row| row.side == "A")
        .count();
    let count_b = report.not_understood.len() - count_a;
    out.push_str(&format!(
        "Not understood: {} (A {count_a}, B {count_b})\n",
        report.not_understood.len()
    ));
    let rows: Vec<String> = report
        .not_understood
        .iter()
        .map(|row| {
            let id = match (&row.name, row.number) {
                (Some(name), Some(number)) => format!(" \"{name}\" [{number}]"),
                (Some(name), None) => format!(" \"{name}\""),
                (None, Some(number)) => format!(" [{number}]"),
                (None, None) => String::new(),
            };
            let section = row
                .section
                .as_ref()
                .map_or_else(String::new, |section| format!(" in {section}"));
            format!("{} {}{id}{section}: {}", row.side, row.kind, row.reason)
        })
        .collect();
    print_rows(&mut out, &rows, all);
    out
}

fn internal_note(count: usize) -> String {
    match count {
        0 => String::new(),
        _ => format!(" ({count} internal)"),
    }
}
