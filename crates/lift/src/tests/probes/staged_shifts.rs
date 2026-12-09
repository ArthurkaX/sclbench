//! Scl_SetOKFlag without optimization: a shift ends at its own label and
//! stages its word there, `I009: T LW 10; CLR; A L 8.1; SAVE; L LW 10; T
//! DB1450.DBW 0`, so the copy of the flag after it is the shift's. Generated
//! by gen_tests.py from oracle runs lift646.

use crate::tests::{Case, DbCase};

pub(in crate::tests) const STAGED_SHIFT_DBS: &[DbCase] = &[DbCase {
    number: 1450,
    ssb: "05 aa 05 09 00 00 00 11 04 03 04 04 07 04 01 04",
    image: "00 00 00 00 00 00 00 00",
    names: &["gword", "gdint", "gbool"],
}];

pub(in crate::tests) const STAGED_SHIFT_FBS: &[Case] = &[
    // The source writes `sd := ROUND(100.0) * (DINT#3 - e);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 1461,
        code: "68 1d 68 2c 68 1d 41 61 00 08 30 03 00 03 be 5a 00 e0 fe 04 70 02 38 07 00 00 00 00 21 40 ff f8 00 13 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 0a 38 07 00 00 00 00 70 0b 00 05 68 1c 41 61 00 08 7e 66 00 0a 68 1c 00 61 00 08 68 2c 7e 62 00 0a fb 78 05 aa 7e 46 00 00 68 1c 00 61 00 08 68 2c 38 03 00 00 00 03 be 5b 00 60 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 08 7e 67 00 0a 38 03 00 00 00 64 7e 63 00 0a 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 08 be 5f 00 a0 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 1c 00 00 00 05 01 08 01 01 01 04 01 05 02 07 02 05 03 05 04 07 04 08 04 04 04 05 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  r : REAL ;	
  x : BOOL ;	
  w : WORD ;	
END_VAR
VAR_OUTPUT
  res : INT ;	
  e : DINT ;	
END_VAR
VAR_IN_OUT
  v : INT ;	
END_VAR
VAR
  st : INT ;	
  sd : DINT ;	
  sr : REAL ;	
  sw2 : WORD ;	
END_VAR
VAR_TEMP
  t : INT ;	
  tq : INT ;	
  d : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB1461
VAR_INPUT
  n : INT;
  r : REAL;
  x : BOOL;
  w : WORD;
END_VAR
VAR_OUTPUT
  res : INT;
  e : DINT;
END_VAR
VAR_IN_OUT
  v : INT;
END_VAR
VAR
  st : INT;
  sd : DINT;
  sr : REAL;
  sw2 : WORD;
END_VAR
VAR_TEMP
  t : INT;
  tq : INT;
  d : DINT;
END_VAR
BEGIN
  DB1450.gword := SHR(IN := sw2, N := 3);
  sd := 100 * (INT_TO_DINT(3) - e);
END_FUNCTION_BLOCK
"#,
    },
];

pub(in crate::tests) const STAGED_SHIFT_FCS: &[Case] = &[
    // The source writes `d := ROUND(100.0) * (DINT#3 - e);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 1462,
        code: "68 1d 68 2c 68 1d 41 61 00 08 30 03 00 03 fb c2 00 08 fe 04 70 02 38 07 00 00 00 00 21 40 ff f8 00 13 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 0a 38 07 00 00 00 00 70 0b 00 05 68 1c 41 61 00 08 7e 66 00 0a 68 1c 00 61 00 08 68 2c 7e 62 00 0a fb 78 05 aa 7e 46 00 00 68 1c 00 61 00 08 68 2c 38 03 00 00 00 03 fb c3 00 0c 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 08 7e 67 00 0a 38 03 00 00 00 64 7e 63 00 0a 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 08 7e 67 00 04 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 08 01 01 01 04 01 05 02 07 02 05 03 05 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  r : REAL ;	
  x : BOOL ;	
  w : WORD ;	
END_VAR
VAR_OUTPUT
  res : INT ;	
  e : DINT ;	
END_VAR
VAR_IN_OUT
  v : INT ;	
END_VAR
VAR_TEMP
  t : INT ;	
  tq : INT ;	
  d : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC1462 : VOID
VAR_INPUT
  n : INT;
  r : REAL;
  x : BOOL;
  w : WORD;
END_VAR
VAR_OUTPUT
  res : INT;
  e : DINT;
END_VAR
VAR_IN_OUT
  v : INT;
END_VAR
VAR_TEMP
  t : INT;
  tq : INT;
  d : DINT;
END_VAR
BEGIN
  DB1450.gword := SHR(IN := w, N := 3);
  d := 100 * (INT_TO_DINT(3) - e);
END_FUNCTION
"#,
    },
    // The source writes `d := ROUND(100.0) * (DINT#3 - e);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 1463,
        code: "68 1d 68 2c 68 1d 41 61 00 08 30 03 00 03 fb c2 00 08 fe 04 70 02 38 07 00 00 00 00 21 40 ff f8 00 13 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 12 70 0b 00 0a 38 07 00 00 00 00 70 0b 00 05 68 1c 41 61 00 08 68 36 00 00 ff ff 7e 66 00 0a 68 1c 00 61 00 08 68 2c 7e 62 00 0a fb 78 05 aa 7e 46 00 00 68 1c 00 61 00 08 68 2c 38 03 00 00 00 03 fb c3 00 0c 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 08 7e 67 00 0a 38 03 00 00 00 64 7e 63 00 0a 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 08 7e 67 00 04 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 08 01 01 01 04 01 05 02 07 02 05 03 05 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  r : REAL ;	
  x : BOOL ;	
  w : WORD ;	
END_VAR
VAR_OUTPUT
  res : INT ;	
  e : DINT ;	
END_VAR
VAR_IN_OUT
  v : INT ;	
END_VAR
VAR_TEMP
  t : INT ;	
  tq : INT ;	
  d : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC1463 : VOID
VAR_INPUT
  n : INT;
  r : REAL;
  x : BOOL;
  w : WORD;
END_VAR
VAR_OUTPUT
  res : INT;
  e : DINT;
END_VAR
VAR_IN_OUT
  v : INT;
END_VAR
VAR_TEMP
  t : INT;
  tq : INT;
  d : DINT;
END_VAR
BEGIN
  DB1450.gword := SHL(IN := w, N := 3);
  d := 100 * (INT_TO_DINT(3) - e);
END_FUNCTION
"#,
    },
    // The source writes `d := ROUND(100.0) * (DINT#3 - e);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 1464,
        code: "68 1d 68 2c 68 1d 41 61 00 08 30 03 00 03 fb c2 00 08 fe 04 70 02 38 07 00 00 00 00 21 40 ff f8 00 1d 70 02 38 07 00 00 00 10 60 01 38 07 00 00 00 00 39 80 ff f8 00 0f 70 02 fe 05 68 13 fe 04 38 07 00 00 00 10 70 02 68 23 fe 05 68 47 70 0b 00 08 fe 05 70 0b 00 05 68 1c 41 61 00 08 68 36 00 00 ff ff 7e 66 00 0a 68 1c 00 61 00 08 68 2c 7e 62 00 0a fb 78 05 aa 7e 46 00 00 68 1c 00 61 00 08 68 2c 38 03 00 00 00 03 fb c3 00 0c 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 08 7e 67 00 0a 38 03 00 00 00 64 7e 63 00 0a 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 08 7e 67 00 04 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 08 01 01 01 04 01 05 02 07 02 05 03 05 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  r : REAL ;	
  x : BOOL ;	
  w : WORD ;	
END_VAR
VAR_OUTPUT
  res : INT ;	
  e : DINT ;	
END_VAR
VAR_IN_OUT
  v : INT ;	
END_VAR
VAR_TEMP
  t : INT ;	
  tq : INT ;	
  d : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC1464 : VOID
VAR_INPUT
  n : INT;
  r : REAL;
  x : BOOL;
  w : WORD;
END_VAR
VAR_OUTPUT
  res : INT;
  e : DINT;
END_VAR
VAR_IN_OUT
  v : INT;
END_VAR
VAR_TEMP
  t : INT;
  tq : INT;
  d : DINT;
END_VAR
BEGIN
  DB1450.gword := ROL(IN := w, N := 3);
  d := 100 * (INT_TO_DINT(3) - e);
END_FUNCTION
"#,
    },
    // The source writes `d := ROUND(100.0) * (DINT#3 - e);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 1465,
        code: "68 1d 68 2c 41 61 00 08 30 03 00 03 fb c2 00 08 fe 04 70 02 38 07 00 00 00 00 21 40 ff f8 00 13 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 0a 38 07 00 00 00 00 70 0b 00 05 68 1c 41 61 00 08 68 1c 00 61 00 08 68 2c fb 78 05 aa 7e 46 00 00 68 2c 38 03 00 00 00 03 fb c3 00 0c 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 08 38 03 00 00 00 64 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 08 7e 67 00 04 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 08 01 01 01 04 01 05 02 07 02 05 03 05 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  r : REAL ;	
  x : BOOL ;	
  w : WORD ;	
END_VAR
VAR_OUTPUT
  res : INT ;	
  e : DINT ;	
END_VAR
VAR_IN_OUT
  v : INT ;	
END_VAR
VAR_TEMP
  t : INT ;	
  tq : INT ;	
  d : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC1465 : VOID
VAR_INPUT
  n : INT;
  r : REAL;
  x : BOOL;
  w : WORD;
END_VAR
VAR_OUTPUT
  res : INT;
  e : DINT;
END_VAR
VAR_IN_OUT
  v : INT;
END_VAR
VAR_TEMP
  t : INT;
  tq : INT;
  d : DINT;
END_VAR
BEGIN
  DB1450.gword := SHR(IN := w, N := 3);
  d := (INT_TO_DINT(3) - e) * 100;
END_FUNCTION
"#,
    },
    // The source writes `DB1450.gword := w AND 16#FF; d := ROUND(100.0) * (DINT#3 - e);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 1466,
        code: "68 1d 68 2c 68 1d 41 61 00 08 fb c2 00 08 30 07 00 ff 41 00 7e 66 00 0a 7e 62 00 0a fb 78 05 aa 7e 46 00 00 00 61 00 08 68 2c 38 03 00 00 00 03 fb c3 00 0c 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 08 7e 67 00 0a 38 03 00 00 00 64 7e 63 00 0a 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 08 7e 67 00 04 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 08 01 01 01 04 01 05 02 07 02 05 03 05 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  r : REAL ;	
  x : BOOL ;	
  w : WORD ;	
END_VAR
VAR_OUTPUT
  res : INT ;	
  e : DINT ;	
END_VAR
VAR_IN_OUT
  v : INT ;	
END_VAR
VAR_TEMP
  t : INT ;	
  tq : INT ;	
  d : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC1466 : VOID
VAR_INPUT
  n : INT;
  r : REAL;
  x : BOOL;
  w : WORD;
END_VAR
VAR_OUTPUT
  res : INT;
  e : DINT;
END_VAR
VAR_IN_OUT
  v : INT;
END_VAR
VAR_TEMP
  t : INT;
  tq : INT;
  d : DINT;
END_VAR
BEGIN
  DB1450.gword := w AND W#16#FF;
  d := 100 * (INT_TO_DINT(3) - e);
END_FUNCTION
"#,
    },
    // The source writes `d := DINT#3 - e;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 1467,
        code: "68 1d 68 2c 68 1d 41 61 00 08 30 03 00 03 fb c2 00 08 fe 04 70 02 38 07 00 00 00 00 21 40 ff f8 00 13 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 0a 38 07 00 00 00 00 70 0b 00 05 68 1c 41 61 00 08 7e 66 00 0a 68 1c 00 61 00 08 68 2c 7e 62 00 0a fb 78 05 aa 7e 46 00 00 38 03 00 00 00 03 fb c3 00 0c 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 08 7e 67 00 04 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 08 01 01 01 04 01 05 02 07 02 05 03 05 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  r : REAL ;	
  x : BOOL ;	
  w : WORD ;	
END_VAR
VAR_OUTPUT
  res : INT ;	
  e : DINT ;	
END_VAR
VAR_IN_OUT
  v : INT ;	
END_VAR
VAR_TEMP
  t : INT ;	
  tq : INT ;	
  d : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC1467 : VOID
VAR_INPUT
  n : INT;
  r : REAL;
  x : BOOL;
  w : WORD;
END_VAR
VAR_OUTPUT
  res : INT;
  e : DINT;
END_VAR
VAR_IN_OUT
  v : INT;
END_VAR
VAR_TEMP
  t : INT;
  tq : INT;
  d : DINT;
END_VAR
BEGIN
  DB1450.gword := SHR(IN := w, N := 3);
  d := 3 - e;
END_FUNCTION
"#,
    },
];
