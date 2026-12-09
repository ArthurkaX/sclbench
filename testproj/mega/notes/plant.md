# plant part: types and plant blocks

Files: 10_01..10_08 UDTs (awl: 01,03,05,07; scl: 02,04,06,08), 10_10 (scl) / 10_11 (awl) / 10_12 (scl) global DBs,
50_01..50_09 plant blocks, doubts.scl, symbols.tsv.

## Types
UDT1-22, nested up to 5 levels (DB1.stations[i].drv[j].sts.cur.lim.lo: UDT17 > UDT16 > UDT5 > UDT4 > UDT2 > UDT1).
Global DBs: DB1 (UDT17 direct, scl), DB16 and DB6 (UDT direct, awl), DB2/4/5/7/10-13/17 (scl), DB3/8/9/14/15 (awl with BEGIN values),
DB60 (UDT22 direct), DB61-63. Lower bounds 0, 1, -2 (DB5.rec[-2..5], DB13.dint2[-1..1,0..2]). DB10 initial values (scalars, lists, n(x)),
DB11 STRING/CHAR, DB12 DATE_AND_TIME/TIME/S5TIME/DATE/TOD, DB13 2D BOOL/REAL/DINT.

## Plant blocks (construct -> block)
- conversions (about 45 distinct): FC146, FC147, FC148, FC149 (writes DB61/DB10), FC172/FC173 use
- AT views: WORD as BOOL[16] in VAR_IN_OUT FC143, in VAR FB101; DWORD as BYTE[4] in VAR_INPUT FC144, VAR_OUTPUT FC145; ANY as STRUCT in VAR_TEMP FC157
- deep paths, symbol DB "LineData", expression indexes, variable indexes, 2D: FC150 read, FC151 write, FC152 whole struct/UDT/array copy, FC153 nested FOR (3 deep, BY -1/-2, variable bound, EXIT)
- absolute I/Q/M/MB/MW/MD/IB/IW/ID/QB/QW/QD/PIW/PQW: FC154; DBn.DBX/DBB/DBW/DBD, DX/DB/DW/DD: FC155; WORD_TO_BLOCK_DB(...).DW/DX/DD, BLOCK_DB param, BLOCK_DB_TO_WORD: FC156
- SFC20, SFC21 with ANY: FC157, FB106; SFC1, SFC24, SFC13: FC158; SFC58, SFC52, SFC6: FC159 (SFC46/SFC0 guarded: doubts FC198)
- CASE 11 branches: FC160; CASE 24 labels (CONST names, lists, ranges, ELSE): FC161; CASE with ELSE in FB103
- IF/ELSIF chains 6 and 5 without/with ELSE: FC162; nesting 8 deep (FOR, IF, FOR, CASE, IF, WHILE, IF, REPEAT): FC163
- GOTO user label (LABEL): FC164; RETURN: FC165, FC167, FC168, FC172; operator mix: FC166
- queue, messages with STRING, statistics, mailbox, checksum: FC167-FC172; calls by number, unquoted symbol, "symbol", assign := FC: FC173, FB103
- multi-instances: FB102 holds FB100 and FB101 instances, SFB0 CTU, FB100/FB107 SFB4 TON, FB105 SFB3 TP; FB108 holds seven FBs
- S5 timer S_ODT (T30) and counter S_CU (C20): FB109
- Option lines: 50_01 default n/y/n/n; 50_02 MonitorArrayLimits y; 50_03, 50_05, 50_08 none; 50_04 SetOKFlag y; 50_06 default; 50_07 Optimize n; 50_09 debug y + SetOK y.

Top-level FBs needing instance DBs and OB calls (integration): FB108 LineMgr, FB109 DiagMgr. All other FBs are used as multi-instances only.
Absolute operands used: see symbols.tsv (M100.0-2, M101.2, MB102/112/199, MW104, MD108, I0.0-7, I1.0/1.5, Q0.0-3, IB0, IW2, ID4, QB1/2, QW2, QD4, PIW256/258/260, PQW256/258/260/262).

## Left out
FB instance called through a path (instance in a STRUCT), arrays of FB, 2D ARRAY OF STRUCT, KNOW_HOW_PROTECT, SFC6 struct names beyond manual: doubts or omitted.
Not used: DT_TO_*, spec BCD names (INT_TO_BCD...): oracle shows INT_TO_BCD_WORD, WORD_BCD_TO_INT etc.; main file uses those.

## Doubts (doubts.scl, one construct per block)
DB39 (ARRAY OF STRING, BOOL/CHAR init lists, 2D ARRAY OF STRUCT), FC191 positional call FC190(5), FC192 BCD_TO_INT/INT_TO_BCD/DBCD_TO_DINT/DINT_TO_DBCD,
FC193 DT_TO_DATE/DT_TO_TOD/DT_TO_STRING, FC194 AT view in VAR_INPUT of an ANY, FC195 AT in VAR_IN_OUT UDT, FC196 UDT in VAR_TEMP seen as BYTE array,
FC197 CONCAT/LEFT/FIND/MID, FC198 SFC0/SFC46 guarded, FB148 FB instances in a STRUCT/array, FB149 attributes and TITLE/VERSION.
Unverified in main files: whole-UDT assignment (FC152), STRUCT actuals of SFC6 (member names from sfc_ref_2010), SFC52/SFC24 parameters from sfc_ref_2010,
expressions as FB input actuals (FB102), awl DBs "UDT n" direct form, UDT with nested STRUCT inside STRUCT in awl, SFB3/SFB4/SFB0 multi-instance output reads (.Q, .CV).

## Checks
scl_lint over all 21 files: exit 0, no problems. Gate parser: all 50_*.scl and doubts.scl parse without error (after the DBW spacing fix).
collect.py names_check on plant/: clean after renaming a0 to argA.
