#!/usr/bin/env python3
"""Tests of oracle_find.py on a synthetic oracle tree: python3 -I tools/test_oracle_find.py"""
import contextlib
import io
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import oracle_find  # noqa: E402

AWL = """FUNCTION FC 20950 : VOID
VAR_TEMP
  k : INT ;
END_VAR
BEGIN
NETWORK
TITLE =SCL network
      L     #kidx; 
      JC    A7f2; 
A7f2: L     #kidx; 
      ITD   ; 
      T     LD    42; 
      L     LD    42; 
      BE    ; 
END_FUNCTION
"""
OPTIONS = "{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='n'}\n"
SOURCE = "FUNCTION FC20950 : VOID\nVAR_INPUT\n  kidx : INT;\nEND_VAR\nBEGIN\n  out := INT_TO_DINT(kidx);\nEND_FUNCTION\n"


class Find(unittest.TestCase):
    def setUp(self):
        self.root = tempfile.TemporaryDirectory()
        root = self.root.name
        for run, options in (('lift1', OPTIONS), ('lift2', '')):
            os.makedirs(os.path.join(root, 'oracle', run, 'unl', '00000001'))
            with open(os.path.join(root, 'oracle', run, 'unl', '00000001', 'FC20950.awl'), 'w') as f:
                f.write(AWL)
            os.makedirs(os.path.join(root, run))
            with open(os.path.join(root, run, 'p_FC20950.scl'), 'w') as f:
                f.write(options + SOURCE)

    def tearDown(self):
        self.root.cleanup()

    def find(self, *args):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = oracle_find.main(['--root', self.root.name, *args])
        return code, out.getvalue()

    def test_statements(self):
        self.assertEqual(oracle_find.statements(AWL),
                         ['L #kidx', 'JC A7f2', 'A7f2:', 'L #kidx', 'ITD', 'T LD 42', 'L LD 42', 'BE'])

    def test_stl_with_context(self):
        code, out = self.find('--stl', r'^ITD\nT LD \d+\nL LD \d+$', '--limit', '1')
        self.assertEqual(code, 0)
        self.assertEqual(out.splitlines(), [
            'lift1 FC20950 (opt=n ok=y bounds=n debug=n) lift1/p_FC20950.scl',
            '    JC A7f2', '    A7f2:', '    L #kidx', '    ITD', '    T LD 42', '    L LD 42', '    BE',
            '2 blocks'])

    def test_options(self):
        rows = [('opt=n', 1), ('opt=y', 1), ('ok=n', 1), ('debug=n', 2), ('opt=n,ok=n', 0)]
        for want, count in rows:
            with self.subTest(want=want):
                code, out = self.find('--opt', want)
                self.assertEqual(out.splitlines()[-1], f'{count} blocks')
                self.assertEqual(code, 0 if count else 1)

    def test_source_and_no_match(self):
        self.assertEqual(self.find('--scl', r'int_to_dint')[1].splitlines()[-1], '2 blocks')
        self.assertEqual(self.find('--stl', r'^RND$')[1], '0 blocks\n')


if __name__ == '__main__':
    unittest.main()
