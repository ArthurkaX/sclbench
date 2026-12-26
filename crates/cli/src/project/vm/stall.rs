//! What is done with a job that did not end by itself, before anything is stopped or removed: its
//! files are fetched, so that the case can be read, and its summary says whether the work was over.
//! On 12-07 a smoke test's log stopped at `stop PLCSIM`, its `done` line never came, and nothing
//! was left to tell whether the JSON before that line had been written.

use super::config::VmConfig;
use super::site::{Context, Results};
use std::path::{Path, PathBuf};

pub struct Rescued {
    pub files: Vec<PathBuf>,
    /// The summary was fetched and is whole.
    pub finished: bool,
}

impl Rescued {
    /// The line of the report that names what was fetched.
    pub fn said(&self) -> String {
        match self.files.is_empty() {
            true => "No file of the job could be fetched.".into(),
            false => {
                let names: Vec<String> =
                    self.files.iter().map(|p| p.display().to_string()).collect();
                format!("Fetched before the stop: {}", names.join(", "))
            }
        }
    }
}

fn parsed(path: &Path) -> Option<serde_json::Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
}

/// A script writes its summary in one piece at its end: a JSON object that parses and has the
/// time it finished was written whole (it may still carry an `error`).
pub fn written(path: &Path) -> bool {
    parsed(path).is_some_and(|v| v.get("finished").is_some())
}

/// A summary that carries an error is never a finished job, even when the script wrote its
/// `finished` time (`import.json` of an import that stopped). The job's old summary was removed
/// before the launch.
fn whole_summary(path: &Path) -> bool {
    parsed(path).is_some_and(|v| {
        v.get("finished").is_some()
            && v.get("error")
                .and_then(serde_json::Value::as_str)
                .is_none_or(|e| e.trim().is_empty())
    })
}

/// Fetches each of the job's files by itself: one that cannot be copied does not lose the others.
pub fn rescue(cx: &Context, results: &Results) -> Rescued {
    let mut rescued = Rescued {
        files: vec![],
        finished: false,
    };
    for (index, file) in results.files().into_iter().enumerate() {
        match cx.site.fetch(cx, &[file], results.dir) {
            Ok(got) => {
                // the summary is the first
                if index == 0 {
                    rescued.finished = got.first().is_some_and(|p| whole_summary(p));
                }
                rescued.files.extend(got);
            }
            Err(e) => eprintln!("WARNING: {} was not fetched: {e}", file.0),
        }
    }
    rescued
}

pub fn warn_finished(cfg: &VmConfig, len: u64) {
    eprintln!(
        "WARNING: the log stopped growing at {len} bytes for {} min, but the job's summary is whole: \
         the job is finished and only its end line is missing; going on",
        cfg.stall.as_secs() / 60
    );
}
