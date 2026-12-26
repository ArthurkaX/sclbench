//! Block writes STEP 7 refuses or fails, against the fake STEP 7: a block it does not compile back
//! from its text is refused before any write, and a write that failed leaves no error behind for
//! the writes after it.

use super::*;

/// FC1 and FC2 exported; the files of `Blocks/` then hold what the cases put there.
fn exported() -> (Tmp, SyncDir, ProjectRef, Fake) {
    let (t, sync, project) = setup("writes");
    let mut s7 = Fake::new(&[
        (
            "FC1",
            "FUNCTION FC 1 : VOID\nTITLE =\nBEGIN\nEND_FUNCTION\n",
        ),
        (
            "FC2",
            "FUNCTION FC 2 : VOID\nTITLE =\nBEGIN\nEND_FUNCTION\n",
        ),
    ]);
    let r = export(
        &sync,
        &project,
        &mut s7,
        &mut Always(Resolution::Skip),
        None,
    )
    .unwrap();
    assert_eq!(outcomes(&r), vec![o("FC1", "written"), o("FC2", "written")]);
    (t, sync, project, s7)
}

/// A library block (`STANDARD`) and a know-how protected one are refused with the reason; nothing
/// is written, and the other block of the run is.
#[test]
fn unwritable_blocks_refused() {
    let rows: [(&str, &str); 2] = [
        (
            "FUNCTION FC 1 : VOID\nTITLE = changed\nFAMILY : IEC\nNAME : AD_DT_TM\nSTANDARD\nVERSION : 1.2\n\nBEGIN\nEND_FUNCTION\n",
            "STANDARD",
        ),
        (
            "FUNCTION FC 1 : VOID\nTITLE = changed\nKNOW_HOW_PROTECT\nVERSION : 0.1\n\nBEGIN\nEND_FUNCTION\n",
            "know-how",
        ),
    ];
    for (text, reason) in rows {
        let (_t, sync, project, mut s7) = exported();
        edit(&sync, "view/S7_Program/Blocks/fc1.awl", text);
        edit(
            &sync,
            "view/S7_Program/Blocks/fc2.awl",
            "FUNCTION FC 2 : VOID\nTITLE = new\nBEGIN\nEND_FUNCTION\n",
        );
        let r = import(
            &sync,
            &project,
            &mut s7,
            &NoGuard,
            &mut Always(Resolution::Skip),
            false,
        )
        .unwrap();
        assert_eq!(
            outcomes(&r),
            vec![o("FC1", "refused"), o("FC2", "verified")]
        );
        assert!(r.items[0].note.contains(reason), "{}", r.items[0].note);
        assert_eq!(s7.writes, ["FC2"]);
        assert!(!s7.blocks["FC1"].contains("changed"));
    }
}

/// A write that does not compile, then a good one: the good one is verified, the error stays with
/// the failed block even when the pane STEP 7 left open still shows it (the helper before dlib
/// read it again for FC1998 on the VM).
#[test]
fn failed_write_then_good_one() {
    let (_t, sync, project, mut s7) = exported();
    edit(
        &sync,
        "view/S7_Program/Blocks/fc1.awl",
        "FUNCTION FC 1 : VOID\nTITLE =\nNOT_COMPILED\nBEGIN\nEND_FUNCTION\n",
    );
    edit(
        &sync,
        "view/S7_Program/Blocks/fc2.awl",
        "FUNCTION FC 2 : VOID\nTITLE = new\nBEGIN\nEND_FUNCTION\n",
    );
    let r = import(
        &sync,
        &project,
        &mut s7,
        &NoGuard,
        &mut Always(Resolution::Skip),
        false,
    )
    .unwrap();
    assert_eq!(
        outcomes(&r),
        vec![o("FC1", "not-written"), o("FC2", "verified")]
    );
    assert!(
        r.items[0].note.contains("Unknown keyword"),
        "{}",
        r.items[0].note
    );
    assert!(
        !r.items[1].note.contains("Unknown keyword"),
        "{}",
        r.items[1].note
    );
    assert_eq!(s7.writes, ["FC1", "FC2"]);

    // the next run: FC2 again with the stale pane still there
    edit(
        &sync,
        "view/S7_Program/Blocks/fc2.awl",
        "FUNCTION FC 2 : VOID\nTITLE = newer\nBEGIN\nEND_FUNCTION\n",
    );
    let r = import(
        &sync,
        &project,
        &mut s7,
        &NoGuard,
        &mut Always(Resolution::Skip),
        false,
    )
    .unwrap();
    assert_eq!(
        outcomes(&r),
        vec![o("FC1", "not-written"), o("FC2", "verified")]
    );
}

/// A compile output an earlier write left is not read for the next one, even when the write
/// itself writes none.
#[test]
fn stale_output_never_counts() {
    let (_t, sync, project, mut s7) = exported();
    let log = sync.scratch("import-log");
    std::fs::create_dir_all(&log).unwrap();
    std::fs::write(
        log.join(crate::step7::COMPILE_OUTPUT_FILE),
        "E Ln 000001 Col 001: an earlier write's error.\n",
    )
    .unwrap();
    edit(
        &sync,
        "view/S7_Program/Blocks/fc2.awl",
        "FUNCTION FC 2 : VOID\nTITLE = new\nBEGIN\nEND_FUNCTION\n",
    );
    let r = import(
        &sync,
        &project,
        &mut s7,
        &NoGuard,
        &mut Always(Resolution::Skip),
        false,
    )
    .unwrap();
    assert_eq!(outcomes(&r), vec![o("FC2", "verified")]);
}
