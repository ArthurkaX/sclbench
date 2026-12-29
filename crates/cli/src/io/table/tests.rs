//! Strict IO template and symbol tables: one row per case, synthetic.

use super::{Found, Parsed, parse};
use crate::text::encoding_of;

/// (key, tag, comment) of the rows read.
fn rows(parsed: &Parsed) -> Vec<(&str, &str, &str)> {
    parsed
        .rows
        .iter()
        .map(|r| (r.key.as_str(), r.tag.as_str(), r.comment.as_str()))
        .collect()
}

fn read(file: &str, bytes: &[u8]) -> Parsed {
    parse(file, bytes).expect(file)
}

const HEAD: &str = "Address;Tag;Type;Description;Device;Sheet;Symbol now;Comment now;Used in\n";

#[test]
fn the_header_is_exact_and_the_separator_comes_from_it() {
    for (delimiter, format) in [(';', ";"), (',', ","), ('\t', "tab")] {
        let header = format!(
            "Address{delimiter}Tag{delimiter}Type{delimiter}Description{delimiter}Device{delimiter}Sheet"
        );
        let text = format!(
            "{header}\nI 0.0{delimiter}Start{delimiter}BOOL{delimiter}start{delimiter}-B12{delimiter}7\n"
        );
        let parsed = read("io.csv", text.as_bytes());
        assert_eq!(parsed.format, format);
        assert_eq!(parsed.found, Found::Header);
        assert_eq!(parsed.columns, "Address;Tag;Type;Description;Device;Sheet");
        let row = &parsed.rows[0];
        assert_eq!(
            (row.key.as_str(), row.tag.as_str(), row.comment.as_str()),
            ("I 0.0", "Start", "start")
        );
        assert_eq!((row.device.as_str(), row.sheet.as_str()), ("-B12", "7"));
    }
    // reference columns may be missing all or from the right
    for refs in [0usize, 1, 2, 3] {
        let extra = match refs {
            0 => "",
            1 => ";Symbol now",
            2 => ";Symbol now;Comment now",
            _ => ";Symbol now;Comment now;Used in",
        };
        let values = vec!["ref"; refs].join(";");
        let row = match refs {
            0 => "I 0.0;Start;BOOL;start;-B12;7".to_owned(),
            _ => format!("I 0.0;Start;BOOL;start;-B12;7;{values}"),
        };
        let text = format!("Address;Tag;Type;Description;Device;Sheet{extra}\r\n{row};;\r\n");
        let parsed = read("io.csv", text.as_bytes());
        assert_eq!(parsed.rows[0].tag, "Start", "{extra}");
        assert_eq!(parsed.rows[0].device, "-B12", "{extra}");
    }
}

#[test]
fn a_bad_header_shows_the_expected_header_and_the_first_differing_column() {
    let cases: [(&str, &str, &str); 6] = [
        (
            "Address;Tag;Description;Type;Device;Sheet",
            "Type",
            "column 3",
        ),
        (
            "address;Tag;Type;Description;Device;Sheet",
            "Address",
            "column 1",
        ),
        ("Address;Tag;Type;Description;Device", "Sheet", "column 6"),
        (
            "Adresse;Symbol;Typ;Beschreibung;Geraet;Blatt",
            "Address",
            "column 1",
        ),
        (
            "Address;Tag;Type;Description;Device;Sheet;Extra",
            "Symbol now",
            "column 7",
        ),
        (
            "Address;Tag;Type;Description;Device;Sheet;Comment now",
            "Symbol now",
            "column 7",
        ),
    ];
    for (header, column, mention) in cases {
        let text = format!("{header}\nI 0.0;Start;BOOL;start;;\n");
        let error = parse("io.csv", text.as_bytes()).unwrap_err();
        assert_eq!(error.errors.len(), 1, "{header}: {error}");
        assert_eq!(error.errors[0].column, column, "{header}: {error}");
        let message = error.to_string();
        assert!(
            message.contains("Address ; Tag ; Type ; Description ; Device ; Sheet"),
            "{header}: {message}"
        );
        assert!(message.contains(mention), "{header}: {message}");
    }
    let empty = parse("io.csv", b"").unwrap_err();
    assert_eq!(empty.errors[0].column, "header");
    assert!(empty.to_string().contains("no header row"), "{empty}");
}

/// Bytes as a spreadsheet saves them; the text is the same.
#[test]
fn the_encoding_is_found_from_the_bytes() {
    let text = "Address;Tag;Type;Description;Device;Sheet\nI 0.0;Start;BOOL;\u{41a}\u{43e}\u{43d}\u{442}\u{440}\u{43e}\u{43b}\u{44c} \u{43f}\u{443}\u{441}\u{43a}\u{430};;\n";
    let german = "Address;Tag;Type;Description;Device;Sheet\nE 0.0;Start;BOOL;Förderband läuft;;\n";
    let utf16: Vec<u8> = std::iter::once(0xFEFFu16)
        .chain(text.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    let cases: [(&str, Vec<u8>, &str, &str); 6] = [
        (
            "utf8",
            text.as_bytes().to_vec(),
            "UTF-8",
            "\u{41a}\u{43e}\u{43d}\u{442}\u{440}\u{43e}\u{43b}\u{44c} \u{43f}\u{443}\u{441}\u{43a}\u{430}",
        ),
        (
            "bom",
            [&[0xEF, 0xBB, 0xBF][..], text.as_bytes()].concat(),
            "UTF-8",
            "\u{41a}\u{43e}\u{43d}\u{442}\u{440}\u{43e}\u{43b}\u{44c} \u{43f}\u{443}\u{441}\u{43a}\u{430}",
        ),
        (
            "1251",
            encoding_rs::WINDOWS_1251.encode(text).0.into_owned(),
            "windows-1251",
            "\u{41a}\u{43e}\u{43d}\u{442}\u{440}\u{43e}\u{43b}\u{44c} \u{43f}\u{443}\u{441}\u{43a}\u{430}",
        ),
        (
            "utf16",
            utf16,
            "UTF-16LE",
            "\u{41a}\u{43e}\u{43d}\u{442}\u{440}\u{43e}\u{43b}\u{44c} \u{43f}\u{443}\u{441}\u{43a}\u{430}",
        ),
        (
            "1252",
            encoding_rs::WINDOWS_1252.encode(german).0.into_owned(),
            "windows-1252",
            "Förderband läuft",
        ),
        (
            "german utf8",
            german.as_bytes().to_vec(),
            "UTF-8",
            "Förderband läuft",
        ),
    ];
    for (name, bytes, encoding, comment) in cases {
        let parsed = read("l.csv", &bytes);
        assert_eq!(parsed.encoding, encoding, "{name}");
        assert_eq!(parsed.rows[0].comment, comment, "{name}");
        assert_eq!(parsed.rows[0].key, "I 0.0", "{name}");
    }
    assert_eq!(encoding_of(b"plain ascii").0, encoding_rs::UTF_8);
}

/// Every error is listed: bad address, duplicate, wrong width or unknown
/// type, text in Device/Sheet only, and extra cells; nothing is parsed as
/// a valid list when one error stands.
#[test]
fn all_row_errors_are_listed() {
    let text = format!(
        "{HEAD}I 0.0;Start;BOOL;start;;\n\
         I 0.0;Again;BOOL;duplicate;;\n\
         IW 0;Word;REAL;wrong width;;\n\
         IB 2;Byte;INT;unknown width;;\n\
         Q 1.0;Lamp;BOOL;lamp;-B12;7;ref;ref;ref;extra;\n\
         I 0.1;;BOOL;;-B12;7\n\
         Bogus;Bad;BOOL;bad address;;\n\
         FC 10;Block;BOOL;block;;\n\
         I 0.2;Bad;NOPE;unknown type;;\n\
         IW 4;NoType;;empty type;;\n"
    );
    let error = parse("io.csv", text.as_bytes()).unwrap_err();
    let got: Vec<(usize, &str)> = error
        .errors
        .iter()
        .map(|e| (e.row, e.column.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            (3, "Address"),
            (4, "Type"),
            (5, "Type"),
            (6, "column 10"),
            (7, "Device"),
            (8, "Address"),
            (9, "Address"),
            (10, "Type"),
            (11, "Type"),
        ],
        "{error}"
    );
    let message = error.to_string();
    for row in [3, 4, 5, 6, 7, 8, 9, 10, 11] {
        assert!(message.contains(&format!("row {row}:")), "{message}");
    }
    assert!(message.contains("listed twice"), "{message}");
    assert!(
        message.contains("32 bits; address IW 0 is 16 bits"),
        "{message}"
    );
    assert!(message.contains("unknown type \"NOPE\""), "{message}");
    assert!(
        message.contains("without a Tag or Description"),
        "{message}"
    );
    assert!(message.contains("more cells than columns"), "{message}");
}

/// Blank rows are counted (kept with no tag or description), a spare
/// address is kept, quoted cells and multiline descriptions read, and the
/// reference columns are ignored.
#[test]
fn blank_rows_spares_quotes_trailing_empty_cells_and_references() {
    let text = format!(
        "{HEAD}\
         I 0.0;Start;BOOL;\"start; button\nsecond line\";-B12;7;Input 0;comment;FC1\r\n\
         IW 2;;WORD;;; ;Symbol;C;Used;\r\n\
         Q 9.1;Spare;BOOL;spare output;;\r\n\
         Q 4.0;A;BYTE;not same width;;\r\n\
         IB 3;Char;CHAR;char type;;\r\n"
    );
    let error = parse("io.csv", text.as_bytes()).unwrap_err();
    assert_eq!(error.errors.len(), 1, "{error}");
    assert_eq!(error.errors[0].row, 5, "{error}");
    assert_eq!(error.errors[0].column, "Type", "{error}");

    let clean = format!(
        "{HEAD}\
         I 0.0;Start;BOOL;\"start; button\nsecond line\";-B12;7;Input 0;comment;FC1\r\n\
         IW 2;;WORD;;; ;Symbol;C;Used;;;\r\n\
         Q 9.1;Spare;BOOL;spare output;;\r\n\
         IB 3;Char;CHAR;char type;;\r\n"
    );
    let parsed = read("io.csv", clean.as_bytes());
    assert_eq!(
        rows(&parsed),
        [
            ("I 0.0", "Start", "start; button second line"),
            ("Q 9.1", "Spare", "spare output"),
            ("IB 3", "Char", "char type"),
        ]
    );
    assert_eq!(parsed.blank, 1);
    assert_eq!(parsed.rows[0].device, "-B12");
    assert_eq!(parsed.rows[0].sheet, "7");
    assert_eq!(parsed.rows[1].data_type, "");
    assert_eq!(parsed.rows[2].data_type, "CHAR");
}

#[test]
fn a_type_of_the_same_width_is_taken_and_another_width_is_refused() {
    let cases: [(&str, &str, &str); 8] = [
        ("INT", "PQW 256", "INT"),
        ("int", "MW 12", "INT"),
        (" Real ", "MD 20", "REAL"),
        ("WORD", "PIW 256", ""),
        ("WORD", "IW 4", ""),
        ("BOOL", "I 0.0", ""),
        ("BYTE", "IB 2", ""),
        ("DWORD", "QD 8", ""),
    ];
    let mut text = String::from(HEAD);
    for (ty, address, _) in cases {
        text += &format!("{address};X;{ty};x;;\n");
    }
    let parsed = read("io.csv", text.as_bytes());
    let got: Vec<&str> = parsed.rows.iter().map(|r| r.data_type.as_str()).collect();
    let want: Vec<&str> = cases.iter().map(|c| c.2).collect();
    assert_eq!(got, want);
    for (ty, address) in [
        ("REAL", "I 0.0"),
        ("INT", "IB 2"),
        ("BYTE", "MW 4"),
        ("NOPE", "I 0.0"),
        ("", "I 0.0"),
    ] {
        let text = format!("{HEAD}{address};X;{ty};x;;\n");
        let error = parse("io.csv", text.as_bytes()).unwrap_err();
        assert_eq!(error.errors[0].column, "Type", "{ty} {address}: {error}");
    }
}

#[test]
fn csv_values_excel_made_of_minus_b12_are_refused_with_the_xlsx_advice() {
    for (column, value, address) in [
        ("Tag", "#NAME?", "I 0.0"),
        ("Tag", "0", "I 0.1"),
        ("Tag", "#REF!", "I 0.2"),
        ("Device", "#NAME?", "I 0.3"),
        ("Device", "0", "I 0.4"),
        ("Device", "#REF!", "I 0.5"),
    ] {
        let (tag, device) = match column {
            "Tag" => (value, "-B12"),
            _ => ("Motor", value),
        };
        let text = format!(
            "Address;Tag;Type;Description;Device;Sheet\n{address};{tag};BOOL;drive;{device};7\n"
        );
        let error = parse("io.csv", text.as_bytes()).unwrap_err();
        assert_eq!(error.errors.len(), 1, "{text}: {error}");
        assert_eq!(error.errors[0].column, column, "{error}");
        assert_eq!(error.errors[0].row, 2, "{error}");
        assert!(error.errors[0].reason.contains(".xlsx"), "{error}");
    }
}

#[test]
fn a_damaged_workbook_is_refused_not_read_as_text() {
    let why = crate::io::read::read("l.xlsx", b"PK\x03\x04 rest").unwrap_err();
    assert!(why.to_string().contains("damaged"), "{why}");
    assert!(why.to_string().contains(".xlsx"), "{why}");
}

fn asc_line(name: &[u8], address: &[u8], data_type: &[u8], comment: &[u8]) -> Vec<u8> {
    let mut line = b"126,".to_vec();
    for (field, width) in [
        (name, 24usize),
        (address, 12),
        (data_type, 10),
        (comment, 80),
    ] {
        assert!(field.len() <= width);
        line.extend_from_slice(field);
        line.extend(std::iter::repeat_n(b' ', width - field.len()));
    }
    line.extend_from_slice(b"\r\n");
    line
}

/// STEP 7's fixed-width `Symbols.asc` (prefix `126,`, name 24, address 12,
/// type 10, comment 80) is read like an SDF export.
#[test]
fn a_step7_fixed_width_symbols_asc_is_read() {
    let mut file = Vec::new();
    file.extend(asc_line(b"Drive", b"FB     10", b"FB     10", b""));
    file.extend(asc_line(
        b"Start",
        b"I       0.0",
        b"BOOL",
        b"F\xf6rderband l\xe4uft",
    ));
    file.extend(asc_line(b"Lamp", b"A       4.1", b"BOOL", b""));
    file.extend(asc_line(b"Speed", b"MW     12", b"INT", b"speed"));
    file.extend(asc_line(b"", b"", b"", b""));
    let parsed = read("Symbols.asc", &file);
    assert_eq!(parsed.format, "asc");
    assert_eq!(parsed.found, Found::Asc);
    assert_eq!(parsed.encoding, "windows-1252");
    assert_eq!(parsed.columns, "name,address,data type,comment");
    assert_eq!(
        rows(&parsed),
        [
            ("I 0.0", "Start", "F\u{00f6}rderband l\u{00e4}uft"),
            ("Q 4.1", "Lamp", ""),
            ("MW 12", "Speed", "speed")
        ]
    );
    assert_eq!(parsed.rows[0].line, 2);
    assert_eq!(parsed.rows[2].data_type, "INT");
    assert_eq!(parsed.blocks, 1);
    assert!(parsed.skipped.is_empty());
    let cyrillic = asc_line(
        b"\xcf\xf3\xf1\xea",
        b"I       0.0",
        b"BOOL",
        b"\xcd\xe0\xf1\xee\xf1",
    );
    let parsed = read("Symbols.asc", &cyrillic);
    assert_eq!(parsed.encoding, "windows-1251");
    assert_eq!(
        rows(&parsed),
        [(
            "I 0.0",
            "\u{41f}\u{443}\u{441}\u{43a}",
            "\u{41d}\u{430}\u{441}\u{43e}\u{441}"
        )]
    );
}

#[test]
fn a_step7_symbol_table_export_is_read_as_one() {
    let sdf = "\"Start\",\"I       0.0\",\"BOOL\",\"start, button\"\r\n\
        \"Speed\",\"MW     12\",\"INT\",\"\"\r\n\
        \"Drive\",\"FB     10\",\"FB     10\",\"\"\r\n\
        \"Lamp\",\"A       4.1\",\"BOOL\",\"\"\r\n";
    for file in ["Symbols.sdf", "table.txt"] {
        let parsed = read(file, sdf.as_bytes());
        assert_eq!(parsed.format, "sdf", "{file}");
        assert_eq!(
            rows(&parsed),
            [
                ("I 0.0", "Start", "start, button"),
                ("MW 12", "Speed", ""),
                ("Q 4.1", "Lamp", "")
            ]
        );
        assert_eq!(parsed.rows[1].data_type, "INT");
        assert_eq!(parsed.blocks, 1);
    }
    // quoted cells of the strict template are a table
    let csv = "\"Address\";\"Tag\";\"Type\";\"Description\";\"Device\";\"Sheet\"\n\"I 0.0\";\"Start\";\"BOOL\";\"x\";\"\";\"\"\n";
    let parsed = read("l.csv", csv.as_bytes());
    assert_eq!(parsed.format, ";");
    assert_eq!(parsed.rows[0].tag, "Start");
}

#[test]
fn a_row_after_a_quoted_line_break_keeps_its_spreadsheet_number() {
    let text = format!(
        "{HEAD}\
         I 0.0;Start;BOOL;\"line one\nline two\";;\r\n\
         I 0.1;Bad;REAL;wrong width;;\r\n"
    );
    let error = parse("io.csv", text.as_bytes()).unwrap_err();
    assert_eq!(error.errors.len(), 1, "{error}");
    assert_eq!(error.errors[0].row, 3, "{error}");
    let clean = format!(
        "{HEAD}\
         I 0.0;Start;BOOL;\"line one\nline two\";;\r\n\
         I 0.1;Ack;BOOL;second;;\r\n"
    );
    let parsed = read("io.csv", clean.as_bytes());
    assert_eq!(
        parsed
            .rows
            .iter()
            .map(|r| (r.line, r.key.as_str()))
            .collect::<Vec<_>>(),
        [(2, "I 0.0"), (3, "I 0.1")]
    );
    let width = parse(
        "io.csv",
        b"Address;Tag;Type;Description;Device;Sheet\nI 0.4;A;REAL;;;\n",
    )
    .unwrap_err()
    .to_string();
    assert!(width.contains("address I 0.4 is 1 bit"), "{width}");
    assert!(!width.contains("1 bits"), "{width}");
}
