//! The work folder of a chain and its state, `chain.json`: the chain's id,
//! the run each step recorded and what each step left for the steps after
//! it. A resumed chain reads its inputs from there; a step run again clears
//! what the steps depending on it left, as that came from an older input.

use super::Step;
use crate::exit::Failure;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

const STATE: &str = "chain.json";

/// The folder of a chain's artefacts:
///
/// ```text
/// WORK/chain.json        the state
/// WORK/build/            sclbench build's OUT; build.txt its report
/// WORK/import/           import.json, the transcript, project/ (the import)
/// WORK/verify.txt        sclbench verify's output
/// WORK/smoke-orig/       LOG.json and LOG.diag.txt of the original
/// WORK/smoke-new/        the same of the rebuild
/// WORK/compare.txt       the two buffers compared, a line per event
/// ```
pub struct Work {
    dir: PathBuf,
}

impl Work {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// `chain/` beside the `.sclb`.
    pub fn beside(store: &Path) -> Self {
        Self::new(store.parent().unwrap_or(Path::new(".")).join("chain"))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// A file or folder of the work folder, as the layout above names it.
    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// The step's own folder (import, smoke-orig, smoke-new), created.
    pub fn folder(&self, step: Step) -> Result<PathBuf, String> {
        let dir = self.dir.join(step.code());
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(dir)
    }

    /// The state left by an earlier run of the chain, if any.
    pub fn load(&self) -> Result<Option<State>, Failure> {
        let path = self.dir.join(STATE);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Failure::input(format!("{}: {e}", path.display()))),
        };
        serde_json::from_str(&text)
            .map(Some)
            .map_err(|e| Failure::input(format!("{}: {e}", path.display())))
    }

    pub fn save(&self, state: &State) -> Result<(), Failure> {
        let path = self.dir.join(STATE);
        let write = || -> std::io::Result<()> {
            fs::create_dir_all(&self.dir)?;
            let text = serde_json::to_string_pretty(state).map_err(std::io::Error::other)?;
            fs::write(&path, text + "\n")
        };
        write().map_err(|e| Failure::input(format!("{}: {e}", path.display())))
    }
}

/// A step's run in the ledger.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct StepRun {
    pub run: i64,
    pub verdict: String,
    pub summary: String,
    #[serde(default)]
    pub seconds: u64,
}

/// What the steps left for the steps after them.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq, Eq)]
pub struct Outputs {
    /// The build folder.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub build: Option<PathBuf>,
    /// The host copy of the imported project.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub imported: Option<PathBuf>,
    /// The guest path of the imported project.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub imported_guest: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub diag_orig: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub diag_new: Option<PathBuf>,
}

impl Outputs {
    /// Forgets what `step` left.
    fn clear(&mut self, step: Step) {
        match step {
            Step::Build => self.build = None,
            Step::Import => (self.imported, self.imported_guest) = (None, None),
            Step::SmokeOrig => self.diag_orig = None,
            Step::SmokeNew => self.diag_new = None,
            Step::Verify | Step::Compare => {}
        }
    }
}

/// `chain.json`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct State {
    /// The chain's id, in the `args` of every run it records.
    pub chain: String,
    /// The `.sclb` the chain builds from and records into.
    pub store: PathBuf,
    /// The block folder, when the project has several.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub folder: Option<String>,
    /// The guest path of the original project.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub original_guest: Option<String>,
    /// The smoke tests' template project and PLCSIM interface.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub template: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub iface: Option<u32>,
    #[serde(default)]
    pub runs: BTreeMap<Step, StepRun>,
    #[serde(default)]
    pub outputs: Outputs,
}

impl State {
    pub fn new(chain: String, store: PathBuf) -> Self {
        Self {
            chain,
            store,
            folder: None,
            original_guest: None,
            template: None,
            iface: None,
            runs: BTreeMap::new(),
            outputs: Outputs::default(),
        }
    }

    /// Before `step` runs: forgets its own outputs and run, and those of
    /// every step depending on it.
    pub fn invalidate(&mut self, step: Step) {
        for later in Step::ALL.into_iter().filter(|s| s.depends_on(step)) {
            self.outputs.clear(later);
            self.runs.remove(&later);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_build_forgets_the_import_but_not_the_original_smoke() {
        let mut state = State::new("c1".into(), "p.sclb".into());
        state.outputs = Outputs {
            build: Some("b".into()),
            imported: Some("i".into()),
            imported_guest: Some("g".into()),
            diag_orig: Some("o".into()),
            diag_new: Some("n".into()),
        };
        state.invalidate(Step::Build);
        let left = Outputs {
            diag_orig: Some("o".into()),
            ..Outputs::default()
        };
        assert_eq!(state.outputs, left);
    }

    #[test]
    fn the_state_reads_back_as_written() {
        let dir = std::env::temp_dir().join(format!("sclbench-chain-work-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let work = Work::new(dir.clone());
        assert!(work.load().is_ok_and(|s| s.is_none()));
        let mut state = State::new("c1".into(), "p.sclb".into());
        state.runs.insert(
            Step::SmokeOrig,
            StepRun {
                run: 3,
                verdict: "ok".into(),
                summary: "s".into(),
                seconds: 7,
            },
        );
        state.outputs.imported_guest = Some("C:\\x".into());
        assert!(work.save(&state).is_ok());
        assert_eq!(work.load().ok().flatten(), Some(state));
        let text = fs::read_to_string(work.path(STATE)).expect("state");
        assert!(text.contains("\"smoke-orig\""), "{text}");
        let _ = fs::remove_dir_all(&dir);
    }
}
