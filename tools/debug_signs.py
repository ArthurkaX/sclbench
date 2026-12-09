#!/usr/bin/env python3
"""Signs of Scl_CreateDebugInfo against the options the oracle compiled with.

  debug_signs.py BIN [--sets FILE] [--sources ROOT] [--work DIR] [--jobs N]

Lifts every oracle run of the lift gate's sets (the `[[oracle_root]]` entries of
~/.config/sclbench/lift.toml, see tools/lift_gate.py) with `BIN project lift --report`,
reads the options of each block's source, ROOT/<run>/*.scl (default: the oracle
root's parent), and prints per sign (crates/lift/src/checks/debug.rs) how many
blocks compiled with the option and without it show it, optimized and with
Scl_OptimizeObjectCode:='n' apart; then the verdicts and the lifted pragma against
the option. A sign seen without the option (but the weak ones, WEAK), or a pragma
the source does not have, is listed by block: a rule that does not hold.
"""
import argparse, collections, concurrent.futures as cf, fnmatch, json, os, re, subprocess, sys, tempfile, tomllib

DEFAULT_SETS = os.path.expanduser('~/.config/sclbench/lift.toml')
# Signs that do not tell the option alone: a subtracted bound tells it off, a bound
# below zero tells it only when the arrays it indexes confirm it.
WEAK = {'subtracted_bound', 'negative_bound'}
HEAD = re.compile(r'^\s*(FUNCTION_BLOCK|FUNCTION)\s+(FB|FC)(\d+)', re.M)


def option(text, name):
    """'y', 'n' or None: the value of Scl_<name> in a source's pragma."""
    m = re.search(rf"Scl_{name}\s*:=\s*'([yn])'", text)
    return m.group(1) if m else None


def source_options(text):
    """Block name -> (debug info, optimized) for each block of an SCL source. A
    pragma applies to the block after it and to the blocks after that until the
    next pragma sets the option again (a source of many blocks has one pragma
    line at its top: oracle lstf1204's FC37001 compiled with the file's
    Scl_CreateDebugInfo:='y', the lifted pragma says so); an option no pragma
    has set keeps its default, debug info off, optimization on."""
    blocks = {}
    debug, optimized = None, None
    heads = list(HEAD.finditer(text))
    for i, m in enumerate(heads):
        start = text.rfind('{', 0, m.start()) if i == 0 else heads[i - 1].end()
        part = text[max(start, 0):m.end()]
        debug = option(part, 'CreateDebugInfo') or debug
        optimized = option(part, 'OptimizeObjectCode') or optimized
        blocks[m.group(2) + m.group(3)] = (debug == 'y', optimized != 'n')
    return blocks


def oracle_runs(sets_file):
    with open(sets_file, 'rb') as f:
        cfg = tomllib.load(f)
    runs = []
    for r in cfg.get('oracle_root', []):
        root, include = r['root'], r.get('include', ['*'])
        runs.extend((root, run) for run in sorted(os.listdir(root))
                    if os.path.isdir(os.path.join(root, run)) and any(fnmatch.fnmatch(run, p) for p in include))
    return runs


def lift_run(binary, root, run, sources, work):
    """The report lines of one run joined with its sources' options."""
    out, report = os.path.join(work, run), os.path.join(work, run + '.jsonl')
    subprocess.run([binary, 'project', 'lift', os.path.join(root, run), '--out', out, '--report', report],
                   capture_output=True)
    if not os.path.exists(report):
        return []
    options = {}
    src_dir = os.path.join(sources or os.path.dirname(root), run)
    for name in sorted(os.listdir(src_dir)) if os.path.isdir(src_dir) else []:
        if name.endswith('.scl'):
            with open(os.path.join(src_dir, name), errors='replace') as f:
                options.update(source_options(f.read()))
    rows = []
    with open(report) as f:
        for line in f:
            entry = json.loads(line)
            if entry['block'] in options:
                debug, optimized = options[entry['block']]
                rows.append({**entry, 'run': run, 'debug': debug, 'optimized': optimized})
    return rows


def tabulate(rows):
    """Lines of the sign table, the verdicts and the rules that do not hold."""
    columns = [(True, True), (False, True), (True, False), (False, False)]
    counts = collections.Counter()
    totals = collections.Counter((r['debug'], r['optimized']) for r in rows)
    for r in rows:
        for sign in {s['sign'] for s in r['signs']}:
            counts[sign, r['debug'], r['optimized']] += 1
    lines = ['sign                     y/opt   n/opt   y/unopt n/unopt',
             f'{"(blocks)":24}' + ''.join(f'{totals[c]:>8}' for c in columns)]
    for sign in sorted({k[0] for k in counts}):
        lines.append(f'{sign:24}' + ''.join(f'{counts[(sign, *c)]:>8}' for c in columns))
    verdicts = collections.Counter((r['verdict'], r['debug']) for r in rows)
    lines.append('')
    lines.append('verdict        source y  source n')
    for verdict in sorted({v for v, _ in verdicts}, key=str):
        lines.append(f'{str(verdict):14}{verdicts[verdict, True]:>9}{verdicts[verdict, False]:>10}')
    pragma = collections.Counter((r['pragma'], r['debug']) for r in rows if r['pragma'] is not None)
    lines.append('')
    lines.append(f'lifted pragma: {pragma[True, True]} of {pragma[True, True] + pragma[False, True]} with the '
                 f'option, {pragma[True, False]} of {pragma[True, False] + pragma[False, False]} without')
    for r in rows:
        against = [s['sign'] for s in r['signs']
                   if not r['debug'] and s['sign'] not in WEAK
                   and (r['optimized'] or s['sign'] != 'kept_zero')]
        if against or (r['pragma'] and not r['debug']):
            lines.append(f'FALSE {r["run"]} {r["block"]} pragma={r["pragma"]} signs={against}')
    return lines


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('binary')
    ap.add_argument('--sets', default=DEFAULT_SETS)
    ap.add_argument('--sources', help='root of the oracle sources, <root>/<run>/*.scl')
    ap.add_argument('--work', help='keep the lifted runs and reports here (default: a temporary directory)')
    ap.add_argument('--jobs', type=int, default=8)
    args = ap.parse_args()
    runs = oracle_runs(args.sets)
    if not runs:
        sys.exit('debug_signs: the sets have no oracle runs')
    with tempfile.TemporaryDirectory() as tmp:
        work = args.work or tmp
        os.makedirs(work, exist_ok=True)
        with cf.ThreadPoolExecutor(args.jobs) as pool:
            parts = pool.map(lambda r: lift_run(args.binary, *r, args.sources, work), runs)
            rows = [row for part in parts for row in part]
    print('\n'.join(tabulate(rows)))


if __name__ == '__main__':
    main()
