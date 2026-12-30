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

fn animation_blob(kind: &str, state: &str, tag: Option<[u8; 16]>, visible: Option<u32>) -> Vec<u8> {
    let mut subtype = vec![14, kind.len() as u8];
    subtype.extend(kind.as_bytes());
    let mut dynamic_state = vec![14, state.len() as u8];
    dynamic_state.extend(state.as_bytes());
    let mut items: Vec<(&str, Vec<u8>)> = vec![
        ("HmiSubType", subtype),
        ("DynamicType", vec![0xff, 1, 1, 0, 0, 0]),
        ("DynamicState", dynamic_state),
    ];
    if let Some(id) = tag {
        let mut trigger = vec![18, 1, 0, 0, 0, 0xff, 6];
        trigger.extend([0; 20]);
        trigger.extend([1, 0x9f, 0x4b, 0x46]);
        trigger.extend(id);
        trigger.extend([0; 16]);
        items.push(("Triggers", trigger));
    }
    if let Some(value) = visible {
        let mut state = vec![0xff, 2];
        state.extend(value.to_le_bytes());
        items.push(("VisibilityState", state));
    }
    property_stream(&items)
}

#[test]
fn project_animations_attach_kind_and_tag_and_skip_switched_off() {
    let mut tables = events_tables();
    let basics = &mut tables[2];
    for (id, name) in [
        (160u8, "Anim_Appearance"),
        (161, "Anim_Visible"),
        (162, "Anim_Enable"),
        (163, "Anim_Off"),
        (164, "Anim_Unknown"),
        (165, "Anim_Unread"),
    ] {
        add_basic(&mut basics.rows, id, name, Some(44), 1);
    }
    let dynamics = tables
        .iter_mut()
        .find(|table| table.name == "HmiDynamicTable")
        .unwrap();
    let kind = "Siemens.Simatic.Hmi.Utah.Dynamics.";
    for (id, subtype, state, tag, visible) in [
        (160u8, "Appearance", "Enabled", Some(sample_id(100)), None),
        (161, "Visibility", "Enabled", Some(sample_id(101)), Some(1)),
        (162, "ControlEnable", "Enabled", Some(sample_id(100)), None),
        (163, "Appearance", "Disabled", Some(sample_id(100)), None),
        (164, "Magic", "Enabled", Some(sample_id(100)), None),
        (165, "Appearance", "Enabled", Some(sample_id(199)), None),
    ] {
        dynamics.rows.push(vec![
            TestVal::Guid(sample_id(id)),
            TestVal::Int(1),
            TestVal::Null,
            TestVal::Bytes(animation_blob(
                &format!("{kind}{subtype}"),
                state,
                tag,
                visible,
            )),
        ]);
    }
    let data = parse(&build(&tables, 611)).unwrap();
    let widget = data
        .screens
        .iter()
        .flat_map(|screen| &screen.widgets)
        .find(|widget| widget.name == "Button_1")
        .expect("button widget");
    let labels: Vec<_> = widget.animations.iter().map(|a| a.label()).collect();
    assert_eq!(
        labels,
        vec![
            "appearance by Pump_Run",
            "visible by Mixer_On",
            "enabled by Pump_Run",
            "Magic by Pump_Run",
            "appearance",
        ]
    );
    let unknown = widget
        .animations
        .iter()
        .find(|a| a.kind_label() == "Magic")
        .unwrap();
    assert!(!unknown.is_known());
    assert_eq!(unknown.tag.as_deref(), Some("Pump_Run"));
    let unread = widget.animations.iter().find(|a| a.tag.is_none()).unwrap();
    assert_eq!(unread.kind_label(), "appearance");
}

fn nrbf_string(text: &str) -> Vec<u8> {
    let mut out = vec![text.len() as u8];
    out.extend_from_slice(text.as_bytes());
    out
}

fn appearance_description_blob(
    range: bool,
    from: i32,
    to: i32,
    foreground: u32,
    background: u32,
    flashing: i32,
) -> Vec<u8> {
    let mut out = vec![0];
    out.extend_from_slice(&1i32.to_le_bytes());
    out.extend_from_slice(&(-1i32).to_le_bytes());
    out.extend_from_slice(&1i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.push(5);
    out.extend_from_slice(&1i32.to_le_bytes());
    out.extend(nrbf_string("A"));
    out.extend_from_slice(&6i32.to_le_bytes());
    for name in [
        "range",
        "rangeFrom",
        "rangeTo",
        "foreColor",
        "backColor",
        "flashingType",
    ] {
        out.extend(nrbf_string(name));
    }
    out.extend_from_slice(&[0, 0, 0, 4, 4, 4]);
    out.extend_from_slice(&[1, 8, 8]);
    for name in ["C", "C", "F"] {
        out.extend(nrbf_string(name));
        out.extend_from_slice(&0i32.to_le_bytes());
    }
    out.extend_from_slice(&0i32.to_le_bytes());
    out.push(u8::from(range));
    out.extend_from_slice(&from.to_le_bytes());
    out.extend_from_slice(&to.to_le_bytes());
    out.push(5);
    out.extend_from_slice(&(-4i32).to_le_bytes());
    out.extend(nrbf_string("C"));
    out.extend_from_slice(&1i32.to_le_bytes());
    out.extend(nrbf_string("value"));
    out.extend_from_slice(&[0, 9]);
    out.extend_from_slice(&0i32.to_le_bytes());
    let color = |rgb: u32| u64::from(0xff00_0000 | (rgb & 0x00ff_ffff));
    out.extend_from_slice(&color(foreground).to_le_bytes());
    out.push(1);
    out.extend_from_slice(&(-5i32).to_le_bytes());
    out.extend_from_slice(&(-4i32).to_le_bytes());
    out.extend_from_slice(&color(background).to_le_bytes());
    out.push(5);
    out.extend_from_slice(&(-6i32).to_le_bytes());
    out.extend(nrbf_string("F"));
    out.extend_from_slice(&1i32.to_le_bytes());
    out.extend(nrbf_string("value__"));
    out.extend_from_slice(&[0, 8]);
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&flashing.to_le_bytes());
    out.push(11);
    out
}

fn appearance_properties(
    data_type: &str,
    bit_position: Option<u32>,
    rows: &[(bool, i32, i32, u32, u32, i32)],
) -> Vec<u8> {
    let mut descriptions = vec![0x12];
    descriptions.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    for &(range, from, to, foreground, background, flashing) in rows {
        let blob = appearance_description_blob(range, from, to, foreground, background, flashing);
        descriptions.push(0xfe);
        descriptions.extend_from_slice(&(blob.len() as u32).to_le_bytes());
        descriptions.extend_from_slice(&blob);
    }
    let mut items: Vec<(&str, Vec<u8>)> = vec![
        ("HmiSubType", {
            let full = "Siemens.Simatic.Hmi.Utah.Dynamics.Appearance";
            let mut value = vec![14, full.len() as u8];
            value.extend_from_slice(full.as_bytes());
            value
        }),
        ("DynamicType", vec![0xff, 1, 1, 0, 0, 0]),
        ("DynamicState", {
            let state = "Enabled";
            let mut value = vec![14, state.len() as u8];
            value.extend_from_slice(state.as_bytes());
            value
        }),
        ("Trigger", Vec::new()),
        ("AppearanceDataType", {
            let mut value = vec![14, data_type.len() as u8];
            value.extend_from_slice(data_type.as_bytes());
            value
        }),
        ("AppearanceDescriptions", descriptions),
    ];
    items.retain(|(name, _)| *name != "Trigger");
    if let Some(position) = bit_position {
        let mut value = vec![0x05];
        value.extend_from_slice(&position.to_le_bytes());
        items.push(("AppearanceBitPosition", value));
    }
    let mut trigger = vec![18, 1, 0, 0, 0, 0xff, 6];
    trigger.extend([0; 20]);
    trigger.extend([1, 0x9f, 0x4b, 0x46]);
    trigger.extend(sample_id(100));
    trigger.extend([0; 16]);
    items.push(("Triggers", trigger));
    property_stream(&items)
}

fn add_project_detail(tables: &mut [UserTable], id: u8, name: &str, properties: Vec<u8>) {
    add_basic(&mut tables[2].rows, id, name, Some(44), 1);
    let dynamics = tables
        .iter_mut()
        .find(|table| table.name == "HmiDynamicTable")
        .unwrap();
    let needed = properties.len();
    if let Some(column) = dynamics.columns.iter_mut().find(|c| c.name == "ByteBlob") {
        column.length = column.length.max(needed);
    }
    dynamics.rows.push(vec![
        TestVal::Guid(sample_id(id)),
        TestVal::Int(1),
        TestVal::Null,
        TestVal::Bytes(properties),
    ]);
}

#[test]
fn project_appearance_reads_type_rows_colours_and_flashing() {
    let mut tables = events_tables();
    add_project_detail(
        &mut tables,
        170,
        "Anim_Appearance_Detail",
        appearance_properties(
            "Integer",
            None,
            &[(true, -10, 0, 0x00112233, 0x00445566, 2)],
        ),
    );
    let data = parse(&build(&tables, 611)).unwrap();
    let widget = data
        .screens
        .iter()
        .flat_map(|screen| &screen.widgets)
        .find(|widget| widget.name == "Button_1")
        .expect("appearance widget");
    let animation = &widget.animations[0];
    assert_eq!(animation.label(), "appearance by Pump_Run");
    assert_eq!(
        animation.appearance,
        Some(crate::AppearanceDetail::Known(crate::Appearance {
            kind: crate::AppearanceKind::Integer,
            rows: vec![crate::AppearanceRow {
                from: -10,
                to: 0,
                foreground: 0x00112233,
                background: 0x00445566,
                flashing: true,
            }],
        }))
    );
}

#[test]
fn project_appearance_bit_position_other_than_zero_is_unread_with_its_reason() {
    let mut tables = events_tables();
    add_project_detail(
        &mut tables,
        171,
        "Anim_Appearance_Bit",
        appearance_properties("Bit", Some(2), &[]),
    );
    let data = parse(&build(&tables, 611)).unwrap();
    let animation = &data
        .screens
        .iter()
        .flat_map(|screen| &screen.widgets)
        .find(|widget| widget.name == "Button_1")
        .unwrap()
        .animations[0];
    assert_eq!(
        animation.appearance,
        Some(crate::AppearanceDetail::Unread("bit position 2".into()))
    );
}

#[test]
fn project_appearance_unread_description_keeps_the_animation_and_names_reason() {
    let mut tables = events_tables();
    let items: Vec<(&str, Vec<u8>)> = vec![
        ("HmiSubType", {
            let full = "Siemens.Simatic.Hmi.Utah.Dynamics.Appearance";
            let mut value = vec![14, full.len() as u8];
            value.extend_from_slice(full.as_bytes());
            value
        }),
        ("DynamicType", vec![0xff, 1, 1, 0, 0, 0]),
        ("DynamicState", {
            let state = "Enabled";
            let mut value = vec![14, state.len() as u8];
            value.extend_from_slice(state.as_bytes());
            value
        }),
        ("AppearanceDataType", {
            let text = "Integer";
            let mut value = vec![14, text.len() as u8];
            value.extend_from_slice(text.as_bytes());
            value
        }),
        // One serialized description that stops inside its stream header.
        (
            "AppearanceDescriptions",
            vec![0x12, 1, 0, 0, 0, 0xfe, 4, 0, 0, 0, 0, 1, 0, 0],
        ),
    ];
    add_project_detail(
        &mut tables,
        172,
        "Anim_Appearance_Broken",
        property_stream(&items),
    );
    let data = parse(&build(&tables, 611)).unwrap();
    let animation = &data
        .screens
        .iter()
        .flat_map(|screen| &screen.widgets)
        .find(|widget| widget.name == "Button_1")
        .unwrap()
        .animations[0];
    match &animation.appearance {
        Some(crate::AppearanceDetail::Unread(reason)) => {
            assert!(
                reason.contains("appearance description") && reason.contains("truncated"),
                "reason: {reason}"
            );
        }
        other => panic!("expected unread appearance, got {other:?}"),
    }
}

fn animation_text(code: u8, text: &str) -> Vec<u8> {
    let mut value = vec![code, text.len() as u8];
    value.extend_from_slice(text.as_bytes());
    value
}

fn animation_wide_int(value: i128) -> Vec<u8> {
    let mut out = vec![0x0b];
    out.extend_from_slice(&value.to_le_bytes());
    out
}

fn movement_type_blob(value: i32) -> Vec<u8> {
    let mut out = vec![0];
    out.extend_from_slice(&1i32.to_le_bytes());
    out.extend_from_slice(&(-1i32).to_le_bytes());
    out.extend_from_slice(&1i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.push(5);
    out.extend_from_slice(&1i32.to_le_bytes());
    let name = "Test.MovementType";
    out.push(name.len() as u8);
    out.extend_from_slice(name.as_bytes());
    out.extend_from_slice(&1i32.to_le_bytes());
    let member = "value__";
    out.push(member.len() as u8);
    out.extend_from_slice(member.as_bytes());
    out.push(0);
    out.push(8);
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&value.to_le_bytes());
    out.push(11);
    out
}

fn detail_animation_properties(subtype: &str, extra: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let full = format!("Siemens.Simatic.Hmi.Utah.Dynamics.{subtype}");
    let mut items: Vec<(&str, Vec<u8>)> = vec![
        ("HmiSubType", animation_text(14, &full)),
        ("DynamicType", vec![0xff, 1, 1, 0, 0, 0]),
        ("DynamicState", animation_text(14, "Enabled")),
    ];
    for (name, value) in extra {
        items.push((name, value.clone()));
    }
    let mut trigger = vec![18, 1, 0, 0, 0, 0xff, 6];
    trigger.extend([0; 20]);
    trigger.extend([1, 0x9f, 0x4b, 0x46]);
    trigger.extend(sample_id(100));
    trigger.extend([0; 16]);
    items.push(("Triggers", trigger));
    property_stream(&items)
}

#[test]
fn project_visibility_detail_is_read() {
    let mut tables = events_tables();
    add_project_detail(
        &mut tables,
        170,
        "Anim_Visibility_Detail",
        detail_animation_properties(
            "Visibility",
            &[
                ("VisibilityState", vec![0xff, 2, 1, 0, 0, 0]),
                ("DataType", animation_text(0x0e, "Integer")),
                ("Startvalue", animation_wide_int(-10)),
                ("Endvalue", animation_wide_int(0)),
                ("BitPosition", {
                    let mut value = vec![0x05];
                    value.extend_from_slice(&0u32.to_le_bytes());
                    value
                }),
            ],
        ),
    );
    let data = parse(&build(&tables, 611)).unwrap();
    let animation = &data
        .screens
        .iter()
        .flat_map(|screen| &screen.widgets)
        .find(|widget| widget.name == "Button_1")
        .unwrap()
        .animations[0];
    assert_eq!(animation.label(), "visible by Pump_Run");
    assert_eq!(
        animation.detail,
        Some(crate::AnimationDetail::Visibility(
            crate::VisibilityDetail::Known(crate::Visibility {
                visible: true,
                from: -10,
                to: 0,
            })
        ))
    );
}

#[test]
fn project_enable_detail_is_read() {
    let mut tables = events_tables();
    add_project_detail(
        &mut tables,
        171,
        "Anim_Enable_Detail",
        detail_animation_properties(
            "ControlEnable",
            &[
                ("ControlEnableState", vec![0xff, 5, 1, 0, 0, 0]),
                ("DataType", animation_text(0x0e, "Integer")),
                ("Startvalue", animation_wide_int(1)),
                ("Endvalue", animation_wide_int(1)),
            ],
        ),
    );
    let data = parse(&build(&tables, 611)).unwrap();
    let animation = &data
        .screens
        .iter()
        .flat_map(|screen| &screen.widgets)
        .find(|widget| widget.name == "Button_1")
        .unwrap()
        .animations[0];
    assert_eq!(animation.label(), "enabled by Pump_Run");
    assert_eq!(
        animation.detail,
        Some(crate::AnimationDetail::Enable(crate::EnableDetail::Known {
            enabled: true,
            from: 1,
            to: 1,
        }))
    );
}

#[test]
fn project_movement_detail_is_read() {
    let mut tables = events_tables();
    let blob = movement_type_blob(2);
    let mut movement_type = vec![0xfe];
    movement_type.extend_from_slice(&(blob.len() as u32).to_le_bytes());
    movement_type.extend_from_slice(&blob);
    add_project_detail(
        &mut tables,
        172,
        "Anim_Movement_Detail",
        detail_animation_properties(
            "MovementVertical",
            &[
                ("Startvalue", animation_wide_int(0)),
                ("Endvalue", animation_wide_int(1)),
                ("XPositionDifference", animation_wide_int(0)),
                ("YPositionDifference", animation_wide_int(95)),
                ("MovementType", movement_type),
            ],
        ),
    );
    let data = parse(&build(&tables, 611)).unwrap();
    let animation = &data
        .screens
        .iter()
        .flat_map(|screen| &screen.widgets)
        .find(|widget| widget.name == "Button_1")
        .unwrap()
        .animations[0];
    assert_eq!(animation.label(), "moves by Pump_Run");
    assert_eq!(
        animation.detail,
        Some(crate::AnimationDetail::Movement(
            crate::MovementDetail::Known {
                from: 0,
                to: 1,
                dx: 0,
                dy: 95,
            }
        ))
    );
}

#[test]
fn project_movement_other_kind_is_unproven_with_kind_named() {
    let mut tables = events_tables();
    add_project_detail(
        &mut tables,
        173,
        "Anim_Movement_Other",
        detail_animation_properties("MovementHorizontal", &[]),
    );
    let data = parse(&build(&tables, 611)).unwrap();
    let animation = &data
        .screens
        .iter()
        .flat_map(|screen| &screen.widgets)
        .find(|widget| widget.name == "Button_1")
        .unwrap()
        .animations[0];
    assert_eq!(
        animation.detail,
        Some(crate::AnimationDetail::Movement(
            crate::MovementDetail::Unproven("movement kind MovementHorizontal not proven".into())
        ))
    );
}

#[test]
fn project_visibility_data_type_bit_is_unread_with_a_reason() {
    let mut tables = events_tables();
    add_project_detail(
        &mut tables,
        174,
        "Anim_Visibility_Bit",
        detail_animation_properties(
            "Visibility",
            &[
                ("VisibilityState", vec![0xff, 2, 1, 0, 0, 0]),
                ("DataType", animation_text(0x0e, "Bit")),
                ("Startvalue", animation_wide_int(0)),
                ("Endvalue", animation_wide_int(0)),
            ],
        ),
    );
    let data = parse(&build(&tables, 611)).unwrap();
    let animation = &data
        .screens
        .iter()
        .flat_map(|screen| &screen.widgets)
        .find(|widget| widget.name == "Button_1")
        .unwrap()
        .animations[0];
    assert_eq!(
        animation.detail,
        Some(crate::AnimationDetail::Visibility(
            crate::VisibilityDetail::Unread("visibility data type Bit".into())
        ))
    );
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

fn events_tables_with_bit_in_tag_actions() -> Vec<UserTable> {
    let mut tables = events_tables();
    let basics = &mut tables[2];
    for (id, name, parent) in [
        (134, "SetBitInTag", None),
        (135, "ResetBitInTag", None),
        (136, "InvertBitInTag", None),
        (144, "Entry_10", Some(60)),
        (145, "Entry_11", Some(60)),
        (146, "Entry_12", Some(60)),
        (164, "Param_13", Some(144)),
        (165, "Param_14", Some(144)),
        (166, "Param_15", Some(145)),
        (167, "Param_16", Some(145)),
        (168, "Param_17", Some(146)),
        (169, "Param_18", Some(146)),
    ] {
        add_basic(&mut basics.rows, id, name, parent, 0);
    }
    let system = tables
        .iter_mut()
        .find(|table| table.name == "HmiSystemFunctionTable")
        .unwrap();
    for id in [134u8, 135, 136] {
        system.rows.push(vec![TestVal::Guid(sample_id(id))]);
    }
    let entries = tables
        .iter_mut()
        .find(|table| table.name == "HmiFunctionListEntryTable")
        .unwrap();
    for (entry, function, position) in [(144, 134, 10), (145, 135, 11), (146, 136, 12)] {
        entries.rows.push(vec![
            TestVal::Guid(sample_id(entry)),
            TestVal::Guid(sample_id(function)),
            TestVal::Int(position),
        ]);
    }
    let params = tables
        .iter_mut()
        .find(|table| table.name == "HmiParameterInstanceTable")
        .unwrap();
    let object = |param: u8, tag: u8, position: i64| {
        vec![
            TestVal::Guid(sample_id(param)),
            TestVal::Guid(sample_id(tag)),
            TestVal::Int(position),
            TestVal::Null,
        ]
    };
    let native = |param: u8, position: i64, value: Vec<u8>| {
        vec![
            TestVal::Guid(sample_id(param)),
            TestVal::Null,
            TestVal::Int(position),
            TestVal::Bytes(padded(native_stream(value), 320)),
        ]
    };
    for row in [
        object(164, 101, 0),
        native(165, 1, vec![0x05, 3, 0, 0, 0]),
        object(166, 101, 0),
        native(167, 1, vec![0x05, 5, 0, 0, 0]),
        object(168, 101, 0),
        native(169, 1, vec![0x09, 3, 0, 0, 0]),
    ] {
        params.rows.push(row);
    }
    tables
}

fn events_tables_with_bad_key_actions() -> Vec<UserTable> {
    let mut tables = events_tables();
    let basics = &mut tables[2];
    for (id, name, parent) in [
        (134u8, "SetBitInTag", None),
        (137, "IncreaseValue", None),
        (149, "Entry_Missing_Bit", Some(60)),
        (150, "Entry_Missing_Step", Some(60)),
        (151, "Entry_Object_Bit", Some(60)),
        (152, "Entry_Object_Step", Some(60)),
        (174, "Param_23", Some(149)),
        (175, "Param_24", Some(150)),
        (176, "Param_25", Some(151)),
        (177, "Param_26", Some(151)),
        (178, "Param_27", Some(152)),
        (179, "Param_28", Some(152)),
    ] {
        add_basic(&mut basics.rows, id, name, parent, 0);
    }
    let system = tables
        .iter_mut()
        .find(|table| table.name == "HmiSystemFunctionTable")
        .unwrap();
    for id in [134u8, 137] {
        system.rows.push(vec![TestVal::Guid(sample_id(id))]);
    }
    let entries = tables
        .iter_mut()
        .find(|table| table.name == "HmiFunctionListEntryTable")
        .unwrap();
    for (entry, function, position) in [
        (149u8, 134u8, 7),
        (150, 137, 8),
        (151, 134, 9),
        (152, 137, 10),
    ] {
        entries.rows.push(vec![
            TestVal::Guid(sample_id(entry)),
            TestVal::Guid(sample_id(function)),
            TestVal::Int(position),
        ]);
    }
    let params = tables
        .iter_mut()
        .find(|table| table.name == "HmiParameterInstanceTable")
        .unwrap();
    let object = |param: u8, tag: u8, position: i64| {
        vec![
            TestVal::Guid(sample_id(param)),
            TestVal::Guid(sample_id(tag)),
            TestVal::Int(position),
            TestVal::Null,
        ]
    };
    for row in [
        object(174, 101, 0),
        object(175, 100, 0),
        object(176, 101, 0),
        object(177, 100, 1),
        object(178, 100, 0),
        object(179, 101, 1),
    ] {
        params.rows.push(row);
    }
    tables
}

fn events_tables_with_unary_bit_actions() -> Vec<UserTable> {
    let mut tables = events_tables();
    let basics = &mut tables[2];
    for (id, name, parent) in [
        (131u8, "SetBit", None),
        (132, "ResetBit", None),
        (133, "InvertBit", None),
        (141, "Entry_7", Some(60)),
        (142, "Entry_8", Some(60)),
        (143, "Entry_9", Some(60)),
        (161, "Param_10", Some(141)),
        (162, "Param_11", Some(142)),
        (163, "Param_12", Some(143)),
    ] {
        add_basic(&mut basics.rows, id, name, parent, 0);
    }
    let system = tables
        .iter_mut()
        .find(|table| table.name == "HmiSystemFunctionTable")
        .unwrap();
    for id in 131u8..=133 {
        system.rows.push(vec![TestVal::Guid(sample_id(id))]);
    }
    let entries = tables
        .iter_mut()
        .find(|table| table.name == "HmiFunctionListEntryTable")
        .unwrap();
    for (entry, function, position) in [(141u8, 131u8, 7), (142, 132, 8), (143, 133, 9)] {
        entries.rows.push(vec![
            TestVal::Guid(sample_id(entry)),
            TestVal::Guid(sample_id(function)),
            TestVal::Int(position),
        ]);
    }
    let params = tables
        .iter_mut()
        .find(|table| table.name == "HmiParameterInstanceTable")
        .unwrap();
    for (param, tag) in [(161u8, 101u8), (162, 101), (163, 101)] {
        params.rows.push(vec![
            TestVal::Guid(sample_id(param)),
            TestVal::Guid(sample_id(tag)),
            TestVal::Int(0),
            TestVal::Null,
        ]);
    }
    tables
}

#[test]
fn key_actions_decode_unary_bit_functions() {
    let data = parse(&build(&events_tables_with_unary_bit_actions(), 611)).unwrap();
    let actions = &data.events.global[0].bindings[0].actions;
    let mixer = tag_address(&data, 1);
    assert_eq!(
        &actions[6..9],
        &[
            Action::SetBit {
                tag: Some(1),
                tag_name: Some("Mixer_On".into()),
                address: mixer.clone(),
            },
            Action::ResetBit {
                tag: Some(1),
                tag_name: Some("Mixer_On".into()),
                address: mixer.clone(),
            },
            Action::InvertBit {
                tag: Some(1),
                tag_name: Some("Mixer_On".into()),
                address: mixer,
            },
        ]
    );
    assert!(data.event_issues.is_empty(), "{:?}", data.event_issues);
}

#[test]
fn key_actions_decode_bit_in_tag_functions() {
    let data = parse(&build(&events_tables_with_bit_in_tag_actions(), 611)).unwrap();
    let actions = &data.events.global[0].bindings[0].actions;
    let mixer = tag_address(&data, 1);
    assert_eq!(
        &actions[6..9],
        &[
            Action::SetBitInTag {
                tag: Some(1),
                tag_name: Some("Mixer_On".into()),
                address: mixer.clone(),
                bit: 3,
            },
            Action::ResetBitInTag {
                tag: Some(1),
                tag_name: Some("Mixer_On".into()),
                address: mixer.clone(),
                bit: 5,
            },
            Action::InvertBitInTag {
                tag: Some(1),
                tag_name: Some("Mixer_On".into()),
                address: mixer,
                bit: 3,
            },
        ]
    );
    assert!(data.event_issues.is_empty(), "{:?}", data.event_issues);
}

fn events_tables_with_counter_actions() -> Vec<UserTable> {
    let mut tables = events_tables();
    let basics = &mut tables[2];
    for (id, name, parent) in [
        (137u8, "IncreaseValue", None),
        (138, "DecreaseValue", None),
        (147, "Entry_13", Some(60)),
        (148, "Entry_14", Some(60)),
        (170, "Param_19", Some(147)),
        (171, "Param_20", Some(147)),
        (172, "Param_21", Some(148)),
        (173, "Param_22", Some(148)),
    ] {
        add_basic(&mut basics.rows, id, name, parent, 0);
    }
    let system = tables
        .iter_mut()
        .find(|table| table.name == "HmiSystemFunctionTable")
        .unwrap();
    for id in [137u8, 138] {
        system.rows.push(vec![TestVal::Guid(sample_id(id))]);
    }
    let entries = tables
        .iter_mut()
        .find(|table| table.name == "HmiFunctionListEntryTable")
        .unwrap();
    for (entry, function, position) in [(147u8, 137u8, 7), (148, 138, 8)] {
        entries.rows.push(vec![
            TestVal::Guid(sample_id(entry)),
            TestVal::Guid(sample_id(function)),
            TestVal::Int(position),
        ]);
    }
    let params = tables
        .iter_mut()
        .find(|table| table.name == "HmiParameterInstanceTable")
        .unwrap();
    let object = |param: u8, tag: u8, position: i64| {
        vec![
            TestVal::Guid(sample_id(param)),
            TestVal::Guid(sample_id(tag)),
            TestVal::Int(position),
            TestVal::Null,
        ]
    };
    let native = |param: u8, position: i64, value: Vec<u8>| {
        vec![
            TestVal::Guid(sample_id(param)),
            TestVal::Null,
            TestVal::Int(position),
            TestVal::Bytes(padded(native_stream(value), 320)),
        ]
    };
    for row in [
        object(170, 100, 0),
        native(171, 1, vec![0x05, 2, 0, 0, 0]),
        object(172, 100, 0),
        native(173, 1, vec![0x05, 3, 0, 0, 0]),
    ] {
        params.rows.push(row);
    }
    tables
}

#[test]
fn key_actions_decode_counter_functions() {
    let data = parse(&build(&events_tables_with_counter_actions(), 611)).unwrap();
    let actions = &data.events.global[0].bindings[0].actions;
    let pump = tag_address(&data, 0);
    assert_eq!(
        &actions[6..8],
        &[
            Action::IncreaseValue {
                tag: Some(0),
                tag_name: Some("Pump_Run".into()),
                address: pump.clone(),
                step: 2,
            },
            Action::DecreaseValue {
                tag: Some(0),
                tag_name: Some("Pump_Run".into()),
                address: pump,
                step: 3,
            },
        ]
    );
    assert!(data.event_issues.is_empty(), "{:?}", data.event_issues);
}

#[test]
fn missing_or_nonconstant_action_parameters_stay_unread_with_reasons() {
    let data = parse(&build(&events_tables_with_bad_key_actions(), 611)).unwrap();
    let actions = &data.events.global[0].bindings[0].actions;
    assert_eq!(
        &actions[6..],
        &[
            Action::Other {
                section: "SetBitInTag".into(),
                index: 7,
            },
            Action::Other {
                section: "IncreaseValue".into(),
                index: 8,
            },
            Action::Other {
                section: "SetBitInTag".into(),
                index: 9,
            },
            Action::Other {
                section: "IncreaseValue".into(),
                index: 10,
            },
        ]
    );
    for reason in [
        "event function SetBitInTag: missing bit number",
        "event function IncreaseValue: missing step",
        "event function SetBitInTag: bit number is not a constant",
        "event function IncreaseValue: step is not a constant",
    ] {
        assert!(
            data.event_issues.keys().any(|issue| issue == reason),
            "missing {reason:?} in {:?}",
            data.event_issues
        );
    }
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
    assert_eq!(
        data.events.item_scripts_not_read,
        vec![ItemScriptNotRead {
            device: 1,
            screen_number: 1,
            screen_name: "Main".into(),
            item_name: "Button_1".into(),
            event_name: Some("OnKeyDown".into()),
        }]
    );
    assert!(data.events.item_scripts_known);
    assert!(data.event_issues.is_empty(), "{:?}", data.event_issues);
}

#[test]
fn a_refused_softkey_script_is_not_counted_as_a_button() {
    let mut tables = events_tables();
    let items = tables
        .iter_mut()
        .find(|table| table.name == "HmiScreenItemTable")
        .unwrap();
    items.rows[1][7] = TestVal::Bytes(padded(keycode(999), 320));
    let data = parse(&build(&tables, 611)).unwrap();
    assert!(
        data.event_issues
            .keys()
            .any(|reason| reason.contains("Softkey_F2") && reason.contains("KeyCode 999")),
        "{:?}",
        data.event_issues
    );
    assert_eq!(data.events.item_scripts_not_read.len(), 1);
    assert_eq!(data.events.item_scripts_not_read[0].item_name, "Button_1");
}

#[test]
fn an_unreadable_button_script_blob_counts_with_its_reason() {
    let mut tables = events_tables();
    let dynamics = tables
        .iter_mut()
        .find(|table| table.name == "HmiDynamicTable")
        .unwrap();
    dynamics.rows[3][3] = TestVal::Bytes(Vec::new());
    let data = parse(&build(&tables, 611)).unwrap();
    assert_eq!(data.events.item_scripts_not_read.len(), 1);
    let row = &data.events.item_scripts_not_read[0];
    assert_eq!(row.item_name, "Button_1");
    assert_eq!(row.event_name, None);
    assert!(
        data.event_issues
            .keys()
            .any(|reason| reason.contains("event script:")),
        "{:?}",
        data.event_issues
    );
}

#[test]
fn a_script_with_an_unattributed_parent_makes_the_count_unknown() {
    let mut tables = events_tables();
    let basics = &mut tables[2];
    let row = basics
        .rows
        .iter_mut()
        .find(|row| matches!(&row[1], TestVal::Text(name) if name == "Button_Event"))
        .unwrap();
    row[5] = TestVal::Guid(sample_id(99));
    let data = parse(&build(&tables, 611)).unwrap();
    assert!(!data.events.item_scripts_known);
    assert!(data.events.item_scripts_not_read.is_empty());
    assert!(
        data.event_issues
            .keys()
            .any(|reason| reason.contains("parent is not a screen or screen item")),
        "{:?}",
        data.event_issues
    );
}

#[test]
fn a_refused_script_row_makes_the_count_unknown() {
    let mut tables = events_tables();
    let dynamics = tables
        .iter_mut()
        .find(|table| table.name == "HmiDynamicTable")
        .unwrap();
    dynamics.rows[3][0] = TestVal::Null;
    let data = parse(&build(&tables, 611)).unwrap();
    assert!(!data.events.item_scripts_known);
    assert!(data.events.item_scripts_not_read.is_empty());
    assert!(
        data.event_issues
            .keys()
            .any(|reason| reason.contains("invalid HmiDynamicTable.Id")),
        "{:?}",
        data.event_issues
    );
}

#[test]
fn an_inactive_script_row_is_not_a_drop() {
    let mut tables = events_tables();
    let basics = &mut tables[2];
    let row = basics
        .rows
        .iter_mut()
        .find(|row| matches!(&row[1], TestVal::Text(name) if name == "Button_Event"))
        .unwrap();
    row[2] = TestVal::Bool(true);
    let data = parse(&build(&tables, 611)).unwrap();
    assert!(data.events.item_scripts_known);
    assert!(data.events.item_scripts_not_read.is_empty());
}

#[test]
fn a_missing_dynamic_table_leaves_the_button_event_count_unknown() {
    let mut tables = events_tables();
    tables.retain(|table| table.name != "HmiDynamicTable");
    let data = parse(&build(&tables, 611)).unwrap();
    assert!(!data.events.item_scripts_known);
    assert!(data.events.item_scripts_not_read.is_empty());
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

fn item_event_tables(event: &str) -> Vec<UserTable> {
    let mut tables = events_tables();
    let dynamics = tables
        .iter_mut()
        .find(|table| table.name == "HmiDynamicTable")
        .unwrap();
    let row = dynamics
        .rows
        .iter_mut()
        .find(|row| matches!(&row[0], TestVal::Guid(id) if *id == sample_id(84)))
        .unwrap();
    row[2] = TestVal::Guid(sample_id(60));
    row[3] = TestVal::Bytes(padded(parent_properties(event), 320));
    tables
}

#[test]
fn item_events_decode_every_supported_name_in_order() {
    for event in [
        "OnClick",
        "OnButtonDown",
        "OnButtonUp",
        "OnFinishInput",
        "SelectField",
        "Changed",
    ] {
        let data = parse(&build(&item_event_tables(event), 611)).unwrap();
        assert!(
            data.event_issues.is_empty(),
            "{event}: {:?}",
            data.event_issues
        );
        assert!(data.events.item_scripts_known);
        let rows: Vec<_> = data
            .events
            .item_events
            .iter()
            .filter(|row| row.item_name == "Button_1")
            .collect();
        assert_eq!(rows.len(), 1, "{event}: {:?}", data.events.item_events);
        let row = rows[0];
        assert_eq!(row.device, 1);
        assert_eq!(row.screen_number, 1);
        assert_eq!(row.screen_name, "Main");
        assert_eq!(row.event_name, event);
        assert_eq!(row.actions.len(), 6);
        assert_eq!(row.actions, data.events.global[0].bindings[0].actions);
    }
}

#[test]
fn an_unsupported_item_event_stays_in_item_scripts_not_read() {
    let data = parse(&build(&item_event_tables("OnKeyDown"), 611)).unwrap();
    assert!(data.events.item_events.is_empty());
    assert!(data.events.item_scripts_known);
    assert_eq!(data.events.item_scripts_not_read.len(), 1);
    let row = &data.events.item_scripts_not_read[0];
    assert_eq!(row.device, 1);
    assert_eq!(row.screen_number, 1);
    assert_eq!(row.screen_name, "Main");
    assert_eq!(row.item_name, "Button_1");
    assert_eq!(row.event_name.as_deref(), Some("OnKeyDown"));
}

#[test]
fn set_bit_while_key_pressed_on_a_button_expands_to_press_and_release() {
    let mut tables = tables_with_set_bit_while_key_pressed();
    let dynamics = tables
        .iter_mut()
        .find(|table| table.name == "HmiDynamicTable")
        .unwrap();
    let row = dynamics
        .rows
        .iter_mut()
        .find(|row| matches!(&row[0], TestVal::Guid(id) if *id == sample_id(84)))
        .unwrap();
    row[2] = TestVal::Guid(sample_id(60));
    row[3] = TestVal::Bytes(padded(parent_properties("OnButtonDown"), 320));
    let data = parse(&build(&tables, 611)).unwrap();
    assert!(data.event_issues.is_empty(), "{:?}", data.event_issues);
    let rows: Vec<_> = data
        .events
        .item_events
        .iter()
        .filter(|row| row.item_name == "Button_1")
        .collect();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[0].event_name, "OnButtonDown");
    assert!(matches!(
        rows[0].actions.last(),
        Some(Action::SetBit {
            tag_name: Some(name),
            ..
        }) if name == "Pump_Run"
    ));
    assert_eq!(rows[1].event_name, "OnButtonUp");
    assert_eq!(
        rows[1].actions,
        vec![Action::ResetBit {
            tag: Some(0),
            tag_name: Some("Pump_Run".into()),
            address: tag_address(&data, 0),
        }]
    );
    assert!(data.events.item_scripts_not_read.is_empty());
}
