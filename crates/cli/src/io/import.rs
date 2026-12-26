//! `sclbench io import`: the rows of an IO list become proposals for the
//! symbols at their addresses. The list is kept as an original (`check`
//! reads it again); a row's tag is the proposed name and its description
//! the comment, both from the list, the why naming the file and row. What
//! cannot be a proposal is reported, none of it silently. A row with no tag
//! and no description is one the user left empty in the template
//! `io template` wrote: it is counted as `blank`, not as a row that needs a
//! name, and no line of its own is printed (a template of 2000 addresses
//! would say nothing else). An address that differs from the program's
//! spelling only by the peripheral area (`PIW 256` against `IW 256`) names
//! the program's address. A width split (`ID 120` against `IW 120` + `IW 122`,
//! `I 120.0` against `IW 120`) keeps the row's own address, so a bit's tag
//! never becomes the name of the whole word; the report and the JSON say
//! which program addresses it covers or is covered by.

use super::{
    address::{MatchRule, Span},
    table::{self, Columns, Found, IoRow},
};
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
    /// The program's address(es) when a rule (not the same spelling) matched;
    /// a width split keeps the row's own address and lists them here.
    #[serde(skip_serializing_if = "String::is_empty")]
    matched: String,
    /// The rule's key (`peripheral`, `width_split`, ...), when one matched;
    /// several addresses are joined by `, ` when their rules differ.
    #[serde(skip_serializing_if = "String::is_empty")]
    rule: String,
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
            matched: String::new(),
            rule: String::new(),
            id: None,
        }
    }

    /// Notes the program address(es), rule and relation a row's address
    /// matched by.
    fn with_match(mut self, note: Option<MatchNote>) -> Self {
        if let Some(note) = note {
            self.matched = note.matched;
            self.rule = note.rule;
            if self.detail.is_empty() {
                self.detail = note.text;
            } else {
                self.detail = format!("{}; {}", self.detail, note.text);
            }
        }
        self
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
    if parsed.rows.is_empty() {
        let mut why = format!(
            "{}: no IO rows read ({} format, columns {}, {} skipped, {} blocks left out)",
            request.file.display(),
            parsed.format,
            parsed.columns,
            parsed.skipped.len(),
            parsed.blocks
        );
        why += match request.columns {
            Some(_) => {
                ": --sheet-cols did not match the file: check the column numbers and the format"
            }
            None => ": no row names an IO address (not an IO list or a STEP 7 symbol table export)",
        };
        return Err(Failure::input(why));
    }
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
    let mut lines = collect_skip_and_dup_lines(&parsed);
    let mut cx = RowCtx {
        path,
        file: &file,
        request,
        scope: &scope,
        rows: &rows,
        known: &known,
        store: &mut store,
        scopes: BTreeMap::new(),
        blocks: BTreeMap::new(),
        lifts: BTreeMap::new(),
        lines: &mut lines,
        blank: 0,
    };
    for row in &parsed.rows {
        apply_io_row(&mut cx, row)?;
    }
    let blank = cx.blank;
    lines.sort_by_key(|l| l.row);
    report(request, &file, &parsed, blank, &lines)
}

fn collect_skip_and_dup_lines(parsed: &table::Parsed) -> Vec<Line> {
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
            matched: String::new(),
            rule: String::new(),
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
            matched: String::new(),
            rule: String::new(),
            id: None,
        });
    }
    lines
}

struct RowCtx<'a> {
    path: &'a Path,
    file: &'a str,
    request: &'a Request<'a>,
    scope: &'a crate::project::core::variable::Scope,
    rows: &'a [sclbench_db::NameRow],
    known: &'a BTreeMap<String, (String, String)>,
    store: &'a mut sclbench_db::Store,
    scopes: BTreeMap<Option<String>, crate::project::core::variable::Scope>,
    blocks: BTreeMap<(String, String), propose::Block>,
    lifts: BTreeMap<String, crate::project::lift_check::Loaded>,
    lines: &'a mut Vec<Line>,
    blank: usize,
}

/// A program address in a width split of the row's address, with which way
/// the coverage goes (`row_covers`: the row's address is the wider one).
struct Split {
    key: String,
    rule: MatchRule,
    row_covers: bool,
}

/// What the report says about a match: the program address(es) and rule(s)
/// for the JSON fields, the human text for the detail line.
struct MatchNote {
    matched: String,
    rule: String,
    text: String,
}

impl MatchNote {
    /// A same-shape match (`Exact` or `Peripheral`): the row moves to the
    /// program's address.
    fn retarget(target: &str, rule: MatchRule) -> Self {
        Self {
            matched: target.to_owned(),
            rule: rule.key().to_owned(),
            text: format!("matched {target} by {}", rule.label()),
        }
    }

    /// A width split: the row keeps its own address, the program
    /// addresses it covers or is covered by stay listed.
    fn split(row_key: &str, splits: &[Split]) -> Self {
        let mut rules: Vec<&'static str> = Vec::new();
        for s in splits {
            let key = s.rule.key();
            if !rules.contains(&key) {
                rules.push(key);
            }
        }
        let text = splits
            .iter()
            .map(|s| {
                let relation = match s.row_covers {
                    true => "covers",
                    false => "is covered by",
                };
                format!("{relation} {} ({})", s.key, s.rule.label())
            })
            .collect::<Vec<_>>()
            .join("; ");
        Self {
            matched: splits
                .iter()
                .map(|s| s.key.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            rule: rules.join(", "),
            text: format!("list {row_key} {text}; tag stays at {row_key}"),
        }
    }
}

/// The program address a list row names, and the rule that matched it.
enum Target {
    /// The same key, or no program address matched: keep the list's key.
    Same(String),
    /// The same shape in the peripheral area: another spelling of it.
    Matched(String, MatchRule),
    /// A width split: keep the row's own address and list the program
    /// addresses it covers or is covered by.
    Split(Vec<Split>),
    /// More than one same-shape match, so one tag cannot name them.
    Ambiguous(Vec<(String, MatchRule)>),
}

fn resolve_target(row_key: &str, known: &BTreeMap<String, (String, String)>) -> Target {
    if known.contains_key(row_key) {
        return Target::Same(row_key.to_owned());
    }
    let Some(span) = Span::of(row_key) else {
        return Target::Same(row_key.to_owned());
    };
    let mut same_shape = Vec::new();
    let mut splits = Vec::new();
    let mut all = Vec::new();
    for key in known.keys() {
        let Some(other) = Span::of(key) else {
            continue;
        };
        if let Some(rule) = span.matched(&other) {
            all.push((key.clone(), rule));
            if matches!(rule, MatchRule::Exact | MatchRule::Peripheral) {
                same_shape.push((key.clone(), rule));
            } else {
                splits.push(Split {
                    key: key.clone(),
                    rule,
                    row_covers: span.covers(&other),
                });
            }
        }
    }
    match same_shape.len() {
        1 => {
            let (key, rule) = same_shape.remove(0);
            Target::Matched(key, rule)
        }
        0 if !splits.is_empty() => Target::Split(splits),
        0 => Target::Same(row_key.to_owned()),
        _ => Target::Ambiguous(all),
    }
}

fn apply_io_row(cx: &mut RowCtx<'_>, row: &IoRow) -> Result<(), Failure> {
    let (path, file, request, scope, rows, known) =
        (cx.path, cx.file, cx.request, cx.scope, cx.rows, cx.known);
    let comment: String = one_line(&row.comment)
        .unwrap_or_default()
        .chars()
        .take(COMMENT)
        .collect();
    if row.comment.chars().count() > COMMENT {
        let n = row.comment.chars().count();
        cx.lines.push(Line::of(
            "truncated",
            row,
            format!("description of {n} characters cut to {COMMENT}; the why keeps it whole"),
        ));
    }
    if row.tag.is_empty() && row.comment.is_empty() {
        cx.blank += 1;
        return Ok(());
    }
    let (target, matched) = match resolve_target(&row.key, known) {
        Target::Same(key) => (key, None),
        Target::Matched(key, rule) => {
            let note = MatchNote::retarget(&key, rule);
            (key, Some(note))
        }
        Target::Split(splits) => {
            let note = MatchNote::split(&row.key, &splits);
            (row.key.clone(), Some(note))
        }
        Target::Ambiguous(all) => {
            let list = all
                .iter()
                .map(|(key, rule)| format!("{key} ({})", rule.label()))
                .collect::<Vec<_>>()
                .join(", ");
            cx.lines.push(Line::of(
                "name-needed",
                row,
                format!("matches {list}; one row cannot name more than one address"),
            ));
            return Ok(());
        }
    };
    let (shown, current) = known
        .get(&target)
        .cloned()
        .unwrap_or_else(|| (target.clone(), String::new()));
    if shown != target && shown != row.tag {
        let line = Line::of(
            "conflict",
            row,
            format!(
                "{} is named '{shown}' already; the list says '{}', nothing proposed",
                target, row.tag
            ),
        )
        .with_match(matched);
        cx.lines.push(line);
        return Ok(());
    }
    if row.tag.is_empty() {
        cx.lines
            .push(Line::of("name-needed", row, "the list gives no tag").with_match(matched));
        return Ok(());
    }
    let var_ref = sclbench_db::VarRef {
        program: scope.program.clone(),
        block: SYMBOLS.to_owned(),
        var: target.clone(),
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
        cx.lines
            .push(Line::of("already", row, "named so").with_match(matched));
        return Ok(());
    }
    // the list's own proposals of this tag: the same type is the same
    // proposal, another one (a list read again with its type column)
    // is replaced by this row's
    let again: Vec<(i64, String)> = waiting(true)
        .filter(|r| r.name == row.tag && r.comment == comment)
        .map(|r| (r.id, r.data_type.clone()))
        .collect();
    let mut why = match row.comment.is_empty() {
        true => format!("IO list {file}:{}: {}", row.line, row.tag),
        false => format!("IO list {file}:{}: {} | {}", row.line, row.tag, row.comment),
    };
    if let Some(note) = &matched {
        why += &format!("; {}", note.text);
    }
    let entry = propose::Entry {
        block: SYMBOLS.to_owned(),
        var: target.clone(),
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
        rows,
        &mut cx.scopes,
        &mut cx.blocks,
        &mut cx.lifts,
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
            rows,
            &mut cx.scopes,
            &mut cx.blocks,
            &mut cx.lifts,
        );
        note = format!("type {} left out", row.data_type);
    }
    let data_type = match checked {
        Ok(propose::CheckedEntry { data_type, .. }) => data_type,
        Err(reason) => {
            cx.lines
                .push(Line::of("name-needed", row, reason).with_match(matched));
            return Ok(());
        }
    };
    if again.iter().any(|(_, ty)| *ty == data_type) {
        cx.lines
            .push(Line::of("already", row, "proposed so").with_match(matched));
        return Ok(());
    }
    let replaced: Vec<i64> = again.iter().map(|(id, _)| *id).collect();
    let beside = waiting(false)
        .map(|r| format!("#{} {}", r.id, r.name))
        .collect::<Vec<_>>();
    let mut parts = Vec::new();
    if !note.is_empty() {
        parts.push(note);
    }
    if !beside.is_empty() {
        parts.push(format!("also waiting: {}", beside.join(", ")));
    }
    let detail = parts.join("; ");
    let mut line = Line::of("proposed", row, detail).with_match(matched);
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
            true => cx.store.propose(&new),
            false => cx.store.supersede(&new, &replaced),
        };
        line.id = Some(id.map_err(naming::failure)?);
    }
    cx.lines.push(line);
    Ok(())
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
