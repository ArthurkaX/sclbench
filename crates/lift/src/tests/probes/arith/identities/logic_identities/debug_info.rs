//! Optimized with Scl_CreateDebugInfo on: identities kept after a computed operand (FC14043-FC14056).

use crate::tests::Case;

pub(in crate::tests) const LOGIC_IDENTITIES_DEBUG: &[Case] = &[
    // The source writes `yw := (wa AND wb) OR W#16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14043,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 30 07 00 00 49 00 fb c6 00 16 68 2c 65 00",
        ssb: "01 00 00 1e 00 00 00 04 01 04 01 06 01 06 01 05 01 05 01 07 01 07 01 08 01 08 01 04 02 06 02 05 02 07 02 08 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  dwa : DWORD ;	
  dwb : DWORD ;	
  ia : INT ;	
  ib : INT ;	
  na : DINT ;	
  nb : DINT ;	
  ra : REAL ;	
  rb : REAL ;	
END_VAR
VAR_OUTPUT
  yw : WORD ;	
  yd : DWORD ;	
  yi : INT ;	
  yn : DINT ;	
  yr : REAL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14043 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  dwa : DWORD;
  dwb : DWORD;
  ia : INT;
  ib : INT;
  na : DINT;
  nb : DINT;
  ra : REAL;
  rb : REAL;
END_VAR
VAR_OUTPUT
  yw : WORD;
  yd : DWORD;
  yi : INT;
  yn : DINT;
  yr : REAL;
END_VAR
BEGIN
  yw := wa AND wb OR W#16#0;
END_FUNCTION
"#,
    },
    // The source writes `yw := (wa AND wb) XOR W#16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14044,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 30 07 00 00 51 00 fb c6 00 16 68 2c 65 00",
        ssb: "01 00 00 1e 00 00 00 04 01 04 01 06 01 06 01 05 01 05 01 07 01 07 01 08 01 08 01 04 02 06 02 05 02 07 02 08 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  dwa : DWORD ;	
  dwb : DWORD ;	
  ia : INT ;	
  ib : INT ;	
  na : DINT ;	
  nb : DINT ;	
  ra : REAL ;	
  rb : REAL ;	
END_VAR
VAR_OUTPUT
  yw : WORD ;	
  yd : DWORD ;	
  yi : INT ;	
  yn : DINT ;	
  yr : REAL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14044 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  dwa : DWORD;
  dwb : DWORD;
  ia : INT;
  ib : INT;
  na : DINT;
  nb : DINT;
  ra : REAL;
  rb : REAL;
END_VAR
VAR_OUTPUT
  yw : WORD;
  yd : DWORD;
  yi : INT;
  yn : DINT;
  yr : REAL;
END_VAR
BEGIN
  yw := wa AND wb XOR W#16#0;
END_FUNCTION
"#,
    },
    Case {
        number: 14045,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 fb c2 00 04 49 00 30 07 ff ff 41 00 fb c6 00 16 68 2c 65 00",
        ssb: "01 00 00 1e 00 00 00 04 01 04 01 06 01 06 01 05 01 05 01 07 01 07 01 08 01 08 01 04 02 06 02 05 02 07 02 08 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  dwa : DWORD ;	
  dwb : DWORD ;	
  ia : INT ;	
  ib : INT ;	
  na : DINT ;	
  nb : DINT ;	
  ra : REAL ;	
  rb : REAL ;	
END_VAR
VAR_OUTPUT
  yw : WORD ;	
  yd : DWORD ;	
  yi : INT ;	
  yn : DINT ;	
  yr : REAL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14045 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  dwa : DWORD;
  dwb : DWORD;
  ia : INT;
  ib : INT;
  na : DINT;
  nb : DINT;
  ra : REAL;
  rb : REAL;
END_VAR
VAR_OUTPUT
  yw : WORD;
  yd : DWORD;
  yi : INT;
  yn : DINT;
  yr : REAL;
END_VAR
BEGIN
  yw := (wa OR wb) AND W#16#FFFF;
END_FUNCTION
"#,
    },
    // The source writes `yd := (dwa AND dwb) OR DW#16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14046,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 06 fb c3 00 08 68 37 38 07 00 00 00 00 68 47 fb c7 00 18 68 2c 65 00",
        ssb: "01 00 00 1e 00 00 00 04 01 04 01 06 01 06 01 05 01 05 01 07 01 07 01 08 01 08 01 04 02 06 02 05 02 07 02 08 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  dwa : DWORD ;	
  dwb : DWORD ;	
  ia : INT ;	
  ib : INT ;	
  na : DINT ;	
  nb : DINT ;	
  ra : REAL ;	
  rb : REAL ;	
END_VAR
VAR_OUTPUT
  yw : WORD ;	
  yd : DWORD ;	
  yi : INT ;	
  yn : DINT ;	
  yr : REAL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14046 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  dwa : DWORD;
  dwb : DWORD;
  ia : INT;
  ib : INT;
  na : DINT;
  nb : DINT;
  ra : REAL;
  rb : REAL;
END_VAR
VAR_OUTPUT
  yw : WORD;
  yd : DWORD;
  yi : INT;
  yn : DINT;
  yr : REAL;
END_VAR
BEGIN
  yd := dwa AND dwb OR DW#16#0;
END_FUNCTION
"#,
    },
    Case {
        number: 14047,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 06 fb c3 00 08 68 47 38 07 00 00 00 00 68 57 fb c7 00 18 68 2c 65 00",
        ssb: "01 00 00 1e 00 00 00 04 01 04 01 06 01 06 01 05 01 05 01 07 01 07 01 08 01 08 01 04 02 06 02 05 02 07 02 08 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  dwa : DWORD ;	
  dwb : DWORD ;	
  ia : INT ;	
  ib : INT ;	
  na : DINT ;	
  nb : DINT ;	
  ra : REAL ;	
  rb : REAL ;	
END_VAR
VAR_OUTPUT
  yw : WORD ;	
  yd : DWORD ;	
  yi : INT ;	
  yn : DINT ;	
  yr : REAL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14047 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  dwa : DWORD;
  dwb : DWORD;
  ia : INT;
  ib : INT;
  na : DINT;
  nb : DINT;
  ra : REAL;
  rb : REAL;
END_VAR
VAR_OUTPUT
  yw : WORD;
  yd : DWORD;
  yi : INT;
  yn : DINT;
  yr : REAL;
END_VAR
BEGIN
  yd := (dwa OR dwb) XOR DW#16#0;
END_FUNCTION
"#,
    },
    Case {
        number: 14048,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 06 fb c3 00 08 68 47 38 07 ff ff ff ff 68 37 fb c7 00 18 68 2c 65 00",
        ssb: "01 00 00 1e 00 00 00 04 01 04 01 06 01 06 01 05 01 05 01 07 01 07 01 08 01 08 01 04 02 06 02 05 02 07 02 08 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  dwa : DWORD ;	
  dwb : DWORD ;	
  ia : INT ;	
  ib : INT ;	
  na : DINT ;	
  nb : DINT ;	
  ra : REAL ;	
  rb : REAL ;	
END_VAR
VAR_OUTPUT
  yw : WORD ;	
  yd : DWORD ;	
  yi : INT ;	
  yn : DINT ;	
  yr : REAL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14048 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  dwa : DWORD;
  dwb : DWORD;
  ia : INT;
  ib : INT;
  na : DINT;
  nb : DINT;
  ra : REAL;
  rb : REAL;
END_VAR
VAR_OUTPUT
  yw : WORD;
  yd : DWORD;
  yi : INT;
  yn : DINT;
  yr : REAL;
END_VAR
BEGIN
  yd := (dwa OR dwb) AND DW#16#FFFFFFFF;
END_FUNCTION
"#,
    },
    // The source writes `yi := (ia + ib) + 0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14049,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 0a fb c2 00 0c 79 00 30 03 00 00 79 00 fb c6 00 1a 68 2c 65 00",
        ssb: "01 00 00 1e 00 00 00 04 01 04 01 06 01 06 01 05 01 05 01 07 01 07 01 08 01 08 01 04 02 06 02 05 02 07 02 08 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  dwa : DWORD ;	
  dwb : DWORD ;	
  ia : INT ;	
  ib : INT ;	
  na : DINT ;	
  nb : DINT ;	
  ra : REAL ;	
  rb : REAL ;	
END_VAR
VAR_OUTPUT
  yw : WORD ;	
  yd : DWORD ;	
  yi : INT ;	
  yn : DINT ;	
  yr : REAL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14049 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  dwa : DWORD;
  dwb : DWORD;
  ia : INT;
  ib : INT;
  na : DINT;
  nb : DINT;
  ra : REAL;
  rb : REAL;
END_VAR
VAR_OUTPUT
  yw : WORD;
  yd : DWORD;
  yi : INT;
  yn : DINT;
  yr : REAL;
END_VAR
BEGIN
  yi := ia + ib + 0;
END_FUNCTION
"#,
    },
    Case {
        number: 14050,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 0a fb c2 00 0c 79 00 30 03 00 01 60 04 fb c6 00 1a 68 2c 65 00",
        ssb: "01 00 00 1e 00 00 00 04 01 04 01 06 01 06 01 05 01 05 01 07 01 07 01 08 01 08 01 04 02 06 02 05 02 07 02 08 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  dwa : DWORD ;	
  dwb : DWORD ;	
  ia : INT ;	
  ib : INT ;	
  na : DINT ;	
  nb : DINT ;	
  ra : REAL ;	
  rb : REAL ;	
END_VAR
VAR_OUTPUT
  yw : WORD ;	
  yd : DWORD ;	
  yi : INT ;	
  yn : DINT ;	
  yr : REAL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14050 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  dwa : DWORD;
  dwb : DWORD;
  ia : INT;
  ib : INT;
  na : DINT;
  nb : DINT;
  ra : REAL;
  rb : REAL;
END_VAR
VAR_OUTPUT
  yw : WORD;
  yd : DWORD;
  yi : INT;
  yn : DINT;
  yr : REAL;
END_VAR
BEGIN
  yi := (ia + ib) * 1;
END_FUNCTION
"#,
    },
    // The source writes `yn := (na + nb) - DINT#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14051,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0e fb c3 00 10 60 0d 38 03 00 00 00 00 60 09 fb c7 00 1c 68 2c 65 00",
        ssb: "01 00 00 1e 00 00 00 04 01 04 01 06 01 06 01 05 01 05 01 07 01 07 01 08 01 08 01 04 02 06 02 05 02 07 02 08 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  dwa : DWORD ;	
  dwb : DWORD ;	
  ia : INT ;	
  ib : INT ;	
  na : DINT ;	
  nb : DINT ;	
  ra : REAL ;	
  rb : REAL ;	
END_VAR
VAR_OUTPUT
  yw : WORD ;	
  yd : DWORD ;	
  yi : INT ;	
  yn : DINT ;	
  yr : REAL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14051 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  dwa : DWORD;
  dwb : DWORD;
  ia : INT;
  ib : INT;
  na : DINT;
  nb : DINT;
  ra : REAL;
  rb : REAL;
END_VAR
VAR_OUTPUT
  yw : WORD;
  yd : DWORD;
  yi : INT;
  yn : DINT;
  yr : REAL;
END_VAR
BEGIN
  yn := na + nb - 0;
END_FUNCTION
"#,
    },
    Case {
        number: 14052,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 12 fb c3 00 14 60 0f 38 01 3f 80 00 00 60 07 fb c7 00 1e 68 2c 65 00",
        ssb: "01 00 00 1e 00 00 00 04 01 04 01 06 01 06 01 05 01 05 01 07 01 07 01 08 01 08 01 04 02 06 02 05 02 07 02 08 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  dwa : DWORD ;	
  dwb : DWORD ;	
  ia : INT ;	
  ib : INT ;	
  na : DINT ;	
  nb : DINT ;	
  ra : REAL ;	
  rb : REAL ;	
END_VAR
VAR_OUTPUT
  yw : WORD ;	
  yd : DWORD ;	
  yi : INT ;	
  yn : DINT ;	
  yr : REAL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14052 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  dwa : DWORD;
  dwb : DWORD;
  ia : INT;
  ib : INT;
  na : DINT;
  nb : DINT;
  ra : REAL;
  rb : REAL;
END_VAR
VAR_OUTPUT
  yw : WORD;
  yd : DWORD;
  yi : INT;
  yn : DINT;
  yr : REAL;
END_VAR
BEGIN
  yr := (ra + rb) * 1.0;
END_FUNCTION
"#,
    },
    Case {
        number: 14053,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 fb c2 00 0a 68 1e 70 02 68 1e 70 02 60 01 fb c6 00 1a 68 2c 65 00",
        ssb: "01 00 00 1e 00 00 00 04 01 04 01 06 01 06 01 05 01 05 01 07 01 07 01 08 01 08 01 04 02 06 02 05 02 07 02 08 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  dwa : DWORD ;	
  dwb : DWORD ;	
  ia : INT ;	
  ib : INT ;	
  na : DINT ;	
  nb : DINT ;	
  ra : REAL ;	
  rb : REAL ;	
END_VAR
VAR_OUTPUT
  yw : WORD ;	
  yd : DWORD ;	
  yi : INT ;	
  yn : DINT ;	
  yr : REAL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14053 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  dwa : DWORD;
  dwb : DWORD;
  ia : INT;
  ib : INT;
  na : DINT;
  nb : DINT;
  ra : REAL;
  rb : REAL;
END_VAR
VAR_OUTPUT
  yw : WORD;
  yd : DWORD;
  yi : INT;
  yn : DINT;
  yr : REAL;
END_VAR
BEGIN
  yi := 0 MOD ia;
END_FUNCTION
"#,
    },
    // The source writes `yi := (0 MOD 255) MOD ia;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14054,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 fb c2 00 0a 68 1e 70 02 68 1e 70 02 60 01 fb c6 00 1a 68 2c 65 00",
        ssb: "01 00 00 1e 00 00 00 04 01 04 01 06 01 06 01 05 01 05 01 07 01 07 01 08 01 08 01 04 02 06 02 05 02 07 02 08 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  dwa : DWORD ;	
  dwb : DWORD ;	
  ia : INT ;	
  ib : INT ;	
  na : DINT ;	
  nb : DINT ;	
  ra : REAL ;	
  rb : REAL ;	
END_VAR
VAR_OUTPUT
  yw : WORD ;	
  yd : DWORD ;	
  yi : INT ;	
  yn : DINT ;	
  yr : REAL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14054 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  dwa : DWORD;
  dwb : DWORD;
  ia : INT;
  ib : INT;
  na : DINT;
  nb : DINT;
  ra : REAL;
  rb : REAL;
END_VAR
VAR_OUTPUT
  yw : WORD;
  yd : DWORD;
  yi : INT;
  yn : DINT;
  yr : REAL;
END_VAR
BEGIN
  yi := 0 MOD ia;
END_FUNCTION
"#,
    },
    // The source writes `yw := wa OR W#16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14055,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 fb c6 00 16 68 2c 65 00",
        ssb: "01 00 00 1e 00 00 00 04 01 04 01 06 01 06 01 05 01 05 01 07 01 07 01 08 01 08 01 04 02 06 02 05 02 07 02 08 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  dwa : DWORD ;	
  dwb : DWORD ;	
  ia : INT ;	
  ib : INT ;	
  na : DINT ;	
  nb : DINT ;	
  ra : REAL ;	
  rb : REAL ;	
END_VAR
VAR_OUTPUT
  yw : WORD ;	
  yd : DWORD ;	
  yi : INT ;	
  yn : DINT ;	
  yr : REAL ;	
END_VAR
"#,
        source: r#"FUNCTION FC14055 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  dwa : DWORD;
  dwb : DWORD;
  ia : INT;
  ib : INT;
  na : DINT;
  nb : DINT;
  ra : REAL;
  rb : REAL;
END_VAR
VAR_OUTPUT
  yw : WORD;
  yd : DWORD;
  yi : INT;
  yn : DINT;
  yr : REAL;
END_VAR
BEGIN
  yw := wa;
END_FUNCTION
"#,
    },
    // The source writes `yw := (wa AND wb) OR (W#16#0);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14056,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 30 07 00 00 49 00 fb c6 00 16 68 2c 65 00",
        ssb: "01 00 00 1e 00 00 00 04 01 04 01 06 01 06 01 05 01 05 01 07 01 07 01 08 01 08 01 04 02 06 02 05 02 07 02 08 02 00",
        declarations: r#"
VAR_INPUT
  wa : WORD ;	
  wb : WORD ;	
  dwa : DWORD ;	
  dwb : DWORD ;	
  ia : INT ;	
  ib : INT ;	
  na : DINT ;	
  nb : DINT ;	
  ra : REAL ;	
  rb : REAL ;	
END_VAR
VAR_OUTPUT
  yw : WORD ;	
  yd : DWORD ;	
  yi : INT ;	
  yn : DINT ;	
  yr : REAL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14056 : VOID
VAR_INPUT
  wa : WORD;
  wb : WORD;
  dwa : DWORD;
  dwb : DWORD;
  ia : INT;
  ib : INT;
  na : DINT;
  nb : DINT;
  ra : REAL;
  rb : REAL;
END_VAR
VAR_OUTPUT
  yw : WORD;
  yd : DWORD;
  yi : INT;
  yn : DINT;
  yr : REAL;
END_VAR
BEGIN
  yw := wa AND wb OR W#16#0;
END_FUNCTION
"#,
    },
];
