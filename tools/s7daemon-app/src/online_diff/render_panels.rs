use super::{
    BAD, DIFF_ACTIVE, DIFF_COMMENT, DIFF_COMMENT_INLINE, DIFF_INLINE, DIFF_INLINE_ACTIVE,
    DIFF_LINE, DIFFERS, WELL,
};
use crate::theme::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use s7daemon::desktop::online_diff::{Block, Origin};
use s7daemon::ops::review::{self, Line};

/// One row of the two-column text diff: a pair of lines with numbers, or a gap.
pub(super) fn diff_row(i: usize, line: &Line, active: bool) -> AnyElement {
    match line {
        Line::Gap(n) => div()
            .id(("diff-row", i))
            .flex()
            .items_center()
            .h(px(DIFF_LINE))
            .pl(px(44.))
            .text_color(c(FAINT))
            .child(format!("⋯ {n} line(s) alike"))
            .into_any_element(),
        Line::Pair {
            left,
            right,
            differs,
            comment_only,
            spans,
        } => div()
            .id(("diff-row", i))
            .flex()
            .min_h(px(DIFF_LINE))
            .when(*differs && *comment_only, |d| d.bg(c(DIFF_COMMENT)))
            .when(*differs && !*comment_only, |d| {
                d.bg(c(if active { DIFF_ACTIVE } else { DIFFERS }))
            })
            .child(diff_cell(
                left,
                true,
                spans.as_ref().map(|s| s.left.as_slice()),
                if *comment_only {
                    DIFF_COMMENT_INLINE
                } else if active {
                    DIFF_INLINE_ACTIVE
                } else {
                    DIFF_INLINE
                },
                *comment_only,
            ))
            .child(diff_cell(
                right,
                false,
                spans.as_ref().map(|s| s.right.as_slice()),
                if *comment_only {
                    DIFF_COMMENT_INLINE
                } else if active {
                    DIFF_INLINE_ACTIVE
                } else {
                    DIFF_INLINE
                },
                *comment_only,
            ))
            .into_any_element(),
    }
}

/// Both cells stretch to the height of the longer wrapped text. `spans` are the differing
/// byte ranges of the shown text, marked with a second, low-contrast tint inside the line.
pub(super) fn diff_cell(
    cell: &Option<(usize, String)>,
    border_right: bool,
    spans: Option<&[std::ops::Range<usize>]>,
    inline: u32,
    comment_only: bool,
) -> AnyElement {
    let (number, text) = cell
        .as_ref()
        .map_or((String::new(), String::new()), |(n, t)| {
            (n.to_string(), review::display_text(t))
        });
    let highlights = spans.unwrap_or(&[]).iter().cloned().map(|range| {
        (
            range,
            HighlightStyle {
                background_color: Some(c(inline)),
                ..Default::default()
            },
        )
    });
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .when(border_right, |d| d.border_r_1().border_color(c(RULE)))
        .child(
            div()
                .w(px(42.))
                .flex_shrink_0()
                .pr(px(6.))
                .text_right()
                .text_color(c(FAINT))
                .child(number),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .text_color(c(if comment_only { MUTED } else { INK }))
                .child(StyledText::new(text).with_highlights(highlights)),
        )
        .into_any_element()
}

pub(super) fn loading_panel(block: &Block, origin: Origin) -> AnyElement {
    let (what, detail) = match origin {
        Origin::Cpu => (
            format!(
                "Uploading {} from the CPU and decoding both sides…",
                block.block
            ),
            "The CPU is only read; the block goes into a temporary scratch copy.",
        ),
        Origin::Step7 => (
            format!("Reading {} from STEP 7 and the disk…", block.block),
            "Both sides are read from the compare views.",
        ),
        Origin::Upload => (
            format!("Reading {} from the project and the upload…", block.block),
            "Both sides are read from their files; nothing is uploaded.",
        ),
    };
    div()
        .mt(px(10.))
        .p(px(12.))
        .rounded(px(6.))
        .bg(c(WELL))
        .border_1()
        .border_color(c(RULE))
        .child(div().text_size(px(BODY_PX)).text_color(c(INK)).child(what))
        .child(
            div()
                .mt(px(6.))
                .text_size(px(SMALL_PX))
                .text_color(c(MUTED))
                .child(detail),
        )
        .into_any_element()
}

pub(super) fn error_panel(why: &str) -> AnyElement {
    div()
        .mt(px(8.))
        .p(px(10.))
        .rounded(px(6.))
        .bg(c(WELL))
        .border_1()
        .border_color(c(BAD))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(SMALL_PX))
                .text_color(c(BAD))
                .child("Could not show the difference"),
        )
        .child(
            div()
                .mt(px(6.))
                .font_family(MONO)
                .text_size(px(MONO_PX))
                .text_color(c(INK))
                .child(why.to_string()),
        )
        .into_any_element()
}

pub(super) fn hint_panel(block: &Block, origin: Origin) -> AnyElement {
    let text = match origin {
        Origin::Cpu => format!(
            "Press Enter or “Show difference” to upload {} from the CPU into a scratch copy and decode both sides.",
            block.block
        ),
        Origin::Step7 => format!(
            "Press Enter or “Show difference” to compare {} on disk and in STEP 7.",
            block.block
        ),
        Origin::Upload => format!(
            "Press Enter or “Show difference” to compare {} in the project and the upload.",
            block.block
        ),
    };
    div()
        .mt(px(8.))
        .p(px(10.))
        .rounded(px(6.))
        .bg(c(WELL))
        .border_1()
        .border_color(c(RULE))
        .child(
            div()
                .text_size(px(SMALL_PX))
                .text_color(c(MUTED))
                .child(text),
        )
        .into_any_element()
}
