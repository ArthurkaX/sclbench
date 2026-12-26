use super::*;

fn ob_record() -> Vec<u8> {
    let mut bytes = vec![1, 0, 0, 0x14, 0, 0, 0];
    for _ in 0..6 {
        bytes.extend([0x02, 0x05]);
    }
    for _ in 0..3 {
        bytes.extend([0x05, 0x05]);
    }
    bytes.extend([0x0e, 0x05]);
    bytes
}

fn ob_source_block(
    number: u32,
    code: &[u8],
    interface: Vec<u8>,
    declaration: Option<&str>,
) -> Block {
    let mut b = source_block(BlockType::Ob, number, 1, 1, declaration);
    b.subblocks[0].code = code.to_vec();
    b.subblocks[0].interface = interface;
    b
}

#[test]
fn stl_sources_writes_an_ob_from_its_recorded_var_temp() {
    let ob = ob_source_block(1, &[0x65, 0x00], ob_record(), None);
    let program = ProgramView::of_blocks(vec![ob], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    let report = built.report("p").join("\n");
    assert_eq!((built.stl, built.copied), (1, 0), "{report}");
    let text = &built.files["ob1.awl"];
    assert!(text.contains("ORGANIZATION_BLOCK OB 1"), "{text}");
    assert!(text.contains("VAR_TEMP"), "{text}");
    assert!(text.contains("TEMP0 : BYTE;"), "{text}");
    assert!(text.contains("TEMP9 : DATE_AND_TIME;"), "{text}");
    assert!(text.contains("END_VAR"), "{text}");
    assert!(text.contains("BEGIN"), "{text}");
    assert!(text.contains("END_ORGANIZATION_BLOCK"), "{text}");
    assert!(!text.contains("OB1_EV_CLASS"), "{text}");
    assert!(
        built.files[ORDER].contains("OB1\tob1.awl"),
        "{}",
        built.files[ORDER]
    );
    let plain = build_with(&program, &Edits::new(), false);
    assert_eq!(plain.copied, 1);
    assert!(!plain.files.contains_key("ob1.awl"));
}

#[test]
fn stl_sources_refuses_an_ob_with_less_than_twenty_bytes_of_temp_layout() {
    let mut short = vec![1, 0, 0, 0x0c, 0, 0, 0];
    for _ in 0..6 {
        short.extend([0x02, 0x05]);
    }
    let ob = ob_source_block(2, &[0x65, 0x00], short, None);
    let program = ProgramView::of_blocks(vec![ob], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    assert_eq!((built.stl, built.copied), (0, 1));
    assert!(!built.files.contains_key("ob2.awl"));
    let report = built.report("p").join("\n");
    assert!(report.contains("fewer than the 20 bytes"), "{report}");
}

#[test]
fn stl_sources_refuses_an_ob_whose_declaration_text_does_not_match_its_record_layout() {
    let declaration = "VAR_TEMP\r\n  TEMP0 : INT;\r\n  TEMP1 : INT;\r\n  TEMP2 : INT;\r\n  \
                       TEMP3 : INT;\r\n  TEMP4 : INT;\r\n  TEMP5 : INT;\r\n  \
                       TEMP6 : INT;\r\n  TEMP7 : INT;\r\n  TEMP8 : INT;\r\n  \
                       TEMP9 : INT;\r\nEND_VAR\r\n";
    let ob = ob_source_block(3, &[0x65, 0x00], ob_record(), Some(declaration));
    let program = ProgramView::of_blocks(vec![ob], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    let report = built.report("p").join("\n");
    assert_eq!((built.stl, built.copied), (0, 1), "{report}");
    assert!(!built.files.contains_key("ob3.awl"));
    assert!(
        report.contains("do not have the layout") || report.contains("do not lay out"),
        "{report}"
    );
}

fn ob_entries_record(entries: &[u8]) -> Vec<u8> {
    let len = u16::try_from(entries.len()).unwrap();
    let mut bytes = vec![1, 0, 0, len.to_le_bytes()[0], len.to_le_bytes()[1], 0, 0];
    bytes.extend(entries);
    bytes
}

fn temp_text(lines: &[&str]) -> String {
    let mut text = String::from("VAR_TEMP\r\n");
    for line in lines {
        text.push_str("  ");
        text.push_str(line);
        text.push_str("\r\n");
    }
    text.push_str("END_VAR\r\n");
    text
}

#[test]
fn stl_sources_refuses_an_ob_whose_struct_member_type_differs_with_the_same_size() {
    let mut entries = Vec::new();
    for _ in 0..6 {
        entries.extend([0x02, 0x05]);
    }
    entries.extend([0x11, 0x05, 0x02, 0x05, 0x05, 0x04, 0x05]);
    entries.extend([0x0e, 0x05, 0x05, 0x05]);
    let declaration = temp_text(&[
        "TEMP0 : BYTE;",
        "TEMP1 : BYTE;",
        "TEMP2 : BYTE;",
        "TEMP3 : BYTE;",
        "TEMP4 : BYTE;",
        "TEMP5 : BYTE;",
        "TEMP6 : STRUCT",
        " TEMP7 : INT;",
        " TEMP8 : INT;",
        "END_STRUCT;",
        "TEMP9 : DATE_AND_TIME;",
        "TEMP10 : INT;",
    ]);
    let ob = ob_source_block(
        4,
        &[0x65, 0x00],
        ob_entries_record(&entries),
        Some(&declaration),
    );
    let program = ProgramView::of_blocks(vec![ob], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    let report = built.report("p").join("\n");
    assert_eq!((built.stl, built.copied), (0, 1), "{report}");
    assert!(report.contains("do not have the layout"), "{report}");
}

#[test]
fn stl_sources_refuses_an_ob_whose_array_bounds_differ_with_the_same_size() {
    let mut entries = Vec::new();
    for _ in 0..6 {
        entries.extend([0x02, 0x05]);
    }
    entries.extend([
        0x10, 0x05, 0x01, 0x00, 0x00, 0x03, 0x00, 0x05, 0x05, 0x0e, 0x05,
    ]);
    let declaration = temp_text(&[
        "TEMP0 : BYTE;",
        "TEMP1 : BYTE;",
        "TEMP2 : BYTE;",
        "TEMP3 : BYTE;",
        "TEMP4 : BYTE;",
        "TEMP5 : BYTE;",
        "TEMP6 : ARRAY [1 .. 4] OF INT;",
        "TEMP7 : DATE_AND_TIME;",
    ]);
    let ob = ob_source_block(
        5,
        &[0x65, 0x00],
        ob_entries_record(&entries),
        Some(&declaration),
    );
    let program = ProgramView::of_blocks(vec![ob], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    let report = built.report("p").join("\n");
    assert_eq!((built.stl, built.copied), (0, 1), "{report}");
    assert!(report.contains("do not have the layout"), "{report}");
}
