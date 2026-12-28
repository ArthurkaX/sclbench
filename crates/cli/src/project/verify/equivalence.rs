//! `sclbench verify ORIG NEW`: what a rebuilt project sends to the PLC against the
//! project it was built from. Code blocks (OB, FC, FB) must keep their MC7
//! code, interface and local data length, DBs their layout and stored
//! values, UDTs their layout; names, comments and the debug info of SCL
//! (`ADDINFO`) may differ and are reported apart. (`project verify`, another
//! command, checks the decoder against STEP 7's own sources.)

use super::super::core::subblocks::{code_subblock, network_table};
use super::super::names::interface_diff::{db_layout_note, unshown_note};
use super::super::{open_project, program_id, stamps::Stamps};

use crate::exit::Failure;
use sclbench_awl::{Decl, UnitKind, parse_declarations, split_source};
use sclbench_db::{RunItem, RunKind, Verdict};
use sclbench_mc7::{DbOrigin, InterfaceDiff, interface_note};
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
    /// An import's `import.json`: the blocks whose source failed and which
    /// the import put back from the original. Without it the mark in the
    /// rebuilt project (or `import.json` there or beside it) is read.
    pub import_result: Option<std::path::PathBuf>,
    /// Treat the first project as a PLC upload: UDTs only in the rebuild are
    /// listed, not counted as extra.
    pub original_upload: bool,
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
            .filter(|r| !r.is_accepted() && !expected.contains(&r.name))
            .map(|r| r.name.clone())
            .collect();
        // a restored block is not equal and did not change either
        let unchanged = (rows.iter())
            .filter(|r| !r.is_differs() && expected.contains(&r.name))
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
        match (self.expected.contains(&row.name), row.is_differs()) {
            (false, _) => "",
            (true, true) => ", as expected",
            (true, false) => ", expected to change",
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
pub(in crate::project) enum Class {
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
pub(in crate::project) enum Outcome {
    /// Equal in everything that runs; the notes are differences that do not
    /// change the behaviour.
    Equal {
        notes: Vec<String>,
    },
    Differs {
        fields: Vec<&'static str>,
        notes: Vec<String>,
    },
    /// The source failed in the import and the original was put back: the
    /// bytes are equal, but the block was not built from a source.
    Restored {
        notes: Vec<String>,
    },
    /// The code is equal but for one or more unreachable `BE` (`65 00`)
    /// words after the last `BE`, strictly proven (see [`unreachable_be`]).
    /// It runs as the original and is reported and counted apart from both
    /// `equal` and `differs`; such a block is not sent back to copy.
    UnreachableBe {
        notes: Vec<String>,
    },
    Missing,
    Extra,
}

pub(in crate::project) struct Row {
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
            Outcome::Differs { fields, notes } if notes.is_empty() => {
                format!("differs {}", fields.join(","))
            }
            Outcome::Differs { fields, notes } => {
                format!("differs {} ({})", fields.join(","), notes.join(", "))
            }
            Outcome::Restored { .. } => "restored after a failed compile".into(),
            Outcome::UnreachableBe { notes } => {
                format!("unreachable BE at the end ({})", notes.join(", "))
            }
            Outcome::Missing => "missing".into(),
            Outcome::Extra => "extra".into(),
        }
    }

    fn is_equal(&self) -> bool {
        matches!(self.outcome, Outcome::Equal { .. })
    }

    /// Accepted as the original: equal, or equal but for unreachable trailing
    /// `BE` words (counted apart from equal and from differs).
    fn is_accepted(&self) -> bool {
        self.is_equal() || matches!(self.outcome, Outcome::UnreachableBe { .. })
    }

    /// Whether the block a rebuild sent differs from the original.
    fn is_differs(&self) -> bool {
        matches!(
            self.outcome,
            Outcome::Differs { .. } | Outcome::Missing | Outcome::Extra
        )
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
            Outcome::Restored { notes } => ("restored after a failed compile", notes.join(" ")),
            Outcome::UnreachableBe { notes } => ("unreachable BE", notes.join(", ")),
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
    /// Blocks put back from the original after their source failed.
    restored: usize,
    /// Code equal apart from unreachable trailing `BE` words.
    unreachable_be: usize,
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
                    s.restored += usize::from(matches!(outcome, Outcome::Restored { .. }));
                    s.unreachable_be +=
                        usize::from(matches!(outcome, Outcome::UnreachableBe { .. }));
                }
            }
        }
        s
    }

    fn line(&self) -> String {
        let restored = match self.restored {
            0 => String::new(),
            n => format!(", restored after a failed compile {n}"),
        };
        let unreachable = match self.unreachable_be {
            0 => String::new(),
            n => format!(", unreachable BE {n}"),
        };
        format!(
            "code equal {}/{}, data equal {}/{}, missing {}, extra {}{unreachable}{restored}",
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
    /// The time stamp conflicts of the rebuilt program: told, not judged.
    stamps: Stamps,
    /// UDTs only in the rebuild, in the original-upload mode; `None` in the
    /// ordinary comparison.
    rebuild_only_udts: Option<Vec<String>>,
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
    /// expected to change `; expected changed K/N, unexpected U`. In the
    /// original-upload mode it also says `, rebuild-only UDTs N`.
    pub fn summary(&self) -> String {
        let mut line = self.summary.line();
        if let Some(names) = &self.rebuild_only_udts {
            line += &format!(", rebuild-only UDTs {}", names.len());
        }
        line + &self.expectation.line()
    }

    /// The text `run` prints: a line per block, then the summary.
    pub fn text(&self) -> String {
        let mut text = String::new();
        for row in &self.rows {
            let mark = self.expectation.mark(row);
            text += &format!("{}\t{}{mark}\n", row.name, row.verdict());
        }
        for name in self.rebuild_only_udts.iter().flatten() {
            text += &format!("{name}  rebuild only (original upload)\n");
        }
        for name in &self.expectation.absent {
            text += &format!("{name}\tin neither project, expected to change\n");
        }
        text + &self.summary() + "\n" + &self.stamps_line() + "\n"
    }

    /// The rebuilt program's time stamp conflicts: `stamps of NEW: time stamp
    /// conflicts N ..., to open: FC10, OB1` (`project stamps` lists them).
    fn stamps_line(&self) -> String {
        let open = self.stamps.to_open();
        let mut line = format!("stamps of the rebuilt project: {}", self.stamps.summary());
        if !open.is_empty() {
            line += &format!("; to open: {}", open.join(", "));
        }
        line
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
        items.extend(self.rebuild_only_udts.iter().flatten().map(|name| RunItem {
            item: name.clone(),
            outcome: "rebuild_only_udt".to_owned(),
            note: "rebuild only (original upload)".to_owned(),
        }));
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
    compare_with(orig, new, folder, new_folder, None, false)
}

/// [`compare`], reading the import's failures from `import_result` when
/// given, else from the mark in `new` or `import.json` there or beside it.
fn compare_with(
    orig: &Path,
    new: &Path,
    folder: Option<&str>,
    new_folder: Option<&str>,
    import_result: Option<&Path>,
    original_upload: bool,
) -> Result<Compared, Failure> {
    let failed = import_failures(new, import_result)?;
    let pair = load_pair(orig, new, folder, new_folder)?;
    let mut rows = compare_blocks(&pair.orig, &pair.new);
    mark_restored(&mut rows, &failed);
    let rebuild_only_udts = if original_upload {
        if pair.orig.iter().any(|b| b.kind == BlockType::Udt) {
            return Err(Failure::input("--original-upload: original contains UDTs"));
        }
        if !pair.orig.iter().any(|b| Class::of(b.kind).is_some()) {
            return Err(Failure::input(
                "--original-upload: no comparable blocks in original",
            ));
        }
        let (kept, only) = separate_rebuild_only_udts(rows, &failed);
        rows = kept;
        Some(only)
    } else {
        None
    };
    Ok(Compared {
        stamps: Stamps::of(&pair.new),
        summary: Summary::of(&rows),
        expectation: Expectation::of(&rows, BTreeSet::new()),
        orig_folder: pair.orig_folder,
        new_folder: pair.new_folder,
        rows,
        rebuild_only_udts,
    })
}

/// The text of an import's `import.json`, from `explicit` or the mark/auto place.
fn import_summary(new: &Path, explicit: Option<&Path>) -> Result<Option<String>, Failure> {
    let path = match explicit {
        Some(path) => Some(path.to_path_buf()),
        None => auto_import_summary(new),
    };
    let Some(path) = path else {
        return Ok(None);
    };
    let bytes =
        std::fs::read(&path).map_err(|e| Failure::input(format!("{}: {e}", path.display())))?;
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

/// The blocks an import recorded as failed, with its note, by normalized
/// block name.
pub(in crate::project) fn import_failures(
    new: &Path,
    explicit: Option<&Path>,
) -> Result<BTreeMap<String, String>, Failure> {
    let Some(text) = import_summary(new, explicit)? else {
        return Ok(BTreeMap::new());
    };
    parse_failed(&text).map_err(Failure::input)
}

/// The blocks an import put back from an original, and whose put-back note
/// says the block differs from what the compiled source gave.
pub(in crate::project) fn import_put_backs(
    new: &Path,
    explicit: Option<&Path>,
) -> Result<BTreeMap<String, String>, Failure> {
    let Some(text) = import_summary(new, explicit)? else {
        return Ok(BTreeMap::new());
    };
    parse_put_backs(&text).map_err(Failure::input)
}

/// Where `verify` looks for the import's summary when it is not given: the
/// mark `vm import` leaves in the fetched project, `import.json` in it, or
/// `import.json` in the folder holding it.
fn auto_import_summary(new: &Path) -> Option<std::path::PathBuf> {
    if !new.is_dir() {
        return None;
    }
    let inside = [
        new.join(crate::project::IMPORT_MARK),
        new.join("import.json"),
    ];
    if let Some(path) = inside.iter().find(|path| path.is_file()) {
        return Some(path.clone());
    }
    let beside = new.parent()?.join("import.json");
    beside.is_file().then_some(beside)
}

/// The failed blocks of an import summary (`import.json`), with each note.
fn parse_failed(text: &str) -> Result<BTreeMap<String, String>, String> {
    let value: serde_json::Value =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    if let Some(kind) = value["kind"].as_str()
        && kind != "import"
    {
        return Err(format!("not an import summary (kind {kind})"));
    }
    let Some(blocks) = value["blocks"].as_array() else {
        return Ok(BTreeMap::new());
    };
    let mut last: BTreeMap<String, (String, String)> = BTreeMap::new();
    for block in blocks {
        let Some(item) = block["item"].as_str() else {
            continue;
        };
        let outcome = block["outcome"].as_str().unwrap_or_default().to_owned();
        let note: String = block["note"]
            .as_str()
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        last.insert(normalize_block(item), (outcome, note));
    }
    Ok(last
        .into_iter()
        .filter(|(_, (outcome, _))| outcome == "failed")
        .map(|(item, (_, note))| (item, note))
        .collect())
}

/// The blocks whose import note says an original was put back and differs
/// from what the source gave, by normalized block name.
fn parse_put_backs(text: &str) -> Result<BTreeMap<String, String>, String> {
    let value: serde_json::Value =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    if let Some(kind) = value["kind"].as_str()
        && kind != "import"
    {
        return Err(format!("not an import summary (kind {kind})"));
    }
    let Some(blocks) = value["blocks"].as_array() else {
        return Ok(BTreeMap::new());
    };
    let mut last: BTreeMap<String, (String, String)> = BTreeMap::new();
    for block in blocks {
        let Some(item) = block["item"].as_str() else {
            continue;
        };
        let outcome = block["outcome"].as_str().unwrap_or_default().to_owned();
        let note: String = block["note"]
            .as_str()
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        last.insert(normalize_block(item), (outcome, note));
    }
    Ok(last
        .into_iter()
        .filter(|(_, (outcome, note))| {
            outcome == "put-back" && note.contains("differs from what the source gave")
        })
        .map(|(item, (_, note))| (item, note))
        .collect())
}

fn normalize_block(name: &str) -> String {
    name.split_whitespace()
        .collect::<String>()
        .to_ascii_uppercase()
}

/// A block an import's list marks failed and the comparison found equal
/// was put back from the original: it is not equal by its own source.
pub(in crate::project) fn mark_restored(rows: &mut [Row], failed: &BTreeMap<String, String>) {
    for row in rows {
        let Some(note) = failed.get(&normalize_block(&row.name)) else {
            continue;
        };
        if !matches!(row.outcome, Outcome::Equal { .. }) {
            continue;
        }
        let notes = match note.is_empty() {
            true => Vec::new(),
            false => vec![note.clone()],
        };
        row.outcome = Outcome::Restored { notes };
    }
}

/// A block put back from an original whose source gave another block: note
/// it in the comparison when the block itself matches what the decision asks
/// for, so verify says the put-back replaced the source's values.
pub(in crate::project) fn mark_put_backs(rows: &mut [Row], put_backs: &BTreeMap<String, String>) {
    for row in rows {
        let Some(note) = put_backs.get(&normalize_block(&row.name)) else {
            continue;
        };
        if let Outcome::Equal { notes } = &mut row.outcome
            && !notes
                .iter()
                .any(|n| n.contains("differs from what the source gave"))
        {
            notes.push(note.clone());
        }
    }
}

/// Splits the rows of an original-upload comparison: UDT extras that the
/// rebuild alone has are listed and dropped from the comparison, unless the
/// import's `failed` list names the block (it then stays an `extra` error).
fn separate_rebuild_only_udts(
    rows: Vec<Row>,
    failed: &BTreeMap<String, String>,
) -> (Vec<Row>, Vec<String>) {
    let mut kept = Vec::with_capacity(rows.len());
    let mut only = Vec::new();
    for row in rows {
        if row.key.kind == BlockType::Udt
            && matches!(row.outcome, Outcome::Extra)
            && !failed.contains_key(&normalize_block(&row.name))
        {
            only.push(row.name);
        } else {
            kept.push(row);
        }
    }
    (kept, only)
}

/// The blocks of the two block folders to compare.
pub(in crate::project) struct Pair {
    pub orig_folder: String,
    pub new_folder: String,
    pub orig: Vec<Block>,
    pub new: Vec<Block>,
}

/// Opens both projects and picks the folders; a project or folder that
/// cannot be read is a diagnostics failure (exit 2).
pub(in crate::project) fn load_pair(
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
    let compared = compare_with(
        orig,
        new,
        options.folder.as_deref(),
        options.new_folder.as_deref(),
        options.import_result.as_deref(),
        options.original_upload,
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
        if options.original_upload {
            args += " original-upload=true";
        }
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
pub(in crate::project) fn new_program(
    new: &Project,
    orig: &Project,
    orig_folder: &str,
    asked: Option<&str>,
) -> Result<String, Failure> {
    if asked.is_some() {
        return program_id(new, asked);
    }
    // One live folder, or one holding blocks among empty ones, is the
    // project's program; only several with blocks need a name/id match.
    if let Ok(only) = program_id(new, None) {
        return Ok(only);
    }
    let name = orig
        .folders()
        .find(|f| f.id == orig_folder)
        .map(|f| f.name.as_slice());
    named_like(new.live_folders(), name, orig_folder).ok_or_else(|| {
        Failure::input(
            "the new project has several block folders and none is the original's by name: give --new-folder",
        )
    })
}

/// The live folder named like the original's; of several so named, the one
/// with the original's id: an import goes into a copy of the original
/// project, which keeps the folder ids, and STEP 7 names every program's
/// folder "Blocks" (a real project: three live "Blocks").
fn named_like<'a>(
    folders: impl Iterator<Item = &'a Folder>,
    name: Option<&[u8]>,
    orig_folder: &str,
) -> Option<String> {
    let same = folders
        .filter(|f| Some(f.name.as_slice()) == name)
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
            Outcome::Restored { notes } => (Vec::new(), notes.clone()),
            Outcome::UnreachableBe { notes } => (Vec::new(), notes.clone()),
            Outcome::Missing | Outcome::Extra => (Vec::new(), Vec::new()),
        };
        let status = match &row.outcome {
            Outcome::Equal { .. } => "equal",
            Outcome::Differs { .. } => "differs",
            Outcome::Restored { .. } => "restored after a failed compile",
            Outcome::UnreachableBe { .. } => "unreachable BE",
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
    let mut value = serde_json::json!({
        "orig_folder": orig_folder, "new_folder": new_folder,
        "blocks": blocks.collect::<Vec<_>>(),
        "summary": {
            "code_equal": s.code_equal, "code_total": s.code_total,
            "data_equal": s.data_equal, "data_total": s.data_total,
            "missing": s.missing, "extra": s.extra,
            "restored": s.restored, "unreachable_be": s.unreachable_be,
        },
        "expected_changed": {
            "expected": e.expected, "unexpected": e.unexpected,
            "unchanged": e.unchanged, "absent": e.absent,
        },
        "passes": compared.passes(),
        "stamps": compared.stamps.json(),
    });
    if let Some(names) = &compared.rebuild_only_udts {
        value["rebuild_only_udts"] = serde_json::json!(names);
        value["summary"]["rebuild_only_udts"] = serde_json::json!(names.len());
    }
    value
}

/// A block as both sides key it: its type and number, which no side spells
/// otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::project) struct Key {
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

pub(in crate::project) fn compare_blocks(orig: &[Block], new: &[Block]) -> Vec<Row> {
    compare_blocks_matching(orig, new, &[])
}

/// `compare_blocks`, limited to the block names in `only` (case ignored) for a single-block
/// recheck after a take; an empty list compares every block as before.
pub(in crate::project) fn compare_blocks_matching(
    orig: &[Block],
    new: &[Block],
    only: &[String],
) -> Vec<Row> {
    let wanted: BTreeSet<String> = only
        .iter()
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty())
        .collect();
    let matches = |b: &Block| wanted.is_empty() || wanted.contains(&name(b).to_ascii_uppercase());
    let (o, n) = (keyed(orig), keyed(new));
    let mut rows = Vec::new();
    for (key, b) in &o {
        if !matches(b) {
            continue;
        }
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
        if !matches(b) || o.contains_key(key) {
            continue;
        }
        let class = Class::of(b.kind).unwrap_or(Class::Data);
        rows.push(Row {
            key: *key,
            name: name(b),
            class,
            outcome: Outcome::Extra,
        });
    }
    rows.sort_by_key(|row| (Class::rank(row.key.kind), row.key.number));
    rows
}

fn name(b: &Block) -> String {
    format!("{}{}", b.kind, b.number)
}

/// The fields `verify` finds differing between two blocks of the same kind and number
/// (empty when equal): `verify --reconcile` classes a DB with only `VALUES` as its actual
/// values and any other difference as its layout (`kind_of`). `online compare --upload`
/// applies the same rule to a DB the listing called `values`.
pub(in crate::project) fn diff_fields(o: &Block, n: &Block) -> Vec<&'static str> {
    match compare_block(o, n) {
        Outcome::Equal { .. }
        | Outcome::Restored { .. }
        | Outcome::UnreachableBe { .. }
        | Outcome::Missing
        | Outcome::Extra => Vec::new(),
        Outcome::Differs { fields, .. } => fields,
    }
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
    let mut unreachable = None;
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
            let ValueDiff {
                differs,
                notes: value_notes,
            } = db_values_note(so, sn);
            notes.extend(value_notes);
            if differs {
                fields.push("VALUES");
            }
        }
        _ => compare_code(o, so, n, sn, &mut fields, &mut notes, &mut unreachable),
    }
    if o.kind != BlockType::Udt && so.language != sn.language {
        notes.push(format!(
            "language {}->{}",
            language(so.language),
            language(sn.language)
        ));
    }
    notes.extend(attribute_notes(so, sn));
    if let Some(extra) = unreachable {
        let side = match so.code.len() < sn.code.len() {
            true => "rebuild",
            false => "original",
        };
        notes.insert(
            0,
            format!("{extra} extra 65 00 after the last BE in the {side}"),
        );
    }
    if !fields.is_empty() {
        Outcome::Differs { fields, notes }
    } else if unreachable.is_some() {
        Outcome::UnreachableBe { notes }
    } else {
        Outcome::Equal { notes }
    }
}

/// The record's attributes as STEP 7 shows them, a note each that differs:
/// they do not run, but a rebuild that loses them is not the project (an
/// upload rebuilt from lifted SCL without them: 33 blocks).
fn attribute_notes(o: &Subblock, n: &Subblock) -> Vec<String> {
    use super::super::blocks::field;
    use super::super::display_version;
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

/// The strict proof that two code arrays differ only by unreachable trailing
/// block-end (`BE`, `65 00`) words: the shorter code is a prefix of the
/// longer, it ends with a `BE`, everything the longer adds is complete
/// `65 00` words, and no relative jump target or network start of either
/// side lies at or past the shared end (into the tail). Returns how many
/// extra `BE` words the longer side has.
fn unreachable_be(ob: &Block, o: &Subblock, nb: &Block, n: &Subblock) -> Option<usize> {
    let (oc, nc) = (&o.code, &n.code);
    let (short, long) = match oc.len().cmp(&nc.len()) {
        std::cmp::Ordering::Less => (oc, nc),
        std::cmp::Ordering::Greater => (nc, oc),
        std::cmp::Ordering::Equal => return None,
    };
    if !long.starts_with(short) || !short.ends_with(&[0x65, 0x00]) {
        return None;
    }
    let tail = &long[short.len()..];
    let (words, rest) = tail.as_chunks::<2>();
    if tail.is_empty() || !rest.is_empty() || !words.iter().all(|w| w == &[0x65, 0x00]) {
        return None;
    }
    let last_be = short.len() - 2;
    for (block, sub) in [(ob, o), (nb, n)] {
        let table = network_table(block, sub);
        if let Some(table) = &table
            && table.starts().into_iter().any(|start| start >= short.len())
        {
            return None;
        }
        let interface = sclbench_mc7::Interface::from_ssbpart(&sub.interface);
        let decoded = sclbench_mc7::decode_machine(&sub.code, &interface, table.as_ref());
        // An Unknown instruction could hold a jump the decoder did not read.
        if decoded
            .instructions
            .iter()
            .any(sclbench_mc7::Instr::is_unknown)
        {
            return None;
        }
        // The last two shared bytes are a BE instruction, not the operand
        // of an instruction that starts earlier (e.g. L 16#6500).
        if !decoded
            .instructions
            .iter()
            .any(|i| i.offset == last_be && i.mnemonic_text() == "BE")
        {
            return None;
        }
        if decoded
            .instructions
            .iter()
            .filter_map(sclbench_mc7::Instr::jump_target)
            .any(|target| target >= short.len() as i64)
        {
            return None;
        }
    }
    Some(tail.len() / 2)
}

/// The three parts of a code block that run. `ADDINFO` (the names and debug
/// info an SCL compile keeps) only gets a note.
fn compare_code(
    ob: &Block,
    o: &Subblock,
    nb: &Block,
    n: &Subblock,
    fields: &mut Vec<&'static str>,
    notes: &mut Vec<String>,
    unreachable: &mut Option<usize>,
) {
    if o.code != n.code {
        match unreachable_be(ob, o, nb, n) {
            Some(extra) => *unreachable = Some(extra),
            None => fields.push("MC5CODE"),
        }
    }
    match interface_note(ob.number, &o.interface, &n.interface) {
        InterfaceDiff::None => {}
        InterfaceDiff::Excused(note) => notes.push(note.into()),
        InterfaceDiff::Differs => {
            fields.push("SSBPART");
            if sclbench_mc7::interface_is_empty(&n.interface) {
                notes.push("the interface record is empty".into());
            }
        }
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

/// How the stored values of a DB and its rebuilt copy differ: whether the
/// difference is a real one, and the classification of every difference
/// byte. Notes do not make a difference disappear unless the bytes are
/// known not to show a value (zero DT, IN_OUT pointers, unshown bits).
struct ValueDiff {
    differs: bool,
    notes: Vec<String>,
}

/// The stored values of a DB and its rebuilt copy. An instance DB keeps for
/// each IN_OUT STRUCT, ARRAY, STRING or DATE_AND_TIME a 6-byte pointer to
/// the actual parameter, which the CPU writes at every call: an upload holds
/// the last one, a DB source has no way to give it (STEP 7's generated
/// source leaves it out) and a rebuilt DB has zeros there (import of a
/// rebuilt upload, an FB with an IN_OUT STRUCT of its multi-instance).
///
/// An ANY parameter of an instance DB is also a runtime pointer: its ten
/// bytes can be an area and address the decoder prints nothing for (or
/// bytes a literal does not carry), so the decoded values look equal while
/// the raw bytes differ. Those bytes are classified apart from a real value;
/// they still differ because the exit code does not excuse them.
fn db_values_note(o: &Subblock, n: &Subblock) -> ValueDiff {
    if o.code == n.code {
        return ValueDiff {
            differs: false,
            notes: Vec::new(),
        };
    }
    if o.code.len() != n.code.len() {
        return ValueDiff {
            differs: true,
            notes: vec!["real value".into()],
        };
    }
    let contents = sclbench_mc7::db_contents(&o.interface, &o.code);
    let instance = |s: &Subblock| {
        matches!(
            sclbench_mc7::db_origin(&s.interface),
            Some(DbOrigin::Fb(_) | DbOrigin::Sfb(_))
        )
    };
    let any_runtime: Vec<(std::ops::Range<usize>, String)> = if instance(o) || instance(n) {
        (contents.members.iter())
            .filter(|m| m.ty == sclbench_mc7::DataType::Any)
            .filter_map(|m| {
                let end = m.byte.checked_add(m.size)?;
                (end <= o.code.len()).then_some((m.byte..end, m.path.clone()))
            })
            .collect()
    } else {
        Vec::new()
    };
    let in_slots: Vec<(std::ops::Range<usize>, String)> = (contents.pointers.iter())
        .map(|s| (s.byte..s.byte + 6, s.path.clone()))
        .collect();
    let compiled_zero_dt = |raw: &[u8]| {
        raw.len() == 8
            && raw[0] == 0x90
            && raw[1] == 1
            && raw[2] == 1
            && raw[3..7].iter().all(|b| *b == 0)
            && raw[7] >> 4 == 0
    };
    let zero_dt: Vec<(std::ops::Range<usize>, String)> = (contents.members.iter())
        .filter(|m| m.ty == sclbench_mc7::DataType::DateAndTime && m.size == 8)
        .filter_map(|m| {
            let a = o.code.get(m.byte..m.byte + 8)?;
            let b = n.code.get(m.byte..m.byte + 8)?;
            ((a.iter().all(|x| *x == 0) && compiled_zero_dt(b))
                || (b.iter().all(|x| *x == 0) && compiled_zero_dt(a)))
            .then_some((m.byte..m.byte + 8, m.path.clone()))
        })
        .collect();
    let mut zero_dt_paths = BTreeSet::new();
    let mut in_slot_paths = BTreeSet::new();
    let mut any_runtime_paths = BTreeSet::new();
    let mut real_value = false;
    let mut kinds = BTreeSet::new();
    let named =
        |ranges: &[(std::ops::Range<usize>, String)], at: usize, into: &mut BTreeSet<String>| {
            if let Some((_, path)) = ranges.iter().find(|(r, _)| r.contains(&at)) {
                into.insert(path.clone());
                true
            } else {
                false
            }
        };
    for (at, (a, b)) in o.code.iter().zip(&n.code).enumerate() {
        if a == b {
            continue;
        }
        if named(&zero_dt, at, &mut zero_dt_paths) {
            continue;
        }
        if named(&in_slots, at, &mut in_slot_paths) {
            continue;
        }
        if named(&any_runtime, at, &mut any_runtime_paths) {
            continue;
        }
        // the bits of the byte no literal shows: the differing ones must be among them
        let here: Vec<_> = (contents.unshown.iter())
            .filter(|u| u.bytes.contains(&at) && (a ^ b) & u.mask != 0)
            .collect();
        kinds.extend(here.iter().map(|u| u.kind));
        let shown = here.iter().fold(0, |mask, u| mask | u.mask);
        if (a ^ b) & !shown != 0 {
            real_value = true;
        }
    }
    let note = |kind: &str, paths: &BTreeSet<String>, why: &str| match paths.is_empty() {
        true => kind.to_owned(),
        false => format!(
            "{kind} ({}; {why})",
            paths.iter().cloned().collect::<Vec<_>>().join(", ")
        ),
    };
    let mut notes = Vec::new();
    if !zero_dt_paths.is_empty() {
        notes.push(note(
            "values not reproducible: zero DT",
            &zero_dt_paths,
            "no STEP 7 literal writes all-zero bytes",
        ));
    }
    if !in_slot_paths.is_empty() {
        notes.push(note(
            "in-out pointers",
            &in_slot_paths,
            "the CPU writes the actual parameter address at each call, no source gives it",
        ));
    }
    if !kinds.is_empty() {
        notes.push(unshown_note(&kinds).into());
    }
    if !any_runtime_paths.is_empty() {
        notes.push(note(
            "ANY runtime pointer in an instance DB",
            &any_runtime_paths,
            "no source literal gives its runtime bytes",
        ));
    }
    if real_value {
        notes.push("real value".into());
    }
    ValueDiff {
        differs: !any_runtime_paths.is_empty() || real_value,
        notes,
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
    let text = super::super::core::subblocks::declaration_text(b).unwrap_or_default();
    declaration_shape(&text)
}

/// The member shapes of a declaration text (a UDT's `STRUCT` body, or a
/// global DB's rebuilt STRUCT), names ignored; whitespace squeezed when it
/// does not parse.
fn declaration_shape(text: &str) -> Result<Vec<Shape>, String> {
    let mut body = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        let upper = line.trim_start().to_ascii_uppercase();
        if upper.starts_with("STRUCT") {
            inside = true;
        }
        if inside {
            body.push(line);
        }
        if inside && upper.starts_with("END_STRUCT") {
            break;
        }
    }
    let declaration = match body.is_empty() {
        true => text.to_owned(),
        false => body.join("\n"),
    };
    let source = format!("TYPE UDT 1\n{declaration}\nEND_TYPE\n");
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

/// The UDT shape `verify` compares, as bytes for the content hash: member
/// names, comments and other declaration text do not enter it.
pub(in crate::project) fn udt_shape_key(b: &Block) -> String {
    match udt_shape(b) {
        Ok(shape) => format!("shape:{shape:?}"),
        Err(text) => format!("text:{text}"),
    }
}

/// Whether a DB's rebuilt declaration and a UDT's declaration have the same
/// layout (names ignored); whitespace squeezed when either does not parse.
pub(in crate::project) fn db_udt_layouts_equal(db_decl: &str, udt_text: &str) -> bool {
    match (declaration_shape(db_decl), declaration_shape(udt_text)) {
        (Ok(a), Ok(b)) => a == b,
        _ => {
            let squeeze = |text: &str| {
                let mut body = Vec::new();
                let mut inside = false;
                for line in text.lines() {
                    let upper = line.trim_start().to_ascii_uppercase();
                    if upper.starts_with("STRUCT") {
                        inside = true;
                    }
                    if inside {
                        body.push(line);
                    }
                    if inside && upper.starts_with("END_STRUCT") {
                        break;
                    }
                }
                let chosen = match body.is_empty() {
                    true => text.to_owned(),
                    false => body.join(" "),
                };
                chosen.split_whitespace().collect::<Vec<_>>().join(" ")
            };
            squeeze(db_decl) == squeeze(udt_text)
        }
    }
}

#[cfg(test)]
mod tests;
