//! Elements and members compared with TRUE in negations, combinations, boolean assignments and FC temp arrays (lift597; 13688-13711).

use crate::tests::Case;

pub(in crate::tests) const COMPARED_TRUES_CONDITIONS: &[Case] = &[
    Case {
        number: 13688,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 00 79 58 00 01 41 62 00 00 79 58 00 9f 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13688
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF ba AND bb AND sx[32] = TRUE THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13689,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 00 68 2d 41 62 00 00 79 58 00 9f 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13689
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF NOT ba AND sx[32] = TRUE THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13690,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 9f 41 62 00 00 79 58 00 00 68 2d 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13690
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF sx[32] = TRUE AND NOT ba THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13691,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 9f 68 2d 41 62 00 00 79 58 00 b0 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13691
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF NOT sx[32] AND sy[1] = TRUE THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF sx[32] = FALSE AND sy[1] = TRUE THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13692,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 9f 68 2d 41 62 00 00 79 58 00 b0 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13692
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF NOT sx[32] AND sy[1] = TRUE THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13693,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 9f 41 62 00 00 79 58 00 b0 68 2d 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13693
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF sx[32] = TRUE AND NOT sy[1] THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF sx[32] = TRUE AND sy[1] = FALSE THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13694,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 9f 41 62 00 00 79 58 00 b0 68 2d 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13694
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF sx[32] = TRUE AND NOT sy[1] THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13695,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 9f 68 2d 79 58 00 01 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13695
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF NOT sx[32] AND bb THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13696,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 00 68 2d 79 58 00 01 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13696
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF NOT ba AND bb THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF sx[32] = TRUE AND ba AND sy[1] = TRUE THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13697,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 9f 79 58 00 00 41 62 00 00 79 58 00 b0 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13697
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF sx[32] AND ba AND sy[1] = TRUE THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13698,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 9f 41 62 00 00 79 58 00 b0 00 62 00 00 79 58 00 00 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13698
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF sx[32] = TRUE AND sy[1] = TRUE AND ba THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13699,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 9f 41 62 00 00 79 58 00 b0 01 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13699
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF sx[32] = TRUE OR sy[1] = TRUE THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13700,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 00 79 5a 00 01 41 62 00 00 79 58 00 9f 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13700
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF (ba OR bb) AND sx[32] = TRUE THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13701,
        code: "68 1d 68 2c 41 61 00 00 be 5b 00 10 be 5b 00 30 31 20 41 62 00 00 79 58 00 9f 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13701
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF ra > rb AND sx[32] = TRUE THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13702,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 9f be 5b 00 10 be 5b 00 30 41 62 00 00 31 20 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13702
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF sx[32] = TRUE AND ra > rb THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF ba = TRUE AND sx[32] = TRUE THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13703,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 9f 79 58 00 00 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13703
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF sx[32] AND ba THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13704,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 50 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 01 60 0a fe 0d 60 0d fe 04 79 50 00 80 41 62 00 00 79 58 00 b0 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13704
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF sx[ii] = TRUE AND sy[1] = TRUE THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13705,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 a0 41 62 00 00 79 58 00 a1 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13705
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF s.a = TRUE AND s.b = TRUE THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF sx[32] <> FALSE AND sy[1] = TRUE THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13706,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 9f 41 62 00 00 79 58 00 b0 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13706
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF sx[32] = TRUE AND sy[1] = TRUE THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13707,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 9f 68 2d 41 62 00 00 79 58 00 b0 68 2d 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13707
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF NOT sx[32] AND NOT sy[1] THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13708,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 9f 41 62 00 00 79 58 00 b0 00 62 00 00 79 da 00 70 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13708
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  bo := sx[32] = TRUE AND sy[1] = TRUE;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13709,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 9f 68 2d 79 58 00 01 ff b8 00 06 30 03 00 01 be 5e 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 27 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13709
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF NOT sx[32] AND bb THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13710,
        code: "68 1d 68 2c 41 61 00 02 00 61 00 00 41 62 00 02 00 62 00 00 00 62 00 02 ff b8 00 06 30 03 00 01 fb c6 00 0c 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 17 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 05 01 01 00 08 00 01 05",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR_TEMP
  tx : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC13710 : VOID
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR_TEMP
  tx : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF tx[2] = TRUE AND tx[3] = TRUE THEN
    oi := 1;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `IF ba AND tx[2] = TRUE THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13711,
        code: "68 1d 68 2c 41 61 00 02 00 61 00 00 fb 80 00 02 ff b8 00 06 30 03 00 01 fb c6 00 0c 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 17 00 00 00 01 01 01 01 08 01 08 01 05 01 05 02 01 02 10 05 01 01 00 08 00 01 05",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
  ra : REAL ;	
  rb : REAL ;	
  ii : INT ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR_TEMP
  tx : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC13711 : VOID
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
  ra : REAL;
  rb : REAL;
  ii : INT;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR_TEMP
  tx : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF tx[2] AND ba THEN
    oi := 1;
  END_IF;
END_FUNCTION
"#,
    },
];
