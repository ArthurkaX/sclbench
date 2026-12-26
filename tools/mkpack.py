"""Recompile pack for a real project: the lifted SCL of every block marked SCL,
for the user to compile into a copy of the project with several option sets.
Usage: mkpack.py BIN LIFTED_ROOT OUT   (projects from ~/.config/sclbench/lift.toml)
  LIFTED_ROOT  a lift gate work side (gates/lgNNN/new): one folder of FCn.scl/FBn.scl per set
Blocks whose lifted text carries no option pragma go into aN_plain.scl (50 blocks
each), to compile under the editor's settings; the others into bN_options.scl, one
file per option set with the full pragma at its top. With Scl_CreateDebugInfo:='y'
a file holds at most DEBUG_BYTES of source: one source of 330 KB stopped at
"Maximum length of debug info reached (max. 64 Kbytes)", its 60 KB block alone
compiled (the limit is per source file; where it lies exactly is not known)."""
import os, re, subprocess, sys, tomllib

DEFAULTS = {'Scl_OptimizeObjectCode': 'y', 'Scl_SetOKFlag': 'n',
            'Scl_MonitorArrayLimits': 'n', 'Scl_CreateDebugInfo': 'n'}
CHUNK = 50
DEBUG_BYTES = 60_000
# A line of 254 characters compiles, one of 255 gives no block (oracle lift588
# FC13506-FC13518); the lifter prints a call on one line.
WIDTH = 200


def wrapped(line):
    """line broken at spaces outside quotes into pieces of at most WIDTH."""
    if len(line) <= WIDTH:
        return [line]
    indent = ' ' * (len(line) - len(line.lstrip()) + 4)
    pieces, start, last, quoted = [], 0, None, False
    lead = ''
    for i, ch in enumerate(line):
        if ch == "'":
            quoted = not quoted
        elif ch == ' ' and not quoted and line[start:i].strip():
            last = i
        if len(lead) + i - start >= WIDTH and last is not None:
            pieces.append(lead + line[start:last])
            start, last, lead = last + 1, None, indent
    pieces.append(lead + line[start:])
    return pieces


def crlf(text):
    lines = [piece for line in text.splitlines() for piece in wrapped(line)]
    assert all(len(line) <= 254 for line in lines), max(map(len, lines))
    return '\r\n'.join(lines) + '\r\n'


def chunks(texts, count, size=None):
    """texts in order, at most count per part and, given size, at most size
    characters (a text longer than size alone)."""
    parts = []
    for text in texts:
        if not parts or len(parts[-1]) >= count or \
                (size is not None and sum(map(len, parts[-1])) + len(text) > size):
            parts.append([])
        parts[-1].append(text)
    return parts


def number(block):
    return (block[:2] != 'FC', int(block[2:]))


def main():
    binary, lifted, out = sys.argv[1:4]
    cfg = tomllib.load(open(os.path.expanduser('~/.config/sclbench/lift.toml'), 'rb'))
    for p in cfg['project']:
        listing = subprocess.run([binary, 'project', 'blocks', '--folder', p['folder'], p['project']],
                                 capture_output=True, text=True, check=True).stdout
        scl = {m.group(1) for m in re.finditer(r'^(F[CB]\d+) lang=4\b', listing, re.M)}
        src = os.path.join(lifted, p['name'])
        blocks = sorted((f[:-4] for f in os.listdir(src) if f.endswith('.scl') and f[:-4] in scl), key=number)
        dest = os.path.join(out, p['name'])
        os.makedirs(dest, exist_ok=True)
        plain, pragmas, groups = [], 0, {}
        for b in blocks:
            text = open(os.path.join(src, b + '.scl'), newline='').read()
            assert '//' not in text or all(len(l) <= WIDTH for l in text.splitlines() if '//' in l)
            m = re.match(r'\{([^}]*)\}\r?\n', text)
            if not m:
                plain.append(crlf(text))
                continue
            options = {**DEFAULTS, **dict(re.findall(r"(\w+):='(\w)'", m.group(1)))}
            head = '{' + '; '.join(f"{k}:='{v}'" for k, v in options.items()) + '}'
            groups.setdefault(head, []).append(crlf(text[m.end():]))
            pragmas += 1
        # the editor's settings may create debug info: capped like a pragma that does
        for i, part in enumerate(chunks(plain, CHUNK, DEBUG_BYTES)):
            with open(os.path.join(dest, f'a{i + 1}_plain.scl'), 'w', newline='') as f:
                f.write(''.join(part))
        # one file per option set, the pragma once at its top
        for i, (head, texts) in enumerate(sorted(groups.items(), key=lambda g: -len(g[1]))):
            debug = "Scl_CreateDebugInfo:='y'" in head
            parts = chunks(texts, len(texts), DEBUG_BYTES if debug else None)
            for j, part in enumerate(parts):
                suffix = '' if len(parts) == 1 else f'_{j + 1}'
                with open(os.path.join(dest, f'b{i + 1}_options{suffix}.scl'), 'w', newline='') as f:
                    f.write(head + '\r\n' + ''.join(part))
        print(f"{p['name']}\tSCL blocks {len(scl)}\tlifted {len(blocks)}\tplain {len(plain)}\twith pragma {pragmas}")


if __name__ == '__main__':
    main()
