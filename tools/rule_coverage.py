#!/usr/bin/env python3
"""Which lifter and decoder code neither the gates' sets nor the unit tests run.

  rule_coverage.py [--sets FILE] [--decode-sets FILE] [--work DIR] [--crates lift,mc7] [--regions PATH]

Builds sclbench with `-C instrument-coverage` (its own target dir under WORK), lifts every
set of the lift gate (tools/lift_gate.py, ~/.config/sclbench/lift.toml) and decodes every
set of the regression gate (tools/gate.py, ~/.config/sclbench/gate.toml) with it, then runs
the chosen crates' unit tests instrumented the same way. Prints per source file the code
regions, those only the tests run and those nothing runs; then the functions nothing runs
(file:line name). A rule no set reaches has no evidence in the gates, which do not guard
it; one the tests do not reach either has no evidence at all: it is dead, or its evidence
is missing. --regions PATH lists, for files whose path contains PATH, the lines where a
region nothing runs starts, with their text.

Needs the toolchain's own LLVM tools (rustup component add llvm-tools).
"""
import argparse, collections, json, os, re, subprocess, sys, tempfile

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)
import gate, lift_gate  # noqa: E402


def llvm_tool(name):
    """The rustc toolchain's own llvm tool: a raw profile is read only by the LLVM that
    wrote it."""
    sysroot = subprocess.run(['rustc', '--print', 'sysroot'], capture_output=True, text=True, check=True).stdout.strip()
    host = subprocess.run(['rustc', '-vV'], capture_output=True, text=True, check=True).stdout
    triple = next(line.split()[1] for line in host.splitlines() if line.startswith('host:'))
    path = os.path.join(sysroot, 'lib', 'rustlib', triple, 'bin', name)
    if not os.path.exists(path):
        sys.exit(f'rule_coverage: no {path}: rustup component add llvm-tools')
    return path


def cargo(target, *args):
    # Build scripts are instrumented too and run in the repository: their
    # profiles go to the target, not into the working tree.
    env = {**os.environ, 'CARGO_TARGET_DIR': target, 'RUSTFLAGS': '-C instrument-coverage',
           'LLVM_PROFILE_FILE': os.path.join(target, 'profraw-build', '%m-%p.profraw')}
    return subprocess.run(['cargo', *args], cwd=ROOT, env=env, check=True, capture_output=True, text=True).stdout


def export(objects, raw, data):
    """The coverage of `objects` from the raw profiles in `raw`, as llvm-cov exports it."""
    files = [os.path.join(raw, f) for f in os.listdir(raw)]
    subprocess.run([llvm_tool('llvm-profdata'), 'merge', '-sparse', '-o', data, *files], check=True)
    cmd = [llvm_tool('llvm-cov'), 'export', '-format=text', objects[0], f'-instr-profile={data}']
    for obj in objects[1:]:
        cmd += ['-object', obj]
    return json.loads(subprocess.run(cmd, check=True, capture_output=True, text=True).stdout)


def profile_sets(target, sets, decode_sets, work, jobs):
    cargo(target, 'build', '--release', '-p', 'sclbench-cli')
    binary = os.path.join(target, 'release', 'sclbench')
    raw = os.path.join(work, 'profraw-sets')
    os.makedirs(raw, exist_ok=True)
    os.environ['LLVM_PROFILE_FILE'] = os.path.join(raw, '%8m.profraw')  # an online merge pool of 8 files
    lift_gate.snapshot(binary, sets, os.path.join(work, 'lift-snap'), jobs)
    if decode_sets:
        gate.snapshot(binary, decode_sets, os.path.join(work, 'decode-snap.json'), jobs)
    return export([binary], raw, os.path.join(work, 'sets.profdata'))


def profile_tests(target, crates, work):
    packages = [arg for crate in crates for arg in ('-p', f'sclbench-{crate}')]
    out = cargo(target, 'test', '--release', *packages, '--no-run', '--message-format=json')
    binaries = []
    for line in out.splitlines():
        message = json.loads(line)
        if message.get('reason') == 'compiler-artifact' and message.get('executable') and message['profile']['test']:
            binaries.append(message['executable'])
    raw = os.path.join(work, 'profraw-tests')
    os.makedirs(raw, exist_ok=True)
    env = {**os.environ, 'LLVM_PROFILE_FILE': os.path.join(raw, '%8m.profraw')}
    for binary in binaries:
        subprocess.run([binary, '-q'], env=env, check=True, capture_output=True)
    return export(binaries, raw, os.path.join(work, 'tests.profdata'))


def in_crates(path, crates):
    rel = os.path.relpath(path, ROOT)
    parts = rel.split(os.sep)
    return (len(parts) > 2 and parts[0] == 'crates' and parts[1] in crates
            and 'tests' not in parts and not rel.endswith('tests.rs'))


def regions(exported, crates):
    """(file, line, column) -> count of each region's start; a region several copies of
    a function hold (generics, inlining) ran if any copy did."""
    found = {}
    for f in exported['data'][0]['files']:
        if not in_crates(f['filename'], crates):
            continue
        rel = os.path.relpath(f['filename'], ROOT)
        # A segment: line, column, count, has count, region entry, gap.
        for line, column, count, has_count, entry, gap, *_ in f['segments']:
            if has_count and entry and not gap:
                key = (rel, line, column)
                found[key] = max(found.get(key, 0), count)
    return found


def functions(exported, crates):
    """(file, line) of each function's first region -> the runs of all its copies."""
    runs = collections.defaultdict(int)
    for fn in exported['data'][0]['functions']:
        if fn['regions'] and in_crates(fn['filenames'][0], crates):
            runs[os.path.relpath(fn['filenames'][0], ROOT), fn['regions'][0][0]] += fn['count']
    return runs


def source_line(rel, line):
    try:
        with open(os.path.join(ROOT, rel), errors='replace') as f:
            return f.readlines()[line - 1].strip()
    except (OSError, IndexError):
        return '?'


def function_name(rel, line):
    """The name in the `fn` line a function's first region starts on (names are v0-mangled)."""
    text = source_line(rel, line)
    m = re.search(r'\bfn\s+(\w+)', text)
    return m.group(1) if m else text[:60]


def summarize(sets, tests, crates, regions_in=None):
    """Lines: per file the regions, those only the tests run and those nothing runs;
    the functions nothing runs; with regions_in, the lines where a region nothing runs
    starts."""
    by_sets, by_tests = regions(sets, crates), regions(tests, crates)
    total, tests_only, idle = collections.Counter(), collections.Counter(), collections.defaultdict(set)
    for key in set(by_sets) | set(by_tests):
        total[key[0]] += 1
        if by_sets.get(key, 0) == 0 and by_tests.get(key, 0) > 0:
            tests_only[key[0]] += 1
        elif by_sets.get(key, 0) == 0:
            idle[key[0]].add(key[1])
    never = collections.Counter(key[0] for key in set(by_sets) | set(by_tests)
                                if by_sets.get(key, 0) == 0 and by_tests.get(key, 0) == 0)
    lines = [f'{"file":46} regions  tests only  never run']
    for rel in sorted(total):
        lines.append(f'{rel:46} {total[rel]:7} {tests_only[rel]:11} {never[rel]:10}')
    lines.append(f'{"TOTAL":46} {sum(total.values()):7} {sum(tests_only.values()):11} {sum(never.values()):10}')
    runs = functions(sets, crates)
    for key, count in functions(tests, crates).items():
        runs[key] += count
    lines += ['', 'functions never run']
    lines += [f'{rel}:{line} {function_name(rel, line)}' for (rel, line), count in sorted(runs.items()) if count == 0]
    if regions_in:
        lines += ['', f'regions never run in *{regions_in}*']
        for rel in sorted(idle):
            if regions_in in rel:
                lines += [f'{rel}:{line}: {source_line(rel, line)[:110]}' for line in sorted(idle[rel])]
    return lines


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--sets', default=lift_gate.DEFAULT_SETS)
    ap.add_argument('--decode-sets', default=gate.DEFAULT_SETS,
                    help="tools/gate.py's sets, which run the decoder's STL passes; '' leaves them out")
    ap.add_argument('--work', help='target dir, profiles and snapshots (default: a temporary directory)')
    ap.add_argument('--crates', default='lift,mc7')
    ap.add_argument('--regions', metavar='PATH')
    ap.add_argument('--jobs', type=int, default=8)
    args = ap.parse_args()
    crates = args.crates.split(',')
    with tempfile.TemporaryDirectory() as tmp:
        work = os.path.abspath(args.work or tmp)
        target = os.path.join(work, 'target')
        sets = profile_sets(target, args.sets, args.decode_sets, work, args.jobs)
        tests = profile_tests(target, crates, work)
        print('\n'.join(summarize(sets, tests, set(crates), args.regions)))


if __name__ == '__main__':
    main()
