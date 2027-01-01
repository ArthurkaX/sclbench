//! `inspect` shows every reader's diagnostics alike: on stderr one line each,
//! `FILE:LINE: MESSAGE (STAGE KIND[, column C][; BLOCK from line L])`; in
//! JSON the same facts as fields; exit code 2 with any. Below it,
//! `project failsafe`: the list and the printable page, on invented blocks.

mod common;

use common::{Blk, CODE, Folder, Sub, sclbench, scratch};
use std::{fs, path::PathBuf, process::Command};

fn write(name: &str, source: &str) -> PathBuf {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&path, source).unwrap();
    path
}

/// Exit code, stdout, stderr of `inspect ARGS FILE`.
fn inspect(args: &[&str], file: &PathBuf) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_sclbench"))
        .arg("inspect")
        .args(args)
        .arg(file)
        .output()
        .unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (
        output.status.code(),
        text(&output.stdout),
        text(&output.stderr),
    )
}

const TRUNCATED: &str = "{ S7_Options }\nFUNCTION FC 5 : VOID\nBEGIN\n";
const BAD_DECLARATION: &str =
    "FUNCTION_BLOCK FB 1\nVAR\n x INT;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
const BAD_VALUE: &str =
    "DATA_BLOCK DB 2\nSTRUCT\n x : INT;\nEND_STRUCT;\nBEGIN\n x 1;\nEND_DATA_BLOCK\n";
const BAD_ROW: &str = "\"a\",\"I 0.0\",\"BOOL\",\"c\"\n\"b\";\"I 0.1\"\n";

#[test]
fn every_stage_shows_the_same_in_text_and_json() {
    // (file, source, --decl, the text line after `FILE:`, stage, kind, column, block)
    type Case<'a> = (
        &'a str,
        &'a str,
        bool,
        &'a str,
        &'a str,
        &'a str,
        Option<u64>,
        Option<(&'a str, &'a str, u64)>,
    );
    let cases: &[Case] = &[
        (
            "diag-truncated.awl",
            TRUNCATED,
            false,
            "4: block has no matching END_ terminator (split truncated_block; FUNCTION FC 5 from line 2)",
            "split",
            "truncated_block",
            None,
            Some(("FUNCTION", "FC 5", 2)),
        ),
        (
            "diag-truncated-decl.awl",
            TRUNCATED,
            true,
            "4: block has no matching END_ terminator (split truncated_block; FUNCTION FC 5 from line 2)",
            "split",
            "truncated_block",
            None,
            Some(("FUNCTION", "FC 5", 2)),
        ),
        (
            "diag-declaration.awl",
            BAD_DECLARATION,
            true,
            "3: unrecognized declaration syntax (declarations unsupported_declaration, column 2; FUNCTION_BLOCK FB 1 from line 1)",
            "declarations",
            "unsupported_declaration",
            Some(2),
            Some(("FUNCTION_BLOCK", "FB 1", 1)),
        ),
        (
            "diag-value.awl",
            BAD_VALUE,
            true,
            "6: expected path := value; in DB actual section (values malformed_actual; DATA_BLOCK DB 2 from line 1)",
            "values",
            "malformed_actual",
            None,
            Some(("DATA_BLOCK", "DB 2", 1)),
        ),
        (
            "diag-row.sdf",
            BAD_ROW,
            false,
            "2: expected exactly four quoted comma-separated fields (symbols malformed_sdf_row)",
            "symbols",
            "malformed_sdf_row",
            None,
            None,
        ),
    ];
    for (name, source, decl, line, stage, kind, column, block) in cases {
        let file = write(name, source);
        let shown = file.display().to_string();
        let flags: &[&str] = if *decl { &["--decl"] } else { &[] };
        let (code, _, stderr) = inspect(flags, &file);
        assert_eq!(code, Some(2), "{name}");
        assert_eq!(stderr, format!("{shown}:{line}\n"), "{name}");
        let (code, stdout, stderr) = inspect(&[flags, &["--json"]].concat(), &file);
        assert_eq!((code, stderr.as_str()), (Some(2), ""), "{name}");
        let json: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        let [d] = json["diagnostics"].as_array().unwrap().as_slice() else {
            panic!("{name}: {json}");
        };
        let number: u64 = line.split(':').next().unwrap().parse().unwrap();
        assert_eq!(d["line"], number, "{name}");
        assert_eq!(
            (d["stage"].as_str(), d["kind"].as_str()),
            (Some(*stage), Some(*kind)),
            "{name}"
        );
        assert_eq!(d["column"].as_u64(), *column, "{name}");
        assert_eq!(d["file"], shown.as_str(), "{name}");
        assert!(line.contains(d["message"].as_str().unwrap()), "{name}");
        match block {
            Some((kind, id, from)) => {
                assert_eq!(
                    d["unit"],
                    serde_json::json!({"kind": kind, "id": id, "line": from}),
                    "{name}"
                )
            }
            None => assert!(d["unit"].is_null(), "{name}"),
        }
    }
}

#[test]
fn a_clean_source_has_no_diagnostics() {
    let file = write(
        "diag-clean.awl",
        "FUNCTION FC 1 : VOID\nBEGIN\nEND_FUNCTION\n",
    );
    for flags in [&["--json"][..], &["--decl", "--json"]] {
        let (code, stdout, stderr) = inspect(flags, &file);
        assert_eq!((code, stderr.as_str()), (Some(0), ""));
        let json: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(json["diagnostics"], serde_json::json!([]));
    }
}

fn json(args: &[&str]) -> serde_json::Value {
    let mut all = args.to_vec();
    all.push("--json");
    let ran = sclbench(&all);
    assert_eq!(ran.code, 0, "{all:?}: {}{}", ran.out, ran.err);
    serde_json::from_str(&ran.out).unwrap()
}

fn title_ssbpart(title: &str) -> Vec<u8> {
    let title = title.as_bytes();
    let comment_at = 4 + title.len();
    let mut bytes = vec![3, comment_at as u8, (comment_at >> 8) as u8];
    bytes.extend_from_slice(title);
    bytes.push(0);
    bytes.push(0);
    bytes
}

fn failsafe_project(root: &std::path::Path) {
    let int_iface: &[u8] = &[5, 0, 0, 5, 0, 0, 0, 0x11, 4, 1, 5, 4];
    let db_text = "DATA_BLOCK DB 2\nTITLE =\nVERSION : 0.1\nSTRUCT\n   Run : INT := 1;\nEND_STRUCT ;\nBEGIN\n   Run := 1;\nEND_DATA_BLOCK\n";
    let user_fb = Blk {
        typ: 14,
        number: 1,
        subs: vec![
            {
                let mut s = Sub::new(14, &[0x65, 0x00], common::IFACE)
                    .with_attributes(0)
                    .with_extra(&[0x01, 0x00, 0x01, 0x00]);
                s.language = 33;
                s
            },
            {
                let mut s = Sub::new(18, &[], &title_ssbpart("<user&title>"));
                s.language = 33;
                s
            },
        ],
    };
    let user_db = Blk {
        typ: 10,
        number: 2,
        subs: vec![
            {
                let mut s = Sub::new(10, &[0, 0], int_iface);
                s.language = 34;
                s
            },
            {
                let mut s = Sub::new(1, db_text.as_bytes(), &[]);
                s.language = 34;
                s
            },
        ],
    };
    let library = Blk {
        typ: 14,
        number: 3,
        subs: vec![
            {
                let mut s = Sub::new(14, &[0x65, 0x00], common::IFACE).with_author("DSAFETY1");
                s.language = 31;
                s = s
                    .with_name("<name&lib>")
                    .with_family("F_LIB")
                    .with_version("1.2");
                s
            },
            Sub::new(18, &[], &title_ssbpart("<lib&title>")),
        ],
    };
    let generated = Blk {
        typ: 10,
        number: 4,
        subs: vec![
            {
                let mut s = Sub::new(10, &[0, 0], int_iface).with_author("FALG0001");
                s.language = 34;
                s
            },
            {
                let mut s = Sub::new(1, db_text.as_bytes(), &[]);
                s.language = 34;
                s
            },
        ],
    };
    let unknown = Blk {
        typ: 14,
        number: 5,
        subs: vec![{
            let mut s = Sub::new(14, &[0x65, 0x00], common::IFACE).with_author("OTHER");
            s.language = 33;
            s
        }],
    };
    let protected = Blk {
        typ: 14,
        number: 6,
        subs: vec![{
            let mut s = Sub::new(14, &[0x65, 0x00], common::IFACE)
                .with_attributes(0x40)
                .with_password(3);
            s.language = 33;
            s
        }],
    };
    let authored_user = Blk {
        typ: 14,
        number: 7,
        subs: vec![{
            let mut s = Sub::new(14, &[0x65, 0x00], common::IFACE).with_author("SMITH");
            s.language = 33;
            s
        }],
    };
    let siemens_unknown = Blk {
        typ: 14,
        number: 8,
        subs: vec![{
            let mut s = Sub::new(14, &[0x65, 0x00], common::IFACE).with_author("SIEMENS");
            s.language = 33;
            s
        }],
    };
    let attribute_only = Blk {
        typ: 14,
        number: 9,
        subs: vec![{
            let mut s = Sub::new(14, &[0x65, 0x00], common::IFACE).with_attributes(0x40);
            s.language = 33;
            s
        }],
    };
    common::write_project(
        root,
        &[Folder {
            id: 1,
            blocks: vec![
                user_fb,
                user_db,
                library,
                generated,
                unknown,
                protected,
                authored_user,
                siemens_unknown,
                attribute_only,
            ],
        }],
    );
}

#[test]
fn failsafe_groups_unknown_protected_and_html_escaping() {
    let dir = scratch("failsafe-groups");
    let root = dir.join("plant");
    failsafe_project(&root);
    let p = root.to_str().unwrap();

    let answer = json(&["project", "failsafe", p]);
    assert_eq!(answer["total"], 9);
    assert_eq!(answer["counts"]["user_logic"], 3);
    assert_eq!(answer["counts"]["user_f_db"], 1);
    assert_eq!(answer["counts"]["siemens_library"], 1);
    assert_eq!(answer["counts"]["generated"], 1);
    assert_eq!(answer["counts"]["unknown"], 3);
    let by = |block: &str| {
        answer["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["block"] == block)
            .unwrap()
    };
    assert_eq!(by("FB1")["group"], "user_logic");
    assert_eq!(by("DB2")["group"], "user_f_db");
    assert_eq!(by("FB3")["group"], "siemens_library");
    assert_eq!(by("DB4")["group"], "generated");
    assert_eq!(by("FB5")["group"], "unknown");
    assert_eq!(by("FB6")["protected"], true);
    assert_eq!(by("FB6")["attribute_0x40"], true);
    assert!(
        by("FB6")["status"]
            .as_str()
            .unwrap()
            .contains("KNOW_HOW_PROTECT")
    );
    assert_eq!(by("FB9")["protected"], false);
    assert_eq!(by("FB9")["attribute_0x40"], true);
    assert!(by("FB9")["status"].is_null(), "{answer}");
    assert_eq!(by("FB8")["siemens_author"], true);
    assert_eq!(by("FB7")["group"], "unknown");

    let text = sclbench(&["project", "failsafe", p]);
    assert_eq!(text.code, 0, "{}{}", text.out, text.err);
    assert!(text.out.contains("failsafe blocks: 9"), "{}", text.out);
    assert!(text.out.contains("user logic: 3"), "{}", text.out);
    assert!(text.out.contains("origin not known: 3"), "{}", text.out);
    assert!(
        text.out.contains("unknown instructions: 0 in 9 blocks"),
        "{}",
        text.out
    );
    assert!(
        text.out.contains(
            "the protection attribute is set on 2 of 9 blocks; the safety compiler sets it too"
        ),
        "{}",
        text.out
    );
    assert!(text.out.contains("FB5\torigin not known"), "{}", text.out);
    assert!(text.out.contains("FB7\torigin not known"), "{}", text.out);
    assert!(
        text.out.find("FB7\torigin not known").unwrap() < text.out.find("FB1\tuser logic").unwrap(),
        "{}",
        text.out
    );
    assert!(text.out.contains("KNOW_HOW_PROTECT"), "{}", text.out);
    let all = sclbench(&["project", "failsafe", p, "--all"]);
    assert!(all.out.contains("FB3\tSiemens library"), "{}", all.out);
    assert!(
        all.out.contains("DB4\tmade by the safety compiler"),
        "{}",
        all.out
    );

    let page = dir.join("page.html");
    let html = sclbench(&["project", "failsafe", p, "--out", page.to_str().unwrap()]);
    assert_eq!(html.code, 0, "{}{}", html.out, html.err);
    let body = fs::read_to_string(&page).unwrap();
    assert!(body.contains("NOT VERIFIED - NOT SAFETY SOURCE"));
    // The report style limits a code box to a screen height; on paper that would cut the logic off.
    assert!(body.contains("max-height: none; overflow: visible"));
    assert!(body.contains("&lt;user&amp;title&gt;"), "{body}");
    assert!(body.contains("&lt;name&amp;lib&gt;"), "{body}");
    assert!(body.contains("&lt;lib&amp;title&gt;"), "{body}");
    assert!(!body.contains("<user&title>"), "{body}");
    assert!(!body.contains("<lib&title>"), "{body}");
    assert!(body.contains("KNOW_HOW_PROTECT"), "{body}");
    assert!(body.contains("id=\"block-FB7\""), "{body}");
    assert!(body.contains("id=\"block-FB5\""), "{body}");
    assert!(
        body.contains("No decoded code shown: this block has a Siemens author."),
        "{body}"
    );
    assert!(!body.contains("id=\"block-FB3\""), "{body}");
    assert!(
        body.contains(
            "the protection attribute is set on 2 of 9 blocks; the safety compiler sets it too"
        ),
        "{body}"
    );
    assert!(
        body.contains("unknown instructions: 0 in 9 blocks"),
        "{body}"
    );
    assert!(body.contains("type=\"checkbox\""), "{body}");
    assert!(
        body.contains("F-CPU and F-I/O types and firmware"),
        "{body}"
    );

    let refused = sclbench(&["project", "failsafe", p, "--out", page.to_str().unwrap()]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("already exists"), "{}", refused.err);
}

#[test]
fn failsafe_without_blocks_prints_one_line() {
    let dir = scratch("failsafe-none");
    let root = dir.join("plant");
    common::write_project(
        &root,
        &[Folder {
            id: 1,
            blocks: vec![Blk::fc(7, CODE, &[])],
        }],
    );
    let p = root.to_str().unwrap();
    let ran = sclbench(&["project", "failsafe", p]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    assert_eq!(ran.out.lines().collect::<Vec<_>>(), ["no failsafe blocks"]);
    let page = dir.join("none.html");
    let out = sclbench(&["project", "failsafe", p, "--out", page.to_str().unwrap()]);
    assert_eq!(out.code, 0, "{}{}", out.out, out.err);
    assert!(!page.exists());
    assert!(
        out.out.contains("no failsafe blocks; no HTML file written"),
        "{}",
        out.out
    );
}

#[test]
fn failsafe_two_folder_same_fb_number_is_refused_and_folder_picks_one() {
    let dir = scratch("failsafe-folders");
    let root = dir.join("plant");
    let fb = |number: u32, title: &str| Blk {
        typ: 14,
        number,
        subs: vec![
            {
                let mut s = Sub::new(14, &[0x65, 0x00], common::IFACE).with_attributes(0);
                s.language = 33;
                s
            },
            {
                let mut s = Sub::new(18, &[], &title_ssbpart(title));
                s.language = 33;
                s
            },
        ],
    };
    common::write_project(
        &root,
        &[
            Folder {
                id: 1,
                blocks: vec![fb(1, "first")],
            },
            Folder {
                id: 2,
                blocks: vec![fb(1, "second")],
            },
        ],
    );
    let p = root.to_str().unwrap();
    let refused = sclbench(&["project", "failsafe", p]);
    assert_eq!(refused.code, 1, "{}{}", refused.out, refused.err);
    assert!(refused.err.contains("--folder"), "{}", refused.err);
    assert!(refused.err.contains("00000001"), "{}", refused.err);
    assert!(refused.err.contains("00000002"), "{}", refused.err);
    let one = json(&["project", "failsafe", p, "--folder", "00000001"]);
    assert_eq!(one["total"], 1, "{one}");
    assert_eq!(one["blocks"][0]["block"], "FB1", "{one}");
    assert_eq!(one["blocks"][0]["title"], "first", "{one}");
    let two = json(&["project", "failsafe", p, "--folder", "00000002"]);
    assert_eq!(two["total"], 1, "{two}");
    assert_eq!(two["blocks"][0]["title"], "second", "{two}");
}

#[test]
fn failsafe_unknown_instruction_is_counted_from_decode_not_text() {
    let dir = scratch("failsafe-unknown-instr");
    let root = dir.join("plant");
    let fb = Blk {
        typ: 14,
        number: 1,
        subs: vec![
            {
                let mut s =
                    Sub::new(14, &[0x00, 0x1c, 0x00, 0x01], common::IFACE).with_attributes(0);
                s.language = 33;
                s
            },
            {
                let mut s = Sub::new(18, &[], &title_ssbpart("Unknown{only in title}"));
                s.language = 33;
                s
            },
        ],
    };
    common::write_project(
        &root,
        &[Folder {
            id: 1,
            blocks: vec![fb],
        }],
    );
    let p = root.to_str().unwrap();
    let answer = json(&["project", "failsafe", p]);
    assert_eq!(answer["total"], 1, "{answer}");
    assert_eq!(answer["blocks"][0]["unknown_instructions"], 1, "{answer}");
    let text = sclbench(&["project", "failsafe", p]);
    assert_eq!(text.code, 0, "{}{}", text.out, text.err);
    assert!(
        text.out.contains("unknown instructions: 1 in 1 blocks"),
        "{}",
        text.out
    );
    assert!(text.out.contains("unknown_instructions=1"), "{}", text.out);
    let page = dir.join("page.html");
    let html = sclbench(&["project", "failsafe", p, "--out", page.to_str().unwrap()]);
    assert_eq!(html.code, 0, "{}{}", html.out, html.err);
    let body = fs::read_to_string(&page).unwrap();
    assert!(
        body.contains("unknown instructions: 1 in 1 blocks"),
        "{body}"
    );
    assert!(body.contains("unknown instructions: 1"), "{body}");
}
