#!/usr/bin/env python3
"""Tests of win_pack.py without a build: the layout and the DLL filter. Run: python3 -I tools/test_win_pack.py"""
import importlib.util, os, sys, unittest

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location('win_pack', os.path.join(os.path.dirname(__file__), 'win_pack.py'))
pack = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pack)

OBJDUMP = '''
The Import Tables (interleaved):
	DLL Name: KERNEL32.dll
	DLL Name: api-ms-win-crt-runtime-l1-1-0.dll
	DLL Name: libgcc_s_seh-1.dll
	DLL Name: libwinpthread-1.dll
	DLL Name: USER32.dll
	DLL Name: bcryptprimitives.dll
	DLL Name: libgcc_s_seh-1.dll
'''


class Pack(unittest.TestCase):
    def test_only_runtime_dlls_travel(self):
        self.assertEqual(pack.imported_dlls(OBJDUMP), ['libgcc_s_seh-1.dll', 'libwinpthread-1.dll'])
        self.assertEqual(pack.imported_dlls('nothing'), [])

    def test_layout(self):
        rows = pack.layout(['/t/sclbench.exe', '/t/sclbench-gui.exe'], ['/m/libgcc_s_seh-1.dll'],
                           ['/r/tools/step7/import_build.ps1'], 'text')
        self.assertEqual([r[2] for r in rows], ['sclbench.exe', 'sclbench-gui.exe', 'libgcc_s_seh-1.dll',
                                                 'tools/step7/import_build.ps1', 'README.txt'])
        self.assertEqual(rows[-1], ('text', 'text', 'README.txt'))
        self.assertEqual(rows[0], ('file', '/t/sclbench.exe', 'sclbench.exe'))

    def test_a_name_twice_is_refused(self):
        with self.assertRaises(ValueError):
            pack.layout(['/a/sclbench.exe'], ['/b/SCLBENCH.EXE'], [])

    def test_readme_names_the_places(self):
        for word in ('%APPDATA%', 'vm.toml', 'sclbench.exe vm status', 'STEP 7'):
            self.assertIn(word, pack.README)

    def test_readme_warns_about_smartscreen_and_the_execution_policy(self):
        self.assertIn('not code-signed', pack.README)
        for word in ('More info', 'Run anyway'):
            self.assertIn(word, pack.README)
        self.assertIn('-ExecutionPolicy Bypass', pack.README)
        self.assertIn('AllSigned', pack.README)
        self.assertIn('--kill-step7', pack.README)


if __name__ == '__main__':
    unittest.main()
