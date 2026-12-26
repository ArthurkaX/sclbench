//! TIME sums and differences, computed operands, helper calls and the
//! copies Scl_SetOKFlag and Scl_CreateDebugInfo leave (FC/FB 31001-31187).

use crate::tests::Case;

pub(in crate::tests) const DURATION_ARITH_TIME: &[Case] = &[
    Case {
        number: 31178,
        code: "68 1d 68 2c 41 61 00 22 7e 63 00 14 be 5b 00 b0 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 68 1c 00 61 00 22 68 2c be 5b 00 80 70 02 7e 67 00 24 70 02 68 2e 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 68 1c 00 61 00 22 68 2c 7e 63 00 24 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 be 5f 00 b0 68 1c 00 61 00 22 68 2c 68 2c 65 00",
        ssb: "01 00 00 48 00 00 00 05 01 08 01 04 01 06 01 01 01 05 01 07 01 01 02 07 02 08 02 01 02 05 02 01 04 04 04 06 04 01 04 05 04 10 04 01 01 00 04 00 05 04 01 05 05 05 08 05 04 05 06 05 01 05 05 05 05 05 07 05 05 05 11 05 03 04 05 01 05 08 05 00",
        declarations: r#"
VAR_INPUT
  inin1 : INT ;	
  inre2 : REAL ;	
  inwo3 : WORD ;	
  indw4 : DWORD ;	
  inbo5 : BOOL ;	
  inin6 : INT ;	
  indi24 : DINT ;	
END_VAR
VAR_OUTPUT
  outbo7 : BOOL ;	
  outdi8 : DINT ;	
  outre9 : REAL ;	
  outbo10 : BOOL ;	
  outin11 : INT ;	
END_VAR
VAR
  statbo19 : BOOL ;	
  statwo20 : WORD ;	
  statdw21 : DWORD ;	
  statbo22 : BOOL ;	
  statin23 : INT ;	
  zarr : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
VAR_TEMP
  tmpbo12 : BOOL ;	
  tmpin13 : INT ;	
  tmpre14 : REAL ;	
  tmpwo15 : WORD ;	
  tmpdw16 : DWORD ;	
  tmpbo17 : BOOL ;	
  tmpin18 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  rec : STRUCT 	
   mword : WORD ;	
   mbool : BOOL ;	
   mreal : REAL ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB31178
VAR_INPUT
  inin1 : INT;
  inre2 : REAL;
  inwo3 : WORD;
  indw4 : DWORD;
  inbo5 : BOOL;
  inin6 : INT;
  indi24 : DINT;
END_VAR
VAR_OUTPUT
  outbo7 : BOOL;
  outdi8 : DINT;
  outre9 : REAL;
  outbo10 : BOOL;
  outin11 : INT;
END_VAR
VAR
  statbo19 : BOOL;
  statwo20 : WORD;
  statdw21 : DWORD;
  statbo22 : BOOL;
  statin23 : INT;
  zarr : ARRAY[1..4] OF INT;
END_VAR
VAR_TEMP
  tmpbo12 : BOOL;
  tmpin13 : INT;
  tmpre14 : REAL;
  tmpwo15 : WORD;
  tmpdw16 : DWORD;
  tmpbo17 : BOOL;
  tmpin18 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  rec : STRUCT
    mword : WORD;
    mbool : BOOL;
    mreal : REAL;
  END_STRUCT;
END_VAR
BEGIN
  outdi8 := TIME_TO_DINT(DINT_TO_TIME(tmpdires - outdi8) + DINT_TO_TIME(indi24 * indi24));
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 31018,
        code: "68 1d 68 2c 41 61 00 14 be 5b 01 70 be 5b 01 10 68 5f 60 0d 7e 67 00 0e 68 2c 65 00",
        ssb: "01 00 00 53 00 00 00 05 01 08 01 06 01 02 01 0b 01 01 01 05 01 07 01 04 01 03 01 01 02 07 02 08 02 04 02 02 02 03 02 05 02 01 04 07 04 04 04 02 04 03 04 15 22 4e 11 04 03 05 01 05 02 05 04 10 04 01 01 00 04 00 05 04 01 05 08 05 04 05 03 05 01 05 05 05 05 05 07 05 05 05",
        declarations: r#"
VAR_INPUT
  inin1 : INT ;	
  inre2 : REAL ;	
  indw3 : DWORD ;	
  inby4 : BYTE ;	
  inti5 : TIME ;	
  inbo6 : BOOL ;	
  inin7 : INT ;	
  indi26 : DINT ;	
  inwo27 : WORD ;	
  inch28 : CHAR ;	
END_VAR
VAR_OUTPUT
  outbo8 : BOOL ;	
  outdi9 : DINT ;	
  outre10 : REAL ;	
  outwo11 : WORD ;	
  outby12 : BYTE ;	
  outch13 : CHAR ;	
  outin14 : INT ;	
END_VAR
VAR
  statbo21 : BOOL ;	
  statdi22 : DINT ;	
  statwo23 : WORD ;	
  statby24 : BYTE ;	
  statch25 : CHAR ;	
  inst : FB 20002;	
  zarr : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
VAR_TEMP
  tmpbo15 : BOOL ;	
  tmpre16 : REAL ;	
  tmpwo17 : WORD ;	
  tmpch18 : CHAR ;	
  tmpbo19 : BOOL ;	
  tmpin20 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB31018
VAR_INPUT
  inin1 : INT;
  inre2 : REAL;
  indw3 : DWORD;
  inby4 : BYTE;
  inti5 : TIME;
  inbo6 : BOOL;
  inin7 : INT;
  indi26 : DINT;
  inwo27 : WORD;
  inch28 : CHAR;
END_VAR
VAR_OUTPUT
  outbo8 : BOOL;
  outdi9 : DINT;
  outre10 : REAL;
  outwo11 : WORD;
  outby12 : BYTE;
  outch13 : CHAR;
  outin14 : INT;
END_VAR
VAR
  statbo21 : BOOL;
  statdi22 : DINT;
  statwo23 : WORD;
  statby24 : BYTE;
  statch25 : CHAR;
  inst : FB20002;
  zarr : ARRAY[1..4] OF INT;
END_VAR
VAR_TEMP
  tmpbo15 : BOOL;
  tmpre16 : REAL;
  tmpwo17 : WORD;
  tmpch18 : CHAR;
  tmpbo19 : BOOL;
  tmpin20 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  tmpdires := TIME_TO_DINT(DINT_TO_TIME(statdi22) + DINT_TO_TIME(TRUNC(outre10)));
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `tmpdi12 := TIME_TO_DINT(DINT_TO_TIME(tmpdires) + DINT_TO_TIME(tmpdi12 * DINT#70000));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 31162,
        code: "68 1d 68 2c 41 61 00 14 7e 63 00 0e 7e 63 00 02 70 02 7e 67 00 16 70 02 38 03 00 01 11 70 60 0a 7e 63 00 16 60 0d 7e 67 00 02 68 2c 65 00",
        ssb: "01 00 00 30 00 00 00 05 01 01 01 05 01 07 01 08 01 04 01 06 01 02 01 03 01 01 02 05 02 08 02 04 02 06 02 02 02 01 02 01 05 07 05 08 05 03 05 01 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inin1 : INT ;	
  inbo2 : BOOL ;	
  inin3 : INT ;	
  indi16 : DINT ;	
  inre17 : REAL ;	
  inwo18 : WORD ;	
  indw19 : DWORD ;	
  inby20 : BYTE ;	
  inch21 : CHAR ;	
END_VAR
VAR_OUTPUT
  outbo4 : BOOL ;	
  outin5 : INT ;	
  outre6 : REAL ;	
  outwo7 : WORD ;	
  outdw8 : DWORD ;	
  outby9 : BYTE ;	
  outbo10 : BOOL ;	
END_VAR
VAR_TEMP
  tmpbo11 : BOOL ;	
  tmpdi12 : DINT ;	
  tmpre13 : REAL ;	
  tmpch14 : CHAR ;	
  tmpbo15 : BOOL ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC31162 : VOID
VAR_INPUT
  inin1 : INT;
  inbo2 : BOOL;
  inin3 : INT;
  indi16 : DINT;
  inre17 : REAL;
  inwo18 : WORD;
  indw19 : DWORD;
  inby20 : BYTE;
  inch21 : CHAR;
END_VAR
VAR_OUTPUT
  outbo4 : BOOL;
  outin5 : INT;
  outre6 : REAL;
  outwo7 : WORD;
  outdw8 : DWORD;
  outby9 : BYTE;
  outbo10 : BOOL;
END_VAR
VAR_TEMP
  tmpbo11 : BOOL;
  tmpdi12 : DINT;
  tmpre13 : REAL;
  tmpch14 : CHAR;
  tmpbo15 : BOOL;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  tmpdi12 := TIME_TO_DINT(DINT_TO_TIME(tmpdires) + DINT_TO_TIME(tmpdi12 * 70000));
END_FUNCTION
"#,
    },
    Case {
        number: 31197,
        code: "68 1d 68 2c 41 61 00 2c 7e 63 00 28 7e 63 00 00 70 02 7e 67 00 2e 70 02 7e 63 00 14 60 0d 7e 63 00 2e 60 0d 7e 67 00 0e 68 2c 65 00",
        ssb: "01 00 00 50 00 00 00 05 01 08 01 04 01 06 01 0b 01 01 01 05 01 07 01 01 02 05 02 06 02 0b 02 01 02 05 04 07 04 06 04 01 04 15 22 4e 11 04 03 05 01 05 02 05 04 07 05 08 05 04 05 06 05 0b 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05 11 05 03 06 05 04 05 07 05 00",
        declarations: r#"
VAR_INPUT
  inin1 : INT ;	
  inre2 : REAL ;	
  inwo3 : WORD ;	
  indw4 : DWORD ;	
  inti5 : TIME ;	
  inbo6 : BOOL ;	
  inin7 : INT ;	
  indi22 : DINT ;	
END_VAR
VAR_OUTPUT
  outbo8 : BOOL ;	
  outin9 : INT ;	
  outdw10 : DWORD ;	
  outti11 : TIME ;	
  outbo12 : BOOL ;	
END_VAR
VAR
  statin18 : INT ;	
  statdi19 : DINT ;	
  statdw20 : DWORD ;	
  statbo21 : BOOL ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpdi13 : DINT ;	
  tmpre14 : REAL ;	
  tmpwo15 : WORD ;	
  tmpdw16 : DWORD ;	
  tmpti17 : TIME ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
  rec : STRUCT 	
   mdword : DWORD ;	
   mword : WORD ;	
   mdint : DINT ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB31197
VAR_INPUT
  inin1 : INT;
  inre2 : REAL;
  inwo3 : WORD;
  indw4 : DWORD;
  inti5 : TIME;
  inbo6 : BOOL;
  inin7 : INT;
  indi22 : DINT;
END_VAR
VAR_OUTPUT
  outbo8 : BOOL;
  outin9 : INT;
  outdw10 : DWORD;
  outti11 : TIME;
  outbo12 : BOOL;
END_VAR
VAR
  statin18 : INT;
  statdi19 : DINT;
  statdw20 : DWORD;
  statbo21 : BOOL;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpdi13 : DINT;
  tmpre14 : REAL;
  tmpwo15 : WORD;
  tmpdw16 : DWORD;
  tmpti17 : TIME;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  arrv : ARRAY[1..4] OF INT;
  rec : STRUCT
    mdword : DWORD;
    mword : WORD;
    mdint : DINT;
  END_STRUCT;
END_VAR
BEGIN
  tmpti17 := DINT_TO_TIME(rec.mdint) + DINT_TO_TIME(tmpdi13 + tmpdires);
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 31071,
        code: "68 1d 68 2c 41 61 00 1a 7e 63 00 10 68 2c fb c3 00 04 68 5f 70 02 7e 67 00 1c 70 02 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1a 68 1c 00 61 00 1a 68 2c 68 2c 7e 63 00 1c 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1a 7e 67 00 10 68 1c 00 61 00 1a 68 2c 68 2c 65 00",
        ssb: "01 00 00 37 00 00 00 01 01 08 01 03 01 05 01 07 01 04 01 06 01 02 01 05 02 08 02 04 02 06 02 02 02 05 02 01 05 05 05 07 05 06 05 02 05 01 05 05 05 07 05 05 05 11 05 03 01 05 03 05 05 05",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inre2 : REAL ;	
  inch3 : CHAR ;	
  inin4 : INT ;	
  indi17 : DINT ;	
  inwo18 : WORD ;	
  indw19 : DWORD ;	
  inby20 : BYTE ;	
END_VAR
VAR_OUTPUT
  outin5 : INT ;	
  outre6 : REAL ;	
  outwo7 : WORD ;	
  outdw8 : DWORD ;	
  outby9 : BYTE ;	
  outin10 : INT ;	
END_VAR
VAR_TEMP
  tmpbo11 : BOOL ;	
  tmpin12 : INT ;	
  tmpdi13 : DINT ;	
  tmpdw14 : DWORD ;	
  tmpby15 : BYTE ;	
  tmpbo16 : BOOL ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  rec : STRUCT 	
   mbool : BOOL ;	
   mchar : CHAR ;	
   mint : INT ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC31071 : VOID
VAR_INPUT
  inbo1 : BOOL;
  inre2 : REAL;
  inch3 : CHAR;
  inin4 : INT;
  indi17 : DINT;
  inwo18 : WORD;
  indw19 : DWORD;
  inby20 : BYTE;
END_VAR
VAR_OUTPUT
  outin5 : INT;
  outre6 : REAL;
  outwo7 : WORD;
  outdw8 : DWORD;
  outby9 : BYTE;
  outin10 : INT;
END_VAR
VAR_TEMP
  tmpbo11 : BOOL;
  tmpin12 : INT;
  tmpdi13 : DINT;
  tmpdw14 : DWORD;
  tmpby15 : BYTE;
  tmpbo16 : BOOL;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  rec : STRUCT
    mbool : BOOL;
    mchar : CHAR;
    mint : INT;
  END_STRUCT;
END_VAR
BEGIN
  tmpdires := TIME_TO_DINT(DINT_TO_TIME(tmpdires) + DINT_TO_TIME(TRUNC(inre2)));
END_FUNCTION
"#,
    },
    Case {
        number: 31007,
        code: "68 1d 68 2c 41 61 00 18 7e 63 00 12 7e 62 00 08 68 1e 7e 67 00 1a 70 02 7e 67 00 1e 70 02 fb 70 4e 24 70 0b 00 06 87 00 00 d0 87 00 01 10 7e 63 00 22 7e 63 00 1e 70 02 60 09 fb c7 00 16 00 61 00 18 68 2c 65 00",
        ssb: "01 00 00 2d 00 00 00 05 01 08 01 04 01 0b 01 01 01 07 01 06 01 01 02 07 02 04 02 0b 02 01 02 07 05 01 05 05 05 05 05 07 05 05 05 11 05 03 04 05 07 05 01 05",
        declarations: r#"
VAR_INPUT
  inin1 : INT ;	
  inre2 : REAL ;	
  inwo3 : WORD ;	
  inti4 : TIME ;	
  inbo13 : BOOL ;	
  indi14 : DINT ;	
  indw15 : DWORD ;	
END_VAR
VAR_OUTPUT
  outbo5 : BOOL ;	
  outdi6 : DINT ;	
  outwo7 : WORD ;	
  outti8 : TIME ;	
  outbo9 : BOOL ;	
END_VAR
VAR_TEMP
  tmpdi10 : DINT ;	
  tmpbo11 : BOOL ;	
  tmpin12 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  rec : STRUCT 	
   mword : WORD ;	
   mdint : DINT ;	
   mbool : BOOL ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"FUNCTION FC31007 : VOID
VAR_INPUT
  inin1 : INT;
  inre2 : REAL;
  inwo3 : WORD;
  inti4 : TIME;
  inbo13 : BOOL;
  indi14 : DINT;
  indw15 : DWORD;
END_VAR
VAR_OUTPUT
  outbo5 : BOOL;
  outdi6 : DINT;
  outwo7 : WORD;
  outti8 : TIME;
  outbo9 : BOOL;
END_VAR
VAR_TEMP
  tmpdi10 : DINT;
  tmpbo11 : BOOL;
  tmpin12 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  rec : STRUCT
    mword : WORD;
    mdint : DINT;
    mbool : BOOL;
  END_STRUCT;
END_VAR
BEGIN
  outti8 := DINT_TO_TIME(rec.mdint) - DINT_TO_TIME(FC20004(a := INT_TO_DINT(kidx)));
END_FUNCTION
"#,
    },
    Case {
        number: 31004,
        code: "68 1d 68 2c 41 61 00 10 be 5b 00 10 be 5b 00 f0 60 0e be 5b 01 a0 7e 67 00 12 fe 6f 00 16 70 02 7e 67 00 1a 70 02 fb 70 4e 24 70 0b 00 06 87 00 00 90 87 00 00 f0 fe 6b 00 16 7e 63 00 1e 7e 63 00 1a 60 0d be 5f 01 f0 00 61 00 10 68 2c 65 00",
        ssb: "01 00 00 3a 00 00 00 01 01 07 01 08 01 04 01 02 01 0b 01 05 01 06 01 03 01 01 02 05 02 07 02 04 02 06 02 0b 02 01 02 05 02 01 04 05 04 07 04 08 04 04 04 0b 04 06 05 02 05 05 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  indi2 : DINT ;	
  inre3 : REAL ;	
  inwo4 : WORD ;	
  inby5 : BYTE ;	
  inti6 : TIME ;	
  inin24 : INT ;	
  indw25 : DWORD ;	
  inch26 : CHAR ;	
END_VAR
VAR_OUTPUT
  outbo7 : BOOL ;	
  outin8 : INT ;	
  outdi9 : DINT ;	
  outwo10 : WORD ;	
  outdw11 : DWORD ;	
  outti12 : TIME ;	
  outbo13 : BOOL ;	
  outin14 : INT ;	
END_VAR
VAR
  statbo18 : BOOL ;	
  statin19 : INT ;	
  statdi20 : DINT ;	
  statre21 : REAL ;	
  statwo22 : WORD ;	
  statti23 : TIME ;	
END_VAR
VAR_TEMP
  tmpdw15 : DWORD ;	
  tmpby16 : BYTE ;	
  tmpin17 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB31004
VAR_INPUT
  inbo1 : BOOL;
  indi2 : DINT;
  inre3 : REAL;
  inwo4 : WORD;
  inby5 : BYTE;
  inti6 : TIME;
  inin24 : INT;
  indw25 : DWORD;
  inch26 : CHAR;
END_VAR
VAR_OUTPUT
  outbo7 : BOOL;
  outin8 : INT;
  outdi9 : DINT;
  outwo10 : WORD;
  outdw11 : DWORD;
  outti12 : TIME;
  outbo13 : BOOL;
  outin14 : INT;
END_VAR
VAR
  statbo18 : BOOL;
  statin19 : INT;
  statdi20 : DINT;
  statre21 : REAL;
  statwo22 : WORD;
  statti23 : TIME;
END_VAR
VAR_TEMP
  tmpdw15 : DWORD;
  tmpby16 : BYTE;
  tmpin17 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  statti23 := DINT_TO_TIME(indi2 / outdi9) + DINT_TO_TIME(FC20004(a := statdi20));
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `outti9 := DINT_TO_TIME(indi2 MOD tmpdi13) + DINT_TO_TIME(FC20004(a := DINT#3 - tmpdi13));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 31012,
        code: "68 1d 68 2c 41 61 00 16 fb c3 00 04 7e 63 00 04 60 01 38 03 00 00 00 03 70 02 7e 67 00 18 70 02 7e 63 00 04 60 09 7e 67 00 1c fb 70 4e 24 70 0b 00 06 87 00 00 e0 87 00 01 00 7e 63 00 20 7e 63 00 18 60 0d fb c7 00 1a 00 61 00 16 68 2c 65 00",
        ssb: "01 00 00 2c 00 00 00 05 01 07 01 08 01 05 01 01 01 04 01 06 01 0b 01 01 02 05 02 04 02 06 02 0b 02 01 02 01 05 05 05 07 05 04 05 06 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inin1 : INT ;	
  indi2 : DINT ;	
  inre3 : REAL ;	
  inin4 : INT ;	
  inbo16 : BOOL ;	
  inwo17 : WORD ;	
  indw18 : DWORD ;	
  inti19 : TIME ;	
END_VAR
VAR_OUTPUT
  outbo5 : BOOL ;	
  outin6 : INT ;	
  outwo7 : WORD ;	
  outdw8 : DWORD ;	
  outti9 : TIME ;	
  outbo10 : BOOL ;	
END_VAR
VAR_TEMP
  tmpbo11 : BOOL ;	
  tmpin12 : INT ;	
  tmpdi13 : DINT ;	
  tmpwo14 : WORD ;	
  tmpdw15 : DWORD ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC31012 : VOID
VAR_INPUT
  inin1 : INT;
  indi2 : DINT;
  inre3 : REAL;
  inin4 : INT;
  inbo16 : BOOL;
  inwo17 : WORD;
  indw18 : DWORD;
  inti19 : TIME;
END_VAR
VAR_OUTPUT
  outbo5 : BOOL;
  outin6 : INT;
  outwo7 : WORD;
  outdw8 : DWORD;
  outti9 : TIME;
  outbo10 : BOOL;
END_VAR
VAR_TEMP
  tmpbo11 : BOOL;
  tmpin12 : INT;
  tmpdi13 : DINT;
  tmpwo14 : WORD;
  tmpdw15 : DWORD;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  outti9 := DINT_TO_TIME(indi2 MOD tmpdi13) + DINT_TO_TIME(FC20004(a := 3 - tmpdi13));
END_FUNCTION
"#,
    },
    // The source writes `tmpdi10 := TIME_TO_DINT(DINT_TO_TIME(statdi14 * DINT#3) - DINT_TO_TIME(FC20004(a := tmpdires)));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 31017,
        code: "68 1d 68 2c 41 61 00 1e be 5b 00 f0 38 03 00 00 00 03 60 0a 7e 63 00 0c fe 6f 00 20 70 02 7e 67 00 24 70 02 fb 70 4e 24 70 0b 00 06 87 00 00 60 87 00 01 40 fe 6b 00 20 7e 63 00 28 7e 63 00 24 70 02 60 09 7e 67 00 00 00 61 00 1e 68 2c 65 00",
        ssb: "01 00 00 4d 00 00 00 01 01 08 01 06 01 02 01 05 01 07 01 04 01 03 01 05 02 04 02 02 02 05 02 07 04 06 04 02 04 03 04 01 04 05 04 10 04 01 01 00 04 00 05 04 07 05 04 05 02 05 05 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05 11 05 03 01 05 03 05 02 05",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inre2 : REAL ;	
  indw3 : DWORD ;	
  inby4 : BYTE ;	
  inin5 : INT ;	
  indi20 : DINT ;	
  inwo21 : WORD ;	
  inch22 : CHAR ;	
END_VAR
VAR_OUTPUT
  outin6 : INT ;	
  outwo7 : WORD ;	
  outby8 : BYTE ;	
  outin9 : INT ;	
END_VAR
VAR
  statdi14 : DINT ;	
  statdw15 : DWORD ;	
  statby16 : BYTE ;	
  statch17 : CHAR ;	
  statbo18 : BOOL ;	
  statin19 : INT ;	
  zarr : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
VAR_TEMP
  tmpdi10 : DINT ;	
  tmpwo11 : WORD ;	
  tmpby12 : BYTE ;	
  tmpin13 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
  rec : STRUCT 	
   mbool : BOOL ;	
   mchar : CHAR ;	
   mbyte : BYTE ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB31017
VAR_INPUT
  inbo1 : BOOL;
  inre2 : REAL;
  indw3 : DWORD;
  inby4 : BYTE;
  inin5 : INT;
  indi20 : DINT;
  inwo21 : WORD;
  inch22 : CHAR;
END_VAR
VAR_OUTPUT
  outin6 : INT;
  outwo7 : WORD;
  outby8 : BYTE;
  outin9 : INT;
END_VAR
VAR
  statdi14 : DINT;
  statdw15 : DWORD;
  statby16 : BYTE;
  statch17 : CHAR;
  statbo18 : BOOL;
  statin19 : INT;
  zarr : ARRAY[1..4] OF INT;
END_VAR
VAR_TEMP
  tmpdi10 : DINT;
  tmpwo11 : WORD;
  tmpby12 : BYTE;
  tmpin13 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  arrv : ARRAY[1..4] OF INT;
  rec : STRUCT
    mbool : BOOL;
    mchar : CHAR;
    mbyte : BYTE;
  END_STRUCT;
END_VAR
BEGIN
  tmpdi10 := TIME_TO_DINT(DINT_TO_TIME(statdi14 * 3) - DINT_TO_TIME(FC20004(a := tmpdires)));
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 31001,
        code: "68 1d 68 2c 41 61 00 18 7e 63 00 12 fb c3 00 18 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 18 68 1c 00 61 00 18 68 2c 7e 67 00 1a fb 70 4e 24 70 0b 00 06 87 00 00 10 87 00 00 f0 7e 63 00 1e 00 61 00 18 68 2c 7e 63 00 1a 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 18 fb c7 00 1a 68 1c 00 61 00 18 68 2c 65 00",
        ssb: "01 00 00 30 00 00 00 05 01 07 01 06 01 02 01 01 01 05 01 08 01 04 01 03 01 0b 01 05 02 07 02 0b 02 01 02 05 05 07 05 02 05 03 05 0b 05 01 05 05 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inin1 : INT ;	
  indi2 : DINT ;	
  indw3 : DWORD ;	
  inby4 : BYTE ;	
  inbo5 : BOOL ;	
  inin6 : INT ;	
  inre18 : REAL ;	
  inwo19 : WORD ;	
  inch20 : CHAR ;	
  inti21 : TIME ;	
END_VAR
VAR_OUTPUT
  outin7 : INT ;	
  outdi8 : DINT ;	
  outti9 : TIME ;	
  outbo10 : BOOL ;	
END_VAR
VAR_TEMP
  tmpin11 : INT ;	
  tmpdi12 : DINT ;	
  tmpby13 : BYTE ;	
  tmpch14 : CHAR ;	
  tmpti15 : TIME ;	
  tmpbo16 : BOOL ;	
  tmpin17 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC31001 : VOID
VAR_INPUT
  inin1 : INT;
  indi2 : DINT;
  indw3 : DWORD;
  inby4 : BYTE;
  inbo5 : BOOL;
  inin6 : INT;
  inre18 : REAL;
  inwo19 : WORD;
  inch20 : CHAR;
  inti21 : TIME;
END_VAR
VAR_OUTPUT
  outin7 : INT;
  outdi8 : DINT;
  outti9 : TIME;
  outbo10 : BOOL;
END_VAR
VAR_TEMP
  tmpin11 : INT;
  tmpdi12 : DINT;
  tmpby13 : BYTE;
  tmpch14 : CHAR;
  tmpti15 : TIME;
  tmpbo16 : BOOL;
  tmpin17 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  outti9 := DINT_TO_TIME(tmpdires - outdi8) + DINT_TO_TIME(FC20004(a := tmpdi12));
END_FUNCTION
"#,
    },
    // The source writes `outti12 := DINT_TO_TIME(tmpdires - DINT#1) - DINT_TO_TIME(FC20004(a := outdi8 - tmpdires));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 31028,
        code: "68 1d 68 2c 41 61 00 22 7e 63 00 14 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 68 1c 00 61 00 22 68 2c be 5b 00 e0 70 02 7e 67 00 24 70 02 7e 63 00 14 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 7e 67 00 28 fe 6f 00 2c fb 70 4e 24 70 0b 00 06 87 00 01 40 87 00 01 80 fe 6b 00 2c 7e 63 00 30 00 61 00 22 68 2c 7e 63 00 24 70 02 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 be 5f 01 30 68 1c 00 61 00 22 68 2c 65 00",
        ssb: "01 00 00 55 00 00 00 05 01 07 01 04 01 02 01 0b 01 01 01 08 01 06 01 03 01 05 02 07 02 08 02 02 02 03 02 0b 02 01 04 07 04 08 04 04 04 06 04 0b 04 01 04 15 22 4e 11 04 03 05 01 05 02 05 04 08 05 06 05 02 05 03 05 0b 05 01 05 05 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05",
        declarations: r#"
VAR_INPUT
  inin1 : INT ;	
  indi2 : DINT ;	
  inwo3 : WORD ;	
  inby4 : BYTE ;	
  inti5 : TIME ;	
  inbo6 : BOOL ;	
  inre27 : REAL ;	
  indw28 : DWORD ;	
  inch29 : CHAR ;	
END_VAR
VAR_OUTPUT
  outin7 : INT ;	
  outdi8 : DINT ;	
  outre9 : REAL ;	
  outby10 : BYTE ;	
  outch11 : CHAR ;	
  outti12 : TIME ;	
END_VAR
VAR
  statbo20 : BOOL ;	
  statdi21 : DINT ;	
  statre22 : REAL ;	
  statwo23 : WORD ;	
  statdw24 : DWORD ;	
  statti25 : TIME ;	
  statbo26 : BOOL ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpre13 : REAL ;	
  tmpdw14 : DWORD ;	
  tmpby15 : BYTE ;	
  tmpch16 : CHAR ;	
  tmpti17 : TIME ;	
  tmpbo18 : BOOL ;	
  tmpin19 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB31028
VAR_INPUT
  inin1 : INT;
  indi2 : DINT;
  inwo3 : WORD;
  inby4 : BYTE;
  inti5 : TIME;
  inbo6 : BOOL;
  inre27 : REAL;
  indw28 : DWORD;
  inch29 : CHAR;
END_VAR
VAR_OUTPUT
  outin7 : INT;
  outdi8 : DINT;
  outre9 : REAL;
  outby10 : BYTE;
  outch11 : CHAR;
  outti12 : TIME;
END_VAR
VAR
  statbo20 : BOOL;
  statdi21 : DINT;
  statre22 : REAL;
  statwo23 : WORD;
  statdw24 : DWORD;
  statti25 : TIME;
  statbo26 : BOOL;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpre13 : REAL;
  tmpdw14 : DWORD;
  tmpby15 : BYTE;
  tmpch16 : CHAR;
  tmpti17 : TIME;
  tmpbo18 : BOOL;
  tmpin19 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  arrv : ARRAY[1..4] OF INT;
END_VAR
BEGIN
  outti12 := DINT_TO_TIME(tmpdires - 1) - DINT_TO_TIME(FC20004(a := outdi8 - tmpdires));
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `tmpdires := TIME_TO_DINT(DINT_TO_TIME(ROUND(outre10)) - DINT_TO_TIME(FC20004(a := DINT#5 - tmpdi16)));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 31036,
        code: "68 1d 68 2c 41 61 00 28 be 5b 00 d0 68 5c ff 18 00 04 70 0b 00 05 68 1c 41 61 00 28 68 1c 00 61 00 28 68 2c 68 2c 38 03 00 00 00 05 70 02 7e 67 00 2a 70 02 7e 63 00 04 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 28 7e 67 00 2e fe 6f 00 32 fb 70 4e 24 70 0b 00 06 87 00 01 70 87 00 01 b0 fe 6b 00 32 7e 63 00 36 00 61 00 28 68 2c 7e 63 00 2a 70 02 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 28 7e 67 00 16 68 1c 00 61 00 28 68 2c 68 2c 65 00",
        ssb: "01 00 00 5c 00 00 00 01 01 07 01 08 01 06 01 02 01 03 01 05 01 04 01 05 02 07 02 08 02 04 02 06 02 02 02 01 04 05 04 04 04 06 04 02 04 03 04 15 22 4e 11 04 03 05 01 05 02 05 04 01 05 05 05 07 05 08 05 04 05 06 05 03 05 01 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05 11 05 03 03 05 01 05 02 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  indi2 : DINT ;	
  inre3 : REAL ;	
  indw4 : DWORD ;	
  inby5 : BYTE ;	
  inch6 : CHAR ;	
  inin7 : INT ;	
  inwo28 : WORD ;	
END_VAR
VAR_OUTPUT
  outin8 : INT ;	
  outdi9 : DINT ;	
  outre10 : REAL ;	
  outwo11 : WORD ;	
  outdw12 : DWORD ;	
  outby13 : BYTE ;	
END_VAR
VAR
  statbo22 : BOOL ;	
  statin23 : INT ;	
  statwo24 : WORD ;	
  statdw25 : DWORD ;	
  statby26 : BYTE ;	
  statch27 : CHAR ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpbo14 : BOOL ;	
  tmpin15 : INT ;	
  tmpdi16 : DINT ;	
  tmpre17 : REAL ;	
  tmpwo18 : WORD ;	
  tmpdw19 : DWORD ;	
  tmpch20 : CHAR ;	
  tmpbo21 : BOOL ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
  rec : STRUCT 	
   mchar : CHAR ;	
   mbool : BOOL ;	
   mbyte : BYTE ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB31036
VAR_INPUT
  inbo1 : BOOL;
  indi2 : DINT;
  inre3 : REAL;
  indw4 : DWORD;
  inby5 : BYTE;
  inch6 : CHAR;
  inin7 : INT;
  inwo28 : WORD;
END_VAR
VAR_OUTPUT
  outin8 : INT;
  outdi9 : DINT;
  outre10 : REAL;
  outwo11 : WORD;
  outdw12 : DWORD;
  outby13 : BYTE;
END_VAR
VAR
  statbo22 : BOOL;
  statin23 : INT;
  statwo24 : WORD;
  statdw25 : DWORD;
  statby26 : BYTE;
  statch27 : CHAR;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpbo14 : BOOL;
  tmpin15 : INT;
  tmpdi16 : DINT;
  tmpre17 : REAL;
  tmpwo18 : WORD;
  tmpdw19 : DWORD;
  tmpch20 : CHAR;
  tmpbo21 : BOOL;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  arrv : ARRAY[1..4] OF INT;
  rec : STRUCT
    mchar : CHAR;
    mbool : BOOL;
    mbyte : BYTE;
  END_STRUCT;
END_VAR
BEGIN
  tmpdires := TIME_TO_DINT(DINT_TO_TIME(ROUND(outre10)) - DINT_TO_TIME(FC20004(a := 5 - tmpdi16)));
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `tmpdires := TIME_TO_DINT(DINT_TO_TIME(ROUND(rec.mreal)) - DINT_TO_TIME(FC20004(a := DINT#5 / tmpdires)));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 31187,
        code: "68 1d 68 2c 41 61 00 1a 7e 63 00 12 68 5c ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1a 68 1c 00 61 00 1a 68 2c 68 2c 38 03 00 00 00 05 70 02 7e 67 00 1c 70 02 7e 63 00 0c 60 0e ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1a 7e 67 00 20 fe 6f 00 24 fb 70 4e 24 70 0b 00 06 87 00 01 00 87 00 01 40 fe 6b 00 24 7e 63 00 28 00 61 00 1a 68 2c 7e 63 00 1c 70 02 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1a 7e 67 00 0c 68 1c 00 61 00 1a 68 2c 68 2c 65 00",
        ssb: "01 00 00 51 00 00 00 05 01 07 01 04 01 06 01 01 01 08 01 02 01 03 01 01 02 05 02 07 02 08 02 04 02 06 02 02 02 03 02 01 02 05 02 05 04 04 04 06 04 02 04 01 04 15 22 4e 11 04 03 05 01 05 02 05 04 04 05 06 05 02 05 05 05 05 05 07 05 05 05 11 05 03 08 05 05 05 01 05",
        declarations: r#"
VAR_INPUT
  inin1 : INT ;	
  indi2 : DINT ;	
  inwo3 : WORD ;	
  indw4 : DWORD ;	
  inbo5 : BOOL ;	
  inre25 : REAL ;	
  inby26 : BYTE ;	
  inch27 : CHAR ;	
END_VAR
VAR_OUTPUT
  outbo6 : BOOL ;	
  outin7 : INT ;	
  outdi8 : DINT ;	
  outre9 : REAL ;	
  outwo10 : WORD ;	
  outdw11 : DWORD ;	
  outby12 : BYTE ;	
  outch13 : CHAR ;	
  outbo14 : BOOL ;	
  outin15 : INT ;	
END_VAR
VAR
  statin20 : INT ;	
  statwo21 : WORD ;	
  statdw22 : DWORD ;	
  statby23 : BYTE ;	
  statbo24 : BOOL ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpwo16 : WORD ;	
  tmpdw17 : DWORD ;	
  tmpby18 : BYTE ;	
  tmpin19 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  rec : STRUCT 	
   mreal : REAL ;	
   mint : INT ;	
   mbool : BOOL ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB31187
VAR_INPUT
  inin1 : INT;
  indi2 : DINT;
  inwo3 : WORD;
  indw4 : DWORD;
  inbo5 : BOOL;
  inre25 : REAL;
  inby26 : BYTE;
  inch27 : CHAR;
END_VAR
VAR_OUTPUT
  outbo6 : BOOL;
  outin7 : INT;
  outdi8 : DINT;
  outre9 : REAL;
  outwo10 : WORD;
  outdw11 : DWORD;
  outby12 : BYTE;
  outch13 : CHAR;
  outbo14 : BOOL;
  outin15 : INT;
END_VAR
VAR
  statin20 : INT;
  statwo21 : WORD;
  statdw22 : DWORD;
  statby23 : BYTE;
  statbo24 : BOOL;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpwo16 : WORD;
  tmpdw17 : DWORD;
  tmpby18 : BYTE;
  tmpin19 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  rec : STRUCT
    mreal : REAL;
    mint : INT;
    mbool : BOOL;
  END_STRUCT;
END_VAR
BEGIN
  tmpdires := TIME_TO_DINT(DINT_TO_TIME(ROUND(rec.mreal)) - DINT_TO_TIME(FC20004(a := 5 / tmpdires)));
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `statti17 := DINT_TO_TIME(outdi9 * DINT#70000) - DINT_TO_TIME(FC20004(a := tmpdires + DINT#5));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 31212,
        code: "68 1d 68 2c 41 61 00 14 be 5b 00 e0 38 03 00 01 11 70 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 68 1c 00 61 00 14 68 2c 7e 63 00 0e 70 02 7e 67 00 16 70 02 38 03 00 00 00 05 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 1a fe 6f 00 1e fb 70 4e 24 70 0b 00 06 87 00 00 d0 87 00 01 10 fe 6b 00 1e 7e 63 00 22 00 61 00 14 68 2c 7e 63 00 16 70 02 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 be 5f 01 30 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 43 00 00 00 01 01 05 01 07 01 04 01 0b 01 01 01 05 01 08 01 06 01 05 02 07 02 05 02 01 04 05 04 0b 04 05 04 15 22 4e 11 04 03 05 01 05 02 05 04 10 04 01 01 00 04 00 05 04 01 05 07 05 04 05 06 05 05 05 07 05 05 05",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inin2 : INT ;	
  indi3 : DINT ;	
  inwo4 : WORD ;	
  inti5 : TIME ;	
  inbo6 : BOOL ;	
  inin7 : INT ;	
  inre19 : REAL ;	
  indw20 : DWORD ;	
END_VAR
VAR_OUTPUT
  outin8 : INT ;	
  outdi9 : DINT ;	
  outin10 : INT ;	
END_VAR
VAR
  statbo15 : BOOL ;	
  statin16 : INT ;	
  statti17 : TIME ;	
  statin18 : INT ;	
  inst : FB 20002;	
  zarr : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
VAR_TEMP
  tmpbo11 : BOOL ;	
  tmpdi12 : DINT ;	
  tmpwo13 : WORD ;	
  tmpdw14 : DWORD ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB31212
VAR_INPUT
  inbo1 : BOOL;
  inin2 : INT;
  indi3 : DINT;
  inwo4 : WORD;
  inti5 : TIME;
  inbo6 : BOOL;
  inin7 : INT;
  inre19 : REAL;
  indw20 : DWORD;
END_VAR
VAR_OUTPUT
  outin8 : INT;
  outdi9 : DINT;
  outin10 : INT;
END_VAR
VAR
  statbo15 : BOOL;
  statin16 : INT;
  statti17 : TIME;
  statin18 : INT;
  inst : FB20002;
  zarr : ARRAY[1..4] OF INT;
END_VAR
VAR_TEMP
  tmpbo11 : BOOL;
  tmpdi12 : DINT;
  tmpwo13 : WORD;
  tmpdw14 : DWORD;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  statti17 := DINT_TO_TIME(outdi9 * 70000) - DINT_TO_TIME(FC20004(a := tmpdires + 5));
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 31050,
        code: "68 1d 68 2c 41 61 00 2a 7e 62 00 10 68 1e 68 2c 68 2c 7e 62 00 08 68 1e 70 02 7e 67 00 2c 70 02 38 03 ff ff ff ff 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 2a 38 03 00 00 00 10 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 2a fe 04 be 62 00 80 68 1e 7e 67 00 30 68 1c 00 61 00 2a 68 2c fb 70 4e 24 70 0b 00 06 87 00 01 80 87 00 01 a0 7e 63 00 34 00 61 00 2a 68 2c 7e 63 00 2c 70 02 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 2a 7e 67 00 00 68 1c 00 61 00 2a 68 2c 68 2c 65 00",
        ssb: "01 00 00 3d 00 00 00 01 01 05 01 07 01 08 01 04 01 01 01 06 01 04 02 06 02 01 02 05 02 07 05 01 05 05 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05 11 05 03 08 05 04 05 06 05 10 05 01 01 00 04 00 05 05",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inin2 : INT ;	
  indi3 : DINT ;	
  inre4 : REAL ;	
  inwo5 : WORD ;	
  inbo6 : BOOL ;	
  indw14 : DWORD ;	
END_VAR
VAR_OUTPUT
  outwo7 : WORD ;	
  outdw8 : DWORD ;	
  outbo9 : BOOL ;	
  outin10 : INT ;	
END_VAR
VAR_TEMP
  tmpdi11 : DINT ;	
  tmpbo12 : BOOL ;	
  tmpin13 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
  rec : STRUCT 	
   mreal : REAL ;	
   mword : WORD ;	
   mdword : DWORD ;	
  END_STRUCT ;	
  zarr : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC31050 : VOID
VAR_INPUT
  inbo1 : BOOL;
  inin2 : INT;
  indi3 : DINT;
  inre4 : REAL;
  inwo5 : WORD;
  inbo6 : BOOL;
  indw14 : DWORD;
END_VAR
VAR_OUTPUT
  outwo7 : WORD;
  outdw8 : DWORD;
  outbo9 : BOOL;
  outin10 : INT;
END_VAR
VAR_TEMP
  tmpdi11 : DINT;
  tmpbo12 : BOOL;
  tmpin13 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  arrv : ARRAY[1..4] OF INT;
  rec : STRUCT
    mreal : REAL;
    mword : WORD;
    mdword : DWORD;
  END_STRUCT;
  zarr : ARRAY[1..4] OF INT;
END_VAR
BEGIN
  tmpdi11 := TIME_TO_DINT(DINT_TO_TIME(INT_TO_DINT(arrv[1])) - DINT_TO_TIME(FC20004(a := INT_TO_DINT(arrv[kidx]))));
END_FUNCTION
"#,
    },
    Case {
        number: 31157,
        code: "68 1d 68 2c 41 61 00 24 be 5b 00 20 68 5c ff 18 00 04 70 0b 00 05 68 1c 41 61 00 24 68 1c 00 61 00 24 68 2c 68 2c 7e 63 00 0c 70 02 7e 67 00 26 70 02 be 5b 00 b0 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 24 68 1c 00 61 00 24 68 2c 7e 63 00 26 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 24 be 5f 00 b0 68 1c 00 61 00 24 68 2c 68 2c 65 00",
        ssb: "01 00 00 46 00 00 00 07 01 08 01 04 01 02 01 01 01 05 01 06 01 03 01 05 02 07 02 08 02 04 02 02 02 03 02 05 02 08 04 02 04 01 04 01 05 05 05 08 05 03 05 01 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05 11 05 03 04 05 06 05 07 05 00",
        declarations: r#"
VAR_INPUT
  indi1 : DINT ;	
  inre2 : REAL ;	
  inwo3 : WORD ;	
  inby4 : BYTE ;	
  inbo20 : BOOL ;	
  inin21 : INT ;	
  indw22 : DWORD ;	
  inch23 : CHAR ;	
END_VAR
VAR_OUTPUT
  outin5 : INT ;	
  outdi6 : DINT ;	
  outre7 : REAL ;	
  outwo8 : WORD ;	
  outby9 : BYTE ;	
  outch10 : CHAR ;	
  outin11 : INT ;	
END_VAR
VAR
  statre17 : REAL ;	
  statby18 : BYTE ;	
  statbo19 : BOOL ;	
END_VAR
VAR_TEMP
  tmpbo12 : BOOL ;	
  tmpin13 : INT ;	
  tmpre14 : REAL ;	
  tmpch15 : CHAR ;	
  tmpbo16 : BOOL ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
  rec : STRUCT 	
   mword : WORD ;	
   mdword : DWORD ;	
   mdint : DINT ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB31157
VAR_INPUT
  indi1 : DINT;
  inre2 : REAL;
  inwo3 : WORD;
  inby4 : BYTE;
  inbo20 : BOOL;
  inin21 : INT;
  indw22 : DWORD;
  inch23 : CHAR;
END_VAR
VAR_OUTPUT
  outin5 : INT;
  outdi6 : DINT;
  outre7 : REAL;
  outwo8 : WORD;
  outby9 : BYTE;
  outch10 : CHAR;
  outin11 : INT;
END_VAR
VAR
  statre17 : REAL;
  statby18 : BYTE;
  statbo19 : BOOL;
END_VAR
VAR_TEMP
  tmpbo12 : BOOL;
  tmpin13 : INT;
  tmpre14 : REAL;
  tmpch15 : CHAR;
  tmpbo16 : BOOL;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  arrv : ARRAY[1..4] OF INT;
  rec : STRUCT
    mword : WORD;
    mdword : DWORD;
    mdint : DINT;
  END_STRUCT;
END_VAR
BEGIN
  outdi6 := TIME_TO_DINT(DINT_TO_TIME(ROUND(inre2)) + DINT_TO_TIME(tmpdires - outdi6));
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `statdi19 := TIME_TO_DINT(DINT_TO_TIME(DINT#70000 MOD indi24) + DINT_TO_TIME(FC20004(a := tmpdi12 - DINT#0)));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 31006,
        code: "68 1d 68 2c 41 61 00 24 38 03 00 01 11 70 be 5b 00 50 60 01 7e 63 00 04 fe 6f 00 26 70 02 7e 67 00 2a 70 02 fb 70 4e 24 70 0b 00 06 87 00 00 20 87 00 01 70 fe 6b 00 26 7e 63 00 2e 7e 63 00 2a 60 0d be 5f 01 00 00 61 00 24 68 2c 65 00",
        ssb: "01 00 00 4e 00 00 00 01 01 05 01 08 01 03 01 01 01 07 01 04 01 06 01 02 01 05 02 02 02 03 02 05 02 01 04 05 04 07 04 06 04 02 04 03 04 05 04 01 05 05 05 07 05 04 05 02 05 03 05 05 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05 11 05 03 03 05 05 05 04 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inin2 : INT ;	
  inre3 : REAL ;	
  inch4 : CHAR ;	
  inbo5 : BOOL ;	
  indi24 : DINT ;	
  inwo25 : WORD ;	
  indw26 : DWORD ;	
  inby27 : BYTE ;	
END_VAR
VAR_OUTPUT
  outin6 : INT ;	
  outby7 : BYTE ;	
  outch8 : CHAR ;	
  outin9 : INT ;	
END_VAR
VAR
  statbo17 : BOOL ;	
  statin18 : INT ;	
  statdi19 : DINT ;	
  statdw20 : DWORD ;	
  statby21 : BYTE ;	
  statch22 : CHAR ;	
  statin23 : INT ;	
END_VAR
VAR_TEMP
  tmpbo10 : BOOL ;	
  tmpin11 : INT ;	
  tmpdi12 : DINT ;	
  tmpwo13 : WORD ;	
  tmpby14 : BYTE ;	
  tmpch15 : CHAR ;	
  tmpin16 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
  rec : STRUCT 	
   mchar : CHAR ;	
   mint : INT ;	
   mword : WORD ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB31006
VAR_INPUT
  inbo1 : BOOL;
  inin2 : INT;
  inre3 : REAL;
  inch4 : CHAR;
  inbo5 : BOOL;
  indi24 : DINT;
  inwo25 : WORD;
  indw26 : DWORD;
  inby27 : BYTE;
END_VAR
VAR_OUTPUT
  outin6 : INT;
  outby7 : BYTE;
  outch8 : CHAR;
  outin9 : INT;
END_VAR
VAR
  statbo17 : BOOL;
  statin18 : INT;
  statdi19 : DINT;
  statdw20 : DWORD;
  statby21 : BYTE;
  statch22 : CHAR;
  statin23 : INT;
END_VAR
VAR_TEMP
  tmpbo10 : BOOL;
  tmpin11 : INT;
  tmpdi12 : DINT;
  tmpwo13 : WORD;
  tmpby14 : BYTE;
  tmpch15 : CHAR;
  tmpin16 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  arrv : ARRAY[1..4] OF INT;
  rec : STRUCT
    mchar : CHAR;
    mint : INT;
    mword : WORD;
  END_STRUCT;
END_VAR
BEGIN
  statdi19 := TIME_TO_DINT(DINT_TO_TIME(70000 MOD indi24) + DINT_TO_TIME(FC20004(a := tmpdi12)));
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 31126,
        code: "68 1d 68 2c 41 61 00 1a be 5b 00 d0 7e 63 00 0c 60 01 7e 63 00 02 fe 6f 00 1c 70 02 7e 67 00 20 70 02 fb 70 4e 24 70 0b 00 06 87 00 00 10 87 00 01 20 fe 6b 00 1c 7e 63 00 24 7e 63 00 20 70 02 60 09 7e 67 00 16 00 61 00 1a 68 2c 65 00",
        ssb: "01 00 00 3a 00 00 00 01 01 07 01 08 01 06 01 05 01 04 01 01 02 05 02 05 02 05 04 07 04 08 04 05 04 10 04 01 01 00 04 00 05 04 01 05 07 05 04 05 01 05 05 05 07 05 05 05 11 05 03 04 05 01 05 07 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  indi2 : DINT ;	
  inre3 : REAL ;	
  indw4 : DWORD ;	
  inin5 : INT ;	
  inwo17 : WORD ;	
END_VAR
VAR_OUTPUT
  outbo6 : BOOL ;	
  outin7 : INT ;	
  outin8 : INT ;	
END_VAR
VAR
  statin13 : INT ;	
  statdi14 : DINT ;	
  statre15 : REAL ;	
  statin16 : INT ;	
  zarr : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
VAR_TEMP
  tmpbo9 : BOOL ;	
  tmpdi10 : DINT ;	
  tmpwo11 : WORD ;	
  tmpbo12 : BOOL ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  rec : STRUCT 	
   mword : WORD ;	
   mbool : BOOL ;	
   mdint : DINT ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB31126
VAR_INPUT
  inbo1 : BOOL;
  indi2 : DINT;
  inre3 : REAL;
  indw4 : DWORD;
  inin5 : INT;
  inwo17 : WORD;
END_VAR
VAR_OUTPUT
  outbo6 : BOOL;
  outin7 : INT;
  outin8 : INT;
END_VAR
VAR
  statin13 : INT;
  statdi14 : DINT;
  statre15 : REAL;
  statin16 : INT;
  zarr : ARRAY[1..4] OF INT;
END_VAR
VAR_TEMP
  tmpbo9 : BOOL;
  tmpdi10 : DINT;
  tmpwo11 : WORD;
  tmpbo12 : BOOL;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  rec : STRUCT
    mword : WORD;
    mbool : BOOL;
    mdint : DINT;
  END_STRUCT;
END_VAR
BEGIN
  rec.mdint := TIME_TO_DINT(DINT_TO_TIME(statdi14 MOD tmpdires) - DINT_TO_TIME(FC20004(a := tmpdi10)));
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `tmpdires := TIME_TO_DINT(DINT_TO_TIME(DINT#1000 MOD tmpdires) + DINT_TO_TIME(FC20004(a := rec.mdint)));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 31176,
        code: "68 1d 68 2c 41 62 00 2c 38 03 00 00 03 e8 7e 63 00 14 60 01 ff 18 00 04 70 0b 00 05 68 1c 41 62 00 2c 68 1c 00 62 00 2c 68 2c 7e 63 00 26 7e 67 00 2e 70 02 7e 67 00 2e 70 02 fb 70 4e 24 70 0b 00 06 87 00 01 30 87 00 01 90 7e 63 00 32 00 62 00 2c 68 2c 7e 63 00 2e 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 62 00 2c 7e 67 00 14 68 1c 00 62 00 2c 68 2c 68 2c 65 00",
        ssb: "01 00 00 3e 00 00 00 05 01 08 01 06 01 02 01 01 01 07 01 04 01 03 01 08 02 04 02 06 02 02 02 05 05 07 05 08 05 04 05 06 05 02 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05 11 05 03 08 05 07 05 02 05 01 05 00",
        declarations: r#"
VAR_INPUT
  inin1 : INT ;	
  inre2 : REAL ;	
  indw3 : DWORD ;	
  inby4 : BYTE ;	
  inbo15 : BOOL ;	
  indi16 : DINT ;	
  inwo17 : WORD ;	
  inch18 : CHAR ;	
END_VAR
VAR_OUTPUT
  outre5 : REAL ;	
  outwo6 : WORD ;	
  outdw7 : DWORD ;	
  outby8 : BYTE ;	
END_VAR
VAR_TEMP
  tmpin9 : INT ;	
  tmpdi10 : DINT ;	
  tmpre11 : REAL ;	
  tmpwo12 : WORD ;	
  tmpdw13 : DWORD ;	
  tmpby14 : BYTE ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
  rec : STRUCT 	
   mreal : REAL ;	
   mdint : DINT ;	
   mbyte : BYTE ;	
  END_STRUCT ;	
  tmpboollate : BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC31176 : VOID
VAR_INPUT
  inin1 : INT;
  inre2 : REAL;
  indw3 : DWORD;
  inby4 : BYTE;
  inbo15 : BOOL;
  indi16 : DINT;
  inwo17 : WORD;
  inch18 : CHAR;
END_VAR
VAR_OUTPUT
  outre5 : REAL;
  outwo6 : WORD;
  outdw7 : DWORD;
  outby8 : BYTE;
END_VAR
VAR_TEMP
  tmpin9 : INT;
  tmpdi10 : DINT;
  tmpre11 : REAL;
  tmpwo12 : WORD;
  tmpdw13 : DWORD;
  tmpby14 : BYTE;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  arrv : ARRAY[1..4] OF INT;
  rec : STRUCT
    mreal : REAL;
    mdint : DINT;
    mbyte : BYTE;
  END_STRUCT;
  tmpboollate : BOOL;
END_VAR
BEGIN
  tmpdires := TIME_TO_DINT(DINT_TO_TIME(1000 MOD tmpdires) + DINT_TO_TIME(FC20004(a := rec.mdint)));
END_FUNCTION
"#,
    },
];
