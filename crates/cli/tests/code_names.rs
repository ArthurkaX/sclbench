//! `sclbench code-names`: the merged AWL source of a taken STL FB/FC with its
//! backup's names, comments and titles; it writes nothing into the project.

#[path = "common/mod.rs"]
mod common;

use common::{Blk, Folder, Sub, sclbench, scratch, write_project};
use std::path::Path;

const BE: &[u8] = &[0x65, 0x00];
/// An FB interface record: header with `number` and entries of `(type, section)`.
fn fb_iface(number: u32, entries: &[(u8, u8)]) -> Vec<u8> {
    let list: Vec<u8> = entries.iter().flat_map(|&(ty, sec)| [ty, sec]).collect();
    let mut bytes = vec![1];
    bytes.extend_from_slice(&(number as u16).to_le_bytes());
    bytes.extend_from_slice(&(list.len() as u16).to_le_bytes());
    bytes.extend_from_slice(&[0, 0]);
    bytes.extend_from_slice(&list);
    bytes
}

fn fb_iface_raw(number: u32, list: &[u8]) -> Vec<u8> {
    let mut bytes = vec![1];
    bytes.extend_from_slice(&(number as u16).to_le_bytes());
    bytes.extend_from_slice(&(list.len() as u16).to_le_bytes());
    bytes.extend_from_slice(&[0, 0]);
    bytes.extend_from_slice(list);
    bytes
}

fn heading(title: &str, comment: &str) -> Vec<u8> {
    let comment_at = 4 + title.len();
    let mut out = vec![3];
    out.extend_from_slice(&(comment_at as u16).to_le_bytes());
    out.extend_from_slice(title.as_bytes());
    out.push(0);
    out.extend_from_slice(comment.as_bytes());
    out.push(0);
    out
}

fn entry(distance: u16, kind: [u8; 2], payload: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    out.extend_from_slice(&distance.to_le_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(payload.as_bytes());
    out
}

fn record(title: &str, comment: &str, entries: &[u8]) -> Vec<u8> {
    let comment_at = 7 + title.len();
    let entries_at = comment_at + comment.len() + 1;
    let mut out = vec![6, comment_at as u8, 0];
    out.extend_from_slice(&(entries_at as u16).to_le_bytes());
    out.push(6);
    out.extend_from_slice(title.as_bytes());
    out.push(0);
    out.extend_from_slice(comment.as_bytes());
    out.push(0);
    out.extend_from_slice(entries);
    out
}

fn fb(
    number: u32,
    entries: &[(u8, u8)],
    code: &[u8],
    text: Option<&str>,
    info: Option<(Vec<u8>, Vec<u8>)>,
) -> Blk {
    let mut block = Blk {
        typ: 14,
        number,
        subs: vec![
            Sub::new(14, code, &fb_iface(number, entries))
                .with_extra(&[1, 0, code.len() as u8, 0])
                .with_instance_access(0),
        ],
    };
    if let Some(text) = text {
        block = block.with(Sub::new(4, text.as_bytes(), &[]));
    }
    if let Some((body, extra)) = info {
        let sub = Sub::new(18, &body, &heading("Title", " Block note")).with_extra(&extra);
        block = block.with(sub);
    }
    block
}

fn fb_raw(number: u32, list: &[u8], code: &[u8], text: Option<&str>) -> Blk {
    let mut block = Blk {
        typ: 14,
        number,
        subs: vec![
            Sub::new(14, code, &fb_iface_raw(number, list))
                .with_extra(&[1, 0, code.len() as u8, 0])
                .with_instance_access(0),
        ],
    };
    if let Some(text) = text {
        block = block.with(Sub::new(4, text.as_bytes(), &[]));
    }
    block
}

fn project(dir: &Path, backup: Vec<Blk>, upload: Vec<Blk>) -> std::path::PathBuf {
    let root = dir.join("plant");
    let folders = vec![
        Folder {
            id: 1,
            blocks: backup,
        },
        Folder {
            id: 2,
            blocks: upload,
        },
    ];
    write_project(&root, &folders);
    root
}

fn run(project: &Path, block: &str, extra: &[&str]) -> common::Ran {
    let mut args = vec![
        "code-names".to_owned(),
        project.display().to_string(),
        block.to_owned(),
        "--backup".to_owned(),
        "00000001".to_owned(),
        "--folder".to_owned(),
        "2".to_owned(),
    ];
    args.extend(extra.iter().map(|s| s.to_string()));
    sclbench(&args)
}

#[test]
fn equal_code_gets_all_names_and_comments_back() {
    let dir = scratch("code-names-equal");
    let body = record(
        "Net title",
        " Net note",
        &entry(1, [0x80, 0x28], " first note"),
    );
    let extra = vec![1, 0, body.len() as u8, 0];
    let backup = fb(
        20,
        &[(5, 1)],
        BE,
        Some("VAR_INPUT\r\n  Speed : INT; // how fast\r\nEND_VAR\r\n"),
        Some((body, extra)),
    );
    let present = fb(20, &[(5, 1)], BE, None, None);
    let root = project(&dir, vec![backup], vec![present]);
    let ran = run(&root, "FB20", &["--json"]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    let doc: serde_json::Value = serde_json::from_str(&ran.out).unwrap();
    let source = doc["source"].as_str().unwrap();
    assert!(source.contains("Speed : INT; // how fast"), "{source}");
    assert!(source.contains("TITLE =Title"), "{source}");
    assert!(source.contains("// Block note"), "{source}");
    assert!(source.contains("TITLE =Net title"), "{source}");
    assert!(source.contains("// Net note"), "{source}");
    assert!(source.contains("// first note"), "{source}");
    assert_eq!(doc["names"], 1);
    assert!(doc["comments"].as_u64().unwrap() >= 2);
    assert_eq!(doc["left_names"].as_array().unwrap().len(), 0);
    assert_eq!(doc["left_comments"].as_array().unwrap().len(), 0);
}

#[test]
fn changed_layout_keeps_only_certain_names_and_lists_the_rest() {
    let dir = scratch("code-names-layout");
    let backup = fb(
        20,
        &[(5, 1), (5, 1)],
        BE,
        Some("VAR_INPUT\r\n  Speed : INT; // fast\r\n  Torque : INT; // strong\r\nEND_VAR\r\n"),
        None,
    );
    // the present block has the same first input and a DINT second input
    let present = fb(20, &[(5, 1), (7, 1)], BE, None, None);
    let root = project(&dir, vec![backup], vec![present]);
    let ran = run(&root, "FB20", &["--json"]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    let doc: serde_json::Value = serde_json::from_str(&ran.out).unwrap();
    let source = doc["source"].as_str().unwrap();
    assert!(source.contains("Speed : INT; // fast"), "{source}");
    assert!(source.contains("IN1 : DINT"), "{source}");
    assert!(!source.contains("Torque"), "{source}");
    assert_eq!(doc["names"], 1);
    let left = doc["left_names"].as_array().unwrap();
    assert!(
        left.iter()
            .any(|x| x["old"] == "Torque" && x["positional"] == "IN1"),
        "{left:?}"
    );
    let comments = doc["left_comments"].as_array().unwrap();
    assert!(
        comments
            .iter()
            .any(|x| x["text"].as_str().unwrap().contains("strong")),
        "{comments:?}"
    );
}

#[test]
fn inserted_changed_and_deleted_lines_do_not_take_old_comments() {
    let dir = scratch("code-names-lines");
    const OLD: &[u8] = &[
        0x0a, 0x05, // L MB 5
        0x13, 0xff, // T MW 255
        0x1a, 0x00, // L MD 0
        0x4a, 0x05, // L IB 5
        0x53, 0x85, // T QW 5
        0x65, 0x00, // BE
    ];
    const PRESENT: &[u8] = &[
        0x0a, 0x05, // L MB 5 (equal)
        0x0a, 0x06, // L MB 6 (inserted)
        0x13, 0xff, // T MW 255 (equal)
        0x1a, 0x00, // L MD 0 (equal)
        0x13, 0x00, // T MW 0 (changed from L IB 5, same length)
        0x65, 0x00, // BE (equal; old T QW 5 deleted)
    ];
    let mut entries = Vec::new();
    for text in [" one", " two", " three", " four", " five", " six"] {
        entries.extend(entry(1, [0x80, 0x28], text));
    }
    let body = record("Net", "", &entries);
    let extra = vec![1, 0, body.len() as u8, 0];
    let backup = fb(
        20,
        &[(5, 1)],
        OLD,
        Some("VAR_INPUT\r\n  Speed : INT;\r\nEND_VAR\r\n"),
        Some((body, extra)),
    );
    let present = fb(20, &[(5, 1)], PRESENT, None, None);
    let root = project(&dir, vec![backup], vec![present]);
    let ran = run(&root, "FB20", &["--json"]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    let doc: serde_json::Value = serde_json::from_str(&ran.out).unwrap();
    let source = doc["source"].as_str().unwrap();
    assert!(
        source.contains("L MB 5") && source.contains("// one"),
        "{source}"
    );
    assert!(
        source.contains("T MW 255") && source.contains("// two"),
        "{source}"
    );
    assert!(
        source.contains("L MD 0") && source.contains("// three"),
        "{source}"
    );
    assert!(
        source.contains("BE;") && source.contains("// six"),
        "{source}"
    );
    assert!(!source.contains("// four"), "{source}");
    assert!(!source.contains("// five"), "{source}");
    let left = doc["left_comments"].as_array().unwrap();
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(
        left.iter()
            .any(|x| x["text"].as_str().unwrap().contains("// four")),
        "{left:?}"
    );
    assert!(
        left.iter()
            .any(|x| x["text"].as_str().unwrap().contains("// five")),
        "{left:?}"
    );
}

#[test]
fn struct_member_names_and_member_comments_come_back() {
    let dir = scratch("code-names-members");
    let list = [0x11, 1, 2, 5, 1, 1, 1, 5, 2];
    let text = "VAR_INPUT\r\n  Rec : STRUCT\r\n    A : INT; // first member\r\n    B : BOOL; // second member\r\n  END_STRUCT;\r\nEND_VAR\r\nVAR_OUTPUT\r\n  Done : INT; // out comment\r\nEND_VAR\r\n";
    let backup = fb_raw(20, &list, BE, Some(text));
    let present = fb_raw(20, &list, BE, None);
    let root = project(&dir, vec![backup], vec![present]);
    let ran = run(&root, "FB20", &["--json"]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    let doc: serde_json::Value = serde_json::from_str(&ran.out).unwrap();
    let source = doc["source"].as_str().unwrap();
    assert!(source.contains("Rec : STRUCT"), "{source}");
    assert!(source.contains("A : INT; // first member"), "{source}");
    assert!(source.contains("B : BOOL; // second member"), "{source}");
    assert!(source.contains("Done : INT; // out comment"), "{source}");
    assert_eq!(doc["names"], 4);
}

#[test]
fn present_struct_member_names_and_comments_are_kept() {
    let dir = scratch("code-names-own-members");
    let list = [0x11, 1, 2, 5, 1, 1, 1, 5, 2];
    let backup_text = "VAR_INPUT\r\n  Rec : STRUCT\r\n    A : INT; // first member\r\n    B : BOOL; // second member\r\n  END_STRUCT;\r\nEND_VAR\r\nVAR_OUTPUT\r\n  Done : INT; // out comment\r\nEND_VAR\r\n";
    let present_text = "VAR_INPUT\r\n  Rec : STRUCT\r\n    OwnA : INT; // own first\r\n    B : BOOL; // second member\r\n  END_STRUCT;\r\nEND_VAR\r\nVAR_OUTPUT\r\n  Done : INT; // out comment\r\nEND_VAR\r\n";
    let backup = fb_raw(20, &list, BE, Some(backup_text));
    let present = fb_raw(20, &list, BE, Some(present_text));
    let root = project(&dir, vec![backup], vec![present]);
    let ran = run(&root, "FB20", &["--json"]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    let doc: serde_json::Value = serde_json::from_str(&ran.out).unwrap();
    let source = doc["source"].as_str().unwrap();
    assert!(source.contains("OwnA : INT; // own first"), "{source}");
    assert!(source.contains("B : BOOL; // second member"), "{source}");
    assert!(!source.contains("A : INT; // first member"), "{source}");
    assert_eq!(doc["names"], 0, "{}", ran.out);
    assert_eq!(doc["comments"], 0, "{}", ran.out);
}

fn code_block(
    typ: u32,
    number: u32,
    code_kind: u32,
    text_kind: u32,
    language: u32,
    attributes: u32,
    text: &str,
) -> Blk {
    let mut code = Sub::new(code_kind, BE, &fb_iface(number, &[(5, 1)]))
        .with_extra(&[1, 0, BE.len() as u8, 0])
        .with_attributes(attributes);
    code.language = language;
    Blk {
        typ,
        number,
        subs: vec![code, Sub::new(text_kind, text.as_bytes(), &[])],
    }
}

fn refusal(dir: &str, present: Blk, expected: &str) {
    let dir = scratch(dir);
    let backup = fb(
        20,
        &[(5, 1)],
        BE,
        Some("VAR_INPUT\r\n  Speed : INT;\r\nEND_VAR\r\n"),
        None,
    );
    let root = project(&dir, vec![backup], vec![present]);
    let ran = run(&root, "FB20", &[]);
    assert_eq!(ran.code, 1, "{}{}", ran.out, ran.err);
    let why = format!("{}{}", ran.out, ran.err);
    assert!(why.contains(expected), "{why}");
}

#[test]
fn know_how_protected_standard_and_non_stl_blocks_are_refused() {
    let text = "VAR_INPUT\r\n  Speed : INT;\r\nEND_VAR\r\n";
    refusal(
        "code-names-khp",
        code_block(14, 20, 14, 4, 1, 0x40, text),
        "KNOW_HOW_PROTECT",
    );
    refusal(
        "code-names-standard",
        code_block(14, 20, 14, 4, 1, 0x02, text),
        "standard library",
    );
    refusal(
        "code-names-scl",
        code_block(14, 20, 14, 4, 4, 0, text),
        "not STL",
    );
}

#[test]
fn names_in_source_lists_the_declared_names_for_the_write_check() {
    let dir = scratch("code-names-expected-names");
    let backup = fb(
        20,
        &[(5, 1), (1, 2)],
        BE,
        Some(
            "VAR_INPUT\r\n  Speed : INT;\r\nEND_VAR\r\nVAR_OUTPUT\r\n  Done : BOOL;\r\nEND_VAR\r\n",
        ),
        None,
    );
    let present = fb(20, &[(5, 1), (1, 2)], BE, None, None);
    let root = project(&dir, vec![backup], vec![present]);
    let ran = run(&root, "FB20", &["--json"]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    let doc: serde_json::Value = serde_json::from_str(&ran.out).unwrap();
    let names: Vec<&str> = doc["names_in_source"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(names.contains(&"Speed"), "{names:?}");
    assert!(names.contains(&"Done"), "{names:?}");
}

#[test]
fn an_ob_with_stl_code_merges_like_an_fb() {
    let dir = scratch("code-names-ob");
    let text = concat!(
        "TITLE =\r\nVAR_TEMP\r\n",
        "  X0 : INT;\r\n  X1 : INT;\r\n  X2 : INT;\r\n  X3 : INT;\r\n  X4 : INT;\r\n",
        "  X5 : INT;\r\n  X6 : INT;\r\n  X7 : INT;\r\n  X8 : INT;\r\n  X9 : INT;\r\n",
        "END_VAR\r\n"
    );
    let entries = [(5u8, 5u8); 10];
    let mut backup = Blk {
        typ: 8,
        number: 1,
        subs: vec![
            Sub::new(8, BE, &fb_iface(1, &entries)).with_extra(&[1, 0, BE.len() as u8, 0]),
            Sub::new(3, text.as_bytes(), &[]),
        ],
    };
    backup = backup.with(Sub::new(17, &[], &heading("Title", " Block note")));
    let present = Blk {
        typ: 8,
        number: 1,
        subs: vec![Sub::new(8, BE, &fb_iface(1, &entries)).with_extra(&[1, 0, BE.len() as u8, 0])],
    };
    let root = project(&dir, vec![backup], vec![present]);
    let ran = run(&root, "OB1", &["--json"]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    let doc: serde_json::Value = serde_json::from_str(&ran.out).unwrap();
    let source = doc["source"].as_str().unwrap();
    assert!(source.contains("X0 : INT;"), "{source}");
    assert!(source.contains("TITLE =Title"), "{source}");
}

fn full_declaration_text() -> &'static str {
    "VAR_INPUT\r\n  Speed : INT; // how fast\r\n  Torque : INT; // strong\r\nEND_VAR\r\nVAR_OUTPUT\r\n  Done : BOOL; // ready\r\nEND_VAR\r\n"
}

fn full_info(net_title: &str, net_note: &str, note: &str) -> (Vec<u8>, Vec<u8>) {
    let entries = if note.is_empty() {
        Vec::new()
    } else {
        entry(1, [0x80, 0x28], note)
    };
    let body = record(net_title, net_note, &entries);
    let extra = vec![1, 0, body.len() as u8, 0];
    (body, extra)
}

#[allow(clippy::too_many_arguments)]
fn fb_with_info(
    number: u32,
    entries: &[(u8, u8)],
    code: &[u8],
    text: Option<&str>,
    title: &str,
    block_note: &str,
    net_title: &str,
    net_note: &str,
    note: &str,
) -> Blk {
    let (body, extra) = full_info(net_title, net_note, note);
    fb(number, entries, code, text, None)
        .with(Sub::new(18, &body, &heading(title, block_note)).with_extra(&extra))
}

#[test]
fn present_names_comments_and_titles_bring_nothing_back() {
    let dir = scratch("code-names-all-present");
    let entries = [(5, 1), (5, 1), (1, 2)];
    let backup = fb_with_info(
        20,
        &entries,
        BE,
        Some(full_declaration_text()),
        "Title",
        " Block note",
        "Net title",
        " Net note",
        " first note",
    );
    let present = fb_with_info(
        20,
        &entries,
        BE,
        Some(full_declaration_text()),
        "Title",
        " Block note",
        "Net title",
        " Net note",
        " first note",
    );
    let root = project(&dir, vec![backup], vec![present]);
    let ran = run(&root, "FB20", &["--json"]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    let doc: serde_json::Value = serde_json::from_str(&ran.out).unwrap();
    let source = doc["source"].as_str().unwrap();
    assert!(source.contains("Speed : INT; // how fast"), "{source}");
    assert!(source.contains("Torque : INT; // strong"), "{source}");
    assert!(source.contains("Done : BOOL; // ready"), "{source}");
    assert!(source.contains("TITLE =Title"), "{source}");
    assert!(source.contains("TITLE =Net title"), "{source}");
    assert!(source.contains("// Block note"), "{source}");
    assert!(source.contains("// Net note"), "{source}");
    assert!(source.contains("// first note"), "{source}");
    assert_eq!(doc["names"], 0, "{}", ran.out);
    assert_eq!(doc["comments"], 0, "{}", ran.out);
    assert_eq!(doc["titles"], 0, "{}", ran.out);
    assert!(doc["left_names"].as_array().unwrap().is_empty());
    assert!(doc["left_comments"].as_array().unwrap().is_empty());
}

#[test]
fn only_the_missing_names_comments_and_titles_come_back() {
    let dir = scratch("code-names-some-missing");
    let entries = [(5, 1), (5, 1), (1, 2)];
    let backup = fb_with_info(
        20,
        &entries,
        BE,
        Some(full_declaration_text()),
        "Title",
        " Block note",
        "Net title",
        " Net note",
        " first note",
    );
    let present = fb_with_info(
        20,
        &entries,
        BE,
        Some(
            "VAR_INPUT\r\n  Speed : INT; // how fast\r\n  IN1 : INT;\r\nEND_VAR\r\nVAR_OUTPUT\r\n  Done : BOOL;\r\nEND_VAR\r\n",
        ),
        "Title",
        " Block note",
        "",
        "",
        "",
    );
    let root = project(&dir, vec![backup], vec![present]);
    let ran = run(&root, "FB20", &["--json"]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    let doc: serde_json::Value = serde_json::from_str(&ran.out).unwrap();
    let source = doc["source"].as_str().unwrap();
    assert!(source.contains("Speed : INT; // how fast"), "{source}");
    assert!(source.contains("Torque : INT; // strong"), "{source}");
    assert!(source.contains("Done : BOOL; // ready"), "{source}");
    assert!(source.contains("TITLE =Net title"), "{source}");
    assert_eq!(doc["names"], 1, "{}", ran.out);
    assert_eq!(doc["comments"], 4, "{}", ran.out);
    assert_eq!(doc["titles"], 1, "{}", ran.out);
}

#[test]
fn a_real_upload_with_no_names_still_gets_everything_back() {
    let dir = scratch("code-names-none-present");
    let entries = [(5, 1), (5, 1), (1, 2)];
    let backup = fb_with_info(
        20,
        &entries,
        BE,
        Some(full_declaration_text()),
        "Title",
        " Block note",
        "Net title",
        " Net note",
        " first note",
    );
    let present = fb(20, &entries, BE, None, None);
    let root = project(&dir, vec![backup], vec![present]);
    let ran = run(&root, "FB20", &["--json"]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    let doc: serde_json::Value = serde_json::from_str(&ran.out).unwrap();
    let source = doc["source"].as_str().unwrap();
    assert!(source.contains("Speed : INT; // how fast"), "{source}");
    assert!(source.contains("Torque : INT; // strong"), "{source}");
    assert!(source.contains("Done : BOOL; // ready"), "{source}");
    assert!(source.contains("TITLE =Net title"), "{source}");
    assert_eq!(doc["names"], 3, "{}", ran.out);
    assert_eq!(doc["comments"], 6, "{}", ran.out);
    assert_eq!(doc["titles"], 2, "{}", ran.out);
}

#[test]
fn the_present_blocks_own_names_and_comments_are_not_replaced() {
    let dir = scratch("code-names-own-different");
    let entries = [(5, 1), (5, 1), (1, 2)];
    let backup = fb_with_info(
        20,
        &entries,
        BE,
        Some(full_declaration_text()),
        "Title",
        " Block note",
        "Net title",
        " Net note",
        " first note",
    );
    let present = fb_with_info(
        20,
        &entries,
        BE,
        Some(
            "VAR_INPUT\r\n  Velocity : INT; // own fast\r\n  Moment : INT; // own strong\r\nEND_VAR\r\nVAR_OUTPUT\r\n  Ready : BOOL; // own ready\r\nEND_VAR\r\n",
        ),
        "Own title",
        " Own note",
        "OwnNet",
        " Own net note",
        " own note",
    );
    let root = project(&dir, vec![backup], vec![present]);
    let ran = run(&root, "FB20", &["--json"]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    let doc: serde_json::Value = serde_json::from_str(&ran.out).unwrap();
    let source = doc["source"].as_str().unwrap();
    assert!(source.contains("Velocity : INT; // own fast"), "{source}");
    assert!(source.contains("Moment : INT; // own strong"), "{source}");
    assert!(source.contains("Ready : BOOL; // own ready"), "{source}");
    assert!(source.contains("TITLE =Own title"), "{source}");
    assert!(source.contains("TITLE =OwnNet"), "{source}");
    assert!(source.contains("// Own note"), "{source}");
    assert!(source.contains("// Own net note"), "{source}");
    assert!(source.contains("// own note"), "{source}");
    assert!(!source.contains("Speed"), "{source}");
    assert!(!source.contains("Torque"), "{source}");
    assert!(!source.contains("Done"), "{source}");
    assert!(!source.contains("how fast"), "{source}");
    assert!(!source.contains("first note"), "{source}");
    assert!(!source.contains("TITLE =Title"), "{source}");
    assert!(!source.contains("TITLE =Net title"), "{source}");
    assert_eq!(doc["names"], 0, "{}", ran.out);
    assert_eq!(doc["comments"], 0, "{}", ran.out);
    assert_eq!(doc["titles"], 0, "{}", ran.out);
}
