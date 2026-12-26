//! Self-contained HTML report for `sclbench verify OFFLINE UPLOAD --reconcile --html FILE`.

use super::{
    assets::CSS,
    base_name_of_str,
    html::{highlight_html, push_escaped},
};
use crate::{
    exit::Failure,
    highlight::Lang,
    project::{
        merge::Resolved,
        reconcile::{Entry, Kind, Reconciled, SideMeta},
    },
};
use std::{collections::BTreeMap, fmt::Write, fs, path::Path};

const EXTRA_CSS: &str = r#"
.table-wrap { overflow-x: auto; }
table.rec { width: 100%; border-collapse: collapse; font-size: 13px; background: var(--card); border: 1px solid var(--border); border-radius: 8px; }
table.rec th, table.rec td { padding: 7px 10px; border-bottom: 1px solid var(--border-soft); text-align: left; vertical-align: top; }
table.rec th { background: var(--bg); font-weight: 600; color: var(--muted); font-size: 12px; }
table.rec tr:last-child td { border-bottom: none; }
.mono { font-family: var(--mono); font-size: 12px; }
details.diff-box { margin-top: 6px; }
details.diff-box > summary { cursor: pointer; color: var(--blue); font-size: 12px; font-weight: 500; }
.split { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; margin-top: 8px; }
@media (max-width: 960px) { .split { grid-template-columns: 1fr; } }
.pane { border: 1px solid var(--border); border-radius: 6px; background: var(--bg); overflow: hidden; }
.pane-head { padding: 4px 10px; font-size: 12px; font-weight: 600; border-bottom: 1px solid var(--border); background: var(--card); color: var(--muted); }
.pane pre { margin: 0; padding: 10px; font-family: var(--mono); font-size: 12px; line-height: 1.45; overflow-x: auto; max-height: 460px; }
.i, i.k { color: #cf222e; font-style: normal; }
i.t { color: #0550ae; font-style: normal; }
i.c { color: #6e7781; font-style: italic; }
i.s, i.q { color: #0a3069; font-style: normal; }
i.n, i.b { color: #0550ae; font-style: normal; }
i.f { color: #8250df; font-style: normal; }
i.l { color: #953800; font-style: normal; }
table.vals { width: 100%; border-collapse: collapse; margin-top: 6px; font-size: 12px; font-family: var(--mono); }
table.vals th, table.vals td { padding: 4px 8px; border: 1px solid var(--border-soft); }
table.vals th { background: var(--bg); font-family: var(--sans); color: var(--muted); }
.note-muted { color: var(--muted); font-size: 12px; margin-top: 6px; }
"#;

const ORDER: [Kind; 9] = [
    Kind::InterfaceEqual,
    Kind::CodeDiffers,
    Kind::DbLayout,
    Kind::OnlyUpload,
    Kind::DbValues,
    Kind::OnlyOffline,
    Kind::UdtOffline,
    Kind::CodeEqual,
    Kind::DbEqual,
];

/// Writes the self-contained HTML reconcile report to `path`.
pub fn write(
    path: &Path,
    reconciled: &Reconciled,
    offline: &Path,
    upload: &Path,
) -> Result<(), Failure> {
    let off_str = offline.display().to_string();
    let upl_str = upload.display().to_string();
    let off_label = base_name_of_str(&off_str);
    let upl_label = base_name_of_str(&upl_str);
    write_with_decisions(path, reconciled, off_label, upl_label, &BTreeMap::new())
}

/// Writes the self-contained HTML reconcile report for `sclbench merge report`.
pub fn run_store(
    store_path: &Path,
    out: &Path,
    folder: Option<&str>,
    offline_folder: Option<&str>,
) -> Result<(), Failure> {
    let inputs = crate::project::merge::report_inputs(store_path, folder, offline_folder)?;
    write_with_decisions(
        out,
        inputs.reconciled(),
        inputs.offline_label(),
        inputs.upload_label(),
        inputs.decisions(),
    )
}

/// Writes the self-contained HTML reconcile report with per-block decisions.
pub fn write_with_decisions(
    path: &Path,
    reconciled: &Reconciled,
    offline_label: &str,
    upload_label: &str,
    decisions: &BTreeMap<String, Resolved>,
) -> Result<(), Failure> {
    let html = render_with_decisions(reconciled, offline_label, upload_label, decisions);
    fs::write(path, html).map_err(|e| Failure::input(format!("{}: {e}", path.display())))
}

/// Renders `reconciled` into a self-contained HTML document.
pub fn render(reconciled: &Reconciled, offline_label: &str, upload_label: &str) -> String {
    render_with_decisions(reconciled, offline_label, upload_label, &BTreeMap::new())
}

/// Renders `reconciled` into a self-contained HTML document with per-block decisions.
pub fn render_with_decisions(
    reconciled: &Reconciled,
    offline_label: &str,
    upload_label: &str,
    decisions: &BTreeMap<String, Resolved>,
) -> String {
    let mut out = String::with_capacity(64 * 1024);
    let date = super::utc_date_today();
    let version = env!("CARGO_PKG_VERSION");

    out.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    out.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    out.push_str("<title>Reconcile: ");
    push_escaped(&mut out, offline_label);
    out.push_str(" vs ");
    push_escaped(&mut out, upload_label);
    out.push_str(" — sclbench</title>\n<style>");
    out.push_str(CSS);
    out.push_str(EXTRA_CSS);
    out.push_str("</style>\n</head>\n<body>\n");

    render_header(&mut out, reconciled, offline_label, upload_label);
    out.push_str("<main>\n");
    render_summary(&mut out, reconciled);
    for &kind in &ORDER {
        let rows: Vec<&Entry> = reconciled
            .entries()
            .iter()
            .filter(|e| e.kind() == kind)
            .collect();
        if !rows.is_empty() {
            render_class_section(&mut out, kind, &rows, decisions);
        }
    }
    out.push_str("</main>\n<footer class=\"note-muted\" style=\"max-width:1320px;margin:0 auto;padding:0 24px 28px\">");
    let _ = write!(out, "sclbench {version} · {date} · ");
    push_escaped(&mut out, offline_label);
    out.push_str(" vs ");
    push_escaped(&mut out, upload_label);
    out.push_str("</footer>\n</body>\n</html>\n");
    out
}

fn render_header(out: &mut String, reconciled: &Reconciled, off: &str, upl: &str) {
    out.push_str(
        "<header class=\"top\"><div class=\"brand\"><h1>Reconcile</h1><span class=\"sub\">",
    );
    push_escaped(out, off);
    out.push_str(" (offline) vs ");
    push_escaped(out, upl);
    out.push_str(" (upload)</span></div><nav class=\"jump\">");
    for &kind in &ORDER {
        let count = reconciled.count(kind);
        if count == 0 {
            continue;
        }
        let _ = write!(out, "<a href=\"#{}\">", kind.key());
        push_escaped(out, kind.label());
        let _ = write!(out, " ({count})</a>");
    }
    out.push_str("</nav></header>\n");
}

fn pill_class(kind: Kind) -> &'static str {
    match kind {
        Kind::CodeEqual | Kind::DbEqual => "ok",
        Kind::DbValues | Kind::OnlyOffline => "warn",
        Kind::CodeDiffers | Kind::InterfaceEqual | Kind::DbLayout | Kind::OnlyUpload => "fail",
        Kind::UdtOffline => "muted",
    }
}

fn render_summary(out: &mut String, reconciled: &Reconciled) {
    out.push_str(
        "<section id=\"summary\"><div class=\"card\"><h2>Summary</h2><div class=\"chips\">",
    );
    if reconciled.upload_empty() {
        out.push_str("<p class=\"note-fail\">Error: upload folder ");
        push_escaped(out, reconciled.new_folder());
        out.push_str(" has no blocks: nothing to compare (only offline blocks are listed).</p>");
    }
    for &kind in &ORDER {
        let count = reconciled.count(kind);
        let cls = pill_class(kind);
        let _ = write!(out, "<span class=\"chip\"><span class=\"pill {cls}\">");
        push_escaped(out, kind.label());
        let _ = write!(out, "</span> <strong>{count}</strong></span>");
    }
    out.push_str("</div>");
    let cd = reconciled.count(Kind::CodeDiffers) + reconciled.count(Kind::InterfaceEqual);
    if cd > 0 {
        let crate::project::reconcile::DateCounts {
            offline: off,
            upload: upl,
            same,
            unknown: unk,
        } = reconciled.code_differs_by_date();
        let _ = write!(
            out,
            "<p class=\"note-muted\">code differs {cd}: offline newer by date <strong>{off}</strong>, \
             upload newer by date <strong>{upl}</strong>, same date <strong>{same}</strong>"
        );
        if unk > 0 {
            let _ = write!(out, ", date unknown <strong>{unk}</strong>");
        }
        out.push_str(" (by date — evidence, not proof).</p>");
    }
    out.push_str("</div></section>\n");
}

fn render_class_section(
    out: &mut String,
    kind: Kind,
    rows: &[&Entry],
    decisions: &BTreeMap<String, Resolved>,
) {
    let key = kind.key();
    let cls = pill_class(kind);
    let collapsed = matches!(kind, Kind::CodeEqual | Kind::DbEqual);
    let _ = write!(out, "<section id=\"{key}\"><h2><span class=\"pill {cls}\">");
    push_escaped(out, kind.label());
    let _ = write!(out, "</span> ({})</h2>", rows.len());
    if collapsed {
        out.push_str("<details><summary>Show blocks</summary>");
    }
    out.push_str("<div class=\"table-wrap\"><table class=\"rec\"><thead><tr>");
    out.push_str("<th>Block</th><th>Offline</th><th>Upload</th><th>Dates (code / iface)</th><th>Differs</th><th>Notes</th><th>Decision</th>");
    out.push_str("</tr></thead><tbody>");
    for entry in rows {
        render_row(out, entry, decisions.get(entry.name()));
    }
    out.push_str("</tbody></table></div>");
    if collapsed {
        out.push_str("</details>");
    }
    out.push_str("</section>\n");
}

fn fmt_side(meta: Option<&SideMeta>) -> String {
    let Some(m) = meta else {
        return "—".to_owned();
    };
    format!(
        "{} · {} B / if {} B / loc {}",
        crate::project::equivalence::language(m.language()),
        m.code_len(),
        m.interface_len(),
        m.local_data_len()
    )
}

fn fmt_dates(entry: &Entry) -> String {
    let one = |meta: Option<&SideMeta>| match meta {
        Some(m) => {
            let c = m.code_time().map_or_else(|| "-".to_owned(), |t| t.date());
            let i = m
                .interface_time()
                .map_or_else(|| "-".to_owned(), |t| t.date());
            format!("{c} / {i}")
        }
        None => "—".to_owned(),
    };
    format!(
        "off: {}<br>upl: {}",
        one(entry.offline()),
        one(entry.upload())
    )
}

fn render_row(out: &mut String, entry: &Entry, decision: Option<&Resolved>) {
    out.push_str("<tr><td class=\"mono\"><strong>");
    push_escaped(out, entry.name());
    out.push_str("</strong>");
    if let Some(hint) = entry.renumber_note() {
        out.push_str("<br><span class=\"note-muted\">renumbered? ");
        push_escaped(out, &hint);
        out.push_str("</span>");
    }
    out.push_str("</td><td class=\"mono\">");
    push_escaped(out, &fmt_side(entry.offline()));
    out.push_str("</td><td class=\"mono\">");
    push_escaped(out, &fmt_side(entry.upload()));
    let _ = write!(out, "</td><td class=\"mono\">{}</td><td>", fmt_dates(entry));
    if entry.fields().is_empty() {
        out.push('—');
    } else {
        push_escaped(out, &entry.fields().join(", "));
    }
    out.push_str("</td><td>");
    if entry.notes().is_empty() {
        out.push('—');
    } else {
        push_escaped(out, &entry.notes().join("; "));
    }
    out.push_str("</td><td>");
    match decision {
        Some(res) => {
            let (cls, label, reason) = match res {
                Resolved::Decided { choice, reason } => {
                    ("ok", format!("decided: {choice}"), reason.as_str())
                }
                Resolved::Stale { choice, reason } => {
                    ("warn", format!("stale: {choice}"), reason.as_str())
                }
                Resolved::Undecided => ("fail", "undecided".to_owned(), ""),
                Resolved::Default(choice) => ("muted", format!("default: {choice}"), ""),
            };
            let _ = write!(out, "<span class=\"pill {cls}\">");
            push_escaped(out, &label);
            out.push_str("</span>");
            if !reason.is_empty() {
                out.push_str("<br><span class=\"note-muted\">");
                push_escaped(out, reason);
                out.push_str("</span>");
            }
        }
        None => {
            let dec_cls = if entry.kind().default_decision() == "undecided" {
                "fail"
            } else {
                "muted"
            };
            let _ = write!(out, "<span class=\"pill {dec_cls}\">");
            push_escaped(out, entry.kind().default_decision());
            out.push_str("</span>");
        }
    }
    out.push_str("</td></tr>");

    if let Some(detail) = entry.detail() {
        render_detail_row(out, detail);
    }
}

fn render_detail_row(out: &mut String, detail: &crate::project::reconcile::BlockDetail) {
    if detail.offline_stl().is_some() || detail.upload_stl().is_some() {
        out.push_str("<tr><td colspan=\"7\"><details class=\"diff-box\"><summary>Show STL side by side</summary><div class=\"split\">");
        render_stl_pane(out, "Offline", detail.offline_stl());
        render_stl_pane(out, "Upload", detail.upload_stl());
        out.push_str("</div></details></td></tr>");
    }
    if !detail.value_diffs().is_empty() {
        out.push_str("<tr><td colspan=\"7\"><details class=\"diff-box\"><summary>");
        let _ = write!(out, "Changed values ({})", detail.total_value_diffs());
        out.push_str("</summary><table class=\"vals\"><thead><tr><th>Member</th><th>Offline</th><th>Upload</th></tr></thead><tbody>");
        for v in detail.value_diffs() {
            out.push_str("<tr><td>");
            push_escaped(out, v.member());
            out.push_str("</td><td>");
            push_escaped(out, v.offline());
            out.push_str("</td><td>");
            push_escaped(out, v.upload());
            out.push_str("</td></tr>");
        }
        out.push_str("</tbody></table>");
        if detail.total_value_diffs() > detail.value_diffs().len() {
            let more = detail.total_value_diffs() - detail.value_diffs().len();
            let _ = write!(
                out,
                "<p class=\"note-muted\">Showing {} of {} changed values (+{more} more).</p>",
                detail.value_diffs().len(),
                detail.total_value_diffs()
            );
        }
        out.push_str("</details></td></tr>");
    }
}

fn render_stl_pane(out: &mut String, title: &str, text: Option<&str>) {
    out.push_str("<div class=\"pane\"><div class=\"pane-head\">");
    push_escaped(out, title);
    out.push_str("</div><pre>");
    match text {
        Some(t) => out.push_str(&highlight_html(Lang::Stl, t)),
        None => out.push('—'),
    }
    out.push_str("</pre></div>");
}
