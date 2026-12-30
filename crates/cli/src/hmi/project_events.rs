//! Text and JSON views of key events read from a WinCC flexible `.hmi`
//! project database.

use sclbench_hmi::wincc::{Database, KeyEvent, ProjectEvents};
use sclbench_hmi::{Action, KeyEdge};
use std::collections::BTreeMap;

fn screen_names(data: &Database) -> BTreeMap<u32, String> {
    let mut names = BTreeMap::new();
    for screen in &data.screens {
        if let Ok(number) = u32::try_from(screen.number) {
            names.entry(number).or_insert_with(|| screen.name.clone());
        }
    }
    names
}

fn edge_text(edge: KeyEdge) -> &'static str {
    match edge {
        KeyEdge::Press => "press",
        KeyEdge::Release => "release",
    }
}

fn action_text(action: &Action, names: &BTreeMap<u32, String>) -> String {
    match action {
        Action::ActivateScreen { screen_number } => match names.get(screen_number) {
            Some(name) => format!("ActivateScreen({screen_number}: {name})"),
            None => action.summary(),
        },
        Action::List(items) => items
            .iter()
            .map(|item| action_text(item, names))
            .collect::<Vec<_>>()
            .join("; "),
        Action::Protected { level, inner } => {
            format!("Protected(level={level}, {})", action_text(inner, names))
        }
        other => other.summary(),
    }
}

fn bindings_text(
    out: &mut String,
    indent: &str,
    bindings: &[KeyEvent],
    names: &BTreeMap<u32, String>,
) {
    use std::fmt::Write;
    for binding in bindings {
        let actions = binding
            .actions
            .iter()
            .map(|action| action_text(action, names))
            .collect::<Vec<_>>()
            .join("; ");
        let _ = writeln!(
            out,
            "{indent}{} {} (KeyCode {}): {}",
            binding.key_name,
            edge_text(binding.edge),
            binding.key_code,
            actions
        );
    }
}

pub fn text(out: &mut String, data: &Database) {
    use std::fmt::Write;
    let names = screen_names(data);
    let global_count = data
        .events
        .global
        .iter()
        .map(|group| group.bindings.len())
        .sum::<usize>();
    let screen_count = data.events.by_screen.len();
    let screen_word = if screen_count == 1 {
        "screen"
    } else {
        "screens"
    };
    let _ = writeln!(
        out,
        "Events (global {global_count}, {screen_count} {screen_word}, {} lifecycle not read):",
        data.events.lifecycle_not_read
    );
    for group in &data.events.global {
        let _ = writeln!(out, "  Global device {}:", group.device);
        bindings_text(out, "    ", &group.bindings, &names);
    }
    for screen in &data.events.by_screen {
        let _ = writeln!(
            out,
            "  Device {} #{} {}:",
            screen.device,
            screen.screen_number,
            one_line(&screen.screen_name)
        );
        bindings_text(out, "    ", &screen.bindings, &names);
    }
    for (reason, count) in &data.event_issues {
        let _ = writeln!(out, "  Event issue ({count}): {}", one_line(reason));
    }
}

fn bindings_json(bindings: &[KeyEvent], names: &BTreeMap<u32, String>) -> serde_json::Value {
    serde_json::Value::Array(
        bindings
            .iter()
            .map(|binding| {
                serde_json::json!({
                    "key_name": binding.key_name,
                    "key_code": binding.key_code,
                    "edge": edge_text(binding.edge),
                    "actions": binding
                        .actions
                        .iter()
                        .map(|action| action_text(action, names))
                        .collect::<Vec<_>>(),
                })
            })
            .collect(),
    )
}

pub fn json(events: &ProjectEvents, names: &BTreeMap<u32, String>) -> serde_json::Value {
    serde_json::json!({
        "global": events
            .global
            .iter()
            .map(|group| {
                serde_json::json!({
                    "device": group.device,
                    "bindings": bindings_json(&group.bindings, names),
                })
            })
            .collect::<Vec<_>>(),
        "by_screen": events
            .by_screen
            .iter()
            .map(|screen| {
                serde_json::json!({
                    "device": screen.device,
                    "screen_number": screen.screen_number,
                    "screen_name": screen.screen_name,
                    "bindings": bindings_json(&screen.bindings, names),
                })
            })
            .collect::<Vec<_>>(),
        "lifecycle_not_read": events.lifecycle_not_read,
    })
}

pub fn json_for(data: &Database) -> serde_json::Value {
    json(&data.events, &screen_names(data))
}

fn one_line(text: &str) -> String {
    text.replace('\n', "\\n")
}
