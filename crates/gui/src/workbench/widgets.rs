//! Small widgets shared by the views: headings, sections, label rows and
//! the stacked bar. A leaf module: it imports no panel.

use gpui_kit::component::input::InputState;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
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

pub(crate) fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

pub(crate) fn label_row(label: &str, value: impl Into<SharedString>, _cx: &App) -> Div {
    h_flex()
        .gap_2()
        .text_sm()
        .child(div().w(px(LABEL_WIDTH)).flex_none().child(label.to_owned()))
        .child(div().flex_1().min_w_0().child(value.into()))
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

/// Puts `value` into the field.
pub(crate) fn set(entity: &Entity<InputState>, value: &str, window: &mut Window, cx: &mut App) {
    entity.update(cx, |input, cx| {
        input.set_value(value.to_owned(), window, cx)
    });
}

/// A click anywhere on the row puts the caret into its field: the card's
/// descriptions are long, and a click that lands beside the box (or on the
/// padding of the row) must not leave the keystrokes with nothing. The
/// listener is the caller's, so this leaf module knows no panel.
pub(crate) fn focus_row(row: Div, listener: impl Fn(&mut Window, &mut App) + 'static) -> Div {
    row.on_mouse_down(MouseButton::Left, move |_, window, cx| listener(window, cx))
}
