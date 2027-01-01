//! Renders [`ReportData`] into one self-contained HTML document.

use super::{
    BlockCode, BlockRow, LiftOutcome, LiftSummary, ProgramReport, ReportData, base_name_of_str,
    pipeline::{
        self, Badge, BlockOutcome, BlockOutcomes, RecordedRun, RunKind, Verdict, block_outcomes,
    },
};
use crate::{
    highlight::{Lang, highlights},
    status::{Program as StatusProgram, StatusReport},
};
use std::{collections::BTreeMap, fmt::Write};

/// Renders `text` into HTML with `<span class="...">` tokens from the shared
/// SCL/STL highlighter.
pub fn highlight_html(lang: Lang, text: &str) -> String {
    let spans = highlights(lang, text);
    let mut out = String::with_capacity(text.len() + spans.len() * 20);
    let mut cursor = 0;
    for (range, name) in spans {
        if range.start > cursor {
            push_escaped(&mut out, &text[cursor..range.start]);
        }
        if let Some(cls) = css_class(name) {
            let _ = write!(out, "<i class={cls}>");
            push_escaped(&mut out, &text[range.start..range.end]);
            out.push_str("</i>");
        } else {
            push_escaped(&mut out, &text[range.start..range.end]);
        }
        cursor = range.end;
    }
    if cursor < text.len() {
        push_escaped(&mut out, &text[cursor..]);
    }
    out
}

fn css_class(name: &str) -> Option<&'static str> {
    match name {
        "keyword" => Some("k"),
        "type" => Some("t"),
        "comment" => Some("c"),
        "string" => Some("s"),
        "string.special" => Some("q"),
        "number" => Some("n"),
        "function" => Some("f"),
        "boolean" => Some("b"),
        "attribute" => Some("a"),
        "label" => Some("l"),
        "variable" => Some("v"),
        _ => None,
    }
}

/// Renders the complete self-contained HTML report.
pub fn render(data: &ReportData) -> String {
    let mut out = String::with_capacity(64 * 1024);
    let proposed_flag = if data.proposed { "1" } else { "0" };
    out.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    out.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    let _ = write!(out, "<title>");
    push_escaped(&mut out, &data.project_name);
    out.push_str(" — sclbench report</title>\n<style>");
    out.push_str(super::assets::CSS);
    out.push_str("</style>\n</head>\n");
    let _ = writeln!(out, "<body data-proposed=\"{proposed_flag}\">");

    render_header(&mut out, data);
    out.push_str("<main>\n");
    render_summary(&mut out, data);
    let runs = scrub_runs(&data.runs);
    render_pipeline(&mut out, &runs);
    render_blocks_section(&mut out, &data.programs, &runs);
    out.push_str("</main>\n");
    render_footer(&mut out, data);
    render_code_json(&mut out, &data.programs);
    out.push_str("<script>");
    out.push_str(super::assets::JS);
    out.push_str("</script>\n</body>\n</html>\n");
    out
}

/// Paths of the machine a run was made on (a guest's `C:\S7Proj\...\X.txt.diag.txt`,
/// a host's `/home/...`) say nothing to a colleague: the report keeps the file name.
/// The ledger keeps what the tool wrote.
fn plain_paths(text: &str) -> String {
    static PATH: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?:[A-Za-z]:[\\/]|/)(?:[^\\/\s"'<>|:*?]+[\\/])*([^\\/\s"'<>|:*?]+)"#)
            .expect("a fixed pattern")
    });
    // a `/` inside a word (`1/1`, `and/or`) is not a path start
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for m in PATH.captures_iter(text) {
        let whole = m.get(0).expect("group 0 always matches");
        let before = text[..whole.start()].chars().next_back();
        let drive = whole.as_str().as_bytes().get(1) == Some(&b':');
        let multi = whole.as_str().len() > m[1].len() + 1;
        if before.is_some_and(|c| !c.is_whitespace() && !"(=\"'".contains(c)) || (!drive && !multi)
        {
            continue;
        }
        out.push_str(&text[last..whole.start()]);
        out.push_str(&m[1]);
        last = whole.end();
    }
    out.push_str(&text[last..]);
    out
}

fn scrub_runs(runs: &[RecordedRun]) -> Vec<RecordedRun> {
    runs.iter()
        .map(|r| RecordedRun {
            run: sclbench_db::Run {
                summary: plain_paths(&r.run.summary),
                note: plain_paths(&r.run.note),
                ..r.run.clone()
            },
            items: r
                .items
                .iter()
                .map(|i| sclbench_db::RunItem {
                    note: plain_paths(&i.note),
                    ..i.clone()
                })
                .collect(),
        })
        .collect()
}

fn render_header(out: &mut String, data: &ReportData) {
    out.push_str("<header class=\"top\"><div class=\"brand\"><h1>");
    push_escaped(out, &data.project_name);
    out.push_str("</h1><span class=\"sub\">SIMATIC S7 Recovery Report</span>");
    if data.proposed {
        out.push_str("<span class=\"pill prop\">Previewing proposed names</span>");
    }
    out.push_str("</div><nav class=\"jump\">");
    out.push_str("<a href=\"#summary\">Summary</a>");
    out.push_str("<a href=\"#pipeline\">Pipeline</a>");
    out.push_str("<a href=\"#blocks\">Blocks</a>");
    out.push_str("</nav></header>\n");
}

fn render_summary(out: &mut String, data: &ReportData) {
    out.push_str("<section id=\"summary\"><h2>Summary</h2>\n");
    render_project_card(out, &data.status, &data.programs);
    render_accepted_card(
        out,
        &data.accepted,
        &data.no_longer_valid,
        data.accept_problem.as_deref(),
    );
    render_kept_card(out, &data.kept);

    for (idx, prog) in data.programs.iter().enumerate() {
        let status_prog = data.status.programs.iter().find(|p| p.id == prog.id);
        let io_summary = data
            .status
            .io
            .iter()
            .find(|(id, _)| id == &prog.id)
            .map(|(_, s)| s);
        if data.programs.len() > 1 {
            let _ = write!(out, "<h3 style=\"margin-top:18px\">Program: ");
            push_escaped(out, &program_title(prog));
            out.push_str("</h3>\n");
        }
        out.push_str("<div class=\"grid\" style=\"margin-top:12px\">\n");
        render_lift_card(out, prog, idx);
        if let Some(sp) = status_prog {
            render_names_card(out, sp);
        }
        if let Some(io) = io_summary {
            render_io_card(out, io);
        }
        out.push_str("</div>\n");
    }
    out.push_str("</section>\n");
}

fn render_accepted_card(
    out: &mut String,
    accepted: &[sclbench_db::AcceptDecision],
    no_longer_valid: &[sclbench_db::AcceptDecision],
    problem: Option<&str>,
) {
    if accepted.is_empty() && no_longer_valid.is_empty() && problem.is_none() {
        return;
    }
    out.push_str("<div class=\"card\">\n<h3>Accepted differences</h3>\n");
    if let Some(problem) = problem {
        out.push_str("<p class=\"muted\">decisions were not checked: ");
        push_escaped(out, problem);
        out.push_str("</p>\n</div>\n");
        return;
    }
    if !accepted.is_empty() {
        render_decisions_table(out, accepted);
    }
    if !no_longer_valid.is_empty() {
        out.push_str("<h4>no longer valid</h4>\n");
        render_decisions_table(out, no_longer_valid);
    }
    out.push_str("</div>\n");
}

/// The kept originals card: just the count and the block names.
fn render_kept_card(out: &mut String, kept: &[sclbench_db::KeepDecision]) {
    if kept.is_empty() {
        return;
    }
    out.push_str("<div class=\"card\">\n<h3>Kept originals</h3>\n<p class=\"muted\">");
    let _ = write!(
        out,
        "{} {} kept as the original: ",
        kept.len(),
        if kept.len() == 1 { "block" } else { "blocks" }
    );
    let names = kept
        .iter()
        .map(|keep| format!("{} {}", keep.folder, keep.block))
        .collect::<Vec<_>>()
        .join(", ");
    push_escaped(out, &names);
    out.push_str("</p>\n</div>\n");
}

fn render_decisions_table(out: &mut String, decisions: &[sclbench_db::AcceptDecision]) {
    out.push_str("<table class=\"kv\"><thead><tr><th>Block</th><th>Who</th><th>When (UTC)</th><th>Reason</th></tr></thead><tbody>");
    for decision in decisions {
        out.push_str("<tr><td><span class=\"pill muted\">");
        push_escaped(out, &decision.block);
        out.push_str("</span></td><td>");
        push_escaped(out, &decision.decided_by);
        out.push_str("</td><td class=\"muted\">");
        push_escaped(out, &decision.decided_at);
        out.push_str("</td><td>");
        push_escaped(out, &decision.reason);
        out.push_str("</td></tr>");
    }
    out.push_str("</tbody></table>\n");
}

fn render_project_card(out: &mut String, status: &StatusReport, programs: &[ProgramReport]) {
    out.push_str("<div class=\"card\">\n");
    out.push_str("<h3>Project &amp; Originals</h3>\n");
    if !status.originals.is_empty() {
        out.push_str("<table class=\"kv\"><thead><tr><th>Kind</th><th>Source</th><th class=\"num\">Files</th><th class=\"num\">Size</th><th>Imported</th></tr></thead><tbody>");
        for orig in &status.originals {
            out.push_str("<tr><td><span class=\"pill muted\">");
            push_escaped(out, orig.kind.code());
            out.push_str("</span></td><td>");
            push_escaped(out, base_name_of_str(&orig.imported_from));
            let _ = write!(
                out,
                "</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"muted\">",
                orig.files,
                format_bytes(orig.bytes)
            );
            push_escaped(out, &orig.imported_at);
            out.push_str("</td></tr>");
        }
        out.push_str("</tbody></table>\n");
    }
    if !status.panels.is_empty() {
        out.push_str("<p class=\"muted\" style=\"margin:10px 0 4px;font-size:13px\">HMI: ");
        let panels: Vec<String> = status
            .panels
            .iter()
            .map(|panel| format!("{} ({})", panel.name, panel.detail()))
            .collect();
        push_escaped(
            out,
            &format!("{} kept: {}", status.panels.len(), panels.join(", ")),
        );
        out.push_str("</p>\n");
    }
    let _ = write!(
        out,
        "<p class=\"muted\" style=\"margin:10px 0 4px;font-size:13px\">Symbol table: "
    );
    push_escaped(out, &status.symbol_table.line());
    out.push_str("</p>\n");

    let mut total_by_type: BTreeMap<&str, usize> = BTreeMap::new();
    let mut total_blocks = 0;
    for prog in programs {
        for (kind, count) in &prog.counts_by_type {
            *total_by_type.entry(kind.as_str()).or_default() += *count;
            total_blocks += *count;
        }
    }
    out.push_str("<div class=\"chips\">");
    let _ = write!(
        out,
        "<span class=\"chip\"><strong>{total_blocks}</strong> blocks total</span>"
    );
    for prog in programs {
        let _ = write!(out, "<span class=\"chip\">Program <strong>");
        push_escaped(out, &program_title(prog));
        out.push_str("</strong></span>");
    }
    let mut kinds: Vec<(&str, usize)> = total_by_type.into_iter().collect();
    kinds.sort_by_key(|(k, _)| super::block_type_order(k));
    for (kind, count) in kinds {
        let _ = write!(out, "<span class=\"chip\"><strong>{count}</strong> ");
        push_escaped(out, kind);
        out.push_str("</span>");
    }
    out.push_str("</div>\n</div>\n");
}

fn render_lift_card(out: &mut String, prog: &ProgramReport, _idx: usize) {
    let s: &LiftSummary = &prog.lift_summary;
    let code_blocks = s.lifted + s.unsupported + s.native;
    out.push_str("<div class=\"card\"><h3>Lifting to SCL</h3>\n");
    let _ = write!(
        out,
        "<div class=\"bar-row\"><div class=\"bar-head\"><span>FC / FB code blocks</span><span class=\"bar-meta\">{} lifted / {} not yet / {} STL-LAD-FBD ({} total)</span></div>",
        s.lifted, s.unsupported, s.native, code_blocks
    );
    render_bar(
        out,
        code_blocks,
        &[
            ("seg-ok", s.lifted),
            ("seg-warn", s.unsupported),
            ("seg-muted", s.native),
        ],
    );
    out.push_str("</div>\n");
    let _ = writeln!(
        out,
        "<div class=\"legend\"><span><i class=\"dot seg-ok\"></i>Lifted to SCL: {}</span><span><i class=\"dot seg-warn\"></i>SCL, not yet: {}</span><span><i class=\"dot seg-muted\"></i>STL/LAD/FBD: {}</span><span>Other (DB/OB/UDT/sys): {}</span></div>",
        s.lifted, s.unsupported, s.native, s.other
    );
    if !s.refusal_reasons.is_empty() {
        out.push_str("<ul class=\"reason-list\">");
        for (reason, count) in &s.refusal_reasons {
            out.push_str("<li><span>");
            push_escaped(out, reason);
            let _ = write!(
                out,
                "</span><span class=\"reason-count\">{count}</span></li>"
            );
        }
        out.push_str("</ul>\n");
    }
    out.push_str("</div>\n");
}

fn render_names_card(out: &mut String, p: &StatusProgram) {
    out.push_str("<div class=\"card\"><h3>Naming Progress</h3>\n");
    render_name_bar(
        out,
        "FC/FB variables",
        p.variables.saturating_sub(p.unnamed),
        p.unnamed.saturating_sub(p.unproposed),
        p.unproposed,
    );
    render_name_bar(
        out,
        "Global DB members",
        p.data.members.saturating_sub(p.data.unnamed),
        p.data.unnamed.saturating_sub(p.data.unproposed),
        p.data.unproposed,
    );
    render_name_bar(
        out,
        "Global symbols",
        p.symbols.saturating_sub(p.unnamed_symbols),
        p.unnamed_symbols.saturating_sub(p.unproposed_symbols),
        p.unproposed_symbols,
    );
    out.push_str("<div class=\"legend\"><span><i class=\"dot seg-ok\"></i>Named</span><span><i class=\"dot seg-prop\"></i>Proposed</span><span><i class=\"dot\" style=\"background:var(--gray-bg)\"></i>Unnamed</span></div>\n");
    out.push_str("</div>\n");
}

fn render_name_bar(out: &mut String, label: &str, named: usize, proposed: usize, unnamed: usize) {
    let total = named + proposed + unnamed;
    let covered = named + proposed;
    let pct = (covered * 100).checked_div(total).unwrap_or(100);
    let _ = write!(
        out,
        "<div class=\"bar-row\"><div class=\"bar-head\"><span>{label}</span><span class=\"bar-meta\">{named} named · {proposed} proposed · {unnamed} unnamed ({total} total, {pct}%)</span></div>"
    );
    render_bar(out, total, &[("seg-ok", named), ("seg-prop", proposed)]);
    out.push_str("</div>\n");
}

fn render_bar(out: &mut String, total: usize, segments: &[(&str, usize)]) {
    out.push_str("<div class=\"bar\">");
    if total > 0 {
        for (cls, count) in segments {
            if *count > 0 {
                let width = (*count as f64 * 100.0) / (total as f64);
                let _ = write!(
                    out,
                    "<span class=\"{cls}\" style=\"width:{width:.2}%\"></span>"
                );
            }
        }
    }
    out.push_str("</div>");
}

fn render_io_card(out: &mut String, io: &crate::io::Summary) {
    let covered = io.used.saturating_sub(io.unlisted);
    out.push_str("<div class=\"card\"><h3>IO List Coverage</h3>\n");
    let _ = write!(
        out,
        "<div class=\"bar-row\"><div class=\"bar-head\"><span>Code IO matched by IO list</span><span class=\"bar-meta\">{covered} of {} used IO ({} unlisted, {} unnamed)</span></div>",
        io.used, io.unlisted, io.unlisted_unnamed
    );
    render_bar(out, io.used, &[("seg-ok", covered)]);
    out.push_str("</div>\n");
    let _ = writeln!(
        out,
        "<table class=\"kv\"><tbody>\
        <tr><th>IO list entries ({} lists)</th><td class=\"num\">{}</td></tr>\
        <tr><th>Names from IO list</th><td class=\"num\">{} accepted, {} proposed</td></tr>\
        <tr><th>List entries not used in code</th><td class=\"num\">{}</td></tr>\
        </tbody></table></div>",
        io.lists, io.entries, io.accepted, io.proposed, io.unused_entries
    );
}

fn render_pipeline(out: &mut String, runs: &[RecordedRun]) {
    out.push_str("<section id=\"pipeline\"><h2>Pipeline</h2>\n");
    if runs.is_empty() {
        out.push_str(
            "<div class=\"empty-box\">No pipeline runs recorded yet. Build, STEP 7 import, verify, PLCSIM smoke and buffer comparison runs stored in the project will appear here.</div>\n</section>\n",
        );
        return;
    }

    out.push_str("<div class=\"grid\">\n");
    for kind in RunKind::ALL {
        let latest = runs.iter().find(|r| r.run.kind == kind);
        out.push_str("<div class=\"card\"><h3>");
        out.push_str(pipeline::kind_label(kind));
        out.push_str("</h3>");
        match latest {
            Some(rec) => {
                let _ = write!(
                    out,
                    "<div><span class=\"pill {}\">{}</span> <span class=\"muted\" style=\"font-size:12px\">",
                    verdict_class(rec.run.verdict),
                    pipeline::verdict_label(rec.run.verdict)
                );
                push_escaped(out, &rec.run.at);
                out.push_str("</span></div><p style=\"margin:8px 0 0;font-size:13px\">");
                push_escaped(out, &rec.run.summary);
                out.push_str("</p>");
            }
            None => out.push_str("<span class=\"pill muted\">Not run</span>"),
        }
        out.push_str("</div>\n");
    }
    out.push_str("</div>\n");

    out.push_str("<div class=\"card\" style=\"margin-top:12px\"><h3>Recorded Runs</h3>");
    out.push_str("<table class=\"kv\"><thead><tr><th>Kind</th><th>Verdict</th><th>Date</th><th>Summary</th><th>Tool</th></tr></thead><tbody>");
    for rec in runs {
        out.push_str("<tr><td>");
        out.push_str(pipeline::kind_label(rec.run.kind));
        let _ = write!(
            out,
            "</td><td><span class=\"pill {}\">{}</span></td><td class=\"muted\">",
            verdict_class(rec.run.verdict),
            pipeline::verdict_label(rec.run.verdict)
        );
        push_escaped(out, &rec.run.at);
        out.push_str("</td><td>");
        push_escaped(out, &rec.run.summary);
        if !rec.run.note.is_empty() {
            out.push_str("<div class=\"muted\" style=\"font-size:12px\">");
            push_escaped(out, &rec.run.note);
            out.push_str("</div>");
        }
        if !rec.items.is_empty() {
            let _ = write!(
                out,
                "<details class=\"run-items\"><summary>{} items</summary><table class=\"kv\"><tbody>",
                rec.items.len()
            );
            for item in &rec.items {
                out.push_str("<tr><td style=\"font-family:var(--mono)\">");
                push_escaped(out, &item.item);
                out.push_str("</td><td>");
                push_escaped(out, &item.outcome);
                out.push_str("</td><td class=\"muted\">");
                push_escaped(out, &item.note);
                out.push_str("</td></tr>");
            }
            out.push_str("</tbody></table></details>");
        }
        out.push_str("</td><td class=\"muted\" style=\"font-size:12px\">");
        push_escaped(out, &rec.run.tool);
        out.push_str("</td></tr>");
    }
    out.push_str("</tbody></table></div>\n</section>\n");
}

fn verdict_class(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Ok => "ok",
        Verdict::Differs => "warn",
        Verdict::Failed => "fail",
    }
}

fn render_blocks_section(out: &mut String, programs: &[ProgramReport], runs: &[RecordedRun]) {
    let keys: Vec<_> = (programs.iter())
        .map(|p| pipeline::ProgramKey {
            id: p.id.clone(),
            plc: p.plc.clone(),
        })
        .collect();
    let outcomes = block_outcomes(runs, &keys);
    out.push_str("<section id=\"blocks\"><h2>Blocks</h2>\n");
    for prog in programs {
        out.push_str("<div class=\"prog-blocks\" style=\"margin-bottom:20px\">\n");
        if programs.len() > 1 {
            out.push_str("<h3>");
            push_escaped(out, &program_title(prog));
            out.push_str("</h3>\n");
        }
        render_blocks_toolbar(out, &prog.lift_summary, &outcome_filters(prog, &outcomes));
        out.push_str("<div class=\"table-wrap\"><table class=\"blocks\"><thead><tr>");
        out.push_str("<th data-sort=\"block\">Block</th>");
        out.push_str("<th data-sort=\"symbol\">Symbol</th>");
        out.push_str("<th data-sort=\"type\">Type</th>");
        out.push_str("<th data-sort=\"lang\">Language</th>");
        out.push_str("<th data-sort=\"lift\">Lift outcome</th>");
        out.push_str("<th data-sort=\"build\">Build</th><th data-sort=\"import\">Import</th><th data-sort=\"verify\">Verify</th><th data-sort=\"vars\" data-type=\"num\" style=\"text-align:right\">Variables (named / prop / total)</th>");
        out.push_str("</tr></thead><tbody>\n");
        for row in &prog.blocks {
            render_block_row(out, row, outcomes.get(&(prog.id.clone(), row.name.clone())));
        }
        out.push_str("</tbody></table></div>\n</div>\n");
    }
    out.push_str("</section>\n");
}

fn render_blocks_toolbar(out: &mut String, s: &LiftSummary, extra: &str) {
    let total = s.lifted + s.unsupported + s.native + s.other;
    out.push_str("<div class=\"toolbar\">");
    out.push_str("<input class=\"search\" type=\"search\" placeholder=\"Filter by block, symbol, language, reason…\" aria-label=\"Filter blocks\">");
    let _ = writeln!(
        out,
        "<button type=\"button\" class=\"filter-btn active\" data-filter=\"all\">All ({total})</button>\
        <button type=\"button\" class=\"filter-btn\" data-filter=\"lifted\">Lifted ({})</button>\
        <button type=\"button\" class=\"filter-btn\" data-filter=\"unsupported\">Not yet ({})</button>\
        <button type=\"button\" class=\"filter-btn\" data-filter=\"native\">STL/LAD/FBD ({})</button>\
        <button type=\"button\" class=\"filter-btn\" data-filter=\"other\">Other ({})</button>\
        {extra}<span class=\"count-note\"></span></div>",
        s.lifted, s.unsupported, s.native, s.other
    );
}

fn render_block_row(out: &mut String, row: &BlockRow, found: Option<&BlockOutcomes>) {
    let none = BlockOutcomes::default();
    let found = found.unwrap_or(&none);
    let sym = row.symbol.as_deref().unwrap_or("");
    let reason = row.lift.reason().unwrap_or("");
    render_block_attrs(out, row, found, sym, reason);

    out.push_str("<td class=\"mono\">");
    push_escaped(out, &row.name);
    out.push_str("</td><td>");
    if sym.is_empty() {
        out.push_str("<span class=\"muted\">—</span>");
    } else {
        push_escaped(out, sym);
    }
    out.push_str("</td><td>");
    push_escaped(out, &row.kind);
    out.push_str("</td><td>");
    push_escaped(out, &row.language);
    out.push_str("</td><td>");
    let pill_cls = match &row.lift {
        LiftOutcome::Lifted => "ok",
        LiftOutcome::Unsupported(_) => "warn",
        LiftOutcome::Native => "muted",
        LiftOutcome::Other => "muted",
    };
    let _ = write!(
        out,
        "<span class=\"pill {pill_cls}\">{}</span>",
        row.lift.label()
    );
    if !reason.is_empty() {
        out.push_str("<span class=\"refusal-sub\">");
        push_escaped(out, reason);
        out.push_str("</span>");
    }
    out.push_str("</td>");
    for (_, o) in found.slots() {
        render_outcome_cell(out, o);
    }
    out.push_str("<td class=\"num\">");
    if row.has_vars {
        let _ = write!(
            out,
            "{} / {} / {}",
            row.vars_named, row.vars_proposed, row.vars_total
        );
    } else {
        out.push_str("<span class=\"muted\">—</span>");
    }
    out.push_str("</td></tr>\n");
}

fn render_block_attrs(
    out: &mut String,
    row: &BlockRow,
    found: &BlockOutcomes,
    sym: &str,
    reason: &str,
) {
    let search = format!(
        "{} {} {} {} {} {}",
        row.name,
        sym,
        row.kind,
        row.language,
        row.lift.label(),
        reason
    )
    .to_ascii_lowercase();
    out.push_str("<tr class=\"brow\" data-id=\"");
    push_escaped(out, &row.id);
    out.push_str("\" data-block=\"");
    push_escaped(out, &row.name);
    out.push_str("\" data-symbol=\"");
    push_escaped(out, sym);
    out.push_str("\" data-type=\"");
    push_escaped(out, &row.kind);
    out.push_str("\" data-lang=\"");
    push_escaped(out, &row.language);
    let _ = write!(
        out,
        "\" data-lift=\"{}\" data-vars=\"{}\" data-search=\"",
        row.lift.filter_key(),
        row.vars_total
    );
    push_escaped(out, &search);
    for (name, o) in found.slots() {
        let _ = write!(out, "\" data-{name}=\"{}", badge_of(o).key());
    }
    out.push_str("\" data-outcomes=\"");
    push_escaped(out, &found.json());
    out.push_str("\">");
}

fn badge_of(o: Option<&BlockOutcome>) -> Badge {
    o.map_or(Badge::None, |o| o.badge)
}

fn render_outcome_cell(out: &mut String, o: Option<&BlockOutcome>) {
    out.push_str("<td>");
    match o {
        Some(o) => {
            let _ = write!(out, "<span class=\"pill {}\" title=\"", o.badge.css());
            push_escaped(out, &o.note);
            out.push_str("\">");
            push_escaped(out, &o.outcome);
            out.push_str("</span>");
        }
        None => out.push_str("<span class=\"muted\">—</span>"),
    }
    out.push_str("</td>");
}

/// Filter buttons for the kinds of run the ledger holds: what went wrong per block.
fn outcome_filters(prog: &ProgramReport, outcomes: &pipeline::Outcomes) -> String {
    let mut html = String::new();
    for slot in 0..3 {
        let badge_at = |o: &BlockOutcomes| o.slots()[slot].1.map(|x| x.badge);
        if !outcomes.values().any(|o| badge_at(o).is_some()) {
            continue;
        }
        let key = BlockOutcomes::default().slots()[slot].0;
        for (badge, word) in [(Badge::Bad, "bad"), (Badge::Warn, "warn")] {
            let n = (prog.blocks.iter())
                .filter(|row| {
                    let key = (prog.id.clone(), row.name.clone());
                    outcomes.get(&key).and_then(badge_at) == Some(badge)
                })
                .count();
            if n > 0 {
                let label = key[..1].to_ascii_uppercase() + &key[1..];
                let _ = write!(
                    html,
                    "<button type=\"button\" class=\"filter-btn\" data-filter=\"{key}:{}\">{label} {word} ({n})</button>",
                    badge.key()
                );
            }
        }
    }
    html
}

fn render_footer(out: &mut String, data: &ReportData) {
    out.push_str("<footer><span>Generated by sclbench v");
    push_escaped(out, &data.version);
    out.push_str(" on ");
    push_escaped(out, &data.generated_date);
    out.push_str("</span><span>");
    push_escaped(out, &data.project_name);
    out.push_str("</span></footer>\n");
}

fn render_code_json(out: &mut String, programs: &[ProgramReport]) {
    let mut all: BTreeMap<&str, &BlockCode> = BTreeMap::new();
    for prog in programs {
        for (id, payload) in &prog.code {
            all.insert(id.as_str(), payload);
        }
    }
    let json = serde_json::to_string(&all).unwrap_or_else(|_| "{}".to_owned());
    // `<` as \u003c: neither `</script` nor `<!--` can then start inside the script.
    let safe_json = json.replace('<', "\\u003c");
    out.push_str("<script type=\"application/json\" id=\"block-data\">");
    out.push_str(&safe_json);
    out.push_str("</script>\n");
}

fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1_000_000 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    }
}

fn program_title(prog: &ProgramReport) -> String {
    if prog.name.is_empty() {
        prog.id.clone()
    } else {
        format!("{} ({})", prog.name, prog.id)
    }
}

pub(crate) fn push_escaped(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::pipeline::{Run, RunItem};
    use crate::status::TableSummary;

    #[test]
    fn highlight_html_escapes_and_wraps_tokens() {
        let html = highlight_html(Lang::Scl, "IF a < b THEN \"Motor\".on := TRUE; END_IF;");
        assert!(html.contains("<i class=k>IF</i>"));
        assert!(html.contains("a &lt; b"));
        assert!(html.contains("<i class=q>&quot;Motor&quot;</i>"));
        assert!(html.contains("<i class=b>TRUE</i>"));
    }

    fn tiny_data() -> ReportData {
        let mut code = BTreeMap::new();
        code.insert(
            "p0_FC1".to_owned(),
            BlockCode {
                stl: Some(highlight_html(Lang::Stl, "      A #IN0\n      = #OUT0")),
                scl_anon: Some(highlight_html(Lang::Scl, "OUT0 := IN0;")),
                scl_named: Some(highlight_html(Lang::Scl, "done := start;")),
                refusal: None,
            },
        );
        ReportData {
            project_name: "demo.sclb".to_owned(),
            version: "0.1.0".to_owned(),
            generated_date: "2026-11-30".to_owned(),
            proposed: true,
            status: StatusReport {
                is_store: true,
                originals: Vec::new(),
                symbol_table: TableSummary::default(),
                programs: Vec::new(),
                io: Vec::new(),
                documents: Vec::new(),
                panels: Vec::new(),
                rows: Vec::new(),
                runs: Vec::new(),
                names_changed_at: None,
                accept: Default::default(),
                kept: 0,
            },
            programs: vec![ProgramReport {
                plc: String::new(),
                id: "00000001".to_owned(),
                name: "Blocks".to_owned(),
                counts_by_type: vec![("FC".to_owned(), 1)],
                lift_summary: LiftSummary {
                    lifted: 1,
                    ..Default::default()
                },
                blocks: vec![BlockRow {
                    id: "p0_FC1".to_owned(),
                    name: "FC1".to_owned(),
                    kind: "FC".to_owned(),
                    number: 1,
                    symbol: Some("Conveyor".to_owned()),
                    language: "SCL".to_owned(),
                    lift: LiftOutcome::Lifted,
                    vars_named: 1,
                    vars_proposed: 1,
                    vars_total: 2,
                    has_vars: true,
                }],
                code,
            }],
            accepted: Vec::new(),
            no_longer_valid: Vec::new(),
            accept_problem: None,
            kept: Vec::new(),
            runs: vec![RecordedRun {
                run: Run {
                    id: 1,
                    at: "2026-11-30T10:00:00Z".to_owned(),
                    kind: RunKind::Verify,
                    tool: "sclbench 0.1.0".to_owned(),
                    args: "verify".to_owned(),
                    verdict: Verdict::Ok,
                    summary: "code equal 1/1, data equal 0/0".to_owned(),
                    note: String::new(),
                },
                items: vec![RunItem {
                    item: "FC1".to_owned(),
                    outcome: "equal".to_owned(),
                    note: String::new(),
                }],
            }],
        }
    }

    #[test]
    fn render_includes_summary_blocks_pipeline_and_footer_without_full_paths() {
        let data = tiny_data();
        let doc = render(&data);
        assert!(doc.contains("demo.sclb — sclbench report"));
        assert!(doc.contains("Previewing proposed names"));
        assert!(doc.contains("Conveyor"));
        assert!(doc.contains("code equal 1/1, data equal 0/0"));
        assert!(doc.contains("Generated by sclbench v0.1.0 on 2026-11-30"));
        assert!(!doc.contains("http://") && !doc.contains("https://"));
    }

    #[test]
    fn paths_of_other_machines_become_file_names() {
        let rows = [
            (
                "C:\\Work\\vm\\sim\\plant.txt.diag.txt",
                "plant.txt.diag.txt",
            ),
            (
                "diag buffer C:\\S7Proj\\x\\a.txt ok",
                "diag buffer a.txt ok",
            ),
            ("saved to /home/u/Scratch/r/LOG.json.", "saved to LOG.json."),
            ("(C:/a/b.txt)", "(b.txt)"),
            (
                "code equal 1/1, data and/or 0/0",
                "code equal 1/1, data and/or 0/0",
            ),
            ("no path here", "no path here"),
        ];
        for (from, to) in rows {
            assert_eq!(plain_paths(from), to, "{from}");
        }
    }

    #[test]
    fn run_notes_reach_the_page_without_paths() {
        let mut data = tiny_data();
        data.runs[0].run.note = "buf C:\\S7Proj\\x\\a.diag.txt".into();
        data.runs[0].items[0].note = "/home/u/a.diag.txt".into();
        let doc = render(&data);
        assert!(doc.contains("a.diag.txt"));
        for bad in ["C:\\", "S7Proj", "/home/"] {
            assert!(!doc.contains(bad), "{bad}");
        }
    }

    #[test]
    fn embedded_json_has_no_open_angle() {
        let mut data = tiny_data();
        data.programs[0].code.insert(
            "p0_FC1".into(),
            BlockCode {
                stl: None,
                scl_anon: None,
                scl_named: None,
                refusal: Some("<!-- <script> </script>".into()),
            },
        );
        let doc = render(&data);
        let at = doc.find("id=\"block-data\">").expect("json block");
        let json = &doc[at..doc[at..].find("</script>").map(|e| at + e).expect("end")];
        assert!(!json.contains('<'), "{json}");
        assert!(json.contains("\\u003c!--"));
    }

    #[test]
    fn accepted_differences_are_listed_with_who_when_and_reason() {
        let mut data = tiny_data();
        data.accepted.push(sclbench_db::AcceptDecision {
            folder: "00000001".into(),
            block: "FC100".into(),
            original_hash: "a".into(),
            new_hash: "b".into(),
            hash_version: 1,
            fields: "MC5CODE".into(),
            original_code: "L 1".into(),
            new_code: "L 2".into(),
            detail: "differs MC5CODE".into(),
            reason: "checked against the CPU".into(),
            decided_by: "alice".into(),
            decided_at: "2026-11-30T10:15:00Z".into(),
        });
        let doc = render(&data);
        assert!(doc.contains("Accepted differences"));
        assert!(doc.contains("FC100"));
        assert!(doc.contains("alice"));
        assert!(doc.contains("2026-11-30T10:15:00Z"));
        assert!(doc.contains("checked against the CPU"));
    }

    #[test]
    fn empty_pipeline_shows_no_runs_message() {
        let mut out = String::new();
        render_pipeline(&mut out, &[]);
        assert!(out.contains("No pipeline runs recorded yet"));
    }
}
