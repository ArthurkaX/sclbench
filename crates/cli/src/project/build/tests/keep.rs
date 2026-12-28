use super::*;

#[test]
fn a_kept_block_is_copied_without_its_lifted_source_and_the_report_says_so() {
    let program = ProgramView::of_blocks(blocks(), Names::default());
    let plain = build_program(&program);
    let keeps = BTreeSet::from(["FC7".to_owned()]);
    let kept = build_with_keeps(&program, &Edits::new(), false, &keeps);
    // no keep: the build is byte for byte as before
    assert_eq!(
        plain.files[ORDER],
        "FC7\tfc7.scl\r\nFB10\tfb10.scl\r\nDB15\tdb15.awl\r\nOB1\tcopy\r\n"
    );
    assert!(plain.files.contains_key("fc7.scl"));
    // kept: no lifted source file anywhere, the order copies the block
    assert!(
        !kept.files.contains_key("fc7.scl"),
        "{:?}",
        kept.files.keys().collect::<Vec<_>>()
    );
    assert!(!kept.files.keys().any(|f| f.ends_with("fc7.scl")));
    assert!(
        kept.files[ORDER].starts_with("FC7\tcopy\r\n"),
        "{}",
        kept.files[ORDER]
    );
    assert!(kept.kept.contains("FC7"));
    let report = kept.report("PLC").join("\n");
    assert!(
        report.contains("copy\tPLC\tFC7\toriginal kept by you"),
        "{report}"
    );
    assert!(report.contains("original kept by you: 1"), "{report}");
}

#[test]
fn a_kept_block_named_by_scl_is_generated_from_its_declarations() {
    let program = ProgramView::of_blocks(blocks(), Names::default());
    let plain = build_program(&program);
    let fb10 = (plain.files["fb10.scl"].replace("\r\n", "\n")).replace("  ;\n", "  FC7();\n");
    let edit = |block: &str, text: String| sclbench_db::Edit {
        id: 1,
        folder: "00000001".into(),
        block: block.into(),
        text: Some(text),
        base: String::new(),
        note: String::new(),
        at: String::new(),
    };
    let edits = Edits::from([("FB10".to_owned(), edit("FB10", fb10))]);
    let keeps = BTreeSet::from(["FC7".to_owned()]);
    let kept = build_with_keeps(&program, &edits, false, &keeps);
    // kept as copy, but SCL names it: generate with declarations, original back after
    assert!(
        !kept.files.contains_key("fc7.scl"),
        "{:?}",
        kept.files.keys().collect::<Vec<_>>()
    );
    let order = &kept.files[ORDER];
    assert!(order.contains("FC7\tgenerate\r\n"), "{order}");
    assert!(order.contains("FB10\tfb10.scl\r\n"), "{order}");
    assert!(kept.regenerated.contains("FC7"));
    assert!(kept.files.contains_key("decl/FC7.txt"));
    let report = kept.report("PLC").join("\n");
    assert!(report.contains("original kept by you"), "{report}");
    assert!(report.contains("FC7 is kept as the original"), "{report}");
}
