#!/usr/bin/env python3
"""Tests of rule_coverage.py itself, without a build. Run: python3 -I tools/test_rule_coverage.py"""
import importlib.util, os, sys, unittest

sys.dont_write_bytecode = True

spec = importlib.util.spec_from_file_location('rule_coverage', os.path.join(os.path.dirname(__file__), 'rule_coverage.py'))
rule_coverage = importlib.util.module_from_spec(spec)
spec.loader.exec_module(rule_coverage)
ROOT = rule_coverage.ROOT
FILE = os.path.join(ROOT, 'crates', 'lift', 'src', 'lib.rs')


def exported(segments, functions=()):
    """An llvm-cov export of one file with these segments (line, column, count)."""
    return {'data': [{
        'files': [{'filename': FILE, 'segments': [[l, c, n, True, True, False] for l, c, n in segments]},
                  {'filename': os.path.join(ROOT, 'crates', 'cli', 'src', 'main.rs'),
                   'segments': [[1, 1, 0, True, True, False]]}],
        'functions': [{'filenames': [FILE], 'regions': [[line, 1, line + 1, 1, count, 0, 0, 0]], 'count': count}
                      for line, count in functions]}]}


class RuleCoverage(unittest.TestCase):
    def test_tests_only_and_never_run(self):
        sets = exported([(10, 1, 5), (11, 5, 0), (12, 5, 0)], functions=[(10, 5), (20, 0)])
        tests = exported([(10, 1, 1), (11, 5, 2), (12, 5, 0), (12, 9, 0)], functions=[(10, 1), (20, 0)])
        lines = rule_coverage.summarize(sets, tests, {'lift'})
        row = next(line for line in lines if line.startswith('crates/lift/src/lib.rs'))
        self.assertEqual(row.split()[1:], ['4', '1', '2'])
        self.assertFalse(any(line.startswith('crates/cli') for line in lines))
        never = lines[lines.index('functions never run') + 1:]
        self.assertEqual([line.split()[0] for line in never], ['crates/lift/src/lib.rs:20'])

    def test_copies_of_a_region_ran_if_one_did(self):
        sets = exported([(10, 1, 0), (10, 1, 3)])
        self.assertEqual(rule_coverage.regions(sets, {'lift'}), {('crates/lift/src/lib.rs', 10, 1): 3})


if __name__ == '__main__':
    unittest.main()
