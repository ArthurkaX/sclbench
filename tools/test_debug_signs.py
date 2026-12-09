#!/usr/bin/env python3
"""Tests of debug_signs.py itself, without oracle runs. Run: python3 -I tools/test_debug_signs.py"""
import importlib.util, os, sys, unittest

sys.dont_write_bytecode = True

spec = importlib.util.spec_from_file_location('debug_signs', os.path.join(os.path.dirname(__file__), 'debug_signs.py'))
debug_signs = importlib.util.module_from_spec(spec)
spec.loader.exec_module(debug_signs)


class DebugSigns(unittest.TestCase):
    def test_options_per_block(self):
        text = ("{Scl_SetOKFlag:='n'; Scl_CreateDebugInfo:='y'}\nFUNCTION FC10 : VOID\nEND_FUNCTION\n"
                "{Scl_CreateDebugInfo:='n'; Scl_OptimizeObjectCode:='n'}\nFUNCTION_BLOCK FB11\nEND_FUNCTION_BLOCK\n"
                "FUNCTION FC12 : INT\nEND_FUNCTION\n")
        self.assertEqual(debug_signs.source_options(text),
                         {'FC10': (True, True), 'FB11': (False, False), 'FC12': (False, False)})

    def test_table_and_false_signs(self):
        def row(block, debug, signs, pragma, optimized=True):
            return {'run': 'lift1', 'block': block, 'debug': debug, 'optimized': optimized,
                    'verdict': 'shown' if pragma else 'unknown', 'pragma': pragma,
                    'signs': [{'sign': s, 'offset': 0} for s in signs]}
        rows = [row('FC1', True, ['double_load'], True),
                row('FC2', False, ['subtracted_bound'], False),
                row('FC3', False, ['kept_zero'], False, optimized=False),
                row('FC4', False, ['double_load'], True)]
        lines = debug_signs.tabulate(rows)
        self.assertIn('double_load                    1       1       0       0', lines)
        self.assertIn("FALSE lift1 FC4 pragma=True signs=['double_load']", lines)
        self.assertEqual(sum(line.startswith('FALSE') for line in lines), 1)


if __name__ == '__main__':
    unittest.main()
