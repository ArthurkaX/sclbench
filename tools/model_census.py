#!/usr/bin/env python3
"""Census of the forward expression model (crates/lift/src/model) over oracle runs.

  model_census.py BIN [--sets FILE] [--root DIR] [--runs PATTERN...] [--projects]
                      [--work DIR] [--jobs N] [--top N] [--examples N]

Lifts every set with `BIN project lift --out DIR --model-report FILE` and tabulates the
model's verdict per basic block (see the module doc of crates/lift/src/model.rs): equal,
different, or outside the model. Only blocks of the pilot's slice count (optimized, no
Scl_SetOKFlag, no Scl_CreateDebugInfo, as the lifter read the options); the others are
counted apart.

Sets: the `[[oracle_root]]` entries of ~/.config/sclbench/lift.toml (as tools/lift_gate.py
reads them), or the oracle runs of --root matching --runs (fnmatch patterns). `--projects`
adds the file's `[[project]]` entries: real projects, which show only in one total line,
never by name or block.

Prints the totals, the share of basic blocks equal and of lifted blocks whose basic blocks are all
equal, the top classes of difference (the pair of the expected and the actual step, numbers
and variables left out) with an example each, and what keeps basic blocks outside the model.
"""
import argparse, collections, concurrent.futures as cf, fnmatch, json, os, re, shutil, subprocess, sys, tempfile, tomllib

DEFAULT_SETS = os.path.expanduser('~/.config/sclbench/lift.toml')
DEFAULT_ROOT = os.path.expanduser('~/Scratch/sclbench/oracle')


def normalize(step):
    """A step as text with the numbers left out: the class of the step, not the variable."""
    step = re.sub(r'Var\(\d+\)', 'Var', step)
    step = re.sub(r'offset: \d+', 'offset: N', step)
    step = re.sub(r'(Int|DInt|Real|Date|TimeOfDay|Time|Db|S5Time|Char)\(-?\d+\)', r'\1(N)', step)
    step = re.sub(r'value: \d+', 'value: N', step)
    return re.sub(r'(?<=[(\s])-?\d+(?=[,)\s]|$)', 'N', step)


def difference_class(block):
    """The class of one differing basic block: where it went off, as the pair of steps."""
    return f"{normalize(block['expected'])}  <>  {normalize(block['actual'])}"


def in_slice(model):
    return bool(model) and model['in_slice']


def tally(models):
    """models: iterable of (set, block name, model dict). Counts and difference classes."""
    t = {'lifted': 0, 'no_model': 0, 'slice': 0, 'other_options': 0, 'bb': collections.Counter(),
         'whole': 0, 'whole_equal': 0, 'classes': collections.Counter(), 'examples': {},
         'outside': collections.Counter()}
    for run, name, model in models:
        if model is None:
            t['no_model'] += 1
            continue
        t['lifted'] += 1
        if not in_slice(model):
            t['other_options'] += 1
            continue
        t['slice'] += 1
        kinds = [b['verdict'] for b in model['blocks']]
        t['bb'].update(kinds)
        if kinds and 'outside' not in kinds:
            t['whole'] += 1
            t['whole_equal'] += all(k == 'equal' for k in kinds)
        for b in model['blocks']:
            if b['verdict'] == 'differs':
                cls = difference_class(b)
                t['classes'][cls] += 1
                t['examples'].setdefault(cls, (run, name, b))
            elif b['verdict'] == 'outside':
                t['outside'][b['reason']] += 1
    return t


def percent(a, b):
    return f'{100 * a / b:.1f}%' if b else 'n/a'


def render(t, top, examples, projects_total=None):
    bb = t['bb']
    covered = bb['equal'] + bb['differs']
    allbb = covered + bb['outside']
    lines = [f"blocks lifted {t['lifted']} (no model {t['no_model']}), in the slice {t['slice']}, other options {t['other_options']}",
             f"basic blocks in the slice {allbb}: equal {bb['equal']}, differs {bb['differs']}, outside the model {bb['outside']}",
             f"  equal of the covered {percent(bb['equal'], covered)}, equal of all in the slice {percent(bb['equal'], allbb)}",
             f"blocks wholly inside the model {t['whole']} of {t['slice']}, of them wholly equal {t['whole_equal']} ({percent(t['whole_equal'], t['whole'])})",
             f"  wholly equal of the slice {percent(t['whole_equal'], t['slice'])}"]
    if projects_total is not None:
        lines.append('real projects (no names): ' + projects_total)
    lines.append('')
    lines.append(f'top {top} classes of difference (count, expected <> actual):')
    for cls, count in t['classes'].most_common(top):
        lines.append(f'{count:6}  {cls}')
        run, name, b = t['examples'][cls]
        if examples:
            lines.append(f"          e.g. {run} {name}@{b['offset']}: {b['source']}")
    lines.append('')
    lines.append('outside the model (basic blocks, reason):')
    for reason, count in t['outside'].most_common(25):
        lines.append(f'{count:6}  {reason}')
    return '\n'.join(lines)


def expand_runs(cfg, root, patterns):
    runs = []
    roots = [(r['root'], r.get('include', ['*'])) for r in cfg.get('oracle_root', [])]
    if patterns:
        roots = [(root, patterns)]
    for base, include in roots:
        if os.path.isdir(base):
            runs.extend((base, run) for run in sorted(os.listdir(base))
                        if os.path.isdir(os.path.join(base, run)) and any(fnmatch.fnmatch(run, p) for p in include))
    return runs


def model_of_set(binary, project, folder, work, label):
    out, report = os.path.join(work, label), os.path.join(work, label + '.jsonl')
    shutil.rmtree(out, ignore_errors=True)  # lift refuses a directory that is not empty
    cmd = [binary, 'project', 'lift', project, '--out', out, '--model-report', report]
    if folder:
        cmd[3:3] = ['--folder', folder]
    subprocess.run(cmd, capture_output=True)
    rows = []
    if os.path.exists(report):
        with open(report) as f:
            rows = [json.loads(line) for line in f]
    return [(label, row['block'], row['model']) for row in rows]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('binary')
    ap.add_argument('--sets', default=DEFAULT_SETS)
    ap.add_argument('--root', default=DEFAULT_ROOT)
    ap.add_argument('--runs', nargs='+', metavar='PATTERN')
    ap.add_argument('--projects', action='store_true')
    ap.add_argument('--work')
    ap.add_argument('--jobs', type=int, default=4)
    ap.add_argument('--top', type=int, default=20)
    ap.add_argument('--examples', type=int, default=1, help='0: no example lines')
    a = ap.parse_args()
    with open(a.sets, 'rb') as f:
        cfg = tomllib.load(f)
    binary = os.path.abspath(a.binary)
    work = a.work or tempfile.mkdtemp(prefix='model-census-')
    os.makedirs(work, exist_ok=True)
    runs = expand_runs(cfg, a.root, a.runs)
    with cf.ThreadPoolExecutor(a.jobs) as pool:
        futures = [pool.submit(model_of_set, binary, os.path.join(base, run), None, work, run) for base, run in runs]
        models = [m for fut in futures for m in fut.result()]
    projects_total = None
    if a.projects:
        real = []
        for i, p in enumerate(cfg.get('project', [])):
            real.extend(model_of_set(binary, p['project'], p.get('folder'), work, f'project{i}'))
        t = tally(real)
        bb = t['bb']
        projects_total = (f"lifted {t['lifted']}, in the slice {t['slice']}, basic blocks equal {bb['equal']}, "
                          f"differs {bb['differs']}, outside {bb['outside']}")
    print(f'sets: {len(runs)} oracle runs')
    print(render(tally(models), a.top, a.examples, projects_total))
    return 0


if __name__ == '__main__':
    sys.exit(main())
