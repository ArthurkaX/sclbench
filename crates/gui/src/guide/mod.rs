//! The guide: six steps from a STEP 7 project to sources for the user's own
//! STEP 7 (docs/DESIGN.md, "Guide (GUI)"). Each step's state is drawn from
//! what the project file and the window know at that moment, so reopening a
//! project resumes where the user was and nothing about the guide is kept.

pub mod agent;
pub mod docs;
pub mod evidence;
pub mod io;
pub mod model;
pub mod open;
pub mod review;
pub mod save;
pub mod state;

/// Which face of the window shows a project.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Guide,
    /// The views for experts: tree, block, summary, names, runs.
    Workbench,
}

/// The six steps, in order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StepId {
    Project,
    /// Everything known of the plant besides the code.
    Evidence,
    Reconstruction,
    Names,
    Review,
    Save,
}

impl StepId {
    pub const ALL: [StepId; 6] = [
        StepId::Project,
        StepId::Evidence,
        StepId::Reconstruction,
        StepId::Names,
        StepId::Review,
        StepId::Save,
    ];

    pub fn title(self) -> &'static str {
        match self {
            StepId::Project => "Project",
            StepId::Evidence => "Evidence",
            StepId::Reconstruction => "Reconstruction STL \u{2192} SCL",
            StepId::Names => "Names and comments",
            StepId::Review => "Review names",
            StepId::Save => "Save for STEP 7",
        }
    }
}

/// Where a step stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Standing {
    Done,
    NeedsYou,
    Running,
    /// It waits for an earlier step; the detail says which and why.
    Blocked,
}

/// A step as the list on the left shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Step {
    pub id: StepId,
    pub standing: Standing,
    /// One line: what is done, what is going, or what it waits for.
    pub detail: String,
}

/// The step a guide opens on: the first that needs the user or is going,
/// else the last.
pub fn first_open(steps: &[Step]) -> StepId {
    steps
        .iter()
        .find(|s| matches!(s.standing, Standing::NeedsYou | Standing::Running))
        .map_or(StepId::Save, |s| s.id)
}

use std::path::PathBuf;

/// Asked of the window around the Workbench.
pub enum ShellRequest {
    /// Back to the welcome screen, to open another project.
    Welcome,
    /// Open this path as the welcome screen would (a STEP 7 folder gets its
    /// project file first).
    Open(PathBuf),
    /// The folder `store` was made from changed since: a new project file made from it, where
    /// the user says (the welcome screen asks, beside `store`).
    MakeAgain { folder: PathBuf, store: PathBuf },
}

/// The blocks step 3 lists.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shown {
    /// SCL not reconstructed yet.
    NotYet,
    Scl,
    /// STL, LAD or FBD.
    Kept,
}

/// What the command does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum JobKind {
    /// `sclbench import --step7`: the project file from a STEP 7 folder.
    Import,
    /// `sclbench io import` of an IO list.
    Io,
    /// `sclbench io import` of a symbol table exported by STEP 7.
    Symbols,
    /// `sclbench hmi add`: a panel's backup or project.
    Panel,
    /// `sclbench hmi propose`: names from a kept panel's tags.
    PanelNames,
    /// `sclbench io template`: the IO table to fill.
    Template,
    /// `sclbench docs add`: manuals kept as documents.
    Docs,
    /// `sclbench build`.
    Build,
    /// `sclbench report`.
    Report,
    /// `sclbench export`: the folder of texts for the user's own agent.
    Export,
    /// `sclbench import --step7 DIR STORE --role offline`: the Merge view's offline project.
    OfflineImport,
    /// `sclbench merge build`.
    MergeBuild,
}

impl JobKind {
    /// The step to stay on once this command runs, when the user chose none:
    /// step 2 is done after its first file, and following [`first_open`] then
    /// would hide what the file gave and the fields for the next one.
    pub fn stays_on(self) -> Option<StepId> {
        match self {
            JobKind::Io
            | JobKind::Symbols
            | JobKind::Panel
            | JobKind::PanelNames
            | JobKind::Template
            | JobKind::Docs => Some(StepId::Evidence),
            JobKind::Import
            | JobKind::Build
            | JobKind::Report
            | JobKind::Export
            | JobKind::OfflineImport
            | JobKind::MergeBuild => None,
        }
    }
}
