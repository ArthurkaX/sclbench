//! `--names-from` on `project stl` and `project lift` through the binary,
//! on synthetic projects: an upload block keeps no declaration text, and
//! takes the names of the offline block of its number when the interfaces
//! match. The donor is a folder of the project itself, another project
//! (`PATH`, `PATH:FOLDER`) or a `.sclb`.

#[path = "../common/mod.rs"]
mod common;

use common::{Blk, Folder, Ran, Sub, import, sclbench, scratch, write_project, write_symbols};
use std::path::{Path, PathBuf};

const BE: &[u8] = &[0x65, 0x00];
/// IN0 INT, TEMP1 INT.
const IFACE: &[u8] = &[1, 0, 0, 4, 0, 0, 0, 5, 1, 5, 5];
/// IN0 INT, IN1 INT, TEMP2 INT: not the interface of `IFACE`.
const OTHER: &[u8] = &[1, 0, 0, 6, 0, 0, 0, 5, 1, 5, 1, 5, 5];
const NAMES: &str =
    "VAR_INPUT\r\n  Speed : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  Spare : INT;\r\nEND_VAR\r\n";
const OTHER_NAMES: &str = "VAR_INPUT\r\n  Alpha : INT;\r\n  Beta : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  Gamma : INT;\r\nEND_VAR\r\n";

/// An SCL FC with code `BE`; `names` is its declaration text when the
/// project keeps one (an offline project), none for an upload.
fn fc(number: u32, interface: &[u8], names: Option<&str>) -> Blk {
    let mut code = Sub::new(12, BE, interface);
    code.language = 4;
    let mut block = Blk {
        typ: 12,
        number,
        subs: vec![code],
    };
    if let Some(text) = names {
        block = block.with(Sub::new(5, text.as_bytes(), &[]));
    }
    block
}

/// The upload: FC7 with the offline interface, FC8 with another one, FC9
/// that no donor holds.
fn upload() -> Vec<Blk> {
    vec![fc(7, IFACE, None), fc(8, OTHER, None), fc(9, IFACE, None)]
}

/// The offline project: FC7 named, FC8 named under an interface that is
/// not the upload's.
fn offline() -> Vec<Blk> {
    vec![
        fc(7, IFACE, Some(NAMES)),
        fc(8, IFACE, Some(NAMES)),
        fc(10, IFACE, Some(NAMES)),
    ]
}

fn project(dir: &Path, name: &str, folders: Vec<(u32, Vec<Blk>)>) -> PathBuf {
    let root = dir.join(name);
    let folders: Vec<Folder> = folders
        .into_iter()
        .map(|(id, blocks)| Folder { id, blocks })
        .collect();
    write_project(&root, &folders);
    root
}

fn run(what: &str, project: &Path, block: &str, extra: &[&str]) -> Ran {
    let mut args = vec![
        "project".to_owned(),
        what.to_owned(),
        project.display().to_string(),
        block.to_owned(),
    ];
    args.extend(extra.iter().map(|s| s.to_string()));
    sclbench(&args)
}

fn named(out: &str) -> bool {
    out.contains("Speed : INT") && out.contains("Spare : INT")
}

fn generic(out: &str) -> bool {
    out.contains("IN0 : INT") && out.contains("TEMP1 : INT") && !out.contains("Speed")
}

/// Both commands take the same donors: the folder of the project itself,
/// another project's folder or `.sclb`.
fn each_command(project: &Path, block: &str, extra: &[&str], check: impl Fn(&str, &Ran)) {
    for what in ["stl", "lift", "diff-text"] {
        let ran = run(what, project, block, extra);
        assert_eq!(ran.code, 0, "{what} {extra:?}: {}{}", ran.out, ran.err);
        check(what, &ran);
    }
}

#[test]
fn a_folder_of_the_project_itself_names_the_upload() {
    let dir = scratch("names-from-own");
    let p = project(&dir, "p", vec![(1, offline()), (2, upload())]);
    // no --names-from: the upload's generic names
    each_command(&p, "FC7", &["--folder", "2"], |what, r| {
        assert!(generic(&r.out), "{what}: {}", r.out);
        assert!(!r.err.contains("named from"), "{what}: {}", r.err);
    });
    each_command(
        &p,
        "FC7",
        &["--folder", "2", "--names-from", "00000001"],
        |what, r| {
            assert!(named(&r.out), "{what}: {}", r.out);
            assert!(
                r.err.contains("note: 1 blocks named from folder 00000001"),
                "{}",
                r.err
            );
        },
    );
    // the id as the project lists it is not case-sensitive and the folder may be a store's
    let store = dir.join("p.sclb");
    import(&p, &store);
    each_command(
        &store,
        "FC7",
        &["--folder", "2", "--names-from", "00000001"],
        |what, r| {
            assert!(named(&r.out), "{what}: {}", r.out);
        },
    );
}

/// A `.sclb` keeps an offline project imported beside its upload:
/// `STORE:FOLDER` addresses that offline project's folder, in
/// `--names-from` and in `names-from`'s donor spec.
#[test]
fn a_store_spec_addresses_the_kept_offline_project() {
    let dir = scratch("names-from-store-offline");
    let upload_root = project(&dir, "upload", vec![(1, upload())]);
    let offline_root = project(&dir, "offline", vec![(6, offline())]);
    let donor = dir.join("plant.sclb");
    import(&upload_root, &donor);
    let imported = sclbench(&[
        "import",
        "--step7",
        offline_root.to_str().unwrap(),
        donor.to_str().unwrap(),
        "--role",
        "offline",
    ]);
    assert_eq!(imported.code, 0, "{}{}", imported.out, imported.err);

    let spec = format!("{}:00000006", donor.display());
    each_command(
        &upload_root,
        "FC7",
        &["--folder", "1", "--names-from", spec.as_str()],
        |what, r| {
            assert!(named(&r.out), "{what}: {}{}", r.out, r.err);
            assert!(r.err.contains("named from"), "{what}: {}", r.err);
        },
    );

    let target = dir.join("target.sclb");
    import(&upload_root, &target);
    let dry = sclbench(&[
        "names-from",
        target.to_str().unwrap(),
        spec.as_str(),
        "--dry-run",
        "--json",
    ]);
    assert_eq!(dry.code, 0, "{}{}", dry.out, dry.err);
    let report: serde_json::Value = serde_json::from_str(&dry.out).unwrap();
    assert_eq!(report["counts"]["proposed"].as_u64().unwrap(), 2);
}

/// A block whose interface is not the donor's takes no names, and one
/// the donor lacks keeps its own.
#[test]
fn a_block_whose_interface_differs_takes_no_names() {
    let dir = scratch("names-from-iface");
    let p = project(&dir, "p", vec![(1, offline()), (2, upload())]);
    for block in ["FC8", "FC9"] {
        each_command(
            &p,
            block,
            &["--folder", "2", "--names-from", "00000001"],
            |what, r| {
                assert!(
                    !r.out.contains("Speed") && !r.out.contains("Alpha"),
                    "{what} {block}: {}",
                    r.out
                );
                assert!(r.out.contains("IN0 : INT"), "{what} {block}: {}", r.out);
                // only FC7 of the folder matches its donor; the note counts it alone
                assert!(
                    r.err.contains("note: 1 blocks named from"),
                    "{what} {block}: {}",
                    r.err
                );
            },
        );
    }
    // the donor of FC8 has the other interface: it names FC8 where they match
    let p2 = project(
        &dir,
        "q",
        vec![(1, vec![fc(8, OTHER, Some(OTHER_NAMES))]), (2, upload())],
    );
    each_command(
        &p2,
        "FC8",
        &["--folder", "2", "--names-from", "00000001"],
        |what, r| {
            assert!(
                r.out.contains("Alpha : INT") && r.out.contains("Gamma : INT"),
                "{what}: {}",
                r.out
            );
        },
    );
}

#[test]
fn another_project_names_by_path_folder_or_store() {
    let dir = scratch("names-from-other");
    let target = project(&dir, "target", vec![(1, upload())]);
    let donor = project(&dir, "donor", vec![(1, offline())]);
    let many = project(
        &dir,
        "many",
        vec![(1, vec![fc(7, IFACE, None)]), (2, offline())],
    );
    let store = dir.join("donor.sclb");
    import(&donor, &store);
    let many_store = dir.join("many.sclb");
    import(&many, &many_store);
    let spec = |p: &Path, folder: Option<&str>| match folder {
        Some(f) => format!("{}:{f}", p.display()),
        None => p.display().to_string(),
    };
    let specs = [
        // a project folder or store with one block folder needs no folder id
        spec(&donor, None),
        spec(&donor, Some("00000001")),
        spec(&store, None),
        spec(&store, Some("00000001")),
        // one of several folders
        spec(&many, Some("00000002")),
        spec(&many_store, Some("00000002")),
    ];
    // the target has one folder: with and without --folder
    for spec in &specs {
        for folder in [None, Some("00000001")] {
            let mut extra = vec!["--names-from", spec.as_str()];
            if let Some(f) = folder {
                extra.extend(["--folder", f]);
            }
            each_command(&target, "FC7", &extra, |what, r| {
                assert!(named(&r.out), "{what} {extra:?}: {}", r.out);
                assert!(
                    r.err.contains("note: 1 blocks named from"),
                    "{what} {extra:?}: {}",
                    r.err
                );
            });
        }
    }
    // several folders and none given, or one that does not exist: refused
    for spec in [
        spec(&many, None),
        spec(&many, Some("00000009")),
        spec(&dir.join("none"), None),
    ] {
        for what in ["stl", "lift", "diff-text"] {
            let r = run(what, &target, "FC7", &["--names-from", &spec]);
            assert_eq!(r.code, 1, "{what} {spec}: {}{}", r.out, r.err);
            assert!(r.err.contains("--names-from"), "{what} {spec}: {}", r.err);
        }
    }
}

/// `--out` names every block of the folder it writes.
#[test]
fn the_whole_folder_written_takes_the_names_too() {
    let dir = scratch("names-from-out");
    let p = project(&dir, "p", vec![(1, offline()), (2, upload())]);
    let out = dir.join("stl");
    let r = sclbench(&[
        "project".as_ref(),
        "stl".as_ref(),
        p.as_os_str(),
        "--folder".as_ref(),
        "2".as_ref(),
        "--names-from".as_ref(),
        "00000001".as_ref(),
        "--out".as_ref(),
        out.as_os_str(),
    ]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let fc7 = std::fs::read_to_string(out.join("FC7.awl")).unwrap();
    let fc9 = std::fs::read_to_string(out.join("FC9.awl")).unwrap();
    assert!(named(&fc7), "{fc7}");
    assert!(generic(&fc9), "{fc9}");
    assert!(r.err.contains("note: 1 blocks named from"), "{}", r.err);
}

/// `--names-from 1` names from folder 00000001, as `--folder 1` reads it.
#[test]
fn a_short_folder_id_names_as_it_does_for_folder() {
    let dir = scratch("names-from-short");
    let p = project(&dir, "p", vec![(1, offline()), (2, upload())]);
    each_command(
        &p,
        "FC7",
        &["--folder", "2", "--names-from", "1"],
        |what, r| {
            assert!(named(&r.out), "{what}: {}", r.out);
        },
    );
}

/// An FB's offline and upload copies with the same interface and different code:
/// the offline one keeps its declaration text and stored label names (`GO`, `LP`);
/// the upload has neither, so its labels are generated (`M001`, `M002`).
const FB_CODE: &[u8] = &[
    0xff, 0xb8, 0x00, 0x04, // JCN +4 words -> offset 8
    0xff, 0xf8, 0x00, 0x04, // JC  +4 words -> offset 12
    0x00, 0x00, // NOP
    0x00, 0x00, // NOP
    0x00, 0x00, // NOP
    0x65, 0x00, // BE
];
/// The same code with a different second jump opcode.
const FB_CODE_OTHER: &[u8] = &[
    0xff, 0xb8, 0x00, 0x04, 0xff, 0xb8, 0x00, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x65, 0x00,
];
/// One network of 16 bytes, two jumps at words 0 and 2 (offsets 0 and 4).
const NETWORK: &[u8] = &[0x01, 0x00, 0x10, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x00];
/// The same table and the stored label names `GO`, `LP`.
const INFO: &[u8] = &[
    0x01, 0x00, 0x10, 0x00, 0x02, 0x00, b'G', b'O', 0, 0, 0, b'L', b'P', 0, 0, 0,
];

fn fb(number: u32, code: &[u8], names: Option<&str>, info: Option<&[u8]>) -> Blk {
    let mut block = Blk {
        typ: 14,
        number,
        subs: vec![Sub::new(14, code, IFACE).with_extra(NETWORK)],
    };
    if let Some(text) = names {
        block = block.with(Sub::new(4, text.as_bytes(), &[]));
    }
    if let Some(extra) = info {
        block = block.with(Sub::new(18, &[], &[]).with_extra(extra));
    }
    block
}

fn diff_json(project: &Path, block: &str, folder: &str, extra: &[&str]) -> serde_json::Value {
    let mut args = vec![
        "project".to_owned(),
        "diff-text".to_owned(),
        project.display().to_string(),
        block.to_owned(),
        "--folder".to_owned(),
        folder.to_owned(),
    ];
    args.extend(extra.iter().map(|s| s.to_string()));
    args.push("--json".to_owned());
    let ran = sclbench(&args);
    assert_eq!(ran.code, 0, "{args:?}: {}{}", ran.out, ran.err);
    serde_json::from_str(&ran.out).unwrap()
}

#[test]
fn diff_text_names_an_fb_whose_code_differs_and_ignores_label_names() {
    let dir = scratch("diff-text-fb");
    let p = project(
        &dir,
        "p",
        vec![
            (1, vec![fb(735, FB_CODE, Some(NAMES), Some(INFO))]),
            (2, vec![fb(735, FB_CODE_OTHER, None, None)]),
        ],
    );

    // The upload takes the offline declaration names even though its code differs; its
    // generated labels are reported so a caller can decide to neutralize both sides.
    let answer = diff_json(&p, "FB735", "2", &["--names-from", "00000001"]);
    assert_eq!(answer["names_from"], true);
    assert_eq!(answer["generated_labels"], true);
    let text = answer["text"].as_str().unwrap();
    assert!(named(text), "{text}");
    assert!(
        text.contains("M001: NOP 0") && text.contains("M002: NOP 0"),
        "{text}"
    );
    assert!(!text.contains("GO:"), "{text}");

    // A block with its own declaration text needs no names: nothing is said of the donor's.
    let own = diff_json(&p, "FB735", "1", &["--names-from", "00000002"]);
    assert!(own.get("names_from").is_none(), "{own}");

    // The offline block has stored label names; --ignore-label-names renders them in the
    // same neutral order-of-definition form as the upload's generated ones.
    let stored = diff_json(&p, "FB735", "1", &[]);
    assert_eq!(stored["generated_labels"], false);
    let stored = stored["text"].as_str().unwrap();
    assert!(
        stored.contains("GO: NOP 0") && stored.contains("LP: NOP 0"),
        "{stored}"
    );
    let neutral = diff_json(&p, "FB735", "1", &["--ignore-label-names"]);
    let neutral = neutral["text"].as_str().unwrap();
    assert!(
        neutral.contains("M001: NOP 0") && neutral.contains("M002: NOP 0"),
        "{neutral}"
    );
    assert!(
        !neutral.contains("GO:") && !neutral.contains("LP:"),
        "{neutral}"
    );

    // An interface that differs applies no names and says so in the JSON.
    let mut offline = fb(736, FB_CODE, Some(NAMES), Some(INFO));
    offline.subs[0].interface = OTHER.to_vec();
    let p2 = project(
        &dir,
        "r",
        vec![
            (1, vec![offline]),
            (2, vec![fb(736, FB_CODE_OTHER, None, None)]),
        ],
    );
    let answer = diff_json(&p2, "FB736", "2", &["--names-from", "00000001"]);
    assert_eq!(answer["names_from"], false);
    assert!(generic(answer["text"].as_str().unwrap()));
}

/// An upload has no symbol table: equal code reads alike on both sides of the difference view
/// only when the offline project's symbols name the upload's operands too.
#[test]
fn diff_text_names_the_operands_of_an_upload_from_the_offline_symbols() {
    let dir = scratch("diff-text-symbols");
    // A M 10.3; BE
    let block = |names| Blk {
        typ: 14,
        number: 7,
        subs: match names {
            Some(text) => vec![
                Sub::new(14, &[0x83, 0x0a, 0x65, 0x00], IFACE),
                Sub::new(4, str::as_bytes(text), &[]),
            ],
            None => vec![Sub::new(14, &[0x83, 0x0a, 0x65, 0x00], IFACE)],
        },
    };
    let offline = project(&dir, "offline", vec![(1, vec![block(Some(NAMES))])]);
    write_symbols(&offline, &[("Valve open", "M      10.3")]);
    let upload = project(&dir, "upload", vec![(1, vec![block(None)])]);

    let donor = format!("{}:00000001", offline.display());
    let left = diff_json(&offline, "FB7", "1", &[]);
    let right = diff_json(&upload, "FB7", "1", &["--names-from", &donor]);
    let text = left["text"].as_str().unwrap();
    assert!(text.contains("Valve open"), "{text}");
    assert_eq!(left["text"], right["text"]);
    let alone = diff_json(&upload, "FB7", "1", &[]);
    assert!(!alone["text"].as_str().unwrap().contains("Valve open"));
}

/// With empty live folders beside the program, names-from picks the folder
/// with blocks on both the store and the donor. When two folders hold blocks,
/// the missing --folder fails before any remembered export is refreshed.
#[test]
fn unique_nonempty_folders_are_defaults_and_a_folder_error_skips_export() {
    let dir = scratch("names-from-nonempty");
    let upload_root = project(&dir, "upload", vec![(1, Vec::new()), (2, upload())]);
    let store = dir.join("plant.sclb");
    import(&upload_root, &store);
    let offline_root = project(&dir, "offline", vec![(1, Vec::new()), (2, offline())]);
    let (p, o) = (store.to_str().unwrap(), offline_root.to_str().unwrap());

    let dry = sclbench(&["names-from", p, o, "--dry-run", "--json"]);
    assert_eq!(dry.code, 0, "{}{}", dry.out, dry.err);
    let report: serde_json::Value = serde_json::from_str(&dry.out).unwrap();
    assert!(
        report["counts"]["proposed"].as_u64().unwrap() > 0,
        "{}",
        dry.out
    );

    // two nonempty folders: ambiguous; remembered export must not refresh
    let ambiguous_root = project(&dir, "ambiguous", vec![(1, upload()), (2, upload())]);
    let ambiguous = dir.join("ambiguous.sclb");
    import(&ambiguous_root, &ambiguous);
    let exported = dir.join("exported");
    let export = sclbench(&[
        "export",
        ambiguous.to_str().unwrap(),
        exported.to_str().unwrap(),
    ]);
    assert_eq!(export.code, 0, "{}{}", export.out, export.err);
    let ran = sclbench(&["names-from", ambiguous.to_str().unwrap(), o]);
    assert_ne!(ran.code, 0);
    assert!(ran.err.contains("several block folders"), "{}", ran.err);
    assert!(
        !ran.err.contains("export\t") && !ran.out.contains("export\t"),
        "names-from refreshed an export before the folder error: {}{}",
        ran.out,
        ran.err
    );
}

fn fc_code(number: u32, code_bytes: &[u8], interface: &[u8], names: Option<&str>) -> Blk {
    let mut code = Sub::new(12, code_bytes, interface);
    code.language = 4;
    let mut block = Blk {
        typ: 12,
        number,
        subs: vec![code],
    };
    if let Some(text) = names {
        block = block.with(Sub::new(5, text.as_bytes(), &[]));
    }
    block
}

fn fb_code(number: u32, code_bytes: &[u8], interface: &[u8], names: Option<&str>) -> Blk {
    let mut code = Sub::new(14, code_bytes, interface);
    code.language = 4;
    let mut block = Blk {
        typ: 14,
        number,
        subs: vec![code],
    };
    if let Some(text) = names {
        block = block.with(Sub::new(4, text.as_bytes(), &[]));
    }
    block
}

fn instance_db(number: u32, fb: u16, names: Option<&str>) -> Blk {
    let mut iface = vec![0x0a];
    iface.extend_from_slice(&fb.to_le_bytes());
    iface.extend_from_slice(&[0x00, 0x05]);
    let code = Sub::new(10, &[0, 0], &iface);
    let mut block = Blk {
        typ: 10,
        number,
        subs: vec![code],
    };
    if let Some(text) = names {
        block = block.with(Sub::new(6, text.as_bytes(), &[]));
    }
    block
}

#[test]
fn repeatable_names_from_order_class_and_instance_db() {
    let dir = scratch("names-from-many");
    let target = project(&dir, "target", vec![(1, vec![fc(7, IFACE, None)])]);
    let names_a =
        "VAR_INPUT\r\n  FromA : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TmpA : INT;\r\nEND_VAR\r\n";
    let names_b =
        "VAR_INPUT\r\n  FromB : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  TmpB : INT;\r\nEND_VAR\r\n";
    let donor_a = project(
        &dir,
        "donor_a",
        vec![(1, vec![fc(7, IFACE, Some(names_a))])],
    );
    let donor_b = project(
        &dir,
        "donor_b",
        vec![(1, vec![fc(7, IFACE, Some(names_b))])],
    );
    let (a, b) = (donor_a.to_str().unwrap(), donor_b.to_str().unwrap());

    // Both orders on a tie: earlier donor wins.
    let ab = run(
        "stl",
        &target,
        "FC7",
        &["--names-from", a, "--names-from", b],
    );
    assert_eq!(ab.code, 0, "{}{}", ab.out, ab.err);
    assert!(ab.out.contains("FromA"), "{}", ab.out);
    assert!(!ab.out.contains("FromB"), "{}", ab.out);

    let ba = run(
        "stl",
        &target,
        "FC7",
        &["--names-from", b, "--names-from", a],
    );
    assert_eq!(ba.code, 0, "{}{}", ba.out, ba.err);
    assert!(ba.out.contains("FromB"), "{}", ba.out);
    assert!(!ba.out.contains("FromA"), "{}", ba.out);

    // Exact beats InterfaceOnly even when InterfaceOnly is first.
    let other_code: &[u8] = &[0x65, 0x01];
    let donor_iface_only = project(
        &dir,
        "donor_iface",
        vec![(1, vec![fc_code(7, other_code, IFACE, Some(names_a))])],
    );
    let exact = run(
        "stl",
        &target,
        "FC7",
        &[
            "--names-from",
            donor_iface_only.to_str().unwrap(),
            "--names-from",
            b,
        ],
    );
    assert_eq!(exact.code, 0, "{}{}", exact.out, exact.err);
    assert!(exact.out.contains("FromB"), "{}", exact.out);

    // Instance DB follows the donor chosen for its FB (donor_b has Exact on FB5,
    // donor_a has InterfaceOnly on FB5 and Exact on DB5).
    let fb_iface: &[u8] = &[1, 0, 0, 4, 0, 0, 0, 5, 1, 5, 5];
    let db_names_a = "STRUCT\r\n  DbFromA : INT;\r\nEND_STRUCT;\r\n";
    let db_names_b = "STRUCT\r\n  DbFromB : INT;\r\nEND_STRUCT;\r\n";
    let target_fb = project(
        &dir,
        "target_fb",
        vec![(
            1,
            vec![fb_code(5, BE, fb_iface, None), instance_db(5, 5, None)],
        )],
    );
    let donor_fb_a = project(
        &dir,
        "donor_fb_a",
        vec![(
            1,
            vec![
                fb_code(5, other_code, fb_iface, Some(names_a)),
                instance_db(5, 5, Some(db_names_a)),
            ],
        )],
    );
    let donor_fb_b = project(
        &dir,
        "donor_fb_b",
        vec![(
            1,
            vec![
                fb_code(5, BE, fb_iface, Some(names_b)),
                instance_db(5, 5, Some(db_names_b)),
            ],
        )],
    );
    let db_res = run(
        "stl",
        &target_fb,
        "DB5",
        &[
            "--names-from",
            donor_fb_a.to_str().unwrap(),
            "--names-from",
            donor_fb_b.to_str().unwrap(),
        ],
    );
    assert_eq!(db_res.code, 0, "{}{}", db_res.out, db_res.err);
    assert!(
        db_res.err.contains("donor_fb_b"),
        "expected DB5 to follow FB5's Exact donor (donor_fb_b), got stderr: {}",
        db_res.err
    );
    assert!(
        !db_res.err.contains("donor_fb_a"),
        "DB5 should not take names from donor_fb_a, got stderr: {}",
        db_res.err
    );
    let fb_res = run(
        "stl",
        &target_fb,
        "FB5",
        &[
            "--names-from",
            donor_fb_a.to_str().unwrap(),
            "--names-from",
            donor_fb_b.to_str().unwrap(),
        ],
    );
    assert_eq!(fb_res.code, 0, "{}{}", fb_res.out, fb_res.err);
    assert!(fb_res.out.contains("FromB"), "{}", fb_res.out);
    assert!(!fb_res.out.contains("FromA"), "{}", fb_res.out);

    // Duplicate donor refused.
    let dup = run(
        "stl",
        &target,
        "FC7",
        &["--names-from", a, "--names-from", a],
    );
    assert_ne!(dup.code, 0);
    assert!(dup.err.contains("same donor given twice"), "{}", dup.err);

    // Missing donor refused.
    let missing = dir.join("nope");
    let miss = run(
        "stl",
        &target,
        "FC7",
        &["--names-from", a, "--names-from", missing.to_str().unwrap()],
    );
    assert_ne!(miss.code, 0);
    assert!(miss.err.contains("--names-from"), "{}", miss.err);
}

fn udt_blk(number: u32, body: &str) -> Blk {
    Blk {
        typ: 0,
        number,
        subs: vec![Sub::new(1, body.as_bytes(), &[])],
    }
}

#[test]
fn different_udt_between_donors_is_skipped_with_note() {
    let dir = scratch("names-from-udt-conflict");
    let fb_iface: &[u8] = &[1, 0, 0, 4, 0, 0, 0, 5, 1, 5, 5];
    let other_code: &[u8] = &[0x65, 0x01];
    let udt5_a = "STRUCT\r\n  FromA : INT;\r\nEND_STRUCT;";
    let udt5_b = "STRUCT\r\n  FromB : INT;\r\nEND_STRUCT;";
    let udt6_wrap = "STRUCT\r\n  Inner : UDT 5;\r\nEND_STRUCT;";
    let fb_names_a = "VAR_INPUT\r\n  Rec : UDT 5;\r\nEND_VAR\r\n";
    let fb_names_b = "VAR_INPUT\r\n  Rec : UDT 6;\r\nEND_VAR\r\n";
    let db_iface: &[u8] = &[0x0c, 0x05, 0x00, 0x00, 0x05];
    let db_names_b = "STRUCT\r\n  Val : UDT 5;\r\nEND_STRUCT;";

    // Target has FB5 (no text) and DB5 (no text), no UDTs of its own.
    let target = project(
        &dir,
        "target",
        vec![(
            1,
            vec![
                fb_code(5, BE, fb_iface, None),
                Blk {
                    typ: 10,
                    number: 5,
                    subs: vec![Sub::new(10, &[0, 0], db_iface)],
                },
            ],
        )],
    );
    // Donor A has UDT5 (version A) and only InterfaceOnly FB5 (different code).
    let donor_a = project(
        &dir,
        "donor_a",
        vec![(
            1,
            vec![
                udt_blk(5, udt5_a),
                fb_code(5, other_code, fb_iface, Some(fb_names_a)),
            ],
        )],
    );
    // Donor B has UDT5 (version B), UDT6 wrapping UDT5, Exact FB5 (nested UDT6),
    // and Exact DB5 (direct UDT5).
    let donor_b = project(
        &dir,
        "donor_b",
        vec![(
            1,
            vec![
                udt_blk(5, udt5_b),
                udt_blk(6, udt6_wrap),
                fb_code(5, BE, fb_iface, Some(fb_names_b)),
                Blk {
                    typ: 10,
                    number: 5,
                    subs: vec![
                        Sub::new(10, &[0, 0], db_iface),
                        Sub::new(6, db_names_b.as_bytes(), &[]),
                    ],
                },
            ],
        )],
    );
    let (a, b) = (donor_a.to_str().unwrap(), donor_b.to_str().unwrap());

    // Order A, B: donor B's FB5 (nested UDT6->UDT5) and DB5 (direct UDT5) are
    // both skipped with notes pointing to UDT5 differing from donor A.
    let ab = run(
        "stl",
        &target,
        "FB5",
        &["--names-from", a, "--names-from", b],
    );
    assert_eq!(ab.code, 0, "{}{}", ab.out, ab.err);
    assert!(
        ab.err.contains("note: FB5 not named from") && ab.err.contains("its UDT5 differs from"),
        "expected nested UDT5 note for FB5, got stderr: {}",
        ab.err
    );
    assert!(
        ab.err.contains("note: DB5 not named from") && ab.err.contains("its UDT5 differs from"),
        "expected direct UDT5 note for DB5, got stderr: {}",
        ab.err
    );

    // Order B, A: donor A's FB5 (direct UDT5) is skipped with note pointing to
    // UDT5 differing from donor B; donor B wins FB5 and DB5 cleanly.
    let ba = run(
        "stl",
        &target,
        "FB5",
        &["--names-from", b, "--names-from", a],
    );
    assert_eq!(ba.code, 0, "{}{}", ba.out, ba.err);
    assert!(
        ba.err.contains("note: FB5 not named from") && ba.err.contains("its UDT5 differs from"),
        "expected UDT5 note for donor A's FB5, got stderr: {}",
        ba.err
    );
    assert!(
        !ba.err.contains("note: DB5 not named from"),
        "donor B owns UDT5 so DB5 should not be skipped: {}",
        ba.err
    );

    // Same UDT5 text in both donors: no conflict note at all.
    let donor_c = project(
        &dir,
        "donor_c",
        vec![(
            1,
            vec![
                udt_blk(5, udt5_a),
                fb_code(5, BE, fb_iface, Some(fb_names_a)),
            ],
        )],
    );
    let ac = run(
        "stl",
        &target,
        "FB5",
        &["--names-from", a, "--names-from", donor_c.to_str().unwrap()],
    );
    assert_eq!(ac.code, 0, "{}{}", ac.out, ac.err);
    assert!(
        !ac.err.contains("differs from"),
        "identical UDT5 should produce no conflict note, got stderr: {}",
        ac.err
    );
}

#[test]
fn instance_db_of_moved_fb_takes_no_text_from_other_donor() {
    let dir = scratch("names-from-moved-fb-db");
    // Unique multi-byte code so FB9 -> FB42 matches as Moved.
    let unique_code: &[u8] = &[0x70, 0x01, 0x70, 0x02, 0x65, 0x00];
    let fb_iface: &[u8] = &[1, 0, 0, 4, 0, 0, 0, 5, 1, 5, 5];
    let names_a =
        "VAR_INPUT\r\n  MovedIn : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n  MovedTmp : INT;\r\nEND_VAR\r\n";
    let db_names_b = "STRUCT\r\n  WrongFromB : INT;\r\nEND_STRUCT;";

    // Target has FB9 (no text) and its instance DB10 (no text).
    let target = project(
        &dir,
        "target",
        vec![(
            1,
            vec![
                fb_code(9, unique_code, fb_iface, None),
                instance_db(10, 9, None),
            ],
        )],
    );
    // Donor A has the moved FB42 (same unique code + interface as target FB9).
    let donor_a = project(
        &dir,
        "donor_a",
        vec![(1, vec![fb_code(42, unique_code, fb_iface, Some(names_a))])],
    );
    // Donor B has DB10 under the target's number with a matching instance record.
    let donor_b = project(
        &dir,
        "donor_b",
        vec![(1, vec![instance_db(10, 9, Some(db_names_b))])],
    );
    let res = run(
        "stl",
        &target,
        "DB10",
        &[
            "--names-from",
            donor_a.to_str().unwrap(),
            "--names-from",
            donor_b.to_str().unwrap(),
        ],
    );
    assert_eq!(res.code, 0, "{}{}", res.out, res.err);
    assert!(
        !res.out.contains("WrongFromB"),
        "DB10 must not take donor B's text when FB9 is moved from donor A: {}",
        res.out
    );
    assert!(
        !res.err.contains("donor_b"),
        "DB10 must not be named from donor_b when FB9 is moved from donor A: {}",
        res.err
    );
    let fb_res = run(
        "stl",
        &target,
        "FB9",
        &[
            "--names-from",
            donor_a.to_str().unwrap(),
            "--names-from",
            donor_b.to_str().unwrap(),
        ],
    );
    assert_eq!(fb_res.code, 0, "{}{}", fb_res.out, fb_res.err);
    assert!(
        fb_res.err.contains("FB9") && fb_res.err.contains("FB42") && fb_res.err.contains("donor_a"),
        "expected moved pair note for FB9 <- FB42 (donor_a): {}",
        fb_res.err
    );
}
