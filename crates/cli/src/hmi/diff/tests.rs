use super::compare::compare;
use super::model::{
    Alarm, AlarmBitAddress, Connection, ConnectionDetails, FormatKind, Limit, ListEntry, ListValue,
    LocalizedText, Model, NotUnderstood, Recipe, Screen, Tag, TextList, language_label,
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
        limits: Vec::new(),
        recipes: Vec::new(),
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
    assert_eq!(report.text_lists.only_a, 2);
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
        widgets: 2,
    });
    b.screens.push(Screen {
        number: Some(1),
        name: "Main".into(),
        width: 320,
        height: 240,
        widgets: 3,
    });
    a.limits.push(Limit {
        index: 0,
        name: Some("Level".into()),
        tag: Some("T".into()),
        address: Some("DB1.DBW0".into()),
        value_type: 2,
        min: 0,
        max: 10,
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
            .any(|row| row.only_in.is_none() && row.what.contains("events"))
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
    assert_eq!(report.text_lists.only_a, 1);
    assert_eq!(report.text_lists.only_a_rows[0].name.as_deref(), Some("N2"));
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
