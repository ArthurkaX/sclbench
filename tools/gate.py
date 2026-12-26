#!/usr/bin/env python3
"""Regression gate: decode every oracle set with an sclbench binary and compare two runs.

  gate.py snapshot BIN OUT.json     verify every set with BIN, write a snapshot
  gate.py compare BASE.json NEW.json  report base -> new per set; exit 1 on any loss
  gate.py run BASEBIN NEWBIN          both snapshots (under the work dir) and compare

A snapshot holds, per set, the manifest (oracle and folder hashes, block inventory) and per block
the verify status, the oracle lines matched, the unknown instruction count and a hash of the decoded
lines (named and --raw) and of the normalised oracle lines, so a pure refactor can be checked for
identical output as well. A changed oracle hash is reported: the binary normalises the oracle too.

--cache DIR (or SCLBENCH_GATE_CACHE) keeps each clean set's result under the binary's hash and a
fingerprint of the set's inputs (definition; path, size and mtime of every file of its project
and oracle), so the base of the next run, usually the same binary, costs no decoding. A set
with errors is never cached; any touched input file is a miss. Only the 3 newest binaries are kept.

Losses (exit 1): a block equal in base but not in new, fewer matched lines, more unknown
instructions, more coverage faults (code bytes no instruction carries, or two carry), a set
that failed (verify error or nonzero exit, unreadable JSON, duplicate blocks, named and --raw
runs listing different blocks), a block that disappeared, a snapshot without sets. A set source
that names a missing directory, or an oracle_root that yields no set, stops the gate. `--identical`
also fails on any change of decoded or normalised oracle output.

The sets live in a local, uncommitted TOML file (real projects are referenced by path only):
default ~/.config/sclbench/gate.toml, or --sets FILE. Format:

  [[set]]                      # one explicit set
  name = "plant-upload"
  project = "/path/to/project"     # folder with the .s7p file
  folder = "00000001"
  oracle = "/path/to/ALL.AWL"      # file or directory of .awl
  flags = ["--raw"]                # extra verify flags
  origin = "stl-export"            # free text: stl-export, unlink, synthetic

  [[unlink]]                   # unlink output: one set per <clean>/<folder>/
  name = "plant-offline"
  project = "/path/to/project"
  clean = "/path/to/unlink/plant/clean"
  flags = []

  [[oracle_root]]              # synthetic oracle runs: <root>/<run>/gen and <root>/<run>/unl/<folder>
  root = "/path/to/oracle"
  include = ["cat_*", "sclidiom1"]  # fnmatch patterns over run names; default all
"""
import argparse, concurrent.futures as cf, difflib, fnmatch, hashlib, json, os, shutil, subprocess, sys, tomllib

DEFAULT_SETS = os.path.expanduser('~/.config/sclbench/gate.toml')


def sha_file(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        for chunk in iter(lambda: f.read(1 << 20), b''):
            h.update(chunk)
    return h.hexdigest()


def sha_tree(path):
    """Hash of a file, or of the sorted (relative name, hash) list of a directory's files."""
    if os.path.isfile(path):
        return sha_file(path)
    h = hashlib.sha256()
    for root, _, files in sorted(os.walk(path)):
        for f in sorted(files):
            p = os.path.join(root, f)
            h.update(f'{os.path.relpath(p, path)}\0{sha_file(p)}\n'.encode())
    return h.hexdigest()


def expand_sets(cfg):
    sets = []
    for s in cfg.get('set', []):
        sets.append({'name': s['name'], 'project': s['project'], 'folder': s['folder'],
                     'oracle': s['oracle'], 'flags': s.get('flags', []), 'origin': s.get('origin', '')})
    for u in cfg.get('unlink', []):
        clean = u['clean']
        if not os.path.isdir(clean):
            sys.exit(f'gate: unlink {u["name"]}: no directory {clean}')
        for f in sorted(os.listdir(clean)):
            if os.path.isdir(os.path.join(clean, f)):
                sets.append({'name': f"{u['name']}/{f}", 'project': u['project'], 'folder': f,
                             'oracle': os.path.join(clean, f), 'flags': u.get('flags', []), 'origin': 'unlink'})
    for r in cfg.get('oracle_root', []):
        root = r['root']; include = r.get('include', ['*'])
        if not os.path.isdir(root):
            sys.exit(f'gate: oracle_root: no directory {root}')
        found = len(sets)
        for run in sorted(os.listdir(root)):
            if not any(fnmatch.fnmatch(run, p) for p in include):
                continue
            d = os.path.join(root, run)
            if not os.path.isdir(os.path.join(d, 'ombstx', 'offline')):
                continue  # a run without its project folder cannot be decoded
            gen = os.path.join(d, 'gen')
            if any(n.endswith('.awl') for n in os.listdir(gen)) if os.path.isdir(gen) else False:
                sets.append({'name': f'oracle/{run}', 'project': d, 'folder': '00000001', 'oracle': gen,
                             'flags': r.get('flags', []), 'origin': 'synthetic'})
            unl = os.path.join(d, 'unl')
            for f in sorted(os.listdir(unl)) if os.path.isdir(unl) else []:
                if os.path.isdir(os.path.join(unl, f)):
                    sets.append({'name': f'oracle/{run}/unl/{f}', 'project': d, 'folder': f,
                                 'oracle': os.path.join(unl, f), 'flags': r.get('flags', []),
                                 'origin': 'synthetic-unlink'})
        if len(sets) == found:
            sys.exit(f'gate: oracle_root {root}: no set matches {include}')
    if not sets:
        sys.exit('gate: no sets: a gate over nothing proves nothing')
    names = [s['name'] for s in sets]
    dup = sorted({n for n in names if names.count(n) > 1})
    if dup:
        sys.exit(f'gate: duplicate set names: {" ".join(dup)}')
    return sets


def verify(binary, s, raw):
    flags = [f for f in s['flags'] if f != '--raw'] + (['--raw'] if raw else [])
    cmd = [binary, 'project', 'verify', s['project'], '--folder', s['folder'], '--oracle', s['oracle'],
           '--json', *flags]
    p = subprocess.run(cmd, capture_output=True)
    try:
        return p.returncode, json.loads(p.stdout), None
    except json.JSONDecodeError:
        return p.returncode, None, p.stderr.decode(errors='replace')[-500:]


def matched(block):
    o, d = block.get('oracle_lines') or [], block.get('decoded_lines') or []
    if not o:
        return 0
    return sum(m.size for m in difflib.SequenceMatcher(None, d, o, autojunk=False).get_matching_blocks())


def lines_hash(block, key='decoded_lines'):
    return hashlib.sha256('\n'.join(block.get(key) or []).encode()).hexdigest()[:16]


def snapshot_set(binary, s):
    out = {'set': s, 'errors': []}
    folder = os.path.join(s['project'], 'ombstx', 'offline', s['folder'])
    try:
        out['manifest'] = {'oracle_sha256': sha_tree(s['oracle']),
                           'subblk_sha256': sha_file(os.path.join(folder, 'SUBBLK.DBF')) + ':' +
                           sha_file(os.path.join(folder, 'SUBBLK.DBT'))}
    except OSError as e:
        out['errors'].append(f'manifest: {e}')
        return out
    rc, named, err = verify(binary, s, raw='--raw' in s['flags'])
    rc_raw, raw, err_raw = verify(binary, s, raw=True)
    out['exit'] = [rc, rc_raw]
    if named is None or raw is None:
        out['errors'].append(f'verify output unreadable: {err or err_raw}')
        return out
    if rc != 0 or rc_raw != 0:
        out['errors'].append(f'verify exit {rc} (raw {rc_raw})')
    blocks = {}
    for b in named['blocks']:
        if b['block'] in blocks:
            out['errors'].append(f"duplicate block {b['block']}")
        blocks[b['block']] = {'status': b['status'], 'matched': matched(b),
                              'oracle_lines': len(b.get('oracle_lines') or []),
                              'unknown': b.get('unknown_instructions') or 0,
                              'faults': len(b.get('coverage_faults') or []), 'hash': lines_hash(b),
                              'oracle_hash': lines_hash(b, 'oracle_lines')}
    raw_seen = set()
    for b in raw['blocks']:
        if b['block'] in raw_seen:
            out['errors'].append(f"duplicate block {b['block']} (raw)")
        raw_seen.add(b['block'])
        if b['block'] in blocks:
            blocks[b['block']]['raw_hash'] = lines_hash(b)
    if raw_seen != set(blocks):
        out['errors'].append(f'raw and named runs list different blocks: '
                             f'{" ".join(sorted(raw_seen ^ set(blocks))[:8])}')
    if named.get('oracle_blocks', 0) == 0:
        out['errors'].append('oracle has no blocks')
    out['blocks'] = blocks
    out['manifest']['inventory'] = sorted(blocks)
    return out


def inputs_key(s, paths):
    """Fingerprint of a set: its definition and every input file's path, size and mtime."""
    h = hashlib.sha256(json.dumps(s, sort_keys=True).encode())
    for top in paths:
        walk = [(os.path.dirname(top), [], [os.path.basename(top)])] if os.path.isfile(top) else os.walk(top)
        for root, dirs, files in walk:
            dirs.sort()
            for f in sorted(files):
                p = os.path.join(root, f)
                st = os.stat(p)
                h.update(f'{p}\0{st.st_size}\0{st.st_mtime_ns}\n'.encode())
    return h.hexdigest()[:32]


def prune_cache(cache, keep=3):
    """Keep the cache of the newest binaries only: an old binary's results are never asked again."""
    dirs = sorted((os.path.join(cache, d) for d in os.listdir(cache)), key=os.path.getmtime, reverse=True)
    for d in dirs[keep:]:
        shutil.rmtree(d, ignore_errors=True)


def cached_set(binary, binsha, s, cache):
    if cache is None:
        return snapshot_set(binary, s)
    try:
        path = os.path.join(cache, binsha[:16], inputs_key(s, (s['project'], s['oracle'])) + '.json')
    except OSError:
        return snapshot_set(binary, s)  # a missing input: let the set report it
    if os.path.isfile(path):
        with open(path) as f:
            return json.load(f)
    out = snapshot_set(binary, s)
    if not out['errors']:
        os.makedirs(os.path.dirname(path), exist_ok=True)
        tmp = f'{path}.{os.getpid()}.tmp'
        with open(tmp, 'w') as f:
            json.dump(out, f)
        os.replace(tmp, path)
    return out


def snapshot(binary, sets_file, path, jobs, cache=None):
    cfg = tomllib.load(open(sets_file, 'rb'))
    sets = expand_sets(cfg)
    binary = os.path.abspath(binary)
    binsha = sha_file(binary)
    if cache:
        os.makedirs(os.path.join(cache, binsha[:16]), exist_ok=True)
        os.utime(os.path.join(cache, binsha[:16]))  # newest use first when pruning
        prune_cache(cache)
    with cf.ThreadPoolExecutor(jobs) as pool:
        results = list(pool.map(lambda s: cached_set(binary, binsha, s, cache), sets))
    snap = {'binary': binary, 'binary_sha256': binsha, 'sets': {r['set']['name']: r for r in results}}
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, 'w') as f:
        json.dump(snap, f, indent=1, sort_keys=True)
    bad = [n for n, r in snap['sets'].items() if r['errors']]
    print(f'{path}: {len(sets)} sets' + (f', failed: {" ".join(bad)}' if bad else ''))
    return snap


def compare(base, new, identical):
    rc = 0
    rows = []
    totals = [0, 0, 0, 0, 0, 0]
    if not base['sets'] or not new['sets']:
        print('gate: a snapshot without sets proves nothing')
        return 1
    for name in sorted(set(base['sets']) | set(new['sets'])):
        b, n = base['sets'].get(name), new['sets'].get(name)
        if b is None or n is None:
            # A set only in the new snapshot appeared while the gate ran (an oracle run
            # finishing beside it): the base never decoded it, so nothing in it can be lost.
            # A set only in the base vanished, which the gate cannot vouch for.
            rows.append(f'{name:40} only in {"new" if b is None else "base"}')
            if n is None:
                rc = 1
            continue
        if n['errors'] or b['errors']:
            rows.append(f'{name:40} FAILED base: {"; ".join(b["errors"]) or "-"} new: {"; ".join(n["errors"]) or "-"}')
            rc = 1; continue
        if b['manifest']['oracle_sha256'] != n['manifest']['oracle_sha256'] or \
                b['manifest']['subblk_sha256'] != n['manifest']['subblk_sha256']:
            rows.append(f'{name:40} inputs changed between snapshots: not comparable'); rc = 1; continue
        bb, nb = b['blocks'], n['blocks']
        lost, worse, unk, gone, changed, faults, oracle = [], [], [], [], [], [], []
        for k, x in bb.items():
            y = nb.get(k)
            if y is None:
                gone.append(k); continue
            if x['status'] == 'equal' and y['status'] != 'equal': lost.append(k)
            if y['matched'] < x['matched']: worse.append(k)
            if y['unknown'] > x['unknown']: unk.append(k)
            if 'faults' in x and y.get('faults', 0) > x['faults']: faults.append(k)
            if (x['hash'], x.get('raw_hash')) != (y['hash'], y.get('raw_hash')): changed.append(k)
            # The oracle side is normalised by the binary too (symbols, spelling): a round that
            # changes it must say so, or a match could come from the normaliser alone.
            if 'oracle_hash' in x and x['oracle_hash'] != y.get('oracle_hash'): oracle.append(k)
        eq = lambda d: sum(v['status'] == 'equal' for v in d.values())
        cmpd = lambda d: sum(v['status'] in ('equal', 'different') for v in d.values())
        ml = lambda d: sum(v['matched'] for v in d.values())
        tot = sum(v['oracle_lines'] for v in nb.values())
        for i, v in enumerate((eq(bb), eq(nb), ml(bb), ml(nb), sum(v['unknown'] for v in bb.values()),
                               sum(v['unknown'] for v in nb.values()))):
            totals[i] += v
        bad = lost or worse or unk or gone or faults or (identical and (changed or oracle))
        rc |= 1 if bad else 0
        problems = ' '.join(f'{label}: {" ".join(v[:8])}{" ..." if len(v) > 8 else ""}'
                            for label, v in (('lost', lost), ('worse', worse), ('unknown+', unk),
                                             ('faults+', faults), ('gone', gone), ('changed', changed if identical else []),
                                             ('oracle changed', oracle))
                            if v)
        rows.append(f'{name:40} equal {eq(bb):4} -> {eq(nb):4} / {cmpd(nb):4}   lines {ml(bb):6} -> {ml(nb):6} / {tot:6}'
                    f'   changed {len(changed):4}   {problems or "ok"}')
    print('\n'.join(rows))
    print(f'{"TOTAL":40} equal {totals[0]:4} -> {totals[1]:4}          lines {totals[2]:6} -> {totals[3]:6}'
          f'          unknown {totals[4]} -> {totals[5]}')
    return rc


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--sets', default=DEFAULT_SETS)
    ap.add_argument('--jobs', type=int, default=4)
    ap.add_argument('--cache', default=os.environ.get('SCLBENCH_GATE_CACHE'),
                    help='per-set results by binary and inputs (see above)')
    sub = ap.add_subparsers(dest='cmd', required=True)
    s = sub.add_parser('snapshot'); s.add_argument('binary'); s.add_argument('out')
    c = sub.add_parser('compare'); c.add_argument('base'); c.add_argument('new'); c.add_argument('--identical', action='store_true')
    r = sub.add_parser('run'); r.add_argument('base_binary'); r.add_argument('new_binary')
    r.add_argument('--identical', action='store_true')
    r.add_argument('--work', default=os.environ.get('SCLBENCH_GATE_WORK', 'target/gate'))
    a = ap.parse_args()
    if a.cmd == 'snapshot':
        snap = snapshot(a.binary, a.sets, a.out, a.jobs, a.cache)
        return 1 if any(r['errors'] for r in snap['sets'].values()) else 0
    if a.cmd == 'compare':
        return compare(json.load(open(a.base)), json.load(open(a.new)), a.identical)
    os.makedirs(a.work, exist_ok=True)
    b = snapshot(a.base_binary, a.sets, os.path.join(a.work, 'base.json'), a.jobs, a.cache)
    n = snapshot(a.new_binary, a.sets, os.path.join(a.work, 'new.json'), a.jobs, a.cache)
    return compare(b, n, a.identical)


if __name__ == '__main__':
    sys.exit(main())
