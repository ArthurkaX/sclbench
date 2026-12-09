//! Typed FB instance aggregate actuals: synthetic oracle lift385.

use crate::tests::{Case, DbCase};

pub(in crate::tests) const TYPED_FB_ACTUAL_FCS: &[Case] = &[
    // The source writes `items : ARRAY[1..2,1..2] OF STRUCT item : STRUCT value : INT; END_STRUCT; END_STRUCT; FB9740.DB9742(arg := items[idx,2].item);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9743,
        code: "68 1d 68 2c 41 61 00 08 fb c2 00 02 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 02 60 0a 38 03 00 00 00 01 60 0d 38 03 00 00 00 10 60 0a 30 07 00 00 fb 78 26 0e 7e 46 00 00 70 02 7e 67 00 0a 68 46 87 00 00 00 7e 47 00 02 fe 0b 84 00 00 00 fb 7c fb 72 26 0c fb 7c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 15 00 00 00 05 01 10 05 02 01 00 02 00 01 00 02 00 11 05 01 11 05 01 05 05",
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
END_VAR
"#,
        source: r#"FUNCTION FC9743 : VOID
VAR_INPUT
  idx : INT;
END_VAR
VAR_TEMP
  items : ARRAY[1..2, 1..2] OF STRUCT
    item : STRUCT
      value : INT;
    END_STRUCT;
  END_STRUCT;
END_VAR
BEGIN
  FB9740.DB9742(arg := items[idx, 2].item);
END_FUNCTION
"#,
    },
];

pub(in crate::tests) const TYPED_FB_ACTUAL_FBS: &[Case] = &[
    // The source writes `arg : STRUCT value : INT; END_STRUCT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9740,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 00 7e 66 00 02 70 02 fb 68 00 02 be 5b 00 10 fe 04 70 02 fb 02 00 00 30 03 00 01 79 00 fb 06 00 00 68 2c 65 00",
        ssb: "01 00 00 05 00 00 00 11 03 01 05 03",
        declarations: r#"
VAR_IN_OUT
  arg : STRUCT 	
   value : INT ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB9740
VAR_IN_OUT
  arg : STRUCT
    value : INT;
  END_STRUCT;
END_VAR
BEGIN
  arg.value := arg.value + 1;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `items : ARRAY[1..2,1..2] OF STRUCT item : STRUCT value : INT; END_STRUCT; END_STRUCT; inst(arg := items[idx,2].item);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9741,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 00 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 02 60 0a 38 03 00 00 00 01 60 0d 38 03 00 00 00 10 60 0a fe 0d 60 0d fb 4d be 5e 00 10 70 02 7e 67 00 02 60 05 00 00 00 40 68 46 84 00 00 00 be 5f 00 20 fe 0a 00 10 fb 72 26 0c fe 0a ff f0 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 20 00 00 00 05 01 15 0c 26 11 04 01 11 03 01 05 03 10 04 02 01 00 02 00 01 00 02 00 11 04 01 11 04 01 05 04 00",
        declarations: r#"
VAR_INPUT
  idx : INT ;	
END_VAR
VAR
  inst : FB 9740;	
  items : ARRAY  [1 .. 2, 1 .. 2 ] OF STRUCT 	
   item : STRUCT 	
    value : INT ;	
   END_STRUCT ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB9741
VAR_INPUT
  idx : INT;
END_VAR
VAR
  inst : FB9740;
  items : ARRAY[1..2, 1..2] OF STRUCT
    item : STRUCT
      value : INT;
    END_STRUCT;
  END_STRUCT;
END_VAR
BEGIN
  inst(arg := items[idx, 2].item);
END_FUNCTION_BLOCK
"#,
    },
];

pub(in crate::tests) const TYPED_FB_ACTUAL_DBS: &[DbCase] = &[DbCase {
    number: 9742,
    ssb: "0a 0c 26 05 00 00 00 11 03 01 05 03",
    image: "00 00 00 00 00 00",
    names: &[],
}];
