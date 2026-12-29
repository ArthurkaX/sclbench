use super::*;
use crate::mdf::testdb::{TestVal, UserTable, build};

use super::sample::*;

#[test]
fn reads_tags_and_filters_prototype_deleted_and_destroyed_objects() {
    let data = parse(&project_bytes()).unwrap();
    assert_eq!(data.tags.len(), 5);
    let names: Vec<&str> = data.tags.iter().map(|tag| tag.name.as_str()).collect();
    assert_eq!(
        names,
        ["Pump_Run", "Mixer_On", "Empty_Int", "Time_Out", "Array_Tag"]
    );
    let first = &data.tags[0];
    assert_eq!(first.index, 0);
    assert_eq!(
        first.address.display_text().as_deref(),
        Some("DB20.DBW620 [8]")
    );
    assert_eq!(first.data_type.display_text().as_deref(), Some("Int"));
    assert_eq!(first.length, 16);
    assert_eq!(first.array_count, 8);
    assert_eq!(first.connection.as_deref(), Some("Line_A"));
    assert_eq!(first.comment, "Pump value");
    assert!(first.understood());

    let second = &data.tags[1];
    assert_eq!(second.address.display_text().as_deref(), Some("I 2.4"));
    assert_eq!(second.data_type.display_text().as_deref(), Some("Bool"));
    assert_eq!(second.length, 0);
    assert_eq!(second.array_count, 1);
    assert_eq!(second.comment, "");

    let third = &data.tags[2];
    assert_eq!(
        third.address.display_text().as_deref(),
        Some("<Internal HMI>")
    );
    assert_eq!(third.data_type.display_text().as_deref(), Some("String"));
    assert_eq!(third.connection, None);

    let fourth = &data.tags[3];
    assert_eq!(fourth.address.display_text().as_deref(), Some("DB20.DBW70"));
    assert_eq!(fourth.data_type.display_text().as_deref(), Some("S5Time"));

    let fifth = &data.tags[4];
    assert_eq!(fifth.address.display_text().as_deref(), Some("Q 0.2"));
    assert_eq!(fifth.data_type.display_text().as_deref(), Some("Bool"));
    assert!(data.warnings.is_empty());
}

#[test]
fn version_782_gives_the_same_project_output() {
    for tables in [
        tables(),
        tables_with_alarms_and_text_lists(),
        tables_with_rules(),
    ] {
        let bytes_611 = build(&tables, 611);
        let bytes_782 = build(&tables, 782);
        assert_eq!(
            parse(&bytes_611).unwrap(),
            parse(&bytes_782).unwrap(),
            "the same project must read the same in versions 611 and 782"
        );
    }
}

#[test]
fn content_detection_accepts_the_database_and_rejects_other_bytes() {
    let bytes = project_bytes();
    assert!(is_database(&bytes));
    assert!(!is_database(&bytes[..100]));
    assert!(!is_database(b"not a database file"));
    assert!(!is_database(&[0u8; 8192]));
}

#[test]
fn user_administration_is_never_read() {
    let mut bytes = project_bytes();
    assert!(parse(&bytes).is_ok());
    // The HmiRTUser page holds an unsupported record. Reading it would make
    // parsing fail; the tag reader must not touch that table.
    let mut tables = tables();
    let admin = tables
        .iter_mut()
        .find(|table| table.name == "HmiRTUser")
        .unwrap();
    admin.extras = vec![0x0e];
    bytes = build(&tables, 611);
    assert!(parse(&bytes).is_ok());
}

#[test]
fn a_database_without_flexible_tables_is_refused_with_a_clear_reason() {
    let bytes = build(&[user_admin_table()], 611);
    let error = parse(&bytes).unwrap_err();
    assert_eq!(
        error,
        Error::NotProjectDatabase {
            missing: "HmiTagTable"
        }
    );
    assert!(error.to_string().contains("HmiTagTable"));
}

#[test]
fn an_unproven_column_place_is_an_error() {
    let mut tables = tables();
    let tag = tables
        .iter_mut()
        .find(|table| table.name == "HmiTagTable")
        .unwrap();
    tag.omit_hc = Some("Comment");
    let bytes = build(&tables, 611);
    let error = parse(&bytes).unwrap_err();
    assert!(
        matches!(
            error,
            Error::Database(crate::mdf::Error::UnprovenColumn { .. })
        ),
        "{error:?}"
    );
}

fn tables_with_unknown_tags() -> Vec<UserTable> {
    let mut tables = tables();
    let basics = tables
        .iter_mut()
        .find(|table| table.name == "HmiBasicTable")
        .unwrap();
    for (number, name) in [
        (109u8, "Unknown_Type"),
        (110, "Bad_Address"),
        (111, "Missing_Address"),
        (112, "Missing_Type"),
    ] {
        basics.rows.push(vec![
            TestVal::Guid(id(number)),
            TestVal::Text(name.into()),
            TestVal::Bool(false),
            TestVal::Bool(false),
            TestVal::Bool(false),
        ]);
    }
    let types = tables
        .iter_mut()
        .find(|table| table.name == "HmiDataTypeTable")
        .unwrap();
    types
        .rows
        .push(vec![TestVal::Guid(id(6)), TestVal::Text("Mystery".into())]);
    let addresses = tables
        .iter_mut()
        .find(|table| table.name == "HmiAddressTable")
        .unwrap();
    addresses.rows.push(vec![
        TestVal::Guid(id(14)),
        TestVal::Text("BOGUS 1".into()),
        TestVal::Text("Int".into()),
    ]);
    addresses.rows.push(vec![
        TestVal::Guid(id(15)),
        TestVal::Text("M 0.0".into()),
        TestVal::Null,
    ]);
    let tags = tables
        .iter_mut()
        .find(|table| table.name == "HmiTagTable")
        .unwrap();
    let rows = [
        (
            109u8,
            TestVal::Guid(id(10)),
            TestVal::Guid(id(6)),
            "unknown type",
        ),
        (
            110,
            TestVal::Guid(id(14)),
            TestVal::Guid(id(2)),
            "bad address",
        ),
        (
            111,
            TestVal::Guid(id(99)),
            TestVal::Guid(id(2)),
            "missing address",
        ),
        (
            112,
            TestVal::Guid(id(15)),
            TestVal::Guid(id(98)),
            "missing type",
        ),
    ];
    for (tag_id, address_id, type_id, comment) in rows {
        tags.rows.push(vec![
            TestVal::Guid(id(tag_id)),
            address_id,
            TestVal::Guid(id(107)),
            type_id,
            TestVal::Int(0),
            TestVal::Int(1),
            TestVal::Text(comment.into()),
        ]);
    }
    tables
}

#[test]
fn a_bad_address_or_type_stays_in_the_list_with_raw_text_and_reason() {
    let bytes = build(&tables_with_unknown_tags(), 611);
    let data = parse(&bytes).unwrap();
    assert_eq!(data.tags.len(), 9);
    assert_eq!(data.tags.iter().filter(|tag| tag.understood()).count(), 5);
    assert!(data.warnings.is_empty());

    let unknown_type = &data.tags[5];
    assert_eq!(unknown_type.name, "Unknown_Type");
    assert_eq!(unknown_type.comment, "unknown type");
    assert_eq!(
        unknown_type.address.display_text().as_deref(),
        Some("DB20.DBW620")
    );
    assert_eq!(
        unknown_type.data_type,
        Field::NotUnderstood {
            raw: Some("Mystery".into()),
            reason: "the data type is not supported".into(),
        }
    );
    assert!(!unknown_type.understood());
    let reason = unknown_type.not_understood_reason().unwrap();
    assert!(reason.contains("type:"), "{reason}");
    assert!(!reason.contains("address:"), "{reason}");

    let bad_address = &data.tags[6];
    assert_eq!(bad_address.name, "Bad_Address");
    assert_eq!(bad_address.comment, "bad address");
    assert_eq!(
        bad_address.address,
        Field::NotUnderstood {
            raw: Some("BOGUS 1".into()),
            reason: "unknown address area or width".into(),
        }
    );
    assert_eq!(bad_address.data_type.display_text().as_deref(), Some("Int"));
    let reason = bad_address.not_understood_reason().unwrap();
    assert!(reason.contains("address:"), "{reason}");
    assert!(!reason.contains("type:"), "{reason}");

    let missing_address = &data.tags[7];
    assert_eq!(missing_address.name, "Missing_Address");
    assert_eq!(missing_address.comment, "missing address");
    assert!(!missing_address.address.is_understood());
    assert_eq!(missing_address.address.raw_text(), None);
    assert!(!matches!(
        missing_address.address,
        Field::Understood(TagAddress::Internal)
    ));
    assert!(
        missing_address
            .address
            .reason()
            .is_some_and(|reason| reason.contains("missing"))
    );
    assert_eq!(
        missing_address.data_type.display_text().as_deref(),
        Some("Int")
    );

    let missing_type = &data.tags[8];
    assert_eq!(missing_type.name, "Missing_Type");
    assert_eq!(missing_type.comment, "missing type");
    assert_eq!(
        missing_type.address.display_text().as_deref(),
        Some("M 0.0")
    );
    assert_eq!(missing_type.data_type.raw_text(), None);
    assert!(
        missing_type
            .data_type
            .reason()
            .is_some_and(|reason| reason.contains("missing"))
    );
}

#[test]
fn catalog_row_count_mismatch_is_a_warning() {
    let mut tables = tables();
    let addresses = tables
        .iter_mut()
        .find(|table| table.name == "HmiAddressTable")
        .unwrap();
    addresses.rcrows_override = Some(99);
    let bytes = build(&tables, 611);
    let data = parse(&bytes).unwrap();
    assert_eq!(
        data.warnings,
        vec![Warning {
            table: "HmiAddressTable",
            rows_read: 4,
            catalog_rows: 99,
        }]
    );
    assert_eq!(data.tags.len(), 5);
    assert!(
        data.warnings[0]
            .to_string()
            .contains("HmiAddressTable: 4 rows read, catalog rcrows is 99")
    );
}

#[test]
fn german_and_english_address_families_share_one_normal_form() {
    let cases = [
        ("E 2.4", "I 2.4", "I 2.4"),
        ("A 0.2", "Q 0.2", "Q 0.2"),
        ("EB 4", "IB 4", "IB 4"),
        ("EW 4", "IW 4", "IW 4"),
        ("ED 4", "ID 4", "ID 4"),
        ("AB 5", "QB 5", "QB 5"),
        ("AW 5", "QW 5", "QW 5"),
        ("AD 5", "QD 5", "QD 5"),
        ("PE 3.1", "PI 3.1", "PI 3.1"),
        ("PEB 3", "PIB 3", "PIB 3"),
        ("PEW 3", "PIW 3", "PIW 3"),
        ("PED 3", "PID 3", "PID 3"),
        ("PA 3.1", "PQ 3.1", "PQ 3.1"),
        ("PAB 3", "PQB 3", "PQB 3"),
        ("PAW 3", "PQW 3", "PQW 3"),
        ("PAD 3", "PQD 3", "PQD 3"),
        ("Z 2", "C 2", "C 2.0"),
        ("M 1.2", "M 1.2", "M 1.2"),
        ("MB 1", "MB 1", "MB 1"),
        ("MW 1", "MW 1", "MW 1"),
        ("MD 1", "MD 1", "MD 1"),
        ("T 1", "T 1", "T 1.0"),
    ];
    for (german, english, display) in cases {
        let german = parse_address(german).unwrap();
        let english = parse_address(english).unwrap();
        assert_eq!(german, english, "{german:?} vs {english:?}");
        assert_eq!(german.to_string(), display);
    }
    let db = parse_address("DB 20 DBW 620").unwrap();
    assert_eq!(db.to_string(), "DB20.DBW620");
    let bit = parse_address("DB 110 DBX 402.3").unwrap();
    assert_eq!(bit.to_string(), "DB110.DBX402.3");
    let memory = parse_address("MB 33").unwrap();
    assert_eq!(memory.to_string(), "MB 33");
}

#[test]
fn every_area_code_has_exactly_one_meaning() {
    let cases = [
        ("E", Area::Input, 1, true),
        ("I", Area::Input, 1, true),
        ("A", Area::Output, 1, true),
        ("Q", Area::Output, 1, true),
        ("M", Area::Memory, 1, true),
        ("EB", Area::Input, 8, false),
        ("IB", Area::Input, 8, false),
        ("EW", Area::Input, 16, false),
        ("IW", Area::Input, 16, false),
        ("ED", Area::Input, 32, false),
        ("ID", Area::Input, 32, false),
        ("AB", Area::Output, 8, false),
        ("QB", Area::Output, 8, false),
        ("AW", Area::Output, 16, false),
        ("QW", Area::Output, 16, false),
        ("AD", Area::Output, 32, false),
        ("QD", Area::Output, 32, false),
        ("MB", Area::Memory, 8, false),
        ("MW", Area::Memory, 16, false),
        ("MD", Area::Memory, 32, false),
        ("T", Area::Timer, 16, false),
        ("C", Area::Counter, 16, false),
        ("Z", Area::Counter, 16, false),
        ("PE", Area::PeripheralInput, 1, true),
        ("PI", Area::PeripheralInput, 1, true),
        ("PEB", Area::PeripheralInput, 8, false),
        ("PIB", Area::PeripheralInput, 8, false),
        ("PEW", Area::PeripheralInput, 16, false),
        ("PIW", Area::PeripheralInput, 16, false),
        ("PED", Area::PeripheralInput, 32, false),
        ("PID", Area::PeripheralInput, 32, false),
        ("PA", Area::PeripheralOutput, 1, true),
        ("PQ", Area::PeripheralOutput, 1, true),
        ("PAB", Area::PeripheralOutput, 8, false),
        ("PQB", Area::PeripheralOutput, 8, false),
        ("PAW", Area::PeripheralOutput, 16, false),
        ("PQW", Area::PeripheralOutput, 16, false),
        ("PAD", Area::PeripheralOutput, 32, false),
        ("PQD", Area::PeripheralOutput, 32, false),
    ];
    let mut seen = std::collections::BTreeSet::new();
    for (code, area, width, with_bit) in cases {
        assert!(seen.insert(code), "duplicate code {code}");
        assert_eq!(area_prefix(code), Some((area, width, with_bit)), "{code}");
    }
    for code in ["AB", "AW", "AD"] {
        assert_ne!(area_prefix(code), area_prefix("A"), "{code}");
        assert!(parse_address(&format!("{code} 1")).is_ok(), "{code}");
    }
}

#[test]
fn array_count_is_printed_like_the_fwx_reader() {
    let mut address = parse_address("DB 110 DBW 380").unwrap();
    address.elements = 8;
    assert_eq!(address.to_string(), "DB110.DBW380 [8]");
    assert_eq!(
        parse_address("DB 20 DBW 1").unwrap().to_string(),
        "DB20.DBW1"
    );
}

#[test]
fn malformed_addresses_are_refused() {
    for text in [
        "",
        "DB 20",
        "DB 20 DBW",
        "DB 20 DBW 99999",
        "E 2",
        "M 2.8",
        "Q 1.0.2",
        "Z 3.0",
        "AB 1.0",
    ] {
        assert!(parse_address(text).is_err(), "accepted {text:?}");
    }
}

#[test]
fn types_match_the_fwx_spelling() {
    assert_eq!(map_type("Timer", 2, false).unwrap().to_string(), "S5Time");
    assert_eq!(
        map_type("StringChar", 28, false).unwrap().to_string(),
        "StringChar[28]"
    );
    assert_eq!(map_type("String", 255, true).unwrap().to_string(), "String");
    assert_eq!(
        map_type("Int", 2, false).unwrap(),
        TagType::Plc(DataType::Int)
    );
}

#[test]
fn alarms_text_lists_and_languages_are_read_and_filtered() {
    let bytes = build(&tables_with_alarms_and_text_lists(), 611);
    let data = parse(&bytes).unwrap();
    assert!(data.warnings.is_empty());
    assert_eq!(
        data.languages,
        vec![
            Language {
                number: 0,
                lcid: Some(1031),
                name: "de-DE".into(),
            },
            Language {
                number: 1,
                lcid: None,
                name: "language 1".into(),
            },
        ]
    );
    assert_eq!(data.system_message_count, 1);
    assert_eq!(data.analog_alarm_count, 1);
    assert_eq!(data.controller_alarm_count, 1);

    let alarms: Vec<i64> = data
        .alarms
        .iter()
        .map(|alarm| alarm.message_number)
        .collect();
    assert_eq!(alarms, [7, 8, 9, 10]);
    let first = &data.alarms[0];
    assert!(first.understood());
    assert_eq!(
        first.class,
        Field::Understood(AlarmClass {
            number: 1,
            name: "Alarms".into(),
        })
    );
    match &first.trigger {
        Field::Understood(bit) => {
            assert_eq!(bit.tag, "Pump_Run");
            assert_eq!(bit.bit, 3);
            assert_eq!(bit.address.to_string(), "DB20.DBX621.3");
        }
        other => panic!("unexpected trigger {other:?}"),
    }
    match &first.acknowledge {
        Some(Field::Understood(bit)) => {
            assert_eq!(bit.tag, "Pump_Run");
            assert_eq!(bit.bit, 451);
            assert_eq!(bit.address.to_string(), "DB20.DBX677.3");
        }
        other => panic!("unexpected acknowledge {other:?}"),
    }
    assert_eq!(first.texts.len(), 2);
    assert_eq!(first.texts[0].text, "Alpha");
    assert_eq!(first.texts[0].lcid, Some(1031));
    assert_eq!(first.texts[1].lcid, None);
    assert_eq!(first.texts[1].language, "language 1");
    assert_eq!(first.texts[1].text, "Beta");

    let second = &data.alarms[1];
    assert!(!second.understood());
    assert!(matches!(second.class, Field::NotUnderstood { .. }));
    assert!(second.acknowledge.is_none());
    assert!(second.texts.is_empty());
    match &second.trigger {
        Field::NotUnderstood { raw, reason } => {
            assert_eq!(raw.as_deref(), Some("Mixer_On bit 0"));
            assert!(reason.contains("1-bit"), "{reason}");
        }
        other => panic!("unexpected trigger {other:?}"),
    }
    let reason = second.not_understood_reason().unwrap();
    assert!(
        reason.contains("class: no message class is recorded"),
        "{reason}"
    );
    assert!(reason.contains("text row"), "{reason}");
    assert!(reason.contains("trigger tag Mixer_On"), "{reason}");

    let third = &data.alarms[2];
    assert!(!third.understood());
    let reason = third.not_understood_reason().unwrap();
    assert!(reason.contains("trigger tag Mixer_On"), "{reason}");
    assert!(reason.contains("acknowledge tag Mixer_On"), "{reason}");
    assert_eq!(third.texts[0].text, "Stop");
    assert_eq!(third.texts[1].text, "");

    let fourth = &data.alarms[3];
    assert!(!fourth.understood());
    assert!(fourth.not_understood_reason().unwrap().contains("trigger"));

    assert_eq!(data.text_lists.len(), 1);
    let list = &data.text_lists[0];
    assert_eq!(list.index, 0);
    assert_eq!(list.name, "List_One");
    assert_eq!(list.list_type, "TextList");
    assert_eq!(list.list_range, "Decimal");
    assert!(!list.understood());
    assert_eq!(list.entries.len(), 3);
    assert_eq!((list.entries[0].min, list.entries[0].max), (0, 0));
    assert!(list.entries[0].understood());
    assert_eq!(list.entries[0].texts[0].text, "Alpha");
    assert_eq!((list.entries[1].min, list.entries[1].max), (1, 2));
    assert!(list.entries[1].understood());
    assert_eq!(list.entries[1].texts[0].text, "Stop");
    assert!(!list.entries[2].understood());
    assert!(
        list.entries[2]
            .reason
            .as_deref()
            .is_some_and(|reason| reason.contains("text row"))
    );
}

#[test]
fn a_new_table_row_count_mismatch_is_a_warning() {
    let mut tables = tables_with_alarms_and_text_lists();
    let texts = tables
        .iter_mut()
        .find(|table| table.name == "HmiTextTable")
        .unwrap();
    texts.rcrows_override = Some(42);
    let bytes = build(&tables, 611);
    let data = parse(&bytes).unwrap();
    assert_eq!(
        data.warnings,
        vec![Warning {
            table: "HmiTextTable",
            rows_read: 3,
            catalog_rows: 42,
        }]
    );
    assert_eq!(data.alarms.len(), 4);
    assert_eq!(data.text_lists.len(), 1);
}

#[test]
fn connections_keep_guid_and_fixed_index_even_with_equal_labels() {
    let data = parse(&project_with_rules()).unwrap();
    assert_eq!(data.connections.len(), 2);
    assert_eq!(data.connections[0].name, "Line_A");
    assert_eq!(data.connections[0].guid, "6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b");
    assert_eq!(data.connections[1].name, "Line_A");
    assert_eq!(data.connections[1].guid, "8c8c8c8c8c8c8c8c8c8c8c8c8c8c8c8c");
    let tag = |name: &str| {
        data.tags
            .iter()
            .find(|tag| tag.name == name)
            .unwrap_or_else(|| panic!("missing tag {name}"))
    };
    assert_eq!(tag("Pump_Run").connection_index, Some(0));
    assert_eq!(tag("Other_Tag").connection_index, Some(1));
    assert_eq!(
        tag("Other_Tag").connection_guid.as_deref(),
        Some("8c8c8c8c8c8c8c8c8c8c8c8c8c8c8c8c")
    );
    assert_eq!(tag("Bad_Tag").connection_index, Some(0));
    assert_eq!(
        tag("Bad_Tag").connection_guid.as_deref(),
        Some("6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b")
    );
    assert!(!tag("Bad_Tag").understood());
    assert_eq!(tag("Empty_Int").connection_index, None);
    let alarm = data
        .alarms
        .iter()
        .find(|alarm| alarm.message_number == 7)
        .unwrap();
    let trigger = match &alarm.trigger {
        Field::Understood(bit) => bit,
        other => panic!("trigger not understood: {other:?}"),
    };
    let acknowledge = match alarm.acknowledge.as_ref().unwrap() {
        Field::Understood(bit) => bit,
        other => panic!("acknowledge not understood: {other:?}"),
    };
    assert_eq!(trigger.connection_index, Some(0));
    assert_eq!(acknowledge.connection_index, Some(0));
}

#[test]
fn alarm_bits_on_a_bool_or_another_width_are_not_understood() {
    let mut tables = tables_with_alarms_and_text_lists();
    let messages = tables
        .iter_mut()
        .find(|table| table.name == "HmiBitMessageTable")
        .unwrap();
    messages.rows[0][3] = TestVal::Guid(id(101));
    messages.rows[0][4] = TestVal::Int(0);
    messages.rows[0][5] = TestVal::Guid(id(101));
    messages.rows[0][6] = TestVal::Int(0);
    let data = parse(&build(&tables, 611)).unwrap();
    let alarm = &data.alarms[0];
    assert!(!alarm.understood());
    match &alarm.trigger {
        Field::NotUnderstood { raw, reason } => {
            assert_eq!(raw.as_deref(), Some("Mixer_On bit 0"));
            assert!(reason.contains("1-bit"), "{reason}");
        }
        other => panic!("unexpected trigger {other:?}"),
    }
    match &alarm.acknowledge {
        Some(Field::NotUnderstood { raw, reason }) => {
            assert_eq!(raw.as_deref(), Some("Mixer_On bit 0"));
            assert!(reason.contains("1-bit"), "{reason}");
        }
        other => panic!("unexpected acknowledge {other:?}"),
    }
    let reason = alarm.not_understood_reason().unwrap();
    assert!(reason.contains("trigger"), "{reason}");
    assert!(reason.contains("acknowledge"), "{reason}");

    for (address, type_text, type_id, width) in [
        ("DB 20 DBB 620", "Byte", 6u8, "8-bit"),
        ("DB 20 DBD 620", "DWord", 7u8, "32-bit"),
    ] {
        let mut tables = tables_with_alarms_and_text_lists();
        let addresses = tables
            .iter_mut()
            .find(|table| table.name == "HmiAddressTable")
            .unwrap();
        addresses.rows[0][1] = TestVal::Text(address.into());
        addresses.rows[0][2] = TestVal::Text(type_text.into());
        let types = tables
            .iter_mut()
            .find(|table| table.name == "HmiDataTypeTable")
            .unwrap();
        types.rows.push(vec![
            TestVal::Guid(id(type_id)),
            TestVal::Text(type_text.into()),
        ]);
        let tags = tables
            .iter_mut()
            .find(|table| table.name == "HmiTagTable")
            .unwrap();
        tags.rows[0][3] = TestVal::Guid(id(type_id));
        let data = parse(&build(&tables, 611)).unwrap();
        let alarm = &data.alarms[0];
        for (role, field) in [
            ("trigger", Some(&alarm.trigger)),
            ("acknowledge", alarm.acknowledge.as_ref()),
        ] {
            match field {
                Some(Field::NotUnderstood { reason, .. }) => {
                    assert!(reason.contains(role), "{role}: {reason}");
                    assert!(reason.contains(width), "{role}: {reason}");
                }
                other => panic!("unexpected {role} {other:?}"),
            }
        }
    }
}
