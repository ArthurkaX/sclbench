//! What the guide holds while the window is open, beside the Workbench's own
//! state.

use crate::guide::save::PlcFiles;
use crate::guide::{JobKind, Mode, Shown, StepId};
use crate::workbench::job::{Ended, Job};
use crate::workbench::widgets::{field_text, input};
use gpui_kit::component::input::InputState;
use gpui_kit::*;
use sclbench_cli::project::verify::accept::Comparison;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What follows a build, told whether it ended well.
pub type AfterBuild = Box<dyn FnOnce(bool, &mut App)>;

/// The line an Open button leaves beside itself.
pub struct OpenNote {
    pub button: &'static str,
    pub text: String,
    pub failed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifyReport {
    pub passes: bool,
    pub code_equal: usize,
    pub code_total: usize,
    pub data_equal: usize,
    pub data_total: usize,
    pub missing: usize,
    pub extra: usize,
    pub differ: Vec<String>,
    pub missing_blocks: Vec<String>,
    pub extra_blocks: Vec<String>,
    pub stamp_conflicts: usize,
    pub stamps_open: Vec<String>,
}

impl VerifyReport {
    pub fn parse(text: &str) -> Result<Self, String> {
        let v: serde_json::Value =
            serde_json::from_str(text).map_err(|e| format!("invalid verify output: {e}"))?;
        let s = &v["summary"];
        let mut differ = Vec::new();
        let mut missing_blocks = Vec::new();
        let mut extra_blocks = Vec::new();
        if let Some(blocks) = v["blocks"].as_array() {
            for b in blocks {
                let name = b["block"].as_str().unwrap_or_default();
                let status = b["status"].as_str().unwrap_or_default();
                match status {
                    "equal" | "" => {}
                    "missing" => missing_blocks.push(name.to_owned()),
                    "extra" => extra_blocks.push(name.to_owned()),
                    _ => differ.push(name.to_owned()),
                }
            }
        }
        let stamps_open = v["stamps"]["open"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let stamp_conflicts = v["stamps"]["conflicts"]
            .as_array()
            .map_or(0, |arr| arr.len());
        Ok(Self {
            passes: v["passes"].as_bool().unwrap_or(false),
            code_equal: s["code_equal"].as_u64().unwrap_or(0) as usize,
            code_total: s["code_total"].as_u64().unwrap_or(0) as usize,
            data_equal: s["data_equal"].as_u64().unwrap_or(0) as usize,
            data_total: s["data_total"].as_u64().unwrap_or(0) as usize,
            missing: s["missing"].as_u64().unwrap_or(0) as usize,
            extra: s["extra"].as_u64().unwrap_or(0) as usize,
            differ,
            missing_blocks,
            extra_blocks,
            stamp_conflicts,
            stamps_open,
        })
    }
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
    pub symbols_file: Entity<InputState>,
    pub panel_file: Entity<InputState>,
    /// The table to fill takes only the addresses no list describes yet.
    pub template_missing: bool,
    pub evidence: EvidenceCard,
    /// The documents the project keeps, read from `docs --json`; `None` until then.
    pub docs: Option<Vec<crate::guide::docs::Document>>,
    /// The table last written, for its Open button.
    pub template_made: Option<PathBuf>,
    /// Replacing an existing table was asked once: the click that follows
    /// confirms, as the Tag and Description the user filled in are lost.
    pub template_confirm: Option<PathBuf>,
    pub build_dir: Entity<InputState>,
    pub report_file: Entity<InputState>,
    pub verify_project: Entity<InputState>,
    pub verify_folder: Entity<InputState>,
    pub verify_new_folder: Entity<InputState>,
    pub verify_running: bool,
    pub verify_result: Option<Result<VerifyReport, String>>,
    pub verify_task: Option<Task<()>>,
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
    /// What follows the build going on, told whether it ended well (step 6's write).
    pub after_build: Option<AfterBuild>,
    /// The failed blocks of the last write listed.
    pub write_failed_shown: bool,
    /// Step 6: write into a new copy even when the target rules found an open project there.
    pub write_new_copy: bool,
    /// Step 6: the block comparison opened by Compare, and its scroll and diff position.
    pub accept_open: Option<Comparison>,
    pub accept_reason: Entity<InputState>,
    pub accept_at: Option<usize>,
    pub accept_scroll: UniformListScrollHandle,
    /// The guide card's scroll, and the keep card inside it brought into view when it comes.
    pub guide_scroll: ScrollHandle,
    pub keep_anchor: ScrollAnchor,
    /// The keep card (confirmation, refusal or failure) last scrolled to.
    pub keep_scroll_seen: Option<String>,
    pub keep_scroll_pending: bool,
    pub accept_message: Option<String>,
    /// The message is an error (shown in the warning colour); a result is not.
    pub accept_message_error: bool,
    /// A withdrawn keep whose message is shown: Undo stores this decision again, with the state
    /// the block had in the written copy when it was withdrawn.
    pub withdrawn_keep: Option<sclbench_cli::project::edit::keep_original::WithdrawnKeep>,
    /// Step 6: the reason for keeping an original, typed in its confirmation.
    pub keep_reason: Entity<InputState>,
    /// Step 6: the stored keeps, read with the summary (`None` until then).
    pub kept_originals: Option<Result<Vec<sclbench_db::KeepDecision>, String>>,
    /// The keep run whose success was already counted into the views.
    pub keep_done_seen: Option<String>,
    /// The failure text was copied to the clipboard.
    pub keep_copied: bool,
    /// Step 6: a compare, accept or withdraw is reading the projects in the background.
    pub accept_busy: bool,
    pub accept_task: Option<Task<()>>,
    /// The build in the folder was started by "Write into STEP 7" (s7daemon writes it), not
    /// by Write sources: its manual steps are folded.
    pub built_for_write: bool,
    /// The folded manual steps opened.
    pub manual_shown: bool,
    pub watch: Option<Task<()>>,
    pub tasks: Vec<Task<()>>,
    /// Enter in step 2's fields, kept for the life of the window.
    pub enter: Vec<Subscription>,
    /// Step 1's line when the project was taken from SIMATIC Manager.
    pub from_manager: Option<String>,
    /// Step 1: the folder the project file was made from against the file, while it is open in
    /// the Manager; its list of blocks shown.
    pub drift: crate::sys::daemon::drift::DriftWatch,
    pub drift_listed: bool,
    pub drift_task: Option<Task<()>>,
    /// Step 6's rule 2: the project active in the Manager (not the original, not a copy this
    /// project file wrote) against the original the file keeps, while it is open and quiet.
    pub copy_drift: crate::sys::daemon::drift::DriftWatch,
    pub copy_folder: Option<String>,
    pub copy_task: Option<Task<()>>,
    /// The daemon's answers, observed for the comparison.
    pub daemon: Option<Subscription>,
    /// When the project file was written, as last seen at a daemon's answer: a run of the daemon
    /// on a sync folder linked to it records edits into it, and the summary is read again.
    pub store_written: Option<std::time::SystemTime>,
    /// A cheap metadata stamp of the written copy, as the last summary read it.
    pub copy_stamp: Option<CopyStamp>,
    /// The one walk of the copy's metadata going on for window focus, if any.
    pub copy_probe: Option<Task<()>>,
}

/// Closes the open comparison when its block is missing from the written copy now; whether it
/// closed.
pub(super) fn close_missing_comparison(open: &mut Option<Comparison>, missing: &[String]) -> bool {
    let Some(comparison) = open.as_ref() else {
        return false;
    };
    let block = sclbench_cli::project::verify::accept::normalize_block(&comparison.row.block);
    let missing_now = missing
        .iter()
        .any(|name| sclbench_cli::project::verify::accept::normalize_block(name) == block);
    if !missing_now {
        return false;
    }
    *open = None;
    true
}

/// A cheap stamp of the written copy: relative paths and file metadata, not file contents.
/// `None` means the copy could not be walked (gone or unreadable).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopyStamp(Option<Vec<CopyEntry>>);

#[derive(Clone, Debug, PartialEq, Eq)]
struct CopyEntry {
    path: String,
    dir: bool,
    len: u64,
    modified: Option<SystemTime>,
}

pub(super) fn copy_stamp(root: &Path) -> CopyStamp {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<CopyEntry>) -> std::io::Result<()> {
        let mut entries = std::fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let meta = std::fs::metadata(&path)?;
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .into_owned();
            let is_dir = meta.is_dir();
            out.push(CopyEntry {
                path: rel,
                dir: is_dir,
                len: meta.len(),
                modified: meta.modified().ok(),
            });
            if is_dir {
                walk(root, &path, out)?;
            }
        }
        Ok(())
    }
    let mut entries = Vec::new();
    let readable = std::fs::metadata(root).is_ok_and(|meta| meta.is_dir())
        && walk(root, root, &mut entries).is_ok();
    CopyStamp(readable.then_some(entries))
}

pub(super) fn copy_changed(seen: Option<&CopyStamp>, now: &CopyStamp) -> bool {
    seen != Some(now)
}

impl GuideState {
    pub fn new(mode: Mode, window: &mut Window, cx: &mut App) -> Self {
        let guide_scroll = ScrollHandle::new();
        let keep_anchor = ScrollAnchor::for_handle(guide_scroll.clone());
        GuideState {
            mode,
            selected: None,
            from_guide: false,
            job: None,
            ended: Vec::new(),
            template_out: input("where to write the IO table (.xlsx)", window, cx),
            docs_file: input(
                "manuals and descriptions as text, apart by ; (.txt, .md, .csv ...)",
                window,
                cx,
            ),
            symbols_file: input("path of the symbol table (.sdf, .asc)", window, cx),
            panel_file: input("path of the panel (.psb, .fwx, .hmi)", window, cx),
            template_missing: false,
            evidence: EvidenceCard::default(),
            docs: None,
            template_made: None,
            template_confirm: None,
            io_file: input("path of the IO list (.xlsx, .csv)", window, cx),
            build_dir: input("build folder", window, cx),
            report_file: input("report file (.html)", window, cx),
            verify_project: input("compiled STEP 7 project folder", window, cx),
            verify_folder: input("original folder id (if multiple)", window, cx),
            verify_new_folder: input("compiled folder id (if multiple)", window, cx),
            verify_running: false,
            verify_result: None,
            verify_task: None,
            advanced: false,
            message: None,
            opened: None,
            shown: Shown::NotYet,
            built: None,
            names: NamesCard::new(window, cx),
            review: ReviewCard::default(),
            after_build: None,
            write_failed_shown: false,
            write_new_copy: false,
            accept_open: None,
            accept_reason: input("reason (optional)", window, cx),
            accept_at: None,
            accept_scroll: UniformListScrollHandle::new(),
            guide_scroll,
            keep_anchor,
            keep_scroll_seen: None,
            keep_scroll_pending: false,
            accept_message: None,
            accept_message_error: false,
            withdrawn_keep: None,
            keep_reason: input("reason (optional)", window, cx),
            kept_originals: None,
            keep_done_seen: None,
            keep_copied: false,
            accept_busy: false,
            accept_task: None,
            built_for_write: false,
            manual_shown: false,
            watch: None,
            tasks: Vec::new(),
            enter: Vec::new(),
            from_manager: None,
            drift: Default::default(),
            drift_listed: false,
            drift_task: None,
            copy_drift: Default::default(),
            copy_folder: None,
            copy_task: None,
            daemon: None,
            store_written: None,
            copy_stamp: None,
            copy_probe: None,
        }
    }

    /// Replaces the step 6 message and drops any Undo that belonged to the old message.
    pub fn show_accept_message(&mut self, message: impl Into<String>, error: bool) {
        self.accept_message = Some(message.into());
        self.accept_message_error = error;
        self.withdrawn_keep = None;
    }

    /// Clears the step 6 message and the Undo that went with it.
    pub fn clear_accept_message(&mut self) {
        self.accept_message = None;
        self.accept_message_error = false;
        self.withdrawn_keep = None;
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
    let text = field_text(field, cx);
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

/// What step 2 holds of `sclbench evidence`: the last answer stays on the
/// card while a newer one is read.
#[derive(Default)]
pub struct EvidenceCard {
    pub last: Option<Result<crate::guide::evidence::Evidence, String>>,
    /// Counts the changes of the project file; `read_at` is the count the
    /// last answer was asked at.
    pub changes: u64,
    pub read_at: Option<u64>,
    pub task: Option<Task<()>>,
}

impl EvidenceCard {
    /// The project file changed: the next drawing of step 2 reads again.
    pub fn changed(&mut self) {
        self.changes += 1;
    }

    pub fn shown(&self) -> Option<&crate::guide::evidence::Evidence> {
        self.last.as_ref()?.as_ref().ok()
    }
}

/// The two lists `io import` reads, each with a section of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ListKind {
    Io,
    Symbols,
}

/// A field of step 2 whose row runs the card's button on Enter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step2Row {
    Template,
    List(ListKind),
    Panel,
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

/// How the steps in SIMATIC Manager show under the files written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::workbench) enum ManualSteps {
    /// Written by hand (Write sources) or with no s7daemon: they are what is left to do.
    Shown,
    /// s7daemon wrote the build into STEP 7: they would read as still to do, so they wait
    /// under a closed toggle.
    Folded,
    /// Folded, and opened by the user.
    Unfolded,
}

/// The steps in SIMATIC Manager under a build that s7daemon wrote (`by_daemon`) or not,
/// the toggle opened or not.
pub(in crate::workbench) fn manual_steps(by_daemon: bool, opened: bool) -> ManualSteps {
    match (by_daemon, opened) {
        (false, _) => ManualSteps::Shown,
        (true, false) => ManualSteps::Folded,
        (true, true) => ManualSteps::Unfolded,
    }
}

#[cfg(test)]
mod tests {
    use super::{ManualSteps, close_missing_comparison, manual_steps};
    use sclbench_cli::project::verify::accept::{self, BlockRow, Comparison};

    fn comparison(block: &str) -> Comparison {
        Comparison {
            row: BlockRow {
                folder: "00000001".into(),
                block: block.into(),
                lines: 1,
                state: accept::State::Accepted,
                changed: false,
                hash: "h".into(),
                detail: "differs code".into(),
                reason: None,
                by: None,
                at: None,
                original_hash: "o".into(),
                new_hash: "n".into(),
                hash_version: 1,
                fields: "code".into(),
                original_code: String::new(),
                new_code: String::new(),
            },
            lines: Vec::new(),
            diff_lines: 0,
        }
    }

    /// After s7daemon wrote the build the manual steps are folded until opened; by hand
    /// they are shown, whatever the toggle says.
    #[test]
    fn manual_steps_fold_after_a_write_by_the_daemon() {
        assert_eq!(manual_steps(false, false), ManualSteps::Shown);
        assert_eq!(manual_steps(false, true), ManualSteps::Shown);
        assert_eq!(manual_steps(true, false), ManualSteps::Folded);
        assert_eq!(manual_steps(true, true), ManualSteps::Unfolded);
    }

    #[test]
    fn a_missing_block_closes_its_open_comparison_only() {
        let mut open = Some(comparison("FC245"));
        assert!(!close_missing_comparison(&mut open, &["FC244".into()]));
        assert!(open.is_some());
        assert!(close_missing_comparison(&mut open, &["fc 245".into()]));
        assert!(open.is_none());
        assert!(!close_missing_comparison(&mut open, &["FC245".into()]));
        let mut other = Some(comparison("DB200"));
        assert!(!close_missing_comparison(&mut other, &["FC245".into()]));
        assert!(other.is_some());
    }

    #[test]
    fn the_copy_stamp_notices_changes_without_reading_contents() {
        use super::{copy_changed, copy_stamp};
        use std::fs;

        let root = std::env::temp_dir().join(format!("sclbench-copy-stamp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir = root.join("ombstx/offline/00000001");
        fs::create_dir_all(&dir).unwrap();
        let table = dir.join("BAUSTEIN.DBF");
        fs::write(&table, b"one").unwrap();
        let first = copy_stamp(&root);
        assert_eq!(first, copy_stamp(&root));
        assert!(copy_changed(None, &first));
        assert!(!copy_changed(Some(&first), &copy_stamp(&root)));

        fs::write(&table, b"one and more").unwrap();
        let second = copy_stamp(&root);
        assert!(copy_changed(Some(&first), &second));

        fs::remove_file(&table).unwrap();
        let third = copy_stamp(&root);
        assert!(copy_changed(Some(&second), &third));

        fs::remove_dir_all(&root).unwrap();
        let gone = copy_stamp(&root);
        assert!(copy_changed(Some(&third), &gone));
        assert_eq!(gone, copy_stamp(&root));
        let _ = fs::remove_dir_all(&root);
    }
}

pub fn verify_args(
    orig: &std::path::Path,
    new: &std::path::Path,
    folder: Option<&str>,
    new_folder: Option<&str>,
    record: Option<&std::path::Path>,
) -> Vec<String> {
    let mut args = vec![
        "verify".into(),
        orig.display().to_string(),
        new.display().to_string(),
        "--json".into(),
    ];
    if let Some(f) = folder.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--folder".into());
        args.push(f.into());
    }
    if let Some(f) = new_folder.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--new-folder".into());
        args.push(f.into());
    }
    if let Some(store) = record {
        args.push("--record".into());
        args.push(store.display().to_string());
    }
    args
}

#[cfg(test)]
mod verify_tests {
    use super::{VerifyReport, verify_args};
    use std::path::Path;

    #[::core::prelude::v1::test]
    fn verify_args_builds_command_with_optional_folders_and_record() {
        let orig = Path::new("/tmp/plant.sclb");
        let new = Path::new("/tmp/compiled");
        assert_eq!(
            verify_args(orig, new, None, None, Some(orig)),
            vec![
                "verify",
                "/tmp/plant.sclb",
                "/tmp/compiled",
                "--json",
                "--record",
                "/tmp/plant.sclb"
            ]
        );
        assert_eq!(
            verify_args(orig, new, Some(" 00000001 "), Some(""), None),
            vec![
                "verify",
                "/tmp/plant.sclb",
                "/tmp/compiled",
                "--json",
                "--folder",
                "00000001"
            ]
        );
        assert_eq!(
            verify_args(orig, new, Some("00000001"), Some("00000002"), Some(orig)),
            vec![
                "verify",
                "/tmp/plant.sclb",
                "/tmp/compiled",
                "--json",
                "--folder",
                "00000001",
                "--new-folder",
                "00000002",
                "--record",
                "/tmp/plant.sclb"
            ]
        );
    }

    #[::core::prelude::v1::test]
    fn parse_verify_json_extracts_counts_differs_and_stamps() {
        // Shape matches `crates/cli/src/project/equivalence.rs` (`fn json`)
        // and `crates/cli/src/project/stamps/mod.rs` (`Stamps::json`).
        let json = r#"{
            "orig_folder": "00000001",
            "new_folder": "00000001",
            "passes": false,
            "summary": {
                "code_equal": 8,
                "code_total": 10,
                "data_equal": 4,
                "data_total": 4,
                "missing": 1,
                "extra": 1
            },
            "blocks": [
                {"block": "OB1", "class": "code", "status": "equal", "differs": [], "notes": []},
                {"block": "FB5", "class": "code", "status": "differs", "differs": ["mc7"], "notes": []},
                {"block": "FC9", "class": "code", "status": "missing", "differs": [], "notes": []},
                {"block": "DB99", "class": "data", "status": "extra", "differs": [], "notes": []}
            ],
            "stamps": {
                "conflicts": [
                    {"user": "OB1"},
                    {"user": "FC10"}
                ],
                "open": ["FC10", "OB1"]
            }
        }"#;
        let report = VerifyReport::parse(json).unwrap();
        assert_eq!(
            report,
            VerifyReport {
                passes: false,
                code_equal: 8,
                code_total: 10,
                data_equal: 4,
                data_total: 4,
                missing: 1,
                extra: 1,
                differ: vec!["FB5".into()],
                missing_blocks: vec!["FC9".into()],
                extra_blocks: vec!["DB99".into()],
                stamp_conflicts: 2,
                stamps_open: vec!["FC10".into(), "OB1".into()],
            }
        );
    }
}
