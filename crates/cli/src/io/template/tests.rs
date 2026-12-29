//! The IO template: the rows from symbols, the CSV it is written as, and
//! the round trip through `io import`'s reader. Synthetic, one row per case.

use super::{ErrorKind, HEADER, Row, create, csv, fs, of, summary};
use crate::project::globals::{Symbol, User};
use crate::project::variables::Variable;

fn symbol(var: &str, name: &str, comment: &str, users: &[(&str, usize)]) -> Symbol {
    Symbol {
        comment: comment.into(),
        stored: std::collections::BTreeMap::new(),
        variable: Variable {
            var: var.into(),
            section: "SYMBOL",
            declared: name.into(),
            name: name.into(),
            ty: "BOOL".into(),
            named_by: None,
        },
        users: users
            .iter()
            .map(|(block, times)| User {
                block: (*block).into(),
                times: *times,
            })
            .collect(),
    }
}

/// The lines of the CSV without the BOM, each with the row ends kept.
fn lines(bytes: &[u8]) -> Vec<String> {
    let text = std::str::from_utf8(&bytes[3..]).expect("UTF-8 after the BOM");
    text.split("\r\n")
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_rows_are_the_io_the_code_uses_in_area_and_address_order() {
    let symbols = [
        symbol("PIW 256", "PIW 256", "", &[("FC7", 1)]),
        symbol("QW 4", "Output", "measured value", &[("FC923", 2)]),
        symbol("I 0.0", "Start", "start button", &[("FC923", 1)]),
        symbol("I 10.1", "I 10.1", "", &[("FC924", 1), ("FC923", 3)]),
        symbol("I 2.0", "Sensor", "", &[("FC924", 1)]),
        symbol("IB 1", "Entry", "measured value", &[("FC923", 1)]),
        symbol("PQW 300", "PQW 300", "", &[("FC924", 1)]),
        // no code uses it: no row
        symbol("Q 9.1", "Spare", "", &[]),
        // no IO area: no row
        symbol("M 10.3", "Flag", "", &[("FC923", 1)]),
        symbol("MW 20", "Rate", "", &[("FC923", 1)]),
        symbol("DB 10", "RECORD_DATA", "", &[("FC923", 1)]),
    ];
    let rows = of(&symbols);
    let listed = rows
        .iter()
        .map(|r| (r.address.as_str(), r.ty))
        .collect::<Vec<_>>();
    assert_eq!(
        listed,
        [
            ("I 0.0", "bit"),
            ("IB 1", "byte"),
            ("I 2.0", "bit"),
            ("I 10.1", "bit"),
            ("QW 4", "word"),
            ("PIW 256", "word"),
            ("PQW 300", "word"),
        ]
    );
    // a name the table or the layer gives; an address alone has none
    let named = |address: &str| {
        let row = rows.iter().find(|r| r.address == address).unwrap();
        (row.symbol.as_str(), row.comment.as_str())
    };
    assert_eq!(named("I 0.0"), ("Start", "start button"));
    assert_eq!(named("I 10.1"), ("", ""));
    // dword and byte widths come from the address, not from the type shown
    let wide = of(&[
        symbol("ID 8", "", "", &[("FC1", 1)]),
        symbol("QB 2", "", "", &[("FC1", 1)]),
    ]);
    let widths = wide
        .iter()
        .map(|r| (r.address.as_str(), r.ty))
        .collect::<Vec<_>>();
    assert_eq!(widths, [("ID 8", "dword"), ("QB 2", "byte")]);
}

#[test]
fn used_in_names_five_blocks_then_counts_the_rest() {
    let users = [
        ("FC1", 1),
        ("FC2", 2),
        ("FB3", 1),
        ("FB4", 1),
        ("OB5", 1),
        ("FC6", 3),
        ("FB7", 1),
    ];
    let rows = of(&[symbol("I 0.0", "Start", "", &users)]);
    assert_eq!(rows[0].used, "FC1, FC2, FB3, FB4, OB5, +2 more");
    let few = of(&[symbol("I 0.1", "Stop", "", &users[..3])]);
    assert_eq!(few[0].used, "FC1, FC2, FB3");
}

#[test]
fn the_file_is_a_bom_crlf_csv_with_the_reference_columns_beside() {
    let rows = [
        Row {
            address: "I 0.0".into(),
            ty: "bit",
            symbol: "Start".into(),
            comment: "start button".into(),
            used: "FC923".into(),
            area: 0,
            place: (0, 0, 1),
        },
        Row {
            address: "IW 256".into(),
            ty: "word",
            symbol: String::new(),
            comment: String::new(),
            used: "FC7".into(),
            area: 0,
            place: (256, 8, 2),
        },
    ];
    let bytes = csv(&rows);
    assert_eq!(
        bytes,
        [
            "\u{feff}Address;Tag;Type;Description;Device;Sheet;Symbol now;Comment now;Used in\r\n",
            "I 0.0;;BOOL;;;;Start;start button;FC923\r\n",
            "IW 256;;WORD;;;;;;FC7\r\n",
        ]
        .concat()
        .as_bytes()
    );
    // the header is the strict one `io import` reads back
    let header = lines(&bytes).remove(0);
    assert_eq!(header, HEADER.join(";"));
}

#[test]
fn a_field_holding_the_separator_a_quote_or_a_line_end_is_quoted() {
    let row = Row {
        address: "I 0.0".into(),
        ty: "bit",
        symbol: "Drive 1; enable".into(),
        comment: "says \"on\"".into(),
        used: "FC1, FC2".into(),
        area: 0,
        place: (0, 0, 1),
    };
    let text = lines(&csv(&[row])).remove(1);
    assert_eq!(
        text,
        "I 0.0;;BOOL;;;;\"Drive 1; enable\";\"says \"\"on\"\"\";FC1, FC2"
    );
    // one row per case: (text, its field)
    let cases = [
        ("plain", "plain"),
        ("a;b", "\"a;b\""),
        ("say \"hi\"", "\"say \"\"hi\"\"\""),
        ("two\nlines", "\"two\nlines\""),
    ];
    for (text, field) in cases {
        assert_eq!(super::field(text), field, "{text}");
    }
}

/// The summary names the file as it was given, directory and all: a path in
/// another folder would otherwise suggest an import from the wrong one.
#[test]
fn the_summary_names_the_written_file_by_its_path() {
    let rows = [Row {
        address: "I 0.0".into(),
        ty: "bit",
        symbol: "Start".into(),
        comment: "start button".into(),
        used: "FC923".into(),
        area: 0,
        place: (0, 0, 1),
    }];
    let text = summary(
        std::path::Path::new("plant.sclb"),
        std::path::Path::new("/tmp/intake/io.csv"),
        &rows,
    );
    assert!(
        text.contains("`sclbench io import plant.sclb /tmp/intake/io.csv`"),
        "{text}"
    );
    assert!(text.starts_with("/tmp/intake/io.csv: "), "{text}");
    // a file name alone stays as given
    let text = summary(
        std::path::Path::new("plant.sclb"),
        std::path::Path::new("io.csv"),
        &rows,
    );
    assert!(
        text.contains("`sclbench io import plant.sclb io.csv`"),
        "{text}"
    );
}

#[test]
fn a_new_file_is_never_written_over_one_made_meanwhile() {
    let dir = std::env::temp_dir().join(format!("sclbench-template-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let out = dir.join("io.csv");
    create(&out, b"filled in").unwrap();
    let again = create(&out, b"empty").unwrap_err();
    assert_eq!(again.kind(), ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&out).unwrap(), b"filled in");
    fs::remove_dir_all(&dir).unwrap();
}
