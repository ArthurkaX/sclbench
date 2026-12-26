//! TIME_OF_DAY plus TIME conversions: DINT_TO_TOD and DINT_TO_TIME
//! under a sum, with and without Scl_SetOKFlag (FC31214-FC31220).

use crate::tests::Case;

pub(in crate::tests) const DURATION_ARITH_TOD_SUM_TIME: &[Case] = &[
    // The source writes `tmptimeofdaylate := DINT_TO_TOD(outdi7) + DINT_TO_TIME(DINT#70000 / rec.mdint);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 31214,
        code: "68 1d 68 2c 41 61 00 2a fb c3 00 12 38 03 00 01 11 70 70 02 7e 67 00 2c 70 02 7e 63 00 1a 60 0e 7e 63 00 2c 60 0d 38 07 05 26 5c 00 60 01 ff 48 00 04 70 0b 00 06 38 07 05 26 5c 00 60 0d 7e 67 00 1e 68 1c 00 61 00 2a 68 2c 65 00",
        ssb: "01 00 00 36 00 00 00 01 01 07 01 06 01 01 01 05 01 08 01 04 01 05 02 07 02 05 02 08 05 04 05 06 05 01 05 05 05 07 05 05 05 11 05 03 05 05 06 05 07 05 0a 05 10 05 01 01 00 04 00 05 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  indi2 : DINT ;	
  indw3 : DWORD ;	
  inbo4 : BOOL ;	
  inin5 : INT ;	
  inre13 : REAL ;	
  inwo14 : WORD ;	
END_VAR
VAR_OUTPUT
  outin6 : INT ;	
  outdi7 : DINT ;	
  outin8 : INT ;	
END_VAR
VAR_TEMP
  tmpre9 : REAL ;	
  tmpwo10 : WORD ;	
  tmpdw11 : DWORD ;	
  tmpbo12 : BOOL ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  rec : STRUCT 	
   mint : INT ;	
   mdword : DWORD ;	
   mdint : DINT ;	
  END_STRUCT ;	
  tmptimeofdaylate : TIME_OF_DAY ;	
  zarr : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC31214 : VOID
VAR_INPUT
  inbo1 : BOOL;
  indi2 : DINT;
  indw3 : DWORD;
  inbo4 : BOOL;
  inin5 : INT;
  inre13 : REAL;
  inwo14 : WORD;
END_VAR
VAR_OUTPUT
  outin6 : INT;
  outdi7 : DINT;
  outin8 : INT;
END_VAR
VAR_TEMP
  tmpre9 : REAL;
  tmpwo10 : WORD;
  tmpdw11 : DWORD;
  tmpbo12 : BOOL;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  rec : STRUCT
    mint : INT;
    mdword : DWORD;
    mdint : DINT;
  END_STRUCT;
  tmptimeofdaylate : TIME_OF_DAY;
  zarr : ARRAY[1..4] OF INT;
END_VAR
BEGIN
  tmptimeofdaylate := DINT_TO_TOD(outdi7) + DINT_TO_TIME(70000 / rec.mdint);
END_FUNCTION
"#,
    },
    Case {
        number: 31217,
        code: "68 1d 68 2c 41 61 00 2a be 5b 00 d0 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 2a 68 1c 00 61 00 2a 68 2c 7e 63 00 12 68 2c 60 0d ff 18 00 10 38 07 05 26 5c 00 60 01 ff 48 00 04 70 0b 00 0b 38 07 05 26 5c 00 60 0d 70 0b 00 05 68 1c 41 61 00 2a 7e 67 00 26 68 1c 00 61 00 2a 68 2c 65 00",
        ssb: "01 00 00 58 00 00 00 01 01 05 01 04 01 06 01 03 01 01 01 07 01 08 01 02 01 01 02 05 02 07 02 08 02 04 02 02 02 04 04 06 04 03 04 01 04 05 04 15 22 4e 11 04 03 05 01 05 02 05 04 07 05 08 05 06 05 03 05 05 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05 11 05 03 02 05 03 05 07 05 0a 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inin2 : INT ;	
  inwo3 : WORD ;	
  indw4 : DWORD ;	
  inch5 : CHAR ;	
  inbo6 : BOOL ;	
  indi23 : DINT ;	
  inre24 : REAL ;	
  inby25 : BYTE ;	
END_VAR
VAR_OUTPUT
  outbo7 : BOOL ;	
  outin8 : INT ;	
  outdi9 : DINT ;	
  outre10 : REAL ;	
  outwo11 : WORD ;	
  outby12 : BYTE ;	
END_VAR
VAR
  statwo18 : WORD ;	
  statdw19 : DWORD ;	
  statch20 : CHAR ;	
  statbo21 : BOOL ;	
  statin22 : INT ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpdi13 : DINT ;	
  tmpre14 : REAL ;	
  tmpdw15 : DWORD ;	
  tmpch16 : CHAR ;	
  tmpin17 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
  rec : STRUCT 	
   mbyte : BYTE ;	
   mchar : CHAR ;	
   mdint : DINT ;	
  END_STRUCT ;	
  tmptimeofdaylate : TIME_OF_DAY ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB31217
VAR_INPUT
  inbo1 : BOOL;
  inin2 : INT;
  inwo3 : WORD;
  indw4 : DWORD;
  inch5 : CHAR;
  inbo6 : BOOL;
  indi23 : DINT;
  inre24 : REAL;
  inby25 : BYTE;
END_VAR
VAR_OUTPUT
  outbo7 : BOOL;
  outin8 : INT;
  outdi9 : DINT;
  outre10 : REAL;
  outwo11 : WORD;
  outby12 : BYTE;
END_VAR
VAR
  statwo18 : WORD;
  statdw19 : DWORD;
  statch20 : CHAR;
  statbo21 : BOOL;
  statin22 : INT;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpdi13 : DINT;
  tmpre14 : REAL;
  tmpdw15 : DWORD;
  tmpch16 : CHAR;
  tmpin17 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  arrv : ARRAY[1..4] OF INT;
  rec : STRUCT
    mbyte : BYTE;
    mchar : CHAR;
    mdint : DINT;
  END_STRUCT;
  tmptimeofdaylate : TIME_OF_DAY;
END_VAR
BEGIN
  tmptimeofdaylate := DINT_TO_TOD(outdi9) + DINT_TO_TIME(tmpdires);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `tmptimeofdaylate := DINT_TO_TOD(indi1) + DINT_TO_TIME(tmpdi18 * DINT#5);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 31220,
        code: "68 1d 68 2c 41 61 00 2c fb c3 00 02 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 2c 68 1c 00 61 00 2c 68 2c 7e 63 00 04 70 02 7e 67 00 2e 70 02 38 03 00 00 00 05 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 2c 68 1c 00 61 00 2c 68 2c 7e 63 00 2e 60 0d ff 18 00 10 38 07 05 26 5c 00 60 01 ff 48 00 04 70 0b 00 0b 38 07 05 26 5c 00 60 0d 70 0b 00 05 68 1c 41 61 00 2c 7e 67 00 20 68 1c 00 61 00 2c 68 2c 65 00",
        ssb: "01 00 00 46 00 00 00 07 01 08 01 06 01 02 01 03 01 01 01 05 01 04 01 01 02 05 02 08 02 04 02 06 02 02 02 01 02 05 02 01 05 05 05 07 05 04 05 06 05 03 05 05 05 07 05 05 05 11 05 03 03 05 08 05 04 05 0a 05 10 05 01 01 00 04 00 05 05 00",
        declarations: r#"
VAR_INPUT
  indi1 : DINT ;	
  inre2 : REAL ;	
  indw3 : DWORD ;	
  inby4 : BYTE ;	
  inch5 : CHAR ;	
  inbo6 : BOOL ;	
  inin7 : INT ;	
  inwo22 : WORD ;	
END_VAR
VAR_OUTPUT
  outbo8 : BOOL ;	
  outin9 : INT ;	
  outre10 : REAL ;	
  outwo11 : WORD ;	
  outdw12 : DWORD ;	
  outby13 : BYTE ;	
  outbo14 : BOOL ;	
  outin15 : INT ;	
END_VAR
VAR_TEMP
  tmpbo16 : BOOL ;	
  tmpin17 : INT ;	
  tmpdi18 : DINT ;	
  tmpwo19 : WORD ;	
  tmpdw20 : DWORD ;	
  tmpch21 : CHAR ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  rec : STRUCT 	
   mchar : CHAR ;	
   mreal : REAL ;	
   mword : WORD ;	
  END_STRUCT ;	
  tmptimeofdaylate : TIME_OF_DAY ;	
  zarr : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC31220 : VOID
VAR_INPUT
  indi1 : DINT;
  inre2 : REAL;
  indw3 : DWORD;
  inby4 : BYTE;
  inch5 : CHAR;
  inbo6 : BOOL;
  inin7 : INT;
  inwo22 : WORD;
END_VAR
VAR_OUTPUT
  outbo8 : BOOL;
  outin9 : INT;
  outre10 : REAL;
  outwo11 : WORD;
  outdw12 : DWORD;
  outby13 : BYTE;
  outbo14 : BOOL;
  outin15 : INT;
END_VAR
VAR_TEMP
  tmpbo16 : BOOL;
  tmpin17 : INT;
  tmpdi18 : DINT;
  tmpwo19 : WORD;
  tmpdw20 : DWORD;
  tmpch21 : CHAR;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  rec : STRUCT
    mchar : CHAR;
    mreal : REAL;
    mword : WORD;
  END_STRUCT;
  tmptimeofdaylate : TIME_OF_DAY;
  zarr : ARRAY[1..4] OF INT;
END_VAR
BEGIN
  tmptimeofdaylate := DINT_TO_TOD(indi1) + DINT_TO_TIME(tmpdi18 * 5);
END_FUNCTION
"#,
    },
];
