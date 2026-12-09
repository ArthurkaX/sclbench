"""Family matrix: every conversion without code (and the widenings) in every
operation of its result type, on either side, with every kind of operand,
compiled by STEP 7, lifted, compiled again.

The pairwise fuzzer draws a sample; this one is the whole product, for the
part of SCL where the code leaves only the order the operands load in:

  conversion  INT_TO_WORD, TIME_TO_DINT, ... and the implicit widenings
  operation   the comparisons, arithmetic and word logic of the result type
  side        the converted operand left, right, or both
  operand     the converted one a variable, constant, element, composite
              expression or call result; the other a variable or composite
  debug       Scl_CreateDebugInfo y and n; Scl_OptimizeObjectCode on, the
              OK flag and array limits off, as in 84% of the real blocks

One block per conversion, operation, side and debug option, its statements
one per operand kind, so a block that fails names its family.

Run from the oracle directory (the one holding oracle.sh):
  matrix.py gen RUN [--first F] [--only TEXT]      write RUN/*.scl and RUN/cases.json
  matrix.py run BIN RUN [--first F] [--only TEXT]  gen, compile as oracle run RUN, lift with
      BIN and compile as RUN_r (recompile_gate.py), then RUN/matrix-report.txt: every block
      STEP 7 refused, the lifter refused or that recompiled to other bytes, with its family,
      and a count of failures by conversion and operation.
  --only TEXT   only the families whose name holds TEXT (`TIME_TO_DINT`, `<`, `debug`)

Block numbers: F the global DB, F+1.. one helper FC per type (a call's result), the
matrix blocks after them (default F = 22000)."""
import json
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fuzz  # noqa: E402  (pragma, compiled_blocks, gate_rows)

# type: (variable stem, constant, composite of two variables or None)
TYPES = {
    'INT': ('int', '7', '{x} + {y}'),
    'DINT': ('dint', 'DINT#700', '{x} + {y}'),
    'REAL': ('real', '2.5', '{x} * {y}'),
    'WORD': ('word', 'W#16#F0', '{x} AND {y}'),
    'DWORD': ('dword', 'DW#16#F0F0', '{x} XOR {y}'),
    'BYTE': ('byte', 'B#16#3', '{x} OR {y}'),
    'CHAR': ('char', "'a'", None),
    'TIME': ('time', 'T#2S', '{x} + {y}'),
}
# the operations SCL allows on two operands of the type
OPERATIONS = {
    'INT': ['=', '<', '+', '-', '*'],
    'DINT': ['=', '<', '+', '-', '*'],
    'REAL': ['=', '<', '+', '*'],
    'WORD': ['=', '<>', 'AND', 'OR', 'XOR'],
    'DWORD': ['=', 'AND', 'XOR'],
    'BYTE': ['=', 'AND', 'OR'],
    'CHAR': ['=', '<'],
    'TIME': ['=', '<', '+', '-'],
}
COMPARISONS = {'=', '<>', '<'}
# (function or None for SCL's implicit widening, from, to)
CONVERSIONS = [
    ('INT_TO_WORD', 'INT', 'WORD'), ('WORD_TO_INT', 'WORD', 'INT'),
    ('DINT_TO_DWORD', 'DINT', 'DWORD'), ('DWORD_TO_DINT', 'DWORD', 'DINT'),
    ('DINT_TO_TIME', 'DINT', 'TIME'), ('TIME_TO_DINT', 'TIME', 'DINT'),
    ('BYTE_TO_CHAR', 'BYTE', 'CHAR'), ('CHAR_TO_BYTE', 'CHAR', 'BYTE'),
    ('CHAR_TO_INT', 'CHAR', 'INT'), ('DINT_TO_INT', 'DINT', 'INT'),
    ('DINT_TO_WORD', 'DINT', 'WORD'), ('DWORD_TO_INT', 'DWORD', 'INT'),
    ('DWORD_TO_WORD', 'DWORD', 'WORD'),
    ('INT_TO_DINT', 'INT', 'DINT'), ('INT_TO_REAL', 'INT', 'REAL'),
    ('DINT_TO_REAL', 'DINT', 'REAL'),
    (None, 'INT', 'DINT'), (None, 'INT', 'REAL'), (None, 'DINT', 'REAL'),
]
SIDES = ['left', 'right', 'both']
KINDS = ['var', 'const', 'element', 'composite', 'call']
FIRST = 22000


def var(ty, which):
    return f'{which}{TYPES[ty][0]}'


def operand(ty, kind, helpers):
    """The converted operand of type `ty`, or None where the type has no such form."""
    stem, constant, composite = TYPES[ty]
    if kind == 'var':
        return f'x{stem}'
    if kind == 'const':
        return constant
    if kind == 'element':
        return f'a{stem}[idx]'
    if kind == 'composite':
        return composite and '(' + composite.format(x=f'x{stem}', y=f'y{stem}') + ')'
    return f'FC{helpers[ty]}(v := x{stem})'


def others(ty):
    """The operand of the result type on the other side: a variable, and a
    composite expression when the type has one."""
    stem, _, composite = TYPES[ty]
    out = [f'z{stem}']
    if composite:
        out.append('(' + composite.format(x=f'z{stem}', y=f'y{stem}') + ')')
    return out


def converted(function, text):
    return f'{function}({text})' if function else text


def statements(conversion, op, side, helpers):
    function, of, to = conversion
    result = 'rbool' if op in COMPARISONS else f'r{TYPES[to][0]}'
    out = []
    for kind in KINDS:
        x = operand(of, kind, helpers)
        if x is None:
            continue
        mine = converted(function, x)
        if side == 'both':
            pairs = [(mine, converted(function, var(of, 'y')))]
        elif side == 'left':
            pairs = [(mine, other) for other in others(to)]
        else:
            pairs = [(other, mine) for other in others(to)]
        out += [f'  {result} := {left} {op} {right};' for left, right in pairs]
    return out


def declarations():
    lines = ['VAR_INPUT', '  idx : INT;']
    for ty, (stem, _, _) in TYPES.items():
        lines.append(f'  x{stem} : {ty};\n  y{stem} : {ty};\n  z{stem} : {ty};')
    lines += ['END_VAR', 'VAR_OUTPUT', '  rbool : BOOL;']
    lines += [f'  r{stem} : {ty};' for ty, (stem, _, _) in TYPES.items()]
    # the arrays temporary: an FC's ARRAY input is read through its pointer
    lines += ['END_VAR', 'VAR_TEMP']
    lines += [f'  a{stem} : ARRAY[1..4] OF {ty};' for ty, (stem, _, _) in TYPES.items()]
    lines.append('END_VAR')
    return '\n'.join(lines)


def helper(fc, ty):
    options = dict.fromkeys(fuzz.FEATURES, False) | {'opt': True}
    return (f'{fuzz.pragma(options)}\nFUNCTION FC{fc} : {ty}\nVAR_INPUT\n  v : {ty};\nEND_VAR\n'
            f'BEGIN\n  FC{fc} := v;\nEND_FUNCTION\n')


def families(only=None):
    """(name, conversion, operation, side, debug) of every block, in a fixed order."""
    out = []
    for conversion in CONVERSIONS:
        function, of, to = conversion
        for op in OPERATIONS[to]:
            # both sides widened implicitly are an operation of the narrower type
            for side in SIDES if function else SIDES[:2]:
                for debug in (False, True):
                    name = (f'{function or f"implicit {of}_TO_{to}"} {op} {side}'
                            f'{" debug" if debug else ""}')
                    if only is None or only in name:
                        out.append((name, conversion, op, side, debug))
    return out


def generate(first, only=None):
    """{file name: source} and the cases: block, family."""
    helpers = {ty: first + 1 + k for k, ty in enumerate(TYPES)}
    files = {f'0_FC{fc}.scl': helper(fc, ty) for ty, fc in helpers.items()}
    cases = []
    number = first + 1 + len(TYPES)
    for name, conversion, op, side, debug in families(only):
        body = statements(conversion, op, side, helpers)
        options = dict.fromkeys(fuzz.FEATURES, False) | {'opt': True, 'debug': debug}
        block = f'FC{number}'
        files[f'a_{block}.scl'] = (f'{fuzz.pragma(options)}\nFUNCTION {block} : VOID\n'
                                   f'{declarations()}\nBEGIN\n' + '\n'.join(body)
                                   + '\nEND_FUNCTION\n')
        cases.append({'block': block, 'family': name, 'statements': body})
        number += 1
    return files, {'cases': cases}


def write_run(run, first, only):
    if os.path.isdir(run) and any(f.endswith('.scl') for f in os.listdir(run)):
        sys.exit(f'{run} already holds sources')
    os.makedirs(run, exist_ok=True)
    files, meta = generate(first, only)
    for name, text in files.items():
        with open(os.path.join(run, name), 'w', encoding='latin-1', newline='\r\n') as f:
            f.write(text)
    with open(os.path.join(run, 'cases.json'), 'w') as f:
        json.dump(meta, f, indent=1)
    return meta


def report(meta, compiled, gate):
    """The failed blocks with their families, then failures by conversion and operation."""
    lines, counts, equal, equivalent = [], {}, 0, 0
    for case in meta['cases']:
        block, family = case['block'], case['family']
        if compiled.get(block, 0) == 0:
            status, detail = 'not compiled', 'not compiled by STEP 7 (generator)'
        else:
            status, detail = gate.get(block, ('missing', 'no gate row'))
        if status == 'equal':
            equal += 1
            continue
        if status == 'equiv':
            equivalent += 1
        key = ' '.join(family.split(' ')[:2] if not family.startswith('implicit')
                       else family.split(' ')[:3])
        counts[key] = counts.get(key, 0) + 1
        lines.append(f'{block}\t{family}\t{detail}')
    head = (f'{len(meta["cases"])} blocks, {equal} recompiled equal, {equivalent} equivalent, '
            f'{len(lines) - equivalent} failed')
    tail = [f'{count}\t{key}' for key, count in sorted(counts.items(), key=lambda kv: -kv[1])]
    return '\n'.join([head] + lines + ['', 'failures by conversion and operation:'] + tail) + '\n'


def run_all(binary, run, first, only):
    meta = write_run(run, first, only)
    sources = sorted(os.path.join(run, f) for f in os.listdir(run) if f.endswith('.scl'))
    oracle = fuzz.recompile_gate.oracle(run, sources, 3600, {'ORACLE_NO_UNL': '1', 'ORACLE_NO_GEN': '1'},
                            capture_output=True, text=True)
    log_path = os.path.join('oracle', run, 'gen', '_log.txt')
    if not os.path.exists(log_path):
        sys.exit(f'oracle.sh {run}: exit {oracle.returncode}, no log\n{oracle.stderr}')
    log = open(log_path, errors='replace').read()
    gate = subprocess.run(['python3', '-I', os.path.join(os.path.dirname(__file__),
                                                         'recompile_gate.py'),
                           binary, f'{run}_r', run], capture_output=True, text=True)
    text = report(meta, fuzz.compiled_blocks(log), fuzz.gate_rows(gate.stdout))
    with open(os.path.join(run, 'matrix-report.txt'), 'w') as f:
        f.write(text + '\n' + gate.stdout + gate.stderr + oracle.stderr)
    return text


def main(argv):
    args, opts = [], {'first': FIRST, 'only': None}
    i = 0
    while i < len(argv):
        if argv[i] in ('--first', '--only') and i + 1 < len(argv):
            opts[argv[i][2:]] = int(argv[i + 1]) if argv[i] == '--first' else argv[i + 1]
            i += 2
        else:
            args.append(argv[i])
            i += 1
    if args[:1] == ['gen'] and len(args) == 2:
        meta = write_run(args[1], opts['first'], opts['only'])
        print(f'{len(meta["cases"])} blocks, '
              f'{sum(len(c["statements"]) for c in meta["cases"])} statements')
    elif args[:1] == ['run'] and len(args) == 3:
        sys.stdout.write(run_all(os.path.abspath(args[1]), args[2], opts['first'], opts['only']))
    else:
        sys.exit(__doc__)


if __name__ == '__main__':
    main(sys.argv[1:])
