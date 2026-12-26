"""Compare the code of the SCL blocks of a project folder with a recompiled copy.
Usage: projcmp.py BIN ORIGINAL ORIGINAL_FOLDER RECOMPILED [RECOMPILED_FOLDER]
Per block marked SCL in the original: equal, or the parts that differ
(MC5CODE, SSBPART, ADDINFO of subblock 12 for an FC, 14 for an FB)."""
import re, subprocess, sys

FIELDS = ('MC5CODE', 'SSBPART', 'ADDINFO')
SUBBLOCK = {'FC': 12, 'FB': 14}


def dump(binary, project, folder, block):
    cmd = [binary, 'project', 'dump', project, block, '--subblock', str(SUBBLOCK[block[:2]])]
    if folder:
        cmd += ['--folder', folder]
    run = subprocess.run(cmd, capture_output=True, text=True)
    if run.returncode:
        return None
    parts, cur = {}, None
    for line in run.stdout.splitlines():
        m = re.match(r'(MC5CODE|SSBPART|ADDINFO) ', line)
        if m:
            cur = m.group(1)
            parts[cur] = []
            continue
        m = re.match(r'[0-9a-f]{8}  (.*)', line)
        if m and cur:
            parts[cur] += m.group(1).split()
    return parts


def compared(block, old, new):
    """The parts that differ and a note on an SSBPART difference no source
    can give, which alone counts as equal."""
    diffs = [f for f in FIELDS if old.get(f) != new.get(f)]
    if 'SSBPART' not in diffs:
        return diffs, None
    o, n = old.get('SSBPART', []), new.get('SSBPART', [])
    rest = [f for f in diffs if f != 'SSBPART']
    # the interface's last byte when its pairs leave a byte over: the
    # original keeps whatever the buffer held, a fresh compile 00
    if len(o) == len(n) and o[:-1] == n[:-1] and n[-1] == '00':
        return rest, 'SSBPART-pad'
    # bytes 1-2 of the interface: the block's own number (LE) in a few
    # original blocks, 00 00 in every fresh compile (four blocks of a real
    # project); the source does not give it
    number = int(block[2:]).to_bytes(2, 'little').hex(' ').split()
    if len(o) == len(n) and o[1:3] == number and n[1:3] == ['00', '00'] and o[3:] == n[3:] and o[0] == n[0]:
        return rest, 'SSBPART-number'
    return diffs, None


def main():
    binary, original, folder, recompiled = sys.argv[1:5]
    new_folder = sys.argv[5] if len(sys.argv) > 5 else None
    listing = subprocess.run([binary, 'project', 'blocks', '--folder', folder, original],
                             capture_output=True, text=True, check=True).stdout
    blocks = sorted(re.findall(r'^(F[CB]\d+) lang=4\b', listing, re.M), key=lambda b: (b[:2], int(b[2:])))
    equal = different = missing = 0
    for b in blocks:
        old, new = dump(binary, original, folder, b), dump(binary, recompiled, new_folder, b)
        if new is None:
            missing += 1
            print(f'{b}\tmissing')
            continue
        diffs, note = compared(b, old, new)
        if note and not diffs:
            print(f'{b}\tequal ({note})')
            equal += 1
            continue
        equal += not diffs
        different += bool(diffs)
        print(f'{b}\t' + ('equal' if not diffs else 'DIFF ' + ', '.join(diffs)))
    print(f'total\t{equal} equal\t{different} different\t{missing} missing')


if __name__ == '__main__':
    main()
