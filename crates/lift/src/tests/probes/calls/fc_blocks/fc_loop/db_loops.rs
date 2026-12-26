//! FOR loops indexing global DBs 9006, 9200 and 8790, and the FC/FB outputs loaded from the loop (lift362, lift366).

use crate::tests::Case;

pub(in crate::tests) const LOOP_DB_LOOPS: &[Case] = &[
    // The source writes `FOR dst := 1 TO 2 DO DB9006.src := dst; END_FOR;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 8406,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 01 7e 66 00 00 7e 62 00 00 30 03 00 02 21 c0 ff b8 00 0f 7e 62 00 00 fb 78 23 2e 7e 46 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff ee 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 05 00",
        declarations: r#"
VAR_TEMP
  dst : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC8406 : VOID
VAR_TEMP
  dst : INT;
END_VAR
BEGIN
  FOR dst := 1 TO 2 DO
    DB9006.src := dst;
  END_FOR;
END_FUNCTION
"#,
    },
    // The source writes `VAR_TEMP idx : INT; END_VAR FOR idx := 0 TO 1 DO DB9200.src := idx; END_FOR;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 8810,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 7e 62 00 00 30 03 00 01 21 c0 ff b8 00 0d 7e 62 00 00 fb 78 23 f0 7e 46 00 00 79 00 7e 66 00 00 70 0b ff f0 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 05 00",
        declarations: r#"
VAR_TEMP
  idx : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC8810 : VOID
VAR_TEMP
  idx : INT;
END_VAR
BEGIN
  FOR idx := 0 TO 1 DO
    DB9200.src := idx;
  END_FOR;
END_FUNCTION
"#,
    },
    // The source writes `VAR_TEMP idx : INT; END_VAR FOR idx := 0 TO 1 DO DB9200.src := idx; END_FOR;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 8811,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 7e 62 00 00 30 03 00 01 21 c0 ff b8 00 0d 7e 62 00 00 fb 78 23 f0 7e 46 00 00 79 00 7e 66 00 00 70 0b ff f0 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 05 00",
        declarations: r#"
VAR_TEMP
  idx : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC8811 : VOID
VAR_TEMP
  idx : INT;
END_VAR
BEGIN
  FOR idx := 0 TO 1 DO
    DB9200.src := idx;
  END_FOR;
END_FUNCTION
"#,
    },
    // The source writes `VAR_TEMP idx : INT; END_VAR FOR idx := 0 TO 1 DO DB9200.DW[0] := INT_TO_WORD(idx); END_FOR;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 8812,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 7e 62 00 00 30 03 00 01 21 c0 ff b8 00 0d 7e 62 00 00 fb 78 23 f0 7e 46 00 00 79 00 7e 66 00 00 70 0b ff f0 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 05 00",
        declarations: r#"
VAR_TEMP
  idx : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC8812 : VOID
VAR_TEMP
  idx : INT;
END_VAR
BEGIN
  FOR idx := 0 TO 1 DO
    DB9200.src := idx;
  END_FOR;
END_FUNCTION
"#,
    },
    // The source writes `VAR_TEMP idx : INT; END_VAR FOR idx := 0 TO 1 DO DB9200.DW[0] := INT_TO_WORD(idx); END_FOR;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 8813,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 7e 62 00 00 30 03 00 01 21 c0 ff b8 00 0d 7e 62 00 00 fb 78 23 f0 7e 46 00 00 79 00 7e 66 00 00 70 0b ff f0 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 05 00",
        declarations: r#"
VAR_TEMP
  idx : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC8813 : VOID
VAR_TEMP
  idx : INT;
END_VAR
BEGIN
  FOR idx := 0 TO 1 DO
    DB9200.src := idx;
  END_FOR;
END_FUNCTION
"#,
    },
    // The source writes `VAR_OUTPUT state : INT; END_VAR VAR_TEMP idx : INT; END_VAR FOR idx := 0 TO 1 DO state := idx; END_FOR;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 8814,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 7e 62 00 00 30 03 00 01 21 c0 ff b8 00 0b 7e 62 00 00 fb c6 00 02 79 00 7e 66 00 00 70 0b ff f2 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 02 05 05 00",
        declarations: r#"
VAR_OUTPUT
  state : INT ;	
END_VAR
VAR_TEMP
  idx : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC8814 : VOID
VAR_OUTPUT
  state : INT;
END_VAR
VAR_TEMP
  idx : INT;
END_VAR
BEGIN
  FOR idx := 0 TO 1 DO
    state := idx;
  END_FOR;
END_FUNCTION
"#,
    },
    // The source writes `VAR_OUTPUT state : INT; END_VAR VAR_TEMP idx : INT; END_VAR FOR idx := 0 TO 1 DO state := idx; END_FOR;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 8815,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 7e 62 00 00 30 03 00 01 21 c0 ff b8 00 0b 7e 62 00 00 fb c6 00 02 79 00 7e 66 00 00 70 0b ff f2 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 02 05 05 00",
        declarations: r#"
VAR_OUTPUT
  state : INT ;	
END_VAR
VAR_TEMP
  idx : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC8815 : VOID
VAR_OUTPUT
  state : INT;
END_VAR
VAR_TEMP
  idx : INT;
END_VAR
BEGIN
  FOR idx := 0 TO 1 DO
    state := idx;
  END_FOR;
END_FUNCTION
"#,
    },
    // The source writes `VAR idx : INT; state : INT; END_VAR FOR idx := 0 TO 1 DO state := idx; END_FOR;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 8810,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 be 5e 00 00 be 5a 00 00 30 03 00 01 21 c0 ff b8 00 0b be 5a 00 00 be 5e 00 10 79 00 be 5e 00 00 70 0b ff f2 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 04 05 04 00",
        declarations: r#"
VAR
  idx : INT ;	
  state : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB8810
VAR
  idx : INT;
  state : INT;
END_VAR
BEGIN
  FOR idx := 0 TO 1 DO
    state := idx;
  END_FOR;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `VAR idx : INT; state : INT; END_VAR FOR idx := 0 TO 1 DO state := idx; END_FOR;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 8811,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 be 5e 00 00 be 5a 00 00 30 03 00 01 21 c0 ff b8 00 0b be 5a 00 00 be 5e 00 10 79 00 be 5e 00 00 70 0b ff f2 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 04 05 04 00",
        declarations: r#"
VAR
  idx : INT ;	
  state : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB8811
VAR
  idx : INT;
  state : INT;
END_VAR
BEGIN
  FOR idx := 0 TO 1 DO
    state := idx;
  END_FOR;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `FOR k := 1 TO 5 DO res := k; END_FOR;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 8701,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 01 7e 66 00 00 7e 62 00 00 30 03 00 05 21 c0 ff b8 00 0d 7e 62 00 00 fb c6 00 02 30 03 00 01 79 00 7e 66 00 00 70 0b ff f0 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 02 05 05 00",
        declarations: r#"
VAR_OUTPUT
  res : INT ;	
END_VAR
VAR_TEMP
  k : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC8701 : VOID
VAR_OUTPUT
  res : INT;
END_VAR
VAR_TEMP
  k : INT;
END_VAR
BEGIN
  FOR k := 1 TO 5 DO
    res := k;
  END_FOR;
END_FUNCTION
"#,
    },
    // The source writes `FOR k := 1 TO 5 DO DB8790.DBW2 := INT_TO_WORD(k); END_FOR;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 8702,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 01 7e 66 00 00 7e 62 00 00 30 03 00 05 21 c0 ff b8 00 0f 7e 62 00 00 fb 78 22 56 7e 46 00 02 30 03 00 01 79 00 7e 66 00 00 70 0b ff ee 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 05 00",
        declarations: r#"
VAR_TEMP
  k : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC8702 : VOID
VAR_TEMP
  k : INT;
END_VAR
BEGIN
  FOR k := 1 TO 5 DO
    DB8790.other := k;
  END_FOR;
END_FUNCTION
"#,
    },
    // The source writes `FOR k := 1 TO 5 DO DB8790.src := k; END_FOR;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 8703,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 01 7e 66 00 00 7e 62 00 00 30 03 00 05 21 c0 ff b8 00 0f 7e 62 00 00 fb 78 22 56 7e 46 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff ee 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 05 00",
        declarations: r#"
VAR_TEMP
  k : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC8703 : VOID
VAR_TEMP
  k : INT;
END_VAR
BEGIN
  FOR k := 1 TO 5 DO
    DB8790.src := k;
  END_FOR;
END_FUNCTION
"#,
    },
    // The source writes `FOR k := 1 TO 5 DO res := k; END_FOR;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 8705,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 01 7e 66 00 00 7e 62 00 00 30 03 00 05 21 c0 ff b8 00 0d 7e 62 00 00 fb c6 00 02 30 03 00 01 79 00 7e 66 00 00 70 0b ff f0 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 02 05 05 00",
        declarations: r#"
VAR_OUTPUT
  res : INT ;	
END_VAR
VAR_TEMP
  k : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC8705 : VOID
VAR_OUTPUT
  res : INT;
END_VAR
VAR_TEMP
  k : INT;
END_VAR
BEGIN
  FOR k := 1 TO 5 DO
    res := k;
  END_FOR;
END_FUNCTION
"#,
    },
    // The source writes `FOR k := 1 TO 5 DO DB8790.DBW2 := INT_TO_WORD(k); END_FOR;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 8706,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 01 7e 66 00 00 7e 62 00 00 30 03 00 05 21 c0 ff b8 00 0f 7e 62 00 00 fb 78 22 56 7e 46 00 02 30 03 00 01 79 00 7e 66 00 00 70 0b ff ee 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 05 00",
        declarations: r#"
VAR_TEMP
  k : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC8706 : VOID
VAR_TEMP
  k : INT;
END_VAR
BEGIN
  FOR k := 1 TO 5 DO
    DB8790.other := k;
  END_FOR;
END_FUNCTION
"#,
    },
    // The source writes `FOR k := 1 TO 5 DO DB8790.src := k; END_FOR;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 8707,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 01 7e 66 00 00 7e 62 00 00 30 03 00 05 21 c0 ff b8 00 0f 7e 62 00 00 fb 78 22 56 7e 46 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff ee 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 05 00",
        declarations: r#"
VAR_TEMP
  k : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC8707 : VOID
VAR_TEMP
  k : INT;
END_VAR
BEGIN
  FOR k := 1 TO 5 DO
    DB8790.src := k;
  END_FOR;
END_FUNCTION
"#,
    },
    // The source writes `FOR k := 1 TO 5 DO keep := k; END_FOR;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 8700,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 01 7e 66 00 00 7e 62 00 00 30 03 00 05 21 c0 ff b8 00 0d 7e 62 00 00 be 5e 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff f0 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 04 05 05 00",
        declarations: r#"
VAR
  keep : INT ;	
END_VAR
VAR_TEMP
  k : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB8700
VAR
  keep : INT;
END_VAR
VAR_TEMP
  k : INT;
END_VAR
BEGIN
  FOR k := 1 TO 5 DO
    keep := k;
  END_FOR;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `FOR k := 1 TO 5 DO keep := k; END_FOR;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 8704,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 01 7e 66 00 00 7e 62 00 00 30 03 00 05 21 c0 ff b8 00 0d 7e 62 00 00 be 5e 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff f0 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 04 05 05 00",
        declarations: r#"
VAR
  keep : INT ;	
END_VAR
VAR_TEMP
  k : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB8704
VAR
  keep : INT;
END_VAR
VAR_TEMP
  k : INT;
END_VAR
BEGIN
  FOR k := 1 TO 5 DO
    keep := k;
  END_FOR;
END_FUNCTION_BLOCK
"#,
    },
];
