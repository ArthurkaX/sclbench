"""Tests of fuzz.py: python3 -I tools/test_fuzz.py (no VM needed)."""
import itertools
import os
import random
import re
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fuzz  # noqa: E402
import recompile_gate  # noqa: E402

# a name that is an absolute address or an area writes no block
ADDRESS = re.compile(r'^(?:[A-Z]{1,2}\d+|[cCtTqQiIeEaAmM]\d+|db\d+|fc\d+|fb\d+)$')
KEYWORDS = {'IF': 'if', 'CASE': 'case', 'FOR': 'for', 'WHILE': 'while', 'REPEAT': 'repeat',
            'EXIT': 'exit', 'CONTINUE': 'continue', 'RETURN': 'return'}


class Generate(unittest.TestCase):
    def setUp(self):
        self.files, meta = fuzz.generate([7], 40, 20000)
        self.meta = meta['seeds'][0]

    def test_same_seed_same_sources(self):
        self.assertEqual(fuzz.generate([7], 40, 20000)[0], self.files)

    def test_a_block_does_not_depend_on_the_others(self):
        fewer = fuzz.generate([7], 10, 20000)[0]
        self.assertEqual(fewer, {name: self.files[name] for name in fewer})

    def test_seeds_of_a_batch_are_the_seeds_alone_renumbered(self):
        files, meta = fuzz.generate([7, 8], 40, 20000)
        self.assertEqual([run['seed'] for run in meta['seeds']], [7, 8])
        self.assertEqual(meta['seeds'][0]['cases'], self.meta['cases'])
        alone = fuzz.generate([8], 40, 20000)[0]
        for name, text in alone.items():
            number = re.search(r'\d+', name.split('_')[1]).group()
            if int(number) < 20000 + fuzz.HELPERS:
                self.assertEqual(files[name], text)
                continue
            moved = str(int(number) + 40)
            self.assertEqual(files[name.replace(number, moved)], text.replace(number, moved))
        blocks = [c['block'] for run in meta['seeds'] for c in run['cases']]
        self.assertEqual(len(blocks), len(set(blocks)))

    def test_every_pair_of_feature_values_occurs(self):
        self.assertEqual(self.meta['uncovered_pairs'], 0)
        rows = [c['features'] for c in self.meta['cases']]
        for a, b in itertools.combinations(fuzz.PAIRED, 2):
            for x, y in itertools.product((False, True), repeat=2):
                self.assertTrue(any(r[a] == x and r[b] == y for r in rows), (a, x, b, y))

    def test_a_block_holds_its_constructs_and_options(self):
        for case in self.meta['cases']:
            name, has = case['block'], case['features']
            text = self.files[f'a_{name}.scl']
            body = text.split('\nBEGIN\n', 1)[1]
            for word, feature in KEYWORDS.items():
                if has[feature]:
                    self.assertRegex(body, rf'\b{word}\b', (name, feature))
            for construct in ('case', 'while', 'repeat'):
                if not has[construct]:
                    self.assertNotRegex(body, rf'\b{construct.upper()}\b', (name, construct))
            self.assertEqual('FUNCTION_BLOCK' in text, has['fb'])
            self.assertIn(f"Scl_SetOKFlag:='{'y' if has['ok'] else 'n'}'", text)
            if has['call']:
                self.assertIn('FC20001(', body)
            if has['db']:
                self.assertIn('DB20000.', text)
            if has['fbcall']:
                self.assertIn('inst(' if has['fb'] else 'FB20002.DB20003(', body)
            # an FC has no statics to hold a multi-instance
            self.assertEqual('  inst : FB20002;' in text, has['fbcall'] and has['fb'], name)
            for feature, types in fuzz.EXTRA.items():
                declared = re.findall(r'^\s+\w+ : (\w+);', text, re.M)
                self.assertEqual(any(t in declared for t in types), has[feature], (name, feature))
            for feature, sign in LATER_SIGNS.items():
                if has[feature]:
                    self.assertRegex(body, sign, (name, feature))
            # what no construct drawn before LATER writes
            if not has['copyconv']:
                self.assertNotRegex(text, r'TOD|DATE', name)
            if not has['heldcall']:
                self.assertNotIn('FC20004(', body, name)
            if not has['constcmp']:
                self.assertFalse(any(c in body for ty, cs in fuzz.CONSTANTS.items() if ty != 'INT'
                                     for c in cs), name)
            self.assertEqual(bool(re.search(r'[zg]arr\[', body)), has['zeroelem'], name)

    def test_later_constructs_keep_the_blocks_drawn_before_them(self):
        """A block drawn as if it had none of the LATER constructs holds the lines of
        this one less theirs: those drawn before them stay, in their order."""
        for i, case in enumerate(self.meta['cases']):
            name = case['block']
            earlier = case['features'] | dict.fromkeys(fuzz.LATER, False)
            alone = fuzz.Block(random.Random(f'7:{i}'), earlier, 20000, 'FC20001',
                               ('FB20002', 'DB20003'), 'FC20004').source(name)
            lines = iter(self.files[f'a_{name}.scl'].splitlines()[1:])
            for line in alone.splitlines()[1:]:  # the pragma: copyconv draws the OK flag
                self.assertIn(line, lines, name)

    def test_lines_and_names_compile(self):
        for name, text in self.files.items():
            self.assertTrue(all(len(line) <= fuzz.MAX_LINE for line in text.splitlines()), name)
            for decl in re.findall(r'^\s+(\w+) : [A-Z]', text, re.M):
                self.assertNotRegex(decl, ADDRESS, (name, decl))
                self.assertNotEqual(decl.lower(), 'q', name)

    def test_the_db_and_the_helper_sort_first(self):
        names = sorted(self.files)
        self.assertEqual(names[:5], ['0_DB20000.scl', '1_FC20001.scl', '2_FB20002.scl',
                                     '3_DB20003.scl', '4_FC20004.scl'])


# a line each LATER construct writes: `Block.later_copyconv`'s comparison, its
# conversion there and back, its durations; a call beside a held operand; a typed
# constant on either side; an element times zero
LATER_SIGNS = {
    'copyconv': '|'.join([rf'{c.to}\(.*\) (?:[<>]=?|=|<>) {c.to}\(|{c.back}\({c.to}\('
                          for c in fuzz.COPIES]
                         + [r'DINT_TO_TIME\(.*\) [-+] DINT_TO_TIME\(', r'DINT_TO_TOD\(.*\) [-+] ',
                            r'TIME_TO_DINT\(DINT_TO_(?:TOD|DATE)\(']),
    'heldcall': r'[\w\])] [-+*] FC2000[14]\(|DINT_TO_TIME\(FC20004\(',
    'constcmp': '(?m)' + '|'.join(rf':= (?:{re.escape(c)} \S+ .+|.+ \S+ {re.escape(c)});$'
                                  for cs in fuzz.CONSTANTS.values() for c in cs),
    'zeroelem': r'(?:zarr|garr)\[\w+\] \* 0;|:= 0 \* (?:DB20000\.)?(?:zarr|garr)\[',
}


class Later(unittest.TestCase):
    def setUp(self):
        self.files, meta = fuzz.generate(list(range(1, 21)), 40, 20000)
        self.cases = [c for run in meta['seeds'] for c in run['cases']]

    def test_an_element_times_zero_by_a_variable_index_only_without_the_check(self):
        """With Scl_MonitorArrayLimits SCL fails inside on `arr[i] * 0` now and then
        (oracle ord1): there the index is a literal, without it a variable too."""
        indexes = {'y': set(), 'n': set()}
        for name, text in self.files.items():
            limits = re.search(r"Scl_MonitorArrayLimits:='(\w)'", text)
            for index in re.findall(r'(?:zarr|garr)\[([^\]]+)\]', text):
                indexes[limits[1]].add(index.isdigit())
        self.assertEqual(indexes, {'y': {True}, 'n': {False}})

    def test_copy_conversions_take_the_ok_flag_at_their_own_rate(self):
        """Their code is the range check of Scl_SetOKFlag (oracle lift808 FC25120)."""
        def share(blocks):
            return sum(c['features']['ok'] for c in blocks) / len(blocks)
        self.assertGreater(share([c for c in self.cases if c['features']['copyconv']]), 0.3)
        self.assertLess(share([c for c in self.cases if not c['features']['copyconv']]), 0.15)

    def test_a_typed_constant_stands_on_either_side_and_in_a_run(self):
        sides, runs = set(), 0
        for text in self.files.values():
            lines = text.splitlines()
            for at, line in enumerate(lines):
                for c in (c for cs in fuzz.CONSTANTS.values() for c in cs if ' ' not in c):
                    if re.search(rf':= {re.escape(c)} (?:[<>]=?|=|<>) ', line):
                        sides.add('left')
                    if re.search(rf' (?:[<>]=?|=|<>) {re.escape(c)};$', line):
                        sides.add('right')
                    if line.endswith(f' := {c};') and at + 1 < len(lines) \
                            and re.search(rf'\b{re.escape(c)}\b', lines[at + 1]):
                        runs += 1
        self.assertEqual(sides, {'left', 'right'})
        self.assertGreater(runs, 10)

    def test_a_comparison_of_copies_names_no_variable_twice(self):
        """`DINT_TO_TOD(v + 0) = DINT_TO_TOD(v)` would fold: the operands share no name."""
        names = lambda e: set(re.findall(r'[a-z]\w*', e))  # noqa: E731
        for name, text in self.files.items():
            for c in fuzz.COPIES:
                for found in re.finditer(rf':= {c.to}\((.*)\) (?:[<>]=?|=|<>) {c.to}\((.*)\);$',
                                         text, re.M):
                    self.assertFalse(names(found[1]) & names(found[2]), (name, found[0]))

    def test_an_operand_folding_to_a_constant(self):
        cases = [('v - v', True), ('(rec.mdint - rec.mdint)', True), ('(v MOD v)', True),
                 ('a[1] / a[1]', True), ('(v * 0)', True), ('ABS(0)', True), ('DINT#5', True),
                 ('(3 + 4)', True), ('v - w', False), ('rec.mdint', False), ('-v', False),
                 ('FC20004(a := v)', False)]
        for text, folds in cases:
            self.assertEqual(fuzz.constant_operand(text), folds, text)


class Constants(unittest.TestCase):
    def test_literal_factors_multiply_through_brackets(self):
        cases = [('DINT#70000', 70000), ('-DINT#70000', -70000), ('(v * DINT#70000)', 70000),
                 ('((v * 3) * DINT#5)', 15), ('-(v * DINT#7)', 7), ('(v - DINT#70000)', 1),
                 ('v', 1), ('(a + b) * 3', 3)]
        for text, factor in cases:
            self.assertEqual(fuzz.constant_factor(text), factor, text)

    def test_no_product_of_literals_overflows(self):
        files, _ = fuzz.generate([98], 40, 20000)  # seed 98 drew FC20136
        for name, text in files.items():
            for left, right in re.findall(r'(-?DINT#\d+) \* (\([^()]*\))', text):
                product = fuzz.constant_factor(left) * fuzz.constant_factor(right)
                self.assertLess(abs(product), 2 ** 31, (name, left, right))

    def test_a_zero_quotient_of_literals_is_a_zero(self):
        cases = [('(3 / 255)', True), ('(DINT#3 / DINT#255)', True), ('(-3 / 255)', True),
                 ('(3 / 2)', False), ('(v / 255)', False), ('3', False)]
        for text, zero in cases:
            self.assertEqual(fuzz.zero_quotient(text), zero, text)

    def test_a_quotient_or_remainder_of_literals_folds_toward_zero(self):
        cases = [('(7 MOD 3)', 1), ('(-7 MOD 3)', -1), ('(7 / 3)', 2), ('(DINT#9 / 9)', 1),
                 ('(1 + 0)', 1), ('(7 MOD 0)', None), ('v', None)]
        for text, value in cases:
            self.assertEqual(fuzz.literal_value(text), value, text)

    def test_no_function_of_a_folded_literal_nor_mod_of_one(self):
        # seeds 168 and 181 drew LN(0.0 / 0.0) and `.. MOD (7 MOD 3)` (fz1119n167)
        files, _ = fuzz.generate(list(range(167, 183)), 40, 20000)
        for name, text in files.items():
            self.assertNotRegex(text, r'(?:LN|SQRT)\(0\.0\)', name)
            self.assertNotRegex(text, r'\] *\) MOD \(7 MOD 3\)', name)

    def test_an_instance_call_without_a_target_keeps_the_call(self):
        files, _ = fuzz.generate([124], 40, 20000)  # every INT a loop counter there
        self.assertTrue(files)

    def test_no_zero_quotient_beside_a_call(self):
        # seed 107 drew FB20173, FB20174 since the DINT helper
        files, _ = fuzz.generate(list(range(103, 119)), 40, 20000)
        self.assertTrue(any('FB20174' in name for name in files))
        for name, text in files.items():
            for found in re.finditer(r'\((-?\d+) / (\d+)\) (?:\*|/|MOD) \(?FC20001', text):
                self.assertGreaterEqual(abs(int(found[1])), int(found[2]), (name, found[0]))


    def test_an_operand_of_literals_folds_through_abs(self):
        cases = [('ABS(0)', 0), ('(ABS(0))', 0), ('ABS(-1)', 1), ('ABS(ABS(0))', 0), ('-1', -1),
                 ('DINT#0', 0), ('(3 / 255)', 0), ('(7 MOD 3)', 1), ('(0 + 0)', 0), ('2', 2),
                 ('ABS(v)', None), ('(v - v)', None), ('arrv[kidx]', None),
                 ('ABS(v) - ABS(w)', None)]
        for text, value in cases:
            self.assertEqual(fuzz.folds_to(text), value, text)

    def test_a_real_zero_naming_a_variable_leaves_the_variable(self):
        cases = [('v - v', 'v'), ('(rec.mreal - rec.mreal)', 'rec.mreal'), ('0.0 * v', 'v'),
                 ('v * 0.0', 'v'), ('0.0 / v', 'v'), ('0.0 * (v + w)', '(v + w)'),
                 ('v / 0.0', None), ('v + 0.0', None), ('1.5 * v', None), ('v - w', None),
                 ('x + (y * 0.0)', None)]
        for text, rest in cases:
            self.assertEqual(fuzz.zero_real(text), rest, text)

    def test_the_blocks_step7_refused_in_fz1121_are_drawn_without_their_cause(self):
        # oracle gf1121a: FC21902 `LN(0.0 * v)`, FC21905 `ABS(0) / ABS(arrv[kidx])` and
        # FC21908 `1 MOD (arrv[1] + arrv[kidx])` are refused at Scl_CreateDebugInfo off;
        # the seeds draw them one number up since the DINT helper
        for seed, block, refused in [(963, 'FC20038', 'LN(0.0 * tmpre10)'),
                                     (1010, 'FC20035', 'ABS(0) / ABS(arrv[kidx])'),
                                     (910, 'FC20029', '1 MOD (arrv[1] + arrv[kidx])')]:
            text = fuzz.generate([seed], 40, 20000)[0][f'a_{block}.scl']
            self.assertNotIn(refused, text, (seed, block))
        text = fuzz.generate([963], 40, 20000)[0]['a_FC20038.scl']
        self.assertIn('tmpre10 := LN(tmpre10);', text)

    def test_a_word_zero_holds_through_and(self):
        cases = [('(v XOR v)', True), ('16#0', True), ('W#16#0', True), ('DW#16#0', True),
                 ('B#16#0', True), ('(rec.mword XOR rec.mword)', True),
                 ('((v XOR v) AND w)', True), ('w AND 16#0', True), ('(v XOR w)', False),
                 ('16#10', False), ('(v XOR v) OR w', False), ('INT_TO_WORD(v - v)', False)]
        for text, zero in cases:
            self.assertEqual(fuzz.word_zero(text), zero, text)

    def test_the_word_zero_step7_refused_in_fz1121s1111_is_drawn_without_its_cause(self):
        # oracle gf1121b: FC21921 `INT_TO_WORD(arrv[kidx]) AND (inwo4 XOR inwo4)` and
        # FC21926 `.. AND 16#0` are refused with Scl_MonitorArrayLimits, debug off;
        # seed 1123 alone draws fz1121s1111's FB20488 as FB20009 (FB20008 before the
        # DINT helper)
        text = fuzz.generate([1123], 40, 20000)[0]['a_FB20009.scl']
        self.assertNotIn('INT_TO_WORD(arrv[kidx]) AND (inwo4 XOR inwo4)', text)
        self.assertIn('outwo11 := inwo4 AND (inwo4 XOR inwo4);', text)

    def test_a_remainder_of_one_folds_its_dividend(self):
        cases = [('(1 MOD t)', True), ('(DINT#1 MOD t)', True), ('(-1 MOD t)', True),
                 ('(ABS(1) MOD t)', True), ('((7 MOD 3) MOD t)', True), ('(1 MOD (t + 1))', True),
                 ('(2 MOD t)', False), ('(t MOD 1)', False), ('1', False),
                 ('(1 MOD t) MOD w', False), ('(v MOD w)', False)]
        for text, one in cases:
            self.assertEqual(fuzz.one_remainder(text), one, text)

    def test_a_division_of_a_variable_by_itself_is_one(self):
        cases = [('(v / v)', True), ('v / v', True), ('(arrv[kidx] / arrv[kidx])', True),
                 ('((a / a))', True), ('(v / w)', False), ('2', False), ('(v / 2)', False),
                 ('(v / v / v)', False)]
        for text, one in cases:
            self.assertEqual(fuzz.divides_to_one(text), one, text)

    def test_the_element_remainder_step7_refused_in_fz1124s1471_is_drawn_without_its_cause(self):
        # oracle pr1124c: 07_FC24207 `(7 MOD arrv[kidx]) MOD (tmpinres / tmpinres)` and
        # 08_FC24208 `arrv[kidx] MOD (tmpinres / tmpinres)` are refused, while 09_FC24209
        # `(7 MOD arrv[kidx]) MOD 2` compiles, and so do fz1124s1471's own FC21054
        # `arrv[3] MOD (v / v)`, FB20394 `arrv[1] MOD (v / v)` and FC20289
        # `arrv[2] MOD (kidx / kidx)`: a literal index, or no element, compiles, so
        # the element's unknown index is what makes the remainder refused.
        sources, _ = fuzz.generate([1497], 40, 20000)
        for name, source in sources.items():
            for line in source.splitlines():
                self.assertNotRegex(line, r'arrv\[kidx\].* MOD \(', (name, line))
        # the shape stays when the dividend names no element: a divisor that folds
        # to 1 by a division is drawn as before
        self.assertTrue(any(re.search(r'MOD \(\w+ / \w+\)', line)
                            for source in sources.values()
                            for line in source.splitlines()),
                        'no remainder of a division left in the seed')

    def test_the_remainder_of_one_step7_refused_in_fz1121s1151_is_drawn_without_its_cause(self):
        # oracle gf1121c: FC21931 `FC(..) MOD (1 MOD t)` and FC21938 (the OK flag) are
        # refused; seed 1184 alone draws fz1121s1151's FB21362 as FB20043 (FB20042 before
        # the DINT helper), and seeds 1714 and 2263 drew the shape too
        text = fuzz.generate([1184], 40, 20000)[0]['a_FB20043.scl']
        self.assertIn('tmpin11)) MOD inin1;', text)
        files, _ = fuzz.generate([1184, 1714, 2263], 40, 20000)
        for name, text in files.items():
            for line in text.splitlines():
                self.assertNotRegex(line, r'FC20001\(.*\) MOD \((?:DINT#)?1 MOD ', (name, line))
                self.assertNotRegex(line, r'\((?:DINT#)?1 MOD [^()]+\) MOD \(?FC20001', (name, line))

    def test_no_refused_fold_in_a_sample(self):
        # seeds 5000-5099 drew `ABS(0) MOD (arrv[kidx] + tmpin14)` before the fix
        files, _ = fuzz.generate(list(range(5000, 5100)), 40, 20000)
        for name, text in files.items():
            if not name.startswith('a_'):
                continue
            limits = "Scl_MonitorArrayLimits:='y'" in text
            for line in text.split('\nBEGIN\n', 1)[1].splitlines():
                self.assertEqual(refused_shapes(line, limits), [], (name, line))


def refused_shapes(line, limits):
    """The shapes oracles gf1121a, gf1121b and gf1121c refused that `line` holds: LN
    or SQRT of a REAL that folds to 0.0, a remainder of 1 in a remainder with a call,
    and with Scl_MonitorArrayLimits a literal worth 0 beside an expression of
    `arrv[kidx]` (in arithmetic, or a word zero in AND), or one worth 1 or 0 in a
    remainder with it."""
    found = []
    for call in re.finditer(r'\b(?:LN|SQRT)\(', line):
        end = call.end()
        while not fuzz.closes(line[call.end():end]) or line[end] != ')':
            end += 1
        if fuzz.zero_real(line[call.end():end]) is not None:
            found.append(line[call.start():end + 1])
    groups = [line.split(':=', 1)[1].rstrip(';')] if ':=' in line else []
    opened = []
    for at, ch in enumerate(line):
        if ch == '(':
            opened.append(at)
        elif ch == ')' and opened:
            groups.append(line[opened.pop() + 1:at])
    for group in groups:
        parts = top_level(group.strip())
        if len(parts) != 3:
            continue
        left, op, right = parts
        for a, b in ((left, right), (right, left)):
            if op == 'MOD' and fuzz.one_remainder(a) and 'FC20001(' in b:
                found.append(group)
            if not limits:
                continue
            if 'arrv[kidx]' in b and op == 'AND' and fuzz.word_zero(a):
                found.append(group)
            if op == 'MOD' and 'arrv[kidx]' in a and fuzz.divides_to_one(b):
                found.append(group)
            if 'arrv[kidx]' not in b or op not in ('*', '/', 'MOD'):
                continue
            if fuzz.folds_to(a) == 0 or (op == 'MOD' and fuzz.folds_to(a) in (-1, 1)):
                found.append(group)
    return found


def top_level(text):
    """`text` split at its spaces outside brackets."""
    parts, depth, word = [], 0, ''
    for ch in text:
        depth += {'(': 1, ')': -1, '[': 1, ']': -1}.get(ch, 0)
        if ch == ' ' and depth == 0:
            parts.append(word)
            word = ''
        else:
            word += ch
    return parts + [word]


class Results(unittest.TestCase):
    def test_oracle_log(self):
        log = ('timing batch001 enum=14\n'
               'a_FC20003.scl ok batch001 blocks=1 FC20003\n'
               'a_FB20004.scl ok batch001 blocks=0\n'
               'a_FC20005.scl COMPILEFAIL x blocks=\n')
        self.assertEqual(fuzz.compiled_blocks(log),
                         {'FC20003': 1, 'FB20004': 0, 'FC20005': 0})

    def test_gate_rows(self):
        out = ('FC20003\tfz1\tequal\n'
               'FB20004\tfz1\tDIFF MC5CODE (3 bytes)\n'
               'FC20005\tfz1\tunsupported\tStructure\n'
               'total\t1 equal\t1 different\t1 unsupported\n')
        self.assertEqual(fuzz.gate_rows(out), {
            'FC20003': ('equal', 'equal'),
            'FB20004': ('diff', 'DIFF MC5CODE (3 bytes)'),
            'FC20005': ('unsupported', 'unsupported\tStructure'),
        })

    def test_a_generator_drop_names_its_scl_error(self):
        """STEP 7 dropped a source with no block and no reason (FC23407); the log
        now carries the compiler's own lines, and the report puts them beside the
        block. A log without them reads as before."""
        base = dict.fromkeys(fuzz.FEATURES, False)
        cases = [{'block': 'FC20003', 'features': base}, {'block': 'FC20004', 'features': base}]
        meta = {'seeds': [{'seed': 1, 'uncovered_pairs': 0, 'cases': cases}]}
        compiled = {'FC20003': 0, 'FC20004': 0}
        errors = {'a_FC20003.scl': ['E: L 4 C 12: No conversion of INT to WORD']}
        text = fuzz.report(meta, compiled, {}, errors=errors)
        self.assertIn('FC20003\tnot compiled by STEP 7 (generator): '
                      'E: L 4 C 12: No conversion of INT to WORD\t', text)
        self.assertIn('FC20004\tnot compiled by STEP 7 (generator)\t', text)
        old = fuzz.report(meta, compiled, {})
        self.assertIn('FC20003\tnot compiled by STEP 7 (generator)\t', old)

    def test_one_reader_of_the_log(self):
        """fuzz.py and recompile_gate.py read the same lines: the format is a
        contract between the harness that writes them and both consumers."""
        log = ('a_FC20003.scl ok refreshed blocks=0\n'
               '  sclerr a_FC20003.scl: E: L 4 C 12: No conversion of INT to WORD\n')
        with tempfile.NamedTemporaryFile('w', suffix='_log.txt', delete=False,
                                         encoding='latin-1') as f:
            f.write(log)
            path = f.name
        try:
            self.assertEqual(recompile_gate.scl_errors(path),
                             {'a_FC20003.scl': ['E: L 4 C 12: No conversion of INT to WORD']})
            self.assertEqual(fuzz.with_errors('FC20003', recompile_gate.scl_errors(path)),
                             ': E: L 4 C 12: No conversion of INT to WORD')
        finally:
            os.unlink(path)

    def test_report_names_failures_and_suspects(self):
        base = dict.fromkeys(fuzz.FEATURES, False)
        cases = [{'block': f'FC{n}', 'features': base | {'ok': n < 3}} for n in range(8)]
        meta = {'seeds': [{'seed': 1, 'uncovered_pairs': 0, 'cases': cases[:4]},
                          {'seed': 2, 'uncovered_pairs': 0, 'cases': cases[4:]}]}
        compiled = {c['block']: 1 for c in cases} | {'FC7': 0}
        gate = {f'FC{n}': ('diff', 'DIFF MC5CODE') if n < 2 else ('equal', 'equal')
                for n in range(7)} | {'FC5': ('equiv', 'EQUIV MC5CODE')}
        text = fuzz.report(meta, compiled, gate)
        self.assertIn('seed 1: 4 blocks, 2 recompiled equal, 0 equivalent, 2 failed', text)
        self.assertIn('seed 2: 4 blocks, 2 recompiled equal, 1 equivalent, 0 failed', text)
        self.assertIn('FC5\tEQUIV MC5CODE', text)
        self.assertIn('FC0\tDIFF MC5CODE\tok', text)
        self.assertIn('FC7\tnot compiled by STEP 7 (generator)', text)
        self.assertIn('suspect ok=y: 2 of 3', text)


if __name__ == '__main__':
    unittest.main()
