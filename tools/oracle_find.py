#!/usr/bin/env python3
"""Searches the oracle runs already made before a new one is spent: STL the
compiler made, the SCL source it came from and the options it was compiled
with, across every run at once.

    python3 -I tools/oracle_find.py [--root DIR] [--stl RE] [--scl RE] [--opt K=V,...] [--limit N]

Run from the oracle directory (or give it as --root): the runs' STL lies
under `oracle/RUN/unl/FOLDER/BLOCK.awl`, their sources under `RUN/`.

--stl RE    a regular expression over the block's statements, one per line
            as `MNEMONIC OPERAND` with spaces collapsed and no `;`:
            `ITD\\nT LD \\d+\\nL LD \\d+` finds a conversion staged in a TEMP
            cell (MULTILINE: `^` and `$` match each statement); a jump label
            is a line of its own, `A7f2:`
--scl RE    a regular expression over the block's source, comments kept
--opt       the options the source was compiled with: opt, ok, bounds,
            debug, each y or n (`--opt opt=n,ok=y`); a source without the
            option line has the template project's: opt=y, the others n
--limit N   blocks printed (default 20); the count of all is printed last

A block is printed with its run, options, source file and the statements
the STL expression matched, three around them.
"""
import argparse
import os
import re
import sys

OPTIONS = {
    'opt': 'Scl_OptimizeObjectCode',
    'ok': 'Scl_SetOKFlag',
    'bounds': 'Scl_MonitorArrayLimits',
    'debug': 'Scl_CreateDebugInfo',
}
OPTION = re.compile(r"(Scl_\w+)\s*:=\s*'([yn])'", re.I)
DEFINES = re.compile(r'^\s*(?:FUNCTION_BLOCK|FUNCTION|DATA_BLOCK|ORGANIZATION_BLOCK)\s+((?:FC|FB|DB|OB)\d+)\b', re.I | re.M)
CONTEXT = 3


def statements(awl):
    """The STL between BEGIN and the block's end, one statement a line."""
    body = awl.split('\nBEGIN\n', 1)[-1]
    lines = []
    for line in body.splitlines():
        line = line.split('//', 1)[0].strip().rstrip(';').strip()
        if not line or line.startswith(('NETWORK', 'TITLE', 'END_')):
            continue
        label = re.match(r'(\w+):\s*(.*)', line)
        if label and not label.group(1).upper() in ('L', 'T'):
            lines.append(label.group(1) + ':')
            line = label.group(2)
        if line:
            lines.append(' '.join(line.split()))
    return lines


def options(source):
    """The options the source's first option line sets, by their short names."""
    found = {}
    for key, value in OPTION.findall(source.split('\n', 3)[0] if source.startswith('{') else ''):
        for short, name in OPTIONS.items():
            if key.lower() == name.lower():
                found[short] = value.lower()
    return found


def sources(root, run):
    """Each block a run's sources define, with the file and its text."""
    folder = os.path.join(root, run)
    found = {}
    if not os.path.isdir(folder):
        return found
    for name in sorted(os.listdir(folder)):
        if not name.lower().endswith('.scl'):
            continue
        with open(os.path.join(folder, name), encoding='latin-1') as f:
            text = f.read()
        for block in DEFINES.findall(text):
            found[block.upper()] = (name, text)
    return found


def blocks(root):
    """Every block an oracle run compiled from SCL: run, block, STL, source."""
    runs = os.path.join(root, 'oracle')
    for run in sorted(os.listdir(runs)):
        unl = os.path.join(runs, run, 'unl')
        if not os.path.isdir(unl):
            continue
        defined = None
        for folder in sorted(os.listdir(unl)):
            path = os.path.join(unl, folder)
            if not os.path.isdir(path):
                continue
            for name in sorted(os.listdir(path)):
                if not name.endswith('.awl'):
                    continue
                if defined is None:
                    defined = sources(root, run)
                block = name[:-4].upper()
                source = defined.get(block)
                if source is None:
                    continue
                with open(os.path.join(path, name), encoding='latin-1') as f:
                    awl = f.read()
                yield {'run': run, 'block': block, 'stl': statements(awl),
                       'file': source[0], 'source': source[1]}


def wanted(text):
    """`opt=n,ok=y` as a dict; an unknown name or value is an error."""
    found = {}
    for part in filter(None, (text or '').split(',')):
        key, _, value = part.partition('=')
        if key not in OPTIONS or value not in ('y', 'n'):
            raise SystemExit(f'--opt: {part!r} is not one of {", ".join(OPTIONS)} = y or n')
        found[key] = value
    return found


def match(block, stl, scl, want):
    """The STL lines matched (all of them when no STL expression is given),
    or None when the block does not match."""
    have = options(block['source'])
    if any(have.get(key, 'n' if key != 'opt' else 'y') != value for key, value in want.items()):
        return None
    if scl and not scl.search(block['source']):
        return None
    if not stl:
        return []
    text = '\n'.join(block['stl'])
    found = stl.search(text)
    if not found:
        return None
    first = text.count('\n', 0, found.start())
    last = text.count('\n', 0, max(found.start(), found.end() - 1))
    return list(range(max(0, first - CONTEXT), min(len(block['stl']), last + CONTEXT + 1)))


def describe(block, lines):
    have = options(block['source'])
    told = ' '.join(f'{key}={have[key]}' for key in OPTIONS if key in have)
    out = [f"{block['run']} {block['block']} ({told or 'no options'}) {block['run']}/{block['file']}"]
    out += [f"    {block['stl'][at]}" for at in lines]
    return '\n'.join(out)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    parser.add_argument('--root', default='.')
    parser.add_argument('--stl')
    parser.add_argument('--scl')
    parser.add_argument('--opt')
    parser.add_argument('--limit', type=int, default=20)
    args = parser.parse_args(argv)
    if not (args.stl or args.scl or args.opt):
        parser.error('give --stl, --scl or --opt')
    stl = re.compile(args.stl, re.M) if args.stl else None
    scl = re.compile(args.scl, re.I | re.M) if args.scl else None
    want = wanted(args.opt)
    if not os.path.isdir(os.path.join(args.root, 'oracle')):
        parser.error(f'{args.root} has no oracle/ folder')
    count = 0
    for block in blocks(args.root):
        lines = match(block, stl, scl, want)
        if lines is None:
            continue
        count += 1
        if count <= args.limit:
            print(describe(block, lines))
    print(f'{count} blocks')
    return 0 if count else 1


if __name__ == '__main__':
    sys.exit(main())
