//! The Merge view's model: the store's merge of its offline project with the
//! upload ([`sclbench_cli::project::merge::view`]) grouped by class, the
//! buttons each block takes, the conflicts and why `merge build` refuses.
//! The rules are the command line's own (`allowed_choices`,
//! `Resolved::is_blocking`); this module only arranges them for the window,
//! which draws them in `panels::merge`.

use crate::workbench::job::Job;
use gpui_kit::component::input::EditorState;
use gpui_kit::{Entity, Task};
use sclbench_cli::project::merge::{
    Resolved, allowed_choices,
    view::{BlockState, MergeView, SideFacts},
};
use sclbench_cli::project::reconcile::Kind;
use sclbench_db::MergeChoice;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The classes in the order the view lists them: the ones a decision is
/// asked for first, the safe defaults last (as `merge report` orders them).
pub(super) const ORDER: [Kind; 9] = [
    Kind::InterfaceEqual,
    Kind::CodeDiffers,
    Kind::DbLayout,
    Kind::OnlyUpload,
    Kind::DbValues,
    Kind::OnlyOffline,
    Kind::UdtOffline,
    Kind::CodeEqual,
    Kind::DbEqual,
];

/// The panel's state in the window.
pub(crate) struct MergeState {
    /// The merge as last read; kept on screen while it is read again.
    pub(super) view: Option<Arc<MergeView>>,
    pub(super) loading: bool,
    /// Why the last read or change failed (a refused `merge set` says why).
    pub(super) error: Option<String>,
    /// The block whose STL is shown.
    pub(super) selected: Option<String>,
    /// The classes opened by a click, and those closed by one.
    pub(super) toggled: BTreeSet<Kind>,
    /// The change being written, as a line.
    pub(super) busy: Option<String>,
    /// How the last build or report ended.
    pub(super) message: Option<String>,
    /// The folder the last build wrote, to open.
    pub(super) built: Option<PathBuf>,
    /// `merge build` or `import --role offline` while it runs.
    pub(super) job: Option<Job>,
    pub(super) offline_text: Entity<EditorState>,
    pub(super) upload_text: Entity<EditorState>,
    pub(super) task: Option<Task<()>>,
    pub(super) watch: Option<Task<()>>,
}

/// One class and its blocks (indices into [`MergeView::blocks`]).
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Group {
    pub(super) kind: Kind,
    pub(super) rows: Vec<usize>,
}

/// The blocks grouped by class in [`ORDER`]; empty classes left out.
pub(super) fn groups(view: &MergeView) -> Vec<Group> {
    ORDER
        .iter()
        .map(|&kind| Group {
            kind,
            rows: (view.blocks.iter().enumerate())
                .filter(|(_, b)| b.kind == kind)
                .map(|(ix, _)| ix)
                .collect(),
        })
        .filter(|g| !g.rows.is_empty())
        .collect()
}

/// Whether a class is open: the equal ones (hundreds of rows, nothing to
/// decide) start closed, a click turns either way.
pub(super) fn is_open(kind: Kind, toggled: &BTreeSet<Kind>) -> bool {
    let at_first = !matches!(kind, Kind::CodeEqual | Kind::DbEqual);
    at_first != toggled.contains(&kind)
}

/// A button of a block's row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Take(MergeChoice),
    /// `merge unset`: back to the class default, or undecided.
    Undo,
}

impl Action {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Take(MergeChoice::Offline) => "Offline",
            Self::Take(MergeChoice::Upload) => "Upload",
            Self::Take(MergeChoice::MergedDb) => "Merged DB",
            Self::Take(MergeChoice::Drop) => "Drop",
            Self::Undo => "Undo",
        }
    }
}

/// The buttons of a block: the choices its class allows, and Undo while a
/// decision is stored.
pub(super) fn actions(block: &BlockState) -> Vec<Action> {
    let mut out: Vec<Action> = (allowed_choices(block.kind).into_iter())
        .map(Action::Take)
        .collect();
    if matches!(
        block.decision,
        Resolved::Decided { .. } | Resolved::Stale { .. }
    ) {
        out.push(Action::Undo);
    }
    out
}

/// The choice a block's buttons mark: the stored one (stale too, to be
/// confirmed) or the class default.
pub(super) fn marked(decision: &Resolved) -> Option<MergeChoice> {
    match decision {
        Resolved::Decided { choice, .. }
        | Resolved::Stale { choice, .. }
        | Resolved::Default(choice) => Some(*choice),
        Resolved::Undecided => None,
    }
}

/// How a decision reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tone {
    Ok,
    Muted,
    Warn,
    Fail,
}

/// The decision column: its tone and text (`decided: upload`).
pub(super) fn decision_text(decision: &Resolved) -> (Tone, String) {
    match decision {
        Resolved::Decided { choice, .. } => (Tone::Ok, format!("decided: {choice}")),
        Resolved::Stale { choice, .. } => (Tone::Warn, format!("stale: {choice}")),
        Resolved::Default(choice) => (Tone::Muted, format!("default: {choice}")),
        Resolved::Undecided => (Tone::Fail, "undecided".to_owned()),
    }
}

/// The reason given with a stored decision.
pub(super) fn reason(decision: &Resolved) -> &str {
    match decision {
        Resolved::Decided { reason, .. } | Resolved::Stale { reason, .. } => reason,
        _ => "",
    }
}

/// A conflict above the table: what is wrong and how to fix it.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct ConflictLine {
    pub(super) problem: String,
    pub(super) fix: String,
}

/// The command line's conflicts split at their `; `: the fix follows it
/// (`take both from the same side`, `keep it (merge set ...)`).
pub(super) fn conflict_lines(view: &MergeView) -> Vec<ConflictLine> {
    (view.conflicts.iter())
        .map(|line| match line.split_once("; ") {
            Some((problem, fix)) => ConflictLine {
                problem: problem.to_owned(),
                fix: fix.to_owned(),
            },
            None => ConflictLine {
                problem: line.clone(),
                fix: String::new(),
            },
        })
        .collect()
}

/// The counts of the header, as `merge status` ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Counts {
    pub(super) decided: usize,
    pub(super) undecided: usize,
    pub(super) stale: usize,
    /// Undecided blocks whose class needs a decision.
    pub(super) blocking: usize,
    pub(super) conflicts: usize,
}

pub(super) fn counts(view: &MergeView) -> Counts {
    let mut c = Counts {
        conflicts: view.conflicts.len(),
        ..Counts::default()
    };
    for b in &view.blocks {
        match &b.decision {
            Resolved::Decided { .. } => c.decided += 1,
            Resolved::Stale { .. } => c.stale += 1,
            Resolved::Undecided => c.undecided += 1,
            Resolved::Default(_) => {}
        }
        if matches!(b.decision, Resolved::Undecided) && b.decision.is_blocking(b.kind) {
            c.blocking += 1;
        }
    }
    c
}

/// Why `merge build` would refuse, as the build button says it; `None`
/// when the merge is ready.
pub(super) fn build_refusal(view: &MergeView) -> Option<String> {
    let c = counts(view);
    let parts: Vec<String> = [
        (c.blocking, "undecided"),
        (c.stale, "stale"),
        (c.conflicts, "conflicts"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, what)| format!("{n} {what}"))
    .collect();
    (!parts.is_empty()).then(|| format!("Build refused: {}", parts.join(", ")))
}

/// One side's column: language, sizes, code and interface dates.
pub(super) fn side_text(side: Option<&SideFacts>) -> String {
    let Some(s) = side else {
        return "\u{2014}".to_owned();
    };
    let date = |d: &Option<String>| d.clone().unwrap_or_else(|| "-".to_owned());
    format!(
        "{} \u{b7} {} B / if {} B / loc {}\n{} / {}",
        s.language,
        s.code_bytes,
        s.interface_bytes,
        s.local_data,
        date(&s.code_date),
        date(&s.interface_date)
    )
}

/// The STL texts of a block, when the report has them (code differs).
pub(super) fn stl_of(block: &BlockState) -> Option<(&str, &str)> {
    match (&block.offline_stl, &block.upload_stl) {
        (None, None) => None,
        (o, u) => Some((
            o.as_deref().unwrap_or("// no STL"),
            u.as_deref().unwrap_or("// no STL"),
        )),
    }
}

/// `sclbench merge build STORE OUT`.
pub(super) fn build_args(store: &Path, out: &Path) -> Vec<String> {
    vec![
        "merge".into(),
        "build".into(),
        store.display().to_string(),
        out.display().to_string(),
    ]
}

/// `sclbench import --step7 DIR STORE --role offline`.
pub(super) fn import_args(offline: &Path, store: &Path) -> Vec<String> {
    vec![
        "import".into(),
        "--step7".into(),
        offline.display().to_string(),
        store.display().to_string(),
        "--role".into(),
        "offline".into(),
    ]
}

/// The command the summary names for a store without an offline project.
pub(super) fn import_hint(store: &Path) -> String {
    format!(
        "To merge with an offline project: sclbench import --step7 OFFLINE_DIR {} --role offline",
        store.display()
    )
}

/// Where "Open report" writes `merge report`: under the work folder.
pub(super) fn report_path(work: &Path) -> PathBuf {
    work.join("merge-report.html")
}

/// What the row's difference column shows: the differing fields, then a
/// renumber hint (one-sided name or both sides with interface match), then
/// the notes.
pub(super) fn differs_text(block: &BlockState) -> String {
    let mut differs = block.fields.join(", ");
    if let Some(other) = &block.renumbered {
        differs = format!("{differs}\nrenumbered? {other}");
    }
    for note in &block.notes {
        differs = format!("{differs}\n{note}");
    }
    differs
}

#[cfg(test)]
mod tests {
    // not `super::*`: gpui's `test` attribute would shadow the standard one
    use super::{
        Action, BTreeSet, BlockState, Kind, MergeChoice, MergeView, Path, Resolved, SideFacts,
        Tone, actions, build_args, build_refusal, conflict_lines, counts, decision_text,
        differs_text, groups, import_args, import_hint, is_open, marked, report_path, side_text,
        stl_of,
    };

    fn block(name: &str, kind: Kind, decision: Resolved) -> BlockState {
        BlockState {
            block: name.to_owned(),
            kind,
            offline: None,
            upload: None,
            decision,
            fields: Vec::new(),
            notes: Vec::new(),
            renumbered: None,
            offline_stl: None,
            upload_stl: None,
        }
    }

    fn decided(choice: MergeChoice) -> Resolved {
        Resolved::Decided {
            choice,
            reason: String::new(),
        }
    }

    fn view(blocks: Vec<BlockState>, conflicts: &[&str]) -> MergeView {
        MergeView {
            blocks,
            conflicts: conflicts.iter().map(|c| (*c).to_owned()).collect(),
            ..MergeView::default()
        }
    }

    #[test]
    fn groups_put_the_classes_to_decide_first_and_leave_empty_ones_out() {
        let v = view(
            vec![
                block(
                    "OB1",
                    Kind::CodeEqual,
                    Resolved::Default(MergeChoice::Offline),
                ),
                block("FB2", Kind::CodeDiffers, Resolved::Undecided),
                block(
                    "DB3",
                    Kind::DbValues,
                    Resolved::Default(MergeChoice::MergedDb),
                ),
                block("DB4", Kind::DbLayout, Resolved::Undecided),
                block("FC5", Kind::CodeDiffers, decided(MergeChoice::Upload)),
            ],
            &[],
        );
        let got: Vec<(Kind, Vec<usize>)> =
            groups(&v).into_iter().map(|g| (g.kind, g.rows)).collect();
        assert_eq!(
            got,
            vec![
                (Kind::CodeDiffers, vec![1, 4]),
                (Kind::DbLayout, vec![3]),
                (Kind::DbValues, vec![2]),
                (Kind::CodeEqual, vec![0]),
            ]
        );
    }

    #[test]
    fn equal_classes_start_closed_and_a_click_turns_each() {
        let none = BTreeSet::new();
        assert!(is_open(Kind::CodeDiffers, &none));
        assert!(!is_open(Kind::CodeEqual, &none));
        assert!(!is_open(Kind::DbEqual, &none));
        let clicked: BTreeSet<Kind> = [Kind::CodeDiffers, Kind::DbEqual].into();
        assert!(!is_open(Kind::CodeDiffers, &clicked));
        assert!(is_open(Kind::DbEqual, &clicked));
    }

    /// One row per class: the buttons `merge set` would accept, and Undo
    /// only with a stored decision.
    #[test]
    fn buttons_per_class_are_the_choices_merge_set_takes() {
        use Action::*;
        use MergeChoice::*;
        let cases: &[(Kind, Resolved, &[Action])] = &[
            (
                Kind::CodeDiffers,
                Resolved::Undecided,
                &[Take(Offline), Take(Upload)],
            ),
            (
                Kind::DbLayout,
                decided(Upload),
                &[Take(Offline), Take(Upload), Undo],
            ),
            (
                Kind::CodeEqual,
                Resolved::Default(Offline),
                &[Take(Offline), Take(Upload)],
            ),
            (
                Kind::DbEqual,
                Resolved::Default(Offline),
                &[Take(Offline), Take(Upload)],
            ),
            (
                Kind::DbValues,
                Resolved::Default(MergedDb),
                &[Take(Offline), Take(Upload), Take(MergedDb)],
            ),
            (
                Kind::OnlyUpload,
                Resolved::Default(Upload),
                &[Take(Upload), Take(Drop)],
            ),
            (
                Kind::OnlyOffline,
                Resolved::Stale {
                    choice: Offline,
                    reason: "kept".into(),
                },
                &[Take(Offline), Take(Drop), Undo],
            ),
            (
                Kind::UdtOffline,
                Resolved::Default(Offline),
                &[Take(Offline), Take(Drop)],
            ),
        ];
        for (kind, decision, want) in cases {
            let got = actions(&block("X1", *kind, decision.clone()));
            assert_eq!(&got, want, "{kind:?} {decision:?}");
        }
    }

    #[test]
    fn decisions_read_with_their_tone_and_mark() {
        let cases = [
            (
                decided(MergeChoice::Upload),
                Tone::Ok,
                "decided: upload",
                Some(MergeChoice::Upload),
            ),
            (
                Resolved::Stale {
                    choice: MergeChoice::Offline,
                    reason: String::new(),
                },
                Tone::Warn,
                "stale: offline",
                Some(MergeChoice::Offline),
            ),
            (
                Resolved::Default(MergeChoice::MergedDb),
                Tone::Muted,
                "default: merged-db",
                Some(MergeChoice::MergedDb),
            ),
            (Resolved::Undecided, Tone::Fail, "undecided", None),
        ];
        for (decision, tone, text, mark) in cases {
            assert_eq!(decision_text(&decision), (tone, text.to_owned()));
            assert_eq!(marked(&decision), mark);
        }
    }

    #[test]
    fn conflict_lines_split_the_problem_from_its_fix() {
        let v = view(
            Vec::new(),
            &[
                "coupling: DB9 is an instance DB of FB9 with differing layout, but DB9 is `offline` and FB9 is `upload`; take both from the same side (e.g. `merge set ... --take upload FB9 DB9`)",
                "dependency: FB1 (offline) uses FC5, which is dropped; keep it (`merge set ... --take offline FC5`)",
                "something without a fix",
            ],
        );
        let got = conflict_lines(&v);
        assert_eq!(got.len(), 3);
        assert!(got[0].problem.starts_with("coupling: DB9"));
        assert_eq!(
            got[0].fix,
            "take both from the same side (e.g. `merge set ... --take upload FB9 DB9`)"
        );
        assert_eq!(
            got[1].problem,
            "dependency: FB1 (offline) uses FC5, which is dropped"
        );
        assert_eq!(got[1].fix, "keep it (`merge set ... --take offline FC5`)");
        assert_eq!(got[2].fix, "");
    }

    #[test]
    fn the_build_button_says_why_it_is_refused() {
        let ready = view(
            vec![
                block("FB2", Kind::CodeDiffers, decided(MergeChoice::Offline)),
                // undecided where a default stands in: not blocking
                block(
                    "DB3",
                    Kind::DbValues,
                    Resolved::Default(MergeChoice::MergedDb),
                ),
            ],
            &[],
        );
        assert_eq!(build_refusal(&ready), None);
        let not = view(
            vec![
                block("FB2", Kind::CodeDiffers, Resolved::Undecided),
                block("DB4", Kind::DbLayout, Resolved::Undecided),
                block(
                    "FC5",
                    Kind::CodeDiffers,
                    Resolved::Stale {
                        choice: MergeChoice::Upload,
                        reason: String::new(),
                    },
                ),
            ],
            &["coupling: x; y"],
        );
        assert_eq!(
            build_refusal(&not).as_deref(),
            Some("Build refused: 2 undecided, 1 stale, 1 conflicts")
        );
        let c = counts(&not);
        assert_eq!((c.decided, c.undecided, c.stale), (0, 2, 1));
    }

    #[test]
    fn sides_show_language_sizes_and_dates() {
        let side = SideFacts {
            language: "SCL".into(),
            code_bytes: 120,
            interface_bytes: 40,
            local_data: 6,
            code_date: Some("2024-10-01".into()),
            interface_date: None,
        };
        assert_eq!(
            side_text(Some(&side)),
            "SCL \u{b7} 120 B / if 40 B / loc 6\n2024-10-01 / -"
        );
        assert_eq!(side_text(None), "\u{2014}");
    }

    #[test]
    fn stl_is_shown_when_either_side_has_it() {
        let mut b = block("FB2", Kind::CodeDiffers, Resolved::Undecided);
        assert_eq!(stl_of(&b), None);
        b.upload_stl = Some("L 1".into());
        assert_eq!(stl_of(&b), Some(("// no STL", "L 1")));
    }

    #[test]
    fn commands_name_the_store_and_the_folder() {
        let store = Path::new("plant.sclb");
        assert_eq!(
            build_args(store, Path::new("out")),
            ["merge", "build", "plant.sclb", "out"]
        );
        assert_eq!(
            import_args(Path::new("off"), store),
            [
                "import",
                "--step7",
                "off",
                "plant.sclb",
                "--role",
                "offline"
            ]
        );
        assert!(import_hint(store).contains("--role offline"));
        assert_eq!(
            report_path(Path::new("work")),
            Path::new("work").join("merge-report.html")
        );
    }
    #[test]
    fn the_difference_column_shows_the_renumber_hint_with_its_sides() {
        let mut row = block("FB54", Kind::CodeDiffers, Resolved::Undecided);
        row.fields.push("MC5CODE".into());
        assert_eq!(differs_text(&row), "MC5CODE");
        row.renumbered =
            Some("offline now at FB57, same interface; upload was at FB57, same interface".into());
        assert_eq!(
            differs_text(&row),
            "MC5CODE\nrenumbered? offline now at FB57, same interface; upload was at FB57, same interface"
        );
        let mut one = block("FC5", Kind::OnlyOffline, Resolved::Undecided);
        one.renumbered = Some("FC15, same interface".into());
        assert_eq!(differs_text(&one), "\nrenumbered? FC15, same interface");
    }
}
