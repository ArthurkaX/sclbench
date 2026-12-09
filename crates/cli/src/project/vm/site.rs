//! Where the STEP 7 steps run, chosen once from the settings (`config::Mode`): in a VM driven from
//! this host (`job::GuestSite`: copies through a shared folder, a scheduled task of the interactive
//! user) or on this PC (`local::LocalSite`: the same scripts, run directly as the current user).
//! `import` and `smoke` write their steps against this trait and do not branch on the mode.

use super::config::VmConfig;
use super::guest::{Guest, Output, quote};
use std::path::{Path, PathBuf};

/// The scripts of the repository; the ones that run are always these (embedded in the binary).
pub const SCRIPTS: [(&str, &str); 5] = [
    (
        "import_build.ps1",
        include_str!("../../../../../tools/step7/import_build.ps1"),
    ),
    (
        "plcsim_smoke.ps1",
        include_str!("../../../../../tools/step7/plcsim_smoke.ps1"),
    ),
    (
        "plcsim_combo.ps1",
        include_str!("../../../../../tools/step7/plcsim_combo.ps1"),
    ),
    (
        "plcsim_diag.ps1",
        include_str!("../../../../../tools/step7/plcsim_diag.ps1"),
    ),
    (
        "sclwins.ps1",
        include_str!("../../../../../tools/step7/sclwins.ps1"),
    ),
];

pub struct Spec<'a> {
    pub task: &'a str,
    pub launcher: &'a str,
    pub launcher_text: &'a str,
    pub log: &'a str,
    pub end_pattern: &'a str,
    /// Commands before the launch (copy inputs, clear the old log).
    pub prepare: &'a str,
    /// Paths of an earlier run's results (log, summary): removed before the launch and checked
    /// to be gone, as a log that already says `done` would end the wait at once with the old result.
    pub stale: &'a [String],
    pub tag: &'a str,
    pub results: Results<'a>,
}

/// What a job leaves, each file as `(path where the step ran, name under dir)`.
#[derive(Clone, Copy)]
pub struct Results<'a> {
    pub dir: &'a Path,
    /// The JSON the script writes when its work is over.
    pub summary: (&'a str, &'a str),
    /// The log and whatever else tells of the run.
    pub others: &'a [(&'a str, &'a str)],
}

impl<'a> Results<'a> {
    pub fn files(&self) -> Vec<(&'a str, &'a str)> {
        std::iter::once(self.summary)
            .chain(self.others.iter().copied())
            .collect()
    }
}

pub struct Context<'a> {
    pub guest: &'a dyn Guest,
    pub cfg: &'a VmConfig,
    pub site: &'a dyn Site,
    pub fix_acl: bool,
    /// `--kill-step7`: stop the STEP 7 helpers and PLCSIM that run (local mode; in the guest a job
    /// stops them anyway).
    pub kill_step7: bool,
    /// Scheduled tasks to end before a job (guest mode; none locally).
    pub all_tasks: &'a [&'a str],
}

/// The build as the job sees it.
pub struct StagedBuild {
    /// Its path in the guest, or the path as given when the steps run locally.
    pub guest_path: String,
    pub shared_root: PathBuf,
    /// Present only when this run copied the build into `shared_host/vm-in/...`.
    /// `None` when the caller's build folder was already inside `shared_host`, or locally.
    pub staged_dir: Option<PathBuf>,
}

pub trait Site {
    fn is_local(&self) -> bool;
    /// The folder the scripts are in (for the job's commands); written there if need be.
    fn put_scripts(&self, cfg: &VmConfig) -> Result<String, String>;
    /// The folder the copies of this run are staged in (cleaned after it).
    fn shared_root(&self, cfg: &VmConfig) -> Result<PathBuf, String>;
    fn stage_build(&self, cfg: &VmConfig, build: &Path, name: &str) -> Result<StagedBuild, String>;
    /// Starts the launcher and watches its log until it ends, stalls or the time is out.
    fn run(&self, cx: &Context, spec: &Spec) -> Result<(), String>;
    /// Brings the files (`(path where the step ran, name under out_dir)`) to `out_dir`; the ones
    /// that are not there are left out.
    fn fetch(
        &self,
        cx: &Context,
        files: &[(&str, &str)],
        out_dir: &Path,
    ) -> Result<Vec<PathBuf>, String>;
    /// The project folder `copy` brought into `dir`; `staged` names it under `vm-out/`.
    fn fetch_project(
        &self,
        cx: &Context,
        copy: &str,
        staged: &str,
        dir: &Path,
    ) -> Result<PathBuf, String>;
}

pub fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let target = to.join(entry.file_name());
        match entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            true => copy_tree(&entry.path(), &target)?,
            false => std::fs::copy(entry.path(), &target)
                .map(|_| ())
                .map_err(|e| format!("{}: {e}", target.display()))?,
        }
    }
    Ok(())
}

/// Printed by the launch script after its last step; without it nothing is started.
pub const READY: &str = "sclb-launch-ready";

/// The commands that remove the old results and check that they are gone.
pub fn stale_removal(stale: &[String]) -> Result<String, String> {
    let mut script = String::new();
    for path in stale {
        let q = quote(path)?;
        script += &format!(
            " Remove-Item {q} -Recurse -Force -EA 0; if (Test-Path {q}) {{ throw 'old result not removed: ' + {q} }};"
        );
    }
    Ok(script)
}

pub fn check_launch_prepared(out: &Output) -> Result<(), String> {
    if out.exit != 0 || !out.out.lines().any(|l| l.trim() == READY) {
        return Err(format!(
            "preparing the launch failed (exit {}), nothing started: {}",
            out.exit,
            out.out.trim()
        ));
    }
    Ok(())
}
