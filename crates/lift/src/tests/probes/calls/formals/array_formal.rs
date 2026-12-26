//! ARRAY formals of FCs and IN_OUT STRUCTs and ARRAYs of FBs, reached through
//! their pointers by constant and variable subscripts, in FOR loops and
//! conditions; calls passing a block's ARRAYs and a DB's ARRAYs and STRUCTs to
//! FCs and to multi-instances and instance DBs of FBs; and the DBs. Generated
//! by gen_tests.py from oracle runs lift102, lift128, lift129h, lift130.

use crate::tests::{Case, DbCase};

pub(in crate::tests) const ARRAY_FORMAL: &[Case] = &[
    Case {
        number: 3430,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 00 00 00 10 60 0a fb cb 00 02 fe 04 70 02 7e 67 00 02 70 02 fb 02 00 00 7e 66 00 06 fb 68 00 06 fb 03 00 10 fe 04 fb 02 00 10 7e 67 00 06 fe 05 7e 63 00 02 60 0d fe 04 7e 63 00 06 fb 02 00 00 79 00 fb c6 00 06 68 2c 65 00",
        ssb: "01 00 00 0d 00 00 00 10 01 01 00 00 03 00 05 01 05 01 05 06",
        declarations: r#"
VAR_INPUT
  a : ARRAY  [0 .. 3 ] OF INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3430 : INT
VAR_INPUT
  a : ARRAY[0..3] OF INT;
  k : INT;
END_VAR
BEGIN
  FC3430 := a[1] + a[k];
END_FUNCTION
"#,
    },
    Case {
        number: 3431,
        code: "68 1d 68 2c 41 61 00 00 38 01 3f c0 00 00 fb cb 00 04 fe 04 70 02 fb 02 00 00 7e 66 00 02 70 02 fb 68 00 02 fb 03 00 10 fe 04 70 02 fb 07 00 20 fb c2 00 02 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 20 60 0a 38 01 40 20 00 00 7e 67 00 02 70 02 7e 67 00 06 70 02 fe 05 7e 63 00 06 60 0d fe 04 7e 63 00 02 fb 07 00 00 68 2c 65 00",
        ssb: "01 00 00 0b 00 00 00 05 01 10 02 01 01 00 04 00 08 02",
        declarations: r#"
VAR_INPUT
  k : INT ;	
END_VAR
VAR_OUTPUT
  o : ARRAY  [1 .. 4 ] OF REAL ;	
END_VAR
"#,
        source: r#"FUNCTION FC3431 : VOID
VAR_INPUT
  k : INT;
END_VAR
VAR_OUTPUT
  o : ARRAY[1..4] OF REAL;
END_VAR
BEGIN
  o[2] := 1.5;
  o[k] := 2.5;
END_FUNCTION
"#,
    },
    Case {
        number: 3432,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 00 00 00 10 60 0a fb c2 00 02 70 02 7e 67 00 02 70 02 30 03 00 01 79 00 68 1e 38 03 00 00 00 10 60 0a fb cb 00 04 fe 04 70 02 7e 67 00 06 70 02 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 02 00 00 fb cb 00 04 fe 04 70 02 fb 02 00 00 7e 66 00 06 70 02 fb 68 00 06 fb 03 00 10 fe 04 70 02 fb 02 00 00 49 00 7e 67 00 06 fe 05 7e 63 00 02 60 0d fe 04 7e 63 00 06 fb 06 00 00 fb c2 00 02 68 1e fb cb 00 06 fe 04 70 02 7e 67 00 02 70 02 fb 02 00 00 7e 66 00 06 fb 68 00 06 fb 03 00 10 fe 04 fb 10 00 02 68 2d fe 05 7e 63 00 02 60 0d fe 04 fb 10 00 00 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 02 fb 68 00 02 fb 03 00 10 fe 04 fb 22 00 03 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 10 03 01 00 00 07 00 04 03 10 03 01 00 00 0f 00 01 03 00",
        declarations: r#"
VAR_INPUT
  k : INT ;	
END_VAR
VAR_IN_OUT
  w : ARRAY  [0 .. 7 ] OF WORD ;	
  f : ARRAY  [0 .. 15 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC3432 : VOID
VAR_INPUT
  k : INT;
END_VAR
VAR_IN_OUT
  w : ARRAY[0..7] OF WORD;
  f : ARRAY[0..15] OF BOOL;
END_VAR
BEGIN
  w[k] := w[k + 1] OR w[0];
  f[3] := f[k] AND NOT f[2];
END_FUNCTION
"#,
    },
    Case {
        number: 3435,
        code: "68 1d 68 2c 41 61 00 1a 30 07 0d 6a 7e 66 00 1c 38 07 84 00 00 00 7e 67 00 1e 30 03 00 02 7e 66 00 22 fb 70 0d 66 70 0b 00 08 87 00 00 e0 87 00 01 10 87 00 00 c0 30 07 00 00 7e 66 00 1c 38 07 87 00 00 00 7e 67 00 1e fb 70 0d 66 70 0b 00 08 87 00 00 e0 87 00 00 c0 87 00 01 10 7e 62 00 18 7e 62 00 22 79 00 7e 66 00 18 30 07 00 00 7e 66 00 1c 38 07 87 00 00 40 7e 67 00 1e fb 70 0d 67 70 0b 00 06 87 00 00 c0 87 00 00 e0 30 03 00 01 7e 66 00 1c 30 07 0d 6a 7e 66 00 1e 38 07 84 00 00 40 7e 67 00 20 30 07 0d 6a 7e 66 00 24 38 07 84 00 00 c0 7e 67 00 26 fb 70 0d 68 70 0b 00 08 87 00 00 e0 87 00 00 f0 87 00 01 20 00 61 00 1a 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 10 05 01 00 00 03 00 05 05 10 05 01 01 00 04 00 08 05 05 05 00",
        declarations: r#"
VAR_TEMP
  t : ARRAY  [0 .. 3 ] OF INT ;	
  r : ARRAY  [1 .. 4 ] OF REAL ;	
  n : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3435 : VOID
VAR_TEMP
  t : ARRAY[0..3] OF INT;
  r : ARRAY[1..4] OF REAL;
  n : INT;
END_VAR
BEGIN
  n := FC3430(a := DB3434.arr, k := 2);
  n := n + FC3430(a := t, k := n);
  FC3431(k := n, o := r);
  FC3432(k := 1, w := DB3434.ws, f := DB3434.fs);
END_FUNCTION
"#,
    },
    Case {
        number: 3130,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 30 03 00 00 21 a0 fb c2 00 02 68 1e 38 03 00 00 00 01 60 09 fb cb 00 0c fe 04 70 02 7e 67 00 02 70 02 fb 02 00 00 7e 66 00 06 fb 68 00 06 fb 03 00 10 7e 63 00 02 60 0d fe 04 fb 10 00 00 ff b8 00 06 30 03 00 01 fb c6 00 0a 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 1c 00 00 00 05 01 05 01 01 01 01 02 05 02 10 03 01 01 00 10 00 01 03 10 03 01 00 00 07 00 05 03 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
  go : BOOL ;	
END_VAR
VAR_OUTPUT
  b : BOOL ;	
  n : INT ;	
END_VAR
VAR_IN_OUT
  t : ARRAY  [1 .. 16 ] OF BOOL ;	
  u : ARRAY  [0 .. 7 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3130 : VOID
VAR_INPUT
  i : INT;
  j : INT;
  go : BOOL;
END_VAR
VAR_OUTPUT
  b : BOOL;
  n : INT;
END_VAR
VAR_IN_OUT
  t : ARRAY[1..16] OF BOOL;
  u : ARRAY[0..7] OF INT;
END_VAR
BEGIN
  IF j >= 0 AND t[i] THEN
    n := 1;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 3131,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 00 00 00 01 60 09 fb cb 00 0c fe 04 70 02 7e 67 00 02 70 02 fb 02 00 00 7e 66 00 06 fb 68 00 06 fb 03 00 10 7e 63 00 02 60 0d fe 04 fb 10 00 00 fb 92 00 08 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 1c 00 00 00 05 01 05 01 01 01 01 02 05 02 10 03 01 01 00 10 00 01 03 10 03 01 00 00 07 00 05 03 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
  go : BOOL ;	
END_VAR
VAR_OUTPUT
  b : BOOL ;	
  n : INT ;	
END_VAR
VAR_IN_OUT
  t : ARRAY  [1 .. 16 ] OF BOOL ;	
  u : ARRAY  [0 .. 7 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3131 : VOID
VAR_INPUT
  i : INT;
  j : INT;
  go : BOOL;
END_VAR
VAR_OUTPUT
  b : BOOL;
  n : INT;
END_VAR
VAR_IN_OUT
  t : ARRAY[1..16] OF BOOL;
  u : ARRAY[0..7] OF INT;
END_VAR
BEGIN
  b := t[i];
END_FUNCTION
"#,
    },
    Case {
        number: 3132,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 00 00 00 01 60 09 fb 80 00 06 fb cb 00 0c fe 04 70 02 7e 67 00 02 70 02 fb 02 00 00 7e 66 00 06 fb 68 00 06 fb 03 00 10 7e 63 00 02 60 0d fe 04 fb 22 00 00 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 1c 00 00 00 05 01 05 01 01 01 01 02 05 02 10 03 01 01 00 10 00 01 03 10 03 01 00 00 07 00 05 03 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
  go : BOOL ;	
END_VAR
VAR_OUTPUT
  b : BOOL ;	
  n : INT ;	
END_VAR
VAR_IN_OUT
  t : ARRAY  [1 .. 16 ] OF BOOL ;	
  u : ARRAY  [0 .. 7 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3132 : VOID
VAR_INPUT
  i : INT;
  j : INT;
  go : BOOL;
END_VAR
VAR_OUTPUT
  b : BOOL;
  n : INT;
END_VAR
VAR_IN_OUT
  t : ARRAY[1..16] OF BOOL;
  u : ARRAY[0..7] OF INT;
END_VAR
BEGIN
  t[i] := go;
END_FUNCTION
"#,
    },
    Case {
        number: 3133,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 00 00 00 10 60 0a fb cb 00 0e fe 04 70 02 7e 67 00 02 70 02 fb 02 00 00 7e 66 00 06 fb 68 00 06 fb 03 00 10 7e 63 00 02 60 0d fe 04 fb 02 00 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 1c 00 00 00 05 01 05 01 01 01 01 02 05 02 10 03 01 01 00 10 00 01 03 10 03 01 00 00 07 00 05 03 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
  go : BOOL ;	
END_VAR
VAR_OUTPUT
  b : BOOL ;	
  n : INT ;	
END_VAR
VAR_IN_OUT
  t : ARRAY  [1 .. 16 ] OF BOOL ;	
  u : ARRAY  [0 .. 7 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3133 : VOID
VAR_INPUT
  i : INT;
  j : INT;
  go : BOOL;
END_VAR
VAR_OUTPUT
  b : BOOL;
  n : INT;
END_VAR
VAR_IN_OUT
  t : ARRAY[1..16] OF BOOL;
  u : ARRAY[0..7] OF INT;
END_VAR
BEGIN
  n := u[i];
END_FUNCTION
"#,
    },
    Case {
        number: 3134,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 00 00 00 10 60 0a fb c2 00 0a 7e 67 00 02 70 02 7e 67 00 06 70 02 fb cb 00 0e fe 04 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 7e 63 00 02 fb 06 00 00 68 2c 65 00",
        ssb: "01 00 00 1c 00 00 00 05 01 05 01 01 01 01 02 05 02 10 03 01 01 00 10 00 01 03 10 03 01 00 00 07 00 05 03 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
  go : BOOL ;	
END_VAR
VAR_OUTPUT
  b : BOOL ;	
  n : INT ;	
END_VAR
VAR_IN_OUT
  t : ARRAY  [1 .. 16 ] OF BOOL ;	
  u : ARRAY  [0 .. 7 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3134 : VOID
VAR_INPUT
  i : INT;
  j : INT;
  go : BOOL;
END_VAR
VAR_OUTPUT
  b : BOOL;
  n : INT;
END_VAR
VAR_IN_OUT
  t : ARRAY[1..16] OF BOOL;
  u : ARRAY[0..7] OF INT;
END_VAR
BEGIN
  u[j] := n;
END_FUNCTION
"#,
    },
    Case {
        number: 3135,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 00 00 00 10 60 0a fb c2 00 04 68 1e 70 02 7e 67 00 02 70 02 38 03 00 00 00 10 60 0a fb cb 00 0e fe 04 70 02 7e 67 00 06 70 02 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 02 00 00 30 03 00 01 79 00 7e 67 00 06 fb cb 00 0e fe 04 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 06 fb 06 00 00 68 2c 65 00",
        ssb: "01 00 00 1c 00 00 00 05 01 05 01 01 01 01 02 05 02 10 03 01 01 00 10 00 01 03 10 03 01 00 00 07 00 05 03 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
  go : BOOL ;	
END_VAR
VAR_OUTPUT
  b : BOOL ;	
  n : INT ;	
END_VAR
VAR_IN_OUT
  t : ARRAY  [1 .. 16 ] OF BOOL ;	
  u : ARRAY  [0 .. 7 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3135 : VOID
VAR_INPUT
  i : INT;
  j : INT;
  go : BOOL;
END_VAR
VAR_OUTPUT
  b : BOOL;
  n : INT;
END_VAR
VAR_IN_OUT
  t : ARRAY[1..16] OF BOOL;
  u : ARRAY[0..7] OF INT;
END_VAR
BEGIN
  u[i] := u[j] + 1;
END_FUNCTION
"#,
    },
    // The source writes `v[k] := v[0] + INT_TO_DINT(s.x);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 3433,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 00 68 1e 38 03 00 00 00 20 60 0a be 5a 00 40 7e 66 00 02 70 02 fb 68 00 02 be 5b 00 50 fe 04 70 02 fb 02 00 00 68 1e 70 02 7e 67 00 04 70 02 be 5a 00 10 7e 66 00 02 70 02 fb 68 00 02 be 5b 00 20 fe 04 70 02 fb 03 00 00 60 0d 7e 67 00 08 fe 05 7e 63 00 04 60 0d fe 04 7e 63 00 08 fb 07 00 00 be 5a 00 10 7e 66 00 02 70 02 fb 68 00 02 be 5b 00 20 fe 04 70 02 fb 03 00 20 38 03 00 00 00 0a 39 20 be 5a 00 40 7e 66 00 02 70 02 fb 68 00 02 be 5b 00 50 fe 04 70 02 fb 22 00 10 fb 03 00 20 38 01 40 00 00 00 60 07 fb 07 00 20 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 10 03 01 00 00 03 00 07 03 11 03 03 05 03 01 03 08 03 00",
        declarations: r#"
VAR_INPUT
  k : INT ;	
END_VAR
VAR_IN_OUT
  v : ARRAY  [0 .. 3 ] OF DINT ;	
  s : STRUCT 	
   x : INT ;	
   y : BOOL ;	
   z : REAL ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB3433
VAR_INPUT
  k : INT;
END_VAR
VAR_IN_OUT
  v : ARRAY[0..3] OF DINT;
  s : STRUCT
    x : INT;
    y : BOOL;
    z : REAL;
  END_STRUCT;
END_VAR
BEGIN
  v[k] := INT_TO_DINT(s.x) + v[0];
  s.y := v[1] > 10;
  s.z := s.z * 2.0;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 3451,
        code: "68 1d 68 2c 41 61 00 06 38 01 00 00 00 00 7e 67 00 02 30 03 00 01 7e 66 00 00 7e 62 00 00 30 03 00 05 21 c0 ff b8 00 52 7e 62 00 00 68 1e 38 03 00 00 00 01 60 09 fb cb 00 04 fe 04 70 02 7e 67 00 08 70 02 fb 02 00 00 7e 66 00 0c fb 68 00 0c fb 03 00 10 7e 63 00 08 60 0d fe 04 fb 10 00 00 ff b8 00 2b 7e 62 00 00 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 20 60 0a 7e 63 00 02 7e 67 00 08 70 02 7e 67 00 0c 70 02 fb cb 00 02 fe 04 fb 02 00 00 7e 66 00 10 fb 68 00 10 fb 03 00 10 7e 63 00 0c 60 0d fe 04 7e 63 00 08 fb 03 00 00 60 0f 7e 67 00 02 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff ab 7e 63 00 02 fb c7 00 06 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 18 00 00 00 10 01 01 01 00 05 00 08 01 10 01 01 01 00 05 00 01 01 08 06 05 05 08 05 00",
        declarations: r#"
VAR_INPUT
  a : ARRAY  [1 .. 5 ] OF REAL ;	
  on : ARRAY  [1 .. 5 ] OF BOOL ;	
END_VAR
VAR_OUTPUT
  RET_VAL : REAL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  acc : REAL ;	
END_VAR
"#,
        source: r#"FUNCTION FC3451 : REAL
VAR_INPUT
  a : ARRAY[1..5] OF REAL;
  on : ARRAY[1..5] OF BOOL;
END_VAR
VAR_TEMP
  i : INT;
  acc : REAL;
END_VAR
BEGIN
  acc := 0.0;
  FOR i := 1 TO 5 DO
    IF on[i] THEN
      acc := acc + a[i];
    END_IF;
  END_FOR;
  FC3451 := acc;
END_FUNCTION
"#,
    },
    Case {
        number: 3453,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 7e 62 00 00 30 03 00 07 21 c0 ff b8 00 2f 7e 62 00 00 68 1e 38 03 00 00 00 08 60 0a 7e 62 00 00 68 34 00 ff 7e 67 00 04 70 02 7e 67 00 08 70 02 fb cb 00 02 fe 04 fb 02 00 00 7e 66 00 0c fb 68 00 0c fb 03 00 10 7e 63 00 08 60 0d fe 04 7e 63 00 04 fb 05 00 00 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff ce 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 0b 00 00 00 10 02 01 00 00 07 00 02 02 05 05",
        declarations: r#"
VAR_OUTPUT
  o : ARRAY  [0 .. 7 ] OF BYTE ;	
END_VAR
VAR_TEMP
  i : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3453 : VOID
VAR_OUTPUT
  o : ARRAY[0..7] OF BYTE;
END_VAR
VAR_TEMP
  i : INT;
END_VAR
BEGIN
  FOR i := 0 TO 7 DO
    o[i] := INT_TO_BYTE(i);
  END_FOR;
END_FUNCTION
"#,
    },
    Case {
        number: 3459,
        code: "68 1d 68 2c 41 61 00 10 30 03 00 01 fb 78 0d 82 7e 46 00 00 30 07 00 00 7e 46 00 02 38 07 87 00 00 00 7e 47 00 04 30 07 0d 7a 7e 46 00 08 38 07 84 00 00 80 7e 47 00 0a fe 0b 84 00 00 00 fb 7c fb 72 0d 69 fb 7c 30 03 00 02 7e 46 00 00 30 07 0d 7a 7e 46 00 02 38 07 84 00 00 00 7e 47 00 04 30 07 0d 7a 7e 46 00 08 38 07 84 00 00 80 7e 47 00 0a fe 0b 84 00 00 00 fb 7c fb 72 0d 69 fb 7c 00 61 00 10 68 2c 65 00",
        ssb: "01 00 00 09 00 00 00 10 05 01 00 00 03 00 07 05",
        declarations: r#"
VAR_TEMP
  v : ARRAY  [0 .. 3 ] OF DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3459 : VOID
VAR_TEMP
  v : ARRAY[0..3] OF DINT;
END_VAR
BEGIN
  FB3433.DB3458(k := 1, v := v, s := DB3450.rec);
  FB3433.DB3458(k := 2, v := DB3450.d, s := DB3450.rec);
END_FUNCTION
"#,
    },
    Case {
        number: 3455,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 00 68 1e be 5a 00 00 70 02 7e 67 00 02 70 02 30 03 00 01 79 00 68 1e be 5a 00 10 7e 66 00 06 70 02 fb 68 00 06 be 5b 00 20 60 0d fe 04 fb 10 00 00 68 2d be 5a 00 10 7e 66 00 06 70 02 fb 68 00 06 be 5b 00 20 7e 63 00 02 60 0d fe 04 fb 22 00 00 be 5a 00 00 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 10 60 0a 38 03 00 00 00 10 60 0d be 5a 00 40 7e 66 00 02 70 02 fb 68 00 02 be 5b 00 50 fe 04 70 02 fb 02 00 10 70 02 7e 67 00 02 70 02 30 07 00 ff 41 00 7e 67 00 06 fe 05 7e 63 00 02 60 0d fe 04 7e 63 00 06 fb 06 00 00 be 5a 00 40 7e 66 00 02 70 02 fb 68 00 02 be 5b 00 50 fe 04 70 02 fb 02 00 00 30 03 00 01 79 00 fb 06 00 00 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 19 00 00 00 05 01 10 03 01 00 00 0f 00 01 03 11 03 02 05 03 10 03 01 01 00 04 00 04 03",
        declarations: r#"
VAR_INPUT
  i : INT ;	
END_VAR
VAR_IN_OUT
  fl : ARRAY  [0 .. 15 ] OF BOOL ;	
  s : STRUCT 	
   n : INT ;	
   w : ARRAY  [1 .. 4 ] OF WORD ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB3455
VAR_INPUT
  i : INT;
END_VAR
VAR_IN_OUT
  fl : ARRAY[0..15] OF BOOL;
  s : STRUCT
    n : INT;
    w : ARRAY[1..4] OF WORD;
  END_STRUCT;
END_VAR
BEGIN
  fl[i] := NOT fl[i + 1];
  s.w[i] := s.w[1] AND W#16#FF;
  s.n := s.n + 1;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 3456,
        code: "68 1d 68 2c 41 61 00 06 38 03 00 00 00 00 7e 67 00 02 30 03 00 00 7e 66 00 00 7e 62 00 00 30 03 00 03 21 c0 ff b8 00 2e 7e 62 00 00 68 1e 38 03 00 00 00 20 60 0a 7e 63 00 02 7e 67 00 08 70 02 7e 67 00 0e 70 02 be 5a 00 00 7e 66 00 0c 70 02 fb 68 00 0c be 5b 00 10 7e 63 00 0e 60 0d fe 04 7e 63 00 08 fb 03 00 00 60 0d 7e 67 00 02 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff cf 7e 63 00 02 be 5a 00 00 7e 66 00 08 70 02 fb 68 00 08 be 5b 00 10 fe 04 70 02 fb 07 00 00 be 5f 00 30 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 0f 00 00 00 10 03 01 00 00 03 00 07 03 07 04 05 05 07 05",
        declarations: r#"
VAR_IN_OUT
  d : ARRAY  [0 .. 3 ] OF DINT ;	
END_VAR
VAR
  last : DINT ;	
END_VAR
VAR_TEMP
  i : INT ;	
  sum : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB3456
VAR_IN_OUT
  d : ARRAY[0..3] OF DINT;
END_VAR
VAR
  last : DINT;
END_VAR
VAR_TEMP
  i : INT;
  sum : DINT;
END_VAR
BEGIN
  sum := 0;
  FOR i := 0 TO 3 DO
    sum := sum + d[i];
  END_FOR;
  d[0] := sum;
  last := sum;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 3457,
        code: "68 1d 68 2c 41 61 00 00 fb 4d 7e 66 00 02 fe 0d 60 05 00 00 00 40 7e 67 00 04 30 03 00 01 7e 66 00 08 fe 6f 00 0a fb 70 0d 66 70 0b 00 08 87 00 00 10 87 00 00 40 87 00 00 70 fe 6b 00 0a 7e 62 00 0e be 5e 00 d0 fb 4d 7e 66 00 02 fe 0d 60 05 00 00 00 00 7e 67 00 04 30 03 00 02 7e 66 00 08 fe 6f 00 0a fb 70 0d 66 70 0b 00 08 87 00 00 10 87 00 00 40 87 00 00 70 fe 6b 00 0a be 5a 00 d0 7e 62 00 0e 79 00 be 5e 00 d0 30 07 0d 7a be 5e 00 80 38 07 84 00 00 00 be 5f 00 90 fe 0a 00 80 fb 72 0d 80 fe 0a ff 80 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 25 00 00 00 10 01 01 00 00 03 00 05 01 10 04 01 00 00 03 00 05 04 15 80 0d 11 04 02 10 03 01 00 00 03 00 07 03 07 04 05 04",
        declarations: r#"
VAR_INPUT
  inp : ARRAY  [0 .. 3 ] OF INT ;	
END_VAR
VAR
  st : ARRAY  [0 .. 3 ] OF INT ;	
  u : FB 3456;	
  n : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB3457
VAR_INPUT
  inp : ARRAY[0..3] OF INT;
END_VAR
VAR
  st : ARRAY[0..3] OF INT;
  u : FB3456;
  n : INT;
END_VAR
BEGIN
  n := FC3430(a := st, k := 1);
  n := n + FC3430(a := inp, k := 2);
  u(d := DB3450.d);
END_FUNCTION_BLOCK
"#,
    },
];

pub(in crate::tests) const ARRAY_FORMAL_DBS: &[DbCase] = &[
    DbCase {
        number: 3434,
        ssb: "05 6a 0d 1e 00 00 00 11 04 03 10 04 01 00 00 03 00 05 04 10 04 01 00 00 07 00 04 04 10 04 01 00 00 0f 00 01 04 00",
        image: "00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00",
        names: &[
            "arr[0]", "arr[1]", "arr[2]", "arr[3]", "ws[0]", "ws[1]", "ws[2]", "ws[3]", "ws[4]",
            "ws[5]", "ws[6]", "ws[7]", "fs[0]", "fs[1]", "fs[2]", "fs[3]", "fs[4]", "fs[5]",
            "fs[6]", "fs[7]", "fs[8]", "fs[9]", "fs[10]", "fs[11]", "fs[12]", "fs[13]", "fs[14]",
            "fs[15]",
        ],
    },
    DbCase {
        number: 3450,
        ssb: "05 7a 0d 2b 00 00 00 11 04 04 10 04 01 00 00 03 00 07 04 11 04 03 05 04 01 04 08 04 10 04 02 01 00 03 00 01 00 04 00 05 04 10 04 01 00 00 07 00 02 04",
        image: "00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00",
        names: &[
            "d[0]", "d[1]", "d[2]", "d[3]", "rec.x", "rec.y", "rec.z", "m[1, 1]", "m[1, 2]",
            "m[1, 3]", "m[1, 4]", "m[2, 1]", "m[2, 2]", "m[2, 3]", "m[2, 4]", "m[3, 1]", "m[3, 2]",
            "m[3, 3]", "m[3, 4]", "bs[0]", "bs[1]", "bs[2]", "bs[3]", "bs[4]", "bs[5]", "bs[6]",
            "bs[7]",
        ],
    },
    DbCase {
        number: 3458,
        ssb: "0a 69 0d 14 00 00 00 05 01 10 03 01 00 00 03 00 07 03 11 03 03 05 03 01 03 08 03 00",
        image: "00 00 00 00 00 00 00 00 00 00 00 00 00 00",
        names: &["k"],
    },
];

pub(in crate::tests) const ARRAY_FORMAL_HELD_OUT: &[Case] = &[
    Case {
        number: 3441,
        code: "68 1d 68 2c 41 61 00 04 fb cb 00 02 fe 04 fb 02 00 00 7e 66 00 06 fb 68 00 06 fb 03 00 10 fe 04 fb 02 00 00 7e 66 00 02 30 03 00 02 7e 66 00 00 7e 62 00 00 30 03 00 08 21 c0 ff b8 00 52 7e 62 00 00 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 10 60 0a fb cb 00 02 fe 04 70 02 7e 67 00 06 70 02 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 02 00 00 7e 62 00 02 21 20 ff b8 00 24 7e 62 00 00 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 10 60 0a fb cb 00 02 fe 04 70 02 7e 67 00 06 70 02 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 02 00 00 7e 66 00 02 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff ab 7e 62 00 02 fb c6 00 04 68 1c 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 0f 00 00 00 10 01 01 01 00 08 00 05 01 05 06 05 05 05 05",
        declarations: r#"
VAR_INPUT
  data : ARRAY  [1 .. 8 ] OF INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
END_VAR
VAR_TEMP
  i : INT ;	
  m : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3441 : INT
VAR_INPUT
  data : ARRAY[1..8] OF INT;
END_VAR
VAR_TEMP
  i : INT;
  m : INT;
END_VAR
BEGIN
  m := data[1];
  FOR i := 2 TO 8 DO
    IF data[i] > m THEN
      m := data[i];
    END_IF;
  END_FOR;
  FC3441 := m;
END_FUNCTION
"#,
    },
    Case {
        number: 3442,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 7e 62 00 00 30 03 00 03 21 c0 ff b8 00 4a 7e 62 00 00 68 1e 38 03 00 00 00 20 60 0a 7e 62 00 00 68 1e 70 02 7e 67 00 04 70 02 38 03 00 00 00 20 60 0a fb cb 00 04 fe 04 70 02 7e 67 00 08 70 02 fb 02 00 00 7e 66 00 0c fb 68 00 0c fb 03 00 10 7e 63 00 08 60 0d fe 04 fb 03 00 00 fb c3 00 02 60 07 7e 67 00 08 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0c fb 68 00 0c fb 03 00 10 7e 63 00 04 60 0d fe 04 7e 63 00 08 fb 07 00 00 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff b3 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 04 fb 68 00 04 fb 03 00 10 fe 04 fb 03 00 00 38 01 00 00 00 00 31 40 ff b8 00 04 fb 07 00 00 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 0d 00 00 00 08 01 10 03 01 00 00 03 00 08 03 05 05",
        declarations: r#"
VAR_INPUT
  gain : REAL ;	
END_VAR
VAR_IN_OUT
  lv : ARRAY  [0 .. 3 ] OF REAL ;	
END_VAR
VAR_TEMP
  j : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3442 : VOID
VAR_INPUT
  gain : REAL;
END_VAR
VAR_IN_OUT
  lv : ARRAY[0..3] OF REAL;
END_VAR
VAR_TEMP
  j : INT;
END_VAR
BEGIN
  FOR j := 0 TO 3 DO
    lv[j] := lv[j] * gain;
  END_FOR;
  IF lv[0] < 0.0 THEN
    lv[0] := 0.0;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 3444,
        code: "68 1d 68 2c 41 61 00 00 30 07 0d 70 7e 66 00 02 38 07 84 00 00 00 7e 67 00 04 fb 70 0d 71 70 0b 00 06 87 00 00 10 87 00 00 40 7e 62 00 08 fb c6 00 02 38 01 3f 00 00 00 7e 67 00 02 30 07 0d 70 7e 66 00 06 38 07 84 00 00 80 7e 67 00 08 fb 70 0d 72 70 0b 00 06 87 00 00 10 87 00 00 30 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 02 00",
        declarations: r#"
VAR_OUTPUT
  top : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3444 : VOID
VAR_OUTPUT
  top : INT;
END_VAR
BEGIN
  top := FC3441(data := DB3440.buf);
  FC3442(gain := 0.5, lv := DB3440.lvl);
END_FUNCTION
"#,
    },
    Case {
        number: 3443,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 00 68 1e 38 03 00 00 00 10 60 0a be 5a 00 20 7e 66 00 02 70 02 fb 68 00 02 be 5b 00 30 60 0d fe 04 fb 02 00 00 be 5a 00 10 21 60 ff b8 00 29 be 5a 00 00 68 1e 38 03 00 00 00 10 60 0a be 5a 00 10 7e 67 00 02 70 02 7e 67 00 08 70 02 be 5a 00 20 7e 66 00 06 70 02 fb 68 00 06 be 5b 00 30 7e 63 00 08 60 0d fe 04 7e 63 00 02 fb 06 00 00 be 5a 00 50 30 03 00 01 79 00 be 5e 00 50 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0f 00 00 00 05 01 05 01 10 03 01 00 00 09 00 05 03 05 04",
        declarations: r#"
VAR_INPUT
  idx : INT ;	
  val : INT ;	
END_VAR
VAR_IN_OUT
  tab : ARRAY  [0 .. 9 ] OF INT ;	
END_VAR
VAR
  cnt : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB3443
VAR_INPUT
  idx : INT;
  val : INT;
END_VAR
VAR_IN_OUT
  tab : ARRAY[0..9] OF INT;
END_VAR
VAR
  cnt : INT;
END_VAR
BEGIN
  IF tab[idx] <> val THEN
    tab[idx] := val;
    cnt := cnt + 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
];

pub(in crate::tests) const ARRAY_FORMAL_HELD_OUT_DBS: &[DbCase] = &[DbCase {
    number: 3440,
    ssb: "05 70 0d 15 00 00 00 11 04 02 10 04 01 01 00 08 00 05 04 10 04 01 00 00 03 00 08 04",
    image: "00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00",
    names: &[
        "buf[1]", "buf[2]", "buf[3]", "buf[4]", "buf[5]", "buf[6]", "buf[7]", "buf[8]", "lvl[0]",
        "lvl[1]", "lvl[2]", "lvl[3]",
    ],
}];
