//! After the main compile: compiling an SCL or STL source updates the code and interface stamps
//! of the blocks it compiles, but not of the blocks holding or calling them (or using a UDT). A
//! holder/caller/user compiled before what it depends on keeps a time stamp conflict (`sclbench
//! project stamps`). This pass reads the conflicts, recompiles the source (SCL or STL) of each
//! conflicted holder/caller/UDT-user from inner to outer, and regenerates conflicted DBs, repeating
//! until 0 conflicts, no progress, or the round cap.

use super::Import;
use super::compile::{DEBUG_BYTES, SourceRecords, debug_bytes, name_taken, source_record_names};
use super::order::{How, Order};
use crate::progress::{self, Phase};
use crate::s7p_read::CodeFacts;
use crate::step7;
use sclbench_mc7::{InterfaceDiff, interface_note};
use sclbench_stamps::{Kind, Stamps};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Folder inside the build directory for temporary stamp-resolution sources.
const SOURCE_DIR: &str = "stamps";
/// Maximum number of recompile rounds before stopping on cyclic dependencies.
pub(super) const MAX_ROUNDS: usize = 8;
/// Why an instance DB with its FB's interface stamp and only UDT conflicts was skipped.
const SKIP_MATCHING_INSTANCE: &str =
    "not compiled again: its interface stamp matches its FB and its conflicts are only UDTs";

pub(super) type ConflictKey = (String, String, Kind);

#[derive(Debug, Clone)]
pub(super) struct SourceEntry {
    pub block: String,
    pub path: PathBuf,
    pub ext: String,
    pub order_index: usize,
}

/// A temporary stamp source written to disk, ready to add under `name`.
struct PreparedSource {
    name: String,
    file: PathBuf,
    spans: Vec<(String, u32, u32)>,
}

/// The next name STEP 7's source records leave free for a temporary stamp source, with the
/// same basename the source will have on disk.
fn next_free_stamp_name(
    base: &str,
    serial: &mut usize,
    records: &SourceRecords,
    tried: &BTreeSet<String>,
) -> String {
    loop {
        let candidate = match *serial {
            0 => base.to_string(),
            n => format!("{base}_{n}"),
        };
        *serial += 1;
        if tried.iter().any(|t| t.eq_ignore_ascii_case(&candidate)) {
            continue;
        }
        if records
            .live
            .iter()
            .chain(records.deleted.iter())
            .any(|n| n.eq_ignore_ascii_case(&candidate))
        {
            continue;
        }
        return candidate;
    }
}

fn extension_of(file: &str) -> String {
    let name = file.rsplit(['\\', '/']).next().unwrap_or(file);
    match name.rsplit_once('.') {
        Some((_, e)) => format!(".{}", e.to_ascii_lowercase()),
        None => String::new(),
    }
}

/// Orders `targets` from inner (dependencies) to outer (dependents) using `deps` (`user -> used`).
/// Transitive dependencies through non-target blocks are respected; cycles are broken
/// deterministically by `(in_degree, order_index, block)`.
pub(super) fn order_inner_to_outer(
    targets: &[String],
    order_index: &BTreeMap<String, usize>,
    deps: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<String> {
    let target_set: BTreeSet<&str> = targets.iter().map(String::as_str).collect();
    let mut dependents: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut in_degree: BTreeMap<&str, usize> =
        targets.iter().map(|t| (t.as_str(), 0usize)).collect();

    for &u in &target_set {
        let mut visited: BTreeSet<&str> = BTreeSet::new();
        let mut queue: VecDeque<&str> = VecDeque::new();
        if let Some(direct) = deps.get(u) {
            for v in direct {
                if visited.insert(v.as_str()) {
                    queue.push_back(v.as_str());
                }
            }
        }
        while let Some(cur) = queue.pop_front() {
            if cur != u && target_set.contains(cur) && dependents.entry(cur).or_default().insert(u)
            {
                *in_degree.entry(u).or_default() += 1;
            }
            if let Some(nexts) = deps.get(cur) {
                for n in nexts {
                    if visited.insert(n.as_str()) {
                        queue.push_back(n.as_str());
                    }
                }
            }
        }
    }

    let mut remaining: BTreeSet<&str> = target_set;
    let mut sorted = Vec::with_capacity(targets.len());
    while !remaining.is_empty() {
        let next = remaining
            .iter()
            .copied()
            .min_by_key(|&b| {
                (
                    in_degree.get(b).copied().unwrap_or(0),
                    order_index.get(b).copied().unwrap_or(usize::MAX),
                    b,
                )
            })
            .expect("remaining is non-empty");
        remaining.remove(next);
        sorted.push(next.to_string());
        if let Some(users) = dependents.get(next) {
            for &u in users {
                if let Some(deg) = in_degree.get_mut(u) {
                    *deg = deg.saturating_sub(1);
                }
            }
        }
    }
    sorted
}

pub(super) fn conflict_keys(stamps: &Stamps) -> BTreeSet<ConflictKey> {
    stamps
        .conflicts
        .iter()
        .map(|c| (c.user.clone(), c.used.clone(), c.kind))
        .collect()
}

impl Import<'_> {
    /// Eligible non-DB sources (SCL or STL) and DB sources from `order` (last
    /// `How::Source { put_back: false }` line per block, excluding failed or absent blocks).
    fn eligible_sources(
        &self,
        order: &Order,
    ) -> (BTreeMap<String, SourceEntry>, BTreeMap<String, SourceEntry>) {
        let mut blocks = BTreeMap::new();
        let mut dbs = BTreeMap::new();
        for (idx, line) in order.lines.iter().enumerate() {
            let How::Source {
                file,
                put_back: false,
            } = &line.how
            else {
                continue;
            };
            let b = &line.block;
            if self.counts.failed.contains(b) || !self.has(b) {
                continue;
            }
            let ext = extension_of(file);
            if ext != ".scl" && ext != ".awl" {
                continue;
            }
            let entry = SourceEntry {
                block: b.clone(),
                path: self.req.path_of(file),
                ext,
                order_index: idx,
            };
            if b.starts_with("DB") {
                dbs.insert(b.clone(), entry);
            } else {
                blocks.insert(b.clone(), entry);
            }
        }
        (blocks, dbs)
    }

    /// Resolves time stamp conflicts by recompiling conflicted holders/callers/UDT-users
    /// inner-to-outer and regenerating conflicted DBs; whether any conflict was seen.
    pub(super) fn resolve_stamps(&mut self, order: &Order) -> bool {
        let (block_sources, db_sources) = self.eligible_sources(order);
        let runs = !block_sources.is_empty() || !db_sources.is_empty();
        if !runs && !self.req.restamp {
            return false;
        }
        let baseline = self.capture_stamp_state();
        if !runs {
            return false;
        }
        let dir = self.req.build.join(SOURCE_DIR);
        let mut prev_keys: Option<BTreeSet<ConflictKey>> = None;
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut accepted: BTreeSet<String> = BTreeSet::new();
        let mut skipped: BTreeSet<String> = BTreeSet::new();
        let mut saw = false;

        for round in 1..=MAX_ROUNDS {
            if self.stamp_failed {
                break;
            }
            if self.session_ended() {
                break;
            }
            let (stamps, deps) = match self.s7.stamp_conflicts(&self.program) {
                Ok(res) => res,
                Err(e) => {
                    if !self.session_ended() {
                        self.say(&format!("stamps: conflicts not read ({e})"));
                    }
                    break;
                }
            };
            if self.session_ended() {
                break;
            }
            if stamps.conflicts.is_empty() {
                break;
            }
            saw = true;
            let keys = conflict_keys(&stamps);
            if prev_keys.as_ref() == Some(&keys) {
                break;
            }
            prev_keys = Some(keys);

            let conflicted_users: Vec<String> = stamps.to_open();
            let block_targets: Vec<String> = conflicted_users
                .iter()
                .filter(|b| block_sources.contains_key(*b))
                .cloned()
                .collect();
            let has_db_targets = conflicted_users.iter().any(|b| db_sources.contains_key(b));

            if block_targets.is_empty() && !has_db_targets {
                break;
            }

            if round == 1 {
                let _ = std::fs::remove_dir_all(&dir);
                let _ = std::fs::create_dir_all(&dir);
                progress::phase(Phase::Named("stamps"));
            }

            if !block_targets.is_empty() {
                let order_idx: BTreeMap<String, usize> = block_sources
                    .iter()
                    .map(|(b, e)| (b.clone(), e.order_index))
                    .collect();
                let ordered = order_inner_to_outer(&block_targets, &order_idx, &deps);
                let mut entries: Vec<SourceEntry> = Vec::new();
                for b in &ordered {
                    let Some(entry) = block_sources.get(b) else {
                        continue;
                    };
                    if seen.contains(b) {
                        continue;
                    }
                    let known = baseline.as_ref().is_some_and(|f| f.contains_key(b));
                    if !known {
                        let why = "block facts not read before the pass: not compiled again";
                        self.note_stamp_skipped(b, why, &mut seen);
                        continue;
                    }
                    entries.push(entry.clone());
                }
                if let Some(baseline) = &baseline
                    && !entries.is_empty()
                {
                    let allowed = self.preflight_stamp_targets(&entries, baseline);
                    if self.session_ended() {
                        break;
                    }
                    let mut kept = Vec::new();
                    for entry in entries {
                        if allowed.contains(&entry.block) {
                            kept.push(entry);
                        } else {
                            let why = "not compiled again: its original could not replace it if STEP 7 damaged it";
                            self.skip_stamp_target(&entry.block, why, &mut seen);
                        }
                    }
                    if !kept.is_empty() {
                        self.recompile_block_round(
                            round,
                            &kept,
                            &dir,
                            baseline,
                            &mut seen,
                            &mut accepted,
                        );
                    }
                }
            }
            if self.stamp_failed || self.session_ended() {
                break;
            }
            self.regenerate_conflicted_dbs(
                round,
                &db_sources,
                &dir,
                &mut seen,
                &mut accepted,
                &mut skipped,
            );
            if self.stamp_failed || self.session_ended() {
                break;
            }
        }
        if !skipped.is_empty() {
            self.say(&format!(
                "stamps: skipped {} instance DBs with matching FB interface stamps and only UDT conflicts",
                skipped.len()
            ));
        }
        self.stamp_accepted = accepted;
        saw
    }

    /// Reads the facts of every code block and the DB list once before the stamp pass; the
    /// final audit compares against them.
    fn capture_stamp_state(&mut self) -> Option<BTreeMap<String, CodeFacts>> {
        let dbs_before: BTreeSet<String> = (self.have.keys())
            .filter(|b| db_block(b))
            .cloned()
            .collect();
        let code_names: Vec<String> = (self.have.keys())
            .filter(|b| code_block(b))
            .cloned()
            .collect();
        let baseline = match self.s7.code_facts(&self.program, &code_names) {
            Ok(facts) => Some(facts),
            Err(e) => {
                if self.session_ended() {
                    return None;
                }
                self.say(&format!(
                    "stamps: block facts not read before the pass ({e}): no block compiled again"
                ));
                None
            }
        };
        if self.session_ended() {
            return None;
        }
        self.stamp_dbs_before = dbs_before;
        self.stamp_baseline = baseline.clone();
        self.stamp_audit_ready = true;
        baseline
    }

    /// Reads the original's facts of `entries` before any compile. Only a target whose original
    /// exists, reads and equals the baseline may be compiled.
    fn preflight_stamp_targets(
        &mut self,
        entries: &[SourceEntry],
        baseline: &BTreeMap<String, CodeFacts>,
    ) -> BTreeSet<String> {
        let side = self.original.clone();
        let read: Result<BTreeMap<String, CodeFacts>, String> = match &side {
            None => Ok(BTreeMap::new()),
            Some(side) => {
                let names: Vec<String> = entries
                    .iter()
                    .filter(|e| side.blocks.contains(&e.block))
                    .map(|e| e.block.clone())
                    .collect();
                if names.is_empty() {
                    Ok(BTreeMap::new())
                } else {
                    self.s7
                        .code_facts_from(&side.project, &side.program, &names)
                }
            }
        };
        if self.session_ended() {
            return BTreeSet::new();
        }
        let mut allowed = BTreeSet::new();
        for entry in entries {
            let ok = side
                .as_ref()
                .is_some_and(|side| side.blocks.contains(&entry.block))
                && read
                    .as_ref()
                    .ok()
                    .and_then(|facts| facts.get(&entry.block))
                    .is_some_and(|original| {
                        baseline
                            .get(&entry.block)
                            .is_some_and(|base| stamp_same(&entry.block, base, original))
                    });
            if ok {
                allowed.insert(entry.block.clone());
            }
        }
        allowed
    }

    fn skip_stamp_target(&mut self, block: &str, reason: &str, seen: &mut BTreeSet<String>) {
        seen.insert(block.to_string());
        self.stamp_held.insert(block.to_string());
        self.counts
            .conflict_reasons
            .entry(block.to_string())
            .or_insert_with(|| reason.to_string());
        self.say(&format!("{block} stamp-recompile: {reason}"));
    }

    fn stamp_reason(&self, block: &str, base: String) -> String {
        if let Some(message) = self.stamp_messages.get(block)
            && !base.contains(message)
        {
            return format!("{base}; compiler: {message}");
        }
        match &self.stamp_pane {
            Some((_, reason)) if !base.contains(reason) => format!("{base}; {reason}"),
            _ => base,
        }
    }

    /// After all stamp and restamp writes: every baseline code block still holds its baseline
    /// content (stamps may move) and every DB is present. A difference is a failure as in the
    /// stamp pass.
    pub(super) fn audit_stamps(&mut self) {
        if !self.stamp_audit_ready || self.stamp_failed || self.session_ended() {
            return;
        }
        if let Err(e) = self.relist() {
            if !self.session_ended() {
                self.lost_error = Some(format!("stamp audit: blocks not read ({e})"));
            }
            return;
        }
        if self.session_ended() {
            return;
        }
        if let Some(baseline) = self.stamp_baseline.clone() {
            let names: Vec<String> = baseline.keys().cloned().collect();
            match self.s7.code_facts(&self.program, &names) {
                Ok(after) => {
                    if self.session_ended() {
                        return;
                    }
                    for (block, was) in &baseline {
                        if after
                            .get(block)
                            .is_some_and(|now| stamp_same(block, was, now))
                        {
                            continue;
                        }
                        let state = stamp_state(after.get(block));
                        let diff = stamp_other(block, was, after.get(block))
                            .unwrap_or_else(|| "facts".to_string());
                        if self.stamp_accepted.remove(block) {
                            self.counts.recompiled = self.counts.recompiled.saturating_sub(1);
                        }
                        let note = format!(
                            "final audit: the block differs from the baseline ({diff}); the block is {state}"
                        );
                        self.fail_stamp_block(block, &note);
                        return;
                    }
                }
                Err(e) => {
                    if !self.session_ended() {
                        self.lost_error = Some(format!("stamp audit: block facts not read ({e})"));
                    }
                    return;
                }
            }
        }
        let dbs = self.stamp_dbs_before.clone();
        self.check_stamp_dbs(&dbs);
    }

    /// The last read of the program's time stamp conflicts: says 0 when some were seen
    /// before, otherwise names the blocks still in conflict in `import.json`.
    pub(super) fn finish_stamps(&mut self, saw: bool) {
        if self.session_ended() {
            return;
        }
        match self.s7.stamp_conflicts(&self.program) {
            Ok((stamps, _)) if stamps.conflicts.is_empty() => {
                self.counts.in_conflict.clear();
                let held = self.stamp_held.clone();
                self.counts.conflict_reasons.retain(|b, _| held.contains(b));
                if saw {
                    self.say("stamps: 0 conflicts remaining");
                }
            }
            Ok((stamps, _)) => {
                let open = stamps.to_open();
                let comparison = match &self.stamp_original_keys {
                    Some(original) => {
                        let now = conflict_keys(&stamps);
                        let also = now.intersection(original).count();
                        let new = now.len() - also;
                        format!("{also} also in original, {new} new")
                    }
                    None => "comparison unavailable".to_string(),
                };
                self.say(&format!(
                    "stamps: {} conflicts remain ({comparison}; in conflict: {})",
                    stamps.conflicts.len(),
                    open.join(" ")
                ));
                self.counts.in_conflict = open.clone();
                let held = self.stamp_held.clone();
                self.counts
                    .conflict_reasons
                    .retain(|b, _| open.contains(b) || held.contains(b));
                for b in &open {
                    let why = self
                        .counts
                        .conflict_reasons
                        .get(b)
                        .cloned()
                        .unwrap_or_else(|| self.default_conflict_reason(b));
                    let why = self.stamp_reason(b, why);
                    self.counts.conflict_reasons.insert(b.clone(), why);
                }
            }
            Err(e) => {
                if saw && !self.session_ended() {
                    self.say(&format!("stamps: conflicts not read ({e})"));
                }
            }
        }
    }

    /// Why a block left in conflict was not compiled again, when no pass recorded a more
    /// specific reason: its language or skipped pass.
    fn default_conflict_reason(&self, block: &str) -> String {
        if self.have.get(block) == Some(&true) {
            "compiled from SCL (BLKLANG=4): STEP 7 generates no source for it".into()
        } else if !self.req.restamp {
            "restamp is off (--no-restamp)".into()
        } else if !self.has(block) {
            "not in the project".into()
        } else {
            "still in a time stamp conflict: no source compiled for it".into()
        }
    }
}

/// A code block name (OB, FC, FB).
fn code_block(name: &str) -> bool {
    let head: String = name
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    matches!(head.to_ascii_uppercase().as_str(), "OB" | "FC" | "FB")
}

/// A DB block name.
fn db_block(name: &str) -> bool {
    let head: String = name
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    head.eq_ignore_ascii_case("DB")
}

/// The number in a block name (`FB20` is 20).
fn block_number(name: &str) -> u32 {
    name.trim_start_matches(|c: char| c.is_ascii_alphabetic())
        .parse()
        .unwrap_or(0)
}

/// Why the block's interface records differ under the rule `verify` uses; `None` when the
/// bytes are equal or the only difference is the block's own number or trailing pad.
fn interface_other(block: &str, was: &CodeFacts, now: &CodeFacts) -> Option<String> {
    match interface_note(block_number(block), &was.interface, &now.interface) {
        InterfaceDiff::Differs if was.interface.len() != now.interface.len() => Some(format!(
            "interface {}->{}",
            was.interface.len(),
            now.interface.len()
        )),
        InterfaceDiff::Differs => Some("interface bytes".to_string()),
        InterfaceDiff::None | InterfaceDiff::Excused(_) => None,
    }
}

/// What a stamp recompile wrote differently from the baseline: code bytes, local data or
/// interface content (time stamps apart).
fn stamp_change(block: &str, was: &CodeFacts, now: Option<&CodeFacts>) -> Option<String> {
    let Some(now) = now else {
        let code = match was.code.is_empty() {
            true => "no block".to_string(),
            false => format!("code {}->0", was.code.len()),
        };
        return Some(code);
    };
    if now.code != was.code {
        return Some(format!("code {}->{}", was.code.len(), now.code.len()));
    }
    if now.local_data != was.local_data {
        return Some(format!("local_data {}->{}", was.local_data, now.local_data));
    }
    interface_other(block, was, now)
}

/// What a stamp recompile wrote differently, as the log and conflict reason name it.
pub(super) fn stamp_damage(
    block: &str,
    was: &CodeFacts,
    now: Option<&CodeFacts>,
) -> Option<String> {
    stamp_change(block, was, now).map(|change| format!("wrote another block ({change})"))
}

/// Whether two facts are the same block content: code, local data and interface under the
/// rules `verify` uses (time stamps apart).
pub(super) fn stamp_same(block: &str, was: &CodeFacts, now: &CodeFacts) -> bool {
    was.code == now.code
        && was.local_data == now.local_data
        && interface_other(block, was, now).is_none()
}

/// Why facts are not the same block content, for the original check and the read-back.
pub(super) fn stamp_other(block: &str, was: &CodeFacts, now: Option<&CodeFacts>) -> Option<String> {
    let Some(now) = now else {
        return stamp_change(block, was, None);
    };
    if was.code != now.code || was.local_data != now.local_data {
        return stamp_change(block, was, Some(now));
    }
    interface_other(block, was, now)
}

/// The block's last seen state for a failure note.
fn stamp_state(now: Option<&CodeFacts>) -> &'static str {
    match now {
        None => "absent",
        Some(facts) if facts.code.is_empty() => "empty",
        Some(_) => "different",
    }
}

/// The block an error in a joined stamp source belongs to.
fn error_stamp_block(error: &step7::CompileError, spans: &[(String, u32, u32)]) -> String {
    if let Some(block) = &error.block
        && let Some((name, _, _)) = spans
            .iter()
            .find(|(name, _, _)| name.eq_ignore_ascii_case(block))
    {
        return name.clone();
    }
    if let Some(line) = error.line
        && let Some((name, _, _)) = spans
            .iter()
            .find(|(_, start, end)| line >= *start && line < *end)
    {
        return name.clone();
    }
    spans
        .first()
        .map(|(name, _, _)| name.clone())
        .unwrap_or_default()
}

struct BatchItem {
    block: String,
    ext: String,
    text: Vec<u8>,
}

/// An `.awl` DB that passed the round's skips and is ready for its batch source.
struct DbToCompile {
    db: SourceEntry,
    text: Vec<u8>,
    from_other: bool,
}

/// One DB about to take today's single-DB path, from a read source.
struct DbSingle<'a> {
    round: usize,
    db: &'a SourceEntry,
    text: &'a [u8],
    from_other: bool,
    dir: &'a Path,
    already_removed: bool,
}

impl Import<'_> {
    fn batch_round_entries(
        &mut self,
        round: usize,
        entries: &[SourceEntry],
    ) -> Vec<(String, Vec<BatchItem>)> {
        let mut batches: Vec<(String, Vec<BatchItem>)> = Vec::new();
        let mut cur_ext = String::new();
        let mut cur: Vec<BatchItem> = Vec::new();
        let mut bytes: u64 = 0;
        let mut debug: u64 = 0;
        for e in entries {
            let Ok(text) = std::fs::read(&e.path) else {
                self.say(&format!(
                    "{} stamp-recompile (round {round}): MISSING SOURCE {}",
                    e.block,
                    e.path.display()
                ));
                continue;
            };
            let size = text.len() as u64;
            let dbg = debug_bytes(&e.path.to_string_lossy(), &text, size);
            let breaks = !cur.is_empty()
                && (!cur_ext.eq_ignore_ascii_case(&e.ext)
                    || bytes + size > self.req.batch_bytes
                    || debug + dbg > DEBUG_BYTES);
            if breaks {
                batches.push((std::mem::take(&mut cur_ext), std::mem::take(&mut cur)));
                bytes = 0;
                debug = 0;
            }
            if cur.is_empty() {
                cur_ext = e.ext.clone();
            }
            bytes += size;
            debug += dbg;
            cur.push(BatchItem {
                block: e.block.clone(),
                ext: e.ext.clone(),
                text,
            });
        }
        if !cur.is_empty() {
            batches.push((cur_ext, cur));
        }
        batches
    }

    fn note_stamp_skipped(&mut self, block: &str, why: &str, seen: &mut BTreeSet<String>) {
        seen.insert(block.to_string());
        self.stamp_held.insert(block.to_string());
        self.counts
            .conflict_reasons
            .entry(block.to_string())
            .or_insert_with(|| why.to_string());
        self.say(&format!(
            "{block} stamp-recompile: not compiled again ({why})"
        ));
    }

    /// A failed stamp recompile: the block FAILED (exit code 1), its reason kept, and the
    /// stamp pass stops.
    fn fail_stamp_block(&mut self, block: &str, note: &str) {
        let note = self.stamp_reason(block, note.to_string());
        self.stamp_failed = true;
        self.stamp_held.insert(block.to_string());
        self.counts
            .conflict_reasons
            .insert(block.to_string(), note.clone());
        self.say(&format!("{block} FAILED stamp-recompile: {note}"));
        if !self.counts.failed.iter().any(|n| n == block) {
            self.fail_block(block, format!("stamp-recompile: {note}"));
        }
    }

    fn current_stamp_state(&mut self, block: &str) -> &'static str {
        let names = [block.to_string()];
        match self.s7.code_facts(&self.program, &names) {
            Ok(facts) => stamp_state(facts.get(block)),
            Err(_) => "not read",
        }
    }

    /// A block whose code, local data or interface size changed since the baseline: its
    /// original goes back when that original equals the baseline, else the block fails and
    /// the stamp pass stops.
    fn handle_stamp_damage(
        &mut self,
        block: &str,
        baseline: &BTreeMap<String, CodeFacts>,
        what: &str,
        state: &str,
        seen: &mut BTreeSet<String>,
        accepted: &mut BTreeSet<String>,
    ) {
        self.set_block(block);
        if let Some((said, _)) = &self.stamp_pane {
            self.say(&format!("  {block} {said}"));
        }
        seen.insert(block.to_string());
        self.stamp_held.insert(block.to_string());
        if accepted.remove(block) {
            self.counts.recompiled = self.counts.recompiled.saturating_sub(1);
        }
        let Some(was) = baseline.get(block) else {
            let note = format!("{what}, no block facts before its compile; the block is {state}");
            self.fail_stamp_block(block, &note);
            return;
        };
        if self.stamp_copied.contains(block) {
            let note =
                format!("{what}, its original was already copied back once; the block is {state}");
            self.fail_stamp_block(block, &note);
            return;
        }
        let Some(side) = self.original.clone() else {
            let note = format!(
                "{what}, no original project to put the block back from; the block is {state}"
            );
            self.fail_stamp_block(block, &note);
            return;
        };
        if !side.blocks.contains(block) {
            let note = format!(
                "{what}, its original is not in the original project; the block is {state}"
            );
            self.fail_stamp_block(block, &note);
            return;
        }
        let names = [block.to_string()];
        let original = match self
            .s7
            .code_facts_from(&side.project, &side.program, &names)
        {
            Ok(facts) => facts.get(block).cloned(),
            Err(e) => {
                if self.session_ended() {
                    return;
                }
                let note =
                    format!("{what}, its original's facts not read: {e}; the block is {state}");
                self.fail_stamp_block(block, &note);
                return;
            }
        };
        let Some(original) = original else {
            let note = format!("{what}, no block facts for its original; the block is {state}");
            self.fail_stamp_block(block, &note);
            return;
        };
        if !stamp_same(block, was, &original) {
            let diff = stamp_other(block, was, Some(&original)).unwrap_or_else(|| "facts".into());
            let note = format!(
                "{what}, its original differs from the block before the pass ({diff}); the block is {state}"
            );
            self.fail_stamp_block(block, &note);
            return;
        }
        self.stamp_copied.insert(block.to_string());
        let answer = self.copy(side.from(), &names).remove(0);
        if self.session_ended() {
            return;
        }
        if let Err(why) = answer {
            let after = self.current_stamp_state(block);
            let note =
                format!("{what}, its original could not be put back: {why}; the block is {after}");
            self.fail_stamp_block(block, &note);
            return;
        }
        let back = match self.s7.code_facts(&self.program, &names) {
            Ok(facts) => facts.get(block).cloned(),
            Err(e) => {
                if self.session_ended() {
                    return;
                }
                let note = format!(
                    "{what}, its original was copied back but its facts not read: {e}; the block is not read"
                );
                self.fail_stamp_block(block, &note);
                return;
            }
        };
        if !back
            .as_ref()
            .is_some_and(|back| stamp_same(block, was, back))
        {
            let after = stamp_state(back.as_ref());
            let diff = stamp_other(block, was, back.as_ref()).unwrap_or_else(|| "no block".into());
            let note = format!(
                "{what}, its original was copied back but the block reads other ({diff}); the block is {after}"
            );
            self.fail_stamp_block(block, &note);
            return;
        }
        let note = format!("{what}, its original is back");
        self.say(&format!("{block} stamp-recompile: {note}"));
        let reason = self.stamp_reason(block, note);
        self.counts
            .conflict_reasons
            .insert(block.to_string(), reason);
    }

    fn recompile_block_round(
        &mut self,
        round: usize,
        entries: &[SourceEntry],
        dir: &Path,
        baseline: &BTreeMap<String, CodeFacts>,
        seen: &mut BTreeSet<String>,
        accepted: &mut BTreeSet<String>,
    ) {
        let batches = self.batch_round_entries(round, entries);
        if batches.is_empty() {
            return;
        }
        let baseline_names: Vec<String> = baseline.keys().cloned().collect();
        for (bi, (ext, batch)) in batches.into_iter().enumerate() {
            if self.stamp_failed {
                return;
            }
            let batch: Vec<BatchItem> = batch
                .into_iter()
                .filter(|item| !seen.contains(&item.block))
                .collect();
            if batch.is_empty() {
                continue;
            }
            let total_batch = batch.len();
            for item in &batch {
                self.say(&format!("{} stamp-recompile (round {round})", item.block));
            }
            let before_batch = match self.s7.code_facts(&self.program, &baseline_names) {
                Ok(facts) => facts,
                Err(e) => {
                    if self.session_ended() {
                        return;
                    }
                    let why = format!(
                        "block facts not read before the recompile ({e}); the block is not read"
                    );
                    for item in &batch {
                        seen.insert(item.block.clone());
                        self.fail_stamp_block(&item.block, &why);
                    }
                    return;
                }
            };
            let src_name = format!("stamps_r{round}_b{}", bi + 1);
            let items: Vec<(&str, &[u8])> = batch
                .iter()
                .map(|i| (i.block.as_str(), i.text.as_slice()))
                .collect();
            let _ = self.compile_joined_source(&src_name, &ext, &items, dir);
            if self.session_ended() {
                return;
            }
            let after = match self.s7.code_facts(&self.program, &baseline_names) {
                Ok(facts) => facts,
                Err(e) => {
                    if self.session_ended() {
                        return;
                    }
                    let why = format!(
                        "block facts not read after the recompile ({e}); the block is not read"
                    );
                    for item in &batch {
                        if !seen.contains(&item.block) {
                            seen.insert(item.block.clone());
                            self.fail_stamp_block(&item.block, &why);
                        }
                    }
                    return;
                }
            };
            let damaged: Vec<(String, String, &'static str)> = baseline
                .iter()
                .filter_map(|(block, was)| {
                    stamp_damage(block, was, after.get(block))
                        .map(|what| (block.clone(), what, stamp_state(after.get(block))))
                })
                .collect();
            for (block, what, state) in damaged {
                if self.stamp_failed || self.session_ended() {
                    return;
                }
                self.handle_stamp_damage(&block, baseline, &what, state, seen, accepted);
            }
            if self.session_ended() {
                return;
            }
            let mut unwritten = Vec::new();
            for item in batch {
                if seen.contains(&item.block) {
                    continue;
                }
                let Some(now) = after.get(&item.block) else {
                    continue;
                };
                let moved = match before_batch.get(&item.block) {
                    Some(was) => was.code_stamp != now.code_stamp,
                    None => true,
                };
                if moved {
                    if accepted.insert(item.block.clone()) {
                        self.counts.recompiled += 1;
                    }
                } else {
                    unwritten.push(item);
                }
            }
            self.stamp_pane = None;
            if self.stamp_failed {
                return;
            }
            if !unwritten.is_empty() && unwritten.len() < total_batch {
                for item in unwritten {
                    if self.stamp_failed {
                        return;
                    }
                    if seen.contains(&item.block) {
                        continue;
                    }
                    let before_single = after.get(&item.block).cloned();
                    let single = format!("stamps_r{round}_{}", item.block);
                    let items = [(item.block.as_str(), item.text.as_slice())];
                    let _ = self.compile_joined_source(&single, &item.ext, &items, dir);
                    if self.session_ended() {
                        return;
                    }
                    let next = match self.s7.code_facts(&self.program, &baseline_names) {
                        Ok(facts) => facts,
                        Err(e) => {
                            if self.session_ended() {
                                return;
                            }
                            let why = format!(
                                "block facts not read after the recompile ({e}); the block is not read"
                            );
                            seen.insert(item.block.clone());
                            self.fail_stamp_block(&item.block, &why);
                            return;
                        }
                    };
                    let damaged: Vec<(String, String, &'static str)> = baseline
                        .iter()
                        .filter_map(|(block, was)| {
                            stamp_damage(block, was, next.get(block))
                                .map(|what| (block.clone(), what, stamp_state(next.get(block))))
                        })
                        .collect();
                    for (block, what, state) in damaged {
                        if self.stamp_failed || self.session_ended() {
                            return;
                        }
                        self.handle_stamp_damage(&block, baseline, &what, state, seen, accepted);
                    }
                    if self.session_ended() {
                        return;
                    }
                    self.stamp_pane = None;
                    if self.stamp_failed {
                        return;
                    }
                    if seen.contains(&item.block) {
                        continue;
                    }
                    let moved = before_single.as_ref().is_some_and(|was| {
                        next.get(&item.block)
                            .is_some_and(|now| was.code_stamp != now.code_stamp)
                    });
                    if moved && accepted.insert(item.block.clone()) {
                        self.counts.recompiled += 1;
                    }
                }
            }
        }
    }

    fn prepare_joined_source(
        &self,
        name: &str,
        ext: &str,
        items: &[(&str, &[u8])],
        dir: &Path,
    ) -> Result<PreparedSource, String> {
        let mut bytes = Vec::new();
        let mut spans: Vec<(String, u32, u32)> = Vec::new();
        let mut line = 1u32;
        for (block, text) in items {
            let start = line;
            let mut part = Vec::new();
            part.extend_from_slice(text);
            if !text.ends_with(b"\n") {
                part.extend_from_slice(b"\r\n");
            }
            let newlines = part.iter().filter(|&&b| b == b'\n').count() as u32;
            line = line.saturating_add(newlines);
            spans.push(((*block).to_string(), start, line));
            bytes.extend_from_slice(&part);
        }
        let file = dir.join(format!("{name}{ext}"));
        std::fs::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(PreparedSource {
            name: name.to_string(),
            file,
            spans,
        })
    }

    fn compile_joined_source(
        &mut self,
        name: &str,
        ext: &str,
        items: &[(&str, &[u8])],
        dir: &Path,
    ) -> BTreeMap<String, String> {
        if let Some((last, _)) = items.last() {
            self.set_block(last);
        }
        let names: Vec<String> = items.iter().map(|(b, _)| (*b).to_string()).collect();
        self.pending_absent(&names);
        let prepared = match self.prepare_joined_source(name, ext, items, dir) {
            Ok(prepared) => prepared,
            Err(e) => {
                self.say(&format!("stamps: {e}"));
                return BTreeMap::new();
            }
        };
        let added = self
            .s7
            .add_source(&self.program, name, &prepared.file, &self.out);
        if self.session_ended() {
            return BTreeMap::new();
        }
        if let Err(why) = added {
            self.say(&format!("stamps: source {name} not added: {why}"));
            return BTreeMap::new();
        }
        self.compile_added_source(&prepared)
    }

    /// Compiles a source already added to the project and removes it on every exit; the
    /// diagnostics kept are the source's own.
    fn compile_added_source(&mut self, prepared: &PreparedSource) -> BTreeMap<String, String> {
        let names: Vec<String> = prepared.spans.iter().map(|(b, _, _)| b.clone()).collect();
        if let Some(last) = names.last() {
            self.set_block(last);
        }
        self.pending_absent(&names);
        if self.session_ended() {
            return BTreeMap::new();
        }
        let name = prepared.name.as_str();
        self.count_compile();
        let st = self.compile_source(name);
        if self.session_ended() {
            return BTreeMap::new();
        }
        if st != "ok" {
            self.say(&format!("stamps: {name}: {st}"));
        }
        let mut firsts = BTreeMap::new();
        let errors = step7::read_compile_errors(&self.out, name);
        self.stamp_pane = errors.is_empty().then(|| self.no_message_pane(name));
        if !errors.is_empty() {
            let lines = match errors.iter().any(|e| e.line.is_some()) {
                true => step7::source_lines(&prepared.file),
                false => Vec::new(),
            };
            let mut groups: BTreeMap<String, Vec<step7::CompileError>> = BTreeMap::new();
            for error in errors {
                let block = error_stamp_block(&error, &prepared.spans);
                groups.entry(block).or_default().push(error);
            }
            for (block, errors) in groups {
                let said = self.say_compiler_errors(&block, &errors, &lines);
                if let Some(first) = said.first() {
                    self.stamp_messages
                        .entry(block.clone())
                        .or_insert_with(|| first.clone());
                    firsts.insert(block, first.clone());
                }
            }
        }
        let _ = self.s7.remove_source(&self.program, name, &self.out);
        firsts
    }

    fn drop_stamp_source(&mut self, name: &str) {
        let _ = self.s7.remove_source(&self.program, name, &self.out);
    }

    /// Writes a temporary source for `db` with a free name whose basename matches it and adds
    /// it, with exactly one further Add attempt on failure; a collision takes the next free
    /// name and no other source is removed.
    fn add_db_stamp_source(
        &mut self,
        db: &SourceEntry,
        round: usize,
        items: &[(&str, &[u8])],
        dir: &Path,
    ) -> Result<PreparedSource, String> {
        let base = format!("stamps_r{round}_{}", db.block);
        self.add_db_stamp_source_base(&base, &db.ext, items, dir)
    }

    /// Adds a joined DB stamp source under a free name based on `base`, with one further Add
    /// attempt on failure; a collision takes the next free name and no other source is removed.
    fn add_db_stamp_source_base(
        &mut self,
        base: &str,
        ext: &str,
        items: &[(&str, &[u8])],
        dir: &Path,
    ) -> Result<PreparedSource, String> {
        let records = source_record_names(&self.req.project);
        let mut tried = BTreeSet::new();
        let mut serial = 0usize;
        let mut candidate = next_free_stamp_name(base, &mut serial, &records, &tried);
        let mut last = String::new();
        for attempt in 0..2 {
            let prepared = self
                .prepare_joined_source(&candidate, ext, items, dir)
                .map_err(|e| format!("could not be written: {e}"))?;
            match self
                .s7
                .add_source(&self.program, &candidate, &prepared.file, &self.out)
            {
                Ok(()) => return Ok(prepared),
                Err(why) => {
                    if self.session_ended() {
                        return Err(self.fatal());
                    }
                    last = why;
                    if attempt == 0 && name_taken(&last) {
                        tried.insert(candidate);
                        candidate = next_free_stamp_name(base, &mut serial, &records, &tried);
                    }
                }
            }
        }
        Err(format!("could not be added: {last}"))
    }

    /// Re-reads conflicts after block recompiles and regenerates any conflicted DB with a source
    /// in the build (removing `.awl` DBs first so STEP 7 issues a fresh interface stamp).
    fn regenerate_conflicted_dbs(
        &mut self,
        round: usize,
        db_sources: &BTreeMap<String, SourceEntry>,
        dir: &Path,
        seen: &mut BTreeSet<String>,
        accepted: &mut BTreeSet<String>,
        skipped: &mut BTreeSet<String>,
    ) {
        if db_sources.is_empty() || self.session_ended() {
            return;
        }
        let (stamps, deps) = match self.s7.stamp_conflicts(&self.program) {
            Ok((stamps, deps)) => (stamps, deps),
            Err(_) => return,
        };
        if self.session_ended() {
            return;
        }
        let dbs: Vec<SourceEntry> = stamps
            .to_open()
            .into_iter()
            .filter(|b| !seen.contains(b.as_str()))
            .filter_map(|b| db_sources.get(&b).cloned())
            .collect();
        let mut awl: Vec<DbToCompile> = Vec::new();
        for db in dbs {
            if self.stamp_failed || self.session_ended() {
                return;
            }
            self.set_block(&db.block);
            self.stamp_pane = None;
            let conflicts: Vec<&sclbench_stamps::Conflict> = (stamps.conflicts.iter())
                .filter(|c| c.user == db.block)
                .collect();
            // An instance DB with exactly its FB's interface stamp and only UDT
            // conflicts cannot be cured by compiling it again: skip before its source
            // is read or anything is added to the project.
            let only_udts = !conflicts.is_empty() && conflicts.iter().all(|c| c.kind == Kind::Udt);
            if stamps.matching_instance_dbs.contains(&db.block) && only_udts {
                skipped.insert(db.block.clone());
                self.counts
                    .conflict_reasons
                    .insert(db.block.clone(), SKIP_MATCHING_INSTANCE.into());
                continue;
            }
            if skipped.remove(&db.block) {
                self.counts.conflict_reasons.remove(&db.block);
            }
            self.say(&format!("{} stamp-recompile (round {round}, DB)", db.block));
            let text = match std::fs::read(&db.path) {
                Ok(text) => text,
                Err(e) => {
                    self.skip_stamp_target(
                        &db.block,
                        &format!("not compiled again: its source could not be read: {e}"),
                        seen,
                    );
                    self.stamp_pane = None;
                    continue;
                }
            };
            let from_other = self.other_set.contains_key(&db.block);
            if db.ext == ".awl" {
                if !self.can_restore(&db.block, from_other) {
                    self.skip_stamp_target(
                        &db.block,
                        "not compiled again: no original to put it back from if the compile wrote no block",
                        seen,
                    );
                    self.stamp_pane = None;
                    continue;
                }
                awl.push(DbToCompile {
                    db,
                    text,
                    from_other,
                });
            } else if self.recompile_db_single(
                DbSingle {
                    round,
                    db: &db,
                    text: &text,
                    from_other,
                    dir,
                    already_removed: false,
                },
                seen,
                accepted,
            ) {
                return;
            }
        }
        if awl.is_empty() || self.stamp_failed || self.session_ended() {
            return;
        }
        let targets: Vec<String> = awl.iter().map(|d| d.db.block.clone()).collect();
        let order_idx: BTreeMap<String, usize> = db_sources
            .iter()
            .map(|(b, e)| (b.clone(), e.order_index))
            .collect();
        let ordered = order_inner_to_outer(&targets, &order_idx, &deps);
        let mut by_block: BTreeMap<String, DbToCompile> =
            awl.into_iter().map(|d| (d.db.block.clone(), d)).collect();
        let ordered: Vec<DbToCompile> = (ordered.into_iter())
            .filter_map(|b| by_block.remove(&b))
            .collect();
        // Same batch limit as the main compile and the block stamp batches: the request's
        // `batch_bytes` (`BATCH_BYTES`, 4 MB: one compile costs about 13 s whatever its size)
        // and `DEBUG_BYTES`; `.awl` sources make no SCL debug info, so they count as 0 there.
        let mut batches: Vec<Vec<DbToCompile>> = Vec::new();
        let mut cur: Vec<DbToCompile> = Vec::new();
        let mut bytes: u64 = 0;
        let mut debug: u64 = 0;
        for item in ordered {
            let size = item.text.len() as u64;
            let dbg = debug_bytes(&item.db.path.to_string_lossy(), &item.text, size);
            if !cur.is_empty() && (bytes + size > self.req.batch_bytes || debug + dbg > DEBUG_BYTES)
            {
                batches.push(std::mem::take(&mut cur));
                bytes = 0;
                debug = 0;
            }
            bytes += size;
            debug += dbg;
            cur.push(item);
        }
        if !cur.is_empty() {
            batches.push(cur);
        }
        for (bi, batch) in batches.into_iter().enumerate() {
            if self.stamp_failed || self.session_ended() {
                return;
            }
            let count = batch.len();
            let names: Vec<String> = batch.iter().map(|b| b.db.block.clone()).collect();
            let started = Instant::now();
            let stop = self.process_db_batch(round, &batch, dir, seen, accepted);
            let secs = started.elapsed().as_secs_f64();
            self.say(&format!(
                "stamps: round {round} DB batch {}: {count} DBs [{}] in {secs:.1} s",
                bi + 1,
                names.join(" ")
            ));
            if stop {
                return;
            }
        }
    }

    /// Compiles one `.awl` batch as a joined source after removing all its DBs, with one relist
    /// after the removal and one after the compile. Members left unremoved stay out of the
    /// compile; members not written by the batch go to the single-DB path. Returns whether the
    /// stamp pass must stop.
    fn process_db_batch(
        &mut self,
        round: usize,
        batch: &[DbToCompile],
        dir: &Path,
        seen: &mut BTreeSet<String>,
        accepted: &mut BTreeSet<String>,
    ) -> bool {
        if batch.len() == 1 {
            return self.recompile_member(round, &batch[0], dir, seen, accepted, false);
        }
        let first = &batch[0];
        let base = format!("stamps_r{round}_{}", first.db.block);
        let items: Vec<(&str, &[u8])> = (batch.iter())
            .map(|b| (b.db.block.as_str(), b.text.as_slice()))
            .collect();
        self.set_block(&batch.last().expect("non-empty batch").db.block);
        self.stamp_pane = None;
        let prepared = match self.add_db_stamp_source_base(&base, &first.db.ext, &items, dir) {
            Ok(prepared) => prepared,
            Err(why) => {
                if self.session_ended() {
                    return true;
                }
                // The joined source carried the first DB's name; that DB cannot be added alone
                // either. The others go through the single path with their own names.
                self.skip_stamp_target(
                    &first.db.block,
                    &format!("not compiled again: its source {why}"),
                    seen,
                );
                self.stamp_pane = None;
                for db in &batch[1..] {
                    if self.stamp_failed || self.session_ended() {
                        return true;
                    }
                    if self.recompile_member(round, db, dir, seen, accepted, false) {
                        return true;
                    }
                }
                return false;
            }
        };
        let names: Vec<String> = batch.iter().map(|b| b.db.block.clone()).collect();
        self.set_block(names.last().expect("non-empty batch"));
        let removed = self.remove_blocks(&names);
        if self.session_ended() {
            return true;
        }
        if let Err(e) = self.relist() {
            if self.session_ended() {
                return true;
            }
            self.drop_stamp_source(&prepared.name);
            let note = format!(
                "the blocks could not be read after removing the DBs ({e}); the blocks are not confirmed"
            );
            for db in batch {
                self.fail_stamp_block(&db.db.block, &note);
            }
            self.stamp_pane = None;
            return true;
        }
        let mut away: Vec<&DbToCompile> = Vec::new();
        for db in batch {
            if self.has(&db.db.block) {
                let why = match &removed {
                    Ok(()) => "its removal reported ok but it is still listed".to_string(),
                    Err(e) => format!("its removal failed ({e})"),
                };
                self.skip_stamp_target(&db.db.block, &format!("not compiled again: {why}"), seen);
                self.stamp_pane = None;
            } else {
                away.push(db);
            }
        }
        if away.is_empty() {
            self.drop_stamp_source(&prepared.name);
            return false;
        }
        let prepared = if away.len() < batch.len() {
            self.drop_stamp_source(&prepared.name);
            let base = format!("stamps_r{round}_{}", away[0].db.block);
            let items: Vec<(&str, &[u8])> = (away.iter())
                .map(|b| (b.db.block.as_str(), b.text.as_slice()))
                .collect();
            self.set_block(&away.last().expect("non-empty away").db.block);
            match self.add_db_stamp_source_base(&base, &away[0].db.ext, &items, dir) {
                Ok(prepared) => prepared,
                Err(why) => {
                    if self.session_ended() {
                        return true;
                    }
                    let _ = why;
                    let mut rest: &[&DbToCompile] = &away;
                    while let Some((db, tail)) = rest.split_first() {
                        if self.stamp_failed || self.session_ended() {
                            if !self.session_ended() {
                                self.put_back_batch_remainders(tail);
                            }
                            return true;
                        }
                        if self.recompile_member(round, db, dir, seen, accepted, true) {
                            if !self.session_ended() {
                                self.put_back_batch_remainders(tail);
                            }
                            return true;
                        }
                        rest = tail;
                    }
                    return false;
                }
            }
        } else {
            prepared
        };
        let away_names: Vec<String> = away.iter().map(|b| b.db.block.clone()).collect();
        let before_messages: BTreeMap<String, Option<String>> = (away.iter())
            .map(|b| {
                (
                    b.db.block.clone(),
                    self.stamp_messages.get(&b.db.block).cloned(),
                )
            })
            .collect();
        self.set_block(away_names.last().expect("non-empty away"));
        let firsts = self.compile_added_source(&prepared);
        if self.session_ended() {
            return true;
        }
        if let Err(e) = self.relist() {
            if self.session_ended() {
                return true;
            }
            let note = format!(
                "the blocks could not be read after the recompile ({e}); the blocks are not confirmed"
            );
            for db in &away {
                self.fail_stamp_block(&db.db.block, &note);
            }
            self.put_back_batch_remainders(&away);
            self.stamp_pane = None;
            return true;
        }
        let mut unwritten: Vec<&DbToCompile> = Vec::new();
        for db in &away {
            if self.has(&db.db.block) {
                self.stamp_pane = None;
                if accepted.insert(db.db.block.clone()) {
                    self.counts.recompiled += 1;
                }
            } else {
                unwritten.push(db);
            }
        }
        if unwritten.is_empty() {
            self.stamp_pane = None;
            return false;
        }
        // The joined source's line numbers are not the single source's: forget the messages
        // the batch put under a block that compiles alone now, so its own pane speaks.
        for db in &unwritten {
            if firsts.contains_key(&db.db.block) {
                match before_messages.get(&db.db.block).cloned().flatten() {
                    Some(old) => {
                        self.stamp_messages.insert(db.db.block.clone(), old);
                    }
                    None => {
                        self.stamp_messages.remove(&db.db.block);
                    }
                }
            }
        }
        let mut rest: &[&DbToCompile] = &unwritten;
        while let Some((db, tail)) = rest.split_first() {
            if self.stamp_failed || self.session_ended() {
                if !self.session_ended() {
                    self.put_back_batch_remainders(tail);
                }
                return true;
            }
            if self.recompile_member(round, db, dir, seen, accepted, true) {
                if !self.session_ended() {
                    self.put_back_batch_remainders(tail);
                }
                return true;
            }
            rest = tail;
        }
        self.stamp_pane = None;
        false
    }

    /// Runs `recompile_db_single` for a collected batch member.
    fn recompile_member(
        &mut self,
        round: usize,
        db: &DbToCompile,
        dir: &Path,
        seen: &mut BTreeSet<String>,
        accepted: &mut BTreeSet<String>,
        already_removed: bool,
    ) -> bool {
        self.recompile_db_single(
            DbSingle {
                round,
                db: &db.db,
                text: &db.text,
                from_other: db.from_other,
                dir,
                already_removed,
            },
            seen,
            accepted,
        )
    }

    /// Puts the originals of removed batch members not handled after an earlier fatal failure.
    fn put_back_batch_remainders(&mut self, remaining: &[&DbToCompile]) {
        for db in remaining {
            if self.session_ended() {
                return;
            }
            match self.restore_checked(&db.db.block, db.from_other) {
                Ok(_) => {
                    self.stamp_copied.insert(db.db.block.clone());
                    self.stamp_held.insert(db.db.block.clone());
                    self.say(&format!(
                        "{} stamp-recompile: original block copied back after an earlier failure",
                        db.db.block
                    ));
                }
                Err(e) => {
                    if !self.session_ended() {
                        let note = format!(
                            "its original could not be put back after an earlier failure: {e}; the block is absent"
                        );
                        self.fail_stamp_block(&db.db.block, &note);
                    }
                }
            }
        }
        self.stamp_pane = None;
    }

    /// Compiles one DB alone as today's path does: adds its own source, removes an `.awl` DB
    /// (unless `already_removed`), compiles, relists and restores an unwritten DB. Returns
    /// whether the stamp pass must stop.
    fn recompile_db_single(
        &mut self,
        job: DbSingle<'_>,
        seen: &mut BTreeSet<String>,
        accepted: &mut BTreeSet<String>,
    ) -> bool {
        let DbSingle {
            round,
            db,
            text,
            from_other,
            dir,
            already_removed,
        } = job;
        self.set_block(&db.block);
        self.stamp_pane = None;
        let items = [(db.block.as_str(), text)];
        let prepared = match self.add_db_stamp_source(db, round, &items, dir) {
            Ok(prepared) => prepared,
            Err(why) => {
                if self.session_ended() {
                    return true;
                }
                if already_removed {
                    let back = match self.restore_checked(&db.block, from_other) {
                        Ok(back) => back,
                        Err(e) => {
                            if self.session_ended() {
                                return true;
                            }
                            let note = format!(
                                "not compiled again: its source {why}; its original could not be put back: {e}; the block is absent"
                            );
                            self.fail_stamp_block(&db.block, &note);
                            self.stamp_pane = None;
                            return true;
                        }
                    };
                    let _ = back;
                    self.stamp_copied.insert(db.block.clone());
                    self.stamp_held.insert(db.block.clone());
                    self.skip_stamp_target(
                        &db.block,
                        &format!("not compiled again: its source {why}"),
                        seen,
                    );
                    self.stamp_pane = None;
                    return false;
                }
                self.skip_stamp_target(
                    &db.block,
                    &format!("not compiled again: its source {why}"),
                    seen,
                );
                self.stamp_pane = None;
                return false;
            }
        };
        let mut before_code: Option<Vec<u8>> = None;
        if db.ext == ".awl" {
            if !already_removed {
                let removed = self.remove_blocks(std::slice::from_ref(&db.block));
                if self.session_ended() {
                    return true;
                }
                if let Err(e) = self.relist() {
                    if self.session_ended() {
                        return true;
                    }
                    self.drop_stamp_source(&prepared.name);
                    let note = format!(
                        "the blocks could not be read after removing the DB ({e}); the block is not confirmed"
                    );
                    self.fail_stamp_block(&db.block, &note);
                    self.stamp_pane = None;
                    return true;
                }
                if self.has(&db.block) {
                    self.drop_stamp_source(&prepared.name);
                    let why = match removed {
                        Ok(()) => "its removal reported ok but it is still listed".to_string(),
                        Err(e) => format!("its removal failed ({e})"),
                    };
                    self.skip_stamp_target(&db.block, &format!("not compiled again: {why}"), seen);
                    self.stamp_pane = None;
                    return false;
                }
            }
        } else {
            match self
                .s7
                .code_facts(&self.program, std::slice::from_ref(&db.block))
            {
                Ok(facts) => {
                    let Some(fact) = facts.get(&db.block) else {
                        self.drop_stamp_source(&prepared.name);
                        self.skip_stamp_target(
                            &db.block,
                            "not compiled again: block facts not read before its recompile",
                            seen,
                        );
                        self.stamp_pane = None;
                        return false;
                    };
                    before_code = Some(fact.code_stamp.clone());
                }
                Err(e) => {
                    if self.session_ended() {
                        return true;
                    }
                    self.drop_stamp_source(&prepared.name);
                    self.skip_stamp_target(
                        &db.block,
                        &format!(
                            "not compiled again: block facts not read before its recompile ({e})"
                        ),
                        seen,
                    );
                    self.stamp_pane = None;
                    return false;
                }
            }
        }
        let _ = self.compile_added_source(&prepared);
        if self.session_ended() {
            return true;
        }
        if let Err(e) = self.relist() {
            if self.session_ended() {
                return true;
            }
            let note = format!(
                "the blocks could not be read after the recompile ({e}); the block is not confirmed"
            );
            self.fail_stamp_block(&db.block, &note);
            self.stamp_pane = None;
            return true;
        }
        if self.has(&db.block) {
            let written = if db.ext == ".awl" {
                true
            } else {
                match self
                    .s7
                    .code_facts(&self.program, std::slice::from_ref(&db.block))
                {
                    Ok(facts) => before_code.as_ref().is_some_and(|was| {
                        facts
                            .get(&db.block)
                            .is_some_and(|now| &now.code_stamp != was)
                    }),
                    Err(e) => {
                        if self.session_ended() {
                            return true;
                        }
                        let note = format!(
                            "block facts not read after its recompile ({e}); the block is not confirmed"
                        );
                        self.fail_stamp_block(&db.block, &note);
                        self.stamp_pane = None;
                        return true;
                    }
                }
            };
            if written {
                self.stamp_pane = None;
                if accepted.insert(db.block.clone()) {
                    self.counts.recompiled += 1;
                }
                return false;
            }
            let reason = self.stamp_reason(
                &db.block,
                "not compiled again: its source wrote no block".into(),
            );
            self.skip_stamp_target(&db.block, &reason, seen);
            self.stamp_pane = None;
            return false;
        }
        if accepted.remove(&db.block) {
            self.counts.recompiled = self.counts.recompiled.saturating_sub(1);
        }
        let back = match self.restore_checked(&db.block, from_other) {
            Ok(back) => back,
            Err(why) => {
                if self.session_ended() {
                    return true;
                }
                let note = format!(
                    "no block written; its original could not be put back: {why}; the block is absent"
                );
                self.fail_stamp_block(&db.block, &note);
                self.stamp_pane = None;
                return true;
            }
        };
        let back = back.trim_start_matches(';').trim();
        let reason_base = format!(
            "no block written; {back} (rollback: edits or values from the build may be lost)"
        );
        let note = format!("stamp-recompile: {reason_base}");
        self.say(&format!("{} FAILED {note}", db.block));
        let reason = self.stamp_reason(&db.block, reason_base);
        self.counts
            .conflict_reasons
            .insert(db.block.clone(), reason);
        if !self.counts.failed.iter().any(|n| n == &db.block) {
            self.fail_block(&db.block, note);
        }
        self.stamp_copied.insert(db.block.clone());
        self.stamp_held.insert(db.block.clone());
        seen.insert(db.block.clone());
        self.stamp_pane = None;
        false
    }

    /// Every DB the program held before the stamp pass is present after it; one missing goes
    /// back from the original, else the block FAILED.
    fn check_stamp_dbs(&mut self, before: &BTreeSet<String>) {
        let missing: Vec<String> = (before.iter())
            .filter(|db| !self.has(db))
            .cloned()
            .collect();
        for db in missing {
            if self.stamp_failed || self.session_ended() {
                return;
            }
            self.set_block(&db);
            let base = "missing after the stamp pass";
            if self.stamp_copied.contains(&db) {
                let note = format!(
                    "{base}, its original was already copied back once; the block is absent"
                );
                self.fail_stamp_block(&db, &note);
                continue;
            }
            let Some(side) = self.original.clone() else {
                let note =
                    format!("{base}, no original project to put it back from; the block is absent");
                self.fail_stamp_block(&db, &note);
                continue;
            };
            if !side.blocks.contains(&db) {
                let note = format!(
                    "{base}, its original is not in the original project; the block is absent"
                );
                self.fail_stamp_block(&db, &note);
                continue;
            }
            self.stamp_copied.insert(db.clone());
            match self.restore_checked(&db, false) {
                Ok(_) => {
                    let note = format!("{base}, its original is back");
                    self.say(&format!("{db} stamp-recompile: {note}"));
                    let reason = self.stamp_reason(&db, note);
                    self.counts.conflict_reasons.insert(db.clone(), reason);
                    self.stamp_held.insert(db);
                }
                Err(why) => {
                    if self.session_ended() {
                        return;
                    }
                    let note = format!(
                        "{base}, its original could not be put back: {why}; the block is absent"
                    );
                    self.fail_stamp_block(&db, &note);
                }
            }
        }
    }
}
