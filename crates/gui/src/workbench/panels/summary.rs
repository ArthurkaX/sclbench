//! The Workbench side of the summary panel: what it draws and does with the window.

use crate::summary::{Reading, group_reasons, shares};
use crate::workbench::Workbench;
use crate::workbench::widgets::{LABEL_WIDTH, bar, heading, label_row, muted, section};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use sclbench_cli::{
    project::view::Status,
    status::{Program, StatusReport as Report, Unnamed},
};
use sclbench_db::{Original, OriginalKind};

impl Workbench {
    pub fn render_summary(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let body = match &self.summary.reading {
            Reading::Loading => v_flex().child(muted("reading the project's numbers ...", cx)),
            Reading::Failed(error) => {
                v_flex().child(div().text_color(theme.danger).child(error.clone()))
            }
            Reading::Ready(report) => self.summary_body(report, cx),
        };
        div()
            .id("summary")
            .size_full()
            .overflow_y_scroll()
            .p_4()
            .child(body.gap_4().max_w(px(1000.)))
    }

    fn summary_body(&self, report: &Report, cx: &mut Context<Self>) -> Div {
        v_flex()
            .child(heading(self.project.path.display().to_string(), cx))
            .child(self.originals_section(report, cx))
            .child(self.lift_section(cx))
            .child(self.names_section(report, cx))
            .child(self.runs_section(report, cx))
            .child(self.unnamed_section(report, cx))
    }

    fn originals_section(&self, report: &Report, cx: &mut Context<Self>) -> Div {
        let rows = match report.originals.is_empty() {
            true => vec![muted("a project folder: no store, no originals kept", cx)],
            false => report
                .originals
                .iter()
                .map(|o| original_row(o, cx))
                .collect(),
        };
        section("Originals", cx)
            .children(rows)
            .child(muted(
                format!("symbol table: {}", report.symbol_table.line()),
                cx,
            ))
            .children(self.offline_hint(cx))
    }

    fn lift_section(&self, cx: &mut Context<Self>) -> Div {
        let (mut lifted, mut native, mut waiting, mut other) = (0, 0, 0, 0);
        let mut reasons: Vec<&str> = Vec::new();
        for status in self.statuses.iter().flatten() {
            match status {
                Some(Status::Lifted(_)) => lifted += 1,
                Some(Status::Native) => native += 1,
                Some(Status::Unsupported(reason)) => reasons.push(reason),
                Some(Status::Other) => other += 1,
                None => waiting += 1,
            }
        }
        let theme = cx.theme();
        let total = lifted + native + waiting + reasons.len();
        let bar = bar(
            [
                (lifted, theme.success),
                (reasons.len(), theme.warning),
                (native + waiting, theme.muted_foreground),
            ],
            total,
        );
        let mut section = section("Lift to SCL", cx)
            .child(bar)
            .child(label_row(
                "lifted to SCL",
                format!("{lifted} of {total} FC/FB"),
                cx,
            ))
            .child(label_row("SCL, not yet", reasons.len().to_string(), cx))
            .child(label_row(
                "STL / LAD / FBD",
                format!("{native} (kept as they are)"),
                cx,
            ))
            .child(label_row(
                "other blocks",
                format!("{other} (DB, UDT, OB, system)"),
                cx,
            ));
        if waiting > 0 {
            section = section.child(label_row("still lifting", waiting.to_string(), cx));
        }
        for (reason, count) in group_reasons(reasons).into_iter().take(6) {
            section = section.child(
                h_flex()
                    .gap_2()
                    .pl_4()
                    .text_sm()
                    .child(div().w(px(40.)).flex_none().child(count.to_string()))
                    .child(div().flex_1().truncate().child(reason)),
            );
        }
        section
    }

    fn names_section(&self, report: &Report, cx: &mut Context<Self>) -> Div {
        let mut section = section("Names", cx);
        for p in &report.programs {
            section = section
                .child(div().child(format!("{} ({})", p.name, p.id)))
                .child(name_bar(
                    "FC/FB variables",
                    p.variables,
                    p.unnamed,
                    p.unproposed,
                    cx,
                ))
                .child(name_bar(
                    "DB members",
                    p.data.members,
                    p.data.unnamed,
                    p.data.unproposed,
                    cx,
                ))
                .child(name_bar(
                    "symbols",
                    p.symbols,
                    p.unnamed_symbols,
                    p.unproposed_symbols,
                    cx,
                ))
                .child(muted(
                    format!(
                        "names accepted {}, proposals waiting {}",
                        p.accepted, p.proposed
                    ),
                    cx,
                ));
            if let Some((_, io)) = report.io.iter().find(|(id, _)| *id == p.id) {
                section = section.child(label_row("IO list", io.line(), cx));
            }
        }
        section.child(muted(
            "counted under the accepted names; the preview does not change them",
            cx,
        ))
    }

    fn runs_section(&self, report: &Report, cx: &mut Context<Self>) -> Div {
        section("Last run of each kind", cx).child(crate::pipeline::kind_cards(&report.runs, cx))
    }

    fn unnamed_section(&self, report: &Report, cx: &mut Context<Self>) -> Div {
        let mut section = section("Most unnamed blocks (click to open)", cx);
        for p in &report.programs {
            for (list, title) in [
                (&p.most_unnamed, "FC/FB"),
                (&p.data.most_unnamed, "global DB"),
            ] {
                if list.is_empty() {
                    continue;
                }
                section = section.child(self.unnamed_row(p, title, list, cx));
            }
        }
        section
    }

    fn unnamed_row(
        &self,
        p: &Program,
        title: &str,
        list: &[Unnamed],
        cx: &mut Context<Self>,
    ) -> Div {
        let buttons = list.iter().map(|u| {
            let key = crate::tree::locate(&self.project, &p.id, &u.block);
            let name = u.block.clone();
            div()
                .id(SharedString::from(format!("unnamed-{}-{name}", p.id)))
                .px_2()
                .py_1()
                .rounded_md()
                .border_1()
                .border_color(cx.theme().border)
                .cursor_pointer()
                .hover(|d| d.bg(cx.theme().accent))
                .child(format!("{name}  {} unnamed", u.unnamed))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(key) = key {
                        this.open_block(key, window, cx);
                    }
                }))
        });
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(div().w(px(LABEL_WIDTH)).flex_none().child(title.to_owned()))
            .children(buttons)
    }
}

/// Named, proposed and unnamed variables as one bar with the counts.
fn name_bar(label: &str, total: usize, unnamed: usize, unproposed: usize, cx: &App) -> Div {
    let theme = cx.theme();
    let proposed = unnamed.saturating_sub(unproposed);
    let named = total.saturating_sub(unnamed);
    let [named_share, ..] = shares(named, proposed, unproposed);
    h_flex()
        .gap_2()
        .text_sm()
        .items_center()
        .child(div().w(px(LABEL_WIDTH)).flex_none().child(label.to_owned()))
        .child(div().w(px(320.)).flex_none().child(bar(
            [
                (named, theme.success),
                (proposed, theme.warning),
                (unproposed, theme.danger),
            ],
            total,
        )))
        .child(div().flex_1().min_w_0().child(format!(
            "{total}: named {named} ({:.0}%), proposed {proposed}, unnamed {unproposed}",
            named_share * 100.
        )))
}

fn original_row(o: &Original, cx: &App) -> Div {
    let kind = match o.kind {
        OriginalKind::Step7Project => "STEP 7 project",
        OriginalKind::Step7Offline => "STEP 7 offline project",
        OriginalKind::IoList => "IO list",
        OriginalKind::Document => "Document",
    };
    label_row(
        kind,
        format!(
            "{}   {} files, {:.1} MB   {}",
            o.imported_from,
            o.files,
            o.bytes as f64 / 1e6,
            o.imported_at
        ),
        cx,
    )
}
impl Workbench {}
