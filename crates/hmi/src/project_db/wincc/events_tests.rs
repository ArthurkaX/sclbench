use super::sample::{id, tables};
use super::*;
use crate::mdf::testdb::{Col, TestVal, UserTable, build};
use crate::{Action, KeyEdge};

fn property_stream(items: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut bytes = vec![0; 16];
    bytes.extend(b"\x05Start\x05");
    bytes.extend((items.len() as u32).to_le_bytes());
    for (name, value) in items {
        bytes.push(14);
        bytes.push(name.len() as u8);
        bytes.extend(name.as_bytes());
        bytes.extend(value);
    }
    let end = bytes.len() as u32;
    bytes[..4].copy_from_slice(&end.to_le_bytes());
    bytes.extend(b"\x08TypeInfo");
    bytes
}

fn padded(mut bytes: Vec<u8>, length: usize) -> Vec<u8> {
    bytes.resize(length, 0);
    bytes
}

fn parent_properties(event: &str) -> Vec<u8> {
    let mut value = vec![0x12, 1, 0, 0, 0, 14, event.len() as u8];
    value.extend(event.as_bytes());
    property_stream(&[("ParentProperties", value)])
}

fn keycode(code: i32) -> Vec<u8> {
    let mut value = vec![0x05];
    value.extend(code.to_le_bytes());
    property_stream(&[("KeyCode", value)])
}

fn native_stream(value: Vec<u8>) -> Vec<u8> {
    property_stream(&[("NativeValue", value)])
}

fn size_properties() -> Vec<u8> {
    let mut value = vec![0x14];
    value.extend(320i32.to_le_bytes());
    value.extend(240i32.to_le_bytes());
    property_stream(&[("Size", value)])
}

fn add_basic(rows: &mut Vec<Vec<TestVal>>, id: u8, name: &str, parent: Option<u8>, device: i64) {
    rows.push(vec![
        TestVal::Guid(sample_id(id)),
        TestVal::Text(name.into()),
        TestVal::Bool(false),
        TestVal::Bool(false),
        TestVal::Bool(false),
        parent.map_or(TestVal::Null, |parent| TestVal::Guid(sample_id(parent))),
        TestVal::Int(device),
    ]);
}

fn sample_id(value: u8) -> [u8; 16] {
    id(value)
}

fn blob_column(offset: usize, name: &'static str) -> Col {
    Col::fixed(name, 165, 320, offset, 15)
}

fn events_tables() -> Vec<UserTable> {
    let mut db = tables();
    let basics = &mut db[2];
    basics
        .columns
        .push(Col::fixed("DeviceNumber", 56, 4, 64, 12));
    for (id, name, parent, device) in [
        (30u8, "Main", None, 1i64),
        (31, "Other", None, 1),
        (34, "Template", None, 1),
        (40, "Softkey_F1", Some(34), 1),
        (41, "Softkey_F2", Some(30), 1),
        (42, "Softkey_ENTER", Some(30), 1),
        (44, "Button_1", Some(30), 1),
        (50, "ActivateScreen", None, 0),
        (51, "SetValue", None, 0),
        (52, "AktiviereVorherigesBild", None, 0),
        (53, "SetLanguage", None, 0),
        (54, "SetDeviceMode", None, 0),
        (56, "ClearAlarmBufferProtoolLegacy", None, 0),
        (60, "Global_List", Some(80), 0),
        (61, "Entry_0", Some(60), 0),
        (62, "Entry_1", Some(60), 0),
        (63, "Entry_2", Some(60), 0),
        (64, "Entry_3", Some(60), 0),
        (65, "Entry_4", Some(60), 0),
        (66, "Entry_5", Some(60), 0),
        (67, "Entry_Placeholder", Some(60), 0),
        (68, "Local_List", Some(81), 0),
        (69, "Local_Entry", Some(68), 0),
        (70, "Param_0", Some(61), 0),
        (71, "Param_1", Some(61), 0),
        (72, "Param_2", Some(62), 0),
        (73, "Param_3", Some(62), 0),
        (74, "Param_4", Some(64), 0),
        (75, "Param_5", Some(65), 0),
        (78, "Param_6", Some(69), 0),
        (79, "Param_7", Some(69), 0),
        (80, "Global_Event", Some(40), 1),
        (81, "Local_Event", Some(41), 1),
        (83, "Lifecycle_Event", Some(30), 1),
        (84, "Button_Event", Some(44), 1),
        (90, "Lifecycle_List", Some(83), 0),
    ] {
        add_basic(&mut basics.rows, id, name, parent, device);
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
                blob_column(40, "ByteBlob"),
            ],
        )
        .with_rows(vec![
            vec![
                TestVal::Guid(sample_id(30)),
                TestVal::Int(1),
                TestVal::Text("Panel".into()),
                TestVal::Bytes(padded(size_properties(), 320)),
            ],
            vec![
                TestVal::Guid(sample_id(31)),
                TestVal::Int(2),
                TestVal::Text("Panel".into()),
                TestVal::Bytes(padded(size_properties(), 320)),
            ],
            vec![
                TestVal::Guid(sample_id(34)),
                TestVal::Int(-1),
                TestVal::Text("Panel".into()),
                TestVal::Bytes(padded(size_properties(), 320)),
            ],
        ]),
    );
    db.push(
        UserTable::new(
            "HmiScreenItemTable",
            961,
            5061,
            861,
            vec![
                Col::fixed("Id", 36, 16, 4, 1),
                Col::var("HmiSubType", 1, 2),
                Col::fixed("Layer", 56, 4, 20, 3),
                Col::fixed("LocationX", 56, 4, 24, 4),
                Col::fixed("LocationY", 56, 4, 28, 5),
                Col::fixed("SizeX", 56, 4, 32, 6),
                Col::fixed("SizeY", 56, 4, 36, 7),
                blob_column(40, "ByteBlob"),
            ],
        )
        .with_rows(vec![
            vec![
                TestVal::Guid(sample_id(40)),
                TestVal::Text("Softkey".into()),
                TestVal::Int(0),
                TestVal::Int(0),
                TestVal::Int(0),
                TestVal::Int(30),
                TestVal::Int(20),
                TestVal::Bytes(padded(keycode(200), 320)),
            ],
            vec![
                TestVal::Guid(sample_id(41)),
                TestVal::Text("Softkey".into()),
                TestVal::Int(0),
                TestVal::Int(30),
                TestVal::Int(0),
                TestVal::Int(30),
                TestVal::Int(20),
                TestVal::Bytes(padded(keycode(210), 320)),
            ],
            vec![
                TestVal::Guid(sample_id(42)),
                TestVal::Text("Softkey".into()),
                TestVal::Int(0),
                TestVal::Int(60),
                TestVal::Int(0),
                TestVal::Int(30),
                TestVal::Int(20),
                TestVal::Bytes(padded(keycode(165), 320)),
            ],
            vec![
                TestVal::Guid(sample_id(44)),
                TestVal::Text("Button".into()),
                TestVal::Int(0),
                TestVal::Int(60),
                TestVal::Int(40),
                TestVal::Int(30),
                TestVal::Int(20),
                TestVal::Bytes(Vec::new()),
            ],
        ]),
    );
    db.push(
        UserTable::new(
            "HmiFunctionListTable",
            962,
            5062,
            862,
            vec![Col::fixed("Id", 36, 16, 4, 1)],
        )
        .with_rows(vec![
            vec![TestVal::Guid(sample_id(60))],
            vec![TestVal::Guid(sample_id(68))],
            vec![TestVal::Guid(sample_id(90))],
        ]),
    );
    db.push(
        UserTable::new(
            "HmiSystemFunctionTable",
            963,
            5063,
            863,
            vec![Col::fixed("Id", 36, 16, 4, 1)],
        )
        .with_rows(
            [50u8, 51, 52, 53, 54, 56]
                .into_iter()
                .map(|id| vec![TestVal::Guid(sample_id(id))])
                .collect(),
        ),
    );
    db.push(
        UserTable::new(
            "HmiFunctionListEntryTable",
            964,
            5064,
            864,
            vec![
                Col::fixed("Id", 36, 16, 4, 1),
                Col::fixed("FunctionId", 36, 16, 20, 2),
                Col::fixed("Position", 56, 4, 36, 3),
            ],
        )
        .with_rows(vec![
            vec![
                TestVal::Guid(sample_id(61)),
                TestVal::Guid(sample_id(50)),
                TestVal::Int(0),
            ],
            vec![
                TestVal::Guid(sample_id(62)),
                TestVal::Guid(sample_id(51)),
                TestVal::Int(1),
            ],
            vec![
                TestVal::Guid(sample_id(63)),
                TestVal::Guid(sample_id(52)),
                TestVal::Int(2),
            ],
            vec![
                TestVal::Guid(sample_id(64)),
                TestVal::Guid(sample_id(53)),
                TestVal::Int(3),
            ],
            vec![
                TestVal::Guid(sample_id(65)),
                TestVal::Guid(sample_id(54)),
                TestVal::Int(4),
            ],
            vec![
                TestVal::Guid(sample_id(66)),
                TestVal::Guid(sample_id(56)),
                TestVal::Int(5),
            ],
            vec![TestVal::Guid(sample_id(67)), TestVal::Null, TestVal::Int(6)],
            vec![
                TestVal::Guid(sample_id(69)),
                TestVal::Guid(sample_id(51)),
                TestVal::Int(0),
            ],
        ]),
    );
    db.push(
        UserTable::new(
            "HmiParameterInstanceTable",
            965,
            5065,
            865,
            vec![
                Col::fixed("Id", 36, 16, 4, 1),
                Col::fixed("HmiObjectValueId", 36, 16, 20, 2),
                Col::fixed("Position", 56, 4, 36, 3),
                blob_column(40, "NativeValueByteBlob"),
            ],
        )
        .with_rows(vec![
            vec![
                TestVal::Guid(sample_id(70)),
                TestVal::Guid(sample_id(31)),
                TestVal::Int(0),
                TestVal::Null,
            ],
            vec![
                TestVal::Guid(sample_id(71)),
                TestVal::Null,
                TestVal::Int(1),
                TestVal::Bytes(padded(native_stream(vec![0x05, 0, 0, 0, 0]), 320)),
            ],
            vec![
                TestVal::Guid(sample_id(72)),
                TestVal::Guid(sample_id(100)),
                TestVal::Int(0),
                TestVal::Null,
            ],
            vec![
                TestVal::Guid(sample_id(73)),
                TestVal::Null,
                TestVal::Int(1),
                TestVal::Bytes(padded(
                    native_stream({
                        let mut value = vec![0x0a];
                        value.extend(64.0f64.to_le_bytes());
                        value
                    }),
                    320,
                )),
            ],
            vec![
                TestVal::Guid(sample_id(74)),
                TestVal::Null,
                TestVal::Int(0),
                TestVal::Bytes(padded(
                    native_stream(vec![0x05, 0xff, 0xff, 0xff, 0xff]),
                    320,
                )),
            ],
            vec![
                TestVal::Guid(sample_id(75)),
                TestVal::Null,
                TestVal::Int(0),
                TestVal::Bytes(padded(native_stream(vec![0x05, 2, 0, 0, 0]), 320)),
            ],
            vec![
                TestVal::Guid(sample_id(78)),
                TestVal::Guid(sample_id(101)),
                TestVal::Int(0),
                TestVal::Null,
            ],
            vec![
                TestVal::Guid(sample_id(79)),
                TestVal::Null,
                TestVal::Int(1),
                TestVal::Bytes(padded(
                    native_stream({
                        let mut value = vec![0x0a];
                        value.extend(1.5f64.to_le_bytes());
                        value
                    }),
                    320,
                )),
            ],
        ]),
    );
    db.push(
        UserTable::new(
            "HmiDynamicTable",
            966,
            5066,
            866,
            vec![
                Col::fixed("Id", 36, 16, 4, 1),
                Col::fixed("DynamicType", 56, 4, 20, 2),
                Col::fixed("ScriptHmiObjectId", 36, 16, 24, 3),
                blob_column(40, "ByteBlob"),
            ],
        )
        .with_rows(vec![
            vec![
                TestVal::Guid(sample_id(80)),
                TestVal::Int(2),
                TestVal::Guid(sample_id(60)),
                TestVal::Bytes(padded(parent_properties("OnKeyDown"), 320)),
            ],
            vec![
                TestVal::Guid(sample_id(81)),
                TestVal::Int(2),
                TestVal::Guid(sample_id(68)),
                TestVal::Bytes(padded(parent_properties("OnKeyDown"), 320)),
            ],
            vec![
                TestVal::Guid(sample_id(83)),
                TestVal::Int(2),
                TestVal::Guid(sample_id(90)),
                TestVal::Bytes(padded(parent_properties("GenerateScreen"), 320)),
            ],
            vec![
                TestVal::Guid(sample_id(84)),
                TestVal::Int(2),
                TestVal::Null,
                TestVal::Bytes(padded(parent_properties("OnKeyDown"), 320)),
            ],
        ]),
    );
    db
}

fn tag_address(data: &Database, index: usize) -> Option<TagAddress> {
    match &data.tags[index].address {
        Field::Understood(address) => Some(address.clone()),
        Field::NotUnderstood { .. } => None,
    }
}

#[test]
fn key_events_read_typed_actions_and_keep_unknown_functions() {
    let data = parse(&build(&events_tables(), 611)).unwrap();
    assert_eq!(data.events.global.len(), 1);
    assert_eq!(data.events.global[0].device, 1);
    let global = &data.events.global[0].bindings[0];
    assert_eq!(global.key_name, "F1");
    assert_eq!(global.key_code, 200);
    assert_eq!(global.edge, KeyEdge::Press);
    assert_eq!(
        global.actions,
        vec![
            Action::ActivateScreen { screen_number: 2 },
            Action::SetTagValue {
                tag: Some(0),
                tag_name: Some("Pump_Run".into()),
                address: tag_address(&data, 0),
                value: 64.0,
            },
            Action::ActivatePreviousScreen,
            Action::SetLanguage { value: -1 },
            Action::SetDeviceMode { mode: 2 },
            Action::Other {
                section: "ClearAlarmBufferProtoolLegacy".into(),
                index: 5,
            },
        ]
    );
    assert_eq!(data.events.by_screen.len(), 1);
    let main = &data.events.by_screen[0];
    assert_eq!(main.device, 1);
    assert_eq!(main.screen_number, 1);
    assert_eq!(main.screen_name, "Main");
    assert_eq!(main.bindings.len(), 1);
    assert_eq!(main.bindings[0].key_name, "F2");
    assert_eq!(
        main.bindings[0].actions,
        vec![Action::SetTagValue {
            tag: Some(1),
            tag_name: Some("Mixer_On".into()),
            address: tag_address(&data, 1),
            value: 1.5,
        }]
    );
    assert_eq!(data.events.lifecycle_not_read, 1);
    assert!(data.event_issues.is_empty(), "{:?}", data.event_issues);
}

#[test]
fn a_softkey_keycode_that_disagrees_with_its_name_is_reported_not_guessed() {
    let mut tables = events_tables();
    let items = tables
        .iter_mut()
        .find(|table| table.name == "HmiScreenItemTable")
        .unwrap();
    // The softkey object is named F1 but its typed KeyCode says F2.
    items.rows[0][7] = TestVal::Bytes(padded(keycode(210), 320));
    let data = parse(&build(&tables, 611)).unwrap();
    assert!(
        data.event_issues
            .keys()
            .any(|reason| reason.contains("Softkey_F1")
                && reason.contains("KeyCode 210")
                && reason.contains("disagreeing")),
        "{:?}",
        data.event_issues
    );
    assert_eq!(data.events.global[0].bindings[0].key_name, "F2");
}

#[test]
fn a_softkey_with_a_class_name_property_is_read() {
    let mut tables = events_tables();
    let items = tables
        .iter_mut()
        .find(|table| table.name == "HmiScreenItemTable")
        .unwrap();
    let mut class = vec![0x18, 12];
    class.extend(b"Sample.Class");
    let mut code = vec![0x05];
    code.extend(200i32.to_le_bytes());
    let blob = property_stream(&[("ComponentInfo", class), ("KeyCode", code)]);
    items.rows[0][7] = TestVal::Bytes(padded(blob, 320));
    let data = parse(&build(&tables, 611)).unwrap();
    assert!(data.event_issues.is_empty(), "{:?}", data.event_issues);
    assert_eq!(data.events.global[0].bindings[0].key_name, "F1");
}

#[test]
fn an_unknown_keycode_is_an_event_issue_and_has_no_binding() {
    let mut tables = events_tables();
    let items = tables
        .iter_mut()
        .find(|table| table.name == "HmiScreenItemTable")
        .unwrap();
    items.rows[0][7] = TestVal::Bytes(padded(keycode(999), 320));
    let data = parse(&build(&tables, 611)).unwrap();
    assert!(
        data.event_issues
            .keys()
            .any(|reason| reason.contains("Softkey_F1") && reason.contains("KeyCode 999")),
        "{:?}",
        data.event_issues
    );
    assert!(data.events.global.is_empty());
}

#[test]
fn a_blob_with_the_event_name_as_an_opaque_value_is_not_an_event() {
    let mut tables = events_tables();
    let dynamics = tables
        .iter_mut()
        .find(|table| table.name == "HmiDynamicTable")
        .unwrap();
    let mut value = vec![0xfe];
    value.extend(9u32.to_le_bytes());
    value.extend(b"OnKeyDown");
    dynamics.rows[0][3] = TestVal::Bytes(padded(property_stream(&[("Other", value)]), 320));
    let data = parse(&build(&tables, 611)).unwrap();
    assert!(data.events.global.is_empty());
    assert!(
        data.event_issues
            .keys()
            .any(|reason| reason.contains("missing ParentProperties")),
        "{:?}",
        data.event_issues
    );
}

fn tables_with_set_bit_while_key_pressed() -> Vec<UserTable> {
    let mut tables = events_tables();
    let basics = &mut tables[2];
    for (id, name, parent) in [
        (55u8, "SetBitWhileKeyPressed", None),
        (91, "Expanded_Entry", Some(60)),
        (92, "Expanded_Tag_Param", Some(91)),
        (93, "Expanded_Zero_Param", Some(91)),
    ] {
        add_basic(&mut basics.rows, id, name, parent, 0);
    }
    let system = tables
        .iter_mut()
        .find(|table| table.name == "HmiSystemFunctionTable")
        .unwrap();
    system.rows.push(vec![TestVal::Guid(sample_id(55))]);
    let entries = tables
        .iter_mut()
        .find(|table| table.name == "HmiFunctionListEntryTable")
        .unwrap();
    entries.rows.push(vec![
        TestVal::Guid(sample_id(91)),
        TestVal::Guid(sample_id(55)),
        TestVal::Int(6),
    ]);
    let params = tables
        .iter_mut()
        .find(|table| table.name == "HmiParameterInstanceTable")
        .unwrap();
    params.rows.push(vec![
        TestVal::Guid(sample_id(92)),
        TestVal::Guid(sample_id(100)),
        TestVal::Int(0),
        TestVal::Null,
    ]);
    params.rows.push(vec![
        TestVal::Guid(sample_id(93)),
        TestVal::Null,
        TestVal::Int(1),
        TestVal::Bytes(padded(native_stream(vec![0x05, 0, 0, 0, 0]), 320)),
    ]);
    tables
}

#[test]
fn set_bit_while_key_pressed_expands_to_press_set_and_release_reset() {
    let data = parse(&build(&tables_with_set_bit_while_key_pressed(), 611)).unwrap();
    let press = data
        .events
        .global
        .iter()
        .flat_map(|group| &group.bindings)
        .find(|event| event.key_name == "F1" && event.edge == KeyEdge::Press)
        .unwrap();
    let release = data
        .events
        .global
        .iter()
        .flat_map(|group| &group.bindings)
        .find(|event| event.key_name == "F1" && event.edge == KeyEdge::Release)
        .unwrap();
    let address = tag_address(&data, 0);
    assert_eq!(
        press.actions.last(),
        Some(&Action::SetBit {
            tag: Some(0),
            tag_name: Some("Pump_Run".into()),
            address: address.clone(),
        })
    );
    assert_eq!(
        release.actions,
        vec![Action::ResetBit {
            tag: Some(0),
            tag_name: Some("Pump_Run".into()),
            address,
        }]
    );
    assert!(data.event_issues.is_empty(), "{:?}", data.event_issues);
}

#[test]
fn a_null_function_id_row_is_an_empty_placeholder_not_an_action_or_issue() {
    let data = parse(&build(&events_tables(), 611)).unwrap();
    let global = &data.events.global[0].bindings[0];
    assert!(global.actions.iter().all(|action| {
        !matches!(
            action,
            Action::Other { section, .. } if section == "Entry_Placeholder"
        )
    }));
    assert_eq!(global.actions.len(), 6);
    assert!(data.event_issues.is_empty(), "{:?}", data.event_issues);
}

#[test]
fn template_keys_of_two_devices_stay_apart() {
    use crate::mdf::testdb::TestVal;
    let mut tables = events_tables();
    let basics = &mut tables[2];
    for (id, name, parent, device) in [
        (35u8, "Template", None, 2i64),
        (46, "Softkey_F1", Some(35), 2),
        (85, "Second_Global_Event", Some(46), 2),
    ] {
        add_basic(&mut basics.rows, id, name, parent, device);
    }
    let screens = tables
        .iter_mut()
        .find(|table| table.name == "HmiScreenTable")
        .unwrap();
    screens.rows.push(vec![
        TestVal::Guid(sample_id(35)),
        TestVal::Int(-1),
        TestVal::Text("Panel".into()),
        TestVal::Bytes(padded(size_properties(), 320)),
    ]);
    let items = tables
        .iter_mut()
        .find(|table| table.name == "HmiScreenItemTable")
        .unwrap();
    items.rows.push(vec![
        TestVal::Guid(sample_id(46)),
        TestVal::Text("Softkey".into()),
        TestVal::Int(0),
        TestVal::Int(0),
        TestVal::Int(0),
        TestVal::Int(30),
        TestVal::Int(20),
        TestVal::Bytes(padded(keycode(200), 320)),
    ]);
    let dynamics = tables
        .iter_mut()
        .find(|table| table.name == "HmiDynamicTable")
        .unwrap();
    dynamics.rows.push(vec![
        TestVal::Guid(sample_id(85)),
        TestVal::Int(2),
        TestVal::Guid(sample_id(68)),
        TestVal::Bytes(padded(parent_properties("OnKeyDown"), 320)),
    ]);
    let data = parse(&build(&tables, 611)).unwrap();
    assert_eq!(data.events.global.len(), 2);
    assert_eq!(data.events.global[0].device, 1);
    assert_eq!(data.events.global[1].device, 2);
    assert_eq!(data.events.global[0].bindings.len(), 1);
    assert_eq!(data.events.global[1].bindings.len(), 1);
    assert_eq!(data.events.global[1].bindings[0].key_name, "F1");
    assert!(
        data.events.global[1].bindings[0]
            .actions
            .iter()
            .any(|action| matches!(action, Action::SetTagValue { tag: Some(1), .. }))
    );
    assert!(data.event_issues.is_empty(), "{:?}", data.event_issues);
}

#[test]
fn missing_system_function_table_fails_closed_without_exposing_basic_name() {
    let mut tables = events_tables();
    tables.retain(|table| table.name != "HmiSystemFunctionTable");
    let data = parse(&build(&tables, 611)).unwrap();
    assert!(
        data.event_issues
            .keys()
            .any(|reason| reason.contains("system function table unavailable")),
        "{:?}",
        data.event_issues
    );
    for group in &data.events.global {
        assert!(group.bindings.iter().all(|b| b.actions.is_empty()));
    }
}

#[test]
fn two_scripts_of_same_key_and_edge_stay_two_bindings_in_order() {
    let mut tables = events_tables();
    add_basic(
        &mut tables[2].rows,
        86,
        "Second_Script_Same_Key",
        Some(40),
        1,
    );
    let dynamics = tables
        .iter_mut()
        .find(|table| table.name == "HmiDynamicTable")
        .unwrap();
    dynamics.rows.push(vec![
        TestVal::Guid(sample_id(86)),
        TestVal::Int(2),
        TestVal::Guid(sample_id(68)),
        TestVal::Bytes(padded(parent_properties("OnKeyDown"), 320)),
    ]);
    let data = parse(&build(&tables, 611)).unwrap();
    let bindings = &data.events.global[0].bindings;
    assert_eq!(bindings.len(), 2, "{bindings:?}");
    assert_eq!(bindings[0].key_name, "F1");
    assert_eq!(bindings[0].edge, KeyEdge::Press);
    assert_eq!(bindings[0].actions.len(), 6);
    assert_eq!(bindings[1].key_name, "F1");
    assert_eq!(bindings[1].edge, KeyEdge::Press);
    assert_eq!(bindings[1].actions.len(), 1);
    assert!(data.event_issues.is_empty(), "{:?}", data.event_issues);
}

#[test]
fn action_budget_stops_expansion_and_reports_an_issue() {
    let mut tables = events_tables();
    add_basic(
        &mut tables[2].rows,
        86,
        "Second_Script_Same_Key",
        Some(40),
        1,
    );
    let dynamics = tables
        .iter_mut()
        .find(|table| table.name == "HmiDynamicTable")
        .unwrap();
    dynamics.rows.push(vec![
        TestVal::Guid(sample_id(86)),
        TestVal::Int(2),
        TestVal::Guid(sample_id(68)),
        TestVal::Bytes(padded(parent_properties("OnKeyDown"), 320)),
    ]);
    // Verify the normal budget reads all 7 actions without issues, and a tight
    // budget caps expansion cleanly.
    let bytes = build(&tables, 611);
    let full = parse(&bytes).unwrap();
    let total_full: usize = full
        .events
        .global
        .iter()
        .flat_map(|g| &g.bindings)
        .map(|b| b.actions.len())
        .sum();
    assert_eq!(total_full, 7);
    assert!(full.event_issues.is_empty());

    // Call read_with_budget directly on the opened MDF database.
    let db = crate::project_db::mdf::Database::parse(&bytes).unwrap();
    let basic_table = db.table("HmiBasicTable").unwrap();
    let basics = super::parse_basics(&basic_table).unwrap();
    let mut warnings = Vec::new();
    let mut issues = Default::default();
    let limited = super::events::read_with_budget(
        &db,
        &basics,
        &std::collections::HashMap::new(),
        &basic_table,
        &mut warnings,
        &mut issues,
        3,
    );
    let total_limited: usize = limited
        .global
        .iter()
        .flat_map(|g| &g.bindings)
        .map(|b| b.actions.len())
        .sum();
    assert_eq!(total_limited, 3);
    assert!(
        issues
            .keys()
            .any(|reason| reason.contains("event action limit exceeded (3)")),
        "{issues:?}"
    );
}
