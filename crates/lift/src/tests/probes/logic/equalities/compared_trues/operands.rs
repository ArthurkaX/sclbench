//! Elements and members compared with TRUE alone or with a plain BOOL in FBs and FCs (lift596; 13670-13687).

use crate::tests::Case;

pub(in crate::tests) const COMPARED_TRUES_OPERANDS: &[Case] = &[
    // The source writes `IF sx[32] = TRUE AND bb THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13670,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 5f 79 58 00 01 ff b8 00 06 30 03 00 01 be 5e 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 23 00 00 00 01 01 01 01 05 02 01 02 01 04 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sb : BOOL ;	
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13670
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sb : BOOL;
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF sx[32] AND bb THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF ba AND sx[32] = TRUE THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13671,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 5f 79 58 00 00 ff b8 00 06 30 03 00 01 be 5e 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 23 00 00 00 01 01 01 01 05 02 01 02 01 04 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sb : BOOL ;	
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13671
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sb : BOOL;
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
    // The source writes `IF s.a = TRUE AND bb THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13672,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 60 79 58 00 01 ff b8 00 06 30 03 00 01 be 5e 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 23 00 00 00 01 01 01 01 05 02 01 02 01 04 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sb : BOOL ;	
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13672
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sb : BOOL;
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF s.a AND bb THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF ba AND s.a = TRUE THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13673,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 60 79 58 00 00 ff b8 00 06 30 03 00 01 be 5e 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 23 00 00 00 01 01 01 01 05 02 01 02 01 04 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sb : BOOL ;	
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13673
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sb : BOOL;
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF s.a AND ba THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF sx[32] = TRUE THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13674,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 5f ff b8 00 06 30 03 00 01 be 5e 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 23 00 00 00 01 01 01 01 05 02 01 02 01 04 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sb : BOOL ;	
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13674
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sb : BOOL;
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF sx[32] THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13675,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 5f 41 62 00 00 79 58 00 70 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 23 00 00 00 01 01 01 01 05 02 01 02 01 04 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sb : BOOL ;	
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13675
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sb : BOOL;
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
    // The source writes `IF sx[32] AND sy[1] = TRUE THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13676,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 70 79 58 00 5f ff b8 00 06 30 03 00 01 be 5e 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 23 00 00 00 01 01 01 01 05 02 01 02 01 04 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sb : BOOL ;	
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13676
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sb : BOOL;
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF sy[1] AND sx[32] THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF sx[32] = TRUE AND sy[1] THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13677,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 5f 79 58 00 70 ff b8 00 06 30 03 00 01 be 5e 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 23 00 00 00 01 01 01 01 05 02 01 02 01 04 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sb : BOOL ;	
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13677
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sb : BOOL;
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF sx[32] AND sy[1] THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF s.a = FALSE AND bb THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13678,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 60 68 2d 79 58 00 01 ff b8 00 06 30 03 00 01 be 5e 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 23 00 00 00 01 01 01 01 05 02 01 02 01 04 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sb : BOOL ;	
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13678
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sb : BOOL;
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF NOT s.a AND bb THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF sx[32] = TRUE OR bb THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13679,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 5f 79 5a 00 01 ff b8 00 06 30 03 00 01 be 5e 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 23 00 00 00 01 01 01 01 05 02 01 02 01 04 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sb : BOOL ;	
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13679
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sb : BOOL;
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF sx[32] OR bb THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF sb = TRUE AND bb THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13680,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 30 79 58 00 01 ff b8 00 06 30 03 00 01 be 5e 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 23 00 00 00 01 01 01 01 05 02 01 02 01 04 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sb : BOOL ;	
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13680
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sb : BOOL;
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF sb AND bb THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF ba AND sb = TRUE THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13681,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 00 79 58 00 30 ff b8 00 06 30 03 00 01 be 5e 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 23 00 00 00 01 01 01 01 05 02 01 02 01 04 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sb : BOOL ;	
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13681
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sb : BOOL;
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF ba AND sb THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `bo := sx[32] = TRUE AND ba;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13682,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 5f 79 58 00 00 79 da 00 20 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 23 00 00 00 01 01 01 01 05 02 01 02 01 04 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sb : BOOL ;	
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13682
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sb : BOOL;
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  bo := sx[32] AND ba;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF sx[32] = TRUE AND s.a = TRUE AND sy[1] = TRUE THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13683,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 5f 79 58 00 60 79 58 00 70 ff b8 00 06 30 03 00 01 be 5e 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 23 00 00 00 01 01 01 01 05 02 01 02 01 04 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sb : BOOL ;	
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13683
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sb : BOOL;
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF sx[32] AND s.a AND sy[1] THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF ba AND sx[32] = TRUE THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13684,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 00 79 58 00 5f ff b8 00 06 30 03 00 01 be 5e 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 23 00 00 00 01 01 01 01 05 02 01 02 01 04 10 04 01 01 00 20 00 01 04 11 04 02 01 04 01 04 10 04 01 01 00 08 00 01 04",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR
  sb : BOOL ;	
  sx : ARRAY  [1 .. 32 ] OF BOOL ;	
  s : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
  sy : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13684
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR
  sb : BOOL;
  sx : ARRAY[1..32] OF BOOL;
  s : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
  sy : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF ba AND sx[32] THEN
    oi := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF tx[2] = TRUE AND ba THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13685,
        code: "68 1d 68 2c 41 61 00 04 00 61 00 00 fb 80 00 02 ff b8 00 06 30 03 00 01 fb c6 00 06 68 1c 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 18 00 00 00 01 01 01 01 05 02 01 02 10 05 01 01 00 08 00 01 05 11 05 02 01 05 01 05 00",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR_TEMP
  tx : ARRAY  [1 .. 8 ] OF BOOL ;	
  t : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"FUNCTION FC13685 : VOID
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR_TEMP
  tx : ARRAY[1..8] OF BOOL;
  t : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
END_VAR
BEGIN
  IF tx[2] AND ba THEN
    oi := 1;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `IF tx[2] = TRUE AND ba THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13686,
        code: "68 1d 68 2c 41 61 00 04 00 61 00 00 fb 80 00 02 ff b8 00 06 30 03 00 01 fb c6 00 06 68 1c 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 18 00 00 00 01 01 01 01 05 02 01 02 10 05 01 01 00 08 00 01 05 11 05 02 01 05 01 05 00",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR_TEMP
  tx : ARRAY  [1 .. 8 ] OF BOOL ;	
  t : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"FUNCTION FC13686 : VOID
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR_TEMP
  tx : ARRAY[1..8] OF BOOL;
  t : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
END_VAR
BEGIN
  IF tx[2] AND ba THEN
    oi := 1;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `IF ba AND t.a = TRUE THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13687,
        code: "68 1d 68 2c 41 61 00 04 fb 80 00 02 00 60 00 02 ff b8 00 06 30 03 00 01 fb c6 00 06 68 1c 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 18 00 00 00 01 01 01 01 05 02 01 02 10 05 01 01 00 08 00 01 05 11 05 02 01 05 01 05 00",
        declarations: r#"
VAR_INPUT
  ba : BOOL ;	
  bb : BOOL ;	
END_VAR
VAR_OUTPUT
  oi : INT ;	
  bo : BOOL ;	
END_VAR
VAR_TEMP
  tx : ARRAY  [1 .. 8 ] OF BOOL ;	
  t : STRUCT 	
   a : BOOL ;	
   b : BOOL ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"FUNCTION FC13687 : VOID
VAR_INPUT
  ba : BOOL;
  bb : BOOL;
END_VAR
VAR_OUTPUT
  oi : INT;
  bo : BOOL;
END_VAR
VAR_TEMP
  tx : ARRAY[1..8] OF BOOL;
  t : STRUCT
    a : BOOL;
    b : BOOL;
  END_STRUCT;
END_VAR
BEGIN
  IF ba AND t.a THEN
    oi := 1;
  END_IF;
END_FUNCTION
"#,
    },
];
