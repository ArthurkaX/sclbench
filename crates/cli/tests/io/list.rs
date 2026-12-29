//! `sclbench io` on a synthetic project: two FCs, a symbol table that names
//! one input and no code using any address of the list.

#[path = "../common/mod.rs"]
mod common;

use std::{fs, path::Path, process::Command};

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

const LIST: &str = "Address;Tag;Type;Description;Device;Sheet
E 0.0;Start;BOOL;Start button;;
I 0.4;Sensor_a;BOOL;Sensor A;;
%I0.5;\u{41d}\u{430}\u{441}\u{43e}\u{441}_1;BOOL;kept as a request;;
I 0.6;DA.N01-S1 RQ;BOOL;a plant tag, quoted in the sources;;
IB 3;ByteIn;BYTE;;
A 9.1;Lamp;BOOL;Lamp;-B12;7
";

#[test]
fn a_list_is_proposed_checked_and_counted() {
    let dir = common::scratch("io-list");
    let orig = dir.join("plant");
    common::named_project(&orig);
    // I 0.6 is named already: the list's other name for it is a conflict
    common::write_symbols(&orig, &[("Existing", "I 0.6")]);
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
    assert_eq!(counts(&dry), [4, 0, 1, 1, 0, 0]);
    assert_eq!(dry["blocks_left_out"], 0);
    // the dry run left the project alone
    let (code, _) = run(&[Path::new("io"), Path::new("check"), &project]);
    assert_eq!(code, 1);

    let report = json(&["io", "import", p, l, "--json"]);
    assert_eq!(counts(&report), [4, 0, 1, 1, 0, 0]);
    let again = json(&["io", "import", p, l, "--json"]);
    assert_eq!(counts(&again), [0, 4, 1, 1, 0, 0]);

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
    assert_eq!(
        lamp["why"],
        "IO list io.csv:7: Lamp | Lamp; device \"-B12\"; sheet \"7\""
    );
    // Device and Sheet are quoted in context's proposal reason too
    let context = common::sclbench(&["context", p, "SYMBOLS", "Q9.1", "--proposed"]);
    assert_eq!(context.code, 0, "{}{}", context.out, context.err);
    assert!(
        context.out.contains("device \"-B12\"") && context.out.contains("sheet \"7\""),
        "{}",
        context.out
    );

    // no code uses any of the six addresses
    let check = json(&["io", "check", p, "--json"]);
    assert_eq!(check["entries"], 6);
    assert_eq!(check["code_only"].as_array().unwrap().len(), 0);
    assert_eq!(check["list_only"].as_array().unwrap().len(), 6);
    let lamp_entry = check["list_only"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["tag"] == "Lamp")
        .unwrap();
    assert_eq!(lamp_entry["device"], "-B12", "{lamp_entry}");
    assert_eq!(lamp_entry["sheet"], "7", "{lamp_entry}");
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
        "Address;Tag;Type;Description;Device;Sheet\nIB 3;ByteIn;CHAR;;;\nA 9.1;Lamp;BOOL;Lamp;;\n",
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
    let dir = common::scratch("io-template");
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
        "Address;Tag;Type;Description;Device;Sheet;Symbol now;Comment now;Used in"
    );
    let addresses = lines
        .iter()
        .map(|l| l.split(';').next().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(addresses, ["I 0.0", "I 0.1", "IB 1", "QW 4", "PQW 300"]);
    assert_eq!(lines[0], "I 0.0;;BOOL;;;;;;FC7");
    assert_eq!(lines[3], "QW 4;;WORD;;;;;;FC7");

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
                    fields[3] = "start button".into();
                }
                "PQW 300" => {
                    fields[1] = "Output".into();
                    fields[3] = "measured value".into();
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
    assert_eq!(
        report["columns"],
        "Address;Tag;Type;Description;Device;Sheet;Symbol now;Comment now;Used in"
    );

    let names = json(&["names", p, "--block", "SYMBOLS", "--json"]);
    let got = names
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n["var"].as_str().unwrap(), n["name"].as_str().unwrap()))
        .collect::<Vec<_>>();
    assert_eq!(got, [("I 0.0", "Start"), ("PQW 300", "Output")]);
}

/// A file that does not follow the strict header is refused with every error
/// listed (JSON: `{row, column, reason}`), and nothing is stored; a header
/// with no rows is an error rather than a silent 0-row import.
#[test]
fn a_refused_list_lists_all_errors_and_writes_nothing() {
    let dir = common::scratch("io-refused");
    let orig = dir.join("plant");
    common::named_project(&orig);
    let (project, list) = (dir.join("plant.sclb"), dir.join("bad.csv"));
    let (code, _) = run(&[Path::new("import"), Path::new("--step7"), &orig, &project]);
    assert_eq!(code, 0);
    fs::write(
        &list,
        "Address;Tag;Type;Description;Device;Sheet\n\
         I 0.0;Start;BOOL;start;;\n\
         I 0.0;Again;BOOL;duplicate;;\n\
         IW 0;Bad;REAL;wrong width;;\n\
         I 0.1;;BOOL;;-B12;7\n\
         Foo;Bad;BOOL;bad;;\n",
    )
    .unwrap();
    let p = project.to_str().unwrap();
    let l = list.to_str().unwrap();
    let refused = common::sclbench(&["io", "import", p, l, "--dry-run"]);
    assert_eq!(refused.code, 1, "{}{}", refused.out, refused.err);
    for row in [3, 4, 5, 6] {
        assert!(
            refused.err.contains(&format!("row {row}:")),
            "{}",
            refused.err
        );
    }
    assert!(refused.err.contains("listed twice"), "{}", refused.err);
    assert!(
        refused.err.contains("without a Tag or Description"),
        "{}",
        refused.err
    );
    let json_run = common::sclbench(&["io", "import", p, l, "--json"]);
    assert_eq!(json_run.code, 1, "{}{}", json_run.out, json_run.err);
    let errors: serde_json::Value =
        serde_json::from_str(&json_run.out).unwrap_or_else(|e| panic!("{e}: {}", json_run.out));
    let errors = errors.as_array().unwrap();
    assert_eq!(errors.len(), 4, "{errors:?}");
    for error in errors {
        assert!(error["row"].is_number(), "{error}");
        assert!(error["column"].is_string(), "{error}");
        assert!(error["reason"].is_string(), "{error}");
    }
    // a bad header shows the expected header and first differing column
    fs::write(&list, "Address;Tag;Comment\nI 0.0;Start;start\n").unwrap();
    let bad = common::sclbench(&["io", "import", p, l, "--dry-run"]);
    assert_eq!(bad.code, 1, "{}{}", bad.out, bad.err);
    assert!(
        bad.err
            .contains("Address ; Tag ; Type ; Description ; Device ; Sheet")
            && bad.err.contains("column 3")
            && bad.err.contains("\"Comment\""),
        "{}",
        bad.err
    );
    // header only: no IO rows read
    fs::write(&list, "Address;Tag;Type;Description;Device;Sheet\n").unwrap();
    let empty = common::sclbench(&["io", "import", p, l, "--dry-run"]);
    assert_eq!(empty.code, 1, "{}{}", empty.out, empty.err);
    assert!(empty.err.contains("no IO rows read"), "{}", empty.err);
    // nothing was stored: the project has no IO list
    let (code, _) = run(&[Path::new("io"), Path::new("check"), &project]);
    assert_eq!(code, 1);
}

/// Status names the IO lists it holds, once each, and leaves the empty block
/// folders out of the IO summaries.
#[test]
fn status_names_io_lists_and_skips_empty_programs() {
    let dir = common::scratch("status-io-lists");
    let orig = dir.join("plant");
    common::write_project(
        &orig,
        &[
            common::Folder {
                id: 1,
                blocks: vec![common::Blk::fc(7, common::CODE, &[])],
            },
            common::Folder {
                id: 2,
                blocks: Vec::new(),
            },
        ],
    );
    let (project, first, second) = (
        dir.join("plant.sclb"),
        dir.join("first.csv"),
        dir.join("second.csv"),
    );
    let (code, _) = run(&[Path::new("import"), Path::new("--step7"), &orig, &project]);
    assert_eq!(code, 0);
    fs::write(
        &first,
        "Address;Tag;Type;Description;Device;Sheet\nE 0.0;Start;BOOL;start button;;\n",
    )
    .unwrap();
    fs::write(
        &second,
        "Address;Tag;Type;Description;Device;Sheet\nE 0.1;Stop;BOOL;stop button;;\n",
    )
    .unwrap();
    let p = project.to_str().unwrap();
    for list in [&first, &second] {
        let (code, text) = run(&[
            Path::new("io"),
            Path::new("import"),
            &project,
            list,
            Path::new("--folder"),
            Path::new("1"),
        ]);
        assert_eq!(code, 0, "{text}");
    }

    let (code, status) = run(&[Path::new("status"), &project]);
    assert_eq!(code, 0, "{status}");
    let lists: Vec<_> = status
        .lines()
        .filter(|l| l.starts_with("original\tio-list\t"))
        .collect();
    assert_eq!(lists.len(), 2, "{status}");
    assert!(
        lists.iter().any(|l| l.ends_with("\tfirst.csv")),
        "{lists:?}"
    );
    assert!(
        lists.iter().any(|l| l.ends_with("\tsecond.csv")),
        "{lists:?}"
    );
    let io: Vec<_> = status.lines().filter(|l| l.starts_with("io\t")).collect();
    assert_eq!(io.len(), 1, "{status}");
    assert!(io[0].starts_with("io\t00000001\t"), "{:?}", io[0]);

    let report = json(&["status", p, "--json"]);
    let summaries = report["io"].as_array().unwrap();
    assert_eq!(summaries.len(), 1, "{report}");
    assert_eq!(summaries[0]["program"], "00000001");
    let names: Vec<_> = report["originals"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["kind"] == "io-list")
        .filter_map(|o| o["name"].as_str())
        .collect();
    assert!(names.contains(&"first.csv"), "{names:?}");
    assert!(names.contains(&"second.csv"), "{names:?}");
}

/// A list spelling the program's addresses in the peripheral area or a
/// different width names the program's symbol and says which rule matched.
#[test]
fn a_list_matches_the_peripheral_area_and_width_splits() {
    let dir = common::scratch("io-match-rules");
    let step7 = dir.join("plant");
    common::project(&step7);
    let project = dir.join("plant.sclb");
    let (code, text) = run(&[Path::new("import"), Path::new("--step7"), &step7, &project]);
    assert_eq!(code, 0, "{text}");
    let list = dir.join("io.csv");
    fs::write(
        &list,
        "Address;Tag;Type;Description;Device;Sheet\n\
         QW 300;Out;WORD;measured value;;\n\
         QB 4;Speed;BYTE;word split;;\n\
         I 0.0;Start;BOOL;start button;;\n\
         I 0.1;Ack;BOOL;second input;;\n\
         I 1.0;ByteBit;BOOL;bit in a byte;;\n",
    )
    .unwrap();
    let p = project.to_str().unwrap();
    let l = list.to_str().unwrap();
    let report = json(&["io", "import", p, l, "--json"]);
    assert_eq!(report["counts"]["proposed"], 5, "{report}");
    assert_eq!(report["counts"]["name_needed"], 0, "{report}");
    let lines = report["lines"].as_array().unwrap();
    let line = |tag: &str| {
        lines
            .iter()
            .find(|line| line["tag"] == tag)
            .unwrap_or_else(|| panic!("{tag} in {report}"))
    };
    assert_eq!(line("Out")["matched"], "PQW 300", "{report}");
    assert_eq!(line("Out")["rule"], "peripheral", "{report}");
    // width splits keep the row's own address, so the tag stays there and
    // the program address it is covered by is only named in the report
    assert_eq!(line("Speed")["matched"], "QW 4", "{report}");
    assert_eq!(line("Speed")["rule"], "width_split", "{report}");
    assert!(
        line("Speed")["detail"]
            .as_str()
            .unwrap()
            .contains("is covered by QW 4 (width split)"),
        "{report}"
    );
    assert_eq!(line("ByteBit")["matched"], "IB 1", "{report}");
    assert_eq!(line("ByteBit")["rule"], "width_split", "{report}");
    assert!(
        line("ByteBit")["detail"]
            .as_str()
            .unwrap()
            .contains("is covered by IB 1 (width split)"),
        "{report}"
    );
    assert!(line("Start")["matched"].is_null(), "{report}");
    let names = json(&["names", p, "--block", "SYMBOLS", "--json"]);
    let got = names
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n["var"].as_str().unwrap(), n["name"].as_str().unwrap()))
        .collect::<Vec<_>>();
    assert!(
        got.contains(&("PQW 300", "Out"))
            && got.contains(&("QB 4", "Speed"))
            && got.contains(&("I 0.0", "Start"))
            && got.contains(&("I 0.1", "Ack"))
            && got.contains(&("I 1.0", "ByteBit")),
        "{got:?}"
    );
    assert!(
        !got.contains(&("QW 4", "Speed")) && !got.contains(&("IB 1", "ByteBit")),
        "{got:?}"
    );
    // the list covers every address in the code: nothing is unmatched
    let check = json(&["io", "check", p, "--json"]);
    assert_eq!(check["code_only"].as_array().unwrap().len(), 0, "{check}");
    assert_eq!(check["list_only"].as_array().unwrap().len(), 0, "{check}");
    assert_eq!(check["rule_counts"]["peripheral"], 1, "{check}");
    assert_eq!(check["rule_counts"]["width_split"], 2, "{check}");
    assert_eq!(check["rule_counts"]["exact"], 2, "{check}");
}

/// A width split never moves a tag to another width: a bit's tag stays on
/// its bit (not on the word that covers it), a dword's tag stays on the
/// dword (not on a byte inside it), and all the program addresses it covers
/// or is covered by are listed.
#[test]
fn a_width_split_keeps_the_rows_own_address() {
    let dir = common::scratch("io-width-keeps-row");
    let orig = dir.join("plant");
    common::named_project(&orig);
    common::write_symbols(
        &orig,
        &[
            ("WordIn", "IW 120"),
            ("ByteMid", "IB 201"),
            ("FirstWord", "IW 300"),
            ("SecondWord", "IW 302"),
        ],
    );
    let (project, list) = (dir.join("plant.sclb"), dir.join("io.csv"));
    fs::write(
        &list,
        "Address;Tag;Type;Description;Device;Sheet\n\
         I 120.0;Pump_on;BOOL;bit covered by a word;;\n\
         I 120.1;Pump_off;BOOL;another bit of the same word;;\n\
         ID 200;Wide;DWORD;dword covering a byte;;\n\
         ID 300;Wider;DWORD;dword covering two words;;\n",
    )
    .unwrap();
    let (code, text) = run(&[Path::new("import"), Path::new("--step7"), &orig, &project]);
    assert_eq!(code, 0, "{text}");
    let p = project.to_str().unwrap();
    let l = list.to_str().unwrap();
    let report = json(&["io", "import", p, l, "--json"]);
    assert_eq!(report["counts"]["proposed"], 4, "{report}");
    assert_eq!(report["counts"]["name_needed"], 0, "{report}");
    let lines = report["lines"].as_array().unwrap();
    let line = |tag: &str| {
        lines
            .iter()
            .find(|line| line["tag"] == tag)
            .unwrap_or_else(|| panic!("{tag} in {report}"))
    };
    // bit tags stay on their own bits, never on IW 120
    for (tag, key) in [("Pump_on", "I 120.0"), ("Pump_off", "I 120.1")] {
        assert_eq!(line(tag)["address"], key, "{report}");
        assert_eq!(line(tag)["matched"], "IW 120", "{report}");
        assert_eq!(line(tag)["rule"], "width_split", "{report}");
        assert!(
            line(tag)["detail"]
                .as_str()
                .unwrap()
                .contains("is covered by IW 120 (width split)"),
            "{report}"
        );
    }
    // a dword tag stays on the dword and names the byte it covers
    assert_eq!(line("Wide")["address"], "ID 200", "{report}");
    assert_eq!(line("Wide")["matched"], "IB 201", "{report}");
    assert_eq!(line("Wide")["rule"], "width_split", "{report}");
    assert!(
        line("Wide")["detail"]
            .as_str()
            .unwrap()
            .contains("covers IB 201 (width split)"),
        "{report}"
    );
    // several program addresses covered by the dword stay listed
    assert_eq!(line("Wider")["address"], "ID 300", "{report}");
    assert_eq!(line("Wider")["matched"], "IW 300, IW 302", "{report}");
    assert_eq!(line("Wider")["rule"], "width_split", "{report}");
    let detail = line("Wider")["detail"].as_str().unwrap();
    assert!(
        detail.contains("covers IW 300 (width split)")
            && detail.contains("covers IW 302 (width split)"),
        "{report}"
    );
    let names = json(&["names", p, "--block", "SYMBOLS", "--json"]);
    let got = names
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n["var"].as_str().unwrap(), n["name"].as_str().unwrap()))
        .collect::<Vec<_>>();
    for want in [
        ("I 120.0", "Pump_on"),
        ("I 120.1", "Pump_off"),
        ("ID 200", "Wide"),
        ("ID 300", "Wider"),
    ] {
        assert!(got.contains(&want), "{want:?} in {got:?}");
    }
    // the one word did not collect the bit tags as rival names
    assert_eq!(got.iter().filter(|(var, _)| *var == "IW 120").count(), 0);
    assert!(!got.contains(&("IB 201", "Wide")), "{got:?}");
}

/// A kept list from an earlier version is listed as earlier format and not
/// read; earlier proposals stay in the store, and status, export and check
/// never fail on it.
#[test]
fn a_kept_list_from_an_earlier_version_is_listed_not_read() {
    let dir = common::scratch("io-earlier");
    let step7 = dir.join("plant");
    common::project(&step7);
    let project = dir.join("plant.sclb");
    let (code, text) = run(&[Path::new("import"), Path::new("--step7"), &step7, &project]);
    assert_eq!(code, 0, "{text}");
    let list = dir.join("new.csv");
    fs::write(
        &list,
        "Address;Tag;Type;Description;Device;Sheet\nI 0.0;Start;BOOL;start;;\n",
    )
    .unwrap();
    let imported = json(&[
        "io",
        "import",
        project.to_str().unwrap(),
        list.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(imported["counts"]["proposed"], 1, "{imported}");
    // add a kept list in the old format, as an earlier version stored it
    let mut store = sclbench_db::Store::open(&project).unwrap();
    store
        .add_io_list(
            Path::new("/in/old.csv"),
            b"Address;Tag;Comment\nE 0.0;Old;old thing\n",
            "address=1,name=2,comment=3",
        )
        .unwrap();
    drop(store);
    let note = "earlier format, not read; import it again from the template";
    let (code, status) = run(&[Path::new("status"), &project]);
    assert_eq!(code, 0, "{status}");
    assert!(status.contains(note), "{status}");
    assert!(status.contains("old.csv"), "{status}");
    let status_json = json(&["status", project.to_str().unwrap(), "--json"]);
    let summaries = status_json["io"].as_array().unwrap();
    assert!(
        summaries.iter().any(|s| s["summary"]["earlier"]
            .as_array()
            .is_some_and(|e| e.iter().any(|n| n == "old.csv"))),
        "{status_json}"
    );
    // the earlier proposal from the readable list is still in the store
    let names = json(&[
        "names",
        project.to_str().unwrap(),
        "--block",
        "SYMBOLS",
        "--json",
    ]);
    assert!(
        names
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["name"] == "Start" && n["source"] == "io-truth"),
        "{names}"
    );
    let (code, check) = run(&[Path::new("io"), Path::new("check"), &project]);
    assert_eq!(code, 0, "{check}");
    assert!(check.contains(note) && check.contains("old.csv"), "{check}");
    let check_json = json(&["io", "check", project.to_str().unwrap(), "--json"]);
    assert_eq!(check_json["earlier"][0]["file"], "old.csv", "{check_json}");
    assert_eq!(check_json["earlier"][0]["note"], note, "{check_json}");
    let export = dir.join("export");
    let (code, text) = run(&[Path::new("export"), &project, &export]);
    assert_eq!(code, 0, "{text}");
    assert!(export.join("io.csv").exists());
    // with only an earlier list, status, export and check still do not fail
    let only = dir.join("only.sclb");
    let (code, text) = run(&[Path::new("import"), Path::new("--step7"), &step7, &only]);
    assert_eq!(code, 0, "{text}");
    let mut store = sclbench_db::Store::open(&only).unwrap();
    store
        .add_io_list(
            Path::new("/in/legacy.csv"),
            b"Address;Tag;Comment\nE 0.0;Old;old thing\n",
            "",
        )
        .unwrap();
    drop(store);
    let (code, status) = run(&[Path::new("status"), &only]);
    assert_eq!(code, 0, "{status}");
    assert!(
        status.contains(note) && status.contains("legacy.csv"),
        "{status}"
    );
    let (code, check) = run(&[Path::new("io"), Path::new("check"), &only]);
    assert_eq!(code, 0, "{check}");
    assert!(
        check.contains(note) && check.contains("legacy.csv"),
        "{check}"
    );
    let export = dir.join("export-only");
    let (code, text) = run(&[Path::new("export"), &only, &export]);
    assert_eq!(code, 0, "{text}");
}

/// A row with no tag and only a description names nothing: for an address
/// named already it is no conflict and reports the description it adds.
#[test]
fn a_description_only_row_adds_a_description_not_a_conflict() {
    let dir = common::scratch("io-description-only");
    let orig = dir.join("plant");
    common::named_project(&orig);
    common::write_symbols(&orig, &[("Existing", "I 0.6")]);
    let (project, list) = (dir.join("plant.sclb"), dir.join("io.csv"));
    let (code, text) = run(&[Path::new("import"), Path::new("--step7"), &orig, &project]);
    assert_eq!(code, 0, "{text}");
    fs::write(
        &list,
        "Address;Tag;Type;Description;Device;Sheet\n\
         I 0.6;;BOOL;existing motor drive;-B12;7\n",
    )
    .unwrap();
    let p = project.to_str().unwrap();
    let l = list.to_str().unwrap();
    let report = json(&["io", "import", p, l, "--json"]);
    assert_eq!(report["counts"]["conflicts"], 0, "{report}");
    assert_eq!(report["counts"]["name_needed"], 0, "{report}");
    assert_eq!(report["counts"]["proposed"], 0, "{report}");
    assert_eq!(report["counts"]["descriptions"], 1, "{report}");
    let line = &report["lines"][0];
    assert_eq!(line["kind"], "description", "{report}");
    assert_eq!(line["comment"], "existing motor drive", "{report}");
    assert!(
        line["detail"].as_str().unwrap().contains("Existing"),
        "{report}"
    );
    let names = json(&["names", p, "--block", "SYMBOLS", "--json"]);
    let props: Vec<_> = names
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["var"] == "I 0.6" && n["status"] == "proposed")
        .collect();
    assert_eq!(props.len(), 1, "{names}");
    assert_eq!(props[0]["name"], "Existing", "{names}");
    assert_eq!(props[0]["comment"], "existing motor drive", "{names}");
    assert_eq!(props[0]["source"], "io-truth", "{names}");
    let again = json(&["io", "import", p, l, "--json"]);
    assert_eq!(again["counts"]["already"], 1, "{again}");
    assert_eq!(again["counts"]["descriptions"], 0, "{again}");
    assert_eq!(again["counts"]["conflicts"], 0, "{again}");
    let (_, check) = run(&[Path::new("io"), Path::new("check"), &project]);
    assert!(check.contains("existing motor drive"), "{check}");
}
