//! Function blocks storing STRING literals into their static ARRAY OF STRING elements (FB35071-FB35082).

use crate::tests::Case;

pub(in crate::tests) const STRING_LITERAL_ELEMENT_FBS: &[Case] = &[
    Case {
        number: 35071,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 5a 00 00 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a 7e 67 00 02 7e 63 00 02 fe 0d 60 0d 7e 67 00 02 30 07 0a 02 fe 63 00 02 be 56 00 10 28 61 fe 63 00 02 be 55 00 20 28 62 fe 63 00 02 be 55 00 28 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 04 01 01 00 04 00 13 04 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR
  st : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB35071
VAR_INPUT
  j : INT;
END_VAR
VAR
  st : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  st[j] := 'ab';
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 35072,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 00 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a fe 0d 60 0d 30 07 0a 02 70 02 fe 04 70 02 be 56 00 10 70 02 7e 67 00 06 70 02 28 61 be 55 00 20 28 62 be 55 00 28 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 04 01 01 00 04 00 13 04 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR
  st : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB35072
VAR_INPUT
  j : INT;
END_VAR
VAR
  st : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  st[j] := 'ab';
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 35073,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 00 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fe 0d 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 30 07 0a 02 70 02 fe 04 70 02 be 56 00 10 70 02 7e 67 00 06 70 02 28 61 be 55 00 20 28 62 be 55 00 28 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 04 01 01 00 04 00 13 04 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR
  st : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION_BLOCK FB35073
VAR_INPUT
  j : INT;
END_VAR
VAR
  st : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  st[j] := 'ab';
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 35074,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 5a 00 00 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 fe 0d 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 30 07 0a 02 fe 63 00 02 be 56 00 10 28 61 fe 63 00 02 be 55 00 20 28 62 fe 63 00 02 be 55 00 28 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 04 01 01 00 04 00 13 04 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR
  st : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB35074
VAR_INPUT
  j : INT;
END_VAR
VAR
  st : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  st[j] := 'ab';
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 35075,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 5a 00 00 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a 7e 67 00 02 7e 63 00 02 fe 0d 60 0d 7e 67 00 02 30 07 0a 0a fe 63 00 02 be 56 00 10 38 07 61 62 63 64 fe 63 00 02 be 57 00 20 38 07 65 66 67 68 fe 63 00 02 be 57 00 40 28 69 fe 63 00 02 be 55 00 60 28 6a fe 63 00 02 be 55 00 68 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 04 01 01 00 04 00 13 04 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR
  st : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB35075
VAR_INPUT
  j : INT;
END_VAR
VAR
  st : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  st[j] := 'abcdefghij';
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 35076,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 00 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a fe 0d 60 0d 30 07 0a 0a 70 02 fe 04 70 02 be 56 00 10 70 02 7e 67 00 06 70 02 38 07 61 62 63 64 be 57 00 20 38 07 65 66 67 68 be 57 00 40 28 69 be 55 00 60 28 6a be 55 00 68 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 04 01 01 00 04 00 13 04 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR
  st : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB35076
VAR_INPUT
  j : INT;
END_VAR
VAR
  st : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  st[j] := 'abcdefghij';
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 35077,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 00 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fe 0d 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 30 07 0a 0a 70 02 fe 04 70 02 be 56 00 10 70 02 7e 67 00 06 70 02 38 07 61 62 63 64 be 57 00 20 38 07 65 66 67 68 be 57 00 40 28 69 be 55 00 60 28 6a be 55 00 68 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 04 01 01 00 04 00 13 04 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR
  st : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION_BLOCK FB35077
VAR_INPUT
  j : INT;
END_VAR
VAR
  st : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  st[j] := 'abcdefghij';
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 35078,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 5a 00 00 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 fe 0d 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 30 07 0a 0a fe 63 00 02 be 56 00 10 38 07 61 62 63 64 fe 63 00 02 be 57 00 20 38 07 65 66 67 68 fe 63 00 02 be 57 00 40 28 69 fe 63 00 02 be 55 00 60 28 6a fe 63 00 02 be 55 00 68 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 04 01 01 00 04 00 13 04 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR
  st : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB35078
VAR_INPUT
  j : INT;
END_VAR
VAR
  st : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  st[j] := 'abcdefghij';
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 35079,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 5a 00 00 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a 7e 67 00 02 7e 63 00 02 fe 0d 60 0d 7e 67 00 02 30 07 0a 00 fe 63 00 02 be 56 00 10 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 04 01 01 00 04 00 13 04 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR
  st : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB35079
VAR_INPUT
  j : INT;
END_VAR
VAR
  st : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  st[j] := '';
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 35080,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 00 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a fe 0d 60 0d 30 07 0a 00 70 02 fe 04 70 02 be 56 00 10 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 04 01 01 00 04 00 13 04 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR
  st : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB35080
VAR_INPUT
  j : INT;
END_VAR
VAR
  st : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  st[j] := '';
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 35081,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 00 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fe 0d 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 30 07 0a 00 70 02 fe 04 70 02 be 56 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 04 01 01 00 04 00 13 04 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR
  st : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION_BLOCK FB35081
VAR_INPUT
  j : INT;
END_VAR
VAR
  st : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  st[j] := '';
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 35082,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 5a 00 00 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 fe 0d 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 30 07 0a 00 fe 63 00 02 be 56 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 04 01 01 00 04 00 13 04 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR
  st : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB35082
VAR_INPUT
  j : INT;
END_VAR
VAR
  st : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  st[j] := '';
END_FUNCTION_BLOCK
"#,
    },
];
