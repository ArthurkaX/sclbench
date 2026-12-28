use super::BAD;
use crate::theme::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use s7daemon::desktop::online_diff::{Block, Origin, SourceState, State, Status, Verdict};

pub(super) fn block_status_label(origin: Origin, block: &Block, ignore_time: bool) -> String {
    match (origin, block.status_when(ignore_time)) {
        (Origin::Step7, Status::OnlyCpu) => "only in STEP 7".into(),
        (Origin::Step7, Status::OnlyOffline) => "only on disk".into(),
        _ => block.status_label_when_in(origin, ignore_time),
    }
}

/// The second line of a list row: only what the group label at the right does not already say
/// (`equal` once, not twice; `only CPU` once, not `only CPU` and `only in CPU`).
pub(super) fn block_status_detail(origin: Origin, block: &Block, ignore_time: bool) -> String {
    let detail = block_status_label(origin, block, ignore_time);
    if detail == origin.status_label(block.status_when(ignore_time))
        || matches!(
            block.verdict,
            Verdict::OnlyCpu | Verdict::OnlyOffline | Verdict::NoText
        )
    {
        String::new()
    } else {
        detail
    }
}

pub(super) fn status_tone(status: Status) -> u32 {
    match status {
        Status::Equal => GOOD,
        Status::Differs => BAD,
        Status::Values => WARN,
        Status::OnlyCpu => ACCENT,
        Status::OnlyOffline => MUTED,
        Status::NoText => MUTED,
    }
}

pub(super) fn source_tone(state: SourceState) -> u32 {
    match state {
        SourceState::Match => GOOD,
        SourceState::Stale => BAD,
        SourceState::Absent => FAINT,
        SourceState::Unchecked => MUTED,
    }
}

pub(super) fn source_text(state: SourceState, file: Option<&str>) -> String {
    match file {
        Some(f) => format!("source: {} ({f})", state.label()),
        None => format!("source: {}", state.label()),
    }
}

pub(super) fn connection_tone(state: &State) -> u32 {
    match state {
        State::Loading => WARN,
        State::Connected(_) => GOOD,
        State::NoConnection(_) | State::Failed(_) => BAD,
    }
}

/// A small pill with a dot, as the quick window's online pill.
pub(super) fn connection_pill(state: &State, origin: Origin) -> impl IntoElement {
    let tone = connection_tone(state);
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .h(px(24.))
        .px(px(10.))
        .rounded(px(12.))
        .bg(rgba((tone << 8) | 40))
        .flex_shrink_0()
        .child(div().size(px(7.)).rounded_full().bg(c(tone)))
        .child(
            div()
                .text_size(px(SMALL_PX))
                .text_color(c(tone))
                .child(origin.state_label(state).to_string()),
        )
}

pub(super) fn counter(label: &str, n: usize, tone: u32) -> impl IntoElement {
    div()
        .flex()
        .items_baseline()
        .gap(px(5.))
        .mr(px(14.))
        .font_family(MONO)
        .text_size(px(SMALL_PX))
        .child(div().text_color(c(tone)).child(n.to_string()))
        .child(div().text_color(c(MUTED)).child(label.to_string()))
}

/// A top-bar button: label and key, bordered; enabled when `on`.
pub(super) fn bar_button(id: &'static str, label: &str, key: &str, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(7.))
        .h(px(28.))
        .px(px(11.))
        .rounded(px(6.))
        .border_1()
        .border_color(c(if on { ACCENT } else { EDGE }))
        .bg(c(if on { BADGE } else { BACK }))
        .text_size(px(BODY_PX - 1.))
        .text_color(c(INK))
        .cursor_pointer()
        .hover(|s| s.border_color(c(ACCENT)))
        .child(label.to_string())
        .when(!key.is_empty(), |b| {
            b.child(
                div()
                    .font_family(MONO)
                    .text_size(px(SMALL_PX))
                    .text_color(c(MUTED))
                    .child(key.to_string()),
            )
        })
}

pub(super) fn field_row(
    label: &str,
    cpu: String,
    offline: String,
    differs: bool,
) -> impl IntoElement {
    let tone = if differs { WARN } else { INK };
    div()
        .flex()
        .items_start()
        .min_h(px(30.))
        .py(px(4.))
        .border_b_1()
        .border_color(c(RULE))
        .text_size(px(BODY_PX))
        .child(
            div()
                .w(px(150.))
                .flex_shrink_0()
                .text_color(c(MUTED))
                .child(label.to_string()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .px(px(8.))
                .font_family(MONO)
                .text_size(px(MONO_PX))
                .text_color(c(if differs { WARN } else { tone }))
                .whitespace_normal()
                .child(cpu),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .px(px(8.))
                .font_family(MONO)
                .text_size(px(MONO_PX))
                .text_color(c(if differs { WARN } else { INK }))
                .whitespace_normal()
                .child(offline),
        )
}

pub(super) fn or_dash(value: Option<&str>) -> String {
    value
        .filter(|v| !v.trim().is_empty())
        .map_or_else(|| "—".to_string(), str::to_string)
}

pub(super) fn size_text(size: Option<u32>) -> String {
    size.map_or_else(|| "—".to_string(), |n| format!("{n} bytes"))
}

/// A checkbox of the top bar with its label.
pub(super) fn check_box(id: &'static str, on: bool, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(7.))
        .cursor_pointer()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(16.))
                .rounded(px(3.))
                .border_1()
                .border_color(c(if on { ACCENT } else { EDGE }))
                .bg(c(if on { ACCENT } else { BACK }))
                .text_size(px(11.))
                .text_color(c(BACK))
                .child(if on { "✓" } else { "" }),
        )
        .child(
            div()
                .text_size(px(SMALL_PX))
                .text_color(c(if on { INK } else { MUTED }))
                .child(label),
        )
}
