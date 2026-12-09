//! `project verify` on a synthetic project whose oracle holds a file cut
//! short: warned of on stderr and in `oracle_diagnostics`, the block
//! compared as it stands.

mod common;

use common::{Blk, CODE, Folder, sclbench, scratch, write_project};
use serde_json::{Value, json};
use std::{fs, path::Path};

/// FC7 of the first 16 bytes of `common::CODE` and `BE`, as STEP 7 writes it, without its `END_FUNCTION`.
const CUT: &str = "FUNCTION FC 7 : VOID\r\nTITLE =\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n      A     I      0.0; \r\n      A     I      0.1; \r\n      L     QW     4; \r\n      L     IB     1; \r\n      T     PQW   300; \r\n";

fn verify(root: &Path, oracle: &Path, flags: &[&str]) -> common::Ran {
    let mut args = vec![
        "project",
        "verify",
        root.to_str().unwrap(),
        "--folder",
        "00000001",
        "--oracle",
        oracle.to_str().unwrap(),
    ];
    args.extend(flags);
    sclbench(&args)
}

#[test]
fn a_file_of_the_oracle_cut_short_is_warned_of_and_compared() {
    let dir = scratch("verify-oracle-diagnostics");
    let (root, oracle) = (dir.join("project"), dir.join("oracle"));
    let code = [&CODE[..16], &[0x65, 0x00]].concat();
    let blocks = vec![Blk::fc(7, &code, &[])];
    write_project(&root, &[Folder { id: 1, blocks }]);
    fs::create_dir_all(&oracle).unwrap();
    let file = oracle.join("FC7.awl");
    // (the oracle's FC7, whether it is warned of)
    let cases = [
        (CUT.to_owned(), true),
        (format!("{CUT}END_FUNCTION\r\n"), false),
    ];
    for (source, warned) in cases {
        fs::write(&file, &source).unwrap();
        let shown = file.display().to_string();
        let line = source.lines().count() + usize::from(warned);
        let warning = format!(
            "{shown}:{line}: block has no matching END_ terminator (split truncated_block; FUNCTION FC 7 from line 1)\n"
        );

        let text = verify(&root, &oracle, &[]);
        assert_eq!(text.code, 0, "{}{}", text.out, text.err);
        assert_eq!(text.err, if warned { warning.as_str() } else { "" });
        assert!(text.out.contains("equal: 1 of 1 compared"), "{}", text.out);

        let run = verify(&root, &oracle, &["--json"]);
        assert_eq!(run.code, 0, "{}{}", run.out, run.err);
        let report: Value = serde_json::from_str(&run.out).unwrap();
        let expected = match warned {
            true => json!([{
                "kind": "truncated_block",
                "line": line,
                "message": "block has no matching END_ terminator",
                "stage": "split",
                "column": null,
                "unit": {"kind": "FUNCTION", "id": "FC 7", "line": 1},
                "file": shown,
            }]),
            false => json!([]),
        };
        assert_eq!(report["oracle_diagnostics"], expected, "{}", run.out);
    }
}
