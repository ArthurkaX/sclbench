//! `inspect` shows every reader's diagnostics alike: on stderr one line each,
//! `FILE:LINE: MESSAGE (STAGE KIND[, column C][; BLOCK from line L])`; in
//! JSON the same facts as fields; exit code 2 with any.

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
            "2: expected exactly four quoted comma-separated fields (symbols malformed_sdf_row, column 4)",
            "symbols",
            "malformed_sdf_row",
            Some(4),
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
