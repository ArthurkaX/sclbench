//! Style of the panel comparison page, added to the report's own CSS.

pub(super) const EXTRA_CSS: &str = r#"
header.top { position: static; }
main { max-width: 1180px; padding: 16px 20px 32px; }
section { margin-bottom: 18px; }
section.sec-ok {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
  background: var(--card);
  border: 1px solid var(--border);
  border-radius: 8px;
  padding: 9px 14px;
  margin-bottom: 10px;
}
section.sec-ok h2 { margin: 0; font-size: 14px; }
section.sec-ok .one-line { margin: 0; color: var(--muted); font-size: 13px; }
.verdict-card {
  background: var(--card);
  border: 1px solid var(--border);
  border-left: 4px solid var(--blue);
  border-radius: 8px;
  padding: 14px 16px;
  margin-bottom: 12px;
}
.verdict-card.has-diff { border-left-color: var(--red); }
.verdict-card.has-gap { border-left-color: #d4a72c; }
.verdict-card.is-equal { border-left-color: var(--green); }
.verdict-text { margin: 0; font-size: 15px; font-weight: 600; color: var(--ink); }
.verdict-sub { margin: 6px 0 0; font-size: 13px; color: var(--muted); }
.warn-banner {
  background: var(--amber-bg);
  color: var(--amber);
  border: 1px solid #f0d88c;
  border-radius: 6px;
  padding: 8px 12px;
  font-size: 13px;
  margin-top: 10px;
  font-weight: 500;
}
.file-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 12px;
  margin-bottom: 12px;
}
.file-card h3 { margin: 0 0 6px; font-size: 14px; display: flex; align-items: center; gap: 8px; }
.file-meta { width: 100%; border-collapse: collapse; font-size: 12.5px; }
.file-meta th {
  width: 72px;
  text-align: left;
  color: var(--muted);
  font-weight: 500;
  padding: 2px 6px 2px 0;
  vertical-align: top;
}
.file-meta td {
  padding: 2px 0;
  vertical-align: top;
  overflow-wrap: anywhere;
  word-break: break-word;
}
.hash { font-family: var(--mono); font-size: 11.5px; word-break: break-all; }
.not-cmp-card {
  background: #fffdf5;
  border: 1px solid #e6d598;
  border-radius: 8px;
  padding: 12px 16px;
  margin-bottom: 14px;
}
.not-cmp-card h2 { margin: 0 0 8px; font-size: 15px; color: var(--amber); }
.not-cmp-list { margin: 0; padding: 0; list-style: none; font-size: 13px; }
.not-cmp-list li {
  padding: 5px 0;
  border-top: 1px solid #f0e4b8;
  overflow-wrap: anywhere;
  word-break: break-word;
}
.not-cmp-list li:first-child { border-top: none; padding-top: 0; }
.sec-card {
  background: var(--card);
  border: 1px solid var(--border);
  border-radius: 8px;
  padding: 14px 16px;
}
.sec-head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 10px;
}
.sec-head h2 { margin: 0; }
.sec-counts { font-size: 12.5px; color: var(--muted); }
.sub-title { font-size: 13px; font-weight: 600; margin: 12px 0 6px; color: var(--ink); }
.sub-title:first-of-type { margin-top: 4px; }
.table-wrap {
  background: var(--card);
  border: 1px solid var(--border-soft);
  border-radius: 6px;
  overflow: visible;
  margin-bottom: 8px;
}
table.diff {
  width: 100%;
  border-collapse: collapse;
  font-size: 12.5px;
  table-layout: auto;
}
table.diff th, table.diff td {
  padding: 5px 8px;
  border-bottom: 1px solid var(--border-soft);
  text-align: left;
  vertical-align: top;
  overflow-wrap: break-word;
  word-break: normal;
  white-space: pre-wrap;
}
table.diff.screens-tbl { table-layout: fixed; }
table.diff.screens-tbl th:nth-child(1) { width: 22%; }
table.diff.screens-tbl th:nth-child(2) { width: 20%; }
table.diff.screens-tbl th:nth-child(3) { width: 29%; }
table.diff.screens-tbl th:nth-child(4) { width: 29%; }
table.diff th {
  background: var(--bg);
  color: var(--muted);
  font-weight: 600;
  font-size: 12px;
  white-space: nowrap;
}
table.diff tr:last-child td { border-bottom: none; }
table.diff td.mono, table.summary-tbl td.mono { font-family: var(--mono); font-size: 12px; }
table.diff td.num, table.summary-tbl td.num, table.summary-tbl th.num {
  text-align: right;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
table.summary-tbl {
  width: 100%;
  border-collapse: collapse;
  font-size: 12.5px;
}
table.summary-tbl th, table.summary-tbl td {
  padding: 5px 8px;
  border-bottom: 1px solid var(--border-soft);
  text-align: left;
}
table.summary-tbl th { color: var(--muted); font-weight: 600; font-size: 12px; }
table.summary-tbl tr:last-child td { border-bottom: none; }
table.summary-tbl a { color: var(--blue); text-decoration: none; font-weight: 600; }
table.summary-tbl a:hover { text-decoration: underline; }
mark.chg-a {
  background: #ffd8d3;
  color: #82071e;
  padding: 0 2px;
  border-radius: 3px;
}
mark.chg-b {
  background: #c2f5d0;
  color: #116329;
  padding: 0 2px;
  border-radius: 3px;
}
.absent { color: var(--muted); font-style: italic; }
pre.code { max-height: none; overflow: visible; white-space: pre-wrap; overflow-wrap: anywhere; }
@media (max-width: 780px) {
  .file-grid { grid-template-columns: 1fr; }
}
@media print {
  @page { size: auto; margin: 12mm; }
  body {
    background: #fff;
    font-size: 11px;
    -webkit-print-color-adjust: exact;
    print-color-adjust: exact;
  }
  header.top { position: static; padding: 0 0 10px; border-bottom: 1px solid #999; }
  nav.jump { display: none; }
  main { max-width: none; padding: 10px 0 0; }
  footer { max-width: none; padding: 10px 0 0; }
  .card, .sec-card, .verdict-card, .not-cmp-card, section.sec-ok, .table-wrap {
    overflow: visible !important;
    border-color: #bbb;
    break-inside: auto;
  }
  pre, pre.code {
    max-height: none !important;
    overflow: visible !important;
    white-space: pre-wrap !important;
    overflow-wrap: anywhere !important;
  }
  .file-grid { grid-template-columns: 1fr 1fr; }
  table { page-break-inside: auto; width: 100% !important; }
  thead { display: table-header-group; }
  tr { page-break-inside: avoid; break-inside: avoid; }
  h2, h3, .sub-title { break-after: avoid; page-break-after: avoid; }
  table.diff th, table.diff td { font-size: 10px; padding: 3px 5px; }
  table.summary-tbl th, table.summary-tbl td { font-size: 10px; padding: 3px 5px; }
  a { color: var(--ink) !important; text-decoration: none !important; }
  .pill, mark.chg-a, mark.chg-b {
    -webkit-print-color-adjust: exact;
    print-color-adjust: exact;
  }
}
"#;
