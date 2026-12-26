//! WORD logic OR with the constant 16#FFFF (FC14215-FC14220).

use crate::tests::Case;

pub(in crate::tests) const ABSORBING_CONSTANTS_WORD_OR: &[Case] = &[
    // The source writes `wy := (wa AND wb) OR 16#FFFF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14215,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 30 07 ff ff 49 00 fb c6 00 0a 68 2c 65 00",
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
FUNCTION FC14215 : VOID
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
  wy := wa AND wb OR W#16#FFFF;
END_FUNCTION
"#,
    },
    // The source writes `wy := (wa AND wb) OR 16#FFFF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14216,
        code: "68 1d 68 2c 41 61 00 00 30 07 ff ff fb c6 00 0a 68 2c 65 00",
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
        source: r#"FUNCTION FC14216 : VOID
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
  wy := W#16#FFFF;
END_FUNCTION
"#,
    },
    // The source writes `wy := (wa AND wb) OR 16#FFFF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14217,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 7e 66 00 02 7e 62 00 02 30 07 ff ff 49 00 fb c6 00 0a 00 61 00 00 68 2c 65 00",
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
FUNCTION FC14217 : VOID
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
  wy := wa AND wb OR W#16#FFFF;
END_FUNCTION
"#,
    },
    // The source writes `wy := 16#FFFF OR (wa AND wb);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14218,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 30 07 ff ff 49 00 fb c6 00 0a 68 2c 65 00",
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
FUNCTION FC14218 : VOID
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
  wy := wa AND wb OR W#16#FFFF;
END_FUNCTION
"#,
    },
    // The source writes `wy := 16#FFFF OR (wa AND wb);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14219,
        code: "68 1d 68 2c 41 61 00 00 30 07 ff ff fb c6 00 0a 68 2c 65 00",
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
        source: r#"FUNCTION FC14219 : VOID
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
  wy := W#16#FFFF;
END_FUNCTION
"#,
    },
    // The source writes `wy := 16#FFFF OR (wa AND wb);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14220,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 7e 66 00 02 30 07 ff ff 7e 62 00 02 49 00 fb c6 00 0a 00 61 00 00 68 2c 65 00",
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
FUNCTION FC14220 : VOID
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
  wy := W#16#FFFF OR wa AND wb;
END_FUNCTION
"#,
    },
];
