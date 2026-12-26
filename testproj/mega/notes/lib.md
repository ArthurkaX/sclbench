# lib part

Files: 30_00_types (UDT40-43), 30_01_bits, 30_02_crc, 30_03_arrays, 30_04_filter, 30_05_scaling, 30_06_signal,
30_07_datetime, 30_08_math, 30_09_bytes, 30_10_text, 30_11_db (DB40-44), 30_12_dbuse, 30_99_doubts
(renamed from doubts.scl: dev already has a doubts.scl). 103 symbols in symbols.tsv. About 95 blocks (more than the 35-50 asked: most are short).

## Constructs -> blocks
- Return types: VOID FC409 FC420 FC422; BOOL FC412 FC440 FC58; INT FC401 FC61; DINT FC407 FC82; REAL FC430; WORD FC403 FC413; DWORD FC404 FC410; TIME FC72;
  STRING[n] FC50-FC53 FC57 FC59; DATE FC68 FC73; TIME_OF_DAY FC69; CHAR FC56; BYTE FC415-FC418.
- WHILE FC401 FC406 FC83; REPEAT FC411 FC82; EXIT FC402 FC431; CONTINUE FC84; RETURN FC411 FC425; FOR negative step FC402 FC420 FC80 FB15; FOR step 2 FC84.
- Nested loops 3 deep FC85; 2D arrays FC426 FC432 FC85; CASE lists/ranges/CONST labels FC61 FC63 FC56 FB14; ELSIF chains FC441 FC422 FB1.
- MOD DIV XOR SHL SHR ROL ROR: FC401-FC419 FC66 FC67 FC94; SEL FC79; LIMIT ABS SQRT SQR EXP EXPD LN LOG SIN COS TAN ASIN ACOS ATAN ROUND TRUNC: FC86 FC78 FC423.
- VAR_IN_OUT arrays/UDT: FC413-FC426 FC431; ANY + STRUCT view FC95 (shape of oracle lift230 FC3911); BLOCK_DB parameter FC87;
  AT views FC418 (array), FC64/FC65 (DATE_AND_TIME bytes, BCD), FC96/FC97 (REAL<->DWORD).
- Multi-instances of own FBs: FB5 (FB1), FB7 (FB2, FB1), FB14 (FB10); SFB0/3/4/5 instances FB10 FB12 FB13 FB16 FB17.
- Positional calls: FC412 (FC401), FC60(year) in FC61/FC68, I_STRNG FC50, R_STRNG FC54, STRNG_I FC55, LEN. Named calls elsewhere.
- Symbol calls: Interpolate (no quotes) FC438; RingPush (no quotes) and "RingAt" (quotes) FC439.
- OK flag assignment: FC81 (file with Scl_SetOKFlag:='y'). EN/ENO: FC99 (doubt).
- IEC string FCs: FC50-FC59 (LEN LEFT RIGHT MID FIND CONCAT INSERT DELETE REPLACE I_STRNG R_STRNG STRNG_I).
- Compiler options: filters differ per file (debug y in 04/05; array limits y in 03; opt n in 05; SetOK y in 08; none in 00/02/06/09/11/99).
- Block attributes TITLE/VERSION/AUTHOR/NAME/FAMILY: FC401. Initial values: DB44 (list and n(x)), FB15 (-1), UDT40.
- Global DB access: FC438 FC439 FC49 (DB42.xs, DB41.ring, DB43.z as actual parameters). DBs: DB40 (UDT41), DB41 (struct with UDT40), DB42/43 (UDT based, assigned in BEGIN), DB44.

## Left out
Lrc is kept; Crc32, Median of arbitrary length, Easter as DATE, Percentile on DB, Vote with timers: dropped for size. No test FBs.
64-bit, WSTRING, ENUM, POINTER, methods: replaced as described in the task. No TON via R_TRIG.

## Doubts (30_99_doubts.scl, one construct per block)
FC98 AT view over VAR_IN_OUT array (manual shows VAR_INPUT only); FC99 EN := in a call and ENO; FC88 CHAR as STRING argument;
FB48 SFC64() without parameters as an expression. Also unverified by oracle but in the manual: DATA_BLOCK source forms in 30_11 (UDT-based
DB with BEGIN assignments, STRUCT DB with initial list), FC87 dbn.DW[idx], TYPE in 30_00, STRING[n] as FC return type,
CONST inside FC/FB, FOR bound with LIMIT(), array element in index LIMIT(...) (FC93), call with comparison argument SEL(G := a > b ...).
Local data: largest FC temp is FC423 (64 B copy), FB3 temp 64+ B.
Names: FC with IN_OUT arrays need actual arrays of exactly the same bounds/type.

## Checks
scl_lint.py on all files: clean. Gate parser (source_gate.Parser) on 30_01..30_12 and 30_99: no errors. collect.py name check: no lib lines left.
