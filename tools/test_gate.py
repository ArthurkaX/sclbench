#!/usr/bin/env python3
"""Tests of gate.py itself, without real projects: a fake sclbench prints
the verify JSON a test gives it. Run: python3 -I tools/test_gate.py"""
import importlib.util, json, os, stat, sys, tempfile, unittest

sys.dont_write_bytecode = True  # no __pycache__ beside the gate

spec = importlib.util.spec_from_file_location('gate', os.path.join(os.path.dirname(__file__), 'gate.py'))
gate = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gate)

FAKE = '''#!{python}
import json, sys
raw = '--raw' in sys.argv
print(json.dumps({reply}[raw]))
sys.exit({exit})
'''


def block(name, status='equal'):
    return {'block': name, 'status': status, 'oracle_lines': ['L 1'], 'decoded_lines': ['L 1']}


class Gate(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.project = os.path.join(self.dir.name, 'p')
        folder = os.path.join(self.project, 'ombstx', 'offline', '00000001')
        os.makedirs(folder)
        for name in ('SUBBLK.DBF', 'SUBBLK.DBT'):
            open(os.path.join(folder, name), 'wb').close()
        self.oracle = os.path.join(self.dir.name, 'o.awl')
        open(self.oracle, 'w').close()

    def tearDown(self):
        self.dir.cleanup()

    def snapshot_set(self, named, raw, exit=0):
        binary = os.path.join(self.dir.name, 'sclbench')
        reply = [{'oracle_blocks': len(named), 'blocks': named}, {'oracle_blocks': len(raw), 'blocks': raw}]
        with open(binary, 'w') as f:
            f.write(FAKE.format(python=sys.executable, reply=json.dumps(reply), exit=exit))
        os.chmod(binary, stat.S_IRWXU)
        s = {'name': 's', 'project': self.project, 'folder': '00000001', 'oracle': self.oracle,
             'flags': [], 'origin': 'test'}
        return gate.snapshot_set(binary, s)

    def test_a_clean_set_has_no_errors(self):
        out = self.snapshot_set([block('FC1')], [block('FC1')])
        self.assertEqual(out['errors'], [])

    def test_a_nonzero_verify_exit_fails_the_set_even_with_valid_json(self):
        out = self.snapshot_set([block('FC1')], [block('FC1')], exit=7)
        self.assertTrue(any('verify exit 7' in e for e in out['errors']), out['errors'])

    def test_named_and_raw_runs_must_list_the_same_blocks(self):
        out = self.snapshot_set([block('FC1'), block('FC2')], [block('FC1')])
        self.assertTrue(any('different blocks' in e for e in out['errors']), out['errors'])
        out = self.snapshot_set([block('FC1')], [block('FC1'), block('FC1')])
        self.assertTrue(any('duplicate block FC1 (raw)' in e for e in out['errors']), out['errors'])

    def test_no_sets_stops_the_gate(self):
        with self.assertRaises(SystemExit):
            gate.expand_sets({})
        with self.assertRaises(SystemExit):
            gate.expand_sets({'oracle_root': [{'root': os.path.join(self.dir.name, 'missing')}]})
        with self.assertRaises(SystemExit):
            gate.expand_sets({'oracle_root': [{'root': self.dir.name, 'include': ['none*']}]})

    def test_snapshots_without_sets_do_not_compare_equal(self):
        self.assertEqual(gate.compare({'sets': {}}, {'sets': {}}, False), 1)

    def test_a_lost_equal_block_fails_and_an_unchanged_set_passes(self):
        base = {'sets': {'s': self.snapshot_set([block('FC1')], [block('FC1')])}}
        lost = {'sets': {'s': self.snapshot_set([block('FC1', 'different')], [block('FC1')])}}
        self.assertEqual(gate.compare(base, base, True), 0)
        self.assertEqual(gate.compare(base, lost, False), 1)

    def test_a_set_that_appeared_mid_gate_passes_and_a_vanished_one_fails(self):
        one = {'sets': {'s': self.snapshot_set([block('FC1')], [block('FC1')])}}
        two = {'sets': {**one['sets'], 't': one['sets']['s']}}
        self.assertEqual(gate.compare(one, two, False), 0)
        self.assertEqual(gate.compare(two, one, False), 1)


class Cache(unittest.TestCase):
    """--cache: a set seen with the same binary and inputs is not decoded again."""
    setUp, tearDown = Gate.setUp, Gate.tearDown


    def cached(self, named, exit=0):
        binary = os.path.join(self.dir.name, 'sclbench')
        if not os.path.exists(binary):
            reply = [{'oracle_blocks': len(named), 'blocks': named}, {'oracle_blocks': len(named), 'blocks': named}]
            with open(binary, 'w') as f:
                f.write(FAKE.format(python=sys.executable, reply=json.dumps(reply), exit=exit).replace(
                    'import json, sys\n', "import json, sys\nopen(sys.argv[0] + '.runs', 'a').write('x')\n", 1))
            os.chmod(binary, stat.S_IRWXU)
        s = {'name': 's', 'project': self.project, 'folder': '00000001', 'oracle': self.oracle,
             'flags': [], 'origin': 'test'}
        return gate.cached_set(binary, gate.sha_file(binary), s, os.path.join(self.dir.name, 'cache'))

    def runs(self):
        path = os.path.join(self.dir.name, 'sclbench.runs')
        return len(open(path).read()) if os.path.exists(path) else 0

    def test_a_hit_decodes_nothing(self):
        first = self.cached([block('FC1')])
        self.assertEqual(self.runs(), 2)  # named and --raw
        self.assertEqual(self.cached([block('FC1')]), first)
        self.assertEqual(self.runs(), 2)

    def test_a_touched_oracle_is_a_miss(self):
        self.cached([block('FC1')])
        with open(self.oracle, 'w') as f:
            f.write('L 2')
        self.cached([block('FC1')])
        self.assertEqual(self.runs(), 4)

    def test_a_set_with_errors_is_not_cached(self):
        self.cached([block('FC1')], exit=7)
        self.cached([block('FC1')], exit=7)
        self.assertEqual(self.runs(), 4)


if __name__ == '__main__':
    unittest.main()
