use super::super::{OnlineDiffView, WELL};
use crate::theme::*;
use gpui_kit::*;

impl OnlineDiffView {
    /// The old-name list of a block taken with positional names: sure and
    /// unsure groups with their counts, the callers, and the confirmation keys.
    /// The title and counts stay above, the buttons stay below, and only the
    /// rows scroll (wheel, Up/Down keep the cursor row in view).
    pub(super) fn code_panel(&self, code: &super::super::CodeNamesList) -> AnyElement {
        let mut body = div()
            .id("code-names")
            .flex()
            .flex_col()
            .gap(px(5.))
            .flex_1()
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
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(BODY_PX))
                    .text_color(c(INK))
                    .child(format!("Merged source for {}", code.block)),
            )
            .child(
                div()
                    .font_family(MONO)
                    .text_size(px(SMALL_PX))
                    .text_color(c(MUTED))
                    .child(format!("hash {}", code.hash)),
            )
            .child(body)
            .child(
                div().text_size(px(SMALL_PX)).text_color(c(MUTED)).child(
                    "Enter writes the merged source through STEP 7; Esc leaves it unchanged",
                ),
            )
            .into_any_element()
    }
}
