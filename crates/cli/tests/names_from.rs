//! `--names-from` on `project stl` and `project lift` through the binary,
//! on synthetic projects: an upload block keeps no declaration text, and
//! takes the names of the offline block of its number when the interfaces
//! match. The donor is a folder of the project itself, another project
//! (`PATH`, `PATH:FOLDER`) or a `.sclb`.

mod common;

use common::{Blk, Folder, Ran, Sub, import, sclbench, scratch, write_project};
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
    for what in ["stl", "lift"] {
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
        for what in ["stl", "lift"] {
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
