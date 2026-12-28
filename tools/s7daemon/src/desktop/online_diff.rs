//! The model of the "project against CPU" screen: what `sclbench online compare --json`
//! answers, the states of the comparison (equal, differs, the DB's actual values, only CPU,
//! only offline), and the connection states the tray can show beside them (`loading`,
//! connected, no connection, another failure). The screen and the tray's background run share
//! this module, so neither parses the answer a second time.

use serde::Deserialize;
use std::collections::BTreeMap;

/// Which two sides a comparison window shows: the project against the CPU, or the
/// STEP 7 project against the disk copy (row 3 Compare). The window, its list and its
/// side-by-side diff are shared; only the words and the available actions differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Origin {
    #[default]
    Cpu,
    Step7,
    /// The project against a prepared upload project folder (offline only, no CPU).
    Upload,
}

impl Origin {
    pub fn title(self) -> &'static str {
        match self {
            Origin::Cpu => "Compare with CPU",
            Origin::Step7 => "Compare STEP 7 and disk",
            Origin::Upload => "Compare with upload",
        }
    }

    /// Whether this comparison's right side is a prepared upload folder.
    pub fn is_upload(self) -> bool {
        self == Origin::Upload
    }

    /// The right-hand side in words for warnings and the taking action: `CPU` or `upload`.
    pub fn take_source(self) -> &'static str {
        match self {
            Origin::Cpu | Origin::Step7 => "CPU",
            Origin::Upload => "upload",
        }
    }

    /// The left column's name: the project on disk, or the offline project.
    pub fn left(self) -> &'static str {
        match self {
            Origin::Cpu | Origin::Upload => "Offline project",
            Origin::Step7 => "Disk",
        }
    }

    /// The left column's short name (the diff header).
    pub fn left_short(self) -> &'static str {
        match self {
            Origin::Cpu | Origin::Upload => "Project",
            Origin::Step7 => "Disk",
        }
    }

    /// The right column's name.
    pub fn right(self) -> &'static str {
        match self {
            Origin::Cpu => "CPU",
            Origin::Step7 => "STEP 7",
            Origin::Upload => "Upload",
        }
    }

    pub fn only_right(self) -> &'static str {
        match self {
            Origin::Cpu => "only CPU",
            Origin::Step7 => "only STEP 7",
            Origin::Upload => "only upload",
        }
    }

    pub fn only_left(self) -> &'static str {
        match self {
            Origin::Cpu => "only offline",
            Origin::Step7 => "only disk",
            Origin::Upload => "only offline",
        }
    }

    pub fn loading_list(self) -> &'static str {
        match self {
            Origin::Cpu => "Reading the CPU's blocks…",
            Origin::Step7 => "Reading the STEP 7 and disk views…",
            Origin::Upload => "Reading the upload's blocks…",
        }
    }

    pub fn loading_details(self) -> &'static str {
        match self {
            Origin::Cpu => "Reading the CPU's blocks and comparing them with the project…",
            Origin::Step7 => "Reading the STEP 7 and disk views and comparing them…",
            Origin::Upload => "Reading the upload's blocks and comparing them with the project…",
        }
    }

    /// The state's label in the header pill.
    pub fn state_label(self, state: &State) -> &'static str {
        match (self, state) {
            (Origin::Cpu, _) => state.connection_label(),
            (Origin::Step7 | Origin::Upload, State::Loading) => "comparing…",
            (Origin::Step7 | Origin::Upload, State::Connected(_)) => "compared",
            (Origin::Step7, State::NoConnection(_)) => "no connection",
            (Origin::Step7 | Origin::Upload, State::Failed(_)) => "error",
            (Origin::Upload, State::NoConnection(_)) => "error",
        }
    }

    /// A one-sided block's group name for this comparison.
    pub fn status_label(self, status: Status) -> &'static str {
        match (self, status) {
            (Origin::Step7, Status::OnlyCpu) => "only in STEP 7",
            (Origin::Step7, Status::OnlyOffline) => "only on disk",
            (Origin::Upload, Status::OnlyCpu) => "only in upload",
            (Origin::Upload, Status::OnlyOffline) => "only offline (not loaded)",
            (_, status) => status.label(),
        }
    }
}

/// A field of the comparison that differs (`differs` lists the fields that made it differ).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    CodeTime,
    Size,
    Step7,
    /// The DB's layout differs from the upload's (`verify --reconcile`'s rule).
    Layout,
    /// `verify --reconcile`'s fields: the code (`MC5CODE`), interface (`SSBPART`), local data
    /// length (`LOCDATALEN`), values (`VALUES`) and subblocks (`SUBBLOCK`).
    Code,
    Interface,
    LocalData,
    Values,
    Subblock,
}

impl Field {
    /// The key `sclbench online compare --json` writes in `fields`.
    pub fn key(self) -> &'static str {
        match self {
            Field::CodeTime => "code_time",
            Field::Size => "size",
            Field::Step7 => "step7",
            Field::Layout => "layout",
            Field::Code => "code",
            Field::Interface => "interface",
            Field::LocalData => "local_data",
            Field::Values => "values",
            Field::Subblock => "subblock",
        }
    }

    /// The field in words, for the details pane.
    pub fn label(self) -> &'static str {
        match self {
            Field::CodeTime => "code time",
            Field::Size => "size",
            Field::Step7 => "STEP 7 compare",
            Field::Layout => "layout (upload)",
            Field::Code => "code",
            Field::Interface => "interface",
            Field::LocalData => "local data",
            Field::Values => "values",
            Field::Subblock => "subblock",
        }
    }

    /// The field in words for the comparison `origin` shows: the online comparison calls a
    /// DB's layout `layout (upload)` (its upload gave it), the upload comparison just `layout`.
    pub fn label_in(self, origin: Origin) -> &'static str {
        match (self, origin) {
            (Field::Layout, Origin::Upload) => "layout",
            _ => self.label(),
        }
    }

    /// A field as `verify --reconcile` names it in `differs`.
    pub fn from_reconcile(name: &str) -> Option<Field> {
        match name {
            "MC5CODE" => Some(Field::Code),
            "SSBPART" => Some(Field::Interface),
            "LOCDATALEN" => Some(Field::LocalData),
            "SUBBLOCK" => Some(Field::Subblock),
            "LAYOUT" => Some(Field::Layout),
            "VALUES" => Some(Field::Values),
            _ => None,
        }
    }
}

/// The verdict `sclbench online compare --json` gives a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Equal,
    ValuesOnly,
    TimeOnly,
    /// A DB whose actual values differ at an equal size (STEP 7's compare says so): the
    /// layout the size shows did not change.
    Values,
    Differs,
    OnlyCpu,
    OnlyOffline,
    /// Row 3's block without text in STEP 7 (no source): not a difference of code.
    NoText,
}

/// The groups the screen counts and filters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Equal,
    Differs,
    /// A DB's actual values differ; the layout is the same.
    Values,
    OnlyCpu,
    OnlyOffline,
    /// A block without text in STEP 7: shown neutral with its own counter, not `differs`.
    NoText,
}

impl Status {
    pub fn key(self) -> &'static str {
        match self {
            Status::Equal => "equal",
            Status::Differs => "differs",
            Status::Values => "values",
            Status::OnlyCpu => "only_cpu",
            Status::OnlyOffline => "only_offline",
            Status::NoText => "no_text",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Status::Equal => "equal",
            Status::Differs => "differs",
            Status::Values => "values",
            Status::OnlyCpu => "only CPU",
            Status::OnlyOffline => "only offline",
            Status::NoText => "no source in STEP 7",
        }
    }

    /// Whether "Differences only" shows the group without its own toggle: a DB's actual values
    /// are the plant running, hidden until "Show DB value differences" asks for them.
    pub fn is_difference(self) -> bool {
        matches!(
            self,
            Status::Differs | Status::OnlyCpu | Status::OnlyOffline | Status::NoText
        )
    }
}

impl Verdict {
    /// The group this verdict belongs to: same code (with or without a time-stamp remark),
    /// DB actual values, a difference, or one side only.
    pub fn status(self) -> Status {
        match self {
            Verdict::Equal | Verdict::TimeOnly => Status::Equal,
            Verdict::ValuesOnly | Verdict::Values => Status::Values,
            Verdict::Differs => Status::Differs,
            Verdict::OnlyCpu => Status::OnlyCpu,
            Verdict::OnlyOffline => Status::OnlyOffline,
            Verdict::NoText => Status::NoText,
        }
    }

    /// Whether the "differences only" filter shows the block (DB values need their toggle).
    pub fn is_difference(self) -> bool {
        self.status().is_difference()
    }
}

/// The CPU's properties of a block, as the listing and `online compare` show them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
#[serde(default)]
pub struct Cpu {
    pub modified: Option<String>,
    pub size: Option<u32>,
    pub language: Option<String>,
}

/// The offline project's properties of a block.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
#[serde(default)]
pub struct Offline {
    pub modified: Option<String>,
    pub size: Option<u32>,
}

/// The source's standing against its block (level 2 vs 3), for every row of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SourceState {
    /// No source defines the block (LAD/FBD, or a source the project does not hold).
    #[default]
    Absent,
    /// The source's text matches the block (`project sources --diff`), or its stamps are in step.
    Match,
    /// The source differs from its block, or is newer than its block and not compiled.
    Stale,
    /// Cannot be told cheaply: SCL without a content check, KNOW_HOW_PROTECT.
    Unchecked,
}

impl SourceState {
    pub fn key(self) -> &'static str {
        match self {
            SourceState::Absent => "none",
            SourceState::Match => "match",
            SourceState::Stale => "stale",
            SourceState::Unchecked => "unchecked",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SourceState::Absent => "none",
            SourceState::Match => "match",
            SourceState::Stale => "stale",
            SourceState::Unchecked => "unchecked",
        }
    }
}

/// The source of one block in the project's `Sources`, with its state.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
#[serde(default)]
pub struct SourceInfo {
    pub state: SourceState,
    /// The source file's name (`batch001.awl`), when one defines the block.
    pub file: Option<String>,
    /// `"AWL"` or `"SCL"`.
    pub kind: Option<String>,
    /// Why the state is as it is (the `--diff` summary, a stamp verdict, a compile refusal).
    pub detail: String,
}

impl SourceInfo {
    pub fn is_stale(&self) -> bool {
        self.state == SourceState::Stale
    }

    /// Whether the source can be refreshed from the CPU block now: an AWL or SCL source, not
    /// know-how protected.
    pub fn updatable(&self, know_how_protect: bool) -> bool {
        self.file.is_some()
            && matches!(self.kind.as_deref(), Some("AWL" | "SCL"))
            && !know_how_protect
    }
}

/// What the confirmation of "Take from CPU" says of a block, computed from the project and the
/// comparison rather than fixed words: a block with a source in `Sources` leaves it stale, a DB
/// brings the CPU's whole data, an instance DB of a differing FB may conflict, a know-how
/// protected block stays protected.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
#[serde(default)]
pub struct RestoreHints {
    /// The project holds this block at all (`false` for a block only in the CPU).
    pub in_project: bool,
    /// The block is a DB (the confirmation offers keeping the project's startup values).
    pub db: bool,
    /// A source in `Sources` defines this block (its file name, when known).
    pub source: Option<String>,
    /// Why the source cannot be refreshed by a take (an OB in SCL), when it names one.
    pub source_note: Option<String>,
    /// The instance DB's FB, when the project's DB text names one.
    pub instance_fb: Option<String>,
    /// That FB differs from the CPU (or is missing from the comparison).
    pub fb_differs: bool,
    /// The project's block text says `KNOW_HOW_PROTECT`.
    pub know_how_protect: bool,
    /// Members the written DB structure will give positional names (`STATn`):
    /// the CPU's layout is not in the project (the preview's count).
    pub positional: usize,
    /// A marked code block whose backup holds these `(names, comments, titles)` that
    /// `M` brings back.
    pub code_positional: Option<(usize, usize, usize)>,
    /// The warnings of the confirmation, in the order they are shown.
    pub warnings: Vec<String>,
}

/// `upload <name>`: just `upload` when the folder itself is called upload (never `upload upload`).
pub fn upload_label(name: &str) -> String {
    let name = name.trim();
    if name.is_empty() || name.eq_ignore_ascii_case("upload") {
        "upload".into()
    } else {
        format!("upload {name}")
    }
}

/// A block whose written structure took the CPU's positional names
/// (`STAT0`, `STAT0.STAT1`, ...) because its layout is not in the project;
/// kept in the sync folder so a later comparison shows it, with the backup
/// before the take whose older names may be proposed for the same offsets
/// and types.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default)]
pub struct PositionalMark {
    pub members: usize,
    /// The backup project folder before the write, when known.
    pub backup: Option<String>,
    /// Comments lost on a taken code block, which `M` can bring back.
    pub comments: usize,
    /// Titles lost on a taken code block, which `M` can bring back.
    pub titles: usize,
    /// Set for a taken STL FB/FC/OB whose backup has a declaration text; the
    /// `members`, `comments` and `titles` counts are what `M` can still bring back.
    pub code: bool,
}

impl PositionalMark {
    /// The code block's counts, worded the same way in the list, the details row, the
    /// confirmation and the card: `3 names, 2 comments, 1 titles`.
    pub fn code_counts(&self) -> String {
        format!(
            "{} names, {} comments, {} titles",
            self.members, self.comments, self.titles
        )
    }

    /// The details row of the mark: its value and its note. A code block's mark
    /// counts the names, comments and titles its project backup holds; a DB's mark
    /// counts the positional members its layout left.
    pub fn field_in(&self, origin: Origin) -> (String, String) {
        if self.code {
            (
                format!("{} are in the project backup", self.code_counts()),
                "M brings them back".to_owned(),
            )
        } else {
            (
                format!("{} members (STATn)", self.members),
                format!("the {} layout is not in the project", origin.take_source()),
            )
        }
    }

    /// The short count the block list shows beside the block.
    pub fn short_in(&self, _origin: Origin) -> String {
        if self.code {
            self.code_counts()
        } else {
            format!("positional: {} members (STATn)", self.members)
        }
    }

    pub fn line(&self) -> String {
        self.line_in(Origin::Cpu)
    }

    pub fn line_in(&self, origin: Origin) -> String {
        let (value, note) = self.field_in(origin);
        if self.code {
            format!("positional names: {value}; {note}")
        } else {
            format!("positional names: {value}: {note}")
        }
    }
}

/// One block as `sclbench online compare --json` writes it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Block {
    pub block: String,
    pub verdict: Verdict,
    #[serde(default)]
    pub fields: Vec<Field>,
    #[serde(default)]
    pub cpu: Option<Cpu>,
    #[serde(default)]
    pub offline: Option<Offline>,
    #[serde(default)]
    pub step7: String,
    /// The comparison's notes (`verify --reconcile`: `[SSBPART-pad, info differs]`, ...).
    #[serde(default)]
    pub notes: Vec<String>,
    /// Filled by the daemon after the comparison; absent in `sclbench`'s own JSON.
    #[serde(default)]
    pub restore: RestoreHints,
    /// The source in `Sources` against this block (filled by the daemon; absent in `sclbench`'s
    /// own JSON).
    #[serde(default)]
    pub source: SourceInfo,
    /// The block was taken from the CPU with positional names (filled by the daemon; absent in
    /// `sclbench`'s own JSON).
    #[serde(default)]
    pub positional: Option<PositionalMark>,
}

/// A Siemens system block (`SFB`/`SFC`): its source cannot be updated from a take.
pub fn is_siemens_block(block: &str) -> bool {
    let u = block.trim().to_ascii_uppercase();
    u.starts_with("SFB") || u.starts_with("SFC")
}

impl Block {
    /// A block equal to the CPU/upload whose source is stale gets the reduced "Update source"
    /// action (key R): only its source is updated, not the block. Not an OB in SCL, not a
    /// Siemens block, not protected, and only where a source file exists to update.
    pub fn can_update_source_only(&self, origin: Origin) -> bool {
        if origin == Origin::Step7 || self.status() != Status::Equal {
            return false;
        }
        if self.source.state != SourceState::Stale
            || !self.source.updatable(self.restore.know_how_protect)
            || self.restore.source_note.is_some()
            || is_siemens_block(&self.block)
        {
            return false;
        }
        let is_scl = self.source.kind.as_deref() == Some("SCL")
            || self
                .restore
                .source
                .as_deref()
                .is_some_and(|s| s.starts_with("SCL "));
        !(self.block.to_ascii_uppercase().starts_with("OB") && is_scl)
    }

    /// Only the time is known to differ: STEP 7's compare said time stamps only, or every
    /// field `online compare --json` lists is `code_time` (an interface time is reported as
    /// `code_time`; a DB compared with values only still gets `code_time` when the project
    /// compiled it again). With time ignored this counts as equal; without, it is a difference
    /// marked "time only".
    pub fn is_time_only(&self) -> bool {
        match self.verdict {
            Verdict::TimeOnly => true,
            Verdict::Differs => {
                !self.fields.is_empty() && self.fields.iter().all(|f| *f == Field::CodeTime)
            }
            _ => false,
        }
    }

    /// The status with time-only blocks counted as equal (the default, checkbox on).
    pub fn status(&self) -> Status {
        self.status_when(true)
    }

    /// The status with the window's "without time" checkbox: on ignores time-only blocks,
    /// off shows them as differing.
    pub fn status_when(&self, ignore_time: bool) -> Status {
        if self.is_time_only() {
            if ignore_time {
                Status::Equal
            } else {
                Status::Differs
            }
        } else {
            self.verdict.status()
        }
    }

    pub fn is_difference(&self) -> bool {
        self.is_difference_when(true)
    }

    pub fn is_difference_when(&self, ignore_time: bool) -> bool {
        self.status_when(ignore_time).is_difference()
    }

    /// Whether the block is a DB's actual values, the group its own toggle shows.
    pub fn is_values(&self) -> bool {
        self.status() == Status::Values
    }

    /// The status in words: the verdict's own label, with the fields that differ.
    pub fn status_label(&self) -> String {
        self.status_label_in(Origin::Cpu)
    }

    pub fn status_label_in(&self, origin: Origin) -> String {
        match self.verdict {
            Verdict::Equal if origin != Origin::Upload && self.step7.starts_with("equal by") => {
                "equal by time and size".into()
            }
            Verdict::Equal => "equal".into(),
            Verdict::ValuesOnly | Verdict::Values => "DB actual values differ".into(),
            Verdict::TimeOnly => "same code, time stamps differ".into(),
            Verdict::Differs => match self.fields.split_first() {
                None => "differs".into(),
                Some(_) => {
                    let names: Vec<&str> = self.fields.iter().map(|f| f.key()).collect();
                    format!("differs ({})", names.join(", "))
                }
            },
            Verdict::OnlyCpu => match origin {
                Origin::Upload => "only in upload".into(),
                _ => "only in CPU".into(),
            },
            Verdict::OnlyOffline => "only offline (not loaded)".into(),
            Verdict::NoText => "no source in STEP 7".into(),
        }
    }

    /// The details heading, with the time-only remark when time is counted, and the equal
    /// wording when it is ignored (a `differs` with only `code_time` is the same case).
    pub fn status_label_when(&self, ignore_time: bool) -> String {
        self.status_label_when_in(Origin::Cpu, ignore_time)
    }

    pub fn status_label_when_in(&self, origin: Origin, ignore_time: bool) -> String {
        match (self.is_time_only(), ignore_time) {
            (true, false) => "differs (time only)".into(),
            (true, true) => "same code, time stamps differ".into(),
            (false, _) => self.status_label_in(origin),
        }
    }

    /// The second line of a list row: the status label, or the time-only remark alone when the
    /// row already says `differs`.
    pub fn status_detail_when(&self, ignore_time: bool) -> String {
        self.status_detail_when_in(Origin::Cpu, ignore_time)
    }

    pub fn status_detail_when_in(&self, origin: Origin, ignore_time: bool) -> String {
        match (self.is_time_only(), ignore_time) {
            (true, false) => "time only".into(),
            (true, true) => "same code, time stamps differ".into(),
            (false, _) => self.status_label_in(origin),
        }
    }

    /// Whether "Show difference" can load this block, and whether the project has a side
    /// (false for a block only in the CPU; its left pane stays empty).
    pub fn difference_sides(&self) -> Option<bool> {
        self.difference_sides_when(true)
    }

    pub fn difference_sides_when(&self, ignore_time: bool) -> Option<bool> {
        if self.is_time_only() {
            return (!ignore_time).then_some(true);
        }
        match self.verdict {
            Verdict::Differs | Verdict::Values => Some(true),
            Verdict::OnlyCpu => Some(false),
            _ => None,
        }
    }

    /// What differs, in words, for the details pane.
    pub fn difference_text(&self) -> String {
        self.difference_text_when(true)
    }

    pub fn difference_text_when(&self, ignore_time: bool) -> String {
        self.difference_text_when_in(Origin::Cpu, ignore_time)
    }

    pub fn difference_text_when_in(&self, origin: Origin, ignore_time: bool) -> String {
        if self.is_time_only() {
            return if ignore_time {
                "same code, time stamps differ".into()
            } else {
                "time only".into()
            };
        }
        match self.verdict {
            Verdict::Differs if !self.fields.is_empty() => {
                let names: Vec<&str> = self.fields.iter().map(|f| f.label_in(origin)).collect();
                names.join(", ")
            }
            Verdict::Differs if origin == Origin::Upload => "differs".into(),
            Verdict::Differs => "STEP 7 compare says differs".into(),
            Verdict::OnlyCpu if origin == Origin::Upload => "only in upload".into(),
            Verdict::OnlyCpu => "only in CPU".into(),
            Verdict::OnlyOffline => "only offline (not loaded)".into(),
            Verdict::ValuesOnly | Verdict::Values => {
                "DB actual values differ (the size is the same)".into()
            }
            Verdict::TimeOnly => "same code, time stamps differ".into(),
            Verdict::Equal => "nothing".into(),
            Verdict::NoText => "no source in STEP 7: open the project in sclbench (row 9)".into(),
        }
    }
}

/// The upload `sclbench online compare --upload` checked the `values` DBs against.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
#[serde(default)]
pub struct UploadCheck {
    /// Where the upload was read from (`path folder id`).
    pub at: String,
    pub blocks: usize,
    /// The oldest and newest code time of the upload's blocks.
    pub oldest: Option<String>,
    pub newest: Option<String>,
    /// `values` DBs whose layout was checked against the upload.
    pub checked: usize,
    /// Of those, the ones whose layout differs (now `differs` with field `layout`).
    pub layout_differs: usize,
    /// `values` DBs the upload could not tell about (kept `values`, marked `unchecked`).
    pub unchecked: usize,
    pub unchecked_missing: usize,
    pub unchecked_newer: usize,
}

/// The upload a comparison read from disk (`verify --reconcile`), with the program folders
/// the window's "Change" and the taking action use.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
#[serde(default)]
pub struct UploadCompared {
    /// The upload folder's name (`upl_PLC1`).
    pub name: String,
    /// The upload project folder on disk.
    pub path: String,
    /// The compared program's block folder id in the upload project.
    pub folder: String,
    /// The project folder and the program the offline side was read from.
    pub project_path: String,
    pub project_program: String,
    pub project_parent: String,
    /// The upload program chosen.
    pub program: String,
    pub parent: String,
    /// The oldest and newest code time of the upload's blocks.
    pub oldest: Option<String>,
    pub newest: Option<String>,
    /// UDTs only offline: counted apart, never a difference or a row.
    pub udt_only_offline: usize,
}

/// The answer of `sclbench online compare --json` that the screen reads.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Report {
    #[serde(default)]
    pub listed: Option<String>,
    #[serde(default)]
    pub cpu_project: Option<String>,
    #[serde(default)]
    pub program: Option<String>,
    #[serde(default)]
    pub module_state: Option<String>,
    /// The counts as the command wrote them; `summary` groups them for the four screen counters.
    #[serde(default)]
    pub counts: BTreeMap<String, usize>,
    #[serde(default)]
    pub stale_offline_columns: Vec<String>,
    /// Present when `sclbench` was given `--upload`.
    #[serde(default)]
    pub upload: Option<Box<UploadCheck>>,
    /// Present for the upload comparison (`verify --reconcile`).
    #[serde(default)]
    pub upload_compared: Option<Box<UploadCompared>>,
    pub blocks: Vec<Block>,
}

/// The counters of the top bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Summary {
    pub equal: usize,
    pub differs: usize,
    /// DBs whose actual values differ (the layout is the same, as the size shows).
    pub values: usize,
    pub only_cpu: usize,
    pub only_offline: usize,
    /// Row 3's blocks without text in STEP 7 (no source), a group of their own.
    pub no_text: usize,
}

impl Summary {
    pub fn total(self) -> usize {
        self.equal + self.differs + self.values + self.only_cpu + self.only_offline + self.no_text
    }

    /// The one-line summary for a balloon or the run's report (CPU comparison).
    pub fn line(self) -> String {
        self.line_in(Origin::Cpu)
    }

    /// The same line with the sides named for `origin`: the upload comparison says `only
    /// upload`, not `only CPU`.
    pub fn line_in(self, origin: Origin) -> String {
        let mut line = format!(
            "{} blocks: equal {}, differs {}, values {}, {} {}, {} {}",
            self.total(),
            self.equal,
            self.differs,
            self.values,
            origin.only_right(),
            self.only_cpu,
            origin.only_left(),
            self.only_offline
        );
        if self.no_text > 0 {
            line.push_str(&format!(", no source in STEP 7 {}", self.no_text));
        }
        line
    }
}

impl Report {
    /// The window header's note that the DB layouts were checked against an upload, with the
    /// upload's newest block date; `None` when no upload was given or nothing was checked.
    pub fn upload_note(&self) -> Option<String> {
        let upload = self.upload.as_ref()?;
        if upload.checked == 0 {
            return None;
        }
        let time = upload.newest.as_deref().or(upload.oldest.as_deref())?;
        let date = time.split_whitespace().next()?;
        Some(format!("layout checked against upload ({date})"))
    }

    /// The header's note for the comparison `origin` shows: the upload's name and the UDTs
    /// only offline (never a difference).
    pub fn header_note(&self, origin: Origin) -> Option<String> {
        match origin {
            Origin::Upload => {
                let upload = self.upload_compared.as_ref()?;
                let mut note = upload_label(&upload.name);
                if upload.udt_only_offline > 0 {
                    note.push_str(&format!(
                        " · {} UDT{} only offline (not a difference)",
                        upload.udt_only_offline,
                        if upload.udt_only_offline == 1 {
                            ""
                        } else {
                            "s"
                        }
                    ));
                }
                Some(note)
            }
            Origin::Cpu | Origin::Step7 => self.upload_note(),
        }
    }

    /// The right-hand column's heading: `upload <name>` for the upload comparison, else the
    /// origin's own name.
    pub fn right_label(&self, origin: Origin) -> String {
        match (origin, self.upload_compared.as_ref()) {
            (Origin::Upload, Some(upload)) => upload_label(&upload.name),
            _ => origin.right().to_string(),
        }
    }

    pub fn summary(&self) -> Summary {
        self.summary_when(true)
    }

    /// The one-line summary with the sides named for `origin`.
    pub fn summary_line(&self, origin: Origin) -> String {
        self.summary().line_in(origin)
    }

    pub fn summary_when(&self, ignore_time: bool) -> Summary {
        let mut s = Summary::default();
        for b in &self.blocks {
            match b.status_when(ignore_time) {
                Status::Equal => s.equal += 1,
                Status::Differs => s.differs += 1,
                Status::Values => s.values += 1,
                Status::OnlyCpu => s.only_cpu += 1,
                Status::OnlyOffline => s.only_offline += 1,
                Status::NoText => s.no_text += 1,
            }
        }
        s
    }

    /// The indices of the blocks the left list shows, in the report's order.
    pub fn visible(&self, differences_only: bool) -> Vec<usize> {
        self.visible_when(differences_only, true)
    }

    pub fn visible_when(&self, differences_only: bool, ignore_time: bool) -> Vec<usize> {
        self.visible_with(differences_only, ignore_time, false, false)
    }

    /// The indices the list shows with the checkboxes: differences only, the source out of step
    /// with its block (stale), and the DBs whose actual values differ (a group of their own,
    /// hidden by "Differences only" until its toggle is on). A block with positional names
    /// stays visible under "Differences only" though it is equal (it is still counted equal,
    /// not differs), so a DB does not vanish right after a take when naming its members comes
    /// next. `search` narrows by block name, case ignored, on top of the filters.
    pub fn visible_with(
        &self,
        differences_only: bool,
        ignore_time: bool,
        stale_source_only: bool,
        show_values: bool,
    ) -> Vec<usize> {
        self.visible_with_search(
            differences_only,
            ignore_time,
            stale_source_only,
            show_values,
            "",
        )
    }

    pub fn visible_with_search(
        &self,
        differences_only: bool,
        ignore_time: bool,
        stale_source_only: bool,
        show_values: bool,
        search: &str,
    ) -> Vec<usize> {
        let needle = search.trim().to_ascii_lowercase();
        self.blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                !differences_only
                    || b.is_difference_when(ignore_time)
                    || b.positional.is_some()
                    || (show_values && b.is_values())
            })
            .filter(|(_, b)| !stale_source_only || b.source.is_stale())
            .filter(|(_, b)| needle.is_empty() || b.block.to_ascii_lowercase().contains(&needle))
            .map(|(i, _)| i)
            .collect()
    }

    pub fn block(&self, index: usize) -> Option<&Block> {
        self.blocks.get(index)
    }
}

/// The two decoded texts of one block: the offline project on the left, the CPU (uploaded to
/// a scratch copy) on the right. An `only CPU` block has an empty project side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockTexts {
    pub project: String,
    pub cpu: String,
    /// A DB compared without initial values because one side (the CPU's upload) lacks them;
    /// the diff header says so.
    pub initial_values_missing: bool,
    /// The CPU text took its declaration names from the offline block.
    pub names_from_offline: bool,
    /// The offline block's interface did not match the CPU block, so no names were applied.
    pub names_interface_differs: bool,
}

/// The state of "Show difference" for one block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffState {
    /// The block is being uploaded and both sides decoded.
    Loading,
    /// Both texts are decoded.
    Ready(BlockTexts),
    /// The upload or a decode failed; the text is shown in the panel.
    Failed(String),
}

impl DiffState {
    pub fn summary(&self) -> String {
        self.summary_in(Origin::Cpu)
    }

    /// [`Self::summary`] naming the right-hand side as the comparison does: `CPU` or `upload`.
    pub fn summary_in(&self, origin: Origin) -> String {
        match self {
            DiffState::Loading => "loading the block…".into(),
            DiffState::Ready(t) => format!(
                "project {} lines, {} {} lines",
                t.project.lines().count(),
                origin.take_source(),
                t.cpu.lines().count()
            ),
            DiffState::Failed(why) => format!("failed: {why}"),
        }
    }
}

/// What happened to the block's source during a "Take from CPU" (the checkbox or the SCL refusal).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SourceUpdate {
    pub state: SourceState,
    pub detail: String,
    pub updated: bool,
    pub file: Option<String>,
    /// Other blocks of the same source updated together with the taken block.
    pub with: Vec<String>,
}

/// One name of a taken STL block that the merged source cannot bring back, with why.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Deserialize, serde::Serialize)]
pub struct CodeLeftName {
    #[serde(default)]
    pub old: String,
    #[serde(default)]
    pub positional: String,
    #[serde(default)]
    pub reason: String,
}

/// One comment or title of a taken STL block that is not carried into the merged source.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Deserialize, serde::Serialize)]
pub struct CodeLeftComment {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub reason: String,
}

/// What `M` on a taken STL FB/FC/OB offers before Enter: the backup's names,
/// comments and titles the merged source can carry, and what is left out and why.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Deserialize)]
pub struct CodeNamesList {
    #[serde(default)]
    pub block: String,
    #[serde(default)]
    pub backup: String,
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub names: usize,
    #[serde(default)]
    pub comments: usize,
    #[serde(default)]
    pub titles: usize,
    #[serde(default)]
    pub left_names: Vec<CodeLeftName>,
    #[serde(default)]
    pub left_comments: Vec<CodeLeftComment>,
    #[serde(default)]
    pub first_difference: Option<String>,
}

impl CodeNamesList {
    /// Whether the present block already has everything the backup holds.
    pub fn is_empty(&self) -> bool {
        self.names == 0 && self.comments == 0 && self.titles == 0
    }

    /// The summary line shared by the daemon, the window and the console.
    pub fn summary_line(&self) -> String {
        if self.is_empty() {
            return "nothing to bring back".into();
        }
        format!(
            "{} names, {} comments, {} titles come back",
            self.names, self.comments, self.titles
        )
    }
}

/// What "Take from CPU" produced, for the status line and the warnings that follow the write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreOutcome {
    pub block: String,
    /// The backup copy of the project before the write (the block itself for a block that
    /// already existed), for a manual rollback.
    pub backup: Option<String>,
    /// What the write did: copied, compiled from a merged DB source, or compiled from the CPU
    /// block.
    pub summary: String,
    /// Warnings of the confirmation and what the write found (members new from the CPU, time
    /// stamp conflicts after the write).
    pub warnings: Vec<String>,
    /// The source's state after the write, when the block has one.
    pub source: Option<SourceUpdate>,
    /// Set when the written structure took positional names (`STATn`).
    pub positional: Option<PositionalMark>,
    /// Rows rechecked after the take (the block and the blocks it can affect), replacing those
    /// rows in the window's report; `None` when the single-block recheck did not run.
    pub rechecked: Option<Vec<Block>>,
    /// Why the single-block recheck did not run; the window then repeats the full comparison.
    pub recheck_failure: Option<String>,
    /// Blocks the take's own time stamp check named to open and save.
    pub stamp_conflicts: Vec<String>,
    /// `(user, used)` of every stamp conflict when the check named both, so the recheck can
    /// keep only a conflict the take can have caused.
    pub stamp_pairs: Option<Vec<(String, String)>>,
    /// Why the time stamp check after the write did not run (`None` when it ran).
    pub stamp_failure: Option<String>,
}

/// One update of a "Take from CPU" run in the online-diff window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreState {
    /// The block is being uploaded, backed up, copied and synced; the text is the phase.
    Progress(String),
    /// The DB's startup values were merged before the confirmation, nothing written: the
    /// members that keep the project's initial value, those that take the CPU's, and the
    /// members of the written structure that get positional names.
    Preview {
        kept: usize,
        from_cpu: usize,
        positional: usize,
        /// The DB has no member list to keep startup values in: the write copies the block as
        /// without the checkbox, so the preview says so and the checkbox is not offered.
        copy: bool,
        /// The FB of an instance DB, when the source taken names one.
        instance_fb: Option<String>,
    },
    /// The project, sync folder and `.sclb` were written.
    Done(RestoreOutcome),
    /// The write failed; the project was left as it was (or rolled back).
    Failed(String),
    /// Naming a block with positional names: a phase of the run.
    NameProgress(String),
    /// Naming a block finished: what was proposed (or why not).
    Named(NameOutcome),
    /// The old-name list of a block taken with positional names, before
    /// anything is written; the window shows the lines, Space toggles them,
    /// Enter writes them and Esc changes nothing.
    NameList { list: TakeList },
    /// The merged-source offer of a taken STL FB/FC/OB: what comes back and
    /// what is left out, before anything is written; Enter writes it and
    /// Esc changes nothing.
    CodeList { list: CodeNamesList },
    /// Confirming the old-name list finished: the edit was written (and the
    /// sync file updated) or refused.
    NameWritten(NameWriteOutcome),
}

/// One member of a `take-names` list: the taken member path and the old
/// name the backup offers for it, sure or unsure (with the reason).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, Deserialize)]
pub struct TakeName {
    pub var: String,
    #[serde(default)]
    pub old: String,
    #[serde(default)]
    pub old_path: String,
    #[serde(rename = "type", default)]
    pub ty: String,
    #[serde(default)]
    pub size: usize,
    #[serde(default)]
    pub byte: usize,
    #[serde(default)]
    pub bit: u8,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub comment: Option<String>,
    #[serde(default)]
    pub left: bool,
    pub sure: bool,
    #[serde(default)]
    pub reason: Option<String>,
}

/// Another source or block edit that names a member by its positional path.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, Deserialize)]
pub struct TakeCaller {
    #[serde(default)]
    pub block: Option<String>,
    #[serde(default)]
    pub edit: Option<i64>,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub line: usize,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub text: String,
}

/// The list `sclbench take-names --json` returns, as the daemon reads it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default)]
pub struct TakeList {
    pub block: String,
    pub folder: String,
    pub backup: String,
    pub text_hash: String,
    pub sure: usize,
    pub unsure: usize,
    pub left: usize,
    pub members: Vec<TakeName>,
    pub callers: Vec<TakeCaller>,
    pub first_difference: Option<String>,
    pub reason: Option<String>,
    pub sync_only: bool,
}

/// The members the user confirmed in the name list, with the list's text hash.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TakeSelection {
    pub selected: Vec<String>,
    pub expect: String,
}

impl TakeList {
    /// Whether the list leaves nothing for the user to select.
    pub fn is_empty(&self) -> bool {
        self.members.is_empty() && !self.sync_only
    }

    /// The offer counts and the positional names the block has now. `left`
    /// is the current count before a write, not the forecast after the
    /// ticked rows are written; the window shows that forecast separately.
    pub fn counts_text(&self) -> String {
        format!(
            "{} sure, {} unsure, {} positional names now",
            self.sure, self.unsure, self.left
        )
    }

    /// The summary line shared by the daemon and the window on the list.
    pub fn summary_line(&self) -> String {
        format!("older layout: {}", self.counts_text())
    }
}

/// What writing the confirmed names did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameWriteOutcome {
    pub block: String,
    pub summary: String,
    pub warnings: Vec<String>,
    pub error: bool,
    /// Members still positional after the write, when known.
    pub left: Option<usize>,
    /// The backup kept with the mark, when known.
    pub backup: Option<String>,
    pub edit: Option<i64>,
    pub names_taken: usize,
    pub sync_file_updated: Option<bool>,
}

/// What a naming action on a positional block did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameOutcome {
    pub block: String,
    pub summary: String,
    pub warnings: Vec<String>,
    /// The model run failed, but the old-layout proposals (when any) are in.
    pub error: bool,
}

impl RestoreState {
    /// The confirmation line a merged DB's preview adds: what the write would keep.
    pub fn startup_line(kept: usize, from_cpu: usize) -> String {
        format!("startup values kept for {kept} members, {from_cpu} from the CPU")
    }

    /// The confirmation's lines for a DB's startup-values read: the warning first when nothing
    /// matches, then the counts. Two ways of matching nothing: the CPU's members are all new
    /// (it names them by position, the project through UDTs), or the CPU's DB lists no members
    /// at all. Then the structure is named from the instance FB when it is an instance DB
    /// (`FB114`), UDT only when it is a UDT-declared DB. With `copy` the write copies the
    /// block as without the checkbox, and the preview says so instead of the counts.
    pub fn startup_lines(kept: usize, from_cpu: usize) -> Vec<String> {
        Self::startup_lines_for(kept, from_cpu, None, false, Origin::Cpu)
    }

    /// [`Self::startup_lines`] with the instance DB's FB and whether the block will be copied
    /// without a merge.
    pub fn startup_lines_for(
        kept: usize,
        from_cpu: usize,
        instance_fb: Option<&str>,
        copy: bool,
        origin: Origin,
    ) -> Vec<String> {
        let word = origin.take_source();
        let structure = instance_fb.map_or_else(|| "a UDT".to_string(), str::to_string);
        if copy {
            return vec![format!(
                "the {word}'s DB lists no members of its own (its structure comes from {structure}): the block will be copied as without the checkbox, no startup values kept"
            )];
        }
        let mut out = Vec::new();
        if kept == 0 {
            out.push(if from_cpu > 0 {
                Self::NO_MEMBER_MATCHES.to_string()
            } else {
                format!(
                    "the {word}'s DB lists no members of its own (its structure comes from {structure}): the project's startup values are not kept"
                )
            });
        }
        out.push(Self::startup_line(kept, from_cpu));
        out
    }

    /// The warning that must come before such a line when nothing matches.
    pub const NO_MEMBER_MATCHES: &'static str =
        "no member matches the project: all values come from the CPU";
}

/// One update of a restore run: the project, the block and its state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreUpdate {
    pub project: String,
    pub block: String,
    pub state: RestoreState,
}

/// Whether the CPU is reachable and, if not, why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// The background run reads the CPU's blocks and compares them.
    Loading,
    /// The comparison finished.
    Connected(Report),
    /// The connection or COM call failed: a state of its own with the error text, never a
    /// silent spinner.
    NoConnection(String),
    /// The comparison did not run for another reason (sclbench missing, its answer unreadable).
    Failed(String),
}

impl State {
    pub fn connection_label(&self) -> &'static str {
        match self {
            State::Loading => "checking…",
            State::Connected(_) => "connected",
            State::NoConnection(_) => "no connection",
            State::Failed(_) => "error",
        }
    }

    pub fn message(&self) -> Option<&str> {
        match self {
            State::NoConnection(why) | State::Failed(why) => Some(why),
            State::Loading | State::Connected(_) => None,
        }
    }

    pub fn report(&self) -> Option<&Report> {
        match self {
            State::Connected(r) => Some(r),
            _ => None,
        }
    }

    /// The state for the end of a background run, in a few words (CPU comparison).
    pub fn summary(&self) -> String {
        self.summary_for(Origin::Cpu)
    }

    /// The same words with the sides named for `origin`.
    pub fn summary_for(&self, origin: Origin) -> String {
        match self {
            State::Loading => "checking the CPU…".into(),
            State::Connected(r) => r.summary_line(origin),
            State::NoConnection(why) => format!("no connection: {why}"),
            State::Failed(why) => format!("failed: {why}"),
        }
    }
}

/// Parses the JSON `sclbench online compare --json` writes.
pub fn parse(json: &str) -> Result<Report, String> {
    serde_json::from_str(json.trim()).map_err(|e| format!("sclbench online compare: its JSON: {e}"))
}

/// The state after `sclbench online compare --json` ran: exit 0 or 1 with a readable answer is
/// a comparison (1 says it found differences, not that the command failed); anything else is a
/// failure with sclbench's last line.
pub fn from_sclbench(code: Option<i32>, stdout: &str, stderr: &str) -> State {
    match code {
        Some(0 | 1) => match parse(stdout) {
            Ok(report) => State::Connected(report),
            Err(e) => {
                let line = stderr.lines().rev().find(|l| !l.trim().is_empty());
                State::Failed(match (code, line) {
                    (Some(code), Some(line)) => {
                        format!("sclbench online compare ended with {code}: {line}")
                    }
                    (_, Some(line)) => format!("{e} ({line})"),
                    (_, None) => e,
                })
            }
        },
        other => {
            let line = stderr
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("no message");
            let ended = match other {
                Some(code) => format!("ended with {code}"),
                None => "was stopped".into(),
            };
            State::Failed(format!("sclbench online compare {ended}: {line}"))
        }
    }
}

/// Admits a "Show difference" request: while a run is going on it waits in `pending` (the
/// newest request replaces an older waiting one) instead of failing; idle requests start now.
pub fn admit_diff<T>(busy: bool, pending: &mut Option<T>, ask: T) -> Option<T> {
    if busy {
        *pending = Some(ask);
        None
    } else {
        Some(ask)
    }
}

/// Takes the waiting "Show difference" request once nothing is running.
pub fn take_pending_diff<T>(busy: bool, pending: &mut Option<T>) -> Option<T> {
    if busy { None } else { pending.take() }
}

/// One row of row 3 Compare as the shared comparison window reads it: a block present only on
/// one side becomes "only STEP 7" or "only on disk"; an error stays in the list with its reason
/// (pressing Enter shows that reason instead of a diff).
pub fn compare_block(key: &str, outcome: &str, note: &str) -> Block {
    let lower = note.to_ascii_lowercase();
    let (verdict, cpu, offline) = match outcome {
        "agreed" | "from-source" => (
            Verdict::Equal,
            Some(Cpu::default()),
            Some(Offline::default()),
        ),
        "no-text" => (
            Verdict::NoText,
            Some(Cpu::default()),
            Some(Offline::default()),
        ),
        _ if lower.contains("deleted on disk") || lower.contains("new in step 7") => {
            (Verdict::OnlyCpu, Some(Cpu::default()), None)
        }
        _ if lower.contains("deleted in step 7") || lower.contains("new on disk") => {
            (Verdict::OnlyOffline, None, Some(Offline::default()))
        }
        _ => (
            Verdict::Differs,
            Some(Cpu::default()),
            Some(Offline::default()),
        ),
    };
    Block {
        block: key.to_string(),
        verdict,
        fields: Vec::new(),
        cpu,
        offline,
        step7: format!("{outcome}: {note}"),
        notes: Vec::new(),
        restore: RestoreHints::default(),
        source: SourceInfo::default(),
        positional: None,
    }
}

#[cfg(test)]
mod tests;
