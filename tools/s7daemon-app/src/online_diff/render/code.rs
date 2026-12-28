use super::super::{OnlineDiffView, WELL};
use crate::theme::*;
use gpui_kit::*;

impl OnlineDiffView {
    /// The old-name list of a block taken with positional names: sure and
    /// unsure groups with their counts, the callers, and the confirmation keys.
    /// The title and counts stay above, the buttons stay below, and only the
    /// rows scroll (wheel, Up/Down keep the cursor row in view).
    pub(super) fn code_panel(
        &self,
        code: &super::super::CodeNamesList,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut body = div()
            .id("code-names")
            .flex()
            .flex_col()
            .gap(px(5.))
            .max_h(px(240.))
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.take_scroll)
            .child(
                div()
                    .text_size(px(SMALL_PX))
                    .text_color(c(GOOD))
                    .child(code.summary_line()),
            );
        if let Some(diff) = &code.first_difference
            && !diff.trim().is_empty()
        {
            body = body.child(
                div()
                    .font_family(MONO)
                    .text_size(px(SMALL_PX))
                    .text_color(c(WARN))
                    .child(format!("first difference: {diff}")),
            );
        }
        if !code.left_names.is_empty() {
            body = body.child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(SMALL_PX))
                    .text_color(c(WARN))
                    .child(format!("names left out ({})", code.left_names.len())),
            );
            for left in &code.left_names {
                let line = if left.old.is_empty() {
                    format!("{}: {}", left.positional, left.reason)
                } else {
                    format!("{} -> {}: {}", left.old, left.positional, left.reason)
                };
                body = body.child(
                    div()
                        .font_family(MONO)
                        .text_size(px(SMALL_PX))
                        .text_color(c(MUTED))
                        .child(line),
                );
            }
        }
        if !code.left_comments.is_empty() {
            body = body.child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(SMALL_PX))
                    .text_color(c(WARN))
                    .child(format!("comments left out ({})", code.left_comments.len())),
            );
            for left in &code.left_comments {
                body = body.child(
                    div()
                        .font_family(MONO)
                        .text_size(px(SMALL_PX))
                        .text_color(c(MUTED))
                        .child(format!("{}: {}", left.text, left.reason)),
                );
            }
        }
        let buttons = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                super::controls::bar_button("code-confirm", "Confirm", "Enter", true)
                    .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.confirm_code(cx))),
            )
            .child(
                super::controls::bar_button("code-cancel", "Cancel", "Esc", false)
                    .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.cancel_code(cx))),
            );
        div()
            .mt(px(8.))
            .p(px(10.))
            .rounded(px(6.))
            .bg(c(WELL))
            .border_1()
            .border_color(c(ACCENT))
            .flex()
            .flex_col()
            .gap(px(5.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(BODY_PX))
                    .text_color(c(INK))
                    .child(format!("Merged source for {}", code.block)),
            )
            .child(body)
            .child(buttons)
            .into_any_element()
    }
}
