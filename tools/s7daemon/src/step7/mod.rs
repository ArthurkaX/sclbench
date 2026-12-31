//! STEP 7 through its COM server `Simatic.Simatic`: the session helper `s7com32.exe` without a
//! manifest beside the exe (`helper = rust`, default; one process a run, `step7::session`), the
//! one-shot C helpers `s7read32.exe` and `s7write32.exe` without a manifest as the fallback
//! (`helper = c`: `s7read32.exe` only reads, `s7write32.exe` writes one block or source; sources
//! in `helper/`). STEP 7 called from such a process notes its changes where SIMATIC Manager
//! watches them, so the Manager shows a new source or block at once and keeps its selection
//! (com-probe-1210.md E6).
//!
//! For speed, `Com::snapshot` first reads the project's files directly via `s7p_read` (shared
//! read+write access, milliseconds), falling back to a single batch COM metadata call (`ONLY=META`)
//! if `s7p` cannot read the project.

use crate::config::HelperKind;
use crate::desktop::selection::ProgramRef;
use crate::desktop::title::ProjectRef;
use crate::s7p_read::ProjectSnap;
pub use crate::s7p_read::{BlockInfo, ProgramBlocks};
use crate::sources::SourceKind;
use crate::symbols::ImportFlag;
use sclbench_link::lock::Held;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub mod language;
pub mod meta;
pub mod online;
pub mod plcsim;
pub mod session;

pub use meta::{meta_block, meta_program, meta_source, parse_meta_index};

/// The helpers' file names, beside s7daemon.exe.
pub const READ_HELPER: &str = "s7read32.exe";
pub const WRITE_HELPER: &str = "s7write32.exe";

/// The longest command line `CreateProcess` takes, in UTF-16 units.
pub const MAX_COMMAND_LINE: usize = 32_767;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WantedKind {
    Block,
    Source,
    /// The program's symbol table (`name` empty).
    Symbols,
}

/// A block, source or symbol table wanted from STEP 7.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub program: ProgramRef,
    pub kind: WantedKind,
    pub name: String,
}

impl Wanted {
    pub fn block(program: ProgramRef, block: impl Into<String>) -> Self {
        Self {
            program,
            kind: WantedKind::Block,
            name: block.into(),
        }
    }

    pub fn source(program: ProgramRef, source: impl Into<String>) -> Self {
        Self {
            program,
            kind: WantedKind::Source,
            name: source.into(),
        }
    }

    pub fn symbols(program: ProgramRef) -> Self {
        Self {
            program,
            kind: WantedKind::Symbols,
            name: String::new(),
        }
    }
}

/// One block's generated STL source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenBlock {
    /// Index into [`Generated::programs`].
    pub program: usize,
    pub block: String,
    pub symbol: Option<String>,
    /// The file STEP 7 wrote, or why it wrote none.
    pub result: Result<PathBuf, String>,
}

/// One exported source from the program's Sources folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenSource {
    /// Index into [`Generated::programs`].
    pub program: usize,
    pub name: String,
    pub kind: SourceKind,
    /// The file STEP 7 wrote, or why it wrote none.
    pub result: Result<PathBuf, String>,
}

/// One program's symbol table, exported as SDF (`SymbolTable.Export`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenSymbols {
    /// Index into [`Generated::programs`].
    pub program: usize,
    /// The file STEP 7 wrote, or why it wrote none.
    pub result: Result<PathBuf, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Generated {
    /// Every S7 program of the project, in STEP 7's order.
    pub programs: Vec<ProgramRef>,
    /// The blocks asked for (every one when none was named) that STEP 7 has.
    pub blocks: Vec<GenBlock>,
    /// The sources asked for (every one when none was named) that STEP 7 has.
    pub sources: Vec<GenSource>,
    /// The symbol tables asked for (every program's when none was named).
    pub symbols: Vec<GenSymbols>,
}

/// Where blocks are copied from: STEP 7's Standard Library (the program holding the block), or
/// the program `program` of the project `project`, which is only read (never saved, never removed
/// from STEP 7's list).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockFrom<'a> {
    Library,
    Project {
        project: &'a Path,
        program: &'a str,
        station: &'a str,
        cpu: &'a str,
    },
}

/// The answer of a `Step7` operation that needs the persistent 32-bit helper.
pub fn needs_s7com32(what: &str) -> String {
    format!("{what} needs the 32-bit helper s7com32.exe")
}

/// What the sync needs from STEP 7; the tests put a fake in its place.
pub trait Step7 {
    /// Fast per-block and per-source snapshot (stamps, symbols, SCL flags). Returns `None` when
    /// no metadata fast path is available (e.g. minimal test fakes).
    fn snapshot(&mut self, _out: &Path) -> Result<Option<ProjectSnap>, String> {
        Ok(None)
    }
    /// The snapshot read again from the project's files only, no COM (`None` where there is no
    /// such read): after a GenerateSource of blocks, as STEP 7 adds a symbol while it generates an
    /// instance DB's source (`CTU` for the SFB it is the instance of, holdout D in the VM), and a
    /// table read before that would be the base without the row.
    fn reread(&mut self) -> Option<ProjectSnap> {
        None
    }
    /// Where the helper's progress lines go for a caller that writes a watched log (the import's
    /// `import.log`): every 50 items or 30 s while a long batch goes.
    fn set_progress(&mut self, _sink: Box<dyn FnMut(&s7com::protocol::Progress)>) {}
    /// An import begins: a helper session whose pipe closes from here on is fatal and is not
    /// respawned. Outside an import the session keeps its old respawn behaviour.
    fn begin_import(&mut self) {}
    /// Why the helper session died during this import, if its pipe closed.
    fn session_error(&self) -> Option<&str> {
        None
    }
    /// The sources of `only` (every block and source when `None`) into the folder `out`.
    fn generate(&mut self, only: Option<&[Wanted]>, out: &Path) -> Result<Generated, String>;
    /// One block from a source file (cp1252) into the project: add temporary source, compile, drop.
    fn write(
        &mut self,
        program: &ProgramRef,
        block: &str,
        source: &Path,
        out: &Path,
    ) -> Result<String, String>;
    /// `write` of a block STEP 7 gives no source of (a generated line's stub from the build's
    /// declarations): without the helper's precheck, a GenerateSource that fails for it.
    fn write_stub(
        &mut self,
        program: &ProgramRef,
        block: &str,
        source: &Path,
        out: &Path,
    ) -> Result<String, String> {
        self.write(program, block, source, out)
    }
    /// Removes every `s7sync_` temporary source from every program's Sources folder; returns
    /// their names. Leftovers of a crashed write go at the next run. `_held` is the proof that
    /// this process holds the write lock: cleanup never runs beside a live run.
    fn clean_temp_sources(&mut self, _out: &Path, _held: &Held) -> Result<Vec<String>, String> {
        Err(needs_s7com32("removing leftover temporary sources"))
    }
    /// Removes the source `name` from the program's Sources folder (none of that name: nothing
    /// to do): a new source a patch failed to compile, so STEP 7 holds what the sync folder does.
    fn remove_source(
        &mut self,
        _program: &ProgramRef,
        _name: &str,
        _out: &Path,
    ) -> Result<String, String> {
        Err("removing a source needs the write helper (s7write32.exe)".into())
    }
    /// Replaces and compiles one source in the program's Sources folder from `source` (cp1252).
    fn write_source(
        &mut self,
        program: &ProgramRef,
        name: &str,
        source: &Path,
        out: &Path,
    ) -> Result<String, String>;
    /// Imports the SDF file `file` (cp1252) into the program's symbol table with `flag`; the
    /// answer names STEP 7's import log line (`Error: 0, Warning(s): 0, Conflict(s): 0`).
    fn write_symbols(
        &mut self,
        _program: &ProgramRef,
        _file: &Path,
        _flag: ImportFlag,
        _out: &Path,
    ) -> Result<String, String> {
        Err("a symbol import needs the write helper (s7write32.exe)".into())
    }
    /// Copies `block` from the program of the same name in the project `from` (the Standard
    /// Library when `None`) into the program, over its block of that name, which is removed
    /// first (a copy over a block asks in a dialog nobody sees). `from` is only read: the
    /// original a block goes back from (`ops::import_build`'s put-back and `restore`).
    fn copy_block(
        &mut self,
        _program: &ProgramRef,
        _block: &str,
        _from: Option<&Path>,
        _out: &Path,
    ) -> Result<String, String> {
        Err("copying a block needs the write helper (s7write32.exe)".into())
    }
    /// Puts the project into the user's STEP 7 list when it lacks it (`Projects.Add`, never a
    /// Remove): import of a project the list lacks. Only the write helper does it.
    fn list_project(&mut self, _out: &Path) -> Result<String, String> {
        Err("adding a project to STEP 7's list needs the write helper".into())
    }

    /// Whether STEP 7 can open `project` to copy blocks from (the original a failed block or a
    /// generated block goes back to): `Projects.Add` of its `.s7p` when not listed, only read.
    /// Asked before any compile, so a put-back that cannot work is said at once.
    fn original_ready(&mut self, _project: &Path, _out: &Path) -> Result<(), String> {
        Ok(())
    }

    /// The CPU's blocks beside the offline project's, read-only (`s7com32.exe` only:
    /// `Program.OnlineBlocks`, properties, `CompareOnlineOfflineEx`).
    fn online_list(
        &mut self,
        _program: Option<&ProgramRef>,
        _no_compare: bool,
        _only: &[String],
    ) -> Result<s7com::protocol::OnlineList, String> {
        Err(needs_s7com32("listing the CPU's blocks"))
    }

    /// `Upload(1)` of `blocks` from the CPU into the scratch project `into` (`s7com32.exe`
    /// only). The CPU is read; only the copy is written.
    fn online_upload(
        &mut self,
        _program: Option<&ProgramRef>,
        _blocks: &[String],
        _into: &Path,
    ) -> Result<s7com::protocol::OnlineUpload, String> {
        Err(needs_s7com32("uploading blocks from the CPU"))
    }

    // The import of a build (`ops::import_build`): s7com32.exe's batch commands, not the
    // one-shot helpers'.
    /// The S7 programs of this project (`project` `None`) or of another one, read only (the
    /// original, a merged build's other project), with their blocks. Without a helper: read from
    /// the project's files (no SFC or SFB is lost: every block of the Blocks folder).
    fn programs(
        &mut self,
        project: Option<&Path>,
        _out: &Path,
    ) -> Result<Vec<ProgramBlocks>, String> {
        let dir = match project {
            Some(p) => p.to_path_buf(),
            None => self
                .project_dir()
                .ok_or_else(|| needs_s7com32("listing the blocks of a project without a path"))?,
        };
        crate::s7p_read::program_blocks(&dir)
    }
    /// System blocks (`SFB*`/`SFC*`) the program holds without a declaration subblock
    /// (upload stubs lacking offline ASCII type descriptions).
    fn undeclared_system_blocks(&mut self, program: &ProgramRef) -> Vec<String> {
        let Some(dir) = self.project_dir() else {
            return Vec::new();
        };
        let Ok(facts) = crate::s7p_read::block_facts(&dir, program) else {
            return Vec::new();
        };
        facts
            .into_iter()
            .filter(|(name, f)| !f.declared && (name.starts_with("SFB") || name.starts_with("SFC")))
            .map(|(name, _)| name)
            .collect()
    }

    /// This project's folder, when known.
    fn project_dir(&self) -> Option<PathBuf> {
        None
    }
    /// The code facts of blocks of the program from this project's files: what the import's
    /// restamp compares before and after it compiles kept blocks again.
    fn code_facts(
        &mut self,
        program: &ProgramRef,
        names: &[String],
    ) -> Result<std::collections::BTreeMap<String, crate::s7p_read::CodeFacts>, String> {
        let dir = (self.project_dir()).ok_or("the project's folder is not known")?;
        crate::s7p_read::code_facts(&dir, program, names)
    }
    /// The code facts of `names` in the project `project`, program `program` (the original
    /// side, read only): compared with the baseline before its block is put back.
    fn code_facts_from(
        &mut self,
        project: &Path,
        program: &str,
        names: &[String],
    ) -> Result<std::collections::BTreeMap<String, crate::s7p_read::CodeFacts>, String> {
        let program = ProgramRef {
            name: program.to_owned(),
            parent: String::new(),
        };
        crate::s7p_read::code_facts(project, &program, names)
    }
    /// Whether `block` in `program` here differs from the same block in `from_program` of
    /// the project `from`, read from the project files; `None` when either cannot be read.
    fn block_differs_from(
        &mut self,
        program: &ProgramRef,
        block: &str,
        from: &Path,
        from_program: &str,
    ) -> Option<bool> {
        let dir = self.project_dir()?;
        crate::s7p_read::block_differs(&dir, program, block, from, from_program)
    }
    /// Time stamp conflicts of `program` and its block dependency edges (`user -> used`).
    fn stamp_conflicts(
        &mut self,
        program: &ProgramRef,
    ) -> Result<
        (
            sclbench_stamps::Stamps,
            std::collections::BTreeMap<String, std::collections::BTreeSet<String>>,
        ),
        String,
    > {
        let dir = (self.project_dir()).ok_or("the project's folder is not known")?;
        crate::s7p_read::stamp_conflicts(&dir, program)
    }
    /// The time stamp conflicts of `program` in the project `project` (the original side,
    /// read only), read from its files.
    fn stamp_conflicts_from(
        &mut self,
        project: &Path,
        program: &str,
    ) -> Result<sclbench_stamps::Stamps, String> {
        let program = ProgramRef {
            name: program.to_owned(),
            parent: String::new(),
        };
        crate::s7p_read::stamp_conflicts(project, &program).map(|(stamps, _)| stamps)
    }
    /// Copies `blocks` from `from` into the program, each over its block of that name, which is
    /// removed first (a copy over a block asks in a dialog nobody sees): one call for the lot.
    /// Each block's answer in the order given (`BLOCK is not in FROM` for one `from` lacks).
    /// Without a helper of its own: `copy_block` one by one, from a program of the same name.
    fn copy_blocks(
        &mut self,
        program: &ProgramRef,
        from: BlockFrom,
        blocks: &[String],
        out: &Path,
    ) -> Result<Vec<Result<String, String>>, String> {
        let project = match from {
            BlockFrom::Library => None,
            BlockFrom::Project {
                project,
                program: p,
                ..
            } if p == program.name => Some(project),
            BlockFrom::Project { .. } => {
                return Err(needs_s7com32(
                    "copying blocks from a program of another name",
                ));
            }
        };
        Ok((blocks.iter())
            .map(|b| self.copy_block(program, b, project, out))
            .collect())
    }
    /// Sets the `(station, cpu)` location of an ambiguous target program so subsequent calls
    /// identify it by `LogPath` (and host-side `s7p_read` calls match its station and CPU).
    /// Leave unset for unique program names.
    fn set_program_location(&mut self, _program: &ProgramRef, _station: &str, _cpu: &str) {}
    /// Sets the `(station, cpu)` location of an ambiguous side project program (`original` or
    /// `other`) so host-side `s7p_read` calls match its station and CPU.
    fn set_side_location(&mut self, _project: &Path, _program: &str, _station: &str, _cpu: &str) {}
    /// Resolves a program by `(station, cpu, name)` against `LogPath` in the helper without
    /// writing, so ambiguous names or short `LogPath`s fail before any write call.
    fn resolve_program(
        &mut self,
        _project: Option<&Path>,
        _program: &str,
        _station: &str,
        _cpu: &str,
    ) -> Result<(), String> {
        Ok(())
    }
    /// Removes `blocks` from the program's Blocks folder (one it lacks: nothing to do).
    fn remove_blocks(
        &mut self,
        _program: &ProgramRef,
        _blocks: &[String],
        _out: &Path,
    ) -> Result<(), String> {
        Err(needs_s7com32("removing blocks"))
    }
    /// Adds the file `file` to the program's Sources folder as the source `name` (cp1252 as it
    /// is), over a source of that name, which is removed first; not compiled.
    fn add_source(
        &mut self,
        _program: &ProgramRef,
        _name: &str,
        _file: &Path,
        _out: &Path,
    ) -> Result<(), String> {
        Err(needs_s7com32("adding a source"))
    }
    /// Compiles the source `name` of the program's Sources folder; `fresh`: the editors and the
    /// SCL compiler started anew first (an `E_FAIL` retried, a compiler that wrote nothing, every
    /// 40th compile). `Err`: STEP 7's answer (`E_FAIL`…); the blocks it wrote are read after it,
    /// the compiler's messages in `out`'s `compile-output.txt` ([`read_compile_errors`]).
    fn compile_source(
        &mut self,
        _program: &ProgramRef,
        _name: &str,
        _fresh: bool,
        _out: &Path,
    ) -> Result<(), String> {
        Err(needs_s7com32("compiling a source"))
    }
}

/// One compiler diagnostic parsed from STEP 7 editor output (`s7sclapx` / `S7kafapx`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileError {
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub message: String,
    /// The block the compiler was at (`Block: FC270` line before the error), when the pane says it.
    pub block: Option<String>,
}

impl CompileError {
    pub fn format_short(&self) -> String {
        let at = self
            .block
            .as_ref()
            .map_or_else(String::new, |b| format!("{b} "));
        match (self.line, self.column) {
            (Some(l), Some(c)) => format!("{at}L{l}:C{c}: {}", self.message),
            (Some(l), None) => format!("{at}L{l}: {}", self.message),
            (None, _) => format!("{at}{}", self.message),
        }
    }

    /// The diagnostic with the source line it points at in brackets, when the file had one.
    pub fn format_with_source_line(&self, source_line: Option<&str>) -> String {
        let short = self.format_short();
        match source_line {
            Some(line) => format!("{short} [{}]", line.trim_end()),
            None => short,
        }
    }
}

pub const COMPILE_OUTPUT_FILE: &str = "compile-output.txt";

/// Why the helper could not read the compile's error pane, when it could not.
pub const COMPILE_OUTPUT_ERROR_FILE: &str = "compile-output-error.txt";

/// Removes the compile output an earlier write left in `out`, before the next write: a file that
/// stays (locked) would be read as this write's errors, so it is an error.
pub fn clear_compile_output(out: &Path) -> Result<(), String> {
    for name in [COMPILE_OUTPUT_FILE, COMPILE_OUTPUT_ERROR_FILE] {
        let file = out.join(name);
        if let Err(e) = std::fs::remove_file(&file)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err(format!(
                "{}: the compile output of an earlier write cannot be removed ({e})",
                file.display()
            ));
        }
    }
    Ok(())
}

/// Why the helper could not read the compile's error pane, when it left that reason.
pub fn read_compile_pane_error(out: &Path) -> Option<String> {
    let bytes = std::fs::read(out.join(COMPILE_OUTPUT_ERROR_FILE)).ok()?;
    let text = String::from_utf8_lossy(&bytes).trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// The lines of a source file, decoded as cp1252 like the build's sources.
pub fn source_lines(file: &Path) -> Vec<String> {
    let Ok(bytes) = std::fs::read(file) else {
        return Vec::new();
    };
    crate::blocks::decode_cp1252(&bytes)
        .lines()
        .map(str::to_string)
        .collect()
}

/// Line `line` (counted from 1) of source lines read by [`source_lines`].
pub fn source_line(lines: &[String], line: u32) -> Option<&str> {
    let line = usize::try_from(line.checked_sub(1)?).ok()?;
    lines.get(line).map(String::as_str)
}

/// Reads and parses the compiler errors of the source `source` (`s7sync_FC5` for a block) that
/// the write helper put into `<out>/compile-output.txt`.
pub fn read_compile_errors(out: &Path, source: &str) -> Vec<CompileError> {
    let Ok(bytes) = std::fs::read(out.join(COMPILE_OUTPUT_FILE)) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    parse_compile_errors(&own_compile(&text, source))
}

/// The lines of an error pane that belong to the compile of `source`. The pane belongs to the
/// editor's main window and keeps the last compile shown in it, which need not be this write's
/// (VM, dconf: `Compile: …\Sources Files\s7sync_FC1` and its error were read again for FC1998).
/// Each compile starts with a line naming the source (`Compile: <path>\<source>` in LAD/STL/FBD,
/// `Translate: …` in SCL); the lines under a line naming another source are dropped. Lines before
/// the first such line are kept.
pub fn own_compile(pane: &str, source: &str) -> String {
    let mut keep = true;
    let mut out = String::new();
    for line in pane.lines() {
        if let Some(path) = compile_head(line) {
            let named = path.rsplit(['\\', '/']).next().unwrap_or(path).trim();
            keep = named.eq_ignore_ascii_case(source);
        }
        if keep {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The path after a pane line that starts a compile (`Compile: plant\…\main`), if it is one.
fn compile_head(line: &str) -> Option<&str> {
    let line = line.trim();
    let (word, rest) = line.split_once(':')?;
    let word = word.trim().to_lowercase();
    ["compile", "translate", "übersetzen", "übersetze"]
        .contains(&word.as_str())
        .then_some(rest.trim())
}

/// Parses S7-SCL / STEP 7 error pane output tolerantly (handles `E: L 00012 C 00005: ...`,
/// German `F: Z 00012 S 00005: ...`, tab-separated listview rows, `Line N, Col M: ...`, and
/// general error lines).
pub fn parse_compile_errors(raw: &str) -> Vec<CompileError> {
    let mut errors = Vec::new();
    let mut fallback = Vec::new();
    let mut result_nonzero = false;
    let mut block: Option<String> = None;

    for raw_line in raw.lines() {
        let normalized = raw_line.replace('\t', " ");
        let line = normalized.trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("block:") || lower.starts_with("baustein:") {
            block = line
                .split_once(':')
                .map(|(_, b)| b.trim().to_string())
                .filter(|b| !b.is_empty());
            continue;
        }
        if lower.starts_with("translate:")
            || lower.starts_with("übersetzen:")
            || lower.starts_with("compile:")
            || lower.starts_with("übersetze:")
        {
            block = None;
            continue;
        }
        if lower.starts_with("result:")
            || lower.starts_with("ergebnis:")
            || lower.starts_with("compiler result:")
            || lower.starts_with("übersetzerergebnis:")
        {
            if has_nonzero_error_count(&lower) {
                result_nonzero = true;
            }
            continue;
        }
        if is_warning_line(&lower) {
            continue;
        }
        if let Some(mut err) = parse_error_line(line) {
            err.block = block.clone();
            if !errors.contains(&err) {
                errors.push(err);
            }
        } else {
            let err = CompileError {
                line: None,
                column: None,
                message: line.to_string(),
                block: block.clone(),
            };
            if !fallback.contains(&err) {
                fallback.push(err);
            }
        }
    }

    if !errors.is_empty() {
        errors
    } else if result_nonzero {
        fallback
    } else {
        Vec::new()
    }
}

fn is_warning_line(lower: &str) -> bool {
    lower.starts_with("w:")
        || lower.starts_with("w ")
        || lower.starts_with("warning:")
        || lower.starts_with("warnung:")
}

fn has_nonzero_error_count(lower: &str) -> bool {
    for word in lower.split(|c: char| !c.is_ascii_alphanumeric()) {
        if let Ok(n) = word.parse::<u32>()
            && n > 0
            && (lower.contains("error") || lower.contains("fehler"))
        {
            // Confirm `n` isn't the warning count: find token right after `n`
            let mut prev = "";
            for tok in lower
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|t| !t.is_empty())
            {
                if prev.parse::<u32>() == Ok(n)
                    && (tok.starts_with("error") || tok.starts_with("fehler"))
                {
                    return true;
                }
                prev = tok;
            }
        }
    }
    false
}

fn parse_error_line(line: &str) -> Option<CompileError> {
    let (explicit_err, body) = strip_error_prefix(line);
    if let Some(parsed) = parse_line_col_msg(body)
        && (explicit_err || !parsed.message.is_empty())
    {
        return Some(CompileError {
            line: Some(parsed.line),
            column: parsed.column,
            message: if parsed.message.is_empty() {
                line.to_string()
            } else {
                parsed.message.to_string()
            },
            block: None,
        });
    }
    if explicit_err && !body.is_empty() {
        return Some(CompileError {
            line: None,
            column: None,
            message: body.to_string(),
            block: None,
        });
    }
    None
}

fn strip_error_prefix(line: &str) -> (bool, &str) {
    let trimmed = line.trim_start();
    for p in [
        "E:", "F:", "E ", "F ", "Error:", "ERROR:", "Fehler:", "FEHLER:",
    ] {
        if let Some(rest) = trimmed.get(..p.len()).filter(|h| h.eq_ignore_ascii_case(p)) {
            let _ = rest;
            return (true, trimmed[p.len()..].trim_start());
        }
    }
    (false, trimmed)
}

struct LineColMsg<'a> {
    line: u32,
    column: Option<u32>,
    message: &'a str,
}

fn parse_line_col_msg(s: &str) -> Option<LineColMsg<'_>> {
    let s = s.trim_start();
    // Forms: "L 00012 C 00005: msg", "Z 12 S 5: msg", "L 12: msg", "Line 12, Col 5: msg", "Line 12: msg"
    for (l_kw, c_kws) in [
        ("line", ["column", "col", "c"].as_slice()),
        // LAD/STL/FBD (S7kafapx) for .awl sources: "E Ln 000004 Col 009: ..." (VM, vmtest3)
        ("ln", ["col", "cn", "c"].as_slice()),
        ("zeile", ["spalte", "s"].as_slice()),
        ("l", ["c", "col", "s"].as_slice()),
        ("z", ["s"].as_slice()),
    ] {
        if let Some(after_l) = strip_keyword(s, l_kw) {
            let (line_num, rest) = take_u32(after_l)?;
            let rest =
                rest.trim_start_matches(|c: char| c == ',' || c == ';' || c.is_ascii_whitespace());
            let mut col = None;
            let mut msg_rest = rest;
            for c_kw in c_kws {
                if let Some(after_c) = strip_keyword(rest, c_kw)
                    && let Some((c_num, after_col)) = take_u32(after_c)
                {
                    col = Some(c_num);
                    msg_rest = after_col;
                    break;
                }
            }
            let msg = msg_rest
                .trim_start_matches(|c: char| c == ':' || c == '-' || c.is_ascii_whitespace());
            return Some(LineColMsg {
                line: line_num,
                column: col,
                message: msg,
            });
        }
    }
    // Tab-converted ListView: "00012 00005 msg" or "(12, 5): msg"
    if let Some(inner) = s.strip_prefix('(')
        && let Some((l, r1)) = take_u32(inner)
        && let Some(r2) = r1.trim_start().strip_prefix(',')
        && let Some((c, r3)) = take_u32(r2)
        && let Some(r4) = r3.trim_start().strip_prefix(')')
    {
        let msg =
            r4.trim_start_matches(|ch: char| ch == ':' || ch == '-' || ch.is_ascii_whitespace());
        return Some(LineColMsg {
            line: l,
            column: Some(c),
            message: msg,
        });
    }
    None
}

fn strip_keyword<'a>(s: &'a str, kw: &str) -> Option<&'a str> {
    let head = s.get(..kw.len())?;
    if !head.eq_ignore_ascii_case(kw) {
        return None;
    }
    let after = &s[kw.len()..];
    if after.starts_with(|c: char| c.is_ascii_whitespace() || c == ':' || c.is_ascii_digit()) {
        Some(after.trim_start_matches(|c: char| c == ':' || c.is_ascii_whitespace()))
    } else {
        None
    }
}

fn take_u32(s: &str) -> Option<(u32, &str)> {
    let s = s.trim_start();
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    if end == 0 {
        return None;
    }
    let n = s[..end].parse().ok()?;
    Some((n, &s[end..]))
}

/// The read's answer for a project the user's STEP 7 list lacks.
pub const NOT_LISTED: &str = "STEP 7 does not list";

/// `program|parent|item;…` for `$Only` (`item` is `FC5` for a block, `S:name` for a source, `Y:`
/// for the symbol table).
pub fn only_list(only: &[Wanted]) -> String {
    let clean = |s: &str| s.replace(['|', ';', '\r', '\n'], "_");
    only.iter()
        .map(|w| {
            let item = match w.kind {
                WantedKind::Block => clean(&w.name),
                WantedKind::Source => format!("S:{}", clean(&w.name)),
                WantedKind::Symbols => "Y:".to_string(),
            };
            format!(
                "{}|{}|{item}",
                clean(&w.program.name),
                clean(&w.program.parent)
            )
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// The source s7daemon adds temporarily for a block (and removes again).
pub fn source_name(block: &str) -> String {
    format!("s7sync_{block}")
}

/// `index.tsv` of a read run (blocks and sources).
pub fn parse_index(text: &str) -> Result<Generated, String> {
    let mut g = Generated::default();
    for line in text
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.is_empty())
    {
        let f: Vec<&str> = line.split('\t').collect();
        match f.first().copied() {
            Some("P") if f.len() >= 4 => g.programs.push(ProgramRef {
                name: f[2].into(),
                parent: f[3].into(),
            }),
            Some("B") if f.len() >= 6 => {
                let program: usize = f[1].parse().map_err(|_| format!("index.tsv: {line:?}"))?;
                if program >= g.programs.len() {
                    return Err(format!("index.tsv: block of an unknown program: {line:?}"));
                }
                let symbol = (!f[3].is_empty()).then(|| f[3].to_string());
                let result = match f[4] {
                    "ok" => Ok(PathBuf::from(f[5..].join("\t"))),
                    _ => Err(f[5..].join("\t")),
                };
                g.blocks.push(GenBlock {
                    program,
                    block: f[2].into(),
                    symbol,
                    result,
                });
            }
            Some("Y") if f.len() >= 4 => {
                let program: usize = f[1].parse().map_err(|_| format!("index.tsv: {line:?}"))?;
                if program >= g.programs.len() {
                    return Err(format!(
                        "index.tsv: symbols of an unknown program: {line:?}"
                    ));
                }
                let result = match f[2] {
                    "ok" => Ok(PathBuf::from(f[3..].join("\t"))),
                    _ => Err(f[3..].join("\t")),
                };
                g.symbols.push(GenSymbols { program, result });
            }
            Some("S") if f.len() >= 6 => {
                let program: usize = f[1].parse().map_err(|_| format!("index.tsv: {line:?}"))?;
                if program >= g.programs.len() {
                    return Err(format!("index.tsv: source of an unknown program: {line:?}"));
                }
                let kind = SourceKind::from_extension(f[3]).unwrap_or(SourceKind::Awl);
                let result = match f[4] {
                    "ok" => Ok(PathBuf::from(f[5..].join("\t"))),
                    _ => Err(f[5..].join("\t")),
                };
                g.sources.push(GenSource {
                    program,
                    name: f[2].into(),
                    kind,
                    result,
                });
            }
            _ => return Err(format!("index.tsv: {line:?}")),
        }
    }
    Ok(g)
}

/// A run's result from its exit code and output: the script's last `OK`/`FAIL` line.
pub fn outcome(exit: Option<i32>, stdout: &str, stderr: &str) -> Result<String, String> {
    let last = stdout
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| l.starts_with("OK ") || l.starts_with("FAIL "));
    match (last, exit) {
        (Some(l), Some(0)) if l.starts_with("OK ") => Ok(l[3..].to_string()),
        (Some(l), _) if l.starts_with("FAIL ") => Err(l[5..].to_string()),
        _ => {
            let err = stderr.trim();
            Err(format!(
                "the STEP 7 helper ended with {} and no answer{}",
                exit.map_or("no exit code".to_string(), |c| format!("exit code {c}")),
                if err.is_empty() {
                    String::new()
                } else {
                    format!(": {}", first_chars(err, 300))
                }
            ))
        }
    }
}

fn first_chars(text: &str, n: usize) -> &str {
    text.char_indices().nth(n).map_or(text, |(i, _)| &text[..i])
}

/// How s7daemon reaches STEP 7.
#[derive(Clone, Default)]
pub struct ComSetup {
    /// The folder of the helpers (`s7com32.exe`, `s7read32.exe`, `s7write32.exe`).
    pub helpers: Option<PathBuf>,
    /// The helper kind: the session helper by default, the one-shot C helpers with `helper = c`
    /// or when `s7com32.exe` is missing.
    pub helper: HelperKind,
    /// SIMATIC Manager's side of a write; its answer goes to the write's note.
    pub manager: Option<ManagerHooks>,
}

/// Around each write: the active project window's selected list items remembered before; after
/// it, the selection put back when the Manager's own refresh cleared it.
#[derive(Clone, Copy)]
pub struct ManagerHooks {
    pub remember: fn() -> Vec<String>,
    pub after: fn(&ProjectRef, &[String]) -> String,
}

impl ComSetup {
    /// `s7com32.exe`, when `helper = rust` asks for it and it is there.
    pub fn session_helper(&self) -> Option<PathBuf> {
        (self.helper == HelperKind::Rust)
            .then(|| self.helper(s7com::protocol::HELPER_EXE))
            .flatten()
    }

    /// A helper's path, when it is there.
    pub fn helper(&self, name: &str) -> Option<PathBuf> {
        self.helpers
            .as_ref()
            .map(|d| d.join(name))
            .filter(|p| p.is_file())
    }

    /// What `--detect` and the logs say about the way to STEP 7.
    pub fn describe(&self) -> String {
        if let Some(exe) = self.session_helper() {
            return format!("COM session helper {}", exe.display());
        }
        match (self.helper(READ_HELPER), self.helper(WRITE_HELPER)) {
            (Some(r), Some(w)) => format!("COM helpers {} and {}", r.display(), w.display()),
            (r, w) => format!(
                "COM helpers missing: {}{}",
                if r.is_none() { READ_HELPER } else { "" },
                if w.is_none() {
                    format!(" {WRITE_HELPER}")
                } else {
                    String::new()
                }
            ),
        }
    }
}

/// The real STEP 7 with the one-shot C helpers: `s7p` direct read for fast change detection, the helper for COM.
pub struct Com {
    pub setup: ComSetup,
    pub project: ProjectRef,
}

/// How long a run may take: a modal dialog of the Manager or the editor blocks the COM server.
fn limit(items: Option<usize>) -> Duration {
    Duration::from_secs(match items {
        Some(n) => 300 + 5 * n as u64,
        None => 3600,
    })
}

/// The read helper's arguments: project folder, run folder, `ONLY` string (`""`, `"META"`, `"@file"`, or list).
pub fn read_args(project: &ProjectRef, out: &str, only_arg: &str) -> Vec<String> {
    vec![
        project.path.clone().unwrap_or_default(),
        out.to_string(),
        only_arg.to_string(),
    ]
}

/// The write helper's arguments for one block or source (`block == "SOURCE"` for a source).
/// The write helper's last argument for `Step7::write_stub`: no precheck of the block.
pub const NO_PRECHECK: &str = "nocheck";

pub fn write_args(
    project: &ProjectRef,
    out: &str,
    program: &ProgramRef,
    block: &str,
    source: &str,
    src_name: &str,
) -> Vec<String> {
    vec![
        project.path.clone().unwrap_or_default(),
        out.to_string(),
        program.name.clone(),
        program.parent.clone(),
        block.to_string(),
        source.to_string(),
        src_name.to_string(),
    ]
}

/// A command line's length, in UTF-16 units (quotes and spaces counted generously).
pub fn args_length(program: &Path, args: &[String]) -> usize {
    program.as_os_str().len()
        + 3
        + args
            .iter()
            .map(|a| a.encode_utf16().count() * 2 + 3)
            .sum::<usize>()
}

impl Com {
    fn run_read(
        &self,
        only_arg: &str,
        count_hint: Option<usize>,
        out: &Path,
    ) -> Result<String, String> {
        let Some(helper) = self.setup.helper(READ_HELPER) else {
            return Err(format!(
                "reading needs the C helper {READ_HELPER} beside s7daemon.exe"
            ));
        };
        let _ = std::fs::remove_dir_all(out);
        std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
        let only_file = out.parent().unwrap_or(out).join("only.txt");
        let _ = std::fs::remove_file(&only_file);
        let mut args = read_args(&self.project, &out.display().to_string(), only_arg);
        if args_length(&helper, &args) >= MAX_COMMAND_LINE {
            std::fs::write(&only_file, only_arg.as_bytes())
                .map_err(|e| format!("{}: {e}", only_file.display()))?;
            let at = format!("@{}", only_file.display());
            args = read_args(&self.project, &out.display().to_string(), &at);
        }
        // the helper's count of items, read while it runs (`progress`)
        let progress = out.join(crate::progress::HELPER_FILE);
        run_watched(
            &helper.display().to_string(),
            &args,
            limit(count_hint),
            &mut || {
                if let Ok(text) = std::fs::read_to_string(&progress) {
                    crate::progress::helper_file(&text);
                }
            },
        )?;
        let _ = std::fs::remove_file(&only_file);
        let index = out.join("index.tsv");
        std::fs::read_to_string(&index).map_err(|e| format!("{}: {e}", index.display()))
    }

    fn run_write(
        &self,
        program: &ProgramRef,
        block: &str,
        source: &Path,
        src_name: &str,
        out: &Path,
        precheck: bool,
    ) -> Result<String, String> {
        // a source removal after a compile must leave that compile's pane in `out`
        if block != "REMOVE" {
            clear_compile_output(out)?;
        }
        let (out_s, source_s) = (out.display().to_string(), source.display().to_string());
        let before = self
            .setup
            .manager
            .map(|m| (m.remember)())
            .unwrap_or_default();
        let Some(helper) = self.setup.helper(WRITE_HELPER) else {
            return Err(format!(
                "writing needs the C helper {WRITE_HELPER} beside s7daemon.exe"
            ));
        };
        let mut args = write_args(&self.project, &out_s, program, block, &source_s, src_name);
        if !precheck {
            args.push(NO_PRECHECK.into());
        }
        let written = run_hidden(&helper.display().to_string(), &args, limit(Some(1)))?;
        let note = self
            .setup
            .manager
            .map(|m| (m.after)(&self.project, &before))
            .unwrap_or_default();
        Ok(if note.is_empty() {
            written
        } else {
            format!("{written}; {note}")
        })
    }
}

impl Step7 for Com {
    fn project_dir(&self) -> Option<PathBuf> {
        self.project.path.as_ref().map(PathBuf::from)
    }

    fn snapshot(&mut self, out: &Path) -> Result<Option<ProjectSnap>, String> {
        if let Some(path) = &self.project.path
            && let Ok(snap) = crate::s7p_read::read_project(Path::new(path))
        {
            return Ok(Some(snap));
        }
        // Fallback: one batch COM metadata call (Modified, Size, Language, SymbolicName, ConcreteType)
        let text = self.run_read("META", Some(10), out)?;
        Ok(Some(parse_meta_index(&text)?))
    }

    fn reread(&mut self) -> Option<ProjectSnap> {
        let path = self.project.path.as_ref()?;
        crate::s7p_read::read_project(Path::new(path)).ok()
    }

    fn generate(&mut self, only: Option<&[Wanted]>, out: &Path) -> Result<Generated, String> {
        let only_arg = only.map(only_list).unwrap_or_default();
        let text = self.run_read(&only_arg, only.map(<[Wanted]>::len), out)?;
        parse_index(&text)
    }

    fn write(
        &mut self,
        program: &ProgramRef,
        block: &str,
        source: &Path,
        out: &Path,
    ) -> Result<String, String> {
        self.run_write(program, block, source, &source_name(block), out, true)
    }

    fn write_stub(
        &mut self,
        program: &ProgramRef,
        block: &str,
        source: &Path,
        out: &Path,
    ) -> Result<String, String> {
        self.run_write(program, block, source, &source_name(block), out, false)
    }

    fn write_source(
        &mut self,
        program: &ProgramRef,
        name: &str,
        source: &Path,
        out: &Path,
    ) -> Result<String, String> {
        self.run_write(program, "SOURCE", source, name, out, true)
    }

    fn remove_source(
        &mut self,
        program: &ProgramRef,
        name: &str,
        out: &Path,
    ) -> Result<String, String> {
        if self.setup.helper(WRITE_HELPER).is_none() {
            return Err("removing a source needs the write helper (s7write32.exe)".into());
        }
        self.run_write(program, "REMOVE", Path::new(""), name, out, true)
    }

    fn write_symbols(
        &mut self,
        program: &ProgramRef,
        file: &Path,
        flag: ImportFlag,
        out: &Path,
    ) -> Result<String, String> {
        if self.setup.helper(WRITE_HELPER).is_none() {
            return Err("a symbol import needs the write helper (s7write32.exe)".into());
        }
        self.run_write(
            program,
            "SYMBOLS",
            file,
            &flag.code().to_string(),
            out,
            true,
        )
    }

    fn copy_block(
        &mut self,
        program: &ProgramRef,
        block: &str,
        from: Option<&Path>,
        out: &Path,
    ) -> Result<String, String> {
        // the helper's `COPY`: FILE the project copied from, empty for the Standard Library
        self.run_write(
            program,
            "COPY",
            from.unwrap_or(Path::new("")),
            block,
            out,
            true,
        )
    }

    fn list_project(&mut self, out: &Path) -> Result<String, String> {
        let Some(helper) = self.setup.helper(WRITE_HELPER) else {
            return Err(
                "adding a project to STEP 7's list needs the write helper (s7write32.exe)".into(),
            );
        };
        let none = ProgramRef {
            name: String::new(),
            parent: String::new(),
        };
        let args = write_args(&self.project, &out.display().to_string(), &none, "", "", "");
        run_hidden(&helper.display().to_string(), &args, limit(Some(1)))
    }
}

/// A program run hidden (no console window flashes), its answer read; stopped after `limit`.
pub fn run_hidden(program: &str, args: &[String], limit: Duration) -> Result<String, String> {
    run_watched(program, args, limit, &mut || {})
}

/// `run_hidden` with `watch` called every 200 ms while the program runs.
pub fn run_watched(
    program: &str,
    args: &[String],
    limit: Duration,
    watch: &mut dyn FnMut(),
) -> Result<String, String> {
    use std::process::Stdio;
    use std::time::Instant;
    let dir = std::env::temp_dir();
    let tag = format!("s7daemon-{}-{}", std::process::id(), crate::util::unique());
    let (out_path, err_path) = (
        dir.join(format!("{tag}.out")),
        dir.join(format!("{tag}.err")),
    );
    // output to files, not pipes: a child that fills a pipe nobody reads would hang
    let out = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
    let err = std::fs::File::create(&err_path).map_err(|e| e.to_string())?;
    let mut cmd = std::process::Command::new(program);
    cmd.args(args).stdin(Stdio::null()).stdout(out).stderr(err);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| format!("{program}: {e}"))?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if started.elapsed() > limit => {
                // the whole tree, as sclbench's taskkill does
                let mut kill = std::process::Command::new("taskkill");
                kill.args(["/PID", &child.id().to_string(), "/T", "/F"]);
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt as _;
                    kill.creation_flags(0x0800_0000);
                }
                let _ = kill.status();
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => {
                watch();
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    let stdout = std::fs::read(&out_path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let stderr = std::fs::read(&err_path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let _ = std::fs::remove_file(&out_path);
    let _ = std::fs::remove_file(&err_path);
    match status {
        None => Err(format!(
            "stopped after {} min: a dialog of SIMATIC Manager may be waiting",
            limit.as_secs() / 60
        )),
        Some(s) => outcome(s.code(), &stdout, &stderr),
    }
}

#[cfg(test)]
mod tests;
pub mod tia;
