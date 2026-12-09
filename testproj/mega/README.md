# Mega test project (synthetic S7-SCL)

One STEP 7 Classic program written in S7-SCL V5.x (plus a few STL sources for UDTs and DBs) whose only
purpose is to be **expressive**: every construct that SCL code contains, the frequent ones in combination,
in roughly the proportions of real code. It controls nothing; it has to compile in STEP 7 V5.x without errors,
download to a CPU (PLCSIM) and come back by upload.

Everything here is synthetic. Real projects were only counted (statement kinds, call forms, access paths,
types, declaration forms); no name, comment, logic or block number was taken from them. The library blocks of
`30_*` and `40_*` marked `// adapted from stkit/STOUT ...` are adaptations of the author's own ST library
(Apache-2.0). The `60_*` blocks are written after the constructs described in H. Berger's STL/SCL book,
not copied from it.

## Files

- `src/`: the sources, compiled in **file name order** (a block names only blocks of earlier files):
  `00_Symbols.sdf` symbol table (517 symbols), `10_` UDTs and global DBs, `30_` library FCs/FBs,
  `40_` devices and control FBs, `50_` plant blocks (deep paths, absolute operands, AT views, ANY/BLOCK_DB, SFCs),
  `60_` the Berger constructs, `70_` the station layer, `90_` instance DBs and OBs.
  `*_99_doubts.scl` hold one less certain construct per block; those that STEP 7 refused are removed.
- `notes/`: per part, which construct is in which block, option lines, what was left out.
- `rejected/`: blocks STEP 7 SCL V5.x refused, with the reason (kept as negative examples).

| part | UDT | DB | FC | FB |
|---|---|---|---|---|
| types + plant (`10_`, `50_`) | UDT1–22 | DB1–17, DB39, DB60–63 | FC140–198 | FB100–149 |
| lib (`30_`) | UDT40–43 | DB40–44 | FC49–99, FC401–441 | FB1–48 |
| dev (`40_`) | UDT50–58 | DB50–59, inst DB150–169 | FC100–110 | FB50–92 |
| berger (`60_`) | UDT60–62 | DB200–221 | FC200–296 | FB200–241 |
| integ (`70_`, `90_`) | UDT70–73 | DB230–233, inst DB300–327 | FC300–313 | FB300–322 |

FC1–FC40 are left free for the IEC library blocks SCL copies in by number (CONCAT FC2, LEN FC21, ...).

## Status (2026-11-27)

- Compiled by STEP 7 V5.x through the oracle (`oracle.sh`, 76 sources + symbol table): 0 errors;
  89 DBs, 248 FCs, 87 FBs, 8 OBs in the program, 28 of the FCs IEC library blocks.
- `tools/scl_lint.py src/*`: clean.
- Downloaded to S7-PLCSIM, run and stopped, uploaded into an empty project.
- `sclbench project lift` of the compiled program: 195 of the 307 own FCs and FBs lift. The refusals
  are new idioms for the lifter (LIMIT/MAX/MIN/SEL, TIMER/COUNTER/BLOCK formals, a variable index into a
  DB declared as a UDT, S5 counters, AT views, ENO reads, CHAR/STRING conversions, DT arithmetic of the IEC library).

## Rules of STEP 7 SCL V5.x learned while compiling it

- An empty statement list (`IF a THEN ELSE`, `FOR ... DO END_FOR`) is "Unknown statement": write `;`.
- `T#-5S` is "Incorrect time data format": write `T#0MS - T#5S`.
- S5 timer and counter functions (`S_ODT`, `S_PEXT`, `S_CD`...) only as a value (`x := S_ODT(...)`), not as a call statement.
- The result of a STRING function or of DT ± TIME into an FC's VAR_OUTPUT is "Illegal parameter assignment":
  go through a VAR_TEMP. `=` on STRING or DT inputs of an FC likewise needs TEMP copies (they are IEC calls).
- `VERSION : '0.1'` with quotes fails in a DATA_BLOCK (one error without text); FCs and FBs take the quotes.
- An instance DB's symbol must have the type `FB n`, not `DB n` (one error per DB, without text).
- `WORD_TO_BLOCK_DB(i)` cannot be passed as a BLOCK_DB actual; `$>` in a TITLE is an illegal character.
- Refused too: `#var`, a positional call of an FC with two parameters, `SHR` of an INT, a literal longer than
  `STRING[4]`, a CHAR in `CONCAT`, a line continuation `$>...$<`, an FC call statement dropping an INT result,
  `CODE_VERSION1`.
