//! The import of a build on `ops::tests::studio::Studio`: what it asks STEP 7 in which order,
//! its log and its summary. Made-up builds, no real project.

use super::*;
use crate::ops::tests::studio::{Studio, program};
use crate::ops::write_build::log::{self, Line};
use sclbench_stamps::Kind;
use serde_json::Value;

mod stamps_unit;

/// A build folder with its files, the paths of the projects around it.
struct Build {
    root: PathBuf,
    req: ImportRequest,
}

const PANE: &str = "Compile: plant\\S7 Program\\Sources Files\\SOURCE\nE Ln 000002 Col 001: Unknown keyword.\nCompiler result: 1 Error(s), 0 Warning(s)\n";

impl Build {
    fn new(tag: &str, order: &str, files: &[(&str, &str)]) -> Build {
        let root = std::env::temp_dir().join(format!("s7daemon-ib-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let plc = root.join("out").join("plc1");
        std::fs::create_dir_all(&plc).unwrap();
        std::fs::write(plc.join(ORDER), order).unwrap();
        for (name, text) in files {
            let path = plc.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let mut req = ImportRequest::new(root.join("copy"), plc);
        // `--remove-first`: a block removed before its source compiles
        req.compile_over = false;
        Build { root, req }
    }

    fn original(&mut self, s7: &mut Studio, blocks: &[&str]) {
        let path = self.root.join("orig");
        s7.project(&path, "S7 Program", blocks);
        self.req.original = Some(path);
    }

    fn other(&mut self, s7: &mut Studio, blocks: &[&str]) {
        let path = self.root.join("up");
        s7.project(&path, "S7 Program", blocks);
        self.req.other = Some(path);
    }

    fn run(&self, s7: &mut Studio) -> Ran {
        let report = run(&self.req, s7);
        let text = std::fs::read_to_string(self.req.build.join(IMPORT_LOG)).unwrap();
        let log = text.lines().map(|l| l[9..].to_string()).collect();
        let json = std::fs::read_to_string(self.req.build.join(IMPORT_JSON)).unwrap();
        Ran {
            report,
            log,
            raw_log: text,
            json: serde_json::from_str(&json).unwrap(),
        }
    }
}

impl Drop for Build {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

struct Ran {
    report: ImportReport,
    /// The log's lines without their time.
    log: Vec<String>,
    raw_log: String,
    json: Value,
}

impl Ran {
    fn said(&self, line: &str) -> bool {
        self.log.iter().any(|l| l == line)
    }

    /// `import.json`'s blocks: item, verb, outcome.
    fn blocks(&self) -> Vec<(String, String, String)> {
        let s = |v: &Value| v.as_str().unwrap().to_string();
        (self.json["blocks"].as_array().unwrap().iter())
            .map(|b| (s(&b["item"]), s(&b["verb"]), s(&b["outcome"])))
            .collect()
    }

    fn note(&self, item: &str) -> String {
        let b = self.json["blocks"].as_array().unwrap().iter();
        let found = b.clone().find(|b| b["item"] == item).unwrap();
        found["note"].as_str().unwrap().to_string()
    }
}

fn triples(t: &[(&str, &str, &str)]) -> Vec<(String, String, String)> {
    (t.iter())
        .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
        .collect()
}

const FB5: &str = "FUNCTION_BLOCK FB5\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n";
const FC6: &str = "FUNCTION FC6 : VOID\r\nBEGIN\r\nEND_FUNCTION\r\n";
const FC5: &str = "FUNCTION FC5 : VOID\r\nBEGIN\r\nEND_FUNCTION\r\n";
const DB5: &str = "DATA_BLOCK DB 5\r\n FB 5\r\nBEGIN\r\nEND_DATA_BLOCK\r\n";
const FB1: &str = "FUNCTION_BLOCK FB1\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n";
const SDF: &str = "\"Motor               \",\"FB      5   \",\"FB      5   \",\"\"\r\n";

/// Only kept code blocks `project stamps` finds in a time stamp conflict are compiled again
/// from STEP 7's generated source; one compiled to another block goes back from the original
/// and stays in the conflict list, an unconflicted copy is not asked for a source.
#[test]
fn conflicted_kept_code_blocks_compiled_again() {
    let order = "FC1\tcopy\r\nFC2\tcopy\r\nFC3\tcopy\r\nFC7\tcopy\r\nFC6\tfc6.scl\r\n";
    let sdf = "\"Six                 \",\"FC      6   \",\"FC      6   \",\"\"\r\n";
    let mut b = Build::new("restamp", order, &[("fc6.scl", FC6), ("Symbols.sdf", sdf)]);
    let all = ["FC1", "FC2", "FC3", "FC6", "FC7"];
    let mut s7 = Studio::new(&all);
    s7.blocks.insert("FC3".into(), true);
    s7.drift.insert("FC2".into());
    s7.deps = BTreeMap::from([
        ("FC1".into(), vec![("FC6".into(), Kind::Call)]),
        ("FC2".into(), vec![("FC6".into(), Kind::Call)]),
    ]);
    b.original(&mut s7, &all);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    let tail: Vec<&str> = s7.calls.iter().map(String::as_str).skip(4).collect();
    assert_eq!(
        tail,
        [
            "generate FC1 FC2",
            "add restamp",
            "compile restamp",
            "remove source restamp",
            "copy from orig/S7 Program: FC2",
        ],
        "{:?}",
        s7.calls
    );
    for line in [
        "FC2 restamp: compiled to another block (code 3->5 at 0), its original back",
        "restamp: 1 of 2 conflicted blocks compiled again, 1 back from the original",
        "stamps: 1 conflicts remain (0 also in original, 1 new; in conflict: FC2)",
    ] {
        assert!(ran.said(line), "{line}\n{}", ran.raw_log);
    }
    assert_eq!(ran.report.counts.recompiled, 1);
    assert_eq!(ran.report.counts.in_conflict, ["FC2"]);
    assert_eq!(ran.json["in_conflict"], serde_json::json!(["FC2"]));
}

/// A generated source that writes nothing in the batch is compiled alone; one that writes
/// nothing alone stays as it was and in conflict.
#[test]
fn a_kept_block_whose_source_writes_none() {
    let order = "FC1\tcopy\r\nFC2\tcopy\r\nFC6\tfc6.scl\r\n";
    let mut b = Build::new("restamp-none", order, &[("fc6.scl", FC6)]);
    let all = ["FC1", "FC2", "FC6"];
    let mut s7 = Studio::new(&all);
    let good = "FUNCTION FC 1 : VOID\r\nBEGIN\r\nNETWORK\r\n      UC FC 6\r\nEND_FUNCTION\r\n";
    s7.gen_text.insert("FC1".into(), good.into());
    let bad = "FUNCTION FC 2 : VOID\r\nBEGIN\r\nNETWORK\r\n      CC FC6\r\nNOT_COMPILED\r\nEND_FUNCTION\r\n";
    s7.gen_text.insert("FC2".into(), bad.into());
    s7.deps = BTreeMap::from([
        ("FC1".into(), vec![("FC6".into(), Kind::Call)]),
        ("FC2".into(), vec![("FC6".into(), Kind::Call)]),
    ]);
    b.original(&mut s7, &all);
    let ran = b.run(&mut s7);
    let tail: Vec<&str> = s7.calls.iter().map(String::as_str).skip(3).collect();
    assert_eq!(
        tail,
        [
            "generate FC1 FC2",
            "add restamp",
            "compile restamp",
            "remove source restamp",
            "add restamp_FC1",
            "compile restamp_FC1",
            "remove source restamp_FC1",
            "add restamp_FC2",
            "compile restamp_FC2",
            "remove source restamp_FC2",
        ],
        "{:?}",
        s7.calls
    );
    for line in [
        "FC2 restamp: its generated source wrote no block",
        "restamp: 1 of 2 conflicted blocks compiled again, 0 back from the original",
        "stamps: 1 conflicts remain (0 also in original, 1 new; in conflict: FC2)",
    ] {
        assert!(ran.said(line), "{line}\n{}", ran.raw_log);
    }
    assert_eq!(ran.report.counts.recompiled, 1);
    assert_eq!(ran.report.counts.in_conflict, ["FC2"]);
}

/// Conflicted instance and global DBs are compiled from STEP 7's generated DB source (values
/// and layout kept), not recreated from their FB; one whose values come out other goes back
/// from the original; an unconflicted DB is not asked for.
#[test]
fn conflicted_dbs_are_generated_not_recreated() {
    let order =
        "DB1\tcopy\r\nDB2\tcopy\r\nDB3\tcopy\r\nDB4\tcopy\r\nFB1\tfb1.scl\r\nUDT1\tudt1.scl\r\n";
    let db = |n: u32| format!("DATA_BLOCK DB {n}\r\nBEGIN\r\n  x := {n};\r\nEND_DATA_BLOCK\r\n");
    let files = [
        ("db1.awl", db(1)),
        ("db2.awl", db(2)),
        ("db3.awl", db(3)),
        ("db4.awl", db(4)),
        ("fb1.scl", FB1.to_string()),
        (
            "udt1.scl",
            "TYPE UDT1\r\nSTRUCT\r\n  x : INT;\r\nEND_STRUCT\r\nEND_TYPE\r\n".into(),
        ),
    ];
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (*a, b.as_str())).collect();
    let mut b = Build::new("restamp-db", order, &refs);
    let all = ["DB1", "DB2", "DB3", "DB4", "FB1", "UDT1"];
    let mut s7 = Studio::new(&all);
    s7.moves = BTreeSet::from(["DB1".into(), "DB2".into(), "DB3".into()]);
    s7.drift.insert("DB3".into());
    for n in 1..=4 {
        s7.gen_text.insert(format!("DB{n}"), db(n));
    }
    s7.deps = BTreeMap::from([
        ("DB1".into(), vec![("FB1".into(), Kind::Instance)]),
        ("DB2".into(), vec![("UDT1".into(), Kind::Udt)]),
        ("DB3".into(), vec![("UDT1".into(), Kind::Udt)]),
    ]);
    b.original(&mut s7, &all);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    let tail: Vec<&str> = s7.calls.iter().map(String::as_str).skip(3).collect();
    assert_eq!(
        tail,
        [
            "generate DB1 DB2 DB3",
            "remove DB1 DB2 DB3",
            "add restamp",
            "compile restamp",
            "remove source restamp",
            "copy from orig/S7 Program: DB3",
        ],
        "{:?}",
        s7.calls
    );
    for line in [
        "restamp: old DBs removed before their generated sources compile (their values are in the generated text): DB1 DB2 DB3",
        "DB3 restamp: compiled to another block (code 3->5 at 0), its original back",
        "restamp: 2 of 3 conflicted blocks compiled again, 1 back from the original",
        "stamps: 1 conflicts remain (0 also in original, 1 new; in conflict: DB3)",
    ] {
        assert!(ran.said(line), "{line}\n{}", ran.raw_log);
    }
    assert_eq!(ran.report.counts.recompiled, 2);
    assert_eq!(ran.report.counts.in_conflict, ["DB3"]);
    assert_eq!(
        ran.report.counts.conflict_reasons["DB3"],
        "compiled to another block (code 3->5 at 0), its original back"
    );
    assert_eq!(
        ran.json["conflict_reasons"]["DB3"],
        "compiled to another block (code 3->5 at 0), its original back"
    );
}

/// A DB whose generated source writes no block after its old block was removed goes back from
/// the original and stays in conflict with that reason in the log and `import.json`.
#[test]
fn a_db_whose_generated_source_writes_none_goes_back_with_reason() {
    let order = "DB1\tcopy\r\nFB1\tfb1.scl\r\n";
    let mut b = Build::new("restamp-db-none", order, &[("fb1.scl", FB1)]);
    let all = ["DB1", "FB1"];
    let mut s7 = Studio::new(&all);
    s7.gen_text.insert(
        "DB1".into(),
        "DATA_BLOCK DB 1\r\nBEGIN\r\nNOT_COMPILED\r\nEND_DATA_BLOCK\r\n".into(),
    );
    s7.deps = BTreeMap::from([("DB1".into(), vec![("FB1".into(), Kind::Instance)])]);
    b.original(&mut s7, &all);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    let tail: Vec<&str> = s7.calls.iter().map(String::as_str).skip(3).collect();
    assert_eq!(
        tail,
        [
            "generate DB1",
            "remove DB1",
            "add restamp",
            "compile restamp",
            "remove source restamp",
            "copy from orig/S7 Program: DB1",
        ],
        "{:?}",
        s7.calls
    );
    let why =
        "its generated source wrote no block after its old block was removed, its original back";
    assert!(ran.said(&format!("DB1 restamp: {why}")), "{}", ran.raw_log);
    assert_eq!(ran.report.counts.in_conflict, ["DB1"]);
    assert_eq!(ran.report.counts.conflict_reasons["DB1"], why);
    assert_eq!(ran.json["conflict_reasons"]["DB1"], why);
}

/// SCL blocks are marked by their language without asking GenerateSource; a block STEP 7
/// answers E_FAIL for is no error either: both stay in conflict and are listed in import.json.
#[test]
fn scl_and_e_fail_blocks_stay_in_conflict() {
    let order = "OB1\tcopy\r\nFC3\tcopy\r\nOB10\tcopy\r\nFB1\tfb1.scl\r\n";
    let mut b = Build::new("restamp-efail", order, &[("fb1.scl", FB1)]);
    let all = ["OB1", "FC3", "OB10", "FB1"];
    let mut s7 = Studio::new(&all);
    s7.blocks.insert("FC3".into(), true);
    s7.fail_gen.insert("OB10".into());
    s7.gen_text.insert(
        "OB1".into(),
        "ORGANIZATION_BLOCK OB1\r\nBEGIN\r\nEND_ORGANIZATION_BLOCK\r\n".into(),
    );
    s7.deps = BTreeMap::from([
        ("OB1".into(), vec![("FB1".into(), Kind::Call)]),
        ("FC3".into(), vec![("FB1".into(), Kind::Call)]),
        ("OB10".into(), vec![("FB1".into(), Kind::Call)]),
    ]);
    b.original(&mut s7, &all);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(ran.report.counts.failed.len(), 0);
    assert!(
        s7.calls.iter().any(|c| c == "generate OB1 OB10"),
        "{:?}",
        s7.calls
    );
    assert!(
        !s7.calls
            .iter()
            .any(|c| c.contains("FC3") && c.starts_with("generate"))
    );
    for line in [
        "restamp: 1 conflicted blocks compiled from SCL stay in conflict: FC3",
        "restamp: no source generated for 1 conflicted blocks (E_FAIL): OB10",
        "restamp: 1 of 1 conflicted blocks compiled again, 0 back from the original",
        "stamps: 2 conflicts remain (0 also in original, 2 new; in conflict: FC3 OB10)",
    ] {
        assert!(ran.said(line), "{line}\n{}", ran.raw_log);
    }
    assert_eq!(ran.report.counts.recompiled, 1);
    assert_eq!(ran.report.counts.in_conflict, ["FC3", "OB10"]);
    assert_eq!(ran.json["in_conflict"], serde_json::json!(["FC3", "OB10"]));
    assert_eq!(
        ran.report.counts.conflict_reasons["FC3"],
        "compiled from SCL (BLKLANG=4): STEP 7 generates no source for it"
    );
    assert_eq!(
        ran.json["conflict_reasons"]["FC3"],
        "compiled from SCL (BLKLANG=4): STEP 7 generates no source for it"
    );
    assert_eq!(
        ran.report.counts.conflict_reasons["OB10"],
        "GenerateSource failed (E_FAIL): STEP 7 generates no source for it"
    );
    assert_eq!(
        ran.json["conflict_reasons"]["OB10"],
        "GenerateSource failed (E_FAIL): STEP 7 generates no source for it"
    );
}

/// A copied OB or FC compiled from SCL (`BLKLANG = 4`) is never asked for a generated source,
/// both stay in conflict and `import.json` names the language as the reason.
#[test]
fn scl_ob_and_fc_are_not_asked_for_a_generated_source() {
    let order = "OB1\tcopy\r\nFC132\tcopy\r\nFB1\tfb1.scl\r\n";
    let mut b = Build::new("restamp-scl-ob", order, &[("fb1.scl", FB1)]);
    let all = ["OB1", "FC132", "FB1"];
    let mut s7 = Studio::new(&all);
    s7.blocks.insert("OB1".into(), true);
    s7.blocks.insert("FC132".into(), true);
    s7.deps = BTreeMap::from([
        ("OB1".into(), vec![("FB1".into(), Kind::Call)]),
        ("FC132".into(), vec![("FB1".into(), Kind::Call)]),
    ]);
    b.original(&mut s7, &all);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert!(
        !s7.calls.iter().any(|c| c.starts_with("generate")),
        "{:?}",
        s7.calls
    );
    for line in [
        "restamp: 2 conflicted blocks compiled from SCL stay in conflict: FC132 OB1",
        "stamps: 2 conflicts remain (0 also in original, 2 new; in conflict: FC132 OB1)",
    ] {
        assert!(ran.said(line), "{line}\n{}", ran.raw_log);
    }
    let why = "compiled from SCL (BLKLANG=4): STEP 7 generates no source for it";
    assert_eq!(ran.report.counts.in_conflict, ["FC132", "OB1"]);
    for b in ["FC132", "OB1"] {
        assert_eq!(ran.report.counts.conflict_reasons[b], why);
        assert_eq!(ran.json["conflict_reasons"][b], why);
    }
}

/// The pass also runs on a patch order (`--order-file patch.txt`) with no source of the
/// conflicted copied block, and removes its conflict by compiling STEP 7's generated source.
#[test]
fn a_patch_order_conflict_is_restamped() {
    let order = "OB1\tcopy\r\nFB1\tfb1.scl\r\n";
    let mut b = Build::new("restamp-patch", order, &[("fb1.scl", FB1)]);
    std::fs::write(b.req.build.join("patch.txt"), order).unwrap();
    b.req.order_file = "patch.txt".into();
    b.req.compile_over = true;
    let all = ["OB1", "FB1"];
    let mut s7 = Studio::new(&all);
    s7.moves.insert("FB1".into());
    s7.gen_text.insert(
        "OB1".into(),
        "ORGANIZATION_BLOCK OB1\r\nBEGIN\r\nEND_ORGANIZATION_BLOCK\r\n".into(),
    );
    s7.deps = BTreeMap::from([("OB1".into(), vec![("FB1".into(), Kind::Call)])]);
    b.original(&mut s7, &all);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert!(
        s7.calls.iter().any(|c| c == "generate OB1"),
        "{:?}",
        s7.calls
    );
    assert!(ran.said("stamps: 0 conflicts remaining"), "{}", ran.raw_log);
    assert!(ran.report.counts.in_conflict.is_empty());
    assert_eq!(ran.report.counts.recompiled, 1);
}

/// With `--no-restamp` a conflicted copy is left as it is and only reported.
#[test]
fn without_restamp_conflicts_are_reported() {
    let order = "FC1\tcopy\r\nFC6\tfc6.scl\r\n";
    let mut b = Build::new("restamp-off", order, &[("fc6.scl", FC6)]);
    b.req.restamp = false;
    let all = ["FC1", "FC6"];
    let mut s7 = Studio::new(&all);
    s7.deps = BTreeMap::from([("FC1".into(), vec![("FC6".into(), Kind::Call)])]);
    b.original(&mut s7, &all);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert!(!s7.calls.iter().any(|c| c.starts_with("generate")));
    assert!(
        ran.said("stamps: 1 conflicts remain (0 also in original, 1 new; in conflict: FC1)"),
        "{}",
        ran.raw_log
    );
    assert_eq!(ran.report.counts.in_conflict, ["FC1"]);
    assert_eq!(ran.json["in_conflict"], serde_json::json!(["FC1"]));
    assert_eq!(
        ran.report.counts.conflict_reasons["FC1"],
        "restamp is off (--no-restamp)"
    );
    assert_eq!(
        ran.json["conflict_reasons"]["FC1"],
        "restamp is off (--no-restamp)"
    );
}

/// A fresh copy STEP 7 does not list yet goes into the list first, as `ops::import_build` adds it.
#[test]
fn a_copy_not_listed_is_added() {
    let order = "FC6\tfc6.scl\r\n";
    let b = Build::new("listed", order, &[("fc6.scl", FC6)]);
    let mut s7 = Studio::new(&["FC6"]);
    s7.unlisted = true;
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(s7.calls.first().map(String::as_str), Some("list"));
    assert!(ran.said("registered C:\\copy in STEP 7's project list (it was missing)"));
}

/// By default a source compiles over its block (no removal before), and a block whose code
/// stamp did not move was not written: it goes and its original comes back, as a failure.
#[test]
fn sources_compile_over_their_blocks() {
    let order = "FB5\tfb5.scl\r\nFC6\tfc6.scl\r\n";
    let files = [
        ("fb5.scl", FB5),
        ("fc6.scl", "FUNCTION FC6 : VOID\r\nNOT_COMPILED\r\n"),
    ];
    let mut b = Build::new("over", order, &files);
    b.req.compile_over = true;
    let mut s7 = Studio::new(&["FB5", "FC6"]);
    b.original(&mut s7, &["FB5", "FC6"]);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 1, "{}", ran.raw_log);
    assert_eq!(
        (ran.json["compiled"].clone(), ran.json["failed"].clone()),
        (1.into(), 1.into())
    );
    let removed: Vec<&String> = s7
        .calls
        .iter()
        .filter(|c| c.starts_with("remove ") && !c.starts_with("remove source"))
        .collect();
    assert_eq!(removed, ["remove FC6"], "{:?}", s7.calls);
    let at = |c: &str| s7.calls.iter().position(|x| x == c).unwrap();
    assert!(at("remove FC6") > at("compile batch001"), "{:?}", s7.calls);
    assert!(
        ran.raw_log
            .contains("FC6 FAILED (fc6.scl): no block written"),
        "{}",
        ran.raw_log
    );
    assert!(
        s7.calls
            .contains(&"copy from orig/S7 Program: FC6".to_string()),
        "{:?}",
        s7.calls
    );
}

/// A DB compiled over itself keeps its interface stamp; one whose source names a UDT that got
/// a new interface is compiled again into a gap, one naming none stays as it is.
#[test]
fn a_db_of_a_changed_udt_compiled_again() {
    let order = "UDT1\tudt1.awl\r\nDB2\tdb2.awl\r\nDB3\tdb3.awl\r\n";
    let udt = "TYPE UDT 1\r\nSTRUCT\r\n a : INT;\r\nEND_STRUCT;\r\nEND_TYPE\r\n";
    let db =
        |n: u32, of: &str| format!("DATA_BLOCK DB {n}\r\n {of}\r\nBEGIN\r\nEND_DATA_BLOCK\r\n");
    let (db2, db3) = (db(2, "UDT 1"), db(3, "STRUCT a : INT; END_STRUCT"));
    let files = [
        ("udt1.awl", udt),
        ("db2.awl", db2.as_str()),
        ("db3.awl", db3.as_str()),
    ];
    let mut b = Build::new("derived", order, &files);
    b.req.compile_over = true;
    let mut s7 = Studio::new(&["UDT1", "DB2", "DB3"]);
    s7.moves.insert("UDT1".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    let after: Vec<&str> = (s7.calls.iter())
        .skip_while(|c| !c.starts_with("compile batch"))
        .skip(1)
        .map(String::as_str)
        .collect();
    let want = [
        "remove DB2",
        "add derived",
        "compile derived",
        "remove source derived",
    ];
    assert!(after.starts_with(&want), "{:?}", s7.calls);
    assert!(
        ran.said("DB2 compiled again into a gap: UDT1 has a new interface"),
        "{}",
        ran.raw_log
    );
    assert!(
        !s7.calls
            .iter()
            .any(|c| c.contains("DB3") && c.starts_with("remove")),
        "{:?}",
        s7.calls
    );
}

/// Multiple stale DBs are removed and compiled in one batch; if the batch source fails,
/// each unwritten DB falls back to compiling alone (`derived_<DB>`).
#[test]
fn stale_dbs_batch_and_fallback_one_by_one() {
    let order = "UDT1\tudt1.awl\r\nDB2\tdb2.awl\r\nDB4\tdb4.awl\r\n";
    let udt = "TYPE UDT 1\r\nSTRUCT\r\n a : INT;\r\nEND_STRUCT;\r\nEND_TYPE\r\n";
    let db = |n: u32| format!("DATA_BLOCK DB {n}\r\n UDT 1\r\nBEGIN\r\nEND_DATA_BLOCK\r\n");
    let (db2, db4) = (db(2), db(4));
    let files = [
        ("udt1.awl", udt),
        ("db2.awl", db2.as_str()),
        ("db4.awl", db4.as_str()),
    ];

    // 1. Batch succeeds: one remove_blocks + one compile_text("derived").
    let mut b = Build::new("derived-batch", order, &files);
    b.req.compile_over = true;
    let mut s7 = Studio::new(&["UDT1", "DB2", "DB4"]);
    s7.moves.insert("UDT1".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    let after: Vec<&str> = (s7.calls.iter())
        .skip_while(|c| !c.starts_with("compile batch"))
        .skip(1)
        .map(String::as_str)
        .collect();
    let want = [
        "remove DB2 DB4",
        "add derived",
        "compile derived",
        "remove source derived",
    ];
    assert!(after.starts_with(&want), "{:?}", s7.calls);
    assert!(
        !s7.calls.iter().any(|c| c.contains("derived_DB")),
        "{:?}",
        s7.calls
    );
    assert!(ran.said("DB2 compiled again into a gap: UDT1 has a new interface"));
    assert!(ran.said("DB4 compiled again into a gap: UDT1 has a new interface"));

    // 2. Batch source refused: falls back to per-DB derived_<DB>.
    let mut b2 = Build::new("derived-fallback", order, &files);
    b2.req.compile_over = true;
    let mut s7_fb = Studio::new(&["UDT1", "DB2", "DB4"]);
    s7_fb.moves.insert("UDT1".into());
    s7_fb.refused_names.insert("derived".into());
    let ran_fb = b2.run(&mut s7_fb);
    assert_eq!(ran_fb.report.exit_code(), 0, "{}", ran_fb.raw_log);
    let after_fb: Vec<&str> = (s7_fb.calls.iter())
        .skip_while(|c| !c.starts_with("compile batch"))
        .skip(1)
        .map(String::as_str)
        .collect();
    let want_fb = [
        "remove DB2 DB4",
        "add derived refused",
        "add derived_DB2",
        "compile derived_DB2",
        "remove source derived_DB2",
        "add derived_DB4",
        "compile derived_DB4",
        "remove source derived_DB4",
    ];
    assert!(after_fb.starts_with(&want_fb), "{:?}", s7_fb.calls);
    assert!(ran_fb.said("DB2 compiled again into a gap: UDT1 has a new interface"));
    assert!(ran_fb.said("DB4 compiled again into a gap: UDT1 has a new interface"));
}

/// Every verb of a first import in its place: the table first, the library block, the
/// generated source, the SCL sources as one batch, a `restore` between them, the originals of
/// the generated block, the library block and the instance DB marked `original` back at the end.
#[test]
fn a_build_in_order() {
    let order = "SFC20\tlibrary\r\nUDT1\tcopy\r\nFC2\tgenerate\r\nFB5\tfb5_Motor.scl\r\n\
                 FC6\tfc6.scl\r\nDB5\tdb5.awl\toriginal\r\nFC9\trestore\r\nnames\tFB5\tx\r\n";
    let files = [
        ("fb5_Motor.scl", FB5),
        ("fc6.scl", FC6),
        ("db5.awl", DB5),
        ("Symbols.sdf", SDF),
    ];
    let mut b = Build::new("order", order, &files);
    let all = ["SFC20", "UDT1", "FC2", "FB5", "FC6", "DB5", "FC9"];
    let mut s7 = Studio::new(&all);
    s7.library.insert("SFC20".into());
    b.original(&mut s7, &all);
    let ran = b.run(&mut s7);
    assert_eq!(
        s7.calls,
        [
            "symbols 2",
            "copy from the Standard Library: SFC20",
            "generate FC2",
            "add gen_FC2",
            "remove FC2",
            "compile gen_FC2",
            "add batch001",
            "remove FB5 FC6",
            "compile batch001",
            "copy from orig/S7 Program: FC9",
            "add db5",
            "remove DB5",
            "compile db5",
            "copy from orig/S7 Program: SFC20 FC2 DB5",
        ]
    );
    assert_eq!(
        ran.blocks(),
        triples(&[
            ("SFC20", "library", "put-back"),
            ("UDT1", "copy", "kept"),
            ("FC2", "generate", "put-back"),
            ("FB5", "source", "compiled"),
            ("FC6", "source", "compiled"),
            ("FC9", "restore", "put-back"),
            ("DB5", "source", "put-back"),
        ])
    );
    let c = &ran.report.counts;
    assert_eq!((c.compiled, c.failed.len(), c.kept), (3, 0, 4));
    assert_eq!(ran.report.exit_code(), 0);
    for line in [
        "symbols imported (3 new)",
        "program S7 Program: 7 of 7 blocks of the build there",
        "SFC20 copied from the Standard Library",
        "FC2 generated: ok",
        "batch batch001 of 2: ok, not written 0",
        "FB5 ok (fb5_Motor.scl)",
        "FC9 restored; the original block copied back",
        "DB5 original put back",
        "compiled 3, failed 0, kept 4",
    ] {
        assert!(ran.said(line), "{line}: {:#?}", ran.log);
    }
    // the batch keeps both sources, one after the other
    let batch = std::fs::read_to_string(b.req.build.join("batch/batch001.scl")).unwrap();
    assert_eq!(batch, format!("{FB5}\r\n{FC6}\r\n"));
}

/// An `original` line compiles its source and puts the original back; when
/// the two differ, the log and import.json say the block was put back and
/// differs from what the source gave.
#[test]
fn a_differing_source_put_back_is_reported_in_the_log_and_summary() {
    let order = "DB5\tdb5.awl\toriginal\r\n";
    let files = [("db5.awl", DB5), ("Symbols.sdf", SDF)];
    let mut b = Build::new("putback-diff", order, &files);
    let mut s7 = Studio::new(&["DB5"]);
    s7.differs_from_source.insert("DB5".into());
    b.original(&mut s7, &["DB5"]);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    let line = "DB5 original put back; differs from what the source gave";
    assert!(ran.said(line), "{line}: {:#?}", ran.log);
    assert_eq!(
        ran.note("DB5"),
        "original put back; differs from what the source gave"
    );
    let json = &ran.json["blocks"][0];
    assert_eq!(json["outcome"], "put-back");
}

/// `import.json` in the form `sclbench runs add --from` and `build --patch` read, and the log in
/// the forms `write_build::log` follows while a write runs.
#[test]
fn the_summary_and_the_log_as_their_readers_take_them() {
    let order = "FB5\tfb5.scl\r\nFC6\tfc6.scl\r\n";
    let files = [
        ("fb5.scl", FB5),
        ("fc6.scl", "FUNCTION FC6 : VOID\r\nNOT_COMPILED\r\n"),
    ];
    let b = Build::new("json", order, &files);
    let mut s7 = Studio::new(&["FB5", "FC6"]);
    let ran = b.run(&mut s7);
    let j = &ran.json;
    assert_eq!(j["kind"], "import");
    assert_eq!(j["build"], b.req.build.display().to_string());
    assert_eq!(j["project"], b.req.project.display().to_string());
    for key in ["started", "finished"] {
        let t = j[key].as_str().unwrap();
        assert!(
            t.len() == 20 && t.ends_with('Z') && t.as_bytes()[10] == b'T',
            "{t}"
        );
    }
    assert_eq!(
        (&j["compiled"], &j["failed"], &j["kept"]),
        (&1.into(), &1.into(), &0.into())
    );
    assert_eq!(j["dropped"], 0);
    assert!(j.get("error").is_none());
    let lines: Vec<Line> = ran.raw_log.lines().map(log::parse).collect();
    assert!(lines.contains(&Line::Compiled("FB5".into())), "{lines:?}");
    assert!(lines.contains(&Line::Batch {
        name: "batch001".into(),
        sources: 2
    }));
    assert!(
        lines
            .iter()
            .any(|l| matches!(l, Line::Failed { block, .. } if block == "FC6"))
    );
    assert!(lines.contains(&Line::Summary {
        compiled: 1,
        failed: 1,
        kept: 0
    }));
    assert_eq!(ran.log.last().unwrap(), "failed: FC6");
    assert_eq!(ran.report.exit_code(), 1);
}

/// A generated block STEP 7 gives no source of (`E_FAIL`) and one compiled from SCL (not even
/// asked) compile from the build's declarations; one without declarations is kept as it is, as
/// is one the project lacks; without an original the generated ones stay as compiled and are
/// asked from STEP 7 even with build declarations.
#[test]
fn generated_sources_from_the_declarations() {
    let order =
        "FC2\tgenerate\r\nFB7\tgenerate\r\nFC3\tgenerate\r\nFC4\tgenerate\r\nFC8\tfc8.scl\r\n";
    let files = [
        ("decl/FC2.txt", "VAR_INPUT\r\n  a : BOOL ;\r\nEND_VAR"),
        ("decl/FC2.ret", "INT"),
        ("decl/FB7.txt", "VAR\r\n  n : INT ;\r\nEND_VAR"),
        (
            "fc8.scl",
            "FUNCTION FC8 : VOID\r\nBEGIN\r\nEND_FUNCTION\r\n",
        ),
    ];
    let b = Build::new("decl", order, &files);
    let mut s7 = Studio::new(&["FC2", "FB7", "FC3", "FC8"]);
    s7.blocks.insert("FB7".into(), true);
    s7.fail_gen.extend(["FC2".to_string(), "FC3".to_string()]);
    let ran = b.run(&mut s7);
    // FB7 is compiled from SCL; FC2 has no original to be put back from, so STEP 7 is asked
    assert_eq!(s7.calls[0], "generate FC2 FC3");
    let fb7 = std::fs::read_to_string(b.req.build.join("generated/FB7.awl")).unwrap();
    assert!(fb7.starts_with("FUNCTION_BLOCK FB 7\r\n"), "{fb7}");
    let fc2 = std::fs::read_to_string(b.req.build.join("generated/FC2.awl")).unwrap();
    assert!(fc2.starts_with("FUNCTION FC 2 : INT\r\n"), "{fc2}");
    for line in [
        "FC2 generated: no source generated: E_FAIL; written from the build's declarations, the body empty",
        &format!(
            "FB7 generated: {}; written from the build's declarations, the body empty",
            generated::FROM_SCL
        ),
        "FC4 generated: not in the project",
        "batch batch001 of 2: ok, not written 0",
        "FC2 stays as compiled from its generated source (no --original to put back)",
    ] {
        assert!(ran.said(line), "{line}: {:#?}", ran.log);
    }
    assert!(
        ran.note("FC3").starts_with(
            "generated: no source generated: E_FAIL, and the build has no declarations for it"
        ),
        "{}",
        ran.note("FC3")
    );
    assert_eq!(
        ran.blocks(),
        triples(&[
            // the batch's blocks recorded when it compiles, after the lines kept as they are
            ("FC3", "generate", "kept"),
            ("FC4", "generate", "kept"),
            ("FC2", "generate", "kept"),
            ("FB7", "generate", "kept"),
            ("FC8", "source", "compiled"),
        ])
    );
    let c = &ran.report.counts;
    assert_eq!((c.compiled, c.failed.len(), c.kept), (1, 0, 4));
}

/// A local `--original` whose `Global\Language` starts with a language STEP 7 has not
/// installed cannot be added by STEP 7 at copy-back time (`Projects.Add` refuses it): the
/// import copies it to a staging folder, fixes the copy's language before any compile, and
/// puts the block back from that copy; the original keeps its file.
#[test]
fn a_local_original_with_an_uninstalled_language_is_copied_and_fixed() {
    let russian = b"0\r\n1049\r\n204\r\n1251\r\n866\r\n\xd0\xf3\xf1\xf1\xea\xe8\xe9 (\xd0\xee\xf1\xf1\xe8\xff)\r\n";
    let order = "FC6\tfc6.scl\r\n";
    let files = [(
        "fc6.scl",
        "FUNCTION FC6 : VOID\r\nNOT_COMPILED\r\nEND_FUNCTION\r\n",
    )];
    let mut b = Build::new("orig-lang", order, &files);
    let orig = b.root.join("orig");
    std::fs::create_dir_all(orig.join("Global")).unwrap();
    std::fs::write(orig.join("Global/Language"), russian).unwrap();
    b.req.original = Some(orig.clone());
    let mut s7 = Studio::new(&["FC6"]);
    s7.pane = Some(PANE.into());
    s7.project(&orig, "S7 Program", &["FC6"]);
    let staged = super::staging::destination(&b.req.work(), "original", &orig);
    s7.project(&staged, "S7 Program", &["FC6"]);
    let ran = b.run(&mut s7);
    for line in [
        format!(
            "original {} needs a local copy whose Global\\Language starts with an installed language: copied locally to {} for STEP 7",
            orig.display(),
            staged.display()
        ),
        "FC6 FAILED (fc6.scl): no block written; compiler messages above; the original block copied back".into(),
    ] {
        assert!(ran.said(&line), "{line}\n{:#?}", ran.log);
    }
    let copy_line = format!(
        "original copy {}: Global\\Language in the copy starts with 1049 (",
        staged.display()
    );
    assert!(
        ran.log.iter().any(|l| l.starts_with(&copy_line)
            && l.ends_with("which STEP 7 has not installed: put English (1033) first")),
        "{:#?}",
        ran.log
    );
    assert_eq!(
        std::fs::read(orig.join("Global/Language")).unwrap(),
        russian,
        "the original is never written"
    );
    assert!(
        !staged.exists(),
        "the staged copy is removed after the import"
    );
}

/// An original whose language file cannot be read is said before any compile: the put-back
/// cannot work, and the import does not find out only at the end.
#[test]
fn an_original_that_cannot_be_put_back_is_said_before_the_compile() {
    let order = "FC6\tfc6.scl\r\n";
    let files = [(
        "fc6.scl",
        "FUNCTION FC6 : VOID\r\nNOT_COMPILED\r\nEND_FUNCTION\r\n",
    )];
    let mut b = Build::new("orig-bad", order, &files);
    let orig = b.root.join("orig");
    std::fs::create_dir_all(orig.join("Global")).unwrap();
    std::fs::write(orig.join("Global/Language"), b"not a language\r\n").unwrap();
    let mut s7 = Studio::new(&["FC6"]);
    s7.pane = Some(PANE.into());
    s7.project(&orig, "S7 Program", &["FC6"]);
    b.req.original = Some(orig);
    let ran = b.run(&mut s7);
    let warn = ran
        .log
        .iter()
        .position(|l| l.starts_with("WARNING the original cannot be put back from:"))
        .unwrap_or_else(|| panic!("{:#?}", ran.log));
    let failed = ran
        .log
        .iter()
        .position(|l| l.starts_with("FC6 FAILED"))
        .unwrap();
    assert!(warn < failed, "{:#?}", ran.log);
    assert_eq!(ran.report.counts.failed, ["FC6"]);
}

/// A batch that wrote some of its blocks: put back without the others, the one left compiled
/// alone (once more afresh when it writes nothing), its errors said, its original copied back.
#[test]
fn a_batch_that_wrote_some() {
    let order = "FB5\tfb5.scl\r\nFC6\tfc6.scl\r\nFC7\tfc7.scl\r\n";
    let files = [
        ("fb5.scl", FB5),
        (
            "fc6.scl",
            "FUNCTION FC6 : VOID\r\nNOT_COMPILED\r\nEND_FUNCTION\r\n",
        ),
        ("fc7.scl", "FUNCTION FC7 : VOID\r\nEND_FUNCTION\r\n"),
    ];
    let mut b = Build::new("part", order, &files);
    let mut s7 = Studio::new(&["FB5", "FC6", "FC7"]);
    s7.pane = Some(PANE.into());
    b.original(&mut s7, &["FB5", "FC6", "FC7"]);
    let ran = b.run(&mut s7);
    assert_eq!(
        s7.calls,
        [
            "add batch001",
            "remove FB5 FC6 FC7",
            "compile batch001",
            "remove source batch001",
            "add batch002",
            "add fc6",
            "compile fc6",
            "compile fc6 fresh",
            "copy from orig/S7 Program: FC6",
        ]
    );
    let part = std::fs::read_to_string(b.req.build.join("batch/batch002.scl")).unwrap();
    assert!(part.contains("FB5") && part.contains("FC7") && !part.contains("FC6"));
    assert!(
        ran.said("batch batch001 of 3: ok, not written 1"),
        "{:#?}",
        ran.log
    );
    let failed = ran
        .log
        .iter()
        .find(|l| l.starts_with("FC6 FAILED"))
        .unwrap();
    assert_eq!(
        failed,
        "FC6 FAILED (fc6.scl): no block written; compiler messages above; the original block copied back"
    );
    let error = ran
        .log
        .iter()
        .find(|l| l.starts_with("  FC6 error: "))
        .unwrap();
    assert!(error.contains("Unknown keyword"), "{error}");
    assert!(ran.note("FC6").contains("Unknown keyword"));
    assert_eq!(ran.report.counts.failed, ["FC6"]);
}

/// An STL batch with one block STEP 7 does not compile writes none and its error line names
/// no block: split in halves until the one that fails compiles alone.
#[test]
fn an_stl_batch_that_wrote_none_is_halved() {
    let db = |n: u32, body: &str| format!("DATA_BLOCK DB {n}\r\n{body}\r\nEND_DATA_BLOCK\r\n");
    let texts = [db(1, ""), db(2, ""), db(3, "NOT_COMPILED"), db(4, "")];
    let files: Vec<(String, &str)> = (texts.iter().enumerate())
        .map(|(i, t)| (format!("db{}.awl", i + 1), t.as_str()))
        .collect();
    let files: Vec<(&str, &str)> = files.iter().map(|(n, t)| (n.as_str(), *t)).collect();
    let order = "DB1\tdb1.awl\r\nDB2\tdb2.awl\r\nDB3\tdb3.awl\r\nDB4\tdb4.awl\r\n";
    let b = Build::new("halves", order, &files);
    let mut s7 = Studio::new(&[]);
    // an error line outside every block's range cannot name a block
    s7.pane = Some(PANE.replace("000002", "000999"));
    let ran = b.run(&mut s7);
    let compiles: Vec<&str> = (s7.calls.iter())
        .filter(|c| c.starts_with("compile "))
        .map(String::as_str)
        .collect();
    assert_eq!(
        compiles,
        [
            "compile batch001",
            "compile batch002",
            "compile batch003",
            "compile db3",
            "compile db3 fresh",
            "compile db4",
        ]
    );
    assert!(ran.said("batch batch001 of 4: ok, not written 4"));
    assert!(ran.said("DB3 FAILED (db3.awl): no block written; compiler messages above"));
    let error = ran
        .log
        .iter()
        .find(|l| l.starts_with("  DB3 error: "))
        .unwrap();
    assert!(error.contains("Unknown keyword"), "{error}");
    assert!(
        ran.note("DB3").contains("Unknown keyword"),
        "{}",
        ran.note("DB3")
    );
    assert_eq!(ran.report.counts.compiled, 3);
}

/// The compiler's messages of a failed source are said with their source line, and another
/// source's messages in the same editor pane are not taken.
#[test]
fn compiler_messages_show_their_source_line_and_ignore_another_source() {
    let order = "FC6\tfc6.scl\r\n";
    let files = [(
        "fc6.scl",
        "FUNCTION FC6 : VOID\r\nNOT_COMPILED\r\nEND_FUNCTION\r\n",
    )];
    let mut b = Build::new("pane-source-line", order, &files);
    let mut s7 = Studio::new(&["FC6"]);
    s7.pane = Some(
        "Compile: plant\\S7 Program\\Sources Files\\other\r\nE Ln 000002 Col 001: Other source error.\r\nCompile: plant\\S7 Program\\Sources Files\\SOURCE\r\nE Ln 000002 Col 002: Unknown keyword.\r\nCompiler result: 1 Error(s), 0 Warning(s)\r\n".into(),
    );
    b.original(&mut s7, &["FC6"]);
    let ran = b.run(&mut s7);
    assert!(
        ran.said("  FC6 error: L2:C2: Unknown keyword. [NOT_COMPILED]"),
        "{:#?}",
        ran.log
    );
    assert!(
        ran.note("FC6")
            .contains("L2:C2: Unknown keyword. [NOT_COMPILED]"),
        "{}",
        ran.note("FC6")
    );
    assert!(
        !ran.raw_log.contains("Other source error"),
        "{}",
        ran.raw_log
    );
}

/// A pane that holds only another source's messages leaves this source without any: the log
/// says so and none of the other source's text is taken.
#[test]
fn another_sources_pane_messages_are_not_taken() {
    let order = "FC6\tfc6.scl\r\n";
    let files = [(
        "fc6.scl",
        "FUNCTION FC6 : VOID\r\nNOT_COMPILED\r\nEND_FUNCTION\r\n",
    )];
    let mut b = Build::new("pane-other-only", order, &files);
    let mut s7 = Studio::new(&["FC6"]);
    s7.pane = Some(
        "Compile: plant\\S7 Program\\Sources Files\\other\r\nE Ln 000002 Col 001: Other source error.\r\nCompiler result: 1 Error(s), 0 Warning(s)\r\n".into(),
    );
    b.original(&mut s7, &["FC6"]);
    let ran = b.run(&mut s7);
    assert!(
        ran.said("  FC6 error pane: the compile pane holds no messages for source fc6"),
        "{:#?}",
        ran.log
    );
    assert!(
        ran.note("FC6")
            .contains("the compile pane holds no messages for source fc6"),
        "{}",
        ran.note("FC6")
    );
    assert!(
        !ran.raw_log.contains("Other source error"),
        "{}",
        ran.raw_log
    );
}

/// When STEP 7 leaves no readable error pane, the log says so and the import goes on.
#[test]
fn unread_error_pane_is_said_and_import_goes_on() {
    let order = "FC6\tfc6.scl\r\nFC7\tfc7.scl\r\n";
    let files = [
        (
            "fc6.scl",
            "FUNCTION FC6 : VOID\r\nNOT_COMPILED\r\nEND_FUNCTION\r\n",
        ),
        ("fc7.scl", "FUNCTION FC7 : VOID\r\nEND_FUNCTION\r\n"),
    ];
    let mut b = Build::new("pane-unread", order, &files);
    let mut s7 = Studio::new(&["FC6", "FC7"]);
    s7.pane = None;
    b.original(&mut s7, &["FC6", "FC7"]);
    let ran = b.run(&mut s7);
    assert!(
        ran.said("  FC6 error pane not read: STEP 7 gave no error pane for source fc6"),
        "{:#?}",
        ran.log
    );
    assert!(
        ran.note("FC6").contains("error pane not read"),
        "{}",
        ran.note("FC6")
    );
    assert!(ran.said("FC7 ok (fc7.scl)"), "{:#?}", ran.log);
    assert_eq!(ran.report.counts.compiled, 1);
    assert_eq!(ran.report.counts.failed, ["FC6"]);
}

/// A pane with many messages is capped per failed source, and the rest is counted.
#[test]
fn many_compiler_messages_are_capped() {
    let order = "FC6\tfc6.scl\r\n";
    let files = [(
        "fc6.scl",
        "FUNCTION FC6 : VOID\r\nNOT_COMPILED\r\nEND_FUNCTION\r\n",
    )];
    let mut b = Build::new("pane-cap", order, &files);
    let mut pane = "Compile: plant\\S7 Program\\Sources Files\\SOURCE\r\n".to_string();
    for n in 1..=40 {
        pane.push_str(&format!("E Ln 000002 Col {n:03}: Message number {n}.\r\n"));
    }
    pane.push_str("Compiler result: 40 Error(s), 0 Warning(s)\r\n");
    let mut s7 = Studio::new(&["FC6"]);
    s7.pane = Some(pane);
    b.original(&mut s7, &["FC6"]);
    let ran = b.run(&mut s7);
    let details: Vec<&String> = (ran.log.iter())
        .filter(|l| l.starts_with("  FC6 error: "))
        .collect();
    assert_eq!(details.len(), 21, "{details:#?}");
    assert!(
        ran.said("  FC6 error: 20 more compiler messages not listed"),
        "{:#?}",
        ran.log
    );
    assert!(
        ran.note("FC6")
            .contains("20 more compiler messages not listed"),
        "{}",
        ran.note("FC6")
    );
}

/// `E_FAIL` is tried again afresh; a compile that answers ok and writes nothing once more
/// afresh; every 40th compile starts the compiler afresh.
#[test]
fn the_compiler_started_afresh() {
    let fc = |n: usize| format!("FUNCTION FC{n} : VOID\r\nEND_FUNCTION\r\n");
    let db = |n: usize| format!("DATA_BLOCK DB {n}\r\nBEGIN\r\nEND_DATA_BLOCK\r\n");
    // kinds alternating: each source compiles alone
    let mut order = String::new();
    let mut texts = Vec::new();
    for n in 1..=41 {
        let (name, file, text) = match n % 2 {
            0 => (format!("DB{n}"), format!("db{n}.awl"), db(n)),
            _ => (format!("FC{n}"), format!("fc{n}.scl"), fc(n)),
        };
        order.push_str(&format!("{name}\t{file}\r\n"));
        texts.push((file, text));
    }
    let files: Vec<(&str, &str)> = texts
        .iter()
        .map(|(f, t)| (f.as_str(), t.as_str()))
        .collect();
    let b = Build::new("fresh", &order, &files);
    let mut s7 = Studio::new(&[]);
    s7.e_fail = 1;
    let ran = b.run(&mut s7);
    let compiles: Vec<&str> = (s7.calls.iter())
        .filter(|c| c.starts_with("compile "))
        .map(String::as_str)
        .collect();
    assert_eq!(
        compiles[..3],
        ["compile fc1", "compile fc1 fresh", "compile db2"]
    );
    // the 40th compile goes to a compiler started afresh, as Count-Compile counts first
    let fresh: Vec<&&str> = compiles[2..]
        .iter()
        .filter(|c| c.ends_with(" fresh"))
        .collect();
    assert_eq!(fresh, [&"compile db40 fresh"]);
    assert_eq!(ran.report.counts.compiled, 41);

    let b = Build::new("lie", "FC1\tfc1.scl\r\n", &[("fc1.scl", &fc(1))]);
    let mut s7 = Studio::new(&[]);
    s7.lie = 1;
    let ran = b.run(&mut s7);
    assert_eq!(s7.calls, ["add fc1", "compile fc1", "compile fc1 fresh"]);
    assert_eq!(ran.report.counts.compiled, 1);
}

/// A merged build: the other project's blocks first (UDTs, code, DBs), the one it lacks
/// failed; the generate-other block compiled from its generated source and put back from the
/// other project; the dropped block removed after every compile.
#[test]
fn a_merged_build() {
    let order = "# sclbench merge build: verbs copy, copy-other, generate-other, library, drop\r\n\
                 DB3\tcopy-other\r\nFC2\tcopy-other\r\nUDT1\tcopy-other\r\nFB4\tgenerate-other\r\n\
                 FC5\tfc5.scl\r\nFC9\tdrop\r\nFC10\tdrop\r\n";
    let files = [("fc5.scl", "FUNCTION FC5 : VOID\r\nEND_FUNCTION\r\n")];
    let mut b = Build::new("merge", order, &files);
    let mut s7 = Studio::new(&["FC5", "FC9", "FB4"]);
    b.other(&mut s7, &["UDT1", "FC2", "FB4"]);
    let ran = b.run(&mut s7);
    assert_eq!(
        s7.calls,
        [
            "copy from up/S7 Program: UDT1 FB4 FC2",
            "generate FB4",
            "add gen_FB4",
            "remove FB4",
            "compile gen_FB4",
            "add fc5",
            "remove FC5",
            "compile fc5",
            "copy from up/S7 Program: FB4",
            "remove FC9",
        ]
    );
    for line in [
        "other project up (".to_string()
            + &b.root.join("up").display().to_string()
            + "), program S7 Program: 3 blocks, 4 taken from it",
        "DB3 COPY FAILED: not in the other project".into(),
        "UDT1 copied from the other project".into(),
        "FB4 original put back (from the other project)".into(),
        "FC9 dropped".into(),
        "FC10 dropped: not in the project".into(),
        "compiled 1, failed 1, kept 4, dropped 1".into(),
    ] {
        assert!(ran.said(&line), "{line}: {:#?}", ran.log);
    }
    assert_eq!(
        ran.blocks(),
        triples(&[
            ("UDT1", "copy-other", "kept"),
            ("FB4", "generate-other", "put-back"),
            ("FC2", "copy-other", "kept"),
            ("DB3", "copy-other", "failed"),
            ("FC5", "source", "compiled"),
            ("FC9", "drop", "dropped"),
            ("FC10", "drop", "dropped"),
        ])
    );
    assert_eq!(ran.report.counts.dropped, 1);
    assert_eq!(ran.report.exit_code(), 1);
}

/// An `--other` project on a mapped or network drive is copied to a local folder before
/// STEP 7 copies its blocks: COM lists no programs of a project added from such a drive.
#[test]
fn an_other_project_on_a_remote_drive_is_copied_locally() {
    let order = "# sclbench merge build\r\nUDT1\tcopy-other\r\nFC2\tcopy-other\r\n";
    let mut b = Build::new("merge-remote", order, &[]);
    let local_up = b.root.join("up");
    std::fs::create_dir_all(&local_up).unwrap();
    std::fs::write(local_up.join("PLANT.s7p"), b"project").unwrap();
    // A UNC prefix on Windows and a harmless extra slash on Unix: both count as remote.
    let remote = local_up.display().to_string();
    let remote_up = PathBuf::from(format!("//{}", remote.trim_start_matches('/')));
    b.req.other = Some(remote_up.clone());
    let mut s7 = Studio::new(&[]);
    s7.project(&remote_up, "S7 Program", &["UDT1", "FC2"]);
    let staged = super::staging::destination(&b.req.work(), "other", &remote_up);
    s7.project(&staged, "S7 Program", &["UDT1", "FC2"]);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    for line in [
        format!(
            "other project up ({}), program S7 Program: 2 blocks, 2 taken from it",
            remote_up.display()
        ),
        format!(
            "other project {} is on a mapped or network drive: copied locally to {} for STEP 7",
            remote_up.display(),
            staged.display()
        ),
        "UDT1 copied from the other project".into(),
        "FC2 copied from the other project".into(),
    ] {
        assert!(ran.said(&line), "{line}\n{}", ran.raw_log);
    }
    assert!(
        s7.calls
            .iter()
            .any(|c| c == "copy from up/S7 Program: UDT1 FC2"),
        "{:?}",
        s7.calls
    );
    assert!(
        !staged.exists(),
        "the staged copy is removed after the import"
    );
}

/// An `--original` on a mapped or network drive is copied to a local folder before COM reads
/// it back (the original itself is only read).
#[test]
fn an_original_on_a_remote_drive_is_copied_locally() {
    let order = "FC2\trestore\r\n";
    let mut b = Build::new("orig-remote", order, &[]);
    let local_orig = b.root.join("orig");
    std::fs::create_dir_all(&local_orig).unwrap();
    std::fs::write(local_orig.join("PLANT.s7p"), b"project").unwrap();
    let remote = local_orig.display().to_string();
    let remote_orig = PathBuf::from(format!("//{}", remote.trim_start_matches('/')));
    b.req.original = Some(remote_orig.clone());
    let mut s7 = Studio::new(&["FC2"]);
    s7.project(&remote_orig, "S7 Program", &["FC2"]);
    let staged = super::staging::destination(&b.req.work(), "original", &remote_orig);
    s7.project(&staged, "S7 Program", &["FC2"]);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    let line = format!(
        "original {} is on a mapped or network drive: copied locally to {} for STEP 7",
        remote_orig.display(),
        staged.display()
    );
    assert!(ran.said(&line), "{line}\n{}", ran.raw_log);
    assert!(
        s7.calls
            .iter()
            .any(|c| c == "copy from orig/S7 Program: FC2"),
        "{:?}",
        s7.calls
    );
    assert!(
        !staged.exists(),
        "the staged copy is removed after the import"
    );
}

/// What stops an import before anything changes: a merged build without the other project,
/// a program that cannot be told apart, one without a Sources folder, no order file.
#[test]
fn refused_before_any_change() {
    let merged = "FC2\tcopy-other\r\nFC3\tdrop\r\n";
    let marked = "# sclbench merge build\r\nFC2\tfc2.scl\r\n";
    let plain = "FC2\tfc2.scl\r\n";
    type Setup = fn(&mut Studio);
    let none: Setup = |_| {};
    let twin: Setup = |s7| {
        s7.more_programs.push(ProgramBlocks {
            program: ProgramRef {
                name: "Upload".into(),
                parent: "CPU2".into(),
            },
            station: String::new(),
            cpu: "CPU2".into(),
            folder: Some("2".into()),
            blocks: Some(vec![crate::step7::BlockInfo {
                name: "FC2".into(),
                is_scl: false,
                language: None,
                family: String::new(),
                author: String::new(),
                version: String::new(),
            }]),
            has_sources: true,
        })
    };
    let no_sources: Setup = |s7| s7.has_sources = false;
    let table: [(&str, Setup, &str); 4] = [
        (
            merged,
            none,
            "order.txt is a merged build's (1 lines need --other, the upload project: FC2 copy-other); run again with --other",
        ),
        (
            marked,
            none,
            "order.txt is a merged build's: a failed source's block comes back from the upload; run again with --other",
        ),
        (
            plain,
            twin,
            "several programs hold 1 of the build's blocks: name one with --program or --program-folder ID (found: S7 Program (station=, cpu=, folder=1), Upload (station=, cpu=CPU2, folder=2))",
        ),
        (
            plain,
            no_sources,
            "program S7 Program has no Sources folder: add one in SIMATIC Manager (Insert > S7 Software > Source Folder) and run again",
        ),
    ];
    for (i, (order, setup, want)) in table.into_iter().enumerate() {
        let b = Build::new(&format!("refused{i}"), order, &[("fc2.scl", FC6)]);
        let mut s7 = Studio::new(&["FC2"]);
        setup(&mut s7);
        let ran = b.run(&mut s7);
        assert_eq!(ran.report.error.as_deref(), Some(want));
        assert!(s7.calls.is_empty(), "{:?}", s7.calls);
        assert_eq!(ran.json["error"], want);
        assert_eq!(ran.log.last().unwrap(), &format!("ERROR {want}"));
        assert_eq!(ran.report.exit_code(), 2);
    }
    let b = Build::new("noorder", plain, &[]);
    std::fs::remove_file(b.req.build.join(ORDER)).unwrap();
    let ran = b.run(&mut Studio::new(&[]));
    assert!(ran.report.error.unwrap().starts_with("no order.txt in "));
}

/// Empty instance DBs a generated source calls through, compiled before it in one source (a
/// symbol's DB number from the build's table) and removed at the end with their source.
#[test]
fn empty_instances_for_a_generated_source() {
    let gen_fc2 = "FUNCTION FC 2 : VOID\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n      CALL SFB 12 , DB 40 (\r\nNEEDS DB40\r\n      CALL \"BSEND\" , \"DB_INST\" (\r\nNEEDS DB41\r\nEND_FUNCTION\r\n";
    let sdf = "\"DB_INST             \",\"DB     41   \",\"SFB    12   \",\"\"\r\n";
    let b = Build::new("inst", "FC2\tgenerate\r\n", &[("Symbols.sdf", sdf)]);
    let mut s7 = Studio::new(&["FC2"]);
    s7.gen_text.insert("FC2".into(), gen_fc2.into());
    let ran = b.run(&mut s7);
    assert_eq!(
        s7.calls,
        [
            "symbols 2",
            "generate FC2",
            "add gen_instances",
            "compile gen_instances",
            "add gen_FC2",
            "remove FC2",
            "compile gen_FC2",
            "remove DB40 DB41",
            "remove source gen_instances",
        ]
    );
    let text = std::fs::read_to_string(b.req.build.join("generated/gen_instances.awl")).unwrap();
    assert_eq!(
        text,
        "DATA_BLOCK DB 40\r\nVERSION : 0.1\r\n\r\n SFB 12\r\nBEGIN\r\nEND_DATA_BLOCK\r\n\r\n\
         DATA_BLOCK DB 41\r\nVERSION : 0.1\r\n\r\n \"BSEND\"\r\nBEGIN\r\nEND_DATA_BLOCK\r\n\r\n"
    );
    for line in [
        "empty instances for the generated sources (ok): DB40 DB41",
        "FC2 generated: ok",
        "DB40 (an empty instance) removed",
    ] {
        assert!(ran.said(line), "{line}: {:#?}", ran.log);
    }
}

/// A generate block with the build's declarations is compiled from its stub at once, not
/// asked from STEP 7; its original is put back at the end.
#[test]
fn a_generated_source_writing_no_block() {
    let files = [
        ("decl/FC2.txt", "VAR_INPUT\r\n  a : BOOL ;\r\nEND_VAR"),
        ("decl/FC2.ret", "VOID"),
    ];
    let mut b = Build::new("stub", "FC2\tgenerate\r\n", &files);
    let mut s7 = Studio::new(&["FC2"]);
    b.original(&mut s7, &["FC2"]);
    let ran = b.run(&mut s7);
    assert_eq!(
        s7.calls,
        [
            "add gen_FC2",
            "remove FC2",
            "compile gen_FC2",
            "copy from orig/S7 Program: FC2",
        ]
    );
    assert!(ran.said("FC2 generated: the build wrote its declarations, STEP 7's generated source is not used; written from the build's declarations, the body empty"), "{:#?}", ran.log);
    assert_eq!(ran.blocks(), triples(&[("FC2", "generate", "put-back")]));
}

/// A source the order names that the build lacks fails; a source name STEP 7 refuses falls back
/// to the block's; a block named twice compiles again in its own batch.
#[test]
fn missing_sources_names_and_a_block_twice() {
    let db = |n: u32| format!("DATA_BLOCK DB {n}\r\nBEGIN\r\nEND_DATA_BLOCK\r\n");
    // kinds alternating up to the DBs: each source before them compiles alone
    let order = "FC1\tfc1.scl\r\nFC2\tfc2_a_very_long_name.scl\r\nFC3\tfc3_x.awl\r\n\
                 FC5\tfc5.scl\r\nDB6\tdb6.awl\r\nDB7\tdb7.awl\r\nDB6\tdb6.awl\r\n";
    let files = [
        (
            "fc2_a_very_long_name.scl",
            "FUNCTION FC2 : VOID\r\nEND_FUNCTION\r\n",
        ),
        ("fc3_x.awl", "FUNCTION FC 3 : VOID\r\nEND_FUNCTION\r\n"),
        ("fc5.scl", FC5),
        ("db6.awl", &db(6)),
        ("db7.awl", &db(7)),
    ];
    let b = Build::new("names", order, &files);
    let mut s7 = Studio::new(&["FC3"]);
    s7.refused_names
        .extend(["fc2_a_very_long_name", "fc3_x", "FC3"].map(String::from));
    let ran = b.run(&mut s7);
    assert!(ran.said("FC1 MISSING SOURCE fc1.scl"));
    assert!(
        ran.said("FC3 NOT ADDED (fc3_x.awl): FC3: the name is too long; the block stays as it was"),
        "{:#?} {:?}",
        ran.log,
        s7.calls
    );
    assert!(s7.blocks.contains_key("FC3"), "a block not added stays");
    assert!(s7.calls.contains(&"add FC2".to_string()));
    let tail: Vec<&str> = (s7.calls.iter())
        .skip_while(|c| *c != "add batch001")
        .map(String::as_str)
        .collect();
    assert_eq!(
        tail,
        [
            // neither DB in the project yet: nothing to remove before the batch
            "add batch001",
            "compile batch001",
            "add db6",
            "remove DB6",
            "compile db6",
        ]
    );
    assert_eq!(ran.report.counts.failed, ["FC1", "FC3"]);
    // DB6 counted twice, as ps1 counts each source it compiled
    assert_eq!(ran.report.counts.compiled, 5);
}

/// A source compiled to another block than its header plans is said in the log and
/// `import.json`: the SCL source of FC5 came back as STL with its header metadata gone.
#[test]
fn a_source_delivered_as_another_language_is_said() {
    let source = "{Scl_OptimizeObjectCode:='y'}\r\nFUNCTION FC5 : VOID\r\nVERSION : '0.2'\r\nAUTHOR : 'Writer'\r\nFAMILY : 'Demo'\r\nBEGIN\r\nEND_FUNCTION\r\n";
    let b = Build::new("delivery", "FC5\tfc5.scl\r\n", &[("fc5.scl", source)]);
    let mut s7 = Studio::new(&["FC5"]);
    s7.delivers.insert(
        "FC5".into(),
        crate::step7::BlockInfo {
            name: "FC5".into(),
            is_scl: false,
            language: Some(sclbench_s7p::Language::Stl),
            family: String::new(),
            author: String::new(),
            version: "0.0".into(),
        },
    );
    let ran = b.run(&mut s7);
    let why = "source is SCL, the block delivered as STL: language SCL->STL; FAMILY 'Demo'->''; AUTHOR 'Writer'->''; VERSION '0.2'->'0.0'";
    assert!(
        ran.said(&format!("FC5 ok (fc5.scl): not as planned: {why}")),
        "{:?}",
        ran.log
    );
    assert!(ran.note("FC5").contains(why), "{}", ran.note("FC5"));
}

/// A source's quoted header values match the record STEP 7 delivers: the SCL escapes read
/// back as the record's own bytes (no "not as planned").
#[test]
fn quoted_source_header_values_match_the_delivered_record() {
    let source = "FUNCTION FC5 : VOID\r\nVERSION : '0.1'\r\nAUTHOR : 'A$'B'\r\nFAMILY : 'E-DEMO'\r\nNAME : 'A$$B'\r\nBEGIN\r\nEND_FUNCTION\r\n";
    let b = Build::new("quoted-header", "FC5\tfc5.scl\r\n", &[("fc5.scl", source)]);
    let mut s7 = Studio::new(&["FC5"]);
    s7.delivers.insert(
        "FC5".into(),
        crate::step7::BlockInfo {
            name: "FC5".into(),
            is_scl: true,
            language: Some(sclbench_s7p::Language::Scl),
            family: "E-DEMO".into(),
            author: "A'B".into(),
            version: "0.1".into(),
        },
    );
    let ran = b.run(&mut s7);
    assert!(ran.said("FC5 ok (fc5.scl)"), "{:?}", ran.log);
    assert!(
        !ran.log.iter().any(|l| l.contains("not as planned")),
        "{:?}",
        ran.log
    );
}

/// A copy whose `Global\Language` starts with a language STEP 7 has not installed gets an
/// installed one first in the copy; the original keeps its file unchanged.
#[test]
fn a_project_copy_gets_an_installed_language_and_the_original_not() {
    let russian = b"0\r\n1049\r\n204\r\n1251\r\n866\r\n\xd0\xf3\xf1\xf1\xea\xe8\xe9 (\xd0\xee\xf1\xf1\xe8\xff)\r\n";
    let mut b = Build::new("language", "FC5\tfc5.scl\r\n", &[("fc5.scl", FC5)]);
    std::fs::create_dir_all(b.root.join("copy/Global")).unwrap();
    std::fs::write(b.root.join("copy/Global/Language"), russian).unwrap();
    let mut s7 = Studio::new(&[]);
    b.original(&mut s7, &["FC5"]);
    std::fs::create_dir_all(b.root.join("orig/Global")).unwrap();
    std::fs::write(b.root.join("orig/Global/Language"), russian).unwrap();
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert!(
        ran.log.iter().any(|l| {
            l.starts_with("Global\\Language in the copy starts with 1049")
                && l.ends_with("put English (1033) first")
        }),
        "{:#?}",
        ran.log
    );
    let copy = std::fs::read(b.root.join("copy/Global/Language")).unwrap();
    assert!(copy.starts_with(b"0\r\n1033\r\n0\r\n1252\r\n437\r\nEnglish (United States)\r\n"));
    assert!(copy.ends_with(russian));
    assert_eq!(
        std::fs::read(b.root.join("orig/Global/Language")).unwrap(),
        russian
    );
}

/// A source name still held by a deleted `S7CONTAI` record (or a name STEP 7 reports as
/// already deleted) gets a short name after its block in the copy; the block still compiles.
#[test]
fn a_source_name_taken_by_a_deleted_record_gets_another_name() {
    let db = "DATA_BLOCK DB 7\r\nBEGIN\r\nEND_DATA_BLOCK\r\n";
    let b = Build::new("taken-name", "DB7\tdb7.awl\r\n", &[("db7.awl", db)]);
    let mut s7 = Studio::new(&[]);
    s7.taken_names.insert("db7".into());
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
    assert_eq!(ran.blocks(), triples(&[("DB7", "source", "compiled")]));
    assert!(s7.calls.iter().any(|c| c == "add DB7_1"), "{:?}", s7.calls);
    assert!(
        ran.log
            .iter()
            .any(|l| l.contains("DB7: source named DB7_1") && l.contains("already been deleted")),
        "{:#?}",
        ran.log
    );
}

/// `NotiFile.dat` the user may not write is said; the import goes on.
#[cfg(unix)]
#[test]
fn notifile_rights_are_said() {
    use std::os::unix::fs::PermissionsExt as _;
    let mut b = Build::new("acl", "FC1\tcopy\r\n", &[]);
    let dir = b.root.join("Step7");
    std::fs::create_dir_all(&dir).unwrap();
    let noti = dir.join("NotiFile.dat");
    std::fs::write(&noti, b"").unwrap();
    std::fs::set_permissions(&noti, std::fs::Permissions::from_mode(0o444)).unwrap();
    std::fs::write(dir.join("RegFile.dat"), b"").unwrap();
    b.req.step7_dir = Some(dir);
    let mut s7 = Studio::new(&["FC1"]);
    let ran = b.run(&mut s7);
    let warnings: Vec<&String> = ran
        .log
        .iter()
        .filter(|l| l.starts_with("WARNING "))
        .collect();
    // root may write a read-only file
    if writable(&noti) {
        return;
    }
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("NotiFile.dat is not writable by"));
    assert!(warnings[0].ends_with("/grant *S-1-5-32-545:(M)"));
    assert!(ran.said("compiled 0, failed 0, kept 1"));
}

#[test]
fn scl_blocks_of_the_program() {
    let mut s7 = Studio::new(&["FC1", "FB2"]);
    s7.blocks.insert("FB2".into(), true);
    let got = scl_blocks(&mut s7, &program(), Path::new("."));
    assert_eq!(got, BTreeSet::from(["FB2".to_string()]));
}

#[test]
fn new_symbols_in_a_helpers_answer() {
    let table = [
        ("3", Some(3)),
        (
            "symbols imported (mode 2, returned 418): 418 symbols imported",
            Some(418),
        ),
        ("symbols imported (mode 2, returned ): none", None),
        ("nothing", None),
    ];
    for (answer, want) in table {
        assert_eq!(new_symbols(answer), want, "{answer}");
    }
}

#[test]
fn synthesized_udt_compiles_then_drops_without_other() {
    let order = "UDT3\tudt3.awl\r\nFC211\tfc211.scl\r\nUDT3\tdrop\r\n";
    let files = [
        ("udt3.awl", "TYPE UDT 3\r\nEND_TYPE\r\n"),
        ("fc211.scl", "FUNCTION FC211 : VOID\r\nEND_FUNCTION\r\n"),
    ];
    let b = Build::new("udt-drop", order, &files);
    let mut s7 = Studio::new(&["FC211"]);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{:#?}", ran.log);
    assert_eq!(ran.report.counts.compiled, 2);
    assert_eq!(ran.report.counts.dropped, 1);
    assert!(!s7.blocks.contains_key("UDT3"));
    assert!(s7.blocks.contains_key("FC211"));
    assert_eq!(
        ran.blocks(),
        triples(&[("UDT3", "drop", "dropped"), ("FC211", "source", "compiled")])
    );
}

#[test]
fn stamp_ordering_inner_to_outer() {
    use super::stamps::order_inner_to_outer;
    let targets = vec!["OB1".to_string(), "FB2".to_string(), "FB1".to_string()];
    let order_idx = BTreeMap::from([
        ("OB1".to_string(), 0),
        ("FB2".to_string(), 1),
        ("FB1".to_string(), 2),
    ]);
    // OB1 -> FC3 (non-target) -> FB2 -> FB1
    let deps = BTreeMap::from([
        ("OB1".to_string(), BTreeSet::from(["FC3".to_string()])),
        ("FC3".to_string(), BTreeSet::from(["FB2".to_string()])),
        ("FB2".to_string(), BTreeSet::from(["FB1".to_string()])),
    ]);
    assert_eq!(
        order_inner_to_outer(&targets, &order_idx, &deps),
        vec!["FB1", "FB2", "OB1"]
    );

    // Cycle FB1 <-> FB2: broken deterministically by order_index
    let cyc_targets = vec!["FB2".to_string(), "FB1".to_string()];
    let cyc_idx = BTreeMap::from([("FB2".to_string(), 0), ("FB1".to_string(), 1)]);
    let cyc_deps = BTreeMap::from([
        ("FB1".to_string(), BTreeSet::from(["FB2".to_string()])),
        ("FB2".to_string(), BTreeSet::from(["FB1".to_string()])),
    ]);
    assert_eq!(
        order_inner_to_outer(&cyc_targets, &cyc_idx, &cyc_deps),
        vec!["FB2", "FB1"]
    );
}

#[test]
fn stamp_resolution_recompiles_holders_and_instance_dbs() {
    use sclbench_stamps::Kind;
    let order = "OB1\tOB1.scl\r\nFB2\tFB2.scl\r\nDB2\tDB2.awl\r\nFB1\tFB1.scl\r\n";
    let mut b = Build::new(
        "stamps_ok",
        order,
        &[
            (
                "OB1.scl",
                "ORGANIZATION_BLOCK OB1\r\nBEGIN\r\nEND_ORGANIZATION_BLOCK\r\n",
            ),
            (
                "FB2.scl",
                "FUNCTION_BLOCK FB2\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
            ),
            (
                "DB2.awl",
                "DATA_BLOCK DB2\r\nFB2\r\nBEGIN\r\nEND_DATA_BLOCK\r\n",
            ),
            (
                "FB1.scl",
                "FUNCTION_BLOCK FB1\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
            ),
        ],
    );
    let mut s7 = Studio::new(&["OB1", "FB2", "DB2", "FB1"]);
    s7.moves = BTreeSet::from(["FB1".into(), "FB2".into(), "DB2".into()]);
    s7.deps = BTreeMap::from([
        ("FB2".into(), vec![("FB1".into(), Kind::MultiInstance)]),
        ("OB1".into(), vec![("FB2".into(), Kind::Call)]),
        ("DB2".into(), vec![("FB2".into(), Kind::Instance)]),
    ]);
    b.original(&mut s7, &["OB1", "FB2", "DB2", "FB1"]);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{:?}", ran.log);
    assert_eq!(ran.report.counts.recompiled, 3, "{:?}", ran.log);
    assert!(ran.said("FB2 stamp-recompile (round 1)"), "{:?}", ran.log);
    assert!(ran.said("OB1 stamp-recompile (round 1)"), "{:?}", ran.log);
    assert!(
        ran.said("DB2 stamp-recompile (round 1, DB)"),
        "{:?}",
        ran.log
    );
    assert!(ran.said("stamps: 0 conflicts remaining"), "{:?}", ran.log);
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(b.req.build.join(IMPORT_JSON)).unwrap())
            .unwrap();
    assert_eq!(json["recompiled"], 3);
}

#[test]
fn stamp_resolution_stops_on_no_progress_and_round_cap() {
    use sclbench_stamps::Kind;
    // 1. Kept STL block FC1 has no SCL source -> stops immediately
    let mut b1 = Build::new(
        "stamps_noop",
        "FC1\tcopy\r\nFB1\tFB1.scl\r\n",
        &[(
            "FB1.scl",
            "FUNCTION_BLOCK FB1\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
        )],
    );
    let mut s1 = Studio::new(&["FC1", "FB1"]);
    s1.moves.insert("FB1".into());
    s1.fail_gen.insert("FC1".into());
    s1.deps
        .insert("FC1".into(), vec![("FB1".into(), Kind::Call)]);
    b1.original(&mut s1, &["FC1", "FB1"]);
    let r1 = b1.run(&mut s1);
    assert_eq!(r1.report.counts.recompiled, 0);
    assert!(
        r1.said("stamps: 1 conflicts remain (0 also in original, 1 new; in conflict: FC1)"),
        "{:?}",
        r1.log
    );
    assert_eq!(r1.report.counts.in_conflict, ["FC1"]);

    // 2. Mutual cycle FB1 <-> FB2 -> capped at 8 rounds
    let mut b2 = Build::new(
        "stamps_cap",
        "FB1\tFB1.scl\r\nFB2\tFB2.scl\r\n",
        &[
            (
                "FB1.scl",
                "FUNCTION_BLOCK FB1\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
            ),
            (
                "FB2.scl",
                "FUNCTION_BLOCK FB2\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
            ),
        ],
    );
    let mut s2 = Studio::new(&["FB1", "FB2"]);
    s2.moves = BTreeSet::from(["FB1".into(), "FB2".into()]);
    s2.deps = BTreeMap::from([
        ("FB1".into(), vec![("FB2".into(), Kind::Call)]),
        ("FB2".into(), vec![("FB1".into(), Kind::Call)]),
    ]);
    b2.original(&mut s2, &["FB1", "FB2"]);
    let r2 = b2.run(&mut s2);
    assert_eq!(r2.report.counts.recompiled, 2);
    assert_eq!(
        s2.calls
            .iter()
            .filter(|c| c.starts_with("add stamps"))
            .count(),
        8,
        "{:?}",
        s2.calls
    );
    assert!(
        r2.said("stamps: 1 conflicts remain (0 also in original, 1 new; in conflict: FB1)"),
        "{:?}",
        r2.log
    );
}

#[test]
fn stamp_resolution_recompiles_stl_and_udt_users() {
    use sclbench_stamps::Kind;
    // FC10 (STL .awl) calls FB5 (SCL); FB5 uses UDT1 (SCL), and UDT1 is compiled last.
    let order = "FC10\tFC10.awl\r\nFB5\tFB5.scl\r\nUDT1\tUDT1.scl\r\n";
    let mut b = Build::new(
        "stamps_stl_udt",
        order,
        &[
            (
                "FC10.awl",
                "FUNCTION FC10 : VOID\r\nBEGIN\r\nEND_FUNCTION\r\n",
            ),
            (
                "FB5.scl",
                "FUNCTION_BLOCK FB5\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
            ),
            (
                "UDT1.scl",
                "TYPE UDT1\r\nSTRUCT\r\n  x : INT;\r\nEND_STRUCT\r\nEND_TYPE\r\n",
            ),
        ],
    );
    let mut s7 = Studio::new(&["FC10", "FB5", "UDT1"]);
    s7.moves = BTreeSet::from(["UDT1".into(), "FB5".into(), "FC10".into()]);
    s7.deps = BTreeMap::from([
        ("FB5".into(), vec![("UDT1".into(), Kind::Udt)]),
        ("FC10".into(), vec![("FB5".into(), Kind::Call)]),
    ]);
    b.original(&mut s7, &["FC10", "FB5", "UDT1"]);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 0, "{:?}", ran.log);
    assert!(ran.said("FB5 stamp-recompile (round 1)"), "{:?}", ran.log);
    assert!(ran.said("FC10 stamp-recompile (round 1)"), "{:?}", ran.log);
    assert!(ran.said("stamps: 0 conflicts remaining"), "{:?}", ran.log);
    assert_eq!(ran.report.counts.recompiled, 2);
}

#[test]
fn restamp_db_without_original_is_not_removed() {
    for with_original_without_db in [false, true] {
        let order = "FB1\tfb1.scl\r\nDB1\tcopy\r\n";
        let mut b = Build::new("restamp-db-no-orig", order, &[("fb1.scl", FB1)]);
        let mut s7 = Studio::new(&["FB1", "DB1"]);
        s7.moves = BTreeSet::from(["FB1".into()]);
        s7.deps = BTreeMap::from([("DB1".into(), vec![("FB1".into(), Kind::Instance)])]);
        if with_original_without_db {
            b.original(&mut s7, &["FB1"]);
        }
        let ran = b.run(&mut s7);
        assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
        assert!(
            !s7.calls.iter().any(|c| c.starts_with("remove block DB1")),
            "DB1 must not be removed without fallback: {:?}",
            s7.calls
        );
        assert_eq!(ran.report.counts.in_conflict, ["DB1"]);
        assert_eq!(
            ran.report.counts.conflict_reasons["DB1"],
            "no original to fall back on: left in conflict"
        );
    }
}

#[test]
fn restamp_db_recovery_and_lost_error() {
    for copy_fails in [false, true] {
        let order = "FB1\tfb1.scl\r\nDB1\tcopy\r\n";
        let mut b = Build::new("restamp-db-recover", order, &[("fb1.scl", FB1)]);
        let mut s7 = Studio::new(&["FB1", "DB1"]);
        s7.moves = BTreeSet::from(["FB1".into()]);
        s7.deps = BTreeMap::from([("DB1".into(), vec![("FB1".into(), Kind::Instance)])]);
        s7.fail_facts_after_restamp = true;
        if copy_fails {
            s7.fail_copy_back.insert("DB1".into());
        }
        b.original(&mut s7, &["FB1", "DB1"]);
        let ran = b.run(&mut s7);
        assert!(
            s7.calls
                .iter()
                .any(|c| c == "copy from orig/S7 Program: DB1"),
            "removed DB1 must be restored from original: {:?}",
            s7.calls
        );
        if copy_fails {
            assert_eq!(ran.report.exit_code(), 2, "{}", ran.raw_log);
            assert!(ran.said("restamp: DB1 LOST"), "{}", ran.raw_log);
            assert!(ran.json["error"].as_str().is_some(), "{}", ran.json);
            assert_eq!(ran.report.counts.failed, ["DB1"]);
        } else {
            assert_eq!(ran.report.exit_code(), 0, "{}", ran.raw_log);
            assert!(ran.json["error"].is_null(), "{}", ran.json);
            assert!(s7.blocks.contains_key("DB1"));
        }
    }
}

mod ambiguous;
mod extra;
mod session;
mod stamp_keep;
