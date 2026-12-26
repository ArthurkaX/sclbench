//! ARRAY OF STRING elements copied to or from other elements, through variables and DB fields (FC35083-FC35122).

use crate::tests::Case;

pub(in crate::tests) const STRING_LITERAL_COPIES: &[Case] = &[
    Case {
        number: 35083,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 04 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a 7e 67 00 02 7e 63 00 02 38 03 00 00 00 b0 60 0d 7e 67 00 02 fb c2 00 02 68 1e 7e 67 00 06 7e 63 00 06 38 03 00 00 00 01 60 09 7e 67 00 06 7e 63 00 06 38 03 00 00 00 60 60 0a 7e 67 00 06 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 08 fe 63 00 02 fb 79 88 b8 be 57 00 08 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 28 fe 63 00 02 be 57 00 28 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 02 00 48 fe 63 00 02 be 56 00 48 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 01 00 58 fe 63 00 02 be 55 00 58 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35083 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  DB35000.names[j] := arr[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35084,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a 38 03 00 00 00 b0 60 0d fb c2 00 02 68 1e 70 02 7e 67 00 02 70 02 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a fb cb 00 06 fe 04 70 02 7e 67 00 06 70 02 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 08 fe 63 00 02 fb 79 88 b8 be 57 00 08 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 28 fe 63 00 02 be 57 00 28 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 02 00 48 fe 63 00 02 be 56 00 48 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 01 00 58 fe 63 00 02 be 55 00 58 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35084 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  DB35000.names[j] := arr[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35085,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c2 00 02 68 1e 70 02 7e 67 00 02 70 02 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb cb 00 06 fe 04 70 02 7e 67 00 06 70 02 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 08 fe 63 00 02 fb 79 88 b8 be 57 00 08 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 28 fe 63 00 02 be 57 00 28 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 02 00 48 fe 63 00 02 be 56 00 48 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 01 00 58 fe 63 00 02 be 55 00 58 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35085 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  DB35000.names[j] := arr[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35086,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 04 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 fb c2 00 02 68 1e 7e 67 00 06 7e 63 00 06 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 06 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 06 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 7e 63 00 06 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 08 fe 63 00 02 fb 79 88 b8 be 57 00 08 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 28 fe 63 00 02 be 57 00 28 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 02 00 48 fe 63 00 02 be 56 00 48 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 01 00 58 fe 63 00 02 be 55 00 58 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35086 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  DB35000.names[j] := arr[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35087,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 04 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 20 60 0a 7e 67 00 02 7e 63 00 02 38 03 00 00 02 30 60 0d 7e 67 00 02 fb c2 00 02 68 1e 7e 67 00 06 7e 63 00 06 38 03 00 00 00 01 60 09 7e 67 00 06 7e 63 00 06 38 03 00 00 00 20 60 0a 7e 67 00 06 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 02 00 08 fe 63 00 02 fb 79 88 b8 be 56 00 08 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 01 00 18 fe 63 00 02 be 55 00 18 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 02 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [2 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35087 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[2];
END_VAR
BEGIN
  DB35000.shorts[j] := arr[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35088,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 20 60 0a 38 03 00 00 02 30 60 0d fb c2 00 02 68 1e 70 02 7e 67 00 02 70 02 38 03 ff ff ff ff 60 0d 38 03 00 00 00 20 60 0a fb cb 00 06 fe 04 70 02 7e 67 00 06 70 02 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 02 00 08 fe 63 00 02 fb 79 88 b8 be 56 00 08 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 01 00 18 fe 63 00 02 be 55 00 18 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 02 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [2 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35088 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[2];
END_VAR
BEGIN
  DB35000.shorts[j] := arr[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35089,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 20 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 02 30 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c2 00 02 68 1e 70 02 7e 67 00 02 70 02 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 20 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb cb 00 06 fe 04 70 02 7e 67 00 06 70 02 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 02 00 08 fe 63 00 02 fb 79 88 b8 be 56 00 08 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 01 00 18 fe 63 00 02 be 55 00 18 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 02 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [2 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35089 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[2];
END_VAR
BEGIN
  DB35000.shorts[j] := arr[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35090,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 04 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 20 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 02 30 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 fb c2 00 02 68 1e 7e 67 00 06 7e 63 00 06 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 06 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 06 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 7e 63 00 06 38 03 00 00 00 20 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 02 00 08 fe 63 00 02 fb 79 88 b8 be 56 00 08 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 01 00 18 fe 63 00 02 be 55 00 18 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 02 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [2 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35090 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[2];
END_VAR
BEGIN
  DB35000.shorts[j] := arr[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35091,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 04 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 c0 60 0a 7e 67 00 02 38 03 00 00 02 c0 7e 63 00 02 60 0d 7e 67 00 02 fb c2 00 02 68 1e 7e 67 00 06 7e 63 00 06 38 03 00 00 00 01 60 09 7e 67 00 06 7e 63 00 06 38 03 00 00 00 b0 60 0a 7e 67 00 06 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 08 fe 63 00 02 fb 79 88 b8 be 57 00 08 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 28 fe 63 00 02 be 57 00 28 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 48 fe 63 00 02 be 57 00 48 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 68 fe 63 00 02 be 57 00 68 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 88 fe 63 00 02 be 57 00 88 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 01 00 a8 fe 63 00 02 be 55 00 a8 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 14 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [20 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35091 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[20];
END_VAR
BEGIN
  DB35000.recs[j].txt := arr[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35092,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 c0 60 0a 38 03 00 00 02 c0 60 0d fb c2 00 02 68 1e 70 02 7e 67 00 02 70 02 38 03 ff ff ff ff 60 0d 38 03 00 00 00 b0 60 0a fb cb 00 06 fe 04 70 02 7e 67 00 06 70 02 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 08 fe 63 00 02 fb 79 88 b8 be 57 00 08 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 28 fe 63 00 02 be 57 00 28 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 48 fe 63 00 02 be 57 00 48 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 68 fe 63 00 02 be 57 00 68 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 88 fe 63 00 02 be 57 00 88 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 01 00 a8 fe 63 00 02 be 55 00 a8 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 14 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [20 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35092 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[20];
END_VAR
BEGIN
  DB35000.recs[j].txt := arr[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35093,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 03 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 c0 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 02 c0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c2 00 02 68 1e 70 02 7e 67 00 02 70 02 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 b0 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb cb 00 06 fe 04 70 02 7e 67 00 06 70 02 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 08 fe 63 00 02 fb 79 88 b8 be 57 00 08 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 28 fe 63 00 02 be 57 00 28 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 48 fe 63 00 02 be 57 00 48 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 68 fe 63 00 02 be 57 00 68 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 88 fe 63 00 02 be 57 00 88 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 01 00 a8 fe 63 00 02 be 55 00 a8 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 14 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [20 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35093 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[20];
END_VAR
BEGIN
  DB35000.recs[j].txt := arr[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35094,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 04 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 03 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 c0 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 38 03 00 00 02 c0 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 fb c2 00 02 68 1e 7e 67 00 06 7e 63 00 06 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 06 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 06 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 7e 63 00 06 38 03 00 00 00 b0 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 08 fe 63 00 02 fb 79 88 b8 be 57 00 08 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 28 fe 63 00 02 be 57 00 28 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 48 fe 63 00 02 be 57 00 48 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 68 fe 63 00 02 be 57 00 68 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 88 fe 63 00 02 be 57 00 88 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 01 00 a8 fe 63 00 02 be 55 00 a8 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 14 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [20 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35094 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[20];
END_VAR
BEGIN
  DB35000.recs[j].txt := arr[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35095,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 04 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a 7e 67 00 02 7e 63 00 02 38 03 00 00 00 b0 60 0d 7e 67 00 02 fb c2 00 02 68 1e 7e 67 00 06 7e 63 00 06 38 03 00 00 00 01 60 09 7e 67 00 06 7e 63 00 06 38 03 00 00 00 60 60 0a 7e 67 00 06 7e 63 00 06 38 03 00 00 00 b0 60 0d 7e 67 00 06 38 07 10 13 00 01 7e 67 00 0a 30 07 88 b8 7e 66 00 0e 7e 63 00 06 68 46 84 00 00 00 7e 67 00 10 28 0a fe 63 00 02 fb 78 88 b8 be 45 00 00 38 07 10 13 00 01 7e 67 00 14 30 07 88 b8 7e 66 00 18 7e 63 00 02 68 46 84 00 00 00 7e 67 00 1a fb 74 00 14 70 0b 00 08 87 00 00 50 87 00 01 10 87 00 00 a0 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35095 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := DB35000.names[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35096,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a 38 03 00 00 00 b0 60 0d fb c2 00 02 68 1e 70 02 7e 67 00 02 70 02 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a 38 03 00 00 00 b0 60 0d 38 07 10 13 00 01 7e 67 00 06 70 02 7e 67 00 1a 70 02 30 07 88 b8 7e 66 00 0a 7e 63 00 1a 68 46 84 00 00 00 7e 67 00 0c 28 0a fe 63 00 02 fb 78 88 b8 be 45 00 00 38 07 10 13 00 01 7e 67 00 10 30 07 88 b8 7e 66 00 14 7e 63 00 02 68 46 84 00 00 00 7e 67 00 16 fb 74 00 14 70 0b 00 08 87 00 00 30 87 00 01 10 87 00 00 80 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35096 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := DB35000.names[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35097,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c2 00 02 68 1e 70 02 7e 67 00 02 70 02 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 07 10 13 00 01 7e 67 00 06 70 02 7e 67 00 1a 70 02 30 07 88 b8 7e 66 00 0a 7e 63 00 1a 68 46 84 00 00 00 7e 67 00 0c 28 0a fe 63 00 02 fb 78 88 b8 be 45 00 00 38 07 10 13 00 01 7e 67 00 10 30 07 88 b8 7e 66 00 14 7e 63 00 02 68 46 84 00 00 00 7e 67 00 16 fb 74 00 14 70 0b 00 08 87 00 00 30 87 00 01 10 87 00 00 80 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35097 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := DB35000.names[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35098,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 04 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 fb c2 00 02 68 1e 7e 67 00 06 7e 63 00 06 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 06 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 06 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 7e 63 00 06 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 7e 63 00 06 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 38 07 10 13 00 01 7e 67 00 0a 30 07 88 b8 7e 66 00 0e 7e 63 00 06 68 46 84 00 00 00 7e 67 00 10 28 0a fe 63 00 02 fb 78 88 b8 be 45 00 00 38 07 10 13 00 01 7e 67 00 14 30 07 88 b8 7e 66 00 18 7e 63 00 02 68 46 84 00 00 00 7e 67 00 1a fb 74 00 14 70 0b 00 08 87 00 00 50 87 00 01 10 87 00 00 a0 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35098 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := DB35000.names[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35099,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 04 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 20 60 0a 7e 67 00 02 7e 63 00 02 38 03 00 00 02 30 60 0d 7e 67 00 02 fb c2 00 02 68 1e 7e 67 00 06 7e 63 00 06 38 03 00 00 00 01 60 09 7e 67 00 06 7e 63 00 06 38 03 00 00 00 20 60 0a 7e 67 00 06 7e 63 00 06 38 03 00 00 02 30 60 0d 7e 67 00 06 38 07 10 13 00 01 7e 67 00 0a 30 07 88 b8 7e 66 00 0e 7e 63 00 06 68 46 84 00 00 00 7e 67 00 10 28 02 fe 63 00 02 fb 78 88 b8 be 45 00 00 38 07 10 13 00 01 7e 67 00 14 30 07 88 b8 7e 66 00 18 7e 63 00 02 68 46 84 00 00 00 7e 67 00 1a fb 74 00 14 70 0b 00 08 87 00 00 50 87 00 01 10 87 00 00 a0 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35099 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.shorts[j] := DB35000.shorts[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35100,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 20 60 0a 38 03 00 00 02 30 60 0d fb c2 00 02 68 1e 70 02 7e 67 00 02 70 02 38 03 ff ff ff ff 60 0d 38 03 00 00 00 20 60 0a 38 03 00 00 02 30 60 0d 38 07 10 13 00 01 7e 67 00 06 70 02 7e 67 00 1a 70 02 30 07 88 b8 7e 66 00 0a 7e 63 00 1a 68 46 84 00 00 00 7e 67 00 0c 28 02 fe 63 00 02 fb 78 88 b8 be 45 00 00 38 07 10 13 00 01 7e 67 00 10 30 07 88 b8 7e 66 00 14 7e 63 00 02 68 46 84 00 00 00 7e 67 00 16 fb 74 00 14 70 0b 00 08 87 00 00 30 87 00 01 10 87 00 00 80 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35100 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.shorts[j] := DB35000.shorts[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35101,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 20 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 02 30 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c2 00 02 68 1e 70 02 7e 67 00 02 70 02 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 20 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 02 30 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 07 10 13 00 01 7e 67 00 06 70 02 7e 67 00 1a 70 02 30 07 88 b8 7e 66 00 0a 7e 63 00 1a 68 46 84 00 00 00 7e 67 00 0c 28 02 fe 63 00 02 fb 78 88 b8 be 45 00 00 38 07 10 13 00 01 7e 67 00 10 30 07 88 b8 7e 66 00 14 7e 63 00 02 68 46 84 00 00 00 7e 67 00 16 fb 74 00 14 70 0b 00 08 87 00 00 30 87 00 01 10 87 00 00 80 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35101 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.shorts[j] := DB35000.shorts[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35102,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 04 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 20 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 02 30 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 fb c2 00 02 68 1e 7e 67 00 06 7e 63 00 06 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 06 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 06 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 7e 63 00 06 38 03 00 00 00 20 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 7e 63 00 06 38 03 00 00 02 30 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 38 07 10 13 00 01 7e 67 00 0a 30 07 88 b8 7e 66 00 0e 7e 63 00 06 68 46 84 00 00 00 7e 67 00 10 28 02 fe 63 00 02 fb 78 88 b8 be 45 00 00 38 07 10 13 00 01 7e 67 00 14 30 07 88 b8 7e 66 00 18 7e 63 00 02 68 46 84 00 00 00 7e 67 00 1a fb 74 00 14 70 0b 00 08 87 00 00 50 87 00 01 10 87 00 00 a0 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35102 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.shorts[j] := DB35000.shorts[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35103,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 04 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 c0 60 0a 7e 67 00 02 38 03 00 00 02 c0 7e 63 00 02 60 0d 7e 67 00 02 fb c2 00 02 68 1e 7e 67 00 06 7e 63 00 06 38 03 00 00 00 01 60 09 7e 67 00 06 7e 63 00 06 38 03 00 00 00 c0 60 0a 7e 67 00 06 38 03 00 00 02 c0 7e 63 00 06 60 0d 7e 67 00 06 38 07 10 13 00 01 7e 67 00 0a 30 07 88 b8 7e 66 00 0e 7e 63 00 06 68 46 84 00 00 00 7e 67 00 10 28 14 fe 63 00 02 fb 78 88 b8 be 45 00 00 38 07 10 13 00 01 7e 67 00 14 30 07 88 b8 7e 66 00 18 7e 63 00 02 68 46 84 00 00 00 7e 67 00 1a fb 74 00 14 70 0b 00 08 87 00 00 50 87 00 01 10 87 00 00 a0 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35103 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.recs[j].txt := DB35000.recs[i].txt;
END_FUNCTION
"#,
    },
    Case {
        number: 35104,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 c0 60 0a 38 03 00 00 02 c0 60 0d fb c2 00 02 68 1e 70 02 7e 67 00 02 70 02 38 03 ff ff ff ff 60 0d 38 03 00 00 00 c0 60 0a 38 03 00 00 02 c0 60 0d 38 07 10 13 00 01 7e 67 00 06 70 02 7e 67 00 1a 70 02 30 07 88 b8 7e 66 00 0a 7e 63 00 1a 68 46 84 00 00 00 7e 67 00 0c 28 14 fe 63 00 02 fb 78 88 b8 be 45 00 00 38 07 10 13 00 01 7e 67 00 10 30 07 88 b8 7e 66 00 14 7e 63 00 02 68 46 84 00 00 00 7e 67 00 16 fb 74 00 14 70 0b 00 08 87 00 00 30 87 00 01 10 87 00 00 80 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35104 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.recs[j].txt := DB35000.recs[i].txt;
END_FUNCTION
"#,
    },
    Case {
        number: 35105,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 03 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 c0 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 02 c0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c2 00 02 68 1e 70 02 7e 67 00 02 70 02 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 03 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 c0 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 02 c0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 07 10 13 00 01 7e 67 00 06 70 02 7e 67 00 1a 70 02 30 07 88 b8 7e 66 00 0a 7e 63 00 1a 68 46 84 00 00 00 7e 67 00 0c 28 14 fe 63 00 02 fb 78 88 b8 be 45 00 00 38 07 10 13 00 01 7e 67 00 10 30 07 88 b8 7e 66 00 14 7e 63 00 02 68 46 84 00 00 00 7e 67 00 16 fb 74 00 14 70 0b 00 08 87 00 00 30 87 00 01 10 87 00 00 80 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35105 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.recs[j].txt := DB35000.recs[i].txt;
END_FUNCTION
"#,
    },
    Case {
        number: 35106,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 04 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 03 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 c0 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 38 03 00 00 02 c0 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 fb c2 00 02 68 1e 7e 67 00 06 7e 63 00 06 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 06 38 03 00 00 00 03 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 06 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 7e 63 00 06 38 03 00 00 00 c0 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 38 03 00 00 02 c0 7e 63 00 06 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 38 07 10 13 00 01 7e 67 00 0a 30 07 88 b8 7e 66 00 0e 7e 63 00 06 68 46 84 00 00 00 7e 67 00 10 28 14 fe 63 00 02 fb 78 88 b8 be 45 00 00 38 07 10 13 00 01 7e 67 00 14 30 07 88 b8 7e 66 00 18 7e 63 00 02 68 46 84 00 00 00 7e 67 00 1a fb 74 00 14 70 0b 00 08 87 00 00 50 87 00 01 10 87 00 00 a0 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35106 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.recs[j].txt := DB35000.recs[i].txt;
END_FUNCTION
"#,
    },
    Case {
        number: 35107,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 04 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a 7e 67 00 02 fb c2 00 02 68 1e 7e 67 00 06 7e 63 00 06 38 03 00 00 00 01 60 09 7e 67 00 06 7e 63 00 06 38 03 00 00 00 60 60 0a 7e 67 00 06 7e 63 00 06 38 03 00 00 00 b0 60 0d 7e 67 00 06 fe 63 00 06 fb 78 88 b8 be 43 00 08 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 07 00 08 fe 63 00 06 fb 79 88 b8 be 53 00 28 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 07 00 28 fe 63 00 06 be 52 00 48 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 06 00 48 fe 63 00 06 be 51 00 58 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 05 00 58 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35107 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := DB35000.names[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35108,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a fb c2 00 02 68 1e 70 02 7e 67 00 02 70 02 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a 38 03 00 00 00 b0 60 0d fe 04 fb 78 88 b8 be 43 00 08 7e 67 00 0a 70 02 7e 67 00 0e 70 02 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 07 00 08 fe 63 00 0e fb 79 88 b8 be 53 00 28 7e 67 00 0a fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 07 00 28 fe 63 00 0e be 52 00 48 7e 67 00 0a fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 06 00 48 fe 63 00 0e be 51 00 58 7e 67 00 0a fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 05 00 58 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35108 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := DB35000.names[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35109,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c2 00 02 68 1e 70 02 7e 67 00 02 70 02 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fe 04 fb 78 88 b8 be 43 00 08 7e 67 00 0a 70 02 7e 67 00 0e 70 02 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 07 00 08 fe 63 00 0e fb 79 88 b8 be 53 00 28 7e 67 00 0a fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 07 00 28 fe 63 00 0e be 52 00 48 7e 67 00 0a fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 06 00 48 fe 63 00 0e be 51 00 58 7e 67 00 0a fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 05 00 58 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35109 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := DB35000.names[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35110,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 04 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 fb c2 00 02 68 1e 7e 67 00 06 7e 63 00 06 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 06 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 06 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 7e 63 00 06 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 7e 63 00 06 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 fe 63 00 06 fb 78 88 b8 be 43 00 08 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 07 00 08 fe 63 00 06 fb 79 88 b8 be 53 00 28 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 07 00 28 fe 63 00 06 be 52 00 48 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 06 00 48 fe 63 00 06 be 51 00 58 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 05 00 58 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35110 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := DB35000.names[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35111,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 04 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a 7e 67 00 02 fb c2 00 02 68 1e 7e 67 00 06 7e 63 00 06 38 03 00 00 00 01 60 09 7e 67 00 06 7e 63 00 06 38 03 00 00 00 60 60 0a 7e 67 00 06 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 08 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 07 00 08 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 28 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 07 00 28 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 02 00 48 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 06 00 48 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 01 00 58 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 05 00 58 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35111 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := arr[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35112,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a fb c2 00 02 68 1e 70 02 7e 67 00 02 70 02 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a fb cb 00 06 fe 04 70 02 7e 67 00 06 70 02 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 08 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 07 00 08 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 28 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 07 00 28 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 02 00 48 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 06 00 48 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 01 00 58 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 05 00 58 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35112 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := arr[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35113,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c2 00 02 68 1e 70 02 7e 67 00 02 70 02 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb cb 00 06 fe 04 70 02 7e 67 00 06 70 02 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 08 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 07 00 08 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 28 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 07 00 28 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 02 00 48 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 06 00 48 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 01 00 58 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 05 00 58 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35113 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := arr[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35114,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 04 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 fb c2 00 02 68 1e 7e 67 00 06 7e 63 00 06 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 06 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 06 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 7e 63 00 06 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 08 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 07 00 08 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 28 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 07 00 28 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 02 00 48 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 06 00 48 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 01 00 58 7e 67 00 0e fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0e fb 05 00 58 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35114 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := arr[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35115,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 04 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a 7e 67 00 02 7e 63 00 02 38 03 00 00 00 b0 60 0d 7e 67 00 02 38 07 10 13 00 01 7e 67 00 06 30 07 88 b8 7e 66 00 0a 38 07 84 00 01 10 7e 67 00 0c 28 0a fe 63 00 02 fb 78 88 b8 be 45 00 00 38 07 10 13 00 01 7e 67 00 10 30 07 88 b8 7e 66 00 14 7e 63 00 02 68 46 84 00 00 00 7e 67 00 16 fb 74 00 14 70 0b 00 08 87 00 00 30 87 00 00 f0 87 00 00 80 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35115 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := DB35000.names[2];
END_FUNCTION
"#,
    },
    Case {
        number: 35116,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a 38 03 00 00 00 b0 60 0d 38 07 10 13 00 01 7e 67 00 02 70 02 7e 67 00 16 70 02 30 07 88 b8 7e 66 00 06 38 07 84 00 01 10 7e 67 00 08 28 0a fe 63 00 16 fb 78 88 b8 be 45 00 00 38 07 10 13 00 01 7e 67 00 0c 30 07 88 b8 7e 66 00 10 7e 63 00 16 68 46 84 00 00 00 7e 67 00 12 fb 74 00 14 70 0b 00 08 87 00 00 10 87 00 00 f0 87 00 00 60 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35116 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := DB35000.names[2];
END_FUNCTION
"#,
    },
    Case {
        number: 35117,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 07 10 13 00 01 7e 67 00 02 70 02 7e 67 00 16 70 02 30 07 88 b8 7e 66 00 06 38 07 84 00 01 10 7e 67 00 08 28 0a fe 63 00 16 fb 78 88 b8 be 45 00 00 38 07 10 13 00 01 7e 67 00 0c 30 07 88 b8 7e 66 00 10 7e 63 00 16 68 46 84 00 00 00 7e 67 00 12 fb 74 00 14 70 0b 00 08 87 00 00 10 87 00 00 f0 87 00 00 60 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35117 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := DB35000.names[2];
END_FUNCTION
"#,
    },
    Case {
        number: 35118,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 04 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 38 07 10 13 00 01 7e 67 00 06 30 07 88 b8 7e 66 00 0a 38 07 84 00 01 10 7e 67 00 0c 28 0a fe 63 00 02 fb 78 88 b8 be 45 00 00 38 07 10 13 00 01 7e 67 00 10 30 07 88 b8 7e 66 00 14 7e 63 00 02 68 46 84 00 00 00 7e 67 00 16 fb 74 00 14 70 0b 00 08 87 00 00 30 87 00 00 f0 87 00 00 80 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35118 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := DB35000.names[2];
END_FUNCTION
"#,
    },
    Case {
        number: 35119,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a 7e 67 00 02 7e 63 00 02 38 03 00 00 00 b0 60 0d 7e 67 00 02 38 07 10 13 00 01 7e 67 00 06 30 07 88 b8 7e 66 00 0a 7e 63 00 02 68 46 84 00 00 00 7e 67 00 0c 28 0a fb 78 88 b8 7e 45 00 22 38 07 10 13 00 01 7e 67 00 10 30 07 88 b8 7e 66 00 14 38 07 84 00 01 10 7e 67 00 16 fb 74 00 14 70 0b 00 08 87 00 00 30 87 00 00 f0 87 00 00 80 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35119 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.names[2] := DB35000.names[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35120,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a 38 03 00 00 00 b0 60 0d 38 07 10 13 00 01 7e 67 00 02 70 02 7e 67 00 16 70 02 30 07 88 b8 7e 66 00 06 7e 63 00 16 68 46 84 00 00 00 7e 67 00 08 28 0a fb 78 88 b8 7e 45 00 22 38 07 10 13 00 01 7e 67 00 0c 30 07 88 b8 7e 66 00 10 38 07 84 00 01 10 7e 67 00 12 fb 74 00 14 70 0b 00 08 87 00 00 10 87 00 00 f0 87 00 00 60 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35120 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.names[2] := DB35000.names[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35121,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 07 10 13 00 01 7e 67 00 02 70 02 7e 67 00 16 70 02 30 07 88 b8 7e 66 00 06 7e 63 00 16 68 46 84 00 00 00 7e 67 00 08 28 0a fb 78 88 b8 7e 45 00 22 38 07 10 13 00 01 7e 67 00 0c 30 07 88 b8 7e 66 00 10 38 07 84 00 01 10 7e 67 00 12 fb 74 00 14 70 0b 00 08 87 00 00 10 87 00 00 f0 87 00 00 60 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35121 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.names[2] := DB35000.names[i];
END_FUNCTION
"#,
    },
    Case {
        number: 35122,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 38 07 10 13 00 01 7e 67 00 06 30 07 88 b8 7e 66 00 0a 7e 63 00 02 68 46 84 00 00 00 7e 67 00 0c 28 0a fb 78 88 b8 7e 45 00 22 38 07 10 13 00 01 7e 67 00 10 30 07 88 b8 7e 66 00 14 38 07 84 00 01 10 7e 67 00 16 fb 74 00 14 70 0b 00 08 87 00 00 30 87 00 00 f0 87 00 00 80 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35122 : VOID
VAR_INPUT
  i : INT;
  j : INT;
END_VAR
BEGIN
  DB35000.names[2] := DB35000.names[i];
END_FUNCTION
"#,
    },
];
