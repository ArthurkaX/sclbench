#!/usr/bin/env python3
"""Checks SCL sources for what makes the STEP 7 oracle compile nothing without
an error (`ok refreshed blocks=0`), before a run is spent on them.

    python3 -I tools/scl_lint.py FILE...    # one line per problem; exit 1 if any
    python3 -I tools/scl_lint.py --copied COPY FILE...   # blocks of an upload_gate copy list count as defined

The causes, each seen in an oracle run:
- a line of 255 characters or more (254 compiles);
- a declared name SCL reads as an absolute address or a keyword: `c1` is
  the counter C1, `t2` the timer T2 (lift410, lift645), a block kind bare
  (`db`, `di`, `ob`, .., lq42a, lq42b), `pi`, `pq` areas (lift599), `by`
  FOR's keyword, `sel` the standard function;
- a block named in a file that sorts before the file defining it: the
  oracle compiles the files in name order, and SCL drops a block that
  names one not yet compiled. A DB reached only by absolute address
  (`DB210.DBX0.0`, `DB210.DW[i]`) need not exist yet.

And what SCL rejects with an error the oracle reports only as a block
missing from the run:
- an assignment to an FC's VAR_INPUT (`kn := kn - kn` with `kn` an input,
  lift749a: 12 of 16 blocks; an FB's input takes it);
- a block calling itself (`FC17221(a := a)` inside FC17221, lift747b:
  0 of 5);
- a DB's member named symbolically when no file of the run defines that DB
  (`DB20000.gbyte` without its source, lift745c: 10 of 30); an absolute
  `DB20000.DBW12` needs no source;
- a conversion handed the wrong type, or a bit-string conversion's result given
  to arithmetic: `DINT_TO_WORD(DINT_TO_DWORD(..))` and `TO_WORD(..) + ..`
  drop the block silently (oracle pr1123m: 2 of 5 sources compiled);
- a call that leaves out a VAR_OUTPUT of a source of the run: SCL writes the
  output's store only where it is named, lift443's five callers of FC10350
  that omit `q` are the run's only five `blocks=0`, and FC10355, which names
  it, compiled; pr1123f FC23144 and FC23146 repeated it;
- `ROUND` (and `TRUNC`) of a REAL stored into an INT: the function returns a
  DINT and SCL writes no conversion, lift94 FC3000 and FC3008 were the only
  two sources of the run that did it and the only two that gave no block
  (`n := ROUND(DWORD_TO_REAL(..))`, 11 of 13 compiled); pr1123f FC23145
  (`x := ROUND(1.5)`) repeated it. `ABS` into an INT is fine (lift529
  FC13036), so the rule is the function, not the result's width.
- a declaration naming an operator (`or : REAL;`) or a parameter data type in a
  VAR_OUTPUT (`odb : BLOCK_DB;`): both are `E:` errors that drop the block, and
  pr1123u's fourteen missing blocks are exactly these two (eight `Identifier
  missing or invalid`, ten `parameter data type ... not permitted`, four blocks
  with both). `BLOCK_DB` as a VAR_INPUT is fine (FC23661 compiled).
- an empty statement list (`THEN ELSE`, `DO END_FOR`, `REPEAT UNTIL`, ..): "Unknown
  statement", it needs a `;` (mega8 FC208, FC210);
- a negative time literal `T#-5S`: "Incorrect time data format" (mega8 FC206);
- an S5 timer/counter function (S_PULSE, S_ODT, S_CU, ..) called as a statement:
  "Invalid or missing function type" (mega8 FC225);
- `VERSION : '..'` with quotes in a DATA_BLOCK header (mega9 DB200), and the attribute
  CODE_VERSION1 in any header (mega10 DB323);
- `$>` inside a TITLE string: "Illegal character" (mega9 FC261).
"""
import os
import re
import sys
from typing import NamedTuple

LIMIT = 255
# Only names some run lost blocks to and no run compiled: `q`, `da`, `dw`,
# `m1`, `z1` or `pad1` compile (a scan of the oracle runs, 2026-11-18).
# `fb53`, `fc1`, `udt3`: block identifiers are "Identifier missing or invalid" too
# (megaproj mega5 FB53 `fb1`); with the timers and counters of lift410, lift645.
ADDRESS = re.compile(r'(?:fb|fc|db|ob|sfb|sfc|udt|t|c)\d+$', re.I)
# `or` is SCL's boolean operator, so `or : REAL;` is `E: Identifier missing or
# invalid` and the block is dropped silently (oracle pr1123u: FC23664, FC23665,
# FC23670, FC23679, FC23684, FC23685, FC23690, FC23699, the run's eight
# `Identifier missing or invalid` sources). No declared name in the 9,780
# compiled originals under `oracle/` is an operator word, so the rule costs
# nothing there.
RESERVED = {'pi', 'pq', 'by', 'or', 'and', 'not', 'xor', 'mod'}
# A block kind bare is "Not a proper usage of the predefined name" in every
# declaration section, a DB's and a UDT's members too (oracle lq42a, lq42b, one
# declaration per block). The areas' letters without digits compiled there (I,
# Q, M, T, C, Z, EB, AW, PEW, DBX, DBW, DIX, VAT, ..). The same list as
# BLOCK_KINDS of crates/cli/src/project/name_check.rs.
BLOCK_KINDS = {'db', 'di', 'fb', 'fc', 'ob', 'sdb', 'sfb', 'sfc', 'udt'}
# A `BYTE`, `WORD`, `DWORD`, `INT`, `DINT`, `REAL` and so on may be an FC's
# VAR_OUTPUT; a *parameter* data type may not, though it may be a VAR_INPUT:
# `E: Declaration of a call instance or parameter data type used in this
# declaration field not permitted` (S 00009). Oracle pr1123u wrote
# `odb : BLOCK_DB;` as an output in ten sources and all ten are the run's ten
# `S 00009` blocks; FC23661 declares the same type as a VAR_INPUT and compiled.
# The corpus never declares one of these types in a VAR_OUTPUT either (0 of
# 9,780 compiled originals; `BLOCK_DB` appears twice, both VAR_INPUT).
PARAMETER_TYPES = {'BLOCK_DB', 'BLOCK_FB', 'BLOCK_FC', 'BLOCK_SDB', 'POINTER', 'ANY'}
OUTPUT = re.compile(r'\bVAR_OUTPUT\b(.*?)\bEND_VAR\b', re.I | re.S)
TYPED_DECL = re.compile(r'\b([A-Za-z_]\w*)\s*:\s*([A-Za-z_]\w*)')
# A standard function's name drops a block declaring it (lift633, lift676),
# not a global DB's member, named only qualified (lift237).
FUNCTIONS = {'sel'}
DECLARED = re.compile(r'\b([A-Za-z_]\w*)\s*:(?!=)')
DEFINES = re.compile(r'^\s*(?:FUNCTION_BLOCK|FUNCTION|DATA_BLOCK|ORGANIZATION_BLOCK)\s+((?:FC|FB|DB|OB)\d+)\b', re.I | re.M)
NAMES = re.compile(r'\b((?:FC|FB|DB)\d+)\b', re.I)
# A DB reached by absolute address, `DB210.DBX0.0`, `.DBW4`, `.DX[i, j]`,
# `.DW[i]`: SCL compiles it without the DB (holdout C, DB210 declared by a later
# source). `.DB?[XBWD]` then digits or an index; `.dwell` is a member.
ABSOLUTE = re.compile(r'\bDB\d+\s*\.\s*DB?[XBWD](?:\d+(?!\w)|\s*\[)', re.I)
BLOCK = re.compile(r'^\s*(FUNCTION_BLOCK|FUNCTION)\s+((?:FC|FB)\d+)\b(.*?)^\s*END_\1\b', re.I | re.M | re.S)
INPUTS = re.compile(r'\bVAR_INPUT\b(.*?)\bEND_VAR\b', re.I | re.S)
# an assignment's target at the start of a statement: not a member (`s.x :=`)
# and not a formal parameter inside a call's parentheses (`FC1(kn := 1)`)
ASSIGNED = re.compile(r'(?<![.\w])([A-Za-z_]\w*)\s*:=')
FORMALS = re.compile(r'\bVAR_(INPUT|OUTPUT|IN_OUT)\b(.*?)\bEND_VAR\b', re.I | re.S)
CALL = re.compile(r'\b(FC\d+)\s*\(', re.I)
SYMBOLIC = re.compile(r'\b(DB\d+)\s*\.\s*([A-Za-z_]\w*)', re.I)
# An instance DB's own name called as a block: `DATA_BLOCK DB1 FB2` is called
# `FB2.DB1(...)` or through a declared instance `inst : FB2`. A bare `DB1(...)`
# compiles nothing, silently, whatever the arguments are (oracle pr1123i: the
# run's four `DB23161(a := ...)` sources are its four missing blocks, while the
# same call spelled `FB20002.DB20003(...)` compiles, fz1121s919 FC21254).
INSTANCE_DB = re.compile(r'^\s*DATA_BLOCK\s+(DB\d+)\s+(FB\d+)\b', re.I | re.M)
INSTANCE_CALL = re.compile(r'(?<![.\w])(DB\d+)\s*\(', re.I)
# An INT target of a DINT-returning function: SCL writes no narrowing conversion.
DINT_FUNCTIONS = re.compile(r'\b(ROUND|TRUNC)\s*\(', re.I)
INT_DECLARED = re.compile(r'^\s*(\w+)\s*:\s*INT\s*;', re.M | re.I)
NARROWING = re.compile(r'^\s*(\w+)\s*:=\s*(ROUND|TRUNC)\s*\(', re.M | re.I)
# A formal carried by a declaration, with the type written after the colon.
TYPED = re.compile(r'\b([A-Za-z_]\w*)\s*:\s*([A-Za-z_]\w*)', re.M)
# An FC called by name, or an FB as `FBn.DBn(...)`: the two spellings that
# compile (a bare `DBn(...)` is no call, [`instance_call_problems`]).
ANY_CALL = re.compile(r'(?<![\w.])(?:(FB\d+)\s*\.\s*)?((?:FC|DB)\d+)\s*\(', re.I)


def callee(call):
    """The block a call names: `FBn.DBn(...)` calls FBn, `FCn(...)` FCn."""
    return (call.group(1) or call.group(2)).upper()


# A named actual inside a call, which NARROWING's line-start anchor misses:
# `FB1.DB2(a := ROUND(1.5))` with `a` an INT of FB1 (oracle pr1123j FC23163).
ACTUAL = re.compile(r'(?<![\w.])(\w+)\s*:=\s*(ROUND|TRUNC)\s*\(', re.I)
# The types SCL's conversions name: `<FROM>_TO_<TO>`. A conversion handed a
# value of another type, or its result given to one that wants another, drops
# the block silently (oracle pr1123m: of five probe sources only the two
# without a mismatch gave a block).
TYPE_WIDTH = {'WORD', 'DWORD', 'BYTE', 'INT', 'DINT', 'CHAR', 'TIME', 'BOOL', 'REAL'}
CONVERSION = re.compile(r'\b([A-Z][A-Z_0-9]*)_TO_([A-Z][A-Z_0-9]*)\s*\(')
# Two conversions nested: the outer takes `takes`, the inner gives `gives`.
# Only the single-word types: `WORD_BCD_TO_INT` and `WORD_TO_BLOCK_DB` name a
# type with an underscore, so a pattern over `[A-Z_]+_TO_[A-Z_]+` splits them at
# the wrong underscore and reports a mismatch that is not one (8 of the corpus's
# compiled sources, lift126, lift127h).
SIMPLE_TYPE = r'(?:WORD|DWORD|BYTE|INT|DINT|CHAR|TIME|REAL|BOOL)'
CONVERSION_PAIR = re.compile(
    r'\b(' + SIMPLE_TYPE + r')_TO_(' + SIMPLE_TYPE + r')\s*\(\s*'
    r'(' + SIMPLE_TYPE + r')_TO_(' + SIMPLE_TYPE + r')\s*\(')
# What SCL converts without code between an assignment's target and a
# conversion's result. BOOL takes any number, so it is handled apart.
COMPATIBLE = {'WORD': {'WORD', 'INT'}, 'INT': {'INT', 'WORD'},
              'DWORD': {'DWORD', 'DINT'}, 'DINT': {'DINT', 'DWORD'},
              'BYTE': {'BYTE', 'CHAR'}, 'CHAR': {'CHAR', 'BYTE'},
              'TIME': {'TIME', 'DINT'}}
# `x := CONV(..)` at the start of a line: the target and what the conversion gives.
CONVERTED = re.compile(
    r'^\s*([A-Za-z_]\w*)\s*:=\s*([A-Z][A-Z_0-9]*)_TO_([A-Z][A-Z_0-9]*)\s*\(', re.M)
DECLARED_TYPE = re.compile(r'\b([A-Za-z_]\w*)\s*:\s*([A-Za-z]\w*)\s*;')
# A `_TO_WORD`/`_TO_DWORD`/`_TO_BYTE` result taking part in arithmetic: a bit
# string has none, and SCL wants the arithmetic inside the conversion.
ARITHMETIC_CONVERSION = re.compile(
    r'\b([A-Z][A-Z_0-9]*)_TO_(WORD|DWORD|BYTE)\s*\((?:[^()]|\([^()]*\))*\)\s*[+\-*/]')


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


def strip_comments(text):
    out = []
    at = 0
    n = len(text)
    while at < n:
        ch = text[at]
        if ch == '(' and text[at:at + 2] == '(*':
            at = scan_block_comment(text, at)
            out.append(' ')
        elif ch == '{':
            end = text.find('}', at + 1)
            if end == -1:
                out.append(ch)
                at += 1
            else:
                at = end + 1
                out.append(' ')
        elif ch == '/' and text[at:at + 2] == '//':
            nl = text.find('\n', at + 2)
            at = n if nl == -1 else nl
        elif ch == "'":
            end = text.find("'", at + 1)
            nl = text.find('\n', at + 1)
            if end != -1 and (nl == -1 or end < nl):
                out.append(text[at:end + 1])
                at = end + 1
            else:
                out.append(ch)
                at += 1
        else:
            out.append(ch)
            at += 1
    return ''.join(out)


def line_problems(text):
    for number, line in enumerate(text.splitlines(), 1):
        if len(line) >= LIMIT:
            yield f'line {number}: {len(line)} characters (the oracle compiles up to {LIMIT - 1})'


def name_problems(text):
    """Every name declared in a VAR section, a DB or a UDT: STRUCT members on one
    line (`over : STRUCT c1 : CHAR; c2 : CHAR; END_STRUCT;`, lift410) and each
    name of a list `a, c1 : INT` too."""
    code = mask(text)
    for declared in declarations(code):
        name = declared.name.lower()
        if (name in RESERVED or name in BLOCK_KINDS or ADDRESS.match(name)
                or (declared.section.startswith('VAR') and name in FUNCTIONS)):
            yield f'line {line_of(code, declared.at)}: name `{declared.name}` reads as an address or keyword'


def parameter_output_problems(text):
    """A parameter data type declared in a VAR_OUTPUT, which SCL refuses.

    The same type is legal as a VAR_INPUT (oracle pr1123u FC23661 declares
    `xdb : BLOCK_DB;` as an input and compiled; FC23662/23669/23672/23682/
    23689/23692/23664/23670/23684/23690/... declare one as an output and gave
    no block). The error line names the section's start (`L 00009 S 00009`),
    so the block is dropped even though its body is fine.
    """
    text = strip_comments(text)
    for section in OUTPUT.finditer(text):
        for declared in TYPED_DECL.finditer(section.group(1)):
            if declared.group(2).upper() in PARAMETER_TYPES:
                number = text.count('\n', 0, section.start(1) + declared.start()) + 1
                yield (f'line {number}: `{declared.group(1)}` is a {declared.group(2).upper()} '
                       f'declared as a VAR_OUTPUT, which SCL does not permit')


def order_problems(files):
    """The blocks a file names that a file sorting after it defines."""
    texts = {path: strip_comments(read(path)) for path in files}
    defined = {}
    for path, text in texts.items():
        for block in DEFINES.findall(text):
            defined[block.upper()] = path
    for path, text in texts.items():
        own = {block.upper() for block in DEFINES.findall(text)}
        for block in sorted({name.upper() for name in NAMES.findall(ABSOLUTE.sub(' ', text))} - own):
            source = defined.get(block)
            if source and os.path.basename(source) > os.path.basename(path):
                yield path, f'names {block}, defined in {os.path.basename(source)} that compiles later'


def strip_strings(text):
    return re.sub(r"'[^'\n]*'", "''", text)


def depth(text, at):
    return sum(text.count(c, 0, at) for c in '([') - sum(text.count(c, 0, at) for c in ')]')


def body_problems(text):
    """Per FC or FB: a call of itself; per FC an assignment to its VAR_INPUT."""
    text = strip_strings(strip_comments(text))
    for block in BLOCK.finditer(text):
        name, rest = block.group(2).upper(), block.group(3)
        # an FB's input is a member of its instance and takes assignments (lift77 FB2780, lift196 FB3778)
        function = block.group(1).upper() == 'FUNCTION'
        begin = re.search(r'\bBEGIN\b', rest, re.I)
        if not begin:
            continue
        head, body = rest[:begin.start()], rest[begin.end():]
        offset = block.start(3) + begin.end()
        inputs = {d.group(1).lower() for section in INPUTS.finditer(head)
                  for d in DECLARED.finditer(section.group(1))}
        for m in ASSIGNED.finditer(body):
            if function and m.group(1).lower() in inputs and depth(body, m.start()) == 0:
                number = text.count('\n', 0, offset + m.start()) + 1
                yield f'line {number}: `{m.group(1)}` is a VAR_INPUT of {name}, SCL does not assign it'
        for call in re.finditer(r'\b' + name + r'\s*[(.]', body, re.I):
            number = text.count('\n', 0, offset + call.start()) + 1
            yield f'line {number}: {name} calls itself, SCL does not compile it'


STRUCT_WORD = re.compile(r'\b(END_STRUCT|STRUCT)\b', re.I)


def without_struct_members(section):
    """A VAR section with what stands between each outermost STRUCT and its
    END_STRUCT left out: the members are no formals of the block (an output
    `r : STRUCT c : BYTE; .. END_STRUCT` is passed as `r := t`, lift807)."""
    kept, level, at = [], 0, 0
    for word in STRUCT_WORD.finditer(section):
        opening = word.group(1).upper() == 'STRUCT'
        if opening and level == 0:
            kept.append(section[at:word.end()])
        if not opening and level == 1:
            at = word.start()
        level = max(level + (1 if opening else -1), 0)
    if level == 0:
        kept.append(section[at:])
    return ''.join(kept)


def formal_outputs(text):
    """The VAR_OUTPUT names of every FC the text defines."""
    outputs = {}
    for block in BLOCK.finditer(strip_comments(text)):
        if block.group(1).upper() != 'FUNCTION':
            continue
        names = {d.group(1).lower() for section in FORMALS.finditer(block.group(3))
                 if section.group(1).upper() == 'OUTPUT'
                 for d in DECLARED.finditer(without_struct_members(section.group(2)))}
        if names:
            outputs[block.group(2).upper()] = names
    return outputs


def omitted_output_problems(files, texts):
    """A call naming some formals but not a source VAR_OUTPUT in the run."""
    outputs = {}
    for text in texts.values():
        outputs.update(formal_outputs(text))
    for path in files:
        text = strip_strings(strip_comments(texts[path]))
        for call in CALL.finditer(text):
            names = outputs.get(call.group(1).upper())
            if not names:
                continue
            at, depth = call.end(), 1
            while at < len(text) and depth:
                depth += {'(': 1, ')': -1}.get(text[at], 0)
                at += 1
            arguments = text[call.end():at - 1]
            named = {part.split(':=')[0].strip().lower() for part in arguments.split(',') if ':=' in part}
            if named and names - named:
                missing = ', '.join(sorted(names - named))
                number = text.count('\n', 0, call.start()) + 1
                yield path, f'line {number}: {call.group(1).upper()} called without its VAR_OUTPUT {missing}, SCL compiles nothing'


def instance_call_problems(files, texts):
    """An instance DB called by its own DB name, which SCL compiles nothing for."""
    instances = {}
    for text in texts.values():
        for db, fb in INSTANCE_DB.findall(strip_comments(text)):
            instances[db.upper()] = fb.upper()
    for path in files:
        text = strip_strings(strip_comments(texts[path]))
        for call in INSTANCE_CALL.finditer(text):
            fb = instances.get(call.group(1).upper())
            if not fb:
                continue
            number = text.count('\n', 0, call.start()) + 1
            yield path, (f'line {number}: {call.group(1).upper()} is the instance DB of {fb}, '
                         f'call it as {fb}.{call.group(1).upper()}(...) or through a declared instance, '
                         f'SCL compiles nothing')


def narrowing_problems(text):
    """`ROUND` or `TRUNC` of a REAL stored into an INT: no conversion is written."""
    ints = {name.lower() for name in INT_DECLARED.findall(strip_comments(text))}
    for statement in NARROWING.finditer(strip_comments(text)):
        if statement.group(1).lower() in ints:
            number = text.count('\n', 0, statement.start()) + 1
            yield f'line {number}: `{statement.group(1)}` is an INT, {statement.group(2).upper()} returns a DINT SCL does not narrow'


def formal_types(text):
    """Each block's VAR_INPUT/OUTPUT/IN_OUT formals with their declared type."""
    types = {}
    for block in BLOCK.finditer(strip_comments(text)):
        name = block.group(2).upper()
        formals = types.setdefault(name, {})
        for section in FORMALS.finditer(block.group(3)):
            for declared in TYPED.finditer(section.group(2)):
                formals[declared.group(1).lower()] = declared.group(2).upper()
    return types


def actual_narrowing_problems(files, texts):
    """`ROUND`/`TRUNC` handed to an INT formal of a block the run defines."""
    types = {}
    for text in texts.values():
        for block, formals in formal_types(text).items():
            types.setdefault(block, {}).update(formals)
    for path in files:
        text = strip_strings(strip_comments(texts[path]))
        for call in ANY_CALL.finditer(text):
            formals = types.get(callee(call).upper())
            if not formals:
                continue
            at, depth = call.end(), 1
            while at < len(text) and depth:
                depth += {'(': 1, ')': -1}.get(text[at], 0)
                at += 1
            for actual in ACTUAL.finditer(text[call.end():at - 1]):
                if formals.get(actual.group(1).lower()) != 'INT':
                    continue
                number = text.count('\n', 0, call.end() + actual.start()) + 1
                yield path, (f'line {number}: `{actual.group(1)}` is an INT of {callee(call)}, '
                             f'{actual.group(2).upper()} returns a DINT SCL does not narrow')


def type_problems(files, texts):
    """A conversion whose argument is another conversion's result of the wrong
    type, and a bit-string conversion's result given to arithmetic.

    SCL's conversions name their types (`DINT_TO_WORD`), and nesting them the
    wrong way drops the block silently: `DINT_TO_WORD(DINT_TO_DWORD(x))` hands
    a DWORD to a conversion that wants a DINT, where `DWORD_TO_WORD(
    DINT_TO_DWORD(x))` compiles (oracle pr1123m: of the five sources written
    for the u1-6 probe only the two without such a nesting gave a block).

    A bit string has no arithmetic either — `DINT_TO_WORD(x) + DINT_TO_WORD(y)`
    drops the block — while the same sum **inside** one conversion compiles
    (1,681 corpus sources write it that way, `DINT_TO_WORD(a + b)`).

    Only these two shapes: an assignment between differently-typed cells is
    *not* a problem, SCL converts almost any pair without code (10,282 of
    69,456 compiled sources assign a value to a cell of another type, so a
    lint on that would condemn working SCL).
    """
    for path in files:
        text = strip_strings(strip_comments(texts[path]))
        for found in CONVERSION_PAIR.finditer(text):
            # `outer_from_TO_outer_to( inner_from_TO_inner_to(`: the outer
            # conversion wants `outer_from`, the inner one gives `inner_to`.
            outer_from, outer_to, inner_from, inner_to = found.groups()
            if outer_from != inner_to:
                number = text.count('\n', 0, found.start()) + 1
                yield path, (f'line {number}: {inner_from}_TO_{inner_to} gives {inner_to} '
                             f'to {outer_from}_TO_{outer_to}, which wants {outer_from}')
        for found in ARITHMETIC_CONVERSION.finditer(text):
            number = text.count('\n', 0, found.start()) + 1
            yield path, (f'line {number}: arithmetic on the {found.group(2)} '
                         f'{found.group(1)}_TO_{found.group(2)} gives, '
                         f'which SCL writes inside the conversion')


# An AWL source defines its DB as `DATA_BLOCK DB 1`.
DEFINES_ANY = re.compile(
    r'^\s*(?:FUNCTION_BLOCK|FUNCTION|DATA_BLOCK|ORGANIZATION_BLOCK)\s+(FC|FB|DB|OB)\s*(\d+)\b',
    re.I | re.M)


def copied_blocks(path):
    """The blocks of a copy list (upload_gate.py): its first line is the project
    folder in the guest, each other line a block (`FC12 source`, `DB5 ahead`)."""
    with open(path, encoding='latin-1') as f:
        lines = f.read().splitlines()[1:]
    return {line.split()[0].upper() for line in lines if line.split()}


def db_problems(files, texts, defined=()):
    """A DB's member named symbolically, with no file of the run defining the DB:
    `texts` holds every file of the run, SCL and AWL; `defined` the blocks the
    run gets otherwise (copied from an upload)."""
    defined = set(defined) | {
        (kind + number).upper() for text in texts.values()
        for kind, number in DEFINES_ANY.findall(text)}
    for path in files:
        symbolic = SYMBOLIC.findall(ABSOLUTE.sub(' ', texts[path]))
        missing = sorted({db.upper() for db, _ in symbolic} - defined)
        for db in missing:
            yield path, f'names a member of {db}, which no file of the run defines'


# --- checks from the megaproj rounds (STEP 7 SCL V5.x compiles, 2026-11) -----
# The comment evidence names the run's probe (mega1..mega5, source number).
ATTRIBUTE_NAMES = {'name', 'title', 'version', 'author', 'family', 'network', 'unlinked', 'read_only', 's5t'}
# an address-width word: SCL reads `mb` as MB, the byte array of the M area
ARRAY_NAME = re.compile(r'(?:m|i|q|e|a|pi|pq|pe|pa|d|db|di)[xbwd]$', re.I)
DECL_SECTIONS = re.compile(
    r'\b(VAR(?:_INPUT|_OUTPUT|_IN_OUT|_TEMP)?)\b.*?\bEND_VAR\b|\bDATA_BLOCK\b.*?\bBEGIN\b'
    r'|\bTYPE\b.*?\bEND_TYPE\b', re.I | re.S)
# a block header's own attribute, not a member: it carries no ';'
HEADER_ATTRIBUTE = re.compile(r'^[ \t]*(?:TITLE|NAME|VERSION|AUTHOR|FAMILY)[ \t]*[:=][^;\n]*$', re.I | re.M)
# several names (`a, b : INT`), an AT view, and the type up to ';' or ':=' (a
# STRUCT, an array's element too, stops at its own word so the members are found)
DECLARATION = re.compile(
    r"(?<![.\w'])((?:[A-Za-z_]\w*\s*,\s*)*[A-Za-z_]\w*)(?:\s+AT\s+[A-Za-z_]\w*)?\s*:(?!=)\s*((?:ARRAY\s*\[[^\]]*\]\s*OF\s+)?STRUCT\b|[^;:]*)",
    re.I)
BLOCK_ANY = re.compile(
    r'^[ \t]*(FUNCTION_BLOCK|FUNCTION|ORGANIZATION_BLOCK|DATA_BLOCK|TYPE)\b(.*?)^[ \t]*END_\1\b',
    re.I | re.M | re.S)
CODE_KINDS = ('FUNCTION', 'FUNCTION_BLOCK', 'ORGANIZATION_BLOCK')
POSITIONAL = re.compile(r'(?<![\w.#"])(LIMIT|MAX|MIN|SEL|MUX)\s*\(', re.I)
S5T_LITERAL = re.compile(r'(?<!\w)S5T(?:IME)?#', re.I)
LONG_LITERAL = re.compile(r'(?<!\w)L#', re.I)
DINT_INIT = re.compile(r'\b[A-Za-z_]\w*\s*:\s*DINT\s*:=\s*([^;]*);', re.I)
DINT_ARRAY_INIT = re.compile(r'\bOF\s+DINT\s*:=\s*([^;]*);', re.I)
DINT_ASSIGN = re.compile(
    r'(?<!\w)((?:[A-Za-z_]\w*(?:\[[^\]]*\])?\.?)+)\s*:=\s*([+-]?\d+)\s*;')
PLAIN_DECIMAL = re.compile(r'[+-]?\d+$')
UNCOPIED_TYPES = re.compile(r'(?:STRING(?:\s*\[[^\]]*\])?|DATE_AND_TIME|DT)\s*$', re.I)
TOKEN = re.compile(r'[A-Za-z_]\w*|\d[\w.#]*|\S')
NOT_CALLS = {'if', 'elsif', 'while', 'until', 'case', 'not', 'and', 'or', 'xor', 'of',
             'then', 'do', 'to', 'by', 'mod', 'return', 'else', 'for'}
BLOCK_ATTRIBUTE_LINE = re.compile(
    r'^[ \t]*\{[ \t]*S7_[^}]*\}[ \t]*\n(?:[ \t]*\n)*[ \t]*(?:FUNCTION_BLOCK|FUNCTION)\b', re.I | re.M)
HEADER_END = re.compile(r'\b(?:VAR\w*|BEGIN|STRUCT)\b', re.I)
LATE_ATTRIBUTE = re.compile(
    r'^[ \t]*(?:KNOW_HOW_PROTECT|CODE_VERSION1|UNLINKED|READ_ONLY|NON_RETAIN)\b', re.I | re.M)
# SCL V5 has none of these; the IEC library has the first three under other names
MISSING_FUNCTIONS = {
    'DT_TO_DATE': 'the IEC library FC6 DT_DATE', 'DT_TO_TOD': 'the IEC library FC8 DT_TOD',
    'DT_TO_STRING': 'a copy of the pieces through FC6 DT_DATE and FC8 DT_TOD',
    'DINT_TO_DBCD': 'DINT_TO_BCD_DWORD', 'DBCD_TO_DINT': 'BCD_TO_DINT'}
MISSING_CALL = re.compile(r'(?<![\w.#"])(' + '|'.join(MISSING_FUNCTIONS) + r')\s*\(', re.I)
ARRAY_OF_INSTANCES = re.compile(r'\bARRAY\s*\[[^\]]*\]\s*OF\s+(S?FB\d+)\b', re.I)
INSTANCE_TYPE = re.compile(r'S?FB\d+\b', re.I)
# the library blocks SCL copies from the Standard Library under fixed numbers
LIBRARY = {
    'AD_DT_TM': 1, 'CONCAT': 2, 'D_TOD_DT': 3, 'DELETE': 4, 'DI_STRNG': 5, 'DT_DATE': 6,
    'DT_DAY': 7, 'DT_TOD': 8, 'FIND': 11, 'I_STRNG': 16, 'INSERT': 17, 'LEFT': 20, 'LEN': 21,
    'MID': 26, 'R_STRNG': 30, 'REPLACE': 31, 'RIGHT': 32, 'S5TI_TIM': 33, 'SB_DT_DT': 34,
    'SB_DT_TM': 35, 'STRNG_DI': 37, 'STRNG_I': 38, 'STRNG_R': 39, 'TIM_S5TI': 40}
LIBRARY_CALL = re.compile(r'(?<![\w.#"])(' + '|'.join(LIBRARY) + r')\s*\(', re.I)
FC_DEFINED = re.compile(r'^[ \t]*FUNCTION\s+FC(\d+)\b', re.I | re.M)


class Declared(NamedTuple):
    name: str
    type: str
    at: int
    section: str


class Block(NamedTuple):
    kind: str
    start: int
    text: str
    begin: int  # offset in text after BEGIN (len(text) for a block without)


def mask(text, keep_braces=False):
    """The text with comments, {..} and the insides of strings blanked, newlines
    and offsets kept: strip_comments joins lines, so its line numbers drift."""
    def blank(piece):
        return re.sub(r'[^\n]', ' ', piece)

    out = []
    at = 0
    n = len(text)
    while at < n:
        ch = text[at]
        if ch == '(' and text[at:at + 2] == '(*':
            end = scan_block_comment(text, at)
            out.append(blank(text[at:end]))
            at = end
        elif ch == '{':
            end = text.find('}', at + 1)
            if end == -1:
                out.append(ch)
                at += 1
            else:
                piece = text[at:end + 1]
                out.append(piece if keep_braces else blank(piece))
                at = end + 1
        elif ch == '/' and text[at:at + 2] == '//':
            nl = text.find('\n', at + 2)
            end = n if nl == -1 else nl
            out.append(blank(text[at:end]))
            at = end
        elif ch == "'":
            end = text.find("'", at + 1)
            nl = text.find('\n', at + 1)
            if end != -1 and (nl == -1 or end < nl):
                out.append("'" + blank(text[at + 1:end]) + "'")
                at = end + 1
            else:
                out.append(ch)
                at += 1
        else:
            out.append(ch)
            at += 1
    return ''.join(out)


def line_of(code, at):
    return code.count('\n', 0, at) + 1


def closing(code, at):
    """The offset after the parenthesis that the one opened before 'at' closes."""
    level = 1
    while at < len(code) and level:
        level += {'(': 1, ')': -1}.get(code[at], 0)
        at += 1
    return at


def blocks(code):
    for found in BLOCK_ANY.finditer(code):
        begin = re.search(r'\bBEGIN\b', found.group(0), re.I)
        yield Block(found.group(1).upper(), found.start(), found.group(0),
                    begin.end() if begin else len(found.group(0)))


def declarations(code):
    """Every declared name with its type text and section, STRUCT members and
    each name of a list `a, b : INT` too, in VAR sections, DB and UDT bodies."""
    for section in DECL_SECTIONS.finditer(code):
        body = HEADER_ATTRIBUTE.sub(lambda found: ' ' * len(found.group(0)), section.group(0))
        kind = (section.group(1) or 'DATA').upper()
        for declared in DECLARATION.finditer(body):
            for name in re.finditer(r'[A-Za-z_]\w*', declared.group(1)):
                yield Declared(name.group(0), declared.group(2).strip(),
                               section.start() + declared.start(1) + name.start(), kind)


def attribute_name_problems(text):
    """A declared name that is a block attribute keyword: a syntax error."""
    code = mask(text)
    for declared in declarations(code):
        if declared.name.lower() in ATTRIBUTE_NAMES:
            yield (f'line {line_of(code, declared.at)}: name `{declared.name}` is a block attribute '
                   f'keyword, SCL stops with a syntax error (mega1 UDT22 `name`, mega4 10_04 `s5t`, lq43)')


def array_name_problems(text):
    """An array, STRUCT or UDT named like an address width (`mb`, `dw`)."""
    code = mask(text)
    # a UDT's own member `mb : UDT20` compiled (mega5 UDT22): only an array is refused there
    types = [m.span() for m in re.finditer(r'^\s*TYPE\b.*?^\s*END_TYPE\b', code, re.I | re.M | re.S)]
    for declared in declarations(code):
        in_type = any(start <= declared.at < end for start, end in types)
        kinds = r'(ARRAY\b)' if in_type else r'(ARRAY\b|STRUCT\b|UDT\d+\b)'
        aggregate = re.match(kinds, declared.type, re.I)
        if aggregate and ARRAY_NAME.match(declared.name):
            yield (f'line {line_of(code, declared.at)}: `{declared.name}` ({declared.type.split()[0]}) '
                   f'is a "Reserved array name" (mega3 FC85 `mb`, mega5 FC196 `mb : UDT15`)')


def positional_function_problems(text):
    """LIMIT, MAX, MIN, SEL and MUX want their formals: `LIMIT(MN := ..)`."""
    code = mask(text)
    for call in POSITIONAL.finditer(code):
        arguments = code[call.end():closing(code, call.end()) - 1]
        level, flat = 0, []
        for char in arguments:
            level += (char in '([') - (char in ')]')
            if level == 0 and char not in ')]':
                flat.append(char)
        if ':=' not in ''.join(flat):
            yield (f'line {line_of(code, call.start())}: {call.group(1).upper()} called with positional '
                   f'arguments, SCL wants the formal parameters (MN/IN/MX, IN1/IN2, G/IN0/IN1; mega4 40_02)')


def literal_problems(text):
    """In FUNCTION, FB and OB: an L# literal in the statement part and an S5T#
    literal anywhere are "Illegal data type for constants" (mega4 70_02, 40_09,
    60_02); a DATA_BLOCK takes both."""
    code = mask(text)
    for block in blocks(code):
        if block.kind not in CODE_KINDS:
            continue
        for found in S5T_LITERAL.finditer(block.text):
            yield (f'line {line_of(code, block.start + found.start())}: S5T# is "Illegal data type '
                   f'for constants" in a code block, use T# (mega4 40_09, 60_02)')
        for found in LONG_LITERAL.finditer(block.text, block.begin):
            yield (f'line {line_of(code, block.start + found.start())}: L# is "Illegal data type '
                   f'for constants" in a statement part (mega4 70_02)')


def dint_literal_problems(text):
    """A DINT of a DATA_BLOCK set without L#: a declaration's initial value or
    a BEGIN assignment (mega3 DB40, mega4 10_10 `dl`)."""
    code = mask(text)
    for block in blocks(code):
        if block.kind != 'DATA_BLOCK':
            continue
        head = block.text[:block.begin]
        flagged = []
        for found in DINT_INIT.finditer(head):
            if PLAIN_DECIMAL.match(found.group(1).strip()):
                flagged.append((found.start(1), 'initial value'))
        for found in DINT_ARRAY_INIT.finditer(head):
            elements = re.sub(r'\d+\s*\(([^)]*)\)', r'\1', found.group(1)).split(',')
            if any(PLAIN_DECIMAL.match(element.strip()) for element in elements):
                flagged.append((found.start(1), 'array initial value'))
        dints = {d.name.lower() for d in declarations(head)
                 if re.match(r'DINT\b|ARRAY\b.*\bOF\s+DINT\b', d.type, re.I | re.S)}
        for found in DINT_ASSIGN.finditer(block.text, block.begin):
            target = re.sub(r'\[[^\]]*\]', '', found.group(1)).split('.')[-1].lower()
            if target in dints:
                flagged.append((found.start(), 'assignment'))
        for at, what in flagged:
            yield (f'line {line_of(code, block.start + at)}: DINT {what} without L#, a DATA_BLOCK '
                   f'wants `L#5` (mega3 DB40, mega4 10_10)')


def string_input_problems(text):
    """A FUNCTION's STRING or DATE_AND_TIME VAR_INPUT handed on to a call:
    "Illegal parameter transfer", copy it to a VAR_TEMP first (mega4 probe6
    p1/p2). An FB takes it; `tmp := name;` is fine."""
    code = mask(text)
    for block in blocks(code):
        if block.kind != 'FUNCTION':
            continue
        head = block.text[:block.begin]
        names = {d.name.lower() for d in declarations(head)
                 if d.section == 'VAR_INPUT' and UNCOPIED_TYPES.match(d.type)}
        stack, previous = [], ''
        for token in TOKEN.finditer(block.text, block.begin):
            word = token.group(0)
            if word in '([':
                stack.append(word == '(' and re.match(r'[A-Za-z_]', previous) is not None
                             and previous.lower() not in NOT_CALLS)
            elif word in ')]':
                stack = stack[:-1]
            elif (word.lower() in names and any(stack) and previous != '.'
                  and not re.match(r'\s*:=', block.text[token.end():])):
                yield (f'line {line_of(code, block.start + token.start())}: `{word}` is a STRING or '
                       f'DATE_AND_TIME VAR_INPUT given to a call, "Illegal parameter transfer", '
                       f'copy it to a VAR_TEMP first (mega4 probe6 p1/p2)')
            previous = word


def string_return_problems(text):
    """A STRING FUNCTION assigning a call to its own name: "Illegal parameter
    assignment", go through a temp (mega4 30_10)."""
    code = mask(text)
    for block in blocks(code):
        header = re.match(r'[ \t]*FUNCTION\s+(\S+)\s*:\s*STRING\b', block.text, re.I)
        if not header:
            continue
        pattern = r'(?<![\w.])' + re.escape(header.group(1)) + r'\s*:=\s*[A-Za-z_]\w*\s*\('
        for found in re.finditer(pattern, block.text[block.begin:], re.I):
            yield (f'line {line_of(code, block.start + block.begin + found.start())}: '
                   f'{header.group(1)} is a STRING function assigned a call directly, "Illegal '
                   f'parameter assignment", assign it to a temp first (mega4 30_10)')


def attribute_placement_problems(text):
    """A `{S7_...}` line before FUNCTION_BLOCK/FUNCTION ("Invalid characters":
    it belongs after that line) and one on a static VAR's declaration ("The
    attribute is not permitted for the variable"; only VAR_INPUT, VAR_OUTPUT
    and VAR_IN_OUT take it), mega4 70_08. The `{Scl_...}` option line is no
    block attribute."""
    code = mask(text, keep_braces=True)
    for found in BLOCK_ATTRIBUTE_LINE.finditer(code):
        yield (f'line {line_of(code, found.start())}: a block attribute list before the block line, '
               f'"Invalid characters", put it after FUNCTION/FUNCTION_BLOCK (mega4 70_08)')
    for block in blocks(code):
        if block.kind != 'FUNCTION_BLOCK':
            continue
        for section in re.finditer(r'\bVAR\b(.*?)\bEND_VAR\b', block.text, re.I | re.S):
            for found in re.finditer(r'\{\s*S7_', section.group(1)):
                at = block.start + section.start(1) + found.start()
                yield (f'line {line_of(code, at)}: attribute on a static VAR declaration, "The attribute '
                       f'is not permitted for the variable" (mega4 70_08)')


def header_problems(text):
    """The header attributes: the others come after TITLE ("Attribute TITLE
    must be the first attribute", mega5 70_08 FB313); in a code block VERSION
    is a string ("String expected, use '", mega5 60_02; a DB and a UDT take
    `VERSION : 0.1`) and NAME is no block identifier ("Identifier expected",
    mega4 60_xx)."""
    code = mask(text)
    for block in blocks(code):
        end = HEADER_END.search(block.text)
        header = block.text[:end.start() if end else len(block.text)]
        title = re.search(r'^[ \t]*TITLE\b', header, re.I | re.M)
        early = title and LATE_ATTRIBUTE.search(header[:title.start()])
        if early:
            yield (f'line {line_of(code, block.start + early.start())}: `{early.group(0).strip()}` before '
                   f'TITLE, "Attribute TITLE must be the first attribute" (mega5 70_08 FB313)')
        if block.kind not in CODE_KINDS:
            continue
        for found in re.finditer(r"^[ \t]*VERSION[ \t]*:[ \t]*[^'\s]", header, re.I | re.M):
            yield (f'line {line_of(code, block.start + found.start())}: VERSION without quotes, '
                   f'"String expected, use \'" (mega5 60_02)')
        for found in re.finditer(r'^[ \t]*NAME[ \t]*:[ \t]*(?:S?F[CB]|DB|OB|UDT)\d+[ \t]*;?[ \t]*$',
                                 header, re.I | re.M):
            yield (f'line {line_of(code, block.start + found.start())}: a block identifier as NAME, '
                   f'"Identifier expected" (mega4 60_xx)')


def missing_function_problems(text):
    """Functions SCL V5 does not have: "Function not defined" (mega4 30_07, 50_99)."""
    code = mask(text)
    for found in MISSING_CALL.finditer(code):
        yield (f'line {line_of(code, found.start())}: {found.group(1).upper()} is not an SCL V5 function, '
               f'"Function not defined", use {MISSING_FUNCTIONS[found.group(1).upper()]} (mega4 30_07, 50_99)')


def instance_declaration_problems(text):
    """An array of FB/SFB instances and an FB-typed member of a STRUCT (mega4
    40_99, mega5 FB148): "Declaration of a call instance ... not permitted"."""
    code = mask(text)
    for found in ARRAY_OF_INSTANCES.finditer(code):
        yield (f'line {line_of(code, found.start())}: ARRAY OF {found.group(1).upper()}, a call instance '
               f'declaration SCL does not permit (mega4 40_99)')
    for declared in declarations(code):
        opened = sum(1 if word.group(1).upper() == 'STRUCT' else -1
                     for word in STRUCT_WORD.finditer(code[:declared.at]))
        if opened > 0 and INSTANCE_TYPE.match(declared.type):
            yield (f'line {line_of(code, declared.at)}: `{declared.name}` is an {declared.type.split()[0].upper()} '
                   f'inside a STRUCT, "Invalid data type specification" (mega5 FB148)')


def library_collision_problems(files, texts, copied=()):
    """A library function called by name while the run defines the FC of its
    number: SCL copies the library block under that number and cannot (mega4:
    "Cannot find / copy block", before the library FCs were renumbered)."""
    codes = {path: mask(texts[path]) for path in files}
    defined = {block.upper() for block in copied}
    for code in codes.values():
        defined |= {'FC' + number for number in FC_DEFINED.findall(code)}
    for path, code in codes.items():
        for found in LIBRARY_CALL.finditer(code):
            number = LIBRARY[found.group(1).upper()]
            if f'FC{number}' in defined:
                yield path, (f'line {line_of(code, found.start())}: {found.group(1).upper()} is the library '
                             f'FC{number}, which the run defines itself, "Cannot find / copy block" (mega4)')


# --- checks from mega8..mega10 (STEP 7 SCL V5.x compiles, VM runs 2026-11-27) ---
EMPTY_LISTS = re.compile(
    r'\b(THEN)\s+(ELSE|ELSIF|END_IF)\b|\b(ELSE)\s+(END_IF|END_CASE)\b'
    r'|\b(DO)\s+(END_FOR|END_WHILE)\b|\b(REPEAT)\s+(UNTIL)\b', re.I)
NEGATIVE_TIME = re.compile(r'(?<![\w])(?:T|TIME)#\s*-', re.I)
S5_FUNCTIONS = 'S_PULSE|S_PEXT|S_ODT|S_ODTS|S_OFFDT|S_CU|S_CD|S_CUD'
# at a statement's start: after ';', a label's ':', or a keyword opening a list (not after ':=')
S5_CALL_STATEMENT = re.compile(
    r'(?:^|;|:|\b(?:THEN|ELSE|DO|REPEAT|OF)\b)\s*(' + S5_FUNCTIONS + r')\s*\(', re.I | re.M)
TITLE_STRING = re.compile(r"^[ \t]*TITLE[ \t]*=[ \t]*'([^'\n]*)'", re.I | re.M)


def empty_list_problems(text):
    """An empty statement list needs a ';': "Unknown statement" (mega8, berger
    FC208/FC210). Only IF, FOR, WHILE and REPEAT; a CASE label is not checked."""
    code = mask(text)
    for found in EMPTY_LISTS.finditer(code):
        first = next(g for g in found.groups() if g)
        yield (f'line {line_of(code, found.start())}: {first.upper()} directly followed by '
               f'{found.group(0).split()[-1].upper()}, "Unknown statement", an empty list needs a ";" (mega8 FC208, FC210)')


def negative_time_problems(text):
    """A negative time literal: "Incorrect time data format" (mega8 FC206), write T#0MS - T#5S."""
    code = mask(text)
    for found in NEGATIVE_TIME.finditer(code):
        yield (f'line {line_of(code, found.start())}: negative time literal, "Incorrect time data format", '
               f'write T#0MS - T#5S (mega8 FC206)')


def s5_call_problems(text):
    """An S5 timer or counter function called as a statement: "Invalid or missing
    function type" (mega8 FC225); it is a function with a value, used in an expression."""
    code = mask(text)
    for found in S5_CALL_STATEMENT.finditer(code):
        yield (f'line {line_of(code, found.start(1))}: {found.group(1).upper()} called as a statement, '
               f'"Invalid or missing function type" (mega8 FC225)')


def data_block_header_problems(text):
    """DATA_BLOCK only: VERSION : '...' with quotes is one error without text
    (mega9 DB200; FUNCTION and FUNCTION_BLOCK need the quotes), and CODE_VERSION1
    is refused in any header (mega10 DB323)."""
    code = mask(text)
    for block in blocks(code):
        end = HEADER_END.search(block.text)
        header = block.text[:end.start() if end else len(block.text)]
        if block.kind == 'DATA_BLOCK':
            for found in re.finditer(r"^[ \t]*VERSION[ \t]*:[ \t]*'", header, re.I | re.M):
                yield (f'line {line_of(code, block.start + found.start())}: VERSION with quotes in a DATA_BLOCK, '
                       f'an error without text, write VERSION : 0.1 (mega9 DB200)')
        for found in re.finditer(r'\bCODE_VERSION1\b', header, re.I):
            yield (f'line {line_of(code, block.start + found.start())}: the attribute CODE_VERSION1, '
                   f'refused (mega10 DB323)')


def title_problems(text):
    """'$>' inside a TITLE string: "Illegal character" (mega9 FC261)."""
    code = text
    for found in TITLE_STRING.finditer(code):
        if '$>' in found.group(1):
            yield (f'line {line_of(code, found.start())}: "$>" in a TITLE string, '
                   f'"Illegal character" (mega9 FC261)')


def read(path):
    with open(path, encoding='latin-1') as f:
        return f.read()


def problems(files, copied=()):
    scl = [path for path in files if path.lower().endswith('.scl')]
    for path in scl:
        text = read(path)
        for check in (line_problems, name_problems, parameter_output_problems, body_problems,
                      narrowing_problems, attribute_name_problems, array_name_problems,
                      positional_function_problems, literal_problems, dint_literal_problems,
                      string_input_problems, string_return_problems, attribute_placement_problems,
                      header_problems, missing_function_problems, instance_declaration_problems,
                      empty_list_problems, negative_time_problems, s5_call_problems,
                      data_block_header_problems, title_problems):
            for problem in check(text):
                yield path, problem
    texts = {path: read(path) for path in scl}
    yield from omitted_output_problems(scl, texts)
    yield from instance_call_problems(scl, texts)
    yield from actual_narrowing_problems(scl, texts)
    yield from type_problems(scl, texts)
    yield from library_collision_problems(scl, texts, copied)
    yield from order_problems(scl)
    sources = [path for path in files if path.lower().endswith(('.scl', '.awl'))]
    yield from db_problems(
        scl, {path: strip_strings(strip_comments(read(path))) for path in sources}, copied)


def main():
    if len(sys.argv) < 2 or sys.argv[1] in ('-h', '--help'):
        print(__doc__.strip())
        return 0 if len(sys.argv) > 1 else 2
    args = sys.argv[1:]
    copied = set()
    if args[:1] == ['--copied']:
        if len(args) < 2:
            print('--copied wants the copy list', file=sys.stderr)
            return 2
        copied, args = copied_blocks(args[1]), args[2:]
    found = list(problems(args, copied))
    for path, problem in found:
        print(f'{path}: {problem}')
    return 1 if found else 0


if __name__ == '__main__':
    sys.exit(main())
