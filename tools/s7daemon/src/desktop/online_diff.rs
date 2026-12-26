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
}

impl Status {
    pub fn key(self) -> &'static str {
        match self {
            Status::Equal => "equal",
            Status::Differs => "differs",
            Status::Values => "values",
            Status::OnlyCpu => "only_cpu",
            Status::OnlyOffline => "only_offline",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Status::Equal => "equal",
            Status::Differs => "differs",
            Status::Values => "values",
            Status::OnlyCpu => "only CPU",
            Status::OnlyOffline => "only offline",
        }
    }

    /// Whether "Differences only" shows the group without its own toggle: a DB's actual values
    /// are the plant running, hidden until "Show DB value differences" asks for them.
    pub fn is_difference(self) -> bool {
        matches!(
            self,
            Status::Differs | Status::OnlyCpu | Status::OnlyOffline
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
    /// The instance DB's FB, when the project's DB text names one.
    pub instance_fb: Option<String>,
    /// That FB differs from the CPU (or is missing from the comparison).
    pub fb_differs: bool,
    /// The project's block text says `KNOW_HOW_PROTECT`.
    pub know_how_protect: bool,
    /// Members the written DB structure will give positional names (`STATn`):
    /// the CPU's layout is not in the project (the preview's count).
    pub positional: usize,
    /// A marked code block whose backup holds these `(names, comments)` that
    /// `M` brings back.
    pub code_positional: Option<(usize, usize)>,
    /// The warnings of the confirmation, in the order they are shown.
    pub warnings: Vec<String>,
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
    /// Comments and titles lost on a taken code block, which `M` can bring back.
    pub comments: usize,
    /// Set for a taken STL FB/FC/OB whose backup has a declaration text; the
    /// `members` and `comments` counts are what `M` can still bring back.
    pub code: bool,
}

impl PositionalMark {
    fn backup_word(origin: Origin) -> &'static str {
        match origin {
            Origin::Upload => "the upload backup",
            _ => "the backup",
        }
    }

    /// The details row of the mark: its value and its note. A code block's mark
    /// counts the names and comments its backup holds; a DB's mark counts the
    /// positional members its layout left.
    pub fn field_in(&self, origin: Origin) -> (String, String) {
        if self.code {
            (
                format!(
                    "{} names and {} comments are in {}",
                    self.members,
                    self.comments,
                    Self::backup_word(origin)
                ),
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
    pub fn short_in(&self, origin: Origin) -> String {
        if self.code {
            format!(
                "positional names: {} names, {} comments",
                self.members, self.comments
            )
        } else {
            format!("positional names: {}", self.field_in(origin).0)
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

impl Block {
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
}

impl Summary {
    pub fn total(self) -> usize {
        self.equal + self.differs + self.values + self.only_cpu + self.only_offline
    }

    /// The one-line summary for a balloon or the run's report (CPU comparison).
    pub fn line(self) -> String {
        self.line_in(Origin::Cpu)
    }

    /// The same line with the sides named for `origin`: the upload comparison says `only
    /// upload`, not `only CPU`.
    pub fn line_in(self, origin: Origin) -> String {
        format!(
            "{} blocks: equal {}, differs {}, values {}, {} {}, {} {}",
            self.total(),
            self.equal,
            self.differs,
            self.values,
            origin.only_right(),
            self.only_cpu,
            origin.only_left(),
            self.only_offline
        )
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
                let mut note = format!("upload {}", upload.name);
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
            (Origin::Upload, Some(upload)) => format!("upload {}", upload.name),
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
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
      "listed": "2026-12-15 20:00:00",
      "cpu_project": "C:\\S7\\plant",
      "program": "C:\\S7\\plant\\S7Prog",
      "module_state": "256",
      "counts": {"equal": 1, "time_only": 1, "differs": 1, "values": 1, "only_cpu": 1, "only_offline": 1},
      "stale_offline_columns": [],
      "blocks": [
        {"block":"DB1","verdict":"equal","fields":[],
         "cpu":{"modified":"2026-12-10 12:15:28","size":44,"language":"DB"},
         "offline":{"modified":"2026-12-10 12:15:28","size":44},"step7":"equal"},
        {"block":"FC1","verdict":"time_only","fields":[],
         "cpu":{"modified":"2026-12-10 12:15:28","size":44,"language":"STL"},
         "offline":{"modified":"2026-12-10 12:17:03","size":44},"step7":"same code, time stamps differ"},
        {"block":"FB2","verdict":"differs","fields":["code_time","size","step7"],
         "cpu":{"modified":"2026-12-10 12:15:28","size":38,"language":"STL"},
         "offline":{"modified":"2026-12-10 12:17:03","size":40},"step7":"differs"},
        {"block":"DB5","verdict":"values","fields":[],
         "cpu":{"modified":"2026-12-10 12:15:28","size":512,"language":"DB"},
         "offline":{"modified":"2026-12-10 12:17:03","size":512},"step7":"differs"},
        {"block":"FC3","verdict":"only_cpu","fields":[],
         "cpu":{"modified":"2026-12-10 12:15:28","size":44,"language":"STL"},
         "offline":null,"step7":"no offline block"},
        {"block":"FC4","verdict":"only_offline","fields":[],
         "cpu":null,"offline":{"modified":"2026-12-10 12:17:03","size":46},"step7":"no CPU block"}
      ]
    }"#;

    #[test]
    fn parses_the_compare_answer_and_counts_five_groups() {
        let r = parse(SAMPLE).unwrap();
        assert_eq!(r.blocks.len(), 6);
        assert_eq!(r.listed.as_deref(), Some("2026-12-15 20:00:00"));
        assert_eq!(
            r.summary(),
            Summary {
                equal: 2,
                differs: 1,
                values: 1,
                only_cpu: 1,
                only_offline: 1
            }
        );
        assert_eq!(
            r.summary().line(),
            "6 blocks: equal 2, differs 1, values 1, only CPU 1, only offline 1"
        );
        assert_eq!(
            r.summary().line_in(Origin::Upload),
            "6 blocks: equal 2, differs 1, values 1, only upload 1, only offline 1"
        );
        assert_eq!(
            State::Connected(parse(SAMPLE).unwrap()).summary_for(Origin::Upload),
            "6 blocks: equal 2, differs 1, values 1, only upload 1, only offline 1"
        );
        // the DB's actual values need their own toggle under "Differences only"
        assert_eq!(r.visible(true), [2, 4, 5]);
        assert_eq!(r.visible_with(true, true, false, true), [2, 3, 4, 5]);
        assert_eq!(r.visible(false), [0, 1, 2, 3, 4, 5]);
        let b = &r.blocks[2];
        assert_eq!(b.status(), Status::Differs);
        assert_eq!(b.status_label(), "differs (code_time, size, step7)");
        assert_eq!(b.difference_text(), "code time, size, STEP 7 compare");
        assert_eq!(b.cpu.as_ref().unwrap().size, Some(38));
        assert_eq!(b.offline.as_ref().unwrap().size, Some(40));
        assert_eq!(
            b.cpu.as_ref().unwrap().modified.as_deref(),
            Some("2026-12-10 12:15:28")
        );
        assert_eq!(r.blocks[0].status_label(), "equal");
        assert_eq!(r.blocks[1].status_label(), "same code, time stamps differ");
        assert_eq!(r.blocks[3].status(), Status::Values);
        assert_eq!(r.blocks[3].status_label(), "DB actual values differ");
        assert_eq!(
            r.blocks[3].difference_text(),
            "DB actual values differ (the size is the same)"
        );
        assert!(!r.blocks[3].is_difference());
        assert_eq!(r.blocks[4].status_label(), "only in CPU");
        assert_eq!(r.blocks[5].status_label(), "only offline (not loaded)");
        assert_eq!(
            r.blocks[4].cpu.as_ref().unwrap().language.as_deref(),
            Some("STL")
        );
        assert!(r.blocks[4].offline.is_none());
    }

    #[test]
    fn a_positional_block_stays_under_differences_only_and_search_narrows_names() {
        let mut r = parse(SAMPLE).unwrap();
        r.blocks[0].positional = Some(PositionalMark {
            members: 3,
            backup: None,
            comments: 0,
            code: false,
        });
        assert_eq!(r.visible(true), [0, 2, 4, 5]);
        assert_eq!(r.summary().equal, 2);
        assert_eq!(r.summary().differs, 1);
        assert_eq!(r.visible_with_search(true, true, false, false, "dB"), [0]);
        assert_eq!(r.visible_with_search(true, true, false, true, "db"), [0, 3]);
        assert_eq!(
            r.visible_with_search(false, true, false, false, "fc"),
            [1, 4, 5]
        );
        assert_eq!(r.visible_with_search(true, true, false, false, "FC4"), [5]);
    }

    #[test]
    fn upload_note_names_the_upload_date_only_when_checked() {
        let mut r = parse(SAMPLE).unwrap();
        assert_eq!(r.upload_note(), None);
        r.upload = Some(Box::new(UploadCheck {
            at: "upl folder 00000001".into(),
            blocks: 4,
            oldest: Some("2015-01-16 01:01:37".into()),
            newest: Some("2024-05-18 23:59:59".into()),
            checked: 3,
            layout_differs: 1,
            unchecked: 1,
            unchecked_missing: 1,
            unchecked_newer: 0,
        }));
        assert_eq!(
            r.upload_note().as_deref(),
            Some("layout checked against upload (2024-05-18)")
        );
        r.upload.as_mut().unwrap().checked = 0;
        assert_eq!(r.upload_note(), None);
    }

    #[test]
    fn field_and_status_words() {
        let table = [
            (Field::CodeTime, "code_time", "code time"),
            (Field::Size, "size", "size"),
            (Field::Step7, "step7", "STEP 7 compare"),
            (Field::Layout, "layout", "layout (upload)"),
        ];
        for (f, key, label) in table {
            assert_eq!((f.key(), f.label()), (key, label));
        }
        for (v, s, difference, values) in [
            (Verdict::Equal, Status::Equal, false, false),
            (Verdict::ValuesOnly, Status::Values, false, true),
            (Verdict::Values, Status::Values, false, true),
            (Verdict::TimeOnly, Status::Equal, false, false),
            (Verdict::Differs, Status::Differs, true, false),
            (Verdict::OnlyCpu, Status::OnlyCpu, true, false),
            (Verdict::OnlyOffline, Status::OnlyOffline, true, false),
        ] {
            let block = Block {
                block: "DB1".into(),
                verdict: v,
                fields: vec![],
                cpu: None,
                offline: None,
                step7: String::new(),
                notes: Vec::new(),
                restore: RestoreHints::default(),
                source: SourceInfo::default(),
                positional: None,
            };
            assert_eq!((v.status(), v.is_difference()), (s, difference));
            assert_eq!(block.is_values(), values, "{v:?}");
        }
    }

    #[test]
    fn time_only_blocks_count_equal_until_time_is_counted() {
        let r = parse(SAMPLE).unwrap();
        let time_only = &r.blocks[1];
        assert!(time_only.is_time_only());
        assert_eq!(time_only.status(), Status::Equal);
        assert_eq!(time_only.status_when(false), Status::Differs);
        assert_eq!(time_only.status_label_when(false), "differs (time only)");
        assert_eq!(time_only.status_detail_when(false), "time only");
        assert_eq!(time_only.difference_text_when(false), "time only");
        assert_eq!(time_only.difference_sides_when(true), None);
        assert_eq!(time_only.difference_sides_when(false), Some(true));
        assert_eq!(
            r.summary_when(false),
            Summary {
                equal: 1,
                differs: 2,
                values: 1,
                only_cpu: 1,
                only_offline: 1,
            }
        );
        assert_eq!(r.visible_when(true, false), [1, 2, 4, 5]);
        assert_eq!(r.visible_when(false, false), [0, 1, 2, 3, 4, 5]);

        // `online compare --json` reports a block whose code time alone differs as `differs`
        // with only `code_time` in `fields` (no STEP 7 compare, or compare equal after a
        // compile). It is the same time-only case.
        let mut code_time = r.blocks[2].clone();
        code_time.verdict = Verdict::Differs;
        code_time.fields = vec![Field::CodeTime];
        assert!(code_time.is_time_only());
        assert_eq!(code_time.status_when(true), Status::Equal);
        assert_eq!(code_time.status_when(false), Status::Differs);
        assert_eq!(code_time.status_label_when(false), "differs (time only)");
        assert_eq!(
            code_time.status_label_when(true),
            "same code, time stamps differ"
        );
        assert_eq!(code_time.difference_sides_when(true), None);
        assert_eq!(code_time.difference_sides_when(false), Some(true));
        assert_eq!(
            code_time.status_detail_when(true),
            "same code, time stamps differ"
        );
        assert_eq!(
            code_time.difference_text_when(true),
            "same code, time stamps differ"
        );
        code_time.fields = vec![Field::CodeTime, Field::Step7];
        assert!(!code_time.is_time_only());
        assert_eq!(code_time.status_when(true), Status::Differs);
    }

    #[test]
    fn states_distinguish_no_connection_and_failures() {
        let ok = from_sclbench(Some(0), SAMPLE, "");
        assert!(matches!(ok, State::Connected(_)));
        assert_eq!(ok.connection_label(), "connected");
        // exit 1 with the JSON is a comparison with differences, not a failed command
        let differs = from_sclbench(Some(1), SAMPLE, "");
        assert!(matches!(differs, State::Connected(_)));
        // exit 1 without JSON is a failure and names sclbench's last line
        let failed = from_sclbench(Some(1), "", "sclbench: no project at C:\\x\n");
        assert_eq!(
            failed,
            State::Failed(
                "sclbench online compare ended with 1: sclbench: no project at C:\\x".into()
            )
        );
        assert!(failed.summary().starts_with("failed: "));
        let stopped = from_sclbench(None, "", "killed");
        assert_eq!(
            stopped,
            State::Failed("sclbench online compare was stopped: killed".into())
        );
        let bad = from_sclbench(Some(0), "not json", "stderr line");
        assert!(matches!(bad, State::Failed(_)));
        let no = State::NoConnection("Connection to the module failed (0x80004005)".into());
        assert_eq!(no.connection_label(), "no connection");
        assert_eq!(
            no.message(),
            Some("Connection to the module failed (0x80004005)")
        );
        assert_eq!(
            no.summary(),
            "no connection: Connection to the module failed (0x80004005)"
        );
        assert_eq!(State::Loading.connection_label(), "checking…");
        assert_eq!(State::Loading.message(), None);
        assert!(parse("{").is_err());
    }
    #[test]
    fn differing_db_values_and_only_cpu_blocks_have_a_difference_to_show() {
        let table = [
            (Verdict::Equal, None),
            (Verdict::ValuesOnly, None),
            (Verdict::Values, Some(true)),
            (Verdict::TimeOnly, None),
            (Verdict::Differs, Some(true)),
            (Verdict::OnlyCpu, Some(false)),
            (Verdict::OnlyOffline, None),
        ];
        for (verdict, want) in table {
            let block = Block {
                block: "FC1".into(),
                verdict,
                fields: vec![],
                cpu: None,
                offline: None,
                step7: String::new(),
                notes: Vec::new(),
                restore: RestoreHints::default(),
                source: SourceInfo::default(),
                positional: None,
            };
            assert_eq!(block.difference_sides(), want, "{verdict:?}");
        }
    }

    #[test]
    fn take_list_counts_separate_positional_names_from_left_after_ticks() {
        let list = TakeList {
            sure: 32,
            unsure: 4,
            left: 46,
            ..TakeList::default()
        };
        assert_eq!(
            list.counts_text(),
            "32 sure, 4 unsure, 46 positional names now"
        );
        assert_eq!(
            list.summary_line(),
            "older layout: 32 sure, 4 unsure, 46 positional names now"
        );
        assert!(!list.summary_line().contains("46 left"));
    }

    #[test]
    fn diff_state_summary_counts_lines() {
        let ready = DiffState::Ready(BlockTexts {
            project: "A\nB\n".into(),
            cpu: "A\nC\n".into(),
            initial_values_missing: false,
            names_from_offline: false,
            names_interface_differs: false,
        });
        assert_eq!(ready.summary(), "project 2 lines, CPU 2 lines");
        assert_eq!(
            ready.summary_in(Origin::Upload),
            "project 2 lines, upload 2 lines"
        );
        assert_eq!(
            DiffState::Failed("no connection".into()).summary(),
            "failed: no connection"
        );
    }

    #[test]
    fn origin_names_both_comparison_sources() {
        let connected = State::Connected(Report {
            listed: None,
            cpu_project: None,
            program: None,
            module_state: None,
            counts: Default::default(),
            stale_offline_columns: Vec::new(),
            upload: None,
            upload_compared: None,
            blocks: Vec::new(),
        });
        assert_eq!(Origin::Cpu.title(), "Compare with CPU");
        assert_eq!(Origin::Step7.title(), "Compare STEP 7 and disk");
        assert_eq!(Origin::Step7.left(), "Disk");
        assert_eq!(Origin::Step7.right(), "STEP 7");
        assert_eq!(Origin::Step7.only_left(), "only disk");
        assert_eq!(Origin::Step7.only_right(), "only STEP 7");
        assert_eq!(Origin::Step7.state_label(&State::Loading), "comparing…");
        assert_eq!(Origin::Step7.state_label(&connected), "compared");
        assert_eq!(Origin::Cpu.state_label(&connected), "connected");
        assert_eq!(Origin::Cpu.status_label(Status::OnlyCpu), "only CPU");
        assert_eq!(
            Origin::Cpu.status_label(Status::OnlyOffline),
            "only offline"
        );
        assert_eq!(
            Origin::Step7.status_label(Status::OnlyCpu),
            "only in STEP 7"
        );
        assert_eq!(
            Origin::Step7.status_label(Status::OnlyOffline),
            "only on disk"
        );
        assert_eq!(Origin::Upload.title(), "Compare with upload");
        assert_eq!(Origin::Upload.left(), "Offline project");
        assert_eq!(Origin::Upload.right(), "Upload");
        assert_eq!(Origin::Upload.only_left(), "only offline");
        assert_eq!(Origin::Upload.only_right(), "only upload");
        assert_eq!(
            Origin::Upload.loading_list(),
            "Reading the upload's blocks…"
        );
        assert_eq!(Origin::Upload.state_label(&State::Loading), "comparing…");
        assert_eq!(Origin::Upload.state_label(&connected), "compared");
        assert_eq!(
            Origin::Upload.state_label(&State::Failed("x".into())),
            "error"
        );
        assert_eq!(
            Origin::Upload.status_label(Status::OnlyCpu),
            "only in upload"
        );
        assert_eq!(
            Origin::Upload.status_label(Status::OnlyOffline),
            "only offline (not loaded)"
        );
        assert_eq!(Origin::Upload.take_source(), "upload");
        assert_eq!(Origin::Cpu.take_source(), "CPU");
        assert!(Origin::Upload.is_upload() && !Origin::Cpu.is_upload());
    }

    #[test]
    fn reconcile_fields_have_keys_and_words_per_origin() {
        assert_eq!(Field::from_reconcile("MC5CODE"), Some(Field::Code));
        assert_eq!(Field::from_reconcile("SSBPART"), Some(Field::Interface));
        assert_eq!(Field::from_reconcile("LOCDATALEN"), Some(Field::LocalData));
        assert_eq!(Field::from_reconcile("SUBBLOCK"), Some(Field::Subblock));
        assert_eq!(Field::from_reconcile("LAYOUT"), Some(Field::Layout));
        assert_eq!(Field::from_reconcile("VALUES"), Some(Field::Values));
        assert_eq!(Field::from_reconcile("SOMETHING"), None);
        assert_eq!(
            [
                Field::Code,
                Field::Interface,
                Field::LocalData,
                Field::Values,
                Field::Subblock
            ]
            .map(|f| (f.key(), f.label())),
            [
                ("code", "code"),
                ("interface", "interface"),
                ("local_data", "local data"),
                ("values", "values"),
                ("subblock", "subblock"),
            ]
        );
        assert_eq!(Field::Layout.label(), "layout (upload)");
        assert_eq!(Field::Layout.label_in(Origin::Cpu), "layout (upload)");
        assert_eq!(Field::Layout.label_in(Origin::Upload), "layout");
    }

    #[test]
    fn upload_blocks_keep_their_reconcile_notes_and_words() {
        let block = Block {
            block: "FB7".into(),
            verdict: Verdict::Differs,
            fields: vec![Field::Code, Field::Layout],
            cpu: Some(Cpu::default()),
            offline: Some(Offline::default()),
            step7: String::new(),
            notes: vec!["info differs".into()],
            restore: RestoreHints::default(),
            source: SourceInfo::default(),
            positional: Some(PositionalMark {
                members: 4,
                backup: None,
                comments: 0,
                code: false,
            }),
        };
        assert_eq!(
            block.status_label_when_in(Origin::Upload, false),
            "differs (code, layout)"
        );
        assert_eq!(
            block.difference_text_when_in(Origin::Upload, false),
            "code, layout"
        );
        assert_eq!(
            block.status_label_when_in(Origin::Cpu, false),
            "differs (code, layout)"
        );
        let only = Block {
            block: "FC9".into(),
            verdict: Verdict::OnlyCpu,
            fields: vec![],
            cpu: Some(Cpu::default()),
            offline: None,
            step7: String::new(),
            notes: vec![],
            restore: RestoreHints::default(),
            source: SourceInfo::default(),
            positional: None,
        };
        assert_eq!(
            only.status_label_when_in(Origin::Upload, false),
            "only in upload"
        );
        assert_eq!(
            only.difference_text_when_in(Origin::Upload, false),
            "only in upload"
        );
        assert_eq!(only.status_label(), "only in CPU");
        assert_eq!(
            PositionalMark {
                members: 4,
                backup: None,
                comments: 0,
                code: false,
            }
            .line_in(Origin::Upload),
            "positional names: 4 members (STATn): the upload layout is not in the project"
        );
        assert_eq!(
            PositionalMark {
                members: 4,
                backup: None,
                comments: 0,
                code: false,
            }
            .line(),
            "positional names: 4 members (STATn): the CPU layout is not in the project"
        );
        assert_eq!(
            PositionalMark {
                members: 3,
                backup: None,
                comments: 2,
                code: true,
            }
            .line(),
            "positional names: 3 names and 2 comments are in the backup; M brings them back"
        );
        assert_eq!(
            PositionalMark {
                members: 3,
                backup: None,
                comments: 2,
                code: true,
            }
            .line_in(Origin::Upload),
            "positional names: 3 names and 2 comments are in the upload backup; M brings them back"
        );
        let code = PositionalMark {
            members: 3,
            backup: None,
            comments: 2,
            code: true,
        };
        assert_eq!(
            code.field_in(Origin::Cpu),
            (
                "3 names and 2 comments are in the backup".to_owned(),
                "M brings them back".to_owned()
            )
        );
        let db = PositionalMark {
            members: 4,
            backup: None,
            comments: 0,
            code: false,
        };
        assert_eq!(
            db.field_in(Origin::Upload),
            (
                "4 members (STATn)".to_owned(),
                "the upload layout is not in the project".to_owned()
            )
        );
    }

    #[test]
    fn report_names_the_upload_and_counts_udts_apart() {
        let mut r = Report {
            listed: None,
            cpu_project: None,
            program: None,
            module_state: None,
            counts: Default::default(),
            stale_offline_columns: Vec::new(),
            upload: None,
            upload_compared: Some(Box::new(UploadCompared {
                name: "upl_PLC1".into(),
                path: r"C:\S7\upl_PLC1".into(),
                folder: "00000002".into(),
                project_path: r"C:\S7\plant".into(),
                project_program: "S7 Program".into(),
                project_parent: "CPU 1".into(),
                program: "S7 Program".into(),
                parent: "CPU 1".into(),
                oldest: None,
                newest: None,
                udt_only_offline: 3,
            })),
            blocks: Vec::new(),
        };
        assert_eq!(
            r.header_note(Origin::Upload).as_deref(),
            Some("upload upl_PLC1 · 3 UDTs only offline (not a difference)")
        );
        assert_eq!(r.header_note(Origin::Cpu), None);
        assert_eq!(r.right_label(Origin::Upload), "upload upl_PLC1");
        assert_eq!(r.right_label(Origin::Cpu), "CPU");
        r.upload_compared.as_mut().unwrap().udt_only_offline = 1;
        assert!(
            r.header_note(Origin::Upload)
                .unwrap()
                .contains("1 UDT only offline")
        );
        r.upload_compared.as_mut().unwrap().udt_only_offline = 0;
        assert_eq!(
            r.header_note(Origin::Upload).as_deref(),
            Some("upload upl_PLC1")
        );
        r.upload_compared = None;
        assert_eq!(r.header_note(Origin::Upload), None);
        assert_eq!(r.right_label(Origin::Upload), "Upload");
    }

    #[test]
    fn compare_rows_become_countable_and_diffable_window_rows() {
        assert_eq!(
            compare_block("FC1", "agreed", "disk and STEP 7 alike").verdict,
            Verdict::Equal
        );
        let diff = compare_block("FC2", "disk", "changed on disk");
        assert_eq!(diff.verdict, Verdict::Differs);
        assert_eq!(diff.step7, "disk: changed on disk");
        let only_step7 = compare_block("FC3", "step7", "deleted on disk");
        assert_eq!(only_step7.verdict, Verdict::OnlyCpu);
        assert!(only_step7.cpu.is_some() && only_step7.offline.is_none());
        let only_disk = compare_block("FC4", "disk", "new on disk");
        assert_eq!(only_disk.verdict, Verdict::OnlyOffline);
        assert!(only_disk.offline.is_some() && only_disk.cpu.is_none());
    }
}
