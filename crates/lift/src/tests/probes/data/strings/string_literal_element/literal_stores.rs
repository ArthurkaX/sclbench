//! STRING literals stored into DB35000 or local ARRAY OF STRING elements, with variable and constant indices (FC35001-FC35070).

use crate::tests::Case;

pub(in crate::tests) const STRING_LITERAL_STORES: &[Case] = &[
    Case {
        number: 35001,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a 7e 67 00 02 7e 63 00 02 38 03 00 00 00 b0 60 0d 7e 67 00 02 30 07 0a 02 fe 63 00 02 fb 78 88 b8 be 46 00 00 28 61 fe 63 00 02 be 45 00 10 28 62 fe 63 00 02 be 45 00 18 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35001 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35002,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a 38 03 00 00 00 b0 60 0d 30 07 0a 02 70 02 fe 04 70 02 fb 78 88 b8 be 46 00 00 70 02 7e 67 00 06 70 02 28 61 be 45 00 10 28 62 be 45 00 18 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35002 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35003,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 30 07 0a 02 70 02 fe 04 70 02 fb 78 88 b8 be 46 00 00 70 02 7e 67 00 06 70 02 28 61 be 45 00 10 28 62 be 45 00 18 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35003 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35004,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 30 07 0a 02 fe 63 00 02 fb 78 88 b8 be 46 00 00 28 61 fe 63 00 02 be 45 00 10 28 62 fe 63 00 02 be 45 00 18 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35004 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35005,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 07 0a 02 fb 78 88 b8 7e 46 00 22 28 61 7e 45 00 24 28 62 7e 45 00 25 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35005 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[2] := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35007,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a 7e 67 00 02 7e 63 00 02 38 03 00 00 00 b0 60 0d 7e 67 00 02 30 07 0a 0a fe 63 00 02 fb 78 88 b8 be 46 00 00 38 07 61 62 63 64 fe 63 00 02 be 47 00 10 38 07 65 66 67 68 fe 63 00 02 be 47 00 30 28 69 fe 63 00 02 be 45 00 50 28 6a fe 63 00 02 be 45 00 58 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35007 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := 'abcdefghij';
END_FUNCTION
"#,
    },
    Case {
        number: 35008,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a 38 03 00 00 00 b0 60 0d 30 07 0a 0a 70 02 fe 04 70 02 fb 78 88 b8 be 46 00 00 70 02 7e 67 00 06 70 02 38 07 61 62 63 64 be 47 00 10 38 07 65 66 67 68 be 47 00 30 28 69 be 45 00 50 28 6a be 45 00 58 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35008 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := 'abcdefghij';
END_FUNCTION
"#,
    },
    Case {
        number: 35009,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 30 07 0a 0a 70 02 fe 04 70 02 fb 78 88 b8 be 46 00 00 70 02 7e 67 00 06 70 02 38 07 61 62 63 64 be 47 00 10 38 07 65 66 67 68 be 47 00 30 28 69 be 45 00 50 28 6a be 45 00 58 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35009 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := 'abcdefghij';
END_FUNCTION
"#,
    },
    Case {
        number: 35010,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 30 07 0a 0a fe 63 00 02 fb 78 88 b8 be 46 00 00 38 07 61 62 63 64 fe 63 00 02 be 47 00 10 38 07 65 66 67 68 fe 63 00 02 be 47 00 30 28 69 fe 63 00 02 be 45 00 50 28 6a fe 63 00 02 be 45 00 58 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35010 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := 'abcdefghij';
END_FUNCTION
"#,
    },
    Case {
        number: 35011,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 07 0a 0a fb 78 88 b8 7e 46 00 22 38 07 61 62 63 64 7e 47 00 24 38 07 65 66 67 68 7e 47 00 28 28 69 7e 45 00 2c 28 6a 7e 45 00 2d 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35011 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[2] := 'abcdefghij';
END_FUNCTION
"#,
    },
    Case {
        number: 35013,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a 7e 67 00 02 7e 63 00 02 38 03 00 00 00 b0 60 0d 7e 67 00 02 30 07 0a 00 fe 63 00 02 fb 78 88 b8 be 46 00 00 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35013 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := '';
END_FUNCTION
"#,
    },
    Case {
        number: 35014,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a 38 03 00 00 00 b0 60 0d 30 07 0a 00 70 02 fe 04 70 02 fb 78 88 b8 be 46 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35014 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := '';
END_FUNCTION
"#,
    },
    Case {
        number: 35015,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 30 07 0a 00 70 02 fe 04 70 02 fb 78 88 b8 be 46 00 00 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35015 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := '';
END_FUNCTION
"#,
    },
    Case {
        number: 35016,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 30 07 0a 00 fe 63 00 02 fb 78 88 b8 be 46 00 00 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35016 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[j] := '';
END_FUNCTION
"#,
    },
    Case {
        number: 35017,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 07 0a 00 fb 78 88 b8 7e 46 00 22 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35017 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[2] := '';
END_FUNCTION
"#,
    },
    Case {
        number: 35019,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 c0 60 0a 7e 67 00 02 38 03 00 00 02 c0 7e 63 00 02 60 0d 7e 67 00 02 30 07 14 02 fe 63 00 02 fb 78 88 b8 be 46 00 00 28 61 fe 63 00 02 be 45 00 10 28 62 fe 63 00 02 be 45 00 18 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35019 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.recs[j].txt := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35020,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 c0 60 0a 38 03 00 00 02 c0 60 0d 30 07 14 02 70 02 fe 04 70 02 fb 78 88 b8 be 46 00 00 70 02 7e 67 00 06 70 02 28 61 be 45 00 10 28 62 be 45 00 18 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35020 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.recs[j].txt := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35021,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 03 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 c0 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 02 c0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 30 07 14 02 70 02 fe 04 70 02 fb 78 88 b8 be 46 00 00 70 02 7e 67 00 06 70 02 28 61 be 45 00 10 28 62 be 45 00 18 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35021 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.recs[j].txt := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35022,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 03 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 c0 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 38 03 00 00 02 c0 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 30 07 14 02 fe 63 00 02 fb 78 88 b8 be 46 00 00 28 61 fe 63 00 02 be 45 00 10 28 62 fe 63 00 02 be 45 00 18 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35022 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.recs[j].txt := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35023,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 07 14 02 fb 78 88 b8 7e 46 00 70 28 61 7e 45 00 72 28 62 7e 45 00 73 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35023 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.recs[2].txt := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35025,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 c0 60 0a 7e 67 00 02 38 03 00 00 02 c0 7e 63 00 02 60 0d 7e 67 00 02 30 07 14 14 fe 63 00 02 fb 78 88 b8 be 46 00 00 38 07 61 62 63 64 fe 63 00 02 be 47 00 10 38 07 65 66 67 68 fe 63 00 02 be 47 00 30 38 07 69 6a 6b 6c fe 63 00 02 be 47 00 50 38 07 6d 6e 6f 70 fe 63 00 02 be 47 00 70 38 07 71 72 73 74 fe 63 00 02 be 47 00 90 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35025 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.recs[j].txt := 'abcdefghijklmnopqrst';
END_FUNCTION
"#,
    },
    Case {
        number: 35026,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 c0 60 0a 38 03 00 00 02 c0 60 0d 30 07 14 14 70 02 fe 04 70 02 fb 78 88 b8 be 46 00 00 70 02 7e 67 00 06 70 02 38 07 61 62 63 64 be 47 00 10 38 07 65 66 67 68 be 47 00 30 38 07 69 6a 6b 6c be 47 00 50 38 07 6d 6e 6f 70 be 47 00 70 38 07 71 72 73 74 be 47 00 90 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35026 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.recs[j].txt := 'abcdefghijklmnopqrst';
END_FUNCTION
"#,
    },
    Case {
        number: 35027,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 03 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 c0 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 02 c0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 30 07 14 14 70 02 fe 04 70 02 fb 78 88 b8 be 46 00 00 70 02 7e 67 00 06 70 02 38 07 61 62 63 64 be 47 00 10 38 07 65 66 67 68 be 47 00 30 38 07 69 6a 6b 6c be 47 00 50 38 07 6d 6e 6f 70 be 47 00 70 38 07 71 72 73 74 be 47 00 90 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35027 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.recs[j].txt := 'abcdefghijklmnopqrst';
END_FUNCTION
"#,
    },
    Case {
        number: 35028,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 03 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 c0 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 38 03 00 00 02 c0 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 30 07 14 14 fe 63 00 02 fb 78 88 b8 be 46 00 00 38 07 61 62 63 64 fe 63 00 02 be 47 00 10 38 07 65 66 67 68 fe 63 00 02 be 47 00 30 38 07 69 6a 6b 6c fe 63 00 02 be 47 00 50 38 07 6d 6e 6f 70 fe 63 00 02 be 47 00 70 38 07 71 72 73 74 fe 63 00 02 be 47 00 90 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35028 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.recs[j].txt := 'abcdefghijklmnopqrst';
END_FUNCTION
"#,
    },
    Case {
        number: 35029,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 07 14 14 fb 78 88 b8 7e 46 00 70 38 07 61 62 63 64 7e 47 00 72 38 07 65 66 67 68 7e 47 00 76 38 07 69 6a 6b 6c 7e 47 00 7a 38 07 6d 6e 6f 70 7e 47 00 7e 38 07 71 72 73 74 7e 47 00 82 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35029 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.recs[2].txt := 'abcdefghijklmnopqrst';
END_FUNCTION
"#,
    },
    Case {
        number: 35031,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 c0 60 0a 7e 67 00 02 38 03 00 00 02 c0 7e 63 00 02 60 0d 7e 67 00 02 30 07 14 00 fe 63 00 02 fb 78 88 b8 be 46 00 00 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35031 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.recs[j].txt := '';
END_FUNCTION
"#,
    },
    Case {
        number: 35032,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 c0 60 0a 38 03 00 00 02 c0 60 0d 30 07 14 00 70 02 fe 04 70 02 fb 78 88 b8 be 46 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35032 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.recs[j].txt := '';
END_FUNCTION
"#,
    },
    Case {
        number: 35033,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 03 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 c0 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 02 c0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 30 07 14 00 70 02 fe 04 70 02 fb 78 88 b8 be 46 00 00 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35033 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.recs[j].txt := '';
END_FUNCTION
"#,
    },
    Case {
        number: 35034,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 03 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 c0 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 38 03 00 00 02 c0 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 30 07 14 00 fe 63 00 02 fb 78 88 b8 be 46 00 00 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35034 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.recs[j].txt := '';
END_FUNCTION
"#,
    },
    Case {
        number: 35035,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 07 14 00 fb 78 88 b8 7e 46 00 70 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35035 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.recs[2].txt := '';
END_FUNCTION
"#,
    },
    Case {
        number: 35037,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 20 60 0a 7e 67 00 02 7e 63 00 02 38 03 00 00 02 30 60 0d 7e 67 00 02 30 07 02 02 fe 63 00 02 fb 78 88 b8 be 46 00 00 28 61 fe 63 00 02 be 45 00 10 28 62 fe 63 00 02 be 45 00 18 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35037 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.shorts[j] := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35038,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 20 60 0a 38 03 00 00 02 30 60 0d 30 07 02 02 70 02 fe 04 70 02 fb 78 88 b8 be 46 00 00 70 02 7e 67 00 06 70 02 28 61 be 45 00 10 28 62 be 45 00 18 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35038 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.shorts[j] := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35039,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 20 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 02 30 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 30 07 02 02 70 02 fe 04 70 02 fb 78 88 b8 be 46 00 00 70 02 7e 67 00 06 70 02 28 61 be 45 00 10 28 62 be 45 00 18 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35039 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.shorts[j] := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35040,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 20 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 02 30 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 30 07 02 02 fe 63 00 02 fb 78 88 b8 be 46 00 00 28 61 fe 63 00 02 be 45 00 10 28 62 fe 63 00 02 be 45 00 18 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35040 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.shorts[j] := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35041,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 07 02 02 fb 78 88 b8 7e 46 00 4a 28 61 7e 45 00 4c 28 62 7e 45 00 4d 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35041 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.shorts[2] := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35043,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 20 60 0a 7e 67 00 02 7e 63 00 02 38 03 00 00 02 30 60 0d 7e 67 00 02 30 07 02 01 fe 63 00 02 fb 78 88 b8 be 46 00 00 28 61 fe 63 00 02 be 45 00 10 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35043 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.shorts[j] := 'a';
END_FUNCTION
"#,
    },
    Case {
        number: 35044,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 20 60 0a 38 03 00 00 02 30 60 0d 30 07 02 01 70 02 fe 04 70 02 fb 78 88 b8 be 46 00 00 70 02 7e 67 00 06 70 02 28 61 be 45 00 10 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35044 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.shorts[j] := 'a';
END_FUNCTION
"#,
    },
    Case {
        number: 35045,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 20 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 02 30 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 30 07 02 01 70 02 fe 04 70 02 fb 78 88 b8 be 46 00 00 70 02 7e 67 00 06 70 02 28 61 be 45 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35045 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.shorts[j] := 'a';
END_FUNCTION
"#,
    },
    Case {
        number: 35046,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 20 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 02 30 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 30 07 02 01 fe 63 00 02 fb 78 88 b8 be 46 00 00 28 61 fe 63 00 02 be 45 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35046 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.shorts[j] := 'a';
END_FUNCTION
"#,
    },
    Case {
        number: 35047,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 07 02 01 fb 78 88 b8 7e 46 00 4a 28 61 7e 45 00 4c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35047 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.shorts[2] := 'a';
END_FUNCTION
"#,
    },
    Case {
        number: 35049,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a 7e 67 00 02 30 07 0a 02 7e 67 00 0a fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 06 00 00 28 61 7e 67 00 0a fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 05 00 10 28 62 7e 67 00 0a fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 05 00 18 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35049 : VOID
VAR_INPUT
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35050,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a 30 07 0a 02 7e 67 00 06 70 02 7e 67 00 0a 70 02 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 0a 60 0d fe 04 7e 63 00 06 fb 06 00 00 28 61 7e 67 00 06 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 0a 60 0d fe 04 7e 63 00 06 fb 05 00 10 28 62 7e 67 00 06 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 0a 60 0d fe 04 7e 63 00 06 fb 05 00 18 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35050 : VOID
VAR_INPUT
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35051,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 30 07 0a 02 7e 67 00 06 70 02 7e 67 00 0a 70 02 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 0a 60 0d fe 04 7e 63 00 06 fb 06 00 00 28 61 7e 67 00 06 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 0a 60 0d fe 04 7e 63 00 06 fb 05 00 10 28 62 7e 67 00 06 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 0a 60 0d fe 04 7e 63 00 06 fb 05 00 18 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35051 : VOID
VAR_INPUT
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35052,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 30 07 0a 02 7e 67 00 0a fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 06 00 00 28 61 7e 67 00 0a fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 05 00 10 28 62 7e 67 00 0a fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 05 00 18 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35052 : VOID
VAR_INPUT
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35053,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 07 0a 02 fb cb 00 04 fe 04 70 02 fb 02 00 00 7e 66 00 06 70 02 fb 68 00 06 fb 03 00 10 fe 04 70 02 fb 06 00 60 28 61 fb cb 00 04 fe 04 70 02 fb 02 00 00 7e 66 00 06 70 02 fb 68 00 06 fb 03 00 10 fe 04 70 02 fb 05 00 70 28 62 fb cb 00 04 fe 04 70 02 fb 02 00 00 7e 66 00 06 70 02 fb 68 00 06 fb 03 00 10 fe 04 70 02 fb 05 00 78 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35053 : VOID
VAR_INPUT
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[2] := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35055,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a 7e 67 00 02 30 07 0a 0a 7e 67 00 0a fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 06 00 00 38 07 61 62 63 64 7e 67 00 0a fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 07 00 10 38 07 65 66 67 68 7e 67 00 0a fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 07 00 30 28 69 7e 67 00 0a fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 05 00 50 28 6a 7e 67 00 0a fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 05 00 58 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35055 : VOID
VAR_INPUT
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := 'abcdefghij';
END_FUNCTION
"#,
    },
    Case {
        number: 35056,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a 30 07 0a 0a 7e 67 00 06 70 02 7e 67 00 0a 70 02 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 0a 60 0d fe 04 7e 63 00 06 fb 06 00 00 38 07 61 62 63 64 7e 67 00 06 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 0a 60 0d fe 04 7e 63 00 06 fb 07 00 10 38 07 65 66 67 68 7e 67 00 06 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 0a 60 0d fe 04 7e 63 00 06 fb 07 00 30 28 69 7e 67 00 06 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 0a 60 0d fe 04 7e 63 00 06 fb 05 00 50 28 6a 7e 67 00 06 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 0a 60 0d fe 04 7e 63 00 06 fb 05 00 58 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35056 : VOID
VAR_INPUT
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := 'abcdefghij';
END_FUNCTION
"#,
    },
    Case {
        number: 35057,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 30 07 0a 0a 7e 67 00 06 70 02 7e 67 00 0a 70 02 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 0a 60 0d fe 04 7e 63 00 06 fb 06 00 00 38 07 61 62 63 64 7e 67 00 06 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 0a 60 0d fe 04 7e 63 00 06 fb 07 00 10 38 07 65 66 67 68 7e 67 00 06 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 0a 60 0d fe 04 7e 63 00 06 fb 07 00 30 28 69 7e 67 00 06 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 0a 60 0d fe 04 7e 63 00 06 fb 05 00 50 28 6a 7e 67 00 06 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 0a 60 0d fe 04 7e 63 00 06 fb 05 00 58 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35057 : VOID
VAR_INPUT
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := 'abcdefghij';
END_FUNCTION
"#,
    },
    Case {
        number: 35058,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 30 07 0a 0a 7e 67 00 0a fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 06 00 00 38 07 61 62 63 64 7e 67 00 0a fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 07 00 10 38 07 65 66 67 68 7e 67 00 0a fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 07 00 30 28 69 7e 67 00 0a fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 05 00 50 28 6a 7e 67 00 0a fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 05 00 58 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35058 : VOID
VAR_INPUT
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := 'abcdefghij';
END_FUNCTION
"#,
    },
    Case {
        number: 35059,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 07 0a 0a fb cb 00 04 fe 04 70 02 fb 02 00 00 7e 66 00 06 70 02 fb 68 00 06 fb 03 00 10 fe 04 70 02 fb 06 00 60 38 07 61 62 63 64 fb cb 00 04 fe 04 70 02 fb 02 00 00 7e 66 00 06 70 02 fb 68 00 06 fb 03 00 10 fe 04 70 02 fb 07 00 70 38 07 65 66 67 68 fb cb 00 04 fe 04 70 02 fb 02 00 00 7e 66 00 06 70 02 fb 68 00 06 fb 03 00 10 fe 04 70 02 fb 07 00 90 28 69 fb cb 00 04 fe 04 70 02 fb 02 00 00 7e 66 00 06 70 02 fb 68 00 06 fb 03 00 10 fe 04 70 02 fb 05 00 b0 28 6a fb cb 00 04 fe 04 70 02 fb 02 00 00 7e 66 00 06 70 02 fb 68 00 06 fb 03 00 10 fe 04 70 02 fb 05 00 b8 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35059 : VOID
VAR_INPUT
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[2] := 'abcdefghij';
END_FUNCTION
"#,
    },
    Case {
        number: 35061,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a 7e 67 00 02 30 07 0a 00 7e 67 00 0a fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 06 00 00 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35061 : VOID
VAR_INPUT
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := '';
END_FUNCTION
"#,
    },
    Case {
        number: 35062,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a 30 07 0a 00 7e 67 00 06 70 02 7e 67 00 0a 70 02 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 0a 60 0d fe 04 7e 63 00 06 fb 06 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35062 : VOID
VAR_INPUT
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := '';
END_FUNCTION
"#,
    },
    Case {
        number: 35063,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 30 07 0a 00 7e 67 00 06 70 02 7e 67 00 0a 70 02 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 0a 60 0d fe 04 7e 63 00 06 fb 06 00 00 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35063 : VOID
VAR_INPUT
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := '';
END_FUNCTION
"#,
    },
    Case {
        number: 35064,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 30 07 0a 00 7e 67 00 0a fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 7e 63 00 02 60 0d fe 04 7e 63 00 0a fb 06 00 00 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35064 : VOID
VAR_INPUT
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[j] := '';
END_FUNCTION
"#,
    },
    Case {
        number: 35065,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 07 0a 00 fb cb 00 04 fe 04 70 02 fb 02 00 00 7e 66 00 06 70 02 fb 68 00 06 fb 03 00 10 fe 04 70 02 fb 06 00 60 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 10 03 01 01 00 04 00 13 03 0a 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
VAR_IN_OUT
  arr : ARRAY  [1 .. 4 ] OF STRING  [10 ];	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35065 : VOID
VAR_INPUT
  j : INT;
END_VAR
VAR_IN_OUT
  arr : ARRAY[1..4] OF STRING[10];
END_VAR
BEGIN
  arr[2] := '';
END_FUNCTION
"#,
    },
    Case {
        number: 35067,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 30 03 00 01 79 00 7e 66 00 02 7e 62 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 60 09 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a 7e 67 00 02 7e 63 00 02 38 03 00 00 00 b0 60 0d 7e 67 00 02 30 07 0a 02 fe 63 00 02 fb 78 88 b8 be 46 00 00 28 61 fe 63 00 02 be 45 00 10 28 62 fe 63 00 02 be 45 00 18 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC35067 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[j + 1] := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35068,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 30 03 00 01 79 00 68 1e 38 03 ff ff ff ff 60 0d 38 03 00 00 00 60 60 0a 38 03 00 00 00 b0 60 0d 30 07 0a 02 70 02 fe 04 70 02 fb 78 88 b8 be 46 00 00 70 02 7e 67 00 06 70 02 28 61 be 45 00 10 28 62 be 45 00 18 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35068 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[j + 1] := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35069,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 30 03 00 01 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1e 38 03 00 00 00 01 39 a0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 04 39 c0 00 61 00 00 41 61 00 00 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 30 07 0a 02 70 02 fe 04 70 02 fb 78 88 b8 be 46 00 00 70 02 7e 67 00 06 70 02 28 61 be 45 00 10 28 62 be 45 00 18 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC35069 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[j + 1] := 'ab';
END_FUNCTION
"#,
    },
    Case {
        number: 35070,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 30 03 00 01 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 66 00 02 7e 62 00 02 68 1e 7e 67 00 02 7e 63 00 02 38 03 00 00 00 01 39 a0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 7e 63 00 02 38 03 00 00 00 04 39 c0 41 62 00 00 00 62 00 00 00 61 00 00 41 61 00 00 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 60 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 b0 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 30 07 0a 02 fe 63 00 02 fb 78 88 b8 be 46 00 00 28 61 fe 63 00 02 be 45 00 10 28 62 fe 63 00 02 be 45 00 18 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  j : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}
FUNCTION FC35070 : VOID
VAR_INPUT
  j : INT;
END_VAR
BEGIN
  DB35000.names[j + 1] := 'ab';
END_FUNCTION
"#,
    },
];
