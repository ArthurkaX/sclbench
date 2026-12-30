//! One comparison of the common model: tags paired by name then by address
//! and type, alarms by number, text lists by their entries, languages,
//! connections, and for two panels screens, limits and recipes.

mod alarms;
mod common;
mod events;
mod matching;
mod misc;
mod panels;
mod tags;
mod text_lists;

pub use alarms::*;
pub use common::{FieldPair, TextRow};
pub use events::*;
pub use misc::*;
pub use panels::*;
pub use tags::*;
pub use text_lists::*;

use super::model::Model;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize)]
pub struct FileSummary {
    pub path: String,
    pub format: &'static str,
    pub format_text: String,
    pub device: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Alike {
    pub tags_a: usize,
    pub tags_b: usize,
    pub tags_in_both: usize,
    pub tags_paired: usize,
    pub tags_renamed: usize,
    pub different_projects: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct NotCompared {
    pub what: String,
    pub only_in: Option<&'static str>,
    pub sections: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NotUnderstoodRow {
    pub side: &'static str,
    pub kind: &'static str,
    pub number: Option<i64>,
    pub name: Option<String>,
    pub section: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub a: FileSummary,
    pub b: FileSummary,
    pub alike: Alike,
    pub tags: TagDiff,
    pub alarms: AlarmDiff,
    pub text_lists: TextListDiff,
    pub languages: LanguageDiff,
    pub connections: ConnectionDiff,
    pub screens: Option<ScreenDiff>,
    pub events: Option<EventDiff>,
    pub limits: Option<LimitDiff>,
    pub recipes: Option<RecipeDiff>,
    /// Compiler or panel-runtime additions that are explained once instead of
    /// counted as differences.
    pub explanations: Vec<String>,
    pub not_compared: Vec<NotCompared>,
    pub not_understood: Vec<NotUnderstoodRow>,
    pub differs: bool,
    pub exit_code: u8,
}

const PANEL_ONLY: &[&str] = &[
    "recipes",
    "pictures",
    "dynamic links",
    "area pointers",
    "system areas",
    "LED assignments",
    "connection parameters",
    "tag cycle times and scaling",
    "tag access levels",
];

const PANEL_ONLY_KEYS: &[&str] = &[
    "recipes",
    "pictures",
    "dynamic_links",
    "area_pointers",
    "system_areas",
    "led_assignments",
    "connection_parameters",
    "tag_cycle_times_and_scaling",
    "tag_access_levels",
];

const PROJECT_ONLY_BEFORE: &[(&str, &str)] = &[
    ("comments", "comments"),
    ("alarm classes", "alarm_classes"),
    ("text list types and ranges", "text_list_types_and_ranges"),
    ("widget text-list links", "widget_text_list_links"),
];

const PANELS_NOT_COMPARED: &str = "pictures, dynamic links, area pointers, system areas, LED assignments, tag cycle times and scaling, tag access levels";

const PANELS_NOT_COMPARED_KEYS: &[&str] = &[
    "pictures",
    "dynamic_links",
    "area_pointers",
    "system_areas",
    "led_assignments",
    "tag_cycle_times_and_scaling",
    "tag_access_levels",
];

const BOTH_PROJECTS_NOT_COMPARED: &str = "recipes";
const BOTH_PROJECTS_KEYS: &[&str] = &["recipes"];

fn summary(model: &Model) -> FileSummary {
    FileSummary {
        path: model.path.clone(),
        format: model.format.key(),
        format_text: model.format_text.clone(),
        device: model.device.clone(),
    }
}

pub fn compare(a: &Model, b: &Model) -> Report {
    let not_understood = not_understood_rows(a, b);
    let tags = tags::compare_tags(a, b);
    let alarms = alarms::compare_alarms(a, b);
    let text_lists = text_lists::compare_text_lists(a, b);
    let languages = misc::compare_languages(a, b);
    let connections = misc::compare_connections(a, b);
    let screens = panels::compare_screens(a, b);
    let event_comparison = events::compare_events(a, b, &screens.pairs, &screens.widget_pairs);
    let events = Some(event_comparison.diff);
    let limits = Some(panels::compare_limits(a, b));
    let recipes =
        (a.format.is_panel() && b.format.is_panel()).then(|| panels::compare_recipes(a, b));
    let alike = Alike {
        tags_a: a.tags.len(),
        tags_b: b.tags.len(),
        tags_in_both: tags.exact,
        tags_paired: tags.in_both,
        tags_renamed: tags.renamed,
        different_projects: {
            let smallest = a.tags.len().min(b.tags.len());
            smallest > 0 && tags.in_both * 2 < smallest
        },
    };
    let tags_only_differs = tags.only_a - tags.internal_only_a + tags.only_b - tags.internal_only_b;
    let section_differs = |only_a: usize, only_b: usize, differs: usize| only_a + only_b + differs;
    let differs = tags_only_differs
        + tags.renamed
        + tags.address_differs
        + tags.type_differs
        + tags.connection_differs
        + alarms.only_a
        + alarms.only_b
        + alarms.trigger_differs
        + alarms.acknowledge_differs
        + alarms.text_differs
        + alarms.spaces_only
        + text_lists.probably
        + text_lists.not_paired
        + text_lists.only_a
        + text_lists.only_b
        + text_lists.entries_differ
        + languages.only_a
        + languages.only_b
        + languages.name_differs
        + connections.only_a
        + connections.only_b
        + connections.differs
        + events
            .as_ref()
            .map_or(0, |d| section_differs(d.only_a, d.only_b, d.differs))
        + section_differs(screens.only_a, screens.only_b, screens.differs)
        + limits
            .as_ref()
            .map_or(0, |d| section_differs(d.only_a, d.only_b, d.differs))
        + recipes
            .as_ref()
            .map_or(0, |d| section_differs(d.only_a, d.only_b, d.differs))
        > 0;
    let mut not_compared = not_compared(a, b);
    if screens.widgets_paired_in_order > 0 {
        not_compared.push(NotCompared {
            what: format!(
                "the nearest widget pairing limit was reached; {} widget pair{} paired in order",
                screens.widgets_paired_in_order,
                if screens.widgets_paired_in_order == 1 {
                    ""
                } else {
                    "s"
                }
            ),
            only_in: None,
            sections: vec!["screens"],
        });
    }
    not_compared.extend(animation_not_compared_rows(a, b));
    let unread_layers = panels::unread_layer_widgets(a, b, &screens.pairs);
    if unread_layers > 0 {
        let side = if a.format.is_panel() { "B" } else { "A" };
        not_compared.push(NotCompared {
            what: format!(
                "the layer of {} project widget{} is not compared with the panel",
                unread_layers,
                if unread_layers == 1 { "" } else { "s" }
            ),
            only_in: Some(side),
            sections: vec!["screens"],
        });
    }
    let ignored_overview_heights = panels::ignored_overview_heights(a, b, &screens.pairs);
    if ignored_overview_heights > 0 {
        not_compared.push(NotCompared {
            what: format!(
                "the height of {ignored_overview_heights} paired overview screen{} is ignored when the width matches",
                if ignored_overview_heights == 1 { "" } else { "s" }
            ),
            only_in: None,
            sections: vec!["screens"],
        });
    }
    not_compared.extend(event_comparison.not_compared);
    if let Some(what) = events.as_ref().and_then(EventDiff::unread_action_row) {
        not_compared.push(NotCompared {
            what,
            only_in: None,
            sections: vec!["events"],
        });
    }
    if let Some(row) = not_compared_panel_widget_kinds(a, b) {
        not_compared.push(row);
    }
    not_compared.extend(not_compared_reader_issues(a, b));
    not_compared.extend(not_compared_reader_warnings(a, b));
    not_compared.extend(not_compared_project_exclusions(a, b));
    if let Some(limits) = limits.as_ref().filter(|limits| limits.only_in_project > 0) {
        not_compared.push(NotCompared {
            what: format!(
                "limits only in the project, of tags on no screen that was read ({})",
                limits.only_in_project
            ),
            only_in: Some(if a.format.is_panel() { "B" } else { "A" }),
            sections: vec!["limits"],
        });
    }
    Report {
        a: summary(a),
        b: summary(b),
        alike,
        tags,
        alarms,
        text_lists,
        languages,
        connections,
        screens: Some(screens),
        events,
        limits,
        recipes,
        explanations: event_comparison.explanations,
        not_compared,
        not_understood,
        differs,
        exit_code: u8::from(differs),
    }
}

fn not_understood_rows(a: &Model, b: &Model) -> Vec<NotUnderstoodRow> {
    let side_a = a.not_understood.iter().map(|item| NotUnderstoodRow {
        side: "A",
        kind: item.kind,
        number: item.number,
        name: item.name.clone(),
        section: item.section.clone(),
        reason: item.reason.clone(),
    });
    let side_b = b.not_understood.iter().map(|item| NotUnderstoodRow {
        side: "B",
        kind: item.kind,
        number: item.number,
        name: item.name.clone(),
        section: item.section.clone(),
        reason: item.reason.clone(),
    });
    side_a.chain(side_b).collect()
}

pub(super) fn not_understood_count(model: &Model, kind: &str) -> usize {
    model
        .not_understood
        .iter()
        .filter(|item| item.kind == kind)
        .count()
}

fn not_compared_panel_widget_kinds(a: &Model, b: &Model) -> Option<NotCompared> {
    let (panel, side) = match (a.format.is_panel(), b.format.is_panel()) {
        (true, false) => (a, "A"),
        (false, true) => (b, "B"),
        _ => return None,
    };
    let supported = ["VIEW_OUT", "VIEW_IN", "VIEW_COMBOBOX", "VIEW_BUTTONS"];
    let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for screen in &panel.screens {
        for widget in &screen.widget_details {
            if !supported.contains(&widget.kind.as_str()) {
                *counts.entry(widget.kind.as_str()).or_insert(0) += 1;
            }
        }
    }
    if counts.is_empty() {
        return None;
    }
    let total: usize = counts.values().sum();
    let kinds = counts
        .iter()
        .map(|(kind, count)| format!("{kind} {count}"))
        .collect::<Vec<_>>()
        .join(", ");
    Some(NotCompared {
        what: format!("{total} panel widgets of kinds not read in .hmi projects ({kinds})"),
        only_in: Some(side),
        sections: vec!["screens"],
    })
}

fn count_text(count: usize, singular: &str, plural: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!("{count} {plural}")
    }
}

fn not_compared_project_exclusions(a: &Model, b: &Model) -> Vec<NotCompared> {
    let mut rows = Vec::new();
    for (model, side) in [(a, "A"), (b, "B")] {
        if model.format.is_panel() {
            continue;
        }
        for excluded in &model.exclusions.devices {
            let mut sections = Vec::new();
            if excluded.screens > 0 || excluded.widgets > 0 {
                sections.push("screens");
            }
            if excluded.events > 0 {
                sections.push("events");
            }
            rows.push(NotCompared {
                what: format!(
                    "device {}: {}, {}, {}",
                    excluded.device,
                    count_text(excluded.screens, "screen", "screens"),
                    count_text(excluded.widgets, "widget", "widgets"),
                    count_text(
                        excluded.events,
                        "key and button binding",
                        "key and button bindings"
                    ),
                ),
                only_in: Some(side),
                sections,
            });
        }
        if model.exclusions.template_screens > 0 || model.exclusions.template_widgets > 0 {
            rows.push(NotCompared {
                what: format!(
                    "template screen content: {}, {}",
                    count_text(
                        model.exclusions.template_screens,
                        "template screen",
                        "template screens"
                    ),
                    count_text(model.exclusions.template_widgets, "widget", "widgets"),
                ),
                only_in: Some(side),
                sections: vec!["screens"],
            });
        }
    }
    // The same exclusion on both sides is one line for the reader.
    let (in_a, in_b): (Vec<NotCompared>, Vec<NotCompared>) =
        rows.into_iter().partition(|row| row.only_in == Some("A"));
    let mut joined = Vec::new();
    for mut row in in_a {
        if in_b
            .iter()
            .any(|other| other.what == row.what && other.sections == row.sections)
        {
            row.only_in = None;
            row.what.push_str(" (the same count in both)");
        }
        joined.push(row);
    }
    let left: Vec<NotCompared> = in_b
        .into_iter()
        .filter(|row| {
            !joined.iter().any(|other| {
                other.only_in.is_none()
                    && other.what.starts_with(&row.what)
                    && other.sections == row.sections
            })
        })
        .collect();
    joined.extend(left);
    joined
}

/// What a `.hmi` reader could not take of one section, in one line: every
/// reason with its count, nothing dropped.
fn reader_issues_text(kind: &str, issues: &std::collections::BTreeMap<String, usize>) -> String {
    let total: usize = issues.values().sum();
    let reasons = issues
        .iter()
        .map(|(reason, count)| {
            let item = reason
                .strip_prefix("unsupported screen item \"")
                .and_then(|rest| rest.strip_suffix('"'));
            match item {
                Some("Softkey") => format!("Softkey labels {count} (key actions are read)"),
                Some(item) => format!("{item} {count}"),
                None => format!("{reason} {count}"),
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    let noun = count_text(total, "item", "items");
    format!("{noun} of the .hmi {kind} not read: {reasons}")
}

fn warning_section(table: &str) -> Option<&'static str> {
    match table {
        "HmiTagTable" | "HmiAddressTable" | "HmiDataTypeTable" => Some("tags"),
        "HmiScreenTable" | "HmiScreenItemTable" | "HmiDynamicTable" => Some("screens"),
        "HmiFunctionListTable"
        | "HmiFunctionListEntryTable"
        | "HmiParameterInstanceTable"
        | "HmiSystemFunctionTable" => Some("events"),
        "HmiConstValueTable" => Some("limits"),
        "HmiProjectLanguageTable" => Some("languages"),
        "HmiTextTable" | "HmiTextListTable" | "HmiTextImageRangeTable" => Some("text_lists"),
        "HmiMessageClassTable"
        | "HmiBitMessageTable"
        | "HmiAnalogMessageTable"
        | "HmiSystemMessageTable"
        | "S7HmiAlarmSMsgTable" => Some("alarms"),
        _ => None,
    }
}

fn warning_groups(
    warnings: &[sclbench_hmi::wincc::Warning],
) -> std::collections::BTreeMap<Option<&'static str>, Vec<String>> {
    let mut groups: std::collections::BTreeMap<Option<&'static str>, Vec<String>> =
        std::collections::BTreeMap::new();
    for warning in warnings {
        groups
            .entry(warning_section(warning.table))
            .or_default()
            .push(warning.to_string());
    }
    groups
}

fn warning_text(warnings: &[String]) -> String {
    let count = warnings.len();
    format!(
        "{} of the .hmi reader: {}",
        count_text(count, "warning", "warnings"),
        warnings.join("; ")
    )
}

fn not_compared_reader_warnings(a: &Model, b: &Model) -> Vec<NotCompared> {
    let both_projects = !a.format.is_panel() && !b.format.is_panel();
    let a_groups = warning_groups(&a.warnings);
    let b_groups = warning_groups(&b.warnings);
    if both_projects && a_groups == b_groups {
        return a_groups
            .into_iter()
            .map(|(section, warnings)| NotCompared {
                what: format!("{} (the same in both)", warning_text(&warnings)),
                only_in: None,
                sections: section.into_iter().collect(),
            })
            .collect();
    }
    let mut rows = Vec::new();
    for (model, side) in [(a, "A"), (b, "B")] {
        if model.format.is_panel() {
            continue;
        }
        for (section, warnings) in warning_groups(&model.warnings) {
            rows.push(NotCompared {
                what: warning_text(&warnings),
                only_in: Some(side),
                sections: section.into_iter().collect(),
            });
        }
    }
    rows
}

fn not_compared_reader_issues(a: &Model, b: &Model) -> Vec<NotCompared> {
    let both_projects = !a.format.is_panel() && !b.format.is_panel();
    let groups = [
        ("screens", &a.screen_issues, &b.screen_issues),
        ("events", &a.event_issues, &b.event_issues),
        ("limits", &a.limit_issues, &b.limit_issues),
    ];
    let mut rows = Vec::new();
    for (section, in_a, in_b) in groups {
        if both_projects && in_a == in_b {
            if !in_a.is_empty() {
                rows.push(NotCompared {
                    what: format!("{} (the same in both)", reader_issues_text(section, in_a)),
                    only_in: None,
                    sections: vec![section],
                });
            }
            continue;
        }
        for (issues, side) in [(in_a, "A"), (in_b, "B")] {
            if !issues.is_empty() {
                rows.push(NotCompared {
                    what: reader_issues_text(section, issues),
                    only_in: Some(side),
                    sections: vec![section],
                });
            }
        }
    }
    rows
}

fn button_events_one(model: &Model) -> Option<String> {
    if !model.item_scripts_known {
        Some("button events".into())
    } else if model.item_scripts_not_read == 0 {
        None
    } else {
        Some(format!("button events ({})", model.item_scripts_not_read))
    }
}

fn button_events_both(a: &Model, b: &Model) -> Option<String> {
    match (a.item_scripts_known, b.item_scripts_known) {
        (true, true) => {
            let (count_a, count_b) = (a.item_scripts_not_read, b.item_scripts_not_read);
            if count_a == 0 && count_b == 0 {
                None
            } else if count_a == count_b {
                Some(format!("button events ({count_a} in both)"))
            } else {
                Some(format!("button events ({count_a} in A, {count_b} in B)"))
            }
        }
        (false, false) => Some("button events".into()),
        (true, false) => Some(format!(
            "button events ({} in A, unknown in B)",
            a.item_scripts_not_read
        )),
        (false, true) => Some(format!(
            "button events (unknown in A, {} in B)",
            b.item_scripts_not_read
        )),
    }
}

fn project_only_row(button: Option<String>) -> (String, Vec<&'static str>) {
    let mut labels: Vec<&str> = Vec::new();
    let mut keys: Vec<&'static str> = Vec::new();
    for &(label, key) in PROJECT_ONLY_BEFORE {
        labels.push(label);
        keys.push(key);
    }
    if let Some(button) = button.as_deref() {
        labels.push(button);
        keys.push("button_events");
    }
    labels.push("screen lifecycle events");
    keys.push("screen_lifecycle_events");
    (labels.join(", "), keys)
}

fn panel_unread_event_details(model: &Model) -> Vec<(String, usize)> {
    if !model.format.is_panel() {
        return Vec::new();
    }
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for screen in &model.screens {
        for widget in &screen.widget_details {
            for reason in &widget.unread_events {
                *counts.entry(reason.clone()).or_default() += 1;
            }
        }
    }
    counts.into_iter().collect()
}

fn panel_unread_event_rows(a: &Model, b: &Model) -> Vec<NotCompared> {
    let mut rows = Vec::new();
    for (model, side) in [(a, "A"), (b, "B")] {
        let details = panel_unread_event_details(model);
        if details.is_empty() {
            continue;
        }
        let total: usize = details.iter().map(|(_, count)| *count).sum();
        let text = details
            .iter()
            .map(|(reason, count)| format!("{reason} ({count})"))
            .collect::<Vec<_>>()
            .join(", ");
        rows.push(NotCompared {
            what: format!("button events not read ({total}): {text}"),
            only_in: Some(side),
            sections: vec!["button_events"],
        });
    }
    rows
}

fn animation_not_compared_rows(a: &Model, b: &Model) -> Vec<NotCompared> {
    let mut rows = Vec::new();
    for (model, side) in [(a, "A"), (b, "B")] {
        let mut unknown: BTreeMap<String, usize> = BTreeMap::new();
        let mut unread_tags: BTreeMap<String, usize> = BTreeMap::new();
        let mut unread_appearance: BTreeMap<String, usize> = BTreeMap::new();
        let mut unread_visibility: BTreeMap<String, usize> = BTreeMap::new();
        let mut unread_enable: BTreeMap<String, usize> = BTreeMap::new();
        let mut unread_movement: BTreeMap<String, usize> = BTreeMap::new();
        for screen in &model.screens {
            for widget in &screen.widget_details {
                for wrap in &widget.wraps {
                    if !wrap.known {
                        *unknown.entry(wrap.kind.clone()).or_default() += 1;
                    } else if wrap.tag.is_none() {
                        *unread_tags.entry(wrap.kind.clone()).or_default() += 1;
                    }
                    if wrap.kind == "appearance"
                        && let Some(sclbench_hmi::AppearanceDetail::Unread(reason)) =
                            &wrap.appearance
                    {
                        *unread_appearance.entry(reason.clone()).or_default() += 1;
                    }
                    if let Some(detail) = &wrap.detail {
                        let reason = match detail {
                            sclbench_hmi::AnimationDetail::Visibility(detail) => {
                                detail.not_compared_reason()
                            }
                            _ => None,
                        };
                        if let Some(reason) = reason {
                            *unread_visibility.entry(reason).or_default() += 1;
                        }
                        let reason = match detail {
                            sclbench_hmi::AnimationDetail::Enable(detail) => {
                                detail.not_compared_reason()
                            }
                            _ => None,
                        };
                        if let Some(reason) = reason {
                            *unread_enable.entry(reason).or_default() += 1;
                        }
                        let reason = match detail {
                            sclbench_hmi::AnimationDetail::Movement(detail) => {
                                detail.not_compared_reason()
                            }
                            _ => None,
                        };
                        if let Some(reason) = reason {
                            *unread_movement.entry(reason).or_default() += 1;
                        }
                    }
                }
            }
        }
        let counts = |map: &BTreeMap<String, usize>| -> (usize, String) {
            let total: usize = map.values().sum();
            let details = map
                .iter()
                .map(|(name, count)| format!("{name} {count}"))
                .collect::<Vec<_>>()
                .join(", ");
            (total, details)
        };
        if !unknown.is_empty() {
            let (total, details) = counts(&unknown);
            rows.push(NotCompared {
                what: format!("animations not read ({total}): {details}"),
                only_in: Some(side),
                sections: vec!["screens"],
            });
        }
        if !unread_tags.is_empty() {
            let (total, details) = counts(&unread_tags);
            rows.push(NotCompared {
                what: format!("animation tags not read ({total}): {details}"),
                only_in: Some(side),
                sections: vec!["screens"],
            });
        }
        if !unread_appearance.is_empty() {
            let (total, details) = counts(&unread_appearance);
            rows.push(NotCompared {
                what: format!("appearance details not read ({total}): {details}"),
                only_in: Some(side),
                sections: vec!["screens"],
            });
        }
        for (name, map) in [
            ("visibility", &unread_visibility),
            ("enable", &unread_enable),
            ("movement", &unread_movement),
        ] {
            if !map.is_empty() {
                let (total, details) = counts(map);
                rows.push(NotCompared {
                    what: format!("{name} details not compared ({total}): {details}"),
                    only_in: Some(side),
                    sections: vec!["screens"],
                });
            }
        }
    }
    rows
}
fn not_compared(a: &Model, b: &Model) -> Vec<NotCompared> {
    let mut rows = match (a.format.is_panel(), b.format.is_panel()) {
        (false, true) => {
            let (what, sections) = project_only_row(button_events_one(a));
            vec![
                NotCompared {
                    what,
                    only_in: Some("A"),
                    sections,
                },
                NotCompared {
                    what: PANEL_ONLY.join(", "),
                    only_in: Some("B"),
                    sections: PANEL_ONLY_KEYS.to_vec(),
                },
            ]
        }
        (true, false) => {
            let (what, sections) = project_only_row(button_events_one(b));
            vec![
                NotCompared {
                    what: PANEL_ONLY.join(", "),
                    only_in: Some("A"),
                    sections: PANEL_ONLY_KEYS.to_vec(),
                },
                NotCompared {
                    what,
                    only_in: Some("B"),
                    sections,
                },
            ]
        }
        (true, true) => vec![NotCompared {
            what: PANELS_NOT_COMPARED.to_owned(),
            only_in: None,
            sections: PANELS_NOT_COMPARED_KEYS.to_vec(),
        }],
        (false, false) => {
            let (what, sections) = project_only_row(button_events_both(a, b));
            vec![
                NotCompared {
                    what,
                    only_in: None,
                    sections,
                },
                NotCompared {
                    what: BOTH_PROJECTS_NOT_COMPARED.to_owned(),
                    only_in: None,
                    sections: BOTH_PROJECTS_KEYS.to_vec(),
                },
            ]
        }
    };
    rows.extend(panel_unread_event_rows(a, b));
    rows
}
