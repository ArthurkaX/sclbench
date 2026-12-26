//! What is checked before a write starts (SPEC gint 4.6), as `sclbench vm` checks its guest in
//! local mode, but with SIMATIC Manager open (the user's own session: the Manager shows the
//! original, and the copy is added beside it). The host looks (processes, windows, STEP 7's
//! files); the decision is here, the same on every platform.

/// STEP 7's programs the import stops in the session (the SCL compiler
/// every 40 compiles, the LAD/STL/FBD editor and its helper after each batch) and PLCSIM, which
/// holds the SCL licence key while it runs (the compile then waits on a dialog no one sees). The
/// user's own editor among them would lose its unsaved work: refused, named with its PID.
/// `s7elonls64.exe`, which `Stop-Editors` stops too, is not one: the Manager starts it a second
/// after it opens a project (seen in the guest, its parent s7tgtopx), so it holds no user's work
/// and refusing it would refuse every write. A patch is written on the daemon's own path, which
/// stops no editor (it closes the window of the source it compiles): there only PLCSIM is refused.
/// That path's compile of an `.awl` source leaves `S7kafapx.exe -Embedding` running without a
/// window (holdout D, 12-11), and refusing it refused the next patch.
pub const FOREIGN: [(&str, &str, Holds); 3] = [
    ("s7sclapx.exe", "the SCL editor", Holds::Edits),
    ("s7kafapx.exe", "the LAD/STL/FBD editor", Holds::Edits),
    ("s7wsvapx.exe", "PLCSIM", Holds::Licence),
];

/// Why a program of [`FOREIGN`] stands in the way of a write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holds {
    /// The user's unsaved work, which the import stopping the editors would lose.
    Edits,
    /// The SCL licence key: every compile waits on a dialog no one sees.
    Licence,
}

/// The title of STEP 7's dialog when it finds no licence key (`sclbench vm`'s `NO_LICENCE`): a
/// compile then waits on it.
pub const NO_LICENCE: &str = "Automation License Management";

/// Where STEP 7's change notes live and whether this user may write them: the import's own.
pub use crate::ops::import_build::{NOTIFY_FILES, step7_dir, writable};

/// What the host saw.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seen {
    /// STEP 7's processes in this session: exe (lowercase) and PID.
    pub processes: Vec<(String, u32)>,
    /// The titles of the session's visible windows of STEP 7's programs.
    pub windows: Vec<String>,
    /// `Siemens\Step7` under Program Files (none: STEP 7 is not installed here).
    pub step7_dir: Option<String>,
    /// Those of [`NOTIFY_FILES`] the user cannot open for writing.
    pub unwritable: Vec<String>,
}

/// The line an administrator runs for a folder (`sclbench vm`'s `icacls_command`): Users
/// (S-1-5-32-545, by SID, as the group's name is translated) may modify the files in it.
pub fn icacls_command(dir: &str) -> String {
    format!("icacls \"{dir}\" /grant *S-1-5-32-545:(OI)(IO)(M)")
}

/// Why the write cannot start now; none when it can. `stops_editors`: the write is a first
/// import (not a patch).
pub fn refusal(seen: &Seen, stops_editors: bool) -> Option<String> {
    refusal_with(seen, stops_editors, false)
}

/// Why taking a block from the CPU cannot start now; none when it can. The CPU is reached
/// through PLCSIM, so a running PLCSIM is the target here, not a holder of the SCL licence: the
/// editors that hold the user's unsaved work, the licence dialog and STEP 7's change notes are
/// checked as for a write.
pub fn refusal_online(seen: &Seen) -> Option<String> {
    refusal_with(seen, true, true)
}

fn refusal_with(seen: &Seen, stops_editors: bool, allow_plcsim: bool) -> Option<String> {
    let Some(dir) = &seen.step7_dir else {
        return Some(
            "STEP 7 is not installed on this PC (no Siemens\\Step7 under Program Files)".into(),
        );
    };
    if let Some(title) = seen.windows.iter().find(|t| t.starts_with(NO_LICENCE)) {
        return Some(format!(
            "STEP 7 shows {title:?}: it found no licence key, and every compile would wait on that dialog; close it and check the licence"
        ));
    }
    let running: Vec<String> = seen
        .processes
        .iter()
        .filter_map(|(exe, pid)| {
            let (_, what, holds) = FOREIGN.iter().find(|(f, ..)| f.eq_ignore_ascii_case(exe))?;
            (*holds == Holds::Edits && stops_editors || *holds == Holds::Licence && !allow_plcsim)
                .then(|| format!("{what} ({exe}, PID {pid})"))
        })
        .collect();
    if !running.is_empty() {
        let why = if allow_plcsim && stops_editors {
            "the write stops STEP 7's editors in this session"
        } else if stops_editors {
            "the write stops STEP 7's editors in this session and PLCSIM takes the SCL licence"
        } else {
            "PLCSIM takes the SCL licence"
        };
        return Some(format!(
            "{} runs: {why}; close {} first",
            running.join(", "),
            if running.len() == 1 { "it" } else { "them" }
        ));
    }
    if !seen.unwritable.is_empty() {
        return Some(format!(
            "{} not writable by this user: STEP 7 would wait 2.6 s on every change (hours for a whole build); as an administrator run: {}",
            seen.unwritable.join(", "),
            icacls_command(dir)
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready() -> Seen {
        Seen {
            processes: vec![("s7tgtopx.exe".into(), 400)],
            windows: vec!["SIMATIC Manager - Plant_A".into()],
            step7_dir: Some(r"C:\Program Files (x86)\Siemens\Step7".into()),
            unwritable: vec![],
        }
    }

    #[test]
    fn each_refusal_names_its_cause() {
        assert_eq!(refusal(&ready(), true), None);
        type Change = Box<dyn Fn(&mut Seen)>;
        let table: Vec<(Change, &str)> = vec![
            (Box::new(|s| s.step7_dir = None), "not installed"),
            (
                Box::new(|s| {
                    s.windows
                        .push("Automation License Management - STEP 7".into())
                }),
                "no licence key",
            ),
            (
                Box::new(|s| s.processes.push(("s7sclapx.exe".into(), 1234))),
                "the SCL editor (s7sclapx.exe, PID 1234) runs",
            ),
            (
                Box::new(|s| s.processes.push(("S7kafapx.exe".into(), 77))),
                "LAD/STL/FBD editor (S7kafapx.exe, PID 77)",
            ),
            (
                Box::new(|s| s.processes.push(("s7wsvapx.exe".into(), 9))),
                "PLCSIM",
            ),
            (
                Box::new(|s| s.unwritable.push("NotiFile.dat".into())),
                r#"icacls "C:\Program Files (x86)\Siemens\Step7" /grant *S-1-5-32-545:(OI)(IO)(M)"#,
            ),
        ];
        for (change, want) in table {
            let mut seen = ready();
            change(&mut seen);
            let why = refusal(&seen, true).unwrap_or_default();
            assert!(why.contains(want), "{want:?} not in {why:?}");
        }
    }

    #[test]
    fn the_manager_and_other_programs_are_no_cause() {
        let mut seen = ready();
        seen.processes.push(("s7daemon.exe".into(), 5));
        seen.processes.push(("s7write32.exe".into(), 6));
        // the Manager's own helper, started with every project it opens
        seen.processes.push(("S7elonls64.exe".into(), 5404));
        seen.windows.push("LAD/STL/FBD - FB1".into());
        assert_eq!(refusal(&seen, true), None);
    }

    /// A patch stops no editor: an editor is no cause there, PLCSIM still is.
    #[test]
    fn a_patch_minds_only_plcsim() {
        let mut seen = ready();
        seen.processes.push(("S7kafapx.exe".into(), 7116));
        seen.processes.push(("s7sclapx.exe".into(), 12));
        assert_eq!(refusal(&seen, false), None);
        assert!(refusal(&seen, true).is_some());
        seen.processes.push(("s7wsvapx.exe".into(), 9));
        let why = refusal(&seen, false).unwrap_or_default();
        assert!(
            why.starts_with("PLCSIM (s7wsvapx.exe, PID 9) runs: PLCSIM takes"),
            "{why}"
        );
    }
    /// Taking a block from the CPU reads PLCSIM, so PLCSIM is the target, not a refusal; editors
    /// and STEP 7's files are still checked.
    #[test]
    fn taking_from_the_cpu_allows_plcsim_but_not_editors() {
        let mut seen = ready();
        seen.processes.push(("s7wsvapx.exe".into(), 9));
        assert_eq!(refusal_online(&seen), None);
        seen.processes.push(("s7kafapx.exe".into(), 77));
        let why = refusal_online(&seen).unwrap_or_default();
        assert!(
            why.contains("LAD/STL/FBD editor (s7kafapx.exe, PID 77)"),
            "{why}"
        );
        seen.processes.retain(|(n, _)| n != "s7kafapx.exe");
        seen.unwritable.push("RegFile.dat".into());
        let why = refusal_online(&seen).unwrap_or_default();
        assert!(why.contains("RegFile.dat"), "{why}");
    }
}
