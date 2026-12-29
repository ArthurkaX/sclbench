//! `sclbench export` on a synthetic project (two FCs, no code calling
//! either): the layout, the mark of a proposal, the drawing again after
//! names change by the commands that change them.

mod common;

use common::{named_project, scratch};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn run(args: &[&Path]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_sclbench"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

fn sclbench(args: &[&str]) -> (i32, String, String) {
    let paths: Vec<&Path> = args.iter().map(Path::new).collect();
    run(&paths)
}

/// A store of the project in a folder of its own.
fn store(name: &str) -> (PathBuf, PathBuf) {
    let dir = scratch(name);
    let orig = dir.join("plant");
    named_project(&orig);
    let store = dir.join("plant.sclb");
    let (code, _, err) = run(&[Path::new("import"), Path::new("--step7"), &orig, &store]);
    assert_eq!(code, 0, "{err}");
    (dir, store)
}

const ONE: &str =
    r#"[{"block":"FC7","var":"IN0","name":"Text","why":"the test","comment":"the text in"}]"#;

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

#[test]
fn the_layout_holds_blocks_calls_symbols_and_the_index() {
    let (dir, store) = store("export-layout");
    let (out, s) = (dir.join("out"), store.to_str().unwrap());
    let (code, text, _) = sclbench(&["export", s, out.to_str().unwrap()]);
    assert_eq!(code, 0, "{text}");
    assert!(text.starts_with("export\t"), "{text}");
    for file in [
        "INDEX.md",
        "calls.md",
        "symbols.csv",
        ".sclbench/export.toml",
    ] {
        assert!(out.join(file).is_file(), "{file}");
    }
    let fc = read(&out.join("blocks/FC7.scl"));
    assert!(
        fc.starts_with("// FC7 | called by no block\nFUNCTION FC7 : VOID\n"),
        "{fc}"
    );
    assert!(read(&out.join("INDEX.md")).contains("| FC7 |"));
    assert!(read(&out.join(".sclbench/export.toml")).contains("store = "));
    // a folder of other files is no export, and a store is exported from
    let stray = dir.join("stray");
    fs::create_dir_all(&stray).unwrap();
    fs::write(stray.join("x.txt"), "x").unwrap();
    let (code, ..) = sclbench(&["export", s, stray.to_str().unwrap()]);
    assert_eq!(code, 1);
    let (code, ..) = sclbench(&["export", dir.to_str().unwrap()]);
    assert_eq!(code, 1);
}

/// One nonempty live block folder is exported at the root without the empty
/// live folders; several nonempty folders get one top-level folder each; a
/// wholly empty project is marked empty in `INDEX.md`.
#[test]
fn empty_live_folders_are_left_out_and_several_programs_get_folders() {
    let dir = scratch("export-folders");
    let root = dir.join("plant");
    common::write_project(
        &root,
        &[
            common::Folder {
                id: 1,
                blocks: Vec::new(),
            },
            common::Folder {
                id: 2,
                blocks: vec![common::Blk::fc(7, &[0x65, 0x00], &[])],
            },
        ],
    );
    let store = dir.join("plant.sclb");
    common::import(&root, &store);
    let out = dir.join("out");
    let (code, text, err) = run(&[Path::new("export"), &store, &out]);
    assert_eq!(code, 0, "{text}{err}");
    assert!(out.join("blocks/FC7.awl").is_file());
    assert!(!out.join("00000001").exists());
    assert!(!out.join("00000002").exists());
    let index = fs::read_to_string(out.join("INDEX.md")).unwrap();
    assert!(
        index.contains("## Program 00000002 (at the export root)"),
        "{index}"
    );
    assert!(index.contains("Empty live folders are left out"), "{index}");

    let multi_root = dir.join("multi");
    common::write_project(
        &multi_root,
        &[
            common::Folder {
                id: 1,
                blocks: vec![common::Blk::fc(7, &[0x65, 0x00], &[])],
            },
            common::Folder {
                id: 2,
                blocks: vec![common::Blk::fc(8, &[0x65, 0x00], &[])],
            },
        ],
    );
    let multi_store = dir.join("multi.sclb");
    common::import(&multi_root, &multi_store);
    let multi_out = dir.join("multi-out");
    let (code, text, err) = run(&[Path::new("export"), &multi_store, &multi_out]);
    assert_eq!(code, 0, "{text}{err}");
    assert!(multi_out.join("00000001/blocks/FC7.awl").is_file());
    assert!(multi_out.join("00000002/blocks/FC8.awl").is_file());
    let index = read(&multi_out.join("INDEX.md"));
    assert!(index.contains("folder `00000001/`"), "{index}");
    assert!(index.contains("folder `00000002/`"), "{index}");

    let empty_root = dir.join("empty");
    common::write_project(
        &empty_root,
        &[common::Folder {
            id: 1,
            blocks: Vec::new(),
        }],
    );
    let empty_store = dir.join("empty.sclb");
    common::import(&empty_root, &empty_store);
    let empty_out = dir.join("empty-out");
    let (code, text, err) = run(&[Path::new("export"), &empty_store, &empty_out]);
    assert_eq!(code, 0, "{text}{err}");
    let index = read(&empty_out.join("INDEX.md"));
    assert!(index.contains("empty: no blocks"), "{index}");
}

#[test]
fn a_proposal_is_marked_and_the_folder_follows_every_command_that_changes_names() {
    let (dir, store) = store("export-follow");
    let (out, s) = (dir.join("out"), store.to_str().unwrap());
    sclbench(&["export", s, out.to_str().unwrap()]);
    let file = fs::write(dir.join("names.json"), ONE).map(|()| dir.join("names.json"));
    let file = file.unwrap();
    let fc = out.join("blocks/FC7.scl");
    assert!(read(&fc).contains("  IN0 : INT;"));

    // a dry run stores nothing and draws nothing
    let (code, ..) = sclbench(&["propose", s, "--file", file.to_str().unwrap(), "--dry-run"]);
    assert_eq!(code, 0);
    assert!(read(&fc).contains("  IN0 : INT;"));

    let (code, _, err) = sclbench(&["propose", s, "--file", file.to_str().unwrap()]);
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("export\t"), "{err}");
    assert!(read(&fc).contains("  Text : INT; // proposed #1: the text in"));
    let index = fs::read_to_string(out.join("INDEX.md")).unwrap();
    assert!(index.contains("| FC7 |  | 2 | 1 | 1 | 0 |"), "{index}");

    // accepted: the mark is gone, the name stays
    sclbench(&["accept", s, "1"]);
    let text = read(&fc);
    assert!(text.contains("  Text : INT;"), "{text}");
    assert!(!text.contains("proposed"), "{text}");
    let index = fs::read_to_string(out.join("INDEX.md")).unwrap();
    assert!(index.contains("| FC7 |  | 2 | 1 | 0 | 1 |"), "{index}");

    // a rename by hand is drawn at once, in the file of its block; FC8 is an
    // empty STL block, so it is exported as STL (`FC8.awl`), not lifted
    let (code, out2, err) = sclbench(&["rename", s, "FC8", "IN0", "Other"]);
    assert_eq!(code, 0, "{out2} {err}");
    assert!(read(&out.join("blocks/FC8.awl")).contains("Other : INT"));

    // by hand: nothing changed, nothing written
    let (code, text, _) = sclbench(&["export", s, "--refresh", out.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert!(text.contains("0 written"), "{text}");
    // a file of the export that is gone or edited is drawn again
    fs::write(&fc, "edited").unwrap();
    let (_, text, _) = sclbench(&["export", s, "--refresh"]);
    assert!(text.contains("1 written"), "{text}");
    assert!(read(&fc).contains("Text : INT;"));
}

/// Two documents whose names differ only in case are one file on Windows or
/// macOS: the export tells them apart by the id, and `INDEX.md` names each.
#[test]
fn documents_whose_names_differ_only_in_case_keep_apart() {
    let (dir, store) = store("export-docs-case");
    let (out, s) = (dir.join("out"), store.to_str().unwrap());
    let (code, ..) = sclbench(&["export", s, out.to_str().unwrap()]);
    assert_eq!(code, 0);

    let first = dir.join("Manual.txt");
    fs::write(&first, "First text.\n").unwrap();
    let second = dir.join("manual.md");
    fs::write(&second, "Second text.\n").unwrap();
    for file in [&first, &second] {
        let (code, text, err) = sclbench(&["docs", s, "add", file.to_str().unwrap()]);
        assert_eq!(code, 0, "{text} {err}");
    }
    // one file under the plain name, the other named by its id; both texts
    // are in the folder, so neither was written over
    let docs = out.join("docs");
    let mut names: Vec<String> = fs::read_dir(&docs)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names.len(), 2, "{names:?}");
    let folded: std::collections::BTreeSet<String> =
        names.iter().map(|n| n.to_lowercase()).collect();
    assert_eq!(folded.len(), 2, "{names:?}");
    let texts: std::collections::BTreeSet<String> =
        names.iter().map(|n| read(&docs.join(n))).collect();
    assert_eq!(
        texts,
        ["First text.\n".to_owned(), "Second text.\n".to_owned()].into(),
        "{names:?}"
    );
    let index = fs::read_to_string(out.join("INDEX.md")).unwrap();
    assert!(index.contains("), 2 files in `docs/`"), "{index}");
    for name in &names {
        assert!(index.contains(&format!("`docs/{name}`")), "{name}: {index}");
    }
}

/// A document of a synthetic text: no plant's words.
const MANUAL: &str = "Line 2 starts at the panel.\r\nMode 3 stops the line.\r\n";
const MANUAL_1251: &[u8] = b"\xCB\xE8\xED\xE8\xFF 4\n";

/// `docs add` puts the text of each document into `docs/` (UTF-8, LF),
/// `INDEX.md` names them with their lines, `export --refresh` keeps them in
/// step, and the agent's prompt is told about the folder.
#[test]
fn documents_go_into_the_export_and_its_index() {
    let (dir, store) = store("export-docs");
    let (out, s) = (dir.join("out"), store.to_str().unwrap());
    let (code, ..) = sclbench(&["export", s, out.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert!(!out.join("docs").exists(), "no documents, no docs/");

    let manual = dir.join("manual.txt");
    fs::write(&manual, MANUAL).unwrap();
    let other = dir.join("list.txt");
    fs::write(&other, MANUAL_1251).unwrap();
    let m = manual.to_str().unwrap();
    let o = other.to_str().unwrap();
    let (code, text, err) = sclbench(&["docs", s, "add", m, o]);
    assert_eq!(code, 0, "{text} {err}");
    assert!(
        text.contains("2 kept, 0 replaced, 0 kept already, 0 refused"),
        "{text}"
    );
    // the export followed the command: LF whatever the file had, UTF-8 whatever it was
    let doc = read(&out.join("docs/manual.txt"));
    assert_eq!(doc, "Line 2 starts at the panel.\nMode 3 stops the line.\n");
    assert_eq!(
        read(&out.join("docs/list.txt")),
        "\u{41b}\u{438}\u{43d}\u{438}\u{44f} 4\n"
    );
    let index = fs::read_to_string(out.join("INDEX.md")).unwrap();
    assert!(index.contains("## Documents"), "{index}");
    assert!(index.contains("), 2 files in `docs/`"), "{index}");
    assert!(
        index.contains("| `docs/manual.txt` | manual.txt | 2 |"),
        "{index}"
    );
    assert!(
        index.contains("| `docs/list.txt` | list.txt | 1 |"),
        "{index}"
    );

    // a document of a name kept already is refused, and named as kept
    let (code, text, _) = sclbench(&["docs", s, "add", m]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("already\t#"), "{text}");
    let (code, text, _) = sclbench(&["docs", s]);
    assert_eq!(code, 0);
    assert!(
        text.contains("manual.txt") && text.contains("2 documents"),
        "{text}"
    );
    let (code, text, _) = sclbench(&["docs", s, "--json"]);
    assert_eq!(code, 0);
    let listed: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(listed["count"], 2);
    assert_eq!(listed["documents"][0]["encoding"], "UTF-8");
    assert_eq!(listed["documents"][1]["encoding"], "windows-1251");

    // an edited document is drawn again by --refresh, as every file of the export is
    fs::write(out.join("docs/manual.txt"), "edited").unwrap();
    let (_, text, _) = sclbench(&["export", s, "--refresh"]);
    assert!(text.contains("1 written"), "{text}");
    assert_eq!(
        read(&out.join("docs/manual.txt")),
        MANUAL.replace("\r\n", "\n")
    );

    // status counts the documents and asks for them when there are none
    let (_, text, _) = sclbench(&["status", s]);
    let line = text.lines().find(|l| l.starts_with("docs\t")).unwrap();
    assert!(
        line.contains("docs\t2\t")
            && line.contains("manual.txt 2 lines")
            && line.contains("list.txt 1 line"),
        "{line}"
    );
    assert!(!text.contains("sclbench docs"), "{text}");
    let empty = dir.join("empty.sclb");
    let (code, ..) = run(&[
        Path::new("import"),
        Path::new("--step7"),
        &dir.join("plant"),
        &empty,
    ]);
    assert_eq!(code, 0);
    let e = empty.to_str().unwrap();
    let (_, text, _) = sclbench(&["status", e]);
    assert!(
        text.contains(&format!("sclbench docs {e} add FILE...")),
        "{text}"
    );
    let (_, text, _) = sclbench(&["status", e, "--json"]);
    let report: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(report["document_count"], 0);
}

mod hmi_panels {
    //! Synthetic PDATA.FWX panels kept in a `.sclb`, exported, and joined to
    //! the program's DB layouts through `hmi add/list/show` and `context`.
    //! Every byte, name and text in this file is invented.

    use super::common::*;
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

    fn write_file(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let files = dir.join("files");
        fs::create_dir_all(&files).unwrap();
        let path = files.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    /// Every file of an export, by relative path, for byte comparison.
    fn tree(root: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
        fn walk(root: &Path, dir: &Path, out: &mut std::collections::BTreeMap<String, Vec<u8>>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                if rel == ".sclbench/export.toml" {
                    continue;
                }
                if path.is_dir() {
                    walk(root, &path, out);
                } else {
                    out.insert(rel, fs::read(&path).unwrap());
                }
            }
        }
        let mut out = std::collections::BTreeMap::new();
        walk(root, root, &mut out);
        out
    }

    mod test_image {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../hmi/src/psb/test_image.rs"
        ));
    }

    #[test]
    fn backup_add_show_and_atomic_failure() {
        let (dir, store) = store("hmi-backup");
        let bytes = panel_bytes("BackupPanel", false);
        let fwx = write_file(&dir, "panel.fwx", &bytes);
        let psb = write_file(&dir, "backup.dat", &test_image::backup(&bytes));
        let mut corrupt = test_image::backup(&bytes);
        corrupt[27 + 21] ^= 1;
        let bad = write_file(&dir, "broken.psb", &corrupt);
        let unknown = write_file(&dir, "unknown", b"invalid input");
        let failure = sclbench(&["hmi".as_ref(), "show".as_ref(), unknown.as_os_str()]);
        assert_ne!(failure.code, 0);
        assert!(
            failure.err.contains("PDATA.FWX")
                && failure.err.contains("ProSave")
                && failure.err.contains(".sclb"),
            "{}",
            failure.err
        );
        let hmi = write_file(&dir, "PROJECT_1.hmi", b"not a pdata file");
        let failure = sclbench(&["hmi".as_ref(), "show".as_ref(), hmi.as_os_str()]);
        assert_ne!(failure.code, 0);
        assert!(
            failure.err.contains(".hmi")
                && failure
                    .err
                    .contains("not a WinCC flexible .hmi project database")
                && failure.err.contains("PDATA.FWX")
                && !failure.err.contains("no recognized flash sectors"),
            "{}",
            failure.err
        );
        let failure = sclbench(&[
            "hmi".as_ref(),
            "add".as_ref(),
            store.as_os_str(),
            fwx.as_os_str(),
            bad.as_os_str(),
        ]);
        assert_ne!(failure.code, 0);
        assert!(
            failure.err.contains("PDATA.FWX")
                && failure.err.contains("ProSave")
                && failure.err.contains(".sclb")
                && failure.err.contains("OP277"),
            "{}",
            failure.err
        );
        let listed = json(sclbench(&[
            "hmi".as_ref(),
            "list".as_ref(),
            store.as_os_str(),
            "--json".as_ref(),
        ]));
        assert_eq!(listed["count"], 0);
        let out = ok(sclbench(&[
            "hmi".as_ref(),
            "add".as_ref(),
            store.as_os_str(),
            psb.as_os_str(),
            "--name".as_ref(),
            "backup".as_ref(),
        ]));
        assert!(out.contains("extracted panel project from backup"), "{out}");
        ok(sclbench(&[
            "hmi".as_ref(),
            "add".as_ref(),
            store.as_os_str(),
            fwx.as_os_str(),
            "--name".as_ref(),
            "file".as_ref(),
        ]));
        let db = sclbench_db::Store::open(&store).unwrap();
        let panels = db.hmi_panels().unwrap();
        assert_eq!(panels.len(), 2);
        assert!(panels.iter().all(|p| p.bytes == bytes));
        let saved = panels.iter().find(|p| p.name == "backup").unwrap();
        assert_eq!(saved.imported_from, psb.to_string_lossy());
        let expected = json(sclbench(&[
            "hmi".as_ref(),
            "show".as_ref(),
            fwx.as_os_str(),
            "--json".as_ref(),
        ]));
        let from_backup = json(sclbench(&[
            "hmi".as_ref(),
            "show".as_ref(),
            psb.as_os_str(),
            "--json".as_ref(),
        ]));
        let from_store = json(sclbench(&[
            "hmi".as_ref(),
            "show".as_ref(),
            store.as_os_str(),
            "--panel".as_ref(),
            "backup".as_ref(),
            "--json".as_ref(),
        ]));
        assert_eq!(expected, from_backup);
        assert_eq!(expected, from_store);
    }

    #[test]
    fn add_list_show_refuse_replace_bad_file_and_notice() {
        let (dir, store) = store("hmi-add");
        let one = write_file(&dir, "panel_one.fwx", &panel_bytes("PanelOne", false));
        let two = write_file(&dir, "panel_two.fwx", &panel_bytes("PanelTwo", false));
        let bad = write_file(&dir, "broken.fwx", b"not a panel");

        // a bad file among good ones keeps nothing
        let r = sclbench(&[
            "hmi".as_ref(),
            "add".as_ref(),
            store.as_os_str(),
            one.as_os_str(),
            bad.as_os_str(),
        ]);
        assert_ne!(r.code, 0);
        let listed = json(sclbench(&[
            "hmi".as_ref(),
            "list".as_ref(),
            store.as_os_str(),
            "--json".as_ref(),
        ]));
        assert_eq!(listed["count"], 0, "{listed}");

        // --name only with one file
        let r = sclbench(&[
            "hmi".as_ref(),
            "add".as_ref(),
            store.as_os_str(),
            one.as_os_str(),
            two.as_os_str(),
            "--name".as_ref(),
            "P".as_ref(),
        ]);
        assert_ne!(r.code, 0, "{}", r.out);

        // add one with a name: the notice names the whole file and user administration
        let out = ok(sclbench(&[
            "hmi".as_ref(),
            "add".as_ref(),
            store.as_os_str(),
            one.as_os_str(),
            "--name".as_ref(),
            "P1".as_ref(),
        ]));
        assert!(out.contains("whole file"), "{out}");
        assert!(out.contains("user administration"), "{out}");
        assert!(out.contains("never reads"), "{out}");
        let listed = json(sclbench(&[
            "hmi".as_ref(),
            "list".as_ref(),
            store.as_os_str(),
            "--json".as_ref(),
        ]));
        assert_eq!(listed["count"], 1, "{listed}");
        assert_eq!(listed["panels"][0]["name"], "P1");
        assert_eq!(
            listed["panels"][0]["bytes"],
            panel_bytes("PanelOne", false).len()
        );

        // the same name again is refused, --replace takes the new bytes
        let r = sclbench(&[
            "hmi".as_ref(),
            "add".as_ref(),
            store.as_os_str(),
            one.as_os_str(),
            "--name".as_ref(),
            "P1".as_ref(),
        ]);
        assert_ne!(r.code, 0);
        let other = write_file(&dir, "other.fwx", &panel_bytes("PanelOther", false));
        let out = ok(sclbench(&[
            "hmi".as_ref(),
            "add".as_ref(),
            store.as_os_str(),
            other.as_os_str(),
            "--name".as_ref(),
            "P1".as_ref(),
            "--replace".as_ref(),
        ]));
        assert!(out.contains("replaced"), "{out}");
        let shown = json(sclbench(&[
            "hmi".as_ref(),
            "show".as_ref(),
            store.as_os_str(),
            "--panel".as_ref(),
            "P1".as_ref(),
            "--json".as_ref(),
        ]));
        assert_eq!(shown["device"], "PanelOther", "{shown}");
        // list shows the replaced bytes and the panel is shown from the store
        let listed = json(sclbench(&[
            "hmi".as_ref(),
            "list".as_ref(),
            store.as_os_str(),
            "--json".as_ref(),
        ]));
        assert_eq!(listed["panels"][0]["device"], "PanelOther");

        // a second panel under its file name, then show without --panel refuses
        ok(sclbench(&[
            "hmi".as_ref(),
            "add".as_ref(),
            store.as_os_str(),
            two.as_os_str(),
        ]));
        let listed = json(sclbench(&[
            "hmi".as_ref(),
            "list".as_ref(),
            store.as_os_str(),
            "--json".as_ref(),
        ]));
        assert_eq!(listed["count"], 2);
        let r = sclbench(&["hmi".as_ref(), store.as_os_str(), "show".as_ref()]);
        assert_ne!(r.code, 0, "{}", r.out);
        let file_show = ok(sclbench(&[
            "hmi".as_ref(),
            "show".as_ref(),
            two.as_os_str(),
        ]));
        assert!(file_show.contains("Device: PanelTwo"), "{file_show}");
        let text = ok(sclbench(&[
            "hmi".as_ref(),
            "show".as_ref(),
            store.as_os_str(),
            "--panel".as_ref(),
            "panel_two.fwx".as_ref(),
        ]));
        assert!(text.contains("Device: PanelTwo"), "{text}");

        // status lists the kept panels
        let status = json(sclbench(&[
            "status".as_ref(),
            store.as_os_str(),
            "--json".as_ref(),
        ]));
        assert_eq!(status["panel_count"], 2, "{status}");
        let status_text = ok(sclbench(&["status".as_ref(), store.as_os_str()]));
        assert!(status_text.contains("2 panels"), "{status_text}");

        // several files with different names go in together; every file is parsed first
        let y = write_file(&dir, "panel_y.fwx", &panel_bytes("PanelY", false));
        let z = write_file(&dir, "panel_z.fwx", &panel_bytes("PanelZ", false));
        ok(sclbench(&[
            "hmi".as_ref(),
            "add".as_ref(),
            store.as_os_str(),
            y.as_os_str(),
            z.as_os_str(),
        ]));
        let listed = json(sclbench(&[
            "hmi".as_ref(),
            "list".as_ref(),
            store.as_os_str(),
            "--json".as_ref(),
        ]));
        assert_eq!(listed["count"], 4, "{listed}");
    }

    #[test]
    fn export_twice_refresh_after_add_and_no_panels_stays_unchanged() {
        let (dir, store) = store("hmi-export");
        let out = dir.join("out");
        let s = store.to_str().unwrap();
        ok(sclbench(&[
            "export".as_ref(),
            store.as_os_str(),
            out.as_os_str(),
        ]));
        assert!(!out.join("hmi").exists(), "no panels, no hmi/");
        assert!(
            !fs::read_to_string(out.join("db/DB20.db"))
                .unwrap()
                .contains("HMI")
        );
        let index = fs::read_to_string(out.join("INDEX.md")).unwrap();
        assert!(!index.contains("## HMI panels"), "{index}");
        // no panels: context has no hmi field or lines
        let before = json(sclbench(&[
            "context".as_ref(),
            store.as_os_str(),
            "DB20".as_ref(),
            "--json".as_ref(),
        ]));
        assert!(before.get("hmi").is_none(), "{before}");
        let text = ok(sclbench(&[
            "context".as_ref(),
            store.as_os_str(),
            "DB20".as_ref(),
            "--only".as_ref(),
            "hmi".as_ref(),
        ]));
        assert!(!text.lines().any(|l| l.starts_with("hmi\t")), "{text}");

        // add a panel and refresh: the panel file appears and DB20 points to it
        let panel = write_file(&dir, "panel_one.fwx", &panel_bytes("PanelOne", false));
        ok(sclbench(&[
            "hmi".as_ref(),
            "add".as_ref(),
            store.as_os_str(),
            panel.as_os_str(),
        ]));
        let refresh = ok(sclbench(&[
            "export".as_ref(),
            store.as_os_str(),
            "--refresh".as_ref(),
            out.as_os_str(),
        ]));
        assert!(refresh.contains("written"), "{refresh}");
        let hmi = fs::read_to_string(out.join("hmi/panel_one.md")).unwrap();
        assert!(hmi.contains("HMI panel `panel_one.fwx`"), "{hmi}");
        let db20 = fs::read_to_string(out.join("db/DB20.db")).unwrap();
        assert!(
            db20.lines()
                .any(|l| l.starts_with("// HMI panel evidence:") && l.contains("hmi/panel_one.md")),
            "{db20}"
        );
        let index = fs::read_to_string(out.join("INDEX.md")).unwrap();
        assert!(index.contains("## HMI panels"), "{index}");
        assert!(
            index.contains("| `hmi/panel_one.md` | panel_one.fwx |"),
            "{index}"
        );

        // export twice: the same bytes, and refresh writes nothing
        let out2 = dir.join("out2");
        ok(sclbench(&[
            "export".as_ref(),
            store.as_os_str(),
            out2.as_os_str(),
        ]));
        let first = tree(&out2);
        let again = ok(sclbench(&[
            "export".as_ref(),
            store.as_os_str(),
            "--refresh".as_ref(),
            out2.as_os_str(),
        ]));
        assert!(again.contains("0 written"), "{again}");
        assert_eq!(tree(&out2), first, "same bytes on every run of {s}");
    }

    #[test]
    fn four_match_kinds_sources_and_two_connections() {
        let (dir, store) = store("hmi-join");
        let panel = write_file(&dir, "panel_one.fwx", &panel_bytes("PanelOne", false));
        ok(sclbench(&[
            "hmi".as_ref(),
            "add".as_ref(),
            store.as_os_str(),
            panel.as_os_str(),
        ]));
        let out = dir.join("out");
        ok(sclbench(&[
            "export".as_ref(),
            store.as_os_str(),
            out.as_os_str(),
        ]));
        let hmi = fs::read_to_string(out.join("hmi/panel_one.md")).unwrap();

        // four kinds of DB match, with big-endian bit numbers and one member print
        assert!(hmi.contains("DB20.DBW0 — exact member"), "{hmi}");
        assert!(hmi.contains("DB20.STAT0 [INT] at 0..1"), "{hmi}");
        assert!(!hmi.contains("DB20.STAT0 STAT0"), "{hmi}");
        assert!(hmi.contains("DB21.DBX1.0 — bit in word member"), "{hmi}");
        assert!(hmi.contains("bit 0 inside the word"), "{hmi}");
        assert!(hmi.contains("DB21.DBX0.0 — bit in word member"), "{hmi}");
        assert!(hmi.contains("bit 8 inside the word"), "{hmi}");
        assert!(hmi.contains("DB22.DBD0 — member in wider tag"), "{hmi}");
        assert!(hmi.contains("DB99.DBW0 — no block in the program"), "{hmi}");
        assert!(hmi.contains("No block in the program (1)"), "{hmi}");
        assert!(hmi.contains("no DB99 in the program"), "{hmi}");
        assert!(
            hmi.contains(
                "tag inside a wider member 0, partial overlap 0, no block 1, unreadable layout 0"
            ),
            "{hmi}"
        );

        // sources: tags, alarm trigger and acknowledge, text list values, LED, screen widget and guess
        assert!(hmi.contains("tag \"ExactTag\""), "{hmi}");
        assert!(hmi.contains("alarm 7 (message 1) trigger"), "{hmi}");
        assert!(hmi.contains("alarm 7 (message 1) acknowledge"), "{hmi}");
        let values: Vec<&str> = hmi
            .lines()
            .filter(|line| line.contains("text list [0] tag \"ExactTag\" value "))
            .collect();
        assert_eq!(values.len(), 25, "{hmi}");
        for (index, line) in values.iter().enumerate() {
            let expected = format!("tag \"ExactTag\" value {} |", index + 1);
            assert!(line.contains(&expected), "{expected}: {line}");
        }
        assert!(hmi.contains("LED assignment [2] \"LedOne\""), "{hmi}");
        assert!(hmi.contains("screen \"Main\" widget record 0"), "{hmi}");
        assert!(hmi.contains("caption \"Caption\""), "{hmi}");
        assert!(hmi.contains("nearby label \"Nearby\" (guess)"), "{hmi}");
        assert!(hmi.contains("M 10.3"), "{hmi}");

        // every evidence line names the panel and a place
        for line in hmi.lines().filter(|l| l.starts_with("- panel_one.fwx")) {
            assert!(line.contains("panel_one.fwx"), "{line}");
        }

        // context: DB block and symbol, --only hmi, JSON, cap and left out
        let block = ok(sclbench(&[
            "context".as_ref(),
            store.as_os_str(),
            "DB20".as_ref(),
            "--only".as_ref(),
            "hmi".as_ref(),
        ]));
        assert!(block.contains("hmi\tpanel_one.fwx"), "{block}");
        assert!(block.contains("more left out"), "{block}");
        let data = json(sclbench(&[
            "context".as_ref(),
            store.as_os_str(),
            "DB20".as_ref(),
            "--json".as_ref(),
        ]));
        assert_eq!(data["hmi"].as_array().unwrap().len(), 20, "{data}");
        assert!(data["hmi_left_out"].as_u64().unwrap() > 0, "{data}");
        let symbol = json(sclbench(&[
            "context".as_ref(),
            store.as_os_str(),
            "SYMBOLS".as_ref(),
            "M10.3".as_ref(),
            "--only".as_ref(),
            "hmi".as_ref(),
            "--json".as_ref(),
        ]));
        let lines = symbol["hmi"].as_array().unwrap();
        assert!(lines.iter().any(|l| l["address"] == "M 10.3"), "{symbol}");

        // two PLC connections: every evidence line names its connection
        let multi = write_file(&dir, "panel_two.fwx", &panel_bytes("PanelTwo", true));
        ok(sclbench(&[
            "hmi".as_ref(),
            "add".as_ref(),
            store.as_os_str(),
            multi.as_os_str(),
        ]));
        let out2 = dir.join("out2");
        ok(sclbench(&[
            "export".as_ref(),
            store.as_os_str(),
            out2.as_os_str(),
        ]));
        let hmi2 = fs::read_to_string(out2.join("hmi/panel_two.md")).unwrap();
        assert!(hmi2.contains("`LinkA`"), "{hmi2}");
        assert!(hmi2.contains("`LinkB`"), "{hmi2}");
        assert!(hmi2.contains("every line names its connection"), "{hmi2}");
        assert!(hmi2.contains("connection 0 \"LinkA\""), "{hmi2}");
        assert!(hmi2.contains("connection 1 \"LinkB\""), "{hmi2}");
        let evidence: Vec<&str> = hmi2
            .lines()
            .filter(|l| l.starts_with("- panel_two.fwx"))
            .collect();
        assert!(!evidence.is_empty(), "{hmi2}");
        assert!(
            evidence
                .iter()
                .all(|l| l.contains("connection 0 \"LinkA\"")
                    || l.contains("connection 1 \"LinkB\"")),
            "{evidence:?}"
        );
        let context = ok(sclbench(&[
            "context".as_ref(),
            store.as_os_str(),
            "SYMBOLS".as_ref(),
            "M10.3".as_ref(),
            "--only".as_ref(),
            "hmi".as_ref(),
        ]));
        let two = context
            .lines()
            .find(|l| l.contains("panel_two.fwx"))
            .unwrap_or("");
        assert!(two.contains("connection 1 \"LinkB\""), "{context}");
    }

    /// A DB layout record of `count` INT members.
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

    /// A project for proposals: DB20 with four INTs, DB21 and DB22 with one
    /// each, DB23 with one INT declared `Speed`, FC7 using I/Q/M addresses
    /// and a symbol table naming M 10.3.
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

    #[allow(clippy::too_many_arguments)]
    fn plc(
        area: u16,
        sub_type: u8,
        db: u16,
        byte: u16,
        bit: u16,
        vt: u16,
        width: u16,
        connection: u8,
    ) -> Option<Vec<u8>> {
        Some(datalink(
            area, sub_type, db, byte, bit, vt, width, 1, 100, connection,
        ))
    }

    /// A panel of `tags`, each with its optional datalink and a PLC
    /// connection per `connections`; `None` is an internal HMI tag.
    fn panel_tags(device: &str, connections: &[&str], tags: &[(&str, Option<Vec<u8>>)]) -> Vec<u8> {
        let connections: Vec<Vec<u8>> = connections
            .iter()
            .enumerate()
            .map(|(index, name)| connection_s7(name, index as u16))
            .collect();
        let mut links = Vec::new();
        let mut vars = Vec::new();
        for (name, link) in tags {
            match link {
                Some(link) => {
                    let index = links.len() as u16;
                    links.push(link.clone());
                    vars.push(var(name, &[(0x35, index)]));
                }
                None => vars.push(var(name, &[])),
            }
        }
        Builder::new(device)
            .section("DEVICE_S7", DEVICE_ID, vec![device_s7()])
            .section("CONNECTION_S7", CONNECTION_ID, connections)
            .section("DATALINK_READWR", DATALINK_ID, links)
            .section("VAR", VAR_ID, vars)
            .build()
    }

    fn add_panel(store: &Path, panel: &Path) {
        ok(sclbench(&[
            "hmi".as_ref(),
            "add".as_ref(),
            store.as_os_str(),
            panel.as_os_str(),
        ]));
    }

    fn propose(store: &Path, extra: &[&str]) -> Ran {
        let mut args: Vec<&std::ffi::OsStr> =
            vec!["hmi".as_ref(), "propose".as_ref(), store.as_os_str()];
        args.extend(extra.iter().map(|arg| std::ffi::OsStr::new(*arg)));
        sclbench(&args)
    }

    fn line_of<'a>(data: &'a serde_json::Value, tag: &str) -> &'a serde_json::Value {
        data["lines"]
            .as_array()
            .unwrap()
            .iter()
            .find(|line| line["tag"] == tag)
            .unwrap_or_else(|| panic!("no line for tag {tag}: {data}"))
    }

    #[test]
    fn propose_uses_the_unique_nonempty_folder_among_empty_ones() {
        let dir = scratch("hmi-propose-empty-folders");
        let plant = dir.join("plant");
        let db20 = int_interface(4);
        write_project(
            &plant,
            &[
                Folder {
                    id: 1,
                    blocks: Vec::new(),
                },
                Folder {
                    id: 2,
                    blocks: vec![Blk::db(20, &db20, &[0; 8])],
                },
            ],
        );
        let store = dir.join("plant.sclb");
        import(&plant, &store);
        let panel = write_file(
            &dir,
            "single.fwx",
            &panel_tags(
                "Single",
                &["LinkA"],
                &[("Exact", plc(0, 2, 20, 0, 0, 2, 16, 0))],
            ),
        );
        add_panel(&store, &panel);
        let dry = json(propose(&store, &["--dry-run", "--json"]));
        assert_eq!(dry["proposed"], 1, "{dry}");
    }

    #[test]
    fn propose_targets_rules_dry_run_second_run_and_decisions() {
        let (dir, store) = propose_store("hmi-propose-targets");
        let panel = write_file(
            &dir,
            "targets.fwx",
            &panel_tags(
                "Targets",
                &["LinkA"],
                &[
                    ("Exact", plc(0, 2, 20, 0, 0, 2, 16, 0)),
                    ("BitInWord", plc(0, 7, 20, 0, 0, 0x0b, 1, 0)),
                    ("WiderTag", plc(0, 6, 20, 0, 0, 4, 32, 0)),
                    ("TagInside", plc(0, 0x0e, 20, 0, 0, 0x11, 8, 0)),
                    ("Overlap", plc(0, 2, 20, 1, 0, 2, 16, 0)),
                    ("NoBlock", plc(0, 2, 99, 0, 0, 2, 16, 0)),
                    ("NoMember", plc(0, 2, 20, 14, 0, 2, 16, 0)),
                    ("TypeWidth", plc(0, 2, 20, 0, 0, 2, 12, 0)),
                    ("StartBtn", plc(4, 7, 0, 0, 0, 0x0b, 1, 0)),
                    ("Level", plc(5, 2, 0, 4, 0, 2, 16, 0)),
                    ("ModeByte", plc(4, 1, 0, 1, 0, 0x11, 8, 0)),
                    ("TableTag", plc(2, 7, 0, 10, 3, 0x0b, 1, 0)),
                    ("WordName", plc(2, 2, 0, 10, 0, 2, 16, 0)),
                    ("SpareTag", plc(2, 7, 0, 20, 0, 0x0b, 1, 0)),
                    ("Periph", plc(8, 2, 0, 0, 0, 2, 16, 0)),
                    ("InternalTag", None),
                    ("SpeedOriginal", plc(0, 2, 23, 0, 0, 2, 16, 0)),
                    ("DB20_DBW150", plc(0, 2, 20, 2, 0, 2, 16, 0)),
                    ("Tag_12", plc(0, 2, 20, 4, 0, 2, 16, 0)),
                ],
            ),
        );
        add_panel(&store, &panel);

        // dry run: the four exact targets are named, nothing is stored
        let dry = json(propose(&store, &["--dry-run", "--json"]));
        assert_eq!(dry["panel"], "targets.fwx");
        assert_eq!(dry["dry_run"], true);
        assert_eq!(dry["tags"], 19);
        assert_eq!(dry["proposed"], 4);
        assert_eq!(dry["skipped"], 15);
        for (reason, count) in [
            ("bit-in-word", 1),
            ("member-in-wider-tag", 1),
            ("tag-inside-wider-member", 1),
            ("partial-overlap", 1),
            ("no-block", 2),
            ("type-width", 1),
            ("already-named", 2),
            ("width-mismatch", 1),
            ("no-symbol", 1),
            ("no-target", 1),
            ("internal", 1),
            ("not-meaningful", 2),
        ] {
            assert_eq!(dry["by_reason"][reason], count, "{reason}: {dry}");
            assert_eq!(
                dry["lines"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|l| { l["kind"] == "skipped" && l["reason"] == reason })
                    .count(),
                count,
                "{reason}: {dry}"
            );
        }
        assert_eq!(
            dry["lines"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|l| l["kind"] == "would-propose")
                .count(),
            4
        );
        let rows = json(sclbench(&[
            "names".as_ref(),
            store.as_os_str(),
            "--json".as_ref(),
        ]));
        assert_eq!(rows.as_array().unwrap().len(), 0);
        let text = ok(propose(&store, &["--dry-run"]));
        assert!(
            text.contains("targets.fwx: 19 tags: 4 would be proposed, 15 skipped"),
            "{text}"
        );
        assert!(text.contains("skipped\tbit-in-word\t"), "{text}");
        assert!(
            text.contains("would-propose\tDB20\tSTAT0\tExact\t"),
            "{text}"
        );

        // real run: source hmi, reason with panel, tag and address, status proposed
        let done = json(propose(&store, &["--json"]));
        assert_eq!(done["proposed"], 4);
        assert_eq!(done["skipped"], 15);
        let exact = line_of(&done, "Exact");
        assert_eq!(exact["kind"], "proposed");
        assert_eq!(exact["source"], "hmi");
        assert_eq!(exact["block"], "DB20");
        assert_eq!(exact["var"], "STAT0");
        assert_eq!(exact["name"], "Exact");
        assert_eq!(exact["target"], "DB20.STAT0");
        let why = exact["why"].as_str().unwrap();
        assert!(why.contains("targets.fwx"), "{why}");
        assert!(why.contains("tag \"Exact\""), "{why}");
        assert!(why.contains("DB20.DBW0"), "{why}");
        let id_exact = exact["id"].as_i64().unwrap();
        assert_eq!(line_of(&done, "StartBtn")["block"], "SYMBOLS");
        assert_eq!(line_of(&done, "StartBtn")["var"], "I 0.0");
        assert_eq!(line_of(&done, "Level")["var"], "QW 4");
        assert_eq!(line_of(&done, "ModeByte")["var"], "IB 1");
        let id_start = line_of(&done, "StartBtn")["id"].as_i64().unwrap();
        let rows = json(sclbench(&[
            "names".as_ref(),
            store.as_os_str(),
            "--json".as_ref(),
        ]));
        let rows = rows.as_array().unwrap();
        assert_eq!(rows.len(), 4);
        assert!(
            rows.iter()
                .all(|row| row["source"] == "hmi" && row["status"] == "proposed"),
            "{rows:?}"
        );
        let filtered = json(sclbench(&[
            "names".as_ref(),
            store.as_os_str(),
            "--source".as_ref(),
            "hmi".as_ref(),
            "--json".as_ref(),
        ]));
        assert_eq!(filtered.as_array().unwrap().len(), 4);

        // run twice: no second copy, the waiting proposal is named
        let again = json(propose(&store, &["--json"]));
        assert_eq!(again["proposed"], 0);
        assert_eq!(again["skipped"], 19);
        assert_eq!(again["by_reason"]["already-proposed"], 4);
        let waiting = line_of(&again, "Exact");
        assert_eq!(waiting["reason"], "already-proposed");
        assert!(
            waiting["detail"]
                .as_str()
                .unwrap()
                .contains(&format!("#{id_exact}")),
            "{waiting}"
        );
        let rows = json(sclbench(&[
            "names".as_ref(),
            store.as_os_str(),
            "--json".as_ref(),
        ]));
        assert_eq!(rows.as_array().unwrap().len(), 4);

        // a rejected or withdrawn proposal does not come back unasked
        let reject_id = id_exact.to_string();
        assert_eq!(
            sclbench(&["reject".as_ref(), store.as_os_str(), reject_id.as_ref(),]).code,
            0
        );
        let withdraw_id = id_start.to_string();
        assert_eq!(
            sclbench(&["withdraw".as_ref(), store.as_os_str(), withdraw_id.as_ref(),]).code,
            0
        );
        let after = json(propose(&store, &["--json"]));
        assert_eq!(after["proposed"], 0);
        assert_eq!(after["by_reason"]["rejected"], 1);
        assert_eq!(after["by_reason"]["withdrawn"], 1);
        assert_eq!(after["by_reason"]["already-proposed"], 2);
        let rejected = line_of(&after, "Exact");
        assert_eq!(rejected["reason"], "rejected");
        assert!(
            rejected["detail"]
                .as_str()
                .unwrap()
                .contains("does not come back unasked"),
            "{rejected}"
        );
        let withdrawn = line_of(&after, "StartBtn");
        assert_eq!(withdrawn["reason"], "withdrawn");
        assert!(
            withdrawn["detail"]
                .as_str()
                .unwrap()
                .contains("was withdrawn"),
            "{withdrawn}"
        );
        let rows = json(sclbench(&[
            "names".as_ref(),
            store.as_os_str(),
            "--json".as_ref(),
        ]));
        let rows = rows.as_array().unwrap();
        assert_eq!(rows.len(), 4);
        let status = |id: i64| {
            rows.iter()
                .find(|row| row["id"] == id)
                .map(|row| row["status"].as_str().unwrap().to_owned())
                .unwrap()
        };
        assert_eq!(status(id_exact), "rejected");
        assert_eq!(status(id_start), "withdrawn");
    }

    #[test]
    fn propose_valid_names_keep_original_spelling() {
        let (dir, store) = propose_store("hmi-propose-names");
        let long = "LongMotorName_ABCDEFGH_123456";
        let panel = write_file(
            &dir,
            "names.fwx",
            &panel_tags(
                "Names",
                &["LinkA"],
                &[
                    ("Motor-Speed", plc(0, 2, 20, 0, 0, 2, 16, 0)),
                    ("EN", plc(0, 2, 20, 2, 0, 2, 16, 0)),
                    ("123Pump", plc(0, 2, 20, 4, 0, 2, 16, 0)),
                    (long, plc(0, 2, 20, 6, 0, 2, 16, 0)),
                ],
            ),
        );
        add_panel(&store, &panel);
        let done = json(propose(&store, &["--json"]));
        assert_eq!(done["proposed"], 4, "{done}");
        let motor = line_of(&done, "Motor-Speed");
        assert_eq!(motor["name"], "Motor_Speed");
        assert!(
            motor["why"].as_str().unwrap().contains("Motor-Speed"),
            "{motor}"
        );
        let keyword = line_of(&done, "EN");
        assert_eq!(keyword["name"], "Enable");
        assert!(
            keyword["why"].as_str().unwrap().contains("\"EN\""),
            "{keyword}"
        );
        let digit = line_of(&done, "123Pump");
        assert_eq!(digit["name"], "N123Pump");
        assert!(
            digit["why"].as_str().unwrap().contains("123Pump"),
            "{digit}"
        );
        let cut = line_of(&done, long);
        let cut_name = cut["name"].as_str().unwrap();
        assert!(cut_name.len() <= 24, "{cut_name}");
        assert_eq!(cut_name, "LongMotorName_ABCDEFGH_1");
        assert!(cut["why"].as_str().unwrap().contains(long), "{cut}");
        let rows = json(sclbench(&[
            "names".as_ref(),
            store.as_os_str(),
            "--json".as_ref(),
        ]));
        for row in rows.as_array().unwrap() {
            assert_eq!(row["source"], "hmi");
            assert_eq!(row["status"], "proposed");
        }
    }

    #[test]
    fn propose_conflicts_show_both_sides_and_keep_names() {
        let (dir, store) = propose_store("hmi-propose-conflicts");
        ok(sclbench(&[
            "rename".as_ref(),
            store.as_os_str(),
            "DB20".as_ref(),
            "STAT3".as_ref(),
            "Taken".as_ref(),
            "--accept".as_ref(),
        ]));
        let panel = write_file(
            &dir,
            "conflicts.fwx",
            &panel_tags(
                "Conflicts",
                &["LinkA"],
                &[
                    ("First", plc(0, 2, 20, 0, 0, 2, 16, 0)),
                    ("Second", plc(0, 2, 20, 0, 0, 2, 16, 0)),
                    ("Shared", plc(0, 2, 20, 2, 0, 2, 16, 0)),
                    ("Shared", plc(0, 2, 20, 4, 0, 2, 16, 0)),
                    ("Taken", plc(0, 2, 20, 4, 0, 2, 16, 0)),
                    ("Taken", plc(0, 2, 20, 6, 0, 2, 16, 0)),
                    ("MemoryTag", plc(2, 7, 0, 10, 3, 0x0b, 1, 0)),
                    ("MemoryTag", plc(4, 7, 0, 0, 0, 0x0b, 1, 0)),
                    ("Speed", plc(0, 2, 23, 0, 0, 2, 16, 0)),
                    ("Across", plc(0, 2, 21, 0, 0, 2, 16, 0)),
                    ("Across", plc(0, 2, 21, 0, 0, 2, 16, 0)),
                    ("Across", plc(0, 2, 22, 0, 0, 2, 16, 0)),
                ],
            ),
        );
        add_panel(&store, &panel);
        let done = json(propose(&store, &["--json"]));
        assert_eq!(done["tags"], 12, "{done}");
        assert_eq!(done["proposed"], 2, "{done}");
        assert_eq!(done["skipped"], 10, "{done}");
        assert_eq!(done["by_reason"]["conflict"], 6, "{done}");
        assert_eq!(done["by_reason"]["already-named"], 3, "{done}");
        assert_eq!(done["by_reason"]["duplicate"], 1, "{done}");

        let first = line_of(&done, "First");
        assert_eq!(first["reason"], "conflict");
        let detail = first["detail"].as_str().unwrap();
        assert!(
            detail.contains("First") && detail.contains("Second"),
            "{detail}"
        );
        assert!(detail.contains("DB20.STAT0"), "{detail}");
        let shared: Vec<&serde_json::Value> = done["lines"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|line| line["tag"] == "Shared")
            .collect();
        assert_eq!(shared.len(), 2, "{done}");
        for line in shared {
            assert_eq!(line["reason"], "conflict");
            let detail = line["detail"].as_str().unwrap();
            assert!(
                detail.contains("DB20.STAT1") && detail.contains("DB20.STAT2"),
                "{detail}"
            );
            assert!(detail.contains("Shared"), "{detail}");
        }
        let taken: Vec<&serde_json::Value> = done["lines"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|line| line["tag"] == "Taken")
            .collect();
        assert_eq!(taken.len(), 2, "{done}");
        assert_eq!(taken[0]["reason"], "conflict");
        let detail = taken[0]["detail"].as_str().unwrap();
        assert!(
            detail.contains("DB20.STAT2") && detail.contains("Taken"),
            "{detail}"
        );
        assert!(
            detail.contains("STAT3") && detail.contains("block"),
            "{detail}"
        );
        assert_eq!(taken[1]["reason"], "already-named");
        assert!(
            taken[1]["detail"].as_str().unwrap().contains("Taken"),
            "{taken:?}"
        );

        let memory: Vec<&serde_json::Value> = done["lines"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|line| line["tag"] == "MemoryTag")
            .collect();
        assert_eq!(memory.len(), 2, "{done}");
        assert_eq!(memory[0]["reason"], "already-named");
        assert_eq!(memory[1]["reason"], "conflict");
        let detail = memory[1]["detail"].as_str().unwrap();
        assert!(
            detail.contains("I 0.0") && detail.contains("M 10.3"),
            "{detail}"
        );
        assert!(
            detail.contains("MemoryTag") && detail.contains("symbol table"),
            "{detail}"
        );

        let speed = line_of(&done, "Speed");
        assert_eq!(speed["reason"], "already-named");
        assert!(
            speed["detail"].as_str().unwrap().contains("Speed"),
            "{speed}"
        );

        let across: Vec<&serde_json::Value> = done["lines"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|line| line["tag"] == "Across")
            .collect();
        assert_eq!(across.len(), 3, "{done}");
        assert_eq!(across[0]["kind"], "proposed");
        assert_eq!(across[0]["block"], "DB21");
        assert_eq!(across[1]["reason"], "duplicate");
        let detail = across[1]["detail"].as_str().unwrap();
        assert!(
            detail.contains("DB21.STAT0") && detail.contains("Across"),
            "{detail}"
        );
        assert_eq!(across[2]["kind"], "proposed");
        assert_eq!(across[2]["block"], "DB22");

        let rows = json(sclbench(&[
            "names".as_ref(),
            store.as_os_str(),
            "--source".as_ref(),
            "hmi".as_ref(),
            "--json".as_ref(),
        ]));
        let rows = rows.as_array().unwrap();
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert!(rows.iter().all(|row| row["name"] == "Across"), "{rows:?}");
    }

    #[test]
    fn propose_several_connections_conflict_and_connection_picks_one() {
        let (dir, store) = propose_store("hmi-propose-connections");
        let panel = write_file(
            &dir,
            "links.fwx",
            &panel_tags(
                "Links",
                &["LinkA", "LinkB"],
                &[
                    ("OnA", plc(0, 2, 20, 0, 0, 2, 16, 0)),
                    ("OnB", plc(0, 2, 20, 2, 0, 2, 16, 1)),
                    ("SameA", plc(0, 2, 20, 4, 0, 2, 16, 0)),
                    ("SameB", plc(0, 2, 20, 4, 0, 2, 16, 1)),
                ],
            ),
        );
        add_panel(&store, &panel);

        let dry = json(propose(&store, &["--dry-run", "--json"]));
        assert_eq!(dry["proposed"], 0, "{dry}");
        assert_eq!(dry["skipped"], 4, "{dry}");
        assert_eq!(dry["by_reason"]["conflict"], 4, "{dry}");
        let on_a = line_of(&dry, "OnA");
        assert_eq!(on_a["reason"], "conflict");
        assert!(
            on_a["connection"]
                .as_str()
                .unwrap()
                .contains("connection 0 \"LinkA\""),
            "{on_a}"
        );
        let detail = on_a["detail"].as_str().unwrap();
        assert!(
            detail.contains("LinkA") && detail.contains("LinkB"),
            "{detail}"
        );
        assert!(detail.contains("--connection"), "{detail}");
        let on_b = line_of(&dry, "OnB");
        assert!(
            on_b["connection"]
                .as_str()
                .unwrap()
                .contains("connection 1 \"LinkB\""),
            "{on_b}"
        );

        let chosen = json(propose(
            &store,
            &["--connection", "0", "--dry-run", "--json"],
        ));
        assert_eq!(chosen["proposed"], 2, "{chosen}");
        assert_eq!(chosen["skipped"], 2, "{chosen}");
        assert_eq!(chosen["by_reason"]["other-connection"], 2, "{chosen}");
        assert_eq!(line_of(&chosen, "OnA")["kind"], "would-propose");
        assert_eq!(line_of(&chosen, "SameA")["kind"], "would-propose");
        let other = line_of(&chosen, "OnB");
        assert_eq!(other["reason"], "other-connection");
        let detail = other["detail"].as_str().unwrap();
        assert!(
            detail.contains("LinkA") && detail.contains("LinkB"),
            "{detail}"
        );

        let chosen_b = json(propose(
            &store,
            &["--connection", "1", "--dry-run", "--json"],
        ));
        assert_eq!(chosen_b["proposed"], 2, "{chosen_b}");
        assert_eq!(line_of(&chosen_b, "OnB")["kind"], "would-propose");
        assert_eq!(line_of(&chosen_b, "SameB")["kind"], "would-propose");
        assert_eq!(line_of(&chosen_b, "OnA")["reason"], "other-connection");

        let bad = propose(&store, &["--connection", "9"]);
        assert_ne!(bad.code, 0, "{}", bad.out);
        assert!(
            bad.err.contains("connection 9 not in panel links.fwx"),
            "{}",
            bad.err
        );

        let done = json(propose(&store, &["--connection", "0", "--json"]));
        assert_eq!(done["proposed"], 2, "{done}");
        let proposed = line_of(&done, "OnA");
        assert!(
            proposed["why"]
                .as_str()
                .unwrap()
                .contains("connection 0 \"LinkA\""),
            "{proposed}"
        );
        let again = json(propose(&store, &["--connection", "0", "--json"]));
        assert_eq!(again["proposed"], 0, "{again}");
        assert_eq!(again["by_reason"]["already-proposed"], 2, "{again}");
        let rows = json(sclbench(&[
            "names".as_ref(),
            store.as_os_str(),
            "--source".as_ref(),
            "hmi".as_ref(),
            "--json".as_ref(),
        ]));
        assert_eq!(rows.as_array().unwrap().len(), 2, "{rows}");
    }

    #[test]
    fn propose_waiting_proposals_of_another_source() {
        let (dir, store) = propose_store("hmi-propose-other");
        let waiting = write_file(
            &dir,
            "waiting.json",
            br#"[{"block":"DB20","var":"STAT0","name":"AgentName","why":"test"},
                {"block":"DB20","var":"STAT1","name":"Tag_12","why":"test"}]"#,
        );
        ok(sclbench(&[
            "propose".as_ref(),
            store.as_os_str(),
            "--file".as_ref(),
            waiting.as_os_str(),
        ]));
        let before = json(sclbench(&[
            "names".as_ref(),
            store.as_os_str(),
            "--json".as_ref(),
        ]));
        let rows = before.as_array().unwrap();
        let agent_id = rows
            .iter()
            .find(|row| row["name"] == "AgentName")
            .and_then(|row| row["id"].as_i64())
            .unwrap();
        assert!(
            rows.iter()
                .any(|row| row["name"] == "Tag_12" && row["source"] == "agent")
        );

        let one = write_file(
            &dir,
            "one.fwx",
            &panel_tags(
                "One",
                &["LinkA"],
                &[
                    ("PanelName", plc(0, 2, 20, 0, 0, 2, 16, 0)),
                    ("PanelFresh", plc(0, 2, 20, 2, 0, 2, 16, 0)),
                    ("HmiFirst", plc(0, 2, 20, 4, 0, 2, 16, 0)),
                ],
            ),
        );
        add_panel(&store, &one);
        let text = ok(propose(&store, &["--dry-run"]));
        assert!(text.contains("skipped\tother-proposal\t"), "{text}");
        assert!(
            text.contains("AgentName") && text.contains("PanelName"),
            "{text}"
        );
        assert!(text.contains("DB20.DBW0"), "{text}");

        let done = json(propose(&store, &["--json"]));
        assert_eq!(done["proposed"], 2, "{done}");
        assert_eq!(done["by_reason"]["other-proposal"], 1, "{done}");
        let blocked = line_of(&done, "PanelName");
        assert_eq!(blocked["reason"], "other-proposal", "{blocked}");
        let detail = blocked["detail"].as_str().unwrap();
        assert!(detail.contains(&format!("#{agent_id}")), "{detail}");
        assert!(
            detail.contains("agent") && detail.contains("AgentName"),
            "{detail}"
        );
        assert!(
            detail.contains("PanelName") && detail.contains("DB20.DBW0"),
            "{detail}"
        );
        assert_eq!(line_of(&done, "PanelFresh")["kind"], "proposed");
        assert_eq!(line_of(&done, "HmiFirst")["kind"], "proposed");
        let names = json(sclbench(&[
            "names".as_ref(),
            store.as_os_str(),
            "--source".as_ref(),
            "hmi".as_ref(),
            "--json".as_ref(),
        ]));
        let names = names.as_array().unwrap();
        assert_eq!(names.len(), 2, "{names:?}");
        let first_hmi = names
            .iter()
            .find(|row| row["name"] == "HmiFirst")
            .and_then(|row| row["id"].as_i64())
            .unwrap();

        let two = write_file(
            &dir,
            "two.fwx",
            &panel_tags(
                "Two",
                &["LinkA"],
                &[("HmiSecond", plc(0, 2, 20, 4, 0, 2, 16, 0))],
            ),
        );
        add_panel(&store, &two);
        let second = json(propose(&store, &["--panel", "two.fwx", "--json"]));
        assert_eq!(second["proposed"], 0, "{second}");
        assert_eq!(second["skipped"], 1, "{second}");
        let line = line_of(&second, "HmiSecond");
        assert_eq!(line["reason"], "other-proposal", "{line}");
        let detail = line["detail"].as_str().unwrap();
        assert!(detail.contains(&format!("#{first_hmi}")), "{detail}");
        assert!(
            detail.contains("hmi") && detail.contains("HmiFirst"),
            "{detail}"
        );
        assert!(
            detail.contains("HmiSecond") && detail.contains("DB20.DBW4"),
            "{detail}"
        );
        let names = json(sclbench(&[
            "names".as_ref(),
            store.as_os_str(),
            "--source".as_ref(),
            "hmi".as_ref(),
            "--json".as_ref(),
        ]));
        assert_eq!(names.as_array().unwrap().len(), 2);
    }

    #[test]
    fn add_json_reports_fields_and_text_output_stays() {
        let (dir, store) = store("hmi-add-json");
        let one = write_file(&dir, "panel_one.fwx", &panel_bytes("PanelJson", false));
        let out = ok(sclbench(&[
            "hmi".as_ref(),
            "add".as_ref(),
            "--json".as_ref(),
            store.as_os_str(),
            one.as_os_str(),
            "--name".as_ref(),
            "P1".as_ref(),
        ]));
        let v: serde_json::Value =
            serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
        assert_eq!(v["kept"], 1, "{v}");
        assert_eq!(v["replaced"], 0, "{v}");
        assert_eq!(v["panels"][0]["action"], "kept", "{v}");
        assert_eq!(v["panels"][0]["name"], "P1", "{v}");
        assert_eq!(v["panels"][0]["device"], "PanelJson", "{v}");
        assert_eq!(v["panels"][0]["tags"], 5, "{v}");
        assert_eq!(v["panels"][0]["connections"], 1, "{v}");
        assert_eq!(
            v["panels"][0]["bytes"],
            panel_bytes("PanelJson", false).len(),
            "{v}"
        );
        assert!(
            v["notice"]
                .as_str()
                .is_some_and(|n| n.contains("whole file") && n.contains("user administration")),
            "{v}"
        );
        // the text output is unchanged when --json is absent
        let two = write_file(&dir, "panel_two.fwx", &panel_bytes("PanelTwo", false));
        let text = ok(sclbench(&[
            "hmi".as_ref(),
            "add".as_ref(),
            store.as_os_str(),
            two.as_os_str(),
            "--name".as_ref(),
            "P2".as_ref(),
        ]));
        assert!(text.contains("note\t"), "{text}");
        assert!(text.contains("kept\tP2\t"), "{text}");
        assert!(text.contains("1 kept, 0 replaced; 1 panel"), "{text}");
        // replaced in JSON too
        let other = write_file(&dir, "other.fwx", &panel_bytes("PanelOther", false));
        let v = json(sclbench(&[
            "hmi".as_ref(),
            "add".as_ref(),
            "--json".as_ref(),
            store.as_os_str(),
            other.as_os_str(),
            "--name".as_ref(),
            "P1".as_ref(),
            "--replace".as_ref(),
        ]));
        assert_eq!(v["kept"], 0, "{v}");
        assert_eq!(v["replaced"], 1, "{v}");
        assert_eq!(v["panels"][0]["action"], "replaced", "{v}");
        assert_eq!(v["panels"][0]["device"], "PanelOther", "{v}");
    }
}
