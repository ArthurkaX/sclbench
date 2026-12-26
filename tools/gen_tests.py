"""Write the lifter's probe tables from oracle runs: code (subblock 12/14),
SSBPART, declaration text (subblock 5/4) and the SCL source. The output is flat
in a scratch directory: one file per generated family at
OUT/probes/<family>.rs and a flat OUT/probes.rs module. OUT/probes is created
if missing; OUT/probes.rs and the selected OUT/probes/<family>.rs files are
overwritten, and the written family files are formatted with rustfmt.

Usage: gen_tests.py BIN OUT, run from the directory holding the oracle runs
(oracle/liftNNN). ONLY=a,b limits generation to the comma-separated family
names; with ONLY unset every family is generated. For example, from the
oracle directory:

    ONLY=time python3 -I tools/gen_tests.py BIN scratch

writes flat scratch/probes/time.rs (and scratch/probes.rs).

The repository never uses that flat layout. Find a family under
crates/lift/src/tests/probes/<theme>/<leaf>/: a single-family set is
<family>.rs there, while a split set is a directory <family>/ with mod.rs and
child modules. Copy generated tables or cases by hand into that file or the
matching child module, preserving manual edits, table and case order, and
comments. Do not replace the repository file with scratch output. The flat
OUT/probes.rs is scratch-only and is not used by the repository tree."""
import os, sys, re, glob, subprocess

BIN, OUT = sys.argv[1:]
SLICE = [(n, 'oracle/lift3b' if n == 1731 else 'oracle/lift3d', 'lift3') for n in range(1720, 1733)]
HELD = [(n, 'oracle/lift3h', 'lift3h') for n in (1740, 1741, 1742)]
RECOMPILED = [(n, 'oracle/lift1', 'lift1') for n in (1700, 1701, 1702, 1703, 1704, 1706)]
BOOL = [(1705, 'oracle/lift1', 'lift1')] + [(n, 'oracle/lift4', 'lift4') for n in range(1750, 1776)]
BOOL_HELD = [(n, 'oracle/lift4h', 'lift4h') for n in range(1780, 1798)]
# FC 1805 writes L#100000, which SCL does not accept: it never compiled.
NUM = [(1707, 'oracle/lift1', 'lift1')] + [(n, 'oracle/lift5', 'lift5') for n in range(1800, 1826) if n != 1805]
NUM_HELD = [(n, 'oracle/lift5h', 'lift5h') for n in range(1830, 1850)]
LOOP = [(n, 'oracle/lift2', 'lift2') for n in (1710, 1711, 1713, 1714)] + \
       [(n, 'oracle/lift6', 'lift6') for n in range(1850, 1870)] + \
       [(8406, 'oracle/lift362', 'lift362')] + \
       [(n, 'oracle/lift366', 'lift366') for n in range(8810, 8816)] + \
       [(n, 'oracle/lift366', 'lift366', 'FB') for n in (8810, 8811)] + \
      [(n, 'oracle/lift366', 'lift366') for n in (8701, 8702, 8703, 8705, 8706, 8707)] + \
      [(n, 'oracle/lift366', 'lift366', 'FB') for n in (8700, 8704)]
LOOP_DBS = [(9006, 'oracle/lift362', 'lift362'), (9200, 'oracle/lift366', 'lift366'), (8790, 'oracle/lift366', 'lift366')]
LOOP_HELD = [(n, 'oracle/lift7h', 'lift7h') for n in range(1870, 1888)]
# FC 1900 assigns an input and never compiled.
CASE = [(1712, 'oracle/lift2', 'lift2')] + \
       [(n, 'oracle/lift8', 'lift8') for n in range(1890, 1910) if n != 1900]
# FC 1915 had a typo and was not compiled.
CASE_HELD = [(n, 'oracle/lift9h', 'lift9h') for n in range(1910, 1922) if n != 1915]
# Calls of FCs: the callees are rows of the same table.
CALL = [(n, 'oracle/lift10', 'lift10') for n in range(1930, 1944)]
CALL_HELD = [(n, 'oracle/lift11h', 'lift11h') for n in range(1950, 1969)]
# Arrays: FC 1983 and 1984 take ARRAY formals, FC 1985 copies a whole
# array and is refused.
ARRAY = [(n, 'oracle/lift12', 'lift12') for n in range(1970, 1990) if n != 1985]
ARRAY_REFUSED = [(1985, 'oracle/lift12', 'lift12')]
ARRAY_HELD = [(n, 'oracle/lift13h', 'lift13h') for n in range(2000, 2018) if n != 2005]
PARENS = ('    // The source writes `{}`; the parentheses on the left are\n'
          '    // redundant, the parse tree is the same.\n')
NESTED_1740 = '  ELSE\n    IF b > 0 THEN\n      r := 0 - b;\n    ELSE\n      r := b;\n    END_IF;\n'
ELSIF_1740 = '  ELSIF b > 0 THEN\n    r := 0 - b;\n  ELSE\n    r := b;\n'
# Sources whose text differs from the lifted one; each lifted text
# recompiles to the original bytes (liftgate run liftgate1).
OVERRIDES = {
    1729: ('FC1729 := (a - b) - (c - d);', 'FC1729 := a - b - (c - d);',
           PARENS.format('(a - b) - (c - d)')),
    1742: ('q := (a - 1) > (b - 2);', 'q := a - 1 > b - 2;', PARENS.format('(a - 1) > (b - 2)')),
    1700: ('FC1700 := a + b * 3;', 'FC1700 := b * 3 + a;',
           '    // The source writes `a + b * 3`; the compiler evaluates the heavier\n'
           '    // operand first, so both orders compile to the same code.\n'),
    1740: (NESTED_1740, ELSIF_1740,
           '    // The source writes ELSE IF; it compiles exactly as ELSIF.\n'),
}

# FBs: FB 1704 declares initial values, refused; FB 1712 calls FC 2020.
# DINT_TO_INT without an instruction in comparisons and selectors.
NARROW = [(n, 'oracle/lift21', 'lift21') for n in range(2030, 2045)]
NARROW_HELD = [(n, 'oracle/lift22h', 'lift22h') for n in range(2050, 2062)]
FB = [(n, 'oracle/lift14', 'lift14', 'FB') for n in range(1700, 1720)]
FB_CALLEES = [(2020, 'oracle/lift14', 'lift14', 'FC')]
INIT = [(n, 'oracle/lift16', 'lift16', 'FB') for n in range(1750, 1764)] + [(n, 'oracle/lift16b', 'lift16b', 'FB') for n in (1764, 1766, 1767, 1768, 1769)]
INIT_HELD = [(n, 'oracle/lift17h', 'lift17h', 'FB') for n in (1780, 1781, 1783, 1784, 1785, 1786, 1788, 1789)] + [(1782, 'oracle/lift17h2', 'lift17h2', 'FB')]
FB_HELD = [(n, 'oracle/lift15h', 'lift15h', 'FB') for n in range(1730, 1746) if n != 1740] + [(1740, 'oracle/lift15h2', 'lift15h2', 'FB')]
FB_HELD_CALLEES = [(n, 'oracle/lift15h', 'lift15h', 'FC') for n in (2021, 2022)]
# Multi-instances: FB 1792-1804 call instances of FB 1790 and 1791; FB 1799
# calls FB 1790 with the global DB 1790, refused (OPN DB).
MULTI = [(n, 'oracle/lift18', 'lift18', 'FB') for n in range(1792, 1805) if n != 1799]
MULTI_CALLEES = [(n, 'oracle/lift18', 'lift18', 'FB') for n in (1790, 1791)]
MULTI_HELD = [(n, 'oracle/lift19h', 'lift19h', 'FB') for n in range(1814, 1826)]
MULTI_HELD_CALLEES = [(n, 'oracle/lift19h', 'lift19h', 'FB') for n in range(1810, 1814)]
# Global instances: FB 1832-1842 and FC 1830-1831 call FB 1830 and 1831
# with the instance DBs 1830-1832; FB 1799 calls FB 1790 with DB 1790.
GLOBAL = [(n, 'oracle/lift20', 'lift20', 'FB') for n in range(1832, 1843)] + \
         [(n, 'oracle/lift20', 'lift20', 'FC') for n in (1830, 1831)] + [(1799, 'oracle/lift18', 'lift18', 'FB')]
GLOBAL_CALLEES = [(n, 'oracle/lift20', 'lift20', 'FB') for n in (1830, 1831)] + [(1790, 'oracle/lift18', 'lift18', 'FB')]
GLOBAL_DBS = [(n, 'oracle/lift20') for n in (1830, 1831, 1832)] + [(1790, 'oracle/lift18')]
# Global data DBs: FC 2070-2083 and FB 2070-2071 read and write DB 2070
# and 2071; held out: FC 2090-2098 and FB 2090 with DB 2090.
DATA = [(n, 'oracle/lift23', 'lift23', 'FC') for n in range(2070, 2084)] + \
       [(n, 'oracle/lift23', 'lift23', 'FB') for n in (2070, 2071)]
DATA_HELD = [(n, 'oracle/lift24h', 'lift24h', 'FC') for n in range(2090, 2099)] + [(2090, 'oracle/lift24h', 'lift24h', 'FB')]
# FC 2102-2113 call FCs with a result, outputs and in/outs, members of DB
# 2100 among the arguments (lift25).
DATA_CALLS = [(n, 'oracle/lift25', 'lift25', 'FC') for n in (2102, 2103, 2104, 2105, 2106, 2107, 2108, 2109, 2110, 2111, 2113)]
DATA_CALLEES = [(n, 'oracle/lift25', 'lift25', 'FC') for n in (2100, 2101, 2112)]
DATA_DBS = [(n, 'oracle/lift23', 'lift23') for n in (2070, 2071)] + [(2090, 'oracle/lift24h', 'lift24h'), (2100, 'oracle/lift25', 'lift25')]
# Members of STRUCTs and ARRAY elements of DB 2120 (lift26; FC 2131
# indexes with a variable, lifted since lift42); held out: DB 2140-2141 with FC
# 2142-2153 calling FC 2140-2141 (lift27h, 13 of 13 on the first run).
AGGREGATE = [(n, 'oracle/lift26', 'lift26', 'FC') for n in range(2120, 2133) if n != 2126]
AGGREGATE_HELD = [(n, 'oracle/lift27h', 'lift27h', 'FC') for n in range(2142, 2154) if n != 2149]
AGGREGATE_HELD_CALLEES = [(n, 'oracle/lift27h', 'lift27h', 'FC') for n in (2140, 2141)]
AGGREGATE_DBS = [(2120, 'oracle/lift26', 'lift26')] + [(n, 'oracle/lift27h', 'lift27h') for n in (2140, 2141)]
# lift29: BYTE, WORD and DWORD. lift30: shifts, rotations and the BOOL
# conversions; FC 2204 holds `SRD 40`, which the decoder does not know.
BITS = [(n, 'oracle/lift29', 'lift29', 'FC') for n in range(2180, 2195)]
SHIFT = [(n, 'oracle/lift30', 'lift30', 'FC') for n in range(2200, 2211) if n != 2204]
BITS_FB = [(2180, 'oracle/lift29', 'lift29', 'FB')]
# lift31h, lift31h2: held out for lift30 (10 of 12 equal on the first run,
# the spilled left operand of OR in FC 2220 and 2227 came out on the right).
# lift32: word logic over a spilled left operand, a BOOL_TO_BYTE spilled.
SHIFT_HELD = [(n, 'oracle/lift31h', 'lift31h', 'FC') for n in range(2220, 2231)] + [(2220, 'oracle/lift31h2', 'lift31h2', 'FB')]
SPILL = [(n, 'oracle/lift32', 'lift32', 'FC') for n in range(2240, 2251)]
# Shifts by a variable count, which stays in ACCU2 after a bare SLD; BYTE
# masks widened to WORD and DINT; a spilled INT widened as it is loaded back
# (lift186, lift188; held-out lift187h).
SHIFT_COUNT = [(n, 'oracle/lift186', 'lift186', 'FC') for n in (3742, 3743, 3744)] + \
    [(3745, 'oracle/lift186', 'lift186', 'FB'), (3749, 'oracle/lift188', 'lift188', 'FC')]
SHIFT_COUNT_HELD = [(n, 'oracle/lift187h', 'lift187h', 'FC') for n in (3746, 3748)] + \
    [(3747, 'oracle/lift187h', 'lift187h', 'FB')]
# STRUCTs held by value; FB 2273 copies a whole STRUCT (lifted since the
# whole_copy family).
STRUCT = [(n, 'oracle/lift33', 'lift33', 'FB') for n in range(2260, 2274)]
STRUCT_STRING = [(8402, 'oracle/lift362', 'lift362', 'FC'),
                 (8501, 'oracle/lift363', 'lift363', 'FC'),
                 (8699, 'oracle/lift365', 'lift365', 'FC'),
                 (8700, 'oracle/lift365', 'lift365', 'FC'),
                 (8702, 'oracle/lift365', 'lift365', 'FC')]
STRUCT_HELD = [(2286, 'oracle/lift34h', 'lift34h', 'FC')] + \
    [(n, 'oracle/lift34h', 'lift34h', 'FB') for n in range(2280, 2291) if n not in (2286, 2289)] + \
    [(2289, 'oracle/lift34h', 'lift34h', 'FC')]
# ARRAYs of BYTE, WORD and DWORD (lift35); pointers with folded constants,
# arrays in STRUCTs (lift36; FC 2329's two-dimensional ARRAY OF BOOL
# lifts since the bool_arrays family).
INDEX = [(n, 'oracle/lift35', 'lift35', 'FB') for n in (2300, 2301, 2302, 2303, 2306, 2307)] + \
    [(n, 'oracle/lift35', 'lift35', 'FC') for n in (2304, 2305)] + \
    [(n, 'oracle/lift36', 'lift36', 'FC') for n in (2320, 2321, 2322, 2323, 2324, 2326, 2328, 2329)] + \
    [(n, 'oracle/lift36', 'lift36', 'FB') for n in (2325, 2327)]
# lift37h (FC 2343 recompiled as lift37h3, FB 2344 and 2347 as lift37h2
# after renaming identifiers SCL reserves): held out for lift35 and lift36,
# 6 of 8 equal on the first run; FC 2345's INT_TO_BYTE and FB 2344's DWORD
# spilled into a word were refused, their rules come from lift38.
INDEX_HELD = [(n, 'oracle/lift37h', 'lift37h', 'FC') for n in (2340, 2341, 2345, 2346)] + \
    [(2342, 'oracle/lift37h', 'lift37h', 'FB')] + \
    [(n, 'oracle/lift37h2', 'lift37h', 'FB') for n in (2344, 2347)] + \
    [(2343, 'oracle/lift37h3', 'lift37h', 'FC')]
# INT_TO_BYTE, DINT_TO_BYTE, DINT_TO_WORD and narrowing conversions spilled.
CONVERT = [(n, 'oracle/lift38', 'lift38', 'FC') for n in range(2360, 2368)]
# STRUCT formals of FCs (lift39, lift39b with a UDT): the callees, the
# blocks passing a temp, a DB member or a static, FC 2388's ARRAY in a
# formal STRUCT; the held-out lift40h (8 of 8 on the first run).
FORMAL_CALLEES = [(n, 'oracle/lift39', 'lift39', 'FC') for n in (2380, 2381, 2387)] + \
    [(2391, 'oracle/lift39b', 'lift39b', 'FC')]
FORMAL = [(n, 'oracle/lift39', 'lift39', 'FC') for n in (2382, 2384, 2388)] + \
    [(2385, 'oracle/lift39', 'lift39', 'FB'), (2393, 'oracle/lift39b', 'lift39b', 'FC')]
FORMAL_DBS = [(2383, 'oracle/lift39', 'lift39'), (2392, 'oracle/lift39b', 'lift39b')]
FORMAL_HELD_CALLEES = [(n, 'oracle/lift40h', 'lift40h', 'FC') for n in (2400, 2401, 2402, 2404, 2405, 2406)]
FORMAL_HELD = [(2403, 'oracle/lift40h', 'lift40h', 'FC'), (2400, 'oracle/lift40h', 'lift40h', 'FB')]
FORMAL_HELD_DBS = [(2400, 'oracle/lift40h', 'lift40h')]
# A formal's AR1 across other DBs (lift41): a data or instance DB read
# through DI keeps it, `OPN DB` makes the compiler load it again.
FORMAL_DB_REGISTER = [(n, 'oracle/lift41', 'lift41', 'FC') for n in (2410, 2411, 2412)]
FORMAL_DB_REGISTER_FB = [(2410, 'oracle/lift41', 'lift41', 'FB')]
FORMAL_DB_REGISTER_DBS = [(2410, 'oracle/lift41', 'lift41'), (2411, 'oracle/lift41', 'lift41')]
# ARRAY elements of global data DBs at computed addresses (lift42), the
# order of a BOOL element beside a composite operand (lift43); an element
# of an ARRAY OF STRUCT lifted since lift45 (FC 2428, FC 2443); the held-out lift44h
# (8 of 8 on the first run).
DB_ARRAY = [(n, 'oracle/lift42', 'lift42', 'FC') for n in (2420, 2421, 2422, 2423, 2424, 2425, 2427, 2428)] + \
    [(2420, 'oracle/lift42', 'lift42', 'FB')]
DB_ARRAY_LOGIC = [(n, 'oracle/lift43', 'lift43', 'FC') for n in (*range(2430, 2442), 2443)] + \
    [(2430, 'oracle/lift43', 'lift43', 'FB')]
# Members of the elements of an ARRAY OF STRUCT with a variable subscript:
# in a global data DB (lift45), in L and in the instance (lift45b), an ARRAY
# in such an element (FC 2458, lifted since lift47); a two-dimensional static
# ARRAY OF STRUCT (FB 2461, lifted since lift351/lift354); the held-out lift46h.
STRUCT_ARRAY = [(n, 'oracle/lift45', 'lift45', 'FC') for n in (2451, 2452, 2453, 2454, 2455, 2457, 2458, 2459, 2460)] + \
    [(2450, 'oracle/lift45', 'lift45', 'FB')] + \
    [(n, 'oracle/lift45b', 'lift45b', 'FC') for n in (2461, 2462)] + \
    [(n, 'oracle/lift45b', 'lift45b', 'FB') for n in (2461, 2462, 2463)]
STRUCT_ARRAY_HELD = [(n, 'oracle/lift46h', 'lift46h', 'FC') for n in range(2470, 2474)] + \
    [(n, 'oracle/lift46h', 'lift46h', 'FB') for n in (2470, 2471)]
# Nested subscripts (lift47): an ARRAY in the elements of an ARRAY OF STRUCT,
# a subscript read from an element, an ARRAY OF STRUCT in a STRUCT, static
# and input; the held-out lift48h.
NESTED = [(n, 'oracle/lift47', 'lift47', 'FC') for n in range(2480, 2484)] + \
    [(n, 'oracle/lift47', 'lift47', 'FB') for n in range(2480, 2483)]
NESTED_HELD = [(n, 'oracle/lift48h', 'lift48h', 'FC') for n in range(2490, 2494)] + \
    [(n, 'oracle/lift48h', 'lift48h', 'FB') for n in (2490, 2491)]
STRUCT_ARRAY_DBS = [(2450, 'oracle/lift45', 'lift45'), (2470, 'oracle/lift46h', 'lift46h'),
                    (2480, 'oracle/lift47', 'lift47'), (2490, 'oracle/lift48h', 'lift48h')]
DB_ARRAY_HELD = [(n, 'oracle/lift44h', 'lift44h', 'FC') for n in range(2444, 2451)] + \
    [(2440, 'oracle/lift44h', 'lift44h', 'FB')]
DB_ARRAY_DBS = [(2420, 'oracle/lift42', 'lift42'), (2430, 'oracle/lift43', 'lift43'), (2440, 'oracle/lift44h', 'lift44h')]
# Positional DBs (lift49): a global DB uploaded without its declaration text,
# lift49u being lift49 with DB 2500's text subblock deleted; the held-out lift50h.
POSITIONAL = [(n, 'oracle/lift49', 'lift49', 'FC') for n in range(2500, 2504)] + \
    [(2500, 'oracle/lift49', 'lift49', 'FB')]
POSITIONAL_HELD = [(n, 'oracle/lift50h', 'lift50h', 'FC') for n in range(2510, 2514)] + \
    [(2510, 'oracle/lift50h', 'lift50h', 'FB')]
POSITIONAL_DBS = [(2500, 'oracle/lift49u'), (2510, 'oracle/lift50hu')]
# Aggregates in instances (lift51c): STRUCT, ARRAY and ARRAY OF STRUCT members of
# multi-instances and instance DBs, an FB's ARRAY IN and OUT; the held-out lift52h.
INSTANCE_CALLEES = [(n, 'oracle/lift51c', 'lift51c', 'FB') for n in (2520, 2521)]
INSTANCE = [(n, 'oracle/lift51c', 'lift51c', 'FB') for n in range(2522, 2525)] + \
    [(n, 'oracle/lift51c', 'lift51c', 'FC') for n in range(2520, 2524)]
INSTANCE_DBS = [(n, 'oracle/lift51c') for n in (2520, 2521)]
INSTANCE_HELD_CALLEES = [(2530, 'oracle/lift52h', 'lift52h', 'FB')]
INSTANCE_HELD = [(n, 'oracle/lift52h', 'lift52h', 'FB') for n in (2531, 2532)] + \
    [(n, 'oracle/lift52h', 'lift52h', 'FC') for n in (2530, 2531)]
INSTANCE_HELD_DBS = [(2530, 'oracle/lift52h')]
# Absolute addresses (lift56): M, I, Q and the periphery by address; the held-out
# lift57h, whose FC 2575 names MD60 and M61.0, which overlap.
ABSOLUTE = [(n, 'oracle/lift56', 'lift56', 'FC') for n in range(2570, 2573)]
ABSOLUTE_HELD = [(2574, 'oracle/lift57h', 'lift57h', 'FC'), (2570, 'oracle/lift57h', 'lift57h', 'FB')]
ABSOLUTE_WIDENED = [(2573, 'oracle/lift57h', 'lift57h', 'FC')]
# Widening conversions (lift58): BYTE_TO_INT, BYTE_TO_DINT, WORD_TO_DINT,
# INT_TO_DWORD by their masks, DWORD_TO_INT without code.
WIDENING = [(n, 'oracle/lift58', 'lift58', 'FC') for n in range(2580, 2590)]
ABSOLUTE_REFUSED = [(2575, 'oracle/lift57h', 'lift57h', 'FC')]
# lift59: an absolute address stored is loaded again, not held in ACCU;
# FC 2592 writes the inputs.
# Two global DBs in one statement of an FC: the second through the DI
# register (lift60, held-out lift61h); an element beside a comparison
# (lift62).
TWO_DBS = [(n, 'oracle/lift60', 'lift60', 'FC') for n in (2600, 2601, 2602, 2604, 2605)] + \
    [(2600, 'oracle/lift60', 'lift60', 'FB')]
TWO_DBS_HELD = [(n, 'oracle/lift61h', 'lift61h', 'FC') for n in range(2610, 2617)] + \
    [(2610, 'oracle/lift61h', 'lift61h', 'FB')]
TWO_DBS_DBS = [(n, 'oracle/lift60', 'lift60') for n in (2600, 2601)] + [(n, 'oracle/lift61h', 'lift61h') for n in (2610, 2611)]
COMPARED = [(n, 'oracle/lift62', 'lift62', 'FC') for n in range(2620, 2627)] + [(2620, 'oracle/lift62', 'lift62', 'FB')]
# A call's output copied into an element (lift65, held-out lift66h).
OUT_ELEMENT_CALLEES = [(2630, 'oracle/lift65', 'lift65', 'FC'), (2660, 'oracle/lift66h', 'lift66h', 'FC'),
                       (2661, 'oracle/lift66h', 'lift66h', 'FC')]
OUT_ELEMENT = [(n, 'oracle/lift65', 'lift65', 'FC') for n in (2631, 2632)] + \
    [(n, 'oracle/lift65', 'lift65', 'FB') for n in range(2631, 2638)]
OUT_ELEMENT_HELD = [(2662, 'oracle/lift66h', 'lift66h', 'FC')] + \
    [(n, 'oracle/lift66h', 'lift66h', 'FB') for n in range(2661, 2666)]
# An element by a variable index as an output or in/out, and a temporary's
# element passed by its address (lift69, lift74; held-out lift73h, lift72h).
# FB 2677's index is an output of the same call.
ELEMENT_ACTUAL_CALLEES = [(2670, 'oracle/lift69', 'lift69', 'FC'), (2680, 'oracle/lift73h', 'lift73h', 'FC'),
                          (2710, 'oracle/lift74', 'lift74', 'FC'), (2720, 'oracle/lift72h', 'lift72h', 'FC')]
ELEMENT_ACTUAL = [(n, 'oracle/lift69', 'lift69', 'FB') for n in range(2671, 2680)] + \
    [(n, 'oracle/lift69', 'lift69', 'FC') for n in (2671, 2672, 2673)] + \
    [(n, 'oracle/lift74', 'lift74', 'FC') for n in (2711, 2712, 2713, 2714, 2716, 2717)] + \
    [(2715, 'oracle/lift74', 'lift74', 'FB')]
ELEMENT_ACTUAL_HELD = [(n, 'oracle/lift73h', 'lift73h', 'FB') for n in (2681, 2682, 2684, 2685, 2686)] + \
    [(2681, 'oracle/lift73h', 'lift73h', 'FC')] + \
    [(n, 'oracle/lift72h', 'lift72h', 'FC') for n in (2721, 2723, 2724)] + \
    [(2722, 'oracle/lift72h', 'lift72h', 'FB')]
ELEMENT_ACTUAL_DBS = [(2670, 'oracle/lift69', 'lift69'), (2680, 'oracle/lift73h', 'lift73h')]
OUT_ELEMENT_DBS = [(2630, 'oracle/lift65', 'lift65'), (2660, 'oracle/lift66h', 'lift66h')]
ABSOLUTE_STORED = [(2590, 'oracle/lift59', 'lift59', 'FC'), (2592, 'oracle/lift59', 'lift59', 'FC')]
# Empty THEN and ELSE (`;`), ELSIF against a nested IF, an element beside
# a condition, and an FC's outputs loaded again after a store (lift75,
# lift77, lift78, lift79, lift81; held-out lift76h, lift80h).
EMPTY_BRANCH = [(n, 'oracle/lift75', 'lift75', 'FC') for n in (2750, 2752, 2753, 2754, 2755, 2756, 2757, 2758)] + \
    [(2759, 'oracle/lift75', 'lift75', 'FB')] + \
    [(n, 'oracle/lift77', 'lift77', 'FC') for n in (2770, 2771, 2772, 2773, 2774, 2775, 2777, 2778, 2781)] + \
    [(n, 'oracle/lift77', 'lift77', 'FB') for n in (2776, 2780)] + \
    [(n, 'oracle/lift78', 'lift78', 'FC') for n in (2782, 2784, 2785, 2786)] + \
    [(2790, 'oracle/lift79', 'lift79', 'FB')] + \
    [(n, 'oracle/lift79', 'lift79', 'FC') for n in range(2791, 2800)] + \
    [(n, 'oracle/lift81', 'lift81', 'FC') for n in range(2810, 2818)]
EMPTY_BRANCH_HELD = [(n, 'oracle/lift76h', 'lift76h', 'FC') for n in range(2760, 2766)] + \
    [(n, 'oracle/lift76h', 'lift76h', 'FB') for n in (2766, 2767)] + \
    [(n, 'oracle/lift80h', 'lift80h', 'FC') for n in (2800, 2801, 2802, 2803, 2804, 2805, 2806, 2808, 2809)] + \
    [(2807, 'oracle/lift80h', 'lift80h', 'FB')]
EMPTY_BRANCH_DBS = [(2770, 'oracle/lift77', 'lift77')]
# TIME, TIME_OF_DAY, DATE, S5TIME and CHAR: operations, literals, initial
# values, conversions and a multi-instance whose statics hold initial values
# (lift82..lift87, lift89, lift90; held-out lift88h). FC 2830 declares a DATE_AND_TIME, refused.
TIME = [(n, 'oracle/lift82', 'lift82', 'FC') for n in (2820, 2821, 2822, 2826)] + \
    [(2829, 'oracle/lift82', 'lift82', 'FB')] + \
    [(n, 'oracle/lift83', 'lift83', 'FB') for n in (2841, 2843, 2844, 2845)] + \
    [(n, 'oracle/lift83', 'lift83', 'FC') for n in (2831, 2833, 2836, 2837, 2838, 2839, 2840, 2846)] + \
    [(2850, 'oracle/lift84', 'lift84', 'FC')] + \
    [(n, 'oracle/lift85', 'lift85', 'FC') for n in (2860, 2861, 2862, 2863, 2864, 2872, 2873, 2874, 2875, 2876)] + \
    [(n, 'oracle/lift86', 'lift86', 'FB') for n in (2877, 2878, 2880)] + \
    [(n, 'oracle/lift86', 'lift86', 'FC') for n in (2865, 2866, 2867, 2868, 2869, 2870, 2871, 2879)] + \
    [(n, 'oracle/lift87', 'lift87', 'FC') for n in (2881, 2882, 2883, 2884, 2885, 2887)] + \
    [(n, 'oracle/lift89', 'lift89', 'FC') for n in (2900, 2901, 2902, 2903, 2904, 2905, 2906, 2907, 2908, 2909, 2911)] + \
    [(2910, 'oracle/lift89', 'lift89', 'FB')] + \
    [(n, 'oracle/lift90', 'lift90', 'FC') for n in (2923, 2925)]
# lift88h2 and lift88h3 hold blocks of lift88h renamed: `left`, `db`, `at`
# and one of `start`, `now`, `limit`, `late` do not compile.
TIME_HELD = [(n, 'oracle/lift88h', 'lift88h', 'FB') for n in (2891, 2894, 2897)] + \
    [(n, 'oracle/lift88h', 'lift88h', 'FC') for n in (2892, 2895)] + \
    [(n, 'oracle/lift88h2', 'lift88h2', 'FC') for n in (2893, 2896)] + \
    [(2890, 'oracle/lift88h3', 'lift88h3', 'FC')]
CODE = {'FC': 12, 'FB': 14, 'DB': 10, 'SFC': 13, 'SFB': 15}
# The declaration text: subblock 5 of an FC, 4 of an FB, 7 of an SFC, 9 of an SFB.
DECL = {'FC': 5, 'FB': 4, 'SFC': 7, 'SFB': 9}

def dump(run, n, sub, kind='FC'):
    out = subprocess.run([BIN, 'project', 'dump', run, f'{kind}{n}', '--subblock', str(sub)],
                         capture_output=True, text=True, check=True).stdout
    parts, cur = {}, None
    for line in out.splitlines():
        m = re.match(r'(MC5CODE|SSBPART|ADDINFO) ', line)
        if m:
            cur = m.group(1); parts[cur] = []; continue
        m = re.match(r'[0-9a-f]{8}  (.*)', line)
        if m and cur:
            parts[cur] += m.group(1).split()
    return parts

def stored_labels(run, n, kind='FC'):
    """The block's symbolic jump labels by target offset, as `project stl
    --offsets` writes them: `0x0044  A7d1: L 1` names offset 0x44, while a jump
    line (`JCN A7d1`) names a label but no target of its own.

    A block's source form can depend on them: an ELSIF and an `ELSE IF` compile
    alike and are told apart only by the numbers of the compiler's labels
    (structure::branch), so a case lifted without them is not the text
    `project lift` gives (fz1121s919 FC21052: `ELSIF inbo1` there, `ELSE IF
    inbo1` here). A family with the `labels` marker gets them as a table beside
    its cases: the same labels the project path decodes with."""
    out = subprocess.run([BIN, 'project', 'stl', '--offsets', run, f'{kind}{n}'],
                         capture_output=True, text=True, check=True).stdout
    found = []
    for line in out.splitlines():
        m = re.match(r'0x([0-9a-f]+)\s+([A-Za-z]\w*):\s', line)
        if m:
            found.append((int(m.group(1), 16), m.group(2)))
    return found


def label_row(n, run, srcdir=None, kind='FC', auto=None):
    """One block's row of a family's label table, or nothing where it has no
    stored labels. Formatted with the sources (format_generated): a table's
    wrapping is `cargo fmt`'s, not this function's."""
    labels = stored_labels(run, n, kind)
    if not labels:
        return ''
    pairs = ', '.join(f'({offset:#06x}, "{name}")' for offset, name in labels)
    return f'    ({n}, &[{pairs}]),\n'


def format_generated(folder, written):
    """Format the files this run wrote, so a regenerated family is
    byte-identical to the committed one: a label table's wrapping is the
    formatter's, and matching it by hand would drift. Only WRITTEN is touched,
    never the families this run did not generate."""
    if written:
        subprocess.run(['rustfmt', '--edition', '2024'] + sorted(written), check=True)


def lifted(run, n, kind='FC'):
    """The lifted text, or None where the lifter refuses the block (exit 3):
    a row of a refusal test keeps its source."""
    res = subprocess.run([BIN, 'project', 'lift', run, f'{kind}{n}'],
                         capture_output=True, text=True)
    if res.returncode == 3:
        return None
    res.check_returncode()
    return res.stdout

def recompiled_comment(source, text, verified=True):
    """Where the lifted text differs from the source, the source's lines;
    the lifted text recompiles to the same bytes (lift gate liftgate11). A
    row whose recompile round has not run says only what the two texts are:
    the stamp is evidence, and claiming it before the round is a guess."""
    src = [l.strip() for l in source.split('\n')]
    out = [l.strip() for l in text.split('\n')]
    differ = [l for l in src if l not in out]
    if not differ:
        return ''
    shown = ' '.join(differ)
    if not verified:
        return f'    // The source writes `{shown}`.\n'
    return (f'    // The source writes `{shown}`;\n'
            '    // the lifted text recompiles to the same code.\n')

def db_names(n, run, srcdir):
    """A global DB's declared paths, one per stored value, as the source the
    cli generates names them (`s.x`, `m[-1, 2]`)."""
    if srcdir is None:
        return []
    out = subprocess.run([BIN, 'project', 'stl', run, f'DB{n}'],
                         capture_output=True, text=True, check=True).stdout
    values = out.split('\nBEGIN\n', 1)[1]
    return re.findall(r'^\s+(.+?) := ', values, re.M)

def global_dbs(run):
    """The global DBs of a run, as DbCase rows: a family of a fuzz run names
    DBs (`DB20000.gword`) only when the declarations come with the cases, and
    a decode without them falls back to the positional paths
    (`DB20000.DW[12]`), which is not the text `project lift` gives
    (fz1121s919 FC20042). Only DBs whose source the run holds as an SCL DB
    block (`DATA_BLOCK`) are taken: an instance DB is no global one."""
    out = subprocess.run([BIN, 'project', 'blocks', run], capture_output=True, text=True).stdout
    rows = []
    for line in out.splitlines():
        m = re.match(r'DB(\d+) ', line)
        if not m:
            continue
        n = int(m.group(1))
        text = subprocess.run([BIN, 'project', 'stl', run, f'DB{n}'],
                              capture_output=True, text=True).stdout
        head = text.split('\nBEGIN\n')[0]
        # A global DB declares a STRUCT of its own; an instance DB names the
        # FB it belongs to (`FB 20002`), and its members are that FB's, which
        # the interface already carries — no declaration of its own to read.
        if not text.startswith('DATA_BLOCK') or 'STRUCT' not in head:
            continue
        # the run's own name is the folder under oracle/, for the docstring's
        # `runs()` and for db_names' `project stl RUN DBn`
        short = run.replace(os.sep, '/').split('/')[1]
        rows.append((n, run, 'oracle/' + short))
    return rows

def db_row(n, run, srcdir=None, auto=None):
    parts = dump(run, n, CODE['DB'], 'DB')
    names = ', '.join(f'"{name}"' for name in db_names(n, run, srcdir))
    return (f'    DbCase {{\n        number: {n},\n        ssb: "{" ".join(parts["SSBPART"])}",\n'
            f'        image: "{" ".join(parts.get("MC5CODE", []))}",\n        names: &[{names}],\n    }},\n')

def sfc_row(n, run, auto=None, kind='SFC'):
    """An SFC or SFB as the Standard Library has it: the record, a stub code
    and the declaration text; no source."""
    code = dump(run, n, CODE[kind], kind)
    decl = bytes(int(b, 16) for b in dump(run, n, DECL[kind], kind)['MC5CODE']).decode('latin-1').replace('\r', '')
    # The library's text ends with a NUL.
    decl = decl.rstrip('\x00')
    return (f'    Case {{\n        number: {n},\n'
            f'        code: "{" ".join(code["MC5CODE"])}",\n'
            f'        ssb: "{" ".join(code["SSBPART"])}",\n'
            f'        declarations: r#"{decl}"#,\n'
            f'        source: "",\n    }},\n')

class MissingSource(Exception):
    """A block whose run folder no longer holds its source (a run cleaned
    since): its family's table cannot be written again from the runs."""


def row(n, run, srcdir, kind='FC', auto=False):
    code = dump(run, n, CODE[kind], kind)
    decl = bytes(int(b, 16) for b in dump(run, n, DECL[kind], kind)['MC5CODE']).decode('latin-1').replace('\r', '')
    found = glob.glob(f'{srcdir}/*{kind}{n}*.scl')
    exact = [f for f in found if f.endswith(f'_{kind}{n}.scl')]
    if exact or found:
        src = open((exact or found)[0], encoding='latin-1').read().replace('\r', '')
    else:
        # A source file holding several FUNCTIONs (a run's callees live in
        # one): take the one that declares this block.
        declaring = [f for f in sorted(glob.glob(f'{srcdir}/*.scl'))
                     if re.search(rf'^\s*FUNCTION(?:_BLOCK)?\s+{kind}{n}\b', open(f, encoding='latin-1').read(), re.M)]
        if not declaring:
            raise MissingSource(f'{kind}{n}: no source in {srcdir}')
        src = open(declaring[0], encoding='latin-1').read().replace('\r', '')
        # an FB's header is FUNCTION_BLOCK (oracle lcase1204b: FCs and FBs in one file)
        at = re.search(rf'^\s*FUNCTION(?:_BLOCK)?\s+{kind}{n}\b', src, re.M).start()
        src = src[at:]
    lines = src.split('\n')
    start = next(i for i, l in enumerate(lines) if l.startswith('FUNCTION'))
    end = next(i for i, l in enumerate(lines) if l.startswith('END_FUNCTION'))
    body = '\n'.join(lines[start:end + 1]) + '\n'
    comment = ''
    if auto:
        text = lifted(run, n, kind)
        if text is not None:
            comment = recompiled_comment(body, text, verified=(auto != 'unverified'))
            body = text
    elif kind == 'FC' and n in OVERRIDES:
        old, new, comment = OVERRIDES[n]
        assert old in body, n
        body = body.replace(old, new)
    return (f'{comment}    Case {{\n        number: {n},\n'
            f'        code: "{" ".join(code["MC5CODE"])}",\n'
            f'        ssb: "{" ".join(code["SSBPART"])}",\n'
            f'        declarations: r#"{decl}"#,\n'
            f'        source: r#"{body}"#,\n    }},\n')
# BLOCK_DB formals and WORD_TO_BLOCK_DB: `dbp.DW[i]`, `dbp.DX[i, j]`, an FC's
# BLOCK_DB actual and an instance's (lift91, lift92; held-out lift93h).
# FC 2938 and FB 2967 pass their own BLOCK_DB on and do not compile.
BLOCK_DB = [(n, 'oracle/lift91', 'lift91', 'FC') for n in (2930, 2931, 2932, 2933, 2934, 2935, 2936, 2937, 2939)] + \
    [(n, 'oracle/lift91', 'lift91', 'FB') for n in (2941, 2942)] + \
    [(n, 'oracle/lift92', 'lift92', 'FC') for n in range(2950, 2966)] + \
    [(n, 'oracle/lift92', 'lift92', 'FB') for n in (2966, 2968)]
BLOCK_DB_HELD = [(n, 'oracle/lift93h', 'lift93h', 'FC') for n in range(2980, 2988)] + \
    [(n, 'oracle/lift93h', 'lift93h', 'FB') for n in (2988, 2989)]
BLOCK_DB_DBS = [(2940, 'oracle/lift91', 'lift91')]
# DWORD_TO_REAL and REAL_TO_DWORD without an instruction at ROUND, TRUNC,
# NEGR, REAL arithmetic and comparisons and DWORD stores (lift94, lift94b;
# held-out lift95h). FC 3009 stores a DINT into a REAL; FC 3010 (SQRT) is in
# MATH_EARLIER.
REAL_BITS = [(n, 'oracle/lift94', 'lift94', 'FC') for n in (3001, 3002, 3003, 3004, 3005, 3006, 3007, 3009, 3011)] + \
    [(n, 'oracle/lift94b', 'lift94b', 'FC') for n in range(3012, 3017)]
REAL_BITS_HELD = [(n, 'oracle/lift95h', 'lift95h', 'FC') for n in range(3020, 3027)]
REAL_BITS_DBS = [(2940, 'oracle/lift94', 'lift94')]
# Absolute accesses with a variable subscript to a DB opened by number:
# `DB3040.DX[i, 5]`, `DB3040.DW[i]`, the second DB in DI, beside an ARRAY
# at the same address (lift96, lift96b; held-out lift97h); constant
# subscripts, `DB3070.DW[6]` is `L DB3070.DBW 6` (lift98; held-out lift99h).
ABSOLUTE_DB = [(n, 'oracle/lift96', 'lift96', 'FC') for n in range(3030, 3044)] + \
    [(3045, 'oracle/lift96', 'lift96', 'FB')] + \
    [(n, 'oracle/lift96b', 'lift96b', 'FC') for n in range(3050, 3055)] + \
    [(n, 'oracle/lift96b', 'lift96b', 'FB') for n in (3055, 3056)] + \
    [(n, 'oracle/lift98', 'lift98', 'FC') for n in range(3070, 3078)]
ABSOLUTE_DB_HELD = [(n, 'oracle/lift97h', 'lift97h', 'FC') for n in range(3060, 3065)] + \
    [(3065, 'oracle/lift97h', 'lift97h', 'FB')] + \
    [(n, 'oracle/lift99h', 'lift99h', 'FC') for n in range(3080, 3086)] + \
    [(3086, 'oracle/lift99h', 'lift99h', 'FB')]
ABSOLUTE_DB_DBS = [(3040, 'oracle/lift96', 'lift96'), (3041, 'oracle/lift96', 'lift96'),
                   (3070, 'oracle/lift98', 'lift98'), (3080, 'oracle/lift99h', 'lift99h')]
# Variable subscripts in the areas SCL addresses by the address alone:
# `PIW[i]`, `MX[i, 3]`, `QW[i] := w` (lift100; held-out lift101h).
ABSOLUTE_MEMORY = [(n, 'oracle/lift100', 'lift100', 'FC') for n in range(3090, 3102)] + \
    [(3102, 'oracle/lift100', 'lift100', 'FB')]
ABSOLUTE_MEMORY_HELD = [(n, 'oracle/lift101h', 'lift101h', 'FC') for n in range(3110, 3117)]

# STRUCT formals of FCs beside the elements of a DB's ARRAY OF STRUCT (lift102,
# lift103, lift105): the element's pointer spilled around the prologue, the
# area pointer left in ACCU1 for a second read of the member; BOOL = and <>
# of an element (lift106); held out lift104h.
FORMAL_ELEMENT = [(n, 'oracle/lift102', 'lift102', 'FC') for n in range(3120, 3130)] + \
    [(n, 'oracle/lift103', 'lift103', 'FC') for n in range(3140, 3145)] + \
    [(n, 'oracle/lift105', 'lift105', 'FC') for n in range(3160, 3164)] + \
    [(n, 'oracle/lift106', 'lift106', 'FC') for n in (3172, 3173)] + \
    [(n, 'oracle/lift106', 'lift106', 'FB') for n in (3170, 3171)]
FORMAL_ELEMENT_HELD = [(n, 'oracle/lift104h', 'lift104h', 'FC') for n in range(3150, 3157)]
FORMAL_ELEMENT_DBS = [(3120, 'oracle/lift102', 'lift102'), (3150, 'oracle/lift104h', 'lift104h')]


# Calls of FCs inside a chain of terms, the RLO of the terms before
# spilled between TAR2 and UC in an FB (lift107), and the call's BOOL
# result on either side of a comparison (lift112: FB 3235 reads q before
# the call writes it, refused); held out lift108h.
CALL_CHAIN = [(n, 'oracle/lift107', 'lift107', 'FC') for n in (3180, 3181, 3189)] + \
    [(n, 'oracle/lift107', 'lift107', 'FB') for n in range(3182, 3189)] + \
    [(n, 'oracle/lift112', 'lift112', 'FC') for n in (3230, 3237)] + \
    [(n, 'oracle/lift112', 'lift112', 'FB') for n in range(3231, 3237)]
CALL_CHAIN_HELD = [(n, 'oracle/lift108h', 'lift108h', 'FC') for n in (3190, 3191, 3198)] + \
    [(n, 'oracle/lift108h', 'lift108h', 'FB') for n in range(3192, 3198)]

# ABS of INT, DINT and REAL, and CASE of an expression (lift109, lift111);
# held out lift110h.
ABS = [(n, 'oracle/lift109', 'lift109', 'FC') for n in (*range(3200, 3208), 3209)] + \
    [(3208, 'oracle/lift109', 'lift109', 'FB')] + \
    [(n, 'oracle/lift111', 'lift111', 'FC') for n in range(3220, 3226)]
ABS_HELD = [(n, 'oracle/lift110h', 'lift110h', 'FC') for n in (3211, 3212, 3213, 3214, 3216)] + \
    [(3215, 'oracle/lift110h', 'lift110h', 'FB')]
ABS_DBS = [(3209, 'oracle/lift109', 'lift109')]
ABS_HELD_DBS = [(3210, 'oracle/lift110h', 'lift110h')]

# FORs with a step that is not a constant (lift28, lift113: FC 3246 steps
# by a call's result, refused; FC 3252 assigns its step in the body, which the
# hidden step cell keeps as it was at the entry);
# held out lift114h.
FOR_BY = [(n, 'oracle/lift28', 'lift28', 'FC') for n in range(2160, 2170)] + \
    [(n, 'oracle/lift113', 'lift113', 'FC') for n in (*range(3240, 3244), *range(3245, 3246), *range(3247, 3251), 3252, 3253, 3254, 3258)] + \
    [(n, 'oracle/lift113', 'lift113', 'FB') for n in (3244, 3251)]
FOR_BY_HELD = [(n, 'oracle/lift114h', 'lift114h', 'FC') for n in (*range(3260, 3264), *range(3265, 3269))] + \
    [(3264, 'oracle/lift114h', 'lift114h', 'FB')]
FOR_BY_DBS = [(3259, 'oracle/lift113', 'lift113')]
FOR_BY_HELD_DBS = [(3269, 'oracle/lift114h', 'lift114h')]
STALE = [(n, 'oracle/lift115', 'lift115', 'FC') for n in (*range(3270, 3276), 3277, 3278)] + \
    [(n, 'oracle/lift115', 'lift115', 'FB') for n in (3276, *range(3280, 3284))] + \
    [(n, 'oracle/lift116h', 'lift116h', 'FC') for n in (*range(3290, 3296), 3298, 3301)] + \
    [(n, 'oracle/lift116h', 'lift116h', 'FB') for n in (3296, 3297, 3300)] + \
    [(n, 'oracle/lift117', 'lift117', 'FC') for n in (3310, 3311, 3312, *range(3314, 3319))] + \
    [(n, 'oracle/lift117', 'lift117', 'FB') for n in (3313, 3320, 3321)]
STALE_HELD = [(n, 'oracle/lift118h', 'lift118h', 'FC') for n in (3330, 3331, 3332, 3333, 3335, 3337, 3338, 3340)] + \
    [(n, 'oracle/lift118h', 'lift118h', 'FB') for n in (3334, 3336, 3339)]
STALE_DBS = [(3279, 'oracle/lift115', 'lift115'), (3299, 'oracle/lift116h', 'lift116h'),
             (3319, 'oracle/lift117', 'lift117')]
STALE_HELD_DBS = [(3341, 'oracle/lift118h', 'lift118h')]

# AT views over temporaries and an FB's formals and statics: ARRAYs of BOOL,
# BYTE and WORD by constant and variable subscripts, several over one
# variable (lift119, lift120: FC 3363's view of an FC input is reached
# through its pointer, refused); held out lift121h (FC 3370 in lift121h3 and
# FB 3374 in lift121h2, renamed for SCL's keywords).
VIEW = [(n, 'oracle/lift119', 'lift119', 'FC') for n in (3350, 3352, 3353, 3354)] + \
    [(n, 'oracle/lift119', 'lift119', 'FB') for n in (3355, 3356)] + \
    [(n, 'oracle/lift120', 'lift120', 'FC') for n in (3360, 3361, 3362, 3366)] + \
    [(n, 'oracle/lift120', 'lift120', 'FB') for n in (3364, 3365)]
VIEW_REFUSED = [(3363, 'oracle/lift120', 'lift120', 'FC')]
VIEW_HELD = [(3370, 'oracle/lift121h3', 'lift121h3', 'FC'), (3374, 'oracle/lift121h2', 'lift121h2', 'FB')] + \
    [(n, 'oracle/lift121h', 'lift121h', 'FC') for n in (3371, 3372, 3375)] + \
    [(3373, 'oracle/lift121h', 'lift121h', 'FB')]
# AT views over ARRAYs of scalars: the ARRAY's dimensions and one more
# splitting each element, BOOLs, BYTEs and WORDs (lift183; held-out
# lift184h, FB 3735's view of an FB's input ARRAY did not compile).
ARRAY_VIEW = [(n, 'oracle/lift183', 'lift183', 'FB') for n in (3729, 3730, 3732)] + \
    [(3731, 'oracle/lift183', 'lift183', 'FC')]
ARRAY_VIEW_HELD = [(n, 'oracle/lift184h', 'lift184h', 'FB') for n in (3733, 3736)] + \
    [(3734, 'oracle/lift184h', 'lift184h', 'FC')]
# Calls of SFCs copied from the Standard Library into the program (lift122,
# lift122b), call inputs converted without code (lift124, lift124b; held-out
# lift123h, lift125h). lift122b and lift123h2 hold probes renamed: an
# output `ok` and a WORD compared with `>` do not compile, nor do calls of
# SFC 33, 39 and 40 (lift123d), nor FB 3407 of lift125h.
SFC = [(n, 'oracle/lift122', 'lift122', 'FC') for n in (3380, 3381, 3382, 3383, 3384, 3386)] + \
    [(3387, 'oracle/lift122b', 'lift122b', 'FC'), (3385, 'oracle/lift122b', 'lift122b', 'FB')] + \
    [(n, 'oracle/lift124', 'lift124', 'FC') for n in (3400, 3401)] + \
    [(3402, 'oracle/lift124', 'lift124', 'FB')] + \
    [(n, 'oracle/lift124b', 'lift124b', 'FC') for n in (3405, 3409)]
SFC_HELD = [(n, 'oracle/lift123h', 'lift123h', 'FC') for n in (3390, 3391, 3394)] + \
    [(3392, 'oracle/lift123h', 'lift123h', 'FB')] + \
    [(n, 'oracle/lift125h', 'lift125h', 'FC') for n in (3405, 3406, 3408)]
SFC_BLOCKS = [(n, 'oracle/lift122') for n in (2, 3, 4, 22, 23, 24, 41, 42, 43, 64)] + \
    [(49, 'oracle/lift122b')] + [(n, 'oracle/lift123h') for n in (30, 31, 32, 34, 36)]
# BCD conversions BTI, ITB, BTD, DTB (lift126; held-out lift127h); FC 3411
# of lift126 has an FC's ARRAY IN_OUT (liftgate128).
BCD = [(n, 'oracle/lift126', 'lift126', 'FC') for n in (3410, 3411, 3413)] + \
    [(n, 'oracle/lift126', 'lift126', 'FB') for n in (3412, 3414, 3415)]
BCD_DBS = [(3416, 'oracle/lift126', 'lift126')]
BCD_HELD = [(n, 'oracle/lift127h', 'lift127h', 'FC') for n in (3421, 3423)] + \
    [(3422, 'oracle/lift127h', 'lift127h', 'FB')]
BCD_HELD_DBS = [(3420, 'oracle/lift127h', 'lift127h')]

# ARRAY formals of FCs, IN_OUT STRUCTs and ARRAYs of FBs, reached through
# their pointers; calls passing ARRAYs and STRUCTs to them (lift128, lift130;
# held-out lift129h), and lift102's IN_OUT ARRAYs of FCs. lift130 repeats FC 3430 and FB 3433 of lift128; its
# FC 3452 and FC 3454 did not compile.
ARRAY_FORMAL = [(n, 'oracle/lift128', 'lift128', 'FC') for n in (3430, 3431, 3432, 3435)] + \
    [(n, 'oracle/lift102', 'lift102', 'FC') for n in range(3130, 3136)] + \
    [(3433, 'oracle/lift128', 'lift128', 'FB')] + \
    [(n, 'oracle/lift130', 'lift130', 'FC') for n in (3451, 3453, 3459)] + \
    [(n, 'oracle/lift130', 'lift130', 'FB') for n in (3455, 3456, 3457)]
ARRAY_FORMAL_DBS = [(3434, 'oracle/lift128', 'lift128'), (3450, 'oracle/lift130', 'lift130'),
                    (3458, 'oracle/lift130', 'lift130')]
ARRAY_FORMAL_HELD = [(n, 'oracle/lift129h', 'lift129h', 'FC') for n in (3441, 3442, 3444)] + \
    [(3443, 'oracle/lift129h', 'lift129h', 'FB')]
ARRAY_FORMAL_HELD_DBS = [(3440, 'oracle/lift129h', 'lift129h')]
# ANY formals, temporaries and calls (lift131, lift133, lift134, lift136;
# held-out lift135h): ANYs built to scalars, elements, ARRAYs and STRUCTs of
# DBs, the block and the caller's L, copied from ANY formals and
# temporaries, passed to FCs, SFC 20, multi-instances and instance DBs.
# FC 3461 and FB 3466 repeat in lift133 and lift134; lift131's FC 3465,
# lift135h's FC 3488 and lift136's FC 3496 did not compile.
ANY = [(n, 'oracle/lift131', 'lift131', 'FC') for n in (3461, 3462, 3463, 3464, 3467)] + \
    [(n, 'oracle/lift131', 'lift131', 'FB') for n in (3466, 3469)] + \
    [(n, 'oracle/lift133', 'lift133', 'FC') for n in (3471, 3472, 3473, 3476, 3477, 3479)] + \
    [(3480, 'oracle/lift133', 'lift133', 'FB')] + \
    [(n, 'oracle/lift134', 'lift134', 'FC') for n in (3482, 3483, 3485)] + \
    [(3484, 'oracle/lift134', 'lift134', 'FB')] + \
    [(n, 'oracle/lift136', 'lift136', 'FC') for n in (3487, 3495, 3497)]
ANY_REFUSED = [(n, 'oracle/lift133', 'lift133', 'FC') for n in (3474, 3475)]
ANY_DBS = [(3460, 'oracle/lift131', 'lift131'), (3470, 'oracle/lift133', 'lift133'),
           (3478, 'oracle/lift133', 'lift133'), (3481, 'oracle/lift134', 'lift134'),
           (3486, 'oracle/lift136', 'lift136')]
ANY_BLOCKS = [(20, 'oracle/lift131')]
ANY_HELD = [(n, 'oracle/lift135h', 'lift135h', 'FC') for n in (3487, 3491, 3493)] + \
    [(n, 'oracle/lift135h', 'lift135h', 'FB') for n in (3489, 3490, 3494)]
ANY_HELD_DBS = [(3486, 'oracle/lift135h', 'lift135h'), (3492, 'oracle/lift135h', 'lift135h')]
# STRUCTs in STRUCTs of L and the instance as ANY actuals (lift137;
# held-out lift138h), with their own FC 3461 and FC 3502; an outer STRUCT
# and its only member STRUCT are one actual (FB 3509).
ANY_NESTED = [(n, 'oracle/lift137', 'lift137', 'FC') for n in (3461, 3500, 3502)] + \
    [(n, 'oracle/lift137', 'lift137', 'FB') for n in (3503, 3504, 3509, 3513, 3514, 3515, 3516)]
ANY_NESTED_HELD = [(n, 'oracle/lift138h', 'lift138h', 'FC') for n in (3461, 3502, 3505)] + \
    [(n, 'oracle/lift138h', 'lift138h', 'FB') for n in (3506, 3507)]
# Scl_SetOKFlag and Scl_MonitorArrayLimits (lift139, lift140, lift141,
# lift141b): overflow, narrowing and shift checks, REAL_TO_INT, the copies
# of the flag to BR, OK read and written, bounds checks of subscripts.
# FC 3517 and FB 3520 repeat; FC 3519, FC 3521, FC 3524, FC 3528 and
# FC 3534 did not compile; FC 3529 (SQRT) is in MATH_EARLIER.
OK_FLAG = [(n, 'oracle/lift139', 'lift139', 'FC') for n in (3517, 3518, 3522, 3523)] + \
    [(3520, 'oracle/lift139', 'lift139', 'FB')] + \
    [(n, 'oracle/lift140', 'lift140', 'FC') for n in (3525, 3526, 3527, 3530)] + \
    [(n, 'oracle/lift141', 'lift141', 'FC') for n in (3531, 3535, 3537)] + \
    [(3538, 'oracle/lift141', 'lift141', 'FB')] + \
    [(n, 'oracle/lift141b', 'lift141b', 'FC') for n in (3532, 3533)]
OK_FLAG_DBS = [(3536, 'oracle/lift141', 'lift141')]
# Held-out (lift142h, lift142k): FB 3541 and FB 3544 did not compile, a
# variable named `limit` (lift142j, lift142k FB 3553); FB 3549 and FB 3551
# are them renamed, with lift142h's FC 3539. First run 4 of 6: FC 3540 and
# FB 3549 widen an INT in a sum, which needs no function.
OK_FLAG_HELD = [(n, 'oracle/lift142h', 'lift142h', 'FC') for n in (3539, 3540, 3542, 3543)] + \
    [(n, 'oracle/lift142k', 'lift142k', 'FB') for n in (3549, 3551)]
# ARRAYs OF BOOL of more dimensions, rows filling whole bytes, in DBs, FB
# statics and FC temporaries, with and without the options' checks (a
# chain stored to a bit inside a bounds check, FC 3561, 3563). FB 3568
# and FB 3570 did not compile: variables named `m`, `e`, `t`. lift151:
# such arrays as members of ARRAYs OF STRUCT (sol t898).
BOOL_ARRAYS = [(n, 'oracle/lift143', 'lift143', 'FC') for n in range(3560, 3566)] + \
    [(n, 'oracle/lift144', 'lift144', 'FC') for n in (3567, 3569)] + \
    [(3575, 'oracle/lift144b', 'lift144b', 'FC')] + \
    [(n, 'oracle/lift144b', 'lift144b', 'FB') for n in (3572, 3573, 3574)] + \
    [(3604, 'oracle/lift151', 'lift151', 'FC'), (3605, 'oracle/lift151', 'lift151', 'FB')]
BOOL_ARRAYS_DBS = [(n, 'oracle/lift143', 'lift143') for n in (3558, 3559)] + \
    [(3566, 'oracle/lift144', 'lift144')]
# Held-out (lift145): first run 5 of 5.
BOOL_ARRAYS_HELD = [(n, 'oracle/lift145', 'lift145', 'FC') for n in (3578, 3580, 3581)] + \
    [(n, 'oracle/lift145', 'lift145', 'FB') for n in (3577, 3579)]
BOOL_ARRAYS_HELD_DBS = [(3576, 'oracle/lift145', 'lift145')]
# lift70h's FBs declare an ARRAY[1..2, 1..8] OF BOOL each, refused until
# this family (liftgate153).
BOOL_ARRAYS_EARLIER = [(n, 'oracle/lift70h', 'lift70h', 'FB') for n in range(2681, 2687)] + \
    [(n, 'oracle/lift70h', 'lift70h', 'FC') for n in (2680, 2681)]
BOOL_ARRAYS_EARLIER_DBS = [(2680, 'oracle/lift70h', 'lift70h')]
# The REAL functions (lift146, lift148): SQRT, EXP, LN and the
# trigonometric ones as instructions, SQR as a product of a value computed
# once, EXPD and LOG with LN 10, `**`, with and without Scl_SetOKFlag.
# FB 3596 did first not compile (variables `e`, `m`).
MATH = [(n, 'oracle/lift146', 'lift146', 'FC') for n in range(3582, 3588)] + \
    [(3588, 'oracle/lift146', 'lift146', 'FB')] + \
    [(n, 'oracle/lift148', 'lift148', 'FC') for n in (3594, 3595)] + \
    [(3596, 'oracle/lift148', 'lift148', 'FB')]
# Held-out lift147h: 4 of 5 on the first run (FC 3592, SQR of a sum).
MATH_HELD = [(n, 'oracle/lift147h', 'lift147h', 'FC') for n in (3589, 3590, 3592, 3593)] + \
    [(3591, 'oracle/lift147h', 'lift147h', 'FB')]
MATH_EARLIER = [(3010, 'oracle/lift94', 'lift94', 'FC'), (3529, 'oracle/lift140', 'lift140', 'FC')]
MATH_EARLIER_DBS = [(2940, 'oracle/lift94', 'lift94')]
# ARRAYs OF STRUCT as formals: an FC's IN, OUT and IN_OUT and an FB's IN_OUT
# by a pointer to the actual, and as actuals: a temporary, an FB's IN or
# static, a DB member (lift152, lift154). An IN_OUT one passed on to
# another call does not compile (lift153h FC 3612, lift154 FC 3616,
# FB 3618).
STRUCT_ARRAY_FORMAL = [(n, 'oracle/lift152', 'lift152', 'FC') for n in (3606, 3607, 3609)] + \
    [(3608, 'oracle/lift152', 'lift152', 'FB')] + \
    [(3617, 'oracle/lift154', 'lift154', 'FC'), (3619, 'oracle/lift154', 'lift154', 'FB')]
# Held-out lift153h: 3 of 4 on the first run (FC 3615, a DB member passed).
STRUCT_ARRAY_FORMAL_HELD = [(n, 'oracle/lift153h', 'lift153h', 'FC') for n in (3610, 3611, 3615)] + \
    [(3613, 'oracle/lift153h', 'lift153h', 'FB')]
STRUCT_ARRAY_FORMAL_HELD_DBS = [(3614, 'oracle/lift153h', 'lift153h')]
# Multi-dimensional ARRAY OF STRUCT declarations and computed element/member
# access, including a whole STRUCT element passed by IN_OUT (lift354/355).
MULTIDIM_STRUCT = [(n, 'oracle/lift354', 'lift354', 'FC') for n in (7220, 7223, 7224)] + \
    [(n, 'oracle/lift355', 'lift355', 'FC') for n in (7301, 7302, 7303)] + \
    [(n, 'oracle/lift355', 'lift355', 'FB') for n in (7304, 7305)]
MULTIDIM_STRUCT += [(n, 'oracle/lift357', 'lift357', 'FC') for n in (7306, 7307)] + \
    [(n, 'oracle/lift351', 'lift351', 'FB') for n in (6900, 6902, 6904, 6906)] + [(6910, 'oracle/lift351', 'lift351', 'FC')]
MULTIDIM_STRUCT_DBS = [(7300, 'oracle/lift355', 'lift355')]
# SFB multi-instances (lift155); held-out lift156h, 5 of 5 on the first run,
# two of them in lift156h2: `t1`, `t2` (timer addresses) and `en` do not compile.
SFB = [(n, 'oracle/lift155', 'lift155', 'FB') for n in (3620, 3621, 3622)]
SFB_HELD = [(n, 'oracle/lift156h', 'lift156h', 'FB') for n in (3624, 3626, 3627)] + \
    [(n, 'oracle/lift156h2', 'lift156h2', 'FB') for n in (3623, 3625)]
SFB_BLOCKS = [(n, 'oracle/lift156h') for n in range(6)]
# DATE_AND_TIME (lift157, lift158b, lift159): copies as two double words,
# literals, initial values, FC formals and FB IN_OUTs through pointers, a
# multi-instance's input, a DB member, a STRUCT member, actuals to SFC 1
# and to the IEC FCs 6 and 8. Held-out lift160h, 4 of 4 on the first run
# (liftgate167). An FC's DATE_AND_TIME formal passed on does not compile
# (lift159 FC 3639, lift157 FC 3629); `tod` and `d` are reserved.
DATE_AND_TIME = [(n, 'oracle/lift157', 'lift157', 'FC') for n in (3628, 3631)] + \
    [(3630, 'oracle/lift157', 'lift157', 'FB')] + \
    [(n, 'oracle/lift158b', 'lift158b', 'FB') for n in (3634, 3635)] + \
    [(3636, 'oracle/lift159', 'lift159', 'FC')] + \
    [(n, 'oracle/lift159', 'lift159', 'FB') for n in (3638, 3637, 3640, 3642)]
DATE_AND_TIME_DBS = [(3641, 'oracle/lift159', 'lift159')]
DATE_AND_TIME_HELD = [(3643, 'oracle/lift160h', 'lift160h', 'FC')] + \
    [(n, 'oracle/lift160h', 'lift160h', 'FB') for n in (3644, 3646)] + \
    [(3647, 'oracle/lift160h', 'lift160h', 'FC')]
DATE_AND_TIME_HELD_DBS = [(3645, 'oracle/lift160h', 'lift160h')]
DATE_AND_TIME_BLOCKS = [(1, 'oracle/lift157')]
# BOOL = and <> of two elements at computed addresses: the second's pointer
# spilled from AR1 while the first's comes back (`O; TAR1 LD 6; LAR1 LD 2`),
# in FBs, FCs and two DBs (lift161); held-out lift162h 2 of 2 on the first
# run (liftgate168).
AR1_SPILL = [(3650, 'oracle/lift161', 'lift161', 'FB')] + \
    [(n, 'oracle/lift161', 'lift161', 'FC') for n in (3651, 3652)]
AR1_SPILL_DBS = [(n, 'oracle/lift161', 'lift161') for n in (3648, 3649)]
AR1_SPILL_HELD = [(3654, 'oracle/lift162h', 'lift162h', 'FB'), (3655, 'oracle/lift162h', 'lift162h', 'FC')]
AR1_SPILL_HELD_DBS = [(3653, 'oracle/lift162h', 'lift162h')]
CASE_BYTE = [(n, 'oracle/lift163', 'lift163', 'FC') for n in (3656, 3657, 3658)]
CASE_BYTE_HELD = [(3660, 'oracle/lift164h', 'lift164h', 'FB')] + \
    [(n, 'oracle/lift164h', 'lift164h', 'FC') for n in (3662, 3663, 3664)]
CASE_BYTE_HELD_DBS = [(3661, 'oracle/lift164h', 'lift164h')]
CASE_IN_ELSIF = [(n, 'oracle/lift167', 'lift167', 'FC') for n in (3673, 3674, 3675)] + \
    [(3676, 'oracle/lift167', 'lift167', 'FB')]
CASE_IN_ELSIF_HELD = [(n, 'oracle/lift168h', 'lift168h', 'FC') for n in (3677, 3678)] + \
    [(3680, 'oracle/lift168h', 'lift168h', 'FB'), (3681, 'oracle/lift169h', 'lift169h', 'FC')]
RELAY_IN_THEN = [(n, 'oracle/lift170', 'lift170', 'FB') for n in (3682, 3683)] + \
    [(3684, 'oracle/lift170', 'lift170', 'FC')]
RELAY_IN_THEN_HELD = [(n, 'oracle/lift171h', 'lift171h', 'FC') for n in (3685, 3687)] + \
    [(n, 'oracle/lift171h', 'lift171h', 'FB') for n in (3686, 3688)]
CASE_EMPTY_LAST = [(3689, 'oracle/lift172', 'lift172', 'FB')] + \
    [(n, 'oracle/lift172', 'lift172', 'FC') for n in (3690, 3691, 3692)]
CASE_EMPTY_LAST_HELD = [(n, 'oracle/lift173h', 'lift173h', 'FC') for n in (3693, 3694, 3696)] + \
    [(3695, 'oracle/lift173h', 'lift173h', 'FB')]
NESTED_ENDS = [(n, 'oracle/lift175', 'lift175', 'FC') for n in (3702, 3703, 3704, 3705)]
# Whole copies: a STRUCT, an ARRAY OF STRUCT element and a DATE_AND_TIME
# moved as DWORDs and a WORD tail, by name or through AR1 (lift174, lift176,
# lift178; held-out lift177h, lift179h, lift182h). FB 3710 (2-D ARRAY OF
# STRUCT) is not laid out yet; FB 3723 did not compile.
WHOLE_COPY = [(n, 'oracle/lift174', 'lift174', 'FC') for n in (3698, 3699, 3700)] + \
    [(3701, 'oracle/lift174', 'lift174', 'FB')] + \
    [(n, 'oracle/lift176', 'lift176', 'FC') for n in (3707, 3708, 3709)] + \
    [(n, 'oracle/lift178', 'lift178', 'FC') for n in (3717, 3719, 3720)] + \
    [(3718, 'oracle/lift178', 'lift178', 'FB')]
WHOLE_COPY_DBS = [(3697, 'oracle/lift174', 'lift174'), (3706, 'oracle/lift176', 'lift176'),
                  (3716, 'oracle/lift178', 'lift178')]
WHOLE_COPY_HELD = [(n, 'oracle/lift177h', 'lift177h', 'FC') for n in (3712, 3714)] + \
    [(n, 'oracle/lift177h', 'lift177h', 'FB') for n in (3713, 3715)] + \
    [(n, 'oracle/lift179h', 'lift179h', 'FC') for n in (3722, 3724)] + \
    [(3728, 'oracle/lift182h', 'lift182h', 'FB')]
WHOLE_COPY_HELD_DBS = [(3711, 'oracle/lift177h', 'lift177h'), (3721, 'oracle/lift179h', 'lift179h')]
ANY_DATE_AND_TIME = [(n, 'oracle/lift165', 'lift165', 'FC') for n in (3666, 3667)] + \
    [(3668, 'oracle/lift165', 'lift165', 'FB')]
ANY_DATE_AND_TIME_DBS = [(3665, 'oracle/lift165', 'lift165')]
ANY_DATE_AND_TIME_HELD = [(n, 'oracle/lift166h', 'lift166h', 'FC') for n in (3670, 3671)] + \
    [(3672, 'oracle/lift166h', 'lift166h', 'FB')]
ANY_DATE_AND_TIME_HELD_DBS = [(3669, 'oracle/lift166h', 'lift166h')]
# STRINGs held by value: declarations, initial values, constant assignments
# and copies by SFC 20 (lift189, lift191-lift193; FB 3601 of lift150, an
# earlier probe, lifts since); held-out lift194h (4 of 4 on the first run).
TEXT = [(3750, 'oracle/lift189', 'lift189', 'FB'), (3756, 'oracle/lift191', 'lift191', 'FC'),
        (3760, 'oracle/lift192', 'lift192', 'FB'), (3761, 'oracle/lift192', 'lift192', 'FC'),
        (3762, 'oracle/lift193', 'lift193', 'FB'), (3601, 'oracle/lift150', 'lift150', 'FB')]
TEXT_DBS = [(3755, 'oracle/lift191', 'lift191')]
TEXT_HELD = [(n, 'oracle/lift194h', 'lift194h', 'FC') for n in (3763, 3765)] + \
    [(n, 'oracle/lift194h', 'lift194h', 'FB') for n in (3764, 3767)]
TEXT_HELD_DBS = [(3766, 'oracle/lift194h', 'lift194h')]
TEXT_LOOP = [(n, 'oracle/lift189', 'lift189', 'FC') for n in (3751, 3752)] + \
    [(3759, 'oracle/lift191', 'lift191', 'FB'), (3600, 'oracle/lift150', 'lift150', 'FC')] + \
    [(n, 'oracle/lift196', 'lift196', k) for n, k in ((3775, 'FC'), (3776, 'FB'), (3777, 'FC'), (3778, 'FB'))]
TEXT_LOOP_DBS = [(3774, 'oracle/lift196', 'lift196')]
TEXT_LOOP_HELD = [(n, 'oracle/lift195h', 'lift195h', k)
                  for n, k in ((3768, 'FC'), (3769, 'FB'), (3770, 'FC'), (3771, 'FB'), (3772, 'FC'))] + \
    [(n, 'oracle/lift197h', 'lift197h', k) for n, k in ((3780, 'FB'), (3781, 'FC'), (3782, 'FB'))]
TEXT_LOOP_HELD_DBS = [(3773, 'oracle/lift195h', 'lift195h'), (3779, 'oracle/lift197h', 'lift197h')]
# STRING comparisons, calls of the IEC FCs 10 (=), 29 (<>), 24 (<), 15 (>),
# 19 (<=) and 13 (>=), and STRING actuals of FC calls, a constant built in
# scratch (lift189, lift191, lift198-lift200, lift205; held-out lift201h,
# lift204h). The IEC FCs are interfaces written in families.rs.
TEXT_CALL_205 = (3800, 3801, 3802, 3803)
TEXT_CALL_CALLEES = [(3751, 'oracle/lift191', 'lift191', 'FC'), (3794, 'oracle/lift205', 'lift205', 'FC')]
TEXT_CALL = [(3753, 'oracle/lift189', 'lift189', 'FB'), (3758, 'oracle/lift191', 'lift191', 'FB')] + \
    [(n, 'oracle/lift198', 'lift198', 'FB') for n in (3783, 3784)] + \
    [(3786, 'oracle/lift199', 'lift199', 'FC'), (3787, 'oracle/lift199', 'lift199', 'FB'),
     (3792, 'oracle/lift200', 'lift200', 'FC')] + \
    [(n, 'oracle/lift205', 'lift205', 'FC') for n in TEXT_CALL_205]
TEXT_CALL_DBS = [(3788, 'oracle/lift199', 'lift199')]
TEXT_CALL_HELD = [(3794, 'oracle/lift201h', 'lift201h', 'FC'), (3795, 'oracle/lift201h', 'lift201h', 'FB'),
                  (3796, 'oracle/lift204h', 'lift204h', 'FC')]
TEXT_CALL_HELD_DBS = [(3793, 'oracle/lift201h', 'lift201h')]
# STRING results: of the IEC FCs 2 (CONCAT), 11 (FIND), 20 (LEFT), 21 (LEN)
# and 26 (MID), into the variable assigned or an anonymous STRING[254] in
# scratch that a call or a copy reads, and of FCs of ours (lift206-lift209;
# held-out lift210h, lift211h). The IEC FCs are interfaces in families.rs.
TEXT_FUNCTION = [(n, 'oracle/lift206', 'lift206', k)
                 for n, k in ((3804, 'FB'), (3805, 'FB'), (3806, 'FB'), (3807, 'FB'), (3808, 'FC'),
                              (3809, 'FB'), (3810, 'FB'))] + \
    [(n, 'oracle/lift207', 'lift207', 'FC') for n in (3811, 3812, 3814, 3816)] + \
    [(n, 'oracle/lift209', 'lift209', 'FC') for n in (3813, 3815)] + \
    [(n, 'oracle/lift208', 'lift208', k)
     for n, k in ((3817, 'FC'), (3818, 'FB'), (3820, 'FB'), (3821, 'FB'), (3822, 'FB'))]
TEXT_FUNCTION_DBS = [(3819, 'oracle/lift208', 'lift208')]
TEXT_FUNCTION_HELD = [(n, 'oracle/lift210h', 'lift210h', k)
                      for n, k in ((3824, 'FC'), (3825, 'FB'), (3826, 'FB'), (3827, 'FC'), (3828, 'FB'))] + \
    [(n, 'oracle/lift211h', 'lift211h', 'FB') for n in (3831, 3833, 3834)] + \
    [(3836, 'oracle/lift212h', 'lift212h', 'FC')]
TEXT_FUNCTION_HELD_DBS = [(3829, 'oracle/lift210h', 'lift210h'), (3830, 'oracle/lift211h', 'lift211h')]
# ANYs to elements by variable subscripts, their area pointers computed
# (lift213; held-out lift214h), with their own FC 3838 and FC 3843.
ANY_INDEXED = [(n, 'oracle/lift213', 'lift213', 'FC') for n in (3838, 3839, 3840)] + \
    [(3841, 'oracle/lift213', 'lift213', 'FB')]
ANY_INDEXED_DBS = [(3837, 'oracle/lift213', 'lift213')]
ANY_INDEXED_HELD = [(n, 'oracle/lift214h', 'lift214h', 'FC') for n in (3843, 3844, 3845)] + \
    [(3846, 'oracle/lift214h', 'lift214h', 'FB')]
ANY_INDEXED_HELD_DBS = [(3842, 'oracle/lift214h', 'lift214h')]
# ANYs to whole STRUCT elements by constant subscripts and to nested
# STRUCTs in DBs (lift215; held-out lift216h).
ANY_STRUCT_ITEM = [(n, 'oracle/lift215', 'lift215', 'FC') for n in (3848, 3849)]
ANY_STRUCT_ITEM_DBS = [(3847, 'oracle/lift215', 'lift215')]
ANY_STRUCT_ITEM_HELD = [(n, 'oracle/lift216h', 'lift216h', 'FC') for n in (3851, 3852)] + \
    [(3853, 'oracle/lift216h', 'lift216h', 'FB')]
ANY_STRUCT_ITEM_HELD_DBS = [(3850, 'oracle/lift216h', 'lift216h')]
# Scl_CreateDebugInfo: the option shows by how the code scales a subscript
# (lift221 against its optimized pairs; held-out lift219 FC 3865 and
# lift220 FC 3871, written before the lifter knew the option).
DEBUG_INFO = [(n, 'oracle/lift221', 'lift221', 'FC') for n in (3859, 3866, 3874, 3875)] + \
    [(n, 'oracle/lift221', 'lift221', 'FB') for n in (3873, 3876, 3877)]
DEBUG_INFO_DBS = [(3858, 'oracle/lift221', 'lift221')]
DEBUG_INFO_HELD = [(3865, 'oracle/lift219', 'lift219', 'FC'), (3871, 'oracle/lift220', 'lift220', 'FC')]
# Scl_CreateDebugInfo in calls passing ANYs: constant subscripts written
# `c + 0`, the load of an element or a call's actual the option adds, the
# load of an ANY's actual before its header, ANYs to nested STRUCTs and to a
# single-element ARRAY (lift223, lift226, lift227); held out lift228h, which
# also tells a WHILE against a variable from a FOR.
DEBUG_ANY = [(3884, 'oracle/lift223', 'lift223', 'FC')] + \
    [(n, 'oracle/lift223', 'lift223', 'FC') for n in (3885, 3886)] + \
    [(n, 'oracle/lift226', 'lift226', 'FC') for n in (3895, 3896, 3897, 3898)] + \
    [(n, 'oracle/lift227', 'lift227', 'FC') for n in (3899, 3900)]
DEBUG_ANY_DBS = [(n, 'oracle/lift223', 'lift223') for n in (3882, 3883)] + \
    [(n, 'oracle/lift226', 'lift226') for n in (3891, 3894)]
DEBUG_ANY_HELD = [(n, 'oracle/lift228h', 'lift228h', 'FC') for n in (3902, 3903)] + \
    [(3904, 'oracle/lift228h', 'lift228h', 'FB')]
DEBUG_ANY_HELD_DBS = [(3901, 'oracle/lift228h', 'lift228h')]
# ANYs to an FC's own elementary formals, outputs and IN_OUTs, which the
# compiler passes by their pointers, with Scl_CreateDebugInfo and without
# (lift229); held out lift229h.
ANY_FORMAL = [(n, 'oracle/lift229', 'lift229', 'FC') for n in (3906, 3907, 3908)]
ANY_FORMAL_HELD = [(n, 'oracle/lift229h', 'lift229h', 'FC') for n in (3909, 3910)]
# AT views over an ANY temporary, read, written and passed on (lift230);
# held out lift230h, FC 3914 with Scl_CreateDebugInfo.
ANY_VIEW = [(n, 'oracle/lift230', 'lift230', 'FC') for n in (3911, 3912)]
ANY_VIEW_HELD = [(n, 'oracle/lift230h', 'lift230h', 'FC') for n in (3913, 3914)]
# ANYs to whole ARRAYs OF STRUCT: 1-D, 2-D, nested STRUCT, temp, FB static
# (held out lift231h, FC 3917 with Scl_CreateDebugInfo).
ANY_AOS_HELD = [(3916, 'oracle/lift231h', 'lift231h', 'FC'), (3917, 'oracle/lift231h', 'lift231h', 'FC'),
                (3918, 'oracle/lift231h', 'lift231h', 'FB')]
ANY_AOS_HELD_DBS = [(3915, 'oracle/lift231h', 'lift231h')]
# STRUCT formals passed elements of ARRAYs OF STRUCT by a pointer staged at
# run time (lift232; held out lift232h, FB 3927 fixed after its first run).
STRUCT_ELEMENT = [(n, 'oracle/lift232', 'lift232', 'FC') for n in (3920, 3921, 3922)]
STRUCT_ELEMENT_DBS = [(3919, 'oracle/lift232', 'lift232')]
STRUCT_ELEMENT_HELD = [(3924, 'oracle/lift232h', 'lift232h', 'FC'), (3925, 'oracle/lift232h', 'lift232h', 'FC'),
                       (3926, 'oracle/lift232h', 'lift232h', 'FC'), (3927, 'oracle/lift232h', 'lift232h', 'FB')]
STRUCT_ELEMENT_HELD_DBS = [(3923, 'oracle/lift232h', 'lift232h')]
# Nested: an element of an ARRAY OF STRUCT inside one, a STRUCT at the start
# of its enclosing STRUCT (held out lift233h, FC 3931 and FC 3932 fixed after
# the first run).
STRUCT_NESTED_HELD = [(n, 'oracle/lift233h', 'lift233h', 'FC') for n in (3929, 3930, 3931, 3932)]
STRUCT_NESTED_HELD_DBS = [(3928, 'oracle/lift233h', 'lift233h')]
# In an FB's loop: an element of its own ARRAY OF STRUCT written through a
# pointer staged at run time, with an ANY view and whole-array ANYs (held out
# lift234h, FB 3934 and FB 3935 fixed after the first run).
STRUCT_LOOP_HELD = [(3461, 'oracle/lift234h', 'lift234h', 'FC'), (3924, 'oracle/lift234h', 'lift234h', 'FC'),
                    (3934, 'oracle/lift234h', 'lift234h', 'FB'), (3935, 'oracle/lift234h', 'lift234h', 'FB')]
STRUCT_LOOP_HELD_DBS = [(3933, 'oracle/lift234h', 'lift234h')]
# Scl_CreateDebugInfo reads a call's outputs right after it, `L #sz; A #pr`
# (lift235; FC 3938 with the option).
DEBUG_READS = [(n, 'oracle/lift235', 'lift235', 'FC') for n in (3936, 3937, 3938)]
# Held out: in an FB after LAR2, and a CASE over a call's result (lift235h,
# FB 3940 and FB 3941 fixed after the first run).
DEBUG_READS_HELD = [(3939, 'oracle/lift235h', 'lift235h', 'FC'), (3940, 'oracle/lift235h', 'lift235h', 'FB'),
                    (3941, 'oracle/lift235h', 'lift235h', 'FB')]
# A DB's ARRAY OF STRUCT with ARRAY members read by a variable subscript
# (lift236, the pattern of a corpus FB) and whole elements copied by one
# (lift237); both lifted on the first run.
DB_STRUCTS = [(3943, 'oracle/lift236', 'lift236', 'FB'), (3944, 'oracle/lift236', 'lift236', 'FB'),
              (3946, 'oracle/lift237', 'lift237', 'FC'), (3947, 'oracle/lift237', 'lift237', 'FC')]
# Held out: an FB with REPEAT, a CASE with lists, ranges and ELSIF, DINT
# MOD (lift238h, both options of debug; lifted on the first run).
MIXED_FB_HELD = [(n, 'oracle/lift238h', 'lift238h', 'FB') for n in (3948, 3949)]
# Held out: LEFT, CONCAT and LEN over an FB's static STRINGs (lift240h;
# FB 3956 lost its debug pragma on the first run). An FC passing its
# STRING parameter to them is silently rejected (lift239, lift239h).
STRING_FUNCS_HELD = [(n, 'oracle/lift240h', 'lift240h', 'FB') for n in (3955, 3956)]
# The library callees keep no source in the run: lib_FC*.scl in lift240h
# hold their interfaces for the table only.
STRING_FUNCS_CALLEES = [(n, 'oracle/lift240h', 'lift240h', 'FC') for n in (2, 20, 21)]
# Held out: a TON instance, WORD masks and SHL, SQRT, SIN, EXP and a WHILE
# with EXIT (lift241h; lifted on the first run, the WHILE with a constant
# bound as FOR, which compiles the same).
TIMER_FB_HELD = [(n, 'oracle/lift241h', 'lift241h', 'FB') for n in (3957, 3958)]
# Held out: two instances of an own FB and a CTU, outputs of instances
# read, ROUND and TRUNC into an IN_OUT STRUCT (lift242h; first run).
MULTI_FB_HELD = [(n, 'oracle/lift242h', 'lift242h', 'FB') for n in (3959, 3960, 3961)]
# WORD_TO_BLOCK_DB(dbn).DW[pos] with the OK flag: `T LW 4; A L 2.1; SAVE`
# (lift243, the pattern of a corpus FC; LogicChain on the first run).
OK_BLOCK_DB = [(n, 'oracle/lift243', 'lift243', 'FC') for n in (3963, 3964)]
OK_BLOCK_DB_DBS = [(3962, 'oracle/lift243', 'lift243')]
# A bit memory address passed straight to an FC's IN_OUT, `act := M100.0`
# is `P#M 100.0` (lift244, the pattern of a corpus FC; CallParameter on
# the first run).
MEMORY_ACTUAL = [(n, 'oracle/lift244', 'lift244', 'FC') for n in (3965, 3966, 3967)]
# An FC's call of an instance DB with no access to DBs after it opens the
# DB in DI, `LAR2 P#DBX 0.0; OPN DI 3971; UC FB 3970` (lift245, the
# pattern of a corpus FC; Ar2Save on the first run).
FC_INSTANCE_DI = [(n, 'oracle/lift245', 'lift245', 'FC') for n in (3972, 3973)]
FC_INSTANCE_DI_FBS = [(n, 'oracle/lift245', 'lift245', 'FB') for n in (3968, 3970)]
FC_INSTANCE_DI_DBS = [(n, 'oracle/lift245', 'lift245') for n in (3969, 3971)]
# The same with DI opened before the inputs are written, `OPN DI 3975; =
# DIX 0.0; ..; LAR2 P#DBX 0.0; UC FB 3974` (lift246, the pattern of a
# corpus FC; Ar2Save on the first run).
FC_INSTANCE_EARLY = [(n, 'oracle/lift246', 'lift246', 'FC') for n in (3976, 3977)]
FC_INSTANCE_EARLY_FBS = [(3974, 'oracle/lift246', 'lift246', 'FB')]
FC_INSTANCE_EARLY_DBS = [(3975, 'oracle/lift246', 'lift246')]
# A DWORD result narrowed to WORD and widened back, `AD DW#16#FFFF` after
# a call (lift248, the pattern of a corpus FC; Mixed on the first run).
DWORD_MASK = [(n, 'oracle/lift248', 'lift248', 'FC') for n in (3981, 3982, 3983, 3984, 3985)]
# DWORD views over BOOL arrays in the temporaries, indexed with the
# bound the code subtracts or by constants (lift250-252, the pattern of a
# corpus FB; UndeclaredLocal on the first run).
WIDER_VIEW = ([(n, 'oracle/lift250', 'lift250', 'FB') for n in (3988, 3989)]
              + [(n, 'oracle/lift251', 'lift251', 'FB') for n in (3990, 3991, 3992, 3993)]
              + [(n, 'oracle/lift252', 'lift252', 'FB') for n in (3994, 3995)])
# S5 timers: S_ODT, S_OFFDT, S_PULSE, S_PEXT, S_ODTS with and without
# BI and Q (lift249, lift253; Instruction on the first run).
S5_TIMERS = ([(n, 'oracle/lift249', 'lift249', 'FB') for n in (3986, 3987)]
             + [(n, 'oracle/lift253', 'lift253', 'FB') for n in (3997, 3998, 3999)])
# An FC's ANY formal copied into an ANY temporary (lift256) and an AT view of
# bytes over an ANY temporary (lift257 FC4003, refused before).
ANY_BYTE_VIEW = [(4002, 'oracle/lift256', 'lift256', 'FC'), (4003, 'oracle/lift257', 'lift257', 'FC')]
ABSOLUTE_ALIAS = [(4011, 'oracle/lift259', 'lift259', 'FC')] + [(n, 'oracle/lift261', 'lift261', 'FC') for n in range(4020, 4024)]
# DWORD views over BYTE/BOOL arrays (lift262) and padded STRUCT views at a
# byte offset inside them, TEMP and STAT (lift265, lift267, lift269, lift270).
WIDER_BYTE = ([(n, 'oracle/lift262', 'lift262', 'FC') for n in (4030, 4031)]
              + [(4035, 'oracle/lift265', 'lift265', 'FC'), (4038, 'oracle/lift267', 'lift266', 'FC'),
                 (4041, 'oracle/lift269', 'lift269', 'FB')]
              + [(n, 'oracle/lift270', 'lift270', 'FC') for n in range(4042, 4046)])
# Absolute I/Q/M actuals passed through ANY IN_OUT formals: an IW next to an
# instance ANY (lift290) and each area × BOOL/BYTE/WORD/DWORD (lift400).
ABSOLUTE_ANY_CALLEES = [(4099, 'oracle/lift290', 'lift290', 'FC'), (4190, 'oracle/lift400', 'lift400', 'FC')]
ABSOLUTE_ANY_CALLERS = ([(4101, 'oracle/lift290', 'lift290', 'FB')]
                        + [(n, 'oracle/lift400', 'lift400', 'FB') for n in range(4191, 4203)])
# POINTER formals (IN, IN_OUT) and their actuals: array elements and DB
# members (lift329, lift330, lift332); absolute DB addresses as POINTER
# (lift334) and as ANY actuals (lift333). Each run has its own DB5500.
POINTER_FORMAL_FCS = ([(n, 'oracle/lift329', 'lift329', 'FC') for n in (5901, 5951)]
                      + [(n, 'oracle/lift330', 'lift330', 'FC') for n in (5907, 5911)]
                      + [(n, 'oracle/lift332', 'lift332', 'FC') for n in (6004, 6005, 6006, 6007, 6054, 6055, 6056, 6057)])
POINTER_FORMAL_DBS = [(5500, 'oracle/lift332', 'lift332')]
POINTER_CALLER_FCS = ([(n, 'oracle/lift320', 'lift320', 'FC') for n in
                       (5406, 5407, 5418, 5419, 5422, 5423, 5430, 5431)]
                      + [(n, 'oracle/lift335', 'lift335', 'FC') for n in
                         (6300, 6310, 6311, 6312, 6314, 6315, 6316, 6317)])
POINTER_CALLER_DBS = [(5500, 'oracle/lift335', 'lift335')]
POINTER_CALLER_DB_FCS = [(6313, 'oracle/lift335', 'lift335', 'FC')]
POINTER_CALLER_FBS = ([(n, 'oracle/lift325', 'lift325', 'FB') for n in (5601, 5607)]
                      + [(5961, 'oracle/lift330', 'lift330', 'FB')]
                      + [(n, 'oracle/lift336', 'lift336', 'FB') for n in range(6401, 6406)])
POINTER_CALLER_FBS_FCS = ([(n, 'oracle/lift325', 'lift325', 'FC') for n in (5701, 5707)]
                          + [(5911, 'oracle/lift330', 'lift330', 'FC')]
                          + [(6400, 'oracle/lift336', 'lift336', 'FC')])
POINTER_PLACE_FCS = ([(n, 'oracle/lift325', 'lift325', 'FC') for n in (5701, 5707)]
                     + [(n, 'oracle/lift340', 'lift340', 'FC') for n in (8400, 8401)]
                     + [(n, 'oracle/lift342', 'lift342', 'FC') for n in (7800, 7801, 7810)])
POINTER_PLACE_FBS = ([(n, 'oracle/lift325', 'lift325', 'FB') for n in (5601, 5607)]
                     + [(5961, 'oracle/lift330', 'lift330', 'FB'),
                        (8402, 'oracle/lift340', 'lift340', 'FB')]
                     + [(7808, 'oracle/lift342', 'lift342', 'FB')])
POINTER_DB_ABSOLUTE_FCS = [(n, 'oracle/lift334', 'lift334', 'FC') for n in (6200, 6201, 6202, 6203, 6250, 6251, 6252, 6253)]
POINTER_DB_ABSOLUTE_DBS = [(5500, 'oracle/lift334', 'lift334')]
ANY_DB_ABSOLUTE_FCS = [(n, 'oracle/lift333', 'lift333', 'FC') for n in (6100, 6101, 6102, 6103, 6150, 6151, 6152, 6153)]
ANY_DB_ABSOLUTE_DBS = [(5500, 'oracle/lift333', 'lift333')]
ROUND2_FCS = [(4084, 'oracle/lift279', 'lift279', 'FC'), (4087, 'oracle/lift279', 'lift279', 'FC')]
ROUND2_FBS = ([(n, 'oracle/lift271', 'lift271', 'FB') for n in (4050, 4051, 4052, 4054)]
              + [(n, 'oracle/lift272', 'lift272', 'FB') for n in (4056, 4057)]
              + [(n, 'oracle/lift273', 'lift273', 'FB') for n in (4059, 4060)]
              + [(n, 'oracle/lift274', 'lift274', 'FB') for n in range(4062, 4068)]
              + [(n, 'oracle/lift275', 'lift275', 'FB') for n in range(4068, 4075)]
              + [(n, 'oracle/lift276', 'lift276', 'FB') for n in (4075, 4076)]
              + [(n, 'oracle/lift277', 'lift277', 'FB') for n in (4078, 4079)]
              + [(n, 'oracle/lift278', 'lift278', 'FB') for n in range(4080, 4084)]
              + [(n, 'oracle/lift279', 'lift279', 'FB') for n in (4085, 4086)]
              + [(4088, 'oracle/lift280', 'lift280', 'FB')])
ROUND2_DBS = [(4058, 'oracle/lift273', 'lift273'), (4077, 'oracle/lift277', 'lift277')]
DB_STRUCTS_DBS = [(3942, 'oracle/lift236', 'lift236'), (3945, 'oracle/lift237', 'lift237')]
FAMILIES = [
    ('fc_slice', 'FCs of the first slice: straight-line INT code, the probes of the first recompilations and their held-out set.',
     [('SLICE', SLICE, False), ('RECOMPILED', RECOMPILED, False), ('HELD_OUT', HELD, False)]),
    ('fc_bool', 'FCs with BOOL logic.', [('BOOL', BOOL, True), ('BOOL_HELD_OUT', BOOL_HELD, True)]),
    ('fc_num', 'FCs with INT, DINT and REAL arithmetic and comparisons.', [('NUM', NUM, True), ('NUM_HELD_OUT', NUM_HELD, True)]),
    ('fc_loop', 'FCs with FOR, WHILE and REPEAT loops.',
     [('LOOP', LOOP, True), ('LOOP_DBS', LOOP_DBS, 'db'), ('LOOP_HELD_OUT', LOOP_HELD, True)]),
    ('fc_case', 'FCs with CASE.', [('CASE', CASE, True), ('CASE_HELD_OUT', CASE_HELD, True)]),
    ('fc_call', 'FCs calling FCs.', [('CALL', CALL, True), ('CALL_HELD_OUT', CALL_HELD, True)]),
    ('fc_array', 'FCs with ARRAY variables.',
     [('ARRAY', ARRAY, True), ('ARRAY_REFUSED', ARRAY_REFUSED, False), ('ARRAY_HELD_OUT', ARRAY_HELD, True)]),
    ('fc_narrow', 'FCs comparing a DINT as an INT (DINT_TO_INT without an instruction).',
     [('NARROW', NARROW, True), ('NARROW_HELD_OUT', NARROW_HELD, True)]),
    ('fb', 'Function blocks and the FCs they call.',
     [('FB', FB, True), ('FB_CALLEES', FB_CALLEES, True), ('FB_HELD_OUT', FB_HELD, True), ('FB_HELD_OUT_CALLEES', FB_HELD_CALLEES, True)]),
    ('fb_init', 'Function blocks with initial values.', [('INIT', INIT, True), ('INIT_HELD_OUT', INIT_HELD, True)]),
    ('fb_multi', 'Function blocks calling multi-instances, and the FBs they instantiate.',
     [('MULTI', MULTI, True), ('MULTI_CALLEES', MULTI_CALLEES, True), ('MULTI_HELD_OUT', MULTI_HELD, True),
      ('MULTI_HELD_OUT_CALLEES', MULTI_HELD_CALLEES, True)]),
    ('fb_global', 'Blocks calling FBs with instance DBs, the FBs and the DBs.',
     [('GLOBAL', GLOBAL, True), ('GLOBAL_CALLEES', GLOBAL_CALLEES, True), ('GLOBAL_DBS', GLOBAL_DBS, 'db')]),
    ('data', 'Blocks reading and writing global data DBs, and the DBs.',
     [('DATA', DATA, True), ('DATA_HELD_OUT', DATA_HELD, True), ('DATA_CALLS', DATA_CALLS, True),
      ('DATA_CALLEES', DATA_CALLEES, True), ('DATA_DBS', DATA_DBS, 'db')]),
    ('data_aggregate', 'Blocks reaching members of STRUCTs and ARRAY elements in global data DBs, and the DBs.',
     [('AGGREGATE', AGGREGATE, True), ('AGGREGATE_HELD_OUT', AGGREGATE_HELD, True),
      ('AGGREGATE_HELD_OUT_CALLEES', AGGREGATE_HELD_CALLEES, True), ('AGGREGATE_DBS', AGGREGATE_DBS, 'db')]),
    ('bits', 'Blocks with BYTE, WORD and DWORD: literals, word logic, NOT, comparisons, conversions, '
     'shifts and rotations.',
     [('BITS', BITS, True), ('BITS_FB', BITS_FB, True), ('SHIFT', SHIFT, True),
      ('SHIFT_HELD_OUT', SHIFT_HELD, True), ('SPILL', SPILL, True),
      ('SHIFT_COUNT', SHIFT_COUNT, True), ('SHIFT_COUNT_HELD_OUT', SHIFT_COUNT_HELD, True)]),
    ('fb_struct', 'Function blocks with STRUCTs and ARRAYs OF STRUCT held by value, their members '
     'with initial values.',
     [('STRUCT', STRUCT, True), ('STRUCT_HELD_OUT', STRUCT_HELD, True)]),
    ('array_index', 'Blocks with ARRAYs of BYTE, WORD and DWORD, subscripts with folded constants and '
     'ARRAYs in STRUCTs.',
     [('INDEX', INDEX, True), ('INDEX_HELD_OUT', INDEX_HELD, True),
      ('CONVERT', CONVERT, True)]),
    ('fc_struct_formal', 'FCs with STRUCT formals, the blocks passing them a STRUCT, and the DBs.',
     [('FORMAL_CALLEES', FORMAL_CALLEES, True), ('FORMAL', FORMAL, True),
      ('FORMAL_DBS', FORMAL_DBS, 'db'), ('FORMAL_HELD_OUT_CALLEES', FORMAL_HELD_CALLEES, True),
      ('FORMAL_HELD_OUT', FORMAL_HELD, True), ('FORMAL_HELD_OUT_DBS', FORMAL_HELD_DBS, 'db'),
      ('FORMAL_DB_REGISTER', FORMAL_DB_REGISTER, True), ('FORMAL_DB_REGISTER_FB', FORMAL_DB_REGISTER_FB, True),
      ('FORMAL_DB_REGISTER_DBS', FORMAL_DB_REGISTER_DBS, 'db')]),
    ('data_array', 'Blocks with ARRAY elements of global data DBs at computed addresses, and the DBs.',
     [('DB_ARRAY', DB_ARRAY, True), ('DB_ARRAY_LOGIC', DB_ARRAY_LOGIC, True), ('DB_ARRAY_HELD_OUT', DB_ARRAY_HELD, True),
      ('DB_ARRAY_DBS', DB_ARRAY_DBS, 'db')]),
    ('struct_array', 'Blocks with members of the elements of ARRAYs OF STRUCT at computed addresses, nested '
     'subscripts, and the DBs.',
     [('STRUCT_ARRAY', STRUCT_ARRAY, True), 
      ('STRUCT_ARRAY_HELD_OUT', STRUCT_ARRAY_HELD, True), ('NESTED', NESTED, True),
      ('NESTED_HELD_OUT', NESTED_HELD, True), ('STRUCT_ARRAY_DBS', STRUCT_ARRAY_DBS, 'db')]),
    ('data_positional', 'Blocks reaching global data DBs uploaded without their declaration text, by the '
     'positional paths of the members, and the DBs.',
     [('POSITIONAL', POSITIONAL, True), ('POSITIONAL_HELD_OUT', POSITIONAL_HELD, True),
      ('POSITIONAL_DBS', POSITIONAL_DBS, 'db')]),
    ('instance_aggregate', 'Blocks reaching the STRUCT, ARRAY and ARRAY OF STRUCT members of multi-instances '
     'and instance DBs, the FBs they instantiate and the DBs.',
     [('INSTANCE_CALLEES', INSTANCE_CALLEES, True), ('INSTANCE', INSTANCE, True), ('INSTANCE_DBS', INSTANCE_DBS, 'db'),
      ('INSTANCE_HELD_OUT_CALLEES', INSTANCE_HELD_CALLEES, True), ('INSTANCE_HELD_OUT', INSTANCE_HELD, True),
      ('INSTANCE_HELD_OUT_DBS', INSTANCE_HELD_DBS, 'db')]),
    ('absolute', 'Blocks reading and writing M, I, Q and the periphery by absolute address.',
     [('ABSOLUTE', ABSOLUTE, True), ('ABSOLUTE_HELD_OUT', ABSOLUTE_HELD, True),
      ('ABSOLUTE_REFUSED', ABSOLUTE_REFUSED, False), ('ABSOLUTE_WIDENED', ABSOLUTE_WIDENED, True),
      ('ABSOLUTE_STORED', ABSOLUTE_STORED, True)]),
    ('widening', 'FCs converting bit strings and numbers of other widths.',
     [('WIDENING', WIDENING, True)]),
    ('two_dbs', 'Blocks reaching the arrays of two global DBs in one statement, and the DBs.',
     [('TWO_DBS', TWO_DBS, True), ('TWO_DBS_HELD_OUT', TWO_DBS_HELD, True), ('COMPARED', COMPARED, True),
      ('TWO_DBS_DBS', TWO_DBS_DBS, 'db')]),
    ('out_element', "Blocks copying a call's outputs into array elements, the FCs they call and the DBs.",
     [('OUT_ELEMENT_CALLEES', OUT_ELEMENT_CALLEES, True), ('OUT_ELEMENT', OUT_ELEMENT, True), ('OUT_ELEMENT_HELD_OUT', OUT_ELEMENT_HELD, True),
      ('OUT_ELEMENT_DBS', OUT_ELEMENT_DBS, 'db')]),
    ('element_actual', "Blocks passing array elements by a variable index or a temporary's element to a call, the FCs they call and the DBs.",
     [('ELEMENT_ACTUAL_CALLEES', ELEMENT_ACTUAL_CALLEES, True), ('ELEMENT_ACTUAL', ELEMENT_ACTUAL, True),
      ('ELEMENT_ACTUAL_HELD_OUT', ELEMENT_ACTUAL_HELD, True),
      ('ELEMENT_ACTUAL_DBS', ELEMENT_ACTUAL_DBS, 'db')]),
    ('empty_branch', "Blocks with empty THEN and ELSE branches, ELSIF chains against nested IFs, an element beside a condition and an FC's outputs loaded again after a store, and the DB.",
     [('EMPTY_BRANCH', EMPTY_BRANCH, True), ('EMPTY_BRANCH_HELD_OUT', EMPTY_BRANCH_HELD, True),
      ('EMPTY_BRANCH_DBS', EMPTY_BRANCH_DBS, 'db')]),
    ('time', 'Blocks with TIME, TIME_OF_DAY, DATE, S5TIME and CHAR values, literals, initial values and conversions.',
     [('TIME', TIME, True), ('TIME_HELD_OUT', TIME_HELD, True)]),
    ('block_db', 'Blocks with BLOCK_DB formals and WORD_TO_BLOCK_DB: bits, bytes, words and double words of the DB '
     'by constant and variable subscripts, BLOCK_DB actuals, and the DB.',
     [('BLOCK_DB', BLOCK_DB, True), ('BLOCK_DB_HELD_OUT', BLOCK_DB_HELD, True), ('BLOCK_DB_DBS', BLOCK_DB_DBS, 'db')]),
    ('real_bits', 'REAL values in DWORDs: DWORD_TO_REAL and REAL_TO_DWORD, which have no instruction, at conversions, '
     'negation, arithmetic, comparisons and stores, also through a BLOCK_DB, and the DB.',
     [('REAL_BITS', REAL_BITS, True), ('REAL_BITS_HELD_OUT', REAL_BITS_HELD, True), ('REAL_BITS_DBS', REAL_BITS_DBS, 'db')]),
    ('absolute_db', 'Absolute accesses with constant and variable subscripts to DBs opened by number: bits, bytes, words and '
     'double words, the second DB of a statement in DI, beside ARRAYs at the same address, and the DBs.',
     [('ABSOLUTE_DB', ABSOLUTE_DB, True), ('ABSOLUTE_DB_HELD_OUT', ABSOLUTE_DB_HELD, True), ('ABSOLUTE_DB_DBS', ABSOLUTE_DB_DBS, 'db')]),
    ('absolute_memory', 'Variable subscripts in the process images, the bit memory and the periphery: bits, '
     'bytes, words and double words, loaded, stored and in conditions, in a loop and beside a constant address.',
     [('ABSOLUTE_MEMORY', ABSOLUTE_MEMORY, True), ('ABSOLUTE_MEMORY_HELD_OUT', ABSOLUTE_MEMORY_HELD, True)]),
    ('formal_element', 'STRUCT formals of FCs beside the elements of a DB\'s ARRAY OF STRUCT in one statement: XOR, AND, '
     'OR, arithmetic, BOOL = and <> reading the member twice, statements after them, and BOOL = and <> of array '
     'elements in FCs and FBs, and the DBs.',
     [('FORMAL_ELEMENT', FORMAL_ELEMENT, True), ('FORMAL_ELEMENT_HELD_OUT', FORMAL_ELEMENT_HELD, True),
      ('FORMAL_ELEMENT_DBS', FORMAL_ELEMENT_DBS, 'db')]),
    ('call_chain', 'Calls of REAL, INT and BOOL FCs inside chains of AND and OR terms in FBs and FCs, after '
     'comparisons whose RLO the FB spills between saving AR2 and the call, in IF, ELSIF, WHILE and assignments.',
     [('CALL_CHAIN', CALL_CHAIN, True), ('CALL_CHAIN_HELD_OUT', CALL_CHAIN_HELD, True)]),
    ('abs', 'ABS of INT, DINT and REAL values in assignments, expressions, conditions, array elements, FOR bounds, '
     'call actuals and CASE selectors, CASE of an expression with ranges, and the DBs.',
     [('ABS', ABS, True), ('ABS_DBS', ABS_DBS, 'db'), ('ABS_HELD_OUT', ABS_HELD, True),
      ('ABS_HELD_OUT_DBS', ABS_HELD_DBS, 'db')]),
    ('for_by', 'FORs whose step is a variable or an expression, INT and DINT, with constant and spilled end values, '
     'nested, in IF, WHILE and REPEAT, with CONTINUE, EXIT and RETURN in the body, in FCs and FBs.',
     [('FOR_BY', FOR_BY, True), ('FOR_BY_DBS', FOR_BY_DBS, 'db'), ('FOR_BY_HELD_OUT', FOR_BY_HELD, True),
      ('FOR_BY_HELD_OUT_DBS', FOR_BY_HELD_DBS, 'db')]),
    ('stale', 'Addresses of global DB elements computed before a call that may change their index: stores of a '
     'call\'s result, operands read after the call, outputs copied into them, and chains spilled before a call, '
     'in FCs and FBs, and the DBs.',
     [('STALE', STALE, True), ('STALE_DBS', STALE_DBS, 'db'), ('STALE_HELD_OUT', STALE_HELD, True),
      ('STALE_HELD_OUT_DBS', STALE_HELD_DBS, 'db')]),
    ('view', 'AT views over temporaries and the formals and statics of FBs: ARRAYs of BOOL, BYTE and WORD by '
     'constant and variable subscripts, loaded, stored and in conditions, several over one variable, beside '
     'stores into the variable they overlay.',
     [('VIEW', VIEW, True), ('VIEW_REFUSED', VIEW_REFUSED, False), ('VIEW_HELD_OUT', VIEW_HELD, True)]),
    ('array_view', 'AT views over ARRAYs of scalars: the dimensions of the ARRAY and one more splitting each '
     'element into BOOLs, BYTEs or WORDs.',
     [('ARRAY_VIEW', ARRAY_VIEW, True), ('ARRAY_VIEW_HELD_OUT', ARRAY_VIEW_HELD, True)]),
    ('sfc', 'Calls of SFCs as FCs\' are, by their record: results in assignments, expressions and conditions, '
     'outputs into variables and elements, in IF and FOR, in FCs and FBs; inputs an INT, DINT, DWORD or widened '
     'value takes without code (INT_TO_WORD, DWORD_TO_DINT, WORD_TO_DINT, BYTE_TO_WORD); and the SFCs.',
     [('SFC', SFC, True), ('SFC_HELD_OUT', SFC_HELD, True), ('SFC_BLOCKS', SFC_BLOCKS, 'sfc')]),
    ('bcd', 'BCD conversions: WORD_BCD_TO_INT, INT_TO_BCD_WORD, DWORD_BCD_TO_DINT and DINT_TO_BCD_DWORD of '
     'formals, elements and widened bytes, in expressions and conditions, in FCs and FBs; XOR of indexed BOOL '
     'elements; and the DBs.',
     [('BCD', BCD, True), ('BCD_DBS', BCD_DBS, 'db'), ('BCD_HELD_OUT', BCD_HELD, True),
      ('BCD_HELD_OUT_DBS', BCD_HELD_DBS, 'db')]),
    ('array_formal', 'ARRAY formals of FCs and IN_OUT STRUCTs and ARRAYs of FBs, reached through their pointers by '
     'constant and variable subscripts, in FOR loops and conditions; calls passing a block\'s ARRAYs and a DB\'s '
     'ARRAYs and STRUCTs to FCs and to multi-instances and instance DBs of FBs; and the DBs.',
     [('ARRAY_FORMAL', ARRAY_FORMAL, True), ('ARRAY_FORMAL_DBS', ARRAY_FORMAL_DBS, 'db'),
      ('ARRAY_FORMAL_HELD_OUT', ARRAY_FORMAL_HELD, True),
      ('ARRAY_FORMAL_HELD_OUT_DBS', ARRAY_FORMAL_HELD_DBS, 'db')]),
    ('any', 'ANY formals and temporaries: ANYs built to scalars, elements, ARRAYs and STRUCTs of DBs, of the '
     'block and of the caller\'s temporaries, copied from ANY formals and temporaries, assigned in branches, '
     'passed to FCs, SFC 20, multi-instances and instance DBs; ANYs the lifter refuses; SFC 20; and the DBs.',
     [('ANY', ANY, True), ('ANY_REFUSED', ANY_REFUSED, False), ('ANY_DBS', ANY_DBS, 'db'),
      ('ANY_BLOCKS', ANY_BLOCKS, 'sfc'), ('ANY_HELD_OUT', ANY_HELD, True),
      ('ANY_HELD_OUT_DBS', ANY_HELD_DBS, 'db'), ('ANY_NESTED', ANY_NESTED, True),
      ('ANY_NESTED_HELD_OUT', ANY_NESTED_HELD, True)]),
    ('ok_flag', 'Blocks compiled with Scl_SetOKFlag and Scl_MonitorArrayLimits: checks of overflows, narrowings, '
     'shift counts and subscripts, REAL_TO_INT, OK read and written, in FCs and FBs with multi-instances; and the DB.',
     [('OK_FLAG', OK_FLAG, True), ('OK_FLAG_DBS', OK_FLAG_DBS, 'db'), ('OK_FLAG_HELD_OUT', OK_FLAG_HELD, True)]),
    ('bool_arrays', 'ARRAYs OF BOOL of two and three dimensions, each row filling whole bytes, in DBs, FB statics '
     'and FC temporaries, with and without the checks of Scl_MonitorArrayLimits; and the DBs.',
     [('BOOL_ARRAYS', BOOL_ARRAYS, True), ('BOOL_ARRAYS_DBS', BOOL_ARRAYS_DBS, 'db'),
      ('BOOL_ARRAYS_HELD_OUT', BOOL_ARRAYS_HELD, True), ('BOOL_ARRAYS_HELD_OUT_DBS', BOOL_ARRAYS_HELD_DBS, 'db'),
      ('BOOL_ARRAYS_EARLIER', BOOL_ARRAYS_EARLIER, True), ('BOOL_ARRAYS_EARLIER_DBS', BOOL_ARRAYS_EARLIER_DBS, 'db')]),
    ('math', 'The REAL functions: SQRT, SQR, EXP, EXPD, LN, LOG, the trigonometric ones and `**`, of REALs and of '
     'converted INTs and DINTs, in expressions, conditions and FB statics, with and without Scl_SetOKFlag.',
     [('MATH', MATH, True), ('MATH_HELD_OUT', MATH_HELD, True), ('MATH_EARLIER', MATH_EARLIER, True),
      ('MATH_EARLIER_DBS', MATH_EARLIER_DBS, 'db')]),
    ('struct_array_formal', 'ARRAYs OF STRUCT as formals of FCs and FBs, passed by a pointer to the actual, and as actuals.',
     [('STRUCT_ARRAY_FORMAL', STRUCT_ARRAY_FORMAL, True), ('STRUCT_ARRAY_FORMAL_HELD_OUT', STRUCT_ARRAY_FORMAL_HELD, True),
      ('STRUCT_ARRAY_FORMAL_HELD_OUT_DBS', STRUCT_ARRAY_FORMAL_HELD_DBS, 'db')]),
    ('multidim_struct', 'Multi-dimensional ARRAYs OF STRUCT in local, static and global storage, with computed element/member access and STRUCT IN_OUT actuals.',
     [('MULTIDIM_STRUCT', MULTIDIM_STRUCT, True), ('MULTIDIM_STRUCT_DBS', MULTIDIM_STRUCT_DBS, 'db')]),
    ('sfb', 'Multi-instances of SFBs: timers and counters as statics of an FB, called, their outputs read; '
     'and the SFBs.',
     [('SFB', SFB, True), ('SFB_HELD_OUT', SFB_HELD, True), ('SFB_BLOCKS', SFB_BLOCKS, 'sfb')]),
    ('date_and_time', 'DATE_AND_TIME values: copies, literals, initial values, formals and actuals by pointer, '
     'members of DBs, STRUCTs and multi-instances; SFC 1; and the DBs.',
     [('DATE_AND_TIME', DATE_AND_TIME, True), ('DATE_AND_TIME_DBS', DATE_AND_TIME_DBS, 'db'),
      ('DATE_AND_TIME_HELD_OUT', DATE_AND_TIME_HELD, True), ('DATE_AND_TIME_HELD_OUT_DBS', DATE_AND_TIME_HELD_DBS, 'db'),
      ('DATE_AND_TIME_BLOCKS', DATE_AND_TIME_BLOCKS, 'sfc')]),
    ('ar1_spill', 'BOOL = and <> of two elements at computed addresses, the second pointer kept in a scratch double '
     'word from AR1, in FBs, FCs and DBs.',
     [('AR1_SPILL', AR1_SPILL, True), ('AR1_SPILL_DBS', AR1_SPILL_DBS, 'db'),
      ('AR1_SPILL_HELD_OUT', AR1_SPILL_HELD, True), ('AR1_SPILL_HELD_OUT_DBS', AR1_SPILL_HELD_DBS, 'db')]),
    ('case_byte', 'CASE over BYTE_TO_INT and CHAR_TO_INT: the byte kept in a scratch word, in FBs and FCs.',
     [('CASE_BYTE', CASE_BYTE, True),
      ('CASE_BYTE_HELD_OUT', CASE_BYTE_HELD, True), ('CASE_BYTE_HELD_OUT_DBS', CASE_BYTE_HELD_DBS, 'db')]),
    ('any_date_and_time', 'ANYs to DATE_AND_TIMEs and to STRUCTs holding them, in DBs, temporaries, FB statics and '
     'inputs.',
     [('ANY_DATE_AND_TIME', ANY_DATE_AND_TIME, True), ('ANY_DATE_AND_TIME_DBS', ANY_DATE_AND_TIME_DBS, 'db'),
      ('ANY_DATE_AND_TIME_HELD_OUT', ANY_DATE_AND_TIME_HELD, True),
      ('ANY_DATE_AND_TIME_HELD_OUT_DBS', ANY_DATE_AND_TIME_HELD_DBS, 'db')]),
    ('case_in_elsif', 'A CASE or IF last in an ELSIF branch before the ELSE, inside a THEN; an FC reading its own '
     'return value.',
     [('CASE_IN_ELSIF', CASE_IN_ELSIF, True), ('CASE_IN_ELSIF_HELD_OUT', CASE_IN_ELSIF_HELD, True)]),
    ('relay_in_then', 'An IF whose THEN ends with an IF/ELSIF or CASE and has an ELSE, last in a THEN: the inner '
     "end's live JU is neither the ELSE nor the end of the IF around.",
     [('RELAY_IN_THEN', RELAY_IN_THEN, True), ('RELAY_IN_THEN_HELD_OUT', RELAY_IN_THEN_HELD, True)]),
    ('case_empty_last', 'A CASE whose last arm is empty and has no ELSE: `JC end; JU end`.',
     [('CASE_EMPTY_LAST', CASE_EMPTY_LAST, True), ('CASE_EMPTY_LAST_HELD_OUT', CASE_EMPTY_LAST_HELD, True)]),
    ('nested_ends', 'IFs and CASEs nested in CASE arms and ELSEs, whose ends share a target (sol t903).',
     [('NESTED_ENDS', NESTED_ENDS, True)]),
    ('whole_copy', 'Whole STRUCTs, ARRAY OF STRUCT elements and DATE_AND_TIMEs copied as DWORDs and a WORD '
     'tail, by name or through AR1.',
     [('WHOLE_COPY', WHOLE_COPY, True), ('WHOLE_COPY_DBS', WHOLE_COPY_DBS, 'db'),
      ('WHOLE_COPY_HELD_OUT', WHOLE_COPY_HELD, True), ('WHOLE_COPY_HELD_OUT_DBS', WHOLE_COPY_HELD_DBS, 'db')]),
    ('text', 'STRINGs held by value: declarations, initial values, constant assignments and copies by SFC 20; '
     'and the DBs.',
     [('TEXT', TEXT, True), ('TEXT_DBS', TEXT_DBS, 'db'), ('TEXT_HELD_OUT', TEXT_HELD, True),
      ('TEXT_HELD_OUT_DBS', TEXT_HELD_DBS, 'db')]),
    ('text_loop', 'STRINGs copied by the compiler\'s own loop: through formals\' pointers, by value in L, '
     'the instance and DBs; and the DBs.',
     [('TEXT_LOOP', TEXT_LOOP, True), ('TEXT_LOOP_DBS', TEXT_LOOP_DBS, 'db'),
      ('TEXT_LOOP_HELD_OUT', TEXT_LOOP_HELD, True), ('TEXT_LOOP_HELD_OUT_DBS', TEXT_LOOP_HELD_DBS, 'db')]),
    ('text_call', 'STRING comparisons, which are calls of IEC FCs, and STRING actuals of calls; '
     'the callees and the DBs.',
     [('TEXT_CALL_CALLEES', TEXT_CALL_CALLEES, True),
      ('TEXT_CALL', TEXT_CALL, True), ('TEXT_CALL_DBS', TEXT_CALL_DBS, 'db'),
      ('TEXT_CALL_HELD_OUT', TEXT_CALL_HELD, True), ('TEXT_CALL_HELD_OUT_DBS', TEXT_CALL_HELD_DBS, 'db')]),
    ('text_function', 'STRING results of the IEC FCs and of FCs of ours, into the variable assigned or '
     'an anonymous STRING in scratch; and the DBs.',
     [('TEXT_FUNCTION', TEXT_FUNCTION, True), ('TEXT_FUNCTION_DBS', TEXT_FUNCTION_DBS, 'db'),
      ('TEXT_FUNCTION_HELD_OUT', TEXT_FUNCTION_HELD, True),
      ('TEXT_FUNCTION_HELD_OUT_DBS', TEXT_FUNCTION_HELD_DBS, 'db')]),
    ('any_indexed', 'ANYs to elements by variable subscripts, whose area pointers the code computes; '
     'the callees and the DBs.',
     [('ANY_INDEXED', ANY_INDEXED, True), ('ANY_INDEXED_DBS', ANY_INDEXED_DBS, 'db'),
      ('ANY_INDEXED_HELD_OUT', ANY_INDEXED_HELD, True),
      ('ANY_INDEXED_HELD_OUT_DBS', ANY_INDEXED_HELD_DBS, 'db')]),
    ('any_struct_item', 'ANYs to whole STRUCT elements of ARRAYs OF STRUCT by constant subscripts '
     'and to nested STRUCTs; the callees and the DBs.',
     [('ANY_STRUCT_ITEM', ANY_STRUCT_ITEM, True), ('ANY_STRUCT_ITEM_DBS', ANY_STRUCT_ITEM_DBS, 'db'),
      ('ANY_STRUCT_ITEM_HELD_OUT', ANY_STRUCT_ITEM_HELD, True),
      ('ANY_STRUCT_ITEM_HELD_OUT_DBS', ANY_STRUCT_ITEM_HELD_DBS, 'db')]),
    ('debug_info', 'Blocks compiled with Scl_CreateDebugInfo, told by how the code scales a subscript, '
     'and their optimized pairs; the callees and the DB.',
     [('DEBUG_INFO', DEBUG_INFO, True), ('DEBUG_INFO_DBS', DEBUG_INFO_DBS, 'db'),
      ('DEBUG_INFO_HELD_OUT', DEBUG_INFO_HELD, True)]),
    ('debug_any', 'Blocks compiled with Scl_CreateDebugInfo that pass ANYs to elements, nested '
     'STRUCTs and a single-element ARRAY; the callee and the DBs.',
     [('DEBUG_ANY', DEBUG_ANY, True), ('DEBUG_ANY_DBS', DEBUG_ANY_DBS, 'db'),
      ('DEBUG_ANY_HELD_OUT', DEBUG_ANY_HELD, True),
      ('DEBUG_ANY_HELD_OUT_DBS', DEBUG_ANY_HELD_DBS, 'db')]),
    ('any_formal', "ANYs to an FC's own elementary formals; the callee.",
     [('ANY_FORMAL', ANY_FORMAL, True), ('ANY_FORMAL_HELD_OUT', ANY_FORMAL_HELD, True)]),
    ('any_view', 'AT views over an ANY temporary.',
     [('ANY_VIEW', ANY_VIEW, True), ('ANY_VIEW_HELD_OUT', ANY_VIEW_HELD, True)]),
    ('any_array_struct', 'ANYs to whole ARRAYs OF STRUCT.',
     [('ANY_AOS_HELD_OUT', ANY_AOS_HELD, True), ('ANY_AOS_HELD_OUT_DBS', ANY_AOS_HELD_DBS, 'db')]),
    ('struct_element', 'STRUCT formals passed elements of ARRAYs OF STRUCT.',
     [('STRUCT_ELEMENT', STRUCT_ELEMENT, True), ('STRUCT_ELEMENT_DBS', STRUCT_ELEMENT_DBS, 'db'),
      ('STRUCT_ELEMENT_HELD_OUT', STRUCT_ELEMENT_HELD, True),
      ('STRUCT_ELEMENT_HELD_OUT_DBS', STRUCT_ELEMENT_HELD_DBS, 'db'),
      ('STRUCT_NESTED_HELD_OUT', STRUCT_NESTED_HELD, True),
      ('STRUCT_NESTED_HELD_OUT_DBS', STRUCT_NESTED_HELD_DBS, 'db'),
      ('STRUCT_LOOP_HELD_OUT', STRUCT_LOOP_HELD, True),
      ('STRUCT_LOOP_HELD_OUT_DBS', STRUCT_LOOP_HELD_DBS, 'db')]),
    ('db_structs', "A DB's ARRAY OF STRUCT by variable subscripts.",
     [('DB_STRUCTS', DB_STRUCTS, True), ('DB_STRUCTS_DBS', DB_STRUCTS_DBS, 'db')]),
    ('mixed_fb', "A held-out FB mixing loops, CASE and conditions.",
     [('MIXED_FB_HELD_OUT', MIXED_FB_HELD, True)]),
    ('string_funcs', "Library STRING functions over an FB's statics.",
     [('STRING_FUNCS_HELD_OUT', STRING_FUNCS_HELD, True), ('STRING_FUNCS_CALLEES', STRING_FUNCS_CALLEES, False)]),
    ('struct_string', 'STRING members of by-value STRUCTs.',
     [('STRUCT_STRING', STRUCT_STRING, True)]),
    ('timer_fb', "A held-out FB with a timer, WORD masks and EXIT.",
     [('TIMER_FB_HELD_OUT', TIMER_FB_HELD, True)]),
    ('multi_fb', "A held-out FB with instances of an own FB and a CTU.",
     [('MULTI_FB_HELD_OUT', MULTI_FB_HELD, True)]),
    ('ok_block_db', "WORD_TO_BLOCK_DB with the OK flag.",
     [('OK_BLOCK_DB', OK_BLOCK_DB, True), ('OK_BLOCK_DB_DBS', OK_BLOCK_DB_DBS, 'db')]),
    ('memory_actual', "I, Q and M addresses passed straight to formals.",
     [('MEMORY_ACTUAL', MEMORY_ACTUAL, True)]),
    ('fc_instance_di', "An FC's call of an instance DB opened in DI.",
     [('FC_INSTANCE_DI', FC_INSTANCE_DI, True), ('FC_INSTANCE_DI_FBS', FC_INSTANCE_DI_FBS, True),
      ('FC_INSTANCE_DI_DBS', FC_INSTANCE_DI_DBS, 'db')]),
    ('fc_instance_early', "An FC's call of an instance DB opened in DI before its inputs.",
     [('FC_INSTANCE_EARLY', FC_INSTANCE_EARLY, True), ('FC_INSTANCE_EARLY_FBS', FC_INSTANCE_EARLY_FBS, True),
      ('FC_INSTANCE_EARLY_DBS', FC_INSTANCE_EARLY_DBS, 'db')]),
    ('dword_mask', "WORD_TO_DWORD(DWORD_TO_WORD(..)) of a call's result.",
     [('DWORD_MASK', DWORD_MASK, True)]),
    ('wider_view', "DWORD views over BOOL arrays.",
     [('WIDER_VIEW', WIDER_VIEW, True)]),
    ('s5_timers', "S5 timers.",
     [('S5_TIMERS', S5_TIMERS, True)]),
    ('any_byte_view', "ANY formal copies and an AT view of bytes over an ANY.",
     [('ANY_BYTE_VIEW', ANY_BYTE_VIEW, True)]),
    ('absolute_alias', 'Overlapping absolute byte and bit views in M memory.', [('ABSOLUTE_ALIAS', ABSOLUTE_ALIAS, True)]),
    ('wider_byte', "Wider views over BYTE and BOOL arrays: DWORD elements and padded STRUCTs.",
     [('WIDER_BYTE', WIDER_BYTE, True)]),
    ('large_fb', 'Large FBs: AR2 moved past P#4095.7, whole-array copies, ANY to STRUCT members and to staged expressions.',
     [('LARGE_FB_FCS', ROUND2_FCS, True), ('LARGE_FB_FBS', ROUND2_FBS, True),
      ('LARGE_FB_DBS', ROUND2_DBS, 'db')]),
    ('absolute_any', 'Absolute I/Q/M addresses passed as ANY actuals.',
     [('ABSOLUTE_ANY_CALLEES', ABSOLUTE_ANY_CALLEES, True), ('ABSOLUTE_ANY_CALLERS', ABSOLUTE_ANY_CALLERS, True)]),
    ('pointer_formal', 'POINTER formals with their actuals, and absolute DB addresses as ANY actuals.',
     [('POINTER_FORMAL_FCS', POINTER_FORMAL_FCS, True), ('POINTER_FORMAL_DBS', POINTER_FORMAL_DBS, 'db'),
      ('POINTER_PLACE_FCS', POINTER_PLACE_FCS, True), ('POINTER_PLACE_FBS', POINTER_PLACE_FBS, True),
      ('POINTER_DB_ABSOLUTE_FCS', POINTER_DB_ABSOLUTE_FCS, True), ('POINTER_DB_ABSOLUTE_DBS', POINTER_DB_ABSOLUTE_DBS, 'db'),
      ('ANY_DB_ABSOLUTE_FCS', ANY_DB_ABSOLUTE_FCS, True), ('ANY_DB_ABSOLUTE_DBS', ANY_DB_ABSOLUTE_DBS, 'db')]),
    ('debug_reads', "Scl_CreateDebugInfo's reads of a call's outputs.",
     [('DEBUG_READS', DEBUG_READS, True), ('DEBUG_READS_HELD_OUT', DEBUG_READS_HELD, True)]),
]


def runs(tables):
    names = sorted({os.path.basename(r[1]) for _, rows, _ in tables for r in rows},
                   key=lambda run: [int(t) if t.isdigit() else t for t in re.split(r'(\d+)', run)])
    return ', '.join(names)


def wrap(text, prefix='//! '):
    lines, line = [], ''
    for word in text.split():
        if line and (len(prefix) + len(line) + 1 + len(word) > 79 or word[:2] in ('+ ', '- ')):
            lines.append(prefix + line)
            line = word
        else:
            line = f'{line} {word}' if line else word
    return '\n'.join(lines + [prefix + line]) + '\n'


# ARRAY OF STRING: only rows verified by liftgate4670/4672 onward.
ARRAY_STRING_ROWS = (
    [(n, 'oracle/lift367', 'lift367') for n in (8701, 8702)] +
    [(n, 'oracle/lift369', 'lift369-input') for n in (8901, 8902)] +
    [(8910, 'oracle/lift370', 'lift370')] +
    [(n, 'oracle/lift371', 'lift371') for n in (8920, 8922, 8923)] +
    [(n, 'oracle/lift373', 'lift373') for n in (8930, 8931, 8932, 8933, 8934, 8935)] +
    [(n, 'oracle/lift368', 'lift368') for n in (8801, 8802)] +
    [(8940, 'oracle/lift374', 'lift374')] +
    [(n, 'oracle/lift375', 'lift375') for n in (8943, 8944, 8947)])
FAMILIES.append(('array_string', 'ARRAY OF STRING elements and formal payload copies.', [
    ('ARRAY_STRING', ARRAY_STRING_ROWS, True),
    ('ARRAY_STRING_DBS', [(8701, 'oracle/lift367', 'lift367'),
                          (8920, 'oracle/lift373', 'lift373'),
                          (8801, 'oracle/lift368', 'lift368')], 'db')]))

# Synthetic dynamic aggregate actuals, t970.
TYPED_ACTUAL_ROWS = (
    [(n, 'oracle/lift376', 'lift376') for n in (9128, 9129)] +
    [(n, 'oracle/lift378', 'lift378') for n in (9324, 9325)] +
    [(n, 'oracle/lift379', 'lift379') for n in (9424, 9425, 9430, 9431)] +
    [(n, 'oracle/lift382', 'lift382') for n in (9701, 9702, 9703, 9704, 9705, 9706)])
FAMILIES.append(('typed_actual', 'Typed aggregate actuals and indexed ANY rows.', [
    ('TYPED_ACTUAL', TYPED_ACTUAL_ROWS, True),
    ('TYPED_ACTUAL_DBS', [(9700, 'oracle/lift382', 'lift382')], 'db')]))

FAMILIES.append(('typed_rows', 'Indexed ANY rows and DATE_AND_TIME arrays.', [
    ('TYPED_ROW_FCS', [(n, 'oracle/lift383', 'lift383') for n in (9721, 9722, 9723)] +
                      [(9725, 'oracle/lift384', 'lift384')], True),
    ('TYPED_ROW_FBS', [(n, 'oracle/lift383', 'lift383', 'FB') for n in (9724, 9726)], True),
    ('TYPED_ROW_DBS', [(9720, 'oracle/lift384', 'lift384')], 'db')]))

FAMILIES.append(('typed_fb_actual', 'Typed FB instance aggregate actuals.', [
    ('TYPED_FB_ACTUAL_FCS', [(9743, 'oracle/lift385', 'lift385')], True),
    ('TYPED_FB_ACTUAL_FBS', [(n, 'oracle/lift385', 'lift385', 'FB') for n in (9740, 9741)], True),
    ('TYPED_FB_ACTUAL_DBS', [(9742, 'oracle/lift385')], 'db')]))

# ANY to a STRUCT and to the element whose first member it is, t970 review.
FAMILIES.append(('typed_any', 'ANY actuals naming coincident STRUCTs.', [
    ('TYPED_ANY_FCS', [(n, 'oracle/lift386', 'lift386') for n in (9800, 9801, 9802)], True)]))

# STRUCT actuals from arrays nested in STRUCTs and instance DBs, chosen by the
# formal's shape: the element and its first member STRUCT have one size.
FAMILIES.append(('typed_nested', 'Typed STRUCT actuals from nested ARRAYs OF STRUCT.', [
    ('TYPED_NESTED_FCS', [(n, 'oracle/lift387', 'lift387') for n in (9810, 9811, 9812, 9813)] +
                         [(n, 'oracle/lift388', 'lift388') for n in (9824, 9825)], True),
    ('TYPED_NESTED_FBS', [(n, 'oracle/lift388', 'lift388', 'FB')
                          for n in (9815, 9816, 9817, 9818, 9822)], True),
    ('TYPED_NESTED_DBS', [(9823, 'oracle/lift388')], 'db')]))

# DATE_AND_TIME as a family: arrays in DBs, TEMP STRUCTs and STRUCT formals,
# ANY to elements and rows, whole and dynamic element copies through an
# IN_OUT ARRAY OF DATE_AND_TIME.
FAMILIES.append(('date_time_family', 'DATE_AND_TIME arrays, elements, rows and copies.', [
    ('DATE_TIME_FCS', [(n, 'oracle/lift389', 'lift389')
                       for n in (9830, 9831, 9832, 9834, 9835, 9836, 9839, 9840)], True),
    ('DATE_TIME_FBS', [(9838, 'oracle/lift389', 'lift389', 'FB')], True),
    ('DATE_TIME_DBS', [(9833, 'oracle/lift389', 'lift389')], 'db')]))

# Scl_CreateDebugInfo told by BOOL reads around a call, `A #x; UC`, before
# an ANY header and after the call before CLR; and an optimized folded
# index of a multi-dimensional array that is no lower bound.
FAMILIES.append(('debug_told', 'Scl_CreateDebugInfo by BOOL reads and folded indexes.', [
    ('DEBUG_TOLD_FCS', [(9101, 'oracle/lift376', 'lift376'), (9100, 'oracle/lift376', 'lift376'),
                        (9401, 'oracle/lift379', 'lift379'), (9400, 'oracle/lift379', 'lift379'),
                        (9201, 'oracle/lift381', 'lift381'), (9200, 'oracle/lift381', 'lift381'),
                        (9801, 'oracle/lift386', 'lift386'), (9804, 'oracle/lift386', 'lift386'),
                        (9806, 'oracle/lift386', 'lift386'), (9808, 'oracle/lift386', 'lift386')],
     True)]))

FAMILIES.append(('pointed_call_args', 'Call arguments read from or copied into ARRAY OF STRUCT members through pointers.', [
    ('POINTED_CALL_ARGS_FCS', [(9850, 'oracle/lift390', 'lift390')], True),
    ('POINTED_CALL_ARGS_FBS', [(n, 'oracle/lift390', 'lift390', 'FB') for n in (9851, 9852, 9853, 9855, 9856)]
     + [(n, 'oracle/lift391', 'lift391', 'FB') for n in (9857, 9858)], True)]))

FAMILIES.append(('member_array_copy', 'Whole ARRAY members of ARRAY OF STRUCT elements copied through pointers.', [
    ('MEMBER_ARRAY_COPY_FBS', [(n, 'oracle/lift395c', 'lift395c', 'FB') for n in (9890, 9891, 9892, 9893, 9894)]
     + [(n, 'oracle/lift396b', 'lift396b', 'FB') for n in (9900, 9901, 9902, 9903, 9907)]
     + [(n, 'oracle/lift397', 'lift397', 'FB') for n in (9910, 9911, 9912)], True)]))

FAMILIES.append(('goto_labels', 'GOTO to labels of the source no statement template explains.', [
    ('GOTO_LABEL_FBS', [(n, 'oracle/lift398', 'lift398', 'FB') for n in (9921,)]
     + [(n, 'oracle/lift400', 'lift400', 'FB') for n in (9941, 9942)], True)]))

FAMILIES.append(('struct_views', 'Whole STRUCT and ARRAY copies out of and into AT views (ARRAY OF STRUCT, padded STRUCT), IN_OUT STRUCT actuals through views of the formal type, and STRUCT members of elements.', [
    ('STRUCT_VIEW_FBS', [(n, 'oracle/lift403e', 'lift403e', 'FB') for n in (9960, 9961, 9962, 9963)]
     + [(n, 'oracle/lift403f', 'lift403f', 'FB') for n in (9964, 9965)]
     + [(n, 'oracle/lift403d', 'lift403d', 'FB') for n in (9971,)]
     + [(n, 'oracle/lift404', 'lift404', 'FB') for n in (9980, 9981, 9982, 9983)]
     + [(n, 'oracle/lift405', 'lift405', 'FB') for n in (9990, 9991, 9992, 9993)]
     + [(n, 'oracle/lift401b', 'lift401b', 'FB') for n in (9951,)]
     + [(n, 'oracle/lift407', 'lift407', 'FB') for n in (9995, 9996, 9998)]
     + [(n, 'oracle/lift408', 'lift408', 'FB') for n in (9999,)]
     + [(n, 'oracle/lift409', 'lift409', 'FB') for n in (9944, 9945, 9946)], True)]))

FAMILIES.append(('instance_db_any', 'ANYs to whole elements of an ARRAY OF STRUCT whose first member is an ARRAY, in the instance DB of another FB named as global data.', [
    ('INSTANCE_ANY_FBS', [(n, 'oracle/lift410g', 'lift410g', 'FB') for n in (9943, 9949)], True),
    ('INSTANCE_ANY_CALLEES', [(9947, 'oracle/lift410g', 'lift410g', 'FB'), (9948, 'oracle/lift410g', 'lift410g', 'FC')], True),
    ('INSTANCE_ANY_DBS', [(n, 'oracle/lift410g', 'lift410g') for n in (9947, 9948)], 'db')]))

FAMILIES.append(('exit_in_else', 'EXIT in a THEN whose IF ends where the loop goes on, the dead JU after it inside an ELSE.', [
    ('EXIT_IN_ELSE_FBS', [(n, 'oracle/lift411', 'lift411', 'FB') for n in (9937, 9938)]
     + [(n, 'oracle/lift412', 'lift412', 'FB') for n in (9939, 9930)]
     + [(n, 'oracle/lift413', 'lift413', 'FB') for n in (9929, 9928)], True)]))

FAMILIES.append(('byte_array_copy', 'Whole BOOL and BYTE arrays copied by their bytes, the last one by a byte move.', [
    ('BYTE_ARRAY_COPY_FBS', [(n, 'oracle/lift415b', 'work/lift415', 'FB') for n in range(9961, 9971)]
     + [(n, 'oracle/lift396b', 'lift396b', 'FB') for n in (9904, 9905, 9906)], True)]))

FAMILIES.append(('element_array_member', 'ARRAY members spanning an element, of 1-D and 2-D outer arrays.', [
    ('ELEMENT_ARRAY_MEMBER_FBS', [(n, 'oracle/lift416', 'work/lift416', 'FB') for n in range(9971, 9976)]
     + [(n, 'oracle/lift417', 'work/lift417', 'FB') for n in range(9976, 9981)]
     + [(n, 'oracle/lift396b', 'lift396b', 'FB') for n in (9908,)], True)]))

FAMILIES.append(('view_to_view', 'Whole copies between two AT views by variable subscripts.', [
    ('VIEW_TO_VIEW_FBS', [(n, 'oracle/lift418', 'work/lift418', 'FB') for n in range(9981, 9986)]
     + [(n, 'oracle/lift407', 'lift407', 'FB') for n in (9997,)], True)]))

FAMILIES.append(('formal_view', "AT views over scalar and ARRAY formals of FCs, reached through the formal pointer, and calls passing their actuals; over an FB's scalar IN_OUT, reached through the pointer the instance would keep at its byte for a STRUCT though it holds the scalar there.", [
    ('FORMAL_VIEW_FCS', [(n, 'oracle/lift419', 'lift419') for n in (9986, 9988, 9989, 9990, 9991, 9992)]
     + [(n, 'oracle/lift421', 'lift421') for n in range(10002, 10008)]
     + [(3363, 'oracle/lift120', 'lift120')]
     + [(n, 'oracle/lift422', 'lift422') for n in (10010, 10011)], True),
    ('FORMAL_VIEW_CALLERS', [(n, 'oracle/lift420', 'lift420') for n in (10001, 9996)], True),
    ('FORMAL_VIEW_FBS', [(n, 'oracle/lift422', 'lift422', 'FB') for n in (10008, 10009)]
     + [(10013, 'oracle/lift423', 'lift423', 'FB')], True)]))

FAMILIES.append(('compare_order', 'Equalities of a bit string and a number of its width, the conversion on the operand loaded first, unless that is a constant the statement before left in ACCU1.', [
    ('COMPARE_ORDER_FCS', [(n, 'oracle/lift432', 'lift432') for n in (10160, 10161)]
     + [(10129, 'oracle/lift430', 'lift430')]
     + [(25321, 'oracle/lift808', 'lift808')], True)]))

FAMILIES.append(('held_constant', 'A constant a variable holds after T, used again without a reload: an operand of arithmetic and a comparison of two constants name the variable; so does a value stored through a conversion that is no code.', [
    ('HELD_CONSTANT_FCS', [(n, 'oracle/lift438', 'lift438') for n in range(10280, 10288)], True),
    ('HELD_CONSTANT_FBS', [(n, 'oracle/lift438', 'lift438', 'FB') for n in (10288, 10289)], True),
    ('HELD_NARROWED_FCS', [(n, 'oracle/lift440', 'lift440') for n in range(10300, 10307)]
     + [(n, 'oracle/lift445', 'lift445') for n in range(10360, 10366)], True)]))

FAMILIES.append(('call_first', "A function's result on the right of a commutative operation whose call ran before the composite operand on its left.", [
    ('CALL_FIRST_FCS', [(n, 'oracle/lift439', 'lift439') for n in range(10290, 10298)], True)]))

FAMILIES.append(('read_before_call', 'Operands read left of a call that then writes them as an IN_OUT or an output.', [
    ('READ_BEFORE_CALL_FCS', [(n, 'oracle/lift444', 'lift444') for n in range(10350, 10357)], True)]))

FAMILIES.append(('case_loop', 'CASE branches whose body ends in a loop: the join comes from a forward jump, not from the loop latch.', [
    ('CASE_LOOP_FCS', [(n, 'oracle/lift448', 'lift448') for n in range(10410, 10416)], True)]))

FAMILIES.append(('element_first', 'An array element on either side of a commutative operation: the pointer is computed where the source has the element.', [
    ('ELEMENT_FIRST_FCS', [(n, 'oracle/lift449', 'lift449') for n in range(10420, 10428)], True)]))

FAMILIES.append(('dead_inner_ju', "IFs and CASE arms holding a nested statement that leaves its THEN's dead JU behind a RETURN or a loop's latch.", [
    ('DEAD_INNER_JU_FCS', [(n, 'oracle/lift450', 'lift450') for n in range(10430, 10435)]
     + [(n, 'oracle/lift451', 'lift451') for n in (10440, 10441)], True)]))

FAMILIES.append(('folded_if', 'IFs whose condition the compiler folded to a constant: a JU over code no jump reaches.', [
    ('FOLDED_IF_FCS', [(n, 'oracle/lift454', 'lift454') for n in range(10510, 10518)]
     + [(n, 'oracle/lift455', 'lift455') for n in (10520, 10521, 10522, 10524)], True)]))

FAMILIES.append(('byte_mask', 'Byte conversions by masks: a DINT masked by a word operation, a widened BYTE compared with a WORD.', [
    ('BYTE_MASK_FCS', [(n, 'oracle/lift459', 'lift459') for n in range(10560, 10569)], True)]))

FAMILIES.append(('folded_loop_if', 'Folded IFs in loops: a JU over a dead EXIT to the latch or past it.', [
    ('FOLDED_LOOP_IF_FCS', [(n, 'oracle/lift460', 'lift460') for n in (10572, 10573, 10574, 10575, 10576)]
     + [(10523, 'oracle/lift455', 'lift455')], True)]))

FAMILIES.append(('case_last_exit', 'The last CASE arm without ELSE has no JU end: a JU there is a jump of an IF inside.', [
    ('CASE_LAST_EXIT_FCS', [(n, 'oracle/lift461', 'lift461') for n in range(10580, 10587)], True)]))

FAMILIES.append(('held_converted', 'A constant a variable holds after T, converted as an operand: the variable, as SCL folds a converted constant.', [
    ('HELD_CONVERTED_FCS', [(n, 'oracle/lift463', 'lift463') for n in range(10620, 10627)], True)]))

FAMILIES.append(('folded_loop', 'Loops in the THEN of an IF the compiler folded to FALSE: no jump enters them.', [
    ('FOLDED_LOOP_FCS', [(n, 'oracle/lift466', 'lift466') for n in range(10670, 10676)], True)]))

FAMILIES.append(('held_widened', 'A widened BYTE a variable holds after T: the variable, the compiler keeps ACCU1 across a condition.', [
    ('HELD_WIDENED_FCS', [(n, 'oracle/lift472', 'lift472') for n in (10912, 10913)], True),
    ('HELD_WIDENED_DBS', [(10911, 'oracle/lift472', 'lift472')], 'db')]))

FAMILIES.append(('held_folded', 'A constant a variable holds after T, converted as a whole right side: the variable, as SCL folds a converted constant.', [
    ('HELD_FOLDED_FCS', [(10974, 'oracle/lift474', 'lift474')], True),
    ('HELD_FOLDED_DBS', [(10957, 'oracle/lift474', 'lift474')], 'db')]))

FAMILIES.append(('case_in_looped_then', 'A CASE whose arm ends in IF .. EXIT, in a THEN whose JCN is threaded back to the loop head.', [
    ('CASE_IN_LOOPED_THEN_FCS', [(n, 'oracle/lift475', 'lift475') for n in range(10990, 10996)], True)]))

FAMILIES.append(('global_not_held', "A global DB's variable is loaded again after T; a FOR's step a constant store left in ACCU1.", [
    ('GLOBAL_NOT_HELD_FCS', [(n, 'oracle/lift481', 'lift481') for n in range(11201, 11208)]
     + [(n, 'oracle/lift482', 'lift482') for n in range(11211, 11218)], True),
    ('GLOBAL_NOT_HELD_DBS', [(11200, 'oracle/lift481', 'lift481'), (11210, 'oracle/lift482', 'lift482')], 'db')]))

FAMILIES.append(('continue_past_end', "A CONTINUE in an IF's ELSE jumps to the FOR's increment, past where the IF ends.", [
    ('CONTINUE_PAST_END_FCS', [(11193, 'oracle/lift480', 'lift480')], True),
    ('CONTINUE_PAST_END_DBS', [(11160, 'oracle/lift480', 'lift480')], 'db')]))

FAMILIES.append(('unoptimized', "Without Scl_OptimizeObjectCode the prologue sets RLO twice; the lifted source keeps the option.", [
    ('UNOPTIMIZED_FCS', [(10014, 'oracle/lift424', 'lift424')], True)]))

FAMILIES.append(('unoptimized_order', "Without Scl_OptimizeObjectCode both operands load in the source's order, spilled or not.", [
    ('UNOPTIMIZED_ORDER_FCS', [(n, 'oracle/lift484', 'lift484') for n in range(11260, 11268)]
     + [(10015, 'oracle/lift424', 'lift424')], True)]))

FAMILIES.append(('for_header_call', "A call in a FOR's BY or TO: the header reads the pending result after the loop's own counter setup.", [
    ('FOR_HEADER_CALL_FCS', [(n, 'oracle/pr1123o', 'night/req/t6g-2') for n in (23600, 23501, 23502, 23503)], True)]))

FAMILIES.append(('flag_copy_unchained', "With Scl_SetOKFlag a conversion after a conditional jump copies the flag as A flag; SAVE, without CLR.", [
    ('FLAG_COPY_UNCHAINED_FCS', [(11230, 'oracle/lift483', 'lift483')], True),
    ('FLAG_COPY_UNCHAINED_DBS', [(11220, 'oracle/lift483', 'lift483')], 'db')]))

FAMILIES.append(('flag_copy_landed', "With Scl_SetOKFlag ABS lands on the flag copy's CLR; the last copy feeds the end's lone SAVE.", [
    ('FLAG_COPY_LANDED_FCS', [(n, 'oracle/lift485', 'lift485') for n in range(11270, 11279)]
     + [(n, 'oracle/lift486', 'lift486') for n in range(11280, 11284)], True)]))

FAMILIES.append(('kept_zero', "Scl_CreateDebugInfo keeps a product with 0 and a remainder by 1, which the optimized code folds without it.", [
    ('KEPT_ZERO_FCS', [(n, 'oracle/lift487', 'lift487') for n in range(11290, 11308)], True)]))

FAMILIES.append(('swapped_back', "Scl_CreateDebugInfo swaps the accumulators back before dividing by a widened INT, TAK; TAK; /D.", [
    ('SWAPPED_BACK_FCS', [(n, 'oracle/lift488', 'lift488') for n in range(11310, 11313)], True)]))

FAMILIES.append(('masked_narrowing', "With Scl_SetOKFlag a narrowing to BYTE, CHAR or WORD checks the bits it drops, PUSH; AW W#16#FF00; TAK; JZ b.", [
    ('MASKED_NARROWING_FCS', [(n, 'oracle/lift490', 'lift490') for n in [*range(11360, 11374), *range(11376, 11382)]], True)]))

FAMILIES.append(('reloaded_actual', "Scl_CreateDebugInfo reloads an output's actual after the call, L #t; L LW 8; T #r.", [
    ('RELOADED_ACTUAL_FCS', [(n, 'oracle/lift491', 'lift491') for n in (11390, 11391, 11393)], True),
    ('RELOADED_ACTUAL_FBS', [(n, 'oracle/lift491', 'lift491', 'FB') for n in (11392, 11394)], True)]))

FAMILIES.append(('indexed_checked', "Scl_CreateDebugInfo's scaled subscript bound behind the bounds or overflow checks of the other options.", [
    ('INDEXED_CHECKED_FCS', [(n, 'oracle/lift493', 'lift493') for n in range(11440, 11445)], True)]))

FAMILIES.append(('staged_temp', "Scl_CreateDebugInfo loads a TEMP actual passed by pointer before the FB saves AR2.", [
    ('STAGED_TEMP_FCS', [(11460, 'oracle/lift495', 'lift495')], True),
    ('STAGED_TEMP_FBS', [(n, 'oracle/lift495', 'lift495', 'FB') for n in range(11461, 11465)], True)]))

FAMILIES.append(('reloaded_actuals', "Scl_CreateDebugInfo reloads the function value's and an output's TEMP actuals after the call.", [
    ('RELOADED_ACTUALS_FCS', [(n, 'oracle/lift498', 'lift498') for n in range(11520, 11523)], True)]))
FAMILIES.append(('folded_conversions', "Scl_SetOKFlag copies the flag once per folded conversion of a constant, before the statement's first load.", [
    ('FOLDED_CONVERSIONS_FCS', [(n, 'oracle/lift500', 'lift500') for n in (11570, 11571, 11572, 11573, 11574, 11575, 11578, 11580, 11581)], True)]))

FAMILIES.append(('folded_landing', "Scl_SetOKFlag: a folded conversion's copy of the flag at a landing before word logic up to the end, and after a variable stored back unchanged.", [
    ('FOLDED_LANDING', [(n, 'oracle/lift501', 'lift501', 'FC') for n in (11591, 11593, 11620)] + [(11624, 'oracle/lift501', 'lift501', 'FB')], True),
    ('FOLDED_LANDING_DBS', [(11590, 'oracle/lift501', 'lift501')], 'db')]))

FAMILIES.append(('case_range_bits', "Scl_OptimizeObjectCode:='n': a CASE range's two tests kept in bits, the upper bound's first in the conjunction.", [
    ('CASE_RANGE_BITS', [(11531, 'oracle/lift499', 'lift499', 'FC'), (11550, 'oracle/lift499', 'lift499', 'FC'), (11474, 'oracle/lift496', 'lift496', 'FB')], True),
    ('CASE_RANGE_BITS_DBS', [(11530, 'oracle/lift499', 'lift499'), (11470, 'oracle/lift496', 'lift496')], 'db')]))

FAMILIES.append(('int_to_real', "Scl_OptimizeObjectCode:='n': ITD right before DTR is INT_TO_REAL; a function's result goes through a scratch cell otherwise.", [
    ('INT_TO_REAL', [(n, 'oracle/lift503', 'lift503') for n in range(11670, 11684)], True)]))

FAMILIES.append(('bounds_end', "Scl_MonitorArrayLimits: the end's lone SAVE copies the flag a bounds check in the last statement stored.", [
    ('BOUNDS_END', [(11631, 'oracle/lift502', 'lift502', 'FC'), (11632, 'oracle/lift502', 'lift502', 'FB')], True),
    ('BOUNDS_END_DBS', [(11630, 'oracle/lift502', 'lift502')], 'db')]))

FAMILIES.append(('spilled_order', "Scl_OptimizeObjectCode:='n': both operands of AND/OR spilled to bits, the one computed first on the left.", [
    ('SPILLED_ORDER', [(11691, 'oracle/lift504', 'lift504', 'FC'), (11720, 'oracle/lift504', 'lift504', 'FB')], True),
    ('SPILLED_ORDER_DBS', [(11690, 'oracle/lift504', 'lift504')], 'db')]))

FAMILIES.append(('source_order', "Scl_OptimizeObjectCode:='n': a composite operand is spilled first, then the operands are checked in the source's order.", [
    ('SOURCE_ORDER', [(11471, 'oracle/lift496', 'lift496', 'FC'), (11491, 'oracle/lift496', 'lift496', 'FC'), (11631, 'oracle/lift502', 'lift502', 'FC'), (11665, 'oracle/lift502', 'lift502', 'FC')], True),
    ('SOURCE_ORDER_DBS', [(11470, 'oracle/lift496', 'lift496'), (11630, 'oracle/lift502', 'lift502')], 'db')]))

FAMILIES.append(('ok_int_to_real', "Scl_SetOKFlag: INT_TO_REAL beside a REAL operand, optimized and not.", [
    ('OK_INT_TO_REAL', [(n, 'oracle/lift506', 'lift506', 'FC') for n in range(11770, 11778)], True)]))

FAMILIES.append(('product_before_fold', "Scl_SetOKFlag: a copy of the flag after a checked product's store opens the next statement.", [
    ('PRODUCT_BEFORE_FOLD', [(11731, 'oracle/lift505', 'lift505', 'FC'), (11748, 'oracle/lift505', 'lift505', 'FC')], True),
    ('PRODUCT_BEFORE_FOLD_DBS', [(11730, 'oracle/lift505', 'lift505')], 'db')]))

FAMILIES.append(('nested_continue', "A THEN ending in a nested IF whose THEN only jumps where the outer JCN goes: the jump is the nested CONTINUE, no ELSE.", [
    ('NESTED_CONTINUE', [(11781, 'oracle/lift507', 'lift507', 'FC'), (11810, 'oracle/lift507', 'lift507', 'FB')], True),
    ('NESTED_CONTINUE_DBS', [(11780, 'oracle/lift507', 'lift507')], 'db')]))

FAMILIES.append(('nested_folded_return', "IF FALSE THEN RETURN inside a nested ELSE: its dead JU is no folded ELSIF of the outer IF.", [
    ('NESTED_FOLDED_RETURN', [(11821, 'oracle/lift508', 'lift508', 'FC'), (11824, 'oracle/lift508', 'lift508', 'FB')], True),
    ('NESTED_FOLDED_RETURN_DBS', [(11820, 'oracle/lift508', 'lift508')], 'db')]))

FAMILIES.append(('folded_after_assign', "Scl_SetOKFlag: a folded conversion's copy right after a BOOL assignment opens the next statement.", [
    ('FOLDED_AFTER_ASSIGN', [(11821, 'oracle/lift508', 'lift508', 'FC'), (11853, 'oracle/lift508', 'lift508', 'FC'), (11861, 'oracle/lift509', 'lift509', 'FC'), (11878, 'oracle/lift509', 'lift509', 'FC')], True),
    ('FOLDED_AFTER_ASSIGN_DBS', [(11820, 'oracle/lift508', 'lift508'), (11860, 'oracle/lift509', 'lift509')], 'db')]))

FAMILIES.append(('staged_fold', "Scl_SetOKFlag: a folded conversion's constant among a call's actuals staged in local cells, after an overflow check.", [
    ('STAGED_FOLD', [(11861, 'oracle/lift509', 'lift509', 'FC'), (11865, 'oracle/lift509', 'lift509', 'FC')], True),
    ('STAGED_FOLD_DBS', [(11860, 'oracle/lift509', 'lift509')], 'db')]))

FAMILIES.append(('spilled_checks', "Unoptimized bounds checks through a bit of their own, a folded IF FALSE THEN CONTINUE before a WHILE's latch, the debug option's CLR on an IF's skipped jump.", [
    ('SPILLED_CHECKS', [(11941, 'oracle/lift511', 'lift511', 'FC'), (11951, 'oracle/lift511', 'lift511', 'FC'), (11961, 'oracle/lift511', 'lift511', 'FC'), (11963, 'oracle/lift511', 'lift511', 'FB')], True),
    ('SPILLED_CHECKS_DBS', [(11940, 'oracle/lift511', 'lift511')], 'db')]))

FAMILIES.append(('loop_exit_else', "EXIT in a THEN and EXIT as the ELSE, in WHILE, FOR and REPEAT: the dead JU end between them folds no IF.", [
    ('LOOP_EXIT_ELSE', [(n, 'oracle/lift513', 'lift513', 'FC') for n in range(12901, 12909)], True)]))

FAMILIES.append(('elsif_continue', "An ELSIF chain without ELSE whose last branch ends in an IF with CONTINUE or EXIT, in WHILE and FOR, and the same written ELSE IF.", [
    ('ELSIF_CONTINUE', [(n, 'oracle/lift514', 'lift514', 'FC') for n in range(12909, 12913)], True)]))

FAMILIES.append(('case_folded_arm', "A folded IF FALSE THEN RETURN or EXIT as a CASE arm's body, last without ELSE, in the middle, before an ELSE, in a loop, and after the CASE.", [
    ('CASE_FOLDED_ARM', [(n, 'oracle/lift516', 'lift516', 'FC') for n in range(12917, 12922)], True)]))

FAMILIES.append(('case_folded_if', "A CASE with ELSE in a folded IF TRUE whose dead ELSE follows the CASE's end, in a FOR and at the top, and the same written as an IF FALSE after the CASE.", [
    ('CASE_FOLDED_IF', [(n, 'oracle/lift517', 'lift517', 'FC') for n in (12922, 12923, 12925)], True)]))

FAMILIES.append(('then_falls_in', "A THEN whose nested IFs fall to where an ELSE would start: its last JU is a GOTO, EXIT or CONTINUE, nested two and one deep, in a WHILE, in an ELSE, and an IF with a real ELSE for contrast.", [
    ('THEN_FALLS_IN', [(n, 'oracle/lift518', 'lift518', 'FC') for n in (12926, 12927, 12928, 12929, 12930, 12931)], True)]))

FAMILIES.append(('case_arm_end', "A CASE's last arm ending in an IF before an empty ELSE, whose JU is the arm's: without ELSE, with ELSE ; of its own, without the CASE's ELSE, in an IF, and before another arm.", [
    ('CASE_ARM_END', [(n, 'oracle/lift520', 'lift520', 'FC') for n in (12936, 12937, 12938, 12939, 12940)], True)]))

FAMILIES.append(('folded_if_true', "A folded IF TRUE whose dead ELSE is an ELSIF chain, an ELSE IF or written as IF FALSE: in a CASE arm, at the top and in a FOR.", [
    ('FOLDED_IF_TRUE', [(n, 'oracle/lift522', 'lift522', 'FC') for n in range(12942, 12950)], True)]))

FAMILIES.append(('unthreaded_jumps', "Blocks compiled with Scl_CreateDebugInfo whose only sign is a jump left unthreaded, which the emitter explains with the option alone.", [
    ('UNTHREADED_JUMP_FCS', [(12902, 'oracle/lift513', 'lift513', 'FC'), (11408, 'oracle/lift492', 'lift492', 'FC')], True)]))

FAMILIES.append(('folded_else', "A folded IF TRUE whose dead ELSE comes before a folded IF FALSE with ELSIF or ELSE: at the top, with ELSE, in a FOR, with a nested IF and a REPEAT; written as IF FALSE with ELSE and without ELSIF for contrast.", [
    ('FOLDED_ELSE', [(n, 'oracle/lift524', 'lift524', 'FC') for n in range(12952, 12960)], True)]))

FAMILIES.append(('case_else_exit', "A CASE's ELSE whose last statement leaves the CASE otherwise than at its end (EXIT, CONTINUE, RETURN, a folded IF): the last arm's JU to the ELSE is threaded on through the ELSE's jumps; in a FOR, a WHILE and at the top.", [
    ('CASE_ELSE_EXIT', [(n, 'oracle/lift527', 'lift527', 'FC') for n in range(12998, 13005)], True)]))
FAMILIES.append(('narrowed_int', "Scl_SetOKFlag's range check of a DINT narrowed to INT shows the INT a WORD is converted from, INT_TO_WORD(DINT_TO_INT(d)), where DINT_TO_WORD(d) masks; in an arithmetic, a condition, and REAL_TO_INT and DINT_TO_INT(ROUND()) for contrast.", [
    ('NARROWED_INT', [(n, 'oracle/lift530', 'lift530', 'FC') for n in range(13044, 13049)], True)]))
FAMILIES.append(('folded_functions', "Scl_SetOKFlag copies the flag once per function SCL folds on a constant: a conversion explains the copies (ABS(7) as DINT_TO_INT(7), TRUNC(2.5), ROUND(INT_TO_REAL(2)), LN(1.0)), a value no conversion gives does not (COS, SIN, ABS(-2.5)) and is refused.", [
    ('FOLDED_FUNCTIONS', [(n, 'oracle/lift529', 'lift529', 'FC') for n in (13036, 13039, 13040, 13042)], True),
    ('FOLDED_UNNAMED', [(n, 'oracle/lift529', 'lift529', 'FC') for n in (13037, 13038, 13043)], False)]))
FAMILIES.append(('shared_copy', "Scl_SetOKFlag's copy of the flag after a store: a conversion without code of the stored value owns it (INT_TO_WORD(x + 2)), a widening its own (INT_TO_DINT, INT_TO_REAL); where the value is stored as its own type the copy is a function folded into the next statement's constant (INT_TO_WORD(7) OR w, DINT_TO_INT(5) + d), and with a conversion before such a statement the constant is bare (a / 7).", [
    ('SHARED_COPY', [(n, 'oracle/lift531', 'lift531', 'FC') for n in range(13049, 13055)], True)]))
FAMILIES.append(('fold_order', "Scl_SetOKFlag's copy of the flag for a function folded on a constant stands where the source writes the function, and the constant is loaded last: code other than loads between the copy and the constant puts the constant first (INT_TO_WORD(255) OR INT_TO_WORD(x)), and a second copy right after a value is the constant's written after it (INT_TO_WORD(x) OR INT_TO_WORD(255)).", [
    ('FOLD_ORDER', [(n, 'oracle/lift532', 'lift532', 'FC') for n in range(13055, 13065)], True)]))
FAMILIES.append(('any_db_rows', "An ARRAY OF STRUCT in a global DB passed for ANY: the whole array is BYTE times its elements' bytes, an element BYTE times one element's, a dimension with one index has factor 0 and takes the element's size from the declared shape, and where an element, its first member or the enclosing STRUCT are the same bytes the lifter names the outermost; the FC they call and the DB.", [
    ('ANY_DB_ROWS_CALLEES', [(13082, 'oracle/lift535', 'lift535', 'FC')], True),
    ('ANY_DB_ROWS', [(n, 'oracle/lift535', 'lift535', 'FC') for n in range(13083, 13089)], True),
    ('ANY_DB_ROWS_DBS', [(13081, 'oracle/lift535', 'lift535')], 'db')]))
FAMILIES.append(('debug_unoptimized', "Scl_CreateDebugInfo in code compiled without optimisation: a product with a constant 0 kept (0 * dv, dv * 0, 0 * iv), an IN_OUT actual staged in a cell the call is not passed (L #tv; T LW 16; UC), and the products and sums with 1 and 0 that fold either way; the FC they call.", [
    ('DEBUG_UNOPTIMIZED_CALLEES', [(13100, 'oracle/lift536', 'lift536', 'FC')], True),
    ('DEBUG_UNOPTIMIZED', [(n, 'oracle/lift536', 'lift536', 'FC') for n in list(range(13090, 13100)) + list(range(13101, 13106))], True)]))
FAMILIES.append(('temp_before_call', "Scl_CreateDebugInfo in unoptimized code: an IN_OUT actual staged in a cell past the block's TEMPs, which the call is not passed (L #tv; T LW 16; UC FC 13100); a statement that stores into a declared TEMP of its own before a call the TEMP is no argument of is that statement, not a stage (tmpti17 := inti4; tmpinres := FC20001(..)); the FC and the FB it calls and the FB's instance DB; the FC they call.", [
    ('TEMP_BEFORE_CALL_CALLEES', [(13100, 'oracle/lift536', 'lift536', 'FC'),
                                  (20001, 'oracle/fz1120s1191', 'fz1120s1191', 'FC')], True),
    ('TEMP_BEFORE_CALL_FBS', [(20002, 'oracle/fz1120s1191', 'fz1120s1191', 'FB')], True),
    ('TEMP_BEFORE_CALL_DBS', [(20003, 'oracle/fz1120s1191', 'fz1120s1191')], 'db'),
    ('TEMP_BEFORE_CALL', [(13101, 'oracle/lift536', 'lift536', 'FC')], True),
    ('TEMP_BEFORE_CALL_OWN_STORE', [(20545, 'oracle/fz1120s1191', 'fz1120s1191', 'FC')], True)]))
FAMILIES.append(('staged_folds', "Scl_SetOKFlag in a call's actuals: an actual staged in the cell the call passes is not a statement's store, so a copy of the flag after it may be the next actual's folded function (ia := DINT_TO_INT(dv), rb := INT_TO_REAL(2)), and the staged cell has its formal's type (ia := ix + 1 beside rb := INT_TO_REAL(2)); the FC they call.", [
    ('STAGED_FOLDS_CALLEES', [(13106, 'oracle/lift537', 'lift537', 'FC'), (13114, 'oracle/lift538', 'lift538', 'FC')], True),
    ('STAGED_FOLDS', [(n, 'oracle/lift537', 'lift537', 'FC') for n in range(13107, 13114)] + [(n, 'oracle/lift538', 'lift538', 'FC') for n in (13116, 13118, 13119, 13120)], True)]))
FAMILIES.append(('store_copies', "Scl_SetOKFlag after a store: each conversion without code copies the flag once, the inner ones before the store and the outermost after it, and a further copy after the same store is the next statement's folded function (tw := INT_TO_WORD(ix + 1); tr := INT_TO_REAL(2)); the FC they call.", [
    ('STORE_COPIES_CALLEES', [(13114, 'oracle/lift538', 'lift538', 'FC')], True),
    ('STORE_COPIES', [(13115, 'oracle/lift538', 'lift538', 'FC')] + [(n, 'oracle/lift539', 'lift539', 'FC') for n in (13121, 13125)], True)]))
FAMILIES.append(('conversion_chains', "Scl_SetOKFlag in a chain of conversions: the inner conversion without code copies the flag right after its value, before the store or the outer one's check (WORD_TO_BYTE(INT_TO_WORD(ix + 1)), WORD_TO_INT(INT_TO_WORD(ix * 3)), DWORD_TO_INT(DINT_TO_DWORD(dv + 1)), INT_TO_BYTE(WORD_TO_INT(wv))), the outer one after it. Unoptimized code stores each in an undeclared cell or its variable and copies after that store.", [
    ('CONVERSION_CHAINS', [(n, 'oracle/lift539', 'lift539', 'FC') for n in (13122, 13123, 13124, 13126, 13127, 13128)] + [(n, 'oracle/lift540', 'lift540', 'FC') for n in range(13129, 13137)] + [(n, 'oracle/lift541', 'lift541', 'FC') for n in range(13137, 13145)], True)]))
FAMILIES.append(('compared_recasts', "Scl_SetOKFlag in a comparison: the copy of the flag right after an operand's load is that operand's conversion without code, also where the other operand stays in ACCU1 from its store (tw := wv; IF tw = INT_TO_WORD(ix)), and a folded function whose operand the compiler folds away entirely is refused (tw := SHR(IN := 16#1, N := 3) OR wv).", [
    ('COMPARED_RECASTS', [(n, 'oracle/lift542', 'lift542', 'FC') for n in range(13145, 13153)] + [(n, 'oracle/lift543', 'lift543', 'FC') for n in range(13153, 13160)], True),
    ('FOLDED_AWAY', [(n, 'oracle/lift544', 'lift544', 'FC') for n in range(13160, 13164)], False)]))
FAMILIES.append(('unoptimized_folds', "Scl_SetOKFlag without Scl_OptimizeObjectCode: each folded function's copy of the flag comes right after the prologue, before an operand the code stages in an undeclared cell and loads back (tr := INT_TO_REAL(3) + (tr + tr)); copies apart for one constant are functions of operands the compiler added up and are refused (INT_TO_REAL(3) + (tr + tr) + INT_TO_REAL(4)).", [
    ('UNOPTIMIZED_FOLDS', [(n, 'oracle/lift545', 'lift545', 'FC') for n in (13164, 13165, 13166, 13168, 13169, 13170)], True),
    ('ADDED_UP_FOLDS', [(13167, 'oracle/lift545', 'lift545', 'FC')], False)]))
FAMILIES.append(('shared_folds', "Scl_SetOKFlag: a copy of the flag after a value stored as its own type is the next statement's folded function, also where a loop's exit lands on the value (ow := wv; ox := DINT_TO_DWORD(DINT#5 - DINT#1)); DINT_TO_DWORD folds to a DWORD constant; a template's mask owns the copy after it when unoptimized code stages its result (SHL(IN := SHL(IN := wv, N := 5), N := 2)).", [
    ('SHARED_FOLDS', [(n, 'oracle/lift546', 'lift546', 'FC') for n in (13173, 13174, 13175)] + [(n, 'oracle/lift547', 'lift547', 'FC') for n in range(13176, 13180)], True)]))
FAMILIES.append(('temp_folds', "Scl_SetOKFlag: a whole copy of the flag after a value stored to a TEMP of its own type is the next statement's folded function (tw := wv; tx := DINT_TO_DWORD(DINT#5 - DINT#1)).", [
    ('TEMP_FOLDS', [(n, 'oracle/lift546', 'lift546', 'FC') for n in (13171, 13172)], True)]))
FAMILIES.append(('indexed_folds', "Scl_SetOKFlag: a copy of the flag right after an index scaled to bits is the folded function of the element's value (va[ix] := DINT_TO_INT(DINT#0); WORD_TO_BLOCK_DB(wv).DW[ix] := INT_TO_WORD(-1)), optimized or not; a negative INT keeps its bits in a WORD constant.", [
    ('INDEXED_FOLDS', [(n, 'oracle/lift548', 'lift548', 'FC') for n in range(13180, 13188)] + [(n, 'oracle/lift549', 'lift549', 'FC') for n in range(13188, 13193)], True)]))
FAMILIES.append(('self_logic', "Scl_CreateDebugInfo computes a formal's AND or OR with itself, which the code without it folds: L #wv; L #wv; AW in an FC, with or without parentheses; L #wv; PUSH; AW in an FB for (wv AND wv) only, whose parentheses the lifter keeps; a BOOL's or a global DB word's compiles the same with them or without.", [
    ('SELF_LOGIC', [(n, 'oracle/lift551', 'lift551', 'FC') for n in range(13200, 13206)] + [(n, 'oracle/lift551', 'lift551', 'FB') for n in (13206, 13207)] + [(n, 'oracle/lift554', 'lift554', 'FB') for n in (13227, 13228, 13233, 13234)] + [(n, 'oracle/lift554', 'lift554', 'FC') for n in range(13229, 13233)], True),
    ('SELF_LOGIC_DBS', [(13226, 'oracle/lift554', 'lift554')], 'db')]))
FAMILIES.append(('db_store_folds', "Scl_SetOKFlag: a store to a global DB takes the value's copies of the flag before it (OPN DB; T DBW); a copy after it is the next statement's folded function (DB1.i := DINT_TO_INT(d * DINT#5); tj := DINT_TO_INT(DINT#0)).", [
    ('DB_STORE_FOLDS', [(n, 'oracle/lift552', 'lift552', 'FC') for n in (13209, 13210, 13211, 13212, 13213, 13215)] + [(n, 'oracle/lift552', 'lift552', 'FB') for n in (13214, 13216)], True),
    ('DB_STORE_FOLDS_DBS', [(13208, 'oracle/lift552', 'lift552')], 'db')]))
FAMILIES.append(('self_operations', "Scl_CreateDebugInfo computes a formal's subtraction or XOR with itself, which the code without it folds to 0: L #dv; L #dv; -D, L #dv; PUSH; -D in an optimized FB.", [
    ('SELF_OPERATIONS', [(n, 'oracle/lift557', 'lift557', 'FC') for n in (13251, 13252)] + [(n, 'oracle/lift557', 'lift557', 'FB') for n in (13253, 13254)], True)]))
FAMILIES.append(('pushed_self_comparisons', "Scl_CreateDebugInfo computes a comparison of a value with itself through ACCU2, `L #kv; PUSH; <I` for `kb := kv < kv`, where the code without it compares the value plainly, `L #kv; <I`, or folds the comparison away for `=` and `<>`; every ordered comparison and a REAL one, one twin pair each.", [
    ('PUSHED_SELF', [(n, 'oracle/pr1123g', 'pr1123g', 'FC') for n in range(23371, 23385)], 'unverified')]))
FAMILIES.append(('cleared_landings', "Scl_CreateDebugInfo: the JCN over an IF's RETURN in a CASE's last arm lands on a CLR of its own before the CASE's end; the code without it jumps to the end.", [
    ('CLEARED_LANDINGS', [(n, 'oracle/lift556', 'lift556', 'FC') for n in (13248, 13250)], True)]))
FAMILIES.append(('dead_copies_in', "Scl_CreateDebugInfo: unoptimized code copies a local passed by its own address into the cell of the call's RET_VAL before the call; the code without it has no such copy; the FC they call.", [
    ('DEAD_COPIES_IN_CALLEES', [(13255, 'oracle/lift558', 'lift558', 'FC')], True),
    ('DEAD_COPIES_IN', [(n, 'oracle/lift558', 'lift558', 'FC') for n in (13261,)], True)]))
FAMILIES.append(('staged_left', "Unoptimized code stages an operation's left operand in an undeclared cell and loads it back: a copy of the OK flag right after that store, with a constant loaded after the reload, is the constant's folded function; a conversion of the staged value stages it twice. Its subscript is staged too, and Scl_CreateDebugInfo adds the negated lower bound before the reload.", [
    ('STAGED_LEFT', [(n, 'oracle/lift559', 'lift559', 'FC') for n in range(13263, 13270)], True)]))
FAMILIES.append(('element_store_folds', "A store to an element copies the OK flag for all its value's conversions before the element's address goes to AR1; a copy after the store is the next statement's folded function, and of two copies before an optimized store the first is the inner conversion's.", [
    ('ELEMENT_STORE_FOLDS', [(n, 'oracle/lift560', 'lift560', 'FC') for n in range(13270, 13275)] + [(n, 'oracle/lift561', 'lift561', 'FC') for n in (13275, 13277, 13278, 13279)], True)]))
FAMILIES.append(('double_folds', "A lone SAVE with another after it, right after a store to a TEMP or a TEMP array's element, is the next statement's folded functions, copied where RLO still holds the OK flag.", [
    ('DOUBLE_FOLDS', [(n, 'oracle/lift562', 'lift562', 'FC') for n in range(13280, 13285)], True)]))
FAMILIES.append(('real_kept_zero', "Scl_CreateDebugInfo keeps a REAL product with 0.0 on either side, also of a TEMP that holds a constant, which the optimized code folds without it.", [
    ('REAL_KEPT_ZERO', [(n, 'oracle/lift564', 'lift564', 'FC') for n in (13291, 13292, 13293, 13294, 13296)] + [(n, 'oracle/lift565', 'lift565', 'FC') for n in range(13297, 13301)], True)]))
FAMILIES.append(('logic_folds', "A copy of the OK flag right after a word logic value, with a constant and word logic of the same width next, is the constant's folded function; with arithmetic next it is the value's conversion, and stored as a constant a new statement's fold owns it.", [
    ('LOGIC_FOLDS', [(n, 'oracle/lift567', 'lift567', 'FC') for n in range(13309, 13315)], True),
    # A logic value stored, then a constant stored into an actual's slot: the
    # copy is that constant's fold (pr1123j FC23162's shape, in real blocks).
    ('LOGIC_FOLDS_CALLS', [(21254, 'oracle/fz1121s919', 'fz1121s919', 'FC'),
                           (20501, 'oracle/fz1119n471', 'fz1119n471', 'FC')], False),
    # The global DB the two blocks read through its members, the instance DB
    # they call, and the FB behind it.
    ('LOGIC_FOLDS_DBS', [(20000, 'oracle/fz1121s919', 'fz1121s919'),
                         (20003, 'oracle/fz1121s919', 'fz1121s919')], 'db'),
    ('LOGIC_FOLDS_FBS', [(20002, 'oracle/fz1121s919', 'fz1121s919', 'FB')], True)]))
FAMILIES.append(('arithmetic_folds', "A copy of the OK flag right after an arithmetic value, with a constant and arithmetic on the same type next, is the constant's folded function.", [
    ('ARITHMETIC_FOLDS', [(n, 'oracle/lift568', 'lift568', 'FC') for n in range(13315, 13320)], True)]))
FAMILIES.append(('dead_scratch_folds', "A copy of the OK flag right after a store to a scratch cell no code reads is the next statement's folded function (kidx := FC(..) / DINT_TO_INT(DINT#0)); the FC they call.", [
    ('DEAD_SCRATCH_FOLDS_CALLEES', [(13321, 'oracle/lift569', 'lift569', 'FC')], True),
    ('DEAD_SCRATCH_FOLDS', [(n, 'oracle/lift569', 'lift569', 'FC') for n in (13322, 13324, 13325, 13326)], True)]))
FAMILIES.append(('call_folds', "A copy of the OK flag right after a call, with its result reloaded and a constant next, is the constant's folded function when the result has the constant's type (oi := FC(..) * DINT_TO_INT(DINT#2)) and the result's conversion without code otherwise (oi := WORD_TO_INT(FW(..)) * 2); the FCs they call.", [
    ('CALL_FOLDS_CALLEES', [(13321, 'oracle/lift569', 'lift569', 'FC'), (13327, 'oracle/lift570', 'lift570', 'FC'), (13328, 'oracle/lift570', 'lift570', 'FC')], True),
    ('CALL_FOLDS', [(13323, 'oracle/lift569', 'lift569', 'FC')] + [(n, 'oracle/lift570', 'lift570', 'FC') for n in range(13329, 13335)], True)]))
FAMILIES.append(('dint_divisions', "DINT arithmetic on two constants the compiler keeps, a division or MOD by zero: the left constant in INT's range is typed, DINT#7 / 0, -DINT#2 / 0; an INT one and one past INT's range stay bare.", [
    ('DINT_DIVISIONS', [(n, 'oracle/lift571', 'lift571', 'FC') for n in range(13335, 13341)], True)]))
FAMILIES.append(('int_to_real_fuse', "An implicit widening before DTR in optimized code, `L #i; ITD; DTR`, is the code of INT_TO_REAL(i) and DINT_TO_REAL(i) alike, lifted as INT_TO_REAL; INT_TO_DINT with its SAVE stays.", [
    ('INT_TO_REAL_FUSE', [(n, 'oracle/lift572', 'lift572', 'FC') for n in range(13341, 13346)], True)]))
FAMILIES.append(('staged_db_folds', "A copy of the flag after a store to a global DB: a value staged in a scratch cell, recast there or a call's result has its type, so the copy is the next statement's fold when the store keeps that type.", [
    ('STAGED_DB_FOLDS_CALLEES', [(n, 'oracle/lift573', 'lift573', 'FC') for n in (13348, 13349)], True),
    ('STAGED_DB_FOLDS', [(n, 'oracle/lift573', 'lift573', 'FC') for n in range(13350, 13359)], True),
    ('STAGED_DB_FOLDS_DBS', [(13347, 'oracle/lift573', 'lift573')], 'db')]))
FAMILIES.append(('return_landing_folds', "A RETURN in an IF ends the statement before the landing of its jump, `JCN b; .. BEU; b: CLR; A L 40.1; SAVE; L 0`, so the copy of the flag after the landing is the next statement's fold, optimized or not.", [
    ('RETURN_LANDING_FOLDS', [(n, 'oracle/lift574', 'lift574', 'FC') for n in range(13359, 13369)], True)]))
FAMILIES.append(('shared_first_folds', "A copy of the flag after a store that the next statement's fold owns comes before the operand the code loads first when the source writes the folded constant first, `T #oi; SAVE; L #wa; L #wb; AW; L W#16#A; AW` for `INT_TO_WORD(10) AND (wa AND wb)`; after it, the constant is written last.", [
    ('SHARED_FIRST_FOLDS', [(n, 'oracle/lift575', 'lift575', 'FC') for n in range(13369, 13377)], True)]))
FAMILIES.append(('kept_reloads', "Optimized code with Scl_CreateDebugInfo loads a variable again that ACCU1 still holds after its store, `T #sx; A #bb; A #bc; X #ba; = #bo; L #sx`, so the option is lifted; without it the code uses ACCU1. A STRUCT member is loaded again either way.", [
    ('KEPT_RELOADS', [(n, 'oracle/lift577', 'lift577', 'FB') for n in range(13385, 13393)]
     + [(n, 'oracle/lift578', 'lift578', k) for n, k in ((13393, 'FC'), (13394, 'FC'), (13395, 'FB'), (13396, 'FB'), (13397, 'FC'), (13398, 'FC'), (13399, 'FB'), (13400, 'FB'))], True)]))
FAMILIES.append(('mod_folds', "A copy of the flag after a MOD's overflow check is the fold of the constant loaded next when the operation after it computes in the MOD's type: an INT MOD widens both operands, `ITD; TAK; ITD; TAK; MOD; ..; CLR; A L 0.1; SAVE; L 3; /I`, a DINT MOD takes them as they are.", [
    ('MOD_FOLDS', [(n, 'oracle/lift579', 'lift579', 'FC') for n in range(13401, 13409)]
     + [(n, 'oracle/lift580', 'lift580', 'FC') for n in range(13409, 13412)], True)]))
FAMILIES.append(('self_divisions', "A formal's MOD or division by itself shows Scl_CreateDebugInfo: an FB computes `L #dx; PUSH; MOD` with or without parentheses, an FC `L #dx; L #dx; MOD`; without the option both fold it to `L L#0` or `L L#1`.", [
    ('SELF_DIVISIONS', [(n, 'oracle/lift581', 'lift581', k) for n, k in ((13412, 'FB'), (13413, 'FB'), (13414, 'FC'), (13415, 'FC'), (13416, 'FB'), (13417, 'FB'), (13418, 'FB'), (13419, 'FB'))]
     + [(n, 'oracle/lift582', 'lift582', k) for n, k in ((13420, 'FC'), (13421, 'FC'), (13422, 'FB'))], True)]))
FAMILIES.append(('stacked_landings', "Statements that end together land one CLR each, a CASE in an IF `c: CLR; d: CLR; A L 0.1; SAVE; L 3`, so the copy after them opens the next statement and is its folded function.", [
    ('STACKED_LANDINGS', [(n, 'oracle/lift583', 'lift583', k) for n, k in ((13426, 'FC'), (13427, 'FB'), (13428, 'FC'))]
     + [(n, 'oracle/lift582', 'lift582', 'FC') for n in (13423, 13424, 13425)], True)]))
FAMILIES.append(('nested_while_ends', "An IF with ELSIF before a WHILE that ends the loop's body with another WHILE: the inner WHILE's exit goes straight to the outer head, whose latch `JU` is dead after the inner latch, so that `JU` back to where the IF's THEN jumps is the outer WHILE's latch, not the IF's end.", [
    ('NESTED_WHILE_ENDS', [(n, 'oracle/lift586', 'lift586', k) for n, k in ((13472, 'FC'), (13473, 'FB'), (13474, 'FC'), (13475, 'FB'), (13476, 'FC'), (13477, 'FB'))], True)]))
FAMILIES.append(('temp_self_operations', "A TEMP's AND, XOR, subtraction or MOD with itself shows Scl_CreateDebugInfo: the code computes it, `L #tw; PUSH; AW` optimized, `L #tw; L #tw; AW` not, in an FC and an FB, with or without parentheses; without the option it folds to the TEMP, 0 or DW#16#0.", [
    ('TEMP_SELF_OPERATIONS', [(n, 'oracle/lift585', 'lift585', 'FC' if n < 13456 else 'FB') for n in range(13440, 13472)]
     + [(n, 'oracle/lift584', 'lift584', 'FC') for n in range(13429, 13440)], True)]))
FAMILIES.append(('cleared_heads', "An IF's end before the head of a WHILE or a REPEAT shows Scl_CreateDebugInfo: with the option it lands on a CLR of its own before the head, without it the IF jumps to the head; a CASE's end has the CLR either way, a FOR and a plain end never.", [
    ('CLEARED_HEADS', [(n, 'oracle/lift587', 'lift587', 'FC' if (n - 13478) % 4 < 2 else 'FB') for n in range(13478, 13506)], True)]))
FAMILIES.append(('kept_compared', "A comparison's second operand stays in ACCU1 in an optimized FB with Scl_CreateDebugInfo, which loads it again, `L #sa; L #sb; <>I; JCN A7d0; L #sb; T #sa`; without the option the code stores ACCU1. An FC loads its formals again either way, and the first operand, in ACCU2, is loaded again always.", [
    ('KEPT_COMPARED', [(n, 'oracle/lift591', 'lift591', 'FC' if (n - 13568) % 4 < 2 else 'FB') for n in range(13568, 13592)], True)]))
FAMILIES.append(('stacked_clears', "An IF that ends in a CASE's last branch, in its ELSIF, ELSE or nested in its ELSE, shows Scl_CreateDebugInfo: with the option it lands on a CLR of its own before the CASE's end, without it the IF jumps to that end; an IF in another branch ends there either way.", [
    ('STACKED_CLEARS', [(n, 'oracle/lift592', 'lift592', 'FC' if (n - 13592) % 4 < 2 else 'FB') for n in range(13592, 13616)], True)]))
FAMILIES.append(('compared_trues', "An element's or a member's `= TRUE` stays a comparison with Scl_CreateDebugInfo: the optimized code computes it ahead of a single read and spills the left operand when both are composite, `A #sx[32]; = L 0.2; A #sy[1]; A L 0.2`; without the option, or for a plain variable, it is a single read.", [
    ('COMPARED_TRUES', [(n, 'oracle/lift596', 'lift596', 'FB' if n < 13685 else 'FC') for n in range(13670, 13688)]
     + [(n, 'oracle/lift597', 'lift597', 'FB' if n < 13710 else 'FC') for n in range(13688, 13712)], True)]))
FAMILIES.append(('widened_lasts', "An INT or DINT widened to REAL after a composite other operand of a comparison is the source's implicit widening, `L #ra; L 2.000000e+01; -R; L #ii; ITD; DTR; TAK; <=R` for `ii <= ra - 20.0`; a conversion function runs before the other operand and spills it, and next to a plain variable both load the variable first.", [
    ('WIDENED_LASTS', [(n, 'oracle/lift600', 'lift600', 'FC' if n == 13745 else 'FB') for n in range(13736, 13748)]
     + [(n, 'oracle/lift601', 'lift601', 'FB') for n in range(13748, 13763)], True)]))
FAMILIES.append(('absolute_equalities', "BOOL `<>` and `=` of two absolute bits read each bit twice through the DB opened once, `O(; A DBX [AR1,P#0.0]; AN DIX [AR1,P#0.0]; O; AN DBX [AR1,P#0.0]; A DIX [AR1,P#0.0]; )`; every `OPN` makes a value of its own, so a DB is the same by its number.", [
    ('ABSOLUTE_EQUALITIES', [(n, 'oracle/lift602', 'lift602', 'FB' if n == 13771 else 'FC') for n in range(13765, 13775)], True)]))
FAMILIES.append(('numbered_elsifs', "Without an enclosing IF's `JU` after the chain ELSIF and `ELSE IF` have the same code but not the same labels: the compiler numbers its labels in the order it takes them, seen or not, and the end of an ELSIF chain is named by the last branch's label, taken after the end's, `JCN A7d0; ..; JU A7d2; A7d0: ..; JCN A7d2` with A7d1 unseen, `ELSE IF`'s by the end's, A7d1; a THEN's statements take their labels before the end.", [
    ('NUMBERED_ELSIFS', [(n, 'oracle/lift604', 'lift604', 'FB') for n in range(13785, 13797) if n != 13790] +
    [(n, 'oracle/lift605', 'lift605', 'FB') for n in range(13797, 13813) if n != 13804], True)]))
FAMILIES.append(('spilled_holders', "The compiler spills the RLO when the first operand of an AND or an OR is the variable the RLO holds, also when that variable was just set to a constant: `tb := TRUE; ox := tb; oy := tb AND kx` is `SET; = #tb; = #ox; = L 0.2; A L 0.2; A #kx`, while `TRUE AND kx` is `A #kx`.", [
    ('SPILLED_HOLDERS', [(n, 'oracle/lift606', 'lift606', 'FB') for n in range(13813, 13825)], True)]))
FAMILIES.append(('reset_constants', "A constant a `SET` or `CLR` made is that constant, also where a variable holds it from an earlier store: `qa := FALSE; ..; FC(ka := FALSE)` is `CLR; = #qa; ..; CLR; = L 0.2` unoptimized, and optimized code clears the RLO again for the call when other logic came between; `FC(ka := qa)` is `A #qa; = L 0.2`, and optimized with nothing between, the RLO of the store is passed as it is; the FC they call.", [
    ('RESET_CONSTANTS_CALLEES', [(25480, 'oracle/lift809', 'lift809', 'FC')], True),
    ('RESET_CONSTANTS', [(n, 'oracle/lift809', 'lift809', 'FB') for n in list(range(25481, 25487)) + list(range(25491, 25497))], True)]))
FAMILIES.append(('evaluation_orders', "An FC's inputs: the compiler computes the composite ones first, in the order the source names them, and copies the plain ones, a variable or a constant, after them in the order of the formals; parentheses, `+ 0` or `* 1` leave a variable plain, a conversion without code makes it composite; the FCs they call and their DBs.", [
    ('EVALUATION_ORDERS_CALLEES', [(13826, 'oracle/lift607', 'lift607', 'FC'), (13837, 'oracle/lift608', 'lift608', 'FC')], True),
    ('EVALUATION_ORDERS', [(n, 'oracle/lift607', 'lift607', 'FB') for n in range(13827, 13836)] +
    [(n, 'oracle/lift608', 'lift608', 'FB') for n in range(13838, 13846)], True),
    ('EVALUATION_ORDERS_DBS', [(13825, 'oracle/lift607', 'lift607'), (13836, 'oracle/lift608', 'lift608')], 'db')]))
FAMILIES.append(('absolute_literals', "A bit string constant stored into an INT member of a global DB: SCL folds `WORD_TO_INT(W#16#1)` to `L 1`, so `L W#16#1; T DBW 2` is the DB's absolute word, `DB1.DW[2] := W#16#1`; the DB.", [
    ('ABSOLUTE_LITERALS', [(n, 'oracle/lift609', 'lift609', 'FC') for n in range(13847, 13855)], True),
    ('ABSOLUTE_LITERALS_DBS', [(13846, 'oracle/lift609', 'lift609')], 'db')]))
FAMILIES.append(('absolute_reads', "WORD_TO_INT of a global DB's absolute word where an INT is declared: no code, only the copy of the OK flag, after the store, `L DBW 0; T #n; SAVE; ITD`, or after the load inside an expression, `L DBW 0; SAVE; L 1; +I`; an index the code takes from ACCU1 after a store with INT_TO_WORD is the INT stored, `L #n; T #pw; SAVE; ITD` for `pw := INT_TO_WORD(n); x := a[n]`, and WORD_TO_INT of the word with a second copy, `T #pw; SAVE; SAVE; ITD` for `x := a[WORD_TO_INT(pw)]`; their DBs.", [
    ('ABSOLUTE_READS', [(n, 'oracle/lift612', 'lift612', 'FC') for n in range(13874, 13877)], True),
    ('ABSOLUTE_READS_DBS', [(n, 'oracle/lift612', 'lift612') for n in range(13860, 13863)], 'db'),
    ('REUSED_INDEXES', [(13864, 'oracle/lift610', 'lift610', 'FC')], True),
    ('REUSED_INDEXES_DBS', [(n, 'oracle/lift610', 'lift610') for n in range(13860, 13863)], 'db'),
    ('REUSED_CONVERSIONS', [(n, 'oracle/lift610', 'lift610', 'FC') for n in (13863, 13865, 13866)], True)]))
FAMILIES.append(('stepped_ones', "A BOOL element's step of 1 multiplied shows Scl_CreateDebugInfo, after an added bound, `ITD; L L#-5; +D; L L#1; *D`, after a subtracted one, `ITD; L L#1; -D; L L#1; *D; L L#0; +D`, as the option has it for some lengths of a one-dimensional ARRAY, and after a multi-dimensional ARRAY's constant bit, `L L#7; +D; L L#1; *D`; without the option no BOOL index is multiplied by 1.", [
    ('STEPPED_ONES', [(n, 'oracle/lift613', 'lift613', 'FB') for n in range(951, 959)]
     + [(n, 'oracle/lift614', 'lift614', 'FC' if n in (971, 982) else 'FB') for n in range(964, 983)], True)]))
FAMILIES.append(('member_views', "A BOOL of a WORD ARRAY reached as the member of an ARRAY OF STRUCT AT view under Scl_CreateDebugInfo, `ITD; L L#-1; +D; L L#16; *D; L L#7; +D` with no step of 1 after the bit, is lifted as one, `sw_bits[i].x7` of `sw_bits AT sw : ARRAY[1..6] OF STRUCT x0 : BOOL; ..; x15 : BOOL; END_STRUCT`; a BOOL ARRAY view multiplies the bit by 1 with the option.", [
    ('MEMBER_VIEWS', [(n, 'oracle/lift614', 'lift614', 'FB') for n in range(961, 964)], True)]))
FAMILIES.append(('empty_thens', "An empty THEN before ELSE where IFs end at a loop's end shows as such with Scl_CreateDebugInfo: `ELSIF b THEN ; ELSE` is `JCN A7d5; JU A7d4`, the jump right where the IF ends, while a CONTINUE goes to the step's own label past a `CLR` where the IFs end, `JCN A7d5; JU A7d6; ..; A7d4: CLR; A7d6: L #i`; without the option both compile alike. The option shows by a kept reload, read after the body, or a cleared head.", [
    ('EMPTY_THENS', [(n, 'oracle/lift619', 'lift619', 'FB') for n in range(941, 948)], True)]))
FAMILIES.append(('kept_identity', "Scl_CreateDebugInfo keeps an identity after a computed operand, `+I; L 0; +I`, `L 1.000000e+00; *R`, `L 1; /D`, on INT, DINT and REAL in an FC and an FB, the OK flag set or not; the optimized code folds it without the option (oracle lift620).", [
    ('KEPT_IDENTITY_FCS', [(n, 'oracle/lift621', 'lift621', 'FC') for n in range(1121, 1127)], True),
    ('KEPT_IDENTITY_FBS', [(n, 'oracle/lift621', 'lift621', 'FB') for n in range(1127, 1133)], True)]))
FAMILIES.append(('staged_conversions', "A conversion's operand staged in unoptimized code before a constant owns the OK flag's copy after it, `L DB1.DBD 4; T LD 2; A L 0.1; SAVE; L DW#16#1; L LD 2; XOD` for `16#1 XOR DINT_TO_DWORD(DB1.d)`; a staged variable is never a value of its own. The optimized code loads the constant after the operand.", [
    ('STAGED_CONVERSIONS', [(n, 'oracle/lift622', 'lift622', 'FC') for n in range(1141, 1149)], True),
    ('STAGED_CONVERSIONS_DBS', [(1140, 'oracle/lift622', 'lift622')], 'db')]))
FAMILIES.append(('reused_accu', "Right after `T v` ACCU1 is both `v` and the value stored, and the compiler takes it for either operand: `t := 5; r := t + 5` is `L 5; T #t; PUSH; +I`, with Scl_CreateDebugInfo `L 5; T #t; L #t; +I`; the operand that is not `v` prints as its value, not as `v - v`, which SCL folds without the option.", [
    ('REUSED_ACCU_FCS', [(n, 'oracle/lift623', 'lift623', 'FC') for n in (1151, 1153)], True),
    ('REUSED_ACCU_FBS', [(n, 'oracle/lift623', 'lift623', 'FB') for n in (1152, 1154)], True)]))
FAMILIES.append(('copied_reloads', "A variable loaded and stored into another stays in ACCU1 as the one loaded without Scl_CreateDebugInfo, `L #sa; T #sb; L 7` for `sb := sa; r := sa MOD 7`, a TEMP, a static or an FB's input; with the option it is loaded again (KeptReload), an FC's formal either way.", [
    ('COPIED_RELOAD_FCS', [(n, 'oracle/lift624b', 'lift624', 'FC') for n in (1161, 1163)], True),
    ('COPIED_RELOAD_FBS', [(n, 'oracle/lift624b', 'lift624', 'FB') for n in (1162, 1164)], True)]))
FAMILIES.append(('global_identities', "An identity on a global DB member alone is kept with Scl_CreateDebugInfo, `L DB1170.DBD 4; L L#0; +D` for `DB1170.gdint + DINT#0`, and with `+I`, `+R`, `*D`, inside a conversion too; without the option it folds, as it does on an input either way.", [
    ('GLOBAL_IDENTITY_FCS', [(n, 'oracle/lift625b', 'lift625b', 'FC') for n in (1171, 1173)], True),
    ('GLOBAL_IDENTITY_FBS', [(n, 'oracle/lift625b', 'lift625b', 'FB') for n in (1172, 1174)], True),
    ('GLOBAL_IDENTITY_DBS', [(1170, 'oracle/lift625b', 'lift625b')], 'db')]))
FAMILIES.append(('held_past_copies', "A variable stored stays in ACCU2 past another variable's load and store: without Scl_CreateDebugInfo the code takes it back with TAK, `T #sa; L DB1180.DBD 14; T #w; TAK`, with the option it loads it again (KeptReload); a TEMP, a static, an FB's output; an FC's output is loaded again either way.", [
    ('HELD_PAST_COPY_FCS', [(n, 'oracle/lift626b', 'lift626b', 'FC') for n in (1181, 1183)], True),
    ('HELD_PAST_COPY_FBS', [(n, 'oracle/lift626b', 'lift626b', 'FB') for n in (1182, 1184)], True),
    ('HELD_PAST_COPY_DBS', [(1180, 'oracle/lift626b', 'lift626b')], 'db')]))
FAMILIES.append(('folded_logic', "Scl_SetOKFlag: a copy of the flag after a word logic operation stored as the bit string it is belongs to no conversion but to a function the compiler folded away, `OW; T #outw; SAVE` for `outw := (inwa OR inwb) OR SHR(IN := 16#1, N := 4)`; no text gives it and the block is refused.", [
    ('FOLDED_LOGIC_FCS', [(1191, 'oracle/lift627', 'lift627', 'FC')], False),
    ('FOLDED_LOGIC_FBS', [(1192, 'oracle/lift627', 'lift627', 'FB')], False)]))
FAMILIES.append(('negated_folds', "Scl_SetOKFlag: a negation computes in its type, so a copy of the flag right after it, or after it staged in unoptimized code, is the fold of the constant combined with it, `NEGD; ..; SAVE; L L#2; *D` for `-ind * INT_TO_DINT(2)`; a folded constant stored twice is the second store's as it stands, `SAVE; L 1; T #outi; T #k` for `outi := DINT_TO_INT(DINT#1); FOR k := 1 TO 3`, or the variable ACCU1 still holds.", [
    ('NEGATED_FOLD_FCS', [(n, 'oracle/lift628', 'lift628', 'FC') for n in (1201, 1202, 1205, 1206)], True),
    ('NEGATED_FOLD_FBS', [(n, 'oracle/lift628', 'lift628', 'FB') for n in (1203, 1204)], True)]))
FAMILIES.append(('held_past_checks', "A variable stored is loaded again past a conversion's range check with Scl_CreateDebugInfo or without, as the check pushes ACCU1 into ACCU2: `T #t; L #ind; PUSH; AD DW#16#FFFF8000; ..; T #outw; SAVE; L #t`; past only a copy of the OK flag the code without the option takes it back with TAK, with the option it loads it again (KeptReload).", [
    ('HELD_PAST_CHECK_FCS', [(n, 'oracle/lift629', 'lift629', 'FC') for n in (1211, 1212, 1213, 1214)], True),
    ('HELD_PAST_CHECK_FBS', [(n, 'oracle/lift629', 'lift629', 'FB') for n in (1215, 1216, 1217, 1218)], True)]))
FAMILIES.append(('kept_logic_constants', "Scl_SetOKFlag: a constant a word logic operation combines twice stays in ACCU2, `L DW#16#1; L #ind; AD; SAVE; OD` for `(16#1 AND ind) OR DINT_TO_DWORD(DINT#1)`: the copy of the flag between is the folded function's, which no constant loaded takes, and the block is refused.", [
    ('KEPT_LOGIC_CONSTANT_FCS', [(n, 'oracle/lift630', 'lift630', 'FC') for n in (1221, 1222)], True),
    ('KEPT_LOGIC_CONSTANT_FBS', [(n, 'oracle/lift630', 'lift630', 'FB') for n in (1223, 1224)], True)]))
FAMILIES.append(('folded_after_else', "Optimized: an IF FALSE right after an IF whose ELSE ends in a WHILE keeps the WHILE's exit at its live `JU` over the dead THEN, `JCN A7d3; ..; A7d3: JU A7d4; CLR; ..; BEU; A7d4:`; inside the ELSE the exit is threaded past a dead `JU`.", [
    ('FOLDED_AFTER_ELSE', [(n, 'oracle/lift631', 'lift631', 'FC') for n in range(1231, 1237)], True)]))
FAMILIES.append(('narrowed_recasts', "Unoptimized, Scl_SetOKFlag: a value narrowed by DINT_TO_INT and staged is recast by INT_TO_WORD as the INT it became, `TAK; T LW 2; SAVE; L LW 2; T LW 2; SAVE; L LW 2; T DB1240.DBW 0` for `DB1240.gword := INT_TO_WORD(DINT_TO_INT(ind))`.", [
    ('NARROWED_RECAST_FCS', [(n, 'oracle/lift632', 'lift632', 'FC') for n in (1241, 1242, 1243, 1245)], True),
    ('NARROWED_RECAST_FBS', [(1244, 'oracle/lift632', 'lift632', 'FB')], True),
    ('NARROWED_RECAST_DBS', [(1240, 'oracle/lift632', 'lift632')], 'db')]))
FAMILIES.append(('mod_constant_folds', "Scl_SetOKFlag: an INT MOD widens both operands after a function folded on its constant, `*I; ..; SAVE; L 7; ITD; TAK; ITD; TAK; MOD` for `(t * -5) MOD DINT_TO_INT(DINT#7)`: the copy is the constant's, ABS(7) compiles the same; and the DINT identities on a constant the compiler folds without Scl_CreateDebugInfo, `0 MOD d`, `1 MOD d`, `0 / d`, `0 * d`, `1 * d`, `0 + d`, `d MOD 1`, `d * 0`, while `0 - d` stays.", [
    ('MOD_CONSTANT_FOLDS', [(n, 'oracle/lift633', 'lift633', 'FC') for n in list(range(1251, 1258)) + list(range(1265, 1269))], True)]))
FAMILIES.append(('element_store_copies', "Scl_SetOKFlag: a store to an array element with a constant index takes all its value's copies before it, `+I; CLR; A L 6.1; SAVE; SAVE; T #arr[2]` for `arr[2] := WORD_TO_INT(INT_TO_WORD(t + 1))`, so the copy after it is the next statement's fold, `T #arr[2]; SAVE; L W#16#3` for `w := INT_TO_WORD(3)`; a variable takes its outermost after it. Unoptimized code stages a narrowed value and copies before the reload, `TAK; T LW 34; SAVE; L LW 34; T #arr[2]`.", [
    ('ELEMENT_STORE_COPIES', [(n, 'oracle/lift633', 'lift633', 'FC') for n in range(1261, 1265)]
     + [(n, 'oracle/lift633c', 'lift633c', 'FC') for n in range(1311, 1317)], True)]))
FAMILIES.append(('compared_reloads', "Scl_CreateDebugInfo: a local loaded last for a comparison is loaded again for the next operation, `L #a; L #sx; >I; = #q; L #sx; L 1; TAK; ==I` for `q := a > sx; CASE sx OF 1: ..`; without it `L 1; TAK; ==I`. An FC's formal is loaded again either way.", [
    ('COMPARED_RELOAD_FCS', [(n, 'oracle/lift633c', 'lift633c', 'FC') for n in range(1291, 1299)], True),
    ('COMPARED_RELOAD_FBS', [(n, 'oracle/lift633c', 'lift633c', 'FB') for n in (1301, 1302)], True)]))
FAMILIES.append(('kept_dint_identities', "Scl_CreateDebugInfo keeps the DINT remainders and quotients of a constant the compiler folds without it, `L L#0; L #s; MOD` for `0 MOD s`, `L L#1; L #s; MOD` for `1 MOD s`, `L L#0; L #s; /D` for `0 / s`, of a static, a TEMP, an input or a DB member, optimized or not; without it each folds, `0 MOD s` to `L L#0`, `1 MOD s` to `L L#1`.", [
    ('FOLDED_DINT_IDENTITY_FBS', [(n, 'oracle/lift634', 'lift634', 'FB') for n in (1281, 1282, 1283)], True),
    ('FOLDED_DINT_IDENTITY_FCS', [(1284, 'oracle/lift634', 'lift634', 'FC')], True),
    ('FOLDED_DINT_IDENTITY_DBS', [(1280, 'oracle/lift634', 'lift634')], 'db'),
    ('KEPT_DINT_IDENTITY_FBS', [(n, 'oracle/lift634b', 'lift634b', 'FB') for n in range(1285, 1289)], True),
    ('KEPT_DINT_IDENTITY_DBS', [(1280, 'oracle/lift634b', 'lift634b')], 'db')]))
FAMILIES.append(('narrowed_actuals', "Scl_SetOKFlag: the copy of the flag after an actual narrowed by DINT_TO_INT and staged in its call slot is the narrowing's, `TAK; T LW 10; CLR; A L 8.1; SAVE; L 1.500000e+00` for `FC1391(a := DINT_TO_INT(d), b := 1.5 / r, ..)`, not the next actual's constant folded; the narrowed variable loaded and staged right before the call it is also passed to, `L #d; T LW 10; UC FC 1391` for `FC1391(a := DINT_TO_INT(d), o := d, ..)`, tells no Scl_CreateDebugInfo.", [
    ('NARROWED_ACTUAL_CALLEES', [(1391, 'oracle/lift639', 'lift639', 'FC')], True),
    ('NARROWED_ACTUAL_COPIES', [(n, 'oracle/lift639', 'lift639', 'FC') for n in range(1392, 1400)], True),
    ('NARROWED_ACTUAL_DEBUG', [(n, 'oracle/lift640', 'lift640', 'FC') for n in range(1401, 1405)]
     + [(n, 'oracle/lift641', 'lift641', 'FC') for n in range(1405, 1409)], True)]))
FAMILIES.append(('converted_reloads', "Scl_CreateDebugInfo: a variable stored and still in ACCU2 past another's load, conversions of ACCU1 alone (ITD, DTR, NEGI) and store is loaded again only with the option, `T #t; L #x; ITD; T #w; L #t; L 8; >I` for `w := INT_TO_DINT(x); q := t > 8`, `TAK` without. After an UNTIL or a WHILE the variable is loaded again either way.", [
    ('CONVERTED_RELOAD_FCS', [(n, 'oracle/lift637', 'lift637', 'FC') for n in (1361, 1362, 1365, 1366, 1369, 1370, 1373, 1374)], True),
    ('CONVERTED_RELOAD_FBS', [(n, 'oracle/lift637', 'lift637', 'FB') for n in (1363, 1364, 1367, 1368, 1371, 1372, 1375, 1376)], True),
    ('UNTIL_RELOAD_FCS', [(n, 'oracle/lift636', 'lift636', 'FC') for n in range(1321, 1353) if (n - 1321) % 4 < 2], True),
    ('UNTIL_RELOAD_FBS', [(n, 'oracle/lift636', 'lift636', 'FB') for n in range(1321, 1353) if (n - 1321) % 4 >= 2], True)]))
FAMILIES.append(('folded_case_exits', "A folded `IF FALSE THEN EXIT` in a WHILE that is the only arm of a CASE without ELSE: the dead `JU` of its EXIT leads where the arm ends, `JU A7d5; JU A7d0; A7d5:`, but the WHILE's latch goes on to the arm's start, so the arm ends after it.", [
    ('FOLDED_CASE_EXITS', [(n, 'oracle/lift638', 'lift638', 'FC') for n in range(1381, 1388)], True)]))
FAMILIES.append(('spilled_call_operands', "In an FB the save of AR2 before an FC call may come before the operand left of the call is staged, `TAR2 LD 14; TAK; T LW 18; TAK; UC FC 1451` for `st := (n MOD 2) + FC1451(..)`: a spill that misses the four bytes of the save belongs to the call's operands.", [
    ('SPILLED_CALL_CALLEES', [(1451, 'oracle/lift646', 'lift646', 'FC')], True),
    ('SPILLED_CALL_OPERANDS', [(n, 'oracle/lift646', 'lift646', 'FB') for n in range(1452, 1457)], True)]))
FAMILIES.append(('staged_shifts', "Scl_SetOKFlag without optimization: a shift ends at its own label and stages its word there, `I009: T LW 10; CLR; A L 8.1; SAVE; L LW 10; T DB1450.DBW 0`, so the copy of the flag after it is the shift's.", [
    ('STAGED_SHIFT_DBS', [(1450, 'oracle/lift646', 'lift646')], 'db'),
    ('STAGED_SHIFT_FBS', [(1461, 'oracle/lift646', 'lift646', 'FB')], True),
    ('STAGED_SHIFT_FCS', [(n, 'oracle/lift646', 'lift646', 'FC') for n in range(1462, 1468)], True)]))
FAMILIES.append(('held_logic_operands', "A BOOL variable holding a constant is an operand of NOT, AND, OR and XOR by its name: SCL folds `ab := TRUE; cb := NOT ab XOR NOT x` to the constant only where the variable is assigned, not where it is read.", [
    ('HELD_LOGIC_OPERANDS', [(n, 'oracle/lift644', 'lift644', 'FC') for n in range(1421, 1430)], True)]))
FAMILIES.append(('reloaded_call_results', "Scl_CreateDebugInfo: the RET_VAL of a call stored to a TEMP is loaded again right after the call, `UC FC 1411; L #t`, and an actual is loaded again before its staged cell even when a DB is opened between, `L #t; L LD 36; OPN DB 1450; T DBD 4`.", [
    ('RELOADED_RESULT_CALLEES', [(1411, 'oracle/lift644', 'lift644', 'FC')], True),
    ('RELOADED_RESULTS', [(n, 'oracle/lift644', 'lift644', 'FC') for n in (1412, 1413, 1414, 1415, 1416, 1420)]
     + [(n, 'oracle/lift644', 'lift644', 'FB') for n in (1417, 1418)], True),
    ('RELOADED_DB_CALLEES', [(1451, 'oracle/lift646', 'lift646', 'FC')], True),
    ('RELOADED_DB_DBS', [(1450, 'oracle/lift646', 'lift646')], 'db'),
    ('RELOADED_DB_RESULTS', [(n, 'oracle/lift646', 'lift646', 'FC') for n in (1471, 1472, 1474)]
     + [(1473, 'oracle/lift646', 'lift646', 'FB')], True)]))
FAMILIES.append(('spilled_kept_zero', "Scl_CreateDebugInfo keeps the zero of `ABS(n) MOD (0 * n)` in ACCU2 while the operand before it is spilled, `L 0; TAK; T LW 2; TAK; L #n; *I`; without the option it is `L 0`.", [
    ('SPILLED_KEPT_ZERO', [(n, 'oracle/lift648', 'lift648', 'FC') for n in range(1481, 1489)], True)]))
FAMILIES.append(('threaded_folded_ifs', "Two IFs folded to FALSE in a row: the first one's THEN `JU` is threaded past the second's to its ELSE, and the first one's ELSE ends at the second's `JU` over its dead THEN, also with `IF b THEN RETURN` in the ELSE, in a FOR, a WHILE and at the top level.", [
    ('THREADED_FOLDED_IFS', [(n, 'oracle/lift649b', 'lift649b', 'FC') for n in range(1491, 1499)]
     + [(n, 'oracle/lift650', 'lift650', 'FC') for n in range(1501, 1509)], True)]))
FAMILIES.append(('negative_kept_zero', "Scl_CreateDebugInfo keeps a product with a negative zero, `(-0.5 * ra) * 0.0` reassociated to `L -0.000000e+00; L #ra; *R`; without the option it is `L 0.000000e+00`.", [
    ('NEGATIVE_KEPT_ZERO', [(n, 'oracle/lift651', 'lift651', 'FC') for n in list(range(1531, 1540)) + [1541, 1542, 1543]], True)]))
FAMILIES.append(('held_function_operands', "A variable holding a constant is the operand of SHL, SHR, ROL, NOT, ABS, SQRT and the minus by its name, and so the count of a shift: SCL folds `SHL(IN := 16#F0F0, N := 4)` to `L W#16#F00`.", [
    ('HELD_FUNCTION_OPERANDS', [(1561, 'oracle/lift652', 'lift652', 'FB')]
     + [(n, 'oracle/lift652', 'lift652', 'FC') for n in range(1562, 1575)], True)]))
FAMILIES.append(('held_compared_conversions', "Scl_SetOKFlag: a sum stored to a variable and compared with `INT_TO_REAL(ia)` right after keeps the function, `T #tr; L #ia; ITD; DTR; CLR; A L 8.1; SAVE; <R`; the implicit `tr < ia` has no copy of the flag.", [
    ('HELD_COMPARED_CONVERSIONS', [(n, 'oracle/lift652', 'lift652', 'FC') for n in (1551, 1552, 1553, 1554, 1555, 1557)]
     + [(1556, 'oracle/lift652', 'lift652', 'FB')], True)]))
FAMILIES.append(('folded_loop_elsif', "An ELSIF folded to FALSE at the end of a loop's body: its `JU` and the JCN before it go back to the head, past the dead latch, `JU A7d3; JU A7d0; L #ia; T #iy; A7d3: JU A7d0`; nested in an IF the outer JCN goes there too.", [
    ('FOLDED_LOOP_ELSIF', [(n, 'oracle/lift653', 'lift653', 'FC') for n in list(range(1581, 1589)) + list(range(1591, 1599))], True)]))
FAMILIES.append(('staged_index_folds', "Scl_SetOKFlag: a folded function's copy of the flag before an element's index, `A L 20.1; SAVE; L #ki; ITD; L L#1; -D; ..; LAR1`, is the constant's after it; unoptimized code stages the index, `T LD 22; L LD 22; ..; T LD 22; LAR1 LD 22`.", [
    ('STAGED_INDEX_FOLDS', [(n, 'oracle/lift653', 'lift653', 'FC') for n in range(1611, 1627)], True)]))
FAMILIES.append(('dead_checked_index', "Scl_MonitorArrayLimits keeps the checked index of an element whose value the compiler folded away, `0 MOD av[ki]`, `av[ki] MOD 1`: no `LAR1` follows, and the 0 stored after it lifts as `av[ki] * 0 + 0`, the one array of those bounds named, which SCL compiles reliably; without the option it lifts as the constant. `0 * arv[ixi]` and `arv[ixi] * 0` are the same code (FB14900, FB14902), as are `av[ki] MOD 1` and `arv[ixi] * 0` (FC1654, FC23403), and in an FC `arv[ixi] * 0 + 0`, `0 + arv[ixi] * 0`, `arv[ixi] * 0 - 0` and `0 * arv[ixi] + 0` (pr1123s). An array of the instance gets its address after the store for `arv[ixi] * 0`, which lifts as `arv[ixi] * 0`, before it for `arv[ixi] * 0 + 0` (FB23629, FB23630). A WHILE's body stores that pointer in a cell nothing reads before the loop's `JU`, `TAK; TAR2; +D; T LD 2; JU A7d0` (FB25127).", [
    ('DEAD_CHECKED_INDEX', [(n, 'oracle/lift653', 'lift653', 'FC') for n in (1656, 1657, 1658)]
     + [(n, 'oracle/lift680', 'lift680', 'FB') for n in (14901, 14907)], True),
    ('DEAD_CHECKED_INDEX_FOLDED', [(n, 'oracle/lift653', 'lift653', 'FC') for n in (1654, 1661)]
     + [(n, 'oracle/lift680', 'lift680', 'FB') for n in (14900, 14902)]
     + [(n, 'oracle/pr1123l', 'night/req/t6d-2/src', 'FC') for n in (23403, 23404, 23405)]
     + [(23625, 'oracle/pr1123p', 'night/req/ca1/src', 'FB'), (23635, 'oracle/pr1123p', 'night/req/ca1/src', 'FC'),
        (23627, 'oracle/pr1123p', 'night/req/ca1/src', 'FC')]
     + [(n, 'oracle/pr1123s', 'night/req/ca1b/src', 'FC') for n in (23621, 23622, 23623, 23624, 23626, 23627, 23628, 23632, 23633)]
     + [(n, 'oracle/pr1123s', 'night/req/ca1b/src', 'FB') for n in (23629, 23630, 23631)]
     + [(25127, 'oracle/lift808', 'lift808', 'FB')], 'unverified')]))
FAMILIES.append(('staged_element_order', "Scl_OptimizeObjectCode:='n': an element staged for its conversion is loaded where the source has it, `T LW 22; L #wa; L LW 22; OW` for `wa OR INT_TO_WORD(av[ki])`.", [
    ('STAGED_ELEMENT_ORDER', [(n, 'oracle/lift653', 'lift653', 'FC') for n in (1631, 1632, 1633, 1634, 1636, 1637)], True)]))
FAMILIES.append(('kept_case_selector', "A CASE selector kept in the accumulators past another statement, `T #st; L #ra; NEGR; T #tq; TAK; L 4; TAK; ==I; T LW 22`, compared again from its cell.", [
    ('KEPT_CASE_SELECTOR', [(n, 'oracle/lift653', 'lift653', 'FB') for n in range(1601, 1606)], True)]))
FAMILIES.append(('restaged_actuals', "Scl_CreateDebugInfo without optimisation stores an output's actual after the call in a cell nothing reads, `L #td; T LD 36`.", [
    ('RESTAGED_ACTUAL_FCS', [(n, 'oracle/lift653', 'lift653', 'FC') for n in (1600, 1643, 1644, 1648, 1649)], True),
    ('RESTAGED_ACTUAL_FBS', [(n, 'oracle/lift653', 'lift653', 'FB') for n in (1641, 1642, 1645, 1646, 1647, 1650)], True)]))
FAMILIES.append(('kept_constant_logic', "Scl_CreateDebugInfo keeps the word logic of a constant, folded or not, after a computed operand, `L #a; L #b; AD; L DW#16#0; OD` for `(a AND b) OR DW#16#0`, unoptimised with the operand staged, `AD; T LD 2; L LD 2; L DW#16#0; OD`; without the option the constant drops out, and after a variable it drops out either way, `L #a; T #y` for `a OR (16#FFFF AND DW#16#10000)`.", [
    ('KEPT_CONSTANT_LOGIC', [(n, 'oracle/lift654', 'lift654', 'FC') for n in range(1671, 1687)], True)]))
FAMILIES.append(('logic_identities', "Scl_CreateDebugInfo keeps an identity after a computed operand that the compiler folds without it: OR and XOR with 0, AND with all ones, `+ 0`, `* 1`, `- DINT#0`, `* 1.0` and the INT `0 MOD x`, widened to DINT for its sign, `L 0; L #ia; ITD; TAK; ITD; TAK; MOD`. Unoptimised code stages the computed operand first, `T LW 2; L LW 2`.", [
    ('LOGIC_IDENTITIES', [(n, 'oracle/lift655', 'lift655', 'FC') for n in range(14001, 14057)], True)]))
FAMILIES.append(('converted_shared_copies', "Scl_SetOKFlag: the copy of the flag after a conversion stored to a wider variable is the conversion's, `ITD; SAVE; T #sdw; SAVE` for `sdw := DINT_TO_DWORD(INT_TO_DINT(ia))`; a constant converted and folded away in a logic operation leaves a copy that names no function, and the block is refused.", [
    ('CONVERTED_SHARED_COPIES', [(n, 'oracle/lift656', 'lift656', 'FB') for n in (14061, 14062, 14063, 14064, 14065, 14067, 14068, 14069, 14070, 14071)], True),
    ('CONVERTED_SHARED_COPIES_REFUSED', [(n, 'oracle/lift656', 'lift656', 'FB') for n in (14066, 14072)], True)]))
FAMILIES.append(('reused_rlo', "Right after `= v` the RLO is both `v` and the value assigned: optimized code without Scl_CreateDebugInfo in an FB takes it for the input it came from, `A #xa; = #xq; L #wa; T #wt; = L 2.2; A L 2.2; A #xq; O #xq` for `xq := xa; wt := wa; xq := xq OR (xa AND xq)`, which is no `xq AND xq`.", [
    ('REUSED_RLO_FCS', [(n, 'oracle/lift657', 'lift657', 'FC') for n in range(14081, 14097)], True),
    # FB14098 and FB14102, the same with Scl_CreateDebugInfo, load `A #xa` again
    # where the code without it takes the RLO: in reloaded_bits
    ('REUSED_RLO_FBS', [(n, 'oracle/lift657', 'lift657', 'FB') for n in (14097, 14099, 14100, 14101, 14103, 14104)], True)]))
os.makedirs(f'{OUT}/probes', exist_ok=True)
with open(f'{OUT}/probes.rs', 'w') as root:
    root.write(wrap('Our own probes, generated by gen_tests.py from the oracle runs: code, '
                    'interface record, declaration text and source, one module per family.'))
    root.write('\n')
    for name, _, _ in FAMILIES:
        root.write(f'mod {name};\n')
    root.write('\n')
    for name, _, _ in FAMILIES:
        root.write(f'pub(super) use {name}::*;\n')
FAMILIES.append(('compared_equalities', "A BOOL `<>` of a variable and a comparison spills the comparison and checks the operands in the source's order, `>R; = L 0.2; CLR; O(; A #ba; AN L 0.2; O; AN #ba; A L 0.2; )`; XOR checks it as it is.", [
    ('COMPARED_EQUALITIES', [(n, 'oracle/lift593', 'lift593', 'FC') for n in range(13621, 13626)], True)]))
FAMILIES.append(('reloaded_bits', "An optimized FB with Scl_CreateDebugInfo reads a bit it assigned again for the next statement, `A #xa; = #xq; L #wa; T #wt; A #xa`, where the code without the option spills the RLO and reuses it, `= L 2.2; A L 2.2`; a combination is read again either way. The read also follows accumulator-only instructions, an `OPN` that sets the DB register only among them, and a `NOT` that ends the combination negated, `A #sa; A #sb; NOT; = #tb; A #tb`; a statement of its own between the store and the read leaves the RLO occupied, so the bit is read back under either option, `NOT; = #tb; A #ia; = #sb; A #ib; A #tb; JCN`.", [
    ('RELOADED_BITS', [(n, 'oracle/lift658', 'lift658', 'FB') for n in range(14111, 14125)]
     + [(n, 'oracle/lift657', 'lift657', 'FB') for n in (14098, 14102)]
     + [(n, 'oracle/lift747', 'lift747', 'FC' if n == 17208 else 'FB') for n in (17207, 17208)], True),
    ('REREAD_EITHER_WAY', [(n, 'oracle/lift747', 'lift747', 'FB') for n in (17201, 17205)], True)]))
FAMILIES.append(('kept_one_mods', "Scl_CreateDebugInfo keeps `1 MOD x` of an INT widened, `L 1; L #ia; ITD; TAK; ITD; TAK; MOD`, as `0 MOD x`; without it the compiler folds it to 1.", [
    ('KEPT_ONE_MODS', [(n, 'oracle/lift659', 'lift659', 'FC') for n in range(14131, 14135)], True)]))
FAMILIES.append(('repeat_exits', "With Scl_CreateDebugInfo an EXIT out of a REPEAT that ends a WHILE's body stays at the REPEAT's exit, `JU A7d4; .. A7d4: JU A7d0`; without it it goes on to the WHILE's head.", [
    ('REPEAT_EXITS', [(n, 'oracle/lift660', 'lift660', 'FC') for n in range(14141, 14145)]
     + [(n, 'oracle/lift660', 'lift660', 'FB') for n in range(14145, 14149)], True)]))
FAMILIES.append(('narrowed_reuses', "A narrowing's store leaves the whole value in ACCU1, and the next statement goes on with it, `L #dv; T #nv; L #kv; +D` for `nv := DINT_TO_INT(dv); dv := (kv + dv) - dv`, `L #dw; T #wn; L #wv; OD` for DWORD_TO_WORD.", [
    ('NARROWED_REUSES', [(n, 'oracle/lift661', 'lift661', k) for n, k in
                         ((14151, 'FC'), (14152, 'FC'), (14153, 'FB'), (14154, 'FB'), (14155, 'FC'), (14156, 'FB'))], True)]))
FAMILIES.append(('stored_bound_saves', "Scl_MonitorArrayLimits: the end's `SAVE` copies the flag the last bounds check stored, whether the check ends with its `TAK` or, where the element is read for the next one, with the store alone.", [
    ('STORED_BOUND_SAVES', [(n, 'oracle/lift661', 'lift661', k) for n, k in
                            ((14157, 'FC'), (14158, 'FB'), (14159, 'FC'), (14160, 'FB'), (14161, 'FC'))], True)]))
FAMILIES.append(('restaged_conversions', "Without Scl_OptimizeObjectCode a conversion without code of a conversion's result stages it, `L LW [AR1,P#8.0]; T LW 26; L LW 26; T #iy` for `iy := WORD_TO_INT(INT_TO_WORD(av[ki]))`, and stages it again where an operation takes it, `T LW 26; L LW 26; T LW 26; L #ia; L LW 26; +I`; one conversion of a load stores it at once.", [
    ('RESTAGED_CONVERSIONS', [(n, 'oracle/lift662', 'lift662', 'FC') for n in range(14171, 14191)], True)]))
FAMILIES.append(('dead_branch_checks', "Scl_MonitorArrayLimits: a branch whose condition SCL folds to FALSE stays behind a `JU`, its subscripts checked as anywhere else, with the /FC of its place.", [
    ('DEAD_BRANCH_CHECKS', [(n, 'oracle/lift665', 'lift665', 'FC' if n < 14249 else 'FB') for n in range(14245, 14253)], True)]))
FAMILIES.append(('absorbing_constants', "Scl_CreateDebugInfo keeps a quotient of a constant 0 and a word logic with the constant that decides it, `L 0; L #ia; /I`, `L W#16#0; AW`, `L W#16#FFFF; OW`, optimized or not; without it the compiler folds them to the constant.", [
    ('ABSORBING_CONSTANTS', [(n, 'oracle/lift663', 'lift663', 'FC') for n in range(14191, 14221)]
     + [(n, 'oracle/lift664', 'lift664', 'FC') for n in range(14221, 14245)], True)]))
FAMILIES.append(('ended_scalings', "Scl_SetOKFlag: a narrowed product's copy after its store stays the statement's own, though a template's `LAR1` of a later statement follows; a condition's `JCN` or the block's end ends the statement first.", [
    ('ENDED_SCALINGS', [(n, 'oracle/lift666', 'lift666', 'FC' if (n - 14262) % 8 < 4 else 'FB') for n in range(14262, 14286)], True)]))
FAMILIES.append(('char_byte_time', "A CHAR, BYTE or TIME goes through conversions without code: a BYTE compared with a CHAR's CHAR_TO_BYTE, a CHAR masked at a word as its CHAR_TO_INT, two conversions in a row through DINT, INT or CHAR, and unoptimized code staging a value for the type of the variable or the TIME arithmetic it goes to, `MOD; T LD 42; L LD 42; T LD 42; L LD 42; T #st` for `st := DINT_TO_TIME(dv MOD kv)`.", [
    ('CHAR_BYTE_TIME', [(n, 'oracle/lift667b', 'lift667b', 'FC') for n in range(14286, 14292)]
     + [(n, 'oracle/lift667', 'lift667', 'FB') for n in range(14292, 14297)], True)]))
FAMILIES.append(('timed_operands', "A DINT variable added to or subtracted from a TIME variable: the compiler loads the operand it converts first, `L #dv; L #tv; -D` for `DINT_TO_TIME(dv) - tv`, `L #tv; L #dv; TAK; -D` for `DINT_TO_TIME(dv - TIME_TO_DINT(tv))`; unoptimized code stages it. An operand that is not a variable goes first anyway.", [
    ('TIMED_OPERANDS', [(n, 'oracle/lift668', 'lift668', 'FC') for n in range(14298, 14322)]
     + [(14297, 'oracle/lift667', 'lift667', 'FB')]
     + [(n, 'oracle/lift671', 'lift671', 'FC') for n in range(14347, 14359)], True)]))
FAMILIES.append(('masked_reloads', "A variable stored, kept in ACCU2 past a load masked with a constant and its store, is loaded again only with Scl_CreateDebugInfo: `T #cnt; L #bsrc; AD DW#16#FF; T #chv; L #cnt` with the option, `T #chv; TAK` without.", [
    ('MASKED_RELOADS', [(14343, 'oracle/lift671', 'lift671', 'FB'), (14344, 'oracle/lift671', 'lift671', 'FB'),
                        (14345, 'oracle/lift671', 'lift671', 'FC'), (14346, 'oracle/lift671', 'lift671', 'FC')], True)]))
FAMILIES.append(('bool_and_blockdb_masks', "A BOOL loaded as 0 or 1 and a BLOCK_DB's number are both a word, so Scl_SetOKFlag's `AD DW#16#FFFF` over the template is BOOL_TO_WORD or BLOCK_DB_TO_WORD widened: `on := WORD_TO_DINT(BOOL_TO_WORD(xv))` is `A #xv; JC ..; L W#16#0/1; ..; SAVE; AD DW#16#FFFF; T #on`, and the same at `Scl_OptimizeObjectCode:='n'` stages the template in a word first (`L LW 2; AD DW#16#FFFF; T LD 2`), which the WORD arm already widens (oracle pr1123u FC23663 against its `opt=n` twin FC23683; FC23661 and FC23681 for the BLOCK_DB).", [
    ('BOOL_AND_BLOCKDB_MASKS', [(n, 'oracle/pr1123u', 'night/req/rg3/src', 'FC') for n in (23661, 23663, 23681, 23683)], True)]))

FAMILIES.append(('worded', "Scl_SetOKFlag masks a DINT or DWORD narrowed to WORD with `PUSH; AD DW#16#FFFF0000; TAK; JZ b`, to BYTE with `DW#16#FFFFFF00`: `WORD_TO_INT(DINT_TO_WORD(dv))` stores what `DINT_TO_INT(dv)` checks the range of, and DWORD_TO_INT masks as DWORD_TO_WORD does.", [
    ('WORDED', [(n, 'oracle/lift669b', 'lift669b', 'FC') for n in range(14322, 14340)], True)]))
FAMILIES.append(('if_ends_on_jumps', "Scl_CreateDebugInfo: an IF ending in a CASE's last branch or ELSE, or a CASE ending in a THEN with ELSE or ELSIF, lands its end on a CLR and a forward JU of its own, `A7d4: CLR; A7d1: JU A7d5`; without the option the IF ends on `JCN A7d1`.", [
    ('IF_ENDS_ON_JUMPS', [(n, 'oracle/lift672', 'lift672', 'FC') for n in (14360, 14361, 14364, 14365, 14368, 14369)]
     + [(n, 'oracle/lift672', 'lift672', 'FB') for n in (14362, 14363, 14366, 14367, 14370, 14371)], True)]))
FAMILIES.append(('reloads_past_db_bits', "Scl_CreateDebugInfo: a variable stored and kept past a global DB's bit assignment is loaded again, `T #cnt; OPN DB 14379; A DBX 0.1; = DBX 0.0; L #cnt`; without the option it is not.", [
    ('RELOADS_PAST_DB_BITS_DBS', [(14379, 'oracle/lift672', 'lift672')], 'db'),
    ('RELOADS_PAST_DB_BITS', [(n, 'oracle/lift672', 'lift672', 'FC') for n in range(14380, 14384)]
     + [(n, 'oracle/lift672', 'lift672', 'FB') for n in range(14384, 14388)], True)]))
FAMILIES.append(('time_products', "Scl_SetOKFlag: a TIME variable's TIME_TO_DINT multiplied by a DINT copies the flag before the other operand, `L #tva; SAVE; L #dva; *D` for either order, `TIME_TO_DINT(tva * dva)` after the store; unoptimized code stages the TIME, `T LD 2; A L 0.1; SAVE`.", [
    ('TIME_PRODUCTS', [(n, 'oracle/lift672', 'lift672', 'FC') for n in range(14390, 14405)], True)]))
FAMILIES.append(('char_masks', "BYTE_TO_CHAR and BYTE_TO_WORD mask with `AD DW#16#FF`, CHAR_TO_BYTE has no code: `BYTE_TO_CHAR(CHAR_TO_BYTE(c))` is `L #c; AD DW#16#FF`, with Scl_SetOKFlag `L #c; SAVE; AD DW#16#FF; T #cya; SAVE`; `CHAR_TO_INT(BYTE_TO_CHAR(b))` copies the flag between mask and store.", [
    ('CHAR_MASKS', [(n, 'oracle/lift672', 'lift672', 'FC') for n in range(14410, 14424)], True)]))
FAMILIES.append(('eno_after_copies', "Scl_SetOKFlag: the end saves the flag as ENO bare, `T #odw; SAVE; BE`, where the RLO still holds it from a function's copy, `L #idw; RLD 4; SAVE` for ROL, SHL or SHR in a word logic expression; after another statement `CLR; A L 0.1; SAVE`.", [
    ('ENO_AFTER_COPIES', [(n, 'oracle/lift673', 'lift673', 'FC') for n in range(14431, 14439)], True)]))
FAMILIES.append(('rounded_constants', "A DINT constant past an INT that a folded function copies the OK flag for is ROUND's of a REAL: `ROUND(-100000.0)` and `-DINT#1000 * ROUND(100.0)` are both `SAVE; L L#-100000`; within an INT it is INT_TO_DINT's.", [
    ('ROUNDED_CONSTANTS', [(n, 'oracle/lift673', 'lift673', 'FC') for n in (14440, 14441, 14443, 14444, 14446, 14447)], True)]))
FAMILIES.append(('passed_identities', "Scl_CreateDebugInfo keeps a variable's identity operation passed to a call, `L #inst.o; L 1; *I; T #inst.a; +AR2 P#6.0; UC FB 14430`; assigned, `oia := iia * 1` and `oia := iia + 0` are `L #iia; T #oia` either way.", [
    ('PASSED_IDENTITY_CALLEES', [(14430, 'oracle/lift673', 'lift673', 'FB')], True),
    ('PASSED_IDENTITIES', [(n, 'oracle/lift673', 'lift673', 'FB') for n in range(14450, 14466)], True)]))
FAMILIES.append(('staged_char_masks', "A BYTE's mask under a word's, `AD DW#16#FF; AW W#16#FF`, is WORD_TO_BYTE of its BYTE_TO_WORD; CHAR_TO_INT(BYTE_TO_CHAR(b)) into a STRUCT member stages the CHAR in a byte, `T LB 5; L LB 5; T LW 6`, unoptimized, and copies the OK flag twice before the store, `AD DW#16#FF; SAVE; SAVE; T #rec.mint`, optimized.", [
    ('STAGED_CHAR_MASKS', [(n, 'oracle/lift674', 'lift674', 'FC') for n in range(14470, 14485)], True)]))
FAMILIES.append(('swapped_times', "Scl_CreateDebugInfo swaps the accumulators back and forth after a TIME that TIME_TO_DINT converts as the right operand of a computed DINT, `L #dia; L L#1; -D; L #tia; TAK; TAK; -D` for `(dia - DINT#1) - TIME_TO_DINT(tia)`; without the option the code is that of `TIME_TO_DINT(DINT_TO_TIME(dia - 1) - tia)`.", [
    ('SWAPPED_TIMES', [(n, 'oracle/lift675', 'lift675', 'FC') for n in range(14490, 14526)], True)]))
FAMILIES.append(('landed_conversions', "A jump lands on the first of the steps one instruction became: `A7d0: L #tia; CLR; A L 0.1; SAVE` for a CASE's or an IF's `ELSE ina := DINT_TO_INT(TIME_TO_DINT(tia))` is the load and the TIME_TO_DINT its copy of the OK flag stands for.", [
    ('LANDED_CONVERSIONS', [(n, 'oracle/lift676b', 'lift676b', 'FC') for n in range(14530, 14542)], True)]))
FAMILIES.append(('int_char_masks', "Unoptimized INT_TO_BYTE stages its INT_TO_WORD before the mask, `L #ixi; T LW 16; L LW 16; AW W#16#FF`, INT_TO_CHAR masks the INT as it comes, a sum staged once as a function's argument; optimized with the OK flag INT_TO_CHAR copies right after its mask and the outer conversion after the store, `AW W#16#FF; CLR; A L 14.2; SAVE; T #oxb; SAVE`.", [
    ('INT_CHAR_MASKS', [(n, 'oracle/lift678', 'lift678', 'FC') for n in range(14724, 14774)], True),
    ('INT_CHAR_MASK_FBS', [(n, 'oracle/lift678', 'lift678', 'FB') for n in range(14774, 14780)], True)]))
FAMILIES.append(('member_identities', "Scl_CreateDebugInfo keeps the identity on a STRUCT member of a TEMP or a static, `L #rec.mdint; L L#0; +D`, and folds it on a variable either way.", [
    ('MEMBER_IDENTITIES', [(n, 'oracle/lift678', 'lift678', 'FC') for n in range(14700, 14720)], True),
    ('MEMBER_IDENTITY_FBS', [(n, 'oracle/lift678', 'lift678', 'FB') for n in range(14720, 14724)], True)]))
FAMILIES.append(('loop_ends_and_rereads', "Scl_CreateDebugInfo clears the RLO where an IF ends after a loop's jump back, `JU A7d1; A7d0: CLR; A7d3: L #oyi`, and reads a TEMP bit again after assigning it, `A #xa; = #txb; A #txb`, also after a combination of bits and in an FB.", [
    ('LOOP_ENDS_AND_REREADS', [(n, 'oracle/lift678', 'lift678', 'FC') for n in range(14840, 14864)], True),
    ('REREAD_FBS', [(n, 'oracle/lift678', 'lift678', 'FB') for n in range(14864, 14868)], True)]))
FAMILIES.append(('unnamed_stagings', "Unoptimized code stages a value for each function without code that takes it, `L #ixd; T LD 16; L LD 16` for DINT_TO_TIME(ixd) as an operand: one between numbers of a DINT operation is DINT_TO_TIME, the one such function to a type SCL multiplies by a number, `DINT_TO_TIME(ixd) * iyd`, adds or compares, `DINT_TO_TIME(ixd) < DINT_TO_TIME(iyd)`; two there and back recompile whichever they are, `DWORD_TO_DINT(DINT_TO_DWORD(ixd)) + iyd`.", [
    ('UNNAMED_STAGINGS', [(n, 'oracle/lift677', 'lift677', 'FC') for n in (14641, 14642, 14647, 14648, 14650, 14651)]
     + [(n, 'oracle/lift678', 'lift678', 'FC') for n in (14804, 14806, 14808, 14810, 14820, 14821, 14822)], True),
    ('STAGED_TIMES', [(n, 'oracle/lift678', 'lift678', 'FC') for n in (14792, 14794, 14796, 14797, 14798, 14800, 14801, 14802)], True)]))
FAMILIES.append(('narrowed_logic_copies', "Word logic of two narrowed operands stored as a BYTE, `OW; T #oxb; SAVE; L DW#16#3E8` for `oxb := WORD_TO_BYTE(ixw) OR WORD_TO_BYTE(iyw); oxdw := DINT_TO_DWORD(DINT#1000)`, and two stores before one folded constant, where a copy of the OK flag goes untold: refused; the neighbours, told by their types, lift.", [
    ('NARROWED_LOGIC_COPIES', [(n, 'oracle/lift677', 'lift677', 'FC') for n in range(14669, 14677)]
     + [(n, 'oracle/lift678', 'lift678', 'FC') for n in range(14832, 14840)], True)]))
FAMILIES.append(('identity_folds', "A copy of the OK flag right before a value loaded and stored with no operation is a fold of the operation's identity, `SAVE; L #dva; T #yd` for `yd := dva OR DINT_TO_DWORD(DINT#0)`, the same code for OR, XOR, AND, `+ 0`, `- 0`, `* 1` and `/ 1`, either side, whatever constant function the source writes; the plain assignment has no copy. The text lifted is the shortest identity of the type, as the source's own function cannot be recovered from the bytes.", [
    ('IDENTITY_FOLDS', [(n, 'oracle/lfold1204b', 'lfold1204b', 'FC') for n in (39600, 39604, 39608, 39612, 39616, 39618, 39622, 39624, 39625, 39627, 39628, 39629)]
     + [(n, 'oracle/lift544', 'lift544', 'FC') for n in (13160, 13161, 13163)], True)]))
FAMILIES.append(('identity_fold_operands', "A fold's copy of the OK flag stands before the first operand loaded, whatever the target or the operation: an INT into an INT, a WORD or a DINT (two copies for a two-function constant), `INT_TO_REAL(i + 0)`, and a folded operand of a binary operation or comparison, either side. The text lifted is the shortest identity of the type.", [
    ('IDENTITY_FOLD_OPERANDS', [(n, 'oracle/lfold1205', 'lfold1205', 'FC') for n in (39700, 39701, 39702, 39705, 39710, 39713, 39714, 39717, 39719, 39722, 39723, 39725, 39728, 39729, 39731, 39737, 39740, 39749)], True)]))
FAMILIES.append(('identity_fold_chains', "Three, four and five nested constant functions folded before an operand leave as many copies of the OK flag, `SAVE; SAVE; SAVE; L #ixi`: the identity is written with as many conversions, and the variable stays the first operand loaded.", [
    ('IDENTITY_FOLD_CHAINS', [(n, 'oracle/lfold1205c', 'lfold1205c', 'FC') for n in (40200, 40201, 40202, 40203, 40206, 40209, 40212, 40215, 40218, 40221, 40224, 40236, 40245)], True)]))
FAMILIES.append(('word_identity_stores', "An INT stored as a WORD with `OR INT_TO_WORD(0)` has one copy of the OK flag more after its store than `INT_TO_WORD(i)`; OR and XOR are the same code, so the text is the OR.", [
    ('WORD_IDENTITY_STORES', [(n, 'oracle/lfold1205', 'lfold1205', 'FC') for n in (39708, 39709, 39828, 39829)], True)]))
FAMILIES.append(('char_to_string_constants', "A STRING[1] the code builds, `L W#16#101; T LW n; L B#16#7A; T LB n+2` (or into a temporary STRING), is the literal `'z'`; with the OK flag option the conversion's copy of the flag before it, a bare `SAVE` after the prologue or `A L x.1; SAVE` unoptimized, makes it `CHAR_TO_STRING('z')`, directly or through a temporary.", [
    ('CHAR_TO_STRING_CONSTANTS', [(n, 'oracle/lq25a', 'lq25a', 'FC') for n in (50000, 50001, 50005, 50007, 50008, 50016, 50017, 50021, 50023, 50024)]
     + [(n, 'oracle/lchs1205', 'lchs1205', 'FC') for n in (39722, 39732, 39762, 39772)], True)]))
FAMILIES.append(('converted_comparisons', "A comparison of two types where a conversion is no code: the conversion is on the operand loaded first, `L #d; L #w; TAK; ==I` for `w = DINT_TO_WORD(d)` and `L #t; L #d; ==D` for `TIME_TO_DINT(t) = d`.", [
    ('CONVERTED_COMPARISONS', [(n, 'oracle/lift679', 'lift679', 'FC') for n in range(14870, 14895)], True)]))
FAMILIES.append(('reloaded_operands', "A comparison of two types where a conversion is no code and the other operand is spilled: a bare element or call result is loaded after the spill comes back, a converted one before it, `L LW [AR1,P#0.0]; L LW 90; TAK; ==I` for `(w AND v) = INT_TO_WORD(a[i])` (the family matrix).", [
    ('RELOADED_OPERANDS', [(n, 'oracle/mx1118b', 'mx1118b', 'FC') for n in range(22001, 22009)]
     + [(n, 'oracle/mx1118b', 'mx1118b', 'FC') for n in (22011, 22017, 22041, 22071, 22089, 22119, 22125, 22143, 22149, 22263, 22323)], True)]))
FAMILIES.append(('widened_orders', "Operands in the order the code evaluates them through a widening or a conversion without code: an element or call result widened after a composite operand is the implicit left one, `aint[i] + (zd + yd)`; a spill widened to REAL as it comes back is the left one; a composite DINT before a composite TIME multiplied TIME_TO_DINT; a DINT constant in INT's range is no TIME's factor; a composite BYTE before a CHAR compares as BYTE; Scl_CreateDebugInfo's `TAK; TAK` after a variable marks a conversion's argument (the family matrix).", [
    ('WIDENED_ORDERS', [(n, 'oracle/mx1118b', 'mx1118b', 'FC') for n in (22001, 22002, 22004, 22007, 22008, 22012, 22167, 22169, 22185, 22264, 22437, 22457, 22473)], True)]))
FAMILIES.append(('both_converted', "Both operands of one type converted by one function without code, which Scl_CreateDebugInfo shows by `TAK; TAK` after the right one, `INT_TO_WORD(x) = INT_TO_WORD(y)`, `DINT_TO_TIME(x) - DINT_TO_TIME(y)`; a constant on the left loaded after a CHAR is a folded CHAR_TO_BYTE (the family matrix).", [
    ('BOTH_CONVERTED', [(n, 'oracle/mx1118b', 'mx1118b', 'FC') for n in (22001, 22002, 22004, 22005, 22007, 22014, 22020, 22044, 22074, 22092, 22122, 22128, 22140, 22187, 22188, 22206, 22212, 22254)], True)]))
FAMILIES.append(('held_masks', "A constant a variable still holds, converted by a mask, is that variable: `i := 0; c := INT_TO_CHAR(i)` is `L 0; T #i; AW W#16#FF`, while `INT_TO_CHAR(0)` folds to `L B#16#0`; unoptimized code loads the variable again.", [
    ('HELD_MASKS', [(n, 'oracle/lift681', 'lift681', 'FC') for n in range(14920, 14930)], True)]))
FAMILIES.append(('shared_swaps', "A word logic's left operand taken back from ACCU2 for the next word logic, `AD; TAK; OD` for `x OR (x AND 16#FFFF)`, shows Scl_CreateDebugInfo: without it the code is `AD; OD`.", [
    ('SHARED_SWAPS', [(n, 'oracle/lift682', 'lift682', 'FC') for n in (14930, 14931, 14932, 14937, 14938, 14939)], True)]))
FAMILIES.append(('ifs_before_folded', "An IF nested in an ELSE, or an ELSIF chain without ELSE, before an IF folded to FALSE: the `JU`s that stop at the folded IF's `JU` end the nested IF or the chain, not an ELSIF TRUE around them.", [
    ('IFS_BEFORE_FOLDED', [(n, 'oracle/lift683', 'lift683', 'FC') for n in range(14950, 14964)], True)]))
FAMILIES.append(('time_arguments', "TIME_TO_DINT's TIME in a DINT division, against the DINT_TO_TIME of a TIME division: the TIME loaded before a composite number is the argument, `L #kt; L #kr; RND; /D` is `TIME_TO_DINT(kt) / ROUND(kr)`; with Scl_CreateDebugInfo `TAK; TAK` after a widened INT marks it, `kt / ki` has none. A product is the same code both ways.", [
    ('TIME_ARGUMENTS', [(n, 'oracle/lift684', 'lift684', 'FC') for n in range(14970, 15000) if n not in (14975, 14985, 14995)], True)]))
FAMILIES.append(('masked_operands', "A mask's INT read by an instruction of a wider type is the CHAR's CHAR_TO_INT that is no code, so the mask is INT_TO_CHAR: `L #i; AW W#16#FF; ITD` for `INT_TO_DINT(CHAR_TO_INT(INT_TO_CHAR(i)))`, `AW W#16#FF; L #i; +I` for `CHAR_TO_INT(INT_TO_CHAR(i)) + i`, and the same through a TEMP, where no store's target retypes it.", [
    ('MASKED_OPERANDS', [(n, 'oracle/lift742', 'lift742', 'FC') for n in (16724, 16725, 16726)], True)]))
FAMILIES.append(('held_conditions', "A jump on a constant a variable holds tests that variable, as SCL folds an IF on a constant: `kx := (NOT kv) & (kv XOR kv); IF kx THEN` is `CLR; = #kx; JCN`.", [
    ('HELD_CONDITIONS', [(n, 'oracle/lift685', 'lift685', 'FC') for n in range(15000, 15012)], True)]))
FAMILIES.append(('linear_after_dead_jumps', "The ELSE of an IF folded to TRUE after a WHILE in its THEN, behind the loop's `JU` and a dead `JU`, goes on from the accumulators the THEN left: `sr := 100.0; .. ELSE ko := ka - sr` is `T #sr; JU A7d1; JU A7d3; L #ka; TAK; -R`.", [
    ('LINEAR_AFTER_DEAD_JUMPS', [(n, 'oracle/lift686', 'lift686', 'FB') for n in range(15020, 15029)], True)]))
FAMILIES.append(('spilled_identities', "An identity on a global DB member kept by Scl_CreateDebugInfo after a spill of the operation's left operand, `MOD; L DB15080.DBD 2; TAK; T LD 2; TAK; L L#1; *D; L LD 2; TAK; -D` for `(DINT#1000 MOD kb) - (DB15080.gdint * DINT#1)`; without the option `MOD; L DB15080.DBD 2; -D`. Every identity on a block's own variable folds either way.", [
    ('SPILLED_IDENTITY_FCS', [(n, 'oracle/lift688', 'lift688', 'FC') for n in range(15081, 15102)]
     + [(n, 'oracle/lift689', 'lift689', 'FC') for n in range(15102, 15126)], True),
    ('SPILLED_IDENTITY_DBS', [(15080, 'oracle/lift689', 'lift689')], 'db')]))
FAMILIES.append(('held_chars', "A CHAR stored as an INT leaves ACCU1 holding both: `n := CHAR_TO_INT(DB15130.gchar); inst(a := n)` is `L DB15130.DBB 0; T #ko; SAVE; T #inst.a`, `IF kc = 'a'` after `ko := CHAR_TO_INT(kc)` is `L #kc; T #ko; SAVE; L B#16#61; ==I`. A BYTE's mask stored as an INT is CHAR_TO_INT(BYTE_TO_CHAR(b)), whose copy of the OK flag follows the store: `AD DW#16#FF; CLR; A L 0.1; SAVE; T #sn; SAVE; L 10`.", [
    ('HELD_CHAR_CALLEES', [(15131, 'oracle/lift690', 'lift690', 'FB')], True),
    ('HELD_CHARS', [(n, 'oracle/lift690', 'lift690', 'FB') for n in range(15132, 15180)], True),
    ('HELD_CHAR_DBS', [(15130, 'oracle/lift690', 'lift690')], 'db')]))
FAMILIES.append(('converted_differences', "A difference of a variable with itself the code computes without Scl_CreateDebugInfo is of two conversions without code: `DINT_TO_TIME(kd) - DINT_TO_TIME(kd)` is `L #kd; L #kd; -D` either way, `DINT_TO_TIME(kd - kd)` and `ka - ka` are `L T#0MS` without the option.", [
    ('CONVERTED_DIFFERENCES', [(n, 'oracle/lift691', 'lift691', 'FC') for n in range(15180, 15196) if n not in (15182, 15183)], True)]))
FAMILIES.append(('instance_identities', "Scl_CreateDebugInfo keeps a multi-instance member's product and quotient by 1, `L #inst.o; L 1; /I`, optimized or not, where a static's or a TEMP's folds either way.", [
    ('INSTANCE_IDENTITY_CALLEES', [(15196, 'oracle/lift692', 'lift692', 'FB')], True),
    ('INSTANCE_IDENTITIES', [(n, 'oracle/lift692', 'lift692', 'FB') for n in range(15198, 15222)], True)]))
FAMILIES.append(('held_conversions', "ACCU1 holds the variable a conversion without code was stored to: `d := 0; FC(a := DINT_TO_INT(d))` is `L L#0; T #d; ..; TAK; T LW 10`, `t := DINT_TO_TIME(a / b); m := u - t` is `/D; T #t; L #u; TAK; -D`, TIME_TO_DINT likewise.", [
    ('HELD_CONVERSION_CALLEES', [(15197, 'oracle/lift692', 'lift692', 'FC')], True),
    ('HELD_CONVERSIONS', [(n, 'oracle/lift692', 'lift692', 'FC') for n in range(15222, 15246)], True)]))
FAMILIES.append(('debug_rereads', "Scl_CreateDebugInfo reads a bit again after its assignment where the code without it stages the value in a local bit: after a CLR a jump lands on, `A7d1: CLR; A #tb; = #xo; A #xo; X #tb`, after arithmetic, `= #tb; L #ka; L #kb; MOD; NEGD; T #td; A #tb`, a comparison assigned, `>D; = #tb; A #tb; JCN`; a store held in ACCU1 loaded again across TRUNC or RND, `T #tv; L #xr; TRUNC; T #td; L #tv`.", [
    ('DEBUG_REREADS', [(n, 'oracle/lift693b', 'lift693b', 'FB') for n in range(15246, 15266)]
        + [(n, 'oracle/lift693b', 'lift693b', 'FC') for n in range(15266, 15286)]
        + [(15306, 'oracle/lift693b', 'lift693b', 'FB'), (15307, 'oracle/lift693b', 'lift693b', 'FB'),
           (15308, 'oracle/lift693b', 'lift693b', 'FC'), (15309, 'oracle/lift693b', 'lift693b', 'FC')], True)]))
FAMILIES.append(('computed_divisor_zero', "Scl_CreateDebugInfo keeps a zero dividend of an INT MOD whose divisor was computed first, `/I; L 0; TAK; ITD; TAK; ITD; TAK; MOD` for `0 MOD (ki / 10)`, where without it SCL folds the MOD.", [
    ('COMPUTED_DIVISOR_ZEROS', [(n, 'oracle/lift693', 'lift693', 'FC') for n in range(15286, 15306)], True)]))
FAMILIES.append(('narrowed_word_masks', "A word logic with a constant after a narrowing that copies the OK flag is a mask of the narrowed value, which owns the copy: `AW W#16#FF; CLR; A L 0.1; SAVE; L B#16#80; XOW` for `16#80 XOR WORD_TO_BYTE(kw)`, not a copy for the constant.", [
    ('NARROWED_WORD_MASKS', [(n, 'oracle/lift694', 'lift694', 'FC') for n in range(15310, 15330)], True)]))
FAMILIES.append(('staged_time_differences', "Unoptimized code stages each operand a conversion without code takes: `DINT_TO_TIME(ka) - DINT_TO_TIME(kb)` and `TIME_TO_DINT(ta) - TIME_TO_DINT(tb)` stage both, `T LD 2; L LD 2` twice before `-D`, where a difference of the plain variables stages none.", [
    ('STAGED_TIME_DIFFERENCES', [(n, 'oracle/lift694', 'lift694', 'FC') for n in range(15330, 15350)], True)]))
FAMILIES.append(('held_whole_logic', "A DINT stored as an INT stays whole in ACCU1 for a DWORD's word logic: `ki := DINT_TO_INT(kd); kz := DINT_TO_DWORD(kd) OR kx` is `L #kd; T #ki; L #kx; OD`, in an FC and an FB.", [
    ('HELD_WHOLE_LOGIC', [(n, 'oracle/lift694', 'lift694', 'FC') for n in range(15350, 15366)]
        + [(n, 'oracle/lift694', 'lift694', 'FB') for n in range(15366, 15382)], True)]))
FAMILIES.append(('nested_ends_before_folded', "Without Scl_CreateDebugInfo the ends of the IFs last in a THEN stop at the `JU` of an IF folded to FALSE right after, where the outer JCN goes past it: `JCN A7d3; L 3; T #ko; A7d3: JU A7d4; CLR; A L 0.1; SAVE; BEU; A7d4:`; with the option all end before the folded IF.", [
    ('NESTED_ENDS_BEFORE_FOLDED', [(n, 'oracle/lift694', 'lift694', 'FC') for n in range(15382, 15398)], True)]))
FAMILIES.append(('spilled_zero_remainders', "Scl_CreateDebugInfo keeps a zero dividend of an INT MOD after a computed operand it spills, `/I; L 0; TAK; T LW 2; TAK; L #kc; ITD; TAK; ITD; TAK; MOD` for `(255 / kb) + (0 MOD kc)`; without it SCL folds the MOD.", [
    ('SPILLED_ZERO_REMAINDERS', [(n, 'oracle/lift695', 'lift695', 'FC') for n in range(15399, 15407)]
        + [(n, 'oracle/lift695', 'lift695', 'FC') for n in range(15411, 15415)]
        + [(n, 'oracle/lift696', 'lift696', 'FC') for n in range(15480, 15484)], True)]))
FAMILIES.append(('db_store_reloads', "Scl_CreateDebugInfo loads a stored variable again after another's store to a global DB, whose DB is opened after the load, `T #ti; L #kv; OPN DB 15463; T DBW 0; L #ti`; without it `TAK`, in an UNTIL, an IF's condition and an assignment.", [
    ('DB_STORE_RELOADS', [(n, 'oracle/lift696', 'lift696', 'FC') for n in range(15464, 15480)], True),
    ('DB_STORE_RELOAD_DBS', [(15463, 'oracle/lift696', 'lift696')], 'db')]))
FAMILIES.append(('instance_zero_identities', "Scl_CreateDebugInfo keeps a multi-instance member's sum with 0 and difference with 0, `L 0; L #inst.o; +I` for `0 + inst.o`, optimized or not, where a static's folds either way.", [
    ('INSTANCE_ZERO_CALLEES', [(15398, 'oracle/lift695', 'lift695', 'FB')], True),
    ('INSTANCE_ZERO_IDENTITIES', [(n, 'oracle/lift695', 'lift695', 'FB') for n in range(15415, 15431)], True)]))
FAMILIES.append(('debug_self_differences', "With Scl_CreateDebugInfo the code computes a difference of a variable with itself, `L #ta; L #ta; -D` is `TIME_TO_DINT(ta - ta)`, and the conversions of both are `TAK; TAK` after the right one; without it `L #ta; L #ta; -D` is the conversions of both, the difference folds to `L L#0`.", [
    ('DEBUG_SELF_DIFFERENCES', [(n, 'oracle/lift695', 'lift695', 'FC') for n in range(15447, 15463)], True)]))
FAMILIES.append(('real_member_identities', "Scl_CreateDebugInfo keeps a STRUCT member's sum with REAL 0.0, `L #rec.mreal; L 0.000000e+00; +R` for `rec.mreal + 0.0`, optimized or not, where a TEMP's folds either way.", [
    ('REAL_MEMBER_IDENTITIES', [(n, 'oracle/lift697', 'lift697', 'FC') for n in range(15485, 15501)], True)]))
FAMILIES.append(('held_for_steps', "A FOR's step a variable holds after a constant's store, one copy or none between, `L 1; T #ti; L #rec.mreal; T #kq; ..; TAK; +I` for `ti := 1; kq := rec.mreal; FOR k := 0 TO 3 BY ti DO`.", [
    ('HELD_FOR_STEPS', [(n, 'oracle/lift697', 'lift697', 'FC') for n in range(15501, 15513)], True)]))
FAMILIES.append(('pushed_operands', "A stored value pushed for the other operand is the stored variable twice, `L #ka; T #ti; PUSH; *I` for `ti * ti`, a multi-instance member's too, `L #inst.o; T #ti; PUSH; *I`, while the variable it was loaded from is loaded again, `L #inst.o; T #ti; L #inst.o; *I` for `ti * inst.o`.", [
    ('PUSHED_OPERAND_CALLEES', [(15484, 'oracle/lift697', 'lift697', 'FB')], True),
    ('PUSHED_OPERANDS', [(n, 'oracle/lift697', 'lift697', 'FC') for n in range(15513, 15521)]
        + [(n, 'oracle/lift697', 'lift697', 'FB') for n in range(15541, 15549)], True)]))
FAMILIES.append(('flagged_time_operands', "With the OK flag a copy right after each DINT operand's load of a sum or difference stored as TIME is DINT_TO_TIME of each, `L #kda; SAVE; L #kdb; SAVE; +D` for `DINT_TO_TIME(kda) + DINT_TO_TIME(kdb)`, where `DINT_TO_TIME(kda + kdb)` copies after `+D`; unoptimized code stages each before its copy, `L #kda; T LD 24; A L 22.1; SAVE; L #kdb; T LD 28; CLR; A L 22.1; SAVE; L LD 24; L LD 28; +D`.", [
    ('FLAGGED_TIME_OPERANDS', [(n, 'oracle/lift697', 'lift697', 'FC') for n in (15521, 15522, 15523, 15524, 15525, 15526, 15527, 15528, 15529, 15530, 15531, 15532)], True)]))
FAMILIES.append(('held_case_selectors', "A CASE selector just set to its first label holds it in ACCU1, which the test pushes for the label, `L 0; T #ti; PUSH; ==I; T LW 24` for `ti := 0; CASE ti OF 0: ..`, where another selector is `L #ka; T #ti; L 0; TAK; ==I`.", [
    ('HELD_CASE_SELECTORS', [(n, 'oracle/lift697', 'lift697', 'FC') for n in range(15533, 15541)], True)]))
FAMILIES.append(('folded_nested_loop', "A dead `JU` right after a loop nested inside a THEN is a folded `IF TRUE .. ELSE ..` inside the THEN, not the outer IF's folded ELSIF: `IF FALSE THEN IF TRUE THEN FOR ..; ELSE ..; END_IF; END_IF` is `JU A7d0; FOR (JCN A7d0); JU A7d0; ELSE`, where two sibling `IF FALSE`s stop the FOR's `JCN` at the second's `JU` and an `ELSIF FALSE` leaves the THEN's own `JU` before it.", [
    ('FOLDED_NESTED_LOOP', [(n, 'oracle/lift698', 'lift698', 'FC') for n in range(15549, 15565)], True)]))
FAMILIES.append(('staged_actuals', "An elementary actual staged in a scratch cell is the variable the code loaded, never the TEMP that holds the same value, which the call would pass by its own address: `L #inre20; T #tmpre14; L #outin11; T LW 30; TAK; T LD 32; ..; UC FC 20001` for `tmpre14 := inre20; outin11 := FC20001(a := outin11, b := inre20, ..)`, in an FC or an FB, while `b := tmpre14` passes `P#L 4.0` and stages nothing. An FB's static is staged, in optimized code with the same bytes as the variable it holds; a global DB member is loaded from its own cell.", [
    ('STAGED_ACTUAL_CALLEES', [(20001, 'oracle/fz1119n231', 'fz1119n231', 'FC')]
        + [(n, 'oracle/lift699', 'lift699', 'FC') for n in (15581, 15582)], True),
    ('STAGED_ACTUAL_DBS', [(15581, 'oracle/lift699', 'lift699')], 'db'),
    ('STAGED_ACTUALS', [(20503, 'oracle/fz1119n231', 'fz1119n231', 'FB')]
        + [(n, 'oracle/lift699', 'lift699', 'FC') for n in range(15583, 15601)]
        + [(n, 'oracle/lift699', 'lift699', 'FB') for n in range(15583, 15595)], True)]))
FAMILIES.append(('tak_out_constants', "An FB's `VAR_OUTPUT` holding a constant across a branch is not kept held when `TAK` brings the constant back from ACCU2: `outti := T#100MS; IF bo THEN statwo := W#16#F0F0; outti := T#100MS + inti` is `L T#100MS; T #outti; A #bo; JCN ..; L W#16#F0F0; T #statwo; TAK; L #inti; +D`, where `outti + inti` reloads `#outti`; linear code, `TEMP` and `STAT` stay held.", [
    ('TAK_OUT_CONSTANTS', [(15601, 'oracle/lift701', 'lift701', 'FB'), (15602, 'oracle/lift701', 'lift701', 'FB'),
                           (15603, 'oracle/lift701', 'lift701', 'FC'), (15604, 'oracle/lift701', 'lift701', 'FC'),
                           (15605, 'oracle/lift701', 'lift701', 'FB'), (15606, 'oracle/lift701', 'lift701', 'FB')]
        + [(n, 'oracle/lift700', 'lift700', 'FC') for n in range(15607, 15613)]
        + [(n, 'oracle/lift701', 'lift701', 'FC') for n in range(15613, 15617)]
        + [(15617, 'oracle/lift700', 'lift700', 'FC'), (15618, 'oracle/lift700', 'lift700', 'FC'),
           (15619, 'oracle/lift701', 'lift701', 'FB'), (15620, 'oracle/lift701', 'lift701', 'FB')], True)]))
FAMILIES.append(('folded_byte_conversions', "A `TAR2 LD ..` saving AR2 between an array bounds check and `TAK; T LD ..` does not touch the accumulators (`arrv[kidx] := FC(..)` in an FB), and a folded `BYTE` or `CHAR` conversion (`BYTE_TO_CHAR`, `INT_TO_CHAR`, `CHAR_TO_BYTE`) stored to a variable unfolds from that variable's type.", [
    ('FOLDED_BYTE_CALLEES', [(15622, 'oracle/lift702', 'lift702', 'FC')], True),
    ('FOLDED_BYTE_CONVERSIONS', [(15621, 'oracle/lift702', 'lift702', 'FB')]
        + [(n, 'oracle/lift702', 'lift702', 'FC') for n in range(15623, 15635)], True)]))
FAMILIES.append(('held_dint_dividend', "A DINT constant a variable holds is that variable as the left operand of DINT arithmetic with a constant, `tmpdires := DINT#5; IF indi18 > tmpdires / DINT#1000` is `L L#5; T #tmpdires; L L#1000; /D`, as SCL folds `DINT#5 / 1000` to 0.", [
    ('HELD_DINT_DIVIDEND_CALLEES', [(20001, 'oracle/fz1119n375', 'fz1119n375', 'FC')], True),
    ('HELD_DINT_DIVIDEND_DBS', [(20000, 'oracle/fz1119n375', 'fz1119n375')], 'db'),
    ('HELD_DINT_DIVIDENDS', [(20402, 'oracle/fz1119n375', 'fz1119n375', 'FB')], True)]))
FAMILIES.append(('negated_time_dints', "Unoptimized code stages a TIME's TIME_TO_DINT before the negation, `-TIME_TO_DINT(t)` is `L #t; T LD 34; L LD 34; NEGD`.", [
    ('NEGATED_TIME_DINT_CALLEES', [(20001, 'oracle/fz1119n375', 'fz1119n375', 'FC')], True),
    ('NEGATED_TIME_DINT_DBS', [(20000, 'oracle/fz1119n375', 'fz1119n375')], 'db'),
    ('NEGATED_TIME_DINTS', [(20626, 'oracle/fz1119n375', 'fz1119n375', 'FC')], True)]))
FAMILIES.append(('spilled_kept_one', "Scl_CreateDebugInfo keeps a DINT `1 MOD e` in ACCU2 while the operand before it is spilled, `L L#1; TAK; T LD 2; TAK; L #e; MOD`, which SCL folds to 1 without it.", [
    ('SPILLED_KEPT_ONE', [(n, 'oracle/lift718', 'lift718', 'FC') for n in range(16011, 16017)], True)]))
FAMILIES.append(('compared_time_recasts', "A TIME compares only with a TIME: the DINT a copy of the OK flag recasts beside it is DINT_TO_TIME's, `L #dv; T LD 2; A L 0.1; SAVE; L #tv; L LD 2; <>D` unoptimized, either side, FC and FB.", [
    ('COMPARED_TIME_RECASTS', [(n, 'oracle/lift722', 'lift722', 'FC') for n in range(16141, 16149)]
     + [(n, 'oracle/lift722b', 'lift722b', 'FB' if n in (16152, 16153) else 'FC') for n in range(16149, 16157)], True)]))
FAMILIES.append(('held_swaps', "A swap before a sum or a product of a value a store left in ACCU1 and a conversion's argument, `T #tm; L #dv; TAK; *I`, shows Scl_CreateDebugInfo, either operand order; without it the code is `T #tm; L #dv; *I`. The FCs of an IN_OUT reload it either way.", [
    ('HELD_SWAPS', [(n, 'oracle/lift724', 'lift724', 'FC') for n in range(16191, 16199)]
     + [(n, 'oracle/lift724b', 'lift724b', 'FC') for n in range(16199, 16207)], True)]))
FAMILIES.append(('folded_elsif_ends', "A folded ELSIF FALSE of an IF that ends an ELSE, its dead `JU` over code no jump reaches leading where the IF's JCN goes past it, is inside that ELSE, not its end: at the end of an ELSIF chain, after a REPEAT, in a WHILE, unoptimized and with Scl_CreateDebugInfo; beside an IF FALSE after an IF without ELSE or with one, and an ELSIF FALSE before an ELSE.", [
    ('FOLDED_ELSIF_ENDS', [(n, 'oracle/lift729', 'lift729', 'FC') for n in range(16481, 16491)], True)]))
FAMILIES.append(('folded_after_inner_if', "A folded IF FALSE after an IF without ELSE at the end of a THEN whose `JU` to the join comes dead after the folded code: the inner JCN goes past both, the folded `JU` straight to the join, so the folded IF is the THEN's last statement, not inside the inner THEN, where its `JU` would stop at the outer one; RETURN or an assignment folded, before ELSIF, ELSE or nothing.", [
    ('FOLDED_AFTER_INNER_IF', [(n, 'oracle/lift730', 'lift730', 'FC') for n in range(16491, 16503)], True)]))
FAMILIES.append(('folded_exit_last_arm', "The dead `JU end` of an EXIT in a folded IF FALSE inside a loop of a CASE's last arm is not the arm's end: the arm jumps past it into the loop, whose latch goes back, a WHILE's `JU` or a REPEAT's UNTIL `JCN`; beside it the REPEAT in the first arm, in IFs, with an ELSE after it and a folded CONTINUE.", [
    ('FOLDED_EXIT_LAST_ARM', [(n, 'oracle/lift731', 'lift731', 'FC') for n in range(16503, 16511)], True)]))
FAMILIES.append(('case_held_selector', "An FB's VAR_OUTPUT holding a constant is a CASE's selector in every test: a range test after the first reloads the selector from its scratch word and its `TAK` brings that reload back, which keeps the holder where a `TAK` of a constant ACCU2 kept across the branch drops it; beside them ELSE, a value label, three ranges, a static, after an IF, a folded MOD, the output used after.", [
    ('CASE_HELD_SELECTOR', [(n, 'oracle/lift732', 'lift732', 'FB') for n in range(16511, 16519)], True)]))
FAMILIES.append(('held_widenings', "A TEMP holding a BYTE that a widening mask clears keeps the widening too: `bv := INT_TO_BYTE(nv); wo := BYTE_TO_WORD(bv)` is `L #nv; AW W#16#FF; T #bv; AD DW#16#FF; T #wo`, the use loads nothing and prints the variable, not `INT_TO_BYTE(nv)` again; ROR, SHL, ROL, OR on either side, a comparison, BYTE_TO_DWORD, BYTE_TO_INT, WORD_TO_BYTE and DINT_TO_BYTE sources, and the expression written again, which reloads.", [
    ('HELD_WIDENINGS', [(n, 'oracle/lift733c', 'lift733c', 'FC') for n in range(16519, 16529)], True)]))
FAMILIES.append(('held_composed_stores', "A store of two conversions without code in a row, `tv := DINT_TO_INT(TIME_TO_DINT(tt))` as `L #tt; T #tv`, leaves ACCU1 holding the variable as one such conversion does: the next use reuses it, `L 3; *I`, `L 5; >I`, `L #ov; +I`, `OW`, `AW`, `XOD`, a plain copy; TIME to INT, WORD and DWORD through DINT, CHAR to WORD through INT; a call's IN_OUT.", [
    ('HELD_COMPOSED_CALLEES', [(16529, 'oracle/lift734', 'lift734', 'FC')], True),
    ('HELD_COMPOSED_STORES', [(n, 'oracle/lift734', 'lift734', 'FC') for n in range(16530, 16538)], True)]))
FAMILIES.append(('held_char_chains', "A CHAR stored through two conversions without code in a row leaves the CHAR in ACCU1, so a comparison with what is no number is the CHAR's: `w := INT_TO_WORD(CHAR_TO_INT(c)); IF c <> '0'` is `L #c; T #w; L B#16#30; <>I`, where the code told only the single CHAR_TO_INT form before.", [
    ('HELD_CHAR_CHAIN_CALLEES', [(20001, 'oracle/fz1119n823', 'fz1119n823', 'FC')], True),
    ('HELD_CHAR_CHAIN_FB_CALLEES', [(20002, 'oracle/fz1119n823', 'fz1119n823', 'FB')], True),
    ('HELD_CHAR_CHAIN_DBS', [(20000, 'oracle/fz1119n823', 'fz1119n823')], 'db'),
    ('HELD_CHAR_CHAINS', [(20358, 'oracle/fz1119n823', 'fz1119n823', 'FB')], True)]))
FAMILIES.append(('dead_elsif_in_while', "A folded IF TRUE whose ELSIF is dead and has no ELSE, at the end of a WHILE's body: the THEN's `JU` to the end stops at the latch `JU`, the ELSIF's JCN is threaded past it to the loop's head, `JU A7d3; JCN A7d0; A7d3: JU A7d0`, where an IF FALSE around an IF compiles to `JU A7d0; JCN A7d3`; the THEN's start is not in the code, an empty THEN and one with the statements before it compile alike; beside it NOT (x XOR x), a REPEAT ending the THEN, ELSIF with ELSE, at the top, in a REPEAT and a FOR, a statement after it.", [
    ('DEAD_ELSIF_IN_WHILE', [(n, 'oracle/lift735', 'lift735', 'FC') for n in range(16538, 16552) if n not in (16540, 16545)], True)]))
FAMILIES.append(('folded_ifs_in_loops', "A folded IF FALSE around an IF at the end of a loop's body is read as written now that no rule sends the inner IF's end anywhere else, `JU A7d0; A #cb; JCN A7d0; ..` in a WHILE, a REPEAT and a FOR, with an ELSE and Scl_CreateDebugInfo; and a folded IF TRUE with a chain of dead ELSIFs without ELSE is read as written like one dead ELSIF, the chain's last JCN threaded past the latch to the loop's head, `JCN A7d4; ..; JU A7d3; A7d4: ..; JCN A7d0; ..; A7d3: JU A7d0`, two and three ELSIFs, in a WHILE and a FOR, with Scl_CreateDebugInfo; beside them a chain with ELSE, a statement after it and the chain at the top.", [
    ('FOLDED_IFS_IN_LOOPS', [(n, 'oracle/lift735', 'lift735', 'FC') for n in (16540, 16545)] + [(n, 'oracle/lift740', 'lift740', 'FC') for n in range(16590, 16601)], True)]))
FAMILIES.append(('opened_db_operands', "Two operands the compiler's own code breaks apart are read as the source has them: the `OPN DB n` in front of a DB load is that load's, not the other operand's code, so a folded constant written second stays second, `L DB16552.DBD 8; L DW#16#5; AD` for `DB16552.gdword AND DINT_TO_DWORD(5)`, either order, AND, OR, XOR, an FC, after another DB and an IF, with Scl_CreateDebugInfo; and a second copy of a value right after its own, before the `PUSH` that makes it both operands, is the other of two conversions, `L #nx; SAVE; SAVE; PUSH; +D` for `DINT_TO_TIME(nx) + DINT_TO_TIME(nx)`, where `DINT_TO_TIME(nx + nx)` copies after the sum; beside them -D, WORD_TO_INT, DWORD_TO_DINT, AND, two variables, an FC's two loads and no OK flag.", [
    ('OPENED_DB_OPERANDS', [(16552, 'oracle/lift736', 'lift736', 'FB'), (16553, 'oracle/lift736', 'lift736', 'FB'), (16554, 'oracle/lift736', 'lift736', 'FB'), (16555, 'oracle/lift736', 'lift736', 'FB'), (16556, 'oracle/lift736', 'lift736', 'FB'), (16557, 'oracle/lift736', 'lift736', 'FB'), (16558, 'oracle/lift736', 'lift736', 'FC'), (16559, 'oracle/lift736', 'lift736', 'FC'), (16560, 'oracle/lift736', 'lift736', 'FB'), (16561, 'oracle/lift736', 'lift736', 'FB'), (16562, 'oracle/lift736', 'lift736', 'FB'), (16563, 'oracle/lift736', 'lift736', 'FB'), (16564, 'oracle/lift736', 'lift736', 'FB')], True),
    ('OPENED_DB_OPERANDS_DBS', [(n, 'oracle/lift736', 'lift736') for n in (16552, 16553)], 'db'),
    ('PUSHED_CONVERSIONS', [(16565, 'oracle/lift736', 'lift736', 'FB'), (16566, 'oracle/lift736', 'lift736', 'FC'), (16567, 'oracle/lift736', 'lift736', 'FB'), (16568, 'oracle/lift736', 'lift736', 'FB'), (16569, 'oracle/lift736', 'lift736', 'FB'), (16570, 'oracle/lift736', 'lift736', 'FB'), (16571, 'oracle/lift736', 'lift736', 'FB'), (16572, 'oracle/lift736', 'lift736', 'FB'), (16573, 'oracle/lift736', 'lift736', 'FB'), (16574, 'oracle/lift736', 'lift736', 'FB'), (16575, 'oracle/lift736', 'lift736', 'FB'), (16576, 'oracle/lift736', 'lift736', 'FB'), (16577, 'oracle/lift736', 'lift736', 'FB')], True)]))
FAMILIES.append(('folded_after_return', "A folded IF FALSE right after an IF whose THEN ends with RETURN, at the end of a THEN without ELSE, is inside that THEN: no `JU end` of the THEN stands between, the inner IF's JCN and the outer one both go past the folded `JU`, `JCN A7d0; A #cb; JCN A7d0; A L 0.1; SAVE; BEU; JU A7d0; SAVE; BEU; A7d0:`, where a folded ELSIF comes after the THEN's own `JU end`; RETURN or an assignment folded, with the OK flag and Scl_CreateDebugInfo, IF FALSE written, a statement before, in a WHILE, an inner ELSE, an outer ELSE or ELSIF; beside it the same IFs at the top.", [
    ('FOLDED_AFTER_RETURN', [(n, 'oracle/lift737', 'lift737', 'FC') for n in range(16578, 16590)], True)]))
FAMILIES.append(('reused_accu_checks', "A reload of the variable a load stored after it, with the operation right after the reload, is the code without Scl_CreateDebugInfo reusing ACCU1 for the left operand where both are the same variable: `L #inre3; T #tmpre17; L #inre3; <R` for `tmpre17 := inre3; IF tmpre17 < inre3`, where the option loads the stored variable and then the other operand, `L #inre3; T #tmpre17; L #tmpre17; TAK; <R`.", [
    ('REUSED_ACCU_CHECK_FBS', [(20105, 'oracle/fz1119n535', 'fz1119n535', 'FB')], True),
    ('REUSED_ACCU_CHECK_CALL_FC', [(20001, 'oracle/fz1119n535', 'fz1119n535', 'FC')], True),
    ('REUSED_ACCU_CHECK_CALL_FB', [(20002, 'oracle/fz1119n535', 'fz1119n535', 'FB')], True),
    ('REUSED_ACCU_CHECK_DBS', [(20000, 'oracle/fz1119n535', 'fz1119n535')]
     + [(20003, 'oracle/fz1119n535', 'fz1119n535')], 'db')]))
FAMILIES.append(('function_reloads', "A REAL function (SQRT, SIN, COS, TAN, LN, EXP, ABS, SQR) takes ACCU1 and leaves ACCU2 as it is, so a variable the code stored before it comes back by a load with Scl_CreateDebugInfo and by `TAK` without it: `T #ti; L #xr; SQRT; T #xr; L #ti; L 21; >I` shows the option for `UNTIL ti > 21` (KeptReload).", [
    ('FUNCTION_RELOAD_FCS', [(20327, 'oracle/fz1119n807', 'fz1119n807', 'FC')], True),
    ('FUNCTION_RELOAD_CALL_FC', [(20001, 'oracle/fz1119n807', 'fz1119n807', 'FC')], True),
    ('FUNCTION_RELOAD_CALL_FB', [(20002, 'oracle/fz1119n807', 'fz1119n807', 'FB')], True),
    ('FUNCTION_RELOAD_DBS', [(20000, 'oracle/fz1119n807', 'fz1119n807')]
     + [(20003, 'oracle/fz1119n807', 'fz1119n807')], 'db')]))
FAMILIES.append(('bare_dead_elsif', "The `JU` of a folded IF TRUE is a block of its own when the dead ELSIF after it starts with its `JCN` alone: an FB's static just given the condition leaves it in the RLO, `A #ib; = #sb; ..; JU A7d1; JCN A7d2; A #tb; ..`, where the lifter's blocks ran the THEN's statements into the `JU` and the emitter cut them apart (Jumps); only a `JU` right after a `JU` is no such block, the dead `JU` after a RETURN; with the bounds checked or not, a plain assignment or a MOD folded to a constant before, the ELSIF's arm an assignment, without ELSE, a statement after; beside them the FC whose TEMP keeps `A #ib`.", [
    ('BARE_DEAD_ELSIF', [(n, 'oracle/lift744', 'lift744', 'FC' if n == 16774 else 'FB') for n in range(16770, 16778)], True)]))
FAMILIES.append(('dead_elsif_rlo', "A dead ELSIF that starts with its `JCN` alone reads the RLO the code before the folded IF's `JU` left, not what the jumps to the `JU`'s target agree on: inside a THEN, an ELSE or a CASE arm the outer IF's own `JCN` goes there too with another RLO (oracle lift746, the family matrix of folded IFs, recompiled as rc1121l 336 of 336 equal); the refused blocks beside the same forms at the top, which lifted already (the matrix gave every FB a statement after and no FC one, so the refusals were all FBs).", [
    ('DEAD_ELSIF_RLO', [(m, 'oracle/lift746', 'lift746', 'FB') for m in (16861, 16865, 16869, 16889, 16893, 16897, 16917, 16921, 16925, 16929, 16945, 16949, 16953, 16957, 16973, 16977, 16981, 16985, 17001, 17005, 17009, 17013, 17029, 17033, 17037, 17041, 17057, 17061, 17065, 17069)], True)]))
FAMILIES.append(('late_signs', "A sign that turns Scl_CreateDebugInfo on after the first parse re-reads the statements, which the option changes. With the option a difference of a variable with itself is one conversion and the two-conversion spelling is the one `TAK; TAK` names, `L #kda; L #kda; TAK; TAK; -D` for `DINT_TO_TIME(kda) - DINT_TO_TIME(kda)` (oracle lift691 FC15180, lift695 FC15451, both debug=y), where `DINT_TO_TIME(kda - kda)` is the bare `L #kda; L #kda; -D` (lift691 FC15184, FC15186, lift695 FC15447); without the option the two-conversion spelling is that bare `-D` too, which is why only the option side tells them apart. Two signs prove the re-read: the pairwise fuzzer's `KeptReload` beside `DINT_TO_TIME(indi16 - indi16)` in a FOR (seed 385's FC20442), and `KeptIdentity` beside `rec.mdint := rec.mdint + 0` (oracle lift749a FC16959, whose statement changes; FC16960-FC16962 contrast it with the option off, where the difference folds to `T#0MS`). lift749a's other three signs did not show: KeptReload and ComparedTrue left the code the same with the option on and off, and SelfOperation's blocks did not compile (`kn := kn - kn` writes a VAR_INPUT).", [
    ('LATE_SIGN_CALLEES', [(20001, 'oracle/fz1119n375', 'fz1119n375', 'FC')], True),
    ('LATE_SIGN_DBS', [(20000, 'oracle/fz1119n375', 'fz1119n375'), (20003, 'oracle/fz1119n375', 'fz1119n375')], 'db'),
    ('LATE_SIGNS', [(n, 'oracle/lift749a', 'night/req/t3m-3-1', 'FC') for n in range(16959, 16963)]
     + [(20442, 'oracle/fz1119n375', 'fz1119n375', 'FC')], True)]))
FAMILIES.append(('paired_dead_jumps', "A THEN ending in a loop before a dead ELSIF leaves two dead `JU`s to the IF's end, its own and the folded ELSIF's, the loop's exit threaded past both: `IF b THEN WHILE .. END_WHILE; ELSIF x XOR x THEN REPEAT ..` is `JU A7dc; JU A7d5; JU A7d5; A7e0: ..; JCN A7e0; A7d5:`, where the enclosing IF took the first for its own end and the rest was refused (Structure); the pairwise fuzzer's FB20556 (seed 887) cut down one piece at a time, the five pieces that lifted already left out.", [
    ('PAIRED_DEAD_JUMPS', [(n, 'oracle/lift752b', 'lift752', 'FB') for n in (17801, 17803, 17804, 17805, 17806, 17807, 17808, 17809, 17810, 17811, 17812, 17813, 17815, 17816, 17818, 17820, 17821, 17823, 17824, 17825)], True)]))
FAMILIES.append(('same_operands_keep_the_operation', "Where the `PUSH` left one value as both operands and the literal spelling of that value would fold the operation away, the text must print the variable twice: `t := 1; r := t * t` is `L 1; T #t; PUSH; *D`, which `t * 1` does not compile to (oracle lift750b FC17501, FC17513, FC17558); `+ 0`, `* 0` and `* 1` are the folding identities, while every other constant keeps the literal spelling the source wrote, `t := 5; r := t + 5` being the same `PUSH; +I` as `t + t` (FC17569).", [
    ('SAME_OPERAND_FCS', [(n, 'oracle/lift750b', 'night/req/t3n-4-1', 'FC')
                          for n in (17501, 17513, 17558, 17537, 17543, 17582, 17588)], True),
    ('HELD_ONE_DIVISIONS', [(n, 'oracle/lift750b', 'night/req/t3n-4-1', 'FC')
                            for n in (17562, 17577, 17578, 17581, 17509)], True)]))
FAMILIES.append(('zero_identities', "A variable holding the constant zero makes both operands of a `PUSH` the same value, and SCL folds the identity away: `t := 0; r := 0 - t` is `L L#0; T #t; PUSH; -D`, where `r := t - t`, `t - 0`, `0 + t` and `0 * t` are the store alone; the addition and multiplication keep their `PUSH` for `t + t` and `t * t`.", [
    ('ZERO_IDENTITY_FCS', [(n, 'oracle/lift738b', 'night/req/t3n-2-2', 'FC')
                           for n in (16621, 16625, 16629, 16633)]
     + [(n, 'oracle/lift738', 'night/req/t3n-2-1', 'FC') for n in (16603, 16605)], True),
    ('ZERO_IDENTITY_FOLDED_FCS', [(n, 'oracle/lift738b', 'night/req/t3n-2-2', 'FC')
                                  for n in (16622, 16623, 16624, 16626)]
     + [(n, 'oracle/lift738', 'night/req/t3n-2-1', 'FC') for n in (16601, 16602, 16613)], True)]))
FAMILIES.append(('narrowed_word_sinks', "A DINT staged into a WORD, where the source's own conversion decides between the one and the two links a recompile can tell apart. `DB20000.gword := DINT_TO_WORD(TIME_TO_DINT(t))` unoptimized is `L #t; T LD 8; L LD 8; T LD 8; L LD 8; T LW 8; L LW 8; T DBW 12`: the DINT keeps its 32-bit stage twice and narrows only at the word store, so the conversion is DINT_TO_WORD. The source's own `INT_TO_WORD(DINT_TO_INT(..))` narrows at the first word stage, `L #t; T LD 8; L LD 8; T LW 8; L LW 8; T LW 8; L LW 8; T DBW 12`, which the mask's narrowing check records as a hint; the two are different code and only the hint tells them apart (oracle lift745f FC16807 against FC16827, both debug on and off, the four blocks rc1121zg read different: FC16807, FC16808, FC16847, FC16848). The same source into a local WORD temp takes no word stage at all (oracle lift745a FC16805, lift667 FB14295).", [
    ('NARROWED_WORD_SINKS', [(n, 'oracle/lift745f', 'night/req/t3m-2-4', 'FC') for n in (16807, 16808, 16827, 16828, 16847, 16848)], True),
    ('NARROWED_WORD_SINKS_DBS', [(20000, 'oracle/lift745f', 'night/req/t3m-2-4')], 'db'),
    ('NARROWED_WORD_SINKS_FBS', [(20238, 'oracle/fz1118n63', 'fz1118n63', 'FB')], True),
    ('NARROWED_WORD_SINKS_CALLEES', [(20001, 'oracle/fz1118n63', 'fz1118n63', 'FC')], True)]))
FAMILIES.append(('masked_byte_sinks', "A DINT staged into a DWORD cell that only ever goes on to the byte mask is that mask's own DINT_TO_BYTE, with no link in front of it: `DB20000.gbyte := DINT_TO_BYTE(d - d)` unoptimized is `L #indi13; L #indi14; -D; T LD 8; L LD 8; T LD 8; L LD 8; AD DW#16#FF; T LB 7; L LB 7; T DB20000.DBB 18`, where the mask's `AD DW#16#FF` is what names DINT_TO_BYTE (`Convert::masked(DInt, Dword, Byte)`); without the rule the lifter invents a DINT_TO_DWORD in front of it and prints `DWORD_TO_BYTE(DINT_TO_DWORD(..))`, a chain the code does not contain (oracle lift745d FC16935-FC16940, the six blocks the mask rule reads equal to their source; FC16921-FC16930 are the source's own `INT_TO_BYTE(DINT_TO_INT(..))`, which the mask's narrowing hint records and which read equal either way). Contrast the cases that keep their two links, where the DWORD's own width is checked in code, `PUSH; AD DW#16#FFFF0000; TAK; JZ` for `DWORD_TO_WORD(DINT_TO_DWORD(dv + 1))` (oracle lift539 FC13123).", [
    ('MASKED_BYTE_SINKS', [(n, 'oracle/lift745d', 'night/req/t3m-2-3d', 'FC') for n in range(16921, 16941)], True),
    ('MASKED_BYTE_SINKS_DBS', [(20000, 'oracle/lift745d', 'night/req/t3m-2-3d')], 'db')]))

FAMILIES.append(('dead_jump_chains', "Code no jump reaches behind more than one dead `JU` goes on from the accumulators the live code before them left, as behind one: a FOR ending a THEN before a folded ELSIF leaves the loop's threaded `JU end` and the ELSIF's own, and the ELSIF's `arrv[kidx] := arrv[2]` indexes without loading `kidx`, which the FOR's increment just stored, `T #kidx; JU A7e7; JU A7df; JU A7eb; ITD; L L#1; -D` (the pairwise fuzzer, seed 990's FC21576, refused as ArrayIndex when the state came from the folded ELSIF's target instead; rc1121zk reads it equal).", [
    ('DEAD_JUMP_CHAINS', [(21576, 'oracle/fz1121s951', 'fz1121s951', 'FC')], True),
    ('DEAD_JUMP_CHAIN_CALL_FB', [(20002, 'oracle/fz1121s951', 'fz1121s951', 'FB')], True),
    ('DEAD_JUMP_CHAIN_DBS', [(20003, 'oracle/fz1121s951', 'fz1121s951')], 'db')]))
FAMILIES.append(('forward_jcn_else', "A JCN forward goes to the ELSE of its IF or on from it, never into its own THEN, so a folded `JU` past where it goes is in a statement after the IF: `IF NOT inbo4 THEN RETURN; END_IF; WHILE tmpin16 < 7 DO ..; IF outbo5 XOR outbo5 THEN RETURN; END_IF; END_WHILE` is `JCN A7d1; ..; BEU; A7d1: ..; JU A7d1; A L 40.1; SAVE; BEU; JU A7d1`, the folded IF's dead code ending in the latch back to where the first JCN goes, where the first IF took the folded `JU` for its folded ELSIF and the THEN's RETURN was refused (Structure); the pairwise fuzzer's FC21124 (seed 1099).", [
    ('FORWARD_JCN_ELSE_CALLEES', [(20001, 'oracle/fz1121s1071', 'fz1121s1071', 'FC')], True),
    ('FORWARD_JCN_ELSE_FB_CALLEES', [(20002, 'oracle/fz1121s1071', 'fz1121s1071', 'FB')], True),
    ('FORWARD_JCN_ELSE_DBS', [(20000, 'oracle/fz1121s1071', 'fz1121s1071'), (20003, 'oracle/fz1121s1071', 'fz1121s1071')], 'db'),
    ('FORWARD_JCN_ELSE', [(21124, 'oracle/fz1121s1071', 'fz1121s1071', 'FC')], True)]))
FAMILIES.append(('returned_dead_checks', "Scl_MonitorArrayLimits: a branch SCL folds to FALSE right after an IF ending in RETURN starts where the RETURN's `BEU` left /FC 0 (STL manual, the status word of BEU), and its subscripts' checks are dropped as anywhere else: `A L 28.1; SAVE; BEU; JU A7d2; L #kidx; ITD; L L#1; >=D; A L 28.1; = L 28.1; TAK; ..` for `IF DB20003.o < tmpin12 THEN RETURN; END_IF; IF inwo3 <> (inwo3 OR inwo3) THEN arrv[kidx] := inin1;`, which the lifter printed as `OK := INT_TO_DINT(kidx) >= 1 AND OK` statements recompiling to `L #kidx; ITD` where the code has `TAK` (the pairwise fuzzer, seed 1190's FC21571; rc1121zq reads it equal).", [
    ('RETURNED_DEAD_CHECK_FB_CALLEES', [(20002, 'oracle/fz1121s1151', 'fz1121s1151', 'FB')], True),
    ('RETURNED_DEAD_CHECK_DBS', [(20003, 'oracle/fz1121s1151', 'fz1121s1151')], 'db'),
    ('RETURNED_DEAD_CHECKS', [(21571, 'oracle/fz1121s1151', 'fz1121s1151', 'FC')], True)]))
FAMILIES.append(('held_right_operands', "A constant a variable holds that `TAK` brings back as a comparison's right operand is that variable: `tmpch13 := 'A'; IF inch19 <> tmpch13` is `L B#16#41; T #tmpch13; L #inch19; TAK; <>I` (the pairwise fuzzer, seed 1162's FC20461, which the lifter printed `inch19 <> 'A'`; that text recompiled to `L #inch19; L B#16#41; <>I`, fz1121s1151_r). The compiler loads a literal on the right again, `outin6 := 10; UNTIL outin11 > 10` is `T #outin6; TAK; L 10; >I` (oracle lift434 FB10200, not a row: lifted without its project it prints its ELSIF as ELSE IF), and a constant on the left stays a literal, a CASE label `statin13 := 7; CASE kidx OF 7..9` being `L 7; T #statin13; L #kidx; <=I` (lift433 FB10194). rc1121zq reads FC20461 equal, mn20a FB10194.", [
    ('HELD_RIGHT_OPERAND_CALLEES', [(20001, 'oracle/fz1121s1151', 'fz1121s1151', 'FC')], True),
    ('HELD_RIGHT_OPERAND_FB_CALLEES', [(20002, 'oracle/fz1121s1151', 'fz1121s1151', 'FB')], True),
    ('HELD_RIGHT_OPERAND_DBS', [(20003, 'oracle/fz1121s1151', 'fz1121s1151')], 'db'),
    ('HELD_RIGHT_OPERANDS', [(20461, 'oracle/fz1121s1151', 'fz1121s1151', 'FC')], True),
    ('HELD_RIGHT_OPERAND_LITERALS', [(10194, 'oracle/lift433', 'lift433', 'FB')], True)]))

FAMILIES.append(('char_mask_copy', "An INT's mask copied right after it is INT_TO_CHAR, whose outer conversion copies after the store (oracle lift678 FC14762, FB14776; INT_TO_CHAR alone copies after the store only, FC14752), so that copy is the outer conversion's and not the fold of a constant the next statement loads: `AW W#16#FF; CLR; A L 36.1; SAVE; T #outby13; SAVE; L 1; T DB20003.DBW 0` for `outby13 := CHAR_TO_BYTE(INT_TO_CHAR(inin1)); FB20002.DB20003(a := tmpin19 / tmpin19)`, refused as SharedCopy while the mask had no type (the pairwise fuzzer, seed 1137's FC21057; rc1121zp reads it equal).", [
    ('CHAR_MASK_COPY_FB_CALLEES', [(20002, 'oracle/fz1121s1111', 'fz1121s1111', 'FB')], True),
    ('CHAR_MASK_COPY_DBS', [(20000, 'oracle/fz1121s1111', 'fz1121s1111'), (20003, 'oracle/fz1121s1111', 'fz1121s1111')], 'db'),
    ('CHAR_MASK_COPIES', [(21057, 'oracle/fz1121s1111', 'fz1121s1111', 'FC')], True)]))
FAMILIES.append(('function_before_saved_flag', "The end's lone `SAVE` copies the bounds checks' flag through a REAL function or a shift as through the arithmetic, both leaving RLO and BR alone: `outre9 := LN(INT_TO_REAL(arrv[kidx]))` last is `<=D; A L 28.1; = L 28.1; TAK; L L#1; -D; L L#16; *D; LAR1; L LW [AR1,P#20.0]; ITD; DTR; LN; T #outre9; SAVE; BE`, refused as UnknownState at the `SAVE` while only the arithmetic counted as quiet; the pairwise fuzzer's FB21434 (seed 1186; rc1121zq reads it equal).", [
    ('FUNCTION_BEFORE_SAVED_FLAG_CALLEES', [(20001, 'oracle/fz1121s1151', 'fz1121s1151', 'FC')], True),
    ('FUNCTION_BEFORE_SAVED_FLAG', [(21434, 'oracle/fz1121s1151', 'fz1121s1151', 'FB')], True)]))
FAMILIES.append(('folded_time_constants', "A TIME the source made from a DINT takes no code, so the copy of the flag its function made is all the code keeps of it, and a `L T#5MS` is that function's fold: `oxt := DINT_TO_TIME(ixd) + DINT_TO_TIME(DINT#5)` at `Scl_SetOKFlag:='y'` is `..; L T#5MS; +D; SAVE`, where a bare TIME literal copies nothing and lifts as it stands, and `Scl_CreateDebugInfo` changes none of it (FC14816 against FC14818). Without the rule the constant names no function and the block is refused `FoldedFunction` (oracle lift678 FC14817, the run's FC14816/FC14818; the pairwise fuzzer, seed 1076's FC20216, `DINT_TO_TIME(DINT#0 / outdi9)`; seed 75's FC20034 is the contrast: its `tmpti19 := T#1S` writes no function, only the literal's own copy, and the rule reads it as DINT_TO_TIME(1000) too, the same value). The millis of the literal are the DINT the function took, so `DINT_TO_TIME(0)` and `DINT_TO_TIME(DINT#5)` are the spellings the code gives back.", [
    ('FOLDED_TIME_FCS', [(14817, 'oracle/lift678', 'lift678', 'FC')]
     + [(20216, 'oracle/fz1121s1071', 'fz1121s1071', 'FC')], True),
    ('FOLDED_TIME_WITHOUT_THE_OPTION', [(14816, 'oracle/lift678', 'lift678', 'FC'),
                                        (14818, 'oracle/lift678', 'lift678', 'FC')], True)]))

FAMILIES.append(('day_arith_conversions', "TIME_OF_DAY plus a TIME whose operands the source writes as codeless conversions: `DINT_TO_TOD(ixd) + ixt` loads as the two DINTs they are and the day template reads them back as the conversions the source wrote, which is the only way the template is chosen. Scl_SetOKFlag adds the conversion's range check, `PUSH; AD DW#16#80000000; TAK; JP c; L DW#16#5265BFF; <=D; TAK; JC b`, which is dropped with the other checks. Optimized and unoptimized, with and without Scl_CreateDebugInfo, and with the option (oracle lift678 FC14812, FC14813, FC14814, FC14815).", [
    ('DAY_ARITH_CONVERSIONS', [(n, 'oracle/lift678', 'lift678', 'FC') for n in (14812, 14813, 14814, 14815)], False)]))

FAMILIES.append(('reloads_two_statements_after', "Scl_CreateDebugInfo loads a variable again two statements after its load, `L #x; T #a; L #y; T #b; L #x; T #c` where the code without the option takes the value back out of ACCU1 with `TAK`; the same source at debug=n is FB17872/FB17874 (`tmpinres := DINT_TO_INT(tmpdires); outin7 := DINT_TO_INT(indi19); tmpdw13 := DINT_TO_DWORD(tmpdires)`). The reload is what the option adds, not the `TAK`: its own comment names the pair. m4m20a reads all four equal.", [
    ('RELOADS_TWO_STATEMENTS', [(n, 'oracle/lift755', 'lift755', 'FB') for n in (17871, 17873)], True),
    ('RELOADS_TWO_STATEMENT_TAKS', [(n, 'oracle/lift755', 'lift755', 'FB') for n in (17872, 17874)], True)]))

FAMILIES.append(('reload_before_a_unary', "Scl_CreateDebugInfo loads a variable again right before a unary that replaces ACCU1, where the code without the option reads what the store left there: `a := DINT_TO_WORD(x); x := -x` is `L #x; T #a; L #x; NEGD; T #x` with the option, `L #x; T #a; NEGD; T #x` without (oracle fz1120s1191 FB20174, whose source declares the option: the recompile is DIFF without it and equal with it). A comparison after the reload is no sign, both its operands being loaded either way.", [
    ('RELOAD_BEFORE_A_UNARY_CALLEES', [(20002, 'oracle/fz1120s1191', 'fz1120s1191', 'FB')], True),
    ('RELOAD_BEFORE_A_UNARY_DBS', [(20000, 'oracle/fz1120s1191', 'fz1120s1191'), (20003, 'oracle/fz1120s1191', 'fz1120s1191')], 'db'),
    ('RELOAD_BEFORE_A_UNARY', [(20174, 'oracle/fz1120s1191', 'fz1120s1191', 'FB')], True)]))
FAMILIES.append(('bounds_after_a_flag_store', "Scl_MonitorArrayLimits: Scl_CreateDebugInfo adds a negative bound to a subscript whose own RLO store sits between the widening and the bound, `ITD; = L 34.2; L L#-1; +D; L L#16; *D` for `(inwo24 = W#1) XOR (inin21 > arrv[kidx])`; the code without the option subtracts, `ITD; = L 34.2; L L#1; -D`, so the bound tells the option (oracle fz1120s1231 FC21455, whose source declares it).", [
    ('BOUNDS_AFTER_A_FLAG_STORE_CALLEES', [(20002, 'oracle/fz1120s1231', 'fz1120s1231', 'FB')], True),
    ('BOUNDS_AFTER_A_FLAG_STORE_DBS', [(20000, 'oracle/fz1120s1231', 'fz1120s1231'), (20003, 'oracle/fz1120s1231', 'fz1120s1231')], 'db'),
    ('BOUNDS_AFTER_A_FLAG_STORE', [(21455, 'oracle/fz1120s1231', 'fz1120s1231', 'FC')], True)]))

FAMILIES.append(('byte_widened_into_a_comparison', "A BYTE widened for a comparison with a WORD, its widening loaded first, is `L #w; L #b; AD DW#16#FF; TAK; TAK; <>I` for `w <> BYTE_TO_WORD(b)` — the two `TAK`s are the option's argument mark; loaded second it is the source's order, `L #b; AD DW#16#FF; L #w; TAK; <>I` (oracle fz1119n199 FC20217, which lifts right). Lifted as the comparison's numbers the first form gave `WORD_TO_INT(w) <> BYTE_TO_INT(b)`, whose recompile adds `L #w` (oracle fz1120s1191 FB21002).", [
    ('BYTE_WIDENED_INTO_A_COMPARISON_CALLEES', [(20002, 'oracle/fz1120s1191', 'fz1120s1191', 'FB')], True),
    ('BYTE_WIDENED_INTO_A_COMPARISON_DBS', [(20000, 'oracle/fz1120s1191', 'fz1120s1191'), (20003, 'oracle/fz1120s1191', 'fz1120s1191')], 'db'),
    ('BYTE_WIDENED_INTO_A_COMPARISON', [(21002, 'oracle/fz1120s1191', 'fz1120s1191', 'FB')], True)]))
FAMILIES.append(('compared_held_operands', "Two comparison operands that would print as one variable are told apart as arithmetic's are: the code holds the variable once, so unless both ACCUs hold its own load the operand that is no load of it prints as the variable it loads. `outwo7 := inwo21; outbo8 := (outwo7 = inwo21) & (outwo7 = 16#FF)` is `L #inwo21; T #outwo7; L #outwo7; TAK; ==I`, which printed `outwo7 = outwo7` and recompiled to `L #outwo7; PUSH` in place of the `TAK` (the pairwise fuzzer, seed 1191's FB21181, mn20b DIFF); `t := xa; r5 := t + xa` is the same shape in arithmetic, `L #xa; T #t; L #t; TAK; +I` (oracle lift623 FB1154, which prints `t + xa`). The rule's other rows are the pairwise fuzzer's FB20030/seed 487, FB20584/seed 503 and FB20409/seed 887, each printed `tmpwo13 <> tmpwo13` or alike and now its source's own operands. A comparison whose code loads both operands is no row of it and stays: `statwo21 := inwo3; IF NOT (inwo3 = statwo21)` (fuzzer, seed 1191's FB20772), and a genuine `v = v` keeps both, `statbo11 := inbo5 AND (statdi13 > statdi13)` (oracle lift428 FB10083) as `outre5 < outre5` (FB10090).", [
    ('COMPARED_HELD_OPERAND_FB_CALLEES', [(20002, 'oracle/fz1120s1191', 'fz1120s1191', 'FB')], True),
    ('COMPARED_HELD_OPERAND_CALLEES', [(20001, 'oracle/fz1120s1191', 'fz1120s1191', 'FC')], True),
    ('COMPARED_HELD_OPERAND_DBS', [(20000, 'oracle/fz1120s1191', 'fz1120s1191'),
                                   (20003, 'oracle/fz1120s1191', 'fz1120s1191')], 'db'),
    ('COMPARED_HELD_OPERANDS', [(21181, 'oracle/fz1120s1191', 'fz1120s1191', 'FB'),
                               (20584, 'oracle/fz1119n503', 'fz1119n503', 'FB')], True),
    # c5b, c5d: kept_reload no longer fires on a reload that is the compared
    # operand (t4m-4), so 20030 lifts with no pragma; 20409 keeps one from the
    # WEAK subtracted_bound sign, not from kept_reload.
    ('COMPARED_HELD_OPERANDS_FALSE_SIGN', [(20030, 'oracle/fz1119n487', 'fz1119n487', 'FB'),
                                          (20409, 'oracle/fz1119n887', 'fz1119n887', 'FB')], True),
    ('COMPARED_HELD_OPERAND_RELOADS', [(20772, 'oracle/fz1120s1191', 'fz1120s1191', 'FB'),
                                       (10083, 'oracle/lift428', 'lift428', 'FB')], 'unverified')]))

FAMILIES.append(('a_case_end_before_a_loop_head', "A CASE's end has its `CLR` whether or not Scl_CreateDebugInfo is on, so a `CLR` entered by the IF's `JCN` alone and falling into a loop head is not the option's sign when the branch above it ends in a jump that skips it: `JC A7d4; JU A7d1; JU A7d4; JU A7d5` with the option, a bare `JC A7d1` without (oracle fz1120s1271 FC20457, which lifted with the pragma and DIFFed; `flipped debug=n: equal`).", [
    ('A_CASE_END_BEFORE_A_LOOP_HEAD_CALLEES', [(20002, 'oracle/fz1120s1271', 'fz1120s1271', 'FB')], True),
    ('A_CASE_END_BEFORE_A_LOOP_HEAD_DBS', [(20000, 'oracle/fz1120s1271', 'fz1120s1271'), (20003, 'oracle/fz1120s1271', 'fz1120s1271')], 'db'),
    ('A_CASE_END_BEFORE_A_LOOP_HEAD', [(20457, 'oracle/fz1120s1271', 'fz1120s1271', 'FC')], True)]))

FAMILIES.append(('nested_whole_element', "A whole element of an ARRAY OF STRUCT nested in an ARRAY OF STRUCT, `buf[i] := DB.rec[r].steps[i]`, is read or written as the double words of the inner element through the pointer `(r - lower) * outer + offset + (i - lower) * inner`: the inner element is a record of its own, named by both subscript groups (oracle lacc1204 FB7101, FB7102, FC7103, FC7104).", [
    ('NESTED_WHOLE_ELEMENT_DBS', [(7100, 'oracle/lacc1204', 'lacc1204')], 'db'),
    ('NESTED_WHOLE_ELEMENT', [(7101, 'oracle/lacc1204', 'lacc1204', 'FB'), (7102, 'oracle/lacc1204', 'lacc1204', 'FB'), (7103, 'oracle/lacc1204', 'lacc1204', 'FC'), (7104, 'oracle/lacc1204', 'lacc1204', 'FC')], True)]))
FAMILIES.append(('repeat_if_jump', "An IF in a REPEAT whose THEN ends in EXIT, RETURN or GOTO, followed by statements before the UNTIL: the latch holding those statements is not an ELSE of the IF, whatever the THEN holds (CASE without ELSE, an assignment, a nested IF .. ELSE) and whatever loop the REPEAT sits in (oracle lcase1204b; each lifted block compiled again equal, round lcb1204r).", [
    ('REPEAT_IF_JUMP', [(25510, 'oracle/lcase1204b', 'lcase1204b', 'FC'), (25511, 'oracle/lcase1204b', 'lcase1204b', 'FC'), (25512, 'oracle/lcase1204b', 'lcase1204b', 'FC'), (25513, 'oracle/lcase1204b', 'lcase1204b', 'FC'), (25514, 'oracle/lcase1204b', 'lcase1204b', 'FC'), (25515, 'oracle/lcase1204b', 'lcase1204b', 'FC'), (25516, 'oracle/lcase1204b', 'lcase1204b', 'FC'), (25517, 'oracle/lcase1204b', 'lcase1204b', 'FC'), (25518, 'oracle/lcase1204b', 'lcase1204b', 'FC'), (25519, 'oracle/lcase1204b', 'lcase1204b', 'FC'), (25520, 'oracle/lcase1204b', 'lcase1204b', 'FB'), (25521, 'oracle/lcase1204b', 'lcase1204b', 'FB')], True)]))
FAMILIES.append(('an_identity_kept_on_a_formal', "A formal's identity that the source writes out is kept only with Scl_CreateDebugInfo, `L #outdi4; L 0; +I` for `0 + DINT_TO_INT(outdi4)` and `L #inch6; L 1; *I` for `CHAR_TO_INT(inch6) * 1`; without the option the compiler folds it away (oracle fz1120s1271 FC20711, FC20828, both DIFF until the sign was read; `flipped debug=y: equal`). Of the 6150 optimized blocks the oracle compiled, 115 keep an identity and every one of them declares the option.", [
    ('AN_IDENTITY_KEPT_ON_A_FORMAL_CALLEES', [(20002, 'oracle/fz1120s1271', 'fz1120s1271', 'FB')], True),
    ('AN_IDENTITY_KEPT_ON_A_FORMAL_DBS', [(20000, 'oracle/fz1120s1271', 'fz1120s1271'), (20003, 'oracle/fz1120s1271', 'fz1120s1271')], 'db'),
    ('AN_IDENTITY_KEPT_ON_A_FORMAL', [(n, 'oracle/fz1120s1271', 'fz1120s1271', 'FC') for n in (20711, 20828)], True)]))
FAMILIES.append(('char_stored_as_byte', "CHAR_TO_BYTE is no code, so a CHAR stored into a BYTE leaves ACCU1 holding the BYTE variable and the next use of that variable is the value, not the conversion again: `tmpby11 := CHAR_TO_BYTE(inch20); tmpby11 := WORD_TO_BYTE(inwo17) OR (tmpby11 OR tmpby11)` is `L #inch20; T #tmpby11; L #inwo17; AW W#16#FF; OW; T #tmpby11`, which the lifter printed `CHAR_TO_BYTE(inch20) OR WORD_TO_BYTE(inwo17)` and recompiled with an extra `L #inch20` (the pairwise fuzzer, seed 1271's FC21544, round mn20d DIFF MC5CODE). The same store is the value a `T #v; T #v` copies twice, `tmpby14 := CHAR_TO_BYTE(outch10); tmpby14 := tmpby14` (seed 1271's FB20930) and `tmpby15 := CHAR_TO_BYTE(statch24); tmpby15 := tmpby15` (seed 199's FB20068), and a BYTE mask's operand, `outby8 := CHAR_TO_BYTE(inch29); statin25 := BYTE_TO_INT(outby8)` (seed 1271's FB20421), as the OR of two BYTEs is `tmpby13 = B#16#30` (seed 1151's FB21243) and `IF statby24 <> INT_TO_BYTE(outin8)` (seed 791's FB20017). A comparison with a CHAR is still one of CHARs, `code := CHAR_TO_BYTE(key); IF key = sep` is `L #key; T #code; L #sep; ==I` (oracle lift88h FB 2894, whose row must stay).", [
    ('CHAR_STORED_AS_BYTE_FB_CALLEES', [(20002, 'oracle/fz1120s1271', 'fz1120s1271', 'FB')], True),
    ('CHAR_STORED_AS_BYTE_CALLEES', [(20001, 'oracle/fz1120s1271', 'fz1120s1271', 'FC')], True),
    ('CHAR_STORED_AS_BYTE_DBS', [(20000, 'oracle/fz1120s1271', 'fz1120s1271'),
                                 (20003, 'oracle/fz1120s1271', 'fz1120s1271')], 'db'),
    ('CHAR_STORED_AS_BYTE', [(21544, 'oracle/fz1120s1271', 'fz1120s1271', 'FC'),
                             (20930, 'oracle/fz1120s1271', 'fz1120s1271', 'FB'),
                             (20421, 'oracle/fz1120s1271', 'fz1120s1271', 'FB'),
                             (20068, 'oracle/fz1119n199', 'fz1119n199', 'FB'),
                             (21243, 'oracle/fz1121s1151', 'fz1121s1151', 'FB'),
                             (20017, 'oracle/fz1119n791', 'fz1119n791', 'FB')], True)]))

FAMILIES.append(('folded_jump_run', "The code after a folded branch whose own `JU` the compiler left in front of the next arm: `IF NOT b THEN .. ELSIF c XOR c THEN x := 1; ELSE y := 2; END_IF` is `.. JU A7df; JU A7e0; L 1; T #x; JU A7df; A7e0: L 2; T #y; A7df:`, where the ELSE's only predecessor is the dead `JU A7e0`. The walk refused it as Unreachable and the parse could not see the fold's head, so the block did not lift (the pairwise fuzzer, seed 1231's FC20306 — the only three runs of 2805 that refused this way are it and seed 455's FC20541, FC20457).", [
    ('FOLDED_JUMP_RUN_CALLEES', [(20001, 'oracle/fz1120s1231', 'fz1120s1231', 'FC')], True),
    ('FOLDED_JUMP_RUN_DBS', [(20000, 'oracle/fz1120s1231', 'fz1120s1231')], 'db'),
    ('FOLDED_JUMP_RUNS', [(20306, 'oracle/fz1120s1231', 'fz1120s1231', 'FC')], True)]))

FAMILIES.append(('dead_element_index', "Scl_MonitorArrayLimits keeps the check of an element whose value the compiler folded away, so the index is staged and no `LAR1` reads it: `outin11 := arrv[kidx] * (outin11 MOD 1)` is `..; L L#1; -D; L L#16; *D; L 0; T #outin11; TAK; T LD 32` with `LD 32` never loaded, the set-aside `arv[ixi] * 0` has inside an IF (oracle pr1123p FC23635), and lifts as `outin11 := arrv[kidx] * 0 + 0` (the pairwise fuzzer, seed 83's FB20085; seed 39's FB20030, `0 MOD arrv[..]`), as `oxi := arv[ixi] * 0` and `oxi := 0 * arv[ixi]` are one body (oracle lift680 FB14900, FB14902) and `iy := av[ki] MOD 1` is `*D; L 0; T #iy; CLR` (lift653 FC1654). An element whose index the statement then reads through AR1 lifts: `tmpin11 := (100 * arrv[kidx]) / 2` (seed 83's FB20048), `outin10 := .. / (outin10 * arrv[4])` (seed 1117s6's FC20029), `tmpin12 := (0 MOD arrv[4]) * rec.mint` beside `arrv[1]` (oracle lift526 FC12974, which lifts with bin/lf187 but is no row: its text differs from its source elsewhere).", [
    ('DEAD_ELEMENT_INDEX_CALLEES', [(20001, 'oracle/fz1119n83', 'fz1119n83', 'FC')], True),
    ('DEAD_ELEMENT_INDEX_FBS', [(20002, 'oracle/fz1119n83', 'fz1119n83', 'FB')], True),
    ('DEAD_ELEMENT_INDEX_DBS', [(20000, 'oracle/fz1119n83', 'fz1119n83'),
                                (20003, 'oracle/fz1119n83', 'fz1119n83')], 'db'),
    ('DEAD_ELEMENT_INDEX', [(20048, 'oracle/fz1119n83', 'fz1119n83', 'FB'),
                            (20029, 'oracle/fz1117s6', 'fz1117s6', 'FC')], True),
    ('DEAD_ELEMENT_INDEX_FOLDED', [(20085, 'oracle/fz1119n83', 'fz1119n83', 'FB')], 'unverified'),
    ('DEAD_ELEMENT_INDEX_REFUSED', [(20030, 'oracle/fz1117n39', 'fz1117n39', 'FB')], True)]))
FAMILIES.append(('narrowed_actual_copy', "A narrowing's second copy of the same load stages the call's actual, not the next statement's folded function: `outdw11 := DINT_TO_DWORD(indi3); inst(a := DINT_TO_INT(indi3))` is `L #indi3; T #outdw11; A L 28.1; SAVE; PUSH; AD DW#16#FFFF8000; ..; TAK; CLR; A L 28.1; SAVE; T #inst.a`, where the first copy is the store's and the second the narrowing's, and the statement has no constant left for a fold to take (the pairwise fuzzer, seed 1231's FB20593, refused as FoldedFunction).", [
    ('NARROWED_ACTUAL_COPY_CALLEES', [(20001, 'oracle/fz1120s1231', 'fz1120s1231', 'FC')], True),
    ('NARROWED_ACTUAL_COPY_FBS', [(20002, 'oracle/fz1120s1231', 'fz1120s1231', 'FB')], True),
    ('NARROWED_ACTUAL_COPY_DBS', [(20000, 'oracle/fz1120s1231', 'fz1120s1231')], 'db'),
    ('NARROWED_ACTUAL_COPY', [(20593, 'oracle/fz1120s1231', 'fz1120s1231', 'FB')], True)]))

FAMILIES.append(('a_stored_value_taken_for_commutative', "A stored value the option carried in ACCU2 and took back with `TAK` for a commutative operation, `T #kv; L #kyc; BTI; TAK; +I` for `kv := WORD_BCD_TO_INT(kxs); kr := kv + WORD_BCD_TO_INT(kyc)` against `T #kv; L #kyc; BTI; +I` without the option (oracle lift802 FB18645, FB18646; the naming probe's twin pairs, lift800-lift802). The anchor is the store, so the target must be a variable the compiler holds: an FC's IN/OUT formal is not, and the code is the same either way for those.", [
    ('A_STORED_VALUE_TAKEN_FOR_COMMUTATIVE', [(18645, 'oracle/lift802', 'lift802', 'FB'),
                                              (18646, 'oracle/lift802', 'lift802', 'FB')], True)]))

FAMILIES.append(('a_while_true_takes_two_labels', "A `WHILE TRUE` takes two labels like a live-condition one -- the head and an exit the fold never takes -- so the statements after it start at head+2, whatever CONTINUE and EXIT the body holds. Run pr1124g (the t6g-7 probe) is the only source of the number: its blocks are one loop followed by two IFs of one label each, so `A #bin1; JCN A7dN` names what the loop left. FC24501/FC24502 (no EXIT) leave A7d2, FC24503/FC24504 (an EXIT in an IF, lift6 FC1863's shape) A7d3, FC24505/FC24506 (a CONTINUE) A7d3, FC24507/FC24508 (both, lift7h FC1876's shape) A7d4, FC24509/FC24510 (a bare EXIT) A7d2, and FC24511/FC24512 are the live-condition control (A7d3, head+2 as already known). No corpus block numbers a statement after a `WHILE TRUE`, so dropping the guard moves no lifted text there; `structure/numbered.rs`'s own test carries the numbers.", [
    ('A_WHILE_TRUE_TAKES_TWO_LABELS', [(n, 'oracle/pr1124g', 'night/req/t6g-7/src', 'FC') for n in range(24501, 24513)], True)]))

FAMILIES.append(('call_output_operand_order', "An operand the code reads back from a call's scratch cell is no evaluated one: the call wrote it where the source evaluated it, so it neither counts as a spill nor puts the other operand first. `outre9 := DINT_TO_REAL(tmpdires) + INT_TO_REAL(statin19)` of a block whose `FC20001` writes its in/out `statin19` is `T #statin19; ..; UC FC 20001; LAR2 LD 22; L #tmpdires; DTR; TAK; ITD; DTR; +R`: `tmpdires` sits in LW 20 as the call's argument, so the old rule took it for a spilled left operand and printed the source's right one first, the sum of `DINT_TO_REAL(INT_TO_DINT(statin19))` and `DINT_TO_REAL(tmpdires)`, which recompiles to `L #statin19; ITD; DTR; L #tmpdires; DTR; +R` (the pairwise fuzzer, seed 1117s6's FB20040, round c7f DIFF both ways). The two operands a call result and its own in/out are ordered by the call: `last := FC2021(x := a, neg := m, acc := keep); r := keep + last` puts `keep` first although `keep` is FC2021's input and `last` its result (oracle lift15h FB1736).", [
    ('CALL_OUTPUT_OPERAND_ORDER_CALLEES', [(20001, 'oracle/fz1117s6', 'fz1117s6', 'FC')], True),
    ('CALL_OUTPUT_OPERAND_ORDER', [(20040, 'oracle/fz1117s6', 'fz1117s6', 'FB')], True)]))

FAMILIES.append(('a_comparison_operand_taken_from_the_store', "A comparison's operand taken from ACCU2 by `TAK`, `T #kv; L #ky; TAK; ==R` for `kv := kx; kb := ky = kv` (oracle lift801 FB18943), against `T #kv; L #ky; L #kv; ==R` without the option (FB18944). A CASE label is the same bytes and no sign: its comparison is followed by the table read (fz1117a FB20012). A store whose value is a **global DB** read is no held value: `L DBW 2; T #tmpin14; L #inwo3; TAK; ==I` for `tmpin14 := DB20003.o; IF inwo3 = INT_TO_WORD(tmpin14)` keeps the `TAK` with and without the option, so the sign is not the option's (oracle fz1124s1511 FC20781 against its recompilation fz1124s1511_r).", [
    ('A_COMPARISON_OPERAND_TAKEN_FROM_THE_STORE', [(18943, 'oracle/lift801', 'lift801', 'FB'),
                                                   (18944, 'oracle/lift801', 'lift801', 'FB')], True),
    ('A_COMPARISON_OPERAND_TAKEN_FROM_DB_CALLEES', [(20001, 'oracle/fz1124s1511', 'fz1124s1511', 'FC')], True),
    ('A_COMPARISON_OPERAND_TAKEN_FROM_DB_FB_CALLEES', [(20002, 'oracle/fz1124s1511', 'fz1124s1511', 'FB')], True),
    ('A_COMPARISON_OPERAND_TAKEN_FROM_DB_DBS', [(20000, 'oracle/fz1124s1511', 'fz1124s1511'),
                                                (20003, 'oracle/fz1124s1511', 'fz1124s1511')], 'db'),
    ('A_COMPARISON_OPERAND_TAKEN_FROM_DB', [(20781, 'oracle/fz1124s1511', 'fz1124s1511', 'FC')], True)]))

FAMILIES.append(('held_constant_literal', "A constant a variable holds is printed as the variable, which is the code without Scl_CreateDebugInfo (`o := 0; f(a := o / t)` is `L 0; T #o; L #t; /I`, oracle lift437 FB10274) but not always with it: where the compiler took the value from ACCU1 with no instruction and no `TAK` ever moved it, only the literal fits, and the variable would be an `L` the code has not. `kv := 5; kr := 5 * ky` is `L 5; T #kv; L #ky; *I` (the probe's FB18759, its n twin FB18760 the same bytes), as `DINT#70000 - ky` (FB18693), `ky * 2.5` (FB18769), `DINT#70000 + DWORD_TO_DINT(kys)` (FC18627), `W#16#F0 AND INT_TO_BCD_WORD(kyc)` (FB18895) and `DINT_TO_DWORD(kys) AND DW#16#F0F0` (FB18903) are; a value a `TAK` put in ACCU1 is the variable, `kv * ky` (FB18755), `DINT_TO_REAL(kyc) + kv` (FB18635), `kv + INT_TO_DINT(kyc)` (FC18621), and a held constant beside another literal keeps its name, `kv + 7` (FB18632), `kv = 7` (FC18954), `kv + 2.5` (FC18646), `kv + (ky + kz)` (FB18648), as SCL folds an operation of two constants into one.", [
    ('HELD_CONSTANT_LITERAL', [(18759, 'oracle/lift801', 'lift801', 'FB'),
                               (18760, 'oracle/lift801', 'lift801', 'FB'),
                               (18693, 'oracle/lift801', 'lift801', 'FB'),
                               (18769, 'oracle/lift801', 'lift801', 'FB'),
                               (18633, 'oracle/lift801', 'lift801', 'FB'),
                               (18627, 'oracle/lift802', 'lift802', 'FC'),
                               (18629, 'oracle/lift800', 'lift800', 'FC'),
                               (18895, 'oracle/lift800', 'lift800', 'FB'),
                               (18903, 'oracle/lift802', 'lift802', 'FB')], True),
    ('HELD_CONSTANT_NAMED', [(18755, 'oracle/lift802', 'lift802', 'FB'),
                             (18635, 'oracle/lift802', 'lift802', 'FB'),
                             (18621, 'oracle/lift802', 'lift802', 'FC'),
                             (18632, 'oracle/lift800', 'lift800', 'FB'),
                             (18954, 'oracle/lift800', 'lift800', 'FC'),
                             (18646, 'oracle/lift800', 'lift800', 'FC'),
                             (18648, 'oracle/lift800', 'lift800', 'FB')], True)]))

FAMILIES.append(('held_constant_folds', "A held constant that no `TAK` moved keeps its variable name where the literal would fold away or combine with another constant in the same associative chain: `0 / t` (`lift437 FB10274`, `lift750b FC17547`), `0 MOD t` and `1 MOD t` without Scl_CreateDebugInfo (`lift750b FC17550`, `FC17565`), `0 OR t` (`fz1121s1031 FB21265`, `fz1121s903 FB20240`), `0 XOR t` (`fz1119n711 FC20089`), `0 AND t` / `all-ones AND/OR t` (`lift750b FC17521-36`), `DW#16#FFFF OR (tmpdw10 OR DW#16#1)` (`fz1119n551 FB20135`, associative fold like `16#1 OR (outdw6 OR 16#FFFF)` in `fz1117s6 FC20006`), and `tmpdw8 AND (tmpdw8 AND indw15)` (`fz1120s1191 FC21417`, ACCU2 reused across `AD; AD`).", [
    ('HELD_CONSTANT_FOLD_CALLEES', [(10261, 'oracle/lift437', 'lift437', 'FC'),
                                    (20001, 'oracle/fz1121s1031', 'fz1121s1031', 'FC')], True),
    ('HELD_CONSTANT_FOLD_FBS', [(20002, 'oracle/fz1121s1031', 'fz1121s1031', 'FB')], True),
    ('HELD_CONSTANT_FOLD_DBS', [(10260, 'oracle/lift437', 'lift437'),
                                (20000, 'oracle/fz1121s1031', 'fz1121s1031'),
                                (20003, 'oracle/fz1121s1031', 'fz1121s1031')], 'db'),
    ('HELD_CONSTANT_FOLDS', [(10274, 'oracle/lift437', 'lift437', 'FB'),
                             (21265, 'oracle/fz1121s1031', 'fz1121s1031', 'FB'),
                             (21417, 'oracle/fz1120s1191', 'fz1120s1191', 'FC'),
                             (20089, 'oracle/fz1119n711', 'fz1119n711', 'FC'),
                             (20135, 'oracle/fz1119n551', 'fz1119n551', 'FB'),
                             (20240, 'oracle/fz1121s903', 'fz1121s903', 'FB')], 'unverified')]))

FAMILIES.append(('copies_after_a_narrowing_store', "A copy of the OK flag right after a narrowing store whose statement ends there belongs to the next statement's opener, not to the held value, which the store already converted: `TAK; T #tmpinres; CLR; A L 30.1; SAVE; SAVE; L #rec.mdword; T #rec.mdword` for `tmpinres := DINT_TO_INT(tmpdi13 + tmpdi13); rec.mdword := rec.mdword OR DINT_TO_DWORD(DINT#0)`, the `OR 0` folded away (fz1119n391 FC20539), and `SAVE; L #arrv[1]; TAK; T LW 36; TAK` for `arrv[1] := DINT_TO_INT(tmpdi8) - (arrv[1] MOD inin3)` (fz1119n551 FC20444). A conversion after the copy makes it the held value's, `T #ti; SAVE` (oracle lift539 FC13124).", [
    ('COPIES_AFTER_A_NARROWING_STORE_CALLEES', [(20001, 'oracle/fz1119n391', 'fz1119n391', 'FC'),
                                                (20001, 'oracle/fz1119n551', 'fz1119n551', 'FC')], True),
    ('COPIES_AFTER_A_NARROWING_STORE_FBS', [(20002, 'oracle/fz1119n391', 'fz1119n391', 'FB'),
                                            (20002, 'oracle/fz1119n551', 'fz1119n551', 'FB')], True),
    ('COPIES_AFTER_A_NARROWING_STORE_DBS', [(20000, 'oracle/fz1119n391', 'fz1119n391'),
                                            (20003, 'oracle/fz1119n391', 'fz1119n391'),
                                            (20000, 'oracle/fz1119n551', 'fz1119n551'),
                                            (20003, 'oracle/fz1119n551', 'fz1119n551')], 'db'),
    ('COPIES_AFTER_A_NARROWING_STORES', [(20539, 'oracle/fz1119n391', 'fz1119n391', 'FC'),
                                         (20444, 'oracle/fz1119n551', 'fz1119n551', 'FC')], 'unverified')]))

FAMILIES.append(('held_right_operand_rlo', "A comparison's right operand held in ACCU2 and brought back by `TAK` stays its variable even when RLO instructions (`= L 34.2`) sit between `TAK` and the comparison: `tmpre13 := 2.0; IF (NOT outbo9) AND (rec.mreal = tmpre13)` is `L 2.0; T #tmpre13; CLR; A #outbo9; NOT; L #rec.mreal; TAK; = L 34.2; ==R` (the pairwise fuzzer, seed 1351's FC20510).", [
    ('HELD_RIGHT_OPERAND_RLO_CALLEES', [(20001, 'oracle/fz1120s1351', 'fz1120s1351', 'FC')], True),
    ('HELD_RIGHT_OPERAND_RLO_FBS', [(20002, 'oracle/fz1120s1351', 'fz1120s1351', 'FB')], True),
    ('HELD_RIGHT_OPERAND_RLO_DBS', [(20000, 'oracle/fz1120s1351', 'fz1120s1351'),
                                    (20003, 'oracle/fz1120s1351', 'fz1120s1351')], 'db'),
    ('HELD_RIGHT_OPERAND_RLO', [(20510, 'oracle/fz1120s1351', 'fz1120s1351', 'FC')], True)]))

FAMILIES.append(('leading_tak', "A constant brought from ACCU2 by a leading `TAK` before the operator loads its other operand prints as its literal: `tmpby16 := B#16#7F; DB20000.gchar := '0'; tmpby16 := B#16#7F XOR inby5` is `L B#16#7F; T #tmpby16; L B#16#30; T DB20000.DBB 19; TAK; L #inby5; XOW` (the pairwise fuzzer, seed 855's FC20199 with Scl_CreateDebugInfo, where the variable name reloads `#tmpby16`; without the option both spellings compile identically, `lift701 FB15601-FB15606`).", [
    ('LEADING_TAK_CALLEES', [(20001, 'oracle/fz1119n855', 'fz1119n855', 'FC')], True),
    ('LEADING_TAK_DBS', [(20000, 'oracle/fz1119n855', 'fz1119n855')], 'db'),
    ('LEADING_TAK', [(20199, 'oracle/fz1119n855', 'fz1119n855', 'FC')], True)]))

FAMILIES.append(('compared_held_right', "A comparison's right operand a store holds in ACCU1 and `TAK` brings back is never loaded, so with Scl_CreateDebugInfo the conversion without code is the left operand's: `kv := WORD_BCD_TO_INT(kxs); IF WORD_TO_INT(kys) = kv` is `T #kv; L #kys; TAK; ==I`, while `kys = INT_TO_WORD(kv)` loads `kv` again (oracle lift800 FB18983, FB19007, FC19047 against their recompile c10e).", [
    ('COMPARED_HELD_RIGHT', [(18983, 'oracle/lift800', 'lift800', 'FB'),
                             (19007, 'oracle/lift800', 'lift800', 'FB'),
                             (19047, 'oracle/lift800', 'lift800', 'FC')], True)]))

FAMILIES.append(('compared_converted_operands', "A comparison of two operands of one type after Scl_CreateDebugInfo's `TAK; TAK` converts both by one function without code, unless an operand is a conversion of the source's own: that conversion's code stands between it and the `TAK; TAK`, `INT_TO_DINT(x) = INT_TO_DINT(y)` is `L #x; ITD; L #y; ITD; TAK; TAK; ==D` and the DINTs compare as they are, as `kv = INT_TO_DINT(kyc)` after `T #kv` (the family matrix, mx1118b FC22356; oracle lift800 FC18933; the pairwise fuzzer, seed 1119's FC20440).", [
    ('COMPARED_CONVERTED_OPERANDS', [(22001, 'oracle/mx1118b', 'mx1118b', 'FC'),
                                     (22356, 'oracle/mx1118b', 'mx1118b', 'FC'),
                                     (18933, 'oracle/lift800', 'lift800', 'FC')], 'unverified')]))

FAMILIES.append(('orphan_looks_past_its_elsewhere', "A dead `JU` in front of the code a folded branch skips is the compiler's for a statement of that code, even when it goes elsewhere than the fold: `IF TRUE THEN ..; ELSE IF FALSE THEN x := FC(..); ELSIF c OR d THEN ..; ELSE ..; END_IF; END_IF` after a loop is `.. JU A7d2; JU A7d4; JU A7d5; L #x; ..; JU A7d4; A7d5: CLR; ..`, where the first two dead jumps end the loop's THEN and the third heads the fold; the inner IF's own `JU A7d4` goes to the IF's end, not to the fold's (the pairwise fuzzer, seed 1122's FB21102). The orphan's run is `run_head`'s only when the jumps go to one target.", [
    ('ORPHAN_LOOKS_PAST_CALLEES', [(20001, 'oracle/fz1122s1431', 'fz1122s1431', 'FC')], True),
    ('ORPHAN_LOOKS_PAST_DBS', [(n, 'oracle/fz1122s1431', 'fz1122s1431') for n in (20000, 20003)], 'db'),
    ('ORPHAN_LOOKS_PAST', [(21102, 'oracle/fz1122s1431', 'fz1122s1431', 'FB')], 'unverified')]))
FAMILIES.append(('converted_time_operands', "A DINT the source converts itself beside a TIME in a sum or difference is no DINT_TO_TIME's argument: `TRUNC(r) + TIME_TO_DINT(t)` is `L #r; TRUNC; L #t; TAK; TAK; +D` with Scl_CreateDebugInfo, where the operand the source does not convert takes the function, `DINT_TO_TIME(d) - t`.", [
    ('CONVERTED_TIME_OPERANDS_CALLEES', [(20001, 'oracle/fz1119n135', 'fz1119n135', 'FC'),
                                        (20002, 'oracle/fz1119n135', 'fz1119n135', 'FB')], True),
    ('CONVERTED_TIME_OPERANDS_DBS', [(20003, 'oracle/fz1119n135', 'fz1119n135')], 'db'),
    ('CONVERTED_TIME_OPERANDS', [(20123, 'oracle/fz1119n135', 'fz1119n135', 'FB')], True)]))
FAMILIES.append(('folded_constant_after_an_exit', "A copy of the OK flag after an error exit's landing (`= L n.1`) whose operation is no `NEGI`, before a constant the statement stores, is the folded function's, and the constant is named again: `A7dd: L #inin6; L W#16#0; >=I; TAK; JC I020; NEGI; JO I021; JU I020; I021: CLR; = L 32.1; I020: CLR; A L 32.1; SAVE; L 2; T LW 34` for `ABS(inin6) - FC20001(a := 2, ..)` keeps its bare `2`, since ABS's own `NEGI` landing is the template's copy and no fold's (fz1119n231 FC20520; fz1120s1191 FC21087). The fold's own landing is a product's: `I014: L L#16; *D; JO I015; JU I016; I015: CLR; = L 26.1; I016: CLR; A L 26.1; SAVE; L 255; T LW 30` for `FC20001(a := ABS(255), ..)` lifts `a := DINT_TO_INT(255)` (fz1119n823 FC20303, not a row here: it needs the run's DB and callee; the probe's twin is oracle pr1123a FC23230).", [
    ('FOLDED_CONSTANT_AFTER_AN_EXIT_CALLEES', [(20001, 'oracle/fz1119n823', 'fz1119n823', 'FC')], True),
    ('FOLDED_CONSTANT_AFTER_AN_EXIT', [(20520, 'oracle/fz1119n231', 'fz1119n231', 'FC')], 'unverified')]))
FAMILIES.append(('elsif_true', "A condition the compiler folds to TRUE leaves no test, and the compiler writes the branch's dead ELSE after the branch's `JU`, which ends with a `JU` of its own that it threads on: `IF cb THEN yo := 1; ELSIF TRUE THEN zo := 5; ELSE yo := 2; END_IF` at the end of a WHILE is `A #cb; JCN A7d2; L 1; T #yo; JU A7d0; A7d2: L 5; T #zo; JU A7d0; L 2; T #yo; JU A7d0` (oracle pr1122b FC23121-FC23126, byte for byte oracle lift748 FC17437, FC17445, FC17453, whose ELSIF is `NOT (ca XOR ca)`; without the loop FC23124 and its mirror `ELSIF FALSE` FC23126).", [
    ('ELSIF_TRUE', [(17437, 'oracle/lift748', 'lift748', 'FC'),
                    (17445, 'oracle/lift748', 'lift748', 'FC'),
                    (17453, 'oracle/lift748', 'lift748', 'FC'),
                    (23121, 'oracle/pr1122b', 'night/req/u1-1/src', 'FC'),
                    (23122, 'oracle/pr1122b', 'night/req/u1-1/src', 'FC'),
                    (23123, 'oracle/pr1122b', 'night/req/u1-1/src', 'FC'),
                    (23124, 'oracle/pr1122b', 'night/req/u1-1/src', 'FC'),
                    (23125, 'oracle/pr1122b', 'night/req/u1-1/src', 'FC'),
                    (23126, 'oracle/pr1122b', 'night/req/u1-1/src', 'FC')], True)]))

FAMILIES.append(('folded_constant_divisor', "A function SCL folds on a constant beside a TIME divides its DINT, and the constant it folded to is the INT under a widening: `d := TIME_TO_DINT(t) / ROUND(1.5)` is `L #t; SAVE; SAVE; L L#2; /D` (oracle pr1123f FC23147), the same statement without the fold `L #t; SAVE; L L#2; /D` (FC23148). A TIME the code computed itself keeps its quotient: `dur * k / 2` is `.. *D; .. /D` (probe FC2893).", [
    ('FOLDED_CONSTANT_DIVISOR', [(23147, 'oracle/pr1123f', 'night/req/u1-3/src', 'FC'),
                                 (23148, 'oracle/pr1123f', 'night/req/u1-3/src', 'FC')], 'unverified')]))

FAMILIES.append(('round_trip_index', "An index the source converts twice without code, INT_TO_WORD then WORD_TO_INT, is a round trip: both copies of the OK flag after the store are the value the store holds, so the DB member before it is the source's own and no absolute read's: `n := DB.p` with `a[WORD_TO_INT(INT_TO_WORD(n))]` is `L DBW 0; T #n; SAVE; SAVE; ITD; ..; LAR1 LD 10`, where a WORD source gives the same bytes with the round trip written (`n := WORD_TO_INT(DB.p)` against `n := WORD_TO_INT(DB.DW[0])`, byte for byte), so only the third copy tells an absolute read (oracle lift611 FC13869; pr1123c FC23127-FC23132, FC23130 staging the round trip in `pw` and FC23132 the bare `a[n]`).", [
    ('ROUND_TRIP_INDEX', [(13869, 'oracle/lift611', 'lift611', 'FC'),
                          (23127, 'oracle/pr1123c', 'night/req/u1-2/src', 'FC'),
                          (23128, 'oracle/pr1123c', 'night/req/u1-2/src', 'FC'),
                          (23129, 'oracle/pr1123c', 'night/req/u1-2/src', 'FC'),
                          (23130, 'oracle/pr1123c', 'night/req/u1-2/src', 'FC'),
                          (23132, 'oracle/pr1123c', 'night/req/u1-2/src', 'FC')], 'unverified'),
    ('ROUND_TRIP_INDEX_DBS', [(n, 'oracle/lift611', 'lift611') for n in range(13860, 13863)]
     + [(n, 'oracle/pr1123c', 'night/req/u1-2/src') for n in range(23120, 23124)], 'db')]))
FAMILIES.append(('held_operand_times', "A TIME operation whose one side ACCU1 holds from a store: the `TAK` brings that value back instead of loading it, so it was not evaluated for the operation and it is the source's left operand, `L #outti12; T #tmpti18; L #indi26; TAK; +D` for `outti12 + DINT_TO_TIME(indi26)`; the DINT beside it is DINT_TO_TIME's argument, so the other spelling `T #tmpti14; L #tmpdires; +D` keeps `DINT_TO_TIME(tmpdires)` on the left.", [
    ('HELD_OPERAND_TIMES_CALLEES', [(20001, 'oracle/fz1122s1431', 'fz1122s1431', 'FC')], True),
    ('HELD_OPERAND_TIMES_FB_CALLEES', [(20002, 'oracle/fz1122s1431', 'fz1122s1431', 'FB')], True),
    ('HELD_OPERAND_TIMES_DBS', [(20000, 'oracle/fz1122s1431', 'fz1122s1431')], 'db'),
    ('HELD_OPERAND_TIMES', [(21156, 'oracle/fz1122s1431', 'fz1122s1431', 'FB')], True)]))

FAMILIES.append(('held_operand_times_other', "The same shape with the DINT on the left: `T #tmpti14; L #tmpdires; +D` for `DINT_TO_TIME(tmpdires) + tmpti14`, the held TIME beside a loaded DINT, which keeps the conversion on the left.", [
    ('HELD_OPERAND_TIMES_OTHER_CALLEES', [(20001, 'oracle/fz1121s1031', 'fz1121s1031', 'FC')], True),
    ('HELD_OPERAND_TIMES_OTHER_FB_CALLEES', [(20002, 'oracle/fz1121s1031', 'fz1121s1031', 'FB')], True),
    ('HELD_OPERAND_TIMES_OTHER_DBS', [(20003, 'oracle/fz1121s1031', 'fz1121s1031')], 'db'),
    ('HELD_OPERAND_TIMES_OTHER', [(20957, 'oracle/fz1121s1031', 'fz1121s1031', 'FC')], True)]))

FAMILIES.append(('folded_if_ends_a_then', "An IF without ELSE right before an IF the compiler folds to FALSE ends at the folded `JU`, its JCN threaded past it to where that `JU` goes; the ends of the statements last in its THEN are fenced there, the IF's own way out goes on (the emitter's `if_stmt`). When the folded IF has an ELSE that is where the JCN lands, and no `JU` of a THEN goes to its own IF's ELSE: `IF NOT outbo12 OR outbo12 THEN tmpbo19 := ..; END_IF; IF (NOT outbo12) & (tmpbo19 XOR tmpbo19) THEN ..; IF inbo1 THEN RETURN; END_IF; ELSIF NOT outbo12 THEN ..` is `JCN A7e8; ..; = #tmpbo19; JU A7e8; ..; BEU; JU A7ed; A7e8: CLR; A #outbo12; NOT; JCN A7eb`, where the ELSIF was taken for the first IF's and could never run (the pairwise fuzzer, seed 1271's FB20646). A jump of the THEN that goes on past a folded `JU` to where the JCN goes is no end fenced there, so the IF does not end at it: `IF NOT (NOT outbo6) THEN IF outbo6 XOR outbo6 THEN IF statbo16 THEN .. ELSIF .. ELSE .. END_IF; END_IF; IF inbo5 XOR inbo5 THEN RETURN; END_IF; END_IF` is `JCN A7fa; JU A7fa; ..; JU A7fd; ..; A7fd: JU A7fa; CLR; A L 24.1; SAVE; BEU; A7fa:`, the chain's ends fenced at the second folded `JU` and the first folded IF's own `JU` threaded past it (seed 439's FB20264). Both were refused as Jumps.", [
    ('FOLDED_IF_ENDS_A_THEN_CALLEES', [(20001, 'oracle/fz1120s1271', 'fz1120s1271', 'FC')], True),
    ('FOLDED_IF_ENDS_A_THEN_FB_CALLEES', [(20002, 'oracle/fz1120s1271', 'fz1120s1271', 'FB')], True),
    ('FOLDED_IF_ENDS_A_THEN_DBS', [(20000, 'oracle/fz1120s1271', 'fz1120s1271')], 'db'),
    ('FOLDED_IF_ENDS_A_THEN', [(20646, 'oracle/fz1120s1271', 'fz1120s1271', 'FB'),
                               (20264, 'oracle/fz1119n439', 'fz1119n439', 'FB')], 'unverified')]))
FAMILIES.append(('folds_after_anchored', "A folded IF FALSE after an IF, the labels before which no rule counts (a FOR by 3, a CONTINUE): the IF before it ends at a label of its own, which numbers the IFs after it; the FC it calls and the global DB (the pairwise fuzzer, seed 40).", [
    ('FOLDS_AFTER_ANCHORED_CALLEES', [(20001, 'oracle/fz1117n40', 'fz1117n40', 'FC')], 'unverified'),
    ('FOLDS_AFTER_ANCHORED_DBS', [(20000, 'oracle/fz1117n40', 'fz1117n40')], 'db'),
    ('FOLDS_AFTER_ANCHORED', [(20053, 'oracle/fz1117n40', 'fz1117n40', 'FB')], 'unverified')]))

FAMILIES.append(('for_by_labels', "A FOR's step, constant or not, takes no label: the head's numbers the header, the next its exit check and the body's its first statement, so a FOR BY 2 or BY -1 numbers the labels after it exactly as a FOR BY 1 does. `FOR i := 1 TO 9 BY 2 DO IF .. ELSE .. END_IF; IF b XOR b THEN RETURN; END_IF; END_FOR` is `A7da: L #i; L 9; <=I; JCN A7db; ..; A7df: IF FALSE ..` for the fold written after the loop's IF, and once the count stops at the step the fold stays inside the ELSE instead (the pairwise fuzzer, seed 295's FC20597 and seed 1231's FC20088; the BY -1 loop of FC20088's head A7d0/A7d1 and the BY 2 of seed 31's FC20040).", [
    ('FOR_BY_LABELS_CALLEES', [(20001, 'oracle/fz1119n295', 'fz1119n295', 'FC')], 'unverified'),
    ('FOR_BY_LABELS_DBS', [(20000, 'oracle/fz1119n295', 'fz1119n295')], 'db'),
    ('FOR_BY_LABELS', [(20597, 'oracle/fz1119n295', 'fz1119n295', 'FC')], 'unverified')]))

FAMILIES.append(('repeat_with_exit_takes_two_labels', "A REPEAT whose body EXITs takes a label of its own at its end, between its head's and its body's first: `REPEAT ..; IF a THEN EXIT; END_IF; .. UNTIL b END_REPEAT; IF FALSE THEN ..` is `A7d0: ..; JCN A7d0; A7d2: JU A7d1; ..; A7d1: ..; JCN A7d0` -- the head A7d0, the EXIT's target A7d2 and the body from A7d1 -- where a REPEAT without EXIT takes its head's and its test's only (A7d0 heading, A7d1 testing). The count stopped at any EXITing REPEAT, so the folded IF FALSE written after one stayed inside the IF before it (the pairwise fuzzer, seed 903's FC20604; seed 919's FC21052 has the same loop and moves with it, but its ELSIF chain is counted by a different rule and it is not a row here).", [
    ('REPEAT_WITH_EXIT_TAKES_TWO_LABELS_CALLEES', [(20001, 'oracle/fz1121s903', 'fz1121s903', 'FC')], 'unverified'),
    ('REPEAT_WITH_EXIT_TAKES_TWO_LABELS_DBS', [(20000, 'oracle/fz1121s903', 'fz1121s903')], 'db'),
    ('REPEAT_WITH_EXIT_TAKES_TWO_LABELS', [(20604, 'oracle/fz1121s903', 'fz1121s903', 'FC')], 'unverified')]))

FAMILIES.append(('jump_lands_on_the_fold', "A live `JU` over dead code is a folded IF's own only when it lands where that folded code ends, or at the THEN's end when the folded IF is the THEN's last statement; a `JU` that goes on past both is the enclosing arm's or THEN's `JU`, and reading it as a fold puts the code after it inside an IF that never runs. FC20908's `JCN A7df; ..; JU A7e0` skips one dead block and lands on the CASE's end, past the folded code ending before the ELSE at A7df (oracle fz1124s1471 FC20908, the other way round in lift730 FC16491 and the pairwise fuzzer's seed 1271 FB20646).", [
    ('JUMP_LANDS_ON_THE_FOLD_CALLEES', [(20001, 'oracle/fz1124s1471', 'fz1124s1471', 'FC')], 'unverified'),
    ('JUMP_LANDS_ON_THE_FOLD_DBS', [(20000, 'oracle/fz1124s1471', 'fz1124s1471'),
                                    (20003, 'oracle/fz1124s1471', 'fz1124s1471')], 'db'),
    ('JUMP_LANDS_ON_THE_FOLD_FB_CALLEES', [(20002, 'oracle/fz1124s1471', 'fz1124s1471', 'FB')], True),
    ('JUMP_LANDS_ON_THE_FOLD', [(20908, 'oracle/fz1124s1471', 'fz1124s1471', 'FC')], 'unverified')]))

FAMILIES.append(('kept_for_steps', "With Scl_OptimizeObjectCode a FOR's increment takes a constant step ACCU still holds from the body's last statement and loads the counter alone, `L #i; +I`, which lifts as `step + i`: the step stored, `L 1; T #arrv[4]; A ..; = #outbo7; L #kidx; +I`, compared with, `L #outin8; L 1; <>I; = #outbo5; L #kidx; +I`, brought back by `TAK` after a store, `L 3; T #tmpin13; L #statin19; ITD; DTR; T #outre9; TAK; L #kidx; +I`, or stored through a conversion of a folded DINT, `L 1; T #tmpinres` for `DINT_TO_INT(statdi17 / statdi17)` (the pairwise fuzzer, seeds 95, 519, 503, 1071 and 2). A statement that names the constant first loads it, `L 1; L #i; +I`.", [
    ('KEPT_FOR_STEP_CALLEES', [(20001, 'oracle/fz1119n95', 'fz1119n95', 'FC')], 'unverified'),
    ('KEPT_FOR_STEP_FB_CALLEES', [(20002, 'oracle/fz1119n95', 'fz1119n95', 'FB')], 'unverified'),
    ('KEPT_FOR_STEP_DBS', [(20000, 'oracle/fz1119n95', 'fz1119n95'),
                           (20003, 'oracle/fz1119n95', 'fz1119n95')], 'db'),
    ('KEPT_FOR_STEPS', [(20236, 'oracle/fz1119n95', 'fz1119n95', 'FC'),
                        (20172, 'oracle/fz1119n519', 'fz1119n519', 'FB'),
                        (20361, 'oracle/fz1119n503', 'fz1119n503', 'FB'),
                        (21567, 'oracle/fz1121s1071', 'fz1121s1071', 'FC')], 'unverified'),
    ('KEPT_FOR_STEP_FOLDED_DBS', [(20000, 'oracle/fz1117s2', 'fz1117s2')], 'db'),
    ('KEPT_FOR_STEP_FOLDED', [(20027, 'oracle/fz1117s2', 'fz1117s2', 'FB')], 'unverified')]))

FAMILIES.append(('repeat_continues', "A REPEAT's CONTINUE goes to its UNTIL test, where the IFs ending the body end too, with no `CLR` between even with Scl_CreateDebugInfo: `IF a THEN IF b THEN CONTINUE; END_IF; x := ..; END_IF` last in the body is `JCN A7d4; ..; JCN A7d3; JU A7d4; A7d3: ..; A7d4: L #n`, the loop's own label naming the test, as without the option, not an empty THEN before ELSE (the pairwise fuzzer, seed 20's FC20022; seed 503's FC20146 in an ELSIF); the DB.", [
    ('REPEAT_CONTINUES_DBS', [(20000, 'oracle/fz1117s20', 'fz1117s20')], 'db'),
    ('REPEAT_CONTINUES', [(20022, 'oracle/fz1117s20', 'fz1117s20', 'FC'),
                          (20146, 'oracle/fz1119n503', 'fz1119n503', 'FC')], 'unverified')]))

FAMILIES.append(('continue_labels', "A FOR's CONTINUE takes the step's label at the first CONTINUE, which numbers the labels after the loop: an IF folded to TRUE with an ELSE after it is read from those numbers (the pairwise fuzzer, seed 27's FC20033, seed 1031's FC21074).", [
    ('CONTINUE_LABELS', [(20033, 'oracle/fz1117s27', 'fz1117s27', 'FC'),
                         (21074, 'oracle/fz1121s1031', 'fz1121s1031', 'FC')], 'unverified')]))
FAMILIES.append(('continue_exits', "`CONTINUE; EXIT;` last in a WHILE's body and `IF FALSE THEN EXIT; END_IF` there are the same code, `JU head; JU exit; JU head`, but the IF takes a label and the WHILE's CONTINUE none: the IFs after the loop are A7d2 and A7d3 for the first, A7d3 and A7d4 for the second; `IF FALSE THEN CONTINUE` and `IF a THEN CONTINUE` there take one too (oracle pr1123v).", [
    ('CONTINUE_EXITS', [(23800, 'oracle/pr1123v', 'night/req/cw1/src', 'FC'),
                        (23801, 'oracle/pr1123v', 'night/req/cw1/src', 'FC'),
                        (23802, 'oracle/pr1123v', 'night/req/cw1/src', 'FC'),
                        (23803, 'oracle/pr1123v', 'night/req/cw1/src', 'FC')], 'unverified')]))

FAMILIES.append(('elsif_stored_labels', "An ELSIF told from an `ELSE IF` only by the numbers of the compiler's labels: the two branches compile alike, and the end of the chain is named by the branch's label, taken after the end's, so the text needs the labels STEP 7 stored, which a decode without its network table does not have (the pairwise fuzzer, seed 1121's FC21052, whose `ELSIF inbo1` lifted as `ELSE IF inbo1` in the tests and as `ELSIF inbo1` through `project lift`).", [
    ('ELSIF_STORED_LABELS', [(n, 'oracle/fz1121s919', 'fz1121s919', 'FC')
                             for n in (20020, 20143, 20197, 20230, 20568, 20769,
                                       20947, 20956, 21052, 21088, 21104)], 'labels')]))

FAMILIES.append(('db_declared_names', "A global DB's members named from its declaration text where the code reaches them by address: `DB20000.gword` rather than `DB20000.DW[12]`, which is what a decode without the DB's members falls back to (fz1121s919 FC20042). One block per kind of member the run's DB declares — BOOL/CHAR, BYTE/DWORD, INT, DINT, REAL, TIME — plus FC20042, whose chain is an ELSIF only with the stored labels.", [
    ('DB_DECLARED_NAMES', [(n, 'oracle/fz1121s919', 'fz1121s919', 'FC')
                             for n in (20004, 20247, 20496, 20589, 21243, 20788, 20042)],
     'labels'),
    ('DB_DECLARED_NAMES_DBS', global_dbs('oracle/fz1121s919'), 'db')]))

FAMILIES.append(('element_shared_copies', "An element of the block's own array stored as another type, the copy of the flag after the store is its conversion's: `L #arrv[4]; T #statwo14; A L 36.1; SAVE; L #rec.mdword; L DW#16#10000; AD` for `statwo14 := INT_TO_WORD(arrv[4]); outdw5 := rec.mdword AND DW#16#10000`, not a fold of the next statement (the pairwise fuzzer, seed 1471's FB20194, refused as SharedCopy before).", [
    ('ELEMENT_SHARED_COPIES', [(20194, 'oracle/fz1124s1471', 'fz1124s1471', 'FB')], 'unverified'),
    ('ELEMENT_SHARED_COPY_CALLEES', [(20001, 'oracle/fz1124s1471', 'fz1124s1471', 'FC')], 'unverified')]))
FAMILIES.append(('twice_staged_word_sinks', "A DINT staged twice before its word stage into a variable is DINT_TO_WORD's: `T LD 8; L LD 8; T LD 8; L LD 8; T LW 8; L LW 8; T #rec.mword` for `rec.mword := DINT_TO_WORD(TIME_TO_DINT(t))` (oracle lift745b FC16865, FC16866; the pairwise fuzzer, seed 1471's FC20716, which recompiled differently as INT_TO_WORD(DINT_TO_INT(..))); staged once it is INT_TO_WORD(DINT_TO_INT(..)) (lift745a FC16825, FC16826).", [
    ('TWICE_STAGED_WORD_SINKS', [(n, 'oracle/lift745b', 'night/req/t3m-2-2', 'FC') for n in (16865, 16866)]
                                + [(n, 'oracle/lift745a', 'night/req/t3m-2-1', 'FC') for n in (16825, 16826)]
                                + [(20716, 'oracle/fz1124s1471', 'fz1124s1471', 'FC')], 'unverified'),
    ('TWICE_STAGED_WORD_SINK_CALLEES', [(20001, 'oracle/fz1124s1471', 'fz1124s1471', 'FC')], 'unverified')]))
FAMILIES.append(('compared_word_sinks', "A DINT staged twice before its word stage and compared with a WORD is DINT_TO_WORD's: `T LD 8; L LD 8; T LD 8; L LD 8; T LW 8; L #inwo26; L LW 8; ==I` for `inwo26 = DINT_TO_WORD(TIME_TO_DINT(t))` or the same code's `DWORD_TO_WORD(DINT_TO_DWORD(..))` (oracle lift745b FC16867, FC16868, FC16907, FC16908, which recompiled differently as INT_TO_WORD(DINT_TO_INT(..)) in round c40); the word staged twice is the source's own INT_TO_WORD(DINT_TO_INT(..)) (FC16887, FC16888).", [
    ('COMPARED_WORD_SINKS', [(n, 'oracle/lift745b', 'night/req/t3m-2-2', 'FC') for n in (16867, 16868, 16907, 16908, 16887, 16888)], 'unverified')]))
# A whole ARRAY OF STRUCT assignment is one SFC20 with an unread status word,
# which the source wrote as `dst := src` (oracle pr1124d, the probes of
# night/req/t6d-u8). FB 24304/24309/24314 copy elements instead and SFC20
# never appears; FB 24310's nested ARRAY member is unrolled; FB 24305/24306 are
# plain STRUCTs, FB 24307/24308 whole ARRAYs OF DINT. All of these lift through
# the element path and must keep doing so.
FAMILIES.append(('struct_array_copy', 'A whole ARRAY OF STRUCT assignment, copied by one SFC20 with the source\'s own `dst := src`.', [
    ('STRUCT_ARRAY_COPY_FBS', [(n, 'oracle/pr1124d', 'night/req/t6d-u8/src', 'FB') for n in
                               (24300, 24301, 24302, 24303, 24305, 24306, 24310, 24311, 24312, 24313)]
     + [(n, 'oracle/pr1124d', 'night/req/t6d-u8/src', 'FC') for n in (24300, 24301)],
     'unverified')]))

FAMILIES.append(('constant_compared_word_sinks', "A DINT staged twice before its word stage and compared with a WORD constant is DINT_TO_WORD's, as beside a variable: `T LW 2; L W#16#F0F0; L LW 2; ==I` with the constant written first, `T LW 2; L LW 2; L W#16#F0F0; ==I` with it second, for `=` and `<>` and with or without Scl_CreateDebugInfo alike (oracle pr1124f FC24400-FC24407, read as INT_TO_WORD(DINT_TO_INT(..)) before); `DWORD_TO_WORD(DINT_TO_DWORD(..))` is the same code (FC24416-FC24423).", [
    ('CONSTANT_COMPARED_WORD_SINKS', [(n, 'oracle/pr1124f', 'night/req/cw6/src', 'FC') for n in list(range(24400, 24408)) + list(range(24416, 24424))], 'unverified')]))
FAMILIES.append(('constant_compared_word_stagings', "A DINT_TO_INT staged twice in its word and compared with a WORD constant is the source's INT_TO_WORD(DINT_TO_INT(..)): the second staging is the INT_TO_WORD the comparison with a bit string takes, `T LW 2; L LW 2; T LW 2; L LW 2; L W#16#F0F0; ==I` with the constant second (oracle pr1124f FC24410, FC24411, FC24414, FC24415, refused as a staged conversion before), `T LW 2; L W#16#F0F0; L LW 2; ==I` with it first (FC24408, FC24409, FC24412, FC24413).", [
    ('CONSTANT_COMPARED_WORD_STAGINGS', [(n, 'oracle/pr1124f', 'night/req/cw6/src', 'FC') for n in range(24408, 24416)], 'unverified')]))
FAMILIES.append(('shifted_dword_identities', "An OR or XOR with a zero DWORD after SHR or ROR of a DWORD is kept only with Scl_CreateDebugInfo, `SRD 3; L DW#16#0; OD` and with a variable count `L #xcn; L #xdw; SRD; L DW#16#0; XOD` (no tested count for a DWORD), the literal and the folded `DW#16#10000 XOR DW#16#10000` alike; without the option the identity is folded away (oracle pr1124f FC24424-FC24455).", [
    ('SHIFTED_DWORD_IDENTITIES', [(n, 'oracle/pr1124f', 'night/req/cw6/src', 'FC') for n in range(24424, 24456)], 'unverified')]))
# A FOR whose bound the code spilled tests a variable the source named, and
# the spill holds its value: Scl_OptimizeObjectCode stores `#n` to the scratch
# word and tests against that word (`L 4; T #n; ..; TAK; T LW 6; TAK; head:
# L #i; L LW 6; <=I`), so the `4` in the scratch word is `n` (oracle pr1124d
# FB24313). Without the option the spill is `L #n; T LW 6` and the name already
# came back (FB24302), and a literal bound is no spill and no test of one
# (FB24304), so both keep their text.
FAMILIES.append(('spilled_loop_bounds', 'A FOR bound the code spilled tests the variable the source named, whose value the spill holds, rather than its literal.', [
    ('SPILLED_LOOP_BOUNDS', [(n, 'oracle/pr1124d', 'night/req/t6d-u8/src', 'FB') for n in
                             (24302, 24304, 24313)], 'unverified')]))
FAMILIES.append(('cleared_for_exits', "A FOR whose end value is computed from a variable, `TO t + 0`, is not spilled and tests `L #i; L #t; <=I` as a WHILE does; with Scl_CreateDebugInfo its exit before a label is a lone `CLR` (`JU A7d1; A7d2: CLR; A7d0:`), unoptimized too, which the WHILE's lacks.", [
    ('CLEARED_FOR_EXITS', [(n, 'oracle/lift806', 'lift806', 'FB') for n in (24601, 24603, 24605, 24606)], True)]))
FAMILIES.append(('held_call_time_operands', "With the OK flag a DINT operand held across the call on the other side of a difference, each copied after its own load, is DINT_TO_TIME of each: `L #count_a; SAVE; L #count_b; T LD 2; TAK; T LD 6; TAK; UC FC 25104 {..}; L LD 10; A L 0.1; SAVE; L LD 6; TAK; -D` for `DINT_TO_TIME(count_a) - DINT_TO_TIME(FC25104(amount_in := count_b))` (oracle lift808 FC25135), where `DINT_TO_TIME(count_a - FC25104(..))` calls first and loads `count_a` after it (rc808 FC25135).", [
    ('HELD_CALL_TIME_OPERAND_CALLEES', [(25104, 'oracle/lift808', 'lift808', 'FC')], 'unverified'),
    ('HELD_CALL_TIME_OPERANDS', [(25135, 'oracle/lift808', 'lift808', 'FC')], 'unverified')]))

FAMILIES.append(('duration_arithmetic', "DINT_TO_TIME, DINT_TO_TOD and DINT_TO_DATE without code under a sum or a difference: the operands' load order and spills tell the conversions from the plain DINT operation, `L #a; L #r; TRUNC; +D` for `DINT_TO_TIME(a) + DINT_TO_TIME(TRUNC(r))` where `a + TRUNC(r)` loads `r` first; a TIME_OF_DAY plus a TIME, `+D; L DW#16#5265C00; MOD`, both DINTs alike; DATE minus DATE, `-D; L DW#16#5265C00; *D`, its operands words; a DINT held across a call beside the function's result; with Scl_SetOKFlag the copies each conversion leaves and DINT_TO_TOD's range check, staged by unoptimized code; with Scl_CreateDebugInfo the swaps around ROUND and the spill before a call.", [
    ('DURATION_ARITH_CALLEES', [(n, 'oracle/cdur1125a', 'cdur1125a', 'FC') for n in (20001, 20004)], True),
    ('DURATION_ARITH_FB_CALLEES', [(20002, 'oracle/cdur1125a', 'cdur1125a', 'FB')], True),
    ('DURATION_ARITH_DBS', [(n, 'oracle/cdur1125a', 'cdur1125a') for n in (20000, 20003)], 'db'),
    ('DURATION_ARITH', [(int(b[2:]), 'oracle/cdur1125a', 'cdur1125a', b[:2]) for b in (
        'FC31214', 'FB31217', 'FC31220', 'FC31066', 'FB31021', 'FC31082', 'FB31013', 'FC31107', 'FB31070', 'FC31059', 'FB31178', 'FB31018', 'FC31162', 'FB31197', 'FC31071', 'FC31007', 'FB31004', 'FC31012', 'FB31017', 'FC31001', 'FB31028', 'FB31036', 'FB31187', 'FB31212', 'FC31050', 'FB31157', 'FB31006', 'FB31126', 'FC31176', 'FC31192', 'FC31209')], True),
    ('DURATION_ARITH_PLAIN', [(n, 'oracle/lift739', 'work/liftgate/c26a/in', 'FC') for n in (16647, 16648)], True)]))

FAMILIES.append(('function_first', "A bare variable on the left the code loads before a composite right operand is a function's argument: SCL evaluates the right operand first beside a plain variable, `kx - TRUNC(ks)` is `L #ks; TRUNC; L #kx; TAK; -D`, but a function on the left first, `TIME_TO_DINT(DINT_TO_TIME(kx)) - TRUNC(ks)` is `L #kx; L #ks; TRUNC; -D`, spilled before a product, for sums, differences and comparisons of DINT, INT and REAL. Every codeless round trip compiles the same, so the lift writes the one through the bit string of the type's width (oracle cc1125a; the recompile round cc1125a_n1).", [
    ('FUNCTION_FIRST', [(n, 'oracle/cc1125a', 'cc1125a', 'FC') for n in
                        (26031, 26034, 26046, 26068, 26086, 26093, 26102, 26111,
                         26152, 26281, 26289, 26381, 26494)], True)]))

FAMILIES.append(('function_first_fuzz', "The rules of function_first and the round trips it writes that the pairwise fuzzer's blocks show, each with a block where the rule must keep out: a TIME on the left goes through the DINT, `L #t; L #r; RND; TAK; TAK; <=D` for `DINT_TO_TIME(TIME_TO_DINT(t)) <= DINT_TO_TIME(ROUND(r))` with Scl_CreateDebugInfo, while a TIME beside a variable is loaded first either way; a widening of a variable is a composite right operand, `L #i; ITD; L #d; TAK; -D` for `d - INT_TO_DINT(i)`, while one of a constant is folded, `d + INT_TO_DINT(2)`; with Scl_CreateDebugInfo a conversion without code of a variable is one too, `L #t; L #d; TAK; ==D` for `d = TIME_TO_DINT(t)`, a bare variable is not; an array element on the left is a variable, its pointer staged and the element loaded after the right operand for `arr[i] = n * n`, before it as a function's argument; the FC and the FB they call and the DBs (the pairwise fuzzer, fz1125s1601; the recompile round cfin1125d_r).", [
    ('FUNCTION_FIRST_FUZZ_CALLEES', [(n, 'oracle/fz1125s1601', 'fz1125s1601', 'FC') for n in (20001, 20004)], True),
    ('FUNCTION_FIRST_FUZZ_FBS', [(20002, 'oracle/fz1125s1601', 'fz1125s1601', 'FB')], True),
    ('FUNCTION_FIRST_FUZZ_DBS', [(n, 'oracle/fz1125s1601', 'fz1125s1601') for n in (20000, 20003)], 'db'),
    ('FUNCTION_FIRST_FUZZ', [(int(b[2:]), 'oracle/fz1125s1601', 'fz1125s1601', b[:2]) for b in (
        'FB20450', 'FC20244', 'FB20362', 'FC20424')], True),
    ('FUNCTION_FIRST_FUZZ_KEPT_OUT', [(int(b[2:]), 'oracle/fz1125s1601', 'fz1125s1601', b[:2]) for b in (
        'FB20360', 'FB20937', 'FC21183')], True)]))

FAMILIES.append(('codeless_copies', "Conversions without code where Scl_SetOKFlag or unoptimized code leaves traces: one copy of the OK flag after the left load and one before its reload are both operands converted, `DINT_TO_TIME(kx) < DINT_TO_TIME(ky * 1000)`; two copies after a value are a round trip, `L #kx; SAVE; SAVE; L #ky; -D` for `DWORD_TO_DINT(DINT_TO_DWORD(kx)) - ky`, through DINT_TO_TOD's range check a TIME_OF_DAY and through DINT_TO_DATE's WORD mask a DATE; unoptimized, TOD and TIME compare alike, DINT_TO_DATE compares its words as INTs, a REAL staged by a conversion goes to its bits and two bit strings compare for equality as they are (oracle cc1125a; the recompile round cc1125a_n4).", [
    ('CODELESS_COPIES', [(int(b[2:]), 'oracle/cc1125a', 'cc1125a', 'FC') for b in (
        'FC26114', 'FC26117', 'FC26137', 'FC26157', 'FC26177', 'FC26343', 'FC26363', 'FC26383', 'FC26143', 'FC26194', 'FC26209', 'FC26215', 'FC26482', 'FC26502', 'FC26556', 'FC26569', 'FC26576', 'FC26577', 'FC26589', 'FC26596', 'FC26597', 'FC26609', 'FC26629', 'FC26648', 'FC26661', 'FC26663', 'FC26664', 'FC26666', 'FC26672', 'FC26678')], True)]))

FAMILIES.append(('checked_codeless', "Conversions without code beside the code of a checked one: with Scl_SetOKFlag DINT_TO_TOD's range check makes its TIME_OF_DAY no copy to strip, `L #ka; ITD; SAVE; PUSH; AD DW#16#80000000; TAK; JP ..; L DW#16#5265BFF; <=D; ..; A L 0.1; SAVE; SAVE; L #ky; -D` for `TOD_TO_DINT(DINT_TO_TOD(INT_TO_DINT(ka))) - ky`; ==D and <>D on a REAL compare its bits, REAL_TO_DWORD of each operand, and a DINT beside such bits is DINT_TO_DWORD; a TIME compared by an INT operation is its DINT narrowed; a TIME as the TIME_OF_DAY of a sum with a TIME goes through the DINT (oracle tod1126a, tod1126cn, tod1126dn; the pairwise fuzzer, fz1126s1641; the recompile rounds tod1126a_r, tod1126cn_r, tod1126dn_r, todfz_r).", [
    ('CHECKED_TOD', [(n, 'oracle/tod1126a', 'tod1126a', 'FC') for n in (
        27012, 27014, 27018, 27019, 27021, 27022, 27056, 27058, 27062, 27186, 27188, 27230, 27232)], True),
    ('REAL_BITS_COMPARES', [(n, 'oracle/tod1126a', 'tod1126a', 'FC') for n in (
        27104, 27109, 27111, 27113, 27139, 27140, 27144, 27145, 27146, 27171, 27173, 27277, 27313,
        27319, 27452, 27487, 27667, 27803, 27860, 28147, 28321)], True),
    ('REAL_BITS_BESIDE', [(n, 'oracle/tod1126dn', 'tod1126d', 'FC') for n in (
        29201, 29203, 29204, 29206, 29213, 29215, 29218, 29220, 29229, 29232, 29243, 29297, 29311)], True),
    ('TIME_IN_INT_COMPARES', [(n, 'oracle/tod1126cn', 'tod1126c', 'FC') for n in (29035, 29047, 29048, 29051, 29052)], True),
    ('CHECKED_CODELESS_FUZZ_CALLEES', [(n, 'oracle/fz1126s1641', 'fz1126s1641', 'FC') for n in (20001, 20004)], True),
    ('CHECKED_CODELESS_FUZZ_FBS', [(20002, 'oracle/fz1126s1641', 'fz1126s1641', 'FB')], True),
    ('CHECKED_CODELESS_FUZZ_DBS', [(n, 'oracle/fz1126s1641', 'fz1126s1641') for n in (20000, 20003)], 'db'),
    ('CHECKED_CODELESS_FUZZ', [(int(b[2:]), 'oracle/fz1126s1641', 'fz1126s1641', b[:2]) for b in (
        'FC20259', 'FC20916', 'FB20746', 'FC21071', 'FC20193', 'FB21000')], True)]))

def family(doc, tables):
    """A family's file: its doc line and one table per constant."""
    text = wrap(f'{doc} Generated by gen_tests.py from oracle runs {runs(tables)}.')
    dbs = any(auto == 'db' for _, _, auto in tables)
    text += '\nuse crate::tests::{Case, DbCase};\n' if dbs else '\nuse crate::tests::Case;\n'
    for const, rows, auto in tables:
        ty, make = {'db': ('DbCase', db_row), 'sfc': ('Case', sfc_row),
                    'sfb': ('Case', lambda n, run, auto: sfc_row(n, run, auto, 'SFB')),
                    # the case, and the block's stored jump labels beside it
                    'labels': ('Case', row)}.get(auto, ('Case', row))
        text += (f'\npub(in crate::tests) const {const}: &[{ty}] = &[\n'
                 + ''.join(make(*r, auto=auto) for r in rows) + '];\n')
        if auto == 'labels':
            text += (f'\n/// The stored jump labels of the cases of {const}, by offset:'
                     f' what the network table holds and the tests decode without'
                     f' (`project stl --offsets`).\n'
                     f'pub(in crate::tests) const {const}_LABELS: &[(u16, &[(usize, &str)])] = &[\n'
                     + ''.join(label_row(*r) for r in rows) + '];\n')
    return text


FAMILIES.append(('function_first_kinds', "function_first for every kind of right operand: with Scl_OptimizeObjectCode a bare variable on the left is loaded after ABS, a REAL function, a call, a shift under its conversion and a conversion without code of a variable, `ka < ABS(kb)` is `L #kb; L W#16#0; >=I; ..; L #ka; TAK; <I`, so a variable loaded before them is a round trip's argument; a call result loaded before the left one's spill comes back is a conversion's argument beside it, `L LW 36; L LW 34; TAK; ==I` for `INT_TO_WORD(ka) = INT_TO_WORD(FC(a := kb))`, also through a TIME, `TIME_TO_DINT(DINT_TO_TIME(TIME_TO_DINT(kt)) + DINT_TO_TIME(FC(a := ky)))`; with Scl_SetOKFlag a pair whose right operand is ABS copies the flag once after the left one and twice after ABS, and a sum reloads the left one without TAK; plain variables beside them for contrast; the FCs they call (oracle ord1126a; the recompile round ord1126a_r3n).", [
    ('FUNCTION_FIRST_KINDS_CALLEES', [(n, 'oracle/ord1126a', 'ord1126a', 'FC') for n in (27000, 27001)], True),
    ('FUNCTION_FIRST_KINDS', [(n, 'oracle/ord1126a', 'ord1126a', 'FC') for n in (
        27108, 27112, 27136, 27144, 27152, 27312, 27424, 27428, 27126, 27378, 27386,
        27440, 27442, 27500, 27512, 27732)], True)]))

FAMILIES.append(('choice', "LIMIT, MAX, MIN and SEL, which the compiler writes inline as a comparison and jumps over a scratch cell: LIMIT with constant and variable bounds, an operand computed before the function, bounds read through a formal's pointer, unoptimized and optimized, with and without Scl_CreateDebugInfo and Scl_SetOKFlag, as a FOR's limit and in a divisor, MAX and MIN of REAL and INT, SEL with a comparison for its condition and negated, in FCs and FBs (oracle mega11, the synthetic project megaproj; no recompile round has run on them).", [
    ('CHOICE', [(n, 'oracle/mega11', 'megaproj/build', 'FC') for n in (413, 430, 432, 434, 435, 79, 108, 84, 78, 81, 94)], 'unverified')]))
FAMILIES.append(('string_chars', "STRING_TO_CHAR and CHAR_TO_STRING read and write the first double word of a STRING whatever its capacity, `L #s; SRW 8; AW W#16#FF; T #c` and `L #c; SLW 8; L #s; AD DW#16#FF0000FF; OD DW#16#10000; OD; T #s`, in temporaries, statics, outputs, an FC's in/out and a DB's members; for a DB member the character is built as a STRING[1] in scratch and copied; Scl_SetOKFlag adds the length check of the first one (STRING_TO_CHAR of an FB's in/out STRING is refused: the code reads the pointer slot).", [
    ('STRING_CHARS_DBS', [(26000, 'oracle/lstr1204', 'lstr1204')], 'db'),
    ('STRING_CHARS', [(int(b[2:]), 'oracle/lstr1204', 'lstr1204', b[:2]) for b in (
        'FC26008', 'FC26022', 'FC26084', 'FC26162', 'FC26176', 'FC26190', 'FC26224', 'FC26288',
        'FC26302', 'FC26150', 'FC26024', 'FB26036', 'FB26092', 'FB26120', 'FB26232', 'FB26260',
        'FB26038', 'FB26094')], True)]))

FAMILIES.append(('string_pick', "An element of an FC's ARRAY OF STRING formal read with a variable index, `t := arr[i]` (the element's pointer is computed again before each part of the copy), with Scl_SetOKFlag and Scl_CreateDebugInfo each y and n (oracle lsta1204; source_gate shows the formal capacity as [254]: the texts are equal otherwise; recompiled equal in round lsa1204r).", [
    ('STRING_PICK', [(n, 'oracle/lsta1204', 'lsta1204', 'FC') for n in (
        34001, 34002, 34025, 34026, 34053, 34054, 34073, 34074, 34093, 34094)], True)]))

FAMILIES.append(('call_empty_list', "A call whose argument folds to a constant but holds an array element at a variable index, `FC(a := 0 MOD arr[i])`, `arr[i] MOD 1`, `0 DIV arr[i]` (temporary or DB array, INT and DINT), with Scl_MonitorArrayLimits and no Scl_CreateDebugInfo: STEP 7 writes the call's list header empty (`70 0B 00 02`) with the descriptors behind it, and with Scl_OptimizeObjectCode the argument's code after the call; refused as CallListEmpty (oracle lmod1204b; lift653 FC1651 and FC1659 are the same shape). The callees are the first two rows.", [
    ('CALL_EMPTY_LIST_CALLEES', [(n, 'oracle/lmod1204b', 'lmod1204b', 'FC') for n in (38000, 38001)], False),
    ('CALL_EMPTY_LIST', [(n, 'oracle/lmod1204b', 'lmod1204b', 'FC') for n in (
        38388, 38389, 38390, 38391, 38392, 38393, 38394, 38308, 38331)], False)]))

FAMILIES.append(('string_element', "The compiler's STRING copy loop whose one end is an element of an FC's ARRAY OF STRING formal at a variable index, `pk := arr[i]` and `arr[i] := msg`: the element's pointer is the formal's plus the offset in bits (kept in scratch, or in ACCU1 when optimized) and is computed again before each part of the copy; Scl_OptimizeObjectCode, Scl_SetOKFlag, Scl_CreateDebugInfo and Scl_MonitorArrayLimits each y and n, capacities 2 and 10 (oracle lsta1204; source_gate shows the other formal's capacity as [254]: the texts are equal otherwise; the recompile round has not run).", [
    ('STRING_ELEMENT', [(n, 'oracle/lsta1204', 'lsta1204', 'FC') for n in (
        34069, 34070, 34071, 34072, 34085, 34086, 34087, 34088,
        34089, 34090, 34091, 34092, 34105, 34106, 34107, 34108)], 'unverified')]))

FAMILIES.append(('string_element_db', "The compiler's STRING copy loop whose one end is an element of an ARRAY OF STRING of a global DB at a variable index, `DB34000.names[i] := msg`, `DB34000.recs[i].txt := msg` and `pk := DB34000.names[i]`, also by SFC 20 from a temporary: the element's address in bits is ACCU1 (optimized) or a scratch double word, `LAR1 LD n; OPN DB k; T DBB [AR1,P#0.0]`, and the loops' pointers are made from it, `OD DW#16#84000000` (oracle lsta1204c; source_gate shows a formal's capacity as [254]; the recompile round has not run).", [
    ('STRING_ELEMENT_DB_FCS', [(n, 'oracle/lsta1204c', 'lsta1204c', 'FC') for n in (
        34009, 34010, 34011, 34012, 34017, 34018, 34019, 34020, 34037, 34038, 34039, 34040,
        34045, 34046, 34047, 34048, 34057, 34058, 34059, 34060,
        34061, 34062, 34063, 34064, 34065, 34066, 34067, 34068)], 'unverified'),
    ('STRING_ELEMENT_DB_DBS', [(34000, 'oracle/lsta1204c', 'lsta1204c')], 'db')]))
FAMILIES.append(('string_literal_element', "A STRING literal stored into an element of an ARRAY OF STRING at a variable index, `DB35000.names[j] := 'ab'`, `recs[j].txt`, an IN_OUT's or an FB static's element, and an element copied to an element: the header word, then each double word and byte of the characters, every one through `LAR1 LD n` and `T DBW/DBD/DBB [AR1,P#k.0]` (`DIW`/`DIB` for an instance), where k is the offset in the element (oracle lstl1204, the four option sets; blocks whose constant index only the option MonitorArrayLimits tells are left out; the recompile round has not run).", [
    ('STRING_LITERAL_ELEMENT_FCS', [(n, 'oracle/lstl1204', 'lstl1204', 'FC') for n in range(35001, 35123)
        if not 35071 <= n <= 35082 if n not in (35006, 35012, 35018, 35024, 35030, 35036, 35042, 35048, 35054, 35060, 35066)], 'unverified'),
    ('STRING_LITERAL_ELEMENT_FBS', [(n, 'oracle/lstl1204', 'lstl1204', 'FB') for n in range(35071, 35083)], 'unverified'),
    ('STRING_LITERAL_ELEMENT_DBS', [(35000, 'oracle/lstl1204', 'lstl1204')], 'db')]))
FAMILIES.append(('string_element_instance', "An FB's own STRING copied to an element of an ARRAY OF STRING of a global DB at a variable index, `DB7100.items[i].text := txt`, optimized: the instance's `txt` is staged as an ANY between TAK pairs, `L DINO; T LW 6; TAR2; + L#32; T LD 8`, the pointer being the instance register plus the static's offset (oracle lacc1204 FB7105).", [
    ('STRING_ELEMENT_INSTANCE_FBS', [(7105, 'oracle/lacc1204', 'lacc1204', 'FB')], 'unverified'),
    ('STRING_ELEMENT_INSTANCE_DBS', [(7100, 'oracle/lacc1204', 'lacc1204')], 'db')]))
FAMILIES.append(('string_byte_view', "A byte of a STRING read outside a copy, the length of a formal's or a static's STRING, `L B [AR1,P#1.0]` through the formal's pointer or `L DIB [AR2,P#1.0]`: the source reads it through an AT view over the STRING, `inStrLen AT inStr : STRUCT mx : BYTE; cur : BYTE; END_STRUCT`, which the interface does not show; it is lifted as the ARRAY OF BYTE view over the STRING (oracle lacc1204 FC7108, FB7109; the recompile round has not run).", [
    ('STRING_BYTE_VIEW_FCS', [(7108, 'oracle/lacc1204', 'lacc1204', 'FC')] + [(n, 'oracle/lat1204b', 'lat1204b', 'FC') for n in (35569, 35575)], 'unverified'),
    ('STRING_BYTE_VIEW_FBS', [(7109, 'oracle/lacc1204', 'lacc1204', 'FB')] + [(n, 'oracle/lat1204b', 'lat1204b', 'FB') for n in (35581, 35587)] + [(35533, 'oracle/lat1204', 'lat1204', 'FB')], 'unverified')]))


FAMILIES.append(('struct_rows', "A whole row of STRUCTs in an element of an ARRAY OF STRUCT copied to another, `DB.stations[2].valves := DB.stations[1].valves` (SFC 20 on an ANY of BYTE x the row's bytes): the place is the row, its declared type is the ARRAY of the element STRUCT, and two rows are one copy only when their declared shapes are equal; element sizes, constant and variable subscripts, Scl_OptimizeObjectCode, Scl_CreateDebugInfo and Scl_SetOKFlag each y and n (oracle lblk1204b; the source gate leaves the option lines and the BLKMOV spelling for the VM round).", [
    ('STRUCT_ROWS_DBS', [(32000, 'oracle/lblk1204b', 'lblk1204b'), (32001, 'oracle/lblk1204b', 'lblk1204b')], 'db'),
    ('STRUCT_ROWS', [(n, 'oracle/lblk1204b', 'lblk1204b', 'FC') for n in (
        32102, 32103, 32104, 32105, 32124, 32144, 32164, 32184, 32204, 32224, 32244)], True)]))


FAMILIES.append(('struct_strings', "A STRUCT with STRING members copied whole by double-word moves, `tu1 := tu2`, `DB.u1 := DB.u2`, between temporaries and DBs, a STRING[20] member, a STRUCT inside one: the STRING members are leaves of the copy at their own offsets (oracle lstc1204b; the lifted declarations spell the UDTs out).", [
    ('STRUCT_STRINGS_DBS', [(36003, 'oracle/lstc1204b', 'lstc1204b'), (36004, 'oracle/lstc1204b', 'lstc1204b')], 'db'),
    ('STRUCT_STRINGS', [(n, 'oracle/lstc1204b', 'lstc1204b', 'FC') for n in (36930, 36230, 36925, 36926, 36927, 36928, 36929, 36932, 36937, 36225, 36226, 36227, 36228, 36229, 36232, 36237)], True)]))

FAMILIES.append(('struct_text_rows', "A STRING member of an element of an ARRAY OF STRUCT at a computed subscript, copied with SFC 20 and its capacity stored through AR1: `DB.lines[i].caption := DB.lines[j].caption`, into and from a temporary array, in an FB's own array (oracle lstd1204; the lifted declarations spell the UDT out).", [
    ('STRUCT_TEXT_ROWS_DBS', [(37100, 'oracle/lstd1204', 'lstd1204'), (37101, 'oracle/lstd1204', 'lstd1204')], 'db'),
    ('STRUCT_TEXT_ROWS', [(n, 'oracle/lstd1204', 'lstd1204', 'FC') for n in (37100, 37104, 37105, 37106, 37107, 37120)], True)]))

FAMILIES.append(('struct_text_statics', "A STRING member of an element of an ARRAY OF STRUCT among an FB's statics at a computed subscript: `line[i].caption := DB.rec[i].caption` (oracle lacc1204 FB7110).", [
    ('STRUCT_TEXT_STATICS_DBS', [(7100, 'oracle/lacc1204', 'lacc1204')], 'db'),
    ('STRUCT_TEXT_STATICS', [(7110, 'oracle/lacc1204', 'lacc1204', 'FB')], True)]))
FAMILIES.append(('word_or_converted', "A WORD stored from the OR of a converted BYTE and a WORD, then WORD_TO_INT of it into an INT: `OW; T #w; T #RET_VAL; SAVE; SAVE` with Scl_OptimizeObjectCode, Scl_SetOKFlag and no debug info (the optimizer does not reload `w`), the two copies being the logic's and the conversion's; also the same with an array element operand behind LIMIT, and the unoptimized and the plain-store shapes (oracle ltxt1204 FC39101, FC39109, FC39125; mega11 FC93). The code loads the converted operand first, so the text names it first.", [
    ('WORD_OR_CONVERTED', [(n, 'oracle/ltxt1204', 'ltxt1204', 'FC') for n in (
        39101, 39109, 39125, 39108, 39113, 39117)], 'unverified')]))

FAMILIES.append(('string_length_byte', "The length byte of an IN STRING read as a number through an AT view `STRUCT mx : BYTE; cur : BYTE END_STRUCT` over it: the code is `L B [AR1,P#1.0]` of the STRING's pointer, no call of LEN (FC 21), so no SCL text without the view names it; refused as StringLength (oracle ltxt1204 FC39132..FC39155; mega11 FC201).", [
    ('STRING_LENGTH_BYTE', [(n, 'oracle/ltxt1204', 'ltxt1204', 'FC') for n in (
        39132, 39133, 39140, 39141, 39148, 39149)], False)]))

FAMILIES.append(('ok_flag_reread', "An optimized block with Scl_SetOKFlag and Scl_CreateDebugInfo reads the OK flag again right after assigning it, `A #go; = L 0.3; A L 0.3; = #done` and `CLR; = L 0.3; A L 0.3; = #done` for `OK := go; done := OK` and `OK := FALSE; done := OK`; without the option the RLO goes on to the store (oracle lblk1204c FC37009, FC37013 against FC37023, FC37027, the same sources). Of the optimized blocks with the OK flag, 46 have such a reload with the option and none without.", [
    ('OK_FLAG_REREAD', [(n, 'oracle/lblk1204c', 'lblk1204c', 'FC') for n in (37009, 37013)], 'unverified')]))
FAMILIES.append(('fb_in_out_text_head', "STRING_TO_CHAR and CHAR_TO_STRING of an FB's STRING IN_OUT read and write the double word at the instance byte where the IN_OUT's pointer lies, `L DID [AR2,P#2.0]`, `T DID [AR2,P#4.0]`: the first double word of the STRING in the source, as an FC's formal has it (oracle lstr1204 FB26057-FB26083, FB26197-FB26223; the recompile round has not run).", [
    ('FB_IN_OUT_TEXT_HEAD', [(n, 'oracle/lstr1204', 'lstr1204', 'FB') for n in (26057, 26071, 26083, 26197, 26205, 26221)], 'unverified')]))

FAMILIES.append(('struct_text_elements', "A whole element of an ARRAY OF STRUCT with a STRING member copied by double-word moves, `DB.recs[2] := DB.recs[1]`, at variable indices, into and from a temporary array: the STRING projection is a leaf of the copy at constant addresses too (oracle lstc1204b).", [
    ('STRUCT_TEXT_ELEMENTS_DBS', [(36003, 'oracle/lstc1204b', 'lstc1204b'), (36004, 'oracle/lstc1204b', 'lstc1204b')], 'db'),
    ('STRUCT_TEXT_ELEMENTS', [(n, 'oracle/lstc1204b', 'lstc1204b', 'FC') for n in (36233, 36234, 36236, 36933, 36934, 36936)], True)]))

FAMILIES.append(('string_formals', "A STRING formal (IN, IN_OUT, OUT) copied to or from a DB STRING, an element of an ARRAY OF STRING and a STRING member of an element of an ARRAY OF STRUCT, at constant and variable indices: the compiler's length clip against the capacity is the plain assignment (oracle lstf1204, two option sets; the formal's capacity is not in the block, the lifted declaration says 254).", [
    ('STRING_FORMALS_DBS', [(36700, 'oracle/lstf1204', 'lstf1204')], 'db'),
    ('STRING_FORMALS', [(n, 'oracle/lstf1204', 'lstf1204', 'FC') for n in list(range(36700, 36725)) + list(range(36800, 36825))], True)]))
FAMILIES.append(('loop_return_text', "A WHILE followed by a RETURN that ends the block, whose epilogue copy is `A L 0.1; SAVE; BE` with the OK flag kept, and a FOR around FC calls that read a STRING static and store the result into an ARRAY OF STRING element of a DB (oracle lift808 FB25442, FB25331; the recompile round has not run).", [
    ('LOOP_RETURN_FBS', [(25442, 'oracle/lift808', 'lift808', 'FB')], 'unverified'),
    ('LOOP_TEXT_CALL_FBS', [(25331, 'oracle/lift808', 'lift808', 'FB')], 'unverified'),
    ('LOOP_TEXT_CALL_DBS', [(25300, 'oracle/lift808', 'lift808')], 'db')]))
FAMILIES.append(('dt_result_instance_actual', "An FC whose RET_VAL is DATE_AND_TIME, written through its pointer like an output (FC25223), and a call of a multi-instance whose IN_OUT ARRAY and STRUCT actuals are the caller's own statics, `L DINO; T DIW [AR2,P#24.0]; TAR2; + L#16; T DID [AR2,P#26.0]` in a loop (FB25326 over FB25302; oracle lift808, VM round lsp1204a not run on these two).", [
    ('DT_RESULT_FCS', [(25223, 'oracle/lift808', 'lift808', 'FC')], 'unverified'),
    ('INSTANCE_ACTUAL_FBS', [(n, 'oracle/lift808', 'lift808', 'FB') for n in (25302, 25326)], 'unverified')]))

FAMILIES.append(('staged_time_pair', "A sum or difference of two DINT_TO_TIME's, the right one a DB member or an element of a DB array at a variable index, in unoptimized code with Scl_SetOKFlag: each operand is staged and its copy of the flag follows, `L #a; T LD 2; A L 0.1; SAVE; OPN DB 39400; L DBD 0; T LD 6; CLR; A L 0.1; SAVE; L LD 2; L LD 6; +D`; the copies are DINT_TO_TIME's (oracle lstg1204 FC39421-FC39493; was refused as a staged conversion).", [
    ('STAGED_TIME_PAIR_DBS', [(39400, 'oracle/lstg1204', 'lstg1204')], 'db'),
    ('STAGED_TIME_PAIR', [(n, 'oracle/lstg1204', 'lstg1204', 'FC') for n in (
        39421, 39429, 39432, 39437, 39440, 39445, 39469, 39477, 39480, 39485, 39488, 39493)], 'unverified')]))
FAMILIES.append(('marked_pair', "Two DINTs compared as INTs with Scl_CreateDebugInfo and no OK flag, optimized: `L #d1; L #d2; TAK; TAK; ==I` is the same code for `DINT_TO_INT(d1) = DINT_TO_INT(d2)` and `DINT_TO_DATE(d1) = DINT_TO_DATE(d2)`, and the lifted text is the first; a DINT beside an INT keeps the marker on the INT, `L #d1; L #i1; TAK; TAK; ==I` is `DINT_TO_INT(d1) = WORD_TO_INT(INT_TO_WORD(i1))` (`DINT_TO_INT(d1) = i1` has no marker), and with the OK flag the code is the source's own `INT_TO_WORD(DINT_TO_INT(d1)) = INT_TO_WORD(i1)` plus the marker (oracle lnar1204 FC39452-FC39524).", [
    ('MARKED_PAIR', [(n, 'oracle/lnar1204', 'lnar1204', 'FC') for n in (39484, 39492, 39500, 39508, 39514, 39522)], True),
    ('MARKED_PAIR_DATES', [(n, 'oracle/lnar1204', 'lnar1204', 'FC') for n in (39452, 39468)], 'unverified'),
    ('MARKED_PAIR_WORDED', [(n, 'oracle/lnar1204', 'lnar1204', 'FC') for n in (39516, 39524)], 'unverified')]))

FAMILIES.append(('held_round_trip', "An unoptimized `WORD_TO_INT(INT_TO_WORD(x))` as the left operand is staged in a cell (`L #x; T LW 2; A L 0.1; SAVE; L LW 2; T LW 2; CLR; A L 0.1; SAVE`) and held there while the right operand, a parenthesised sum computed in another cell, is evaluated (element and member operands need their DB: the lifter test has none, lrt1205 FC39905 and FC39977 show them); the cell is read by the operation after it, and the copies are the conversion's, not a lost operand (oracle lrt1205 FC39904-FC40145).", [
    ('HELD_ROUND_TRIP', [(n, 'oracle/lrt1205', 'lrt1205', 'FC') for n in (40097, 40113, 40129, 40145)], True)]))

FAMILIES.append(('held_shifted', "A constant a variable holds after T, shifted: the variable, the compiler keeps ACCU1 and does not reload it, so `ch := 'z'; s := CHAR_TO_STRING(ch);` is `L B#16#7A; T #ch; SLW 8`; the literal `CHAR_TO_STRING('z')` folds whole into a STRING[1] temporary (oracle lchs1205 FC39741, FC39761, opt=y; the other steps after such a store already lift the variable, FC39743 .. FC39767). Pinned from the lifter: the VM round lcs1205a of the literal form differs (LOCDATALEN 2 -> 24).", [
    ('HELD_SHIFTED_FCS', [(n, 'oracle/lchs1205', 'lchs1205', 'FC') for n in (39741, 39761)], 'unverified')]))

FAMILIES.append(('held_cast', "Optimized code evaluates a conversion around a variable in source order, before the other operand's code, and holds it in ACCU2 or a local cell while that code runs; a plain variable is loaded after it. Any conversion does it (`WORD_TO_INT(w)`, `INT_TO_DINT(x)`, `DINT_TO_INT(d)`, a codeless pair), whichever side it stands on; with Scl_SetOKFlag each step leaves a SAVE after the load, with Scl_CreateDebugInfo a right operand's pair leaves `TAK; TAK`. The pair of an INT is `WORD_TO_INT(INT_TO_WORD(x))`, and `x * (k + 3)` read plain, `L #k; L 3; +I; L #x; *I`, differs from it. Element and member operands need their DB, which the lifter test has none (lrt1205 FC39902-FC40087 show them, the lq17a blocks hold the element in an IN_OUT ARRAY) (oracle lrt1205 FC40116-FC40150, lq17a FC43000-FC43027, the DB number of the IN_OUT ARRAY kept in a local word after a held word FC43001, FC43021). Pinned from the lifter, the recompile round of lrt1205's 42 blocks (VM round lrh1205e) is the evidence for the order.", [
    ('HELD_CAST_SUMS', [(n, 'oracle/lrt1205', 'lrt1205', 'FC') for n in (40116, 40118, 40126, 40127, 40148, 40150)], 'unverified'),
    ('HELD_CAST_ELEMENTS', [(n, 'oracle/lq17a', 'lq17a', 'FC') for n in (43000, 43001, 43002, 43003, 43004, 43005, 43006, 43007, 43020, 43021, 43022, 43023, 43024, 43025, 43026, 43027)], 'unverified')]))

FAMILIES.append(('staged_bit_pair', "Two numbers compared with `=` or `<>` that unoptimized code staged in local words with no copy of the OK flag after the stores: each side's `T LW n` count is the number of its conversions without code (`L #d1; T LW 2; L LW 2; T LW 2; L #i1; T LW 4; L LW 2; L LW 4; ==I` is `INT_TO_WORD(DINT_TO_INT(d1)) = INT_TO_WORD(i1)`: DINT_TO_INT and INT_TO_WORD on the left, INT_TO_WORD on the right, a finished bit string each), in either operand order (oracle lnar1204 FC39520-FC39529, FC39552-FC39561).", [
    ('STAGED_BIT_PAIR', [(n, 'oracle/lnar1204', 'lnar1204', 'FC') for n in (39520, 39521, 39528, 39529, 39552, 39553, 39560, 39561)], True)]))

FAMILIES.append(('staged_date_round_trip', "`DATE_TO_DINT(DINT_TO_DATE(x))` unoptimized stages a DINT as `T LD n; L LD n; T LW n; L LW n; T LD n`: a word taken back into a double word without code, the only widening of a DINT's 16 bits that has none, so the narrowing was DINT_TO_DATE (fz1125s1601 FC20748: `tmpdires := DATE_TO_DINT(DINT_TO_DATE(-tmpdires)) - indi15`; the INT_TO_WORD pair of FB21387 reads a DB and is checked by the source gate only).", [
    ('STAGED_DATE_ROUND_TRIP', [(20748, 'oracle/fz1125s1601', 'fz1125s1601', 'FC')], True),
    ('STAGED_DATE_ROUND_TRIP_CALLEES', [(20001, 'oracle/fz1125s1601', 'fz1125s1601', 'FC')], True)]))

FAMILIES.append(('staged_time_operands', "Unoptimized code stages a conversion without code in a local slot (`T LD n`), and the OK flag copy after the store belongs to the conversion even when the stage is a negation (`-x` restaged: NEGD), is held across the right operand's code (a quotient, a call, a comparison's plain load) before the reload, or the statement ends in a comparison: `outbo := DINT_TO_TIME(a) > DINT_TO_TIME(DINT#5 / b)` is `L a; T LD 66; CLR; A L 20.1; SAVE; L 5; L b; /D; T LD 70; ...; L LD 66; L LD 70; >D`. A call's staged result is typed for the conversion it feeds, and a comparison ends an index scale (fz1125s1601 FB21068, FC21310, FC20295, FB20688; fz1126s1641 FB20901; fz1126s1681 FC21473).", [
    ('STAGED_TIME_OPERANDS_CALLEES', [(20001, 'oracle/fz1125s1601', 'fz1125s1601', 'FC'),
                                      (20004, 'oracle/fz1125s1601', 'fz1125s1601', 'FC')], True),
    ('STAGED_TIME_OPERANDS_FBS', [(20002, 'oracle/fz1125s1601', 'fz1125s1601', 'FB')], True),
    ('STAGED_TIME_OPERANDS_DBS', [(20000, 'oracle/fz1125s1601', 'fz1125s1601'),
                                  (20003, 'oracle/fz1125s1601', 'fz1125s1601')], 'db'),
    ('STAGED_TIME_OPERANDS', [(21068, 'oracle/fz1125s1601', 'fz1125s1601', 'FB'),
                              (21310, 'oracle/fz1125s1601', 'fz1125s1601', 'FC'),
                              (20295, 'oracle/fz1125s1601', 'fz1125s1601', 'FC'),
                              (20901, 'oracle/fz1126s1641', 'fz1126s1641', 'FB'),
                              (21473, 'oracle/fz1126s1681', 'fz1126s1681', 'FC')], 'unverified')]))

ONLY = [n for n in os.environ.get('ONLY', '').split(',') if n]
written = []
skipped = []
FAMILIES.append(('bool_range',"BYTE_, WORD_ and DWORD_TO_BOOL under Scl_SetOKFlag check the bits above the first before the shift, `L #w; PUSH; AW W#16#FFFE; JZ b; CLR; = flag; b: TAK; SRW 1`, and the same with `OK := FALSE; RETURN` (oracle lblk1204c FC37014-FC37021, FC37042-FC37049, FC37050-FC37055; mega11 FC225 was refused at the first). Pinned from the lifter, not yet recompiled.", [
    ('BOOL_RANGE', [(37006, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37014, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37015, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37016, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37017, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37018, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37021, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37042, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37043, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37044, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37045, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37046, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37047, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37048, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37049, 'oracle/lblk1204c', 'lblk1204c', 'FC')], True),
    ('OK_RETURN', [(37050, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37051, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37052, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37053, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37054, 'oracle/lblk1204c', 'lblk1204c', 'FC'), (37055, 'oracle/lblk1204c', 'lblk1204c', 'FC')], 'unverified')]))
FAMILIES.append(('guard_join', "The join of an IF ENO whose THEN falls into an EN guard, with an FC's call followed by the load of a local before its join (FC37203-FC37206) (`A BR; JCN j; L 3; T #o; j: CLR; A go; SAVE; CLR; A go; JCN m; <call>; m:`) is the IF's, not the EN := FALSE block the statements before fall into; mega11 FC219 was refused as Jumps. With the SetOKFlag y, the options' other signs differ only in the known sign (oracle lblk1204e). Pinned from the lifter, not yet recompiled.", [
    ('GUARD_JOIN_FCS', [(37190, 'oracle/lblk1204e', 'lblk1204e', 'FC')], True),
    ('GUARD_JOIN_FBS', [(37191, 'oracle/lblk1204e', 'lblk1204e', 'FB')], True),
    ('GUARD_JOIN_DBS', [(37192, 'oracle/lblk1204e', 'lblk1204e')], 'db'),
    ('GUARD_JOIN', [(37200, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37201, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37202, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37203, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37204, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37205, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37206, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37207, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37208, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37209, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37210, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37211, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37212, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37213, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37214, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37215, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37216, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37217, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37218, 'oracle/lblk1204e', 'lblk1204e', 'FC'), (37219, 'oracle/lblk1204e', 'lblk1204e', 'FC')], 'unverified')]))
FAMILIES.append(('bool_then_real', "The copy after a BYTE_, WORD_ or DWORD_TO_BOOL store is the conversion's own: `= #x; A L 0.3; SAVE; L #i; DTR; SAVE; L 2.0; /R` is `x := DWORD_TO_BOOL(d); r := DINT_TO_REAL(i) / 2.0`, not a DINT_TO_REAL(2) (oracle lblk1204d FC37100-FC37108). Pinned from the lifter, not yet recompiled.", [
    ('BOOL_THEN', [(37100, 'oracle/lblk1204d', 'lblk1204d', 'FC'), (37101, 'oracle/lblk1204d', 'lblk1204d', 'FC'), (37102, 'oracle/lblk1204d', 'lblk1204d', 'FC'), (37103, 'oracle/lblk1204d', 'lblk1204d', 'FC'), (37104, 'oracle/lblk1204d', 'lblk1204d', 'FC'), (37105, 'oracle/lblk1204d', 'lblk1204d', 'FC'), (37106, 'oracle/lblk1204d', 'lblk1204d', 'FC'), (37107, 'oracle/lblk1204d', 'lblk1204d', 'FC'), (37108, 'oracle/lblk1204d', 'lblk1204d', 'FC')], 'unverified')]))
FAMILIES.append(('eno_read', "`r := SQRT(x); IF ENO THEN`, `IF NOT ENO`, `o := REAL_TO_INT(x); IF NOT ENO` under Scl_SetOKFlag without debug info: the code is `CLR; A L 8.1; SAVE; JCN` (or `SAVE; NOT; JCN`), a copy of the OK flag, read as ENO the way `A BR` is with the debug option (oracle lblk1204f FC37312-FC37318, mega11 FC225; source_gate same). `done := ENO` and ABS's bare `SAVE; JCN` stay refused.", [
    ('ENO_READ', [(n, 'oracle/lblk1204f', 'lblk1204f', 'FC') for n in (37312, 37313, 37314, 37316, 37317, 37318)], 'unverified')]))
FAMILIES.append(('eno_leftover', "`r := SQRT(x); IF NOT ENO`, `o := 1; IF NOT ENO` without Scl_SetOKFlag: the code is `T #r; NOT; JCN`, a `NOT` and a jump on the RLO the prologue's `SET` left, which is the source's ENO (the compiler drops the `A BR` there), lifted as `IF NOT ENO THEN`; before, held as constant TRUE and written `IF NOT TRUE`, it was refused (VM round lbh1204a: these nine recompile differently from that). A bare `= #done` there stays `done := TRUE`: `done := TRUE` compiles to the same bytes (oracle lblk1204h FC37528, every third block to FC37552; lq18a opt=y FC44009). With the option the read is `A BR` and lifts equal to its source (FC37500-37526, FC37554-37607).", [
    ('ENO_LEFTOVER', [(37528, 'oracle/lblk1204h', 'lblk1204h', 'FC'), (37531, 'oracle/lblk1204h', 'lblk1204h', 'FC'), (37534, 'oracle/lblk1204h', 'lblk1204h', 'FC'), (37537, 'oracle/lblk1204h', 'lblk1204h', 'FC'), (37540, 'oracle/lblk1204h', 'lblk1204h', 'FC'), (37543, 'oracle/lblk1204h', 'lblk1204h', 'FC'), (37546, 'oracle/lblk1204h', 'lblk1204h', 'FC'), (37549, 'oracle/lblk1204h', 'lblk1204h', 'FC'), (37552, 'oracle/lblk1204h', 'lblk1204h', 'FC')], 'unverified')]))
FAMILIES.append(('eno_entry_rlo', "ENO without Scl_SetOKFlag and with the optimizer on: the `A BR` is dropped where the RLO is the prologue's, so a `NOT`, a jump or a read of a temp bit stored from it (`= L 0.2; A L 0.2; A #b`) is the source's ENO, not TRUE: `done := ENO AND b`, `done := b OR NOT ENO`, `r := x * 2.0; IF ENO THEN`, `k := p; IF NOT ENO THEN .. ELSE ..` (oracle lq18a opt=y debug=n FC44004, FC44005, FC44007, FC44009). A bare `= #done` stays TRUE: `done := TRUE` compiles to the same bytes (lift644 FC1425, FC1430).", [
    ('ENO_ENTRY_RLO', [(n, 'oracle/lq18a', 'lq18a', 'FC') for n in (44004, 44005, 44007, 44009)], 'unverified')]))
FAMILIES.append(('eno_leftover_jump', "`r := SQRT(x); IF ENO THEN` without Scl_SetOKFlag: the code is `T #r; JCN`, the jump tests the RLO the prologue's `SET` left, lifted as `IF ENO THEN` (oracle lblk1204h FC37527 and every third block to FC37548, but FC37539 and FC37551, whose store follows no standard function and which stay refused). The `NOT; JCN` forms stay refused. Pinned from the lifter; the VM round decides.", [
    ('ENO_LEFTOVER_JUMP', [(n, 'oracle/lblk1204h', 'lblk1204h', 'FC') for n in (37527, 37530, 37533, 37536, 37542, 37545, 37548)], 'unverified')]))
FAMILIES.append(('eno_saved_shift', "`d2 := ABS(x)` or `SHL(IN := d, N := 2)` followed by `IF ENO` under Scl_SetOKFlag: the code is `T; SAVE; JCN` with no flag copy, lifted as `IF ENO THEN` with the option set by that SAVE (oracle lblk1204f FC37315, FC37319; lbe1204a FC37303, FC37307). Pinned from the lifter; the VM round decides.", [
    ('ENO_SAVED_SHIFT', [(37315, 'oracle/lblk1204f', 'lblk1204f', 'FC'), (37319, 'oracle/lblk1204f', 'lblk1204f', 'FC')], 'unverified')]))
FAMILIES.append(('eno_done_flag', "`done := ENO` after a SQRT under Scl_SetOKFlag: `CLR; A flag; SAVE; = #done; SAVE; BE`, the BR the block ends with is the flag's copy (oracle lblk1204f FC37323; lbe1204a FC37311). Pinned from the lifter; the VM round decides.", [
    ('ENO_DONE_FLAG', [(37323, 'oracle/lblk1204f', 'lblk1204f', 'FC')], 'unverified')]))
FAMILIES.append(('eno_after_load', "`o := DINT_TO_INT(i)` or `o := 1` followed by `IF ENO` without Scl_SetOKFlag: the code is `L; T #o; JCN` on the prologue's RLO (oracle lblk1204h FC37539, FC37551). Pinned from the lifter; the VM round decides.", [
    ('ENO_AFTER_LOAD', [(37539, 'oracle/lblk1204h', 'lblk1204h', 'FC'), (37551, 'oracle/lblk1204h', 'lblk1204h', 'FC')], 'unverified')]))
FAMILIES.append(('struct_row_result', "An SFC 20 between two rows of an ARRAY OF STRUCT in a DB whose RET_VAL the source reads, `rd := SFC20(EN := go, SRCBLK := DB.stations[1].valves, DSTBLK := DB.stations[3].valves); IF ENO THEN o := 1; END_IF`: the code is the copy's, the call guarded by EN and the result loaded at the join (`L LW 160; T #rd`), so the call stays a call and is not the assignment `DB.stations[3].valves := DB.stations[1].valves`, whose result nothing reads (oracle lstc1204b FC36224-FC36924, the four options of FC36224, FC36324, FC36424, FC36524).", [
    ('STRUCT_ROW_RESULT_DBS', [(36000, 'oracle/lstc1204b', 'lstc1204b')], 'db'),
    ('STRUCT_ROW_RESULT', [(n, 'oracle/lstc1204b', 'lstc1204b', 'FC') for n in (36224, 36324, 36424, 36524)], 'unverified')]))
FAMILIES.append(('real_to_int_unoptimized', "`o := REAL_TO_INT(x)` compiled unoptimized without Scl_SetOKFlag is `RND; T #o`, lifted as REAL_TO_INT(x), not DINT_TO_INT(ROUND(x)), which recompiled with a different body and LOCDATALEN 2 -> 6 (VM round lbh1204a; oracle lblk1204h FC37590-FC37592). The source text of the three is the lifter's: pinned from the lifter, the VM round decides.", [
    ('REAL_TO_INT_UNOPTIMIZED', [(n, 'oracle/lblk1204h', 'lblk1204h', 'FC') for n in (37590, 37591, 37592)], 'unverified')]))
FAMILIES.append(('instance_call_en', "An FB call through its instance DB with EN := go carries the guard the jump over it makes, as an FC's does: `A go; SAVE; CLR; A go; JCN m; <inputs stored, LAR2; CDB; UC FB; CDB, in/outs copied back>; m:`, with and without Scl_SetOKFlag and its ENO test after the join (oracle lblk1204b FC32110 and its seven option combinations; FC32111 is the same call without EN; mega11 FC219 was refused as EnoSaved). Pinned from the lifter, not yet recompiled.", [
    ('INSTANCE_CALL_EN_CALLEES', [(32050, 'oracle/lblk1204b', 'lblk1204b', 'FB')], True),
    ('INSTANCE_CALL_EN_DBS', [(32051, 'oracle/lblk1204b', 'lblk1204b')], 'db'),
    ('INSTANCE_CALL_EN', [(32110, 'oracle/lblk1204b', 'lblk1204b', 'FC'), (32111, 'oracle/lblk1204b', 'lblk1204b', 'FC'), (32130, 'oracle/lblk1204b', 'lblk1204b', 'FC'), (32131, 'oracle/lblk1204b', 'lblk1204b', 'FC'), (32150, 'oracle/lblk1204b', 'lblk1204b', 'FC'), (32151, 'oracle/lblk1204b', 'lblk1204b', 'FC'), (32170, 'oracle/lblk1204b', 'lblk1204b', 'FC'), (32171, 'oracle/lblk1204b', 'lblk1204b', 'FC'), (32190, 'oracle/lblk1204b', 'lblk1204b', 'FC'), (32191, 'oracle/lblk1204b', 'lblk1204b', 'FC'), (32210, 'oracle/lblk1204b', 'lblk1204b', 'FC'), (32211, 'oracle/lblk1204b', 'lblk1204b', 'FC'), (32230, 'oracle/lblk1204b', 'lblk1204b', 'FC'), (32231, 'oracle/lblk1204b', 'lblk1204b', 'FC'), (32250, 'oracle/lblk1204b', 'lblk1204b', 'FC'), (32251, 'oracle/lblk1204b', 'lblk1204b', 'FC')], 'unverified')]))

FAMILIES.append(('struct_array_members', "An ARRAY OF STRUCT member of an element of an ARRAY OF STRUCT copied whole, `DB.rows[2].cells := DB.rows[0].cells`, `one[2].solo`, `grid[2].m` (two dimensions): the unrolled double-word moves are one copy of the member, as the source writes it, and recompile with its local data (oracle lstc1204b, VM round lsx1204b: LOCDATALEN 164 -> 160 when lifted as separate double words).", [
    ('STRUCT_ARRAY_MEMBERS_DBS', [(36002, 'oracle/lstc1204b', 'lstc1204b')], 'db'),
    ('STRUCT_ARRAY_MEMBERS', [(n, 'oracle/lstc1204b', 'lstc1204b', 'FC') for n in (
        36206, 36208, 36210, 36212, 36306, 36308, 36310, 36312, 36906, 36908, 36910, 36912)], True)]))


FAMILIES.append(('goto_then_loop', "A GOTO loop whose label starts a statement list and whose IF ends in a GOTO back to it after statements of its own, an assignment or a nested IF .. ELSE (the THEN's JU to the GOTO's own JU with Scl_CreateDebugInfo), with or without statements the source keeps after the GOTO (the compiler keeps them, no jump reaches them): the header holds statements, its JCN goes right past the latch, which a FOR or WHILE header (no statements before the test) does not (oracle lgoto1204, lifted text equal to the source in source_gate).", [
    ('GOTO_THEN_LOOP', [(n, 'oracle/lgoto1204', 'lgoto1204', 'FC') for n in (
        *range(33016, 33032), *range(33056, 33072))], True)]))

FAMILIES.append(('single_member_copy', "A STRUCT of one member copied from an ARRAY OF STRUCT element at a variable index, unoptimized with Scl_CreateDebugInfo: the whole copy adds the zero offset with the variable part first (`L LD 2; L L#0; +D`), the member's copy with the constant first (oracle lreal1204m FC38717/38718, FC38725/38726; lreal1204 FC38551, FC38569, recompile round lrl1204a: the member text of a whole copy gave DIFF MC5CODE, LOCDATALEN 10->6).", [
    ('SINGLE_MEMBER_COPY_DBS', [(38700, 'oracle/lreal1204m', 'lreal1204m')], 'db'),
    ('SINGLE_MEMBER_COPY', [(38717, 'oracle/lreal1204m', 'lreal1204m', 'FC'), (38718, 'oracle/lreal1204m', 'lreal1204m', 'FC'), (38725, 'oracle/lreal1204m', 'lreal1204m', 'FC'), (38726, 'oracle/lreal1204m', 'lreal1204m', 'FC')], 'unverified')]))
FAMILIES.append(('in_out_slot', "An FB's ARRAY IN_OUT passed on as an ANY: the instance's pointer slot copied whole, `L DW#16#10050008; T LD 2; L DIW [AR2,P#2.0]; T LW 6; L DID [AR2,P#4.0]; T LD 8`, is the formal itself in the call's argument (oracle lblk1204b FB32115-FB32255, every option set; the same blocks with a DB or a static as the other side).", [
    ('IN_OUT_SLOT_DBS', [(32000, 'oracle/lblk1204b', 'lblk1204b'), (32001, 'oracle/lblk1204b', 'lblk1204b')], 'db'),
    ('IN_OUT_SLOT', [(n, 'oracle/lblk1204b', 'lblk1204b', 'FB') for n in [32115, 32135, 32155, 32175, 32195, 32215, 32235, 32255]], 'unverified')]))
FAMILIES.append(('call_result_any', "A function returning DATE_AND_TIME, REAL or TIME called inside the ANY parameter of another call, `FC40100(any_target := FC40101(seed_value := x))`: the result goes to a temporary in scratch (`UC FC40101 {.., P#L 12.0}` with the pointer `DW#16#87000020`), then the ANY header `DW#16#100E0001` and the same pointer name it, so the nested call is the actual (oracle lcp1205 FC40110-FC40133, every option set; lift808 FC25224). Pinned from the lifter, the options of some differ by the signs the lifter infers.", [
    ('CALL_RESULT_ANY_CALLEES', [(n, 'oracle/lcp1205', 'lcp1205', 'FC') for n in range(40100, 40105)], True),
    ('CALL_RESULT_ANY', [(n, 'oracle/lcp1205', 'lcp1205', 'FC') for n in range(40110, 40134)], 'unverified')]))

FAMILIES.append(('elsif_empty_else', "An ELSIF chain in a WHILE whose last branch ends in an IF with CONTINUE and whose ELSE is empty (`ELSE ;`): the THEN's dead `JU` before the latch the JCNs go to (oracle lift515 FC12914; FC12913 without the ELSE has none).", [
    ('ELSIF_EMPTY_ELSE', [(n, 'oracle/lift515', 'lift515', 'FC') for n in (12913, 12914)], True)]))

FAMILIES.append(('folded_if_elsif', "A THEN whose JU is threaded past the JU of a folded IF FALSE that has an ELSIF chain and an ELSE after its dead THEN (oracle fz1125s1601 FB21113, with its callee FC20001 and DB20000).", [
    ('FOLDED_IF_ELSIF', [(21113, 'oracle/fz1125s1601', 'fz1125s1601', 'FB')], True),
    ('FOLDED_IF_ELSIF_CALLEES', [(20001, 'oracle/fz1125s1601', 'fz1125s1601', 'FC')], True),
    ('FOLDED_IF_ELSIF_DBS', [(20000, 'oracle/fz1125s1601', 'fz1125s1601')], 'db')]))

FAMILIES.append(('date_sub_store', "The copy of the OK flag after a DINT stored from a DATE difference, `TIME_TO_DINT(DINT_TO_DATE(a) - DINT_TO_DATE(b))`, belongs to TIME_TO_DINT, not to the constant the next statement starts with (oracle fz1126s1641 FC20716, FC21511; also fz1125s1601 FB20583, FB20854, FB20955 and fz1126s1681 FC20485, FC20492, which refused as SharedCopy). Pinned from the lifter, not yet recompiled.", [
    ('DATE_SUB_STORE', [(n, 'oracle/fz1126s1641', 'fz1126s1641', 'FC') for n in (20716, 21511)], 'unverified')]))
FAMILIES.append(('char_byte_store', "A BYTE stored from CHAR_TO_BYTE(INT_TO_CHAR(i)) with Scl_SetOKFlag: the mask is INT_TO_CHAR's, the copy after the store the outer conversion's, so the next constant folds nothing (oracle lshc1204 FC39604, FC39610). Pinned from the lifter.", [
    ('CHAR_BYTE_STORE', [(n, 'oracle/lshc1204', 'lshc1204', 'FC') for n in (39604, 39610, 39625, 39626, 39627, 39628, 39631, 39632, 39633, 39634)] + [(21534, 'oracle/fz1126s1681', 'fz1126s1681', 'FC')], 'unverified')]))
FAMILIES.append(('struct_copy_variable', "A STRUCT element copied whole at a variable index, `ta[i] := tb[i]`, `ta[i] := ts`, `ts := tb[i]`, `ta[i] := tb[j]`, `ta[i + 1] := tb[i]` of 64-byte elements in temporaries or statics: SFC 20 on two ANYs built at run time, `L #i; ITD; L L#1; -D; L L#512; *D; [TAR2; +D]; [+ L#n]; OD DW#16#87000000` (84000000 with DINO in an FB). The STRUCT has one ARRAY member that spans it, so the element and its member name the same bytes and the element is taken (oracle lq28a, opt=y FC52000-FB52012 and opt=n FC52100-FB52112, SetOKFlag n). The same copy as the only statement of a FOR, `FOR k := 1 TO 3 DO ta[k] := tb[k]; END_FOR` (lq28b FC52203, FB52205 opt=y, FC52303, FB52305 opt=n): the ARRAY member the call stores is not named by the steps, so the loop summary adds it once a pass shows its version changing.", [
    ('STRUCT_COPY_VARIABLE', [(n, 'oracle/lq28a', 'lq28a', 'FC') for n in (*range(52000, 52005), *range(52100, 52105))], True),
    ('STRUCT_COPY_VARIABLE_FBS', [(n, 'oracle/lq28a', 'lq28a', 'FB') for n in (52010, 52011, 52012, 52110, 52111, 52112)], True),
    ('STRUCT_COPY_LOOP', [(n, 'oracle/lq28b', 'lq28b', 'FC') for n in (52203, 52303)], 'unverified'),
    ('STRUCT_COPY_LOOP_FBS', [(n, 'oracle/lq28b', 'lq28b', 'FB') for n in (52205, 52305, 52206, 52306)], 'unverified')]))

for name, doc, tables in FAMILIES:
    if ONLY and name not in ONLY:
        continue
    path = f'{OUT}/probes/{name}.rs'
    try:
        text = family(doc, tables)
    except MissingSource as e:
        # the other families still come out; the table in the repository
        # stays as it is, as only a family's own file is copied anyway
        print(f'gen_tests: {name} skipped, {e}', file=sys.stderr)
        skipped.append(name)
        continue
    written.append(path)
    with open(path, 'w') as f:
        f.write(text)
format_generated(f'{OUT}/probes', written)
if skipped:
    print(f'gen_tests: {len(skipped)} families skipped: {", ".join(skipped)}', file=sys.stderr)
