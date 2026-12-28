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
    // A global DB with one real INT member has a source the build writes.
    const INT_DB: &[u8] = &[5, 0, 0, 5, 0, 0, 0, 0x11, 4, 1, 5, 4];
    write_project(
        &project,
        &[Folder {
            id: 1,
            blocks: vec![Blk::fc(1, CODE, IFACE), Blk::db(1, INT_DB, &[0, 0])],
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

    // as `ops::import_build` writes it, FC1 kept and DB1 refused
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

/// Hex bytes of a fixture.
fn hex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|b| u8::from_str_radix(b, 16).unwrap())
        .collect()
}

/// FB10 compiled from SCL, without code (the record of oracle lift16 FB
/// 1762, as the build's own tests hold it), its instance DB15 an F-DB
/// (language 34: copied, as no source compiles it) and OB1, copied.
fn fb_with_a_copied_instance_db(root: &std::path::Path) {
    let list = [
        0x05, 0x09, 0x07, 0x09, 0x07, 0x02, 0x01, 0x02, 0x05, 0x0c, 0x08, 0x0c, 0x01, 0x0c,
    ];
    let values = [
        0xff, 0xff, 0x02, 0, 0, 0, 0xff, 0x7f, 0, 0, 0x50, 0x40, 0x01,
    ];
    let fb_record = [&[0x01, 0, 0, 0x0e, 0, 0x0d, 0][..], &list, &values].concat();
    let db_record = [&[0x0a, 10, 0, 0x0e, 0, 0, 0][..], &list].concat();
    let image = hex("00 04 00 00 00 02 00 00 00 00 00 00 7f ff 40 50 00 00 00 00");
    let sub = |kind: u32, language: u32, code: &[u8], interface: &[u8]| {
        let mut sub = common::Sub::new(kind, code, interface);
        sub.language = language;
        sub
    };
    let blk = |typ: u32, number: u32, sub: common::Sub| Blk {
        typ,
        number,
        subs: vec![sub],
    };
    write_project(
        root,
        &[Folder {
            id: 1,
            blocks: vec![
                blk(14, 10, sub(14, 4, &[], &fb_record)),
                blk(10, 15, sub(10, 34, &image, &db_record)),
                blk(8, 1, sub(8, 1, &[0x65, 0x00], &[])),
            ],
        }],
    );
}

/// `edit --check` says what `edit --from` and `build` would, writing
/// nothing: a changed initial value passes; a static added to FB10 leaves
/// its copied instance DB15 compiled against the old variables (stale), a
/// text cut short and a block without a source are refused, exit 1 each.
#[test]
fn a_check_says_what_edit_and_build_would_and_writes_nothing() {
    let dir = scratch("edit_check");
    let project = dir.join("plant");
    fb_with_a_copied_instance_db(&project);
    let store = dir.join("plant.sclb");
    import(&project, &store);
    let store_s = store.display().to_string();
    let shown = sclbench(&["edit", &store_s, "FB10", "--show"]);
    assert_eq!(shown.code, 0, "{}", shown.err);
    let fb10 = shown.out;
    assert!(fb10.contains("STAT4 : INT := 32767;"), "{fb10}");
    let file = |name: &str, text: &str| {
        let path = dir.join(name);
        fs::write(&path, text).unwrap();
        path.display().to_string()
    };
    let check = |block: &str, file: &str| {
        let ran = sclbench(&["edit", &store_s, block, "--from", file, "--check", "--json"]);
        let json: serde_json::Value = serde_json::from_str(&ran.out).expect(&ran.out);
        (ran.code, json)
    };

    let value = file("value.scl", &fb10.replace(":= 32767;", ":= 100;"));
    let (code, json) = check("FB10", &value);
    assert_eq!(code, 0, "{json}");
    assert_eq!(json["ok"], true);
    assert_eq!(json["keeps"], true);
    assert_eq!(json["lines_changed"], 2);
    assert_eq!(json["folder"], "00000001");
    // no copied block without declaration is named: nothing to generate first
    assert_eq!(json["generate_first"], serde_json::json!([]));
    assert_eq!(json["with_them"], serde_json::json!([]));

    let added = fb10.replace(
        "  STAT6 : BOOL := TRUE;\n",
        "  STAT6 : BOOL := TRUE;\n  Lead : INT;\n",
    );
    assert_ne!(added, fb10);
    let (code, json) = check("FB10", &file("added.scl", &added));
    assert_eq!(code, 1, "{json}");
    assert_eq!(json["refused"], "stale");
    assert_eq!(json["stale"][0]["block"], "FB10");
    assert_eq!(json["stale"][0]["copied"][0], "DB15");

    let cut = fb10.replace("END_FUNCTION_BLOCK", "");
    let (code, json) = check("FB10", &file("cut.scl", &cut));
    assert_eq!(code, 1, "{json}");
    assert_eq!(json["refused"], "source");
    assert!(json["reason"].as_str().unwrap().contains("END_"), "{json}");

    for block in ["FB99", "OB1"] {
        let (code, json) = check(block, &value);
        assert_eq!(code, 1, "{block}: {json}");
        assert_eq!(json["refused"], "block", "{block}: {json}");
    }

    // the generated text itself: nothing to keep, nothing refused
    let (code, json) = check("FB10", &file("same.scl", &fb10));
    assert_eq!(code, 0, "{json}");
    assert_eq!(json["keeps"], false);
    assert!(json["note"].as_str().unwrap().contains("nothing to keep"));

    // the text form, and nothing written by any of them
    let ran = sclbench(&["edit", &store_s, "FB10", "--from", &value, "--check"]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(
        ran.out.starts_with("ok\t00000001\tFB10\t2 lines changed"),
        "{}",
        ran.out
    );
    let listed = sclbench(&["edit", &store_s]);
    assert_eq!(listed.out, "no edits in force\n");

    // kept, the check of the same text says so; the stale one is FB10's edit's own
    let kept = sclbench(&[
        "edit",
        &store_s,
        "FB10",
        "--from",
        &value,
        "--note",
        "changed in STEP 7",
    ]);
    assert_eq!(kept.code, 0, "{}", kept.err);
    let (code, json) = check("FB10", &value);
    assert_eq!((code, json["keeps"].clone()), (0, false.into()), "{json}");
    let history = sclbench(&["edit", &store_s, "FB10"]);
    assert!(
        history.out.trim_end().ends_with("changed in STEP 7"),
        "{}",
        history.out
    );

    // an edit `--from` kept without a check is refused all the same: `build` refuses it
    let added = file("added.scl", &added);
    let kept = sclbench(&["edit", &store_s, "FB10", "--from", &added]);
    assert_eq!(kept.code, 0, "{}", kept.err);
    let (code, json) = check("FB10", &added);
    assert_eq!(
        (code, json["refused"].clone()),
        (1, "stale".into()),
        "{json}"
    );
    assert!(
        json["note"].as_str().unwrap().contains("in force"),
        "{json}"
    );
}

/// `edit --from` of the text already in force keeps no second edit.
#[test]
fn an_edit_from_the_same_text_again_keeps_nothing() {
    let dir = scratch("edit_same_text_again");
    let project = dir.join("plant");
    fb_with_a_copied_instance_db(&project);
    let store = dir.join("plant.sclb");
    import(&project, &store);
    let store_s = store.display().to_string();
    let shown = sclbench(&["edit", &store_s, "FB10", "--show"]);
    assert_eq!(shown.code, 0, "{}", shown.err);
    let changed = shown.out.replace(":= 32767;", ":= 100;");
    let file = dir.join("changed.scl");
    fs::write(&file, &changed).unwrap();
    let file_s = file.display().to_string();
    let first = sclbench(&[
        "edit", &store_s, "FB10", "--from", &file_s, "--note", "once",
    ]);
    assert_eq!(first.code, 0, "{}", first.err);
    assert!(first.out.contains("edit #"), "{}", first.out);
    let again = sclbench(&[
        "edit", &store_s, "FB10", "--from", &file_s, "--note", "twice",
    ]);
    assert_eq!(again.code, 0, "{}", again.err);
    assert!(again.out.contains("nothing kept"), "{}", again.out);
    assert!(
        again.out.contains("the edit in force is this text already"),
        "{}",
        again.out
    );
    let history = sclbench(&["edit", &store_s, "FB10"]);
    assert_eq!(history.code, 0, "{}", history.err);
    assert_eq!(history.out.lines().count(), 1, "{}", history.out);
}

/// `project restore` writes the kept project folder byte for byte into a
/// new folder, which then reads as the original does; a folder holding
/// files is refused.
#[test]
fn a_restored_project_is_the_one_imported() {
    let dir = scratch("project_restore");
    let project = dir.join("plant");
    fb_with_a_copied_instance_db(&project);
    let store = dir.join("plant.sclb");
    import(&project, &store);
    let out = dir.join("Plant_R");
    let (store_s, out_s) = (store.display().to_string(), out.display().to_string());
    let ran = sclbench(&["project", "restore", &store_s, &out_s, "--json"]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    let json: serde_json::Value = serde_json::from_str(&ran.out).unwrap();
    let kept = Store::open(&store).unwrap().step7_files().unwrap().unwrap();
    assert_eq!(json["files"], kept.len());
    assert_eq!(sclbench_s7p::read_tree(&out).unwrap(), kept);
    let same = sclbench(&["verify", &project.display().to_string(), &out_s]);
    assert_eq!(same.code, 0, "{}{}", same.out, same.err);

    let again = sclbench(&["project", "restore", &store_s, &out_s]);
    assert_eq!(again.code, 1);
    assert!(again.err.contains("not an empty folder"), "{}", again.err);
}

#[path = "common/take_names.rs"]
mod take_names;

/// The build copies an unchanged UDT and writes no file of it. The daemon asks
/// `edit --build DIR` for whatever block changed in STEP 7: it gets the same
/// generated source as without the folder, and an edit over it is taken.
#[test]
fn an_unchanged_udt_is_edited_through_a_build_folder_that_copies_it() {
    let dir = scratch("edit_of_an_unchanged_udt");
    let project = dir.join("plant");
    let udt = "  STRUCT \r\n   X : INT ;\r\n  END_STRUCT ;";
    write_project(
        &project,
        &[Folder {
            id: 1,
            blocks: vec![Blk::fc(1, CODE, IFACE), Blk::udt(1, udt)],
        }],
    );
    let store = dir.join("plant.sclb");
    import(&project, &store);
    let path = |name: &str| dir.join(name).display().to_string();
    let (store, base) = (store.display().to_string(), path("base"));
    let full = sclbench(&["build", &store, &base]);
    assert_eq!(full.code, 0, "{}", full.err);
    let order = fs::read_to_string(dir.join("base/00000001/order.txt")).unwrap();
    assert!(order.contains("UDT1\tcopy"), "{order}");

    let alone = sclbench(&["edit", &store, "UDT1", "--show-generated"]);
    assert_eq!(alone.code, 0, "{}", alone.err);
    let from_folder = sclbench(&["edit", &store, "UDT1", "--build", &base, "--show-generated"]);
    assert_eq!(from_folder.code, 0, "{}", from_folder.err);
    assert_eq!(from_folder.out, alone.out);

    let changed = alone.out.replace("X : INT", "X : DINT");
    assert_ne!(changed, alone.out);
    fs::write(dir.join("udt1.awl"), changed).unwrap();
    let kept = sclbench(&[
        "edit",
        &store,
        "UDT1",
        "--build",
        &base,
        "--from",
        &path("udt1.awl"),
    ]);
    assert_eq!(kept.code, 0, "{}{}", kept.out, kept.err);
    let again = sclbench(&["build", &store, &path("next")]);
    assert_eq!(again.code, 0, "{}", again.err);
    let order = fs::read_to_string(dir.join("next/00000001/order.txt")).unwrap();
    assert!(order.contains("UDT1\tudt1.awl"), "{order}");
}
