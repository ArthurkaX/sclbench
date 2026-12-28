//! The conflict window drawn with gpui, in the quick window's look and laid out as cds-text-sync's
//! (`ConflictView`): the run's conflicts in a list on the left, each with what changed on each
//! side and the side chosen; the selected one's details on the right (the times, both texts side
//! by side around their differences, the choice); "all to …" above, Apply and Cancel below.
//! Nothing is written until Apply. The window itself (hidden, shown, owned) is the host's.

use crate::choices::{Choice, Choices, Key, Outcome};
use crate::theme::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use s7daemon::ops::review::{self, Line, Request};
use s7daemon::ops::{Conflict, Resolution};
use std::rc::Rc;

/// cts's colour of a line that differs between the two texts.
const DIFFERS: u32 = 0x58481e;
/// The row shown, in the list (cts's `Chosen`).
const CHOSEN: u32 = 0x2c3e5a;
const BAR: u32 = 0x262a30;
const WELL: u32 = 0x15171b;
const BAD: u32 = 0xf85149;

pub const WIDTH: f32 = 1040.;
pub const HEIGHT: f32 = 660.;
const LIST: f32 = 330.;
const BAR_H: f32 = 40.;
const PREVIEW_LINE: f32 = 17.;
/// Lines alike shown around each difference, and the preview's length.
const CONTEXT: usize = 3;
const MAX_LINES: usize = 400;

/// What the window asks of the program around it.
pub trait Host {
    /// Hide the window: the run has its answer.
    fn finish(&self, window: &mut Window, what: &str);
    /// A conflict's texts in the diff program.
    fn open_diff(&self, request: &Request, conflict: usize);
    fn open_editor(&self, request: &Request, conflict: usize) -> Result<String, String>;
}

pub struct ConflictView {
    request: Option<Request>,
    choices: Choices,
    /// Per conflict: what changed on each side, the preview.
    summaries: Vec<String>,
    previews: Vec<Vec<Line>>,
    focus: FocusHandle,
    list: ScrollHandle,
    preview: ScrollHandle,
    host: Rc<dyn Host>,
    status: Option<String>,
}

impl ConflictView {
    pub fn new(host: Rc<dyn Host>, cx: &mut Context<Self>) -> ConflictView {
        ConflictView {
            request: None,
            choices: Choices::new(0),
            summaries: Vec::new(),
            previews: Vec::new(),
            focus: cx.focus_handle(),
            list: ScrollHandle::new(),
            preview: ScrollHandle::new(),
            host,
            status: None,
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// A run's conflicts before a show; a request still unanswered is dropped (its run skips all).
    pub fn fill(&mut self, request: Request) {
        let text = |f: Option<&s7daemon::sync::File>| f.map_or(String::new(), |f| f.text.clone());
        self.summaries = request.conflicts.iter().map(review::summary).collect();
        self.previews = request
            .conflicts
            .iter()
            .map(|c| {
                let (s, d) = (text(c.step7.as_ref()), text(c.disk.as_ref()));
                let (s, d) = (review::shown(c, &s), review::shown(c, &d));
                review::preview(&s, &d, CONTEXT, MAX_LINES)
            })
            .collect();
        self.choices = Choices::new(request.conflicts.len());
        self.request = Some(request);
        self.preview.set_offset(point(px(0.), px(0.)));
    }

    /// The answer to the run, the window hidden.
    fn answer(&mut self, answers: Vec<Resolution>, what: &str, window: &mut Window) {
        if let Some(r) = self.request.take() {
            let _ = r.answer.send(answers);
        }
        self.host.finish(window, what);
    }

    /// Esc, Cancel or the window's close box: every conflict skipped.
    pub fn cancel(&mut self, window: &mut Window) {
        let n = self.choices.rows.len();
        self.answer(
            vec![Resolution::Skip; n],
            "cancelled: every conflict skipped",
            window,
        );
    }

    fn outcome(&mut self, outcome: Outcome, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.choices.selected;
        match outcome {
            Outcome::Ignored => return,
            Outcome::Redraw => {}
            Outcome::OpenDiff(i) => {
                if let Some(r) = &self.request {
                    self.host.open_diff(r, i);
                }
            }
            Outcome::OpenEditor(i) => {
                if let Some(r) = &self.request {
                    self.status = Some(match self.host.open_editor(r, i) {
                        Ok(msg) | Err(msg) => msg,
                    });
                }
            }
            Outcome::Apply(answers) => {
                let what = format!("applied: {}", self.choices_text());
                self.answer(answers, &what, window);
            }
            Outcome::Cancel => self.cancel(window),
        }
        if self.choices.selected != shown {
            self.preview.set_offset(point(px(0.), px(0.)));
        }
        self.list.scroll_to_item(self.choices.selected);
        cx.notify();
    }

    fn choices_text(&self) -> String {
        let count = |c: Choice| self.choices.rows.iter().filter(|r| **r == c).count();
        format!(
            "disk {}, STEP 7 {}, skip {}",
            count(Choice::Disk),
            count(Choice::Step7),
            count(Choice::Skip)
        )
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if k.modifiers.control || k.modifiers.alt || k.modifiers.platform {
            return;
        }
        if let Some(key) = Key::from_name(&k.key, k.modifiers.shift) {
            let outcome = self.choices.press(key);
            self.outcome(outcome, window, cx);
        }
    }

    fn conflict(&self) -> Option<&Conflict> {
        self.request
            .as_ref()
            .and_then(|r| r.conflicts.get(self.choices.selected))
    }
}

/// A flat button as cts's: a label and its key, accented when it is the choice made.
fn button(id: &'static str, label: &str, key: &str, on: bool, enabled: bool) -> Stateful<Div> {
    let ink = if enabled { INK } else { FAINT };
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.))
        .h(px(28.))
        .px(px(12.))
        .rounded(px(6.))
        .border_1()
        .border_color(c(if on { ACCENT } else { EDGE }))
        .bg(c(if on { ACCENT } else { BADGE }))
        .text_size(px(BODY_PX - 1.))
        .text_color(c(ink))
        .when(enabled, |b| {
            b.cursor_pointer().hover(|s| s.border_color(c(ACCENT)))
        })
        .child(label.to_string())
        .when(!key.is_empty(), |b| {
            b.child(
                div()
                    .font_family(MONO)
                    .text_size(px(MONO_PX))
                    .text_color(c(if on { INK } else { MUTED }))
                    .child(key.to_string()),
            )
        })
}

fn mark_tone(choice: Choice) -> u32 {
    match choice {
        Choice::Open => BAD,
        Choice::Disk | Choice::Step7 => GOOD,
        Choice::Skip => MUTED,
    }
}

impl ConflictView {
    fn top(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let all = |id, label, key, choice| {
            button(id, label, key, false, true).on_click(cx.listener(move |v, _, w, cx| {
                let o = v.choices.all(choice);
                v.outcome(o, w, cx);
            }))
        };
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(BAR_H))
            .px(px(SIDE / 2.))
            .bg(c(BAR))
            .border_b_1()
            .border_color(c(RULE))
            .child(all("all-disk", "Disk wins all", "⇧D", Choice::Disk))
            .child(all("all-step7", "STEP 7 wins all", "⇧S", Choice::Step7))
            .child(all("all-skip", "Skip all", "⇧K", Choice::Skip))
            .child(
                div()
                    .ml(px(8.))
                    .font_family(MONO)
                    .text_size(px(MONO_PX))
                    .text_color(c(MUTED))
                    .truncate()
                    .child("nothing is written before Apply"),
            )
    }

    fn row(&self, i: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let Some(con) = self.request.as_ref().and_then(|r| r.conflicts.get(i)) else {
            return div().id(i);
        };
        let choice = self.choices.rows[i];
        let selected = i == self.choices.selected;
        let tag = div()
            .flex_shrink_0()
            .px(px(5.))
            .rounded(px(4.))
            .bg(c(BADGE))
            .font_family(MONO)
            .text_size(px(SMALL_PX))
            .text_color(c(MUTED))
            .child(con.kind().label());
        let first = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(tag)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(c(if choice == Choice::Open { INK } else { MUTED }))
                    .child(con.name().to_string()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .font_family(MONO)
                    .text_size(px(MONO_PX))
                    .text_color(c(mark_tone(choice)))
                    .child(choice.mark()),
            );
        div()
            .id(i)
            .relative()
            .flex()
            .flex_col()
            .justify_center()
            .h(px(ROW))
            .px(px(SIDE))
            .text_size(px(BODY_PX))
            .when(selected, |d| d.bg(c(CHOSEN)))
            .when(!selected, |d| d.hover(|s| s.bg(c(HOVER))))
            .cursor_pointer()
            .on_click(cx.listener(move |v, _, w, cx| {
                let o = v.choices.select(i);
                v.outcome(o, w, cx);
            }))
            .when(selected, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .top(px(10.))
                        .w(px(3.))
                        .h(px(ROW - 20.))
                        .bg(c(ACCENT)),
                )
            })
            .child(first)
            .child(
                div()
                    .mt(px(1.))
                    .font_family(MONO)
                    .text_size(px(SMALL_PX))
                    .text_color(c(FAINT))
                    .truncate()
                    .child(self.summaries.get(i).cloned().unwrap_or_default()),
            )
    }

    fn list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let n = self.choices.rows.len();
        div()
            .flex()
            .flex_col()
            .w(px(LIST))
            .flex_shrink_0()
            .border_r_1()
            .border_color(c(RULE))
            .child(
                div()
                    .h(px(28.))
                    .px(px(SIDE))
                    .pt(px(8.))
                    .text_size(px(SMALL_PX))
                    .text_color(c(MUTED))
                    .child(format!("Changed on both sides since the last sync ({n})")),
            )
            .child(
                div()
                    .id("list")
                    .flex_1()
                    .overflow_y_scroll()
                    .track_scroll(&self.list)
                    .children((0..n).map(|i| self.row(i, cx))),
            )
    }
}

/// One side's line of the details: what changed and when.
fn side_line(label: &str, change: String, time: Option<&str>, when: &str) -> impl IntoElement {
    let time = match (time, when) {
        (None, _) => "time unknown".to_string(),
        (Some(t), "") => t.to_string(),
        (Some(t), w) => format!("{w} {t}"),
    };
    div()
        .flex()
        .gap(px(10.))
        .font_family(MONO)
        .text_size(px(MONO_PX))
        .child(
            div()
                .w(px(70.))
                .text_color(c(MUTED))
                .child(label.to_string()),
        )
        .child(div().w(px(130.)).text_color(c(INK)).child(change))
        .child(div().text_color(c(FAINT)).child(time))
}

/// `+3 −1` as lines; `deleted`, `new` as they are.
fn lines_changed(change: String) -> String {
    if change.starts_with('+') {
        change + " lines"
    } else {
        change
    }
}

/// One half of a preview line: its number and text.
fn half(cell: &Option<(usize, String)>, differs: bool) -> impl IntoElement {
    let (number, text) = cell
        .as_ref()
        .map_or((String::new(), String::new()), |(n, t)| {
            (n.to_string(), t.replace('\t', "    "))
        });
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .when(differs && cell.is_some(), |d| d.bg(c(DIFFERS)))
        .child(
            div()
                .w(px(38.))
                .flex_shrink_0()
                .pr(px(6.))
                .text_right()
                .text_color(c(FAINT))
                .child(number),
        )
        .child(div().whitespace_nowrap().text_color(c(INK)).child(text))
}

fn preview_line(line: &Line) -> AnyElement {
    match line {
        Line::Gap(n) => div()
            .h(px(PREVIEW_LINE))
            .pl(px(44.))
            .text_color(c(FAINT))
            .child(format!("⋯ {n} line(s) alike"))
            .into_any_element(),
        Line::Pair {
            left,
            right,
            differs,
            ..
        } => div()
            .flex()
            .gap(px(12.))
            .h(px(PREVIEW_LINE))
            .child(half(left, *differs))
            .child(half(right, *differs))
            .into_any_element(),
    }
}

impl ConflictView {
    fn details(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pane = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .px(px(SIDE))
            .pt(px(10.));
        let Some(con) = self.conflict() else {
            return pane.child(div().text_color(c(MUTED)).child("No conflict"));
        };
        let i = self.choices.selected;
        let choice = self.choices.rows[i];
        let lines = self.previews.get(i).map_or(&[][..], Vec::as_slice);
        pane.child(Self::details_header(con))
            .child(Self::details_sides(con, choice))
            .child(Self::details_preview(lines, &self.preview))
            .child(Self::details_actions(i, choice, cx))
    }

    fn details_header(con: &Conflict) -> impl IntoElement {
        div()
            .flex()
            .items_baseline()
            .gap(px(10.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(TITLE_PX))
                    .child(con.name().to_string()),
            )
            .child(
                div()
                    .text_size(px(SMALL_PX))
                    .text_color(c(MUTED))
                    .child(review::about(con)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(MONO)
                    .text_size(px(MONO_PX))
                    .text_color(c(FAINT))
                    .text_right()
                    .truncate()
                    .child(con.path().to_string()),
            )
    }

    fn details_sides(con: &Conflict, choice: Choice) -> impl IntoElement {
        let base = con.base.as_ref();
        let caption = |side: &str, wins: bool| {
            let (note, tone) = match (choice, wins) {
                (Choice::Open | Choice::Skip, _) => ("", MUTED),
                (_, true) => (" (wins)", GOOD),
                (_, false) => (" (overwritten)", WARN),
            };
            div()
                .flex_1()
                .pl(px(44.))
                .text_size(px(SMALL_PX))
                .text_color(c(tone))
                .child(format!("{side}{note}"))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .mt(px(8.))
            .child(side_line(
                "disk",
                lines_changed(review::change(base, con.disk.as_ref())),
                con.disk_time.as_deref(),
                "file written",
            ))
            .child(side_line(
                "STEP 7",
                lines_changed(review::change(base, con.step7.as_ref())),
                con.step7_time.as_deref(),
                "changed",
            ))
            .child(side_line(
                "last sync",
                String::new(),
                con.base_time.as_deref(),
                "",
            ))
            .child(
                div()
                    .flex()
                    .gap(px(12.))
                    .mt(px(10.))
                    .mb(px(4.))
                    .child(caption("STEP 7 now", choice == Choice::Step7))
                    .child(caption("Disk now", choice == Choice::Disk)),
            )
    }

    fn details_preview(lines: &[Line], preview: &ScrollHandle) -> impl IntoElement {
        div()
            .id("preview")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(preview)
            .p(px(4.))
            .bg(c(WELL))
            .border_1()
            .border_color(c(RULE))
            .font_family(MONO)
            .text_size(px(MONO_PX))
            .when(lines.is_empty(), |d| {
                d.child(
                    div()
                        .text_color(c(MUTED))
                        .child("the texts are alike line by line (only their ends differ)"),
                )
            })
            .children(lines.iter().map(preview_line))
    }

    fn details_actions(i: usize, choice: Choice, cx: &mut Context<Self>) -> impl IntoElement {
        let choose = |id, label, key, ch: Choice| {
            button(id, label, key, choice == ch, true).on_click(cx.listener(move |v, _, w, cx| {
                let o = v.choices.settle(ch);
                v.outcome(o, w, cx);
            }))
        };
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(BAR_H + 4.))
            .child(choose("disk", "Disk wins", "D", Choice::Disk))
            .child(choose("step7", "STEP 7 wins", "S", Choice::Step7))
            .child(choose("skip", "Skip", "K", Choice::Skip))
            .child(div().flex_1())
            .child(
                button("diff", "Open diff", "F", false, true).on_click(
                    cx.listener(move |v, _, w, cx| v.outcome(Outcome::OpenDiff(i), w, cx)),
                ),
            )
            .child(
                button("edit", "Open in STEP 7", "E", false, true).on_click(
                    cx.listener(move |v, _, w, cx| v.outcome(Outcome::OpenEditor(i), w, cx)),
                ),
            )
    }

    fn bottom(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.choices.open();
        let complete = self.choices.complete();
        let (said, tone) = if let Some(status) = &self.status {
            (status.clone(), 0x6e7681)
        } else if complete {
            (
                format!(
                    "every object has its side ({}): Apply goes on",
                    self.choices_text()
                ),
                GOOD,
            )
        } else {
            (
                format!(
                    "{open} to decide · D S K choose (Shift: all) · F diff · Enter apply · Esc: skip all"
                ),
                MUTED,
            )
        };
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(BAR_H + 4.))
            .px(px(SIDE / 2.))
            .bg(c(BAR))
            .border_t_1()
            .border_color(c(RULE))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pl(px(4.))
                    .font_family(MONO)
                    .text_size(px(MONO_PX))
                    .text_color(c(tone))
                    .truncate()
                    .child(said),
            )
            .child(
                button("apply", "Apply", "Enter", complete, complete).on_click(cx.listener(
                    |v, _, w, cx| {
                        let o = v.choices.apply();
                        v.outcome(o, w, cx);
                    },
                )),
            )
            .child(
                button("cancel", "Cancel", "Esc", false, true)
                    .on_click(cx.listener(|v, _, w, cx| v.outcome(Outcome::Cancel, w, cx))),
            )
    }
}

impl Render for ConflictView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("conflicts")
            .key_context("Conflicts")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .flex()
            .flex_col()
            .bg(c(BACK))
            .font_family(UI)
            .text_color(c(INK))
            .child(self.top(cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.list(cx))
                    .child(self.details(cx)),
            )
            .child(self.bottom(cx))
    }
}
