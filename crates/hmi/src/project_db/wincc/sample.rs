//! Invented synthetic WinCC flexible project databases for tests and for
//! integration tests that need a real `.hmi` file without real project data.

use crate::mdf::testdb::{Col, TestVal, UserTable, build};

pub(crate) fn id(value: u8) -> [u8; 16] {
    [value; 16]
}

pub(crate) fn basic_table() -> UserTable {
    UserTable::new(
        "HmiBasicTable",
        901,
        5002,
        801,
        vec![
            Col::fixed("ObjId", 36, 16, 4, 3),
            Col::var("ObjName", 2, 2),
            Col::bit("Deleted", 60, 0, 9),
            Col::bit("Destroyed", 60, 1, 10),
            Col::bit("Prototype", 90, 0, 25),
            Col::fixed("ParentId", 36, 16, 20, 4),
        ],
    )
    .with_rows(vec![
        vec![
            TestVal::Guid(id(100)),
            TestVal::Text("Pump_Run".into()),
            TestVal::Bool(false),
            TestVal::Bool(false),
            TestVal::Bool(false),
        ],
        vec![
            TestVal::Guid(id(101)),
            TestVal::Text("Mixer_On".into()),
            TestVal::Bool(false),
            TestVal::Bool(false),
            TestVal::Bool(false),
        ],
        vec![
            TestVal::Guid(id(102)),
            TestVal::Text("Empty_Int".into()),
            TestVal::Bool(false),
            TestVal::Bool(false),
            TestVal::Bool(false),
        ],
        vec![
            TestVal::Guid(id(103)),
            TestVal::Text("Time_Out".into()),
            TestVal::Bool(false),
            TestVal::Bool(false),
            TestVal::Bool(false),
        ],
        vec![
            TestVal::Guid(id(104)),
            TestVal::Text("Template_Tag".into()),
            TestVal::Bool(false),
            TestVal::Bool(false),
            TestVal::Bool(true),
        ],
        vec![
            TestVal::Guid(id(105)),
            TestVal::Text("Deleted_Tag".into()),
            TestVal::Bool(true),
            TestVal::Bool(false),
            TestVal::Bool(false),
        ],
        vec![
            TestVal::Guid(id(106)),
            TestVal::Text("Destroyed_Tag".into()),
            TestVal::Bool(false),
            TestVal::Bool(true),
            TestVal::Bool(false),
        ],
        vec![
            TestVal::Guid(id(107)),
            TestVal::Text("Line_A".into()),
            TestVal::Bool(false),
            TestVal::Bool(false),
            TestVal::Bool(false),
        ],
        vec![
            TestVal::Guid(id(108)),
            TestVal::Text("Array_Tag".into()),
            TestVal::Bool(false),
            TestVal::Bool(false),
            TestVal::Bool(false),
        ],
    ])
}

pub(crate) fn address_table() -> UserTable {
    UserTable::new(
        "HmiAddressTable",
        902,
        5003,
        802,
        vec![
            Col::fixed("Id", 36, 16, 4, 1).with_colid(8),
            Col::var("Address", 2, 2).with_colid(2),
            Col::var("DataType", 1, 3).with_colid(7),
        ],
    )
    .with_rows(vec![
        vec![
            TestVal::Guid(id(10)),
            TestVal::Text("DB 20 DBW 620".into()),
            TestVal::Text("Int".into()),
        ],
        vec![
            TestVal::Guid(id(11)),
            TestVal::Text("E 2.4".into()),
            TestVal::Text("Bool".into()),
        ],
        vec![
            TestVal::Guid(id(12)),
            TestVal::Text("DB 20 DBW 70".into()),
            TestVal::Text("Timer".into()),
        ],
        vec![
            TestVal::Guid(id(13)),
            TestVal::Text("A 0.2".into()),
            TestVal::Text("Bool".into()),
        ],
    ])
}

pub(crate) fn type_table() -> UserTable {
    UserTable::new(
        "HmiDataTypeTable",
        903,
        5004,
        803,
        vec![Col::fixed("Id", 36, 16, 4, 1), Col::var("AsTypeId", 1, 2)],
    )
    .with_rows(vec![
        vec![TestVal::Guid(id(1)), TestVal::Text("Bool".into())],
        vec![TestVal::Guid(id(2)), TestVal::Text("Int".into())],
        vec![TestVal::Guid(id(3)), TestVal::Text("String".into())],
        vec![TestVal::Guid(id(4)), TestVal::Text("Timer".into())],
        vec![TestVal::Guid(id(5)), TestVal::Text("StringChar".into())],
    ])
}

pub(crate) fn tag_table() -> UserTable {
    UserTable::new(
        "HmiTagTable",
        904,
        5005,
        804,
        vec![
            Col::fixed("TagId", 36, 16, 4, 1).with_colid(10),
            Col::fixed("AddressId", 36, 16, 20, 2).with_colid(9),
            Col::fixed("ConnectionId", 36, 16, 36, 3).with_colid(8),
            Col::fixed("DataTypeId", 36, 16, 52, 4).with_colid(7),
            Col::fixed("Length", 56, 4, 68, 5).with_colid(6),
            Col::fixed("ArrayCount", 56, 4, 72, 6).with_colid(5),
            Col::var("Comment", 1, 7).with_colid(4),
        ],
    )
    .with_rows(vec![
        vec![
            TestVal::Guid(id(100)),
            TestVal::Guid(id(10)),
            TestVal::Guid(id(107)),
            TestVal::Guid(id(2)),
            TestVal::Int(16),
            TestVal::Int(8),
            TestVal::Text("Pump value".into()),
        ],
        vec![
            TestVal::Guid(id(101)),
            TestVal::Guid(id(11)),
            TestVal::Guid(id(107)),
            TestVal::Guid(id(1)),
            TestVal::Int(0),
            TestVal::Int(1),
            TestVal::Null,
        ],
        vec![
            TestVal::Guid(id(102)),
            TestVal::Null,
            TestVal::Null,
            TestVal::Guid(id(3)),
            TestVal::Int(255),
            TestVal::Int(1),
            TestVal::Null,
        ],
        vec![
            TestVal::Guid(id(103)),
            TestVal::Guid(id(12)),
            TestVal::Guid(id(107)),
            TestVal::Guid(id(4)),
            TestVal::Int(2),
            TestVal::Int(1),
            TestVal::Text("".into()),
        ],
        vec![
            TestVal::Guid(id(108)),
            TestVal::Guid(id(13)),
            TestVal::Guid(id(107)),
            TestVal::Guid(id(1)),
            TestVal::Int(0),
            TestVal::Int(1),
            TestVal::Null,
        ],
        vec![
            TestVal::Guid(id(104)),
            TestVal::Guid(id(10)),
            TestVal::Guid(id(107)),
            TestVal::Guid(id(2)),
            TestVal::Int(2),
            TestVal::Int(1),
            TestVal::Text("template".into()),
        ],
        vec![
            TestVal::Guid(id(105)),
            TestVal::Guid(id(10)),
            TestVal::Guid(id(107)),
            TestVal::Guid(id(2)),
            TestVal::Int(2),
            TestVal::Int(1),
            TestVal::Null,
        ],
        vec![
            TestVal::Guid(id(106)),
            TestVal::Guid(id(10)),
            TestVal::Guid(id(107)),
            TestVal::Guid(id(2)),
            TestVal::Int(2),
            TestVal::Int(1),
            TestVal::Null,
        ],
    ])
}

pub(crate) fn user_admin_table() -> UserTable {
    let mut table = UserTable::new(
        "HmiRTUser",
        905,
        5006,
        805,
        vec![Col::fixed("Id", 36, 16, 4, 1), Col::var("Name", 1, 2)],
    );
    table.rows = vec![vec![TestVal::Guid(id(200)), TestVal::Text("Nobody".into())]];
    table.extras = vec![0x0e];
    table
}

pub(crate) fn language_table() -> UserTable {
    UserTable::new(
        "HmiProjectLanguageTable",
        910,
        5010,
        810,
        vec![
            Col::fixed("Id", 36, 16, 4, 1),
            Col::fixed("LanguageNumber", 56, 4, 20, 2),
        ],
    )
    .with_rows(vec![
        vec![TestVal::Guid(id(110)), TestVal::Int(0)],
        vec![TestVal::Guid(id(111)), TestVal::Int(1)],
        vec![TestVal::Guid(id(112)), TestVal::Int(2)],
    ])
}

pub(crate) fn class_table() -> UserTable {
    UserTable::new(
        "HmiMessageClassTable",
        911,
        5011,
        811,
        vec![
            Col::fixed("Id", 36, 16, 4, 1),
            Col::fixed("ClassNumber", 127, 8, 20, 2),
        ],
    )
    .with_rows(vec![vec![TestVal::Guid(id(113)), TestVal::Int(1)]])
}

pub(crate) fn text_table() -> UserTable {
    UserTable::new(
        "HmiTextTable",
        912,
        5012,
        812,
        vec![
            Col::fixed("Id", 36, 16, 4, 1),
            Col::var("Language0", 1, 2),
            Col::var("Language1", 2, 3),
        ],
    )
    .with_rows(vec![
        vec![
            TestVal::Guid(id(114)),
            TestVal::Text("Alpha".into()),
            TestVal::Text("Beta".into()),
        ],
        vec![
            TestVal::Guid(id(115)),
            TestVal::Text("Stop".into()),
            TestVal::Null,
        ],
        vec![
            TestVal::Guid(id(116)),
            TestVal::Text("Template".into()),
            TestVal::Text("Template".into()),
        ],
    ])
}

pub(crate) fn text_list_table() -> UserTable {
    UserTable::new(
        "HmiTextListTable",
        913,
        5013,
        813,
        vec![
            Col::fixed("Id", 36, 16, 4, 1),
            Col::var("ListType", 1, 2),
            Col::var("ListRange", 2, 3),
        ],
    )
    .with_rows(vec![
        vec![
            TestVal::Guid(id(117)),
            TestVal::Text("TextList".into()),
            TestVal::Text("Decimal".into()),
        ],
        vec![
            TestVal::Guid(id(118)),
            TestVal::Text("TextList".into()),
            TestVal::Text("Decimal".into()),
        ],
    ])
}

pub(crate) fn range_table() -> UserTable {
    UserTable::new(
        "HmiTextImageRangeTable",
        914,
        5014,
        814,
        vec![
            Col::fixed("Id", 36, 16, 4, 1),
            Col::fixed("RangeFrom", 56, 4, 20, 2),
            Col::fixed("RangeTo", 56, 4, 24, 3),
            Col::fixed("EntryHandleId", 36, 16, 28, 4),
        ],
    )
    .with_rows(vec![
        vec![
            TestVal::Guid(id(119)),
            TestVal::Int(0),
            TestVal::Int(0),
            TestVal::Guid(id(114)),
        ],
        vec![
            TestVal::Guid(id(120)),
            TestVal::Int(1),
            TestVal::Int(2),
            TestVal::Guid(id(115)),
        ],
        vec![
            TestVal::Guid(id(121)),
            TestVal::Int(3),
            TestVal::Int(3),
            TestVal::Guid(id(99)),
        ],
        vec![
            TestVal::Guid(id(122)),
            TestVal::Int(4),
            TestVal::Int(4),
            TestVal::Guid(id(114)),
        ],
    ])
}

pub(crate) fn message_table() -> UserTable {
    UserTable::new(
        "HmiBitMessageTable",
        915,
        5015,
        815,
        vec![
            Col::fixed("Id", 36, 16, 4, 1),
            Col::fixed("MessageNumber", 127, 8, 20, 2),
            Col::fixed("MessageClassId", 36, 16, 28, 3),
            Col::fixed("TriggerTagId", 36, 16, 44, 4),
            Col::fixed("TriggerBitNumber", 56, 4, 60, 5),
            Col::fixed("AcknowledgementWriteTagId", 36, 16, 64, 6),
            Col::fixed("AcknowledgementWriteBitNumber", 56, 4, 80, 7),
            Col::fixed("DefaultTextId", 36, 16, 84, 8),
        ],
    )
    .with_rows(vec![
        vec![
            TestVal::Guid(id(123)),
            TestVal::Int(7),
            TestVal::Guid(id(113)),
            TestVal::Guid(id(100)),
            TestVal::Int(3),
            TestVal::Guid(id(100)),
            TestVal::Int(451),
            TestVal::Guid(id(114)),
        ],
        vec![
            TestVal::Guid(id(124)),
            TestVal::Int(8),
            TestVal::Null,
            TestVal::Guid(id(101)),
            TestVal::Int(0),
            TestVal::Null,
            TestVal::Int(0x7fff_ffff),
            TestVal::Guid(id(99)),
        ],
        vec![
            TestVal::Guid(id(125)),
            TestVal::Int(99),
            TestVal::Guid(id(113)),
            TestVal::Guid(id(100)),
            TestVal::Int(0),
            TestVal::Null,
            TestVal::Null,
            TestVal::Guid(id(114)),
        ],
        vec![
            TestVal::Guid(id(126)),
            TestVal::Int(9),
            TestVal::Guid(id(113)),
            TestVal::Guid(id(101)),
            TestVal::Int(1),
            TestVal::Guid(id(101)),
            TestVal::Int(0),
            TestVal::Guid(id(115)),
        ],
        vec![
            TestVal::Guid(id(127)),
            TestVal::Int(10),
            TestVal::Guid(id(113)),
            TestVal::Guid(id(100)),
            TestVal::Int(-1),
            TestVal::Null,
            TestVal::Null,
            TestVal::Guid(id(114)),
        ],
    ])
}

pub(crate) fn count_tables() -> Vec<UserTable> {
    let table = |name: &'static str, object_id: u32, rowset_id: u64, key_obj: u32, rows| {
        UserTable::new(
            name,
            object_id,
            rowset_id,
            key_obj,
            vec![Col::fixed("Id", 36, 16, 4, 1)],
        )
        .with_rows(rows)
    };
    vec![
        table(
            "HmiSystemMessageTable",
            916,
            5016,
            816,
            vec![vec![TestVal::Guid(id(130))], vec![TestVal::Guid(id(131))]],
        ),
        table(
            "HmiAnalogMessageTable",
            917,
            5017,
            817,
            vec![vec![TestVal::Guid(id(132))]],
        ),
        table(
            "S7HmiAlarmSMsgTable",
            918,
            5018,
            818,
            vec![vec![TestVal::Guid(id(134))]],
        ),
    ]
}

pub(crate) fn tables_with_alarms_and_text_lists() -> Vec<UserTable> {
    let mut tables = tables();
    let basics = tables
        .iter_mut()
        .find(|table| table.name == "HmiBasicTable")
        .unwrap();
    let rows = [
        (110u8, "de-DE", TestVal::Null, false),
        (111, "xx-YY", TestVal::Null, false),
        (112, "ru-RU", TestVal::Null, true),
        (113, "Alarms", TestVal::Null, false),
        (114, "A", TestVal::Null, false),
        (115, "B", TestVal::Null, false),
        (116, "C", TestVal::Null, true),
        (117, "List_One", TestVal::Null, false),
        (118, "List_Two", TestVal::Null, true),
        (119, "A", TestVal::Guid(id(117)), false),
        (120, "B", TestVal::Guid(id(117)), false),
        (121, "C", TestVal::Guid(id(117)), false),
        (122, "D", TestVal::Guid(id(118)), false),
        (123, "M7", TestVal::Null, false),
        (124, "M8", TestVal::Null, false),
        (125, "M99", TestVal::Null, true),
        (126, "M9", TestVal::Null, false),
        (127, "M10", TestVal::Null, false),
        (130, "Sys", TestVal::Null, false),
        (131, "SysTemplate", TestVal::Null, true),
        (132, "Analog", TestVal::Null, false),
        (134, "Controller", TestVal::Null, false),
    ];
    for (number, name, parent, prototype) in rows {
        basics.rows.push(vec![
            TestVal::Guid(id(number)),
            TestVal::Text(name.into()),
            TestVal::Bool(false),
            TestVal::Bool(false),
            TestVal::Bool(prototype),
            parent,
        ]);
    }
    tables.extend([
        language_table(),
        class_table(),
        text_table(),
        text_list_table(),
        range_table(),
        message_table(),
    ]);
    tables.extend(count_tables());
    tables
}

pub(crate) fn tables() -> Vec<UserTable> {
    vec![
        tag_table(),
        address_table(),
        basic_table(),
        type_table(),
        user_admin_table(),
    ]
}

pub fn project_bytes() -> Vec<u8> {
    build(&tables(), 611)
}

/// One small project with tags, comments, filter flags and a user
/// administration table that must never be read.
pub fn project_with_alarms_and_text_lists() -> Vec<u8> {
    build(&tables_with_alarms_and_text_lists(), 611)
}

/// A project with the alarm/text-list sample plus the rank-6 and connection
/// rules: two connections with the same label, the same comment on three
/// different addresses, a Markdown and newline in a comment, and one tag not
/// understood with its reason.
pub fn project_with_rules() -> Vec<u8> {
    build(&tables_with_rules(), 611)
}

pub(crate) fn tables_with_rules() -> Vec<UserTable> {
    let mut tables = tables_with_alarms_and_text_lists();
    let basics = tables
        .iter_mut()
        .find(|table| table.name == "HmiBasicTable")
        .unwrap();
    for (number, name, parent, prototype) in [
        (140u8, "Line_A", TestVal::Null, false),
        (141, "Other_Tag", TestVal::Null, false),
        (142, "Third_Tag", TestVal::Null, false),
        (143, "Bad_Tag", TestVal::Null, false),
        (144, "MemoryTag", TestVal::Null, false),
        (145, "Alarm_Word", TestVal::Null, false),
        (146, "D.DBW_0", TestVal::Null, false),
        (147, "BadConn_Tag", TestVal::Null, false),
        (148, "Unread_Tag", TestVal::Null, false),
        (149, "Internal_Tag", TestVal::Null, false),
        (135, "M1", TestVal::Null, false),
    ] {
        basics.rows.push(vec![
            TestVal::Guid(id(number)),
            TestVal::Text(name.into()),
            TestVal::Bool(false),
            TestVal::Bool(false),
            TestVal::Bool(prototype),
            parent,
        ]);
    }
    let addresses = tables
        .iter_mut()
        .find(|table| table.name == "HmiAddressTable")
        .unwrap();
    addresses.rows.push(vec![
        TestVal::Guid(id(14)),
        TestVal::Text("DB 20 DBW 0".into()),
        TestVal::Text("Int".into()),
    ]);
    addresses.rows.push(vec![
        TestVal::Guid(id(15)),
        TestVal::Text("DB 20 DBW 2".into()),
        TestVal::Text("Int".into()),
    ]);
    addresses.rows.push(vec![
        TestVal::Guid(id(16)),
        TestVal::Text("BOGUS 1".into()),
        TestVal::Text("Int".into()),
    ]);
    addresses.rows.push(vec![
        TestVal::Guid(id(17)),
        TestVal::Text("M 10.3".into()),
        TestVal::Text("Bool".into()),
    ]);
    addresses.rows.push(vec![
        TestVal::Guid(id(18)),
        TestVal::Text("DB 21 DBW 0".into()),
        TestVal::Text("Int".into()),
    ]);
    addresses.rows.push(vec![
        TestVal::Guid(id(19)),
        TestVal::Text("DB 20 DBW 4".into()),
        TestVal::Text("Int".into()),
    ]);
    addresses.rows.push(vec![
        TestVal::Guid(id(20)),
        TestVal::Text("BOGUS 2".into()),
        TestVal::Text("Int".into()),
    ]);
    let tags = tables
        .iter_mut()
        .find(|table| table.name == "HmiTagTable")
        .unwrap();
    for row in &mut tags.rows {
        if matches!(row.first(), Some(TestVal::Guid(guid)) if *guid == id(103)) {
            row[6] = TestVal::Text("line1\n## Heading | *x*".into());
        }
    }
    for (tag_id, address_id, connection_id, length, array, comment) in [
        (141u8, 14u8, 140u8, 16, 1, "Pump value"),
        (142, 15, 107, 16, 1, "Pump value"),
        (143, 16, 107, 16, 1, "bad tag note"),
        (144, 17, 107, 16, 1, ""),
        (145, 18, 107, 16, 1, ""),
    ] {
        tags.rows.push(vec![
            TestVal::Guid(id(tag_id)),
            TestVal::Guid(id(address_id)),
            TestVal::Guid(id(connection_id)),
            TestVal::Guid(id(2)),
            TestVal::Int(length),
            TestVal::Int(array),
            TestVal::Text(comment.into()),
        ]);
    }
    for (tag_id, address_id, connection_id, data_type, length, comment) in [
        (
            146u8,
            TestVal::Guid(id(14)),
            TestVal::Guid(id(107)),
            TestVal::Guid(id(2)),
            16,
            "address comment",
        ),
        (
            147,
            TestVal::Guid(id(19)),
            TestVal::Null,
            TestVal::Guid(id(2)),
            16,
            "no connection comment",
        ),
        (
            148,
            TestVal::Guid(id(20)),
            TestVal::Guid(id(107)),
            TestVal::Guid(id(2)),
            16,
            "unread comment",
        ),
        (
            149,
            TestVal::Null,
            TestVal::Null,
            TestVal::Guid(id(3)),
            255,
            "internal comment",
        ),
    ] {
        tags.rows.push(vec![
            TestVal::Guid(id(tag_id)),
            address_id,
            connection_id,
            data_type,
            TestVal::Int(length),
            TestVal::Int(1),
            TestVal::Text(comment.into()),
        ]);
    }
    let messages = tables
        .iter_mut()
        .find(|table| table.name == "HmiBitMessageTable")
        .unwrap();
    messages.rows.push(vec![
        TestVal::Guid(id(128)),
        TestVal::Int(1),
        TestVal::Guid(id(113)),
        TestVal::Guid(id(145)),
        TestVal::Int(0),
        TestVal::Guid(id(145)),
        TestVal::Int(3),
        TestVal::Guid(id(114)),
    ]);
    tables
}
