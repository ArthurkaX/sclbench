//! `sclbench io import`: the rows of an IO list become proposals for the
//! symbols at their addresses. The list is kept as an original (`check`
//! reads it again); a row's tag is the proposed name and its description
//! the comment, both from the list, the why naming the file and row. What
//! cannot be a proposal is reported, none of it silently. A row with no tag
//! and no description is one the user left empty in the template
//! `io template` wrote: it is counted as `blank`, not as a row that needs a
//! name, and no line of its own is printed (a template of 2000 addresses
//! would say nothing else).

use super::table::{self, Columns, Found, IoRow};
use crate::{
    exit::Failure,
    naming::{self, propose},
    project::{
        globals::{SYMBOLS, symbols},
        names::{Names, one_line},
        variables::scope,
    },
};
use sclbench_db::{NameSource, NameStatus, NewName};
use std::{collections::BTreeMap, path::Path};

/// The longest comment of a symbol, shortened to it.
const COMMENT: usize = 80;

/// What `io import` is told.
pub struct Request<'a> {
    pub file: &'a Path,
    pub folder: Option<&'a str>,
    /// `address=1,name=2,comment=3`, else the list's header says.
    pub columns: Option<&'a str>,
    /// Report what would be proposed; the project stays as it is.
    pub dry_run: bool,
    pub json: bool,
}

/// One line of the report.
#[derive(Debug, serde::Serialize)]
struct Line {
    kind: &'static str,
    row: usize,
    #[serde(skip_serializing_if = "String::is_empty")]
    address: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    tag: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    comment: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<i64>,
}

impl Line {
    fn of(kind: &'static str, row: &IoRow, detail: impl Into<String>) -> Self {
        Line {
            kind,
            row: row.line,
            address: row.key.clone(),
            tag: row.tag.clone(),
            comment: row.comment.clone(),
            detail: detail.into(),
            id: None,
        }
    }

    fn text(&self) -> String {
        let id = self.id.map(|id| format!("#{id}")).unwrap_or_default();
        let comment = match self.comment.is_empty() {
            true => String::new(),
            false => format!("// {}", self.comment),
        };
        [
            self.kind,
            &self.row.to_string(),
            &self.address,
            &self.tag,
            &comment,
            &self.detail,
            &id,
        ]
        .iter()
        .filter(|f| !f.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("\t")
    }
}

pub fn import(path: &Path, request: &Request<'_>) -> Result<(), Failure> {
    let bytes = std::fs::read(request.file)
        .map_err(|e| Failure::input(format!("{}: {e}", request.file.display())))?;
    let columns = request
        .columns
        .map(Columns::parse)
        .transpose()
        .map_err(Failure::input)?;
    let file = super::file_name(&request.file.display().to_string());
    let parsed = table::parse(&file, &bytes, columns)
        .map_err(|why| Failure::input(format!("{}: {why}", request.file.display())))?;
    let mut store = naming::open(path)?;
    let scope = scope(path, request.folder)?;
    let rows = store.names(None).map_err(naming::failure)?;
    let accepted = Names::of_rows(&rows, &scope.program, &[NameStatus::Accepted]);
    let known: BTreeMap<String, (String, String)> = symbols(&scope, &accepted)?
        .into_iter()
        .map(|s| (s.variable.var.clone(), (s.variable.name, s.comment)))
        .collect();
    if !request.dry_run {
        // columns told from the cells are kept as if given: the list reads
        // the same later whatever the rule that found them becomes
        let options =
            matches!(parsed.found, Found::Given | Found::Cells).then_some(parsed.columns.as_str());
        store
            .add_io_list(request.file, &bytes, options.unwrap_or(""))
            .map_err(naming::failure)?;
    }
    let mut lines = Vec::new();
    for skipped in &parsed.skipped {
        lines.push(Line {
            kind: "skipped",
            row: skipped.line,
            address: String::new(),
            tag: String::new(),
            comment: String::new(),
            detail: match skipped.text.is_empty() {
                true => skipped.reason.clone(),
                false => format!("{} [{}]", skipped.reason, skipped.text),
            },
            id: None,
        });
    }
    for duplicate in &parsed.duplicates {
        let same = if duplicate.same {
            "same tag and description"
        } else {
            "other tag or description"
        };
        lines.push(Line {
            kind: "duplicate",
            row: duplicate.line,
            address: duplicate.key.clone(),
            tag: String::new(),
            comment: String::new(),
            detail: format!(
                "address of row {} ({same}); this row left out",
                duplicate.first
            ),
            id: None,
        });
    }
    let mut scopes = BTreeMap::new();
    let mut blocks = BTreeMap::new();
    let mut lifts = BTreeMap::new();
    // a row the user left empty in a template is counted and named no
    // line: a template of 2000 addresses would say nothing else
    let mut blank = 0;
    for row in &parsed.rows {
        let (shown, current) = known
            .get(&row.key)
            .cloned()
            .unwrap_or_else(|| (row.key.clone(), String::new()));
        let comment: String = one_line(&row.comment)
            .unwrap_or_default()
            .chars()
            .take(COMMENT)
            .collect();
        if row.comment.chars().count() > COMMENT {
            let n = row.comment.chars().count();
            lines.push(Line::of(
                "truncated",
                row,
                format!("description of {n} characters cut to {COMMENT}; the why keeps it whole"),
            ));
        }
        if row.tag.is_empty() && row.comment.is_empty() {
            blank += 1;
            continue;
        }
        if shown != row.key && shown != row.tag {
            lines.push(Line::of(
                "conflict",
                row,
                format!(
                    "{} is named '{shown}' already; the list says '{}', nothing proposed",
                    row.key, row.tag
                ),
            ));
            continue;
        }
        if row.tag.is_empty() {
            lines.push(Line::of("name-needed", row, "the list gives no tag"));
            continue;
        }
        let var_ref = sclbench_db::VarRef {
            program: scope.program.clone(),
            block: SYMBOLS.to_owned(),
            var: row.key.clone(),
        };
        let at = &var_ref;
        let waiting = |same: bool| {
            rows.iter().filter(move |r| {
                r.status == NameStatus::Proposed
                    && r.var == *at
                    && (r.source == NameSource::IoTruth) == same
            })
        };
        if shown == row.tag && current == comment {
            lines.push(Line::of("already", row, "named so"));
            continue;
        }
        // the list's own proposals of this tag: the same type is the same
        // proposal, another one (a list read again with its type column)
        // is replaced by this row's
        let again: Vec<(i64, String)> = waiting(true)
            .filter(|r| r.name == row.tag && r.comment == comment)
            .map(|r| (r.id, r.data_type.clone()))
            .collect();
        let why = match row.comment.is_empty() {
            true => format!("IO list {file}:{}: {}", row.line, row.tag),
            false => format!("IO list {file}:{}: {} | {}", row.line, row.tag, row.comment),
        };
        let entry = propose::Entry {
            block: SYMBOLS.to_owned(),
            var: row.key.clone(),
            name: row.tag.clone(),
            why: why.clone(),
            comment: comment.clone(),
            folder: None,
            data_type: Some(row.data_type.clone()).filter(|t| !t.is_empty()),
        };
        let mut checked = propose::check_entry(
            path,
            request.folder,
            &entry,
            &rows,
            &mut scopes,
            &mut blocks,
            &mut lifts,
        );
        let mut note = String::new();
        if checked.is_err() && entry.data_type.is_some() {
            // a type another list gives an address its width does not hold
            // is left out, the name and comment stand
            let plain = propose::Entry {
                data_type: None,
                ..entry
            };
            checked = propose::check_entry(
                path,
                request.folder,
                &plain,
                &rows,
                &mut scopes,
                &mut blocks,
                &mut lifts,
            );
            note = format!("type {} left out", row.data_type);
        }
        let data_type = match checked {
            Ok((_, _, data_type, _)) => data_type,
            Err(reason) => {
                lines.push(Line::of("name-needed", row, reason));
                continue;
            }
        };
        if again.iter().any(|(_, ty)| *ty == data_type) {
            lines.push(Line::of("already", row, "proposed so"));
            continue;
        }
        let replaced: Vec<i64> = again.iter().map(|(id, _)| *id).collect();
        let beside = waiting(false)
            .map(|r| format!("#{} {}", r.id, r.name))
            .collect::<Vec<_>>();
        let mut detail = note;
        if !beside.is_empty() {
            detail += &format!("also waiting: {}", beside.join(", "));
        }
        let mut line = Line::of("proposed", row, detail);
        line.comment = comment.clone();
        if request.dry_run {
            line.kind = "would-propose";
        } else {
            let new = NewName {
                var: &var_ref,
                name: &row.tag,
                comment: &comment,
                why: &why,
                source: NameSource::IoTruth,
                data_type: &data_type,
            };
            let id = match replaced.is_empty() {
                true => store.propose(&new),
                false => store.supersede(&new, &replaced),
            };
            line.id = Some(id.map_err(naming::failure)?);
        }
        lines.push(line);
    }
    lines.sort_by_key(|l| l.row);
    report(request, &file, &parsed, blank, &lines)
}

/// The columns as the summary names them: told from the cells, it says so
/// and gives the line that reads the list the same way.
fn columns_text(parsed: &table::Parsed) -> String {
    match parsed.found {
        Found::Cells => format!(
            "{}, found from the cells (no header row; --sheet-cols {} gives them)",
            parsed.columns, parsed.columns
        ),
        _ => parsed.columns.clone(),
    }
}

fn report(
    request: &Request<'_>,
    file: &str,
    parsed: &table::Parsed,
    blank: usize,
    lines: &[Line],
) -> Result<(), Failure> {
    let count = |kind: &str| lines.iter().filter(|l| l.kind == kind).count();
    let proposed = count("proposed") + count("would-propose");
    let verb = if request.dry_run {
        "would propose"
    } else {
        "proposed"
    };
    let summary = format!(
        "{file}: {} IO rows ({} {}, {}), {verb} {proposed}, already {}, name needed {}, left blank {}, conflicts {}, duplicates {}, skipped {}, truncated {}, blocks left out {}",
        parsed.rows.len() + parsed.duplicates.len(),
        parsed.format,
        parsed.encoding,
        columns_text(parsed),
        count("already"),
        count("name-needed"),
        blank,
        count("conflict"),
        count("duplicate"),
        count("skipped"),
        count("truncated"),
        parsed.blocks,
    );
    if request.json {
        return outln!(
            "{}",
            serde_json::json!({
                "file": file, "format": parsed.format, "encoding": parsed.encoding,
                "columns": parsed.columns, "columns_from": parsed.found.code(), "dry_run": request.dry_run,
                "rows": parsed.rows.len() + parsed.duplicates.len(),
                "blocks_left_out": parsed.blocks,
                "counts": {
                    "proposed": proposed, "already": count("already"),
                    "name_needed": count("name-needed"), "blank": blank,
                    "conflicts": count("conflict"),
                    "duplicates": count("duplicate"), "skipped": count("skipped"),
                    "truncated": count("truncated"),
                },
                "lines": lines,
            })
        );
    }
    for line in lines {
        outln!("{}", line.text())?;
    }
    outln!("{summary}")
}

#[cfg(test)]
mod tests {
    use super::{COMMENT, Line};
    use crate::io::table::IoRow;

    #[test]
    fn a_report_line_names_what_it_found() {
        let row = IoRow {
            line: 7,
            key: "I 0.1".into(),
            tag: "Start".into(),
            comment: "start button".into(),
            data_type: String::new(),
        };
        let mut line = Line::of("proposed", &row, "");
        line.id = Some(12);
        assert_eq!(
            line.text(),
            "proposed\t7\tI 0.1\tStart\t// start button\t#12"
        );
        assert_eq!(COMMENT, 80);
    }
}
