//! `sclbench io` on a synthetic oracle project (`$HOME/Scratch/sclbench/oracle/awlp1`:
//! two FCs, a symbol table naming I 0.0 to I 0.7 and no code using them). The
//! test passes without the project, as the repository does not hold it.

mod common;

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

fn run(args: &[&Path]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_sclbench"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
    )
}

fn json(args: &[&str]) -> serde_json::Value {
    let paths: Vec<&Path> = args.iter().map(Path::new).collect();
    let (code, text) = run(&paths);
    assert_eq!(code, 0, "{args:?}: {text}");
    serde_json::from_str(&text).unwrap()
}

const LIST: &str = "Address;Tag;Comment
E 0.0;Start;Start button
I 0.4;Sensor_a;Sensor A
%I0.5;\u{41d}\u{430}\u{441}\u{43e}\u{441}_1;kept as a request
I 0.6;DA.N01-S1 RQ;a plant tag, quoted in the sources
IB 3;ByteIn;
A 9.1;Lamp;Lamp
I 0.4;Other;second row for the address
Foo;x;y
FC 10;Block;a block
";

#[test]
fn a_list_is_proposed_checked_and_counted() {
    let Some(orig) = oracle_project() else { return };
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("io-awlp1");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let (project, list) = (dir.join("plant.sclb"), dir.join("io.csv"));
    fs::write(&list, LIST).unwrap();
    let (code, _) = run(&[Path::new("import"), Path::new("--step7"), &orig, &project]);
    assert_eq!(code, 0);
    let p = project.to_str().unwrap();
    let l = list.to_str().unwrap();

    let counts = |report: &serde_json::Value| {
        [
            "proposed",
            "already",
            "name_needed",
            "conflicts",
            "duplicates",
            "skipped",
        ]
        .map(|k| report["counts"][k].as_u64().unwrap())
    };
    // (proposed, already, name needed, conflicts, duplicates, skipped)
    let dry = json(&["io", "import", p, l, "--dry-run", "--json"]);
    assert_eq!(counts(&dry), [4, 0, 1, 1, 1, 1]);
    assert_eq!(dry["blocks_left_out"], 1);
    // the dry run left the project alone
    let (code, _) = run(&[Path::new("io"), Path::new("check"), &project]);
    assert_eq!(code, 1);

    let report = json(&["io", "import", p, l, "--json"]);
    assert_eq!(counts(&report), [4, 0, 1, 1, 1, 1]);
    let again = json(&["io", "import", p, l, "--json"]);
    assert_eq!(counts(&again), [0, 4, 1, 1, 1, 1]);

    // the rows are proposals of the list, with its file and row as the why
    let names = json(&["names", p, "--block", "SYMBOLS", "--json"]);
    let names = names.as_array().unwrap();
    assert_eq!(names.len(), 4);
    assert!(
        names
            .iter()
            .all(|n| n["source"] == "io-truth" && n["status"] == "proposed")
    );
    let lamp = names.iter().find(|n| n["name"] == "Lamp").unwrap();
    assert_eq!(lamp["var"], "Q 9.1");
    assert_eq!(lamp["why"], "IO list io.csv:7: Lamp | Lamp");

    // no code uses any of the six addresses
    let check = json(&["io", "check", p, "--json"]);
    assert_eq!(check["entries"], 6);
    assert_eq!(check["code_only"].as_array().unwrap().len(), 0);
    assert_eq!(check["list_only"].as_array().unwrap().len(), 6);
    let (_, status) = run(&[Path::new("status"), &project]);
    let line = status.lines().find(|l| l.starts_with("io\t")).unwrap();
    assert!(
        line.contains("6 entries in 1 lists") && line.contains("proposed 4"),
        "{line}"
    );

    // a list read again with a type column: the type replaces the list's
    // own proposal of the same tag, and a third reading is the same
    let typed = dir.join("typed.csv");
    fs::write(
        &typed,
        "Address;Tag;Comment;Type\nIB 3;ByteIn;;CHAR\nA 9.1;Lamp;Lamp;BOOL\n",
    )
    .unwrap();
    let t = typed.to_str().unwrap();
    let report = json(&["io", "import", p, t, "--json"]);
    assert_eq!(counts(&report), [1, 1, 0, 0, 0, 0]);
    let report = json(&["io", "import", p, t, "--json"]);
    assert_eq!(counts(&report), [0, 2, 0, 0, 0, 0]);
    let names = json(&["names", p, "--block", "SYMBOLS", "--json"]);
    let byte_in: Vec<_> = names
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["name"] == "ByteIn" && n["status"] == "proposed")
        .collect();
    assert_eq!(byte_in.len(), 1, "{byte_in:?}");
    assert_eq!(byte_in[0]["type"], "CHAR", "{byte_in:?}");
    assert_eq!(byte_in[0]["replaces"].as_array().unwrap().len(), 1);
}

/// The template of a project whose code reads and writes IO, filled in and
/// imported back: the rows come from the code, and `io import` proposes
/// the two the user filled and none of the ones left empty.
#[test]
fn a_template_is_written_from_the_code_and_reads_back() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("io-template");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let step7 = dir.join("plant");
    common::project(&step7);
    let project = dir.join("plant.sclb");
    let (code, text) = run(&[Path::new("import"), Path::new("--step7"), &step7, &project]);
    assert_eq!(code, 0, "{text}");

    let out = dir.join("io.csv");
    let (code, text) = run(&[Path::new("io"), Path::new("template"), &project, &out]);
    assert_eq!(code, 0, "{text}");
    let bytes = fs::read(&out).unwrap();
    assert!(bytes.starts_with(b"\xef\xbb\xbf"), "no BOM");
    let text = String::from_utf8(bytes[3..].to_vec()).unwrap();
    assert!(text.ends_with("\r\n"), "{text:?}");
    assert!(
        !text.replace("\r\n", "").contains('\n'),
        "a bare LF: {text:?}"
    );
    let mut lines: Vec<String> = text
        .split("\r\n")
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    let header = lines.remove(0);
    assert_eq!(
        header,
        "Address;Tag;Description;Type;Symbol now;Comment now;Used in"
    );
    let addresses = lines
        .iter()
        .map(|l| l.split(';').next().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(addresses, ["I 0.0", "I 0.1", "IB 1", "QW 4", "PQW 300"]);
    assert_eq!(lines[0], "I 0.0;;;bit;;;FC7");
    assert_eq!(lines[3], "QW 4;;;word;;;FC7");

    // the file it wrote is refused a second time, --force writes over it
    let (code, _) = run(&[Path::new("io"), Path::new("template"), &project, &out]);
    assert_eq!(code, 1);
    let (code, _) = run(&[
        Path::new("io"),
        Path::new("template"),
        &project,
        &out,
        Path::new("--force"),
    ]);
    assert_eq!(code, 0);

    // the user fills two rows and leaves the others as they are
    let filled = std::iter::once(&header)
        .chain(lines.iter())
        .map(|line| {
            let mut fields = line.split(';').map(str::to_owned).collect::<Vec<_>>();
            match fields[0].as_str() {
                "I 0.0" => {
                    fields[1] = "Start".into();
                    fields[2] = "start button".into();
                }
                "PQW 300" => {
                    fields[1] = "Output".into();
                    fields[2] = "measured value".into();
                }
                _ => {}
            }
            fields.join(";")
        })
        .collect::<Vec<_>>()
        .join("\r\n");
    let list = dir.join("filled.csv");
    fs::write(&list, format!("\u{feff}{filled}\r\n")).unwrap();
    let p = project.to_str().unwrap();
    let l = list.to_str().unwrap();
    let report = json(&["io", "import", p, l, "--json"]);
    assert_eq!(report["counts"]["proposed"], 2, "{report}");
    assert_eq!(report["counts"]["name_needed"], 0, "{report}");
    assert_eq!(report["counts"]["blank"], 3, "{report}");
    assert_eq!(report["counts"]["skipped"], 0, "{report}");
    assert_eq!(report["columns"], "address=1,name=2,comment=3,type=4");

    let names = json(&["names", p, "--block", "SYMBOLS", "--json"]);
    let got = names
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n["var"].as_str().unwrap(), n["name"].as_str().unwrap()))
        .collect::<Vec<_>>();
    assert_eq!(got, [("I 0.0", "Start"), ("PQW 300", "Output")]);
}
