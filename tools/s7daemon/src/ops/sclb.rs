//! A sync folder linked to a `.sclb` (`sclb =` in `s7sync.ini`, written by a write from sclbench):
//! the blocks its runs change in STEP 7 are kept in the `.sclb` as edits (SPEC gint C3, C4), so a
//! block has one history and the next `sclbench build` writes the same text.
//!
//! - 1 Disk -> STEP 7: before an item is written, `sclbench edit SCLB BLOCK --from PART --check`
//!   for each of its blocks; a refusal (the text is no source of the block, or it changes what
//!   copied blocks were compiled against) refuses the item, nothing written. After `verified` or
//!   `normalized`, `sclbench edit SCLB BLOCK --from PART --build BUILD --note "s7daemon 1: <base>"`.
//! - 2 STEP 7 -> Disk: an item the base had and STEP 7 changed is kept the same way, its note
//!   `changed in STEP 7 (s7daemon 2: <base>)`. An item new in STEP 7 is not (no edit of a block
//!   the `.sclb` knows), nor the first export of a new copy (no base yet).
//! - Without sclbench.exe, without the `.sclb`, or when sclbench cannot reach it (a locked or
//!   unreadable file), the write goes on unchecked and the edit waits in the queue
//!   `.git/s7sync/sclb-pending.tsv` (its text kept beside it) until `R Record edits in sclbench`
//!   replays it in order; a refusal met in the replay is reported and dropped, not tried again.
//!
//! Which blocks an item is (the README's rule): a file of `Blocks/` is its block; a source is
//! split into its blocks as sclbench's reader splits it (`sclbench_awl::split_source`), each
//! block's part from the end of the block before it (its option line and comments) to its own
//! end; a part names its block by number (`FB 110`) or by symbol, looked up in the program's
//! symbol table; only the parts not as at the last sync (a build writes a batch of blocks into
//! one source). Only FCs, FBs, DBs and UDTs are asked about: sclbench keeps edits of no other
//! kind, and of these it answers itself whether the block is one it builds from a source (a
//! block it copies, or one it does not know, is written as before, with a note).

use super::Report;
pub use crate::desktop::menu::Linked;
pub(super) mod first;
pub(crate) mod library;
use crate::ops::sclbench_exe::lay_out_original_of;
use crate::ops::sclbench_exe::{Sclbench, why};
use crate::sources::resolve_defined_blocks;
use crate::sync::{File, Key, SyncDir, is_source_key, is_symbols_key, split_key};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The queue of edits not recorded yet, under `.git/s7sync/`.
pub const PENDING: &str = "sclb-pending.tsv";
/// The edits this folder recorded, one line each (the header's `edits N`), under `.git/s7sync/`.
pub const KEPT: &str = "sclb-kept.tsv";
/// The parts asked about in the run going on, under `.git/s7sync/`.
const PARTS: &str = "sclb";
/// The texts of the queued edits, under `.git/s7sync/`.
const QUEUED: &str = "sclb-pending";

#[cfg(test)]
thread_local! {
    static KILL_AT: std::cell::RefCell<Option<&'static str>> =
        const { std::cell::RefCell::new(None) };
}

/// Test-only: panic once at the named point (a simulated kill); its tests need a Unix fake sclbench.
#[cfg(all(test, unix))]
pub(crate) fn set_kill_at(point: Option<&'static str>) {
    KILL_AT.with(|k| *k.borrow_mut() = point);
}

#[cfg(test)]
pub(crate) fn kill_at(point: &str) {
    let hit = KILL_AT.with(|k| {
        let mut at = k.borrow_mut();
        if *at == Some(point) {
            at.take();
            true
        } else {
            false
        }
    });
    assert!(!hit, "killed at {point}");
}

#[cfg(not(test))]
pub(crate) fn kill_at(_: &str) {}

/// One block of an item and the text that is its source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub block: String,
    pub text: String,
}

/// The blocks a file of the view is the source of (the rule above); `symbols`: symbol (lower
/// case) -> block of its program.
pub fn parts(k: &str, text: &str, symbols: &BTreeMap<String, String>) -> Vec<Part> {
    if is_symbols_key(k) {
        return Vec::new();
    }
    if !is_source_key(k) {
        let block = split_key(k).1;
        return kept_kind(block)
            .then(|| Part {
                block: block.to_string(),
                text: text.to_string(),
            })
            .into_iter()
            .collect();
    }
    let split = sclbench_awl::split_source(text.as_bytes());
    if split.units.len() <= 1 {
        // one block, or a text sclbench's reader refuses: sclbench says why to the check
        return resolve_defined_blocks(text, symbols)
            .into_iter()
            .take(1)
            .filter(|b| kept_kind(b))
            .map(|block| Part {
                block,
                text: text.to_string(),
            })
            .collect();
    }
    let mut out = Vec::new();
    for (unit, (from, _)) in split.units.iter().zip(&split.gaps) {
        let piece = String::from_utf8_lossy(&text.as_bytes()[*from..unit.byte_end]).into_owned();
        if let Some(block) = resolve_defined_blocks(&piece, symbols).into_iter().next()
            && kept_kind(&block)
        {
            out.push(Part { block, text: piece });
        }
    }
    out
}

/// The parts of `text` whose text is not as in `base` (the same item at the last sync): in a
/// source of many blocks only the blocks changed in it are edits (a source written whole by a
/// build holds every block of a batch).
pub fn changed_parts(
    k: &str,
    text: &str,
    base: Option<&str>,
    symbols: &BTreeMap<String, String>,
) -> Vec<Part> {
    let before = base.map(|b| parts(k, b, symbols)).unwrap_or_default();
    parts(k, text, symbols)
        .into_iter()
        .filter(|p| {
            !before
                .iter()
                .any(|b| b.block == p.block && b.text.trim() == p.text.trim())
        })
        .collect()
}

/// A block of a kind sclbench keeps edits of.
fn kept_kind(block: &str) -> bool {
    ["FC", "FB", "DB", "UDT"].iter().any(|k| {
        block
            .strip_prefix(k)
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// Where an edit comes from: its note in the `.sclb`'s history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// 1 Disk -> STEP 7.
    Disk,
    /// 2 STEP 7 -> Disk.
    Step7,
}

impl Origin {
    fn note(self, base: &str) -> String {
        match self {
            Origin::Disk => format!("s7daemon 1: {base}"),
            Origin::Step7 => format!("changed in STEP 7 (s7daemon 2: {base})"),
        }
    }
}

/// The `.sclb` a folder is linked to and how sclbench is asked about it.
struct Link {
    sclb: PathBuf,
    /// `--build DIR [--proposed]`, when the build folder is one of this `.sclb`.
    build: Vec<String>,
    /// That build folder: the declarations it keeps (`<folder>/decl/`) serve the blocks generated
    /// first where STEP 7's text cannot (a know-how protected IEC function).
    build_dir: Option<PathBuf>,
    /// The project folder and its programs: a block is edited in the folder of the program it
    /// belongs to (`s7p_read`), never by guessing from the block's name.
    project: Option<PathBuf>,
    programs: BTreeMap<String, crate::desktop::selection::ProgramRef>,
    /// Why sclbench cannot be asked now: the edits are queued.
    unreachable: Option<String>,
    exe: Option<PathBuf>,
}

impl Link {
    fn of(sync: &SyncDir) -> Option<Link> {
        let settings = sync.settings();
        let sclb = PathBuf::from(settings.sclb.clone()?);
        let unreachable = reach(sync.sclbench.as_deref(), &sclb);
        let build_dir = (settings.build)
            .map(PathBuf::from)
            .filter(|b| built_from(b, &sclb).is_some());
        let build = (build_dir.as_ref())
            .map(|b| {
                let mut args = vec!["--build".to_string(), b.display().to_string()];
                if built_from(b, &sclb) == Some(true) {
                    args.push("--proposed".into());
                }
                args
            })
            .unwrap_or_default();
        let project =
            (!settings.project.trim().is_empty()).then(|| PathBuf::from(&settings.project));
        Some(Link {
            sclb,
            build,
            build_dir,
            project,
            programs: settings.programs.clone(),
            unreachable,
            exe: sync.sclbench.clone(),
        })
    }

    /// The `.sclb` a queued edit was made for, though the folder may be linked to another since:
    /// its build given only when it is still this link's.
    fn for_queued(link: Option<&Link>, sync: &SyncDir, sclb: &str) -> Link {
        let settings = sync.settings();
        let (build, build_dir) = match link {
            Some(l) if l.sclb == Path::new(sclb) => (l.build.clone(), l.build_dir.clone()),
            _ => (Vec::new(), None),
        };
        let project =
            (!settings.project.trim().is_empty()).then(|| PathBuf::from(&settings.project));
        Link {
            sclb: PathBuf::from(sclb),
            build,
            build_dir,
            project,
            programs: settings.programs,
            unreachable: reach(sync.sclbench.as_deref(), Path::new(sclb)),
            exe: sync.sclbench.clone(),
        }
    }

    fn name(&self) -> String {
        file_name(&self.sclb)
    }

    /// Why sclbench cannot be asked now: the edits are queued.
    fn why_not(&self) -> Option<&str> {
        self.unreachable.as_deref()
    }

    /// The block folder of the program `program`, read from the project's files; none when the
    /// project is unknown or its files do not name one for this program (then sclbench refuses
    /// as before: no guessed folder).
    fn file(&self) -> &Path {
        &self.sclb
    }

    fn folder_for(&self, program: &crate::desktop::selection::ProgramRef) -> Option<String> {
        crate::s7p_read::program_folder(self.project.as_deref()?, Some(program))
    }

    /// The block folder of the program that owns `key` (`plc/...`): the settings' program identity
    /// for the PLC, never the block name.
    fn folder_of_key(&self, key: &str) -> Option<String> {
        let (plc, _) = split_key(key);
        let program = self.programs.get(plc)?;
        self.folder_for(program)
    }

    fn run(&self, args: &[String]) -> Result<crate::ops::sclbench_exe::Ran, String> {
        let exe = self.exe.clone().ok_or("sclbench.exe not found")?;
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        Sclbench { exe }.run(&args)
    }

    fn args(&self, folder: Option<&str>, block: &str, file: &Path) -> Vec<String> {
        let mut args = vec![
            "edit".to_string(),
            self.sclb.display().to_string(),
            block.to_string(),
            "--from".into(),
            file.display().to_string(),
        ];
        if let Some(folder) = folder {
            args.extend(["--folder".into(), folder.to_string()]);
        }
        args.extend(self.build.iter().cloned());
        args
    }

    /// `edit --check`: what sclbench says of the part before it is written. `over`: the
    /// text STEP 7 holds now, when it is the last sync's base too.
    fn check(
        &self,
        folder: Option<&str>,
        block: &str,
        file: &Path,
        over: Option<&Path>,
    ) -> Checked {
        let mut args = self.args(folder, block, file);
        if let Some(over) = over {
            args.extend(["--over".into(), over.display().to_string()]);
        }
        args.extend(["--check".into(), "--json".into()]);
        let ran = match self.run(&args) {
            Ok(ran) => ran,
            Err(e) => return Checked::Unreachable(e),
        };
        let Ok(v) = serde_json::from_str::<Value>(ran.stdout.trim()) else {
            return Checked::Unreachable(why(&ran, "edit --check"));
        };
        if v["ok"].as_bool() == Some(true) {
            let mut needs = Needs::of(block, &v);
            needs.declarations = (self.build_dir.as_ref())
                .zip(v["folder"].as_str())
                .map(|(b, folder)| b.join(folder));
            return Checked::Ok(needs, stale_entries(&v, "already_stale"));
        }
        let reason = v["reason"].as_str().unwrap_or("refused").to_string();
        if v["refused"] == "block" {
            return Checked::NotKept(reason);
        }
        let stale = stale_entries(&v, "stale");
        match stale.is_empty() {
            true => Checked::Refused(reason),
            false => Checked::Refused(format!("{reason}: {}", stale.join("; "))),
        }
    }

    /// `edit --from --note`: the part kept as the block's new version.
    fn keep(&self, folder: Option<&str>, block: &str, file: &Path, note: &str) -> Kept {
        let mut args = self.args(folder, block, file);
        args.extend(["--note".into(), note.into()]);
        let ran = match self.run(&args) {
            Ok(ran) => ran,
            Err(e) => return Kept::Unreachable(e),
        };
        let said = |s: &str| {
            s.lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim()
                .to_string()
        };
        if ran.code == Some(0) {
            let line = said(&ran.stdout);
            // `FOLDER\tBLOCK\tedit #ID kept (...)`, or why nothing was kept
            return match line.split_once("edit #") {
                Some((_, rest)) => Kept::Edit(format!(
                    "#{}",
                    rest.split_whitespace().next().unwrap_or("?")
                )),
                None => Kept::Nothing(line.rsplit('\t').next().unwrap_or("").to_string()),
            };
        }
        let line = said(&ran.stderr);
        if line.contains("nothing to keep") {
            Kept::Nothing("the generated source as it is: nothing to keep".into())
        } else if unreachable_store(&line) {
            Kept::Unreachable(why(&ran, "edit"))
        } else {
            Kept::Refused(line.strip_prefix("error: ").unwrap_or(&line).to_string())
        }
    }
}

/// One block the linked `.sclb` keeps as the original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeepRow {
    pub folder: String,
    pub block: String,
}

/// What the linked `.sclb` says it keeps as originals, or why it could not be asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedKeeps {
    pub sclb: String,
    pub blocks: Vec<KeepRow>,
    pub why_not: Option<String>,
}

impl LinkedKeeps {
    /// The refusal before a take of `block` whose original is kept, naming the `.sclb`.
    pub fn refusal(&self, folder: Option<&str>, block: &str) -> Option<String> {
        let kept = self.blocks.iter().find(|k| {
            k.block.eq_ignore_ascii_case(block)
                && folder.is_none_or(|f| k.folder.eq_ignore_ascii_case(f))
        })?;
        Some(format!(
            "{} is kept as the original in {}: use the restored source again (withdraw) first",
            kept.block, self.sclb
        ))
    }

    /// A confirmation line when a linked `.sclb` could not be asked whether it keeps `block`.
    pub fn unknown_warning(&self, block: &str) -> Option<String> {
        self.why_not.as_ref().map(|why| {
            format!(
                "{block}: could not ask {} whether its original is kept ({why}); not checked",
                self.sclb
            )
        })
    }
}

/// Asks the `.sclb` linked to `sync` for its kept originals (`keep-original list --json`).
/// `None` when the folder is not linked; `why_not` says why a linked `.sclb` could not answer.
pub fn linked_keeps(sync: &SyncDir) -> Option<LinkedKeeps> {
    let link = Link::of(sync)?;
    let name = link.name();
    let unknown = |why: String| LinkedKeeps {
        sclb: name.clone(),
        blocks: Vec::new(),
        why_not: Some(why),
    };
    if let Some(why) = link.why_not() {
        return Some(unknown(why.to_string()));
    }
    let args = vec![
        "keep-original".to_string(),
        "list".to_string(),
        link.file().display().to_string(),
        "--json".into(),
    ];
    let ran = match link.run(&args) {
        Ok(ran) => ran,
        Err(e) => return Some(unknown(e)),
    };
    if ran.code != Some(0) {
        return Some(unknown(why(&ran, "keep-original list")));
    }
    let Ok(v) = serde_json::from_str::<Value>(ran.stdout.trim()) else {
        return Some(unknown(format!(
            "sclbench keep-original list gave unreadable JSON: {}",
            ran.stdout.trim()
        )));
    };
    let Some(list) = v["blocks"].as_array() else {
        return Some(unknown(
            "sclbench keep-original list gave no blocks list".into(),
        ));
    };
    let blocks = list
        .iter()
        .filter_map(|row| {
            Some(KeepRow {
                folder: row["folder"].as_str()?.to_string(),
                block: row["block"].as_str()?.to_string(),
            })
        })
        .collect();
    Some(LinkedKeeps {
        sclb: name,
        blocks,
        why_not: None,
    })
}

/// Why sclbench cannot be asked about `sclb` now.
fn reach(exe: Option<&Path>, sclb: &Path) -> Option<String> {
    match (exe, sclb.is_file()) {
        (None, _) => Some("sclbench.exe not found (sclbench in s7daemon.ini)".to_string()),
        (_, false) => Some(format!("{} not found", sclb.display())),
        _ => None,
    }
}

/// What the `.sclb` says the changed blocks of an item need before they compile: the copied
/// blocks without declaration (an upload's) that a patch would compile first from STEP 7's
/// generated source and put back from the original after (`edit --check`'s `generate_first`),
/// in an order they compile, and the instance DBs that go back with them (`with_them`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Needs {
    /// The changed blocks that need something generated.
    pub blocks: Vec<String>,
    pub generate_first: Vec<String>,
    pub with_them: Vec<String>,
    /// The build's program folder whose `decl/` holds the declarations of the blocks it
    /// regenerates (`ops::import_build::generated::Decl`), when the folder's build is this
    /// `.sclb`'s.
    pub declarations: Option<PathBuf>,
}

impl Needs {
    pub fn is_empty(&self) -> bool {
        self.generate_first.is_empty()
    }

    fn of(block: &str, v: &Value) -> Needs {
        let list = |key: &str| -> Vec<String> {
            (v[key].as_array().into_iter().flatten())
                .filter_map(|b| b.as_str().map(str::to_owned))
                .collect()
        };
        let generate_first = list("generate_first");
        Needs {
            blocks: (!generate_first.is_empty())
                .then(|| block.to_owned())
                .into_iter()
                .collect(),
            generate_first,
            with_them: list("with_them"),
            declarations: None,
        }
    }

    /// `more` added, each list keeping its order: a block already there stays, a new one goes
    /// before the first block after it in `more` that is there (an FB after the FBs it holds, as
    /// each block's list has them).
    pub(crate) fn add(&mut self, more: Needs) {
        merge(&mut self.blocks, more.blocks);
        merge(&mut self.generate_first, more.generate_first);
        merge(&mut self.with_them, more.with_them);
        self.declarations = self.declarations.take().or(more.declarations);
    }
}

fn merge(into: &mut Vec<String>, list: Vec<String>) {
    for (i, block) in list.iter().enumerate() {
        if into.contains(block) {
            continue;
        }
        let at = (list[i + 1..].iter())
            .find_map(|later| into.iter().position(|b| b == later))
            .unwrap_or(into.len());
        into.insert(at, block.clone());
    }
}

/// The stale entries of `edit --check`'s JSON list `key`, each said as
/// `FB1 (copied DB1 compiled against ...)`, the first three.
fn stale_entries(v: &Value, key: &str) -> Vec<String> {
    (v[key].as_array().into_iter().flatten())
        .take(3)
        .map(|s| {
            let copied: Vec<&str> = (s["copied"].as_array().into_iter().flatten())
                .filter_map(Value::as_str)
                .collect();
            format!(
                "{} (copied {} compiled against {})",
                s["block"].as_str().unwrap_or("?"),
                copied.join(", "),
                s["against"].as_str().unwrap_or("?")
            )
        })
        .collect()
}

/// What `edit --check` said.
enum Checked {
    /// The check passed, and maybe what is stale already in STEP 7.
    Ok(Needs, Vec<String>),
    /// No edit of the `.sclb`: a block it copies or does not know; written as before.
    NotKept(String),
    Refused(String),
    Unreachable(String),
}

/// What `edit --from` did.
enum Kept {
    /// `#ID`.
    Edit(String),
    /// The `.sclb` has the text already.
    Nothing(String),
    Refused(String),
    Unreachable(String),
}

/// sclbench's message for a `.sclb` it could not open or write (queued, asked again later), not
/// a refusal of the text.
fn unreachable_store(line: &str) -> bool {
    let line = line.to_ascii_lowercase();
    [
        "locked",
        "busy",
        "unable to open",
        "os error",
        "no such file",
        "access is denied",
    ]
    .iter()
    .any(|w| line.contains(w))
}

/// `Some(proposed)` when `build` holds a build of `sclb` (its `.sclbench/build.toml` names it).
fn built_from(build: &Path, sclb: &Path) -> Option<bool> {
    let text = std::fs::read_to_string(build.join(".sclbench").join("build.toml")).ok()?;
    let value = |key: &str| {
        text.lines()
            .take_while(|l| l.trim() != "[files]")
            .find_map(|l| l.strip_prefix(key)?.trim_start().strip_prefix("= "))
            .map(|v| unquote(v.trim()))
    };
    let project = value("project")?;
    let same = match (std::fs::canonicalize(&project), std::fs::canonicalize(sclb)) {
        (Ok(a), Ok(b)) => a == b,
        _ => Path::new(&project) == sclb,
    };
    same.then(|| value("proposed").is_some_and(|v| v == "true"))
}

/// A TOML basic string as `build` writes it (Rust's `{:?}`): quotes off, `\\` and `\"` undone.
fn unquote(v: &str) -> String {
    let inner = v
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(v);
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, true) => out.extend(chars.next()),
            (c, false) => out.push(c),
        }
    }
    out
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// One edit put in the queue before the base moved, still to be recorded or left for
/// `R Record edits in sclbench`.
struct StagedEdit {
    queued: Queued,
    part: Part,
}

/// The run's edits: asked about before the writes, recorded after the base moved.
pub struct Edits {
    link: Option<Link>,
    keep: bool,
    /// The parts of items about to be written, by item.
    asked: BTreeMap<Key, Vec<Part>>,
    /// What the changed blocks of an item need generated first, by item.
    needs: BTreeMap<Key, Needs>,
    /// What the check said of an item that is not an edit, for its line in the report.
    notes: BTreeMap<Key, Vec<String>>,
    /// The parts of items written, in their order.
    done: Vec<(Key, Part, Origin)>,
    /// The queue entries this run put in before moving the base.
    queued: Vec<StagedEdit>,
}

impl Edits {
    /// The run's edits of `sync`: nothing to do unless it is linked to a `.sclb`.
    pub fn of(sync: &SyncDir) -> Edits {
        Edits {
            link: Link::of(sync),
            keep: true,
            ..Edits::none()
        }
    }

    /// Linked to `sync`'s `.sclb` (for `original` lookup) without checking or recording edits:
    /// a write of a build (`write_build`, `patch.txt`) writes the `.sclb`'s own text.
    pub fn no_edits(sync: &SyncDir) -> Edits {
        Edits {
            link: Link::of(sync),
            keep: false,
            ..Edits::none()
        }
    }

    /// No edits and no `.sclb` link.
    pub fn none() -> Edits {
        Edits {
            link: None,
            keep: false,
            asked: BTreeMap::new(),
            needs: BTreeMap::new(),
            notes: BTreeMap::new(),
            done: Vec::new(),
            queued: Vec::new(),
        }
    }

    /// Before item `k` is written into STEP 7 (1): why the `.sclb` refuses it, then nothing is
    /// written.
    pub fn refusal(
        &mut self,
        sync: &SyncDir,
        k: &str,
        disk: &File,
        base: Option<&File>,
        step7: Option<&File>,
        symbols: &BTreeMap<String, String>,
    ) -> Option<String> {
        if !self.keep {
            return None;
        }
        let link = self.link.as_ref()?;
        let parts = changed_parts(k, &disk.text, base.map(|b| b.text.as_str()), symbols);
        if parts.is_empty() {
            return None;
        }
        let (mut asked, mut notes) = (Vec::new(), Vec::new());
        let mut needs = Needs::default();
        let folder = link.folder_of_key(k);
        for part in parts {
            if link.why_not().is_some() {
                asked.push(part);
                continue;
            }
            let file = match write_part(sync, &part) {
                Ok(file) => file,
                Err(e) => {
                    notes.push(format!("{} not asked: {e}", part.block));
                    continue;
                }
            };
            // The daemon's CURRENT for a DB: the last sync's text of the block, given only
            // when STEP 7 still holds that base (State::Disk: step7 == base in
            // `ops::import::classify`); a conflict or pending STEP 7 change gets no --over and
            // today's refusal.
            let over = match (base, step7) {
                (Some(b), Some(s)) if b.text == s.text => self::parts(k, &b.text, symbols)
                    .into_iter()
                    .find(|p| p.block.eq_ignore_ascii_case(&part.block))
                    .and_then(|p| write_over(sync, &p).ok()),
                _ => None,
            };
            match link.check(folder.as_deref(), &part.block, &file, over.as_deref()) {
                Checked::Ok(more, already) => {
                    needs.add(more);
                    if !already.is_empty() {
                        notes.push(format!(
                            "{}: layout equal to STEP 7's text; already stale there: {}",
                            part.block,
                            already.join("; ")
                        ));
                    }
                    asked.push(part);
                }
                Checked::NotKept(why) => notes.push(format!(
                    "{} is no edit of {}: {why}",
                    part.block,
                    link.name()
                )),
                Checked::Refused(why) => {
                    return Some(format!(
                        "{} refuses it as {}'s source: {why}; nothing written",
                        link.name(),
                        part.block
                    ));
                }
                // sclbench could not answer: written unchecked, the edit queued
                Checked::Unreachable(why) => {
                    notes.push(format!("{} not checked: {why}", part.block));
                    asked.push(part);
                }
            }
        }
        self.asked.insert(k.to_string(), asked);
        self.needs.insert(k.to_string(), needs);
        if !notes.is_empty() {
            self.notes.insert(k.to_string(), notes);
        }
        None
    }

    /// What the item `k` about to be written needs generated first, as [`Edits::refusal`] was
    /// told (nothing for an unlinked folder or one sclbench could not be asked).
    pub fn needs(&self, k: &str) -> Needs {
        self.needs.get(k).cloned().unwrap_or_default()
    }

    /// What caller parts of another source need generated first: the declaration-less blocks
    /// they name, asked of sclbench as the item's own changed blocks are (nothing for an
    /// unlinked folder or one sclbench could not be asked).
    pub fn caller_needs(
        &self,
        sync: &SyncDir,
        program: &crate::desktop::selection::ProgramRef,
        parts: &[(String, String)],
    ) -> Needs {
        let Some(link) = &self.link else {
            return Needs::default();
        };
        if link.why_not().is_some() {
            return Needs::default();
        }
        let folder = link.folder_for(program);
        let mut needs = Needs::default();
        for (block, text) in parts {
            let part = Part {
                block: block.clone(),
                text: text.clone(),
            };
            let Ok(file) = write_part(sync, &part) else {
                continue;
            };
            if let Checked::Ok(more, _) = link.check(folder.as_deref(), block, &file, None) {
                needs.add(more);
            }
        }
        needs
    }

    /// The `.sclb`'s original project, laid out where blocks go back from (shared with a write
    /// of a build, kept once laid out), or why there is none here.
    pub fn original(&self, sync: &SyncDir) -> Result<PathBuf, String> {
        let link = self
            .link
            .as_ref()
            .ok_or("the folder is linked to no .sclb")?;
        if let Some(why) = link.why_not() {
            return Err(why.to_string());
        }
        let exe = link.exe.clone().ok_or("sclbench.exe not found")?;
        let dir = sync.original_dir(&link.sclb);
        let cli = Sclbench { exe };
        lay_out_original_of(
            &mut |sclb, to| {
                let (a, b) = (sclb.to_string_lossy(), to.to_string_lossy());
                let ran = cli.run(&["project", "restore", &a, &b, "--json"])?;
                match ran.code {
                    Some(0) => Ok(()),
                    _ => Err(format!("sclbench project restore: {}", ran.stderr.trim())),
                }
            },
            &link.sclb,
            &dir,
            true,
        )
        .map_err(|why| format!("the original could not be laid out: {why}"))
    }

    /// After item `k`'s write (1): its parts are recorded when STEP 7 gave its text back.
    pub fn written(&mut self, r: &Report, k: &str) {
        let Some(parts) = self.asked.remove(k) else {
            return;
        };
        let item = r.items.iter().rev().find(|i| i.key == k);
        if item.is_some_and(|i| matches!(i.outcome, "verified" | "normalized")) {
            self.done
                .extend(parts.into_iter().map(|p| (k.to_string(), p, Origin::Disk)));
        }
    }

    /// Item `k` changed in STEP 7 since the base and brought to disk (2).
    pub fn from_step7(
        &mut self,
        k: &str,
        step7: Option<&File>,
        base: Option<&File>,
        symbols: &BTreeMap<String, String>,
    ) {
        self.from_step7_block(k, step7, base, symbols, None);
    }

    /// [`Edits::from_step7`] limited to one block when a take updates only that block in a
    /// source of several blocks: no edit of another block is recorded from this take.
    pub fn from_step7_block(
        &mut self,
        k: &str,
        step7: Option<&File>,
        base: Option<&File>,
        symbols: &BTreeMap<String, String>,
        only_block: Option<&str>,
    ) {
        let only = only_block.map(|b| vec![b.to_string()]);
        self.step7_limited(k, step7, base, symbols, only.as_deref());
    }

    /// [`Edits::from_step7`] limited to the members a group update replaced.
    pub fn record_step7_blocks(
        &mut self,
        k: &str,
        step7: Option<&File>,
        base: Option<&File>,
        symbols: &BTreeMap<String, String>,
        only_blocks: &[String],
    ) {
        self.step7_limited(k, step7, base, symbols, Some(only_blocks));
    }

    fn step7_limited(
        &mut self,
        k: &str,
        step7: Option<&File>,
        base: Option<&File>,
        symbols: &BTreeMap<String, String>,
        only: Option<&[String]>,
    ) {
        if !self.keep {
            return;
        }
        let (Some(_), Some(s), Some(_)) = (&self.link, step7, base) else {
            return;
        };
        for part in changed_parts(k, &s.text, base.map(|b| b.text.as_str()), symbols) {
            if only.is_some_and(|list| !list.iter().any(|b| part.block.eq_ignore_ascii_case(b))) {
                continue;
            }
            self.done.push((k.to_string(), part, Origin::Step7));
        }
    }

    /// Puts every part written this run into the queue of the linked `.sclb` BEFORE the base
    /// moves: a kill between the base and recording loses nothing. If the queue cannot be
    /// written, the caller stops and the base is left unmoved.
    pub fn queue_before_base(&mut self, sync: &SyncDir, base: &str) -> Result<(), String> {
        if !self.keep {
            return Ok(());
        }
        let Some(link) = &self.link else {
            return Ok(());
        };
        if self.done.is_empty() {
            return Ok(());
        }
        let name = link.name();
        let cannot =
            |e: String| format!("could not queue edits for {name}: {e}; the base was not moved");
        let mut queue = read_queue_checked(&sync.root).map_err(&cannot)?;
        let dir = sync.scratch(QUEUED);
        std::fs::create_dir_all(&dir).map_err(|e| cannot(format!("{}: {e}", dir.display())))?;
        let done = std::mem::take(&mut self.done);
        let mut written = Vec::new();
        let mut staged = Vec::with_capacity(done.len());
        for (k, part, from) in done {
            let file = format!(
                "{}-{}.{}",
                crate::util::unique(),
                part.block,
                extension(&part)
            );
            let path = dir.join(&file);
            if let Err(e) = std::fs::write(&path, crate::blocks::to_crlf(&part.text)) {
                for p in &written {
                    let _ = std::fs::remove_file(p);
                }
                return Err(cannot(format!("{}: {e}", path.display())));
            }
            written.push(path);
            let queued = Queued {
                at: crate::util::stamp(),
                sclb: link.file().display().to_string(),
                key: k,
                block: part.block.clone(),
                file,
                note: from.note(base),
            };
            queue.push(queued.clone());
            staged.push(StagedEdit { queued, part });
        }
        if let Err(e) = write_queue(&sync.root, &queue) {
            for p in &written {
                let _ = std::fs::remove_file(p);
            }
            return Err(cannot(e));
        }
        self.queued = staged;
        kill_at("after queue");
        Ok(())
    }

    /// After the base moved: each part written kept in the `.sclb` (or queued), said in its
    /// item's line; the base's commit names where it came from.
    pub fn record(self, sync: &SyncDir, r: &mut Report) {
        if !self.keep {
            return;
        }
        let Some(link) = &self.link else { return };
        for (k, notes) in &self.notes {
            append(r, k, &notes.join("; "));
        }
        if self.queued.is_empty() {
            return;
        }
        let mut queue = match read_queue_checked(&sync.root) {
            Ok(q) => q,
            Err(e) => {
                r.problems.push(e);
                return;
            }
        };
        let mut left = 0;
        let mut stuck: BTreeMap<String, String> = BTreeMap::new();
        let total = self.queued.len();
        for (n, staged) in self.queued.into_iter().enumerate() {
            let mine = staged.queued;
            let Some(index) = queue.iter().position(|q| {
                q.file == mine.file
                    && q.key == mine.key
                    && q.block == mine.block
                    && q.sclb == mine.sclb
            }) else {
                continue;
            };
            let folder = link.folder_of_key(&mine.key);
            let behind = queue[..index].iter().any(|q| q.sclb == mine.sclb);
            let why_prior = link
                .why_not()
                .map(str::to_string)
                .or_else(|| stuck.get(&mine.sclb).cloned())
                .or_else(|| behind.then(|| "edits before it wait in the queue".to_string()));
            let queued_file = sync.scratch(QUEUED).join(&mine.file);
            let kept = match why_prior {
                Some(why) => Err(why),
                None => match write_part(sync, &staged.part) {
                    Err(e) => Err(e),
                    Ok(file) => Ok(link.keep(folder.as_deref(), &mine.block, &file, &mine.note)),
                },
            };
            let line = match kept {
                Ok(Kept::Edit(id)) => {
                    log_kept(sync, &link.sclb, &mine.block, &id, &mine.note);
                    let line = format!("kept as edit {id} of {} in {}", mine.block, link.name());
                    kill_at("after recorded");
                    if !take_out(sync, &mut queue, index, &queued_file, r) {
                        left += 1;
                    }
                    line
                }
                Ok(Kept::Nothing(why)) => {
                    let line = format!("{} in {}: {why}", mine.block, link.name());
                    if !take_out(sync, &mut queue, index, &queued_file, r) {
                        left += 1;
                    }
                    line
                }
                Ok(Kept::Refused(why)) => {
                    let line = format!("{} not kept in {}: {why}", mine.block, link.name());
                    r.problems.push(format!("{}: {line}", mine.key));
                    if !take_out(sync, &mut queue, index, &queued_file, r) {
                        left += 1;
                    }
                    line
                }
                Ok(Kept::Unreachable(_)) => unreachable!("taken as Err below"),
                Err(why) => {
                    left += 1;
                    stuck
                        .entry(mine.sclb.clone())
                        .or_insert_with(|| why.clone());
                    format!("{} queued for {}: {why}", mine.block, link.name())
                }
            };
            append(r, &mine.key, &line);
            if n + 1 < total {
                kill_at("between records");
            }
        }
        if left > 0 {
            let n = pending(&sync.root);
            r.problems.push(format!(
                "sclbench: {n} edit(s) not recorded in {}: R Record edits in sclbench, once it is reachable",
                link.name()
            ));
        }
    }
}

/// Takes one queue entry out once sclbench has it (or refused it); on a queue write failure
/// it stays for the next run, where an already recorded equal text keeps nothing.
fn take_out(
    sync: &SyncDir,
    queue: &mut Vec<Queued>,
    index: usize,
    file: &Path,
    r: &mut Report,
) -> bool {
    let entry = queue.remove(index);
    match write_queue(&sync.root, queue) {
        Ok(()) => {
            let _ = std::fs::remove_file(file);
            true
        }
        Err(e) => {
            queue.insert(index, entry);
            r.problems.push(format!("queue could not be updated: {e}"));
            false
        }
    }
}

/// `note` added to the line of item `k`.
fn append(r: &mut Report, k: &str, note: &str) {
    if let Some(item) = r.items.iter_mut().rev().find(|i| i.key == k) {
        if item.note.is_empty() {
            item.note = note.to_string();
        } else {
            item.note = format!("{}; {note}", item.note);
        }
    }
}

/// The part's text in a file of its own (`.git/s7sync/sclb/BLOCK.scl`), for `--from`: UTF-8
/// with CRLF, as the sync folder's files.
fn write_part(sync: &SyncDir, part: &Part) -> Result<PathBuf, String> {
    let dir = sync.scratch(PARTS);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let file = dir.join(format!("{}.{}", part.block, extension(part)));
    std::fs::write(&file, crate::blocks::to_crlf(&part.text))
        .map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(file)
}

/// The CURRENT text of `--over` for the part's block, in a file of its own
/// (`.git/s7sync/sclb/BLOCK.current.scl`), so it does not collide with `--from`.
fn write_over(sync: &SyncDir, part: &Part) -> Result<PathBuf, String> {
    let dir = sync.scratch(PARTS);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let file = dir.join(format!("{}.current.{}", part.block, extension(part)));
    std::fs::write(&file, crate::blocks::to_crlf(&part.text))
        .map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(file)
}

/// `scl` or `awl`, as the text reads (sclbench reads either by its content).
fn extension(part: &Part) -> &'static str {
    crate::sources::SourceKind::infer_from_text(&part.text).extension()
}

/// One line of the queue: `at, sclb, key, block, file, note`, tab separated.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Queued {
    at: String,
    sclb: String,
    key: String,
    block: String,
    file: String,
    note: String,
}

impl Queued {
    fn line(&self) -> String {
        let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        [
            &self.at,
            &self.sclb,
            &self.key,
            &self.block,
            &self.file,
            &self.note,
        ]
        .map(|s| clean(s))
        .join("\t")
    }

    fn parse(line: &str) -> Option<Queued> {
        let mut f = line.split('\t').map(str::to_string);
        Some(Queued {
            at: f.next()?,
            sclb: f.next()?,
            key: f.next()?,
            block: f.next()?,
            file: f.next()?,
            note: f.next().unwrap_or_default(),
        })
    }
}

fn queue_file(root: &Path) -> PathBuf {
    root.join(".git").join("s7sync").join(PENDING)
}

fn read_queue_checked(root: &Path) -> Result<Vec<Queued>, String> {
    let path = queue_file(root);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    Ok(text.lines().filter_map(Queued::parse).collect())
}

fn read_queue(root: &Path) -> Vec<Queued> {
    read_queue_checked(root).unwrap_or_default()
}

fn write_queue(root: &Path, queue: &[Queued]) -> Result<(), String> {
    let path = queue_file(root);
    if queue.is_empty() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("{}: {e}", path.display()))
            }
            _ => Ok(()),
        };
    }
    let text: String = queue.iter().map(|q| q.line() + "\n").collect();
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// How many edits wait in the queue of the sync folder `root`.
pub fn pending(root: &Path) -> usize {
    read_queue(root).len()
}

/// A kept edit appended to the folder's record (`at, sclb, block, edit, note`).
fn log_kept(sync: &SyncDir, sclb: &Path, block: &str, id: &str, note: &str) {
    use std::io::Write as _;
    let path = sync.scratch(KEPT);
    let line = format!(
        "{}\t{}\t{block}\t{id}\t{note}\n",
        crate::util::stamp(),
        sclb.display()
    );
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = f.write_all(line.as_bytes());
    }
}

/// R Record edits in sclbench: the queue replayed in order. A recorded edit and a refused one
/// leave it (the refusal reported); one sclbench still cannot reach stays, as do those after it
/// for the same `.sclb` (not asked: a block's edits keep their order).
pub fn record_pending(sync: &SyncDir, project: &crate::desktop::title::ProjectRef) -> Report {
    let mut r = Report::new("record", project, sync);
    let current = Link::of(sync);
    let mut left = Vec::new();
    let mut stuck: BTreeMap<String, String> = BTreeMap::new();
    for q in read_queue(&sync.root) {
        let link = Link::for_queued(current.as_ref(), sync, &q.sclb);
        let file = sync.scratch(QUEUED).join(&q.file);
        let kept = match link.why_not().or(stuck.get(&q.sclb).map(String::as_str)) {
            Some(why) => Kept::Unreachable(why.to_string()),
            None if !file.is_file() => Kept::Refused(format!("{} is gone", file.display())),
            None => link.keep(
                link.folder_of_key(&q.key).as_deref(),
                &q.block,
                &file,
                &q.note,
            ),
        };
        match kept {
            Kept::Edit(id) => {
                log_kept(sync, &link.sclb, &q.block, &id, &q.note);
                r.item(
                    &q.key,
                    "recorded",
                    format!(
                        "kept as edit {id} of {} in {} ({})",
                        q.block,
                        link.name(),
                        q.note
                    ),
                );
                let _ = std::fs::remove_file(&file);
            }
            Kept::Nothing(why) => {
                r.item(&q.key, "recorded", format!("{}: {why}", q.block));
                let _ = std::fs::remove_file(&file);
            }
            Kept::Refused(why) => {
                r.item(
                    &q.key,
                    "refused",
                    format!(
                        "{} not kept in {}: {why}; taken off the queue",
                        q.block,
                        link.name()
                    ),
                );
                let _ = std::fs::remove_file(&file);
            }
            Kept::Unreachable(why) => {
                r.item(&q.key, "queued", format!("{}: {why}", q.block));
                stuck.entry(q.sclb.clone()).or_insert(why);
                left.push(q);
            }
        }
    }
    if let Err(e) = write_queue(&sync.root, &left) {
        r.problems.push(e);
    }
    r.ok = r.count("refused") == 0 && left.is_empty();
    r.summary = if r.items.is_empty() {
        "no edits waiting".into()
    } else {
        r.tally()
    };
    r
}

/// The link of the sync folder `dir` for the window: none when it is not linked. `disk`: the
/// view's files, `base`: the last sync's, `changed`: the keys changed since.
pub fn linked(
    dir: &Path,
    disk: &BTreeMap<Key, File>,
    base: &BTreeMap<Key, File>,
    changed: &[&Key],
) -> Option<Linked> {
    let settings = crate::sync::Settings::parse(
        &std::fs::read_to_string(dir.join(crate::sync::SETTINGS)).ok()?,
    );
    let sclb = PathBuf::from(settings.sclb?);
    let edits = std::fs::read_to_string(dir.join(".git").join("s7sync").join(KEPT))
        .map_or(0, |t| t.lines().filter(|l| !l.trim().is_empty()).count());
    let built = settings.build.and_then(|b| {
        let t = std::fs::metadata(Path::new(&b).join(".sclbench").join("build.toml"))
            .ok()?
            .modified()
            .ok()?;
        Some(when(chrono::DateTime::<chrono::Local>::from(t)))
    });
    let symbols = disk_symbols(disk);
    let mut blocks = Vec::new();
    for (k, f) in changed.iter().filter_map(|k| disk.get_key_value(*k)) {
        let plc = split_key(k).0;
        let empty = BTreeMap::new();
        let before = base.get(k).map(|b| b.text.as_str());
        for p in changed_parts(k, &f.text, before, symbols.get(plc).unwrap_or(&empty)) {
            if !blocks.contains(&p.block) {
                blocks.push(p.block);
            }
        }
    }
    Some(Linked {
        sclb: file_name(&sclb),
        edits,
        built,
        pending: pending(dir),
        blocks,
    })
}

/// `14:02` today, `12-09 14:02` before.
fn when(t: chrono::DateTime<chrono::Local>) -> String {
    match t.date_naive() == chrono::Local::now().date_naive() {
        true => t.format("%H:%M").to_string(),
        false => t.format("%m-%d %H:%M").to_string(),
    }
}

/// Symbol (lower case) -> block per program, from the symbol tables among `files`.
fn disk_symbols(files: &BTreeMap<Key, File>) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut out: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for (k, f) in files.iter().filter(|(k, _)| is_symbols_key(k)) {
        for row in crate::symbols::parse(&f.text).unwrap_or_default() {
            let address: String = row.address.split_whitespace().collect();
            if let Some(block) = crate::blocks::parse_any_block(&address) {
                (out.entry(split_key(k).0.to_string()).or_default())
                    .insert(row.name.to_ascii_lowercase(), block);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
