//! The session's state: `Simatic.Simatic`, the project open, its programs; the lookups every
//! command shares (a program by name and parent, its Blocks and Sources folders, a block or source
//! by name) and the log.

use super::com::{ComError, Disp, Variant, simatic};
use s7com::protocol::{Listed, Opened, Program};
use s7com::rules::{
    BLOCKS_NAMES, BLOCKS_TYPE, SOURCES_NAMES, SOURCES_TYPE, log_path_parts, program_matches,
    project_add_error, project_language, same_folder, select_by_location,
};
use std::collections::{BTreeSet, HashMap};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

/// The log of the command going: `<out>\s7daemon.log`, as the one-shot helpers kept it.
#[derive(Default)]
pub struct Log {
    file: Option<PathBuf>,
}

impl Log {
    /// The command's folder: made, and its log the one written from now on.
    pub fn set_folder(&mut self, out: &str) -> Result<(), String> {
        let dir = Path::new(out);
        std::fs::create_dir_all(dir).map_err(|e| format!("{out}: {e}"))?;
        self.file = Some(dir.join("s7daemon.log"));
        Ok(())
    }

    pub fn say(&self, text: &str) {
        let Some(file) = &self.file else { return };
        // SAFETY: one struct out
        let t = unsafe {
            let mut t = std::mem::zeroed();
            GetLocalTime(&mut t);
            t
        };
        let line = format!(
            "{:02}:{:02}:{:02} {text}\r\n",
            t.wHour, t.wMinute, t.wSecond
        );
        // a log line lost (the file held by another program) must not fail the command
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)
        {
            let _ = f.write_all(line.as_bytes());
        }
    }
}

pub struct OpenProject {
    pub name: String,
    pub path: String,
    pub programs: Vec<(Program, String, Disp)>,
    pub added: bool,
}

#[derive(Default)]
pub struct Session {
    s7: Option<Disp>,
    pub project: Option<OpenProject>,
    pub log: Log,
    /// Editor PIDs this helper started or saw windowless: a later Compile() outwaits them.
    pub helper_editors: BTreeSet<u32>,
    pub smoke: super::smoke::SmokeState,
}

/// A program's parent's name, "" when it has none or it is the project itself (on the VM an S7
/// program's Parent was the project, not its CPU).
pub(super) fn parent_name(program: &Disp, project: &str) -> String {
    let parent = program
        .object("Parent")
        .map(|p| p.text("Name"))
        .unwrap_or_default();
    if parent == project {
        String::new()
    } else {
        parent
    }
}

/// A folder of a program by its COM type, else by its English or German name.
pub fn folder(program: &Disp, kind: i64, names: &[&str]) -> Option<Disp> {
    let all = program.members("Next");
    let by_type = all.iter().position(|f| f.int("ConcreteType") == kind);
    let at = by_type.or_else(|| {
        all.iter()
            .position(|f| names.contains(&f.text("Name").as_str()))
    })?;
    all.into_iter().nth(at)
}

pub fn blocks_folder(program: &Disp) -> Option<Disp> {
    folder(program, BLOCKS_TYPE, &BLOCKS_NAMES)
}

pub fn sources_folder(program: &Disp) -> Option<Disp> {
    folder(program, SOURCES_TYPE, &SOURCES_NAMES)
}

/// A folder's members by name: one pass over its COM items, then looked up (a pass per name
/// took seconds with 500 blocks, as `ops::import_build` notes).
pub fn by_name(folder: &Disp) -> HashMap<String, Disp> {
    folder
        .members("Next")
        .into_iter()
        .map(|x| (x.text("Name"), x))
        .collect()
}

/// The first `.s7p` file of a project folder.
fn s7p_file(folder: &str) -> Result<PathBuf, String> {
    let entries = std::fs::read_dir(folder).map_err(|e| format!("{folder}: {e}"))?;
    entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("s7p")))
        .ok_or_else(|| format!("no .s7p in {folder}"))
}

impl Session {
    /// Releases the `Simatic.Simatic` server and its project references: the next command
    /// starts COM again, as a new object.
    pub fn reset_simatic(&mut self) {
        self.project = None;
        self.s7 = None;
    }

    /// Takes the `Simatic.Simatic` server out to close it, forgetting the open project.
    pub(super) fn take_simatic(&mut self) -> Option<Disp> {
        self.project = None;
        self.s7.take()
    }

    pub fn simatic(&mut self) -> Result<Disp, String> {
        if let Some(s) = &self.s7 {
            return Ok(s.clone());
        }
        let s = simatic().map_err(String::from)?;
        self.s7 = Some(s.clone());
        Ok(s)
    }

    /// The projects STEP 7 lists for this Windows user whose folder is `folder` (names repeat).
    fn listed(&mut self, folder: &str) -> Result<Vec<Disp>, String> {
        let s7 = self.simatic()?;
        Ok(s7
            .members("Projects")
            .into_iter()
            .filter(|p| same_folder(&p.text("LogPath"), folder))
            .collect())
    }

    /// The project at `folder` among those listed, `Projects.Add` of its `.s7p` when missing and
    /// `add`; with whether it was added.
    fn find_or_add(&mut self, folder: &str, add: bool) -> Result<(Disp, bool), String> {
        let mut hits = self.listed(folder)?;
        if hits.len() > 1 {
            return Err(format!("STEP 7 lists {folder} {} times", hits.len()));
        }
        if let Some(p) = hits.pop() {
            return Ok((p, false));
        }
        if !add {
            let user = std::env::var("USERNAME").unwrap_or_else(|_| "?".into());
            return Err(format!(
                "STEP 7 does not list {folder} for {user} (open it once in SIMATIC Manager by File > Open > Browse as this user: that adds it to the list)"
            ));
        }
        let s7p = s7p_file(folder)?;
        let s7p = s7p.display().to_string();
        let list = self.simatic()?.object("Projects").map_err(String::from)?;
        let p = list
            .call("Add", vec![Variant::text(&s7p)])
            .map_err(|e| project_add_error(&s7p, &e.0, project_language(Path::new(folder))))?
            .into_object()
            .ok_or_else(|| format!("{s7p} not added to STEP 7's project list: no project"))?;
        self.log.say(&format!(
            "registered {s7p} in STEP 7's project list (it was missing)"
        ));
        Ok((p, true))
    }

    pub fn open(&mut self, folder: &str, add: bool) -> Result<Opened, String> {
        if let Some(p) = &self.project {
            if !same_folder(&p.path, folder) {
                return Err(format!(
                    "this session holds {}: one project a session, start another for {folder}",
                    p.path
                ));
            }
            return Ok(p.opened());
        }
        if size_of::<usize>() != 4 {
            return Err("not a 32-bit helper: STEP 7's COM servers are 32-bit".into());
        }
        let (disp, added) = self.find_or_add(folder, add)?;
        let name = disp.text("Name");
        let path = disp.text("LogPath");
        self.log.say(&format!("project {name} ({path})"));
        let programs = disp
            .members("Programs")
            .into_iter()
            .map(|pr| {
                let log_path = pr.text("LogPath");
                let (station, cpu) = match log_path_parts(&log_path) {
                    Some((st, cpu, _)) => (st.to_string(), cpu.to_string()),
                    None => (String::new(), String::new()),
                };
                let program = Program {
                    name: pr.text("Name"),
                    parent: parent_name(&pr, &name),
                    station,
                    cpu,
                };
                (program, log_path, pr)
            })
            .collect();
        let p = OpenProject {
            name,
            path,
            programs,
            added,
        };
        let opened = p.opened();
        self.project = Some(p);
        Ok(opened)
    }

    pub fn list_project(&mut self, folder: &str) -> Result<Listed, String> {
        let (p, added) = self.find_or_add(folder, true)?;
        Ok(Listed {
            name: p.text("Name"),
            path: p.text("LogPath"),
            added,
        })
    }

    pub fn opened(&self) -> Result<&OpenProject, String> {
        self.project
            .as_ref()
            .ok_or_else(|| "no project open: the session's first command is open".to_string())
    }

    /// The program asked for: by `(station, cpu, name)` against `LogPath`
    /// when `want.cpu` is non-empty, else by name and parent.
    pub fn program(&self, want: &Program) -> Result<Disp, String> {
        let p = self.opened()?;
        if !want.cpu.is_empty() {
            let idx = select_by_location(
                p.programs
                    .iter()
                    .map(|(have, lp, _)| (have.name.as_str(), lp.as_str())),
                "the project",
                &want.name,
                &want.station,
                &want.cpu,
            )?;
            return Ok(p.programs[idx].2.clone());
        }
        let hits: Vec<&Disp> = p
            .programs
            .iter()
            .filter(|(have, _, _)| program_matches(want, &have.name, &have.parent))
            .map(|(_, _, d)| d)
            .collect();
        match hits.as_slice() {
            [one] => Ok((*one).clone()),
            [] => Err(format!(
                "the project has no S7 program {} under {}",
                want.name, want.parent
            )),
            more => Err(format!(
                "the project has {} S7 programs named {} under {}",
                more.len(),
                want.name,
                want.parent
            )),
        }
    }

    /// The project at `folder` as STEP 7 lists it (only read, never added here), for copies.
    /// Another project (an original a block is copied back from), put into the list when
    /// missing, as `ops::import_build` opens a fresh copy: only read, never removed.
    pub fn other_project(&mut self, folder: &str) -> Result<Disp, String> {
        if let Some(p) = self.listed(folder)?.into_iter().next() {
            return Ok(p);
        }
        Ok(self.find_or_add(folder, true)?.0)
    }

    /// Every project STEP 7 lists.
    pub fn all_projects(&mut self) -> Result<Vec<Disp>, String> {
        Ok(self.simatic()?.members("Projects"))
    }
}

impl OpenProject {
    fn opened(&self) -> Opened {
        Opened {
            name: self.name.clone(),
            path: self.path.clone(),
            programs: self.programs.iter().map(|(p, _, _)| p.clone()).collect(),
            added: self.added,
        }
    }
}

/// A file STEP 7 is asked to write: removed first, and its absence after a call that succeeded
/// is the failure (`no file written`).
pub fn written(file: &str, call: impl FnOnce() -> Result<Variant, ComError>) -> Result<(), String> {
    let _ = std::fs::remove_file(file);
    call().map_err(String::from)?;
    if Path::new(file).is_file() {
        Ok(())
    } else {
        Err("no file written".into())
    }
}

/// `GenerateSource(file, 0)`: STEP 7 writes the block's STL source.
pub fn generate(block: &Disp, file: &str) -> Result<(), String> {
    written(file, || {
        block.call("GenerateSource", vec![Variant::text(file), Variant::int(0)])
    })
}

/// `Export(file)` of a source or a symbol table: STEP 7 writes its text.
pub fn export(object: &Disp, file: &str) -> Result<(), String> {
    written(file, || object.call("Export", vec![Variant::text(file)]))
}
