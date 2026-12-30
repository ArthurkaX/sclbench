//! Synthetic comparisons of animation kinds and tags.

use super::cross_tests::{event_screen, event_widget};
use super::*;

#[test]
fn animations_are_compared_by_kind_and_tag_on_both_pair_kinds() {
    let wrap = |kind: &str, tag: Option<&str>, label: &str| super::super::model::WidgetWrapModel {
        kind: kind.into(),
        tag: tag.map(str::to_owned),
        label: label.into(),
        known: true,
        appearance: None,
        detail: None,
    };
    let wraps = vec![
        wrap("appearance", Some("Level_SP"), "appearance by Level_SP"),
        wrap("visibility", Some("Pump_On"), "visible by Pump_On"),
    ];
    let event_widgets = || {
        (
            event_widget(Some("Button_1"), "Start", vec!["SetBit(Tag_A)"]),
            event_widget(None, "Start", vec!["SetBit(Tag_A)"]),
        )
    };
    let (mut project_widget, mut panel_widget) = event_widgets();
    project_widget.wraps = wraps.clone();
    panel_widget.wraps = wraps.clone();

    let mut project = model(FormatKind::Project);
    project.screens.push(event_screen(vec![project_widget]));
    let mut panel = model(FormatKind::Fwx);
    panel.screens.push(event_screen(vec![panel_widget]));
    let report = compare(&project, &panel);
    assert!(!report.differs, "{report:?}");
    assert!(report.not_compared.iter().all(|row| {
        !row.what.starts_with("animation details")
            && !row.what.starts_with("visibility details")
            && !row.what.starts_with("enable details")
            && !row.what.starts_with("movement details")
            && !row.what.starts_with("widget wrappers")
    }));

    let mut panel_a = model(FormatKind::Fwx);
    panel_a.screens.push(event_screen(
        vec![wraps.clone()]
            .into_iter()
            .map(|wraps| {
                let mut widget = event_widget(None, "Start", vec!["SetBit(Tag_A)"]);
                widget.wraps = wraps;
                widget
            })
            .collect(),
    ));
    let report = compare(&panel_a, &panel);
    assert!(!report.differs, "{report:?}");

    // A copy of the panel with one animation tag changed is one difference.
    let mut changed = panel.clone();
    changed.screens[0].widget_details[0].wraps[0] =
        wrap("appearance", Some("Other_SP"), "appearance by Other_SP");
    let report = compare(&panel, &changed);
    assert!(report.differs, "{report:?}");
    let fields = &report.screens.as_ref().unwrap().differ_rows[0].fields;
    let animation_fields: Vec<_> = fields
        .iter()
        .filter(|field| field.name.contains(" animations"))
        .collect();
    assert_eq!(animation_fields.len(), 1, "{fields:?}");
    assert_eq!(
        animation_fields[0].a,
        "appearance by Level_SP; visible by Pump_On"
    );
    assert_eq!(
        animation_fields[0].b,
        "appearance by Other_SP; visible by Pump_On"
    );

    // A copy with one animation removed is one difference too.
    let mut removed = panel.clone();
    removed.screens[0].widget_details[0].wraps.remove(0);
    let report = compare(&panel, &removed);
    assert!(report.differs, "{report:?}");
    let fields = &report.screens.as_ref().unwrap().differ_rows[0].fields;
    let animation_fields: Vec<_> = fields
        .iter()
        .filter(|field| field.name.contains(" animations"))
        .collect();
    assert_eq!(animation_fields.len(), 1, "{fields:?}");
    assert_eq!(
        animation_fields[0].a,
        "appearance by Level_SP; visible by Pump_On"
    );
    assert_eq!(animation_fields[0].b, "visible by Pump_On");

    // Visible and hidden are the same kind and tag: their difference is a detail.
    let mut visible = panel.clone();
    visible.screens[0].widget_details[0].wraps[1].label = "hidden by Pump_On".into();
    let report = compare(&panel, &visible);
    assert!(!report.differs, "{report:?}");
}

#[test]
fn animations_with_unread_tags_or_unknown_names_go_to_not_compared_with_counts() {
    let wrap = |kind: &str, tag: Option<&str>, label: &str, known: bool| {
        super::super::model::WidgetWrapModel {
            kind: kind.into(),
            tag: tag.map(str::to_owned),
            label: label.into(),
            known,
            appearance: None,
            detail: None,
        }
    };
    let mut unread = event_widget(None, "Start", vec!["SetBit(Tag_A)"]);
    unread.wraps = vec![
        wrap("visibility", None, "visibility", true),
        wrap("Magic", Some("Level_SP"), "Magic by Level_SP", false),
    ];
    let mut read = event_widget(None, "Start", vec!["SetBit(Tag_A)"]);
    read.wraps = vec![wrap(
        "visibility",
        Some("Pump_On"),
        "visible by Pump_On",
        true,
    )];
    let mut a = model(FormatKind::Fwx);
    a.screens.push(event_screen(vec![unread.clone()]));
    let mut b = model(FormatKind::Fwx);
    b.screens.push(event_screen(vec![read]));
    let report = compare(&a, &b);
    assert!(!report.differs, "{report:?}");
    let tags = report
        .not_compared
        .iter()
        .find(|row| row.what.starts_with("animation tags not read"))
        .expect("unread tag row");
    assert_eq!(tags.what, "animation tags not read (1): visibility 1");
    assert_eq!(tags.only_in, Some("A"));
    let names = report
        .not_compared
        .iter()
        .find(|row| row.what.starts_with("animations not read"))
        .expect("unknown name row");
    assert_eq!(names.what, "animations not read (1): Magic 1");
    assert_eq!(names.only_in, Some("A"));
    // An unread tag on just the panel side is reported on that side and is not a difference.
    let mut p1 = model(FormatKind::Fwx);
    p1.screens.push(event_screen(vec![unread.clone()]));
    let mut p2 = model(FormatKind::Fwx);
    p2.screens.push(event_screen(vec![unread]));
    for report in [compare(&a, &b), compare(&p1, &p2)] {
        assert!(!report.differs, "{report:?}");
    }
    let both = compare(&p1, &p2);
    assert_eq!(
        both.not_compared
            .iter()
            .filter(|row| row.what == "animation tags not read (1): visibility 1")
            .count(),
        2
    );
}

#[test]
fn unpaired_widget_summary_still_names_animations() {
    let mut changed_widget = event_widget(None, "Changed", vec!["SetBit(Tag_A)"]);
    changed_widget.wraps = vec![
        super::super::model::WidgetWrapModel {
            kind: "appearance".into(),
            tag: Some("Level_SP".into()),
            label: "appearance by Level_SP".into(),
            known: true,
            appearance: None,
            detail: None,
        },
        super::super::model::WidgetWrapModel {
            kind: "measurement".into(),
            tag: Some("Speed".into()),
            label: "measurement by Speed".into(),
            known: true,
            appearance: None,
            detail: None,
        },
    ];
    let mut model_a = model(FormatKind::Fwx);
    model_a.screens.push(event_screen(vec![changed_widget]));
    let mut model_b = model(FormatKind::Fwx);
    model_b.screens.push(event_screen(Vec::new()));
    let report = compare(&model_a, &model_b);
    assert!(report.differs, "{report:?}");
    let summary = report.screens.as_ref().unwrap().differ_rows[0]
        .fields
        .iter()
        .flat_map(|field| [field.a.clone(), field.b.clone()])
        .find(|value| value.contains("appearance by Level_SP"))
        .expect("animation label in widget difference summary");
    assert!(summary.contains("measurement by Speed"), "{summary}");
}

#[test]
fn appearance_details_compare_only_when_kind_tag_and_both_details_are_known() {
    use sclbench_hmi::{Appearance, AppearanceDetail, AppearanceKind, AppearanceRow};
    let row = |background| AppearanceRow {
        from: 0,
        to: 10,
        foreground: 0x000000,
        background,
        flashing: false,
    };
    let known = |kind: AppearanceKind, background| {
        Some(AppearanceDetail::Known(Appearance {
            kind,
            rows: vec![row(background)],
        }))
    };
    let wrap = |detail: Option<AppearanceDetail>| super::super::model::WidgetWrapModel {
        kind: "appearance".into(),
        tag: Some("Level_SP".into()),
        label: "appearance by Level_SP".into(),
        known: true,
        appearance: detail,
        detail: None,
    };
    let panel_with = |detail: Option<AppearanceDetail>| {
        let mut m = model(FormatKind::Fwx);
        let mut widget = event_widget(None, "Start", Vec::new());
        widget.wraps = vec![wrap(detail)];
        m.screens.push(event_screen(vec![widget]));
        m
    };

    let base = panel_with(known(AppearanceKind::Integer, 0x00cccccc));
    let same = compare(&base, &base);
    assert!(!same.differs, "{same:?}");
    assert!(same.not_compared.iter().all(|r| {
        !r.what.starts_with("animation details")
            && !r.what.starts_with("appearance details not read")
    }));

    let changed = panel_with(known(AppearanceKind::Integer, 0x00ff0000));
    let report = compare(&base, &changed);
    assert!(report.differs, "{report:?}");
    let fields = &report.screens.as_ref().unwrap().differ_rows[0].fields;
    assert_eq!(fields.len(), 1, "{fields:?}");
    assert!(
        fields[0]
            .name
            .contains("appearance by Level_SP, range 0..10")
    );
    assert!(fields[0].a.contains("background #cccccc"), "{fields:?}");
    assert!(fields[0].b.contains("background #ff0000"), "{fields:?}");
    assert!(report.not_compared.iter().all(|r| {
        !r.what.starts_with("animation details")
            && !r.what.starts_with("appearance details not read")
    }));

    let other_type = panel_with(known(AppearanceKind::Binary, 0x00cccccc));
    let report = compare(&base, &other_type);
    assert!(report.differs, "{report:?}");
    let fields = &report.screens.as_ref().unwrap().differ_rows[0].fields;
    assert_eq!(fields.len(), 1, "{fields:?}");
    assert!(fields[0].name.ends_with(" type"), "{fields:?}");
    assert_eq!(
        (fields[0].a.as_str(), fields[0].b.as_str()),
        ("integer", "binary")
    );

    for reason in ["bit position 2", "appearance bit mask 0xfffffffc"] {
        let unread = panel_with(Some(AppearanceDetail::Unread(reason.into())));
        let report = compare(&base, &unread);
        assert!(!report.differs, "{report:?}");
        let expected = format!("appearance details not read (1): {reason} 1");
        assert!(
            report.not_compared.iter().any(|r| r.what == expected),
            "{:?}",
            report.not_compared
        );
    }
}

#[test]
fn visibility_enable_and_movement_details_compare_and_count_unproven_reasons() {
    use sclbench_hmi::{
        AnimationDetail, EnableDetail, MovementDetail, Visibility, VisibilityCondition,
        VisibilityDetail,
    };
    let wrap = |kind: &str, tag: &str, label: &str, detail: Option<AnimationDetail>| {
        super::super::model::WidgetWrapModel {
            kind: kind.into(),
            tag: Some(tag.into()),
            label: label.into(),
            known: true,
            appearance: None,
            detail,
        }
    };
    let visibility = |visible, from, to| {
        Some(AnimationDetail::Visibility(VisibilityDetail::Known(
            Visibility { visible, from, to },
        )))
    };
    let enable = |enabled, from, to| {
        Some(AnimationDetail::Enable(EnableDetail::Known {
            enabled,
            from,
            to,
        }))
    };
    let movement = |from, to, dx, dy| {
        Some(AnimationDetail::Movement(MovementDetail::Known {
            from,
            to,
            dx,
            dy,
        }))
    };
    let panel = |visibility_detail, enable_detail, movement_detail| {
        let mut m = model(FormatKind::Fwx);
        let mut widget = event_widget(None, "Start", Vec::new());
        widget.wraps = vec![
            wrap(
                "visibility",
                "Pump_On",
                "visible by Pump_On",
                visibility_detail,
            ),
            wrap("enable", "Pump_On", "enabled by Pump_On", enable_detail),
            wrap("movement", "Level_SP", "moves by Level_SP", movement_detail),
        ];
        m.screens.push(event_screen(vec![widget]));
        m
    };
    let base = panel(
        visibility(true, 1, 1),
        enable(true, 1, 1),
        movement(0, 1, 0, 95),
    );
    let same = compare(&base, &base);
    assert!(!same.differs, "{same:?}");
    assert!(same.not_compared.iter().all(|row| {
        !row.what.starts_with("visibility details")
            && !row.what.starts_with("enable details")
            && !row.what.starts_with("movement details")
    }));
    let cases = [
        (
            panel(
                visibility(false, 1, 1),
                enable(true, 1, 1),
                movement(0, 1, 0, 95),
            ),
            "visibility by Pump_On state",
            "visible",
            "hidden",
        ),
        (
            panel(
                visibility(true, 2, 2),
                enable(true, 1, 1),
                movement(0, 1, 0, 95),
            ),
            "visibility by Pump_On range",
            "1..1",
            "2..2",
        ),
        (
            panel(
                visibility(true, 1, 1),
                enable(true, 1, 2),
                movement(0, 1, 0, 95),
            ),
            "enable by Pump_On range",
            "1..1",
            "1..2",
        ),
        (
            panel(
                visibility(true, 1, 1),
                enable(true, 1, 1),
                movement(0, 1, 0, 96),
            ),
            "movement by Level_SP shift",
            "dy 95",
            "dy 96",
        ),
    ];
    for (changed, name_part, a_part, b_part) in cases {
        let report = compare(&base, &changed);
        assert!(report.differs, "{report:?}");
        let screens = report.screens.as_ref().unwrap();
        assert_eq!(screens.differs, 1, "{screens:?}");
        let fields = &screens.differ_rows[0].fields;
        assert_eq!(fields.len(), 1, "{fields:?}");
        assert!(fields[0].name.contains(name_part), "{fields:?}");
        assert!(fields[0].a.contains(a_part), "{fields:?}");
        assert!(fields[0].b.contains(b_part), "{fields:?}");
    }

    // A disabled enable state is shown but never compared.
    let disabled = panel(
        visibility(true, 1, 1),
        enable(false, 1, 1),
        movement(0, 1, 0, 95),
    );
    let report = compare(&base, &disabled);
    assert!(!report.differs, "{report:?}");
    let row = report
        .not_compared
        .iter()
        .find(|row| row.what.starts_with("enable details not compared"))
        .expect("disabled enable row");
    assert_eq!(row.only_in, Some("B"));
    assert_eq!(
        row.what,
        "enable details not compared (1): disabled state of enable not proven 1"
    );

    // A SYMB visibility condition is shown, with its state not compared.
    let condition = VisibilityDetail::Condition(VisibilityCondition {
        count: 1,
        mode: 4,
        mask: 1,
        states: [0, 1],
    });
    assert!(condition.show_lines("visibility by Tag")[0].contains("SYMB condition"));
    let conditioned = panel(
        Some(AnimationDetail::Visibility(condition)),
        enable(true, 1, 1),
        movement(0, 1, 0, 95),
    );
    let report = compare(&base, &conditioned);
    assert!(!report.differs, "{report:?}");
    let row = report
        .not_compared
        .iter()
        .find(|row| row.what.starts_with("visibility details not compared"))
        .expect("SYMB condition row");
    assert!(
        row.what.contains("SYMB condition state") && row.what.ends_with(" 1"),
        "{row:?}"
    );

    // A movement kind other than vertical is shown with the kind named.
    let horizontal = MovementDetail::Unproven("movement kind MovementHorizontal not proven".into());
    assert!(horizontal.show_lines("moves by Tag")[0].contains("MovementHorizontal"));
    let unproven = panel(
        visibility(true, 1, 1),
        enable(true, 1, 1),
        Some(AnimationDetail::Movement(horizontal)),
    );
    let report = compare(&base, &unproven);
    assert!(!report.differs, "{report:?}");
    let row = report
        .not_compared
        .iter()
        .find(|row| row.what.starts_with("movement details not compared"))
        .expect("unproven movement row");
    assert!(row.what.contains("MovementHorizontal"), "{row:?}");
}

#[test]
fn panel_copy_with_one_animation_tag_changed_or_one_removed_is_one_difference() {
    use panel_testfile::{Builder, datalink, screen, string_store, var, widget_with_event_refs};
    let rec = |refs: &[(u16, u16)], body: &[u8]| {
        let mut out = Vec::new();
        out.extend_from_slice(&1u32.to_le_bytes());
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
    let rgb = |value: u32| [(value >> 16) as u8, (value >> 8) as u8, value as u8, 0];
    let appearance_symb = |var_index: u16, rows: &[(i32, i32, u32, u32, u8)]| {
        let mut body = Vec::new();
        body.extend_from_slice(&(rows.len() as u16).to_le_bytes());
        body.extend_from_slice(&1u16.to_le_bytes());
        for &(from, to, _, _, _) in rows {
            body.extend_from_slice(&from.to_le_bytes());
            body.extend_from_slice(&to.to_le_bytes());
        }
        body.extend_from_slice(&[0x00, 0x04, 0x09, 0x00]);
        body.extend_from_slice(&[0, 0, 0, 0, 0xcc, 0xcc, 0xcc, 0, 0]);
        for &(_, _, foreground, background, flashing) in rows {
            body.extend_from_slice(&rgb(foreground));
            body.extend_from_slice(&rgb(background));
            body.push(flashing);
        }
        rec(&[(1, var_index)], &body)
    };
    let adapt = |symb_index: u16| rec(&[(9, symb_index)], &[0u8; 12]);
    let panel = |adapt_index: Option<u16>, rows: &[(i32, i32, u32, u32, u8)]| {
        let refs: Vec<(u16, u16, u32)> = adapt_index
            .map(|index| (44, index, 0x0001_0001))
            .into_iter()
            .collect();
        Builder::new()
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
                "SYMB",
                9,
                vec![appearance_symb(0, rows), appearance_symb(1, rows)],
            )
            .section("ADAPTDYNATTRIBU", 44, vec![adapt(0), adapt(1)])
            .section(
                "VIEW_BUTTONS",
                15,
                vec![widget_with_event_refs(
                    Some(1),
                    &refs,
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
            .build()
    };
    let rows = [
        (0, 10, 0x000000, 0xcccccc, 0),
        (11, 20, 0x112233, 0x445566, 0),
    ];
    let base = panel(Some(0), &rows);
    let other_tag = panel(Some(1), &rows);
    let removed = panel(None, &rows);
    let root = std::env::temp_dir().join(format!("sclbench-anim-panel-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let compare_bytes = |a: &[u8], b: &[u8]| {
        let pa = root.join("a.fwx");
        let pb = root.join("b.fwx");
        std::fs::write(&pa, a).unwrap();
        std::fs::write(&pb, b).unwrap();
        super::super::compare_sources(
            &super::super::PanelSource::path(&pa),
            &super::super::PanelSource::path(&pb),
        )
        .unwrap()
    };
    for (bytes, expect) in [
        (&base, "appearance by Tag_A"),
        (&other_tag, "appearance by Tag_B"),
    ] {
        let data = sclbench_hmi::Pdata::parse(bytes).unwrap();
        let labels: Vec<_> = data.screens[0].widgets[0]
            .wraps
            .iter()
            .map(|wrap| wrap.label())
            .collect();
        assert_eq!(labels, vec![expect], "skipped {:?}", data.skipped);
    }
    let same = compare_bytes(&base, &base);
    assert!(!same.differs, "{same:?}");
    assert!(same.not_compared.iter().all(|row| {
        !row.what.starts_with("animation details")
            && !row.what.starts_with("appearance details not read")
    }));
    for (changed, expected_b) in [(other_tag, "appearance by Tag_B"), (removed, "none")] {
        let report = compare_bytes(&base, &changed);
        assert!(report.differs, "{report:?}");
        let screens = report.screens.as_ref().unwrap();
        assert_eq!(screens.differs, 1, "{screens:?}");
        let fields = &screens.differ_rows[0].fields;
        assert_eq!(fields.len(), 1, "{fields:?}");
        assert!(fields[0].name.ends_with(" animations"), "{fields:?}");
        assert!(fields[0].a.contains("appearance by Tag_A"), "{fields:?}");
        assert!(fields[0].b.contains(expected_b), "{fields:?}");
    }

    // Each appearance detail change in a copy is exactly one difference.
    let mut changed_color = rows;
    changed_color[0].3 = 0x00ff00;
    let mut changed_range = rows;
    changed_range[1].0 = 12;
    let mut changed_flash = rows;
    changed_flash[0].4 = 2;
    let cases = [
        (
            panel(Some(0), &changed_color),
            "range 0..10",
            "background #cccccc",
            "background #00ff00",
        ),
        (
            panel(Some(0), &changed_range),
            "appearance by Tag_A",
            "range 11..20",
            "range 12..20",
        ),
        (
            panel(Some(0), &changed_flash),
            "range 0..10",
            "flashing no",
            "flashing yes",
        ),
        (
            panel(Some(0), &rows[..1]),
            "range 11..20",
            "background #445566",
            "none",
        ),
    ];
    for (changed, name_part, a_part, b_part) in cases {
        let report = compare_bytes(&base, &changed);
        assert!(report.differs, "{report:?}");
        let screens = report.screens.as_ref().unwrap();
        assert_eq!(screens.differs, 1, "{screens:?}");
        let fields = &screens.differ_rows[0].fields;
        assert_eq!(fields.len(), 1, "{fields:?}");
        assert!(fields[0].name.contains(name_part), "{fields:?}");
        assert!(fields[0].a.contains(a_part), "{fields:?}");
        assert!(fields[0].b.contains(b_part), "{fields:?}");
    }
    let negative_rows = [
        (-10, 0, 0x000000, 0xcccccc, 0),
        (-9, 0, 0x000000, 0xcccccc, 0),
    ];
    let negative_base = panel(Some(0), &negative_rows[..1]);
    let same_negative = compare_bytes(&negative_base, &negative_base);
    assert!(!same_negative.differs, "{same_negative:?}");
    let changed_negative = panel(Some(0), &negative_rows[1..]);
    let report = compare_bytes(&negative_base, &changed_negative);
    assert!(report.differs, "{report:?}");
    let screens = report.screens.as_ref().unwrap();
    assert_eq!(screens.differs, 1, "{screens:?}");
    let fields = &screens.differ_rows[0].fields;
    assert_eq!(fields.len(), 1, "{fields:?}");
    assert!(fields[0].a.contains("range -10..0"), "{fields:?}");
    assert!(fields[0].b.contains("range -9..0"), "{fields:?}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn panel_copy_with_one_visibility_range_or_movement_end_changed_is_one_difference() {
    use panel_testfile::{Builder, datalink, screen, string_store, var, widget};
    let rec = |refs: &[(u16, u16, u32)], body: &[u8]| {
        let mut out = Vec::new();
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&(refs.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        for &(section, index, field3) in refs {
            out.extend_from_slice(&section.to_le_bytes());
            out.extend_from_slice(&index.to_le_bytes());
            out.extend_from_slice(&field3.to_le_bytes());
        }
        out.extend_from_slice(body);
        out
    };
    let limit = |visible: bool, from: i64, to: i64| {
        let mut body = vec![0u8; 40];
        body[1] = if visible { 0x7c } else { 0x74 };
        body[8..16].copy_from_slice(&17u64.to_le_bytes());
        body[16..24].copy_from_slice(&from.to_le_bytes());
        body[24..32].copy_from_slice(&17u64.to_le_bytes());
        body[32..40].copy_from_slice(&to.to_le_bytes());
        rec(&[(1, 0, 0)], &body)
    };
    let dark = |limit_index: u16| {
        let mut body = Vec::new();
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&15u16.to_le_bytes());
        body.extend_from_slice(&2u32.to_le_bytes());
        rec(&[(17, limit_index, 0x10)], &body)
    };
    let adapt = |from: f64, to: f64, y1: u16| {
        let mut body = Vec::new();
        body.extend_from_slice(&2u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&from.to_le_bytes());
        body.extend_from_slice(&to.to_le_bytes());
        for value in [216u16, 120, 216, y1] {
            body.extend_from_slice(&value.to_le_bytes());
        }
        rec(&[(1, 0, 0)], &body)
    };
    let movement = |adapt_index: u16| {
        let mut body = Vec::new();
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&15u16.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        rec(&[(260, adapt_index, 0x0019_013a)], &body)
    };
    let panel = |visible: bool, from: i64, to: i64, move_to: f64, y1: u16| {
        Builder::new()
            .section(
                "STRINGSTORE",
                4,
                vec![string_store(&[0x0409], &[vec!["V", "M"]])],
            )
            .section(
                "DATALINK_READWR",
                2,
                vec![datalink(0, 2, 10, 0, 0, 2, 16, 1, 1000, 0)],
            )
            .section("VAR", 1, vec![var("Tag_A", &[(0x35, 0)], 0)])
            .section("LIMIT", 17, vec![limit(visible, from, to)])
            .section("VIEW_MOVE_ADAPT", 260, vec![adapt(0.0, move_to, y1)])
            .section("VIEW_DARK", 115, vec![dark(0)])
            .section("VIEW_MOVE", 6, vec![movement(0)])
            .section(
                "VIEW_BUTTONS",
                15,
                vec![
                    widget(Some(1), None, Some((10, 10, 50, 30)), false),
                    widget(Some(2), None, Some((10, 50, 50, 70)), false),
                ],
            )
            .section(
                "SCREEN",
                8,
                vec![screen("Main", 320, 240, &[(0, 115), (0, 6)], true)],
            )
            .build()
    };
    let base = panel(true, 1, 1, 1.0, 215);
    let root = std::env::temp_dir().join(format!("sclbench-anim-details-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let compare_bytes = |a: &[u8], b: &[u8]| {
        let pa = root.join("a.fwx");
        let pb = root.join("b.fwx");
        std::fs::write(&pa, a).unwrap();
        std::fs::write(&pb, b).unwrap();
        super::super::compare_sources(
            &super::super::PanelSource::path(&pa),
            &super::super::PanelSource::path(&pb),
        )
        .unwrap()
    };
    let parsed = sclbench_hmi::Pdata::parse(&base).unwrap();
    assert!(parsed.skipped.is_empty(), "{:?}", parsed.skipped);
    let labels: Vec<_> = parsed.screens[0]
        .widgets
        .iter()
        .flat_map(|widget| widget.wraps.iter().map(|wrap| wrap.label()))
        .collect();
    assert_eq!(labels, ["visible by Tag_A", "moves by Tag_A"]);
    let same = compare_bytes(&base, &base);
    assert!(!same.differs, "{same:?}");
    assert!(same.not_compared.iter().all(|row| {
        !row.what.starts_with("visibility details")
            && !row.what.starts_with("enable details")
            && !row.what.starts_with("movement details")
    }));
    let cases = [
        (
            panel(false, 1, 1, 1.0, 215),
            "visibility by Tag_A state",
            "visible",
            "hidden",
        ),
        (
            panel(true, 2, 2, 1.0, 215),
            "visibility by Tag_A range",
            "1..1",
            "2..2",
        ),
        (
            panel(true, 1, 1, 1.0, 216),
            "movement by Tag_A shift",
            "dy 95",
            "dy 96",
        ),
    ];
    for (changed, name_part, a_part, b_part) in cases {
        let report = compare_bytes(&base, &changed);
        assert!(report.differs, "{report:?}");
        let screens = report.screens.as_ref().unwrap();
        assert_eq!(screens.differs, 1, "{screens:?}");
        let fields = &screens.differ_rows[0].fields;
        assert_eq!(fields.len(), 1, "{fields:?}");
        assert!(fields[0].name.contains(name_part), "{fields:?}");
        assert!(fields[0].a.contains(a_part), "{fields:?}");
        assert!(fields[0].b.contains(b_part), "{fields:?}");
    }
    let _ = std::fs::remove_dir_all(&root);
}
