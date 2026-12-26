//! Whose window is in front, and whether the hotkey is ours then. The key (Alt+Q by default; a
//! Ctrl+Alt key is AltGr, `@` on a German keyboard) is taken from no program the user types in: it is
//! registered while SIMATIC Manager is in front and, while a run goes, while a window the run
//! brought up is: one of a process the daemon started (a COM helper) or
//! of a STEP 7 program started since the run began. On the VM (dhot) a 1 brings the SCL compiler
//! (`s7sclapx -Embedding`, started by DCOM) to the front for every source it compiles, its editor
//! and its progress dialog, for a few seconds each: without this the key did nothing then.

/// SIMATIC Manager's executable, lowercase.
pub const MANAGER_EXE: &str = "s7tgtopx.exe";

/// The window Windows shows in place of a top-level window that does not answer for 5 s.
pub const GHOST_CLASS: &str = "Ghost";

/// What the daemon knows of the foreground window's process.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seen {
    /// The executable's file name, lowercase; `None` when the process cannot be opened.
    pub exe: Option<String>,
    /// The window's class.
    pub class: String,
    /// The process is this daemon.
    pub ours: bool,
    /// The process was started by this daemon.
    pub child: bool,
    /// The process started after the run began (only asked while a run goes).
    pub since_run: bool,
    /// For a ghost window: the executable of the window it stands for.
    pub ghost_of: Option<String>,
}

/// Whose the foreground window is, as far as the hotkey goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Front {
    /// SIMATIC Manager, a dialog of it, or the ghost of its window while it does not answer.
    Manager,
    /// A process this daemon started: a COM helper.
    Child,
    /// A STEP 7 program (other than the Manager) started since the run began.
    Step7OfRun,
    /// A STEP 7 program that was there before the run: one the user works in.
    Step7,
    /// This daemon's own windows (the quick window, a message box).
    Ours,
    Other,
}

impl Front {
    pub fn of(seen: &Seen) -> Front {
        let exe = seen.exe.as_deref().unwrap_or("");
        let ghost = seen.class == GHOST_CLASS && seen.ghost_of.as_deref() == Some(MANAGER_EXE);
        if exe == MANAGER_EXE || ghost {
            Front::Manager
        } else if seen.ours {
            Front::Ours
        } else if seen.child {
            Front::Child
        } else if exe.starts_with("s7") && exe.ends_with(".exe") {
            if seen.since_run {
                Front::Step7OfRun
            } else {
                Front::Step7
            }
        } else {
            Front::Other
        }
    }

    /// The hotkey is registered with this in front (`running`: a run goes).
    pub fn hotkey(self, running: bool) -> bool {
        match self {
            Front::Manager => true,
            Front::Child | Front::Step7OfRun => running,
            Front::Step7 | Front::Ours | Front::Other => false,
        }
    }

    /// For the log.
    pub fn label(self) -> &'static str {
        match self {
            Front::Manager => "the Manager",
            Front::Child => "a process of ours",
            Front::Step7OfRun => "STEP 7, started by the run",
            Front::Step7 => "STEP 7",
            Front::Ours => "s7daemon",
            Front::Other => "another program",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(exe: &str, class: &str) -> Seen {
        Seen {
            exe: (!exe.is_empty()).then(|| exe.into()),
            class: class.into(),
            ..Seen::default()
        }
    }

    struct Case {
        exe: &'static str,
        class: &'static str,
        /// child, since_run, ours
        flags: (bool, bool, bool),
        ghost_of: Option<&'static str>,
        front: Front,
        idle: bool,
        running: bool,
    }

    fn c(
        exe: &'static str,
        class: &'static str,
        flags: (bool, bool, bool),
        ghost_of: Option<&'static str>,
        front: Front,
        idle: bool,
        running: bool,
    ) -> Case {
        Case {
            exe,
            class,
            flags,
            ghost_of,
            front,
            idle,
            running,
        }
    }

    fn manager_cases() -> Vec<Case> {
        let none = (false, false, false);
        vec![
            // the Manager's main window and its dialogs, run or not
            c(
                "s7tgtopx.exe",
                "s7tgtopx",
                none,
                None,
                Front::Manager,
                true,
                true,
            ),
            c(
                "s7tgtopx.exe",
                "#32770",
                none,
                None,
                Front::Manager,
                true,
                true,
            ),
            // the ghost of the Manager's window while it does not answer; of another program's: not
            c(
                "dwm.exe",
                "Ghost",
                none,
                Some("s7tgtopx.exe"),
                Front::Manager,
                true,
                true,
            ),
            c(
                "dwm.exe",
                "Ghost",
                none,
                Some("notepad.exe"),
                Front::Other,
                false,
                false,
            ),
            c("dwm.exe", "Ghost", none, None, Front::Other, false, false),
        ]
    }

    fn run_cases() -> Vec<Case> {
        let child = (true, true, false);
        let since = (false, true, false);
        vec![
            // the COM helpers, started by us
            c(
                "s7read32.exe",
                "OleMainThreadWndClass",
                child,
                None,
                Front::Child,
                false,
                true,
            ),
            c(
                "s7write32.exe",
                "#32770",
                child,
                None,
                Front::Child,
                false,
                true,
            ),
            // STEP 7 programs the run brought up (its COM server, the SCL compiler, an editor)
            c(
                "s7sclapx.exe",
                "#32770",
                since,
                None,
                Front::Step7OfRun,
                false,
                true,
            ),
            c(
                "s7kafapx.exe",
                "AfxFrameOrView42",
                since,
                None,
                Front::Step7OfRun,
                false,
                true,
            ),
        ]
    }

    fn other_cases() -> Vec<Case> {
        let none = (false, false, false);
        let since = (false, true, false);
        let ours = (false, false, true);
        vec![
            // a STEP 7 editor the user had open before: they type in it
            c(
                "s7sclapx.exe",
                "AfxFrameOrView42",
                none,
                None,
                Front::Step7,
                false,
                false,
            ),
            c(
                "s7symapx.exe",
                "#32770",
                none,
                None,
                Front::Step7,
                false,
                false,
            ),
            // other programs, also ones started while a run goes
            c(
                "notepad.exe",
                "Notepad",
                since,
                None,
                Front::Other,
                false,
                false,
            ),
            c(
                "explorer.exe",
                "Shell_TrayWnd",
                none,
                None,
                Front::Other,
                false,
                false,
            ),
            c("", "", none, None, Front::Other, false, false),
            // our own windows: the quick window closes on Esc, the key is not needed there
            c(
                "s7daemon.exe",
                "Zed::Window",
                ours,
                None,
                Front::Ours,
                false,
                false,
            ),
        ]
    }

    #[test]
    fn hotkey_by_front() {
        let cases: Vec<Case> = manager_cases()
            .into_iter()
            .chain(run_cases())
            .chain(other_cases())
            .collect();
        for (i, k) in cases.iter().enumerate() {
            let s = Seen {
                child: k.flags.0,
                since_run: k.flags.1,
                ours: k.flags.2,
                ghost_of: k.ghost_of.map(Into::into),
                ..seen(k.exe, k.class)
            };
            let front = Front::of(&s);
            assert_eq!(front, k.front, "case {i}: {} {}", k.exe, k.class);
            assert_eq!(front.hotkey(false), k.idle, "case {i} idle");
            assert_eq!(front.hotkey(true), k.running, "case {i} running");
        }
    }
}
