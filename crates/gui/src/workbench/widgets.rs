//! Small widgets shared by the views: headings, sections, label rows and
//! the stacked bar. A leaf module: it imports no panel.

use crate::guide::evidence::Kept;
use crate::sys::text::elapsed;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;

pub(crate) const LABEL_WIDTH: f32 = 150.;

pub(crate) fn heading(text: String, cx: &App) -> Div {
    div()
        .text_xl()
        .truncate()
        .text_color(cx.theme().foreground)
        .child(text)
}

pub(crate) fn section(title: &str, cx: &App) -> Div {
    v_flex()
        .gap_1()
        .p_3()
        .rounded_md()
        .border_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .pb_1()
                .text_color(cx.theme().primary)
                .child(title.to_owned()),
        )
}

/// A run's bar, drawn still: filled to `count` (0–100) when the work is counted, else a fixed
/// short marker (the elapsed time beside it, drawn again once a second, says it lives; no frame
/// animation, which on a machine without a graphics card takes the processor from the work).
pub(crate) fn progress_bar(
    id: impl Into<ElementId>,
    count: Option<f32>,
    cx: &App,
) -> Stateful<Div> {
    let color = cx.theme().progress_bar;
    let track = div()
        .id(id)
        .w_full()
        .h(px(6.))
        .rounded_full()
        .overflow_hidden()
        .bg(color.opacity(0.2));
    match count {
        Some(value) => track.child(
            div()
                .h_full()
                .w(relative((value / 100.0).clamp(0.0, 1.0)))
                .rounded_full()
                .bg(color),
        ),
        None => track.relative().child(
            div()
                .absolute()
                .top_0()
                .left(relative(0.325))
                .right(relative(0.325))
                .h_full()
                .rounded_full()
                .bg(color),
        ),
    }
}

/// A run going on: its bar, and under it what it does and for how long (`Building the sources ·
/// 1 min 05 s`); the view is drawn again each second while it runs.
pub(crate) fn busy(
    id: impl Into<ElementId>,
    words: impl Into<SharedString>,
    count: Option<f32>,
    cx: &App,
) -> Div {
    v_flex()
        .gap_1()
        .w_full()
        .child(progress_bar(id, count, cx))
        .child(div().text_sm().child(words.into()))
}

/// `Reading the ledger · 3 s`: what a run does and how long it has, when its start is known.
pub(crate) fn since_words(doing: &str, since: Option<std::time::Instant>) -> String {
    match since {
        Some(at) => format!("{doing} · {}", elapsed(at.elapsed().as_secs())),
        None => doing.to_string(),
    }
}

pub(crate) fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

pub(crate) fn label_row(label: &str, value: impl Into<SharedString>) -> Div {
    h_flex()
        .gap_2()
        .text_sm()
        .child(div().w(px(LABEL_WIDTH)).flex_none().child(label.to_owned()))
        .child(div().flex_1().min_w_0().child(value.into()))
}

/// The files kept of one kind, each with what it gave.
pub(crate) fn kept_rows(kept: &[Kept]) -> Vec<Div> {
    let row = |k: &Kept| label_row(&k.name, k.gave.clone());
    kept.iter().map(row).collect()
}

/// A table cell `width` wide; a longer text is cut.
pub(crate) fn cell(width: f32, text: impl Into<SharedString>) -> Div {
    div()
        .w(px(width))
        .flex_none()
        .pr_2()
        .truncate()
        .child(text.into())
}

/// A stacked bar of `parts` (count, color) over `total`.
pub(crate) fn bar(parts: [(usize, Hsla); 3], total: usize) -> Div {
    let whole = total.max(1) as f32;
    let segments = parts
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, color)| div().h_full().w(relative(n as f32 / whole)).bg(color));
    h_flex()
        .w_full()
        .h(px(8.))
        .rounded_full()
        .overflow_hidden()
        .bg(parts_background())
        .children(segments)
}

fn parts_background() -> Hsla {
    hsla(0., 0., 0.5, 0.15)
}

/// A single-line field with a placeholder.
pub(crate) fn input(placeholder: &str, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    let placeholder = placeholder.to_owned();
    cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
}

/// The text of `field` without the spaces around it.
pub(crate) fn field_text(field: &Entity<InputState>, cx: &App) -> String {
    field.read(cx).value().trim().to_owned()
}

/// Puts `value` into the field.
pub(crate) fn set(entity: &Entity<InputState>, value: &str, window: &mut Window, cx: &mut App) {
    entity.update(cx, |input, cx| {
        input.set_value(value.to_owned(), window, cx)
    });
}

/// `field` with its buttons beside it. A click anywhere on the row puts the
/// caret into the field: the card's descriptions are long, and a click that
/// lands beside the box (or on the padding of the row) must not leave the
/// keystrokes with nothing.
pub(crate) fn field_row(
    field: &Entity<InputState>,
    buttons: impl IntoIterator<Item = Button>,
) -> Div {
    let focus = field.clone();
    h_flex()
        .gap_2()
        .child(div().flex_1().min_w_0().child(Input::new(field).small()))
        .children(buttons)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            // a click that landed on the field itself already focused it
            if !focus.read(cx).focus_handle(cx).is_focused(window) {
                focus.update(cx, |input, cx| input.focus(window, cx));
            }
        })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                rs_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    /// No frame-by-frame animation anywhere in the windows: a loading bar redraws every frame,
    /// and on a machine without a graphics card (VMs, remote desktops) that takes the processor
    /// from the work. The bars are drawn still and the elapsed time, refreshed once a second,
    /// shows a run lives.
    #[test]
    fn no_frame_animation_in_the_window() {
        let needles = [
            concat!(".loading", "(true)"),
            concat!("component::progress", "::Progress"),
            concat!("with_", "animation"),
            concat!("Animation", "::"),
            concat!("request_", "animation_frame"),
        ];
        let gui = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/s7daemon-app/src");
        let mut files = Vec::new();
        rs_files(&gui, &mut files);
        rs_files(&app, &mut files);
        let mut hits = Vec::new();
        for path in files {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            for (line, text) in text.lines().enumerate() {
                if needles.iter().any(|needle| text.contains(needle)) {
                    hits.push(format!("{}:{}: {text}", path.display(), line + 1));
                }
            }
        }
        assert!(
            hits.is_empty(),
            "per-frame animation in the window:\n{}",
            hits.join("\n")
        );
    }
}
