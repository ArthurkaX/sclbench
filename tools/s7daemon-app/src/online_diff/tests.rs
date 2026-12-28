use super::{
    RestoreEffect, RestoreStatus, RestoreUi, TakeNameUi, apply_restore_update, change_hunks,
    changed_rows, comment_loss_warning, diff_header, names_header_note, position_of,
    rechecked_names, step_change, take_list_summary,
};
use s7daemon::desktop::online_diff::{
    Block, Cpu, Field, NameOutcome, Offline, Origin, PositionalMark, Report, RestoreHints,
    RestoreOutcome, RestoreState, State, Status, TakeCaller, TakeList, TakeName, Verdict,
};
use s7daemon::ops::review;

#[test]
fn difference_jumps_wrap_forward_and_backward() {
    let changes = [2, 7, 9];
    assert_eq!(step_change(&changes, None, true), Some(2));
    assert_eq!(step_change(&changes, None, false), Some(9));
    assert_eq!(step_change(&changes, Some(2), true), Some(7));
    assert_eq!(step_change(&changes, Some(7), false), Some(2));
    assert_eq!(step_change(&changes, Some(9), true), Some(2));
    assert_eq!(step_change(&changes, Some(2), false), Some(9));
    assert_eq!(step_change(&[], None, true), None);
    assert_eq!(step_change(&[], None, false), None);
}

#[test]
fn changed_rows_are_those_marked_different() {
    let lines = review::full("a\nb\nc\n", "a\nx\nc\nd\n");
    assert_eq!(changed_rows(&lines), vec![1, 3]);
}
fn block(name: &str, verdict: Verdict, hints: RestoreHints) -> Block {
    Block {
        block: name.into(),
        verdict,
        fields: vec![],
        cpu: Some(Cpu {
            modified: Some("2026-12-10 12:15:28".into()),
            size: Some(40),
            language: Some("STL".into()),
        }),
        offline: Some(Offline {
            modified: Some("2026-12-10 12:15:28".into()),
            size: Some(44),
        }),
        step7: "differs".into(),
        notes: Vec::new(),
        restore: hints,
        source: Default::default(),
        positional: None,
    }
}

fn report(blocks: Vec<Block>) -> State {
    State::Connected(Report {
        listed: None,
        cpu_project: None,
        program: None,
        module_state: None,
        counts: Default::default(),
        stale_offline_columns: vec![],
        upload: None,
        upload_compared: None,
        blocks,
    })
}

#[test]
fn confirm_busy_and_cancel_of_take_from_cpu() {
    let hints = RestoreHints {
        in_project: true,
        db: true,
        warnings: vec!["DB warning".into()],
        ..RestoreHints::default()
    };
    let b = block("DB1", Verdict::Differs, hints);
    let mut ui = RestoreUi::confirm(&b);
    match &ui {
        RestoreUi::Confirm {
            block,
            keep_startup,
            can_keep_startup,
            warnings,
            ..
        } => {
            assert_eq!(block, "DB1");
            assert!(*keep_startup && *can_keep_startup);
            assert_eq!(warnings.as_slice(), ["DB warning"]);
        }
        other => panic!("{other:?}"),
    }
    ui.toggle();
    assert!(matches!(
        ui,
        RestoreUi::Confirm {
            keep_startup: false,
            ..
        }
    ));
    let mut cancelled = ui.clone();
    assert!(cancelled.cancel());
    assert_eq!(cancelled, RestoreUi::Idle);
    let (b, keep, update) = ui.start().unwrap();
    assert_eq!((b.as_str(), keep, update), ("DB1", false, false));
    assert!(ui.busy());
    assert!(ui.progress("DB1", "writing…"));
    assert!(matches!(ui, RestoreUi::Busy { ref phase, .. } if phase == "writing…"));
    assert!(!ui.progress("FC2", "other"));
    assert!(ui.finish());
    assert_eq!(ui, RestoreUi::Idle);
}

/// The read before the confirmation: a DB whose members all match shows the counts; one with no
/// match says so first, as a DB of a real run did (the project's UDTs against the CPU's flat DB).
#[test]
fn the_startup_values_read_fills_the_confirmation() {
    let hints = RestoreHints {
        in_project: true,
        db: true,
        warnings: vec!["DB warning".into()],
        ..RestoreHints::default()
    };
    let mut state = report(vec![block("DB31", Verdict::Values, hints.clone())]);
    let mut ui = RestoreUi::Preparing {
        block: "DB31".into(),
    };
    let mut status = None;
    assert_eq!(
        apply_restore_update(
            &mut ui,
            &mut status,
            &mut state,
            "DB31",
            RestoreState::Preview {
                kept: 0,
                from_cpu: 41,
                positional: 0,
                copy: false,
                instance_fb: None,
            },
            Origin::Cpu,
        ),
        RestoreEffect::None
    );
    match &ui {
        RestoreUi::Confirm {
            block,
            keep_startup,
            can_keep_startup,
            warnings,
            ..
        } => {
            assert_eq!(block, "DB31");
            assert!(!*keep_startup && !*can_keep_startup);
            assert_eq!(
                warnings.as_slice(),
                [
                    "DB warning",
                    "no member matches the project: all values come from the CPU",
                    "startup values kept for 0 members, 41 from the CPU"
                ]
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(status.is_none());

    // members that match: the counts only
    let mut ui = RestoreUi::Preparing {
        block: "DB1".into(),
    };
    let state = report(vec![block("DB1", Verdict::Values, hints)]);
    let mut state = state;
    apply_restore_update(
        &mut ui,
        &mut status,
        &mut state,
        "DB1",
        RestoreState::Preview {
            kept: 12,
            from_cpu: 3,
            positional: 0,
            copy: false,
            instance_fb: None,
        },
        Origin::Cpu,
    );
    match &ui {
        RestoreUi::Confirm { warnings, .. } => assert_eq!(
            warnings.last().map(String::as_str),
            Some("startup values kept for 12 members, 3 from the CPU")
        ),
        other => panic!("{other:?}"),
    }
}

/// An instance DB has no member list of its own: the preview says its structure comes from
/// its FB (not a UDT), says the block will be copied as without the checkbox, and does not
/// offer the checkbox. A UDT DB still says it comes from a UDT.
#[test]
fn an_instance_db_preview_names_its_fb_and_disables_the_checkbox() {
    let hints = RestoreHints {
        in_project: true,
        db: true,
        instance_fb: Some("FB114".into()),
        ..RestoreHints::default()
    };
    let mut state = report(vec![block("DB31", Verdict::Values, hints)]);
    let mut ui = RestoreUi::Preparing {
        block: "DB31".into(),
    };
    let mut status = None;
    apply_restore_update(
        &mut ui,
        &mut status,
        &mut state,
        "DB31",
        RestoreState::Preview {
            kept: 0,
            from_cpu: 0,
            positional: 0,
            copy: true,
            instance_fb: None,
        },
        Origin::Cpu,
    );
    match &ui {
        RestoreUi::Confirm {
            keep_startup,
            can_keep_startup,
            warnings,
            ..
        } => {
            assert!(!*keep_startup && !*can_keep_startup);
            assert!(
                warnings.iter().any(|w| w.contains("comes from FB114")),
                "{warnings:?}"
            );
            assert!(
                warnings
                    .iter()
                    .any(|w| w.contains("copied as without the checkbox")),
                "{warnings:?}"
            );
            assert!(!warnings.iter().any(|w| w.contains("UDT")), "{warnings:?}");
        }
        other => panic!("{other:?}"),
    }

    let lines = RestoreState::startup_lines_for(0, 0, None, false, Origin::Cpu);
    assert!(lines[0].contains("comes from a UDT"), "{lines:?}");
    let lines = RestoreState::startup_lines_for(0, 0, Some("FB114"), false, Origin::Cpu);
    assert!(lines[0].contains("comes from FB114"), "{lines:?}");
    assert!(!lines[0].contains("UDT"), "{lines:?}");
}

/// A take that wrote STEP 7 but whose `.sclb` did not keep the block is a warning (amber),
/// not an error (red): the status line says so.
#[test]
fn a_written_block_not_kept_in_sclb_is_a_status_warning() {
    let ok = RestoreStatus {
        block: "FB10".into(),
        summary: "FB10 copied from the scratch copy of the CPU".into(),
        warnings: vec!["FB10 not kept in plant.sclb: give --folder".into()],
        error: false,
    };
    assert!(ok.is_warning());
    let failed = RestoreStatus { error: true, ..ok };
    assert!(!failed.is_warning());
}

/// A read that comes back after the user cancelled it (Esc) changes nothing.
#[test]
fn a_preview_of_a_cancelled_confirmation_is_ignored() {
    let mut state = report(vec![block(
        "DB1",
        Verdict::Values,
        RestoreHints {
            in_project: true,
            db: true,
            ..RestoreHints::default()
        },
    )]);
    let mut status = None;
    for mut ui in [
        RestoreUi::Idle,
        RestoreUi::Preparing {
            block: "DB2".into(),
        },
        RestoreUi::Busy {
            block: "DB1".into(),
            phase: "writing…".into(),
        },
    ] {
        let before = ui.clone();
        assert_eq!(
            apply_restore_update(
                &mut ui,
                &mut status,
                &mut state,
                "DB1",
                RestoreState::Preview {
                    kept: 1,
                    from_cpu: 0,
                    positional: 0,
                    copy: false,
                    instance_fb: None,
                },
                Origin::Cpu,
            ),
            RestoreEffect::None
        );
        assert_eq!(ui, before);
        assert!(status.is_none());
    }
}

/// A read that fails still asks, with the hints alone: the panel says why the counts are missing.
#[test]
fn a_failed_startup_values_read_asks_with_the_hints_alone() {
    let hints = RestoreHints {
        in_project: true,
        db: true,
        warnings: vec!["DB warning".into()],
        ..RestoreHints::default()
    };
    let mut state = report(vec![block("DB1", Verdict::Values, hints)]);
    let mut ui = RestoreUi::Preparing {
        block: "DB1".into(),
    };
    let mut status = None;
    assert_eq!(
        apply_restore_update(
            &mut ui,
            &mut status,
            &mut state,
            "DB1",
            RestoreState::Failed("no sclbench beside s7daemon.exe".into()),
            Origin::Cpu,
        ),
        RestoreEffect::None
    );
    match &ui {
        RestoreUi::Confirm { warnings, .. } => assert_eq!(
            warnings.as_slice(),
            [
                "DB warning",
                "startup values not read: no sclbench beside s7daemon.exe"
            ]
        ),
        other => panic!("{other:?}"),
    }
    assert!(status.as_ref().is_some_and(|s| s.error));
}

#[test]
fn only_cpu_db_has_no_startup_checkbox() {
    let hints = RestoreHints {
        in_project: false,
        db: true,
        ..RestoreHints::default()
    };
    let mut ui = RestoreUi::confirm(&block("DB9", Verdict::OnlyCpu, hints));
    assert!(matches!(
        ui,
        RestoreUi::Confirm {
            keep_startup: false,
            can_keep_startup: false,
            ..
        }
    ));
    ui.toggle();
    assert!(matches!(
        ui,
        RestoreUi::Confirm {
            keep_startup: false,
            can_keep_startup: false,
            ..
        }
    ));
}

#[test]
fn rechecked_names_cover_every_row_the_take_replaced() {
    let outcome = RestoreOutcome {
        block: "FB20".into(),
        backup: None,
        summary: "copied".into(),
        warnings: Vec::new(),
        source: None,
        positional: None,
        rechecked: Some(vec![
            block("FB20", Verdict::Equal, RestoreHints::default()),
            block("DB20", Verdict::Equal, RestoreHints::default()),
        ]),
        recheck_failure: None,
        stamp_conflicts: Vec::new(),
        stamp_pairs: None,
        stamp_failure: None,
    };
    assert_eq!(rechecked_names(&outcome), ["FB20", "DB20"]);
    let none = RestoreOutcome {
        rechecked: None,
        ..outcome
    };
    assert!(rechecked_names(&none).is_empty());
}

#[test]
fn success_applies_the_rechecked_row_and_keeps_the_status_and_warnings() {
    let mut state = report(vec![block(
        "FB20",
        Verdict::Differs,
        RestoreHints::default(),
    )]);
    let mut ui = RestoreUi::Busy {
        block: "FB20".into(),
        phase: "merging".into(),
    };
    let mut status = None;
    let effect = apply_restore_update(
        &mut ui,
        &mut status,
        &mut state,
        "FB20",
        RestoreState::Done(RestoreOutcome {
            block: "FB20".into(),
            backup: Some(r"C:\bak\FB20".into()),
            summary: "copied".into(),
            warnings: vec!["time stamps: 1 conflict".into()],
            source: None,
            positional: None,
            rechecked: Some(vec![block("FB20", Verdict::Equal, RestoreHints::default())]),
            recheck_failure: None,
            stamp_conflicts: Vec::new(),
            stamp_pairs: None,
            stamp_failure: None,
        }),
        Origin::Cpu,
    );
    assert_eq!(effect, RestoreEffect::None);
    assert_eq!(ui, RestoreUi::Idle);
    let report = state.report().unwrap();
    assert_eq!(report.blocks[0].verdict, Verdict::Equal);
    assert_eq!(report.blocks[0].status(), Status::Equal);
    let st = status.unwrap();
    assert!(!st.error);
    assert!(st.summary.contains("copied") && st.summary.contains(r"C:\bak\FB20"));
    assert_eq!(st.warnings.as_slice(), ["time stamps: 1 conflict"]);
}

#[test]
fn a_failed_single_check_falls_back_to_the_full_comparison_without_marking_equal() {
    let mut state = report(vec![block(
        "FB20",
        Verdict::Differs,
        RestoreHints::default(),
    )]);
    let mut ui = RestoreUi::Busy {
        block: "FB20".into(),
        phase: "writing".into(),
    };
    let mut status = None;
    let effect = apply_restore_update(
        &mut ui,
        &mut status,
        &mut state,
        "FB20",
        RestoreState::Done(RestoreOutcome {
            block: "FB20".into(),
            backup: None,
            summary: "copied".into(),
            warnings: vec![],
            source: None,
            positional: None,
            rechecked: None,
            recheck_failure: Some("DB5: timeout".into()),
            stamp_conflicts: Vec::new(),
            stamp_pairs: None,
            stamp_failure: None,
        }),
        Origin::Cpu,
    );
    assert_eq!(effect, RestoreEffect::Refresh);
    assert_eq!(state.report().unwrap().blocks[0].verdict, Verdict::Differs);
    assert!(status.is_some_and(|s| s.summary.contains("copied")));
}

#[test]
fn rechecked_rows_update_the_list_and_counters_while_other_rows_stay() {
    let mut state = report(vec![
        block("FB5", Verdict::Differs, RestoreHints::default()),
        block("DB5", Verdict::Differs, RestoreHints::default()),
        block("FC7", Verdict::Differs, RestoreHints::default()),
    ]);
    let mut ui = RestoreUi::Idle;
    let mut status = None;
    let fb5 = block("FB5", Verdict::Equal, RestoreHints::default());
    let effect = apply_restore_update(
        &mut ui,
        &mut status,
        &mut state,
        "FB5",
        RestoreState::Done(RestoreOutcome {
            block: "FB5".into(),
            backup: None,
            summary: "copied".into(),
            warnings: vec![],
            source: None,
            positional: Some(PositionalMark {
                members: 3,
                backup: None,
                comments: 0,
                titles: 0,
                code: false,
            }),
            rechecked: Some(vec![
                fb5,
                block("DB5", Verdict::TimeOnly, RestoreHints::default()),
            ]),
            recheck_failure: None,
            stamp_conflicts: vec!["FC7".into()],
            stamp_pairs: None,
            stamp_failure: None,
        }),
        Origin::Cpu,
    );
    assert_eq!(effect, RestoreEffect::None);
    let r = state.report().unwrap();
    assert_eq!(r.blocks[0].verdict, Verdict::Equal);
    assert_eq!(r.blocks[0].positional.as_ref().map(|m| m.members), Some(3));
    assert_eq!(r.blocks[1].verdict, Verdict::TimeOnly);
    assert_eq!(
        r.blocks[2].verdict,
        Verdict::Differs,
        "the rest of the report stays"
    );
    let s = r.summary();
    assert_eq!((s.equal, s.differs), (2, 1));
}

#[test]
fn an_error_leaves_the_block_alone_and_sets_the_error_line() {
    let mut state = report(vec![block(
        "FB20",
        Verdict::Differs,
        RestoreHints::default(),
    )]);
    let mut ui = RestoreUi::Busy {
        block: "FB20".into(),
        phase: "writing".into(),
    };
    let mut status = None;
    let effect = apply_restore_update(
        &mut ui,
        &mut status,
        &mut state,
        "FB20",
        RestoreState::Failed("LAD/STL/FBD editor runs".into()),
        Origin::Cpu,
    );
    assert_eq!(effect, RestoreEffect::None);
    assert_eq!(ui, RestoreUi::Idle);
    assert_eq!(state.report().unwrap().blocks[0].verdict, Verdict::Differs);
    let st = status.unwrap();
    assert!(st.error);
    assert!(st.summary.contains("editor runs"));
}

#[test]
fn merged_db_left_with_a_new_time_counts_equal_when_time_is_ignored() {
    let hints = RestoreHints {
        in_project: true,
        db: true,
        ..RestoreHints::default()
    };
    let mut db = block("DB130", Verdict::Differs, hints);
    // `online compare --json` after a merged DB was compiled again: STEP 7's compare
    // can say time stamps only or DB actual values only, while code_time differs.
    db.fields = vec![Field::CodeTime];
    assert!(db.is_time_only());
    assert_eq!(db.status_when(true), Status::Equal);
    assert_eq!(db.status_when(false), Status::Differs);
    let state = report(vec![db]);
    let r = state.report().unwrap();
    assert_eq!(
        r.summary_when(true),
        s7daemon::desktop::online_diff::Summary {
            equal: 1,
            differs: 0,
            values: 0,
            only_cpu: 0,
            only_offline: 0,
            no_text: 0,
        }
    );
    assert_eq!(r.summary_when(false).differs, 1);
    assert!(r.visible_when(true, true).is_empty());
    assert_eq!(r.visible_when(true, false), [0]);
    assert_eq!(r.blocks[0].status_label_when(false), "differs (time only)");
    assert_eq!(r.blocks[0].status_detail_when(false), "time only");
}

#[test]
fn progress_updates_the_phase_and_the_status_line() {
    let mut state = report(vec![block(
        "DB1",
        Verdict::OnlyCpu,
        RestoreHints::default(),
    )]);
    let mut ui = RestoreUi::Busy {
        block: "DB1".into(),
        phase: "writing…".into(),
    };
    let mut status = Some(RestoreStatus {
        block: "DB1".into(),
        summary: "writing…".into(),
        warnings: vec![],
        error: false,
    });
    let effect = apply_restore_update(
        &mut ui,
        &mut status,
        &mut state,
        "DB1",
        RestoreState::Progress("updating sync".into()),
        Origin::Cpu,
    );
    assert_eq!(effect, RestoreEffect::None);
    assert!(matches!(ui, RestoreUi::Busy { ref phase, .. } if phase == "updating sync"));
    assert_eq!(status.as_ref().unwrap().summary, "updating sync");
}
#[test]
fn source_checkbox_is_on_for_awl_and_scl_and_off_with_note_for_khp() {
    let mut awl = block("FC110", Verdict::Differs, RestoreHints::default());
    awl.source = s7daemon::desktop::online_diff::SourceInfo {
        state: s7daemon::desktop::online_diff::SourceState::Stale,
        file: Some("batch001.awl".into()),
        kind: Some("AWL".into()),
        detail: "2 line(s) apart".into(),
    };
    let mut ui = RestoreUi::confirm(&awl);
    assert!(matches!(
        &ui,
        RestoreUi::Confirm {
            update_source: true,
            can_update_source: true,
            source_file: Some(f),
            source_note: None,
            ..
        } if f == "batch001.awl"
    ));
    ui.toggle_source();
    assert!(matches!(
        &ui,
        RestoreUi::Confirm {
            update_source: false,
            ..
        }
    ));
    let (b, keep, update) = ui.start().unwrap();
    assert_eq!((b.as_str(), keep, update), ("FC110", false, false));

    let mut scl = awl.clone();
    scl.source.kind = Some("SCL".into());
    scl.source.file = Some("fb20.scl".into());
    let mut ui = RestoreUi::confirm(&scl);
    assert!(matches!(
        &ui,
        RestoreUi::Confirm {
            update_source: true,
            can_update_source: true,
            source_file: Some(f),
            source_note: None,
            ..
        } if f == "fb20.scl"
    ));
    ui.toggle_source();
    assert!(matches!(
        ui,
        RestoreUi::Confirm {
            update_source: false,
            can_update_source: true,
            ..
        }
    ));

    let mut khp = awl.clone();
    khp.restore.know_how_protect = true;
    let ui = RestoreUi::confirm(&khp);
    assert!(matches!(
        &ui,
        RestoreUi::Confirm {
            can_update_source: false,
            source_note: Some(n),
            ..
        } if n == "KNOW_HOW_PROTECT"
    ));
    // no source at all: no checkbox
    let plain = block("FC9", Verdict::Differs, RestoreHints::default());
    assert!(matches!(
        RestoreUi::confirm(&plain),
        RestoreUi::Confirm {
            source_file: None,
            can_update_source: false,
            update_source: false,
            ..
        }
    ));
}

#[test]
fn a_successful_source_update_marks_the_source_updated_in_the_report() {
    let mut b = block("FC110", Verdict::Differs, RestoreHints::default());
    b.source = s7daemon::desktop::online_diff::SourceInfo {
        state: s7daemon::desktop::online_diff::SourceState::Stale,
        file: Some("batch001.awl".into()),
        kind: Some("AWL".into()),
        detail: "2 line(s) apart".into(),
    };
    let mut state = report(vec![b]);
    let mut ui = RestoreUi::Busy {
        block: "FC110".into(),
        phase: "writing".into(),
    };
    let mut status = None;
    let effect = apply_restore_update(
        &mut ui,
        &mut status,
        &mut state,
        "FC110",
        RestoreState::Done(RestoreOutcome {
            block: "FC110".into(),
            backup: None,
            summary: "copied; source batch001.awl updated".into(),
            warnings: vec![],
            source: Some(s7daemon::desktop::online_diff::SourceUpdate {
                state: s7daemon::desktop::online_diff::SourceState::Match,
                detail: "updated".into(),
                updated: true,
                file: Some("batch001.awl".into()),
                with: Vec::new(),
            }),
            positional: None,
            rechecked: Some(vec![block(
                "FC110",
                Verdict::Equal,
                RestoreHints::default(),
            )]),
            recheck_failure: None,
            stamp_conflicts: Vec::new(),
            stamp_pairs: None,
            stamp_failure: None,
        }),
        Origin::Cpu,
    );
    assert_eq!(effect, RestoreEffect::None);
    let report = state.report().unwrap();
    assert_eq!(
        report.blocks[0].source.state,
        s7daemon::desktop::online_diff::SourceState::Match
    );
    assert!(status.unwrap().summary.contains("source"));
}

#[test]
fn other_updated_rows_turn_match_without_a_refresh() {
    let mut a = block("FB202", Verdict::Differs, RestoreHints::default());
    a.source = s7daemon::desktop::online_diff::SourceInfo {
        state: s7daemon::desktop::online_diff::SourceState::Stale,
        file: Some("batch005.scl".into()),
        kind: Some("SCL".into()),
        detail: "block taken without its source".into(),
    };
    let mut b = block("FB203", Verdict::Differs, RestoreHints::default());
    b.source = s7daemon::desktop::online_diff::SourceInfo {
        state: s7daemon::desktop::online_diff::SourceState::Stale,
        file: Some("batch005.scl".into()),
        kind: Some("SCL".into()),
        detail: "block taken without its source".into(),
    };
    let mut state = report(vec![a, b]);
    let mut ui = RestoreUi::Busy {
        block: "FB202".into(),
        phase: "updating source".into(),
    };
    let mut status = None;
    let effect = apply_restore_update(
        &mut ui,
        &mut status,
        &mut state,
        "FB202",
        RestoreState::Done(RestoreOutcome {
            block: "FB202".into(),
            backup: None,
            summary: "copied; source batch005.scl updated (with FB203)".into(),
            warnings: vec![],
            source: Some(s7daemon::desktop::online_diff::SourceUpdate {
                state: s7daemon::desktop::online_diff::SourceState::Match,
                detail: "updated (with FB203)".into(),
                updated: true,
                file: Some("batch005.scl".into()),
                with: vec!["FB203".into()],
            }),
            positional: None,
            rechecked: Some(vec![block(
                "FB202",
                Verdict::Equal,
                RestoreHints::default(),
            )]),
            recheck_failure: None,
            stamp_conflicts: Vec::new(),
            stamp_pairs: None,
            stamp_failure: None,
        }),
        Origin::Cpu,
    );
    assert_eq!(effect, RestoreEffect::None);
    let report = state.report().unwrap();
    assert_eq!(
        report.blocks[0].source.state,
        s7daemon::desktop::online_diff::SourceState::Match
    );
    assert_eq!(
        report.blocks[1].source.state,
        s7daemon::desktop::online_diff::SourceState::Match
    );
    assert!(report.blocks[0].source.detail.contains("with FB203"));
    assert!(report.blocks[1].source.detail.contains("with FB202"));
    assert_eq!(
        report.blocks[1].source.file.as_deref(),
        Some("batch005.scl")
    );
}

#[test]
fn the_source_filter_shows_stale_rows_without_cpu_differences() {
    let mut stale = block("FC12", Verdict::TimeOnly, RestoreHints::default());
    stale.source = s7daemon::desktop::online_diff::SourceInfo {
        state: s7daemon::desktop::online_diff::SourceState::Stale,
        file: Some("batch001.awl".into()),
        kind: Some("AWL".into()),
        detail: "1 line(s) apart".into(),
    };
    let mut ok = block("DB1", Verdict::Equal, RestoreHints::default());
    ok.source = s7daemon::desktop::online_diff::SourceInfo {
        state: s7daemon::desktop::online_diff::SourceState::Match,
        file: Some("batch003.awl".into()),
        kind: Some("AWL".into()),
        detail: "by time stamps".into(),
    };
    let state = report(vec![ok, stale]);
    let r = state.report().unwrap();
    assert_eq!(
        r.visible_with(true, true, false, false),
        Vec::<usize>::new()
    );
    assert_eq!(r.visible_with(false, true, true, false), [1]);
    assert_eq!(r.visible_with(false, true, false, false), [0, 1]);
}

#[test]
fn the_diff_header_says_once_when_offline_names_applied_or_the_interface_differs() {
    assert_eq!(names_header_note(true, false), Some("names from offline"));
    assert_eq!(
        names_header_note(false, true),
        Some("interface differs: no names applied")
    );
    assert_eq!(names_header_note(false, false), None);
    // A names-from match wins over a stale mismatch flag.
    assert_eq!(names_header_note(true, true), Some("names from offline"));
}

/// A DB whose written structure takes the CPU's positional names: the
/// confirmation warns with the count, the result marks the block and the
/// mark stays on the row for later runs; naming progress and outcome reach
/// the status line.
#[test]
fn a_cpu_layout_warns_marks_and_names_the_block() {
    let hints = RestoreHints {
        in_project: true,
        db: true,
        ..RestoreHints::default()
    };
    let mut state = report(vec![block("DB1", Verdict::Values, hints)]);
    let mut ui = RestoreUi::Preparing {
        block: "DB1".into(),
    };
    let mut status = None;
    assert_eq!(
        apply_restore_update(
            &mut ui,
            &mut status,
            &mut state,
            "DB1",
            RestoreState::Preview {
                kept: 1,
                from_cpu: 2,
                positional: 39,
                copy: false,
                instance_fb: None,
            },
            Origin::Cpu,
        ),
        RestoreEffect::None
    );
    match &ui {
        RestoreUi::Confirm {
            block, warnings, ..
        } => {
            assert_eq!(block, "DB1");
            assert!(warnings.iter().any(|w| w
                == "39 members get positional names (STATn): the CPU layout is not in the project"));
            assert_eq!(
                warnings.last().map(String::as_str),
                Some("startup values kept for 1 members, 2 from the CPU")
            );
        }
        other => panic!("{other:?}"),
    }
    let mark = PositionalMark {
        members: 39,
        backup: Some(r"C:\Temp\backup-DB1".into()),
        comments: 0,
        titles: 0,
        code: false,
    };
    let mut ui = RestoreUi::Idle;
    assert_eq!(
        apply_restore_update(
            &mut ui,
            &mut status,
            &mut state,
            "DB1",
            RestoreState::Done(RestoreOutcome {
                block: "DB1".into(),
                backup: mark.backup.clone(),
                summary: "written; positional names: 39 members (STATn)".into(),
                warnings: vec![],
                source: None,
                positional: Some(mark.clone()),
                rechecked: Some(vec![block("DB1", Verdict::Equal, RestoreHints::default())]),
                recheck_failure: None,
                stamp_conflicts: Vec::new(),
                stamp_pairs: None,
                stamp_failure: None,
            }),
            Origin::Cpu,
        ),
        RestoreEffect::None
    );
    assert_eq!(state.report().unwrap().blocks[0].positional, Some(mark));
    assert_eq!(
        state.report().unwrap().blocks[0].restore.positional,
        39,
        "the mark stays on the hints"
    );
    assert_eq!(
        status.as_ref().map(|s| s.summary.as_str()),
        Some("written; positional names: 39 members (STATn); project backup: C:\\Temp\\backup-DB1"),
        "the result line names the backup path"
    );

    assert_eq!(
        apply_restore_update(
            &mut ui,
            &mut status,
            &mut state,
            "DB1",
            RestoreState::NameProgress("proposing names of the older layout…".into()),
            Origin::Cpu,
        ),
        RestoreEffect::None
    );
    assert_eq!(
        status.as_ref().map(|s| s.summary.as_str()),
        Some("proposing names of the older layout…")
    );
    assert_eq!(
        apply_restore_update(
            &mut ui,
            &mut status,
            &mut state,
            "DB1",
            RestoreState::Named(NameOutcome {
                block: "DB1".into(),
                summary: "older layout: 2 names proposed; model: 1 refused".into(),
                warnings: vec!["older layout: note".into()],
                error: false,
            }),
            Origin::Cpu,
        ),
        RestoreEffect::None
    );
    let status = status.unwrap();
    assert_eq!(status.block, "DB1");
    assert!(!status.error);
    assert!(status.summary.contains("older layout: 2 names proposed"));
    assert_eq!(status.warnings, ["older layout: note"]);
    assert_eq!(ui, RestoreUi::Idle);
}

#[test]
fn the_name_list_ticks_sure_matches_first_and_space_toggles() {
    let list = TakeList {
        block: "DB130".into(),
        folder: "00000001".into(),
        backup: r"T:\Temp\backup".into(),
        text_hash: "abc".into(),
        sure: 2,
        unsure: 1,
        left: 3,
        members: vec![
            TakeName {
                var: "STAT0".into(),
                old: "Header".into(),
                old_path: "Header".into(),
                ty: "STRUCT".into(),
                size: 4,
                byte: 0,
                bit: 0,
                address: "DBB0".into(),
                comment: None,
                left: true,
                sure: true,
                reason: None,
            },
            TakeName {
                var: "STAT1".into(),
                old: "Second".into(),
                old_path: "Second".into(),
                ty: "INT".into(),
                size: 2,
                byte: 4,
                bit: 0,
                address: "DBW4".into(),
                comment: None,
                left: true,
                sure: true,
                reason: None,
            },
            TakeName {
                var: "STAT2".into(),
                old: "Third".into(),
                old_path: "Third".into(),
                ty: "INT".into(),
                size: 2,
                byte: 6,
                bit: 0,
                address: "DBW6".into(),
                comment: None,
                left: true,
                sure: false,
                reason: Some("shifted".into()),
            },
        ],
        callers: vec![TakeCaller {
            block: Some("FB10".into()),
            edit: Some(2),
            file: None,
            line: 14,
            path: "STAT0".into(),
            text: "DB130.STAT0 := 1;".into(),
        }],
        first_difference: Some("at byte 6".into()),
        reason: None,
        sync_only: false,
    };
    let mut ui = TakeNameUi::new(list);
    assert_eq!(ui.selected(), vec!["STAT0", "STAT1"]);
    assert_eq!(ui.cursor, 0);
    assert_eq!(ui.left_after(), 1, "3 left less the 2 ticked");
    assert_eq!(ui.cursor_row(), 1, "the first sure row under its header");
    ui.toggle();
    assert_eq!(ui.selected(), vec!["STAT1"]);
    assert_eq!(ui.left_after(), 2);
    ui.down();
    ui.down();
    assert_eq!(ui.cursor_row(), 4, "unsure header then its first row");
    ui.toggle();
    assert_eq!(ui.selected(), vec!["STAT1", "STAT2"]);
    assert_eq!(ui.left_after(), 1);
    ui.up();
    ui.down();
    ui.down();
    assert_eq!(ui.cursor, 2);
    ui.down();
    assert_eq!(ui.cursor, 2);
}

/// The 36-row demo-shaped list: 32 sure and 4 unsure rows, left 46; ticking
/// and unticking changes how many stay positional, and the cursor's child
/// index follows the grouped body (sure header, 32 rows, unsure header, 4).
#[test]
fn the_long_name_list_keeps_left_after_in_step_with_the_ticked_rows() {
    let member = |i: usize, sure: bool| TakeName {
        var: format!("STAT{i}"),
        old: format!("OldName{i}"),
        old_path: format!("OldName{i}"),
        ty: "INT".into(),
        size: 2,
        byte: i * 2,
        bit: 0,
        address: format!("DBW{}", i * 2),
        comment: None,
        left: true,
        sure,
        reason: None,
    };
    let list = TakeList {
        block: "DB130".into(),
        folder: "00000001".into(),
        backup: r"T:\Temp\backup".into(),
        text_hash: "abc".into(),
        sure: 32,
        unsure: 4,
        left: 46,
        members: (0..36).map(|i| member(i, i < 32)).collect(),
        callers: vec![],
        first_difference: None,
        reason: None,
        sync_only: false,
    };
    let summary = take_list_summary(&list);
    assert!(
        summary.contains("32 sure, 4 unsure, 46 positional names now"),
        "{summary}"
    );
    assert!(!summary.contains("46 left"), "{summary}");
    let mut ui = TakeNameUi::new(list);
    assert_eq!(ui.selected().len(), 32);
    assert_eq!(ui.left_after(), 14);
    assert_eq!(ui.cursor_row(), 1);
    for _ in 0..31 {
        ui.down();
    }
    assert_eq!(ui.cursor, 31);
    assert_eq!(ui.cursor_row(), 32);
    ui.down();
    assert_eq!(ui.cursor, 32);
    assert_eq!(
        ui.cursor_row(),
        34,
        "past sure header, 32 rows, unsure header"
    );
    for _ in 0..3 {
        ui.down();
    }
    assert_eq!(ui.cursor, 35);
    assert_eq!(ui.cursor_row(), 37, "the fourth unsure row");
    ui.toggle();
    assert_eq!(ui.left_after(), 13);
    ui.toggle();
    assert_eq!(ui.left_after(), 14);
    // untick a sure row: one more stays left
    for _ in 0..35 {
        ui.up();
    }
    assert_eq!(ui.cursor, 0);
    ui.toggle();
    assert_eq!(ui.left_after(), 15);
}

#[test]
fn an_upload_preview_warns_in_upload_words() {
    let hints = RestoreHints {
        in_project: true,
        db: true,
        warnings: vec![],
        ..RestoreHints::default()
    };
    let mut state = report(vec![block("DB31", Verdict::Values, hints)]);
    let mut ui = RestoreUi::Preparing {
        block: "DB31".into(),
    };
    let mut status = None;
    apply_restore_update(
        &mut ui,
        &mut status,
        &mut state,
        "DB31",
        RestoreState::Preview {
            kept: 1,
            from_cpu: 0,
            positional: 3,
            copy: false,
            instance_fb: None,
        },
        Origin::Upload,
    );
    match &ui {
        RestoreUi::Confirm { warnings, .. } => {
            assert!(warnings.iter().any(|w| w
                == "3 members get positional names (STATn): the upload layout is not in the project"));
        }
        other => panic!("not confirming: {other:?}"),
    }
}

#[test]
fn hunks_jump_whole_runs_and_comment_only_lines_are_skipped() {
    let lines = review::full("a\nb\nc\nd\n", "a\nx\ny\nd\ne\n");
    assert_eq!(changed_rows(&lines), vec![1, 2, 4]);
    assert_eq!(change_hunks(&lines), vec![1, 4]);
    assert_eq!(step_change(&change_hunks(&lines), None, true), Some(1));
    assert_eq!(step_change(&change_hunks(&lines), Some(1), true), Some(4));
    assert_eq!(step_change(&change_hunks(&lines), Some(4), true), Some(1));
    assert_eq!(diff_header(2, 3, true, false), "2 differences (3 lines)");
    assert_eq!(diff_header(1, 1, false, false), "1 difference (1 line)");
    assert_eq!(
        diff_header(1, 1, true, true),
        "1 difference (1 line) · comments ignored"
    );

    let comments = review::full("L 1; // old\nL 2; // same\n", "L 1; // new\nL 2; // same\n");
    assert_eq!(changed_rows(&comments), Vec::<usize>::new());
    assert_eq!(change_hunks(&comments), Vec::<usize>::new());
    assert_eq!(diff_header(0, 0, true, false), "only comments differ");
    assert_eq!(diff_header(0, 0, false, false), "no differences");

    let strings = review::full("S 'a // old';\n", "S 'a // new';\n");
    assert_eq!(changed_rows(&strings), vec![0]);
    assert_eq!(change_hunks(&strings), vec![0]);
    assert_eq!(diff_header(1, 1, false, false), "1 difference (1 line)");

    let mixed = review::full(
        "// old title\nL 1; // old\nL 2;\n",
        "// new title\nL 1; // new\nL 2;\n",
    );
    assert_eq!(changed_rows(&mixed), Vec::<usize>::new());
    assert_eq!(diff_header(0, 0, true, false), "only comments differ");
}

#[test]
fn confirm_warns_when_the_project_time_is_later() {
    let mut b = block("FC1", Verdict::Differs, RestoreHints::default());
    b.offline.as_mut().unwrap().modified = Some("2026-12-10 12:17:03".into());
    b.cpu.as_mut().unwrap().modified = Some("2026-12-10 12:15:28".into());
    let cpu = RestoreUi::confirm(&b);
    match cpu {
        RestoreUi::Confirm { warnings, .. } => {
            let w = warnings
                .iter()
                .find(|w| w.contains("code time is later"))
                .unwrap();
            assert!(w.contains("2026-12-10 12:17:03"), "{w}");
            assert!(w.contains("2026-12-10 12:15:28"), "{w}");
            assert!(w.contains("CPU"), "{w}");
        }
        other => panic!("{other:?}"),
    }
    let upload = RestoreUi::confirm_for(&b, Origin::Upload, None);
    match upload {
        RestoreUi::Confirm { warnings, .. } => {
            let w = warnings
                .iter()
                .find(|w| w.contains("code time is later"))
                .unwrap();
            assert!(w.contains("upload"), "{w}");
            assert!(
                w.contains("2026-12-10 12:17:03") && w.contains("2026-12-10 12:15:28"),
                "{w}"
            );
        }
        other => panic!("{other:?}"),
    }
    // equal or older project: no time warning
    b.offline.as_mut().unwrap().modified = Some("2026-12-10 12:15:28".into());
    match RestoreUi::confirm(&b) {
        RestoreUi::Confirm { warnings, .. } => {
            assert!(
                !warnings.iter().any(|w| w.contains("code time is later")),
                "{warnings:?}"
            );
        }
        other => panic!("{other:?}"),
    }
    b.offline.as_mut().unwrap().modified = Some("2026-12-10 12:00:00".into());
    match RestoreUi::confirm(&b) {
        RestoreUi::Confirm { warnings, .. } => {
            assert!(
                !warnings.iter().any(|w| w.contains("code time is later")),
                "{warnings:?}"
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn confirm_warns_when_loaded_project_comments_are_lost() {
    let w = comment_loss_warning(Origin::Cpu, true, true, false).unwrap();
    assert!(w.contains("project's block has comments"), "{w}");
    assert!(w.contains("CPU block has none"), "{w}");
    assert!(w.contains("backup keeps them"), "{w}");
    let w = comment_loss_warning(Origin::Upload, true, true, false).unwrap();
    assert!(w.contains("upload block has none"), "{w}");
    // project text not loaded: say nothing rather than guess
    assert_eq!(comment_loss_warning(Origin::Cpu, false, true, false), None);
    // no project comments, or the taken block has comments: nothing is lost
    assert_eq!(comment_loss_warning(Origin::Cpu, true, false, false), None);
    assert_eq!(comment_loss_warning(Origin::Cpu, true, true, true), None);

    let b = block("FC1", Verdict::Differs, RestoreHints::default());
    let ui = RestoreUi::confirm_for(&b, Origin::Cpu, Some(&w));
    match ui {
        RestoreUi::Confirm { warnings, .. } => {
            assert!(warnings.contains(&w), "{warnings:?}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_positional_block_keeps_its_row_selected_after_a_take() {
    let mut db = block("DB130", Verdict::Equal, RestoreHints::default());
    db.positional = Some(PositionalMark {
        members: 46,
        backup: None,
        comments: 0,
        titles: 0,
        code: false,
    });
    let state = report(vec![
        block("FC1", Verdict::Differs, RestoreHints::default()),
        db,
    ]);
    let State::Connected(r) = state else {
        panic!("connected");
    };
    let visible = r.visible_with_search(true, true, false, false, "");
    assert_eq!(visible, [0, 1]);
    assert_eq!(r.summary().differs, 1);
    assert_eq!(r.summary().equal, 1);
    assert_eq!(position_of(&r, &visible, "db130"), Some(1));
    assert_eq!(position_of(&r, &visible, "FC2"), None);
}

/// A project's own text names the FB of an instance DB by symbol, so the hints have none: the
/// source taken names it by number, and the confirmation speaks of that FB and of the upload.
#[test]
fn an_upload_preview_names_the_fb_the_hints_did_not_know() {
    let hints = RestoreHints {
        in_project: true,
        db: true,
        ..RestoreHints::default()
    };
    let mut state = report(vec![
        block("DB31", Verdict::Values, hints),
        block("FB114", Verdict::Equal, RestoreHints::default()),
    ]);
    let mut ui = RestoreUi::Preparing {
        block: "DB31".into(),
    };
    apply_restore_update(
        &mut ui,
        &mut None,
        &mut state,
        "DB31",
        RestoreState::Preview {
            kept: 0,
            from_cpu: 0,
            positional: 0,
            copy: true,
            instance_fb: Some("FB114".into()),
        },
        Origin::Upload,
    );
    let RestoreUi::Confirm { warnings, .. } = &ui else {
        panic!("{ui:?}");
    };
    let all = warnings.join("\n");
    assert!(
        all.contains("instance DB of FB114: FB114 matches the upload"),
        "{all}"
    );
    assert!(
        all.contains(
            "the upload's DB lists no members of its own (its structure comes from FB114)"
        ),
        "{all}"
    );
    assert!(!all.contains("CPU") && !all.contains("UDT"), "{all}");
}

#[test]
fn a_take_confirmation_says_m_brings_code_comments_back() {
    let hints = RestoreHints {
        in_project: true,
        ..RestoreHints::default()
    };
    let b = block("FB20", Verdict::Differs, hints);
    match RestoreUi::confirm(&b) {
        RestoreUi::Confirm { warnings, .. } => {
            assert!(
                warnings.iter().any(|w| w.contains(
                    "M after the take can bring the block's names, comments and titles back"
                )),
                "{warnings:?}"
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_marked_code_block_gets_one_m_bring_back_line() {
    let hints = RestoreHints {
        warnings: vec![
            "37 names, 138 comments, 12 titles are in the project backup, M brings them back"
                .into(),
        ],
        code_positional: Some((37, 138, 12)),
        ..RestoreHints::default()
    };
    let b = block("FB20", Verdict::Differs, hints);
    let RestoreUi::Confirm { warnings, .. } = RestoreUi::confirm(&b) else {
        panic!("no confirmation");
    };
    let lines: Vec<&String> = warnings
        .iter()
        .filter(|w| w.contains("M brings") || w.contains("M can bring"))
        .collect();
    assert_eq!(lines.len(), 1, "{warnings:?}");
    assert!(lines[0].contains("M brings them back"), "{warnings:?}");
}

#[test]
fn a_code_list_is_not_a_db_name_list_and_writes_nothing_yet() {
    let mut status = None;
    let mut state = report(vec![block("FB20", Verdict::Equal, RestoreHints::default())]);
    let mut ui = RestoreUi::Idle;
    let list = s7daemon::desktop::online_diff::CodeNamesList {
        block: "FB20".into(),
        backup: "old".into(),
        hash: "abc".into(),
        names: 2,
        comments: 3,
        titles: 1,
        left_names: vec![],
        left_comments: vec![],
        first_difference: None,
    };
    assert!(!list.is_empty());
    assert_eq!(
        list.summary_line(),
        "2 names, 3 comments, 1 titles come back"
    );
    let empty = s7daemon::desktop::online_diff::CodeNamesList {
        names: 0,
        comments: 0,
        titles: 0,
        ..list.clone()
    };
    assert!(empty.is_empty());
    assert_eq!(empty.summary_line(), "nothing to bring back");
    let effect = apply_restore_update(
        &mut ui,
        &mut status,
        &mut state,
        "FB20",
        RestoreState::CodeList { list },
        Origin::Cpu,
    );
    assert_eq!(effect, RestoreEffect::None);
    assert!(status.is_none());
    assert!(matches!(ui, RestoreUi::Idle));
}

#[test]
fn the_list_shows_a_status_once() {
    use s7daemon::desktop::online_diff::compare_block;
    let equal = compare_block("FC1", "agreed", "alike");
    assert_eq!(
        super::render_controls::block_status_detail(Origin::Cpu, &equal, true),
        ""
    );
    let mut diff = compare_block("FC2", "disk", "changed");
    // without fields the group label `differs` says it all
    assert_eq!(
        super::render_controls::block_status_detail(Origin::Cpu, &diff, true),
        ""
    );
    diff.fields = vec![s7daemon::desktop::online_diff::Field::Size];
    assert!(
        super::render_controls::block_status_detail(Origin::Cpu, &diff, true).contains("differs")
    );
    let only = compare_block("FC3", "step7", "deleted");
    assert_eq!(
        super::render_controls::block_status_detail(Origin::Step7, &only, true),
        ""
    );
    assert_eq!(
        super::render_controls::block_status_detail(Origin::Cpu, &only, true),
        ""
    );
    let no_text = compare_block("OB10", "no-text", "no source");
    assert_eq!(
        super::render_controls::block_status_detail(Origin::Step7, &no_text, true),
        ""
    );
    assert_eq!(no_text.status_label(), "no source in STEP 7");
}

#[test]
fn m_is_not_promised_for_only_cpu_or_scl_blocks() {
    let only_cpu = block(
        "FC199",
        Verdict::OnlyCpu,
        RestoreHints {
            in_project: false,
            ..RestoreHints::default()
        },
    );
    let RestoreUi::Confirm { warnings, .. } = RestoreUi::confirm(&only_cpu) else {
        panic!("no confirmation");
    };
    assert!(
        !warnings.iter().any(|w| w.contains("M after the take")),
        "{warnings:?}"
    );
    let mut scl = block(
        "FC210",
        Verdict::Differs,
        RestoreHints {
            in_project: true,
            source: Some("SCL batch005.scl".into()),
            ..RestoreHints::default()
        },
    );
    scl.source.kind = Some("SCL".into());
    scl.source.file = Some("batch005.scl".into());
    let RestoreUi::Confirm { warnings, .. } = RestoreUi::confirm(&scl) else {
        panic!("no confirmation");
    };
    assert!(
        !warnings.iter().any(|w| w.contains("M after the take")),
        "{warnings:?}"
    );
    let mut stl = block(
        "FC12",
        Verdict::Differs,
        RestoreHints {
            in_project: true,
            source: Some("STL batch001.awl".into()),
            ..RestoreHints::default()
        },
    );
    stl.source.kind = Some("AWL".into());
    stl.source.file = Some("batch001.awl".into());
    let RestoreUi::Confirm { warnings, .. } = RestoreUi::confirm(&stl) else {
        panic!("no confirmation");
    };
    assert!(
        warnings.iter().any(|w| w.contains("M after the take")),
        "{warnings:?}"
    );
}

#[test]
fn update_source_is_off_with_a_reason_for_an_ob_in_scl() {
    let mut ob = block(
        "OB80",
        Verdict::Differs,
        RestoreHints {
            in_project: true,
            source: Some("SCL 90_10_ob.scl".into()),
            source_note: Some(
                s7daemon::ops::write_build::online_restore::hints::OB_SCL_NOTE.into(),
            ),
            ..RestoreHints::default()
        },
    );
    ob.source.kind = Some("SCL".into());
    ob.source.file = Some("90_10_ob.scl".into());
    let ui = RestoreUi::confirm(&ob);
    match &ui {
        RestoreUi::Confirm {
            update_source,
            can_update_source,
            source_note,
            ..
        } => {
            assert!(!*update_source && !*can_update_source);
            let note = source_note.as_deref().unwrap_or("");
            assert!(note.contains("OB in SCL cannot be updated"), "{note}");
            assert!(note.contains("only FCs and FBs are lifted"), "{note}");
        }
        other => panic!("{other:?}"),
    }
    let mut f = ob.clone();
    f.block = "FC80".into();
    f.restore.source_note = None;
    let RestoreUi::Confirm {
        can_update_source,
        update_source,
        source_note,
        ..
    } = RestoreUi::confirm(&f)
    else {
        panic!("no confirmation");
    };
    assert!(can_update_source && update_source && source_note.is_none());
}

#[test]
fn only_offline_says_what_can_be_done() {
    let ob = block("OB86", Verdict::OnlyOffline, RestoreHints::default());
    assert_eq!(
        super::render::only_offline_action(&ob, Origin::Cpu),
        Some("Only offline: download it to the CPU, or delete it in the Manager.")
    );
    assert_eq!(
        super::render::only_offline_action(&ob, Origin::Upload),
        None
    );
}

#[test]
fn search_ctrl_a_selects_all_and_slash_is_typed_as_a_character() {
    let mut search = "FC232".to_string();
    let mut all = false;
    assert!(super::search_control_key("a", true, &mut all));
    assert!(all);
    assert_eq!(
        super::search_text_action(&mut search, &mut all, "slash", Some('/')),
        super::SearchEdit::Changed
    );
    assert_eq!(search, "/");
    assert!(!all);
    let mut typed = String::new();
    assert_eq!(
        super::search_text_action(&mut typed, &mut all, "slash", Some('/')),
        super::SearchEdit::Changed
    );
    assert_eq!(typed, "/");
    let mut typed = "DB113".to_string();
    for ch in "/DB114".chars() {
        assert_eq!(
            super::search_text_action(&mut typed, &mut false, "x", Some(ch)),
            super::SearchEdit::Changed
        );
    }
    assert_eq!(typed, "DB113/DB114");
    let mut selected = "FC232".to_string();
    let mut all = true;
    assert_eq!(
        super::search_text_action(&mut selected, &mut all, "d", Some('D')),
        super::SearchEdit::Changed
    );
    assert_eq!(selected, "D");
    let mut all = true;
    assert_eq!(
        super::search_text_action(&mut selected, &mut all, "backspace", None),
        super::SearchEdit::Changed
    );
    assert_eq!(selected, "");
    let mut open = true;
    let mut all = true;
    super::leave_search(&mut open, &mut all);
    assert!(!open && !all);
}

#[test]
fn a_marked_stl_block_keeps_the_name_m_button_when_the_take_made_it_equal() {
    use s7daemon::desktop::online_diff::PositionalMark;
    let mut b = block("FB130", Verdict::Equal, RestoreHints::default());
    b.positional = Some(PositionalMark {
        members: 3,
        backup: Some("backup".into()),
        comments: 1,
        titles: 0,
        code: true,
    });
    assert!(super::render::shows_name_button(&b, Origin::Cpu));
    assert!(super::render::shows_name_button(&b, Origin::Upload));
    assert!(!super::render::shows_name_button(&b, Origin::Step7));
    b.positional = None;
    assert!(!super::render::shows_name_button(&b, Origin::Cpu));
}

#[test]
fn a_new_comparison_clears_the_old_status_line() {
    assert!(super::clears_status_for(false, &State::Loading));
    assert!(super::clears_status_for(true, &State::Loading));
    assert!(!super::clears_status_for(true, &report(vec![])));
}

#[test]
fn a_source_only_confirmation_is_reduced_and_starts_without_copying_the_block() {
    let mut b = block(
        "FB201",
        Verdict::Equal,
        RestoreHints {
            in_project: true,
            ..RestoreHints::default()
        },
    );
    b.source = s7daemon::desktop::online_diff::SourceInfo {
        state: s7daemon::desktop::online_diff::SourceState::Stale,
        file: Some("batch005.scl".into()),
        kind: Some("SCL".into()),
        detail: "source newer".into(),
    };
    assert!(b.can_update_source_only(Origin::Cpu));
    let mut ui = RestoreUi::confirm_source(&b);
    assert!(ui.is_source_only());
    match &ui {
        RestoreUi::ConfirmSource { block, source_file } => {
            assert_eq!(block, "FB201");
            assert_eq!(source_file.as_deref(), Some("batch005.scl"));
        }
        other => panic!("{other:?}"),
    }
    ui.toggle();
    ui.toggle_source();
    assert!(ui.is_source_only());
    let (name, keep, update) = ui.start().unwrap();
    assert_eq!((name.as_str(), keep, update), ("FB201", false, true));
    assert!(!ui.is_source_only());
    assert!(ui.busy());
    assert!(ui.finish());
    assert_eq!(ui, RestoreUi::Idle);

    let mut sfb = b.clone();
    sfb.block = "SFC20".into();
    assert!(!sfb.can_update_source_only(Origin::Cpu));
}
