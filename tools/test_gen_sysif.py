#!/usr/bin/env python3
"""Tests of gen_sysif.py with a fake sclbench: python3 -I tools/test_gen_sysif.py"""
import contextlib
import io
import os
import stat
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gen_sysif  # noqa: E402

SFC58 = 'VAR_INPUT\n   REQ : BOOL;\n   IOID : BYTE;\nEND_VAR\nVAR_OUTPUT\n   RET_VAL : INT;\nEND_VAR\n\n\n'
SFB4 = 'VAR_INPUT\n   IN : BOOL;\n   PT : TIME;\nEND_VAR\nVAR_OUTPUT\n   Q : BOOL;\n   ET : TIME;\nEND_VAR\nVAR\n   STATE : BYTE;\nEND_VAR\n'

# Writes SFC58.awl, SFB4.awl and an FC under --out; the second folder `2`
# differs in SFC58 when FAKE_CONFLICT is set.
FAKE = '''#!/usr/bin/env python3
import os, sys
args = sys.argv[1:]
if args[:2] == ['project', 'folders']:
    print('00000002 Blocks {}'); print('00000001 Blocks {}')
elif args[:2] == ['project', 'stl']:
    folder = args[args.index('--folder') + 1]
    out = args[args.index('--out') + 1]
    os.makedirs(out)
    sfc = %r
    if folder == '00000001' and os.environ.get('FAKE_CONFLICT'):
        sfc = sfc.replace('IOID', 'IOID2')
    for name, text in (('SFC58.awl', sfc), ('SFB4.awl', %r), ('FC7.awl', 'VAR_INPUT\\n   x : INT;\\nEND_VAR\\n')):
        open(os.path.join(out, name), 'w').write(text)
'''


class Gen(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.fake = os.path.join(self.tmp.name, 'fake')
        with open(self.fake, 'w') as f:
            f.write(FAKE % (SFC58, SFB4))
        os.chmod(self.fake, os.stat(self.fake).st_mode | stat.S_IXUSR)
        self.out = os.path.join(self.tmp.name, 'sysif.txt')

    def tearDown(self):
        self.tmp.cleanup()

    def generate(self):
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()) as err:
            code = gen_sysif.main(['gen_sysif', self.fake, 'lib', self.out])
        with open(self.out) as f:
            return code, f.read(), err.getvalue()

    def test_every_sfc_and_sfb_once_sfcs_first_other_blocks_left_out(self):
        code, text, err = self.generate()
        self.assertEqual(code, 0, err)
        headers = [line for line in text.splitlines() if line.startswith('== ')]
        self.assertEqual(headers, ['== SFC58', '== SFB4'])
        self.assertIn('== SFC58\nVAR_INPUT\n   REQ : BOOL;\n   IOID : BYTE;', text)
        self.assertNotIn('FC7', text)
        # Trailing blank lines are dropped; the text of a block ends with one newline.
        self.assertIn('END_VAR\n== SFB4\n', text)

    def test_differing_duplicates_are_reported_and_the_first_folder_kept(self):
        os.environ['FAKE_CONFLICT'] = '1'
        try:
            code, text, err = self.generate()
        finally:
            del os.environ['FAKE_CONFLICT']
        self.assertEqual(code, 1)
        self.assertIn('conflict SFC58', err)
        # Folder 00000002 is listed first and holds the plain text.
        self.assertNotIn('IOID2', text)
        self.assertIn('IOID2', err)


if __name__ == '__main__':
    unittest.main()
