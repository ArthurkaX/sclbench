#!/usr/bin/env python3
"""Metric of names: proposals of .sclb stores against the compiled original's own names (truth).

  name_metric.py pairs       BIN TRUTH.sclb LABEL=PROPOSED.sclb... [--out F]
  name_metric.py judge-sheet BIN TRUTH.sclb LABEL=PROPOSED.sclb... --out DIR [--cache TSV...] [--rows N]
  name_metric.py tally       BIN TRUTH.sclb LABEL=PROPOSED.sclb... [--cache TSV...] [--index TSV --judge TSV...]
  name_metric.py ab          BIN TRUTH.sclb LABEL=PROPOSED.sclb... --out DIR [--n 36] [--seed S] [--context-proj P] [--sample KEY.tsv] [--comments] [--no-truth]
  name_metric.py ab-tally    KEY.tsv VOTES.tsv

Kinds: var (variables and DB members, `FB30.IN0`), block (FC/FB/DB/OB/UDT symbols), symbol
(M/T/C and other addresses), io (I/Q/PI/PQ). Pairs are by positional name: the same address
or STAT/IN/OUT path in both stores. Verdicts: same / close / wrong (rubric fixed before the run
report); a pair equal letter for letter (case aside) is `same` with no judge; a truth with
no name of its own (the address shown, empty) is `none` and not counted.
"""
import argparse
import collections
import csv
import hashlib
import html
import json
import random
import re
import statistics
import string
import subprocess
import sys

BLOCK_RE = re.compile(r'^(FC|FB|DB|OB|UDT|SFC|SFB) ?\d+$')
IO_RE = re.compile(r'^(I|Q|E|A|PIW|PQW|PEW|PAW|IW|QW|ID|QD|IB|QB|PIB|PQB|PID|PQD) ?\d+')
PLACEHOLDER_RE = re.compile(r'^[A-Za-z]{0,6}[MTCIQ]\d+(_\d+)?$')
# a declaration's name when no declaration text names it (mc7 positional_name): not the author's
POSITIONAL_RE = re.compile(r'^(IN|OUT|IO|STAT|TEMP)\d+$')
KINDS = ('var', 'block', 'symbol', 'io')
VERDICTS = ('same', 'close', 'wrong')
RANK = {v: i for i, v in enumerate(VERDICTS)}
PAIR_COLS = ['label', 'kind', 'item', 'type', 'truth', 'truth_comment', 'proposed',
             'proposed_comment', 'source', 'unused']


def run_json(binary, *args):
    """JSON of one CLI call; None where the CLI answers in text (an instance DB)."""
    done = subprocess.run([binary, *args, '--json'], capture_output=True, text=True)
    try:
        return json.loads(done.stdout)
    except ValueError:
        if done.returncode:
            # a failing CLI is not an empty store: say so, the caller counts it as missing
            print(f'{" ".join(args)}: exit {done.returncode}: {done.stderr.strip()[:200]}', file=sys.stderr)
        return None


def kind_of(addr):
    if BLOCK_RE.match(addr):
        return 'block'
    return 'io' if IO_RE.match(addr) else 'symbol'


def last_segment(name):
    return name.split('.')[-1]


def load_proposals(binary, path):
    """id -> (comment, source) of the proposals waiting, from `names --json`."""
    rows = run_json(binary, 'names', path, '--status', 'proposed') or []
    return {r['id']: (r.get('comment') or '', r.get('source') or '') for r in rows}


def pick(rec, props):
    """The newest proposal waiting of a declaration: (name, comment, source); else the name the
    layer accepted (its shown name ends otherwise than the declared one), as `read_store` does."""
    plist = rec.get('proposed') or []
    if not plist:
        given = last_segment(rec.get('name') or '')
        if 'declared' in rec and given != last_segment(rec['declared']):
            return given, rec.get('comment') or '', 'accepted'
        return '', '', ''
    p = max(plist, key=lambda x: x['id'])
    comment, source = props.get(p['id'], (p.get('comment') or '', p.get('source') or ''))
    return last_segment(p['name']), comment, source


def load_store(binary, path):
    """(kind, item) -> record, for symbols, blocks and the variables of every block."""
    props = load_proposals(binary, path)
    out = {}
    syms = run_json(binary, 'symbols', path) or []
    blocks = []
    for s in syms:
        addr = s['var']
        kind = kind_of(addr)
        if kind == 'block':
            blocks.append(addr.replace(' ', ''))
        name, pcom, src = pick(s, props)
        out[(kind, addr)] = dict(type=s.get('type', ''), shown=s['name'], comment=s.get('comment') or '',
                                 prop=name, pcomment=pcom, source=src, unused=not s.get('users'))
    for b in blocks:
        for v in run_json(binary, 'vars', path, b) or []:
            name, pcom, src = pick(v, props)
            out[('var', f"{b}.{v['var']}")] = dict(
                type=v.get('type', ''), shown=last_segment(v['name']), comment=v.get('comment') or '',
                prop=name, pcomment=pcom, source=src, unused=bool(v.get('unused')))
    return out


def has_no_name(kind, item, shown):
    """Truth without a name of its own: nothing shown, or the address itself."""
    if not shown:
        return True
    if kind == 'var':
        return bool(POSITIONAL_RE.match(shown.rsplit('.', 1)[-1]))
    # a name made of the address (AreaM200_0 for M200.0) is the author's placeholder, as the address itself
    return shown.replace(' ', '') == item.replace(' ', '') or bool(PLACEHOLDER_RE.match(shown))


def parse_labels(items):
    pairs = []
    for it in items:
        label, _, path = it.partition('=')
        if not path:
            sys.exit(f'LABEL=PATH expected: {it}')
        pairs.append((label, path))
    return pairs


def build_pairs(binary, truth, labels):
    """Rows of every label against the truth: one dict per truth item the label's store has."""
    tstore = load_store(binary, truth)
    rows = []
    for label, path in labels:
        store = load_store(binary, path)
        for key, p in store.items():
            t = tstore.get(key)
            if t is None:
                continue
            kind, item = key
            rows.append(dict(label=label, kind=kind, item=item, type=p['type'], truth=t['shown'],
                             truth_comment=t['comment'], proposed=p['prop'], proposed_comment=p['pcomment'],
                             source=p['source'], unused=p['unused'], none=has_no_name(kind, item, t['shown'])))
    return rows


def equal_ci(r):
    return bool(r['proposed']) and r['proposed'].lower() == r['truth'].lower()


def pair_key(r):
    return (r['kind'], r['item'], r['truth'], r['proposed'])


def none_key(r):
    # `none` says the truth has no name of its own: whatever any label proposed
    return (r['kind'], r['item'], r['truth'])


def none_items(cache):
    return {k[:3] for k, v in cache.items() if v == 'none'}


def read_cache(paths):
    cache = {}
    for path in paths:
        with open(path, newline='') as f:
            for r in csv.DictReader(f, delimiter='\t'):
                v = (r.get('majority') or r.get('verdict') or '').strip().lower()
                if v not in RANK and v != 'none':
                    if v:
                        print(f'{path}: verdict {v!r} ignored', file=sys.stderr)
                    continue
                if v:
                    cache[(r['kind'], r['item'], r['truth'], r['proposed'])] = v
    return cache


def to_judge(rows, cache):
    """Unique pairs that need a verdict, in a stable order."""
    seen, out, nones = set(), [], none_items(cache)
    for r in rows:
        k = pair_key(r)
        if r['none'] or none_key(r) in nones or not r['proposed'] or equal_ci(r) or k in cache or k in seen:
            continue
        seen.add(k)
        out.append(r)
    return sorted(out, key=lambda r: pair_key(r))


def write_tsv(path_or_file, cols, rows):
    f = open(path_or_file, 'w', newline='') if isinstance(path_or_file, str) else path_or_file
    w = csv.DictWriter(f, fieldnames=cols, delimiter='\t', lineterminator='\n', extrasaction='ignore')
    w.writeheader()
    w.writerows(rows)
    if isinstance(path_or_file, str):
        f.close()


def cmd_pairs(a):
    rows = build_pairs(a.bin, a.truth, parse_labels(a.labels))
    write_tsv(a.out if a.out else sys.stdout, PAIR_COLS, rows)


def cmd_judge_sheet(a):
    import os
    rows = to_judge(build_pairs(a.bin, a.truth, parse_labels(a.labels)), read_cache(a.cache))
    os.makedirs(a.out, exist_ok=True)
    idx = [dict(id=i, kind=r['kind'], item=r['item'], truth=r['truth'], proposed=r['proposed']) for i, r in enumerate(rows)]
    write_tsv(os.path.join(a.out, 'index.tsv'), ['id', 'kind', 'item', 'truth', 'proposed'], idx)
    cols = ['id', 'kind', 'item', 'type', 'truth', 'proposed']
    for n, start in enumerate(range(0, len(rows), a.rows)):
        chunk = [dict(r, id=start + j) for j, r in enumerate(rows[start:start + a.rows])]
        write_tsv(os.path.join(a.out, f'sheet-{n:02d}.tsv'), cols, chunk)
    print(f'{len(rows)} pairs to judge, {-(-len(rows) // a.rows)} sheets in {a.out}', file=sys.stderr)


def read_judges(index, files):
    """Majority verdict per pair key from judge files `id<TAB>verdict` and the sheet index."""
    keys = {}
    with open(index, newline='') as f:
        for r in csv.DictReader(f, delimiter='\t'):
            keys[r['id']] = (r['kind'], r['item'], r['truth'], r['proposed'])
    votes = collections.defaultdict(list)
    for path in files:
        with open(path, newline='') as f:
            for r in csv.DictReader(f, delimiter='\t'):
                v = (r.get('verdict') or '').strip().lower()
                if r['id'] in keys and (v in RANK or v == 'none'):
                    votes[keys[r['id']]].append(v)
                elif r['id'] in keys:
                    print(f'{path}: id {r["id"]}: verdict {v!r} ignored', file=sys.stderr)
    return {k: majority(v) for k, v in votes.items()}


def majority(votes):
    """Most common verdict; no majority: the median on same < close < wrong ('close' for two apart)."""
    if votes.count('none') * 2 > len(votes):
        return 'none'  # most judges found no name of the truth's own
    votes = [v for v in votes if v != 'none'] or votes
    top = collections.Counter(votes).most_common()
    if len(top) == 1 or top[0][1] > top[1][1]:
        return top[0][0]
    ranks = sorted(RANK[v] for v in votes)
    return VERDICTS[ranks[len(ranks) // 2]] if len(ranks) % 2 else 'close'


def verdict_of(r, verdicts):
    if r['none']:
        return 'none'
    if not r['proposed']:
        return 'unnamed'
    if equal_ci(r):
        return 'same'
    return verdicts.get(pair_key(r), 'unjudged')


def tally_label(rows, verdicts):
    """Per kind, counts and name statistics of one label's rows."""
    res = {}
    for kind in KINDS:
        rs = [r for r in rows if r['kind'] == kind and not r['none']]
        c = collections.Counter(verdict_of(r, verdicts) for r in rs)
        named = [r for r in rs if r['proposed']]
        exact = sum(1 for r in named if r['proposed'] == r['truth'])
        lens = [len(r['proposed']) for r in named]
        res[kind] = dict(
            items=len(rs), proposed=len(named), exact=exact, same=c['same'], close=c['close'], wrong=c['wrong'],
            unjudged=c['unjudged'], unnamed=c['unnamed'], unnamed_unused=sum(1 for r in rs if not r['proposed'] and r['unused']),
            with_comment=sum(1 for r in named if r['proposed_comment'].strip()),
            median_len=statistics.median(lens) if lens else 0,
            short=sum(1 for n in lens if n <= 6), **repeats(named, kind))
    return res


def repeats(named, kind):
    """Names a label gave to variables of more than one block (var only): distinct names, rows."""
    if kind != 'var':
        return dict(rep_names=0, rep_rows=0)
    blocks = collections.defaultdict(set)
    for r in named:
        blocks[r['proposed']].add(r['item'].split('.')[0])
    rep = {n for n, b in blocks.items() if len(b) > 1}
    return dict(rep_names=len(rep), rep_rows=sum(1 for r in named if r['proposed'] in rep))


def pct(n, d):
    return f'{100 * n / d:.0f} %' if d else '-'


def format_tally(label, res):
    lines = [f'## {label}', '',
             '| kind | items | proposed | same (exact) | close | wrong | unjudged | not named (unused) | comment | median len | len <= 6 | repeated names (rows) |',
             '|---|---|---|---|---|---|---|---|---|---|---|---|']
    for kind in KINDS:
        t = res[kind]
        p = t['proposed']
        lines.append(
            f"| {kind} | {t['items']} | {p} | {t['same']} ({pct(t['same'], p)}; {t['exact']}) | {t['close']} ({pct(t['close'], p)}) "
            f"| {t['wrong']} ({pct(t['wrong'], p)}) | {t['unjudged']} | {t['unnamed']} ({t['unnamed_unused']}) "
            f"| {t['with_comment']} ({pct(t['with_comment'], p)}) | {t['median_len']} | {t['short']} ({pct(t['short'], p)}) "
            f"| {t['rep_names']} ({t['rep_rows']}) |")
    return '\n'.join(lines) + '\n'


def cmd_tally(a):
    rows = build_pairs(a.bin, a.truth, parse_labels(a.labels))
    cache = read_cache(a.cache)
    if a.judge and not a.index:
        sys.exit('--judge needs --index (the index.tsv of the sheets)')
    if a.index:
        cache.update(read_judges(a.index, a.judge))
    verdicts = {k: v for k, v in cache.items() if v in RANK}
    nones = none_items(cache)
    for r in rows:  # a `none`: the judges found no name of the truth's own
        r['none'] = r['none'] or none_key(r) in nones
    for label, _ in parse_labels(a.labels):
        print(format_tally(label, tally_label([r for r in rows if r['label'] == label], verdicts)))


def use_texts(use):
    """Text lines of one `uses` record: lifted lines are {"line": ..}, STL lines plain strings."""
    return [ln['line'] if isinstance(ln, dict) else ln for ln in (use.get('lines') or use.get('stl') or [])]


def use_line(binary, proj, item):
    """One line of code that uses the item, from a store without proposals (positional names)."""
    block, _, pos = item.partition('.')
    if not BLOCK_RE.match(block):
        d = run_json(binary, 'context', proj, 'SYMBOLS', item.replace(' ', ''))
        for u in (d or {}).get('uses', []):
            for ln in use_texts(u):
                return f"{u['block']}: {ln}".strip()
        return ''
    d = run_json(binary, 'context', proj, block) or {}
    pat = re.compile(r'(?<![A-Za-z0-9_])(#|' + re.escape(block) + r'\.)?' + re.escape(pos) + r'(?![A-Za-z0-9_])')
    for ln in (d.get('code') or '').splitlines():
        if block.startswith(('FC', 'FB')) and pat.search(ln) and not re.match(r'\s*' + re.escape(pos) + r'\s*:', ln):
            return ln.strip()
    for u in d.get('uses', []):
        for ln in use_texts(u):
            if pat.search(ln):
                return f"{u['block']}: {ln}".strip()
    return ''


AB_KINDS = ('FB', 'FC', 'DB', 'symbol')
BAD_CHOICES = {'bad', 'all_bad', '-', 'none'}
UNCLEAR_CHOICES = {'unclear', '?', 'idk'}


def stratum(r):
    if r['kind'] != 'var':
        return 'symbol'
    blk = r['item'].split('.')[0]
    return blk[:2] if blk[:2] in ('FB', 'FC', 'DB') else 'other'


def stratum_of_item(item):
    if '.' in item:
        blk = item.split('.')[0]
        if BLOCK_RE.match(blk):
            return blk[:2] if blk[:2] in ('FB', 'FC', 'DB') else 'other'
    return 'symbol'


def block_of_item(item):
    if '.' in item:
        blk = item.split('.')[0]
        if BLOCK_RE.match(blk):
            return blk
        return 'SYMBOLS'
    return item if BLOCK_RE.match(item) else 'SYMBOLS'


def dedup_options(raw_opts, include_comments=False):
    """Merge identical proposals into one option; all labels that gave it stay attached.

    Without comments, identical names merge; with comments, identical (name, comment) merge so
    distinct comments for the same name stay visible as separate options.
    """
    by_key = {}
    order = []
    for label, name, comment in raw_opts:
        cmt = comment.strip() if include_comments else ''
        k = (name, cmt) if include_comments else name
        if k not in by_key:
            by_key[k] = [[label], name, cmt]
            order.append(k)
        elif label not in by_key[k][0]:
            by_key[k][0].append(label)
    return [(tuple(by_key[k][0]), by_key[k][1], by_key[k][2]) for k in order]


def sheet_hash(items):
    """Stable short hash of the blind sheet content only (no labels, no key)."""
    payload = [[it['n'], it['item'], it['type'], it['opts']] for it in items]
    raw = json.dumps(payload, ensure_ascii=False, separators=(',', ':')).encode('utf-8')
    return hashlib.sha256(raw).hexdigest()[:12]


def read_sample_items(path):
    """Ordered item names from an earlier ab-key.tsv."""
    with open(path, newline='') as f:
        return [(r.get('item') or '').strip() for r in csv.DictReader(f, delimiter='\t') if (r.get('item') or '').strip()]


def pick_ab_sample(rows, sample_items):
    """Rows for the exact items of an earlier sheet, in the same order (missing labels allowed)."""
    by_item = collections.defaultdict(dict)
    for r in rows:
        by_item[r['item']][r['label']] = r
    chosen = []
    for item in sample_items:
        v = by_item.get(item)
        if not v:
            print(f'warning: sample item not found in stores: {item}', file=sys.stderr)
            continue
        chosen.append(v)
    return chosen


def pick_ab(rows, labels, n, rnd, include_truth=True):
    """Variables every label named, spread over FB/FC/DB/symbols (n split evenly, rest to what is left)."""
    by = collections.defaultdict(dict)
    for r in rows:
        if r['proposed'] and not r['none'] and r['kind'] != 'io':
            by[(r['kind'], r['item'])][r['label']] = r
    cands = []
    for k in sorted(by):
        v = by[k]
        if len(v) != len(labels):
            continue
        names = {x['proposed'].lower() for x in v.values()}
        if include_truth:
            names.add(next(iter(v.values()))['truth'].lower())
        if len(names) > 1:
            cands.append(v)
    groups = collections.defaultdict(list)
    for v in cands:
        groups[stratum(next(iter(v.values())))].append(v)
    for g in groups.values():
        rnd.shuffle(g)
    chosen, names = [], sorted(groups)
    while len(chosen) < n and any(groups.values()):
        for s in names:
            if groups[s] and len(chosen) < n:
                chosen.append(groups[s].pop())
    return chosen


def cmd_ab(a):
    import os
    labels = parse_labels(a.labels)
    rows = build_pairs(a.bin, a.truth, labels)
    rnd = random.Random(a.seed)
    include_truth = not bool(getattr(a, 'no_truth', False))
    include_comments = bool(getattr(a, 'comments', False))
    sample_path = getattr(a, 'sample', None)
    if sample_path:
        chosen = pick_ab_sample(rows, read_sample_items(sample_path))
    else:
        chosen = pick_ab(rows, labels, a.n, rnd, include_truth=include_truth)
    ctx_proj = a.context_proj or labels[0][1]
    letters = string.ascii_uppercase
    items, key = [], []
    missing_items = 0
    for i, v in enumerate(chosen, 1):
        r0 = next(iter(v.values()))
        raw_opts = []
        if include_truth and r0['truth']:
            raw_opts.append(('truth', r0['truth'], r0['truth_comment']))
        item_missing = False
        for l, _ in labels:
            rl = v.get(l)
            if rl and rl['proposed']:
                raw_opts.append((l, rl['proposed'], rl['proposed_comment']))
            else:
                item_missing = True
        if item_missing:
            missing_items += 1
        # comments left out by default: the truth's lack of one would give it away
        opts = dedup_options(raw_opts, include_comments=include_comments)
        rnd.shuffle(opts)
        items.append(dict(n=i, item=r0['item'], block=block_of_item(r0['item']), type=r0['type'],
                          use=use_line(a.bin, ctx_proj, r0['item']),
                          opts=[(letters[j], o[1], o[2]) for j, o in enumerate(opts)]))
        key.append(dict(n=i, item=r0['item'], **{letters[j]: ','.join(o[0]) for j, o in enumerate(opts)}))
    os.makedirs(a.out, exist_ok=True)
    max_opts = max((len(it['opts']) for it in items), default=0)
    cols = ['n', 'item'] + list(letters[:max_opts])
    write_tsv(os.path.join(a.out, 'ab-key.tsv'), cols, key)
    with open(os.path.join(a.out, 'ab.md'), 'w') as f:
        f.write(render_md(items))
    with open(os.path.join(a.out, 'ab.html'), 'w') as f:
        f.write(render_html(items))
    miss_note = f' ({missing_items} with a label missing)' if missing_items else ''
    print(f'{len(items)} variables{miss_note}; sheet {a.out}/ab.md, ab.html; key {a.out}/ab-key.tsv', file=sys.stderr)


def render_md(items):
    out = ['# Names: which is best?', '',
           'For each variable put the letter of the best name (`bad` if all are equally bad, `unclear` if cannot tell). Order is random.', '']
    for it in items:
        out.append(f"{it['n']}. `{it['item']}` ({it['type']})")
        if it['use']:
            out.append(f"   use: `{it['use']}`")
        for letter, name, comment in it['opts']:
            out.append(f"   - {letter}: `{name}`" + (f"  // {comment}" if comment else ''))
        out.append('   answer: ')
    return '\n'.join(out) + '\n'


AB_HTML_CSS = """
:root{--bg:#f6f7f9;--card:#fff;--bd:#d8dde6;--acc:#2563eb;--acc-bg:#eff6ff;--ok:#16a34a;--ok-bg:#f0fdf4;--mut:#5b6472;--fg:#111827;--code:#eef2f7}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.45 system-ui,-apple-system,Segoe UI,Roboto,sans-serif}
header{position:sticky;top:0;z-index:10;background:var(--card);border-bottom:1px solid var(--bd);padding:.75rem 1rem}
.hd-in{max-width:56rem;margin:0 auto;display:flex;flex-wrap:wrap;gap:.75rem 1.25rem;align-items:center;justify-content:space-between}
h1{font-size:1.1rem;margin:0}
.prog{display:flex;align-items:center;gap:.6rem;font-size:.92rem;font-weight:600}
.bar{width:9rem;height:.5rem;background:var(--code);border-radius:99px;overflow:hidden}
#bar-fill{height:100%;width:0;background:var(--acc);transition:width .15s}
.acts{display:flex;gap:.5rem;align-items:center}
button{font:inherit;font-size:.88rem;padding:.4rem .8rem;border-radius:6px;border:1px solid var(--bd);background:var(--card);color:var(--fg);cursor:pointer}
button.pri{background:var(--acc);border-color:var(--acc);color:#fff;font-weight:600}
button:hover{filter:brightness(.96)}
.hint{max-width:56rem;margin:.35rem auto 0;font-size:.82rem;color:var(--mut)}
main{max-width:56rem;margin:1rem auto 4rem;padding:0 1rem;display:flex;flex-direction:column;gap:.85rem}
.card{background:var(--card);border:2px solid var(--bd);border-radius:10px;padding:.9rem 1rem;transition:border-color .12s,box-shadow .12s}
.card.answered{border-color:#bbf7d0;background:linear-gradient(180deg,var(--ok-bg),var(--card) 2.6rem)}
.card.active{border-color:var(--acc);box-shadow:0 0 0 3px rgba(37,99,235,.14)}
.card-hd{display:flex;flex-wrap:wrap;align-items:center;gap:.45rem .6rem;margin-bottom:.5rem}
.num{font-weight:700;color:var(--mut);min-width:2rem}
.blk{font-size:.78rem;font-weight:600;padding:.12rem .45rem;border-radius:4px;background:var(--code);color:var(--fg)}
.item{font-family:ui-monospace,SFMono-Regular,Consolas,monospace;font-size:.98rem;font-weight:700;background:var(--code);padding:.1rem .35rem;border-radius:4px}
.typ{font-size:.82rem;color:var(--mut);font-family:ui-monospace,SFMono-Regular,Consolas,monospace}
.badge{margin-left:auto;font-size:.8rem;font-weight:600;color:var(--ok)}
.use{margin:.35rem 0 .65rem;padding:.45rem .65rem;background:#f8fafc;border-left:3px solid var(--bd);border-radius:0 4px 4px 0;font-family:ui-monospace,SFMono-Regular,Consolas,monospace;font-size:.86rem;overflow-x:auto;white-space:pre-wrap;word-break:break-word}
.opts{display:flex;flex-direction:column;gap:.35rem}
.opt{display:flex;align-items:baseline;gap:.5rem;padding:.4rem .55rem;border:1px solid transparent;border-radius:6px;cursor:pointer}
.opt:hover{background:var(--acc-bg)}
.opt:has(input:checked){background:var(--acc-bg);border-color:var(--acc)}
.opt input{margin:0;accent-color:var(--acc)}
kbd{display:inline-block;min-width:1.35rem;text-align:center;font:12px/1.3 ui-monospace,SFMono-Regular,Consolas,monospace;padding:.08rem .25rem;border:1px solid var(--bd);border-radius:4px;background:#fff;color:var(--mut)}
.let{font-weight:700;min-width:1.1rem}
.nm{font-family:ui-monospace,SFMono-Regular,Consolas,monospace;font-size:.96rem;background:var(--code);padding:.05rem .3rem;border-radius:4px}
.cmt{color:var(--mut);font-size:.88rem}
.extra{display:flex;flex-wrap:wrap;gap:.45rem;margin-top:.35rem;padding-top:.45rem;border-top:1px dashed var(--bd)}
.extra .opt{padding:.3rem .6rem;border-color:var(--bd);font-size:.9rem}
.note{width:100%;margin-top:.55rem;padding:.42rem .6rem;border:1px solid var(--bd);border-radius:6px;font:inherit;font-size:.9rem;background:#fff}
.note:focus{outline:none;border-color:var(--acc);box-shadow:0 0 0 2px rgba(37,99,235,.15)}
""".strip()

AB_HTML_JS = """
(() => {
  const hash = document.body.dataset.hash || 'default';
  const KEY = 'sclbench-ab-v1-' + hash;
  const cards = Array.from(document.querySelectorAll('.card'));
  const doneEl = document.getElementById('done');
  const totalEl = document.getElementById('total');
  const barEl = document.getElementById('bar-fill');
  const dlBtn = document.getElementById('dl-tsv');
  const rstBtn = document.getElementById('reset-all');
  const total = cards.length;
  totalEl.textContent = String(total);
  let activeIdx = 0;

  function loadState() {
    try {
      const raw = localStorage.getItem(KEY);
      return raw ? JSON.parse(raw) : {};
    } catch (_) {
      return {};
    }
  }
  let state = loadState();

  function saveState() {
    try {
      localStorage.setItem(KEY, JSON.stringify(state));
    } catch (_) {}
  }

  function badgeText(choice) {
    if (!choice) return '';
    if (choice === 'bad') return 'All equally bad';
    if (choice === 'unclear') return "Can't tell";
    return 'Chosen: ' + choice;
  }

  function updateUI() {
    let done = 0;
    for (const card of cards) {
      const id = card.dataset.id;
      const rec = state[id] || {};
      const ch = rec.choice || '';
      if (ch) done++;
      card.classList.toggle('answered', Boolean(ch));
      const badge = card.querySelector('.badge');
      if (badge) badge.textContent = badgeText(ch);
    }
    doneEl.textContent = String(done);
    barEl.style.width = total ? (100 * done / total).toFixed(1) + '%' : '0%';
  }

  function setActive(idx, scroll) {
    if (!cards.length) return;
    activeIdx = Math.max(0, Math.min(cards.length - 1, idx));
    cards.forEach((c, i) => c.classList.toggle('active', i === activeIdx));
    if (scroll) cards[activeIdx].scrollIntoView({block: 'nearest', behavior: 'smooth'});
  }

  function setChoice(card, val) {
    const id = card.dataset.id;
    const radio = card.querySelector('input[type="radio"][value="' + val + '"]');
    if (!radio) return;
    radio.checked = true;
    state[id] = Object.assign({choice: '', note: ''}, state[id], {choice: val});
    saveState();
    updateUI();
  }

  // Restore saved state into DOM and bind listeners
  cards.forEach((card, idx) => {
    const id = card.dataset.id;
    const rec = state[id] || {};
    if (rec.choice) {
      const r = card.querySelector('input[type="radio"][value="' + rec.choice + '"]');
      if (r) r.checked = true;
    }
    const noteEl = card.querySelector('.note');
    if (noteEl && rec.note) noteEl.value = rec.note;

    card.addEventListener('click', () => setActive(idx, false));
    card.querySelectorAll('input[type="radio"]').forEach((r) => {
      r.addEventListener('change', () => {
        setActive(idx, false);
        state[id] = Object.assign({choice: '', note: ''}, state[id], {choice: r.value});
        saveState();
        updateUI();
      });
    });
    if (noteEl) {
      noteEl.addEventListener('focus', () => setActive(idx, false));
      noteEl.addEventListener('input', () => {
        state[id] = Object.assign({choice: '', note: ''}, state[id], {note: noteEl.value});
        saveState();
      });
    }
  });

  document.addEventListener('keydown', (e) => {
    const tag = e.target && e.target.tagName;
    const isText = tag === 'TEXTAREA' || (tag === 'INPUT' && e.target.type === 'text');
    if (isText) {
      if (e.key === 'Escape') e.target.blur();
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const card = cards[activeIdx];
    if (!card) return;
    if (e.key === 'j' || e.key === 'ArrowDown') {
      e.preventDefault();
      setActive(activeIdx + 1, true);
    } else if (e.key === 'k' || e.key === 'ArrowUp') {
      e.preventDefault();
      setActive(activeIdx - 1, true);
    } else if (/^[1-9]$/.test(e.key)) {
      const opt = card.querySelector('.opt[data-key="' + e.key + '"] input[type="radio"]');
      if (opt) {
        e.preventDefault();
        setChoice(card, opt.value);
      }
    } else if (e.key === '0' || e.key === '-') {
      e.preventDefault();
      setChoice(card, 'bad');
    } else if (e.key === '?' || e.key === '/') {
      e.preventDefault();
      setChoice(card, 'unclear');
    } else if (e.key === 'n') {
      const noteEl = card.querySelector('.note');
      if (noteEl) {
        e.preventDefault();
        noteEl.focus();
      }
    }
  });

  function cleanCell(s) {
    return String(s || '').replace(/[\\t\\r\\n]+/g, ' ').trim();
  }

  function buildTsv() {
    const lines = ['id\\tchoice\\tnote'];
    for (const card of cards) {
      const id = card.dataset.id;
      const rec = state[id] || {};
      lines.push([id, cleanCell(rec.choice), cleanCell(rec.note)].join('\\t'));
    }
    return lines.join('\\n') + '\\n';
  }

  dlBtn.addEventListener('click', () => {
    const tsv = buildTsv();
    const blob = new Blob([tsv], {type: 'text/tab-separated-values;charset=utf-8'});
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = 'ab-votes-' + hash + '.tsv';
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  });

  rstBtn.addEventListener('click', () => {
    if (!confirm('Reset all answers on this page?')) return;
    state = {};
    try { localStorage.removeItem(KEY); } catch (_) {}
    cards.forEach((c) => {
      c.querySelectorAll('input[type="radio"]').forEach((r) => { r.checked = false; });
      const n = c.querySelector('.note');
      if (n) n.value = '';
    });
    updateUI();
  });

  setActive(0, false);
  updateUI();
})();
""".strip()


def render_html(items):
    h = sheet_hash(items)
    total = len(items)
    cards = []
    for it in items:
        n = it['n']
        blk = it.get('block') or block_of_item(it['item'])
        use_html = f'<div class="use"><code>{html.escape(it["use"])}</code></div>' if it.get('use') else ''
        opt_rows = []
        for idx, (letter, name, comment) in enumerate(it['opts'], 1):
            cmt = f' <span class="cmt">// {html.escape(comment)}</span>' if comment else ''
            opt_rows.append(
                f'<label class="opt" data-key="{idx}">'
                f'<input type="radio" name="q{n}" value="{html.escape(letter)}">'
                f'<kbd>{idx}</kbd><span class="let">{html.escape(letter)}</span>'
                f'<code class="nm">{html.escape(name)}</code>{cmt}</label>'
            )
        extra_html = (
            '<div class="extra">'
            f'<label class="opt"><input type="radio" name="q{n}" value="bad"><kbd>0</kbd> All equally bad</label>'
            f'<label class="opt"><input type="radio" name="q{n}" value="unclear"><kbd>?</kbd> Can&#39;t tell</label>'
            '</div>'
        )
        cards.append(
            f'<section class="card" id="card-{n}" data-id="{n}">'
            f'<div class="card-hd"><span class="num">#{n}</span>'
            f'<span class="blk">{html.escape(blk)}</span>'
            f'<code class="item">{html.escape(it["item"])}</code>'
            f'<span class="typ">{html.escape(it["type"])}</span>'
            f'<span class="badge"></span></div>'
            f'{use_html}'
            f'<div class="opts">{"".join(opt_rows)}{extra_html}</div>'
            f'<input type="text" class="note" data-id="{n}" placeholder="Note (optional)">'
            '</section>'
        )
    return (
        '<!doctype html>\n<html lang="en"><head><meta charset="utf-8">'
        '<meta name="viewport" content="width=device-width,initial-scale=1">'
        '<title>Choosing variable names (blind A/B)</title>'
        f'<style>\n{AB_HTML_CSS}\n</style></head>\n'
        f'<body data-hash="{h}">\n'
        '<header><div class="hd-in">'
        '<h1>Choosing variable names (blind A/B)</h1>'
        f'<div class="prog">Done: <span id="done">0</span> / <span id="total">{total}</span>'
        '<div class="bar"><div id="bar-fill"></div></div></div>'
        '<div class="acts"><button id="dl-tsv" class="pri" type="button">Download TSV</button>'
        '<button id="reset-all" type="button">Reset</button></div>'
        '</div>'
        '<div class="hint">Keys: 1-5 pick an option · 0 all equally bad · ? can&#39;t tell · j / k next / previous · n note</div>'
        '</header>\n'
        '<main>\n' + '\n'.join(cards) + '\n</main>\n'
        f'<script>\n{AB_HTML_JS}\n</script>\n</body></html>\n'
    )


def ab_tally(key_path, votes_path):
    """Tally blind A/B votes against ab-key.tsv; shared options credit all labels that proposed them."""
    key_rows = []
    label_set = set()
    with open(key_path, newline='') as f:
        rd = csv.DictReader(f, delimiter='\t')
        letter_cols = [c for c in (rd.fieldnames or []) if c not in ('n', 'item', 'kind')]
        for r in rd:
            opts = {}
            for col in letter_cols:
                cell = (r.get(col) or '').strip()
                if cell:
                    lbls = [x.strip() for x in cell.split(',') if x.strip()]
                    if lbls:
                        opts[col.upper()] = lbls
                        label_set.update(lbls)
            key_rows.append(dict(id=(r.get('n') or '').strip(), item=(r.get('item') or '').strip(),
                                 kind=stratum_of_item((r.get('item') or '').strip()), opts=opts))
    votes = {}
    with open(votes_path, newline='') as f:
        for r in csv.DictReader(f, delimiter='\t'):
            vid = (r.get('id') if 'id' in r else r.get('n') or '').strip()
            if vid:
                votes[vid] = (r.get('choice') or '').strip()

    labels = (['truth'] if 'truth' in label_set else []) + sorted(l for l in label_set if l != 'truth')
    wins = collections.Counter()
    sole = collections.Counter()
    shared = collections.Counter()
    by_kind = {}
    kinds_present = [k for k in AB_KINDS if any(kr['kind'] == k for kr in key_rows)]
    extra_kinds = sorted({kr['kind'] for kr in key_rows} - set(AB_KINDS))
    for k in kinds_present + extra_kinds:
        by_kind[k] = dict(items=0, voted=0, picked=0, bad=0, unclear=0, wins=collections.Counter())

    voted = picked = bad = unclear = shared_votes = 0
    for kr in key_rows:
        kd = by_kind[kr['kind']]
        kd['items'] += 1
        ch = votes.get(kr['id'], '')
        if not ch:
            continue
        low = ch.lower()
        if low in BAD_CHOICES:
            voted += 1
            bad += 1
            kd['voted'] += 1
            kd['bad'] += 1
        elif low in UNCLEAR_CHOICES:
            voted += 1
            unclear += 1
            kd['voted'] += 1
            kd['unclear'] += 1
        elif ch.upper() in kr['opts']:
            lbls = kr['opts'][ch.upper()]
            voted += 1
            picked += 1
            kd['voted'] += 1
            kd['picked'] += 1
            if len(lbls) > 1:
                shared_votes += 1
            for l in lbls:
                wins[l] += 1
                kd['wins'][l] += 1
                if len(lbls) > 1:
                    shared[l] += 1
                else:
                    sole[l] += 1

    return dict(
        total=len(key_rows), voted=voted, unanswered=len(key_rows) - voted,
        picked=picked, bad=bad, unclear=unclear, shared_votes=shared_votes,
        labels=labels, wins=dict(wins), sole=dict(sole), shared=dict(shared),
        by_kind=by_kind,
    )


def format_ab_tally(res):
    v = res['voted']
    p = res['picked']
    lines = [
        '# A/B tally',
        '',
        f"- Voted: {v} / {res['total']} (unanswered: {res['unanswered']})",
        f"- Picked a name: {p} ({pct(p, v)}); shared option picks: {res['shared_votes']}",
        f"- All equally bad: {res['bad']} ({pct(res['bad'], v)})",
        f"- Unclear: {res['unclear']} ({pct(res['unclear'], v)})",
        '',
        '## By label',
        '',
        '| label | wins | share of voted | share of picked | sole | shared |',
        '|---|---|---|---|---|---|',
    ]
    for l in res['labels']:
        w = res['wins'].get(l, 0)
        so = res['sole'].get(l, 0)
        sh = res['shared'].get(l, 0)
        lines.append(f'| {l} | {w} | {pct(w, v)} | {pct(w, p)} | {so} | {sh} |')
    lines.extend([
        '',
        '## By kind',
        '',
        '| kind | items | voted | all bad | unclear | ' + ' | '.join(res['labels']) + ' |',
        '|---|---|---|---|---|' + '|'.join(['---'] * len(res['labels'])) + '|',
    ])
    for k, kd in res['by_kind'].items():
        kv = kd['voted']
        cells = [f"{kd['wins'].get(l, 0)} ({pct(kd['wins'].get(l, 0), kv)})" for l in res['labels']]
        lines.append(
            f"| {k} | {kd['items']} | {kv} | {kd['bad']} ({pct(kd['bad'], kv)}) "
            f"| {kd['unclear']} ({pct(kd['unclear'], kv)}) | " + ' | '.join(cells) + ' |'
        )
    return '\n'.join(lines) + '\n'


def cmd_ab_tally(a):
    print(format_ab_tally(ab_tally(a.key, a.votes)), end='')


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest='cmd', required=True)

    def common(p):
        p.add_argument('bin')
        p.add_argument('truth')
        p.add_argument('labels', nargs='+', metavar='LABEL=PROPOSED.sclb')
    p = sub.add_parser('pairs'); common(p); p.add_argument('--out'); p.set_defaults(f=cmd_pairs)
    p = sub.add_parser('judge-sheet'); common(p); p.add_argument('--out', required=True)
    p.add_argument('--cache', nargs='*', default=[]); p.add_argument('--rows', type=int, default=200); p.set_defaults(f=cmd_judge_sheet)
    p = sub.add_parser('tally'); common(p); p.add_argument('--cache', nargs='*', default=[])
    p.add_argument('--index'); p.add_argument('--judge', nargs='*', default=[]); p.set_defaults(f=cmd_tally)
    p = sub.add_parser('ab'); common(p); p.add_argument('--out', required=True); p.add_argument('--n', type=int, default=36)
    p.add_argument('--seed', type=int, default=1); p.add_argument('--context-proj')
    p.add_argument('--sample'); p.add_argument('--comments', action='store_true')
    p.add_argument('--no-truth', action='store_true'); p.set_defaults(f=cmd_ab)
    p = sub.add_parser('ab-tally'); p.add_argument('key'); p.add_argument('votes'); p.set_defaults(f=cmd_ab_tally)
    a = ap.parse_args(argv)
    a.f(a)


if __name__ == '__main__':
    main()
