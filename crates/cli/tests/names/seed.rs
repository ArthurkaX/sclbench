//! Names through the binary on synthetic projects: `names-from` (a store
//! named from its own offline project proposes nothing twice; an upload
//! takes the offline names once) and `withdraw`, `reject`, `recheck` (at the
//! end of the file).

#[path = "../common/mod.rs"]
mod common;

use common::{
    Blk, Folder, Ran, Sub, import, named_project, sclbench, scratch, write_project, write_symbols,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const NAMES: &str =
    "VAR_INPUT\r\n  Speed : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  Spare : INT;\r\nEND_VAR\r\n";

/// Two SCL FCs with their declaration texts, as an offline project holds
/// them: four variables, all named.
fn named_offline(root: &Path) {
    let fc = |number| {
        let mut code = Sub::new(12, &[0x65, 0x00], common::IFACE);
        code.language = 4;
        Blk {
            typ: 12,
            number,
            subs: vec![code],
        }
        .with(Sub::new(5, NAMES.as_bytes(), &[]))
    };
    write_project(
        root,
        &[Folder {
            id: 1,
            blocks: vec![fc(7), fc(8)],
        }],
    );
}

fn run(args: &[&Path]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_sclbench"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
    )
}

fn json(args: &[&str]) -> serde_json::Value {
    let paths: Vec<&Path> = args.iter().map(Path::new).collect();
    let (code, text) = run(&paths);
    assert_eq!(code, 0, "{args:?}: {text}");
    serde_json::from_str(&text).unwrap()
}

fn store(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let dir = scratch(&format!("names-from-own-{name}"));
    let orig = dir.join("plant");
    named_offline(&orig);
    let project = dir.join("plant.sclb");
    import(&orig, &project);
    (orig, dir, project)
}

fn counts(report: &serde_json::Value) -> [u64; 4] {
    ["proposed", "already", "refused", "skipped"].map(|k| report["counts"][k].as_u64().unwrap())
}

#[test]
fn a_store_named_from_its_own_project_proposes_nothing_twice() {
    let (orig, _, project) = store("own");
    let p = project.to_str().unwrap();
    let o = orig.to_str().unwrap();
    // the store keeps the project whole, its declaration texts included:
    // every variable has its name already
    let dry = json(&["names-from", p, o, "--dry-run", "--json"]);
    assert_eq!(counts(&dry), [0, 4, 0, 0]);
    assert_eq!(json(&["names", p, "--json"]).as_array().unwrap().len(), 0);

    let report = json(&["names-from", p, o, "--json"]);
    assert_eq!(counts(&report), [0, 4, 0, 0]);
    let again = json(&["names-from", p, o, "--json"]);
    assert_eq!(counts(&again), [0, 4, 0, 0]);
    assert_eq!(json(&["names", p, "--json"]).as_array().unwrap().len(), 0);
}

#[test]
fn a_spec_that_names_no_project_is_refused() {
    let (_, _, project) = store("refused");
    let p = project.to_str().unwrap();
    let (code, text) = run(&[
        Path::new("names-from"),
        Path::new(p),
        Path::new("/nonexistent"),
    ]);
    assert_eq!(code, 1);
    assert!(text.is_empty());
}

/// The other direction: an upload keeps no declaration text, so the names
/// of the offline project with the same interfaces are proposed, once.
#[test]
fn an_upload_takes_the_names_of_the_offline_project_once() {
    let dir = scratch("names-from-upload");
    let offline = dir.join("offline");
    named_offline(&offline);
    let upload = dir.join("upload");
    common::named_project(&upload);
    let project = dir.join("upload.sclb");
    import(&upload, &project);
    let (p, o) = (project.to_str().unwrap(), offline.to_str().unwrap());

    let dry = json(&["names-from", p, o, "--dry-run", "--json"]);
    assert_eq!(counts(&dry), [4, 0, 0, 0]);
    assert_eq!(json(&["names", p, "--json"]).as_array().unwrap().len(), 0);

    let report = json(&["names-from", p, o, "--json"]);
    assert_eq!(counts(&report), [4, 0, 0, 0]);
    let names = json(&["names", p, "--json"]);
    let mut got: Vec<(String, String)> = names
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            (
                n["var"].as_str().unwrap().to_owned(),
                n["name"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    got.sort();
    // both FCs, so each variable twice
    let want: Vec<(String, String)> = [
        ("IN0", "Speed"),
        ("IN0", "Speed"),
        ("TEMP1", "Spare"),
        ("TEMP1", "Spare"),
    ]
    .map(|(v, n)| (v.to_owned(), n.to_owned()))
    .into();
    assert_eq!(got, want);
    let again = json(&["names-from", p, o, "--json"]);
    assert_eq!(counts(&again), [0, 4, 0, 0]);
}

/// A donor's symbol table names its wiring (I/Q/PI/PQ) for another plant:
/// `names-from` leaves those rows out unless `--with-io`, and every
/// symbol-table proposal says `donor symbol table`, never `code equal`.
#[test]
fn donor_symbol_table_io_needs_with_io_and_says_its_origin() {
    let dir = scratch("names-from-donor-symbols");
    let upload = dir.join("upload");
    named_project(&upload);
    let project = dir.join("upload.sclb");
    import(&upload, &project);

    let donor = dir.join("donor");
    write_project(
        &donor,
        &[Folder {
            id: 1,
            blocks: vec![Blk::fc(7, &[0x65, 0x00], common::IFACE)],
        }],
    );
    common::write_symbols(
        &donor,
        &[
            ("InputBit", "I 0.0"),
            ("OutputByte", "QB 1"),
            ("InputWord", "IW 256"),
            ("OutputWord", "QW 4"),
            ("InputDword", "ID 8"),
            ("PeripheralIn", "PIW 260"),
            ("PeripheralOut", "PQW 64"),
            ("FlagTag", "M 10.3"),
            ("DelayTag", "T 5"),
            ("CallTag", "FB 12"),
        ],
    );
    let (p, o) = (project.to_str().unwrap(), donor.to_str().unwrap());

    let dry = json(&[
        "names-from",
        p,
        o,
        "--block",
        "SYMBOLS",
        "--dry-run",
        "--json",
    ]);
    assert_eq!(counts(&dry), [3, 0, 0, 0], "{dry}");
    let with_io = json(&[
        "names-from",
        p,
        o,
        "--block",
        "SYMBOLS",
        "--with-io",
        "--dry-run",
        "--json",
    ]);
    assert_eq!(counts(&with_io), [10, 0, 0, 0], "{with_io}");

    let report = json(&["names-from", p, o, "--block", "SYMBOLS", "--json"]);
    assert_eq!(counts(&report), [3, 0, 0, 0], "{report}");
    let rows = json(&["names", p, "--json"]);
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 3, "{rows:?}");
    let mut names: Vec<&str> = rows
        .iter()
        .map(|row| row["name"].as_str().unwrap())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["CallTag", "DelayTag", "FlagTag"]);
    for row in rows {
        let why = row["why"].as_str().unwrap();
        assert!(why.contains("donor symbol table"), "{row:?}");
        assert!(!why.contains("code equal"), "{row:?}");
    }

    let report = json(&[
        "names-from",
        p,
        o,
        "--block",
        "SYMBOLS",
        "--with-io",
        "--json",
    ]);
    assert_eq!(counts(&report), [7, 3, 0, 0], "{report}");
    let rows = json(&["names", p, "--json"]);
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 10, "{rows:?}");
    let names: Vec<&str> = rows
        .iter()
        .map(|row| row["name"].as_str().unwrap())
        .collect();
    for expected in [
        "InputBit",
        "OutputByte",
        "InputWord",
        "OutputWord",
        "InputDword",
        "PeripheralIn",
        "PeripheralOut",
    ] {
        assert!(names.contains(&expected), "{expected}: {names:?}");
    }
    for row in rows {
        let why = row["why"].as_str().unwrap();
        assert!(why.contains("donor symbol table"), "{row:?}");
        assert!(!why.contains("code equal"), "{row:?}");
    }
}

// withdraw, reject and recheck: each changes the state of a proposal, the
// export follows, and a wrong id changes nothing.

const ONE: &str =
    r#"[{"block":"FC7","var":"IN0","name":"Speed","why":"the test","comment":"the speed in"}]"#;

/// A store with the export drawn and one proposal (#1) waiting.
fn proposed(name: &str) -> (PathBuf, String, PathBuf) {
    let dir = scratch(name);
    let plant = dir.join("plant");
    named_project(&plant);
    let store = dir.join("plant.sclb");
    import(&plant, &store);
    let s = store.display().to_string();
    let out = dir.join("out");
    let r = sclbench(&["export", &s, &out.display().to_string()]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let file = dir.join("names.json");
    fs::write(&file, ONE).unwrap();
    let r = sclbench(&["propose", &s, "--file", &file.display().to_string()]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    (dir, s, out)
}

fn read(path: PathBuf) -> String {
    fs::read_to_string(path).unwrap()
}

fn statuses(s: &str) -> Vec<String> {
    let r = sclbench(&["names", s, "--json"]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let rows: serde_json::Value = serde_json::from_str(&r.out).unwrap();
    rows.as_array()
        .unwrap()
        .iter()
        .map(|n| n["status"].as_str().unwrap().to_owned())
        .collect()
}

fn ok(r: Ran) -> String {
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    r.out + &r.err
}

#[test]
fn a_withdrawn_proposal_is_taken_back_and_its_mark_leaves_the_export() {
    let (_dir, s, out) = proposed("decide-withdraw");
    let fc = out.join("blocks/FC7.scl");
    assert!(read(fc.clone()).contains("Speed : INT; // proposed #1: the speed in"));

    // an id that is no proposal withdraws nothing, the good one beside it too
    let r = sclbench(&["withdraw", &s, "1", "99"]);
    assert_eq!(r.code, 1, "{}{}", r.out, r.err);
    assert_eq!(statuses(&s), ["proposed"]);
    assert!(read(fc.clone()).contains("proposed #1"));

    ok(sclbench(&["withdraw", &s, "1"]));
    assert_eq!(statuses(&s), ["withdrawn"]);
    let text = read(fc.clone());
    assert!(
        text.contains("  IN0 : INT;") && !text.contains("proposed"),
        "{text}"
    );

    // withdrawn already: nothing to take back
    let r = sclbench(&["withdraw", &s, "1"]);
    assert_eq!(r.code, 1, "{}{}", r.out, r.err);
    assert!(r.err.contains("withdrawn already"), "{}", r.err);
}

#[test]
fn a_rejected_proposal_stays_decided_and_cannot_be_withdrawn() {
    let (_dir, s, out) = proposed("decide-reject");
    let r = sclbench(&["reject", &s, "99"]);
    assert_eq!(r.code, 1, "{}{}", r.out, r.err);
    assert_eq!(statuses(&s), ["proposed"]);

    ok(sclbench(&["reject", &s, "1"]));
    assert_eq!(statuses(&s), ["rejected"]);
    let text = read(out.join("blocks/FC7.scl"));
    assert!(
        text.contains("  IN0 : INT;") && !text.contains("proposed"),
        "{text}"
    );

    let r = sclbench(&["withdraw", &s, "1"]);
    assert_eq!(r.code, 1, "{}{}", r.out, r.err);
    assert!(r.err.contains("rejected"), "{}", r.err);
    assert_eq!(statuses(&s), ["rejected"]);
}

/// A second proposal waiting for a name the first one holds is refused by
/// today's checks (the rename lands as a proposal waiting beside it):
/// `recheck` lists it, `--withdraw` takes it back and leaves the first.
#[test]
fn recheck_lists_a_proposal_the_checks_refuse_and_withdraws_it() {
    let (_dir, s, out) = proposed("decide-recheck");
    let r = ok(sclbench(&["recheck", &s]));
    assert!(r.contains("recheck\t0 proposals refused"), "{r}");

    ok(sclbench(&["rename", &s, "FC7", "TEMP1", "Speed"]));
    let r = ok(sclbench(&["recheck", &s]));
    assert!(r.contains("refused\t#2\tFC7 TEMP1\t'Speed'"), "{r}");
    assert!(r.contains("recheck\t1 proposals refused, waiting"), "{r}");
    assert_eq!(statuses(&s), ["proposed", "proposed"]);

    let r = ok(sclbench(&["recheck", &s, "--withdraw"]));
    assert!(r.contains("recheck\t1 proposals refused, withdrawn"), "{r}");
    assert_eq!(statuses(&s), ["proposed", "withdrawn"]);
    let text = read(out.join("blocks/FC7.scl"));
    assert!(text.contains("Speed : INT; // proposed #1"), "{text}");
    let r = ok(sclbench(&["recheck", &s]));
    assert!(r.contains("recheck\t0 proposals refused"), "{r}");
}

/// A DB whose structure came from the CPU has positional names and a
/// different interface record from the backup that still has the older
/// names: `--layout` matches the members by offsets and types, takes the
/// UDT members' names and comments, and proposes them (never accepts).
#[test]
fn a_db_layout_taken_from_the_cpu_takes_the_backup_names() {
    let dir = scratch("names-from-layout");
    let backup = dir.join("backup");
    let flat: &[u8] = &[5, 0, 0, 7, 0, 0, 0, 0x11, 4, 2, 1, 4, 5, 4];
    let nested: &[u8] = &[
        5, 0, 0, 13, 0, 0, 0, 0x11, 4, 1, 0x11, 4, 2, 0x11, 4, 1, 1, 4, 5, 4,
    ];
    let db_text = "STRUCT\r\n Header : UDT 1;\r\nEND_STRUCT;";
    let udt_text = "STRUCT\r\n Status : STRUCT\r\n  Empty : BOOL; // empty flag\r\n END_STRUCT;\r\n Count : INT; // count\r\nEND_STRUCT;";
    write_project(
        &backup,
        &[Folder {
            id: 1,
            blocks: vec![
                Blk::db(4, nested, &[0; 6]).with(Sub::new(6, db_text.as_bytes(), &[])),
                Blk::udt(1, udt_text),
            ],
        }],
    );
    let upload = dir.join("upload");
    write_project(
        &upload,
        &[Folder {
            id: 1,
            blocks: vec![Blk::db(4, flat, &[0; 6])],
        }],
    );
    let project = dir.join("upload.sclb");
    import(&upload, &project);
    let (p, o) = (project.to_str().unwrap(), backup.to_str().unwrap());

    let dry = json(&[
        "names-from",
        p,
        o,
        "--block",
        "DB4",
        "--layout",
        "--dry-run",
        "--json",
    ]);
    assert_eq!(counts(&dry), [2, 0, 0, 0], "{dry}");
    assert_eq!(json(&["names", p, "--json"]).as_array().unwrap().len(), 0);

    let report = json(&["names-from", p, o, "--block", "DB4", "--layout", "--json"]);
    assert_eq!(counts(&report), [2, 0, 0, 0], "{report}");
    let rows = json(&["names", p, "--json"]);
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 2);
    let mut got: Vec<(String, String, String, String)> = rows
        .iter()
        .map(|n| {
            (
                n["var"].as_str().unwrap().to_owned(),
                n["name"].as_str().unwrap().to_owned(),
                n["comment"].as_str().unwrap_or("").to_owned(),
                n["why"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect();
    got.sort();
    assert_eq!(got[0].0, "STAT0");
    assert_eq!(got[0].1, "Empty");
    assert_eq!(got[0].2, "empty flag");
    assert!(got[0].3.contains("same offsets and types"), "{}", got[0].3);
    assert_eq!(got[1].0, "STAT1");
    assert_eq!(got[1].1, "Count");
    assert_eq!(got[1].2, "count");
    assert!(
        rows.iter().all(|n| n["status"] == "proposed"),
        "never accepted: {rows:?}"
    );

    // without --layout the changed interface names nothing
    let again = json(&["names-from", p, o, "--block", "DB4", "--dry-run", "--json"]);
    assert_eq!(counts(&again), [0, 0, 0, 0], "{again}");
}

/// An FB interface record with the block's own number in bytes 1..2 and
/// one INT input (IN0).
fn fb_iface(number: u32) -> Vec<u8> {
    let mut bytes = vec![1];
    bytes.extend_from_slice(&(number as u16).to_le_bytes());
    bytes.extend_from_slice(&[2, 0, 0, 0, 5, 1]);
    bytes
}

fn fb_with_names(number: u32, code: &[u8], text: Option<&str>) -> Blk {
    let mut block = Blk {
        typ: 14,
        number,
        subs: vec![Sub::new(14, code, &fb_iface(number))],
    };
    if let Some(text) = text {
        block = block.with(Sub::new(4, text.as_bytes(), &[]));
    }
    block
}

/// A moved pair (upload FB54 <- offline FB57 and the other way round)
/// takes the names under the upload's own number, says so in the why and
/// in the pair lines (text and JSON, with --block and --layout), and
/// leaves the block symbols of both ends out of SYMBOLS.
#[test]
fn names_from_takes_a_moved_pair_but_not_its_block_symbols() {
    let dir = scratch("names-from-moved");
    let offline = dir.join("offline");
    let belt = "VAR_INPUT\r\n  Belt : INT; // runs the belt\r\nEND_VAR";
    let conveyor = "VAR_INPUT\r\n  Conveyor : INT; // moves boxes\r\nEND_VAR";
    write_project(
        &offline,
        &[Folder {
            id: 1,
            blocks: vec![
                fb_with_names(54, &[4, 5, 6], Some(belt)),
                fb_with_names(57, &[1, 2, 3], Some(conveyor)),
            ],
        }],
    );
    write_symbols(
        &offline,
        &[
            ("Role54", "FB       54"),
            ("Role57", "FB       57"),
            ("Role58", "FB       58"),
        ],
    );
    let upload = dir.join("upload");
    write_project(
        &upload,
        &[Folder {
            id: 1,
            blocks: vec![
                fb_with_names(54, &[1, 2, 3], None),
                fb_with_names(57, &[4, 5, 6], None),
            ],
        }],
    );
    let project = dir.join("upload.sclb");
    import(&upload, &project);
    let (p, o) = (project.to_str().unwrap(), offline.to_str().unwrap());

    let dry = json(&["names-from", p, o, "--dry-run", "--json"]);
    assert_eq!(counts(&dry), [3, 0, 0, 0], "{dry}");
    let pairs = dry["pairs"].as_array().unwrap();
    assert_eq!(pairs.len(), 2, "{dry}");
    assert_eq!(
        (
            pairs[0]["block"].as_str(),
            pairs[0]["donor"].as_str(),
            pairs[0]["kind"].as_str()
        ),
        (Some("FB54"), Some("FB57"), Some("moved"))
    );
    assert_eq!(
        (pairs[1]["block"].as_str(), pairs[1]["donor"].as_str()),
        (Some("FB57"), Some("FB54"))
    );

    // one block's filter keeps one pair line; SYMBOLS has no pair and
    // --layout also leaves the moved ends' block symbols out
    let one = json(&["names-from", p, o, "--block", "FB54", "--dry-run", "--json"]);
    assert_eq!(counts(&one), [1, 0, 0, 0], "{one}");
    assert_eq!(one["pairs"].as_array().unwrap().len(), 1, "{one}");
    assert_eq!(one["pairs"][0]["donor"], "FB57");
    let text = sclbench(&["names-from", p, o, "--block", "FB54", "--dry-run"]);
    assert_eq!(text.code, 0, "{}{}", text.out, text.err);
    assert!(
        text.out.contains("FB54 ← FB57 (") && text.out.contains("code and interface equal"),
        "{}",
        text.out
    );
    let symbols = json(&[
        "names-from",
        p,
        o,
        "--block",
        "SYMBOLS",
        "--layout",
        "--dry-run",
        "--json",
    ]);
    assert_eq!(counts(&symbols), [1, 0, 0, 0], "{symbols}");
    assert!(symbols["pairs"].as_array().unwrap().is_empty(), "{symbols}");

    let report = json(&["names-from", p, o, "--json"]);
    assert_eq!(counts(&report), [3, 0, 0, 0], "{report}");
    let rows = json(&["names", p, "--json"]);
    let rows = rows.as_array().unwrap();
    let mut got: Vec<(String, String, String)> = rows
        .iter()
        .map(|n| {
            (
                n["var"].as_str().unwrap().to_owned(),
                n["name"].as_str().unwrap().to_owned(),
                n["why"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect();
    got.sort();
    assert_eq!(got.len(), 3, "{rows:?}");
    let has = |var: &str, name: &str| got.iter().any(|(v, n, _)| v == var && n == name);
    assert!(has("IN0", "Conveyor"), "{rows:?}");
    assert!(has("IN0", "Belt"), "{rows:?}");
    assert!(has("FB 58", "Role58"), "{rows:?}");
    assert!(
        !has("FB 54", "Role54") && !has("FB 57", "Role57"),
        "{rows:?}"
    );
    assert!(
        rows.iter().any(|n| n["why"]
            .as_str()
            .is_some_and(|w| w.contains("code equal, donor block FB57"))),
        "{rows:?}"
    );
}

/// The read paths take the names of a moved pair: `project stl
/// --names-from` overlays them on the upload's interface, prints one pair
/// line per used pair (filtered by the requested block), keeps raw code
/// equal, and names an instance DB through its upload FB, never through
/// the donor FB's own instance DB.
#[test]
fn project_stl_names_from_applies_a_moved_pair_and_its_instance_db() {
    let dir = scratch("stl-names-from-moved");
    let stat_iface = |number: u32| {
        let mut bytes = vec![1];
        bytes.extend_from_slice(&(number as u16).to_le_bytes());
        bytes.extend_from_slice(&[4, 0, 0, 0, 5, 4, 5, 4]);
        bytes
    };
    let fb = |number: u32, code: &[u8], text: Option<&str>| {
        let mut block = Blk {
            typ: 14,
            number,
            subs: vec![Sub::new(14, code, &stat_iface(number))],
        };
        if let Some(text) = text {
            block = block.with(Sub::new(4, text.as_bytes(), &[]));
        }
        block
    };
    let db = |number: u32, fb: u32, text: Option<&str>| {
        let mut interface = vec![0x0a, fb as u8, (fb >> 8) as u8];
        interface.extend_from_slice(&[7, 0, 0, 0, 0x11, 4, 2, 5, 4, 5, 4]);
        let mut block = Blk::db(number, &interface, &[1, 0, 0, 0, 2, 0, 0, 0]);
        if let Some(text) = text {
            block = block.with(Sub::new(6, text.as_bytes(), &[]));
        }
        block
    };
    let belt = "VAR\r\n  Belt : INT;\r\n  Next : INT;\r\nEND_VAR";
    let conveyor = "VAR\r\n  Conveyor : INT;\r\n  Follow : INT;\r\nEND_VAR";
    let offline = dir.join("offline");
    write_project(
        &offline,
        &[Folder {
            id: 1,
            blocks: vec![
                fb(54, &[4, 5, 6], Some(belt)),
                fb(57, &[1, 2, 3], Some(conveyor)),
                db(10, 54, Some("VAR\r\n  DonorOnly : INT;\r\nEND_VAR")),
            ],
        }],
    );
    let upload = dir.join("upload");
    write_project(
        &upload,
        &[Folder {
            id: 1,
            blocks: vec![
                fb(54, &[1, 2, 3], None),
                fb(57, &[4, 5, 6], None),
                db(10, 57, None),
            ],
        }],
    );
    let project = dir.join("upload.sclb");
    import(&upload, &project);
    let p = project.to_str().unwrap();
    let o = offline.to_str().unwrap();

    let stl = |block: &str| {
        sclbench(&[
            "project",
            "stl",
            "--folder",
            "00000001",
            "--names-from",
            o,
            p,
            block,
        ])
    };
    let fb57 = stl("FB57");
    assert_eq!(fb57.code, 0, "{}{}", fb57.out, fb57.err);
    assert!(fb57.out.contains("Belt : INT;"), "{}", fb57.out);
    assert!(fb57.out.contains("Next : INT;"), "{}", fb57.out);
    assert!(!fb57.out.contains("Conveyor"), "{}", fb57.out);
    assert!(
        fb57.err.contains("FB57 ← FB54 (") && fb57.err.contains("code and interface equal"),
        "{}",
        fb57.err
    );
    assert!(!fb57.err.contains("FB54 ←"), "{}", fb57.err);

    let fb54 = stl("FB54");
    assert_eq!(fb54.code, 0, "{}{}", fb54.out, fb54.err);
    assert!(fb54.out.contains("Conveyor : INT;"), "{}", fb54.out);
    assert!(
        fb54.err.contains("FB54 ← FB57 (") && !fb54.err.contains("FB57 ←"),
        "{}",
        fb54.err
    );

    let db10 = stl("DB10");
    assert_eq!(db10.code, 0, "{}{}", db10.out, db10.err);
    assert!(db10.out.contains("Belt :="), "{}", db10.out);
    assert!(db10.out.contains("Next :="), "{}", db10.out);
    assert!(!db10.out.contains("DonorOnly"), "{}", db10.out);
    assert!(!db10.out.contains("STAT0"), "{}", db10.out);
    assert!(!db10.err.contains("←"), "{}", db10.err);

    let raw_plain = sclbench(&["project", "stl", "--folder", "00000001", "--raw", p, "FB57"]);
    let raw_named = sclbench(&[
        "project",
        "stl",
        "--folder",
        "00000001",
        "--raw",
        "--names-from",
        o,
        p,
        "FB57",
    ]);
    assert_eq!(raw_plain.code, 0);
    assert_eq!(raw_named.code, 0);
    assert_eq!(raw_plain.out, raw_named.out);
    assert!(raw_named.err.contains("FB57 ← FB54 ("));
}

/// `symbols --unnamed` lists only what is still under its address with no
/// proposal waiting; `--waiting` shows the symbols whose proposal waits.
#[test]
fn symbols_unnamed_skips_waiting_proposals_and_waiting_lists_them() {
    let dir = scratch("symbols-waiting");
    let plant = dir.join("plant");
    common::project_with_dbs(&plant);
    let project = dir.join("plant.sclb");
    import(&plant, &project);
    let s = project.display().to_string();
    let listed = |flags: &[&str]| -> Vec<String> {
        let mut args = vec!["symbols", s.as_str()];
        args.extend_from_slice(flags);
        args.push("--json");
        let mut got: Vec<String> = json(&args)
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["var"].as_str().unwrap().to_owned())
            .collect();
        got.sort();
        got
    };

    // I 0.0, I 0.1, IB 1, QW 4 and PQW 300 are used by the code and unnamed,
    // as are the blocks the program holds
    assert_eq!(
        listed(&["--unnamed"]),
        [
            "DB 20", "DB 21", "DB 22", "FC 7", "I 0.0", "I 0.1", "IB 1", "PQW 300", "QW 4"
        ]
    );

    ok(sclbench(&["rename", &s, "SYMBOLS", "I 0.0", "InputZero"]));
    ok(sclbench(&[
        "rename", &s, "SYMBOLS", "I 0.1", "InputOne", "--accept",
    ]));
    // the waiting proposal is no longer unnamed; the accepted name either
    assert_eq!(
        listed(&["--unnamed"]),
        ["DB 20", "DB 21", "DB 22", "FC 7", "IB 1", "PQW 300", "QW 4"]
    );
    assert_eq!(listed(&["--waiting"]), ["I 0.0"]);
}

/// `accept` and `reject` by query: filters combine with AND, several values
/// of one filter with OR, `--dry-run` prints the count and a sample, and a
/// rerun selects only what is still waiting. Ids still work.
#[test]
fn accept_and_reject_select_waiting_proposals_by_query() {
    use sclbench_db::{NameSource, NewName, Store, VarRef};
    let dir = scratch("decide-query");
    let plant = dir.join("plant");
    named_project(&plant);
    let project = dir.join("plant.sclb");
    import(&plant, &project);
    let s = project.display().to_string();
    let rows = [
        (
            "FC7",
            "IN0",
            "Start",
            NameSource::Offline,
            "offline project folder 00000001: code equal",
        ),
        (
            "FC7",
            "TEMP1",
            "Scratch",
            NameSource::Offline,
            "offline project folder 00000001: interface equal, code differs",
        ),
        (
            "SYMBOLS",
            "I 0.0",
            "InputBit",
            NameSource::IoTruth,
            "IO list tags.csv:1: InputBit",
        ),
        (
            "SYMBOLS",
            "Q 0.0",
            "OutputBit",
            NameSource::IoTruth,
            "IO list tags.csv:2: OutputBit",
        ),
        (
            "SYMBOLS",
            "M 10.0",
            "MemBit",
            NameSource::Offline,
            "offline project folder 00000001: donor symbol table",
        ),
        ("FC8", "IN0", "Other", NameSource::Agent, "the test"),
        (
            "FC8",
            "TEMP1",
            "PanelVal",
            NameSource::Hmi,
            "panel Demo: tag \"PanelVal\" at DB1.DBW0",
        ),
        (
            "SYMBOLS",
            "IW 256",
            "WordIn",
            NameSource::IoTruth,
            "IO list tags.csv:3: WordIn",
        ),
    ];
    {
        let mut store = Store::open(&project).unwrap();
        for (block, var, name, source, why) in rows {
            let var = VarRef {
                program: "00000001".into(),
                block: block.into(),
                var: var.into(),
            };
            store
                .propose(&NewName {
                    var: &var,
                    name,
                    comment: "",
                    why,
                    source,
                    data_type: "",
                })
                .unwrap();
        }
    }
    let status = |id: usize| -> String {
        let names = json(&["names", &s, "--json"]);
        names
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == id)
            .map(|row| row["status"].as_str().unwrap().to_owned())
            .unwrap()
    };
    let dry = |args: &[&str]| -> String {
        let mut full = vec!["accept", s.as_str()];
        full.extend_from_slice(args);
        full.push("--dry-run");
        ok(sclbench(&full))
    };

    // each filter class, and the sample names the selected proposals
    let out = dry(&["--source", "io-truth"]);
    assert!(out.contains("would accept 3 proposals; sample 3:"), "{out}");
    assert!(out.contains("#3\tproposed\tio-truth"), "{out}");
    assert!(out.contains("#4\tproposed\tio-truth"), "{out}");
    assert!(out.contains("#8\tproposed\tio-truth"), "{out}");
    assert!(out.contains("I 0.0") && out.contains("IW 256"), "{out}");
    let out = dry(&["--block", "fc7"]);
    assert!(out.contains("would accept 2 proposals"), "{out}");
    let out = dry(&["--why-class", "code_equal"]);
    assert!(out.contains("would accept 1 proposal; sample 1:"), "{out}");
    assert!(out.contains("#1\tproposed\toffline"), "{out}");
    let out = dry(&["--why-class", "interface_equal"]);
    assert!(out.contains("would accept 1 proposal"), "{out}");
    assert!(out.contains("#2\t"), "{out}");
    let out = dry(&["--why-class", "donor_symbol_table"]);
    assert!(out.contains("would accept 1 proposal"), "{out}");
    assert!(out.contains("#5\t"), "{out}");
    let out = dry(&["--var-kind", "I,Q"]);
    assert!(out.contains("would accept 3 proposals"), "{out}");
    assert!(
        out.contains("#3\t") && out.contains("#4\t") && out.contains("#8\t"),
        "{out}"
    );
    let out = dry(&["--var-kind", "IN"]);
    assert!(out.contains("would accept 2 proposals"), "{out}");
    // filters combine with AND
    let out = dry(&[
        "--source",
        "offline",
        "--block",
        "FC7",
        "--why-class",
        "code_equal",
        "--var-kind",
        "IN",
    ]);
    assert!(out.contains("would accept 1 proposal; sample 1:"), "{out}");
    assert!(out.contains("#1\t"), "{out}");
    assert_eq!(status(1), "proposed");

    // one call decides the io-truth batch; the same call again continues
    // with nothing left and changes nothing
    let first = ok(sclbench(&["accept", &s, "--source", "io-truth"]));
    assert_eq!(first.lines().count(), 3, "{first}");
    for id in [3, 4, 8] {
        assert_eq!(status(id), "accepted", "#{id}");
    }
    for id in [1, 2, 5, 6, 7] {
        assert_eq!(status(id), "proposed", "#{id}");
    }
    ok(sclbench(&["accept", &s, "--source", "io-truth"]));
    assert_eq!(status(3), "accepted");

    // reject by query, and ids still work beside queries
    ok(sclbench(&[
        "reject", &s, "--block", "FC8", "--source", "hmi",
    ]));
    assert_eq!(status(7), "rejected");
    assert_eq!(status(6), "proposed");
    ok(sclbench(&["accept", &s, "1"]));
    assert_eq!(status(1), "accepted");

    // all waiting is exactly what is left, and a rerun does nothing
    let out = ok(sclbench(&["accept", &s, "--all-waiting", "--dry-run"]));
    assert!(out.contains("would accept 3 proposals; sample 3:"), "{out}");
    assert!(
        out.contains("#2\t") && out.contains("#5\t") && out.contains("#6\t"),
        "{out}"
    );
    ok(sclbench(&["reject", &s, "--all-waiting"]));
    for id in [2, 5, 6] {
        assert_eq!(status(id), "rejected", "#{id}");
    }
    let again = ok(sclbench(&["reject", &s, "--all-waiting"]));
    assert!(again.is_empty(), "{again}");
    let none = ok(sclbench(&["accept", &s, "--all-waiting", "--dry-run"]));
    assert!(
        none.contains("would accept 0 proposals; sample 0:"),
        "{none}"
    );

    // a filter without a selector is refused instead of deciding all
    let bad = sclbench(&["accept", &s]);
    assert_eq!(bad.code, 1, "{}{}", bad.out, bad.err);
    assert!(
        bad.err.contains("give proposal ids or a filter"),
        "{}",
        bad.err
    );
}

/// Two copies of a synthetic store with `rows` proposed in order, so a
/// batch decision and the same decisions one id per call can be compared.
struct Copies {
    _dir: PathBuf,
    batch: String,
    single: String,
}

fn decision_copies(name: &str, rows: &[(&str, &str, &str)]) -> Copies {
    use sclbench_db::{NameSource, NewName, Store, VarRef};
    let dir = scratch(name);
    let upload = dir.join("plant");
    let nested: &[u8] = &[
        5, 0, 0, 13, 0, 0, 0, 0x11, 4, 1, 0x11, 4, 2, 0x11, 4, 1, 1, 4, 5, 4,
    ];
    let mut scl = Sub::new(12, &[0x65, 0x00], common::IFACE);
    scl.language = 4;
    write_project(
        &upload,
        &[Folder {
            id: 1,
            blocks: vec![
                Blk {
                    typ: 12,
                    number: 7,
                    subs: vec![scl],
                },
                Blk::fc(8, &[0x65, 0x00], common::IFACE),
                Blk::db(4, nested, &[0; 6]),
            ],
        }],
    );
    common::write_symbols(
        &upload,
        &[("OldInput", "I 0.0"), ("OldFc", "FC 7"), ("OldDb", "DB 4")],
    );
    let base = dir.join("base.sclb");
    import(&upload, &base);
    {
        let mut store = Store::open(&base).unwrap();
        for (block, var, name) in rows {
            let var = VarRef {
                program: "00000001".into(),
                block: (*block).into(),
                var: (*var).into(),
            };
            store
                .propose(&NewName {
                    var: &var,
                    name,
                    comment: "",
                    why: "the test",
                    source: NameSource::Agent,
                    data_type: "",
                })
                .unwrap();
        }
    }
    let batch = dir.join("batch.sclb");
    let single = dir.join("single.sclb");
    fs::copy(&base, &batch).unwrap();
    fs::copy(&base, &single).unwrap();
    Copies {
        _dir: dir,
        batch: batch.display().to_string(),
        single: single.display().to_string(),
    }
}

fn all_names(s: &str) -> serde_json::Value {
    json(&["names", s, "--json"])
}

fn same_calls(c: &Copies, calls: &[(&str, &[&str])]) {
    for &(verb, ids) in calls {
        let mut args = vec![verb, c.batch.as_str()];
        args.extend_from_slice(ids);
        let batch = sclbench(&args);
        assert_eq!(batch.code, 0, "{verb} {ids:?}: {}{}", batch.out, batch.err);
        let mut one_at_a_time = String::new();
        for id in ids {
            let single = sclbench(&[verb, c.single.as_str(), id]);
            assert_eq!(single.code, 0, "{verb} #{id}: {}{}", single.out, single.err);
            one_at_a_time.push_str(&single.out);
        }
        assert_eq!(batch.out, one_at_a_time, "{verb} {ids:?}");
        assert_eq!(
            all_names(&c.batch),
            all_names(&c.single),
            "name rows after {verb} {ids:?}"
        );
    }
}

/// The cache an `accept` batch keeps per program and block gives the same
/// name rows and messages as deciding one id per call: a STRUCT root with
/// its members, colliding names, a symbol beside a variable of the same
/// block, a refused id in the middle and reject mixed with accept.
#[test]
fn a_batch_decision_equals_deciding_one_id_per_call() {
    // valid batches: STRUCT root and its members, a symbol and variables of
    // the same blocks (FC7/FC 7, DB4/DB 4), an address admitted from the
    // wiring, and a reject batch between the accepts
    let c = decision_copies(
        "decide-batch-equals-calls",
        &[
            ("DB4", "STAT0", "Header"),
            ("DB4", "STAT0.STAT1", "Block"),
            ("DB4", "STAT0.STAT1.STAT2", "Flag"),
            ("DB4", "STAT0.STAT3", "Count"),
            ("FC7", "IN0", "Start"),
            ("FC7", "TEMP1", "Spare"),
            ("FC8", "IN0", "Other"),
            ("FC8", "TEMP1", "OtherTemp"),
            ("SYMBOLS", "FC 7", "MainController"),
            ("SYMBOLS", "I 0.0", "InputZero"),
            ("SYMBOLS", "DB 4", "DataBlock"),
            ("SYMBOLS", "M 10.0", "MemoryBit"),
        ],
    );
    same_calls(
        &c,
        &[
            ("accept", &["1", "2", "3", "4"]),
            ("reject", &["7", "8"]),
            ("accept", &["5", "6", "9", "10", "11", "12"]),
        ],
    );
    let rows = all_names(&c.batch);
    let rows = rows.as_array().unwrap();
    for id in 1..=12 {
        let row = rows.iter().find(|r| r["id"] == id).unwrap();
        let status = match id {
            7 | 8 => "rejected",
            _ => "accepted",
        };
        assert_eq!(row["status"], status, "#{id}: {row}");
    }

    // a STRUCT root and its members accepted in one batch rename the
    // children's shown paths; a later member colliding with a renamed child
    // names the path `Header.Block`, as deciding one id per call does
    let c = decision_copies(
        "decide-batch-equals-struct-collision",
        &[
            ("DB4", "STAT0", "Header"),
            ("DB4", "STAT0.STAT1", "Block"),
            ("DB4", "STAT0.STAT1.STAT2", "Flag"),
            ("DB4", "STAT0.STAT3", "Block"),
        ],
    );
    let batch = sclbench(&["accept", &c.batch, "1", "2", "3", "4"]);
    assert_eq!(batch.code, 1, "{}{}", batch.out, batch.err);
    for id in ["1", "2", "3"] {
        ok(sclbench(&["accept", &c.single, id]));
    }
    let single = sclbench(&["accept", &c.single, "4"]);
    assert_eq!(single.code, 1, "{}{}", single.out, single.err);
    assert_eq!(batch.err, single.err);
    assert!(
        batch
            .err
            .contains("is taken in the STRUCT by STAT0.STAT1 (Header.Block)"),
        "{}",
        batch.err
    );
    assert!(
        all_names(&c.batch)
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["status"] == "proposed"),
        "the whole batch stays unchanged"
    );

    // two proposals colliding on one name in a block: the second is refused
    // against the first name accepted in the same batch, and a valid third
    // id after it is not written either
    let c = decision_copies(
        "decide-batch-equals-collision",
        &[
            ("FC7", "IN0", "Speed"),
            ("FC7", "TEMP1", "SPEED"),
            ("FC8", "IN0", "Other"),
        ],
    );
    let batch = sclbench(&["accept", &c.batch, "1", "2", "3"]);
    assert_eq!(batch.code, 1, "{}{}", batch.out, batch.err);
    ok(sclbench(&["accept", &c.single, "1"]));
    let single = sclbench(&["accept", &c.single, "2"]);
    assert_eq!(single.code, 1, "{}{}", single.out, single.err);
    assert_eq!(batch.err, single.err);
    assert!(
        batch
            .err
            .contains("'SPEED' is taken in the block by IN0 (Speed)"),
        "{}",
        batch.err
    );
    assert!(
        all_names(&c.batch)
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["status"] == "proposed"),
        "the whole batch stays unchanged"
    );

    // a refused id in the middle (a keyword as the name): nothing before or
    // after it is written, and the message is the one that call gives alone
    let c = decision_copies(
        "decide-batch-equals-refused-middle",
        &[
            ("FC7", "IN0", "Start"),
            ("FC7", "TEMP1", "INT"),
            ("FC8", "IN0", "Other"),
        ],
    );
    let batch = sclbench(&["accept", &c.batch, "1", "2", "3"]);
    assert_eq!(batch.code, 1, "{}{}", batch.out, batch.err);
    ok(sclbench(&["accept", &c.single, "1"]));
    let single = sclbench(&["accept", &c.single, "2"]);
    assert_eq!(single.code, 1, "{}{}", single.out, single.err);
    assert_eq!(batch.err, single.err);
    assert!(
        all_names(&c.batch)
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["status"] == "proposed"),
        "the whole batch stays unchanged"
    );
}

/// An FB with one INT input and a declaration text naming it.
fn named_fb(number: u32, code: &[u8], name: Option<&str>) -> Blk {
    let text = name.map(single_input_text);
    fb_with_names(number, code, text.as_deref())
}

fn single_input_text(name: &str) -> String {
    format!("VAR_INPUT\r\n  {name} : INT;\r\nEND_VAR")
}

fn write_donor(root: &Path, blocks: Vec<Blk>) {
    write_project(root, &[Folder { id: 1, blocks }]);
}

fn names_of(report: &serde_json::Value) -> Vec<String> {
    let mut names: Vec<String> = report
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["name"].as_str().unwrap().to_owned())
        .collect();
    names.sort();
    names
}

fn block_report<'a>(report: &'a serde_json::Value, block: &str) -> &'a serde_json::Value {
    report["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["block"] == block)
        .unwrap_or_else(|| panic!("no block {block}: {report}"))
}

/// Several donors: the class order (Exact > Moved > InterfaceOnly), the
/// earlier donor on a tie, alternatives only at the same class, a donor
/// without usable text not participating, and a reversed rerun not
/// overwriting a waiting proposal.
#[test]
fn several_donors_choose_one_donor_by_class_and_report_alternatives() {
    let dir = scratch("several-classes");
    let upload = dir.join("upload");
    write_donor(&upload, vec![named_fb(10, &[1, 2, 3], None)]);
    let project = dir.join("upload.sclb");
    import(&upload, &project);
    let p = project.to_str().unwrap();

    let alpha = dir.join("alpha");
    let beta = dir.join("beta");
    let alpha_label = format!("{} folder 00000001", alpha.display());
    let beta_label = format!("{} folder 00000001", beta.display());

    // A InterfaceOnly, B Exact: B wins in both orders.
    write_donor(&alpha, vec![named_fb(10, &[9, 9, 9], Some("FromAlpha"))]);
    write_donor(&beta, vec![named_fb(10, &[1, 2, 3], Some("FromBeta"))]);
    let a = alpha.to_str().unwrap();
    let b = beta.to_str().unwrap();
    for order in [[a, b], [b, a]] {
        let dry = json(&["names-from", p, order[0], order[1], "--dry-run", "--json"]);
        assert_eq!(counts(&dry), [1, 0, 0, 0], "{dry}");
        assert!(
            block_report(&dry, "FB10")["detail"]
                .as_str()
                .unwrap()
                .contains(&beta_label),
            "{dry}"
        );
        assert!(dry.get("alternatives").is_none());
    }
    let report = json(&["names-from", p, a, b, "--json"]);
    assert_eq!(counts(&report), [1, 0, 0, 0], "{report}");
    let rows = json(&["names", p, "--json"]);
    assert_eq!(names_of(&rows), ["FromBeta"]);
    assert!(
        rows[0]["why"].as_str().unwrap().contains(&beta_label),
        "{rows:?}"
    );

    // A Moved, B Exact: B wins. A Moved, B InterfaceOnly: A wins.
    write_donor(&alpha, vec![named_fb(20, &[1, 2, 3], Some("MovedAlpha"))]);
    write_donor(&beta, vec![named_fb(10, &[1, 2, 3], Some("ExactBeta"))]);
    for order in [[a, b], [b, a]] {
        let dry = json(&[
            "names-from",
            p,
            order[0],
            order[1],
            "--block",
            "FB10",
            "--dry-run",
            "--json",
        ]);
        assert!(
            block_report(&dry, "FB10")["detail"]
                .as_str()
                .unwrap()
                .contains(&beta_label),
            "{dry}"
        );
    }
    write_donor(&beta, vec![named_fb(10, &[9, 9, 9], Some("IfaceBeta"))]);
    for order in [[a, b], [b, a]] {
        let dry = json(&[
            "names-from",
            p,
            order[0],
            order[1],
            "--block",
            "FB10",
            "--dry-run",
            "--json",
        ]);
        assert!(
            block_report(&dry, "FB10")["detail"]
                .as_str()
                .unwrap()
                .contains(&alpha_label),
            "{dry}"
        );
    }

    // Both Exact, different names: first in the command, the other in also
    // and alternatives; same names: no also; a weaker class: no also.
    write_donor(&alpha, vec![named_fb(10, &[1, 2, 3], Some("First"))]);
    write_donor(&beta, vec![named_fb(10, &[1, 2, 3], Some("Second"))]);
    let dry = json(&["names-from", p, a, b, "--dry-run", "--json"]);
    let line = block_report(&dry, "FB10");
    assert_eq!(
        line["alternatives"].as_array().unwrap(),
        &[serde_json::json!({
            "var": "IN0",
            "name": "Second",
            "donor": beta_label,
        })]
    );
    assert!(line["detail"].as_str().unwrap().contains(&alpha_label));
    let text = sclbench(&["names-from", p, a, b, "--dry-run"]);
    assert_eq!(text.code, 0, "{}{}", text.out, text.err);
    assert!(
        text.out
            .contains(&format!("also\tFB10\tIN0\tSecond\t{beta_label}")),
        "{}",
        text.out
    );
    let reversed = json(&["names-from", p, b, a, "--dry-run", "--json"]);
    let line = block_report(&reversed, "FB10");
    assert!(line["detail"].as_str().unwrap().contains(&beta_label));
    assert_eq!(line["alternatives"][0]["name"], "First");
    assert_eq!(line["alternatives"][0]["donor"], alpha_label.as_str());
    write_donor(&beta, vec![named_fb(10, &[1, 2, 3], Some("First"))]);
    let same = json(&["names-from", p, a, b, "--dry-run", "--json"]);
    assert!(
        block_report(&same, "FB10")
            .get("alternatives")
            .is_none_or(|v| v.as_array().is_some_and(Vec::is_empty)),
        "{same}"
    );
    let same_text = sclbench(&["names-from", p, a, b, "--dry-run"]);
    assert!(!same_text.out.contains("also\t"), "{}", same_text.out);
    write_donor(&beta, vec![named_fb(20, &[1, 2, 3], Some("OtherMoved"))]);
    let weaker = json(&["names-from", p, a, b, "--dry-run", "--json"]);
    assert!(
        block_report(&weaker, "FB10")
            .get("alternatives")
            .is_none_or(|v| v.as_array().is_some_and(Vec::is_empty)),
        "{weaker}"
    );

    // One run stores the first donor's name, the same run adds nothing,
    // and a reversed run leaves the waiting proposal alone.
    write_donor(&beta, vec![named_fb(10, &[1, 2, 3], Some("Second"))]);
    let store_upload = dir.join("store-upload");
    write_donor(&store_upload, vec![named_fb(10, &[1, 2, 3], None)]);
    let store = dir.join("store.sclb");
    import(&store_upload, &store);
    let p = store.to_str().unwrap();
    let first = json(&["names-from", p, a, b, "--json"]);
    assert_eq!(counts(&first), [1, 0, 0, 0], "{first}");
    let rows = json(&["names", p, "--json"]);
    assert_eq!(names_of(&rows), ["First"]);
    assert!(rows[0]["why"].as_str().unwrap().contains(&alpha_label));
    let again = json(&["names-from", p, a, b, "--json"]);
    assert_eq!(counts(&again), [0, 1, 0, 0], "{again}");
    let swapped = json(&["names-from", p, b, a, "--json"]);
    assert_eq!(counts(&swapped), [0, 0, 1, 0], "{swapped}");
    assert_eq!(json(&["names", p, "--json"]).as_array().unwrap().len(), 1);
    assert!(
        swapped["blocks"][0]["refused"][0]["why"]
            .as_str()
            .unwrap()
            .contains("waits for it already"),
        "{swapped}"
    );

    // Exact without text does not participate; InterfaceOnly with names does.
    let fresh_upload = dir.join("fresh-upload");
    write_donor(&fresh_upload, vec![named_fb(10, &[1, 2, 3], None)]);
    let fresh = dir.join("fresh.sclb");
    import(&fresh_upload, &fresh);
    let p_fresh = fresh.to_str().unwrap();
    let no_text = dir.join("no-text");
    let fallback = dir.join("fallback");
    write_donor(&no_text, vec![named_fb(10, &[1, 2, 3], None)]);
    write_donor(&fallback, vec![named_fb(10, &[9, 9, 9], Some("Fallback"))]);
    let dry = json(&[
        "names-from",
        p_fresh,
        no_text.to_str().unwrap(),
        fallback.to_str().unwrap(),
        "--block",
        "FB10",
        "--dry-run",
        "--json",
    ]);
    assert_eq!(counts(&dry), [1, 0, 0, 0], "{dry}");
    assert!(
        block_report(&dry, "FB10")["detail"]
            .as_str()
            .unwrap()
            .contains("fallback folder 00000001"),
        "{dry}"
    );
}

/// Symbols choose per address, a block symbol follows its block's donor,
/// and I/Q stays out without `--with-io`.
#[test]
fn several_donors_symbols_follow_the_rule() {
    let dir = scratch("several-symbols");
    let upload = dir.join("upload");
    write_donor(&upload, vec![named_fb(1, &[1, 2, 3], None)]);
    let project = dir.join("upload.sclb");
    import(&upload, &project);
    let p = project.to_str().unwrap();

    let alpha = dir.join("alpha");
    let beta = dir.join("beta");
    let a = alpha.to_str().unwrap();
    let b = beta.to_str().unwrap();
    let alpha_label = format!("{} folder 00000001", alpha.display());
    let beta_label = format!("{} folder 00000001", beta.display());
    write_donor(&alpha, vec![named_fb(1, &[9, 9, 9], Some("FbAlpha"))]);
    write_donor(&beta, vec![named_fb(1, &[1, 2, 3], Some("FbBeta"))]);

    // Symbols: both, only A, only B, block symbol follows FB1's donor B;
    // I/Q needs --with-io.
    common::write_symbols(
        &alpha,
        &[
            ("TagA", "M       10.3"),
            ("OnlyA", "M       20.0"),
            ("RoleA", "FB       1"),
            ("InputA", "I       0.0"),
        ],
    );
    common::write_symbols(
        &beta,
        &[
            ("TagB", "M       10.3"),
            ("OnlyB", "M       30.0"),
            ("RoleB", "FB       1"),
            ("OutputB", "Q       0.0"),
        ],
    );
    let symbols = json(&["names-from", p, a, b, "--block", "SYMBOLS", "--json"]);
    assert_eq!(counts(&symbols), [4, 0, 0, 0], "{symbols}");
    let rows = json(&["names", p, "--json"]);
    let rows = rows.as_array().unwrap();
    let mut got: Vec<(String, String)> = rows
        .iter()
        .map(|row| {
            (
                row["name"].as_str().unwrap().to_owned(),
                row["why"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    got.sort();
    assert_eq!(
        got.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
        ["OnlyA", "OnlyB", "RoleB", "TagA"]
    );
    let why_of = |name: &str| {
        got.iter()
            .find(|(n, _)| n == name)
            .map(|(_, why)| why.as_str())
            .unwrap()
    };
    assert!(why_of("TagA").contains(&alpha_label), "{got:?}");
    assert!(why_of("OnlyA").contains(&alpha_label), "{got:?}");
    assert!(why_of("OnlyB").contains(&beta_label), "{got:?}");
    assert!(why_of("RoleB").contains(&beta_label), "{got:?}");

    let with_io = json(&[
        "names-from",
        p,
        a,
        b,
        "--block",
        "SYMBOLS",
        "--with-io",
        "--json",
    ]);
    assert_eq!(counts(&with_io), [2, 4, 0, 0], "{with_io}");
    let rows = json(&["names", p, "--json"]);
    assert_eq!(
        names_of(&rows),
        ["InputA", "OnlyA", "OnlyB", "OutputB", "RoleB", "TagA"]
    );
}

/// Refusals before any write: the same donor spelled two ways, --layout
/// with two donors, and a second donor that does not open all leave the
/// store without new names.
#[test]
fn several_donors_refuse_duplicate_layout_and_missing_before_writing() {
    let dir = scratch("several-refusals");
    let upload = dir.join("upload");
    write_donor(&upload, vec![named_fb(10, &[1, 2, 3], None)]);
    let project = dir.join("upload.sclb");
    import(&upload, &project);
    let p = project.to_str().unwrap();

    let alpha = dir.join("alpha");
    let beta = dir.join("beta");
    write_donor(&alpha, vec![named_fb(10, &[9, 9, 9], Some("FromAlpha"))]);
    write_donor(&beta, vec![named_fb(10, &[9, 9, 9], Some("FromBeta"))]);
    let a = alpha.to_str().unwrap();
    let b = beta.to_str().unwrap();
    let a_by_file = alpha.join("Plant.s7p");
    let a_file = a_by_file.to_str().unwrap();

    let duplicate = sclbench(&["names-from", p, a, a_file, "--json"]);
    assert_eq!(duplicate.code, 1, "{}{}", duplicate.out, duplicate.err);
    assert!(duplicate.err.contains("given twice"), "{}", duplicate.err);
    let same_store = sclbench(&["names-from", p, "00000001", p, "--json"]);
    assert_eq!(same_store.code, 1, "{}{}", same_store.out, same_store.err);
    let layout = sclbench(&["names-from", p, a, b, "--layout", "--json"]);
    assert_eq!(layout.code, 1, "{}{}", layout.out, layout.err);
    assert!(
        layout.err.contains("--layout takes one OFFLINE"),
        "{}",
        layout.err
    );
    let missing = sclbench(&[
        "names-from",
        p,
        a,
        dir.join("missing").to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(missing.code, 1, "{}{}", missing.out, missing.err);
    assert_eq!(json(&["names", p, "--json"]).as_array().unwrap().len(), 0);
}
