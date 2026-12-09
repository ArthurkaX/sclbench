#!/usr/bin/env python3
"""Tests of scl_lint.py on synthetic sources: python3 -I tools/test_scl_lint.py"""
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import scl_lint  # noqa: E402

FC = """FUNCTION FC20900 : VOID
VAR_INPUT
  {name} : INT;
END_VAR
BEGIN
END_FUNCTION
"""


class Lint(unittest.TestCase):
    def lint(self, sources):
        with tempfile.TemporaryDirectory() as root:
            paths = []
            for name, text in sources.items():
                path = os.path.join(root, name)
                with open(path, 'w', encoding='latin-1') as f:
                    f.write(text)
                paths.append(path)
            return [problem for _, problem in scl_lint.problems(sorted(paths))]

    def test_names(self):
        rows = [
            ('level', 0), ('t2', 1), ('C1', 1), ('pi', 1), ('pq', 1),
            ('by', 1), ('sel', 1),
            # SCL's operators: `or : REAL;` is `E: Identifier missing or invalid`
            # and the block is dropped (oracle pr1123u, eight sources)
            ('or', 1), ('and', 1), ('not', 1), ('xor', 1), ('mod', 1),
            # compiled in the oracle runs
            ('q', 0), ('da', 0), ('dw', 0), ('m1', 0), ('z1', 0), ('pad1', 0),
            # an operator's name with a suffix is no operator
            ('order', 0), ('modul', 0), ('nothing', 0),
        ]
        for name, count in rows:
            with self.subTest(name=name):
                self.assertEqual(len(self.lint({'a.scl': FC.format(name=name)})), count)

    def test_block_kinds_bare_are_refused_in_every_section(self):
        """The nine block kinds in any case are "Not a proper usage of the
        predefined name"; an area's letters without digits compile (lq42a, lq42b)."""
        kinds = ['DB', 'DI', 'FB', 'FC', 'OB', 'SDB', 'SFB', 'SFC', 'UDT', 'Db', 'ob', 'Sfc']
        areas = ['I', 'Q', 'M', 'T', 'C', 'Z', 'EB', 'AW', 'PEW', 'DBX', 'DBW', 'DIX', 'DID', 'VAT',
                 'Id', 'Ab', 'Ex', 'Mx', 'Ib', 'BR', 'STW']
        sections = {
            'input': FC.replace('{name}', '@'),
            'list': FC.replace('{name}', '@, level'),
            'member': FC.replace('{name}', 's : STRUCT @ : INT; END_STRUCT; x'),
            'db': 'DATA_BLOCK DB60230\nSTRUCT\n  @ : INT;\nEND_STRUCT;\nBEGIN\nEND_DATA_BLOCK\n',
            'udt': 'TYPE UDT60230\nSTRUCT\n  @ : INT;\nEND_STRUCT;\nEND_TYPE\n',
        }
        for section, source in sections.items():
            for name in kinds + areas:
                with self.subTest(section=section, name=name):
                    found = self.lint({'a.scl': source.replace('@', name)})
                    self.assertEqual(len(found), 1 if name in kinds else 0, found)
                    for problem in found:
                        self.assertIn(f'name `{name}` reads as an address or keyword', problem)

    def test_a_parameter_type_as_a_var_output(self):
        """`BLOCK_DB` is a VAR_INPUT type but not a VAR_OUTPUT one (oracle
        pr1123u: ten sources declared one as an output and all ten gave no
        block; FC23661 declares the same type as an input and compiled)."""
        rows = [
            # section, declaration, problems
            ('VAR_OUTPUT', 'odb : BLOCK_DB', 1),
            ('VAR_OUTPUT', 'p : POINTER', 1),
            ('VAR_OUTPUT', 'a : ANY', 1),
            # the same types are fine as inputs and in-outs
            ('VAR_INPUT', 'xdb : BLOCK_DB', 0),
            ('VAR_IN_OUT', 'xdb : BLOCK_DB', 0),
            ('VAR_INPUT', 'p : POINTER', 0),
            # and an ordinary type as an output is the normal case
            ('VAR_OUTPUT', 'n : INT', 0),
            ('VAR_OUTPUT', 'r : REAL', 0),
        ]
        for section, declared, count in rows:
            with self.subTest(section=section, declared=declared):
                text = ('FUNCTION FC20901 : VOID\nVAR_INPUT\n  x : INT;\nEND_VAR\n'
                        f'{section}\n  {declared};\nEND_VAR\nBEGIN\nEND_FUNCTION\n')
                self.assertEqual(len(self.lint({'a.scl': text})), count)

    def test_struct_members_on_one_line(self):
        text = FC.format(name='over : STRUCT c1 : CHAR; level : CHAR; END_STRUCT')
        self.assertEqual(self.lint({'a.scl': text}), ['line 3: name `c1` reads as an address or keyword'])

    def test_names_of_views_and_of_an_array_of_structs(self):
        """An AT view's own name (lift119 `by AT t`, lift419 `db4 AT d`: no block)
        and the first member of an `ARRAY .. OF STRUCT`."""
        rows = ['t : DWORD;\n  db4 AT t : ARRAY[0..3] OF BYTE', 'a : ARRAY[1..2] OF STRUCT\n    c1 : CHAR;\n  END_STRUCT']
        for declared, name in zip(rows, ['db4', 'c1']):
            with self.subTest(name=name):
                found = self.lint({'a.scl': f'FUNCTION FC20900 : VOID\nVAR_TEMP\n  {declared};\nEND_VAR\nBEGIN\nEND_FUNCTION\n'})
                self.assertEqual(found, [f'line 4: name `{name}` reads as an address or keyword'])

    def test_comments_and_db_members(self):
        commented = FC.format(name='level') + '(* t1 : INT; *)\n// c2 : INT;\n'
        db = 'DATA_BLOCK DB20901\nSTRUCT\n  sel : INT;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n'
        self.assertEqual(self.lint({'a.scl': commented, 'b.scl': db}), [])

    def test_line_length(self):
        long = FC.format(name='level') + '// ' + 'x' * 251 + '\n'
        self.assertEqual(self.lint({'a.scl': long}), [])
        self.assertEqual(self.lint({'a.scl': long.replace('// ', '// x')}),
                         ['line 7: 255 characters (the oracle compiles up to 254)'])

    def test_order(self):
        caller = 'FUNCTION FC20902 : VOID\nBEGIN\n  FC20903();\nEND_FUNCTION\n'
        callee = 'FUNCTION FC20903 : VOID\nBEGIN\nEND_FUNCTION\n'
        self.assertEqual(self.lint({'a.scl': caller, 'b.scl': callee}),
                         ['names FC20903, defined in b.scl that compiles later'])
        self.assertEqual(self.lint({'b.scl': caller, 'a.scl': callee}), [])

    def test_order_asks_for_a_db_only_when_it_is_not_reached_by_address(self):
        """An absolute access compiles without the DB (holdout C, DB210), in the
        order check and in the one of a DB no file defines."""
        fc = 'FUNCTION FC20907 : VOID\nVAR_TEMP\n  x : INT; i : INT;\nEND_VAR\nBEGIN\n  {};\nEND_FUNCTION\n'
        db = 'DATA_BLOCK DB210\nSTRUCT\n  gbyte : BYTE;\nEND_STRUCT;\nBEGIN\nEND_DATA_BLOCK\n'
        absolute = ['x := DB210.DBX0.0', 'x := DB210.DBB1', 'x := DB210.DBW4', 'x := DB210.DBD2',
                    'x := DB210.DX[i, 0]', 'x := DB210.DB[i]', 'DB210.DW[i] := x', 'x := DB210.DD[i]',
                    'x := DB210.DX0.1', 'x := DB210.DW4', 'x := db210.dbw4']
        symbolic = ['x := DB210.gbyte', 'x := DB210.dwell', 'x := DB210.dw_1',
                    'FC1(d := DB210)', 'x := DB210.DBW4 + DB210.gbyte', 'x := DB210.DW[DB210.gbyte]']
        for statement in absolute + symbolic:
            with self.subTest(statement=statement):
                needs = statement in symbolic
                later = self.lint({'a.scl': fc.format(statement), 'b.scl': db})
                self.assertEqual(later, ['names DB210, defined in b.scl that compiles later'] if needs else [])
                alone = self.lint({'a.scl': fc.format(statement)})
                # a DB passed whole names no member
                member = needs and statement != 'FC1(d := DB210)'
                self.assertEqual(len(alone), int(member), alone)

    def test_input_assigned(self):
        fc = 'FUNCTION FC20904 : VOID\nVAR_INPUT\n  kn : DINT;\nEND_VAR\nVAR_IN_OUT\n  ko : DINT;\nEND_VAR\nBEGIN\n{body}\nEND_FUNCTION\n'
        rows = [
            ('  kn := kn - kn;', ['line 9: `kn` is a VAR_INPUT of FC20904, SCL does not assign it']),
            ('  ko := kn - kn;', []),
            # a formal parameter of a call, a member, a string
            ('  FC20905(kn := 1);', []),
            ("  ko := 1; // kn := 2\n  s.kn := 3; c := 'kn := 4';", []),
        ]
        callee = 'FUNCTION FC20905 : VOID\nVAR_INPUT\n  kn : DINT;\nEND_VAR\nBEGIN\nEND_FUNCTION\n'
        for body, expected in rows:
            with self.subTest(body=body):
                self.assertEqual(self.lint({'a.scl': callee, 'b.scl': fc.format(body=body)}), expected)
        # an FB's input is a member of its instance: lift77 FB2780 compiled
        fb = fc.replace('FUNCTION FC20904 : VOID', 'FUNCTION_BLOCK FB20904').replace('END_FUNCTION', 'END_FUNCTION_BLOCK')
        self.assertEqual(self.lint({'b.scl': fb.format(body='  kn := 1;')}), [])

    def test_self_call(self):
        fc = 'FUNCTION FC20906 : INT\nVAR_INPUT\n  a : INT;\nEND_VAR\nBEGIN\n  FC20906 := {call};\nEND_FUNCTION\n'
        self.assertEqual(self.lint({'a.scl': fc.format(call='FC20906(a := a)')}),
                         ['line 6: FC20906 calls itself, SCL does not compile it'])
        self.assertEqual(self.lint({'a.scl': fc.format(call='a')}), [])

    def test_narrowing_function_into_int(self):
        # lift94 FC3000 and FC3008 are the run's only `INT := ROUND(..)`
        # sources and its only two with no block; pr1123f FC23145 repeated
        # it. `ABS` into an INT compiles (lift529 FC13036), so the rule is
        # the function, not the target's width.
        fc = 'FUNCTION FC20908 : VOID\nVAR_INPUT\n  r : REAL;\nEND_VAR\nVAR_OUTPUT\n  {target} : {ty};\nEND_VAR\nBEGIN\n  {target} := {call};\nEND_FUNCTION\n'
        rows = [
            ({'target': 'n', 'ty': 'INT', 'call': 'ROUND(r)'},
             ['line 9: `n` is an INT, ROUND returns a DINT SCL does not narrow']),
            ({'target': 'n', 'ty': 'INT', 'call': 'TRUNC(r)'},
             ['line 9: `n` is an INT, TRUNC returns a DINT SCL does not narrow']),
            ({'target': 'd', 'ty': 'DINT', 'call': 'ROUND(r)'}, []),
            ({'target': 'x', 'ty': 'INT', 'call': 'ABS(r)'}, []),
        ]
        for row, expected in rows:
            with self.subTest(row=row):
                self.assertEqual(self.lint({'a.scl': fc.format(**row)}), expected)

    def test_call_without_a_var_output(self):
        # lift443's five callers of FC10350 that leave out `q` are that
        # run's only five blocks=0; FC10355, naming it, compiled. pr1123f
        # FC23144 and FC23146 repeated it.
        callee = ('FUNCTION FC20910 : INT\nVAR_INPUT\n  a : INT;\nEND_VAR\n'
                  'VAR_OUTPUT\n  q : INT;\nEND_VAR\nVAR_IN_OUT\n  io : INT;\nEND_VAR\n'
                  'BEGIN\n  q := a;\n  FC20910 := a;\nEND_FUNCTION\n')
        caller = 'FUNCTION FC20911 : VOID\nVAR_INPUT\n  m : INT;\nEND_VAR\nVAR_OUTPUT\n  o : INT;\nEND_VAR\nVAR_IN_OUT\n  n : INT;\nEND_VAR\nBEGIN\n  o := {call};\nEND_FUNCTION\n'
        rows = [
            ('FC20910(a := m, io := n)', True),
            ('FC20910(a := m, q := o, io := n)', False),
            # positional or empty actuals name no formal: no rule
            ('FC20910(m, o, n)', False),
        ]
        for call, flagged in rows:
            with self.subTest(call=call):
                found = self.lint({'a.scl': callee, 'b.scl': caller.format(call=call)})
                self.assertEqual(any('VAR_OUTPUT' in problem for problem in found), flagged, found)

    def test_struct_var_output_is_one_formal(self):
        # a STRUCT output's members are no formals: `r := t` passes it whole
        # and compiled (lift807: all nine blocks)
        callee = ('FUNCTION FC20912 : VOID\nVAR_INPUT\n  x : BOOL;\nEND_VAR\n'
                  'VAR_OUTPUT\n  r : STRUCT\n    c : BYTE;\n    s : STRUCT\n      d : INT;\n    END_STRUCT;\n'
                  '  END_STRUCT;\n  q : INT;\nEND_VAR\nBEGIN\n  r.c := 1;\n  q := 2;\nEND_FUNCTION\n')
        caller = ('FUNCTION FC20913 : VOID\nVAR_TEMP\n  t : STRUCT\n    c : BYTE;\n    s : STRUCT\n'
                  '      d : INT;\n    END_STRUCT;\n  END_STRUCT;\n  n : INT;\nEND_VAR\nBEGIN\n  {call};\nEND_FUNCTION\n')
        rows = [
            ('FC20912(x := TRUE, r := t, q := n)', []),
            ('FC20912(x := TRUE, q := n)', ['line 12: FC20912 called without its VAR_OUTPUT r, SCL compiles nothing']),
            ('FC20912(x := TRUE, r := t)', ['line 12: FC20912 called without its VAR_OUTPUT q, SCL compiles nothing']),
        ]
        for call, expected in rows:
            with self.subTest(call=call):
                found = self.lint({'a.scl': callee, 'b.scl': caller.format(call=call)})
                self.assertEqual(found, expected)

    def test_db_member_without_source(self):
        fc = 'FUNCTION FC20907 : VOID\nBEGIN\n  DB20000.{member} := 1;\nEND_FUNCTION\n'
        db = 'DATA_BLOCK DB20000\nSTRUCT\n  gbyte : BYTE;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n'
        self.assertEqual(self.lint({'a.scl': fc.format(member='gbyte')}),
                         ['names a member of DB20000, which no file of the run defines'])
        self.assertEqual(self.lint({'0.scl': db, 'a.scl': fc.format(member='gbyte')}), [])
        # an absolute address needs no source
        self.assertEqual(self.lint({'a.scl': fc.format(member='DBW12')}), [])
        # an AWL source of the run defines it too, its number apart (upload_gate)
        awl = 'DATA_BLOCK DB 20000\nSTRUCT\n  gbyte : BYTE;\nEND_STRUCT;\nBEGIN\nEND_DATA_BLOCK\n'
        self.assertEqual(self.lint({'0_DB20000.awl': awl, 'a.scl': fc.format(member='gbyte')}), [])

    def test_db_member_of_a_copied_block(self):
        """A DB the copy list of upload_gate.py copies is in the project before
        the run's sources compile."""
        fc = 'FUNCTION FC20907 : VOID\nBEGIN\n  DB20000.gbyte := 1;\nEND_FUNCTION\n'
        with tempfile.TemporaryDirectory() as root:
            source = os.path.join(root, 'a.scl')
            copy = os.path.join(root, 'copy.txt')
            with open(source, 'w', encoding='latin-1') as f:
                f.write(fc)
            with open(copy, 'w', encoding='latin-1') as f:
                f.write('C:\\S7Proj\\sclb\\src\\run\nDB20000 ahead\nFC12 source\n')
            copied = scl_lint.copied_blocks(copy)
            self.assertEqual(copied, {'DB20000', 'FC12'})
            self.assertEqual(list(scl_lint.problems([source], copied)), [])
            self.assertEqual(len(list(scl_lint.problems([source]))), 1)


    def test_instance_db_called_by_its_db_name(self):
        """An instance DB called `DBn(...)` compiles nothing; the corpus
        spells it `FBn.DBn(...)` or through a declared instance (pr1123i)."""
        fb = ('FUNCTION_BLOCK FB20920\nVAR_INPUT\n  a : INT;\nEND_VAR\n'
              'VAR_OUTPUT\n  o : INT;\nEND_VAR\nBEGIN\n  o := a;\nEND_FUNCTION_BLOCK\n')
        db = 'DATA_BLOCK DB20921 FB20920\nBEGIN\nEND_DATA_BLOCK\n'
        caller = ('FUNCTION FC20922 : VOID\nVAR_INPUT\n  m : INT;\nEND_VAR\nBEGIN\n'
                  '  {call}\nEND_FUNCTION\n')
        rows = [
            # the run's four missing blocks called exactly this way
            ('DB20921(a := 10)', True),
            ('DB20921(a := ABS(10))', True),
            ('FB20920.DB20921(a := 10)', False),
            # a multi-instance names the instance, not the DB
            ('inst(a := 10)', False),
            # a data access is no call
            ('FC20922 := DB20921.o', False),
        ]
        for call, flagged in rows:
            with self.subTest(call=call):
                files = {'0.scl': fb, '1.scl': db, 'a.scl': caller.format(call=call)}
                if call.startswith('inst'):
                    files['0.scl'] = fb.replace('VAR_INPUT', 'VAR\n  inst : FB20920;\nVAR_INPUT', 1)
                found = self.lint(files)
                self.assertEqual(any('instance DB' in problem for problem in found), flagged, found)

    def test_an_instance_db_is_no_call_without_its_source(self):
        """The rule needs the `DATA_BLOCK DBn FBm` declaration to know the name."""
        caller = 'FUNCTION FC20922 : VOID\nBEGIN\n  DB20921(a := 10);\nEND_FUNCTION\n'
        self.assertEqual(self.lint({'a.scl': caller}), [])


    def test_a_narrowing_function_as_a_named_actual(self):
        """`ROUND` into an INT formal of the callee, not only a local (pr1123j
        FC23163 against FC23162/64, which differ in nothing else)."""
        fb = ('FUNCTION_BLOCK FB20930\nVAR_INPUT\n  a : INT;\n  d : DINT;\nEND_VAR\n'
              'BEGIN\nEND_FUNCTION_BLOCK\n')
        db = 'DATA_BLOCK DB20931 FB20930\nBEGIN\nEND_DATA_BLOCK\n'
        caller = ('FUNCTION FC20932 : VOID\nBEGIN\n  {call}\nEND_FUNCTION\n')
        rows = [
            # an INT formal: the DINT return is not narrowed
            ('FB20930.DB20931(a := ROUND(1.5))', True),
            ('FB20930.DB20931(a := TRUNC(1.5))', True),
            # a DINT formal takes the return as it is, and a plain constant is no narrowing
            ('FB20930.DB20931(d := ROUND(1.5))', False),
            ('FB20930.DB20931(a := 10)', False),
            ('FB20930.DB20931(a := ABS(10))', False),
            # positional actuals name no formal
            ('FB20930.DB20931(10, 1)', False),
        ]
        for call, flagged in rows:
            with self.subTest(call=call):
                found = self.lint({'0.scl': fb, '1.scl': db, 'a.scl': caller.format(call=call)})
                self.assertEqual(any('is an INT of' in problem for problem in found), flagged, found)

    def test_an_fc_formal_narrowed_at_the_call(self):
        """The same rule for an FC's formal, which CALL already knew."""
        fc = 'FUNCTION FC20933 : VOID\nVAR_INPUT\n  n : INT;\nEND_VAR\nBEGIN\nEND_FUNCTION\n'
        caller = 'FUNCTION FC20934 : VOID\nBEGIN\n  FC20933(n := ROUND(1.5));\nEND_FUNCTION\n'
        self.assertEqual(self.lint({'0.scl': fc, 'a.scl': caller}),
                         ['line 3: `n` is an INT of FC20933, ROUND returns a DINT SCL does not narrow'])


    def test_a_conversion_nested_the_wrong_way(self):
        """`DINT_TO_WORD` wants a DINT; a DWORD from `DINT_TO_DWORD` drops the
        block (oracle pr1123m: 2 of 5 sources compiled, this nesting among the
        three that gave nothing)."""
        rows = [
            # a DWORD handed to a conversion of DINT
            ('  w := DINT_TO_WORD(DINT_TO_DWORD(d) OR DINT_TO_DWORD(e));', True),
            # the right way round, and the same conversion of two DINTs
            ('  w := DWORD_TO_WORD(DINT_TO_DWORD(d));', False),
            # narrowing first, then a conversion that wants the wide type
            ('  w := DINT_TO_WORD(DINT_TO_INT(d));', True),
            ('  w := DINT_TO_WORD(DINT_TO_DWORD(d));', True),
            # a WORD from `WORD_TO_INT` is an INT, and a DINT conversion
            # needs the widening written: the corpus holds 534
            # `DINT_TO_DWORD(INT_TO_DINT(x))` and no bare INT
            ('  dw := DINT_TO_DWORD(WORD_TO_INT(w));', True),
            ('  dw := DINT_TO_DWORD(INT_TO_DINT(n));', False),
            # a type named with an underscore is one type, not two: this
            # nesting is not a mismatch and the corpus has it compiled
            ('  n := WORD_BCD_TO_INT(BYTE_TO_WORD(b));', None),
        ]
        for line, flagged in rows:
            with self.subTest(line=line):
                source = ('FUNCTION_BLOCK FB20935\nVAR_INPUT\n  d : DINT;\n  e : DINT;\n'
                          '  w : WORD;\n  dw : DWORD;\n  b : BYTE;\n  n : INT;\nEND_VAR\n'
                          f'BEGIN\n{line}\nEND_FUNCTION_BLOCK\n')
                found = self.lint({'a.scl': source})
                if flagged is None:
                    self.assertFalse(any('which wants' in problem for problem in found), found)
                    continue
                self.assertEqual(any('which wants' in problem for problem in found),
                                 flagged, found)

    def test_arithmetic_on_a_bit_string_conversion(self):
        """A bit string has no arithmetic: the sum belongs inside the
        conversion (1,681 corpus sources write it there)."""
        rows = [
            ('  w := DINT_TO_WORD(d) + DINT_TO_WORD(e);', True),
            ('  w := DINT_TO_WORD(d + e);', False),
            ('  w := DWORD_TO_WORD(dw) AND W#16#FF;', False),
            ('  dw := DINT_TO_DWORD(d) * 2;', True),
            # an INT conversion's result takes arithmetic: it is a number
            ('  n := WORD_TO_INT(w) + 5;', False),
        ]
        for line, flagged in rows:
            with self.subTest(line=line):
                source = ('FUNCTION_BLOCK FB20936\nVAR_INPUT\n  d : DINT;\n  e : DINT;\n'
                          '  w : WORD;\n  dw : DWORD;\n  n : INT;\nEND_VAR\n'
                          f'BEGIN\n{line}\nEND_FUNCTION_BLOCK\n')
                found = self.lint({'a.scl': source})
                self.assertEqual(any('arithmetic on the' in problem for problem in found),
                                 flagged, found)

    def hits(self, source, key, name='a.scl'):
        return [p for p in self.lint({name: source}) if key in p]

    def check_rows(self, rows, key, wrap):
        """rows: (text, number of problems whose message holds key)."""
        for text, count in rows:
            with self.subTest(text=text):
                self.assertEqual(len(self.hits(wrap(text), key)), count, self.lint({'a.scl': wrap(text)}))

    def test_attribute_keyword_names(self):
        """NAME, TITLE, VERSION, AUTHOR, FAMILY, NETWORK, UNLINKED, READ_ONLY and s5t are no variable names
        (mega1 UDT22, mega4 10_04, lq43: an FC's one declaration each; CODE, DATA, BLOCK compiled)."""
        rows = [('  name : INT;', 1), ('  Title : INT;', 1), ('  version : INT;', 1), ('  author : INT;', 1),
                ('  family : INT;', 1), ('  s5t : INT;', 1), ('  a : INT; family : INT;', 1),
                ('  a, version : INT;', 1), ('  Network : INT;', 1), ('  unlinked : INT;', 1),
                ('  Read_Only : INT;', 1), ('  code : INT;', 0), ('  names : INT;', 0), ('  s5 : INT;', 0)]
        self.check_rows(rows, 'attribute keyword', lambda r: f'FUNCTION_BLOCK FB1\nVAR_INPUT\n{r}\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n')
        # in a UDT's STRUCT; the header's own NAME : '..' and VERSION : 0.1 are no members
        udt = "TYPE UDT22\nTITLE = x\nVERSION : 0.1\nNAME : 'n'\nSTRUCT\n  {} : INT;\nEND_STRUCT\nEND_TYPE\n"
        self.assertEqual(len(self.hits(udt.format('name'), 'attribute keyword')), 1)
        self.assertEqual(len(self.hits(udt.format('nr'), 'attribute keyword')), 0)

    def test_block_and_timer_names(self):
        """`fb1` is `Identifier missing or invalid` (mega5 FB53); merged into name_problems."""
        for name, count in [('fb1', 1), ('FC12', 1), ('Db3', 1), ('ob1', 1), ('sfb4', 1), ('sfc5', 1),
                            ('udt7', 1), ('t5', 1), ('c9', 1), ('fbx', 0), ('fb1a', 0), ('tc1', 0)]:
            with self.subTest(name=name):
                self.assertEqual(len(self.lint({'a.scl': FC.format(name=name)})), count)

    def test_reserved_array_names(self):
        """An array or UDT named like an address width: "Reserved array name" (mega3 FC85, mega5 FC196)."""
        rows = [('  mb : ARRAY[1..4] OF BYTE;', 1), ('  DW : ARRAY[1..2] OF INT;', 1), ('  pib : ARRAY[0..1] OF INT;', 1),
                ('  mb : UDT15;', 1), ('  mb : STRUCT x : INT; END_STRUCT;', 1),
                ('  mb : BYTE;', 0), ('  mw : INT;', 0), ('  mbx : ARRAY[1..2] OF INT;', 0)]
        self.check_rows(rows, 'Reserved array name', lambda r: f'FUNCTION FC1 : VOID\nVAR_TEMP\n{r}\nEND_VAR\nBEGIN\nEND_FUNCTION\n')

    def test_positional_limit_max_min_sel_mux(self):
        """The compiler wants formals (mega4 40_02)."""
        rows = [('x := LIMIT(0, y, 10);', 1), ('x := MAX(a, b);', 1), ('x := min(a, b, c);', 1),
                ('x := SEL(g, a, b);', 1), ('x := MUX(k, a, b);', 1),
                ('x := MAX(MAX(a, b), c);', 2),
                ('x := LIMIT(MN := 0, IN := y, MX := 10);', 0), ('x := MAX(IN1 := a, IN2 := b);', 0),
                ('x := SEL(G := g, IN0 := a, IN1 := b);', 0),
                ('x := MAX(IN1 := MAX(a, b), IN2 := c);', 1),
                ('x := DB1.MAX(a, b);', 0), ('x := "MAX"(a, b);', 0), ("x := 'MAX(a, b)';", 0)]
        self.check_rows(rows, 'positional', lambda r: f'FUNCTION FC1 : INT\nVAR_TEMP\n x : INT;\nEND_VAR\nBEGIN\n{r}\nEND_FUNCTION\n')

    def test_literals_in_code_blocks(self):
        """L# in a statement part and S5T# anywhere in FC/FB/OB are "Illegal data type for constants" (mega4 70_02, 40_09, 60_02)."""
        code = 'FUNCTION_BLOCK FB1\nVAR\n  t : {t} := {init};\nEND_VAR\nBEGIN\n{body}\nEND_FUNCTION_BLOCK\n'
        rows = [('S5TIME', 'S5T#1s', '', 1), ('S5TIME', 'S5TIME#1s', '', 1), ('TIME', 'T#1s', 't := S5T#2s;', 1),
                ('DINT', 'L#1', '', 0), ('DINT', '1', 't := L#0;', 1), ('DINT', '1', 't := 0;', 0),
                ('TIME', 'T#1s', "t := T#1s; // L# and S5T# in a comment", 0)]
        for type_, init, body, count in rows:
            with self.subTest(type=type_, init=init, body=body):
                source = code.format(t=type_, init=init, body=body)
                self.assertEqual(len(self.hits(source, 'Illegal data type')), count)
        # a DATA_BLOCK takes both
        db = 'DATA_BLOCK DB1\nSTRUCT\n  t : S5TIME := S5T#1s;\n  n : DINT := L#5;\nEND_STRUCT\nBEGIN\n  n := L#7;\nEND_DATA_BLOCK\n'
        self.assertEqual(self.hits(db, 'Illegal data type'), [])

    def test_dint_without_long_literal_in_a_data_block(self):
        """A DB's DINT wants L# (mega3 DB40, mega4 10_10)."""
        rows = [('n : DINT := 0;', '', 1), ('n : DINT := -5;', '', 1), ('n : DINT := L#5;', '', 0),
                ('n : DINT;', 'n := 0;', 1), ('n : DINT;', 'n := L#0;', 0), ('n : INT;', 'n := 0;', 0),
                ('a : ARRAY[1..5] OF DINT := 1, 3(0);', '', 1), ('a : ARRAY[1..5] OF DINT := L#1, 3(L#0);', '', 0),
                ('a : ARRAY[1..5] OF DINT;', 'a[2] := 4;', 1),
                ('s : STRUCT n : DINT; END_STRUCT;', 's.n := 4;', 1), ('n : INT := 0;', '', 0)]
        for member, body, count in rows:
            with self.subTest(member=member, body=body):
                source = f'DATA_BLOCK DB1\nSTRUCT\n  {member}\nEND_STRUCT\nBEGIN\n  {body}\nEND_DATA_BLOCK\n'
                self.assertEqual(len(self.hits(source, 'DINT')), count, self.lint({'a.scl': source}))

    def test_string_input_given_to_a_call(self):
        """A FUNCTION's STRING/DT input cannot be an actual (mega4 probe6 p1/p2); an FB's can."""
        rows = [('n := LEN(s);', 1), ('o := CONCAT(IN1 := s, IN2 := t);', 1), ('t := s;', 0),
                ('o := LEFT(IN := t, L := 2);', 0), ('IF s = t THEN n := 1; END_IF;', 0),
                ('IF (s = t) THEN n := 1; END_IF;', 0), ('n := FIND(IN1 := t, IN2 := s);', 1),
                ('n := LEN(x.s);', 0), ('n := FC2(s := 5);', 0)]
        for line, count in rows:
            for header, expected in (('FUNCTION FC1 : VOID', count), ('FUNCTION_BLOCK FB1', 0)):
                with self.subTest(line=line, header=header):
                    source = (f'{header}\nVAR_INPUT\n  s : STRING[10];\nEND_VAR\nVAR_TEMP\n  t : STRING[10];\n'
                              f'  n : INT;\n  o : STRING[10];\nEND_VAR\nBEGIN\n{line}\n'
                              f'END_{header.split()[0]}\n')
                    self.assertEqual(len(self.hits(source, 'Illegal parameter transfer')), expected)
        dt = 'FUNCTION FC1 : VOID\nVAR_INPUT\n  d : DT;\nEND_VAR\nVAR_TEMP\n  x : DATE;\nEND_VAR\nBEGIN\nx := DT_DATE(d);\nEND_FUNCTION\n'
        self.assertEqual(len(self.hits(dt, 'Illegal parameter transfer')), 1)

    def test_string_function_assigns_a_call_to_itself(self):
        """`FCn := CONCAT(..)` in a STRING FC: "Illegal parameter assignment" (mega4 30_10)."""
        rows = [('STRING[10]', 'FC1 := CONCAT(IN1 := a, IN2 := a);', 1), ('STRING', 'FC1 := a;', 0),
                ('INT', 'FC1 := LEN(a);', 0), ('STRING[10]', 'tmp := LEFT(IN := a, L := 1); FC1 := tmp;', 0)]
        for type_, line, count in rows:
            with self.subTest(line=line):
                source = (f'FUNCTION FC1 : {type_}\nVAR_INPUT\n  a : INT;\nEND_VAR\nVAR_TEMP\n  tmp : STRING[10];\n'
                          f'END_VAR\nBEGIN\n{line}\nEND_FUNCTION\n')
                self.assertEqual(len(self.hits(source, 'Illegal parameter assignment')), count)

    def test_attribute_placement(self):
        """`{S7_..}` before the block line is "Invalid characters"; on a static VAR it is not permitted (mega4 70_08)."""
        option = "{Scl_CreateDebugInfo:='n'}\n"
        rows = [("{S7_m_c := 'true'}\nFUNCTION_BLOCK FB1\n", 1), (option + 'FUNCTION_BLOCK FB1\n', 0),
                ("FUNCTION_BLOCK FB1\n{S7_m_c := 'true'}\n", 0), ("{S7_m_c := 'true'}\nFUNCTION FC1 : VOID\n", 1)]
        for head, count in rows:
            with self.subTest(head=head):
                source = head + 'VAR_INPUT\n  a : INT;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n'
                self.assertEqual(len(self.hits(source, 'Invalid characters')), count)
        for section, count in (('VAR', 1), ('VAR_INPUT', 0), ('VAR_OUTPUT', 0), ('VAR_IN_OUT', 0)):
            with self.subTest(section=section):
                source = (f"FUNCTION_BLOCK FB1\n{section}\n  a {{S7_visu := 'true'}} : INT;\nEND_VAR\n"
                          'BEGIN\nEND_FUNCTION_BLOCK\n')
                self.assertEqual(len(self.hits(source, 'not permitted for the variable')), count)

    def test_header_attribute_order_and_values(self):
        """TITLE first (mega5 70_08 FB313); VERSION quoted and NAME no block id in a code block (mega5 60_02, mega4 60_xx)."""
        rows = [('KNOW_HOW_PROTECT\nTITLE = x', 'must be the first', 1), ('TITLE = x\nKNOW_HOW_PROTECT', 'must be the first', 0),
                ('UNLINKED\nREAD_ONLY\nTITLE = x', 'must be the first', 1), ('NON_RETAIN\nCODE_VERSION1', 'must be the first', 0),
                ('VERSION : 0.1', 'String expected', 1), ("VERSION : '0.1'", 'String expected', 0),
                ('NAME : FC201', 'Identifier expected', 1), ("NAME : 'FC201'", 'Identifier expected', 0),
                ('NAME : Motor', 'Identifier expected', 0)]
        for header, key, count in rows:
            with self.subTest(header=header):
                source = f'FUNCTION_BLOCK FB1\n{header}\nVAR_INPUT\n  a : INT;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n'
                self.assertEqual(len(self.hits(source, key)), count)
        # a DB and a UDT take the unquoted version
        for source in ('DATA_BLOCK DB1\nTITLE = x\nVERSION : 0.1\nSTRUCT\n a : INT;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n',
                       'TYPE UDT1\nVERSION : 0.1\nSTRUCT\n a : INT;\nEND_STRUCT\nEND_TYPE\n'):
            self.assertEqual(self.hits(source, 'String expected'), [])

    def test_functions_scl_v5_lacks(self):
        """"Function not defined" (mega4 30_07, 50_99)."""
        rows = [('x := DT_TO_DATE(d);', 1), ('x := DT_TO_TOD(d);', 1), ('s := DT_TO_STRING(d);', 1),
                ('x := DINT_TO_DBCD(n);', 1), ('x := DBCD_TO_DINT(n);', 1),
                ('x := DT_DATE(d);', 0), ('x := DINT_TO_BCD_DWORD(n);', 0), ('x := BCD_TO_DINT(n);', 0)]
        self.check_rows(rows, 'Function not defined', lambda r: f'FUNCTION FC1 : VOID\nBEGIN\n{r}\nEND_FUNCTION\n')

    def test_instances_as_array_elements_and_struct_members(self):
        """A call instance in an ARRAY or a STRUCT (mega4 40_99, mega5 FB148)."""
        rows = [('a : ARRAY[1..3] OF FB5;', 1), ('a : ARRAY[1..3] OF SFB4;', 1), ('a : ARRAY[1..3] OF INT;', 0),
                ('i : FB5;', 0), ('s : STRUCT m : FB5; END_STRUCT;', 1), ('s : STRUCT m : INT; END_STRUCT;', 0),
                ('s : STRUCT m : SFB4; END_STRUCT; i : FB5;', 1)]
        for member, count in rows:
            with self.subTest(member=member):
                source = f'FUNCTION_BLOCK FB1\nVAR\n  {member}\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n'
                found = [p for p in self.lint({'a.scl': source}) if 'ARRAY OF' in p or 'inside a STRUCT' in p]
                self.assertEqual(len(found), count, found)

    def test_library_function_with_its_number_defined_by_the_run(self):
        """LEN is FC21 of the Standard Library: a run defining FC21 cannot call LEN (mega4)."""
        caller = 'FUNCTION FC900 : VOID\nVAR_TEMP\n n : INT;\nEND_VAR\nBEGIN\nn := LEN(s);\nEND_FUNCTION\n'
        defines = lambda number: f'FUNCTION FC{number} : VOID\nBEGIN\nEND_FUNCTION\n'
        rows = [(21, 1), (20, 0), (2, 0)]
        for number, count in rows:
            with self.subTest(number=number):
                found = [p for p in self.lint({'a.scl': defines(number), 'b.scl': caller}) if 'library' in p]
                self.assertEqual(len(found), count, found)
        # symbolic and member spellings are no library call; CONCAT is FC2
        other = caller.replace('LEN(s)', 'DB1.LEN(s)')
        self.assertEqual([p for p in self.lint({'a.scl': defines(21), 'b.scl': other}) if 'library' in p], [])
        concat = caller.replace('LEN(s)', 'CONCAT(IN1 := s, IN2 := s)')
        self.assertEqual(len([p for p in self.lint({'a.scl': defines(2), 'b.scl': concat}) if 'library' in p]), 1)

    def test_empty_statement_lists(self):
        """An empty list needs a ';': "Unknown statement" (mega8 FC208, FC210)."""
        rows = [('IF a THEN ELSE b := 1; END_IF;', 1), ('IF a THEN END_IF;', 1), ('IF a THEN b := 1; ELSIF c THEN END_IF;', 1),
                ('IF a THEN b := 1; ELSE END_IF;', 1), ('FOR i := 1 TO 3 DO END_FOR;', 1),
                ('WHILE a DO END_WHILE;', 1), ('REPEAT UNTIL a END_REPEAT;', 1),
                ('IF a THEN ; ELSE b := 1; END_IF;', 0), ('FOR i := 1 TO 3 DO ; END_FOR;', 0),
                ('REPEAT b := 1; UNTIL a END_REPEAT;', 0), ('IF a THEN (* x *) b := 1; END_IF;', 0)]
        self.check_rows(rows, 'Unknown statement', lambda r: f'FUNCTION FC1 : VOID\nBEGIN\n{r}\nEND_FUNCTION\n')

    def test_negative_time_literal(self):
        """"Incorrect time data format" (mega8 FC206)."""
        rows = [('t := T#-5S;', 1), ('t := TIME#-1D;', 1), ('t := T#0MS - T#5S;', 0), ('t := T#5S;', 0)]
        self.check_rows(rows, 'Incorrect time data format', lambda r: f'FUNCTION FC1 : VOID\nBEGIN\n{r}\nEND_FUNCTION\n')

    def test_s5_function_as_a_statement(self):
        """"Invalid or missing function type" (mega8 FC225)."""
        rows = [('S_ODT(T_NO := T1, S := a);', 1), ('IF a THEN S_CU(C_NO := C1, CU := b); END_IF;', 1),
                ('x := 1; S_PULSE(T_NO := T1, S := a);', 1), ('q := S_ODT(T_NO := T1, S := a);', 0),
                ('q := S_CUD(C_NO := C1, CU := a);', 0)]
        self.check_rows(rows, 'Invalid or missing function type',
                        lambda r: f'FUNCTION FC1 : VOID\nBEGIN\n{r}\nEND_FUNCTION\n')

    def test_data_block_version_and_code_version1(self):
        """VERSION with quotes in a DATA_BLOCK (mega9 DB200); CODE_VERSION1 anywhere (mega10 DB323)."""
        db = lambda attr: f"DATA_BLOCK DB1\n{attr}\nSTRUCT\n  a : INT;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n"
        fc = lambda attr: f"FUNCTION FC1 : VOID\n{attr}\nBEGIN\nEND_FUNCTION\n"
        rows = [(db("VERSION : '0.1'"), 'VERSION with quotes', 1), (db('VERSION : 0.1'), 'VERSION with quotes', 0),
                (fc("VERSION : '0.1'"), 'VERSION with quotes', 0),
                (db('CODE_VERSION1'), 'CODE_VERSION1', 1), (fc('CODE_VERSION1'), 'CODE_VERSION1', 1),
                (fc('KNOW_HOW_PROTECT'), 'CODE_VERSION1', 0)]
        for source, key, count in rows:
            with self.subTest(source=source):
                self.assertEqual(len(self.hits(source, key)), count, self.lint({'a.scl': source}))

    def test_title_with_dollar_greater(self):
        """"Illegal character" (mega9 FC261)."""
        rows = [("TITLE = 'a$>b'", 1), ("TITLE = 'a > b'", 0), ("TITLE = 'a$$b'", 0)]
        self.check_rows(rows, 'Illegal character', lambda r: f'FUNCTION FC1 : VOID\n{r}\nBEGIN\nEND_FUNCTION\n')

    def test_nested_block_comments(self):
        """S7-SCL nested (* *) comments (lq45a)."""
        rows = [
            ('a (* b (* c *) d *) e', 'a   e'),
            ('a (* // *)\n*) b', 'a   b'),
            ("a (* '*)' *) b", "a  ' *) b"),
            ("a (* '(*' *) *) b", 'a   b'),
            ("a '(*' (* x *) b", "a '(*'   b"),
            ('a // (*\nb', 'a \nb'),
            ('a (*)', 'a  '),
            # lq46a: inside a comment `(*)` opens a level
            ('a (* (*) *) b *) c', 'a   c'),
        ]
        for source, stripped in rows:
            with self.subTest(source=source):
                self.assertEqual(scl_lint.strip_comments(source), stripped)
                masked = scl_lint.mask(source)
                self.assertEqual(len(masked), len(source))
                self.assertEqual(masked.count('\n'), source.count('\n'))


if __name__ == '__main__':
    unittest.main()
