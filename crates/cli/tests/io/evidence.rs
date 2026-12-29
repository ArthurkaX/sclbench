//! `sclbench evidence` through the binary, on a synthetic project: what
//! each kept file gave, what is missing, and where the sources disagree.

#[path = "../common/mod.rs"]
mod common;

use common::{panel_bytes, sclbench, scratch};
use std::{fs, path::Path};

fn ok(args: &[&str]) -> String {
    let r = sclbench(args);
    assert_eq!(r.code, 0, "{args:?}: {}{}", r.out, r.err);
    r.out
}

fn json(store: &str) -> serde_json::Value {
    serde_json::from_str(&ok(&["evidence", store, "--json"])).unwrap()
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> String {
    let path = dir.join(name);
    fs::write(&path, bytes).unwrap();
    path.display().to_string()
}

const HEAD: &str = "Address;Tag;Type;Description;Device;Sheet\n";

/// The project of `common::project`: its FC7 uses I 0.0 among others.
fn plant(name: &str) -> (std::path::PathBuf, String) {
    let dir = scratch(name);
    let step7 = dir.join("plant");
    common::project(&step7);
    let store = dir.join("plant.sclb");
    common::import(&step7, &store);
    (dir, store.display().to_string())
}

#[test]
fn an_empty_project_lists_what_is_not_given_and_is_no_error() {
    let (_, store) = plant("evidence-empty");
    let text = ok(&["evidence", &store]);
    for want in [
        "project\tplant\tstep7-project\t",
        "not given\toffline project\t",
        "not given\tpanels\t",
        "not given\tdocuments\t",
        "\tsclbench io template ",
        "evidence: 1 projects, 0 panels, 0 IO lists, 0 symbol tables, 0 documents; 0 conflicts",
    ] {
        assert!(text.contains(want), "{want:?} in {text}");
    }
    let report = json(&store);
    let missing = &report["missing"][0];
    assert_eq!(missing["io_described"], 0, "{report}");
    assert!(missing["io_used"].as_u64().unwrap() > 0, "{report}");
}

#[test]
fn each_list_says_what_it_gave_and_two_lists_that_disagree_are_both_quoted() {
    let (dir, store) = plant("evidence-lists");
    let first =
        format!("{HEAD}I 0.0;Start;BOOL;start button;;\nI 99.0;Spare;BOOL;;;\nI 0.1;;BOOL;;;\n");
    let first = write(&dir, "first.csv", first.as_bytes());
    ok(&["io", "import", &store, &first]);
    let before = fs::read(&store).unwrap();
    let report = json(&store);
    let list = &report["io_lists"][0];
    assert_eq!(list["name"], "first.csv");
    assert_eq!(
        (&list["rows"], &list["used"], &list["spare"], &list["blank"]),
        (&2.into(), &1.into(), &1.into(), &1.into()),
        "{report}"
    );
    // a spare channel's name is proposed too
    assert_eq!(list["names"]["proposed"], 2, "{report}");
    assert_eq!(report["missing"][0]["io_described"], 1, "{report}");
    assert_eq!(report["conflicts"], serde_json::json!([]));
    assert_eq!(fs::read(&store).unwrap(), before, "evidence only reads");

    // the same name written another way is no conflict, another name is
    let same = write(
        &dir,
        "same.csv",
        format!("{HEAD}I 0.0;START;BOOL;;;\n").as_bytes(),
    );
    ok(&["io", "import", &store, &same]);
    assert_eq!(json(&store)["conflicts"], serde_json::json!([]));
    let other = write(
        &dir,
        "other.csv",
        format!("{HEAD}I 0.0;Stop;BOOL;;;\n").as_bytes(),
    );
    ok(&["io", "import", &store, &other]);
    let report = json(&store);
    let conflicts = report["conflicts"].as_array().unwrap();
    assert_eq!(conflicts.len(), 1, "{report}");
    assert_eq!(conflicts[0]["address"], "I 0.0");
    let claims = conflicts[0]["claims"].to_string();
    assert!(
        claims.contains("first.csv:2") && claims.contains("other.csv:2"),
        "{claims}"
    );
    assert_eq!(report["io_lists"][2]["conflicts"], 1, "{report}");
    let text = ok(&["evidence", &store]);
    assert!(text.contains("conflict\tI 0.0\t"), "{text}");

    // the corrected file under its own name takes the earlier one's place
    write(
        &dir,
        "other.csv",
        format!("{HEAD}I 0.0;Start;BOOL;;;\n").as_bytes(),
    );
    ok(&["io", "import", &store, &other]);
    let report = json(&store);
    assert_eq!(report["conflicts"], serde_json::json!([]), "{report}");
    let note = report["io_lists"][2]["note"].as_str().unwrap();
    assert!(note.contains("newer list"), "{note}");
}

#[test]
fn a_list_of_an_earlier_version_is_listed_with_its_note() {
    let (_, store) = plant("evidence-earlier");
    let mut db = sclbench_db::Store::open(Path::new(&store)).unwrap();
    let old = b"Address;Tag;Comment\nE 0.0;Old;old thing\n";
    db.add_io_list(Path::new("/in/old.csv"), old, "").unwrap();
    drop(db);
    let text = ok(&["evidence", &store]);
    assert!(
        text.contains("io-list\told.csv\tearlier format, not read; import it again"),
        "{text}"
    );
}

#[test]
fn a_panel_says_how_many_addresses_the_project_has() {
    let (dir, store) = common::store("evidence-panel");
    let store = store.display().to_string();
    let one = write(&dir, "one.fwx", &panel_bytes("PanelOne", false));
    ok(&["hmi", "add", &store, &one]);
    let notes = write(&dir, "notes.txt", b"Pump 1.\nPump 2.\n");
    ok(&["docs", &store, "add", &notes]);
    let report = json(&store);
    let panel = &report["panels"][0];
    assert_eq!(panel["name"], "one.fwx");
    assert_eq!(panel["tags"], 5, "{report}");
    let (all, own) = (&panel["addresses"], &panel["in_project"]);
    // DB99 is not in the project, so not every address is
    assert!(own.as_u64().unwrap() >= 3, "{report}");
    assert!(own.as_u64() < all.as_u64(), "{report}");
    let others = panel["not_in_project"].to_string();
    assert!(others.contains("DB99."), "{others}");
    assert_eq!(panel["several_connections"], false);
    assert_eq!(report["documents"][0]["lines"], 2, "{report}");
    let members = &report["missing"][0]["db_members"];
    assert_eq!(members, 3, "{report}");
    assert_eq!(report["missing"][0]["db_members_bare"], 3, "{report}");

    // its proposals are counted at the panel
    ok(&["hmi", "propose", &store]);
    let report = json(&store);
    let proposed = &report["panels"][0]["names"]["proposed"];
    assert!(proposed.as_u64().unwrap() >= 1, "{report}");
    let bare = report["missing"][0]["db_members_bare"].as_u64().unwrap();
    assert!(bare < 3, "{report}");
}

#[test]
fn an_accepted_db_member_name_disagrees_with_a_panels_tag() {
    let (dir, store) = common::store("evidence-member");
    let store = store.display().to_string();
    let one = write(&dir, "one.fwx", &panel_bytes("PanelOne", false));
    ok(&["hmi", "add", &store, &one]);
    // the panel calls DB20.DBW0 "ExactTag"
    for (name, conflicts) in [("OtherName", 1), ("Exact_Tag", 0), ("Tag", 0)] {
        ok(&["rename", &store, "DB20", "STAT0", name]);
        // a waiting proposal is no claim yet
        let waiting = json(&store)["conflicts"].to_string();
        assert!(!waiting.contains(name), "{name}: {waiting}");
        ok(&["accept", &store, "--all-waiting"]);
        let report = json(&store);
        let found = report["conflicts"].as_array().unwrap();
        assert_eq!(found.len(), conflicts, "{name}: {report}");
        assert_eq!(report["panels"][0]["conflicts"], conflicts, "{name}");
        if conflicts == 1 {
            let claims = found[0]["claims"].to_string();
            assert!(
                claims.contains("OtherName") && claims.contains("ExactTag"),
                "{claims}"
            );
        }
    }
}

#[test]
fn a_panel_with_two_plc_connections_is_not_compared() {
    let (dir, store) = common::store("evidence-multi");
    let store = store.display().to_string();
    let one = write(&dir, "two.fwx", &panel_bytes("PanelTwo", true));
    ok(&["hmi", "add", &store, &one]);
    let text = ok(&["evidence", &store]);
    assert!(
        text.contains("several PLC connections, names not compared"),
        "{text}"
    );
}

#[test]
fn a_project_folder_is_refused() {
    let dir = scratch("evidence-folder");
    common::project(&dir);
    let r = sclbench(&["evidence".as_ref(), dir.as_os_str()]);
    assert_eq!(r.code, 1);
    assert!(r.err.contains("takes a .sclb"), "{}", r.err);
}
