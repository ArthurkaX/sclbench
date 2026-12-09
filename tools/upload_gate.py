"""Upload gate: rebuild a project from an upload (real or PLCSIM) and check the
lifted SCL blocks by recompilation.

The lifted FCs/FBs whose language is SCL (lang=4) go in as their lifted SCL;
every block they need (called FCs/FBs, instance and global DBs, transitively)
is copied as it is from the upload project in the guest (C:\\S7Proj\\sclb\\src\\RUN),
except the instance DBs of lifted FBs, which compile from their decoded source. Compiled as oracle run NAME, then the
code subblock and LOCDATALEN of each lifted block is compared with the upload.

A project other than an upload works the same: its lifted SCL compiles into a
fresh project, the rest is copied from a copy of it in the guest.

Run from the oracle directory (see recompile_gate.py):
  upload_gate.py BIN NAME RUN [--no-compile]     RUN: oracle/RUN is the upload project
  upload_gate.py BIN NAME LABEL --project PATH --folder ID --guest GUEST_PATH [--no-compile]
      PATH a local project folder (from local configuration), ID its block folder,
      GUEST_PATH the same project in the guest; LABEL names the work directory
  --only FB5,FC7,...     only these lifted blocks compile from SCL, every other block is
      copied from the upload: a round on the blocks that failed takes minutes, not hours
  --flip-debug   then the blocks that differ again, as run NAME_f with --only and
      Scl_CreateDebugInfo flipped (`--flipped`): a block equal there is a debug sign the
      lifter missed or read falsely, not a text defect (the option is one bit the
      compiler settles: a wrong guess costs one more compile, not a refusal)
  --build SCLB [--proposed]   the lifted SCL and the DB sources come from `sclbench build`
      of SCLB (the same project with a name layer; --proposed: its proposals as if
      accepted): the blocks compile under the layer's names, and a global DB whose
      build source differs from the project's (members renamed) compiles from it
      instead of being copied. Names do not change code: a block equal without
      names and differing with them is a build defect. The build's Symbols.sdf (the
      project's table with the layer's names) goes in with the sources: the guest
      imports it before they compile, as the lifted SCL names blocks and addresses
      by symbol ("Tank".level, "Lamp")
"""
import os, re, shutil, subprocess, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import recompile_gate as liftgate  # noqa: E402  (dump, locdatalen, header, strip_pragma)

REF = re.compile(r'\b(FC|FB|DB|DI|UDT)\s*(\d+)\b')
GUEST_SRC = 'C:\\S7Proj\\sclb\\src\\'  # + RUN: the upload project copied into the guest
SYSTEM = re.compile(r'\b(SFC|SFB)\s*(\d+)\b')


ZERO_ANY = re.compile(r':=\s*P#[^;\n]*\s[A-Z_]+\s+0\s*;')


def refs(text, symbols=None):
    """Block names a source text refers to: FC/FB/DB/UDT, `DB 5` and `DB5` alike,
    and a quoted block symbol (`"F_GLOBDB".MODE`, as the decoder writes a DB
    member the symbol table names: a real upload's FC) by `symbols`, symbol -> block."""
    out = set()
    for kind, num in REF.findall(text):
        out.add(('DB' if kind == 'DI' else kind) + num)
    for name in re.findall(r'"([^"\n]+)"', text):
        if symbols and name in symbols:
            out.add(symbols[name])
    return out


def folder_args(folder):
    return ['--folder', folder] if folder else []


def listing(text):
    """name -> (lang, subblock numbers) of every block of a `project blocks` listing."""
    out, cur = {}, None
    for line in text.splitlines():
        m = re.match(r'(\w+\d+) lang=(\d+)', line)
        if m:
            cur = m.group(1)
            out[cur] = (int(m.group(2)), set())
            continue
        m = re.match(r'\s+subblock (\d+)', line)
        if m and cur:
            out[cur][1].add(int(m.group(1)))
    return out


def block_symbols(text):
    """symbol -> block name of a `project blocks` listing."""
    out, cur = {}, None
    for line in text.splitlines():
        m = re.match(r'(\w+\d+) lang=', line)
        if m:
            cur = m.group(1)
            continue
        m = re.match(r'\s+symbol "(.*)"$', line)
        if m and cur:
            out[m.group(1)] = cur
    return out


def blocks(binary, project, folder=None):
    """name -> (lang, subblock numbers) of every block in the project, and
    symbol -> name."""
    out = subprocess.run([binary, 'project', 'blocks', project] + folder_args(folder),
                         capture_output=True, text=True, check=True).stdout
    return listing(out), block_symbols(out)


# The subblock of a block's declaration (its source text, member names) by
# block type, as a fresh compile writes them; an upload keeps it for only some
# DBs and for no FC or FB. SCL resolves `DB5.member` against it: a copied DB
# without it gives no block, `DB5.DW[0]` compiles (oracle upgprobe3, upgprobe4:
# the same DB compiled from its decoded source names its members). A call of a
# copied FC or a multi-instance of a copied FB gives no block either
# (upgprobe5): those compile from the source STEP 7 generates for them
# (`FC12 source` in the copy list).
DECLARATION = {'DB': 6, 'FB': 4, 'FC': 5}


def declared(name, subblocks):
    return DECLARATION.get(name[:2]) in subblocks


def copy_line(name, subblocks):
    """A copy list line: the block's name, `source` after it when the guest
    is to compile it from its generated source."""
    return name if declared(name, subblocks) or name[:2] not in ('FC', 'FB') else f'{name} source'


def declarations(stl_text):
    """The declaration sections of a `project stl` text: what comes before
    its first network. A know-how protected block's generated source lacks
    its static variables and its code (a real upload's FB, a TSEND: STAT8 and STAT9
    missing, so the instance DB of an FB holding it as a multi-instance gave
    no block); the guest puts these sections in instead (ORACLE_DECL)."""
    head = re.split(r'^NETWORK\s*$', stl_text, maxsplit=1, flags=re.M)[0]
    return head.strip() + '\n'


def stl_all(binary, project, folder, out_dir):
    """Every block of the folder decoded once into out_dir (`project stl --out`):
    one block at a time reads the whole folder again, seconds per block on a
    large project. Returns a lookup of a block's text by name."""
    shutil.rmtree(out_dir, ignore_errors=True)  # stl writes into an empty directory only
    res = subprocess.run([binary, 'project', 'stl', project, '--out', out_dir] + folder_args(folder),
                         capture_output=True, text=True, encoding='utf-8')
    if res.returncode != 0:
        sys.exit(f'stl failed: {res.stderr}')

    def text(name):
        with open(os.path.join(out_dir, f'{name}.awl'), encoding='utf-8') as f:
            return f.read()
    return text


def compile_order(names, deps):
    """names in one topological order: a block after what it names (an
    instance DB after its FB, a caller after its callee); the back edges of a
    cycle are dropped."""
    seq, seen = [], set()
    def visit(n):
        if n in seen:
            return
        seen.add(n)
        for c in sorted(deps.get(n, ())):
            if c != n and c in names:
                visit(c)
        seq.append(n)
    for n in sorted(names):
        visit(n)
    return seq


def grouped(seq, deps, kind):
    """seq reordered so that inputs of one kind (`kind(n)`, the source's language)
    stay together: each block still comes after every block before it in seq that
    it names, and among the blocks ready the next one is of the kind at hand while
    there is one. The guest compiles consecutive inputs of one kind as one source;
    DBs placed by their readers alone split a real upload's 266 inputs into 113
    compiles of about 9 s each, while its global DBs need nothing at all."""
    at = {n: i for i, n in enumerate(seq)}
    need = {n: {c for c in deps.get(n, ()) if c in at and at[c] < at[n]} for n in seq}
    out, done, left, cur = [], set(), list(seq), None
    while left:
        # the first block left is always ready: what it names came before it in seq
        ready = [n for n in left if need[n] <= done]
        n = next((r for r in ready if kind(r) == cur), ready[0])
        cur = kind(n)
        out.append(n)
        done.add(n)
        left.remove(n)
    return out


def forward_dbs(seq, deps, dbs):
    """The DBs of `dbs` a block of `seq` names before the DB comes in it."""
    at = {n: i for i, n in enumerate(seq)}
    return sorted({d for n in seq for d in deps.get(n, ()) if d in dbs and at.get(d, -1) > at[n]})


def options(argv):
    """Positional arguments and the --project, --folder, --guest, --only, --build values."""
    args, opts, i = [], {}, 0
    while i < len(argv):
        if argv[i] in ('--project', '--folder', '--guest', '--only', '--build'):
            opts[argv[i][2:]] = argv[i + 1]
            i += 2
        else:
            args.append(argv[i])
            i += 1
    return args, opts


FLAGS = ('--no-compile', '--flip-debug', '--flipped', '--proposed')


def flip_argv(argv, name, differing):
    """The arguments of the flipped round: run NAME_f, only the blocks that
    differ, every one with the debug option flipped; the other options kept."""
    args, opts = options([a for a in argv if a not in FLAGS])
    args[1] = f'{name}_f'
    opts['only'] = ','.join(differing)
    return (args + [x for k, v in opts.items() for x in (f'--{k}', v)]
            + [a for a in argv if a in ('--no-compile', '--proposed')] + ['--flipped'])


# A build's files are cp1252, with the bytes of the CHAR literals the decoder
# read in cp1251: latin-1 passes every byte through unchanged.
BUILD_ENCODING = 'latin-1'


def build(binary, sclb, folder, work, proposed):
    """`sclbench build` of sclb into work/build: block -> its source text, for
    the blocks the build compiles (lifted SCL, DB and UDT sources), and the path
    of its symbol table (Symbols.sdf), None without one."""
    out = os.path.join(work, 'build')
    shutil.rmtree(out, ignore_errors=True)
    res = subprocess.run([binary, 'build', sclb, out] + folder_args(folder)
                         + (['--proposed'] if proposed else []),
                         capture_output=True, text=True, encoding='utf-8')
    if res.returncode != 0:
        sys.exit(f'build failed: {res.stdout}{res.stderr}')
    print(res.stdout.strip())
    plcs = [d for d in os.listdir(out) if not d.startswith('.')]
    if len(plcs) != 1:
        sys.exit(f'build: one block folder expected, got {plcs} (--folder?)')
    texts, stubs = {}, {}
    with open(os.path.join(out, plcs[0], 'order.txt'), encoding=BUILD_ENCODING) as f:
        order = f.read()
    seq = build_seq(order)
    files = order_files(order)

    def read(file):
        with open(os.path.join(out, plcs[0], file), encoding=BUILD_ENCODING, newline='') as g:
            return g.read()
    for block, file in files.items():
        if file:
            texts[block] = read(file)
    for block, file in order_stubs(order).items():
        stubs[block] = read(file)
    scl = {block for block, file in files.items() if file and file.endswith('.scl')}
    sdf = os.path.join(out, plcs[0], 'Symbols.sdf')
    return texts, scl, (sdf if os.path.exists(sdf) else None), stubs, seq


def order_files(text):
    """block -> its file of a build's order.txt (`FB10<TAB>fb10_mixer.scl`), None
    for a block the build copies (`FB7<TAB>copy`)."""
    out = {}
    for line in text.splitlines():
        block, how = line.split('\t')
        if not how.endswith(STUB):
            out[block] = None if how == 'copy' else how
    return out


STUB = '_decl.scl'


def order_stubs(text):
    """FB -> its stub of a build's order.txt: the FB with its declarations alone, which
    a cycle of FBs reading each other's instance DBs compiles against first."""
    return {block: how for block, how in (line.split('\t') for line in text.splitlines())
            if how.endswith(STUB)}


def build_seq(text):
    """The inputs of a build's order.txt in its order: the last line of a block is its
    source; an earlier line is its stub (`FB230_decl`, the FB's declarations alone)
    or a DB compiled against such a stub ahead of its readers (`DB230_ahead`)."""
    lines = [line.split('\t') for line in text.splitlines()]
    last = {block: i for i, (block, _) in enumerate(lines)}
    out = []
    for i, (block, how) in enumerate(lines):
        if how == 'copy':
            continue
        if how.endswith(STUB):
            out.append(block + '_decl')
        else:
            out.append(block if last[block] == i else block + '_ahead')
    return out


def base(n):
    """The block of an input: `FB230_decl` and `DB230_ahead` are FB230 and DB230."""
    return n.split('_')[0]


def order_inputs(bseq, seq, deps, stub_refs):
    """The build's order (build_seq) with the gate's order of what it lacks after it;
    deps gain the stubs' (`stub_refs`), a DB compiled ahead needs its FB's stub, and a
    block between a DB compiled ahead and its own line reads the one ahead."""
    out = bseq + [n for n in seq if n not in bseq]
    at = {n: i for i, n in enumerate(out)}
    for n in out:
        if n.endswith('_decl'):
            deps[n] = stub_refs(base(n)) - {base(n)}
        elif n.endswith('_ahead'):
            deps[n] = {d + '_decl' for d in deps.get(base(n), ()) if d + '_decl' in at}
    for n in out:
        if n == base(n):
            deps[n] = {d + '_ahead' if at.get(d + '_ahead', len(out)) < at[n] < at.get(d, len(out))
                       else d for d in deps.get(n, ())}
    return out


SDF_ROW = re.compile(r'^"([^"]*)","([^"]*)",')
SDF_BLOCK = re.compile(r'^(FC|FB|DB|UDT|SFC|SFB|OB)\s+(\d+)$')


def sdf_symbols(text):
    """symbol -> block of an SDF symbol table's block rows (`"Tank    ","DB     15   ",...`)."""
    out = {}
    for line in text.splitlines():
        m = SDF_ROW.match(line)
        block = m and SDF_BLOCK.match(m.group(2).strip())
        if block:
            out[m.group(1).rstrip()] = block.group(1) + block.group(2)
    return out


def same_source(a, b):
    """Two DB sources alike but for line ends and the spaces around lines."""
    def lines(t):
        return [line.strip() for line in t.splitlines() if line.strip()]
    return lines(a) == lines(b)


def write_input(path, text, built):
    """An input as the oracle compiles it: a build's bytes as they are,
    otherwise in the gate's code page."""
    if built:
        with open(path, 'w', encoding=BUILD_ENCODING, newline='') as f:
            f.write(text)
    else:
        liftgate.write_source(path, text)


def main():
    args, opts = options([a for a in sys.argv[1:] if a not in FLAGS])
    compile_ = '--no-compile' not in sys.argv
    flipped = '--flipped' in sys.argv
    binary, name, run = os.path.abspath(args[0]), args[1], args[2]
    project, folder = opts.get('project', f'oracle/{run}'), opts.get('folder')
    guest = opts.get('guest', GUEST_SRC + run)
    work = os.path.join('work', 'upgate', name)
    in_dir = os.path.join(work, 'in')
    if compile_:
        shutil.rmtree(in_dir, ignore_errors=True)
    os.makedirs(in_dir, exist_ok=True)
    listed, symbols = blocks(binary, project, folder)
    langs = {n: lang for n, (lang, _) in listed.items()}
    out_dir, lifted, refused = liftgate.lift_run(binary, run, work, project, folder)
    stl = stl_all(binary, project, folder, os.path.join(work, 'stl'))
    lifted = [n for n in lifted if langs.get(n) == 4]
    if 'only' in opts:
        lifted = [n for n in lifted if n in set(opts['only'].split(','))]
    if not lifted:
        # an upload's run directory holds the oracle's project, not the
        # upload: without --project and --folder nothing is SCL
        sys.exit(f'{project}: no SCL block lifted (--project, --folder, --only?)')
    built, sdf, stubs, bseq = None, None, {}, []
    if 'build' in opts:
        built, scl, sdf, stubs, bseq = build(binary, opts['build'], folder, work,
                                             '--proposed' in sys.argv)
        missing = [n for n in lifted if n not in built]
        if missing:
            sys.exit(f'build: not lifted there: {missing}')
        # every block the build lifts compiles from its SCL, whatever language the
        # upload records: its callers name its formals as that source declares
        # them (e2e6: an FC flagged STL copied, its SCL callers gave no block)
        if 'only' not in opts:
            lifted += sorted(n for n in scl if n not in lifted)
        texts = {n: built[n] for n in lifted}
        if sdf:
            # the layer's block names beside the upload's: its STL sources keep these
            with open(sdf, encoding=BUILD_ENCODING) as f:
                symbols = {**symbols, **sdf_symbols(f.read())}
    else:
        texts = {n: open(os.path.join(out_dir, f'{n}.scl'), encoding='utf-8').read() for n in lifted}
    # transitive closure over STL sources of everything else
    sources, todo, systems = {}, set(), set()
    for t in texts.values():
        todo |= refs(t, symbols)
        systems |= {k + v for k, v in SYSTEM.findall(t)}
    while todo:
        n = todo.pop()
        if n in texts or n in sources or n not in langs:
            continue
        sources[n] = stl(n)
        todo |= refs(sources[n], symbols)
        systems |= {k + v for k, v in SYSTEM.findall(sources[n])}
    deps = {n: refs(t, symbols) for n, t in {**texts, **sources}.items()}
    instance = {}  # instance DB -> FB
    for n, t in sources.items():
        m = re.search(r'^\s*FB\s*(\d+)\s*$', t, re.M) if n.startswith('DB') else None
        if m:
            instance[n] = 'FB' + m.group(1)
    for db, fb in instance.items():
        deps[db] = deps[db] | {fb}
    seq = compile_order(set(texts) | set(sources), deps)
    # what is not lifted stays as the upload has it: copied block by block from
    # the upload project in the guest (FCs/FBs in dependency order, then DBs);
    # only the lifted SCL and the instance DBs of lifted FBs compile from source,
    from_source = {db for db, fb in instance.items() if fb in texts}
    # and the global DBs without their declaration (DECLARATION); an instance
    # DB's source needs its FB's declaration, which a copied FB lacks as well
    # (upg7: such instance DBs compiled from source gave no block)
    from_source |= {n for n in sources if n.startswith('DB') and n not in instance
                    and not declared(n, listed[n][1])}
    # An FB without its declaration compiles from STEP 7's generated source
    # (copy_line); its instance DB copied from the upload no longer matches it,
    # and an SCL call through that DB then asks in a hidden dialog whether to
    # overwrite it (a real upload's FC calling an FB through its DB): such a DB compiles from its
    # source too, after the FB is there.
    from_source |= {db for db, fb in instance.items()
                    if fb in sources and not declared(fb, listed[fb][1])}
    # An ANY of length 0 (`P#DB1.DBX 0.0 BYTE 0`, as STEP 7's own generated source
    # writes it too) does not compile: such a DB gave no block alone, and in a batch
    # none of the batch's blocks. It is copied as the upload has it.
    # A build names a global DB's members by the layer: one renamed there compiles
    # from the build's source, as the lifted SCL reading it names them so.
    if built is not None:
        from_source |= {n for n in sources if n.startswith('DB') and n not in instance
                        and n in built and not same_source(built[n], sources[n])}
    from_source -= {n for n in from_source if ZERO_ANY.search(sources[n])}
    kept = [n for n in seq if n in sources and n not in from_source]
    # Lifted FBs reading each other's instance DBs form a cycle no order
    # compiles (a real project: FB1 reads DB2, the instance of FB2, which reads DB1): such a DB is
    # copied from the upload first, with its FB, as SCL names an instance DB's
    # members only through its FB (the DB alone gave "Non-existent
    # function block"); the lifted FB and the DB's source compile over them later.
    # The guest removes such a copy right before its own source compiles (`ahead` in the
    # copy list): over a copied block SCL asks in a hidden dialog and the run hangs.
    # A build breaks such a cycle itself: the FB compiles first from its declarations
    # alone, its DB against it, and both again in their places; the inputs follow its
    # order.txt. A copy holds the upload's positional names, which the build's SCL does
    # not use (a real upload round: 15 blocks of 269 gave none).
    if built is not None:
        seq = order_inputs([n for n in bseq if base(n) in texts or base(n) in from_source],
                           seq, deps, lambda fb: refs(stubs[fb], symbols))
    ahead = forward_dbs(seq, deps, {db for db, fb in instance.items() if fb in texts})
    ahead += sorted({instance[db] for db in ahead})
    kept += ahead
    kept = [n for n in kept if not n.startswith('DB')] + [n for n in kept if n.startswith('DB')]
    kept += sorted(n for n in systems if n in langs)
    files = []
    inputs = [n for n in seq if base(n) in texts or base(n) in from_source]
    for i, n in enumerate(grouped(inputs, deps, lambda n: n in texts or n.endswith('_decl'))):
        if n.endswith('_decl'):
            text, ext = liftgate.source(stubs[n[:-len('_decl')]], flipped), 'scl'
        elif n.endswith('_ahead'):
            stl_text = built[n[:-len('_ahead')]]
            text, ext = '\r\n'.join(stl_text.splitlines()) + '\r\n', 'awl'
        elif n in texts:
            text, ext = liftgate.source(texts[n], flipped), 'scl'
        else:
            # STL is one instruction a line: not wrapped
            stl_text = built[n] if built is not None and n in built else sources[n]
            text, ext = '\r\n'.join(stl_text.splitlines()) + '\r\n', 'awl'
        path = os.path.join(in_dir, f'{i:03d}_{n}.{ext}')
        write_input(path, text, built is not None)
        files.append(path)
    if sdf:
        # the guest imports an .sdf input before the sources compile (oracle.ps1)
        files.append(shutil.copy(sdf, os.path.join(in_dir, 'Symbols.sdf')))
    decl = os.path.join(work, 'decl')
    shutil.rmtree(decl, ignore_errors=True)
    os.makedirs(decl)
    for n in kept:
        if copy_line(n, listed[n][1]).endswith(' source'):
            liftgate.write_source(os.path.join(decl, f'{n}.txt'),
                                  '\r\n'.join(declarations(sources.get(n) or stl(n)).splitlines()) + '\r\n')
    copy = os.path.join(work, 'copy.txt')
    with open(copy, 'w', encoding=liftgate.SOURCE_ENCODING, newline='\r\n') as f:
        f.write('\n'.join([guest] + [copy_line(n, listed[n][1]) + (' ahead' if n in ahead else '')
                                      for n in kept]) + '\n')
    print(f'lifted SCL {len(texts)}, refused {len([r for r in refused if langs.get(r[0]) == 4])}, '
          f'compiled {len(files)}, kept {len(kept)}')
    if compile_:
        files.sort(key=os.path.basename)
        liftgate.oracle(name, files, 7200, {'ORACLE_NO_UNL': '1', 'ORACLE_NO_GEN': '1', 'ORACLE_COPY': copy,
                                            'ORACLE_DECL': decl})
    new_sizes = liftgate.locdatalen(f'oracle/{name}')
    old_sizes = liftgate.locdatalen(project, folder)
    equal, differing = 0, []
    for n in sorted(texts, key=liftgate.order):
        if n not in new_sizes:
            print(f'{n}\tnot compiled')
            continue
        old = liftgate.dump(binary, project, n, folder)
        new = liftgate.dump(binary, f'oracle/{name}', n)
        diffs, note = liftgate.differing(n, old, new, old_sizes.get(n), new_sizes.get(n))
        print(f'{n}\t' + ('equal' if not diffs else 'differs ' + ','.join(diffs))
              + (f' ({note})' if note else ''))
        equal += not diffs
        differing += [n] if diffs else []
    print(f'total {equal}/{len(texts)} equal' + (' with debug flipped' if flipped else ''))
    if '--flip-debug' in sys.argv and differing:
        sys.stdout.flush()
        subprocess.run([sys.executable, '-I', os.path.abspath(__file__)]
                       + flip_argv(sys.argv[1:], name, differing))


if __name__ == '__main__':
    main()
