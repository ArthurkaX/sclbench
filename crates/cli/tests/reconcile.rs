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
            "code_differs",
            "db_equal",
            "db_values_only",
            "db_layout_differs",
            "only_offline",
            "udt_only_offline",
            "only_upload"
        ]
        .map(|k| summary[k].as_u64().unwrap()),
        [1, 0, 1, 1, 0, 1, 1, 0]
    );
    // the text lists what is not equal, then the count of every class
    assert!(r.text.contains("DB2\tDB actual values\n"), "{}", r.text);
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
            "code equal 1, code differs 0, DB equal 1, DB actual values 1, DB layout differs 0, \
             only offline (not loaded) 1, UDT only offline (not a difference) 1, \
             only upload (to recover) 0"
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
            "code_differs",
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
    let hint = |block: &str| {
        let rows = r.json["blocks"].as_array().unwrap();
        let row = rows.iter().find(|row| row["block"] == block).unwrap();
        row["possibly_renumbered"].clone()
    };
    assert_eq!(hint("FC5"), "FC15");
    assert_eq!(hint("FC15"), "FC5");
    assert_eq!(hint("FC6"), serde_json::Value::Null);
    assert!(
        r.text
            .contains("FC5\tonly offline (not loaded) (possibly renumbered: FC15)\n"),
        "{}",
        r.text
    );
    assert!(
        r.text
            .contains("FC15\tonly upload (to recover) (possibly renumbered: FC5)\n"),
        "{}",
        r.text
    );
}
