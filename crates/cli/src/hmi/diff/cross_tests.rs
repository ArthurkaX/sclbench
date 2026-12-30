//! Synthetic comparisons of `.hmi` projects with panels and other projects.

use super::*;

#[test]
fn project_screens_use_panel_widget_kinds_and_names_are_never_a_difference() {
    let caption = loc(1031, "de-DE", "Start");
    let project_widget = |name: &str, text: &str| WidgetModel {
        kind: "TextField".into(),
        name: Some(name.into()),
        rect: Some(WidgetRect {
            x1: 4,
            y1: 5,
            x2: 100,
            y2: 25,
        }),
        captions: vec![loc(1031, "de-DE", text)],
        tag: None,
        layer: None,
        tag_known: true,
        text_list: None,
        events: Vec::new(),
        unread_events: Vec::new(),
        wraps: Vec::new(),
    };
    let panel_widget = WidgetModel {
        kind: "VIEW_OUT".into(),
        name: None,
        rect: Some(WidgetRect {
            x1: 4,
            y1: 5,
            x2: 100,
            y2: 25,
        }),
        captions: vec![caption],
        tag: None,
        layer: None,
        tag_known: true,
        text_list: Some(vec![entry(
            ListValue::Range { min: 0, max: 0 },
            vec![loc(1031, "de-DE", "List text")],
        )]),
        events: Vec::new(),
        unread_events: Vec::new(),
        wraps: Vec::new(),
    };
    let screen = |widgets: Vec<WidgetModel>| Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: widgets.len(),
        widget_details: widgets,
        events: Vec::new(),
    };
    let mut project = model(FormatKind::Project);
    project
        .screens
        .push(screen(vec![project_widget("OBJECT_1", "Start")]));
    let mut panel = model(FormatKind::Fwx);
    panel.screens.push(screen(vec![panel_widget]));
    for (a, b) in [(&project, &panel), (&panel, &project)] {
        let report = compare(a, b);
        assert!(!report.differs, "{report:?}");
        assert_eq!(report.exit_code, 0);
        let screens = report.screens.as_ref().unwrap();
        assert_eq!((screens.in_both, screens.differs), (1, 0));
    }

    let mut renamed = model(FormatKind::Project);
    renamed
        .screens
        .push(screen(vec![project_widget("OTHER_NAME", "Start")]));
    let report = compare(&project, &renamed);
    assert!(!report.differs);
    assert_eq!(report.screens.as_ref().unwrap().differs, 0);

    let mut changed = model(FormatKind::Project);
    changed
        .screens
        .push(screen(vec![project_widget("OBJECT_1", "Changed")]));
    let report = compare(&project, &changed);
    let fields = &report.screens.as_ref().unwrap().differ_rows[0].fields;
    assert!(
        fields
            .iter()
            .any(|field| field.name == "widget TextField \"OBJECT_1\" caption"),
        "{fields:?}"
    );
}

#[test]
fn project_screen_unsupported_panel_kinds_are_not_compared_not_only_in_b() {
    let project_widget = WidgetModel {
        kind: "TextField".into(),
        name: Some("OBJECT_1".into()),
        rect: Some(WidgetRect {
            x1: 0,
            y1: 0,
            x2: 20,
            y2: 10,
        }),
        captions: vec![loc(1031, "de-DE", "Start")],
        tag: None,
        layer: None,
        tag_known: true,
        text_list: None,
        events: Vec::new(),
        unread_events: Vec::new(),
        wraps: Vec::new(),
    };
    let ocx = WidgetModel {
        kind: "VIEW_OCX".into(),
        name: None,
        rect: Some(WidgetRect {
            x1: 30,
            y1: 0,
            x2: 80,
            y2: 30,
        }),
        captions: Vec::new(),
        tag: None,
        layer: None,
        tag_known: true,
        text_list: None,
        events: Vec::new(),
        unread_events: Vec::new(),
        wraps: Vec::new(),
    };
    let mut project = model(FormatKind::Project);
    project
        .screen_issues
        .insert("unsupported screen item \"GraphicView\"".into(), 1);
    project.screens.push(Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 1,
        widget_details: vec![project_widget],
        events: Vec::new(),
    });
    let mut panel = model(FormatKind::Fwx);
    panel.screens.push(Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 2,
        widget_details: vec![
            WidgetModel {
                kind: "VIEW_OUT".into(),
                name: None,
                rect: Some(WidgetRect {
                    x1: 0,
                    y1: 0,
                    x2: 20,
                    y2: 10,
                }),
                captions: vec![loc(1031, "de-DE", "Start")],
                tag: None,
                layer: None,
                tag_known: true,
                text_list: None,
                events: Vec::new(),
                unread_events: Vec::new(),
                wraps: Vec::new(),
            },
            ocx,
        ],
        events: Vec::new(),
    });
    let report = compare(&project, &panel);
    assert!(!report.differs);
    assert_eq!(report.screens.as_ref().unwrap().only_b, 0);
    let row = report
        .not_compared
        .iter()
        .find(|row| row.what.contains("VIEW_OCX"))
        .expect("unsupported panel widget row");
    assert_eq!(row.only_in, Some("B"));
    assert_eq!(row.sections, vec!["screens"]);
    assert!(row.what.contains("1 panel widgets"), "{}", row.what);
    let project_row = report
        .not_compared
        .iter()
        .find(|row| row.what.contains("GraphicView"))
        .expect("unsupported project widget row");
    assert_eq!(project_row.only_in, Some("A"));
    assert_eq!(project_row.sections, vec!["screens"]);

    let reverse = compare(&panel, &project);
    assert!(!reverse.differs);
    let row = reverse
        .not_compared
        .iter()
        .find(|row| row.what.contains("VIEW_OCX"))
        .expect("unsupported panel widget reverse row");
    assert_eq!(row.only_in, Some("A"));
    let project_row = reverse
        .not_compared
        .iter()
        .find(|row| row.what.contains("GraphicView"))
        .expect("unsupported project widget reverse row");
    assert_eq!(project_row.only_in, Some("B"));
}

fn raw_binding(
    key: &str,
    edge: &str,
    labels: &[&str],
    raw_actions: Vec<sclbench_hmi::Action>,
) -> EventBinding {
    EventBinding {
        key: key.into(),
        trigger: format!("{edge} (event 1)"),
        actions: labels.iter().map(|label| (*label).into()).collect(),
        raw_actions,
        unread_sections: Vec::new(),
    }
}

fn set_bit(name: &str) -> sclbench_hmi::Action {
    sclbench_hmi::Action::SetBit {
        tag: None,
        tag_name: Some(name.into()),
        address: None,
    }
}

fn set_value(name: &str, value: f64) -> sclbench_hmi::Action {
    sclbench_hmi::Action::SetTagValue {
        tag: None,
        tag_name: Some(name.into()),
        address: None,
        value,
    }
}

fn protected(level: u32, inner: sclbench_hmi::Action) -> sclbench_hmi::Action {
    sclbench_hmi::Action::Protected {
        level,
        inner: Box::new(inner),
    }
}

fn set_bit_in_tag(name: &str, bit: u32) -> sclbench_hmi::Action {
    sclbench_hmi::Action::SetBitInTag {
        tag: None,
        tag_name: Some(name.into()),
        address: None,
        bit,
    }
}

#[test]
fn different_bit_numbers_are_shown_and_compared() {
    let binding = |bit| {
        raw_binding(
            "F1",
            "press",
            &[&format!("SetBitInTag(Mode_W, {bit})")],
            vec![set_bit_in_tag("Mode_W", bit)],
        )
    };
    let mut project = model(FormatKind::Project);
    project.global_events = vec![binding(3)];
    let mut same = model(FormatKind::Fwx);
    same.global_events = vec![binding(3)];
    let report = compare(&project, &same);
    assert!(!report.differs, "{report:?}");
    assert_eq!(report.events.as_ref().unwrap().differs, 0);

    let mut changed = model(FormatKind::Fwx);
    changed.global_events = vec![binding(5)];
    let report = compare(&project, &changed);
    assert!(report.differs, "{report:?}");
    let events = report.events.as_ref().unwrap();
    assert_eq!((events.in_both, events.differs), (1, 1));
    let row = &events.rows[0];
    assert_eq!(row.a.as_deref(), Some("SetBitInTag(Mode_W, 3)"));
    assert_eq!(row.b.as_deref(), Some("SetBitInTag(Mode_W, 5)"));
}

#[test]
fn panel_compiler_default_alarm_bindings_are_explained_not_a_difference() {
    let shared = raw_binding("F1", "press", &["SetBit(Start)"], vec![set_bit("Start")]);
    let mut project = model(FormatKind::Project);
    project.global_events = vec![shared.clone()];
    let mut panel = model(FormatKind::Fwx);
    panel.global_events = vec![
        raw_binding(
            "ACK",
            "press",
            &["AcknowledgeAlarm()"],
            vec![sclbench_hmi::Action::QuitMessage],
        ),
        raw_binding(
            "mod30+VK_48",
            "press",
            &["ShowAlarmWindow()"],
            vec![sclbench_hmi::Action::MessageWindow { index: 0, op: 6 }],
        ),
        shared,
    ];
    let explanation = "The default ACK AcknowledgeAlarm and mod30+VK_48 ShowAlarmWindow bindings are added on the panel and not counted.";
    for (a, b) in [(&project, &panel), (&panel, &project)] {
        let report = compare(a, b);
        assert!(!report.differs, "{report:?}");
        assert_eq!(report.exit_code, 0);
        let events = report.events.as_ref().unwrap();
        assert_eq!(
            (events.in_both, events.only_a, events.only_b, events.differs),
            (1, 0, 0, 0)
        );
        assert_eq!(report.explanations, vec![explanation.to_owned()]);
        let text = render_text(&report, true);
        assert_eq!(text.matches(explanation).count(), 1, "{text}");
    }

    let mut project_ack = model(FormatKind::Project);
    project_ack.global_events = vec![raw_binding(
        "ACK",
        "press",
        &["SetValue(T, 3)"],
        vec![set_value("T", 3.0)],
    )];
    let mut panel_ack = model(FormatKind::Fwx);
    panel_ack.global_events = vec![raw_binding(
        "ACK",
        "press",
        &["AcknowledgeAlarm()"],
        vec![sclbench_hmi::Action::QuitMessage],
    )];
    let report = compare(&project_ack, &panel_ack);
    assert!(report.differs, "{report:?}");
    let events = report.events.as_ref().unwrap();
    assert_eq!((events.in_both, events.differs), (1, 1));
    assert_eq!(events.rows[0].a.as_deref(), Some("SetValue(T, 3)"));
    assert_eq!(events.rows[0].b.as_deref(), Some("AcknowledgeAlarm()"));
    assert!(
        !report
            .explanations
            .iter()
            .any(|line| line.contains("default ACK")),
        "{:?}",
        report.explanations
    );
}

#[test]
fn project_panel_events_explain_protected_wrappers_and_ack_once() {
    let mut project = model(FormatKind::Project);
    let mut panel = model(FormatKind::Fwx);
    project.global_events = vec![
        raw_binding("F1", "press", &["SetBit(Start)"], vec![set_bit("Start")]),
        raw_binding(
            "ACK",
            "press",
            &["SetValue(T, 2)"],
            vec![set_value("T", 2.0)],
        ),
    ];
    panel.global_events = vec![
        raw_binding(
            "F1",
            "press",
            &["Protected(level=1, SetBit(Start))"],
            vec![protected(1, set_bit("Start"))],
        ),
        raw_binding(
            "ACK",
            "press",
            &["SetValue(T, 2); AcknowledgeAlarm()"],
            vec![set_value("T", 2.0), sclbench_hmi::Action::QuitMessage],
        ),
    ];
    let project_screen = Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 0,
        widget_details: Vec::new(),
        events: vec![raw_binding(
            "F2",
            "release",
            &["SetBit(Stop)"],
            vec![set_bit("Stop")],
        )],
    };
    let panel_screen = Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 0,
        widget_details: Vec::new(),
        events: vec![raw_binding(
            "F2",
            "release",
            &["Protected(level=2, SetBit(Stop))"],
            vec![protected(2, set_bit("Stop"))],
        )],
    };
    project.screens.push(project_screen);
    panel.screens.push(panel_screen);

    for (a, b) in [(&project, &panel), (&panel, &project)] {
        let report = compare(a, b);
        assert!(!report.differs, "{report:?}");
        assert_eq!(report.exit_code, 0);
        let events = report.events.as_ref().unwrap();
        assert_eq!(events.differs, 0);
        assert_eq!(events.in_both, 3);
        assert_eq!(report.explanations.len(), 2, "{:?}", report.explanations);
        assert!(
            report.explanations.iter().any(|line| {
                line == "Access levels (1, 2) around an action exist only on the panel and are not counted."
            }),
            "{:?}",
            report.explanations
        );
        assert!(
            report.explanations.iter().any(|line| {
                line == "The alarm acknowledgement after ACK is added on the panel and is not counted."
            }),
            "{:?}",
            report.explanations
        );
        let text = render_text(&report, true);
        assert_eq!(
            text.matches("Access levels (1, 2) around an action")
                .count(),
            1,
            "{text}"
        );
        assert_eq!(
            text.matches("The alarm acknowledgement after ACK").count(),
            1,
            "{text}"
        );
        assert!(!text.contains("Protected(level="), "{text}");
        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["explanations"].as_array().unwrap().len(), 2);
    }
}

#[test]
fn ack_quit_message_is_compiler_added_only_once_at_the_end_of_a_press() {
    let project = |edge: &str| {
        let mut model = model(FormatKind::Project);
        model.global_events = vec![raw_binding(
            "ACK",
            edge,
            &["SetValue(T, 2)"],
            vec![set_value("T", 2.0)],
        )];
        model
    };
    let panel = |edge: &str, actions: Vec<sclbench_hmi::Action>| {
        let mut model = model(FormatKind::Fwx);
        model.global_events = vec![raw_binding("ACK", edge, &[], actions)];
        model
    };
    for (a, b) in [
        (
            &project("press"),
            &panel(
                "press",
                vec![set_value("T", 2.0), sclbench_hmi::Action::QuitMessage],
            ),
        ),
        (
            &panel(
                "press",
                vec![set_value("T", 2.0), sclbench_hmi::Action::QuitMessage],
            ),
            &project("press"),
        ),
    ] {
        let report = compare(a, b);
        assert!(!report.differs, "{report:?}");
        assert!(
            report
                .explanations
                .iter()
                .any(|line| line.contains("acknowledgement after ACK")),
            "{:?}",
            report.explanations
        );
    }
    let project_raw = |actions: Vec<sclbench_hmi::Action>| {
        let mut model = model(FormatKind::Project);
        model.global_events = vec![raw_binding("ACK", "press", &[], actions)];
        model
    };
    for (name, project_actions, panel_actions) in [
        (
            "after another action",
            vec![set_bit("Start")],
            vec![set_bit("Start"), sclbench_hmi::Action::QuitMessage],
        ),
        (
            "after value not two",
            vec![set_value("T", 1.0)],
            vec![set_value("T", 1.0), sclbench_hmi::Action::QuitMessage],
        ),
        ("alone", Vec::new(), vec![sclbench_hmi::Action::QuitMessage]),
    ] {
        let report = compare(
            &project_raw(project_actions),
            &panel("press", panel_actions),
        );
        assert!(report.differs, "{name}: {report:?}");
        assert_eq!(
            report.events.as_ref().unwrap().differs,
            1,
            "{name}: {report:?}"
        );
        assert!(
            !report
                .explanations
                .iter()
                .any(|line| line.contains("acknowledgement after ACK")),
            "{name}: {:?}",
            report.explanations
        );
    }
    for (name, edge, actions) in [
        (
            "release",
            "release",
            vec![set_value("T", 2.0), sclbench_hmi::Action::QuitMessage],
        ),
        (
            "repeated",
            "press",
            vec![
                set_value("T", 2.0),
                sclbench_hmi::Action::QuitMessage,
                sclbench_hmi::Action::QuitMessage,
            ],
        ),
        (
            "leading",
            "press",
            vec![sclbench_hmi::Action::QuitMessage, set_value("T", 2.0)],
        ),
    ] {
        let report = compare(&project(edge), &panel(edge, actions));
        assert!(report.differs, "{name}: {report:?}");
        assert_eq!(
            report.events.as_ref().unwrap().differs,
            1,
            "{name}: {report:?}"
        );
        assert!(
            !report
                .explanations
                .iter()
                .any(|line| line.contains("acknowledgement after ACK")),
            "{name}: {:?}",
            report.explanations
        );
    }
}

#[test]
fn project_panel_events_leave_proofless_equivalences_not_compared() {
    let project = |logoff: bool, clear: bool| {
        let mut model = model(FormatKind::Project);
        let mut events = Vec::new();
        if logoff {
            events.push(raw_binding(
                "F9",
                "press",
                &["Other(Logoff)"],
                vec![sclbench_hmi::Action::Other {
                    section: "Logoff".into(),
                    index: 1,
                }],
            ));
        }
        if clear {
            events.push(raw_binding(
                "F4",
                "press",
                &["Other(ClearAlarmBufferProtoolLegacy)"],
                vec![sclbench_hmi::Action::Other {
                    section: "ClearAlarmBufferProtoolLegacy".into(),
                    index: 1,
                }],
            ));
        }
        model.screens.push(Screen {
            number: Some(1),
            name: "Main".into(),
            width: 320,
            height: 240,
            size_known: true,
            widgets: 0,
            widget_details: Vec::new(),
            events,
        });
        model
    };
    let panel = |logoff: bool, clear: bool| {
        let mut model = model(FormatKind::Fwx);
        let mut events = Vec::new();
        if logoff {
            events.push(raw_binding(
                "F9",
                "press",
                &["SecuritySkipped(FUNC_SETPASSWOR)"],
                vec![sclbench_hmi::Action::SecuritySkipped {
                    section: "FUNC_SETPASSWOR".into(),
                    index: 1,
                }],
            ));
        }
        if clear {
            events.push(raw_binding(
                "F4",
                "press",
                &["Protected(level=2, ClearMessages())"],
                vec![protected(2, sclbench_hmi::Action::ClearMessages)],
            ));
        }
        model.screens.push(Screen {
            number: Some(1),
            name: "Main".into(),
            width: 320,
            height: 240,
            size_known: true,
            widgets: 0,
            widget_details: Vec::new(),
            events,
        });
        model
    };
    let project = project(true, true);
    let panel = panel(true, true);
    for (a, b) in [(&project, &panel), (&panel, &project)] {
        let report = compare(a, b);
        assert!(!report.differs, "{report:?}");
        assert_eq!(report.exit_code, 0);
        let events = report.events.as_ref().unwrap();
        assert_eq!(events.differs, 0);
        assert!(
            report
                .not_compared
                .iter()
                .any(|row| { row.what.contains("Logoff") && row.what.contains("not compared") })
        );
        assert!(report.not_compared.iter().any(|row| {
            row.what.contains("ClearAlarmBufferProtoolLegacy") && row.what.contains("not compared")
        }));
        let text = render_text(&report, true);
        assert!(
            text.contains("Logoff against the skipped security record"),
            "{text}"
        );
    }
}

#[test]
fn project_overview_and_panel_overview_ignore_case_and_header_height_but_compare_widgets() {
    let widget = |kind: &str, name: Option<&str>, text: &str| WidgetModel {
        kind: kind.into(),
        name: name.map(str::to_owned),
        rect: Some(WidgetRect {
            x1: 0,
            y1: 0,
            x2: 100,
            y2: 16,
        }),
        captions: vec![loc(1031, "de-DE", text)],
        tag: None,
        layer: None,
        tag_known: true,
        text_list: None,
        events: Vec::new(),
        unread_events: Vec::new(),
        wraps: Vec::new(),
    };
    let mut project = model(FormatKind::Project);
    project.screens.push(Screen {
        number: Some(0),
        name: "OverView".into(),
        width: 320,
        height: 16,
        size_known: true,
        widgets: 1,
        widget_details: vec![widget("TextField", Some("Header"), "Title")],
        events: Vec::new(),
    });
    let mut panel = model(FormatKind::Fwx);
    panel.screens.push(Screen {
        number: None,
        name: "Overview".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 1,
        widget_details: vec![widget("VIEW_OUT", None, "Title")],
        events: Vec::new(),
    });
    let report = compare(&project, &panel);
    assert!(!report.differs);
    assert_eq!(report.screens.as_ref().unwrap().differs, 0);
    assert!(report.not_compared.iter().any(|row| {
        row.sections == vec!["screens"]
            && row
                .what
                .contains("height of 1 paired overview screen is ignored")
    }));

    // Changing a widget caption on Overview must still be reported.
    let mut panel_changed = panel.clone();
    panel_changed.screens[0].widget_details[0].captions = vec![loc(1031, "de-DE", "Other")];
    let report = compare(&project, &panel_changed);
    assert!(report.differs);
    assert_eq!(report.screens.as_ref().unwrap().differs, 1);
}

#[test]
fn panel_global_binding_hides_one_equal_screen_copy_per_occurrence() {
    let binding = EventBinding {
        key: "F1".into(),
        trigger: "press (event 1)".into(),
        actions: vec!["SetBit(Start)".into()],
        raw_actions: Vec::new(),
        unread_sections: Vec::new(),
    };
    let mut project = model(FormatKind::Project);
    project.global_events = vec![binding.clone()];
    project.screens.push(Screen {
        number: None,
        name: "OverView".into(),
        width: 320,
        height: 16,
        size_known: true,
        widgets: 0,
        widget_details: Vec::new(),
        events: Vec::new(),
    });
    let mut panel = model(FormatKind::Fwx);
    panel.global_events = vec![binding.clone()];
    panel.screens.push(Screen {
        number: None,
        name: "Overview".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 0,
        widget_details: Vec::new(),
        events: vec![binding.clone(), binding],
    });
    let report = compare(&project, &panel);
    let events = report.events.as_ref().unwrap();
    assert_eq!(events.in_both, 1, "{events:?}");
    assert_eq!(events.only_a, 0, "{events:?}");
    assert_eq!(events.only_b, 1, "{events:?}");
    assert_eq!(events.rows.len(), 1, "{events:?}");
    assert_eq!(events.rows[0].key, "F1");
}

#[test]
fn overview_name_does_not_ignore_number_or_height_when_numbers_are_not_zero() {
    let screen = |number: u32, height: u16| Screen {
        number: Some(number),
        name: "Overview".into(),
        width: 320,
        height,
        size_known: true,
        widgets: 0,
        widget_details: Vec::new(),
        events: Vec::new(),
    };
    let mut project = model(FormatKind::Project);
    project.screens.push(screen(7, 100));
    let mut panel = model(FormatKind::Fwx);
    panel.screens.push(screen(8, 240));
    let report = compare(&project, &panel);
    assert!(report.differs);
    let screens = report.screens.as_ref().unwrap();
    assert_eq!(screens.differs, 1, "{screens:?}");
    let fields = &screens.differ_rows[0].fields;
    assert!(
        fields
            .iter()
            .any(|field| field.name == "number" && field.a == "7" && field.b == "8"),
        "{fields:?}"
    );
    assert!(
        fields
            .iter()
            .any(|field| field.name == "size" && field.a == "320x100" && field.b == "320x240"),
        "{fields:?}"
    );
    assert!(
        !report
            .not_compared
            .iter()
            .any(|row| row.what.contains("height of"))
    );
}

#[test]
fn unnumbered_panel_screen_keeps_non_global_events_and_drops_equal_globals() {
    let binding = |key: &str| EventBinding {
        key: key.into(),
        trigger: "press (event 1)".into(),
        actions: vec![format!("SetBit({key})")],
        raw_actions: Vec::new(),
        unread_sections: Vec::new(),
    };
    let mut project = model(FormatKind::Project);
    project.global_events = vec![binding("F2")];
    project.screens.push(Screen {
        number: None,
        name: "OverView".into(),
        width: 320,
        height: 16,
        size_known: true,
        widgets: 0,
        widget_details: Vec::new(),
        events: Vec::new(),
    });
    let mut panel = model(FormatKind::Fwx);
    panel.global_events = vec![binding("F2")];
    panel.screens.push(Screen {
        number: None,
        name: "Overview".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 0,
        widget_details: Vec::new(),
        events: vec![binding("F2"), binding("F1")],
    });
    let report = compare(&project, &panel);
    let events = report.events.as_ref().unwrap();
    assert_eq!(events.in_both, 1, "{events:?}");
    assert_eq!(events.only_a, 0, "{events:?}");
    assert_eq!(events.only_b, 1, "{events:?}");
    assert_eq!(events.rows.len(), 1, "{events:?}");
    assert_eq!(events.rows[0].key, "F1");
    assert!(report.differs);
}

#[test]
fn nearest_widget_pairing_above_the_limit_pairs_in_order_and_says_so() {
    let screen = |x1: i64| Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 400,
        widget_details: (0..400)
            .map(|_| WidgetModel {
                kind: "Button".into(),
                name: None,
                rect: Some(WidgetRect {
                    x1,
                    y1: 0,
                    x2: x1 + 10,
                    y2: 10,
                }),
                layer: None,
                captions: vec![loc(1031, "de-DE", "Shifted")],
                tag: None,
                tag_known: true,
                text_list: None,
                events: Vec::new(),
                unread_events: Vec::new(),
                wraps: Vec::new(),
            })
            .collect(),
        events: Vec::new(),
    };
    let mut a = model(FormatKind::Project);
    a.screens.push(screen(0));
    let mut b = model(FormatKind::Project);
    b.screens.push(screen(1));
    let report = compare(&a, &b);
    let screens = report.screens.as_ref().unwrap();
    assert_eq!(screens.widgets_paired_in_order, 400, "{screens:?}");
    assert_eq!(screens.differs, 1, "{screens:?}");
    assert_eq!(screens.differ_rows[0].fields.len(), 400);
    let row = report
        .not_compared
        .iter()
        .find(|row| row.what.contains("nearest widget pairing limit"))
        .expect("pairing limit row");
    assert!(
        row.what.contains("400 widget pairs paired in order"),
        "{row:?}"
    );
    assert_eq!(row.sections, vec!["screens"]);
}

#[test]
fn captions_compare_raw_text_before_escaping() {
    let screen = |text: &str| {
        let mut model = model(FormatKind::Project);
        model.screens.push(Screen {
            number: Some(1),
            name: "Main".into(),
            width: 320,
            height: 240,
            size_known: true,
            widgets: 1,
            widget_details: vec![WidgetModel {
                kind: "Button".into(),
                name: None,
                rect: Some(WidgetRect {
                    x1: 0,
                    y1: 0,
                    x2: 10,
                    y2: 10,
                }),
                layer: Some(0),
                captions: vec![loc(1031, "de-DE", text)],
                tag: None,
                tag_known: true,
                text_list: None,
                events: Vec::new(),
                unread_events: Vec::new(),
                wraps: Vec::new(),
            }],
            events: Vec::new(),
        });
        model
    };
    let report = compare(&screen("line\nbreak"), &screen("line\\nbreak"));
    assert!(report.differs, "{report:?}");
    let screens = report.screens.as_ref().unwrap();
    assert_eq!(screens.differs, 1, "{screens:?}");
    assert!(
        screens.differ_rows[0]
            .fields
            .iter()
            .any(|field| field.name.contains("caption")),
        "{:?}",
        screens.differ_rows[0].fields
    );
}

#[test]
fn project_layer_is_named_not_compared_with_panel() {
    let widget = |kind: &str, layer: Option<i64>| WidgetModel {
        kind: kind.into(),
        name: None,
        rect: Some(WidgetRect {
            x1: 0,
            y1: 0,
            x2: 100,
            y2: 20,
        }),
        layer,
        captions: vec![loc(1031, "de-DE", "Title")],
        tag: None,
        tag_known: true,
        text_list: None,
        events: Vec::new(),
        unread_events: Vec::new(),
        wraps: Vec::new(),
    };
    let mut project = model(FormatKind::Project);
    project.screens.push(Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 1,
        widget_details: vec![widget("TextField", Some(0))],
        events: Vec::new(),
    });
    let mut panel = model(FormatKind::Fwx);
    panel.screens.push(Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 1,
        widget_details: vec![widget("VIEW_OUT", None)],
        events: Vec::new(),
    });
    let report = compare(&project, &panel);
    assert!(!report.differs, "{report:?}");
    let row = report
        .not_compared
        .iter()
        .find(|row| row.what.contains("project widget"))
        .expect("layer not compared row");
    assert_eq!(
        row.what,
        "the layer of 1 project widget is not compared with the panel"
    );
    assert_eq!(row.only_in, Some("A"));
    assert_eq!(row.sections, vec!["screens"]);
}

#[test]
fn equal_content_widgets_pair_by_nearest_position_not_order() {
    let text = |name: Option<&str>, x1: i64, y1: i64, x2: i64, y2: i64| WidgetModel {
        kind: "TextField".into(),
        name: name.map(str::to_owned),
        rect: Some(WidgetRect { x1, y1, x2, y2 }),
        captions: vec![loc(1031, "de-DE", "open")],
        tag: None,
        layer: None,
        tag_known: true,
        text_list: None,
        events: Vec::new(),
        unread_events: Vec::new(),
        wraps: Vec::new(),
    };
    let mut a = model(FormatKind::Project);
    a.screens.push(Screen {
        number: Some(13),
        name: "Manual".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 2,
        widget_details: vec![
            text(Some("RIGHT"), 254, 0, 320, 19),
            text(Some("LEFT"), 0, 0, 66, 19),
        ],
        events: Vec::new(),
    });
    let mut b = model(FormatKind::Project);
    b.screens.push(Screen {
        number: Some(13),
        name: "Manual".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 2,
        // Reversed order and shifted down by 1 px.
        widget_details: vec![
            text(Some("LEFT"), 0, 1, 66, 20),
            text(Some("RIGHT"), 254, 1, 320, 20),
        ],
        events: Vec::new(),
    });
    let report = compare(&a, &b);
    let diffs = &report.screens.as_ref().unwrap().differ_rows;
    assert_eq!(diffs.len(), 1);
    let fields = &diffs[0].fields;
    assert_eq!(fields.len(), 2);
    assert!(
        fields
            .iter()
            .any(|f| f.a == "254,0..320,19" && f.b == "254,1..320,20"),
        "{fields:?}"
    );
    assert!(
        fields
            .iter()
            .any(|f| f.a == "0,0..66,19" && f.b == "0,1..66,20"),
        "{fields:?}"
    );
}

#[test]
fn project_vs_project_reader_issues_keep_side_count_and_reason() {
    let mut a = model(FormatKind::Project);
    a.screen_issues
        .insert("unsupported screen item \"GraphicView\"".into(), 5);
    a.screen_issues.insert("nested screen item".into(), 2);
    a.event_issues.insert(
        "event function Foo: expected one integer parameter".into(),
        2,
    );
    a.limit_issues
        .insert("missing HmiTagTable.LimitHighId (3 rows)".into(), 1);
    let mut b = model(FormatKind::Project);
    b.screen_issues
        .insert("unsupported screen item \"GraphicView\"".into(), 5);
    let diff = compare(&a, &b);
    let a_rows: Vec<_> = diff
        .not_compared
        .iter()
        .filter(|r| r.only_in == Some("A") && r.sections == vec!["screens"])
        .collect();
    assert_eq!(a_rows.len(), 1, "{a_rows:?}");
    assert_eq!(
        a_rows[0].what,
        "7 items of the .hmi screens not read: nested screen item 2, GraphicView 5"
    );
    let event_rows: Vec<_> = diff
        .not_compared
        .iter()
        .filter(|r| r.only_in == Some("A") && r.sections == vec!["events"])
        .collect();
    assert_eq!(event_rows.len(), 1, "{event_rows:?}");
    assert!(
        event_rows[0]
            .what
            .contains("2 items of the .hmi events not read")
    );
    assert!(
        event_rows[0]
            .what
            .contains("expected one integer parameter")
    );
    let limit_rows: Vec<_> = diff
        .not_compared
        .iter()
        .filter(|r| r.only_in == Some("A") && r.sections == vec!["limits"])
        .collect();
    assert_eq!(limit_rows.len(), 1, "{limit_rows:?}");
    assert!(
        limit_rows[0]
            .what
            .contains("1 item of the .hmi limits not read:")
    );
    assert!(limit_rows[0].what.contains("LimitHighId (3 rows)"));
    let b_rows: Vec<_> = diff
        .not_compared
        .iter()
        .filter(|r| r.only_in == Some("B") && r.sections == vec!["screens"])
        .collect();
    assert_eq!(b_rows.len(), 1, "{b_rows:?}");
    assert!(b_rows[0].what.contains("GraphicView"));

    a.screen_issues.remove("nested screen item");
    let equal = compare(&a, &b);
    let rows: Vec<_> = equal
        .not_compared
        .iter()
        .filter(|r| r.what.contains("GraphicView"))
        .collect();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].only_in, None);
    assert!(rows[0].what.ends_with("(the same in both)"));
}

#[test]
fn project_only_unused_tag_limit_is_not_a_difference() {
    let limit = |tag: &str| Limit {
        index: 0,
        name: None,
        tag: Some(tag.into()),
        address: Some("DB1.DBW0".into()),
        value_type: 0,
        min: 0,
        max: 10,
        min_text: "0".into(),
        max_text: "10".into(),
        range: "0..10".into(),
        auth_level: None,
    };
    let mut project = model(FormatKind::Project);
    project.limits = vec![limit("UNUSED_TAG"), limit("USED_TAG")];
    project.screens.push(Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 1,
        widget_details: vec![WidgetModel {
            kind: "IOField".into(),
            name: Some("IO_1".into()),
            rect: None,
            captions: Vec::new(),
            tag: Some(WidgetTagModel {
                name: "USED_TAG".into(),
                address: "DB1.DBW0".into(),
                type_text: "Int".into(),
                via: "direct".into(),
            }),
            layer: None,
            tag_known: true,
            text_list: None,
            events: Vec::new(),
            unread_events: Vec::new(),
            wraps: Vec::new(),
        }],
        events: Vec::new(),
    });
    let panel = model(FormatKind::Fwx);
    let report = compare(&project, &panel);
    let limits = report.limits.as_ref().unwrap();
    assert_eq!(limits.only_in_project, 1);
    assert_eq!(
        limits.only_in_project_rows[0].tag.as_deref(),
        Some("UNUSED_TAG")
    );
    assert_eq!(limits.only_a, 1);
    assert_eq!(limits.only_a_rows[0].tag.as_deref(), Some("USED_TAG"));
    let undecided: Vec<_> = report
        .not_compared
        .iter()
        .filter(|row| row.what.starts_with("limits only in the project"))
        .collect();
    assert_eq!(undecided.len(), 1);
    assert_eq!(undecided[0].only_in, Some("A"));
    assert_eq!(undecided[0].sections, vec!["limits"]);
}

#[test]
fn project_panel_events_pair_by_key_edge_and_screen_and_not_event_number() {
    let mut project = model(FormatKind::Project);
    project.screens.push(Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 0,
        widget_details: Vec::new(),
        events: vec![EventBinding {
            key: "F3".into(),
            trigger: "press (event 1)".into(),
            actions: vec!["SetBit(Start)".into()],
            raw_actions: vec![set_bit("Start")],
            unread_sections: Vec::new(),
        }],
    });
    let mut panel = model(FormatKind::Fwx);
    panel.screens.push(Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 0,
        widget_details: Vec::new(),
        events: vec![EventBinding {
            key: "F3".into(),
            trigger: "press (event 7)".into(),
            actions: vec!["SetBit(Start)".into()],
            raw_actions: vec![set_bit("Start")],
            unread_sections: Vec::new(),
        }],
    });
    let report = compare(&project, &panel);
    assert!(!report.differs);
    assert_eq!(report.events.as_ref().unwrap().in_both, 1);
    let mut panel_other_edge = panel.clone();
    panel_other_edge.screens[0].events[0].trigger = "release (event 3)".into();
    let report = compare(&project, &panel_other_edge);
    assert!(report.differs);
    assert_eq!(report.events.as_ref().unwrap().only_a, 1);
    assert_eq!(report.events.as_ref().unwrap().only_b, 1);
}

#[test]
fn project_panel_limits_compare_values_by_tag_and_keep_tag_references_visible() {
    let limit =
        |tag: &str, address: &str, min_text: &str, max_text: &str, range: &str, panel: bool| {
            Limit {
                index: 0,
                name: None,
                tag: Some(tag.into()),
                address: Some(address.into()),
                value_type: if panel { 2 } else { 0 },
                min: min_text.parse().unwrap_or(0),
                max: max_text.parse().unwrap_or(0),
                min_text: min_text.into(),
                max_text: max_text.into(),
                range: range.into(),
                auth_level: None,
            }
        };
    let mut project = model(FormatKind::Project);
    project.screens.push(Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 1,
        widget_details: vec![WidgetModel {
            kind: "IOField".into(),
            name: Some("IO_T2".into()),
            rect: None,
            captions: Vec::new(),
            tag: Some(WidgetTagModel {
                name: "T2".into(),
                address: "DB1.DBW2".into(),
                type_text: "Int".into(),
                via: "direct".into(),
            }),
            layer: None,
            tag_known: true,
            text_list: None,
            events: Vec::new(),
            unread_events: Vec::new(),
            wraps: Vec::new(),
        }],
        events: Vec::new(),
    });
    project.limits = vec![
        limit("T1", "DB1.DBW0", "0", "10", "0..10", false),
        limit(
            "T2",
            "DB1.DBW2",
            "-",
            "tag Limits.High",
            "-..tag reference Limits.High",
            false,
        ),
        limit(
            "T3",
            "DB1.DBW4",
            "unresolved (tag reference not found)",
            "5",
            "unresolved (tag reference not found)..5",
            false,
        ),
    ];
    let mut panel = model(FormatKind::Fwx);
    panel.limits = vec![
        limit("T1", "DB1.DBW0", "0", "10", "0..10", true),
        limit("T1", "DB1.DBW0", "0", "10", "0..10", true),
        limit("T3", "DB1.DBW4", "0", "5", "0..5", true),
        limit("T4", "DB1.DBW6", "0", "20", "0..20", true),
    ];
    let report = compare(&project, &panel);
    let limits = report.limits.as_ref().unwrap();
    assert_eq!(
        (limits.in_both, limits.differs, limits.only_a, limits.only_b),
        (2, 1, 1, 1)
    );
    assert_eq!(limits.only_a_rows[0].tag.as_deref(), Some("T2"));
    assert!(
        limits.only_a_rows[0]
            .range
            .contains("tag reference Limits.High")
    );
    assert_eq!(limits.differ_rows[0].fields[0].name, "range");
    assert!(
        limits.differ_rows[0].fields[0]
            .a
            .contains("unresolved (tag reference not found)"),
        "{:?}",
        limits.differ_rows[0].fields
    );
    let text = render_text(&report, true);
    assert!(text.contains("tag reference Limits.High"), "{text}");
    assert!(
        text.contains("unresolved (tag reference not found)"),
        "{text}"
    );
    assert!(report.differs);

    let reverse = compare(&panel, &project);
    let limits = reverse.limits.as_ref().unwrap();
    assert_eq!(
        (limits.in_both, limits.differs, limits.only_a, limits.only_b),
        (2, 1, 1, 1)
    );
    assert_eq!(limits.only_b_rows[0].tag.as_deref(), Some("T2"));
    assert!(
        limits.differ_rows[0].fields[0]
            .b
            .contains("unresolved (tag reference not found)")
    );
}

#[test]
fn two_projects_compare_screens_events_and_limits_and_leave_only_recipes_out() {
    let mut a = model(FormatKind::Project);
    let mut b = model(FormatKind::Project);
    a.screens.push(Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 0,
        widget_details: Vec::new(),
        events: vec![raw_binding(
            "F1",
            "press",
            &["SetBit(T)"],
            vec![set_bit("T")],
        )],
    });
    b.screens = a.screens.clone();
    a.global_events = vec![raw_binding(
        "F1",
        "press",
        &["SetBit(T)"],
        vec![set_bit("T")],
    )];
    b.global_events = a.global_events.clone();
    let limit = |tag: &str| Limit {
        index: 0,
        name: None,
        tag: Some(tag.into()),
        address: Some("DB1.DBW0".into()),
        value_type: 0,
        min: 0,
        max: 10,
        min_text: "0".into(),
        max_text: "10".into(),
        range: "0..10".into(),
        auth_level: None,
    };
    a.limits = vec![limit("T")];
    b.limits = vec![limit("T")];
    let report = compare(&a, &b);
    assert!(!report.differs);
    assert_eq!(report.screens.as_ref().unwrap().in_both, 1);
    assert_eq!(report.events.as_ref().unwrap().in_both, 2);
    assert_eq!(report.limits.as_ref().unwrap().in_both, 1);
    assert!(report.recipes.is_none());
    assert!(report.not_compared.iter().any(|row| row.what == "recipes"));
}

#[test]
fn unknown_project_screen_size_is_not_a_difference_but_a_known_one_is() {
    let screen = |size_known: bool, width: u16, height: u16| Screen {
        number: Some(1),
        name: "Main".into(),
        width,
        height,
        size_known,
        widgets: 0,
        widget_details: Vec::new(),
        events: Vec::new(),
    };
    let mut project = model(FormatKind::Project);
    project.screens.push(screen(false, 0, 0));
    let mut panel = model(FormatKind::Fwx);
    panel.screens.push(screen(true, 320, 240));
    let report = compare(&project, &panel);
    assert!(!report.differs, "{report:?}");
    let screens = report.screens.as_ref().unwrap();
    assert_eq!(screens.differs, 0);
    assert!(screens.differ_rows.is_empty());

    let mut known = model(FormatKind::Project);
    known.screens.push(screen(true, 200, 100));
    let report = compare(&known, &panel);
    assert!(report.differs);
    let screens = report.screens.as_ref().unwrap();
    assert_eq!(screens.differs, 1);
    assert_eq!(screens.differ_rows[0].fields[0].name, "size");
    assert_eq!(screens.differ_rows[0].fields[0].a, "200x100");
    assert_eq!(screens.differ_rows[0].fields[0].b, "320x240");
}

#[test]
fn unknown_project_field_tag_is_not_a_difference_but_a_missing_tag_is() {
    let rect = Some(WidgetRect {
        x1: 4,
        y1: 5,
        x2: 40,
        y2: 25,
    });
    let project = |tag_known: bool| {
        let mut project = model(FormatKind::Project);
        project.screens.push(Screen {
            number: Some(1),
            name: "Main".into(),
            width: 320,
            height: 240,
            size_known: true,
            widgets: 1,
            widget_details: vec![WidgetModel {
                kind: "IOField".into(),
                name: Some("IO Field_1".into()),
                rect,
                captions: Vec::new(),
                tag: None,
                layer: None,
                tag_known,
                text_list: None,
                events: Vec::new(),
                unread_events: Vec::new(),
                wraps: Vec::new(),
            }],
            events: Vec::new(),
        });
        project
    };
    let mut panel = model(FormatKind::Fwx);
    panel.screens.push(Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 1,
        widget_details: vec![WidgetModel {
            kind: "VIEW_IN".into(),
            name: None,
            rect,
            captions: Vec::new(),
            tag: Some(WidgetTagModel {
                name: "Level_SP".into(),
                address: "DB1.DBW4".into(),
                type_text: "Int".into(),
                via: "direct".into(),
            }),
            layer: None,
            tag_known: true,
            text_list: None,
            events: Vec::new(),
            unread_events: Vec::new(),
            wraps: Vec::new(),
        }],
        events: Vec::new(),
    });
    let report = compare(&project(false), &panel);
    assert!(!report.differs, "{report:?}");
    assert_eq!(report.screens.as_ref().unwrap().differs, 0);

    let report = compare(&project(true), &panel);
    assert!(report.differs);
    let screens = report.screens.as_ref().unwrap();
    assert_eq!(screens.differs, 1);
    let fields = &screens.differ_rows[0].fields;
    assert!(
        fields
            .iter()
            .any(|field| field.name.ends_with(" tag") && field.a == "none"),
        "{fields:?}"
    );
}

pub(super) fn event_widget(name: Option<&str>, caption: &str, actions: Vec<&str>) -> WidgetModel {
    WidgetModel {
        kind: if name.is_some() {
            "Button".into()
        } else {
            "VIEW_BUTTONS".into()
        },
        name: name.map(str::to_owned),
        rect: Some(WidgetRect {
            x1: 10,
            y1: 10,
            x2: 50,
            y2: 30,
        }),
        layer: None,
        captions: vec![loc(1031, "de-DE", caption)],
        tag: None,
        tag_known: true,
        text_list: None,
        events: vec![EventBinding {
            key: "placeholder".into(),
            trigger: "OnClick".into(),
            actions: actions.iter().map(|a| (*a).to_owned()).collect(),
            raw_actions: Vec::new(),
            unread_sections: Vec::new(),
        }],
        unread_events: Vec::new(),
        wraps: Vec::new(),
    }
}

pub(super) fn event_screen(widgets: Vec<WidgetModel>) -> Screen {
    Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: widgets.len(),
        widget_details: widgets,
        events: Vec::new(),
    }
}

#[test]
fn widget_events_are_compared_for_existing_widget_pairs() {
    let mut project = model(FormatKind::Project);
    project.screens.push(event_screen(vec![event_widget(
        Some("Button_1"),
        "Start",
        vec!["SetBit(Tag_A)"],
    )]));
    let mut panel = model(FormatKind::Fwx);
    panel.screens.push(event_screen(vec![event_widget(
        None,
        "Start",
        vec!["SetBit(Tag_A)"],
    )]));
    let report = compare(&project, &panel);
    assert!(!report.differs, "{report:?}");
    let events = report.events.as_ref().expect("events comparison");
    assert_eq!(
        (events.in_both, events.differs, events.rows.len()),
        (1, 0, 0)
    );
    assert!(
        report
            .not_compared
            .iter()
            .all(|row| !row.sections.contains(&"button_events")),
        "{:?}",
        report.not_compared
    );

    let mut changed = model(FormatKind::Fwx);
    changed.screens.push(event_screen(vec![event_widget(
        None,
        "Start",
        vec!["SetBit(Tag_A); SetBit(Tag_B)"],
    )]));
    let report = compare(&project, &changed);
    assert!(report.differs);
    let events = report.events.as_ref().expect("event diff");
    assert_eq!(events.differs, 1);
    assert_eq!(events.rows[0].key, "Button_1");
    assert_eq!(events.rows[0].trigger, "OnClick");
}

#[test]
fn project_item_with_unread_script_still_compares_its_read_events() {
    let mut project = model(FormatKind::Project);
    project.screens.push(event_screen(vec![event_widget(
        Some("Button_1"),
        "Start",
        vec!["SetBit(Tag_A)"],
    )]));
    project.item_scripts_not_read = 1;
    project
        .unread_item_event_keys
        .insert(("Main".into(), "Button_1".into()));
    let mut panel = model(FormatKind::Fwx);
    panel.screens.push(event_screen(vec![event_widget(
        None,
        "Start",
        vec!["SetBit(Tag_A)"],
    )]));
    let report = compare(&project, &panel);
    assert!(!report.differs, "{report:?}");
    let events = report.events.as_ref().expect("events comparison");
    assert_eq!(
        (events.in_both, events.differs, events.rows.len()),
        (1, 0, 0)
    );
    assert!(
        report
            .not_compared
            .iter()
            .any(|row| row.what.contains("button events (1)") && row.only_in == Some("A")),
        "{:?}",
        report.not_compared
    );

    let mut changed = model(FormatKind::Fwx);
    changed.screens.push(event_screen(vec![event_widget(
        None,
        "Start",
        vec!["SetBit(Tag_B)"],
    )]));
    let report = compare(&project, &changed);
    assert!(report.differs, "{report:?}");
    let events = report.events.as_ref().expect("events comparison");
    assert_eq!((events.in_both, events.differs), (1, 1));
    assert_eq!(events.rows[0].trigger, "OnClick");
}

#[test]
fn panel_unread_event_keeps_shared_events_compared_and_absorbs_the_missing_one() {
    let mut project = model(FormatKind::Project);
    let mut project_widget = event_widget(Some("Button_1"), "Start", vec!["SetBit(Tag_A)"]);
    project_widget.events.push(EventBinding {
        key: "placeholder".into(),
        trigger: "OnButtonDown".into(),
        actions: vec!["SetBit(Tag_B)".into()],
        raw_actions: Vec::new(),
        unread_sections: Vec::new(),
    });
    project.screens.push(event_screen(vec![project_widget]));
    let mut panel = model(FormatKind::Fwx);
    let mut panel_widget = event_widget(None, "Start", vec!["SetBit(Tag_A)"]);
    panel_widget
        .unread_events
        .push("VIEW_BUTTONS in FUNC_X event 0x80380000 not read".into());
    panel.screens.push(event_screen(vec![panel_widget]));
    let report = compare(&project, &panel);
    assert!(!report.differs, "{report:?}");
    let events = report.events.as_ref().expect("events comparison");
    assert_eq!(
        (events.in_both, events.only_a, events.only_b, events.differs),
        (1, 0, 0, 0)
    );
    assert!(events.rows.is_empty(), "{:?}", events.rows);
    assert!(
        report
            .not_compared
            .iter()
            .any(|row| row.what.contains("button events not read (1)") && row.only_in == Some("B")),
        "{:?}",
        report.not_compared
    );

    let mut changed = model(FormatKind::Fwx);
    let mut changed_widget = event_widget(None, "Start", vec!["SetBit(Tag_Other)"]);
    changed_widget
        .unread_events
        .push("VIEW_BUTTONS in FUNC_X event 0x80380000 not read".into());
    changed.screens.push(event_screen(vec![changed_widget]));
    let report = compare(&project, &changed);
    assert!(report.differs, "{report:?}");
    let events = report.events.as_ref().expect("events comparison");
    assert_eq!(
        (events.in_both, events.only_a, events.only_b, events.differs),
        (1, 0, 0, 1)
    );
    assert_eq!(events.rows[0].trigger, "OnClick");
}

#[test]
fn panel_pair_unread_event_does_not_report_an_event_missing_on_that_side() {
    let mut panel_a = model(FormatKind::Fwx);
    let mut left = event_widget(None, "Start", vec!["SetBit(Tag_A)"]);
    left.unread_events
        .push("VIEW_BUTTONS in FUNC_X event 0x80380000 not read".into());
    panel_a.screens.push(event_screen(vec![left]));
    let mut panel_b = model(FormatKind::Fwx);
    let mut right = event_widget(None, "Start", vec!["SetBit(Tag_A)"]);
    right.events.push(EventBinding {
        key: "placeholder".into(),
        trigger: "OnButtonDown".into(),
        actions: vec!["SetBit(Tag_B)".into()],
        raw_actions: Vec::new(),
        unread_sections: Vec::new(),
    });
    panel_b.screens.push(event_screen(vec![right]));
    let report = compare(&panel_a, &panel_b);
    assert!(!report.differs, "{report:?}");
    let events = report.events.as_ref().expect("events comparison");
    assert_eq!(
        (events.in_both, events.only_a, events.only_b, events.differs),
        (1, 0, 0, 0)
    );

    let report = compare(&panel_b, &panel_a);
    assert!(!report.differs, "{report:?}");
    let events = report.events.as_ref().expect("events comparison");
    assert_eq!(
        (events.in_both, events.only_a, events.only_b, events.differs),
        (1, 0, 0, 0)
    );
    let row = report
        .not_compared
        .iter()
        .find(|row| row.what.contains("button events not read"))
        .expect("unread event row");
    assert_eq!(row.only_in, Some("B"));
    assert_eq!(
        row.what,
        "button events not read (1): VIEW_BUTTONS in FUNC_X event 0x80380000 not read (1)"
    );
}

#[test]
fn unread_event_row_groups_by_widget_section_function_section_and_code() {
    let mut panel_a = model(FormatKind::Fwx);
    let mut left = event_widget(None, "Start", vec!["SetBit(Tag_A)"]);
    left.unread_events = vec![
        "VIEW_BUTTONS in FUNC_X event 0x80380000 not read".into(),
        "VIEW_BUTTONS in FUNC_X event 0x80380000 not read".into(),
        "VIEW_BUTTONS in FUNC_Y event 0x80380000 not read".into(),
    ];
    panel_a.screens.push(event_screen(vec![left]));
    let mut panel_b = model(FormatKind::Fwx);
    panel_b.screens.push(event_screen(vec![event_widget(
        None,
        "Start",
        vec!["SetBit(Tag_A)"],
    )]));
    let report = compare(&panel_a, &panel_b);
    let row = report
        .not_compared
        .iter()
        .find(|row| row.only_in == Some("A") && row.what.starts_with("button events not read"))
        .expect("unread event row");
    assert_eq!(
        row.what,
        "button events not read (3): VIEW_BUTTONS in FUNC_X event 0x80380000 not read (2), VIEW_BUTTONS in FUNC_Y event 0x80380000 not read (1)"
    );
}

#[test]
fn an_unpaired_widget_is_reported_once_not_once_per_event() {
    let mut project = model(FormatKind::Project);
    project.screens.push(event_screen(vec![event_widget(
        Some("Button_1"),
        "Start",
        vec!["SetBit(Tag_A)"],
    )]));
    let mut extra = event_widget(None, "Extra", vec!["SetBit(Tag_A)"]);
    extra.events.push(EventBinding {
        key: "placeholder".into(),
        trigger: "OnButtonDown".into(),
        actions: vec!["SetBit(Tag_B)".into()],
        raw_actions: Vec::new(),
        unread_sections: Vec::new(),
    });
    let mut panel = model(FormatKind::Fwx);
    panel.screens.push(event_screen(vec![
        event_widget(None, "Start", vec!["SetBit(Tag_A)"]),
        extra,
    ]));
    let report = compare(&project, &panel);
    assert!(report.differs);
    assert_eq!(
        report.events.as_ref().map_or(0, |events| events.rows.len()),
        0
    );
    let screens = report.screens.as_ref().unwrap();
    assert_eq!(screens.differs, 1);
    assert_eq!(screens.only_b, 0);
    let fields = &screens.differ_rows[0].fields;
    assert_eq!(
        fields
            .iter()
            .filter(|field| field.name.starts_with("widget "))
            .count(),
        1,
        "{fields:?}"
    );
    assert!(
        fields.iter().any(|field| field.name == "widgets"),
        "{fields:?}"
    );
}
