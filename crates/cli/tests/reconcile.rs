//! `sclbench verify OFFLINE UPLOAD --reconcile` through the binary on
//! synthetic projects: every class once, the text and the JSON, and the
//! exit code (1 exactly when a failing class is present).

mod common;

use common::{Blk, Folder, sclbench, scratch, write_project};
use std::path::Path;

const IFACE: &[u8] = &[1, 0, 0, 4, 0, 0, 0, 5, 1, 5, 5];
const OTHER_IFACE: &[u8] = &[1, 0, 0, 6, 0, 0, 0, 5, 1, 5, 5, 5, 5];

fn fc(number: u32, code: &[u8]) -> Blk {
    Blk::fc(number, code, IFACE)
}

fn project(dir: &Path, name: &str, blocks: Vec<Blk>) -> std::path::PathBuf {
    let root = dir.join(name);
    write_project(&root, &[Folder { id: 1, blocks }]);
    root
}

struct Result {
    code: i32,
    text: String,
    json: serde_json::Value,
}

fn reconcile(name: &str, offline: Vec<Blk>, upload: Vec<Blk>) -> Result {
    let dir = scratch(name);
    let (a, b) = (
        project(&dir, "offline", offline),
        project(&dir, "upload", upload),
    );
    let args = |json: bool| {
        let mut v = vec!["verify".to_owned()];
        v.extend([a.display().to_string(), b.display().to_string()]);
        v.push("--reconcile".to_owned());
        if json {
            v.push("--json".to_owned());
        }
        v
    };
    let text = sclbench(&args(false));
    let json = sclbench(&args(true));
    assert_eq!(text.code, json.code, "{name}: text and json agree");
    Result {
        code: text.code,
        text: text.out,
        json: serde_json::from_str(&json.out).unwrap(),
    }
}

fn class_of<'a>(result: &'a Result, block: &str) -> &'a str {
    let row = result.json["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["block"] == block)
        .unwrap_or_else(|| panic!("{block} in {}", result.json));
    row["class"].as_str().unwrap()
}

const CODE_A: &[u8] = &[0x00, 0x65, 0x00, 0x00];
const CODE_B: &[u8] = &[0xc0, 0x00, 0x65, 0x00];

/// Equal code, an equal DB, a DB of other values, a block never loaded and
/// a UDT: none of them is a failure.
#[test]
fn the_classes_that_pass_end_with_exit_0() {
    let offline = vec![
        fc(1, CODE_A),
        Blk::db(1, &[1, 2, 3], &[0, 0]),
        Blk::db(2, &[1, 2, 3], &[0, 0]),
        fc(5, CODE_B),
        Blk::udt(1, "STRUCT\n a : INT;\nEND_STRUCT"),
    ];
    let upload = vec![
        fc(1, CODE_A),
        Blk::db(1, &[1, 2, 3], &[0, 0]),
        Blk::db(2, &[1, 2, 3], &[0, 1]),
    ];
    let r = reconcile("reconcile-pass", offline, upload);
    assert_eq!(r.code, 0, "{}", r.text);
    for (block, class) in [
        ("FC1", "code_equal"),
        ("DB1", "db_equal"),
        ("DB2", "db_values_only"),
        ("FC5", "only_offline"),
        ("UDT1", "udt_only_offline"),
    ] {
        assert_eq!(class_of(&r, block), class, "{block}");
    }
    assert_eq!(r.json["ok"], true);
    assert_eq!(r.json["mode"], "reconcile");
    let summary = &r.json["summary"];
    assert_eq!(
        [
            "code_equal",
            "interface_equal",
            "code_differs",
            "db_equal",
            "db_values_only",
            "db_layout_differs",
            "only_offline",
            "udt_only_offline",
            "only_upload"
        ]
        .map(|k| summary[k].as_u64().unwrap()),
        [1, 0, 0, 1, 1, 0, 1, 1, 0]
    );
    // the text lists what is not equal, then the count of every class
    assert!(
        r.text.contains("DB2\tDB actual values (real value)\n"),
        "{}",
        r.text
    );
    assert!(
        r.text.contains("FC5\tonly offline (not loaded)\n"),
        "{}",
        r.text
    );
    assert!(
        r.text
            .contains("UDT1\tUDT only offline (not a difference)\n"),
        "{}",
        r.text
    );
    assert!(!r.text.contains("FC1\t"), "{}", r.text);
    assert_eq!(
        r.text.lines().last(),
        Some(
            "code equal 1, interface equal, code differs 0, code differs 0, DB equal 1, \
             DB actual values 1, DB layout differs 0, only offline (not loaded) 1, \
             UDT only offline (not a difference) 1, only upload (to recover) 0"
        )
    );
}

/// Each failing class alone ends the command with exit 1.
#[test]
fn each_failing_class_ends_with_exit_1() {
    let cases = [
        (
            "reconcile-code",
            vec![fc(1, CODE_A)],
            vec![fc(1, CODE_B)],
            "FC1",
            "interface_equal",
        ),
        (
            "reconcile-layout",
            vec![Blk::db(1, &[1, 2, 3], &[0, 0])],
            vec![Blk::db(1, &[1, 2, 3, 4], &[0, 0])],
            "DB1",
            "db_layout_differs",
        ),
        (
            "reconcile-upload",
            vec![fc(1, CODE_A)],
            vec![fc(1, CODE_A), fc(2, CODE_B)],
            "FC2",
            "only_upload",
        ),
    ];
    for (name, offline, upload, block, class) in cases {
        let r = reconcile(name, offline, upload);
        assert_eq!(r.code, 1, "{name}: {}", r.text);
        assert_eq!(class_of(&r, block), class, "{name}");
        assert_eq!(r.json["ok"], false, "{name}");
    }
    // an interface that differs is a code difference too
    let r = reconcile(
        "reconcile-iface",
        vec![Blk::fc(1, CODE_A, IFACE)],
        vec![Blk::fc(1, CODE_A, OTHER_IFACE)],
    );
    assert_eq!((r.code, class_of(&r, "FC1")), (1, "code_differs"));
}

/// An interface-equal block keeps its offline/upload STL in the HTML report.
#[test]
fn interface_equal_blocks_show_their_stl_in_the_html_report() {
    let dir = scratch("reconcile-interface-equal-html");
    let offline = project(&dir, "offline", vec![fc(1, CODE_A)]);
    let upload = project(&dir, "upload", vec![fc(1, CODE_B)]);
    let html = dir.join("report.html");
    let ran = sclbench(&[
        "verify",
        &offline.display().to_string(),
        &upload.display().to_string(),
        "--reconcile",
        "--html",
        html.to_str().unwrap(),
    ]);
    assert_eq!(ran.code, 1, "{}{}", ran.out, ran.err);
    let text = std::fs::read_to_string(&html).unwrap();
    assert!(text.contains("id=\"interface_equal\""), "{text}");
    assert!(
        text.contains("Show STL side by side"),
        "the interface-equal block has no STL detail"
    );
    assert!(text.contains(">Offline<") && text.contains(">Upload<"));
}

/// An upload folder with no blocks is an error even when every row is
/// only offline: the command says so in text and JSON and exits 1.
#[test]
fn an_empty_upload_ends_with_exit_1() {
    let r = reconcile("reconcile-empty-upload", vec![fc(1, CODE_A)], vec![]);
    assert_eq!(r.code, 1, "{}", r.text);
    assert_eq!(r.json["ok"], false);
    assert_eq!(r.json["upload_empty"], true);
    assert!(r.text.starts_with("error: "), "{}", r.text);
    assert!(r.text.contains("has no blocks"), "{}", r.text);
    assert!(
        r.json["error"]
            .as_str()
            .is_some_and(|e| e.contains("has no blocks")),
        "{}",
        r.json
    );
    assert_eq!(class_of(&r, "FC1"), "only_offline");
}

/// A block only offline and one only in the upload with the same code is a
/// hint on both rows, and the command still fails for the one to recover.
#[test]
fn a_renumbering_is_a_hint_not_a_match() {
    let r = reconcile(
        "reconcile-renumber",
        vec![fc(5, CODE_B), fc(6, CODE_A)],
        vec![fc(15, CODE_B)],
    );
    assert_eq!(r.code, 1, "{}", r.text);
    assert_eq!(class_of(&r, "FC5"), "only_offline");
    assert_eq!(class_of(&r, "FC15"), "only_upload");
    let row = |block: &str| {
        let rows = r.json["blocks"].as_array().unwrap();
        rows.iter().find(|row| row["block"] == block).unwrap()
    };
    assert_eq!(row("FC5")["possibly_renumbered"], "FC15");
    assert_eq!(row("FC15")["possibly_renumbered"], "FC5");
    assert_eq!(row("FC6")["possibly_renumbered"], serde_json::Value::Null);
    assert_eq!(row("FC5")["offline_now_at"], "FC15");
    assert_eq!(row("FC5")["offline_now_at_interface"], "same interface");
    assert_eq!(row("FC5")["upload_was_at"], serde_json::Value::Null);
    assert_eq!(
        row("FC5")["upload_was_at_interface"],
        serde_json::Value::Null
    );
    assert_eq!(row("FC15")["offline_now_at"], serde_json::Value::Null);
    assert_eq!(row("FC15")["upload_was_at"], "FC5");
    assert_eq!(row("FC15")["upload_was_at_interface"], "same interface");
    assert_eq!(row("FC6")["offline_now_at"], serde_json::Value::Null);
    assert_eq!(row("FC6")["upload_was_at"], serde_json::Value::Null);
    assert!(
        r.text.contains(
            "FC5\tonly offline (not loaded) (possibly renumbered: FC15, same interface)\n"
        ),
        "{}",
        r.text
    );
    assert!(
        r.text.contains(
            "FC15\tonly upload (to recover) (possibly renumbered: FC5, same interface)\n"
        ),
        "{}",
        r.text
    );
}

/// A swap names both sides on each two-sided block, and the HTML report
/// carries the same hint with the interface match.
#[test]
fn a_two_sided_swap_names_both_sides_in_text_json_and_html() {
    let dir = scratch("reconcile-swap");
    let offline = project(
        &dir,
        "offline",
        vec![Blk::fc(54, CODE_B, IFACE), Blk::fc(57, CODE_A, OTHER_IFACE)],
    );
    let upload = project(
        &dir,
        "upload",
        vec![Blk::fc(54, CODE_A, OTHER_IFACE), Blk::fc(57, CODE_B, IFACE)],
    );
    let html = dir.join("report.html");
    let base = |json: bool, want_html: bool| {
        let mut args = vec![
            "verify".to_owned(),
            offline.display().to_string(),
            upload.display().to_string(),
            "--reconcile".to_owned(),
        ];
        if json {
            args.push("--json".to_owned());
        }
        if want_html {
            args.push("--html".to_owned());
            args.push(html.display().to_string());
        }
        args
    };
    let text = sclbench(&base(false, false));
    assert_eq!(text.code, 1, "{}", text.out);
    for want in [
        "FC54\tcode differs (possibly renumbered: offline now at FC57, \
         same interface; upload was at FC57, same interface)\n",
        "FC57\tcode differs (possibly renumbered: offline now at FC54, \
         same interface; upload was at FC54, same interface)\n",
    ] {
        assert!(text.out.contains(want), "{}", text.out);
    }
    let json = sclbench(&base(true, false));
    let answer: serde_json::Value = serde_json::from_str(&json.out).unwrap();
    let row = |block: &str| {
        answer["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["block"] == block)
            .unwrap()
    };
    for (block, other) in [("FC54", "FC57"), ("FC57", "FC54")] {
        assert_eq!(row(block)["class"], "code_differs");
        assert_eq!(row(block)["possibly_renumbered"], serde_json::Value::Null);
        assert_eq!(row(block)["offline_now_at"], other);
        assert_eq!(row(block)["offline_now_at_interface"], "same interface");
        assert_eq!(row(block)["upload_was_at"], other);
        assert_eq!(row(block)["upload_was_at_interface"], "same interface");
    }
    let report = sclbench(&base(false, true));
    assert_eq!(report.code, 1, "{}", report.out);
    let html = std::fs::read_to_string(&html).unwrap();
    assert!(
        html.contains(
            "renumbered? offline now at FC57, same interface; upload was at FC57, same interface"
        ),
        "{html}"
    );
    assert!(
        html.contains(
            "renumbered? offline now at FC54, same interface; upload was at FC54, same interface"
        ),
        "{html}"
    );
}

/// Empty live folders do not make the original or rebuilt project ambiguous:
/// the one folder holding blocks is selected on both sides.
#[test]
fn unique_nonempty_folders_are_the_defaults() {
    let dir = scratch("reconcile-unique-nonempty");
    let offline = dir.join("offline");
    write_project(
        &offline,
        &[
            Folder {
                id: 1,
                blocks: vec![fc(1, CODE_A)],
            },
            Folder {
                id: 2,
                blocks: Vec::new(),
            },
        ],
    );
    let upload = dir.join("upload");
    write_project(
        &upload,
        &[
            Folder {
                id: 1,
                blocks: Vec::new(),
            },
            Folder {
                id: 3,
                blocks: Vec::new(),
            },
            Folder {
                id: 2,
                blocks: vec![fc(1, CODE_A)],
            },
        ],
    );
    let ran = sclbench(&[
        "verify",
        &offline.display().to_string(),
        &upload.display().to_string(),
        "--reconcile",
        "--json",
    ]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    let answer: serde_json::Value = serde_json::from_str(&ran.out).unwrap();
    assert_eq!(answer["offline_folder"], "00000001");
    assert_eq!(answer["upload_folder"], "00000002");
    assert_eq!(answer["blocks"][0]["class"], "code_equal");
}
