use super::*;

#[test]
fn stl_source_headers_quote_names_that_are_no_step7_identifier() {
    let mut fc = source_block(
        BlockType::Fc,
        1,
        1,
        0,
        Some("VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n"),
    );
    fc.author = b"GETDATA_".to_vec();
    fc.family = b"A__B".to_vec();
    fc.name = b"1NAME".to_vec();
    let program = ProgramView::of_blocks(vec![fc], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    let text = &built.files["fc1.awl"];
    assert!(text.contains("AUTHOR : 'GETDATA_'"), "{text}");
    assert!(text.contains("FAMILY : 'A__B'"), "{text}");
    assert!(text.contains("NAME : '1NAME'"), "{text}");
}
