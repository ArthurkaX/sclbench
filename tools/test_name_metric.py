#!/usr/bin/env python3
"""Tests of name_metric.py on synthetic data (a fake sclbench): python3 -I tools/test_name_metric.py"""
import contextlib
import io
import json
import os
import stat
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import name_metric as nm  # noqa: E402

# One fake store per path name; the fake CLI answers `names`, `symbols`, `vars`, `context` from it.
STORES = {
    'truth': dict(
        symbols=[('FB 10', 'FB', 'PumpCtl', ''), ('M 1.0', 'BOOL', 'M 1.0', ''), ('M 1.1', 'BOOL', 'RunMem', 'run'),
                 ('I 0.0', 'BOOL', 'StartPb', ''), ('M 9.0', 'BOOL', 'AreaM9_0', '')],
        vars={'FB10': [('IN0', 'Enable', ''), ('IN1', 'Level', ''), ('STAT2', 'Cnt', '')]}),
    'a': dict(
        symbols=[('FB 10', 'FB', 'FB 10', 'PumpCtrl'), ('M 1.0', 'BOOL', 'M 1.0', 'Flag'), ('M 1.1', 'BOOL', 'M 1.1', 'runmem'),
                 ('I 0.0', 'BOOL', 'I 0.0', 'StartPb'), ('M 9.0', 'BOOL', 'M 9.0', 'Mem')],
        vars={'FB10': [('IN0', 'IN0', 'En'), ('IN1', 'IN1', 'Lvl'), ('STAT2', 'STAT2', 'Cnt')]}),
    'b': dict(
        symbols=[('FB 10', 'FB', 'FB 10', 'PumpCtrl'), ('M 1.0', 'BOOL', 'M 1.0', ''), ('M 1.1', 'BOOL', 'M 1.1', 'RunMem'),
                 ('I 0.0', 'BOOL', 'I 0.0', 'StartPb'), ('M 9.0', 'BOOL', 'M 9.0', '')],
        vars={'FB10': [('IN0', 'IN0', 'En'), ('IN1', 'IN1', 'Level'), ('STAT2', 'STAT2', 'Cnt')]}),
    'c': dict(
        symbols=[('FB 10', 'FB', 'FB 10', 'PumpRun'), ('M 1.0', 'BOOL', 'M 1.0', ''), ('M 1.1', 'BOOL', 'M 1.1', 'RunMem'),
                 ('I 0.0', 'BOOL', 'I 0.0', 'StartPb'), ('M 9.0', 'BOOL', 'M 9.0', '')],
        vars={'FB10': [('IN0', 'IN0', 'En'), ('IN1', 'IN1', ''), ('STAT2', 'STAT2', 'Cnt')]}),
}
FAKE = r'''#!/usr/bin/env python3
import json, sys
stores = json.load(open(sys.argv[0] + '.json'))
cmd, path = sys.argv[1], sys.argv[2].rsplit('/', 1)[-1].replace('.sclb', '')
s = stores[path]
nid = [100]
def prop(name):
    if not name:
        return []
    nid[0] += 1
    return [{"id": nid[0], "name": name, "why": ""}]
if cmd == 'symbols':
    out = [{"var": a, "section": "SYMBOL", "declared": n, "name": n, "type": t, "comment": "", "users": [{"block": "FC1", "times": 1}],
            "proposed": prop(p)} for a, t, n, p in s['symbols']]
elif cmd == 'vars':
    rows = s['vars'].get(sys.argv[3])
    if rows is None:
        print(sys.argv[3] + ' is an instance of FB1: its members are named in FB1'); sys.exit()
    out = [{"var": v, "section": "VAR", "declared": n, "name": n, "type": "INT", "comment": "", "proposed": prop(p), "unused": False}
           for v, n, p in rows]
elif cmd == 'names':
    out = [{"id": i, "comment": "c" if i % 2 else "", "source": "agent"} for i in range(100, 130)]
elif cmd == 'context':
    out = {"code": "BEGIN\n  #IN0 := 1;\nEND", "uses": []}
print(json.dumps(out))
'''


def truth_row(kind, item, truth, proposed, comment='', none=False):
    return dict(label='x', kind=kind, item=item, type='', truth=truth, truth_comment='', proposed=proposed,
                proposed_comment=comment, source='agent', unused=False, none=none)


class Units(unittest.TestCase):
    def test_none_rules(self):
        self.assertTrue(nm.has_no_name('symbol', 'M 1.0', 'M 1.0'))
        self.assertTrue(nm.has_no_name('symbol', 'M 200.0', 'AreaM200_0'))
        self.assertTrue(nm.has_no_name('symbol', 'M 1.0', ''))
        self.assertFalse(nm.has_no_name('symbol', 'M 1.0', 'RunMem'))
        self.assertTrue(nm.has_no_name('var', 'FB10.IN0', 'IN0'))
        self.assertTrue(nm.has_no_name('var', 'DB5.STAT2.STAT7', 'Cfg.STAT7'))
        self.assertFalse(nm.has_no_name('var', 'FB10.IN0', 'Input0'))

    def test_cached_none_holds_for_every_proposal(self):
        # the judges found no name of the truth's own once: every label skips that item
        rows = [truth_row('var', 'FB1.IN0', 'w3', 'Foo'), truth_row('var', 'FB1.IN0', 'w3', 'Bar')]
        cache = {('var', 'FB1.IN0', 'w3', 'Foo'): 'none'}
        self.assertEqual(nm.to_judge(rows, cache), [])

    def test_read_cache_strips_and_drops_unknown(self):
        with tempfile.TemporaryDirectory() as d:
            f = os.path.join(d, 'c.tsv')
            with open(f, 'w') as h:
                h.write('kind\titem\ttruth\tproposed\tmajority\n'
                        'var\tA.IN0\tX\tY\t Same \nvar\tA.IN1\tX\tY\tsmae\nvar\tA.IN2\tX\tY\t\n')
            with contextlib.redirect_stderr(io.StringIO()):
                got = nm.read_cache([f])
            self.assertEqual(got, {('var', 'A.IN0', 'X', 'Y'): 'same'})

    def test_pick_takes_an_accepted_name_when_none_waits(self):
        rec = lambda declared, name, proposed=(): dict(declared=declared, name=name, comment='c', proposed=list(proposed))
        self.assertEqual(nm.pick(rec('IN0', 'IN0'), {}), ('', '', ''))
        self.assertEqual(nm.pick(rec('IN0', 'RunEnable'), {}), ('RunEnable', 'c', 'accepted'))
        self.assertEqual(nm.pick(rec('STAT2.STAT7', 'Cfg.STAT7'), {}), ('', '', ''))
        newer = [dict(id=1, name='Old'), dict(id=2, name='Run')]
        self.assertEqual(nm.pick(rec('IN0', 'Given', newer), {2: ('pc', 'agent')}), ('Run', 'pc', 'agent'))

    def test_majority(self):
        self.assertEqual(nm.majority(['same', 'close', 'close']), 'close')
        self.assertEqual(nm.majority(['same', 'close', 'wrong']), 'close')
        self.assertEqual(nm.majority(['same', 'wrong']), 'close')
        self.assertEqual(nm.majority(['wrong']), 'wrong')
        self.assertEqual(nm.majority(['none', 'none', 'same']), 'none')
        self.assertEqual(nm.majority(['none', 'same', 'close']), 'close')

    def test_to_judge_skips_equal_cached_and_duplicates(self):
        rows = [truth_row('var', 'FB1.IN0', 'Enable', 'enable'), truth_row('var', 'FB1.IN1', 'Level', 'Lvl'),
                truth_row('var', 'FB1.IN1', 'Level', 'Lvl'), truth_row('var', 'FB1.IN2', 'Cnt', 'Count'),
                truth_row('var', 'FB1.IN3', 'X', ''), truth_row('symbol', 'M 1.0', 'M 1.0', 'Flag', none=True)]
        cache = {('var', 'FB1.IN2', 'Cnt', 'Count'): 'same'}
        out = nm.to_judge(rows, cache)
        self.assertEqual([r['item'] for r in out], ['FB1.IN1'])

    def test_tally_columns(self):
        rows = [truth_row('var', 'FB1.IN0', 'Enable', 'Enable', 'c'), truth_row('var', 'FB1.IN1', 'Level', 'Lvl'),
                truth_row('var', 'FB2.IN1', 'Mode', 'Lvl'), truth_row('var', 'FB2.IN2', 'Go', ''),
                truth_row('var', 'FB2.IN3', 'Q', 'Pump')]
        v = {('var', 'FB1.IN1', 'Level', 'Lvl'): 'close', ('var', 'FB2.IN1', 'Mode', 'Lvl'): 'wrong'}
        t = nm.tally_label(rows, v)['var']
        self.assertEqual((t['items'], t['proposed'], t['same'], t['exact'], t['close'], t['wrong'], t['unjudged'], t['unnamed']),
                         (5, 4, 1, 1, 1, 1, 1, 1))
        self.assertEqual((t['with_comment'], t['short'], t['rep_names'], t['rep_rows']), (1, 4, 1, 2))
        self.assertEqual(t['median_len'], 3.5)

    def test_read_judges(self):
        with tempfile.TemporaryDirectory() as d:
            idx = os.path.join(d, 'index.tsv')
            with open(idx, 'w') as h:
                h.write('id\tkind\titem\ttruth\tproposed\n0\tvar\tFB1.IN1\tLevel\tLvl\n1\tvar\tFB1.IN2\tCnt\tN\n')
            files = []
            for i, vs in enumerate([('same', 'wrong'), ('close', 'wrong'), ('close', 'wrong')]):
                f = os.path.join(d, f'j{i}.tsv')
                with open(f, 'w') as h:
                    h.write('id\tverdict\n0\t%s\n1\t%s\n' % vs)
                files.append(f)
            got = nm.read_judges(idx, files)
            self.assertEqual(got[('var', 'FB1.IN1', 'Level', 'Lvl')], 'close')
            self.assertEqual(got[('var', 'FB1.IN2', 'Cnt', 'N')], 'wrong')


    def test_dedup_options(self):
        raw = [('truth', 'Enable', 'tcom'), ('m1', 'En', 'c1'), ('m2', 'En', 'c2'), ('m3', 'En', 'c1'), ('m4', 'Enable', '')]
        got = nm.dedup_options(raw, include_comments=False)
        self.assertEqual(got, [(('truth', 'm4'), 'Enable', ''), (('m1', 'm2', 'm3'), 'En', '')])
        got_c = nm.dedup_options(raw, include_comments=True)
        self.assertEqual(got_c, [
            (('truth',), 'Enable', 'tcom'),
            (('m1', 'm3'), 'En', 'c1'),
            (('m2',), 'En', 'c2'),
            (('m4',), 'Enable', ''),
        ])

    def test_stratum_and_block_of_item(self):
        self.assertEqual((nm.stratum_of_item('FB10.IN0'), nm.block_of_item('FB10.IN0')), ('FB', 'FB10'))
        self.assertEqual((nm.stratum_of_item('FC5.TEMP1'), nm.block_of_item('FC5.TEMP1')), ('FC', 'FC5'))
        self.assertEqual((nm.stratum_of_item('DB20.STAT3.STAT1'), nm.block_of_item('DB20.STAT3.STAT1')), ('DB', 'DB20'))
        self.assertEqual((nm.stratum_of_item('DB 127'), nm.block_of_item('DB 127')), ('symbol', 'DB 127'))
        self.assertEqual((nm.stratum_of_item('M 1.1'), nm.block_of_item('M 1.1')), ('symbol', 'SYMBOLS'))

    def test_render_html_self_contained_and_comments(self):
        items = [dict(n=1, item='FB10.IN0', block='FB10', type='BOOL', use='#IN0 := 1;',
                      opts=[('A', 'Enable', 'pump enable'), ('B', 'En', '')])]
        page = nm.render_html(items)
        self.assertNotIn('http://', page)
        self.assertNotIn('https://', page)
        self.assertNotIn('<link', page)
        self.assertIn('data-hash="', page)
        self.assertIn('value="bad"', page)
        self.assertIn('value="unclear"', page)
        self.assertIn('// pump enable', page)
        self.assertIn('localStorage', page)
        self.assertIn('new Blob', page)

    def test_ab_tally(self):
        with tempfile.TemporaryDirectory() as d:
            key = os.path.join(d, 'ab-key.tsv')
            votes = os.path.join(d, 'votes.tsv')
            with open(key, 'w') as f:
                f.write('n\titem\tA\tB\tC\n'
                        '1\tFB10.IN0\ttruth\tm1,m2\t\n'
                        '2\tFC5.TEMP0\tm1\ttruth,m2\t\n'
                        '3\tDB20.STAT1\ttruth\tm1\tm2\n'
                        '4\tM 1.0\tm2\ttruth\tm1\n'
                        '5\tDB 10\ttruth\tm1\tm2\n'
                        '6\tFB10.IN1\ttruth\tm1\tm2\n')
            with open(votes, 'w') as f:
                f.write('id\tchoice\tnote\n'
                        '1\tB\tshared m1+m2\n'
                        '2\tB\tshared truth+m2\n'
                        '3\tbad\tnone good\n'
                        '4\tunclear\tno context\n'
                        '5\tA\tsole truth\n'
                        '6\t\t\n')
            res = nm.ab_tally(key, votes)
            self.assertEqual((res['total'], res['voted'], res['unanswered'], res['picked'],
                              res['bad'], res['unclear'], res['shared_votes']),
                             (6, 5, 1, 3, 1, 1, 2))
            self.assertEqual(res['wins'], {'m1': 1, 'm2': 2, 'truth': 2})
            self.assertEqual(res['sole'], {'truth': 1})
            self.assertEqual(res['shared'], {'m1': 1, 'm2': 2, 'truth': 1})
            self.assertEqual(res['by_kind']['FB']['voted'], 1)
            self.assertEqual(res['by_kind']['FC']['wins']['truth'], 1)
            self.assertEqual(res['by_kind']['DB']['bad'], 1)
            self.assertEqual(res['by_kind']['symbol']['unclear'], 1)
            self.assertEqual(res['by_kind']['symbol']['wins']['truth'], 1)

            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                nm.main(['ab-tally', key, votes])
            txt = out.getvalue()
            self.assertIn('## By label', txt)
            self.assertIn('## By kind', txt)
            self.assertIn('| truth | 2 | 40 % | 67 % | 1 | 1 |', txt)
            self.assertIn('| m2 | 2 | 40 % | 67 % | 0 | 2 |', txt)
            self.assertIn('| DB | 1 | 1 | 1 (100 %) | 0 (0 %) |', txt)


class EndToEnd(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        d = self.dir.name
        self.bin = os.path.join(d, 'fake')
        with open(self.bin, 'w') as f:
            f.write(FAKE)
        os.chmod(self.bin, os.stat(self.bin).st_mode | stat.S_IXUSR)
        with open(self.bin + '.json', 'w') as f:
            json.dump(STORES, f)
        self.paths = {k: os.path.join(d, k + '.sclb') for k in STORES}

    def tearDown(self):
        self.dir.cleanup()

    @staticmethod
    def read(path):
        with open(path) as f:
            return f.read()

    def call(self, *args):
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
            nm.main([args[0], self.bin, self.paths['truth'], f"a={self.paths['a']}", f"b={self.paths['b']}", *args[1:]])
        return out.getvalue()

    def test_pairs_and_none(self):
        rows = [r.split('\t') for r in self.call('pairs').splitlines()[1:]]
        self.assertEqual(len(rows), 2 * 8)  # 2 labels x (5 symbols + 3 variables)
        self.assertTrue(any(r[:2] + r[2:3] + r[4:5] + r[6:7] == ['a', 'var', 'FB10.IN0', 'Enable', 'En'] for r in rows))
        self.assertEqual([r[2] for r in rows if r[0] == 'a' and r[6] == ''], [])

    def test_judge_sheet(self):
        out = os.path.join(self.dir.name, 'sheets')
        self.call('judge-sheet', '--out', out, '--rows', '2')
        with open(os.path.join(out, 'index.tsv')) as f:
            items = [l.split('\t')[1:] for l in f.read().splitlines()[1:]]
        # equal pairs (case aside: runmem, StartPb, Cnt, Level), nameless truth (M 1.0, M 9.0) are not asked
        got = sorted((k, i, t, p) for k, i, t, p in items)
        self.assertEqual(got, [('block', 'FB 10', 'PumpCtl', 'PumpCtrl'), ('var', 'FB10.IN0', 'Enable', 'En'),
                               ('var', 'FB10.IN1', 'Level', 'Lvl')])
        self.assertEqual(len(got), len(set(got)))
        self.assertEqual(len([f for f in os.listdir(out) if f.startswith('sheet-')]), -(-len(got) // 2))

    def test_tally_with_cache(self):
        cache = os.path.join(self.dir.name, 'cache.tsv')
        with open(cache, 'w') as f:
            f.write('kind\titem\ttruth\tproposed\tmajority\n'
                    'block\tFB 10\tPumpCtl\tPumpCtrl\tclose\nvar\tFB10.IN0\tEnable\tEn\tsame\n'
                    'var\tFB10.IN1\tLevel\tLvl\tclose\n')
        text = self.call('tally', '--cache', cache)
        self.assertEqual(text.count('## '), 2)
        rows = [l for l in text.splitlines() if l.startswith('| var')]
        self.assertTrue(rows[0].startswith('| var | 3 | 3 | 2 (67 %; 1) | 1 (33 %) | 0 (0 %) | 0 |'), rows[0])

    def test_ab_blind(self):
        out1 = os.path.join(self.dir.name, 'ab1')
        out2 = os.path.join(self.dir.name, 'ab2')
        self.call('ab', '--out', out1, '--n', '3', '--seed', '7')
        self.call('ab', '--out', out2, '--n', '3', '--seed', '7')
        md, page, key = (self.read(os.path.join(out1, n)) for n in ('ab.md', 'ab.html', 'ab-key.tsv'))
        # Reproducible by --seed
        for n in ('ab.md', 'ab.html', 'ab-key.tsv'):
            self.assertEqual(self.read(os.path.join(out1, n)), self.read(os.path.join(out2, n)))
        key_lines = key.splitlines()
        # In STORES all 3 candidate items have a duplicate pair (a==b or truth==b), so deduplicated to A, B
        self.assertEqual(key_lines[0].split('\t'), ['n', 'item', 'A', 'B'])
        self.assertTrue(any(',' in line for line in key_lines[1:]))
        self.assertNotIn('truth', md + page)
        self.assertIn('<input type="radio"', page)
        self.assertIn('FB10.IN0', md)

    def test_ab_sample_reuse_and_no_truth_comments(self):
        out1 = os.path.join(self.dir.name, 'ab_base')
        out2 = os.path.join(self.dir.name, 'ab_plus_c')
        out3 = os.path.join(self.dir.name, 'ab_comments')
        self.call('ab', '--out', out1, '--n', '3', '--seed', '7')
        key1_rows = [l.split('\t') for l in self.read(os.path.join(out1, 'ab-key.tsv')).splitlines()[1:]]
        items1 = [r[1] for r in key1_rows]

        # Reuse sample with a 3rd label c (c named FB 10 uniquely, matched a/b on FB10.IN0, missed FB10.IN1)
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            nm.main(['ab', self.bin, self.paths['truth'],
                     f"a={self.paths['a']}", f"b={self.paths['b']}", f"c={self.paths['c']}",
                     '--sample', os.path.join(out1, 'ab-key.tsv'), '--out', out2, '--seed', '9'])
        key2_lines = self.read(os.path.join(out2, 'ab-key.tsv')).splitlines()
        self.assertEqual(key2_lines[0].split('\t'), ['n', 'item', 'A', 'B', 'C'])
        key2_by_item = {r.split('\t')[1]: [c for c in r.split('\t')[2:] if c] for r in key2_lines[1:]}
        self.assertEqual([r.split('\t')[1] for r in key2_lines[1:]], items1)
        # FB 10: truth, a,b, c -> 3 options
        self.assertEqual(len(key2_by_item['FB 10']), 3)
        self.assertIn('c', key2_by_item['FB 10'])
        # FB10.IN0: c shares 'En' with a and b -> merged into a,b,c
        self.assertTrue(any(set(cell.split(',')) == {'a', 'b', 'c'} for cell in key2_by_item['FB10.IN0']))
        # FB10.IN1: c did not name it -> c absent from options
        self.assertFalse(any('c' in cell.split(',') for cell in key2_by_item['FB10.IN1']))
        self.assertNotIn('truth', self.read(os.path.join(out2, 'ab.html')))

        # Second sheet over same items: --no-truth --comments
        self.call('ab', '--sample', os.path.join(out1, 'ab-key.tsv'), '--out', out3,
                  '--seed', '11', '--no-truth', '--comments')
        key3_text = self.read(os.path.join(out3, 'ab-key.tsv'))
        page3 = self.read(os.path.join(out3, 'ab.html'))
        self.assertEqual([r.split('\t')[1] for r in key3_text.splitlines()[1:]], items1)
        self.assertNotIn('truth', key3_text)
        self.assertNotIn('truth', page3)
        self.assertIn('// c', page3)


if __name__ == '__main__':
    unittest.main()
