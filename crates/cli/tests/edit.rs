//! Synthetic CLI integration tests for `sclbench edit` and the maintenance patch
//! (docs/DESIGN.md "Edits").

mod common;

use common::{Blk, CODE, Folder, import, sclbench, scratch, write_project};
use sclbench_db::{NewEdit, Store};
use std::fs;

const IFACE: &[u8] = &[1, 0, 0, 4, 0, 0, 0, 5, 1, 5, 5];

/// An edit in force of a block the build copies now (the lifter refuses
/// it since, a new upload made it STL): the build says it is not built,
/// and the way out is to take it back. Its versions and its revert are
/// read from the store, not from a build that has no source of it, which
/// refused both with "FC1 is copied ... no source to edit".
#[test]
fn an_edit_of_a_block_copied_now_is_listed_and_taken_back() {
    let dir = scratch("edit_of_a_copied_block");
    let project = dir.join("plant");
    write_project(
        &project,
        &[Folder {
            id: 1,
            blocks: vec![Blk::fc(1, CODE, IFACE), Blk::db(1, IFACE, &[0, 1])],
        }],
    );
    let store = dir.join("plant.sclb");
    import(&project, &store);
    let store_s = store.display().to_string();
    let id = Store::open(&store)
        .unwrap()
        .add_edit(&NewEdit {
            folder: "00000001",
            block: "FC1",
            text: Some("FUNCTION FC1 : VOID\nBEGIN\n  ;\nEND_FUNCTION\n"),
            base: "FUNCTION FC1 : VOID\nBEGIN\nEND_FUNCTION\n",
            note: "made when FC1 lifted",
        })
        .unwrap();

    let shown = sclbench(&["edit", &store_s, "FC1", "--show"]);
    assert_eq!(shown.code, 1, "{}", shown.out);
    assert!(shown.err.contains("FC1 is copied"), "{}", shown.err);

    let history = sclbench(&["edit", &store_s, "FC1"]);
    assert_eq!(history.code, 0, "{}", history.err);
    assert!(
        history.out.starts_with(&format!("00000001\tFC1\t#{id}\t")),
        "{}",
        history.out
    );
    let base = sclbench(&["edit", &store_s, "FC1", "--show-base"]);
    assert_eq!(base.code, 0, "{}", base.err);
    assert_eq!(base.out, "FUNCTION FC1 : VOID\nBEGIN\nEND_FUNCTION\n");

    let reverted = sclbench(&["edit", &store_s, "fc1", "--revert"]);
    assert_eq!(reverted.code, 0, "{}", reverted.err);
    assert!(
        reverted.out.contains(&format!("edit #{id} taken back")),
        "{}",
        reverted.out
    );
    let listed = sclbench(&["edit", &store_s]);
    assert_eq!(listed.out, "no edits in force\n");
}

/// BASE's import refused DB1 and put the original back: the next patch
/// compiles DB1 again though its source is the one BASE wrote. Without an
/// import result the patch says so and takes only what changed.
#[test]
fn a_source_that_failed_in_the_base_import_compiles_again() {
    let dir = scratch("patch_after_a_failed_import");
    let project = dir.join("plant");
    write_project(
        &project,
        &[Folder {
            id: 1,
            blocks: vec![Blk::fc(1, CODE, IFACE), Blk::db(1, IFACE, &[0, 1])],
        }],
    );
    let store = dir.join("plant.sclb");
    import(&project, &store);
    let path = |name: &str| dir.join(name).display().to_string();
    let (store, base) = (store.display().to_string(), path("base"));
    let full = sclbench(&["build", &store, &base]);
    assert_eq!(full.code, 0, "{}", full.err);

    let patch = |out: &str| {
        let done = sclbench(&["build", &store, &path(out), "--patch", &base]);
        assert_eq!(done.code, 0, "{}", done.err);
        let order = fs::read_to_string(dir.join(out).join("00000001/patch.txt")).unwrap();
        (done.out, order)
    };
    let (report, order) = patch("without");
    assert!(order.contains("DB1\tcopy"), "{order}");
    assert!(report.contains("no import result"), "{report}");

    // as import_build.ps1 writes it, FC1 kept and DB1 refused
    fs::write(
        dir.join("base/00000001/import.json"),
        r#"{"kind":"import","compiled":0,"failed":1,"kept":1,"blocks":[
            {"item":"FC1","verb":"copy","outcome":"kept","note":"copy"},
            {"item":"DB1","verb":"source","outcome":"failed","note":"no block written"}]}"#,
    )
    .unwrap();
    let (report, order) = patch("with");
    assert!(order.contains("DB1\tdb1"), "{order}");
    assert!(
        report.contains("DB1 failed in the base build's import (no block written)"),
        "{report}"
    );
    assert!(!report.contains("no import result"), "{report}");
}
