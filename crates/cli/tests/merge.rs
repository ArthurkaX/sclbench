//! Synthetic CLI integration tests for `import --role offline` and `merge`.

mod common;

use common::{Blk, Folder, sclbench, scratch, write_project};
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
    assert_eq!(sclbench(&["merge", "build", &store_s, &out_s]).code, 0);

    let plc_dir = out.join("00000001");
    let order = std::fs::read_to_string(plc_dir.join("order.txt")).unwrap();
    assert!(order.contains("FC1\tcopy"));
    assert!(order.contains("FC2\tcopy-other"));
    assert!(order.contains("FC3\tdrop"));
    assert!(order.contains("DB1\tdb1.awl"));
    assert!(plc_dir.join("db1.awl").exists());
    assert!(plc_dir.join("Symbols.sdf").exists());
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

/// A store with an edit in force: `merge build` refuses before writing,
/// names the edited block and the way back; reverted, it builds.
#[test]
fn merge_build_refuses_a_store_with_edits() {
    let dir = scratch("merge_build_edits");
    let upl = proj(
        &dir,
        "upload",
        vec![Blk::fc(1, CODE_A, IFACE), Blk::db(1, IFACE, &[0, 1])],
    );
    let off = proj(
        &dir,
        "offline",
        vec![Blk::fc(1, CODE_A, IFACE), Blk::db(1, IFACE, &[0, 0])],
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
