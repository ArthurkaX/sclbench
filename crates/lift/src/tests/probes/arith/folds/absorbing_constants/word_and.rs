//! WORD and DWORD logic AND with the constant 0 (FC14191-FC14214).

use crate::tests::Case;

pub(in crate::tests) const ABSORBING_CONSTANTS_WORD_AND: &[Case] = &[
    // The source writes `wy := (wa AND wb) AND 16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14191,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 30 07 00 00 41 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14191 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  wy := wa AND wb AND W#16#0;
END_FUNCTION
"#,
    },
    // The source writes `wy := (wa AND wb) AND 16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14192,
        code: "68 1d 68 2c 41 61 00 00 30 07 00 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC14192 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  wy := W#16#0;
END_FUNCTION
"#,
    },
    // The source writes `wy := (wa AND wb) AND 16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14193,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 7e 66 00 02 7e 62 00 02 30 07 00 00 41 00 fb c6 00 0a 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14193 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  wy := wa AND wb AND W#16#0;
END_FUNCTION
"#,
    },
    // The source writes `wy := 16#0 AND (wa AND wb);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14194,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 30 07 00 00 41 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14194 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  wy := wa AND wb AND W#16#0;
END_FUNCTION
"#,
    },
    // The source writes `wy := 16#0 AND (wa AND wb);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14195,
        code: "68 1d 68 2c 41 61 00 00 30 07 00 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC14195 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  wy := W#16#0;
END_FUNCTION
"#,
    },
    // The source writes `wy := 16#0 AND (wa AND wb);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14196,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 7e 66 00 02 30 07 00 00 7e 62 00 02 41 00 fb c6 00 0a 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14196 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  wy := W#16#0 AND (wa AND wb);
END_FUNCTION
"#,
    },
    // The source writes `wy := (16#FF AND 16#8000) AND (wa AND wb);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14197,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 30 07 00 00 41 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14197 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  wy := wa AND wb AND W#16#0;
END_FUNCTION
"#,
    },
    // The source writes `wy := (16#FF AND 16#8000) AND (wa AND wb);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14198,
        code: "68 1d 68 2c 41 61 00 00 30 07 00 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC14198 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  wy := W#16#0;
END_FUNCTION
"#,
    },
    // The source writes `wy := (16#FF AND 16#8000) AND (wa AND wb);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14199,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 7e 66 00 02 30 07 00 00 7e 62 00 02 41 00 fb c6 00 0a 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14199 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  wy := W#16#0 AND (wa AND wb);
END_FUNCTION
"#,
    },
    // The source writes `wy := (wa AND wb) AND (16#FF AND 16#8000);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14200,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 30 07 00 00 41 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14200 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  wy := wa AND wb AND W#16#0;
END_FUNCTION
"#,
    },
    // The source writes `wy := (wa AND wb) AND (16#FF AND 16#8000);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14201,
        code: "68 1d 68 2c 41 61 00 00 30 07 00 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC14201 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  wy := W#16#0;
END_FUNCTION
"#,
    },
    // The source writes `wy := (wa AND wb) AND (16#FF AND 16#8000);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14202,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 7e 66 00 02 7e 62 00 02 30 07 00 00 41 00 fb c6 00 0a 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14202 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  wy := wa AND wb AND W#16#0;
END_FUNCTION
"#,
    },
    // The source writes `wy := wa AND 16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14203,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 30 07 00 00 41 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14203 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  wy := wa AND W#16#0;
END_FUNCTION
"#,
    },
    // The source writes `wy := wa AND 16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14204,
        code: "68 1d 68 2c 41 61 00 00 30 07 00 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC14204 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  wy := W#16#0;
END_FUNCTION
"#,
    },
    // The source writes `wy := wa AND 16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14205,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 30 07 00 00 41 00 fb c6 00 0a 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14205 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  wy := wa AND W#16#0;
END_FUNCTION
"#,
    },
    // The source writes `wy := 16#0 AND wa;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14206,
        code: "68 1d 68 2c 41 61 00 00 30 07 00 00 fb c2 00 02 41 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14206 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  wy := W#16#0 AND wa;
END_FUNCTION
"#,
    },
    // The source writes `wy := 16#0 AND wa;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14207,
        code: "68 1d 68 2c 41 61 00 00 30 07 00 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC14207 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  wy := W#16#0;
END_FUNCTION
"#,
    },
    // The source writes `wy := 16#0 AND wa;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14208,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 07 00 00 fb c2 00 02 41 00 fb c6 00 0a 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14208 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  wy := W#16#0 AND wa;
END_FUNCTION
"#,
    },
    // The source writes `dy := (da AND dc) AND DW#16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14209,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 06 fb c3 00 08 68 37 38 07 00 00 00 00 68 37 fb c7 00 0c 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14209 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  dy := da AND dc AND DW#16#0;
END_FUNCTION
"#,
    },
    // The source writes `dy := (da AND dc) AND DW#16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14210,
        code: "68 1d 68 2c 41 61 00 00 38 07 00 00 00 00 fb c7 00 0c 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC14210 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  dy := DW#16#0;
END_FUNCTION
"#,
    },
    // The source writes `dy := (da AND dc) AND DW#16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14211,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 06 fb c3 00 08 68 37 7e 67 00 02 7e 63 00 02 38 07 00 00 00 00 68 37 fb c7 00 0c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14211 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  dy := da AND dc AND DW#16#0;
END_FUNCTION
"#,
    },
    // The source writes `dy := DW#16#0 AND (da AND dc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14212,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 06 fb c3 00 08 68 37 38 07 00 00 00 00 68 37 fb c7 00 0c 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14212 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  dy := da AND dc AND DW#16#0;
END_FUNCTION
"#,
    },
    // The source writes `dy := DW#16#0 AND (da AND dc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14213,
        code: "68 1d 68 2c 41 61 00 00 38 07 00 00 00 00 fb c7 00 0c 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC14213 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  dy := DW#16#0;
END_FUNCTION
"#,
    },
    Case {
        number: 14214,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 06 fb c3 00 08 68 37 7e 67 00 02 38 07 00 00 00 00 7e 63 00 02 68 37 fb c7 00 0c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 06 01 06 01 04 02 06 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  da : DWORD ;	
  dc : DWORD ;	
END_VAR
VAR_OUTPUT
  wy : WORD ;	
  dy : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14214 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  da : DWORD;
  dc : DWORD;
END_VAR
VAR_OUTPUT
  wy : WORD;
  dy : DWORD;
END_VAR
BEGIN
  dy := DW#16#0 AND (da AND dc);
END_FUNCTION
"#,
    },
];
