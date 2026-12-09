//! Small pieces of the guide's cards that several of them share: the line of
//! a command going, the report of one that failed, and the Open buttons.

use crate::guide::JobKind;
use crate::platform;
use crate::workbench::Workbench;
use crate::workbench::guide_state::OpenNote;
use crate::workbench::job::Ended;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, button::Button, h_flex, v_flex};
use gpui_kit::{prelude::FluentBuilder as _, *};
use std::path::PathBuf;

/// Lines of a failed command's output shown.
const TAIL: usize = 8;

impl Workbench {
    /// The elapsed time of `kind` going, with its Cancel.
    pub(super) fn running_row(&self, kind: JobKind, cx: &mut Context<Self>) -> Option<Div> {
        let job = self.guide.job.as_ref().filter(|j| j.kind == kind)?;
        let secs = job.started.elapsed().as_secs();
        Some(
            h_flex()
                .gap_2()
                .text_sm()
                .child(format!("running for {secs} s ..."))
                .child(
                    Button::new("guide-cancel")
                        .label("Cancel")
                        .small()
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_job(cx))),
                ),
        )
    }

    /// A command that failed: why, and the end of what it wrote.
    pub(super) fn failure(&self, end: &Ended, cx: &mut Context<Self>) -> Div {
        let danger = cx.theme().danger;
        let head = match (&end.broken, end.cancelled) {
            (_, true) => "cancelled".to_owned(),
            (Some(why), false) => why.clone(),
            (None, false) => "the command failed:".to_owned(),
        };
        let tail = end.last_lines(TAIL);
        v_flex()
            .gap_1()
            .child(div().text_sm().text_color(danger).child(head))
            .when(!tail.trim().is_empty(), |col| {
                col.child(div().font_family("monospace").text_xs().child(tail))
            })
    }

    /// An Open button: `path` in the system's file manager, or a file in its
    /// own program, opened off the window's thread.
    pub(super) fn open_button(
        &self,
        id: &'static str,
        label: &'static str,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) -> Button {
        Button::new(id)
            .label(label)
            .small()
            .on_click(cx.listener(move |this, _, _, cx| this.open_in_system(id, path.clone(), cx)))
    }

    /// Opens `path` on a background thread: the shell must not run on the
    /// window's (`platform::open_path`). What it did instead, or why it could
    /// not, is shown beside the button.
    fn open_in_system(&mut self, button: &'static str, path: PathBuf, cx: &mut Context<Self>) {
        self.guide.opened = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let target = path.clone();
            let done = cx
                .background_executor()
                .spawn(async move { platform::open_path(&target) })
                .await;
            let note = platform::open_note(&path, &done).map(|text| OpenNote {
                button,
                text,
                failed: done.is_err(),
            });
            this.update(cx, |this, cx| {
                this.guide.opened = note;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The line an Open button among `buttons` left, under its row.
    pub(super) fn open_note(&self, buttons: &[&str], cx: &mut Context<Self>) -> Option<Div> {
        let note = self
            .guide
            .opened
            .as_ref()
            .filter(|n| buttons.contains(&n.button))?;
        let color = match note.failed {
            true => cx.theme().danger,
            false => cx.theme().muted_foreground,
        };
        Some(div().text_sm().text_color(color).child(note.text.clone()))
    }
}
