# dev part notes

Files 40_01..40_11 (+ doubts.scl, symbols.tsv). Blocks: UDT50-52,54-58 (8), DB50-52 global, DB150-169 instance DBs (20),
FB50-FB79 (30, all numbers used up to FB79), FC100-FC110 (11; FC108 ramp, FC109 time diff, FC110 flags).

Construct -> block
- Motor/Valve/StartLimit/DutyGroup/Dose: FB50-54 (FB53 holds 3 x FB50 as multi-instances; FB54 CASE with CONST names and a list label + ELSE; FB52 FOR over array, MOD).
- Pid FB55 (VAR_IN_OUT UDT52, call of FC100 with VAR_OUTPUTs, RETURN, LIMIT); FC108 ABS/MIN/SEL(G:=).
- OnOff FB56 (two SFB4), PulseWidth FB57, SplitRange FC101, StepDrive FB58 (SFB3 + SFB4).
- StepState FB59 (CASE: CONST names, list, range of CONST, ELSE), Drum FB60 (VAR_IN_OUT UDT58 with array of UDT57), MachineState FB61 (CASE of 11+ branches, ranges).
- Analog FB62-65 and MidSelect FC102; absolute M operands MW210, M212.0, MB214, M214.x.
- Profile FB66 (deep paths prof.steps[prof.cur_step].x), EyeFilter FB67 (SFB4+SFB5), Blockage FB68 (FB67 + SFB4), Heartbeat FB69, SeqCheck FC103 (BOOL).
- Events FC104-106 (array of UDT50 in UDT54, FOR with negative BY).
- Timers: FB70 SFB4/SFB3/SFB5; FB71 S_ODT, S_ODTS, S_OFFDT, S_PULSE, S_PEXT with T10..T14 (TV as S5T# and T# literals); FC107 TIMER and COUNTER parameters; FB72 S_CU/S_CD/S_CUD with C10, C11, C13, SFB0/1/2 instances, FC107 called with T15, C12.
- Time: FC109, FB73 (TIME_TO_DINT, DINT_TO_TIME, INT_TO_DINT).
- Nesting 3 deep: FB76 > FB75 > FB74 > SFB4.
- FB77: FOR (BY -3), EXIT, CONTINUE, REPEAT, WHILE, GOTO to LABEL skip_rest. FB78: ABS SQRT EXP LN LIMIT MIN MAX SEL SQR EXPD SIN COS ROUND TRUNC.
- FC110/FB79: M200.. flags, call without arguments (FC110(), instance call with arguments only).
- DB150-169: instance DBs "DATA_BLOCK DBn FBm BEGIN END_DATA_BLOCK" after the FBs (file 40_11). Global DB50-52 with nested STRUCT and UDT members.
- Option lines: 02 none-y... file 01 none, 02 standard, 03 debug y, 04 none, 05 bounds y, 06 SetOK y, 07 opt n, 08 standard, 09 standard, 10 all y, 11 none.

Left out: Pid tuner (long, 64-bit REAL math), PidSchedule/Auto, SendOnChange, Tariff*, DistDebounce, Frame wrap/unwrap, HeartbeatSend (not asked). No 64-bit, no unsigned, ENUM as CONST.

Doubts (doubts.scl, one per block, FB90-FB92, DB59): ARRAY OF SFB4 instances; TIME_TCK() call (SFC64, name and return type); S5TIME_TO_TIME / TIME_TO_S5TIME; DATA_BLOCK from a UDT.
Doubts left in the main files (no oracle evidence): TIMER/COUNTER parameter types and passing them on to S_ODT/S_CU; S_CU/S_CD/S_CUD/S_PULSE/S_PEXT/SFB1/SFB2/SFB3/SFB5 calls (only S_ODT, S_ODTS, S_OFFDT, SFB0, SFB4 compiled before); S5T# literals; SHL on WORD; header attributes (TITLE/VERSION/AUTHOR/NAME/FAMILY) in FB50; ARRAY as FB VAR_INPUT (FB77); MB214 := 0 literal to BYTE; an FB with VAR_IN_OUT UDT (FB55) as instance DB153 (fine for STEP 7).
No S7_m_c attributes used.

Lint: scl_lint.py 40_*.scl clean (no output). Gate parser: every FC/FB of every file parsed ok (41 blocks listed). All ASCII, lines < 200.

Rename round: reserved or address-like names renamed (dt -> cycle_s, limit -> lim, log -> evlog, left/right -> t_left/t_right, mid -> mid_val, any -> any_flag, m1..m3 -> meas1..meas3) in all files including doubts.scl; symbols.tsv uses TABs throughout. collect.py reports no dev line; scl_lint clean; gate parser: no non-ok block.
