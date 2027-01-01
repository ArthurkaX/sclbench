//! The sync folder `<project>-s7sync`, a git repository as cds-text-sync's: the view (one STL
//! source per block, `view/<program>/Blocks/fc5_Motor.awl`, each source file,
//! `view/<program>/Sources/<name>.<scl|awl>`, and the symbol table,
//! `view/<program>/Symbols/Symbols.sdf`), `s7sync.ini`, and the base `refs/s7sync/base`: the
//! view + `stamps.tsv` as disk and STEP 7 last agreed on them. The daemon's scratch files go under
//! `.git/s7sync/`, outside the working tree. It lies beside the project folder (`D:\S7\plant` →
//! `D:\S7\plant-s7sync`), as cds-text-sync puts `<project>-cts` beside a project.

use crate::blocks::{self, block_of_stem};
use crate::desktop::selection::ProgramRef;
use crate::desktop::title::{ProjectRef, join, last_component, parent};
use crate::git::Git;
use crate::sources::{SourceKind, source_file_name};
use sclbench_link::lock::{Held, Refused, WriteLock, Writer};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub const VIEW: &str = "view";
pub const BLOCKS_DIR: &str = "Blocks";
pub const SOURCES_DIR: &str = "Sources";
pub const SYMBOLS_DIR: &str = "Symbols";
/// The symbol table's file, as sclbench's folder view names it (`<plc>/Symbols/Symbols.sdf`).
pub const SYMBOLS_FILE: &str = "Symbols.sdf";
pub const BASE_REF: &str = "refs/s7sync/base";
pub const SETTINGS: &str = "s7sync.ini";
pub const STAMPS_FILE: &str = "stamps.tsv";

const GITIGNORE: &str =
    "# s7daemon: its scratch files are under .git/s7sync/\nThumbs.db\ndesktop.ini\n*.bak\n*.tmp\n";
const GITATTRIBUTES: &str = "# the STL and SCL sources: LF in git, CRLF on disk as STEP 7 has them\n*.awl text eol=crlf\n*.scl text eol=crlf\n*.sdf text eol=crlf\n";
/// The line an older sync folder's `.gitattributes` lacks: the symbol table keeps its bytes
/// (cp1252, no `working-tree-encoding`), only its line ends are git's.
const GITATTRIBUTES_SDF: &str = "*.sdf text eol=crlf\n";

/// A block (`S7_Program/FC5`), source (`S7_Program/Sources/batch001`) or symbol table
/// (`S7_Program/Symbols`) in the view.
pub type Key = String;

pub fn key(plc: &str, block: &str) -> Key {
    format!("{plc}/{block}")
}

pub fn source_key(plc: &str, name: &str) -> Key {
    format!("{plc}/{SOURCES_DIR}/{name}")
}

pub fn split_key(key: &str) -> (&str, &str) {
    key.split_once('/').unwrap_or(("", key))
}

pub fn source_name_of_key(key: &str) -> Option<&str> {
    split_key(key).1.strip_prefix("Sources/")
}

pub fn is_source_key(key: &str) -> bool {
    source_name_of_key(key).is_some()
}

pub fn symbols_key(plc: &str) -> Key {
    format!("{plc}/{SYMBOLS_DIR}")
}

pub fn is_symbols_key(key: &str) -> bool {
    split_key(key).1 == SYMBOLS_DIR
}

/// A block's key: neither a source nor a symbol table.
pub fn is_block_key(key: &str) -> bool {
    !is_source_key(key) && !is_symbols_key(key)
}

pub fn symbols_view_path(plc: &str) -> String {
    format!("{VIEW}/{plc}/{SYMBOLS_DIR}/{SYMBOLS_FILE}")
}

/// A view file's text from its bytes: the symbol table is cp1252 as STEP 7 exports it (UTF-8 only
/// with a BOM: bytes of a Russian comment are valid UTF-8 more often than not), the rest UTF-8
/// when it is, else cp1252.
pub fn decode_view(path: &str, bytes: &[u8]) -> String {
    let text = if is_symbols_path(path) {
        match bytes.strip_prefix(b"\xEF\xBB\xBF") {
            Some(utf8) => String::from_utf8_lossy(utf8).into_owned(),
            None => blocks::decode_cp1252(bytes),
        }
    } else {
        blocks::decode(bytes)
    };
    blocks::normalize(&text)
}

/// A view file's bytes on disk: CRLF; the symbol table in cp1252, the rest UTF-8.
pub fn view_bytes(file: &File) -> Result<Vec<u8>, String> {
    let text = blocks::to_crlf(&file.text);
    if is_symbols_path(&file.path) {
        blocks::encode_cp1252(&text).map_err(|c| {
            format!(
                "{}: the character {c:?} has no place in cp1252, STEP 7's code page",
                file.path
            )
        })
    } else {
        Ok(text.into_bytes())
    }
}

fn is_symbols_path(path: &str) -> bool {
    path.rsplit('/')
        .next()
        .is_some_and(|f| f.eq_ignore_ascii_case(SYMBOLS_FILE))
}

/// A view file: its path from the sync folder's root, with `/`, and its normalized text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub path: String,
    pub text: String,
}

pub fn view_path(plc: &str, stem: &str) -> String {
    format!("{VIEW}/{plc}/{BLOCKS_DIR}/{stem}.awl")
}

pub fn source_view_path(plc: &str, name: &str, kind: SourceKind) -> String {
    let safe = source_file_name(name).unwrap_or_else(|| "source".into());
    format!("{VIEW}/{plc}/{SOURCES_DIR}/{safe}.{}", kind.extension())
}

/// The block or source a view path holds.
pub fn key_of_path(path: &str) -> Option<Key> {
    let rest = path.strip_prefix(VIEW)?.strip_prefix('/')?;
    let mut parts = rest.split('/');
    let (plc, dir, file) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    if dir.eq_ignore_ascii_case(BLOCKS_DIR) {
        let stem = file
            .strip_suffix(".awl")
            .or_else(|| file.strip_suffix(".AWL"))?;
        Some(key(plc, &block_of_stem(stem)?))
    } else if dir.eq_ignore_ascii_case(SOURCES_DIR) {
        let (stem, ext) = file.rsplit_once('.')?;
        SourceKind::from_extension(ext)?;
        let name = source_file_name(stem)?;
        Some(source_key(plc, &name))
    } else if dir.eq_ignore_ascii_case(SYMBOLS_DIR) && file.eq_ignore_ascii_case(SYMBOLS_FILE) {
        Some(symbols_key(plc))
    } else {
        None
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    pub project: String,
    /// Program folder → the S7 program.
    pub programs: BTreeMap<String, ProgramRef>,
    /// Shared block → chosen owner source (`owner OB35 = 90_03_obs`).
    pub owners: BTreeMap<String, String>,
    /// The `.sclb` whose build was written into this project (`sclb = D:\S7\plant.sclb`): the
    /// project's link to sclbench, kept here only (SPEC gint 3.2).
    pub sclb: Option<String>,
    /// That build's folder (`build =`).
    pub build: Option<String>,
    /// An upload of the same CPU the user has (`upload = D:\S7\upl`): row 6 passes it to
    /// `sclbench online compare --upload`, so the DBs the listing calls `values` get their layout
    /// checked by the reconcile rule.
    pub upload: Option<String>,
    /// The `.sclb`'s run that wrote it (`target_of =`).
    pub target_of: Option<String>,
}

fn normalize_owner_key(raw: &str) -> String {
    if let Some((plc, blk)) = raw.split_once('/') {
        let blk = blk.trim();
        let norm = blocks::parse_block(blk).unwrap_or_else(|| blk.to_string());
        format!("{}/{norm}", plc.trim())
    } else {
        let raw = raw.trim();
        blocks::parse_block(raw).unwrap_or_else(|| raw.to_string())
    }
}

impl Settings {
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for line in text.lines() {
            let line = line.trim().trim_start_matches('\u{feff}');
            if line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            let some = || (!v.is_empty()).then(|| v.to_string());
            if k == "project" {
                s.project = v.to_string();
            } else if k == "sclb" {
                s.sclb = some();
            } else if k == "build" {
                s.build = some();
            } else if k == "upload" {
                s.upload = some();
            } else if k == "target_of" {
                s.target_of = some();
            } else if let Some(plc) = k.strip_prefix("program.") {
                // "S7 Program | " with no parent is trimmed to "S7 Program |": split at the last '|'
                let (name, parent) = v.rsplit_once('|').unwrap_or((v, ""));
                s.programs.insert(
                    plc.to_string(),
                    ProgramRef {
                        name: name.trim().into(),
                        parent: parent.trim().into(),
                    },
                );
            } else if let Some(rest) = k
                .strip_prefix("owner")
                .filter(|r| r.starts_with(char::is_whitespace))
            {
                let target = normalize_owner_key(rest);
                if !target.is_empty() && !v.is_empty() {
                    s.owners.insert(target, v.to_string());
                }
            }
        }
        s
    }

    pub fn render(&self) -> String {
        let mut t = String::from(
            "# s7daemon: the STEP 7 project this folder syncs, which S7 program each folder under view/ is\n\
             # (program.<folder> = <program> | <its parent in the Manager's tree>), and chosen shared-block\n\
             # owners (owner <block> = <source>).\n",
        );
        t += &format!("project = {}\n", self.project);
        for (key, value) in [
            ("sclb", &self.sclb),
            ("build", &self.build),
            ("upload", &self.upload),
            ("target_of", &self.target_of),
        ] {
            if let Some(v) = value {
                t += &format!("{key} = {v}\n");
            }
        }
        for (plc, p) in &self.programs {
            t += &format!("program.{plc} = {} | {}\n", p.name, p.parent);
        }
        for (target, source) in &self.owners {
            t += &format!("owner {target} = {source}\n");
        }
        t
    }

    pub fn owner_of(&self, plc: &str, block: &str) -> Option<&str> {
        let norm = blocks::parse_block(block).unwrap_or_else(|| block.to_string());
        let scoped = format!("{plc}/{norm}");
        self.owners
            .get(&scoped)
            .or_else(|| self.owners.get(&norm))
            .map(String::as_str)
    }

    pub fn set_owner(&mut self, plc: &str, block: &str, source: &str) {
        let norm = blocks::parse_block(block).unwrap_or_else(|| block.to_string());
        let key = if self.programs.len() > 1 {
            format!("{plc}/{norm}")
        } else {
            norm
        };
        self.owners.insert(key, source.to_string());
    }

    /// The owner of `block` as `other` has it (none when it has none): a source of a write that
    /// STEP 7 did not take gives its block back to the source owning it before.
    pub fn owner_as_in(&mut self, plc: &str, block: &str, other: &Settings) {
        let norm = blocks::parse_block(block).unwrap_or_else(|| block.to_string());
        for key in [format!("{plc}/{norm}"), norm] {
            match other.owners.get(&key) {
                Some(source) => self.owners.insert(key, source.clone()),
                None => self.owners.remove(&key),
            };
        }
    }

    pub fn plc_of(&self, program: &ProgramRef) -> Option<&str> {
        // Exact (name, parent) match first; fall back to empty parent only when unambiguous.
        self.programs
            .iter()
            .find(|(_, p)| p.name == program.name && p.parent == program.parent)
            .or_else(|| {
                let mut m = self.programs.iter().filter(|(_, p)| {
                    p.name == program.name && (p.parent.is_empty() || program.parent.is_empty())
                });
                let first = m.next()?;
                m.next().is_none().then_some(first)
            })
            .map(|(k, _)| k.as_str())
    }
}

/// The `.sclb` the sync folder `dir` is linked to, from its `s7sync.ini`.
pub fn linked_sclb(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(SETTINGS)).ok()?;
    Settings::parse(&text).sclb
}

/// Sets the sync folder `dir`'s remembered upload (`upload =` in its `s7sync.ini`), keeping
/// the file's other settings (the linked `.sclb`, programs, owners, build folder).
pub fn save_upload(dir: &Path, upload: &str) -> Result<(), String> {
    let path = dir.join(SETTINGS);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut settings = Settings::parse(&text);
    if settings.upload.as_deref() == Some(upload) {
        return Ok(());
    }
    settings.upload = Some(upload.to_string());
    SyncDir::new(dir, "git").save_settings(&settings)
}

/// The upload of the CPU the sync folder `dir` names (`upload =`), for row 6's comparison.
pub fn linked_upload(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(SETTINGS)).ok()?;
    Settings::parse(&text).upload
}

/// The build last written into the project of the sync folder `dir` (`build =`).
pub fn linked_build(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(SETTINGS)).ok()?;
    Settings::parse(&text).build
}

/// The program folders for STEP 7's programs: the program's name made a file name; a name two
/// programs share gets the parent's in front (`CPU314_S7_Program`), and a number if still taken.
pub fn plc_names(programs: &[ProgramRef]) -> Vec<String> {
    let base = |p: &ProgramRef| blocks::file_name(&p.name).unwrap_or_else(|| "program".into());
    let mut out: Vec<String> = Vec::new();
    for p in programs {
        let shared = programs
            .iter()
            .filter(|q| base(q).eq_ignore_ascii_case(&base(p)))
            .count()
            > 1;
        let mut name = match (shared, blocks::file_name(&p.parent)) {
            (true, Some(parent)) => format!("{parent}_{}", base(p)),
            _ => base(p),
        };
        let stem = name.clone();
        let mut n = 2;
        while out.iter().any(|o| o.eq_ignore_ascii_case(&name)) {
            name = format!("{stem}_{n}");
            n += 1;
        }
        out.push(name);
    }
    out
}

/// Assigns stable `view/<plc>` folder names to `programs`, reusing existing entries in `settings`
/// when they match and generating unique names for any new programs.
pub fn assign_plcs(settings: &mut Settings, programs: &[ProgramRef]) -> Vec<String> {
    let mut out = Vec::with_capacity(programs.len());
    let fresh = plc_names(programs);
    for (p, candidate) in programs.iter().zip(fresh) {
        let existing = settings
            .plc_of(p)
            .map(str::to_string)
            .filter(|plc| !out.iter().any(|o: &String| o.eq_ignore_ascii_case(plc)));
        let plc = match existing {
            Some(plc) => plc,
            None => {
                let mut name = candidate;
                let stem = name.clone();
                let mut n = 2;
                while out.iter().any(|o| o.eq_ignore_ascii_case(&name))
                    || settings
                        .programs
                        .keys()
                        .any(|k| k.eq_ignore_ascii_case(&name))
                {
                    name = format!("{stem}_{n}");
                    n += 1;
                }
                name
            }
        };
        // Keep a known parent when one side lacked it (COM sees "", s7p sees CPU).
        let merged_parent = if !p.parent.is_empty() {
            p.parent.clone()
        } else {
            settings
                .programs
                .get(&plc)
                .map(|old| old.parent.clone())
                .unwrap_or_default()
        };
        settings.programs.insert(
            plc.clone(),
            ProgramRef {
                name: p.name.clone(),
                parent: merged_parent,
            },
        );
        out.push(plc);
    }
    out
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BaseState {
    pub files: BTreeMap<Key, File>,
    pub stamps: BTreeMap<Key, String>,
}

pub fn parse_stamps(bytes: &[u8]) -> BTreeMap<Key, String> {
    let mut out = BTreeMap::new();
    let text = String::from_utf8_lossy(bytes);
    for line in text.lines().map(str::trim_end).filter(|l| !l.is_empty()) {
        if let Some((k, v)) = line.split_once('\t') {
            out.insert(k.to_string(), v.to_string());
        }
    }
    out
}

pub fn render_stamps(stamps: &BTreeMap<Key, String>) -> Vec<u8> {
    let mut out = String::new();
    for (k, v) in stamps {
        out.push_str(k);
        out.push('\t');
        out.push_str(v);
        out.push('\n');
    }
    out.into_bytes()
}

pub struct SyncDir {
    pub root: PathBuf,
    pub git: Git,
    /// sclbench.exe, which keeps the edits of a folder linked to a `.sclb` (`ops::sclb`); none:
    /// not found, the edits wait in the folder's queue.
    pub sclbench: Option<PathBuf>,
    /// The folder the originals of `.sclb`s are laid out in for putting blocks back
    /// (`originals_in`); none: the folder's own scratch.
    pub originals: Option<PathBuf>,
}

/// A git lock file is removed only when it has not been touched for ten minutes: a live
/// git operation (ours or the user's) holds it for far less than that.
const LOCK_STALE_AFTER: Duration = Duration::from_secs(10 * 60);

fn lock_is_stale(path: &Path, now: SystemTime) -> bool {
    path.is_file()
        && path
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > LOCK_STALE_AFTER)
}

/// The line logged when cleanup is skipped because the write lock belongs to another writer.
pub fn cleanup_skipped(refused: &Refused) -> String {
    match refused {
        Refused::Busy(Some(w)) if w.project.is_empty() => {
            format!("cleanup skipped: {} is writing", w.who)
        }
        Refused::Busy(Some(w)) => format!("cleanup skipped: {} is writing {}", w.who, w.project),
        Refused::Busy(None) => "cleanup skipped: another program is writing into STEP 7".into(),
        Refused::Io(e) => format!("cleanup skipped: the lock of writes into STEP 7: {e}"),
    }
}

/// Runs `cleanup` only while this process holds the write lock: `held` when the caller's run
/// already holds it, else tries the lock once (never waits). If another writer holds it,
/// `cleanup` does not run and the reason for the log is returned.
pub fn with_cleanup_guard<T>(
    lock: &WriteLock,
    me: &Writer,
    held: Option<&Held>,
    cleanup: impl FnOnce(&Held) -> T,
) -> Result<T, String> {
    if let Some(held) = held {
        return Ok(cleanup(held));
    }
    match lock.take(me) {
        Ok(held) => Ok(cleanup(&held)),
        Err(refused) => Err(cleanup_skipped(&refused)),
    }
}

impl SyncDir {
    pub fn new(root: &Path, git_program: &str) -> SyncDir {
        SyncDir {
            root: root.to_path_buf(),
            git: Git::new(git_program, root),
            sclbench: None,
            originals: None,
        }
    }

    /// The folder with the originals shared with a write of a build (one copy per `.sclb`).
    pub fn with_originals(mut self, root: PathBuf) -> SyncDir {
        self.originals = Some(root);
        self
    }

    /// Where the original of a `.sclb` is laid out for this folder's puts back.
    pub fn original_dir(&self, sclb: &Path) -> PathBuf {
        let root = (self.originals.clone()).unwrap_or_else(|| self.scratch("originals"));
        originals_in(&root, sclb)
    }

    /// The folder with sclbench.exe found (`Ok`) or not (`Err`, why: the edits are queued).
    pub fn with_sclbench(mut self, exe: Result<PathBuf, String>) -> SyncDir {
        self.sclbench = exe.ok();
        self
    }

    /// The scratch folder `.git/s7sync/<name>`.
    pub fn scratch(&self, name: &str) -> PathBuf {
        self.root.join(".git").join("s7sync").join(name)
    }

    pub fn settings(&self) -> Settings {
        std::fs::read_to_string(self.root.join(SETTINGS))
            .map(|t| Settings::parse(&t))
            .unwrap_or_default()
    }

    pub fn save_settings(&self, s: &Settings) -> Result<(), String> {
        let path = self.root.join(SETTINGS);
        let text = s.render();
        if std::fs::read_to_string(&path).ok().as_deref() == Some(text.as_str()) {
            return Ok(());
        }
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The folder ready for work: a git repository with its ignore rules and settings and a first
    /// commit when it is new (`true`). A folder recorded for another project is refused.
    pub fn prepare(&self, project: &str) -> Result<bool, String> {
        std::fs::create_dir_all(&self.root).map_err(|e| format!("{}: {e}", self.root.display()))?;
        let mut settings = self.settings();
        if !settings.project.is_empty() && !same_path(&settings.project, project) {
            return Err(format!(
                "{} is the sync folder of {}, not of {project}",
                self.root.display(),
                settings.project
            ));
        }
        if self.git.is_repo() && !settings.project.is_empty() {
            self.add_sdf_attribute()?;
            return Ok(false);
        }
        if !self.git.is_repo() {
            self.git.run(&["init", "-q"])?;
        }
        for (name, text) in [(".gitignore", GITIGNORE), (".gitattributes", GITATTRIBUTES)] {
            let p = self.root.join(name);
            if !p.exists() {
                std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))?;
            }
        }
        settings.project = project.to_string();
        self.save_settings(&settings)?;
        std::fs::create_dir_all(self.root.join(VIEW)).map_err(|e| e.to_string())?;
        self.git.commit_all("s7sync: new sync folder")?;
        Ok(true)
    }

    /// `*.sdf` into the `.gitattributes` an older s7daemon wrote (its first line is ours).
    fn add_sdf_attribute(&self) -> Result<(), String> {
        let p = self.root.join(".gitattributes");
        let Ok(text) = std::fs::read_to_string(&p) else {
            return Ok(());
        };
        let ours = text.lines().next() == GITATTRIBUTES.lines().next();
        if !ours || text.contains("*.sdf") {
            return Ok(());
        }
        let sep = if text.ends_with('\n') { "" } else { "\n" };
        std::fs::write(&p, format!("{text}{sep}{GITATTRIBUTES_SDF}"))
            .map_err(|e| format!("{}: {e}", p.display()))
    }

    /// The view's blocks (`Blocks/`), sources (`Sources/`) and symbol tables (`Symbols/`) on
    /// disk; unrecognized files and duplicates are listed as problems.
    pub fn read_disk(&self) -> Result<(BTreeMap<Key, File>, Vec<String>), String> {
        let mut files = BTreeMap::new();
        let mut problems = Vec::new();
        let view = self.root.join(VIEW);
        let Ok(plcs) = std::fs::read_dir(&view) else {
            return Ok((files, problems));
        };
        for plc in plcs.flatten().filter(|e| e.path().is_dir()) {
            let plc_name = plc.file_name().to_string_lossy().into_owned();
            let Ok(dirs) = std::fs::read_dir(plc.path()) else {
                continue;
            };
            for dir in dirs.flatten().filter(|e| e.path().is_dir()) {
                let dir_name = dir.file_name().to_string_lossy().into_owned();
                let is_blocks = dir_name.eq_ignore_ascii_case(BLOCKS_DIR);
                let is_sources = dir_name.eq_ignore_ascii_case(SOURCES_DIR);
                let is_symbols = dir_name.eq_ignore_ascii_case(SYMBOLS_DIR);
                if !is_blocks && !is_sources && !is_symbols {
                    continue;
                }
                let Ok(entries) = std::fs::read_dir(dir.path()) else {
                    continue;
                };
                // by name: which of two files of one block counts must not depend on the disk
                let mut entries: Vec<_> = entries.flatten().collect();
                entries.sort_by_key(|e| e.file_name());
                for e in entries.into_iter().filter(|e| e.path().is_file()) {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let rel = format!("{VIEW}/{plc_name}/{dir_name}/{name}");
                    let Some(k) = key_of_path(&rel) else {
                        let expected = if is_blocks {
                            "not a block's file (<type><number>[_<symbol>].awl)"
                        } else if is_symbols {
                            "not the symbol table (Symbols.sdf)"
                        } else {
                            "not a source file (<name>.scl or <name>.awl)"
                        };
                        problems.push(format!("{rel}: {expected}, left alone"));
                        continue;
                    };
                    let bytes = std::fs::read(e.path()).map_err(|err| format!("{rel}: {err}"))?;
                    let text = decode_view(&rel, &bytes);
                    if let Some(first) = files.get(&k) {
                        let first: &File = first;
                        problems.push(format!(
                            "{rel}: a second file of {k} beside {}, ignored",
                            first.path
                        ));
                        continue;
                    }
                    files.insert(k, File { path: rel, text });
                }
            }
        }
        Ok((files, problems))
    }

    /// The base: the view and stored STEP 7 stamps as disk and STEP 7 last agreed on them.
    pub fn read_base_with_stamps(&self) -> Result<BaseState, String> {
        let mut out = BaseState::default();
        let Some(commit) = self.git.resolve(BASE_REF) else {
            return Ok(out);
        };
        for (path, bytes) in self.git.read_tree(&commit, VIEW)? {
            if let Some(k) = key_of_path(&path) {
                out.files.insert(
                    k,
                    File {
                        path,
                        text: blocks::normalize(&blocks::decode(&bytes)),
                    },
                );
            }
        }
        for (path, bytes) in self.git.read_tree(&commit, STAMPS_FILE)? {
            if path == STAMPS_FILE {
                out.stamps = parse_stamps(&bytes);
            }
        }
        Ok(out)
    }

    pub fn read_base(&self) -> Result<BTreeMap<Key, File>, String> {
        Ok(self.read_base_with_stamps()?.files)
    }

    pub fn has_base(&self) -> bool {
        self.git.resolve(BASE_REF).is_some()
    }

    /// The base with these files and stamps set (`Some`) or taken out (`None`).
    pub fn update_base_with_stamps(
        &self,
        file_changes: &[(Key, Option<File>)],
        stamp_changes: &[(Key, Option<String>)],
        message: &str,
    ) -> Result<(), String> {
        if let Some((old, commit)) =
            self.prepare_base_with_stamps(file_changes, stamp_changes, message)?
        {
            self.update_base_commit(old.as_deref(), &commit)?;
        }
        Ok(())
    }

    /// Builds the base commit without moving `BASE_REF`. Returns its old and new commits, or
    /// `None` when there is nothing to commit.
    pub fn prepare_base_with_stamps(
        &self,
        file_changes: &[(Key, Option<File>)],
        stamp_changes: &[(Key, Option<String>)],
        message: &str,
    ) -> Result<Option<(Option<String>, String)>, String> {
        if file_changes.is_empty() && stamp_changes.is_empty() {
            return Ok(None);
        }
        let mut base = self.read_base_with_stamps()?;
        let mut set = Vec::new();
        let mut remove = Vec::new();
        for (k, f) in file_changes {
            if let Some(old) = base.files.get(k)
                && f.as_ref().is_none_or(|f| f.path != old.path)
            {
                remove.push(old.path.clone());
            }
            if let Some(f) = f {
                set.push((f.path.clone(), f.text.clone().into_bytes()));
            }
        }
        if !stamp_changes.is_empty() {
            let old_stamps = base.stamps.clone();
            for (k, st) in stamp_changes {
                match st {
                    Some(v) => {
                        base.stamps.insert(k.clone(), v.clone());
                    }
                    None => {
                        base.stamps.remove(k);
                    }
                }
            }
            if base.stamps != old_stamps {
                set.push((STAMPS_FILE.to_string(), render_stamps(&base.stamps)));
            }
        }
        if set.is_empty() && remove.is_empty() {
            return Ok(None);
        }
        let prepared =
            self.git
                .prepare_ref_tree(BASE_REF, &self.scratch("base"), &set, &remove, message)?;
        Ok(Some(prepared))
    }

    /// Moves `BASE_REF` to `commit`, only while it still holds `old`.
    pub fn update_base_commit(&self, old: Option<&str>, commit: &str) -> Result<(), String> {
        self.git.update_ref_to(BASE_REF, commit, old)
    }

    /// The base with these blocks/sources set to a text (`Some`) or taken out (`None`).
    pub fn update_base(
        &self,
        changes: &[(Key, Option<File>)],
        message: &str,
    ) -> Result<(), String> {
        self.update_base_with_stamps(changes, &[], message)
    }

    /// Writes a view file ([`view_bytes`]), removing an old file at another path for the same key.
    /// The new bytes go to a `.tmp` file beside it and replace it with one rename, so a crash
    /// leaves either the old file or the whole new one (`clean_scratch` removes a left `.tmp`).
    pub fn write_file(&self, file: &File, old_path: Option<&str>) -> Result<(), String> {
        let path = self.root.join(&file.path);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
        tmp_name.push(".tmp");
        let tmp = path.with_file_name(tmp_name);
        if let Err(e) = std::fs::write(&tmp, view_bytes(file)?) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("{}: {e}", tmp.display()));
        }
        if let Err(e) = std::fs::rename(&tmp, &path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("{}: {e}", path.display()));
        }
        if let Some(old) = old_path.filter(|o| *o != file.path) {
            let _ = std::fs::remove_file(self.root.join(old));
        }
        Ok(())
    }

    /// Removes the scratch under `.git/s7sync` a crashed run left: every folder and file there
    /// except the persistent state: the sclbench queue and its record (`sclb-pending.tsv`,
    /// `sclb-pending/`, `sclb-kept.tsv`), the positional-name marks (`positional.tsv`), the
    /// source-unit match evidence (`source-matches.tsv`), the records of blocks taken without
    /// updating their source (`source-not-updated.tsv`) and the last write backups (`before/`).
    /// Also removes a stale git index or base-ref lock older than
    /// ten minutes (no git process can still hold a lock that old) and half-written `.tmp` files
    /// under `view/`. `_held` is the proof that this process holds the write lock: cleanup must
    /// never touch a live run's scratch without it. Returns what went (names relative to the
    /// sync folder), for the log and the tests.
    pub fn clean_scratch(&self, _held: &Held) -> Vec<String> {
        let mut gone = Vec::new();
        let now = SystemTime::now();
        for (path, name) in [
            (self.root.join(".git").join("index.lock"), ".git/index.lock"),
            (
                self.root
                    .join(".git")
                    .join("refs")
                    .join("s7sync")
                    .join("base.lock"),
                ".git/refs/s7sync/base.lock",
            ),
        ] {
            if lock_is_stale(&path, now) && std::fs::remove_file(&path).is_ok() {
                gone.push(name.to_string());
            }
        }
        let scratch = self.root.join(".git").join("s7sync");
        if let Ok(entries) = std::fs::read_dir(&scratch) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if matches!(
                    name.as_str(),
                    "sclb-kept.tsv"
                        | "sclb-pending.tsv"
                        | "sclb-pending"
                        | "positional.tsv"
                        | "source-matches.tsv"
                        | "source-not-updated.tsv"
                        | "keep-rollback-failed"
                        | "before"
                ) {
                    continue;
                }
                let path = e.path();
                let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
                let done = if is_dir {
                    std::fs::remove_dir_all(&path).is_ok()
                } else {
                    std::fs::remove_file(&path).is_ok()
                };
                if done {
                    gone.push(format!(".git/s7sync/{name}"));
                }
            }
        }
        let mut stack = vec![self.root.join(VIEW)];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                let path = e.path();
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    stack.push(path);
                } else if path
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("tmp"))
                    && std::fs::remove_file(&path).is_ok()
                {
                    gone.push(
                        path.strip_prefix(&self.root)
                            .unwrap_or(&path)
                            .display()
                            .to_string()
                            .replace('\\', "/"),
                    );
                }
            }
        }
        gone
    }

    pub fn remove_file(&self, path: &str) -> Result<(), String> {
        let p = self.root.join(path);
        std::fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))
    }
}

pub(crate) fn same_path(a: &str, b: &str) -> bool {
    let n = |s: &str| {
        s.trim()
            .trim_end_matches(['\\', '/'])
            .replace('/', "\\")
            .to_lowercase()
    };
    n(a) == n(b)
}

/// A keep-original whose rollback failed leaves this file in the sync folder's git state, so
/// later writes into the copy are refused until the user deals with the backup.
pub const KEEP_FAILED_FILE: &str = ".git/s7sync/keep-rollback-failed";

/// Why writes into `sync_root` are blocked after a failed keep rollback, if they are.
/// Only a missing marker is clear: an empty, unreadable or non-UTF-8 marker also blocks,
/// with the marker path and what to do about it.
pub fn keep_failed(sync_root: &Path) -> Option<String> {
    let path = sync_root.join(KEEP_FAILED_FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) if !text.trim().is_empty() => Some(text.trim().to_string()),
        Ok(_) => Some(format!(
            "{} is empty: put the copy back from the keep-original backup and check it, then delete this file",
            path.display()
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => Some(format!(
            "{} is not UTF-8 text (a damaged marker): put the copy back from the keep-original backup and check it, then delete this file",
            path.display()
        )),
        Err(e) => Some(format!(
            "{} cannot be read ({e}): put the copy back from the keep-original backup and check it, then delete this file",
            path.display()
        )),
    }
}

/// Blocks later writes into `sync_root` and records where the backup is and what to do.
/// The new text goes to a temporary file beside the marker and replaces it with one rename,
/// so a failure or a crash leaves the old marker whole.
pub fn mark_keep_failed(sync_root: &Path, message: &str) -> Result<(), String> {
    let path = sync_root.join(KEEP_FAILED_FILE);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    if let Err(e) = std::fs::write(&tmp, message) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("{}: {e}", tmp.display()));
    }
    if let Err(e) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("{}: {e}", path.display()));
    }
    Ok(())
}

/// Removes the blocking marker once a keep has finished or been put back.
pub fn clear_keep_failed(sync_root: &Path) -> Result<(), String> {
    let path = sync_root.join(KEEP_FAILED_FILE);
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// The text put in the marker: where the good state is and the file to delete after dealing
/// with it. Written before the first change and kept when a return fails.
pub fn keep_failed_text(sync_root: &Path, backup: &Path, why: &str) -> String {
    format!(
        "the good state is in the backup folder {}; once you have put everything back and checked the copy, delete {} (or remove the file .git/s7sync/keep-rollback-failed in the sync folder). What happened: {why}",
        backup.display(),
        sync_root.join(KEEP_FAILED_FILE).display()
    )
}

/// Refuses a write into the sync folder at `sync_root` while its keep-original rollback marker
/// blocks it.
pub fn refuse_keep_failed_root(sync_root: &Path) -> Result<(), String> {
    if let Some(why) = keep_failed(sync_root) {
        return Err(format!(
            "a previous keep-original did not put everything back; deal with its backup first: {why}"
        ));
    }
    Ok(())
}

/// A write into `project` is refused while a failed keep-original rollback has left its sync
/// folder blocked; the reason names the backup folder.
pub fn refuse_keep_failed_beside(project: &Path) -> Result<(), String> {
    let reference = crate::desktop::title::ProjectRef::from_path(&project.to_string_lossy());
    let Some(sync_path) = sync_folder(&reference) else {
        return Ok(());
    };
    refuse_keep_failed_root(Path::new(&sync_path))
}

/// The sync folder is the project folder's name with this after it. Windows paths are handled as
/// text below, so where it lies is tested on any host.
pub const SYNC_SUFFIX: &str = "-s7sync";

/// Take backups live beside the sync folder in a hidden folder named after the project.
pub const BACKUP_SUFFIX: &str = "-s7backup";

/// The sync folder, for a project whose folder the title gave.
pub fn sync_folder(p: &ProjectRef) -> Option<String> {
    let path = p.path.as_deref()?;
    Some(join(
        parent(path)?,
        &format!("{}{SYNC_SUFFIX}", last_component(path)),
    ))
}

/// The folder that holds a project's take backups, beside its sync folder:
/// `<parent>/.<project>-s7backup`.
pub fn backup_folder(p: &ProjectRef) -> Option<String> {
    let sync = sync_folder(p)?;
    let project = last_component(&sync).strip_suffix(SYNC_SUFFIX)?;
    Some(join(parent(&sync)?, &format!(".{project}{BACKUP_SUFFIX}")))
}

/// A fresh backup path `<backup_folder>/<name>` for a take or a code-name write.
/// Makes the backup folder beside the sync folder (hidden on Windows) and proves it
/// writable; a missing project folder, missing parent or unwritable folder is refused
/// with the path and the error, never falling back to TEMP.
pub fn new_backup_path(p: &ProjectRef, name: &str) -> Result<PathBuf, String> {
    let path = p.path.as_deref().ok_or_else(|| {
        format!(
            "no place for a backup of {} ({name}): the project title names no folder",
            p.name
        )
    })?;
    let root = backup_folder(p)
        .ok_or_else(|| format!("no place for a backup beside {path} ({name}): no parent folder"))?;
    let root_path = PathBuf::from(&root);
    std::fs::create_dir_all(&root_path).map_err(|e| format!("backup folder {root}: {e}"))?;
    hide_backup(&root_path);
    let probe = root_path.join(format!(".probe-{}", crate::util::unique()));
    std::fs::write(&probe, b"").map_err(|e| format!("backup folder {root}: {e}"))?;
    let _ = std::fs::remove_file(&probe);
    Ok(root_path.join(name))
}

#[cfg(windows)]
fn hide_backup(path: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_HIDDEN, GetFileAttributesW, SetFileAttributesW,
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: `wide` is a NUL-terminated UTF-16 path.
    unsafe {
        let attrs = GetFileAttributesW(wide.as_ptr());
        if attrs != u32::MAX {
            let _ = SetFileAttributesW(wide.as_ptr(), attrs | FILE_ATTRIBUTE_HIDDEN);
        }
    }
}

#[cfg(not(windows))]
fn hide_backup(_: &Path) {}

/// The folder of `sclb`'s original under `root`.
pub fn originals_in(root: &Path, sclb: &Path) -> PathBuf {
    let stem = sclb.file_stem().unwrap_or_default().to_string_lossy();
    // FNV-1a: stable across builds, as the folder outlives the daemon that named it
    let mut h: u32 = 0x811c_9dc5;
    for b in sclb.to_string_lossy().to_lowercase().bytes() {
        h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
    }
    root.join(format!("{stem}-{h:08x}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pr(name: &str, parent: &str) -> ProgramRef {
        ProgramRef {
            name: name.into(),
            parent: parent.into(),
        }
    }

    #[test]
    fn paths_and_keys() {
        assert_eq!(
            view_path("S7_Program", "fc5_Motor"),
            "view/S7_Program/Blocks/fc5_Motor.awl"
        );
        assert_eq!(
            source_view_path("S7_Program", "batch001", SourceKind::Scl),
            "view/S7_Program/Sources/batch001.scl"
        );
        assert_eq!(
            key_of_path("view/S7_Program/Blocks/fc5_Motor.awl"),
            Some("S7_Program/FC5".into())
        );
        assert_eq!(key_of_path("view/S7_Program/Blocks/notes.awl"), None);
        assert_eq!(
            key_of_path("view/S7_Program/Symbols/Symbols.sdf"),
            Some("S7_Program/Symbols".into())
        );
        assert_eq!(
            key_of_path("view/S7_Program/symbols/SYMBOLS.SDF"),
            Some(symbols_key("S7_Program"))
        );
        assert_eq!(key_of_path("view/S7_Program/Symbols/other.sdf"), None);
        assert_eq!(symbols_view_path("P"), "view/P/Symbols/Symbols.sdf");
        assert!(is_symbols_key("P/Symbols") && !is_block_key("P/Symbols"));
        assert!(is_block_key("P/FC5") && !is_block_key("P/Sources/a"));
        // the table is cp1252 both ways, even where its bytes are valid UTF-8 (a Russian PC's)
        let f = File {
            path: symbols_view_path("P"),
            text: "\"a\",\"M 0.0\",\"BOOL\",\"\u{d1}\u{b8}\"\n".into(),
        };
        let bytes = view_bytes(&f).unwrap();
        assert!(bytes.ends_with(b"\"\xd1\xb8\"\r\n"));
        assert_eq!(decode_view(&f.path, &bytes), f.text);
        assert_eq!(
            decode_view("view/P/Sources/a.scl", "\u{0451}".as_bytes()),
            "\u{0451}\n"
        );
        let bad = File {
            text: "\u{0416}".into(),
            ..f
        };
        assert!(view_bytes(&bad).unwrap_err().contains("cp1252"));
        assert_eq!(
            key_of_path("view/S7_Program/Sources/fc5.awl"),
            Some("S7_Program/Sources/fc5".into())
        );
        assert_eq!(
            key_of_path("view/S7_Program/Sources/batch001.SCL"),
            Some("S7_Program/Sources/batch001".into())
        );
        assert_eq!(key_of_path("view/S7_Program/Sources/readme.txt"), None);
        assert_eq!(key_of_path("view/fc5.awl"), None);
        assert_eq!(split_key("S7_Program/FC5"), ("S7_Program", "FC5"));
        assert_eq!(
            split_key("S7_Program/Sources/batch001"),
            ("S7_Program", "Sources/batch001")
        );
        assert!(is_source_key("S7_Program/Sources/batch001"));
        assert!(!is_source_key("S7_Program/FC5"));
    }

    #[test]
    fn program_folders() {
        assert_eq!(plc_names(&[pr("S7 Program", "CPU314")]), ["S7_Program"]);
        assert_eq!(
            plc_names(&[
                pr("S7 Program", "CPU314"),
                pr("S7 Program", "CPU 315-2 DP"),
                pr("Other", "x")
            ]),
            ["CPU314_S7_Program", "CPU_315-2_DP_S7_Program", "Other"]
        );
        assert_eq!(
            plc_names(&[pr("S7 Program", ""), pr("S7 Program", "")]),
            ["S7_Program", "S7_Program_2"]
        );
        assert_eq!(plc_names(&[pr("???", "")]), ["program"]);

        // Reusing existing folder from v1 (where parent was "") when snapshot provides CPU parent
        let mut s = Settings::default();
        s.programs.insert("S7_Program".into(), pr("S7 Program", ""));
        assert_eq!(
            assign_plcs(&mut s, &[pr("S7 Program", "CPU314")]),
            ["S7_Program"]
        );
        assert_eq!(s.programs["S7_Program"], pr("S7 Program", "CPU314"));
    }

    #[test]
    fn settings_round_trip() {
        let mut s = Settings {
            project: r"C:\S7Proj\plantA".into(),
            ..Default::default()
        };
        s.programs
            .insert("S7_Program".into(), pr("S7 Program", "CPU314"));
        s.set_owner("S7_Program", "ob35", "90_03_obs");
        let back = Settings::parse(&s.render());
        assert_eq!(back, s);
        // the link to sclbench is kept through a rewrite of the file
        s.sclb = Some(r"D:\S7\plantA.sclb".into());
        s.upload = Some(r"D:\S7\upl".into());
        s.build = Some(r"D:\S7\plantA-build".into());
        s.target_of = Some("12".into());
        assert_eq!(Settings::parse(&s.render()), s);
        assert_eq!(Settings::parse("sclb =\n").sclb, None);
        assert_eq!(Settings::parse("upload =\n").upload, None);
        assert_eq!(
            Settings::parse("upload = D:\\S7\\upl\n").upload.as_deref(),
            Some(r"D:\S7\upl")
        );
        assert_eq!(back.owner_of("S7_Program", "OB35"), Some("90_03_obs"));
        assert_eq!(back.plc_of(&pr("S7 Program", "CPU314")), Some("S7_Program"));
        assert_eq!(back.plc_of(&pr("S7 Program", "")), Some("S7_Program"));
        assert_eq!(back.plc_of(&pr("S7 Program", "CPU315")), None);
        assert!(same_path(r"C:\S7Proj\plantA\", r"c:\s7proj\PLANTA"));
        let mut s = Settings {
            project: "p".into(),
            ..Default::default()
        };
        s.programs.insert("S7_Program".into(), pr("S7 Program", ""));
        s.programs.insert("Other".into(), pr("Other", ""));
        s.set_owner("S7_Program", "OB35", "90_03_obs");
        let parsed = Settings::parse(&s.render());
        assert_eq!(parsed, s);
        assert_eq!(parsed.owner_of("S7_Program", "OB35"), Some("90_03_obs"));
        assert_eq!(parsed.owner_of("Other", "OB35"), None);
        assert_eq!(
            Settings::parse("program.S7_Program = S7 Program | \n").programs["S7_Program"],
            pr("S7 Program", "")
        );
    }

    #[test]
    fn stamps_round_trip() {
        let m = BTreeMap::from([
            ("S7_Program/FC1".into(), "s7p:1234".into()),
            ("S7_Program/Sources/main".into(), "s7p:abcd".into()),
        ]);
        assert_eq!(parse_stamps(&render_stamps(&m)), m);
    }

    fn project(name: &str, path: Option<&str>) -> ProjectRef {
        ProjectRef {
            name: name.into(),
            path: path.map(Into::into),
            online: false,
        }
    }

    #[test]
    fn beside_the_project() {
        let p = project("Plant 1", Some(r"D:\S7Proj\plant_1"));
        assert_eq!(sync_folder(&p).unwrap(), r"D:\S7Proj\plant_1-s7sync");
        assert_eq!(
            sync_folder(&project("plant", Some(r"C:\S7Proj\plantA"))).unwrap(),
            r"C:\S7Proj\plantA-s7sync"
        );
        assert_eq!(backup_folder(&p).unwrap(), r"D:\S7Proj\.plant_1-s7backup");
        assert_eq!(
            backup_folder(&project("plant", Some(r"C:\S7Proj\plantA"))).unwrap(),
            r"C:\S7Proj\.plantA-s7backup"
        );
        assert_eq!(
            backup_folder(&project("a", Some("/tmp/x/a"))).unwrap(),
            "/tmp/x/.a-s7backup"
        );
        assert_eq!(backup_folder(&project("a", Some("nopath"))), None);
    }

    #[test]
    fn a_backup_goes_beside_the_sync_folder_and_keeps_older_ones() {
        let base = std::env::temp_dir().join(format!(
            "s7daemon-backups-{}-{}",
            std::process::id(),
            crate::util::unique()
        ));
        let project_dir = base.join("plant");
        std::fs::create_dir_all(&project_dir).unwrap();
        let p = project("plant", Some(&project_dir.display().to_string()));
        let first = new_backup_path(&p, "one-FB20").unwrap();
        assert_eq!(first.parent().unwrap(), base.join(".plant-s7backup"));
        assert_eq!(
            first
                .parent()
                .unwrap()
                .file_name()
                .unwrap()
                .to_string_lossy(),
            ".plant-s7backup"
        );
        assert_eq!(
            first.parent().unwrap().parent().unwrap(),
            base.as_path(),
            "beside the sync folder, outside it"
        );
        // make the first backup, then another: nothing deletes the older one
        new_backup_path(&p, "one-FB20").unwrap();
        std::fs::create_dir_all(&first).unwrap();
        std::fs::write(first.join("ombstx.txt"), b"backup").unwrap();
        let second = new_backup_path(&p, "two-FC12").unwrap();
        assert_eq!(second.parent().unwrap(), base.join(".plant-s7backup"));
        assert!(first.join("ombstx.txt").is_file());
        assert_ne!(first, second);
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_HIDDEN;
            let attrs = std::fs::metadata(base.join(".plant-s7backup"))
                .unwrap()
                .file_attributes();
            assert_ne!(attrs & FILE_ATTRIBUTE_HIDDEN, 0);
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_backup_without_a_place_or_without_a_right_is_refused_with_its_path() {
        let name_only = project("line: 3?", None);
        let err = new_backup_path(&name_only, "one").unwrap_err();
        assert!(err.contains("names no folder"), "{err}");
        let no_parent = project("a", Some("nopath"));
        let err = new_backup_path(&no_parent, "one").unwrap_err();
        assert!(err.contains("no parent folder"), "{err}");
        assert!(err.contains("nopath"), "{err}");

        let base = std::env::temp_dir().join(format!(
            "s7daemon-backups-refused-{}-{}",
            std::process::id(),
            crate::util::unique()
        ));
        let project_dir = base.join("plant");
        std::fs::create_dir_all(&project_dir).unwrap();
        let root = base.join(".plant-s7backup");
        // a plain file in the backup folder's place: no place to put the folder
        std::fs::write(&root, b"not a folder").unwrap();
        let p = project("plant", Some(&project_dir.display().to_string()));
        let err = new_backup_path(&p, "one-FB20").unwrap_err();
        assert!(err.contains(&root.display().to_string()), "{err}");
        assert!(err.contains("backup folder"), "{err}");
        assert!(err.len() > format!("backup folder {}: ", root.display()).len());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn project_at_drive_root_and_unc() {
        assert_eq!(
            sync_folder(&project("a", Some(r"D:\a\"))).unwrap(),
            r"D:\a-s7sync"
        );
        assert_eq!(
            sync_folder(&project("a", Some(r"\\srv\share\a"))).unwrap(),
            r"\\srv\share\a-s7sync"
        );
        assert_eq!(sync_folder(&project("a", Some("nopath"))), None);
        assert_eq!(
            backup_folder(&project("a", Some(r"D:\a\"))).unwrap(),
            r"D:\.a-s7backup"
        );
        assert_eq!(
            backup_folder(&project("a", Some(r"\\srv\share\a"))).unwrap(),
            r"\\srv\share\.a-s7backup"
        );
        // a POSIX path (the tests' and wine's)
        assert_eq!(
            sync_folder(&project("a", Some("/tmp/x/a"))).unwrap(),
            "/tmp/x/a-s7sync"
        );
    }

    #[test]
    fn name_only_has_none() {
        assert_eq!(sync_folder(&project("Line: 3?", None)), None);
    }

    #[test]
    fn clean_scratch_keeps_the_queue_and_removes_transient_files() {
        let root = std::env::temp_dir().join(format!("s7daemon-clean-{}", crate::util::unique()));
        let scratch = root.join(".git").join("s7sync");
        std::fs::create_dir_all(scratch.join("base")).unwrap();
        std::fs::write(scratch.join("base").join("index"), "x").unwrap();
        std::fs::create_dir_all(scratch.join("sclb")).unwrap();
        std::fs::write(scratch.join("sclb").join("part"), "x").unwrap();
        std::fs::create_dir_all(scratch.join("sclb-pending")).unwrap();
        std::fs::write(scratch.join("sclb-pending").join("queued"), "x").unwrap();
        std::fs::write(scratch.join("sclb-pending.tsv"), "q").unwrap();
        std::fs::write(scratch.join("sclb-kept.tsv"), "k").unwrap();
        std::fs::write(scratch.join("positional.tsv"), "m").unwrap();
        std::fs::write(scratch.join("source-matches.tsv"), "u").unwrap();
        std::fs::write(scratch.join("source-not-updated.tsv"), "s").unwrap();
        std::fs::create_dir_all(scratch.join("before").join("run1")).unwrap();
        std::fs::write(scratch.join("before").join("run1").join("f"), "b").unwrap();
        let view = root.join("view").join("S7_Program").join("Blocks");
        std::fs::create_dir_all(&view).unwrap();
        std::fs::write(view.join("FC1.awl.tmp"), "half").unwrap();
        std::fs::write(view.join("FC1.awl"), "whole").unwrap();
        let git = root.join(".git");
        let old = SystemTime::now() - Duration::from_secs(11 * 60);
        let make_lock = |path: &Path, old: bool| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "stale").unwrap();
            if old {
                let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
                f.set_modified(SystemTime::now() - Duration::from_secs(11 * 60))
                    .unwrap();
            }
        };
        make_lock(&git.join("index.lock"), true);
        let base_lock = git.join("refs").join("s7sync").join("base.lock");
        make_lock(&base_lock, false);

        let lock = WriteLock::new(
            Box::new(sclbench_link::lock::FileLock(root.join("test.lock"))),
            root.join("writing.txt"),
        );
        let held = lock.take(&Writer::new("test", "")).unwrap();
        let s = SyncDir::new(&root, "git");
        let gone = s.clean_scratch(&held);
        assert!(gone.iter().any(|g| g == ".git/s7sync/base"));
        assert!(gone.iter().any(|g| g == ".git/index.lock"));
        assert!(gone.iter().any(|g| g.ends_with("FC1.awl.tmp")));
        assert!(!git.join("index.lock").exists());
        // a fresh lock is still live: left alone
        assert!(!gone.iter().any(|g| g == ".git/refs/s7sync/base.lock"));
        assert!(base_lock.exists());
        // once old, the base-ref lock also goes
        let f = std::fs::OpenOptions::new()
            .write(true)
            .open(&base_lock)
            .unwrap();
        f.set_modified(old).unwrap();
        let gone = s.clean_scratch(&held);
        assert_eq!(gone, vec![".git/refs/s7sync/base.lock".to_string()]);
        assert!(!base_lock.exists());
        assert!(!scratch.join("base").exists());
        assert!(!scratch.join("sclb").exists());
        assert!(!view.join("FC1.awl.tmp").exists());
        assert!(view.join("FC1.awl").exists());
        assert!(scratch.join("sclb-pending.tsv").exists());
        assert!(scratch.join("sclb-kept.tsv").exists());
        assert!(scratch.join("positional.tsv").exists());
        assert!(scratch.join("source-matches.tsv").exists());
        assert!(scratch.join("source-not-updated.tsv").exists());
        assert!(scratch.join("before").join("run1").join("f").exists());
        assert!(scratch.join("sclb-pending").join("queued").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn write_file_replaces_through_a_temp_file() {
        let root = std::env::temp_dir().join(format!("s7daemon-write-{}", crate::util::unique()));
        std::fs::create_dir_all(&root).unwrap();
        let s = SyncDir::new(&root, "git");
        let file = |text: &str| File {
            path: "view/S7_Program/Blocks/FC1.awl".into(),
            text: text.into(),
        };
        s.write_file(&file("old"), None).unwrap();
        s.write_file(&file("new"), None).unwrap();
        let path = root.join("view/S7_Program/Blocks/FC1.awl");
        assert_eq!(
            blocks::normalize(&blocks::decode(&std::fs::read(&path).unwrap())),
            "new\n"
        );
        assert!(!path.with_file_name("FC1.awl.tmp").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    struct Denied;
    impl sclbench_link::lock::Mutex for Denied {
        fn try_lock(&self) -> std::io::Result<Option<Box<dyn std::any::Any>>> {
            Ok(None)
        }
    }

    #[test]
    fn cleanup_without_the_lock_is_skipped() {
        let root =
            std::env::temp_dir().join(format!("s7daemon-clean-lock-{}", crate::util::unique()));
        std::fs::create_dir_all(&root).unwrap();
        let note = root.join("writing.txt");
        std::fs::write(&note, "s7daemon\tplant\n").unwrap();
        let lock = WriteLock::new(Box::new(Denied), note);
        let mut called = false;
        let err = with_cleanup_guard(
            &lock,
            &Writer::new("s7daemon-cli", "plant"),
            None,
            |_held| called = true,
        )
        .unwrap_err();
        assert!(!called);
        assert_eq!(err, "cleanup skipped: s7daemon is writing plant");
        assert_eq!(
            cleanup_skipped(&Refused::Busy(Some(Writer::new("s7daemon", "")))),
            "cleanup skipped: s7daemon is writing"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn save_upload_keeps_the_other_sync_settings() {
        let root =
            std::env::temp_dir().join(format!("s7daemon-save-upload-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join(SETTINGS),
            "project = D:\\S7\\plant\nsclb = D:\\S7\\plant.sclb\nprogram.S7_Program = S7 Program | CPU314\nowner OB35 = 90_03_obs\nbuild = D:\\S7\\plant-build\nupload = D:\\S7\\old\n",
        )
        .unwrap();
        save_upload(&root, r"D:\S7\upl_PLC1").unwrap();
        assert_eq!(linked_upload(&root).as_deref(), Some(r"D:\S7\upl_PLC1"));
        let s = Settings::parse(&std::fs::read_to_string(root.join(SETTINGS)).unwrap());
        assert_eq!(s.project, r"D:\S7\plant");
        assert_eq!(s.sclb.as_deref(), Some(r"D:\S7\plant.sclb"));
        assert_eq!(s.build.as_deref(), Some(r"D:\S7\plant-build"));
        assert_eq!(s.owner_of("S7_Program", "OB35"), Some("90_03_obs"));
        assert_eq!(s.plc_of(&pr("S7 Program", "CPU314")), Some("S7_Program"));
        // same value again and an unset upload both write only what changes
        save_upload(&root, r"D:\S7\upl_PLC1").unwrap();
        std::fs::write(root.join(SETTINGS), "project = D:\\S7\\plant\n").unwrap();
        save_upload(&root, r"D:\S7\upl_PLC1").unwrap();
        assert_eq!(linked_upload(&root).as_deref(), Some(r"D:\S7\upl_PLC1"));
        assert!(save_upload(&root.join("missing"), r"D:\S7\upl").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn keep_failed_blocks_empty_unreadable_and_non_utf8_markers() {
        let root =
            std::env::temp_dir().join(format!("s7daemon-keep-failed-{}", crate::util::unique()));
        let marker = root.join(KEEP_FAILED_FILE);
        std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
        // no marker: clear
        assert_eq!(keep_failed(&root), None);
        // an ordinary marker says why
        std::fs::write(&marker, "the good state is in backup X\n").unwrap();
        let text = keep_failed(&root).unwrap();
        assert!(text.contains("backup X"), "{text}");
        // an empty marker is blocked and names the file and what to do
        std::fs::write(&marker, "  \n").unwrap();
        let text = keep_failed(&root).unwrap();
        assert!(text.contains(&marker.display().to_string()), "{text}");
        assert!(text.contains("delete") && text.contains("check"), "{text}");
        // a marker that is not UTF-8 is blocked too
        std::fs::write(&marker, [0xff, 0xfe, 0x00]).unwrap();
        let text = keep_failed(&root).unwrap();
        assert!(text.contains(&marker.display().to_string()), "{text}");
        assert!(text.contains("delete") && text.contains("check"), "{text}");
        // an unreadable marker (here a directory in its place) is blocked too
        std::fs::remove_file(&marker).unwrap();
        std::fs::create_dir(&marker).unwrap();
        let text = keep_failed(&root).unwrap();
        assert!(text.contains(&marker.display().to_string()), "{text}");
        assert!(text.contains("delete") && text.contains("check"), "{text}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn mark_keep_failed_replaces_the_marker_through_a_temp_beside_it() {
        let root =
            std::env::temp_dir().join(format!("s7daemon-mark-failed-{}", crate::util::unique()));
        let marker = root.join(KEEP_FAILED_FILE);
        std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
        mark_keep_failed(&root, "first").unwrap();
        assert_eq!(keep_failed(&root).as_deref(), Some("first"));
        let tmp = marker.with_file_name("keep-rollback-failed.tmp");
        assert!(!tmp.exists());
        // a blocked temp path leaves the old marker whole
        std::fs::create_dir(&tmp).unwrap();
        let err = mark_keep_failed(&root, "second").unwrap_err();
        assert!(err.contains(&tmp.display().to_string()), "{err}");
        assert_eq!(keep_failed(&root).as_deref(), Some("first"));
        std::fs::remove_dir(&tmp).unwrap();
        mark_keep_failed(&root, "second").unwrap();
        assert_eq!(keep_failed(&root).as_deref(), Some("second"));
        assert!(!tmp.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    fn function_body<'a>(source: &'a str, name: &str) -> &'a str {
        let needle = format!("pub fn {name}(");
        let start = source
            .find(&needle)
            .or_else(|| {
                let needle = format!("fn {name}(");
                source.find(&needle)
            })
            .unwrap_or_else(|| panic!("no fn {name} in the source"));
        let line_start = source[..start].rfind('\n').map_or(0, |i| i + 1);
        let indent = source[line_start..start]
            .chars()
            .take_while(|c| *c == ' ')
            .count();
        let rest = &source[start..];
        let mut pos = 0;
        for line in rest.split_inclusive('\n') {
            if pos > 0 {
                let stripped = line.trim_start();
                let line_indent = line.len() - stripped.len();
                if line_indent <= indent
                    && (stripped.starts_with("fn ")
                        || stripped.starts_with("pub fn ")
                        || stripped.starts_with("pub(crate) fn ")
                        || stripped.starts_with("pub(super) fn ")
                        || stripped.starts_with("pub(in "))
                {
                    return &rest[..pos];
                }
            }
            pos += line.len();
        }
        rest
    }

    #[test]
    fn every_writer_into_a_project_asks_the_keep_failed_guard() {
        let writers: &[(&str, &str)] = &[
            ("ops/write_build/mod.rs", "validate"),
            ("ops/import_build/mod.rs", "run"),
            ("ops/import/mod.rs", "import_in_order"),
            ("ops/export/mod.rs", "export_take"),
            ("ops/export/mod.rs", "export_with_texts"),
            ("ops/write_build/online_restore/mod.rs", "restore"),
            ("ops/write_build/online_restore/code.rs", "write"),
            ("ops/write_build/online_restore/names.rs", "take_write"),
            ("ops/write_build/keep/plan.rs", "build"),
        ];
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for (file, function) in writers {
            let path = src.join(file);
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let body = function_body(&text, function);
            let guard = body.find("refuse_keep_failed_beside").unwrap_or_else(|| {
                panic!("writer {file}::{function} does not ask refuse_keep_failed_beside")
            });
            if let Some(lock) = body.find("WriteLock::system()") {
                assert!(
                    guard > lock,
                    "writer {file}::{function} asks the guard before taking the lock"
                );
            }
        }
    }
}
