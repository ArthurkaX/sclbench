//! Synthetic CLI tests for `sclbench take-names`: a global DB taken from the
//! CPU with positional names, matched against a backup project with old names.

use crate::common::{Blk, Folder, Sub, import, sclbench, scratch, write_project};
use sclbench_db::{NewEdit, Rows, Store};
use std::fs;
use std::path::Path;

/// One global DB with one INT member: SSBPART of `STAT0 : INT`.
const IFACE: &[u8] = &[5, 0, 0, 5, 0, 0, 0, 0x11, 4, 1, 5, 4];
const VALUES: &[u8] = &[0, 0];

const OLD_TEXT: &str = "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n Old : INT ;\nEND_STRUCT ;\nBEGIN\n Old := 0;\nEND_DATA_BLOCK\n";
const TAKEN_TEXT: &str = "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n STAT0 : INT ;\nEND_STRUCT ;\nBEGIN\n STAT0 := 0;\nEND_DATA_BLOCK\n";

fn db(decl: &str) -> Blk {
    let mut b = Blk::db(1, IFACE, VALUES);
    b.subs.push(Sub::new(6, decl.as_bytes(), &[]));
    b
}

fn project(root: &Path, decl: &str) {
    write_project(
        root,
        &[Folder {
            id: 1,
            blocks: vec![db(decl)],
        }],
    );
}

fn setup(name: &str, taken: bool) -> (std::path::PathBuf, String, std::path::PathBuf) {
    let dir = scratch(name);
    let backup = dir.join("backup");
    project(&backup, OLD_TEXT);
    let project_dir = dir.join("plant");
    project(&project_dir, OLD_TEXT);
    let store = dir.join("plant.sclb");
    import(&project_dir, &store);
    if taken {
        let mut s = Store::open(Path::new(&store)).unwrap();
        s.add_edit(&NewEdit {
            folder: "00000001",
            block: "DB1",
            text: Some(TAKEN_TEXT),
            base: OLD_TEXT,
            note: "taken from the CPU (test)",
        })
        .unwrap();
    }
    let store_s = store.display().to_string();
    (dir, store_s, backup)
}

fn json(r: &crate::common::Ran) -> serde_json::Value {
    serde_json::from_str(&r.out).unwrap_or_else(|e| panic!("{e}: {}\n{}", r.out, r.err))
}

#[test]
fn list_shows_the_old_name_and_writes_nothing_until_confirmed() {
    let (dir, store, backup) = setup("take_list", true);
    let backup_spec = backup.display().to_string();
    let before = fs::read(&store).unwrap();
    let r = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--json",
    ]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let v = json(&r);
    assert_eq!(v["block"], "DB1");
    assert_eq!(v["sure"], 1);
    assert_eq!(v["unsure"], 0);
    assert_eq!(v["left"], 1);
    assert_eq!(v["members"][0]["var"], "STAT0");
    assert_eq!(v["members"][0]["old"], "Old");
    assert_eq!(v["members"][0]["sure"], true);
    assert_eq!(v["members"][0]["byte"], 0);
    assert_eq!(v["members"][0]["address"], "DBW0");
    assert_eq!(fs::read(&store).unwrap(), before, "listing wrote the .sclb");

    // --dry-run is accepted and still writes nothing.
    let dry = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--dry-run",
        "--json",
    ]);
    assert_eq!(dry.code, 0, "{}{}", dry.out, dry.err);
    assert_eq!(fs::read(&store).unwrap(), before);

    // Writing needs --expect and one of --all-sure / --take.
    let no_expect = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--all-sure",
        "--json",
    ]);
    assert_ne!(no_expect.code, 0, "{}", no_expect.out);
    assert_eq!(fs::read(&store).unwrap(), before);
    let wrong = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--all-sure",
        "--expect",
        "deadbeef",
        "--json",
    ]);
    assert_ne!(wrong.code, 0);
    let w = json(&wrong);
    assert!(
        w["reason"]
            .as_str()
            .is_some_and(|s| s.contains("the block text changed since the list: list again")),
        "{w}"
    );
    let unknown = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--take",
        "STAT9",
        "--expect",
        v["text_hash"].as_str().unwrap(),
        "--json",
    ]);
    assert_ne!(unknown.code, 0);
    assert!(
        unknown.out.contains("not in the list") || unknown.err.contains("not in the list"),
        "{}{}",
        unknown.out,
        unknown.err
    );
    assert_eq!(fs::read(&store).unwrap(), before);

    // Confirmation keeps edit #2 over edit #1.
    let hash = v["text_hash"].as_str().unwrap().to_string();
    let written = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--all-sure",
        "--expect",
        &hash,
        "--json",
    ]);
    assert_eq!(written.code, 0, "{}{}", written.out, written.err);
    let wv = json(&written);
    assert_eq!(wv["written"], true);
    assert_eq!(wv["edit"], 2);
    assert_eq!(wv["names_taken"], 1);
    assert_eq!(wv["left"], 0);
    let s = Store::open(Path::new(&store)).unwrap();
    let edits = s.edits(Some("00000001"), Rows::Of("DB1")).unwrap();
    assert_eq!(edits.len(), 2, "{edits:?}");
    assert!(edits[0].text.as_deref().unwrap().contains("STAT0")); // edit #1 stays
    let shown = sclbench(&["edit", &store, "DB1", "--show"]);
    assert_eq!(shown.code, 0, "{}", shown.err);
    assert!(shown.out.contains("Old : INT"), "{}", shown.out);
    assert!(shown.out.contains("Old := 0;"), "{}", shown.out);
    let _ = dir;
}

#[test]
fn a_missing_or_wrong_backup_is_an_empty_list_and_the_write_is_refused() {
    let (dir, store, backup) = setup("take_nobackup", true);
    let backup_spec = backup.display().to_string();
    let missing = dir.join("gone");
    let r = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &missing.display().to_string(),
        "--folder",
        "00000001",
        "--json",
    ]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let v = json(&r);
    assert_eq!(v["members"].as_array().unwrap().len(), 0);
    assert!(
        v["reason"].as_str().is_some_and(|s| s.contains("no names")),
        "{v}"
    );

    // A backup of another block number: empty list with the reason.
    let other = dir.join("other");
    write_project(
        &other,
        &[Folder {
            id: 1,
            blocks: vec![Blk::db(2, IFACE, VALUES)],
        }],
    );
    let r = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &other.display().to_string(),
        "--folder",
        "00000001",
        "--json",
    ]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let v = json(&r);
    assert_eq!(v["members"].as_array().unwrap().len(), 0);
    assert!(
        v["reason"].as_str().is_some_and(|s| s.contains("no DB1")),
        "{v}"
    );

    // Wrong kind in the backup: empty list with the reason.
    let kind = dir.join("kind");
    write_project(
        &kind,
        &[Folder {
            id: 1,
            blocks: vec![Blk::fc(1, &[0x65, 0x00], IFACE)],
        }],
    );
    let r = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &kind.display().to_string(),
        "--folder",
        "00000001",
        "--json",
    ]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert_eq!(json(&r)["members"].as_array().unwrap().len(), 0);

    // Write with no matching member is refused.
    let r = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &missing.display().to_string(),
        "--folder",
        "00000001",
        "--all-sure",
        "--expect",
        "x",
        "--json",
    ]);
    assert_ne!(r.code, 0);
    let _ = backup_spec;
}

#[test]
fn a_taken_out_member_stays_positional_and_the_left_count_falls() {
    // Two INT members: old a,b; taken STAT0,STAT1. Take only the second.
    let dir = scratch("take_partial");
    let backup = dir.join("backup");
    let project_dir = dir.join("plant");
    let iface: &[u8] = &[5, 0, 0, 7, 0, 0, 0, 0x11, 4, 2, 5, 4, 5, 4];
    let old_body = "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n First : INT ;\n Second : INT ;\nEND_STRUCT ;\nBEGIN\n First := 0;\n Second := 0;\nEND_DATA_BLOCK\n";
    let taken_body = "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n STAT0 : INT ;\n STAT1 : INT ;\nEND_STRUCT ;\nBEGIN\n STAT0 := 0;\n STAT1 := 0;\nEND_DATA_BLOCK\n";
    for root in [&backup, &project_dir] {
        write_project(
            root,
            &[Folder {
                id: 1,
                blocks: vec![{
                    let mut b = Blk::db(1, iface, &[0, 0, 0, 0]);
                    b.subs.push(Sub::new(6, old_body.as_bytes(), &[]));
                    b
                }],
            }],
        );
    }
    let store = dir.join("plant.sclb");
    import(&project_dir, &store);
    Store::open(Path::new(&store))
        .unwrap()
        .add_edit(&NewEdit {
            folder: "00000001",
            block: "DB1",
            text: Some(taken_body),
            base: old_body,
            note: "taken from the CPU (test)",
        })
        .unwrap();
    let store = store.display().to_string();
    let backup_spec = backup.display().to_string();
    let list = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--json",
    ]);
    assert_eq!(list.code, 0, "{}{}", list.out, list.err);
    let v = json(&list);
    assert_eq!(v["sure"], 2);
    assert_eq!(v["left"], 2);
    let hash = v["text_hash"].as_str().unwrap().to_string();
    let w = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--take",
        "STAT1",
        "--expect",
        &hash,
        "--json",
    ]);
    assert_eq!(w.code, 0, "{}{}", w.out, w.err);
    let wv = json(&w);
    assert_eq!(wv["names_taken"], 1);
    assert_eq!(wv["left"], 1);
    let shown = sclbench(&["edit", &store, "DB1", "--show"]);
    assert!(shown.out.contains("STAT0 : INT"), "{}", shown.out);
    assert!(shown.out.contains("Second : INT"), "{}", shown.out);
    assert!(shown.out.contains("STAT0 := 0;"), "{}", shown.out);
    assert!(shown.out.contains("Second := 0;"), "{}", shown.out);
}

#[test]
fn sync_file_is_updated_only_when_unchanged_and_a_repeat_updates_it() {
    let (dir, store, backup) = setup("take_sync", true);
    let backup_spec = backup.display().to_string();
    let sync_root = dir.join("sync");
    let sources = sync_root.join("view/P/Sources");
    fs::create_dir_all(&sources).unwrap();
    let src = sources.join("db1.scl");
    fs::write(&src, TAKEN_TEXT).unwrap();
    let src_s = src.display().to_string();
    let list = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--sync-file",
        &src_s,
        "--json",
    ]);
    assert_eq!(list.code, 0, "{}{}", list.out, list.err);
    let v = json(&list);
    let hash = v["text_hash"].as_str().unwrap().to_string();

    // User changed the sync file: nothing is written, neither edit nor file.
    let before_store = fs::read(&store).unwrap();
    fs::write(&src, "changed by the user\n").unwrap();
    let refused = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--sync-file",
        &src_s,
        "--all-sure",
        "--expect",
        &hash,
        "--json",
    ]);
    assert_ne!(refused.code, 0);
    assert_eq!(fs::read(&store).unwrap(), before_store);
    assert_eq!(fs::read_to_string(&src).unwrap(), "changed by the user\n");

    // Back to the taken text: the write stores edit #2 and rewrites the file
    // as cp1252/CRLF.
    fs::write(&src, TAKEN_TEXT).unwrap();
    let w = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--sync-file",
        &src_s,
        "--all-sure",
        "--expect",
        &hash,
        "--json",
    ]);
    assert_eq!(w.code, 0, "{}{}", w.out, w.err);
    let wv = json(&w);
    assert_eq!(wv["sync_file_updated"], true);
    let bytes = fs::read(&src).unwrap();
    assert!(bytes.windows(2).any(|w| w == b"\r\n"));
    assert!(String::from_utf8_lossy(&bytes).contains("Old : INT"));

    // A repeated M: edit #2 is in force, the file still held the old text.
    fs::write(&src, TAKEN_TEXT).unwrap();
    let list2 = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--sync-file",
        &src_s,
        "--json",
    ]);
    assert_eq!(list2.code, 0, "{}{}", list2.out, list2.err);
    let v2 = json(&list2);
    assert_eq!(v2["sync_only"], true, "{v2}");
    assert_eq!(v2["members"].as_array().unwrap().len(), 0, "{v2}");
    let hash2 = v2["text_hash"].as_str().unwrap().to_string();
    let w2 = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--sync-file",
        &src_s,
        "--expect",
        &hash2,
        "--json",
    ]);
    assert_eq!(w2.code, 0, "{}{}", w2.out, w2.err);
    assert!(String::from_utf8_lossy(&fs::read(&src).unwrap()).contains("Old : INT"));
    let edits = Store::open(Path::new(&store))
        .unwrap()
        .edits(Some("00000001"), Rows::Of("DB1"))
        .unwrap();
    assert_eq!(
        edits.len(),
        2,
        "repeat must not add another edit: {edits:?}"
    );
}

#[test]
fn callers_named_by_position_refuse_unless_allowed() {
    let (dir, store, backup) = setup("take_callers", true);
    let backup_spec = backup.display().to_string();
    // Another block's in-force edit names DB1.STAT0.
    Store::open(Path::new(&store))
        .unwrap()
        .add_edit(&NewEdit {
            folder: "00000001",
            block: "FC1",
            text: Some("FUNCTION FC1 : VOID\nBEGIN\n  DB1.STAT0 := 1;\nEND_FUNCTION\n"),
            base: "FUNCTION FC1 : VOID\nBEGIN\nEND_FUNCTION\n",
            note: "uses the positional name",
        })
        .unwrap();
    let list = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--json",
    ]);
    assert_eq!(list.code, 0, "{}{}", list.out, list.err);
    let v = json(&list);
    let hash = v["text_hash"].as_str().unwrap().to_string();
    assert_eq!(v["callers"].as_array().unwrap().len(), 1, "{v}");
    assert_eq!(v["callers"][0]["block"], "FC1");
    let refused = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--all-sure",
        "--expect",
        &hash,
        "--json",
    ]);
    assert_ne!(refused.code, 0);
    assert_eq!(
        Store::open(Path::new(&store))
            .unwrap()
            .edits(Some("00000001"), Rows::Of("DB1"))
            .unwrap()
            .len(),
        1
    );
    let allowed = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--all-sure",
        "--expect",
        &hash,
        "--allow-callers",
        "--json",
    ]);
    assert_eq!(allowed.code, 0, "{}{}", allowed.out, allowed.err);
    let av = json(&allowed);
    assert_eq!(av["callers_kept"], true);
    assert_eq!(av["callers"].as_array().unwrap().len(), 1);
    let _ = dir;
}

#[test]
fn only_global_dbs_are_accepted() {
    let dir = scratch("take_kinds");
    let project_dir = dir.join("plant");
    write_project(
        &project_dir,
        &[Folder {
            id: 1,
            blocks: vec![Blk::fc(1, &[0x65, 0x00], IFACE)],
        }],
    );
    let store = dir.join("plant.sclb");
    import(&project_dir, &store);
    let r = sclbench(&[
        "take-names",
        &store.display().to_string(),
        "FC1",
        "--backup",
        &project_dir.display().to_string(),
        "--folder",
        "00000001",
        "--json",
    ]);
    assert_ne!(r.code, 0);
    let out = format!("{}{}", r.out, r.err);
    assert!(out.contains("global DBs only"), "{out}");
}

#[test]
fn a_changed_backup_since_the_list_is_refused() {
    let (dir, store, backup) = setup("take_backup_hash", true);
    let backup_spec = backup.display().to_string();
    let list = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--json",
    ]);
    assert_eq!(list.code, 0, "{}{}", list.out, list.err);
    let hash = json(&list)["text_hash"].as_str().unwrap().to_string();
    // Rewrite the backup block with another name: the hash covered its text.
    let changed = OLD_TEXT.replace("Old", "Renamed");
    project(&backup, &changed);
    let before = fs::read(&store).unwrap();
    let w = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--all-sure",
        "--expect",
        &hash,
        "--json",
    ]);
    assert_ne!(w.code, 0, "{}", w.out);
    assert!(
        json(&w)["reason"]
            .as_str()
            .is_some_and(|s| s.contains("the block text changed since the list: list again")),
        "{}",
        w.out
    );
    assert_eq!(fs::read(&store).unwrap(), before);
    let _ = dir;
}

#[test]
fn writing_needs_a_selector_and_a_take_has_no_new_name() {
    let (dir, store, backup) = setup("take_selector", true);
    let backup_spec = backup.display().to_string();
    let list = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--json",
    ]);
    let hash = json(&list)["text_hash"].as_str().unwrap().to_string();
    let before = fs::read(&store).unwrap();
    let expect_only = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--expect",
        &hash,
        "--json",
    ]);
    assert_ne!(expect_only.code, 0, "{}", expect_only.out);
    let named = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--take",
        "STAT0=Header",
        "--expect",
        &hash,
        "--json",
    ]);
    assert_ne!(named.code, 0, "{}", named.out);
    let out = format!("{}{}", named.out, named.err);
    assert!(out.contains("not in the list"), "{out}");
    assert_eq!(fs::read(&store).unwrap(), before);
    let _ = dir;
}

#[test]
fn shifted_members_are_unsure_and_all_sure_leaves_them() {
    let dir = scratch("take_shifted");
    let backup = dir.join("backup");
    let project_dir = dir.join("plant");
    let iface: &[u8] = &[
        5, 0, 0, 13, 0, 0, 0, 0x11, 4, 5, 1, 4, 5, 4, 5, 4, 5, 4, 5, 4,
    ];
    let old_body = "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n Head : BOOL ;\n A : INT ;\n B : INT ;\n C : INT ;\nEND_STRUCT ;\nBEGIN\n Head := FALSE;\n A := 0;\n B := 0;\n C := 0;\nEND_DATA_BLOCK\n";
    let taken_body = "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n STAT0 : BOOL ;\n STAT1 : INT ;\n STAT2 : INT ;\n STAT3 : INT ;\n STAT4 : INT ;\nEND_STRUCT ;\nBEGIN\n STAT0 := FALSE;\n STAT1 := 0;\n STAT2 := 0;\n STAT3 := 0;\n STAT4 := 0;\nEND_DATA_BLOCK\n";
    for root in [&backup, &project_dir] {
        write_project(
            root,
            &[Folder {
                id: 1,
                blocks: vec![{
                    let mut b = Blk::db(1, iface, &[0; 12]);
                    b.subs.push(Sub::new(6, old_body.as_bytes(), &[]));
                    b
                }],
            }],
        );
    }
    let store = dir.join("plant.sclb");
    import(&project_dir, &store);
    Store::open(Path::new(&store))
        .unwrap()
        .add_edit(&NewEdit {
            folder: "00000001",
            block: "DB1",
            text: Some(taken_body),
            base: old_body,
            note: "taken from the CPU (test)",
        })
        .unwrap();
    let store = store.display().to_string();
    let backup_spec = backup.display().to_string();
    let list = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--json",
    ]);
    assert_eq!(list.code, 0, "{}{}", list.out, list.err);
    let v = json(&list);
    assert_eq!(v["sure"], 1, "{v}");
    assert_eq!(v["unsure"], 3, "{v}");
    let members = v["members"].as_array().unwrap();
    assert_eq!(members[0]["var"], "STAT0");
    assert_eq!(members[0]["old"], "Head");
    assert_eq!(members[0]["sure"], true);
    for (m, old) in members[1..].iter().zip(["A", "B", "C"]) {
        assert_eq!(m["old"], old);
        assert_eq!(m["sure"], false);
        assert!(m["reason"].as_str().is_some_and(|r| !r.is_empty()), "{m}");
    }
    let hash = v["text_hash"].as_str().unwrap().to_string();
    let w = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--all-sure",
        "--expect",
        &hash,
        "--json",
    ]);
    assert_eq!(w.code, 0, "{}{}", w.out, w.err);
    let wv = json(&w);
    assert_eq!(wv["names_taken"], 1);
    assert_eq!(wv["left"], 4);
    let shown = sclbench(&["edit", &store, "DB1", "--show"]);
    assert!(shown.out.contains("Head : BOOL"), "{}", shown.out);
    assert!(shown.out.contains("STAT1 : INT"), "{}", shown.out);
    let _ = dir;
}

#[test]
fn instance_dbs_udt_dbs_and_code_blocks_are_refused_with_reasons() {
    let dir = scratch("take_kinds_more");
    let project_dir = dir.join("plant");
    let fb_iface = [0x0a, 5, 0, 7, 0, 0, 0, 0x11, 4, 2, 5, 4, 5, 4];
    let udt_iface = [0x0c, 0x16, 0, 7, 0, 0, 0, 0x11, 4, 2, 5, 4, 5, 4];
    write_project(
        &project_dir,
        &[Folder {
            id: 1,
            blocks: vec![
                Blk::db(10, &fb_iface, &[0, 0, 0, 0]),
                Blk::db(11, &udt_iface, &[0, 0, 0, 0]),
                Blk {
                    typ: 14,
                    number: 12,
                    subs: vec![Sub::new(14, &[0; 8], &fb_iface)],
                },
                Blk {
                    typ: 8,
                    number: 13,
                    subs: vec![Sub::new(8, &[0; 8], &[])],
                },
                Blk {
                    typ: 0,
                    number: 14,
                    subs: vec![Sub::new(
                        1,
                        b"TYPE UDT 14\nVERSION : 0.1\nSTRUCT\n A : INT ;\nEND_STRUCT ;\nEND_TYPE\n",
                        &[],
                    )],
                },
            ],
        }],
    );
    let store = dir.join("plant.sclb");
    import(&project_dir, &store);
    let backup = dir.join("backup");
    project(&backup, OLD_TEXT);
    for (block, wanted) in [
        ("DB10", "instance DB of FB5"),
        ("DB11", "DB of UDT22"),
        ("FB12", "FB"),
        ("OB13", "OB"),
        ("UDT14", "UDT"),
    ] {
        let r = sclbench(&[
            "take-names",
            &store.display().to_string(),
            block,
            "--backup",
            &backup.display().to_string(),
            "--folder",
            "00000001",
            "--json",
        ]);
        assert_ne!(r.code, 0, "{block}: {}{}", r.out, r.err);
        let out = format!("{}{}", r.out, r.err);
        assert!(out.contains("global DBs only"), "{block}: {out}");
        assert!(out.contains(wanted), "{block}: {out}");
    }
    let _ = dir;
}

#[test]
fn a_backup_with_several_folders_uses_the_blocks_folder() {
    let dir = scratch("take_two_folders");
    let backup = dir.join("backup");
    let other_decl = OLD_TEXT.replace("Old", "Other");
    write_project(
        &backup,
        &[
            Folder {
                id: 1,
                blocks: vec![db(OLD_TEXT)],
            },
            Folder {
                id: 2,
                blocks: vec![db(&other_decl)],
            },
        ],
    );
    let project_dir = dir.join("plant");
    project(&project_dir, OLD_TEXT);
    let store = dir.join("plant.sclb");
    import(&project_dir, &store);
    Store::open(Path::new(&store))
        .unwrap()
        .add_edit(&NewEdit {
            folder: "00000001",
            block: "DB1",
            text: Some(TAKEN_TEXT),
            base: OLD_TEXT,
            note: "taken from the CPU (test)",
        })
        .unwrap();
    let store = store.display().to_string();
    let backup_spec = backup.display().to_string();
    let r = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--json",
    ]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let v = json(&r);
    assert_eq!(v["members"][0]["old"], "Old", "{v}");
    // An explicit PATH:FOLDER stays as it is.
    let explicit = format!("{backup_spec}:00000002");
    let r2 = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &explicit,
        "--folder",
        "00000001",
        "--json",
    ]);
    assert_eq!(r2.code, 0, "{}{}", r2.out, r2.err);
    assert_eq!(json(&r2)["members"][0]["old"], "Other", "{}", r2.out);
    let _ = dir;
}

#[test]
fn going_back_to_the_positional_edit_refuses_to_overwrite_the_named_file() {
    let (dir, store, backup) = setup("take_back", true);
    let backup_spec = backup.display().to_string();
    let list = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--json",
    ]);
    let hash = json(&list)["text_hash"].as_str().unwrap().to_string();
    let w = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--all-sure",
        "--expect",
        &hash,
        "--json",
    ]);
    assert_eq!(w.code, 0, "{}{}", w.out, w.err);
    let s = Store::open(Path::new(&store)).unwrap();
    let edits = s.edits(Some("00000001"), Rows::Of("DB1")).unwrap();
    let named = edits.last().unwrap().text.clone().unwrap();
    drop(s);
    // Go back to the positional text as a newer edit.
    Store::open(Path::new(&store))
        .unwrap()
        .add_edit(&NewEdit {
            folder: "00000001",
            block: "DB1",
            text: Some(TAKEN_TEXT),
            base: OLD_TEXT,
            note: "went back to the positional text",
        })
        .unwrap();
    let sync_root = dir.join("sync");
    let sources = sync_root.join("view/P/Sources");
    fs::create_dir_all(&sources).unwrap();
    let src = sources.join("db1.scl");
    fs::write(&src, &named).unwrap();
    let src_s = src.display().to_string();
    let list = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--sync-file",
        &src_s,
        "--json",
    ]);
    assert_eq!(list.code, 0, "{}{}", list.out, list.err);
    let v = json(&list);
    assert_eq!(v["sync_only"], false, "{v}");
    assert!(
        v["sync_file_error"]
            .as_str()
            .is_some_and(|s| s.contains("edit #2")),
        "{v}"
    );
    let hash = v["text_hash"].as_str().unwrap().to_string();
    let before = fs::read(&store).unwrap();
    let refused = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--sync-file",
        &src_s,
        "--all-sure",
        "--expect",
        &hash,
        "--json",
    ]);
    assert_ne!(refused.code, 0, "{}", refused.out);
    let rv = json(&refused);
    assert!(
        rv["reason"]
            .as_str()
            .is_some_and(|s| s.contains("edit #2") && s.contains("does not hold")),
        "{rv}"
    );
    assert_eq!(fs::read_to_string(&src).unwrap(), named);
    assert_eq!(fs::read(&store).unwrap(), before);
    let _ = dir;
}

#[test]
fn a_take_names_edit_with_a_changed_type_is_not_a_names_only_previous() {
    let (dir, store, backup) = setup("take_badprev", true);
    let backup_spec = backup.display().to_string();
    // The newer edit claims take-names in its note but changes the type.
    let bad = "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n Old : DINT ;\nEND_STRUCT ;\nBEGIN\n Old := 0;\nEND_DATA_BLOCK\n";
    Store::open(Path::new(&store))
        .unwrap()
        .add_edit(&NewEdit {
            folder: "00000001",
            block: "DB1",
            text: Some(bad),
            base: OLD_TEXT,
            note: "take names from backup folder 00000001",
        })
        .unwrap();
    let sync_root = dir.join("sync");
    let sources = sync_root.join("view/P/Sources");
    fs::create_dir_all(&sources).unwrap();
    let src = sources.join("db1.scl");
    fs::write(&src, TAKEN_TEXT).unwrap();
    let src_s = src.display().to_string();
    let list = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--sync-file",
        &src_s,
        "--json",
    ]);
    assert_eq!(list.code, 0, "{}{}", list.out, list.err);
    let v = json(&list);
    assert_eq!(v["sync_only"], false, "{v}");
    let why = v["sync_file_error"].as_str().unwrap_or("");
    assert!(why.contains("not proved"), "{v}");
    let hash = v["text_hash"].as_str().unwrap().to_string();
    let before = fs::read(&store).unwrap();
    let r = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--sync-file",
        &src_s,
        "--all-sure",
        "--expect",
        &hash,
        "--json",
    ]);
    assert_ne!(r.code, 0, "{}", r.out);
    assert_eq!(fs::read(&store).unwrap(), before);
    assert_eq!(fs::read_to_string(&src).unwrap(), TAKEN_TEXT);
    let _ = dir;
}

#[test]
fn a_sync_file_holding_several_blocks_gets_only_this_blocks_piece_replaced() {
    let (dir, store, backup) = setup("take_multiblock", true);
    let backup_spec = backup.display().to_string();
    let sync_root = dir.join("sync");
    let sources = sync_root.join("view/P/Sources");
    fs::create_dir_all(&sources).unwrap();
    let src = sources.join("batch.scl");
    let two = format!(
        "{TAKEN_TEXT}\nDATA_BLOCK DB 2\nVERSION : 0.1\nSTRUCT\n Other : INT ;\nEND_STRUCT ;\nBEGIN\n Other := 0;\nEND_DATA_BLOCK\n"
    );
    fs::write(&src, &two).unwrap();
    let src_s = src.display().to_string();
    let list = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--sync-file",
        &src_s,
        "--json",
    ]);
    assert_eq!(list.code, 0, "{}{}", list.out, list.err);
    let v = json(&list);
    assert_eq!(v["sync_only"], false, "{v}");
    assert!(v["sync_file_error"].is_null(), "{v}");
    let hash = v["text_hash"].as_str().unwrap().to_string();
    let before = fs::read(&store).unwrap();
    let written = sclbench(&[
        "take-names",
        &store,
        "DB1",
        "--backup",
        &backup_spec,
        "--folder",
        "00000001",
        "--sync-file",
        &src_s,
        "--all-sure",
        "--expect",
        &hash,
        "--json",
    ]);
    assert_eq!(written.code, 0, "{}{}", written.out, written.err);
    let wv = json(&written);
    assert_eq!(wv["sync_file_updated"], true, "{wv}");
    assert_ne!(fs::read(&store).unwrap(), before);
    let text = fs::read_to_string(&src).unwrap();
    assert!(text.contains("Old : INT"), "{text}");
    assert!(!text.contains("STAT0 : INT"), "{text}");
    assert!(text.contains("DATA_BLOCK DB 2"), "{text}");
    assert!(text.contains("Other : INT"), "{text}");
    assert!(text.contains("END_DATA_BLOCK"), "{text}");
    let _ = dir;
}

/// A DB whose taken CPU layout differs from the project's original layout, with a
/// copied OB reading it by address. The taken text's edit makes that OB stale against
/// the generated layout; take-names keeps the taken layout (only names change), so
/// STEP 7's current text is what it holds and the write must pass. `edit --check
/// --over CURRENT` says `already_stale` for the same layout and refuses any other
/// CURRENT, unreadable or of another block, never a pass.
#[test]
fn a_taken_layout_keeps_copied_blocks_already_stale_and_check_over_accepts_it() {
    let dir = scratch("take_over_layout");
    let backup = dir.join("backup");
    let project_dir = dir.join("plant");
    let orig_iface: &[u8] = &[5, 0, 0, 7, 0, 0, 0, 0x11, 4, 2, 5, 4, 5, 4];
    let taken_iface: &[u8] = &[5, 0, 0, 7, 0, 0, 0, 0x11, 4, 2, 7, 4, 5, 4];
    let orig_text = "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n OrigA : INT ;\n OrigB : INT ;\nEND_STRUCT ;\nBEGIN\n OrigA := 0;\n OrigB := 0;\nEND_DATA_BLOCK\n";
    let old_text = "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n OldA : DINT ;\n OldB : INT ;\nEND_STRUCT ;\nBEGIN\n OldA := 0;\n OldB := 0;\nEND_DATA_BLOCK\n";
    let taken_text = "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n STAT0 : DINT ;\n STAT1 : INT ;\nEND_STRUCT ;\nBEGIN\n STAT0 := 0;\n STAT1 := 0;\nEND_DATA_BLOCK\n";
    write_project(
        &backup,
        &[Folder {
            id: 1,
            blocks: vec![{
                let mut b = Blk::db(1, taken_iface, &[0; 6]);
                b.subs.push(Sub::new(6, old_text.as_bytes(), &[]));
                b
            }],
        }],
    );
    write_project(
        &project_dir,
        &[Folder {
            id: 1,
            blocks: vec![
                {
                    let mut b = Blk::db(1, orig_iface, &[0; 4]);
                    b.subs.push(Sub::new(6, orig_text.as_bytes(), &[]));
                    b
                },
                // copied OB1: OPN DB 1; L DBW 0; BE
                Blk {
                    typ: 8,
                    number: 1,
                    subs: vec![Sub::new(
                        8,
                        &[0xfb, 0x78, 0x00, 0x01, 0x7e, 0x42, 0x00, 0x00, 0x65, 0x00],
                        &[],
                    )],
                },
            ],
        }],
    );
    let store = dir.join("plant.sclb");
    import(&project_dir, &store);
    Store::open(Path::new(&store))
        .unwrap()
        .add_edit(&NewEdit {
            folder: "00000001",
            block: "DB1",
            text: Some(taken_text),
            base: orig_text,
            note: "taken from the CPU (test)",
        })
        .unwrap();
    let store_s = store.display().to_string();
    let backup_s = backup.display().to_string();
    let list = sclbench(&[
        "take-names",
        &store_s,
        "DB1",
        "--backup",
        &backup_s,
        "--folder",
        "00000001",
        "--json",
    ]);
    assert_eq!(list.code, 0, "{}{}", list.out, list.err);
    let v = json(&list);
    assert_eq!(v["sure"], 2, "{v}");
    assert_eq!(v["left"], 2, "{v}");
    let hash = v["text_hash"].as_str().unwrap().to_string();
    let written = sclbench(&[
        "take-names",
        &store_s,
        "DB1",
        "--backup",
        &backup_s,
        "--folder",
        "00000001",
        "--all-sure",
        "--expect",
        &hash,
        "--json",
    ]);
    assert_eq!(written.code, 0, "{}{}", written.out, written.err);
    assert_eq!(
        Store::open(Path::new(&store))
            .unwrap()
            .edits(Some("00000001"), Rows::Of("DB1"))
            .unwrap()
            .len(),
        2
    );
    let shown = sclbench(&["edit", &store_s, "DB1", "--show"]);
    assert_eq!(shown.code, 0, "{}", shown.err);
    assert!(shown.out.contains("OldA : DINT"), "{}", shown.out);
    assert!(shown.out.contains("OldB : INT"), "{}", shown.out);

    let file = |name: &str, text: &str| {
        let path = dir.join(name);
        fs::write(&path, text).unwrap();
        path.display().to_string()
    };
    let named = file("named.awl", &shown.out);
    let current = file("current.awl", taken_text);
    let wrong_block = file(
        "other.awl",
        &taken_text.replace("DATA_BLOCK DB 1", "DATA_BLOCK DB 2"),
    );
    let changed_layout = file("orig.awl", orig_text);
    let check_from = |from: &str, over: &str| {
        let ran = sclbench(&[
            "edit", &store_s, "DB1", "--from", from, "--over", over, "--check", "--json",
        ]);
        let json: serde_json::Value = serde_json::from_str(&ran.out).expect(&ran.out);
        (ran.code, json)
    };
    let check = |over: &str| check_from(&named, over);
    let without = sclbench(&[
        "edit", &store_s, "DB1", "--from", &named, "--check", "--json",
    ]);
    assert_eq!(without.code, 1, "{}", without.out);
    let wj: serde_json::Value = serde_json::from_str(&without.out).unwrap();
    assert_eq!(wj["refused"], "stale", "{wj}");
    assert_eq!(wj["stale"][0]["block"], "DB1", "{wj}");
    assert!(
        wj["stale"][0]["copied"][0]
            .as_str()
            .unwrap()
            .starts_with("OB1"),
        "{wj}"
    );

    let (code, json) = check(&current);
    assert_eq!(code, 0, "{json}");
    assert_eq!(json["ok"], true, "{json}");
    assert_eq!(json["refused"], serde_json::Value::Null, "{json}");
    assert_eq!(json["stale"], serde_json::json!([]), "{json}");
    assert_eq!(json["already_stale"][0]["block"], "DB1", "{json}");
    assert!(
        json["already_stale"][0]["copied"][0]
            .as_str()
            .unwrap()
            .starts_with("OB1"),
        "{json}"
    );
    let text = sclbench(&[
        "edit", &store_s, "DB1", "--from", &named, "--over", &current, "--check",
    ]);
    assert_eq!(text.code, 0, "{}{}", text.out, text.err);
    assert!(text.out.contains("already_stale"), "{}", text.out);

    // An initial value of a taken DB moves nothing: same layout, passes.
    let initial = file(
        "initial.awl",
        &shown.out.replace("OldA := 0;", "OldA := 7;"),
    );
    let (code, json) = check_from(&initial, &current);
    assert_eq!(code, 0, "{json}");
    assert_eq!(json["ok"], true, "{json}");
    assert_eq!(json["already_stale"][0]["block"], "DB1", "{json}");

    // A member moved further on after the take differs from CURRENT: refused
    // as today, not hidden by the block or the same against text.
    let moved = file(
        "moved.awl",
        &taken_text.replace(" STAT1 : INT ;", " Extra : INT ;\n STAT1 : INT ;"),
    );
    for over in [&current, &named] {
        let (code, json) = check_from(&moved, over);
        assert_eq!(code, 1, "{json}");
        assert_eq!(json["ok"], false, "{json}");
        assert_eq!(json["refused"], "stale", "{json}");
        assert_eq!(json["already_stale"], serde_json::json!([]), "{json}");
        assert_eq!(json["stale"][0]["block"], "DB1", "{json}");
    }

    for (over, why) in [
        (&changed_layout, "layout"),
        (&wrong_block, "block"),
        (&dir.join("gone.awl").display().to_string(), "missing"),
    ] {
        let (code, json) = check(over);
        assert_eq!(code, 1, "{why}: {json}");
        assert_eq!(json["ok"], false, "{why}: {json}");
        assert_eq!(json["refused"], "stale", "{why}: {json}");
        assert_eq!(
            json["already_stale"],
            serde_json::json!([]),
            "{why}: {json}"
        );
    }
}
