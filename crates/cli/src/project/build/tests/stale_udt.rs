use super::*;

/// A UDT whose current layout is one DINT.
fn changed_udt() -> Block {
    block(
        BlockType::Udt,
        5,
        1,
        1,
        Vec::new(),
        "  STRUCT \r\n   X : DINT ;\r\n  END_STRUCT ;".into(),
    )
}

/// An FB of STL whose interface record was compiled when UDT5 was one INT
/// (`STRUCT X : INT`), while UDT5 now declares a DINT.
fn stale_fb(number: u32) -> Block {
    let mut fb = source_block(
        BlockType::Fb,
        number,
        1,
        0,
        Some("VAR\r\n  DATA : UDT 5;\r\nEND_VAR\r\n"),
    );
    fb.subblocks[0].interface = vec![1, 0, 0, 5, 0, 0, 0, 0x11, 0x04, 0x01, 0x05, 0x04];
    fb
}

#[test]
fn a_source_fb_compiled_before_its_udt_changed_is_copied() {
    let program = ProgramView::of_blocks(vec![changed_udt(), stale_fb(7)], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    assert_eq!(built.copied, 2);
    assert_eq!(built.stl, 0);
    assert_eq!(built.sources, 0);
    assert!(
        !built.files.contains_key("udt5.awl"),
        "{:?}",
        built.files.keys()
    );
    assert!(
        !built.files.contains_key("fb7.awl"),
        "{:?}",
        built.files.keys()
    );
    let order = &built.files[ORDER];
    assert!(order.contains("FB7\tcopy\r\n"), "{order}");
    let report = built.report("p").join("\n");
    assert!(
        report.contains("copy\tp\tFB7\tcompiled before UDT5 changed: X INT, now DINT"),
        "{report}"
    );
}

#[test]
fn a_stale_fb_carries_names_and_missing_interfaces_are_not_guessed() {
    let row = row(1, "UDT5", "X", "Count", NameStatus::Accepted);
    let names = Names::of_rows(&[row], "00000001", &[NameStatus::Accepted]);
    let program = ProgramView::of_blocks(vec![changed_udt(), stale_fb(7)], names);
    let named = build_with(&program, &Edits::new(), true);
    assert_eq!(named.copied, 1);
    assert!(
        named
            .report("p")
            .join("\n")
            .contains("compiled before UDT5 changed"),
        "{}",
        named.report("p").join("\n")
    );

    let mut no_record = stale_fb(7);
    no_record.subblocks[0].interface.clear();
    let plain = ProgramView::of_blocks(vec![changed_udt(), no_record], Names::default());
    let built = build_with(&plain, &Edits::new(), true);
    assert!(
        !built.report("p").join("\n").contains("compiled before UDT"),
        "{}",
        built.report("p").join("\n")
    );
}

#[test]
fn the_instance_db_of_a_stale_fb_follows_it() {
    let mut list = vec![changed_udt(), stale_fb(7)];
    list.push(block(
        BlockType::Db,
        21,
        1,
        10,
        vec![0x0a, 7, 0, 5, 0, 0, 0, 0x11, 0x04, 0x01, 0x05, 0x04],
        vec![0, 0],
    ));
    let program = ProgramView::of_blocks(list, Names::default());
    let built = build_with(&program, &Edits::new(), true);
    let order = &built.files[ORDER];
    assert!(order.contains("FB7\tcopy\r\n"), "{order}");
    assert!(order.contains("DB21\tcopy\r\n"), "{order}");
    assert!(
        order.find("FB7\tcopy").unwrap() < order.find("DB21\tcopy").unwrap(),
        "{order}"
    );
    let report = built.report("p").join("\n");
    assert!(
        report.contains("copy\tp\tDB21\tinstance DB of copied FB FB7"),
        "{report}"
    );
}

#[test]
fn a_newer_udt_with_the_same_layout_is_not_a_reason() {
    let udt = changed_udt();
    let mut fb = stale_fb(7);
    // the record holds DINT too, the layout UDT5 has now
    fb.subblocks[0].interface = vec![1, 0, 0, 5, 0, 0, 0, 0x11, 0x04, 0x01, 0x07, 0x04];
    let program = ProgramView::of_blocks(vec![udt, fb], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    assert_eq!(built.copied, 1);
    assert!(
        !built.files.contains_key("udt5.awl"),
        "{:?}",
        built.files.keys()
    );
    assert!(
        built.files.contains_key("fb7.awl"),
        "{:?}",
        built.files.keys()
    );
}

/// A source FB using UDT5 and a multi-instance of `multi`, whose interface
/// record holds the layout UDT5 had when it was compiled (INT).
fn stale_fb_with_parts(number: u32, multi: u8) -> Block {
    let mut fb = source_block(
        BlockType::Fb,
        number,
        1,
        0,
        Some("VAR\r\n  DATA : UDT 5;\r\n  INST : FB 9;\r\nEND_VAR\r\n"),
    );
    fb.subblocks[0].interface = record_using_udt(multi, 0x05);
    fb
}

/// A source FB using UDT5 and a multi-instance of `multi`, compiled against
/// UDT5's current layout (DINT).
fn fresh_fb_using_parts(number: u32, multi: u8) -> Block {
    let mut fb = source_block(
        BlockType::Fb,
        number,
        1,
        0,
        Some("VAR\r\n  DATA : UDT 5;\r\n  INST : FB 9;\r\nEND_VAR\r\n"),
    );
    fb.subblocks[0].interface = record_using_udt(multi, 0x07);
    fb
}

/// An interface record with a static STRUCT of one `ty` (UDT5's old or
/// current member) followed by a multi-instance of FB `multi`.
fn record_using_udt(multi: u8, ty: u8) -> Vec<u8> {
    vec![
        1, 0, 0, 13, 0, 0, 0, 0x11, 0x04, 0x01, ty, 0x04, 0x15, multi, 0, 0x11, 0x04, 0x01, 0x05,
        0x04,
    ]
}

/// The instance DB of FB `fb`, laid out with the same members.
fn instance_db_of(number: u32, fb: u8, multi: u8) -> Block {
    let mut record = vec![0x0a, fb, 0, 13, 0, 0, 0];
    record.extend_from_slice(&[
        0x11, 0x04, 0x01, 0x05, 0x04, 0x15, multi, 0, 0x11, 0x04, 0x01, 0x05, 0x04,
    ]);
    block(BlockType::Db, number, 1, 10, record, vec![0, 0, 0, 0])
}

/// An FB holding `fb` as a multi-instance.
fn holder_fb(number: u32, fb: u8) -> Block {
    let declaration = format!("VAR\r\n  INST : FB {fb};\r\nEND_VAR\r\n");
    let mut block = source_block(BlockType::Fb, number, 1, 0, Some(&declaration));
    block.subblocks[0].interface = vec![1, 0, 0, 6, 0, 0, 0, 0x15, fb, 0, 0x11, 0x04, 0];
    block
}

fn multi_fb(number: u32) -> Block {
    let mut fb = source_block(
        BlockType::Fb,
        number,
        1,
        0,
        Some("VAR\r\n  DATA : INT;\r\nEND_VAR\r\n"),
    );
    fb.subblocks[0].interface = vec![1, 0, 0, 2, 0, 0, 0, 0x05, 0x04];
    fb
}

#[test]
fn a_stale_fb_copies_only_itself_and_its_instance_db() {
    let program = ProgramView::of_blocks(
        vec![
            changed_udt(),
            stale_fb_with_parts(7, 9),
            instance_db_of(21, 7, 9),
            multi_fb(9),
            fresh_fb_using_parts(8, 9),
        ],
        Names::default(),
    );
    let built = build_with(&program, &Edits::new(), true);
    assert_eq!(built.copied, 3);
    assert_eq!(built.stl, 2);
    assert_eq!(built.sources, 0);
    for file in ["fb8.awl", "fb9.awl"] {
        assert!(built.files.contains_key(file), "{:?}", built.files.keys());
    }
    for file in ["udt5.awl", "fb7.awl", "db21.awl"] {
        assert!(!built.files.contains_key(file), "{:?}", built.files.keys());
    }
    let order = &built.files[ORDER];
    assert!(order.contains("FB7\tcopy\r\n"), "{order}");
    assert!(order.contains("DB21\tcopy\r\n"), "{order}");
    assert!(
        order.find("FB7\tcopy").unwrap() < order.find("DB21\tcopy").unwrap(),
        "{order}"
    );
    let report = built.report("p").join("\n");
    assert!(
        report.contains("copy\tp\tFB7\tcompiled before UDT5 changed: X INT, now DINT"),
        "{report}"
    );
    assert!(
        report.contains("copy\tp\tDB21\tinstance DB of copied FB FB7"),
        "{report}"
    );
    assert!(!report.contains("copied with"), "{report}");
}

#[test]
fn a_compiled_fb_embedding_a_stale_fb_copies_its_declaration_parts() {
    let program = ProgramView::of_blocks(
        vec![
            changed_udt(),
            stale_fb_with_parts(7, 9),
            instance_db_of(21, 7, 9),
            multi_fb(9),
            fresh_fb_using_parts(8, 9),
            holder_fb(10, 7),
        ],
        Names::default(),
    );
    let built = build_with(&program, &Edits::new(), true);
    assert_eq!(built.copied, 4);
    assert_eq!(built.stl, 2);
    assert_eq!(built.sources, 0);
    for file in ["fb8.awl", "fb10.awl"] {
        assert!(built.files.contains_key(file), "{:?}", built.files.keys());
    }
    for file in ["udt5.awl", "fb9.awl", "fb7.awl", "db21.awl"] {
        assert!(!built.files.contains_key(file), "{:?}", built.files.keys());
    }
    let report = built.report("p").join("\n");
    assert!(
        report.contains("copy\tp\tUDT5\tcopied with FB7: its declarations use it"),
        "{report}"
    );
    assert!(
        report.contains("copy\tp\tFB9\tcopied with FB7: its declarations use it"),
        "{report}"
    );
    assert!(
        report.contains("copy\tp\tDB21\tinstance DB of copied FB FB7"),
        "{report}"
    );
}

#[test]
fn unchanged_udt_stays_editable_and_edit_or_layer_name_compiles_it() {
    let inner = block(
        BlockType::Udt,
        2,
        1,
        1,
        Vec::new(),
        "  STRUCT \r\n   X : INT ;\r\n  END_STRUCT ;".into(),
    );
    let outer = block(
        BlockType::Udt,
        1,
        1,
        1,
        Vec::new(),
        "  STRUCT \r\n   ITEM : UDT 2 ;\r\n  END_STRUCT ;".into(),
    );
    let program = ProgramView::of_blocks(vec![inner.clone(), outer.clone()], Names::default());

    // Without edits or layer names: both stay copy in order.txt, yet both
    // remain readable through source_of() for `sclbench edit`.
    let built = build_with(&program, &Edits::new(), false);
    assert!(!built.files.contains_key("udt1.awl"));
    assert!(!built.files.contains_key("udt2.awl"));
    let (_, inner_src) = built.source_of("UDT2").expect("inner UDT stays editable");
    let (_, outer_src) = built.source_of("UDT1").expect("outer UDT stays editable");
    assert!(inner_src.contains("X : INT ;"), "{inner_src}");
    assert!(outer_src.contains("ITEM : UDT 2 ;"), "{outer_src}");

    // With an edit on the inner UDT: both inner and outer compile as sources.
    let edited_text = inner_src.replace("X : INT ;", "X : DINT ;");
    let edits = Edits::from([(
        "UDT2".to_owned(),
        sclbench_db::Edit {
            id: 1,
            folder: "00000001".into(),
            block: "UDT2".into(),
            text: Some(edited_text),
            base: inner_src.clone(),
            note: String::new(),
            at: String::new(),
        },
    )]);
    let edited_build = build_with(&program, &edits, false);
    assert!(edited_build.files.contains_key("udt2.awl"));
    assert!(edited_build.files.contains_key("udt1.awl"));

    // With a layer name on the inner UDT: both inner and outer compile as sources.
    let named_row = row(1, "UDT2", "X", "count", NameStatus::Accepted);
    let names = Names::of_rows(&[named_row], "00000001", &[NameStatus::Accepted]);
    let named_program = ProgramView::of_blocks(vec![inner, outer], names);
    let named_build = build_with(&named_program, &Edits::new(), false);
    assert!(named_build.files.contains_key("udt2.awl"));
    assert!(named_build.files.contains_key("udt1.awl"));
}
