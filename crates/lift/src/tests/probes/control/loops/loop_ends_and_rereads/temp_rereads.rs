//! TEMP bits read again after assignment, alone and after a combination of bits (FC14856-FC14863).

use crate::tests::Case;

pub(in crate::tests) const TEMP_REREAD_CASES: &[Case] = &[
    Case {
        number: 14856,
        code: "68 1d 68 2c 41 62 00 0e fb 80 00 16 41 60 00 0e 00 60 00 0e fb 92 00 2c 00 62 00 0e 68 2c 65 00",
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
FUNCTION FC14856 : VOID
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
  txb := xa;
  oxbo := txb;
END_FUNCTION
"#,
    },
    Case {
        number: 14857,
        code: "68 1d 68 2c 41 62 00 0e fb 80 00 16 41 60 00 0e fb 92 00 2c 00 62 00 0e 68 2c 65 00",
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
        source: r#"FUNCTION FC14857 : VOID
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
  txb := xa;
  oxbo := txb;
END_FUNCTION
"#,
    },
    Case {
        number: 14858,
        code: "68 1d 68 2c 68 1d 41 62 00 0e fb 80 00 16 41 60 00 0e 00 60 00 0e fb 92 00 2c 00 62 00 0e 68 2c 65 00",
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
FUNCTION FC14858 : VOID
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
  txb := xa;
  oxbo := txb;
END_FUNCTION
"#,
    },
    Case {
        number: 14859,
        code: "68 1d 68 2c 68 1d 41 62 00 0e fb 80 00 16 41 60 00 0e 00 60 00 0e fb 92 00 2c 00 62 00 0e 68 2c 65 00",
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
FUNCTION FC14859 : VOID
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
  txb := xa;
  oxbo := txb;
END_FUNCTION
"#,
    },
    Case {
        number: 14860,
        code: "68 1d 68 2c 41 62 00 0e 30 03 00 01 7e 66 00 00 fb 80 00 16 fb 80 00 18 41 60 00 0e 00 60 00 0e fb 92 00 2c 00 62 00 0e 68 2c 65 00",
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
FUNCTION FC14860 : VOID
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
  rec.mint := 1;
  txb := xa AND xb;
  oxbo := txb;
END_FUNCTION
"#,
    },
    Case {
        number: 14861,
        code: "68 1d 68 2c 41 62 00 0e 30 03 00 01 7e 66 00 00 fb 80 00 16 fb 80 00 18 41 60 00 0e fb 92 00 2c 00 62 00 0e 68 2c 65 00",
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
        source: r#"FUNCTION FC14861 : VOID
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
  rec.mint := 1;
  txb := xa AND xb;
  oxbo := txb;
END_FUNCTION
"#,
    },
    Case {
        number: 14862,
        code: "68 1d 68 2c 68 1d 41 62 00 0e 30 03 00 01 7e 66 00 00 fb 80 00 16 fb 80 00 18 41 60 00 0e 00 60 00 0e fb 92 00 2c 00 62 00 0e 68 2c 65 00",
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
FUNCTION FC14862 : VOID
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
  rec.mint := 1;
  txb := xa AND xb;
  oxbo := txb;
END_FUNCTION
"#,
    },
    Case {
        number: 14863,
        code: "68 1d 68 2c 68 1d 41 62 00 0e 30 03 00 01 7e 66 00 00 fb 80 00 16 fb 80 00 18 41 60 00 0e 00 60 00 0e fb 92 00 2c 00 62 00 0e 68 2c 65 00",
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
FUNCTION FC14863 : VOID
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
  rec.mint := 1;
  txb := xa AND xb;
  oxbo := txb;
END_FUNCTION
"#,
    },
];
