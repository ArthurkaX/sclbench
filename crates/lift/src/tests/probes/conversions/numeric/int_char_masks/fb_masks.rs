//! FB statics storing CHAR_TO_BYTE(INT_TO_CHAR) and INT_TO_BYTE (FB14774-FB14779).

use crate::tests::Case;

pub(in crate::tests) const INT_CHAR_MASK_FBS: &[Case] = &[
    Case {
        number: 14774,
        code: "68 1d 68 2c 68 1d 41 62 00 0e be 5a 00 00 68 34 00 ff 7e 65 00 0f 7e 61 00 0f be 5d 01 e0 be 59 01 e0 be 5d 01 00 00 62 00 0e 68 2c 65 00",
        ssb: "01 00 00 47 00 00 00 05 01 05 01 07 01 07 01 07 01 08 01 04 01 04 01 03 01 0b 01 01 01 01 01 02 02 05 02 05 02 07 02 0b 02 0a 02 03 02 04 02 06 02 01 02 02 04 11 04 01 07 04 11 05 02 05 05 07 05 10 05 01 01 00 03 00 02 05 07 05 01 05",
        declarations: r#"
VAR_INPUT
  ixi : INT ;	
  iyi : INT ;	
  ixd : DINT ;	
  iyd : DINT ;	
  izd : DINT ;	
  ixr : REAL ;	
  ixw : WORD ;	
  iyw : WORD ;	
  ixc : CHAR ;	
  ixt : TIME ;	
  xa : BOOL ;	
  xb : BOOL ;	
END_VAR
VAR_OUTPUT
  oxb : BYTE ;	
  oxi : INT ;	
  oyi : INT ;	
  oxd : DINT ;	
  oxt : TIME ;	
  oxtd : TIME_OF_DAY ;	
  oxc : CHAR ;	
  oxw : WORD ;	
  oxdw : DWORD ;	
  oxbo : BOOL ;	
END_VAR
VAR
  sxb : BYTE ;	
  srec : STRUCT 	
   mdint : DINT ;	
  END_STRUCT ;	
END_VAR
VAR_TEMP
  rec : STRUCT 	
   mint : INT ;	
   mdint : DINT ;	
  END_STRUCT ;	
  arb : ARRAY  [1 .. 3 ] OF BYTE ;	
  txd : DINT ;	
  txb : BOOL ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB14774
VAR_INPUT
  ixi : INT;
  iyi : INT;
  ixd : DINT;
  iyd : DINT;
  izd : DINT;
  ixr : REAL;
  ixw : WORD;
  iyw : WORD;
  ixc : CHAR;
  ixt : TIME;
  xa : BOOL;
  xb : BOOL;
END_VAR
VAR_OUTPUT
  oxb : BYTE;
  oxi : INT;
  oyi : INT;
  oxd : DINT;
  oxt : TIME;
  oxtd : TIME_OF_DAY;
  oxc : CHAR;
  oxw : WORD;
  oxdw : DWORD;
  oxbo : BOOL;
END_VAR
VAR
  sxb : BYTE;
  srec : STRUCT
    mdint : DINT;
  END_STRUCT;
END_VAR
VAR_TEMP
  rec : STRUCT
    mint : INT;
    mdint : DINT;
  END_STRUCT;
  arb : ARRAY[1..3] OF BYTE;
  txd : DINT;
  txb : BOOL;
END_VAR
BEGIN
  sxb := CHAR_TO_BYTE(INT_TO_CHAR(ixi));
  oxb := sxb;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 14775,
        code: "68 1d 68 2c 68 1d 41 62 00 0e be 5a 00 00 68 2e 68 34 ff 00 70 02 ff 88 00 05 68 1c 41 62 00 0e 68 34 00 ff 7e 65 00 0f 68 1c 00 62 00 0e 68 2c 7e 61 00 0f be 5d 01 e0 68 1c 00 62 00 0e 68 2c be 59 01 e0 be 5d 01 00 68 1c 00 62 00 0e 68 2c 65 00",
        ssb: "01 00 00 47 00 00 00 05 01 05 01 07 01 07 01 07 01 08 01 04 01 04 01 03 01 0b 01 01 01 01 01 02 02 05 02 05 02 07 02 0b 02 0a 02 03 02 04 02 06 02 01 02 02 04 11 04 01 07 04 11 05 02 05 05 07 05 10 05 01 01 00 03 00 02 05 07 05 01 05",
        declarations: r#"
VAR_INPUT
  ixi : INT ;	
  iyi : INT ;	
  ixd : DINT ;	
  iyd : DINT ;	
  izd : DINT ;	
  ixr : REAL ;	
  ixw : WORD ;	
  iyw : WORD ;	
  ixc : CHAR ;	
  ixt : TIME ;	
  xa : BOOL ;	
  xb : BOOL ;	
END_VAR
VAR_OUTPUT
  oxb : BYTE ;	
  oxi : INT ;	
  oyi : INT ;	
  oxd : DINT ;	
  oxt : TIME ;	
  oxtd : TIME_OF_DAY ;	
  oxc : CHAR ;	
  oxw : WORD ;	
  oxdw : DWORD ;	
  oxbo : BOOL ;	
END_VAR
VAR
  sxb : BYTE ;	
  srec : STRUCT 	
   mdint : DINT ;	
  END_STRUCT ;	
END_VAR
VAR_TEMP
  rec : STRUCT 	
   mint : INT ;	
   mdint : DINT ;	
  END_STRUCT ;	
  arb : ARRAY  [1 .. 3 ] OF BYTE ;	
  txd : DINT ;	
  txb : BOOL ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB14775
VAR_INPUT
  ixi : INT;
  iyi : INT;
  ixd : DINT;
  iyd : DINT;
  izd : DINT;
  ixr : REAL;
  ixw : WORD;
  iyw : WORD;
  ixc : CHAR;
  ixt : TIME;
  xa : BOOL;
  xb : BOOL;
END_VAR
VAR_OUTPUT
  oxb : BYTE;
  oxi : INT;
  oyi : INT;
  oxd : DINT;
  oxt : TIME;
  oxtd : TIME_OF_DAY;
  oxc : CHAR;
  oxw : WORD;
  oxdw : DWORD;
  oxbo : BOOL;
END_VAR
VAR
  sxb : BYTE;
  srec : STRUCT
    mdint : DINT;
  END_STRUCT;
END_VAR
VAR_TEMP
  rec : STRUCT
    mint : INT;
    mdint : DINT;
  END_STRUCT;
  arb : ARRAY[1..3] OF BYTE;
  txd : DINT;
  txb : BOOL;
END_VAR
BEGIN
  sxb := CHAR_TO_BYTE(INT_TO_CHAR(ixi));
  oxb := sxb;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 14776,
        code: "68 1d 68 2c 41 62 00 0e be 5a 00 00 68 2e 68 34 ff 00 70 02 ff 88 00 05 68 1c 41 62 00 0e 68 34 00 ff 68 1c 00 62 00 0e 68 2c be 5d 01 e0 68 2c be 5d 01 00 68 2c 65 00",
        ssb: "01 00 00 47 00 00 00 05 01 05 01 07 01 07 01 07 01 08 01 04 01 04 01 03 01 0b 01 01 01 01 01 02 02 05 02 05 02 07 02 0b 02 0a 02 03 02 04 02 06 02 01 02 02 04 11 04 01 07 04 11 05 02 05 05 07 05 10 05 01 01 00 03 00 02 05 07 05 01 05",
        declarations: r#"
VAR_INPUT
  ixi : INT ;	
  iyi : INT ;	
  ixd : DINT ;	
  iyd : DINT ;	
  izd : DINT ;	
  ixr : REAL ;	
  ixw : WORD ;	
  iyw : WORD ;	
  ixc : CHAR ;	
  ixt : TIME ;	
  xa : BOOL ;	
  xb : BOOL ;	
END_VAR
VAR_OUTPUT
  oxb : BYTE ;	
  oxi : INT ;	
  oyi : INT ;	
  oxd : DINT ;	
  oxt : TIME ;	
  oxtd : TIME_OF_DAY ;	
  oxc : CHAR ;	
  oxw : WORD ;	
  oxdw : DWORD ;	
  oxbo : BOOL ;	
END_VAR
VAR
  sxb : BYTE ;	
  srec : STRUCT 	
   mdint : DINT ;	
  END_STRUCT ;	
END_VAR
VAR_TEMP
  rec : STRUCT 	
   mint : INT ;	
   mdint : DINT ;	
  END_STRUCT ;	
  arb : ARRAY  [1 .. 3 ] OF BYTE ;	
  txd : DINT ;	
  txb : BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB14776
VAR_INPUT
  ixi : INT;
  iyi : INT;
  ixd : DINT;
  iyd : DINT;
  izd : DINT;
  ixr : REAL;
  ixw : WORD;
  iyw : WORD;
  ixc : CHAR;
  ixt : TIME;
  xa : BOOL;
  xb : BOOL;
END_VAR
VAR_OUTPUT
  oxb : BYTE;
  oxi : INT;
  oyi : INT;
  oxd : DINT;
  oxt : TIME;
  oxtd : TIME_OF_DAY;
  oxc : CHAR;
  oxw : WORD;
  oxdw : DWORD;
  oxbo : BOOL;
END_VAR
VAR
  sxb : BYTE;
  srec : STRUCT
    mdint : DINT;
  END_STRUCT;
END_VAR
VAR_TEMP
  rec : STRUCT
    mint : INT;
    mdint : DINT;
  END_STRUCT;
  arb : ARRAY[1..3] OF BYTE;
  txd : DINT;
  txb : BOOL;
END_VAR
BEGIN
  sxb := CHAR_TO_BYTE(INT_TO_CHAR(ixi));
  oxb := sxb;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 14777,
        code: "68 1d 68 2c 68 1d 41 62 00 0e be 5a 00 00 7e 66 00 10 7e 62 00 10 68 34 00 ff be 5d 01 e0 be 59 01 e0 be 5d 01 00 00 62 00 0e 68 2c 65 00",
        ssb: "01 00 00 47 00 00 00 05 01 05 01 07 01 07 01 07 01 08 01 04 01 04 01 03 01 0b 01 01 01 01 01 02 02 05 02 05 02 07 02 0b 02 0a 02 03 02 04 02 06 02 01 02 02 04 11 04 01 07 04 11 05 02 05 05 07 05 10 05 01 01 00 03 00 02 05 07 05 01 05",
        declarations: r#"
VAR_INPUT
  ixi : INT ;	
  iyi : INT ;	
  ixd : DINT ;	
  iyd : DINT ;	
  izd : DINT ;	
  ixr : REAL ;	
  ixw : WORD ;	
  iyw : WORD ;	
  ixc : CHAR ;	
  ixt : TIME ;	
  xa : BOOL ;	
  xb : BOOL ;	
END_VAR
VAR_OUTPUT
  oxb : BYTE ;	
  oxi : INT ;	
  oyi : INT ;	
  oxd : DINT ;	
  oxt : TIME ;	
  oxtd : TIME_OF_DAY ;	
  oxc : CHAR ;	
  oxw : WORD ;	
  oxdw : DWORD ;	
  oxbo : BOOL ;	
END_VAR
VAR
  sxb : BYTE ;	
  srec : STRUCT 	
   mdint : DINT ;	
  END_STRUCT ;	
END_VAR
VAR_TEMP
  rec : STRUCT 	
   mint : INT ;	
   mdint : DINT ;	
  END_STRUCT ;	
  arb : ARRAY  [1 .. 3 ] OF BYTE ;	
  txd : DINT ;	
  txb : BOOL ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB14777
VAR_INPUT
  ixi : INT;
  iyi : INT;
  ixd : DINT;
  iyd : DINT;
  izd : DINT;
  ixr : REAL;
  ixw : WORD;
  iyw : WORD;
  ixc : CHAR;
  ixt : TIME;
  xa : BOOL;
  xb : BOOL;
END_VAR
VAR_OUTPUT
  oxb : BYTE;
  oxi : INT;
  oyi : INT;
  oxd : DINT;
  oxt : TIME;
  oxtd : TIME_OF_DAY;
  oxc : CHAR;
  oxw : WORD;
  oxdw : DWORD;
  oxbo : BOOL;
END_VAR
VAR
  sxb : BYTE;
  srec : STRUCT
    mdint : DINT;
  END_STRUCT;
END_VAR
VAR_TEMP
  rec : STRUCT
    mint : INT;
    mdint : DINT;
  END_STRUCT;
  arb : ARRAY[1..3] OF BYTE;
  txd : DINT;
  txb : BOOL;
END_VAR
BEGIN
  sxb := INT_TO_BYTE(ixi);
  oxb := sxb;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 14778,
        code: "68 1d 68 2c 68 1d 41 62 00 0e be 5a 00 00 7e 66 00 10 7e 62 00 10 68 2e 68 34 ff 00 70 02 ff 88 00 05 68 1c 41 62 00 0e 68 34 00 ff be 5d 01 e0 68 1c 00 62 00 0e 68 2c be 59 01 e0 be 5d 01 00 68 1c 00 62 00 0e 68 2c 65 00",
        ssb: "01 00 00 47 00 00 00 05 01 05 01 07 01 07 01 07 01 08 01 04 01 04 01 03 01 0b 01 01 01 01 01 02 02 05 02 05 02 07 02 0b 02 0a 02 03 02 04 02 06 02 01 02 02 04 11 04 01 07 04 11 05 02 05 05 07 05 10 05 01 01 00 03 00 02 05 07 05 01 05",
        declarations: r#"
VAR_INPUT
  ixi : INT ;	
  iyi : INT ;	
  ixd : DINT ;	
  iyd : DINT ;	
  izd : DINT ;	
  ixr : REAL ;	
  ixw : WORD ;	
  iyw : WORD ;	
  ixc : CHAR ;	
  ixt : TIME ;	
  xa : BOOL ;	
  xb : BOOL ;	
END_VAR
VAR_OUTPUT
  oxb : BYTE ;	
  oxi : INT ;	
  oyi : INT ;	
  oxd : DINT ;	
  oxt : TIME ;	
  oxtd : TIME_OF_DAY ;	
  oxc : CHAR ;	
  oxw : WORD ;	
  oxdw : DWORD ;	
  oxbo : BOOL ;	
END_VAR
VAR
  sxb : BYTE ;	
  srec : STRUCT 	
   mdint : DINT ;	
  END_STRUCT ;	
END_VAR
VAR_TEMP
  rec : STRUCT 	
   mint : INT ;	
   mdint : DINT ;	
  END_STRUCT ;	
  arb : ARRAY  [1 .. 3 ] OF BYTE ;	
  txd : DINT ;	
  txb : BOOL ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB14778
VAR_INPUT
  ixi : INT;
  iyi : INT;
  ixd : DINT;
  iyd : DINT;
  izd : DINT;
  ixr : REAL;
  ixw : WORD;
  iyw : WORD;
  ixc : CHAR;
  ixt : TIME;
  xa : BOOL;
  xb : BOOL;
END_VAR
VAR_OUTPUT
  oxb : BYTE;
  oxi : INT;
  oyi : INT;
  oxd : DINT;
  oxt : TIME;
  oxtd : TIME_OF_DAY;
  oxc : CHAR;
  oxw : WORD;
  oxdw : DWORD;
  oxbo : BOOL;
END_VAR
VAR
  sxb : BYTE;
  srec : STRUCT
    mdint : DINT;
  END_STRUCT;
END_VAR
VAR_TEMP
  rec : STRUCT
    mint : INT;
    mdint : DINT;
  END_STRUCT;
  arb : ARRAY[1..3] OF BYTE;
  txd : DINT;
  txb : BOOL;
END_VAR
BEGIN
  sxb := INT_TO_BYTE(ixi);
  oxb := sxb;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 14779,
        code: "68 1d 68 2c 41 62 00 0e be 5a 00 00 68 2e 68 34 ff 00 70 02 ff 88 00 05 68 1c 41 62 00 0e 68 34 00 ff be 5d 01 e0 68 1c 00 62 00 0e 68 2c be 5d 01 00 68 2c 65 00",
        ssb: "01 00 00 47 00 00 00 05 01 05 01 07 01 07 01 07 01 08 01 04 01 04 01 03 01 0b 01 01 01 01 01 02 02 05 02 05 02 07 02 0b 02 0a 02 03 02 04 02 06 02 01 02 02 04 11 04 01 07 04 11 05 02 05 05 07 05 10 05 01 01 00 03 00 02 05 07 05 01 05",
        declarations: r#"
VAR_INPUT
  ixi : INT ;	
  iyi : INT ;	
  ixd : DINT ;	
  iyd : DINT ;	
  izd : DINT ;	
  ixr : REAL ;	
  ixw : WORD ;	
  iyw : WORD ;	
  ixc : CHAR ;	
  ixt : TIME ;	
  xa : BOOL ;	
  xb : BOOL ;	
END_VAR
VAR_OUTPUT
  oxb : BYTE ;	
  oxi : INT ;	
  oyi : INT ;	
  oxd : DINT ;	
  oxt : TIME ;	
  oxtd : TIME_OF_DAY ;	
  oxc : CHAR ;	
  oxw : WORD ;	
  oxdw : DWORD ;	
  oxbo : BOOL ;	
END_VAR
VAR
  sxb : BYTE ;	
  srec : STRUCT 	
   mdint : DINT ;	
  END_STRUCT ;	
END_VAR
VAR_TEMP
  rec : STRUCT 	
   mint : INT ;	
   mdint : DINT ;	
  END_STRUCT ;	
  arb : ARRAY  [1 .. 3 ] OF BYTE ;	
  txd : DINT ;	
  txb : BOOL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB14779
VAR_INPUT
  ixi : INT;
  iyi : INT;
  ixd : DINT;
  iyd : DINT;
  izd : DINT;
  ixr : REAL;
  ixw : WORD;
  iyw : WORD;
  ixc : CHAR;
  ixt : TIME;
  xa : BOOL;
  xb : BOOL;
END_VAR
VAR_OUTPUT
  oxb : BYTE;
  oxi : INT;
  oyi : INT;
  oxd : DINT;
  oxt : TIME;
  oxtd : TIME_OF_DAY;
  oxc : CHAR;
  oxw : WORD;
  oxdw : DWORD;
  oxbo : BOOL;
END_VAR
VAR
  sxb : BYTE;
  srec : STRUCT
    mdint : DINT;
  END_STRUCT;
END_VAR
VAR_TEMP
  rec : STRUCT
    mint : INT;
    mdint : DINT;
  END_STRUCT;
  arb : ARRAY[1..3] OF BYTE;
  txd : DINT;
  txb : BOOL;
END_VAR
BEGIN
  sxb := INT_TO_BYTE(ixi);
  oxb := sxb;
END_FUNCTION_BLOCK
"#,
    },
];
