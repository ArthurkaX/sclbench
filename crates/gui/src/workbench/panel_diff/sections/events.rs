use super::*;

pub(crate) fn events_section(diff: &EventDiff) -> Vec<Row> {
    let mut rows = Vec::new();
    for event in &diff.rows {
        let who = event.screen.as_deref().unwrap_or("Global");
        let edge = event
            .trigger
            .split_whitespace()
            .next()
            .unwrap_or(&event.trigger);
        let title = format!("{} {} · {who}", event.key, edge);
        let (pill, counts) = match (&event.a, &event.b) {
            (Some(_), Some(_)) => (Pill::Changed, true),
            (Some(_), None) => (Pill::OnlyA, true),
            (None, Some(_)) => (Pill::OnlyB, true),
            (None, None) => (Pill::Changed, true),
        };
        let subtitle = match (&event.a, &event.b) {
            (Some(a), Some(b)) => format!("{a} → {b}"),
            (Some(a), None) => format!("only in A: {a}"),
            (None, Some(b)) => format!("only in B: {b}"),
            (None, None) => "(no action)".to_owned(),
        };
        let screen_text = event.screen.clone().unwrap_or_else(|| "Global".to_owned());
        let fields = vec![
            both_field("Screen", &screen_text, &screen_text),
            both_field("Key / widget", &event.key, &event.key),
            both_field("Trigger", &event.trigger, &event.trigger),
            changed_field("Action(s)", event.a.clone(), event.b.clone()),
        ];
        rows.push(row(
            title,
            subtitle,
            pill,
            fields,
            counts,
            Some("Actions are compared by screen and tag name, not by internal table index."),
        ));
    }
    rows
}
