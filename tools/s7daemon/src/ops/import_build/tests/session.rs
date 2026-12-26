//! A helper session whose pipe closes during the import: the import ends at once, writes its
//! summary with `error`, and lists the blocks that may be absent; no restore or removal runs.

use super::*;

const FC7: &str = "FUNCTION FC7 : VOID\r\nBEGIN\r\nEND_FUNCTION\r\n";
const AWL_FC6: &str = "FUNCTION FC 6 : VOID\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n\r\nEND_FUNCTION\r\n";

/// One source each (different kinds break the batch): the first compiles, the helper dies in
/// the second, no later source compiles, and the block being compiled is listed as possibly
/// absent.
#[test]
fn a_dead_helper_session_ends_the_import_of_single_sources() {
    let order = "FC5\tfc5.scl\r\nFC6\tfc6.awl\r\nFC7\tfc7.scl\r\n";
    let b = Build::new(
        "session-single",
        order,
        &[("fc5.scl", FC5), ("fc6.awl", AWL_FC6), ("fc7.scl", FC7)],
    );
    let mut s7 = Studio::new(&["FC5", "FC6", "FC7"]);
    s7.end_at_compile = Some(2);
    let ran = b.run(&mut s7);
    assert!(s7.began_import);
    assert_eq!(ran.report.exit_code(), 2, "{:#?}", ran.log);
    let error = ran.json["error"].as_str().unwrap();
    assert!(error.contains("ended during compile_sources"), "{error}");
    assert!(error.contains("stopped at FC6"), "{error}");
    let compiles: Vec<&str> = (s7.calls.iter())
        .filter(|c| c.starts_with("compile "))
        .map(String::as_str)
        .collect();
    assert_eq!(
        compiles,
        ["compile fc5", "compile fc6 session ended"],
        "{:#?}",
        s7.calls
    );
    assert_eq!(
        ran.blocks(),
        triples(&[("FC5", "source", "compiled"), ("FC6", "source", "failed")])
    );
    assert!(
        ran.note("FC6").contains("may be absent"),
        "{}",
        ran.note("FC6")
    );
    assert!(
        ran.json["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|b| b["item"] != "FC7"),
        "{}",
        ran.json
    );
    assert_eq!(ran.report.counts.compiled, 1);
    assert_eq!(ran.report.counts.failed, ["FC6"]);
    assert!(s7.blocks.contains_key("FC5") && s7.blocks.contains_key("FC7"));
    assert!(!s7.blocks.contains_key("FC6"));
}

/// The helper dies in a batch: every block of the batch may be absent, the next batch does not
/// compile, and the import ends with `stopped at` the batch's last block.
#[test]
fn a_dead_helper_session_ends_the_import_of_a_batch() {
    let order = "FC5\tfc5.scl\r\nFC6\tfc6.scl\r\nFC7\tfc7.awl\r\n";
    let b = Build::new(
        "session-batch",
        order,
        &[
            ("fc5.scl", FC5),
            ("fc6.scl", FC6),
            (
                "fc7.awl",
                "FUNCTION FC 7 : VOID\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n\r\nEND_FUNCTION\r\n",
            ),
        ],
    );
    let mut s7 = Studio::new(&["FC5", "FC6", "FC7"]);
    s7.end_at_compile = Some(1);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 2, "{:#?}", ran.log);
    let error = ran.json["error"].as_str().unwrap();
    assert!(error.contains("ended during compile_sources"), "{error}");
    assert!(error.contains("stopped at FC6"), "{error}");
    let compiles: Vec<&str> = (s7.calls.iter())
        .filter(|c| c.starts_with("compile "))
        .map(String::as_str)
        .collect();
    assert_eq!(
        compiles,
        ["compile batch001 session ended"],
        "{:#?}",
        s7.calls
    );
    assert_eq!(
        ran.blocks(),
        triples(&[("FC5", "source", "failed"), ("FC6", "source", "failed")])
    );
    for block in ["FC5", "FC6"] {
        assert!(
            ran.note(block).contains("may be absent"),
            "{block}: {}",
            ran.note(block)
        );
        assert!(!s7.blocks.contains_key(block), "{block}");
    }
    assert!(s7.blocks.contains_key("FC7"));
    assert_eq!(ran.report.counts.failed, ["FC5", "FC6"]);
}

/// A session that dies in the stamp pass ends the import at once: the recompiles already
/// counted and the conflict reasons recorded stay in `import.json`, and the block being
/// recompiled is listed as possibly absent.
#[test]
fn a_dead_helper_session_in_the_stamp_pass_keeps_counts_and_reasons() {
    let order = "FC1\tfc1.scl\r\nFC2\tfc2.awl\r\nFC3\tfc3.scl\r\nFC6\tfc6.scl\r\n";
    let fc = |n: u32| format!("FUNCTION FC{n} : VOID\r\nBEGIN\r\nEND_FUNCTION\r\n");
    let texts = [
        ("fc1.scl".to_string(), fc(1)),
        (
            "fc2.awl".to_string(),
            "FUNCTION FC 2 : VOID\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n\r\nEND_FUNCTION\r\n"
                .to_string(),
        ),
        ("fc3.scl".to_string(), fc(3)),
        ("fc6.scl".to_string(), fc(6)),
    ];
    let files: Vec<(&str, &str)> = (texts.iter())
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let mut b = Build::new("session-stamps", order, &files);
    let all = ["FC1", "FC2", "FC3", "FC6"];
    let mut s7 = Studio::new(&all);
    s7.deps = BTreeMap::from([
        ("FC1".into(), vec![("FC6".into(), Kind::Call)]),
        ("FC2".into(), vec![("FC6".into(), Kind::Call)]),
        ("FC3".into(), vec![("FC6".into(), Kind::Call)]),
    ]);
    s7.original_drift.insert("FC3".into());
    b.original(&mut s7, &all);
    // main pass: FC1, FC2, then the [FC3, FC6] batch; stamp pass: FC1 succeeds, FC2 dies
    s7.end_at_compile = Some(5);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 2, "{:#?}", ran.log);
    let error = ran.json["error"].as_str().unwrap();
    assert!(error.contains("ended during compile_sources"), "{error}");
    assert!(error.contains("stopped at FC2"), "{error}");
    assert_eq!(ran.json["recompiled"], 1, "{}", ran.json);
    let why = ran.json["conflict_reasons"]["FC3"].as_str().unwrap();
    assert!(why.contains("not compiled again"), "{why}");
    assert!(
        ran.note("FC2").contains("may be absent"),
        "{}",
        ran.note("FC2")
    );
    assert!(
        (s7.calls.iter())
            .filter(|c| c.starts_with("compile "))
            .count()
            == 5,
        "{:#?}",
        s7.calls
    );
    assert!(
        s7.calls
            .last()
            .is_some_and(|c| c.starts_with("compile stamps_r1_b2")),
        "{:#?}",
        s7.calls
    );
}

/// A merged build whose helper dies during the main compile: the put-back of a generated-other
/// block and the drop do not run after the dead session, and the copy-other stays done once.
#[test]
fn a_dead_helper_session_stops_a_merged_import_before_put_back_and_drop() {
    let order = "FB4\tgenerate-other\r\nFC5\tfc5.scl\r\nFC6\tfc6.scl\r\nDB9\tdrop\r\n";
    let mut b = Build::new(
        "session-merged",
        order,
        &[("fc5.scl", FC5), ("fc6.scl", FC6)],
    );
    let mut s7 = Studio::new(&["DB9", "FC5", "FC6"]);
    b.other(&mut s7, &["FB4"]);
    s7.end_at_compile = Some(2);
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.exit_code(), 2, "{:#?}", ran.log);
    let error = ran.json["error"].as_str().unwrap();
    assert!(error.contains("ended during compile_sources"), "{error}");
    assert!(error.contains("stopped at FC6"), "{error}");
    assert!(s7.blocks.contains_key("FB4"), "{:?}", s7.blocks);
    assert!(s7.blocks.contains_key("DB9"), "{:?}", s7.blocks);
    let copies: Vec<&str> = (s7.calls.iter())
        .filter(|c| c.starts_with("copy from "))
        .map(String::as_str)
        .collect();
    assert_eq!(copies, ["copy from up/S7 Program: FB4"], "{:#?}", s7.calls);
    assert!(
        !s7.calls.iter().any(|c| c == "remove DB9"),
        "{:#?}",
        s7.calls
    );
    for block in ["FC5", "FC6"] {
        assert!(
            ran.note(block).contains("may be absent"),
            "{block}: {}",
            ran.note(block)
        );
        assert!(!s7.blocks.contains_key(block), "{block}");
    }
}
