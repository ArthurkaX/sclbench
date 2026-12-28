//! Lost-block recovery: source file name conflicts and absent originals.

use super::*;

/// A source whose file object name is taken needs a file named after the free source name.
#[test]
fn generated_source_under_a_taken_file_object_is_added_under_a_free_name() {
    let b = Build::new("taken-file-object", "FB34\tgenerate\r\n", &[]);
    let mut s7 = Studio::new(&["FB34"]);
    s7.taken_names.insert("gen_FB34".into());
    s7.source_files_taken.insert("FB34".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{:#?}", ran.log);
    assert!(s7.sources.contains_key("FB34_1"), "{:?}", s7.sources.keys());
    assert!(
        s7.sources["FB34_1"]
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("FB34_1")),
        "{}",
        s7.sources["FB34_1"].display()
    );
    assert!(
        ran.log
            .iter()
            .any(|l| l.starts_with("FB34: source named FB34_1")),
        "{:#?}",
        ran.log
    );
}

/// A block absent at the end is copied back from the original and counted failed.
#[test]
fn an_original_block_absent_at_the_end_is_copied_back_and_failed() {
    let mut b = Build::new("absent-at-end", "FB9\tcopy\r\n", &[]);
    let mut s7 = Studio::new(&[]);
    b.original(&mut s7, &["FB9"]);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 1, "{:#?}", ran.log);
    assert_eq!(ran.report.counts.failed, ["FB9"]);
    assert!(
        ran.said("FB9 FAILED missing at the end of the import: its original block copied back"),
        "{:#?}",
        ran.log
    );
    assert_eq!(ran.blocks(), triples(&[("FB9", "copy", "failed")]));
}

/// A merged build's generate-other block still absent at the end is copied
/// back from the other project and counted failed, never left missing.
#[test]
fn a_merged_generate_other_absent_at_the_end_is_copied_back() {
    let mut b = Build::new("merged-absent", "FB4\tgenerate-other\r\n", &[]);
    let mut s7 = Studio::new(&[]);
    b.other(&mut s7, &["FB4"]);
    s7.fail_copy_times.insert("FB4".into(), 1);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 1, "{:#?}", ran.log);
    assert!(s7.blocks.contains_key("FB4"), "{:?}", s7.blocks);
    assert_eq!(ran.report.counts.failed, ["FB4"]);
    assert_eq!(
        ran.blocks(),
        triples(&[("FB4", "generate-other", "failed")])
    );
    assert!(
        ran.note("FB4")
            .contains("missing at the end of the import: its original block copied back"),
        "{:#?}",
        ran.log
    );
}

/// A batch whose compiler error lines name its failing blocks compiles those blocks alone
/// and what stands between them in batches, in the order's sequence.
#[test]
fn batch_error_lines_send_only_their_blocks_alone_in_the_orders_sequence() {
    let db = |n: u32, body: &str| format!("DATA_BLOCK DB {n}\r\n{body}\r\nEND_DATA_BLOCK\r\n");
    let texts = [
        (1, db(1, "")),
        (2, db(2, "NOT_COMPILED")),
        (3, db(3, "")),
        (4, db(4, "")),
        (5, db(5, "NOT_COMPILED")),
        (6, db(6, "")),
    ];
    let files: Vec<(String, String)> = (texts.iter())
        .map(|(n, t)| (format!("db{n}.awl"), t.clone()))
        .collect();
    let files: Vec<(&str, &str)> = (files.iter())
        .map(|(n, t)| (n.as_str(), t.as_str()))
        .collect();
    let order = "DB1\tdb1.awl\r\nDB2\tdb2.awl\r\nDB3\tdb3.awl\r\nDB4\tdb4.awl\r\nDB5\tdb5.awl\r\nDB6\tdb6.awl\r\n";
    let b = Build::new("errors-mapped", order, &files);
    let mut s7 = Studio::new(&[]);
    s7.compile_error_lines = true;
    let ran = b.run(&mut s7);
    let compiles: Vec<&str> = (s7.calls.iter())
        .filter(|c| c.starts_with("compile "))
        .map(String::as_str)
        .collect();
    assert_eq!(
        compiles,
        [
            "compile batch001",
            "compile db1",
            "compile db2",
            "compile db2 fresh",
            "compile batch002",
            "compile db5",
            "compile db5 fresh",
            "compile db6",
        ],
        "{:#?}",
        s7.calls
    );
    assert!(ran.said(
        "  batch batch001: error lines name 2; compiled alone, the other 4 in batches between them"
    ));
    assert_eq!(ran.report.counts.compiled, 4);
    assert_eq!(ran.report.counts.failed, ["DB2", "DB5"]);
    let between = std::fs::read_to_string(b.req.build.join("batch/batch002.awl")).unwrap();
    assert!(between.contains("DATA_BLOCK DB 3") && between.contains("DATA_BLOCK DB 4"));
    assert!(!between.contains("DB 2") && !between.contains("DB 5"));
}

/// A block that fails in the batch for a reason of the batch finds the blocks it names compiled
/// when it compiles alone.
#[test]
fn a_block_compiled_alone_comes_after_the_batch_blocks_it_names() {
    let files = [
        ("db1.awl", "DATA_BLOCK DB 1\r\nEND_DATA_BLOCK\r\n"),
        (
            "db2.awl",
            "DATA_BLOCK DB 2\r\nNOT_COMPILED\r\nEND_DATA_BLOCK\r\n",
        ),
        ("db3.awl", "DATA_BLOCK DB 3\r\nEND_DATA_BLOCK\r\n"),
        (
            "db4.awl",
            "DATA_BLOCK DB 4\r\nNEEDS DB3\r\nEND_DATA_BLOCK\r\n",
        ),
    ];
    let order = "DB1\tdb1.awl\r\nDB2\tdb2.awl\r\nDB3\tdb3.awl\r\nDB4\tdb4.awl\r\n";
    let b = Build::new("alone-in-order", order, &files);
    let mut s7 = Studio::new(&[]);
    s7.compile_error_lines = true;
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.counts.failed, ["DB2"], "{:#?}", ran.log);
    assert_eq!(ran.report.counts.compiled, 3);
}

/// Removing the block a later source names makes that caller a new error: its line is mapped
/// and taken out too, and the rest keeps compiling as one batch until all compile.
#[test]
fn a_removed_blocks_callers_are_found_on_the_next_compile() {
    let db = |n: u32, body: &str| format!("DATA_BLOCK DB {n}\r\n{body}\r\nEND_DATA_BLOCK\r\n");
    let texts = [
        (1, db(1, "NOT_COMPILED")),
        (2, db(2, "NEEDS DB1")),
        (3, db(3, "NEEDS DB2")),
        (4, db(4, "")),
    ];
    let files: Vec<(String, String)> = (texts.iter())
        .map(|(n, t)| (format!("db{n}.awl"), t.clone()))
        .collect();
    let files: Vec<(&str, &str)> = (files.iter())
        .map(|(n, t)| (n.as_str(), t.as_str()))
        .collect();
    let order = "DB1\tdb1.awl\r\nDB2\tdb2.awl\r\nDB3\tdb3.awl\r\nDB4\tdb4.awl\r\n";
    let b = Build::new("errors-cascade", order, &files);
    let mut s7 = Studio::new(&[]);
    s7.compile_error_lines = true;
    s7.compile_error_first = true;
    let ran = b.run(&mut s7);
    let compiles: Vec<&str> = (s7.calls.iter())
        .filter(|c| c.starts_with("compile "))
        .map(String::as_str)
        .collect();
    assert_eq!(
        compiles,
        [
            "compile batch001",
            "compile db1",
            "compile db1 fresh",
            "compile batch002",
            "compile db2",
            "compile db2 fresh",
            "compile batch003",
            "compile db3",
            "compile db3 fresh",
            "compile db4",
        ],
        "{:#?}",
        s7.calls
    );
    assert_eq!(ran.report.counts.compiled, 1);
    assert_eq!(ran.report.counts.failed, ["DB1", "DB2", "DB3"]);
}

/// A failed source a later source calls compiles its declarations with an empty body first,
/// so the later source has its interface; at the end the original goes back and the failed
/// source stays failed.
#[test]
fn a_failed_block_later_sources_call_keeps_its_interface_until_they_compile() {
    let fc1 = "FUNCTION FC 1 : VOID\r\nVAR_INPUT\r\n   iLength : INT;\r\nEND_VAR\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\nNOT_COMPILED\r\nEND_FUNCTION\r\n";
    let fc2 = "FUNCTION FC 2 : VOID\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n      CALL FC 1\r\n      INTERFACE FC1\r\nEND_FUNCTION\r\n";
    let order = "FC1\tfc1.awl\r\nFC2\tfc2.awl\r\n";
    let mut b = Build::new(
        "failed-interface",
        order,
        &[("fc1.awl", fc1), ("fc2.awl", fc2)],
    );
    let mut s7 = Studio::new(&["FC1", "FC2"]);
    s7.compile_error_lines = true;
    b.req.compile_over = true;
    b.original(&mut s7, &["FC1", "FC2"]);
    let ran = b.run(&mut s7);
    let compiles: Vec<&str> = (s7.calls.iter())
        .filter(|c| c.starts_with("compile "))
        .map(String::as_str)
        .collect();
    assert_eq!(
        compiles,
        [
            "compile batch001",
            "compile fc1",
            "compile fc1 fresh",
            "compile gen_FC1",
            "compile fc2",
        ],
        "{:#?}",
        s7.calls
    );
    assert!(ran.report.counts.compiled == 1 && ran.report.counts.failed == ["FC1"]);
    for line in [
        "FC1 FAILED (fc1.awl): no block written; compiler messages above; its interface compiled for later sources",
        "FC1 generated: its interface from its source declarations, its original put back at the end",
        "FC2 ok (fc2.awl)",
        "FC1 original put back",
    ] {
        assert!(ran.said(line), "{line}\n{:#?}", ran.log);
    }
    assert!(s7.blocks.contains_key("FC1") && s7.blocks.contains_key("FC2"));
    assert!(!s7.signatures.contains("FC1"), "the bare original is back");
    assert_eq!(
        ran.blocks(),
        triples(&[("FC1", "source", "failed"), ("FC2", "source", "compiled")])
    );
}

/// A restamp generated source whose header says KNOW_HOW_PROTECT compiles no block: it is
/// named and skipped before any compile, not retried.
#[test]
fn a_protected_generated_source_is_not_compiled_again() {
    let order = "FC1\tcopy\r\nFC2\tfc2.awl\r\n";
    let fc2 = "FUNCTION FC 2 : VOID\r\nBEGIN\r\nEND_FUNCTION\r\n";
    let mut b = Build::new("restamp-protected", order, &[("fc2.awl", fc2)]);
    let mut s7 = Studio::new(&["FC1", "FC2"]);
    s7.gen_text.insert(
        "FC1".into(),
        "FUNCTION FC 1 : VOID\r\nTITLE =\r\nKNOW_HOW_PROTECT\r\nBEGIN\r\nEND_FUNCTION\r\n".into(),
    );
    s7.deps = BTreeMap::from([("FC1".into(), vec![("FC2".into(), Kind::Call)])]);
    b.original(&mut s7, &["FC1", "FC2"]);
    let ran = b.run(&mut s7);
    let restamp: Vec<&str> = (s7.calls.iter())
        .map(String::as_str)
        .skip_while(|c| *c != "generate FC1")
        .collect();
    assert_eq!(restamp, ["generate FC1"], "{:#?}", s7.calls);
    for line in [
        "restamp: FC1: its generated source has KNOW_HOW_PROTECT: STEP 7 compiles no block; not compiled",
        "stamps: 1 conflicts remain (0 also in original, 1 new; in conflict: FC1)",
    ] {
        assert!(ran.said(line), "{line}\n{:#?}", ran.log);
    }
    assert_eq!(ran.report.counts.recompiled, 0);
    assert_eq!(ran.report.counts.in_conflict, ["FC1"]);
    assert!(
        ran.report.counts.conflict_reasons["FC1"].contains("KNOW_HOW_PROTECT"),
        "{:#?}",
        ran.report.counts.conflict_reasons
    );
}

/// A generated source with a `STRUCT` after an inline multi-instance declaration is STEP 7's
/// own syntax error and writes no block: it is named and skipped before any compile.
#[test]
fn a_generated_source_with_an_unnamed_struct_is_not_compiled_again() {
    let order = "FC1\tcopy\r\nFC2\tfc2.awl\r\n";
    let fc2 = "FUNCTION FC 2 : VOID\r\nBEGIN\r\nEND_FUNCTION\r\n";
    let mut b = Build::new("restamp-struct", order, &[("fc2.awl", fc2)]);
    let mut s7 = Studio::new(&["FC1", "FC2"]);
    s7.gen_text.insert(
        "FC1".into(),
        "FUNCTION_BLOCK \"PLE\"\r\nVAR\r\n  STAT0 : \"OTHER\";\r\n  STRUCT \r\n VAR_INPUT\r\n   IN1 : BOOL ;\r\n END_VAR\r\nEND_VAR\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n".into(),
    );
    s7.deps = BTreeMap::from([("FC1".into(), vec![("FC2".into(), Kind::Call)])]);
    b.original(&mut s7, &["FC1", "FC2"]);
    let ran = b.run(&mut s7);
    let restamp: Vec<&str> = (s7.calls.iter())
        .map(String::as_str)
        .skip_while(|c| *c != "generate FC1")
        .collect();
    assert_eq!(restamp, ["generate FC1"], "{:#?}", s7.calls);
    let why = "its generated source has a STRUCT after a multi-instance declaration: STEP 7 compiles no block; not compiled";
    assert!(ran.said(&format!("restamp: FC1: {why}")), "{:#?}", ran.log);
    assert_eq!(ran.report.counts.recompiled, 0);
    assert_eq!(ran.report.counts.in_conflict, ["FC1"]);
    assert!(
        ran.report.counts.conflict_reasons["FC1"].contains("STRUCT after a multi-instance"),
        "{:#?}",
        ran.report.counts.conflict_reasons
    );
}

/// A source with statements after `BEGIN` that STEP 7 compiles to a block with empty code is
/// failed (`compiled to an empty body`) and the original is copied back; a stub with a really
/// empty body stays ok. A DB's assignments after `BEGIN` are data: a DB whose code reads empty
/// is not removed. All are in one batch, so the batch path checks them.
#[test]
fn a_source_with_statements_that_compiles_to_an_empty_body_fails_and_a_stub_stays_ok() {
    let body =
        "FUNCTION FC 8 : VOID\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n      SET\r\nEND_FUNCTION\r\n";
    let stub = "FUNCTION FC 9 : VOID\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\nEND_FUNCTION\r\n";
    let db = "DATA_BLOCK DB 12\r\nBEGIN\r\n  x := 12;\r\nEND_DATA_BLOCK\r\n";
    let order = "FC8\tfc8.awl\r\nFC9\tfc9.awl\r\nDB12\tdb12.awl\r\n";
    let mut b = Build::new(
        "empty-body-batch",
        order,
        &[("fc8.awl", body), ("fc9.awl", stub), ("db12.awl", db)],
    );
    let all = ["FC8", "FC9", "DB12"];
    let mut s7 = Studio::new(&all);
    s7.empty_body_blocks = all.iter().map(|s| s.to_string()).collect();
    b.original(&mut s7, &all);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 1, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.compiled, 2);
    assert_eq!(ran.report.counts.failed, ["FC8"]);
    assert!(
        ran.said("FC8 FAILED (fc8.awl): compiled to an empty body; the original block copied back"),
        "{}",
        ran.raw_log
    );
    assert!(ran.said("FC9 ok (fc9.awl)"), "{}", ran.raw_log);
    assert!(ran.said("DB12 ok (db12.awl)"), "{}", ran.raw_log);
    assert_eq!(
        ran.blocks(),
        triples(&[
            ("FC8", "source", "failed"),
            ("FC9", "source", "compiled"),
            ("DB12", "source", "compiled"),
        ])
    );
    assert_eq!(ran.note("FC8"), "compiled to an empty body");
    assert!(
        s7.calls
            .iter()
            .any(|c| c == "copy from orig/S7 Program: FC8"),
        "{:?}",
        s7.calls
    );
    assert!(
        !s7.calls
            .iter()
            .any(|c| c == "remove DB12" || c == "copy from orig/S7 Program: DB12"),
        "the DB is not removed or copied back: {:?}",
        s7.calls
    );
    let facts = crate::step7::Step7::code_facts(&mut s7, &program(), &["FC8".into()]).unwrap();
    assert!(!facts["FC8"].code.is_empty(), "the original is back");
}

/// A source that declares members but writes a block whose interface record is empty fails,
/// with the compiler pane read, the block removed and the original copied back. Its batch
/// sibling stays compiled. An FB that truly declares nothing keeps its empty record.
#[test]
fn an_empty_interface_record_fails_a_declaring_block_in_a_batch_and_a_bare_fb_stays_ok() {
    let declaration = "VAR_INPUT\r\n  x : BOOL;\r\nEND_VAR\r\n";
    let fc = |n: u32| {
        format!(
            "FUNCTION FC {n} : VOID\r\n{declaration}BEGIN\r\nNETWORK\r\nTITLE =\r\n      SET\r\nEND_FUNCTION\r\n"
        )
    };
    let files = [
        ("fc12.awl".to_string(), fc(12)),
        ("fc13.awl".to_string(), fc(13)),
    ];
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(f, t)| (f.as_str(), t.as_str()))
        .collect();
    let order = "FC12\tfc12.awl\r\nFC13\tfc13.awl\r\n";
    let mut b = Build::new("empty-interface-batch", order, &files);
    let mut s7 = Studio::new(&["FC12", "FC13"]);
    s7.empty_interface_blocks.insert("FC12".into());
    s7.pane = Some(
        "Compile: plant\\S7 Program\\Sources Files\\SOURCE\r\n         E Ln 000002 Col 001: Time stamp of UDT 5 more recent than the block.\r\n         E Ln 000002 Col 001: Error while generating the online interface. Declaration section too long\r\n         Compiler result: 2 Error(s), 0 Warning(s)\r\n"
            .into(),
    );
    b.original(&mut s7, &["FC12", "FC13"]);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 1, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.compiled, 1);
    assert_eq!(ran.report.counts.failed, ["FC12"]);
    assert_eq!(
        ran.blocks(),
        triples(&[("FC12", "source", "failed"), ("FC13", "source", "compiled")])
    );
    assert_eq!(ran.note("FC12"), "the interface record is empty");
    assert!(
        ran.raw_log
            .contains("Time stamp of UDT 5 more recent than the block."),
        "{}",
        ran.raw_log
    );
    assert!(
        ran.log
            .iter()
            .any(|l| l.starts_with("FC12 FAILED (fc12.awl): the interface record is empty")),
        "{}",
        ran.raw_log
    );
    assert!(
        s7.calls
            .iter()
            .any(|c| c == "copy from orig/S7 Program: FC12"),
        "{:?}",
        s7.calls
    );
    assert!(
        s7.calls.iter().any(|c| c == "compile batch001"),
        "{:?}",
        s7.calls
    );

    let fb0 =
        "FUNCTION_BLOCK FB 0\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n      SET\r\nEND_FUNCTION_BLOCK\r\n";
    let mut bare = Build::new(
        "empty-interface-bare",
        "FB0\tfb0.awl\r\n",
        &[("fb0.awl", fb0)],
    );
    let mut s7 = Studio::new(&["FB0"]);
    s7.empty_interface_blocks.insert("FB0".into());
    bare.original(&mut s7, &["FB0"]);
    let ran = bare.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.compiled, 1);
    assert_eq!(ran.report.counts.failed, Vec::<String>::new());
    assert_eq!(ran.blocks(), triples(&[("FB0", "source", "compiled")]));
}

/// The same guard alone (`compile_one`), including a source whose only lines after `BEGIN` are
/// comments and an empty network: that one stays ok.
#[test]
fn a_single_compiled_empty_body_fails_and_a_declaration_only_source_stays_ok() {
    let body =
        "FUNCTION FC 10 : VOID\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n      SET\r\nEND_FUNCTION\r\n";
    let declarations_only = "FUNCTION FC 11 : VOID\r\nVAR_INPUT\r\n  x : BOOL;\r\nEND_VAR\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n// nothing yet\r\n(* also nothing *)\r\nEND_FUNCTION\r\n";
    for (block, file, text, failed) in [
        ("FC10", "fc10.awl", body, true),
        ("FC11", "fc11.awl", declarations_only, false),
    ] {
        let order = format!("{block}\t{file}\r\n");
        let mut b = Build::new(&format!("empty-body-one-{block}"), &order, &[(file, text)]);
        let mut s7 = Studio::new(&[block]);
        s7.empty_body_blocks = [block.to_string()].into_iter().collect();
        b.original(&mut s7, &[block]);
        let ran = b.run(&mut s7);
        if failed {
            assert_eq!(ran.report.exit_code(), 1, "{}", ran.raw_log);
            assert_eq!(ran.report.counts.failed, [block]);
            assert_eq!(ran.blocks(), triples(&[(block, "source", "failed")]));
            assert_eq!(ran.note(block), "compiled to an empty body");
        } else {
            assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
            assert_eq!(ran.report.counts.compiled, 1);
            assert_eq!(ran.report.counts.failed, Vec::<String>::new());
            assert_eq!(ran.blocks(), triples(&[(block, "source", "compiled")]));
        }
    }
}

/// A kept block is copied in the build output with no source file and no
/// source line in the order: a compiled batch holds only the other source.
#[test]
fn a_kept_block_copy_is_not_in_a_compiled_batch() {
    let order = "FC7\tcopy\r\nFB5\tfb5.scl\r\nFC6\tfc6.scl\r\n";
    let files = [
        (
            "fb5.scl",
            "FUNCTION_BLOCK FB 5\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
        ),
        (
            "fc6.scl",
            "FUNCTION FC 6 : VOID\r\nBEGIN\r\nEND_FUNCTION\r\n",
        ),
    ];
    let mut b = Build::new("kept-batch", order, &files);
    let mut s7 = Studio::new(&["FC7", "FB5", "FC6"]);
    b.original(&mut s7, &["FC7"]);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{:#?}", ran.log);
    let batch = std::fs::read_to_string(b.req.build.join("batch/batch001.scl")).unwrap();
    assert!(!batch.contains("FC 7") && !batch.contains("FC7"), "{batch}");
    assert!(batch.contains("FB 5") && batch.contains("FC 6"), "{batch}");
    assert_eq!(
        s7.calls
            .iter()
            .filter(|c| c.starts_with("compile "))
            .count(),
        1,
        "{:?}",
        s7.calls
    );
    assert_eq!(
        ran.blocks(),
        triples(&[
            ("FC7", "copy", "kept"),
            ("FB5", "source", "compiled"),
            ("FC6", "source", "compiled")
        ])
    );
}

#[test]
fn a_generate_block_with_declarations_is_not_asked_and_does_not_fail_its_batch() {
    let order = "FC2\tgenerate\r\nFC6\tFC6.awl\r\n";
    let files = [
        ("decl/FC2.txt", "VAR_INPUT\r\n  a : BOOL ;\r\nEND_VAR"),
        ("decl/FC2.ret", "VOID"),
        (
            "FC6.awl",
            "FUNCTION FC 6 : VOID\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\nEND_FUNCTION\r\n",
        ),
    ];
    let mut b = Build::new("generate-decl-batch", order, &files);
    let mut s7 = Studio::new(&["FC2", "FC6"]);
    b.original(&mut s7, &["FC2"]);
    s7.gen_text.insert(
        "FC2".into(),
        "FUNCTION FC 2 : VOID\r\nVAR_INPUT\r\n  a : BOOL ;\r\nEND_VAR\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\nNOT_COMPILED\r\nEND_FUNCTION\r\n".into(),
    );
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{:#?}", ran.log);
    assert!(
        !s7.calls.iter().any(|c| c.starts_with("generate")),
        "no GenerateSource for a block with build declarations: {:?}",
        s7.calls
    );
    assert!(
        ran.said("FC2 generated: the build wrote its declarations, STEP 7's generated source is not used; written from the build's declarations, the body empty"),
        "{:#?}",
        ran.log
    );
    assert_eq!(
        s7.calls
            .iter()
            .filter(|c| c.starts_with("compile "))
            .count(),
        1,
        "one batch compiles both blocks without a retry: {:?}",
        s7.calls
    );
    assert!(s7.blocks.contains_key("FC2") && s7.blocks.contains_key("FC6"));
}

#[test]
fn a_generate_block_with_declarations_is_asked_without_an_original() {
    let files = [
        ("decl/FC2.txt", "VAR_INPUT\r\n  a : BOOL ;\r\nEND_VAR"),
        ("decl/FC2.ret", "VOID"),
    ];
    let b = Build::new("generate-decl-no-original", "FC2\tgenerate\r\n", &files);
    let mut s7 = Studio::new(&["FC2"]);
    s7.gen_text.insert(
        "FC2".into(),
        "FUNCTION FC 2 : VOID\r\nVAR_INPUT\r\n  a : BOOL ;\r\nEND_VAR\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n// GENERATED-WITHOUT-ORIGINAL\r\nEND_FUNCTION\r\n".into(),
    );
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{:#?}", ran.log);
    assert!(
        s7.calls.iter().any(|c| c == "generate FC2"),
        "STEP 7 is asked without an original: {:?}",
        s7.calls
    );
    let generated = std::fs::read_to_string(b.req.build.join("generated/FC2.awl")).unwrap();
    assert!(
        generated.contains("GENERATED-WITHOUT-ORIGINAL"),
        "{generated}\n{:#?}",
        ran.log
    );
    assert!(
        !ran.log
            .iter()
            .any(|l| l.contains(generated::BUILD_DECLARATIONS)),
        "{:#?}",
        ran.log
    );
}

#[test]
fn a_generate_block_with_declarations_is_asked_when_the_original_lacks_it() {
    let files = [
        ("decl/FC2.txt", "VAR_INPUT\r\n  a : BOOL ;\r\nEND_VAR"),
        ("decl/FC2.ret", "VOID"),
    ];
    let mut b = Build::new("generate-decl-original-lacks", "FC2\tgenerate\r\n", &files);
    let mut s7 = Studio::new(&["FC1", "FC2"]);
    b.original(&mut s7, &["FC1"]);
    s7.gen_text.insert(
        "FC2".into(),
        "FUNCTION FC 2 : VOID\r\nVAR_INPUT\r\n  a : BOOL ;\r\nEND_VAR\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n// GENERATED-NOT-ORIGINAL\r\nEND_FUNCTION\r\n".into(),
    );
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{:#?}", ran.log);
    assert!(
        s7.calls.iter().any(|c| c == "generate FC2"),
        "STEP 7 is asked when the original lacks the block: {:?}",
        s7.calls
    );
    let generated = std::fs::read_to_string(b.req.build.join("generated/FC2.awl")).unwrap();
    assert!(generated.contains("GENERATED-NOT-ORIGINAL"), "{generated}");
}

#[test]
fn a_generate_other_block_with_declarations_is_put_back_from_the_other() {
    let files = [("decl/FB4.txt", "VAR\r\n  n : INT ;\r\nEND_VAR")];
    let mut b = Build::new("generate-other-decl", "FB4\tgenerate-other\r\n", &files);
    let mut s7 = Studio::new(&["FB4"]);
    b.other(&mut s7, &["FB4"]);
    b.original(&mut s7, &["FC1"]);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{:#?}", ran.log);
    assert!(
        !s7.calls.iter().any(|c| c.starts_with("generate")),
        "the other holds FB4, so declarations are used at once: {:?}",
        s7.calls
    );
    assert!(
        ran.said("FB4 generated: the build wrote its declarations, STEP 7's generated source is not used; written from the build's declarations, the body empty"),
        "{:#?}",
        ran.log
    );
}

#[test]
fn a_generate_other_block_with_declarations_is_asked_when_the_other_lacks_it() {
    let files = [("decl/FB4.txt", "VAR\r\n  n : INT ;\r\nEND_VAR")];
    let mut b = Build::new("generate-other-lacks", "FB4\tgenerate-other\r\n", &files);
    let mut s7 = Studio::new(&["FC1", "FB4"]);
    b.other(&mut s7, &["FC1"]);
    b.original(&mut s7, &["FB4"]);
    s7.gen_text.insert(
        "FB4".into(),
        "FUNCTION_BLOCK FB 4\r\nVAR\r\n  n : INT ;\r\nEND_VAR\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n// GENERATED-OTHER-LACKS\r\nEND_FUNCTION_BLOCK\r\n".into(),
    );
    let ran = b.run(&mut s7);
    assert!(
        s7.calls.iter().any(|c| c == "generate FB4"),
        "the other lacks FB4, so STEP 7 is asked: {:?}",
        s7.calls
    );
    let generated = std::fs::read_to_string(b.req.build.join("generated/FB4.awl")).unwrap();
    assert!(generated.contains("GENERATED-OTHER-LACKS"), "{generated}");
    assert!(
        ran.said("FB4 COPY FAILED: not in the other project"),
        "{:#?}",
        ran.log
    );
}

#[test]
fn an_fc_with_declarations_but_no_result_type_is_asked_from_step7() {
    let files = [("decl/FC2.txt", "VAR_INPUT\r\n  a : BOOL ;\r\nEND_VAR")];
    let mut b = Build::new("generate-decl-no-ret", "FC2\tgenerate\r\n", &files);
    let mut s7 = Studio::new(&["FC2"]);
    b.original(&mut s7, &["FC2"]);
    s7.gen_text.insert(
        "FC2".into(),
        "FUNCTION FC 2 : INT\r\nVAR_INPUT\r\n  a : BOOL ;\r\nEND_VAR\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n// GENERATED-WITH-RESULT\r\nEND_FUNCTION\r\n".into(),
    );
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{:#?}", ran.log);
    assert!(
        s7.calls.iter().any(|c| c == "generate FC2"),
        "an FC without .ret asks STEP 7: {:?}",
        s7.calls
    );
    let generated = std::fs::read_to_string(b.req.build.join("generated/FC2.awl")).unwrap();
    assert!(
        generated.starts_with("FUNCTION FC 2 : INT\r\n"),
        "{generated}"
    );
    assert!(generated.contains("GENERATED-WITH-RESULT"), "{generated}");
    assert!(
        !ran.log
            .iter()
            .any(|l| l.contains(generated::BUILD_DECLARATIONS)),
        "{:#?}",
        ran.log
    );
}
