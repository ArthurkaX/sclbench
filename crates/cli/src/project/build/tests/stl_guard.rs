use super::*;

#[test]
fn stl_sources_leaves_a_block_with_a_raw_call_frame_to_copy() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let mut fc = source_block(BlockType::Fc, 1, 1, 0, Some(declaration));
    fc.subblocks[0].code = vec![0x10, 0x0e];
    let program = ProgramView::of_blocks(vec![fc], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    assert_eq!((built.stl, built.copied), (0, 1));
    assert!(!built.files.contains_key("fc1.awl"));
    assert!(built.files[ORDER].contains("FC1\tcopy\r\n"));
    let report = built.report("p").join("\n");
    assert!(
        report.contains("CALL frame not folded: CALL frame at 0x0000 is not folded"),
        "{report}"
    );
}

const SFB12_RECORD: &[u8] = &[1, 0, 0, 6, 0, 0, 0, 0x1b, 0x0c, 0, 0x11, 0x04, 0];
const FB20_RECORD: &[u8] = &[1, 0, 0, 6, 0, 0, 0, 0x15, 0x14, 0, 0x11, 0x04, 0];

fn fb_with_interface(number: u32, attributes: u32, interface: &[u8], declaration: &str) -> Block {
    let mut fb = source_block(BlockType::Fb, number, 1, attributes, Some(declaration));
    fb.subblocks[0].interface = interface.to_vec();
    fb
}

#[test]
fn attribute_0x04_with_a_direct_comm_sfb_is_written() {
    let fb = fb_with_interface(
        1,
        0x04,
        SFB12_RECORD,
        "VAR\r\n  link : SFB 12;\r\nEND_VAR\r\n",
    );
    let program = ProgramView::of_blocks(vec![fb], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    assert_eq!((built.stl, built.copied), (1, 0));
    assert!(built.files.contains_key("fb1.awl"));
}

#[test]
fn attribute_0x04_without_a_direct_comm_sfb_is_refused() {
    let declaration = "VAR\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let fb = source_block(BlockType::Fb, 1, 1, 0x04, Some(declaration));
    let program = ProgramView::of_blocks(vec![fb], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    assert_eq!((built.stl, built.copied), (0, 1));
    assert!(!built.files.contains_key("fb1.awl"));
    let report = built.report("p").join("\n");
    assert!(
        report.contains("attribute 0x04 is set but the block declares no SFB 12 or SFB 13"),
        "{report}"
    );
}

#[test]
fn a_direct_comm_sfb_without_attribute_0x04_is_refused() {
    let fb = fb_with_interface(1, 0, SFB12_RECORD, "VAR\r\n  link : SFB 12;\r\nEND_VAR\r\n");
    let program = ProgramView::of_blocks(vec![fb], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    assert_eq!((built.stl, built.copied), (0, 1));
    let report = built.report("p").join("\n");
    assert!(
        report.contains("attribute 0x04 is clear but the block declares SFB 12"),
        "{report}"
    );
}

#[test]
fn a_held_fb_with_attribute_0x04_refuses_its_holder() {
    let inner = fb_with_interface(
        20,
        0x04,
        SFB12_RECORD,
        "VAR\r\n  link : SFB 12;\r\nEND_VAR\r\n",
    );
    let outer = fb_with_interface(1, 0, FB20_RECORD, "VAR\r\n  held : FB 20;\r\nEND_VAR\r\n");
    let program = ProgramView::of_blocks(vec![outer, inner], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    assert_eq!((built.stl, built.copied), (1, 1));
    assert!(built.files.contains_key("fb20.awl"));
    assert!(!built.files.contains_key("fb1.awl"));
    let report = built.report("p").join("\n");
    assert!(
        report.contains("attribute 0x04 is clear but its multi-instance FB 20 has attribute 0x04"),
        "{report}"
    );
}
