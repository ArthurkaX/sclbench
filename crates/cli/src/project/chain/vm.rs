//! The steps of the chain that run in the STEP 7 virtual machine: the
//! import of a build into a copy of the original project and the PLCSIM
//! smoke test. The chain asks for them through [`VmSide`]; [`Driver`] is
//! `sclbench vm`'s code, and the chain's tests stand in for it.

use crate::project::vm;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// An import asked of the VM.
pub struct ImportAsk<'a> {
    /// The guest path of the original project, which the import copies.
    pub original: &'a str,
    /// The host folder of the build (`sclbench build`'s OUT).
    pub build: &'a Path,
    /// The block folder of the build to import; the only one when `None`.
    pub folder: Option<&'a str>,
    /// The name of the copies in the guest (letters and digits).
    pub name: &'a str,
    /// Where the import's summary (`import.json`) and transcript go, and
    /// the imported project under `project/`.
    pub out: &'a Path,
}

/// What an import left.
pub struct Imported {
    /// `import.json`, as `sclbench runs STORE add --from` reads it.
    pub summary: PathBuf,
    /// The guest path of the imported project, for its smoke test.
    pub guest: String,
    /// The host copy of the imported project, for `verify`.
    pub host: Option<PathBuf>,
}

/// A smoke test asked of the VM.
pub struct SmokeAsk<'a> {
    /// The guest path of the project.
    pub project: &'a str,
    /// `--template`: a project whose station reaches PLCSIM.
    pub template: Option<&'a str>,
    /// `--iface`: PLCSIM's interface.
    pub iface: Option<u32>,
    /// Where its files go.
    pub out: &'a Path,
}

/// What a smoke test left.
pub struct Smoked {
    /// `LOG.json`, as `sclbench runs STORE add --from` reads it.
    pub summary: PathBuf,
    /// `LOG.diag.txt`, the CPU's diagnostic buffer, when it gave one.
    pub diag: Option<PathBuf>,
}

/// The VM's two steps. An `Err` is a step that did not run to its end:
/// the chain records it as failed with this text as the summary.
pub trait VmSide {
    fn import(&mut self, ask: &ImportAsk<'_>) -> Result<Imported, String>;
    fn smoke(&mut self, ask: &SmokeAsk<'_>) -> Result<Smoked, String>;
}

/// `sclbench vm`'s import and smoke test, with the local VM settings.
pub struct Driver {
    pub common: vm::Common,
}

impl VmSide for Driver {
    fn import(&mut self, ask: &ImportAsk<'_>) -> Result<Imported, String> {
        let project = ask.out.join("project");
        // the chain's own folder: an older import's project goes
        if project.exists() {
            fs::remove_dir_all(&project).map_err(|e| format!("{}: {e}", project.display()))?;
        }
        let folder = match ask.folder {
            Some(folder) => folder.to_owned(),
            None => only_folder(ask.build)?,
        };
        let done = vm::import_quietly(
            &self.common,
            &vm::import::Options {
                original: ask.original.to_owned(),
                build: ask.build.to_owned(),
                // the chain imports a plain build; a merged one is imported by `vm import --other`
                other: None,
                other_program: None,
                other_folder: None,
                program_folder: None,
                // a maintenance's patch is imported by `vm import --onto`
                onto: None,
                folder,
                name: Some(ask.name.to_owned()),
                out: ask.out.to_owned(),
                fetch: Some(project),
                keep_share: false,
                record: None,
                note: String::new(),
                no_restamp: false,
            },
        )?;
        Ok(Imported {
            summary: done.json,
            guest: done.guest,
            host: done.host,
        })
    }

    fn smoke(&mut self, ask: &SmokeAsk<'_>) -> Result<Smoked, String> {
        let done = vm::smoke_quietly(
            &self.common,
            &vm::smoke::Options {
                project: ask.project.to_owned(),
                template: ask.template.map(str::to_owned),
                iface: ask.iface,
                program_path: None,
                seconds: None,
                keep: false,
                test_abort: None,
                keep_share: false,
                out: ask.out.to_owned(),
                record: None,
                note: String::new(),
            },
        )?;
        Ok(Smoked {
            summary: done.json,
            diag: done.diag,
        })
    }
}

/// The build's only block folder (`sclbench build` writes one per folder).
fn only_folder(build: &Path) -> Result<String, String> {
    let entries = fs::read_dir(build).map_err(|e| format!("{}: {e}", build.display()))?;
    let folders: Vec<String> = (entries.flatten())
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .filter(|name| !name.starts_with('.'))
        .collect();
    match folders.as_slice() {
        [one] => Ok(one.clone()),
        _ => Err(format!(
            "{} holds {} block folders: give --folder",
            build.display(),
            folders.len()
        )),
    }
}

/// The name of a store's copies in the guest: the letters and digits of
/// its file name, so a chain run again replaces its own copies.
pub fn guest_name(store: &Path) -> String {
    let stem = store.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let name: String = (stem.chars())
        .filter(char::is_ascii_alphanumeric)
        .take(20)
        .collect::<String>()
        .to_lowercase();
    match name.is_empty() {
        true => "chain".into(),
        false => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guest_name_is_the_store_s() {
        assert_eq!(guest_name(Path::new("/p/Plant-A 2.sclb")), "planta2");
        assert_eq!(guest_name(Path::new("/p/-.sclb")), "chain");
        let long = guest_name(Path::new("/p/abcdefghijklmnopqrstuvwxyz.sclb"));
        assert_eq!(long, "abcdefghijklmnopqrst");
    }

    #[test]
    fn the_only_block_folder_is_found() {
        let dir = std::env::temp_dir().join(format!("sclbench-chain-vm-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert!(fs::create_dir_all(dir.join("00000001")).is_ok());
        assert!(fs::create_dir_all(dir.join(".sclbench")).is_ok());
        assert_eq!(only_folder(&dir), Ok("00000001".into()));
        assert!(fs::create_dir_all(dir.join("00000002")).is_ok());
        assert!(only_folder(&dir).is_err_and(|e| e.contains("2 block folders")));
        let _ = fs::remove_dir_all(&dir);
    }
}
