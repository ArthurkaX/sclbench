//! `docs` on a synthetic project: the refusals, the encodings, the replace,
//! and the list. The text here is invented; no plant's words are in it.

use super::{Add, Line, add, keep_all, list};
use sclbench_db::Store;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

/// A `.sclb` in a folder of its own, and that folder.
fn project(name: &str) -> (PathBuf, PathBuf) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("sclbench-docs-{name}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let store = dir.join("plant.sclb");
    Store::create(&store).unwrap();
    (dir, store)
}

fn file(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, bytes).unwrap();
    path
}

fn kept(store: &Path, files: &[PathBuf], replace: bool) -> Vec<Line> {
    match keep_all(store, files, replace) {
        Ok(lines) => lines,
        Err(_) => panic!("the store opens"),
    }
}

const MANUAL: &str = "Conveyor 2: start by the button at the panel.\nMode 3 stops the line.\n";

/// A kept text is whole and under its own file name; the same bytes again
/// add nothing, another text of the name is refused unless `--replace`.
#[test]
fn a_text_is_kept_whole_once_and_replaced_only_when_asked() {
    let (dir, store) = project("add");
    let manual = file(&dir, "manual.txt", MANUAL.as_bytes());
    let lines = kept(&store, std::slice::from_ref(&manual), false);
    assert_eq!((lines[0].action, lines[0].lines), ("kept", 2));
    assert_eq!(lines[0].encoding, "UTF-8");
    let documents = Store::open(&store).unwrap().documents().unwrap();
    assert_eq!(
        (
            documents[0].name.as_str(),
            documents[0].bytes.as_slice(),
            documents[0].imported_from.as_str()
        ),
        (
            "manual.txt",
            MANUAL.as_bytes(),
            manual.display().to_string().as_str()
        )
    );
    // the same bytes again: one document, told as kept already
    assert_eq!(
        kept(&store, std::slice::from_ref(&manual), false)[0].action,
        "already"
    );
    assert_eq!(Store::open(&store).unwrap().documents().unwrap().len(), 1);

    let other = file(&dir, "manual.txt", b"another text\n");
    assert_eq!(
        kept(&store, std::slice::from_ref(&other), false)[0].action,
        "refused"
    );
    let documents = Store::open(&store).unwrap().documents().unwrap();
    assert_eq!(documents.len(), 1);
    assert_eq!(documents[0].bytes, MANUAL.as_bytes());
    assert_eq!(
        kept(&store, std::slice::from_ref(&other), true)[0].action,
        "replaced"
    );
    let documents = Store::open(&store).unwrap().documents().unwrap();
    assert_eq!(
        documents
            .iter()
            .map(|d| d.bytes.as_slice())
            .collect::<Vec<_>>(),
        [&b"another text\n"[..]]
    );
    let _ = fs::remove_dir_all(&dir);
}

/// A PDF and a binary file are refused, each with the way to get text; the
/// files of the same run that are text still go in, and the run fails.
#[test]
fn a_pdf_and_a_binary_are_refused_and_the_texts_of_the_run_go_in() {
    let (dir, store) = project("refuse");
    let pdf = file(&dir, "manual.pdf", b"%PDF-1.4\n1 0 obj\n");
    let image = file(&dir, "panel.png", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR");
    let word = file(&dir, "description.DOCX", b"PK\x03\x04");
    let manual = file(&dir, "manual.txt", MANUAL.as_bytes());
    let report = add(&Add {
        project: &store,
        files: &[pdf, image, word, manual],
        replace: false,
        json: true,
    });
    assert!(report.is_err(), "a refusal is exit code 1");
    let documents = Store::open(&store).unwrap().documents().unwrap();
    assert_eq!(
        documents
            .iter()
            .map(|d| d.name.as_str())
            .collect::<Vec<_>>(),
        ["manual.txt"]
    );
    let _ = fs::remove_dir_all(&dir);
}

/// The words of each refusal: the extension tells what to do with the file,
/// the bytes say no text when the name does not.
#[test]
fn each_refusal_names_the_way_to_get_text() {
    let (dir, store) = project("hints");
    let cases: [(&str, &[u8], &str); 4] = [
        ("a.pdf", b"%PDF-1.4\n", "pdftotext FILE.pdf FILE.txt"),
        ("b.doc", b"\xd0\xcf\x11\xe0", "Save As plain text"),
        ("c.xlsx", b"PK\x03\x04", "Save As CSV"),
        ("d.txt", b"\x89PNG\r\n\x1a\n\0\0", "NUL bytes"),
    ];
    let files: Vec<PathBuf> = cases
        .iter()
        .map(|(name, bytes, _)| file(&dir, name, bytes))
        .collect();
    let lines = kept(&store, &files, false);
    for ((name, _, hint), line) in cases.iter().zip(&lines) {
        assert_eq!(line.action, "refused", "{name}");
        assert!(line.detail.contains(hint), "{}: {}", line.detail, hint);
    }
    assert!(Store::open(&store).unwrap().documents().unwrap().is_empty());
    let _ = fs::remove_dir_all(&dir);
}

/// cp1251 is read as it is written, and the file keeps the bytes it came
/// with: the reader of a later version reads them again.
#[test]
fn a_cp1251_text_reads_as_its_cyrillic_and_keeps_its_bytes() {
    let (dir, store) = project("cp1251");
    let bytes = b"\xCE\xF1\xF2\xE0\xED\xEE\xE2 \xEB\xE8\xED\xE8\xE8\n";
    let path = file(&dir, "manual.txt", bytes);
    let lines = kept(&store, &[path], false);
    assert_eq!(
        (lines[0].encoding.as_str(), lines[0].lines),
        ("windows-1251", 1)
    );
    let documents = Store::open(&store).unwrap().documents().unwrap();
    assert_eq!(documents[0].bytes, bytes);
    let read = crate::text::read(&documents[0].bytes);
    assert_eq!(
        read.text,
        "\u{41e}\u{441}\u{442}\u{430}\u{43d}\u{43e}\u{432} \u{43b}\u{438}\u{43d}\u{438}\u{438}\n"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// A UTF-16 document is text too (its mark excuses the NUL bytes of its
/// letters) and its line breaks are LF, as the export writes them.
#[test]
fn a_utf16_text_is_text_and_its_line_breaks_are_lf() {
    let (dir, store) = project("utf16");
    let path = file(&dir, "notes.txt", b"\xFF\xFEa\x00\r\x00\n\x00b\x00");
    let lines = kept(&store, &[path], false);
    assert_eq!(
        (lines[0].encoding.as_str(), lines[0].lines),
        ("UTF-16LE", 2)
    );
    let documents = Store::open(&store).unwrap().documents().unwrap();
    assert_eq!(crate::text::read(&documents[0].bytes).text, "a\nb");
    let _ = fs::remove_dir_all(&dir);
}

/// The list is of the documents in the store, and empty before any.
#[test]
fn the_list_counts_each_document() {
    let (dir, store) = project("list");
    assert!(list(&store, false).is_ok());
    assert!(list(&store, true).is_ok());
    let one = file(&dir, "a.txt", b"one\ntwo\n");
    let two = file(&dir, "b.txt", b"one\r\ntwo\r\nthree");
    kept(&store, &[one, two], false);
    let documents = Store::open(&store).unwrap().documents().unwrap();
    let listed: Vec<(usize, usize)> = documents
        .iter()
        .map(|d| (d.bytes.len(), crate::text::read(&d.bytes).lines))
        .collect();
    assert_eq!(listed, [(8, 2), (15, 3)]);
    assert!(list(&store, true).is_ok());
    let _ = fs::remove_dir_all(&dir);
}
