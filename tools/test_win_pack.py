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

    def test_s7daemon_is_the_quick_window(self):
        self.assertIn('d3d11.dll', pack.daemon_problem(OBJDUMP))
        self.assertIsNone(pack.daemon_problem(OBJDUMP + '\tDLL Name: d3d11.dll\n'))

    def test_s7daemon_app_builds_alone(self):
        first, second, _ = pack.build_commands(2, None)
        self.assertIn('sclbench-gui', first)
        self.assertNotIn('s7daemon-app', first)
        self.assertEqual([a for a in second if a.startswith('s7daemon') or a.startswith('sclbench')], ['s7daemon-app'])
        self.assertIn('--target-dir', pack.build_commands(2, '/t')[1])

    def test_the_session_helper_builds_for_32_bit(self):
        third = pack.build_commands(2, '/t')[2]
        self.assertEqual(third[third.index('--target') + 1], 'i686-pc-windows-gnu')
        self.assertEqual(third[third.index('-p') + 1], 's7com')
        self.assertIn('--target-dir', third)

    def test_a_helper_with_resources_is_refused(self):
        headers = ('Sections:\nIdx Name          Size\n  0 .text         0001\n  5 .idata        0002\n')
        self.assertIsNone(pack.resource_problem(headers))
        self.assertIn('manifest', pack.resource_problem(headers + '  7 .rsrc         0003\n'))

    def test_layout(self):
        rows = pack.layout(['/t/sclbench.exe', '/t/sclbench-gui.exe'], ['/m/libgcc_s_seh-1.dll'],
                           'text')
        self.assertEqual([r[2] for r in rows], ['sclbench.exe', 'sclbench-gui.exe', 'libgcc_s_seh-1.dll',
                                                 'README.txt'])
        self.assertEqual(rows[-1], ('text', 'text', 'README.txt'))
        self.assertEqual(rows[0], ('file', '/t/sclbench.exe', 'sclbench.exe'))

    def test_layout_with_s7daemon(self):
        exes = ['/t/' + e for e in pack.EXES]
        rows = pack.layout(exes, [], 'text',
                           helpers=['/t/' + h for h in pack.HELPERS] + ['/t32/' + pack.SESSION_HELPER],
                           extras=['/t/' + pack.TIA_HELPER, '/t/' + pack.TIA_HELPER_CONFIG])
        self.assertEqual([r[2] for r in rows], ['sclbench.exe', 'sclbench-gui.exe', 's7daemon.exe',
                                                 's7daemon-cli.exe', 's7read32.exe', 's7write32.exe', 's7com32.exe',
                                                 's7tia.exe', 's7tia.exe.config', 'README.txt'])
        self.assertEqual(rows[4], ('file', '/t/s7read32.exe', 's7read32.exe'))

    def test_readme_names_s7daemon_and_its_helpers(self):
        for word in ('s7daemon.exe', 's7daemon-cli.exe', 's7read32.exe', 's7write32.exe', 's7com32.exe', 'helper = rust'):
            self.assertIn(word, pack.README)

    def test_a_name_twice_is_refused(self):
        with self.assertRaises(ValueError):
            pack.layout(['/a/sclbench.exe'], ['/b/SCLBENCH.EXE'])

    def test_readme_names_the_places(self):
        for word in ('%APPDATA%', 'vm.toml', 'sclbench.exe vm status', 'STEP 7'):
            self.assertIn(word, pack.README)

    def test_readme_tells_an_agent_how_to_call_the_exe(self):
        for word in ('Your own agent', 'full path', 'not on PATH', 'gui.conf'):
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
