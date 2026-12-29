//! Reads the one sheet of an `.xlsx` workbook into the shared strict table
//! check: strings (shared, inline, rich text) become text cells; a date,
//! formula, error, boolean or non-whole number in a fill column is a row
//! error saying to enter it as text.

use super::styles::{Styles, attr};
use super::{Archive, SHEET, entry_text, file_error};
use crate::io::table::{self, HEADER, ParseError, Parsed, RowError};
use roxmltree::{Document, Node};
use std::collections::{BTreeMap, BTreeSet};

const MAX_XML: usize = 16 * 1024 * 1024;
const MAX_SMALL: usize = 2 * 1024 * 1024;

pub(super) fn read_workbook(archive: &mut Archive<'_>) -> Result<Parsed, ParseError> {
    let workbook = entry_text(archive, "xl/workbook.xml", MAX_XML)?
        .ok_or_else(|| file_error("not an .xlsx workbook: xl/workbook.xml is missing"))?;
    let sheets = sheets(&workbook, archive)?;
    let chosen = choose_sheet(&sheets)?;
    let target = &chosen.1;
    let sheet = entry_text(archive, target, MAX_XML)?.ok_or_else(|| {
        file_error(format!(
            "the workbook is damaged: sheet \"{}\" has no part {target}",
            chosen.0
        ))
    })?;
    let shared = match entry_text(archive, "xl/sharedStrings.xml", MAX_XML)? {
        Some(xml) => shared_strings(&xml)?,
        None => Vec::new(),
    };
    let styles = match entry_text(archive, "xl/styles.xml", MAX_SMALL)? {
        Some(xml) => Styles::parse(&xml),
        None => Styles::default(),
    };
    let (header, rows, cell_errors) = sheet_grid(&sheet, &shared, &styles)?;
    let grid = table::parse_grid(&header, 1, &rows, "UTF-8", "xlsx", false);
    match (grid, cell_errors.is_empty()) {
        (Ok(parsed), true) => Ok(parsed),
        (Ok(_), false) => Err(ParseError {
            errors: cell_errors,
        }),
        (Err(error), true) => Err(error),
        (Err(mut error), false) => {
            error.errors.extend(cell_errors);
            error
                .errors
                .sort_by_key(|e| (e.row, column_rank(&e.column)));
            Err(error)
        }
    }
}

fn column_rank(column: &str) -> usize {
    HEADER
        .iter()
        .position(|h| *h == column)
        .unwrap_or(HEADER.len() + 1)
}

/// The workbook's sheets in workbook order: `(name, part path)`.
fn sheets(workbook: &str, archive: &mut Archive<'_>) -> Result<Vec<(String, String)>, ParseError> {
    let doc = Document::parse(workbook)
        .map_err(|e| file_error(format!("xl/workbook.xml is damaged: {e}")))?;
    let rels = match entry_text(archive, "xl/_rels/workbook.xml.rels", MAX_SMALL)? {
        Some(xml) => {
            let doc = Document::parse(&xml)
                .map_err(|e| file_error(format!("workbook relationships are damaged: {e}")))?;
            let mut map = BTreeMap::new();
            for rel in doc.descendants().filter(|n| n.is_element()) {
                if rel.tag_name().name() == "Relationship"
                    && let (Some(id), Some(target)) = (attr(rel, "Id"), attr(rel, "Target"))
                {
                    map.insert(id.to_owned(), resolve_target(target));
                }
            }
            map
        }
        None => BTreeMap::new(),
    };
    let mut out = Vec::new();
    for sheet in doc
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "sheet")
    {
        let name = attr(sheet, "name").unwrap_or("").to_owned();
        let id = attr(sheet, "id").unwrap_or("");
        let target = rels.get(id).cloned().ok_or_else(|| {
            file_error(format!(
                "the workbook is damaged: sheet \"{name}\" has no worksheet relationship"
            ))
        })?;
        out.push((name, target));
    }
    if out.is_empty() {
        return Err(file_error("the workbook has no sheets"));
    }
    Ok(out)
}

fn resolve_target(target: &str) -> String {
    let target = target.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    let joined = parts.join("/");
    match joined.starts_with("xl/") {
        true => joined,
        false => format!("xl/{joined}"),
    }
}

/// The only sheet, or the one named as the template names it; else the error
/// lists the sheet names.
fn choose_sheet(sheets: &[(String, String)]) -> Result<&(String, String), ParseError> {
    if sheets.len() == 1 {
        return Ok(&sheets[0]);
    }
    if let Some(found) = sheets.iter().find(|(name, _)| name == SHEET) {
        return Ok(found);
    }
    let names = sheets
        .iter()
        .map(|(name, _)| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(", ");
    Err(file_error(format!(
        "the workbook has {} sheets ({names}); use one sheet, or name the IO sheet \"{SHEET}\"",
        sheets.len()
    )))
}

fn shared_strings(xml: &str) -> Result<Vec<String>, ParseError> {
    let doc = Document::parse(xml)
        .map_err(|e| file_error(format!("xl/sharedStrings.xml is damaged: {e}")))?;
    Ok(doc
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "si")
        .map(rich_text)
        .collect())
}

/// Text of a shared string or inline string: `<t>` and rich runs `<r><t>`,
/// with phonetic runs ignored.
fn rich_text(node: Node<'_, '_>) -> String {
    let mut out = String::new();
    for child in node.children().filter(|n| n.is_element()) {
        match child.tag_name().name() {
            "t" => out.push_str(&text_of(child)),
            "r" => {
                for t in child
                    .children()
                    .filter(|n| n.is_element() && n.tag_name().name() == "t")
                {
                    out.push_str(&text_of(t));
                }
            }
            _ => {}
        }
    }
    out
}

fn text_of(node: Node<'_, '_>) -> String {
    node.children().filter_map(|c| c.text()).collect()
}

fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children()
        .find(|n| n.is_element() && n.tag_name().name() == name)
}

/// Excel's last row and its number of columns (`XFD`).
const MAX_ROW: usize = 1_048_576;
const MAX_COLUMNS: usize = 16_384;

/// The column (from 0) and row of a cell reference such as `B12`; `None` for
/// what no sheet of Excel has.
fn cell_place(reference: &str) -> Option<(usize, usize)> {
    let digits = reference.find(|c: char| !c.is_ascii_alphabetic())?;
    let (letters, row) = reference.split_at(digits);
    if !(1..=3).contains(&letters.len()) {
        return None;
    }
    let column = letters
        .to_ascii_uppercase()
        .bytes()
        .fold(0, |sum, c| sum * 26 + usize::from(c - b'A' + 1));
    (column <= MAX_COLUMNS).then_some((column - 1, row_number(row)?))
}

fn row_number(text: &str) -> Option<usize> {
    let row = text.parse().ok()?;
    (1..=MAX_ROW).contains(&row).then_some(row)
}

/// The row's number: as written, else the one after the row before it. Two
/// rows of one number would silently leave one of them out.
fn place_row(
    row: Node<'_, '_>,
    last: usize,
    seen: &mut BTreeSet<usize>,
) -> Result<usize, ParseError> {
    let number = match attr(row, "r") {
        Some(text) => row_number(text)
            .ok_or_else(|| file_error(format!("the worksheet is damaged: row number {text:?}")))?,
        None => last + 1,
    };
    match seen.insert(number) {
        true => Ok(number),
        false => Err(file_error(format!(
            "the worksheet is damaged: it has two rows {number}"
        ))),
    }
}

/// The cell's column, checked the same way within its row.
fn place_cell(
    cell: Node<'_, '_>,
    row: usize,
    next: usize,
    seen: &mut BTreeSet<usize>,
) -> Result<usize, ParseError> {
    let column = match attr(cell, "r") {
        Some(text) => cell_place(text)
            .filter(|(_, of)| *of == row)
            .map(|(column, _)| column)
            .ok_or_else(|| {
                file_error(format!(
                    "the worksheet is damaged: cell reference {text:?} in row {row}"
                ))
            })?,
        None => next,
    };
    match seen.insert(column) {
        true => Ok(column),
        false => Err(file_error(format!(
            "the worksheet is damaged: row {row} has two cells in column {}",
            column + 1
        ))),
    }
}

enum Cell {
    Text(String),
    Problem(String),
}

fn full_number(text: &str) -> Option<String> {
    let value = text.trim();
    if value.is_empty() {
        return Some(String::new());
    }
    // An integer as Excel wrote it (a whole number taken as written).
    if value
        .strip_prefix('-')
        .unwrap_or(value)
        .bytes()
        .all(|b| b.is_ascii_digit())
    {
        return Some(value.to_owned());
    }
    let number = value.parse::<f64>().ok()?;
    (number.is_finite() && number.fract() == 0.0 && number.abs() < 9.0e15)
        .then(|| format!("{number:.0}"))
}

fn cell_value(cell: Node<'_, '_>, shared: &[String], styles: &Styles) -> Cell {
    if child(cell, "f").is_some() {
        return Cell::Problem(
            "a formula cell; enter it as text (the template formats these columns as text)".into(),
        );
    }
    let kind = attr(cell, "t").unwrap_or("n");
    let value = child(cell, "v").map(text_of).unwrap_or_default();
    match kind {
        "s" => match value.trim().parse::<usize>() {
            Ok(index) => match shared.get(index) {
                Some(text) => Cell::Text(text.clone()),
                None => Cell::Problem(format!(
                    "a shared string index {index} is missing from the workbook (damaged file)"
                )),
            },
            Err(_) => Cell::Problem("a shared string index is not a number (damaged file)".into()),
        },
        "inlineStr" => Cell::Text(child(cell, "is").map(rich_text).unwrap_or_default()),
        "str" => Cell::Text(value),
        "b" => Cell::Problem("a boolean cell; enter it as text".into()),
        "e" => Cell::Problem(format!("an error cell ({value}); enter it as text")),
        "d" => Cell::Problem("a date cell; enter it as text".into()),
        "n" => {
            if value.trim().is_empty() {
                return Cell::Text(String::new());
            }
            if styles.is_date(attr(cell, "s")) {
                return Cell::Problem("a date cell; enter it as text".into());
            }
            match full_number(&value) {
                Some(text) => Cell::Text(text),
                None => {
                    Cell::Problem("a number that is not a whole number; enter it as text".into())
                }
            }
        }
        _ => Cell::Problem("a cell that is not text; enter it as text".into()),
    }
}

type Grid = (Vec<String>, Vec<(usize, Vec<String>)>, Vec<RowError>);

/// Reads the chosen sheet: header row 1, data rows by their spreadsheet row
/// number (hidden rows too), and the typed-cell errors of the fill columns.
fn sheet_grid(xml: &str, shared: &[String], styles: &Styles) -> Result<Grid, ParseError> {
    let doc =
        Document::parse(xml).map_err(|e| file_error(format!("the worksheet is damaged: {e}")))?;
    let Some(sheet_data) = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "sheetData")
    else {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    };
    let mut header: Vec<String> = Vec::new();
    let mut rows = BTreeMap::<usize, Vec<String>>::new();
    let mut errors = Vec::new();
    let mut last_row = 0usize;
    let mut seen_rows = BTreeSet::new();
    let mut width = HEADER.len();
    for row in sheet_data
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "row")
    {
        let row_no = place_row(row, last_row, &mut seen_rows)?;
        last_row = row_no;
        let mut values: Vec<String> = Vec::new();
        let mut next_col = 0usize;
        let mut seen_cells = BTreeSet::new();
        for cell in row
            .children()
            .filter(|n| n.is_element() && n.tag_name().name() == "c")
        {
            let col = place_cell(cell, row_no, next_col, &mut seen_cells)?;
            next_col = col + 1;
            if row_no != 1 && (6..width).contains(&col) {
                // reference columns are ignored on import
                continue;
            }
            // one place past the header's columns stands for all of them: the
            // table check refuses text there
            let past = col >= width;
            let col = col.min(width);
            let value = match cell_value(cell, shared, styles) {
                Cell::Text(text) if past && text.trim().is_empty() => continue,
                Cell::Text(text) => text,
                Cell::Problem(_) if past => "?".to_owned(),
                Cell::Problem(reason) => {
                    errors.push(RowError {
                        row: row_no,
                        column: header_column(col),
                        reason,
                    });
                    String::new()
                }
            };
            if values.len() <= col {
                values.resize(col + 1, String::new());
            }
            if col >= 6 || !value.is_empty() || !values[col].is_empty() {
                values[col] = value;
            }
        }
        if row_no == 1 {
            let named = values.iter().rposition(|v| !v.trim().is_empty());
            width = named.map_or(0, |n| n + 1).clamp(6, HEADER.len());
            header = values;
        } else if values.iter().any(|v| !v.is_empty()) {
            rows.insert(row_no, values);
        }
    }
    let data: Vec<(usize, Vec<String>)> = rows.into_iter().collect();
    Ok((header, data, errors))
}

fn header_column(col: usize) -> String {
    HEADER
        .get(col)
        .map(|h| (*h).to_owned())
        .unwrap_or_else(|| format!("column {}", col + 1))
}
