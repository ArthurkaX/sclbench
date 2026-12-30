//! Screen and global key/widget event bindings: bindings paired by key or
//! widget and trigger, duplicates in order, actions naming screens and tags,
//! never internal record indexes.

use super::super::model::{EventBinding, Model, event_action_text};
use super::NotCompared;
use sclbench_hmi::Action;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize)]
pub struct EventRow {
    pub screen: Option<String>,
    pub key: String,
    pub trigger: String,
    pub a: Option<String>,
    pub b: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EventDiff {
    pub in_both: usize,
    pub only_a: usize,
    pub only_b: usize,
    pub differs: usize,
    pub rows: Vec<EventRow>,
    #[serde(skip)]
    pub unread_a: usize,
    #[serde(skip)]
    pub unread_b: usize,
    #[serde(skip)]
    pub unread_sections: BTreeSet<String>,
}

impl EventDiff {
    pub(super) fn unread_action_row(&self) -> Option<String> {
        if self.unread_a + self.unread_b == 0 {
            return None;
        }
        let count = match self.unread_a == self.unread_b {
            true => self.unread_a.to_string(),
            false => format!("{} in A, {} in B", self.unread_a, self.unread_b),
        };
        let sections = self
            .unread_sections
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        let action = if count == "1" {
            "event action"
        } else {
            "event actions"
        };
        Some(format!(
            "parameters not compared in {count} {action} ({sections})"
        ))
    }
}

fn actions_label(actions: &[String]) -> String {
    match actions.is_empty() {
        true => "(no action)".to_owned(),
        false => actions.join("; "),
    }
}

fn screen_who(screen: &super::super::model::Screen) -> String {
    match screen.number {
        Some(number) => format!("screen {number} {}", screen.name),
        None => format!("screen {}", screen.name),
    }
}

/// A panel may repeat global template bindings on an unnumbered overview
/// screen. Leave out only the bindings that equal a global one; every other
/// binding still takes part in the comparison.
fn panel_screen_events(panel: &Model, screen: &super::super::model::Screen) -> Vec<EventBinding> {
    let all = || screen.events.iter();
    if screen.number.is_some() {
        return all().cloned().collect();
    }
    let mut used_global = vec![false; panel.global_events.len()];
    let mut out = Vec::new();
    for binding in all() {
        let matched = panel
            .global_events
            .iter()
            .enumerate()
            .position(|(index, global)| !used_global[index] && global == binding);
        match matched {
            Some(index) => used_global[index] = true,
            None => out.push(binding.clone()),
        }
    }
    out
}

fn compare_bindings(
    screen: Option<&str>,
    left: &[EventBinding],
    right: &[EventBinding],
    left_unread: bool,
    right_unread: bool,
    diff: &mut EventDiff,
) {
    let mut used = vec![false; right.len()];
    for binding in left {
        let found = right.iter().enumerate().position(|(index, other)| {
            !used[index] && other.key == binding.key && other.trigger == binding.trigger
        });
        match found {
            Some(index) => {
                used[index] = true;
                diff.in_both += 1;
                let other = &right[index];
                for section in &binding.unread_sections {
                    diff.unread_a += 1;
                    diff.unread_sections.insert(section.clone());
                }
                for section in &other.unread_sections {
                    diff.unread_b += 1;
                    diff.unread_sections.insert(section.clone());
                }
                if binding.actions != other.actions {
                    diff.differs += 1;
                    diff.rows.push(EventRow {
                        screen: screen.map(str::to_owned),
                        key: binding.key.clone(),
                        trigger: binding.trigger.clone(),
                        a: Some(actions_label(&binding.actions)),
                        b: Some(actions_label(&other.actions)),
                    });
                }
            }
            None if right_unread => {
                // An event missing on a side that has an unread event may be
                // that event; the unread row already reports it as not compared.
            }
            None => {
                diff.only_a += 1;
                diff.rows.push(EventRow {
                    screen: screen.map(str::to_owned),
                    key: binding.key.clone(),
                    trigger: binding.trigger.clone(),
                    a: Some(actions_label(&binding.actions)),
                    b: None,
                });
            }
        }
    }
    for (index, binding) in right.iter().enumerate() {
        if used[index] {
            continue;
        }
        if left_unread {
            continue;
        }
        diff.only_b += 1;
        diff.rows.push(EventRow {
            screen: screen.map(str::to_owned),
            key: binding.key.clone(),
            trigger: binding.trigger.clone(),
            a: None,
            b: Some(actions_label(&binding.actions)),
        });
    }
}

#[derive(Default)]
struct PanelCompilerNotes {
    protected_levels: BTreeSet<u32>,
    ack_addition: bool,
    default_ack: bool,
    default_show_alarm: bool,
}

/// Compiler and panel-runtime additions that wrap or follow an action already
/// present in the project.
///
/// Evidence from paired same-project `.hmi`/panel backups:
/// - `Protected(level=1, X)` and `Protected(level=2, X)` in the panel action
///   record correspond to `X` in the project key event; the level is the access
///   level of the wrapping `SECURITY_MONITO` record, not a separate action.
/// - On an `ACK` press, the panel action record has one `QuitMessage`
///   (`AcknowledgeAlarm()`) at the end, after the project's
///   `SetTagValue(..., 2)` action; the project event has no such extra
///   function call. On release, repeated, or not at the end it is a real
///   difference.
fn flatten_panel_actions(actions: &[Action], notes: &mut PanelCompilerNotes) -> Vec<Action> {
    let mut out = Vec::new();
    for action in actions {
        match action {
            Action::List(items) => out.extend(flatten_panel_actions(items, notes)),
            Action::Protected { level, inner } => {
                notes.protected_levels.insert(*level);
                out.extend(flatten_panel_actions(std::slice::from_ref(inner), notes));
            }
            other => out.push(other.clone()),
        }
    }
    out
}

fn compiler_added_panel_actions(
    actions: &[Action],
    key: &str,
    press: bool,
    notes: &mut PanelCompilerNotes,
) -> Vec<Action> {
    let mut out = flatten_panel_actions(actions, notes);
    if key == "ACK" && press {
        let quit_count = out
            .iter()
            .filter(|action| matches!(action, Action::QuitMessage))
            .count();
        let after_set_value_two = matches!(
            out.get(out.len().saturating_sub(2)),
            Some(Action::SetTagValue { value, .. }) if *value == 2.0
        );
        if quit_count == 1 && matches!(out.last(), Some(Action::QuitMessage)) && after_set_value_two
        {
            out.pop();
            notes.ack_addition = true;
        }
    }
    out
}

fn flatten_project_actions(actions: &[Action]) -> Vec<Action> {
    let mut out = Vec::new();
    for action in actions {
        match action {
            Action::List(items) => out.extend(flatten_project_actions(items)),
            other => out.push(other.clone()),
        }
    }
    out
}

fn binding_edge(trigger: &str) -> &str {
    trigger.split_whitespace().next().unwrap_or(trigger)
}

fn has_binding(events: &[EventBinding], key: &str, edge: &str) -> bool {
    events
        .iter()
        .any(|binding| binding.key == key && binding_edge(&binding.trigger) == edge)
}

/// Drop the alarm bindings the compiler writes into the panel's global
/// template when the project defines nothing for that key and edge. They are
/// reported in one explanation, like the other compiler additions. A project
/// ACK action still compares.
fn filter_panel_default_globals(
    project: &[EventBinding],
    panel: &[EventBinding],
    notes: &mut PanelCompilerNotes,
) -> Vec<EventBinding> {
    panel
        .iter()
        .filter(|binding| {
            if binding_edge(&binding.trigger) != "press" {
                return true;
            }
            if binding.key == "ACK"
                && !has_binding(project, "ACK", "press")
                && matches!(binding.raw_actions.as_slice(), [Action::QuitMessage])
            {
                notes.default_ack = true;
                return false;
            }
            if binding.key == "mod30+VK_48"
                && !has_binding(project, "mod30+VK_48", "press")
                && matches!(
                    binding.raw_actions.as_slice(),
                    [Action::MessageWindow { op: 6, .. }]
                )
            {
                notes.default_show_alarm = true;
                return false;
            }
            true
        })
        .cloned()
        .collect()
}

/// Equivalence that cannot be proven from the records we read. These two
/// panel actions are named separately and stay `not compared`; never map them
/// to their project function names by guesswork.
fn unproved_action_equivalence(project: &str, panel: &str) -> Option<&'static str> {
    match (project, panel) {
        ("Other(Logoff)", "SecuritySkipped(FUNC_SETPASSWOR)") => {
            Some("Logoff against the skipped security record")
        }
        ("Other(ClearAlarmBufferProtoolLegacy)", "ClearMessages()") => {
            Some("ClearAlarmBufferProtoolLegacy against ClearMessages")
        }
        _ => None,
    }
}

fn model_screen_names(model: &Model) -> BTreeMap<u32, String> {
    model
        .screens
        .iter()
        .filter_map(|screen| screen.number.map(|number| (number, screen.name.clone())))
        .collect()
}

fn normalized_labels(
    binding: &EventBinding,
    panel: bool,
    notes: &mut PanelCompilerNotes,
    screen_names: &BTreeMap<u32, String>,
) -> Vec<String> {
    let actions = if panel {
        compiler_added_panel_actions(
            &binding.raw_actions,
            &binding.key,
            binding_edge(&binding.trigger) == "press",
            notes,
        )
    } else {
        flatten_project_actions(&binding.raw_actions)
    };
    if binding.raw_actions.is_empty() && !binding.actions.is_empty() {
        return binding.actions.clone();
    }
    actions
        .iter()
        .map(|action| event_action_text(action, screen_names))
        .collect()
}

enum CrossBindingResult {
    Equal,
    NotCompared(Vec<&'static str>),
    Differs,
}

fn compare_normalized_actions(project: &[String], panel: &[String]) -> CrossBindingResult {
    if project == panel {
        return CrossBindingResult::Equal;
    }
    if project.len() != panel.len() {
        return CrossBindingResult::Differs;
    }
    let mut reasons = Vec::new();
    for (left, right) in project.iter().zip(panel.iter()) {
        if left == right {
            continue;
        }
        match unproved_action_equivalence(left, right) {
            Some(reason) => reasons.push(reason),
            None => return CrossBindingResult::Differs,
        }
    }
    match reasons.is_empty() {
        true => CrossBindingResult::Differs,
        false => CrossBindingResult::NotCompared(reasons),
    }
}

#[allow(clippy::too_many_arguments)]
fn compare_bindings_cross(
    screen: Option<&str>,
    left: &[EventBinding],
    right: &[EventBinding],
    left_panel: bool,
    right_panel: bool,
    left_unread: bool,
    right_unread: bool,
    screen_names_left: &BTreeMap<u32, String>,
    screen_names_right: &BTreeMap<u32, String>,
    notes: &mut PanelCompilerNotes,
    unproved: &mut BTreeMap<&'static str, usize>,
    diff: &mut EventDiff,
) {
    let mut used = vec![false; right.len()];
    for binding in left {
        let found = right.iter().enumerate().position(|(index, other)| {
            !used[index]
                && other.key == binding.key
                && binding_edge(&other.trigger) == binding_edge(&binding.trigger)
        });
        match found {
            Some(index) => {
                used[index] = true;
                diff.in_both += 1;
                let other = &right[index];
                for section in &binding.unread_sections {
                    diff.unread_a += 1;
                    diff.unread_sections.insert(section.clone());
                }
                for section in &other.unread_sections {
                    diff.unread_b += 1;
                    diff.unread_sections.insert(section.clone());
                }
                let left_labels = normalized_labels(binding, left_panel, notes, screen_names_left);
                let right_labels = normalized_labels(other, right_panel, notes, screen_names_right);
                let (project_labels, panel_labels) = if left_panel {
                    (&right_labels, &left_labels)
                } else {
                    (&left_labels, &right_labels)
                };
                match compare_normalized_actions(project_labels, panel_labels) {
                    CrossBindingResult::Equal => {}
                    CrossBindingResult::NotCompared(reasons) => {
                        for reason in reasons {
                            *unproved.entry(reason).or_insert(0) += 1;
                        }
                    }
                    CrossBindingResult::Differs => {
                        diff.differs += 1;
                        diff.rows.push(EventRow {
                            screen: screen.map(str::to_owned),
                            key: binding.key.clone(),
                            trigger: binding.trigger.clone(),
                            a: Some(actions_label(&left_labels)),
                            b: Some(actions_label(&right_labels)),
                        });
                    }
                }
            }
            None if right_unread => {}
            None => {
                diff.only_a += 1;
                diff.rows.push(EventRow {
                    screen: screen.map(str::to_owned),
                    key: binding.key.clone(),
                    trigger: binding.trigger.clone(),
                    a: Some(actions_label(&binding.actions)),
                    b: None,
                });
            }
        }
    }
    for (index, binding) in right.iter().enumerate() {
        if used[index] {
            continue;
        }
        if left_unread {
            continue;
        }
        diff.only_b += 1;
        diff.rows.push(EventRow {
            screen: screen.map(str::to_owned),
            key: binding.key.clone(),
            trigger: binding.trigger.clone(),
            a: None,
            b: Some(actions_label(&binding.actions)),
        });
    }
}

pub(super) struct EventComparison {
    pub diff: EventDiff,
    pub not_compared: Vec<NotCompared>,
    pub explanations: Vec<String>,
}

fn empty_diff() -> EventDiff {
    EventDiff {
        in_both: 0,
        only_a: 0,
        only_b: 0,
        differs: 0,
        rows: Vec::new(),
        unread_a: 0,
        unread_b: 0,
        unread_sections: BTreeSet::new(),
    }
}

fn wrap_event_diff(diff: EventDiff) -> EventComparison {
    EventComparison {
        diff,
        not_compared: Vec::new(),
        explanations: Vec::new(),
    }
}

fn widget_event_key(widget: &super::super::model::WidgetModel) -> String {
    if let Some(name) = &widget.name {
        return name.clone();
    }
    if let Some(caption) = widget
        .captions
        .iter()
        .find(|caption| !caption.text.trim().is_empty())
    {
        return caption.text.trim().to_owned();
    }
    if let Some(rect) = &widget.rect {
        return format!("{} {}", widget.kind, rect.label());
    }
    widget.kind.clone()
}

fn widget_pair_key(
    a: &super::super::model::WidgetModel,
    b: &super::super::model::WidgetModel,
) -> String {
    if a.name.is_some() {
        widget_event_key(a)
    } else if b.name.is_some() {
        widget_event_key(b)
    } else {
        widget_event_key(a)
    }
}

fn widget_events_with_key(
    widget: &super::super::model::WidgetModel,
    key: &str,
) -> Vec<EventBinding> {
    widget
        .events
        .iter()
        .map(|binding| {
            let mut binding = binding.clone();
            binding.key = key.to_owned();
            binding
        })
        .collect()
}

pub(super) fn compare_events(
    a: &Model,
    b: &Model,
    screen_pairs: &[(usize, usize)],
    widget_pairs: &[(usize, usize, usize, usize)],
) -> EventComparison {
    let a_panel = a.format.is_panel();
    let b_panel = b.format.is_panel();
    if a_panel && b_panel {
        let mut diff = empty_diff();
        compare_bindings(
            None,
            &a.global_events,
            &b.global_events,
            false,
            false,
            &mut diff,
        );
        for &(ai, bi) in screen_pairs {
            let (Some(screen_a), Some(screen_b)) = (a.screens.get(ai), b.screens.get(bi)) else {
                continue;
            };
            let who = screen_who(screen_a);
            compare_bindings(
                Some(&who),
                &screen_a.events,
                &screen_b.events,
                false,
                false,
                &mut diff,
            );
        }
        for &(ai, wa, bi, wb) in widget_pairs {
            let (Some(screen_a), Some(screen_b)) = (a.screens.get(ai), b.screens.get(bi)) else {
                continue;
            };
            let (Some(widget_a), Some(widget_b)) = (
                screen_a.widget_details.get(wa),
                screen_b.widget_details.get(wb),
            ) else {
                continue;
            };
            let who = screen_who(screen_a);
            let key = widget_pair_key(widget_a, widget_b);
            let left = widget_events_with_key(widget_a, &key);
            let right = widget_events_with_key(widget_b, &key);
            let left_unread = !widget_a.unread_events.is_empty();
            let right_unread = !widget_b.unread_events.is_empty();
            compare_bindings(
                Some(&who),
                &left,
                &right,
                left_unread,
                right_unread,
                &mut diff,
            );
        }
        return wrap_event_diff(diff);
    }
    let mut diff = empty_diff();
    let mut notes = PanelCompilerNotes::default();
    let mut unproved: BTreeMap<&'static str, usize> = BTreeMap::new();
    let names_a = model_screen_names(a);
    let names_b = model_screen_names(b);
    let a_global;
    let b_global;
    let (a_global, b_global): (&[EventBinding], &[EventBinding]) = if a_panel {
        a_global = filter_panel_default_globals(&b.global_events, &a.global_events, &mut notes);
        (&a_global, &b.global_events)
    } else if b_panel {
        b_global = filter_panel_default_globals(&a.global_events, &b.global_events, &mut notes);
        (&a.global_events, &b_global)
    } else {
        (&a.global_events, &b.global_events)
    };
    compare_bindings_cross(
        None,
        a_global,
        b_global,
        a_panel,
        b_panel,
        false,
        false,
        &names_a,
        &names_b,
        &mut notes,
        &mut unproved,
        &mut diff,
    );
    for &(ai, bi) in screen_pairs {
        let (Some(screen_a), Some(screen_b)) = (a.screens.get(ai), b.screens.get(bi)) else {
            continue;
        };
        let who = screen_who(screen_a);
        // A panel Overview may duplicate global template bindings; the
        // project keeps those on the Template screen and already compared
        // them as global events. Only equal duplicates are left out.
        let a_filtered;
        let a_events: &[EventBinding] = if a_panel {
            a_filtered = panel_screen_events(a, screen_a);
            &a_filtered
        } else {
            &screen_a.events
        };
        let b_filtered;
        let b_events: &[EventBinding] = if b_panel {
            b_filtered = panel_screen_events(b, screen_b);
            &b_filtered
        } else {
            &screen_b.events
        };
        compare_bindings_cross(
            Some(&who),
            a_events,
            b_events,
            a_panel,
            b_panel,
            false,
            false,
            &names_a,
            &names_b,
            &mut notes,
            &mut unproved,
            &mut diff,
        );
    }
    for &(ai, wa, bi, wb) in widget_pairs {
        let (Some(screen_a), Some(screen_b)) = (a.screens.get(ai), b.screens.get(bi)) else {
            continue;
        };
        let (Some(widget_a), Some(widget_b)) = (
            screen_a.widget_details.get(wa),
            screen_b.widget_details.get(wb),
        ) else {
            continue;
        };
        let side_unread = |model: &Model,
                           screen: &super::super::model::Screen,
                           widget: &super::super::model::WidgetModel,
                           panel: bool| {
            if panel {
                !widget.unread_events.is_empty()
            } else {
                !model.item_scripts_known
                    || widget.name.as_ref().is_some_and(|name| {
                        model
                            .unread_item_event_keys
                            .contains(&(screen.name.clone(), name.clone()))
                    })
            }
        };
        let a_unread = side_unread(a, screen_a, widget_a, a_panel);
        let b_unread = side_unread(b, screen_b, widget_b, b_panel);
        let who = screen_who(screen_a);
        let key = widget_pair_key(widget_a, widget_b);
        let a_widget_events = widget_events_with_key(widget_a, &key);
        let b_widget_events = widget_events_with_key(widget_b, &key);
        compare_bindings_cross(
            Some(&who),
            &a_widget_events,
            &b_widget_events,
            a_panel,
            b_panel,
            a_unread,
            b_unread,
            &names_a,
            &names_b,
            &mut notes,
            &mut unproved,
            &mut diff,
        );
    }
    let not_compared = unproved
        .into_iter()
        .map(|(reason, count)| NotCompared {
            what: format!(
                "{count} event action{} not compared: {reason}",
                if count == 1 { "" } else { "s" }
            ),
            only_in: None,
            sections: vec!["events"],
        })
        .collect();
    let mut explanations = Vec::new();
    if !notes.protected_levels.is_empty() {
        let levels = notes
            .protected_levels
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        let list = levels.join(", ");
        if levels.len() == 1 {
            explanations.push(format!(
                "Access level ({list}) around an action exists only on the panel and is not counted."
            ));
        } else {
            explanations.push(format!(
                "Access levels ({list}) around an action exist only on the panel and are not counted."
            ));
        }
    }
    if notes.ack_addition {
        explanations.push(
            "The alarm acknowledgement after ACK is added on the panel and is not counted."
                .to_owned(),
        );
    }
    if notes.default_ack || notes.default_show_alarm {
        let (default, verb) = match (notes.default_ack, notes.default_show_alarm) {
            (true, true) => (
                "The default ACK AcknowledgeAlarm and mod30+VK_48 ShowAlarmWindow bindings",
                "are",
            ),
            (true, false) => ("The default ACK AcknowledgeAlarm binding", "is"),
            (false, _) => ("The default mod30+VK_48 ShowAlarmWindow binding", "is"),
        };
        explanations.push(format!(
            "{default} {verb} added on the panel and not counted."
        ));
    }
    EventComparison {
        diff,
        not_compared,
        explanations,
    }
}
