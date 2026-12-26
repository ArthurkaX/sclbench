//! `sclbench verify OFFLINE UPLOAD --reconcile`: the same comparison as the
//! rebuild check ([`super::equivalence`]), read in the role "offline project
//! against what the PLC holds". The classes differ: a DB whose structure
//! is equal and whose values differ is the plant running, not a failure; a
//! PLC holds no UDTs, so one only offline is a count; a block only offline
//! was never loaded, and one only in the upload is the one to recover.

use super::super::names::matching::{InterfaceMatch, code_counts, interface_match};
use super::super::{
    core::naming::{InstanceNames, Names},
    core::subblocks::{code_subblock, declaration_text, holds_code},
    db::db_source::named_values,
    db_names::name_declared,
    equivalence::{
        Outcome, Pair, Row, compare_blocks, compare_blocks_matching, load_pair, new_program,
    },
    interfaces::{declaration_texts, udt_texts_for_project},
    names_from::borrow_names,
    open_project, program_id,
    stl::{Annotations, Selection, render as render_stl},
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
    /// Compare only these blocks (the single-block recheck after a take); empty compares all.
    pub only: Vec<String>,
}

/// What a block is, read as offline against upload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    CodeEqual,
    /// The interface matches but the code does not: `names-from` calls the
    /// same case "interface equal, code differs".
    InterfaceEqual,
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
            Self::InterfaceEqual => "interface equal, code differs",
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
            Self::InterfaceEqual => "interface_equal",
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
            Self::CodeDiffers | Self::InterfaceEqual | Self::DbLayout => "undecided",
            Self::CodeEqual | Self::DbEqual | Self::UdtOffline => "default: offline",
            Self::DbValues => "default: merged DB",
            Self::OnlyUpload => "default: upload",
            Self::OnlyOffline => "default: drop",
        }
    }

    /// The classes that end the command with exit 1.
    fn fails(self) -> bool {
        matches!(
            self,
            Self::CodeDiffers | Self::InterfaceEqual | Self::DbLayout | Self::OnlyUpload
        )
    }

    pub(crate) const ALL: [Kind; 9] = [
        Self::CodeEqual,
        Self::InterfaceEqual,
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
    /// The work-memory size the online listing shows: the code length plus 36 bytes for OB,
    /// FC, FB and DB; `None` where no such size exists (UDT, SFC, SFB).
    size: Option<u32>,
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
            size: matches!(
                block.kind,
                BlockType::Ob | BlockType::Fc | BlockType::Fb | BlockType::Db
            )
            .then(|| u32::try_from(sub.lengths[0]).ok())
            .flatten()
            .map(|n| n + 36),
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

/// One side of a renumber hint: the block of the other side with the same
/// code, and how their interfaces compare.
#[derive(Clone, Debug)]
struct RenumberTarget {
    name: String,
    interface: InterfaceMatch,
}

pub(crate) struct Entry {
    name: String,
    kind: Kind,
    /// The offline block's code found at an upload block under another number.
    renumber_offline: Option<RenumberTarget>,
    /// The upload block's code found at an offline block under another number.
    renumber_upload: Option<RenumberTarget>,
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

    /// The one-sided block's other number as `possibly_renumbered` has
    /// always shown it; two-sided blocks name their partners by side.
    pub(crate) fn renumbered(&self) -> Option<&str> {
        match self.kind {
            Kind::OnlyOffline => self.offline_now_at(),
            Kind::OnlyUpload => self.upload_was_at(),
            _ => None,
        }
    }

    pub(crate) fn offline_now_at(&self) -> Option<&str> {
        self.renumber_offline
            .as_ref()
            .map(|target| target.name.as_str())
    }

    pub(crate) fn offline_now_at_interface(&self) -> Option<&'static str> {
        self.renumber_offline
            .as_ref()
            .map(|target| target.interface.label())
    }

    pub(crate) fn upload_was_at(&self) -> Option<&str> {
        self.renumber_upload
            .as_ref()
            .map(|target| target.name.as_str())
    }

    pub(crate) fn upload_was_at_interface(&self) -> Option<&'static str> {
        self.renumber_upload
            .as_ref()
            .map(|target| target.interface.label())
    }

    /// The hint as text: one-sided keeps the old `other number` wording
    /// with the interface match added; a two-sided block names each side,
    /// even when both partners have the same number.
    pub(crate) fn renumber_note(&self) -> Option<String> {
        if matches!(self.kind, Kind::OnlyOffline | Kind::OnlyUpload) {
            let target = match self.kind {
                Kind::OnlyOffline => self.renumber_offline.as_ref(),
                Kind::OnlyUpload => self.renumber_upload.as_ref(),
                _ => None,
            }?;
            return Some(format!("{}, {}", target.name, target.interface.label()));
        }
        let mut parts = Vec::new();
        if let Some(target) = &self.renumber_offline {
            parts.push(format!(
                "offline now at {}, {}",
                target.name,
                target.interface.label()
            ));
        }
        if let Some(target) = &self.renumber_upload {
            parts.push(format!(
                "upload was at {}, {}",
                target.name,
                target.interface.label()
            ));
        }
        (!parts.is_empty()).then(|| parts.join("; "))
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
        Outcome::Differs { fields, .. }
            if fields.contains(&"MC5CODE") && !fields.contains(&"SSBPART") =>
        {
            Kind::InterfaceEqual
        }
        Outcome::Differs { .. } => Kind::CodeDiffers,
        Outcome::UnreachableBe { .. } if is_db => Kind::DbLayout,
        Outcome::UnreachableBe { .. } => Kind::CodeEqual,
        Outcome::Restored { .. } if is_db => Kind::DbLayout,
        Outcome::Restored { .. } => Kind::CodeDiffers,
        Outcome::Missing if is_udt => Kind::UdtOffline,
        Outcome::Missing => Kind::OnlyOffline,
        Outcome::Extra => Kind::OnlyUpload,
    }
}

fn find_block(blocks: &[Block], kind: BlockType, number: u32) -> Option<&Block> {
    blocks.iter().find(|b| b.kind == kind && b.number == number)
}

struct HintBlock<'a> {
    row: usize,
    block: &'a Block,
    code: &'a [u8],
    local_data: u32,
}

fn hint_block<'a>(block: &'a Block, row: usize) -> Option<HintBlock<'a>> {
    if !holds_code(block) {
        return None;
    }
    let sub = code_subblock(block)?;
    if sub.code.is_empty() {
        return None;
    }
    Some(HintBlock {
        row,
        block,
        code: &sub.code,
        local_data: sub.local_data_length,
    })
}

/// A hint joins a code block only on one side, or one whose same-number
/// pair is code-different, to a block of the same kind and code with the
/// same local data length on the other side, under another number. The code
/// must be unique among all code blocks of that kind on both sides (any
/// class, including equal blocks, counts), and the hint is never a match.
fn renumber_hints(pair: &Pair, entries: &mut [Entry], rows: &[Row]) {
    let mut offline = Vec::new();
    let mut upload = Vec::new();
    let mut counts = code_counts(&pair.orig);
    for (key, count) in code_counts(&pair.new) {
        *counts.entry(key).or_insert(0) += count;
    }
    for (row_ix, (row, entry)) in rows.iter().zip(entries.iter()).enumerate() {
        let two_sided = matches!(entry.kind, Kind::CodeDiffers | Kind::InterfaceEqual);
        for (block, side_candidate, hint_side) in [
            (
                find_block(&pair.orig, row.key.kind, row.key.number),
                entry.kind == Kind::OnlyOffline || two_sided,
                0u8,
            ),
            (
                find_block(&pair.new, row.key.kind, row.key.number),
                entry.kind == Kind::OnlyUpload || two_sided,
                1u8,
            ),
        ] {
            let Some(block) = block else { continue };
            let Some(sub) = code_subblock(block) else {
                continue;
            };
            if !holds_code(block) || sub.code.is_empty() {
                continue;
            }
            if !side_candidate {
                continue;
            }
            let Some(hint) = hint_block(block, row_ix) else {
                continue;
            };
            match hint_side {
                0 => offline.push(hint),
                _ => upload.push(hint),
            }
        }
    }
    for o in &offline {
        if counts.get(&(o.block.kind, o.code.to_vec())) != Some(&2) {
            continue;
        }
        for u in &upload {
            if o.block.kind != u.block.kind
                || o.block.number == u.block.number
                || o.code != u.code
                || o.local_data != u.local_data
            {
                continue;
            }
            let interface = interface_match(o.block, u.block);
            entries[o.row].renumber_offline = Some(RenumberTarget {
                name: rows[u.row].name.clone(),
                interface,
            });
            entries[u.row].renumber_upload = Some(RenumberTarget {
                name: rows[o.row].name.clone(),
                interface,
            });
        }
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
    upload_empty: bool,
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
        for e in self
            .entries
            .iter()
            .filter(|e| matches!(e.kind, Kind::CodeDiffers | Kind::InterfaceEqual))
        {
            match e.newer {
                NewerByDate::Offline => counts.offline += 1,
                NewerByDate::Upload => counts.upload += 1,
                NewerByDate::Same => counts.same += 1,
                NewerByDate::Unknown => counts.unknown += 1,
            }
        }
        counts
    }

    pub fn upload_empty(&self) -> bool {
        self.upload_empty
    }

    pub fn failed(&self) -> bool {
        self.upload_empty || Kind::ALL.iter().any(|&k| k.fails() && self.count(k) > 0)
    }

    /// An upload folder without blocks cannot be reconciled: its comparison would consist of
    /// only-offline rows and look clean. The message names the folder and the command exit.
    fn upload_empty_text(&self) -> String {
        format!(
            "the upload folder {} has no blocks: nothing to compare (only offline blocks are listed)",
            self.new_folder
        )
    }

    fn text(&self) -> String {
        let mut text = String::new();
        if self.upload_empty {
            text += &format!("error: {}\n", self.upload_empty_text());
        }
        for e in self
            .entries
            .iter()
            .filter(|e| e.kind != Kind::CodeEqual && e.kind != Kind::DbEqual)
        {
            let hint = match e.renumber_note() {
                Some(note) => format!(" (possibly renumbered: {note})"),
                None => String::new(),
            };
            let notes = match e.notes.is_empty() {
                true => String::new(),
                false => format!(" ({})", e.notes.join("; ")),
            };
            let dates = format_entry_dates(e);
            text += &format!("{}\t{}{}{}{}\n", e.name, e.kind.label(), hint, notes, dates);
        }
        let parts = Kind::ALL
            .iter()
            .map(|&k| format!("{} {}", k.label(), self.count(k)))
            .collect::<Vec<_>>();
        text += &parts.join(", ");
        text.push('\n');
        let cd = self.count(Kind::CodeDiffers) + self.count(Kind::InterfaceEqual);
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
                "possibly_renumbered": e.renumbered(),
                "offline_now_at": e.offline_now_at(),
                "offline_now_at_interface": e.offline_now_at_interface(),
                "upload_was_at": e.upload_was_at(),
                "upload_was_at_interface": e.upload_was_at_interface(),
                "offline_date": off_t.map(|t| t.to_string()),
                "upload_date": upl_t.map(|t| t.to_string()),
                "offline_interface_date": off_if.map(|t| t.to_string()),
                "upload_interface_date": upl_if.map(|t| t.to_string()),
                "offline_size": e.offline.as_ref().and_then(|m| m.size),
                "upload_size": e.upload.as_ref().and_then(|m| m.size),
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
            "upload_empty": self.upload_empty,
            "error": self.upload_empty.then(|| self.upload_empty_text()),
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
    if !matches!(
        e.kind,
        Kind::CodeDiffers | Kind::InterfaceEqual | Kind::DbLayout | Kind::DbValues
    ) {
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
        ignore_label_names: false,
        written_calls: true,
    };

    for (entry, row) in result.entries.iter_mut().zip(rows.iter()) {
        match entry.kind {
            Kind::CodeDiffers | Kind::InterfaceEqual | Kind::DbLayout => {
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
    let rows = compare_blocks_matching(&pair.orig, &pair.new, &options.only);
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
                Outcome::Restored { notes } => (Vec::new(), notes.clone()),
                Outcome::UnreachableBe { notes } => (Vec::new(), notes.clone()),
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
                renumber_offline: None,
                renumber_upload: None,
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
        upload_empty: pair.new.is_empty(),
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
            attributes: 0,
            password: 0,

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
    const OTHER_IFACE: [u8; 10] = [1, 0, 0, 2, 0, 0, 0, 2, 6, 9];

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
    fn matching_rows_limit_the_comparison_to_one_block() {
        use BlockType::Fc;
        let offline = vec![code(Fc, 1, &[1, 2, 3, 4]), code(Fc, 2, &[1, 2, 3, 4])];
        let upload = vec![code(Fc, 1, &[9, 2, 3, 4]), code(Fc, 2, &[9, 2, 3, 4])];
        let one = compare_blocks_matching(&offline, &upload, &["fc1".into()]);
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].name, "FC1");
        let both = compare_blocks_matching(&offline, &upload, &["FC1".into(), "FC2".into()]);
        assert_eq!(both.len(), 2);
        let all = compare_blocks_matching(&offline, &upload, &[]);
        assert_eq!(all.len(), 2);
        assert!(compare_blocks_matching(&offline, &upload, &["FC9".into()]).is_empty());
    }

    #[test]
    fn one_row_per_class() {
        use BlockType::{Fb, Fc, Ob};
        let offline = vec![
            code(Ob, 1, &[1, 2, 3, 4]),
            code(Fc, 1, &[1, 2, 3, 4]),
            code(Fc, 2, &[1, 2, 3, 4]),
            block(Fc, 3, sub(&[1, 2, 3, 4], &IFACE)),
            db(1, &[], &[0, 0]),
            db(2, &[], &[0, 0]),
            code(Fb, 5, &[9, 9, 9, 9]),
            udt(1),
        ];
        let upload = vec![
            code(Ob, 1, &[1, 2, 3, 4]),
            code(Fc, 1, &[9, 2, 3, 4]),
            block(Fc, 3, sub(&[9, 2, 3, 4], &OTHER_IFACE)),
            db(1, &[], &[0, 0]),
            db(2, &[], &[0, 1]),
            code(Fb, 6, &[5, 5, 5, 5]),
        ];
        let got = classes(offline, upload);
        let want = [
            ("OB1", Kind::CodeEqual),
            ("FC1", Kind::InterfaceEqual),
            ("FC2", Kind::OnlyOffline),
            ("FC3", Kind::CodeDiffers),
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
            [
                Kind::InterfaceEqual,
                Kind::CodeDiffers,
                Kind::DbLayout,
                Kind::OnlyUpload
            ]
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
        let hints = r
            .entries
            .iter()
            .map(|e| (e.kind, e.renumbered().map(str::to_owned)));
        assert_eq!(
            hints.collect::<Vec<_>>(),
            [
                (Kind::OnlyOffline, Some("FB363".to_owned())),
                (Kind::OnlyUpload, Some("FB63".to_owned())),
            ]
        );
        assert_eq!(
            r.entries
                .iter()
                .map(|e| e.renumber_note())
                .collect::<Vec<_>>(),
            [
                Some("FB363, same interface".to_owned()),
                Some("FB63, same interface".to_owned()),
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
                .map(|e| {
                    let other = e.renumbered().map(str::to_owned);
                    (e.name, other)
                })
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
    fn a_two_sided_swap_names_both_sides_and_the_interface() {
        let r = reconcile_pair(Pair {
            orig_folder: "1".into(),
            new_folder: "1".into(),
            orig: vec![
                code(BlockType::Fb, 54, &[1, 1]),
                code(BlockType::Fb, 57, &[2, 2]),
            ],
            new: vec![
                code(BlockType::Fb, 54, &[2, 2]),
                code(BlockType::Fb, 57, &[1, 1]),
            ],
        });
        let entry = |name: &str| r.entries.iter().find(|e| e.name == name).unwrap();
        assert_eq!(entry("FB54").kind, Kind::InterfaceEqual);
        assert_eq!(entry("FB54").renumbered(), None);
        assert_eq!(entry("FB54").offline_now_at(), Some("FB57"));
        assert_eq!(entry("FB54").upload_was_at(), Some("FB57"));
        assert_eq!(
            entry("FB54").offline_now_at_interface(),
            Some("same interface")
        );
        assert_eq!(
            entry("FB54").upload_was_at_interface(),
            Some("same interface")
        );
        assert_eq!(
            entry("FB54").renumber_note().as_deref(),
            Some("offline now at FB57, same interface; upload was at FB57, same interface")
        );
        assert_eq!(entry("FB57").offline_now_at(), Some("FB54"));
        assert_eq!(entry("FB57").upload_was_at(), Some("FB54"));
        assert_eq!(entry("FB57").renumbered(), None);

        let j = r.json();
        let row = |name: &str| {
            j["blocks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["block"] == name)
                .unwrap()
        };
        assert_eq!(row("FB54")["possibly_renumbered"], serde_json::Value::Null);
        assert_eq!(row("FB54")["offline_now_at"], "FB57");
        assert_eq!(row("FB54")["offline_now_at_interface"], "same interface");
        assert_eq!(row("FB54")["upload_was_at"], "FB57");
        assert_eq!(row("FB54")["upload_was_at_interface"], "same interface");
        assert_eq!(row("FB57")["offline_now_at"], "FB54");
        assert_eq!(row("FB57")["upload_was_at"], "FB54");

        let text = r.text();
        assert!(
            text.contains(
                "FB54\tinterface equal, code differs (possibly renumbered: \
                 offline now at FB57, same interface; upload was at FB57, same interface)\n"
            ),
            "{text}"
        );
        assert_eq!(r.count(Kind::InterfaceEqual), 2);
        assert!(r.failed());
    }

    #[test]
    fn a_chain_names_each_side_of_the_middle_block() {
        let r = reconcile_pair(Pair {
            orig_folder: "1".into(),
            new_folder: "1".into(),
            orig: vec![
                code(BlockType::Fc, 1, &[1, 1]),
                code(BlockType::Fc, 2, &[2, 2]),
            ],
            new: vec![
                code(BlockType::Fc, 2, &[1, 1]),
                code(BlockType::Fc, 3, &[2, 2]),
            ],
        });
        let entry = |name: &str| r.entries.iter().find(|e| e.name == name).unwrap();
        assert_eq!(entry("FC1").kind, Kind::OnlyOffline);
        assert_eq!(entry("FC2").kind, Kind::InterfaceEqual);
        assert_eq!(entry("FC3").kind, Kind::OnlyUpload);
        assert_eq!(entry("FC1").renumbered(), Some("FC2"));
        assert_eq!(entry("FC1").offline_now_at(), Some("FC2"));
        assert_eq!(entry("FC1").upload_was_at(), None);
        assert_eq!(
            entry("FC1").renumber_note().as_deref(),
            Some("FC2, same interface")
        );
        assert_eq!(entry("FC2").renumbered(), None);
        assert_eq!(entry("FC2").offline_now_at(), Some("FC3"));
        assert_eq!(entry("FC2").upload_was_at(), Some("FC1"));
        assert_eq!(
            entry("FC2").renumber_note().as_deref(),
            Some("offline now at FC3, same interface; upload was at FC1, same interface")
        );
        assert_eq!(entry("FC3").renumbered(), Some("FC2"));
        assert_eq!(entry("FC3").offline_now_at(), None);
        assert_eq!(entry("FC3").upload_was_at(), Some("FC2"));

        let j = r.json();
        let row = |name: &str| {
            j["blocks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["block"] == name)
                .unwrap()
        };
        assert_eq!(row("FC1")["possibly_renumbered"], "FC2");
        assert_eq!(row("FC1")["offline_now_at"], "FC2");
        assert_eq!(row("FC1")["upload_was_at"], serde_json::Value::Null);
        assert_eq!(row("FC2")["possibly_renumbered"], serde_json::Value::Null);
        assert_eq!(row("FC2")["offline_now_at"], "FC3");
        assert_eq!(row("FC2")["upload_was_at"], "FC1");
        assert_eq!(row("FC3")["possibly_renumbered"], "FC2");
        assert_eq!(row("FC3")["offline_now_at"], serde_json::Value::Null);
        assert_eq!(row("FC3")["upload_was_at"], "FC2");
        assert!(
            r.text().contains(
                "FC2\tinterface equal, code differs (possibly renumbered: \
                 offline now at FC3, same interface; upload was at FC1, same interface)\n"
            ),
            "{}",
            r.text()
        );
    }

    #[test]
    fn twins_on_either_side_block_a_renumber_hint() {
        let r = reconcile_pair(Pair {
            orig_folder: "1".into(),
            new_folder: "1".into(),
            orig: vec![
                code(BlockType::Fb, 1, &[1, 1]),
                code(BlockType::Fb, 34, &[1, 1]),
                code(BlockType::Fb, 207, &[1, 1]),
            ],
            new: vec![
                code(BlockType::Fb, 2, &[1, 1]),
                code(BlockType::Fb, 34, &[1, 1]),
                code(BlockType::Fb, 207, &[1, 1]),
            ],
        });
        assert!(r.entries.iter().all(|e| e.renumber_note().is_none()));
        assert_eq!(r.count(Kind::CodeEqual), 2);
        assert_eq!(r.count(Kind::OnlyOffline), 1);
        assert_eq!(r.count(Kind::OnlyUpload), 1);
    }

    #[test]
    fn a_hint_says_how_the_interfaces_compare() {
        let pair_with = |off_iface: &[u8], upl_iface: &[u8]| {
            reconcile_pair(Pair {
                orig_folder: "1".into(),
                new_folder: "1".into(),
                orig: vec![block(BlockType::Fc, 5, sub(&[1, 2], off_iface))],
                new: vec![block(BlockType::Fc, 15, sub(&[1, 2], upl_iface))],
            })
        };
        let status = |r: &Reconciled| {
            let entry = r.entries.iter().find(|e| e.name == "FC5").unwrap();
            (
                entry.offline_now_at_interface().map(str::to_owned),
                entry.renumber_note(),
            )
        };
        let r = pair_with(&IFACE, &IFACE);
        assert_eq!(
            status(&r),
            (
                Some("same interface".to_owned()),
                Some("FC15, same interface".to_owned())
            )
        );
        assert!(
            r.text()
                .contains("(possibly renumbered: FC15, same interface)")
        );

        let r = pair_with(&IFACE, &OTHER_IFACE);
        assert_eq!(
            status(&r),
            (
                Some("interface differs".to_owned()),
                Some("FC15, interface differs".to_owned())
            )
        );
        let j = r.json();
        let row = j["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["block"] == "FC5")
            .unwrap();
        assert_eq!(row["offline_now_at"], "FC15");
        assert_eq!(row["offline_now_at_interface"], "interface differs");
        assert_eq!(row["possibly_renumbered"], "FC15");

        let r = pair_with(&[], &[]);
        assert_eq!(
            status(&r),
            (
                Some("interface not read".to_owned()),
                Some("FC15, interface not read".to_owned())
            )
        );
        let r = pair_with(&[], &IFACE);
        assert_eq!(status(&r).0, Some("interface not read".to_owned()));

        // The block's own number bytes change with its number; the types
        // and layout are still the same interface.
        let numbered = |n: u16| {
            let mut bytes = IFACE.to_vec();
            bytes[1..3].copy_from_slice(&n.to_le_bytes());
            bytes
        };
        let r = pair_with(&numbered(5), &numbered(15));
        assert_eq!(status(&r).0, Some("same interface".to_owned()));
    }

    #[test]
    fn the_html_report_shows_the_renumber_hint_and_interface() {
        let r = reconcile_pair(Pair {
            orig_folder: "1".into(),
            new_folder: "1".into(),
            orig: vec![code(BlockType::Fc, 5, &[1, 2])],
            new: vec![code(BlockType::Fc, 15, &[1, 2])],
        });
        let html = crate::report::reconcile::render(&r, "off", "upl");
        assert!(html.contains("renumbered? FC15, same interface"), "{html}");
    }

    #[test]
    fn only_offline_and_udt_alone_do_not_fail() {
        let pair = Pair {
            orig_folder: "1".into(),
            new_folder: "1".into(),
            orig: vec![
                code(BlockType::Fc, 1, &[1, 2]),
                udt(3),
                code(BlockType::Fc, 2, &[5, 6]),
            ],
            new: vec![code(BlockType::Fc, 2, &[5, 6])],
        };
        let r = reconcile_pair(pair);
        assert!(!r.upload_empty());
        assert!(!r.failed());
        assert_eq!(r.count(Kind::OnlyOffline), 1);
        assert_eq!(r.count(Kind::UdtOffline), 1);
    }

    /// An upload folder with no blocks makes the command fail even when every row is
    /// only-offline (or a UDT only offline): the comparison has nothing to stand on.
    #[test]
    fn an_empty_upload_fails_and_says_so() {
        let pair = Pair {
            orig_folder: "1".into(),
            new_folder: "2".into(),
            orig: vec![code(BlockType::Fc, 1, &[1, 2]), udt(3)],
            new: vec![],
        };
        let r = reconcile_pair(pair);
        assert!(r.upload_empty());
        assert!(r.failed());
        let text = r.text();
        assert!(text.starts_with("error: "), "{text}");
        assert!(text.contains("upload folder 2 has no blocks"), "{text}");
        let j = r.json();
        assert_eq!(j["ok"], false);
        assert_eq!(j["upload_empty"], true);
        assert!(
            j["error"]
                .as_str()
                .is_some_and(|e| e.contains("upload folder 2 has no blocks")),
            "{j}"
        );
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
        assert_eq!(j["blocks"][0]["offline_size"], 38);
        assert_eq!(j["blocks"][0]["upload_size"], 38);
        assert_eq!(j["blocks"][1]["offline_size"], 38);
        assert_eq!(j["blocks"][1]["upload_size"], 38);
    }

    #[test]
    fn sizes_are_the_listing_size_and_udts_hold_none() {
        let pair = Pair {
            orig_folder: "1".into(),
            new_folder: "1".into(),
            orig: vec![
                code(BlockType::Fc, 1, &[1, 2, 3, 4]),
                db(2, &[], &[0, 0]),
                udt(3),
            ],
            new: vec![
                code(BlockType::Fc, 1, &[1, 2, 3, 4]),
                db(2, &[], &[0, 1]),
                udt(3),
            ],
        };
        let j = reconcile_pair(pair).json();
        assert_eq!(j["blocks"][0]["offline_size"], 40);
        assert_eq!(j["blocks"][1]["offline_size"], 38);
        assert_eq!(j["blocks"][1]["upload_size"], 38);
        assert!(j["blocks"][2]["offline_size"].is_null());
        assert!(j["blocks"][2]["upload_size"].is_null());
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
            "id=\"interface_equal\"",
            "interface equal, code differs",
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
