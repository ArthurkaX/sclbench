#!/usr/bin/env python3
"""Tests of lift_gate.py itself, without real projects: a fake sclbench writes
the statuses and texts a test gives it. Run: python3 -I tools/test_lift_gate.py"""
import errno, importlib.util, os, stat, sys, tempfile, unittest
from unittest import mock

sys.dont_write_bytecode = True  # no __pycache__ beside the gate

spec = importlib.util.spec_from_file_location('lift_gate', os.path.join(os.path.dirname(__file__), 'lift_gate.py'))
lift_gate = importlib.util.module_from_spec(spec)
spec.loader.exec_module(lift_gate)

FAKE = '''#!{python}
import os, sys
if '--names-from' in sys.argv and sys.argv[sys.argv.index('--names-from') + 1] != 'offline:0001':
    sys.exit(2)
out = sys.argv[sys.argv.index('--out') + 1]
os.makedirs(out, exist_ok=True)
for name, status, text in {blocks!r}:
    print(f'{{name}}\\t{{status}}')
    if status == 'lifted':
        with open(os.path.join(out, name + '.scl'), 'w') as f:
            f.write(text)
sys.exit({exit})
'''


class LiftGate(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        root = os.path.join(self.dir.name, 'oracle')
        os.makedirs(os.path.join(root, 'lift1'))
        os.makedirs(os.path.join(root, 'other'))
        self.sets = os.path.join(self.dir.name, 'lift.toml')
        with open(self.sets, 'w') as f:
            f.write(f'[[oracle_root]]\nroot = "{root}"\ninclude = ["lift[0-9]*"]\n')

    def tearDown(self):
        self.dir.cleanup()

    def snap(self, label, blocks, exit=0):
        fake = os.path.join(self.dir.name, f'fake-{label}')
        with open(fake, 'w') as f:
            f.write(FAKE.format(python=sys.executable, blocks=blocks, exit=exit))
        os.chmod(fake, os.stat(fake).st_mode | stat.S_IEXEC)
        out = os.path.join(self.dir.name, label)
        return lift_gate.snapshot(fake, self.sets, out, 1)

    def compare(self, base, new, identical=False):
        lines, failed, _ = lift_gate.compare(base, new, identical)
        return lines, failed

    def test_same_output_passes_identical(self):
        blocks = [('FC1', 'lifted', 'x'), ('FB2', 'unsupported\tUndeclaredLocal at byte 2', '')]
        lines, failed = self.compare(self.snap('a', blocks), self.snap('b', blocks), identical=True)
        self.assertFalse(failed, lines)
        self.assertEqual(lines[-1], 'total lifted 1 -> 1, gained 0, lost 0, texts changed 0')

    def test_only_included_runs_are_sets(self):
        self.assertEqual(list(self.snap('a', [('FC1', 'lifted', 'x')])['sets']), ['lift1'])

    def test_refused_block_is_a_loss(self):
        base = self.snap('a', [('FC1', 'lifted', 'x')])
        new = self.snap('b', [('FC1', 'unsupported\tStack', '')])
        lines, failed = self.compare(base, new)
        self.assertTrue(failed)
        self.assertIn('LOSS lift1 FC1: unsupported\tStack', lines)

    def test_gain_and_changed_text_pass_unless_identical(self):
        base = self.snap('a', [('FC1', 'lifted', 'x'), ('FC2', 'unsupported\tStack', '')])
        new = self.snap('b', [('FC1', 'lifted', 'y'), ('FC2', 'lifted', 'z')])
        lines, failed = self.compare(base, new)
        self.assertFalse(failed, lines)
        self.assertIn('gain lift1 FC2 (was unsupported\tStack)', lines)
        self.assertIn('text lift1 FC1', lines)
        self.assertTrue(self.compare(base, new, identical=True)[1])

    def test_disappeared_block_and_failed_set_are_losses(self):
        base = self.snap('a', [('FC1', 'lifted', 'x'), ('FC2', 'lifted', 'x')])
        lines, failed = self.compare(base, self.snap('b', [('FC1', 'lifted', 'x')]))
        self.assertTrue(failed)
        self.assertIn('LOSS lift1 FC2: disappeared', lines)
        self.assertTrue(self.compare(base, self.snap('c', [], exit=1))[1])

    def test_run_without_blocks_is_an_empty_set(self):
        snap = self.snap('a', [])
        self.assertEqual(snap['sets']['lift1'], {'error': None, 'blocks': {}})


class NamesFrom(unittest.TestCase):
    def test_a_project_entry_passes_names_from_on(self):
        with tempfile.TemporaryDirectory() as d:
            sets = os.path.join(d, 'lift.toml')
            with open(sets, 'w') as f:
                f.write(f'[[project]]\nname = "up"\nproject = "{d}"\nnames_from = "offline:0001"\n'
                        f'[[project]]\nname = "plain"\nproject = "{d}"\n')
            fake = os.path.join(d, 'fake')
            with open(fake, 'w') as f:
                f.write(FAKE.format(python=sys.executable, blocks=[('FC1', 'lifted', 'x')], exit=0))
            os.chmod(fake, os.stat(fake).st_mode | stat.S_IEXEC)
            sets_def = lift_gate.expand_sets(__import__('tomllib').load(open(sets, 'rb')))
            self.assertEqual(sets_def[0]['names_from'], 'offline:0001')
            self.assertNotIn('names_from', sets_def[1])
            out = os.path.join(d, 'out')
            self.assertIsNone(lift_gate.lift_set(fake, sets_def[0], out)['error'])
            self.assertIsNone(lift_gate.lift_set(fake, sets_def[1], out)['error'])


class Cache(unittest.TestCase):
    """--cache: a second snapshot with the same binary and inputs runs nothing."""
    setUp, tearDown = LiftGate.setUp, LiftGate.tearDown


    def cached_snap(self, label, blocks, exit=0):
        fake = os.path.join(self.dir.name, 'fake')
        if not os.path.exists(fake):
            with open(fake, 'w') as f:
                f.write(FAKE.format(python=sys.executable, blocks=blocks, exit=exit).replace(
                    'import os, sys\n', "import os, sys\nopen(sys.argv[0] + '.runs', 'a').write('x')\n", 1))
            os.chmod(fake, os.stat(fake).st_mode | stat.S_IEXEC)
        out = os.path.join(self.dir.name, label)
        return lift_gate.snapshot(fake, self.sets, out, 1, os.path.join(self.dir.name, 'cache'))

    def runs(self):
        path = os.path.join(self.dir.name, 'fake.runs')
        return len(open(path).read()) if os.path.exists(path) else 0

    def text(self, label):
        with open(os.path.join(self.dir.name, label, 'lift1', 'FC1.scl')) as f:
            return f.read()

    def test_a_hit_runs_nothing_and_brings_the_texts(self):
        first = self.cached_snap('a', [('FC1', 'lifted', 'x')])
        second = self.cached_snap('b', [('FC1', 'lifted', 'x')])
        self.assertEqual(self.runs(), 1)
        self.assertEqual(first['sets'], second['sets'])
        self.assertEqual(self.text('b'), 'x')

    def test_a_touched_input_is_a_miss(self):
        self.cached_snap('a', [('FC1', 'lifted', 'x')])
        with open(os.path.join(self.dir.name, 'oracle', 'lift1', 'new.awl'), 'w') as f:
            f.write('more')
        self.cached_snap('b', [('FC1', 'lifted', 'x')])
        self.assertEqual(self.runs(), 2)

    def test_a_failed_set_is_not_cached(self):
        self.cached_snap('a', [('FC1', 'lifted', 'x')], exit=3)
        snap = self.cached_snap('b', [('FC1', 'lifted', 'x')], exit=3)
        self.assertEqual(self.runs(), 2)
        self.assertIsNotNone(snap['sets']['lift1']['error'])

    def test_a_cache_on_another_file_system_is_copied(self):
        def cross_device(src, dst):
            raise OSError(errno.EXDEV, 'Invalid cross-device link')
        with mock.patch.object(lift_gate.os, 'link', cross_device):
            self.cached_snap('a', [('FC1', 'lifted', 'x')])
            self.cached_snap('b', [('FC1', 'lifted', 'x')])
        self.assertEqual(self.runs(), 1)
        self.assertEqual(self.text('b'), 'x')


if __name__ == '__main__':
    unittest.main()
