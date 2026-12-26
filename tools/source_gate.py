#!/usr/bin/env python3
"""Source gate: a lifted block equal to its own source needs no recompile in STEP 7.

  source_gate.py run BIN [--sets FILE | --root DIR --runs PATTERN...] [--work DIR] [--jobs N]
                         [--recompile LOG...] [--top N] [--examples N]
  source_gate.py check SOURCE.scl LIFTED.scl      verdict for two texts, with the first difference

The synthetic oracle runs have the SCL they were compiled from (RUN/*.scl beside oracle/RUN).
If the lifted text of a block is the same syntax tree as that source (same compiler options,
header, declarations and body), STEP 7 compiles it to the same bytes with the same options and
declarations, so only the blocks that differ need the VM (tools/recompile_gate.py).

Each lifted FC/FB gets one verdict: same, differs (first difference: path in the tree and both
fragments), unparsed (one side is outside the parser's subset; the reason), unsupported (the
lifter refused), nosource (no SCL source of that block name in the run, or two different ones).

Only what cannot change the code is normalized: whitespace, comments, the case of keywords and
of names used in the body (declared names keep their case), parentheses (the tree has the
precedence), '&' for AND, the spelling of one literal (16#10 and 16 for an INT, 1.0 and 1.0E0
for a REAL, T#1m and T#60s, the hex case of W#16#..). Typed literals stay typed (DINT#3 is not
3, L# and B#16# are not numbers), as does everything else doubtful: a false same is worse
than a differs. The tool never compiles anything.

--recompile LOG...: the rows of recompile_gate's logs (BLOCK RUN equal|EQUIV|DIFF|unsupported)
are crossed with the verdicts; a same on a DIFF or EQUIV block is a normalization that is too
loose (exit 1).

Sets: the [[oracle_root]] entries of ~/.config/sclbench/lift.toml (as tools/lift_gate.py reads
them), or the runs of --root matching --runs. A run's sources are <root>/../<run>/.
"""
import argparse, collections, concurrent.futures as cf, fnmatch, json, os, re, shutil, subprocess, sys, tomllib
from decimal import Decimal, InvalidOperation

DEFAULT_SETS = os.path.expanduser('~/.config/sclbench/lift.toml')
DEFAULT_OPTIONS = {'scl_optimizeobjectcode': 'y', 'scl_setokflag': 'n',
                   'scl_monitorarraylimits': 'n', 'scl_createdebuginfo': 'n'}
BLOCK_KINDS = {'function': 'FC', 'function_block': 'FB'}
SKIPPED = {'data_block': 'end_data_block', 'type': 'end_type', 'organization_block': 'end_organization_block'}


class ParseError(Exception):
    pass


# ---------------------------------------------------------------- lexer

TOKEN = re.compile(r"""
    (?P<ws>\s+)
  | (?P<lcomment>//[^\n]*)
  | (?P<pragma>\{.*?\})
  | (?P<str>'(?:[^'$]|\$.|'')*')
  | (?P<qid>"[^"\n]*")
  | (?P<radix>\d+\#[0-9A-Fa-f_]+)
  | (?P<typed>[A-Za-z_][A-Za-z_0-9]*\#(?:[A-Za-z]\#)?[-+]?[0-9A-Za-z_.:\#]*(?:-[0-9][0-9:._-]*)*)
  | (?P<real>\d[\d_]*\.\d[\d_]*(?:[eE][-+]?\d+)?|\d[\d_]*[eE][-+]?\d+)
  | (?P<int>\d[\d_]*)
  | (?P<abs>%[A-Za-z]+[0-9.]+)
  | (?P<id>[^\W\d]\w*)
  | (?P<op>:=|=>|<=|>=|<>|\*\*|\.\.|[-+*/=<>()\[\]{},;:.^&#])
""", re.X | re.S)


def scan_block_comment(text, start):
    """End offset of a nested S7-SCL `(* ... *)` comment starting at `start`."""
    depth = 0
    at = start
    n = len(text)
    while at < n:
        two = text[at:at + 2]
        if two == '(*':
            # the opening `*` may begin the closing `*)`, an inner one's not:
            # `(*)` is a whole comment, inside one it opens a level (lq46a)
            depth += 1
            at += 1 if depth == 1 else 2
        elif two == '*)':
            depth -= 1
            at += 2
            if depth == 0:
                return at
        elif two == '//':
            nl = text.find('\n', at + 2)
            at = n if nl == -1 else nl
        else:
            at += 1
    return n


def lex(text):
    """Tokens (kind, value, line); comments and blanks are dropped, pragmas kept."""
    out, pos, line = [], 0, 1
    while pos < len(text):
        if text[pos:pos + 2] == '(*':
            end = scan_block_comment(text, pos)
            line += text[pos:end].count('\n')
            pos = end
            continue
        m = TOKEN.match(text, pos)
        if not m:
            raise ParseError(f'line {line}: cannot read {text[pos:pos + 20]!r}')
        kind, value = m.lastgroup, m.group()
        if kind not in ('ws', 'lcomment'):
            out.append((kind, value, line))
        line += value.count('\n')
        pos = m.end()
    return out


# ---------------------------------------------------------------- literals

def number(text):
    text = text.replace('_', '')
    try:
        return int(text, 10)
    except ValueError:
        return None


def real_value(text):
    try:
        v = Decimal(text.replace('_', ''))
    except InvalidOperation:
        return None
    return format(v.normalize(), 'f') if v else '0'


TIME_UNITS = {'d': 86400000, 'h': 3600000, 'm': 60000, 's': 1000, 'ms': 1}


def time_ms(body):
    """T#1d2h30m_5s100ms as milliseconds, or None when it is not that shape."""
    m = re.fullmatch(r'(-?)((?:\d+(?:d|h|ms|m|s)_?)+)', body.lower())
    if not m:
        return None
    units = re.findall(r'(\d+)(d|h|ms|m|s)', m.group(2))
    seen = [u for _, u in units]
    if len(set(seen)) != len(seen):
        return None
    total = sum(int(n) * TIME_UNITS[u] for n, u in units)
    return -total if m.group(1) else total


def typed_literal(text):
    """A typed literal as a node. A prefix with a value rule is normalized
    (W#16#00F0 is W#16#f0, T#1m is T#60s); every other spelling is kept apart."""
    prefix, _, body = text.partition('#')
    prefix = prefix.lower()
    if prefix == 't':
        ms = time_ms(body)
        if ms is not None:
            return ('lit', 't', str(ms))
    if prefix in ('b', 'w', 'dw'):
        m = re.fullmatch(r'(16|8|2)#([0-9A-Fa-f_]+)', body)
        if m:
            try:
                return ('lit', prefix, str(int(m.group(2).replace('_', ''), int(m.group(1)))))
            except ValueError:
                pass
    return ('lit', prefix, body.lower())


# ---------------------------------------------------------------- parser

# Named rules that are NOT normalizations: the compiler's behaviour they rely on is evidence
# from the recompile logs (many equal blocks, no DIFF), not a proof. Off unless --assume names
# them; --recompile then shows whether any of them turns a DIFF or EQUIV block into a same.
ASSUME = set()
ASSUMPTIONS = {
    'dint-lit': 'DINT#n is the plain integer n',
    'bit-lit': 'W#16#n, DW#16#n and B#16#n are the plain integer n',
}


def assumed(node):
    if node[0] == 'lit' and node[1] == 'dint' and 'dint-lit' in ASSUME:
        return ('int', int(node[2])) if re.fullmatch(r'-?\d+', node[2]) else node
    if node[0] == 'lit' and node[1] in ('w', 'dw', 'b') and 'bit-lit' in ASSUME:
        return ('int', int(node[2]))
    return node

UNARY = {'-': 'neg', '+': 'pos', 'not': 'not'}
BINARY = [  # loosest first
    {'or': 'or'}, {'xor': 'xor'}, {'and': 'and', '&': 'and'}, {'=': '=', '<>': '<>'},
    {'<': '<', '>': '>', '<=': '<=', '>=': '>='}, {'+': '+', '-': '-'},
    # DIV takes integer operands only and compiles the same as / on INT/DINT
    # (oracle lmod1204 FC38030/38032/38062/38064 vs fz1117a FB20033/FB20005, cdur1125a FB31023/FB31004).
    {'*': '*', '/': '/', 'div': '/', 'mod': 'mod'},
]
SECTIONS = {'var_input', 'var_output', 'var_in_out', 'var', 'var_temp', 'const', 'label'}
END_OF_LIST = {'end_if', 'else', 'elsif', 'until', 'end_case', 'end_for', 'end_while', 'end_repeat',
               'end_function', 'end_function_block'}
HEADER_ATTRS = {'title', 'version', 'author', 'name', 'family'}


def fold_bin(op, left, right):
    """Constant-fold integer literal arithmetic and x / 1 -> x (oracle lmod1204 FC38026, lmod1204b FC38315/FC38333; VM round lmd1204a)."""
    if op == '/' and right == ('int', 1):
        return left
    if left[0] == 'int' and right[0] == 'int':
        a, b = left[1], right[1]
        if op == '+':
            return ('int', a + b)
        if op == '-':
            return ('int', a - b)
        if op == '*':
            return ('int', a * b)
        if op == '/' and b != 0:
            return ('int', int(a / b))
        if op == 'mod' and b != 0:
            return ('int', a - int(a / b) * b)
    return ('bin', op, left, right)


class Parser:
    def __init__(self, tokens):
        self.t, self.i, self.labels = tokens, 0, set()

    # -- token helpers
    def peek(self, k=0):
        j = self.i + k
        return self.t[j] if j < len(self.t) else ('eof', '', self.t[-1][2] if self.t else 0)

    def word(self, k=0):
        kind, value, _ = self.peek(k)
        return value.lower() if kind in ('id', 'op') else ''

    def fail(self, msg):
        kind, value, line = self.peek()
        raise ParseError(f'line {line}: {msg} at {value[:30]!r}')

    def take(self):
        tok = self.peek()
        if tok[0] == 'eof':
            self.fail('unexpected end')
        self.i += 1
        return tok

    def accept(self, *words):
        if self.word() in words:
            return self.take()[1].lower()
        return None

    def expect(self, *words):
        got = self.accept(*words)
        if got is None:
            self.fail(f'expected {"/".join(words)}')
        return got

    # -- source: blocks
    def source(self):
        """Yield (name, kind, options or None, node or ParseError) for every FC and FB."""
        options = None
        while self.peek()[0] != 'eof':
            kind, value, _ = self.peek()
            if kind == 'pragma':
                options = pragma_options(value)
                self.i += 1
                continue
            w = self.word()
            if w == 'type' and self.udt_ahead():
                yield self.udt()
                options = None
            elif w in SKIPPED:
                self.skip_to(SKIPPED[w])
                options = None
            elif w in BLOCK_KINDS:
                yield self.block(options)
                options = None
            else:
                self.fail('expected a block')

    def udt_ahead(self):
        return self.peek(1)[0] in ('id', 'qid') and self.word(2) == 'struct'

    def udt(self):
        """TYPE name STRUCT .. END_STRUCT END_TYPE: the definition a declared type of that name
        stands for. A definition the parser cannot read is skipped, as every TYPE was."""
        start = self.i
        self.take()
        name = self.take()
        header = {'kind': 'UDT', 'name': 'type ' + name[1].lower(), 'options': None}
        try:
            header['tree'] = self.type_()
            self.accept(';')
            self.expect('end_type')
        except ParseError:
            self.i = start + 1
            self.skip_to('end_type')
            header['error'] = 'type definition not read'
        return header

    def skip_to(self, end):
        while self.peek()[0] != 'eof':
            if self.word() == end:
                self.i += 1
                return
            self.i += 1
        self.fail(f'no {end}')

    def block(self, options):
        keyword = self.take()[1].lower()
        name = self.take()
        header = {'kind': BLOCK_KINDS[keyword], 'name': name[1], 'options': options}
        try:
            return self.block_rest(keyword, name, header, options)
        except ParseError as e:
            self.skip_to_end(keyword)
            header['error'] = str(e)
            return header

    def skip_to_end(self, keyword):
        end = 'end_' + keyword
        while self.peek()[0] != 'eof' and self.word() != end:
            self.i += 1
        self.accept(end)

    def block_rest(self, keyword, name, header, options):
        ret = None
        if keyword == 'function':
            self.expect(':')
            ret = self.type_()
        attrs = []
        while True:
            w = self.word()
            if w in HEADER_ATTRS and self.word(1) in ('=', ':'):
                line = self.peek()[2]
                self.i += 2
                raw = []
                while self.peek()[0] != 'eof' and self.peek()[2] == line:
                    raw.append(self.take()[1])
                attrs.append((w, ' '.join(raw).lower()))
            elif w == 'know_how_protect':
                self.i += 1
                attrs.append(('know_how_protect',))
            elif self.peek()[0] == 'pragma':
                attrs.append(('attr', normalize_pragma(self.take()[1])))
            else:
                break
        sections = []  # compared by kind, not by position: STEP 7 orders the interface itself
        while self.word() in SECTIONS:
            sections.append(self.section())
        self.accept('begin')  # optional: a source without it compiles (lift274, lift276)
        body = self.statements()
        self.expect('end_' + keyword)
        body = ('body', *body)
        # STEP 7 merges multiple sections of the same kind (e.g. two VAR_INPUT blocks) into one (oracle lstf1204 FC36700).
        merged = {}
        for sec in sections:
            merged[sec[0]] = (*merged[sec[0]], *sec[2:]) if sec[0] in merged else sec
        header['tree'] = ('block', BLOCK_KINDS[keyword], declared(name), ret and ('ret', ret),
                          ('attrs', *attrs), ('decls', *sorted(merged.values(), key=lambda sec: sec[0])), body,
                          ('opts', *block_options(options, body)))  # last: a body that differs says more
        return header

    # -- declarations
    def section(self):
        kind = self.take()[1].lower()
        mods = []
        while self.word() in ('retain', 'non_retain', 'constant'):
            mods.append(self.take()[1].lower())
        if kind == 'const':
            entries = []
            while self.word() != 'end_const':
                name = self.ident_name()
                self.expect(':=')
                entries.append(('const', declared(name), self.expression()))
                self.expect(';')
            self.expect('end_const')
            return ('const', *entries)
        if kind == 'label':
            names = []
            while self.word() != 'end_label':
                while True:
                    name = self.ident_name()
                    names.append(declared(name))
                    self.labels.add(name[1].lower())
                    if not self.accept(','):
                        break
                self.expect(';')
            self.expect('end_label')
            return ('label', *names)
        entries = self.entries('end_var')
        self.expect('end_var')
        return (kind, tuple(mods), *entries)

    def ident_name(self):
        tok = self.take()
        if tok[0] not in ('id', 'qid'):
            self.i -= 1
            self.fail('expected a name')
        return tok

    def entries(self, end):
        out = []
        while self.word() != end:
            names = []
            while True:
                names.append(declared(self.ident_name()))
                attr = ()
                if self.peek()[0] == 'pragma':
                    attr = ('attr', normalize_pragma(self.take()[1]))
                    names[-1] = (*names[-1], attr)
                if not self.accept(','):
                    break
            at = None
            if self.accept('at'):
                at = ('at', self.path())
            self.expect(':')
            ty = self.type_()
            init = None
            if self.accept(':='):
                init = ('init', self.initial())
            self.expect(';')
            out.append(('entry', ('names', *names), at, ty, init))
        return out

    def type_(self):
        w = self.word()
        if w == 'struct':
            self.take()
            members = self.entries('end_struct')
            self.expect('end_struct')
            return ('struct', *members)
        if w == 'array':
            self.take()
            self.expect('[')
            dims = []
            while True:
                lo = self.expression()
                self.expect('..')
                dims.append(('dim', lo, self.expression()))
                if not self.accept(','):
                    break
            self.expect(']')
            self.expect('of')
            return ('array', ('dims', *dims), self.type_())
        if w == 'string' and self.word(1) == '[':
            self.i += 2
            n = self.expression()
            self.expect(']')
            return ('string', n)
        tok = self.take()
        if tok[0] == 'id':
            return ('type', tok[1].lower())
        if tok[0] == 'qid':
            return ('utype', tok[1])
        self.i -= 1
        self.fail('expected a type')

    def initial(self):
        """An initial value: an expression, a list in brackets, or a bare list 'a, b, 3(c)'."""
        bracket = self.accept('[')
        items = []
        while True:
            value = self.expression()
            if self.accept('('):
                value = ('rep', value, self.initial())
                self.expect(')')
            items.append(value)
            if not self.accept(','):
                break
        if bracket:
            self.expect(']')
            return ('blist', *items)
        return items[0] if len(items) == 1 and items[0][0] != 'rep' else ('list', *items)

    # -- statements
    def statements(self, in_case=False):
        out = []
        while True:
            w = self.word()
            if self.peek()[0] == 'eof' or w in END_OF_LIST:
                return out
            if in_case and self.selector_ahead():
                return out
            out.append(self.statement())

    def statement(self):
        w = self.word()
        kind = self.peek()[0]
        if w == 'if':
            return self.if_()
        if w == 'case':
            return self.case()
        if w == 'for':
            return self.for_()
        if w == 'while':
            self.take()
            cond = self.expression()
            self.expect('do')
            body = self.statements()
            self.expect('end_while', ';') if False else self.expect('end_while')
            self.expect(';')
            return ('while', cond, ('seq', *body))
        if w == 'repeat':
            self.take()
            body = self.statements()
            self.expect('until')
            cond = self.expression()
            self.expect('end_repeat')
            self.expect(';')
            return ('repeat', ('seq', *body), cond)
        if w in ('exit', 'continue', 'return'):
            self.take()
            self.expect(';')
            return (w,)
        if w == 'goto':
            self.take()
            name = self.ident_name()
            self.expect(';')
            return ('goto', name[1].lower())
        if w == ';':
            self.take()
            return ('empty',)
        if kind == 'id' and self.word(1) == ':' and w in self.labels:
            self.i += 2
            return ('label', w)
        return self.assignment_or_call()

    def assignment_or_call(self):
        target = self.path(allow_call=True)
        if target[0] == 'call':
            self.expect(';')
            return ('callstmt', target[1], target[2])
        self.expect(':=')
        value = self.expression()
        self.expect(';')
        return ('assign', target, value)

    def if_(self):
        self.expect('if')
        branches = []
        cond = self.expression()
        self.expect('then')
        branches.append(('branch', cond, ('seq', *self.statements())))
        while self.accept('elsif'):
            cond = self.expression()
            self.expect('then')
            branches.append(('branch', cond, ('seq', *self.statements())))
        other = None
        if self.accept('else'):
            other = ('else', ('seq', *self.statements()))
        self.expect('end_if')
        self.expect(';')
        return ('if', ('branches', *branches), other)

    def for_(self):
        self.expect('for')
        var = self.path()
        self.expect(':=')
        start = self.expression()
        self.expect('to')
        stop = self.expression()
        step = self.expression() if self.accept('by') else None
        self.expect('do')
        body = self.statements()
        self.expect('end_for')
        self.expect(';')
        return ('for', var, start, stop, step, ('seq', *body))

    def selector_ahead(self):
        """Whether a CASE selector list ('1, 3..5:') starts here; a user label is not one."""
        if self.word() in self.labels and self.word(1) == ':':
            return False
        j, depth = 0, 0
        while True:
            kind, value, _ = self.peek(j)
            if kind == 'eof' or value in (';', ':=') or (kind == 'id' and value.lower() in
                                                           ('if', 'for', 'while', 'repeat', 'case', 'goto')):
                return False
            if value == '(':
                depth += 1
            elif value == ')':
                depth -= 1
            elif value == ':' and depth == 0:
                return j > 0
            j += 1

    def case(self):
        self.expect('case')
        selector = self.expression()
        self.expect('of')
        branches, other = [], None
        while self.word() not in ('end_case', 'else'):
            labels = []
            while True:
                lo = self.expression()
                labels.append(('range', lo, self.expression()) if self.accept('..') else ('value', lo))
                if not self.accept(','):
                    break
            self.expect(':')
            branches.append(('branch', ('labels', *labels), ('seq', *self.statements(in_case=True))))
        if self.accept('else'):
            other = ('else', ('seq', *self.statements()))
        self.expect('end_case')
        self.expect(';')
        return ('case', selector, ('branches', *branches), other)

    # -- expressions
    def expression(self, level=0):
        if level == len(BINARY):
            return self.unary()
        left = self.expression(level + 1)
        while self.word() in BINARY[level] and self.peek()[0] in ('id', 'op'):
            op = BINARY[level][self.take()[1].lower()]
            left = fold_bin(op, left, self.expression(level + 1))
        return left

    def unary(self):
        w = self.word()
        if w in UNARY and self.peek()[0] in ('id', 'op'):
            self.take()
            operand = self.unary()
            if UNARY[w] == 'neg' and operand[0] == 'int':
                return ('int', -operand[1])
            if UNARY[w] == 'pos' and operand[0] == 'int':
                return operand
            return ('un', UNARY[w], operand)
        left = self.primary()
        while self.word() == '**':
            self.take()
            left = ('bin', '**', left, self.unary())
        return left

    def primary(self):
        kind, value, _ = self.peek()
        if kind == 'op' and value == '(':
            self.take()
            inner = self.expression()
            self.expect(')')
            return inner  # the tree carries the precedence
        if kind == 'int':
            self.take()
            return ('int', number(value))
        if kind == 'radix':
            self.take()
            base, _, digits = value.partition('#')
            try:
                return ('int', int(digits.replace('_', ''), int(base)))
            except ValueError:
                self.i -= 1
                self.fail('bad number')
        if kind == 'real':
            self.take()
            return ('real', real_value(value))
        if kind == 'str':
            self.take()
            return ('str', value)
        if kind == 'typed':
            self.take()
            return assumed(typed_literal(value))
        if kind == 'id' and value.lower() in ('true', 'false'):
            self.take()
            return ('bool', value.lower())
        return self.path(allow_call=True)

    def path(self, allow_call=False):
        kind, value, _ = self.peek()
        if kind == 'op' and value == '#':
            self.take()
            base = ('loc', self.ident_name()[1].lower())
        elif kind == 'id':
            self.take()
            base = ('id', value.lower())
        elif kind == 'qid':
            self.take()
            base = ('qid', value)
        elif kind == 'abs':
            self.take()
            base = ('abs', value.lower())
        else:
            self.fail('expected an operand')
        steps = []
        while True:
            if allow_call and self.word() == '(':
                base, steps = ('call', ('path', base, *steps), self.arguments()), []
            elif self.word() == '.':
                self.take()
                tok = self.take()
                if tok[0] == 'id':
                    steps.append(('.', ('id', tok[1].lower())))
                elif tok[0] == 'qid':
                    steps.append(('.', ('qid', tok[1])))
                elif tok[0] in ('int', 'real'):
                    steps.append(('.', ('num', tok[1])))
                else:
                    self.i -= 1
                    self.fail('bad member')
            elif self.word() == '[':
                self.take()
                idx = [self.expression()]
                while self.accept(','):
                    idx.append(self.expression())
                self.expect(']')
                steps.append(('idx', ('seq', *idx)))
            elif self.word() == '^':
                self.take()
                steps.append(('deref',))
            else:
                break
        if not steps:
            return base if base[0] == 'call' else ('path', base)
        return ('path', base, *steps)

    def arguments(self):
        self.expect('(')
        args = []
        while self.word() != ')':
            name = None
            if self.peek()[0] == 'id' and self.word(1) in (':=', '=>'):
                name = (self.take()[1].lower(), self.take()[1])
            args.append(('arg', name, self.expression()))
            if not self.accept(','):
                break
        self.expect(')')
        return ('seq', *args)


def declared(tok):
    """A declared name: SCL names are not case-sensitive, but the interface keeps the case."""
    return ('name', tok[1]) if tok[0] == 'id' else ('qname', tok[1])


def pragma_options(text):
    return {k.lower(): v.lower() for k, v in re.findall(r"(\w+)\s*:=\s*'(\w+)'", text)}


def normalize_pragma(text):
    return re.sub(r'\s+', ' ', text.strip()).lower()


def effective_options(options):
    """A block's compiler options: its pragma over the gate's defaults (as recompile_gate)."""
    return {**DEFAULT_OPTIONS, **(options or {})}


def has_index(node):
    """Whether a tree indexes anything: Scl_MonitorArrayLimits only adds code at an index."""
    if not isinstance(node, tuple):
        return False
    return node[:1] == ('idx',) or any(has_index(c) for c in node)


def block_options(options, body):
    """The options the tree compares. Scl_MonitorArrayLimits checks array indices, so a block
    with no index at all compiles the same with either value (a source of FB20004 of
    fz1124s1471 has it 'y' and no array; its lift prints no such option and STEP 7 agrees)."""
    chosen = effective_options(options)
    if not has_index(body):
        chosen['scl_monitorarraylimits'] = '-'
    return sorted(chosen.items())


def parse_source(text):
    """{block name: ('ok', tree) | ('error', reason)}; a name seen twice with different trees maps to
    ('ambiguous', ...) so a source is never picked by order."""
    found = {}
    try:
        blocks = list(Parser(lex(text)).source())
    except ParseError as e:
        return {None: ('error', str(e))}
    for b in blocks:
        entry = ('error', b['error']) if 'error' in b else ('ok', b['tree'])
        name = b['name'].lower()
        if name in found and found[name] != entry:
            entry = ('ambiguous', 'two different sources of one block')
        found[name] = entry
    return found


# ---------------------------------------------------------------- comparison

def show(n):
    """A node as text, for the report only."""
    if not isinstance(n, tuple):
        return str(n)
    if not n:
        return '()'
    tag = n[0]
    if tag == 'int':
        return str(n[1])
    if tag == 'real':
        return n[1] + 'r'
    if tag == 'lit':
        return f'{n[1].upper()}#{n[2]}'
    if tag in ('str', 'bool', 'id', 'qid', 'loc', 'abs', 'name', 'qname', 'num'):
        return ('#' if tag == 'loc' else '') + str(n[1])
    if tag == 'bin':
        return f'({show(n[2])} {n[1]} {show(n[3])})'
    if tag == 'un':
        return f'({n[1]} {show(n[2])})'
    if tag == 'path':
        return show(n[1]) + ''.join(('.' + show(s[1])) if s[0] == '.' else
                                    ('[' + ', '.join(show(x) for x in s[1][1:]) + ']') if s[0] == 'idx' else '^'
                                    for s in n[2:])
    if tag == 'call':
        return f'{show(n[1])}{show(n[2])}'
    if tag == 'seq':
        return '(' + ', '.join(show(x) for x in n[1:]) + ')'
    if tag == 'arg':
        return (f'{n[1][0]} {n[1][1]} ' if n[1] else '') + show(n[2])
    if tag == 'assign':
        return f'{show(n[1])} := {show(n[2])}'
    if tag == 'callstmt':
        return f'{show(n[1])}{show(n[2])}'
    return '(' + ' '.join(show(x) if x is not None else '-' for x in n) + ')'


LISTS = ('seq', 'body', 'decls', 'attrs', 'opts', 'branches', 'labels')


def first_difference(a, b, path=()):
    """(path, a node, b node) of the first place the trees differ, or None. Children are
    compared in order, so a list of statements descends to the statement; a node whose
    tag or children are of a different kind is reported whole."""
    if a == b:
        return None
    if not (isinstance(a, tuple) and isinstance(b, tuple) and a and b and a[0] == b[0]
            and isinstance(a[0], str)):
        return path, a, b
    for i, (x, y) in enumerate(zip(a[1:], b[1:])):
        if x != y:
            here = path + ((f'{a[0]}[{i}]',) if a[0] in LISTS else (a[0],))
            if not (isinstance(x, tuple) and isinstance(y, tuple)):
                return here, a, b
            return first_difference(x, y, here)
    return path, a, b  # one is a prefix of the other


def kind_of(n):
    """What a node is, for grouping differences: tag, with the type of a literal, the
    name of an identifier or the value of an option."""
    if not isinstance(n, tuple) or not n:
        return '?'
    if n[0] == 'lit':
        return 'lit:' + n[1]
    if n[0] == 'id':
        return 'id:' + n[1]
    if n[0].startswith('scl_') and len(n) == 2:
        return f'{n[0]}={n[1]}'
    return n[0]


def diff_class(d):
    """Source kind and lifted kind of a difference: the same pair is one cause."""
    path, a, b = d
    where = re.sub(r'\[\d+\]', '', path[-1]) if path else ''
    return f'{kind_of(a)}  =>  {kind_of(b)}' if a[0] != b[0] or a[0] in ('lit', 'id') or a[0].startswith('scl_') \
        else f'{where}: {a[0]} differs'


def compare_texts(source_text, lifted_text):
    """('same'|'differs'|'unparsed', detail) for the one block of each text."""
    s = parse_source(source_text)
    l = parse_source(lifted_text)
    return verdict(s, l, next((k for k in l if k), None))


def rename_labels(tree):
    """TREE with its user labels named by order of first appearance, at the LABEL declaration, the
    label itself and each GOTO: the compiler numbers a label of the source again (`retry` is A000
    in the block), so the lifter's name for it is not the source's; the jumps decide what a
    label is (oracle lgoto1204 FC33016: source `retry`, lifted `A000`, recompiled equal, round
    lgt1204a)."""
    order = {}

    def seen(name):
        order.setdefault(name, 'label%d' % len(order))

    def walk(node, apply):
        if not isinstance(node, tuple):
            return node
        if node and node[0] == 'label' and len(node) >= 1:
            names = []
            for item in node[1:]:
                if isinstance(item, tuple) and len(item) == 2 and item[0] == 'name':
                    names.append(item)
                elif isinstance(item, str):
                    names.append(item)
            for item in names:
                name = item[1] if isinstance(item, tuple) else item
                seen(name.lower())
            if apply:
                return ('label', *[(('name', order[i[1].lower()]) if isinstance(i, tuple) and i[0] == 'name'
                                    else order.get(i.lower(), i)) if isinstance(i, (tuple, str)) else i
                                   for i in node[1:]])
            return node
        if node and node[0] == 'goto' and len(node) == 2 and isinstance(node[1], str):
            seen(node[1])
            return ('goto', order[node[1]]) if apply else node
        return tuple(walk(child, apply) for child in node)

    walk(tree, False)
    return walk(tree, True)


def in_out_strings(tree, block_kind=None):
    """TREE with the capacity of each plain STRING entry of a VAR_IN_OUT section (and VAR_INPUT /
    VAR_OUTPUT of an FC, which passes STRING parameters by POINTER) written 254. The block does not
    hold those capacities (oracle lstr1204 FB26057/FB26071/FB26081, lat1204 FC35401; VM rounds
    lsr1204a, lav1204b). FB VAR_INPUT, VAR_OUTPUT, VAR and STRUCT members keep their capacity."""
    if not isinstance(tree, tuple):
        return tree
    if tree and tree[0] == 'block' and len(tree) > 1:
        block_kind = tree[1]
    if tree and (tree[0] == 'var_in_out' or (block_kind == 'FC' and tree[0] in ('var_input', 'var_output'))):
        def entry(e):
            if isinstance(e, tuple) and len(e) == 5 and e[0] == 'entry' \
                    and isinstance(e[3], tuple) and e[3][:1] == ('string',):
                return (*e[:3], ('string', ('int', 254)), e[4])
            return e
        return tuple(entry(e) for e in tree)
    return tuple(in_out_strings(child, block_kind) for child in tree)


def expand_udts(tree, sources, depth=0):
    """TREE with each declared type UDTn written out as the STRUCT its definition has, when the
    run's sources define it (a TYPE block of the same name, read once and not ambiguous); one
    they lack stays a type, so the gate keeps `differs`. The lifter writes a UDT out as its
    members, and STEP 7 compiles both spellings to the same bytes: oracle lsx1204b recompiled
    FC36225, FC36226, FC36227, FC36228, FC36229, FC36232, FC36237 and FC36925 (UDT36016 inside
    ARRAY OF STRUCT temporaries and statics, the lifted form expanded) equal to the originals."""
    if not isinstance(tree, tuple) or depth > 16:
        return tree
    if tree and tree[0] in ('type', 'utype') and len(tree) == 2:
        defined = sources.get('type ' + str(tree[1]).lower())
        if defined and defined[0] == 'ok':
            return expand_udts(defined[1], sources, depth + 1)
        return tree
    return tuple(expand_udts(child, sources, depth) for child in tree)


def verdict(sources, lifted, name):
    """The verdict of block NAME: its lifted entry against the run's source entries."""
    got = lifted.get(name)
    if got is None or got[0] != 'ok':
        return 'unparsed', 'lifted: ' + (got[1] if got else lifted.get(None, ('', 'not found'))[1])
    want = sources.get(name)
    if want is None:
        return 'nosource', 'no SCL source of this block'
    if want[0] != 'ok':
        return 'unparsed', 'source: ' + want[1]
    d = first_difference(rename_labels(in_out_strings(expand_udts(want[1], sources))),
                         rename_labels(in_out_strings(expand_udts(got[1], sources))))
    if d is None:
        return 'same', ''
    path, a, b = d
    return 'differs', json.dumps({'path': '/'.join(path), 'source': show(a)[:140], 'lifted': show(b)[:140],
                                  'class': diff_class(d)})


# ---------------------------------------------------------------- sets and run

def read_text(path, encoding):
    with open(path, 'rb') as f:
        data = f.read()
    return data.decode(encoding, errors='replace')


def expand_runs(sets_file, root, patterns):
    """[(run name, oracle run dir, source dir)]"""
    entries = []
    if root:
        entries.append((root, patterns or ['*']))
    else:
        with open(sets_file, 'rb') as f:
            cfg = tomllib.load(f)
        entries = [(r['root'], r.get('include', ['*'])) for r in cfg.get('oracle_root', [])]
    runs = []
    for r, include in entries:
        if not os.path.isdir(r):
            sys.exit(f'source_gate: no directory {r}')
        parent = os.path.dirname(os.path.abspath(r))
        for run in sorted(os.listdir(r)):
            if os.path.isdir(os.path.join(r, run)) and any(fnmatch.fnmatch(run, p) for p in include):
                runs.append((run, os.path.join(r, run), os.path.join(parent, run)))
    return runs


def source_blocks(src_dir):
    """Parse every .scl of a run's source folder; blocks merged by name."""
    merged = {}
    if not os.path.isdir(src_dir):
        return None
    for name in sorted(os.listdir(src_dir)):
        if not name.lower().endswith('.scl'):
            continue
        for block, entry in parse_source(read_text(os.path.join(src_dir, name), 'cp1251')).items():
            if block is None:
                merged.setdefault('\0' + name, entry)
            elif block in merged and merged[block] != entry:
                merged[block] = ('ambiguous', 'two different sources of one block')
            else:
                merged[block] = entry
    return merged


def run_one(binary, run, run_dir, src_dir, work):
    """{block: [verdict, detail]} of one oracle run."""
    out = os.path.join(work, run)
    shutil.rmtree(out, ignore_errors=True)
    res = subprocess.run([binary, 'project', 'lift', run_dir, '--out', out], capture_output=True,
                         text=True, errors='replace')
    if res.returncode != 0:
        return {'error': f'lift exit {res.returncode}: {res.stderr.strip()[-200:]}'}
    sources = source_blocks(src_dir)
    rows = {}
    for line in res.stdout.splitlines():
        cols = line.split('\t', 2)
        if len(cols) < 2 or cols[0][:2] not in ('FC', 'FB'):
            continue
        block, status = cols[0], cols[1]
        if status != 'lifted':
            rows[block] = ['unsupported', cols[1] + (' ' + cols[2] if len(cols) > 2 else '')]
        elif sources is None:
            rows[block] = ['nosource', 'no source folder']
        else:
            lifted = parse_source(read_text(os.path.join(out, block + '.scl'), 'utf-8'))
            rows[block] = list(verdict(sources, lifted, block.lower()))
    return rows


# ---------------------------------------------------------------- recompile logs

def read_recompile(paths):
    """{(run, block): 'equal' | 'EQUIV' | 'DIFF' | 'unsupported'} from recompile_gate's logs;
    a row of a flipped round is a second look at a DIFF block, not another block."""
    out = {}
    for p in paths:
        with open(p, encoding='utf-8', errors='replace') as f:
            for line in f:
                cols = line.rstrip('\n').split('\t')
                if len(cols) < 3 or cols[0][:2] not in ('FC', 'FB') or cols[2].startswith('flipped'):
                    continue
                word = cols[2].split()[0]
                if word in ('equal', 'EQUIV', 'DIFF', 'unsupported'):
                    out[(cols[1], cols[0])] = word
    return out


def cross(verdicts, known):
    table = collections.Counter()
    bad = []
    for (run, block), real in known.items():
        v = verdicts.get(run, {}).get(block)
        got = v[0] if v else 'absent'
        table[got, real] += 1
        if got == 'same' and real in ('DIFF', 'EQUIV'):
            bad.append((run, block, real))
    return table, bad


# ---------------------------------------------------------------- report

def summarize(verdicts, top, examples):
    lines = []
    total = collections.Counter(v[0] for rows in verdicts.values() if 'error' not in rows for v in rows.values())
    n = sum(total.values())
    lines.append(f'{n} lifted-or-refused blocks in {len(verdicts)} runs: ' +
                 ', '.join(f'{k} {total[k]}' for k in ('same', 'differs', 'unparsed', 'unsupported', 'nosource')))
    lifted = n - total['unsupported']
    comparable = total['same'] + total['differs'] + total['unparsed']
    if comparable:
        lines.append(f'same: {total["same"]} of {comparable} lifted blocks with a source '
                     f'({100 * total["same"] / comparable:.1f}%), {total["same"]} of {lifted} lifted')
    classes, texts = collections.Counter(), {}
    reasons = collections.Counter()
    for run, rows in sorted(verdicts.items()):
        for block, (v, detail) in sorted(rows.items()) if 'error' not in rows else ():
            if v == 'differs':
                d = json.loads(detail)
                classes[d['class']] += 1
                texts.setdefault(d['class'], []).append((run, block, d))
            elif v == 'unparsed':
                key = re.sub(r'line \d+: ', '', detail)
                reasons[re.sub(r"\d+", 'N', key)[:90]] += 1
    why = collections.Counter(v[1] for rows in verdicts.values() if 'error' not in rows
                              for v in rows.values() if v[0] == 'nosource')
    lines.extend(f'  nosource {k:6d} {w}' for w, k in why.items())
    lines.append('top differences:')
    for cls, k in classes.most_common(top):
        lines.append(f'  {k:6d} {cls}')
        for run, block, d in texts[cls][:examples]:
            lines.append(f'           {run} {block} {d["path"]}: {d["source"]}  =>  {d["lifted"]}')
    if reasons:
        lines.append('top unparsed:')
        lines.extend(f'  {k:6d} {r}' for r, k in reasons.most_common(top))
    for run, rows in sorted(verdicts.items()):
        if 'error' in rows:
            lines.append(f'run {run}: {rows["error"]}')
    return lines


def do_run(a):
    ASSUME.update(a.assume)
    runs = expand_runs(a.sets, a.root, a.runs)
    binary = os.path.abspath(a.binary)
    os.makedirs(a.work, exist_ok=True)
    with cf.ThreadPoolExecutor(a.jobs) as pool:
        results = pool.map(lambda r: run_one(binary, r[0], r[1], r[2], os.path.join(a.work, 'lifted')), runs)
        verdicts = dict(zip((r[0] for r in runs), results))
    with open(os.path.join(a.work, 'verdicts.json'), 'w') as f:
        json.dump(verdicts, f, indent=1, sort_keys=True)
    with open(os.path.join(a.work, 'for-vm.txt'), 'w') as f:
        for run, rows in sorted(verdicts.items()):
            for block, (v, _) in sorted(rows.items()) if 'error' not in rows else ():
                if v in ('differs', 'unparsed', 'nosource'):
                    f.write(f'{run}\t{block}\t{v}\n')
    print('\n'.join(summarize(verdicts, a.top, a.examples)))
    print(f'verdicts: {a.work}/verdicts.json; to send to the VM: {a.work}/for-vm.txt (run, block, why)')
    if not a.recompile:
        return 0
    table, bad = cross(verdicts, read_recompile(a.recompile))
    print('against the recompile logs (verdict x STEP 7):')
    for (got, real), k in sorted(table.items()):
        print(f'  {got:12s} {real:12s} {k}')
    for run, block, real in bad:
        print(f'TOO LOOSE {run} {block}: same, but STEP 7 says {real}')
    return 1 if bad else 0


def do_check(a):
    v, detail = compare_texts(read_text(a.source, 'cp1251'), read_text(a.lifted, 'utf-8'))
    print(v + (' ' + detail if detail else ''))
    return 0 if v == 'same' else 1


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest='cmd', required=True)
    r = sub.add_parser('run')
    r.add_argument('binary')
    r.add_argument('--sets', default=DEFAULT_SETS)
    r.add_argument('--root')
    r.add_argument('--runs', nargs='+')
    r.add_argument('--work', default=os.environ.get('SCLBENCH_SOURCE_GATE_WORK', 'target/source-gate'))
    r.add_argument('--jobs', type=int, default=4)
    r.add_argument('--recompile', nargs='+', metavar='LOG')
    r.add_argument('--assume', nargs='+', default=[], choices=sorted(ASSUMPTIONS),
                   help='evidence-only rules, not normalizations: ' +
                   '; '.join(f'{k}: {v}' for k, v in ASSUMPTIONS.items()))
    r.add_argument('--top', type=int, default=15)
    r.add_argument('--examples', type=int, default=2)
    c = sub.add_parser('check')
    c.add_argument('source')
    c.add_argument('lifted')
    a = ap.parse_args()
    return do_run(a) if a.cmd == 'run' else do_check(a)


if __name__ == '__main__':
    sys.exit(main())
