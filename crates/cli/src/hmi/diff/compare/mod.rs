//! One comparison of the common model: tags paired by name then by address
//! and type, alarms by number, text lists by their entries, languages,
//! connections, and for two panels screens, limits and recipes.

mod alarms;
mod common;
mod matching;
mod misc;
mod panels;
mod tags;
mod text_lists;

pub use alarms::*;
pub use common::{FieldPair, TextRow};
pub use misc::*;
pub use panels::*;
pub use tags::*;
pub use text_lists::*;

use super::model::Model;
use serde::Serialize;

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
    pub limits: Option<LimitDiff>,
    pub recipes: Option<RecipeDiff>,
    pub not_compared: Vec<NotCompared>,
    pub not_understood: Vec<NotUnderstoodRow>,
    pub differs: bool,
    pub exit_code: u8,
}

const PANEL_ONLY: &[&str] = &[
    "screens",
    "limits",
    "recipes",
    "events",
    "pictures",
    "dynamic links",
    "area pointers",
    "system areas",
    "LED assignments",
    "connection parameters",
    "tag cycle times and scaling",
    "tag access levels",
];

const PROJECT_ONLY: &[&str] = &["comments", "alarm classes", "text list types and ranges"];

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
    let (screens, limits, recipes) = match (a.format.is_panel(), b.format.is_panel()) {
        (true, true) => (
            Some(panels::compare_screens(a, b)),
            Some(panels::compare_limits(a, b)),
            Some(panels::compare_recipes(a, b)),
        ),
        _ => (None, None, None),
    };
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
        + screens
            .as_ref()
            .map_or(0, |d| section_differs(d.only_a, d.only_b, d.differs))
        + limits
            .as_ref()
            .map_or(0, |d| section_differs(d.only_a, d.only_b, d.differs))
        + recipes
            .as_ref()
            .map_or(0, |d| section_differs(d.only_a, d.only_b, d.differs))
        > 0;
    Report {
        a: summary(a),
        b: summary(b),
        alike,
        tags,
        alarms,
        text_lists,
        languages,
        connections,
        screens,
        limits,
        recipes,
        not_compared: not_compared(a, b),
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

fn not_compared(a: &Model, b: &Model) -> Vec<NotCompared> {
    let joined = |items: &[&str]| items.join(", ");
    match (a.format.is_panel(), b.format.is_panel()) {
        (false, true) => vec![
            NotCompared {
                what: joined(PROJECT_ONLY),
                only_in: Some("A"),
            },
            NotCompared {
                what: joined(PANEL_ONLY),
                only_in: Some("B"),
            },
        ],
        (true, false) => vec![
            NotCompared {
                what: joined(PANEL_ONLY),
                only_in: Some("A"),
            },
            NotCompared {
                what: joined(PROJECT_ONLY),
                only_in: Some("B"),
            },
        ],
        (true, true) => vec![NotCompared {
            what: "events, pictures, dynamic links, area pointers, system areas, LED assignments, tag cycle times and scaling, tag access levels"
                .to_owned(),
            only_in: None,
        }],
        (false, false) => vec![NotCompared {
            what: joined(PROJECT_ONLY),
            only_in: None,
        }],
    }
}
