use super::*;

const STL_DECL: &str =
    "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";

/// A source FB whose interface record embeds an FB of `fb` as a
/// multi-instance, with the matching STL declaration text.
fn holder_of(number: u32, fb: u8) -> Block {
    let declaration = format!("VAR\r\n  INST : FB {fb};\r\nEND_VAR\r\n");
    let mut b = source_block(BlockType::Fb, number, 1, 0, Some(&declaration));
    b.subblocks[0].interface = embedded_record(fb);
    b
}

/// An FB interface record holding an FB of `fb` as a multi-instance.
fn embedded_record(fb: u8) -> Vec<u8> {
    vec![1, 0, 0, 6, 0, 0, 0, 0x15, fb, 0, 0x11, 0x04, 0]
}

#[test]
fn a_copied_fb_copies_the_udts_and_multi_instance_fbs_of_its_declarations() {
    let udt = block(
        BlockType::Udt,
        5,
        1,
        1,
        Vec::new(),
        "  STRUCT \r\n   X : INT ;\r\n  END_STRUCT ;".into(),
    );
    let multi = source_block(
        BlockType::Fb,
        3,
        1,
        0,
        Some("VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n"),
    );
    let copied = source_block(
        BlockType::Fb,
        4,
        1,
        0x02,
        Some("VAR\r\n  DATA : UDT 5;\r\n  INST : FB 3;\r\nEND_VAR\r\n"),
    );
    let holder = holder_of(1, 4);
    let program = ProgramView::of_blocks(vec![udt, multi, copied, holder], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    assert_eq!(built.copied, 3);
    assert_eq!(built.sources, 0);
    assert_eq!(built.stl, 1);
    assert!(
        !built.files.contains_key("udt5.awl"),
        "{:?}",
        built.files.keys()
    );
    assert!(
        !built.files.contains_key("fb3.awl"),
        "{:?}",
        built.files.keys()
    );
    assert!(
        built.files.contains_key("fb1.awl"),
        "{:?}",
        built.files.keys()
    );
    let order = &built.files[ORDER];
    for block in ["UDT5", "FB3", "FB4"] {
        assert!(order.contains(&format!("{block}\tcopy\r\n")), "{order}");
    }
    let report = built.report("p").join("\n");
    assert!(
        report.contains("copy\tp\tFB3\tcopied with FB4: its declarations use it"),
        "{report}"
    );
    assert!(
        report.contains("copy\tp\tUDT5\tcopied with FB4: its declarations use it"),
        "{report}"
    );
}

#[test]
fn a_copied_fb_leaves_a_named_or_edited_part_a_source_and_says_so() {
    let list = || {
        let udt = block(
            BlockType::Udt,
            5,
            1,
            1,
            Vec::new(),
            "  STRUCT \r\n   X : INT ;\r\n  END_STRUCT ;".into(),
        );
        let multi = source_block(
            BlockType::Fb,
            3,
            1,
            0,
            Some(
                "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n",
            ),
        );
        let copied = source_block(
            BlockType::Fb,
            4,
            1,
            0x02,
            Some("VAR\r\n  DATA : UDT 5;\r\n  INST : FB 3;\r\nEND_VAR\r\n"),
        );
        let holder = holder_of(1, 4);
        vec![udt, multi, copied, holder]
    };
    let row = row(1, "UDT5", "X", "value", NameStatus::Accepted);
    let names = Names::of_rows(&[row], "00000001", &[NameStatus::Accepted]);
    let program = ProgramView::of_blocks(list(), names);
    let named = build_with(&program, &Edits::new(), true);
    assert_eq!(named.copied, 2);
    assert_eq!(named.sources, 1);
    assert_eq!(named.stl, 1);
    assert!(
        named.files.contains_key("udt5.awl"),
        "{:?}",
        named.files.keys()
    );
    assert!(
        !named.files.contains_key("fb3.awl"),
        "{:?}",
        named.files.keys()
    );
    let report = named.report("p").join("\n");
    assert!(
        report.contains(
            "stamp\tp\tFB4 declares UDT5, which the build does not copy (the layer names it): \
             UDT5 keeps a newer time stamp than the copied block"
        ),
        "{report}"
    );

    let program = ProgramView::of_blocks(list(), Names::default());
    let text = "TYPE UDT 5\n  STRUCT\n   X : INT;\n  END_STRUCT ;\nEND_TYPE\n".to_owned();
    let edit = sclbench_db::Edit {
        id: 3,
        folder: "00000001".into(),
        block: "UDT5".into(),
        text: Some(text),
        base: String::new(),
        note: String::new(),
        at: String::new(),
    };
    let edited = build_with(&program, &Edits::from([("UDT5".to_owned(), edit)]), true);
    assert_eq!(edited.copied, 2);
    assert_eq!(edited.sources, 1);
    assert_eq!(edited.stl, 1);
    let report = edited.report("p").join("\n");
    assert!(
        report.contains(
            "stamp\tp\tFB4 declares UDT5, which the build does not copy (it has an edit): \
             UDT5 keeps a newer time stamp than the copied block"
        ),
        "{report}"
    );
}

/// FB10's members as an interface record embeds them in a multi-instance:
/// IN INT, IN DINT, OUT DINT, OUT BOOL, STAT INT, REAL, BOOL (20 bytes), with
/// the multi-instance's own `15 n n 11 04 07` before them (oracle lift18 FB
/// 1792, `u1 : FB 1790`).
const FB10_EMBEDDED: &str = "15 0a 00 11 04 07 05 01 07 01 07 02 01 02 05 04 08 04 01 04";

/// [`blocks`] with FB20 and FB30 of STL, copied: FB20 holds IN0 : INT,
/// STAT1 : FB10 at byte 2 and STAT9 : INT at byte 22, its instance DB21
/// copied with it; FB30 holds STAT0 : FB20 (a nested multi-instance counts
/// twice in `11 04 04`, oracle lift19h FB 1819). OB1 does `OPN DB 21; L
/// DBW 22; BE`.
fn multi_instance_copies() -> ProgramView {
    let mut list = blocks();
    let fb20 = format!("05 01 {FB10_EMBEDDED} 05 04");
    let record = |head: &str, list: &str| bytes(&format!("{head} {list}"));
    list.push(block(
        BlockType::Fb,
        20,
        1,
        14,
        record("01 00 00 18 00 00 00", &fb20),
        bytes("65 00"),
    ));
    list.push(block(
        BlockType::Db,
        21,
        1,
        10,
        record("0a 14 00 18 00 00 00", &fb20),
        vec![0; 24],
    ));
    list.push(block(
        BlockType::Fb,
        30,
        1,
        14,
        record("01 00 00 1e 00 00 00 15 14 00 11 04 04", &fb20),
        bytes("65 00"),
    ));
    list[3].subblocks[0].code = bytes("fb 78 00 15 7e 42 00 16 65 00");
    list[3].subblocks[0].lengths[0] = 10;
    ProgramView::of_blocks(list, Names::default())
}

/// FB20, copied, holds FB10 as a multi-instance: an edit appending a
/// static to FB10 grows STAT1, and FB20's code keeps STAT9 at byte 22, so
/// FB20 is stale; so is FB30 holding FB20, DB21 laid out as FB20 was and
/// OB1 reading STAT9 in it. FB10's own instance DB15 is a source and
/// moves nothing. An initial value changed lays out nothing otherwise.
#[test]
fn a_copied_fb_holding_a_multi_instance_of_an_fb_whose_layout_changes_is_stale() {
    let program = multi_instance_copies();
    let plain = build_program(&program);
    assert!(plain.stale.is_empty());
    assert_eq!(plain.files.get("fb20.awl"), None);
    assert!(plain.files.contains_key("fb10.scl"));
    let fb10 = plain.files["fb10.scl"].replace("\r\n", "\n");
    let edit = |text: String| {
        let edit = sclbench_db::Edit {
            id: 1,
            folder: "00000001".into(),
            block: "FB10".into(),
            text: Some(text),
            base: String::new(),
            note: String::new(),
            at: String::new(),
        };
        Edits::from([("FB10".to_owned(), edit)])
    };
    let added = fb10.replace(
        "  STAT6 : BOOL := TRUE;\n",
        "  STAT6 : BOOL := TRUE;\n  Lead : INT;\n",
    );
    let built = build_with(&program, &edit(added), false);
    let held = "the layout of its variables, held there as a multi-instance";
    let stale = |block: &str, copied: &[&str], against: &str| declared::Stale {
        block: block.to_owned(),
        copied: copied.iter().map(|c| (*c).to_owned()).collect(),
        against: against.to_owned(),
    };
    assert_eq!(
        built.stale,
        [
            stale("FB10", &["FB20 (STAT1)"], held),
            stale("FB20", &["FB30 (STAT0)"], held),
            stale(
                "DB21",
                &["DB21", "OB1 (DB21.DBW 22)"],
                "its variables, which the edit moves from STAT1 (byte 2.0) on"
            ),
        ]
    );
    let report = built.report("PLC").join("\n");
    assert!(
        report.contains(&format!(
            "stale\tPLC\tFB10\tcopied FB20 (STAT1) compiled against {held}"
        )),
        "{report}"
    );
    let value = fb10.replace("STAT4 : INT := 32767;", "STAT4 : INT := 100;");
    assert!(build_with(&program, &edit(value), false).stale.is_empty());
}

#[test]
fn a_copied_fb_nobody_compiled_embeds_keeps_its_parts_as_sources() {
    let udt = block(
        BlockType::Udt,
        5,
        1,
        1,
        Vec::new(),
        "  STRUCT \r\n   X : INT ;\r\n  END_STRUCT ;".into(),
    );
    let multi = source_block(
        BlockType::Fb,
        3,
        1,
        0,
        Some("VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n"),
    );
    let copied = source_block(
        BlockType::Fb,
        4,
        1,
        0x02,
        Some("VAR\r\n  DATA : UDT 5;\r\n  INST : FB 3;\r\nEND_VAR\r\n"),
    );
    let program = ProgramView::of_blocks(vec![udt, multi, copied], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    assert_eq!(built.copied, 2);
    assert!(!built.files.contains_key("udt5.awl"));
    assert!(built.files.contains_key("fb3.awl"));
    let report = built.report("p").join("\n");
    assert!(!report.contains("copied with"), "{report}");
    assert!(report.contains("unchanged UDT"), "{report}");
    assert!(!report.contains("stamp\t"), "{report}");
}

#[test]
fn parts_embedded_two_levels_deep_are_copied() {
    let udt = block(
        BlockType::Udt,
        5,
        1,
        1,
        Vec::new(),
        "  STRUCT \r\n   X : INT ;\r\n  END_STRUCT ;".into(),
    );
    let inner = source_block(
        BlockType::Fb,
        3,
        1,
        0x02,
        Some("VAR\r\n  DATA : UDT 5;\r\nEND_VAR\r\n"),
    );
    let middle = source_block(
        BlockType::Fb,
        2,
        1,
        0x02,
        Some("VAR\r\n  INST : FB 3;\r\nEND_VAR\r\n"),
    );
    let holder = holder_of(1, 2);
    let program = ProgramView::of_blocks(vec![udt, inner, middle, holder], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    assert_eq!(built.copied, 3);
    assert_eq!(built.stl, 1);
    assert!(!built.files.contains_key("udt5.awl"));
    assert!(!built.files.contains_key("fb3.awl"));
    let report = built.report("p").join("\n");
    assert!(
        report.contains("copy\tp\tUDT5\tcopied with FB3: its declarations use it"),
        "{report}"
    );
}

#[test]
fn an_instance_db_from_source_copies_with_its_converted_fb() {
    let mut list = blocks();
    let holder = holder_of(1, 4);
    let copied = source_block(
        BlockType::Fb,
        4,
        1,
        0x02,
        Some("VAR\r\n  INST : FB 10;\r\nEND_VAR\r\n"),
    );
    list.push(copied);
    list.push(holder);
    let program = ProgramView::of_blocks(list, Names::default());
    let built = build_with(&program, &Edits::new(), true);
    assert!(
        !built.files.contains_key("fb10.scl"),
        "{:?}",
        built.files.keys()
    );
    assert!(
        !built.files.contains_key("db15.awl"),
        "{:?}",
        built.files.keys()
    );
    let report = built.report("p").join("\n");
    assert!(
        report.contains("copy\tp\tFB10\tcopied with FB4: its declarations use it"),
        "{report}"
    );
    assert!(
        report.contains("copy\tp\tDB15\tinstance DB of copied FB FB10"),
        "{report}"
    );
}

#[test]
fn a_generate_fb_keeps_its_parts_as_sources() {
    let list = blocks();
    let fb3 = source_block(BlockType::Fb, 3, 1, 0, Some(STL_DECL));
    let mut list = list;
    // FB4 has an interface record holding a multi-instance of FB3 but no
    // declaration text, so a source naming it makes the upload mechanism
    // generate it; its parts stay sources.
    let fb4 = block(BlockType::Fb, 4, 1, 14, embedded_record(3), bytes("65 00"));
    let holder = holder_of(1, 4);
    list.push(fb3);
    list.push(fb4);
    list.push(holder);
    let program = ProgramView::of_blocks(list, Names::default());
    let built = build_with(&program, &Edits::new(), true);
    assert!(
        built.files.contains_key("fb3.awl"),
        "{:?}",
        built.files.keys()
    );
    assert!(!built.files.contains_key("fb4.awl"));
    let report = built.report("p").join("\n");
    assert!(report.contains("generate\tp\tFB4"), "{report}");
    assert!(!report.contains("copied with FB4"), "{report}");
}
