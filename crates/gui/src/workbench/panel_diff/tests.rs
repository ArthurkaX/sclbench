use super::verdict::view_of;
use super::*;
use sclbench_cli::hmi::diff::{
    AlarmDiff, Alike, CompareError, CompareSide, ConnectionDiff, EntryDiff, EventDiff, EventRow,
    FieldPair, FileSummary, LanguageDiff, LimitDiff, LimitFieldDiff, LimitRow, ListDifferRow,
    ListSummary, NotCompared, RecipeDiff, Report, ScreenDiff, ScreenFieldDiff, TagDiff, TagRow,
    TextListDiff, TextRow,
};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn base_report() -> Report {
    Report {
        a: FileSummary {
            path: "a.psb".into(),
            format: "psb",
            format_text: "ProSave .psb".into(),
            device: Some("OP 277".into()),
        },
        b: FileSummary {
            path: "b.fwx".into(),
            format: "fwx",
            format_text: "PDATA.FWX".into(),
            device: Some("OP 277".into()),
        },
        alike: Alike {
            tags_a: 1,
            tags_b: 1,
            tags_in_both: 1,
            tags_paired: 0,
            tags_renamed: 0,
            different_projects: false,
        },
        tags: TagDiff {
            in_both: 1,
            exact: 1,
            renamed: 0,
            only_a: 0,
            only_b: 0,
            internal_only_a: 0,
            internal_only_b: 0,
            address_differs: 0,
            type_differs: 0,
            connection_differs: 0,
            not_understood_a: 0,
            not_understood_b: 0,
            renamed_rows: Vec::new(),
            only_a_rows: Vec::new(),
            only_b_rows: Vec::new(),
            internal_only_a_rows: Vec::new(),
            internal_only_b_rows: Vec::new(),
            address_rows: Vec::new(),
            type_rows: Vec::new(),
            connection_rows: Vec::new(),
        },
        alarms: AlarmDiff {
            in_both: 0,
            only_a: 0,
            only_b: 0,
            trigger_differs: 0,
            acknowledge_differs: 0,
            text_differs: 0,
            spaces_only: 0,
            not_understood_a: 0,
            not_understood_b: 0,
            only_a_rows: Vec::new(),
            only_b_rows: Vec::new(),
            trigger_rows: Vec::new(),
            acknowledge_rows: Vec::new(),
            text_rows: Vec::new(),
            spaces_only_rows: Vec::new(),
        },
        text_lists: TextListDiff {
            a_count: 0,
            b_count: 0,
            same: 0,
            probably: 0,
            not_paired: 0,
            only_a: 0,
            only_b: 0,
            only_in_project: 0,
            repeated: 0,
            entries_differ: 0,
            not_understood_a: 0,
            not_understood_b: 0,
            same_rows: Vec::new(),
            probably_rows: Vec::new(),
            not_paired_a_rows: Vec::new(),
            not_paired_b_rows: Vec::new(),
            only_a_rows: Vec::new(),
            only_b_rows: Vec::new(),
            only_in_project_rows: Vec::new(),
            differ_rows: Vec::new(),
        },
        languages: LanguageDiff {
            in_both: 0,
            only_a: 0,
            only_b: 0,
            name_differs: 0,
            only_a_rows: Vec::new(),
            only_b_rows: Vec::new(),
            differ_rows: Vec::new(),
        },
        connections: ConnectionDiff {
            in_both: 0,
            only_a: 0,
            only_b: 0,
            differs: 0,
            only_a_rows: Vec::new(),
            only_b_rows: Vec::new(),
            differ_rows: Vec::new(),
        },
        screens: Some(ScreenDiff {
            in_both: 0,
            only_a: 0,
            only_b: 0,
            differs: 0,
            only_a_rows: Vec::new(),
            only_b_rows: Vec::new(),
            differ_rows: Vec::new(),
            pairs: Vec::new(),
            widgets_paired_in_order: 0,
            widget_pairs: Vec::new(),
        }),
        events: Some(EventDiff {
            in_both: 0,
            only_a: 0,
            only_b: 0,
            differs: 0,
            rows: Vec::new(),
            unread_a: 0,
            unread_b: 0,
            unread_sections: BTreeSet::new(),
        }),
        limits: Some(LimitDiff {
            in_both: 0,
            only_a: 0,
            only_b: 0,
            only_in_project: 0,
            only_in_project_rows: Vec::new(),
            differs: 0,
            only_a_rows: Vec::new(),
            only_b_rows: Vec::new(),
            differ_rows: Vec::new(),
        }),
        recipes: Some(RecipeDiff {
            in_both: 0,
            only_a: 0,
            only_b: 0,
            differs: 0,
            only_a_rows: Vec::new(),
            only_b_rows: Vec::new(),
            differ_rows: Vec::new(),
        }),
        explanations: Vec::new(),
        not_compared: Vec::new(),
        not_understood: Vec::new(),
        differs: false,
        exit_code: 0,
    }
}

fn project_panel_report() -> Report {
    let mut report = base_report();
    report.a = FileSummary {
        path: "project.hmi".into(),
        format: "hmi-project",
        format_text: "WinCC flexible .hmi project database (HmiEs)".into(),
        device: None,
    };
    report.recipes = None;
    report.not_compared = vec![
        NotCompared {
            what: "comments, alarm classes, text list types and ranges, widget text-list links, button events, screen lifecycle events".into(),
            only_in: Some("A"),
            sections: vec![
                "comments",
                "alarm_classes",
                "text_list_types_and_ranges",
                "widget_text_list_links",
                "button_events",
                "screen_lifecycle_events",
            ],
        },
        NotCompared {
            what: "recipes, pictures, dynamic links, area pointers, system areas, LED assignments, connection parameters, tag cycle times and scaling, tag access levels".into(),
            only_in: Some("B"),
            sections: vec![
                "recipes",
                "pictures",
                "dynamic_links",
                "area_pointers",
                "system_areas",
                "led_assignments",
                "connection_parameters",
                "tag_cycle_times_and_scaling",
                "tag_access_levels",
            ],
        },
    ];
    report
}

fn section(view: &ComparisonView, id: SectionId) -> &SectionView {
    view.sections.iter().find(|s| s.id == id).unwrap()
}

fn checked_view(report: &Report) -> ComparisonView {
    let view = view_of(report);
    let counted: usize = view.sections.iter().map(|section| section.count).sum();
    assert_eq!(
        counted > 0,
        report.differs,
        "counted rows {counted} vs report.differs {}",
        report.differs
    );
    for section in &view.sections {
        let from_rows = section.rows.iter().filter(|row| row.counts).count();
        assert_eq!(
            section.count, from_rows,
            "section {:?} count vs counting rows",
            section.id
        );
    }
    view
}

#[test]
fn verdict_never_says_equal_while_something_was_not_compared() {
    let mut report = base_report();
    report.not_compared.push(NotCompared {
        what: "the content of 2 event actions (FUNC_SETSYSVAR)".into(),
        only_in: None,
        sections: vec!["events"],
    });
    let view = checked_view(&report);
    assert_eq!(view.verdict.kind, VerdictKind::Partial);
    assert!(!view.verdict.main.contains("equal"));
    let events = section(&view, SectionId::Events);
    assert!(!events.not_read);
    assert_eq!(
        events.note.as_deref(),
        Some("the content of 2 event actions (FUNC_SETSYSVAR)")
    );

    let project_panel = checked_view(&project_panel_report());
    assert_eq!(project_panel.verdict.kind, VerdictKind::Partial);
    assert!(!project_panel.verdict.main.contains("equal"));
    assert!(
        project_panel
            .verdict
            .sub
            .lines()
            .any(|line| line == "Not compared: 2 items."),
        "{}",
        project_panel.verdict.sub
    );
    assert_eq!(project_panel.verdict.not_compared.len(), 2);
    assert!(
        project_panel
            .verdict
            .not_compared
            .iter()
            .any(|line| line.contains("comments") && line.ends_with("(only in A)"))
    );
    assert!(
        project_panel
            .verdict
            .not_compared
            .iter()
            .any(|line| line.contains("recipes") && line.ends_with("(only in B)"))
    );
    for id in [SectionId::Screens, SectionId::Events, SectionId::Limits] {
        assert!(!section(&project_panel, id).not_read, "{id:?}");
    }
    assert!(section(&project_panel, SectionId::Recipes).not_read);
    assert!(!section(&project_panel, SectionId::Tags).not_read);

    let mut two_projects = base_report();
    two_projects.a.format = "hmi-project";
    two_projects.b.format = "hmi-project";
    two_projects.recipes = None;
    two_projects.not_compared = vec![
        NotCompared {
            what: "comments, alarm classes, text list types and ranges, widget text-list links, button events, screen lifecycle events".into(),
            only_in: None,
            sections: vec![
                "comments",
                "alarm_classes",
                "text_list_types_and_ranges",
                "widget_text_list_links",
                "button_events",
                "screen_lifecycle_events",
            ],
        },
        NotCompared {
            what: "recipes".into(),
            only_in: None,
            sections: vec!["recipes"],
        },
    ];
    let view = checked_view(&two_projects);
    assert_eq!(view.verdict.kind, VerdictKind::Partial);
    assert!(!view.verdict.main.contains("equal"));
    assert!(
        view.verdict
            .sub
            .lines()
            .any(|line| line == "Not compared: 2 items."),
        "{}",
        view.verdict.sub
    );
    assert!(!section(&view, SectionId::Screens).not_read);
    assert!(!section(&view, SectionId::Events).not_read);
    assert!(!section(&view, SectionId::Limits).not_read);
    assert!(section(&view, SectionId::Recipes).not_read);

    let equal = checked_view(&base_report());
    assert_eq!(equal.verdict.kind, VerdictKind::Equal);
}

#[test]
fn no_button_events_is_not_shown_in_the_window() {
    let mut report = project_panel_report();
    let row = &mut report.not_compared[0];
    row.what = row.what.replace(", button events", "");
    row.sections.retain(|key| *key != "button_events");
    let view = checked_view(&report);
    let events = section(&view, SectionId::Events);
    assert!(
        !events
            .note
            .as_deref()
            .unwrap_or("")
            .contains("button events"),
        "{:?}",
        events.note
    );
    assert!(
        view.verdict
            .not_compared
            .iter()
            .all(|line| !line.contains("button events")),
        "{:?}",
        view.verdict.not_compared
    );
}

#[test]
fn explanations_stand_in_the_verdict_only_and_are_never_counted() {
    let mut report = project_panel_report();
    report.explanations = vec![
        "Access levels (1, 2) around an action exist only on the panel and are not counted.".into(),
        "The alarm acknowledgement after ACK is added on the panel and is not counted.".into(),
    ];
    let view = checked_view(&report);
    let events = section(&view, SectionId::Events);
    assert_eq!(events.count, 0);
    assert!(events.rows.is_empty());
    assert!(!view.verdict.sub.contains("Explanation:"));
    for explanation in &report.explanations {
        assert_eq!(
            view.verdict
                .sub
                .lines()
                .filter(|line| *line == explanation)
                .count(),
            1
        );
    }
}

#[test]
fn not_compared_details_follow_section_keys_and_the_verdict_stays_short() {
    let mut report = project_panel_report();
    report.not_compared.push(NotCompared {
        what: "the content of 1 event action (FUNC_MSGWIN)".into(),
        only_in: None,
        sections: vec!["events"],
    });
    report.not_compared.push(NotCompared {
        what: "one thing in no section".into(),
        only_in: None,
        sections: Vec::new(),
    });
    let view = checked_view(&report);
    assert!(
        view.verdict
            .sub
            .lines()
            .any(|line| line == "Not compared: 4 items."),
        "{}",
        view.verdict.sub
    );
    assert_eq!(view.verdict.not_compared.len(), 4);
    assert!(
        view.verdict
            .not_compared
            .iter()
            .any(|line| line == "the content of 1 event action (FUNC_MSGWIN)")
    );
    assert!(
        view.verdict
            .not_compared
            .iter()
            .any(|line| line == "one thing in no section")
    );
    for line in &view.verdict.not_compared {
        assert!(
            !view.verdict.sub.contains(line),
            "{line} leaked into {}",
            view.verdict.sub
        );
    }

    let screens = section(&view, SectionId::Screens);
    assert_eq!(screens.note_count, 2);
    assert!(
        screens
            .note
            .as_deref()
            .unwrap_or("")
            .contains("widget text-list links")
    );
    assert!(screens.note.as_deref().unwrap_or("").contains("pictures"));
    let events = section(&view, SectionId::Events);
    assert_eq!(events.note_count, 2);
    assert!(
        events
            .note
            .as_deref()
            .unwrap_or("")
            .contains("button events")
    );
    assert!(events.note.as_deref().unwrap_or("").contains("FUNC_MSGWIN"));
    let tags = section(&view, SectionId::Tags);
    assert!(tags.note.as_deref().unwrap_or("").contains("comments"));
    assert!(
        tags.note
            .as_deref()
            .unwrap_or("")
            .contains("tag access levels")
    );
    let alarms = section(&view, SectionId::Alarms);
    assert!(
        alarms
            .note
            .as_deref()
            .unwrap_or("")
            .contains("alarm classes")
    );
    assert!(
        alarms
            .note
            .as_deref()
            .unwrap_or("")
            .contains("LED assignments")
    );
    let texts = section(&view, SectionId::TextLists);
    assert!(
        texts
            .note
            .as_deref()
            .unwrap_or("")
            .contains("text list types and ranges")
    );
    let connections = section(&view, SectionId::Connections);
    assert!(
        connections
            .note
            .as_deref()
            .unwrap_or("")
            .contains("system areas")
    );
    let limits = section(&view, SectionId::Limits);
    assert!(limits.note.is_none());
    assert_eq!(limits.note_count, 0);
    let languages = section(&view, SectionId::Languages);
    assert!(languages.note.is_none());
    assert!(section(&view, SectionId::Recipes).not_read);
    assert!(section(&view, SectionId::Recipes).note.is_none());
    assert_eq!(section(&view, SectionId::Recipes).note_count, 0);
}

#[test]
fn not_compared_details_start_closed_and_reset_on_a_new_read() {
    let mut state = PanelDiffState::new(PathBuf::from("/tmp/plant.sclb"), Vec::new());
    state.set_path(SlotSide::A, PathBuf::from("/tmp/a.fwx"));
    state.set_path(SlotSide::B, PathBuf::from("/tmp/b.fwx"));
    let (generation, _, _) = state.begin_read().unwrap();
    assert!(state.finish_read(generation, Ok(project_panel_report())));
    assert!(!state.not_compared_open);
    assert!(!state.section_note_open);
    state.toggle_not_compared();
    state.toggle_section_note();
    assert!(state.not_compared_open);
    assert!(state.section_note_open);
    state.select_section(SectionId::Events);
    assert!(!state.section_note_open);
    state.toggle_section_note();
    let (generation, _, _) = state.begin_read().unwrap();
    assert!(state.finish_read(generation, Ok(project_panel_report())));
    assert!(!state.not_compared_open);
    assert!(!state.section_note_open);
}

#[test]
fn fields_and_counts_follow_the_report_structures() {
    let mut report = project_panel_report();
    report.tags.only_a = 2;
    report.tags.internal_only_a = 1;
    report.tags.only_a_rows = vec![TagRow {
        name: "Start".into(),
        address: "DB1.DBX0.0".into(),
        type_text: "Bool".into(),
        connection: Some("PLC".into()),
        internal: false,
    }];
    report.tags.internal_only_a_rows = vec![TagRow {
        name: "Screen Number".into(),
        address: "<internal>".into(),
        type_text: "Int".into(),
        connection: None,
        internal: true,
    }];
    report.tags.renamed = 1;
    report.tags.renamed_rows = vec![sclbench_cli::hmi::diff::RenamedRow {
        old: "Old".into(),
        new: "New".into(),
        address: "DB1.DBW2".into(),
        type_text: "Int".into(),
        connection: Some("PLC".into()),
    }];
    report.text_lists.only_in_project = 1;
    report.text_lists.only_in_project_rows = vec![ListSummary {
        index: 0,
        name: Some("Unused".into()),
        tag: Some("T".into()),
        address: Some("DB1.DBW0".into()),
        entries: 3,
    }];
    report.text_lists.entries_differ = 1;
    report.text_lists.differ_rows = vec![ListDifferRow {
        name: "Used".into(),
        a: ListSummary {
            index: 0,
            name: Some("Used".into()),
            tag: Some("T".into()),
            address: Some("DB1.DBW0".into()),
            entries: 1,
        },
        b: ListSummary {
            index: 0,
            name: None,
            tag: Some("T".into()),
            address: Some("DB1.DBW0".into()),
            entries: 1,
        },
        entries: vec![EntryDiff {
            value: "0".into(),
            a: Some(vec![text_value("de-DE", "Alt")]),
            b: Some(vec![text_value("de-DE", "Neu")]),
        }],
    }];
    report.differs = true;
    report.events = Some(EventDiff {
        in_both: 1,
        only_a: 0,
        only_b: 0,
        differs: 1,
        rows: vec![EventRow {
            screen: Some("screen 1 Main".into()),
            key: "F2".into(),
            trigger: "press (event 1)".into(),
            a: Some("ActivateScreen(One)".into()),
            b: Some("ActivateScreen(Two)".into()),
        }],
        unread_a: 1,
        unread_b: 1,
        unread_sections: BTreeSet::from(["FUNC_SETSYSVAR".to_owned()]),
    });
    let view = checked_view(&report);
    let tags = section(&view, SectionId::Tags);
    // Two only in A and one renamed, minus one internal not counted.
    assert_eq!(tags.count, 2);
    assert!(tags.rows.iter().any(|row| row.title == "Screen Number"
        && !row.counts
        && row.pill == Pill::Internal
        && row.pill.label() == "internal"));
    let texts = section(&view, SectionId::TextLists);
    assert_eq!(texts.count, 1);
    let project_only = texts
        .rows
        .iter()
        .find(|row| row.pill == Pill::ProjectOnly)
        .unwrap();
    assert!(!project_only.counts);
    assert_eq!(project_only.pill.label(), "project only");
    assert!(project_only.subtitle.contains("only in the .hmi project"));
    let differ = texts
        .rows
        .iter()
        .find(|row| row.pill == Pill::Changed)
        .unwrap();
    let field = differ.fields.iter().find(|f| f.name == "Value 0").unwrap();
    assert!(field.a.as_deref().unwrap().contains("Alt"));
    assert!(field.b.as_deref().unwrap().contains("Neu"));
    let events = section(&view, SectionId::Events);
    assert_eq!(events.count, 1);
    let event_field = events.rows[0]
        .fields
        .iter()
        .find(|f| f.name == "Action(s)")
        .unwrap();
    assert_eq!(event_field.a.as_deref(), Some("ActivateScreen(One)"));
    assert_eq!(event_field.b.as_deref(), Some("ActivateScreen(Two)"));
}

fn text_value(language: &str, text: &str) -> TextRow {
    TextRow {
        lcid: Some(0x0407),
        language: language.into(),
        text: text.into(),
    }
}

#[test]
fn screens_limits_and_recipes_come_from_structured_report_rows() {
    let mut report = base_report();
    report.screens = Some(ScreenDiff {
        in_both: 1,
        only_a: 0,
        only_b: 1,
        differs: 1,
        only_a_rows: Vec::new(),
        only_b_rows: vec![sclbench_cli::hmi::diff::ScreenRow {
            number: Some(2),
            name: "Drive".into(),
            width: 320,
            height: 240,
            widgets: 4,
        }],
        differ_rows: vec![ScreenFieldDiff {
            number: Some(1),
            name: "Main".into(),
            fields: vec![FieldPair {
                name: "widget VIEW_OUT caption".into(),
                a: "Old".into(),
                b: "New".into(),
            }],
        }],
        pairs: Vec::new(),
        widgets_paired_in_order: 0,
        widget_pairs: Vec::new(),
    });
    report.limits = Some(LimitDiff {
        in_both: 0,
        only_a: 1,
        only_b: 0,
        only_in_project: 0,
        only_in_project_rows: Vec::new(),
        differs: 1,
        only_a_rows: vec![LimitRow {
            name: Some("Level".into()),
            tag: Some("T".into()),
            address: Some("DB1.DBW0".into()),
            value_type: 2,
            min: 0,
            max: 10,
            range: "0..10".into(),
            auth_level: None,
        }],
        only_b_rows: Vec::new(),
        differ_rows: vec![LimitFieldDiff {
            name: Some("Speed".into()),
            fields: vec![FieldPair {
                name: "range".into(),
                a: "0..10".into(),
                b: "0..20".into(),
            }],
        }],
    });
    report.differs = true;
    let view = checked_view(&report);
    assert_eq!(view.verdict.kind, VerdictKind::Difference);
    let screens = section(&view, SectionId::Screens);
    assert_eq!(screens.count, 2);
    assert!(
        screens
            .rows
            .iter()
            .any(|row| row.title == "[2] Drive" && row.pill == Pill::OnlyB)
    );
    let changed = screens
        .rows
        .iter()
        .find(|row| row.title == "[1] Main")
        .unwrap();
    assert_eq!(changed.fields[0].name, "Widget VIEW_OUT caption");
    let limits = section(&view, SectionId::Limits);
    assert_eq!(limits.count, 2);
    assert!(
        limits
            .rows
            .iter()
            .any(|row| row.title == "Level" && row.pill == Pill::OnlyA)
    );
}

#[test]
fn late_results_of_an_older_pair_are_dropped() {
    let store = PathBuf::from("/tmp/plant.sclb");
    let mut state = PanelDiffState::new(store.clone(), vec!["Panel1".into(), "Panel2".into()]);
    assert_eq!(state.a.name(), "Panel1");
    assert_eq!(state.b.name(), "Panel2");
    assert!(state.can_read());

    let (first, _, _) = state.begin_read().unwrap();
    assert!(matches!(state.status, Status::Loading));
    state.set_path(SlotSide::A, PathBuf::from("/tmp/a.fwx"));
    assert!(matches!(state.status, Status::Idle));
    assert!(!state.finish_read(first, Ok(base_report())));
    assert!(matches!(state.status, Status::Idle));

    let (second, _, _) = state.begin_read().unwrap();
    assert!(!state.finish_read(first, Ok(base_report())));
    assert!(matches!(state.status, Status::Loading));
    assert!(state.finish_read(second, Ok(project_panel_report())));
    assert!(matches!(state.status, Status::Ready(_)));
    assert!(
        state
            .view()
            .is_some_and(|view| view.verdict.kind == VerdictKind::Partial)
    );

    let (third, _, _) = state.begin_read().unwrap();
    assert!(!state.finish_read(
        third.wrapping_sub(1),
        Err(CompareError {
            side: CompareSide::A,
            message: "old".into(),
        }),
    ));
    assert!(matches!(state.status, Status::Loading));
}

#[test]
fn errors_name_the_slot_and_rows_navigate_by_diff() {
    let store = PathBuf::from("/tmp/plant.sclb");
    let mut state = PanelDiffState::new(store, Vec::new());
    state.set_path(SlotSide::A, PathBuf::from("/tmp/a.fwx"));
    state.set_path(SlotSide::B, PathBuf::from("/tmp/b.fwx"));
    let (generation, _, _) = state.begin_read().unwrap();
    assert!(state.finish_read(
        generation,
        Err(CompareError {
            side: CompareSide::B,
            message: "/tmp/b.fwx: broken backup".into(),
        })
    ));
    assert!(matches!(
        &state.status,
        Status::Error(ErrorView { slot: SlotSide::B, message }) if message.contains("broken")
    ));

    let mut report = base_report();
    report.tags.only_a = 1;
    report.tags.only_a_rows = vec![TagRow {
        name: "Start".into(),
        address: "DB1.DBX0.0".into(),
        type_text: "Bool".into(),
        connection: None,
        internal: false,
    }];
    report.tags.internal_only_a = 1;
    report.tags.internal_only_a_rows = vec![TagRow {
        name: "Screen Number".into(),
        address: "<internal>".into(),
        type_text: "Int".into(),
        connection: None,
        internal: true,
    }];
    report.tags.address_differs = 1;
    report.tags.address_rows = vec![FieldPair {
        name: "Run".into(),
        a: "DB1.DBX1.0".into(),
        b: "DB1.DBX2.0".into(),
    }];
    report.differs = true;
    let (generation, _, _) = state.begin_read().unwrap();
    assert!(state.finish_read(generation, Ok(report)));
    state.select_section(SectionId::Tags);
    assert!(state.next_diff(true));
    let first = state.selected;
    assert_eq!(
        state
            .active_section()
            .and_then(|section| section.rows.get(first))
            .map(|row| row.title.as_str()),
        Some("Start")
    );
    assert!(!state.next_diff(true));
    assert_eq!(first, state.selected);
    assert!(state.next_diff(false));
    assert_eq!(state.selected, 0);
    state.move_row(-10);
    assert_eq!(state.selected, 0);
}

#[test]
fn filter_matches_names_addresses_and_values_and_n_p_walk_only_visible_rows() {
    let mut report = base_report();
    report.tags.only_a = 3;
    report.tags.only_a_rows = vec![
        TagRow {
            name: "PumpStart".into(),
            address: "DB1.DBX0.0".into(),
            type_text: "Bool".into(),
            connection: None,
            internal: false,
        },
        TagRow {
            name: "ValveOpen".into(),
            address: "DB1.DBX1.0".into(),
            type_text: "Bool".into(),
            connection: None,
            internal: false,
        },
        TagRow {
            name: "Heater".into(),
            address: "DB2.DBX0.0".into(),
            type_text: "Bool".into(),
            connection: None,
            internal: false,
        },
    ];
    report.tags.address_differs = 1;
    report.tags.address_rows = vec![FieldPair {
        name: "PumpSpeed".into(),
        a: "DB1.DBW1".into(),
        b: "DB1.DBW2".into(),
    }];
    report.differs = true;
    let mut state = PanelDiffState::new(PathBuf::from("/tmp/plant.sclb"), Vec::new());
    state.set_path(SlotSide::A, PathBuf::from("/tmp/a.fwx"));
    state.set_path(SlotSide::B, PathBuf::from("/tmp/b.fwx"));
    let (generation, _, _) = state.begin_read().unwrap();
    assert!(state.finish_read(generation, Ok(report)));
    state.select_section(SectionId::Tags);
    let all = state.active_section().unwrap().rows.len();
    assert!(all >= 4);
    assert_eq!(state.visible_row_count(), all);

    state.set_filter("valve");
    assert_eq!(state.filter(), "valve");
    assert_eq!(state.visible_row_count(), 1);
    assert_eq!(state.selected_row().unwrap().title, "ValveOpen");

    state.set_filter("db2");
    assert_eq!(state.visible_row_count(), 1);
    assert_eq!(state.selected_row().unwrap().title, "Heater");

    state.set_filter("DB1.DBW2");
    assert_eq!(state.visible_row_count(), 1);
    assert_eq!(state.selected_row().unwrap().title, "PumpSpeed");
    state.move_row(-10);
    assert_eq!(state.selected_row().unwrap().title, "PumpSpeed");
    state.move_row(10);
    assert_eq!(state.selected_row().unwrap().title, "PumpSpeed");
    assert!(state.next_diff(true));
    assert_eq!(state.selected_row().unwrap().title, "PumpSpeed");

    state.set_filter("db1");
    assert_eq!(state.visible_row_count(), 3);
    state.move_row(-10);
    let first = state.selected_row().unwrap().title.clone();
    let mut seen = vec![first];
    for _ in 0..2 {
        assert!(state.next_diff(true));
        let title = state.selected_row().unwrap().title.clone();
        assert!(!seen.contains(&title), "{title} repeated in {seen:?}");
        seen.push(title);
    }
    assert_eq!(seen.len(), 3);
    assert!(state.next_diff(true));
    assert_eq!(state.selected_row().unwrap().title, seen[0]);
    assert!(state.next_diff(false));
    assert_eq!(state.selected_row().unwrap().title, seen[2]);

    state.set_filter("no such row");
    assert_eq!(state.visible_row_count(), 0);
    assert!(state.selected_row().is_none());
    assert!(!state.next_diff(true));
    assert!(state.clear_filter());
    assert_eq!(state.visible_row_count(), all);
    assert!(!state.clear_filter());
    assert_eq!(state.filter(), "");
}

#[test]
fn two_thousand_rows_are_one_section_of_the_shared_view() {
    let mut report = base_report();
    report.tags.only_a = 2000;
    report.tags.only_a_rows = (0..2000)
        .map(|index| TagRow {
            name: format!("Tag{index:04}"),
            address: format!("DB1.DBW{}", index * 2),
            type_text: "Int".into(),
            connection: Some("PLC".into()),
            internal: false,
        })
        .collect();
    report.differs = true;
    let view = checked_view(&report);
    let tags = section(&view, SectionId::Tags);
    assert_eq!(tags.count, 2000);
    assert_eq!(tags.rows.len(), 2000);
    assert_eq!(tags.rows[0].title, "Tag0000");
    assert_eq!(tags.rows[1999].title, "Tag1999");
}

#[test]
fn unrelated_verdict_says_common_tags_plainly_and_keeps_not_compared() {
    let mut zero = base_report();
    zero.alike.tags_a = 5;
    zero.alike.tags_b = 5;
    zero.alike.tags_in_both = 0;
    zero.alike.different_projects = true;
    zero.not_compared = vec![NotCompared {
        what: "pictures and dynamic links".into(),
        only_in: None,
        sections: vec![],
    }];
    let view = checked_view(&zero);
    assert_eq!(view.verdict.kind, VerdictKind::Unrelated);
    assert!(
        view.verdict
            .main
            .contains("no tags in common (5 in A, 5 in B)"),
        "{}",
        view.verdict.main
    );
    assert!(
        view.verdict
            .sub
            .lines()
            .any(|line| line == "Not compared: 1 item."),
        "{}",
        view.verdict.sub
    );
    assert_eq!(
        view.verdict.not_compared,
        vec!["pictures and dynamic links"]
    );

    let mut some = base_report();
    some.alike.tags_a = 7;
    some.alike.tags_b = 6;
    some.alike.tags_in_both = 2;
    some.alike.different_projects = true;
    let view = checked_view(&some);
    assert!(
        view.verdict
            .main
            .contains("only 2 tags in common (7 in A, 6 in B)"),
        "{}",
        view.verdict.main
    );
}

#[test]
fn skipped_records_are_shown_and_keep_the_verdict_from_equal() {
    let mut report = base_report();
    report.not_understood = vec![
        sclbench_cli::hmi::diff::NotUnderstoodRow {
            side: "A",
            kind: "tag",
            number: Some(0),
            name: Some("Bad".into()),
            section: None,
            reason: "address: unknown".into(),
        },
        sclbench_cli::hmi::diff::NotUnderstoodRow {
            side: "B",
            kind: "alarm",
            number: Some(7),
            name: None,
            section: None,
            reason: "trigger: no trigger bit is recorded".into(),
        },
        sclbench_cli::hmi::diff::NotUnderstoodRow {
            side: "B",
            kind: "text list",
            number: Some(1),
            name: Some("List".into()),
            section: None,
            reason: "range 0..=1: text missing".into(),
        },
    ];
    let view = checked_view(&report);
    for (id, expected, reason) in [
        (
            SectionId::Tags,
            "1 not understood (A 1, B 0)",
            "address: unknown",
        ),
        (
            SectionId::Alarms,
            "1 not understood (A 0, B 1)",
            "trigger: no trigger bit is recorded",
        ),
        (
            SectionId::TextLists,
            "1 not understood (A 0, B 1)",
            "range 0..=1: text missing",
        ),
    ] {
        let section = section(&view, id);
        assert_eq!(section.skipped.as_deref(), Some(expected), "{id:?}");
        let row = section
            .rows
            .iter()
            .find(|row| row.pill == Pill::NotUnderstood)
            .unwrap_or_else(|| panic!("{id:?} has no skipped row"));
        assert!(!row.counts);
        assert!(row.subtitle.contains(reason), "{}", row.subtitle);
        assert!(row.fields.iter().any(|field| field.name == "Reason"
            && (field.a.as_deref() == Some(reason) || field.b.as_deref() == Some(reason))));
    }
    assert_eq!(view.verdict.kind, VerdictKind::Partial);
    assert!(!view.verdict.main.contains("equal"));
    assert!(
        view.verdict
            .sub
            .lines()
            .any(|line| line == "Not understood: 3 (A 1, B 2)."),
        "{}",
        view.verdict.sub
    );
}

#[test]
fn differing_and_near_lists_show_each_sides_own_name_tag_address_and_entries() {
    let mut report = base_report();
    report.text_lists.probably = 1;
    report.text_lists.probably_rows = vec![sclbench_cli::hmi::diff::ProbablyRow {
        side: "B",
        list: ListSummary {
            index: 0,
            name: None,
            tag: Some("PanelTag".into()),
            address: Some("DB2.DBW4".into()),
            entries: 4,
        },
        name: Some("Choice".into()),
        other: Some(ListSummary {
            index: 0,
            name: Some("Choice".into()),
            tag: Some("ProjectTag".into()),
            address: Some("DB1.DBW0".into()),
            entries: 2,
        }),
        entries: Vec::new(),
    }];
    report.text_lists.entries_differ = 1;
    report.text_lists.differ_rows = vec![ListDifferRow {
        name: "Used".into(),
        a: ListSummary {
            index: 0,
            name: Some("Used".into()),
            tag: Some("TagA".into()),
            address: Some("DB1.DBW0".into()),
            entries: 1,
        },
        b: ListSummary {
            index: 0,
            name: Some("Used".into()),
            tag: Some("TagB".into()),
            address: Some("DB9.DBW2".into()),
            entries: 3,
        },
        entries: Vec::new(),
    }];
    report.differs = true;
    let view = checked_view(&report);
    let texts = section(&view, SectionId::TextLists);
    fn field<'a>(row: &'a Row, name: &str) -> &'a DetailField {
        row.fields
            .iter()
            .find(|field| field.name == name)
            .unwrap_or_else(|| panic!("no field {name} in {}", row.title))
    }
    let near = texts
        .rows
        .iter()
        .find(|row| row.title.contains("Choice"))
        .unwrap();
    assert_eq!(field(near, "List name").a.as_deref(), Some("Choice"));
    assert_eq!(field(near, "List name").b.as_deref(), Some("(unnamed)"));
    assert_eq!(field(near, "Tag").a.as_deref(), Some("ProjectTag"));
    assert_eq!(field(near, "Tag").b.as_deref(), Some("PanelTag"));
    assert_eq!(field(near, "Address").a.as_deref(), Some("DB1.DBW0"));
    assert_eq!(field(near, "Address").b.as_deref(), Some("DB2.DBW4"));
    assert_eq!(field(near, "Entries").a.as_deref(), Some("2"));
    assert_eq!(field(near, "Entries").b.as_deref(), Some("4"));

    let differ = texts.rows.iter().find(|row| row.title == "Used").unwrap();
    assert_eq!(field(differ, "Tag").a.as_deref(), Some("TagA"));
    assert_eq!(field(differ, "Tag").b.as_deref(), Some("TagB"));
    assert_eq!(field(differ, "Address").a.as_deref(), Some("DB1.DBW0"));
    assert_eq!(field(differ, "Address").b.as_deref(), Some("DB9.DBW2"));
    assert_eq!(field(differ, "Entries").a.as_deref(), Some("1"));
    assert_eq!(field(differ, "Entries").b.as_deref(), Some("3"));
}

#[test]
fn one_changed_tag_or_alarm_is_one_row_and_project_internal_tags_count() {
    let mut report = base_report();
    report.tags.address_differs = 1;
    report.tags.address_rows = vec![FieldPair {
        name: "Run".into(),
        a: "DB1.DBX0.0".into(),
        b: "DB1.DBX0.1".into(),
    }];
    report.tags.type_differs = 1;
    report.tags.type_rows = vec![FieldPair {
        name: "Run".into(),
        a: "Bool".into(),
        b: "Int".into(),
    }];
    report.tags.only_a = 1;
    report.tags.only_a_rows = vec![TagRow {
        name: "Empty_Int".into(),
        address: "<Internal HMI>".into(),
        type_text: "String".into(),
        connection: None,
        internal: true,
    }];
    report.alarms.trigger_differs = 1;
    report.alarms.trigger_rows = vec![sclbench_cli::hmi::diff::AlarmFieldDiff {
        number: 7,
        a: Some("DB1.DBX0.0".into()),
        b: Some("DB1.DBX0.1".into()),
    }];
    report.alarms.acknowledge_differs = 1;
    report.alarms.acknowledge_rows = vec![sclbench_cli::hmi::diff::AlarmFieldDiff {
        number: 7,
        a: Some("DB1.DBX0.2".into()),
        b: Some("DB1.DBX0.3".into()),
    }];
    report.alarms.text_differs = 1;
    report.alarms.text_rows = vec![sclbench_cli::hmi::diff::AlarmTextDiff {
        number: 7,
        lcid: Some(1031),
        language: "de-DE".into(),
        a: Some("Old".into()),
        b: Some("New".into()),
    }];
    report.differs = true;
    let view = checked_view(&report);
    let tags = section(&view, SectionId::Tags);
    assert_eq!(
        tags.count, 2,
        "one changed tag row and one project-internal tag"
    );
    let changed_tag = tags.rows.iter().find(|row| row.title == "Run").unwrap();
    assert!(changed_tag.counts);
    assert_eq!(changed_tag.pill, Pill::Changed);
    let project_internal = tags
        .rows
        .iter()
        .find(|row| row.title == "Empty_Int")
        .unwrap();
    assert!(project_internal.counts);
    assert_eq!(project_internal.pill, Pill::OnlyA);
    assert!(project_internal.subtitle.contains("only in A"));
    assert!(!project_internal.subtitle.contains("not counted"));

    let alarms = section(&view, SectionId::Alarms);
    assert_eq!(alarms.count, 1, "one alarm row with three changed fields");
    let alarm = &alarms.rows[0];
    assert!(alarm.counts);
    assert_eq!(alarm.title, "Alarm 7");
    assert!(
        view.verdict.main.contains("2 tags, 1 alarm"),
        "{}",
        view.verdict.main
    );
}

#[test]
fn one_tag_is_written_as_one_tag_in_the_slot_line() {
    let mut state = PanelDiffState::new(PathBuf::from("/tmp/plant.sclb"), Vec::new());
    state.set_path(SlotSide::A, PathBuf::from("/tmp/a.fwx"));
    state.set_path(SlotSide::B, PathBuf::from("/tmp/b.fwx"));
    let (generation, _, _) = state.begin_read().unwrap();
    let mut report = base_report();
    report.alike.tags_a = 1;
    report.alike.tags_b = 2;
    assert!(state.finish_read(generation, Ok(report)));
    assert!(state.a.meta.ends_with("1 tag"), "{}", state.a.meta);
    assert!(state.b.meta.ends_with("2 tags"), "{}", state.b.meta);
}

#[test]
fn choosing_a_kept_panel_closes_the_menu_and_escape_closes_only_the_menu() {
    let mut state = PanelDiffState::new(
        PathBuf::from("/tmp/plant.sclb"),
        vec!["Panel1".into(), "Panel2".into()],
    );
    state.set_kept_menu(Some(SlotSide::B));
    assert_eq!(state.kept_menu, Some(SlotSide::B));
    assert!(state.close_kept_menu());
    assert_eq!(state.kept_menu, None);
    assert!(!state.close_kept_menu());

    state.set_kept_menu(Some(SlotSide::A));
    state.set_kept(SlotSide::A, "Panel2");
    assert_eq!(state.kept_menu, None);
}

#[test]
fn a_failed_browse_reports_the_error_and_clears_on_the_next_choice() {
    let mut state = PanelDiffState::new(PathBuf::from("/tmp/plant.sclb"), Vec::new());
    assert!(state.browse_error.is_none());
    state.browse_failed(SlotSide::B, "portal unavailable");
    let error = state.browse_error.as_ref().unwrap();
    assert_eq!(error.slot, SlotSide::B);
    assert_eq!(error.message, "portal unavailable");
    state.set_path(SlotSide::B, PathBuf::from("/tmp/b.fwx"));
    assert!(state.browse_error.is_none());
    state.browse_failed(SlotSide::A, "again");
    state.clear_browse_error();
    assert!(state.browse_error.is_none());
}

#[test]
fn spaces_only_texts_are_quoted_with_visible_whitespace() {
    assert_eq!(super::sections::quote_visible_spaces("Alpha"), "\"Alpha\"");
    assert_eq!(
        super::sections::quote_visible_spaces("Alpha "),
        "\"Alpha·\""
    );
    assert_eq!(
        super::sections::quote_visible_spaces(" Al pha  x "),
        "\"·Al pha··x·\""
    );

    let mut report = base_report();
    report.alarms.spaces_only = 1;
    report.alarms.spaces_only_rows = vec![sclbench_cli::hmi::diff::AlarmTextDiff {
        number: 7,
        lcid: Some(0x0407),
        language: "de-DE".into(),
        a: Some("Alpha".into()),
        b: Some("Alpha ".into()),
    }];
    report.differs = true;
    let view = checked_view(&report);
    let alarms = section(&view, SectionId::Alarms);
    let field = alarms.rows[0]
        .fields
        .iter()
        .find(|field| field.name.contains("spaces only"))
        .unwrap();
    assert_eq!(field.a.as_deref(), Some("\"Alpha\""));
    assert_eq!(field.b.as_deref(), Some("\"Alpha·\""));
}

#[test]
fn project_only_limits_are_shown_un_counted_on_the_project_side() {
    for project_a in [true, false] {
        let mut report = project_panel_report();
        if !project_a {
            std::mem::swap(&mut report.a, &mut report.b);
        }
        report.limits = Some(LimitDiff {
            in_both: 0,
            only_a: 0,
            only_b: 0,
            only_in_project: 1,
            differs: 0,
            only_a_rows: Vec::new(),
            only_b_rows: Vec::new(),
            only_in_project_rows: vec![LimitRow {
                name: Some("Unused_Limit".into()),
                tag: Some("Unused_Tag".into()),
                address: Some("DB10.DBW4".into()),
                value_type: 2,
                min: 0,
                max: 100,
                range: "0..100".into(),
                auth_level: Some(1),
            }],
            differ_rows: Vec::new(),
        });
        let view = checked_view(&report);
        let limits = section(&view, SectionId::Limits);
        assert_eq!(limits.count, 0);
        assert_eq!(limits.rows.len(), 1);
        let row = &limits.rows[0];
        assert_eq!(row.title, "Unused_Limit");
        assert_eq!(row.pill, Pill::ProjectOnly);
        assert!(!row.counts);
        assert_eq!(
            row.note.as_deref(),
            Some(
                "The panel has no such limit and no screen that was read uses the tag, so it is neither equal nor different."
            )
        );
        let tag = row.fields.iter().find(|field| field.name == "Tag").unwrap();
        if project_a {
            assert_eq!(tag.a.as_deref(), Some("Unused_Tag"));
            assert!(tag.b.is_none());
        } else {
            assert!(tag.a.is_none());
            assert_eq!(tag.b.as_deref(), Some("Unused_Tag"));
        }
        let mut state = PanelDiffState::new(PathBuf::from("/tmp/plant.sclb"), Vec::new());
        state.set_path(SlotSide::A, PathBuf::from("/tmp/a.hmi"));
        state.set_path(SlotSide::B, PathBuf::from("/tmp/b.fwx"));
        let (generation, _, _) = state.begin_read().unwrap();
        assert!(state.finish_read(generation, Ok(report)));
        state.select_section(SectionId::Limits);
        state.select_row(0);
        assert_eq!(
            state.selected_row().and_then(|row| row.note.as_deref()),
            row.note.as_deref()
        );
    }
}

#[test]
fn text_list_ranges_read_as_values_and_agree_with_the_entries_fields() {
    let mut report = base_report();
    report.text_lists.entries_differ = 1;
    report.text_lists.differ_rows = vec![ListDifferRow {
        name: "List_One".into(),
        a: ListSummary {
            index: 0,
            name: Some("List_One".into()),
            tag: None,
            address: None,
            entries: 1,
        },
        b: ListSummary {
            index: 0,
            name: Some("List_One".into()),
            tag: None,
            address: None,
            entries: 1,
        },
        entries: vec![
            EntryDiff {
                value: "range 0..=0".into(),
                a: Some(vec![text_value("de-DE", "Alt")]),
                b: Some(vec![text_value("de-DE", "Neu")]),
            },
            EntryDiff {
                value: "range 1..=2".into(),
                a: Some(vec![text_value("de-DE", "Start")]),
                b: None,
            },
        ],
    }];
    report.differs = true;
    let view = checked_view(&report);
    let texts = section(&view, SectionId::TextLists);
    let differ = texts
        .rows
        .iter()
        .find(|row| row.title == "List_One")
        .unwrap();
    assert!(differ.fields.iter().any(|field| field.name == "Value 0"));
    assert!(
        differ
            .fields
            .iter()
            .any(|field| field.name == "Values 1 to 2")
    );
    assert!(!differ.fields.iter().any(|field| field.name.contains("..=")));
    let entries = differ
        .fields
        .iter()
        .find(|field| field.name == "Entries")
        .unwrap();
    assert_eq!(entries.a.as_deref(), Some("1"));
    assert_eq!(entries.b.as_deref(), Some("1"));
    assert!(
        differ.subtitle.contains("1 entry in A, 1 entry in B"),
        "{}",
        differ.subtitle
    );
    assert!(
        differ.subtitle.contains("2 values differ"),
        "{}",
        differ.subtitle
    );
}

#[test]
fn one_row_and_missing_list_fields_are_not_plural_or_highlighted() {
    let mut report = base_report();
    report.text_lists.only_a = 1;
    report.text_lists.only_a_rows = vec![ListSummary {
        index: 0,
        name: Some("List_One".into()),
        tag: None,
        address: None,
        entries: 1,
    }];
    report.text_lists.only_b = 1;
    report.text_lists.only_b_rows = vec![ListSummary {
        index: 0,
        name: Some("Other".into()),
        tag: None,
        address: None,
        entries: 1,
    }];
    report.screens = Some(ScreenDiff {
        in_both: 0,
        only_a: 0,
        only_b: 1,
        differs: 1,
        only_a_rows: Vec::new(),
        only_b_rows: vec![sclbench_cli::hmi::diff::ScreenRow {
            number: Some(2),
            name: "Drive".into(),
            width: 320,
            height: 240,
            widgets: 1,
        }],
        differ_rows: Vec::new(),
        pairs: Vec::new(),
        widgets_paired_in_order: 0,
        widget_pairs: Vec::new(),
    });
    report.differs = true;
    let view = checked_view(&report);
    let texts = section(&view, SectionId::TextLists);
    for row in &texts.rows {
        assert!(row.subtitle.contains("1 entry"), "{}", row.subtitle);
        assert!(!row.subtitle.contains("1 entries"), "{}", row.subtitle);
        assert!(
            !row.fields
                .iter()
                .any(|field| field.a.is_none() && field.b.is_none()),
            "both absent fields should not be listed: {row:?}"
        );
        for field in &row.fields {
            assert!(!(field.a.is_none() && field.b.is_none() && field.differs));
        }
    }
    let screens = section(&view, SectionId::Screens);
    assert!(screens.rows[0].subtitle.contains("1 widget"));
    assert!(!screens.rows[0].subtitle.contains("1 widgets"));
}

#[test]
fn same_file_is_named_once_in_the_verdict_and_device_is_not_repeated_in_a_slot() {
    let mut same = base_report();
    same.b.path = same.a.path.clone();
    let view = checked_view(&same);
    assert_eq!(view.verdict.kind, VerdictKind::Equal);
    assert_eq!(view.verdict.sub, "A and B are the same file.");

    let mut state = PanelDiffState::new(PathBuf::from("/tmp/plant.sclb"), Vec::new());
    state.set_path(SlotSide::A, PathBuf::from("/tmp/a.fwx"));
    state.set_path(SlotSide::B, PathBuf::from("/tmp/b.fwx"));
    let (generation, _, _) = state.begin_read().unwrap();
    let mut report = base_report();
    report.a.format_text = "PDATA.FWX panel (device Demo Panel)".into();
    report.a.device = Some("Demo Panel".into());
    assert!(state.finish_read(generation, Ok(report)));
    assert_eq!(
        state.a.meta.matches("Demo Panel").count(),
        1,
        "{}",
        state.a.meta
    );
}

#[test]
fn failed_read_clears_only_the_failing_slots_metadata() {
    let mut state = PanelDiffState::new(PathBuf::from("plant.sclb"), vec!["a".into(), "b".into()]);
    let (generation, _, _) = state.begin_read().expect("begin");
    assert!(state.finish_read(generation, Ok(base_report())));
    assert!(!state.a.meta.is_empty());
    assert!(!state.b.meta.is_empty());
    let expected_a = state.a.meta.clone();

    let (gen2, _, _) = state.begin_read().expect("begin 2");
    assert!(state.finish_read(
        gen2,
        Err(CompareError {
            side: CompareSide::B,
            message: "No such file or directory".into(),
        })
    ));
    assert_eq!(state.a.meta, expected_a);
    assert!(state.b.meta.is_empty());
}

#[test]
fn plain_error_message_hides_cli_commands() {
    let raw = "file.fwx: ProSave image contains no recognized flash sectors; a WinCC flexible .hmi project database is kept whole by `hmi add` and read by `hmi show`";
    let shown = super::state::plain_error_message(raw);
    assert!(!shown.contains("hmi add"), "{shown}");
    assert!(!shown.contains("hmi show"), "{shown}");
    assert!(shown.contains(".hmi project database"), "{shown}");
}

#[test]
fn swap_during_read_drops_late_answer_of_old_generation() {
    let mut state = PanelDiffState::new(PathBuf::from("plant.sclb"), vec!["a".into(), "b".into()]);
    let (old_gen, old_a, old_b) = state.begin_read().expect("begin old");
    state.swap_slots();
    let (new_gen, new_a, new_b) = state.begin_read().expect("begin new");
    assert_ne!(old_gen, new_gen);
    assert_eq!(old_a, new_b);
    assert_eq!(old_b, new_a);
    assert!(!state.finish_read(old_gen, Ok(base_report())));
    assert!(matches!(state.status, Status::Loading));
    assert!(state.finish_read(new_gen, Ok(base_report())));
    assert!(matches!(state.status, Status::Ready(_)));
}

#[test]
fn keys_and_buttons_wording_and_key_first_row_titles() {
    let mut report = base_report();
    report.events = Some(EventDiff {
        in_both: 0,
        only_a: 1,
        only_b: 0,
        differs: 1,
        rows: vec![EventRow {
            screen: Some("screen 14 Valve_Status".into()),
            key: "F3".into(),
            trigger: "press (event 1)".into(),
            a: Some("SetBit(Valve_Open)".into()),
            b: Some("ResetBit(Valve_Open)".into()),
        }],
        unread_a: 0,
        unread_b: 0,
        unread_sections: BTreeSet::new(),
    });
    report.differs = true;
    assert_eq!(SectionId::Events.title(), "Keys and buttons");
    let view = checked_view(&report);
    assert!(
        view.verdict.main.contains("1 key and button action."),
        "{}",
        view.verdict.main
    );
    let events = section(&view, SectionId::Events);
    assert_eq!(events.rows[0].title, "F3 press · screen 14 Valve_Status");

    report.events.as_mut().unwrap().only_a = 2;
    report.events.as_mut().unwrap().rows.push(EventRow {
        screen: None,
        key: "F1".into(),
        trigger: "release (event 3)".into(),
        a: Some("SetBit(Start)".into()),
        b: None,
    });
    let view = checked_view(&report);
    assert!(
        view.verdict.main.contains("2 key and button actions."),
        "{}",
        view.verdict.main
    );
    let events = section(&view, SectionId::Events);
    assert_eq!(events.rows[1].title, "F1 release · Global");
}

#[test]
fn escape_closes_open_details_before_the_window() {
    let mut state = PanelDiffState::new(PathBuf::from("/tmp/plant.sclb"), Vec::new());
    assert!(!state.close_open_details());
    state.section_note_open = true;
    state.not_compared_open = true;
    assert!(state.close_open_details());
    assert!(!state.section_note_open);
    assert!(state.not_compared_open);
    assert!(state.close_open_details());
    assert!(!state.not_compared_open);
    assert!(!state.close_open_details());
}

#[test]
fn filter_matches_umlauts_and_cyrillic_in_any_case() {
    let mut report = base_report();
    report.tags.only_a = 3;
    report.tags.only_a_rows = vec![
        TagRow {
            name: "Stra\u{00df}e".into(),
            address: "DB1.DBX0.0".into(),
            type_text: "Bool".into(),
            connection: None,
            internal: false,
        },
        TagRow {
            name: "\u{00dc}ber".into(),
            address: "DB1.DBX1.0".into(),
            type_text: "Bool".into(),
            connection: None,
            internal: false,
        },
        TagRow {
            name: "\u{041f}\u{0440}\u{0438}\u{0432}\u{0435}\u{0442}".into(),
            address: "DB1.DBX2.0".into(),
            type_text: "Bool".into(),
            connection: None,
            internal: false,
        },
    ];
    report.differs = true;
    let mut state = PanelDiffState::new(PathBuf::from("/tmp/plant.sclb"), Vec::new());
    state.set_path(SlotSide::A, PathBuf::from("/tmp/a.fwx"));
    state.set_path(SlotSide::B, PathBuf::from("/tmp/b.fwx"));
    let (generation, _, _) = state.begin_read().unwrap();
    assert!(state.finish_read(generation, Ok(report)));
    state.select_section(SectionId::Tags);

    state.set_filter("stra\u{00df}e");
    assert_eq!(state.visible_row_count(), 1);
    assert!(state.selected_row().unwrap().title.contains("\u{00df}"));

    state.set_filter("STRA\u{1e9e}E");
    assert_eq!(state.visible_row_count(), 1);

    state.set_filter("\u{00fc}ber");
    assert_eq!(state.visible_row_count(), 1);
    assert!(state.selected_row().unwrap().title.contains("\u{00dc}"));

    state.set_filter("\u{041f}\u{0420}\u{0418}\u{0412}\u{0415}\u{0422}");
    assert_eq!(state.visible_row_count(), 1);

    state.set_filter("\u{043f}\u{0440}\u{0438}\u{0432}\u{0435}\u{0442}");
    assert_eq!(state.visible_row_count(), 1);
}

#[test]
fn window_shows_wrapper_label_and_wrapper_not_compared_note() {
    let mut report = base_report();
    report.screens = Some(ScreenDiff {
        in_both: 1,
        only_a: 0,
        only_b: 0,
        differs: 1,
        only_a_rows: Vec::new(),
        only_b_rows: Vec::new(),
        differ_rows: vec![ScreenFieldDiff {
            number: Some(1),
            name: "Anim".into(),
            fields: vec![FieldPair {
                name: "widget VIEW_BUTTONS".into(),
                a: "VIEW_BUTTONS A04".into(),
                b: "VIEW_BUTTONS A04 | wrapper visible by Pump_On".into(),
            }],
        }],
        pairs: Vec::new(),
        widgets_paired_in_order: 0,
        widget_pairs: Vec::new(),
    });
    report.not_compared.push(NotCompared {
        what: "widget wrappers not compared (2 in B): movement 1, visibility 1".into(),
        only_in: Some("B"),
        sections: vec!["screens"],
    });
    report.differs = true;
    let view = checked_view(&report);
    let screens = view
        .sections
        .iter()
        .find(|section| section.id == SectionId::Screens)
        .expect("screens section");
    assert!(
        screens
            .note
            .as_deref()
            .is_some_and(|note| note.contains("widget wrappers not compared (2 in B)")),
        "{:?}",
        screens.note
    );
    let row = screens
        .rows
        .iter()
        .find(|row| row.title.contains("Anim"))
        .expect("screen difference row");
    assert!(
        row.fields.iter().any(|field| field
            .b
            .as_deref()
            .is_some_and(|b| b.contains("visible by Pump_On"))),
        "{:?}",
        row.fields
    );
}

#[test]
fn without_project_disables_kept_panels_with_reason() {
    let mut state = PanelDiffState::without_project();
    assert!(!state.has_project());
    assert!(state.a.source.is_none());
    assert!(state.b.source.is_none());
    assert!(state.kept_panels.is_empty());
    assert_eq!(
        state.project_picker_tooltip(),
        Some("Open a project to compare panels kept in it.")
    );
    // set_kept is a no-op without a project
    state.set_kept(SlotSide::A, "Panel1");
    assert!(state.a.source.is_none());
    // disk paths still work normally
    state.set_path(SlotSide::A, PathBuf::from("/tmp/a.hmi"));
    state.set_path(SlotSide::B, PathBuf::from("/tmp/b.fwx"));
    assert!(state.can_read());

    let with_empty_project = PanelDiffState::new(PathBuf::from("/tmp/p.sclb"), Vec::new());
    assert!(with_empty_project.has_project());
    assert_eq!(
        with_empty_project.project_picker_tooltip(),
        Some("No panels or .hmi projects are kept in this project yet.")
    );

    let with_kept = PanelDiffState::new(PathBuf::from("/tmp/p.sclb"), vec!["Panel1".into()]);
    assert!(with_kept.project_picker_tooltip().is_none());
}

#[test]
fn disk_folder_and_middle_shortening_handle_windows_and_cyrillic() {
    use sclbench_cli::hmi::diff::PanelSource;
    let mut slot = Slot {
        source: Some(PanelSource::path(PathBuf::from(
            "C:\\S7Proj\\sclb\\walk4\\\u{41f}\u{430}\u{43f}\u{43a}\u{430} \u{441} \u{43f}\u{440}\u{43e}\u{431}\u{435}\u{43b}\u{43e}\u{43c}\\\u{41f}\u{430}\u{43d}\u{435}\u{43b}\u{44c} \u{442}\u{435}\u{441}\u{442}.hmi",
        ))),
        meta: String::new(),
    };
    assert_eq!(
        slot.disk_folder().as_deref(),
        Some(
            "C:\\S7Proj\\sclb\\walk4\\\u{41f}\u{430}\u{43f}\u{43a}\u{430} \u{441} \u{43f}\u{440}\u{43e}\u{431}\u{435}\u{43b}\u{43e}\u{43c}"
        )
    );
    let short = shorten_middle(slot.disk_folder().as_deref().unwrap(), 24);
    assert!(short.chars().count() <= 24, "{short}");
    assert!(short.contains('…'), "{short}");
    assert!(short.starts_with(r"C:\S7Proj"), "{short}");
    assert!(
        short.ends_with("\u{43f}\u{440}\u{43e}\u{431}\u{435}\u{43b}\u{43e}\u{43c}"),
        "{short}"
    );

    // Drive root keeps trailing backslash
    slot.source = Some(PanelSource::path(PathBuf::from(r"C:\panel.fwx")));
    assert_eq!(slot.disk_folder().as_deref(), Some(r"C:\"));

    // POSIX root keeps leading slash
    slot.source = Some(PanelSource::path(PathBuf::from("/panel.fwx")));
    assert_eq!(slot.disk_folder().as_deref(), Some("/"));

    // Unchanged when already short
    assert_eq!(
        shorten_middle(
            "\u{41f}\u{430}\u{43f}\u{43a}\u{430} \u{442}\u{435}\u{441}\u{442}",
            20
        ),
        "\u{41f}\u{430}\u{43f}\u{43a}\u{430} \u{442}\u{435}\u{441}\u{442}"
    );

    // Kept panel has no disk folder
    slot.source = Some(PanelSource::kept(PathBuf::from("/tmp/p.sclb"), "P1"));
    assert_eq!(slot.disk_folder(), None);
}

#[test]
fn next_diff_crosses_sections_skips_empty_stops_at_ends_and_respects_filter() {
    let mut report = base_report();
    report.screens = Some(ScreenDiff {
        in_both: 0,
        only_a: 0,
        only_b: 1,
        differs: 0,
        only_a_rows: Vec::new(),
        only_b_rows: vec![sclbench_cli::hmi::diff::ScreenRow {
            number: Some(2),
            name: "Events2".into(),
            width: 320,
            height: 240,
            widgets: 12,
        }],
        differ_rows: Vec::new(),
        pairs: Vec::new(),
        widgets_paired_in_order: 0,
        widget_pairs: Vec::new(),
    });
    // Events section is empty between Screens and Tags
    report.tags.only_b = 2;
    report.tags.only_b_rows = vec![
        TagRow {
            name: "Alpha".into(),
            address: "DB1.DBW0".into(),
            type_text: "Word".into(),
            connection: None,
            internal: false,
        },
        TagRow {
            name: "Beta".into(),
            address: "DB1.DBW2".into(),
            type_text: "Word".into(),
            connection: None,
            internal: false,
        },
    ];
    report.differs = true;

    let mut state = PanelDiffState::without_project();
    state.set_path(SlotSide::A, PathBuf::from("/tmp/a.hmi"));
    state.set_path(SlotSide::B, PathBuf::from("/tmp/b.fwx"));
    let (generation, _, _) = state.begin_read().unwrap();
    assert!(state.finish_read(generation, Ok(report)));

    // Starts on Screens[0]
    assert_eq!(state.active, SectionId::Screens);
    assert_eq!(state.selected, 0);

    // P at the very start stays put
    assert!(!state.next_diff(false));
    assert_eq!(state.active, SectionId::Screens);
    assert_eq!(state.selected, 0);

    // N skips empty Events section and lands on Tags[0] ("Alpha")
    assert!(state.next_diff(true));
    assert_eq!(state.active, SectionId::Tags);
    assert_eq!(state.selected_row().unwrap().title, "Alpha");

    // N moves within Tags to Tags[1] ("Beta")
    assert!(state.next_diff(true));
    assert_eq!(state.active, SectionId::Tags);
    assert_eq!(state.selected_row().unwrap().title, "Beta");

    // N at the very end stays put
    assert!(!state.next_diff(true));
    assert_eq!(state.active, SectionId::Tags);
    assert_eq!(state.selected_row().unwrap().title, "Beta");

    // P goes back to Alpha, then skips empty Events back to Screens
    assert!(state.next_diff(false));
    assert_eq!(state.active, SectionId::Tags);
    assert_eq!(state.selected_row().unwrap().title, "Alpha");
    assert!(state.next_diff(false));
    assert_eq!(state.active, SectionId::Screens);
    assert_eq!(state.selected, 0);

    // With a filter active, N/P stays inside the active section
    state.select_section(SectionId::Tags);
    state.set_filter("Beta");
    assert_eq!(state.selected_row().unwrap().title, "Beta");
    assert!(state.next_diff(true));
    assert_eq!(state.active, SectionId::Tags);
    assert_eq!(state.selected_row().unwrap().title, "Beta");
    assert!(state.next_diff(false));
    assert_eq!(state.active, SectionId::Tags);
    assert_eq!(state.selected_row().unwrap().title, "Beta");
}
