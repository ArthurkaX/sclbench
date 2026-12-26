//! DINT_TO_TIME, DWORD/WORD, BYTE and INT/DINT conversions in comparisons (lift679; 14879-14884).

use crate::tests::Case;

pub(in crate::tests) const CONVERTED_COMPARISONS_WIDTHS: &[Case] = &[
    Case {
        number: 14879,
        code: "68 1d 68 2c 41 62 00 0e fb c3 00 06 fb c3 00 14 39 20 fb 92 00 2c fb c2 00 02 fb c6 00 1c 00 62 00 0e 68 2c 65 00",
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
        source: r#"FUNCTION FC14879 : VOID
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
  oxbo := DINT_TO_TIME(ixd) > ixt;
  oxi := ixi;
END_FUNCTION
"#,
    },
    Case {
        number: 14880,
        code: "68 1d 68 2c 41 62 00 0e fb c3 00 06 fb c3 00 2a 70 02 39 80 fb 92 00 2c fb c2 00 02 fb c6 00 1c 00 62 00 0e 68 2c 65 00",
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
        source: r#"FUNCTION FC14880 : VOID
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
  oxbo := oxdw = DINT_TO_DWORD(ixd);
  oxi := ixi;
END_FUNCTION
"#,
    },
    Case {
        number: 14881,
        code: "68 1d 68 2c 41 62 00 0e fb c3 00 2a fb c2 00 0e 70 02 21 80 fb 92 00 2c fb c2 00 02 fb c6 00 1c 00 62 00 0e 68 2c 65 00",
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
        source: r#"FUNCTION FC14881 : VOID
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
  oxbo := ixw = DWORD_TO_WORD(oxdw);
  oxi := ixi;
END_FUNCTION
"#,
    },
    Case {
        number: 14882,
        code: "68 1d 68 2c 41 62 00 0e fb c2 00 0e 68 34 00 ff fb c1 00 1a 70 02 21 80 fb 92 00 2c fb c2 00 02 fb c6 00 1c 00 62 00 0e 68 2c 65 00",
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
        source: r#"FUNCTION FC14882 : VOID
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
  oxbo := oxb = WORD_TO_BYTE(ixw);
  oxi := ixi;
END_FUNCTION
"#,
    },
    Case {
        number: 14883,
        code: "68 1d 68 2c 41 62 00 0e fb c3 00 06 fb c2 00 1c 70 02 21 80 fb 92 00 2c fb c2 00 02 fb c6 00 1c 00 62 00 0e 68 2c 65 00",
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
        source: r#"FUNCTION FC14883 : VOID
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
  oxbo := oxi = DINT_TO_INT(ixd);
  oxi := ixi;
END_FUNCTION
"#,
    },
    Case {
        number: 14884,
        code: "68 1d 68 2c 41 62 00 0e fb c2 00 02 68 1e fb c3 00 20 70 02 39 80 fb 92 00 2c fb c2 00 02 fb c6 00 1c 00 62 00 0e 68 2c 65 00",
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
        source: r#"FUNCTION FC14884 : VOID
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
  oxbo := oxd = INT_TO_DINT(ixi);
  oxi := ixi;
END_FUNCTION
"#,
    },
];
