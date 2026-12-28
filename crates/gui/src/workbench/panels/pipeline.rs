//! The Workbench side of the pipeline panel: what it draws and does with the window.

use crate::pipeline::{ITEM_HEIGHT, ITEMS_SHOWN, Ledger, block_of_item, kind_cards, pill};
use crate::workbench::View;
use crate::workbench::Workbench;
use crate::workbench::widgets::{busy, since_words};
use gpui_kit::component::{
    ActiveTheme as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::*;
use sclbench_cli::report::pipeline::{RecordedRun, kind_label};
use sclbench_db::Run;

impl Workbench {
    pub fn pipeline_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        Button::new("view-pipeline")
            .label("Pipeline")
            .ghost()
            .small()
            .selected(self.view == View::Pipeline)
            .on_click(cx.listener(|this, _, window, cx| {
                this.show_view(View::Pipeline, window, cx);
                this.read_pipeline(cx);
            }))
    }

    pub fn render_pipeline(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match &self.pipeline.ledger {
            Ledger::Loading => v_flex().child(busy(
                "ledger-busy",
                since_words("Reading the ledger", self.pipeline.since),
                None,
                cx,
            )),
            Ledger::Failed(error) => {
                v_flex().child(div().text_color(cx.theme().danger).child(error.clone()))
            }
            Ledger::Ready(runs) if runs.is_empty() => self.empty_ledger(cx),
            Ledger::Ready(runs) => {
                let latest: Vec<Run> = runs.iter().map(|r| r.run.clone()).collect();
                let rows: Vec<_> = runs.iter().map(|r| self.run_card(r, cx)).collect();
                v_flex()
                    .gap_3()
                    .child(kind_cards(&latest, cx))
                    .child(div().text_color(cx.theme().primary).child("Recorded runs"))
                    .children(rows)
            }
        };
        div()
            .id("pipeline")
            .size_full()
            .overflow_y_scroll()
            .p_4()
            .child(
                v_flex()
                    .gap_3()
                    .max_w(px(1000.))
                    .child(self.render_chain(cx))
                    .child(body.gap_3()),
            )
    }

    fn empty_ledger(&self, cx: &App) -> Div {
        let muted = cx.theme().muted_foreground;
        let lines = match sclbench_cli::project::is_store(&self.project.path) {
            true => "This project file holds no pipeline runs yet.",
            false => "A project folder keeps no ledger: runs are recorded in a project file.",
        };
        v_flex()
            .gap_1()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .child(div().child("No pipeline runs recorded yet."))
            .child(div().text_sm().text_color(muted).child(lines))
            .child(div().text_sm().text_color(muted).child(
                "Record them with: sclbench build PROJECT OUT into a project file (the build is a \
                 run), sclbench verify ORIG NEW --record, or sclbench runs PROJECT add --from \
                 FILE.json (import and PLCSIM smoke logs).",
            ))
    }

    fn run_card(&self, rec: &RecordedRun, cx: &mut Context<Self>) -> Div {
        let (run, id) = (&rec.run, rec.run.id);
        let muted = cx.theme().muted_foreground;
        let opened = self.pipeline.open.contains(&id);
        let mut card = v_flex()
            .gap_1()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .w(px(130.))
                            .flex_none()
                            .whitespace_nowrap()
                            .child(kind_label(run.kind)),
                    )
                    .child(pill(run.verdict, cx))
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child(crate::sys::text::at_text(&run.at)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(run.summary.clone()),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(format!("{}   {}", run.tool, run.args)),
            );
        if !run.note.is_empty() {
            card = card.child(div().text_xs().text_color(muted).child(run.note.clone()));
        }
        if rec.items.is_empty() {
            return card;
        }
        let label = match opened {
            true => format!("Hide {} items", rec.items.len()),
            false => format!("Show {} items", rec.items.len()),
        };
        card = card.child(
            h_flex().child(
                Button::new(("run-items", id as usize))
                    .label(label)
                    .xsmall()
                    .ghost()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.pipeline.open.remove(&id) {
                            this.pipeline.open.insert(id);
                        }
                        cx.notify();
                    })),
            ),
        );
        match opened {
            true => card.child(self.item_list(rec, cx)),
            false => card,
        }
    }

    fn item_list(&self, rec: &RecordedRun, cx: &mut Context<Self>) -> impl IntoElement {
        let id = rec.run.id;
        let total = rec.items.len();
        uniform_list(
            SharedString::from(format!("items-{id}")),
            total,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                let Ledger::Ready(runs) = &this.pipeline.ledger else {
                    return Vec::new();
                };
                let Some(rec) = runs.iter().find(|r| r.run.id == id) else {
                    return Vec::new();
                };
                range
                    .map(|i| this.item_row(id, i, &rec.items[i], cx))
                    .collect()
            }),
        )
        .h(px(ITEM_HEIGHT * total.min(ITEMS_SHOWN) as f32))
    }

    fn item_row(
        &self,
        run: i64,
        ix: usize,
        item: &sclbench_db::RunItem,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let target = block_of_item(&item.item).and_then(|name| {
            self.project
                .programs
                .iter()
                .find_map(|p| crate::tree::locate(&self.project, p.id(), name))
        });
        let name = div()
            .w(px(220.))
            .flex_none()
            .truncate()
            .font_family("monospace")
            .child(item.item.clone());
        let row = h_flex()
            .id(("run-item", run as usize * 100_000 + ix))
            .w_full()
            .h(px(ITEM_HEIGHT))
            .px_2()
            .gap_2()
            .text_sm()
            .child(match target {
                Some(_) => name
                    .text_color(theme.primary)
                    .underline()
                    .into_any_element(),
                None => name.into_any_element(),
            })
            .child(
                div()
                    .w(px(90.))
                    .flex_none()
                    .truncate()
                    .child(item.outcome.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(theme.muted_foreground)
                    .child(item.note.clone()),
            );
        match target {
            Some(key) => row
                .cursor_pointer()
                .hover(|d| d.bg(theme.accent))
                .on_click(cx.listener(move |this, _, window, cx| this.open_block(key, window, cx)))
                .into_any_element(),
            None => row.into_any_element(),
        }
    }
}
