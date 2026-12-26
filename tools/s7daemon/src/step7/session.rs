//! [`Step7`] over `s7com32.exe` (the default; `helper = rust`): one helper process for the object's life, the
//! project opened once, each call a command of `s7com::protocol`. What the one-shot helpers did
//! per call (find the project, its program, start COM) is done once; the answers are the same
//! texts. The batch commands of an import (`compile_sources`, `copy_blocks`, ...) are reached
//! through [`RustCom::session`]; the trait stays as it is.

use crate::desktop::selection::ProgramRef;
use crate::desktop::title::ProjectRef;
use crate::progress;
use crate::s7p_read::ProjectSnap;
use crate::sources::SourceKind;
use crate::step7::{
    BlockFrom, BlockInfo, COMPILE_OUTPUT_ERROR_FILE, COMPILE_OUTPUT_FILE, ComSetup, GenBlock,
    GenSource, GenSymbols, Generated, ProgramBlocks, Step7, Wanted, WantedKind,
    clear_compile_output, meta_block, meta_program, meta_source,
};
use crate::symbols::ImportFlag;
use s7com::client::{ComSession, Error, failures};
use s7com::protocol::{self, Done, Item, ItemKind, NewSource, Program, SymbolMode};
use sclbench_link::lock::Held;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The way to STEP 7 the setup names, for the project: `s7com32.exe`'s session when it is asked
/// for and there, else the one-shot C helpers.
pub fn connect(setup: ComSetup, project: ProjectRef) -> Box<dyn Step7> {
    match setup.session_helper() {
        Some(exe) => Box::new(RustCom::new(setup, project, exe)),
        None => Box::new(crate::step7::Com { setup, project }),
    }
}

type ProgressSink = Box<dyn FnMut(&protocol::Progress)>;

pub struct RustCom {
    setup: ComSetup,
    project: ProjectRef,
    exe: PathBuf,
    session: Option<ComSession>,
    /// The project is open in the session.
    opened: bool,
    /// Where the helper's progress lines go when a caller wants them (import.log).
    progress: Rc<RefCell<Option<ProgressSink>>>,
    /// An import asked for a closed helper pipe to be fatal, not respawned.
    in_import: bool,
    /// The fatal error of a helper session whose pipe closed during the import.
    session_error: Option<String>,
    /// `(station, cpu)` of an ambiguous target program (empty/unset for unique names).
    program_location: Option<(ProgramRef, String, String)>,
    /// `(station, cpu)` of ambiguous side project programs (`original`, `other`).
    side_locations: BTreeMap<(PathBuf, String), (String, String)>,
}

pub fn program(p: &ProgramRef) -> Program {
    Program {
        name: p.name.clone(),
        parent: p.parent.clone(),
        station: String::new(),
        cpu: String::new(),
    }
}

fn program_ref(p: &Program) -> ProgramRef {
    ProgramRef {
        name: p.name.clone(),
        parent: p.parent.clone(),
    }
}

fn result(done: Done) -> Result<PathBuf, String> {
    match done {
        Done::Ok(file) => Ok(PathBuf::from(file)),
        Done::Error(e) => Err(e),
    }
}

/// The helper's answer to `generate` as the trait gives it.
pub fn generated(g: protocol::Generated) -> Generated {
    Generated {
        programs: g.programs.iter().map(program_ref).collect(),
        blocks: g
            .blocks
            .into_iter()
            .map(|b| GenBlock {
                program: b.program,
                block: b.name,
                symbol: (!b.symbol.is_empty()).then_some(b.symbol),
                result: result(b.done),
            })
            .collect(),
        sources: g
            .sources
            .into_iter()
            .map(|s| GenSource {
                program: s.program,
                name: s.name,
                kind: SourceKind::from_extension(&s.ext).unwrap_or(SourceKind::Awl),
                result: result(s.done),
            })
            .collect(),
        symbols: g
            .symbols
            .into_iter()
            .map(|y| GenSymbols {
                program: y.program,
                result: result(y.done),
            })
            .collect(),
    }
}

/// The helper's `meta` as the snapshot the one-shot helper's `META` index gave.
pub fn snapshot(m: protocol::Meta) -> ProjectSnap {
    let mut programs: Vec<_> = m
        .programs
        .iter()
        .map(|p| meta_program(program_ref(p)))
        .collect();
    for b in &m.blocks {
        if let Some(p) = programs.get_mut(b.program) {
            meta_block(
                p,
                &b.name,
                &b.symbol,
                &b.language,
                &b.size.to_string(),
                &b.modified,
            );
        }
    }
    for s in &m.sources {
        if let Some(p) = programs.get_mut(s.program) {
            let ctype = i32::try_from(s.concrete_type).unwrap_or(-1);
            meta_source(p, &s.name, &s.ext, ctype, &s.size.to_string(), &s.modified);
        }
    }
    ProjectSnap {
        programs,
        via: "com-meta",
    }
}

/// A batch answer of one item as a one-shot helper's answer.
fn single(outcomes: Vec<protocol::Outcome>, what: &str) -> Result<String, String> {
    match outcomes.into_iter().next() {
        Some(o) => o.done.result().map(str::to_string).map_err(str::to_string),
        None => Err(format!(
            "{} gave no answer for {what}",
            protocol::HELPER_EXE
        )),
    }
}

/// A batch answer by the names asked for, in their order: one the helper did not answer for is
/// an error of its own.
fn by_name(done: Vec<protocol::Outcome>, names: &[String]) -> Vec<Result<String, String>> {
    let mut done: Vec<Option<protocol::Outcome>> = done.into_iter().map(Some).collect();
    let mut take = |n: &String| {
        let o = (done.iter_mut()).find(|o| o.as_ref().is_some_and(|o| &o.name == n))?;
        o.take()
    };
    (names.iter())
        .map(|n| match take(n) {
            Some(o) => o.done.result().map(str::to_string).map_err(str::to_string),
            None => Err(format!("{} gave no answer for {n}", protocol::HELPER_EXE)),
        })
        .collect()
}

fn path_text(p: &Path) -> String {
    p.display().to_string()
}

/// What a program STEP 7 did not list the blocks of is to an import.
#[derive(Debug, PartialEq, Eq)]
enum Unread {
    /// STEP 7 shows it without a Blocks folder, whatever the files hold (`! !  Information  ! !`
    /// of a real project): it is no program to import into.
    NoBlocks,
    /// One of several of its name that no station and CPU tells apart: its blocks as the files
    /// have them. It still counts as one of the name, and taking it as the target is refused
    /// before any write (`resolve_program`).
    AsInTheFiles,
    Fails,
}

/// A project's other programs must not stop an import into a good one.
fn unread_program(why: &str, ambiguous: bool) -> Unread {
    match (why.ends_with("has no Blocks folder"), ambiguous) {
        (true, _) => Unread::NoBlocks,
        (false, true) => Unread::AsInTheFiles,
        (false, false) => Unread::Fails,
    }
}

impl RustCom {
    pub fn new(setup: ComSetup, project: ProjectRef, exe: PathBuf) -> RustCom {
        RustCom {
            setup,
            project,
            exe,
            session: None,
            opened: false,
            progress: Rc::new(RefCell::new(None)),
            in_import: false,
            session_error: None,
            program_location: None,
            side_locations: BTreeMap::new(),
        }
    }

    fn resolve(&self, p: &ProgramRef) -> Program {
        let (station, cpu) = match &self.program_location {
            Some((target, st, cpu)) if target == p => (st.clone(), cpu.clone()),
            _ => (String::new(), String::new()),
        };
        Program {
            name: p.name.clone(),
            parent: p.parent.clone(),
            station,
            cpu,
        }
    }

    fn read_program_ref(&self, p: &ProgramRef) -> ProgramRef {
        match &self.program_location {
            Some((target, st, cpu)) if target == p && !cpu.is_empty() => ProgramRef {
                name: p.name.clone(),
                parent: match st.is_empty() {
                    true => cpu.clone(),
                    false => format!("{st}\\{cpu}"),
                },
            },
            _ => p.clone(),
        }
    }

    fn side_program_ref(&self, project: &Path, program: &str) -> ProgramRef {
        let key = (project.to_path_buf(), program.to_owned());
        let parent = match self.side_locations.get(&key) {
            Some((st, cpu)) if !cpu.is_empty() => match st.is_empty() {
                true => cpu.clone(),
                false => format!("{st}\\{cpu}"),
            },
            _ => String::new(),
        };
        ProgramRef {
            name: program.to_owned(),
            parent,
        }
    }

    /// Records a closed helper pipe as fatal during an import: a timeout (`NoAnswer`) is not a
    /// crash and keeps the old respawn behaviour.
    fn note_session_error(&mut self, err: &Error) {
        if self.in_import && self.session_error.is_none() && matches!(err, Error::Ended { .. }) {
            self.session_error = Some(err.to_string());
        }
    }

    fn checked<T>(&mut self, result: Result<T, Error>) -> Result<T, String> {
        match result {
            Ok(value) => Ok(value),
            Err(err) => {
                self.note_session_error(&err);
                Err(err.to_string())
            }
        }
    }

    fn folder(&self) -> Result<String, String> {
        self.project
            .path
            .clone()
            .ok_or_else(|| format!("the title of {} names no project folder", self.project.name))
    }

    /// The session with the project open: the helper started (again, after a failure ended it)
    /// and the project opened as it is listed; one STEP 7 does not list is not added here, as
    /// the one-shot read helper did not (`ops::import` asks `list_project` and tries again).
    pub fn session(&mut self) -> Result<&mut ComSession, String> {
        if let Some(why) = &self.session_error {
            return Err(why.clone());
        }
        if self.session.as_ref().is_some_and(|s| s.closed().is_some()) {
            self.session = None;
            self.opened = false;
        }
        if self.session.is_none() {
            let mut s = ComSession::spawn(&self.exe).map_err(|e| e.to_string())?;
            let sink = Rc::clone(&self.progress);
            s.on_progress(move |p| {
                progress::count(p.done, p.total);
                if let Some(f) = sink.borrow_mut().as_mut() {
                    f(p);
                }
            });
            let hello = s.hello();
            if let Err(err) = hello {
                self.note_session_error(&err);
                return Err(err.to_string());
            }
            self.session = Some(s);
        }
        if !self.opened {
            let folder = self.folder()?;
            let opened = self
                .session
                .as_mut()
                .expect("session just started")
                .open(&folder, false);
            if let Err(err) = opened {
                self.note_session_error(&err);
                return Err(err.to_string());
            }
            self.opened = true;
        }
        self.session
            .as_mut()
            .ok_or_else(|| "no helper session".to_string())
    }

    /// A write with what goes around it, as `Com::run_write`: the compile output of an earlier
    /// write cleared, the Manager's selection remembered before and put back after.
    fn write_with(
        &mut self,
        out: &Path,
        f: impl FnOnce(&mut ComSession, &str) -> Result<String, Error>,
    ) -> Result<String, String> {
        self.write_with_clear(out, true, f)
    }

    /// [`write_with`](Self::write_with) with `clear`: a source removal after a compile must keep
    /// the compile's pane in `out` (`compile-output.txt`).
    fn write_with_clear(
        &mut self,
        out: &Path,
        clear: bool,
        f: impl FnOnce(&mut ComSession, &str) -> Result<String, Error>,
    ) -> Result<String, String> {
        if clear {
            clear_compile_output(out)?;
        }
        let before = self
            .setup
            .manager
            .map(|m| (m.remember)())
            .unwrap_or_default();
        let out_s = path_text(out);
        let result = {
            let session = self.session()?;
            f(session, &out_s)
        };
        let written = self.checked(result);
        // the helper is a process without a manifest: its change notes reach the Manager (E6)
        let note = self
            .setup
            .manager
            .map(|m| (m.after)(&self.project, &before))
            .unwrap_or_default();
        let written = written?;
        Ok(if note.is_empty() {
            written
        } else {
            format!("{written}; {note}")
        })
    }
}

impl Step7 for RustCom {
    fn set_progress(&mut self, sink: Box<dyn FnMut(&protocol::Progress)>) {
        *self.progress.borrow_mut() = Some(sink);
    }

    fn begin_import(&mut self) {
        self.in_import = true;
    }

    fn session_error(&self) -> Option<&str> {
        self.session_error.as_deref()
    }

    fn snapshot(&mut self, _out: &Path) -> Result<Option<ProjectSnap>, String> {
        if let Some(path) = &self.project.path
            && let Ok(snap) = crate::s7p_read::read_project(Path::new(path))
        {
            return Ok(Some(snap));
        }
        let meta = self.session()?.meta();
        let m = self.checked(meta)?;
        Ok(Some(snapshot(m)))
    }

    fn reread(&mut self) -> Option<ProjectSnap> {
        let path = self.project.path.as_ref()?;
        crate::s7p_read::read_project(Path::new(path)).ok()
    }

    fn set_program_location(&mut self, program: &ProgramRef, station: &str, cpu: &str) {
        if cpu.is_empty() {
            self.program_location = None;
        } else {
            self.program_location = Some((program.clone(), station.to_owned(), cpu.to_owned()));
        }
    }

    fn set_side_location(&mut self, project: &Path, program: &str, station: &str, cpu: &str) {
        let key = (project.to_path_buf(), program.to_owned());
        if cpu.is_empty() {
            self.side_locations.remove(&key);
        } else {
            self.side_locations
                .insert(key, (station.to_owned(), cpu.to_owned()));
        }
    }

    fn resolve_program(
        &mut self,
        project: Option<&Path>,
        program: &str,
        station: &str,
        cpu: &str,
    ) -> Result<(), String> {
        let proj = project.map(path_text);
        let res = self
            .session()?
            .resolve_program(proj.as_deref(), program, station, cpu);
        self.checked(res).map(|_| ())
    }

    fn generate(&mut self, only: Option<&[Wanted]>, out: &Path) -> Result<Generated, String> {
        let _ = std::fs::remove_dir_all(out);
        std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
        let items = only.map(|w| {
            w.iter()
                .map(|w| Item {
                    program: self.resolve(&w.program),
                    kind: match w.kind {
                        WantedKind::Block => ItemKind::Block,
                        WantedKind::Source => ItemKind::Source,
                        WantedKind::Symbols => ItemKind::Symbols,
                    },
                    name: w.name.clone(),
                })
                .collect()
        });
        let reply = self.session()?.generate(items, &path_text(out));
        let g = self.checked(reply)?;
        Ok(generated(g))
    }

    fn write(
        &mut self,
        program: &ProgramRef,
        block: &str,
        source: &Path,
        out: &Path,
    ) -> Result<String, String> {
        let p = self.resolve(program);
        self.write_with(out, |s, o| {
            s.write_block(&p, block, &path_text(source), o, true)
        })
    }

    fn write_stub(
        &mut self,
        program: &ProgramRef,
        block: &str,
        source: &Path,
        out: &Path,
    ) -> Result<String, String> {
        let p = self.resolve(program);
        self.write_with(out, |s, o| {
            s.write_block(&p, block, &path_text(source), o, false)
        })
    }

    fn clean_temp_sources(&mut self, _out: &Path, _held: &Held) -> Result<Vec<String>, String> {
        let done = self.session()?.clean_temp_sources();
        let done = self.checked(done)?;
        Ok(done
            .into_iter()
            .filter(|o| o.done.result().is_ok())
            .map(|o| o.name)
            .collect())
    }

    fn remove_source(
        &mut self,
        program: &ProgramRef,
        name: &str,
        out: &Path,
    ) -> Result<String, String> {
        let p = self.resolve(program);
        let names = [name.to_string()];
        self.write_with_clear(out, false, |s, _| {
            let done = s.remove_sources(&p, &names)?;
            single(done, name).map_err(Error::Refused)
        })
    }

    fn write_source(
        &mut self,
        program: &ProgramRef,
        name: &str,
        source: &Path,
        out: &Path,
    ) -> Result<String, String> {
        let p = self.resolve(program);
        self.write_with(out, |s, o| s.write_source(&p, name, &path_text(source), o))
    }

    fn write_symbols(
        &mut self,
        program: &ProgramRef,
        file: &Path,
        flag: ImportFlag,
        out: &Path,
    ) -> Result<String, String> {
        let p = self.resolve(program);
        let mode = match flag {
            ImportFlag::AddressLeading => SymbolMode::AddressLeading,
            ImportFlag::NameLeading => SymbolMode::NameLeading,
        };
        self.write_with(out, |s, o| {
            let r = s.import_symbols(&p, &path_text(file), mode, o)?;
            Ok(format!(
                "symbols imported (mode {}, returned {}): {}",
                r.mode.code(),
                r.returned,
                r.summary
            ))
        })
    }

    fn copy_block(
        &mut self,
        program: &ProgramRef,
        block: &str,
        from: Option<&Path>,
        out: &Path,
    ) -> Result<String, String> {
        let p = self.resolve(program);
        let blocks = [block.to_string()];
        let from = from.map(path_text);
        self.write_with(out, |s, _| {
            let done = s.copy_blocks(&p, &blocks, from.as_deref(), None)?;
            single(done, block).map_err(Error::Refused)
        })
    }

    fn project_dir(&self) -> Option<PathBuf> {
        self.project.path.as_ref().map(PathBuf::from)
    }

    fn code_facts(
        &mut self,
        program: &ProgramRef,
        names: &[String],
    ) -> Result<BTreeMap<String, crate::s7p_read::CodeFacts>, String> {
        let dir = (self.project_dir()).ok_or("the project's folder is not known")?;
        let program = self.read_program_ref(program);
        crate::s7p_read::code_facts(&dir, &program, names)
    }

    fn code_facts_from(
        &mut self,
        project: &Path,
        program: &str,
        names: &[String],
    ) -> Result<BTreeMap<String, crate::s7p_read::CodeFacts>, String> {
        let program = self.side_program_ref(project, program);
        crate::s7p_read::code_facts(project, &program, names)
    }

    fn block_differs_from(
        &mut self,
        program: &ProgramRef,
        block: &str,
        from: &Path,
        from_program: &str,
    ) -> Option<bool> {
        let dir = self.project_dir()?;
        let program = self.read_program_ref(program);
        let there = self.side_program_ref(from, from_program);
        crate::s7p_read::block_differs_ref(&dir, &program, block, from, &there)
    }

    fn stamp_conflicts(
        &mut self,
        program: &ProgramRef,
    ) -> Result<
        (
            sclbench_stamps::Stamps,
            BTreeMap<String, std::collections::BTreeSet<String>>,
        ),
        String,
    > {
        let dir = (self.project_dir()).ok_or("the project's folder is not known")?;
        let program = self.read_program_ref(program);
        crate::s7p_read::stamp_conflicts(&dir, &program)
    }

    fn stamp_conflicts_from(
        &mut self,
        project: &Path,
        program: &str,
    ) -> Result<sclbench_stamps::Stamps, String> {
        let program = self.side_program_ref(project, program);
        crate::s7p_read::stamp_conflicts(project, &program).map(|(stamps, _)| stamps)
    }

    /// Another project's programs from its files; this project's with each program's blocks as
    /// STEP 7 lists them now (`ops::import_build` reads them from STEP 7: a block a compile just wrote
    /// may not be in the files yet), SCL as the files say.
    fn programs(
        &mut self,
        project: Option<&Path>,
        _out: &Path,
    ) -> Result<Vec<ProgramBlocks>, String> {
        if let Some(dir) = project {
            return crate::s7p_read::program_blocks(dir);
        }
        let dir = PathBuf::from(self.folder()?);
        let mut programs = crate::s7p_read::program_blocks(&dir)?;
        let mut name_counts: BTreeMap<String, usize> = BTreeMap::new();
        for pb in programs.iter().filter(|pb| pb.blocks.is_some()) {
            *name_counts.entry(pb.program.name.clone()).or_insert(0) += 1;
        }
        for pb in programs.iter_mut().filter(|pb| pb.blocks.is_some()) {
            let known: BTreeMap<String, BlockInfo> = (pb.blocks.iter().flatten())
                .map(|b| (b.name.clone(), b.clone()))
                .collect();
            let ambiguous = name_counts.get(&pb.program.name).copied().unwrap_or(0) >= 2;
            let p = Program {
                name: pb.program.name.clone(),
                parent: pb.program.parent.clone(),
                station: if ambiguous {
                    pb.station.clone()
                } else {
                    String::new()
                },
                cpu: if ambiguous {
                    pb.cpu.clone()
                } else {
                    String::new()
                },
            };
            let names = self.session()?.list_blocks(&p);
            let names = match names {
                Err(Error::Refused(why)) => match unread_program(&why, ambiguous) {
                    Unread::NoBlocks => {
                        pb.blocks = None;
                        continue;
                    }
                    Unread::AsInTheFiles => continue,
                    Unread::Fails => return Err(why),
                },
                other => self.checked(other)?,
            };
            let blocks = names.into_iter().map(|name| match known.get(&name) {
                Some(info) => BlockInfo {
                    name,
                    ..info.clone()
                },
                None => BlockInfo {
                    name,
                    is_scl: false,
                    language: None,
                    family: String::new(),
                    author: String::new(),
                    version: String::new(),
                },
            });
            pb.blocks = Some(blocks.collect());
        }
        Ok(programs)
    }

    fn copy_blocks(
        &mut self,
        program: &ProgramRef,
        from: BlockFrom,
        blocks: &[String],
        _out: &Path,
    ) -> Result<Vec<Result<String, String>>, String> {
        let p = self.resolve(program);
        let (from, from_program, from_station, from_cpu) = match from {
            BlockFrom::Library => (None, None, None, None),
            BlockFrom::Project {
                project,
                program,
                station,
                cpu,
            } => (
                Some(path_text(project)),
                Some(program),
                (!station.is_empty()).then_some(station),
                (!cpu.is_empty()).then_some(cpu),
            ),
        };
        let done = self.session()?.copy_blocks_from(
            &p,
            blocks,
            from.as_deref(),
            from_program,
            from_station,
            from_cpu,
        );
        let done = self.checked(done)?;
        Ok(by_name(done, blocks))
    }

    fn remove_blocks(
        &mut self,
        program: &ProgramRef,
        blocks: &[String],
        _out: &Path,
    ) -> Result<(), String> {
        let p = self.resolve(program);
        let done = self.session()?.remove_blocks(&p, blocks);
        let done = self.checked(done)?;
        match failures(&done).join("; ") {
            failed if failed.is_empty() => Ok(()),
            failed => Err(failed),
        }
    }

    fn add_source(
        &mut self,
        program: &ProgramRef,
        name: &str,
        file: &Path,
        _out: &Path,
    ) -> Result<(), String> {
        let p = self.resolve(program);
        let new = [NewSource {
            name: name.into(),
            file: path_text(file),
        }];
        let done = self.session()?.add_sources(&p, &new);
        let done = self.checked(done)?;
        single(done, name).map(|_| ())
    }

    /// `fresh`: the editors of the session stopped first, as `Stop-Editors $true` did; the
    /// helper closes the window and the editor a compile opened after each compile. The error
    /// pane of the source's window goes to `out` for [`crate::step7::read_compile_errors`].
    fn compile_source(
        &mut self,
        program: &ProgramRef,
        name: &str,
        fresh: bool,
        out: &Path,
    ) -> Result<(), String> {
        let p = self.resolve(program);
        clear_compile_output(out)?;
        std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
        if fresh {
            let stopped = self.session()?.stop_editors(true);
            self.checked(stopped)?;
        }
        let names = [name.to_string()];
        let compiled = self.session()?.compile_sources(&p, &names, &path_text(out));
        let c = self.checked(compiled)?;
        let Some(one) = c.sources.into_iter().next() else {
            return Err(format!(
                "{} gave no answer for {name}",
                protocol::HELPER_EXE
            ));
        };
        if let Some(pane) = &one.pane {
            let file = out.join(COMPILE_OUTPUT_FILE);
            std::fs::write(&file, pane).map_err(|e| format!("{}: {e}", file.display()))?;
        } else if let Some(why) = &one.pane_error {
            let file = out.join(COMPILE_OUTPUT_ERROR_FILE);
            std::fs::write(&file, why).map_err(|e| format!("{}: {e}", file.display()))?;
        }
        one.done.result().map(|_| ()).map_err(str::to_string)
    }

    fn original_ready(&mut self, project: &Path, _out: &Path) -> Result<(), String> {
        let listed = self.session()?.list_project(&path_text(project));
        self.checked(listed).map(|_| ())
    }

    fn list_project(&mut self, _out: &Path) -> Result<String, String> {
        let folder = self.folder()?;
        if self.session.is_none() {
            if let Some(why) = &self.session_error {
                return Err(why.clone());
            }
            let mut s = ComSession::spawn(&self.exe).map_err(|e| e.to_string())?;
            let hello = s.hello();
            if let Err(err) = hello {
                self.note_session_error(&err);
                return Err(err.to_string());
            }
            self.session = Some(s);
        }
        let listed = self
            .session
            .as_mut()
            .ok_or("no helper session")?
            .list_project(&folder);
        let l = self.checked(listed)?;
        Ok(if l.added {
            format!(
                "registered {} in STEP 7's project list (it was missing)",
                l.path
            )
        } else {
            format!("{folder} is in STEP 7's project list")
        })
    }

    fn online_list(
        &mut self,
        program: Option<&ProgramRef>,
        no_compare: bool,
        only: &[String],
    ) -> Result<s7com::protocol::OnlineList, String> {
        let p = program.map(|p| self.resolve(p));
        let listed = self.session()?.online_list(p.as_ref(), no_compare, only);
        self.checked(listed)
    }

    fn online_upload(
        &mut self,
        program: Option<&ProgramRef>,
        blocks: &[String],
        into: &Path,
    ) -> Result<s7com::protocol::OnlineUpload, String> {
        let p = program.map(|p| self.resolve(p));
        let into = path_text(into);
        let uploaded = self.session()?.online_upload(p.as_ref(), blocks, &into);
        self.checked(uploaded)
    }
}

/// Opens a block or source in STEP 7's editor in a dedicated one-shot `s7com32` process, so a
/// modal dialog inside `Edit()` never blocks the daemon's read/write COM session.
/// Picks the unique program in `meta` holding `name` (`kind`).
fn pick_program(
    meta: s7com::protocol::Meta,
    name: &str,
    kind: s7com::protocol::EditKind,
) -> Result<Program, String> {
    let mut found: Vec<Program> = meta
        .programs
        .into_iter()
        .enumerate()
        .filter(|(i, _)| match kind {
            s7com::protocol::EditKind::Block => meta
                .blocks
                .iter()
                .any(|b| b.program == *i && b.name.eq_ignore_ascii_case(name)),
            s7com::protocol::EditKind::Source => meta
                .sources
                .iter()
                .any(|s| s.program == *i && s.name.eq_ignore_ascii_case(name)),
        })
        .map(|(_, p)| p)
        .collect();
    match found.len() {
        0 => Err(format!("{name} not found")),
        1 => found.pop().ok_or_else(|| format!("{name} not found")),
        _ => {
            let names: Vec<&str> = found.iter().map(|p| p.name.as_str()).collect();
            Err(format!(
                "{name} is in several programs: {}",
                names.join(", ")
            ))
        }
    }
}

pub fn open_editor(
    exe: &Path,
    project: &Path,
    program: Option<&str>,
    name: &str,
    kind: s7com::protocol::EditKind,
) -> Result<(), String> {
    let mut com = ComSession::spawn(exe).map_err(|e| e.to_string())?;
    let opened = com
        .open(&path_text(project), false)
        .map_err(|e| e.to_string())?;
    let prog = match program {
        Some(want) => opened
            .programs
            .into_iter()
            .find(|p| p.name.eq_ignore_ascii_case(want))
            .ok_or_else(|| format!("program {want} not found"))?,
        None => {
            let meta = com.meta().map_err(|e| e.to_string())?;
            match pick_program(meta, name, kind) {
                Ok(p) => p,
                Err(e) => {
                    com.quit();
                    return Err(e);
                }
            }
        }
    };
    let res = com.edit(prog, name, kind).map_err(|e| e.to_string());
    com.quit();
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use s7com::protocol::{
        BlockMeta, GenBlock as GB, GenSource as GS, GenSymbols as GY, SourceMeta,
    };

    fn p1() -> Program {
        Program {
            name: "S7 Program(1)".into(),
            parent: "CPU 315-2 DP".into(),
            station: String::new(),
            cpu: String::new(),
        }
    }

    #[test]
    fn generated_reads_as_the_index_did() {
        let g = generated(protocol::Generated {
            programs: vec![p1()],
            blocks: vec![
                GB {
                    program: 0,
                    name: "FC1".into(),
                    symbol: "Motor".into(),
                    done: Done::Ok(r"D:\o\0-FC1.awl".into()),
                },
                GB {
                    program: 0,
                    name: "FB2".into(),
                    symbol: String::new(),
                    done: Done::Error("GenerateSource failed: 0x80004005 (E_FAIL)".into()),
                },
            ],
            sources: vec![GS {
                program: 0,
                name: "Main".into(),
                ext: "scl".into(),
                done: Done::Ok(r"D:\o\0-src-1.scl".into()),
            }],
            symbols: vec![GY {
                program: 0,
                done: Done::Error("no file written".into()),
            }],
        });
        assert_eq!(g.programs[0].parent, "CPU 315-2 DP");
        assert_eq!(g.blocks[0].symbol.as_deref(), Some("Motor"));
        assert_eq!(g.blocks[1].symbol, None);
        assert!(g.blocks[1].result.as_ref().unwrap_err().contains("E_FAIL"));
        assert_eq!(g.sources[0].kind, SourceKind::Scl);
        assert_eq!(g.symbols[0].result, Err("no file written".into()));
    }

    #[test]
    fn meta_reads_as_the_meta_index_did() {
        let m = protocol::Meta {
            programs: vec![p1()],
            blocks: vec![BlockMeta {
                program: 0,
                name: "FC1".into(),
                symbol: "Motor".into(),
                language: "SCL".into(),
                size: 120,
                modified: "40e0000000000000".into(),
            }],
            sources: vec![SourceMeta {
                program: 0,
                name: "Main".into(),
                ext: "scl".into(),
                concrete_type: 1_122_310,
                size: 33,
                modified: "40e0000000000000".into(),
            }],
        };
        let index = "P\t0\tS7 Program(1)\tCPU 315-2 DP\nBM\t0\tFC1\tMotor\tSCL\t120\t40e0000000000000\nSM\t0\tMain\tscl\t1122310\t33\t40e0000000000000\n";
        let from_index = crate::step7::parse_meta_index(index).unwrap();
        let snap = snapshot(m);
        assert_eq!(snap.via, from_index.via);
        let (a, b) = (&snap.programs[0], &from_index.programs[0]);
        assert_eq!(a.program, b.program);
        assert_eq!(a.blocks, b.blocks);
        assert_eq!(
            a.sources.keys().collect::<Vec<_>>(),
            b.sources.keys().collect::<Vec<_>>()
        );
        assert_eq!(a.symbol_to_block, b.symbol_to_block);
        assert!(a.blocks["FC1"].is_scl);
    }

    #[test]
    fn a_program_step7_does_not_list_does_not_stop_the_others() {
        for (why, ambiguous, expected) in [
            ("Information has no Blocks folder", false, Unread::NoBlocks),
            ("P has no Blocks folder", true, Unread::NoBlocks),
            (
                "the project has no S7 program P on CPU C",
                true,
                Unread::AsInTheFiles,
            ),
            ("no S7 program P", false, Unread::Fails),
        ] {
            assert_eq!(unread_program(why, ambiguous), expected, "{why}");
        }
    }

    #[test]
    fn batch_answers_of_one() {
        let ok = vec![protocol::Outcome {
            name: "FC1".into(),
            done: Done::Ok("FC1 copied from the Standard Library".into()),
        }];
        assert_eq!(
            single(ok, "FC1").unwrap(),
            "FC1 copied from the Standard Library"
        );
        let bad = vec![protocol::Outcome {
            name: "FC1".into(),
            done: Done::Error("FC1 is not in the Standard Library".into()),
        }];
        assert_eq!(
            single(bad, "FC1").unwrap_err(),
            "FC1 is not in the Standard Library"
        );
        assert!(
            single(Vec::new(), "FC1")
                .unwrap_err()
                .contains("no answer for FC1")
        );
    }

    /// `ops::import` adds a project STEP 7 does not list when the error says so, and a block's
    /// compile errors are read under its temporary source's name: the helper's words and names.
    #[test]
    fn names_agree_with_the_helper() {
        use crate::step7::{NOT_LISTED, source_name};
        assert_eq!(source_name("FC12"), s7com::rules::temp_source("FC12"));
        let helper = include_str!("../../../s7com/src/helper/project.rs");
        assert!(helper.contains(&format!("\"{NOT_LISTED} {{folder}} for {{user}}")));
    }

    #[test]
    fn the_session_helper_when_asked_and_there() {
        let dir = std::env::temp_dir().join(format!("s7daemon-helpers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut setup = ComSetup {
            helpers: Some(dir.clone()),
            ..Default::default()
        };
        let table = [
            // (helper =, s7com32.exe there, the session helper taken)
            (crate::config::HelperKind::C, false, false),
            (crate::config::HelperKind::C, true, false),
            (crate::config::HelperKind::Rust, false, false),
            (crate::config::HelperKind::Rust, true, true),
        ];
        for (kind, there, taken) in table {
            let exe = dir.join(s7com::protocol::HELPER_EXE);
            if there {
                std::fs::write(&exe, b"").unwrap();
            } else {
                let _ = std::fs::remove_file(&exe);
            }
            setup.helper = kind;
            assert_eq!(setup.session_helper().is_some(), taken, "{kind:?} {there}");
            assert_eq!(
                setup.describe().starts_with("COM session helper"),
                taken,
                "{kind:?} {there}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    fn write_script(path: &Path, body: &str) {
        use std::io::Write as _;
        use std::os::unix::fs::PermissionsExt as _;
        // Write via a child process so the parent never holds a write fd to `path` across another
        // test thread's `fork()` (which would otherwise fail `execve` with ETXTBSY).
        let mut child = std::process::Command::new("sh")
            .args(["-c", "cat > \"$1\"", "sh"])
            .arg(path)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(body.as_bytes())
            .unwrap();
        assert!(child.wait().unwrap().success());
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_dead_helper_is_an_error_not_a_hang() {
        let dir = std::env::temp_dir().join(format!("s7com-dead-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let exe = dir.join("s7com32.exe");
        write_script(&exe, "#!/bin/sh\necho 'COM is gone' >&2\nexit 5\n");
        let project = ProjectRef {
            name: "plant".into(),
            path: Some(r"D:\S7\plant".into()),
            online: false,
        };
        let mut com = RustCom::new(ComSetup::default(), project, exe);
        let out = dir.join("out");
        let e = com.generate(None, &out).unwrap_err();
        assert!(e.contains("ended during hello"), "{e}");
        assert!(e.contains("exit code 5"), "{e}");
        assert!(e.contains("COM is gone"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The import's operations over the session's batch commands: what each sends, the answers
    /// taken back by name, the error pane put where `read_compile_errors` reads it.
    #[cfg(unix)]
    #[test]
    fn the_imports_operations_over_the_session() {
        let dir = std::env::temp_dir().join(format!("s7com-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("s7com32.exe");
        let log = dir.join("ops.log");
        let script = format!(
            r#"#!/bin/sh
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/^{{"id":\([0-9]*\).*/\1/p')
  op=$(printf '%s' "$line" | sed -n 's/.*"op":"\([a-z_]*\)".*/\1/p')
  echo "$op" >> '{log}'
  case "$op" in
    hello) printf '{{"id":%s,"ok":{{"protocol":2,"version":"t","pointer_bits":32,"os":"6.2"}}}}\n' "$id";;
    open) printf '{{"id":%s,"ok":{{"name":"plant","path":"p","programs":[],"added":false}}}}\n' "$id";;
    copy_blocks) printf '{{"id":%s,"ok":[{{"name":"FC2","error":"FC2 is not in up"}},{{"name":"FC1","ok":"FC1 copied"}}]}}\n' "$id";;
    remove_blocks) printf '{{"id":%s,"ok":[{{"name":"FC1","ok":"FC1 removed"}},{{"name":"FC2","error":"FC2 not removed: open in an editor?"}}]}}\n' "$id";;
    remove_sources) printf '{{"id":%s,"ok":[{{"name":"fc1","ok":"fc1 removed"}}]}}\n' "$id";;
    add_sources) printf '{{"id":%s,"ok":[{{"name":"fc1","ok":"fc1 added"}}]}}\n' "$id";;
    stop_editors) printf '{{"id":%s,"ok":["s7sclapx.exe (pid 7) stopped"]}}\n' "$id";;
    compile_sources) case "$line" in
      *'"fc2"'*) printf '{{"id":%s,"ok":{{"sources":[{{"name":"fc2","error":"fc2 compile error: E_FAIL","pane_error":"no SCL window of fc2"}}],"blocks":[]}}}}\n' "$id";;
      *) printf '{{"id":%s,"ok":{{"sources":[{{"name":"fc1","error":"fc1 compile error: E_FAIL","pane":"E: L 3 C 1: Unknown keyword."}}],"blocks":[]}}}}\n' "$id";;
    esac;;
    quit) printf '{{"id":%s,"ok":"bye"}}\n' "$id"; exit 0;;
    *) printf '{{"id":%s,"err":"no %s"}}\n' "$id" "$op";;
  esac
done
"#,
            log = log.display()
        );
        write_script(&exe, &script);
        let project = ProjectRef {
            name: "plant".into(),
            path: Some(dir.display().to_string()),
            online: false,
        };
        let mut com = RustCom::new(ComSetup::default(), project, exe);
        let p = ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU".into(),
        };
        let out = dir.join("out");
        let names = ["FC1".to_string(), "FC2".to_string()];
        let from = BlockFrom::Project {
            project: Path::new("up"),
            program: "S7 Program",
            station: "",
            cpu: "",
        };
        let copied = com.copy_blocks(&p, from, &names, &out).unwrap();
        assert_eq!(
            copied,
            [Ok("FC1 copied".into()), Err("FC2 is not in up".into())]
        );
        assert_eq!(
            com.remove_blocks(&p, &names, &out).unwrap_err(),
            "FC2: FC2 not removed: open in an editor?"
        );
        com.add_source(&p, "fc1", &dir.join("fc1.scl"), &out)
            .unwrap();
        let e = com.compile_source(&p, "fc1", true, &out).unwrap_err();
        assert_eq!(e, "fc1 compile error: E_FAIL");
        let pane = std::fs::read_to_string(out.join(COMPILE_OUTPUT_FILE)).unwrap();
        assert!(pane.contains("Unknown keyword"), "{pane}");
        com.remove_source(&p, "fc1", &out).unwrap();
        let pane = std::fs::read_to_string(out.join(COMPILE_OUTPUT_FILE)).unwrap();
        assert!(
            pane.contains("Unknown keyword"),
            "removal kept the pane: {pane}"
        );
        let e = com.compile_source(&p, "fc2", false, &out).unwrap_err();
        assert_eq!(e, "fc2 compile error: E_FAIL");
        assert!(!out.join(COMPILE_OUTPUT_FILE).exists());
        let why = std::fs::read_to_string(out.join(COMPILE_OUTPUT_ERROR_FILE)).unwrap();
        assert_eq!(why, "no SCL window of fc2");
        assert_eq!(com.project_dir(), Some(dir.clone()));
        drop(com);
        let ops = std::fs::read_to_string(&log).unwrap();
        let ops: Vec<&str> = ops.lines().collect();
        assert_eq!(
            ops,
            [
                "hello",
                "open",
                "copy_blocks",
                "remove_blocks",
                "add_sources",
                "stop_editors",
                "compile_sources",
                "remove_sources",
                "compile_sources",
                "quit"
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn open_editor_over_fake_child() {
        let dir = std::env::temp_dir().join(format!("s7daemon-open-editor-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let log = dir.join("ops.log");
        let exe = dir.join("s7com32.exe");
        let script = format!(
            "#!/bin/sh\n\
while IFS= read -r line; do\n\
  id=$(printf '%s' \"$line\" | sed -n 's/.*\"id\":\\([0-9]*\\).*/\\1/p')\n\
  op=$(printf '%s' \"$line\" | sed -n 's/.*\"op\":\"\\([^\"]*\\)\".*/\\1/p')\n\
  printf '%s\\n' \"$op\" >> {}\n\
  case \"$op\" in\n\
    hello) printf '{{\"id\":%s,\"ok\":{{\"protocol\":1,\"version\":\"t\",\"pointer_bits\":32,\"os\":\"6.2\"}}}}\\n' \"$id\";;\n\
    open) printf '{{\"id\":%s,\"ok\":{{\"name\":\"p\",\"path\":\"P\",\"programs\":[{{\"name\":\"S7\",\"parent\":\"\"}}],\"added\":false}}}}\\n' \"$id\";;\n\
    meta) printf '{{\"id\":%s,\"ok\":{{\"programs\":[{{\"name\":\"S7\",\"parent\":\"\"}}],\"blocks\":[{{\"program\":0,\"name\":\"FC12\",\"symbol\":\"\",\"language\":\"STL\",\"size\":1,\"modified\":\"\"}}],\"sources\":[]}}}}\\n' \"$id\";;\n\
    edit) printf '{{\"id\":%s,\"ok\":null}}\\n' \"$id\";;\n\
    quit) printf '{{\"id\":%s,\"ok\":null}}\\n' \"$id\"; exit 0;;\n\
  esac\n\
done\n",
            log.display()
        );
        write_script(&exe, &script);
        open_editor(&exe, &dir, None, "FC12", s7com::protocol::EditKind::Block).unwrap();
        let ops: Vec<String> = std::fs::read_to_string(&log)
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        assert_eq!(ops, ["open", "meta", "edit", "quit"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pick_program_resolves_unique_program() {
        use s7com::protocol::{EditKind, Meta};
        let meta = || Meta {
            programs: vec![
                Program {
                    name: "P1".into(),
                    parent: String::new(),
                    station: String::new(),
                    cpu: String::new(),
                },
                Program {
                    name: "P2".into(),
                    parent: String::new(),
                    station: String::new(),
                    cpu: String::new(),
                },
            ],
            blocks: vec![
                BlockMeta {
                    program: 1,
                    name: "FC10".into(),
                    symbol: String::new(),
                    language: "STL".into(),
                    size: 1,
                    modified: String::new(),
                },
                BlockMeta {
                    program: 0,
                    name: "FC20".into(),
                    symbol: String::new(),
                    language: "STL".into(),
                    size: 1,
                    modified: String::new(),
                },
                BlockMeta {
                    program: 1,
                    name: "FC20".into(),
                    symbol: String::new(),
                    language: "STL".into(),
                    size: 1,
                    modified: String::new(),
                },
            ],
            sources: vec![SourceMeta {
                program: 1,
                name: "MainSrc".into(),
                ext: "scl".into(),
                concrete_type: 0,
                size: 1,
                modified: String::new(),
            }],
        };
        for (name, kind, expected) in [
            ("FC10", EditKind::Block, Ok("P2")),
            (
                "FC20",
                EditKind::Block,
                Err("FC20 is in several programs: P1, P2"),
            ),
            ("FC99", EditKind::Block, Err("FC99 not found")),
            ("MainSrc", EditKind::Source, Ok("P2")),
        ] {
            let got = pick_program(meta(), name, kind).map(|p| p.name);
            assert_eq!(
                got.as_deref().map_err(String::as_str),
                expected,
                "{name} ({kind:?})"
            );
        }
    }
    #[test]
    fn a_timeout_is_not_a_fatal_session_error_during_an_import() {
        let project = ProjectRef {
            name: "plant".into(),
            path: Some(r"D:\S7\plant".into()),
            online: false,
        };
        let mut com = RustCom::new(ComSetup::default(), project, PathBuf::from("s7com32.exe"));
        com.begin_import();
        com.note_session_error(&Error::NoAnswer {
            op: "compile_sources",
            waited: std::time::Duration::from_secs(5),
        });
        assert_eq!(com.session_error(), None);
        com.note_session_error(&Error::Ended {
            op: "compile_sources",
            why: "exit code 1".into(),
        });
        assert!(com.session_error().is_some());
    }

    #[cfg(unix)]
    fn dying_helper_script(log: &Path, mark: &Path) -> String {
        let script = r#"#!/bin/sh
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/^{"id":\([0-9]*\).*/\1/p')
  op=$(printf '%s' "$line" | sed -n 's/.*"op":"\([a-z_]*\)".*/\1/p')
  echo "$op" >> 'LOG_PATH'
  case "$op" in
    hello) printf '{"id":%s,"ok":{"protocol":2,"version":"t","pointer_bits":32,"os":"6.2"}}\n' "$id";;
    open) printf '{"id":%s,"ok":{"name":"plant","path":"p","programs":[],"added":false}}\n' "$id";;
    compile_sources)
      if [ -f 'MARK_PATH' ]; then rm -f 'MARK_PATH'; exit 9; fi
      printf '{"id":%s,"ok":{"sources":[{"name":"fc1","ok":"fc1 compiled"}],"blocks":[]}}\n' "$id";;
    quit) printf '{"id":%s,"ok":"bye"}\n' "$id"; exit 0;;
    *) printf '{"id":%s,"err":"no %s"}\n' "$id" "$op";;
  esac
done
"#;
        script
            .replace("LOG_PATH", &log.display().to_string())
            .replace("MARK_PATH", &mark.display().to_string())
    }

    #[cfg(unix)]
    #[test]
    fn a_closed_helper_pipe_during_an_import_is_fatal_and_not_respawned() {
        let dir = std::env::temp_dir().join(format!("s7com-import-die-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("s7com32.exe");
        let log = dir.join("ops.log");
        let mark = dir.join("die");
        std::fs::write(&mark, b"1").unwrap();
        write_script(&exe, &dying_helper_script(&log, &mark));
        let project = ProjectRef {
            name: "plant".into(),
            path: Some(dir.display().to_string()),
            online: false,
        };
        let mut com = RustCom::new(ComSetup::default(), project, exe);
        let p = ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU".into(),
        };
        let out = dir.join("out");
        com.begin_import();
        let e = com.compile_source(&p, "fc1", false, &out).unwrap_err();
        assert!(e.contains("ended during compile_sources"), "{e}");
        let fatal = com.session_error().map(str::to_string);
        assert_eq!(fatal.as_deref(), Some(e.as_str()));
        let e2 = com.compile_source(&p, "fc1", false, &out).unwrap_err();
        assert_eq!(e2, e);
        let ops: Vec<String> = std::fs::read_to_string(&log)
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        assert_eq!(ops, ["hello", "open", "compile_sources"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn outside_an_import_a_closed_helper_pipe_starts_a_new_session() {
        let dir = std::env::temp_dir().join(format!("s7com-respawn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("s7com32.exe");
        let log = dir.join("ops.log");
        let mark = dir.join("die");
        std::fs::write(&mark, b"1").unwrap();
        write_script(&exe, &dying_helper_script(&log, &mark));
        let project = ProjectRef {
            name: "plant".into(),
            path: Some(dir.display().to_string()),
            online: false,
        };
        let mut com = RustCom::new(ComSetup::default(), project, exe);
        let p = ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU".into(),
        };
        let out = dir.join("out");
        let e = com.compile_source(&p, "fc1", false, &out).unwrap_err();
        assert!(e.contains("ended during compile_sources"), "{e}");
        assert_eq!(com.session_error(), None);
        com.compile_source(&p, "fc1", false, &out).unwrap();
        let ops: Vec<String> = std::fs::read_to_string(&log)
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        assert_eq!(
            ops,
            [
                "hello",
                "open",
                "compile_sources",
                "hello",
                "open",
                "compile_sources"
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
