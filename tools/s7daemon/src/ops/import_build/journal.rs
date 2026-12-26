//! `import.log`: one line per step, `HH:mm:ss TEXT`, appended as the import goes, in the forms
//! `ops::import_build` writes (`write_build::log` reads them while a write runs).

use chrono::{DateTime, Local, TimeDelta};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub(super) struct Journal {
    path: PathBuf,
    /// The time of the last line: a clock set back past it is said once.
    last: DateTime<Local>,
    /// Each line on stdout too (the console program's transcript).
    echo: bool,
}

impl Journal {
    /// The log at `path`, emptied.
    pub(super) fn create(path: &Path, echo: bool) -> Result<Journal, String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::write(path, b"").map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Journal {
            path: path.to_path_buf(),
            last: Local::now(),
            echo,
        })
    }

    pub(super) fn say(&mut self, text: &str) {
        let now = Local::now();
        // A guest's clock set right by a jump back mid-run (12 h, testproj/mega import lu3)
        // leaves an FB compiled before it newer than an FB compiled after it that holds it as a
        // multi-instance: STEP 7 then refuses the latter's instance DB ("Time stamp of the FB
        // ... is more recent")
        if now < self.last - TimeDelta::minutes(1) {
            let w = format!(
                "{} WARNING the clock went back from {}: the instance DBs of FBs holding multi-instances compiled before may fail on time stamps; run the import again",
                now.format("%H:%M:%S"),
                self.last.format("%H:%M:%S")
            );
            self.append(&w);
        }
        self.last = now;
        self.append(&format!("{} {text}", now.format("%H:%M:%S")));
    }

    /// A line appended; another program holding the file (a look at the log, a virus scanner)
    /// is waited for, and a line lost at last does not end the import.
    fn append(&self, line: &str) {
        append_line(&self.path, self.echo, line);
    }
}

/// One line into the import log, also on stdout when the console program echoes it.
pub(super) fn say_to(path: &Path, echo: bool, text: &str) {
    let now = Local::now();
    append_line(path, echo, &format!("{} {text}", now.format("%H:%M:%S")));
}

fn append_line(path: &Path, echo: bool, line: &str) {
    if echo {
        let mut out = std::io::stdout();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
    for _ in 0..10 {
        let opened = std::fs::OpenOptions::new().append(true).open(path);
        if let Ok(mut f) = opened
            && f.write_all(format!("{line}\r\n").as_bytes()).is_ok()
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}
