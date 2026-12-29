//! `hmi propose` from a kept `.hmi` project database and a kept `.fwx`:
//! meaningful tag names only, exact targets, skips by reason, panel and
//! format in the reason with the SHA-256 prefix, comments shown only as
//! evidence, and several panels named with their format.
//! Every byte, name and text here is synthetic and invented.

#[path = "../common/mod.rs"]
mod common;

use common::{
    Blk, CODE, Folder, Ran, Sub, import, panel_bytes, sclbench, scratch, write_project,
    write_symbols,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn ok(r: Ran) -> String {
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    r.out
}

fn json(r: Ran) -> serde_json::Value {
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    serde_json::from_str(&r.out).unwrap_or_else(|e| panic!("{e}: {}", r.out))
}

fn sha_prefix(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))[..12].to_owned()
}

fn write_file(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let files = dir.join("files");
    fs::create_dir_all(&files).unwrap();
    let path = files.join(name);
    fs::write(&path, bytes).unwrap();
    path
}

fn int_interface(count: usize) -> Vec<u8> {
    let list = (3 + 2 * count) as u16;
    let mut out = vec![5, 0, 0];
    out.extend_from_slice(&list.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0x11, 4, count as u8]);
    for _ in 0..count {
        out.extend_from_slice(&[5, 4]);
    }
    out
}

/// DB20 with four INTs and an M 10.3 symbol.
fn propose_project(dir: &Path) {
    let db20 = int_interface(4);
    let one = int_interface(1);
    write_project(
        dir,
        &[Folder {
            id: 1,
            blocks: vec![
                Blk::fc(7, CODE, &[]),
                Blk::db(20, &db20, &[0; 8]),
                Blk::db(21, &one, &[0, 0]),
                Blk::db(22, &one, &[0, 0]),
                Blk::db(23, &one, &[0, 0]).with(Sub::new(
                    6,
                    b"STRUCT\r\n Speed : INT;\r\nEND_STRUCT;",
                    &[],
                )),
            ],
        }],
    );
    write_symbols(dir, &[("MemoryTag", "M 10.3")]);
}

fn propose_store(name: &str) -> (PathBuf, PathBuf) {
    let dir = scratch(name);
    let plant = dir.join("plant");
    propose_project(&plant);
    let store = dir.join("plant.sclb");
    import(&plant, &store);
    (dir, store)
}

/// A kept `.hmi` project database goes through the same checks as a `.fwx`.
/// Comments are shown beside proposed and skipped lines, text and JSON, but
/// never stored as a name or a comment; the reason names panel, format, tag,
/// address, connection and the SHA-256 prefix; unknown tags and tags without
/// a resolved connection are skipped with their reason.
#[test]
fn hmi_propose_reads_tags_comments_and_hash_through_the_shared_checks() {
    let (dir, store) = propose_store("hmi-propose-rules");
    let bytes = sclbench_hmi::wincc::sample::project_with_rules();
    let prefix = sha_prefix(&bytes);
    let hmi = write_file(&dir, "rules.hmi", &bytes);
    ok(sclbench(&[
        "hmi".as_ref(),
        "add".as_ref(),
        store.as_os_str(),
        hmi.as_os_str(),
    ]));

    // Several connections: --connection is asked for as today, and nothing is proposed.
    let conflict = json(sclbench(&[
        "hmi".as_ref(),
        "propose".as_ref(),
        store.as_os_str(),
        "--dry-run".as_ref(),
        "--json".as_ref(),
    ]));
    assert_eq!(conflict["proposed"], 0, "{conflict}");
    let conflict_skip = conflict["skips"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["tag"] == "Third_Tag")
        .expect("Third_Tag conflict line");
    assert_eq!(conflict_skip["kind"], "skipped", "{conflict_skip}");
    assert_eq!(conflict_skip["reason"], "conflict", "{conflict_skip}");
    assert!(
        conflict_skip["detail"]
            .as_str()
            .unwrap()
            .contains("--connection N"),
        "{conflict_skip}"
    );
    assert_eq!(conflict_skip["comment"], "Pump value", "{conflict_skip}");

    // Connection 0: Third_Tag is exact DB20.STAT1; Other_Tag is on connection 1.
    let text = ok(sclbench(&[
        "hmi".as_ref(),
        "propose".as_ref(),
        store.as_os_str(),
        "--connection".as_ref(),
        "0".as_ref(),
        "--dry-run".as_ref(),
    ]));
    let third = text
        .lines()
        .find(|line| line.contains("\tThird_Tag\t"))
        .expect("Third_Tag proposal line");
    assert!(third.starts_with("would-propose"), "{third}");
    assert!(third.contains("DB20\tSTAT1\tThird_Tag"), "{text}");
    assert!(third.contains("format hmi-project"), "{text}");
    assert!(third.contains(&format!("sha256 {prefix}")), "{text}");
    assert!(third.contains("tag \"Third_Tag\""), "{text}");
    assert!(third.contains("DB20.DBW2"), "{text}");
    assert!(third.contains("connection 0 \"Line_A\""), "{text}");
    assert!(third.contains(" | comment \"Pump value\""), "{text}");
    assert!(
        text.contains("skipped\tnot-meaningful\ttag \"D.DBW_0\" at DB20.DBW0")
            && text.contains("the tag name is an address in disguise or a default name | comment \"address comment\""),
        "{text}"
    );
    let bad_conn = text
        .lines()
        .find(|line| line.contains("tag \"BadConn_Tag\""))
        .expect("no connection line");
    assert!(
        bad_conn.starts_with("skipped\tno-connection")
            && bad_conn.contains(" | comment \"no connection comment\""),
        "{bad_conn}"
    );
    let unread = text
        .lines()
        .find(|line| line.contains("tag \"Unread_Tag\""))
        .expect("not understood line");
    assert!(
        unread.starts_with("skipped\tnot-understood")
            && unread.contains(" | comment \"unread comment\""),
        "{unread}"
    );
    let internal = text
        .lines()
        .find(|line| line.contains("tag \"Internal_Tag\""))
        .expect("internal line");
    assert!(
        internal.starts_with("skipped\tinternal")
            && internal.contains(" | comment \"internal comment\""),
        "{internal}"
    );
    let no_block = text
        .lines()
        .find(|line| line.contains("tag \"Pump_Run\""))
        .expect("no block line");
    assert!(
        no_block.starts_with("skipped\tno-block")
            && no_block.contains("connection 0 \"Line_A\"")
            && no_block.contains(" | comment \"Pump value\""),
        "{no_block}"
    );
    let escaped = text
        .lines()
        .find(|line| line.contains("tag \"Time_Out\""))
        .expect("escaped comment line");
    assert!(
        escaped.contains("line1\\n\\#\\# Heading \\| \\*x\\*"),
        "{escaped}"
    );
    assert!(!text.contains("\n## Heading | *x*"), "{text}");
    let other = text
        .lines()
        .find(|line| line.contains("tag \"Other_Tag\""))
        .expect("other connection line");
    assert!(
        other.starts_with("skipped\tother-connection")
            && other.contains("connection 1 \"Line_A\" is not the chosen connection 0 \"Line_A\"")
            && other.contains(" | comment \"Pump value\""),
        "{other}"
    );

    // The same rows in JSON, comments raw and skips counted by reason.
    let rows = json(sclbench(&[
        "hmi".as_ref(),
        "propose".as_ref(),
        store.as_os_str(),
        "--connection".as_ref(),
        "0".as_ref(),
        "--dry-run".as_ref(),
        "--json".as_ref(),
    ]));
    assert_eq!(rows["panel"], "rules.hmi", "{rows}");
    let proposals = rows["proposals"].as_array().unwrap();
    assert_eq!(proposals.len(), 2, "{rows}");
    let proposal = proposals
        .iter()
        .find(|line| line["name"] == "Third_Tag")
        .expect("Third_Tag proposal");
    assert_eq!(proposal["name"], "Third_Tag", "{proposal}");
    assert_eq!(proposal["comment"], "Pump value", "{proposal}");
    assert_eq!(proposal["source"], "hmi", "{proposal}");
    let why = proposal["why"].as_str().unwrap();
    assert!(
        why.contains("panel rules.hmi")
            && why.contains("format hmi-project")
            && why.contains(&format!("sha256 {prefix}"))
            && why.contains("tag \"Third_Tag\"")
            && why.contains("DB20.DBW2")
            && why.contains("connection 0 \"Line_A\""),
        "{why}"
    );
    let by_reason = &rows["counts"]["by_reason"];
    for reason in [
        "other-connection",
        "not-meaningful",
        "no-connection",
        "not-understood",
        "internal",
        "no-block",
    ] {
        assert!(by_reason[reason].as_u64().unwrap() > 0, "{reason}: {rows}");
    }
    assert_eq!(by_reason["conflict"], serde_json::Value::Null, "{rows}");
    assert_eq!(rows["proposed"], 2, "{rows}");

    // A real run stores the name only, with an empty comment, and the second
    // run stores nothing new.
    let applied = ok(sclbench(&[
        "hmi".as_ref(),
        "propose".as_ref(),
        store.as_os_str(),
        "--connection".as_ref(),
        "0".as_ref(),
    ]));
    assert!(applied.contains("proposed\t#"), "{applied}");
    let names = json(sclbench(&[
        "names".as_ref(),
        store.as_os_str(),
        "--status".as_ref(),
        "proposed".as_ref(),
        "--json".as_ref(),
    ]));
    let rows = names.as_array().unwrap();
    let stored = rows
        .iter()
        .find(|row| row["name"] == "Third_Tag")
        .expect("stored proposal");
    assert_eq!(stored["comment"], "", "{stored}");
    assert_eq!(stored["source"], "hmi", "{stored}");
    assert!(
        rows.iter().all(|row| row["name"] != "Pump value"
            && row["name"] != "address comment"
            && row["comment"] != "Pump value"
            && row["comment"] != "address comment"),
        "{names}"
    );
    let second = json(sclbench(&[
        "hmi".as_ref(),
        "propose".as_ref(),
        store.as_os_str(),
        "--connection".as_ref(),
        "0".as_ref(),
        "--dry-run".as_ref(),
        "--json".as_ref(),
    ]));
    assert_eq!(second["proposed"], 0, "{second}");
    let again = second["skips"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["tag"] == "Third_Tag")
        .expect("already proposed line");
    assert!(
        matches!(
            again["reason"].as_str(),
            Some("already-proposed" | "other-proposal")
        ),
        "{again}"
    );

    // Connection 1 proposes Other_Tag at DB20.STAT0 with its comment; the
    // same-label connection is kept apart by its fixed index.
    let one = json(sclbench(&[
        "hmi".as_ref(),
        "propose".as_ref(),
        store.as_os_str(),
        "--connection".as_ref(),
        "1".as_ref(),
        "--dry-run".as_ref(),
        "--json".as_ref(),
    ]));
    let proposals = one["proposals"].as_array().unwrap();
    let other = proposals
        .iter()
        .find(|line| line["name"] == "Other_Tag")
        .expect("Other_Tag proposal");
    assert_eq!(other["comment"], "Pump value", "{one}");
    assert!(
        other["why"]
            .as_str()
            .unwrap()
            .contains("connection 1 \"Line_A\""),
        "{one}"
    );
    assert!(
        proposals.iter().all(|line| line["name"] != "Third_Tag"),
        "{one}"
    );
    let third = one["skips"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["tag"] == "Third_Tag")
        .expect("Third_Tag other-connection");
    assert_eq!(third["reason"], "other-connection", "{third}");
}

/// Several panels of either kind need --panel; the message lists each with
/// its format. `.fwx` proposals keep their checks, with format and hash in
/// the reason and no comment field.
#[test]
fn several_panels_list_their_format_and_fwx_reason_names_format_and_hash() {
    let (dir, store) = propose_store("hmi-propose-panels");
    let rules_bytes = sclbench_hmi::wincc::sample::project_with_rules();
    let rules = write_file(&dir, "rules.hmi", &rules_bytes);
    let panel_bytes = panel_bytes("PanelOne", false);
    let panel = write_file(&dir, "panel_one.fwx", &panel_bytes);
    ok(sclbench(&[
        "hmi".as_ref(),
        "add".as_ref(),
        store.as_os_str(),
        rules.as_os_str(),
        panel.as_os_str(),
    ]));
    let refused = sclbench(&[
        "hmi".as_ref(),
        "propose".as_ref(),
        store.as_os_str(),
        "--dry-run".as_ref(),
    ]);
    assert_ne!(refused.code, 0, "{}", refused.out);
    assert!(
        refused.err.contains("panel_one.fwx (hmi-panel)")
            && refused.err.contains("rules.hmi (hmi-project)")
            && refused.err.contains("--panel NAME"),
        "{}",
        refused.err
    );
    let unknown = sclbench(&[
        "hmi".as_ref(),
        "propose".as_ref(),
        store.as_os_str(),
        "--panel".as_ref(),
        "missing.fwx".as_ref(),
        "--dry-run".as_ref(),
    ]);
    assert_ne!(unknown.code, 0, "{}", unknown.out);
    assert!(
        unknown.err.contains("no kept panel named missing.fwx")
            && unknown.err.contains("panel_one.fwx (hmi-panel)")
            && unknown.err.contains("rules.hmi (hmi-project)"),
        "{}",
        unknown.err
    );
    let fwx = json(sclbench(&[
        "hmi".as_ref(),
        "propose".as_ref(),
        store.as_os_str(),
        "--panel".as_ref(),
        "panel_one.fwx".as_ref(),
        "--dry-run".as_ref(),
        "--json".as_ref(),
    ]));
    assert_eq!(fwx["panel"], "panel_one.fwx", "{fwx}");
    let prefix = sha_prefix(&panel_bytes);
    let proposal = fwx["proposals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["name"] == "ExactTag")
        .expect("ExactTag proposal");
    let why = proposal["why"].as_str().unwrap();
    assert!(
        why.contains("panel panel_one.fwx")
            && why.contains(&format!("sha256 {prefix}"))
            && why.contains("tag \"ExactTag\"")
            && why.contains("DB20.DBW0")
            && !why.contains("format ")
            && !why.contains("connection "),
        "{why}"
    );
    assert!(proposal.get("comment").is_none(), "{proposal}");
    let text = ok(sclbench(&[
        "hmi".as_ref(),
        "propose".as_ref(),
        store.as_os_str(),
        "--panel".as_ref(),
        "panel_one.fwx".as_ref(),
        "--dry-run".as_ref(),
    ]));
    assert!(
        text.contains("would-propose\tDB20\tSTAT0\tExactTag") && !text.contains(" | comment "),
        "{text}"
    );
}
