#!/usr/bin/env python3
"""Tests of source_gate.py itself: the parser, the normalizations and what is kept apart, and
one run with a fake sclbench. Run: python3 -I tools/test_source_gate.py"""
import importlib.util, json, os, stat, sys, tempfile, unittest

sys.dont_write_bytecode = True  # no __pycache__ beside the gate

spec = importlib.util.spec_from_file_location('source_gate', os.path.join(os.path.dirname(__file__), 'source_gate.py'))
sg = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sg)


def fc(body, decls='VAR_INPUT\n  a : INT;\n  b : INT;\nEND_VAR\nVAR_TEMP\n  t : INT;\nEND_VAR', pragma='', ret='INT'):
    return f'{pragma}FUNCTION FC1 : {ret}\n{decls}\nBEGIN\n{body}\nEND_FUNCTION\n'


# (what), source body, lifted body, verdict
BODIES = [
    ('whitespace, case, comments', 't := a+b;', 't  :=  A + (* c *) B; // x', 'same'),
    ('redundant parentheses', 't := (a * b) + a;', 't := a * b + a;', 'same'),
    ('grouping is kept', 't := a + (b + a);', 't := a + b + a;', 'differs'),
    ('AND symbol', 'IF a > 1 & b > 1 THEN t := 1; END_IF;', 'IF a > 1 AND b > 1 THEN t := 1; END_IF;', 'same'),
    ('precedence of AND over OR', 'IF a > 1 OR (b > 1 AND a > 2) THEN t := 1; END_IF;',
     'IF a > 1 OR b > 1 AND a > 2 THEN t := 1; END_IF;', 'same'),
    ('precedence the other way', 'IF (a > 1 OR b > 1) AND a > 2 THEN t := 1; END_IF;',
     'IF a > 1 OR b > 1 AND a > 2 THEN t := 1; END_IF;', 'differs'),
    ('double NOT', 'IF NOT (NOT (a > 1)) THEN t := 1; END_IF;', 'IF NOT NOT (a > 1) THEN t := 1; END_IF;', 'same'),
    ('operands swapped', 't := a * b;', 't := b * a;', 'differs'),
    ('radix literal', 't := 16#10;', 't := 16;', 'same'),
    ('leading zeros', 't := 007;', 't := 7;', 'same'),
    ('real spelling', 'r := 1.0;', 'r := 1.00E0;', 'same'),
    ('real value', 'r := 1.5;', 'r := 1.50001;', 'differs'),
    ('time units', 'tm := T#1m;', 'tm := T#60s;', 'same'),
    ('time days', 'tm := T#1d2h;', 'tm := T#26h;', 'same'),
    ('hex case and zeros of W#', 'w := W#16#00F0;', 'w := W#16#f0;', 'same'),
    ('typed literal is not the number', 'd := DINT#3;', 'd := 3;', 'differs'),
    ('L# is not a number', 'd := L#5;', 'd := 5;', 'differs'),
    ('B# is not W#', 'w := B#16#5;', 'w := W#16#5;', 'differs'),
    ('S5 time is kept as written', 'w := S5T#1s500ms;', 'w := S5T#1500ms;', 'differs'),
    ('string text', "s := 'a$$b';", "s := 'a$$c';", 'differs'),
    ('negative literal', 't := -5;', 't := (-5);', 'same'),
    ('ELSIF is not ELSE IF', 'IF a > 1 THEN t := 1; ELSIF a > 2 THEN t := 2; END_IF;',
     'IF a > 1 THEN t := 1; ELSE IF a > 2 THEN t := 2; END_IF; END_IF;', 'differs'),
    ('CASE labels and ranges', 'CASE a OF 1, 3..5: t := 1; 7: t := 2; ELSE t := 0; END_CASE;',
     'CASE a OF\n 1, 3..5:\n  t := 1;\n 7: t := 2;\n ELSE t := 0;\n END_CASE;', 'same'),
    ('CASE range changed', 'CASE a OF 1, 3..5: t := 1; END_CASE;', 'CASE a OF 1, 3..6: t := 1; END_CASE;', 'differs'),
    ('FOR with BY', 'FOR t := 1 TO 9 BY 2 DO b := t; END_FOR;', 'for t := 1 to 9 by 2 do b := t; end_for;', 'same'),
    ('FOR step dropped', 'FOR t := 1 TO 9 BY 1 DO b := t; END_FOR;', 'FOR t := 1 TO 9 DO b := t; END_FOR;', 'differs'),
    ('WHILE and REPEAT', 'WHILE a < 3 DO a := a + 1; END_WHILE; REPEAT b := b + 1; UNTIL b > 2 END_REPEAT;',
     'WHILE a < 3 DO\n a := a + 1;\nEND_WHILE;\nREPEAT\n b := b + 1;\nUNTIL b > 2\nEND_REPEAT;', 'same'),
    ('EXIT CONTINUE RETURN', 'WHILE a < 3 DO IF b = 1 THEN EXIT; ELSE CONTINUE; END_IF; END_WHILE; RETURN;',
     'WHILE a < 3 DO IF b = 1 THEN EXIT; ELSE CONTINUE; END_IF; END_WHILE; RETURN;', 'same'),
    ('call with formal parameters', 'FC2(x := a, y := b);', 'fc2(X := a, Y := b);', 'same'),
    ('call parameter order', 'FC2(x := a, y := b);', 'FC2(y := b, x := a);', 'differs'),
    ('function call in an expression', 't := ABS(a) + MAX(a, b);', 't := ABS(a) + MAX(a, b);', 'same'),
    ('indexes and members', 'arr[a, 2].m := s.x[b];', 'ARR[a, 2].M := S.X[b];', 'same'),
    ('absolute address and DB access', 'DB1.DBX0.1 := M0.0; t := DB2.DBW4;', 'DB1.DBX0.1 := M0.0; t := DB2.DBW4;', 'same'),
    ('a different absolute address', 'DB1.DBX0.1 := TRUE;', 'DB1.DBX0.2 := TRUE;', 'differs'),
    ('quoted symbol is not a bare name', 't := "x";', 't := x;', 'differs'),
    ('local prefix is kept', 't := #a;', 't := a;', 'differs'),
    ('call result accessed', 'WORD_TO_BLOCK_DB(w).DW[a] := W#16#FFFF;', 'WORD_TO_BLOCK_DB(w).DW[a] := W#16#FFFF;', 'same'),
    ('GOTO on a user label', 'GOTO l1; t := 1; l1: t := 2;', 'GOTO l1; t := 1; l1: t := 2;', 'same'),
    ('empty statement is kept', 't := 1;;', 't := 1;', 'differs'),
]

BLOCKS = [
    ('declared name case', 'VAR_INPUT\n  Aa : INT;\nEND_VAR', 'VAR_INPUT\n  aa : INT;\nEND_VAR', 'differs'),
    ('declared name case, same text', 'VAR_INPUT\n  Aa : INT;\nEND_VAR', 'VAR_INPUT\n  Aa : INT;\nEND_VAR', 'same'),
    ('declaration order', 'VAR_INPUT\n a : INT;\n b : INT;\nEND_VAR', 'VAR_INPUT\n b : INT;\n a : INT;\nEND_VAR', 'differs'),
    ('names listed together', 'VAR_INPUT\n a, b : INT;\nEND_VAR', 'VAR_INPUT\n a : INT;\n b : INT;\nEND_VAR', 'differs'),
    ('types', 'VAR_INPUT\n a : INT;\nEND_VAR', 'VAR_INPUT\n a : DINT;\nEND_VAR', 'differs'),
    ('initial value', 'VAR\n a : INT := 5;\nEND_VAR', 'VAR\n a : INT := 6;\nEND_VAR', 'differs'),
    ('array and string types', 'VAR\n a : ARRAY[1..3, 0..1] OF STRING[8];\nEND_VAR',
     'var\n a : array[1..3,0..1] of string[8];\nend_var', 'same'),
    ('array bounds', 'VAR\n a : ARRAY[1..3] OF INT;\nEND_VAR', 'VAR\n a : ARRAY[1..4] OF INT;\nEND_VAR', 'differs'),
    ('array initial lists', 'VAR\n a : ARRAY[1..3] OF INT := 1, 2, 3;\nEND_VAR', 'VAR\n a : ARRAY[1..3] OF INT := 1, 2, 3;\nEND_VAR', 'same'),
    ('bracketed list is not the bare one', 'VAR\n a : ARRAY[1..3] OF INT := [1, 2, 3];\nEND_VAR',
     'VAR\n a : ARRAY[1..3] OF INT := 1, 2, 3;\nEND_VAR', 'differs'),
    ('repeat factor', 'VAR\n a : ARRAY[1..9] OF INT := 3(1), 6(2);\nEND_VAR', 'VAR\n a : ARRAY[1..9] OF INT := 3(1), 6(2);\nEND_VAR', 'same'),
    ('struct', 'VAR\n s : STRUCT\n  x : INT;\n  y : REAL;\n END_STRUCT;\nEND_VAR',
     'VAR\n s : STRUCT\n x : INT;\n y : REAL;\n END_STRUCT;\nEND_VAR', 'same'),
    ('struct member order', 'VAR\n s : STRUCT\n  x : INT;\n  y : REAL;\n END_STRUCT;\nEND_VAR',
     'VAR\n s : STRUCT\n y : REAL;\n x : INT;\n END_STRUCT;\nEND_VAR', 'differs'),
    ('section kind', 'VAR_INPUT\n a : INT;\nEND_VAR', 'VAR_IN_OUT\n a : INT;\nEND_VAR', 'differs'),
    ('section order', 'VAR_IN_OUT\n s : INT;\nEND_VAR\nVAR_OUTPUT\n r : INT;\nEND_VAR', 'VAR_OUTPUT\n r : INT;\nEND_VAR\nVAR_IN_OUT\n s : INT;\nEND_VAR', 'same'),
    ('member order in a section', 'VAR_INPUT\n a : INT;\n b : INT;\nEND_VAR', 'VAR_INPUT\n b : INT;\n a : INT;\nEND_VAR', 'differs'),
    ('constants and labels', 'CONST\n k := 3;\nEND_CONST\nLABEL\n l1;\nEND_LABEL', 'CONST\n k := 3;\nEND_CONST\nLABEL\n l1;\nEND_LABEL', 'same'),
]

class Verdicts(unittest.TestCase):
    def check(self, label, source, lifted, want):
        got, detail = sg.compare_texts(source, lifted)
        self.assertEqual(got, want, f'{label}: {detail}')

    def test_bodies(self):
        decls = ('VAR_INPUT\n  a : INT;\n  b : INT;\n  arr : ARRAY[1..3, 1..3] OF INT;\nEND_VAR\n'
                 'VAR_TEMP\n  t : INT;\n  r : REAL;\n  tm : TIME;\n  w : WORD;\n  d : DINT;\n  s : STRING[8];\nEND_VAR\n'
                 'LABEL\n  l1;\nEND_LABEL')
        for label, source, lifted, want in BODIES:
            with self.subTest(label):
                self.check(label, fc(source, decls), fc(lifted, decls), want)

    def test_labels_are_compared_by_order_of_appearance(self):
        # oracle lgoto1204 FC33016: the source's `retry` is A000 in the block
        decl = lambda name: 'VAR_TEMP\n  t : INT;\nEND_VAR\nLABEL\n  %s;\nEND_LABEL' % name
        body = '%s: t := 1;\n  IF a > 1 THEN GOTO %s; END_IF;'
        for label, lifted, want in [
                ('renamed', 'a000', 'same'),
                ('upper case', 'A000', 'same')]:
            with self.subTest(label):
                self.assertEqual(sg.compare_texts(fc(body % ('retry', 'retry'), decl('retry')),
                                                  fc(body % (lifted, lifted), decl(lifted)))[0], want)
        moved = 'IF a > 1 THEN GOTO a000; END_IF;\n  a000: t := 1;'
        self.assertEqual(sg.compare_texts(fc(body % ('retry', 'retry'), decl('retry')),
                                          fc(moved, decl('a000')))[0], 'differs')

    def test_declarations(self):
        for label, source, lifted, want in BLOCKS:
            with self.subTest(label):
                self.check(label, fc('a := 1;', source), fc('a := 1;', lifted), want)

    def test_options_default_and_explicit(self):
        full = "{Scl_OptimizeObjectCode:='y'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='n'}\n"
        self.check('all defaults spelled out', fc('t := 1;', pragma=full), fc('t := 1;'), 'same')
        self.check('one option', fc('t := 1;', pragma="{Scl_CreateDebugInfo:='y'}\n"), fc('t := 1;'), 'differs')
        self.check('OK flag', fc('t := 1;', pragma="{Scl_SetOKFlag:='y'}\n"), fc('t := 1;'), 'differs')
        self.check('optimize', fc('t := 1;', pragma="{Scl_OptimizeObjectCode:='n'}\n"), fc('t := 1;'), 'differs')

    def test_monitor_limits_matter_only_with_an_index(self):
        yes = "{Scl_MonitorArrayLimits:='y'}\n"
        decls = 'VAR_INPUT\n  a : INT;\n  arr : ARRAY[1..3] OF INT;\nEND_VAR\nVAR_TEMP\n  t : INT;\nEND_VAR'
        self.check('no index', fc('t := a;', decls, yes), fc('t := a;', decls), 'same')
        self.check('an index', fc('t := arr[a];', decls, yes), fc('t := arr[a];', decls), 'differs')
        self.check('an index, equal options', fc('t := arr[a];', decls, yes), fc('t := arr[a];', decls, yes), 'same')

    def test_header(self):
        self.check('return type', fc('t := 1;', ret='INT'), fc('t := 1;', ret='DINT'), 'differs')
        self.check('title', fc('t := 1;').replace('FUNCTION FC1 : INT', 'FUNCTION FC1 : INT\nTITLE = x'),
                   fc('t := 1;'), 'differs')
        self.check('block number', fc('t := 1;'), fc('t := 1;').replace('FC1', 'FC2'), 'nosource')

    def test_begin_is_optional(self):
        a = 'FUNCTION_BLOCK FB1\nVAR\n x : INT;\nEND_VAR\nx := 1;\nEND_FUNCTION_BLOCK\n'
        b = a.replace('END_VAR\n', 'END_VAR\nBEGIN\n')
        self.check('BEGIN', a, b, 'same')

    def test_unparsed(self):
        self.check('garbage in the lifted text', fc('t := 1;'), fc('t := := 1;'), 'unparsed')
        self.check('garbage in the source', fc('t := 1 +;'), fc('t := 1;'), 'unparsed')

    def test_nosource_and_other_blocks(self):
        sources = sg.parse_source('DATA_BLOCK DB1\nSTRUCT\n x : INT;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n' + fc('t := 1;'))
        self.assertEqual(list(sources), ['fc1'])  # the DB is not a block to compare
        self.assertEqual(sg.verdict(sources, sg.parse_source(fc('t := 1;')), 'fb9')[0], 'unparsed')
        self.assertEqual(sg.verdict({}, sg.parse_source(fc('t := 1;')), 'fc1')[0], 'nosource')

    def test_two_sources_of_one_block(self):
        text = fc('t := 1;') + fc('t := 2;')
        self.assertEqual(sg.parse_source(text)['fc1'][0], 'ambiguous')
        sources = sg.parse_source(text)
        self.assertEqual(sg.verdict(sources, sg.parse_source(fc('t := 1;')), 'fc1')[0], 'unparsed')

    def test_first_difference_names_the_place(self):
        got, detail = sg.compare_texts(fc('t := 1;\nt := a + b;'), fc('t := 1;\nt := a + a;'))
        self.assertEqual(got, 'differs')
        d = json.loads(detail)
        self.assertEqual((d['path'].split('/')[:2], d['source'], d['lifted']), (['block', 'body[1]'], 'b', 'a'))

    def test_assumptions_are_off_by_default(self):
        self.assertEqual(sg.ASSUME, set())
        self.assertEqual(sg.assumed(('lit', 'dint', '3')), ('lit', 'dint', '3'))
        sg.ASSUME.add('dint-lit')
        try:
            self.assertEqual(sg.assumed(('lit', 'dint', '3')), ('int', 3))
            self.assertEqual(sg.assumed(('lit', 'w', '3')), ('lit', 'w', '3'))
        finally:
            sg.ASSUME.clear()


FAKE = '''#!{python}
import os, sys
out = sys.argv[sys.argv.index('--out') + 1]
os.makedirs(out, exist_ok=True)
for name, status, text in {blocks!r}:
    print(f'{{name}}\\t{{status}}')
    if status == 'lifted':
        with open(os.path.join(out, name + '.scl'), 'w') as f:
            f.write(text)
'''


class Run(unittest.TestCase):
    def test_run_and_cross_with_a_recompile_log(self):
        with tempfile.TemporaryDirectory() as d:
            root = os.path.join(d, 'oracle')
            os.makedirs(os.path.join(root, 'lift1'))
            os.makedirs(os.path.join(d, 'lift1'))
            for name, body in (('1_FC1', 't := a;'), ('1_FC2', 't := b;'), ('1_FC3', 't := a;')):
                with open(os.path.join(d, 'lift1', name + '.scl'), 'w') as f:
                    f.write(fc(body).replace('FC1', name[2:]))
            blocks = [('FC1', 'lifted', fc('t := a;')),
                      ('FC2', 'lifted', fc('t := a;').replace('FC1', 'FC2')),
                      ('FC3', 'unsupported\tFoldedFunction at byte 4', ''),
                      ('FC4', 'lifted', fc('t := a;').replace('FC1', 'FC4'))]
            fake = os.path.join(d, 'fake')
            with open(fake, 'w') as f:
                f.write(FAKE.format(python=sys.executable, blocks=blocks))
            os.chmod(fake, os.stat(fake).st_mode | stat.S_IEXEC)
            rows = sg.run_one(fake, 'lift1', os.path.join(root, 'lift1'), os.path.join(d, 'lift1'),
                              os.path.join(d, 'work'))
            self.assertEqual({k: v[0] for k, v in rows.items()},
                             {'FC1': 'same', 'FC2': 'differs', 'FC3': 'unsupported', 'FC4': 'nosource'})
            log = os.path.join(d, 'log.txt')
            with open(log, 'w') as f:
                f.write('-> oracle/x\nFC1\tlift1\tEQUIV MC5CODE\nFC2\tlift1\tequal\nFC2\tlift1\tflipped debug=y: DIFF MC5CODE\n'
                        'FC3\tlift1\tunsupported StagedConversion\ntotal\t1\n')
            known = sg.read_recompile([log])
            self.assertEqual(known, {('lift1', 'FC1'): 'EQUIV', ('lift1', 'FC2'): 'equal', ('lift1', 'FC3'): 'unsupported'})
            table, bad = sg.cross({'lift1': rows}, known)
            self.assertEqual(bad, [('lift1', 'FC1', 'EQUIV')])  # a same on an EQUIV block: too loose
            self.assertEqual(table[('differs', 'equal')], 1)

    def test_div_equals_slash_not_mod(self):
        self.assertEqual(sg.compare_texts(fc('t := a DIV b;'), fc('t := a / b;'))[0], 'same')
        self.assertEqual(sg.compare_texts(fc('t := a DIV b;'), fc('t := a MOD b;'))[0], 'differs')

    UDTS = ('TYPE UDT10\nSTRUCT p : INT; q : REAL; END_STRUCT\nEND_TYPE\n'
            'TYPE UDT11\nSTRUCT n : INT; in1 : UDT10; END_STRUCT\nEND_TYPE\n')

    def udt_verdict(self, source_decl, lifted_decl, types=UDTS):
        def block(decl):
            return fc('t := a;', decls=f'VAR_TEMP\n  {decl}\n  t : INT;\nEND_VAR')
        sources = sg.parse_source(types + block(source_decl))
        return sg.verdict(sources, sg.parse_source(block(lifted_decl)), 'fc1')[0]

    def test_udt_is_its_expansion_when_the_run_defines_it(self):
        flat = 'STRUCT p : INT; q : REAL; END_STRUCT'
        self.assertEqual(self.udt_verdict('u : UDT10;', f'u : {flat};'), 'same')
        self.assertEqual(self.udt_verdict('u : ARRAY[1..2] OF UDT10;', f'u : ARRAY[1..2] OF {flat};'), 'same')
        nested = 'STRUCT n : INT; in1 : STRUCT p : INT; q : REAL; END_STRUCT; END_STRUCT'
        self.assertEqual(self.udt_verdict('u : ARRAY[1..2] OF UDT11;', f'u : ARRAY[1..2] OF {nested};'), 'same')

    def test_udt_expansion_still_compares_members(self):
        other = 'STRUCT p : INT; q : INT; END_STRUCT'
        self.assertEqual(self.udt_verdict('u : UDT10;', f'u : {other};'), 'differs')
        self.assertEqual(self.udt_verdict('u : UDT10;', 'u : UDT10;'), 'same')

    def test_udt_the_run_lacks_stays_a_difference(self):
        flat = 'STRUCT p : INT; q : REAL; END_STRUCT'
        self.assertEqual(self.udt_verdict('u : UDT10;', f'u : {flat};', types=''), 'differs')

    def test_in_out_string_capacity_is_254(self):
        def verdict(section, source_cap, lifted_cap):
            block = lambda cap: fc('t := a;', decls=f'{section}\n  s : STRING[{cap}];\nEND_VAR')
            return sg.compare_texts(block(source_cap), block(lifted_cap))[0]
        self.assertEqual(verdict('VAR_IN_OUT', 10, 254), 'same')
        self.assertEqual(verdict('VAR_IN_OUT', 1, 254), 'same')
        for section in ('VAR_TEMP',):
            self.assertEqual(verdict(section, 10, 254), 'differs', section)

    def test_in_out_array_and_struct_strings_stay_strict(self):
        def verdict(ty, source_cap):
            block = lambda cap: fc('t := a;', decls=f'VAR_IN_OUT\n  s : {ty.format(cap)};\nEND_VAR')
            return sg.compare_texts(block(source_cap), block(254))[0]
        self.assertEqual(verdict('ARRAY[1..2] OF STRING[{}]', 10), 'differs')
        self.assertEqual(verdict('STRUCT m : STRING[{}]; END_STRUCT', 10), 'differs')

    def test_constant_fold_and_div_one(self):
        self.assertEqual(sg.compare_texts(fc('t := 7 MOD 3;'), fc('t := 1;'))[0], 'same')
        self.assertEqual(sg.compare_texts(fc('t := 7 / 3;'), fc('t := 2;'))[0], 'same')
        self.assertEqual(sg.compare_texts(fc('t := 7 DIV 3;'), fc('t := 2;'))[0], 'same')
        self.assertEqual(sg.compare_texts(fc('t := -7 / 3;'), fc('t := -2;'))[0], 'same')
        self.assertEqual(sg.compare_texts(fc('t := 2 + 3 * 4 - 1;'), fc('t := 13;'))[0], 'same')
        self.assertEqual(sg.compare_texts(fc('t := 7.0 / 2.0;'), fc('t := 3.5;'))[0], 'differs')
        self.assertEqual(sg.compare_texts(fc('t := a / 1;'), fc('t := a;'))[0], 'same')
        self.assertEqual(sg.compare_texts(fc('t := a DIV 1;'), fc('t := a;'))[0], 'same')

    def test_fc_param_strings_and_merged_sections(self):
        self.assertEqual(sg.compare_texts(
            fc('t := a;', decls='VAR_INPUT\n  s : STRING[12];\nEND_VAR'),
            fc('t := a;', decls='VAR_INPUT\n  s : STRING[254];\nEND_VAR'))[0], 'same')
        self.assertEqual(sg.compare_texts(
            fc('t := a;', decls='VAR_OUTPUT\n  s : STRING[12];\nEND_VAR'),
            fc('t := a;', decls='VAR_OUTPUT\n  s : STRING[254];\nEND_VAR'))[0], 'same')
        fb = lambda cap: f'FUNCTION_BLOCK FB1\nVAR_INPUT\n  s : STRING[{cap}];\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n'
        self.assertEqual(sg.compare_texts(fb(12), fb(254))[0], 'differs')
        self.assertEqual(sg.compare_texts(
            fc('t := a;', decls='VAR_INPUT\n  x : INT;\nEND_VAR\nVAR_INPUT\n  y : INT;\nEND_VAR'),
            fc('t := a;', decls='VAR_INPUT\n  x : INT;\n  y : INT;\nEND_VAR'))[0], 'same')

    def test_nested_block_comments(self):
        rows = [
            ('a (* b (* c *) d *) e', [('id', 'a', 1), ('id', 'e', 1)]),
            ('a (* // *)\n*) b', [('id', 'a', 1), ('id', 'b', 2)]),
            ("a (* '(*' *) *) b", [('id', 'a', 1), ('id', 'b', 1)]),
            ("a '(*' (* x *) b", [('id', 'a', 1), ('str', "'(*'", 1), ('id', 'b', 1)]),
            ('a // (*\nb', [('id', 'a', 1), ('id', 'b', 2)]),
            ('a (*) b', [('id', 'a', 1), ('id', 'b', 1)]),
            # lq46a: inside a comment `(*)` opens a level
            ('a (* (*) *) b *) c', [('id', 'a', 1), ('id', 'c', 1)]),
            ('a (* (**) *) b', [('id', 'a', 1), ('id', 'b', 1)]),
        ]
        for source, expected in rows:
            with self.subTest(source=source):
                self.assertEqual(sg.lex(source), expected)


if __name__ == '__main__':
    unittest.main()
