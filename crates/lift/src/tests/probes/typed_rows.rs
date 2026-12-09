//! Indexed ANY rows and DATE_AND_TIME arrays: oracle lift383 and lift384.

use crate::tests::{Case, DbCase};

pub(in crate::tests) const TYPED_ROW_FCS: &[Case] = &[
    Case {
        number: 9721,
        code: "68 1d 68 2c 41 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 16 03 00",
        declarations: r#"
VAR_IN_OUT
  arg : ANY ;	
END_VAR
"#,
        source: r#"FUNCTION FC9721 : VOID
VAR_IN_OUT
  arg : ANY;
END_VAR
BEGIN
END_FUNCTION
"#,
    },
    Case {
        number: 9722,
        code: "68 1d 68 2c 41 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 0e 01 00",
        declarations: r#"
VAR_INPUT
  arg : DATE_AND_TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC9722 : VOID
VAR_INPUT
  arg : DATE_AND_TIME;
END_VAR
BEGIN
END_FUNCTION
"#,
    },
    // The source writes `items : ARRAY[1..3] OF ARRAY[1..2] OF WORD;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9723,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 02 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 20 60 0a 38 07 10 04 00 02 7e 67 00 0e 70 02 7e 67 00 18 70 02 30 07 00 00 7e 66 00 12 7e 63 00 18 68 46 87 00 00 00 7e 67 00 14 fb 70 25 f9 70 0b 00 04 87 00 00 70 00 61 00 0c 68 2c 65 00",
        ssb: "01 00 00 0f 00 00 00 05 01 10 05 02 01 00 03 00 01 00 02 00 04 05",
        declarations: r#"
VAR_INPUT
  idx : INT ;	
END_VAR
VAR_TEMP
  items : ARRAY  [1 .. 3, 1 .. 2 ] OF WORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC9723 : VOID
VAR_INPUT
  idx : INT;
END_VAR
VAR_TEMP
  items : ARRAY[1..3, 1..2] OF WORD;
END_VAR
BEGIN
  FC9721(arg := items[idx]);
END_FUNCTION
"#,
    },
    Case {
        number: 9725,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 60 60 0a 38 07 10 06 00 03 7e 67 00 02 70 02 7e 67 00 0c 70 02 30 07 25 f8 7e 66 00 06 7e 63 00 0c 68 46 84 00 00 00 7e 67 00 08 fb 70 25 f9 70 0b 00 04 87 00 00 10 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  idx : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC9725 : VOID
VAR_INPUT
  idx : INT;
END_VAR
BEGIN
  FC9721(arg := DB9720.items[idx]);
END_FUNCTION
"#,
    },
];

pub(in crate::tests) const TYPED_ROW_FBS: &[Case] = &[
    // The source writes `items : ARRAY[1..2] OF ARRAY[1..4] OF DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9724,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 00 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 80 60 0a fe 0d 60 0d 38 07 10 07 00 04 7e 67 00 02 70 02 7e 67 00 0c 70 02 fb 4d 7e 66 00 06 7e 63 00 0c 60 05 00 00 00 10 68 46 84 00 00 00 7e 67 00 08 fe 6f 00 10 fb 70 25 f9 70 0b 00 04 87 00 00 10 fe 6b 00 10 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0f 00 00 00 05 01 10 04 02 01 00 02 00 01 00 04 00 07 04",
        declarations: r#"
VAR_INPUT
  idx : INT ;	
END_VAR
VAR
  items : ARRAY  [1 .. 2, 1 .. 4 ] OF DINT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB9724
VAR_INPUT
  idx : INT;
END_VAR
VAR
  items : ARRAY[1..2, 1..4] OF DINT;
END_VAR
BEGIN
  FC9721(arg := items[idx]);
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 9726,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 00 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 40 60 0a fe 0d 60 0d fb 4d 7e 66 00 02 70 02 7e 67 00 08 60 05 00 00 00 10 68 46 84 00 00 00 7e 67 00 04 fe 6f 00 0c fb 70 25 fa 70 0b 00 04 87 00 00 10 fe 6b 00 0c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0b 00 00 00 05 01 10 04 01 01 00 03 00 0e 04",
        declarations: r#"
VAR_INPUT
  idx : INT ;	
END_VAR
VAR
  items : ARRAY  [1 .. 3 ] OF DATE_AND_TIME ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB9726
VAR_INPUT
  idx : INT;
END_VAR
VAR
  items : ARRAY[1..3] OF DATE_AND_TIME;
END_VAR
BEGIN
  FC9722(arg := items[idx]);
END_FUNCTION_BLOCK
"#,
    },
];

pub(in crate::tests) const TYPED_ROW_DBS: &[DbCase] = &[DbCase {
    number: 9720,
    ssb: "05 f8 25 10 00 00 00 11 04 01 10 04 02 01 00 02 00 01 00 03 00 06 04 00",
    image: "00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00",
    names: &[
        "items[1, 1]",
        "items[1, 2]",
        "items[1, 3]",
        "items[2, 1]",
        "items[2, 2]",
        "items[2, 3]",
    ],
}];
