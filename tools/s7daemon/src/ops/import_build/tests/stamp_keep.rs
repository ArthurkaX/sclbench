//! A stamp recompile that writes a block other than the baseline before the pass.

use super::super::staging;
use super::*;

const NO_PANE: &str = "error pane not read: STEP 7 gave no error pane for source stamps_r1_b1";

fn conflicted_build(tag: &str) -> Build {
    let order = "FB2\tFB2.scl\r\nFB1\tFB1.scl\r\n";
    let files = [
        (
            "FB2.scl",
            "FUNCTION_BLOCK FB2\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
        ),
        (
            "FB1.scl",
            "FUNCTION_BLOCK FB1\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
        ),
    ];
    Build::new(tag, order, &files)
}

fn conflicted_studio(b: &mut Build) -> Studio {
    conflicted_studio_with(b, &["FB2", "FB1"])
}

fn conflicted_studio_with(b: &mut Build, original: &[&str]) -> Studio {
    let mut s7 = Studio::new(&["FB2", "FB1", "DB1"]);
    s7.moves = BTreeSet::from(["FB1".into(), "FB2".into()]);
    s7.deps = BTreeMap::from([("FB2".into(), vec![("FB1".into(), Kind::Call)])]);
    b.original(&mut s7, original);
    s7
}

#[test]
fn a_stamp_recompile_that_writes_no_code_puts_the_original_back() {
    let mut b = conflicted_build("stamp-empty");
    let mut s7 = conflicted_studio(&mut b);
    s7.stamp_empty.insert("FB2".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.recompiled, 0, "{}", ran.raw_log);
    let note = "wrote another block (code 3->0), its original is back";
    assert!(
        ran.said(&format!("FB2 stamp-recompile: {note}")),
        "{}",
        ran.raw_log
    );
    assert_eq!(
        ran.report.counts.conflict_reasons["FB2"],
        format!("{note}; {NO_PANE}")
    );
    assert!(
        s7.calls
            .iter()
            .any(|c| c == "copy from orig/S7 Program: FB2"),
        "{:?}",
        s7.calls
    );
    let facts = crate::step7::Step7::code_facts(&mut s7, &program(), &["FB2".into()]).unwrap();
    assert_eq!(facts["FB2"].code, b"mc7", "the original code is back");
}

#[test]
fn a_stamp_recompile_that_writes_other_code_puts_the_original_back() {
    let mut b = conflicted_build("stamp-diff");
    let mut s7 = conflicted_studio(&mut b);
    s7.stamp_drift.insert("FB2".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.recompiled, 0, "{}", ran.raw_log);
    let note = "wrote another block (code 3->5), its original is back";
    assert!(
        ran.said(&format!("FB2 stamp-recompile: {note}")),
        "{}",
        ran.raw_log
    );
    assert_eq!(
        ran.report.counts.conflict_reasons["FB2"],
        format!("{note}; {NO_PANE}")
    );
    let facts = crate::step7::Step7::code_facts(&mut s7, &program(), &["FB2".into()]).unwrap();
    assert_eq!(facts["FB2"].code, b"mc7", "the original code is back");
}

#[test]
fn an_equal_stamp_recompile_stays_as_today() {
    let mut b = conflicted_build("stamp-equal");
    let mut s7 = conflicted_studio(&mut b);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.recompiled, 1, "{}", ran.raw_log);
    assert!(ran.said("FB2 stamp-recompile (round 1)"), "{}", ran.raw_log);
    assert!(
        !ran.raw_log.contains("wrote another block"),
        "{}",
        ran.raw_log
    );
    assert!(!ran.raw_log.contains("  FB2 error:"), "{}", ran.raw_log);
    assert!(!ran.raw_log.contains("error pane"), "{}", ran.raw_log);
    let facts = crate::step7::Step7::code_facts(&mut s7, &program(), &["FB2".into()]).unwrap();
    assert_eq!(facts["FB2"].code, b"mc7");
    assert!(
        !s7.calls.iter().any(|c| c.starts_with("copy from ")),
        "{:?}",
        s7.calls
    );
}

#[test]
fn a_restore_failure_after_a_stamp_recompile_fails_the_block() {
    let mut b = conflicted_build("stamp-restore-fail");
    let mut s7 = conflicted_studio(&mut b);
    s7.stamp_empty.insert("FB2".into());
    s7.fail_copy_back.insert("FB2".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 1, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.failed, ["FB2"], "{}", ran.raw_log);
    assert_eq!(ran.report.counts.recompiled, 0, "{}", ran.raw_log);
    assert!(
        ran.blocks()
            .contains(&("FB2".into(), "source".into(), "failed".into())),
        "{:?}",
        ran.blocks()
    );
    assert!(
        ran.raw_log
            .contains("FB2 FAILED stamp-recompile: wrote another block (code 3->0), its original could not be put back"),
        "{}",
        ran.raw_log
    );
    assert!(
        ran.raw_log.contains("; the block is empty"),
        "{}",
        ran.raw_log
    );
    let facts = crate::step7::Step7::code_facts(&mut s7, &program(), &["FB2".into()]).unwrap();
    assert_eq!(facts["FB2"].code, b"", "the failed block's final bytes");
    assert_eq!(
        s7.calls
            .iter()
            .filter(|c| c.as_str() == "copy from orig/S7 Program: FB2")
            .count(),
        1,
        "never copy the same block back twice: {:?}",
        s7.calls
    );
}

#[test]
fn a_stamp_recompile_damaging_a_block_outside_the_batch_puts_that_original_back() {
    let mut b = conflicted_build("stamp-collateral");
    let mut s7 = conflicted_studio(&mut b);
    s7.stamp_collateral.insert("FB1".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.recompiled, 1, "{}", ran.raw_log);
    let note = "wrote another block (code 3->0), its original is back";
    assert!(
        ran.said(&format!("FB1 stamp-recompile: {note}")),
        "{}",
        ran.raw_log
    );
    assert_eq!(
        ran.report.counts.conflict_reasons["FB1"],
        format!("{note}; {NO_PANE}")
    );
    assert!(
        s7.calls
            .iter()
            .any(|c| c == "copy from orig/S7 Program: FB1"),
        "{:?}",
        s7.calls
    );
    let facts = crate::step7::Step7::code_facts(&mut s7, &program(), &["FB1".into()]).unwrap();
    assert_eq!(facts["FB1"].code, b"mc7");
}

#[test]
fn block_facts_not_read_before_the_pass_leave_the_target_in_conflict() {
    let mut b = conflicted_build("stamp-facts-error");
    let mut s7 = conflicted_studio(&mut b);
    s7.fail_facts = true;
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert!(
        !s7.calls.iter().any(|c| c.starts_with("add stamps")),
        "{:?}",
        s7.calls
    );
    assert!(
        ran.report.counts.conflict_reasons["FB2"].contains("facts not read"),
        "{}",
        ran.raw_log
    );
    assert_eq!(ran.report.counts.in_conflict, ["FB2"]);
}

#[test]
fn a_stamp_target_missing_from_the_baseline_is_not_compiled() {
    let mut b = conflicted_build("stamp-facts-missing");
    let mut s7 = conflicted_studio(&mut b);
    s7.omit_facts.insert("FB2".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert!(
        !s7.calls.iter().any(|c| c.starts_with("add stamps")),
        "{:?}",
        s7.calls
    );
    assert!(
        ran.report.counts.conflict_reasons["FB2"].contains("facts not read"),
        "{}",
        ran.raw_log
    );
}

#[test]
fn a_put_back_that_reads_back_other_bytes_fails_the_block() {
    let mut b = conflicted_build("stamp-copy-wrong");
    let mut s7 = conflicted_studio(&mut b);
    s7.stamp_empty.insert("FB2".into());
    s7.copy_wrong.insert("FB2".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 1, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.failed, ["FB2"], "{}", ran.raw_log);
    assert_eq!(ran.report.counts.recompiled, 0, "{}", ran.raw_log);
    assert!(
        ran.raw_log.contains("FB2 FAILED stamp-recompile: wrote another block (code 3->0), its original was copied back but the block reads other"),
        "{}",
        ran.raw_log
    );
    assert!(
        ran.raw_log.contains("; the block is different"),
        "{}",
        ran.raw_log
    );
    let facts = crate::step7::Step7::code_facts(&mut s7, &program(), &["FB2".into()]).unwrap();
    assert_eq!(
        facts["FB2"].code, b"other",
        "the failed block's final bytes"
    );
    assert_eq!(
        s7.calls
            .iter()
            .filter(|c| c.as_str() == "copy from orig/S7 Program: FB2")
            .count(),
        1,
        "never copy the same block back twice: {:?}",
        s7.calls
    );
}

#[test]
fn a_target_whose_original_cannot_replace_it_is_not_compiled() {
    for case in ["absent", "unreadable", "different"] {
        let mut b = conflicted_build(&format!("stamp-orig-{case}"));
        let mut s7 = conflicted_studio_with(
            &mut b,
            if case == "absent" {
                &["FB1"]
            } else {
                &["FB2", "FB1"]
            },
        );
        if case == "different" {
            s7.original_drift.insert("FB2".into());
        }
        if case == "unreadable" {
            s7.fail_original_facts = true;
        }
        let ran = b.run(&mut s7);
        assert_eq!(ran.report.exit_code(), 0, "{case}: {}", ran.raw_log);
        assert_eq!(ran.report.counts.recompiled, 0, "{case}: {}", ran.raw_log);
        assert!(
            !s7.calls.iter().any(|c| c.starts_with("add stamps")),
            "{case}: {:?}",
            s7.calls
        );
        assert_eq!(
            ran.report.counts.conflict_reasons["FB2"],
            "not compiled again: its original could not replace it if STEP 7 damaged it",
            "{case}: {}",
            ran.raw_log
        );
        let facts = crate::step7::Step7::code_facts(&mut s7, &program(), &["FB2".into()]).unwrap();
        assert_eq!(
            facts["FB2"].code, b"mc7",
            "{case}: final bytes stay as built"
        );
    }
}

#[test]
fn a_collateral_failure_stops_the_pass_and_damages_no_other_batch() {
    let order = "FB2\tFB2.scl\r\nFC1\tFC1.awl\r\nFB1\tFB1.scl\r\n";
    let files = [
        (
            "FB2.scl",
            "FUNCTION_BLOCK FB2\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
        ),
        (
            "FC1.awl",
            "FUNCTION FC1 : VOID\r\nBEGIN\r\nEND_FUNCTION\r\n",
        ),
        (
            "FB1.scl",
            "FUNCTION_BLOCK FB1\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
        ),
    ];
    let mut b = Build::new("stamp-stop", order, &files);
    let mut s7 = Studio::new(&["FB2", "FC1", "FB1"]);
    s7.moves = BTreeSet::from(["FB1".into(), "FB2".into(), "FC1".into()]);
    s7.deps = BTreeMap::from([
        ("FB2".into(), vec![("FB1".into(), Kind::Call)]),
        ("FC1".into(), vec![("FB1".into(), Kind::Call)]),
    ]);
    b.original(&mut s7, &["FB2", "FC1"]);
    s7.stamp_collateral.insert("FB1".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 1, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.failed, ["FB1"], "{}", ran.raw_log);
    assert!(
        ran.raw_log
            .contains("FB1 FAILED stamp-recompile: wrote another block (code 3->0), its original is not in the original project; the block is empty"),
        "{}",
        ran.raw_log
    );
    let adds = s7
        .calls
        .iter()
        .filter(|c| c.starts_with("add stamps"))
        .count();
    assert_eq!(adds, 1, "no further batch compiled: {:?}", s7.calls);
    assert!(
        !s7.calls.iter().any(|c| c.starts_with("generate")),
        "no generated restamp after the failure: {:?}",
        s7.calls
    );
    let facts = crate::step7::Step7::code_facts(&mut s7, &program(), &["FB1".into()]).unwrap();
    assert_eq!(facts["FB1"].code, b"", "the failed block's final bytes");
}

#[test]
fn compiler_messages_are_logged_and_reach_the_conflict_reason_when_the_wrapper_says_ok() {
    let mut b = conflicted_build("stamp-pane");
    let mut s7 = conflicted_studio(&mut b);
    s7.stamp_empty.insert("FB2".into());
    s7.stamp_pane = Some(
        "Compile: plant\\S7 Program\\Sources Files\\SOURCE\r\nE Ln 000002 Col 001: Unknown keyword.\r\nCompiler result: 1 Error(s), 0 Warning(s)\r\n"
            .into(),
    );
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.recompiled, 0, "{}", ran.raw_log);
    assert!(
        ran.raw_log
            .lines()
            .any(|l| l.contains("  FB2 error: L2:C1: Unknown keyword.")),
        "{}",
        ran.raw_log
    );
    let reason = &ran.report.counts.conflict_reasons["FB2"];
    assert!(
        reason.contains("wrote another block (code 3->0), its original is back"),
        "{reason}"
    );
    assert!(
        reason.contains("compiler: L2:C1: Unknown keyword."),
        "{reason}"
    );
    let facts = crate::step7::Step7::code_facts(&mut s7, &program(), &["FB2".into()]).unwrap();
    assert_eq!(facts["FB2"].code, b"mc7", "the original code is back");
}

#[test]
fn a_stamp_held_block_is_not_compiled_from_a_generated_source() {
    let order = "FB2\tFB2.scl\r\nFC1\tcopy\r\nFB1\tFB1.scl\r\n";
    let files = [
        (
            "FB2.scl",
            "FUNCTION_BLOCK FB2\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
        ),
        (
            "FB1.scl",
            "FUNCTION_BLOCK FB1\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
        ),
    ];
    let mut b = Build::new("stamp-held-restamp", order, &files);
    let mut s7 = Studio::new(&["FB2", "FC1", "FB1"]);
    s7.moves = BTreeSet::from(["FB1".into(), "FB2".into()]);
    s7.deps = BTreeMap::from([
        ("FB2".into(), vec![("FB1".into(), Kind::Call)]),
        ("FC1".into(), vec![("FB1".into(), Kind::Call)]),
    ]);
    b.original(&mut s7, &["FB2", "FC1", "FB1"]);
    s7.stamp_collateral.insert("FC1".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert!(
        ran.said("FC1 stamp-recompile: wrote another block (code 3->0), its original is back"),
        "{}",
        ran.raw_log
    );
    assert!(
        !s7.calls.iter().any(|c| c.starts_with("generate")),
        "a held block is not generated again: {:?}",
        s7.calls
    );
}

#[test]
fn the_final_audit_catches_a_block_damaged_during_restamp() {
    let order = "FC1\tcopy\r\nFC6\tfc6.scl\r\n";
    let mut b = Build::new("stamp-audit", order, &[("fc6.scl", FC6)]);
    let all = ["FC1", "FC6"];
    let mut s7 = Studio::new(&all);
    s7.moves = BTreeSet::from(["FC6".into()]);
    s7.deps = BTreeMap::from([("FC1".into(), vec![("FC6".into(), Kind::Call)])]);
    b.original(&mut s7, &all);
    s7.restamp_collateral.insert("FC6".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 1, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.failed, ["FC6"], "{}", ran.raw_log);
    assert!(
        ran.raw_log
            .contains("FC6 FAILED stamp-recompile: final audit: the block differs from the baseline (code 3->0); the block is empty"),
        "{}",
        ran.raw_log
    );
    let facts = crate::step7::Step7::code_facts(&mut s7, &program(), &["FC6".into()]).unwrap();
    assert_eq!(facts["FC6"].code, b"", "the failed block's final bytes");
}

#[test]
fn a_put_back_block_is_not_compiled_again_in_round_two() {
    let order = "FB2\tFB2.scl\r\nFB3\tFB3.scl\r\nFB1\tFB1.scl\r\n";
    let files = [
        (
            "FB2.scl",
            "FUNCTION_BLOCK FB2\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
        ),
        (
            "FB3.scl",
            "FUNCTION_BLOCK FB3\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
        ),
        (
            "FB1.scl",
            "FUNCTION_BLOCK FB1\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
        ),
    ];
    let mut b = Build::new("stamp-round-two", order, &files);
    let mut s7 = Studio::new(&["FB2", "FB3", "FB1"]);
    s7.moves = BTreeSet::from(["FB1".into(), "FB2".into(), "FB3".into()]);
    s7.deps = BTreeMap::from([
        ("FB2".into(), vec![("FB1".into(), Kind::Call)]),
        ("FB3".into(), vec![("FB1".into(), Kind::Call)]),
    ]);
    b.original(&mut s7, &["FB2", "FB3", "FB1"]);
    s7.stamp_empty.insert("FB2".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    let adds = s7
        .calls
        .iter()
        .filter(|c| c.starts_with("add stamps"))
        .count();
    assert_eq!(adds, 1, "{:?}", s7.calls);
    let note = "wrote another block (code 3->0), its original is back";
    assert_eq!(
        ran.report.counts.conflict_reasons["FB2"],
        format!("{note}; {NO_PANE}")
    );
    assert_eq!(ran.report.counts.recompiled, 1, "{}", ran.raw_log);
}

#[test]
fn a_db_missing_after_the_pass_goes_back_from_the_original() {
    let mut b = conflicted_build("stamp-db-missing");
    let mut s7 = conflicted_studio_with(&mut b, &["FB2", "FB1", "DB1"]);
    s7.stamp_lost.insert("DB1".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    let note = "missing after the stamp pass, its original is back";
    assert!(
        ran.said(&format!("DB1 stamp-recompile: {note}")),
        "{}",
        ran.raw_log
    );
    assert_eq!(ran.report.counts.conflict_reasons["DB1"], note);
    assert!(
        s7.calls
            .iter()
            .any(|c| c == "copy from orig/S7 Program: DB1"),
        "{:?}",
        s7.calls
    );
    assert!(s7.blocks.contains_key("DB1"));
}

#[test]
fn a_db_missing_after_the_pass_without_its_original_fails() {
    let mut b = conflicted_build("stamp-db-missing-fail");
    let mut s7 = conflicted_studio_with(&mut b, &["FB2", "FB1"]);
    s7.stamp_lost.insert("DB1".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 1, "{}", ran.raw_log);
    assert!(
        ran.report.counts.failed.iter().any(|block| block == "DB1"),
        "{}",
        ran.raw_log
    );
    assert!(
        ran.raw_log
            .contains("DB1 FAILED stamp-recompile: missing after the stamp pass, its original is not in the original project; the block is absent"),
        "{}",
        ran.raw_log
    );
    assert!(!s7.blocks.contains_key("DB1"));
}

#[test]
fn a_staged_project_copy_holds_every_file() {
    let root = std::env::temp_dir().join(format!("s7daemon-stage-all-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let from = root.join("from");
    let to = root.join("to");
    std::fs::create_dir_all(from.join("00000001")).unwrap();
    let files = [
        ("Plant.s7p", b"project".as_slice()),
        ("00000001/BLOCK.DBF", b"blocks".as_slice()),
        ("00000001/BLOCK.mdx", b"index".as_slice()),
        ("00000001/BLOCK.lck", b"lock".as_slice()),
    ];
    for (rel, bytes) in files {
        std::fs::write(from.join(rel), bytes).unwrap();
    }
    staging::copy_project(&from, &to).unwrap();
    for (rel, bytes) in files {
        assert_eq!(std::fs::read(to.join(rel)).unwrap(), bytes, "{rel}");
    }
    let _ = std::fs::remove_dir_all(root);
}

/// A code block's SSBPART interface record with a 2-byte list and a trailing pad.
fn interface(ty: u8, number: u16, pad: u8) -> Vec<u8> {
    let mut b = vec![ty];
    b.extend_from_slice(&number.to_le_bytes());
    b.extend_from_slice(&[2, 0, 0, 0, 2, 5, pad]);
    b
}

#[test]
fn preflight_allows_an_original_with_its_own_number_and_pad() {
    let mut b = conflicted_build("stamp-interface-excused");
    let mut s7 = conflicted_studio(&mut b);
    s7.interfaces.insert("FB2".into(), interface(1, 0, 0));
    s7.original_interfaces
        .insert("FB2".into(), interface(1, 2, 0x3b));
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.recompiled, 1, "{}", ran.raw_log);
    assert!(
        s7.calls.iter().any(|c| c.starts_with("add stamps")),
        "{:?}",
        s7.calls
    );
    assert!(
        !ran.raw_log.contains("not compiled again"),
        "{}",
        ran.raw_log
    );
}

#[test]
fn put_back_of_an_original_with_its_own_number_and_pad_is_accepted() {
    let mut b = conflicted_build("stamp-interface-put-back");
    let mut s7 = conflicted_studio(&mut b);
    let original = interface(1, 2, 0x3b);
    s7.interfaces.insert("FB2".into(), interface(1, 0, 0));
    s7.original_interfaces
        .insert("FB2".into(), original.clone());
    s7.stamp_empty.insert("FB2".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.recompiled, 0, "{}", ran.raw_log);
    let note = "wrote another block (code 3->0), its original is back";
    assert!(
        ran.said(&format!("FB2 stamp-recompile: {note}")),
        "{}",
        ran.raw_log
    );
    assert_eq!(
        ran.report.counts.conflict_reasons["FB2"],
        format!("{note}; {NO_PANE}")
    );
    let facts = crate::step7::Step7::code_facts(&mut s7, &program(), &["FB2".into()]).unwrap();
    assert_eq!(facts["FB2"].code, b"mc7");
    assert_eq!(facts["FB2"].interface, original);
}

#[test]
fn a_different_interface_type_byte_refuses_the_target() {
    let mut b = conflicted_build("stamp-interface-type");
    let mut s7 = conflicted_studio(&mut b);
    s7.interfaces.insert("FB2".into(), interface(1, 0, 0));
    s7.original_interfaces
        .insert("FB2".into(), interface(5, 0, 0));
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert!(
        !s7.calls.iter().any(|c| c.starts_with("add stamps")),
        "{:?}",
        s7.calls
    );
    assert_eq!(
        ran.report.counts.conflict_reasons["FB2"],
        "not compiled again: its original could not replace it if STEP 7 damaged it"
    );
    let facts = crate::step7::Step7::code_facts(&mut s7, &program(), &["FB2".into()]).unwrap();
    assert_eq!(facts["FB2"].code, b"mc7");
    assert_eq!(facts["FB2"].interface, interface(1, 0, 0));
}

#[test]
fn a_compile_writing_another_interface_type_is_damage_and_puts_the_original_back() {
    let mut b = conflicted_build("stamp-interface-damage");
    let mut s7 = conflicted_studio(&mut b);
    let original = interface(1, 0, 0);
    s7.interfaces.insert("FB2".into(), original.clone());
    s7.original_interfaces
        .insert("FB2".into(), original.clone());
    s7.compiled_interfaces
        .insert("FB2".into(), interface(5, 0, 0));
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.recompiled, 0, "{}", ran.raw_log);
    let note = "wrote another block (interface bytes), its original is back";
    assert!(
        ran.said(&format!("FB2 stamp-recompile: {note}")),
        "{}",
        ran.raw_log
    );
    assert_eq!(
        ran.report.counts.conflict_reasons["FB2"],
        format!("{note}; {NO_PANE}")
    );
    let facts = crate::step7::Step7::code_facts(&mut s7, &program(), &["FB2".into()]).unwrap();
    assert_eq!(facts["FB2"].code, b"mc7");
    assert_eq!(facts["FB2"].interface, original);
}

#[test]
fn a_damaged_stamp_block_says_the_pane_held_no_messages() {
    let mut b = conflicted_build("stamp-pane-empty");
    let mut s7 = conflicted_studio(&mut b);
    s7.stamp_empty.insert("FB2".into());
    s7.stamp_pane = Some(
        "Compile: plant\\S7 Program\\Sources Files\\SOURCE\r\nCompiler result: 0 Error(s), 0 Warning(s)\r\n"
            .into(),
    );
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    let why = "the compile pane holds no messages for source stamps_r1_b1";
    assert!(
        ran.raw_log
            .lines()
            .any(|l| l.ends_with(&format!("  FB2 error pane: {why}"))),
        "{}",
        ran.raw_log
    );
    let reason = &ran.report.counts.conflict_reasons["FB2"];
    assert!(reason.contains(why), "{reason}");
}

#[test]
fn a_damaged_stamp_block_says_the_pane_was_not_read() {
    let mut b = conflicted_build("stamp-pane-missing");
    let mut s7 = conflicted_studio(&mut b);
    s7.stamp_empty.insert("FB2".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert!(
        ran.raw_log
            .lines()
            .any(|l| l.ends_with(&format!("  FB2 {NO_PANE}"))),
        "{}",
        ran.raw_log
    );
    let reason = &ran.report.counts.conflict_reasons["FB2"];
    assert!(reason.ends_with(NO_PANE), "{reason}");
}

/// Three blocks for the DB stamp tests: DB1 and DB2 sources, a UDT compiled after them,
/// so both DBs are older than the UDT's interface stamp.
fn db_stamp_build(tag: &str, order: &str, blocks: &[&str]) -> (Build, Studio) {
    let db = |n: u32| format!("DATA_BLOCK DB {n}\r\nBEGIN\r\nEND_DATA_BLOCK\r\n");
    let files: Vec<(String, String)> = match order.contains("UDT2") {
        true => vec![
            ("db1.awl".into(), db(1)),
            ("db2.awl".into(), db(2)),
            (
                "udt1.scl".into(),
                "TYPE UDT1\r\nSTRUCT\r\n  x : INT;\r\nEND_STRUCT\r\nEND_TYPE\r\n".into(),
            ),
            (
                "udt2.scl".into(),
                "TYPE UDT2\r\nSTRUCT\r\n  y : INT;\r\nEND_STRUCT\r\nEND_TYPE\r\n".into(),
            ),
            (
                "fb1.scl".into(),
                "FUNCTION_BLOCK FB1\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n".into(),
            ),
        ],
        false => vec![
            ("db1.awl".into(), db(1)),
            ("db2.awl".into(), db(2)),
            (
                "udt1.scl".into(),
                "TYPE UDT1\r\nSTRUCT\r\n  x : INT;\r\nEND_STRUCT\r\nEND_TYPE\r\n".into(),
            ),
            (
                "fb1.scl".into(),
                "FUNCTION_BLOCK FB1\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n".into(),
            ),
        ],
    };
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(f, t)| (f.as_str(), t.as_str()))
        .collect();
    let mut b = Build::new(tag, order, &refs);
    let mut names: Vec<&str> = blocks.to_vec();
    names.sort();
    names.dedup();
    let mut s7 = Studio::new(&names);
    b.original(&mut s7, &names);
    (b, s7)
}

#[test]
fn matching_instance_dbs_with_only_udt_conflicts_are_skipped_and_counted() {
    let order = "DB1\tdb1.awl\r\nDB2\tdb2.awl\r\nUDT1\tudt1.scl\r\n";
    let (b, mut s7) = db_stamp_build("stamp-skip-one", order, &["DB1", "DB2", "UDT1"]);
    s7.deps = BTreeMap::from([
        ("DB1".into(), vec![("UDT1".into(), Kind::Udt)]),
        ("DB2".into(), vec![("UDT1".into(), Kind::Udt)]),
    ]);
    s7.matching_instance_dbs.insert("DB1".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert!(
        ran.said("stamps: skipped 1 instance DBs with matching FB interface stamps and only UDT conflicts"),
        "{}",
        ran.raw_log
    );
    assert!(
        !s7.calls
            .iter()
            .any(|c| c.contains("DB1") && c.starts_with("add stamps")),
        "{:?}",
        s7.calls
    );
    assert!(
        s7.calls.iter().any(|c| c.starts_with("add stamps_r1_DB2")),
        "{:?}",
        s7.calls
    );
    assert!(
        ran.report.counts.in_conflict.contains(&"DB1".to_string()),
        "{:?}",
        ran.report.counts
    );
    assert_eq!(
        ran.report.counts.conflict_reasons["DB1"],
        "not compiled again: its interface stamp matches its FB and its conflicts are only UDTs"
    );
    assert_eq!(ran.report.counts.recompiled, 1, "{}", ran.raw_log);
}

#[test]
fn one_matching_instance_db_with_two_udt_conflicts_is_skipped_once_over_rounds() {
    let order = "DB1\tdb1.awl\r\nUDT1\tudt1.scl\r\nUDT2\tudt2.scl\r\n";
    let (b, mut s7) = db_stamp_build("stamp-skip-two-udt", order, &["DB1", "UDT1", "UDT2"]);
    s7.deps = BTreeMap::from([(
        "DB1".into(),
        vec![("UDT1".into(), Kind::Udt), ("UDT2".into(), Kind::Udt)],
    )]);
    s7.matching_instance_dbs.insert("DB1".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    let skip_lines = ran
        .log
        .iter()
        .filter(|l| l.starts_with("stamps: skipped "))
        .count();
    assert_eq!(skip_lines, 1, "{:#?}", ran.log);
    assert!(
        ran.said("stamps: skipped 1 instance DBs with matching FB interface stamps and only UDT conflicts"),
        "{}",
        ran.raw_log
    );
    assert!(
        !s7.calls.iter().any(|c| c.starts_with("add stamps")),
        "no DB source added: {:?}",
        s7.calls
    );
    assert_eq!(ran.report.counts.recompiled, 0);
    assert_eq!(ran.report.counts.in_conflict, ["DB1"]);
}

#[test]
fn a_matching_instance_db_with_another_conflict_is_not_skipped() {
    let order = "DB1\tdb1.awl\r\nFB1\tfb1.scl\r\nUDT1\tudt1.scl\r\n";
    let (b, mut s7) = db_stamp_build("stamp-skip-mixed", order, &["DB1", "FB1", "UDT1"]);
    s7.deps = BTreeMap::from([(
        "DB1".into(),
        vec![("FB1".into(), Kind::Instance), ("UDT1".into(), Kind::Udt)],
    )]);
    s7.matching_instance_dbs.insert("DB1".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert!(
        !ran.log.iter().any(|l| l.starts_with("stamps: skipped ")),
        "{:#?}",
        ran.log
    );
    assert!(
        s7.calls.iter().any(|c| c.starts_with("add stamps_r1_DB1")),
        "{:?}",
        s7.calls
    );
    assert_eq!(ran.report.counts.recompiled, 1, "{}", ran.raw_log);
    assert!(ran.report.counts.in_conflict.is_empty());
}

#[test]
fn a_global_and_an_older_instance_db_are_not_skipped() {
    let order = "DB1\tdb1.awl\r\nDB2\tdb2.awl\r\nFB1\tfb1.scl\r\nUDT1\tudt1.scl\r\n";
    let (b, mut s7) = db_stamp_build(
        "stamp-skip-global-old",
        order,
        &["DB1", "DB2", "FB1", "UDT1"],
    );
    s7.deps = BTreeMap::from([
        ("DB1".into(), vec![("UDT1".into(), Kind::Udt)]),
        ("DB2".into(), vec![("FB1".into(), Kind::Instance)]),
    ]);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert!(
        !ran.log.iter().any(|l| l.starts_with("stamps: skipped ")),
        "{:#?}",
        ran.log
    );
    assert!(
        s7.calls.iter().any(|c| c == "add stamps_r1_DB1"),
        "{:?}",
        s7.calls
    );
    assert!(
        s7.calls.iter().any(|c| c == "compile stamps_r1_DB1"),
        "both DBs compile in one joined source: {:?}",
        s7.calls
    );
    assert!(
        ran.log
            .iter()
            .any(|l| l.starts_with("stamps: round 1 DB batch 1: 2 DBs [DB1 DB2] in ")),
        "{:#?}",
        ran.log
    );
    assert_eq!(ran.report.counts.recompiled, 2, "{}", ran.raw_log);
    assert!(ran.report.counts.in_conflict.is_empty());
}

#[test]
fn a_matching_db_is_compiled_once_its_fb_changes_and_is_uncounted() {
    let order = "DB1\tdb1.awl\r\nDB2\tdb2.awl\r\nUDT1\tudt1.scl\r\n";
    let (b, mut s7) = db_stamp_build("stamp-skip-reevaluate", order, &["DB1", "DB2", "UDT1"]);
    s7.deps = BTreeMap::from([
        ("DB1".into(), vec![("UDT1".into(), Kind::Udt)]),
        ("DB2".into(), vec![("UDT1".into(), Kind::Udt)]),
    ]);
    s7.matching_instance_dbs.insert("DB1".into());
    s7.unmatch_matching_after_stamp_compile.insert("DB1".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert!(
        !ran.log.iter().any(|l| l.starts_with("stamps: skipped ")),
        "{:#?}",
        ran.log
    );
    assert!(
        s7.calls.iter().any(|c| c.starts_with("add stamps_r2_DB1")),
        "{:?}",
        s7.calls
    );
    assert_eq!(ran.report.counts.recompiled, 2, "{}", ran.raw_log);
    assert!(ran.report.counts.in_conflict.is_empty());
    assert!(ran.report.counts.conflict_reasons.is_empty());
}

fn conflict(
    user: &str,
    used: &str,
    kind: Kind,
    user_sec: u8,
    used_sec: u8,
) -> sclbench_stamps::Conflict {
    let stamp = |sec: u8| sclbench_s7p::Timestamp {
        year: 2001,
        month: 1,
        day: 1,
        hour: 0,
        minute: 0,
        second: sec,
        millis: 0,
    };
    sclbench_stamps::Conflict {
        user: user.into(),
        used: used.into(),
        kind,
        user_stamp: kind.user_stamp(),
        user_time: stamp(user_sec),
        used_time: stamp(used_sec),
    }
}

#[test]
fn final_conflicts_compare_keys_with_original_and_count_new_ones() {
    let order = "FC1\tcopy\r\nFC2\tcopy\r\nFB1\tfb1.scl\r\n";
    let mut b = Build::new("stamp-original-overlap", order, &[("fb1.scl", FB1)]);
    b.req.restamp = false;
    let mut s7 = Studio::new(&["FC1", "FC2", "FB1"]);
    s7.deps = BTreeMap::from([
        ("FC1".into(), vec![("FB1".into(), Kind::Call)]),
        ("FC2".into(), vec![("FB1".into(), Kind::Call)]),
    ]);
    b.original(&mut s7, &["FC1", "FC2", "FB1"]);
    // Same key as FC1 with different dates, and the same user/used under another kind.
    s7.original_conflicts = vec![
        conflict("FC1", "FB1", Kind::Call, 10, 20),
        conflict("FC2", "FB1", Kind::Udt, 10, 20),
    ];
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert!(
        ran.said("stamps: 2 conflicts remain (1 also in original, 1 new; in conflict: FC1 FC2)"),
        "{}",
        ran.raw_log
    );
    assert_eq!(ran.report.counts.in_conflict, ["FC1", "FC2"]);
    assert_eq!(ran.json["in_conflict"], serde_json::json!(["FC1", "FC2"]));
    assert!(ran.json["conflict_reasons"]["FC1"].is_string());
}

#[test]
fn final_conflicts_with_an_empty_or_unavailable_original_say_so() {
    let order = "FC1\tcopy\r\nFB1\tfb1.scl\r\n";
    let setup = |tag: &str, original: bool, fail: bool| {
        let mut b = Build::new(tag, order, &[("fb1.scl", FB1)]);
        b.req.restamp = false;
        let mut s7 = Studio::new(&["FC1", "FB1"]);
        s7.deps = BTreeMap::from([("FC1".into(), vec![("FB1".into(), Kind::Call)])]);
        if original {
            b.original(&mut s7, &["FC1", "FB1"]);
        } else {
            s7.blocks.insert("FB1".into(), false);
        }
        s7.fail_original_conflicts = fail;
        (b, s7)
    };

    let (b, mut s7) = setup("stamp-original-empty", true, false);
    let ran = b.run(&mut s7);
    assert!(
        ran.said("stamps: 1 conflicts remain (0 also in original, 1 new; in conflict: FC1)"),
        "{}",
        ran.raw_log
    );

    let (b, mut s7) = setup("stamp-original-none", false, false);
    let ran = b.run(&mut s7);
    assert!(
        ran.said("stamps: 1 conflicts remain (comparison unavailable; in conflict: FC1)"),
        "{}",
        ran.raw_log
    );

    let (b, mut s7) = setup("stamp-original-fail", true, true);
    let ran = b.run(&mut s7);
    assert!(
        ran.said("stamps: original conflicts not read (original conflicts failed): comparison unavailable"),
        "{}",
        ran.raw_log
    );
    assert!(
        ran.said("stamps: 1 conflicts remain (comparison unavailable; in conflict: FC1)"),
        "{}",
        ran.raw_log
    );
}

#[test]
fn db_add_fails_once_then_retries_before_the_db_is_removed() {
    let order = "DB1\tdb1.awl\r\nUDT1\tudt1.scl\r\n";
    let (b, mut s7) = db_stamp_build("stamp-db-add-once", order, &["DB1", "UDT1"]);
    s7.deps = BTreeMap::from([("DB1".into(), vec![("UDT1".into(), Kind::Udt)])]);
    s7.add_failures.insert("stamps_r1_DB1".into(), 1);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    let first_fail = s7
        .calls
        .iter()
        .position(|c| c == "add stamps_r1_DB1 failed")
        .expect("first Add failed");
    let second_add = s7
        .calls
        .iter()
        .position(|c| c == "add stamps_r1_DB1")
        .expect("second Add");
    let removed = s7.calls[second_add..]
        .iter()
        .position(|c| c == "remove DB1")
        .map(|p| p + second_add)
        .expect("DB removed");
    let compiled = s7
        .calls
        .iter()
        .position(|c| c == "compile stamps_r1_DB1")
        .expect("DB compiled");
    assert!(
        first_fail < second_add && second_add < removed && removed < compiled,
        "{:?}",
        s7.calls
    );
    assert_eq!(ran.report.counts.recompiled, 1, "{}", ran.raw_log);
    assert!(ran.report.counts.in_conflict.is_empty());
}

#[test]
fn db_add_name_collision_uses_a_free_name_with_its_basename() {
    let order = "DB1\tdb1.awl\r\nUDT1\tudt1.scl\r\n";
    let (b, mut s7) = db_stamp_build("stamp-db-name-free", order, &["DB1", "UDT1"]);
    s7.deps = BTreeMap::from([("DB1".into(), vec![("UDT1".into(), Kind::Udt)])]);
    s7.taken_names.insert("stamps_r1_DB1".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    let first = s7
        .calls
        .iter()
        .position(|c| c == "add stamps_r1_DB1 taken")
        .expect("first Add refused the taken name");
    let second = s7
        .calls
        .iter()
        .position(|c| c == "add stamps_r1_DB1_1")
        .expect("retry under a free name");
    let removed = s7.calls[second..]
        .iter()
        .position(|c| c == "remove DB1")
        .map(|p| p + second)
        .expect("DB removed only after Add");
    let compiled = s7
        .calls
        .iter()
        .position(|c| c == "compile stamps_r1_DB1_1")
        .expect("compiled");
    assert!(
        first < second && second < removed && removed < compiled,
        "{:?}",
        s7.calls
    );
    assert!(
        s7.added_stems
            .iter()
            .any(|(name, stem)| name == "stamps_r1_DB1_1" && stem == "stamps_r1_DB1_1"),
        "{:?}",
        s7.added_stems
    );
    assert!(
        s7.calls.iter().any(|c| c == "compile stamps_r1_DB1_1"),
        "{:?}",
        s7.calls
    );
    assert!(
        s7.calls.iter().all(|c| c != "remove source stamps_r1_DB1"),
        "the foreign base name is not removed: {:?}",
        s7.calls
    );
    assert_eq!(ran.report.counts.recompiled, 1, "{}", ran.raw_log);
    assert!(ran.report.counts.in_conflict.is_empty());
}

#[test]
fn db_add_fails_twice_leaves_the_db_and_the_pass_goes_on() {
    let order = "DB1\tdb1.awl\r\nDB2\tdb2.awl\r\nUDT1\tudt1.scl\r\n";
    let (b, mut s7) = db_stamp_build("stamp-db-add-twice", order, &["DB1", "DB2", "UDT1"]);
    s7.deps = BTreeMap::from([
        ("DB1".into(), vec![("UDT1".into(), Kind::Udt)]),
        ("DB2".into(), vec![("UDT1".into(), Kind::Udt)]),
    ]);
    s7.add_failures.insert("stamps_r1_DB1".into(), 2);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(
        s7.calls
            .iter()
            .filter(|c| *c == "add stamps_r1_DB1 failed")
            .count(),
        2,
        "{:?}",
        s7.calls
    );
    assert!(
        !s7.calls.iter().any(|c| c == "remove DB1"),
        "{:?}",
        s7.calls
    );
    assert!(
        !s7.calls
            .iter()
            .any(|c| c.starts_with("compile stamps") && c.contains("DB1")),
        "{:?}",
        s7.calls
    );
    assert!(
        s7.blocks.contains_key("DB1"),
        "the DB compiled in the main pass stays"
    );
    assert!(ran.report.counts.failed.is_empty());
    assert!(
        ran.report.counts.in_conflict.contains(&"DB1".to_string()),
        "{:?}",
        ran.report.counts
    );
    assert!(
        ran.report.counts.conflict_reasons["DB1"].starts_with(
            "not compiled again: its source could not be added: stamps_r1_DB1: source not added"
        ),
        "{}",
        ran.report.counts.conflict_reasons["DB1"]
    );
    let reason_lines = ran
        .log
        .iter()
        .filter(|l| l.starts_with("DB1 stamp-recompile: not compiled again"))
        .count();
    assert_eq!(reason_lines, 1, "{:#?}", ran.log);
    assert!(
        s7.calls.iter().any(|c| c == "compile stamps_r1_DB2"),
        "{:?}",
        s7.calls
    );
    assert_eq!(ran.report.counts.recompiled, 1, "{}", ran.raw_log);
}

#[test]
fn db_add_taken_twice_leaves_the_db() {
    let order = "DB1\tdb1.awl\r\nUDT1\tudt1.scl\r\n";
    let (b, mut s7) = db_stamp_build("stamp-db-taken-twice", order, &["DB1", "UDT1"]);
    s7.deps = BTreeMap::from([("DB1".into(), vec![("UDT1".into(), Kind::Udt)])]);
    s7.taken_names
        .extend(["stamps_r1_DB1".into(), "stamps_r1_DB1_1".into()]);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(
        s7.calls
            .iter()
            .filter(|c| c.starts_with("add stamps_r1_DB1") && c.ends_with(" taken"))
            .count(),
        2,
        "{:?}",
        s7.calls
    );
    assert!(s7.blocks.contains_key("DB1"));
    assert!(ran.report.counts.failed.is_empty());
    assert!(
        ran.report.counts.in_conflict.contains(&"DB1".to_string()),
        "{:?}",
        ran.report.counts
    );
    assert!(
        !s7.calls.iter().any(|c| c.starts_with("compile stamps")),
        "{:?}",
        s7.calls
    );
}

#[test]
fn a_db_whose_removal_fails_is_left_and_not_counted() {
    let order = "DB1\tdb1.awl\r\nDB2\tdb2.awl\r\nUDT1\tudt1.scl\r\n";
    let (b, mut s7) = db_stamp_build("stamp-db-remove-fail", order, &["DB1", "DB2", "UDT1"]);
    s7.deps = BTreeMap::from([
        ("DB1".into(), vec![("UDT1".into(), Kind::Udt)]),
        ("DB2".into(), vec![("UDT1".into(), Kind::Udt)]),
    ]);
    s7.remove_fails.insert("DB1".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    let add = s7
        .calls
        .iter()
        .position(|c| c == "add stamps_r1_DB1")
        .unwrap();
    let remove = s7.calls[add..]
        .iter()
        .position(|c| c == "remove DB1 DB2")
        .map(|p| p + add)
        .expect("both DBs removed in one call");
    let drop_source = s7.calls[remove..]
        .iter()
        .position(|c| c == "remove source stamps_r1_DB1")
        .map(|p| p + remove)
        .unwrap();
    assert!(add < remove && remove < drop_source, "{:?}", s7.calls);
    assert!(
        !s7.calls.iter().any(|c| c == "compile stamps_r1_DB1"),
        "{:?}",
        s7.calls
    );
    assert!(s7.blocks.contains_key("DB1"));
    assert!(ran.report.counts.failed.is_empty());
    assert!(
        ran.report.counts.conflict_reasons["DB1"]
            .starts_with("not compiled again: its removal failed"),
        "{}",
        ran.report.counts.conflict_reasons["DB1"]
    );
    assert!(
        s7.calls.iter().any(|c| c == "compile stamps_r1_DB2"),
        "{:?}",
        s7.calls
    );
    assert_eq!(ran.report.counts.recompiled, 1, "{}", ran.raw_log);
}

#[test]
fn a_db_with_no_original_backup_is_not_removed() {
    let order = "DB1\tdb1.awl\r\nUDT1\tudt1.scl\r\n";
    let db = "DATA_BLOCK DB 1\r\nBEGIN\r\nEND_DATA_BLOCK\r\n";
    let udt = "TYPE UDT1\r\nSTRUCT\r\n  x : INT;\r\nEND_STRUCT\r\nEND_TYPE\r\n";
    let mut b = Build::new(
        "stamp-db-no-backup",
        order,
        &[("db1.awl", db), ("udt1.scl", udt)],
    );
    let mut s7 = Studio::new(&["DB1", "UDT1"]);
    s7.deps = BTreeMap::from([("DB1".into(), vec![("UDT1".into(), Kind::Udt)])]);
    b.original(&mut s7, &["UDT1"]);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert!(
        !s7.calls.iter().any(|c| c == "add stamps_r1_DB1"),
        "{:?}\n{}",
        s7.calls,
        ran.raw_log
    );
    assert_eq!(
        s7.calls.iter().filter(|c| *c == "remove DB1").count(),
        1,
        "only the main pass removed DB1: {:?}",
        s7.calls
    );
    assert!(s7.blocks.contains_key("DB1"));
    assert!(ran.report.counts.failed.is_empty());
    assert!(
        ran.report.counts.conflict_reasons["DB1"].contains("no original to put it back from"),
        "{}",
        ran.report.counts.conflict_reasons["DB1"]
    );
}

#[test]
fn a_db_compile_that_writes_none_rolls_back_fails_and_the_pass_continues() {
    let order = "DB1\tdb1.awl\r\nDB2\tdb2.awl\r\nDB3\tdb3.awl\r\nUDT1\tudt1.scl\r\nFC9\tcopy\r\nFB1\tfb1.scl\r\n";
    let db3 = "DATA_BLOCK DB 3\r\nBEGIN\r\nEND_DATA_BLOCK\r\n";
    let db_sources = [
        ("db1.awl", "DATA_BLOCK DB 1\r\nBEGIN\r\nEND_DATA_BLOCK\r\n"),
        ("db2.awl", "DATA_BLOCK DB 2\r\nBEGIN\r\nEND_DATA_BLOCK\r\n"),
        ("db3.awl", db3),
        (
            "udt1.scl",
            "TYPE UDT1\r\nSTRUCT\r\n  x : INT;\r\nEND_STRUCT\r\nEND_TYPE\r\n",
        ),
        ("fb1.scl", FB1),
    ];
    let mut b = Build::new("stamp-db-none-rollback", order, &db_sources);
    let mut s7 = Studio::new(&["DB1", "DB2", "DB3", "UDT1", "FC9", "FB1"]);
    b.original(&mut s7, &["DB1", "DB2", "DB3", "UDT1", "FC9", "FB1"]);
    s7.deps = BTreeMap::from([
        ("DB1".into(), vec![("UDT1".into(), Kind::Udt)]),
        ("DB2".into(), vec![("UDT1".into(), Kind::Udt)]),
        ("FC9".into(), vec![("FB1".into(), Kind::Call)]),
    ]);
    s7.stamp_no_write.insert("DB1".into());
    s7.stamp_lost.insert("DB3".into());
    s7.pane = Some(
        "E Ln 000002 Col 001: Time stamp of UDT 1 more recent than the block.\r\nE Ln 000002 Col 001: Error while generating the online interface. Declaration section too long\r\nCompiler result: 2 Error(s), 0 Warning(s)\r\n"
            .into(),
    );
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 1, "{}", ran.raw_log);
    assert!(
        ran.report.counts.failed.iter().any(|b| b == "DB1"),
        "{}",
        ran.raw_log
    );
    assert!(
        ran.raw_log.contains(
            "DB1 FAILED stamp-recompile: no block written; the original block copied back (rollback:"
        ),
        "{}",
        ran.raw_log
    );
    let reason = &ran.report.counts.conflict_reasons["DB1"];
    assert!(reason.contains("rollback:"), "{reason}");
    assert!(
        reason.contains("Time stamp of UDT 1 more recent than the block"),
        "compiler messages reach the reason: {reason}"
    );
    assert!(
        s7.blocks.contains_key("DB1"),
        "the original comes back: {:?}",
        s7.calls
    );
    assert!(
        s7.calls.iter().any(|c| c == "compile stamps_r1_DB1"),
        "the batch compiled DB2 in one joined source: {:?}",
        s7.calls
    );
    assert!(
        s7.blocks.contains_key("DB2"),
        "the pass goes on with DB2: {:?}",
        s7.calls
    );
    assert!(
        ran.log
            .iter()
            .any(|l| l.starts_with("stamps: round 1 DB batch 1: 2 DBs [DB1 DB2] in ")),
        "{:#?}",
        ran.log
    );
    assert!(
        s7.calls.iter().any(|c| c == "generate FC9"),
        "restamp runs after the rollback: {:?}",
        s7.calls
    );
    assert!(
        ran.said("DB3 stamp-recompile: missing after the stamp pass, its original is back"),
        "audit runs after the rollback: {}",
        ran.raw_log
    );
    assert!(s7.blocks.contains_key("DB3"), "audit put DB3 back");
    assert!(
        s7.calls.iter().any(|c| c == "remove source stamps_r1_DB1"),
        "its temporary source is removed after a rollback: {:?}",
        s7.calls
    );
    assert!(!s7.sources.contains_key("stamps_r1_DB1"));
    assert_eq!(ran.report.counts.in_conflict, ["DB1"]);
    assert!(
        ran.said("stamps: 1 conflicts remain (0 also in original, 1 new; in conflict: DB1)"),
        "{}",
        ran.raw_log
    );
}

#[test]
fn an_scl_db_compile_that_moves_no_code_stamp_is_not_a_success() {
    let order = "DB1\tdb1.scl\r\nDB2\tdb2.awl\r\nUDT1\tudt1.scl\r\n";
    let db_scl = "DATA_BLOCK DB 1\r\nBEGIN\r\nEND_DATA_BLOCK\r\n";
    let db_awl = "DATA_BLOCK DB 2\r\nBEGIN\r\nEND_DATA_BLOCK\r\n";
    let udt = "TYPE UDT1\r\nSTRUCT\r\n  x : INT;\r\nEND_STRUCT\r\nEND_TYPE\r\n";
    let mut b = Build::new(
        "stamp-db-scl-none",
        order,
        &[("db1.scl", db_scl), ("db2.awl", db_awl), ("udt1.scl", udt)],
    );
    let mut s7 = Studio::new(&["DB1", "DB2", "UDT1"]);
    s7.deps = BTreeMap::from([
        ("DB1".into(), vec![("UDT1".into(), Kind::Udt)]),
        ("DB2".into(), vec![("UDT1".into(), Kind::Udt)]),
    ]);
    s7.stamp_no_write.insert("DB1".into());
    b.original(&mut s7, &["DB1", "DB2", "UDT1"]);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert!(
        ran.report.counts.failed.is_empty(),
        "{:?}",
        ran.report.counts
    );
    assert!(
        s7.calls.iter().any(|c| c == "compile stamps_r1_DB1"),
        "{:?}",
        s7.calls
    );
    let stamp_add = s7
        .calls
        .iter()
        .position(|c| c == "add stamps_r1_DB1")
        .unwrap();
    assert!(
        !s7.calls[stamp_add..].iter().any(|c| c == "remove DB1"),
        "an SCL DB is compiled over without removal: {:?}",
        s7.calls
    );
    assert!(s7.blocks.contains_key("DB1"));
    assert!(
        ran.report.counts.in_conflict.contains(&"DB1".to_string()),
        "{:?}",
        ran.report.counts
    );
    assert!(
        ran.report.counts.conflict_reasons["DB1"]
            .contains("not compiled again: its source wrote no block"),
        "{}",
        ran.report.counts.conflict_reasons["DB1"]
    );
    assert!(
        s7.calls.iter().any(|c| c == "compile stamps_r1_DB2"),
        "{:?}",
        s7.calls
    );
    assert_eq!(ran.report.counts.recompiled, 1, "{}", ran.raw_log);
}

#[test]
fn a_db_rollback_that_cannot_restore_stays_fatal_and_stops_restamp() {
    let order = "DB1\tdb1.awl\r\nUDT1\tudt1.scl\r\nFC9\tcopy\r\nFB1\tfb1.scl\r\n";
    let (b, mut s7) = db_stamp_build(
        "stamp-db-restore-fail",
        order,
        &["DB1", "UDT1", "FC9", "FB1"],
    );
    s7.deps = BTreeMap::from([
        ("DB1".into(), vec![("UDT1".into(), Kind::Udt)]),
        ("FC9".into(), vec![("FB1".into(), Kind::Call)]),
    ]);
    s7.stamp_no_write.insert("DB1".into());
    s7.fail_copy_times.insert("DB1".into(), 2);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 1, "{}", ran.raw_log);
    assert!(
        ran.report.counts.failed.iter().any(|b| b == "DB1"),
        "{}",
        ran.raw_log
    );
    assert!(
        !s7.calls.iter().any(|c| c == "generate FC9"),
        "a fatal rollback stops restamp: {:?}",
        s7.calls
    );
}

/// A build of `count` `.awl` DB sources and one UDT source, all DBs depending on UDT1.
fn db_batch_build(tag: &str, count: u32) -> (Build, Studio) {
    let mut order = String::new();
    let mut files: Vec<(String, String)> = Vec::new();
    for n in 1..=count {
        order.push_str(&format!("DB{n}\tdb{n}.awl\r\n"));
        files.push((
            format!("db{n}.awl"),
            format!("DATA_BLOCK DB {n}\r\nBEGIN\r\nEND_DATA_BLOCK\r\n"),
        ));
    }
    order.push_str("UDT1\tudt1.scl\r\n");
    files.push((
        "udt1.scl".into(),
        "TYPE UDT1\r\nSTRUCT\r\n  x : INT;\r\nEND_STRUCT\r\nEND_TYPE\r\n".into(),
    ));
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(f, t)| (f.as_str(), t.as_str()))
        .collect();
    let mut b = Build::new(tag, &order, &refs);
    let names: Vec<String> = (1..=count)
        .map(|n| format!("DB{n}"))
        .chain(std::iter::once("UDT1".to_string()))
        .collect();
    let name_refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut s7 = Studio::new(&name_refs);
    b.original(&mut s7, &name_refs);
    s7.deps = (1..=count)
        .map(|n| (format!("DB{n}"), vec![("UDT1".into(), Kind::Udt)]))
        .collect();
    (b, s7)
}

#[test]
fn all_dbs_of_a_round_compile_as_one_joined_source_inner_to_outer() {
    let (b, mut s7) = db_batch_build("stamp-db-batch-all", 3);
    s7.deps = BTreeMap::from([
        ("DB1".into(), vec![("DB2".into(), Kind::Udt)]),
        ("DB2".into(), vec![("UDT1".into(), Kind::Udt)]),
        ("DB3".into(), vec![("UDT1".into(), Kind::Udt)]),
    ]);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.recompiled, 3, "{}", ran.raw_log);
    assert!(ran.report.counts.in_conflict.is_empty());
    assert!(ran.report.counts.failed.is_empty());
    assert!(
        ran.log
            .iter()
            .any(|l| l.starts_with("stamps: round 1 DB batch 1: 3 DBs [DB2 DB1 DB3] in ")),
        "inner-to-outer order and count/names/seconds in the batch line: {:#?}",
        ran.log
    );
    let start = s7
        .calls
        .iter()
        .position(|c| c == "add stamps_r1_DB2")
        .expect("joined source named after its first DB");
    let stamp_calls: Vec<&str> = s7.calls[start..].iter().map(String::as_str).collect();
    assert_eq!(
        stamp_calls,
        [
            "add stamps_r1_DB2",
            "remove DB2 DB1 DB3",
            "compile stamps_r1_DB2",
            "remove source stamps_r1_DB2",
        ],
        "{:?}",
        s7.calls
    );
    assert!(s7.blocks.contains_key("DB1"));
    assert!(s7.blocks.contains_key("DB2"));
    assert!(s7.blocks.contains_key("DB3"));
    assert!(!s7.calls.iter().any(|c| c.starts_with("copy from ")));
}

#[test]
fn a_db_batch_with_one_error_keeps_the_others_retries_it_alone_and_restores_it() {
    let (b, mut s7) = db_batch_build("stamp-db-batch-one-error", 3);
    s7.stamp_no_write.insert("DB2".into());
    s7.pane = Some(
        "Compile: plant\\S7 Program\\Sources Files\\SOURCE\r\nE Ln 000005 Col 001: Unknown keyword.\r\nCompiler result: 1 Error(s), 0 Warning(s)\r\n"
            .into(),
    );
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 1, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.recompiled, 2, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.failed, ["DB2"], "{}", ran.raw_log);
    assert_eq!(ran.report.counts.in_conflict, ["DB2"], "{}", ran.raw_log);
    assert!(
        ran.report.counts.conflict_reasons["DB2"].contains("Unknown keyword"),
        "{}",
        ran.report.counts.conflict_reasons["DB2"]
    );
    assert!(
        ran.report.counts.conflict_reasons["DB2"].contains("rollback:"),
        "{}",
        ran.report.counts.conflict_reasons["DB2"]
    );
    assert!(
        ran.log
            .iter()
            .any(|l| l.starts_with("stamps: round 1 DB batch 1: 3 DBs [DB1 DB2 DB3] in ")),
        "{:#?}",
        ran.log
    );
    let compiles: Vec<&str> = s7
        .calls
        .iter()
        .filter(|c| c.starts_with("compile stamps"))
        .map(String::as_str)
        .collect();
    assert_eq!(
        compiles,
        ["compile stamps_r1_DB1", "compile stamps_r1_DB2",],
        "the batch wrote DB1/DB3; only DB2 is retried alone: {:?}",
        s7.calls
    );
    assert!(
        s7.calls
            .iter()
            .filter(|c| *c == "copy from orig/S7 Program: DB2")
            .count()
            == 1,
        "{:?}",
        s7.calls
    );
    assert!(
        !s7.calls
            .iter()
            .any(|c| c.contains("DB1") && c.starts_with("copy from "))
            && !s7
                .calls
                .iter()
                .any(|c| c.contains("DB3") && c.starts_with("copy from ")),
        "{:?}",
        s7.calls
    );
    assert!(s7.blocks.contains_key("DB1"));
    assert!(s7.blocks.contains_key("DB2"));
    assert!(s7.blocks.contains_key("DB3"));
}

#[test]
fn a_db_batch_that_writes_nothing_sends_every_member_to_the_single_path() {
    let (b, mut s7) = db_batch_build("stamp-db-batch-writes-none", 2);
    s7.stamp_no_write.insert("DB1".into());
    s7.stamp_no_write.insert("DB2".into());
    s7.pane = Some(
        "Compile: plant\\S7 Program\\Sources Files\\SOURCE\r\nE Ln 000005 Col 001: Unknown keyword.\r\nCompiler result: 1 Error(s), 0 Warning(s)\r\n"
            .into(),
    );
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 1, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.recompiled, 0, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.failed, ["DB1", "DB2"], "{}", ran.raw_log);
    assert_eq!(ran.report.counts.in_conflict, ["DB1", "DB2"]);
    assert!(
        ran.log
            .iter()
            .any(|l| l.starts_with("stamps: round 1 DB batch 1: 2 DBs [DB1 DB2] in ")),
        "{:#?}",
        ran.log
    );
    let compiles: Vec<&str> = s7
        .calls
        .iter()
        .filter(|c| c.starts_with("compile stamps"))
        .map(String::as_str)
        .collect();
    assert_eq!(
        compiles,
        [
            "compile stamps_r1_DB1",
            "compile stamps_r1_DB1",
            "compile stamps_r1_DB2",
        ],
        "batch wrote none; each DB compiled alone once: {:?}",
        s7.calls
    );
    for db in ["DB1", "DB2"] {
        assert!(
            s7.calls
                .iter()
                .any(|c| c == &format!("copy from orig/S7 Program: {db}")),
            "{db} restored: {:?}",
            s7.calls
        );
        assert!(
            ran.report.counts.conflict_reasons[db].contains("rollback:"),
            "{db}: {}",
            ran.report.counts.conflict_reasons[db]
        );
        assert!(s7.blocks.contains_key(db), "{db} is present again");
    }
}

#[test]
fn removal_failing_for_one_member_rebuilds_the_batch_without_it() {
    let (b, mut s7) = db_batch_build("stamp-db-batch-remove-middle", 3);
    s7.remove_fails.insert("DB2".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.recompiled, 2, "{}", ran.raw_log);
    assert!(ran.report.counts.failed.is_empty());
    assert_eq!(ran.report.counts.in_conflict, ["DB2"]);
    assert!(
        ran.report.counts.conflict_reasons["DB2"]
            .starts_with("not compiled again: its removal failed"),
        "{}",
        ran.report.counts.conflict_reasons["DB2"]
    );
    let remove = s7
        .calls
        .iter()
        .position(|c| c == "remove DB1 DB2 DB3")
        .expect("the whole batch is removed in one call");
    let drop_old = s7.calls[remove..]
        .iter()
        .position(|c| c == "remove source stamps_r1_DB1")
        .map(|p| p + remove)
        .expect("the source containing the unremoved DB is dropped");
    let compile = s7
        .calls
        .iter()
        .filter(|c| *c == "compile stamps_r1_DB1")
        .count();
    assert_eq!(compile, 1, "{:?}", s7.calls);
    assert!(
        s7.calls[drop_old..]
            .iter()
            .any(|c| c == "compile stamps_r1_DB1"),
        "{:?}",
        s7.calls
    );
    assert!(
        !s7.calls.iter().any(|c| c == "compile stamps_r1_DB2"),
        "DB2 is not in the compiled source: {:?}",
        s7.calls
    );
    assert!(
        !s7.calls
            .iter()
            .any(|c| c == "copy from orig/S7 Program: DB2"),
        "DB2 was never removed: {:?}",
        s7.calls
    );
    let file = b.req.build.join("stamps").join("stamps_r1_DB1.awl");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("DB 1") && text.contains("DB 3"), "{text}");
    assert!(!text.contains("DB 2"), "DB2 is out of the batch: {text}");
    assert!(s7.blocks.contains_key("DB2"));
    assert!(s7.blocks.contains_key("DB1") && s7.blocks.contains_key("DB3"));
}

#[test]
fn a_dead_session_in_a_db_batch_lists_every_removed_member_as_may_be_absent() {
    let (b, mut s7) = db_batch_build("stamp-db-batch-session", 3);
    s7.end_at_compile = Some(3);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 2, "{}", ran.raw_log);
    let error = ran.json["error"].as_str().unwrap();
    assert!(error.contains("ended during compile_sources"), "{error}");
    assert!(error.contains("stopped at DB3"), "{error}");
    assert_eq!(
        s7.calls.last().map(String::as_str),
        Some("compile stamps_r1_DB1 session ended"),
        "{:?}",
        s7.calls
    );
    assert_eq!(
        ran.report.counts.failed,
        ["DB1", "DB2", "DB3"],
        "{}",
        ran.raw_log
    );
    assert_eq!(ran.report.counts.recompiled, 0, "{}", ran.raw_log);
    assert!(
        ran.log
            .iter()
            .any(|l| l.starts_with("stamps: round 1 DB batch 1: 3 DBs [DB1 DB2 DB3] in ")),
        "the batch line is still written: {:#?}",
        ran.log
    );
    for db in ["DB1", "DB2", "DB3"] {
        assert!(ran.note(db).contains("may be absent"), "{}", ran.note(db));
        assert!(
            !s7.blocks.contains_key(db),
            "{db} was removed before the compile"
        );
    }
    assert!(
        !s7.calls.iter().any(|c| c.starts_with("copy from ")),
        "no restore after the session ends: {:?}",
        s7.calls
    );
    assert!(
        !s7.calls
            .iter()
            .any(|c| c.starts_with("remove source stamps")),
        "{:?}",
        s7.calls
    );
}

#[test]
fn a_db_without_an_original_stays_out_of_a_mixed_batch() {
    let order = "DB1\tdb1.awl\r\nDB2\tdb2.awl\r\nUDT1\tudt1.scl\r\n";
    let files = [
        ("db1.awl", "DATA_BLOCK DB 1\r\nBEGIN\r\nEND_DATA_BLOCK\r\n"),
        ("db2.awl", "DATA_BLOCK DB 2\r\nBEGIN\r\nEND_DATA_BLOCK\r\n"),
        (
            "udt1.scl",
            "TYPE UDT1\r\nSTRUCT\r\n  x : INT;\r\nEND_STRUCT\r\nEND_TYPE\r\n",
        ),
    ];
    let mut b = Build::new("stamp-db-batch-no-original", order, &files);
    let mut s7 = Studio::new(&["DB1", "DB2", "UDT1"]);
    s7.deps = BTreeMap::from([
        ("DB1".into(), vec![("UDT1".into(), Kind::Udt)]),
        ("DB2".into(), vec![("UDT1".into(), Kind::Udt)]),
    ]);
    b.original(&mut s7, &["DB1", "UDT1"]);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.recompiled, 1, "{}", ran.raw_log);
    assert!(ran.report.counts.failed.is_empty());
    assert_eq!(ran.report.counts.in_conflict, ["DB2"]);
    assert!(
        ran.report.counts.conflict_reasons["DB2"].contains("no original to put it back from"),
        "{}",
        ran.report.counts.conflict_reasons["DB2"]
    );
    assert!(
        !s7.calls.iter().any(|c| c == "remove DB2"),
        "DB2 is never removed by the stamp pass: {:?}",
        s7.calls
    );
    assert!(
        !s7.calls
            .iter()
            .any(|c| c.contains("DB2") && c.starts_with("add stamps")),
        "{:?}",
        s7.calls
    );
    assert!(
        s7.calls.iter().any(|c| c == "compile stamps_r1_DB1"),
        "{:?}",
        s7.calls
    );
    assert!(s7.blocks.contains_key("DB1") && s7.blocks.contains_key("DB2"));
}

#[test]
fn a_second_round_compiles_the_db_left_out_of_the_first_batch() {
    let (b, mut s7) = db_batch_build("stamp-db-batch-round-two", 3);
    s7.matching_instance_dbs.insert("DB1".into());
    s7.unmatch_matching_after_stamp_compile.insert("DB1".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.recompiled, 3, "{}", ran.raw_log);
    assert!(ran.report.counts.in_conflict.is_empty());
    assert!(ran.report.counts.failed.is_empty());
    assert!(ran.report.counts.conflict_reasons.is_empty());
    assert!(
        ran.log
            .iter()
            .any(|l| l.starts_with("stamps: round 1 DB batch 1: 2 DBs [DB2 DB3] in ")),
        "{:#?}",
        ran.log
    );
    assert!(
        ran.log
            .iter()
            .any(|l| l.starts_with("stamps: round 2 DB batch 1: 1 DBs [DB1] in ")),
        "{:#?}",
        ran.log
    );
    assert!(
        s7.calls.iter().any(|c| c == "compile stamps_r1_DB2")
            && s7.calls.iter().any(|c| c == "compile stamps_r2_DB1"),
        "{:?}",
        s7.calls
    );
}

#[test]
fn db_batch_counts_and_import_json_equal_the_one_by_one_path() {
    let setup = |tag: &str, batch_bytes: Option<u64>| {
        let (mut b, mut s7) = db_batch_build(tag, 3);
        if let Some(n) = batch_bytes {
            b.req.batch_bytes = n;
        }
        s7.stamp_no_write.insert("DB2".into());
        s7.pane = Some(
            "Compile: plant\\S7 Program\\Sources Files\\SOURCE\r\nE Ln 000005 Col 001: Unknown keyword.\r\nCompiler result: 1 Error(s), 0 Warning(s)\r\n"
                .into(),
        );
        (b, s7)
    };
    let (b_batch, mut s_batch) = setup("stamp-db-batch-parity-batch", None);
    let ran_batch = b_batch.run(&mut s_batch);
    let (b_one, mut s_one) = setup("stamp-db-batch-parity-one", Some(1));
    let ran_one = b_one.run(&mut s_one);
    assert_eq!(
        ran_batch.report.exit_code(),
        ran_one.report.exit_code(),
        "batch:\n{}\none:\n{}",
        ran_batch.raw_log,
        ran_one.raw_log
    );
    assert_eq!(
        ran_batch.report.counts, ran_one.report.counts,
        "batch:\n{}\none:\n{}",
        ran_batch.raw_log, ran_one.raw_log
    );
    for key in [
        "kind",
        "compiled",
        "failed",
        "kept",
        "dropped",
        "recompiled",
        "in_conflict",
        "conflict_reasons",
        "blocks",
        "error",
    ] {
        assert_eq!(
            ran_batch.json.get(key),
            ran_one.json.get(key),
            "{key} differs\nbatch:\n{}\none:\n{}",
            ran_batch.raw_log,
            ran_one.raw_log
        );
    }
    assert!(
        s_batch.calls.iter().any(|c| c == "remove DB1 DB2 DB3"),
        "the batch path really batched: {:?}",
        s_batch.calls
    );
    assert!(
        !s_one.calls.iter().any(|c| c == "remove DB1 DB2 DB3"),
        "the control path really went one by one: {:?}",
        s_one.calls
    );
}

#[test]
fn ninety_five_dbs_take_one_batch_and_six_com_b_calls() {
    let (b, mut s7) = db_batch_build("stamp-db-batch-95", 95);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.recompiled, 95, "{}", ran.raw_log);
    assert!(ran.report.counts.in_conflict.is_empty());
    assert!(ran.report.counts.failed.is_empty());
    let batch_line = ran
        .log
        .iter()
        .find(|l| l.starts_with("stamps: round 1 DB batch 1: 95 DBs ["))
        .unwrap_or_else(|| panic!("no 95-DB batch line: {:#?}", ran.log));
    assert!(
        batch_line.contains("DB1") && batch_line.contains("DB95"),
        "{batch_line}"
    );
    let start = s7
        .calls
        .iter()
        .position(|c| c == "add stamps_r1_DB1")
        .expect("one joined source added");
    let stamp_calls: Vec<&str> = s7.calls[start..].iter().map(String::as_str).collect();
    assert_eq!(stamp_calls.len(), 4, "{:?}", stamp_calls);
    assert_eq!(stamp_calls[0], "add stamps_r1_DB1");
    assert!(
        stamp_calls[1].starts_with("remove DB1 DB2 ") && stamp_calls[1].ends_with("DB95"),
        "one removal call: {}",
        stamp_calls[1]
    );
    assert_eq!(stamp_calls[2], "compile stamps_r1_DB1");
    assert_eq!(stamp_calls[3], "remove source stamps_r1_DB1");
    assert_eq!(
        s7.compile_calls, 3,
        "two main compiles and one for the whole DB batch: {:?}",
        s7.calls
    );
    assert!(
        ran.log.iter().all(|l| !l.contains("DB batch 2")),
        "all 95 DBs fit under the main compile's 4 MB batch limit: {:#?}",
        ran.log
    );
}

#[test]
fn a_batch_writing_nothing_puts_remaining_members_back_after_a_fatal_restore() {
    let (b, mut s7) = db_batch_build("stamp-db-batch-fatal-remainder", 2);
    s7.stamp_no_write.insert("DB1".into());
    s7.stamp_no_write.insert("DB2".into());
    s7.fail_copy_back.insert("DB1".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 1, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.failed, ["DB1"], "{}", ran.raw_log);
    assert!(
        ran.report.counts.conflict_reasons["DB1"].contains("could not be put back"),
        "{}",
        ran.report.counts.conflict_reasons["DB1"]
    );
    assert!(
        s7.blocks.contains_key("DB2"),
        "DB2 was removed in the batch and put back after DB1's fatal restore: {:?}",
        s7.calls
    );
    assert!(
        s7.calls
            .iter()
            .any(|c| c == "copy from orig/S7 Program: DB2"),
        "{:?}",
        s7.calls
    );
    assert!(
        !s7.blocks.contains_key("DB1"),
        "DB1's restore failed and is listed failed, not silent: {:?}",
        s7.calls
    );
}
