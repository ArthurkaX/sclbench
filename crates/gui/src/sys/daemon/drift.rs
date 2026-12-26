//! "The project changed since the project file was made" (SPEC gint 4.1, last paragraph): when
//! the folder a project file was made from, open in SIMATIC Manager, is compared with the
//! original kept in the project file (the comparison itself: `Workbench::start_drift`). It runs
//! on a background thread, and only while s7daemon says the project is quiet (no run, no editor, no dialog): a
//! block being compiled is not read half written. Whatever happened in the Manager while it was
//! not quiet (an editor open, a run) makes the next quiet moment compare again.

use super::manager::same;
use crate::sys::text::plural;
use sclbench_link::Projects;

/// Where the comparison stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Drift {
    /// The folder is not open in the Manager (or no daemon says so): nothing shown.
    #[default]
    Idle,
    /// Open, but not quiet yet.
    Waiting,
    Checking,
    /// Every block as the project file keeps it.
    Same,
    /// The blocks that are not: `FB5 differs`, `FC7 missing`, `DB3 extra`.
    Differs(Vec<String>),
    Failed(String),
}

/// The comparison's state and what the daemon said since the last one began.
#[derive(Default, Debug)]
pub struct DriftWatch {
    state: Drift,
    /// The project was seen not quiet (or not open) since the last comparison began: its result,
    /// or the lack of one, may be old.
    dirty: bool,
}

/// What an answer of the daemon asks of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// A comparison is to start now (the state is `Checking`).
    Start,
    /// The line changed.
    Redraw,
    Nothing,
}

/// Step 1's line of the comparison.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line<'a> {
    Note(String),
    /// `The project changed since ...`, with the blocks for `Show`.
    Differs(&'a [String]),
}

impl DriftWatch {
    /// What the daemon now says of the folder: `None` not open in the Manager, else whether it
    /// is quiet.
    pub fn seen(&mut self, open: Option<bool>) -> Next {
        let before = self.state.clone();
        if self.step(open) {
            return Next::Start;
        }
        match self.state == before {
            true => Next::Nothing,
            false => Next::Redraw,
        }
    }

    /// What step 6's rule 2 reads of it: equal, not equal, or not known yet.
    pub fn equal(&self) -> Option<bool> {
        match &self.state {
            Drift::Same => Some(true),
            Drift::Differs(_) | Drift::Failed(_) => Some(false),
            Drift::Idle | Drift::Waiting | Drift::Checking => None,
        }
    }

    /// The comparison goes on (its line gets a bar).
    pub fn checking(&self) -> bool {
        matches!(self.state, Drift::Checking)
    }

    /// Step 1's line; none while the folder is not open in the Manager.
    pub fn line(&self) -> Option<Line<'_>> {
        Some(Line::Note(match &self.state {
            Drift::Idle => return None,
            Drift::Differs(blocks) => return Some(Line::Differs(blocks)),
            Drift::Waiting => "Open in SIMATIC Manager: compared with the project file once \
                               nothing runs there and no editor is open."
                .into(),
            Drift::Checking => {
                "Comparing the project open in SIMATIC Manager with the project file".into()
            }
            Drift::Same => "The project open in SIMATIC Manager is still the one the project \
                            file was made from."
                .into(),
            Drift::Failed(why) => {
                format!("Not compared with the project open in SIMATIC Manager: {why}")
            }
        }))
    }

    /// [`Self::seen`]'s step: `true` when a comparison is to start.
    fn step(&mut self, open: Option<bool>) -> bool {
        match open {
            None => {
                if self.state != Drift::Checking {
                    self.state = Drift::Idle;
                }
                self.dirty = true;
                false
            }
            Some(false) => {
                self.dirty = true;
                if self.state == Drift::Idle {
                    self.state = Drift::Waiting;
                }
                false
            }
            Some(true) => {
                let due = match self.state {
                    Drift::Checking => false,
                    Drift::Idle | Drift::Waiting => true,
                    _ => self.dirty,
                };
                if due {
                    self.state = Drift::Checking;
                    self.dirty = false;
                }
                due
            }
        }
    }

    /// The comparison's result; the caller asks [`Self::seen`] again with what the daemon says
    /// now, which starts another when the project changed while this one ran.
    pub fn checked(&mut self, result: Result<Vec<String>, String>) {
        self.state = match result {
            Ok(differ) if differ.is_empty() => Drift::Same,
            Ok(differ) => Drift::Differs(differ),
            Err(why) => Drift::Failed(why),
        };
    }
}

/// `The project changed since ...: 1 block differs`, `... 3 blocks differ`.
pub fn differs_line(blocks: usize) -> String {
    let verb = if blocks == 1 { "differs" } else { "differ" };
    format!(
        "The project changed since the project file was made: {} {verb}",
        plural(blocks, "block")
    )
}

/// What the daemon says of `folder` for [`DriftWatch::seen`]: `None` not open in the Manager,
/// else whether it is quiet (no run of the daemon either).
pub fn open_state(projects: Option<&Projects>, folder: &str) -> Option<bool> {
    let projects = projects?;
    let q = (projects.projects.iter())
        .find(|q| q.path.as_deref().is_some_and(|path| same(path, folder)))?;
    Some(q.quiet && projects.running.is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each row: what the daemon said, whether a comparison starts, the state after.
    #[test]
    fn compared_only_when_quiet_and_again_after_a_change() {
        let mut w = DriftWatch::default();
        let checking = Drift::Checking;
        let rows: [(Option<bool>, bool, Drift); 7] = [
            // not open: nothing
            (None, false, Drift::Idle),
            // open while a run goes on: it waits
            (Some(false), false, Drift::Waiting),
            // quiet: the first comparison
            (Some(true), true, checking.clone()),
            // more states while it runs start nothing
            (Some(true), false, checking.clone()),
            (Some(false), false, checking.clone()),
            (Some(true), false, checking.clone()),
            (None, false, checking),
        ];
        for (i, (open, starts, state)) in rows.into_iter().enumerate() {
            assert_eq!(w.step(open), starts, "row {i}");
            assert_eq!(w.state, state, "row {i}");
        }
        // it ended while the project was not quiet: the next quiet state compares again
        w.checked(Ok(Vec::new()));
        assert_eq!(w.state, Drift::Same);
        assert!(w.step(Some(true)));
        w.checked(Ok(vec!["FB5 differs".into()]));
        assert_eq!(w.state, Drift::Differs(vec!["FB5 differs".into()]));
        // quiet again and again: the result stands
        assert!(!w.step(Some(true)));
        assert!(!w.step(Some(true)));
        // an editor opened and closed: compared again
        assert!(!w.step(Some(false)));
        assert_eq!(w.state, Drift::Differs(vec!["FB5 differs".into()]));
        assert!(w.step(Some(true)));
        w.checked(Err("the project folder cannot be read".into()));
        assert_eq!(
            w.state,
            Drift::Failed("the project folder cannot be read".into())
        );
        // closed in the Manager: nothing shown; opened again: compared again
        assert!(!w.step(None));
        assert_eq!(w.state, Drift::Idle);
        assert!(w.step(Some(true)));
    }

    #[test]
    fn the_count_agrees_with_its_verb() {
        assert!(differs_line(1).ends_with(": 1 block differs"));
        assert!(differs_line(3).ends_with(": 3 blocks differ"));
    }

    /// What the window does on each answer, and the line it shows.
    #[test]
    fn each_state_its_line() {
        let mut w = DriftWatch::default();
        assert_eq!(w.line(), None);
        assert_eq!(w.seen(None), Next::Nothing);
        assert_eq!(w.seen(Some(false)), Next::Redraw);
        assert!(
            matches!(w.line(), Some(Line::Note(t)) if t.starts_with("Open in SIMATIC Manager: compared"))
        );
        assert_eq!(w.seen(Some(false)), Next::Nothing);
        assert_eq!(w.seen(Some(true)), Next::Start);
        assert_eq!(
            w.line(),
            Some(Line::Note(
                "Comparing the project open in SIMATIC Manager with the project file".into()
            ))
        );
        w.checked(Ok(vec!["FB5 differs".into(), "FC7 missing".into()]));
        assert_eq!(
            w.line(),
            Some(Line::Differs(&["FB5 differs".into(), "FC7 missing".into()]))
        );
        w.checked(Ok(Vec::new()));
        assert!(matches!(w.line(), Some(Line::Note(t)) if t.contains("still the one")));
        w.checked(Err("FB5: cannot be read".into()));
        assert_eq!(
            w.line(),
            Some(Line::Note(
                "Not compared with the project open in SIMATIC Manager: FB5: cannot be read".into()
            ))
        );
        assert_eq!(w.seen(None), Next::Redraw);
        assert_eq!(w.line(), None);
    }
}
