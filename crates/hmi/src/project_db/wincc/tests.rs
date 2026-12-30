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

fn layout_tables() -> Vec<UserTable> {
    use crate::mdf::testdb::{Col, TestVal::*};
    let mut db = tables();
    let b = &mut db[2];
    b.columns.push(Col::fixed("DeviceNumber", 56, 4, 42, 12));
    for (i, name, parent, device) in [
        (30, "First", 0, 1),
        (31, "Other", 0, 2),
        (32, "Duplicate", 0, 1),
        (33, "Strip", 0, 2),
        (34, "Template", 0, 2),
        (35, "Internal", 0, 2),
        (36, "Label", 30, 1),
        (37, "Switch", 30, 1),
        (38, "Nested", 36, 1),
        (39, "Unusual", 31, 2),
        (40, "Input", 31, 2),
        (41, "Choice", 31, 2),
    ] {
        b.rows.push(vec![
            Guid(id(i)),
            Text(name.into()),
            Bool(false),
            Bool(false),
            Bool(false),
            Guid(id(parent)),
            Int(device),
        ]);
    }
    db.push(
        UserTable::new(
            "HmiScreenTable",
            960,
            5060,
            860,
            vec![
                Col::fixed("Id", 36, 16, 4, 1),
                Col::fixed("Number", 56, 4, 20, 2),
                Col::var("ScreenDeviceType", 1, 3),
            ],
        )
        .with_rows(
            [1, 1, 1, 0, -1, -1]
                .into_iter()
                .enumerate()
                .map(|(i, n)| vec![Guid(id(30 + i as u8)), Int(n), Text("Panel".into())])
                .collect(),
        ),
    );
    let mut cols = vec![Col::fixed("Id", 36, 16, 4, 1), Col::var("HmiSubType", 1, 2)];
    for (i, k) in ["Layer", "LocationX", "LocationY", "SizeX", "SizeY"]
        .into_iter()
        .enumerate()
    {
        cols.push(Col::fixed(k, 56, 4, 20 + i * 4, 3 + i));
    }
    db.push(
        UserTable::new("HmiScreenItemTable", 961, 5061, 861, cols).with_rows(
            [
                "TextField",
                "Button",
                "TextField",
                "Shape",
                "IOField",
                "SymbolicIOField",
            ]
            .into_iter()
            .enumerate()
            .map(|(i, t)| {
                vec![
                    Guid(id(36 + i as u8)),
                    Text(t.into()),
                    Int(2),
                    Int(-1),
                    Int(5),
                    Int(60),
                    Int(20),
                ]
            })
            .collect(),
        ),
    );
    db
}

#[test]
fn layout_preserves_overlap_and_scopes_duplicates() {
    for version in [611, 782] {
        let data = parse(&build(&layout_tables(), version)).unwrap();
        assert_eq!(data.screens.len(), 5, "{:?}", data.screen_issues);
        assert_eq!(
            data.screens.iter().filter(|s| s.duplicate_number).count(),
            2
        );
        assert_eq!(data.screens[2].kind, ScreenKind::Template);
        assert_eq!(data.screens[3].kind, ScreenKind::Overview);
        assert!(!data.screens[4].duplicate_number);
        assert_eq!(data.screens[4].widgets[1].kind, WidgetKind::SymbolicIOField);
        let w = &data.screens[0].widgets;
        assert_eq!(w.len(), 2);
        assert_eq!((w[0].x, w[0].y), (-1, 5));
        assert_eq!((w[0].width, w[0].height), (60, 20));
        assert_eq!(w[1].layer, 2);
        assert_eq!(data.screen_issues["nested screen item"], 1);
        assert_eq!(data.screen_issues["unsupported screen item \"Shape\""], 1);
        assert_eq!(data.screen_issues["unsupported internal screen number"], 1);
    }
}

#[test]
fn missing_layout_column_preserves_screens_and_tags() {
    let mut tables = layout_tables();
    tables.last_mut().unwrap().columns[2].name = "Other";
    let data = parse(&build(&tables, 611)).unwrap();
    assert_eq!(data.tags.len(), 5);
    assert_eq!(data.screens.len(), 5);
    assert!(
        data.screen_issues
            .keys()
            .any(|k| k.contains("HmiScreenItemTable.Layer"))
    );
}

#[test]
fn project_table_access_is_limited_to_evidence() {
    mdf::TABLE_READS.with_borrow_mut(Vec::clear);
    parse(&build(&layout_tables(), 782)).unwrap();
    parse(&build(&tables_with_alarms_and_text_lists(), 611)).unwrap();
    parse(&build(&limit_tables(), 782)).unwrap();
    mdf::TABLE_READS.with_borrow(|names| {
        assert!(names.iter().any(|n| n == "HmiConstValueTable"));
        assert!(names.iter().any(|n| n == "HmiDynamicTable"));
        assert!(names.iter().any(|n| n == "HmiScreenItemTable"));
        for name in names {
            assert!(
                matches!(
                    name.as_str(),
                    "HmiBasicTable"
                        | "HmiAddressTable"
                        | "HmiTagTable"
                        | "HmiDataTypeTable"
                        | "HmiScreenTable"
                        | "HmiScreenItemTable"
                        | "HmiConstValueTable"
                        | "HmiDynamicTable"
                        | "HmiAnalogMessageTable"
                        | "HmiBitMessageTable"
                        | "HmiMessageClassTable"
                        | "HmiProjectLanguageTable"
                        | "HmiSystemMessageTable"
                        | "HmiTextImageRangeTable"
                        | "HmiTextListTable"
                        | "HmiTextTable"
                        | "S7HmiAlarmSMsgTable"
                ),
                "{name}"
            );
        }
    });
}

fn limit_tables() -> Vec<UserTable> {
    use crate::mdf::testdb::{Col, TestVal::*};
    let mut db = tables();
    let tags = &mut db[0];
    tags.columns.extend([
        Col::fixed("LimitLowId", 36, 16, 76, 8).with_colid(11),
        Col::fixed("LimitLowType", 56, 4, 92, 9).with_colid(12),
        Col::fixed("LimitHighId", 36, 16, 96, 10).with_colid(13),
        Col::fixed("LimitHighType", 56, 4, 112, 11).with_colid(14),
    ]);
    let kind = Int(-535359107);
    tags.rows[0].extend([Guid(id(100)), kind.clone(), Guid(id(101)), kind.clone()]);
    tags.rows[1].extend([Null, Null, Guid(id(101)), Int(77)]);
    tags.rows[2].extend([Guid(id(99)), kind, Null, Null]);
    db.push(
        UserTable::new(
            "HmiConstValueTable",
            965,
            5065,
            865,
            vec![
                Col::fixed("Id", 36, 16, 4, 1),
                Col::var("InternalValue", 1, 2),
            ],
        )
        .with_rows(vec![
            vec![Guid(id(100)), Text("-2.5".into())],
            vec![Guid(id(101)), Text("8".into())],
        ]),
    );
    db
}

#[test]
fn constant_ranges_keep_missing_and_unsupported_bounds_distinct() {
    let db = limit_tables();
    for version in [611, 782] {
        let data = parse(&build(&db, version)).unwrap();
        assert_eq!(data.limits.len(), 3);
        assert_eq!(data.limits[0].low, Some(Field::Understood("-2.5".into())));
        assert_eq!(data.limits[0].high, Some(Field::Understood("8".into())));
        assert_eq!(data.limits[1].low, None);
        assert!(
            data.limits[1]
                .high
                .as_ref()
                .unwrap()
                .reason()
                .unwrap()
                .contains("77")
        );
        assert!(
            data.limits[2]
                .low
                .as_ref()
                .unwrap()
                .reason()
                .unwrap()
                .contains("not found")
        );
        assert!(data.limit_issues.is_empty());
    }
}

#[test]
fn tag_referenced_limit_bounds_are_said_so_not_dropped() {
    let mut db = limit_tables();
    let tags = &mut db[0];
    tags.rows[1][9] = TestVal::Guid(id(100));
    tags.rows[1][10] = TestVal::Int(1179361025);
    for version in [611, 782] {
        let data = parse(&build(&db, version)).unwrap();
        assert_eq!(
            data.limits[1].high.as_ref().unwrap().reason(),
            Some("tag reference Pump_Run")
        );
        assert!(data.limit_issues.is_empty());
    }
}

#[test]
fn limit_tag_reference_does_not_expose_non_tag_basic_name() {
    let mut db = limit_tables();
    // Add an active non-tag HmiBasicTable row with a distinct marker name.
    let mut row = db[2].rows[0].clone();
    row[0] = TestVal::Guid(id(250));
    row[1] = TestVal::Text("PRIVATE_MARKER".into());
    db[2].rows.push(row);
    db[0].rows[1][9] = TestVal::Guid(id(250));
    db[0].rows[1][10] = TestVal::Int(1179361025);
    let data = parse(&build(&db, 611)).unwrap();
    let reason = data.limits[1].high.as_ref().unwrap().reason().unwrap();
    assert!(!reason.contains("PRIVATE_MARKER"), "{reason}");
    assert_eq!(reason, "tag reference not found among active tags");
}

fn prop_stream(props: &[(&str, &[u8])]) -> Vec<u8> {
    let mut b = vec![0; 16];
    b.extend(b"\x05Start\x05");
    b.extend((props.len() as u32).to_le_bytes());
    for (name, bytes) in props {
        b.extend([14, name.len() as u8]);
        b.extend(name.as_bytes());
        b.extend(*bytes);
    }
    let end = b.len() as u32;
    b[..4].copy_from_slice(&end.to_le_bytes());
    b.extend(b"\x08TypeInfo");
    b
}

fn pv_trigger_blob(prop_name: &str, tag_id: [u8; 16]) -> Vec<u8> {
    let mut pp = vec![0x12, 1, 0, 0, 0, 14, prop_name.len() as u8];
    pp.extend(prop_name.as_bytes());
    let mut trigger = vec![18, 1, 0, 0, 0, 255, 6, 0x72, 0x1c, 0x57, 0xa4];
    trigger.extend([1; 16]);
    trigger.extend([1, 0x9f, 0x4b, 0x46]);
    trigger.extend(tag_id);
    trigger.extend([0; 16]);
    prop_stream(&[
        ("ParentProperties", &pp),
        ("DynamicState", b"\x0e\x07Enabled"),
        ("Triggers", &trigger),
    ])
}

#[test]
fn group_direct_child_keeps_group_name_and_deeper_child_is_reported() {
    use crate::mdf::testdb::TestVal::*;
    let mut tables = layout_tables();
    let basic = &mut tables[2];
    for (i, name, parent, device) in [
        (50, "PanelGroup", 30, 1),
        (51, "GroupLabel", 50, 1),
        (52, "TooDeep", 51, 1),
    ] {
        basic.rows.push(vec![
            Guid(id(i)),
            Text(name.into()),
            Bool(false),
            Bool(false),
            Bool(false),
            Guid(id(parent)),
            Int(device),
        ]);
    }
    let items = tables
        .iter_mut()
        .find(|t| t.name == "HmiScreenItemTable")
        .unwrap();
    for (i, kind, x, y) in [
        (50, "Group", 10, 20),
        (51, "TextField", 45, 60),
        (52, "TextField", 50, 65),
    ] {
        items.rows.push(vec![
            Guid(id(i)),
            Text(kind.into()),
            Int(1),
            Int(x),
            Int(y),
            Int(30),
            Int(15),
        ]);
    }
    let data = parse(&build(&tables, 782)).unwrap();
    let child = data.screens[0]
        .widgets
        .iter()
        .find(|w| w.name == "GroupLabel")
        .expect("direct group child read");
    assert_eq!(child.group.as_deref(), Some("PanelGroup"));
    assert_eq!((child.x, child.y), (45, 60));
    assert!(data.screens[0].widgets.iter().all(|w| w.name != "TooDeep"));
    // Existing nested TextField (38 inside 36) + TooDeep (52 inside 51) = 2.
    assert_eq!(data.screen_issues["nested screen item"], 2);
}

#[test]
fn bindings_ignore_non_field_items_but_flag_duplicate_process_value() {
    use crate::mdf::testdb::{Col, TestVal::*};
    let mut tables = layout_tables();
    let basic = &mut tables[2];
    for (i, name, parent, device) in [
        (60, "MyBar", 30, 1),
        (61, "BarMax", 60, 1),
        (62, "BarPv", 60, 1),
        (63, "DupIo1", 40, 2),
        (64, "DupIo2", 40, 2),
    ] {
        basic.rows.push(vec![
            Guid(id(i)),
            Text(name.into()),
            Bool(false),
            Bool(false),
            Bool(false),
            Guid(id(parent)),
            Int(device),
        ]);
    }
    let items = tables
        .iter_mut()
        .find(|t| t.name == "HmiScreenItemTable")
        .unwrap();
    items.rows.push(vec![
        Guid(id(60)),
        Text("Bar".into()),
        Int(0),
        Int(0),
        Int(0),
        Int(50),
        Int(10),
    ]);
    tables.push(
        UserTable::new(
            "HmiDynamicTable",
            962,
            5062,
            862,
            vec![
                Col::fixed("Id", 36, 16, 4, 1),
                Col::fixed("DynamicType", 56, 4, 20, 2),
                Col {
                    xtype: 165,
                    ..Col::var("ByteBlob", 1, 3)
                },
            ],
        )
        .with_rows(vec![
            vec![
                Guid(id(61)),
                Int(4),
                Bytes(pv_trigger_blob("MaximumValue", id(1))),
            ],
            vec![
                Guid(id(62)),
                Int(4),
                Bytes(pv_trigger_blob("ProcessValue", id(1))),
            ],
            vec![
                Guid(id(63)),
                Int(4),
                Bytes(pv_trigger_blob("ProcessValue", id(1))),
            ],
            vec![
                Guid(id(64)),
                Int(4),
                Bytes(pv_trigger_blob("ProcessValue", id(2))),
            ],
        ]),
    );
    let data = parse(&build(&tables, 782)).unwrap();
    assert_eq!(data.screen_issues["multiple tag bindings on one item"], 1);
    assert_eq!(data.screen_issues["unsupported screen item \"Bar\""], 1);
}

#[test]
fn field_tag_is_unknown_when_the_binding_table_or_the_binding_is_unread() {
    use crate::mdf::testdb::{Col, TestVal::*};
    let dynamic = || {
        UserTable::new(
            "HmiDynamicTable",
            962,
            5062,
            862,
            vec![
                Col::fixed("Id", 36, 16, 4, 1),
                Col::fixed("DynamicType", 56, 4, 20, 2),
                Col {
                    xtype: 165,
                    ..Col::var("ByteBlob", 1, 3)
                },
            ],
        )
    };
    let data = parse(&build(&layout_tables(), 782)).unwrap();
    let fields = &data.screens[4].widgets;
    assert_eq!(fields.len(), 2);
    assert!(fields.iter().all(|w| !w.tag_known && w.tag_index.is_none()));
    assert_eq!(
        data.screen_issues["field without a resolved ProcessValue tag"],
        2
    );

    let mut tables = layout_tables();
    tables.push(dynamic().with_rows(Vec::new()));
    let data = parse(&build(&tables, 782)).unwrap();
    let fields = &data.screens[4].widgets;
    assert!(fields.iter().all(|w| w.tag_known && w.tag_index.is_none()));
    assert_eq!(
        data.screen_issues["field without a resolved ProcessValue tag"],
        2
    );

    let mut tables = layout_tables();
    tables[2].rows.push(vec![
        Guid(id(65)),
        Text("BadBinding".into()),
        Bool(false),
        Bool(false),
        Bool(false),
        Guid(id(40)),
        Int(2),
    ]);
    tables.push(dynamic().with_rows(vec![vec![Guid(id(65)), Int(4), Bytes(vec![0xff])]]));
    let data = parse(&build(&tables, 782)).unwrap();
    let fields = &data.screens[4].widgets;
    assert!(!fields[0].tag_known && fields[0].tag_index.is_none());
    assert!(fields[1].tag_known && fields[1].tag_index.is_none());
}

#[test]
fn full_text_resolution_requires_matching_culture_and_reports_cut_text() {
    use crate::mdf::testdb::{Col, TestVal::*};
    fn encode_varint(mut n: usize, out: &mut Vec<u8>) {
        loop {
            let mut b = (n & 0x7f) as u8;
            n >>= 7;
            if n != 0 {
                b |= 0x80;
            }
            out.push(b);
            if n == 0 {
                break;
            }
        }
    }
    fn hash_blob(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut out = vec![0u8; 16];
        out.extend_from_slice(b"\x05Start\x11");
        out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        for (k, v) in entries {
            out.push(0x0e);
            encode_varint(k.len(), &mut out);
            out.extend_from_slice(k.as_bytes());
            out.push(0x0e);
            encode_varint(v.len(), &mut out);
            out.extend_from_slice(v.as_bytes());
        }
        let end = out.len() as u32;
        out[..4].copy_from_slice(&end.to_le_bytes());
        out.extend_from_slice(b"\x08TypeInfo\0\0\0\0");
        out
    }

    let prefix = "X".repeat(100);
    let full = format!("{prefix} REST");
    let wrapped = format!("<text>{full}</text>");
    let other_wrapped = format!("<text>{prefix} OTHER</text>");

    let mut tables = tables();
    let basic = &mut tables[2];
    for (i, name, parent) in [
        (70, "de-DE", 0),
        (71, "Match", 0),
        (72, "NoBlob", 0),
        (73, "BadBlob", 0),
        (74, "WrongCulture", 0),
        (75, "List", 0),
        (76, "R0", 75),
        (77, "R1", 75),
        (78, "R2", 75),
        (79, "R3", 75),
    ] {
        basic.rows.push(vec![
            Guid(id(i)),
            Text(name.into()),
            Bool(false),
            Bool(false),
            Bool(false),
            Guid(id(parent)),
        ]);
    }
    tables.push(
        UserTable::new(
            "HmiProjectLanguageTable",
            970,
            5070,
            870,
            vec![
                Col::fixed("Id", 36, 16, 4, 1),
                Col::fixed("LanguageNumber", 56, 4, 20, 2),
            ],
        )
        .with_rows(vec![vec![Guid(id(70)), Int(0)]]),
    );
    tables.push(
        UserTable::new(
            "HmiTextTable",
            971,
            5071,
            871,
            vec![
                Col::fixed("Id", 36, 16, 4, 1),
                Col::var("Language0", 1, 2),
                Col {
                    xtype: 165,
                    ..Col::var("TextHashtable", 2, 3)
                },
            ],
        )
        .with_rows(vec![
            vec![
                Guid(id(71)),
                Text(prefix.clone()),
                Bytes(hash_blob(&[("de-DE", &wrapped)])),
            ],
            vec![Guid(id(72)), Text(prefix.clone()), Null],
            vec![Guid(id(73)), Text(prefix.clone()), Bytes(b"bad".to_vec())],
            vec![
                Guid(id(74)),
                Text(prefix.clone()),
                Bytes(hash_blob(&[("en-US", &other_wrapped)])),
            ],
        ]),
    );
    tables.push(
        UserTable::new(
            "HmiTextListTable",
            972,
            5072,
            872,
            vec![Col::fixed("Id", 36, 16, 4, 1)],
        )
        .with_rows(vec![vec![Guid(id(75))]]),
    );
    tables.push(
        UserTable::new(
            "HmiTextImageRangeTable",
            973,
            5073,
            873,
            vec![
                Col::fixed("Id", 36, 16, 4, 1),
                Col::fixed("ParentId", 36, 16, 20, 2),
                Col::fixed("RangeFrom", 56, 4, 36, 3),
                Col::fixed("RangeTo", 56, 4, 40, 4),
                Col::fixed("EntryHandleId", 36, 16, 44, 5),
            ],
        )
        .with_rows(
            [(76, 0, 71), (77, 1, 72), (78, 2, 73), (79, 3, 74)]
                .into_iter()
                .map(|(rid, v, tid)| {
                    vec![Guid(id(rid)), Guid(id(75)), Int(v), Int(v), Guid(id(tid))]
                })
                .collect(),
        ),
    );
    let data = parse(&build(&tables, 782)).unwrap();
    let entries = &data.text_lists[0].entries;
    assert_eq!(entries[0].texts[0].text, full);
    assert_eq!(entries[0].reason, None);
    for (idx, needle) in [
        (1, "missing TextHashtable"),
        (2, "cut at 100 characters"),
        (3, "no de-DE entry"),
    ] {
        assert_eq!(entries[idx].texts[0].text, prefix);
        let reason = entries[idx].reason.as_deref().unwrap_or("");
        assert!(reason.contains(needle), "entry {idx}: {reason}");
    }
}
