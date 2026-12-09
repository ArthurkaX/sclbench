//! ANY actuals naming coincident STRUCTs: synthetic oracle lift386.

use crate::tests::Case;

pub(in crate::tests) const TYPED_ANY_FCS: &[Case] = &[
    // The source writes `items : ARRAY[1..2,1..2] OF STRUCT item : STRUCT value : INT; END_STRUCT; FC9801(arg := items[idx,2].item);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9800,
        code: "68 1d 68 2c 41 61 00 08 fb c2 00 02 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 02 60 0a 38 03 00 00 00 01 60 0d 38 03 00 00 00 10 60 0a 38 07 10 02 00 02 7e 67 00 0a 70 02 7e 67 00 14 70 02 30 07 00 00 7e 66 00 0e 7e 63 00 14 68 46 87 00 00 00 7e 67 00 10 fb 70 26 49 70 0b 00 04 87 00 00 50 00 61 00 08 68 2c 65 00",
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
        source: r#"FUNCTION FC9800 : VOID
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
  FC9801(arg := items[idx, 2]);
END_FUNCTION
"#,
    },
    Case {
        number: 9801,
        code: "68 1d 68 2c 41 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 16 01 00",
        declarations: r#"
VAR_INPUT
  arg : ANY ;	
END_VAR
"#,
        source: r#"FUNCTION FC9801 : VOID
VAR_INPUT
  arg : ANY;
END_VAR
BEGIN
END_FUNCTION
"#,
    },
    // The source writes `items : ARRAY[1..2,1..2] OF STRUCT item : STRUCT value : INT; END_STRUCT; FC9801(arg := items[idx,2]);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9802,
        code: "68 1d 68 2c 41 61 00 08 fb c2 00 02 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 02 60 0a 38 03 00 00 00 01 60 0d 38 03 00 00 00 10 60 0a 38 07 10 02 00 02 7e 67 00 0a 70 02 7e 67 00 14 70 02 30 07 00 00 7e 66 00 0e 7e 63 00 14 68 46 87 00 00 00 7e 67 00 10 fb 70 26 49 70 0b 00 04 87 00 00 50 00 61 00 08 68 2c 65 00",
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
        source: r#"FUNCTION FC9802 : VOID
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
  FC9801(arg := items[idx, 2]);
END_FUNCTION
"#,
    },
];
