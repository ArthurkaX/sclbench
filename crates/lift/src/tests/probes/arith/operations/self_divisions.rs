//! A formal's MOD or division by itself shows Scl_CreateDebugInfo: an FB
//! computes `L #dx; PUSH; MOD` with or without parentheses, an FC `L #dx; L
//! #dx; MOD`; without the option both fold it to `L L#0` or `L L#1`. Generated
//! by gen_tests.py from oracle runs lift581, lift582.

use crate::tests::Case;

pub(in crate::tests) const SELF_DIVISIONS: &[Case] = &[
    // The source writes `od := (dx MOD dx) - dy;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13412,
        code: "68 1d 68 2c 41 61 00 00 be 5b 00 00 68 2e 60 01 be 5b 00 20 60 09 be 5f 00 60 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 07 01 07 01 05 01 05 01 07 02 05 02 00",
        declarations: r#"
VAR_INPUT
  dx : DINT ;	
  dy : DINT ;	
  ix : INT ;	
  iy : INT ;	
END_VAR
VAR_OUTPUT
  od : DINT ;	
  oi : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13412
VAR_INPUT
  dx : DINT;
  dy : DINT;
  ix : INT;
  iy : INT;
END_VAR
VAR_OUTPUT
  od : DINT;
  oi : INT;
END_VAR
BEGIN
  od := dx MOD dx - dy;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13413,
        code: "68 1d 68 2c 41 61 00 00 be 5b 00 00 68 2e 60 01 be 5b 00 20 60 09 be 5f 00 60 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 07 01 07 01 05 01 05 01 07 02 05 02 00",
        declarations: r#"
VAR_INPUT
  dx : DINT ;	
  dy : DINT ;	
  ix : INT ;	
  iy : INT ;	
END_VAR
VAR_OUTPUT
  od : DINT ;	
  oi : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13413
VAR_INPUT
  dx : DINT;
  dy : DINT;
  ix : INT;
  iy : INT;
END_VAR
VAR_OUTPUT
  od : DINT;
  oi : INT;
END_VAR
BEGIN
  od := dx MOD dx - dy;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `od := (dx MOD dx) - dy;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13414,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 02 60 01 fb c3 00 04 60 09 fb c7 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 07 01 07 01 05 01 05 01 07 02 05 02 00",
        declarations: r#"
VAR_INPUT
  dx : DINT ;	
  dy : DINT ;	
  ix : INT ;	
  iy : INT ;	
END_VAR
VAR_OUTPUT
  od : DINT ;	
  oi : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC13414 : VOID
VAR_INPUT
  dx : DINT;
  dy : DINT;
  ix : INT;
  iy : INT;
END_VAR
VAR_OUTPUT
  od : DINT;
  oi : INT;
END_VAR
BEGIN
  od := dx MOD dx - dy;
END_FUNCTION
"#,
    },
    Case {
        number: 13415,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 02 60 01 fb c3 00 04 60 09 fb c7 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 07 01 07 01 05 01 05 01 07 02 05 02 00",
        declarations: r#"
VAR_INPUT
  dx : DINT ;	
  dy : DINT ;	
  ix : INT ;	
  iy : INT ;	
END_VAR
VAR_OUTPUT
  od : DINT ;	
  oi : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC13415 : VOID
VAR_INPUT
  dx : DINT;
  dy : DINT;
  ix : INT;
  iy : INT;
END_VAR
VAR_OUTPUT
  od : DINT;
  oi : INT;
END_VAR
BEGIN
  od := dx MOD dx - dy;
END_FUNCTION
"#,
    },
    // The source writes `od := (dx MOD dx) - dy;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13416,
        code: "68 1d 68 2c 41 61 00 00 38 03 00 00 00 00 be 5b 00 20 60 09 be 5f 00 60 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 07 01 07 01 05 01 05 01 07 02 05 02 00",
        declarations: r#"
VAR_INPUT
  dx : DINT ;	
  dy : DINT ;	
  ix : INT ;	
  iy : INT ;	
END_VAR
VAR_OUTPUT
  od : DINT ;	
  oi : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13416
VAR_INPUT
  dx : DINT;
  dy : DINT;
  ix : INT;
  iy : INT;
END_VAR
VAR_OUTPUT
  od : DINT;
  oi : INT;
END_VAR
BEGIN
  od := 0 - dy;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `od := (dx / dx) - dy;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13417,
        code: "68 1d 68 2c 41 61 00 00 be 5b 00 00 68 2e 60 0e be 5b 00 20 60 09 be 5f 00 60 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 07 01 07 01 05 01 05 01 07 02 05 02 00",
        declarations: r#"
VAR_INPUT
  dx : DINT ;	
  dy : DINT ;	
  ix : INT ;	
  iy : INT ;	
END_VAR
VAR_OUTPUT
  od : DINT ;	
  oi : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13417
VAR_INPUT
  dx : DINT;
  dy : DINT;
  ix : INT;
  iy : INT;
END_VAR
VAR_OUTPUT
  od : DINT;
  oi : INT;
END_VAR
BEGIN
  od := dx / dx - dy;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 13418,
        code: "68 1d 68 2c 41 61 00 00 be 5b 00 00 68 2e 60 0e be 5b 00 20 60 09 be 5f 00 60 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 07 01 07 01 05 01 05 01 07 02 05 02 00",
        declarations: r#"
VAR_INPUT
  dx : DINT ;	
  dy : DINT ;	
  ix : INT ;	
  iy : INT ;	
END_VAR
VAR_OUTPUT
  od : DINT ;	
  oi : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13418
VAR_INPUT
  dx : DINT;
  dy : DINT;
  ix : INT;
  iy : INT;
END_VAR
VAR_OUTPUT
  od : DINT;
  oi : INT;
END_VAR
BEGIN
  od := dx / dx - dy;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `oi := (ix MOD ix) + iy;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13419,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 40 68 2e 68 1e 70 02 68 1e 70 02 60 01 be 5a 00 50 79 00 be 5e 00 80 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 07 01 07 01 05 01 05 01 07 02 05 02 00",
        declarations: r#"
VAR_INPUT
  dx : DINT ;	
  dy : DINT ;	
  ix : INT ;	
  iy : INT ;	
END_VAR
VAR_OUTPUT
  od : DINT ;	
  oi : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB13419
VAR_INPUT
  dx : DINT;
  dy : DINT;
  ix : INT;
  iy : INT;
END_VAR
VAR_OUTPUT
  od : DINT;
  oi : INT;
END_VAR
BEGIN
  oi := ix MOD ix + iy;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `od := (dx MOD dx) - dy;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13420,
        code: "68 1d 68 2c 41 61 00 00 38 03 00 00 00 00 fb c3 00 04 60 09 fb c7 00 0e 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 07 01 07 01 01 01 01 01 01 01 05 01 07 02 05 02 01 02 00",
        declarations: r#"
VAR_INPUT
  dx : DINT ;	
  dy : DINT ;	
  ba : BOOL ;	
  bb : BOOL ;	
  bc : BOOL ;	
  ix : INT ;	
END_VAR
VAR_OUTPUT
  od : DINT ;	
  oi : INT ;	
  bo : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC13420 : VOID
VAR_INPUT
  dx : DINT;
  dy : DINT;
  ba : BOOL;
  bb : BOOL;
  bc : BOOL;
  ix : INT;
END_VAR
VAR_OUTPUT
  od : DINT;
  oi : INT;
  bo : BOOL;
END_VAR
BEGIN
  od := 0 - dy;
END_FUNCTION
"#,
    },
    // The source writes `od := (dx / dx) - dy;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13421,
        code: "68 1d 68 2c 41 61 00 00 38 03 00 00 00 01 fb c3 00 04 60 09 fb c7 00 0e 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 07 01 07 01 01 01 01 01 01 01 05 01 07 02 05 02 01 02 00",
        declarations: r#"
VAR_INPUT
  dx : DINT ;	
  dy : DINT ;	
  ba : BOOL ;	
  bb : BOOL ;	
  bc : BOOL ;	
  ix : INT ;	
END_VAR
VAR_OUTPUT
  od : DINT ;	
  oi : INT ;	
  bo : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC13421 : VOID
VAR_INPUT
  dx : DINT;
  dy : DINT;
  ba : BOOL;
  bb : BOOL;
  bc : BOOL;
  ix : INT;
END_VAR
VAR_OUTPUT
  od : DINT;
  oi : INT;
  bo : BOOL;
END_VAR
BEGIN
  od := 1 - dy;
END_FUNCTION
"#,
    },
    // The source writes `od := (dx / dx) - dy;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13422,
        code: "68 1d 68 2c 41 61 00 00 38 03 00 00 00 01 be 5b 00 20 60 09 be 5f 00 60 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 07 01 07 01 01 01 01 01 01 01 05 01 07 02 05 02 01 02 00",
        declarations: r#"
VAR_INPUT
  dx : DINT ;	
  dy : DINT ;	
  ba : BOOL ;	
  bb : BOOL ;	
  bc : BOOL ;	
  ix : INT ;	
END_VAR
VAR_OUTPUT
  od : DINT ;	
  oi : INT ;	
  bo : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB13422
VAR_INPUT
  dx : DINT;
  dy : DINT;
  ba : BOOL;
  bb : BOOL;
  bc : BOOL;
  ix : INT;
END_VAR
VAR_OUTPUT
  od : DINT;
  oi : INT;
  bo : BOOL;
END_VAR
BEGIN
  od := 1 - dy;
END_FUNCTION_BLOCK
"#,
    },
];
