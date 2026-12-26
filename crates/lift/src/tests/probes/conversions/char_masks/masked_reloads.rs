//! A variable stored, kept in ACCU2 past a load masked with a constant and its
//! store, is loaded again only with Scl_CreateDebugInfo: `T #cnt; L #bsrc; AD
//! DW#16#FF; T #chv; L #cnt` with the option, `T #chv; TAK` without. Generated
//! by gen_tests.py from oracle runs lift671.

use crate::tests::Case;

pub(in crate::tests) const MASKED_RELOADS: &[Case] = &[
    Case {
        number: 14343,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 20 30 03 00 02 79 00 be 5e 00 20 be 59 00 00 68 36 00 00 00 ff be 5d 00 30 be 5a 00 20 30 03 00 0e 21 20 ff b8 ff ed be 59 00 30 be 5d 00 10 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 02 01 03 02 05 04 03 04 00",
        declarations: r#"
VAR_INPUT
  bsrc : BYTE ;	
END_VAR
VAR_OUTPUT
  outc : CHAR ;	
END_VAR
VAR
  cnt : INT ;	
  chv : CHAR ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB14343
VAR_INPUT
  bsrc : BYTE;
END_VAR
VAR_OUTPUT
  outc : CHAR;
END_VAR
VAR
  cnt : INT;
  chv : CHAR;
END_VAR
BEGIN
  REPEAT
    cnt := cnt + 2;
    chv := BYTE_TO_CHAR(bsrc);
  UNTIL cnt > 14
  END_REPEAT;
  outc := chv;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 14344,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 20 30 03 00 02 79 00 be 5e 00 20 be 59 00 00 68 36 00 00 00 ff be 5d 00 30 70 02 30 03 00 0e 21 20 ff b8 ff ee be 59 00 30 be 5d 00 10 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 02 01 03 02 05 04 03 04 00",
        declarations: r#"
VAR_INPUT
  bsrc : BYTE ;	
END_VAR
VAR_OUTPUT
  outc : CHAR ;	
END_VAR
VAR
  cnt : INT ;	
  chv : CHAR ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB14344
VAR_INPUT
  bsrc : BYTE;
END_VAR
VAR_OUTPUT
  outc : CHAR;
END_VAR
VAR
  cnt : INT;
  chv : CHAR;
END_VAR
BEGIN
  REPEAT
    cnt := cnt + 2;
    chv := BYTE_TO_CHAR(bsrc);
  UNTIL cnt > 14
  END_REPEAT;
  outc := chv;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 14345,
        code: "68 1d 68 2c 41 61 00 03 30 03 00 00 7e 66 00 00 7e 62 00 00 30 03 00 02 79 00 7e 66 00 00 fb c1 00 02 68 36 00 00 00 ff 7e 65 00 02 7e 62 00 00 30 03 00 0e 21 20 ff b8 ff ed 7e 61 00 02 fb c5 00 04 00 61 00 03 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 02 01 03 02 05 05 03 05 00",
        declarations: r#"
VAR_INPUT
  bsrc : BYTE ;	
END_VAR
VAR_OUTPUT
  outc : CHAR ;	
END_VAR
VAR_TEMP
  cnt : INT ;	
  chv : CHAR ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14345 : VOID
VAR_INPUT
  bsrc : BYTE;
END_VAR
VAR_OUTPUT
  outc : CHAR;
END_VAR
VAR_TEMP
  cnt : INT;
  chv : CHAR;
END_VAR
BEGIN
  cnt := 0;
  REPEAT
    cnt := cnt + 2;
    chv := BYTE_TO_CHAR(bsrc);
  UNTIL cnt > 14
  END_REPEAT;
  outc := chv;
END_FUNCTION
"#,
    },
    Case {
        number: 14346,
        code: "68 1d 68 2c 41 61 00 03 30 03 00 00 7e 66 00 00 7e 62 00 00 30 03 00 02 79 00 7e 66 00 00 fb c1 00 02 68 36 00 00 00 ff 7e 65 00 02 70 02 30 03 00 0e 21 20 ff b8 ff ee 7e 61 00 02 fb c5 00 04 00 61 00 03 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 02 01 03 02 05 05 03 05 00",
        declarations: r#"
VAR_INPUT
  bsrc : BYTE ;	
END_VAR
VAR_OUTPUT
  outc : CHAR ;	
END_VAR
VAR_TEMP
  cnt : INT ;	
  chv : CHAR ;	
END_VAR
"#,
        source: r#"FUNCTION FC14346 : VOID
VAR_INPUT
  bsrc : BYTE;
END_VAR
VAR_OUTPUT
  outc : CHAR;
END_VAR
VAR_TEMP
  cnt : INT;
  chv : CHAR;
END_VAR
BEGIN
  cnt := 0;
  REPEAT
    cnt := cnt + 2;
    chv := BYTE_TO_CHAR(bsrc);
  UNTIL cnt > 14
  END_REPEAT;
  outc := chv;
END_FUNCTION
"#,
    },
];
