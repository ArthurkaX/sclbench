//! `docs add`, `docs` and the `docs/` folder of `export` through the
//! binary, on a synthetic project: encodings, refusals, the same name
//! twice, names that differ only by case, and the `status` lines before and
//! after. The texts are invented.

mod common;

use common::{Ran, import, project, sclbench, scratch};
use std::{
    fs,
    path::{Path, PathBuf},
};

const RU: &str = "\u{41a}\u{43e}\u{43d}\u{432}\u{435}\u{439}\u{435}\u{440} 2: \u{43f}\u{443}\u{441}\u{43a} \u{43a}\u{43d}\u{43e}\u{43f}\u{43a}\u{43e}\u{439} \u{43d}\u{430} \u{449}\u{438}\u{442}\u{435}.\n\u{420}\u{435}\u{436}\u{438}\u{43c} 3 \u{43e}\u{441}\u{442}\u{430}\u{43d}\u{430}\u{432}\u{43b}\u{438}\u{432}\u{430}\u{435}\u{442} \u{43b}\u{438}\u{43d}\u{438}\u{44e}.\n";

fn store(name: &str) -> (PathBuf, PathBuf) {
    let dir = scratch(name);
    let plant = dir.join("plant");
    project(&plant);
    let store = dir.join("plant.sclb");
    import(&plant, &store);
    (dir, store)
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let sub = dir.join("files");
    fs::create_dir_all(&sub).unwrap();
    let path = sub.join(name);
    fs::write(&path, bytes).unwrap();
    path
}

fn run(args: &[&Path]) -> Ran {
    sclbench(args)
}

fn docs_add(store: &Path, files: &[&Path], extra: &[&str]) -> Ran {
    let mut args: Vec<&std::ffi::OsStr> = vec!["docs".as_ref(), store.as_os_str(), "add".as_ref()];
    args.extend(files.iter().map(|f| f.as_os_str()));
    args.extend(extra.iter().map(|e| std::ffi::OsStr::new(*e)));
    sclbench(&args)
}

fn json(args: &[&std::ffi::OsStr]) -> serde_json::Value {
    let r = sclbench(args);
    serde_json::from_str(&r.out).unwrap_or_else(|e| panic!("{e}: {}{}", r.out, r.err))
}

fn status_lines(store: &Path) -> Vec<String> {
    let r = sclbench(&["status".as_ref(), store.as_os_str()]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    r.out.lines().map(str::to_owned).collect()
}

fn cp1251(text: &str) -> Vec<u8> {
    let (bytes, _, bad) = encoding_rs::WINDOWS_1251.encode(text);
    assert!(!bad);
    bytes.into_owned()
}

#[test]
fn texts_in_each_encoding_are_kept_whole_and_listed() {
    let (dir, store) = store("docs-encodings");
    let utf8 = write(
        &dir,
        "notes.txt",
        "Pump 1 starts at level 3.\nPump 2 follows.\n".as_bytes(),
    );
    let ru = write(
        &dir,
        "\u{43e}\u{43f}\u{438}\u{441}\u{430}\u{43d}\u{438}\u{435}.txt",
        &cp1251(RU),
    );
    let r = docs_add(&store, &[&utf8, &ru], &["--json"]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let report: serde_json::Value = serde_json::from_str(&r.out).unwrap();
    assert_eq!(report["added"], 2, "{report}");
    assert_eq!(report["refused"], 0, "{report}");
    let lines = report["lines"].as_array().unwrap();
    assert_eq!(lines[0]["encoding"], "UTF-8");
    assert_eq!(lines[1]["encoding"], "windows-1251");
    assert_eq!(lines[1]["lines"], 2);

    // the list holds each once, with its encoding and lines
    let listed = json(&["docs".as_ref(), store.as_os_str(), "--json".as_ref()]);
    assert_eq!(listed["count"], 2, "{listed}");
    let docs = listed["documents"].as_array().unwrap();
    let ru_doc = docs
        .iter()
        .find(|d| d["name"] == "\u{43e}\u{43f}\u{438}\u{441}\u{430}\u{43d}\u{438}\u{435}.txt")
        .unwrap();
    assert_eq!(ru_doc["encoding"], "windows-1251");
    assert_eq!(ru_doc["bytes"], cp1251(RU).len());
    let text = run(&[Path::new("docs"), &store]);
    assert_eq!(text.code, 0);
    assert!(
        text.out
            .contains("\u{43e}\u{43f}\u{438}\u{441}\u{430}\u{43d}\u{438}\u{435}.txt\t"),
        "{}",
        text.out
    );
    assert!(text.out.contains("windows-1251\t2 lines\t"), "{}", text.out);
    assert!(
        text.out
            .lines()
            .last()
            .unwrap()
            .starts_with("2 documents, "),
        "{}",
        text.out
    );
}

#[test]
fn a_binary_and_a_pdf_are_refused_and_the_text_beside_them_goes_in() {
    let (dir, store) = store("docs-refused");
    let good = write(&dir, "good.txt", b"one line\n");
    let blob = write(&dir, "dump.txt", b"head\0tail\n");
    let pdf = write(&dir, "manual.pdf", b"%PDF-1.4 text\n");
    let r = docs_add(&store, &[&blob, &good, &pdf], &[]);
    assert_eq!(r.code, 1, "{}{}", r.out, r.err);
    assert!(
        r.out.contains("dump.txt") && r.out.contains("refused"),
        "{}",
        r.out
    );
    assert!(r.out.contains("NUL"), "{}", r.out);
    assert!(r.out.contains("pdftotext"), "{}", r.out);
    assert!(
        r.out.contains("good.txt") && r.out.contains("kept"),
        "{}",
        r.out
    );
    assert!(
        r.out.lines().last().unwrap().ends_with("2 refused"),
        "{}",
        r.out
    );
    let listed = json(&["docs".as_ref(), store.as_os_str(), "--json".as_ref()]);
    assert_eq!(listed["count"], 1, "{listed}");
    assert_eq!(listed["documents"][0]["name"], "good.txt");
}

#[test]
fn the_same_name_twice_is_refused_unless_replaced() {
    let (dir, store) = store("docs-twice");
    let first = write(&dir, "plan.txt", b"first version\n");
    assert_eq!(docs_add(&store, &[&first], &[]).code, 0);
    // the same bytes again add nothing and are not an error
    let again = docs_add(&store, &[&first], &[]);
    assert_eq!(again.code, 0, "{}{}", again.out, again.err);
    assert!(again.out.contains("already"), "{}", again.out);
    // another text under the name is refused, and the first stays
    let other = dir.join("other");
    fs::create_dir_all(&other).unwrap();
    let second = write(&other, "plan.txt", b"second version\n");
    let refused = docs_add(&store, &[&second], &[]);
    assert_eq!(refused.code, 1, "{}{}", refused.out, refused.err);
    assert!(refused.out.contains("--replace"), "{}", refused.out);
    let listed = json(&["docs".as_ref(), store.as_os_str(), "--json".as_ref()]);
    assert_eq!(listed["documents"][0]["bytes"], 14, "{listed}");
    // --replace keeps the new one in its place
    let replaced = docs_add(&store, &[&second], &["--replace"]);
    assert_eq!(replaced.code, 0, "{}{}", replaced.out, replaced.err);
    assert!(replaced.out.contains("replaced"), "{}", replaced.out);
    let listed = json(&["docs".as_ref(), store.as_os_str(), "--json".as_ref()]);
    assert_eq!(listed["count"], 1, "{listed}");
    assert_eq!(listed["documents"][0]["bytes"], 15, "{listed}");
}

#[test]
fn status_asks_for_documents_until_there_is_one() {
    let (dir, store) = store("docs-status");
    let before = status_lines(&store);
    assert!(
        before
            .iter()
            .any(|l| l.starts_with("next\tsclbench docs ") && l.contains(" add FILE...")),
        "{before:?}"
    );
    assert!(
        !before.iter().any(|l| l.starts_with("docs\t")),
        "{before:?}"
    );
    let manual = write(&dir, "manual.txt", b"a\nb\nc\n");
    assert_eq!(docs_add(&store, &[&manual], &[]).code, 0);
    let after = status_lines(&store);
    assert!(
        !after
            .iter()
            .any(|l| l.contains("docs ") && l.starts_with("next\t")),
        "{after:?}"
    );
    let line = after.iter().find(|l| l.starts_with("docs\t")).unwrap();
    assert!(
        line.starts_with("docs\t1\t3 lines, 0 kB\tmanual.txt 3 lines"),
        "{line}"
    );
}

/// `export` writes each document to `docs/` as UTF-8 with LF, and two
/// documents whose file would be one name (also on a filesystem that folds
/// case) are told apart by the id.
#[test]
fn the_export_holds_the_documents_in_utf8_and_keeps_colliding_names_apart() {
    let (dir, store) = store("docs-export");
    let ru = write(&dir, "Manual.txt", &cp1251(&RU.replace('\n', "\r\n")));
    let md = write(&dir, "manual.md", b"# Notes\nLine\n");
    let csv = write(&dir, "alarms.csv", "A1;Fault\r\nA2;Stop\r\n".as_bytes());
    let r = docs_add(&store, &[&ru, &md, &csv], &[]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let out = dir.join("out");
    let r = run(&[Path::new("export"), &store, &out]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let mut names: Vec<String> = fs::read_dir(out.join("docs"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let listed = json(&["docs".as_ref(), store.as_os_str(), "--json".as_ref()]);
    let id = listed["documents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["name"] == "manual.md")
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    assert_eq!(
        names,
        [
            "Manual.txt".to_owned(),
            "alarms.txt".to_owned(),
            format!("manual #{id}.txt")
        ]
    );
    let lowered: std::collections::BTreeSet<_> = names.iter().map(|n| n.to_lowercase()).collect();
    assert_eq!(
        lowered.len(),
        names.len(),
        "a folding filesystem keeps all three"
    );
    assert_eq!(fs::read_to_string(out.join("docs/Manual.txt")).unwrap(), RU);
    assert_eq!(
        fs::read_to_string(out.join("docs/alarms.txt")).unwrap(),
        "A1;Fault\nA2;Stop\n"
    );
    let index = fs::read_to_string(out.join("INDEX.md")).unwrap();
    for name in &names {
        assert!(index.contains(&format!("`docs/{name}`")), "{name}: {index}");
    }
}
