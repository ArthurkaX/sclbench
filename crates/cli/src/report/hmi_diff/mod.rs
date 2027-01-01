//! Printable, self-contained HTML report for `sclbench hmi diff A B --html FILE.html`.
//!
//! Renders directly from [`crate::hmi::diff::Report`] (the same structure used
//! for `--json`), never from parsed text. Reuses the report page's CSS and HTML
//! escaping while lifting scroll and height limits so nothing is clipped on paper.

use super::{assets::CSS, base_name_of_str, html::push_escaped, utc_date_today};
use crate::exit::Failure;
use crate::hmi::diff::{
    AlarmRow, ConnectionRow, EntryDiff, FieldPair, LimitRow, ListSummary, RecipeRow, Report,
    ScreenRow, TagRow, TextRow,
};
use sha2::{Digest, Sha256};
use std::fmt::Write;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write as IoWrite};
use std::path::Path;

mod style;
use style::EXTRA_CSS;

/// File identity shown at the top of the report (name only, never a full path).
#[derive(Debug, Clone)]
pub struct FileMeta {
    pub name: String,
    pub size_bytes: u64,
    pub sha256: String,
}

/// Computes file name, byte size and SHA-256 hex digest without holding the whole file in memory.
pub fn file_meta(path: &Path) -> Result<FileMeta, Failure> {
    let mut file =
        File::open(path).map_err(|e| Failure::input(format!("{}: {e}", path.display())))?;
    let size_bytes = file
        .metadata()
        .map_err(|e| Failure::input(format!("{}: {e}", path.display())))?
        .len();
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| Failure::input(format!("{}: {e}", path.display())))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let sha256 = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let name = base_name_of_str(&path.display().to_string()).to_owned();
    Ok(FileMeta {
        name,
        size_bytes,
        sha256,
    })
}

/// Runs `sclbench hmi diff A B` with optional printable HTML output.
pub fn run(a: &Path, b: &Path, json: bool, all: bool, html: Option<&Path>) -> Result<(), Failure> {
    if let Some(path) = html
        && path.exists()
    {
        return Err(Failure::input(format!(
            "{}: already exists",
            path.display()
        )));
    }
    let report = crate::hmi::diff::compare_paths(a, b)?;
    if let Some(path) = html {
        let meta_a = file_meta(a)?;
        let meta_b = file_meta(b)?;
        write_new(path, &report, &meta_a, &meta_b)?;
    }
    if json {
        let text = serde_json::to_string_pretty(&report)
            .map_err(|error| Failure::input(format!("cannot write JSON: {error}")))?;
        outln!("{text}")?;
    } else {
        out!("{}", crate::hmi::diff::text(&report, all))?;
    }
    if report.differs {
        Err(Failure::input_reported())
    } else {
        Ok(())
    }
}

/// Refuses to overwrite an existing output file, then writes the self-contained HTML report.
pub fn write_new(
    path: &Path,
    report: &Report,
    meta_a: &FileMeta,
    meta_b: &FileMeta,
) -> Result<(), Failure> {
    let html = render(report, meta_a, meta_b, &utc_date_today());
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                Failure::input(format!("{}: already exists", path.display()))
            } else {
                Failure::input(format!("cannot create {}: {e}", path.display()))
            }
        })?;
    if let Err(e) = file.write_all(html.as_bytes()) {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(Failure::input(format!(
            "cannot write {}: {e}",
            path.display()
        )));
    }
    Ok(())
}

/// Renders `report` into one self-contained HTML document.
pub fn render(report: &Report, meta_a: &FileMeta, meta_b: &FileMeta, date: &str) -> String {
    let mut out = String::with_capacity(64 * 1024);
    let name_a = base_name_of_str(&meta_a.name);
    let name_b = base_name_of_str(&meta_b.name);

    out.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    out.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    out.push_str("<title>HMI comparison: ");
    push_escaped(&mut out, name_a);
    out.push_str(" vs ");
    push_escaped(&mut out, name_b);
    out.push_str(" — sclbench</title>\n<style>");
    out.push_str(CSS);
    out.push_str(EXTRA_CSS);
    out.push_str("</style>\n</head>\n<body>\n");

    render_header(&mut out, report, name_a, name_b);
    out.push_str("<main>\n");
    render_top(&mut out, report, meta_a, meta_b, name_a, name_b, date);
    render_not_compared(&mut out, report);
    render_tags(&mut out, report);
    render_alarms(&mut out, report);
    render_text_lists(&mut out, report);
    render_screens(&mut out, report);
    render_limits(&mut out, report);
    render_events(&mut out, report);
    render_languages(&mut out, report);
    render_connections(&mut out, report);
    render_recipes(&mut out, report);
    render_not_understood(&mut out, report);
    out.push_str("</main>\n");
    render_footer(&mut out, name_a, name_b, date);
    out.push_str("</body>\n</html>\n");
    out
}

fn count_tags_diff(report: &Report) -> usize {
    let t = &report.tags;
    let only_ext = (t.only_a - t.internal_only_a) + (t.only_b - t.internal_only_b);
    only_ext + t.renamed + t.address_differs + t.type_differs + t.connection_differs
}

fn count_alarms_diff(report: &Report) -> usize {
    let a = &report.alarms;
    a.only_a + a.only_b + a.trigger_differs + a.acknowledge_differs + a.text_differs + a.spaces_only
}

fn count_text_lists_diff(report: &Report) -> usize {
    let l = &report.text_lists;
    l.probably + l.not_paired + l.only_a + l.only_b + l.entries_differ
}

fn count_screens_diff(report: &Report) -> usize {
    report
        .screens
        .as_ref()
        .map_or(0, |s| s.only_a + s.only_b + s.differs)
}

fn count_limits_diff(report: &Report) -> usize {
    report
        .limits
        .as_ref()
        .map_or(0, |l| l.only_a + l.only_b + l.differs)
}

fn count_events_diff(report: &Report) -> usize {
    report
        .events
        .as_ref()
        .map_or(0, |e| e.only_a + e.only_b + e.differs)
}

fn count_languages_diff(report: &Report) -> usize {
    let l = &report.languages;
    l.only_a + l.only_b + l.name_differs
}

fn count_connections_diff(report: &Report) -> usize {
    let c = &report.connections;
    c.only_a + c.only_b + c.differs
}

fn count_recipes_diff(report: &Report) -> usize {
    report
        .recipes
        .as_ref()
        .map_or(0, |r| r.only_a + r.only_b + r.differs)
}

struct SectionCount {
    id: &'static str,
    title: &'static str,
    present: bool,
    in_both: String,
    only_a: usize,
    only_b: usize,
    differs: usize,
    note: String,
}

fn section_counts(report: &Report) -> Vec<SectionCount> {
    let t = &report.tags;
    let a = &report.alarms;
    let tl = &report.text_lists;
    let l = &report.languages;
    let c = &report.connections;

    let mut rows = vec![
        SectionCount {
            id: "tags",
            title: "Tags",
            present: true,
            in_both: if t.renamed > 0 {
                format!("{} ({} renamed)", t.in_both, t.renamed)
            } else {
                t.in_both.to_string()
            },
            only_a: t.only_a - t.internal_only_a,
            only_b: t.only_b - t.internal_only_b,
            differs: t.renamed + t.address_differs + t.type_differs + t.connection_differs,
            note: match (t.internal_only_a, t.internal_only_b) {
                (0, 0) => String::new(),
                (ia, 0) => format!("{ia} internal only in A"),
                (0, ib) => format!("{ib} internal only in B"),
                (ia, ib) => format!("{ia} internal only in A, {ib} in B"),
            },
        },
        SectionCount {
            id: "alarms",
            title: "Alarms",
            present: true,
            in_both: a.in_both.to_string(),
            only_a: a.only_a,
            only_b: a.only_b,
            differs: a.trigger_differs + a.acknowledge_differs + a.text_differs + a.spaces_only,
            note: if a.spaces_only > 0 {
                format!("{} spaces only", a.spaces_only)
            } else {
                String::new()
            },
        },
        SectionCount {
            id: "text-lists",
            title: "Text lists",
            present: true,
            in_both: tl.same.to_string(),
            only_a: tl.only_a,
            only_b: tl.only_b,
            differs: tl.probably + tl.not_paired + tl.entries_differ,
            note: {
                let mut parts = Vec::new();
                if tl.repeated > 0 {
                    parts.push(format!("{} repeated", tl.repeated));
                }
                if tl.only_in_project > 0 {
                    parts.push(format!("{} only in project", tl.only_in_project));
                }
                parts.join(", ")
            },
        },
    ];

    rows.push(match &report.screens {
        Some(s) => SectionCount {
            id: "screens",
            title: "Screens",
            present: true,
            in_both: s.in_both.to_string(),
            only_a: s.only_a,
            only_b: s.only_b,
            differs: s.differs,
            note: String::new(),
        },
        None => SectionCount {
            id: "screens",
            title: "Screens",
            present: false,
            in_both: "-".to_owned(),
            only_a: 0,
            only_b: 0,
            differs: 0,
            note: "not compared".to_owned(),
        },
    });

    rows.push(match &report.limits {
        Some(lm) => SectionCount {
            id: "limits",
            title: "Limits",
            present: true,
            in_both: lm.in_both.to_string(),
            only_a: lm.only_a,
            only_b: lm.only_b,
            differs: lm.differs,
            note: if lm.only_in_project > 0 {
                format!("{} only in project", lm.only_in_project)
            } else {
                String::new()
            },
        },
        None => SectionCount {
            id: "limits",
            title: "Limits",
            present: false,
            in_both: "-".to_owned(),
            only_a: 0,
            only_b: 0,
            differs: 0,
            note: "not compared".to_owned(),
        },
    });

    rows.push(match &report.events {
        Some(ev) => SectionCount {
            id: "events",
            title: "Keys and buttons",
            present: true,
            in_both: ev.in_both.to_string(),
            only_a: ev.only_a,
            only_b: ev.only_b,
            differs: ev.differs,
            note: String::new(),
        },
        None => SectionCount {
            id: "events",
            title: "Keys and buttons",
            present: false,
            in_both: "-".to_owned(),
            only_a: 0,
            only_b: 0,
            differs: 0,
            note: "not compared".to_owned(),
        },
    });

    rows.push(SectionCount {
        id: "languages",
        title: "Languages",
        present: true,
        in_both: l.in_both.to_string(),
        only_a: l.only_a,
        only_b: l.only_b,
        differs: l.name_differs,
        note: String::new(),
    });

    rows.push(SectionCount {
        id: "connections",
        title: "Connections",
        present: true,
        in_both: c.in_both.to_string(),
        only_a: c.only_a,
        only_b: c.only_b,
        differs: c.differs,
        note: String::new(),
    });

    rows.push(match &report.recipes {
        Some(r) => SectionCount {
            id: "recipes",
            title: "Recipes",
            present: true,
            in_both: r.in_both.to_string(),
            only_a: r.only_a,
            only_b: r.only_b,
            differs: r.differs,
            note: String::new(),
        },
        None => SectionCount {
            id: "recipes",
            title: "Recipes",
            present: false,
            in_both: "-".to_owned(),
            only_a: 0,
            only_b: 0,
            differs: 0,
            note: "not compared".to_owned(),
        },
    });

    rows
}

fn render_header(out: &mut String, report: &Report, name_a: &str, name_b: &str) {
    out.push_str("<header class=\"top\"><div class=\"brand\"><h1>HMI Panel Comparison</h1><span class=\"sub\">");
    push_escaped(out, name_a);
    out.push_str(" vs ");
    push_escaped(out, name_b);
    out.push_str("</span></div><nav class=\"jump\">");
    out.push_str("<a href=\"#summary\">Summary</a>");
    if !report.not_compared.is_empty() || !report.explanations.is_empty() {
        out.push_str("<a href=\"#not-compared\">Not compared</a>");
    }
    for row in section_counts(report) {
        let _ = write!(out, "<a href=\"#{}\">", row.id);
        push_escaped(out, row.title);
        out.push_str("</a>");
    }
    if !report.not_understood.is_empty() {
        out.push_str("<a href=\"#not-understood\">Not understood</a>");
    }
    out.push_str("</nav></header>\n");
}

fn verdict_sentence(report: &Report) -> (String, &'static str) {
    let totals = [
        count_tags_diff(report),
        count_alarms_diff(report),
        count_text_lists_diff(report),
        count_screens_diff(report),
        count_limits_diff(report),
        count_events_diff(report),
        count_languages_diff(report),
        count_connections_diff(report),
        count_recipes_diff(report),
    ];
    let diff_items: usize = totals.iter().sum();
    let diff_sections = totals.iter().filter(|&&n| n > 0).count();
    let nc = report.not_compared.len();
    let nu = report.not_understood.len();

    if report.differs {
        let mut msg = format!(
            "Differences were found in what was compared ({diff_items} differing {} across {diff_sections} {}).",
            plural(diff_items, "item", "items"),
            plural(diff_sections, "section", "sections")
        );
        if nc > 0 || nu > 0 {
            let mut gaps = Vec::new();
            if nc > 0 {
                gaps.push(format!("{nc} {} not compared", plural(nc, "item", "items")));
            }
            if nu > 0 {
                gaps.push(format!("{nu} not understood"));
            }
            msg.pop();
            let _ = write!(msg, "; {}.", gaps.join(" and "));
        }
        (msg, "has-diff")
    } else if nc > 0 || nu > 0 {
        let mut gaps = Vec::new();
        if nc > 0 {
            gaps.push(format!(
                "{nc} {} not compared",
                plural(nc, "item was", "items were")
            ));
        }
        if nu > 0 {
            gaps.push(format!(
                "{nu} {} could not be understood",
                plural(nu, "item", "items")
            ));
        }
        (
            format!(
                "No difference was found in what was compared, but {}.",
                gaps.join(" and ")
            ),
            "has-gap",
        )
    } else {
        (
            "Both files are equal in every compared section.".to_owned(),
            "is-equal",
        )
    }
}

fn render_top(
    out: &mut String,
    report: &Report,
    meta_a: &FileMeta,
    meta_b: &FileMeta,
    name_a: &str,
    name_b: &str,
    date: &str,
) {
    out.push_str("<section id=\"summary\">\n");
    out.push_str("<div class=\"file-grid\">\n");
    render_file_card(
        out,
        "A",
        name_a,
        &report.a.format_text,
        report.a.device.as_deref(),
        meta_a,
    );
    render_file_card(
        out,
        "B",
        name_b,
        &report.b.format_text,
        report.b.device.as_deref(),
        meta_b,
    );
    out.push_str("</div>\n");

    let (verdict, cls) = verdict_sentence(report);
    let _ = writeln!(out, "<div class=\"verdict-card {cls}\">");
    out.push_str("<p class=\"verdict-text\">");
    push_escaped(out, &verdict);
    out.push_str("</p><p class=\"verdict-sub\">Compared on ");
    push_escaped(out, date);
    let _ = write!(
        out,
        " · Tags: {} of {} / {} in both",
        report.alike.tags_in_both, report.alike.tags_a, report.alike.tags_b
    );
    if report.alike.tags_renamed > 0 {
        let _ = write!(
            out,
            " ({} renamed, {} paired by address and type)",
            report.alike.tags_renamed, report.alike.tags_paired
        );
    }
    out.push_str("</p>");
    if report.alike.different_projects {
        out.push_str("<div class=\"warn-banner\">These look like different projects: few tags are common.</div>");
    }
    out.push_str("</div>\n");

    out.push_str("<div class=\"card\"><h2 style=\"font-size:15px;margin-bottom:8px\">Counts by section</h2>\n");
    out.push_str("<div class=\"table-wrap\" style=\"margin-bottom:0\"><table class=\"summary-tbl\"><thead><tr>");
    out.push_str("<th>Section</th><th class=\"num\">In both</th><th class=\"num\">Only in A</th><th class=\"num\">Only in B</th><th class=\"num\">Differ</th><th>Status</th><th>Notes</th>");
    out.push_str("</tr></thead><tbody>\n");
    for row in section_counts(report) {
        let total_diff = row.only_a + row.only_b + row.differs;
        let (pill_cls, pill_text) = if !row.present {
            ("muted", "not compared")
        } else if total_diff == 0 {
            ("ok", "no diff")
        } else {
            ("fail", "differs")
        };
        let _ = write!(out, "<tr><td><a href=\"#{}\">", row.id);
        push_escaped(out, row.title);
        let _ = write!(
            out,
            "</a></td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td><span class=\"pill {pill_cls}\">{pill_text}</span></td><td class=\"muted\">",
            row.in_both,
            if row.present {
                row.only_a.to_string()
            } else {
                "-".to_owned()
            },
            if row.present {
                row.only_b.to_string()
            } else {
                "-".to_owned()
            },
            if row.present {
                row.differs.to_string()
            } else {
                "-".to_owned()
            },
        );
        push_escaped(out, &row.note);
        out.push_str("</td></tr>\n");
    }
    if !report.not_compared.is_empty() {
        let _ = writeln!(
            out,
            "<tr><td><a href=\"#not-compared\">Not compared</a></td><td class=\"num\">-</td><td class=\"num\">-</td><td class=\"num\">-</td><td class=\"num\">{}</td><td><span class=\"pill warn\">gap</span></td><td class=\"muted\">listed in full below</td></tr>",
            report.not_compared.len()
        );
    }
    if !report.not_understood.is_empty() {
        let ca = report
            .not_understood
            .iter()
            .filter(|r| r.side == "A")
            .count();
        let cb = report.not_understood.len() - ca;
        let _ = writeln!(
            out,
            "<tr><td><a href=\"#not-understood\">Not understood</a></td><td class=\"num\">-</td><td class=\"num\">{ca}</td><td class=\"num\">{cb}</td><td class=\"num\">{}</td><td><span class=\"pill warn\">unread</span></td><td class=\"muted\">never counted as equal or different</td></tr>",
            report.not_understood.len()
        );
    }
    out.push_str("</tbody></table></div></div>\n</section>\n");
}

fn render_file_card(
    out: &mut String,
    side: &str,
    name: &str,
    format_text: &str,
    device: Option<&str>,
    meta: &FileMeta,
) {
    let _ = writeln!(
        out,
        "<div class=\"card file-card\"><h3><span class=\"pill muted\">File {side}</span> "
    );
    push_escaped(out, name);
    out.push_str("</h3><table class=\"file-meta\"><tbody>");
    out.push_str("<tr><th>Kind</th><td>");
    push_escaped(out, format_text);
    out.push_str("</td></tr>");
    if let Some(dev) = device {
        out.push_str("<tr><th>Device</th><td>");
        push_escaped(out, dev);
        out.push_str("</td></tr>");
    }
    let _ = write!(
        out,
        "<tr><th>Size</th><td>{} ({} bytes)</td></tr>",
        format_bytes(meta.size_bytes),
        meta.size_bytes
    );
    out.push_str("<tr><th>SHA-256</th><td class=\"hash\">");
    push_escaped(out, &meta.sha256);
    out.push_str("</td></tr></tbody></table></div>\n");
}

fn render_not_compared(out: &mut String, report: &Report) {
    if report.not_compared.is_empty() && report.explanations.is_empty() {
        return;
    }
    out.push_str("<section id=\"not-compared\" class=\"not-cmp-card\">\n");
    out.push_str("<h2>Not compared</h2>\n");
    if !report.not_compared.is_empty() {
        out.push_str("<ul class=\"not-cmp-list\">\n");
        for row in &report.not_compared {
            out.push_str("<li>");
            match row.only_in {
                Some(side) => {
                    let _ = write!(out, "<span class=\"pill warn\">only in {side}</span> ");
                }
                None => out.push_str("<span class=\"pill muted\">not compared</span> "),
            }
            push_escaped(out, &row.what);
            if !row.sections.is_empty() {
                out.push_str(" <span class=\"muted\">[");
                push_escaped(out, &row.sections.join(", "));
                out.push_str("]</span>");
            }
            out.push_str("</li>\n");
        }
        out.push_str("</ul>\n");
    }
    if !report.explanations.is_empty() {
        out.push_str("<div class=\"sub-title\" style=\"color:var(--ink)\">Explanations</div><ul class=\"not-cmp-list\">\n");
        for exp in &report.explanations {
            out.push_str("<li>");
            push_escaped(out, exp);
            out.push_str("</li>\n");
        }
        out.push_str("</ul>\n");
    }
    out.push_str("</section>\n");
}

fn render_one_line_section(out: &mut String, id: &str, title: &str, summary: &str) {
    let _ = write!(out, "<section id=\"{id}\" class=\"sec-ok\"><h2>");
    push_escaped(out, title);
    out.push_str("</h2><p class=\"one-line\">");
    push_escaped(out, summary);
    out.push_str("</p></section>\n");
}

fn render_section_open(out: &mut String, id: &str, title: &str, counts: &str) {
    let _ = write!(
        out,
        "<section id=\"{id}\" class=\"sec-card\"><div class=\"sec-head\"><h2>"
    );
    push_escaped(out, title);
    out.push_str("</h2><span class=\"sec-counts\">");
    push_escaped(out, counts);
    out.push_str("</span></div>\n");
}

fn render_tags(out: &mut String, report: &Report) {
    let t = &report.tags;
    let total_diff = count_tags_diff(report);
    let has_any_row = total_diff > 0 || t.internal_only_a > 0 || t.internal_only_b > 0;
    if !has_any_row {
        render_one_line_section(
            out,
            "tags",
            "Tags",
            &format!("No differences ({} in both).", t.in_both),
        );
        return;
    }
    let counts = format!(
        "{} in both ({} renamed) · {} only in A · {} only in B · {} address · {} type · {} connection",
        t.in_both,
        t.renamed,
        t.only_a - t.internal_only_a,
        t.only_b - t.internal_only_b,
        t.address_differs,
        t.type_differs,
        t.connection_differs
    );
    render_section_open(out, "tags", "Tags", &counts);

    if !t.renamed_rows.is_empty() {
        out.push_str("<div class=\"sub-title\">Renamed (paired by address and type)</div>\n");
        out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>A (old name)</th><th>B (new name)</th><th>Address</th><th>Type</th><th>Connection</th></tr></thead><tbody>\n");
        for row in &t.renamed_rows {
            out.push_str("<tr><td class=\"mono\">");
            render_marked_pair_left(out, &row.old, &row.new);
            out.push_str("</td><td class=\"mono\">");
            render_marked_pair_right(out, &row.old, &row.new);
            out.push_str("</td><td class=\"mono\">");
            push_escaped(out, &row.address);
            out.push_str("</td><td>");
            push_escaped(out, &row.type_text);
            out.push_str("</td><td>");
            push_escaped(out, row.connection.as_deref().unwrap_or("internal"));
            out.push_str("</td></tr>\n");
        }
        out.push_str("</tbody></table></div>\n");
    }

    let field_groups = [
        ("Address differs", &t.address_rows),
        ("Type differs", &t.type_rows),
        ("Connection differs", &t.connection_rows),
    ];
    for (label, rows) in field_groups {
        if !rows.is_empty() {
            render_field_pair_table(out, label, "Tag", rows);
        }
    }

    render_tag_only_table(out, "Only in A", &t.only_a_rows);
    render_tag_only_table(out, "Only in B", &t.only_b_rows);
    render_tag_only_table(
        out,
        "Internal only in A (not counted as a difference)",
        &t.internal_only_a_rows,
    );
    render_tag_only_table(
        out,
        "Internal only in B (not counted as a difference)",
        &t.internal_only_b_rows,
    );
    out.push_str("</section>\n");
}

fn render_tag_only_table(out: &mut String, title: &str, rows: &[TagRow]) {
    if rows.is_empty() {
        return;
    }
    let _ = writeln!(out, "<div class=\"sub-title\">{}</div>", title);
    out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>Name</th><th>Address</th><th>Type</th><th>Connection</th></tr></thead><tbody>\n");
    for row in rows {
        out.push_str("<tr><td class=\"mono\">");
        push_escaped(out, &row.name);
        out.push_str("</td><td class=\"mono\">");
        push_escaped(out, &row.address);
        out.push_str("</td><td>");
        push_escaped(out, &row.type_text);
        out.push_str("</td><td>");
        push_escaped(out, row.connection.as_deref().unwrap_or("internal"));
        out.push_str("</td></tr>\n");
    }
    out.push_str("</tbody></table></div>\n");
}

fn render_alarms(out: &mut String, report: &Report) {
    let a = &report.alarms;
    if count_alarms_diff(report) == 0 {
        render_one_line_section(
            out,
            "alarms",
            "Alarms",
            &format!("No differences ({} in both).", a.in_both),
        );
        return;
    }
    let counts = format!(
        "{} in both · {} only in A · {} only in B · {} trigger · {} acknowledge · {} text · {} spaces only",
        a.in_both,
        a.only_a,
        a.only_b,
        a.trigger_differs,
        a.acknowledge_differs,
        a.text_differs,
        a.spaces_only
    );
    render_section_open(out, "alarms", "Alarms", &counts);

    if !a.trigger_rows.is_empty() {
        out.push_str("<div class=\"sub-title\">Trigger differs</div>\n");
        out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>Alarm</th><th>A</th><th>B</th></tr></thead><tbody>\n");
        for row in &a.trigger_rows {
            let _ = write!(
                out,
                "<tr><td class=\"num\">{}</td><td class=\"mono\">",
                row.number
            );
            render_opt_pair(out, row.a.as_deref(), row.b.as_deref(), false);
            out.push_str("</td></tr>\n");
        }
        out.push_str("</tbody></table></div>\n");
    }
    if !a.acknowledge_rows.is_empty() {
        out.push_str("<div class=\"sub-title\">Acknowledge differs</div>\n");
        out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>Alarm</th><th>A</th><th>B</th></tr></thead><tbody>\n");
        for row in &a.acknowledge_rows {
            let _ = write!(
                out,
                "<tr><td class=\"num\">{}</td><td class=\"mono\">",
                row.number
            );
            render_opt_pair(out, row.a.as_deref(), row.b.as_deref(), false);
            out.push_str("</td></tr>\n");
        }
        out.push_str("</tbody></table></div>\n");
    }
    if !a.text_rows.is_empty() {
        out.push_str("<div class=\"sub-title\">Text differs</div>\n");
        out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>Alarm</th><th>Language</th><th>A</th><th>B</th></tr></thead><tbody>\n");
        for row in &a.text_rows {
            let _ = write!(out, "<tr><td class=\"num\">{}</td><td>", row.number);
            push_escaped(out, &row.label());
            out.push_str("</td><td>");
            render_opt_pair(out, row.a.as_deref(), row.b.as_deref(), false);
            out.push_str("</td></tr>\n");
        }
        out.push_str("</tbody></table></div>\n");
    }
    if !a.spaces_only_rows.is_empty() {
        out.push_str("<div class=\"sub-title\">Spaces only (spaces shown as ·)</div>\n");
        out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>Alarm</th><th>Language</th><th>A</th><th>B</th></tr></thead><tbody>\n");
        for row in &a.spaces_only_rows {
            let _ = write!(out, "<tr><td class=\"num\">{}</td><td>", row.number);
            push_escaped(out, &row.label());
            out.push_str("</td><td>");
            render_opt_pair(out, row.a.as_deref(), row.b.as_deref(), true);
            out.push_str("</td></tr>\n");
        }
        out.push_str("</tbody></table></div>\n");
    }
    render_alarm_only_table(out, "Only in A", &a.only_a_rows);
    render_alarm_only_table(out, "Only in B", &a.only_b_rows);
    out.push_str("</section>\n");
}

fn render_alarm_only_table(out: &mut String, title: &str, rows: &[AlarmRow]) {
    if rows.is_empty() {
        return;
    }
    let _ = writeln!(out, "<div class=\"sub-title\">{title}</div>");
    out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>Alarm</th><th>Trigger</th><th>Acknowledge</th><th>Texts</th></tr></thead><tbody>\n");
    for row in rows {
        let _ = write!(
            out,
            "<tr><td class=\"num\">{}</td><td class=\"mono\">",
            row.number
        );
        push_escaped(out, row.trigger.as_deref().unwrap_or("none"));
        out.push_str("</td><td class=\"mono\">");
        push_escaped(out, row.acknowledge.as_deref().unwrap_or("none"));
        out.push_str("</td><td>");
        push_escaped(out, &format_text_rows(&row.texts));
        out.push_str("</td></tr>\n");
    }
    out.push_str("</tbody></table></div>\n");
}

fn render_text_lists(out: &mut String, report: &Report) {
    let tl = &report.text_lists;
    let total_diff = count_text_lists_diff(report);
    if total_diff == 0 && tl.only_in_project == 0 {
        let rep = if tl.repeated > 0 {
            format!(", {} repeated", tl.repeated)
        } else {
            String::new()
        };
        render_one_line_section(
            out,
            "text-lists",
            "Text lists",
            &format!("No differences ({} same{rep}).", tl.same),
        );
        return;
    }
    let counts = format!(
        "{} in A · {} in B · {} same · {} probably · {} not paired · {} only in A · {} only in B · {} entries differ",
        tl.a_count,
        tl.b_count,
        tl.same,
        tl.probably,
        tl.not_paired,
        tl.only_a,
        tl.only_b,
        tl.entries_differ
    );
    render_section_open(out, "text-lists", "Text lists", &counts);

    if !tl.differ_rows.is_empty() {
        out.push_str("<div class=\"sub-title\">Entries differ</div>\n");
        out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>List</th><th>Entry</th><th>A</th><th>B</th></tr></thead><tbody>\n");
        for row in &tl.differ_rows {
            render_entry_diffs(out, &row.name, &row.entries);
        }
        out.push_str("</tbody></table></div>\n");
    }
    if !tl.probably_rows.is_empty() {
        out.push_str("<div class=\"sub-title\">Probably the same list (differing entries)</div>\n");
        out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>Match</th><th>Entry</th><th>A</th><th>B</th></tr></thead><tbody>\n");
        for row in &tl.probably_rows {
            let label = match (&row.name, &row.other) {
                (Some(name), _) => format!("probably {name} ({} #{})", row.side, row.list.index),
                (None, Some(other)) => format!(
                    "A {} / B {}",
                    format_list_summary(&row.list),
                    format_list_summary(other)
                ),
                (None, None) => format!("{} {}", row.side, format_list_summary(&row.list)),
            };
            render_entry_diffs(out, &label, &row.entries);
        }
        out.push_str("</tbody></table></div>\n");
    }
    render_list_only_table(out, "Not paired in A", &tl.not_paired_a_rows);
    render_list_only_table(out, "Not paired in B", &tl.not_paired_b_rows);
    render_list_only_table(out, "Only in A", &tl.only_a_rows);
    render_list_only_table(out, "Only in B", &tl.only_b_rows);
    render_list_only_table(
        out,
        "Only in the project (not counted as a difference)",
        &tl.only_in_project_rows,
    );
    out.push_str("</section>\n");
}

fn render_entry_diffs(out: &mut String, list_label: &str, entries: &[EntryDiff]) {
    for entry in entries {
        let a_str = entry.a.as_deref().map(format_text_rows);
        let b_str = entry.b.as_deref().map(format_text_rows);
        out.push_str("<tr><td>");
        push_escaped(out, list_label);
        out.push_str("</td><td class=\"mono\">");
        push_escaped(out, &entry.value);
        out.push_str("</td><td>");
        render_opt_pair(out, a_str.as_deref(), b_str.as_deref(), false);
        out.push_str("</td></tr>\n");
    }
}

fn render_list_only_table(out: &mut String, title: &str, rows: &[ListSummary]) {
    if rows.is_empty() {
        return;
    }
    let _ = writeln!(out, "<div class=\"sub-title\">{title}</div>");
    out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>List</th><th>Tag</th><th>Address</th><th class=\"num\">Entries</th></tr></thead><tbody>\n");
    for row in rows {
        out.push_str("<tr><td>");
        push_escaped(
            out,
            row.name.as_deref().unwrap_or(&format!("#{}", row.index)),
        );
        out.push_str("</td><td class=\"mono\">");
        push_escaped(out, row.tag.as_deref().unwrap_or("-"));
        out.push_str("</td><td class=\"mono\">");
        push_escaped(out, row.address.as_deref().unwrap_or("-"));
        let _ = writeln!(out, "</td><td class=\"num\">{}</td></tr>", row.entries);
    }
    out.push_str("</tbody></table></div>\n");
}

fn render_screens(out: &mut String, report: &Report) {
    let Some(s) = &report.screens else {
        render_one_line_section(out, "screens", "Screens", "Not compared for this pair.");
        return;
    };
    if count_screens_diff(report) == 0 {
        render_one_line_section(
            out,
            "screens",
            "Screens",
            &format!("No differences ({} in both).", s.in_both),
        );
        return;
    }
    let counts = format!(
        "{} in both · {} only in A · {} only in B · {} differ",
        s.in_both, s.only_a, s.only_b, s.differs
    );
    render_section_open(out, "screens", "Screens", &counts);

    if !s.differ_rows.is_empty() {
        out.push_str("<div class=\"sub-title\">Screens that differ</div>\n");
        out.push_str("<div class=\"table-wrap\"><table class=\"diff screens-tbl\"><thead><tr><th>Screen</th><th>Field</th><th>A</th><th>B</th></tr></thead><tbody>\n");
        for row in &s.differ_rows {
            let who = match row.number {
                Some(number) => format!("{number} {}", row.name),
                None => row.name.clone(),
            };
            for field in &row.fields {
                out.push_str("<tr><td>");
                push_escaped(out, &who);
                out.push_str("</td><td>");
                push_escaped(out, &field.name);
                out.push_str("</td><td>");
                render_marked_pair_left(out, &field.a, &field.b);
                out.push_str("</td><td>");
                render_marked_pair_right(out, &field.a, &field.b);
                out.push_str("</td></tr>\n");
            }
        }
        out.push_str("</tbody></table></div>\n");
    }
    render_screen_only_table(out, "Only in A", &s.only_a_rows);
    render_screen_only_table(out, "Only in B", &s.only_b_rows);
    out.push_str("</section>\n");
}

fn render_screen_only_table(out: &mut String, title: &str, rows: &[ScreenRow]) {
    if rows.is_empty() {
        return;
    }
    let _ = writeln!(out, "<div class=\"sub-title\">{title}</div>");
    out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>Screen</th><th>Size</th><th class=\"num\">Widgets</th></tr></thead><tbody>\n");
    for row in rows {
        out.push_str("<tr><td>");
        push_escaped(out, &row.who());
        let _ = writeln!(
            out,
            "</td><td class=\"mono\">{}x{}</td><td class=\"num\">{}</td></tr>",
            row.width, row.height, row.widgets
        );
    }
    out.push_str("</tbody></table></div>\n");
}

fn render_limits(out: &mut String, report: &Report) {
    let Some(lm) = &report.limits else {
        render_one_line_section(out, "limits", "Limits", "Not compared for this pair.");
        return;
    };
    if count_limits_diff(report) == 0 && lm.only_in_project == 0 {
        render_one_line_section(
            out,
            "limits",
            "Limits",
            &format!("No differences ({} in both).", lm.in_both),
        );
        return;
    }
    let counts = format!(
        "{} in both · {} only in A · {} only in B · {} differ{}",
        lm.in_both,
        lm.only_a,
        lm.only_b,
        lm.differs,
        if lm.only_in_project > 0 {
            format!(" · {} only in project", lm.only_in_project)
        } else {
            String::new()
        }
    );
    render_section_open(out, "limits", "Limits", &counts);

    if !lm.differ_rows.is_empty() {
        out.push_str("<div class=\"sub-title\">Limits that differ</div>\n");
        out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>Limit</th><th>Field</th><th>A</th><th>B</th></tr></thead><tbody>\n");
        for row in &lm.differ_rows {
            let who = row.name.as_deref().unwrap_or("?");
            for field in &row.fields {
                out.push_str("<tr><td class=\"mono\">");
                push_escaped(out, who);
                out.push_str("</td><td>");
                push_escaped(out, &field.name);
                out.push_str("</td><td class=\"mono\">");
                render_marked_pair_left(out, &field.a, &field.b);
                out.push_str("</td><td class=\"mono\">");
                render_marked_pair_right(out, &field.a, &field.b);
                out.push_str("</td></tr>\n");
            }
        }
        out.push_str("</tbody></table></div>\n");
    }
    render_limit_only_table(out, "Only in A", &lm.only_a_rows);
    render_limit_only_table(out, "Only in B", &lm.only_b_rows);
    render_limit_only_table(
        out,
        "Only in the project (tag on no screen that was read; not counted as a difference)",
        &lm.only_in_project_rows,
    );
    out.push_str("</section>\n");
}

fn render_limit_only_table(out: &mut String, title: &str, rows: &[LimitRow]) {
    if rows.is_empty() {
        return;
    }
    let _ = writeln!(out, "<div class=\"sub-title\">{title}</div>");
    out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>Name</th><th>Tag</th><th>Address</th><th>Range</th><th>Type</th><th>Auth</th></tr></thead><tbody>\n");
    for row in rows {
        out.push_str("<tr><td class=\"mono\">");
        push_escaped(out, &row.who());
        out.push_str("</td><td class=\"mono\">");
        push_escaped(out, row.tag.as_deref().unwrap_or("-"));
        out.push_str("</td><td class=\"mono\">");
        push_escaped(out, row.address.as_deref().unwrap_or("-"));
        out.push_str("</td><td class=\"mono\">");
        push_escaped(out, &row.range);
        let _ = write!(out, "</td><td class=\"num\">{}</td><td>", row.value_type);
        match row.auth_level {
            Some(v) => {
                let _ = write!(out, "{v}");
            }
            None => out.push_str("none"),
        }
        out.push_str("</td></tr>\n");
    }
    out.push_str("</tbody></table></div>\n");
}

fn render_events(out: &mut String, report: &Report) {
    let Some(ev) = &report.events else {
        render_one_line_section(
            out,
            "events",
            "Keys and buttons",
            "Not compared for this pair.",
        );
        return;
    };
    if count_events_diff(report) == 0 {
        render_one_line_section(
            out,
            "events",
            "Keys and buttons",
            &format!("No differences ({} in both).", ev.in_both),
        );
        return;
    }
    let counts = format!(
        "{} in both · {} only in A · {} only in B · {} differ",
        ev.in_both, ev.only_a, ev.only_b, ev.differs
    );
    render_section_open(out, "events", "Keys and buttons", &counts);
    out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>Scope</th><th>Key / widget</th><th>Trigger</th><th>A</th><th>B</th></tr></thead><tbody>\n");
    for row in &ev.rows {
        out.push_str("<tr><td>");
        push_escaped(out, row.screen.as_deref().unwrap_or("global"));
        out.push_str("</td><td class=\"mono\">");
        push_escaped(out, &row.key);
        out.push_str("</td><td>");
        push_escaped(out, &row.trigger);
        out.push_str("</td><td class=\"mono\">");
        render_opt_pair(out, row.a.as_deref(), row.b.as_deref(), false);
        out.push_str("</td></tr>\n");
    }
    out.push_str("</tbody></table></div>\n</section>\n");
}

fn render_languages(out: &mut String, report: &Report) {
    let l = &report.languages;
    if count_languages_diff(report) == 0 {
        render_one_line_section(
            out,
            "languages",
            "Languages",
            &format!("No differences ({} in both).", l.in_both),
        );
        return;
    }
    let counts = format!(
        "{} in both · {} only in A · {} only in B · {} name differs",
        l.in_both, l.only_a, l.only_b, l.name_differs
    );
    render_section_open(out, "languages", "Languages", &counts);
    if !l.differ_rows.is_empty() {
        render_field_pair_table(out, "Name differs", "Language", &l.differ_rows);
    }
    if !l.only_a_rows.is_empty() {
        out.push_str("<div class=\"sub-title\">Only in A</div><div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>Language</th></tr></thead><tbody>\n");
        for row in &l.only_a_rows {
            out.push_str("<tr><td>");
            push_escaped(out, &row.label());
            out.push_str("</td></tr>\n");
        }
        out.push_str("</tbody></table></div>\n");
    }
    if !l.only_b_rows.is_empty() {
        out.push_str("<div class=\"sub-title\">Only in B</div><div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>Language</th></tr></thead><tbody>\n");
        for row in &l.only_b_rows {
            out.push_str("<tr><td>");
            push_escaped(out, &row.label());
            out.push_str("</td></tr>\n");
        }
        out.push_str("</tbody></table></div>\n");
    }
    out.push_str("</section>\n");
}

fn render_connections(out: &mut String, report: &Report) {
    let c = &report.connections;
    if count_connections_diff(report) == 0 {
        render_one_line_section(
            out,
            "connections",
            "Connections",
            &format!("No differences ({} in both).", c.in_both),
        );
        return;
    }
    let counts = format!(
        "{} in both · {} only in A · {} only in B · {} differ",
        c.in_both, c.only_a, c.only_b, c.differs
    );
    render_section_open(out, "connections", "Connections", &counts);
    if !c.differ_rows.is_empty() {
        out.push_str("<div class=\"sub-title\">Connections that differ</div>\n");
        out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>Connection</th><th>Field</th><th>A</th><th>B</th></tr></thead><tbody>\n");
        for row in &c.differ_rows {
            for field in &row.fields {
                out.push_str("<tr><td class=\"mono\">");
                push_escaped(out, &row.name);
                out.push_str("</td><td>");
                push_escaped(out, &field.name);
                out.push_str("</td><td class=\"mono\">");
                render_marked_pair_left(out, &field.a, &field.b);
                out.push_str("</td><td class=\"mono\">");
                render_marked_pair_right(out, &field.a, &field.b);
                out.push_str("</td></tr>\n");
            }
        }
        out.push_str("</tbody></table></div>\n");
    }
    render_connection_only_table(out, "Only in A", &c.only_a_rows);
    render_connection_only_table(out, "Only in B", &c.only_b_rows);
    out.push_str("</section>\n");
}

fn render_connection_only_table(out: &mut String, title: &str, rows: &[ConnectionRow]) {
    if rows.is_empty() {
        return;
    }
    let _ = writeln!(out, "<div class=\"sub-title\">{title}</div>");
    out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>Name</th><th>Details</th></tr></thead><tbody>\n");
    for row in rows {
        out.push_str("<tr><td class=\"mono\">");
        push_escaped(out, &row.name);
        out.push_str("</td><td class=\"mono\">");
        if let Some(d) = &row.details {
            let _ = write!(
                out,
                "device={} network type={} PLC address={} rack={} slot={}",
                d.device_index, d.network_type, d.plc_address, d.rack, d.slot
            );
        } else {
            out.push('-');
        }
        out.push_str("</td></tr>\n");
    }
    out.push_str("</tbody></table></div>\n");
}

fn render_recipes(out: &mut String, report: &Report) {
    let Some(r) = &report.recipes else {
        render_one_line_section(out, "recipes", "Recipes", "Not compared for this pair.");
        return;
    };
    if count_recipes_diff(report) == 0 {
        render_one_line_section(
            out,
            "recipes",
            "Recipes",
            &format!("No differences ({} in both).", r.in_both),
        );
        return;
    }
    let counts = format!(
        "{} in both · {} only in A · {} only in B · {} differ",
        r.in_both, r.only_a, r.only_b, r.differs
    );
    render_section_open(out, "recipes", "Recipes", &counts);
    if !r.differ_rows.is_empty() {
        out.push_str("<div class=\"sub-title\">Recipes that differ</div>\n");
        out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>Element</th><th>Field</th><th>A</th><th>B</th></tr></thead><tbody>\n");
        for row in &r.differ_rows {
            for field in &row.fields {
                out.push_str("<tr><td class=\"mono\">");
                push_escaped(out, &row.element);
                out.push_str("</td><td>");
                push_escaped(out, &field.name);
                out.push_str("</td><td class=\"mono\">");
                render_marked_pair_left(out, &field.a, &field.b);
                out.push_str("</td><td class=\"mono\">");
                render_marked_pair_right(out, &field.a, &field.b);
                out.push_str("</td></tr>\n");
            }
        }
        out.push_str("</tbody></table></div>\n");
    }
    render_recipe_only_table(out, "Only in A", &r.only_a_rows);
    render_recipe_only_table(out, "Only in B", &r.only_b_rows);
    out.push_str("</section>\n");
}

fn render_recipe_only_table(out: &mut String, title: &str, rows: &[RecipeRow]) {
    if rows.is_empty() {
        return;
    }
    let _ = writeln!(out, "<div class=\"sub-title\">{title}</div>");
    out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>Element</th><th>Tag</th><th>Address</th><th>Type</th></tr></thead><tbody>\n");
    for row in rows {
        out.push_str("<tr><td class=\"mono\">");
        push_escaped(out, &row.element);
        out.push_str("</td><td class=\"mono\">");
        push_escaped(out, row.tag.as_deref().unwrap_or("-"));
        out.push_str("</td><td class=\"mono\">");
        push_escaped(out, row.address.as_deref().unwrap_or("-"));
        out.push_str("</td><td>");
        push_escaped(out, row.type_text.as_deref().unwrap_or("-"));
        out.push_str("</td></tr>\n");
    }
    out.push_str("</tbody></table></div>\n");
}

fn render_not_understood(out: &mut String, report: &Report) {
    if report.not_understood.is_empty() {
        return;
    }
    let ca = report
        .not_understood
        .iter()
        .filter(|r| r.side == "A")
        .count();
    let cb = report.not_understood.len() - ca;
    let counts = format!(
        "{} total ({ca} in A, {cb} in B; never counted as equal or different)",
        report.not_understood.len()
    );
    render_section_open(out, "not-understood", "Not understood", &counts);
    out.push_str("<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>Side</th><th>Kind</th><th>Item</th><th>Section</th><th>Reason</th></tr></thead><tbody>\n");
    for row in &report.not_understood {
        let item = match (&row.name, row.number) {
            (Some(name), Some(num)) => format!("{name} [{num}]"),
            (Some(name), None) => name.clone(),
            (None, Some(num)) => format!("[{num}]"),
            (None, None) => "-".to_owned(),
        };
        out.push_str("<tr><td>");
        push_escaped(out, row.side);
        out.push_str("</td><td>");
        push_escaped(out, row.kind);
        out.push_str("</td><td class=\"mono\">");
        push_escaped(out, &item);
        out.push_str("</td><td>");
        push_escaped(out, row.section.as_deref().unwrap_or("-"));
        out.push_str("</td><td>");
        push_escaped(out, &row.reason);
        out.push_str("</td></tr>\n");
    }
    out.push_str("</tbody></table></div>\n</section>\n");
}

fn render_field_pair_table(out: &mut String, title: &str, item_label: &str, rows: &[FieldPair]) {
    let _ = writeln!(out, "<div class=\"sub-title\">{title}</div>");
    let _ = writeln!(
        out,
        "<div class=\"table-wrap\"><table class=\"diff\"><thead><tr><th>{item_label}</th><th>A</th><th>B</th></tr></thead><tbody>"
    );
    for row in rows {
        out.push_str("<tr><td class=\"mono\">");
        push_escaped(out, &row.name);
        out.push_str("</td><td class=\"mono\">");
        render_marked_pair_left(out, &row.a, &row.b);
        out.push_str("</td><td class=\"mono\">");
        render_marked_pair_right(out, &row.a, &row.b);
        out.push_str("</td></tr>\n");
    }
    out.push_str("</tbody></table></div>\n");
}

/// Renders both `<td>` cell contents (closing the A cell and opening the B cell).
fn render_opt_pair(out: &mut String, a: Option<&str>, b: Option<&str>, show_spaces: bool) {
    match (a, b) {
        (Some(la), Some(rb)) => {
            let la_s = if show_spaces {
                la.replace(' ', "·")
            } else {
                la.to_owned()
            };
            let rb_s = if show_spaces {
                rb.replace(' ', "·")
            } else {
                rb.to_owned()
            };
            render_marked_pair_left(out, &la_s, &rb_s);
            out.push_str("</td><td>");
            render_marked_pair_right(out, &la_s, &rb_s);
        }
        (Some(la), None) => {
            out.push_str("<mark class=\"chg-a\">");
            push_escaped(out, la);
            out.push_str("</mark></td><td><span class=\"absent\">absent</span>");
        }
        (None, Some(rb)) => {
            out.push_str("<span class=\"absent\">absent</span></td><td><mark class=\"chg-b\">");
            push_escaped(out, rb);
            out.push_str("</mark>");
        }
        (None, None) => {
            out.push_str(
                "<span class=\"absent\">absent</span></td><td><span class=\"absent\">absent</span>",
            );
        }
    }
}

/// Finds the common prefix and suffix byte boundaries between two strings (UTF-8 safe).
fn diff_bounds(a: &str, b: &str) -> (usize, usize, usize) {
    let mut prefix = 0usize;
    for (ca, cb) in a.chars().zip(b.chars()) {
        if ca != cb {
            break;
        }
        prefix += ca.len_utf8();
    }
    let a_rest = &a[prefix..];
    let b_rest = &b[prefix..];
    let mut suffix = 0usize;
    for (ca, cb) in a_rest.chars().rev().zip(b_rest.chars().rev()) {
        if ca != cb {
            break;
        }
        suffix += ca.len_utf8();
    }
    (prefix, a.len() - suffix, b.len() - suffix)
}

fn render_marked_span(out: &mut String, text: &str, start: usize, end: usize, cls: &str) {
    push_escaped(out, &text[..start]);
    if start < end {
        let _ = write!(out, "<mark class=\"{cls}\">");
        let changed = &text[start..end];
        if changed.chars().all(char::is_whitespace) {
            // A mark over blanks alone is easy to miss, on paper above all.
            push_escaped(out, &changed.replace(' ', "·"));
        } else {
            push_escaped(out, changed);
        }
        out.push_str("</mark>");
    }
    push_escaped(out, &text[end..]);
}

fn render_marked_pair_left(out: &mut String, a: &str, b: &str) {
    let (prefix, a_end, _) = diff_bounds(a, b);
    render_marked_span(out, a, prefix, a_end, "chg-a");
}

fn render_marked_pair_right(out: &mut String, a: &str, b: &str) {
    let (prefix, _, b_end) = diff_bounds(a, b);
    render_marked_span(out, b, prefix, b_end, "chg-b");
}

fn format_text_rows(texts: &[TextRow]) -> String {
    if texts.is_empty() {
        return "<none>".to_owned();
    }
    texts
        .iter()
        .map(|t| format!("{}: \"{}\"", t.label(), t.text))
        .collect::<Vec<_>>()
        .join(" | ")
}

fn format_list_summary(summary: &ListSummary) -> String {
    match (&summary.name, &summary.tag, &summary.address) {
        (Some(n), Some(t), Some(a)) => format!("{n} ({t} {a}, {} entries)", summary.entries),
        (Some(n), Some(t), None) => format!("{n} ({t}, {} entries)", summary.entries),
        (Some(n), None, Some(a)) => format!("{n} ({a}, {} entries)", summary.entries),
        (Some(n), None, None) => format!("{n} ({} entries)", summary.entries),
        (None, Some(t), Some(a)) => format!("{t} ({a}, {} entries)", summary.entries),
        (None, Some(t), None) => format!("{t} ({} entries)", summary.entries),
        (None, None, Some(a)) => format!("{a} ({} entries)", summary.entries),
        (None, None, None) => format!("#{} ({} entries)", summary.index, summary.entries),
    }
}

fn format_bytes(bytes: u64) -> String {
    if bytes < 1000 {
        format!("{bytes} B")
    } else if bytes < 1_000_000 {
        format!("{:.1} KB", bytes as f64 / 1000.0)
    } else {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    }
}

fn plural<'a>(n: usize, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 { one } else { many }
}

fn render_footer(out: &mut String, name_a: &str, name_b: &str, date: &str) {
    let version = env!("CARGO_PKG_VERSION");
    out.push_str("<footer><span>Generated by sclbench v");
    push_escaped(out, version);
    out.push_str(" on ");
    push_escaped(out, date);
    out.push_str("</span><span>");
    push_escaped(out, name_a);
    out.push_str(" vs ");
    push_escaped(out, name_b);
    out.push_str("</span></footer>\n");
}

#[cfg(test)]
mod tests;
