//! IO lists as tables: one row per case, synthetic.

use super::{Columns, Found, Parsed, parse};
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
    parse(file, bytes, None).expect(file)
}

/// The same two signals in the three languages the headers come in, with
/// the delimiters a spreadsheet writes.
#[test]
fn a_header_in_any_language_and_any_delimiter_finds_the_columns() {
    let want = [("I 0.0", "Start", "start button"), ("Q 4.1", "Lamp", "")];
    let cases: [(&str, &str, &str); 7] = [
        (
            "en.csv",
            "Address,Tag,Comment\nI 0.0,Start,start button\nQ 4.1,Lamp,\n",
            ",",
        ),
        (
            "en.csv",
            "Address;Name;Description\nI0.0;Start;start button\n%Q4.1;Lamp;\n",
            ";",
        ),
        (
            "de.txt",
            "Adresse\tSymbol\tKommentar\nE 0.0\tStart\tstart button\nA 4.1\tLamp\t\n",
            "tab",
        ),
        (
            "ru.csv",
            "\u{410}\u{434}\u{440}\u{435}\u{441};\u{422}\u{435}\u{433};\u{41e}\u{43f}\u{438}\u{441}\u{430}\u{43d}\u{438}\u{435}\nI 0.0;Start;start button\nQ 4.1;Lamp;\n",
            ";",
        ),
        (
            "ru2.csv",
            "\u{421}\u{438}\u{433}\u{43d}\u{430}\u{43b};\u{41e}\u{43f}\u{435}\u{440}\u{430}\u{43d}\u{434};\u{41a}\u{43e}\u{43c}\u{43c}\u{435}\u{43d}\u{442}\u{430}\u{440}\u{438}\u{439}\nStart;I0.0;start button\nLamp;Q4.1;\n",
            ";",
        ),
        // a title above the header, and a quoted field holding the delimiter
        (
            "t.csv",
            "Signal list;;\n;;\nOperand;Symbol;Comment\nI 0.0;Start;\"start; button\"\nQ 4.1;Lamp;\n",
            ";",
        ),
        (
            "q.csv",
            "\"Address\",\"Tag\",\"Comment\"\n\"I 0.0\",\"Start\",\"start button\"\n\"Q 4.1\",\"Lamp\",\"\"\n",
            ",",
        ),
    ];
    for (file, text, delimiter) in cases {
        let parsed = read(file, text.as_bytes());
        assert_eq!(parsed.format, delimiter, "{file}");
        let mut got = rows(&parsed);
        if file == "t.csv" {
            assert_eq!(got[0].2, "start; button");
            got[0].2 = "start button";
        }
        assert_eq!(got, want, "{file}");
    }
}

/// Bytes as a spreadsheet saves them; the text is the same.
#[test]
fn the_encoding_is_found_from_the_bytes() {
    let text = "\u{410}\u{434}\u{440}\u{435}\u{441};\u{422}\u{435}\u{433};\u{41e}\u{43f}\u{438}\u{441}\u{430}\u{43d}\u{438}\u{435}\nI 0.0;Start;\u{41a}\u{43d}\u{43e}\u{43f}\u{43a}\u{430} \u{43f}\u{443}\u{441}\u{43a}\n";
    let german = "Adresse;Symbol;Kommentar\nE 0.0;Start;Förderband läuft\n";
    let utf16: Vec<u8> = std::iter::once(0xFEFFu16)
        .chain(text.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    let cases: [(&str, Vec<u8>, &str, &str); 6] = [
        (
            "utf8",
            text.as_bytes().to_vec(),
            "UTF-8",
            "\u{41a}\u{43d}\u{43e}\u{43f}\u{43a}\u{430} \u{43f}\u{443}\u{441}\u{43a}",
        ),
        (
            "bom",
            [&[0xEF, 0xBB, 0xBF][..], text.as_bytes()].concat(),
            "UTF-8",
            "\u{41a}\u{43d}\u{43e}\u{43f}\u{43a}\u{430} \u{43f}\u{443}\u{441}\u{43a}",
        ),
        (
            "1251",
            encoding_rs::WINDOWS_1251.encode(text).0.into_owned(),
            "windows-1251",
            "\u{41a}\u{43d}\u{43e}\u{43f}\u{43a}\u{430} \u{43f}\u{443}\u{441}\u{43a}",
        ),
        (
            "utf16",
            utf16,
            "UTF-16LE",
            "\u{41a}\u{43d}\u{43e}\u{43f}\u{43a}\u{430} \u{43f}\u{443}\u{441}\u{43a}",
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

#[test]
fn rows_that_give_no_io_are_told_apart() {
    let text = "Address;Tag;Comment\n\
        I 0.0;A;first\n\
        ;;\n\
        Section two;;\n\
        I 0.1;B;\n\
        I 0.0;A2;again\n\
        I 0.0;A;first\n\
        FC 10;Block;a block\n\
        I 0.8;Bad;bit 8\n\
        Q 1.0;C;\"two\nlines\"\n";
    let parsed = read("l.csv", text.as_bytes());
    assert_eq!(
        rows(&parsed),
        [
            ("I 0.0", "A", "first"),
            ("I 0.1", "B", ""),
            ("Q 1.0", "C", "two lines")
        ]
    );
    // (line, first row, same)
    let duplicates: Vec<_> = parsed
        .duplicates
        .iter()
        .map(|d| (d.line, d.first, d.same))
        .collect();
    assert_eq!(duplicates, [(6, 2, false), (7, 2, true)]);
    assert_eq!(parsed.blocks, 1);
    let skipped: Vec<_> = parsed.skipped.iter().map(|s| s.line).collect();
    assert_eq!(skipped, [4, 9]);
    // the multi-line cell starts at its own line
    assert_eq!(parsed.rows[2].line, 10);
}

/// Without a header row the reader knows, the cells tell the columns: the
/// one reading as addresses, a type column, one word a row for the name,
/// several for the description. A row number column is neither.
#[test]
fn without_a_header_the_cells_tell_the_columns() {
    // (file, text, columns found)
    let cases = [
        (
            "no header",
            "1\tStart\tI 0.0\tBOOL\tstart button pressed\n\
             2\tLamp\tQ 4.1\tBOOL\tlamp on\n\
             3\tSpeed\tIW 64\tINT\tspeed of the belt\n",
            "address=3,name=2,comment=5,type=4",
        ),
        (
            "a header in another language",
            "Simbolo;Indirizzo;Tipo;Nota\n\
             Start;I 0.0;BOOL;start button pressed\n\
             Lamp;Q 4.1;BOOL;lamp on\n\
             Speed;IW 64;INT;speed of the belt\n",
            "address=2,name=1,comment=4,type=3",
        ),
        // a unit column repeats itself, the names do not
        (
            "a unit",
            "I 0.0;Start;bar\nI 0.1;Stop;bar\n",
            "address=1,name=2",
        ),
        // a description without a name
        (
            "comment only",
            "Q 4.1,lamp on\nQ 4.2,lamp off\n",
            "address=1,comment=2",
        ),
        // a symbol table exported as text: the blocks' rows, half of them
        // here, turn neither the address nor the type column
        (
            "blocks beside the IO",
            "Start\tI 0.0\tBOOL\tstart button pressed\n\
             Lamp\tQ 4.1\tBOOL\tlamp on\n\
             Cycle\tFC 100\tFC 100\tmain cycle\n\
             Boiler\tFB 10\tFB 10\tone boiler\n",
            "address=2,name=1,comment=4,type=3",
        ),
    ];
    for (case, text, columns) in cases {
        let parsed = read("l.csv", text.as_bytes());
        assert_eq!(parsed.columns, columns, "{case}");
        assert_eq!(parsed.found, Found::Cells, "{case}");
        // a header row in another language is no skipped row
        assert!(parsed.skipped.is_empty(), "{case}");
    }
    let parsed = read("l.csv", cases[0].1.as_bytes());
    assert_eq!(
        rows(&parsed),
        [
            ("I 0.0", "Start", "start button pressed"),
            ("Q 4.1", "Lamp", "lamp on"),
            ("IW 64", "Speed", "speed of the belt")
        ]
    );
    assert_eq!(parsed.rows[2].data_type, "INT");
    // a header the reader knows still names them
    let parsed = read("l.csv", b"Address;Tag\nI 0.0;Start\n");
    assert_eq!(parsed.found, Found::Header);
}

/// When the cells do not tell the columns apart, the error gives the line
/// to try, from what the cells looked like.
#[test]
fn cells_that_tell_nothing_give_the_line_to_try() {
    // (case, text, part of the error)
    let cases = [
        (
            "two word columns alike",
            "I 0.0;Start;bar\nI 0.1;Stop;mA\n",
            "try --sheet-cols address=1,name=2 (columns counted from 1)",
        ),
        (
            "two address columns",
            "I 0.0;Q 0.0;Start\nI 0.1;Q 0.1;Stop\n",
            "columns 1 and 2 all read as addresses: try --sheet-cols address=1,name=3",
        ),
        (
            "addresses in a few rows",
            "I 0.0;Start\nnone;Stop\nnone;Run\n",
            "column 1 in 1 of 3): try --sheet-cols address=1,name=2",
        ),
        (
            "no address",
            "Start;start button\nStop;stop button\n",
            "--sheet-cols address=N,name=N,comment=N,type=N",
        ),
    ];
    for (case, text, want) in cases {
        let why = parse("l.csv", text.as_bytes(), None).unwrap_err();
        assert!(why.contains(want), "{case}: {why}");
    }
    // the line given reads the list
    let text = "I 0.0;Start;start\nQ 4.1;Lamp;\n";
    let columns = Columns::parse("address=1,name=2,comment=3").unwrap();
    let parsed = parse("l.csv", text.as_bytes(), Some(columns)).unwrap();
    assert_eq!(parsed.found, Found::Given);
    assert_eq!(
        rows(&parsed),
        [("I 0.0", "Start", "start"), ("Q 4.1", "Lamp", "")]
    );
    // a header row before the data is no skipped row
    let text = "adr;tag\nI 0.0;Start\n";
    let columns = Columns::parse("address=1,name=2").unwrap();
    let parsed = parse("l.csv", text.as_bytes(), Some(columns)).unwrap();
    assert_eq!((parsed.rows.len(), parsed.skipped.len()), (1, 0));
    assert_eq!(columns.spec(), "address=1,name=2");
}

#[test]
fn sheet_cols_must_be_whole() {
    let bad = [
        "name=2",
        "address=0,name=1",
        "address=1",
        "address=x,name=2",
        "adress=1,name=2",
        "address",
    ];
    for spec in bad {
        assert!(Columns::parse(spec).is_err(), "{spec}");
    }
}

/// One line of STEP 7's fixed-width `Symbols.asc`, padded to its widths.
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
/// type 10, comment 80) is read like an SDF export: block rows counted and
/// left out, umlauts in cp1252 decoded, the comment kept.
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
    for columns in [None, Some(Columns::parse("address=9,name=1").unwrap())] {
        let parsed = parse("Symbols.asc", &file, columns).unwrap();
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
    }
    // a cp1251 table (Cyrillic name and comment) is decoded as Cyrillic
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
    // four quoted columns under a header are a table, not an export
    let csv = "\"Address\",\"Tag\",\"Type\",\"Comment\"\n\"I 0.0\",\"Start\",\"BOOL\",\"x\"\n";
    assert_eq!(read("l.csv", csv.as_bytes()).format, ",");
}

/// A type column gives the address its data type when it names an
/// elementary type other than the width the address has anyway: `INT` on
/// a word does, `WORD` on a word, the template's `bit`, `word` and any
/// other text (`4..20 mA`) do not. Found by its header, or by `type=N`.
#[test]
fn a_type_column_gives_a_data_type() {
    // (cell, address, the type taken)
    let cases: [(&str, &str, &str); 8] = [
        ("INT", "PQW 256", "INT"),
        ("int", "MW 12", "INT"),
        (" Real ", "MD 20", "REAL"),
        ("WORD", "PIW 256", ""),
        ("word", "IW 4", ""),
        ("bit", "I 0.0", ""),
        ("BOOL", "Q 4.1", ""),
        ("4..20 mA", "PIW 258", ""),
    ];
    for header in [
        "Address;Tag;Type;Description",
        "\u{410}\u{434}\u{440}\u{435}\u{441};\u{422}\u{435}\u{433};\u{422}\u{438}\u{43f};\u{41e}\u{43f}\u{438}\u{441}\u{430}\u{43d}\u{438}\u{435}",
        "Adresse;Symbol;Datentyp;Kommentar",
        "Address;Tag;Data type;Description",
    ] {
        let mut text = format!("{header}\n");
        for (cell, address, _) in cases {
            text += &format!("{address};X;{cell};x\n");
        }
        let parsed = read("io.csv", text.as_bytes());
        assert_eq!(
            parsed.columns, "address=1,name=2,comment=4,type=3",
            "{header}"
        );
        let got: Vec<&str> = parsed.rows.iter().map(|r| r.data_type.as_str()).collect();
        let want: Vec<&str> = cases.iter().map(|c| c.2).collect();
        assert_eq!(got, want, "{header}");
    }
    // a list without a header: tag, address, type, description
    let text = "PmpSpd\tPQW 256\tINT\tpump speed\nStart\tI 0.0\tBOOL\tstart\n";
    let columns = Columns::parse("address=2,name=1,type=3,comment=4").unwrap();
    assert_eq!(columns.spec(), "address=2,name=1,comment=4,type=3");
    let parsed = parse("l.tsv", text.as_bytes(), Some(columns)).unwrap();
    assert_eq!(parsed.rows[0].data_type, "INT");
    assert_eq!(parsed.rows[1].data_type, "");
    assert_eq!(rows(&parsed)[0], ("PQW 256", "PmpSpd", "pump speed"));
}

#[test]
fn a_spreadsheet_is_not_read() {
    let why = parse("l.xlsx", b"PK\x03\x04 rest", None).unwrap_err();
    assert!(why.contains("soffice"), "{why}");
}

/// The template `sclbench io template` writes reads back without
/// `--sheet-cols`: its header names `Address`, `Tag` and `Description`, and
/// the reference columns beside them (`Symbol now`, `Comment now`) name no
/// column of the list.
#[test]
fn the_io_templates_header_reads_back_without_sheet_cols() {
    let text = "\u{feff}Address;Tag;Description;Type;Symbol now;Comment now;Used in\r\n\
        I 0.0;Start;start button;bit;Input 0.0;Input switch;FC923\r\n\
        IW 256;;;word;Coding;Coding, relevant bits;FC7, FC8\r\n";
    let parsed = read("io.csv", text.as_bytes());
    assert_eq!(parsed.columns, "address=1,name=2,comment=3,type=4");
    assert_eq!(
        rows(&parsed),
        [("I 0.0", "Start", "start button"), ("IW 256", "", ""),]
    );
    assert!(parsed.skipped.is_empty(), "{:?}", parsed.skipped);
}

/// A header word begins a cell's words: a template's `Symbol now` and
/// `Comment now` name no column, so the reference columns beside the
/// user's stay ignored and the address and tag columns are the first ones.
#[test]
fn a_header_word_must_begin_the_cells_words() {
    let text = "Address;Tag;Description;Symbol now;Comment now\n\
        I 0.0;Start;start button;Input 0.0;a switch\n";
    let parsed = read("io.csv", text.as_bytes());
    assert_eq!(parsed.columns, "address=1,name=2,comment=3");
    assert_eq!(rows(&parsed), [("I 0.0", "Start", "start button")]);
    // the words a header cell starts with name it, in any case
    let text = " adresse ; symbol ; Beschreibung \nE 0.0;Start;Taster\n";
    let parsed = read("de.csv", text.as_bytes());
    assert_eq!(parsed.columns, "address=1,name=2,comment=3");
    assert_eq!(rows(&parsed), [("I 0.0", "Start", "Taster")]);
}

/// A header word may stand after another (`Tag description`, `PLC Address`,
/// `I/O Address`, `Signal name`), and a template's reference columns name no
/// column wherever they stand: the user's columns are found in any order.
#[test]
fn multi_word_headers_and_reference_columns_in_any_order() {
    // (file, header, row, the columns found, 1-based)
    let cases: [(&str, &str, &str, &str); 5] = [
        (
            "a.csv",
            "PLC Address;Symbol;Tag description",
            "I 0.0;Start;start button",
            "address=1,name=2,comment=3",
        ),
        (
            "b.csv",
            "I/O Address;Signal name;Kommentar",
            "I 0.0;Start;start button",
            "address=1,name=2,comment=3",
        ),
        (
            "c.csv",
            "Address;Tag;Description;Type;Used in;Symbol now;Comment now",
            "I 0.0;Start;start button;bit;FC1;Input 0.0;Input switch",
            "address=1,name=2,comment=3,type=4",
        ),
        (
            "d.csv",
            "Type;Symbol now;Comment now;Used in;Address;Tag;Description",
            "bit;Input 0.0;Input switch;FC1;I 0.0;Start;start button",
            "address=5,name=6,comment=7,type=1",
        ),
        (
            "e.csv",
            "Comment now;Used in;Type;Symbol now;Address;Tag;Description",
            "Input switch;FC1;bit;Input 0.0;I 0.0;Start;start button",
            "address=5,name=6,comment=7,type=3",
        ),
    ];
    for (file, header, row, columns) in cases {
        let text = format!("{header}\n{row}\n");
        let parsed = read(file, text.as_bytes());
        assert_eq!(parsed.columns, columns, "{file}");
        assert_eq!(
            rows(&parsed),
            [("I 0.0", "Start", "start button")],
            "{file}"
        );
        assert!(parsed.skipped.is_empty(), "{file}: {:?}", parsed.skipped);
    }
}
