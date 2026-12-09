//! `sclbench verify OFFLINE UPLOAD --reconcile`: the same comparison as the
//! rebuild check ([`super::equivalence`]), read in the role "offline project
//! against what the PLC holds". The classes differ: a DB whose structure
//! is equal and whose values differ is the plant running, not a failure; a
//! PLC holds no UDTs, so one only offline is a count; a block only offline
//! was never loaded, and one only in the upload is the one to recover.

use super::{
    db_names::name_declared,
    db_source::named_values,
    equivalence::{Outcome, Pair, Row, compare_blocks, load_pair, new_program},
    interfaces::{declaration_texts, udt_texts_for_project},
    names::{InstanceNames, Names},
    names_from::borrow_names,
    open_project, program_id,
    stl::{Annotations, Selection, render as render_stl},
    subblocks::{code_subblock, declaration_text},
};
use crate::{exit::Failure, symbols::SymbolTable};
use sclbench_mc7::DbOrigin;
use sclbench_s7p::{Block, BlockType, Language, Project, Timestamp};
use serde_json::json;
use std::{collections::BTreeMap, path::Path};

const VALUE_CAP: usize = 50;

pub struct Options {
    pub folder: Option<String>,
    pub new_folder: Option<String>,
    pub json: bool,
}

/// What a block is, read as offline against upload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    CodeEqual,
    CodeDiffers,
    DbEqual,
    /// Structure equal, live values differ.
    DbValues,
    DbLayout,
    OnlyOffline,
    /// A UDT only offline: a PLC holds none.
    UdtOffline,
    OnlyUpload,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::CodeEqual => "code equal",
            Self::CodeDiffers => "code differs",
            Self::DbEqual => "DB equal",
            Self::DbValues => "DB actual values",
            Self::DbLayout => "DB layout differs",
            Self::OnlyOffline => "only offline (not loaded)",
            Self::UdtOffline => "UDT only offline (not a difference)",
            Self::OnlyUpload => "only upload (to recover)",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::CodeEqual => "code_equal",
            Self::CodeDiffers => "code_differs",
            Self::DbEqual => "db_equal",
            Self::DbValues => "db_values_only",
            Self::DbLayout => "db_layout_differs",
            Self::OnlyOffline => "only_offline",
            Self::UdtOffline => "udt_only_offline",
            Self::OnlyUpload => "only_upload",
        }
    }

    pub(crate) fn default_decision(self) -> &'static str {
        match self {
            Self::CodeDiffers | Self::DbLayout => "undecided",
            Self::CodeEqual | Self::DbEqual | Self::UdtOffline => "default: offline",
            Self::DbValues => "default: merged DB",
            Self::OnlyUpload => "default: upload",
            Self::OnlyOffline => "default: drop",
        }
    }

    /// The classes that end the command with exit 1.
    fn fails(self) -> bool {
        matches!(self, Self::CodeDiffers | Self::DbLayout | Self::OnlyUpload)
    }

    pub(crate) const ALL: [Kind; 8] = [
        Self::CodeEqual,
        Self::CodeDiffers,
        Self::DbEqual,
        Self::DbValues,
        Self::DbLayout,
        Self::OnlyOffline,
        Self::UdtOffline,
        Self::OnlyUpload,
    ];
}

/// Which side has the newer code timestamp (`TIMESTAMP1`).
/// A date is evidence, not proof: a block can be recompiled unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NewerByDate {
    Offline,
    Upload,
    Same,
    Unknown,
}

impl NewerByDate {
    pub(crate) fn compare(off: Option<Timestamp>, upl: Option<Timestamp>) -> Self {
        match (off, upl) {
            (Some(o), Some(u)) if o > u => Self::Offline,
            (Some(o), Some(u)) if u > o => Self::Upload,
            (Some(_), Some(_)) => Self::Same,
            _ => Self::Unknown,
        }
    }

    fn key(self) -> Option<&'static str> {
        match self {
            Self::Offline => Some("offline"),
            Self::Upload => Some("upload"),
            Self::Same => Some("same"),
            Self::Unknown => None,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct SideMeta {
    language: Language,
    code_len: usize,
    interface_len: usize,
    local_data_len: u32,
    code_time: Option<Timestamp>,
    interface_time: Option<Timestamp>,
}

impl SideMeta {
    fn from_block(block: &Block) -> Option<Self> {
        let sub = code_subblock(block)?;
        Some(Self {
            language: block.language,
            code_len: sub.lengths[0],
            interface_len: sub.lengths[1],
            local_data_len: sub.local_data_length,
            code_time: sub.code_timestamp(),
            interface_time: sub.interface_timestamp(),
        })
    }

    pub(crate) fn language(&self) -> Language {
        self.language
    }

    pub(crate) fn code_len(&self) -> usize {
        self.code_len
    }

    pub(crate) fn interface_len(&self) -> usize {
        self.interface_len
    }

    pub(crate) fn local_data_len(&self) -> u32 {
        self.local_data_len
    }

    pub(crate) fn code_time(&self) -> Option<Timestamp> {
        self.code_time
    }

    pub(crate) fn interface_time(&self) -> Option<Timestamp> {
        self.interface_time
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ValueDiff {
    member: String,
    offline: String,
    upload: String,
}

impl ValueDiff {
    pub(crate) fn member(&self) -> &str {
        &self.member
    }

    pub(crate) fn offline(&self) -> &str {
        &self.offline
    }

    pub(crate) fn upload(&self) -> &str {
        &self.upload
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct BlockDetail {
    offline_stl: Option<String>,
    upload_stl: Option<String>,
    value_diffs: Vec<ValueDiff>,
    total_value_diffs: usize,
}

impl BlockDetail {
    pub(crate) fn offline_stl(&self) -> Option<&str> {
        self.offline_stl.as_deref()
    }

    pub(crate) fn upload_stl(&self) -> Option<&str> {
        self.upload_stl.as_deref()
    }

    pub(crate) fn value_diffs(&self) -> &[ValueDiff] {
        &self.value_diffs
    }

    pub(crate) fn total_value_diffs(&self) -> usize {
        self.total_value_diffs
    }
}

pub(crate) struct Entry {
    name: String,
    kind: Kind,
    /// A block of the other side that may be this one under another number.
    renumbered: Option<String>,
    fields: Vec<&'static str>,
    notes: Vec<String>,
    offline: Option<SideMeta>,
    upload: Option<SideMeta>,
    newer: NewerByDate,
    offline_hash: String,
    upload_hash: String,
    instance_fb: Option<u16>,
    detail: Option<BlockDetail>,
}

impl Entry {
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn kind(&self) -> Kind {
        self.kind
    }

    pub(crate) fn renumbered(&self) -> Option<&str> {
        self.renumbered.as_deref()
    }

    pub(crate) fn fields(&self) -> &[&'static str] {
        &self.fields
    }

    pub(crate) fn notes(&self) -> &[String] {
        &self.notes
    }

    pub(crate) fn offline(&self) -> Option<&SideMeta> {
        self.offline.as_ref()
    }

    pub(crate) fn upload(&self) -> Option<&SideMeta> {
        self.upload.as_ref()
    }

    pub(crate) fn offline_hash(&self) -> &str {
        &self.offline_hash
    }

    pub(crate) fn upload_hash(&self) -> &str {
        &self.upload_hash
    }

    pub(crate) fn instance_fb(&self) -> Option<u16> {
        self.instance_fb
    }

    pub(crate) fn detail(&self) -> Option<&BlockDetail> {
        self.detail.as_ref()
    }
}

/// The class of a row. A DB is the plant running only when values are all
/// that differ: a missing subblock or another layout ends the command with
/// exit 1, as the structure would not load.
fn kind_of(row: &Row) -> Kind {
    let is_udt = row.key.kind == BlockType::Udt;
    let is_db = row.key.kind == BlockType::Db;
    match &row.outcome {
        Outcome::Equal { .. } if is_db => Kind::DbEqual,
        Outcome::Equal { .. } => Kind::CodeEqual,
        Outcome::Differs { fields, .. } if is_db => match fields.as_slice() {
            ["VALUES"] => Kind::DbValues,
            _ => Kind::DbLayout,
        },
        Outcome::Differs { .. } if is_udt => Kind::DbLayout,
        Outcome::Differs { .. } => Kind::CodeDiffers,
        Outcome::Missing if is_udt => Kind::UdtOffline,
        Outcome::Missing => Kind::OnlyOffline,
        Outcome::Extra => Kind::OnlyUpload,
    }
}

fn find_block(blocks: &[Block], kind: BlockType, number: u32) -> Option<&Block> {
    blocks.iter().find(|b| b.kind == kind && b.number == number)
}

/// A code block only on one side whose code and local data length equal
/// those of a block of the same kind only on the other: a renumbering
/// (multi-instance FBs of a rebuilt upload move by a fixed offset), a hint
/// and never a match, as the interface and the callers may differ. A hint
/// needs a unique pair: two equal stubs on a side say nothing of which is
/// which.
fn renumber_hints(pair: &Pair, entries: &mut [Entry], rows: &[Row]) {
    let find = |blocks: &'_ [Block], row: &Row| {
        find_block(blocks, row.key.kind, row.key.number)
            .and_then(code_subblock)
            .map(|s| (s.code.clone(), s.local_data_length))
    };
    let side = |wanted: Kind, blocks: &[Block]| {
        rows.iter()
            .zip(entries.iter())
            .enumerate()
            // a code block only: a DB's code subblock is its values
            .filter(|(_, (row, e))| e.kind == wanted && row.key.kind != BlockType::Db)
            .filter_map(|(i, (row, _))| Some((i, find(blocks, row)?)))
            .filter(|(_, (code, _))| !code.is_empty())
            .collect::<Vec<_>>()
    };
    let offline = side(Kind::OnlyOffline, &pair.orig);
    let upload = side(Kind::OnlyUpload, &pair.new);
    let mut found = Vec::new();
    for (i, o) in &offline {
        for (j, u) in &upload {
            if o == u && rows[*i].key.kind == rows[*j].key.kind {
                found.push((*i, *j));
            }
        }
    }
    // a pair is a hint only when neither side holds another block equal to
    // it: two equal stubs say nothing of which one moved
    let matches = |pick: fn(&(usize, usize)) -> usize, n: usize| {
        found.iter().filter(|pair| pick(pair) == n).count()
    };
    for &(i, j) in &found {
        if matches(|pair| pair.0, i) != 1 || matches(|pair| pair.1, j) != 1 {
            continue;
        }
        entries[i].renumbered = Some(rows[j].name.clone());
        entries[j].renumbered = Some(rows[i].name.clone());
    }
}

/// The offline and the upload block folders compared in the new classes.
/// The code differs blocks by which side's code timestamp is newer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DateCounts {
    pub(crate) offline: usize,
    pub(crate) upload: usize,
    pub(crate) same: usize,
    pub(crate) unknown: usize,
}

pub struct Reconciled {
    entries: Vec<Entry>,
    orig_folder: String,
    new_folder: String,
}

impl Reconciled {
    pub(crate) fn orig_folder(&self) -> &str {
        &self.orig_folder
    }

    pub(crate) fn new_folder(&self) -> &str {
        &self.new_folder
    }

    pub(crate) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub(crate) fn count(&self, kind: Kind) -> usize {
        self.entries.iter().filter(|e| e.kind == kind).count()
    }

    pub(crate) fn code_differs_by_date(&self) -> DateCounts {
        let mut counts = DateCounts::default();
        for e in self.entries.iter().filter(|e| e.kind == Kind::CodeDiffers) {
            match e.newer {
                NewerByDate::Offline => counts.offline += 1,
                NewerByDate::Upload => counts.upload += 1,
                NewerByDate::Same => counts.same += 1,
                NewerByDate::Unknown => counts.unknown += 1,
            }
        }
        counts
    }

    pub fn failed(&self) -> bool {
        Kind::ALL.iter().any(|&k| k.fails() && self.count(k) > 0)
    }

    fn text(&self) -> String {
        let mut text = String::new();
        for e in self
            .entries
            .iter()
            .filter(|e| e.kind != Kind::CodeEqual && e.kind != Kind::DbEqual)
        {
            let hint = match &e.renumbered {
                Some(other) => format!(" (possibly renumbered: {other})"),
                None => String::new(),
            };
            let dates = format_entry_dates(e);
            text += &format!("{}\t{}{}{}\n", e.name, e.kind.label(), hint, dates);
        }
        let parts = Kind::ALL
            .iter()
            .map(|&k| format!("{} {}", k.label(), self.count(k)))
            .collect::<Vec<_>>();
        text += &parts.join(", ");
        text.push('\n');
        let cd = self.count(Kind::CodeDiffers);
        if cd > 0 {
            let DateCounts {
                offline: off,
                upload: upl,
                same,
                unknown: unk,
            } = self.code_differs_by_date();
            text += &format!(
                "code differs {cd}: offline newer by date {off}, upload newer by date {upl}, same date {same}"
            );
            if unk > 0 {
                text += &format!(", date unknown {unk}");
            }
            text.push('\n');
        }
        text
    }

    fn json(&self) -> serde_json::Value {
        let blocks = self.entries.iter().map(|e| {
            let off_t = e.offline.as_ref().and_then(|m| m.code_time);
            let upl_t = e.upload.as_ref().and_then(|m| m.code_time);
            let off_if = e.offline.as_ref().and_then(|m| m.interface_time);
            let upl_if = e.upload.as_ref().and_then(|m| m.interface_time);
            json!({
                "block": e.name,
                "class": e.kind.key(),
                "possibly_renumbered": e.renumbered,
                "offline_date": off_t.map(|t| t.to_string()),
                "upload_date": upl_t.map(|t| t.to_string()),
                "offline_interface_date": off_if.map(|t| t.to_string()),
                "upload_interface_date": upl_if.map(|t| t.to_string()),
                "newer_by_date": e.newer.key(),
                "differs": e.fields,
                "notes": e.notes,
            })
        });
        let counts = Kind::ALL
            .iter()
            .map(|&k| (k.key().to_owned(), json!(self.count(k))))
            .collect::<serde_json::Map<_, _>>();
        let DateCounts {
            offline: off,
            upload: upl,
            same,
            unknown: unk,
        } = self.code_differs_by_date();
        json!({
            "mode": "reconcile",
            "offline_folder": self.orig_folder,
            "upload_folder": self.new_folder,
            "blocks": blocks.collect::<Vec<_>>(),
            "summary": counts,
            "code_differs_by_date": {
                "offline_newer": off,
                "upload_newer": upl,
                "same_date": same,
                "unknown": unk,
            },
            "ok": !self.failed(),
        })
    }
}

fn format_entry_dates(e: &Entry) -> String {
    if !matches!(e.kind, Kind::CodeDiffers | Kind::DbLayout | Kind::DbValues) {
        return String::new();
    }
    let off_t = e.offline.as_ref().and_then(|m| m.code_time);
    let upl_t = e.upload.as_ref().and_then(|m| m.code_time);
    if off_t.is_none() && upl_t.is_none() {
        return String::new();
    }
    let same_day = matches!((off_t, upl_t), (Some(o), Some(u)) if o.date() == u.date() && o != u);
    let fmt = |t: Option<Timestamp>| match t {
        Some(ts) if same_day => ts.to_string(),
        Some(ts) => ts.date(),
        None => "-".to_owned(),
    };
    let who = match e.newer {
        NewerByDate::Offline => " (offline newer by date)",
        NewerByDate::Upload => " (upload newer by date)",
        NewerByDate::Same => " (same date)",
        NewerByDate::Unknown => "",
    };
    format!("\toffline {}, upload {}{}", fmt(off_t), fmt(upl_t), who)
}

#[cfg(test)]
fn reconcile_pair(pair: Pair) -> Reconciled {
    let rows = compare_blocks(&pair.orig, &pair.new);
    reconcile_pair_with_rows(&pair, &rows)
}

fn populate_details(
    off_proj: &Project,
    upl_proj: &Project,
    pair: &Pair,
    rows: &[Row],
    result: &mut Reconciled,
) -> Result<(), Failure> {
    let off_symbols = SymbolTable::for_project(off_proj);
    let upl_symbols = SymbolTable::for_project(upl_proj);
    let off_udts = udt_texts_for_project(off_proj, Some(&pair.orig_folder), None)?;
    let empty_names = Names::default();
    let off_sel = Selection::new(&pair.orig, &off_udts, &off_symbols, &empty_names);
    let mut upl_named = pair.new.clone();
    borrow_names(&mut upl_named, &pair.orig);
    let upl_sel = Selection::new(&upl_named, &off_udts, &upl_symbols, &empty_names);
    let off_texts = declaration_texts(&pair.orig, &off_udts);
    let empty_instances = InstanceNames::default();
    let plain = Annotations {
        offsets: false,
        registers: false,
        exact_reals: false,
    };

    for (entry, row) in result.entries.iter_mut().zip(rows.iter()) {
        match entry.kind {
            Kind::CodeDiffers | Kind::DbLayout => {
                let off_stl = find_block(&pair.orig, row.key.kind, row.key.number)
                    .map(|b| render_stl(b, &off_sel, &plain).unwrap_or_else(|e| e.message()));
                let upl_stl = find_block(&upl_named, row.key.kind, row.key.number)
                    .map(|b| render_stl(b, &upl_sel, &plain).unwrap_or_else(|e| e.message()));
                entry.detail = Some(BlockDetail {
                    offline_stl: off_stl,
                    upload_stl: upl_stl,
                    ..BlockDetail::default()
                });
            }
            Kind::DbValues => {
                if let (Some(ob), Some(ub)) = (
                    find_block(&pair.orig, row.key.kind, row.key.number),
                    find_block(&pair.new, row.key.kind, row.key.number),
                ) && let (Some(oc), Some(uc)) = (code_subblock(ob), code_subblock(ub))
                {
                    let detail = db_value_diffs(ob, oc, uc, &off_texts, &empty_instances);
                    entry.detail = Some(detail);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn db_value_diffs(
    off_block: &Block,
    off_code: &sclbench_s7p::Subblock,
    upl_code: &sclbench_s7p::Subblock,
    off_texts: &BTreeMap<String, String>,
    instances: &InstanceNames,
) -> BlockDetail {
    let off_vals = named_values(off_block, off_code, off_texts, instances);
    let mut upl_contents = sclbench_mc7::db_contents(&off_code.interface, &upl_code.code);
    if let Some(text) = declaration_text(off_block) {
        let _ = name_declared(&mut upl_contents, &text, off_texts);
    }
    let mut diffs = Vec::new();
    let mut total = 0;
    for (o, u) in off_vals.iter().zip(upl_contents.values.iter()) {
        if o.literal != u.literal {
            total += 1;
            if diffs.len() < VALUE_CAP {
                diffs.push(ValueDiff {
                    member: o.path.clone(),
                    offline: o.literal.clone().unwrap_or_else(|| "?".to_owned()),
                    upload: u.literal.clone().unwrap_or_else(|| "?".to_owned()),
                });
            }
        }
    }
    BlockDetail {
        value_diffs: diffs,
        total_value_diffs: total,
        ..BlockDetail::default()
    }
}

pub fn compute(
    offline: &Path,
    upload: &Path,
    options: &Options,
    with_details: bool,
) -> Result<Reconciled, Failure> {
    let pair = load_pair(
        offline,
        upload,
        options.folder.as_deref(),
        options.new_folder.as_deref(),
    )?;
    let rows = compare_blocks(&pair.orig, &pair.new);
    let mut result = reconcile_pair_with_rows(&pair, &rows);
    if with_details {
        let off_proj = open_project(offline).map_err(Failure::diagnostics)?;
        let upl_proj = open_project(upload).map_err(Failure::diagnostics)?;
        populate_details(&off_proj, &upl_proj, &pair, &rows, &mut result)?;
    }
    Ok(result)
}

pub(crate) fn compute_projects(
    offline: &Project,
    upload: &Project,
    offline_folder: Option<&str>,
    upload_folder: Option<&str>,
    with_details: bool,
) -> Result<Reconciled, Failure> {
    let orig_folder = program_id(offline, offline_folder)?;
    let new_folder = new_program(upload, offline, &orig_folder, upload_folder)?;
    let pair = Pair {
        orig: offline
            .blocks(Some(&orig_folder))
            .map_err(|e| Failure::diagnostics(e.to_string()))?,
        new: upload
            .blocks(Some(&new_folder))
            .map_err(|e| Failure::diagnostics(e.to_string()))?,
        orig_folder,
        new_folder,
    };
    let rows = compare_blocks(&pair.orig, &pair.new);
    let mut result = reconcile_pair_with_rows(&pair, &rows);
    if with_details {
        populate_details(offline, upload, &pair, &rows, &mut result)?;
    }
    Ok(result)
}

fn block_hash(block: Option<&Block>) -> String {
    let Some(sub) = block.and_then(code_subblock) else {
        return String::new();
    };
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    feed(&sub.code);
    feed(&[0xff]);
    feed(&sub.interface);
    feed(&sub.local_data_length.to_le_bytes());
    format!("{h:016x}")
}

fn db_instance_fb(off_block: Option<&Block>, upl_block: Option<&Block>) -> Option<u16> {
    let from_block = |b: &Block| {
        if b.kind != BlockType::Db {
            return None;
        }
        let sub = code_subblock(b)?;
        match sclbench_mc7::db_origin(&sub.interface)? {
            DbOrigin::Fb(fb) => Some(fb),
            DbOrigin::Global | DbOrigin::Udt(_) | DbOrigin::Sfb(_) => None,
        }
    };
    off_block
        .and_then(from_block)
        .or_else(|| upl_block.and_then(from_block))
}

fn reconcile_pair_with_rows(pair: &Pair, rows: &[Row]) -> Reconciled {
    let mut entries = rows
        .iter()
        .map(|row| {
            let (fields, notes) = match &row.outcome {
                Outcome::Equal { notes } => (Vec::new(), notes.clone()),
                Outcome::Differs { fields, notes } => (fields.clone(), notes.clone()),
                Outcome::Missing | Outcome::Extra => (Vec::new(), Vec::new()),
            };
            let off_block = find_block(&pair.orig, row.key.kind, row.key.number);
            let upl_block = find_block(&pair.new, row.key.kind, row.key.number);
            let offline = off_block.and_then(SideMeta::from_block);
            let upload = upl_block.and_then(SideMeta::from_block);
            let newer = NewerByDate::compare(
                offline.as_ref().and_then(|m| m.code_time),
                upload.as_ref().and_then(|m| m.code_time),
            );
            Entry {
                name: row.name.clone(),
                kind: kind_of(row),
                renumbered: None,
                fields,
                notes,
                offline,
                upload,
                newer,
                offline_hash: block_hash(off_block),
                upload_hash: block_hash(upl_block),
                instance_fb: db_instance_fb(off_block, upl_block),
                detail: None,
            }
        })
        .collect::<Vec<_>>();
    renumber_hints(pair, &mut entries, rows);
    Reconciled {
        entries,
        orig_folder: pair.orig_folder.clone(),
        new_folder: pair.new_folder.clone(),
    }
}

pub fn print_output(result: &Reconciled, json: bool) -> Result<(), Failure> {
    match json {
        true => outln!("{}", result.json())?,
        false => out!("{}", result.text())?,
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_s7p::Subblock;
    use sclbench_s7p::SubblockKind;

    fn sub(code: &[u8], interface: &[u8]) -> Subblock {
        Subblock {
            kind: SubblockKind::FcCode,
            instance_access: None,
            language: Language::Scl,
            lengths: [code.len(), interface.len(), 0],
            local_data_length: 10,
            code: code.to_vec(),
            interface: interface.to_vec(),
            extra: Vec::new(),
            timestamp1: Vec::new(),
            timestamp2: Vec::new(),
            author: Vec::new(),
            family: Vec::new(),
            name: Vec::new(),
            version: Vec::new(),
        }
    }

    fn ts(days: u16, ms: u32) -> Vec<u8> {
        let mut v = Vec::with_capacity(6);
        v.extend_from_slice(&ms.to_be_bytes());
        v.extend_from_slice(&days.to_be_bytes());
        v
    }

    fn block(kind: BlockType, number: u32, s: Subblock) -> Block {
        Block {
            problems: Vec::new(),
            id: String::new(),
            kind,
            number,
            language: Language::Scl,
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks: vec![s],
        }
    }

    const IFACE: [u8; 10] = [1, 0, 0, 2, 0, 0, 0, 2, 5, 9];

    fn code(kind: BlockType, number: u32, body: &[u8]) -> Block {
        block(kind, number, sub(body, &IFACE))
    }

    /// A DB: layout record (interface) and values (code).
    fn db(number: u32, interface: &[u8], values: &[u8]) -> Block {
        block(BlockType::Db, number, sub(values, interface))
    }

    /// A block with no subblock at all: the field a comparison finds is
    /// `SUBBLOCK`, as an upload of a kept block may carry none.
    fn bare(kind: BlockType, number: u32) -> Block {
        Block {
            subblocks: Vec::new(),
            ..block(kind, number, sub(&[], &[]))
        }
    }

    fn udt(number: u32) -> Block {
        block(BlockType::Udt, number, sub(b"TYPE END_TYPE", &[]))
    }

    fn classes(offline: Vec<Block>, upload: Vec<Block>) -> Vec<(String, Kind)> {
        let pair = Pair {
            orig_folder: "1".into(),
            new_folder: "1".into(),
            orig: offline,
            new: upload,
        };
        reconcile_pair(pair)
            .entries
            .into_iter()
            .map(|e| (e.name, e.kind))
            .collect()
    }

    #[test]
    fn one_row_per_class() {
        use BlockType::{Fb, Fc, Ob};
        let offline = vec![
            code(Ob, 1, &[1, 2, 3, 4]),
            code(Fc, 1, &[1, 2, 3, 4]),
            code(Fc, 2, &[1, 2, 3, 4]),
            db(1, &[], &[0, 0]),
            db(2, &[], &[0, 0]),
            code(Fb, 5, &[9, 9, 9, 9]),
            udt(1),
        ];
        let upload = vec![
            code(Ob, 1, &[1, 2, 3, 4]),
            code(Fc, 1, &[9, 2, 3, 4]),
            db(1, &[], &[0, 0]),
            db(2, &[], &[0, 1]),
            code(Fb, 6, &[5, 5, 5, 5]),
        ];
        let got = classes(offline, upload);
        let want = [
            ("OB1", Kind::CodeEqual),
            ("FC1", Kind::CodeDiffers),
            ("FC2", Kind::OnlyOffline),
            ("FB5", Kind::OnlyOffline),
            ("FB6", Kind::OnlyUpload),
            ("DB1", Kind::DbEqual),
            ("DB2", Kind::DbValues),
            ("UDT1", Kind::UdtOffline),
        ];
        for (name, kind) in want {
            let found = got.iter().find(|(n, _)| n == name);
            assert_eq!(found.map(|f| f.1), Some(kind), "{name}");
        }
    }

    /// Only a DB whose sole difference is its values is the plant running;
    /// any other field it differs in (a missing subblock, the layout) is a
    /// difference that ends the command.
    #[test]
    fn a_db_differs_in_anything_but_values_is_a_layout_difference() {
        // (offline, upload, class): the values differ, the layout does not
        let values = classes(
            vec![db(1, &[1, 0, 0, 2, 0, 0, 0, 2, 5, 9], &[0, 0])],
            vec![db(1, &[1, 0, 0, 2, 0, 0, 0, 2, 5, 9], &[0, 1])],
        );
        assert_eq!(values[0].1, Kind::DbValues);
        // the layout record differs, the values do not
        let layout = classes(
            vec![db(1, &[1, 0, 0, 2, 0, 0, 0, 2, 5, 9], &[0, 0])],
            vec![db(1, &[1, 0, 0, 3, 0, 0, 0, 3, 5, 9, 9], &[0, 0])],
        );
        assert_eq!(layout[0].1, Kind::DbLayout);
        // no code subblock at all: the field is `SUBBLOCK`, not values
        let gone = classes(vec![db(1, &[], &[0, 0])], vec![bare(BlockType::Db, 1)]);
        assert_eq!(gone[0].1, Kind::DbLayout);
        assert!(Kind::DbLayout.fails());
        assert!(!Kind::DbValues.fails());
    }

    #[test]
    fn failing_classes() {
        let failing = Kind::ALL
            .iter()
            .filter(|k| k.fails())
            .copied()
            .collect::<Vec<_>>();
        assert_eq!(
            failing,
            [Kind::CodeDiffers, Kind::DbLayout, Kind::OnlyUpload]
        );
    }

    #[test]
    fn renumbered_block_is_a_hint_not_a_match() {
        let pair = Pair {
            orig_folder: "1".into(),
            new_folder: "1".into(),
            orig: vec![code(BlockType::Fb, 63, &[7, 7, 7, 7])],
            new: vec![code(BlockType::Fb, 363, &[7, 7, 7, 7])],
        };
        let r = reconcile_pair(pair);
        let hints = r.entries.iter().map(|e| (e.kind, e.renumbered.clone()));
        assert_eq!(
            hints.collect::<Vec<_>>(),
            [
                (Kind::OnlyOffline, Some("FB363".to_owned())),
                (Kind::OnlyUpload, Some("FB63".to_owned())),
            ]
        );
        assert!(r.failed());
    }

    /// Two equal stubs on a side say nothing of which is which: only a
    /// unique pair is a hint, and a block of another kind is no pair.
    #[test]
    fn a_renumbering_hint_needs_a_unique_pair_of_one_kind() {
        let hints = |orig: Vec<Block>, new: Vec<Block>| {
            let pair = Pair {
                orig_folder: "1".into(),
                new_folder: "1".into(),
                orig,
                new,
            };
            reconcile_pair(pair)
                .entries
                .into_iter()
                .map(|e| (e.name, e.renumbered))
                .collect::<Vec<_>>()
        };
        // (offline blocks, upload blocks, the hints found)
        type Case = (
            Vec<Block>,
            Vec<Block>,
            &'static [(&'static str, Option<&'static str>)],
        );
        let cases: [Case; 4] = [
            // two offline blocks of one code, one upload block: no hint
            (
                vec![
                    code(BlockType::Fb, 5, &[7, 7]),
                    code(BlockType::Fb, 6, &[7, 7]),
                ],
                vec![code(BlockType::Fb, 360, &[7, 7])],
                &[("FB5", None), ("FB6", None), ("FB360", None)],
            ),
            // one offline block, two upload blocks of one code: no hint
            (
                vec![code(BlockType::Fb, 7, &[9, 9])],
                vec![
                    code(BlockType::Fb, 361, &[9, 9]),
                    code(BlockType::Fb, 362, &[9, 9]),
                ],
                &[("FB7", None), ("FB361", None), ("FB362", None)],
            ),
            // one pair of each: a unique 1:1 match, the hint stands
            (
                vec![code(BlockType::Fb, 8, &[3, 3])],
                vec![code(BlockType::Fb, 363, &[3, 3])],
                &[("FB8", Some("FB363")), ("FB363", Some("FB8"))],
            ),
            // equal code of another kind (an FC against an FB) is no pair
            (
                vec![code(BlockType::Fc, 8, &[3, 3])],
                vec![code(BlockType::Fb, 363, &[3, 3])],
                &[("FC8", None), ("FB363", None)],
            ),
        ];
        for (orig, new, want) in cases {
            let got = hints(orig, new);
            let want = want
                .iter()
                .map(|(name, other)| (name.to_string(), other.map(str::to_owned)))
                .collect::<Vec<_>>();
            assert_eq!(got, want);
        }
    }

    #[test]
    fn only_offline_and_udt_alone_do_not_fail() {
        let pair = Pair {
            orig_folder: "1".into(),
            new_folder: "1".into(),
            orig: vec![code(BlockType::Fc, 1, &[1, 2]), udt(3)],
            new: vec![],
        };
        let r = reconcile_pair(pair);
        assert!(!r.failed());
        assert_eq!(r.count(Kind::UdtOffline), 1);
    }

    #[test]
    fn dates_and_newer_summary_in_text_and_json() {
        let mut s_off1 = sub(&[1, 2], &IFACE);
        s_off1.timestamp1 = ts(14891, 0); // 2024-10-08
        let mut s_upl1 = sub(&[9, 2], &IFACE);
        s_upl1.timestamp1 = ts(13087, 0); // 2019-10-31

        let mut s_off2 = sub(&[1, 2], &IFACE);
        s_off2.timestamp1 = ts(13087, 0);
        let mut s_upl2 = sub(&[9, 2], &IFACE);
        s_upl2.timestamp1 = ts(13087, 0);

        let pair = Pair {
            orig_folder: "1".into(),
            new_folder: "1".into(),
            orig: vec![
                block(BlockType::Fc, 1, s_off1),
                block(BlockType::Fc, 2, s_off2),
            ],
            new: vec![
                block(BlockType::Fc, 1, s_upl1),
                block(BlockType::Fc, 2, s_upl2),
            ],
        };
        let r = reconcile_pair(pair);
        let text = r.text();
        assert!(text.contains("offline 2024-10-08, upload 2019-10-31 (offline newer by date)"));
        assert!(text.contains("offline 2019-10-31, upload 2019-10-31 (same date)"));
        assert!(text.contains(
            "code differs 2: offline newer by date 1, upload newer by date 0, same date 1"
        ));

        let j = r.json();
        assert_eq!(j["code_differs_by_date"]["offline_newer"], 1);
        assert_eq!(j["code_differs_by_date"]["same_date"], 1);
        assert_eq!(j["blocks"][0]["newer_by_date"], "offline");
        assert_eq!(j["blocks"][1]["newer_by_date"], "same");
    }

    /// The report a person decides from: a code differs block shows both dates, its STL (escaped)
    /// and "undecided"; an equal block its default.
    #[test]
    fn the_html_report_shows_dates_stl_and_decisions() {
        let mut off = sub(&[1, 2], &IFACE);
        off.timestamp1 = ts(14891, 0);
        let mut upl = sub(&[9, 2], &IFACE);
        upl.timestamp1 = ts(13087, 0);
        let pair = Pair {
            orig_folder: "1".into(),
            new_folder: "1".into(),
            orig: vec![
                block(BlockType::Fc, 1, off),
                code(BlockType::Fc, 2, &[3, 3]),
            ],
            new: vec![
                block(BlockType::Fc, 1, upl),
                code(BlockType::Fc, 2, &[3, 3]),
            ],
        };
        let mut r = reconcile_pair(pair);
        r.entries[0].detail = Some(BlockDetail {
            offline_stl: Some("L 1\n<T>".into()),
            ..BlockDetail::default()
        });
        let html = crate::report::reconcile::render(&r, "off", "upl");
        for want in [
            "id=\"code_differs\"",
            "off: 2024-10-08",
            "upl: 2019-10-31",
            "offline newer by date <strong>1</strong>",
            "&lt;T&gt;",
            ">undecided<",
            ">default: offline<",
        ] {
            assert!(html.contains(want), "{want} missing");
        }
        assert!(!html.contains("<T>"));
    }
}
