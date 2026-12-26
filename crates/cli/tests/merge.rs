//! Synthetic CLI integration tests for `import --role offline` and `merge`.

mod common;

use common::{Blk, Folder, sclbench, scratch, write_project, write_symbols_typed};
use std::path::Path;

const IFACE: &[u8] = &[1, 0, 0, 4, 0, 0, 0, 5, 1, 5, 5];
const CODE_A: &[u8] = &[0x00, 0x65, 0x00, 0x00];
const CODE_B: &[u8] = &[0xc0, 0x00, 0x65, 0x00];
const CODE_C: &[u8] = &[0x65, 0x00, 0x00, 0x00];

fn proj(dir: &Path, name: &str, blocks: Vec<Blk>) -> std::path::PathBuf {
    let root = dir.join(name);
    write_project(&root, &[Folder { id: 1, blocks }]);
    root
}

#[test]
fn merge_store_workflow_and_staleness() {
    let dir = scratch("merge_workflow");
    let upl = proj(
        &dir,
        "upload",
        vec![
            Blk::fc(1, CODE_B, IFACE),
            Blk::fc(2, CODE_A, IFACE),
            Blk::db(1, IFACE, &[0, 1]),
        ],
    );
    let off = proj(
        &dir,
        "offline",
        vec![Blk::fc(1, CODE_A, IFACE), Blk::db(1, IFACE, &[0, 0])],
    );
    let off2 = proj(
        &dir,
        "offline2",
        vec![Blk::fc(1, CODE_C, IFACE), Blk::db(1, IFACE, &[0, 0])],
    );
    let store = dir.join("plant.sclb");
    let store_s = store.display().to_string();

    assert_eq!(
        sclbench(&["import", "--step7", &upl.display().to_string(), &store_s]).code,
        0
    );
    assert_eq!(
        sclbench(&[
            "import",
            "--step7",
            &off.display().to_string(),
            &store_s,
            "--role",
            "offline",
        ])
        .code,
        0
    );
    assert_ne!(
        sclbench(&[
            "import",
            "--step7",
            &off2.display().to_string(),
            &store_s,
            "--role",
            "offline",
        ])
        .code,
        0
    );

    // Undecided FC1 -> exit 1
    assert_eq!(sclbench(&["merge", "status", &store_s]).code, 1);

    // Disallowed choices refused
    assert_ne!(
        sclbench(&["merge", "set", &store_s, "--take", "merged-db", "FC1"]).code,
        0
    );
    assert_ne!(
        sclbench(&["merge", "set", &store_s, "--take", "offline", "FC2"]).code,
        0
    );

    // Valid decision -> ready
    assert_eq!(
        sclbench(&[
            "merge", "set", &store_s, "--take", "offline", "FC1", "--reason", "verified"
        ])
        .code,
        0
    );
    let st = sclbench(&["merge", "status", &store_s, "--json"]);
    assert_eq!(st.code, 0);
    let j: serde_json::Value = serde_json::from_str(&st.out).unwrap();
    assert_eq!(j["ready"], true);
    assert_eq!(j["summary"]["decided"], 1);
    assert_eq!(j["summary"]["undecided"], 0);

    // Report includes decision
    let html_path = dir.join("report.html");
    assert_eq!(
        sclbench(&[
            "merge",
            "report",
            &store_s,
            "--out",
            &html_path.display().to_string()
        ])
        .code,
        0
    );
    let html = std::fs::read_to_string(&html_path).unwrap();
    assert!(html.contains("decided: offline"));
    assert!(html.contains("verified"));

    // Replace offline with changed FC1 -> stale
    assert_eq!(
        sclbench(&[
            "import",
            "--step7",
            &off2.display().to_string(),
            &store_s,
            "--role",
            "offline",
            "--replace",
        ])
        .code,
        0
    );
    let st2 = sclbench(&["merge", "status", &store_s, "--json"]);
    assert_eq!(st2.code, 1);
    let j2: serde_json::Value = serde_json::from_str(&st2.out).unwrap();
    assert_eq!(j2["summary"]["stale"], 1);

    // Unset -> undecided again
    assert_eq!(sclbench(&["merge", "unset", &store_s, "FC1"]).code, 0);
    let st3 = sclbench(&["merge", "status", &store_s, "--json"]);
    assert_eq!(st3.code, 1);
    let j3: serde_json::Value = serde_json::from_str(&st3.out).unwrap();
    assert_eq!(j3["summary"]["undecided"], 1);
    assert_eq!(j3["summary"]["stale"], 0);
}

#[test]
fn merge_build_refuses_when_unready_and_writes_expected_order() {
    let dir = scratch("merge_build");
    let upl = proj(
        &dir,
        "upload",
        vec![
            Blk::fc(1, CODE_B, IFACE),
            Blk::fc(2, CODE_A, IFACE),
            Blk::db(1, IFACE, &[0, 1]),
        ],
    );
    let off = proj(
        &dir,
        "offline",
        vec![
            Blk::fc(1, CODE_A, IFACE),
            Blk::fc(3, CODE_A, IFACE),
            Blk::db(1, IFACE, &[0, 0]),
        ],
    );
    let store = dir.join("plant.sclb");
    let store_s = store.display().to_string();
    let out = dir.join("out");
    let out_s = out.display().to_string();

    assert_eq!(
        sclbench(&["import", "--step7", &upl.display().to_string(), &store_s]).code,
        0
    );
    assert_eq!(
        sclbench(&[
            "import",
            "--step7",
            &off.display().to_string(),
            &store_s,
            "--role",
            "offline",
        ])
        .code,
        0
    );

    // Refused while FC1 is undecided; no output directory created
    assert_ne!(sclbench(&["merge", "build", &store_s, &out_s]).code, 0);
    assert!(!out.exists());

    // Decide FC1 offline -> ready
    assert_eq!(
        sclbench(&["merge", "set", &store_s, "--take", "offline", "FC1"]).code,
        0
    );
    let built = sclbench(&["merge", "build", &store_s, &out_s]);
    assert_eq!(built.code, 0, "{}{}", built.out, built.err);

    let plc_dir = out.join("00000001");
    let order = std::fs::read_to_string(plc_dir.join("order.txt")).unwrap();
    assert!(order.contains("FC1\tcopy"));
    assert!(order.contains("FC2\tcopy-other"));
    assert!(order.contains("FC3\tdrop"));
    assert!(order.contains("DB1\tdb1.awl"));
    assert!(plc_dir.join("db1.awl").exists());
    assert!(plc_dir.join("Symbols.sdf").exists());
    for line in built.out.lines().filter(|l| l.starts_with("copy\t")) {
        let reason = line.split('\t').nth(3).unwrap_or("");
        assert!(!reason.is_empty(), "copy line without reason: {line}");
    }
    assert!(
        built
            .out
            .contains("copy\t00000001\tFC1\tkept from the offline project (merge choice offline)"),
        "{}",
        built.out
    );
    assert!(
        built
            .out
            .contains("copy\t00000001\tFC2\tnot SCL (STL), copied as it is"),
        "{}",
        built.out
    );
    assert!(
        built.out.contains("copy-summary\t00000001\t"),
        "{}",
        built.out
    );
}

#[test]
fn merge_build_writes_under_offline_folder_id() {
    let dir = scratch("merge_build_folder_id");
    let upl = dir.join("upload");
    write_project(
        &upl,
        &[Folder {
            id: 1,
            blocks: vec![Blk::fc(1, CODE_A, IFACE)],
        }],
    );
    let off = dir.join("offline");
    write_project(
        &off,
        &[Folder {
            id: 2,
            blocks: vec![Blk::fc(1, CODE_A, IFACE)],
        }],
    );
    let store = dir.join("plant.sclb");
    let store_s = store.display().to_string();
    let out = dir.join("out");
    let out_s = out.display().to_string();

    assert_eq!(
        sclbench(&["import", "--step7", &upl.display().to_string(), &store_s]).code,
        0
    );
    assert_eq!(
        sclbench(&[
            "import",
            "--step7",
            &off.display().to_string(),
            &store_s,
            "--role",
            "offline",
        ])
        .code,
        0
    );
    assert_eq!(
        sclbench(&[
            "merge",
            "build",
            &store_s,
            &out_s,
            "--folder",
            "00000001",
            "--offline-folder",
            "00000002",
        ])
        .code,
        0
    );
    assert!(out.join("00000002/order.txt").exists());
    assert!(out.join("00000002/Symbols.sdf").exists());
    assert!(!out.join("00000001").exists());
}

#[test]
fn merge_verify_checks_each_block_against_its_side() {
    let dir = scratch("merge_verify");
    let upl = proj(
        &dir,
        "upload",
        vec![
            Blk::fc(1, CODE_B, IFACE),
            Blk::fc(2, CODE_A, IFACE),
            Blk::db(1, IFACE, &[0, 1]),
        ],
    );
    let off = proj(
        &dir,
        "offline",
        vec![
            Blk::fc(1, CODE_A, IFACE),
            Blk::fc(3, CODE_A, IFACE),
            Blk::db(1, IFACE, &[0, 0]),
        ],
    );
    // what the decisions ask for: FC1 from upload, FC2 only upload, FC3 dropped, DB1 merged
    // (offline layout, upload values)
    let good = proj(
        &dir,
        "merged",
        vec![
            Blk::fc(1, CODE_B, IFACE),
            Blk::fc(2, CODE_A, IFACE),
            Blk::db(1, IFACE, &[0, 1]),
        ],
    );
    let store = dir.join("plant.sclb");
    let store_s = store.display().to_string();
    let path = |p: &Path| p.display().to_string();
    assert_eq!(
        sclbench(&["import", "--step7", &path(&upl), &store_s]).code,
        0
    );
    assert_eq!(
        sclbench(&[
            "import",
            "--step7",
            &path(&off),
            &store_s,
            "--role",
            "offline"
        ])
        .code,
        0
    );
    // not ready: refused like merge build
    assert_ne!(
        sclbench(&["merge", "verify", &store_s, &path(&good)]).code,
        0
    );
    assert_eq!(
        sclbench(&["merge", "set", &store_s, "--take", "upload", "FC1"]).code,
        0
    );

    let ok = sclbench(&["merge", "verify", &store_s, &path(&good)]);
    assert_eq!(ok.code, 0, "{}{}", ok.out, ok.err);
    assert!(ok.out.contains("FC3\tdrop\tequal (absent)"), "{}", ok.out);
    assert!(ok.out.contains("DB1\tmerged-db\tequal"), "{}", ok.out);
    assert!(
        ok.out
            .contains("equal 4, differs 0, missing 0, unexpected 0")
    );

    // the offline project itself as the merged one: every decision not taken offline shows
    let bad = sclbench(&["merge", "verify", &store_s, &path(&off), "--json"]);
    assert_eq!(bad.code, 1, "{}{}", bad.out, bad.err);
    let j: serde_json::Value = serde_json::from_str(&bad.out).unwrap();
    let status = |block: &str| {
        j["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["block"] == block)
            .map(|b| {
                (
                    b["status"].as_str().unwrap().to_owned(),
                    b["differs"].clone(),
                )
            })
            .unwrap()
    };
    assert_eq!(status("FC1").0, "differs");
    assert_eq!(status("FC1").1, serde_json::json!(["MC5CODE"]));
    assert_eq!(status("FC2").0, "missing");
    assert_eq!(status("FC3").0, "unexpected");
    assert_eq!(status("DB1").1, serde_json::json!(["VALUES"]));
    assert_eq!(j["ok"], false);
}

#[test]
fn merge_verify_reports_a_block_restored_after_a_failed_compile() {
    let dir = scratch("merge_verify_restored");
    let upl = proj(
        &dir,
        "upload",
        vec![Blk::fc(1, CODE_B, IFACE), Blk::fc(2, CODE_A, IFACE)],
    );
    let off = proj(
        &dir,
        "offline",
        vec![Blk::fc(1, CODE_A, IFACE), Blk::fc(2, CODE_A, IFACE)],
    );
    let merged = proj(
        &dir,
        "merged",
        vec![Blk::fc(1, CODE_B, IFACE), Blk::fc(2, CODE_A, IFACE)],
    );
    let store = dir.join("plant.sclb");
    let store_s = store.display().to_string();
    let path = |p: &Path| p.display().to_string();
    assert_eq!(
        sclbench(&["import", "--step7", &path(&upl), &store_s]).code,
        0
    );
    assert_eq!(
        sclbench(&[
            "import",
            "--step7",
            &path(&off),
            &store_s,
            "--role",
            "offline"
        ])
        .code,
        0
    );
    assert_eq!(
        sclbench(&["merge", "set", &store_s, "--take", "upload", "FC1"]).code,
        0
    );
    let summary = r#"{"kind":"import","compiled":1,"failed":1,"kept":0,"blocks":[
        {"item":"FC1","outcome":"failed","note":"FC1 L1: Unknown keyword."},
        {"item":"FC2","outcome":"compiled","note":"fc2.scl"}
    ]}"#;
    let mark = merged.join(".sclbench/import.json");
    std::fs::create_dir_all(mark.parent().unwrap()).unwrap();
    std::fs::write(&mark, summary).unwrap();

    let text = sclbench(&["merge", "verify", &store_s, &path(&merged)]);
    assert_eq!(text.code, 1, "{}{}", text.out, text.err);
    assert!(
        text.out
            .contains("FC1\tupload\trestored after a failed compile (FC1 L1: Unknown keyword.)"),
        "{}",
        text.out
    );
    assert!(
        text.out.contains(
            "equal 1, differs 0, missing 0, unexpected 0, restored after a failed compile 1"
        ),
        "{}",
        text.out
    );

    let json = sclbench(&["merge", "verify", &store_s, &path(&merged), "--json"]);
    assert_eq!(json.code, 1, "{}{}", json.out, json.err);
    let j: serde_json::Value = serde_json::from_str(&json.out).unwrap();
    let fc1 = j["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["block"] == "FC1")
        .unwrap();
    assert_eq!(fc1["status"], "restored after a failed compile");
    assert_eq!(j["summary"]["restored after a failed compile"], 1);
    assert_eq!(j["ok"], false);

    // an explicit import result works without the mark
    std::fs::remove_file(&mark).unwrap();
    let explicit = dir.join("summary.json");
    std::fs::write(&explicit, summary).unwrap();
    let via_flag = sclbench(&[
        "merge",
        "verify",
        &store_s,
        &path(&merged),
        "--import-result",
        &path(&explicit),
        "--json",
    ]);
    assert_eq!(via_flag.code, 1, "{}{}", via_flag.out, via_flag.err);
    let j: serde_json::Value = serde_json::from_str(&via_flag.out).unwrap();
    assert_eq!(j["summary"]["restored after a failed compile"], 1);
}

/// A store with an edit in force: `merge build` refuses before writing,
/// names the edited block and the way back; reverted, it builds.
#[test]
fn merge_build_refuses_a_store_with_edits() {
    let dir = scratch("merge_build_edits");
    // A global DB with one real INT member has a source that can be edited.
    const INT_DB: &[u8] = &[5, 0, 0, 5, 0, 0, 0, 0x11, 4, 1, 5, 4];
    let upl = proj(
        &dir,
        "upload",
        vec![Blk::fc(1, CODE_A, IFACE), Blk::db(1, INT_DB, &[0, 0])],
    );
    let off = proj(
        &dir,
        "offline",
        vec![Blk::fc(1, CODE_A, IFACE), Blk::db(1, INT_DB, &[0, 0])],
    );
    let store = dir.join("plant.sclb");
    let store_s = store.display().to_string();
    let path = |p: &Path| p.display().to_string();
    assert_eq!(
        sclbench(&["import", "--step7", &path(&upl), &store_s]).code,
        0
    );
    let offline = [
        "import",
        "--step7",
        &path(&off),
        &store_s,
        "--role",
        "offline",
    ];
    assert_eq!(sclbench(&offline).code, 0);
    let shown = sclbench(&["edit", &store_s, "DB1", "--show"]);
    assert_eq!(shown.code, 0, "{}", shown.err);
    let source = dir.join("db1.awl");
    let edited = shown.out.replacen("BEGIN", "BEGIN\n// checked on site", 1);
    assert_ne!(edited, shown.out);
    std::fs::write(&source, edited).unwrap();
    let kept = sclbench(&["edit", &store_s, "DB1", "--from", &path(&source)]);
    assert_eq!(kept.code, 0, "{}", kept.err);

    let out = dir.join("out");
    let refused = sclbench(&["merge", "build", &store_s, &path(&out)]);
    assert_eq!(refused.code, 1, "{}", refused.err);
    assert!(
        refused.err.contains("edits in force (00000001/DB1)"),
        "{}",
        refused.err
    );
    assert!(refused.err.contains("--revert"), "{}", refused.err);
    assert!(!out.exists());

    assert_eq!(sclbench(&["edit", &store_s, "DB1", "--revert"]).code, 0);
    let built = sclbench(&["merge", "build", &store_s, &path(&out)]);
    assert_eq!(built.code, 0, "{}", built.err);
}

/// The stored offline and upload programs are picked by their one nonempty
/// live folder when no folder flags are given.
#[test]
fn merge_status_uses_the_unique_nonempty_folders() {
    let dir = scratch("merge_unique_nonempty");
    let upl = dir.join("upload");
    write_project(
        &upl,
        &[
            Folder {
                id: 1,
                blocks: Vec::new(),
            },
            Folder {
                id: 2,
                blocks: vec![Blk::fc(1, CODE_B, IFACE)],
            },
        ],
    );
    let off = dir.join("offline");
    write_project(
        &off,
        &[
            Folder {
                id: 1,
                blocks: vec![Blk::fc(1, CODE_A, IFACE)],
            },
            Folder {
                id: 2,
                blocks: Vec::new(),
            },
        ],
    );
    let store = dir.join("plant.sclb");
    let store_s = store.display().to_string();
    assert_eq!(
        sclbench(&["import", "--step7", &upl.display().to_string(), &store_s]).code,
        0
    );
    assert_eq!(
        sclbench(&[
            "import",
            "--step7",
            &off.display().to_string(),
            &store_s,
            "--role",
            "offline",
        ])
        .code,
        0
    );
    let ran = sclbench(&["merge", "status", &store_s, "--json"]);
    assert_eq!(ran.code, 1, "{}{}", ran.out, ran.err);
    let answer: serde_json::Value = serde_json::from_str(&ran.out).unwrap();
    assert_eq!(answer["offline_folder"], "00000001");
    assert_eq!(answer["folder"], "00000002");
    assert_eq!(answer["summary"]["undecided"], 1);
}

/// A global DB taken from the upload cannot replace an offline instance DB
/// under the same number: the import compiles before dropping, so status
/// and build call the kind difference a conflict, and keeping the offline
/// block resolves it.
#[test]
fn merge_refuses_replacing_a_db_with_another_kind() {
    const GLOBAL: &[u8] = &[5, 0, 0, 7, 0, 0, 0, 0x11, 4, 2, 5, 4, 5, 4];
    const INSTANCE: &[u8] = &[0x0a, 5, 0, 7, 0, 0, 0, 0x11, 4, 2, 5, 4, 5, 4];
    let dir = scratch("merge_db_kind");
    let upl = proj(&dir, "upload", vec![Blk::db(1, GLOBAL, &[0, 0, 0, 0])]);
    let off = proj(&dir, "offline", vec![Blk::db(1, INSTANCE, &[0, 0, 0, 0])]);
    let store = dir.join("plant.sclb");
    let store_s = store.display().to_string();
    let path = |p: &Path| p.display().to_string();
    assert_eq!(
        sclbench(&["import", "--step7", &path(&upl), &store_s]).code,
        0
    );
    assert_eq!(
        sclbench(&[
            "import",
            "--step7",
            &path(&off),
            &store_s,
            "--role",
            "offline"
        ])
        .code,
        0
    );
    let st = sclbench(&["merge", "status", &store_s]);
    assert_eq!(st.code, 1);
    assert!(
        st.out.contains("DB kind differs: instance vs global"),
        "{}",
        st.out
    );
    assert_eq!(
        sclbench(&["merge", "set", &store_s, "--take", "upload", "DB1"]).code,
        0
    );
    let st = sclbench(&["merge", "status", &store_s]);
    assert_eq!(st.code, 1);
    assert!(
        st.out.contains("DB kind differs: instance vs global"),
        "{}",
        st.out
    );
    let out = dir.join("out");
    let build = sclbench(&["merge", "build", &store_s, &path(&out)]);
    assert_eq!(build.code, 1);
    assert!(
        build.err.contains("DB kind differs: instance vs global"),
        "{}",
        build.err
    );
    assert_eq!(
        sclbench(&["merge", "set", &store_s, "--take", "offline", "DB1"]).code,
        0
    );
    let st = sclbench(&["merge", "status", &store_s]);
    assert_eq!(st.code, 0, "{}{}", st.out, st.err);
    assert!(!st.out.contains("DB kind differs"), "{}", st.out);
}

/// A merged symbol row keeps the donor's name and comment but takes the
/// upload block's type: the offline table typed DB1 as an instance of FB5,
/// the upload holds a global DB1, and the merged Symbols.sdf types it DB.
#[test]
fn merge_build_types_a_block_symbol_as_the_upload_block() {
    const GLOBAL: &[u8] = &[5, 0, 0, 7, 0, 0, 0, 0x11, 4, 2, 5, 4, 5, 4];
    let dir = scratch("merge_symbol_kind");
    let upl = proj(&dir, "upload", vec![Blk::db(1, GLOBAL, &[0, 0, 0, 1])]);
    let off = proj(&dir, "offline", vec![Blk::db(1, GLOBAL, &[0, 0, 0, 0])]);
    write_symbols_typed(&off, &[("Offline_DB", "DB        1", "FB 5")]);
    let store = dir.join("plant.sclb");
    let store_s = store.display().to_string();
    let path = |p: &Path| p.display().to_string();
    assert_eq!(
        sclbench(&["import", "--step7", &path(&upl), &store_s]).code,
        0
    );
    assert_eq!(
        sclbench(&[
            "import",
            "--step7",
            &path(&off),
            &store_s,
            "--role",
            "offline"
        ])
        .code,
        0
    );
    assert_eq!(
        sclbench(&["merge", "set", &store_s, "--take", "upload", "DB1"]).code,
        0
    );
    let out = dir.join("out");
    let build = sclbench(&["merge", "build", &store_s, &path(&out)]);
    assert_eq!(build.code, 0, "{}{}", build.out, build.err);
    let folder = std::fs::read_dir(&out)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path().join("Symbols.sdf"))
        .find(|p| p.is_file())
        .expect("a merged Symbols.sdf");
    let sdf = std::fs::read_to_string(folder).unwrap();
    let row = sdf
        .lines()
        .find(|l| l.contains("Offline_DB"))
        .unwrap_or_else(|| panic!("no Offline_DB row in {sdf}"));
    let fields: Vec<&str> = row.split(',').map(|f| f.trim_matches('"').trim()).collect();
    assert_eq!(fields[0], "Offline_DB");
    assert_eq!(fields[1], "DB        1");
    assert_eq!(fields[2], "DB      1", "{row}");
}
