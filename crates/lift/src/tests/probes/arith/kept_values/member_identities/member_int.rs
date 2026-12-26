//! A TEMP STRUCT INT member added to 0, with the bare member control (FC14712-FC14715).

use crate::tests::Case;

pub(in crate::tests) const MEMBER_IDENTITIES_INT: &[Case] = &[
    Case {
        number: 14712,
        code: "68 1d 68 2c 41 62 00 0e 7e 62 00 00 30 03 00 00 79 00 fb c6 00 1c 68 2c 65 00",
        ssb: "01 00 00 40 00 00 00 05 01 05 01 07 01 07 01 07 01 08 01 04 01 04 01 03 01 0b 01 01 01 01 01 02 02 05 02 05 02 07 02 0b 02 0a 02 03 02 04 02 06 02 01 02 11 05 02 05 05 07 05 10 05 01 01 00 03 00 02 05 07 05 01 05 00",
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
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14712 : VOID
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
  oxi := rec.mint + 0;
END_FUNCTION
"#,
    },
    // The source writes `oxi := rec.mint + 0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14713,
        code: "68 1d 68 2c 41 62 00 0e 7e 62 00 00 fb c6 00 1c 68 2c 65 00",
        ssb: "01 00 00 40 00 00 00 05 01 05 01 07 01 07 01 07 01 08 01 04 01 04 01 03 01 0b 01 01 01 01 01 02 02 05 02 05 02 07 02 0b 02 0a 02 03 02 04 02 06 02 01 02 11 05 02 05 05 07 05 10 05 01 01 00 03 00 02 05 07 05 01 05 00",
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
        source: r#"FUNCTION FC14713 : VOID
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
  oxi := rec.mint;
END_FUNCTION
"#,
    },
    Case {
        number: 14714,
        code: "68 1d 68 2c 68 1d 41 62 00 0e 7e 62 00 00 30 03 00 00 79 00 fb c6 00 1c 00 62 00 0e 68 2c 65 00",
        ssb: "01 00 00 40 00 00 00 05 01 05 01 07 01 07 01 07 01 08 01 04 01 04 01 03 01 0b 01 01 01 01 01 02 02 05 02 05 02 07 02 0b 02 0a 02 03 02 04 02 06 02 01 02 11 05 02 05 05 07 05 10 05 01 01 00 03 00 02 05 07 05 01 05 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14714 : VOID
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
  oxi := rec.mint + 0;
END_FUNCTION
"#,
    },
    // The source writes `oxi := rec.mint + 0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14715,
        code: "68 1d 68 2c 68 1d 41 62 00 0e 7e 62 00 00 fb c6 00 1c 00 62 00 0e 68 2c 65 00",
        ssb: "01 00 00 40 00 00 00 05 01 05 01 07 01 07 01 07 01 08 01 04 01 04 01 03 01 0b 01 01 01 01 01 02 02 05 02 05 02 07 02 0b 02 0a 02 03 02 04 02 06 02 01 02 11 05 02 05 05 07 05 10 05 01 01 00 03 00 02 05 07 05 01 05 00",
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
FUNCTION FC14715 : VOID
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
  oxi := rec.mint;
END_FUNCTION
"#,
    },
];
