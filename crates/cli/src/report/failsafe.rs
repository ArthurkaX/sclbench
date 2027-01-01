//! The printable page of `sclbench project failsafe`, with the report page's
//! CSS, highlighter and escaping.

use super::assets::CSS;
use super::highlight::Lang;
use super::html::{highlight_html, push_escaped};
use crate::exit::Failure;
use crate::project::export::failsafe::{
    BlockReport, GROUPS, Report, UNKNOWN_NOTE, group_label, protection_line,
    total_unknown_instructions,
};
use std::path::Path;

/// Build the report, emit the HTML page if asked, then text or JSON.
pub fn run(
    project: &Path,
    folder: Option<&str>,
    json: bool,
    all: bool,
    out: Option<&Path>,
) -> Result<(), Failure> {
    let report = crate::project::export::failsafe::for_project(project, folder)?;
    if let Some(path) = out {
        if report.total == 0 {
            let message = format!(
                "no failsafe blocks; no HTML file written: {}",
                path.display()
            );
            if json {
                eprintln!("{message}");
            } else {
                outln!("{message}")?;
                return Ok(());
            }
        } else {
            let html = render_html(&report);
            write_new(path, &html)?;
        }
    }
    if json {
        outln!(
            "{}",
            serde_json::to_string(&report)
                .map_err(|e| Failure::input(format!("failsafe JSON: {e}")))?
        )?;
    } else {
        crate::project::export::failsafe::print_text(&report, all)?;
    }
    Ok(())
}

fn write_new(path: &Path, text: &str) -> Result<(), Failure> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                Failure::input(format!("{}: already exists", path.display()))
            } else {
                Failure::input(format!("{}: {e}", path.display()))
            }
        })?;
    file.write_all(text.as_bytes())
        .map_err(|e| Failure::input(format!("{}: {e}", path.display())))
}

fn esc(out: &mut String, text: &str) {
    push_escaped(out, text);
}

fn html_table_head(out: &mut String, heads: &[&str]) {
    out.push_str("<thead><tr>");
    for head in heads {
        out.push_str("<th>");
        esc(out, head);
        out.push_str("</th>");
    }
    out.push_str("</tr></thead>");
}

fn is_detail_group(group: &str) -> bool {
    matches!(group, "user_logic" | "user_f_db" | "unknown")
}

fn render_counts(out: &mut String, report: &Report) {
    out.push_str(
        "<section><h2>Counts</h2><table class=\"failsafe\"><thead><tr><th>Group</th><th>Blocks</th></tr></thead><tbody>\n",
    );
    for (key, label) in GROUPS {
        out.push_str("<tr><td>");
        esc(out, label);
        out.push_str("</td><td class=\"num\">");
        out.push_str(&report.counts.get(key).copied().unwrap_or(0).to_string());
        out.push_str("</td></tr>\n");
    }
    out.push_str("<tr><td><strong>total</strong></td><td class=\"num\"><strong>");
    out.push_str(&report.total.to_string());
    out.push_str("</strong></td></tr></tbody></table></section>\n");
}

fn render_list_table(out: &mut String, rows: &[&BlockReport]) {
    let show_symbol = rows
        .iter()
        .any(|r| r.symbol.as_deref().is_some_and(|s| !s.is_empty()));
    let show_title = rows.iter().any(|r| !r.title.is_empty());
    let show_status = rows
        .iter()
        .any(|r| r.status.as_deref().is_some_and(|s| !s.is_empty()));
    out.push_str(
        "<section><h2>Block list</h2><div class=\"table-wrap\"><table class=\"failsafe\">",
    );
    let mut heads = vec!["Block", "Group"];
    if show_symbol {
        heads.push("Symbol");
    }
    heads.extend(["Language", "Author"]);
    if show_title {
        heads.push("Title");
    }
    heads.extend(["Networks", "Library F-blocks it calls", "Who calls it"]);
    if show_status {
        heads.push("Status");
    }
    html_table_head(out, &heads);
    out.push_str("<tbody>\n");
    for r in rows {
        out.push_str("<tr><td>");
        esc(out, &r.block);
        out.push_str("</td><td>");
        esc(out, group_label(&r.group));
        if show_symbol {
            out.push_str("</td><td>");
            esc(out, r.symbol.as_deref().unwrap_or(""));
        }
        out.push_str("</td><td class=\"num\">");
        out.push_str(&r.language.to_string());
        out.push_str("</td><td>");
        esc(out, &r.author);
        if show_title {
            out.push_str("</td><td>");
            esc(out, &r.title);
        }
        out.push_str("</td><td class=\"num\">");
        out.push_str(&r.networks.to_string());
        out.push_str("</td><td>");
        esc(out, &r.calls_library.join(", "));
        out.push_str("</td><td>");
        esc(out, &r.called_by.join(", "));
        out.push_str("</td>");
        if show_status {
            out.push_str("<td>");
            if let Some(status) = &r.status {
                esc(out, status);
            }
            out.push_str("</td>");
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</tbody></table></div></section>\n");
}

fn render_block_sections(out: &mut String, rows: &[&BlockReport]) {
    for r in rows {
        out.push_str("<section class=\"block-section\" id=\"block-");
        esc(out, &r.block);
        out.push_str("\"><h3>");
        esc(out, &r.block);
        if !r.title.is_empty() {
            out.push_str(" - ");
            esc(out, &r.title);
        }
        out.push_str("</h3><p class=\"meta\">group: ");
        esc(out, group_label(&r.group));
        out.push_str(" · symbol: ");
        esc(out, r.symbol.as_deref().unwrap_or(""));
        out.push_str(" · language: ");
        out.push_str(&r.language.to_string());
        out.push_str(" · author: ");
        let author = if r.author.is_empty() { "-" } else { &r.author };
        esc(out, author);
        out.push_str(" · networks: ");
        out.push_str(&r.networks.to_string());
        if r.unknown_instructions > 0 {
            out.push_str(" · <span class=\"status\">unknown instructions: ");
            out.push_str(&r.unknown_instructions.to_string());
            out.push_str("</span>");
        } else {
            out.push_str(" · unknown instructions: 0");
        }
        out.push_str("</p>");
        if let Some(status) = &r.status {
            out.push_str("<p class=\"status\">");
            esc(out, status);
            out.push_str("</p>");
        }
        if r.siemens_author {
            out.push_str(
                "<p class=\"muted\">No decoded code shown: this block has a Siemens author.</p>",
            );
        } else if let Some(text) = &r.text {
            out.push_str("<pre class=\"code\">");
            out.push_str(&highlight_html(Lang::Stl, text));
            out.push_str("</pre>");
        } else {
            out.push_str("<p class=\"muted\">No decoded code shown for this block.</p>");
        }
        out.push_str("</section>\n");
    }
}

fn render_fio(out: &mut String, report: &Report) {
    let fio = &report.f_io;
    if fio.rows.is_empty() {
        if let Some(note) = &fio.note {
            out.push_str("<section><h2>F-I/O</h2><p class=\"muted\">");
            esc(out, note);
            out.push_str("</p></section>\n");
        }
        return;
    }
    out.push_str("<section><h2>F-I/O</h2><div class=\"table-wrap\"><table class=\"failsafe\">");
    html_table_head(
        out,
        &[
            "DB",
            "Symbol",
            "Header NAME",
            "Header FAMILY",
            "PASS_ON",
            "ACK_NEC",
            "ACK_REI",
            "IPAR_EN",
        ],
    );
    out.push_str("<tbody>\n");
    for row in &fio.rows {
        out.push_str("<tr><td>");
        esc(out, &row.db);
        out.push_str("</td><td>");
        esc(out, row.symbol.as_deref().unwrap_or(""));
        out.push_str("</td><td>");
        esc(out, &row.name);
        out.push_str("</td><td>");
        esc(out, &row.family);
        out.push_str("</td><td>");
        esc(out, row.pass_on.as_deref().unwrap_or(""));
        out.push_str("</td><td>");
        esc(out, row.ack_nec.as_deref().unwrap_or(""));
        out.push_str("</td><td>");
        esc(out, row.ack_rei.as_deref().unwrap_or(""));
        out.push_str("</td><td>");
        esc(out, row.ipar_en.as_deref().unwrap_or(""));
        out.push_str("</td></tr>\n");
    }
    out.push_str("</tbody></table></div></section>\n");
}

fn render_library(out: &mut String, report: &Report) {
    let library: Vec<&BlockReport> = report
        .blocks
        .iter()
        .filter(|r| r.group == "siemens_library")
        .collect();
    if library.is_empty() {
        return;
    }
    out.push_str("<section><h2>Siemens library blocks</h2><div class=\"table-wrap\"><table class=\"failsafe\">");
    html_table_head(
        out,
        &[
            "Block",
            "Symbol",
            "Header NAME",
            "Header FAMILY",
            "Version",
            "Title",
            "Who calls it",
        ],
    );
    out.push_str("<tbody>\n");
    for r in library {
        out.push_str("<tr><td>");
        esc(out, &r.block);
        out.push_str("</td><td>");
        esc(out, r.symbol.as_deref().unwrap_or(""));
        out.push_str("</td><td>");
        esc(out, &r.name);
        out.push_str("</td><td>");
        esc(out, &r.family);
        out.push_str("</td><td>");
        esc(out, &r.version);
        out.push_str("</td><td>");
        esc(out, &r.title);
        out.push_str("</td><td>");
        esc(out, &r.called_by.join(", "));
        out.push_str("</td></tr>\n");
    }
    out.push_str("</tbody></table></div></section>\n");
}

fn render_generated(out: &mut String, report: &Report) {
    let generated: Vec<&BlockReport> = report
        .blocks
        .iter()
        .filter(|r| r.group == "generated")
        .collect();
    if generated.is_empty() {
        return;
    }
    out.push_str("<section><h2>Generated blocks (names only)</h2><ul>");
    for r in generated {
        out.push_str("<li>");
        esc(out, &r.block);
        if let Some(symbol) = &r.symbol {
            out.push_str(" - ");
            esc(out, symbol);
        }
        out.push_str("</li>");
    }
    out.push_str("</ul></section>\n");
}

fn render_checklist(out: &mut String) {
    out.push_str("<section><h2>Checklist</h2><ul class=\"checklist\">");
    const CHECKS: [&str; 9] = [
        "F-CPU and F-I/O types and firmware",
        "F-addresses and F-parameters of each module",
        "F-monitoring times",
        "passivation and reintegration per F-I/O",
        "each user network compared with the original printout or plant function",
        "versions of the library instructions",
        "F-signature recorded",
        "function test of each safety function",
        "acceptance by the responsible person",
    ];
    for item in CHECKS {
        out.push_str("<li><input type=\"checkbox\" disabled>");
        esc(out, item);
        out.push_str("</li>");
    }
    out.push_str("</ul></section>\n");
}

fn render_html(report: &Report) -> String {
    let mut out = String::new();
    out.push_str("<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    out.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    out.push_str("<title>Failsafe blocks - NOT VERIFIED</title>\n<style>\n");
    out.push_str(CSS);
    out.push_str(
        r#"
.not-verified { background: #ffebe9; color: #a40000; border: 2px solid #cf222e; padding: 10px 14px; font-weight: 700; margin-bottom: 16px; }
pre.code { white-space: pre-wrap; overflow-wrap: anywhere; background: #fff; border: 1px solid var(--border); border-radius: 6px; padding: 12px; font-family: var(--mono); font-size: 12px; line-height: 1.35; max-height: none; overflow: visible; }
table.failsafe { width: 100%; border-collapse: collapse; font-size: 12px; margin-bottom: 16px; }
table.failsafe th, table.failsafe td { border: 1px solid var(--border); padding: 4px 6px; text-align: left; vertical-align: top; }
table.failsafe th { background: var(--bg); }
.block-section { margin: 18px 0 26px; break-inside: avoid; }
.block-section h3 { font-size: 15px; margin: 0 0 6px; }
.meta { font-size: 12px; color: var(--muted); margin: 0 0 8px; }
.status { color: #a40000; font-weight: 600; }
.notice { font-size: 12px; }
.checklist { list-style: none; padding: 0; }
.checklist li { margin: 6px 0; }
.checklist input { margin-right: 8px; }
@page {
  size: A4;
  margin: 22mm 12mm 16mm 12mm;
  @top-center { content: "NOT VERIFIED - NOT SAFETY SOURCE. Decoded from compiled blocks for a safety engineer to read"; font-size: 8pt; color: #a40000; }
}
@media print {
  body { background: #fff; font-size: 10pt; }
  header.top, nav.jump { display: none; }
  main { max-width: none; padding: 0; }
  .block-section { break-inside: auto; }
  .table-wrap { overflow: visible; border: 0; }
  pre.code { font-size: 8.5pt; }
  table.failsafe { page-break-inside: auto; }
  tr { page-break-inside: avoid; }
}
</style>
</head>
<body>
<header class="top"><div class="brand"><h1>Failsafe blocks</h1><span class="sub">Decoded from compiled blocks</span></div></header>
<main>
<div class="banner not-verified">NOT VERIFIED - NOT SAFETY SOURCE. Decoded from compiled blocks for a safety engineer to read</div>
"#,
    );
    if report.total == 0 {
        out.push_str("<p>No failsafe blocks in this program.</p>\n");
    } else {
        out.push_str("<p>unknown instructions: ");
        out.push_str(&total_unknown_instructions(report).to_string());
        out.push_str(" in ");
        out.push_str(&report.total.to_string());
        out.push_str(" blocks</p>\n");
        render_counts(&mut out, report);
        let attr = report.blocks.iter().filter(|r| r.attribute_0x40).count();
        if attr > 0 {
            out.push_str("<p class=\"notice\">");
            esc(&mut out, &protection_line(attr, report.total));
            out.push_str("</p>\n");
        }
        if report.counts.get("unknown").copied().unwrap_or(0) > 0 {
            out.push_str("<p class=\"notice\">");
            esc(&mut out, UNKNOWN_NOTE);
            out.push_str("</p>\n");
        }
        let rows: Vec<&BlockReport> = report
            .blocks
            .iter()
            .filter(|r| is_detail_group(&r.group))
            .collect();
        render_list_table(&mut out, &rows);
        render_block_sections(&mut out, &rows);
        render_fio(&mut out, report);
        render_library(&mut out, report);
        render_generated(&mut out, report);
    }
    render_checklist(&mut out);
    out.push_str("</main>\n</body>\n</html>\n");
    out
}
