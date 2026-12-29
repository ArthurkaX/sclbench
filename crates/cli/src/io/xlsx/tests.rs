//! The `.xlsx` writer, reader, cell kinds, sheet choice and refusals, on
//! invented workbooks.

use super::*;
use crate::io::table;

use std::io::{Cursor, Write};

fn zipped(parts: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, text) in parts {
        zip.start_file(*name, options).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn workbook(sheets: &[(&str, &str)], shared: Option<&str>, styles: Option<&str>) -> Vec<u8> {
    let mut names = String::new();
    let mut rels = String::new();
    let mut parts: Vec<(String, String)> = Vec::new();
    for (n, (name, xml)) in sheets.iter().enumerate() {
        let id = n + 1;
        names.push_str(&format!(
            "<sheet name=\"{}\" sheetId=\"{id}\" r:id=\"rId{id}\"/>",
            xml_escape(name)
        ));
        rels.push_str(&format!(
            "<Relationship Id=\"rId{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{id}.xml\"/>"
        ));
        parts.push((format!("xl/worksheets/sheet{id}.xml"), (*xml).to_owned()));
    }
    let mut extra_id = sheets.len() + 1;
    if let Some(xml) = shared {
        rels.push_str(&format!(
            "<Relationship Id=\"rId{extra_id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings\" Target=\"sharedStrings.xml\"/>"
        ));
        parts.push(("xl/sharedStrings.xml".into(), xml.to_owned()));
        extra_id += 1;
    }
    if let Some(xml) = styles {
        rels.push_str(&format!(
            "<Relationship Id=\"rId{extra_id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>"
        ));
        parts.push(("xl/styles.xml".into(), xml.to_owned()));
    }
    let workbook = format!(
        "<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets>{names}</sheets></workbook>"
    );
    let workbook_rels = format!(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rels}</Relationships>"
    );
    let types = "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"xml\" ContentType=\"application/xml\"/></Types>";
    let mut refs: Vec<(&str, &str)> = Vec::new();
    for (n, t) in &parts {
        refs.push((n.as_str(), t.as_str()));
    }
    refs.push(("xl/workbook.xml", workbook.as_str()));
    refs.push(("xl/_rels/workbook.xml.rels", workbook_rels.as_str()));
    refs.push(("[Content_Types].xml", types));
    zipped(&refs)
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('"', "&quot;")
}

fn sheet(rows: &str) -> String {
    format!(
        "<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>{rows}</sheetData></worksheet>"
    )
}

fn header_row() -> String {
    let cells: Vec<String> = table::HEADER
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let col = (b'A' + i as u8) as char;
            format!("<c r=\"{col}1\" t=\"inlineStr\"><is><t>{h}</t></is></c>")
        })
        .collect();
    format!("<row r=\"1\">{}</row>", cells.join(""))
}

fn template_row(address: &str, ty: &str, used: &str) -> TemplateRow {
    let ty = match ty {
        "byte" => "byte",
        "word" => "word",
        "dword" => "dword",
        _ => "bit",
    };
    let type_name = match ty {
        "byte" => "BYTE",
        "word" => "WORD",
        "dword" => "DWORD",
        _ => "BOOL",
    };
    TemplateRow {
        fields: [
            address.into(),
            String::new(),
            type_name.into(),
            String::new(),
            String::new(),
            String::new(),
            "Start".into(),
            "start button".into(),
            used.into(),
        ],
        ty,
    }
}

#[test]
fn the_template_workbook_has_styles_freeze_widths_and_type_lists() {
    let rows = [
        template_row("I 0.0", "bit", "FC1"),
        template_row("IW 2", "word", "FC2"),
        template_row("QD 4", "dword", "FC3"),
    ];
    let bytes = build(&rows).unwrap();
    let (mut archive, names) = open(&bytes).unwrap();
    assert!(names.iter().any(|n| n == "xl/worksheets/sheet1.xml"));
    let sheet_xml = entry_text(&mut archive, "xl/worksheets/sheet1.xml", 1 << 20)
        .unwrap()
        .unwrap();
    assert!(sheet_xml.contains("state=\"frozen\""), "{sheet_xml}");
    assert!(sheet_xml.contains("topLeftCell=\"A2\""), "{sheet_xml}");
    assert!(
        sheet_xml.contains("<col min=\"1\" max=\"1\""),
        "{sheet_xml}"
    );
    assert!(sheet_xml.contains("style=\"3\""), "{sheet_xml}");
    assert!(sheet_xml.contains("style=\"4\""), "{sheet_xml}");
    assert!(sheet_xml.contains("sqref=\"C2\""), "{sheet_xml}");
    assert!(sheet_xml.contains("\"BOOL\""), "{sheet_xml}");
    assert!(sheet_xml.contains("sqref=\"C3\""), "{sheet_xml}");
    assert!(
        sheet_xml.contains("\"WORD,INT,S5TIME,DATE\""),
        "{sheet_xml}"
    );
    assert!(sheet_xml.contains("sqref=\"C4\""), "{sheet_xml}");
    assert!(
        sheet_xml.contains("\"DWORD,DINT,REAL,TIME,TOD,TIME_OF_DAY\""),
        "{sheet_xml}"
    );
    let styles = entry_text(&mut archive, "xl/styles.xml", 1 << 20)
        .unwrap()
        .unwrap();
    assert!(styles.contains("numFmtId=\"49\""), "{styles}");
    assert!(styles.contains("<b/>"), "{styles}");
    let book = entry_text(&mut archive, "xl/workbook.xml", 1 << 20)
        .unwrap()
        .unwrap();
    assert!(book.contains(&format!("name=\"{SHEET}\"")), "{book}");

    let parsed = parse(&bytes).unwrap();
    assert_eq!(parsed.format, "xlsx");
    assert_eq!(parsed.encoding, "UTF-8");
    assert_eq!(parsed.blank, 3, "{parsed:?}");
    assert_eq!(parsed.rows.len(), 0, "{parsed:?}");
    assert_eq!(
        parsed.columns,
        "Address;Tag;Type;Description;Device;Sheet;Symbol now;Comment now;Used in"
    );
}

#[test]
fn shared_inline_rich_and_whole_number_cells_read_and_hidden_rows_stay() {
    let shared = "<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
        <si><r><t>run </t></r><r><t>text</t></r></si>\
        <si><t>plain shared</t></si></sst>";
    let rows = format!(
        "{}<row r=\"2\"><c r=\"A2\" t=\"inlineStr\"><is><t>I 0.0</t></is></c>\
         <c r=\"B2\" t=\"inlineStr\"><is><r><t>Ri</t></r><r><t>ch</t></r></is></c>\
         <c r=\"C2\" t=\"inlineStr\"><is><t>BOOL</t></is></c>\
         <c r=\"D2\" t=\"s\"><v>0</v></c></row>\
         <row r=\"3\" hidden=\"1\"><c r=\"A3\" t=\"inlineStr\"><is><t>I 0.1</t></is></c>\
         <c r=\"B3\"><v>123</v></c>\
         <c r=\"C3\" t=\"inlineStr\"><is><t>BOOL</t></is></c>\
         <c r=\"D3\" t=\"s\"><v>1</v></c></row>\
         <row r=\"9\"></row>",
        header_row()
    );
    let bytes = workbook(
        &[("Notes", &sheet("<row r=\"1\"/>")), ("IO", &sheet(&rows))],
        Some(shared),
        None,
    );
    let parsed = parse(&bytes).unwrap();
    assert_eq!(parsed.rows.len(), 2, "{parsed:?}");
    assert_eq!(parsed.rows[0].tag, "Rich");
    assert_eq!(parsed.rows[0].comment, "run text");
    assert_eq!(parsed.rows[1].tag, "123");
    assert_eq!(parsed.rows[1].comment, "plain shared");
}

#[test]
fn typed_cells_refuse_the_row_and_say_enter_as_text() {
    let styles = "<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
        <cellXfs count=\"2\"><xf numFmtId=\"0\"/><xf numFmtId=\"14\"/></cellXfs></styleSheet>";
    let rows = format!(
        "{}<row r=\"2\"><c r=\"A2\" t=\"inlineStr\"><is><t>I 0.0</t></is></c>\
         <c r=\"B2\"><f>1+1</f><v>2</v></c>\
         <c r=\"C2\" t=\"inlineStr\"><is><t>BOOL</t></is></c>\
         <c r=\"D2\" t=\"inlineStr\"><is><t>x</t></is></c></row>\
         <row r=\"3\"><c r=\"A3\" t=\"inlineStr\"><is><t>I 0.1</t></is></c>\
         <c r=\"B3\" s=\"1\"><v>45000</v></c>\
         <c r=\"C3\" t=\"inlineStr\"><is><t>BOOL</t></is></c>\
         <c r=\"D3\" t=\"inlineStr\"><is><t>x</t></is></c></row>\
         <row r=\"4\"><c r=\"A4\" t=\"inlineStr\"><is><t>I 0.2</t></is></c>\
         <c r=\"B4\" t=\"e\"><v>#NAME?</v></c>\
         <c r=\"C4\" t=\"inlineStr\"><is><t>BOOL</t></is></c>\
         <c r=\"D4\" t=\"inlineStr\"><is><t>x</t></is></c></row>\
         <row r=\"5\"><c r=\"A5\" t=\"inlineStr\"><is><t>I 0.3</t></is></c>\
         <c r=\"B5\"><v>1.5</v></c>\
         <c r=\"C5\" t=\"inlineStr\"><is><t>BOOL</t></is></c>\
         <c r=\"D5\" t=\"inlineStr\"><is><t>x</t></is></c></row>\
         <row r=\"6\"><c r=\"A6\" t=\"inlineStr\"><is><t>I 0.4</t></is></c>\
         <c r=\"B6\" t=\"b\"><v>1</v></c>\
         <c r=\"C6\" t=\"inlineStr\"><is><t>BOOL</t></is></c>\
         <c r=\"D6\" t=\"inlineStr\"><is><t>x</t></is></c></row>",
        header_row()
    );
    let bytes = workbook(&[("IO", &sheet(&rows))], None, Some(styles));
    let error = parse(&bytes).unwrap_err();
    assert_eq!(error.errors.len(), 5, "{error}");
    let rows: Vec<usize> = error.errors.iter().map(|e| e.row).collect();
    assert_eq!(rows, [2, 3, 4, 5, 6], "{error}");
    let text = error.to_string();
    for needle in [
        "formula",
        "date",
        "error cell",
        "not a whole number",
        "boolean",
    ] {
        assert!(text.contains(needle), "{needle}: {text}");
    }
    assert!(text.contains("enter it as text"), "{text}");
    for e in &error.errors {
        assert_eq!(e.column, "Tag", "{e:?}");
    }
}

#[test]
fn several_sheets_need_the_template_name_and_otherwise_list_them() {
    let good = sheet(&format!(
        "{}<row r=\"2\"><c r=\"A2\" t=\"inlineStr\"><is><t>I 0.0</t></is></c>\
         <c r=\"B2\" t=\"inlineStr\"><is><t>Start</t></is></c>\
         <c r=\"C2\" t=\"inlineStr\"><is><t>BOOL</t></is></c>\
         <c r=\"D2\" t=\"inlineStr\"><is><t>x</t></is></c></row>",
        header_row()
    ));
    let bytes = workbook(
        &[("Notes", &sheet("<row r=\"1\"/>")), ("IO", &good)],
        None,
        None,
    );
    assert_eq!(parse(&bytes).unwrap().rows.len(), 1);
    let bytes = workbook(&[("One", &good), ("Two", &good)], None, None);
    let error = parse(&bytes).unwrap_err().to_string();
    assert!(error.contains("\"One\""), "{error}");
    assert!(error.contains("\"Two\""), "{error}");
    assert!(error.contains("IO"), "{error}");
}

#[test]
fn old_ods_xlsm_xlsb_encrypted_and_damaged_files_are_refused() {
    let ods = zipped(&[
        ("mimetype", "application/vnd.oasis.opendocument.spreadsheet"),
        ("content.xml", "<x/>"),
    ]);
    assert!(parse(&ods).unwrap_err().to_string().contains(".ods"));
    let xlsb = zipped(&[("xl/workbook.bin", "x")]);
    assert!(parse(&xlsb).unwrap_err().to_string().contains(".xlsb"));
    let xlsm = zipped(&[("xl/workbook.bin", "x"), ("xl/vbaProject.bin", "x")]);
    let error = parse(&xlsm).unwrap_err().to_string();
    assert!(
        error.contains(".xlsm") || error.contains(".xlsb"),
        "{error}"
    );
    let mut ole = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1".to_vec();
    ole.extend("EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes));
    assert!(refuse_ole(&ole).to_string().contains("encrypted"));
    let xls = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1rest".to_vec();
    assert!(refuse_ole(&xls).to_string().contains(".xls"));
    let damaged = parse(b"PK\x03\x04not a zip").unwrap_err().to_string();
    assert!(damaged.contains("damaged"), "{damaged}");
}

#[test]
fn a_zip_bomb_is_refused_before_unpacking() {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("xl/worksheets/sheet1.xml", options).unwrap();
    let chunk = vec![b'a'; 1024 * 1024];
    for _ in 0..65 {
        zip.write_all(&chunk).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    let error = parse(&bytes).unwrap_err().to_string();
    assert!(error.contains("too large"), "{error}");
}

#[test]
fn libreoffice_saved_invented_workbook_reads_back() {
    let bytes = include_bytes!("../../../tests/fixtures/io-invented-libreoffice.xlsx");
    let parsed = parse(bytes).unwrap();
    assert_eq!(parsed.format, "xlsx");
    assert_eq!(parsed.rows.len(), 3, "{parsed:?}");
    let got = |n: usize| {
        let r = &parsed.rows[n];
        (
            r.key.as_str(),
            r.tag.as_str(),
            r.comment.as_str(),
            r.device.as_str(),
            r.sheet.as_str(),
            r.data_type.as_str(),
        )
    };
    assert_eq!(got(0), ("I 0.0", "Start", "start button", "-B12", "7", ""));
    assert_eq!(got(1), ("I 0.1", "Stop", "a description", "", "", ""));
    assert_eq!(got(2), ("IW 2", "Level", "tank level", "-B13", "9", "INT"));
}

#[test]
fn libreoffice_saved_template_reads_back_with_its_blank_rows() {
    let bytes = include_bytes!("../../../tests/fixtures/io-template-libreoffice.xlsx");
    let parsed = parse(bytes).unwrap();
    assert_eq!(parsed.blank, 3, "{parsed:?}");
    assert_eq!(parsed.rows.len(), 0, "{parsed:?}");
    assert_eq!(parsed.columns, table::HEADER.join(";"));
}

/// Cells of inline text, each `(reference, text)`.
fn inline(cells: &[(&str, &str)]) -> String {
    cells
        .iter()
        .map(|(at, text)| format!("<c r=\"{at}\" t=\"inlineStr\"><is><t>{text}</t></is></c>"))
        .collect()
}

/// The error of a sheet of these rows, or the tags read.
fn read_rows(rows: &str, styles: Option<&str>) -> Result<Vec<String>, String> {
    match parse(&workbook(&[("IO", &sheet(rows))], None, styles)) {
        Ok(parsed) => Ok(parsed.rows.into_iter().map(|r| r.tag).collect()),
        Err(error) => Err(error.to_string()),
    }
}

#[test]
fn places_no_sheet_has_and_places_given_twice_are_damage() {
    let head = header_row();
    let row = |n: usize, cells: &[(&str, &str)]| format!("<row r=\"{n}\">{}</row>", inline(cells));
    let good = [("A2", "I 0.0"), ("B2", "Start"), ("C2", "BOOL")];
    let cases = [
        (head.replace("A1", "ZZZZZZZZZZZZZZZZ1"), "ZZZZZZZZZZZZZZZZ1"),
        (head.replace("A1", "XFE1"), "XFE1"),
        (format!("{head}{}", row(2, &[("A3", "I 0.0")])), "in row 2"),
        (
            format!("{head}{}", row(2, &[("A2", "I 0.0"), ("A2", "I 0.1")])),
            "two cells in column 1",
        ),
        (
            format!(
                "{head}{}{}",
                row(2, &good),
                row(2, &[("A2", "Q 0.0"), ("B2", "Stop"), ("C2", "BOOL")])
            ),
            "two rows 2",
        ),
        (format!("{head}{}", row(1_048_577, &[])), "row number"),
        (format!("{head}{}", row(0, &[])), "row number"),
    ];
    for (rows, needle) in cases {
        let error = read_rows(&rows, None).unwrap_err();
        assert!(
            error.contains("damaged") && error.contains(needle),
            "{needle}: {error}"
        );
    }
    let read = read_rows(&format!("{head}{}", row(2, &good)), None);
    assert_eq!(read.unwrap(), ["Start"]);
}

#[test]
fn text_past_the_headers_columns_is_refused_and_empty_cells_are_not() {
    let six = [
        ("A1", "Address"),
        ("B1", "Tag"),
        ("C1", "Type"),
        ("D1", "Description"),
        ("E1", "Device"),
        ("F1", "Sheet"),
    ];
    let rows = |extra: &str| {
        let good = inline(&[("A2", "I 0.0"), ("B2", "Start"), ("C2", "BOOL")]);
        format!(
            "<row r=\"1\">{}<c r=\"G1\"/></row><row r=\"2\">{good}{extra}</row>",
            inline(&six)
        )
    };
    for extra in [
        inline(&[("G2", "note")]),
        inline(&[("XFD2", "note")]),
        "<c r=\"H2\"><f>1+1</f><v>2</v></c>".to_owned(),
    ] {
        let error = read_rows(&rows(&extra), None).unwrap_err();
        assert!(error.contains("more than the 6 columns"), "{error}");
    }
    assert_eq!(read_rows(&rows("<c r=\"H2\"/>"), None).unwrap(), ["Start"]);
    let head = header_row().replace("</row>", &format!("{}</row>", inline(&[("ABC1", "Mine")])));
    let error = read_rows(&head, None).unwrap_err();
    assert!(error.contains("the header ends at column 9"), "{error}");
}

#[test]
fn a_month_or_minutes_alone_are_a_date_and_literal_text_is_not() {
    for (code, date) in [
        ("mmmm", true),
        ("m", true),
        ("[Red]mmm", true),
        ("yyyy", true),
        ("0", false),
        ("General", false),
        ("0\" mm\"", false),
        ("0\\m", false),
    ] {
        assert_eq!(styles::date_format(code), date, "{code}");
    }
}
