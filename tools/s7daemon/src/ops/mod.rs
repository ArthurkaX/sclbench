//! The sync's commands, shared by the menu and the command line: 2 STEP 7 → Disk (`export`),
//! 1 Disk → STEP 7 (`import`), 3 Compare, status (disk against the base, without STEP 7) and
//! commit. Disk, STEP 7 and the base are compared item by block/source; which side changed since
//! the base decides what goes where, and an item changed on both sides is a conflict the
//! [`Resolver`] decides.

use crate::blocks::{self, encode_cp1252, normalize, sort_key, to_crlf};
use crate::desktop::selection::ProgramRef;
use crate::desktop::title::ProjectRef;
use crate::progress::{self, Phase};
use crate::s7p_read::ProjectSnap;
use crate::sources::{
    BlockDecl, SourceKind, defined_blocks, resolve_defined_blocks, source_file_name,
};
use crate::step7::{
    CompileError, Generated, Step7, Wanted, WantedKind, clear_compile_output, read_compile_errors,
    source_name,
};
use crate::sync::{
    self, BaseState, File, Key, SyncDir, assign_plcs, is_block_key, is_source_key, is_symbols_key,
    key, source_key, source_name_of_key, source_view_path, split_key, symbols_key,
    symbols_view_path, view_path,
};
use crate::util::json_str;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Disk,
    Step7,
    Skip,
}

/// Decision when `import` meets a block defined by multiple sources and `s7sync.ini` names no owner yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnerDecision {
    /// Save this source as the owner in `s7sync.ini` for future imports.
    Use(String),
    /// Refuse this import without saving an owner.
    Skip,
}

pub trait Resolver {
    /// Every item of a run both sides changed since the base, asked once before anything is
    /// written (`action`: `import` or `export`); one answer per conflict, in their order.
    fn resolve(&mut self, action: &str, conflicts: &[Conflict]) -> Vec<Resolution>;

    /// Asks which source owns `block` when no `owner` is stored in `s7sync.ini`.
    fn choose_owner(
        &mut self,
        _plc: &str,
        _block: &str,
        _source: &str,
        _others: &[String],
    ) -> OwnerDecision {
        OwnerDecision::Skip
    }
}

/// The same answer for every conflict (the command line's `--resolve`).
pub struct Always(pub Resolution);

impl Resolver for Always {
    fn resolve(&mut self, _: &str, conflicts: &[Conflict]) -> Vec<Resolution> {
        vec![self.0; conflicts.len()]
    }
}

/// Whether a block or source may be written into STEP 7 now: not while SIMATIC Manager shows a
/// modal dialog, not while an editor has it (or a block it defines) open.
pub trait Guard {
    fn check(&self, block: &str) -> Result<(), String>;
    fn check_source(&self, _name: &str, defined_blocks: &[String]) -> Result<(), String> {
        for b in defined_blocks {
            self.check(b)?;
        }
        Ok(())
    }
    /// Whether a symbol table may be imported now: not while a dialog is open or the Symbol
    /// Editor has a table open.
    fn check_symbols(&self) -> Result<(), String> {
        self.check("")
    }
}

/// No checks (tests, hosts without windows).
pub struct NoGuard;

impl Guard for NoGuard {
    fn check(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub key: Key,
    pub outcome: &'static str,
    pub note: String,
    pub errors: Vec<CompileError>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub action: &'static str,
    pub ok: bool,
    pub summary: String,
    pub project: String,
    pub sync: String,
    pub items: Vec<Item>,
    pub problems: Vec<String>,
    /// Problems that mean the files or the project could not be read (not the normal notes
    /// about uncompiled sources or a block defined by two sources).
    pub read_problems: Vec<String>,
    /// More facts: `branch`, `base`, `step7_view`, `commit`, `from_source`.
    pub facts: Vec<(&'static str, String)>,
}

impl Report {
    fn new(action: &'static str, project: &ProjectRef, sync: &SyncDir) -> Report {
        Report {
            action,
            ok: true,
            project: project.path.clone().unwrap_or_else(|| project.name.clone()),
            sync: sync.root.display().to_string(),
            ..Default::default()
        }
    }

    fn item(&mut self, key: &str, outcome: &'static str, note: impl Into<String>) {
        self.items.push(Item {
            key: key.to_string(),
            outcome,
            note: note.into(),
            errors: Vec::new(),
        });
    }

    fn item_with_errors(
        &mut self,
        key: &str,
        outcome: &'static str,
        note: impl Into<String>,
        errors: Vec<CompileError>,
    ) {
        self.items.push(Item {
            key: key.to_string(),
            outcome,
            note: note.into(),
            errors,
        });
    }

    pub fn count(&self, outcome: &str) -> usize {
        self.items.iter().filter(|i| i.outcome == outcome).count()
    }

    /// The one-line reason a failed run gives in its notification and the quick window: the
    /// source and the first compile error (`fc100: line 1: …`, cut at the end when long), else
    /// the first failing item's name and note, else the first problem, else the summary.
    pub fn failure_brief(&self) -> String {
        const BRIEF_CHARS: usize = 120;
        let one_line = |text: &str| {
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut chars = text.chars();
            let cut: String = chars.by_ref().take(BRIEF_CHARS - 1).collect();
            if chars.next().is_some() {
                format!("{cut}…")
            } else {
                cut
            }
        };
        let name = |key: &str| {
            source_name_of_key(key)
                .or_else(|| split_key(key).1.is_empty().then_some(key))
                .unwrap_or(split_key(key).1)
                .to_string()
        };
        if let Some((item, error)) = self
            .items
            .iter()
            .find_map(|i| i.errors.first().map(|e| (i, e)))
        {
            let at = match error.line {
                Some(line) => format!("{}: line {line}: {}", name(&item.key), error.message),
                None => format!("{}: {}", name(&item.key), error.message),
            };
            return one_line(&at);
        }
        if let Some(item) = self
            .items
            .iter()
            .filter(|i| {
                matches!(
                    i.outcome,
                    "not-written" | "not-removed" | "refused" | "conflict" | "error"
                )
            })
            .find(|i| !i.note.trim().is_empty())
        {
            return one_line(&format!("{}: {}", name(&item.key), item.note));
        }
        if let Some(problem) = self.problems.first() {
            return one_line(problem);
        }
        one_line(&self.summary)
    }

    /// JSON `ok` and CLI exit code share one rule: no errors, refusals, conflicts, `not-written`
    /// or `not-removed`.
    fn compute_ok(&self) -> bool {
        self.count("error") == 0
            && self.count("not-written") == 0
            && self.count("not-removed") == 0
            && self.count("refused") == 0
            && self.count("conflict") == 0
    }

    /// `written 3, kept 1` over the outcomes in the items' order.
    fn tally(&self) -> String {
        let mut seen: Vec<&str> = Vec::new();
        for i in &self.items {
            if !seen.contains(&i.outcome) {
                seen.push(i.outcome);
            }
        }
        seen.iter()
            .map(|o| format!("{o} {}", self.count(o)))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Blocks by type and number, then sources, then the symbol table, per program.
    fn sort(&mut self) {
        let weight = |k: &str| {
            let item = split_key(k).1;
            if is_source_key(k) {
                (50, 0, item.to_ascii_lowercase())
            } else if is_symbols_key(k) {
                (60, 0, String::new())
            } else {
                sort_key(item)
            }
        };
        self.items.sort_by(|a, b| {
            (split_key(&a.key).0, weight(&a.key)).cmp(&(split_key(&b.key).0, weight(&b.key)))
        });
    }

    pub fn json(&self) -> String {
        let mut s = format!(
            "{{\"action\":{},\"ok\":{},\"summary\":{},\"project\":{},\"sync\":{}",
            json_str(self.action),
            self.ok,
            json_str(&self.summary),
            json_str(&self.project),
            json_str(&self.sync)
        );
        for (k, v) in &self.facts {
            s += &format!(",{}:{}", json_str(k), json_str(v));
        }
        s += ",\"items\":[";
        for (n, i) in self.items.iter().enumerate() {
            let (program, block) = split_key(&i.key);
            s += &format!(
                "{}{{\"program\":{},\"block\":{},\"outcome\":{},\"note\":{}",
                if n > 0 { "," } else { "" },
                json_str(program),
                json_str(block),
                json_str(i.outcome),
                json_str(&i.note)
            );
            if !i.errors.is_empty() {
                s += ",\"errors\":[";
                for (ei, err) in i.errors.iter().enumerate() {
                    let line = err
                        .line
                        .map_or_else(|| "null".to_string(), |v| v.to_string());
                    let col = err
                        .column
                        .map_or_else(|| "null".to_string(), |v| v.to_string());
                    let blk = err
                        .block
                        .as_deref()
                        .map_or_else(String::new, |b| format!(",\"block\":{}", json_str(b)));
                    s += &format!(
                        "{}{{\"line\":{line},\"column\":{col},\"message\":{}{blk}}}",
                        if ei > 0 { "," } else { "" },
                        json_str(&err.message)
                    );
                }
                s += "]";
            }
            s += "}";
        }
        s += "],\"problems\":[";
        s += &self
            .problems
            .iter()
            .map(|p| json_str(p))
            .collect::<Vec<_>>()
            .join(",");
        s += "]}";
        s
    }

    pub fn text(&self) -> String {
        let mut s = format!(
            "{} {}\n{}\nproject {}\nsync {}\n",
            self.action,
            if self.ok { "ok" } else { "FAILED" },
            self.summary,
            self.project,
            self.sync
        );
        for (k, v) in &self.facts {
            s += &format!("{k} {v}\n");
        }
        if !self.items.is_empty() {
            s += "\n";
        }
        for i in &self.items {
            s += &format!("{:<28} {:<16} {}\n", i.key, i.outcome, i.note);
            for err in &i.errors {
                s += &format!("    {}\n", err.format_short());
            }
        }
        if !self.problems.is_empty() {
            s += "\nproblems:\n";
            for p in &self.problems {
                s += &format!("  {p}\n");
            }
        }
        s
    }
}

/// Where an item stands, disk and STEP 7 against the base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// All three alike.
    Same,
    /// Disk and STEP 7 alike, the base behind.
    Agreed,
    /// Only disk changed.
    Disk,
    /// Only STEP 7 changed.
    Step7,
    /// Both changed, differently.
    Conflict,
}

pub fn classify(disk: Option<&str>, step7: Option<&str>, base: Option<&str>) -> State {
    if disk == step7 {
        if base == disk {
            State::Same
        } else {
            State::Agreed
        }
    } else if disk == base {
        State::Step7
    } else if step7 == base {
        State::Disk
    } else {
        State::Conflict
    }
}

fn text(f: Option<&File>) -> Option<&str> {
    f.map(|f| f.text.as_str())
}

struct Step7View {
    plcs: Vec<String>,
    files: BTreeMap<Key, File>,
    failed: BTreeMap<Key, String>,
    /// Blocks compiled from SCL (`Language::Scl`), for which `GenerateSource` always gives `E_FAIL`.
    scl_blocks: BTreeSet<Key>,
    /// Blocks defined by at least one source in `Sources/`: key -> source file label(s).
    sourced: BTreeMap<Key, String>,
    stamps: BTreeMap<Key, String>,
    /// STEP 7's change times from the project's tables (none when read by COM).
    times: BTreeMap<Key, i64>,
    /// Blocks defined by sources in STEP 7 (`plc/BLOCK` -> sorted source names without extension).
    source_owners: BTreeMap<Key, Vec<String>>,
    /// Symbol -> block map per plc from STEP 7.
    symbols_by_plc: BTreeMap<String, BTreeMap<String, String>>,
    /// Uncompiled source diagnostics from `s7p` (`CRDATE` > block `TIMESTAMP1/2`).
    uncompiled: Vec<String>,
    /// How STEP 7 was read (`s7p`, `com-meta`, `com`) and what went through the read helper: report facts.
    read: String,
    fetched: Vec<String>,
}

impl Step7View {
    /// The facts `read` (how the project was read, + `generate` when the helper ran) and `fetched`.
    fn push_facts(&self, r: &mut Report) {
        r.facts.push(("read", self.read.clone()));
        let shown: Vec<&str> = self.fetched.iter().take(10).map(String::as_str).collect();
        let more = self.fetched.len().saturating_sub(shown.len());
        let list = if more > 0 {
            format!("{} (+{more})", shown.join(","))
        } else {
            shown.join(",")
        };
        r.facts.push((
            "fetched",
            format!(
                "{}{}{list}",
                self.fetched.len(),
                if list.is_empty() { "" } else { ": " }
            ),
        ));
    }
}

fn save_program_plcs(sync: &SyncDir, programs: &[ProgramRef]) -> Result<Vec<String>, String> {
    let mut settings = sync.settings();
    let plcs = assign_plcs(&mut settings, programs);
    sync.save_settings(&settings)?;
    Ok(plcs)
}

fn merge_generated(
    generated: &Generated,
    plcs: &[String],
    files: &mut BTreeMap<Key, File>,
    failed: &mut BTreeMap<Key, String>,
    symbols_by_plc: &mut BTreeMap<String, BTreeMap<String, String>>,
) -> Result<(), String> {
    for g in &generated.blocks {
        let plc = &plcs[g.program];
        let k = key(plc, &g.block);
        if let Some(sym) = &g.symbol {
            symbols_by_plc
                .entry(plc.clone())
                .or_default()
                .insert(sym.to_ascii_lowercase(), g.block.clone());
        }
        match &g.result {
            Ok(path) => {
                let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
                let path = view_path(plc, &blocks::stem(&g.block, g.symbol.as_deref()));
                files.insert(
                    k,
                    File {
                        path,
                        text: normalize(&blocks::decode(&bytes)),
                    },
                );
            }
            Err(e) => {
                failed.insert(k, e.clone());
            }
        }
    }
    for s in &generated.sources {
        let plc = &plcs[s.program];
        let k = source_key(plc, &s.name);
        match &s.result {
            Ok(path) => {
                let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
                let path = source_view_path(plc, &s.name, s.kind);
                files.insert(
                    k,
                    File {
                        path,
                        text: normalize(&blocks::decode(&bytes)),
                    },
                );
            }
            Err(e) => {
                failed.insert(k, e.clone());
            }
        }
    }
    for g in &generated.symbols {
        let plc = &plcs[g.program];
        let k = symbols_key(plc);
        match g
            .result
            .as_ref()
            .map_err(String::clone)
            .and_then(|p| exported_table(p))
        {
            Ok(table) => {
                if let Some(f) = symbols_file(plc, &table) {
                    files.insert(k, f);
                }
            }
            Err(e) => {
                failed.insert(k, e);
            }
        }
    }
    Ok(())
}

/// A table STEP 7 exported (`SymbolTable.Export`: SDF in the ANSI code page).
fn exported_table(path: &Path) -> Result<crate::symbols::Table, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let rows = crate::symbols::parse(&blocks::decode_cp1252(&bytes))
        .map_err(|e| format!("STEP 7's export: {e}"))?;
    Ok(crate::symbols::Table::new(rows))
}

/// The view's file of a table; none for a table without rows.
fn symbols_file(plc: &str, table: &crate::symbols::Table) -> Option<File> {
    (!table.rows.is_empty()).then(|| File {
        path: symbols_view_path(plc),
        text: table.text.clone(),
    })
}

/// Why an item has no STEP 7 side, for a report.
fn not_read_note(k: &str, e: &str) -> String {
    if is_symbols_key(k) {
        format!("STEP 7's symbol table not read: {e}")
    } else {
        format!("{NO_SOURCE}: {e}")
    }
}

const NO_SOURCE: &str = "STEP 7 generated no source";

/// Whether a failed block is an SCL block with no source in STEP 7 (`E_FAIL`)
/// and no prior text in `base`, which is reported as a non-fatal `no-text` note.
fn scl_no_source(view: &Step7View, k: &str, err: &str, base: &BaseState) -> bool {
    view.scl_blocks.contains(k) && err.contains("0x80004005") && !base.files.contains_key(k)
}

/// Summary line for blocks recorded with outcome `"no-text"`.
pub(super) fn scl_no_text_line(r: &Report) -> Option<String> {
    let blocks: Vec<&str> = r
        .items
        .iter()
        .filter(|i| i.outcome == "no-text")
        .map(|i| split_key(&i.key).1)
        .collect();
    if blocks.is_empty() {
        return None;
    }
    let shown: Vec<&str> = blocks.iter().take(10).copied().collect();
    let more = blocks.len().saturating_sub(shown.len());
    let tail = if more > 0 {
        format!(" (+{more})")
    } else {
        String::new()
    };
    let (noun, verb) = if blocks.len() == 1 {
        ("block", "has")
    } else {
        ("blocks", "have")
    };
    Some(format!(
        "{} SCL {noun} {verb} no source in the project: {}{tail} (sclbench can reconstruct them)",
        blocks.len(),
        shown.join(" ")
    ))
}

/// The blocks an export got no text for (`GenerateSource` fails with E_FAIL on some OBs of an
/// upload): their files are not written, the rest is, with its base.
pub fn no_text(r: &Report) -> Vec<String> {
    (r.items.iter())
        .filter(|i| i.outcome == "error" && i.note.starts_with(NO_SOURCE))
        .map(|i| split_key(&i.key).1.to_string())
        .collect()
}

/// `STEP 7 gave no text for 7 blocks: OB10 OB80 …` (the first ten named).
pub fn no_text_line(blocks: &[String]) -> Option<String> {
    const NAMED: usize = 10;
    let (first, more) = (blocks.iter().take(NAMED), blocks.len() > NAMED);
    let names: Vec<&str> = first.map(String::as_str).collect();
    (!blocks.is_empty()).then(|| {
        format!(
            "STEP 7 gave no text for {} block{}: {}{}",
            blocks.len(),
            if blocks.len() == 1 { "" } else { "s" },
            names.join(" "),
            if more { " …" } else { "" }
        )
    })
}

impl Report {
    /// Ok but for blocks STEP 7 gave no text for: an export whose files and base were made.
    pub fn ok_but_no_text(&self) -> bool {
        let missing = no_text(self).len();
        self.count("error") == missing
            && self.count("not-written") == 0
            && self.count("not-removed") == 0
            && self.count("refused") == 0
            && self.count("conflict") == 0
    }
}

fn wanted_key_set(sync: &SyncDir, only: Option<&[Wanted]>) -> Option<BTreeSet<Key>> {
    only.map(|w| {
        let settings = sync.settings();
        w.iter()
            .filter_map(|w| {
                settings.plc_of(&w.program).map(|plc| match w.kind {
                    WantedKind::Block => key(plc, &w.name),
                    WantedKind::Source => source_key(plc, &w.name),
                    WantedKind::Symbols => symbols_key(plc),
                })
            })
            .collect()
    })
}

fn format_owners(owners: &[String]) -> String {
    match owners {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        [head @ .., last] => format!("{} and {last}", head.join(", ")),
    }
}

fn push_unique(vec: &mut Vec<String>, val: String) {
    if !vec.contains(&val) {
        vec.push(val);
    }
}

/// Extracts `symbol_lower -> BLOCK` from `Blocks/<block>_<symbol>.awl` file names on disk.
fn disk_symbols_by_plc(
    d_files: &BTreeMap<Key, File>,
) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut out: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for (k, f) in d_files {
        if !is_block_key(k) {
            continue;
        }
        let (plc, block) = split_key(k);
        if let Some(file_name) = f.path.rsplit('/').next()
            && let Some(stem) = file_name
                .strip_suffix(".awl")
                .or_else(|| file_name.strip_suffix(".AWL"))
            && let Some((_, sym)) = stem.split_once('_')
            && !sym.is_empty()
        {
            out.entry(plc.to_string())
                .or_default()
                .insert(sym.to_ascii_lowercase(), block.to_string());
        }
    }
    out
}

/// Resolves declarations in a source text to block names (`OB35`, `DB1`) or `KIND "Symbol"` when unresolved.
fn resolve_decl_targets(text: &str, sym_map: &BTreeMap<String, String>) -> Vec<String> {
    let mut out = Vec::new();
    for decl in defined_blocks(text) {
        let target = match decl {
            BlockDecl::Block(b) => b,
            BlockDecl::Symbol { kind, symbol } => sym_map
                .get(&symbol.to_ascii_lowercase())
                .filter(|b| b.starts_with(kind))
                .cloned()
                .unwrap_or_else(|| format!("{kind} \"{symbol}\"")),
        };
        push_unique(&mut out, target);
    }
    out
}

/// Collects source -> defined block mappings from disk `Sources/` (falling back to `snap` or `base`
/// for sources not on disk), returning `block_key -> sorted source names`.
fn collect_source_owners(
    d_files: &BTreeMap<Key, File>,
    extra_sources: Option<&BTreeMap<Key, Vec<String>>>,
    extra_symbols: Option<&BTreeMap<String, BTreeMap<String, String>>>,
) -> BTreeMap<Key, Vec<String>> {
    let mut syms = disk_symbols_by_plc(d_files);
    if let Some(extra) = extra_symbols {
        for (plc, map) in extra {
            let entry = syms.entry(plc.clone()).or_default();
            for (sym, blk) in map {
                entry.insert(sym.clone(), blk.clone());
            }
        }
    }
    let mut owners: BTreeMap<Key, Vec<String>> = BTreeMap::new();
    let mut seen_sources: BTreeSet<Key> = BTreeSet::new();
    for (k, f) in d_files {
        if let Some(sname) = source_name_of_key(k) {
            seen_sources.insert(k.clone());
            let (plc, _) = split_key(k);
            let sym_map = syms.get(plc);
            let empty = BTreeMap::new();
            for target in resolve_decl_targets(&f.text, sym_map.unwrap_or(&empty)) {
                push_unique(
                    owners.entry(key(plc, &target)).or_default(),
                    sname.to_string(),
                );
            }
        }
    }
    if let Some(extra) = extra_sources {
        for (bk, srcs) in extra {
            let (plc, _) = split_key(bk);
            for sname in srcs {
                let sk = source_key(plc, sname);
                if !seen_sources.contains(&sk) {
                    push_unique(owners.entry(bk.clone()).or_default(), sname.clone());
                }
            }
        }
    }
    for v in owners.values_mut() {
        v.sort();
    }
    owners
}

/// Detects multi-source block definitions and `Blocks/` + `Sources/` double representations.
fn collect_ambiguities(
    d_files: &BTreeMap<Key, File>,
    owners: &BTreeMap<Key, Vec<String>>,
    multi_program: bool,
) -> Vec<String> {
    let mut problems = Vec::new();
    for (bk, srcs) in owners {
        let (plc, block) = split_key(bk);
        if srcs.len() > 1 {
            let prefix = if multi_program {
                format!("{plc}: ")
            } else {
                String::new()
            };
            problems.push(format!(
                "{prefix}{block} is defined by {}",
                format_owners(srcs)
            ));
        }
        if let Some(df) = d_files.get(bk) {
            let prefix = if multi_program {
                format!("{plc}: ")
            } else {
                String::new()
            };
            let what = if srcs.len() > 1 { "sources" } else { "source" };
            problems.push(format!(
                "{prefix}{block} is in Blocks/ ({}) and defined by {what} {}",
                df.path,
                format_owners(srcs)
            ));
        }
    }
    problems
}

fn source_needs_compile(
    snap: Option<&ProjectSnap>,
    snap_plcs: &[String],
    plc: &str,
    src_name: &str,
    defined: &[String],
) -> bool {
    let Some(snap) = snap else {
        return false;
    };
    let Some(idx) = snap_plcs.iter().position(|p| p == plc) else {
        return false;
    };
    let ps = &snap.programs[idx];
    let Some(src) = ps.sources.get(src_name) else {
        return false;
    };
    let blocks = if defined.is_empty() {
        &src.defined_blocks
    } else {
        defined
    };
    if blocks.is_empty() {
        return false;
    }
    blocks.iter().any(|b| match ps.blocks.get(b) {
        None => true,
        Some(blk) => {
            matches!((src.timestamp_ms, blk.timestamp_ms), (Some(sts), Some(bts)) if sts > bts)
        }
    })
}

fn collect_uncompiled_sources(snap: &ProjectSnap, plcs: &[String]) -> Vec<String> {
    let multi = plcs.len() > 1;
    let mut out = Vec::new();
    for (ps, plc) in snap.programs.iter().zip(plcs) {
        for src in ps.sources.values() {
            if src.defined_blocks.is_empty() {
                continue;
            }
            let mut stale = Vec::new();
            for b in &src.defined_blocks {
                match ps.blocks.get(b) {
                    None => stale.push(format!("{b} (missing)")),
                    Some(blk) => {
                        if let (Some(sts), Some(bts)) = (src.timestamp_ms, blk.timestamp_ms)
                            && sts > bts
                        {
                            stale.push(b.clone());
                        }
                    }
                }
            }
            if !stale.is_empty() {
                let prefix = if multi {
                    format!("{plc}/")
                } else {
                    String::new()
                };
                out.push(format!(
                    "{prefix}Sources/{}: source newer than its blocks (not compiled): {}",
                    src.name,
                    stale.join(", ")
                ));
            }
        }
    }
    out
}

fn fetch_step7_view(
    sync: &SyncDir,
    s7: &mut dyn Step7,
    only: Option<&[Wanted]>,
    base: &BaseState,
    texts: Option<&mut export::texts::Batch>,
) -> Result<Step7View, String> {
    progress::phase(Phase::Snapshot);
    if let Some(snap) = s7.snapshot(&sync.scratch("meta"))? {
        return fetch_from_snapshot(sync, s7, only, base, snap, texts);
    }
    match only {
        Some(w) => progress::step(Phase::Generate, None, w.len()),
        None => progress::phase(Phase::Generate),
    }
    let generated = s7.generate(only, &sync.scratch("step7"))?;
    if let Some(batch) = texts {
        batch.no_snapshot(generated.blocks.len());
    }
    let plcs = save_program_plcs(sync, &generated.programs)?;
    let mut files = BTreeMap::new();
    let mut failed = BTreeMap::new();
    let mut symbols_by_plc = BTreeMap::new();
    merge_generated(
        &generated,
        &plcs,
        &mut files,
        &mut failed,
        &mut symbols_by_plc,
    )?;

    let mut source_owners: BTreeMap<Key, Vec<String>> = BTreeMap::new();
    let mut source_labels: BTreeMap<Key, Vec<String>> = BTreeMap::new();
    for (k, f) in &files {
        if let Some(sname) = source_name_of_key(k) {
            let (plc, _) = split_key(k);
            let sym_map = symbols_by_plc.get(plc).cloned().unwrap_or_default();
            let label = f.path.rsplit('/').next().unwrap_or(sname).to_string();
            for b in resolve_defined_blocks(&f.text, &sym_map) {
                let bk = key(plc, &b);
                push_unique(
                    source_owners.entry(bk.clone()).or_default(),
                    sname.to_string(),
                );
                push_unique(source_labels.entry(bk).or_default(), label.clone());
            }
        }
    }
    for v in source_owners.values_mut() {
        v.sort();
    }
    for v in source_labels.values_mut() {
        v.sort();
    }
    let mut sourced = BTreeMap::new();
    failed.retain(|k, _| {
        if let Some(labels) = source_labels.get(k) {
            sourced.insert(k.clone(), labels.join(", "));
            false
        } else {
            true
        }
    });
    // Blocks/ keeps only blocks that no source defines (no double representation)
    files.retain(|k, _| {
        if !is_source_key(k)
            && let Some(labels) = source_labels.get(k)
        {
            sourced.insert(k.clone(), labels.join(", "));
            false
        } else {
            true
        }
    });
    let fetched = only
        .map(|w| w.iter().map(|w| w.name.clone()).collect())
        .unwrap_or_else(|| vec!["all".into()]);
    Ok(Step7View {
        plcs,
        files,
        failed,
        scl_blocks: BTreeSet::new(),
        sourced,
        stamps: BTreeMap::new(),
        times: BTreeMap::new(),
        source_owners,
        symbols_by_plc,
        uncompiled: Vec::new(),
        read: "com".into(),
        fetched,
    })
}

fn fetch_from_snapshot(
    sync: &SyncDir,
    s7: &mut dyn Step7,
    only: Option<&[Wanted]>,
    base: &BaseState,
    snap: ProjectSnap,
    texts: Option<&mut export::texts::Batch>,
) -> Result<Step7View, String> {
    let programs: Vec<ProgramRef> = snap.programs.iter().map(|p| p.program.clone()).collect();
    let plcs = save_program_plcs(sync, &programs)?;
    let wanted = wanted_key_set(sync, only);
    let in_scope = |k: &str| wanted.as_ref().is_none_or(|w| w.contains(k));
    let uncompiled = collect_uncompiled_sources(&snap, &plcs);
    let mut times = conflict::Times::default();
    times.add_snapshot(&snap, &plcs);

    let mut files = BTreeMap::new();
    let mut failed = BTreeMap::new();
    let mut sourced = BTreeMap::new();
    let mut stamps = BTreeMap::new();
    let mut symbols_by_plc = BTreeMap::new();
    let mut source_owners: BTreeMap<Key, Vec<String>> = BTreeMap::new();
    let mut source_labels: BTreeMap<Key, Vec<String>> = BTreeMap::new();

    for (prog_snap, plc) in snap.programs.iter().zip(&plcs) {
        symbols_by_plc.insert(plc.clone(), prog_snap.symbol_to_block.clone());
        for src in prog_snap.sources.values() {
            let sk = source_key(plc, &src.name);
            let label = format!("{}.{}", src.name, src.kind.extension());
            let defined = if !src.defined_blocks.is_empty() {
                src.defined_blocks.clone()
            } else if base.stamps.get(&sk) == Some(&src.stamp)
                && let Some(bf) = base.files.get(&sk)
            {
                resolve_defined_blocks(&bf.text, &prog_snap.symbol_to_block)
            } else {
                Vec::new()
            };
            for b in defined {
                let bk = key(plc, &b);
                push_unique(
                    source_owners.entry(bk.clone()).or_default(),
                    src.name.clone(),
                );
                push_unique(source_labels.entry(bk).or_default(), label.clone());
            }
        }
    }
    for v in source_owners.values_mut() {
        v.sort();
    }
    for v in source_labels.values_mut() {
        v.sort();
    }

    let mut fetch: Vec<Wanted> = Vec::new();
    let mut scl_blocks: BTreeSet<Key> = BTreeSet::new();
    let via = snap.via;
    let mut pending_stamps: BTreeMap<Key, String> = BTreeMap::new();

    for (prog_snap, plc) in snap.programs.iter().zip(&plcs) {
        let yk = symbols_key(plc);
        if in_scope(&yk) {
            match &prog_snap.symbols {
                Ok(table) => {
                    if let Some(f) = symbols_file(plc, table) {
                        files.insert(yk.clone(), f);
                    }
                    stamps.insert(yk, table.stamp.clone());
                }
                Err(_) => fetch.push(Wanted::symbols(prog_snap.program.clone())),
            }
        }
        for src in prog_snap.sources.values() {
            let sk = source_key(plc, &src.name);
            if !in_scope(&sk) {
                continue;
            }
            let expected_path = source_view_path(plc, &src.name, src.kind);
            if base.stamps.get(&sk) == Some(&src.stamp)
                && let Some(bf) = base.files.get(&sk)
                && bf.path == expected_path
            {
                files.insert(sk.clone(), bf.clone());
                stamps.insert(sk, src.stamp.clone());
            } else if let Some(text) = &src.text {
                // Direct s7p read: skip COM S7Source.Export completely
                files.insert(
                    sk.clone(),
                    File {
                        path: expected_path,
                        text: text.clone(),
                    },
                );
                stamps.insert(sk, src.stamp.clone());
            } else {
                fetch.push(Wanted::source(prog_snap.program.clone(), &src.name));
                pending_stamps.insert(sk, src.stamp.clone());
            }
        }
        for blk in prog_snap.blocks.values() {
            let bk = key(plc, &blk.name);
            if !in_scope(&bk) {
                continue;
            }
            if blk.is_scl {
                scl_blocks.insert(bk.clone());
            }
            // GenerateSource only for blocks no source defines (no double representation)
            if let Some(labels) = source_labels.get(&bk) {
                sourced.insert(bk, labels.join(", "));
                continue;
            }
            let expected_path = view_path(plc, &blocks::stem(&blk.name, blk.symbol.as_deref()));
            if base.stamps.get(&bk) == Some(&blk.stamp)
                && let Some(bf) = base.files.get(&bk)
                && bf.path == expected_path
            {
                files.insert(bk.clone(), bf.clone());
                stamps.insert(bk, blk.stamp.clone());
            } else {
                fetch.push(Wanted::block(prog_snap.program.clone(), &blk.name));
                pending_stamps.insert(bk, blk.stamp.clone());
            }
        }
    }

    if !fetch.is_empty() {
        if let Some(batch) = texts {
            batch.read(sync, s7, &snap, &plcs, &mut fetch, &mut files);
        }
        if !fetch.is_empty() {
            progress::step(Phase::Generate, Some(0), fetch.len());
            let generated = s7.generate(Some(&fetch), &sync.scratch("step7"))?;
            let gen_plcs = save_program_plcs(sync, &generated.programs)?;
            merge_generated(
                &generated,
                &gen_plcs,
                &mut files,
                &mut failed,
                &mut symbols_by_plc,
            )?;
        }
        for (k, st) in pending_stamps {
            if files.contains_key(&k) {
                stamps.insert(k, st);
            }
        }
        if fetch.iter().any(|w| w.kind == WantedKind::Block) {
            let tables = Tables {
                snap: &snap,
                plcs: &plcs,
                in_scope: &in_scope,
            };
            tables.after_generate(s7, &mut files, &mut stamps);
        }
        // In case COM META fallback fetched new sources, resolve their defined blocks now
        for (k, f) in &files {
            if let Some(sname) = source_name_of_key(k) {
                let (plc, _) = split_key(k);
                let sym_map = symbols_by_plc.get(plc).cloned().unwrap_or_default();
                let label = f.path.rsplit('/').next().unwrap_or(sname).to_string();
                for b in resolve_defined_blocks(&f.text, &sym_map) {
                    let bk = key(plc, &b);
                    push_unique(
                        source_owners.entry(bk.clone()).or_default(),
                        sname.to_string(),
                    );
                    push_unique(source_labels.entry(bk).or_default(), label.clone());
                }
            }
        }
        for v in source_owners.values_mut() {
            v.sort();
        }
        for v in source_labels.values_mut() {
            v.sort();
        }
        failed.retain(|k, _| {
            if let Some(labels) = source_labels.get(k) {
                sourced.insert(k.clone(), labels.join(", "));
                false
            } else {
                true
            }
        });
        files.retain(|k, _| {
            if !is_source_key(k)
                && let Some(labels) = source_labels.get(k)
            {
                sourced.insert(k.clone(), labels.join(", "));
                false
            } else {
                true
            }
        });
    }

    let fetched: Vec<String> = fetch
        .iter()
        .map(|w| match w.kind {
            WantedKind::Block => w.name.clone(),
            WantedKind::Source => format!("source {}", w.name),
            WantedKind::Symbols => "symbols".to_string(),
        })
        .collect();
    let read = if fetched.is_empty() {
        via.to_string()
    } else {
        format!("{via}+generate")
    };
    Ok(Step7View {
        plcs,
        files,
        failed,
        scl_blocks,
        sourced,
        stamps,
        times: times.step7,
        source_owners,
        symbols_by_plc,
        uncompiled,
        read,
        fetched,
    })
}

/// The symbol tables a snapshot gave, in the scope of a read.
struct Tables<'a> {
    snap: &'a ProjectSnap,
    plcs: &'a [String],
    in_scope: &'a dyn Fn(&str) -> bool,
}

impl Tables<'_> {
    /// Each table read from the files read again after a GenerateSource of blocks (`reread`):
    /// STEP 7 adds a row while it generates an instance DB's source, and a base without it made
    /// the next write's table a conflict (both sides changed). A table the generate exported
    /// itself, or one the read again cannot give, stays as it was.
    fn after_generate(
        &self,
        s7: &mut dyn Step7,
        files: &mut BTreeMap<Key, File>,
        stamps: &mut BTreeMap<Key, String>,
    ) {
        let Some(again) = s7.reread() else {
            return;
        };
        for (before, plc) in self.snap.programs.iter().zip(self.plcs) {
            let yk = symbols_key(plc);
            if !(self.in_scope)(&yk) || before.symbols.is_err() {
                continue;
            }
            let now = again.programs.iter().find(|p| p.program == before.program);
            let Some(Ok(table)) = now.map(|p| &p.symbols) else {
                continue;
            };
            match symbols_file(plc, table) {
                Some(f) => files.insert(yk.clone(), f),
                None => files.remove(&yk),
            };
            stamps.insert(yk, table.stamp.clone());
        }
    }
}

/// A view path whose stem carries a symbol (`fc5_Motor.awl`).
fn has_symbol(path: &str) -> bool {
    path.rsplit('/').next().is_some_and(|f| f.contains('_'))
}

/// `12 block(s), 2 source(s), symbols` for a report's summary.
fn format_counts(files: &BTreeMap<Key, File>) -> String {
    let sources = files.keys().filter(|k| is_source_key(k)).count();
    let tables = files.keys().filter(|k| is_symbols_key(k)).count();
    let blocks = files.len() - sources - tables;
    let mut parts = Vec::new();
    // "0 block(s)" only where nothing else was read either
    if blocks > 0 || sources + tables == 0 {
        parts.push(format!("{blocks} block(s)"));
    }
    if sources > 0 {
        parts.push(format!("{sources} source(s)"));
    }
    match tables {
        0 => {}
        1 => parts.push("symbols".into()),
        n => parts.push(format!("{n} symbol tables")),
    }
    parts.join(", ")
}

/// The base changes collected during a command, written as one commit at its end.
#[derive(Default)]
struct BaseChanges {
    files: Vec<(Key, Option<File>)>,
    stamps: Vec<(Key, Option<String>)>,
}

impl BaseChanges {
    fn set(&mut self, k: &str, f: Option<&File>, stamp: Option<&str>) {
        self.files.push((k.to_string(), f.cloned()));
        self.stamps.push((k.to_string(), stamp.map(str::to_string)));
    }
    fn set_stamp(&mut self, k: &str, stamp: &str) {
        self.stamps.push((k.to_string(), Some(stamp.to_string())));
    }
    fn prepare(
        self,
        sync: &SyncDir,
        message: &str,
    ) -> Result<Option<(Option<String>, String)>, String> {
        sync.prepare_base_with_stamps(&self.files, &self.stamps, message)
    }
}

/// Puts STEP 7's version of a block or source on disk: written, renamed, or removed.
fn take_step7(
    sync: &SyncDir,
    k: &str,
    disk: Option<&File>,
    step7: Option<&File>,
    stamp: Option<&str>,
    base: &mut BaseChanges,
) -> Result<(), String> {
    match step7 {
        Some(s) => sync.write_file(s, disk.map(|d| d.path.as_str()))?,
        None => {
            if let Some(d) = disk {
                sync.remove_file(&d.path)?;
            }
        }
    }
    base.set(k, step7, stamp);
    Ok(())
}

mod conflict;
pub mod evidence;
mod export;
mod import;
pub mod import_build;
#[cfg(test)]
pub(crate) use import::partial;
pub mod review;
pub mod sclb;
pub mod sclbench_exe;
pub mod state;
mod symtable;
pub mod write_build;
pub use conflict::{Conflict, ConflictKind, step7_time};
pub use export::{export, export_take, export_take_members, export_with_texts};
pub use import::{import, import_in_order};
pub use sclb::record_pending;
pub use state::{linked_build, project_info};

/// 3 Compare: disk, STEP 7 (blocks + sources) and the base. STEP 7's view is written under
/// `.git/s7sync/compare/` for a diff program (fact `step7_view`).
pub fn compare(sync: &SyncDir, project: &ProjectRef, s7: &mut dyn Step7) -> Result<Report, String> {
    let mut r = Report::new("compare", project, sync);
    let base_state = sync.read_base_with_stamps()?;
    let view = fetch_step7_view(sync, s7, None, &base_state, None)?;
    let (d_files, problems) = sync.read_disk()?;
    r.problems = problems;

    let out = sync.scratch("compare");
    let _ = std::fs::remove_dir_all(&out);
    for f in view.files.values() {
        let p = out.join(&f.path);
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&p, sync::view_bytes(f)?).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    std::fs::create_dir_all(out.join(sync::VIEW)).map_err(|e| e.to_string())?;

    let keys: BTreeSet<&Key> = view
        .files
        .keys()
        .chain(d_files.keys())
        .chain(base_state.files.keys())
        .collect();
    for (k, e) in &view.failed {
        if scl_no_source(&view, k, e, &base_state) {
            crate::ops::sclbench_exe::daemon_log(&format!(
                "compare {k}: SCL block has no source in STEP 7 ({e})"
            ));
            r.item(
                k,
                "no-text",
                "SCL block has no source in STEP 7: open the project in sclbench (row 9)",
            );
        } else {
            r.item(k, "error", not_read_note(k, e));
        }
    }
    for (k, src_label) in &view.sourced {
        if d_files.contains_key(k) || base_state.files.contains_key(k) {
            r.item(k, "from-source", format!("from source {src_label}"));
        }
    }
    for k in keys
        .into_iter()
        .filter(|k| !view.failed.contains_key(*k) && !view.sourced.contains_key(*k))
    {
        let (d, s, b) = (d_files.get(k), view.files.get(k), base_state.files.get(k));
        let (outcome, note) = match classify(text(d), text(s), text(b)) {
            State::Same => continue,
            State::Agreed => ("agreed", "disk and STEP 7 alike, the base behind"),
            State::Disk => (
                "disk",
                match (d, b) {
                    (None, _) => "deleted on disk",
                    (_, None) => "new on disk",
                    _ => "changed on disk",
                },
            ),
            State::Step7 => (
                "step7",
                match (s, b) {
                    (None, _) => "deleted in STEP 7",
                    (_, None) => "new in STEP 7",
                    _ => "changed in STEP 7",
                },
            ),
            State::Conflict => ("conflict", "changed on both sides"),
        };
        r.item(k, outcome, note);
    }
    let owners = collect_source_owners(
        &d_files,
        Some(&view.source_owners),
        Some(&view.symbols_by_plc),
    );
    r.problems
        .extend(collect_ambiguities(&d_files, &owners, view.plcs.len() > 1));
    r.problems.extend(view.uncompiled.iter().cloned());

    r.facts.push(("step7_view", out.display().to_string()));
    r.facts.push((
        "disk_view",
        sync.root.join(sync::VIEW).display().to_string(),
    ));
    view.push_facts(&mut r);
    if !view.sourced.is_empty() {
        r.facts
            .push(("from_source", view.sourced.len().to_string()));
    }
    r.sort();
    r.ok = r.compute_ok();
    let counts = format_counts(&view.files);
    let src_note = if view.sourced.is_empty() {
        String::new()
    } else {
        format!(" ({} from sources)", view.sourced.len())
    };
    r.summary = if r.items.is_empty() {
        format!("{counts}{src_note}: disk, STEP 7 and the base alike")
    } else {
        format!("{counts}{src_note} in STEP 7: {}", r.tally())
    };
    Ok(r)
}

/// The items on disk unlike the base: `changed`, `new` or `deleted`.
fn disk_changes<'a>(
    disk: &'a BTreeMap<Key, File>,
    base: &'a BTreeMap<Key, File>,
) -> Vec<(&'a Key, &'static str)> {
    let keys: BTreeSet<&Key> = disk.keys().chain(base.keys()).collect();
    keys.into_iter()
        .filter_map(|k| match (disk.get(k), base.get(k)) {
            (Some(d), Some(b)) if d.text == b.text => None,
            (Some(_), Some(_)) => Some((k, "changed")),
            (Some(_), None) => Some((k, "new")),
            (None, _) => Some((k, "deleted")),
        })
        .collect()
}

/// Disk against the base, without STEP 7 COM (fast: for `status`; also checks
/// `s7p` directly when the project folder is accessible on disk).
pub fn status(sync: &SyncDir, project: &ProjectRef) -> Result<Report, String> {
    let mut r = Report::new("status", project, sync);
    r.facts.push(("branch", sync.git.branch()));
    r.facts.push((
        "base",
        sync.git
            .resolve(sync::BASE_REF)
            .unwrap_or_else(|| "none (run 2 STEP 7 -> Disk)".into()),
    ));
    let (d_files, problems) = sync.read_disk()?;
    let b_files = sync.read_base()?;
    r.problems = problems.clone();
    r.read_problems = problems;
    for (k, outcome) in disk_changes(&d_files, &b_files) {
        r.item(k, outcome, "on disk");
    }

    let mut extra_owners: BTreeMap<Key, Vec<String>> = BTreeMap::new();
    let mut extra_syms: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut multi_program = sync.settings().programs.len() > 1;
    if let Some(path) = &project.path
        && Path::new(path).is_dir()
    {
        match crate::s7p_read::read_project(Path::new(path)) {
            Ok(snap) => {
                let mut settings = sync.settings();
                let programs: Vec<ProgramRef> =
                    snap.programs.iter().map(|p| p.program.clone()).collect();
                let plcs = assign_plcs(&mut settings, &programs);
                multi_program = plcs.len() > 1;
                r.problems.extend(collect_uncompiled_sources(&snap, &plcs));
                for (ps, plc) in snap.programs.iter().zip(&plcs) {
                    extra_syms.insert(plc.clone(), ps.symbol_to_block.clone());
                    for src in ps.sources.values() {
                        for b in &src.defined_blocks {
                            push_unique(
                                extra_owners.entry(key(plc, b)).or_default(),
                                src.name.clone(),
                            );
                        }
                    }
                }
            }
            Err(e) => {
                // An empty folder is a placeholder in tests and hand-made links, not a
                // project whose files could not be read; a non-empty folder is.
                let non_empty = std::fs::read_dir(path)
                    .map(|mut d| d.next().is_some())
                    .unwrap_or(false);
                if non_empty {
                    let p = format!("project {path}: {e}");
                    r.problems.push(p.clone());
                    r.read_problems.push(p);
                }
            }
        }
    }
    let owners = collect_source_owners(
        &d_files,
        (!extra_owners.is_empty()).then_some(&extra_owners),
        (!extra_syms.is_empty()).then_some(&extra_syms),
    );
    r.problems
        .extend(collect_ambiguities(&d_files, &owners, multi_program));

    r.sort();
    r.summary = if r.items.is_empty() {
        "disk as at the last sync".into()
    } else {
        format!("since the last sync: {}", r.tally())
    };
    Ok(r)
}

/// 5 Commit: everything in the sync folder.
pub fn commit(sync: &SyncDir, project: &ProjectRef, message: &str) -> Result<Report, String> {
    let mut r = Report::new("commit", project, sync);
    progress::phase(Phase::Git);
    match sync.git.commit_all(message)? {
        Some(c) => {
            r.summary = format!("committed {c} on {}", sync.git.branch());
            r.facts.push(("commit", c));
        }
        None => r.summary = "nothing to commit".into(),
    }
    Ok(r)
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod scl_no_source_tests {
    use super::*;

    fn view_with(scl: &[&str]) -> Step7View {
        Step7View {
            plcs: vec!["P".into()],
            files: BTreeMap::new(),
            failed: BTreeMap::new(),
            scl_blocks: scl.iter().map(|s| (*s).to_owned()).collect(),
            sourced: BTreeMap::new(),
            stamps: BTreeMap::new(),
            times: BTreeMap::new(),
            source_owners: BTreeMap::new(),
            symbols_by_plc: BTreeMap::new(),
            uncompiled: Vec::new(),
            read: String::new(),
            fetched: Vec::new(),
        }
    }

    #[test]
    fn scl_no_source_and_summary_line_cases() {
        let view = view_with(&["P/FB63"]);
        let empty = BaseState::default();
        let mut with_base = BaseState::default();
        with_base.files.insert(
            "P/FB63".into(),
            File {
                path: "view/P/Blocks/fb63.awl".into(),
                text: "x".into(),
            },
        );
        let efail = "GenerateSource failed: 0x80004005 (E_FAIL)";
        // 1. SCL + E_FAIL without base -> no-text
        assert!(scl_no_source(&view, "P/FB63", efail, &empty));
        // 2. SCL + E_FAIL with prior base file -> error
        assert!(!scl_no_source(&view, "P/FB63", efail, &with_base));
        // 3. STL + E_FAIL without base -> error
        assert!(!scl_no_source(&view, "P/FC1", efail, &empty));
        // 4. SCL + another error -> error
        assert!(!scl_no_source(&view, "P/FB63", "COM timeout", &empty));

        let mut r = Report {
            action: "export",
            ok: true,
            summary: String::new(),
            project: String::new(),
            sync: String::new(),
            items: Vec::new(),
            problems: Vec::new(),
            read_problems: Vec::new(),
            facts: Vec::new(),
        };
        r.item("P/FB63", "no-text", "note");
        assert_eq!(
            scl_no_text_line(&r).as_deref(),
            Some("1 SCL block has no source in the project: FB63 (sclbench can reconstruct them)")
        );
        r.item("P/FB64", "no-text", "note");
        assert_eq!(
            scl_no_text_line(&r).as_deref(),
            Some(
                "2 SCL blocks have no source in the project: FB63 FB64 (sclbench can reconstruct them)"
            )
        );
    }
}

#[cfg(test)]
mod failure_brief_tests {
    use super::*;

    fn error(line: Option<u32>, column: Option<u32>, message: &str) -> CompileError {
        CompileError {
            line,
            column,
            message: message.into(),
            block: None,
        }
    }

    #[test]
    fn a_failed_run_names_the_source_and_its_first_compile_error() {
        let mut r = Report {
            action: "import",
            ok: false,
            summary: "not-written 1".into(),
            ..Report::default()
        };
        r.item("P/Sources/fc100", "written", "ok");
        r.item_with_errors(
            "P/Sources/fc100",
            "not-written",
            "compile error",
            vec![
                error(Some(1), Some(5), "Unknown identifier 'x'"),
                error(Some(4), None, "second error"),
            ],
        );
        assert_eq!(r.failure_brief(), "fc100: line 1: Unknown identifier 'x'");
        // long messages are cut at the end
        let long = "a".repeat(200);
        let mut r = Report::default();
        r.item_with_errors(
            "P/FC7",
            "not-written",
            "",
            vec![error(Some(2), None, &long)],
        );
        let brief = r.failure_brief();
        assert_eq!(brief.chars().count(), 120);
        assert!(brief.starts_with("FC7: line 2: aaa"), "{brief}");
        assert!(brief.ends_with('…'), "{brief}");
        // a failure with no compile error gives its note, or the summary
        let mut r = Report {
            summary: "refused 1".into(),
            ..Report::default()
        };
        r.item("P/FB1", "refused", "original not open");
        assert_eq!(r.failure_brief(), "FB1: original not open");
        let r = Report {
            summary: "nothing to commit".into(),
            ..Report::default()
        };
        assert_eq!(r.failure_brief(), "nothing to commit");
    }
}
