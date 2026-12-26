//! TIME_OF_DAY differences: DINT_TO_TOD operands with Scl_CreateDebugInfo
//! and unoptimized with Scl_SetOKFlag (FC31192, FC31209).

use crate::tests::Case;

pub(in crate::tests) const DURATION_ARITH_TOD_DIFFS: &[Case] = &[
    // The source writes `tmpdi9 := TIME_TO_DINT(DINT_TO_TOD(tmpdi9) - DINT_TO_TOD(ROUND(tmpre10)));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 31192,
        code: "68 1d 68 2c 41 61 00 26 7e 63 00 00 7e 63 00 04 68 5c 70 02 70 02 60 09 7e 67 00 00 68 2c 65 00",
        ssb: "01 00 00 3c 00 00 00 05 01 08 01 03 01 01 01 07 01 04 01 06 01 02 01 0b 01 01 02 05 02 07 02 03 02 0b 02 07 05 08 05 02 05 0b 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05 10 05 01 01 00 04 00 05 05 00",
        declarations: r#"
VAR_INPUT
  inin1 : INT ;	
  inre2 : REAL ;	
  inch3 : CHAR ;	
  inbo13 : BOOL ;	
  indi14 : DINT ;	
  inwo15 : WORD ;	
  indw16 : DWORD ;	
  inby17 : BYTE ;	
  inti18 : TIME ;	
END_VAR
VAR_OUTPUT
  outbo4 : BOOL ;	
  outin5 : INT ;	
  outdi6 : DINT ;	
  outch7 : CHAR ;	
  outti8 : TIME ;	
END_VAR
VAR_TEMP
  tmpdi9 : DINT ;	
  tmpre10 : REAL ;	
  tmpby11 : BYTE ;	
  tmpti12 : TIME ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
  zarr : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC31192 : VOID
VAR_INPUT
  inin1 : INT;
  inre2 : REAL;
  inch3 : CHAR;
  inbo13 : BOOL;
  indi14 : DINT;
  inwo15 : WORD;
  indw16 : DWORD;
  inby17 : BYTE;
  inti18 : TIME;
END_VAR
VAR_OUTPUT
  outbo4 : BOOL;
  outin5 : INT;
  outdi6 : DINT;
  outch7 : CHAR;
  outti8 : TIME;
END_VAR
VAR_TEMP
  tmpdi9 : DINT;
  tmpre10 : REAL;
  tmpby11 : BYTE;
  tmpti12 : TIME;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  arrv : ARRAY[1..4] OF INT;
  zarr : ARRAY[1..4] OF INT;
END_VAR
BEGIN
  tmpdi9 := TIME_TO_DINT(DINT_TO_TIME(tmpdi9) - DINT_TO_TIME(ROUND(tmpre10)));
END_FUNCTION
"#,
    },
    Case {
        number: 31209,
        code: "68 1d 68 2c 68 1d 41 61 00 1c fb c3 00 14 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 1c 7e 67 00 1e 68 1c 00 61 00 1c 68 2c 7e 63 00 0e fb 78 4e 20 7e 43 00 04 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1c 7e 67 00 22 7e 63 00 22 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 1c 7e 67 00 22 68 1c 00 61 00 1c 68 2c 7e 63 00 1e 7e 63 00 22 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1c 7e 67 00 1e 7e 63 00 1e 7e 67 00 1e 68 1c 00 61 00 1c 68 2c 7e 63 00 1e fb 78 4e 20 7e 47 00 04 68 1c 00 61 00 1c 68 2c 65 00",
        ssb: "01 00 00 33 00 00 00 01 01 05 01 07 01 08 01 01 01 05 01 04 01 06 01 01 02 07 02 06 02 01 02 05 02 01 05 05 05 08 05 04 05 05 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inin2 : INT ;	
  indi3 : DINT ;	
  inre4 : REAL ;	
  inbo5 : BOOL ;	
  inin6 : INT ;	
  inwo17 : WORD ;	
  indw18 : DWORD ;	
END_VAR
VAR_OUTPUT
  outbo7 : BOOL ;	
  outdi8 : DINT ;	
  outdw9 : DWORD ;	
  outbo10 : BOOL ;	
  outin11 : INT ;	
END_VAR
VAR_TEMP
  tmpbo12 : BOOL ;	
  tmpin13 : INT ;	
  tmpre14 : REAL ;	
  tmpwo15 : WORD ;	
  tmpin16 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  zarr : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC31209 : VOID
VAR_INPUT
  inbo1 : BOOL;
  inin2 : INT;
  indi3 : DINT;
  inre4 : REAL;
  inbo5 : BOOL;
  inin6 : INT;
  inwo17 : WORD;
  indw18 : DWORD;
END_VAR
VAR_OUTPUT
  outbo7 : BOOL;
  outdi8 : DINT;
  outdw9 : DWORD;
  outbo10 : BOOL;
  outin11 : INT;
END_VAR
VAR_TEMP
  tmpbo12 : BOOL;
  tmpin13 : INT;
  tmpre14 : REAL;
  tmpwo15 : WORD;
  tmpin16 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  zarr : ARRAY[1..4] OF INT;
END_VAR
BEGIN
  DB20000.gdint := TIME_TO_DINT(DINT_TO_TOD(outdi8) - DINT_TO_TOD(tmpdires + DB20000.gdint));
END_FUNCTION
"#,
    },
];
