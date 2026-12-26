# berger part

Source: census/berger/examples (catalog B-rows). Files 60_01..60_10 are examples believed valid V5 (checked against SCL_V5.1_r.txt); 60_99_doubts.scl has one doubtful construct per block (FC250-FC295, FB240-FB242, DB220, DB221), each with its own option line.

## Mapping old -> new
UDT9301 -> UDT60
UDT9302 -> UDT61
UDT9303 -> UDT62
DB9201 -> DB200
DB9202 -> DB201
DB9211 -> DB202
DB9212 -> DB203
DB9213 -> DB204
DB9292 -> DB220
DB9291 -> DB221
FC9001 -> FC200
FC9002 -> FC201
FC9011 -> FC202
FC9012 -> FC203
FC9013 -> FC204
FC9021 -> FC205
FC9022 -> FC206
FC9023 -> FC207
FC9031 -> FC208
FC9032 -> FC209
FC9033 -> FC210
FC9041 -> FC211
FC9042 -> FC212
FC9043 -> FC213
FC9044 -> FC214
FC9045 -> FC215
FC9046 -> FC216
FC9047 -> FC217
FC9048 -> FC218
FC9051 -> FC219
FC9061 -> FC220
FC9063 -> FC221
FC9064 -> FC222
FC9065 -> FC223
FC9071 -> FC224
FC9072 -> FC225
FC9081 -> FC250
FC9082 -> FC251
FC9083 -> FC252
FC9084 -> FC253
FC9085 -> FC254
FC9086 -> FC255
FC9087 -> FC256
FC9088 -> FC257
FC9089 -> FC258
FC9090 -> FC259
FC9091 -> FC260
FC9092 -> FC261
FC9093 -> FC262
FC9094 -> FC263
FC9095 -> FC264
FB9101 -> FB200
FB9111 -> FB201
FB9112 -> FB202
FB9121 -> FB203
FB9192 -> FB240
FB9193 -> FB241
FB9194 -> FB242
New blocks: FC226 (B-161 "BgGlobalData".DW4), FC227 (B-388 "BgSimpleCallee"(...)); doubts FC250-FC295 (one per construct, see titles), FB240-242, DB220, DB221.
Dropped: FC9085 (struct/array assignment is in FC204), FC9082..FC9095 reshaped into the one-construct blocks, OB35, FB9192/FB9193/FB9194/DB9291/DB9292 moved into doubts.
Files: 01 types+DB200/201 | 02 FC200,201,FB200 | 03 FC202-204 | 04 FC205-207 | 05 FC211-218, FB201, DB202-204, FB202 | 06 FC208-210 | 07 FC219 | 08 FC220-223, FB203 | 09 FC226-227 | 10 FC224-225 | 99 doubts.
Compile order: FC208-210 (06) call FC211 (05), so 05 sorts before 06 although numbers differ.

## Operands (moved)
I0.0.. -> IB40-IB47 (I40.0, IB41, IW42, ID44), Q likewise (Q40.0, QB41, QW42, QD44); M0.. -> M300.., MW310/312/314/320/330/332, MD304/MD320, MB301; MW[360..] indirect (FC203 k:=360); T50-T59, T69 (doubt), C30-C35.
PIW/PQW: the range table gives me none. FC202 uses PIB/PIW/PID320 and PQB292/PQW294/PQD296 (outside plant's PIW256-318, PQW256-290); FC203 reads PIW[320..334]. They need I/O in the hardware config, or the OB part must not call FC202/FC203 in PLCSIM (OB122 otherwise).
FC203 takes MB[i], M[i,j], IB[i], QD[i], PQB[i] with caller-chosen i: the caller must pass values inside my ranges.

## OB35 called (for the OB part)
FC9041(inI:=1,outI:=y,ioI:=z) = FC211; x := FC9042(inA:=y,inB:=z) = FC212; FB9111.DB9211(in1:=x,io:=z) = FB201.DB202.
Top-level FBs with no instance DB here (the 90_ part may make DBs): FB200, FB202, FB203 (FB204.. none), FB240-242 doubts. DB202/203/204 (FB201, FB201, SFB4) and DB220 (FB240) exist.

## Fixes made to the examples (against manual / catalog)
- S5 timers return S5TIME (not BOOL) and counters return WORD (manual 12.2, 12.1.8); Q/BI/CV are named parameters; BCD/CV_BCD are no SCL parameters; PV is WORD; TV S5T#.
- EQ_STRNG... take S1,S2 (not IN1,IN2); date functions (EQ_DT, D_TOD_DT, DT_DATE/DAY/TOD, AD_DT_TM, SB_*) and TIM_S5TI/S5TI_TIM named calls removed: names/parameters not in the manual (the manual lists them as implicit calls of operators); TIME_TO_S5TIME/S5TIME_TO_TIME in doubts.
- Conversions not in manual table nor census removed (INT_TO_BOOL, REAL_TO_WORD, INT_TO_TIME, TIME_TO_INT, CHAR_TO_WORD, BOOL_TO_CHAR, INT_TO_DATE, DATE_TO_INT, INT_TO_TOD, DINT_TO_BYTE/CHAR/BOOL, DWORD_TO_TIME, WORD_TO_TIME/DATE/CHAR/REAL, BYTE_TO_DINT/REAL, BOOL_TO_INT/DINT, REAL_TO_BOOL/BYTE/CHAR/TIME, CHAR_TO_DINT/DWORD/BOOL/REAL); STRING_TO_CHAR, CHAR_TO_STRING, DWORD_TO_BOOL/BYTE added to FC222.
- SHR/SHL on INT is not in the manual table (IN is BOOL/BYTE/WORD/DWORD): moved to a doubt.
- FC has no static VAR: FC200/FC201 vI, vW, vHalves moved to VAR_TEMP.
- ti := DB.sub.hi (WORD to INT) fixed; DB200.bytes enlarged to 32 bytes for SFC20 with words; partial 2-dim array, string literal longer than the variable, TIME*INT, EN := ENO, EN := TRUE, WORD_TO_BLOCK_DB(w).DW[i] write: doubts.
- BLOCK_FC/BLOCK_FB parameters out of FC200/FC217 (doubt FC), FC219 passes T59/C34 and a DT variable instead of a literal.
- FC204 VAR_TEMP shrunk (< 200 bytes: about 180); labels/identifiers renamed to avoid reserved or address-like names (inT, m2, m3, i1, c1v, db2, dt, stop).

## Not covered (no valid V5 form or unsure): B-120 PROGRAM, B-660 NIL, B-500 (not V5), B-570 INT_TO_BCD_WORD, B-462 (fixed form now in FC220), B-476 (S_CU with outputs omitted: S_CD statement in FC224 covers), B-379, B-580, B-663.

## Doubts (60_99): each block's title says what; all were never compiled. Unsure of: header/attribute positions (CODE_VERSION1, READ_ONLY), $> $< in strings, INT#/BOOL#/TIME# prefixes, 1_000.5, T#1H30M, nested comments, #var, Scl_SetMaximumStringLength, TIME/TOD/DT arithmetic, STRING and DT compare operators, BOOL=1, FB in STRUCT/array, BLOCK_SDB/BLOCK_FC/BLOCK_FB, BCD/DBCD/DT_TO_* conversions, symbol call without quotes. Unsure but kept in normal files: POINTER/ANY/BLOCK_DB/TIMER/COUNTER as FB inputs (FB200), AT views on STRING/params (FC201), GOTO out of FOR (FC210), FC216 literal 'text' for STRING param, IF ENO after calls, MAX/MIN/SEL/LIMIT parameter names (IN1/IN2, G/IN0/IN1, MN/IN/MX), EQ_STRNG family, **, S_CUD.

## Checks
scl_lint.py 60_*.scl: exit 0, no output. Gate parser: all FC/FB parse except three in 60_99 (the parser does not know '$>' strings (FC261), nested comments (FC270), CODE_VERSION1 (FB242)). collect.py: no NAME lines for 60_ files after renames (remaining PROBLEM line is the dev part's doubts.scl).

## Rejected by STEP 7 SCL V5.x (VM runs mega8–mega10), removed from the project

Kept in ../rejected/berger.txt.

| block | construct | error |
|---|---|---|
| FC261 | string broken across lines with `$>` … `$<` | Illegal character |
| FC262 | CHAR as a CONCAT argument | (no line) |
| FC271 | `#oI` prefix of a local variable | (no line) |
| FC277 | call statement dropping an FC's INT return value | (no line) |
| FC278 | FC with two parameters called positionally | (no line) |
| FC287 | SHR on INT | (no line) |
| FC289 | literal longer than its STRING[4] variable | (no line) |
| FB242 | CODE_VERSION1 block attribute | (no line); its DB323 went too |

Changed to compile: an FC's STRING/DT input compared with `=` (IEC EQ_STRNG/EQ_DT) through TEMP copies (FC257, FC258);
DT ± TIME into a VAR_OUTPUT failed, so FC254/FC255 call AD_DT_TM/SB_DT_TM by name and FC296 (60_98_dtop.scl) keeps the operator
form into temps; STRING function results reach VAR_OUTPUT only through a temp (FC223, FC225); S5 timer functions only as values
(FC224); an empty THEN/FOR body needs `;` (60_06); `T#-5S` became `T#0MS - T#5S` (60_04); a DB takes VERSION unquoted (DB200);
`WORD_TO_BLOCK_DB(i)` is no BLOCK_DB actual parameter (FC280 passes DB200).
