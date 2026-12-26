//! DATE minus DATE conversions in TIME_TO_DINT and the DINT
//! subtraction, with and without Scl_SetOKFlag (FC/FB 31013-31107).

use crate::tests::Case;

pub(in crate::tests) const DURATION_ARITH_DATE_DIFFS: &[Case] = &[
    Case {
        number: 31066,
        code: "68 1d 68 2c 41 61 00 20 fb c3 00 16 7e 63 00 02 60 09 38 07 05 26 5c 00 60 0a 7e 67 00 0a 68 2c 65 00",
        ssb: "01 00 00 3e 00 00 00 04 01 06 01 03 01 05 01 01 01 07 01 08 01 02 01 0b 01 05 02 07 02 08 02 04 02 02 02 03 02 0b 02 05 05 07 05 04 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05 10 05 01 01 00 04 00 05 05 00",
        declarations: r#"
VAR_INPUT
  inwo1 : WORD ;	
  indw2 : DWORD ;	
  inch3 : CHAR ;	
  inin4 : INT ;	
  inbo15 : BOOL ;	
  indi16 : DINT ;	
  inre17 : REAL ;	
  inby18 : BYTE ;	
  inti19 : TIME ;	
END_VAR
VAR_OUTPUT
  outin5 : INT ;	
  outdi6 : DINT ;	
  outre7 : REAL ;	
  outwo8 : WORD ;	
  outby9 : BYTE ;	
  outch10 : CHAR ;	
  outti11 : TIME ;	
END_VAR
VAR_TEMP
  tmpin12 : INT ;	
  tmpdi13 : DINT ;	
  tmpwo14 : WORD ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
  zarr : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC31066 : VOID
VAR_INPUT
  inwo1 : WORD;
  indw2 : DWORD;
  inch3 : CHAR;
  inin4 : INT;
  inbo15 : BOOL;
  indi16 : DINT;
  inre17 : REAL;
  inby18 : BYTE;
  inti19 : TIME;
END_VAR
VAR_OUTPUT
  outin5 : INT;
  outdi6 : DINT;
  outre7 : REAL;
  outwo8 : WORD;
  outby9 : BYTE;
  outch10 : CHAR;
  outti11 : TIME;
END_VAR
VAR_TEMP
  tmpin12 : INT;
  tmpdi13 : DINT;
  tmpwo14 : WORD;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  arrv : ARRAY[1..4] OF INT;
  zarr : ARRAY[1..4] OF INT;
END_VAR
BEGIN
  tmpdires := TIME_TO_DINT(DINT_TO_DATE(outdi6) - DINT_TO_DATE(tmpdi13));
END_FUNCTION
"#,
    },
    // The source writes `tmpdires := TIME_TO_DINT(DINT_TO_DATE(tmpdires - DINT#1000) - DINT_TO_DATE(DINT#1 / tmpdi12));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 31021,
        code: "68 1d 68 2c 41 61 00 22 7e 63 00 14 38 03 00 00 03 e8 60 09 38 03 00 00 00 01 70 02 7e 66 00 24 70 02 7e 63 00 02 60 0e 7e 62 00 24 70 02 60 09 38 07 05 26 5c 00 60 0a 7e 67 00 14 68 2c 65 00",
        ssb: "01 00 00 4b 00 00 00 07 01 08 01 06 01 02 01 03 01 05 01 01 01 04 01 0b 01 08 02 02 02 01 02 05 02 07 04 03 04 0b 04 01 04 15 22 4e 11 04 03 05 01 05 02 05 04 05 05 07 05 08 05 06 05 03 05 01 05 05 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05",
        declarations: r#"
VAR_INPUT
  indi1 : DINT ;	
  inre2 : REAL ;	
  indw3 : DWORD ;	
  inby4 : BYTE ;	
  inch5 : CHAR ;	
  inin6 : INT ;	
  inbo22 : BOOL ;	
  inwo23 : WORD ;	
  inti24 : TIME ;	
END_VAR
VAR_OUTPUT
  outre7 : REAL ;	
  outby8 : BYTE ;	
  outbo9 : BOOL ;	
  outin10 : INT ;	
END_VAR
VAR
  statdi18 : DINT ;	
  statch19 : CHAR ;	
  statti20 : TIME ;	
  statbo21 : BOOL ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpin11 : INT ;	
  tmpdi12 : DINT ;	
  tmpre13 : REAL ;	
  tmpdw14 : DWORD ;	
  tmpch15 : CHAR ;	
  tmpbo16 : BOOL ;	
  tmpin17 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB31021
VAR_INPUT
  indi1 : DINT;
  inre2 : REAL;
  indw3 : DWORD;
  inby4 : BYTE;
  inch5 : CHAR;
  inin6 : INT;
  inbo22 : BOOL;
  inwo23 : WORD;
  inti24 : TIME;
END_VAR
VAR_OUTPUT
  outre7 : REAL;
  outby8 : BYTE;
  outbo9 : BOOL;
  outin10 : INT;
END_VAR
VAR
  statdi18 : DINT;
  statch19 : CHAR;
  statti20 : TIME;
  statbo21 : BOOL;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpin11 : INT;
  tmpdi12 : DINT;
  tmpre13 : REAL;
  tmpdw14 : DWORD;
  tmpch15 : CHAR;
  tmpbo16 : BOOL;
  tmpin17 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  arrv : ARRAY[1..4] OF INT;
END_VAR
BEGIN
  tmpdires := TIME_TO_DINT(DINT_TO_DATE(tmpdires - 1000) - DINT_TO_DATE(1 / tmpdi12));
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `tmpdires := TIME_TO_DINT(DINT_TO_DATE(INT_TO_DINT(kidx)) - DINT_TO_DATE(outdi7 - DINT#70000));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 31082,
        code: "68 1d 68 2c 41 61 00 2e 7e 62 00 16 68 1e fb c3 00 18 70 02 7e 66 00 30 70 02 38 03 00 01 11 70 60 09 7e 62 00 30 70 02 60 09 38 07 05 26 5c 00 60 0a 7e 67 00 18 68 2c 65 00",
        ssb: "01 00 00 46 00 00 00 01 01 05 01 08 01 02 01 01 01 07 01 04 01 06 01 03 01 0b 01 01 02 07 02 08 02 04 02 06 02 03 02 01 05 05 05 07 05 08 05 06 05 02 05 0b 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05 11 05 03 06 05 03 05 04 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inin2 : INT ;	
  inre3 : REAL ;	
  inby4 : BYTE ;	
  inbo5 : BOOL ;	
  indi19 : DINT ;	
  inwo20 : WORD ;	
  indw21 : DWORD ;	
  inch22 : CHAR ;	
  inti23 : TIME ;	
END_VAR
VAR_OUTPUT
  outbo6 : BOOL ;	
  outdi7 : DINT ;	
  outre8 : REAL ;	
  outwo9 : WORD ;	
  outdw10 : DWORD ;	
  outch11 : CHAR ;	
END_VAR
VAR_TEMP
  tmpbo12 : BOOL ;	
  tmpin13 : INT ;	
  tmpdi14 : DINT ;	
  tmpre15 : REAL ;	
  tmpdw16 : DWORD ;	
  tmpby17 : BYTE ;	
  tmpti18 : TIME ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
  rec : STRUCT 	
   mdword : DWORD ;	
   mchar : CHAR ;	
   mword : WORD ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"FUNCTION FC31082 : VOID
VAR_INPUT
  inbo1 : BOOL;
  inin2 : INT;
  inre3 : REAL;
  inby4 : BYTE;
  inbo5 : BOOL;
  indi19 : DINT;
  inwo20 : WORD;
  indw21 : DWORD;
  inch22 : CHAR;
  inti23 : TIME;
END_VAR
VAR_OUTPUT
  outbo6 : BOOL;
  outdi7 : DINT;
  outre8 : REAL;
  outwo9 : WORD;
  outdw10 : DWORD;
  outch11 : CHAR;
END_VAR
VAR_TEMP
  tmpbo12 : BOOL;
  tmpin13 : INT;
  tmpdi14 : DINT;
  tmpre15 : REAL;
  tmpdw16 : DWORD;
  tmpby17 : BYTE;
  tmpti18 : TIME;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  arrv : ARRAY[1..4] OF INT;
  rec : STRUCT
    mdword : DWORD;
    mchar : CHAR;
    mword : WORD;
  END_STRUCT;
END_VAR
BEGIN
  tmpdires := TIME_TO_DINT(DINT_TO_DATE(INT_TO_DINT(kidx)) - DINT_TO_DATE(outdi7 - 70000));
END_FUNCTION
"#,
    },
    Case {
        number: 31013,
        code: "68 1d 68 2c 41 61 00 14 be 5b 00 20 68 2e 68 36 ff ff 00 00 70 02 ff 88 00 05 68 1c 41 61 00 14 68 1c 00 61 00 14 68 2c 7e 63 00 0e 70 02 7e 66 00 16 70 02 68 2e 68 36 ff ff 00 00 70 02 ff 88 00 05 68 1c 41 61 00 14 68 1c 00 61 00 14 68 2c 7e 62 00 16 70 02 60 09 38 07 05 26 5c 00 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 02 68 1c 00 61 00 14 68 2c 68 2c 65 00",
        ssb: "01 00 00 43 00 00 00 01 01 05 01 07 01 05 01 08 01 04 01 06 01 0b 01 05 02 08 02 06 02 01 02 05 02 05 04 04 04 05 04 15 22 4e 11 04 03 05 01 05 02 05 04 10 04 01 01 00 04 00 05 04 01 05 07 05 08 05 01 05 05 05 07 05 05 05",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inin2 : INT ;	
  indi3 : DINT ;	
  inin4 : INT ;	
  inre17 : REAL ;	
  inwo18 : WORD ;	
  indw19 : DWORD ;	
  inti20 : TIME ;	
END_VAR
VAR_OUTPUT
  outin5 : INT ;	
  outre6 : REAL ;	
  outdw7 : DWORD ;	
  outbo8 : BOOL ;	
  outin9 : INT ;	
END_VAR
VAR
  statin14 : INT ;	
  statwo15 : WORD ;	
  statin16 : INT ;	
  inst : FB 20002;	
  zarr : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
VAR_TEMP
  tmpbo10 : BOOL ;	
  tmpdi11 : DINT ;	
  tmpre12 : REAL ;	
  tmpbo13 : BOOL ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB31013
VAR_INPUT
  inbo1 : BOOL;
  inin2 : INT;
  indi3 : DINT;
  inin4 : INT;
  inre17 : REAL;
  inwo18 : WORD;
  indw19 : DWORD;
  inti20 : TIME;
END_VAR
VAR_OUTPUT
  outin5 : INT;
  outre6 : REAL;
  outdw7 : DWORD;
  outbo8 : BOOL;
  outin9 : INT;
END_VAR
VAR
  statin14 : INT;
  statwo15 : WORD;
  statin16 : INT;
  inst : FB20002;
  zarr : ARRAY[1..4] OF INT;
END_VAR
VAR_TEMP
  tmpbo10 : BOOL;
  tmpdi11 : DINT;
  tmpre12 : REAL;
  tmpbo13 : BOOL;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  tmpdi11 := TIME_TO_DINT(DINT_TO_DATE(indi3) - DINT_TO_DATE(tmpdires));
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `tmpdires := TIME_TO_DINT(DINT_TO_DATE(indi3) - DINT_TO_DATE(DINT#70000 + outdi8));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 31107,
        code: "68 1d 68 2c 41 61 00 16 fb c3 00 06 68 2e 68 36 ff ff 00 00 70 02 ff 88 00 05 68 1c 41 61 00 16 68 1c 00 61 00 16 68 2c 38 03 00 01 11 70 70 02 7e 66 00 18 70 02 fb c3 00 18 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 16 68 2e 68 36 ff ff 00 00 70 02 ff 88 00 05 68 1c 41 61 00 16 68 1c 00 61 00 16 68 2c 7e 62 00 18 70 02 60 09 38 07 05 26 5c 00 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 16 7e 67 00 10 68 1c 00 61 00 16 68 2c 68 2c 65 00",
        ssb: "01 00 00 32 00 00 00 01 01 05 01 07 01 06 01 02 01 01 01 05 01 08 01 04 01 03 01 0b 01 07 02 08 02 06 02 02 02 0b 02 01 02 05 02 07 05 06 05 02 05 0b 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inin2 : INT ;	
  indi3 : DINT ;	
  indw4 : DWORD ;	
  inby5 : BYTE ;	
  inbo6 : BOOL ;	
  inin7 : INT ;	
  inre19 : REAL ;	
  inwo20 : WORD ;	
  inch21 : CHAR ;	
  inti22 : TIME ;	
END_VAR
VAR_OUTPUT
  outdi8 : DINT ;	
  outre9 : REAL ;	
  outdw10 : DWORD ;	
  outby11 : BYTE ;	
  outti12 : TIME ;	
  outbo13 : BOOL ;	
  outin14 : INT ;	
END_VAR
VAR_TEMP
  tmpdi15 : DINT ;	
  tmpdw16 : DWORD ;	
  tmpby17 : BYTE ;	
  tmpti18 : TIME ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC31107 : VOID
VAR_INPUT
  inbo1 : BOOL;
  inin2 : INT;
  indi3 : DINT;
  indw4 : DWORD;
  inby5 : BYTE;
  inbo6 : BOOL;
  inin7 : INT;
  inre19 : REAL;
  inwo20 : WORD;
  inch21 : CHAR;
  inti22 : TIME;
END_VAR
VAR_OUTPUT
  outdi8 : DINT;
  outre9 : REAL;
  outdw10 : DWORD;
  outby11 : BYTE;
  outti12 : TIME;
  outbo13 : BOOL;
  outin14 : INT;
END_VAR
VAR_TEMP
  tmpdi15 : DINT;
  tmpdw16 : DWORD;
  tmpby17 : BYTE;
  tmpti18 : TIME;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  tmpdires := TIME_TO_DINT(DINT_TO_DATE(indi3) - DINT_TO_DATE(70000 + outdi8));
END_FUNCTION
"#,
    },
    Case {
        number: 31070,
        code: "68 1d 68 2c 41 61 00 28 7e 63 00 04 68 2e 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 28 68 2e 68 36 ff ff 00 00 70 02 ff 88 00 05 68 1c 41 61 00 28 68 1c 00 61 00 28 68 2c be 5b 00 d0 70 02 7e 66 00 2a 70 02 68 2e 68 36 ff ff 00 00 70 02 ff 88 00 05 68 1c 41 61 00 28 68 1c 00 61 00 28 68 2c 7e 62 00 2a 70 02 60 09 38 07 05 26 5c 00 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 28 7e 67 00 04 68 1c 00 61 00 28 68 2c 68 2c 65 00",
        ssb: "01 00 00 53 00 00 00 01 01 05 01 07 01 08 01 04 01 06 01 05 01 0b 01 05 02 07 02 06 02 0b 02 05 02 01 04 05 04 08 04 06 04 01 04 05 04 10 04 01 01 00 04 00 05 04 01 05 05 05 07 05 08 05 04 05 05 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05 11 05 03 08 05 05 05 04 05",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inin2 : INT ;	
  indi3 : DINT ;	
  inre4 : REAL ;	
  inwo5 : WORD ;	
  indw6 : DWORD ;	
  inin7 : INT ;	
  inti25 : TIME ;	
END_VAR
VAR_OUTPUT
  outin8 : INT ;	
  outdi9 : DINT ;	
  outdw10 : DWORD ;	
  outti11 : TIME ;	
  outin12 : INT ;	
END_VAR
VAR
  statbo19 : BOOL ;	
  statin20 : INT ;	
  statre21 : REAL ;	
  statdw22 : DWORD ;	
  statbo23 : BOOL ;	
  statin24 : INT ;	
  zarr : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
VAR_TEMP
  tmpbo13 : BOOL ;	
  tmpin14 : INT ;	
  tmpdi15 : DINT ;	
  tmpre16 : REAL ;	
  tmpwo17 : WORD ;	
  tmpin18 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
  rec : STRUCT 	
   mreal : REAL ;	
   mint : INT ;	
   mword : WORD ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB31070
VAR_INPUT
  inbo1 : BOOL;
  inin2 : INT;
  indi3 : DINT;
  inre4 : REAL;
  inwo5 : WORD;
  indw6 : DWORD;
  inin7 : INT;
  inti25 : TIME;
END_VAR
VAR_OUTPUT
  outin8 : INT;
  outdi9 : DINT;
  outdw10 : DWORD;
  outti11 : TIME;
  outin12 : INT;
END_VAR
VAR
  statbo19 : BOOL;
  statin20 : INT;
  statre21 : REAL;
  statdw22 : DWORD;
  statbo23 : BOOL;
  statin24 : INT;
  zarr : ARRAY[1..4] OF INT;
END_VAR
VAR_TEMP
  tmpbo13 : BOOL;
  tmpin14 : INT;
  tmpdi15 : DINT;
  tmpre16 : REAL;
  tmpwo17 : WORD;
  tmpin18 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  arrv : ARRAY[1..4] OF INT;
  rec : STRUCT
    mreal : REAL;
    mint : INT;
    mword : WORD;
  END_STRUCT;
END_VAR
BEGIN
  tmpdi15 := TIME_TO_DINT(DINT_TO_DATE(tmpdi15 + tmpdi15) - DINT_TO_DATE(outdi9));
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 31059,
        code: "68 1d 68 2c 41 61 00 2c 7e 63 00 02 68 07 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 2c 68 2e 68 36 ff ff 00 00 70 02 ff 88 00 05 68 1c 41 61 00 2c 68 1c 00 61 00 2c 68 2c 7e 63 00 14 70 02 7e 66 00 2e 70 02 68 2e 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 2c 68 2e 68 36 ff ff 00 00 70 02 ff 88 00 05 68 1c 41 61 00 2c 68 1c 00 61 00 2c 68 2c 7e 62 00 2e 70 02 60 09 38 07 05 26 5c 00 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 2c 68 1c 00 61 00 2c 68 2c 7e 67 00 22 68 2c 65 00",
        ssb: "01 00 00 3e 00 00 00 05 01 07 01 08 01 06 01 01 01 04 01 02 01 03 01 01 02 07 02 06 02 03 02 01 02 01 05 07 05 08 05 04 05 06 05 05 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05 11 05 03 07 05 06 05 02 05 00",
        declarations: r#"
VAR_INPUT
  inin1 : INT ;	
  indi2 : DINT ;	
  inre3 : REAL ;	
  indw4 : DWORD ;	
  inbo5 : BOOL ;	
  inwo17 : WORD ;	
  inby18 : BYTE ;	
  inch19 : CHAR ;	
END_VAR
VAR_OUTPUT
  outbo6 : BOOL ;	
  outdi7 : DINT ;	
  outdw8 : DWORD ;	
  outch9 : CHAR ;	
  outbo10 : BOOL ;	
END_VAR
VAR_TEMP
  tmpbo11 : BOOL ;	
  tmpdi12 : DINT ;	
  tmpre13 : REAL ;	
  tmpwo14 : WORD ;	
  tmpdw15 : DWORD ;	
  tmpin16 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
  rec : STRUCT 	
   mdint : DINT ;	
   mdword : DWORD ;	
   mbyte : BYTE ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC31059 : VOID
VAR_INPUT
  inin1 : INT;
  indi2 : DINT;
  inre3 : REAL;
  indw4 : DWORD;
  inbo5 : BOOL;
  inwo17 : WORD;
  inby18 : BYTE;
  inch19 : CHAR;
END_VAR
VAR_OUTPUT
  outbo6 : BOOL;
  outdi7 : DINT;
  outdw8 : DWORD;
  outch9 : CHAR;
  outbo10 : BOOL;
END_VAR
VAR_TEMP
  tmpbo11 : BOOL;
  tmpdi12 : DINT;
  tmpre13 : REAL;
  tmpwo14 : WORD;
  tmpdw15 : DWORD;
  tmpin16 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  arrv : ARRAY[1..4] OF INT;
  rec : STRUCT
    mdint : DINT;
    mdword : DWORD;
    mbyte : BYTE;
  END_STRUCT;
END_VAR
BEGIN
  rec.mdint := TIME_TO_DINT(DINT_TO_DATE(-tmpdi12) - DINT_TO_DATE(tmpdires * tmpdires));
END_FUNCTION
"#,
    },
];
