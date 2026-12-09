#!/usr/bin/env python3
"""Lift gate: lift every FC and FB of each set with an sclbench binary and compare two runs.

  lift_gate.py snapshot BIN OUTDIR          lift every set with BIN into OUTDIR, write OUTDIR/snapshot.json
  lift_gate.py compare BASEDIR NEWDIR       report base -> new per set; exit 1 on any loss
  lift_gate.py run BASEBIN NEWBIN           both snapshots (under the work dir) and compare

tools/gate.py checks the decoded STL; this checks the lifter's output: per block its status
(lifted, or the reason it was refused) and a hash of the lifted text, kept beside the snapshot
so changed texts can be shown as diffs (--diff N).

Losses (exit 1): a block lifted in base but not in new, a block that disappeared, a set that
failed (nonzero exit) or is missing from new. `--identical` also fails on any
changed text or status: refactor rounds must leave the lifter's output alone. Gains (refused ->
lifted) and changed texts are listed either way.

--cache DIR (or SCLBENCH_LIFT_GATE_CACHE) keeps each clean set's result and texts (hard links)
under the binary's hash and a fingerprint of the set's inputs (definition; path, size and mtime
of every file of its project), so the base of the next run costs no lifting. A failed set is
never cached; any touched input file is a miss. Only the 3 newest binaries are kept.

The sets live in a local, uncommitted TOML file (real projects are referenced by path only):
default ~/.config/sclbench/lift.toml, or --sets FILE. Format:

  [[project]]                  # one block folder of a STEP 7 project
  name = "plant"
  project = "/path/to/project"     # folder with the .s7p file
  folder = "00000001"              # optional: the project's default folder otherwise
  names_from = "FOLDER|PROJECT[:FOLDER]"   # optional: `project lift --names-from`, for an upload

  [[oracle_root]]              # synthetic oracle runs: one set per <root>/<run>
  root = "/path/to/oracle"
  include = ["lift[0-9]*"]         # fnmatch patterns over run names; default all
"""
import argparse, concurrent.futures as cf, difflib, errno, fnmatch, hashlib, json, os, shutil, subprocess, sys, tomllib

DEFAULT_SETS = os.path.expanduser('~/.config/sclbench/lift.toml')
SNAPSHOT = 'snapshot.json'


def expand_sets(cfg):
    sets = []
    for p in cfg.get('project', []):
        if not os.path.isdir(p['project']):
            sys.exit(f'lift_gate: project {p["name"]}: no directory {p["project"]}')
        entry = {'name': p['name'], 'project': p['project'], 'folder': p.get('folder')}
        if p.get('names_from'):  # an upload's blocks named from its offline project; absent keys keep old cache keys
            entry['names_from'] = p['names_from']
        sets.append(entry)
    for r in cfg.get('oracle_root', []):
        root, include = r['root'], r.get('include', ['*'])
        if not os.path.isdir(root):
            sys.exit(f'lift_gate: oracle_root: no directory {root}')
        runs = [run for run in sorted(os.listdir(root))
                if os.path.isdir(os.path.join(root, run)) and any(fnmatch.fnmatch(run, pat) for pat in include)]
        if not runs:
            sys.exit(f'lift_gate: oracle_root {root} yields no set for {include}')
        sets.extend({'name': run, 'project': os.path.join(root, run), 'folder': None} for run in runs)
    names = [s['name'] for s in sets]
    if len(set(names)) != len(names):
        sys.exit('lift_gate: duplicate set names')
    return sets


def parse_status(text):
    """Block name -> status line rest: 'lifted' or the refusal with its reason."""
    blocks = {}
    for line in text.splitlines():
        cols = line.split('\t', 1)
        if len(cols) == 2 and cols[0][:2] in ('FC', 'FB'):
            blocks[cols[0]] = cols[1]
    return blocks


def sha_text(path):
    with open(path, 'rb') as f:
        return hashlib.sha256(f.read()).hexdigest()


def lift_set(binary, s, out):
    texts = os.path.join(out, s['name'])
    shutil.rmtree(texts, ignore_errors=True)  # a stale text would pass for a lifted one
    cmd = [binary, 'project', 'lift', s['project'], '--out', texts]
    if s['folder']:
        cmd[3:3] = ['--folder', s['folder']]
    if s.get('names_from'):
        cmd += ['--names-from', s['names_from']]
    res = subprocess.run(cmd, capture_output=True, text=True, errors='replace')
    status = parse_status(res.stdout)
    # A run STEP 7 compiled no FC or FB of lifts to no status line and exit 0.
    if res.returncode != 0:
        return {'error': f'exit {res.returncode}: {res.stderr.strip()[-300:]}', 'blocks': {}}
    blocks = {}
    for name, line in status.items():
        path = os.path.join(texts, f'{name}.scl')
        lifted = line == 'lifted'
        blocks[name] = {'status': line, 'sha': sha_text(path) if lifted and os.path.isfile(path) else None}
    return {'error': None, 'blocks': blocks}


def sha_file(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        for chunk in iter(lambda: f.read(1 << 20), b''):
            h.update(chunk)
    return h.hexdigest()


def inputs_key(s, top):
    """Fingerprint of a set: its definition and every input file's path, size and mtime."""
    h = hashlib.sha256(json.dumps(s, sort_keys=True).encode())
    for root, dirs, files in os.walk(top):
        dirs.sort()
        for f in sorted(files):
            p = os.path.join(root, f)
            st = os.stat(p)
            h.update(f'{p}\0{st.st_size}\0{st.st_mtime_ns}\n'.encode())
    return h.hexdigest()[:32]


def link_file(src, dst):
    """A hard link, or a copy where the cache is on another file system than the work tree."""
    try:
        os.link(src, dst)
    except OSError as e:
        if e.errno != errno.EXDEV:
            raise
        shutil.copy2(src, dst)


def link_tree(src, dst):
    shutil.rmtree(dst, ignore_errors=True)
    if os.path.isdir(src):
        shutil.copytree(src, dst, copy_function=link_file)


def prune_cache(cache, keep=3):
    """Keep the cache of the newest binaries only: an old binary's results are never asked again."""
    dirs = sorted((os.path.join(cache, d) for d in os.listdir(cache)), key=os.path.getmtime, reverse=True)
    for d in dirs[keep:]:
        shutil.rmtree(d, ignore_errors=True)


def cached_set(binary, binsha, s, out, cache):
    if cache is None:
        return lift_set(binary, s, out)
    entry = os.path.join(cache, binsha[:16], inputs_key(s, s['project']))
    texts = os.path.join(out, s['name'])
    result = os.path.join(entry, 'result.json')
    if os.path.isfile(result):
        link_tree(os.path.join(entry, 'texts'), texts)
        with open(result) as f:
            return json.load(f)
    got = lift_set(binary, s, out)
    if got['error'] is None:
        tmp = f'{entry}.{os.getpid()}.tmp'
        shutil.rmtree(tmp, ignore_errors=True)
        os.makedirs(tmp)
        link_tree(texts, os.path.join(tmp, 'texts'))
        with open(os.path.join(tmp, 'result.json'), 'w') as f:
            json.dump(got, f)
        shutil.rmtree(entry, ignore_errors=True)
        os.rename(tmp, entry)
    return got


def snapshot(binary, sets_file, out, jobs, cache=None):
    with open(sets_file, 'rb') as f:
        sets = expand_sets(tomllib.load(f))
    os.makedirs(out, exist_ok=True)
    binary = os.path.abspath(binary)
    binsha = sha_file(binary)
    if cache:
        os.makedirs(os.path.join(cache, binsha[:16]), exist_ok=True)
        os.utime(os.path.join(cache, binsha[:16]))  # newest use first when pruning
        prune_cache(cache)
    with cf.ThreadPoolExecutor(jobs) as pool:
        results = dict(zip((s['name'] for s in sets),
                           pool.map(lambda s: cached_set(binary, binsha, s, out, cache), sets)))
    snap = {'binary': binary, 'sets': results}
    with open(os.path.join(out, SNAPSHOT), 'w') as f:
        json.dump(snap, f, indent=1, sort_keys=True)
    return snap


def lifted(entry):
    return entry is not None and entry['status'] == 'lifted'


def compare(base, new, identical):
    """Report lines and whether the gate fails."""
    lines, failed = [], False
    totals = {'base': 0, 'new': 0, 'gained': 0, 'lost': 0, 'changed': 0}
    changed_texts = []
    for name, b in sorted(base['sets'].items()):
        n = new['sets'].get(name)
        if n is None or n['error']:
            lines.append(f'LOSS {name}: set ' + ('missing' if n is None else f'failed ({n["error"]})'))
            failed = True
            continue
        if b['error']:
            lines.append(f'note {name}: base failed ({b["error"]})')
        for block in sorted(set(b['blocks']) | set(n['blocks'])):
            bb, nb = b['blocks'].get(block), n['blocks'].get(block)
            totals['base'] += lifted(bb)
            totals['new'] += lifted(nb)
            if nb is None:
                lines.append(f'LOSS {name} {block}: disappeared')
                failed = True
            elif lifted(bb) and not lifted(nb):
                lines.append(f'LOSS {name} {block}: {nb["status"]}')
                totals['lost'] += 1
                failed = True
            elif not lifted(bb) and lifted(nb):
                lines.append(f'gain {name} {block}' + (f' (was {bb["status"]})' if bb else ''))
                totals['gained'] += 1
            elif bb['status'] != nb['status']:
                lines.append(f'refusal {name} {block}: {bb["status"]} -> {nb["status"]}')
                failed |= identical
            elif bb['sha'] != nb['sha']:
                changed_texts.append((name, block))
                totals['changed'] += 1
                failed |= identical
    for name in sorted(set(new['sets']) - set(base['sets'])):
        lines.append(f'note {name}: new set, not in base')
    lines.extend(f'text {name} {block}' for name, block in changed_texts)
    lines.append('total lifted {base} -> {new}, gained {gained}, lost {lost}, texts changed {changed}'.format(**totals))
    return lines, failed, changed_texts


def show_diffs(base_dir, new_dir, changed, limit):
    for name, block in changed[:limit]:
        def read(root):
            with open(os.path.join(root, name, f'{block}.scl'), encoding='latin-1') as f:
                return f.read().splitlines()
        sys.stdout.writelines(line + '\n' for line in difflib.unified_diff(
            read(base_dir), read(new_dir), f'base/{name}/{block}', f'new/{name}/{block}', lineterm=''))


def load(directory):
    with open(os.path.join(directory, SNAPSHOT)) as f:
        return json.load(f)


def report(base_dir, new_dir, identical, diffs):
    lines, failed, changed = compare(load(base_dir), load(new_dir), identical)
    print('\n'.join(lines))
    show_diffs(base_dir, new_dir, changed, diffs)
    return 1 if failed else 0


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--sets', default=DEFAULT_SETS)
    ap.add_argument('--jobs', type=int, default=4)
    ap.add_argument('--cache', default=os.environ.get('SCLBENCH_LIFT_GATE_CACHE'),
                    help='per-set results and texts by binary and inputs (see above)')
    sub = ap.add_subparsers(dest='cmd', required=True)
    s = sub.add_parser('snapshot'); s.add_argument('binary'); s.add_argument('out')
    for p in (sub.add_parser('compare'), sub.add_parser('run')):
        if p.prog.endswith('compare'):
            p.add_argument('base'); p.add_argument('new')
        else:
            p.add_argument('base_binary'); p.add_argument('new_binary')
            p.add_argument('--work', default=os.environ.get('SCLBENCH_LIFT_GATE_WORK', 'target/lift-gate'))
        p.add_argument('--identical', action='store_true')
        p.add_argument('--diff', type=int, default=0, metavar='N', help='show the first N changed texts')
    a = ap.parse_args()
    if a.cmd == 'snapshot':
        snapshot(a.binary, a.sets, a.out, a.jobs, a.cache)
        return 0
    if a.cmd == 'compare':
        return report(a.base, a.new, a.identical, a.diff)
    base, new = os.path.join(a.work, 'base'), os.path.join(a.work, 'new')
    snapshot(a.base_binary, a.sets, base, a.jobs, a.cache)
    snapshot(a.new_binary, a.sets, new, a.jobs, a.cache)
    return report(base, new, a.identical, a.diff)


if __name__ == '__main__':
    sys.exit(main())
