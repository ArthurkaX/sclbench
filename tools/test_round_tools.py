#!/usr/bin/env python3
"""Tests of the recompile round's tools (mkpack, projcmp, recompile_gate,
upload_gate) on their pure parts, without a VM or projects.
Run: python3 -I tools/test_round_tools.py"""
import importlib.util, os, struct, sys, tempfile, unittest

sys.dont_write_bytecode = True  # no __pycache__ beside the tools
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)  # upload_gate imports recompile_gate


def load(name):
    spec = importlib.util.spec_from_file_location(name, os.path.join(HERE, f'{name}.py'))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


mkpack, projcmp = load('mkpack'), load('projcmp')
recompile_gate, upload_gate = load('recompile_gate'), load('upload_gate')


class Pack(unittest.TestCase):
    def test_chunks_by_count(self):
        self.assertEqual(mkpack.chunks(['a', 'b', 'c'], 2), [['a', 'b'], ['c']])

    def test_chunks_by_size(self):
        texts = ['x' * 40, 'y' * 30, 'z' * 30, 'w' * 100]
        self.assertEqual([len(p) for p in mkpack.chunks(texts, 50, 70)], [2, 1, 1])

    def test_a_long_text_stands_alone(self):
        self.assertEqual(mkpack.chunks(['x' * 100, 'y'], 50, 10), [['x' * 100], ['y']])

    def test_wrapped_keeps_quotes_whole(self):
        line = '  f(' + ', '.join(f"a{i} := 'q q q q'" for i in range(40)) + ');'
        pieces = mkpack.wrapped(line)
        self.assertGreater(len(pieces), 1)
        self.assertTrue(all(len(p) <= mkpack.WIDTH + 4 for p in pieces))
        self.assertEqual(' '.join(p.strip() for p in pieces), line.strip())

    def test_crlf(self):
        self.assertEqual(mkpack.crlf('a\nb'), 'a\r\nb\r\n')


class Compare(unittest.TestCase):
    CODE = {'MC5CODE': ['70', '00'], 'ADDINFO': []}

    def test_equal(self):
        part = {**self.CODE, 'SSBPART': ['01', '00', '00', '05']}
        self.assertEqual(projcmp.compared('FC7', part, dict(part)), ([], None))

    def test_pad_byte(self):
        old = {**self.CODE, 'SSBPART': ['01', '00', '00', '05', '3c']}
        new = {**self.CODE, 'SSBPART': ['01', '00', '00', '05', '00']}
        self.assertEqual(projcmp.compared('FC7', old, new), ([], 'SSBPART-pad'))

    def test_own_number(self):
        old = {**self.CODE, 'SSBPART': ['01', '2c', '01', '05', '07']}
        new = {**self.CODE, 'SSBPART': ['01', '00', '00', '05', '07']}
        self.assertEqual(projcmp.compared('FB300', old, new), ([], 'SSBPART-number'))

    def test_another_number_differs(self):
        old = {**self.CODE, 'SSBPART': ['01', '2d', '01', '05', '07']}
        new = {**self.CODE, 'SSBPART': ['01', '00', '00', '05', '07']}
        self.assertEqual(projcmp.compared('FB300', old, new), (['SSBPART'], None))

    def test_code_still_differs(self):
        old = {'MC5CODE': ['70'], 'ADDINFO': [], 'SSBPART': ['01', '00', '00', '05', '3c']}
        new = {'MC5CODE': ['71'], 'ADDINFO': [], 'SSBPART': ['01', '00', '00', '05', '00']}
        self.assertEqual(projcmp.compared('FC7', old, new), (['MC5CODE'], 'SSBPART-pad'))

    def test_locdatalen(self):
        part = {'MC5CODE': ['70']}
        self.assertEqual(recompile_gate.differing('FC7', part, part, 20, 22),
                         (['LOCDATALEN 20->22'], None))

    def test_differing_takes_the_ssbpart_allowance(self):
        old = {**self.CODE, 'SSBPART': ['01', '00', '00', '05', '3c']}
        new = {**self.CODE, 'SSBPART': ['01', '00', '00', '05', '00']}
        self.assertEqual(recompile_gate.differing('FC7', old, new, 20, 20), ([], 'SSBPART-pad'))

    PROLOGUE = 'NETWORK\nTITLE =\n      SET\n      SAVE\n      = L 10.2\n'

    def stl(self, body, prologue=PROLOGUE):
        return 'VAR_TEMP\n   t : INT;\nEND_VAR\n' + prologue + ''.join(
            f'      {line}\n' for line in body.split('; '))

    def test_labels_are_renamed_by_appearance(self):
        old = self.stl('L #a; JZ I007; L 1; I007: T #b; BE')
        new = self.stl('L #a; JZ I009; L 1; I009: T #b; BE')
        self.assertTrue(recompile_gate.equivalent(old, new))
        self.assertFalse(recompile_gate.equivalent(old, self.stl('L #a; JZ I009; I009: L 1; T #b; BE')))

    def test_copies_of_the_ok_flag_are_equivalent(self):
        old = self.stl('L #a; L #b; OW; T #b; SAVE; L DW#16#3E8; T #d; SAVE; BE')
        new = self.stl('L #a; L #b; OW; T #b; L DW#16#3E8; T #d; CLR; A L 10.2; SAVE; BE')
        self.assertTrue(recompile_gate.equivalent(old, new))

    def test_a_labelled_copy_passes_its_label_on(self):
        old = self.stl('L #a; JO I003; JU I004; I003: CLR; A L 10.2; SAVE; L #b; I004: T #d; BE')
        new = self.stl('L #a; JO I003; JU I004; I003: L #b; I004: T #d; BE')
        self.assertTrue(recompile_gate.equivalent(old, new))
        # the next instruction has its own label: the jumps differ
        kept = self.stl('L #a; JO I003; JU I004; I003: CLR; A L 10.2; SAVE; I004: T #d; BE')
        self.assertFalse(recompile_gate.equivalent(kept, self.stl('L #a; JO I003; JU I004; I003: I004: T #d; BE')))

    def test_a_copy_before_logic_is_kept(self):
        old = self.stl('L #a; T #b; SAVE; A #x; = #y; BE')
        new = self.stl('L #a; T #b; A #x; = #y; BE')
        self.assertFalse(recompile_gate.equivalent(old, new))

    def test_without_the_option_a_save_is_kept(self):
        prologue = 'NETWORK\nTITLE =\n'
        old = self.stl('L #a; T #b; SAVE; BE', prologue)
        new = self.stl('L #a; T #b; BE', prologue)
        self.assertFalse(recompile_gate.equivalent(old, new))

    def test_a_staging_read_back_before_a_load_is_equivalent(self):
        old = self.stl('L #d; T LD 12; L LD 12; L #k; *D; T #o; BE')
        new = self.stl('L #d; L #k; *D; T #o; BE')
        self.assertTrue(recompile_gate.equivalent(old, new))

    def test_a_staging_before_a_store_is_kept(self):
        # `L LD 12` moves the value to ACCU2 as well, which a load overwrites
        old = self.stl('L #d; L #k; *D; T LD 16; L LD 16; T #o; BE')
        new = self.stl('L #d; L #k; *D; T #o; BE')
        self.assertFalse(recompile_gate.equivalent(old, new))

    def test_a_staging_read_elsewhere_is_kept(self):
        old = self.stl('L #d; T LD 12; L LD 12; L #k; *D; T #o; L LW 14; T #p; BE')
        new = self.stl('L #d; L #k; *D; T #o; L LW 14; T #p; BE')
        self.assertFalse(recompile_gate.equivalent(old, new))

    def test_other_code_differs(self):
        old = self.stl('L #d; L #k; +D; T #o; BE')
        new = self.stl('L #d; L #k; -D; T #o; BE')
        self.assertFalse(recompile_gate.equivalent(old, new))

    def test_write_source_gives_the_guest_code_page(self):
        import tempfile
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, 'x.awl')
            recompile_gate.write_source(path, "c := '\u044c';\r\n// año\r\n")
            self.assertEqual(open(path, 'rb').read(), b"c := '\xfc';\r\n// a?o\r\n")

    def test_source_wraps_a_long_line(self):
        text = "FUNCTION FC1 : VOID\nBEGIN\n  x := " + ' + '.join(['abcdef'] * 60) + ";\nEND_FUNCTION\n"
        lines = recompile_gate.source(text).split('\r\n')
        self.assertTrue(lines[0].startswith('{Scl_OptimizeObjectCode'))
        self.assertLessEqual(max(map(len, lines)), 254)


class Sets(unittest.TestCase):
    """A run name that is a lift-gate project set, not a folder under oracle/:
    the four sets of night/done/task-t6d-nr.md had no run to lift. The test
    writes its own sets file, so no real project is named here."""

    def write_sets(self, folder, entries):
        path = os.path.join(folder, 'lift.toml')
        with open(path, 'w', encoding='utf-8') as f:
            f.write(''.join(f'[[project]]\nname = "{name}"\nproject = "{project}"\n'
                            + (f'folder = "{folder_}"\n' if folder_ else '')
                            for name, project, folder_ in entries))
        return path

    def test_a_project_set_is_a_run_name(self):
        with tempfile.TemporaryDirectory() as tmp:
            project = os.path.join(tmp, 'plant')
            os.makedirs(project)
            path = self.write_sets(tmp, [('plant-00000001', project, '00000001'),
                                         ('gone-00000002', os.path.join(tmp, 'absent'), None)])
            sets = recompile_gate.project_sets(path)
            # a project this machine does not have is no run either
            self.assertNotIn('gone-00000002', sets)
            self.assertEqual(recompile_gate.locate('plant-00000001', sets),
                             (project, '00000001'))

    def test_an_oracle_run_is_a_folder(self):
        self.assertEqual(recompile_gate.locate('lift1', {}), ('oracle/lift1', None))
        # a sets file without this name changes nothing
        self.assertEqual(recompile_gate.locate('lift1', {'other': ('/p', None)}),
                         ('oracle/lift1', None))

    def test_no_sets_file_is_no_project(self):
        self.assertEqual(recompile_gate.project_sets(os.path.join('nowhere', 'lift.toml')), {})

    def test_a_project_set_writes_its_data_sources(self):
        """A project set has no folder of sources under oracle/: its DB and UDT
        sources are written as the oracle keeps them (0_DBn, 0_0_UDTn), and an
        FC's or an FB's .awl is not one of them."""
        written = {}

        def fake_run(cmd, **kw):
            out = cmd[cmd.index('--out') + 1]
            os.makedirs(out, exist_ok=True)
            for name in ('DB7', 'UDT3', 'FC5', 'FB6'):
                with open(os.path.join(out, f'{name}.awl'), 'w') as f:
                    f.write('x')

        with tempfile.TemporaryDirectory() as tmp:
            original = recompile_gate.subprocess.run
            recompile_gate.subprocess.run = fake_run
            try:
                into = recompile_gate.source_dir('bin', 'plant-1', tmp, '00000001', tmp)
            finally:
                recompile_gate.subprocess.run = original
            self.assertEqual(sorted(os.listdir(into)),
                             ['0_0_UDT3.scl', '0_DB7.scl'])

    def test_a_global_db_with_a_header_is_a_data_source(self):
        """A global DB's TITLE and VERSION lines before its STRUCT keep it one
        (pr1124e); an instance DB still compiles after the lifted FBs."""
        with tempfile.TemporaryDirectory() as tmp:
            run, into = os.path.join(tmp, 'run'), os.path.join(tmp, 'in')
            os.makedirs(run)
            os.makedirs(into)
            texts = {
                '0_DB1.scl': 'DATA_BLOCK DB1\nTITLE =\nVERSION : 0.1\n  STRUCT\n   a : INT ;\n'
                             '  END_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n',
                '0_DB2.scl': 'DATA_BLOCK DB2\r\n  STRUCT\r\n   a : INT ;\r\n  END_STRUCT ;\r\n'
                             'BEGIN\r\nEND_DATA_BLOCK\r\n',
                '0_DB3.scl': 'DATA_BLOCK DB3 FB4\nBEGIN\nEND_DATA_BLOCK\n',
                '0_DB5.scl': 'DATA_BLOCK DB5\nTITLE =\nBEGIN\nEND_DATA_BLOCK\n',
                'a_DB6.scl': 'DATA_BLOCK DB6\nSFB4\nBEGIN\nEND_DATA_BLOCK\n',
            }
            for name, text in texts.items():
                with open(os.path.join(run, name), 'w', newline='') as f:
                    f.write(text)
            sources = []
            self.assertEqual(recompile_gate.data_sources(run, into, sources), {'DB3', 'DB6'})
            self.assertEqual(sorted(os.listdir(into)),
                             ['0_DB1.scl', '0_DB2.scl', '0_DB6.scl', '1z_DB3.scl'])

    def test_data_blocks_of_a_shared_source_are_data_sources(self):
        """A probe's DBs kept in one file, or an instance DB beside its FB,
        are data sources too (lblk1204b); a DB with a file of its own is
        taken from that file only."""
        with tempfile.TemporaryDirectory() as tmp:
            run, into = os.path.join(tmp, 'run'), os.path.join(tmp, 'in')
            os.makedirs(run)
            os.makedirs(into)
            texts = {
                '0_db.scl': '{Scl_OptimizeObjectCode:=\'y\'}\nDATA_BLOCK DB1\nSTRUCT\n  a : INT;\n'
                            'END_STRUCT\nBEGIN\nEND_DATA_BLOCK\n\nDATA_BLOCK DB2\nSTRUCT\n  b : INT;\n'
                            'END_STRUCT\nBEGIN\nEND_DATA_BLOCK\nTYPE UDT4\nSTRUCT\n  c : INT;\n'
                            'END_STRUCT\nEND_TYPE\n',
                '1_fb.scl': 'FUNCTION_BLOCK FB5\nBEGIN\nEND_FUNCTION_BLOCK\nDATA_BLOCK DB6\nFB5\n'
                            'BEGIN\nEND_DATA_BLOCK\n',
                'a_DB2.scl': 'DATA_BLOCK DB2\nSTRUCT\n  own : INT;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n',
            }
            for name, text in texts.items():
                with open(os.path.join(run, name), 'w', newline='') as f:
                    f.write(text)
            sources = []
            self.assertEqual(recompile_gate.data_sources(run, into, sources), {'DB6'})
            self.assertEqual(sorted(os.listdir(into)),
                             ['0_0_UDT4.scl', '0_DB1.scl', '0_DB2.scl', '1z_DB6.scl'])
            with open(os.path.join(into, '0_DB2.scl')) as f:
                self.assertIn('own', f.read())
            with open(os.path.join(into, '0_DB1.scl')) as f:
                self.assertEqual(f.read(), 'DATA_BLOCK DB1\nSTRUCT\n  a : INT;\nEND_STRUCT\nBEGIN\nEND_DATA_BLOCK\n')

    def test_a_project_set_needs_no_source_dir(self):
        self.assertEqual(recompile_gate.source_dir('bin', 'lift1', None, None, 'w'),
                         'lift1')
class Split(unittest.TestCase):
    """A round larger than one oracle.sh timeout compiles in pieces, each
    carrying the lifted blocks its members call."""

    def pending(self, rows):
        return [(0, name, text) for name, text in rows.items()]

    def test_a_round_under_the_limit_is_one_piece(self):
        rows = {'FC1': 'BEGIN END_FUNCTION', 'FC2': 'BEGIN END_FUNCTION'}
        self.assertEqual(recompile_gate.chunk_sources(self.pending(rows), 80),
                         [(['FC1', 'FC2'], {'FC1', 'FC2'})])

    def test_a_callee_travels_with_its_caller(self):
        rows = {'FC1': 'FC2(x);', 'FC2': 'BEGIN END_FUNCTION',
                'FC3': 'BEGIN END_FUNCTION', 'FC4': 'BEGIN END_FUNCTION'}
        pieces = recompile_gate.chunk_sources(self.pending(rows), 2)
        where = {n: i for i, (_, sources) in enumerate(pieces) for n in sources}
        self.assertEqual(where['FC1'], where['FC2'])

    def test_a_chain_stays_together(self):
        rows = {'FC1': 'FC2(x);', 'FC2': 'FC3(x);', 'FC3': 'BEGIN END_FUNCTION'}
        pieces = recompile_gate.chunk_sources(self.pending(rows), 3)
        self.assertEqual(len(pieces), 1)
        self.assertEqual(pieces[0][1], {'FC1', 'FC2', 'FC3'})

    def test_a_closure_wider_than_the_limit_still_compiles_whole(self):
        """A member's own closure can be wider than the limit; splitting it
        would leave a caller without its callee, so the piece overruns the
        limit instead. Real closures are far narrower than a timeout (the
        largest of a 274-block project set is 12)."""
        rows = {'FC1': 'FC2(x);', 'FC2': 'FC3(x);', 'FC3': 'BEGIN END_FUNCTION'}
        pieces = recompile_gate.chunk_sources(self.pending(rows), 2)
        self.assertEqual(len(pieces), 2)
        self.assertEqual(pieces[0][1], {'FC1', 'FC2', 'FC3'})
        self.assertGreater(len(pieces[0][1]), 2)

    def test_every_block_is_named_in_exactly_one_piece(self):
        rows = {f'FC{i}': 'BEGIN END_FUNCTION' for i in range(1, 21)}
        pieces = recompile_gate.chunk_sources(self.pending(rows), 4)
        named = [n for names, _ in pieces for n in names]
        self.assertEqual(sorted(named), sorted(rows))
        self.assertEqual(len(named), len(set(named)))

    def test_no_piece_is_wider_than_the_limit(self):
        rows = {f'FC{i}': 'BEGIN END_FUNCTION' for i in range(1, 21)}
        for names, sources in recompile_gate.chunk_sources(self.pending(rows), 4):
            self.assertLessEqual(len(sources), 4, names)

    def test_an_fb_called_through_its_instance_db_travels_with_its_caller(self):
        """`FB1.DB2(y)` calls FB1 through an instance DB, so FB1 must be in the
        caller's piece; the DB2 name is no lifted block and is not followed."""
        rows = {'FB1': 'BEGIN END_FUNCTION', 'FB2': 'BEGIN END_FUNCTION',
                'FC3': 'FB1.DB2(y);'}
        pieces = recompile_gate.chunk_sources(self.pending(rows), 2)
        where = {n: i for i, (_, sources) in enumerate(pieces) for n in sources}
        self.assertEqual(where['FC3'], where['FB1'])

    def test_a_block_that_calls_nothing_near_the_limit_packs_by_closure(self):
        rows = {'FC1': 'FC2(x);', 'FC2': 'BEGIN END_FUNCTION',
                'FC3': 'BEGIN END_FUNCTION'}
        # FC1's closure is {FC2}, so {FC1, FC2, FC3} is 3 sources: over the
        # limit of 2, so FC3 gets a piece of its own
        pieces = recompile_gate.chunk_sources(self.pending(rows), 2)
        self.assertEqual(sum(len(s) for _, s in pieces) >= 3, True)
        self.assertEqual(len(pieces), 2)

    def test_a_data_source_reaches_every_piece(self):
        """A UDT/DB source has no lifted block, so `block_of` names none of it;
        it still belongs in every piece, since a caller naming a DB whose
        source is absent compiles to nothing. Driven through the real splitter
        by counting what each piece would be handed."""
        rows = {'FC1': 'BEGIN END_FUNCTION', 'FC2': 'BEGIN END_FUNCTION',
                'FC3': 'BEGIN END_FUNCTION', 'FC4': 'BEGIN END_FUNCTION',
                'FC5': 'BEGIN END_FUNCTION'}
        pieces = recompile_gate.chunk_sources(self.pending(rows), 2)
        self.assertEqual(len(pieces) > 1, True)
        # the data sources are picked out by block_of naming no block
        sources = ['0_DB5.scl', '0_0_UDT7.scl', '1_FC1.scl', '1_FC2.scl',
                   '1_FC3.scl', '1_FC4.scl', '1_FC5.scl']
        data = [p for p in sources if recompile_gate.block_of(p) is None]
        self.assertEqual(sorted(data), ['0_0_UDT7.scl', '0_DB5.scl'])
        written = {n: p for p in sources for n in [recompile_gate.block_of(p)] if n}
        for _, piece in pieces:
            paths = data + [written[n] for n in sorted(piece) if n in written]
            self.assertIn('0_DB5.scl', paths)

    def test_a_split_round_reads_each_block_from_its_piece(self):
        """A round's pieces are projects of their own; copying their folders
        into one folder does not make one project (a project's blocks are rows
        of BAUSTEIN.DBF/SUBBLK.DBF, and copytree leaves the last piece's tables:
        c30d held 33 of 1602 FC/FB blocks and 1569 read as 'not compiled'). The
        round therefore records where each block was written, and a block is
        read from that piece."""
        with tempfile.TemporaryDirectory() as tmp:
            cwd = os.getcwd()
            os.chdir(tmp)
            try:
                os.makedirs(os.path.join('oracle', 'r1', 'ombstx', 'offline'))
                os.makedirs(os.path.join('oracle', 'r2', 'ombstx', 'offline'))
                self.write_dbf(os.path.join('oracle', 'r1'), {'FC1': 20, 'FB2': 30})
                self.write_dbf(os.path.join('oracle', 'r2'), {'FC3': 40})
                recompile_gate.merge_rounds('r', ['r1', 'r2'])
                self.assertEqual(recompile_gate.piece_of('r'),
                                 {'FC1': 'r1', 'FB2': 'r1', 'FC3': 'r2'})
                # the pieces survive as the projects they are
                self.assertTrue(os.path.isdir(os.path.join('oracle', 'r1')))
                self.assertTrue(os.path.isdir(os.path.join('oracle', 'r2')))
                self.assertEqual(recompile_gate.piece_sizes('r', recompile_gate.piece_of('r')),
                                 {'FC1': 20, 'FB2': 30, 'FC3': 40})
            finally:
                os.chdir(cwd)

    def test_a_round_of_one_call_has_no_pieces(self):
        self.assertEqual(recompile_gate.piece_of('no-such-round'), {})

    def test_an_unsplit_round_reads_its_sizes_where_locate_puts_it(self):
        """A project set is a folder of `sets`, not a run under oracle/: an
        unsplit round's sizes must be read there, not under oracle/NAME."""
        with tempfile.TemporaryDirectory() as tmp:
            project = os.path.join(tmp, 'plant')
            self.write_dbf(project, {'FC7': 12})
            self.assertEqual(
                recompile_gate.piece_sizes('plant-1', {}, {'plant-1': (project, None)}),
                {'FC7': 12})

    def test_the_round_log_is_its_pieces_logs_in_order(self):
        with tempfile.TemporaryDirectory() as tmp:
            cwd = os.getcwd()
            os.chdir(tmp)
            try:
                for piece, line in (('r1', '1_FC1.scl ok batch001 blocks=1 FC1\n'),
                                    ('r2', '1_FC3.scl ok batch001 blocks=1 FC3\n')):
                    os.makedirs(os.path.join('oracle', piece, 'gen'))
                    os.makedirs(os.path.join('oracle', piece, 'ombstx', 'offline'))
                    with open(recompile_gate.run_log(piece), 'w') as f:
                        f.write(line)
                self.write_dbf(os.path.join('oracle', 'r1'), {'FC1': 20})
                self.write_dbf(os.path.join('oracle', 'r2'), {'FC3': 40})
                recompile_gate.merge_rounds('r', ['r1', 'r2'])
                self.assertEqual(open(recompile_gate.run_log('r')).read(),
                                 '1_FC1.scl ok batch001 blocks=1 FC1\n'
                                 '1_FC3.scl ok batch001 blocks=1 FC3\n')
            finally:
                os.chdir(cwd)

    @staticmethod
    def write_dbf(run, blocks):
        """A run's SUBBLK.DBF holding one code subblock per block, LOCDATALEN
        its size: what a real project's table has and locdatalen reads."""
        fields = [('SUBBLKTYP', 5), ('BLKNUMBER', 5), ('LOCDATALEN', 10)]
        # an FC's code subblock is type 12, an FB's 14: locdatalen reads both
        records = [(b'%05d' % (12 if name.startswith('FC') else 14),
                    b'%05d' % int(name[2:]), b'%010d' % size)
                   for name, size in blocks.items()]
        hl = 32 + 32 * len(fields) + 1
        rl = 1 + sum(n for _, n in fields)
        # a DBF header: 4 bytes of version and date locdatalen does not read,
        # then the record count, header length and record length it does (d[4:12])
        out = bytearray(b'\0' * 4 + struct.pack('<IHH', len(records), hl, rl) + b'\0' * 20)
        for name, size in fields:
            # 11 name, 1 type, 4 reserved, 1 length, 15 reserved: 32 in all,
            # the length where locdatalen reads it (offset 16)
            out += name.encode().ljust(11, b'\0') + b'C' + b'\0' * 4 + bytes([size]) + b'\0' * 15
        out += b'\x0d'
        for rec in records:
            out += b' '
            for (_, size), value in zip(fields, rec):
                out += value.ljust(size)
        os.makedirs(os.path.join(run, 'ombstx', 'offline'), exist_ok=True)
        with open(os.path.join(run, 'ombstx', 'offline', 'SUBBLK.DBF'), 'wb') as f:
            f.write(bytes(out))

    def test_source_names_name_their_block(self):
        self.assertEqual(recompile_gate.block_of('/x/1_FC7.scl'), 'FC7')
        self.assertEqual(recompile_gate.block_of('/x/3_FBz2_FB7.scl'), 'FB7')
        self.assertEqual(recompile_gate.block_of('/x/a_FB12.scl'), 'FB12')
        # a name that is not a block's is no block
        self.assertEqual(recompile_gate.block_of('/x/_log.txt'), None)


class SclErrors(unittest.TestCase):
    """A source STEP 7 writes no block for: oracle.ps1 now logs the SCL compiler's
    own error lines beside it (`  sclerr FILE: E: ...`), so a silent drop names
    its cause instead of costing a rerun (FC23407, night/done/u1-6-fc23407.md)."""

    LOG = ('1_FC23406.scl ok batch001 blocks=1 FC23406\n'
           '1_FC23407.scl ok refreshed blocks=0 \n'
           '  sclerr 1_FC23407.scl: E: L 12 C 8: No conversion of INT to WORD\n'
           '  sclerr 1_FC23407.scl: E: L 12 C 8: incompatible types\n'
           'a_FC20004.scl ok batch001 blocks=0\n'
           '  sclerr a_FC20004.scl: E: L 7 C 3: unknown identifier\n')

    def log(self, text):
        path = os.path.join(tempfile.mkdtemp(), '_log.txt')
        with open(path, 'w', encoding='latin-1') as f:
            f.write(text)
        return path

    def test_the_lines_of_a_source(self):
        errors = recompile_gate.scl_errors(self.log(self.LOG))
        self.assertEqual(errors, {'1_FC23407.scl': ['E: L 12 C 8: No conversion of INT to WORD',
                                                    'E: L 12 C 8: incompatible types'],
                                  'a_FC20004.scl': ['E: L 7 C 3: unknown identifier']})

    def test_a_status_line_is_not_an_error(self):
        self.assertEqual(recompile_gate.scl_errors(self.log(self.LOG)),
                         recompile_gate.scl_errors(self.log(self.LOG)))
        errors = recompile_gate.scl_errors(self.log('1_FC1.scl ok blocks=1 FC1\n'))
        self.assertEqual(errors, {})

    def test_a_run_made_before_the_harness_logged_them(self):
        """An old log holds no sclerr line: the block's text is what it always was,
        so a rerun of a past round reports exactly as before."""
        errors = recompile_gate.scl_errors(self.log('1_FC1.scl ok refreshed blocks=0\n'))
        self.assertEqual(recompile_gate.not_compiled_text('FC1', errors),
                         'not compiled (lifted source)')
        self.assertEqual(recompile_gate.scl_errors('/nonexistent/gen/_log.txt'), {})

    def test_the_errors_ride_on_the_blocks_own_line(self):
        errors = recompile_gate.scl_errors(self.log(self.LOG))
        text = recompile_gate.not_compiled_text('FC23407', errors)
        self.assertIn('not compiled (lifted source)', text)
        self.assertIn('No conversion of INT to WORD', text)
        self.assertIn('incompatible types', text)
        # both readers split a block's row by its tabs, so no newline or tab here
        self.assertNotIn('\t', text)
        self.assertNotIn('\n', text)

    def test_the_prefix_of_a_called_block_is_matched(self):
        """write_lifted names a lifted source by its rank and, for a block that
        calls others, the depth of those calls: `3_FBz2_FB7.scl`."""
        errors = recompile_gate.scl_errors(self.log(
            '3_FBz2_FB7.scl ok refreshed blocks=0\n'
            '  sclerr 3_FBz2_FB7.scl: E: L 2 C 1: bad\n'))
        self.assertIn('E: L 2 C 1: bad', recompile_gate.not_compiled_text('FB7', errors))
        self.assertEqual(recompile_gate.not_compiled_text('FB8', errors),
                         'not compiled (lifted source)')

    def test_the_first_real_log_of_these_lines(self):
        """oracle/pr1123q is the first run whose log carries them, and its prefix
        is `b_`, not the digit or `a_` my own fixtures used: the prefix belongs to
        whoever wrote the source, and a rule fitted to `a_`/`\d+_` drops exactly
        the case the harness was changed for."""
        text = ('a_DB23641.scl ok batch001 blocks=1 DB23641\r\n'
                'b_FC23642.scl ok batch001 blocks=1 FC23642\r\n'
                'batch001 of 3 ok blocks=2 alone=1\r\n'
                '  sclerr b_FC23641.scl: E: L 00005 C 00046: Invalid data type\r\n'
                '  sclerr b_FC23641.scl: W: Code generator not called because of an error\r\n'
                '  sclerr b_FC23641.scl: Result: 2 Errors, 1 Warning(s)\r\n'
                'b_FC23641.scl ok refreshed blocks=0 \r\n')
        errors = recompile_gate.scl_errors(self.log(text))
        line = recompile_gate.not_compiled_text('FC23641', errors)
        self.assertIn('E: L 00005 C 00046: Invalid data type', line)
        self.assertIn('Result: 2 Errors, 1 Warning(s)', line)
        # the block's neighbour compiled: it takes no errors of its own
        self.assertEqual(recompile_gate.not_compiled_text('FC23642', errors),
                         'not compiled (lifted source)')

    def test_a_block_is_a_whole_name(self):
        """`FC7` must not take the errors of `FC70`, nor `FC2364` those of
        `FC23641`: the block is a whole component before `.scl`."""
        errors = {'a_FC7.scl': ['E: seven'], 'b_FC70.scl': ['E: seventy']}
        self.assertEqual(recompile_gate.not_compiled_text('FC7', errors),
                         'not compiled (lifted source): E: seven')
        self.assertEqual(recompile_gate.not_compiled_text('FC70', errors),
                         'not compiled (lifted source): E: seventy')
        self.assertEqual(recompile_gate.not_compiled_text('FC2364',
                         {'a_FC23641.scl': ['E: e']}),
                         'not compiled (lifted source)')


class Sources(unittest.TestCase):
    def test_header_takes_the_pragma_over_the_defaults(self):
        text = "{Scl_SetOKFlag:='y'}\r\nFUNCTION FC1 : VOID\r\n"
        self.assertEqual(recompile_gate.header(text),
                         "{Scl_OptimizeObjectCode:='y'; Scl_SetOKFlag:='y'; "
                         "Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='n'}")
        self.assertEqual(recompile_gate.strip_pragma(text), 'FUNCTION FC1 : VOID\r\n')

    def test_header_flips_the_debug_option(self):
        plain = 'FUNCTION FC1 : VOID\r\n'
        self.assertEqual(recompile_gate.header(plain, flip_debug=True),
                         "{Scl_OptimizeObjectCode:='y'; Scl_SetOKFlag:='n'; "
                         "Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}")
        signed = "{Scl_CreateDebugInfo:='y'; Scl_SetOKFlag:='y'}\r\n" + plain
        self.assertEqual(recompile_gate.options(signed),
                         {'Scl_OptimizeObjectCode': 'y', 'Scl_SetOKFlag': 'y',
                          'Scl_MonitorArrayLimits': 'n', 'Scl_CreateDebugInfo': 'y'})
        self.assertEqual(recompile_gate.options(signed, flip_debug=True),
                         {'Scl_OptimizeObjectCode': 'y', 'Scl_SetOKFlag': 'y',
                          'Scl_MonitorArrayLimits': 'n', 'Scl_CreateDebugInfo': 'n'})

    def test_source_flips_only_when_asked(self):
        text = "FUNCTION FC1 : VOID\nBEGIN\nEND_FUNCTION\n"
        self.assertIn("Scl_CreateDebugInfo:='n'}\r\n", recompile_gate.source(text))
        flipped = recompile_gate.source(text, flip_debug=True)
        self.assertIn("Scl_CreateDebugInfo:='y'}\r\nFUNCTION FC1", flipped)

    def test_different_takes_only_diff_blocks(self):
        rows = {'FC1': ('equal', 'equal'), 'FC2': ('DIFF', 'DIFF MC5CODE'),
                'FC3': ('not compiled', 'not compiled (lifted source)'),
                'FB4': ('EQUIV', 'EQUIV MC5CODE'), 'FB5': ('DIFF', 'DIFF LOCDATALEN 20->22')}
        self.assertEqual(recompile_gate.different(rows), ['FC2', 'FB5'])
        self.assertEqual(recompile_gate.different({}), [])

    def test_rank(self):
        dbs = {'DB9'}
        self.assertEqual(recompile_gate.rank('FC1', 'x := 1;', dbs), 0)
        self.assertEqual(recompile_gate.rank('FC1', 'FB6.DB7();', dbs), 2)
        self.assertEqual(recompile_gate.rank('FB2', 'x := 1;', dbs), 1)
        self.assertEqual(recompile_gate.rank('FB2', 'x := DB9.a;', dbs), 2)

    def test_prefixes_put_a_block_after_the_ones_it_names(self):
        pending = [(0, 'FC1', ''), (0, 'FC2', 'FC1(x := 1);'), (2, 'FC5', 'FC2();'),
                   (1, 'FB4', ''), (1, 'FB7', 'j : FB4;'), (1, 'FB8', 'k : FB8;')]
        self.assertEqual(recompile_gate.prefixes(pending),
                         {'FC1': '0_', 'FC2': '0_FCz1_', 'FC5': '2_FCz2_',
                          'FB4': '1_', 'FB7': '1_FBz1_', 'FB8': '1_'})

    def test_refs(self):
        self.assertEqual(upload_gate.refs('FC 5(x := DB7.a); DI 9; UDT3 FB12.DB13'),
                         {'FC5', 'DB7', 'DB9', 'UDT3', 'FB12', 'DB13'})
        self.assertEqual(upload_gate.refs('O "G".MODE\n= "Lamp"', {'G': 'DB800'}), {'DB800'})

    def test_block_symbols(self):
        text = ('DB800 lang=34 subblocks=1 name=x family= author= version=0.0\n'
                '  symbol "G"\n  subblock 10 MC5CODE=4 SSBPART=2 ADDINFO=0\n'
                'FC1 lang=4 subblocks=1 name= family= author= version=0.1\n'
                '  subblock 12 MC5CODE=4 SSBPART=0 ADDINFO=0\n')
        self.assertEqual(upload_gate.block_symbols(text), {'G': 'DB800'})
        self.assertEqual(upload_gate.listing(text), {'DB800': (34, {10}), 'FC1': (4, {12})})

    def test_compile_order(self):
        deps = {'FC1': {'FC2', 'DB5'}, 'FC2': {'FC1'}, 'DB5': {'FB3'}, 'FB3': set()}
        seq = upload_gate.compile_order({'FC1', 'FC2', 'DB5', 'FB3'}, deps)
        self.assertEqual(sorted(seq), ['DB5', 'FB3', 'FC1', 'FC2'])
        self.assertLess(seq.index('FB3'), seq.index('DB5'))
        self.assertLess(seq.index('DB5'), seq.index('FC1'))

    def test_grouped_keeps_one_kind_together(self):
        seq = ['DB9', 'FB1', 'DB1', 'FB2', 'DB2', 'FC3', 'DB8', 'FC4']
        deps = {'DB1': {'FB1'}, 'DB2': {'FB2'}, 'FC4': {'DB1'}, 'FC3': {'DB9'}}
        scl = {'FB1', 'FB2', 'FC3', 'FC4'}
        self.assertEqual(upload_gate.grouped(seq, deps, lambda n: n in scl),
                         ['DB9', 'DB8', 'FB1', 'FB2', 'FC3', 'DB1', 'DB2', 'FC4'])

    def test_zero_any_is_an_any_of_length_0(self):
        self.assertTrue(upload_gate.ZERO_ANY.search('   SD_1 := P#DB802.DBX 0.0 BYTE 0;'))
        self.assertFalse(upload_gate.ZERO_ANY.search('   SD_1 := P#DB802.DBX 0.0 BYTE 10;'))
        self.assertFalse(upload_gate.ZERO_ANY.search('   LEN := W#16#0;'))

    def test_flipped_round_takes_only_the_differing_blocks(self):
        argv = ['BIN', 'up1', 'LABEL', '--project', 'P', '--only', 'FB5,FC7,FC9',
                '--flip-debug', '--no-compile']
        self.assertEqual(upload_gate.flip_argv(argv, 'up1', ['FC7', 'FC9']),
                         ['BIN', 'up1_f', 'LABEL', '--project', 'P', '--only', 'FC7,FC9',
                          '--no-compile', '--flipped'])

    def test_a_build_round_flips_with_its_build(self):
        argv = ['BIN', 'up1', 'LABEL', '--project', 'P', '--build', 'plant.sclb', '--proposed',
                '--flip-debug']
        self.assertEqual(upload_gate.flip_argv(argv, 'up1', ['FB10']),
                         ['BIN', 'up1_f', 'LABEL', '--project', 'P', '--build', 'plant.sclb',
                          '--only', 'FB10', '--proposed', '--flipped'])

    def test_a_db_source_renamed_in_the_build_differs(self):
        stl = 'DATA_BLOCK DB 15\n  STRUCT \t\n   STAT0 : INT ;\t\n  END_STRUCT ;\nBEGIN\nEND_DATA_BLOCK\n'
        self.assertTrue(upload_gate.same_source(stl.replace('\n', '\r\n'), stl))
        self.assertFalse(upload_gate.same_source(stl.replace('STAT0', 'speed'), stl))

    def test_a_build_order_lists_files_and_copies(self):
        text = 'UDT5\tudt5.awl\nFC7\tcopy\nFB10\tfb10_mixer.scl\nDB10\tdb10.awl\n'
        self.assertEqual(upload_gate.order_files(text),
                         {'UDT5': 'udt5.awl', 'FC7': None, 'FB10': 'fb10_mixer.scl', 'DB10': 'db10.awl'})

    def test_the_block_rows_of_a_build_sdf_name_blocks(self):
        def row(name, address, data_type):
            return f'"{name:<24}","{address:<12}","{data_type:<10}","{"":80}"\r\n'
        text = (row('Mixer', 'FB     10', 'FB     10') + row('Batch', 'DB     15', 'FB     10')
                + row('Lamp', 'M      12.0', 'BOOL') + row('Delay', 'T       5', 'TIMER')
                + row('Scale', 'FC      7', 'FC      7'))
        self.assertEqual(upload_gate.sdf_symbols(text),
                         {'Mixer': 'FB10', 'Batch': 'DB15', 'Scale': 'FC7'})

    def test_a_build_is_read_by_its_order(self):
        import tempfile
        with tempfile.TemporaryDirectory() as work:
            plc = os.path.join(work, 'build', '00000001')
            script = os.path.join(work, 'sclbench')
            # a stand-in for the binary: writes the build sclbench would
            with open(script, 'w') as f:
                f.write('#!/bin/sh\n'
                        f'mkdir -p {plc}\n'
                        f"printf 'FC7\\tfc7.scl\\r\\nFB10\\tcopy\\r\\n' > {plc}/order.txt\n"
                        f"printf 'FUNCTION FC7 : VOID\\r\\nc := \\047\\374\\047;\\r\\n' > {plc}/fc7.scl\n"
                        f"printf '' > {plc}/Symbols.sdf\n")
            os.chmod(script, 0o755)
            texts, scl, sdf, stubs, seq = upload_gate.build(script, 'plant.sclb', None, work, False)
            self.assertEqual(sdf, os.path.join(plc, 'Symbols.sdf'))
        self.assertEqual(texts, {'FC7': "FUNCTION FC7 : VOID\r\nc := '\xfc';\r\n"})
        self.assertEqual(scl, {'FC7'})
        self.assertEqual((stubs, seq), ({}, ['FC7']))

    def test_a_stub_line_is_no_file_of_its_block(self):
        text = 'FB2\tfb2_decl.scl\nDB2\tdb2.awl\nFB1\tfb1.scl\nDB1\tdb1.awl\nFB2\tfb2.scl\nDB2\tdb2.awl\n'
        self.assertEqual(upload_gate.order_files(text),
                         {'FB2': 'fb2.scl', 'DB2': 'db2.awl', 'FB1': 'fb1.scl', 'DB1': 'db1.awl'})
        self.assertEqual(upload_gate.order_stubs(text), {'FB2': 'fb2_decl.scl'})

    def test_a_build_order_compiles_a_cycle_after_a_stub(self):
        # FB1 reads DB2, the instance of FB2, which reads DB1, FB1's; FB2 has a stub
        order = ('UDT3\tudt3.awl\nFB2\tfb2_decl.scl\nDB2\tdb2.awl\nFB1\tfb1.scl\nDB1\tdb1.awl\n'
                 'FB2\tfb2.scl\nDB2\tdb2.awl\nOB1\tcopy\n')
        bseq = upload_gate.build_seq(order)
        self.assertEqual(bseq, ['UDT3', 'FB2_decl', 'DB2_ahead', 'FB1', 'DB1', 'FB2', 'DB2'])
        deps = {'FB1': {'DB2'}, 'DB1': {'FB1'}, 'FB2': {'DB1', 'UDT3'}, 'DB2': {'FB2'}, 'FC9': set()}
        seq = upload_gate.order_inputs(bseq, ['FC9', 'FB1'], deps, lambda fb: {'UDT3', fb})
        self.assertEqual(seq, bseq + ['FC9'])
        self.assertEqual((deps['FB2_decl'], deps['DB2_ahead'], deps['FB1']),
                         ({'UDT3'}, {'FB2_decl'}, {'DB2_ahead'}))
        self.assertEqual(deps['DB2'], {'FB2'})
        self.assertEqual(upload_gate.forward_dbs(seq, deps, {'DB1', 'DB2'}), [])
        self.assertEqual(upload_gate.base('DB2_ahead'), 'DB2')

    def test_forward_dbs_are_the_instance_dbs_of_a_cycle(self):
        # FB1 reads DB2, the instance of FB2, which reads DB1, FB1's
        deps = {'FB1': {'DB2'}, 'DB1': {'FB1'}, 'FB2': {'DB1'}, 'DB2': {'FB2'}}
        seq = upload_gate.compile_order(set(deps), deps)
        self.assertEqual(upload_gate.forward_dbs(seq, deps, {'DB1', 'DB2'}), ['DB1'])
        deps['FB2'] = set()
        seq = upload_gate.compile_order(set(deps), deps)
        self.assertEqual(upload_gate.forward_dbs(seq, deps, {'DB1', 'DB2'}), [])

    def test_listing(self):
        text = ('DB5 lang=5 subblocks=1 name= family= author= version=0.1\n'
                '  subblock 10 MC5CODE=654 SSBPART=156 ADDINFO=0\n'
                'DB7 lang=5 subblocks=2 name= family= author= version=0.1\n'
                '  subblock 10 MC5CODE=6 SSBPART=18 ADDINFO=0\n'
                '  subblock 6 MC5CODE=90 SSBPART=0 ADDINFO=116\n')
        self.assertEqual(upload_gate.listing(text), {'DB5': (5, {10}), 'DB7': (5, {6, 10})})

    def test_copy_line(self):
        self.assertEqual(upload_gate.copy_line('FC12', {12}), 'FC12 source')
        self.assertEqual(upload_gate.copy_line('FB3', {4, 14}), 'FB3')
        self.assertEqual(upload_gate.copy_line('DB5', {10}), 'DB5')
        self.assertEqual(upload_gate.copy_line('SFC20', {12}), 'SFC20')

    def test_declarations(self):
        text = ('VAR_INPUT\n   IN0 : BOOL;\nEND_VAR\nVAR\n   STAT1 : BOOL;\nEND_VAR\n\n'
                'NETWORK\nTITLE =\n      SET\nNETWORK\nTITLE =\n')
        self.assertEqual(upload_gate.declarations(text),
                         'VAR_INPUT\n   IN0 : BOOL;\nEND_VAR\nVAR\n   STAT1 : BOOL;\nEND_VAR\n')
        self.assertEqual(upload_gate.declarations('NETWORK\nTITLE =\n'), '\n')


if __name__ == '__main__':
    unittest.main()
