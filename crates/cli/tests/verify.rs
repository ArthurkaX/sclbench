//! `sclbench verify` on a synthetic project of two FCs and a copy with one
//! byte of an FC's code changed.

mod common;

use common::{Blk, Folder, write_project};
use sclbench_s7p::SubblockKind;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// FC8's code: `A I 0.0` then `BE`, not the bytes of FC7's.
const OTHER_CODE: &[u8] = &[0xc0, 0x00, 0x65, 0x00];

fn two_fcs(root: &Path) {
    write_project(
        root,
        &[Folder {
            id: 1,
            blocks: vec![Blk::fc(7, common::CODE, &[]), Blk::fc(8, OTHER_CODE, &[])],
        }],
    );
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        match entry.file_type().unwrap().is_dir() {
            true => copy(&entry.path(), &target),
            false => {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }
}

fn verify(orig: &Path, new: &Path) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_sclbench"))
        .arg("verify")
        .args([orig, new])
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
    )
}

#[test]
fn a_changed_code_byte_is_found() {
    let dir = common::scratch("verify-two-fcs");
    let orig: PathBuf = dir.join("orig");
    two_fcs(&orig);
    let (code, text) = verify(&orig, &orig);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        (code, lines[lines.len() - 2]),
        (0, "code equal 2/2, data equal 0/0, missing 0, extra 0")
    );
    // the rebuilt project's time stamp conflicts come last, told and not judged
    assert!(
        lines[lines.len() - 1].starts_with("stamps of the rebuilt project: time stamp conflicts "),
        "{text}"
    );

    // FC8's code bytes, found in the memo file and changed in a copy
    let new = dir.join("new");
    copy(&orig, &new);
    let memo = new.join("ombstx/offline/00000001/SUBBLK.DBT");
    let project = sclbench_s7p::Project::open(&orig).unwrap();
    let blocks = project.blocks(None).unwrap();
    let fc = blocks.iter().find(|b| b.number == 8).unwrap();
    let wanted = &fc
        .subblocks
        .iter()
        .find(|s| s.kind == SubblockKind::FcCode)
        .unwrap()
        .code;
    let mut bytes = fs::read(&memo).unwrap();
    let at = bytes
        .windows(wanted.len())
        .position(|w| w == wanted.as_slice())
        .unwrap();
    bytes[at + wanted.len() - 1] ^= 1;
    fs::write(&memo, bytes).unwrap();

    let (code, text) = verify(&orig, &new);
    assert_eq!(code, 1);
    assert!(text.contains("FC7\tequal\n"), "{text}");
    assert!(text.contains("FC8\tdiffers MC5CODE\n"), "{text}");
    assert!(
        text.contains("\ncode equal 1/2, data equal 0/0, missing 0, extra 0\nstamps of "),
        "{text}"
    );
}

/// A block whose source failed in the import was put back from the
/// original: byte equal is not equal, it is `restored after a failed
/// compile`, and `verify`, its recorded run and `runs` all say so.
#[test]
fn a_block_restored_after_a_failed_compile_is_not_equal() {
    let dir = common::scratch("verify-restored");
    let (orig, new) = (dir.join("orig"), dir.join("new"));
    two_fcs(&orig);
    copy(&orig, &new);
    let store = dir.join("plant.sclb");
    common::import(&orig, &store);
    let summary = dir.join("import.json");
    fs::write(
        &summary,
        r#"{"kind":"import","compiled":1,"failed":1,"kept":0,"blocks":[
            {"item":"FC7","outcome":"failed","note":"syntax error at line 3"},
            {"item":"FC8","outcome":"compiled"}
        ]}"#,
    )
    .unwrap();
    let (o, n, s) = (
        orig.display().to_string(),
        new.display().to_string(),
        store.display().to_string(),
    );

    // beside the imported project: FC7 is not equal, FC8 is
    let run = common::sclbench(&["verify", &o, &n, "--record", &s]);
    assert_eq!(run.code, 1, "{}{}", run.out, run.err);
    assert!(
        run.out.contains("FC7\trestored after a failed compile\n"),
        "{}",
        run.out
    );
    assert!(run.out.contains("FC8\tequal\n"), "{}", run.out);
    assert!(
        run.out.contains(
            "\ncode equal 1/2, data equal 0/0, missing 0, extra 0, restored after a failed compile 1\n"
        ),
        "{}",
        run.out
    );

    // JSON: an own class, not differs, not equal
    let json = common::sclbench(&["verify", &o, &n, "--json"]);
    assert_eq!(json.code, 1, "{}{}", json.out, json.err);
    let value: serde_json::Value = serde_json::from_str(&json.out).unwrap();
    assert_eq!(value["passes"], false);
    assert_eq!(value["summary"]["code_equal"], 1);
    assert_eq!(value["summary"]["restored"], 1);
    let blocks = value["blocks"].as_array().unwrap();
    let fc7 = blocks.iter().find(|b| b["block"] == "FC7").unwrap();
    assert_eq!(fc7["status"], "restored after a failed compile");
    assert_eq!(fc7["differs"], serde_json::json!([]));
    assert_eq!(fc7["notes"], serde_json::json!(["syntax error at line 3"]));
    let fc8 = blocks.iter().find(|b| b["block"] == "FC8").unwrap();
    assert_eq!(fc8["status"], "equal");

    // it did not change either: expecting it to change fails
    let expected = common::sclbench(&["verify", &o, &n, "--expect-changed", "FC7"]);
    assert_eq!(expected.code, 1, "{}{}", expected.out, expected.err);
    assert!(
        expected
            .out
            .contains("FC7\trestored after a failed compile, expected to change\n"),
        "{}",
        expected.out
    );

    // an explicit summary, and first without it: nothing marks the block
    fs::rename(&summary, dir.join("summary.json")).unwrap();
    let plain = common::sclbench(&["verify", &o, &n]);
    assert_eq!(plain.code, 0, "{}{}", plain.out, plain.err);
    assert!(plain.out.contains("FC7\tequal\n"), "{}", plain.out);
    let explicit = common::sclbench(&[
        "verify",
        &o,
        &n,
        "--import-result",
        &dir.join("summary.json").display().to_string(),
    ]);
    assert_eq!(explicit.code, 1, "{}{}", explicit.out, explicit.err);
    assert!(
        explicit
            .out
            .contains("FC7\trestored after a failed compile\n"),
        "{}",
        explicit.out
    );

    // the mark `vm import` leaves in the fetched copy
    fs::create_dir_all(new.join(".sclbench")).unwrap();
    fs::copy(dir.join("summary.json"), new.join(".sclbench/import.json")).unwrap();
    let marked = common::sclbench(&["verify", &o, &n]);
    assert_eq!(marked.code, 1, "{}{}", marked.out, marked.err);
    assert!(
        marked
            .out
            .contains("FC7\trestored after a failed compile\n"),
        "{}",
        marked.out
    );

    // the recorded run and its items say the same
    let runs = common::sclbench(&["runs", &s, "--json"]);
    assert_eq!(runs.code, 0, "{}{}", runs.out, runs.err);
    let list: serde_json::Value = serde_json::from_str(&runs.out).unwrap();
    let verify_run = list
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["kind"] == "verify")
        .unwrap();
    assert_eq!(verify_run["verdict"], "differs");
    assert!(
        verify_run["summary"]
            .as_str()
            .unwrap()
            .contains("restored after a failed compile 1"),
        "{verify_run}"
    );
    let id = verify_run["id"].as_i64().unwrap().to_string();
    let items = common::sclbench(&["runs", &s, "--items", &id, "--json"]);
    assert_eq!(items.code, 0, "{}{}", items.out, items.err);
    let items: serde_json::Value = serde_json::from_str(&items.out).unwrap();
    let fc7 = items["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["item"] == "FC7")
        .unwrap();
    assert_eq!(fc7["outcome"], "restored after a failed compile");
    assert_eq!(fc7["note"], "syntax error at line 3");
    let fc8 = items["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["item"] == "FC8")
        .unwrap();
    assert_eq!(fc8["outcome"], "equal");
}

/// An instance DB's ANY runtime bytes look equal in decoded values when the
/// decoder prints nothing for both, while the raw bytes differ; the report
/// classifies it in text and JSON apart from a real value, and both still
/// differ.
#[test]
fn value_differences_are_classified_in_text_and_json() {
    let dir = common::scratch("verify-value-classes");
    let orig = dir.join("orig");
    let new = dir.join("new");
    let any_iface = [0x0a, 1, 0, 4, 0, 0, 0, 0x16, 3, 0x16, 3];
    let ptr = [0x10, 0x17, 0, 1, 0, 0, 0, 0, 0, 0x8f];
    let literal = [0x10, 0x02, 0, 1, 0, 0, 0x83, 0, 0, 0];
    let mut uploaded = [0u8; 20];
    uploaded[..10].copy_from_slice(&ptr);
    uploaded[10..].copy_from_slice(&literal);
    let mut rebuilt = [0u8; 20];
    rebuilt[10..].copy_from_slice(&literal);
    let int_iface = [0x05, 2, 0, 2, 0, 0, 0, 0x11, 4];
    write_project(
        &orig,
        &[Folder {
            id: 1,
            blocks: vec![
                Blk::db(1, &any_iface, &uploaded),
                Blk::db(2, &int_iface, &[0, 1]),
            ],
        }],
    );
    write_project(
        &new,
        &[Folder {
            id: 1,
            blocks: vec![
                Blk::db(1, &any_iface, &rebuilt),
                Blk::db(2, &int_iface, &[0, 2]),
            ],
        }],
    );
    let (o, n) = (orig.display().to_string(), new.display().to_string());
    let run = common::sclbench(&["verify", &o, &n]);
    assert_eq!(run.code, 1, "{}{}", run.out, run.err);
    assert!(
        run.out.contains(
            "DB1\tdiffers VALUES (ANY runtime pointer in an instance DB (IO0; no source literal gives its runtime bytes))\n"
        ),
        "{}",
        run.out
    );
    assert!(
        run.out.contains("DB2\tdiffers VALUES (real value)\n"),
        "{}",
        run.out
    );

    let json = common::sclbench(&["verify", &o, &n, "--json"]);
    assert_eq!(json.code, 1, "{}{}", json.out, json.err);
    let value: serde_json::Value = serde_json::from_str(&json.out).unwrap();
    assert_eq!(value["passes"], false);
    let blocks = value["blocks"].as_array().unwrap();
    let db1 = blocks.iter().find(|b| b["block"] == "DB1").unwrap();
    assert_eq!(db1["differs"], serde_json::json!(["VALUES"]));
    assert_eq!(
        db1["notes"],
        serde_json::json!([
            "ANY runtime pointer in an instance DB (IO0; no source literal gives its runtime bytes)"
        ])
    );
    let db2 = blocks.iter().find(|b| b["block"] == "DB2").unwrap();
    assert_eq!(db2["differs"], serde_json::json!(["VALUES"]));
    assert_eq!(db2["notes"], serde_json::json!(["real value"]));
}

const UDT_TEXT: &str = "STRUCT\n x : INT;\nEND_STRUCT";

fn upload_pair(root: &Path, orig_blocks: Vec<Blk>, new_blocks: Vec<Blk>) {
    write_project(
        &root.join("orig"),
        &[Folder {
            id: 1,
            blocks: orig_blocks,
        }],
    );
    write_project(
        &root.join("new"),
        &[Folder {
            id: 1,
            blocks: new_blocks,
        }],
    );
}

/// `--original-upload`: the rebuild's own UDTs are listed apart instead of
/// counted as extra, recorded as their own outcome, and leaving the flag
/// out keeps text, JSON and the ledger as before.
#[test]
fn original_upload_lists_rebuild_only_udts_and_records_them() {
    let dir = common::scratch("verify-original-upload");
    upload_pair(
        &dir,
        vec![Blk::fc(7, common::CODE, &[])],
        vec![
            Blk::fc(7, common::CODE, &[]),
            Blk::udt(10, UDT_TEXT),
            Blk::udt(2, UDT_TEXT),
        ],
    );
    let (o, n) = (
        dir.join("orig").display().to_string(),
        dir.join("new").display().to_string(),
    );

    // Without the flag: unchanged classes and JSON shape.
    let plain = common::sclbench(&["verify", &o, &n]);
    assert_eq!(plain.code, 1, "{}{}", plain.out, plain.err);
    assert!(plain.out.contains("UDT2\textra\n"), "{}", plain.out);
    assert!(plain.out.contains("UDT10\textra\n"), "{}", plain.out);
    assert!(!plain.out.contains("rebuild only"), "{}", plain.out);
    assert!(
        plain
            .out
            .contains("\ncode equal 1/1, data equal 0/0, missing 0, extra 2\nstamps of "),
        "{}",
        plain.out
    );
    let plain_json = common::sclbench(&["verify", &o, &n, "--json"]);
    assert_eq!(plain_json.code, 1, "{}{}", plain_json.out, plain_json.err);
    let value: serde_json::Value = serde_json::from_str(&plain_json.out).unwrap();
    assert_eq!(value["passes"], false);
    assert_eq!(value["summary"]["extra"], 2);
    assert!(value.get("rebuild_only_udts").is_none());
    assert!(value["summary"].get("rebuild_only_udts").is_none());
    assert_eq!(value["summary"].as_object().unwrap().len(), 8);
    assert_eq!(value["blocks"].as_array().unwrap().len(), 3);

    // With the flag: listed apart, extra 0, passes.
    let store = dir.join("plant.sclb");
    common::import(&dir.join("orig"), &store);
    let s = store.display().to_string();
    let run = common::sclbench(&["verify", &o, &n, "--original-upload", "--record", &s]);
    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(run.out.contains("FC7\tequal\n"), "{}", run.out);
    assert!(
        run.out.contains("UDT2  rebuild only (original upload)\n"),
        "{}",
        run.out
    );
    assert!(
        run.out.contains("UDT10  rebuild only (original upload)\n"),
        "{}",
        run.out
    );
    assert!(!run.out.contains("UDT2\textra"), "{}", run.out);
    assert!(
        run.out.contains(
            "\ncode equal 1/1, data equal 0/0, missing 0, extra 0, rebuild-only UDTs 2\nstamps of "
        ),
        "{}",
        run.out
    );

    let json = common::sclbench(&["verify", &o, &n, "--original-upload", "--json"]);
    assert_eq!(json.code, 0, "{}{}", json.out, json.err);
    let value: serde_json::Value = serde_json::from_str(&json.out).unwrap();
    assert_eq!(value["passes"], true);
    assert_eq!(
        value["rebuild_only_udts"],
        serde_json::json!(["UDT2", "UDT10"])
    );
    assert_eq!(value["summary"]["rebuild_only_udts"], 2);
    assert_eq!(value["summary"]["extra"], 0);
    assert_eq!(value["summary"]["data_total"], 0);
    let blocks = value["blocks"].as_array().unwrap();
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0]["block"], "FC7");
    assert_eq!(blocks[0]["status"], "equal");

    // The recorded run: args, summary, and the UDT items with their own outcome.
    let runs = common::sclbench(&["runs", &s, "--json"]);
    assert_eq!(runs.code, 0, "{}{}", runs.out, runs.err);
    let list: serde_json::Value = serde_json::from_str(&runs.out).unwrap();
    let verify_run = list
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["kind"] == "verify")
        .unwrap();
    assert_eq!(verify_run["verdict"], "ok", "{verify_run}");
    assert!(
        verify_run["args"]
            .as_str()
            .unwrap()
            .contains("original-upload=true"),
        "{verify_run}"
    );
    assert!(
        verify_run["summary"]
            .as_str()
            .unwrap()
            .ends_with("extra 0, rebuild-only UDTs 2"),
        "{verify_run}"
    );
    let id = verify_run["id"].as_i64().unwrap().to_string();
    let items = common::sclbench(&["runs", &s, "--items", &id, "--json"]);
    assert_eq!(items.code, 0, "{}{}", items.out, items.err);
    let items: serde_json::Value = serde_json::from_str(&items.out).unwrap();
    let udt2 = items["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["item"] == "UDT2")
        .unwrap();
    assert_eq!(udt2["outcome"], "rebuild_only_udt");
    assert_eq!(udt2["note"], "rebuild only (original upload)");
    let fc7 = items["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["item"] == "FC7")
        .unwrap();
    assert_eq!(fc7["outcome"], "equal");
    let text_items = common::sclbench(&["runs", &s, "--items", &id]);
    assert_eq!(text_items.code, 0, "{}{}", text_items.out, text_items.err);
    assert!(
        text_items
            .out
            .contains("UDT2\trebuild_only_udt\trebuild only (original upload)\n"),
        "{}",
        text_items.out
    );
}

/// Every other difference keeps the upload mode at exit 1: an extra DB, a
/// missing FB, a changed DB value, a restored FC and a UDT the import
/// failed. The rebuild-only UDTs around them are still only listed.
#[test]
fn original_upload_keeps_all_other_differences_as_errors() {
    let int_iface = [0x05, 2, 0, 2, 0, 0, 0, 0x11, 4];
    let fb = || Blk {
        typ: 14,
        number: 1,
        subs: vec![common::Sub::new(14, common::CODE, &[])],
    };
    type Case = (
        &'static str,
        Vec<Blk>,
        Vec<Blk>,
        Option<&'static str>,
        &'static str,
    );
    let cases: Vec<Case> = vec![
        (
            "extra-db",
            vec![Blk::fc(7, common::CODE, &[])],
            vec![
                Blk::fc(7, common::CODE, &[]),
                Blk::udt(2, UDT_TEXT),
                Blk::db(1, &int_iface, &[0, 1]),
            ],
            None,
            "DB1\textra\n",
        ),
        (
            "missing-fb",
            vec![Blk::fc(7, common::CODE, &[]), fb()],
            vec![Blk::fc(7, common::CODE, &[]), Blk::udt(2, UDT_TEXT)],
            None,
            "FB1\tmissing\n",
        ),
        (
            "changed-db-value",
            vec![
                Blk::fc(7, common::CODE, &[]),
                Blk::db(1, &int_iface, &[0, 1]),
            ],
            vec![
                Blk::fc(7, common::CODE, &[]),
                Blk::db(1, &int_iface, &[0, 2]),
                Blk::udt(2, UDT_TEXT),
            ],
            None,
            "DB1\tdiffers VALUES (real value)\n",
        ),
        (
            "restored-fc",
            vec![Blk::fc(7, common::CODE, &[])],
            vec![Blk::fc(7, common::CODE, &[]), Blk::udt(2, UDT_TEXT)],
            Some(
                r#"{"kind":"import","blocks":[{"item":"FC7","outcome":"failed","note":"syntax error"}]}"#,
            ),
            "FC7\trestored after a failed compile\n",
        ),
        (
            "udt-import-error",
            vec![Blk::fc(7, common::CODE, &[])],
            vec![
                Blk::fc(7, common::CODE, &[]),
                Blk::udt(2, UDT_TEXT),
                Blk::udt(10, UDT_TEXT),
            ],
            Some(
                r#"{"kind":"import","blocks":[{"item":"UDT10","outcome":"failed","note":"syntax error"}]}"#,
            ),
            "UDT10\textra\n",
        ),
    ];
    for (name, orig, new, import, expected) in cases {
        let dir = common::scratch(&format!("verify-upload-{name}"));
        upload_pair(&dir, orig, new);
        let (o, n) = (
            dir.join("orig").display().to_string(),
            dir.join("new").display().to_string(),
        );
        let mut args = vec!["verify".to_owned(), o, n, "--original-upload".to_owned()];
        if let Some(import) = import {
            let path = dir.join("import.json");
            fs::write(&path, import).unwrap();
            args.extend(["--import-result".into(), path.display().to_string()]);
        }
        let run = common::sclbench(&args);
        assert_eq!(run.code, 1, "{name}: {}{}", run.out, run.err);
        assert!(run.out.contains(expected), "{name}: {}", run.out);
        assert!(
            run.out.contains("rebuild only (original upload)\n"),
            "{name}: {}",
            run.out
        );
        args.push("--json".into());
        let json = common::sclbench(&args);
        assert_eq!(json.code, 1, "{name}: {}{}", json.out, json.err);
        let value: serde_json::Value = serde_json::from_str(&json.out).unwrap();
        assert_eq!(value["passes"], false, "{name}: {value}");
        assert!(value.get("rebuild_only_udts").is_some(), "{name}: {value}");
        if name == "udt-import-error" {
            assert!(!run.out.contains("UDT10  rebuild only"), "{}", run.out);
            assert_eq!(value["rebuild_only_udts"], serde_json::json!(["UDT2"]));
            assert_eq!(value["summary"]["extra"], 1);
        }
    }
}

/// `--original-upload`: an empty rebuild-only list still reports 0; the
/// original must not hold UDTs and must hold comparable blocks; the flag
/// conflicts with both --reconcile and --expect-changed.
#[test]
fn original_upload_empty_list_refusals_and_conflicts() {
    let dir = common::scratch("verify-upload-inputs");
    let empty = dir.join("empty");
    upload_pair(
        &empty,
        vec![Blk::fc(7, common::CODE, &[])],
        vec![Blk::fc(7, common::CODE, &[])],
    );
    let (o, n) = (
        empty.join("orig").display().to_string(),
        empty.join("new").display().to_string(),
    );
    let run = common::sclbench(&["verify", &o, &n, "--original-upload"]);
    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(
        run.out
            .contains("code equal 1/1, data equal 0/0, missing 0, extra 0, rebuild-only UDTs 0\n"),
        "{}",
        run.out
    );
    let json = common::sclbench(&["verify", &o, &n, "--original-upload", "--json"]);
    assert_eq!(json.code, 0, "{}{}", json.out, json.err);
    let value: serde_json::Value = serde_json::from_str(&json.out).unwrap();
    assert_eq!(value["rebuild_only_udts"], serde_json::json!([]));
    assert_eq!(value["summary"]["rebuild_only_udts"], 0);
    assert_eq!(value["passes"], true);
    assert!(!run.out.contains("rebuild only (original upload)\n"));

    // The first project is a PLC upload: it cannot hold UDTs.
    let with_udt = dir.join("with-udt");
    upload_pair(
        &with_udt,
        vec![Blk::fc(7, common::CODE, &[]), Blk::udt(1, UDT_TEXT)],
        vec![Blk::fc(7, common::CODE, &[])],
    );
    let (o, n) = (
        with_udt.join("orig").display().to_string(),
        with_udt.join("new").display().to_string(),
    );
    let store = dir.join("no-record.sclb");
    common::import(&with_udt.join("orig"), &store);
    let refused = common::sclbench(&[
        "verify",
        &o,
        &n,
        "--original-upload",
        "--record",
        &store.display().to_string(),
    ]);
    assert_eq!(refused.code, 1, "{}{}", refused.out, refused.err);
    assert!(
        refused
            .err
            .contains("--original-upload: original contains UDTs"),
        "{}",
        refused.err
    );
    assert!(refused.out.is_empty(), "{}", refused.out);
    let runs = common::sclbench(&["runs", &store.display().to_string(), "--json"]);
    assert_eq!(runs.code, 0, "{}{}", runs.out, runs.err);
    let list: serde_json::Value = serde_json::from_str(&runs.out).unwrap();
    assert!(
        !list
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["kind"] == "verify"),
        "{list}"
    );

    // No comparable blocks in the first project.
    let only_sfc = dir.join("only-sfc");
    upload_pair(
        &only_sfc,
        vec![Blk {
            typ: 13,
            number: 1,
            subs: vec![common::Sub::new(13, &[1], &[])],
        }],
        vec![Blk::fc(7, common::CODE, &[])],
    );
    let (o, n) = (
        only_sfc.join("orig").display().to_string(),
        only_sfc.join("new").display().to_string(),
    );
    let refused = common::sclbench(&["verify", &o, &n, "--original-upload"]);
    assert_eq!(refused.code, 1, "{}{}", refused.out, refused.err);
    assert!(
        refused
            .err
            .contains("--original-upload: no comparable blocks in original"),
        "{}",
        refused.err
    );

    // Both clap conflicts.
    for extra in [vec!["--reconcile"], vec!["--expect-changed", "FC1"]] {
        let (o, n) = (
            empty.join("orig").display().to_string(),
            empty.join("new").display().to_string(),
        );
        let mut args = vec!["verify", &o, &n, "--original-upload"];
        args.extend(extra);
        let bad = common::sclbench(&args);
        assert_eq!(bad.code, 2, "{}{}", bad.out, bad.err);
        assert!(bad.err.contains("cannot be used with"), "{}", bad.err);
    }
}
