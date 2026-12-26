//! The pipeline view: the run ledger of the store, newest first, as the HTML
//! report's Pipeline section shows it. The words and the loading are the
//! report's own ([`sclbench_cli::report::pipeline`]); an opened run lists its
//! items in a virtualized list (an import holds hundreds) and a click on an
//! item that names a block opens that block.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{prelude::FluentBuilder as _, *};
use sclbench_cli::report::pipeline::{
    BlockOutcomes, RecordedRun, RunKind, Verdict, kind_label, verdict_label,
};
use sclbench_db::Run;
use std::collections::BTreeSet;

pub(crate) const ITEM_HEIGHT: f32 = 22.;
/// Items shown without scrolling the list of an opened run.
pub(crate) const ITEMS_SHOWN: usize = 12;

/// The runs of the ledger, while they are read on a background thread.
#[derive(Default)]
pub enum Ledger {
    #[default]
    Loading,
    Ready(Vec<RecordedRun>),
    Failed(String),
}

#[derive(Default)]
pub struct PipelineState {
    pub ledger: Ledger,
    /// When the ledger's reading started (its bar's time).
    pub since: Option<std::time::Instant>,
    /// Ids of the runs whose items are shown.
    pub open: BTreeSet<i64>,
    /// Each block's outcome in the latest build, import and verify run.
    pub outcomes: sclbench_cli::report::pipeline::Outcomes,
}

/// The block an item of a run names (`FB20`, `DB5 db5.awl` give `FB20`,
/// `DB5`): its first word, when it is a block type with a number.
pub fn block_of_item(item: &str) -> Option<&str> {
    let word = item.split_whitespace().next()?;
    let digits = word.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    let kind = &word[..word.len() - digits.len()];
    let known = ["OB", "FC", "FB", "DB", "SFC", "SFB", "UDT"];
    let named = known.iter().any(|k| k.eq_ignore_ascii_case(kind));
    (named && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then_some(word)
}

pub use crate::tree::icons::badge_color;

/// The three outcomes of a block, each with its note, for the block's header.
pub fn outcomes_row(found: Option<&BlockOutcomes>, cx: &App) -> Option<Div> {
    let found = found?;
    let shown: Vec<_> = found
        .slots()
        .into_iter()
        .filter_map(|(k, o)| Some((k, o?)))
        .collect();
    if shown.is_empty() {
        return None;
    }
    let muted = cx.theme().muted_foreground;
    let items = shown.into_iter().map(|(kind, o)| {
        let color = badge_color(o.badge, cx).unwrap_or(muted);
        h_flex()
            .gap_1()
            .child(div().text_color(muted).child(kind))
            .child(
                div()
                    .px_2()
                    .rounded_full()
                    .text_xs()
                    .text_color(color)
                    .border_1()
                    .border_color(color)
                    .child(o.outcome.clone()),
            )
            .when(!o.note.is_empty(), |row| {
                row.child(div().text_xs().text_color(muted).child(o.note.clone()))
            })
    });
    Some(
        h_flex()
            .px_3()
            .py_1()
            .gap_4()
            .flex_wrap()
            .text_sm()
            .children(items),
    )
}

pub(crate) fn verdict_color(verdict: Verdict, cx: &App) -> Hsla {
    let theme = cx.theme();
    match verdict {
        Verdict::Ok => theme.success,
        Verdict::Differs => theme.warning,
        Verdict::Failed => theme.danger,
    }
}

pub(crate) fn pill(verdict: Verdict, cx: &App) -> Div {
    let color = verdict_color(verdict, cx);
    div()
        .flex_none()
        .px_2()
        .rounded_full()
        .text_xs()
        .text_color(color)
        .border_1()
        .border_color(color)
        .child(verdict_label(verdict))
}

pub(crate) fn not_run_pill(cx: &App) -> Div {
    div()
        .flex_none()
        .px_2()
        .rounded_full()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .border_1()
        .border_color(cx.theme().border)
        .child("Not run")
}

/// One card per kind of run, as the report has them: the kind, the verdict
/// and time of its latest run, its summary.
pub fn kind_cards(latest: &[Run], cx: &App) -> Div {
    let cards = RunKind::ALL.map(|kind| {
        let card = v_flex()
            .flex_1()
            .min_w(px(200.))
            .gap_1()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .child(div().text_color(cx.theme().primary).child(kind_label(kind)));
        match latest.iter().find(|r| r.kind == kind) {
            Some(run) => card
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(pill(run.verdict, cx))
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(crate::sys::text::at_text(&run.at)),
                        ),
                )
                .child(div().text_sm().child(run.summary.clone())),
            None => card.child(h_flex().child(not_run_pill(cx))),
        }
    });
    h_flex().gap_3().flex_wrap().items_start().children(cards)
}

#[cfg(test)]
mod tests {
    use super::block_of_item;

    #[test]
    fn an_item_names_a_block_by_its_first_word() {
        let rows = [
            ("FB20", Some("FB20")),
            ("DB21 db21_x.awl", Some("DB21")),
            ("udt4", Some("udt4")),
            ("SFB3", Some("SFB3")),
            ("symbols", None),
            ("FB", None),
            ("FB2x", None),
            ("", None),
        ];
        for (item, want) in rows {
            assert_eq!(block_of_item(item), want, "{item}");
        }
    }
}
