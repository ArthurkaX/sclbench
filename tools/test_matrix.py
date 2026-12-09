#!/usr/bin/env python3
"""Tests of matrix.py, no oracle needed: python3 -I tools/test_matrix.py"""
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import matrix  # noqa: E402
import scl_lint  # noqa: E402


class Matrix(unittest.TestCase):
    def test_statements_of_a_family(self):
        helpers = {ty: 30 + k for k, ty in enumerate(matrix.TYPES)}
        self.assertEqual(matrix.statements(('TIME_TO_DINT', 'TIME', 'DINT'), '<', 'right', helpers), [
            '  rbool := zdint < TIME_TO_DINT(xtime);',
            '  rbool := (zdint + ydint) < TIME_TO_DINT(xtime);',
            '  rbool := zdint < TIME_TO_DINT(T#2S);',
            '  rbool := (zdint + ydint) < TIME_TO_DINT(T#2S);',
            '  rbool := zdint < TIME_TO_DINT(atime[idx]);',
            '  rbool := (zdint + ydint) < TIME_TO_DINT(atime[idx]);',
            '  rbool := zdint < TIME_TO_DINT((xtime + ytime));',
            '  rbool := (zdint + ydint) < TIME_TO_DINT((xtime + ytime));',
            '  rbool := zdint < TIME_TO_DINT(FC37(v := xtime));',
            '  rbool := (zdint + ydint) < TIME_TO_DINT(FC37(v := xtime));',
        ])
        # a CHAR has no composite, the result is of the conversion's type
        both = matrix.statements(('CHAR_TO_INT', 'CHAR', 'INT'), '+', 'both', helpers)
        self.assertEqual(both[0], '  rint := CHAR_TO_INT(xchar) + CHAR_TO_INT(ychar);')
        self.assertEqual(len(both), 4)

    def test_families(self):
        names = [name for name, *_ in matrix.families()]
        self.assertEqual(len(names), len(set(names)))
        self.assertIn('implicit INT_TO_DINT + left debug', names)
        self.assertNotIn('implicit INT_TO_DINT + both', names)
        self.assertEqual([n for n, *_ in matrix.families('DWORD_TO_WORD = left')],
                         ['DWORD_TO_WORD = left', 'DWORD_TO_WORD = left debug'])

    def test_sources_pass_the_lint(self):
        files, meta = matrix.generate(matrix.FIRST)
        self.assertEqual(len(files), len(matrix.TYPES) + len(meta['cases']))
        with tempfile.TemporaryDirectory() as root:
            paths = []
            for name, text in files.items():
                paths.append(os.path.join(root, name))
                with open(paths[-1], 'w', encoding='latin-1') as f:
                    f.write(text)
            self.assertEqual(list(scl_lint.problems(sorted(paths))), [])

    def test_report(self):
        meta = {'cases': [{'block': 'FC1', 'family': 'INT_TO_WORD = left'},
                          {'block': 'FC2', 'family': 'INT_TO_WORD = left debug'},
                          {'block': 'FC3', 'family': 'implicit INT_TO_REAL + right'}]}
        text = matrix.report(meta, {'FC1': 1, 'FC2': 1}, {'FC1': ('equal', 'equal'),
                                                          'FC2': ('different', 'DIFF MC5CODE')})
        self.assertEqual(text.splitlines(), [
            '3 blocks, 1 recompiled equal, 0 equivalent, 2 failed',
            'FC2\tINT_TO_WORD = left debug\tDIFF MC5CODE',
            'FC3\timplicit INT_TO_REAL + right\tnot compiled by STEP 7 (generator)',
            '', 'failures by conversion and operation:',
            '1\tINT_TO_WORD =', '1\timplicit INT_TO_REAL +'])


if __name__ == '__main__':
    unittest.main()
