//! Items changed on both sides: the conflict window, or a message box each.

use super::scan::scan;
use super::{open_text, spawn_template};
use crate::desktop::tray::{Review, log};
use crate::desktop::wnd::wide;
use crate::ops::review;
use crate::ops::{Conflict, OwnerDecision, Resolution, Resolver};
use crate::sync::File;
use std::path::{Path, PathBuf};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDNO, IDYES, MB_ICONQUESTION, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MB_YESNOCANCEL,
    MessageBoxW,
};
use windows_sys::core::w;

pub(super) struct Ask {
    pub(super) diff: String,
    pub(super) scratch: PathBuf,
    pub(super) owner_cancelled: bool,
    pub(super) project: String,
    /// The conflict window (the quick window's program); `None`: a message box per conflict.
    pub(super) review: Option<Review>,
}

/// Both texts of a conflict in the diff program (STEP 7 left, disk right), else their unified
/// difference in Notepad. Whether a program was started.
pub fn open_diff(diff: &str, scratch: &Path, c: &Conflict) -> bool {
    let dir = scratch.join(crate::util::unique());
    if std::fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let name = c.key.replace('/', "_");
    let ext = c.path().rsplit_once('.').map_or("awl", |(_, e)| e);
    let text = |f: Option<&File>| crate::blocks::to_crlf(f.map_or("", |f| f.text.as_str()));
    if diff.is_empty() {
        // a clean Windows has no program for .diff: Notepad, as 3 Compare does
        let file = dir.join(format!("{name}.diff.txt"));
        if std::fs::write(&file, crate::blocks::to_crlf(&review::unified(c))).is_err() {
            return false;
        }
        open_text(&file.display().to_string());
        return true;
    }
    let (l, r) = (
        dir.join(format!("{name}.step7.{ext}")),
        dir.join(format!("{name}.disk.{ext}")),
    );
    let _ = std::fs::write(&l, text(c.step7.as_ref()));
    let _ = std::fs::write(&r, text(c.disk.as_ref()));
    spawn_template(
        diff,
        &[
            ("left", &l.display().to_string()),
            ("right", &r.display().to_string()),
        ],
    )
}

/// Opens a conflicted block or source in STEP 7's editor in a background one-shot `s7com32`
/// process; refuses while a write run is in progress.
pub fn open_in_editor(project: &Path, c: &Conflict) -> Result<String, String> {
    if super::with(|s| s.run.is_some()) {
        return Err("a write run is in progress".into());
    }
    let kind = if s7com::rules::is_block(&c.key) {
        s7com::protocol::EditKind::Block
    } else {
        s7com::protocol::EditKind::Source
    };
    let name = c.key.clone();
    let project = project.to_path_buf();
    let com_exe = std::path::PathBuf::from(super::exe_dir()).join("s7com32.exe");
    std::thread::spawn(move || {
        if let Err(e) = crate::step7::session::open_editor(&com_exe, &project, None, &name, kind) {
            log(&format!("open-editor {name}: {e}"));
        }
    });
    Ok(format!("Opening {} in STEP 7…", c.key))
}

impl Ask {
    /// The window's answer; the run's thread waits, the tray loop goes on. A window that never
    /// answers (gpui ended) skips them all.
    fn in_window(&self, review: &Review, action: &str, conflicts: &[Conflict]) -> Vec<Resolution> {
        let (tx, rx) = std::sync::mpsc::channel();
        review(review::Request {
            action: action.to_string(),
            project: self.project.clone(),
            conflicts: conflicts.to_vec(),
            manager: scan().managers.first().map(|&m| m as isize),
            diff: self.diff.clone(),
            scratch: self.scratch.clone(),
            answer: tx,
        });
        let answers = rx.recv().unwrap_or_else(|_| {
            log("conflict window: no answer (it is gone), every conflict skipped");
            vec![Resolution::Skip; conflicts.len()]
        });
        log(&format!(
            "conflict window: {}",
            answers
                .iter()
                .zip(conflicts)
                .map(|(a, c)| format!("{} {a:?}", c.key))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        answers
    }

    /// The fallback: a message box per conflict after its diff opened; Cancel skips it.
    fn one_by_one(&self, conflicts: &[Conflict]) -> Vec<Resolution> {
        let side = |f: Option<&File>| {
            f.map_or("deleted".to_string(), |f| {
                format!("{} lines", f.text.lines().count())
            })
        };
        let mut answers = Vec::new();
        for (i, c) in conflicts.iter().enumerate() {
            if !self.diff.is_empty() {
                open_diff(&self.diff, &self.scratch, c);
            }
            let text = format!(
                "{} changed on both sides since the last sync ({} of {}).\n\nDisk: {}\nSTEP 7: {}\n\nYes: Disk wins\nNo: STEP 7 wins\nCancel: skip it",
                c.key,
                i + 1,
                conflicts.len(),
                side(c.disk.as_ref()),
                side(c.step7.as_ref())
            );
            let t = wide(&text);
            answers.push(
                match unsafe {
                    MessageBoxW(
                        std::ptr::null_mut(),
                        t.as_ptr(),
                        w!("s7daemon: conflict"),
                        MB_YESNOCANCEL | MB_ICONQUESTION | MB_TOPMOST | MB_SETFOREGROUND,
                    )
                } {
                    IDYES => Resolution::Disk,
                    IDNO => Resolution::Step7,
                    _ => Resolution::Skip,
                },
            );
        }
        answers
    }
}

impl Resolver for Ask {
    fn resolve(&mut self, action: &str, conflicts: &[Conflict]) -> Vec<Resolution> {
        match &self.review {
            Some(review) => self.in_window(review, action, conflicts),
            None => self.one_by_one(conflicts),
        }
    }

    fn choose_owner(
        &mut self,
        _plc: &str,
        block: &str,
        source: &str,
        others: &[String],
    ) -> OwnerDecision {
        if self.owner_cancelled {
            return OwnerDecision::Skip;
        }
        if others.len() == 1 {
            let other = &others[0];
            let text = format!(
                "{block} is defined by both {source} and {other}.\n\nSave the owner in s7sync.ini for future imports?\n\nYes: {source} owns {block}\nNo: {other} owns {block}\nCancel: skip (decide later)"
            );
            let t = wide(&text);
            match unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    t.as_ptr(),
                    w!("s7daemon: shared block"),
                    MB_YESNOCANCEL | MB_ICONQUESTION | MB_TOPMOST | MB_SETFOREGROUND,
                )
            } {
                IDYES => OwnerDecision::Use(source.to_string()),
                IDNO => OwnerDecision::Use(other.clone()),
                _ => {
                    self.owner_cancelled = true;
                    OwnerDecision::Skip
                }
            }
        } else {
            let text = format!(
                "{block} is defined by {source} and {}.\n\nMake {source} the owner in s7sync.ini for future imports?",
                others.join(", ")
            );
            let t = wide(&text);
            match unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    t.as_ptr(),
                    w!("s7daemon: shared block"),
                    MB_YESNO | MB_ICONQUESTION | MB_TOPMOST | MB_SETFOREGROUND,
                )
            } {
                IDYES => OwnerDecision::Use(source.to_string()),
                _ => {
                    self.owner_cancelled = true;
                    OwnerDecision::Skip
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::Conflict;

    #[test]
    fn open_in_editor_refuses_when_write_run_is_live() {
        super::super::with(|s| {
            s.run = Some(super::super::Live {
                what: "Disk -> STEP 7".into(),
                started: std::time::Instant::now(),
                meter: crate::progress::Meter::new(),
                run: None,
            });
        });
        let c = Conflict {
            key: "FC12".into(),
            disk: Default::default(),
            step7: Default::default(),
            base: None,
            disk_time: None,
            step7_time: None,
            base_time: None,
        };
        let err = open_in_editor(Path::new("C:\\p"), &c).unwrap_err();
        super::super::with(|s| s.run = None);
        assert!(err.contains("write run is in progress"), "{err}");
    }
}
