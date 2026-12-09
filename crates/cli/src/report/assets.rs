//! Inline CSS and vanilla JS for the self-contained HTML report.

pub const CSS: &str = r#"
:root {
  --bg: #f6f8fa;
  --card: #ffffff;
  --ink: #1f2328;
  --muted: #57606a;
  --border: #d0d7de;
  --border-soft: #eaeef2;
  --green: #1a7f37;
  --green-bg: #dafbe1;
  --blue: #0969da;
  --blue-bg: #ddf4ff;
  --amber: #9a6700;
  --amber-bg: #fff8c5;
  --red: #cf222e;
  --red-bg: #ffebe9;
  --gray: #6e7781;
  --gray-bg: #eaeef2;
  --mono: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", monospace;
  --sans: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif;
}
* { box-sizing: border-box; }
body {
  margin: 0;
  font-family: var(--sans);
  font-size: 14px;
  line-height: 1.5;
  color: var(--ink);
  background: var(--bg);
}
header.top {
  background: var(--card);
  border-bottom: 1px solid var(--border);
  padding: 14px 24px;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  position: sticky;
  top: 0;
  z-index: 10;
}
section[id] { scroll-margin-top: 64px; }
.brand { display: flex; align-items: baseline; gap: 10px; flex-wrap: wrap; }
.brand h1 { margin: 0; font-size: 18px; font-weight: 600; }
.brand .sub { color: var(--muted); font-size: 13px; }
nav.jump { display: flex; gap: 14px; font-size: 13px; }
nav.jump a { color: var(--blue); text-decoration: none; font-weight: 500; }
nav.jump a:hover { text-decoration: underline; }
main { max-width: 1320px; margin: 0 auto; padding: 20px 24px 40px; }
section { margin-bottom: 28px; }
h2 { font-size: 16px; font-weight: 600; margin: 0 0 12px; display: flex; align-items: center; gap: 8px; }
h3 { font-size: 14px; font-weight: 600; margin: 0 0 8px; color: var(--ink); }
.grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(300px, 1fr)); gap: 14px; }
.card {
  background: var(--card);
  border: 1px solid var(--border);
  border-radius: 8px;
  padding: 16px;
}
.pill {
  display: inline-block;
  padding: 1px 8px;
  border-radius: 999px;
  font-size: 12px;
  font-weight: 500;
  line-height: 1.6;
  white-space: nowrap;
}
.pill.ok { background: var(--green-bg); color: var(--green); }
.pill.prop { background: var(--blue-bg); color: var(--blue); }
.pill.warn { background: var(--amber-bg); color: var(--amber); }
.pill.fail { background: var(--red-bg); color: var(--red); }
.pill.muted { background: var(--gray-bg); color: var(--gray); }
.chips { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 8px; }
.chip {
  background: var(--bg);
  border: 1px solid var(--border);
  border-radius: 6px;
  padding: 3px 9px;
  font-size: 12px;
}
.chip strong { font-weight: 600; }
.bar-row { margin-bottom: 12px; }
.bar-row:last-child { margin-bottom: 0; }
.bar-head { display: flex; justify-content: space-between; font-size: 13px; margin-bottom: 4px; gap: 8px; flex-wrap: wrap; }
.bar-meta { color: var(--muted); font-size: 12px; }
.bar {
  height: 10px;
  border-radius: 5px;
  background: var(--gray-bg);
  overflow: hidden;
  display: flex;
}
.bar > span { height: 100%; display: block; }
.seg-ok { background: var(--green); }
.seg-prop { background: var(--blue); }
.seg-warn { background: #d4a72c; }
.seg-muted { background: #8c959f; }
.legend { display: flex; flex-wrap: wrap; gap: 12px; font-size: 12px; color: var(--muted); margin-top: 8px; }
.dot { display: inline-block; width: 9px; height: 9px; border-radius: 50%; margin-right: 4px; vertical-align: middle; }
.kv { width: 100%; border-collapse: collapse; font-size: 13px; }
.kv td, .kv th { padding: 5px 8px; border-bottom: 1px solid var(--border-soft); text-align: left; }
.kv th { color: var(--muted); font-weight: 500; }
.kv tr:last-child td { border-bottom: none; }
.kv td.num, .kv th.num { text-align: right; font-variant-numeric: tabular-nums; }
.muted { color: var(--muted); }
.reason-list { margin: 10px 0 0; padding: 0; list-style: none; font-size: 12px; }
.reason-list li { display: flex; justify-content: space-between; gap: 8px; padding: 4px 0; border-top: 1px solid var(--border-soft); }
.reason-count { font-weight: 600; color: var(--amber); font-variant-numeric: tabular-nums; }
.empty-box {
  background: var(--card);
  border: 1px dashed var(--border);
  border-radius: 8px;
  padding: 18px;
  color: var(--muted);
  font-size: 13px;
}
.toolbar {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  align-items: center;
  margin-bottom: 10px;
}
.search {
  flex: 1 1 240px;
  max-width: 420px;
  padding: 6px 10px;
  border: 1px solid var(--border);
  border-radius: 6px;
  font-size: 13px;
  background: var(--card);
  color: var(--ink);
}
.filter-btn {
  padding: 5px 10px;
  border: 1px solid var(--border);
  border-radius: 6px;
  background: var(--card);
  color: var(--ink);
  font-size: 12px;
  cursor: pointer;
}
.filter-btn.active {
  background: var(--blue);
  border-color: var(--blue);
  color: #fff;
}
.count-note { margin-left: auto; font-size: 12px; color: var(--muted); }
.table-wrap {
  background: var(--card);
  border: 1px solid var(--border);
  border-radius: 8px;
  overflow-x: auto;
}
table.blocks { width: 100%; border-collapse: collapse; font-size: 13px; table-layout: fixed; }
table.blocks thead th:nth-child(1) { width: 92px; }
table.blocks thead th:nth-child(2) { width: 22%; }
table.blocks thead th:nth-child(3) { width: 72px; }
table.blocks thead th:nth-child(4) { width: 96px; }
table.blocks thead th:nth-child(6) { width: 215px; }
table.blocks tbody td { overflow: hidden; text-overflow: ellipsis; }
table.blocks thead th {
  text-align: left;
  padding: 8px 10px;
  background: var(--bg);
  border-bottom: 1px solid var(--border);
  font-weight: 600;
  color: var(--muted);
  cursor: pointer;
  user-select: none;
  white-space: nowrap;
}
table.blocks thead th:hover { color: var(--ink); }
table.blocks thead th.sort-asc::after { content: " ▲"; font-size: 10px; }
table.blocks thead th.sort-desc::after { content: " ▼"; font-size: 10px; }
table.blocks tbody tr.brow { cursor: pointer; }
table.blocks tbody tr.brow:hover { background: #f3f7fc; }
table.blocks tbody tr.brow.open { background: #eaf2ff; }
table.blocks tbody td {
  padding: 7px 10px;
  border-bottom: 1px solid var(--border-soft);
  vertical-align: top;
}
table.blocks td.mono { font-family: var(--mono); font-weight: 600; white-space: nowrap; }
table.blocks td.num { text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap; }
.refusal-sub { display: block; font-size: 11px; color: var(--muted); margin-top: 2px; max-width: 420px; }
tr.detail-row td { padding: 0; background: #fbfcfd; border-bottom: 2px solid var(--blue); }
.viewer { padding: 12px 16px 16px; }
.outcomes { display: flex; flex-wrap: wrap; gap: 6px 18px; margin-bottom: 10px; font-size: 12px; }
.outcome b { text-transform: capitalize; font-weight: 600; }
.viewer-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 8px;
}
.tabs { display: flex; gap: 6px; flex-wrap: wrap; }
.tab-btn {
  padding: 5px 11px;
  border: 1px solid var(--border);
  border-radius: 6px;
  background: var(--card);
  color: var(--ink);
  font-size: 12px;
  font-weight: 500;
  cursor: pointer;
}
.tab-btn.active { background: var(--ink); color: #fff; border-color: var(--ink); }
.viewer-actions { display: flex; gap: 6px; }
.btn-sm {
  padding: 4px 10px;
  border: 1px solid var(--border);
  border-radius: 6px;
  background: var(--card);
  color: var(--ink);
  font-size: 12px;
  cursor: pointer;
}
.btn-sm:hover { background: var(--bg); }
.banner {
  background: var(--amber-bg);
  color: var(--amber);
  border: 1px solid #f0d88c;
  border-radius: 6px;
  padding: 6px 10px;
  font-size: 12px;
  margin-bottom: 8px;
}
.note-line {
  background: var(--bg);
  color: var(--muted);
  border: 1px solid var(--border-soft);
  border-radius: 6px;
  padding: 5px 10px;
  font-size: 12px;
  margin-bottom: 8px;
}
pre.code {
  margin: 0;
  padding: 12px 14px;
  background: var(--card);
  border: 1px solid var(--border);
  border-radius: 6px;
  font-family: var(--mono);
  font-size: 12.5px;
  line-height: 1.48;
  overflow: auto;
  max-height: 540px;
  tab-size: 4;
}
pre.code i { font-style: normal; }
pre.code .k { color: #0550ae; font-weight: 600; }
pre.code .t { color: #8250df; }
pre.code .c { color: #6e7781; font-style: italic; }
pre.code .s { color: #0a3069; }
pre.code .q { color: #116329; font-weight: 600; }
pre.code .n { color: #953800; }
pre.code .f { color: #6639ba; }
pre.code .b { color: #0550ae; }
pre.code .a { color: #6e7781; }
pre.code .l { color: #9a6700; font-weight: 600; }
pre.code .v { color: #24292f; font-weight: 600; }
footer {
  max-width: 1320px;
  margin: 0 auto;
  padding: 14px 24px 30px;
  border-top: 1px solid var(--border);
  color: var(--muted);
  font-size: 12px;
  display: flex;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px;
}
details.run-items { margin-top: 6px; }
details.run-items summary { cursor: pointer; font-size: 12px; color: var(--blue); }
"#;

pub const JS: &str = r#"
(function () {
  const dataEl = document.getElementById('block-data');
  const CODE = dataEl ? JSON.parse(dataEl.textContent) : {};
  const NAMED_LABEL = document.body.dataset.proposed === '1'
    ? 'SCL (with proposed)'
    : 'SCL (with names)';

  document.querySelectorAll('.prog-blocks').forEach(initProgram);

  function initProgram(section) {
    const table = section.querySelector('table.blocks');
    const tbody = table.querySelector('tbody');
    const search = section.querySelector('.search');
    const countNote = section.querySelector('.count-note');
    const filterBtns = Array.from(section.querySelectorAll('.filter-btn'));
    const headers = Array.from(table.querySelectorAll('thead th'));
    const rows = Array.from(tbody.querySelectorAll('tr.brow'));

    let activeFilter = 'all';
    let sortCol = null;
    let sortAsc = true;
    let openId = null;
    let detailRow = null;

    function closeDetail() {
      if (detailRow) {
        detailRow.remove();
        detailRow = null;
      }
      if (openId) {
        const prev = tbody.querySelector('tr.brow.open');
        if (prev) prev.classList.remove('open');
        openId = null;
      }
    }

    function applyFilter() {
      const q = (search.value || '').trim().toLowerCase();
      let shown = 0;
      rows.forEach(function (tr) {
        let matchLift = activeFilter === 'all' || tr.dataset.lift === activeFilter;
        if (activeFilter.indexOf(':') > 0) {
          const kb = activeFilter.split(':');
          matchLift = tr.dataset[kb[0]] === kb[1];
        }
        const matchText = !q || (tr.dataset.search || '').includes(q);
        const visible = matchLift && matchText;
        tr.style.display = visible ? '' : 'none';
        if (visible) shown += 1;
        if (!visible && tr.dataset.id === openId) closeDetail();
      });
      countNote.textContent = 'Showing ' + shown + ' of ' + rows.length + ' blocks';
    }

    filterBtns.forEach(function (btn) {
      btn.addEventListener('click', function () {
        activeFilter = btn.dataset.filter;
        filterBtns.forEach(function (b) { b.classList.toggle('active', b === btn); });
        applyFilter();
      });
    });

    search.addEventListener('input', applyFilter);

    headers.forEach(function (th, idx) {
      th.addEventListener('click', function () {
        const key = th.dataset.sort;
        if (!key) return;
        if (sortCol === idx) {
          sortAsc = !sortAsc;
        } else {
          sortCol = idx;
          sortAsc = true;
        }
        headers.forEach(function (h, i) {
          h.classList.toggle('sort-asc', i === sortCol && sortAsc);
          h.classList.toggle('sort-desc', i === sortCol && !sortAsc);
        });
        closeDetail();
        const numeric = th.dataset.type === 'num';
        rows.sort(function (a, b) {
          const av = a.dataset[key] || '';
          const bv = b.dataset[key] || '';
          const cmp = numeric
            ? (Number(av) - Number(bv))
            : av.localeCompare(bv, undefined, { numeric: true, sensitivity: 'base' });
          return sortAsc ? cmp : -cmp;
        });
        rows.forEach(function (tr) { tbody.appendChild(tr); });
      });
    });

    tbody.addEventListener('click', function (ev) {
      const tr = ev.target.closest('tr.brow');
      if (!tr) return;
      const id = tr.dataset.id;
      if (openId === id) {
        closeDetail();
        return;
      }
      closeDetail();
      openId = id;
      tr.classList.add('open');
      detailRow = buildDetail(tr, CODE[id] || {});
      tr.insertAdjacentElement('afterend', detailRow);
    });

    document.addEventListener('keydown', function (ev) {
      if (ev.key === 'Escape' && openId) closeDetail();
    });

    function buildDetail(tr, payload) {
      const dtr = document.createElement('tr');
      dtr.className = 'detail-row';
      const td = document.createElement('td');
      td.colSpan = headers.length;
      const box = document.createElement('div');
      box.className = 'viewer';

      const outcomes = document.createElement('div');
      outcomes.className = 'outcomes';
      let parsed = [];
      try { parsed = JSON.parse(tr.dataset.outcomes || '[]'); } catch (e) { parsed = []; }
      parsed.forEach(function (o) {
        const item = document.createElement('span');
        item.className = 'outcome';
        const lab = document.createElement('b');
        lab.textContent = o.kind + ' ';
        const pill = document.createElement('span');
        pill.className = 'pill ' + o.badge;
        pill.textContent = o.outcome;
        item.appendChild(lab);
        item.appendChild(pill);
        if (o.note) item.appendChild(document.createTextNode(' ' + o.note));
        outcomes.appendChild(item);
      });
      if (parsed.length) box.appendChild(outcomes);

      const tabs = [];
      if (payload.stl) tabs.push({ id: 'stl', label: 'STL', html: payload.stl, note: null });
      if (payload.scl_anon) {
        tabs.push({ id: 'scl_anon', label: 'SCL (no names)', html: payload.scl_anon, note: null });
        if (payload.scl_named) {
          tabs.push({ id: 'scl_named', label: NAMED_LABEL, html: payload.scl_named, note: null });
        } else {
          tabs.push({
            id: 'scl_named',
            label: NAMED_LABEL,
            html: payload.scl_anon,
            note: 'No name changes apply to this block yet (identical to SCL without names).'
          });
        }
      }

      let currentTab = payload.scl_named ? 'scl_named' : (payload.scl_anon ? 'scl_anon' : 'stl');

      const bar = document.createElement('div');
      bar.className = 'viewer-bar';
      const tabWrap = document.createElement('div');
      tabWrap.className = 'tabs';

      const pre = document.createElement('pre');
      pre.className = 'code';
      const noteEl = document.createElement('div');
      noteEl.className = 'note-line';
      noteEl.style.display = 'none';

      function showTab(tabId) {
        currentTab = tabId;
        const t = tabs.find(function (x) { return x.id === tabId; }) || tabs[0];
        Array.from(tabWrap.children).forEach(function (b) {
          b.classList.toggle('active', b.dataset.tab === (t && t.id));
        });
        if (!t) {
          pre.textContent = 'No decoded text available for this block.';
          noteEl.style.display = 'none';
          return;
        }
        pre.innerHTML = t.html;
        if (t.note) {
          noteEl.textContent = t.note;
          noteEl.style.display = '';
        } else {
          noteEl.style.display = 'none';
        }
      }

      tabs.forEach(function (t) {
        const b = document.createElement('button');
        b.type = 'button';
        b.className = 'tab-btn';
        b.dataset.tab = t.id;
        b.textContent = t.label;
        b.addEventListener('click', function () { showTab(t.id); });
        tabWrap.appendChild(b);
      });

      const actions = document.createElement('div');
      actions.className = 'viewer-actions';
      const copyBtn = document.createElement('button');
      copyBtn.type = 'button';
      copyBtn.className = 'btn-sm';
      copyBtn.textContent = 'Copy';
      copyBtn.addEventListener('click', function () {
        if (navigator.clipboard) {
          navigator.clipboard.writeText(pre.textContent || '');
          copyBtn.textContent = 'Copied';
          setTimeout(function () { copyBtn.textContent = 'Copy'; }, 1200);
        }
      });
      const closeBtn = document.createElement('button');
      closeBtn.type = 'button';
      closeBtn.className = 'btn-sm';
      closeBtn.textContent = 'Close';
      closeBtn.addEventListener('click', closeDetail);
      actions.appendChild(copyBtn);
      actions.appendChild(closeBtn);

      bar.appendChild(tabWrap);
      bar.appendChild(actions);
      box.appendChild(bar);

      if (payload.refusal) {
        const ban = document.createElement('div');
        ban.className = 'banner';
        ban.textContent = 'Not lifted to SCL yet: ' + payload.refusal;
        box.appendChild(ban);
      }

      box.appendChild(noteEl);
      box.appendChild(pre);
      td.appendChild(box);
      dtr.appendChild(td);
      showTab(currentTab);
      return dtr;
    }

    applyFilter();
  }
})();
"#;
