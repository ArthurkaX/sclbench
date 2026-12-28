#!/usr/bin/env python3
"""Writes the interface table of the system blocks from STEP 7's Standard Library:

    python3 -I tools/gen_sysif.py BIN STDLIB OUT

The Rust command `sclbench sysif build STDLIB [--out OUT]` is the current
generator and produces the same text; this script remains the reference.

BIN is sclbench, STDLIB a STEP 7 library folder (its .s7p directory), OUT the
data file (`crates/mc7/src/sysif.txt`). Every SFC and SFB of the library gets
its declaration text as `project stl` prints it (VAR_INPUT, VAR_OUTPUT,
VAR_IN_OUT and, for an SFB, VAR: the members of its instance), under a line
`== SFC58`, SFCs first, then SFBs, each by number. The names and types of
system blocks are public API facts; the lifter names the parameters of a call
to a block that a program holds as a stub (an upload's) or lacks from this
table.

A block found in several folders of the library with different texts is
reported on stderr, the first folder's text is kept and the exit code is 1.
"""
import os
import re
import subprocess
import sys
import tempfile

NAME = re.compile(r'^(SFC|SFB)(\d+)\.awl$')
HEADER = '== '


def run(binary, *args):
    done = subprocess.run([binary, 'project', *args], capture_output=True, text=True)
    if done.returncode != 0:
        sys.exit('%s project %s: %s' % (binary, ' '.join(args), done.stderr.strip()))
    return done.stdout


def folder_ids(binary, stdlib):
    """The block folder ids `project folders` lists, one per line."""
    return [line.split()[0] for line in run(binary, 'folders', stdlib).splitlines() if line.strip()]


def normalize(text):
    """The declaration text without trailing blanks and empty lines."""
    lines = [line.rstrip() for line in text.splitlines()]
    return '\n'.join(line for line in lines if line) + '\n'


def read_folder(directory):
    """`{(kind, number): text}` of the SFC and SFB files `project stl --out` wrote."""
    blocks = {}
    for name in sorted(os.listdir(directory)):
        found = NAME.match(name)
        if not found:
            continue
        with open(os.path.join(directory, name), encoding='utf-8', errors='replace') as f:
            text = normalize(f.read())
        if text.strip():
            blocks[(found.group(1), int(found.group(2)))] = text
    return blocks


def merge(folders):
    """One text per block from the folders in order, and the conflicts:
    `[(kind, number, kept_text, other_text)]` for a block whose texts differ."""
    table, conflicts = {}, []
    for blocks in folders:
        for key, text in blocks.items():
            if key not in table:
                table[key] = text
            elif table[key] != text:
                conflicts.append((key[0], key[1], table[key], text))
    return table, conflicts


def render(table):
    """The data file: SFCs by number, then SFBs."""
    out = ['# Interfaces of the SFCs and SFBs of STEP 7\'s Standard Library, from tools/gen_sysif.py.\n']
    for key in sorted(table, key=lambda k: (k[0] != 'SFC', k[1])):
        out.append('%s%s%d\n%s' % (HEADER, key[0], key[1], table[key]))
    return ''.join(out)


def collect(binary, stdlib):
    folders = []
    for folder in folder_ids(binary, stdlib):
        with tempfile.TemporaryDirectory() as tmp:
            target = os.path.join(tmp, 'out')
            done = subprocess.run([binary, 'project', 'stl', stdlib, '--folder', folder, '--out', target],
                                  capture_output=True, text=True)
            if done.returncode == 0 and os.path.isdir(target):
                folders.append(read_folder(target))
    return folders


def main(argv):
    if len(argv) != 4:
        sys.exit(__doc__)
    binary, stdlib, out = argv[1:]
    table, conflicts = merge(collect(binary, stdlib))
    if not table:
        sys.exit('no SFC or SFB in %s' % stdlib)
    with open(out, 'w', encoding='utf-8', newline='\n') as f:
        f.write(render(table))
    for kind, number, kept, other in conflicts:
        print('conflict %s%d: the first folder\'s text kept\n--- kept\n%s--- other\n%s' % (kind, number, kept, other),
              file=sys.stderr)
    print('%d blocks, %d conflicts' % (len(table), len(conflicts)))
    return 1 if conflicts else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv))
