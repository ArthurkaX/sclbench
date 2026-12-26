"""Lift gate: lift every FC and FB of oracle runs, recompile the lifted sources
with the S0 options through oracle.sh, and compare the code subblock (12 for
an FC, 14 for an FB: MC5CODE, SSBPART, ADDINFO) and LOCDATALEN with the
original.
Run from the oracle directory: the one holding oracle.sh (it compiles in the
STEP 7 VM), the runs under oracle/RUN and their sources under RUN/; work/ is
written there.
  recompile_gate.py BIN NAME RUN [RUN...]        lift, compile as oracle run NAME, compare
  recompile_gate.py BIN NAME RUN [RUN...] --no-compile   compare against an existing run NAME
  recompile_gate.py BIN NAME RUN [RUN...] --flip-debug   then every DIFF block again, compiled
      as run NAME_f with Scl_CreateDebugInfo flipped: a second line per DIFF block
      (`flipped debug=y: equal` is a debug sign the lifter missed); the exit code
      stays the first round's
A run is a folder under oracle/. A lift-gate set that is a real STEP 7 project
has no such folder (its blocks are a project's folder), so it is named here the
way the lift gate names it, out of the same local file:

  recompile_gate.py BIN NAME SETNAME --no-compile   # SETNAME in lift.toml's [[project]]
  --sets-file FILE                                 # default ~/.config/sclbench/lift.toml

A round whose sources do not fit one oracle.sh call is compiled in pieces: each
piece runs as its own run name (`NAMEc1`, `NAMEc2`, ...), carrying every lifted
block its members call, and stays the project `oracle.sh` made of it. A project
cannot be merged by copying folders (its blocks are rows of BAUSTEIN.DBF and
SUBBLK.DBF, so a copy keeps only the last piece's rows), so the round records
where each block was written (`oracle/NAME/gen/_pieces.json`, merge_rounds) and
every reader asks that piece for it. The timeout is one call's, 1800 s; a real
project set's ~274 sources did not finish in it (nr03a, exit 124). The two knobs:
  --timeout SECONDS                                # per oracle.sh call (default 1800)
  --sources-per-run COUNT                          # per piece (default 80)

The set's DB and UDT sources are written out of the project's block folder the
way the oracle keeps them (work/liftgate/NAME/sources), and its original blocks
are compared in the project folder itself. Such a set has to be a round of its
own: every set of a round shares one NAME, so a block name in two project sets
would be lifted twice (collect exits on that).

A block whose code differs only by copies of the OK flag and by a value staged
in a scratch cell and read straight back is listed as EQUIV (see equivalent):
the same values, still not the goal. Exit 0 when no lifted block is DIFF;
equivalent and refused blocks are listed, not failures.

A block the round's compile wrote no block for is `not compiled (lifted source)`,
followed by the SCL errors of its source when the run's log recorded them:
oracle.ps1 asks the SCL compiler's window for its error list whenever a source
writes no block and logs the lines as `  sclerr FILE: E: ...` (scl_errors). A log
from before that carries none, so such a run reports as it always did."""
import fcntl, json, os, re, shutil, struct, subprocess, sys, tomllib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import mkpack  # noqa: E402  (crlf: lines a compiler takes)
import projcmp  # noqa: E402  (compared: the SSBPART bytes no source gives)

# `project lift` and `project stl` print UTF-8; STEP 7 reads a source in the guest's
# ANSI code page, windows-1251, the one the decoder prints CHAR literals in (mc7
# step7_char): read as Latin-1, a decoded 'ü' (0xFC, printed as Cyrillic soft sign U+044C) went in as two bytes
# (a real upload's DB, `STAT11 := 'Ñ\x8c'`: no block). A letter that code page lacks can only
# come from a comment; it goes in as '?'.
SOURCE_ENCODING = 'cp1251'


def write_source(path, text):
    with open(path, 'w', encoding=SOURCE_ENCODING, errors='replace', newline='') as f:
        f.write(text)


def pragma(text):
    m = re.match(r'\{([^}]*)\}\r?\n', text)
    return dict(re.findall(r"(\w+):='(\w)'", m.group(1))) if m else {}


def strip_pragma(text):
    return re.sub(r'^\{[^}]*\}\r?\n', '', text, count=1)


def options(text, flip_debug=False):
    """The options a lifted text compiles with: its own (lift pragma) over the
    gate's defaults; with flip_debug, Scl_CreateDebugInfo the other way round
    (a debug sign the lifter missed leaves the default 'n')."""
    chosen = {**dict(re.findall(r"(\w+):='(\w)'", HEADER)), **pragma(text)}
    if flip_debug:
        chosen[DEBUG] = 'n' if chosen[DEBUG] == 'y' else 'y'
    return chosen


def header(text, flip_debug=False):
    chosen = options(text, flip_debug)
    return '{' + '; '.join(f"{k}:='{v}'" for k, v in chosen.items()) + '}'


HEADER = ("{Scl_OptimizeObjectCode:='y'; Scl_SetOKFlag:='n'; "
          "Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='n'}")
DEBUG = 'Scl_CreateDebugInfo'
FIELDS = ('MC5CODE', 'SSBPART', 'ADDINFO')
SUBBLOCK = {'FC': 12, 'FB': 14}
# One `oracle.sh` call runs under this timeout (seconds), and a real project
# set's ~274 sources do not compile in that time (nr03a, exit 124); a round is
# therefore split into pieces of at most SOURCES_PER_RUN inputs.
TIMEOUT = '1800'
# Off unless --sources-per-run asks for it. A round is one oracle.sh call under
# TIMEOUT, which a real project set's ~274 sources exceed (nr03a, exit 124), so
# a split can be asked for; pieces of one call each were slower in practice
# (c30d: 8 pieces, 21 calls) and are not the default.
SOURCES_PER_RUN = 10**9


def kind(block):
    return block[:2]


def order(block):
    """FCs compile before the FBs that call them."""
    return (kind(block) != 'FC', block)


def dump(binary, project, block, folder=None, missing=False):
    """The block's code subblock parts; None for a block the project lacks when `missing`
    (a lifted source STEP 7 did not compile: lift632's FC1245 without its DB)."""
    done = subprocess.run([binary, 'project', 'dump', project, block, '--subblock',
                           str(SUBBLOCK[kind(block)])] + (['--folder', folder] if folder else []),
                          capture_output=True, text=True, check=not missing)
    if done.returncode:
        return None
    out = done.stdout
    parts, cur = {}, None
    for line in out.splitlines():
        m = re.match(r'(MC5CODE|SSBPART|ADDINFO) ', line)
        if m:
            cur = m.group(1)
            parts[cur] = []
            continue
        m = re.match(r'[0-9a-f]{8}  (.*)', line)
        if m and cur:
            parts[cur] += m.group(1).split()
    return parts


def locdatalen(project, folder=None):
    """LOCDATALEN of every FC and FB code subblock (SUBBLKTYP 12, 14) under
    project (under its block folder, given one), by block name."""
    sizes = {}
    top = os.path.join(project, 'ombstx', 'offline', folder) if folder else project
    for root, _, files in os.walk(top):
        for name in files:
            if name.upper() != 'SUBBLK.DBF':
                continue
            d = open(os.path.join(root, name), 'rb').read()
            n, hl, rl = struct.unpack('<IHH', d[4:12])
            fields, o = [], 32
            while d[o] != 0x0d:
                fields.append((d[o:o + 11].split(b'\0')[0].decode(), d[o + 16]))
                o += 32
            for i in range(n):
                r, p, row = d[hl + i * rl:hl + (i + 1) * rl], 1, {}
                for fname, ln in fields:
                    row[fname] = r[p:p + ln].strip()
                    p += ln
                for k, typ in SUBBLOCK.items():
                    if r[:1] != b'*' and row['SUBBLKTYP'] == b'%05d' % typ:
                        sizes[f"{k}{int(row['BLKNUMBER'])}"] = int(row['LOCDATALEN'])
    return sizes


DEFAULT_SETS = os.path.expanduser('~/.config/sclbench/lift.toml')


def project_sets(path=None):
    """The lift gate's project sets: run name -> (project, folder).

    A round's run is a folder under oracle/, so a set the lift gate names by a
    project and one of its block folders has no run and the gate refused it
    ("no such file or directory", night/done/task-t6d-nr.md: four sets, 581
    blocks). The lift gate already reads these sets, and recompiling such a set
    is the same lift from the same folder, so the same local file says where the
    blocks are; real projects are referenced by path only, never committed.
    """
    path = path or DEFAULT_SETS
    if not os.path.exists(path):
        return {}
    found = {}
    with open(path, 'rb') as f:
        entries = tomllib.load(f).get('project', [])
    for entry in entries:
        name = entry.get('name')
        if name and os.path.isdir(entry.get('project', '')):
            found[name] = (entry['project'], entry.get('folder'))
    return found


def locate(run, sets):
    """What a run name stands for: (the path `project` takes, its folder).
    An oracle run is a folder under oracle/ with no folder of its own."""
    project, folder = sets.get(run, (None, None))
    return (project, folder) if project else (f'oracle/{run}', None)


def source_dir(binary, run, project, folder, work):
    """Where a run's data sources are. An oracle run keeps them beside itself
    (`oracle.sh` lifts them out of the run's own sources); a project set has
    none, so the project's DB and UDT sources are written as the oracle keeps
    them, `0_DBn.scl` and `0_0_UDTn.scl`, outside oracle/ so the lift gate's
    roots do not see them."""
    if project is None:
        return run
    into = os.path.join(work, run, 'sources')
    shutil.rmtree(into, ignore_errors=True)
    written = os.path.join(work, run, 'blocks')
    shutil.rmtree(written, ignore_errors=True)
    subprocess.run([binary, 'project', 'stl', project, '--out', written]
                   + (['--folder', folder] if folder else []),
                   capture_output=True, check=True)  # --out prints a status line
    os.makedirs(into)
    for name in os.listdir(written):
        # a DB or a UDT is a source the oracle compiles; an FC and an FB are
        # lifted in place of these
        m = re.fullmatch(r'(DB|UDT)(\d+)\.awl', name)
        if m:
            prefix = '0_0_' if m.group(1) == 'UDT' else '0_'
            shutil.copyfile(os.path.join(written, name),
                            os.path.join(into, f'{prefix}{m.group(1)}{m.group(2)}.scl'))
    return into


def lift_run(binary, run, work, project=None, folder=None):
    """Lift oracle run RUN, or the block folder of project as RUN."""
    out_dir = os.path.join(work, run, 'lifted')
    shutil.rmtree(out_dir, ignore_errors=True)  # lift writes into an empty directory only
    res = subprocess.run([binary, 'project', 'lift', project or f'oracle/{run}', '--out', out_dir]
                         + (['--folder', folder] if folder else []),
                         capture_output=True, text=True)
    if res.returncode != 0:
        sys.exit(f'{run}: lift failed: {res.stderr}')
    lifted, refused = [], []
    for line in res.stdout.splitlines():
        cols = line.split('\t')
        if kind(cols[0]) not in SUBBLOCK:
            continue
        if cols[1] == 'lifted':
            lifted.append(cols[0])
        else:
            refused.append((cols[0], cols[2]))
    return out_dir, lifted, refused


def differing(block, old, new, old_size, new_size):
    """The parts of a code subblock that differ, LOCDATALEN with both sizes,
    and the note of an SSBPART difference counted as equal (projcmp.compared)."""
    diffs, note = projcmp.compared(block, old, new)
    if old_size != new_size:
        diffs.append(f'LOCDATALEN {old_size}->{new_size}')
    return diffs, note


# Instructions that read the RLO, /FC or BR a copy of the OK flag leaves
# (`CLR; A L 14.2; SAVE`): a copy taken out before one of them changes what
# it reads. A load, a store or arithmetic reads none of them.
READS_LOGIC = {'A', 'AN', 'O', 'ON', 'X', 'XN', 'A(', 'AN(', 'O(', 'ON(', 'X(', 'XN(', ')',
               '=', 'S', 'R', 'FP', 'FN', 'NOT', 'JC', 'JCN', 'JCB', 'JNB', 'JBI', 'JNBI',
               'BEC', 'CC'}
LOCAL = re.compile(r'L([BWD]) (\d+)$|L (\d+)\.[0-7]$')


def stl_body(text):
    """The instructions of `project stl` as (label, mnemonic, operand), labels
    and jump targets renamed by first appearance: a recompile may number its
    labels apart."""
    lines = text.splitlines()
    start = next((i for i, line in enumerate(lines) if line.startswith('NETWORK')), len(lines))
    out, names = [], {}

    def name(label):
        return names.setdefault(label, f'M{len(names)}')
    for line in lines[start:]:
        line = line.split('//')[0].strip()
        if not line or line.startswith(('NETWORK', 'TITLE')):
            continue
        label = None
        m = re.match(r'(\w+): (.*)', line)
        if m:
            label, line = name(m.group(1)), m.group(2)
        mnemonic, _, operand = line.partition(' ')
        operand = operand.strip()
        if mnemonic.startswith(('J', 'LOOP')) and re.fullmatch(r'\w+', operand):
            operand = name(operand)
        out.append((label, mnemonic, operand))
    return out


def ok_flag(body):
    """The local bit the prologue sets for Scl_SetOKFlag, `SET; SAVE; = L
    10.2` (or `SET; SAVE; SET; = L 14.2` in unoptimized code); None without it."""
    head = [(m, o) for _, m, o in body[:4]]
    if head[:2] != [('SET', ''), ('SAVE', '')]:
        return None
    return next((o for m, o in head[2:] if m == '=' and LOCAL.match(o)), None)


def local_bytes(operand):
    """The bytes of the L area an operand covers, None for another operand."""
    m = LOCAL.match(operand)
    if not m:
        return None
    if m.group(3):
        return range(int(m.group(3)), int(m.group(3)) + 1)
    width = {'B': 1, 'W': 2, 'D': 4}[m.group(1)]
    return range(int(m.group(2)), int(m.group(2)) + width)


def without_copies(body):
    """The body without its copies of the OK flag, `CLR; A flag; SAVE`, `A
    flag; SAVE` and a bare `SAVE` after the prologue, each followed by an
    instruction that reads no RLO, /FC or BR."""
    flag = ok_flag(body)
    if flag is None:
        return body
    out, at = list(body[:2]), 2
    while at < len(body):
        span = next((n for n, shape in ((3, [('CLR', ''), ('A', flag), ('SAVE', '')]),
                                        (2, [('A', flag), ('SAVE', '')]), (1, [('SAVE', '')]))
                     if [(m, o) for _, m, o in body[at:at + n]] == shape), 0)
        # A label on the copy's first instruction moves to the instruction
        # after it: a jump there then reads the same values (FC20228 of
        # fuzz seeds 1641-1680, copies after a JO jumping to the CLR).
        label = body[at][0] if span else None
        inner = any(lab for lab, _, _ in body[at + 1:at + span])
        nxt = body[at + span] if at + span < len(body) else None
        follows = nxt[1] if nxt else 'BE'
        if span and not inner and follows not in READS_LOGIC and not (label and (nxt is None or nxt[0])):
            if label:
                body = body[:at + span] + [(label,) + tuple(nxt[1:])] + body[at + span + 1:]
            at += span
            continue
        out.append(body[at])
        at += 1
    return out


def without_stagings(body):
    """The body without a value staged in a scratch cell and read straight
    back before the next load, `T LD 8; L LD 8; L #k`: ACCU1 and ACCU2 hold
    the same then. Only a cell the rest of the block does not touch."""
    if any(m in ('L', 'T') and o.startswith(('LB [', 'LW [', 'LD [')) for _, m, o in body):
        return body
    out, at = [], 0
    while at < len(body):
        pair = body[at:at + 3]
        if (len(pair) == 3 and pair[0][1] == 'T' and pair[1][1:] == ('L', pair[0][2])
                and pair[2][1] == 'L' and pair[1][0] is None and local_bytes(pair[0][2])):
            cell = set(local_bytes(pair[0][2]))
            rest = body[:at] + body[at + 2:]
            if not any(cell & set(local_bytes(o) or ()) for _, _, o in rest):
                at += 2
                continue
        out.append(body[at])
        at += 1
    return out


def equivalent(old_stl, new_stl):
    """Whether two codes differ only by copies of the OK flag and stagings
    in scratch cells: the same values in the same order. A copy saves the
    flag into BR, so ENO may be saved at another point."""
    old, new = (without_stagings(without_copies(stl_body(t))) for t in (old_stl, new_stl))
    return old == new


def stl(binary, project, block, folder=None):
    return subprocess.run([binary, 'project', 'stl', project, block]
                          + (['--folder', folder] if folder else []),
                          capture_output=True, text=True, check=True).stdout


def source(text, flip_debug=False):
    """A lifted text as the oracle compiles it: the gate's header (the debug
    option flipped with flip_debug), CRLF, no line past 254 characters."""
    return mkpack.crlf(header(text, flip_debug) + '\n' + strip_pragma(text))


def fresh_in(work, compile_):
    """The input folder of a round, emptied when the round compiles: stale
    sources would be compiled too."""
    in_dir = os.path.join(work, 'in')
    if compile_:
        shutil.rmtree(in_dir, ignore_errors=True)
    os.makedirs(in_dir, exist_ok=True)
    return in_dir


def data_sources(run, in_dir, sources):
    """Copy the UDT, global DB and instance DB sources of RUN into in_dir and add
    their paths to sources; the names of the instance DBs. The lifter names
    global data DBs, it does not write them: their original sources compile
    first (0_DB < 0_FC)."""
    instance_dbs = set()
    for name, text in data_blocks(run):
        prefix = data_prefix(name, text, instance_dbs)
        if prefix is None:
            continue
        path = os.path.join(in_dir, f'{prefix}{name}.scl')
        with open(path, 'w', encoding='latin-1', newline='') as f:
            f.write(text)
        if path not in sources:
            sources.append(path)
    return instance_dbs


DATA_SECTION = re.compile(r'^(?:DATA_BLOCK (DB\d+)\b.*?^END_DATA_BLOCK|TYPE (UDT\d+)\b.*?^END_TYPE)[^\n]*\n?',
                          re.M | re.S)


def data_blocks(run):
    """(name, text) of each UDT and DB source of RUN: a file of its own
    (`0_DB7.scl`) first, then the DATA_BLOCK and TYPE sections of the other
    sources not given by such a file. A probe may keep its DBs together
    (`0_db.scl`) or a DB beside its FB (lstr1204, lblk1204b: every block
    naming DB members failed to compile without them)."""
    files = sorted(os.listdir(run)) if os.path.isdir(run) else []
    seen, rest = set(), []
    for src in files:
        if not src.endswith('.scl'):
            continue
        with open(os.path.join(run, src), encoding='latin-1', newline='') as f:
            text = f.read()
        m = re.match(r'[a-z0-9]+_((DB|UDT)\d+)\.scl$', src)
        if m:
            seen.add(m.group(1))
            yield m.group(1), text
        else:
            rest.append(text)
    for text in rest:
        for m in DATA_SECTION.finditer(text):
            name = m.group(1) or m.group(2)
            if name not in seen:
                seen.add(name)
                yield name, m.group(0)


def data_prefix(name, text, instance_dbs):
    """The prefix that orders a data source among the lifted ones, None for
    a source the round does not compile; an instance DB's name joins
    instance_dbs."""
    if name.startswith('UDT'):
        # UDTs compile before the DBs declared with them ('0_0' < '0_D', also in PowerShell's sort)
        return '0_0_'
    if re.search(r'^DATA_BLOCK DB\d+\s+FB\d+\s*$', text, re.M):
        # an instance DB compiles after the lifted FBs ('1_' < '1z'),
        # and the FCs naming it after it (rank 2)
        instance_dbs.add(name)
        return '1z_'
    if re.search(r'^DATA_BLOCK DB\d+\s+SFB\d+\s*$', text, re.M):
        # a system FB's instance DB needs no lifted block: it compiles
        # with the global DBs, before the FCs naming it (ltim1204b: TON
        # called as `SFB4.DBn(..)` and read back as `DBn.Q`)
        instance_dbs.add(name)
        return '0_'
    if re.search(r'^DATA_BLOCK DB\d+[ \t\r]*\n(?:(?![ \t]*(?:STRUCT|BEGIN)\b).*\n)*?[ \t]*STRUCT\b',
                 text, re.M):
        # header lines (TITLE, VERSION, AUTHOR...) may stand before STRUCT
        # (pr1124e: c45 lost its two DBs and all 13 blocks to them)
        return '0_'
    return None


def rank(block, text, instance_dbs):
    """oracle.ps1 compiles by file name: FCs first, before the FBs calling them;
    an FC calling an FB through its instance DB after the FBs (and the DBs
    their calls create); an FB naming another FB's instance DB as global data
    after that DB too (lift410f FB9949: `DB9947.buf[k - 41]`)."""
    names_instance = any(re.search(rf'\b{db}\.', text) for db in instance_dbs)
    if kind(block) != 'FC':
        return 2 if names_instance else 1
    return 2 if names_instance or re.search(r'\bFB\d+\.DB\d+', text) else 0


def collect(binary, runs, work, in_dir, sets=None):
    """Lift the runs and copy their data sources into in_dir: the data sources'
    paths, the run of each lifted block, the refused blocks as (run, block,
    why) and the lifted texts as (rank, block, text).

    A run name the sets file gives a project stands for that project's block
    folder, which has no folder under oracle/ to read (`locate`)."""
    sets = sets or {}
    sources, origin, refused, pending, instance_dbs = [], {}, [], [], set()
    for run in runs:
        project, folder = locate(run, sets)
        run_dir = source_dir(binary, run, project, folder, work) if run in sets else run
        if not os.path.isdir(run_dir):
            # a lifted block naming a global DB then compiles to nothing (rc1121ze:
            # 30 of 30 'not compiled', the run's sources kept under another name)
            print(f'{run}: no source folder {run}/, its global DBs are not compiled',
                  file=sys.stderr)
        instance_dbs |= data_sources(run_dir, in_dir, sources)
        out_dir, lifted, ref = lift_run(binary, run, work, project, folder)
        refused += [(run, n, why) for n, why in ref]
        for n in lifted:
            if n in origin:
                sys.exit(f'{n} in both {origin[n]} and {run}')
            origin[n] = run
            text = open(os.path.join(out_dir, f'{n}.scl'), encoding='utf-8').read()
            pending.append((rank(n, text, instance_dbs), n, text))
    return sources, origin, refused, pending


def prefixes(pending):
    """The file name prefix of each lifted text: its rank, then the depth of
    the lifted FCs it calls (an FC) or the lifted FBs it instantiates (an
    FB), as a block compiles after those whatever their numbers."""
    texts = {n: text for _, n, text in pending}
    depths = {}

    def depth(n, pattern, seen=()):
        if (n, pattern) not in depths:
            named = [c for c in dict.fromkeys(re.findall(pattern, texts[n]))
                     if c in texts and c != n and c not in seen]
            depths[n, pattern] = 1 + max((depth(c, pattern, seen + (n,)) for c in named),
                                         default=-1)
        return depths[n, pattern]
    out = {}
    for rank_, n, _ in pending:
        pattern = r'\b(FB\d+)\b' if kind(n) == 'FB' else r'\b(FC\d+)\s*\('
        level = depth(n, pattern) if kind(n) in SUBBLOCK else 0
        out[n] = f'{rank_}_' if level == 0 else f'{rank_}_{kind(n)}z{level}_'
    return out


def write_lifted(pending, in_dir, sources, flip=frozenset()):
    """Write the lifted texts as the oracle's inputs, those of the blocks in
    flip with the debug option flipped, and add their paths to sources."""
    prefix = prefixes(pending)
    for _, n, text in pending:
        path = os.path.join(in_dir, f'{prefix[n]}{n}.scl')
        write_source(path, source(text, n in flip))
        sources.append(path)


def chunk_sources(pending, limit):
    """The pending (rank, block, text) split into rounds of at most `limit`
    sources, each round carrying every lifted block its members call.

    `oracle.sh` compiles the sources of one run into one fresh project, so a
    round must hold a block's callees too: a caller whose callee is in another
    round compiles to no reference at all. The callees' closure is small
    (the largest of a 274-block project set is 12) while the call graph is not --
    one component of 204 with hubs called 130 times -- so a greedy pack by
    closure, the widest first, keeps every round whole.

    Returns a list of (block names, sources to compile) per round; a block
    appears in exactly one round's names but may be compiled in several."""
    texts = {n: text for _, n, text in pending}
    calls = {n: callees(n, text, texts) for n, text in texts.items()}

    def closure(n):
        seen, todo = set(), [n]
        while todo:
            for callee in calls[todo.pop()]:
                if callee not in seen:
                    seen.add(callee)
                    todo.append(callee)
        return seen

    order = sorted(texts, key=lambda n: (-len(closure(n)), n))
    rounds, names, sources = [], [], set()
    for n in order:
        whole = sources | closure(n) | {n}
        if names and len(whole) > limit:
            rounds.append((names, sources))
            names, sources = [], set()
            whole = closure(n) | {n}
        names.append(n)
        sources = whole
    if names:
        rounds.append((names, sources))
    return rounds


def callees(block, text, texts):
    """The lifted blocks TEXT names -- an FC it calls, an FB it instantiates,
    a DB it calls -- that are themselves lifted (`texts` holds them)."""
    named = (set(re.findall(r'\b(FC\d+)\s*\(', text))
             | set(re.findall(r'\b(FB\d+)\b', text))
             | set(re.findall(r'\b(DB\d+)\s*\(', text)))
    return {n for n in named if n in texts and n != block}


def compile_round(name, sources, pending=None, limit=None):
    """Compile the sources as oracle run NAME, in pieces of at most `limit`
    sources where their lifted blocks allow it.

    A round is one `oracle.sh` call, which runs under a 1800 s timeout: a real
    project set's ~274 sources do not finish in one (nr03a, exit 124), while a
    probe's handful does. Each piece therefore compiles as its own run name,
    `<name>c<i>` (oracle.sh wipes `oracle/<run>` on every call, so one name
    cannot hold several). Every piece stays the project oracle.sh made of it
    and `oracle/NAME` records which piece holds which block, so a reader of the
    round finds a block's project through piece_of and the round's log through
    run_log, which merge_rounds fills with the pieces' logs in order.

    Without `pending` the split cannot know what a source calls, so the whole
    list compiles as one run, as it always did."""
    limit = SOURCES_PER_RUN if limit is None else limit
    if not pending or len(sources) <= limit:
        sources.sort(key=os.path.basename)
        run_round(name, sources)
        return
    pieces = chunk_sources(pending, limit)
    written = {n: path for path in sources
               for n in [block_of(path)] if n}
    # A data source (a UDT, a global or instance DB) has no lifted block and is
    # no caller's callee, but every piece needs it: a caller naming a DB whose
    # source is not in its run compiles to nothing. The same holds for a lifted
    # source `block_of` does not name; copying one twice is harmless, dropping
    # it is not.
    data = [path for path in sources if block_of(path) is None]
    for index, (_, piece) in enumerate(pieces, 1):
        paths = data + [written[n] for n in sorted(piece) if n in written]
        if paths:
            run_round(f'{name}c{index}', paths)
    merge_rounds(name, [f'{name}c{index}' for index in range(1, len(pieces) + 1)])


def block_of(path):
    """The lifted block a source file holds: `write_lifted` names it
    `<prefix>_<block>.scl`, and the prefix is the writer's."""
    m = re.search(r'(?:^|_)((?:FC|FB)\d+)\.scl$', os.path.basename(path))
    return m.group(1) if m else None


def oracle(name, sources, timeout, env=None, **kwargs):
    """One `oracle.sh` call whose timeout starts when the VM is ours.

    oracle.sh waits for the one STEP 7 of the VM on `.oracle.lock` in the oracle
    directory; with the wait inside the timeout, a round queued behind other runs
    was killed before it started (lbk1204s: exit 124 after 30 min of waiting).
    The lock is taken here instead and oracle.sh, told by ORACLE_LOCKED, does not
    take it again; an oracle.sh without that check waits on this lock until the
    timeout ends it."""
    with open(os.environ.get('ORACLE_LOCK', '.oracle.lock'), 'w') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        return subprocess.run(['timeout', str(timeout), './oracle.sh', name] + sources,
                              env={**os.environ, **(env or {}), 'ORACLE_LOCKED': '1'}, **kwargs)


def run_round(name, sources):
    """One oracle.sh call: the timeout is the harness's, not a round's."""
    sources.sort(key=os.path.basename)
    oracle(name, sources, TIMEOUT, {'ORACLE_NO_UNL': '1'}, check=True)  # only subblocks compared


def merge_rounds(name, pieces):
    """Leave the pieces as they are, and write the round's index beside them:
    which piece holds which block, and the pieces' logs in order.

    Copying the pieces into one folder does not make one project: a STEP 7
    project's blocks are rows of BAUSTEIN.DBF/SUBBLK.DBF, and copytree leaves
    the last piece's tables, so `oracle/NAME` held 33 of c30d's 1602 FC/FB
    blocks and the gate read the other 1569 as 'not compiled' (33 equal, 1569
    different). A block is read from the piece that wrote it instead (piece_of)."""
    index = {}
    logs = []
    for piece in pieces:
        for block in locdatalen(os.path.join('oracle', piece)):
            index[block] = piece
        log = run_log(piece)
        if os.path.isfile(log):
            logs.append(open(log, encoding='latin-1').read())
    os.makedirs(os.path.join('oracle', name, 'gen'), exist_ok=True)
    with open(piece_index(name), 'w', encoding='latin-1') as f:
        json.dump({'pieces': pieces, 'blocks': index}, f)
    with open(run_log(name), 'w', encoding='latin-1') as f:
        f.write(''.join(logs))


def piece_index(name):
    """Where a split round records its pieces: `oracle/NAME/gen/_pieces.json`."""
    return os.path.join('oracle', name, 'gen', '_pieces.json')


def piece_of(name):
    """{block: piece run name} of a split round, {} for a round of one call."""
    path = piece_index(name)
    if not os.path.isfile(path):
        return {}
    with open(path, encoding='latin-1') as f:
        return json.load(f)['blocks']


def original_sizes(runs, origin, sets=None):
    """LOCDATALEN of each lifted block in the run it was lifted from."""
    sets = sets or {}
    sizes = {}
    for run in runs:
        project, folder = locate(run, sets)
        for n, size in locdatalen(project, folder).items():
            if origin.get(n) == run:
                sizes[n] = size
    return sizes


def scl_errors(log_path):
    """{source file name: its SCL error lines} of a run's `gen/_log.txt`.

    `oracle.ps1` asks the SCL compiler's window for its error list when a source
    writes no block and logs the lines it finds beside the source's status line,
    as the first run that has them does (oracle/pr1123q):

        b_FC23641.scl ok refreshed blocks=0
          sclerr b_FC23641.scl: E: L 00005 C 00046: Invalid data type
          sclerr b_FC23641.scl: Result: 2 Errors, 1 Warning(s)

    so a silent drop names its cause instead of costing a rerun (FC23407, see
    night/done/u1-6-fc23407.md: before this the log held no reason at all). A
    file that is not there has no errors: the runs made before the harness
    logged them read as {}, which is the old behaviour."""
    if not os.path.isfile(log_path):
        return {}
    found = {}
    for line in open(log_path, encoding='latin-1', errors='replace'):
        m = re.match(r'^\s{2}sclerr (\S+?): (.*)$', line.rstrip('\r\n'))
        if m:
            found.setdefault(m.group(1), []).append(m.group(2).strip())
    return found


def run_log(run):
    """A run's compile log: what oracle.sh wrote for it. A project set's round
    is a run as any other (compile_round always names `oracle/RUN`), so the
    layout does not depend on where the sources were lifted from."""
    return os.path.join('oracle', run, 'gen', '_log.txt')


def source_errors(block, errors):
    """The SCL error lines the log recorded for the source holding BLOCK.

    A source's name is a prefix and the block, `<prefix>_<block>.scl`: `a_` for a
    generated block, `1_`/`3_` for a lifted one, and `3_FBz2_FB7.scl` for an FB
    that instantiates others. The prefix is any run of non-underscore characters,
    not a fixed shape: the first real log of these lines has `b_FC23641.scl`
    (oracle/pr1123q) and fuzz writes `a_`, so what the prefix is belongs to
    whoever wrote the source, while the block being a whole component before
    `.scl` is what makes the match. A block of `FB7` must not take the errors of
    `FB8`, and `FC2364` must not take those of `FC23641`."""
    pattern = rf'(?:^|_){re.escape(block)}\.scl$'
    return [e for name, errs in errors.items() if re.search(pattern, name) for e in errs]


def not_compiled_text(block, errors):
    """The line of a block the round's compile wrote no block for: the old text,
    then the SCL errors of the source that held it when the log recorded them.

    One line: both readers parse a block's row by its tabs (fuzz.gate_rows), so
    the errors are joined rather than indented under it."""
    mine = source_errors(block, errors)
    return 'not compiled (lifted source)' + (': ' + '; '.join(mine) if mine else '')


def classify(binary, block, run, name, sizes, sets=None, errors=None, pieces=None):
    """(status, text) of a block of oracle run RUN recompiled as run NAME:
    status 'not compiled', 'equal', 'EQUIV' or 'DIFF', the text as printed;
    sizes its LOCDATALEN in both. A block the round wrote no block for carries
    the SCL errors of its source, when the run's log recorded them (scl_errors).
    PIECES is piece_of(name): a split round's block is read from the piece that
    wrote it, since the pieces are projects of their own."""
    project, folder = locate(run, sets or {})
    new_project, new_folder = locate((pieces or {}).get(block, name), sets or {})
    old = dump(binary, project, block, folder)
    new = dump(binary, new_project, block, new_folder, missing=True)
    if new is None:
        return 'not compiled', not_compiled_text(block, errors or {})
    diffs, note = differing(block, old, new, *sizes)
    status = 'equal'
    if diffs:
        status = 'DIFF'
        parts = {d.split(' ')[0] for d in diffs}
        if parts <= {'MC5CODE', 'ADDINFO', 'LOCDATALEN'} and equivalent(
                stl(binary, project, block, folder), stl(binary, new_project, block, new_folder)):
            status = 'EQUIV'
    text = status + (' ' + ', '.join(diffs) if diffs else '')
    return status, text + (f' ({note})' if note else '')


def compare_round(binary, name, blocks, origin, old_sizes, sets=None):
    """(status, text) of each of blocks recompiled as oracle run NAME, in gate order.

    The round's own compile log is read once: it is where a source STEP 7 wrote
    no block for names the SCL error that dropped it (`sclerr`)."""
    project, folder = locate(name, sets or {})
    pieces = piece_of(name)
    new_sizes = piece_sizes(name, pieces, sets)
    errors = scl_errors(run_log(name))
    return {n: classify(binary, n, origin[n], name, (old_sizes.get(n), new_sizes.get(n)),
                        sets, errors, pieces)
            for n in sorted(blocks, key=order)}


def piece_sizes(name, pieces, sets=None):
    """LOCDATALEN of every block the round wrote, read from the piece that has
    it: the pieces are separate projects, and `oracle/NAME` holds no project of
    its own once a round is split. An unsplit round is read where it always was,
    which for a project set is the project folder of `sets`."""
    if not pieces:
        project, folder = locate(name, sets or {})
        return locdatalen(project, folder)
    sizes = {}
    for piece in set(pieces.values()):
        sizes.update(locdatalen(os.path.join('oracle', piece)))
    return sizes


def different(rows):
    """The blocks whose code differs, the ones a missed debug sign may explain:
    not an equal, equivalent or uncompiled one."""
    return [n for n, (status, _) in rows.items() if status == 'DIFF']


def flip_round(binary, name, runs, pending, origin, old_sizes, compile_, blocks, sets=None):
    """Every lifted text compiled again as oracle run NAME_f, those of blocks
    with the debug option flipped (the blocks they call compile beside them, in
    the first round's order); (status, line text) of each of blocks there."""
    if not blocks:
        return {}
    flipped = f'{name}_f'
    in_dir = fresh_in(os.path.join('work', 'liftgate', flipped), compile_)
    sources = []
    for run in runs:
        project, folder = locate(run, sets or {})
        run_dir = source_dir(binary, run, project, folder,
                             os.path.join('work', 'liftgate', name)) if run in (sets or {}) else run
        data_sources(run_dir, in_dir, sources)
    write_lifted(pending, in_dir, sources, set(blocks))
    if compile_:
        compile_round(flipped, sources, pending)
    texts = {n: text for _, n, text in pending}
    return {n: (status, f'flipped debug={options(texts[n], True)[DEBUG]}: {text}')
            for n, (status, text) in
            compare_round(binary, flipped, blocks, origin, old_sizes, sets).items()}


def report(rows, origin, refused, flipped):
    """Print each block's line (and its flipped round's after it) and the total;
    the number of failures."""
    failures = sum(status in ('DIFF', 'not compiled') for status, _ in rows.values())
    equivalents = sum(status == 'EQUIV' for status, _ in rows.values())
    for n, (_, text) in rows.items():
        print(f'{n}\t{origin[n]}\t{text}')
        if n in (flipped or {}):
            print(f'{n}\t{origin[n]}\t{flipped[n][1]}')
    for run, n, why in refused:
        print(f'{n}\t{run}\tunsupported\t{why}')
    total = (f'total\t{len(origin) - failures - equivalents} equal\t{equivalents} equivalent'
             f'\t{failures} different\t{len(refused)} unsupported')
    if flipped is not None:
        total += f'\t{sum(s == "equal" for s, _ in flipped.values())} equal with debug flipped'
    print(total)
    return failures


def main():
    global TIMEOUT, SOURCES_PER_RUN
    flags = ('--no-compile', '--flip-debug')
    sets_file, rest = None, []
    argv = sys.argv[1:]
    while argv:
        arg = argv.pop(0)
        if arg == '--sets-file':
            sets_file = argv.pop(0) if argv else sys.exit('--sets-file needs a file')
        elif arg.startswith('--sets-file='):
            sets_file = arg.split('=', 1)[1]
        elif arg == '--timeout':
            TIMEOUT = argv.pop(0) if argv else sys.exit('--timeout needs seconds')
        elif arg.startswith('--timeout='):
            TIMEOUT = arg.split('=', 1)[1]
        elif arg == '--sources-per-run':
            SOURCES_PER_RUN = int(argv.pop(0)) if argv else sys.exit('--sources-per-run needs a count')
        elif arg.startswith('--sources-per-run='):
            SOURCES_PER_RUN = int(arg.split('=', 1)[1])
        else:
            rest.append(arg)
    args = [a for a in rest if a not in flags]
    compile_ = '--no-compile' not in rest
    binary, name, runs = os.path.abspath(args[0]), args[1], args[2:]
    sets = project_sets(sets_file)
    unknown = [run for run in runs
               if run not in sets and not os.path.isdir(os.path.join('oracle', run))]
    if unknown:
        sys.exit(f'{", ".join(unknown)}: no oracle/run and no project in '
                 f'{sets_file or DEFAULT_SETS} (--sets-file FILE names the lift gate\'s file)')
    work = os.path.join('work', 'liftgate', name)
    in_dir = fresh_in(work, compile_)
    sources, origin, refused, pending = collect(binary, runs, work, in_dir, sets)
    write_lifted(pending, in_dir, sources)
    if compile_:
        compile_round(name, sources, pending)
    old_sizes = original_sizes(runs, origin, sets)
    rows = compare_round(binary, name, origin, origin, old_sizes, sets)
    flipped = None
    if '--flip-debug' in rest:
        flipped = flip_round(binary, name, runs, pending, origin, old_sizes, compile_,
                             different(rows), sets)
    sys.exit(1 if report(rows, origin, refused, flipped) else 0)


if __name__ == '__main__':
    main()
