//! `sclbench verify ORIG NEW`: what a rebuilt project sends to the PLC against the
//! project it was built from. Code blocks (OB, FC, FB) must keep their MC7
//! code, interface and local data length, DBs their layout and stored
//! values, UDTs their layout; names, comments and the debug info of SCL
//! (`ADDINFO`) may differ and are reported apart. (`project verify`, another
//! command, checks the decoder against STEP 7's own sources.)

use super::{open_project, program_id, subblocks::code_subblock};
use crate::exit::Failure;
use sclbench_awl::{Decl, UnitKind, parse_declarations, split_source};
use sclbench_db::{RunItem, RunKind, Verdict};
use sclbench_mc7::DbOrigin;
use sclbench_s7p::{Block, BlockType, Folder, Language, Project, Subblock};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub struct Options {
    pub folder: Option<String>,
    pub new_folder: Option<String>,
    pub json: bool,
    /// The store to record the run in.
    pub record: Option<std::path::PathBuf>,
    /// The blocks a maintenance changed on purpose (`FB5`, `DB3`): the run
    /// passes when exactly these differ.
    pub expect_changed: Vec<String>,
}

/// The blocks a maintenance changed on purpose, against what the comparison
/// found: after an edit the rebuilt project differs from the one before in
/// exactly the edited blocks, which is the proof the edit changed what it
/// meant to and nothing else.
#[derive(Debug, Default, PartialEq, Eq)]
struct Expectation {
    expected: BTreeSet<String>,
    /// Blocks that differ (or are missing or extra) and were not expected to.
    unexpected: Vec<String>,
    /// Expected blocks that are equal on both sides.
    unchanged: Vec<String>,
    /// Expected blocks in neither project.
    absent: Vec<String>,
}

impl Expectation {
    fn of(rows: &[Row], expected: BTreeSet<String>) -> Self {
        let unexpected = (rows.iter())
            .filter(|r| !r.is_equal() && !expected.contains(&r.name))
            .map(|r| r.name.clone())
            .collect();
        let unchanged = (rows.iter())
            .filter(|r| r.is_equal() && expected.contains(&r.name))
            .map(|r| r.name.clone())
            .collect();
        let absent = (expected.iter())
            .filter(|name| !rows.iter().any(|r| &r.name == *name))
            .cloned()
            .collect();
        Self {
            expected,
            unexpected,
            unchanged,
            absent,
        }
    }

    /// Exactly the expected blocks differ; with none expected, none does.
    fn holds(&self) -> bool {
        self.unexpected.is_empty() && self.unchanged.is_empty() && self.absent.is_empty()
    }

    /// What a row's line says after its verdict.
    fn mark(&self, row: &Row) -> &'static str {
        match (self.expected.contains(&row.name), row.is_equal()) {
            (false, _) => "",
            (true, false) => ", as expected",
            (true, true) => ", expected to change",
        }
    }

    /// `; expected changed K/N, unexpected U`, or nothing with none expected.
    fn line(&self) -> String {
        match self.expected.is_empty() {
            true => String::new(),
            false => format!(
                "; expected changed {}/{}, unexpected {}",
                self.expected.len() - self.unchanged.len() - self.absent.len(),
                self.expected.len(),
                self.unexpected.len()
            ),
        }
    }
}

/// `--expect-changed`'s names as the rows spell them (`fb 5` is `FB5`); a
/// name that is no block type and number is refused.
pub fn expected_blocks(names: &[String]) -> Result<BTreeSet<String>, Failure> {
    let mut out = BTreeSet::new();
    for raw in names {
        let name: String = raw
            .split_whitespace()
            .collect::<String>()
            .to_ascii_uppercase();
        let digits = name.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        let kind = &name[..name.len() - digits.len()];
        let known = ["OB", "FC", "FB", "DB", "UDT"].contains(&kind);
        if !known || digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
            return Err(Failure::input(format!(
                "--expect-changed: {raw} is no OB, FC, FB, DB or UDT with its number"
            )));
        }
        let number: u32 = digits
            .parse()
            .map_err(|_| Failure::input(format!("--expect-changed: {raw}: number too large")))?;
        out.insert(format!("{kind}{number}"));
    }
    Ok(out)
}

/// What a block's verdict counts towards.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Class {
    Code,
    Data,
}

impl Class {
    fn of(kind: BlockType) -> Option<Self> {
        match kind {
            BlockType::Ob | BlockType::Fc | BlockType::Fb => Some(Self::Code),
            BlockType::Db | BlockType::Udt => Some(Self::Data),
            // SFC/SFB are the CPU's own; a VAT never goes to the PLC.
            _ => None,
        }
    }

    /// The order the rows print in: a block type's place in [`BlockType`]
    /// (`Ob` before `Fc` before `Fb` before `Db` before `Udt`).
    fn rank(kind: BlockType) -> u8 {
        match kind {
            BlockType::Ob => 0,
            BlockType::Fc => 1,
            BlockType::Fb => 2,
            BlockType::Db => 3,
            _ => 4,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    /// Equal in everything that runs; the notes are differences that do not
    /// change the behaviour.
    Equal {
        notes: Vec<String>,
    },
    Differs {
        fields: Vec<&'static str>,
        notes: Vec<String>,
    },
    Missing,
    Extra,
}

pub(super) struct Row {
    pub key: Key,
    pub name: String,
    pub class: Class,
    pub outcome: Outcome,
}

impl Row {
    fn verdict(&self) -> String {
        match &self.outcome {
            Outcome::Equal { notes } if notes.is_empty() => "equal".into(),
            Outcome::Equal { notes } => format!("equal ({})", notes.join(", ")),
            Outcome::Differs { fields, .. } => format!("differs {}", fields.join(",")),
            Outcome::Missing => "missing".into(),
            Outcome::Extra => "extra".into(),
        }
    }

    fn is_equal(&self) -> bool {
        matches!(self.outcome, Outcome::Equal { .. })
    }

    /// The row as a ledger item, the note the first difference.
    fn item(&self) -> RunItem {
        let (outcome, note) = match &self.outcome {
            Outcome::Equal { notes } => ("equal", notes.join(", ")),
            Outcome::Differs { fields, notes } => (
                "differs",
                [fields.join(","), notes.join(", ")]
                    .join(" ")
                    .trim()
                    .to_owned(),
            ),
            Outcome::Missing => ("missing", String::new()),
            Outcome::Extra => ("extra", String::new()),
        };
        RunItem {
            item: self.name.clone(),
            outcome: outcome.to_owned(),
            note,
        }
    }
}

#[derive(Default, Debug, PartialEq, Eq)]
struct Summary {
    code_equal: usize,
    code_total: usize,
    data_equal: usize,
    data_total: usize,
    missing: usize,
    extra: usize,
}

impl Summary {
    fn of(rows: &[Row]) -> Self {
        let mut s = Self::default();
        for row in rows {
            match (&row.outcome, row.class) {
                (Outcome::Extra, _) => s.extra += 1,
                (outcome, class) => {
                    let (equal, total) = match class {
                        Class::Code => (&mut s.code_equal, &mut s.code_total),
                        Class::Data => (&mut s.data_equal, &mut s.data_total),
                    };
                    *total += 1;
                    *equal += usize::from(row.is_equal());
                    s.missing += usize::from(*outcome == Outcome::Missing);
                }
            }
        }
        s
    }

    fn line(&self) -> String {
        format!(
            "code equal {}/{}, data equal {}/{}, missing {}, extra {}",
            self.code_equal,
            self.code_total,
            self.data_equal,
            self.data_total,
            self.missing,
            self.extra
        )
    }
}

/// Two projects compared: what `run` prints and records, and what `chain` takes on.
pub struct Compared {
    /// The original's block folder: the program the run's badges go on.
    pub orig_folder: String,
    new_folder: String,
    rows: Vec<Row>,
    summary: Summary,
    expectation: Expectation,
}

impl Compared {
    /// The comparison against the blocks a maintenance changed on purpose.
    pub fn expecting(mut self, expected: BTreeSet<String>) -> Self {
        self.expectation = Expectation::of(&self.rows, expected);
        self
    }

    /// Whether the run passes: everything that runs is equal, but for
    /// exactly the blocks expected to change.
    fn passes(&self) -> bool {
        self.expectation.holds()
    }

    /// `ok` when the run passes, else `differs`.
    pub fn verdict(&self) -> Verdict {
        match self.passes() {
            true => Verdict::Ok,
            false => Verdict::Differs,
        }
    }

    /// `code equal N/M, data equal K/L, missing X, extra Y`, and with blocks
    /// expected to change `; expected changed K/N, unexpected U`.
    pub fn summary(&self) -> String {
        self.summary.line() + &self.expectation.line()
    }

    /// The text `run` prints: a line per block, then the summary.
    pub fn text(&self) -> String {
        let mut text = String::new();
        for row in &self.rows {
            let mark = self.expectation.mark(row);
            text += &format!("{}\t{}{mark}\n", row.name, row.verdict());
        }
        for name in &self.expectation.absent {
            text += &format!("{name}\tin neither project, expected to change\n");
        }
        text + &self.summary() + "\n"
    }

    /// The ledger's items: one per block, the note the first difference.
    pub fn items(&self) -> Vec<RunItem> {
        let mut items: Vec<RunItem> = (self.rows.iter())
            .map(|row| {
                let mut item = row.item();
                if self.expectation.expected.contains(&row.name) {
                    item.note = format!("{} expected to change", item.note)
                        .trim()
                        .to_owned();
                }
                item
            })
            .collect();
        items.extend(self.expectation.absent.iter().map(|name| RunItem {
            item: name.clone(),
            outcome: "missing".to_owned(),
            note: "in neither project, expected to change".to_owned(),
        }));
        items
    }
}

/// Compares the block folder of `orig` with the rebuilt one of `new`; a
/// project or folder that cannot be read is a diagnostics failure (exit 2).
pub fn compare(
    orig: &Path,
    new: &Path,
    folder: Option<&str>,
    new_folder: Option<&str>,
) -> Result<Compared, Failure> {
    let pair = load_pair(orig, new, folder, new_folder)?;
    let rows = compare_blocks(&pair.orig, &pair.new);
    Ok(Compared {
        summary: Summary::of(&rows),
        expectation: Expectation::of(&rows, BTreeSet::new()),
        orig_folder: pair.orig_folder,
        new_folder: pair.new_folder,
        rows,
    })
}

/// The blocks of the two block folders to compare.
pub(super) struct Pair {
    pub orig_folder: String,
    pub new_folder: String,
    pub orig: Vec<Block>,
    pub new: Vec<Block>,
}

/// Opens both projects and picks the folders; a project or folder that
/// cannot be read is a diagnostics failure (exit 2).
pub(super) fn load_pair(
    orig: &Path,
    new: &Path,
    folder: Option<&str>,
    new_folder: Option<&str>,
) -> Result<Pair, Failure> {
    let load = || -> Result<_, Failure> {
        let (o, n) = (open_project(orig), open_project(new));
        let (o, n) = (
            o.map_err(Failure::diagnostics)?,
            n.map_err(Failure::diagnostics)?,
        );
        let orig_folder = program_id(&o, folder)?;
        let new_folder = new_program(&n, &o, &orig_folder, new_folder)?;
        let blocks = |p: &Project, f: &str| {
            p.blocks(Some(f))
                .map_err(|e| Failure::diagnostics(e.to_string()))
        };
        Ok(Pair {
            orig: blocks(&o, &orig_folder)?,
            new: blocks(&n, &new_folder)?,
            orig_folder,
            new_folder,
        })
    };
    // 1 is for a difference: a project that cannot be read ends with 2.
    load().map_err(|failure| Failure::diagnostics(failure.message()))
}

pub fn run(orig: &Path, new: &Path, options: &Options) -> Result<(), Failure> {
    let expected = expected_blocks(&options.expect_changed)?;
    let compared = compare(
        orig,
        new,
        options.folder.as_deref(),
        options.new_folder.as_deref(),
    )?
    .expecting(expected);
    // a project that could not be read never gets here: that is a failure
    // the command reports, and records nothing
    if let Some(store) = &options.record {
        // `folder=` is the original's block folder: the report puts the badges on that program
        let mut args = format!(
            "orig={} new={} folder={}",
            orig.display(),
            new.display(),
            compared.orig_folder
        );
        let expected = &compared.expectation.expected;
        if !expected.is_empty() {
            args += &format!(
                " expect-changed={}",
                expected.iter().cloned().collect::<Vec<_>>().join(",")
            );
        }
        crate::project::runs::record(
            store,
            RunKind::Verify,
            &args,
            compared.verdict(),
            &compared.summary(),
            compared.items(),
        )?;
    }
    match options.json {
        true => outln!("{}", json(&compared))?,
        false => out!("{}", compared.text())?,
    }
    match compared.passes() {
        true => Ok(()),
        false => Err(Failure::input_reported()),
    }
}

/// The block folder of `new` to compare: the one asked for, the only live
/// one, or the one named like the original's.
pub(super) fn new_program(
    new: &Project,
    orig: &Project,
    orig_folder: &str,
    asked: Option<&str>,
) -> Result<String, Failure> {
    if asked.is_some() || new.folders.iter().filter(|f| !f.deleted).count() == 1 {
        return program_id(new, asked);
    }
    let name = orig
        .folders
        .iter()
        .find(|f| f.id == orig_folder)
        .map(|f| f.name.as_slice());
    named_like(&new.folders, name, orig_folder).ok_or_else(|| {
        Failure::input(
            "the new project has several block folders and none is the original's by name: give --new-folder",
        )
    })
}

/// The live folder named like the original's; of several so named, the one
/// with the original's id: an import goes into a copy of the original
/// project, which keeps the folder ids, and STEP 7 names every program's
/// folder "Blocks" (a real project: three live "Blocks").
fn named_like(folders: &[Folder], name: Option<&[u8]>, orig_folder: &str) -> Option<String> {
    let same = folders
        .iter()
        .filter(|f| !f.deleted && Some(f.name.as_slice()) == name)
        .collect::<Vec<_>>();
    match same.as_slice() {
        [only] => Some(only.id.clone()),
        _ => same
            .iter()
            .find(|f| f.id == orig_folder)
            .map(|f| f.id.clone()),
    }
}

fn json(compared: &Compared) -> serde_json::Value {
    let (orig_folder, new_folder, s) = (
        &compared.orig_folder,
        &compared.new_folder,
        &compared.summary,
    );
    let blocks = compared.rows.iter().map(|row| {
        let (differs, notes) = match &row.outcome {
            Outcome::Equal { notes } => (Vec::new(), notes.clone()),
            Outcome::Differs { fields, notes } => (
                fields.iter().map(|f| f.to_string()).collect(),
                notes.clone(),
            ),
            Outcome::Missing | Outcome::Extra => (Vec::new(), Vec::new()),
        };
        let status = match &row.outcome {
            Outcome::Equal { .. } => "equal",
            Outcome::Differs { .. } => "differs",
            Outcome::Missing => "missing",
            Outcome::Extra => "extra",
        };
        let expected = compared.expectation.expected.contains(&row.name);
        serde_json::json!({
            "block": row.name,
            "class": if row.class == Class::Code { "code" } else { "data" },
            "status": status, "differs": differs, "notes": notes,
            "expected_change": expected,
        })
    });
    let e = &compared.expectation;
    serde_json::json!({
        "orig_folder": orig_folder, "new_folder": new_folder,
        "blocks": blocks.collect::<Vec<_>>(),
        "summary": {
            "code_equal": s.code_equal, "code_total": s.code_total,
            "data_equal": s.data_equal, "data_total": s.data_total,
            "missing": s.missing, "extra": s.extra,
        },
        "expected_changed": {
            "expected": e.expected, "unexpected": e.unexpected,
            "unchanged": e.unchanged, "absent": e.absent,
        },
        "passes": compared.passes(),
    })
}

/// A block as both sides key it: its type and number, which no side spells
/// otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Key {
    pub kind: BlockType,
    pub number: u32,
}

fn keyed(blocks: &[Block]) -> BTreeMap<Key, &Block> {
    blocks
        .iter()
        .filter(|b| Class::of(b.kind).is_some())
        .map(|b| {
            (
                Key {
                    kind: b.kind,
                    number: b.number,
                },
                b,
            )
        })
        .collect()
}

pub(super) fn compare_blocks(orig: &[Block], new: &[Block]) -> Vec<Row> {
    let (o, n) = (keyed(orig), keyed(new));
    let mut rows = Vec::new();
    for (key, b) in &o {
        let class = Class::of(b.kind).unwrap_or(Class::Data);
        let outcome = match n.get(key) {
            None => Outcome::Missing,
            Some(other) => compare_block(b, other),
        };
        rows.push(Row {
            key: *key,
            name: name(b),
            class,
            outcome,
        });
    }
    for (key, b) in &n {
        if !o.contains_key(key) {
            let class = Class::of(b.kind).unwrap_or(Class::Data);
            rows.push(Row {
                key: *key,
                name: name(b),
                class,
                outcome: Outcome::Extra,
            });
        }
    }
    rows.sort_by_key(|row| (Class::rank(row.key.kind), row.key.number));
    rows
}

fn name(b: &Block) -> String {
    format!("{}{}", b.kind, b.number)
}

fn compare_block(o: &Block, n: &Block) -> Outcome {
    let (Some(so), Some(sn)) = (code_subblock(o), code_subblock(n)) else {
        return Outcome::Differs {
            fields: vec!["SUBBLOCK"],
            notes: Vec::new(),
        };
    };
    let mut fields = Vec::new();
    let mut notes = Vec::new();
    match o.kind {
        BlockType::Udt => {
            if !udt_layouts_equal(o, n) {
                fields.push("LAYOUT");
            }
        }
        BlockType::Db => {
            match instance_change(so, sn) {
                Some(note) => {
                    fields.push("LAYOUT");
                    notes.push(note);
                }
                None => match db_layout_note(so, sn) {
                    InterfaceDiff::None => {}
                    InterfaceDiff::Excused(note) => notes.push(note.into()),
                    InterfaceDiff::Differs => fields.push("LAYOUT"),
                },
            }
            match db_values_note(so, sn) {
                InterfaceDiff::None => {}
                InterfaceDiff::Excused(note) => notes.push(note.into()),
                InterfaceDiff::Differs => fields.push("VALUES"),
            }
        }
        _ => compare_code(o.number, so, sn, &mut fields, &mut notes),
    }
    if o.kind != BlockType::Udt && so.language != sn.language {
        notes.push(format!(
            "language {}->{}",
            language(so.language),
            language(sn.language)
        ));
    }
    notes.extend(attribute_notes(so, sn));
    match fields.is_empty() {
        true => Outcome::Equal { notes },
        false => Outcome::Differs { fields, notes },
    }
}

/// The record's attributes as STEP 7 shows them, a note each that differs:
/// they do not run, but a rebuild that loses them is not the project (an
/// upload rebuilt from lifted SCL without them: 33 blocks).
fn attribute_notes(o: &Subblock, n: &Subblock) -> Vec<String> {
    use super::blocks::{display_version, field};
    [
        ("NAME", field(&o.name), field(&n.name)),
        ("FAMILY", field(&o.family), field(&n.family)),
        ("AUTHOR", field(&o.author), field(&n.author)),
        (
            "VERSION",
            display_version(&o.version),
            display_version(&n.version),
        ),
    ]
    .into_iter()
    .filter(|(_, o, n)| o != n)
    .map(|(label, o, n)| format!("{label} '{o}'->'{n}'"))
    .collect()
}

/// The three parts of a code block that run. `ADDINFO` (the names and debug
/// info an SCL compile keeps) only gets a note.
fn compare_code(
    number: u32,
    o: &Subblock,
    n: &Subblock,
    fields: &mut Vec<&'static str>,
    notes: &mut Vec<String>,
) {
    if o.code != n.code {
        fields.push("MC5CODE");
    }
    match interface_note(number, &o.interface, &n.interface) {
        InterfaceDiff::None => {}
        InterfaceDiff::Excused(note) => notes.push(note.into()),
        InterfaceDiff::Differs => fields.push("SSBPART"),
    }
    if o.local_data_length != n.local_data_length {
        fields.push("LOCDATALEN");
    }
    if o.extra != n.extra {
        notes.push("info differs".into());
    }
}

/// The block an instance DB is of, when the two DBs name different ones:
/// the decoded members do not say it (the record's header does), and the
/// CPU runs that FB or SFB with the DB. A global DB declared from a UDT and
/// one declared as a STRUCT are both no instance: the layout decides.
fn instance_change(o: &Subblock, n: &Subblock) -> Option<String> {
    let of = |s: &Subblock| match sclbench_mc7::db_origin(&s.interface) {
        Some(DbOrigin::Fb(fb)) => Some(format!("FB{fb}")),
        Some(DbOrigin::Sfb(sfb)) => Some(format!("SFB{sfb}")),
        Some(DbOrigin::Global | DbOrigin::Udt(_)) | None => None,
    };
    let (from, to) = (of(o), of(n));
    let shown = |b: Option<String>| b.unwrap_or_else(|| "none".to_owned());
    (from != to).then(|| format!("instance of {}->{}", shown(from), shown(to)))
}

/// A DB's layout: its members as the interface record decodes them (the
/// positional paths, offsets, sizes and types; the names are the source's
/// and go unread). An upload and a source compile can store the same
/// layout in records of different length, so equal members with unequal
/// bytes is a note; a record neither side decodes is compared as bytes.
fn db_layout_note(o: &Subblock, n: &Subblock) -> InterfaceDiff {
    if o.interface == n.interface {
        return InterfaceDiff::None;
    }
    let (om, nm) = (
        sclbench_mc7::db_contents(&o.interface, &o.code).members,
        sclbench_mc7::db_contents(&n.interface, &n.code).members,
    );
    match om.is_empty() && nm.is_empty() {
        false if om == nm => InterfaceDiff::Excused("SSBPART-encoding"),
        _ => InterfaceDiff::Differs,
    }
}

/// The stored values of a DB and its rebuilt copy. An instance DB keeps for
/// each IN_OUT STRUCT, ARRAY, STRING or DATE_AND_TIME a 6-byte pointer to
/// the actual parameter, which the CPU writes at every call: an upload holds
/// the last one, a DB source has no way to give it (STEP 7's generated
/// source leaves it out) and a rebuilt DB has zeros there (import of a
/// rebuilt upload, an FB with an IN_OUT STRUCT of its multi-instance).
fn db_values_note(o: &Subblock, n: &Subblock) -> InterfaceDiff {
    if o.code == n.code {
        return InterfaceDiff::None;
    }
    if o.code.len() != n.code.len() {
        return InterfaceDiff::Differs;
    }
    let contents = sclbench_mc7::db_contents(&o.interface, &o.code);
    let in_slot =
        |at: usize| (contents.pointers.iter()).any(|s| (s.byte..s.byte + 6).contains(&at));
    let mut kinds = BTreeSet::new();
    for (at, (a, b)) in o.code.iter().zip(&n.code).enumerate() {
        if a == b || in_slot(at) {
            continue;
        }
        // the bits of the byte no literal shows: the differing ones must be among them
        let here: Vec<_> = (contents.unshown.iter())
            .filter(|u| u.bytes.contains(&at) && (a ^ b) & u.mask != 0)
            .collect();
        if (a ^ b) & !here.iter().fold(0, |mask, u| mask | u.mask) != 0 {
            return InterfaceDiff::Differs;
        }
        kinds.extend(here.iter().map(|u| u.kind));
    }
    match kinds.is_empty() {
        true => InterfaceDiff::Excused("in-out pointers"),
        false => InterfaceDiff::Excused(unshown_note(&kinds)),
    }
}

/// The note for bytes no source can give: what they are.
fn unshown_note(kinds: &BTreeSet<sclbench_mc7::UnshownKind>) -> &'static str {
    use sclbench_mc7::UnshownKind::{Padding, StringTail, Weekday};
    let has = |kind| kinds.contains(&kind);
    match (has(StringTail), has(Weekday), has(Padding)) {
        (true, false, false) => "STRING tails",
        (false, true, false) => "DT weekday",
        (false, false, true) => "padding bits",
        (true, true, false) => "STRING tails, DT weekday",
        (true, false, true) => "STRING tails, padding bits",
        (false, true, true) => "DT weekday, padding bits",
        _ => "STRING tails, DT weekday, padding bits",
    }
}

/// Whether two code subblocks of one block number carry the same interface
/// by the rules verify uses (equal bytes, or only the excused `SSBPART`
/// number and pad differences); for a DB, whether its members decode alike.
pub(crate) fn same_interface(is_db: bool, number: u32, o: &Subblock, n: &Subblock) -> bool {
    let diff = match is_db {
        true => db_layout_note(o, n),
        false => interface_note(number, &o.interface, &n.interface),
    };
    diff != InterfaceDiff::Differs
}

#[derive(Debug, PartialEq, Eq)]
enum InterfaceDiff {
    None,
    /// A difference no source can give.
    Excused(&'static str),
    Differs,
}

/// How the interface records (SSBPART) of two code blocks differ.
/// Two differences carry no runtime meaning:
/// - `SSBPART-pad`: when the 7-byte header's `7 + list_len + val_len` is odd,
///   STEP 7 appends 1 uninitialized alignment byte (`len == end + 1`); either
///   side may hold any filler byte.
/// - `SSBPART-number`: bytes 1-2 hold the block's own number (LE) on one side
///   and `00 00` on the other.
fn interface_note(number: u32, o: &[u8], n: &[u8]) -> InterfaceDiff {
    if o == n {
        return InterfaceDiff::None;
    }
    if o.len() != n.len() || o.len() < 7 || o[0] != n[0] || !matches!(o[0], 1 | 5) {
        return InterfaceDiff::Differs;
    }
    let end = |b: &[u8]| {
        7usize
            + usize::from(u16::from_le_bytes([b[3], b[4]]))
            + usize::from(u16::from_le_bytes([b[5], b[6]]))
    };
    let (end_o, end_n) = (end(o), end(n));
    if end_o != end_n || end_o > o.len() {
        return InterfaceDiff::Differs;
    }
    let own = u16::try_from(number).map(u16::to_le_bytes).ok();
    let number_diff = o[1..3] != n[1..3];
    if number_diff
        && !own.is_some_and(|own| {
            (o[1..3] == own && n[1..3] == [0, 0]) || (o[1..3] == [0, 0] && n[1..3] == own)
        })
    {
        return InterfaceDiff::Differs;
    }
    if o[3..end_o] != n[3..end_o] {
        return InterfaceDiff::Differs;
    }
    let pad_diff = o[end_o..] != n[end_o..];
    if pad_diff && !(end_o % 2 == 1 && o.len() == end_o + 1) {
        return InterfaceDiff::Differs;
    }
    match (number_diff, pad_diff) {
        (true, true) => InterfaceDiff::Excused("SSBPART-number, SSBPART-pad"),
        (true, false) => InterfaceDiff::Excused("SSBPART-number"),
        (false, true) => InterfaceDiff::Excused("SSBPART-pad"),
        (false, false) => InterfaceDiff::None,
    }
}

/// A block's editor as a difference note names it: the DB editor's 5 and
/// unknown codes as their number.
pub(crate) fn language(language: Language) -> String {
    match language {
        Language::Stl => "STL".into(),
        Language::Lad => "LAD".into(),
        Language::Fbd => "FBD".into(),
        Language::Scl => "SCL".into(),
        Language::Db | Language::Other(_) => language.code().to_string(),
    }
}

/// What a declaration contributes to a layout: its type and members, not
/// its name, comment or initial value.
#[derive(Debug, PartialEq, Eq)]
struct Shape {
    ty: String,
    members: Vec<Shape>,
}

fn shape(decl: &Decl) -> Shape {
    let ty = String::from_utf8_lossy(&decl.ty)
        .split_whitespace()
        .collect::<String>()
        .to_ascii_uppercase();
    Shape {
        ty,
        members: decl.children.iter().map(shape).collect(),
    }
}

/// The member shapes of a UDT's stored declaration text, or its text with
/// whitespace squeezed when it does not parse (then only an identical
/// text is equal). Diagnostics are not shown: the text is the project's,
/// not a source, and the fallback compares it whole, so a text read only
/// in part never makes two UDTs equal.
fn udt_shape(b: &Block) -> Result<Vec<Shape>, String> {
    let text = super::subblocks::declaration_text(b).unwrap_or_default();
    let source = format!("TYPE UDT {}\n{}\nEND_TYPE\n", b.number, text);
    let bytes = source.as_bytes();
    let split = split_source(bytes);
    let unit = split.units.iter().find(|u| u.kind == UnitKind::Type);
    let parsed = unit.map(|u| parse_declarations(u, bytes));
    match parsed {
        Some(p) if p.diagnostics.is_empty() => Ok(p
            .tree
            .sections
            .iter()
            .flat_map(|s| s.declarations.iter().map(shape))
            .collect()),
        _ => Err(text.split_whitespace().collect::<Vec<_>>().join(" ")),
    }
}

fn udt_layouts_equal(o: &Block, n: &Block) -> bool {
    udt_shape(o) == udt_shape(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_s7p::SubblockKind;

    fn sub(kind: u32, code: &[u8], interface: &[u8]) -> Subblock {
        Subblock {
            kind: SubblockKind::from_code(kind),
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

    fn block(kind: BlockType, number: u32, subblocks: Vec<Subblock>) -> Block {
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
            subblocks,
        }
    }

    const IFACE: [u8; 10] = [1, 0, 0, 2, 0, 0, 0, 2, 5, 9];

    fn fc(number: u32, change: impl Fn(&mut Subblock)) -> Block {
        let mut code = sub(12, &[1, 2, 3, 4], &IFACE);
        change(&mut code);
        block(BlockType::Fc, number, vec![code])
    }

    fn udt(text: &str) -> Block {
        block(BlockType::Udt, 1, vec![sub(1, text.as_bytes(), &[])])
    }

    fn folder(id: &str, name: &str, deleted: bool) -> Folder {
        Folder {
            problems: Vec::new(),
            id: id.to_string(),
            name: name.as_bytes().to_vec(),
            counts: BTreeMap::new(),
            deleted,
        }
    }

    #[test]
    fn new_folder_named_like_the_original() {
        let folders = [
            folder("0000000e", "Blocks", false),
            folder("0000000d", "Blocks", true),
            folder("00000015", "Blocks", false),
            folder("00000016", "Blocks", false),
            folder("00000013", "Bausteine", false),
        ];
        let cases: [(&[u8], &str, Option<&str>); 5] = [
            (b"Blocks", "00000015", Some("00000015")),
            (b"Blocks", "0000000d", None),
            (b"Blocks", "00000099", None),
            (b"Bausteine", "00000099", Some("00000013")),
            (b"Other", "00000015", None),
        ];
        for (name, orig, want) in cases {
            let got = named_like(&folders, Some(name), orig);
            assert_eq!(got.as_deref(), want, "{orig}");
        }
    }

    fn verdict(orig: Block, new: Block) -> String {
        let rows = compare_blocks(&[orig], &[new]);
        rows[0].verdict()
    }

    #[test]
    fn code_blocks_by_part() {
        type Change = Box<dyn Fn(&mut Subblock)>;
        let cases: [(&str, Change, &str); 12] = [
            ("same", Box::new(|_| {}), "equal"),
            ("code", Box::new(|s| s.code[3] = 5), "differs MC5CODE"),
            (
                "locdata",
                Box::new(|s| s.local_data_length = 12),
                "differs LOCDATALEN",
            ),
            (
                "interface",
                Box::new(|s| s.interface[7] = 0),
                "differs SSBPART",
            ),
            (
                "all three",
                Box::new(|s| {
                    s.code[0] = 9;
                    s.interface[3] = 0;
                    s.local_data_length = 0;
                }),
                "differs MC5CODE,SSBPART,LOCDATALEN",
            ),
            (
                "interface length",
                Box::new(|s| s.interface.push(0)),
                "differs SSBPART",
            ),
            (
                "info",
                Box::new(|s| s.extra = vec![1]),
                "equal (info differs)",
            ),
            (
                "language",
                Box::new(|s| s.language = Language::Stl),
                "equal (language SCL->STL)",
            ),
            (
                "author",
                Box::new(|s| s.author = b"Someone\0".to_vec()),
                "equal (AUTHOR ''->'Someone')",
            ),
            (
                "pad",
                Box::new(|s| s.interface[9] = 0),
                "equal (SSBPART-pad)",
            ),
            (
                "pad and code",
                Box::new(|s| {
                    s.interface[9] = 0;
                    s.code[0] = 0;
                }),
                "differs MC5CODE",
            ),
            (
                "payload byte",
                Box::new(|s| s.interface[8] = 3),
                "differs SSBPART",
            ),
        ];
        for (name, change, expected) in cases {
            // the original is the one whose pad byte is not 00
            let mut original = fc(7, |s| s.interface[9] = 9);
            let rebuilt = fc(7, |s| {
                s.interface[9] = 9;
                change(s)
            });
            if name.starts_with("pad") {
                original = fc(7, |_| {});
            }
            let got = verdict(original, rebuilt);
            assert_eq!(got, expected, "{name}");
        }
    }

    #[test]
    fn the_number_bytes_of_the_interface() {
        let mut stored = IFACE;
        stored[1..3].copy_from_slice(&7u16.to_le_bytes());
        let original = block(BlockType::Fc, 7, vec![sub(12, &[1], &stored)]);
        let fresh = block(BlockType::Fc, 7, vec![sub(12, &[1], &IFACE)]);
        assert_eq!(verdict(original, fresh), "equal (SSBPART-number)");
        // another number in those bytes is a difference
        let mut other = IFACE;
        other[1..3].copy_from_slice(&8u16.to_le_bytes());
        let original = block(BlockType::Fc, 7, vec![sub(12, &[1], &other)]);
        let fresh = block(BlockType::Fc, 7, vec![sub(12, &[1], &IFACE)]);
        assert_eq!(verdict(original, fresh), "differs SSBPART");
    }

    #[test]
    fn ssbpart_pad_and_number_rules() {
        let fb = |iface: &[u8]| block(BlockType::Fb, 7, vec![sub(14, &[1], iface)]);
        let cases: [(&str, Vec<u8>, Vec<u8>, &str); 9] = [
            (
                "pad both non-zero",
                vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x3b],
                vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x20],
                "equal (SSBPART-pad)",
            ),
            (
                "pad off 0 new non-zero",
                vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x00],
                vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x57],
                "equal (SSBPART-pad)",
            ),
            (
                "pad off non-zero new 0",
                vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x57],
                vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x00],
                "equal (SSBPART-pad)",
            ),
            (
                "even payload last byte differs",
                vec![1, 0, 0, 3, 0, 0, 0, 2, 5, 0x05],
                vec![1, 0, 0, 3, 0, 0, 0, 2, 5, 0x00],
                "differs SSBPART",
            ),
            (
                "len not end plus 1",
                vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x11, 0x22],
                vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x11, 0x33],
                "differs SSBPART",
            ),
            (
                "number own to 0 with pad",
                vec![1, 7, 0, 2, 0, 0, 0, 2, 5, 0x3b],
                vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x20],
                "equal (SSBPART-number, SSBPART-pad)",
            ),
            (
                "number 0 to own with pad",
                vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x3b],
                vec![1, 7, 0, 2, 0, 0, 0, 2, 5, 0x20],
                "equal (SSBPART-number, SSBPART-pad)",
            ),
            (
                "number 0 to own without pad",
                vec![1, 0, 0, 2, 0, 0, 0, 2, 5, 0x3b],
                vec![1, 7, 0, 2, 0, 0, 0, 2, 5, 0x3b],
                "equal (SSBPART-number)",
            ),
            (
                "multi-instance fb number changed",
                vec![
                    1, 0, 0, 6, 0, 0, 0, 0x15, 0x0a, 0x00, 0x11, 0x04, 0x00, 0x00,
                ],
                vec![
                    1, 0, 0, 6, 0, 0, 0, 0x15, 0x0b, 0x00, 0x11, 0x04, 0x00, 0x00,
                ],
                "differs SSBPART",
            ),
        ];
        for (name, o, n, expected) in cases {
            assert_eq!(verdict(fb(&o), fb(&n)), expected, "{name}");
        }
    }

    #[test]
    fn db_layout_and_values() {
        let db = |code: &[u8], iface: &[u8]| block(BlockType::Db, 3, vec![sub(10, code, iface)]);
        let cases = [
            ("same", db(&[1, 2], &[5, 5]), db(&[1, 2], &[5, 5]), "equal"),
            (
                "value",
                db(&[1, 2], &[5, 5]),
                db(&[1, 3], &[5, 5]),
                "differs VALUES",
            ),
            (
                "layout",
                db(&[1, 2], &[5, 5]),
                db(&[1, 2], &[5, 6]),
                "differs LAYOUT",
            ),
            (
                "both",
                db(&[1, 2], &[5, 5]),
                db(&[1, 9], &[5, 6]),
                "differs LAYOUT,VALUES",
            ),
        ];
        for (name, orig, new, expected) in cases {
            assert_eq!(verdict(orig, new), expected, "{name}");
        }
    }

    /// Synthetic instance DB of FB 1 (as in mc7's layout tests): an IN_OUT
    /// STRING[8], kept as a 6-byte pointer at byte 0, then a multi-instance
    /// of FB 7 (BOOL IN, INT static) and an INT static.
    #[test]
    fn an_in_out_pointer_the_cpu_wrote_is_a_note() {
        let list = [0x13, 3, 8, 0x15, 7, 0, 0x11, 4, 2, 1, 1, 5, 4, 5, 4];
        let mut iface = vec![0x0a, 1, 0, list.len() as u8, 0, 0, 0];
        iface.extend_from_slice(&list);
        let db = |code: [u8; 12]| block(BlockType::Db, 3, vec![sub(10, &code, &iface)]);
        let uploaded = [0, 0x0f, 0x84, 0, 0, 0x50, 1, 0, 0, 7, 0, 9];
        let mut rebuilt = uploaded;
        rebuilt[..6].fill(0);
        assert_eq!(
            verdict(db(uploaded), db(rebuilt)),
            "equal (in-out pointers)"
        );
        // a member's value is still a difference
        rebuilt[11] = 8;
        assert_eq!(verdict(db(uploaded), db(rebuilt)), "differs VALUES");
    }

    /// The block an instance DB is of is part of its layout: the same members
    /// for another FB (or an SFB, or as a global DB) are another DB, as the
    /// CPU runs that FB with it. Only the number differs, so the decoded
    /// members alone are equal.
    #[test]
    fn an_instance_db_of_another_block_differs_in_layout() {
        // the members of the DB above: an IN_OUT STRING[8], a multi-instance of FB 7, an INT
        let list = [0x13, 3, 8, 0x15, 7, 0, 0x11, 4, 2, 1, 1, 5, 4, 5, 4];
        let values = [0, 0, 0, 0, 0, 0, 1, 0, 0, 7, 0, 9];
        let db = |head: [u8; 3]| {
            let mut iface = head.to_vec();
            iface.extend_from_slice(&[list.len() as u8, 0, 0, 0]);
            iface.extend_from_slice(&list);
            block(BlockType::Db, 3, vec![sub(10, &values, &iface)])
        };
        // (header of the original, header of the new one, the note saying which)
        let cases = [
            ([0x0a, 5, 0], [0x0a, 5, 0], None),
            ([0x0a, 5, 0], [0x0a, 6, 0], Some("instance of FB5->FB6")),
            ([0x0a, 5, 0], [0x0b, 5, 0], Some("instance of FB5->SFB5")),
            ([0x0a, 5, 0], [0x05, 0, 0], Some("instance of FB5->none")),
        ];
        for (orig, new, note) in cases {
            let rows = compare_blocks(&[db(orig)], &[db(new)]);
            match (&rows[0].outcome, note) {
                (Outcome::Equal { notes }, None) => assert!(notes.is_empty(), "{notes:?}"),
                (Outcome::Differs { fields, notes }, Some(note)) => {
                    assert_eq!(fields, &["LAYOUT"], "{orig:?} {new:?}");
                    assert!(notes.iter().any(|n| n == note), "{notes:?}");
                }
                (outcome, _) => panic!("{orig:?} {new:?}: {outcome:?}"),
            }
        }
    }

    /// A rebuilt DB of texts: the bytes past each STRING's current length,
    /// the weekday of a DATE_AND_TIME and the bits no member holds are the compile's (a real upload
    /// rebuilt); the layout is cat_call_io2 DB1101's, m_str STRING[10] at
    /// 22, m_dt at 34.
    #[test]
    fn string_tails_a_weekday_and_padding_are_notes() {
        let mut iface = vec![
            0x05, 0x4d, 0x04, 0x25, 0, 0, 0, 0x11, 0x04, 0x07, 0x02, 0x04,
        ];
        iface.extend_from_slice(&[0x11, 0x04, 0x03, 0x01, 0x04, 0x05, 0x04, 0x08, 0x04, 0x11]);
        iface.extend_from_slice(&[0x04, 0x02, 0x01, 0x04, 0x04, 0x04, 0x10, 0x04, 0x01, 0x01]);
        iface.extend_from_slice(&[0, 0x04, 0, 0x05, 0x04, 0x13, 0x04, 0x0a, 0x0e, 0x04, 0x05]);
        iface.extend_from_slice(&[0x04, 0]);
        let db = |code: &[u8; 44]| block(BlockType::Db, 3, vec![sub(10, code, &iface)]);
        let mut uploaded = [0u8; 44];
        uploaded[22..30].copy_from_slice(&[10, 2, b'O', b'p', b' ', b'O', b'n', b'l']);
        uploaded[34..42].copy_from_slice(&[0x15, 0x04, 0x14, 0x10, 0x32, 0x07, 0x00, 0x02]);
        let mut rebuilt = uploaded;
        rebuilt[26..30].fill(0);
        assert_eq!(verdict(db(&uploaded), db(&rebuilt)), "equal (STRING tails)");
        rebuilt[41] = 0x03;
        let both = "equal (STRING tails, DT weekday)";
        assert_eq!(verdict(db(&uploaded), db(&rebuilt)), both);
        // bits 1-7 of the byte holding m_u.x belong to no member
        let mut padded = uploaded;
        padded[2] = 0x08;
        assert_eq!(verdict(db(&padded), db(&uploaded)), "equal (padding bits)");
        padded[2] = 0x09;
        assert_eq!(verdict(db(&padded), db(&uploaded)), "differs VALUES");
        // the text itself, or the milliseconds beside the weekday, still differ
        for (at, byte) in [(25, b'x'), (41, 0x12)] {
            let mut other = rebuilt;
            other[at] = byte;
            assert_eq!(verdict(db(&uploaded), db(&other)), "differs VALUES");
        }
    }

    #[test]
    fn udt_layout_ignores_names() {
        let text = |a: &str, b: &str| {
            format!("STRUCT\n {a} : INT;\n {b} : ARRAY [1..3] OF REAL;\nEND_STRUCT")
        };
        let cases = [
            ("renamed", text("a", "b"), text("x", "y"), "equal"),
            (
                "type",
                text("a", "b"),
                text("a", "b").replace("INT", "DINT"),
                "differs LAYOUT",
            ),
            (
                "array",
                text("a", "b"),
                text("a", "b").replace("1..3", "1..4"),
                "differs LAYOUT",
            ),
            (
                "member lost",
                text("a", "b"),
                "STRUCT\n a : INT;\nEND_STRUCT".into(),
                "differs LAYOUT",
            ),
        ];
        for (name, o, n, expected) in cases {
            assert_eq!(verdict(udt(&o), udt(&n)), expected, "{name}");
        }
    }

    #[test]
    fn missing_extra_and_skipped_blocks() {
        let sfc = block(BlockType::Sfc, 1, vec![sub(13, &[1], &[])]);
        let orig = vec![fc(1, |_| {}), fc(2, |_| {}), sfc];
        let new = vec![fc(1, |_| {}), fc(3, |_| {})];
        let rows = compare_blocks(&orig, &new);
        let got = rows
            .iter()
            .map(|r| format!("{} {}", r.name, r.verdict()))
            .collect::<Vec<_>>();
        assert_eq!(got, ["FC1 equal", "FC2 missing", "FC3 extra"]);
        let summary = Summary::of(&rows);
        assert_eq!(
            summary.line(),
            "code equal 1/2, data equal 0/0, missing 1, extra 1"
        );
        assert!(!Expectation::of(&rows, BTreeSet::new()).holds());
    }

    /// A maintenance run passes on exactly the blocks it changed: one
    /// difference more, one expected block equal or named in neither
    /// project fails it.
    #[test]
    fn expected_changes_pass_only_when_exact() {
        let orig = vec![fc(1, |_| {}), fc(2, |_| {}), fc(3, |_| {})];
        let changed = |s: &mut Subblock| s.code = vec![0x70, 0x0b];
        let new = vec![fc(1, |_| {}), fc(2, changed), fc(3, changed)];
        let compared = |expected: &[&str]| {
            let rows = compare_blocks(&orig, &new);
            let names: Vec<String> = expected.iter().map(|s| s.to_string()).collect();
            Compared {
                orig_folder: "00000001".into(),
                new_folder: "00000001".into(),
                summary: Summary::of(&rows),
                expectation: Expectation::default(),
                rows,
            }
            .expecting(expected_blocks(&names).ok().expect("names"))
        };
        // expected, passes, the summary's tail
        let cases: &[(&[&str], bool, &str)] = &[
            (
                &["FC2", "fc 3"],
                true,
                "; expected changed 2/2, unexpected 0",
            ),
            (&["FC2"], false, "; expected changed 1/1, unexpected 1"),
            (
                &["FC1", "FC2", "FC3"],
                false,
                "; expected changed 2/3, unexpected 0",
            ),
            (
                &["FC2", "FC3", "FB9"],
                false,
                "; expected changed 2/3, unexpected 0",
            ),
            (&[], false, ""),
        ];
        for &(expected, passes, tail) in cases {
            let c = compared(expected);
            assert_eq!(c.passes(), passes, "{expected:?}");
            assert_eq!(c.verdict() == Verdict::Ok, passes, "{expected:?}");
            assert!(
                c.summary().ends_with(&format!("extra 0{tail}")),
                "{}",
                c.summary()
            );
        }
        let text = compared(&["FC1", "FC2", "FB9"]).text();
        assert!(text.contains("FC1\tequal, expected to change\n"), "{text}");
        assert!(
            text.contains("FC2\tdiffers MC5CODE, as expected\n"),
            "{text}"
        );
        assert!(text.contains("FC3\tdiffers MC5CODE\n"), "{text}");
        assert!(
            text.contains("FB9\tin neither project, expected to change\n"),
            "{text}"
        );
        let items = compared(&["FB9"]).items();
        assert!(
            items
                .iter()
                .any(|i| i.item == "FB9" && i.outcome == "missing")
        );
    }

    #[test]
    fn expected_names_are_blocks() {
        let names =
            |v: &[&str]| expected_blocks(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(
            names(&["fb 05", "DB3", "udt1"])
                .ok()
                .expect("names")
                .into_iter()
                .collect::<Vec<_>>(),
            ["DB3", "FB5", "UDT1"]
        );
        for bad in ["FB", "X5", "FB5a", "SFC1", ""] {
            assert!(names(&[bad]).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_all_equal_project_passes() {
        let rows = compare_blocks(&[fc(1, |_| {})], &[fc(1, |_| {})]);
        assert!(Expectation::of(&rows, BTreeSet::new()).holds());
    }
}
