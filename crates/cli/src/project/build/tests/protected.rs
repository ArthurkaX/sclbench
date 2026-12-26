use super::*;

#[test]
fn a_user_know_how_protected_block_is_written_as_a_source() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let mut user = source_block(BlockType::Fc, 1, 1, 0x40, Some(declaration));
    user.author = b"USER".to_vec();
    user.subblocks[0].password = 3;
    let program = ProgramView::of_blocks(vec![user], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    assert_eq!(built.stl, 1);
    assert_eq!(built.copied, 0);
    let order = &built.files[ORDER];
    assert!(
        order.contains("FC1\tfc1_Function.awl\r\n") || order.contains("FC1\t"),
        "{order}"
    );
    assert!(!order.contains("FC1\tcopy"), "{order}");
    let report = built.report("p").join("\n");
    assert!(!report.contains("KNOW_HOW_PROTECT"), "{report}");
    assert!(!report.contains("know-how protected"), "{report}");
    assert!(!report.contains("copy\tp\tFC1"), "{report}");
}

#[test]
fn siemens_protected_blocks_are_copied_with_protection_and_author() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let mut simatic = source_block(BlockType::Fc, 1, 1, 1, Some(declaration));
    simatic.author = b"SIMATIC".to_vec();
    simatic.subblocks[0].password = 3;
    let mut siemens = source_block(BlockType::Fc, 2, 1, 1, Some(declaration));
    siemens.author = b"SIEMENS".to_vec();
    siemens.subblocks[0].password = 3;
    let mut open = source_block(BlockType::Fc, 3, 1, 1, Some(declaration));
    open.author = b"SIMATIC".to_vec();
    open.subblocks[0].password = 0;
    let mut user = source_block(BlockType::Fc, 4, 1, 1, Some(declaration));
    user.author = b"USER".to_vec();
    user.subblocks[0].password = 3;
    let program = ProgramView::of_blocks(vec![simatic, siemens, open, user], Names::default());
    let built = build_with(&program, &Edits::new(), true);
    assert_eq!(built.copied, 2);
    assert_eq!(built.stl, 2);
    let order = &built.files[ORDER];
    assert!(order.contains("FC1\tcopy\r\n"), "{order}");
    assert!(order.contains("FC2\tcopy\r\n"), "{order}");
    assert!(!order.contains("FC3\tcopy\r\n"), "{order}");
    assert!(!order.contains("FC4\tcopy\r\n"), "{order}");
    let report = built.report("p").join("\n");
    assert!(
        report.contains(
            "copy\tp\tFC1\tknow-how protected (KNOW_HOW_PROTECT, PASSWORD 3), author SIMATIC"
        ),
        "{report}"
    );
    assert!(
        report.contains(
            "copy\tp\tFC2\tknow-how protected (KNOW_HOW_PROTECT, PASSWORD 3), author SIEMENS"
        ),
        "{report}"
    );
    assert!(!report.contains("FC3\tknow-how protected"), "{report}");
    assert!(!report.contains("FC4\tknow-how protected"), "{report}");
}

#[test]
fn a_protected_lifted_scl_block_is_copied_and_an_edit_still_wins() {
    let mut list = blocks();
    list[0].author = b"SIMATIC".to_vec();
    list[0].subblocks[0].password = 3;
    let program = ProgramView::of_blocks(list.clone(), Names::default());
    let built = build_program(&program);
    assert!(
        built.files[ORDER].contains("FC7\tcopy\r\n"),
        "{}",
        built.files[ORDER]
    );
    assert!(
        !built
            .files
            .keys()
            .any(|file| file.starts_with("fc7") && file.ends_with(".scl"))
    );
    let report = built.report("p").join("\n");
    assert!(
        report.contains(
            "copy\tp\tFC7\tknow-how protected (KNOW_HOW_PROTECT, PASSWORD 3), author SIMATIC"
        ),
        "{report}"
    );

    let text = "FUNCTION FC 7 : VOID\nBEGIN\nEND_FUNCTION\n".to_owned();
    let edit = sclbench_db::Edit {
        id: 1,
        folder: "00000001".into(),
        block: "FC7".into(),
        text: Some(text.clone()),
        base: String::new(),
        note: String::new(),
        at: String::new(),
    };
    let edited = build_with(&program, &Edits::from([("FC7".to_owned(), edit)]), false);
    let order = &edited.files[ORDER];
    assert!(!order.contains("FC7\tcopy"), "{order}");
    let file = (edited.files.iter())
        .find(|(name, content)| {
            name.ends_with(".scl") && content.replace("\r\n", "\n").contains(&text)
        })
        .map(|(name, _)| name.clone())
        .expect("the edit is written as the block's SCL source");
    assert!(file.contains("fc7"), "{file}");
    let report = edited.report("p").join("\n");
    assert!(report.contains("FC7\tbuilt from edit #1"), "{report}");
}

#[test]
fn a_protected_stl_block_edit_is_written_instead_of_copied() {
    let declaration =
        "VAR_INPUT\r\n  IN0 : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\n";
    let mut protected = source_block(BlockType::Fc, 1, 1, 1, Some(declaration));
    protected.author = b"SIMATIC".to_vec();
    protected.subblocks[0].password = 3;
    let program = ProgramView::of_blocks(vec![protected], Names::default());
    let text = "FUNCTION FC 1 : VOID\r\nVAR_TEMP\r\n  TMP0 : INT;\r\nEND_VAR\r\nBEGIN\r\n\r\nEND_FUNCTION\r\n\r\n".to_owned();
    let edit = sclbench_db::Edit {
        id: 2,
        folder: "00000001".into(),
        block: "FC1".into(),
        text: Some(text.clone()),
        base: String::new(),
        note: String::new(),
        at: String::new(),
    };
    let built = build_with(&program, &Edits::from([("FC1".to_owned(), edit)]), true);
    let order = &built.files[ORDER];
    assert!(!order.contains("FC1\tcopy"), "{order}");
    assert!(
        built.files.values().any(|content| content.contains(&text)),
        "{:?}",
        built.files.keys()
    );
    let report = built.report("p").join("\n");
    assert!(report.contains("FC1\tbuilt from edit #2"), "{report}");
}
