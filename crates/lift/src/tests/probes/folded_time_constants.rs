//! A TIME the source made from a DINT takes no code, so the copy of the flag
//! its function made is all the code keeps of it, and a `L T#5MS` is that
//! function's fold: `oxt := DINT_TO_TIME(ixd) + DINT_TO_TIME(DINT#5)` at
//! `Scl_SetOKFlag:='y'` is `..; L T#5MS; +D; SAVE`, where a bare TIME literal
//! copies nothing and lifts as it stands, and `Scl_CreateDebugInfo` changes
//! none of it (FC14816 against FC14818). Without the rule the constant names
//! no function and the block is refused `FoldedFunction` (oracle lift678
//! FC14817, the run's FC14816/FC14818; the pairwise fuzzer, seed 1076's
//! FC20216, `DINT_TO_TIME(DINT#0 / outdi9)`; seed 75's FC20034 is the
//! contrast: its `tmpti19 := T#1S` writes no function, only the literal's own
//! copy, and the rule reads it as DINT_TO_TIME(1000) too, the same value). The
//! millis of the literal are the DINT the function took, so `DINT_TO_TIME(0)`
//! and `DINT_TO_TIME(DINT#5)` are the spellings the code gives back. Generated
//! by gen_tests.py from oracle runs fz1121s1071, lift678.

use crate::tests::Case;

pub(in crate::tests) const FOLDED_TIME_FCS: &[Case] = &[
    // The source writes `oxt := DINT_TO_TIME(ixd) + DINT_TO_TIME(DINT#5);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14817,
        code: "68 1d 68 2c 68 1d 41 62 00 0e fb c3 00 06 7e 67 00 10 00 62 00 0e 68 2c 68 1c 00 62 00 0e 68 2c 7e 63 00 10 38 09 00 00 00 05 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 62 00 0e fb c7 00 22 68 1c 00 62 00 0e 68 2c 65 00",
        ssb: "01 00 00 40 00 00 00 05 01 05 01 07 01 07 01 07 01 08 01 04 01 04 01 03 01 0b 01 01 01 01 01 02 02 05 02 05 02 07 02 0b 02 0a 02 03 02 04 02 06 02 01 02 11 05 02 05 05 07 05 10 05 01 01 00 03 00 02 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  ixi : INT ;	
  iyi : INT ;	
  ixd : DINT ;	
  iyd : DINT ;	
  izd : DINT ;	
  ixr : REAL ;	
  ixw : WORD ;	
  iyw : WORD ;	
  ixc : CHAR ;	
  ixt : TIME ;	
  xa : BOOL ;	
  xb : BOOL ;	
END_VAR
VAR_OUTPUT
  oxb : BYTE ;	
  oxi : INT ;	
  oyi : INT ;	
  oxd : DINT ;	
  oxt : TIME ;	
  oxtd : TIME_OF_DAY ;	
  oxc : CHAR ;	
  oxw : WORD ;	
  oxdw : DWORD ;	
  oxbo : BOOL ;	
END_VAR
VAR_TEMP
  rec : STRUCT 	
   mint : INT ;	
   mdint : DINT ;	
  END_STRUCT ;	
  arb : ARRAY  [1 .. 3 ] OF BYTE ;	
  txd : DINT ;	
  txb : BOOL ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14817 : VOID
VAR_INPUT
  ixi : INT;
  iyi : INT;
  ixd : DINT;
  iyd : DINT;
  izd : DINT;
  ixr : REAL;
  ixw : WORD;
  iyw : WORD;
  ixc : CHAR;
  ixt : TIME;
  xa : BOOL;
  xb : BOOL;
END_VAR
VAR_OUTPUT
  oxb : BYTE;
  oxi : INT;
  oyi : INT;
  oxd : DINT;
  oxt : TIME;
  oxtd : TIME_OF_DAY;
  oxc : CHAR;
  oxw : WORD;
  oxdw : DWORD;
  oxbo : BOOL;
END_VAR
VAR_TEMP
  rec : STRUCT
    mint : INT;
    mdint : DINT;
  END_STRUCT;
  arb : ARRAY[1..3] OF BYTE;
  txd : DINT;
  txb : BOOL;
END_VAR
BEGIN
  oxt := DINT_TO_TIME(ixd) + DINT_TO_TIME(5);
END_FUNCTION
"#,
    },
    // The source writes `IF NOT (outbo14 & outbo14) THEN tmpbo20 := tmpre18 = (0.0 + outre10); IF outbo14 AND outbo14 THEN outti13 := DINT_TO_TIME(DINT#0 / outdi9); arrv[kidx] := DINT_TO_INT(DINT#70000 * tmpdi17); outre10 := (inre2 - tmpre18) + INT_TO_REAL(kidx);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 20216,
        code: "68 1d 68 2c 41 61 00 1e fb 80 00 22 68 2d ff b8 00 27 7e 62 00 0e 68 1e 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1e 38 03 00 00 00 10 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1e fe 04 be 62 00 b0 7e 66 00 14 68 1c fb 80 00 10 fb 92 00 22 70 0b 00 53 68 1c fb 80 00 10 00 60 00 0c ff b8 00 08 7e 62 00 14 fb c6 00 16 70 0b 00 46 7e 63 00 06 fb c3 00 1a 31 80 41 60 00 0c 30 03 00 04 7e 66 00 0e 7e 62 00 0e 30 03 00 01 21 a0 ff b8 00 34 fb c3 00 14 00 61 00 1e 68 2c 7e 63 00 02 70 02 7e 67 00 20 70 02 fb c3 00 18 60 01 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1e 7e 63 00 20 70 02 60 0e ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1e fb c7 00 18 7e 62 00 0e 30 03 ff ff 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1e 7e 66 00 0e 70 0b ff c9 30 03 00 01 7e 66 00 0e 7e 62 00 0e 30 03 00 05 21 c0 ff b8 00 1c fb 80 00 22 ff b8 00 04 70 0b 00 16 fb c3 00 20 fb c7 00 20 7e 62 00 0e 30 03 00 01 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1e 7e 66 00 0e 70 0b ff e1 30 03 00 05 7e 66 00 0e 7e 62 00 0e 30 03 00 01 21 a0 ff b8 00 26 00 61 00 1e 68 2c 38 09 00 00 00 00 fb c7 00 20 fb c1 00 1e 28 01 21 80 ff b8 00 04 70 0b 00 16 fb c3 00 14 fb c7 00 20 7e 62 00 0e 30 03 ff ff 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1e 7e 66 00 0e 70 0b ff d7 68 1c fb 80 00 10 ff b8 00 08 00 60 00 0c 41 60 00 00 70 0b 00 61 7e 62 00 0e 68 1e 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1e 38 03 00 00 00 10 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1e 38 03 00 01 11 70 70 02 7e 67 00 20 70 02 7e 63 00 02 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1e 68 2e 68 36 ff ff 80 00 ff 88 00 0a 68 56 ff ff 80 00 ff 88 00 05 68 1c 41 61 00 1e 70 02 68 1c 00 61 00 1e 68 2c fe 63 00 20 be 66 00 b0 fb c3 00 04 7e 63 00 06 60 0b ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1e 7e 62 00 0e 68 1e 68 06 68 1c 00 61 00 1e 68 2c 60 0f ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1e fb c7 00 1a fb c2 00 0e 7e 66 00 18 7e 62 00 0e 68 1e 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1e 38 03 00 00 00 10 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1e 7e 62 00 0e 68 1e 70 02 7e 67 00 20 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1e 38 03 00 00 00 10 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 1e fe 04 be 62 00 b0 68 2e 68 34 ff 00 70 02 ff 88 00 05 68 1c 41 61 00 1e 68 34 00 ff 68 1c 00 61 00 1e 68 2c 68 2c fe 63 00 20 be 66 00 b0 68 2c 65 00",
        ssb: "01 00 00 3d 00 00 00 05 01 08 01 04 01 06 01 02 01 03 01 05 01 01 01 07 01 0b 01 05 02 07 02 08 02 04 02 02 02 0b 02 01 02 05 02 01 05 07 05 08 05 04 05 01 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05",
        declarations: r#"
VAR_INPUT
  inin1 : INT ;	
  inre2 : REAL ;	
  inwo3 : WORD ;	
  indw4 : DWORD ;	
  inby5 : BYTE ;	
  inch6 : CHAR ;	
  inin7 : INT ;	
  inbo21 : BOOL ;	
  indi22 : DINT ;	
  inti23 : TIME ;	
END_VAR
VAR_OUTPUT
  outin8 : INT ;	
  outdi9 : DINT ;	
  outre10 : REAL ;	
  outwo11 : WORD ;	
  outby12 : BYTE ;	
  outti13 : TIME ;	
  outbo14 : BOOL ;	
  outin15 : INT ;	
END_VAR
VAR_TEMP
  tmpbo16 : BOOL ;	
  tmpdi17 : DINT ;	
  tmpre18 : REAL ;	
  tmpwo19 : WORD ;	
  tmpbo20 : BOOL ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC20216 : VOID
VAR_INPUT
  inin1 : INT;
  inre2 : REAL;
  inwo3 : WORD;
  indw4 : DWORD;
  inby5 : BYTE;
  inch6 : CHAR;
  inin7 : INT;
  inbo21 : BOOL;
  indi22 : DINT;
  inti23 : TIME;
END_VAR
VAR_OUTPUT
  outin8 : INT;
  outdi9 : DINT;
  outre10 : REAL;
  outwo11 : WORD;
  outby12 : BYTE;
  outti13 : TIME;
  outbo14 : BOOL;
  outin15 : INT;
END_VAR
VAR_TEMP
  tmpbo16 : BOOL;
  tmpdi17 : DINT;
  tmpre18 : REAL;
  tmpwo19 : WORD;
  tmpbo20 : BOOL;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  arrv : ARRAY[1..4] OF INT;
END_VAR
BEGIN
  IF NOT outbo14 THEN
    tmpinres := arrv[kidx];
    outbo14 := inbo21;
  ELSIF inbo21 AND tmpbo20 THEN
    outin8 := tmpinres;
  ELSE
    tmpbo20 := tmpre18 = outre10;
    FOR kidx := 4 TO 1 BY -1 DO
      outdi9 := TIME_TO_DINT(inti23) / (tmpdi17 MOD outdi9);
    END_FOR;
  END_IF;
  FOR kidx := 1 TO 5 DO
    IF outbo14 THEN
      EXIT;
    END_IF;
    outti13 := outti13;
  END_FOR;
  FOR kidx := 5 TO 1 BY -1 DO
    outti13 := DINT_TO_TIME(0);
    IF outby12 = B#16#1 THEN
      EXIT;
    END_IF;
    outti13 := inti23;
  END_FOR;
  IF inbo21 THEN
    tmpbo16 := tmpbo20;
  ELSE
    arrv[kidx] := DINT_TO_INT(70000 * tmpdi17);
    outre10 := inre2 - tmpre18 + INT_TO_REAL(kidx);
  END_IF;
  arrv[2] := inin7;
  arrv[kidx] := CHAR_TO_INT(INT_TO_CHAR(arrv[kidx]));
END_FUNCTION
"#,
    },
];

pub(in crate::tests) const FOLDED_TIME_WITHOUT_THE_OPTION: &[Case] = &[
    // The source writes `oxt := DINT_TO_TIME(ixd) + DINT_TO_TIME(DINT#5);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14816,
        code: "68 1d 68 2c 68 1d 41 62 00 0e fb c3 00 06 7e 67 00 10 7e 63 00 10 38 09 00 00 00 05 60 0d fb c7 00 22 00 62 00 0e 68 2c 65 00",
        ssb: "01 00 00 40 00 00 00 05 01 05 01 07 01 07 01 07 01 08 01 04 01 04 01 03 01 0b 01 01 01 01 01 02 02 05 02 05 02 07 02 0b 02 0a 02 03 02 04 02 06 02 01 02 11 05 02 05 05 07 05 10 05 01 01 00 03 00 02 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  ixi : INT ;	
  iyi : INT ;	
  ixd : DINT ;	
  iyd : DINT ;	
  izd : DINT ;	
  ixr : REAL ;	
  ixw : WORD ;	
  iyw : WORD ;	
  ixc : CHAR ;	
  ixt : TIME ;	
  xa : BOOL ;	
  xb : BOOL ;	
END_VAR
VAR_OUTPUT
  oxb : BYTE ;	
  oxi : INT ;	
  oyi : INT ;	
  oxd : DINT ;	
  oxt : TIME ;	
  oxtd : TIME_OF_DAY ;	
  oxc : CHAR ;	
  oxw : WORD ;	
  oxdw : DWORD ;	
  oxbo : BOOL ;	
END_VAR
VAR_TEMP
  rec : STRUCT 	
   mint : INT ;	
   mdint : DINT ;	
  END_STRUCT ;	
  arb : ARRAY  [1 .. 3 ] OF BYTE ;	
  txd : DINT ;	
  txb : BOOL ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14816 : VOID
VAR_INPUT
  ixi : INT;
  iyi : INT;
  ixd : DINT;
  iyd : DINT;
  izd : DINT;
  ixr : REAL;
  ixw : WORD;
  iyw : WORD;
  ixc : CHAR;
  ixt : TIME;
  xa : BOOL;
  xb : BOOL;
END_VAR
VAR_OUTPUT
  oxb : BYTE;
  oxi : INT;
  oyi : INT;
  oxd : DINT;
  oxt : TIME;
  oxtd : TIME_OF_DAY;
  oxc : CHAR;
  oxw : WORD;
  oxdw : DWORD;
  oxbo : BOOL;
END_VAR
VAR_TEMP
  rec : STRUCT
    mint : INT;
    mdint : DINT;
  END_STRUCT;
  arb : ARRAY[1..3] OF BYTE;
  txd : DINT;
  txb : BOOL;
END_VAR
BEGIN
  oxt := DINT_TO_TIME(ixd) + T#5MS;
END_FUNCTION
"#,
    },
    // The source writes `oxt := DINT_TO_TIME(ixd) + DINT_TO_TIME(DINT#5);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14818,
        code: "68 1d 68 2c 68 1d 41 62 00 0e fb c3 00 06 7e 67 00 10 7e 63 00 10 38 09 00 00 00 05 60 0d fb c7 00 22 00 62 00 0e 68 2c 65 00",
        ssb: "01 00 00 40 00 00 00 05 01 05 01 07 01 07 01 07 01 08 01 04 01 04 01 03 01 0b 01 01 01 01 01 02 02 05 02 05 02 07 02 0b 02 0a 02 03 02 04 02 06 02 01 02 11 05 02 05 05 07 05 10 05 01 01 00 03 00 02 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  ixi : INT ;	
  iyi : INT ;	
  ixd : DINT ;	
  iyd : DINT ;	
  izd : DINT ;	
  ixr : REAL ;	
  ixw : WORD ;	
  iyw : WORD ;	
  ixc : CHAR ;	
  ixt : TIME ;	
  xa : BOOL ;	
  xb : BOOL ;	
END_VAR
VAR_OUTPUT
  oxb : BYTE ;	
  oxi : INT ;	
  oyi : INT ;	
  oxd : DINT ;	
  oxt : TIME ;	
  oxtd : TIME_OF_DAY ;	
  oxc : CHAR ;	
  oxw : WORD ;	
  oxdw : DWORD ;	
  oxbo : BOOL ;	
END_VAR
VAR_TEMP
  rec : STRUCT 	
   mint : INT ;	
   mdint : DINT ;	
  END_STRUCT ;	
  arb : ARRAY  [1 .. 3 ] OF BYTE ;	
  txd : DINT ;	
  txb : BOOL ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14818 : VOID
VAR_INPUT
  ixi : INT;
  iyi : INT;
  ixd : DINT;
  iyd : DINT;
  izd : DINT;
  ixr : REAL;
  ixw : WORD;
  iyw : WORD;
  ixc : CHAR;
  ixt : TIME;
  xa : BOOL;
  xb : BOOL;
END_VAR
VAR_OUTPUT
  oxb : BYTE;
  oxi : INT;
  oyi : INT;
  oxd : DINT;
  oxt : TIME;
  oxtd : TIME_OF_DAY;
  oxc : CHAR;
  oxw : WORD;
  oxdw : DWORD;
  oxbo : BOOL;
END_VAR
VAR_TEMP
  rec : STRUCT
    mint : INT;
    mdint : DINT;
  END_STRUCT;
  arb : ARRAY[1..3] OF BYTE;
  txd : DINT;
  txb : BOOL;
END_VAR
BEGIN
  oxt := DINT_TO_TIME(ixd) + T#5MS;
END_FUNCTION
"#,
    },
];
