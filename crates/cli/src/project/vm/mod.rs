//! `sclbench vm`: the steps in the STEP 7 virtual machine (import of a build, PLCSIM smoke test,
//! status), each started from here, watched and fetched, and with `--record` put in the run ledger.
//! The VM's settings are local (`config`); the guest's scripts are the ones of this binary.

pub mod config;
mod dialogs;
mod guest;
mod hygiene;
pub mod import;
mod job;
mod local;
mod markers;
pub mod share;
mod site;
pub mod smoke;
mod stall;
mod status;
mod watch;

use crate::exit::Failure;
use std::path::{Path, PathBuf};

pub struct Common {
    pub config: Option<PathBuf>,
    pub fix_acl: bool,
    pub kill_step7: bool,
}

fn fail(message: String) -> Failure {
    Failure::input(message)
}

/// Records the summary file in the store, when one is given.
fn record(store: Option<&Path>, json: &Path, note: &str) -> Result<(), String> {
    let Some(store) = store else { return Ok(()) };
    super::runs::add(store, None, json, note).map_err(|f| f.message())
}

/// The steps' site, chosen once from the settings: the VM of the development host, or this PC.
fn with_guest<T>(
    common: &Common,
    job: impl FnOnce(&site::Context) -> Result<T, String>,
) -> Result<T, String> {
    let cfg = config::load(common.config.as_deref())?;
    match cfg.mode {
        config::Mode::Guest => {
            let virsh = guest::Virsh { config: &cfg };
            virsh.ping()?;
            job(&site::Context {
                guest: &virsh,
                cfg: &cfg,
                site: &job::GuestSite,
                fix_acl: common.fix_acl,
                kill_step7: true,
                all_tasks: &[&cfg.import_task, &cfg.smoke_task],
                crash_wait: std::time::Duration::from_secs(30),
            })
        }
        config::Mode::Local => {
            let site = local::LocalSite::new(&cfg);
            let shell = local::LocalShell {
                program: site.program.clone(),
            };
            job(&site::Context {
                guest: &shell,
                cfg: &cfg,
                site: &site,
                fix_acl: common.fix_acl,
                kill_step7: common.kill_step7,
                all_tasks: &[],
                crash_wait: std::time::Duration::from_secs(30),
            })
        }
    }
}

pub fn import(common: &Common, options: &import::Options) -> Result<(), Failure> {
    import::check(options).map_err(fail)?;
    with_guest(common, |cx| import::run(cx, options)).map_err(fail)
}

pub fn smoke(common: &Common, options: &smoke::Options) -> Result<(), Failure> {
    with_guest(common, |cx| smoke::run(cx, options)).map_err(fail)
}

/// The import for a caller that reports it itself (`chain run`).
pub fn import_quietly(common: &Common, options: &import::Options) -> Result<import::Done, String> {
    import::check(options)?;
    with_guest(common, |cx| import::perform(cx, options))
}

/// The smoke test for a caller that reports it itself (`chain run`).
pub fn smoke_quietly(common: &Common, options: &smoke::Options) -> Result<smoke::Done, String> {
    with_guest(common, |cx| smoke::perform(cx, options))
}

pub fn status(common: &Common) -> Result<(), Failure> {
    let cfg = config::load(common.config.as_deref()).map_err(fail)?;
    let (lines, fit) = match cfg.mode {
        config::Mode::Guest => {
            let virsh = guest::Virsh { config: &cfg };
            virsh.ping().map_err(fail)?;
            outln!("agent: answers")?;
            status::report(&virsh, &cfg).map_err(fail)?
        }
        config::Mode::Local => {
            let site = local::LocalSite::new(&cfg);
            outln!("mode: local, 32-bit PowerShell {}", site.program)?;
            if !Path::new(&site.program).exists() {
                return Err(fail(format!(
                    "{}: not found (setting `powershell`)",
                    site.program
                )));
            }
            let shell = local::LocalShell {
                program: site.program,
            };
            status::report(&shell, &cfg).map_err(fail)?
        }
    };
    for line in lines {
        outln!("{line}")?;
    }
    match fit {
        true => Ok(()),
        false => Err(Failure::input_reported()),
    }
}
