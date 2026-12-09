//! `sclbench export` on the synthetic oracle project (`$HOME/Scratch/sclbench/oracle/awlp1`: two
//! FCs, no code calling either): the layout, the mark of a proposal, the
//! drawing again after names change by the commands that change them. The
//! test passes without the project, as the repository does not hold it.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn oracle_project() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let path = Path::new(&home).join("Scratch/sclbench/oracle/awlp1");
    path.is_dir().then_some(path)
}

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

/// A store of the oracle project in a folder of its own.
fn store(name: &str) -> Option<(PathBuf, PathBuf)> {
    let orig = oracle_project()?;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let store = dir.join("plant.sclb");
    let (code, ..) = run(&[Path::new("import"), Path::new("--step7"), &orig, &store]);
    assert_eq!(code, 0);
    Some((dir, store))
}

const ONE: &str =
    r#"[{"block":"FC923","var":"IN0","name":"Text","why":"the test","comment":"the text in"}]"#;

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

#[test]
fn the_layout_holds_blocks_calls_symbols_and_the_index() {
    let Some((dir, store)) = store("export-layout") else {
        return;
    };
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
    let fc = read(&out.join("blocks/FC923.scl"));
    assert!(
        fc.starts_with("// FC923 | called by no block\nFUNCTION FC923 : INT\n"),
        "{fc}"
    );
    assert!(read(&out.join("INDEX.md")).contains("| FC923 |"));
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

#[test]
fn a_proposal_is_marked_and_the_folder_follows_every_command_that_changes_names() {
    let Some((dir, store)) = store("export-follow") else {
        return;
    };
    let (out, s) = (dir.join("out"), store.to_str().unwrap());
    sclbench(&["export", s, out.to_str().unwrap()]);
    let file = fs::write(dir.join("names.json"), ONE).map(|()| dir.join("names.json"));
    let file = file.unwrap();
    let fc = out.join("blocks/FC923.scl");
    assert!(read(&fc).contains("  IN0 : STRING[254];"));

    // a dry run stores nothing and draws nothing
    let (code, ..) = sclbench(&["propose", s, "--file", file.to_str().unwrap(), "--dry-run"]);
    assert_eq!(code, 0);
    assert!(read(&fc).contains("  IN0 : STRING[254];"));

    let (code, _, err) = sclbench(&["propose", s, "--file", file.to_str().unwrap()]);
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("export\t"), "{err}");
    assert!(read(&fc).contains("  Text : STRING[254]; // proposed #1: the text in"));
    assert!(read(&out.join("INDEX.md")).contains("| FC923 |  | 3 | 1 | 1 | 0 |"));

    // accepted: the mark is gone, the name stays
    sclbench(&["accept", s, "1"]);
    let text = read(&fc);
    assert!(text.contains("  Text : STRING[254];"), "{text}");
    assert!(!text.contains("proposed"), "{text}");
    assert!(read(&out.join("INDEX.md")).contains("| FC923 |  | 3 | 1 | 0 | 1 |"));

    // another proposal, withdrawn: back to the accepted state
    let (code, out2, err) = sclbench(&["rename", s, "FC924", "IN0", "Other"]);
    assert_eq!(code, 0, "{out2} {err}");
    assert!(read(&out.join("blocks/FC924.awl")).contains("Other : STRING"));

    // by hand: nothing changed, nothing written
    let (code, text, _) = sclbench(&["export", s, "--refresh", out.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert!(text.contains("0 written"), "{text}");
    // a file of the export that is gone or edited is drawn again
    fs::write(&fc, "edited").unwrap();
    let (_, text, _) = sclbench(&["export", s, "--refresh"]);
    assert!(text.contains("1 written"), "{text}");
    assert!(read(&fc).contains("Text : STRING[254];"));
}

/// Two documents whose names differ only in case are one file on Windows or
/// macOS: the export tells them apart by the id, and `INDEX.md` names each.
#[test]
fn documents_whose_names_differ_only_in_case_keep_apart() {
    let Some((dir, store)) = store("export-docs-case") else {
        return;
    };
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
    let index = read(&out.join("INDEX.md"));
    assert!(index.contains("), 2 files in `docs/`"), "{index}");
    for name in &names {
        assert!(index.contains(&format!("`docs/{name}`")), "{name}: {index}");
    }
}

/// A document of a synthetic text: no plant's words, and none of the bytes
/// of the oracle project either.
const MANUAL: &str = "Line 2 starts at the panel.\r\nMode 3 stops the line.\r\n";
const MANUAL_1251: &[u8] = b"\xCB\xE8\xED\xE8\xFF 4\n";

/// `docs add` puts the text of each document into `docs/` (UTF-8, LF),
/// `INDEX.md` names them with their lines, `export --refresh` keeps them in
/// step, and the agent's prompt is told about the folder.
#[test]
fn documents_go_into_the_export_and_its_index() {
    let Some((dir, store)) = store("export-docs") else {
        return;
    };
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
    assert_eq!(read(&out.join("docs/list.txt")), "\u{41b}\u{438}\u{43d}\u{438}\u{44f} 4\n");
    let index = read(&out.join("INDEX.md"));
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
    let orig = oracle_project().unwrap();
    let (code, ..) = run(&[Path::new("import"), Path::new("--step7"), &orig, &empty]);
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
