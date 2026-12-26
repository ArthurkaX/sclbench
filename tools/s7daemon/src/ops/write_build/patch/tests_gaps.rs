//! Gap-coverage tests for `write-build --into --order patch.txt` (cr/INTOGAPS.md 4..5).

use super::super::tests::{Bench, step_names};
use super::super::*;
use crate::desktop::selection::ProgramRef;
use crate::ops::tests::Fake;
use crate::sources::SourceKind;

fn run_patch(
    tag: &str,
    patch: &str,
    setup: impl FnOnce(&mut Fake, &mut Bench),
) -> (Outcome, Vec<String>, SyncDir) {
    let mut b = Bench::new(tag);
    let copy = b.request.copy_to.clone();
    std::fs::create_dir_all(copy.join("ombstx")).unwrap();
    std::fs::write(copy.join("plant.s7p"), "s7p").unwrap();
    std::fs::write(copy.join("ombstx/SUBBLK.DBF"), "blocks").unwrap();
    b.request.existing = true;
    b.request.order = PATCH_ORDER.into();
    let mut fake = Fake::new(&[
        ("FC1", "FUNCTION FC 1\nEND_FUNCTION\n"),
        ("FB2", "FUNCTION_BLOCK FB 2\nEND_FUNCTION_BLOCK\n"),
    ]);
    setup(&mut fake, &mut b);
    let sync = SyncDir::new(&b.request.sync_dir(), "git");
    sync.prepare(&copy.display().to_string()).unwrap();
    let project = Run::target(&b.request);
    let skip = &mut Always(Resolution::Skip);
    let exported = ops::export(&sync, &project, &mut fake, skip, None).unwrap();
    assert!(exported.ok, "{}", exported.summary);
    let mut settings = sync.settings();
    settings.sclb = Some(b.request.sclb.display().to_string());
    sync.save_settings(&settings).unwrap();
    sync.git.commit_all("written from plant.sclb").unwrap();
    let plc = b.request.plc_dir();
    std::fs::write(plc.join(PATCH_ORDER), patch).unwrap();
    let seen = fake.seen.clone();
    b.host.fake = Some(fake);
    let (outcome, _events) = b.go(&Stop::default());
    let calls = seen.lock().unwrap().clone();
    (outcome, calls, sync)
}

/// A patch names no program: a project of two S7 programs is refused before anything is
/// written into STEP 7 (the fake sees no call at all), with the reason saying so.
#[test]
fn gap3t_two_programs_patch_refused_before_any_write() {
    let patch = "FB2\tfb2_Motor.scl\nFB9\tfb9_Other.scl\n";
    let mut b = Bench::new("gap3t-two");
    let copy = b.request.copy_to.clone();
    std::fs::create_dir_all(copy.join("ombstx")).unwrap();
    std::fs::write(copy.join("plant.s7p"), "s7p").unwrap();
    std::fs::write(copy.join("ombstx/SUBBLK.DBF"), "blocks").unwrap();
    b.request.existing = true;
    b.request.order = PATCH_ORDER.into();
    let mut fake = Fake::new(&[
        ("FB2", "FUNCTION_BLOCK FB 2\nEND_FUNCTION_BLOCK\n"),
        ("FB9", "FUNCTION_BLOCK FB 9\nEND_FUNCTION_BLOCK\n"),
    ]);
    let sync = SyncDir::new(&b.request.sync_dir(), "git");
    sync.prepare(&copy.display().to_string()).unwrap();
    let project = Run::target(&b.request);
    let skip = &mut Always(Resolution::Skip);
    let exported = ops::export(&sync, &project, &mut fake, skip, None).unwrap();
    assert!(exported.ok, "{}", exported.summary);
    let mut settings = sync.settings();
    settings.sclb = Some(b.request.sclb.display().to_string());
    settings.programs.insert(
        "Other_Prog".into(),
        ProgramRef {
            name: "Other_Prog".into(),
            parent: "CPU 315".into(),
        },
    );
    sync.save_settings(&settings).unwrap();
    let other = sync.root.join("view/Other_Prog");
    std::fs::create_dir_all(other.join("Sources")).unwrap();
    std::fs::create_dir_all(other.join("Symbols")).unwrap();
    std::fs::write(
        other.join("Sources/fb9_Other.scl"),
        "FUNCTION_BLOCK FB9\nBEGIN\n  CALL SFB 8, DB 8;\nEND_FUNCTION_BLOCK\n",
    )
    .unwrap();
    std::fs::write(
        other.join("Symbols/Symbols.sdf"),
        "\"TON\",\"SFB 8\",\"SFB 8\",\"\"\r\n",
    )
    .unwrap();
    sync.git.commit_all("written from plant.sclb").unwrap();
    let plc = b.request.plc_dir();
    std::fs::write(plc.join(PATCH_ORDER), patch).unwrap();
    let fb2 = "FUNCTION_BLOCK FB2\r\nBEGIN\r\n  CALL SFB 4, DB 4;\r\nEND_FUNCTION_BLOCK\r\n";
    let fb9 = "FUNCTION_BLOCK FB9\r\nBEGIN\r\n  CALL SFB 8, DB 8;\r\nEND_FUNCTION_BLOCK\r\n";
    std::fs::write(plc.join("fb2_Motor.scl"), fb2).unwrap();
    std::fs::write(plc.join("fb9_Other.scl"), fb9).unwrap();
    let seen = fake.seen.clone();
    b.host.fake = Some(fake);
    let (outcome, events) = b.go(&Stop::default());
    assert_eq!(outcome.end, End::Refused, "{}", outcome.text());
    assert_eq!(
        outcome.why.as_deref(),
        Some("the project has 2 S7 programs: a patch is written only into a project of one")
    );
    assert_eq!(step_names(&events), ["checks ok", "checks refused"]);
    let calls = seen.lock().unwrap().clone();
    assert!(calls.is_empty(), "no write into STEP 7: {calls:?}");
    assert!(!plc.join(IMPORT_JSON).exists());
    assert_eq!(sync.git.run(&["status", "--porcelain"]).unwrap().trim(), "");
    assert_eq!(sync.settings().programs.len(), 2);
}

#[test]
fn gap4_batch_rollback_on_second_block_failure_restores_batch() {
    let patch = "FB10\tbatch004\nFB11\tbatch004\n";
    let (outcome, _calls, sync) = run_patch("gap4", patch, |fake, b| {
        fake.add_source(
            "batch004",
            SourceKind::Scl,
            "FUNCTION_BLOCK FB10\nBEGIN\nEND_FUNCTION_BLOCK\nFUNCTION_BLOCK FB11\nBEGIN\nEND_FUNCTION_BLOCK\n",
        );
        fake.fail_compile_once.push("batch004".into());
        let plc = b.request.plc_dir();
        std::fs::create_dir_all(plc.join("Sources")).unwrap();
        std::fs::write(
            plc.join("Sources/batch004"),
            "FUNCTION_BLOCK FB10\nBEGIN\n  // edit1\nEND_FUNCTION_BLOCK\nFUNCTION_BLOCK FB11\nBEGIN\n  // edit2\nEND_FUNCTION_BLOCK\n",
        )
        .unwrap();
    });
    assert!(!outcome.ok(), "expected failure on batch004");
    let view_batch = std::fs::read_to_string(sync.root.join("view/S7 Program(1)/Sources/batch004"))
        .unwrap_or_default();
    assert!(
        !view_batch.contains("// edit1"),
        "batch004 should be rolled back: {view_batch}"
    );
}

#[test]
fn gap5_synthesized_udt_drop_compiles_holder_before_drop() {
    let patch = "UDT3\tudt3.scl\nDB10\tdb10.scl\nUDT3\tdrop\n";
    let (outcome, calls, _sync) = run_patch("gap5", patch, |_fake, b| {
        let plc = b.request.plc_dir();
        std::fs::write(
            plc.join("udt3.scl"),
            "TYPE UDT3\nSTRUCT\n  x : INT;\nEND_STRUCT\nEND_TYPE\n",
        )
        .unwrap();
        std::fs::write(
            plc.join("db10.scl"),
            "DATA_BLOCK DB10\n  UDT3\nBEGIN\nEND_DATA_BLOCK\n",
        )
        .unwrap();
    });
    assert!(outcome.ok(), "{}", outcome.summary());
    let db_pos = calls.iter().position(|c| c.contains("db10")).unwrap();
    let drop_pos = calls
        .iter()
        .rposition(|c| c.contains("remove") && c.contains("UDT3"))
        .unwrap();
    assert!(
        db_pos < drop_pos,
        "holder DB10 must compile before UDT3 drop: {calls:?}"
    );
}

#[test]
fn gap6_generated_block_with_missing_instance_db_cleans_up_on_compile_error() {
    let patch = "FC1\tgenerate\nFB2\tfb2_Motor.scl\n";
    let (outcome, calls, _sync) = run_patch("gap6", patch, |fake, b| {
        fake.blocks.insert(
            "FC1".into(),
            "FUNCTION FC 1 : VOID\nBEGIN\n  CALL SFB 12, DB 12;\nEND_FUNCTION\n".into(),
        );
        fake.fail_compile_once.push("FC1".into());
        let plc = b.request.plc_dir();
        std::fs::write(
            plc.join("fb2_Motor.scl"),
            "FUNCTION_BLOCK FB2\nBEGIN\nEND_FUNCTION_BLOCK\n",
        )
        .unwrap();
    });
    assert!(
        calls.iter().any(|c| c == "remove DB12"),
        "expected temporary DB12 cleanup on compile error ({}): {calls:?}",
        outcome.summary()
    );
    assert!(
        calls.iter().any(|c| c == "remove source gen_instances"),
        "expected gen_instances source cleanup: {calls:?}"
    );
}
