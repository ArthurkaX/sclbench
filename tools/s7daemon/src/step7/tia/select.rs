//! Pure selection of the target TIA Portal process from `TiaPortal.GetProcesses()`.

use crate::step7::tia::protocol::{ProcessInfo, ProgramInfo, TiaError};

/// Pick which TIA Portal process to attach to.
///
/// - When `pid` is given, that process must exist and have an open project.
/// - When `pid` is `None`:
///   - 0 processes -> [`TiaError::NoTiaRunning`]
///   - 1 process with empty `project_path` -> [`TiaError::NoProjectOpen`]
///   - 1 process with a project -> that process
///   - several processes -> [`TiaError::Other`] listing their PIDs and project paths
pub fn pick_process(procs: &[ProcessInfo], pid: Option<u32>) -> Result<&ProcessInfo, TiaError> {
    if let Some(want) = pid {
        let p = procs
            .iter()
            .find(|p| p.pid == want)
            .ok_or_else(|| TiaError::Other(format!("TIA Portal pid {want} is not running")))?;
        if p.project_path.trim().is_empty() {
            return Err(TiaError::NoProjectOpen);
        }
        return Ok(p);
    }
    match procs {
        [] => Err(TiaError::NoTiaRunning),
        [only] => {
            if only.project_path.trim().is_empty() {
                Err(TiaError::NoProjectOpen)
            } else {
                Ok(only)
            }
        }
        many => {
            let summary: Vec<String> = many
                .iter()
                .map(|p| {
                    let proj = if p.project_path.trim().is_empty() {
                        "(no project)"
                    } else {
                        p.project_path.as_str()
                    };
                    format!("pid {} ({proj})", p.pid)
                })
                .collect();
            Err(TiaError::Other(format!(
                "several TIA Portal instances running; pass --pid: {}",
                summary.join(", ")
            )))
        }
    }
}

/// Pick the TIA Portal a new project is made in: one instance holds one project, so it is one
/// without a project. An instance with a project is never chosen by itself.
pub fn pick_free_process(
    procs: &[ProcessInfo],
    pid: Option<u32>,
) -> Result<&ProcessInfo, TiaError> {
    let free = |p: &&ProcessInfo| p.project_path.trim().is_empty();
    let busy = |p: &ProcessInfo| {
        TiaError::Other(format!(
            "TIA Portal (pid {}) has {} open; close it there first: the new project needs a TIA Portal without one",
            p.pid, p.project_path
        ))
    };
    if let Some(want) = pid {
        let p = procs
            .iter()
            .find(|p| p.pid == want)
            .ok_or_else(|| TiaError::Other(format!("TIA Portal pid {want} is not running")))?;
        return if free(&p) { Ok(p) } else { Err(busy(p)) };
    }
    let mut found = procs.iter().filter(free);
    match (found.next(), found.next()) {
        (Some(only), None) => Ok(only),
        (Some(_), Some(_)) => {
            let pids: Vec<String> = procs
                .iter()
                .filter(free)
                .map(|p| p.pid.to_string())
                .collect();
            Err(TiaError::Other(format!(
                "several TIA Portal instances without a project; pass --pid: {}",
                pids.join(", ")
            )))
        }
        (None, _) => Err(procs.first().map_or(TiaError::NoTiaRunning, busy)),
    }
}

pub fn pick_program(progs: &[ProgramInfo], want: Option<&str>) -> Result<ProgramInfo, TiaError> {
    if let Some(w) = want {
        return progs
            .iter()
            .find(|p| p.id.eq_ignore_ascii_case(w) || p.name.eq_ignore_ascii_case(w))
            .cloned()
            .ok_or_else(|| TiaError::Other(format!("PLC program not found: {w}")));
    }
    match progs {
        [] => Err(TiaError::Other("no PLC programs in open project".into())),
        [only] => Ok(only.clone()),
        many => {
            let listed: Vec<String> = many
                .iter()
                .map(|p| format!("{} (id: {})", p.name, p.id))
                .collect();
            Err(TiaError::Other(format!(
                "more than one PLC; pass --program: {}",
                listed.join(", ")
            )))
        }
    }
}

#[cfg(test)]
mod free_tests {
    use super::*;

    fn tia(pid: u32, project: &str) -> ProcessInfo {
        ProcessInfo {
            pid,
            project_path: project.into(),
            mode: String::new(),
        }
    }

    #[test]
    fn a_new_project_goes_into_the_tia_without_one() {
        let pick = |procs: &[ProcessInfo], pid| {
            pick_free_process(procs, pid)
                .map(|p| p.pid)
                .map_err(|e| e.to_string())
        };
        assert_eq!(pick(&[tia(1, "")], None), Ok(1));
        assert_eq!(pick(&[tia(1, "C:\\P\\P.ap18"), tia(2, "")], None), Ok(2));
        assert!(
            pick(&[tia(1, "C:\\P\\P.ap18")], None)
                .unwrap_err()
                .contains("P.ap18")
        );
        assert!(
            pick(&[tia(1, "C:\\P\\P.ap18")], Some(1))
                .unwrap_err()
                .contains("P.ap18")
        );
        assert!(
            pick(&[tia(1, ""), tia(2, "")], None)
                .unwrap_err()
                .contains("1, 2")
        );
        assert_eq!(pick(&[tia(1, ""), tia(2, "")], Some(2)), Ok(2));
        assert!(pick(&[], None).is_err());
        assert!(pick(&[tia(1, "")], Some(9)).is_err());
    }
}
