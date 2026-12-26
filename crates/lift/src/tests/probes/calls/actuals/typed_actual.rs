//! Typed aggregate actuals: synthetic oracle lift376, lift378, lift379, lift382.

use crate::tests::{Case, DbCase};

pub(in crate::tests) const TYPED_ACTUAL: &[Case] = &[
    // The source writes `items : ARRAY[1..2,1..2] OF STRUCT item : STRUCT value : INT; END_STRUCT; END_STRUCT; result_val := FC9129(arg := items[idx,2].item) + 1;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9128,
        code: "68 1d 68 2c 41 61 00 0a fb c2 00 02 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 02 60 0a 38 03 00 00 00 01 60 0d 38 03 00 00 00 10 60 0a 30 07 00 00 7e 66 00 0c 70 02 7e 67 00 12 68 46 87 00 00 00 7e 67 00 0e fb 70 23 a9 70 0b 00 06 87 00 00 60 87 00 00 b0 7e 62 00 16 30 03 00 01 79 00 7e 66 00 08 00 61 00 0a 68 2c 65 00",
        ssb: "01 00 00 17 00 00 00 05 01 10 05 02 01 00 02 00 01 00 02 00 11 05 01 11 05 01 05 05 05 05",
        declarations: r#"
VAR_INPUT
  idx : INT ;	
END_VAR
VAR_TEMP
  items : ARRAY  [1 .. 2, 1 .. 2 ] OF STRUCT 	
   item : STRUCT 	
    value : INT ;	
   END_STRUCT ;	
  END_STRUCT ;	
  result_val : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC9128 : VOID
VAR_INPUT
  idx : INT;
END_VAR
VAR_TEMP
  items : ARRAY[1..2, 1..2] OF STRUCT
    item : STRUCT
      value : INT;
    END_STRUCT;
  END_STRUCT;
  result_val : INT;
END_VAR
BEGIN
  result_val := FC9129(arg := items[idx, 2].item) + 1;
END_FUNCTION
"#,
    },
    // The source writes `arg : STRUCT value : INT; END_STRUCT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9129,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 07 fb c6 00 04 68 2c 65 00",
        ssb: "01 00 00 07 00 00 00 11 01 01 05 01 05 06",
        declarations: r#"
VAR_INPUT
  arg : STRUCT 	
   value : INT ;	
  END_STRUCT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC9129 : INT
VAR_INPUT
  arg : STRUCT
    value : INT;
  END_STRUCT;
END_VAR
BEGIN
  FC9129 := 7;
END_FUNCTION
"#,
    },
    Case {
        number: 9324,
        code: "68 1d 68 2c 41 61 00 1a fb c2 00 02 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 40 60 0a 30 07 00 00 7e 66 00 1c 70 02 7e 67 00 22 68 46 87 00 00 00 7e 67 00 1e fb 70 24 6d 70 0b 00 06 87 00 00 e0 87 00 01 30 7e 62 00 26 30 03 00 01 79 00 7e 66 00 18 00 61 00 1a 68 2c 65 00",
        ssb: "01 00 00 0d 00 00 00 05 01 10 05 01 01 00 03 00 0e 05 05 05",
        declarations: r#"
VAR_INPUT
  idx : INT ;	
END_VAR
VAR_TEMP
  items : ARRAY  [1 .. 3 ] OF DATE_AND_TIME ;	
  result_val : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC9324 : VOID
VAR_INPUT
  idx : INT;
END_VAR
VAR_TEMP
  items : ARRAY[1..3] OF DATE_AND_TIME;
  result_val : INT;
END_VAR
BEGIN
  result_val := FC9325(arg := items[idx]) + 1;
END_FUNCTION
"#,
    },
    Case {
        number: 9325,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 07 fb c6 00 04 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 0e 01 05 06 00",
        declarations: r#"
VAR_INPUT
  arg : DATE_AND_TIME ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC9325 : INT
VAR_INPUT
  arg : DATE_AND_TIME;
END_VAR
BEGIN
  FC9325 := 7;
END_FUNCTION
"#,
    },
    // The source writes `items : ARRAY[1..2,1..2] OF STRUCT item : DATE_AND_TIME; END_STRUCT; FC9425(arg := items[idx,2].item);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9424,
        code: "68 1d 68 2c 41 61 00 20 fb c2 00 02 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 02 60 0a 38 03 00 00 00 01 60 0d 38 03 00 00 00 40 60 0a 38 03 00 00 00 00 60 0d 30 07 00 00 7e 66 00 22 70 02 7e 67 00 28 68 46 87 00 00 00 7e 67 00 24 fb 70 24 d1 70 0b 00 04 87 00 01 10 00 61 00 20 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 05 01 10 05 02 01 00 02 00 01 00 02 00 11 05 01 0e 05 00",
        declarations: r#"
VAR_INPUT
  idx : INT ;	
END_VAR
VAR_TEMP
  items : ARRAY  [1 .. 2, 1 .. 2 ] OF STRUCT 	
   item : DATE_AND_TIME ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC9424 : VOID
VAR_INPUT
  idx : INT;
END_VAR
VAR_TEMP
  items : ARRAY[1..2, 1..2] OF STRUCT
    item : DATE_AND_TIME;
  END_STRUCT;
END_VAR
BEGIN
  FC9425(arg := items[idx, 2].item);
END_FUNCTION
"#,
    },
    Case {
        number: 9425,
        code: "68 1d 68 2c 41 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 0e 01 00",
        declarations: r#"
VAR_INPUT
  arg : DATE_AND_TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC9425 : VOID
VAR_INPUT
  arg : DATE_AND_TIME;
END_VAR
BEGIN
END_FUNCTION
"#,
    },
    // The source writes `items : ARRAY[1..3] OF ARRAY[1..3] OF INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9430,
        code: "68 1d 68 2c 41 61 00 12 fb c2 00 02 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 30 60 0a 38 07 10 05 00 03 7e 67 00 14 70 02 7e 67 00 1e 70 02 30 07 00 00 7e 66 00 18 7e 63 00 1e 68 46 87 00 00 00 7e 67 00 1a fb 70 24 d7 70 0b 00 04 87 00 00 a0 00 61 00 12 68 2c 65 00",
        ssb: "01 00 00 0f 00 00 00 05 01 10 05 02 01 00 03 00 01 00 03 00 05 05",
        declarations: r#"
VAR_INPUT
  idx : INT ;	
END_VAR
VAR_TEMP
  items : ARRAY  [1 .. 3, 1 .. 3 ] OF INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC9430 : VOID
VAR_INPUT
  idx : INT;
END_VAR
VAR_TEMP
  items : ARRAY[1..3, 1..3] OF INT;
END_VAR
BEGIN
  FC9431(arg := items[idx]);
END_FUNCTION
"#,
    },
    Case {
        number: 9431,
        code: "68 1d 68 2c 41 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 16 03 00",
        declarations: r#"
VAR_IN_OUT
  arg : ANY ;	
END_VAR
"#,
        source: r#"FUNCTION FC9431 : VOID
VAR_IN_OUT
  arg : ANY;
END_VAR
BEGIN
END_FUNCTION
"#,
    },
    // The source writes `arg : STRUCT value : INT; END_STRUCT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9701,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 07 fb c6 00 04 68 2c 65 00",
        ssb: "01 00 00 07 00 00 00 11 01 01 05 01 05 06",
        declarations: r#"
VAR_INPUT
  arg : STRUCT 	
   value : INT ;	
  END_STRUCT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC9701 : INT
VAR_INPUT
  arg : STRUCT
    value : INT;
  END_STRUCT;
END_VAR
BEGIN
  FC9701 := 7;
END_FUNCTION
"#,
    },
    // The source writes `arg : STRUCT inner : STRUCT value : INT; END_STRUCT; END_STRUCT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9702,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 07 fb c6 00 04 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 11 01 01 11 01 01 05 01 05 06 00",
        declarations: r#"
VAR_INPUT
  arg : STRUCT 	
   inner : STRUCT 	
    value : INT ;	
   END_STRUCT ;	
  END_STRUCT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC9702 : INT
VAR_INPUT
  arg : STRUCT
    inner : STRUCT
      value : INT;
    END_STRUCT;
  END_STRUCT;
END_VAR
BEGIN
  FC9702 := 7;
END_FUNCTION
"#,
    },
    // The source writes `items : ARRAY[1..2,1..2] OF STRUCT item : STRUCT value : INT; END_STRUCT; END_STRUCT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9703,
        code: "68 1d 68 2c 41 61 00 0a 30 07 00 00 7e 66 00 0c 38 07 87 00 00 10 7e 67 00 0e fb 70 25 e5 70 0b 00 06 87 00 00 60 87 00 00 90 7e 62 00 12 30 03 00 01 79 00 7e 66 00 08 00 61 00 0a 68 2c 65 00",
        ssb: "01 00 00 15 00 00 00 10 05 02 01 00 02 00 01 00 02 00 11 05 01 11 05 01 05 05 05 05",
        declarations: r#"
VAR_TEMP
  items : ARRAY  [1 .. 2, 1 .. 2 ] OF STRUCT 	
   item : STRUCT 	
    value : INT ;	
   END_STRUCT ;	
  END_STRUCT ;	
  result_val : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC9703 : VOID
VAR_TEMP
  items : ARRAY[1..2, 1..2] OF STRUCT
    item : STRUCT
      value : INT;
    END_STRUCT;
  END_STRUCT;
  result_val : INT;
END_VAR
BEGIN
  result_val := FC9701(arg := items[1, 2].item) + 1;
END_FUNCTION
"#,
    },
    // The source writes `rec : STRUCT inner : STRUCT value : INT; END_STRUCT; END_STRUCT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9704,
        code: "68 1d 68 2c 41 61 00 04 30 07 00 00 7e 66 00 06 38 07 87 00 00 00 7e 67 00 08 fb 70 25 e5 70 0b 00 06 87 00 00 30 87 00 00 60 7e 62 00 0c 30 03 00 01 79 00 7e 66 00 02 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 11 05 01 11 05 01 05 05 05 05 00",
        declarations: r#"
VAR_TEMP
  rec : STRUCT 	
   inner : STRUCT 	
    value : INT ;	
   END_STRUCT ;	
  END_STRUCT ;	
  result_val : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC9704 : VOID
VAR_TEMP
  rec : STRUCT
    inner : STRUCT
      value : INT;
    END_STRUCT;
  END_STRUCT;
  result_val : INT;
END_VAR
BEGIN
  result_val := FC9701(arg := rec.inner) + 1;
END_FUNCTION
"#,
    },
    // The source writes `rec : STRUCT inner : STRUCT value : INT; END_STRUCT; END_STRUCT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9705,
        code: "68 1d 68 2c 41 61 00 04 30 07 00 00 7e 66 00 06 38 07 87 00 00 00 7e 67 00 08 fb 70 25 e6 70 0b 00 06 87 00 00 30 87 00 00 60 7e 62 00 0c 30 03 00 01 79 00 7e 66 00 02 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 11 05 01 11 05 01 05 05 05 05 00",
        declarations: r#"
VAR_TEMP
  rec : STRUCT 	
   inner : STRUCT 	
    value : INT ;	
   END_STRUCT ;	
  END_STRUCT ;	
  result_val : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC9705 : VOID
VAR_TEMP
  rec : STRUCT
    inner : STRUCT
      value : INT;
    END_STRUCT;
  END_STRUCT;
  result_val : INT;
END_VAR
BEGIN
  result_val := FC9702(arg := rec) + 1;
END_FUNCTION
"#,
    },
    // The source writes `result_val := FC9701(arg := DB9700.items[idx,2].item) + 1;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9706,
        code: "68 1d 68 2c 41 61 00 02 fb c2 00 02 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 02 60 0a 38 03 00 00 00 01 60 0d 38 03 00 00 00 10 60 0a 30 07 25 e4 7e 66 00 04 70 02 7e 67 00 0a 68 46 84 00 00 00 7e 67 00 06 fb 70 25 e5 70 0b 00 06 87 00 00 20 87 00 00 70 7e 62 00 0e 30 03 00 01 79 00 7e 66 00 00 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 05 00",
        declarations: r#"
VAR_INPUT
  idx : INT ;	
END_VAR
VAR_TEMP
  result_val : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC9706 : VOID
VAR_INPUT
  idx : INT;
END_VAR
VAR_TEMP
  result_val : INT;
END_VAR
BEGIN
  result_val := FC9701(arg := DB9700.items[idx, 2].item) + 1;
END_FUNCTION
"#,
    },
];

pub(in crate::tests) const TYPED_ACTUAL_DBS: &[DbCase] = &[DbCase {
    number: 9700,
    ssb: "05 e4 25 16 00 00 00 11 04 01 10 04 02 01 00 02 00 01 00 02 00 11 04 01 11 04 01 05 04 00",
    image: "00 00 00 00 00 00 00 00",
    names: &[
        "items[1, 1].item.value",
        "items[1, 2].item.value",
        "items[2, 1].item.value",
        "items[2, 2].item.value",
    ],
}];
