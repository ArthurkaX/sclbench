#!/usr/bin/env python3
"""Synthetic tests for the AWL address checker. Run python3 -I tools/test_addr_check.py."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.dont_write_bytecode = True
import addr_check as a


class Checks(unittest.TestCase):
    def test_tree(self):
        layout = a.Layout(
            {
                "DB1": """STRUCT
  P : STRUCT
   C : ARRAY [1..4] OF CHAR;
  END_STRUCT;
  X : UDT 1;
  R : ARRAY [1..2] OF STRUCT
   C : ARRAY [1..4] OF CHAR;
  END_STRUCT;
END_STRUCT""",
                "UDT1": """STRUCT
 C : ARRAY [1..4] OF CHAR;
END_STRUCT""",
            },
            {"BLK": "DB1"},
        )
        ptr = lambda path: a.actual_pointer(layout, None, '"BLK".' + path, True)
        self.assertEqual(ptr("P.C"), (3, 4, 1, "DB", 0))
        self.assertEqual(ptr("X.C"), (2, 4, 1, "DB", 32))
        self.assertEqual(ptr("R[2].C"), (2, 4, 1, "DB", 96))
        self.assertEqual(ptr("R[2].C[2]"), (3, 1, 1, "DB", 104))
        with self.assertRaises(a.Outside):
            ptr("R[3].C")

    def test_multi(self):
        layout = a.Layout(
            {
                "FB1": "VAR\n X : WORD;\n MOTOR : FB 2;\nEND_VAR",
                "FB2": "VAR_INPUT\n READY : BOOL;\n OUT2 : BOOL;\nEND_VAR",
            },
            {},
        )
        addr = a.numeric(layout, layout.local("FB1"), "#MOTOR.OUT2")[0]
        self.assertEqual(addr, ("AR2", 17, 1, None))
        self.assertEqual(addr, a.access("A", bytes.fromhex("79 58 00 11")))

    def test_memory(self):
        for op, code, addr in [
            ("A", "c3 07", "I7.3"),
            ("A", "c3 87", "Q7.3"),
            ("L", "7e020100", "PIW256"),
            ("T", "7e060100", "PQW256"),
            ("A", "f8 16", "T22"),
            ("O", "b9 10", "C16"),
            ("UC", "fb700143", "FC323"),
            ("CC", "55 0a", "FB10"),
        ]:
            self.assertEqual(a.access(op, bytes.fromhex(code)), a.absolute(addr))
        self.assertEqual(a.access("L", bytes.fromhex("fb7801007e420002")), ("DB", 16, 16, 256))

    def test_boundary(self):
        g = a.program("BEGIN\nNETWORK\n L MW 0;\n L MW 2;\nNETWORK\n L MW 4;")
        points = [p for _, p, _ in a.synchronized(g, [0, 2], [2, 2], bytes(6))]
        self.assertEqual(points, [None, None, 2])

    def test_any_and_pointer(self):
        layout = a.Layout({}, {})
        w = {
            0: (16, ("constant", 48, 0, 0x1003)),
            16: (16, ("constant", 48, 3, 10)),
            32: (16, ("constant", 48, 3, 7)),
            48: (32, ("constant", 56, 4, 0x84000010)),
        }
        for val in [
            "P#DB8.DBX 2.0 CHAR 10",
            "P#DB7.DBX 3.0 CHAR 10",
            "P#DB7.DBX 2.0 BYTE 10",
            "P#DB7.DBX 2.0 CHAR 11",
        ]:
            new, old = a.parameter(layout, None, val, "ANY", "VAR_INPUT", bytes.fromhex("87000000"), w)
            self.assertNotEqual(new, old)
        new, old = a.parameter(
            layout, None, "P#DB7.DBX 2.0", "POINTER", "VAR_INPUT", bytes.fromhex("87000020"), w
        )
        self.assertEqual(new, old)
        with self.assertRaises(a.Outside):
            a.parameter(layout, None, "P#DB7.DBX 2.0", "POINTER", "VAR_INPUT", bytes.fromhex("87000021"), w)


class SourceTests(unittest.TestCase):
    """Each mutation changes only final text while the original bytes stay put."""

    def check(self, source, code, extra=None, symbols=None, ss=None):
        raw = bytes.fromhex(code)
        layout = a.Layout({"FB7": source, **(extra or {})}, symbols or {})
        audit = a.Audit(layout, ss or {}, "all")
        audit.block("FB7", source, raw, [0], [len(raw)])
        return [row["status"] for row in audit.rows]

    def test_udt_order(self):
        source = "VAR\n item : UDT 9;\nEND_VAR\nBEGIN\nNETWORK\n L #item.second;"
        for order, expected in [("first second", "equal"), ("second first", "differs")]:
            decl = "STRUCT\n" + "".join(name + " : INT;\n" for name in order.split()) + "END_STRUCT"
            self.assertEqual(self.check(source, "be5a0010", {"UDT9": decl}), [expected])

    def test_temp_width(self):
        for ty, expected in [("INT", "equal"), ("DINT", "differs")]:
            source = f"VAR_TEMP\n head : {ty};\n tail : WORD;\nEND_VAR\nBEGIN\nNETWORK\n L #tail;"
            self.assertEqual(self.check(source, "7e620002"), [expected])

    def test_db_position_and_open(self):
        source = 'BEGIN\nNETWORK\n L "Store".item;'
        symbols = {"STORE": "DB6"}
        decl = {"DB6": "STRUCT\n item : INT;\nEND_STRUCT"}
        self.assertEqual(self.check(source, "20067e420000", decl, symbols), ["equal"])
        for code in ["20077e420000", "7e420000"]:
            self.assertEqual(self.check(source, code, decl, symbols), ["differs"])
        decl["DB6"] = "STRUCT\n padding : WORD;\n item : INT;\nEND_STRUCT"
        self.assertEqual(self.check(source, "20067e420000", decl, symbols), ["differs"])

    def test_final_symbol_and_exit(self):
        import contextlib
        import io
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            build = Path(tmp)
            (build / "order.txt").write_text("FC8\tunit.awl\n")
            (build / "unit.awl").write_text('BEGIN\nNETWORK\n L "Rate";')
            data = ({"FC8": bytes.fromhex("7e320008")}, {}, {}, {"FC8": [4]})
            for address, rc in [("MW8", 0), ("MW10", 1)]:
                (build / "Symbols.sdf").write_text(f'"Rate","{address}"\n')
                report = a.run(build, data, {"FC8": [0]})
                output = io.StringIO()
                with contextlib.redirect_stdout(output):
                    self.assertEqual(a.summary(report), rc)
                if rc:
                    self.assertIn("unit.awl:3 0x0000", output.getvalue())

    def test_call(self):
        code = "1001 41600000 30001003 7e660002 30030004 7e660004 30030007 7e660006 380484000010 7e670008 3d09 700b0004 87000010 1002"
        decl = {"FC9": "FUNCTION FC 9 : VOID\nVAR_INPUT\n value : ANY;\nEND_VAR\nBEGIN"}
        ss = {"FC9": bytes.fromhex("010000020000001601")}
        for ty, expected in [("CHAR", "equal"), ("BYTE", "differs")]:
            source = f"BEGIN\nNETWORK\n CALL FC 9 (\n value := P#DB7.DBX 2.0 {ty} 4);"
            self.assertEqual(self.check(source, code, decl, ss=ss), ["equal", expected])
            named = (
                f"VAR_TEMP\n pad : WORD;\n data : ARRAY [1..4] OF {ty};\nEND_VAR\n"
                + source.split("P#")[0]
                + "#data);"
            )
            self.assertEqual(
                self.check(
                    named, code.replace("30030007", "30030000").replace("84000010", "87000010"), decl, ss=ss
                ),
                ["equal", expected],
            )

    def test_multi_instance(self):
        decl = {"FB2": "VAR_INPUT\n x : WORD;\nEND_VAR\nVAR_OUTPUT\n y : WORD;\nEND_VAR"}
        source = """VAR
 a : WORD;
 b : WORD;
 unit : FB 2;
END_VAR
BEGIN
NETWORK
 CALL #unit (
 x := #a,
 y := #b);"""
        code = (
            "100e fb4d 7e660006 fb7c fb690006 fe6f0002 "
            "be4a0000 be5e0020 fe0a0020 7502 fe6b0002 be5a0030 be4e0010 fb7c100f"
        )
        self.assertEqual(self.check(source, code, decl), ["equal"] * 3)
        self.assertEqual(self.check(source.replace("#b", "#a"), code, decl), ["equal", "equal", "differs"])
        self.assertEqual(
            self.check(source.replace("unit :", "c : WORD;\n unit :"), code, decl),
            ["differs", "outside", "outside"],
        )
        for bad in ("fb690006", "fe6b0002"):
            self.assertEqual(self.check(source, code.replace(bad, bad[:-1] + "9"), decl), ["outside"] * 3)

    def test_literal_instance(self):
        decl = {"FB3": "VAR_INPUT\n key : BLOCK_DB;\nEND_VAR\nVAR_OUTPUT\n y : WORD;\nEND_VAR"}
        source = "BEGIN\nNETWORK\n CALL FB 3, DB 9 (\n key := DB 8,\n y := DB 5.DBW 2);"
        code = (
            "1003 fb7c fb790009 fe6f0004 30030008 7e560000 "
            "fe0b84000000 7503 fe6b0004 7e520002 fb790005 7e560002 fb790009 fb7c1004"
        )
        self.assertEqual(self.check(source, code, decl), ["equal"] * 3)
        changed = source.replace("DB 8", "DB 4").replace("DBW 2", "DBW 4")
        self.assertEqual(self.check(changed, code, decl), ["equal", "differs", "differs"])

    def test_composite_copy(self):
        code = (
            "1003 fb7c fb790009 fe6f0000 100b "
            "300010027e660008 300300047e66000a 300300057e66000c 3804840000207e67000e "
            "300010027e660012 300300047e660014 300300097e660016 3804840000007e670018 "
            "fb740014700b0008 87000040 87000030 87000090 "
            "fe0b84000000 7503 fe6b0000 fb7c1004"
        )
        self.assertEqual(a.fb_frame(bytes.fromhex(code))[1], {0: (32, ("DB", 32, 32, 5))})
        for bad in ("87000090", "300300047e660014", "fe6b0000"):
            with self.assertRaises(a.Outside):
                a.fb_frame(bytes.fromhex(code.replace(bad, bad[:-1] + "1")))

    def test_direct_temp_and_padding(self):
        layout = a.Layout({"FC1": "VAR_TEMP\n x : BOOL;\nEND_VAR"}, {})

        def check(bit):
            return a.parameter(
                layout, layout.local("FC1"), "#X", "BOOL", "VAR_OUTPUT", bytes([135, 0, 0, bit]), {}
            )

        self.assertEqual(*check(0))
        with self.assertRaises(a.Outside):
            check(1)

    def test_far_instance(self):
        code = (
            "100e fb4d 7e660004 fb7c fb690004 fe6f0000 "
            "fe0a7fd0 be4a0010 fe6b0000 fe0a7fd0 be5e0020 fe6b0000 "
            "fe0a7fd0 fe0a0020 7502 fe6b0000 fb7c100f"
        )
        target, writes, _ = a.fb_frame(bytes.fromhex(code))
        self.assertEqual(target, f"FB2,AR2+{0x7FD0 + 32}")
        self.assertEqual(writes[0], (16, ("AR2", 0x7FD0 + 16, 16, None)))

    def test_fc_copy_back(self):
        code = "1001 fe6f0000 3d09 700b0004 87000020 fe6b0000 7e620004 be5e0010 1002"
        frame = a.fc_frame(bytes.fromhex(code))
        self.assertEqual(frame[3], {32: ("AR2", 16, 16, None)})
        bad = a.fc_frame(bytes.fromhex(code.replace("fe6b0000", "fe6b0002")))
        self.assertEqual(bad[3], {})

    def test_fc_far_input(self):
        code = "1001 fe6f0000 fe0a7fd0 be5a0020 fe6b0000 7e660004 3d09 700b0004 87000020 fe6b0000 1002"
        frame = a.fc_frame(bytes.fromhex(code))
        self.assertEqual(frame[2], {32: (16, ("AR2", 0x7FD0 + 32, 16, None))})
        with self.assertRaises(a.Outside):
            a.fc_frame(bytes.fromhex(code.replace("fe6b0000", "fe6b0002")))

    def test_composite_copy_back(self):
        code = (
            "1003 fb7c fb790009 fe6f0000 fe0b84000000 7503 fe6b0000 100b 70067e66001c "
            "300010027e660008 300300047e66000a 300300097e66000c 3804840000207e67000e "
            "300010027e660012 300300047e660014 300300057e660016 3804840000007e670018 "
            "fb740014700b0008 87000040 87000030 87000090 7e62001c7007 fb7c1004"
        )
        self.assertEqual(a.fb_frame(bytes.fromhex(code))[2], {32: (32, ("DB", 0, 32, 5))})
        with self.assertRaises(a.Outside):
            a.fb_frame(bytes.fromhex(code.replace("7e62001c", "7e62001d")))

    def test_folder(self):
        import tempfile

        self.assertEqual(a.folder_id(Path("Program_0000000A")), "0000000a")
        self.assertEqual(a.folder_id(Path("00000002")), "00000002")
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaisesRegex(ValueError, "SUBBLK.DBF"):
                a.original(Path(tmp), "00000002")


if __name__ == "__main__":
    unittest.main()
