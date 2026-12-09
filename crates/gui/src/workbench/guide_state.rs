//! What the guide holds while the window is open, beside the Workbench's own
//! state.

use crate::guide::save::PlcFiles;
use crate::guide::{JobKind, Mode, Shown, StepId};
use crate::workbench::job::{Ended, Job};
use gpui_kit::component::input::InputState;
use gpui_kit::*;
use std::path::PathBuf;

/// The line an Open button leaves beside itself.
pub struct OpenNote {
    pub button: &'static str,
    pub text: String,
    pub failed: bool,
}

/// What the guide holds while the window is open: the step shown, the
/// command going and the fields of the cards. Nothing of it is kept: the
/// steps themselves are read from the project file.
pub struct GuideState {
    pub mode: Mode,
    /// The step whose card is shown; `None` follows [`crate::guide::first_open`].
    pub selected: Option<StepId>,
    /// The Workbench was opened from a card: its top bar offers the way back.
    pub from_guide: bool,
    pub job: Option<Job>,
    /// How the last command of each card ended, shown on it until the next.
    pub ended: Vec<Ended>,
    pub io_file: Entity<InputState>,
    /// Step 2: where the IO table to fill is written, and the manuals to keep.
    pub template_out: Entity<InputState>,
    pub docs_file: Entity<InputState>,
    /// The documents the project keeps, read from `docs --json`; `None` until then.
    pub docs: Option<Vec<crate::guide::docs::Document>>,
    /// The table last written, for its Open button.
    pub template_made: Option<PathBuf>,
    /// Replacing an existing table was asked once: the click that follows
    /// confirms, as the Tag and Description the user filled in are lost.
    pub template_confirm: Option<PathBuf>,
    pub build_dir: Entity<InputState>,
    pub report_file: Entity<InputState>,
    /// The VM verification link of step 6 is open.
    pub advanced: bool,
    /// A line for the user that belongs to no card (a refusal to switch).
    pub message: Option<String>,
    /// What the last Open button showed instead of the file, or why it could not.
    pub opened: Option<OpenNote>,
    /// Which blocks step 3 lists.
    pub shown: Shown,
    /// What the build folder holds, read when step 6 shows it and after a
    /// build; `None` until then.
    pub built: Option<Result<(PathBuf, Vec<PlcFiles>), String>>,
    /// Step 4's form and counters.
    pub names: NamesCard,
    /// Step 5's batch to undo and its questions.
    pub review: ReviewCard,
    pub watch: Option<Task<()>>,
    pub tasks: Vec<Task<()>>,
    /// Enter in step 2's fields, kept for the life of the window.
    pub enter: Vec<Subscription>,
}

impl GuideState {
    pub fn new(mode: Mode, window: &mut Window, cx: &mut App) -> Self {
        let input = |placeholder: &str, window: &mut Window, cx: &mut App| {
            let placeholder = placeholder.to_owned();
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        GuideState {
            mode,
            selected: None,
            from_guide: false,
            job: None,
            ended: Vec::new(),
            template_out: input("where to write the IO table (.csv)", window, cx),
            docs_file: input(
                "manuals and descriptions as text, apart by ; (.txt, .md, .csv ...)",
                window,
                cx,
            ),
            docs: None,
            template_made: None,
            template_confirm: None,
            io_file: input("path of the IO list (.csv, .tsv, .txt, .sdf)", window, cx),
            build_dir: input("build folder", window, cx),
            report_file: input("report file (.html)", window, cx),
            advanced: false,
            message: None,
            opened: None,
            shown: Shown::NotYet,
            built: None,
            names: NamesCard::new(window, cx),
            review: ReviewCard::default(),
            watch: None,
            tasks: Vec::new(),
            enter: Vec::new(),
        }
    }

    /// How the last command of `kind` ended, if it has.
    pub fn ended_of(&self, kind: JobKind) -> Option<&Ended> {
        self.ended.iter().find(|e| e.kind == kind)
    }

    /// Keeps `end` as the last of its kind.
    pub fn put_ended(&mut self, end: Ended) {
        self.ended.retain(|e| e.kind != end.kind);
        self.ended.push(end);
    }
}

/// The path typed into `field`, `~/` read as the home folder; `None` when empty.
pub fn typed_path(field: &Entity<InputState>, cx: &App) -> Option<PathBuf> {
    let text = field.read(cx).value().trim().to_owned();
    if text.is_empty() {
        return None;
    }
    Some(crate::platform::expand_home(&text))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    Model,
    Agent,
}

/// A field of step 2 whose row runs the card's button on Enter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step2Row {
    Template,
    Io,
    Docs,
}

/// A connection test: going, or how it ended.
pub enum Test {
    Going,
    Ended(Result<String, String>),
}

pub struct NamesCard {
    pub way: Way,
    pub url: Entity<InputState>,
    pub model: Entity<InputState>,
    pub key: Entity<InputState>,
    pub language: Entity<InputState>,
    pub export: Entity<InputState>,
    /// A key file is there: the key field is empty and says so.
    pub key_saved: bool,
    pub test: Option<Test>,
    pub saved: Option<Result<String, String>>,
    /// Run naming asked once: the click that follows confirms.
    pub confirm: bool,
    /// Proposals waiting in the project file, as the last read found them,
    /// and how many were there when the step opened.
    pub waiting: Option<usize>,
    pub at_open: Option<usize>,
    pub copied: bool,
    pub poll: Option<Task<()>>,
    pub task: Option<Task<()>>,
}

impl NamesCard {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        let input = |placeholder: &str, masked: bool, window: &mut Window, cx: &mut App| {
            let placeholder = placeholder.to_owned();
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(placeholder)
                    .masked(masked)
            })
        };
        NamesCard {
            way: Way::Model,
            url: input("https://llm.example/v1", false, window, cx),
            model: input("provider/model", false, window, cx),
            key: input("API key", true, window, cx),
            language: input("English, German, ... (empty: as it is)", false, window, cx),
            export: input(
                "export folder (empty: beside the project file)",
                false,
                window,
                cx,
            ),
            key_saved: false,
            test: None,
            saved: None,
            confirm: false,
            waiting: None,
            at_open: None,
            copied: false,
            poll: None,
            task: None,
        }
    }

    /// The task poll is over: the step is not open any more.
    pub fn stop_poll(&mut self) {
        self.poll = None;
        self.at_open = None;
    }
}

/// What step 5 holds: the last batch of decisions that an undo takes back,
/// the question of Accept all, the question of the undo, and how the last
/// move ended.
#[derive(Default)]
pub struct ReviewCard {
    pub undo: Option<sclbench_db::Batch>,
    /// Accept all was asked once: the click that follows confirms.
    pub confirm: bool,
    /// Undo was asked once: the click that follows confirms, as it takes
    /// back decisions the user may have made elsewhere.
    pub undo_confirm: bool,
    pub busy: bool,
    /// The proposal count the summary was last read for on entering step 5.
    pub read_for: Option<usize>,
    pub message: Option<String>,
    /// `undo_last`: its own slot, so the summary's `read_undo` cannot drop it
    /// (that would leave `busy` set for good).
    pub task: Option<Task<()>>,
    /// The summary's re-read of the last batch; never holds an undo.
    pub read_task: Option<Task<()>>,
}
