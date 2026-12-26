#!/usr/bin/env python3
"""Check final build AWL addresses against original MC7, without STEP 7.

Run python3 -I tools/addr_check.py BIN ORIGINAL BUILD_DIR [--json FILE].
BUILD_DIR is one program directory containing order.txt. Only instruction
boundaries come from project stl --offsets. Addresses come from the final
source and SDF on one side and the original SUBBLK bytes on the other.

Each row checks one operand, CALL target or argument. Equal means the
numeric addresses (including width and explicit DB open) match in the
supported grammar. Differs means a proved mismatch. Outside means there
is no address to check or the checker lacks evidence, including lost
alignment. No row establishes equivalence of an entire block.

Exit 1 on any difference, 0 otherwise, 2 on input or execution errors.
"""

import argparse
import collections
import json
import re
import shutil
import sqlite3
import struct
import subprocess
import sys
import tempfile
from contextlib import closing
from dataclasses import dataclass, field
from pathlib import Path


def le(data):
    return int.from_bytes(data, "little")


def be(data):
    return int.from_bytes(data, "big")


def text(data):
    return data.decode("cp1252", "replace").replace("\0", "").replace("\r", "")


def compact(s):
    return re.sub(r"\s+", "", s.upper())


def original(project, folder):
    root = "ombstx/offline/" + folder + "/subblk.db"
    if project.is_dir():
        files = {
            path.suffix.lower(): path.read_bytes()
            for path in project.rglob("*")
            if path.as_posix().lower().endswith((root + "t", root + "f"))
        }
    else:
        with closing(sqlite3.connect(project.resolve().as_uri() + "?immutable=1", uri=True)) as connection:
            files = {
                Path(kind).suffix.lower(): v
                for kind, v in connection.execute(
                    "select path,bytes from original_file where lower(path) like ?", (root + "_",)
                )
            }
    for suffix in (".dbf", ".dbt"):
        if suffix not in files:
            raise ValueError(f"folder {folder} is missing SUBBLK{suffix.upper()} (check --folder)")
    dbf, dbt = files[".dbf"], files[".dbt"]
    stride = le(dbt[20:22]) or 512

    def memo(reference):
        start = int(reference.strip() or 0) * stride
        if not start:
            return b""
        if dbt[start : start + 4] == bytes.fromhex("ffff0800"):
            return dbt[start + 8 : start + le(dbt[start + 4 : start + 8])]
        end = dbt.find(b"\x1a\x1a", start)
        return dbt[start : end if end >= 0 else None]

    count, header, record_size = struct.unpack_from("<IHH", dbf, 4)
    raw, decl, ss, net = {}, {}, {}, {}
    for i in range(header, header + count * record_size, record_size):
        record = dbf[i : i + record_size]
        if record[:1] != b" ":
            continue
        kind_code = int(record[17:22])
        kind = {
            1: "UDT",
            3: "OB",
            4: "FB",
            5: "FC",
            6: "DB",
            7: "SFC",
            8: "OB",
            9: "SFB",
            12: "FC",
            13: "SFC",
            14: "FB",
            15: "SFB",
        }.get(kind_code)
        if not kind:
            continue
        block = kind + str(int(record[22:27]))
        data = memo(record[-30:-20])
        if kind_code in (8, 12, 13, 14, 15):
            raw[block] = data
            ss[block] = memo(record[-20:-10])
            a = memo(record[-10:])
            net[block] = (
                [le(a[j : j + 2]) for j in range(2, 2 + 2 * le(a[:2]), 2)]
                if len(a) >= 2 + 2 * le(a[:2])
                else []
            )
        else:
            decl[block] = text(data)
    return raw, decl, ss, net


def offsets(binpath, project, folder, directory):
    cmd = [
        binpath,
        "project",
        "stl",
        str(project),
        "--folder",
        folder,
        "--offsets",
        "--out",
        str(directory),
    ]
    subprocess.run(cmd, stdout=subprocess.DEVNULL, check=True)
    return boundaries(directory)


def boundaries(directory):
    return {
        path.stem: [
            int(offset, 16) for offset in re.findall(rb"(?m)^0x([0-9a-fA-F]+)\s", path.read_bytes())
        ]
        for path in directory.glob("*.awl")
        if re.fullmatch(r"(?:OB|FC|FB)\d+", path.stem)
    }


def clean(line):
    return re.split(r'//(?=(?:[^"]*"[^"]*")*[^"]*$)', line, maxsplit=1)[0].strip()


def program(source):
    body = False
    call = None
    groups = [[]]
    for number, line in enumerate(source.split("\n"), 1):
        statement = clean(line)
        if not body:
            body = statement.upper() == "BEGIN"
            continue
        if not statement or statement.upper().startswith(("TITLE", "END_")):
            continue
        if statement.upper() == "NETWORK":
            groups.append([])
            continue
        if call is not None:
            end = statement.endswith(");")
            arg = statement[:-2] if end else statement.rstrip(",")
            if ":=" in arg:
                name, value = arg.split(":=", 1)
                call.append((number, name.strip().upper(), value.strip().upper()))
            else:
                call.append((number, "?", arg))
            if end:
                call = None
            continue
        statement = re.sub(r"^\w+\s*:\s*", "", statement).rstrip(";").strip()
        if not statement:
            continue
        op, *operands = statement.split(None, 1)
        args = []
        val = operands[0].strip().upper() if operands else ""
        if op.upper() == "CALL" and val.endswith("("):
            call = args
            val = val[:-1].strip()
        groups[-1].append((number, op.upper(), val, args))
    return groups if groups[0] else groups[1:]


def synchronized(groups, off, net, raw):
    """Pair within a network or discard the network. Never slide along matching opcodes."""
    # STEP 7 can record empty trailing networks with no corresponding text.
    while len(net) > len(groups) and net[-1] == 0:
        net = net[:-1]
    if len(groups) != len(net) or sum(net) not in (len(raw), len(raw) - 2) or off != sorted(set(off)):
        for group in groups:
            for ins in group:
                yield ins, None, b""
        return
    i = start = 0
    for group, size in zip(groups, net):
        end = start + size
        j = i
        while i < len(off) and off[i] < end:
            i += 1
        pts = off[j:i] + [end]
        ok = len(pts) == len(group) + 1 and pts[0] == start and all(p % 2 == 0 for p in pts)
        for k, ins in enumerate(group):
            yield (ins, pts[k], raw[pts[k] : pts[k + 1]]) if ok else (ins, None, b"")
        start = end


@dataclass
class Type:
    name: str
    size: int
    children: dict = field(default_factory=dict)
    elem: object = None
    bounds: tuple = ()
    ref: bool = False


class Outside(Exception):
    pass


def require(cond, why):
    if not cond:
        raise Outside(why)


def align(n, a=16):
    return ((n + a - 1) // a) * a


sizes = {
    "BOOL": 1,
    "BYTE": 8,
    "CHAR": 8,
    "WORD": 16,
    "INT": 16,
    "DWORD": 32,
    "DINT": 32,
    "REAL": 32,
    "DATE": 16,
    "TIME_OF_DAY": 32,
    "TIME": 32,
    "S5TIME": 16,
    "DATE_AND_TIME": 64,
    "POINTER": 48,
    "ANY": 80,
    "BLOCK_DB": 16,
    "BLOCK_FC": 16,
    "BLOCK_FB": 16,
    "COUNTER": 16,
    "TIMER": 16,
}
codes = dict(zip(list(sizes)[:12], range(1, 13)))
codes.update(
    DATE_AND_TIME=14, POINTER=20, ANY=22, BLOCK_FB=23, BLOCK_FC=24, BLOCK_DB=25, COUNTER=28, TIMER=29
)


def decl_lines(source):
    hold = ""
    for line in source.split("\n"):
        line = re.sub(r"\{[^{}]*\}", "", clean(line)).strip().upper()
        if not line:
            continue
        if line == "BEGIN":
            break
        line = (hold + " " + line).strip()
        hold = ""
        if line.endswith((" OF", ":")) or line.count("[") > line.count("]"):
            hold = line
            continue
        yield line


def fields(lines, nested=False):
    for line in lines:
        if line.startswith("END_STRUCT"):
            return
        if line.startswith("END_VAR"):
            return
        m = re.fullmatch(r"(\w+)\s*:\s*([^:;]+?)(?:\s*:=.*)?\s*;?", line)
        if not m:
            yield "?", "?", []
            continue
        name, ty = m[1], m[2].strip()
        sub = list(fields(lines, True)) if ty.endswith("STRUCT") else []
        yield name, ty, sub


def sections(source):
    lines = iter(decl_lines(source))
    for line in lines:
        if line in ("VAR_INPUT", "VAR_OUTPUT", "VAR_IN_OUT", "VAR", "VAR_TEMP"):
            yield line, list(fields(lines))


class Layout:
    """Lay out the build declarations in bits. An unknown size ends the known prefix."""

    def __init__(self, src, symbols):
        self.src = src
        self.sym = symbols
        self.cache = {}
        self.signatures = {}
        self.instances = {}

    def expand(self, operand):
        if operand.startswith('"'):
            end = operand.find('"', 1)
            address = self.sym.get(operand[1:end])
            require(address and end > 0, "unresolved symbol")
            return address + operand[end + 1 :]
        return operand

    def type(self, declared_type, sub):
        declared_type = {"DT": "DATE_AND_TIME", "TOD": "TIME_OF_DAY"}.get(declared_type, declared_type)
        if declared_type in sizes:
            return Type(declared_type, sizes[declared_type])
        if declared_type == "STRUCT":
            require(sub, "empty or missing struct")
            return self.structure([("STRUCT", sub)])
        m = re.fullmatch(r"STRING\s*\[\s*(\d+)\s*\]", declared_type)
        if m:
            return Type("STRING", 8 * (2 + int(m[1])))
        m = re.fullmatch(r"ARRAY\s*\[(.*?)\]\s*OF\s+(.+)", declared_type)
        if m:
            elem = self.type(m[2], sub)
            bounds = []
            count = 1
            for pair in m[1].split(","):
                p = re.fullmatch(r"(-?\d+)\.\.(-?\d+)", compact(pair))
                require(p and int(p[2]) >= int(p[1]), "array bounds")
                lo, hi = int(p[1]), int(p[2])
                bounds.append((lo, hi))
                count *= hi - lo + 1
            require(elem.size > 0 and (len(bounds) == 1 or elem.size != 1), "array stride")
            stride = align(elem.size) if elem.name == "STRING" else elem.size
            require(stride == elem.size, "padded array element")
            return Type("ARRAY", align(count * stride), elem=elem, bounds=tuple(bounds))
        key = compact(self.expand(declared_type))
        require(re.fullmatch(r"(?:UDT|S?FB)\d+", key), "unknown type")
        return self.block(key)

    def structure(self, groups):
        members = {}
        bits = 0
        for section, items in groups:
            bits = align(bits)
            for name, declared_type, sub in items:
                try:
                    ty = self.type(declared_type, sub)
                except Outside:
                    return Type("STRUCT", -1, members)
                if name in members:
                    return Type("STRUCT", -1, {})
                indirect = section == "VAR_IN_OUT" and ty.name in (
                    "STRUCT",
                    "ARRAY",
                    "STRING",
                    "DATE_AND_TIME",
                )
                bits = align(bits, 1 if ty.size == 1 else 8 if ty.size == 8 and ty.name != "STRING" else 16)
                if not indirect:
                    members[name] = (bits, ty)
                if ty.size < 0 and not indirect:
                    return Type("STRUCT", -1, members)
                bits += 48 if indirect else ty.size
        return Type("STRUCT", align(bits), members)

    def block(self, key):
        if key not in self.cache:
            self.cache[key] = None
            source = self.src.get(key, "")
            if key.startswith(("FB", "SFB")) or (
                key.startswith("DB") and re.search(r"(?m)^VAR(?:_|$)", source)
            ):
                groups = [g for g in sections(source) if g[0] != "VAR_TEMP"]
                require(groups, "missing interface")
                node = self.structure(groups)
            else:
                lines = iter(decl_lines(source))
                node = None
                for l in lines:
                    if l == "STRUCT":
                        node = self.structure([("STRUCT", list(fields(lines)))])
                        break
                    if re.fullmatch(r"(UDT|S?FB)\s*\d+", l):
                        node = self.block(compact(l))
                        break
                require(node, "missing DB declaration")
            node.ref = True
            self.cache[key] = node
        require(self.cache[key], "unknown layout")
        return self.cache[key]

    def local(self, key):
        groups = list(sections(self.src[key]))
        temp = self.structure([g for g in groups if g[0] == "VAR_TEMP"])
        if key.startswith("FB"):
            own = self.structure([g for g in groups if g[0] != "VAR_TEMP"])
            area = "DI" if re.search(r"(?m)^CODE_VERSION1\s*$", self.src[key]) else "AR2"
        else:
            own = Type("STRUCT", 0)
            area = "FC"
        return temp, own, area

    def path(self, node, path, cross=False):
        pos = 0
        for part in re.split(r"\.(?![^\[]*\])", compact(path).lstrip("#")):
            m = re.fullmatch(r"(\w+)(?:\[([\d,\-]+)\])?", part)
            require(m and m[1] in node.children, "unknown member or preceding layout")
            off, node = node.children[m[1]]
            pos += off
            cross |= node.ref
            if m[2]:
                if node.name == "STRING" and m[2].isdigit():
                    require(1 <= int(m[2]) <= node.size // 8 - 2, "string index")
                    pos += 8 * (int(m[2]) + 1)
                    node = Type("CHAR", 8)
                else:
                    indices = m[2].split(",")
                    require(node.elem and len(indices) == len(node.bounds), "array index")
                    index = 0
                    for val, (lower, upper) in zip(indices, node.bounds):
                        require(re.fullmatch("-?\\d+", val) and lower <= int(val) <= upper, "index range")
                        index = index * (upper - lower + 1) + int(val) - lower
                    pos += index * node.elem.size
                    node = node.elem
                    cross = True
        require(node.size > 0, "partial composite")
        return pos, node, cross


def inputs(folder, decl):
    symbols = {}
    for line in (
        (folder / "Symbols.sdf").read_bytes().decode("cp1252", "replace").splitlines()
        if (folder / "Symbols.sdf").exists()
        else []
    ):
        m = re.match(r'^"([^"]+)"\s*,\s*"([^"]+)"', line)
        if m:
            key = m[1].strip().upper()
            address = compact(m[2])
            symbols[key] = address if symbols.get(key, address) == address else None
    src = decl.copy()
    stl = {}
    filenames = {}
    for line in text((folder / "order.txt").read_bytes()).splitlines():
        cols = line.split("\t")
        if len(cols) < 2:
            continue
        block, file = cols[:2]
        block = block.upper()
        if not file.lower().endswith((".awl", ".scl")):
            continue
        source = text((folder / file.replace("\\", "/")).read_bytes())
        src[block] = source
        if file.lower().endswith(".awl") and re.fullmatch(r"(?:OB|FB|FC)\d+", block):
            stl[block] = source
            filenames[block] = file
    return Layout(src, symbols), stl, filenames


# Numeric operand = (area, bit offset, width in bits, explicit DB or None).
# For block, T and C numbers the second component is the number.
areas = ["P", "I", "Q", "M", "DB", "DI", "L", "V"]
widths = [0, 8, 16, 32]
scalars = {1: "BOOL", 8: "BYTE", 16: "WORD", 32: "DWORD"}


def absolute(operand):
    operand = compact(operand)
    m = re.fullmatch(r"(DB|DI|S?FC|S?FB|T|C)(\d+)", operand)
    if m:
        return (m[1], int(m[2]), 0, None)
    m = re.fullmatch(r"(DB|DI|PI|PQ|M|I|Q|L)([XBWD]?)(\d+)(?:\.([0-7]))?", operand)
    require(m, "not a direct address")
    width = {"B": 8, "W": 16, "D": 32, "X": 1, "": 1}[m[2]]
    require((width == 1) == bool(m[4]), "invalid bit")
    return (m[1], int(m[3]) * 8 + int(m[4] or 0), width, None)


def numeric(layout, local, operand):
    """Resolve the final text. Keep type and referenced-tree crossing for ANY."""
    if operand.startswith("#"):
        temp, own, area = local
        name = operand[1:].split(".")[0].split("[")[0]
        if name in temp.children:
            node = temp
            area = "L"
        else:
            node = own
        bit_offset, declared, crossed = layout.path(node, operand[1:])
        return (area, bit_offset, declared.size, None), declared, crossed
    operand = layout.expand(operand)
    m = re.fullmatch(r"DB\s*(\d+)\.(.+)", operand)
    if m:
        db = int(m[1])
        if re.fullmatch(r"DB[XBWD]\s*\d+(?:\.\d)?", m[2]):
            address, bit_offset, width, _ = absolute(m[2])
            return (address, bit_offset, width, db), Type(scalars[width], width), False
        bit_offset, declared, crossed = layout.path(layout.block("DB" + str(db)), m[2])
        return ("DB", bit_offset, declared.size, db), declared, crossed
    address = absolute(operand)
    return address, Type(scalars.get(address[2], address[0]), address[2]), False


def direct(span):
    """Decode one complete direct operation. A longer span may be a compiler macro."""
    if len(span) < 2:
        return
    opcode, spec = span[:2]
    number = be(span[2:4])
    if len(span) == 2:
        if opcode in (0x3D, 0x1D, 0x75, 0x55, 0x20):
            return {61: "UC", 29: "CC", 117: "UC", 85: "CC", 32: "OPN"}[opcode], (
                "DB" if opcode == 32 else "FB" if opcode in (117, 85) else "FC",
                spec,
                0,
                None,
            )
        if opcode in (0xB8, 0xB9, 0xBC, 0xBD, 0xF8, 0xF9, 0xFC, 0xFD):
            return {0: "A", 1: "O", 4: "AN", 5: "ON"}[opcode & 7], (
                "T" if opcode & 64 else "C",
                spec,
                0,
                None,
            )
        if opcode < 128 and (opcode & 7 == 4 or opcode in (2, 66)):
            op = (
                "L"
                if opcode & 7 == 2
                else ("FR LC CD S ? CU ? R" if opcode & 64 else "FR LC SF SE SD SS SP R").split()[
                    (opcode >> 3) & 7
                ]
            )
            return op, ("C" if opcode & 64 else "T", spec, 0, None)
        area = "M" if not opcode & 64 else "Q" if spec >= 128 else "I"
        bit_offset = (spec if area == "M" else spec % 128) * 8
        if opcode >= 128 and (opcode >> 3) & 7 < 7:
            return "A O S = AN ON R".split()[(opcode >> 3) & 7], (area, bit_offset + (opcode & 7), 1, None)
        if opcode & 0xA6 == 2 and opcode & 24:
            return ("T" if opcode & 1 else "L"), (area, bit_offset, widths[(opcode >> 3) & 3], None)
    if len(span) != 4:
        return
    if opcode == 251 and spec in (112, 113, 114, 115, 116, 118, 120, 121):
        return ("OPN" if spec >= 120 else "CC" if spec & 1 else "UC"), (
            {112: "FC", 113: "FC", 114: "FB", 115: "FB", 116: "SFC", 118: "SFB", 120: "DB", 121: "DI"}[
                spec
            ],
            number,
            0,
            None,
        )
    if opcode == 251 and spec >= 224:
        return (
            "A AN O ON X XN L ? FR LC CD S ? CU ? R"
            if spec >= 240
            else "A AN O ON X XN L ? FR LC SF SE SD SS SP R"
        ).split()[spec & 15], ("C" if spec >= 240 else "T", number, 0, None)
    area = areas[(spec >> 4) & 7]
    if opcode == 254 and 3 <= spec >> 4 <= 6 and spec & 3 == 3:
        return ("LAR1", "TAR1", "LAR2", "TAR2")[(spec >> 2) & 3], (area, number * 8, 32, None)
    if opcode in (126, 190) and spec < 128 and spec & 3:
        if opcode == 190:
            if not spec & 8 or area != "DI":
                return
            area = "AR2"
        else:
            if spec & 8:
                return
            if area == "P":
                area = "PQ" if spec & 4 else "PI"
        return ("T" if spec & 4 else "L"), (
            area,
            number if opcode == 190 else number * 8,
            widths[spec & 3],
            None,
        )
    if opcode == 121 and spec & 8 and area == "DI":
        return ("S R = ? FP FN ? ?" if spec & 128 else "A AN O ON X XN ? ?").split()[spec & 7], (
            "AR2",
            number,
            1,
            None,
        )
    if opcode in (0, 1, 5, 9, 65, 73) and not spec & 8 and area != "P":
        op = {0: "A AN", 1: "O ON", 5: "X XN", 9: "S R", 65: "= ?", 73: "FP FN"}[opcode].split()[spec >> 7]
        return op, ("T", number, 0, None) if area == "V" else (area, number * 8 + (spec & 7), 1, None)


def access(op, span):
    db = None
    if op != "OPN":
        if span[:1] == b"\x20" and len(span) > 2:
            db = span[1]
            span = span[2:]
        elif span.startswith(b"\xfb\x78") and len(span) > 4:
            db = be(span[2:4])
            span = span[4:]
    v = direct(span)
    require(v and v[0] == op, "unsupported opcode or expansion")
    a, p, w, _ = v[1]
    require(db is None or a == "DB", "open on non-DB")
    return a, p, w, db


def signature(layout, key):
    if key in layout.signatures:
        return layout.signatures[key]
    source = layout.src.get(key, "")
    require(source, "no callee declaration")
    groups = list(sections(source))
    names = []
    for sec in ("VAR_INPUT", "VAR_OUTPUT", "VAR_IN_OUT"):
        for group, items in groups:
            if group == sec:
                for name, formal_type, _ in items:
                    require(name != "?", "unparsed formal")
                    names.append((name, formal_type, sec))
    if key.startswith("FC"):
        require(
            re.search(r"(?im)^FUNCTION\s+FC\s*\d+\s*:\s*VOID\b", source), "FC result or copied signature"
        )
    layout.signatures[key] = names
    return names


def slot_type(ss, idx):
    # Only flat elementary prefixes. Never infer machine width from final text.
    require(len(ss) >= 7 and ss[0] == 1, "missing slot table")
    p = 7
    for _ in range(idx + 1):
        require(p + 2 <= min(len(ss), 7 + le(ss[3:5])), "short slot table")
        t, sec = ss[p : p + 2]
        p += 2
        require(sec in (1, 2, 3, 6) and t in codes.values(), "composite slot prefix")
    return t, sec


def slot_width(ss, idx):
    t, _ = slot_type(ss, idx)
    return next(sizes[k] for k, c in codes.items() if c == t)


def fc_formal(layout, block, val, op, span, ss):
    require(
        len(span) == 4 and span[0] == 251 and be(span[2:]) % 2 == 0 and be(span[2:]) >= 2, "formal macro"
    )
    tag = span[1]
    mnemonic = {
        128: "A",
        129: "AN",
        130: "O",
        131: "ON",
        132: "X",
        133: "XN",
        144: "S",
        145: "R",
        146: "=",
        193: "L",
        194: "L",
        195: "L",
        197: "T",
        198: "T",
        199: "T",
        216: "OPN",
    }
    require(mnemonic.get(tag) == op, "formal opcode")
    slot = be(span[2:]) // 2 - 1
    sig = signature(layout, block)
    matches = [
        (i, sizes[formal_type])
        for i, (name, formal_type, _) in enumerate(sig)
        if name == val[1:] and formal_type in sizes
    ]
    require(len(matches) == 1, "formal name")
    return (2 * (matches[0][0] + 1), matches[0][1]), (2 * (slot + 1), slot_width(ss, slot))


def category(op, operand):
    if op.startswith("J") or op == "LOOP":
        return "other"
    if op in ("CALL", "UC", "CC", "OPN") and not operand.startswith("#"):
        return "target"
    if operand.startswith("#"):
        return "local"
    if re.match(r'^(?:"[^"]+"|DB\s*\d+)\.', operand):
        return "DB"
    if operand.startswith('"'):
        return "symbol"
    if re.match(r"^(?:[MIQL][BWD]?|P[IQ][BWD]|D[BI][XBWD]|[TC])\s*\d", operand):
        return "absolute"
    if "#" in operand and ("[" in operand or operand.startswith("P##")):
        return "indirect"
    return "other"


def far_input(span, i, saved):
    advance = 0
    while span.startswith(bytes.fromhex("fe0a7fd0"), i):
        advance += 0x7FD0
        i += 4
    load = direct(span[i : i + 4])
    require(load and load[0] in ("A", "L") and load[1][0] == "AR2", "far load")
    require(span[i + 4 : i + 8] == b"\xfe\x6b" + saved, "far restore")
    _, pos, width, _ = load[1]
    return i + 8, ("AR2", advance + pos, width, None)


def fc_frame(span):
    # Scan forward from BLD. No pattern search for UC or the descriptor header.
    require(span[:2] in (b"\x10\x01", b"\x10\x07"), "not an FC frame")
    require(span[-2:] == bytes([16, span[1] + 1]), "frame end")
    i = 6 if span[2:4] == b"\x41\x60" else 2
    save = i
    writes = {}
    pending = None
    db = None

    def put(bit, width, value):
        require(
            not any(bit < start + size and start < bit + width for start, (size, _) in writes.items()),
            "overlapping staging",
        )
        writes[bit] = (width, value)

    while i + 2 <= len(span):
        opcode, spec = span[i : i + 2]
        if opcode == 61 or (opcode == 251 and spec in (112, 116)):
            break
        if span.startswith(bytes.fromhex("fe0a7fd0"), i):
            require(pending is None and db is None and span[save : save + 2] == b"\xfe\x6f", "far FC input")
            i, pending = far_input(span, i, span[save + 2 : save + 4])
            continue
        if opcode == 254 and spec in (0x6F, 0x6B):
            require(pending is None, "saved register sequence")
            i += 4
            continue
        if (
            opcode == 251
            and spec == 77
            and span[i + 2 : i + 4] == b"\x7e\x66"
            and span[i + 6 : i + 8] == b"\xfe\x0a"
            and span[i + 10 : i + 14] == b"\xfe\x0d\xfe\x6b"
            and span[i + 16 : i + 18] == b"\x7e\x67"
        ):
            require(
                pending is None
                and i + 20 <= len(span)
                and span[save : save + 2] == b"\xfe\x6f"
                and span[save + 2 : save + 4] == span[i + 14 : i + 16],
                "DI pointer staging",
            )
            put(be(span[i + 4 : i + 6]) * 8, 16, "instance")
            put(be(span[i + 18 : i + 20]) * 8, 32, ("AR2", be(span[i + 8 : i + 10])))
            i += 20
            continue
        if opcode == 32 or opcode == 251 and spec == 120:
            require(db is None and pending is None, "ambiguous open")
            db = spec if opcode == 32 else be(span[i + 2 : i + 4])
            i += 2 if opcode == 32 else 4
            continue
        if opcode in (40, 48, 56):
            length = {40: 2, 48: 4, 56: 6}[opcode]
            require(pending is None and db is None, "compound staging")
            pending = ("constant", opcode, spec, be(span[i + 2 : i + length]) if opcode != 40 else spec)
            i += length
            continue
        if opcode == 104 and spec in (28, 29):
            require(pending is None, "compound bool")
            pending = ("bool", spec)
            i += 2
            continue
        if opcode == 251 and spec in (0xC1, 0xC2, 0xC3):
            require(pending is None, "compound formal")
            pending = ("formal", be(span[i + 2 : i + 4]), spec)
            i += 4
            continue
        length = 4 if opcode in (0, 1, 5, 9, 65, 73, 121, 126, 190) else 2
        dst = direct(span[i : i + length])
        require(dst, "unknown frame instruction")
        op, (area, bit_offset, width, _) = dst
        if op in ("L", "A"):
            require(pending is None and (db is None or area == "DB"), "compound input")
            pending = (area, bit_offset, width, db)
            db = None
        elif op in ("T", "=") and area == "L":
            require(pending and bit_offset not in writes, "ambiguous staging")
            put(bit_offset, width, pending)
            pending = None
        else:
            raise Outside("complex staging")
        i += length
    require(pending is None and db is None and i + 2 <= len(span), "missing UC")
    return fc_descriptors(span, i, writes)


def fc_descriptors(span, i, writes):
    length = 2 if span[i] == 61 else 4
    target = direct(span[i : i + length])
    require(target and target[0] == "UC", "UC target")
    i += length
    require(span[i : i + 2] == b"\x70\x0b", "descriptor jump")
    end = i + 2 * be(span[i + 2 : i + 4])
    i += 4
    require(i <= end <= len(span) - 2 and (end - i) % 4 == 0, "descriptor bounds")
    descriptors = [span[j : j + 4] for j in range(i, end, 4)]
    outputs = fc_outputs(span, end)
    return target[1][0] + str(target[1][1]), descriptors, writes, outputs


def fc_outputs(span, pos):
    """Recognize only complete sequences of L-to-AR2 copy backs after the jump."""
    save = 6 if span[2:4] == b"\x41\x60" else 2
    if (
        span[save : save + 2] != b"\xfe\x6f"
        or span[pos : pos + 4] != b"\xfe\x6b" + span[save + 2 : save + 4]
    ):
        return {}
    outputs = {}
    pos += 4
    while pos + 8 <= len(span) - 2:
        load = direct(span[pos : pos + 4])
        store = direct(span[pos + 4 : pos + 8])
        if not load or not store or (load[0], store[0]) not in (("A", "="), ("L", "T")):
            return {}
        area, bit, width, _ = load[1]
        if area != "L" or store[1][0] != "AR2" or store[1][2] != width or bit in outputs:
            return {}
        outputs[bit] = store[1]
        pos += 8
    return outputs if pos == len(span) - 2 else {}


def call_key(layout, caller, local, operand):
    if not operand.startswith("#"):
        key = ",".join(compact(layout.expand(part.strip())) for part in operand.split(","))
        require(re.fullmatch(r"S?F[BC]\d+(?:,DB\d+)?", key), "indirect call")
        return key
    name = operand[1:]
    require(local[2] == "AR2" and name not in local[0].children, "multi-instance caller")
    if caller not in layout.instances:
        layout.instances[caller] = {
            member: declared
            for group, items in sections(layout.src[caller])
            if group == "VAR"
            for member, declared, _ in items
        }
    declared = layout.instances[caller].get(name)
    require(declared, "missing instance declaration")
    key = compact(layout.expand(declared))
    require(re.fullmatch(r"S?FB\d+", key), "multi-instance type")
    base, _, _ = layout.path(local[1], name)
    return f"{key},AR2+{base}"


class FbReader:
    """Walk BLD 3 and 14. CDB puts caller DI in DB. Only DI addresses
    in the callee context can establish parameter positions.
    """

    def __init__(self, span):
        self.data = span
        self.pos = 0
        self.multi = self.take("100e")
        require(self.multi or self.take("1003"), "nonliteral FB frame")
        if self.take("4160"):
            self.word()
        if self.multi:
            require(self.take("fb4d7e66"), "DINO save")
            self.restore_di = bytes.fromhex("fb69") + self.word()
            require(self.take("fb7c") and self.consume(self.restore_di), "DINO restore")
        else:
            require(self.take("fb7cfb79"), "indirect FB")
            self.db = be(self.word())
            self.restore_di = bytes.fromhex("fb79") + self.db.to_bytes(2, "big")
        require(self.take("fe6f"), "missing AR2 save")
        self.restore = bytes.fromhex("fe6b") + self.word()
        self.external = None
        self.base = None
        self.target = None

    def consume(self, pattern):
        if self.data.startswith(pattern, self.pos):
            self.pos += len(pattern)
            return True
        return False

    def take(self, hex_bytes):
        return self.consume(bytes.fromhex(hex_bytes))

    def word(self):
        word = self.data[self.pos : self.pos + 2]
        require(len(word) == 2, "truncated FB frame")
        self.pos += 2
        return word

    def switch(self):
        if self.consume(self.restore_di):
            self.external = None
        elif self.take("fb79"):
            self.external = be(self.word())

    def operand(self):
        self.switch()
        advance = 0
        while self.multi and self.take("fe0a7fd0"):
            advance += 0x7FD0
        head = self.word()
        opcode, spec = head
        instr = head + self.word() if opcode in (0, 1, 5, 9, 65, 73, 121, 126, 190) else head
        caller = opcode in (121, 190) and spec & 0x78 == 0x48
        if caller:
            # Same register-relative encoding as DI, with the DB area selector.
            instr = bytes([opcode, spec + 16]) + instr[2:]
        result = direct(instr)
        require(result and result[0] in ("L", "A", "T", "="), "FB transfer")
        op, (area, offset, width, _) = result
        db = None
        if caller:
            require(area == "AR2", "caller address")
        elif area == "AR2":
            require(self.multi and self.external is None, "relative instance context")
            area = "slot"
        elif area == "DI":
            if self.external is not None:
                area, db = "DB", self.external
            else:
                require(not self.multi, "absolute multi-instance access")
                area = "slot"
        else:
            require(area != "DB", "FB ambiguous DB context")
        if advance:
            require((caller or area == "slot") and self.consume(self.restore), "far operand restore")
            offset += advance
        return op, (area, offset, width, db)

    def call(self):
        if self.multi:
            if not self.take("fe0a"):
                return False
            start = self.pos - 2
            base = be(self.word())
            while self.take("fe0a"):
                require(base % 0x7FD0 == 0, "noncanonical AR2 steps")
                base += be(self.word())
            if self.data[self.pos : self.pos + 1] not in (b"\x75", b"\xfb"):
                self.pos = start
                return False
            self.base = base
        elif self.take("fe0b84000000"):
            self.base = 0
        else:
            return False
        require(self.external is None and self.target is None, "FB call context")
        instr = self.word()
        if instr[0] == 251:
            instr += self.word()
        uc = direct(instr)
        require(uc and uc[0] == "UC" and uc[1][0] == "FB", "FB callee")
        self.target = "FB" + str(uc[1][1])
        require(self.consume(self.restore), "FB restore")
        return True

    def transfer(self):
        opcode = self.data[self.pos]
        if opcode in (40, 48, 56, 104):
            literal = self.word()
            require(not self.target and (opcode != 104 or literal[1] in (28, 29)), "FB literal")
            value = b"".join(self.word() for _ in range({40: 0, 48: 1, 56: 2, 104: 0}[opcode]))
            source = ("constant", opcode, literal[1], be(value) if value else literal[1])
        elif self.multi and self.take("fb4c"):
            source = "instance"
        elif self.multi and self.data.startswith(bytes.fromhex("fe0d"), self.pos + 4) and self.take("fe0a"):
            offset = be(self.word())
            require(self.take("fe0d") and self.consume(self.restore), "pointer restore")
            source = ("AR2", offset)
        else:
            op, source = self.operand()
            require(op in ("A", "L"), "FB source")
        op, dest = self.operand()
        require(op in ("T", "="), "FB destination")
        return (source, dest) if self.target else (dest, source)

    def descriptor(self):
        """BLD 11 stages two byte ANYs, each in four consecutive stores."""
        require(self.take("300010027e66"), "copy ANY header")
        start = be(self.word())
        require(self.take("3003"), "copy length")
        size = be(self.word()) * 8
        require(self.take("7e66") and be(self.word()) == start + 2, "copy length slot")
        if self.take("3003"):
            db = be(self.word())
            area = "DB"
        else:
            require(self.multi and (self.take("fb4c") or self.take("fb4d")), "copy DB")
            area = "AR2" if self.data[self.pos - 1] == 76 else "slot"
            db = None
        require(self.take("7e66") and be(self.word()) == start + 4, "copy DB slot")
        if area == "DB":
            require(self.take("3804"), "copy pointer")
            ptr = be(self.word() + self.word())
            require(129 <= ptr >> 24 <= 135, "copy area")
            area = areas[(ptr >> 24) - 128]
            offset = ptr & 0xFFFFFF
            if area == "DB" and not self.multi and db == self.db:
                area, db = "slot", None
            elif area != "DB":
                require(db == 0, "copy DB context")
                db = None
                if area == "V":
                    area = "L"
        else:
            require(self.take("fe0a"), "copy relative pointer")
            offset = be(self.word())
            while self.take("fe0a"):
                require(offset % 0x7FD0 == 0, "far pointer steps")
                offset += be(self.word())
            require(self.take("fe0d") and self.consume(self.restore), "copy restore")
        require(self.take("7e67") and be(self.word()) == start + 6, "copy address slot")
        return start, (area, offset, size, db)

    def copy(self):
        require(self.external is None, "composite DB context")
        if self.target:
            require(self.take("70067e66"), "STW save")
            saved = self.word()
        src, actual = self.descriptor()
        dst, slot = self.descriptor()
        require(dst == src + 10 and src >= 2 and slot[2] == actual[2], "copy extent")
        require(self.take("fb740014700b0008"), "BLKMOV")
        ret = src - 2
        if self.target:
            status = be(saved)
            require(status in (src - 2, dst + 10), "STW scratch")
            if status == src - 2:
                ret -= 2
        require(ret >= 0, "RET_VAL scratch")
        for addr in (src, ret, dst):
            require(be(self.word() + self.word()) == 0x87000000 + addr * 8, "BLKMOV descriptor")
        if self.target:
            require(self.take("7e62") and self.word() == saved and self.take("7007"), "STW restore")
            return actual, slot
        return slot, actual


def fb_frame(span):
    reader = FbReader(span)
    writes, reads = {}, {}
    while reader.pos < len(span) - 4:
        reader.switch()
        if reader.pos == len(span) - 4 or reader.call():
            continue
        slot, actual = reader.copy() if reader.take("100b") else reader.transfer()
        table = reads if reader.target else writes
        require(slot and slot[0] == "slot" and slot[1] not in table, "ambiguous FB slot")
        require(
            not any(
                start < slot[1] + slot[2] and slot[1] < start + width for start, (width, _) in table.items()
            ),
            "overlapping FB slots",
        )
        if actual and actual[0] == "slot" and not reader.multi:
            actual = ("DB", actual[1], actual[2], reader.db)
        table[slot[1]] = (slot[2], actual)
    require(reader.target and reader.external is None and reader.pos == len(span) - 4, "FB end")
    require(reader.take("fb7c100f" if reader.multi else "fb7c1004"), "FB closing")
    if reader.multi:
        target = f"{reader.target},AR2+{reader.base}"

        def relative(table):
            require(all(pos >= reader.base for pos in table), "instance offset")
            return {pos - reader.base: value for pos, value in table.items()}

        return target, relative(writes), relative(reads)
    return f"{reader.target},DB{reader.db}", writes, reads


def fb_parameter(layout, key, local, name, val, ty, sec, transfers):
    require(sec in ("VAR_INPUT", "VAR_OUTPUT"), "unsupported FB formal")
    pos, declared, _ = layout.path(layout.block(key), name)
    table = transfers[1 if sec == "VAR_INPUT" else 2]
    require(pos in table, "no transfer for FB slot")
    width, old = table[pos]
    if ty in ("ANY", "POINTER"):
        return parameter(
            layout, local, val, ty, sec, (0x87000000 + pos).to_bytes(4, "big"), table, staged=True
        )
    if ty == "BLOCK_DB" and width == 16 and old[:3] == ("constant", 48, 3):
        text = compact(layout.expand(val))
        require(re.fullmatch(r"DB\d+", text), "dynamic DB")
        return text, "DB" + str(old[3])
    require(
        isinstance(old, tuple)
        and len(old) == 4
        and old[0] not in ("DI", "slot", "constant")
        and old[2] == width == declared.size,
        "literal or complex FB transfer",
    )
    new, actual, _ = numeric(layout, local, val)
    composite = ("STRUCT", "ARRAY", "STRING", "DATE_AND_TIME")
    if ty == "BLOCK_DB" and actual.name == ty:
        return new, old
    if declared.name in composite:
        require(actual.name in composite and actual.size > 0, "composite FB operand")
    else:
        require(
            ty in codes and codes[ty] <= 12 and actual.name in codes and codes[actual.name] <= 12,
            "non-scalar FB operand",
        )
    return new, old


def fb_target(span):
    require(
        span[:2] in (b"\x10\x03", b"\x10\x09")
        and span[2:4] == b"\x41\x60"
        and span[6:10] == b"\xfb\x7c\xfb\x79",
        "FB instance prelude",
    )
    require(span[-4:] == bytes([251, 124, 16, span[1] + 1]), "FB closing")
    # Only a terminal call immediately after LAR2 P#DBX 0.0 and before the restore.
    db = be(span[10:12])
    require(span[12:14] == b"\xfe\x6f" and span[-8:-4] == b"\xfe\x6b" + span[14:16], "FB restore")
    for width in (2, 4):
        if span[-14 - width : -8 - width] == bytes.fromhex("fe0b84000000"):
            uc = direct(span[-8 - width : -8])
            require(uc and uc[0] == "UC" and uc[1][0] in ("FB", "SFB"), "FB UC")
            return uc[1][0] + str(uc[1][1]) + ",DB" + str(db)
    raise Outside("FB copy back or other prelude")


def actual_pointer(layout, local, operand, any_type):
    m = re.fullmatch(r"P#(?:DB\s*(\d+)\.)?(DBX|DIX|I|Q|M|L)\s*(\d+)\.([0-7])(?:\s+(\w+)\s+(\d+))?", operand)
    if m:
        area = m[2].rstrip("X")
        db = int(m[1] or 0)
        bit_offset = int(m[3]) * 8 + int(m[4])
        require((not db or area == "DB") and area not in ("L", "DI"), "dynamic pointer area")
        if any_type:
            require(m[5] in codes and m[6], "literal type")
            return codes[m[5]], int(m[6]), db, area, bit_offset
        require(not m[5], "pointer with extent")
        return db, area, bit_offset
    (area, bit_offset, width, db), declared, cross = numeric(layout, local, operand)
    require(
        area in ("DB", "M", "I", "Q", "L", "AR2") and (area != "DB" or db is not None), "dynamic actual"
    )
    base = ("instance" if area == "AR2" else db or 0, "V" if area == "L" else area, bit_offset)
    if not any_type:
        return base
    if declared.name in ("STRUCT", "ARRAY", "STRING", "DATE_AND_TIME"):
        require(width % 8 == 0, "non-byte size")
        char = declared.name == "ARRAY" and declared.elem.name == "CHAR" and not cross
        return (3 if char else 2, width // 8, *base)
    require(declared.name in codes and codes[declared.name] <= 12, "forwarded ANY")
    return codes[declared.name], 1, *base


def parameter(layout, local, operand, ty, sec, desc, writes, staged=False, caller=None, outputs=None):
    bit_offset = be(desc[1:])
    if ty == "BLOCK_DB" and sec == "VAR_INPUT":
        require(desc[2:] == bytes(2) and be(desc[:2]) > 0, "dynamic DB number")
        text = compact(layout.expand(operand))
        require(re.fullmatch(r"DB\d+", text), "indirect DB actual")
        return text, "DB" + str(be(desc[:2]))
    require(129 <= desc[0] <= 135, "non-area descriptor")
    area = areas[desc[0] - 128]

    if outputs and area == "V" and sec == "VAR_OUTPUT" and bit_offset in outputs:
        actual = outputs[bit_offset]
        require(ty in codes and codes[ty] <= 12 and sizes[ty] == actual[2], "FC output width")
        expected, declared, _ = numeric(layout, local, operand)
        require(declared.name in codes and codes[declared.name] <= 12, "FC output type")
        return expected, actual

    # A V descriptor can point straight into declared caller TEMP storage.
    # Never interpret the compiler's staging area as a user local.
    width = sizes[ty]
    if (
        area == "V"
        and local
        and not staged
        and operand.startswith("#")
        and operand[1:].split(".")[0].split("[")[0] in local[0].children
        and not any(
            start < bit_offset + width and bit_offset < start + size for start, (size, _) in writes.items()
        )
    ):
        expected, declared, _ = numeric(layout, local, operand)
        require(
            declared.name == ty
            or ty in codes
            and codes[ty] <= 12
            and declared.name in codes
            and codes[declared.name] <= 12,
            "TEMP type",
        )
        require(
            expected[1] == bit_offset
            or any(
                pos == bit_offset and node.size == width and node.name in codes
                for pos, node in local[0].children.values()
            ),
            "TEMP padding",
        )
        return expected, ("L", bit_offset, width, None)

    if ty in ("ANY", "POINTER"):
        return pointer_parameter(layout, local, operand, ty, sec, area, bit_offset, writes, staged)
    require(
        ty in codes and codes[ty] <= 12 and (sec == "VAR_INPUT" or area in ("M", "I", "Q")),
        "non-elementary or output",
    )
    if caller and area == "V" and bit_offset in writes:
        size, value = writes[bit_offset]
        if value[0] == "formal":
            block, ss = caller
            require(block.startswith("FC") and operand.startswith("#") and size == width, "forwarded slot")
            return fc_formal(
                layout, block, operand, "L", bytes([251, value[2]]) + value[1].to_bytes(2, "big"), ss
            )
    expected, declared, _ = numeric(layout, local, operand)
    require(declared.name in codes and codes[declared.name] <= 12, "composite actual")
    width = sizes[ty]
    if area == "V":
        require(bit_offset in writes and writes[bit_offset][0] == width, "missing staged cell")
        original = writes[bit_offset][1]
        require(
            isinstance(original, tuple)
            and original[0] in ("AR2", "I", "Q", "M", "L", "DB", "DI")
            and original[2] == width,
            "literal or forwarded input",
        )
    else:
        require(area in ("M", "I", "Q"), "implicit data register")
        original = (area, bit_offset, width, None)
    return expected, original


def pointer_parameter(layout, local, operand, ty, sec, area, bit_offset, writes, staged):
    def cell(delta, width):
        loc = bit_offset + delta * 8
        require(loc in writes and writes[loc][0] == width, "missing staged cell")
        return writes[loc][1]

    def word(delta):
        val = cell(delta, 16)
        require(
            isinstance(val, tuple) and val[0] == "constant" and (val[1] == 40 or val[1:3] == (48, 3)),
            "dynamic word",
        )
        return val[3]

    any_type = ty == "ANY"
    require(area == "V" and bit_offset % 8 == 0, "not a staged pointer")
    require(sec == "VAR_INPUT" or (not staged and ty == "ANY" and sec == "VAR_OUTPUT"), "non-input pointer")
    prefix = ()
    if any_type:
        header = cell(0, 16)
        require(header[:3] == ("constant", 48, 0) and header[3] >> 8 == 16, "ANY header")
        prefix = (header[3] & 255, word(2))
    delta = 4 if any_type else 0
    ptr = cell(delta + 2, 32)
    if cell(delta, 16) == "instance":
        require(ptr[0] == "AR2", "dynamic DI")
        original = (*prefix, "instance", "AR2", ptr[1])
    else:
        require(ptr[:3] == ("constant", 56, 4) and 129 <= ptr[3] >> 24 <= 135, "dynamic pointer")
        original = (*prefix, word(delta), areas[(ptr[3] >> 24) - 128], ptr[3] & 0xFFFFFF)
    return actual_pointer(layout, local, operand, any_type), original


def argument_category(ty):
    if ty in ("ANY", "POINTER"):
        return "arg." + ty
    if ty == "?":
        return "arg.unknown"
    return "arg.elementary" if ty in codes and codes[ty] <= 12 else "arg.other"


class Audit:
    def __init__(self, layout, ss, mode):
        self.layout = layout
        self.ss = ss
        self.mode = mode
        self.rows = []

    def add(self, cat, line, source, check):
        kind = "call" if cat.startswith("arg.") else "local" if cat in ("local", "indirect") else "global"
        if self.mode not in ("all", kind):
            return
        row = dict(block=self.block_name, line=line, offset=self.pos, category=cat, source=source)
        try:
            require(self.pos is not None, "network alignment")
            new, old = check()
            row.update(status="equal" if new == old else "differs", original=old, final=new)
        except Outside as e:
            row.update(status="outside", reason=str(e))
        self.rows.append(row)

    def block(self, block, source, raw, off, net):
        self.block_name = block
        layout = self.layout
        local = layout.local(block)
        for (line, op, operand, args), self.pos, span in synchronized(program(source), off, net, raw):
            cat = category(op, operand)
            if op == "CALL":
                self.call(local, line, operand, args, span)
                continue

            def check():
                if cat == "target" and "[" in operand:
                    raise Outside("dynamic block number")
                if cat == "other":
                    raise Outside("non-address or unsupported operand")
                if cat == "indirect":
                    raise Outside("indirect or pointer expression")
                if (
                    cat == "local"
                    and block.startswith("FC")
                    and operand[1:].split(".")[0].split("[")[0] not in local[0].children
                ):
                    return fc_formal(layout, block, operand, op, span, self.ss.get(block, b""))
                old = access(op, span)
                if cat == "DB" and old[0] == "DB" and old[3] is None:
                    try:
                        return numeric(layout, local, operand)[0], old
                    except Outside:
                        return "explicit DB open required", old
                new, declared, _ = numeric(layout, local, operand)
                if cat == "target":
                    require(new[2] == 0, "dynamic block number")
                else:
                    require(
                        declared.name not in ("STRUCT", "ARRAY", "STRING", "ANY", "POINTER"), "non-scalar"
                    )
                return new, old

            self.add(cat, line, op + " " + operand, check)

    def call(self, local, line, operand, args, span):
        layout = self.layout
        frame = None
        fb = None
        sig = []
        error = "frame unavailable"
        key = None
        try:
            key = call_key(layout, self.block_name, local, operand)
            if span[:2] in (b"\x10\x01", b"\x10\x07"):
                frame = fc_frame(span)
                old = frame[0]
            else:
                try:
                    fb = fb_frame(span)
                    old = fb[0]
                except Outside as failure:
                    try:
                        old = fb_target(span)
                    except Outside:
                        raise failure
        except Outside as e:
            error = str(e)
            old = None

        def target():
            require(old is not None, error)
            return key, old

        self.add("target", line, "CALL " + operand, target)
        try:
            if key == "SFC20":
                sig = [
                    ("SRCBLK", "ANY", "VAR_INPUT"),
                    ("RET_VAL", "INT", "VAR_OUTPUT"),
                    ("DSTBLK", "ANY", "VAR_OUTPUT"),
                ]
            else:
                require(key and key.startswith(("FB", "FC")), error if old is None else "system call")
                sig = signature(layout, key.split(",")[0])
        except Outside as e:
            error = str(e)
        self.arguments(local, args, key, old, sig, fb, frame, error)

    def arguments(self, local, args, key, old, sig, fb, frame, error):
        layout = self.layout
        for line_number, formal, val in args:
            matches = [
                (i, formal_type, section_name)
                for i, (name, formal_type, section_name) in enumerate(sig)
                if name == formal
            ]
            ty = matches[0][1] if len(matches) == 1 else "?"
            cat = argument_category(ty)

            def check():
                if fb:
                    require(
                        old == key and len(matches) == 1 and sum(arg[1] == formal for arg in args) == 1,
                        "FB parameter mapping",
                    )
                    _, formal_type, section_name = matches[0]
                    return fb_parameter(
                        layout, key.split(",")[0], local, formal, val, formal_type, section_name, fb
                    )
                require(
                    frame and old == key,
                    "FB transfers outside"
                    if old and not frame
                    else error
                    if not frame
                    else "changed target",
                )
                require(
                    len(matches) == 1
                    and len(frame[1]) == len(sig) == len(args)
                    and len({arg[1] for arg in args}) == len(args)
                    and {arg[1] for arg in args} == {arg[0] for arg in sig},
                    "formal mapping",
                )
                i, formal_type, section_name = matches[0]
                require(formal_type in codes, "unsupported formal type")
                if key != "SFC20":
                    code, section = slot_type(self.ss.get(key, b""), i)
                    require(
                        (code, section)
                        == (
                            codes[formal_type],
                            {"VAR_INPUT": 1, "VAR_OUTPUT": 2, "VAR_IN_OUT": 3}[section_name],
                        ),
                        "changed callee signature",
                    )
                return parameter(
                    layout,
                    local,
                    val,
                    formal_type,
                    section_name,
                    frame[1][i],
                    frame[2],
                    caller=(self.block_name, self.ss.get(self.block_name, b"")),
                    outputs=frame[3],
                )

            self.add(cat, line_number, formal + " := " + val, check)


def run(build, data, off, mode="all"):
    raw, decl, ss, net = data
    layout, stl, filenames = inputs(build, decl)
    audit = Audit(layout, ss, mode)
    for block, source in stl.items():
        audit.block(block, source, raw.get(block, b""), off.get(block, []), net.get(block, []))
    counts = collections.defaultdict(collections.Counter)
    reasons = collections.Counter()
    for row in audit.rows:
        row["file"] = filenames[row["block"]]
        counts[row["category"]][row["status"]] += 1
        if "reason" in row:
            reasons[row["reason"]] += 1
    return dict(blocks=len(stl), sources=sorted(stl), counts=counts, outside=reasons, rows=audit.rows)


def folder_id(build, override=None, project=None):
    """Repeated program names acquire an ID suffix. The first retains its name."""
    if override:
        return override.lower()
    match = re.search(r"(?:^|_)([0-9a-fA-F]{8})$", build.name)
    if match:
        return match[1].lower()
    if project is None:
        raise ValueError("specify --folder for a named program")
    if project.is_dir():
        table = next(
            (
                path.read_bytes()
                for path in project.rglob("*")
                if path.as_posix().lower().endswith("/ombstx/offline/bstcntof.dbf")
            ),
            None,
        )
    else:
        with closing(sqlite3.connect(project.as_uri() + "?immutable=1", uri=True)) as connection:
            row = connection.execute(
                "select bytes from original_file where lower(path)='ombstx/offline/bstcntof.dbf'"
            ).fetchone()
            table = row[0] if row else None
    if not table:
        raise ValueError("missing BSTCNTOF.DBF for named program, specify --folder")
    count, header, width = struct.unpack_from("<IHH", table, 4)
    columns = {}
    pos = 1
    for index in range(32, header - 1, 32):
        length = table[index + 16]
        columns[table[index : index + 11].rstrip(b"\0")] = slice(pos, pos + length)
        pos += length
    if not {b"ID", b"NAME"} <= columns.keys():
        raise ValueError("missing ID or NAME in BSTCNTOF.DBF")
    for index in range(header, header + count * width, width):
        record = table[index : index + width]
        if record[:1] == b" " and text(record[columns[b"NAME"]]).strip() == build.name:
            return format(int(record[columns[b"ID"]]), "08x")
    raise ValueError(f"unknown program directory {build.name}, specify --folder")


def summary(report):
    print(f"{report['blocks']} STL sources")
    print(f"{'class':<20} {'equal':>8} {'differs':>8} {'outside':>8}")
    for category, counts in sorted(report["counts"].items()):
        print(f"{category:<20} {counts['equal']:8} {counts['differs']:8} {counts['outside']:8}")
    differences = [row for row in report["rows"] if row["status"] == "differs"]
    for row in differences:
        print(
            f"{row['file']}:{row['line']} 0x{row['offset']:04x} {row['source']}  "
            f"{row['original']} -> {row['final']}"
        )
    return int(bool(differences))


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("bin")
    parser.add_argument("original", type=Path)
    parser.add_argument("build", type=Path)
    parser.add_argument("--folder", help="override the build directory's block folder ID")
    parser.add_argument("--json", type=Path)
    parser.add_argument("--slice", choices=["global", "local", "call", "all"], default="all")
    args = parser.parse_args()
    project = args.original.resolve()
    try:
        with tempfile.TemporaryDirectory() as tmp:
            if project.suffix.lower() == ".sclb" and project.is_file():
                project = Path(shutil.copyfile(project, Path(tmp) / "input.sclb"))
            if project.suffix.lower() == ".s7p":
                project = project.parent
            folder = folder_id(args.build, args.folder, project)
            data = original(project, folder)
            starts = offsets(args.bin, project, folder, Path(tmp) / "offsets")
        report = run(args.build, data, starts, args.slice)
        if args.json:
            args.json.write_text(json.dumps(report, ensure_ascii=False), encoding="utf8")
        return summary(report)
    except (OSError, ValueError, sqlite3.Error, struct.error, subprocess.CalledProcessError) as error:
        print(f"addr_check: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
