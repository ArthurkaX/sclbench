#[allow(dead_code)]
#[path = "../../../../hmi/src/tests/testfile.rs"]
mod panel_testfile;
use super::compare::compare;
use super::model::{
    Alarm, AlarmBitAddress, Connection, ConnectionDetails, EventBinding, FormatKind, Limit,
    ListEntry, ListValue, LocalizedText, Model, NotUnderstood, Recipe, Screen, Tag, TextList,
    WidgetModel, WidgetRect, WidgetTagModel, language_label,
};
use super::{ROW_LIMIT, text as render_text};

fn model(format: FormatKind) -> Model {
    Model {
        path: "synthetic".into(),
        format,
        format_text: "synthetic".into(),
        device: None,
        languages: Vec::new(),
        connections: Vec::new(),
        tags: Vec::new(),
        alarms: Vec::new(),
        text_lists: Vec::new(),
        screens: Vec::new(),
        screen_issues: std::collections::BTreeMap::new(),
        event_issues: std::collections::BTreeMap::new(),
        limit_issues: std::collections::BTreeMap::new(),
        item_scripts_not_read: 0,
        item_scripts_known: true,
        unread_item_event_keys: std::collections::BTreeSet::new(),
        warnings: Vec::new(),
        global_events: Vec::new(),
        limits: Vec::new(),
        recipes: Vec::new(),
        exclusions: Default::default(),
        not_understood: Vec::new(),
    }
}

fn tag(
    name: &str,
    address: &str,
    type_text: &str,
    connection: Option<&str>,
    internal: bool,
) -> Tag {
    Tag {
        name: name.into(),
        address: address.into(),
        type_text: type_text.into(),
        connection: connection.map(str::to_owned),
        internal,
        understood: true,
    }
}

fn loc(lcid: u16, language: &str, body: &str) -> LocalizedText {
    LocalizedText {
        lcid: Some(lcid),
        language: language.into(),
        text: body.into(),
    }
}

fn bit(address: &str, connection: Option<&str>) -> AlarmBitAddress {
    AlarmBitAddress {
        address: address.into(),
        connection: connection.map(str::to_owned),
    }
}

fn alarm(
    number: i64,
    trigger: Option<&str>,
    acknowledge: Option<&str>,
    texts: Vec<LocalizedText>,
) -> Alarm {
    Alarm {
        number,
        trigger: trigger.map(|address| bit(address, None)),
        acknowledge: acknowledge.map(|address| bit(address, None)),
        texts,
        understood: true,
    }
}

fn entry(value: ListValue, texts: Vec<LocalizedText>) -> ListEntry {
    ListEntry { value, texts }
}

fn list(name: Option<&str>, entries: Vec<ListEntry>) -> TextList {
    TextList {
        index: 0,
        name: name.map(str::to_owned),
        tag: None,
        address: None,
        entries,
        understood: true,
    }
}

#[test]
fn tags_pair_by_name_then_unique_address_type_and_internal_apart() {
    let mut a = model(FormatKind::Project);
    a.tags = vec![
        tag("Keep", "DB1.DBW0", "Int", Some("PLC"), false),
        tag("OldName", "DB1.DBW2", "Int", Some("PLC"), false),
        tag("Moved", "DB1.DBW4", "Int", Some("PLC"), false),
        tag("Retyped", "DB1.DBW6", "Int", Some("PLC"), false),
        tag("OnlyA", "M1.0", "Bool", Some("PLC"), false),
        tag("Ambig1", "DB1.DBW8", "Int", Some("PLC"), false),
        tag("Ambig2", "DB1.DBW8", "Int", Some("PLC"), false),
    ];
    let mut b = model(FormatKind::Fwx);
    b.tags = vec![
        tag("Keep", "DB1.DBW0", "Int", Some("PLC"), false),
        tag("NewName", "DB1.DBW2", "Int", Some("PLC"), false),
        tag("Moved", "DB1.DBW10", "Int", Some("PLC"), false),
        tag("Retyped", "DB1.DBW6", "DWord", Some("PLC"), false),
        tag("OnlyB", "Q1.0", "Bool", Some("PLC"), false),
        tag(
            "Screen Number",
            "<Internal HMI>",
            "Internal(0x2002)",
            None,
            true,
        ),
        tag("AmbigX", "DB1.DBW8", "Int", Some("PLC"), false),
    ];
    let report = compare(&a, &b);
    assert_eq!(report.alike.tags_in_both, 3);
    assert_eq!(report.alike.tags_paired, 4);
    assert_eq!(report.alike.tags_renamed, 1);
    assert_eq!(report.tags.renamed, 1);
    assert_eq!(report.tags.renamed_rows[0].old, "OldName");
    assert_eq!(report.tags.renamed_rows[0].new, "NewName");
    assert_eq!(report.tags.address_differs, 1);
    assert_eq!(report.tags.type_differs, 1);
    assert_eq!(report.tags.only_a, 3);
    assert_eq!(report.tags.only_b, 3);
    assert_eq!(report.tags.internal_only_b, 1);
    assert_eq!(report.tags.internal_only_b_rows[0].name, "Screen Number");
    assert!(report.differs);
    assert_eq!(report.exit_code, 1);
}

#[test]
fn a_panel_internal_tag_only_in_the_backup_is_not_a_difference() {
    let mut a = model(FormatKind::Project);
    a.tags = vec![tag("Pump", "DB1.DBW0", "Int", Some("PLC"), false)];
    let mut b = model(FormatKind::Fwx);
    b.tags = vec![
        tag("Pump", "DB1.DBW0", "Int", Some("PLC"), false),
        tag(
            "Screen Number",
            "<Internal HMI>",
            "Internal(0x2002)",
            None,
            true,
        ),
    ];
    let report = compare(&a, &b);
    assert_eq!(report.tags.only_b, 1);
    assert_eq!(report.tags.internal_only_b, 1);
    assert!(!report.differs);
    assert_eq!(report.exit_code, 0);
}

#[test]
fn alarms_by_number_with_spaces_only_apart() {
    let mut a = model(FormatKind::Project);
    a.alarms = vec![
        alarm(
            1,
            Some("DB1.DBX0.0"),
            Some("DB1.DBX0.1"),
            vec![
                loc(1031, "de-DE", "Hallo Welt"),
                loc(1049, "ru-RU", "Hello  world"),
            ],
        ),
        alarm(2, None, None, vec![loc(1031, "de-DE", "Nur A")]),
        alarm(3, None, None, vec![loc(1031, "de-DE", "Eins zwei")]),
    ];
    let mut b = model(FormatKind::Fwx);
    b.alarms = vec![
        alarm(
            1,
            Some("DB1.DBX0.2"),
            None,
            vec![
                loc(1031, "de-DE", "Hallo Welt"),
                loc(1049, "ru-RU", "Hello world"),
            ],
        ),
        alarm(4, None, None, vec![loc(1031, "de-DE", "Nur B")]),
        alarm(3, None, None, vec![loc(1031, "de-DE", "Einszwei")]),
    ];
    let report = compare(&a, &b);
    assert_eq!(report.alarms.in_both, 2);
    assert_eq!(report.alarms.only_a, 1);
    assert_eq!(report.alarms.only_b, 1);
    assert_eq!(report.alarms.trigger_differs, 1);
    assert_eq!(report.alarms.acknowledge_differs, 1);
    assert_eq!(report.alarms.spaces_only, 1);
    assert_eq!(report.alarms.text_differs, 1);
    assert_eq!(report.alarms.spaces_only_rows[0].number, 1);
    assert_eq!(report.alarms.text_rows[0].number, 3);
    assert!(report.differs);
}

#[test]
fn text_lists_pair_by_entries_and_a_near_match_is_only_a_probably() {
    let mut a = model(FormatKind::Project);
    a.text_lists = vec![
        list(
            Some("Alpha"),
            vec![
                entry(
                    ListValue::Range { min: 0, max: 0 },
                    vec![loc(1031, "de-DE", "a")],
                ),
                entry(
                    ListValue::Range { min: 1, max: 1 },
                    vec![loc(1031, "de-DE", "b")],
                ),
            ],
        ),
        list(
            Some("Beta"),
            vec![
                entry(
                    ListValue::Range { min: 0, max: 0 },
                    vec![loc(1031, "de-DE", "x")],
                ),
                entry(
                    ListValue::Range { min: 1, max: 1 },
                    vec![loc(1031, "de-DE", "y")],
                ),
            ],
        ),
        list(
            Some("TieA"),
            vec![
                entry(
                    ListValue::Range { min: 0, max: 0 },
                    vec![loc(1031, "de-DE", "same")],
                ),
                entry(
                    ListValue::Range { min: 1, max: 1 },
                    vec![loc(1031, "de-DE", "ta")],
                ),
            ],
        ),
        list(
            Some("TieB"),
            vec![
                entry(
                    ListValue::Range { min: 0, max: 0 },
                    vec![loc(1031, "de-DE", "same")],
                ),
                entry(
                    ListValue::Range { min: 1, max: 1 },
                    vec![loc(1031, "de-DE", "tb")],
                ),
            ],
        ),
    ];
    let mut b = model(FormatKind::Fwx);
    b.text_lists = vec![
        list(
            None,
            vec![
                entry(
                    ListValue::Range { min: 0, max: 0 },
                    vec![loc(1031, "de-DE", "a")],
                ),
                entry(
                    ListValue::Range { min: 1, max: 1 },
                    vec![loc(1031, "de-DE", "b")],
                ),
            ],
        ),
        list(
            None,
            vec![
                entry(
                    ListValue::Range { min: 0, max: 0 },
                    vec![loc(1031, "de-DE", "a")],
                ),
                entry(
                    ListValue::Range { min: 1, max: 1 },
                    vec![loc(1031, "de-DE", "b")],
                ),
            ],
        ),
        list(
            None,
            vec![
                entry(
                    ListValue::Range { min: 0, max: 0 },
                    vec![loc(1031, "de-DE", "x")],
                ),
                entry(
                    ListValue::Range { min: 1, max: 1 },
                    vec![loc(1031, "de-DE", "changed")],
                ),
            ],
        ),
        list(
            None,
            vec![
                entry(
                    ListValue::Range { min: 0, max: 0 },
                    vec![loc(1031, "de-DE", "same")],
                ),
                entry(
                    ListValue::Range { min: 1, max: 1 },
                    vec![loc(1031, "de-DE", "other")],
                ),
            ],
        ),
    ];
    let report = compare(&a, &b);
    assert_eq!(report.text_lists.same, 2);
    assert_eq!(report.text_lists.probably, 1);
    assert_eq!(
        report.text_lists.probably_rows[0].name.as_deref(),
        Some("Beta")
    );
    assert_eq!(report.text_lists.probably_rows[0].entries.len(), 1);
    assert_eq!(report.text_lists.not_paired, 1);
    assert_eq!(report.text_lists.only_a, 0);
    assert_eq!(report.text_lists.only_in_project, 2);
    assert_eq!(report.text_lists.repeated, 1);
    assert_eq!(report.text_lists.only_b, 0);
    assert!(report.differs);
}

#[test]
fn a_not_paired_list_is_a_difference() {
    let mut a = model(FormatKind::Project);
    a.text_lists = vec![list(
        Some("Known"),
        vec![entry(
            ListValue::Range { min: 0, max: 0 },
            vec![loc(1031, "de-DE", "k")],
        )],
    )];
    let mut b = model(FormatKind::Fwx);
    b.text_lists = vec![
        list(
            None,
            vec![entry(
                ListValue::Range { min: 0, max: 0 },
                vec![loc(1031, "de-DE", "k")],
            )],
        ),
        list(
            None,
            vec![entry(
                ListValue::Range { min: 0, max: 0 },
                vec![loc(1031, "de-DE", "unknown")],
            )],
        ),
    ];
    let report = compare(&a, &b);
    assert_eq!(report.text_lists.same, 1);
    assert_eq!(report.text_lists.not_paired, 1);
    assert_eq!(report.text_lists.only_a, 0);
    assert!(report.differs);
    assert_eq!(report.exit_code, 1);
}

#[test]
fn not_understood_never_counts_as_equal_or_different() {
    let mut a = model(FormatKind::Project);
    a.tags.push(Tag {
        name: "Bad".into(),
        address: "<missing>".into(),
        type_text: "<missing>".into(),
        connection: None,
        internal: false,
        understood: false,
    });
    a.not_understood.push(NotUnderstood {
        kind: "tag",
        number: Some(0),
        name: Some("Bad".into()),
        section: None,
        reason: "address: unknown".into(),
    });
    let b = model(FormatKind::Project);
    let report = compare(&a, &b);
    assert_eq!(report.tags.only_a, 0);
    assert_eq!(report.tags.not_understood_a, 1);
    assert_eq!(report.not_understood.len(), 1);
    assert!(report.not_understood[0].reason.contains("unknown"));
    assert!(!report.differs);
    let rendered = render_text(&report, false);
    assert!(rendered.contains("not understood"), "{rendered}");
    assert!(rendered.contains("address: unknown"), "{rendered}");
}

#[test]
fn languages_connections_and_two_panels_screens_limits_recipes() {
    let mut a = model(FormatKind::Fwx);
    let mut b = model(FormatKind::Fwx);
    a.languages.push(super::model::Language {
        lcid: Some(1031),
        name: "de-DE".into(),
    });
    b.languages.push(super::model::Language {
        lcid: Some(1031),
        name: "de-DE".into(),
    });
    a.connections.push(Connection {
        name: "PLC".into(),
        details: Some(ConnectionDetails {
            device_index: 0,
            network_type: 2,
            plc_address: 6,
            rack: 0,
            slot: 1,
        }),
    });
    b.connections.push(Connection {
        name: "PLC".into(),
        details: Some(ConnectionDetails {
            device_index: 0,
            network_type: 2,
            plc_address: 7,
            rack: 0,
            slot: 1,
        }),
    });
    a.screens.push(Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 2,
        widget_details: Vec::new(),
        events: Vec::new(),
    });
    b.screens.push(Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 3,
        widget_details: Vec::new(),
        events: Vec::new(),
    });
    a.limits.push(Limit {
        index: 0,
        name: Some("Level".into()),
        tag: Some("T".into()),
        address: Some("DB1.DBW0".into()),
        value_type: 2,
        min: 0,
        max: 10,
        min_text: "0".into(),
        max_text: "10".into(),
        range: "0..10".into(),
        auth_level: None,
    });
    b.limits.push(Limit {
        index: 0,
        name: Some("Level".into()),
        tag: Some("T".into()),
        address: Some("DB1.DBW0".into()),
        value_type: 2,
        min: 0,
        max: 20,
        min_text: "0".into(),
        max_text: "20".into(),
        range: "0..20".into(),
        auth_level: None,
    });
    a.recipes.push(Recipe {
        element: "Recipe.Value".into(),
        tag: Some("T".into()),
        address: Some("DB1.DBW0".into()),
        type_text: Some("Int".into()),
    });
    b.recipes.push(Recipe {
        element: "Recipe.Value".into(),
        tag: Some("T".into()),
        address: Some("DB1.DBW2".into()),
        type_text: Some("Int".into()),
    });
    let report = compare(&a, &b);
    assert_eq!(report.connections.differs, 1);
    assert_eq!(report.screens.as_ref().unwrap().differs, 1);
    assert_eq!(report.limits.as_ref().unwrap().differs, 1);
    assert_eq!(report.recipes.as_ref().unwrap().differs, 1);
    assert!(report.differs);
    assert!(
        report
            .not_compared
            .iter()
            .any(|row| row.only_in.is_none() && row.what.contains("pictures"))
    );
}

#[test]
fn text_cuts_long_sections_and_all_shows_them() {
    let mut a = model(FormatKind::Project);
    a.tags
        .push(tag("Keep", "DB1.DBW0", "Int", Some("PLC"), false));
    let mut b = model(FormatKind::Project);
    b.tags
        .push(tag("Keep", "DB1.DBW0", "Int", Some("PLC"), false));
    for index in 0..25u16 {
        b.tags.push(tag(
            &format!("Only{index}"),
            &format!("DB2.DBW{}", index * 2),
            "Int",
            Some("PLC"),
            false,
        ));
    }
    let report = compare(&a, &b);
    assert_eq!(report.tags.only_b, 25);
    let cut = render_text(&report, false);
    assert!(
        cut.contains(&format!("and {} more (--all)", 25 - ROW_LIMIT)),
        "{cut}"
    );
    let full = render_text(&report, true);
    assert!(!full.contains("more (--all)"), "{full}");
    assert!(full.contains("Only24"), "{full}");
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["tags"]["only_b_rows"].as_array().unwrap().len(), 25);
}

#[test]
fn language_labels_follow_the_hmi_outputs() {
    assert_eq!(language_label(Some(1031), "de-DE"), "de-DE (0x0407)");
    assert_eq!(language_label(None, "language 3"), "language 3");
}

#[test]
fn a_renamed_tag_is_a_difference() {
    let mut a = model(FormatKind::Project);
    a.tags
        .push(tag("OldName", "DB1.DBW0", "Int", Some("PLC"), false));
    let mut b = model(FormatKind::Project);
    b.tags
        .push(tag("NewName", "DB1.DBW0", "Int", Some("PLC"), false));
    let report = compare(&a, &b);
    assert_eq!(report.tags.renamed, 1);
    assert_eq!(report.tags.only_a, 0);
    assert_eq!(report.tags.only_b, 0);
    assert_eq!(report.tags.address_differs, 0);
    assert_eq!(report.tags.type_differs, 0);
    assert!(report.differs);
    assert_eq!(report.exit_code, 1);
}

#[test]
fn two_unnamed_sides_try_a_unique_near_match_as_the_same_list() {
    let mut a = model(FormatKind::Fwx);
    a.text_lists = vec![
        list(
            None,
            vec![
                entry(
                    ListValue::Range { min: 0, max: 0 },
                    vec![loc(1031, "de-DE", "keep")],
                ),
                entry(
                    ListValue::Range { min: 1, max: 1 },
                    vec![loc(1031, "de-DE", "old")],
                ),
            ],
        ),
        list(
            None,
            vec![entry(
                ListValue::Range { min: 0, max: 0 },
                vec![loc(1031, "de-DE", "alpha")],
            )],
        ),
    ];
    let mut b = model(FormatKind::Fwx);
    b.text_lists = vec![
        list(
            None,
            vec![
                entry(
                    ListValue::Range { min: 0, max: 0 },
                    vec![loc(1031, "de-DE", "keep")],
                ),
                entry(
                    ListValue::Range { min: 1, max: 1 },
                    vec![loc(1031, "de-DE", "new")],
                ),
            ],
        ),
        list(
            None,
            vec![entry(
                ListValue::Range { min: 0, max: 0 },
                vec![loc(1031, "de-DE", "beta")],
            )],
        ),
    ];
    let report = compare(&a, &b);
    assert_eq!(report.text_lists.same, 0);
    assert_eq!(report.text_lists.probably, 1);
    assert_eq!(report.text_lists.probably_rows[0].name, None);
    assert!(report.text_lists.probably_rows[0].other.is_some());
    assert_eq!(report.text_lists.probably_rows[0].entries.len(), 1);
    assert_eq!(report.text_lists.not_paired, 2);
    assert!(report.differs);
    let rendered = render_text(&report, false);
    assert!(rendered.contains("probably the same list"), "{rendered}");
}

#[test]
fn two_alarms_of_one_number_pair_in_order_and_the_rest_is_only_one_side() {
    let mut a = model(FormatKind::Project);
    a.alarms = vec![
        alarm(5, None, None, vec![loc(1031, "de-DE", "a")]),
        alarm(5, None, None, vec![loc(1031, "de-DE", "b")]),
        alarm(6, None, None, vec![loc(1031, "de-DE", "x")]),
    ];
    let mut b = model(FormatKind::Project);
    b.alarms = vec![
        alarm(5, None, None, vec![loc(1031, "de-DE", "a")]),
        alarm(5, None, None, vec![loc(1031, "de-DE", "c")]),
        alarm(6, None, None, vec![loc(1031, "de-DE", "x")]),
        alarm(6, None, None, vec![loc(1031, "de-DE", "y")]),
    ];
    let report = compare(&a, &b);
    assert_eq!(report.alarms.in_both, 3);
    assert_eq!(report.alarms.only_a, 0);
    assert_eq!(report.alarms.only_b, 1);
    assert_eq!(report.alarms.text_differs, 1);
    assert_eq!(report.alarms.text_rows[0].number, 5);
    assert_eq!(report.alarms.text_rows[0].a.as_deref(), Some("b"));
    assert_eq!(report.alarms.text_rows[0].b.as_deref(), Some("c"));
    assert_eq!(report.alarms.only_b_rows[0].number, 6);
    assert_eq!(report.alarms.only_b_rows[0].texts[0].text, "y");
    assert!(report.differs);
}

#[test]
fn a_near_match_must_be_unique_on_both_sides() {
    let mut a = model(FormatKind::Project);
    a.text_lists = vec![
        list(
            Some("N1"),
            vec![
                entry(
                    ListValue::Range { min: 0, max: 0 },
                    vec![loc(1031, "de-DE", "n1")],
                ),
                entry(
                    ListValue::Range { min: 1, max: 1 },
                    vec![loc(1031, "de-DE", "y")],
                ),
                entry(
                    ListValue::Range { min: 2, max: 2 },
                    vec![loc(1031, "de-DE", "z")],
                ),
            ],
        ),
        list(
            Some("N2"),
            vec![entry(
                ListValue::Range { min: 0, max: 0 },
                vec![loc(1031, "de-DE", "x")],
            )],
        ),
    ];
    let mut b = model(FormatKind::Fwx);
    b.text_lists = vec![
        list(
            None,
            vec![
                entry(
                    ListValue::Range { min: 0, max: 0 },
                    vec![loc(1031, "de-DE", "n1")],
                ),
                entry(
                    ListValue::Range { min: 1, max: 1 },
                    vec![loc(1031, "de-DE", "y")],
                ),
                entry(
                    ListValue::Range { min: 2, max: 2 },
                    vec![loc(1031, "de-DE", "w")],
                ),
            ],
        ),
        list(
            None,
            vec![entry(
                ListValue::Range { min: 0, max: 0 },
                vec![loc(1031, "de-DE", "n1")],
            )],
        ),
    ];
    let report = compare(&a, &b);
    assert_eq!(report.text_lists.probably, 1);
    assert_eq!(
        report.text_lists.probably_rows[0].name.as_deref(),
        Some("N1")
    );
    assert_eq!(report.text_lists.not_paired, 1);
    assert_eq!(report.text_lists.not_paired_b_rows.len(), 1);
    assert_eq!(report.text_lists.only_a, 0);
    assert_eq!(report.text_lists.only_in_project, 1);
    assert_eq!(
        report.text_lists.only_in_project_rows[0].name.as_deref(),
        Some("N2")
    );
    assert!(report.differs);
}

#[test]
fn alarm_trigger_and_acknowledge_connections_compare_when_both_sides_know_them() {
    let mut a = model(FormatKind::Project);
    a.alarms = vec![Alarm {
        number: 7,
        trigger: Some(bit("DB20.DBX621.3", Some("Line_A"))),
        acknowledge: Some(bit("DB20.DBX621.4", Some("Line_A"))),
        texts: vec![loc(1031, "de-DE", "Alarm")],
        understood: true,
    }];
    let mut b = model(FormatKind::Project);
    b.alarms = vec![Alarm {
        number: 7,
        trigger: Some(bit("DB20.DBX621.3", Some("Line_B"))),
        acknowledge: Some(bit("DB20.DBX621.4", Some("Line_B"))),
        texts: vec![loc(1031, "de-DE", "Alarm")],
        understood: true,
    }];
    let report = compare(&a, &b);
    assert_eq!(report.alarms.trigger_differs, 1);
    assert_eq!(report.alarms.acknowledge_differs, 1);
    assert_eq!(
        report.alarms.trigger_rows[0].a.as_deref(),
        Some("DB20.DBX621.3 (connection Line_A)")
    );
    assert_eq!(
        report.alarms.trigger_rows[0].b.as_deref(),
        Some("DB20.DBX621.3 (connection Line_B)")
    );
    assert!(report.differs);
    assert_eq!(report.exit_code, 1);

    let mut unknown_trigger = model(FormatKind::Project);
    unknown_trigger.alarms = vec![Alarm {
        number: 7,
        trigger: Some(bit("DB20.DBX621.3", None)),
        acknowledge: Some(bit("DB20.DBX621.4", None)),
        texts: vec![loc(1031, "de-DE", "Alarm")],
        understood: true,
    }];
    let report = compare(&a, &unknown_trigger);
    assert_eq!(report.alarms.trigger_differs, 0);
    assert_eq!(report.alarms.acknowledge_differs, 0);
    assert!(!report.differs);
    assert_eq!(report.exit_code, 0);
}

#[test]
fn spaces_only_alarm_text_changes_count_as_a_difference() {
    let mut a = model(FormatKind::Project);
    a.alarms = vec![alarm(
        7,
        None,
        None,
        vec![loc(1031, "de-DE", "Pump stopped")],
    )];
    let mut b = model(FormatKind::Project);
    b.alarms = vec![alarm(
        7,
        None,
        None,
        vec![loc(1031, "de-DE", "Pump stopped ")],
    )];
    let report = compare(&a, &b);
    assert_eq!(report.alarms.spaces_only, 1);
    assert_eq!(report.alarms.text_differs, 0);
    assert_eq!(report.alarms.spaces_only_rows.len(), 1);
    assert!(report.differs);
    assert_eq!(report.exit_code, 1);
}

#[test]
fn duplicate_text_list_entries_are_kept_and_compared_by_count_and_texts() {
    let entries_both = vec![
        entry(
            ListValue::Range { min: 0, max: 0 },
            vec![loc(1031, "de-DE", "First")],
        ),
        entry(
            ListValue::Range { min: 0, max: 0 },
            vec![loc(1031, "de-DE", "Second")],
        ),
    ];
    let mut a = model(FormatKind::Project);
    a.text_lists = vec![list(Some("List_One"), entries_both)];
    let mut b = model(FormatKind::Project);
    b.text_lists = vec![list(
        Some("List_One"),
        vec![entry(
            ListValue::Range { min: 0, max: 0 },
            vec![loc(1031, "de-DE", "Second")],
        )],
    )];
    let report = compare(&a, &b);
    assert_eq!(report.text_lists.same, 0);
    assert_eq!(report.text_lists.entries_differ, 1);
    assert_eq!(report.text_lists.differ_rows[0].entries.len(), 1);
    assert_eq!(
        report.text_lists.differ_rows[0].entries[0]
            .a
            .as_ref()
            .map(Vec::len),
        Some(2)
    );
    assert_eq!(
        report.text_lists.differ_rows[0].entries[0]
            .b
            .as_ref()
            .map(Vec::len),
        Some(1)
    );
    assert!(report.differs);
    assert_eq!(report.exit_code, 1);

    let mut c = model(FormatKind::Project);
    c.text_lists = vec![list(
        Some("List_One"),
        vec![
            entry(
                ListValue::Range { min: 0, max: 0 },
                vec![loc(1031, "de-DE", "First")],
            ),
            entry(
                ListValue::Range { min: 0, max: 0 },
                vec![loc(1031, "de-DE", "Second")],
            ),
        ],
    )];
    let report = compare(&a, &c);
    assert_eq!(report.text_lists.same, 1);
    assert_eq!(report.text_lists.entries_differ, 0);
    assert!(!report.differs);
}

#[test]
fn events_compare_global_and_per_screen_bindings_and_ignore_indexes() {
    let binding = |key: &str, trigger: &str, actions: &[&str]| EventBinding {
        key: key.into(),
        trigger: trigger.into(),
        actions: actions.iter().map(|a| (*a).into()).collect(),
        raw_actions: Vec::new(),
        unread_sections: Vec::new(),
    };
    let mut a = model(FormatKind::Fwx);
    let mut b = model(FormatKind::Fwx);
    a.global_events = vec![
        binding("F1", "press (event 1)", &["SetBit(Start)"]),
        binding("F2", "release (event 3)", &["ClearMessages()"]),
    ];
    b.global_events = vec![
        binding("F2", "release (event 3)", &["ClearMessages()"]),
        binding("F1", "press (event 1)", &["ResetBit(Start)"]),
    ];
    a.screens.push(Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 0,
        widget_details: Vec::new(),
        events: vec![
            binding("F3", "press (event 1)", &["ActivateScreen(First)"]),
            binding("F4", "press (event 1)", &["ActivateScreen(Second)"]),
        ],
    });
    b.screens.push(Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 0,
        widget_details: Vec::new(),
        events: vec![
            binding("F4", "press (event 1)", &["ActivateScreen(Second)"]),
            binding("F3", "press (event 1)", &["ActivateScreen(Other)"]),
        ],
    });
    let report = compare(&a, &b);
    let events = report.events.clone().unwrap();
    assert_eq!(events.in_both, 4);
    assert_eq!(events.differs, 2);
    assert_eq!(events.only_a, 0);
    assert_eq!(events.only_b, 0);
    assert_eq!(events.rows.len(), 2);
    let text = render_text(&report, true);
    assert!(text.contains("Keys and buttons: 4 in both"), "{text}");
    assert!(text.contains("global | F1 press"), "{text}");
    assert!(text.contains("SetBit(Start) -> ResetBit(Start)"), "{text}");
    assert!(text.contains("screen 1 Main | F3 press"), "{text}");
    assert!(
        text.contains("ActivateScreen(First) -> ActivateScreen(Other)"),
        "{text}"
    );
    assert_eq!(report.exit_code, 1);

    let mut c = model(FormatKind::Fwx);
    c.global_events = vec![
        binding("F1", "press (event 1)", &["SetBit(Start)"]),
        binding("F2", "release (event 3)", &["ClearMessages()"]),
    ];
    c.screens.push(Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 0,
        widget_details: Vec::new(),
        events: vec![
            binding("F3", "press (event 1)", &["ActivateScreen(First)"]),
            binding("F4", "press (event 1)", &["ActivateScreen(Second)"]),
        ],
    });
    let report = compare(&a, &c);
    assert_eq!(report.events.as_ref().unwrap().differs, 0);
    assert!(!report.differs);
}

#[test]
fn limits_pair_by_content_then_same_tag_and_never_different_tags() {
    let limit = |index: usize, name: Option<&str>, tag: &str, range: &str, max: u32| Limit {
        index,
        name: name.map(str::to_owned),
        tag: Some(tag.into()),
        address: Some(format!("DB1.{tag}")),
        value_type: 2,
        min: 0,
        max,
        min_text: "0".into(),
        max_text: max.to_string(),
        range: range.into(),
        auth_level: None,
    };
    let mut a = model(FormatKind::Fwx);
    a.limits = vec![
        limit(0, Some("One~0"), "T1", "0..10", 10),
        limit(1, Some("Two~1"), "T2", "0..20", 20),
        limit(2, Some("Three~2"), "T3", "0..30", 30),
    ];
    let mut b = model(FormatKind::Fwx);
    b.limits = vec![
        limit(7, Some("Two~7"), "T2", "0..20", 20),
        limit(8, Some("Three~8"), "T3", "0..99", 99),
        limit(9, Some("One~9"), "T1", "0..10", 10),
        limit(10, Some("Other~10"), "T4", "0..30", 30),
    ];
    let report = compare(&a, &b);
    let limits = report.limits.as_ref().unwrap();
    assert_eq!(limits.in_both, 3);
    assert_eq!(limits.differs, 1);
    assert_eq!(limits.only_a, 0);
    assert_eq!(limits.only_b, 1);
    assert_eq!(limits.differ_rows[0].name.as_deref(), Some("Three~2"));
    assert_eq!(limits.differ_rows[0].fields[0].name, "range");
    let text = render_text(&report, true);
    assert!(
        text.contains("Limits: 3 in both, 0 only in A, 1 only in B, 1 differs"),
        "{text}"
    );
    assert!(!text.contains("differs: ?"), "{text}");
    assert!(report.differs);
}

#[test]
fn screens_compare_widget_caption_tag_text_list_and_position() {
    let caption = |text: &str| LocalizedText {
        lcid: Some(1031),
        language: "de-DE".into(),
        text: text.into(),
    };
    let widget =
        |kind: &str, x1: i64, caption_text: &str, tag_name: &str, list: Option<&str>| WidgetModel {
            kind: kind.into(),
            name: None,
            rect: Some(WidgetRect {
                x1,
                y1: 0,
                x2: x1 + 10,
                y2: 10,
            }),
            captions: vec![caption(caption_text)],
            tag: Some(WidgetTagModel {
                name: tag_name.into(),
                address: format!("DB1.{tag_name}"),
                type_text: "Int".into(),
                via: "direct".into(),
            }),
            layer: None,
            tag_known: true,
            text_list: list.map(|text| {
                vec![ListEntry {
                    value: ListValue::Range { min: 0, max: 0 },
                    texts: vec![caption(text)],
                }]
            }),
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
    let mut a = model(FormatKind::Fwx);
    a.screens
        .push(screen(vec![widget("VIEW_BUTTONS", 0, "Start", "T1", None)]));
    let mut b = model(FormatKind::Fwx);
    b.screens
        .push(screen(vec![widget("VIEW_BUTTONS", 5, "Start", "T1", None)]));
    let report = compare(&a, &b);
    let screens = report.screens.as_ref().unwrap();
    assert_eq!(screens.differs, 1);
    assert_eq!(screens.differ_rows[0].fields.len(), 1);
    assert_eq!(
        screens.differ_rows[0].fields[0].name,
        "widget VIEW_BUTTONS position"
    );
    assert!(report.differs);

    let mut c = model(FormatKind::Fwx);
    c.screens.push(screen(vec![widget(
        "VIEW_OUT",
        0,
        "Changed",
        "T2",
        Some("Alpha"),
    )]));
    let mut d = model(FormatKind::Fwx);
    d.screens.push(screen(vec![widget(
        "VIEW_OUT",
        0,
        "Start",
        "T1",
        Some("Beta"),
    )]));
    let report = compare(&c, &d);
    let fields = &report.screens.as_ref().unwrap().differ_rows[0].fields;
    let names: Vec<&str> = fields.iter().map(|field| field.name.as_str()).collect();
    assert!(names.contains(&"widget VIEW_OUT caption"), "{names:?}");
    assert!(names.contains(&"widget VIEW_OUT tag"), "{names:?}");
    assert!(names.contains(&"widget VIEW_OUT text list"), "{names:?}");
}

#[test]
fn project_only_text_lists_are_not_a_difference_and_repeats_are_said() {
    let used = list(
        Some("Used"),
        vec![entry(
            ListValue::Range { min: 0, max: 0 },
            vec![loc(1031, "de-DE", "used")],
        )],
    );
    let unused = list(
        Some("Unused"),
        vec![entry(
            ListValue::Range { min: 0, max: 0 },
            vec![loc(1031, "de-DE", "unused")],
        )],
    );
    let mut a = model(FormatKind::Project);
    a.text_lists = vec![used.clone(), unused];
    let mut b = model(FormatKind::Fwx);
    b.text_lists = vec![
        list(
            None,
            vec![entry(
                ListValue::Range { min: 0, max: 0 },
                vec![loc(1031, "de-DE", "used")],
            )],
        ),
        list(
            None,
            vec![entry(
                ListValue::Range { min: 0, max: 0 },
                vec![loc(1031, "de-DE", "used")],
            )],
        ),
    ];
    let report = compare(&a, &b);
    assert_eq!(report.text_lists.same, 2);
    assert_eq!(report.text_lists.repeated, 1);
    assert_eq!(report.text_lists.only_in_project, 1);
    assert_eq!(report.text_lists.only_a, 0);
    assert_eq!(report.text_lists.only_b, 0);
    assert!(!report.differs);
    assert_eq!(report.exit_code, 0);
    let text = render_text(&report, true);
    assert!(
        text.contains("(1 project list compiled more than once)"),
        "{text}"
    );
    assert!(text.contains("1 only in the project"), "{text}");
    assert!(
        text.contains("only in the project (a panel holds only the lists its screens use):"),
        "{text}"
    );

    let mut panel = model(FormatKind::Fwx);
    panel.text_lists = vec![used];
    let mut project = model(FormatKind::Project);
    project.text_lists = vec![
        list(
            Some("Used"),
            vec![entry(
                ListValue::Range { min: 0, max: 0 },
                vec![loc(1031, "de-DE", "used")],
            )],
        ),
        list(
            Some("More"),
            vec![entry(
                ListValue::Range { min: 0, max: 0 },
                vec![loc(1031, "de-DE", "more")],
            )],
        ),
    ];
    let report = compare(&panel, &project);
    assert_eq!(report.text_lists.only_in_project, 1);
    assert_eq!(report.text_lists.only_a, 0);
    assert_eq!(report.text_lists.only_b, 0);
    assert!(!report.differs);
    let text = render_text(&report, true);
    assert!(text.contains("only in the project"), "{text}");
}

#[test]
fn an_equal_text_ends_with_what_was_not_compared_yet() {
    let mut a = model(FormatKind::Project);
    let mut b = model(FormatKind::Project);
    a.tags.push(Tag {
        name: "T".into(),
        address: "DB1.DBW0".into(),
        type_text: "Int".into(),
        connection: Some("CPU".into()),
        internal: false,
        understood: true,
    });
    b.tags = a.tags.clone();
    let report = compare(&a, &b);
    assert!(!report.differs);
    assert_eq!(report.exit_code, 0);
    let text = render_text(&report, true);
    let last = text.lines().last().unwrap_or("");
    assert!(
        last.starts_with("no difference in what was compared; not compared: "),
        "{text}"
    );
    assert!(last.contains("comments"), "{text}");

    let mut panel_a = model(FormatKind::Fwx);
    let mut panel_b = model(FormatKind::Fwx);
    panel_a.screens.push(Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 0,
        widget_details: Vec::new(),
        events: Vec::new(),
    });
    panel_b.screens = panel_a.screens.clone();
    let report = compare(&panel_a, &panel_b);
    assert!(!report.differs);
    let text = render_text(&report, true);
    let last = text.lines().last().unwrap_or("");
    assert!(
        last.starts_with("no difference in what was compared; not compared: "),
        "{text}"
    );
    assert!(last.contains("pictures"), "{text}");

    let mut c = model(FormatKind::Project);
    c.tags = a.tags.clone();
    c.tags[0].name = "Renamed".into();
    let report = compare(&a, &c);
    assert!(report.differs);
    let text = render_text(&report, true);
    assert!(
        !text.contains("no difference in what was compared"),
        "{text}"
    );
}

#[test]
fn unread_event_action_content_is_counted_in_paired_bindings_and_says_so() {
    let binding = |key: &str, trigger: &str, actions: &[&str], unread: &[&str]| EventBinding {
        key: key.into(),
        trigger: trigger.into(),
        actions: actions.iter().map(|a| (*a).into()).collect(),
        raw_actions: Vec::new(),
        unread_sections: unread.iter().map(|s| (*s).into()).collect(),
    };
    let mut a = model(FormatKind::Fwx);
    let mut b = model(FormatKind::Fwx);
    // Same visible action text (a system variable record we do not read),
    // both sides have two unread actions in paired bindings.
    let actions = ["Other(FUNC_OFFLINE)", "Other(FUNC_SETSYSVAR)"];
    a.global_events = vec![binding(
        "F1",
        "press (event 1)",
        &actions,
        &["FUNC_SETSYSVAR", "FUNC_OFFLINE"],
    )];
    b.global_events = vec![binding(
        "F1",
        "press (event 1)",
        &actions,
        &["FUNC_OFFLINE", "FUNC_SETSYSVAR"],
    )];
    let report = compare(&a, &b);
    assert!(!report.differs);
    assert_eq!(report.exit_code, 0);
    let row = report
        .not_compared
        .iter()
        .find(|row| row.what.starts_with("parameters not compared in"))
        .expect("event action content row");
    assert_eq!(
        row.what,
        "parameters not compared in 2 event actions (FUNC_OFFLINE, FUNC_SETSYSVAR)"
    );
    assert_eq!(row.only_in, None);
    assert_eq!(row.sections, vec!["events"]);
    let text = render_text(&report, true);
    assert!(
        text.contains(
            "not compared yet: parameters not compared in 2 event actions (FUNC_OFFLINE, FUNC_SETSYSVAR)"
        ),
        "{text}"
    );
    let last = text.lines().last().unwrap_or("");
    assert!(
        last.starts_with("no difference in what was compared; not compared: "),
        "{text}"
    );
    assert!(
        last.contains("parameters not compared in 2 event actions"),
        "{text}"
    );

    // Unequal counts are said per side; an unpaired binding is not counted.
    let mut c = model(FormatKind::Fwx);
    let mut d = model(FormatKind::Fwx);
    c.global_events = vec![
        binding(
            "F1",
            "press (event 1)",
            &actions,
            &["FUNC_OFFLINE", "FUNC_SETSYSVAR"],
        ),
        binding(
            "F2",
            "press (event 1)",
            &["Other(FUNC_EXTRA)"],
            &["FUNC_EXTRA"],
        ),
    ];
    d.global_events = vec![binding(
        "F1",
        "press (event 1)",
        &actions,
        &["FUNC_OFFLINE"],
    )];
    let report = compare(&c, &d);
    let row = report
        .not_compared
        .iter()
        .find(|row| row.what.starts_with("parameters not compared in"))
        .expect("event action content row");
    assert_eq!(
        row.what,
        "parameters not compared in 2 in A, 1 in B event actions (FUNC_OFFLINE, FUNC_SETSYSVAR)"
    );
}

#[test]
fn equal_project_other_actions_say_parameters_not_compared_with_a_count() {
    let binding = EventBinding {
        key: "F1".into(),
        trigger: "press (event 1)".into(),
        actions: vec!["Other(FUNC_SETSYSVAR)".into()],
        raw_actions: vec![sclbench_hmi::Action::Other {
            section: "FUNC_SETSYSVAR".into(),
            index: 0,
        }],
        unread_sections: vec!["FUNC_SETSYSVAR".into()],
    };
    let mut a = model(FormatKind::Project);
    a.global_events = vec![binding.clone()];
    let mut b = model(FormatKind::Project);
    b.global_events = vec![binding];
    let report = compare(&a, &b);
    assert!(!report.differs, "{report:?}");
    assert_eq!(report.events.as_ref().unwrap().in_both, 1);
    let row = report
        .not_compared
        .iter()
        .find(|row| row.sections == vec!["events"])
        .expect("not compared row for unread parameters");
    assert_eq!(
        row.what,
        "parameters not compared in 1 event action (FUNC_SETSYSVAR)"
    );
    assert_eq!(row.only_in, None);
}

#[test]
fn changed_device_mode_is_an_event_difference_and_not_unread() {
    let binding = |key: &str, mode: u32| EventBinding {
        key: key.into(),
        trigger: "press (event 1)".into(),
        actions: vec![format!("SetDeviceMode({mode})")],
        raw_actions: Vec::new(),
        unread_sections: Vec::new(),
    };
    let mut a = model(FormatKind::Fwx);
    let mut b = model(FormatKind::Fwx);
    a.global_events = vec![binding("F13", 2)];
    b.global_events = vec![binding("F13", 0)];
    let report = compare(&a, &b);
    assert!(report.differs);
    assert_eq!(report.exit_code, 1);
    assert_eq!(report.events.as_ref().expect("events diff").differs, 1);
    assert!(
        report
            .not_compared
            .iter()
            .all(|row| !row.what.starts_with("parameters not compared in"))
    );
}

#[test]
fn button_events_are_not_compared_only_with_a_count_or_unknown() {
    let mut panel = model(FormatKind::Fwx);
    panel.screens.push(Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        size_known: true,
        widgets: 0,
        widget_details: Vec::new(),
        events: Vec::new(),
    });

    let mut project = model(FormatKind::Project);
    project.item_scripts_known = true;
    project.item_scripts_not_read = 0;
    let report = compare(&project, &panel);
    assert!(
        report
            .not_compared
            .iter()
            .all(|row| !row.sections.contains(&"button_events")),
        "{:?}",
        report.not_compared
    );
    assert!(
        report
            .not_compared
            .iter()
            .all(|row| !row.what.contains("button events")),
        "{:?}",
        report.not_compared
    );

    project.item_scripts_not_read = 2;
    let report = compare(&panel, &project);
    let row = report
        .not_compared
        .iter()
        .find(|row| row.sections.contains(&"button_events"))
        .expect("button events row with a count");
    assert!(row.what.contains("button events (2)"), "{row:?}");
    assert_eq!(row.only_in, Some("B"));

    let mut other = model(FormatKind::Project);
    other.item_scripts_not_read = 2;
    let report = compare(&project, &other);
    let row = report
        .not_compared
        .iter()
        .find(|row| row.sections.contains(&"button_events"))
        .expect("button events row in both");
    assert!(row.what.contains("button events (2 in both)"), "{row:?}");
    assert_eq!(row.only_in, None);

    other.item_scripts_not_read = 3;
    let report = compare(&project, &other);
    let row = report
        .not_compared
        .iter()
        .find(|row| row.sections.contains(&"button_events"))
        .expect("button events row per side");
    assert!(
        row.what.contains("button events (2 in A, 3 in B)"),
        "{row:?}"
    );

    project.item_scripts_known = false;
    project.item_scripts_not_read = 0;
    let report = compare(&project, &panel);
    let row = report
        .not_compared
        .iter()
        .find(|row| row.sections.contains(&"button_events"))
        .expect("unknown button events keep the general line");
    assert!(row.what.contains("button events,"), "{row:?}");
}

#[test]
fn equal_project_comparisons_compare_screens_events_and_limits_and_name_what_is_left() {
    let panel = model(FormatKind::Fwx);
    let project = model(FormatKind::Project);
    for (a, b) in [(&project, &panel), (&panel, &project), (&project, &project)] {
        let report = compare(a, b);
        assert!(!report.differs);
        assert_eq!(report.exit_code, 0);
        assert!(report.screens.is_some());
        assert!(report.events.is_some());
        assert!(report.limits.is_some());
        let text = render_text(&report, true);
        let last = text.lines().last().unwrap_or("");
        assert!(
            last.starts_with("no difference in what was compared; not compared: "),
            "{text}"
        );
        assert!(last.contains("comments"), "{text}");
        let json = serde_json::to_value(&report).unwrap();
        let rows = json["not_compared"].as_array().unwrap();
        assert!(
            rows.iter().all(|row| {
                let sections = row["sections"].as_array().unwrap();
                !sections
                    .iter()
                    .any(|key| key == "screens" || key == "events" || key == "limits")
            }),
            "{json}"
        );
        if !a.format.is_panel() && !b.format.is_panel() {
            assert!(rows.iter().any(|row| row["what"] == "recipes"), "{json}");
        }
    }
}

#[test]
fn compare_sources_names_the_side_that_failed_with_equal_file_names() {
    use super::{CompareSide, PanelSource, compare_sources};
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let root = std::env::temp_dir().join(format!(
        "sclbench-diff-side-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let first = root.join("first");
    let second = root.join("second");
    std::fs::create_dir_all(&first).unwrap();
    std::fs::create_dir_all(&second).unwrap();
    let good = sclbench_hmi::wincc::sample::project_bytes();
    let a = first.join("project.hmi");
    let b = second.join("project.hmi");
    std::fs::write(&a, b"not a project").unwrap();
    std::fs::write(&b, &good).unwrap();
    let error = compare_sources(&PanelSource::path(&a), &PanelSource::path(&b)).unwrap_err();
    assert_eq!(error.side, CompareSide::A, "{error:?}");
    assert!(error.message.contains("first"));

    std::fs::write(&a, &good).unwrap();
    std::fs::write(&b, b"not a project").unwrap();
    let error = compare_sources(&PanelSource::path(&a), &PanelSource::path(&b)).unwrap_err();
    assert_eq!(error.side, CompareSide::B, "{error:?}");
    assert!(error.message.contains("second"));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn mixed_named_and_unnamed_near_match_keeps_a_and_b_in_text_json_and_both_directions() {
    let mut named = model(FormatKind::Project);
    named.text_lists = vec![list(
        Some("Choice"),
        vec![
            entry(
                ListValue::Range { min: 0, max: 0 },
                vec![loc(1031, "de-DE", "Off")],
            ),
            entry(
                ListValue::Range { min: 1, max: 1 },
                vec![loc(1031, "de-DE", "Start")],
            ),
        ],
    )];
    let mut unnamed = model(FormatKind::Fwx);
    unnamed.text_lists = vec![list(
        None,
        vec![
            entry(
                ListValue::Range { min: 0, max: 0 },
                vec![loc(1031, "de-DE", "Off")],
            ),
            entry(
                ListValue::Range { min: 1, max: 1 },
                vec![loc(1031, "de-DE", "Run")],
            ),
        ],
    )];
    for (a, b, a_text, b_text) in [
        (&named, &unnamed, "Start", "Run"),
        (&unnamed, &named, "Run", "Start"),
    ] {
        let report = compare(a, b);
        assert_eq!(report.text_lists.probably, 1);
        let row = &report.text_lists.probably_rows[0];
        let entry = row
            .entries
            .iter()
            .find(|entry| entry.value == "range 1..=1")
            .expect("value 1 differs");
        assert_eq!(
            entry.a.as_ref().unwrap()[0].text,
            a_text,
            "A column in {a_text}/{b_text}"
        );
        assert_eq!(
            entry.b.as_ref().unwrap()[0].text,
            b_text,
            "B column in {a_text}/{b_text}"
        );
        let rendered = render_text(&report, false);
        let expected = format!("1: de-DE (0x0407): \"{a_text}\" -> de-DE (0x0407): \"{b_text}\"");
        assert!(rendered.contains(&expected), "{rendered}");
        let value = serde_json::to_value(&report).unwrap();
        let json_entry = value["text_lists"]["probably_rows"][0]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["value"] == "range 1..=1")
            .unwrap();
        assert_eq!(json_entry["a"][0]["text"], a_text);
        assert_eq!(json_entry["b"][0]["text"], b_text);
    }
}

#[test]
fn kept_panels_and_compare_sources_leave_an_older_store_untouched() {
    let path = std::env::temp_dir().join(format!(
        "sclbench-hmi-diff-readonly-old-{}.sclb",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    let bytes = sclbench_hmi::wincc::sample::project_bytes();
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE original (
                 id INTEGER PRIMARY KEY,
                 kind TEXT NOT NULL,
                 imported_from TEXT NOT NULL,
                 imported_at TEXT NOT NULL DEFAULT ''
             );
             CREATE TABLE original_file (
                 original INTEGER NOT NULL,
                 path TEXT NOT NULL,
                 bytes BLOB NOT NULL,
                 PRIMARY KEY (original, path)
             );
             INSERT INTO meta (key, value) VALUES ('format', 'sclbench project'), ('schema', '10');
             INSERT INTO original (id, kind, imported_from) VALUES (7, 'hmi-project', '/in/Project.hmi');",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO original_file (original, path, bytes) VALUES (7, 'Project', ?1)",
            [&bytes],
        )
        .unwrap();
    }
    let before = std::fs::read(&path).unwrap();
    let names = super::kept_panels(&path).unwrap_or_else(|e| panic!("{}", e.message()));
    assert_eq!(names, vec!["Project".to_owned()]);
    let a = super::PanelSource::kept(&path, "Project");
    let report = super::compare_sources(&a, &a).unwrap();
    assert_eq!(report.a.format, "hmi-project");
    assert!(super::compare_sources(&a, &super::PanelSource::kept(&path, "Missing")).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let conn =
        rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    let schema: String = conn
        .query_row("SELECT value FROM meta WHERE key = 'schema'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(schema, "10");
    drop(conn);
    std::fs::remove_file(&path).unwrap();
}

#[path = "anim_tests.rs"]
mod anim_tests;
#[path = "cross_tests.rs"]
mod cross_tests;

#[test]
fn compiled_panel_mutations_for_bit_tag_and_event_are_each_reported() {
    use panel_testfile::{Builder, datalink, screen, string_store, var, widget_with_event_refs};
    let rec = |refs: &[(u16, u16)], body: &[u8]| {
        let mut out = Vec::new();
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(refs.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        for &(section, index) in refs {
            out.extend_from_slice(&section.to_le_bytes());
            out.extend_from_slice(&index.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
        }
        out.extend_from_slice(body);
        out
    };
    let mut bitword = [0u8; 24];
    bitword[0..4].copy_from_slice(&1u32.to_le_bytes());
    bitword[4..8].copy_from_slice(&0x6000_0000u32.to_le_bytes());
    bitword[8..12].copy_from_slice(&3u32.to_le_bytes());
    bitword[16..20].copy_from_slice(&3i32.to_le_bytes());
    let base = Builder::new()
        .section(
            "STRINGSTORE",
            4,
            vec![string_store(&[0x0409], &[vec!["Start"]])],
        )
        .section(
            "DATALINK_READWR",
            2,
            vec![
                datalink(0, 2, 10, 0, 0, 2, 16, 1, 1000, 0),
                datalink(0, 2, 11, 0, 0, 2, 16, 1, 1000, 0),
            ],
        )
        .section(
            "VAR",
            1,
            vec![var("Tag_A", &[(0x35, 0)], 0), var("Tag_B", &[(0x35, 1)], 0)],
        )
        .section(
            "ADAPTLOOPBREAKE",
            0x27,
            vec![rec(&[(1, 0)], b"LOOP_TAG_A"), rec(&[(1, 1)], b"LOOP_TAG_B")],
        )
        .section("FUNC_BITWORD", 0x6a, vec![rec(&[(0x27, 0)], &bitword)])
        .section(
            "ADAPTDEMULTIPLE",
            0x39,
            vec![rec(&[(0x6a, 0)], &1u32.to_le_bytes())],
        )
        .section(
            "VIEW_BUTTONS",
            15,
            vec![widget_with_event_refs(
                Some(1),
                &[(0x39, 0, 0x8000_0000)],
                Some((10, 10, 50, 30)),
                true,
                0,
            )],
        )
        .section(
            "SCREEN",
            8,
            vec![screen("Main", 320, 240, &[(0, 15)], true)],
        )
        .build();
    let root = std::env::temp_dir().join(format!("sclbench-act2-panel-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let compare_bytes = |a: &[u8], b: &[u8]| {
        let pa = root.join("a.fwx");
        let pb = root.join("b.fwx");
        std::fs::write(&pa, a).unwrap();
        std::fs::write(&pb, b).unwrap();
        super::compare_sources(
            &super::PanelSource::path(&pa),
            &super::PanelSource::path(&pb),
        )
        .unwrap()
    };
    let same = compare_bytes(&base, &base);
    assert!(!same.differs, "{same:?}");
    let events = same.events.as_ref().unwrap();
    assert_eq!(
        (events.in_both, events.only_a, events.only_b, events.differs),
        (1, 0, 0, 0)
    );

    // Bit number 3 -> 5 in the compiled action record.
    let pattern = &bitword[..24];
    let positions: Vec<_> = base
        .windows(pattern.len())
        .enumerate()
        .filter(|(_, window)| *window == pattern)
        .map(|(index, _)| index)
        .collect();
    assert_eq!(positions.len(), 1);
    let mut bit = base.clone();
    bit[positions[0] + 16..positions[0] + 20].copy_from_slice(&5i32.to_le_bytes());
    let report = compare_bytes(&base, &bit);
    assert!(report.differs);
    let rows = &report.events.as_ref().unwrap().rows;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].a.as_ref().unwrap().contains("Tag_A"));
    assert!(rows[0].a.as_ref().unwrap().contains(", 3)"), "{rows:?}");
    assert!(rows[0].b.as_ref().unwrap().contains(", 5)"), "{rows:?}");

    // Tag reference Tag_A -> Tag_B in the loop breaker record.
    let marker = b"LOOP_TAG_A";
    let marker_at = base
        .windows(marker.len())
        .position(|window| window == marker)
        .unwrap();
    let mut tag = base.clone();
    tag[marker_at - 6..marker_at - 4].copy_from_slice(&1u16.to_le_bytes());
    let report = compare_bytes(&base, &tag);
    assert!(report.differs);
    let rows = &report.events.as_ref().unwrap().rows;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].a.as_ref().unwrap().contains("Tag_A"), "{rows:?}");
    assert!(rows[0].b.as_ref().unwrap().contains("Tag_B"), "{rows:?}");

    // Event code OnClick -> OnButtonDown in the widget reference.
    let event_ref = [0x39u8, 0, 0, 0, 0, 0, 0, 0x80];
    let event_at = base
        .windows(event_ref.len())
        .position(|window| window == event_ref)
        .unwrap();
    let mut event = base.clone();
    event[event_at + 4..event_at + 8].copy_from_slice(&0x8019_0000u32.to_le_bytes());
    let report = compare_bytes(&base, &event);
    assert!(report.differs);
    let events = report.events.as_ref().unwrap();
    assert_eq!((events.only_a, events.only_b, events.differs), (1, 1, 0));
    assert!(
        events
            .rows
            .iter()
            .any(|row| row.trigger == "OnClick" && row.a.is_some() && row.b.is_none())
    );
    assert!(
        events
            .rows
            .iter()
            .any(|row| row.trigger == "OnButtonDown" && row.a.is_none() && row.b.is_some())
    );
    let _ = std::fs::remove_dir_all(root);
}
