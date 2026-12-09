"""Pairwise SCL fuzzer: random synthetic blocks, compiled by STEP 7, lifted, compiled again.

Every block draws its compiler options and the constructs it holds from a
pairwise covering set: each pair of feature values (Scl_CreateDebugInfo on
with a CASE, an FB with EXIT ...) occurs in some block of the run.
Scl_OptimizeObjectCode and Scl_SetOKFlag are drawn apart at the rate real
projects use them (SOLO). The body is random over the block's constructs
only, so a block that fails names the features that may cause it.

Run from the oracle directory (the one holding oracle.sh):
  fuzz.py gen RUN --seed S [--count N] [--first F]   write RUN/*.scl and RUN/cases.json
  fuzz.py run BIN RUN --seed S [--count N] [--first F]
      gen, compile as oracle run RUN, lift with BIN and compile as RUN_r
      (recompile_gate.py), then RUN/fuzz-report.txt: every block that
      STEP 7 refused, the lifter refused or that recompiled to other bytes,
      with its features, and the features over-represented among them. A source
      STEP 7 dropped carries the SCL error that dropped it, when oracle.ps1
      logged one (`  sclerr FILE: E: ...`; recompile_gate.scl_errors).
  --seeds A-B in place of --seed: those seeds in one run, so one oracle call
      and one recompile round (each costs a VM start of the compiler).

Block numbers: F is the global DB, F+1 the helper FC, F+2 the helper FB,
F+3 its instance DB and F+4 the helper FC with a DINT value, the fuzzed blocks
follow, COUNT per seed in the order of the seeds. A seed draws its feature
sets, and each of its blocks its body from the seed and the block's place,
so a seed's sources do not depend on the run it is in nor a block's on the
others: only the block numbers change.
The LATER constructs came after seeds up to 1590 had run: they are drawn after
the others, from a random source of their own, and put between a body's
statements, so a block keeps the body it had before them, one number up (one
with `copyconv` draws its OK flag again: OK_WITH_COPY).
Names are never absolute addresses (c1, t1, db4) nor reserved (q):
STEP 7 writes no block for those (oracle-line-length). Lines stay under
200 characters (a line of 255 or more compiles to nothing)."""
import collections
import itertools
import json
import os
import random
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import recompile_gate  # noqa: E402  (one reader of the run log: `sclerr` lines)

OPTIONS = ['opt', 'ok', 'limits', 'debug']
CONSTRUCTS = ['if', 'case', 'for', 'while', 'repeat', 'exit', 'continue', 'return',
              'call', 'struct', 'db', 'array', 'math', 'conv', 'bytes', 'time', 'fbcall']
# Shapes synthetic probes lifted wrongly while the fuzzer, past 1597 of 1600 blocks
# recompiled equal (seeds 1551-1590), drew none of them (probe run lift808): a
# conversion that copies the bit string in a comparison or arithmetic (FC25120,
# FC25122, FC25134), a call's value beside an operand loaded before it (FC25135),
# a typed constant on either side of a comparison, kept in ACCU1 for the next
# statement (FC25321, FC25316), an element times zero (FB25127, FC25128, FC25129)
LATER = ['copyconv', 'heldcall', 'constcmp', 'zeroelem']
FEATURES = ['fb'] + OPTIONS + CONSTRUCTS + LATER
# a value drawn when nothing forces it: object code optimisation is the
# default, the checks are rarer
LIKELY = {'limits': 0.3, 'debug': 0.3, 'fb': 0.4}
# Options drawn by themselves at about the rate real projects use them, not
# forced into every pair: covering each construct without optimisation or
# with the OK flag made them 15% and 30% of the blocks, and most findings
# came from them, while an options census of 587 SCL blocks of four real
# projects found 3 unoptimized and 3 with the OK flag (`JO` to the code
# clearing it), Scl_CreateDebugInfo shown in 15% and possible in 52%.
SOLO = {'opt': 0.95, 'ok': 0.05}
# A conversion marked Y in the OK column (DINT_TO_TOD, DINT_TO_DATE) has code only
# for the OK flag, a range check (oracle lift808 FC25120): its blocks take the flag
# at this rate in place of SOLO's
OK_WITH_COPY = 0.5
EARLIER = [f for f in FEATURES if f not in SOLO and f not in LATER]
PAIRED = EARLIER + LATER
NUM = ['INT', 'DINT', 'REAL']
BITS = ['WORD', 'DWORD']
TYPES = ['BOOL', 'INT', 'DINT', 'REAL', 'WORD', 'DWORD']
# the types a feature adds to a block's variables
EXTRA = {'bytes': ['BYTE', 'CHAR'], 'time': ['TIME']}
MAX_LINE = 200
# the global DB, the helper FC, the helper FB, its instance DB, the DINT helper FC
HELPERS = 5
# Conversions S7-SCL does by copying the bit string (S7-SCL V5.3, 14.1.3.1); with
# Scl_SetOKFlag those marked Y there (TOD, DATE) check the range
Copy = collections.namedtuple('Copy', 'source target to back')
COPIES = [Copy('DINT', 'TIME_OF_DAY', 'DINT_TO_TOD', 'TOD_TO_DINT'),
          Copy('DINT', 'TIME', 'DINT_TO_TIME', 'TIME_TO_DINT'),
          Copy('DINT', 'DATE', 'DINT_TO_DATE', 'DATE_TO_DINT'),
          Copy('DINT', 'DWORD', 'DINT_TO_DWORD', 'DWORD_TO_DINT'),
          Copy('INT', 'WORD', 'INT_TO_WORD', 'WORD_TO_INT'),
          Copy('REAL', 'DWORD', 'REAL_TO_DWORD', 'DWORD_TO_REAL')]
# the types with a duration between two values and all six comparisons (14-13)
CLOCKS = ('TIME_OF_DAY', 'TIME', 'DATE')
# typed constants of the comparisons of `constcmp`, none of them drawn by `Block.const`
CONSTANTS = {'WORD': ['W#16#00F0', 'W#16#0012', 'W#16#8000'],
             'DWORD': ['DW#16#00001000', 'DW#16#1234', 'DW#16#00000034'],
             'BYTE': ['B#16#12', 'B#16#7E'],
             'INT': ['240', '18', '-7'],
             'DINT': ['DINT#4096', 'DINT#100000']}


def value_pairs(features):
    return {(a, x, b, y) for a, b in itertools.combinations(features, 2)
            for x in (False, True) for y in (False, True)}


def cover(rng, fixed, free, pairs):
    """Values of the `free` features beside the `fixed` ones: the best of a few
    random candidates by the `pairs` they cover, which leave the set."""
    best, gain = None, -1
    for _ in range(40):
        row = fixed | {f: rng.random() < LIKELY.get(f, 0.5) for f in free}
        named = [f for f in PAIRED if f in row]
        new = sum((a, row[a], b, row[b]) in pairs for a, b in itertools.combinations(named, 2))
        if new > gain:
            best, gain = row, new
    named = [f for f in PAIRED if f in best]
    for a, b in itertools.combinations(named, 2):
        pairs.discard((a, best[a], b, best[b]))
    return best


def pairwise(rng, count, later_rng):
    """`count` feature sets (dicts of bools) covering as many value pairs as
    greedy choice does: each set is the best of a few random candidates by
    the pairs it adds, and past full coverage the sets are random. The LATER
    features are chosen from `later_rng` once all sets hold the others, so
    these are drawn as they were before LATER existed; a set depends on the
    sets before it only, as `count` does not change it."""
    pairs = value_pairs(EARLIER)
    rows = []
    for _ in range(count):
        best = cover(rng, {}, EARLIER, pairs)
        best |= {f: rng.random() < p for f, p in SOLO.items()}
        rows.append(best)
    later = value_pairs(PAIRED) - value_pairs(EARLIER)
    for k, row in enumerate(rows):
        rows[k] = cover(later_rng, row, LATER, later)
        if rows[k]['copyconv']:
            rows[k]['ok'] = later_rng.random() < OK_WITH_COPY
    return [{f: row[f] for f in FEATURES} for row in rows], len(pairs) + len(later)


def pragma(features):
    yn = lambda f: 'y' if features[f] else 'n'  # noqa: E731
    return (f"{{Scl_OptimizeObjectCode:='{yn('opt')}'; Scl_SetOKFlag:='{yn('ok')}'; "
            f"Scl_MonitorArrayLimits:='{yn('limits')}'; Scl_CreateDebugInfo:='{yn('debug')}'}}")


def constant_value(text):
    """The value of an INT or DINT expression of literals, `(255 * 255)`; None else."""
    plain = text.replace('DINT#', '')
    if not re.fullmatch(r'[\d\s()+\-*]+', plain):
        return None
    try:
        return eval(plain, {'__builtins__': {}})  # digits, signs, brackets only
    except SyntaxError:
        return None


def literal_value(text):
    """The value of `(a MOD b)` or `(a / b)` of two literals as SCL folds it,
    truncated toward zero; else constant_value's."""
    found = re.fullmatch(r'\((?:DINT#)?(-?\d+) (MOD|/) (?:DINT#)?(-?\d+)\)', text)
    if not found:
        return constant_value(text)
    a, b = int(found[1]), int(found[3])
    if b == 0:
        return None
    quotient = abs(a) // abs(b) * (1 if (a < 0) == (b < 0) else -1)
    return quotient if found[2] == '/' else a - b * quotient


def zero_quotient(text):
    """Whether `text` is a quotient of two literals that truncates to zero, `(3 / 255)`."""
    found = re.fullmatch(r'\((?:DINT#)?(-?\d+) / (?:DINT#)?(-?\d+)\)', text)
    return bool(found) and abs(int(found[1])) < abs(int(found[2]))


def folds_to(text):
    """The value SCL folds an INT or DINT operand of literals to, through brackets
    and ABS: `ABS(0)` is 0, `(3 / 255)` is 0, `ABS(1)` and `(7 MOD 3)` are 1; None
    when it names a variable."""
    while text.startswith('(') and text.endswith(')') and closes(text[1:-1]):
        text = text[1:-1]
    inner = re.fullmatch(r'ABS\((.*)\)', text)
    if inner and closes(inner[1]):
        value = folds_to(inner[1])
        return None if value is None else abs(value)
    return literal_value(f'({text})') if ' ' in text else constant_value(text)


def zero_real(text):
    """What is left of a REAL expression SCL folds to 0.0 although it names a
    variable once the zero is dropped: `v - v` is `v`, `0.0 * e`, `e * 0.0` and
    `0.0 / e` are `e`; None for any other expression."""
    while text.startswith('(') and text.endswith(')') and closes(text[1:-1]):
        text = text[1:-1]
    found = re.fullmatch(r'([\w.\[\]]+) - \1', text)
    if found:
        return found[1]
    found = re.fullmatch(r'0\.0 [*/] (.+)', text) or re.fullmatch(r'(.+) \* 0\.0', text)
    return found[1] if found and closes(found[1]) else None


def divides_to_one(text):
    """Whether `text` is a division of a variable by itself, `(v / v)`, which SCL
    folds to 1: a remainder of an element by it is refused ([`Block.expr`])."""
    while text.startswith('(') and text.endswith(')') and closes(text[1:-1]):
        text = text[1:-1]
    return bool(re.fullmatch(r'([\w.\[\]]+) / \1', text))


def one_remainder(text):
    """Whether `text` is a remainder whose dividend folds to 1 or -1, `(1 MOD t)`,
    `(ABS(1) MOD t)`, `((7 MOD 3) MOD t)`: SCL folds no such remainder, but refuses it
    beside a call ([`Block.expr`])."""
    while text.startswith('(') and text.endswith(')') and closes(text[1:-1]):
        text = text[1:-1]
    for found in re.finditer(' MOD ', text):
        dividend, divisor = text[:found.start()], text[found.end():]
        if closes(dividend) and closes(divisor):
            return folds_to(dividend) in (-1, 1)
    return False


def word_zero(text):
    """Whether a bit-string expression is a zero SCL folds: a literal `16#0`, `v XOR v`,
    or an AND with either of them."""
    while text.startswith('(') and text.endswith(')') and closes(text[1:-1]):
        text = text[1:-1]
    if re.fullmatch(r'(?:B#|W#|DW#)?16#0+', text) or re.fullmatch(r'([\w.\[\]]+) XOR \1', text):
        return True
    for found in re.finditer(' AND ', text):
        left, right = text[:found.start()], text[found.end():]
        if closes(left) and closes(right):
            return word_zero(left) or word_zero(right)
    return False


def constant_factor(text):
    """The product of the literal factors of a product, through its brackets:
    SCL multiplies them out, and refuses `DINT#70000 * (v * DINT#70000)` with
    Constant overflow (fz1119n95 FC20136; probe run pr_fz136c, where `DINT#7 *
    (v * DINT#70000)` compiles). 1 for an expression that is no product."""
    plain = text.replace('DINT#', '')
    while plain.startswith('(') and plain.endswith(')') and closes(plain[1:-1]):
        plain = plain[1:-1]
    if re.fullmatch(r'-?\d+', plain):
        return int(plain)
    if plain.startswith('-(') and closes(plain[2:-1]):
        return constant_factor(plain[1:])
    depth = 0
    for at, ch in enumerate(plain):
        depth += {'(': 1, ')': -1}.get(ch, 0)
        if depth == 0 and plain.startswith(' * ', at):
            return constant_factor(plain[:at]) * constant_factor(plain[at + 3:])
        if depth == 0 and ch == ' ':
            return 1
    return 1


TERM = r'[\w.\[\]#]+'
NOUGHT = r'(?:0|DINT#0|0\.0)'
# a bracketed operand SCL folds to zero ([`Block.expr`])
ZERO = re.compile(rf'\((?P<v>\w+) (?:-|MOD) (?P=v)\)|\({TERM} MOD (?:DINT#)?1\)'
                  rf'|\({NOUGHT} (?:\*|/|MOD) {TERM}\)|\({TERM} \* {NOUGHT}\)')


def constant_operand(text):
    """Whether SCL folds an operand to a constant: one of literals, a zero ZERO names,
    or a name less, by or MOD itself, dotted too (`rec.mdint - rec.mdint`)."""
    while text.startswith('(') and text.endswith(')') and closes(text[1:-1]):
        text = text[1:-1]
    return (folds_to(text) is not None or bool(ZERO.fullmatch(f'({text})'))
            or bool(re.fullmatch(r'([\w.\[\]]+) (?:-|/|MOD) \1', text)))


def closes(text):
    """Whether the brackets of `text` close in it, never below zero."""
    depth = 0
    for ch in text:
        depth += {'(': 1, ')': -1}.get(ch, 0)
        if depth < 0:
            return False
    return depth == 0


class Block:
    """One block's declarations and body over the constructs `features` allows."""

    def __init__(self, rng, features, db, helper, fb_helper, dint_helper=None):
        self.rng, self.has, self.db, self.helper = rng, features, db, helper
        self.dint_helper = dint_helper
        self.vars = {}  # name -> (type, section)
        # declared by the LATER constructs, after the others of their section:
        # name -> (type, section), an array too
        self.late = {}
        self.loop_vars, self.loops = [], 0
        self.types = TYPES + [ty for f, tys in EXTRA.items() if features[f] for ty in tys]
        n = 0
        sections = ('in', 'out', 'tmp') + (('stat',) if features['fb'] else ())
        for sec in sections:
            for ty in self.types + ['BOOL', 'INT']:
                if rng.random() < 0.55:
                    n += 1
                    self.vars[f'{sec}{ty[:2].lower()}{n}'] = (ty, sec)
        for ty in self.types:
            if not any(t == ty and s == 'in' for t, s in self.vars.values()):
                n += 1
                self.vars[f'in{ty[:2].lower()}{n}'] = (ty, 'in')
        self.idx = 'kidx'
        self.vars[self.idx] = ('INT', 'tmp')
        # a call writes a DINT and an INT besides the loop index
        self.vars['tmpdires'] = ('DINT', 'tmp')
        self.vars['tmpinres'] = ('INT', 'tmp')
        self.arr = 'arrv' if features['array'] else None
        if features['struct']:
            for ty in rng.sample(self.types, 3):
                self.vars[f'rec.m{ty.lower()}'] = (ty, 'rec')
        if features['db']:
            for ty in rng.sample(self.types, 3):
                self.vars[f'DB{db}.g{ty.lower()}'] = (ty, 'db')
        # an FB calls the helper FB as a multi-instance, an FC through its
        # instance DB; its output is read after the call
        self.instance = None
        if features['fbcall']:
            fb_name, instance_db = fb_helper
            self.instance = ('inst', 'inst') if features['fb'] else (f'{fb_name}.{instance_db}', instance_db)
            self.fb_helper = fb_name
            self.vars[f'{self.instance[1]}.o'] = ('INT', 'fbout')

    def of(self, ty, writable=False):
        return [v for v, (t, s) in self.vars.items() if t == ty
                and (not writable or s not in ('in', 'fbout')) and v not in self.loop_vars]

    def var(self, ty):
        if ty == 'INT' and self.arr and self.rng.random() < 0.2:
            return f'{self.arr}[{self.index()}]'
        return self.rng.choice(self.of(ty))

    def index(self):
        return str(self.rng.randint(1, 4)) if self.rng.random() < 0.5 else self.idx

    def const(self, ty):
        r = self.rng
        return {
            'INT': lambda: str(r.choice([0, 1, 2, 3, 7, 10, 100, -5, 255])),
            # SCL has no L#: a DINT literal is DINT#n
            'DINT': lambda: 'DINT#' + str(r.choice([0, 1, 5, 1000, 70000, 3])),
            'REAL': lambda: r.choice(['0.0', '1.5', '2.0', '100.0', '-0.5']),
            'WORD': lambda: r.choice(['16#FF', '16#1', '16#8000', 'W#16#F0F0']),
            'DWORD': lambda: r.choice(['16#FFFF', 'DW#16#10000', '16#1']),
            'BOOL': lambda: r.choice(['TRUE', 'FALSE']),
            # upper case: a literal has no lower-case letter ([`Block.operand`])
            'BYTE': lambda: r.choice(['B#16#7F', 'B#16#1', '16#80']),
            'CHAR': lambda: r.choice(["'A'", "'Z'", "'0'"]),
            'TIME': lambda: r.choice(['T#1S', 'T#100MS', 'T#2M', 'T#0MS']),
        }[ty]()

    def wrap(self, ty, depth):
        e = self.expr(ty, depth)
        return f'({e})' if ' ' in e else e

    def expr(self, ty, depth):
        r = self.rng
        if depth <= 0 or r.random() < 0.3:
            # a constant condition leaves dead code the lifter cannot see
            return self.var(ty) if ty == 'BOOL' or r.random() < 0.75 else self.const(ty)
        d = depth - 1
        if r.random() < 0.12:
            special = self.special(ty, d)
            if special:
                return special
        if ty in ('BYTE', 'CHAR', 'TIME'):
            return self.extra(ty, d)
        if ty in NUM:
            k = r.random()
            if k < 0.6 or not self.has['conv']:
                ops = ['+', '-', '*', '/'] + (['MOD'] if ty != 'REAL' else [])
                left = self.wrap(ty, d)
                op = r.choice(ops)
                right = self.wrap(ty, d)
                # `(v - v) * FC1(..)` folds to 0 and STEP 7 refuses the call it drops
                # (2 errors; `tmpin12 * FC1(..)` compiles, fz1117s9 FC20061), and so
                # `(0 MOD v) MOD FC1(..)` and `FC1(..) * (0 MOD v)` (fz1117s13), and
                # `(v MOD v) MOD FC1(..)` and `(v MOD v) * FC1(..)`, while `(v MOD v) MOD
                # w` compiles (fz1117n57 FB20026; probe run pr_gen1118b FC20523-20525).
                # A remainder by 1 is a zero as well: `(arrv[4] MOD 1) * arrv[kidx]`
                # and `(ka MOD 1) / arrv[kidx]` fail as the zero rule below says, where
                # `MOD 2` and `+` compile (fz1119n247 FB20373; probe run pr_fz247c)
                zero = ZERO
                # A quotient of literals that truncates to zero is one too, `(3 / 255) *
                # FC1(..)`, while `(3 / 2) * FC1(..)` compiles (fz1119n103 FB20173; probe
                # runs pr_fz173b, pr_fz173c), and so is a sum of literals that is zero,
                # `(0 + 0) * FC1(..)`, where `(1 + 0)` compiles (fz1119n583 FB20515; probe
                # run pr_fz583e), and a bare `0 / (FC1(..))` (fz1119n535 FC20134; probe
                # run pr_fz535a)
                while op in ('*', '/', 'MOD') and any(
                        (zero.fullmatch(a) or folds_to(a) == 0) and self.helper in b
                        for a, b in ((left, right), (right, left))):
                    left = self.var(ty)
                # A remainder by or of 1 beside a call is refused too: `1 MOD FC1(..)`,
                # `(v / v) MOD FC1(..)` and `FC1(..) MOD 1` (2 errors), while `5 MOD
                # FC1(..)`, `(v / v) * FC1(..)` and `1 MOD v` compile (fz1117s29 FC20041,
                # probe runs pr_fc20041b and pr_fc20041c)
                one = re.compile(r'1|DINT#1|\((\w+) / \1\)')
                while op == 'MOD' and any(
                        one.fullmatch(a) and self.helper in b for a, b in ((left, right), (right, left))):
                    left = self.var(ty)
                # With Scl_MonitorArrayLimits a remainder by or of 1 of an element is
                # refused when its index is not known, `arrv[kidx] MOD 1` and `1 MOD
                # arrv[kidx]` (2 errors, optimized or not, with the OK flag or not),
                # while `arrv[3] MOD 1`, `2 MOD arrv[kidx]` and either without the
                # option compile (fz1117n44 FC20005, probe runs pr_fc20005b, pr_fc20005c;
                # oracle lift653 FC1654 compiled `av[ki] MOD 1` after `ki := 2`); so is
                # `0 MOD arrv[kidx]` (fz1117n55 FC20039; probe run pr_gen1118b FC20520-20522)
                element = f'{self.arr}[{self.idx}]'
                # ABS of such a literal folds to it, `ABS(1) MOD arrv[kidx]` (fz1119n439
                # FC20219, the only remainder of an element in a block STEP 7 refused);
                # an expression holding the element is refused as the element is, `1 MOD
                # (arrv[1] + arrv[kidx])`, where `2 MOD (..)` and Scl_CreateDebugInfo
                # compile (fz1121s903 FC20308; oracle gf1121a FC21908 against FC21907, FC21909)
                while self.has['limits'] and op == 'MOD' and any(
                        folds_to(a) in (-1, 0, 1) and element in b
                        for a, b in ((left, right), (right, left))):
                    left = self.var(ty)
                # A remainder whose dividend names an element by a variable index,
                # beside a divisor that folds to 1 by a division, is refused as well:
                # `(7 MOD arrv[kidx]) MOD (v / v)` and `arrv[kidx] MOD (v / v)`
                # (Internal error in 'loadAKKU1'; fz1124s1471 FB21045, probe run
                # pr1124c, where `(7 MOD arrv[kidx]) MOD 2` compiles, so the divisor
                # alone is no cause, and `arrv[3] MOD (v / v)`, `arrv[1] MOD (v / v)`
                # and `(v MOD w) MOD (v / v)` compile, so the element's index must be
                # the unknown one: fz1124s1471 FC21054, FB20394, FC20289, FB21340).
                # The element loop above misses it: its dividend folds to no literal
                # (`folds_to` is None for an element), so this asks for the element
                # anywhere in the dividend instead.
                while self.has['limits'] and op == 'MOD' and any(
                        element in a and divides_to_one(b)
                        for a, b in ((left, right), (right, left))):
                    left = self.var(ty)
                # With Scl_MonitorArrayLimits SCL fails inside (Internal error in
                # 'loadAKKU1') on a zero beside an expression of an element by a variable
                # index in `*`, `/` and `MOD`: `(v * 0) / arrv[kidx]`, `0 / (arrv[kidx] +
                # w)`, `(w - w) / (arrv[kidx] + w)`, while `+`, `arrv[2]` or no option
                # compile (fz1117n59 FC20044; probe runs pr_gen1118f FC20554, pr_gen1118g);
                # a quotient of literals truncating to zero as well, `(2 / -5) / (arrv[kidx]
                # MOD w)`, where `(6 / -5)` compiles (fz1119n327 FB20046; probe run pr_fz327b),
                # and ABS of a zero, `ABS(0) / ABS(arrv[kidx])`, where `ABS(2)` and
                # Scl_CreateDebugInfo compile (fz1121s991 FC20794; oracle gf1121a FC21905
                # against FC21904, FC21906)
                while self.has['limits'] and op in ('*', '/', 'MOD') and any(
                        (zero.fullmatch(a) or folds_to(a) == 0)
                        and element in b
                        for a, b in ((left, right), (right, left))):
                    left = self.var(ty)
                # A constant expression past the type's range is refused, `(255 * 255) /
                # (v - 100)`: Constant overflow (fz1117n31 FB20026, fz1117n33 FC20039;
                # probe run pr_c255a, where `255 * 128` and `181 * 181` compile)
                if op in ('+', '-', '*') and ty in ('INT', 'DINT'):
                    value = constant_value(f'{left} {op} {right}')
                    bound = 2 ** 15 if ty == 'INT' else 2 ** 31
                    if value is not None and not -bound <= value < bound:
                        right = self.var(ty)
                if op == '*' and ty in ('INT', 'DINT'):
                    bound = 2 ** 15 if ty == 'INT' else 2 ** 31
                    if not -bound <= constant_factor(left) * constant_factor(right) < bound:
                        right = self.var(ty)
                # STEP 7 refuses `(v * a[i]) MOD 1` (2 errors), while `(v * w) MOD 1`,
                # `a[i] MOD 1` and `(v * a[i]) MOD 2` compile (fz1117s22 FB20037)
                # and so a divisor of literals worth 1, `(v * a[i]) MOD (7 MOD 3)`
                # (fz1119n167 FC20574, Internal error in 'loadAKKU1'; probe run
                # pr_fz167a)
                if op == 'MOD' and (right in ('1', 'DINT#1') or literal_value(right) == 1) \
                        and ' ' in left:
                    right = self.var(ty)
                # A remainder of 1 is refused in a remainder with a call on either side:
                # as the dividend, `(1 MOD t) MOD FC(..)`, with the OK flag or without,
                # where `(2 MOD t)`, a variable divisor and `/` compile (fz1119n215 FB20279,
                # Internal error in 'loadAKKU1'; probe run pr_fz215f), and as the divisor,
                # `FC(..) MOD (1 MOD t)`, where `(2 MOD t)`, `/`, a variable dividend and
                # Scl_CreateDebugInfo compile (fz1121s1151 FB21362; oracle gf1121c FC21931,
                # FC21938 against FC21932-FC21935). Only the call: beside a bracket or a
                # function it compiles on either side, `(v + w) MOD (1 MOD t)`, `(1 MOD t)
                # MOD TRUNC(r)` (43 fuzz blocks; fz1117n33 FC20004, fz1117s19 FB20030).
                # The right one is drawn again
                if op == 'MOD' and any(one_remainder(a) and self.helper in b
                                       for a, b in ((left, right), (right, left))):
                    right = self.var(ty)
                return f'{left} {op} {right}'
            if k < 0.7:
                # ABS of a literal folds with its OK flag copy, leaving a copy that names
                # no function (FoldedFunction, `ABS(1)`, fz1120s1271 FC20375), as the REAL
                # functions do ([`Block.special`])
                return f'ABS({self.operand(ty, d)})' if ty == 'INT' else f'-{self.wrap(ty, d)}'
            if ty == 'DINT' and r.random() < 0.4:
                # SCL folds ROUND of a literal; a zero drops out of `+` and `-`
                # and leaves the OK flag copy naming no function (`ROUND(-0.5) +
                # v`: FoldedFunction, fz1117n41 FC20014), another constant stays
                # in the code and lifts (`ROUND(1.5) - v`, fz1117n40 FC20041)
                e = self.expr("REAL", d)
                if e in ('0.0', '-0.5'):
                    e = self.of('REAL')[0]  # no draw: the blocks after it stay as they were
                return f'ROUND({e})'
            sty, fn = r.choice({'INT': [('DINT', 'DINT_TO_INT')]
                                + ([('CHAR', 'CHAR_TO_INT')] if self.has['bytes'] else []),
                                'DINT': [('INT', 'INT_TO_DINT')]
                                + ([('TIME', 'TIME_TO_DINT')] if self.has['time'] else []),
                                'REAL': [('DINT', 'DINT_TO_REAL'), ('INT', 'INT_TO_REAL')]}[ty])
            # STEP 7 folds a converted constant and refuses one out of range
            # (`DINT_TO_INT(DINT#70000)`: Constant out of range, fz1117a FC20035)
            return f'{fn}({self.operand(sty, d)})'
        if ty in BITS:
            k = r.random()
            if k < 0.5 or not self.has['conv']:
                return self.logic(ty, d)
            if k < 0.75:
                # on a literal SCL folds the shift, and its OK flag copy names no
                # function (`.. OR SHR(IN := 16#1, N := 4)`: FoldedFunction, fz1117s7b)
                fn = r.choice(['SHL', 'SHR', 'ROL', 'ROR'])
                return f'{fn}(IN := {self.operand(ty, d)}, N := {r.randint(1, 7)})'
            if ty == 'WORD':
                sty, fn = r.choice([('INT', 'INT_TO_WORD'), ('DINT', 'DINT_TO_WORD')]
                                   + ([('BYTE', 'BYTE_TO_WORD')] if self.has['bytes'] else []))
                # a literal folds, and past the range is refused like `DINT_TO_INT`:
                # `DINT_TO_WORD(DINT#70000)`, Constant out of range (fz1118n63 FC20067)
                return f'{fn}({self.operand(sty, d)})'
            return f'DINT_TO_DWORD({self.expr("DINT", d)})'
        k = r.random()
        if k < 0.4:
            cty = r.choice(NUM + ['WORD'] + [t for t in self.types if t not in TYPES])
            ops = ['=', '<>'] if cty in ('WORD', 'BYTE', 'CHAR') else ['<', '>', '<=', '>=', '=', '<>']
            # a variable compared with itself folds to a constant
            left, right = self.var(cty), self.wrap(cty, d)
            while right == left:
                right = self.wrap(cty, d)
            return f'{left} {r.choice(ops)} {right}'
        if k < 0.8:
            op = r.choice(['AND', 'OR', 'XOR', '&'])
            return f'{self.wrap("BOOL", d)} {op} {self.wrap("BOOL", d)}'
        return f'NOT {self.wrap("BOOL", d)}'

    def extra(self, ty, d):
        """A BYTE, CHAR or TIME expression: word logic on bytes, a conversion,
        a sum of durations."""
        r = self.rng
        k = r.random()
        if ty == 'BYTE' and k < 0.4:
            return self.logic(ty, d)
        if ty == 'TIME' and k < 0.4:
            return f'{self.wrap(ty, d)} {r.choice(["+", "-"])} {self.wrap(ty, d)}'
        if k < 0.7 and self.has['conv']:
            sty, fn = r.choice({'BYTE': [('WORD', 'WORD_TO_BYTE'), ('CHAR', 'CHAR_TO_BYTE')],
                                'CHAR': [('BYTE', 'BYTE_TO_CHAR'), ('INT', 'INT_TO_CHAR')],
                                'TIME': [('DINT', 'DINT_TO_TIME')]}[ty])
            return f'{fn}({self.operand(sty, d)})'
        return self.var(ty) if r.random() < 0.75 else self.const(ty)

    def logic(self, ty, d):
        """Word logic of two bit-string expressions."""
        r = self.rng
        left = self.wrap(ty, d)
        op = r.choice(['AND', 'OR', 'XOR'])
        right = self.wrap(ty, d)
        # With Scl_MonitorArrayLimits and without Scl_CreateDebugInfo a zero AND an
        # expression of an element by a variable index is refused as the zero beside
        # it in arithmetic is ([`Block.expr`]): `INT_TO_WORD(arrv[kidx]) AND (v XOR
        # v)` and `.. AND 16#0`, where `arrv[2]`, `(v XOR w)`, OR and the debug option
        # compile (fz1121s1111 FB20488; oracle gf1121b FC21921, FC21926 against
        # FC21922-FC21925). In an FB STEP 7 refused it in fz1121s1111 and in gf1121b's
        # batch, and compiled it alone (FB21928): as good as refused. A BYTE AND is
        # the same AW, kept apart by analogy only.
        element = f'{self.arr}[{self.idx}]'
        while self.has['limits'] and op == 'AND' and any(
                word_zero(a) and element in b for a, b in ((left, right), (right, left))):
            left = self.var(ty)
        return f'{left} {op} {right}'

    def operand(self, ty, d):
        """An expression that is not a bare literal, nor `v / v`, which SCL folds to one:
        `SIN(tmpre11 / tmpre11)` is the constant SIN(1.0) (FoldedFunction, fz1117s14 FB20035);
        `DINT_TO_INT(v - v)` compiles and lifts (fz1117s15 FB20037), SQRT of it only with
        Scl_CreateDebugInfo ([`Block.special`])."""
        e = self.expr(ty, d)
        folds = re.fullmatch(r'\(?([\w.\[\]]+) / \1\)?', e)
        if folds:
            # no draw: the blocks after it stay as they were; a literal's quotient
            # is the literal, `LN(0.0 / 0.0)` the refused LN(0.0) (fz1119n167
            # FC20055, Standard function argument out of range; probe run pr_fz167a)
            return folds.group(1) if re.search(r'[a-z]', folds.group(1)) else self.of(ty)[0]
        return e if re.search(r'[a-z]', e) else self.var(ty)

    def special(self, ty, d):
        """A math function or a call of the helper FC, where the block has them."""
        r = self.rng
        if ty == 'REAL' and self.has['math']:
            # on a literal SCL folds the function and its OK flag copies,
            # which the code does not name (FoldedFunction), or refuses it
            # (`SQRT(-0.5)`)
            fn = r.choice(['SQRT', 'SIN', 'COS', 'EXP', 'LN', 'ABS'])
            e = self.operand("REAL", d)
            # without Scl_CreateDebugInfo SCL folds `v - v` to 0.0 and refuses
            # SQRT(0.0) and LN(0.0) (Standard function argument out of range,
            # fz1117s27 FC20019; SIN of it compiles, and with the option SQRT
            # does, fz1117s15 FC20016); so a product or quotient with a zero factor,
            # `LN(0.0 * v)`, where `LN(1.5 * v)` and Scl_CreateDebugInfo compile
            # (fz1121s951 FC20517; oracle gf1121a FC21902 against FC21901, FC21903).
            # What is left of it, no draw, as for `v / v`: `0.0 * (v - v)` leaves `v`
            rest = zero_real(e) if fn in ('SQRT', 'LN') else None
            while rest is not None:
                e, rest = rest, zero_real(rest)
                while e.startswith('(') and e.endswith(')') and closes(e[1:-1]):
                    e = e[1:-1]
                folds = re.fullmatch(r'([\w.\[\]]+) / \1', e)
                if folds:
                    e = folds.group(1)
            return f'{fn}({e})'
        if ty == 'INT' and self.has['call']:
            return self.call(d)
        if ty == 'DINT' and self.has['math']:
            return f'TRUNC({self.operand("REAL", d)})'
        return None

    def call(self, d):
        outs = self.of('DINT', writable=True)
        ios = [v for v in self.of('INT', writable=True) if v != self.idx]
        if not outs or not ios:
            return None
        # an FC call names every formal, OUT and IN_OUT too
        return (f'{self.helper}(a := {self.expr("INT", d)}, b := {self.expr("REAL", d)}, '
                f'o := {self.rng.choice(outs)}, io := {self.rng.choice(ios)})')

    def target(self):
        r = self.rng
        while True:
            ty = r.choice(['BOOL', 'INT', 'INT', 'DINT', 'REAL', 'WORD', 'DWORD']
                          + [t for t in self.types if t not in TYPES])
            if ty == 'INT' and self.arr and r.random() < 0.3:
                return ty, f'{self.arr}[{self.index()}]'
            names = self.of(ty, writable=True)
            if names:
                return ty, r.choice(names)

    def stmts(self, depth, n, ind):
        return ''.join(self.stmt(depth, ind) for _ in range(n))

    def stmt(self, depth, ind, kind=None):
        """A statement of `kind`, or of a kind the block has, drawn at random."""
        if kind is None:
            kinds = ['assign'] * 6 + [c for c in ('if', 'case', 'for', 'while', 'repeat',
                                                  'call', 'return', 'fbcall') if self.has[c]]
            if self.loops:
                kinds += [c for c in ('exit', 'continue') if self.has[c]]
            kind = self.rng.choice(kinds) if depth > 0 else 'assign'
        return getattr(self, f'stmt_{kind}')(max(depth, 1), '  ' * ind, ind)

    def stmt_assign(self, depth, p, ind):
        ty, t = self.target()
        return f'{p}{t} := {self.expr(ty, 2)};\n'

    def stmt_if(self, depth, p, ind):
        r = self.rng
        s = f'{p}IF {self.expr("BOOL", 2)} THEN\n' + self.stmts(depth - 1, r.randint(1, 2), ind + 1)
        if r.random() < 0.3:
            s += f'{p}ELSIF {self.expr("BOOL", 1)} THEN\n' + self.stmts(depth - 1, 1, ind + 1)
        if r.random() < 0.5:
            s += f'{p}ELSE\n' + self.stmts(depth - 1, r.randint(1, 2), ind + 1)
        return s + f'{p}END_IF;\n'

    def stmt_case(self, depth, p, ind):
        r = self.rng
        s, used = f'{p}CASE {self.var("INT")} OF\n', set()
        for _ in range(r.randint(1, 3)):
            a = r.randint(0, 9)
            if a in used:
                continue
            used.add(a)
            label = str(a)
            if r.random() < 0.3 and not {a + 1, a + 2} & used:
                label = f'{a}..{a + 2}'
                used |= {a + 1, a + 2}
            s += f'{p}  {label}:\n' + self.stmts(depth - 1, 1, ind + 2)
        if r.random() < 0.5:
            s += f'{p}ELSE\n' + self.stmts(depth - 1, 1, ind + 1)
        return s + f'{p}END_CASE;\n'

    def loop_body(self, depth, ind, n):
        self.loops += 1
        body = self.stmts(depth - 1, n, ind + 1)
        self.loops -= 1
        return body

    def stmt_for(self, depth, p, ind):
        r = self.rng
        if self.idx in self.loop_vars:
            return self.stmt_assign(depth, p, ind)
        self.loop_vars.append(self.idx)
        body = self.loop_body(depth, ind, r.randint(1, 2))
        self.loop_vars.remove(self.idx)
        k = r.random()
        if k < 0.5:
            head = f'FOR {self.idx} := 1 TO {r.randint(2, 6)} DO'
        elif k < 0.75:
            head = f'FOR {self.idx} := 1 TO {r.randint(4, 9)} BY {r.randint(2, 3)} DO'
        else:
            head = f'FOR {self.idx} := {r.randint(4, 9)} TO 1 BY -{r.randint(1, 2)} DO'
        return f'{p}{head}\n{body}{p}END_FOR;\n'

    def counter(self):
        names = [v for v in self.of('INT', writable=True)
                 if v != self.idx and '.' not in v]
        return self.rng.choice(names) if names else None

    def stmt_while(self, depth, p, ind):
        c = self.counter()
        if c is None:
            return self.stmt_assign(depth, p, ind)
        self.loop_vars.append(c)
        body = self.loop_body(depth, ind, 1)
        self.loop_vars.remove(c)
        return (f'{p}WHILE {c} < {self.rng.randint(3, 20)} DO\n{p}  {c} := {c} + 1;\n'
                + body + f'{p}END_WHILE;\n')

    def stmt_repeat(self, depth, p, ind):
        c = self.counter()
        if c is None:
            return self.stmt_assign(depth, p, ind)
        self.loop_vars.append(c)
        body = self.loop_body(depth, ind, 1)
        self.loop_vars.remove(c)
        return (f'{p}REPEAT\n{p}  {c} := {c} + 2;\n' + body
                + f'{p}UNTIL {c} > {self.rng.randint(5, 30)}\n{p}END_REPEAT;\n')

    def jump(self, word, depth, p, ind):
        if not self.loops:
            # outside a loop the jump gets one of its own
            self.loops += 1
            self.loop_vars.append(self.idx)
            inner = self.jump(word, depth, p + '  ', ind + 1)
            self.loop_vars.remove(self.idx)
            self.loops -= 1
            return f'{p}FOR {self.idx} := 1 TO {self.rng.randint(2, 5)} DO\n{inner}{p}END_FOR;\n'
        return (f'{p}IF {self.expr("BOOL", 1)} THEN\n{p}  {word};\n{p}END_IF;\n'
                + self.stmts(0, 1, ind))

    def stmt_exit(self, depth, p, ind):
        return self.jump('EXIT', depth, p, ind)

    def stmt_continue(self, depth, p, ind):
        return self.jump('CONTINUE', depth, p, ind)

    def stmt_return(self, depth, p, ind):
        return f'{p}IF {self.expr("BOOL", 1)} THEN\n{p}  RETURN;\n{p}END_IF;\n'

    def stmt_call(self, depth, p, ind):
        call = self.call(1)
        ios = [v for v in self.of('INT', writable=True) if v != self.idx]
        if call is None or not ios:
            return self.stmt_assign(depth, p, ind)
        # a function with a value is no statement
        return f'{p}{self.rng.choice(ios)} := {call};\n'

    def stmt_fbcall(self, depth, p, ind):
        call, instance = self.instance
        targets = self.of('INT', writable=True)
        # in loops whose counters are all the INTs there is nothing to copy the
        # output to (seed 124): the call stays, without the copy
        if not targets:
            return f'{p}{call}(a := {self.expr("INT", 1)});\n'
        ty, t = 'INT', self.rng.choice(targets)
        return f'{p}{call}(a := {self.expr(ty, 1)});\n{p}{t} := {instance}.o;\n'

    def add_later(self, rng, parts):
        """The LATER constructs the block has, a statement or a run of them each,
        drawn from `rng` and put between the top-level statements `parts`: those
        drawn before stay as they were."""
        drawn, self.rng = self.rng, rng
        try:
            for feature in LATER:
                if self.has[feature]:
                    text = getattr(self, f'later_{feature}')()
                    parts.insert(rng.randint(0, len(parts)), text)
        finally:
            self.rng = drawn

    def late_var(self, name, ty, sec='tmp'):
        """A variable of the LATER constructs, declared after the others of `sec`."""
        self.late[name] = (ty, sec)
        if not ty.startswith('ARRAY'):
            self.vars[name] = (ty, sec)
        return name

    def writable(self, ty):
        """A variable of `ty` to write: one the block has, else a TEMP of its own."""
        name = f'tmp{ty.lower().replace("_", "")}late'
        return self.rng.choice(self.of(ty, writable=True) or [self.late_var(name, ty)])

    def operands(self, ty):
        """Two operands of `ty` that name no variable in common, as SCL folds a value
        compared with itself and drops a zero from a sum (`v + 0.0` against `v`),
        and that fold to no constant, whose conversion SCL folds as well."""
        names = lambda e: set(re.findall(r'[a-z]\w*', e))  # noqa: E731
        x = self.operand(ty, 1)
        if constant_operand(x):
            x = self.var(ty)
        for _ in range(10):
            y = self.operand(ty, 1)
            if not names(x) & names(y) and not constant_operand(y):
                return x, y
        # a REAL may be the block's only one
        others = [v for v in self.of(ty) if not names(x) & names(v)]
        return x, self.rng.choice(others or [self.late_var(f'tmp{ty.lower()}peer', ty)])

    def later_copyconv(self):
        """A conversion copying the bit string on both sides of a comparison, there and
        back beside an operand, or in a duration (oracle lift808 FC25120-FC25122,
        FC25134). The clocks are drawn twice as often: their checks are the code."""
        r = self.rng
        conv = r.choice(COPIES[:3] * 2 + COPIES[3:])
        x, y = self.operands(conv.source)
        k = r.random()
        if k < 0.4:
            ops = ['<', '>', '<=', '>=', '=', '<>'] if conv.target in CLOCKS else ['=', '<>']
            return f'  {self.writable("BOOL")} := {conv.to}({x}) {r.choice(ops)} {conv.to}({y});\n'
        if k < 0.7 or conv.target not in CLOCKS:
            t, op = self.writable(conv.source), r.choice(['+', '-'])
            return f'  {t} := {conv.back}({conv.to}({x})) {op} {f"({y})" if " " in y else y};\n'
        return f'  {self.span(conv, x, y)};\n'

    def span(self, conv, x, y):
        """A duration between two clock values, or a time of day moved by one."""
        r = self.rng
        op = r.choice(['+', '-'])
        if conv.target == 'TIME':
            e = f'DINT_TO_TIME({x}) {op} DINT_TO_TIME({y})'
            times = self.of('TIME', writable=True)
            if times:
                return f'{r.choice(times)} := {e}'
            return f'{self.writable("DINT")} := TIME_TO_DINT({e})'
        if conv.target == 'TIME_OF_DAY' and r.random() < 0.6:
            span = r.choice(self.of('TIME') + [f'DINT_TO_TIME({y})', r.choice(['T#1S', 'T#250MS'])])
            return f'{self.writable("TIME_OF_DAY")} := DINT_TO_TOD({x}) {op} {span}'
        # TOD - TOD and DATE - DATE are a TIME (S7-SCL V5.3, 11-10)
        return f'{self.writable("DINT")} := TIME_TO_DINT({conv.to}({x}) - {conv.to}({y}))'

    def later_heldcall(self):
        """A call's value beside an operand loaded before the call, which the code
        holds across it (oracle lift808 FC25135): the INT helper's, the DINT
        helper's, and with `copyconv` the latter's under DINT_TO_TIME."""
        r = self.rng
        k = r.random()
        ty, call = 'INT', self.call(0)
        if k >= 0.35 or call is None:
            ty, call = 'DINT', f'{self.dint_helper}(a := {self.expr("DINT", 1)})'
        if self.has['copyconv'] and k >= 0.7:
            held = self.operand('DINT', 1)
            e = f'DINT_TO_TIME({held}) {r.choice(["+", "-"])} DINT_TO_TIME({call})'
            times = self.of('TIME', writable=True)
            if times:
                return f'  {r.choice(times)} := {e};\n'
            return f'  {self.writable("DINT")} := TIME_TO_DINT({e});\n'
        op = r.choice(['+', '-', '*'])
        left = self.var(ty) if op == '*' else self.wrap(ty, 1)
        # a zero beside a call drops the call, which STEP 7 refuses ([`Block.expr`]);
        # an operand of literals is loaded as one constant, nothing held
        if constant_operand(left) or not re.search('[a-z]', left):
            left = self.var(ty)
        return f'  {self.writable(ty)} := {left} {op} {call};\n'

    def later_constcmp(self):
        """A run of statements sharing a typed constant: comparisons with it on either
        side and assignments of it, the constant kept in ACCU1 from one to the next
        (oracle lift808 FC25321, FC25316)."""
        r = self.rng
        ty = r.choice(['WORD', 'DWORD', 'INT', 'DINT'] + (['BYTE'] if self.of('BYTE') else []))
        c = r.choice(CONSTANTS[ty])
        ops = ['=', '<>'] if ty in ('WORD', 'DWORD', 'BYTE') else ['<', '>', '<=', '>=', '=', '<>']
        out, n, compared = '', r.randint(2, 4), False
        for k in range(n):
            if r.random() < 0.3 and (compared or k < n - 1):
                out += f'  {self.writable(ty)} := {c};\n'
                continue
            left, right = (c, self.typed(ty)) if r.random() < 0.5 else (self.typed(ty), c)
            out += f'  {self.writable("BOOL")} := {left} {r.choice(ops)} {right};\n'
            compared = True
        return out

    def typed(self, ty):
        """An operand of `ty` that is no literal: a variable, or one converted to it."""
        sources = {'WORD': [('INT', 'INT_TO_WORD'), ('DINT', 'DINT_TO_WORD'),
                            ('BYTE', 'BYTE_TO_WORD'), ('WORD', None)],
                   'DWORD': [('DINT', 'DINT_TO_DWORD'), ('BYTE', 'BYTE_TO_DWORD'),
                             ('WORD', 'WORD_TO_DWORD'), ('DWORD', None)],
                   'BYTE': [('WORD', 'WORD_TO_BYTE'), ('CHAR', 'CHAR_TO_BYTE'), ('BYTE', None)],
                   'INT': [('WORD', 'WORD_TO_INT'), ('DINT', 'DINT_TO_INT'), ('INT', None)],
                   'DINT': [('INT', 'INT_TO_DINT'), ('DWORD', 'DWORD_TO_DINT'), ('DINT', None)]}
        sty, fn = self.rng.choice([(s, f) for s, f in sources[ty] if self.of(s)])
        e = self.operand(sty, 0)
        return f'{fn}({e})' if fn else e

    def later_zeroelem(self):
        """An INT element times zero, of the instance's array in an FB (oracle lift808
        FB25127, FC25128, FC25129). By a variable index only without
        Scl_MonitorArrayLimits: with the check SCL fails inside on it now and then
        (Internal error in 'loadAKKU1'), in either order and not by its text (oracle
        ord1), so there the index is a literal."""
        r = self.rng
        if r.random() < 0.5:
            array = self.late_var('zarr', 'ARRAY[1..4] OF INT', 'stat' if self.has['fb'] else 'tmp')
        else:
            array = f'DB{self.db}.garr'
        index = str(r.randint(1, 4)) if self.has['limits'] else r.choice(
            [v for v in self.of('INT') if '[' not in v])
        element = f'{array}[{index}]'
        product = f'{element} * 0' if r.random() < 0.7 else f'0 * {element}'
        t = self.writable('INT')
        if r.random() < 0.6:
            return f'  {t} := {product};\n'
        return (f'  IF {self.expr("BOOL", 1)} THEN\n    {t} := {product};\n'
                f'  ELSE\n    {t} := 1;\n  END_IF;\n')

    def body(self):
        r = self.rng
        # each construct the block has once at least, the rest at random
        forced = [c for c in ('if', 'case', 'for', 'while', 'repeat', 'exit', 'continue',
                              'return', 'call', 'fbcall') if self.has[c]]
        # a TEMP STRUCT's and a global DB's members by an assignment to one
        forced += [scope for scope, feature in (('rec', 'struct'), ('db', 'db'))
                   if self.has[feature]]
        stmts = [None] * r.randint(2, 5) + forced
        r.shuffle(stmts)
        out = []
        for kind in stmts:
            if kind in ('rec', 'db'):
                name = r.choice([v for v, (_, s) in self.vars.items() if s == kind])
                out.append(f'  {name} := {self.expr(self.vars[name][0], 1)};\n')
            else:
                out.append(self.stmt(3, 1, kind))
        return out

    def source(self, name, later=None):
        """The block's text; `later` draws its LATER constructs, when it has them."""
        parts = self.body()
        if later is not None:
            self.add_later(later, parts)
        body = ''.join(parts)
        fb = self.has['fb']
        head = f'FUNCTION_BLOCK {name}\n' if fb else f'FUNCTION {name} : VOID\n'
        sections = {'in': 'VAR_INPUT', 'out': 'VAR_OUTPUT', 'stat': 'VAR', 'tmp': 'VAR_TEMP'}
        decl = ''
        for sec in ('in', 'out', 'stat', 'tmp'):
            lines = [f'  {v} : {t};\n' for v, (t, s) in self.vars.items()
                     if s == sec and v not in self.late]
            if sec == 'stat' and self.instance and self.has['fb']:
                lines.append(f'  inst : {self.fb_helper};\n')
            if sec == 'tmp':
                if self.arr:
                    lines.append(f'  {self.arr} : ARRAY[1..4] OF INT;\n')
                members = [(v.split('.')[1], t) for v, (t, s) in self.vars.items() if s == 'rec']
                if members:
                    lines.append('  rec : STRUCT\n' + ''.join(f'    {m} : {t};\n' for m, t in members)
                                 + '  END_STRUCT;\n')
            lines += [f'  {v} : {t};\n' for v, (t, s) in self.late.items() if s == sec]
            if lines:
                decl += sections[sec] + '\n' + ''.join(lines) + 'END_VAR\n'
        end = 'END_FUNCTION_BLOCK' if fb else 'END_FUNCTION'
        return f'{pragma(self.has)}\n{head}{decl}BEGIN\n{body}{end}\n'


def database(db):
    members = ''.join(f'  g{ty.lower()} : {ty};\n'
                      for ty in TYPES + [ty for tys in EXTRA.values() for ty in tys])
    # last: the members before keep their addresses ([`Block.later_zeroelem`])
    members += '  garr : ARRAY[1..4] OF INT;\n'
    return f'DATA_BLOCK DB{db}\nSTRUCT\n{members}END_STRUCT\nBEGIN\nEND_DATA_BLOCK\n'


def helper(fc):
    return (f'{pragma(dict.fromkeys(FEATURES, False) | {"opt": True})}\n'
            f'FUNCTION FC{fc} : INT\nVAR_INPUT\n  a : INT;\n  b : REAL;\nEND_VAR\n'
            f'VAR_OUTPUT\n  o : DINT;\nEND_VAR\nVAR_IN_OUT\n  io : INT;\nEND_VAR\nBEGIN\n'
            f'  o := INT_TO_DINT(a) + TRUNC(b);\n  io := io + a;\n  FC{fc} := a * 2;\nEND_FUNCTION\n')


def helper_dint(fc):
    """An FC with a DINT value, called inside arithmetic (oracle lift808 FC25104)."""
    return (f'{pragma(dict.fromkeys(FEATURES, False) | {"opt": True})}\n'
            f'FUNCTION FC{fc} : DINT\nVAR_INPUT\n  a : DINT;\nEND_VAR\nBEGIN\n'
            f'  FC{fc} := a + DINT#7;\nEND_FUNCTION\n')


def helper_fb(fb):
    """An FB with a static, called as a multi-instance or through its instance DB."""
    return (f'{pragma(dict.fromkeys(FEATURES, False) | {"opt": True})}\n'
            f'FUNCTION_BLOCK FB{fb}\nVAR_INPUT\n  a : INT;\nEND_VAR\nVAR_OUTPUT\n  o : INT;\nEND_VAR\n'
            f'VAR\n  total : INT;\nEND_VAR\nBEGIN\n  total := total + a;\n  o := total;\n'
            f'END_FUNCTION_BLOCK\n')


def instance(db, fb):
    return f'DATA_BLOCK DB{db} FB{fb}\nBEGIN\nEND_DATA_BLOCK\n'


def generate(seeds, count, first):
    """{file name: source} and per seed its cases: block, features."""
    db, fc, fb, idb, dfc = first, first + 1, first + 2, first + 3, first + 4
    # sources compile by file name: the DB and the helpers before their users
    files = {f'0_DB{db}.scl': database(db), f'1_FC{fc}.scl': helper(fc),
             f'2_FB{fb}.scl': helper_fb(fb), f'3_DB{idb}.scl': instance(idb, fb),
             f'4_FC{dfc}.scl': helper_dint(dfc)}
    runs = []
    for k, seed in enumerate(seeds):
        rows, uncovered = pairwise(random.Random(seed), count, random.Random(f'{seed}:later'))
        cases = []
        for i, features in enumerate(rows):
            name = f'{"FB" if features["fb"] else "FC"}{first + HELPERS + k * count + i}'
            rng = random.Random(f'{seed}:{i}')
            later = random.Random(f'{seed}:{i}:later')
            for _ in range(20):
                text = Block(rng, features, db, f'FC{fc}', (f'FB{fb}', f'DB{idb}'),
                             f'FC{dfc}').source(name, later)
                if all(len(line) <= MAX_LINE for line in text.splitlines()):
                    break
            else:
                continue
            files[f'a_{name}.scl'] = text
            cases.append({'block': name, 'features': features})
        runs.append({'seed': seed, 'uncovered_pairs': uncovered, 'cases': cases})
    return files, {'seeds': runs}


def write_run(run, seeds, count, first):
    if os.path.isdir(run) and any(f.endswith('.scl') for f in os.listdir(run)):
        sys.exit(f'{run} already holds sources')
    os.makedirs(run, exist_ok=True)
    files, meta = generate(seeds, count, first)
    for name, text in files.items():
        with open(os.path.join(run, name), 'w', encoding='latin-1', newline='\r\n') as f:
            f.write(text)
    with open(os.path.join(run, 'cases.json'), 'w') as f:
        json.dump(meta, f, indent=1)
    return meta


def compiled_blocks(log):
    """Blocks the oracle log says each source wrote: `a_FC12.scl ok blocks=1`."""
    found = {}
    for m in re.finditer(r'^\S*?_?((?:FB|FC)\d+)\.scl\b.*?blocks=(\d*)', log, re.M):
        found[m.group(1)] = int(m.group(2) or 0)
    return found


def gate_rows(text):
    """`FC12\trun\tequal` / `DIFF ...` / `unsupported\twhy` lines of recompile_gate.py."""
    rows = {}
    for line in text.splitlines():
        parts = line.split('\t')
        if len(parts) >= 3 and re.fullmatch(r'(FB|FC)\d+', parts[0]):
            status = parts[2].split(' ')[0].lower()
            rows[parts[0]] = (status, '\t'.join(parts[2:]))
    return rows


def suspects(cases, failed):
    """Feature values over-represented among the failed blocks: the share
    of failures among blocks with the value against the share overall."""
    if not failed or len(failed) == len(cases):
        return []
    base = len(failed) / len(cases)
    out = []
    for f in FEATURES:
        for value in (True, False):
            with_value = [c for c in cases if c['features'][f] == value]
            bad = [c for c in with_value if c['block'] in failed]
            if len(bad) >= 2 and len(bad) / len(with_value) >= 2 * base:
                out.append((len(bad) / len(with_value), f'{f}={"y" if value else "n"}',
                            len(bad), len(with_value)))
    return sorted(out, reverse=True)


def report(meta, compiled, gate, errors=None):
    """Per seed its head line and failures; the suspects over all seeds."""
    heads, lines, failed, every = [], [], set(), []
    for run in meta['seeds']:
        seed_failed, seed_equivalent = set(), set()
        seed_lines = failures(run['cases'], compiled, gate, seed_failed, seed_equivalent,
                              errors)
        cases = run['cases']
        ok = sum(1 for c in cases if compiled.get(c['block'], 0)
                 and c['block'] not in seed_failed | seed_equivalent)
        heads.append(f'seed {run["seed"]}: {len(cases)} blocks, {ok} recompiled equal, '
                     f'{len(seed_equivalent)} equivalent, {len(seed_failed)} failed, '
                     f'uncovered pairs {run["uncovered_pairs"]}')
        lines += seed_lines
        failed |= seed_failed
        every += cases
    tail = [f'suspect {name}: {bad} of {n} ({share:.0%})' for share, name, bad, n
            in suspects([c for c in every if compiled.get(c['block'], 0)], failed)]
    return '\n'.join(heads + lines + tail) + '\n'


def with_errors(block, errors):
    """`: E: ...` after a block's cause, when the log named one for its source.
    The match is the gate's (source_errors): a generated source is `a_FC12.scl`
    but the prefix is the writer's, not a shape to guess (a probe of another
    task's is `b_FC23641.scl`)."""
    mine = recompile_gate.source_errors(block, errors or {})
    return ': ' + '; '.join(mine) if mine else ''


def failures(cases, compiled, gate, failed, equivalent, errors=None):
    """Report lines of the cases STEP 7 or the round refused; `failed` gets the
    latter, `equivalent` those the round found equivalent (listed, not failed).
    A source STEP 7 dropped carries the SCL error that dropped it, when the run's
    log recorded one (scl_errors)."""
    lines = []
    for c in cases:
        b = c['block']
        on = ' '.join(f for f in FEATURES if c['features'][f])
        if compiled.get(b, 0) == 0:
            why = 'not compiled by STEP 7 (generator)'
            lines.append(f'{b}\t{why}{with_errors(b, errors)}\t{on}')
            continue
        status, detail = gate.get(b, ('missing', 'no gate row'))
        if status == 'equiv':
            equivalent.add(b)
            lines.append(f'{b}\t{detail}\t{on}')
        elif status != 'equal':
            failed.add(b)
            lines.append(f'{b}\t{detail}\t{on}')
    return lines


def run_all(binary, run, seeds, count, first):
    meta = write_run(run, seeds, count, first)
    sources = sorted(os.path.join(run, f) for f in os.listdir(run) if f.endswith('.scl'))
    # Only subblocks are compared and the log's `blocks=` read: no Generate Source (STEP 7 has
    # none for SCL blocks) and no unlinked copy, whose fetch from the VM was the step that failed.
    oracle = recompile_gate.oracle(run, sources, 3600, {'ORACLE_NO_UNL': '1', 'ORACLE_NO_GEN': '1'},
                            capture_output=True, text=True)
    log_path = os.path.join('oracle', run, 'gen', '_log.txt')
    if not os.path.exists(log_path):
        sys.exit(f'oracle.sh {run}: exit {oracle.returncode}, no log\n{oracle.stderr}')
    log = open(log_path, errors='replace').read()
    # A run the guest lost leaves no gate rows (fz1117s16_r: the agent reported the script ended
    # while it ran on): it is tried once more under another name, as a name is one run.
    for again in ('', '2'):
        gate = subprocess.run(['python3', '-I', os.path.join(os.path.dirname(__file__),
                                                             'recompile_gate.py'),
                               binary, f'{run}_r{again}', run], capture_output=True, text=True)
        if gate_rows(gate.stdout):
            break
    text = report(meta, compiled_blocks(log), gate_rows(gate.stdout),
                  recompile_gate.scl_errors(log_path))
    with open(os.path.join(run, 'fuzz-report.txt'), 'w') as f:
        f.write(text + '\n' + gate.stdout + gate.stderr + oracle.stderr)
    return text


def options(argv):
    opts = {'count': 40, 'first': 20000}
    rest = []
    i = 0
    while i < len(argv):
        key = argv[i][2:] if argv[i].startswith('--') else None
        if key in ('seed', 'count', 'first'):
            opts[key] = int(argv[i + 1])
            i += 2
        elif key == 'seeds':
            low, _, high = argv[i + 1].partition('-')
            opts['seeds'] = list(range(int(low), int(high or low) + 1))
            i += 2
        else:
            rest.append(argv[i])
            i += 1
    if 'seed' in opts:
        opts.setdefault('seeds', [opts.pop('seed')])
    if not opts.get('seeds'):
        sys.exit(__doc__)
    return opts, rest


def main():
    opts, rest = options(sys.argv[1:])
    if rest[:1] == ['gen'] and len(rest) == 2:
        meta = write_run(rest[1], opts['seeds'], opts['count'], opts['first'])
        for run in meta['seeds']:
            print(f'seed {run["seed"]}: {len(run["cases"])} blocks, '
                  f'uncovered pairs {run["uncovered_pairs"]}')
    elif rest[:1] == ['run'] and len(rest) == 3:
        sys.stdout.write(run_all(os.path.abspath(rest[1]), rest[2], opts['seeds'],
                                 opts['count'], opts['first']))
    else:
        sys.exit(__doc__)


if __name__ == '__main__':
    main()
