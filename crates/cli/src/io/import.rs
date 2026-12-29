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
    table::{self, IoRow},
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
    device: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    sheet: String,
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
            device: row.device.clone(),
            sheet: row.sheet.clone(),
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
    let file = super::file_name(&request.file.display().to_string());
    let parsed = match super::read::read(&file, &bytes) {
        Ok(parsed) => parsed,
        Err(error) => {
            if request.json {
                outln!(
                    "{}",
                    serde_json::to_string(&error.errors)
                        .map_err(|e| Failure::input(e.to_string()))?
                )?;
                return Err(Failure::input_reported());
            }
            return Err(Failure::input(format!(
                "{}: {error}",
                request.file.display()
            )));
        }
    };
    if parsed.rows.is_empty() && parsed.blank == 0 {
        return Err(Failure::input(format!(
            "{}: no IO rows read ({} format, columns {}, {} skipped, {} blocks left out): no row names an IO address",
            request.file.display(),
            parsed.format,
            parsed.columns,
            parsed.skipped.len(),
            parsed.blocks
        )));
    }
    let mut store = naming::open(path)?;
    let scope = scope(path, request.folder)?;
    let rows = store.names(None).map_err(naming::failure)?;
    let accepted = Names::of_rows(&rows, &scope.program, &[NameStatus::Accepted]);
    let known: BTreeMap<String, (String, String)> = symbols(&scope, &accepted)?
        .into_iter()
        .map(|s| (s.variable.var.clone(), (s.variable.name, s.comment)))
        .collect();
    // Proposals an earlier list made for these addresses are superseded by
    // this list's rows, so the older list is not a conflict with this one.
    let mut targets = std::collections::BTreeSet::new();
    for row in &parsed.rows {
        match resolve_target(&row.key, &known) {
            Target::Same(key) | Target::Matched(key, _) => {
                targets.insert(key);
            }
            Target::Split(_) => {
                targets.insert(row.key.clone());
            }
            Target::Ambiguous(_) => {}
        }
    }
    let check_rows: Vec<sclbench_db::NameRow> = rows
        .iter()
        .filter(|row| {
            !(row.status == NameStatus::Proposed
                && row.source == NameSource::IoTruth
                && row.var.program == scope.program
                && row.var.block == SYMBOLS
                && targets.contains(&row.var.var))
        })
        .cloned()
        .collect();
    if !request.dry_run {
        store
            .add_io_list(request.file, &bytes, "")
            .map_err(naming::failure)?;
    }
    let mut lines = collect_skip_and_dup_lines(&parsed);
    let mut cx = RowCtx {
        path,
        file: &file,
        request,
        scope: &scope,
        rows: &rows,
        check_rows: &check_rows,
        known: &known,
        store: &mut store,
        scopes: BTreeMap::new(),
        blocks: BTreeMap::new(),
        lifts: BTreeMap::new(),
        lines: &mut lines,
    };
    for row in &parsed.rows {
        apply_io_row(&mut cx, row)?;
    }
    lines.sort_by_key(|l| l.row);
    report(request, &file, &parsed, &lines)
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
            device: String::new(),
            sheet: String::new(),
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
            device: String::new(),
            sheet: String::new(),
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
    check_rows: &'a [sclbench_db::NameRow],
    known: &'a BTreeMap<String, (String, String)>,
    store: &'a mut sclbench_db::Store,
    scopes: BTreeMap<Option<String>, crate::project::core::variable::Scope>,
    blocks: BTreeMap<(String, String), propose::Block>,
    lifts: BTreeMap<String, crate::project::lift_check::Loaded>,
    lines: &'a mut Vec<Line>,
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
    let (path, file, request, scope, rows, check_rows, known) = (
        cx.path,
        cx.file,
        cx.request,
        cx.scope,
        cx.rows,
        cx.check_rows,
        cx.known,
    );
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
    let var_ref = sclbench_db::VarRef {
        program: scope.program.clone(),
        block: SYMBOLS.to_owned(),
        var: target.clone(),
    };
    if row.tag.is_empty() {
        // Names nothing: it only gives a description, not a conflict.
        let known_target = known.contains_key(&target);
        let own: Vec<(i64, String, String, String)> = rows
            .iter()
            .filter(|r| {
                r.status == NameStatus::Proposed
                    && r.var.program == scope.program
                    && r.var.block == SYMBOLS
                    && r.var.var == target
                    && r.source == NameSource::IoTruth
            })
            .map(|r| (r.id, r.name.clone(), r.comment.clone(), r.data_type.clone()))
            .collect();
        if !known_target {
            cx.lines.push(
                Line::of(
                    "description",
                    row,
                    "description for an address no symbol in the code uses",
                )
                .with_match(matched),
            );
            return Ok(());
        }
        if current == comment {
            cx.lines.push(
                Line::of("description", row, "description already there").with_match(matched),
            );
            return Ok(());
        }
        let mut why = format!(
            "IO list {file}:{}: description {}",
            row.line,
            match row.comment.is_empty() {
                true => "",
                false => row.comment.as_str(),
            }
        );
        if !row.device.is_empty() {
            why += &format!("; device {:?}", row.device);
        }
        if !row.sheet.is_empty() {
            why += &format!("; sheet {:?}", row.sheet);
        }
        if let Some(note) = &matched {
            why += &format!("; {}", note.text);
        }
        let entry = propose::Entry {
            block: SYMBOLS.to_owned(),
            var: target.clone(),
            name: shown.clone(),
            why: why.clone(),
            comment: comment.clone(),
            folder: None,
            data_type: Some(row.data_type.clone()).filter(|t| !t.is_empty()),
        };
        let checked = propose::check_entry(
            path,
            request.folder,
            &entry,
            check_rows,
            &mut cx.scopes,
            &mut cx.blocks,
            &mut cx.lifts,
        );
        let data_type = match checked {
            Ok(propose::CheckedEntry { data_type, .. }) => data_type,
            Err(reason) => {
                cx.lines
                    .push(Line::of("description", row, reason).with_match(matched));
                return Ok(());
            }
        };
        if own.iter().any(|(_, name, own_comment, ty)| {
            name == &shown && own_comment == &comment && *ty == data_type
        }) {
            cx.lines
                .push(Line::of("already", row, "description proposed so").with_match(matched));
            return Ok(());
        }
        let replaced: Vec<i64> = own.iter().map(|(id, ..)| *id).collect();
        let mut line = Line::of("description", row, format!("adds description to {shown}"))
            .with_match(matched);
        line.comment = comment.clone();
        if !request.dry_run {
            let new = NewName {
                var: &var_ref,
                name: &shown,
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
        return Ok(());
    }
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
    // the list's own proposals for this address: the same row again is
    // already there; a changed tag, description or type is replaced by
    // this newer list's row, never left beside its earlier version
    let own: Vec<(i64, String, String, String)> = waiting(true)
        .map(|r| (r.id, r.name.clone(), r.comment.clone(), r.data_type.clone()))
        .collect();
    let mut why = match row.comment.is_empty() {
        true => format!("IO list {file}:{}: {}", row.line, row.tag),
        false => format!("IO list {file}:{}: {} | {}", row.line, row.tag, row.comment),
    };
    if !row.device.is_empty() {
        why += &format!("; device {:?}", row.device);
    }
    if !row.sheet.is_empty() {
        why += &format!("; sheet {:?}", row.sheet);
    }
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
        check_rows,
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
            check_rows,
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
    if own.iter().any(|(_, name, own_comment, ty)| {
        name == &row.tag && own_comment == &comment && *ty == data_type
    }) {
        cx.lines
            .push(Line::of("already", row, "proposed so").with_match(matched));
        return Ok(());
    }
    let replaced: Vec<i64> = own.iter().map(|(id, ..)| *id).collect();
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

fn report(
    request: &Request<'_>,
    file: &str,
    parsed: &table::Parsed,
    lines: &[Line],
) -> Result<(), Failure> {
    let count = |kind: &str| lines.iter().filter(|l| l.kind == kind).count();
    let proposed = count("proposed") + count("would-propose");
    let verb = if request.dry_run {
        "would propose"
    } else {
        "proposed"
    };
    let total = parsed.rows.len() + parsed.duplicates.len() + parsed.blank;
    let summary = format!(
        "{file}: {total} IO rows ({} {}, {}), {verb} {proposed}, already {}, name needed {}, descriptions {}, left blank {}, conflicts {}, duplicates {}, skipped {}, truncated {}, blocks left out {}",
        parsed.format,
        parsed.encoding,
        parsed.columns,
        count("already"),
        count("name-needed"),
        count("description"),
        parsed.blank,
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
                "rows": total,
                "blocks_left_out": parsed.blocks,
                "counts": {
                    "proposed": proposed, "already": count("already"),
                    "name_needed": count("name-needed"), "descriptions": count("description"),
                    "blank": parsed.blank,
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
            device: String::new(),
            sheet: String::new(),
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
