use super::*;

fn address(area: Area, byte: u16, bit: u16, width_bits: u16) -> Address {
    Address {
        area,
        byte,
        bit,
        width_bits,
        elements: 1,
        sub_type: if width_bits == 1 { 7 } else { 0 },
    }
}

fn member(shown: &str, byte: usize, size: usize, ty: &str) -> Member {
    Member {
        positional: shown.into(),
        shown: shown.into(),
        byte,
        bit: None,
        size,
        ty: ty.into(),
    }
}

fn mk_layout(db: u16, members: Vec<Member>) -> Layout {
    Layout {
        db,
        symbol: None,
        members,
    }
}

#[test]
fn bit_in_word_uses_big_endian_bit_numbers() {
    let layout = mk_layout(
        1,
        vec![member("W", 40, 2, "WORD"), member("D", 64, 4, "DWORD")],
    );
    let check = |byte: u16, bit: u16, expect: &str| {
        let matched = match_db_address(&address(Area::DataBlock(1), byte, bit, 1), 1, &layout);
        assert_eq!(matched.kind, MatchKind::BitInWord, "{}", matched.detail);
        assert!(matched.detail.contains(expect), "{}", matched.detail);
    };
    check(41, 0, "bit 0 inside the word");
    check(40, 0, "bit 8 inside the word");
    check(41, 7, "bit 7 inside the word");
    check(40, 7, "bit 15 inside the word");
    check(67, 0, "bit 0 inside the word");
    check(64, 0, "bit 24 inside the word");
    check(67, 7, "bit 7 inside the word");
    check(64, 3, "bit 27 inside the word");
}

#[test]
fn a_bit_outside_a_word_integer_names_no_bit_number() {
    let layout = mk_layout(
        1,
        vec![
            member("By", 0, 1, "BYTE"),
            member("Ch", 2, 1, "CHAR"),
            member("St", 5, 10, "STRING[8]"),
            member("R", 20, 4, "REAL"),
            member("A[1]", 40, 2, "INT"),
            member("B[2]", 50, 1, "BYTE"),
        ],
    );
    for (byte, bit, name) in [
        (0, 5, "By [BYTE]"),
        (2, 5, "Ch [CHAR]"),
        (6, 1, "St [STRING[8]]"),
        (22, 0, "R [REAL]"),
        (50, 3, "B[2] [BYTE]"),
    ] {
        let matched = match_db_address(&address(Area::DataBlock(1), byte, bit, 1), 1, &layout);
        assert_eq!(
            matched.kind,
            MatchKind::TagInsideWiderMember,
            "{}",
            matched.detail
        );
        assert!(matched.detail.contains(name), "{}", matched.detail);
        assert!(
            !matched.detail.contains("inside the word"),
            "{}",
            matched.detail
        );
        assert!(!matched.detail.contains("(bit "), "{}", matched.detail);
    }
    let array = match_db_address(&address(Area::DataBlock(1), 40, 0, 1), 1, &layout);
    assert_eq!(array.kind, MatchKind::BitInWord, "{}", array.detail);
    assert!(array.detail.contains("A[1] [INT]"), "{}", array.detail);
    assert!(
        array.detail.contains("bit 8 inside the word"),
        "{}",
        array.detail
    );
}

#[test]
fn tag_inside_wider_member_partial_overlap_and_no_block() {
    let layout = mk_layout(
        1,
        vec![member("W", 10, 2, "WORD"), member("D", 64, 4, "DWORD")],
    );
    for (byte, width, name) in [(65, 8, "D [DWORD]"), (64, 16, "D [DWORD]")] {
        let matched = match_db_address(&address(Area::DataBlock(1), byte, 0, width), 1, &layout);
        assert_eq!(
            matched.kind,
            MatchKind::TagInsideWiderMember,
            "{}",
            matched.detail
        );
        assert!(matched.detail.contains(name), "{}", matched.detail);
    }
    let inside_word = match_db_address(&address(Area::DataBlock(1), 10, 0, 8), 1, &layout);
    assert_eq!(
        inside_word.kind,
        MatchKind::TagInsideWiderMember,
        "{}",
        inside_word.detail
    );
    assert!(
        inside_word.detail.contains("W [WORD]"),
        "{}",
        inside_word.detail
    );

    let split = mk_layout(2, vec![member("A", 0, 2, "INT"), member("B", 2, 2, "INT")]);
    let partial = match_db_address(&address(Area::DataBlock(2), 1, 0, 16), 2, &split);
    assert_eq!(
        partial.kind,
        MatchKind::PartialOverlap,
        "{}",
        partial.detail
    );
    assert!(partial.detail.contains("A [INT]"), "{}", partial.detail);
    assert!(partial.detail.contains("B [INT]"), "{}", partial.detail);

    let wider = match_db_address(&address(Area::DataBlock(2), 0, 0, 32), 2, &split);
    assert_eq!(wider.kind, MatchKind::MemberInWiderTag, "{}", wider.detail);

    let absent = match_db_address(&address(Area::DataBlock(1), 100, 0, 16), 1, &layout);
    assert_eq!(absent.kind, MatchKind::NoBlock, "{}", absent.detail);
    assert!(absent.detail.contains("has no member"), "{}", absent.detail);
}

#[test]
fn unreadable_layout_is_said_apart_from_no_block() {
    let layouts = Layouts {
        by_db: BTreeMap::from([(1, None)]),
    };
    let unreadable = match_address(&address(Area::DataBlock(1), 0, 0, 16), &layouts);
    assert_eq!(
        unreadable.kind,
        MatchKind::UnreadableLayout,
        "{}",
        unreadable.detail
    );
    assert!(
        unreadable.detail.contains("no readable layout"),
        "{}",
        unreadable.detail
    );
    let absent = match_address(&address(Area::DataBlock(2), 0, 0, 16), &layouts);
    assert_eq!(absent.kind, MatchKind::NoBlock, "{}", absent.detail);
    assert!(absent.detail.contains("no DB2"), "{}", absent.detail);
}

#[test]
fn a_member_is_printed_once() {
    let layout = mk_layout(20, vec![member("Part.X", 0, 2, "INT")]);
    let text = member_text(&layout, &layout.members[0]);
    assert_eq!(text, "DB20.Part.X [INT] at 0..1");
    assert!(!text.contains("Part.X Part.X"), "{text}");
}

#[test]
fn text_list_values_are_formatted_and_ordered_by_number() {
    assert_eq!(text_list_value(&TextListValue::Value(2)), "value 2");
    assert_eq!(
        text_list_value(&TextListValue::Range { min: 2, max: 5 }),
        "values 2..5"
    );
    assert_eq!(
        text_list_value(&TextListValue::Range { min: 2, max: 2 }),
        "value 2"
    );
    assert_eq!(text_list_value(&TextListValue::Default), "default");
    assert_eq!(
        text_list_value(&TextListValue::Boolean(true)),
        "boolean true"
    );
    let mut values = vec![
        TextListValue::Value(10),
        TextListValue::Value(2),
        TextListValue::Range { min: 2, max: 5 },
        TextListValue::Range { min: 7, max: 9 },
        TextListValue::Value(1),
    ];
    values.sort_by_key(text_list_order);
    assert_eq!(
        values,
        [
            TextListValue::Value(1),
            TextListValue::Value(2),
            TextListValue::Range { min: 2, max: 5 },
            TextListValue::Range { min: 7, max: 9 },
            TextListValue::Value(10),
        ]
    );
}

fn empty_pdata() -> Pdata {
    use sclbench_hmi::Events;
    Pdata {
        device: "Panel".into(),
        languages: Vec::new(),
        string_count: 0,
        devices: Vec::new(),
        connections: Vec::new(),
        tags: Vec::new(),
        symbs: Vec::new(),
        text_lists: Vec::new(),
        image_lists: Vec::new(),
        area_pointers: Vec::new(),
        alarms: Vec::new(),
        screens: Vec::new(),
        screen_numbers: BTreeMap::new(),
        limits: Vec::new(),
        dynamic_links: Vec::new(),
        events: Events {
            global: Vec::new(),
            by_screen: Vec::new(),
        },
        pictures: Vec::new(),
        recipes: Vec::new(),
        system_areas: Vec::new(),
        skipped: Vec::new(),
        skipped_extras: Vec::new(),
    }
}

struct FakeProgram;

impl ProgramLayouts for FakeProgram {
    fn program_id(&self) -> &str {
        "P1"
    }
    fn layouts(&self) -> BTreeMap<u16, Option<Layout>> {
        BTreeMap::from([(1, Some(mk_layout(1, vec![member("W", 0, 2, "INT")])))])
    }
    fn block_queries(&self, _block: &str) -> Vec<QueryAddress> {
        Vec::new()
    }
}

#[test]
fn events_limits_recipes_and_tag_details_join() {
    use sclbench_hmi::{
        Action, ConnectionS7, DataType, KeyBinding, KeyEdge, LinearScale, Screen, ScreenEvents,
        TagAddress, TagType,
    };
    let mut data = empty_pdata();
    let plc = address(Area::DataBlock(1), 0, 0, 16);
    data.connections.push(ConnectionS7 {
        name: "Conn".into(),
        device_index: 0,
        network_type: 0,
        plc_address: 1,
        rack: 0,
        slot: 2,
    });
    data.tags.push(Tag {
        index: 0,
        name: "Mode".into(),
        address: TagAddress::Plc(plc.clone()),
        data_type: TagType::Plc(DataType::Int),
        scaling: Some(LinearScale {
            low: 0.0,
            high: 100.0,
        }),
        cycle_ms: 500,
        connection: Some(0),
        datalink: None,
        area_pointers: Vec::new(),
        auth_level: Some(2),
    });
    data.system_areas.push(sclbench_hmi::SystemAreaPointer {
        source: "PLC_LIFE".into(),
        record_index: 0,
        name: Some("Coordination 1".into()),
        address: plc.clone(),
    });
    data.screens.push(Screen {
        index: 2,
        name: "Main".into(),
        width: 320,
        height: 240,
        widgets: Vec::new(),
    });
    data.events.global.push(KeyBinding {
        entry: 1,
        key_name: "F1".into(),
        vk: 0x70,
        modifier: 0,
        event: 0,
        edge: KeyEdge::Press,
        slot_id: None,
        actions: vec![Action::List(vec![
            Action::SetBit {
                tag: Some(0),
                tag_name: Some("Mode".into()),
                address: Some(TagAddress::Plc(plc.clone())),
            },
            Action::SetTagValue {
                tag: Some(0),
                tag_name: Some("Mode".into()),
                address: Some(TagAddress::Plc(plc.clone())),
                value: 5.0,
            },
        ])],
    });
    data.events.by_screen.push(ScreenEvents {
        screen_index: 2,
        softkey_index: 1,
        uses_global: false,
        bindings: vec![KeyBinding {
            entry: 1,
            key_name: "F2".into(),
            vk: 0x71,
            modifier: 0,
            event: 0,
            edge: KeyEdge::Release,
            slot_id: None,
            actions: vec![Action::Protected {
                level: 2,
                inner: Box::new(Action::ResetBit {
                    tag: Some(0),
                    tag_name: Some("Mode".into()),
                    address: Some(TagAddress::Plc(plc.clone())),
                }),
            }],
        }],
    });
    data.limits.push(sclbench_hmi::Limit {
        index: 4,
        name: Some("Max".into()),
        tag: Some(0),
        value_type: 2,
        min: (-10i32) as u32,
        max: 100,
        auth_level: Some(1),
    });
    data.recipes.push(sclbench_hmi::Recipe {
        index: 7,
        element: "Temp".into(),
        tag: Some(0),
    });
    let joined = join_panel("panel", &data, &FakeProgram);
    let group = joined
        .groups
        .iter()
        .find(|group| group.address == "DB1.DBW0")
        .expect("tag address group");
    let tag_item = group
        .items
        .iter()
        .find(|item| item.source == SourceKind::Tag)
        .expect("tag item");
    assert!(
        tag_item.detail.contains("linscale(0, 100)"),
        "{}",
        tag_item.detail
    );
    assert!(
        tag_item.detail.contains("cycle 500 ms"),
        "{}",
        tag_item.detail
    );
    assert!(
        tag_item.detail.contains("auth level 2"),
        "{}",
        tag_item.detail
    );
    let system_area = group
        .items
        .iter()
        .find(|item| item.source == SourceKind::SystemArea)
        .expect("system area item");
    assert_eq!(system_area.detail, "DB1.DBW0 (inferred)");
    assert!(
        system_area.place.contains("PLC_LIFE"),
        "{}",
        system_area.place
    );
    let event_details: Vec<&str> = group
        .items
        .iter()
        .filter(|item| item.source == SourceKind::Event)
        .map(|item| item.detail.as_str())
        .collect();
    assert_eq!(
        event_details,
        [
            "SetBit (tag \"Mode\") (inferred)",
            "SetValue(5) (tag \"Mode\") (inferred)",
            "ResetBit (tag \"Mode\") (inferred) (auth level 2)",
        ]
    );
    let places: Vec<&str> = group.items.iter().map(|item| item.place.as_str()).collect();
    assert!(places.contains(&"global key \"F1\" (press)"), "{places:?}");
    assert!(
        places.contains(&"screen \"Main\" key \"F2\" (release)"),
        "{places:?}"
    );
    assert!(places.contains(&"limit [4] \"Max\""), "{places:?}");
    assert!(places.contains(&"recipe [7] \"Temp\""), "{places:?}");
    let limit = group
        .items
        .iter()
        .find(|item| item.source == SourceKind::Limit)
        .unwrap();
    assert_eq!(limit.detail, "-10..100 (inferred) (auth level 1)");
    let recipe = group
        .items
        .iter()
        .find(|item| item.source == SourceKind::Recipe)
        .unwrap();
    assert_eq!(recipe.detail, "tag \"Mode\" DB1.DBW0");
    assert!(
        group
            .items
            .iter()
            .all(|item| item.connection.as_deref() == Some("connection 0 \"Conn\"")),
        "{:?}",
        group.items
    );
    let md = markdown("panel", &[joined]);
    assert!(md.contains("SetBit (tag \"Mode\") (inferred)"), "{md}");
    assert!(md.contains("global key \"F1\" (press)"), "{md}");
    assert!(
        md.contains("limit [4] \"Max\" | -10..100 (inferred)"),
        "{md}"
    );
    assert!(
        md.contains("recipe [7] \"Temp\" | tag \"Mode\" DB1.DBW0"),
        "{md}"
    );
}

#[test]
fn wrapper_tag_is_evidence_for_the_wrapped_widget() {
    use sclbench_hmi::{
        DataType, Screen, TagAddress, TagType, Widget, WidgetKind, WidgetWrap, WidgetWrapKind,
    };
    let mut data = empty_pdata();
    let plc = address(Area::DataBlock(1), 0, 0, 16);
    data.tags.push(Tag {
        index: 0,
        name: "Pump_On".into(),
        address: TagAddress::Plc(plc.clone()),
        data_type: TagType::Plc(DataType::Int),
        scaling: None,
        cycle_ms: 500,
        connection: None,
        datalink: None,
        area_pointers: Vec::new(),
        auth_level: None,
    });
    data.screens.push(Screen {
        index: 2,
        name: "Anim".into(),
        width: 320,
        height: 240,
        widgets: vec![Widget {
            record_index: 4,
            kind: WidgetKind::ViewButtons,
            rect: None,
            caption: "A04".into(),
            captions: Vec::new(),
            tag: None,
            events: Vec::new(),
            events_not_read: Vec::new(),
            wraps: vec![WidgetWrap {
                kind: WidgetWrapKind::Visibility {
                    visible: Some(true),
                },
                tag: Some("Pump_On".into()),
                tag_index: Some(0),
                appearance: None,
                detail: None,
            }],
        }],
    });
    let joined = join_panel("panel", &data, &FakeProgram);
    let group = joined
        .groups
        .iter()
        .find(|group| group.address == "DB1.DBW0")
        .expect("wrapper tag address group");
    let item = group
        .items
        .iter()
        .find(|item| item.source == SourceKind::Widget)
        .expect("wrapper widget evidence");
    assert!(
        item.detail.contains("visible by Pump_On"),
        "{}",
        item.detail
    );
    assert!(item.detail.contains("caption \"A04\""), "{}", item.detail);
    assert!(item.place.contains("wrapper visibility"), "{}", item.place);
    assert!(item.place.contains("VIEW_BUTTONS"), "{}", item.place);
}
