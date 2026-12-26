//! `compare` says `equal` only when both layouts are complete: a unit whose
//! declarations do not parse, or that needs a UDT neither export defines,
//! or whose UDTs contain themselves, is `not_comparable`.

use std::{fs, path::PathBuf, process::Command};

fn write(name: &str, source: &str) -> PathBuf {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&path, source).unwrap();
    path
}

fn compare(upload: &str, offline: &str, name: &str) -> serde_json::Value {
    let a = write(&format!("{name}-upload.awl"), upload);
    let b = write(&format!("{name}-offline.awl"), offline);
    let output = Command::new(env!("CARGO_BIN_EXE_sclbench"))
        .args(["compare", "--json"])
        .args([&a, &b])
        .output()
        .unwrap();
    assert!(output.status.success(), "{name}: {}", output.status);
    serde_json::from_slice(&output.stdout).unwrap()
}

const FC: &str = "FUNCTION FC 1 : VOID\nVAR_INPUT\n{}\nEND_VAR\nBEGIN\nEND_FUNCTION\n";

fn fc(decl: &str) -> String {
    FC.replace("{}", decl)
}

#[test]
fn incomplete_layouts_are_not_comparable() {
    let cycle = "TYPE UDT 1\nSTRUCT\n next : UDT 2;\nEND_STRUCT\nEND_TYPE\n\
                 TYPE UDT 2\nSTRUCT\n back : UDT 1;\nEND_STRUCT\nEND_TYPE\n";
    let cases = [
        (
            "garbage",
            fc(" garbage"),
            fc(" garbage"),
            "declaration diagnostics",
        ),
        (
            "missing",
            fc(" a : UDT 99;"),
            fc(" b : UDT 99;"),
            "UDT 99 missing",
        ),
        (
            "cycle",
            format!("{cycle}{}", fc(" a : UDT 1;")),
            format!("{cycle}{}", fc(" a : UDT 1;")),
            "UDT cycle UDT 1 -> UDT 2 -> UDT 1",
        ),
        (
            "broken-udt",
            format!(
                "TYPE UDT 5\nSTRUCT\n garbage\nEND_STRUCT\nEND_TYPE\n{}",
                fc(" a : UDT 5;")
            ),
            format!(
                "TYPE UDT 5\nSTRUCT\n garbage\nEND_STRUCT\nEND_TYPE\n{}",
                fc(" a : UDT 5;")
            ),
            "UDT 5 has declaration diagnostics",
        ),
    ];
    for (name, upload, offline, reason) in cases {
        let result = compare(&upload, &offline, name);
        let row = result["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["kind"] == "FUNCTION")
            .unwrap();
        assert_eq!(row["status"], "not_comparable", "{name}: {result}");
        let got = row["reason"].as_str().unwrap();
        assert!(got.contains(reason), "{name}: {got}");
    }
}

#[test]
fn complete_layouts_still_compare() {
    let udt = "TYPE UDT 1\nSTRUCT\n v : INT;\nEND_STRUCT\nEND_TYPE\n";
    for (name, upload, offline, status) in [
        ("same", fc(" a : UDT 1;"), fc(" b : UDT 1;"), "equal"),
        ("other", fc(" a : UDT 1;"), fc(" a : INT;"), "different"),
    ] {
        let result = compare(&format!("{udt}{upload}"), &format!("{udt}{offline}"), name);
        let row = result["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["kind"] == "FUNCTION")
            .unwrap();
        assert_eq!(row["status"], status, "{name}: {result}");
    }
}

/// A block cut short is refused with exit code 2, and each such
/// diagnostic is named on stderr with its file and block.
#[test]
fn a_block_cut_short_is_refused_and_named() {
    let a = write("cut-upload.awl", &fc(" a : INT;"));
    let b = write("cut-offline.awl", "FUNCTION FC 1 : VOID\nBEGIN\n");
    let output = Command::new(env!("CARGO_BIN_EXE_sclbench"))
        .args(["compare", "--json"])
        .args([&a, &b])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    let line = format!(
        "{}:3: block has no matching END_ terminator (split truncated_block; FUNCTION FC 1 from line 1)",
        b.display()
    );
    assert!(stderr.contains(&line), "{stderr}");
    assert!(
        stderr.contains("parse diagnostics in input exports"),
        "{stderr}"
    );
}
