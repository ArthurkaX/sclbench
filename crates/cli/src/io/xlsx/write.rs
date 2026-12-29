//! Writes the strict IO template as a small `.xlsx` workbook: one `IO`
//! sheet, the header bold and frozen, the six fill columns formatted as
//! text (column style too, so it reaches below the last row), the reference
//! columns greyed, widths set, and a Type list validation per row.

use super::SHEET;
use crate::io::table::HEADER;

use std::io::{Cursor, Write};

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn col_letter(mut col: usize) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, (b'A' + (col % 26) as u8) as char);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    out
}

/// One template row for the writer: its nine fields and its address width.
pub struct TemplateRow {
    pub fields: [String; 9],
    pub ty: &'static str,
}

fn cell_inline(reference: &str, style: u8, value: &str) -> String {
    format!(
        "<c r=\"{reference}\" s=\"{style}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
        xml(value)
    )
}

/// The type names the validation list offers for a row's width.
fn choices(ty: &str) -> &'static str {
    match ty {
        "byte" => "BYTE,CHAR",
        "word" => "WORD,INT,S5TIME,DATE",
        "dword" => "DWORD,DINT,REAL,TIME,TOD,TIME_OF_DAY",
        _ => "BOOL",
    }
}

fn styles_xml() -> String {
    const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
<fonts count=\"3\">\
<font><sz val=\"11\"/><name val=\"Calibri\"/></font>\
<font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font>\
<font><sz val=\"11\"/><color rgb=\"FF808080\"/><name val=\"Calibri\"/></font>\
</fonts>\
<fills count=\"3\">\
<fill><patternFill patternType=\"none\"/></fill>\
<fill><patternFill patternType=\"gray125\"/></fill>\
<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFF2F2F2\"/><bgColor indexed=\"64\"/></patternFill></fill>\
</fills>\
<borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders>\
<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\
<cellXfs count=\"5\">\
<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>\
<xf numFmtId=\"49\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyNumberFormat=\"1\"/>\
<xf numFmtId=\"49\" fontId=\"1\" fillId=\"2\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyFill=\"1\" applyNumberFormat=\"1\"/>\
<xf numFmtId=\"49\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/>\
<xf numFmtId=\"49\" fontId=\"2\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\" applyFont=\"1\"/>\
</cellXfs>\
<cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>\
<dxfs count=\"0\"/><tableStyles count=\"0\" defaultTableStyle=\"TableStyleMedium2\" defaultPivotStyle=\"PivotStyleLight16\"/>\
</styleSheet>";
    XML.to_owned()
}

fn sheet_xml(rows: &[TemplateRow]) -> String {
    let widths = [12, 24, 10, 40, 14, 10, 20, 30, 24];
    let mut out = String::new();
    out.push_str(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
<sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/><selection pane=\"bottomLeft\" activeCell=\"A2\" sqref=\"A2\"/></sheetView></sheetViews>\
<cols>",
    );
    for (i, width) in widths.iter().enumerate() {
        let style = match i < 6 {
            true => "3",
            false => "4",
        };
        out.push_str(&format!(
            "<col min=\"{n}\" max=\"{n}\" width=\"{width}\" style=\"{style}\" customWidth=\"1\"/>",
            n = i + 1
        ));
    }
    out.push_str("</cols><sheetData>");
    // header
    out.push_str("<row r=\"1\">");
    for (i, name) in HEADER.iter().enumerate() {
        let style = match i < 6 {
            true => 1,
            false => 2,
        };
        out.push_str(&cell_inline(
            &format!("{}{}", col_letter(i), 1),
            style,
            name,
        ));
    }
    out.push_str("</row>");
    // data
    for (n, row) in rows.iter().enumerate() {
        let r = n + 2;
        out.push_str(&format!("<row r=\"{r}\">"));
        for (i, value) in row.fields.iter().enumerate() {
            let style = match i < 6 {
                true => 3,
                false => 4,
            };
            out.push_str(&cell_inline(
                &format!("{}{}", col_letter(i), r),
                style,
                value,
            ));
        }
        out.push_str("</row>");
    }
    out.push_str("</sheetData>");
    if !rows.is_empty() {
        out.push_str(&format!("<dataValidations count=\"{}\">", rows.len()));
        for (n, row) in rows.iter().enumerate() {
            let r = n + 2;
            let list = choices(row.ty);
            out.push_str(&format!(
                "<dataValidation type=\"list\" allowBlank=\"1\" showInputMessage=\"1\" \
                 showErrorMessage=\"1\" sqref=\"C{r}\"><formula1>\"{list}\"</formula1></dataValidation>"
            ));
        }
        out.push_str("</dataValidations>");
    }
    out.push_str("</worksheet>");
    out
}

fn workbook_xml() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
<sheets><sheet name=\"{SHEET}\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>"
    )
}

fn package() -> Vec<(String, String)> {
    vec![
        (
            "[Content_Types].xml".into(),
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
<Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\
<Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>\
</Types>"
                .into(),
        ),
        (
            "_rels/.rels".into(),
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
</Relationships>"
                .into(),
        ),
        ("xl/workbook.xml".into(), workbook_xml()),
        (
            "xl/_rels/workbook.xml.rels".into(),
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\
</Relationships>"
                .into(),
        ),
        ("xl/styles.xml".into(), styles_xml()),
        ("xl/worksheets/sheet1.xml".into(), String::new()),
    ]
}

/// Builds the `.xlsx` bytes of the template `rows`.
pub fn build(rows: &[TemplateRow]) -> Result<Vec<u8>, String> {
    let mut parts = package();
    if let Some(sheet) = parts
        .iter_mut()
        .find(|(name, _)| name == "xl/worksheets/sheet1.xml")
    {
        sheet.1 = sheet_xml(rows);
    }
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, text) in parts {
        zip.start_file(name.as_str(), options)
            .map_err(|e| e.to_string())?;
        zip.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    }
    let cursor = zip.finish().map_err(|e| e.to_string())?;
    Ok(cursor.into_inner())
}
