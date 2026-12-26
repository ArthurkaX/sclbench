//! The sources of the order compiled in its order. Consecutive sources of one kind compile as
//! one source (`batchNNN` in the build's `batch` folder), as the oracle's do: one compile a source
//! took 18 s in a project of 500 blocks (import of testproj/mega), in a batch about 6 s. Each
//! source keeps its option line right before its block. The batch's source stays in the Sources
//! folder; a batch that wrote some of its blocks is put back without the others, which compile
//! again as a batch of their own; one that wrote none (an STL source with an error writes no
//! block at all, testproj/mega) is split in halves; a single source compiles alone, which names
//! its errors. A batch stays under the request's `batch_bytes`, and its sources with
//! `Scl_CreateDebugInfo` under 60 KB together: such a source holds at most 64 KB of debug info
//! (mkpack.py); the others, STL ones and SCL without it, make none.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::Import;
use super::order::{How, Order, stem};
use crate::progress::{self, Phase};
use crate::step7;
use sclbench_s7p::{Dbf, Language, Value};

/// The most bytes of SCL sources with debug info in one batch.
pub(super) const DEBUG_BYTES: u64 = 60 << 10;

/// The most compiler messages said and kept for one failed source.
pub(super) const MAX_COMPILER_MESSAGES: usize = 20;

/// How a compiled line's block is taken afterwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mark {
    /// A source of the build.
    Plain,
    /// A source of the build whose original goes back at the end (`original`).
    Original,
    /// A generated source: the block is kept, its original goes back at the end.
    Generate,
}

/// One source to compile: its block, its file as the order names it (relative to the build).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Entry {
    pub block: String,
    pub file: String,
    pub mark: Mark,
    /// The order line's index, for whether a later line calls the block.
    pub pos: usize,
}

impl Entry {
    fn extension(&self) -> String {
        let name = self.file.rsplit(['\\', '/']).next().unwrap_or(&self.file);
        (name.rsplit_once('.')).map_or(String::new(), |(_, e)| format!(".{e}"))
    }
}

/// A written batch source and each block's half-open line range.
struct Batch {
    base: String,
    file: std::path::PathBuf,
    spans: Vec<(String, u32, u32)>,
}

/// The sources waiting to compile as one batch.
#[derive(Debug, Default)]
pub(super) struct Pending {
    pub items: Vec<Entry>,
    bytes: u64,
    debug: u64,
}

impl Pending {
    /// Whether `e` starts a new batch: another kind, too large, or the same block twice (an
    /// FB's declarations first, a DB ahead).
    pub(super) fn breaks(&self, e: &Entry, size: u64, debug: u64, limit: u64) -> bool {
        let Some(first) = self.items.first() else {
            return false;
        };
        !first.extension().eq_ignore_ascii_case(&e.extension())
            || self.bytes + size > limit
            || self.debug + debug > DEBUG_BYTES
            || self.items.iter().any(|i| i.block == e.block)
    }

    fn push(&mut self, e: Entry, size: u64, debug: u64) {
        self.items.push(e);
        self.bytes += size;
        self.debug += debug;
    }
}

/// The bytes of debug info an SCL source may make: its size, unless its option line (its
/// first) says `Scl_CreateDebugInfo := 'n'`; without one the editor's settings may create it.
pub(super) fn debug_bytes(file: &str, text: &[u8], size: u64) -> u64 {
    if !file.to_ascii_lowercase().ends_with(".scl") {
        return 0;
    }
    let head = text.split(|&b| b == b'\n').next().unwrap_or_default();
    // as `ops::import_build` reads it: any case, any blanks around `:=`
    let head: String = String::from_utf8_lossy(head)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    match head.contains("scl_createdebuginfo:='n'") {
        true => 0,
        false => size,
    }
}

/// Whether a source has statements after its `BEGIN` line: not blank lines, comments,
/// `NETWORK` or `TITLE` lines, and not an empty body ending at once with `END_...`.
fn has_statements_after_begin(text: &str) -> bool {
    let mut body = false;
    let mut comment = false;
    for line in text.lines() {
        let line = line.trim();
        if !body {
            if line.eq_ignore_ascii_case("BEGIN") {
                body = true;
            }
            continue;
        }
        let mut clean = String::new();
        let mut rest = line;
        while !rest.is_empty() {
            if comment {
                match rest.find("*)") {
                    Some(pos) => {
                        rest = &rest[pos + 2..];
                        comment = false;
                    }
                    None => rest = "",
                }
            } else if let Some(pos) = rest.find("(*") {
                clean.push_str(&rest[..pos]);
                rest = &rest[pos + 2..];
                comment = true;
            } else {
                clean.push_str(rest);
                break;
            }
        }
        let clean = clean.trim();
        let clean = clean
            .split_once("//")
            .map_or(clean, |(code, _)| code.trim());
        if clean.is_empty() {
            continue;
        }
        let upper = clean.to_ascii_uppercase();
        if upper.starts_with("END_") {
            break;
        }
        if upper == "NETWORK" || upper.starts_with("TITLE") {
            continue;
        }
        return true;
    }
    false
}

/// The sources a block's own source may be named in STEP 7: after its file, else after the
/// block (a name STEP 7 finds too long: import of a rebuilt upload, 34 characters and more
/// refused, 17 taken); a generated source's `gen_BLOCK`.
fn own_names(e: &Entry) -> Vec<String> {
    match e.mark {
        Mark::Generate => vec![format!("gen_{}", e.block)],
        _ => vec![stem(&e.file).to_string(), e.block.clone()],
    }
}

/// Whether an `Add` error says the copy already reserves the source name (a deleted source
/// record left in `S7CONTAI.DBF`, or a source of that name the folder did not list).
pub(super) fn name_taken(error: &str) -> bool {
    let e = error.to_ascii_lowercase();
    e.contains("already been deleted")
        || e.contains("already exists")
        || e.contains("already exist")
        || e.contains("source not added: the name")
}

/// The source names in the copy's `s7asrcom` tables, live and deleted; a deleted record is
/// invisible to STEP 7's Sources folder but still takes its name when a source is added.
pub(super) struct SourceRecords {
    pub(super) live: BTreeSet<String>,
    pub(super) deleted: BTreeSet<String>,
}

fn name_field(record: &sclbench_s7p::Record) -> Option<String> {
    let (_, value) = record
        .fields
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("NAME"))?;
    match value {
        Value::Bytes(b) | Value::Number(b) => Some(String::from_utf8_lossy(b).trim().to_string()),
        Value::MemoPointer { .. } => None,
    }
    .filter(|s| !s.is_empty())
}

pub(super) fn source_record_names(project: &Path) -> SourceRecords {
    let mut records = SourceRecords {
        live: BTreeSet::new(),
        deleted: BTreeSet::new(),
    };
    let Ok(entries) = std::fs::read_dir(project) else {
        return records;
    };
    let Some(top) = entries.filter_map(Result::ok).map(|e| e.path()).find(|p| {
        p.is_dir()
            && p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("s7asrcom"))
    }) else {
        return records;
    };
    let Ok(dirs) = std::fs::read_dir(&top) else {
        return records;
    };
    for dir in dirs
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
    {
        let Ok(files) = std::fs::read_dir(&dir) else {
            continue;
        };
        let Some(table) = files.filter_map(Result::ok).map(|e| e.path()).find(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("S7CONTAI.DBF"))
        }) else {
            continue;
        };
        let Ok(bytes) = std::fs::read(&table) else {
            continue;
        };
        if let Ok(dbf) = Dbf::parse(&bytes) {
            for record in &dbf.records {
                if let Some(name) = name_field(record) {
                    match record.deleted {
                        true => {
                            records.deleted.insert(name);
                        }
                        false => {
                            records.live.insert(name);
                        }
                    }
                }
            }
        }
    }
    records
}

/// The error of a source that could not be added, with the cause in the copy named and what
/// to do when the cause is a deleted source record or a name still held by a source.
fn diagnose_add_error(error: &str, tried: &[String], records: &SourceRecords) -> String {
    if !name_taken(error) {
        return error.to_string();
    }
    for name in tried {
        if let Some(deleted) = records
            .deleted
            .iter()
            .find(|d| d.eq_ignore_ascii_case(name))
        {
            return format!(
                "{error}; the copy's s7asrcom\\S7CONTAI.DBF has a deleted source record named {deleted} that still takes the name: remove it in SIMATIC Manager (Sources) or add the source under another name"
            );
        }
        if let Some(live) = records.live.iter().find(|l| l.eq_ignore_ascii_case(name)) {
            return format!(
                "{error}; the copy's Sources folder has a source named {live} that could not be replaced (is it open in an editor?): close it or add the source under another name"
            );
        }
    }
    format!(
        "{error}; the copy's s7asrcom\\S7CONTAI.DBF or Sources folder already holds this source name (a deleted record or a source not listed): remove it in SIMATIC Manager (Sources) or add the source under another name"
    )
}

impl Import<'_> {
    /// The last line whose source names each block, from the build's symbols and sources.
    fn later_references(&mut self, order: &Order) {
        self.later_refs.clear();
        let sdf = std::fs::read(self.req.build.join(super::SYMBOLS)).unwrap_or_default();
        let symbols = super::order::block_symbols(&crate::blocks::decode_cp1252(&sdf));
        for (pos, line) in order.lines.iter().enumerate() {
            let file = match &line.how {
                How::Source { file, .. } => file.clone(),
                How::Generate | How::GenerateOther => format!("generated\\{}.awl", line.block),
                _ => continue,
            };
            let Ok(bytes) = std::fs::read(self.req.path_of(&file)) else {
                continue;
            };
            let text = crate::blocks::decode_cp1252(&bytes);
            for name in super::order::references(&text, &symbols) {
                let last = self.later_refs.entry(name).or_insert(pos);
                *last = (*last).max(pos);
            }
        }
    }

    fn called_later(&self, name: &str, pos: usize) -> bool {
        self.later_refs.get(name).is_some_and(|&last| last > pos)
    }

    /// Every line of the order in its place: the copies counted, the `restore` ones copied, the
    /// sources batched and compiled.
    pub(super) fn compile_order(&mut self, order: &Order) {
        let total = (order.lines.iter())
            .filter(|l| match &l.how {
                How::Source { .. } => true,
                How::Generate | How::GenerateOther => {
                    !self.unwritten.contains_key(&l.block) && self.has(&l.block)
                }
                _ => false,
            })
            .count();
        self.meter = (0, total);
        progress::step(Phase::Compile, Some(0), total);
        self.later_references(order);
        let mut pending = Pending::default();
        for (pos, line) in order.lines.iter().enumerate() {
            if self.session_ended() {
                return;
            }
            let name = line.block.clone();
            let entry = match &line.how {
                How::Copy | How::Library | How::CopyOther => {
                    self.counts.kept += 1;
                    if !self.rec.has(&name) {
                        self.rec.record(&name, "kept", line.how.verb());
                    }
                    continue;
                }
                // removed after every compile, at the end
                How::Drop => continue,
                How::Restore => {
                    self.set_block(&name);
                    self.restore_line(&name);
                    if self.session_ended() {
                        return;
                    }
                    continue;
                }
                // a generated source compiles like the build's own, its block marked to be
                // put back at the end
                How::Generate | How::GenerateOther => {
                    self.counts.kept += 1;
                    if let Some(why) = self.unwritten.get(&name).cloned() {
                        self.say(&format!("{name} generated: {why}"));
                        self.rec.record(&name, "kept", format!("generated: {why}"));
                        continue;
                    }
                    if !self.has(&name) {
                        self.say(&format!("{name} generated: not in the project"));
                        self.rec
                            .record(&name, "kept", "generated: not in the project");
                        continue;
                    }
                    Entry {
                        file: format!("generated\\{name}.awl"),
                        block: name.clone(),
                        mark: Mark::Generate,
                        pos,
                    }
                }
                How::Source { file, put_back } => Entry {
                    block: name.clone(),
                    file: file.clone(),
                    mark: if *put_back {
                        Mark::Original
                    } else {
                        Mark::Plain
                    },
                    pos,
                },
            };
            let path = self.req.path_of(&entry.file);
            let Ok(text) = std::fs::read(&path) else {
                self.say(&format!("{name} MISSING SOURCE {}", entry.file));
                self.fail_block(&name, format!("MISSING SOURCE {}", entry.file));
                self.count_one(&name);
                continue;
            };
            let size = text.len() as u64;
            let debug = debug_bytes(&entry.file, &text, size);
            if pending.breaks(&entry, size, debug, self.req.batch_bytes) {
                self.flush(&mut pending);
                if self.session_ended() {
                    return;
                }
            }
            pending.push(entry, size, debug);
        }
        self.flush(&mut pending);
    }

    fn flush(&mut self, pending: &mut Pending) {
        if self.session_ended() {
            return;
        }
        let items = std::mem::take(pending).items;
        if !items.is_empty() {
            self.compile_batch(items);
        }
    }

    /// One more source of the order done (compiled or failed) on the meter.
    fn count_one(&mut self, block: &str) {
        self.meter.0 += 1;
        progress::step(Phase::Compile, Some(self.meter.0), self.meter.1);
        progress::item(block);
    }

    /// A compile counted: every 40th starts the compiler afresh (it keeps each source it
    /// compiled open, and past a hundred or so writes no block: oracle lift gate rounds).
    pub(super) fn count_compile(&mut self) {
        self.compiles += 1;
        if self.compiles.is_multiple_of(40) {
            self.fresh_next = true;
        }
    }

    /// A source compiled, `E_FAIL` tried again up to twice with the compiler started afresh (a
    /// compiler kept open answers it now and then, liftgate14); the blocks read after it. `ok`
    /// or STEP 7's answer.
    pub(super) fn compile_source(&mut self, name: &str) -> String {
        let mut fresh = std::mem::take(&mut self.fresh_next);
        let mut st = String::new();
        for _ in 0..3 {
            let result = self
                .s7
                .compile_source(&self.program, name, fresh, &self.out);
            if self.session_ended() {
                return self.fatal();
            }
            match result {
                Ok(()) => {
                    st = "ok".into();
                    break;
                }
                Err(e) => st = e,
            }
            if !st.contains("E_FAIL") {
                break;
            }
            fresh = true;
        }
        self.reread();
        st
    }

    /// Before a compile: the blocks removed, or with `compile_over` kept and their code stamps
    /// taken (removed when the project's files cannot be read) (a block compiled over keeps its interface stamp when the interface is the same).
    fn clear_for(&mut self, names: &[String]) -> Option<BTreeMap<String, Vec<u8>>> {
        if self.session_ended() {
            return None;
        }
        if !self.req.compile_over {
            let _ = self.remove_blocks(names);
            return None;
        }
        let held: Vec<String> = (names.iter()).filter(|n| self.has(n)).cloned().collect();
        let facts = self.s7.code_facts(&self.program, &held);
        if self.session_ended() {
            return None;
        }
        match facts {
            Ok(facts) => Some(facts.into_iter().map(|(b, f)| (b, f.code_stamp)).collect()),
            // without the stamps a block not written could not be told: removed first
            Err(e) => {
                self.say(&format!(
                    "WARNING the blocks' stamps not read ({e}): removed first"
                ));
                let _ = self.remove_blocks(names);
                None
            }
        }
    }

    /// After a compile over kept blocks: those whose code stamp did not move were not written,
    /// and go, as if removed before.
    fn drop_unwritten(&mut self, before: Option<BTreeMap<String, Vec<u8>>>) {
        if self.session_ended() {
            return;
        }
        let Some(before) = before else { return };
        let names: Vec<String> = before.keys().cloned().collect();
        let facts = self.s7.code_facts(&self.program, &names);
        if self.session_ended() {
            return;
        }
        let after = match facts {
            Ok(f) => f,
            Err(e) => {
                self.say(&format!(
                    "WARNING the blocks' stamps not read again ({e}): taken as written"
                ));
                return;
            }
        };
        let stale: Vec<String> = (before.into_iter())
            .filter(|(b, stamp)| after.get(b).is_none_or(|f| &f.code_stamp == stamp))
            .map(|(b, _)| b)
            .collect();
        let _ = self.remove_blocks(&stale);
    }

    /// Adds a source under `name`. STEP 7 also reserves the source *file*
    /// object by the path's basename (`Source file object with this name
    /// already exists`): a name that differs from the file's stem -- a
    /// generated `gen_FB34` or an alternative `FB34_1` for a source still
    /// held as `fb34` -- is staged as a copy whose basename is that name.
    fn add_named(&mut self, name: &str, path: &Path, e: &Entry) -> Result<(), String> {
        let norm = |p: &str| p.rsplit(['\\', '/']).next().unwrap_or(p).to_owned();
        let shown = path.to_string_lossy();
        let base = norm(&shown);
        let stem = Path::new(&base)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if stem.eq_ignore_ascii_case(name) {
            return self.s7.add_source(&self.program, name, path, &self.out);
        }
        let filebase = norm(&e.file);
        let ext = Path::new(&filebase)
            .extension()
            .and_then(|s| s.to_str())
            .filter(|_| e.file.contains('.'))
            .map(|x| format!(".{x}"))
            .unwrap_or_default();
        let dir = self.out.join("alternate");
        std::fs::create_dir_all(&dir)
            .map_err(|err| format!("{name}: no folder for the alternate source: {err}"))?;
        let safe: String = name
            .chars()
            .map(|c| match c {
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
                c => c,
            })
            .collect();
        let file = dir.join(format!("{safe}{ext}"));
        std::fs::copy(path, &file).map_err(|err| {
            format!(
                "{name}: source not added: copying {} to {}: {err}",
                path.display(),
                file.display()
            )
        })?;
        self.s7.add_source(&self.program, name, &file, &self.out)
    }

    /// The block's own source added (not compiled), under the first name STEP 7 takes: that
    /// name, or why none. A name STEP 7 still reserves after a deleted source record is
    /// avoided in the copy by a short name after the block, as the source's name does not
    /// reach the compiled block.
    fn add_own(&mut self, e: &Entry) -> Result<String, String> {
        let path = self.req.path_of(&e.file);
        let records = source_record_names(&self.req.project);
        let mut why = String::new();
        let mut taken = false;
        let mut tried: Vec<String> = Vec::new();
        for base in own_names(e) {
            if tried.iter().any(|t| t.eq_ignore_ascii_case(&base)) {
                continue;
            }
            tried.push(base.clone());
            match self.add_named(&base, &path, e) {
                Ok(()) => return Ok(base),
                Err(w) => {
                    taken |= name_taken(&w);
                    why = w;
                }
            }
        }
        if taken {
            let short: String = e.block.chars().take(16).collect();
            for n in 1..=32 {
                let alt = format!("{short}_{n}");
                if tried.iter().any(|t| t.eq_ignore_ascii_case(&alt))
                    || records.deleted.iter().any(|d| d.eq_ignore_ascii_case(&alt))
                    || records.live.iter().any(|l| l.eq_ignore_ascii_case(&alt))
                {
                    continue;
                }
                tried.push(alt.clone());
                match self.add_named(&alt, &path, e) {
                    Ok(()) => {
                        self.say(&format!(
                            "{}: source named {alt} (the name was taken: {why})",
                            e.block
                        ));
                        return Ok(alt);
                    }
                    Err(w) => {
                        taken = name_taken(&w);
                        why = w;
                        if !taken {
                            break;
                        }
                    }
                }
            }
        }
        Err(diagnose_add_error(&why, &tried, &records))
    }

    /// Why the block STEP 7 lists differs from what the source planned, when it does: the
    /// source's language and its header's `VERSION`, `AUTHOR` and `FAMILY` are the block's.
    fn delivery_mismatch(&self, e: &Entry) -> Option<String> {
        let held = self.held.get(&e.block)?;
        if !is_code_block(&e.block) {
            return None;
        }
        let file = e.file.rsplit(['\\', '/']).next().unwrap_or(&e.file);
        let ext = file
            .rsplit_once('.')
            .map(|(_, x)| x.to_ascii_lowercase())
            .unwrap_or_default();
        let expected = match ext.as_str() {
            "scl" => Language::Scl,
            "awl" | "stl" => Language::Stl,
            _ => return None,
        };
        let text = crate::blocks::decode(&std::fs::read(self.req.path_of(&e.file)).ok()?);
        let plan = planned_header(&text);
        let delivered = match held.language {
            Some(language) => language,
            None if held.is_scl => Language::Scl,
            None => Language::Stl,
        };
        let mut diffs = Vec::new();
        if delivered != expected {
            diffs.push(format!(
                "language {}->{}",
                language_name(expected),
                language_name(delivered)
            ));
        }
        for (label, planned, got) in [
            ("FAMILY", plan.family.as_deref(), held.family.as_str()),
            ("AUTHOR", plan.author.as_deref(), held.author.as_str()),
            ("VERSION", plan.version.as_deref(), held.version.as_str()),
        ] {
            if let Some(planned) = planned
                && planned != got
            {
                diffs.push(format!("{label} '{planned}'->'{got}'"));
            }
        }
        if diffs.is_empty() {
            return None;
        }
        Some(format!(
            "source is {}, the block delivered as {}: {}",
            language_name(expected),
            language_name(delivered),
            diffs.join("; ")
        ))
    }

    /// Whether the source of `e` has statements after `BEGIN` (a stub or declarations
    /// only has none: its empty compiled body is expected).
    fn source_has_statements(&self, e: &Entry) -> bool {
        let Ok(bytes) = std::fs::read(self.req.path_of(&e.file)) else {
            return false;
        };
        has_statements_after_begin(&crate::blocks::decode_cp1252(&bytes))
    }

    /// The written blocks of `entries` whose source has statements after `BEGIN` but whose code
    /// is empty, and the FB/FC blocks whose source declares anything but whose interface record
    /// is empty. A DB is never checked: its assignments after `BEGIN` are data, not code.
    fn written_defects(&mut self, entries: &[Entry]) -> (BTreeSet<String>, BTreeSet<String>) {
        let mut code_candidates = Vec::new();
        let mut interface_candidates = Vec::new();
        for e in entries {
            if !self.has(&e.block) {
                continue;
            }
            if is_code_block(&e.block) && self.source_has_statements(e) {
                code_candidates.push(e.block.clone());
            }
            if is_fb_fc(&e.block)
                && let Ok(bytes) = std::fs::read(self.req.path_of(&e.file))
                && crate::blocks::source_declares(&crate::blocks::decode_cp1252(&bytes))
            {
                interface_candidates.push(e.block.clone());
            }
        }
        if code_candidates.is_empty() && interface_candidates.is_empty() {
            return (BTreeSet::new(), BTreeSet::new());
        }
        let mut names: Vec<String> = code_candidates.clone();
        names.extend(interface_candidates.iter().cloned());
        names.sort();
        names.dedup();
        let facts = self.s7.code_facts(&self.program, &names);
        if self.session_ended() {
            return (BTreeSet::new(), BTreeSet::new());
        }
        match facts {
            Ok(facts) => (
                code_candidates
                    .into_iter()
                    .filter(|b| facts.get(b).is_none_or(|f| f.code.is_empty()))
                    .collect(),
                interface_candidates
                    .into_iter()
                    .filter(|b| {
                        facts
                            .get(b)
                            .is_none_or(|f| sclbench_mc7::interface_is_empty(&f.interface))
                    })
                    .collect(),
            ),
            Err(why) => {
                self.say(&format!(
                    "WARNING the blocks' code and interfaces not read after compiling (empty bodies and interfaces not checked): {why}"
                ));
                (BTreeSet::new(), BTreeSet::new())
            }
        }
    }

    /// A source whose block was written with an empty interface record: failed, with the
    /// compiler's messages read from the pane, the block removed and the original put back.
    fn fail_empty_interface(&mut self, e: &Entry, source_name: &str, source_file: Option<&Path>) {
        let name = &e.block;
        let errors = step7::read_compile_errors(&self.out, source_name);
        let note = if errors.is_empty() {
            let (said, reason) = self.no_message_pane(source_name);
            self.say(&format!("  {name} {said}"));
            reason
        } else {
            let lines = match source_file {
                Some(file) if errors.iter().any(|e| e.line.is_some()) => step7::source_lines(file),
                _ => Vec::new(),
            };
            self.say_compiler_errors(name, &errors, &lines).join("; ")
        };
        let _ = self.remove_blocks(std::slice::from_ref(name));
        let back = self.restore(name, self.other_set.contains_key(name));
        self.fail_block(name, "the interface record is empty");
        self.count_one(name);
        let suffix = if note.is_empty() {
            String::new()
        } else {
            format!(": {note}")
        };
        self.say(&format!(
            "{name} FAILED ({}): the interface record is empty{suffix}{back}",
            e.file
        ));
    }

    /// A source with statements compiled to an empty block: failed, the empty block removed
    /// and the original put back.
    fn fail_empty_body(&mut self, e: &Entry) {
        let name = &e.block;
        let _ = self.remove_blocks(std::slice::from_ref(name));
        let back = self.restore(name, self.other_set.contains_key(name));
        self.fail_block(name, "compiled to an empty body");
        self.count_one(name);
        self.say(&format!(
            "{name} FAILED ({}): compiled to an empty body{back}",
            e.file
        ));
    }

    /// A line whose block is written.
    fn compiled(&mut self, e: &Entry) {
        let name = &e.block;
        self.present(std::slice::from_ref(&e.block));
        self.count_one(name);
        let mismatch = self.delivery_mismatch(e);
        if e.mark == Mark::Generate {
            self.generated.push(name.clone());
            match mismatch {
                Some(why) => {
                    self.say(&format!("{name} generated: ok; not as planned: {why}"));
                    self.rec.record(
                        name,
                        "kept",
                        format!("generated: ok; not as planned: {why}"),
                    );
                }
                None => {
                    self.say(&format!("{name} generated: ok"));
                    self.rec.record(name, "kept", "generated: ok");
                }
            }
            return;
        }
        self.counts.compiled += 1;
        match mismatch {
            Some(why) => {
                self.say(&format!("{name} ok ({}): not as planned: {why}", e.file));
                self.rec.record(
                    name,
                    "compiled",
                    format!("{}; not as planned: {why}", e.file),
                );
            }
            None => {
                self.say(&format!("{name} ok ({})", e.file));
                self.rec.record(name, "compiled", e.file.clone());
            }
        }
        if e.mark == Mark::Original {
            self.generated.push(name.clone());
            self.original_lines.insert(name.clone());
        }
    }

    /// The compiler's messages for a source that wrote no block, said under it with the source
    /// line each points at, and joined in one note; when the pane could not be read or holds no
    /// message of this source, that is said and returned as the note. At most
    /// [`MAX_COMPILER_MESSAGES`] are kept, followed by the count not listed.
    fn compile_errors(&mut self, block: &str, source: &str, file: &Path) -> Option<String> {
        let errors = step7::read_compile_errors(&self.out, source);
        if errors.is_empty() {
            let (said, reason) = self.no_message_pane(source);
            self.say(&format!("  {block} {said}"));
            return Some(reason);
        }
        let lines = match errors.iter().any(|e| e.line.is_some()) {
            true => step7::source_lines(file),
            false => Vec::new(),
        };
        let seen = self.say_compiler_errors(block, &errors, &lines);
        Some(seen.join("; "))
    }

    /// What to say when a source's compile pane held no message: the log text and the note
    /// that goes into the failure reason, as an ordinary compile does.
    pub(super) fn no_message_pane(&self, source: &str) -> (String, String) {
        if self.out.join(step7::COMPILE_OUTPUT_FILE).is_file() {
            let why = format!("the compile pane holds no messages for source {source}");
            (format!("error pane: {why}"), why)
        } else {
            let why = step7::read_compile_pane_error(&self.out)
                .unwrap_or_else(|| format!("STEP 7 gave no error pane for source {source}"));
            let note = format!("error pane not read: {why}");
            (note.clone(), note)
        }
    }

    /// Logs `errors` under `block` with their source lines, at most
    /// [`MAX_COMPILER_MESSAGES`], and returns the messages said.
    pub(super) fn say_compiler_errors(
        &mut self,
        block: &str,
        errors: &[step7::CompileError],
        lines: &[String],
    ) -> Vec<String> {
        let mut seen: Vec<String> = Vec::new();
        let mut total = 0usize;
        for e in errors {
            total += 1;
            if seen.len() >= MAX_COMPILER_MESSAGES {
                continue;
            }
            let line = e.line.and_then(|n| step7::source_line(lines, n));
            let e = e.format_with_source_line(line);
            if !seen.contains(&e) {
                seen.push(e);
            }
        }
        if total > MAX_COMPILER_MESSAGES {
            seen.push(format!(
                "{} more compiler messages not listed",
                total - MAX_COMPILER_MESSAGES
            ));
        }
        for e in &seen {
            self.say(&format!("  {block} error: {e}"));
        }
        seen
    }

    /// One source alone: its own source added, its block removed only now (compiling over a
    /// block, the SCL compiler asks in a dialog whether to overwrite it), compiled.
    fn compile_one(&mut self, e: Entry) {
        let (name, file) = (e.block.clone(), e.file.clone());
        self.set_block(&name);
        self.pending_absent(std::slice::from_ref(&name));
        if self.session_ended() {
            return;
        }
        self.count_compile();
        let added = self.add_own(&e);
        if self.session_ended() {
            return;
        }
        let base = match added {
            Ok(base) => base,
            Err(why) => {
                self.say(&format!(
                    "{name} NOT ADDED ({file}): {why}; the block stays as it was"
                ));
                self.fail_block(&name, format!("NOT ADDED ({file}): {why}"));
                self.count_one(&name);
                return;
            }
        };
        let over = self.clear_for(std::slice::from_ref(&name));
        if self.session_ended() {
            return;
        }
        let mut st = self.compile_source(&base);
        if self.session_ended() {
            return;
        }
        self.drop_unwritten(over);
        if self.session_ended() {
            return;
        }
        // an open compiler can answer ok and write nothing (liftgate16b): once more, afresh
        if st == "ok" && !self.has(&name) {
            self.fresh_next = true;
            let again = self.compile_source(&base);
            if self.session_ended() {
                return;
            }
            if again != "ok" {
                st = again;
            }
        }
        let source_file = self.req.path_of(&file);
        let error_note = match !self.has(&name) {
            true => self.compile_errors(&name, &base, &source_file),
            false => None,
        };
        if self.has(&name) {
            let (empty_code, empty_interface) = self.written_defects(std::slice::from_ref(&e));
            if self.session_ended() {
                return;
            }
            if empty_interface.contains(&name) {
                return self.fail_empty_interface(&e, &base, Some(&source_file));
            }
            if empty_code.contains(&name) {
                return self.fail_empty_body(&e);
            }
            return self.compiled(&e);
        }
        if e.mark == Mark::Generate {
            return self.generated_wrote_none(e);
        }
        let has_messages = error_note.is_some();
        let note = error_note.unwrap_or_else(|| match st.as_str() {
            "ok" => "no block written".into(),
            _ => st.clone(),
        });
        self.fail_block(&name, note);
        self.count_one(&name);
        let said = match st.as_str() {
            "ok" if has_messages => "no block written; compiler messages above".to_string(),
            "ok" => "no block written; open the source in SIMATIC Manager and compile it to see the errors".to_string(),
            _ => st,
        };
        if self.session_ended() {
            return;
        }
        if self.called_later(&name, e.pos) {
            let interface = self.failed_interface(&e);
            if self.session_ended() {
                return;
            }
            match interface {
                Ok(()) => {
                    self.say(&format!(
                        "{name} FAILED ({file}): {said}; its interface compiled for later sources"
                    ));
                    self.say(&format!(
                        "{name} generated: its interface from its source declarations, its original put back at the end"
                    ));
                    return;
                }
                Err(why) => {
                    self.set_block(&name);
                    let back = self.restore(&name, self.other.is_some());
                    if self.session_ended() {
                        return;
                    }
                    self.say(&format!(
                        "{name} FAILED ({file}): {said}; its interface not compiled ({why}){back}"
                    ));
                    return;
                }
            }
        }
        self.set_block(&name);
        let back = self.restore(&name, self.other.is_some());
        if self.session_ended() {
            return;
        }
        self.say(&format!("{name} FAILED ({file}): {said}{back}"));
    }

    /// A failed source a later order line calls: compile its declarations with an empty body
    /// so that line has the interface; its original goes back at the end.
    fn failed_interface(&mut self, e: &Entry) -> Result<(), String> {
        let source_file = self.req.path_of(&e.file);
        let bytes = std::fs::read(&source_file)
            .map_err(|err| format!("{}: {err}", source_file.display()))?;
        let source = crate::blocks::decode_cp1252(&bytes);
        let stub = super::generated::source_stub(&source)?;
        let dir = self.req.build.join("generated_late");
        std::fs::create_dir_all(&dir).map_err(|err| format!("{}: {err}", dir.display()))?;
        super::generated::put(&dir, &e.block, &stub)?;
        let entry = Entry {
            block: e.block.clone(),
            file: format!("generated_late\\{}.awl", e.block),
            mark: Mark::Generate,
            pos: e.pos,
        };
        self.set_block(&e.block);
        self.pending_absent(std::slice::from_ref(&e.block));
        if self.session_ended() {
            return Err(self.fatal());
        }
        self.count_compile();
        let added = self.add_own(&entry);
        if self.session_ended() {
            return Err(self.fatal());
        }
        let base = added?;
        let over = self.clear_for(std::slice::from_ref(&e.block));
        if self.session_ended() {
            return Err(self.fatal());
        }
        let mut st = self.compile_source(&base);
        if self.session_ended() {
            return Err(self.fatal());
        }
        self.drop_unwritten(over);
        if self.session_ended() {
            return Err(self.fatal());
        }
        if st == "ok" && !self.has(&e.block) {
            self.fresh_next = true;
            let again = self.compile_source(&base);
            if self.session_ended() {
                return Err(self.fatal());
            }
            if again != "ok" {
                st = again;
            }
        }
        if self.has(&e.block) {
            self.generated.push(e.block.clone());
            return Ok(());
        }
        Err(match st.as_str() {
            "ok" => "its interface wrote no block".into(),
            _ => st,
        })
    }

    /// A generated source that compiles with every block there to no block (a real upload's FC
    /// calls SFB 13 with DBs the upload holds as global DBs): its declarations with an empty
    /// body give the sources calling it its interface; its original goes back at the end.
    fn generated_wrote_none(&mut self, e: Entry) {
        let name = e.block.clone();
        if self.session_ended() {
            return;
        }
        let stub_file = format!("generated\\{name}.stub.awl");
        if e.file != stub_file {
            let decl = super::generated::Decl::of(&self.req.build, &name);
            let why = "the generated source wrote no block";
            let dir = self.req.build.join("generated");
            let stub = super::generated::stub(&name, &decl, why)
                .and_then(|t| super::generated::put(&dir, &format!("{name}.stub"), &t));
            if stub.is_ok() {
                self.say(&format!(
                    "{name} generated: {why}; written from the build's declarations, the body empty"
                ));
                return self.compile_one(Entry {
                    file: stub_file,
                    ..e
                });
            }
        }
        self.set_block(&name);
        let back = self.restore(&name, self.other_set.contains_key(&name));
        if self.session_ended() {
            return;
        }
        self.say(&format!(
            "{name} generated: the generated source wrote no block{back}"
        ));
        self.rec.record(&name, "kept", "generated: wrote no block");
        self.count_one(&name);
    }

    /// The batch's file: its sources one after another, each ended by a line break; each
    /// block's half-open line range in the file as the compiler counts lines.
    fn write_batch(&mut self, items: &[Entry]) -> Result<Batch, String> {
        self.batch_no += 1;
        let dir = self.req.build.join("batch");
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let base = format!("batch{:03}", self.batch_no);
        let file = dir.join(format!("{base}{}", items[0].extension()));
        let mut bytes = Vec::new();
        let mut spans = Vec::new();
        let mut line = 1u32;
        for e in items {
            let path = self.req.path_of(&e.file);
            let text = std::fs::read(&path).map_err(|x| format!("{}: {x}", path.display()))?;
            let start = line;
            bytes.extend(&text);
            bytes.extend(b"\r\n");
            let newlines =
                u32::try_from(bytes.iter().filter(|&&b| b == b'\n').count()).unwrap_or(u32::MAX);
            line = newlines.saturating_add(1);
            spans.push((e.block.clone(), start, line));
        }
        std::fs::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(Batch { base, file, spans })
    }

    /// The blocks of `left` whose line range in the batch holds a compiler error line.
    fn error_blocks(&mut self, batch: &Batch, left: &[Entry]) -> BTreeSet<String> {
        let lines: Vec<u32> = step7::read_compile_errors(&self.out, &batch.base)
            .into_iter()
            .filter_map(|e| e.line)
            .collect();
        let mut bad = BTreeSet::new();
        if lines.is_empty() {
            return bad;
        }
        for e in left {
            let Some((_, start, end)) = batch.spans.iter().find(|(b, _, _)| b == &e.block) else {
                continue;
            };
            if lines.iter().any(|l| l >= start && l < end) {
                bad.insert(e.block.clone());
            }
        }
        bad
    }

    /// Consecutive sources of one kind as one source; see the module's words.
    pub(super) fn compile_batch(&mut self, items: Vec<Entry>) {
        if self.session_ended() {
            return;
        }
        if items.len() == 1 {
            return self.compile_one(items.into_iter().next().expect("one item"));
        }
        let blocks: Vec<String> = items.iter().map(|e| e.block.clone()).collect();
        if let Some(last) = blocks.last() {
            self.set_block(last);
        }
        self.pending_absent(&blocks);
        let batch = match self.write_batch(&items) {
            Ok(b) => b,
            Err(why) => {
                self.say(&format!(
                    "batch batch{:03} not written: {why}; its sources compile alone",
                    self.batch_no
                ));
                return items.into_iter().for_each(|e| self.compile_one(e));
            }
        };
        self.count_compile();
        let added = self
            .s7
            .add_source(&self.program, &batch.base, &batch.file, &self.out);
        if self.session_ended() {
            return;
        }
        if let Err(why) = added {
            self.say(&format!(
                "batch {} not added: {why}; its sources compile alone",
                batch.base
            ));
            return items.into_iter().for_each(|e| self.compile_one(e));
        }
        let base = batch.base.clone();
        let over = self.clear_for(&blocks);
        if self.session_ended() {
            return;
        }
        let st = self.compile_source(&base);
        if self.session_ended() {
            return;
        }
        self.drop_unwritten(over);
        if self.session_ended() {
            return;
        }
        let (written, left): (Vec<Entry>, Vec<Entry>) =
            items.iter().cloned().partition(|e| self.has(&e.block));
        self.say(&format!(
            "batch {base} of {}: {st}, not written {}",
            items.len(),
            left.len()
        ));
        if !left.is_empty() {
            let removed = self.s7.remove_source(&self.program, &base, &self.out);
            if self.session_ended() {
                return;
            }
            let _ = removed;
            if !written.is_empty() {
                // the source as it compiled, without the blocks it did not write
                let part = self.write_batch(&written).and_then(|part| {
                    (self
                        .s7
                        .add_source(&self.program, &part.base, &part.file, &self.out))
                    .map(|()| part.base)
                });
                if self.session_ended() {
                    return;
                }
                if let Err(why) = part {
                    self.say(&format!("  batch of the written blocks not added: {why}"));
                }
            }
        }
        let (empty_code, empty_interface) = self.written_defects(&written);
        if self.session_ended() {
            return;
        }
        for e in &written {
            if self.session_ended() {
                return;
            }
            if empty_interface.contains(&e.block) {
                self.fail_empty_interface(e, &base, None);
                continue;
            }
            if empty_code.contains(&e.block) {
                self.fail_empty_body(e);
                continue;
            }
            if self.req.source_per_block
                && let Err(why) = self.add_own(e)
            {
                self.say(&format!("  {}: its own source not added ({why})", e.block));
            }
            self.compiled(e);
        }
        if self.session_ended() {
            return;
        }
        if left.is_empty() {
            return;
        }
        let bad = self.error_blocks(&batch, &left);
        if !bad.is_empty() {
            self.say(&format!(
                "  batch {}: error lines name {}; compiled alone, the other {} in batches between them",
                batch.base,
                bad.len(),
                left.len() - bad.len()
            ));
            // the order's own sequence: a block alone may name any block before it, and one
            // not compiled yet is an error of its own ("No PLC type description found")
            let mut before = Vec::new();
            for e in left {
                if !bad.contains(&e.block) {
                    before.push(e);
                    continue;
                }
                if !before.is_empty() {
                    self.compile_batch(std::mem::take(&mut before));
                }
                self.compile_one(e);
            }
            if !before.is_empty() {
                self.compile_batch(before);
            }
            return;
        }
        if !written.is_empty() {
            return self.compile_batch(left);
        }
        if left.len() == 1 {
            return self.compile_one(left.into_iter().next().expect("one item"));
        }
        let mut left = left;
        let second = left.split_off(left.len().div_ceil(2));
        self.compile_batch(left);
        self.compile_batch(second);
    }
}

/// A block whose language a source header plans (a code block, not a DB or UDT).
fn is_code_block(name: &str) -> bool {
    let head: String = name
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    matches!(head.to_ascii_uppercase().as_str(), "FC" | "FB" | "OB")
}

/// An FB or FC, the blocks whose interface record has declarations.
fn is_fb_fc(name: &str) -> bool {
    let head: String = name
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    matches!(head.to_ascii_uppercase().as_str(), "FC" | "FB")
}

fn language_name(language: Language) -> String {
    match language {
        Language::Stl => "STL".into(),
        Language::Lad => "LAD".into(),
        Language::Fbd => "FBD".into(),
        Language::Scl => "SCL".into(),
        Language::Db => "DB".into(),
        Language::Other(n) => format!("language {n}"),
    }
}

/// The header fields a source names the block it compiles with, before its declarations.
#[derive(Default)]
struct PlannedHeader {
    version: Option<String>,
    author: Option<String>,
    family: Option<String>,
}

/// A header attribute value: a single-quoted SCL string with `$$` for `$` and `$'` for `'`
/// (so a quoted `'E-DEMO'` equals the record's `E-DEMO`), else its first word.
fn attribute_value(value: &str) -> String {
    let Some(rest) = value.strip_prefix('\'') else {
        return value.split_whitespace().next().unwrap_or("").to_string();
    };
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '\'' => break,
            '$' => match chars.next() {
                Some('$') => out.push('$'),
                Some('\'') => out.push('\''),
                Some(other) => {
                    out.push('$');
                    out.push(other);
                }
                None => out.push('$'),
            },
            _ => out.push(c),
        }
    }
    out
}

fn planned_header(text: &str) -> PlannedHeader {
    let mut plan = PlannedHeader::default();
    for line in text.lines().map(str::trim).skip(1) {
        let upper = line.to_ascii_uppercase();
        if upper.starts_with("VAR")
            || upper == "BEGIN"
            || upper.starts_with("STRUCT")
            || upper.starts_with("NETWORK")
        {
            break;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = attribute_value(value.trim());
        match key.trim().to_ascii_uppercase().as_str() {
            "VERSION" => plan.version = Some(value),
            "AUTHOR" => plan.author = Some(value),
            "FAMILY" => plan.family = Some(value),
            _ => {}
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(block: &str, file: &str) -> Entry {
        Entry {
            block: block.into(),
            file: file.into(),
            mark: Mark::Plain,
            pos: 0,
        }
    }

    #[test]
    fn quoted_header_values_read_as_the_record_has_them() {
        let header = "FUNCTION FC1 : VOID\nAUTHOR : 'A$'B'\nFAMILY : 'E-DEMO'\nNAME : 'A$$B'\nVERSION : '1.2'\nBEGIN\n";
        let plan = planned_header(header);
        assert_eq!(plan.author.as_deref(), Some("A'B"));
        assert_eq!(plan.family.as_deref(), Some("E-DEMO"));
        assert_eq!(plan.version.as_deref(), Some("1.2"));
        assert_eq!(attribute_value("'A$$B'"), "A$B");
        assert_eq!(attribute_value("Plain"), "Plain");
    }

    #[test]
    fn what_starts_a_new_batch() {
        let mut p = Pending::default();
        assert!(!p.breaks(&entry("FC1", "fc1.scl"), 10, 10, 100));
        p.push(entry("FC1", "fc1.scl"), 10, 10);
        let table = [
            (entry("FC2", "fc2.scl"), 10, 10, false),
            (entry("DB2", "db2.awl"), 10, 0, true),
            (entry("FC2", "fc2.scl"), 91, 0, true),
            (entry("FC2", "fc2.scl"), 10, DEBUG_BYTES, true),
            (entry("FC1", "fc1b.scl"), 1, 0, true),
            (entry("FC3", "FC3.SCL"), 1, 0, false),
        ];
        for (e, size, debug, want) in table {
            assert_eq!(p.breaks(&e, size, debug, 100), want, "{e:?} {size} {debug}");
        }
    }

    fn source_dbf(rows: &[(bool, &str)]) -> Vec<u8> {
        let header = 32 + 32 + 1;
        let record = 1 + 24;
        let mut b = vec![0u8; 32];
        b[0] = 3;
        b[4..8].copy_from_slice(&(rows.len() as u32).to_le_bytes());
        b[8..10].copy_from_slice(&(header as u16).to_le_bytes());
        b[10..12].copy_from_slice(&(record as u16).to_le_bytes());
        let mut field = [0u8; 32];
        field[..4].copy_from_slice(b"NAME");
        field[11] = b'C';
        field[16] = 24;
        b.extend(field);
        b.push(0x0d);
        for (deleted, name) in rows {
            let mut row = vec![b' '; record];
            if *deleted {
                row[0] = b'*';
            }
            let n = name.as_bytes();
            row[1..1 + n.len()].copy_from_slice(n);
            b.extend(row);
        }
        b
    }

    #[test]
    fn deleted_source_records_are_seen_and_named_in_the_error() {
        let dir =
            std::env::temp_dir().join(format!("s7daemon-source-records-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let container = dir.join("s7asrcom").join("00000001");
        std::fs::create_dir_all(&container).unwrap();
        std::fs::write(
            container.join("S7CONTAI.DBF"),
            source_dbf(&[(true, "db7"), (false, "FC1")]),
        )
        .unwrap();
        let records = source_record_names(&dir);
        assert!(records.deleted.contains("db7"));
        assert!(records.live.contains("FC1"));
        let why =
            "DB7: source not added: Add failed: 0x80004005 The object has already been deleted.";
        let msg = diagnose_add_error(why, &["DB7".into()], &records);
        assert!(
            msg.contains("deleted source record named db7")
                && msg.contains("remove it in SIMATIC Manager")
                && msg.contains("another name"),
            "{msg}"
        );
        let live = diagnose_add_error(why, &["FC1".into()], &records);
        assert!(
            live.contains("source named FC1") && live.contains("is it open in an editor?"),
            "{live}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn debug_info_of_a_source() {
        let table = [
            ("fc1.scl", "{Scl_CreateDebugInfo := 'n'}\r\nFUNCTION FC1", 0),
            (
                "fc1.scl",
                "{Scl_CreateDebugInfo := 'y'}\r\nFUNCTION FC1",
                40,
            ),
            ("fc1.scl", "FUNCTION FC1", 40),
            ("FC1.SCL", "{scl_createdebuginfo:='N'}", 0),
            ("db1.awl", "DATA_BLOCK DB 1", 0),
        ];
        for (file, text, want) in table {
            assert_eq!(
                debug_bytes(file, text.as_bytes(), 40),
                want,
                "{file} {text}"
            );
        }
        let e = entry("FB5", "sub\\fb5_Motor.scl");
        assert_eq!(own_names(&e), ["fb5_Motor", "FB5"]);
        assert_eq!(e.extension(), ".scl");
        let g = Entry {
            mark: Mark::Generate,
            ..entry("FC2", "generated\\FC2.awl")
        };
        assert_eq!(own_names(&g), ["gen_FC2"]);
    }
}
