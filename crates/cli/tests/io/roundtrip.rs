//! `io template`, filled in by the user and read back by `io import`: the
//! reference columns (`Type`, `Symbol now`, `Comment now`, `Used in`) are
//! ignored wherever they stand, and a header of several words is not read
//! as the name or the comment column.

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
fn template(dir: &Path, store: &Path) -> Vec<Vec<String>> {
    let out = dir.join("io.csv");
    let r = sclbench(&[
        "io",
        "template",
        store.to_str().unwrap(),
        out.to_str().unwrap(),
    ]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let text = fs::read_to_string(&out).unwrap();
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(|l| l.split(';').map(str::to_owned).collect())
        .collect()
}

/// The user's fill: a tag and a description for two addresses.
fn fill(row: &mut [String], header: &[String]) {
    let at = |name: &str| header.iter().position(|h| h == name).unwrap();
    let (tag, description) = (at("Tag"), at("Description"));
    match row[0].as_str() {
        "I 0.0" => {
            row[tag] = "Start".into();
            row[description] = "start button".into();
        }
        "PQW 300" => {
            row[tag] = "Output".into();
            row[description] = "measured value".into();
        }
        _ => {}
    }
}

/// Writes `rows` with the columns in `order` (indexes of the template's)
/// and the delimiter given.
fn write(path: &Path, rows: &[Vec<String>], order: &[usize], delimiter: &str) {
    let text: Vec<String> = rows
        .iter()
        .map(|row| {
            order
                .iter()
                .map(|&i| row[i].as_str())
                .collect::<Vec<_>>()
                .join(delimiter)
        })
        .collect();
    fs::write(path, text.join("\r\n") + "\r\n").unwrap();
}

#[test]
fn the_reference_columns_are_ignored_in_any_order() {
    let dir = scratch("io-roundtrip");
    let plant = dir.join("plant");
    project(&plant);
    let rows = {
        let store = dir.join("template.sclb");
        import(&plant, &store);
        template(&dir, &store)
    };
    let header = rows[0].clone();
    assert_eq!(header.len(), 7, "{header:?}");
    let mut filled = rows.clone();
    for row in filled.iter_mut().skip(1) {
        fill(row, &header);
    }
    // address, tag, description, type, symbol now, comment now, used in
    let orders: [(&str, Vec<usize>, &str, &str); 4] = [
        (
            "as written",
            vec![0, 1, 2, 3, 4, 5, 6],
            ";",
            "address=1,name=2,comment=3,type=4",
        ),
        // the reference columns first, the user's columns last
        (
            "reference first",
            vec![6, 5, 4, 3, 0, 1, 2],
            ";",
            "address=5,name=6,comment=7,type=4",
        ),
        // the user's columns between reference ones, the description before the tag
        (
            "mixed",
            vec![4, 2, 5, 1, 3, 0, 6],
            ";",
            "address=6,name=4,comment=2,type=5",
        ),
        // tab separated
        (
            "tab",
            vec![3, 0, 1, 6, 2, 4, 5],
            "\t",
            "address=2,name=3,comment=5,type=1",
        ),
    ];
    for (label, order, delimiter, columns) in orders {
        let store = dir.join(format!("{}.sclb", label.replace(' ', "-")));
        import(&plant, &store);
        let list = dir.join(format!("{}.csv", label.replace(' ', "-")));
        write(&list, &filled, &order, delimiter);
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
        assert_eq!(report["columns"], columns, "{label}: {report}");
        let names = json(&[
            "names",
            store.to_str().unwrap(),
            "--block",
            "SYMBOLS",
            "--json",
        ]);
        let got: Vec<(&str, &str, &str)> = names
            .as_array()
            .unwrap()
            .iter()
            .map(|n| {
                (
                    n["var"].as_str().unwrap(),
                    n["name"].as_str().unwrap(),
                    n["comment"].as_str().unwrap_or(""),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                ("I 0.0", "Start", "start button"),
                ("PQW 300", "Output", "measured value")
            ],
            "{label}"
        );
    }
}

/// What the user typed into a reference column is not a name: a template
/// whose `Symbol now` and `Comment now` hold text and whose `Tag` stays
/// empty proposes nothing.
#[test]
fn text_in_a_reference_column_proposes_nothing() {
    let dir = scratch("io-roundtrip-reference");
    let plant = dir.join("plant");
    project(&plant);
    let store = dir.join("plant.sclb");
    import(&plant, &store);
    let mut rows = template(&dir, &store);
    for row in rows.iter_mut().skip(1) {
        row[4] = "SomethingOld".into();
        row[5] = "an old comment".into();
        row[6] = "FC99".into();
    }
    let list = dir.join("reference.csv");
    write(&list, &rows, &[0, 1, 2, 3, 4, 5, 6], ";");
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
