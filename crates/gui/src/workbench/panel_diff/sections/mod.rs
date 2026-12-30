//! The rows and A | B fields of each comparison section, built from the
//! structured report rows.

use super::model::{DetailField, Pill, Row, SlotSide};
use sclbench_cli::hmi::diff::{
    AlarmDiff, ConnectionDetails, ConnectionDiff, EventDiff, FieldPair, LanguageDiff, LimitDiff,
    ListSummary, NotUnderstoodRow, RecipeDiff, ScreenDiff, TagDiff, TextListDiff, TextRow,
};
use std::collections::BTreeMap;

mod alarms;
mod connections;
mod events;
mod languages;
mod limits;
mod recipes;
mod screens;
mod tags;
mod text_lists;

pub(crate) use alarms::alarms_section;
pub(crate) use connections::connections_section;
pub(crate) use events::events_section;
pub(crate) use languages::languages_section;
pub(crate) use limits::limits_section;
pub(crate) use recipes::recipes_section;
pub(crate) use screens::screens_section;
pub(crate) use tags::tags_section;
pub(crate) use text_lists::text_lists_section;

fn language_label(lcid: Option<u16>, language: &str) -> String {
    match lcid {
        Some(code) => format!("{language} (0x{code:04x})"),
        None => language.to_owned(),
    }
}

fn text_rows_value(texts: &[TextRow]) -> String {
    texts
        .iter()
        .map(|text| {
            format!(
                "{}: \"{}\"",
                language_label(text.lcid, &text.language),
                text.text.replace('\n', "\\n")
            )
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn field_name(name: &str) -> String {
    match name {
        "address" => "Address".to_owned(),
        "auth_level" => "Auth level".to_owned(),
        "connection" => "Connection".to_owned(),
        "data_type" | "type" => "Data type".to_owned(),
        "device_index" => "Device index".to_owned(),
        "element" => "Element".to_owned(),
        "name" => "Name".to_owned(),
        "network_type" => "Network type".to_owned(),
        "number" => "Number".to_owned(),
        "plc_address" => "PLC address".to_owned(),
        "rack" => "Rack".to_owned(),
        "range" => "Range".to_owned(),
        "size" => "Size".to_owned(),
        "slot" => "Slot".to_owned(),
        "tag" => "Tag".to_owned(),
        "value_type" => "Value type".to_owned(),
        "widgets" => "Widget count".to_owned(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => other.to_owned(),
            }
        }
    }
}

fn pair_field(pair: &FieldPair) -> DetailField {
    DetailField {
        name: field_name(&pair.name),
        a: Some(pair.a.clone()),
        b: Some(pair.b.clone()),
        differs: true,
    }
}

fn both_field(name: &str, a: impl Into<String>, b: impl Into<String>) -> DetailField {
    DetailField {
        name: name.to_owned(),
        a: Some(a.into()),
        b: Some(b.into()),
        differs: false,
    }
}

fn changed_field(name: &str, a: Option<String>, b: Option<String>) -> DetailField {
    DetailField {
        name: name.to_owned(),
        differs: a != b,
        a,
        b,
    }
}

fn row(
    title: impl Into<String>,
    subtitle: impl Into<String>,
    pill: Pill,
    fields: Vec<DetailField>,
    counts: bool,
    note: Option<&str>,
) -> Row {
    Row {
        title: title.into(),
        subtitle: subtitle.into(),
        pill,
        fields,
        counts,
        note: note.map(str::to_owned),
    }
}

fn summary_who(summary: &ListSummary) -> String {
    summary
        .name
        .clone()
        .or_else(|| summary.tag.clone())
        .or_else(|| summary.address.clone())
        .unwrap_or_else(|| format!("#{}", summary.index))
}

fn counted(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

fn entry_count(count: usize) -> String {
    counted(count, "entry", "entries")
}

fn entry_label(prefix: &str, value: &str) -> String {
    if let Some(range) = value.strip_prefix("range ")
        && let Some((min, max)) = range.split_once("..=")
    {
        if min == max {
            return format!("{prefix}{min}");
        }
        let plural = match prefix {
            "Value " => "Values ",
            other => other,
        };
        return format!("{plural}{min} to {max}");
    }
    let value = value.strip_prefix("value ").unwrap_or(value);
    format!("{prefix}{value}")
}

fn summary_subtitle(summary: &ListSummary) -> String {
    let mut parts = vec![entry_count(summary.entries)];
    if let Some(tag) = &summary.tag {
        parts.push(tag.clone());
    }
    if let Some(address) = &summary.address {
        parts.push(address.clone());
    }
    parts.join(" · ")
}

fn summary_fields_pair(a: Option<&ListSummary>, b: Option<&ListSummary>) -> Vec<DetailField> {
    let name = |summary: &ListSummary| {
        summary
            .name
            .clone()
            .unwrap_or_else(|| "(unnamed)".to_owned())
    };
    let tag = |summary: &ListSummary| summary.tag.clone().unwrap_or_else(|| "none".to_owned());
    let address =
        |summary: &ListSummary| summary.address.clone().unwrap_or_else(|| "none".to_owned());
    let entries = |summary: &ListSummary| summary.entries.to_string();
    let pair = |field: &str,
                left: &dyn Fn(&ListSummary) -> String,
                right: &dyn Fn(&ListSummary) -> String| {
        let av = a.map(left);
        let bv = b.map(right);
        DetailField {
            name: field.to_owned(),
            differs: av != bv,
            a: av,
            b: bv,
        }
    };
    vec![
        pair("List name", &name, &name),
        pair("Tag", &tag, &tag),
        pair("Address", &address, &address),
        pair("Entries", &entries, &entries),
    ]
}

fn one_sided_summary_fields(summary: &ListSummary, side: SlotSide) -> Vec<DetailField> {
    let mut fields = Vec::new();
    let mut push = |name: &str, value: Option<String>| {
        let Some(value) = value else {
            return;
        };
        fields.push(match side {
            SlotSide::A => changed_field(name, Some(value), None),
            SlotSide::B => changed_field(name, None, Some(value)),
        });
    };
    push("List name", summary.name.clone());
    push("Tag", summary.tag.clone());
    push("Address", summary.address.clone());
    push("Entries", Some(summary.entries.to_string()));
    fields
}

fn entry_fields(entries: &[sclbench_cli::hmi::diff::EntryDiff], prefix: &str) -> Vec<DetailField> {
    entries
        .iter()
        .map(|entry| DetailField {
            name: entry_label(prefix, &entry.value),
            a: entry.a.as_ref().map(|t| text_rows_value(t)),
            b: entry.b.as_ref().map(|t| text_rows_value(t)),
            differs: true,
        })
        .collect()
}

pub(crate) fn not_understood_row(skipped: &NotUnderstoodRow) -> Row {
    let title = match (&skipped.name, skipped.number) {
        (Some(name), Some(number)) => match skipped.kind {
            "alarm" => format!("Alarm {number}"),
            "tag" => format!("Tag \"{name}\" [{number}]"),
            "text list" => format!("Text list \"{name}\" [{number}]"),
            _ => format!("{} \"{name}\" [{number}]", skipped.kind),
        },
        (Some(name), None) => format!("{} \"{name}\"", skipped.kind),
        (None, Some(number)) => match skipped.kind {
            "alarm" => format!("Alarm {number}"),
            _ => format!("{} {number}", skipped.kind),
        },
        (None, None) => skipped.kind.to_owned(),
    };
    let reason = skipped.reason.clone();
    let (a, b) = match skipped.side {
        "B" => (None, Some(reason.clone())),
        _ => (Some(reason.clone()), None),
    };
    let mut fields = vec![
        changed_field("Reason", a, b),
        both_field("Kind", skipped.kind.to_owned(), skipped.kind.to_owned()),
    ];
    if let Some(section) = &skipped.section {
        fields.push(both_field(
            "Record section",
            section.clone(),
            section.clone(),
        ));
    }
    row(
        title,
        format!("{} · not understood", skipped.reason),
        Pill::NotUnderstood,
        fields,
        false,
        None,
    )
}

/// Quotes a text and marks leading, trailing and repeated spaces with `·`
/// so a difference that only changes whitespace remains visible.
pub(super) fn quote_visible_spaces(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::from("\"");
    for (index, &ch) in chars.iter().enumerate() {
        if ch == ' ' {
            let leading = chars[..index].iter().all(|&c| c == ' ');
            let trailing = chars[index + 1..].iter().all(|&c| c == ' ');
            let repeated =
                (index > 0 && chars[index - 1] == ' ') || chars.get(index + 1) == Some(&' ');
            out.push(if leading || trailing || repeated {
                '·'
            } else {
                ' '
            });
        } else {
            out.push(ch);
        }
    }
    out.push('"');
    out
}

pub(crate) fn not_understood_summary(rows: &[&NotUnderstoodRow]) -> Option<String> {
    if rows.is_empty() {
        return None;
    }
    let count_a = rows.iter().filter(|row| row.side == "A").count();
    let count_b = rows.len() - count_a;
    Some(format!(
        "{} not understood (A {count_a}, B {count_b})",
        rows.len()
    ))
}
