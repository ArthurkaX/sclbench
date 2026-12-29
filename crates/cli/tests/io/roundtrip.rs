//! `io template`, filled and saved by a spreadsheet, read back by `io import`:
//! the strict header, BOM, quotes and empty trailing columns; reference
//! columns are ignored; a list read once leaves only its missing addresses
//! for `io template --missing`. Synthetic.

#[path = "../common/mod.rs"]
mod common;

use common::{import, project, sclbench, scratch};
use std::{fs, path::Path};

fn json(args: &[&str]) -> serde_json::Value {
    let r = sclbench(args);
    assert_eq!(r.code, 0, "{args:?}: {}{}", r.out, r.err);
    serde_json::from_str(&r.out).unwrap()
}

/// The template of the synthetic project as rows of cells, header first.
fn template(dir: &Path, store: &Path, extra: &[&str]) -> Vec<Vec<String>> {
    let out = dir.join("io.csv");
    let mut args = vec![
        "io".to_owned(),
        "template".to_owned(),
        store.to_string_lossy().into_owned(),
        out.to_string_lossy().into_owned(),
    ];
    args.extend(extra.iter().map(|s| (*s).to_owned()));
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let r = sclbench(&args);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let text = fs::read_to_string(&out).unwrap();
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(|l| l.split(';').map(str::to_owned).collect())
        .collect()
}

fn fill(row: &mut [String], header: &[String], excel: bool) {
    let at = |name: &str| header.iter().position(|h| h == name).unwrap();
    let (tag, description, device, sheet) =
        (at("Tag"), at("Description"), at("Device"), at("Sheet"));
    match row[0].as_str() {
        "I 0.0" => {
            row[tag] = "Start".into();
            row[description] = if excel {
                "start; \"main\" button".into()
            } else {
                "start button".into()
            };
            row[device] = "-B12".into();
            row[sheet] = "7".into();
        }
        "PQW 300" => {
            row[tag] = "Output".into();
            row[description] = "measured value".into();
            row[device] = "-B13".into();
            row[sheet] = "9".into();
        }
        _ => {}
    }
}

fn csv_cell(text: &str, _delimiter: char) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

/// Writes `rows` as a spreadsheet does: BOM, CRLF, every cell quoted, and
/// empty trailing columns past the header's width.
fn spreadsheet(path: &Path, rows: &[Vec<String>], delimiter: char) {
    let text: Vec<String> = rows
        .iter()
        .map(|row| {
            let mut fields: Vec<String> = row.iter().map(|c| csv_cell(c, delimiter)).collect();
            fields.extend(vec![String::new(); 3]);
            fields.join(&delimiter.to_string())
        })
        .collect();
    fs::write(
        path,
        [
            &[0xEF, 0xBB, 0xBF][..],
            text.join("\r\n").as_bytes(),
            b"\r\n",
        ]
        .concat(),
    )
    .unwrap();
}

#[test]
fn a_template_filled_and_saved_by_a_spreadsheet_reads_back() {
    let dir = scratch("io-roundtrip");
    let plant = dir.join("plant");
    project(&plant);
    let base = dir.join("base.sclb");
    import(&plant, &base);
    let rows = template(&dir, &base, &[]);
    let header = rows[0].clone();
    assert_eq!(
        header,
        [
            "Address",
            "Tag",
            "Type",
            "Description",
            "Device",
            "Sheet",
            "Symbol now",
            "Comment now",
            "Used in"
        ]
    );
    assert_eq!(rows.len(), 6, "{rows:?}");
    assert_eq!(rows[1][0], "I 0.0");
    assert_eq!(rows[1][2], "BOOL");
    assert_eq!(rows[3][0], "IB 1");
    assert_eq!(rows[3][2], "BYTE");
    assert_eq!(rows[4][0], "QW 4");
    assert_eq!(rows[4][2], "WORD");
    let mut filled = rows.clone();
    for row in filled.iter_mut().skip(1) {
        fill(row, &header, true);
    }
    for (label, delimiter, format) in [
        ("semicolon", ';', ";"),
        ("comma", ',', ","),
        ("tab", '\t', "tab"),
    ] {
        let store = dir.join(format!("{label}.sclb"));
        import(&plant, &store);
        let list = dir.join(format!("{label}.csv"));
        spreadsheet(&list, &filled, delimiter);
        let report = json(&[
            "io",
            "import",
            store.to_str().unwrap(),
            list.to_str().unwrap(),
            "--json",
        ]);
        assert_eq!(report["counts"]["proposed"], 2, "{label}: {report}");
        assert_eq!(report["counts"]["name_needed"], 0, "{label}: {report}");
        assert_eq!(report["counts"]["blank"], 3, "{label}: {report}");
        assert_eq!(report["counts"]["skipped"], 0, "{label}: {report}");
        assert_eq!(report["format"], format, "{label}: {report}");
        let names = json(&[
            "names",
            store.to_str().unwrap(),
            "--block",
            "SYMBOLS",
            "--json",
        ]);
        let start = names
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["var"] == "I 0.0")
            .unwrap();
        assert_eq!(start["name"], "Start", "{label}: {start}");
        assert_eq!(
            start["comment"], "start; \"main\" button",
            "{label}: {start}"
        );
        assert!(
            start["why"]
                .as_str()
                .unwrap()
                .contains("; device \"-B12\"; sheet \"7\""),
            "{label}: {start}"
        );
        // context quotes Device and Sheet in the proposal's reason
        let context = sclbench(&[
            "context",
            store.to_str().unwrap(),
            "SYMBOLS",
            "I0.0",
            "--proposed",
            "--json",
        ]);
        assert_eq!(context.code, 0, "{}{}", context.out, context.err);
        let context: serde_json::Value = serde_json::from_str(&context.out).unwrap();
        let text = context.to_string();
        assert!(
            text.contains("device \\\"-B12\\\"") || text.contains("device \"-B12\""),
            "{label}: {context}"
        );
        assert!(
            text.contains("sheet \\\"7\\\"") || text.contains("sheet \"7\""),
            "{label}: {context}"
        );
    }
}

#[test]
fn text_in_a_reference_column_proposes_nothing() {
    let dir = scratch("io-roundtrip-reference");
    let plant = dir.join("plant");
    project(&plant);
    let store = dir.join("plant.sclb");
    import(&plant, &store);
    let mut rows = template(&dir, &store, &[]);
    for row in rows.iter_mut().skip(1) {
        row[6] = "SomethingOld".into();
        row[7] = "an old comment".into();
        row[8] = "FC99".into();
    }
    let list = dir.join("reference.csv");
    spreadsheet(&list, &rows, ';');
    let report = json(&[
        "io",
        "import",
        store.to_str().unwrap(),
        list.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(report["counts"]["proposed"], 0, "{report}");
    assert_eq!(report["counts"]["blank"], 5, "{report}");
}

#[test]
fn template_missing_writes_only_addresses_no_list_describes_yet() {
    let dir = scratch("io-missing");
    let plant = dir.join("plant");
    project(&plant);
    let store = dir.join("plant.sclb");
    import(&plant, &store);
    let list = dir.join("part.csv");
    fs::write(
        &list,
        "Address;Tag;Type;Description;Device;Sheet\nI 0.0;Start;BOOL;start;-B12;7\n",
    )
    .unwrap();
    let imported = json(&[
        "io",
        "import",
        store.to_str().unwrap(),
        list.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(imported["counts"]["proposed"], 1, "{imported}");
    let rows = template(&dir, &store, &["--missing", "--force"]);
    let addresses: Vec<&str> = rows.iter().skip(1).map(|r| r[0].as_str()).collect();
    assert_eq!(addresses, ["I 0.1", "IB 1", "QW 4", "PQW 300"], "{rows:?}");
    // without a list every code address is written
    let fresh = dir.join("fresh.sclb");
    import(&plant, &fresh);
    let all = template(&dir, &fresh, &["--missing", "--force"]);
    assert_eq!(all.len(), 6, "{all:?}");
}

/// A blank template row is not an entry: `--missing` writes its address,
/// `io check` counts it missing, status/export/context do not see it.
#[test]
fn blank_template_rows_are_not_described_anywhere() {
    let dir = scratch("io-blank-missing");
    let plant = dir.join("plant");
    project(&plant);
    let store = dir.join("plant.sclb");
    import(&plant, &store);
    let mut rows = template(&dir, &store, &[]);
    let header = rows[0].clone();
    assert_eq!(rows.len(), 6, "{rows:?}");
    for row in rows.iter_mut().skip(1) {
        fill(row, &header, false);
    }
    let list = dir.join("part.csv");
    spreadsheet(&list, &rows, ';');
    let report = json(&[
        "io",
        "import",
        store.to_str().unwrap(),
        list.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(report["rows"], 5, "{report}");
    assert_eq!(report["counts"]["proposed"], 2, "{report}");
    assert_eq!(report["counts"]["blank"], 3, "{report}");
    let rest = template(&dir, &store, &["--missing", "--force"]);
    let addresses: Vec<&str> = rest.iter().skip(1).map(|r| r[0].as_str()).collect();
    assert_eq!(addresses, ["I 0.1", "IB 1", "QW 4"], "{rest:?}");
    let check = json(&["io", "check", store.to_str().unwrap(), "--json"]);
    assert_eq!(check["entries"], 2, "{check}");
    assert_eq!(check["code_only"].as_array().unwrap().len(), 3, "{check}");
    let text = sclbench(&["io", "check", store.to_str().unwrap()]);
    assert!(
        text.out.contains("in code, not in the list: 3"),
        "{}",
        text.out
    );
    let status = json(&["status", store.to_str().unwrap(), "--json"]);
    let summary = &status["io"][0]["summary"];
    assert_eq!(summary["entries"], 2, "{summary}");
    assert_eq!(summary["proposed"], 2, "{summary}");
    assert_eq!(summary["unlisted"], 3, "{summary}");
    let out = dir.join("export");
    let exported = sclbench(&["export", store.to_str().unwrap(), out.to_str().unwrap()]);
    assert_eq!(exported.code, 0, "{}{}", exported.out, exported.err);
    let io = fs::read_to_string(out.join("io.csv")).unwrap();
    assert_eq!(io.lines().count(), 3, "{io}");
    let ctx = sclbench(&[
        "context",
        store.to_str().unwrap(),
        "SYMBOLS",
        "I0.1",
        "--json",
    ]);
    assert_eq!(ctx.code, 0, "{}{}", ctx.out, ctx.err);
    assert!(!ctx.out.contains("Start"), "{}", ctx.out);
}

/// Filling a part, importing, filling more and importing again with the
/// same file name or another keeps the later list counting and replaces a
/// changed tag instead of leaving two proposals or a conflict.
#[test]
fn filling_more_and_importing_again_counts_the_later_list() {
    let dir = scratch("io-repeat-fill");
    let plant = dir.join("plant");
    project(&plant);
    let store = dir.join("plant.sclb");
    import(&plant, &store);
    let mut rows = template(&dir, &store, &[]);
    let header = rows[0].clone();
    for row in rows.iter_mut().skip(1) {
        fill(row, &header, false);
    }
    let list = dir.join("io.csv");
    spreadsheet(&list, &rows, ';');
    let p = store.to_str().unwrap();
    let l = list.to_str().unwrap();
    let first = json(&["io", "import", p, l, "--json"]);
    assert_eq!(first["counts"]["proposed"], 2, "{first}");
    // same file name, now with a tag changed and one more address filled
    for row in rows.iter_mut().skip(1) {
        if row[0] == "I 0.0" {
            row[1] = "Start2".into();
            row[3] = "start changed".into();
        }
        if row[0] == "I 0.1" {
            row[1] = "Ack".into();
            row[3] = "acknowledge".into();
        }
    }
    spreadsheet(&list, &rows, ';');
    let second = json(&["io", "import", p, l, "--json"]);
    assert_eq!(second["counts"]["proposed"], 2, "{second}");
    assert_eq!(second["counts"]["conflicts"], 0, "{second}");
    assert_eq!(second["counts"]["name_needed"], 0, "{second}");
    let names = json(&["names", p, "--block", "SYMBOLS", "--json"]);
    let proposed: Vec<_> = names
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["status"] == "proposed")
        .map(|n| n["name"].as_str().unwrap())
        .collect();
    assert_eq!(proposed.len(), 3, "{names}");
    assert!(
        proposed.contains(&"Start2") && proposed.contains(&"Ack") && proposed.contains(&"Output"),
        "{proposed:?}"
    );
    let check = json(&["io", "check", p, "--json"]);
    let tag_at = |check: &serde_json::Value, address: &str| {
        check["matches"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["code"] == address)
            .unwrap()["tag"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(tag_at(&check, "I 0.0"), "Start2", "{check}");
    // another name, changing the same address once more
    let other = dir.join("second.csv");
    let mut rows2 = rows.clone();
    for row in rows2.iter_mut().skip(1) {
        if row[0] == "I 0.0" {
            row[1] = "Start3".into();
            row[3] = "third name".into();
        }
    }
    spreadsheet(&other, &rows2, ';');
    let third = json(&["io", "import", p, other.to_str().unwrap(), "--json"]);
    assert_eq!(third["counts"]["proposed"], 1, "{third}");
    assert_eq!(third["counts"]["conflicts"], 0, "{third}");
    let names = json(&["names", p, "--block", "SYMBOLS", "--json"]);
    let proposed: Vec<_> = names
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["status"] == "proposed")
        .map(|n| (n["var"].as_str().unwrap(), n["name"].as_str().unwrap()))
        .collect();
    assert_eq!(proposed.len(), 3, "{names}");
    assert!(
        proposed.contains(&("I 0.0", "Start3"))
            && proposed.contains(&("I 0.1", "Ack"))
            && proposed.contains(&("PQW 300", "Output")),
        "{proposed:?}"
    );
    let check = json(&["io", "check", p, "--json"]);
    assert_eq!(tag_at(&check, "I 0.0"), "Start3", "{check}");
    let status = json(&["status", p, "--json"]);
    let lists: Vec<_> = status["originals"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["kind"] == "io-list")
        .map(|o| o["name"].as_str().unwrap())
        .collect();
    assert_eq!(lists, ["io.csv", "io.csv", "second.csv"], "{status}");
}

/// The template written as `.xlsx` is opened as a workbook, kept as the
/// original itself, and read again by status, check and `--missing`.
#[test]
fn an_xlsx_template_and_a_libreoffice_workbook_are_read_and_kept() {
    let dir = scratch("io-xlsx");
    let plant = dir.join("plant");
    project(&plant);
    let store = dir.join("plant.sclb");
    import(&plant, &store);
    let p = store.to_str().unwrap();
    let xlsx = dir.join("io.xlsx");
    let r = sclbench(&["io", "template", p, xlsx.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let bytes = fs::read(&xlsx).unwrap();
    assert!(bytes.starts_with(b"PK\x03\x04"), "not a zip workbook");
    let blank = json(&["io", "import", p, xlsx.to_str().unwrap(), "--json"]);
    assert_eq!(blank["format"], "xlsx", "{blank}");
    assert_eq!(blank["rows"], 5, "{blank}");
    assert_eq!(blank["counts"]["blank"], 5, "{blank}");
    assert_eq!(blank["counts"]["proposed"], 0, "{blank}");
    let check = json(&["io", "check", p, "--json"]);
    assert_eq!(check["entries"], 0, "{check}");
    assert_eq!(check["code_only"].as_array().unwrap().len(), 5, "{check}");
    let rest = dir.join("rest.xlsx");
    let r = sclbench(&["io", "template", p, rest.to_str().unwrap(), "--missing"]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let status = json(&["status", p, "--json"]);
    let lists: Vec<_> = status["originals"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["kind"] == "io-list")
        .map(|o| o["name"].as_str().unwrap())
        .collect();
    assert_eq!(lists, ["io.xlsx"], "{status}");
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/io-invented-libreoffice.xlsx");
    let filled = json(&["io", "import", p, fixture.to_str().unwrap(), "--json"]);
    assert_eq!(filled["format"], "xlsx", "{filled}");
    assert_eq!(filled["rows"], 3, "{filled}");
    assert_eq!(filled["counts"]["proposed"], 3, "{filled}");
    let check = json(&["io", "check", p, "--json"]);
    assert_eq!(check["entries"], 3, "{check}");
    let status = json(&["status", p, "--json"]);
    let lists: Vec<_> = status["originals"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["kind"] == "io-list")
        .map(|o| o["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        lists,
        ["io.xlsx", "io-invented-libreoffice.xlsx"],
        "{status}"
    );
}
