//! Synthetic-bytes tests of the whole parse: container, strings, tags,
//! alarm area pointers in both orders, a compressed screen, security
//! sections and truncation at every length.

pub(crate) mod testfile;

use crate::testfile::*;
use crate::{
    BindingVia, Container, DataType, Pdata, TextListValue, WidgetDataType, WidgetKind, nearby_label,
};

const VAR_ID: u16 = 1;
const DATALINK_ID: u16 = 2;
const LINSCALE_ID: u16 = 3;
const STRINGSTORE_ID: u16 = 4;
const AREAPTR_ID: u16 = 5;
const HANDLER_ID: u16 = 6;
const EVENT_ID: u16 = 7;
const SCREEN_ID: u16 = 8;
const SYMB_ID: u16 = 9;
const VIEW_OUT_ID: u16 = 10;
const VIEW_IN_ID: u16 = 11;
const RECVAR_ID: u16 = 12;
const DEVICE_ID: u16 = 13;
const CONNECTION_ID: u16 = 14;

#[test]
fn container_and_two_languages() {
    let file = Builder::new()
        .device("PanelA")
        .section(
            "STRINGSTORE",
            STRINGSTORE_ID,
            vec![string_store(
                &[0x0407, 0x0419],
                &[vec!["Start", "Stop"], vec!["Starten", "Stoppen"]],
            )],
        )
        .section("VAR", VAR_ID, vec![var("Speed", &[(0x35, 0)], 0)])
        .section(
            "DATALINK_READWR",
            DATALINK_ID,
            vec![datalink(0, 2, 10, 0, 0, 2, 16, 1, 1000, 0)],
        )
        .build();
    let container = Container::parse(&file).unwrap();
    assert_eq!(container.device_name, "PanelA");
    assert!(container.has_section("VAR"));
    assert_eq!(container.records("VAR").len(), 1);
    let data = Pdata::parse(&file).unwrap();
    assert_eq!(data.device, "PanelA");
    assert_eq!(data.languages, vec![0x0407, 0x0419]);
    assert_eq!(data.string_count, 2);
    assert_eq!(data.tags.len(), 1);
    let tag = &data.tags[0];
    assert_eq!(tag.name, "Speed");
    assert_eq!(tag.address.to_string(), "DB10.DBW0");
    assert_eq!(tag.type_text(), "Int");
    assert_eq!(tag.cycle_ms, 1000);
    assert_eq!(tag.connection, Some(0));
    assert!(data.skipped.is_empty());
}

#[test]
fn single_language_string_store_reads_its_lcid_and_caption() {
    let file = Builder::new()
        .section(
            "STRINGSTORE",
            STRINGSTORE_ID,
            vec![string_store(&[0x0409], &[vec!["Caption", "Other"]])],
        )
        .section(
            "VIEW_OUT",
            VIEW_OUT_ID,
            vec![widget(Some(1), None, Some((10, 20, 100, 40)), false)],
        )
        .section(
            "SCREEN",
            SCREEN_ID,
            vec![screen("Main", 320, 240, &[(0, VIEW_OUT_ID)], true)],
        )
        .build();
    let data = Pdata::parse(&file).unwrap();
    assert_eq!(data.languages, vec![0x0409]);
    assert_eq!(data.screens.len(), 1);
    let screen = &data.screens[0];
    assert_eq!((screen.width, screen.height), (320, 240));
    assert_eq!(screen.widgets.len(), 1);
    assert_eq!(screen.widgets[0].caption, "Caption");
    assert_eq!(screen.widgets[0].kind, WidgetKind::ViewOut);
    assert!(screen.widgets[0].tag.is_none());
    assert!(data.skipped.is_empty());
}

#[test]
fn compressed_screen_widgets_symb_and_nearby_label() {
    let file = Builder::new()
        .section(
            "STRINGSTORE",
            STRINGSTORE_ID,
            vec![string_store(&[0x0409], &[vec!["Run", "Ready", "Bound"]])],
        )
        .section(
            "DATALINK_READWR",
            DATALINK_ID,
            vec![
                datalink(0, 6, 20, 0, 0, 4, 32, 1, 200, 0),
                datalink(2, 3, 0, 10, 0, 0x12, 16, 1, 100, 0),
            ],
        )
        .section(
            "FUNC_LINSCALE",
            LINSCALE_ID,
            vec![linear_scale(0x35, 1, 0.0, 100.0)],
        )
        .section(
            "VAR",
            VAR_ID,
            vec![
                var("Temp", &[(0x35, 0)], 0),
                var("Scaled", &[(0x0f, 0)], 0),
                var("Local", &[], 0x2002),
            ],
        )
        .section(
            "SYMB",
            SYMB_ID,
            vec![symb(Some(0), SymbValues::Value(vec![1]), false, &[2])],
        )
        .section(
            "VIEW_OUT",
            VIEW_OUT_ID,
            vec![
                widget(Some(3), Some((0x01, 0)), Some((50, 20, 150, 40)), false),
                widget(None, Some((0x34, 0)), Some((10, 60, 100, 80)), false),
            ],
        )
        .section(
            "VIEW_IN",
            VIEW_IN_ID,
            vec![widget(Some(1), None, Some((10, 25, 45, 35)), true)],
        )
        .section(
            "SCREEN",
            SCREEN_ID,
            vec![screen(
                "Main",
                320,
                240,
                &[(0, VIEW_OUT_ID), (1, VIEW_OUT_ID), (0, VIEW_IN_ID)],
                true,
            )],
        )
        .build();
    let data = Pdata::parse(&file).unwrap();
    assert!(data.skipped.is_empty(), "{:?}", data.skipped);
    assert_eq!(data.tags.len(), 3);
    assert_eq!(data.tags[1].address.to_string(), "MW 10");
    assert_eq!(data.tags[1].type_text(), "Word [linscale(0, 100)]");
    assert_eq!(data.tags[2].address.to_string(), "<Internal HMI>");
    assert_eq!(data.tags[2].type_text(), "Internal(0x2002)");
    assert_eq!(data.tags[2].connection, None);
    let screen = &data.screens[0];
    assert_eq!(screen.widgets.len(), 3);
    let direct = screen
        .widgets
        .iter()
        .find(|w| {
            w.kind == WidgetKind::ViewOut
                && w.tag.as_ref().is_some_and(|t| t.via == BindingVia::Direct)
        })
        .unwrap();
    let tag = direct.tag.as_ref().unwrap();
    assert_eq!(tag.name, "Temp");
    assert_eq!(tag.address.to_string(), "DB20.DBD0");
    assert_eq!(
        tag.data_type,
        WidgetDataType::Tag {
            data_type: crate::TagType::Plc(crate::DataType::Real),
            scaling: None
        }
    );
    let symb = screen
        .widgets
        .iter()
        .find(|w| w.tag.as_ref().is_some_and(|t| t.via == BindingVia::Symbol))
        .unwrap();
    let tag = symb.tag.as_ref().unwrap();
    assert_eq!(tag.name, "Temp");
    assert_eq!(tag.address.to_string(), "DB20.DBD0");
    assert_eq!(tag.data_type.to_string(), "TextList");
    assert_eq!(data.text_lists.len(), 1);
    assert_eq!(data.text_lists[0].tag, Some(0));
    assert_eq!(
        data.tags[0].name,
        data.text_lists[0]
            .tag
            .map(|i| data.tags[i].name.clone())
            .unwrap()
    );
    assert_eq!(
        nearby_label(&screen.widgets, direct).as_deref(),
        Some("Run")
    );
    let view_in = screen
        .widgets
        .iter()
        .find(|w| w.kind == WidgetKind::ViewIn)
        .unwrap();
    assert_eq!(view_in.caption, "Run");
    assert!(view_in.tag.is_none());
}

#[test]
fn alarm_area_pointer_keeps_both_orders() {
    for reverse in [false, true] {
        let refs: Vec<(u16, u16)> = if reverse {
            vec![(0x32, 1), (0x32, 0), (0x35, 0)]
        } else {
            vec![(0x35, 0), (0x32, 0), (0x32, 1)]
        };
        let file = Builder::new()
            .section(
                "STRINGSTORE",
                STRINGSTORE_ID,
                vec![string_store(&[0x0409], &[vec!["Alarm text"]])],
            )
            .section(
                "DATALINK_READWR",
                DATALINK_ID,
                vec![datalink(0, 2, 10, 0, 0, 2, 16, 1, 1000, 0)],
            )
            .section("VAR", VAR_ID, vec![var("AlarmBits", &refs, 0)])
            .section(
                "AREAPTR",
                AREAPTR_ID,
                vec![
                    area_ptr("1", 0x1b, 0, 0x8035_004e, 0x0010, &[(1, 0)]),
                    area_ptr("3", 0x1b, 0, 0x8035_004f, 0x0010, &[(1, 8)]),
                ],
            )
            .section("MSG_NUMHANDLER", HANDLER_ID, vec![msg_handler(&[(1, 0)])])
            .section("MSG_NUMEVENT", EVENT_ID, vec![msg_event(1, 5)])
            .build();
        let data = Pdata::parse(&file).unwrap();
        assert!(data.skipped.is_empty(), "{:?}", data.skipped);
        let tag = &data.tags[0];
        assert_eq!(tag.area_pointers.len(), 2);
        if reverse {
            assert_eq!(tag.area_pointers, vec![1, 0]);
        } else {
            assert_eq!(tag.area_pointers, vec![0, 1]);
        }
        assert_eq!(data.alarms.len(), 1);
        let alarm = &data.alarms[0];
        assert_eq!(alarm.message_number, 1);
        assert_eq!(alarm.number, 5);
        assert_eq!(alarm.trigger.as_ref().unwrap().to_string(), "DB10.DBX1.0");
        assert_eq!(
            alarm.acknowledge.as_ref().unwrap().to_string(),
            "DB10.DBX0.0"
        );
        assert_eq!(alarm.texts.len(), 1);
        assert_eq!(alarm.texts[0].lcid, 0x0409);
        assert_eq!(alarm.texts[0].text, "Alarm text");
    }
}

#[test]
fn trigger_takes_its_area_from_the_datalink_and_missing_trigger_is_none() {
    let file = Builder::new()
        .section(
            "STRINGSTORE",
            STRINGSTORE_ID,
            vec![string_store(
                &[0x0407, 0x0419],
                &[vec!["Message", "Reply"], vec!["Meldung", "Antwort"]],
            )],
        )
        .section(
            "DATALINK_READWR",
            DATALINK_ID,
            vec![datalink(2, 2, 0, 4, 0, 2, 16, 1, 500, 1)],
        )
        .section("VAR", VAR_ID, vec![var("Bits", &[(0x35, 0), (0x32, 0)], 0)])
        .section(
            "AREAPTR",
            AREAPTR_ID,
            vec![area_ptr("1", 0x1b, 0, 0x8035_004e, 0x0010, &[(2, 2)])],
        )
        .section(
            "MSG_NUMHANDLER",
            HANDLER_ID,
            vec![msg_handler(&[(2, 0), (3, 1)])],
        )
        .section(
            "MSG_NUMEVENT",
            EVENT_ID,
            vec![msg_event(1, 20), msg_event(2, 21)],
        )
        .build();
    let data = Pdata::parse(&file).unwrap();
    assert!(data.skipped.is_empty(), "{:?}", data.skipped);
    assert_eq!(data.alarms.len(), 2);
    let triggered = &data.alarms[0];
    assert_eq!(triggered.trigger.as_ref().unwrap().to_string(), "M 5.2");
    assert!(triggered.acknowledge.is_none());
    assert_eq!(triggered.texts.len(), 2);
    assert_eq!(triggered.texts[0].lcid, 0x0407);
    assert_eq!(triggered.texts[0].text, "Message");
    assert_eq!(triggered.texts[1].lcid, 0x0419);
    assert_eq!(triggered.texts[1].text, "Meldung");
    let untriggered = &data.alarms[1];
    assert!(untriggered.trigger.is_none());
    assert!(untriggered.acknowledge.is_none());
    assert_eq!(untriggered.texts[0].text, "Reply");
}

#[test]
fn recipes_resolve_their_tag() {
    let file = Builder::new()
        .section(
            "DATALINK_READWR",
            DATALINK_ID,
            vec![datalink(0, 2, 30, 0, 0, 2, 16, 1, 1000, 0)],
        )
        .section("VAR", VAR_ID, vec![var("Level", &[(0x35, 0)], 0)])
        .section(
            "RECVAR",
            RECVAR_ID,
            vec![
                recipe(Some(0), "Recipes\\Level"),
                recipe(Some(5), "Recipes\\Gone"),
            ],
        )
        .build();
    let data = Pdata::parse(&file).unwrap();
    assert_eq!(data.recipes.len(), 2);
    assert_eq!(data.recipes[0].element, "Recipes\\Level");
    assert_eq!(data.recipes[0].tag, Some(0));
    assert_eq!(data.recipes[1].tag, None);
}

#[test]
fn connections_parse_device_and_connection() {
    let file = Builder::new()
        .section("DEVICE_S7", DEVICE_ID, vec![device_s7(1, 5, 0x0852_0000)])
        .section(
            "CONNECTION_S7",
            CONNECTION_ID,
            vec![connection_s7("Link", 0, 2, 2, 0, 1)],
        )
        .build();
    let data = Pdata::parse(&file).unwrap();
    assert_eq!(data.devices.len(), 1);
    assert_eq!(data.devices[0].interface, "S7ONLINE");
    assert_eq!(data.devices[0].hmi_address, Some(1));
    assert_eq!(data.devices[0].highest_station, Some(5));
    assert_eq!(data.devices[0].speed_code, 0x0852_0000);
    assert_eq!(data.connections.len(), 1);
    assert_eq!(data.connections[0].name, "Link");
    assert_eq!(data.connections[0].slot, 1);
}

#[test]
fn password_security_sections_are_skipped_unread() {
    let file = Builder::new()
        .section("SECURITY_UNIT", 15, vec![vec![0xff; 64], vec![1, 2, 3]])
        .section("FUNC_SETPASSWOR", 16, vec![vec![0xaa; 32]])
        .section("SECURITY_MONITO", 17, vec![vec![0; 10]])
        .section(
            "STRINGSTORE",
            STRINGSTORE_ID,
            vec![string_store(&[0x0409], &[vec!["Ok"]])],
        )
        .build();
    let container = Container::parse(&file).unwrap();
    for name in ["SECURITY_UNIT", "FUNC_SETPASSWOR"] {
        assert!(!container.has_section(name));
        assert!(container.records(name).is_empty());
    }
    assert!(container.has_section("SECURITY_MONITO"));
    let data = Pdata::parse(&file).unwrap();
    assert!(data.skipped.is_empty(), "{:?}", data.skipped);
    assert_eq!(data.device, "TestPanel");
    assert_eq!(data.languages, vec![0x0409]);
}

#[test]
fn security_monito_sets_var_and_limit_auth_levels_unread() {
    let monito = |refs: &[(u16, u16)], level: u32| {
        let mut out = Vec::new();
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(refs.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        for &(sid, idx) in refs {
            out.extend_from_slice(&sid.to_le_bytes());
            out.extend_from_slice(&idx.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
        }
        out.extend_from_slice(&level.to_le_bytes());
        out
    };
    let mut limit = vec![0u8; 8 + 40];
    limit[8 + 8..8 + 12].copy_from_slice(&2u32.to_le_bytes());
    limit[8 + 16..8 + 20].copy_from_slice(&10u32.to_le_bytes());
    limit[8 + 32..8 + 36].copy_from_slice(&999u32.to_le_bytes());
    let file = Builder::new()
        .section("SECURITY_UNIT", 0x2e, vec![vec![0xff; 64]])
        .section("VAR", VAR_ID, vec![var("Speed", &[], 0x2002)])
        .section("LIMIT", 0x11, vec![limit])
        .section(
            "SECURITY_MONITO",
            0x2d,
            vec![
                monito(&[(0x2e, 0), (VAR_ID, 0)], 1),
                monito(&[(0x2e, 0), (VAR_ID, 0)], 2),
                monito(&[(0x2e, 0), (0x11, 0)], 1),
                monito(&[(0x2e, 0)], 2),
            ],
        )
        .build();
    let container = Container::parse(&file).unwrap();
    assert!(!container.has_section("SECURITY_UNIT"));
    let data = Pdata::parse(&file).unwrap();
    assert_eq!(data.tags[0].auth_level, Some(2));
    assert_eq!(data.limits[0].auth_level, Some(1));
    assert!(data.skipped.is_empty());
    assert!(data.skipped_extras.is_empty());
}

#[test]
fn system_area_pointers_from_plc_life_job_and_datalink() {
    let with_refs = |name: Option<&str>, refs: &[(u16, u16)]| {
        let mut out = Vec::new();
        if let Some(name) = name {
            let units: Vec<u16> = name.encode_utf16().collect();
            out.extend_from_slice(&3u16.to_le_bytes());
            out.extend_from_slice(&(units.len() as u16).to_le_bytes());
            for unit in units {
                out.extend_from_slice(&unit.to_le_bytes());
            }
            while out.len() % 4 != 0 {
                out.push(0);
            }
        } else {
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
        }
        out.extend_from_slice(&(refs.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        for &(sid, idx) in refs {
            out.extend_from_slice(&sid.to_le_bytes());
            out.extend_from_slice(&idx.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
        }
        out.extend_from_slice(&0u32.to_le_bytes());
        out
    };
    let file = Builder::new()
        .device("OP277")
        .section(
            "DATALINK",
            0x0009,
            vec![
                datalink(0, 3, 110, 0, 0, 2, 16, 2, 0, 0),
                datalink(0, 3, 102, 10, 0, 2, 16, 6, 0, 0),
            ],
        )
        .section(
            "DATALINK_READWR",
            0x35,
            vec![datalink(0, 3, 110, 450, 0, 2, 16, 4, 5000, 0)],
        )
        .section(
            "PLC_LIFE",
            0x15,
            vec![with_refs(Some("Coordination 1"), &[(0x0009, 0)])],
        )
        .section("PLC_JOB", 0x22, vec![with_refs(None, &[(0x35, 0)])])
        .build();
    let data = Pdata::parse(&file).unwrap();
    assert_eq!(data.system_areas.len(), 3);
    assert_eq!(data.system_areas[0].source, "PLC_LIFE");
    assert_eq!(data.system_areas[0].record_index, 0);
    assert_eq!(data.system_areas[0].name.as_deref(), Some("Coordination 1"));
    assert_eq!(data.system_areas[0].address.to_string(), "DB110.DBW0 [2]");
    assert_eq!(data.system_areas[1].source, "PLC_JOB");
    assert_eq!(data.system_areas[1].record_index, 0);
    assert_eq!(data.system_areas[1].name, None);
    assert_eq!(data.system_areas[1].address.to_string(), "DB110.DBW450 [4]");
    assert_eq!(data.system_areas[2].source, "DATALINK");
    assert_eq!(data.system_areas[2].record_index, 1);
    assert_eq!(data.system_areas[2].name, None);
    assert_eq!(data.system_areas[2].address.to_string(), "DB102.DBW10 [6]");
    assert!(data.skipped.is_empty());
}

#[test]
fn malformed_record_is_reported_as_skipped() {
    let file = Builder::new()
        .section(
            "DATALINK_READWR",
            DATALINK_ID,
            vec![datalink(0, 2, 10, 0, 0, 2, 16, 1, 1000, 0)],
        )
        .section(
            "VAR",
            VAR_ID,
            vec![vec![0, 0, 0, 0, 0, 0], var("Good", &[(0x35, 0)], 0)],
        )
        .build();
    let data = Pdata::parse(&file).unwrap();
    assert_eq!(data.tags.len(), 1);
    assert_eq!(data.tags[0].index, 1);
    assert_eq!(data.tags[0].name, "Good");
    assert_eq!(data.skipped.len(), 1);
    assert_eq!(data.skipped[0].section, "VAR");
    assert_eq!(data.skipped[0].index, 0);
}

fn sample_file() -> Vec<u8> {
    Builder::new()
        .device("Sample")
        .section(
            "STRINGSTORE",
            STRINGSTORE_ID,
            vec![string_store(
                &[0x0407, 0x0419],
                &[vec!["Start", "Alarm"], vec!["Starten", "Alarm"]],
            )],
        )
        .section("DEVICE_S7", DEVICE_ID, vec![device_s7(1, 5, 0x0852_0000)])
        .section(
            "CONNECTION_S7",
            CONNECTION_ID,
            vec![connection_s7("Link", 0, 2, 2, 0, 1)],
        )
        .section(
            "DATALINK_READWR",
            DATALINK_ID,
            vec![datalink(0, 2, 10, 0, 0, 2, 16, 1, 1000, 0)],
        )
        .section(
            "VAR",
            VAR_ID,
            vec![var("Speed", &[(0x35, 0), (0x32, 0), (0x32, 1)], 0)],
        )
        .section(
            "AREAPTR",
            AREAPTR_ID,
            vec![
                area_ptr("1", 0x1b, 0, 0x8035_004e, 0x0010, &[(1, 0)]),
                area_ptr("3", 0x1b, 0, 0x8035_004f, 0x0010, &[(1, 8)]),
            ],
        )
        .section("MSG_NUMHANDLER", HANDLER_ID, vec![msg_handler(&[(1, 0)])])
        .section("MSG_NUMEVENT", EVENT_ID, vec![msg_event(2, 7)])
        .section(
            "VIEW_OUT",
            VIEW_OUT_ID,
            vec![widget(
                Some(1),
                Some((0x01, 0)),
                Some((10, 20, 100, 40)),
                false,
            )],
        )
        .section(
            "SCREEN",
            SCREEN_ID,
            vec![screen("Main", 320, 240, &[(0, VIEW_OUT_ID)], true)],
        )
        .section(
            "SYMB",
            SYMB_ID,
            vec![symb(Some(0), SymbValues::Value(vec![1]), false, &[2])],
        )
        .section("RECVAR", RECVAR_ID, vec![recipe(Some(0), "Recipes\\Speed")])
        .build()
}

#[test]
fn truncation_at_every_length_does_not_panic() {
    let file = sample_file();
    assert!(Pdata::parse(&file).is_ok());
    for len in 0..=file.len() {
        let _ = Pdata::parse(&file[..len]);
    }
}

const VIEW_COMBOBOX_ID: u16 = 15;
const VIEW_OCX_ID: u16 = 16;

#[test]
fn text_lists_parse_typed_entries_and_unknown_payloads() {
    let strings_en = vec!["r0", "r1", "r2", "v0", "v1", "b0", "b1"];
    let strings_de = vec![
        "de-r0", "de-r1", "de-r2", "de-v0", "de-v1", "de-b0", "de-b1",
    ];
    let file = Builder::new()
        .section(
            "STRINGSTORE",
            STRINGSTORE_ID,
            vec![string_store(&[0x0407, 0x0409], &[strings_de, strings_en])],
        )
        .section("VAR", VAR_ID, vec![var("Mode", &[], 0x2002)])
        .section(
            "SYMB",
            SYMB_ID,
            vec![
                symb(
                    Some(0),
                    SymbValues::Range(vec![(0, 10), (11, 20)]),
                    true,
                    &[1, 2, 3],
                ),
                symb(Some(0), SymbValues::Value(vec![5, 7]), false, &[4, 5]),
                symb(Some(0), SymbValues::Boolean(2), false, &[6, 7]),
                symb_unknown(Some(0), 4, 2, 255),
                symb_unknown(Some(0), 1, 1, 2),
            ],
        )
        .build();
    let data = Pdata::parse(&file).unwrap();
    assert!(data.skipped.is_empty(), "{:?}", data.skipped);
    assert_eq!(data.symbs.len(), 5);
    assert_eq!(data.text_lists.len(), 3);
    let range = &data.text_lists[0];
    assert_eq!(range.index, 0);
    assert_eq!(range.tag, Some(0));
    assert_eq!(
        range
            .entries
            .iter()
            .map(|e| e.value.clone())
            .collect::<Vec<_>>(),
        vec![
            TextListValue::Range { min: 0, max: 10 },
            TextListValue::Range { min: 11, max: 20 },
            TextListValue::Default,
        ]
    );
    assert_eq!(range.entries[0].texts[0].lcid, 0x0407);
    assert_eq!(range.entries[0].texts[0].text, "de-r0");
    assert_eq!(range.entries[0].texts[1].lcid, 0x0409);
    assert_eq!(range.entries[0].texts[1].text, "r0");
    assert_eq!(range.entries[2].texts[0].text, "de-r2");
    assert_eq!(range.entries[2].texts[1].text, "r2");

    let values = &data.text_lists[1];
    assert_eq!(values.tag, Some(0));
    assert_eq!(values.entries.len(), 2);
    assert_eq!(values.entries[0].value, TextListValue::Value(5));
    assert_eq!(values.entries[0].texts[1].text, "v0");
    assert_eq!(values.entries[1].texts[0].text, "de-v1");

    let booleans = &data.text_lists[2];
    assert_eq!(booleans.entries.len(), 2);
    assert_eq!(booleans.entries[0].value, TextListValue::Boolean(false));
    assert_eq!(booleans.entries[1].value, TextListValue::Boolean(true));
    assert_eq!(booleans.entries[0].texts[1].text, "b0");
    assert_eq!(booleans.entries[1].texts[0].text, "de-b1");

    assert_eq!(data.symbs[3].payload, crate::SymbPayload::Unknown(255));
    assert_eq!(data.symbs[4].payload, crate::SymbPayload::Unknown(2));
}

#[test]
fn widgets_are_read_by_layout_and_captions_at_end() {
    let mut early_marker = widget(Some(1), Some((0x01, 0)), Some((1, 2, 3, 4)), false);
    early_marker.extend_from_slice(&[0, 0, 0, 0]);
    let mut tail_in = widget(Some(1), None, Some((10, 25, 45, 35)), true);
    tail_in.extend_from_slice(&[0, 0, 0, 0]);
    let file = Builder::new()
        .section(
            "STRINGSTORE",
            STRINGSTORE_ID,
            vec![string_store(&[0x0409], &[vec!["Cap", "Second"]])],
        )
        .section("VAR", VAR_ID, vec![var("Mode", &[], 0x2002)])
        .section(
            "VIEW_OUT",
            VIEW_OUT_ID,
            vec![
                widget(Some(1), Some((0x01, 0)), Some((10, 20, 110, 40)), true),
                widget(Some(2), None, Some((5, 6, 7, 8)), false),
                early_marker,
            ],
        )
        .section(
            "VIEW_COMBOBOX",
            VIEW_COMBOBOX_ID,
            vec![widget(Some(1), None, Some((20, 30, 90, 44)), false)],
        )
        .section("VIEW_IN", VIEW_IN_ID, vec![tail_in])
        .section(
            "VIEW_OCX",
            VIEW_OCX_ID,
            vec![widget(Some(1), None, Some((9, 10, 11, 12)), false)],
        )
        .section(
            "SCREEN",
            SCREEN_ID,
            vec![screen(
                "Main",
                320,
                240,
                &[
                    (0, VIEW_OUT_ID),
                    (1, VIEW_OUT_ID),
                    (2, VIEW_OUT_ID),
                    (0, VIEW_COMBOBOX_ID),
                    (0, VIEW_IN_ID),
                    (0, VIEW_OCX_ID),
                ],
                false,
            )],
        )
        .build();
    let data = Pdata::parse(&file).unwrap();
    assert!(data.skipped.is_empty(), "{:?}", data.skipped);
    let screen = &data.screens[0];
    let out0 = screen
        .widgets
        .iter()
        .find(|w| w.kind == WidgetKind::ViewOut && w.record_index == 0)
        .unwrap();
    assert_eq!(
        out0.rect.map(|r| (r.x1, r.y1, r.x2, r.y2)),
        Some((10, 20, 110, 40))
    );
    assert_eq!(out0.caption, "Cap");
    assert_eq!(out0.tag.as_ref().unwrap().name, "Mode");
    assert_eq!(
        out0.tag.as_ref().unwrap().address.to_string(),
        "<Internal HMI>"
    );
    assert_eq!(out0.tag.as_ref().unwrap().via, BindingVia::Direct);

    let out1 = screen
        .widgets
        .iter()
        .find(|w| w.kind == WidgetKind::ViewOut && w.record_index == 1)
        .unwrap();
    assert_eq!(
        out1.rect.map(|r| (r.x1, r.y1, r.x2, r.y2)),
        Some((5, 6, 7, 8))
    );
    assert_eq!(out1.caption, "Second");
    assert!(out1.tag.is_none());

    let out2 = screen
        .widgets
        .iter()
        .find(|w| w.kind == WidgetKind::ViewOut && w.record_index == 2)
        .unwrap();
    assert_eq!(out2.caption, "");
    assert!(out2.tag.is_some());

    let combo = screen
        .widgets
        .iter()
        .find(|w| w.kind == WidgetKind::ViewComboBox)
        .unwrap();
    assert_eq!(combo.caption, "Cap");
    let view_in = screen
        .widgets
        .iter()
        .find(|w| w.kind == WidgetKind::ViewIn)
        .unwrap();
    assert_eq!(view_in.caption, "Cap");
    let ocx = screen
        .widgets
        .iter()
        .find(|w| w.kind == WidgetKind::ViewOcx)
        .unwrap();
    assert_eq!(ocx.caption, "Cap");
    assert_eq!(
        ocx.rect.map(|r| (r.x1, r.y1, r.x2, r.y2)),
        Some((9, 10, 11, 12))
    );
}

#[test]
fn area_pointer_roles_led_and_all_tag_references() {
    let file = Builder::new()
        .section(
            "STRINGSTORE",
            STRINGSTORE_ID,
            vec![string_store(&[0x0409], &[vec!["Alarm"]])],
        )
        .section(
            "DATALINK_READWR",
            DATALINK_ID,
            vec![datalink(0, 2, 10, 0, 0, 2, 16, 1, 1000, 0)],
        )
        .section(
            "VAR",
            VAR_ID,
            vec![var(
                "Bits",
                &[(0x35, 0), (0x32, 0), (0x32, 1), (0x32, 2)],
                0,
            )],
        )
        .section(
            "AREAPTR",
            AREAPTR_ID,
            vec![
                area_ptr("1", 0x1b, 0, 0x8035_004e, 0x0010, &[(1, 0)]),
                area_ptr("3", 0x1b, 0, 0x8035_004f, 0x0010, &[(1, 8)]),
                area_ptr("u", 0x1b, 0, 0x0000_1234, 0x0010, &[]),
                area_ptr("LED Assignment  2", 0x01, 0, 0, 0x40, &[]),
                area_ptr("l73", 0x1b, 0, 0x0000_0073, 0x40, &[]),
            ],
        )
        .section("MSG_NUMHANDLER", HANDLER_ID, vec![msg_handler(&[(1, 0)])])
        .section("MSG_NUMEVENT", EVENT_ID, vec![msg_event(1, 5)])
        .build();
    let data = Pdata::parse(&file).unwrap();
    assert!(data.skipped.is_empty(), "{:?}", data.skipped);
    assert_eq!(data.tags[0].area_pointers, vec![0, 1, 2]);
    assert_eq!(data.area_pointers.len(), 5);
    assert_eq!(data.area_pointers[0].kind, crate::AreaPointerKind::Trigger);
    assert_eq!(
        data.area_pointers[1].kind,
        crate::AreaPointerKind::Acknowledge
    );
    assert_eq!(
        data.area_pointers[2].kind,
        crate::AreaPointerKind::Unknown(0x1234)
    );
    assert_eq!(data.area_pointers[3].kind, crate::AreaPointerKind::Led);
    assert_eq!(data.area_pointers[3].name, "LED Assignment  2");
    assert_eq!(data.area_pointers[3].tag, Some(0));
    assert_eq!(
        data.area_pointers[4].kind,
        crate::AreaPointerKind::Unknown(0x73)
    );
    assert_eq!(data.area_pointers[0].tag, Some(0));
    assert_eq!(data.area_pointers[1].tag, Some(0));
    assert_eq!(data.area_pointers[2].tag, Some(0));
    assert_eq!(data.alarms.len(), 1);
    assert_eq!(
        data.alarms[0].trigger.as_ref().unwrap().to_string(),
        "DB10.DBX1.0"
    );
    assert_eq!(
        data.alarms[0].acknowledge.as_ref().unwrap().to_string(),
        "DB10.DBX0.0"
    );
}

#[test]
fn datalink_areas_and_sub_types_without_evidence_stay_unknown() {
    let file = Builder::new()
        .section(
            "DATALINK_READWR",
            DATALINK_ID,
            vec![
                datalink(0, 0x0d, 0, 0, 0, 0x07, 64, 1, 100, 0),
                datalink(0, 0x08, 0, 0, 0, 0x08, 48, 1, 100, 0),
                datalink(0, 0x0e, 0, 0, 0, 0x08, 104, 1, 100, 0),
                datalink(0, 0x55, 0, 0, 0, 0x12, 16, 1, 100, 0),
                datalink(1, 2, 0, 0, 0, 2, 16, 1, 100, 0),
                datalink(2, 2, 0, 33, 0, 2, 16, 1, 100, 0),
            ],
        )
        .section(
            "VAR",
            VAR_ID,
            vec![
                var("T0", &[(0x35, 0)], 0),
                var("T1", &[(0x35, 1)], 0),
                var("T2", &[(0x35, 2)], 0),
                var("T3", &[(0x35, 3)], 0),
                var("T4", &[(0x35, 4)], 0),
                var("T5", &[(0x35, 5)], 0),
            ],
        )
        .build();
    let data = Pdata::parse(&file).unwrap();
    assert!(data.skipped.is_empty(), "{:?}", data.skipped);
    assert_eq!(data.tags[0].type_text(), "DateTime");
    assert_eq!(data.tags[1].type_text(), "StringChar[6]");
    assert_eq!(data.tags[2].type_text(), "StringChar[13]");
    assert_eq!(
        data.tags[3].data_type,
        crate::TagType::Plc(DataType::Unknown {
            sub_type: 0x55,
            vt_type: 0x12
        })
    );
    assert!(matches!(
        data.tags[4].address,
        crate::TagAddress::Plc(crate::Address {
            area: crate::Area::Unknown(1),
            ..
        })
    ));
    assert_eq!(data.tags[5].address.to_string(), "MW 33");
}

#[test]
fn malformed_text_list_and_area_pointer_are_skipped() {
    let file = Builder::new()
        .section("SYMB", SYMB_ID, vec![vec![0, 0, 0, 0]])
        .section("AREAPTR", AREAPTR_ID, vec![vec![1, 0, 1, 0]])
        .build();
    let data = Pdata::parse(&file).unwrap();
    assert!(
        data.skipped
            .iter()
            .any(|s| s.section == "SYMB" && s.index == 0)
    );
    assert!(
        data.skipped
            .iter()
            .any(|s| s.section == "AREAPTR" && s.index == 0)
    );
}

#[test]
fn flags_four_shift_the_body_after_the_references() {
    let file = Builder::new()
        .section(
            "STRINGSTORE",
            STRINGSTORE_ID,
            vec![string_store(&[0x0409], &[vec!["Alarm", "List"]])],
        )
        .section(
            "DATALINK_READWR",
            DATALINK_ID,
            vec![datalink(0, 2, 10, 0, 0, 2, 16, 1, 1000, 0)],
        )
        .section(
            "VAR",
            VAR_ID,
            vec![
                var("Bits", &[(0x35, 0), (0x32, 0)], 0),
                var("Mode", &[], 0x2002),
            ],
        )
        .section(
            "AREAPTR",
            AREAPTR_ID,
            vec![area_ptr_with_flags(
                "1",
                0x1b,
                0,
                0x8035_004e,
                0x0010,
                &[(18, 13), (2, 0)],
                4,
            )],
        )
        .section(
            "SYMB",
            SYMB_ID,
            vec![symb_with_flags(
                Some(1),
                SymbValues::Value(vec![1]),
                false,
                &[2],
                4,
            )],
        )
        .section(
            "VIEW_OUT",
            VIEW_OUT_ID,
            vec![widget_with_flags(
                Some(1),
                Some((0x34, 0)),
                Some((10, 20, 30, 40)),
                true,
                4,
            )],
        )
        .section(
            "SCREEN",
            SCREEN_ID,
            vec![screen("Main", 320, 240, &[(0, VIEW_OUT_ID)], false)],
        )
        .section("MSG_NUMHANDLER", HANDLER_ID, vec![msg_handler(&[(18, 0)])])
        .section("MSG_NUMEVENT", EVENT_ID, vec![msg_event(1, 5)])
        .build();
    let data = Pdata::parse(&file).unwrap();
    assert!(data.skipped.is_empty(), "{:?}", data.skipped);
    assert_eq!(data.text_lists.len(), 1);
    assert_eq!(data.text_lists[0].entries[0].texts[0].text, "List");
    let screen = &data.screens[0];
    let widget = &screen.widgets[0];
    assert_eq!(widget.caption, "Alarm");
    assert_eq!(
        widget.rect.map(|r| (r.x1, r.y1, r.x2, r.y2)),
        Some((10, 20, 30, 40))
    );
    assert_eq!(widget.tag.as_ref().unwrap().name, "Mode");
    assert_eq!(data.alarms.len(), 1);
    assert_eq!(
        data.alarms[0].trigger.as_ref().unwrap().to_string(),
        "DB10.DBX0.5"
    );
}

#[test]
fn truncated_records_are_skipped_without_panic() {
    let symb_rec = symb(
        Some(0),
        SymbValues::Range(vec![(0, 10), (11, 20)]),
        true,
        &[1, 2, 3],
    );
    let area_rec = area_ptr("1", 0x1b, 0, 0x8035_004e, 0x0010, &[(1, 0), (2, 1)]);
    let widget_rec = widget(Some(1), Some((0x01, 0)), Some((10, 20, 30, 40)), true);
    for cut in 0..symb_rec.len() {
        let file = Builder::new()
            .section(
                "STRINGSTORE",
                STRINGSTORE_ID,
                vec![string_store(&[0x0409], &[vec!["a", "b", "c"]])],
            )
            .section("VAR", VAR_ID, vec![var("Mode", &[], 0x2002)])
            .section("SYMB", SYMB_ID, vec![symb_rec[..cut].to_vec()])
            .build();
        assert!(Pdata::parse(&file).is_ok());
    }
    for cut in 0..area_rec.len() {
        let file = Builder::new()
            .section(
                "DATALINK_READWR",
                DATALINK_ID,
                vec![datalink(0, 2, 10, 0, 0, 2, 16, 1, 1000, 0)],
            )
            .section("VAR", VAR_ID, vec![var("Bits", &[(0x35, 0), (0x32, 0)], 0)])
            .section("AREAPTR", AREAPTR_ID, vec![area_rec[..cut].to_vec()])
            .build();
        assert!(Pdata::parse(&file).is_ok());
    }
    for cut in 0..widget_rec.len() {
        let file = Builder::new()
            .section(
                "STRINGSTORE",
                STRINGSTORE_ID,
                vec![string_store(&[0x0409], &[vec!["Cap"]])],
            )
            .section("VAR", VAR_ID, vec![var("Mode", &[], 0x2002)])
            .section("VIEW_OUT", VIEW_OUT_ID, vec![widget_rec[..cut].to_vec()])
            .section(
                "SCREEN",
                SCREEN_ID,
                vec![screen("Main", 320, 240, &[(0, VIEW_OUT_ID)], false)],
            )
            .build();
        assert!(Pdata::parse(&file).is_ok());
    }
}

#[test]
fn long_pointer_name_at_fixed_0x10_is_not_the_role() {
    let ap = area_ptr_with_flags(
        "PointeN pointer",
        HANDLER_ID,
        0,
        0x8035_004f,
        0x0010,
        &[(1, 0)],
        4,
    );
    assert_eq!(u16::from_le_bytes([ap[0x10], ap[0x11]]), 0x004e);
    let file = Builder::new()
        .section(
            "STRINGSTORE",
            STRINGSTORE_ID,
            vec![string_store(&[0x0409], &[vec!["Alarm"]])],
        )
        .section(
            "DATALINK_READWR",
            DATALINK_ID,
            vec![datalink(0, 2, 10, 0, 0, 2, 16, 1, 1000, 0)],
        )
        .section("VAR", VAR_ID, vec![var("Bits", &[(0x35, 0), (0x32, 0)], 0)])
        .section("AREAPTR", AREAPTR_ID, vec![ap])
        .section("MSG_NUMHANDLER", HANDLER_ID, vec![msg_handler(&[(1, 0)])])
        .section("MSG_NUMEVENT", EVENT_ID, vec![msg_event(1, 5)])
        .build();
    let data = Pdata::parse(&file).unwrap();
    assert!(data.skipped.is_empty(), "{:?}", data.skipped);
    let pointer = &data.area_pointers[0];
    assert_eq!(pointer.name, "PointeN pointer");
    assert_eq!(pointer.kind, crate::AreaPointerKind::Acknowledge);
    assert_eq!(pointer.tag, Some(0));
    let alarm = &data.alarms[0];
    assert!(alarm.trigger.is_none());
    assert_eq!(
        alarm.acknowledge.as_ref().unwrap().to_string(),
        "DB10.DBX1.0"
    );
}

#[test]
fn led_is_found_by_var_section_name_not_section_one() {
    let file = Builder::new()
        .section(
            "DATALINK_READWR",
            DATALINK_ID,
            vec![datalink(0, 2, 10, 0, 0, 2, 16, 1, 1000, 0)],
        )
        .section("OTHER", 1, vec![])
        .section("VAR", 0x2a, vec![var("LedTag", &[(0x35, 0)], 0)])
        .section(
            "AREAPTR",
            AREAPTR_ID,
            vec![
                area_ptr("LED Assignment  2", 0x2a, 0, 0, 0x40, &[]),
                area_ptr("not-var", 0x01, 0, 0, 0x40, &[]),
            ],
        )
        .build();
    let data = Pdata::parse(&file).unwrap();
    assert!(data.skipped.is_empty(), "{:?}", data.skipped);
    assert_eq!(data.area_pointers[0].kind, crate::AreaPointerKind::Led);
    assert_eq!(data.area_pointers[0].tag, Some(0));
    assert_eq!(
        data.area_pointers[1].kind,
        crate::AreaPointerKind::Unknown(0)
    );
    assert_eq!(data.area_pointers[1].tag, None);
}

#[test]
fn button_action_function_references_are_read_from_named_and_unnamed_widgets() {
    const VIEW_BUTTONS_ID: u16 = 15;
    let file = Builder::new()
        .section(
            "STRINGSTORE",
            STRINGSTORE_ID,
            vec![string_store(&[0x0409], &[vec!["Start"]])],
        )
        .section("FUNC_SETSYSVAR", 0x67, vec![vec![0u8; 4]])
        .section(
            "VIEW_BUTTONS",
            VIEW_BUTTONS_ID,
            vec![
                widget_with_event_refs(
                    Some(1),
                    &[(0x67, 4, 0x8000_0000)],
                    Some((10, 10, 50, 30)),
                    true,
                    0,
                ),
                widget_with_event_refs(
                    Some(1),
                    &[(0x67, 5, 0x8000_0000)],
                    Some((60, 10, 100, 30)),
                    false,
                    0,
                ),
                vec![1, 0, 0, 0, 2, 0, 0, 0],
            ],
        )
        .section(
            "SCREEN",
            SCREEN_ID,
            vec![screen(
                "Main",
                320,
                240,
                &[
                    (0, VIEW_BUTTONS_ID),
                    (1, VIEW_BUTTONS_ID),
                    (2, VIEW_BUTTONS_ID),
                ],
                true,
            )],
        )
        .build();
    let data = Pdata::parse(&file).unwrap();
    let screen = &data.screens[0];
    assert_eq!(screen.widgets.len(), 2, "{:?}", data.skipped);
    let named = screen
        .widgets
        .iter()
        .find(|widget| widget.record_index == 0)
        .unwrap();
    let unnamed = screen
        .widgets
        .iter()
        .find(|widget| widget.record_index == 1)
        .unwrap();
    for widget in [named, unnamed] {
        assert_eq!(widget.events.len(), 1);
        assert_eq!(widget.events[0].event, "OnClick");
        assert!(matches!(
            widget.events[0].actions.as_slice(),
            [crate::Action::Other { section, .. }] if section == "FUNC_SETSYSVAR"
        ));
    }
    assert!(
        data.skipped.iter().any(|row| {
            row.section == "VIEW_BUTTONS"
                && row.index == 2
                && row.reason.contains("reference table")
        }),
        "{:?}",
        data.skipped
    );
}

#[test]
fn panel_widget_events_decode_codes_adaptmultiple_order_and_unread_sections() {
    const VIEW_BUTTONS_ID: u16 = 15;
    const VIEW_IN_ID: u16 = 0x16;
    const VIEW_STATEBUTTO_ID: u16 = 0x17;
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
    let widget = |code: u32| {
        widget_with_event_refs(Some(1), &[(0x39, 0, code)], Some((10, 10, 50, 30)), true, 0)
    };
    let file = Builder::new()
        .section(
            "STRINGSTORE",
            STRINGSTORE_ID,
            vec![string_store(&[0x0409], &[vec!["Go"]])],
        )
        .section("FUNC_QUITMSG", 0x70, vec![rec(&[], &[])])
        .section("FUNC_CLEARMSG", 0x71, vec![rec(&[], &[])])
        .section(
            "ADAPTDEMULTIPLE",
            0x39,
            vec![rec(&[(0x70, 0), (0x71, 0)], &1u32.to_le_bytes())],
        )
        .section(
            "VIEW_BUTTONS",
            VIEW_BUTTONS_ID,
            vec![
                widget(0x8000_0000),
                widget(0x8019_0000),
                widget(0x801a_0000),
                widget(0x8039_0000),
                widget(0x801b_0000),
                widget(0x8141_0000),
                widget_with_event_refs(
                    Some(1),
                    &[(0x2d, 0, 0x8000_0000), (0x70, 0, 0x8000_0000)],
                    Some((60, 10, 100, 30)),
                    false,
                    0,
                ),
            ],
        )
        .section(
            "SECURITY_MONITO",
            0x2d,
            vec![rec(&[(0x70, 0)], &1u32.to_le_bytes())],
        )
        .section(
            "VIEW_IN",
            VIEW_IN_ID,
            vec![widget_with_event_refs(
                Some(1),
                &[(0x70, 0, 0x8141_0000), (0x2d, 0, 0x8019_0000)],
                Some((10, 80, 100, 100)),
                true,
                0,
            )],
        )
        .section(
            "VIEW_STATEBUTTO",
            VIEW_STATEBUTTO_ID,
            vec![widget_with_event_refs(
                Some(1),
                &[(0x70, 0, 0x8000_0000)],
                Some((10, 110, 50, 130)),
                true,
                0,
            )],
        )
        .section(
            "SCREEN",
            SCREEN_ID,
            vec![screen(
                "Main",
                320,
                240,
                &[
                    (0, VIEW_BUTTONS_ID),
                    (1, VIEW_BUTTONS_ID),
                    (2, VIEW_BUTTONS_ID),
                    (3, VIEW_BUTTONS_ID),
                    (4, VIEW_BUTTONS_ID),
                    (5, VIEW_BUTTONS_ID),
                    (6, VIEW_BUTTONS_ID),
                    (0, VIEW_IN_ID),
                    (0, VIEW_STATEBUTTO_ID),
                ],
                true,
            )],
        )
        .build();
    let data = Pdata::parse(&file).unwrap();
    let widgets = &data.screens[0].widgets;
    let buttons: Vec<_> = widgets
        .iter()
        .filter(|widget| widget.kind == WidgetKind::ViewButtons)
        .collect();
    assert_eq!(buttons.len(), 7, "{:?}", data.skipped);
    assert_eq!(
        buttons[0].events[0].actions,
        vec![crate::Action::QuitMessage, crate::Action::ClearMessages]
    );
    for (button, expected) in buttons[..6].iter().zip([
        "OnClick",
        "OnButtonDown",
        "OnButtonUp",
        "SelectField",
        "Changed",
        "OnFinishInput",
    ]) {
        assert_eq!(button.events.len(), 1);
        assert_eq!(button.events[0].event, expected);
        assert_eq!(
            button.events[0].actions,
            vec![crate::Action::QuitMessage, crate::Action::ClearMessages]
        );
        assert!(button.events_not_read.is_empty());
    }
    let last = buttons[6];
    assert_eq!(last.events.len(), 1);
    assert_eq!(last.events[0].event, "OnClick");
    assert_eq!(last.events[0].actions, vec![crate::Action::QuitMessage]);
    assert!(last.events_not_read.is_empty());

    let view_in = widgets
        .iter()
        .find(|widget| widget.kind == WidgetKind::ViewIn)
        .unwrap();
    assert_eq!(view_in.events.len(), 1);
    assert_eq!(view_in.events[0].event, "OnFinishInput");
    assert!(view_in.events_not_read.is_empty());

    let state = widgets
        .iter()
        .find(|widget| widget.kind == WidgetKind::ViewStateButton)
        .unwrap();
    assert!(state.events.is_empty());
    assert_eq!(state.events_not_read.len(), 1);
    assert_eq!(state.events_not_read[0].section, "FUNC_QUITMSG");
    assert_eq!(state.events_not_read[0].widget_section, "VIEW_STATEBUTTO");
}
