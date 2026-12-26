//! Scl_OptimizeObjectCode off: identities folded without debug info and kept with it (FC14001-FC14028).

use crate::tests::Case;

pub(in crate::tests) const LOGIC_IDENTITIES_UNOPTIMIZED: &[Case] = &[
    // The source writes `yw := (wa AND wb) OR W#16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14001,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 fb c6 00 16 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14001 : VOID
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
  yw := wa AND wb;
END_FUNCTION
"#,
    },
    // The source writes `yw := (wa AND wb) XOR W#16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14002,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 fb c6 00 16 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14002 : VOID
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
  yw := wa AND wb;
END_FUNCTION
"#,
    },
    // The source writes `yw := (wa OR wb) AND W#16#FFFF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14003,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 fb c2 00 04 49 00 fb c6 00 16 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14003 : VOID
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
  yw := wa OR wb;
END_FUNCTION
"#,
    },
    // The source writes `yd := (dwa AND dwb) OR DW#16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14004,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 06 fb c3 00 08 68 37 fb c7 00 18 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14004 : VOID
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
  yd := dwa AND dwb;
END_FUNCTION
"#,
    },
    // The source writes `yd := (dwa OR dwb) XOR DW#16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14005,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 06 fb c3 00 08 68 47 fb c7 00 18 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14005 : VOID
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
  yd := dwa OR dwb;
END_FUNCTION
"#,
    },
    // The source writes `yd := (dwa OR dwb) AND DW#16#FFFFFFFF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14006,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 06 fb c3 00 08 68 47 fb c7 00 18 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14006 : VOID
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
  yd := dwa OR dwb;
END_FUNCTION
"#,
    },
    // The source writes `yi := (ia + ib) + 0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14007,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 0a fb c2 00 0c 79 00 fb c6 00 1a 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14007 : VOID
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
  yi := ia + ib;
END_FUNCTION
"#,
    },
    // The source writes `yi := (ia + ib) * 1;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14008,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 0a fb c2 00 0c 79 00 fb c6 00 1a 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14008 : VOID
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
  yi := ia + ib;
END_FUNCTION
"#,
    },
    // The source writes `yn := (na + nb) - DINT#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14009,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 0e fb c3 00 10 60 0d fb c7 00 1c 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14009 : VOID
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
  yn := na + nb;
END_FUNCTION
"#,
    },
    // The source writes `yr := (ra + rb) * 1.0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14010,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 12 fb c3 00 14 60 0f fb c7 00 1e 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14010 : VOID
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
  yr := ra + rb;
END_FUNCTION
"#,
    },
    // The source writes `yi := 0 MOD ia;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14011,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 03 00 00 fb c6 00 1a 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14011 : VOID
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
  yi := 0;
END_FUNCTION
"#,
    },
    // The source writes `yi := (0 MOD 255) MOD ia;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14012,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 03 00 00 fb c6 00 1a 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14012 : VOID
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
  yi := 0;
END_FUNCTION
"#,
    },
    // The source writes `yw := wa OR W#16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14013,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 fb c6 00 16 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14013 : VOID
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
        number: 14014,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 fb c6 00 16 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14014 : VOID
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
  yw := wa AND wb;
END_FUNCTION
"#,
    },
    // The source writes `yw := (wa AND wb) OR W#16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14015,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 7e 66 00 02 7e 62 00 02 30 07 00 00 49 00 fb c6 00 16 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14015 : VOID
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
        number: 14016,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 7e 66 00 02 7e 62 00 02 30 07 00 00 51 00 fb c6 00 16 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14016 : VOID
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
        number: 14017,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 fb c2 00 04 49 00 7e 66 00 02 7e 62 00 02 30 07 ff ff 41 00 fb c6 00 16 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14017 : VOID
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
        number: 14018,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 06 fb c3 00 08 68 37 7e 67 00 02 7e 63 00 02 38 07 00 00 00 00 68 47 fb c7 00 18 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14018 : VOID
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
        number: 14019,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 06 fb c3 00 08 68 47 7e 67 00 02 7e 63 00 02 38 07 00 00 00 00 68 57 fb c7 00 18 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14019 : VOID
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
        number: 14020,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 06 fb c3 00 08 68 47 7e 67 00 02 7e 63 00 02 38 07 ff ff ff ff 68 37 fb c7 00 18 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14020 : VOID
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
        number: 14021,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 0a fb c2 00 0c 79 00 7e 66 00 02 7e 62 00 02 30 03 00 00 79 00 fb c6 00 1a 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14021 : VOID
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
        number: 14022,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 0a fb c2 00 0c 79 00 7e 66 00 02 7e 62 00 02 30 03 00 01 60 04 fb c6 00 1a 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14022 : VOID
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
        number: 14023,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 0e fb c3 00 10 60 0d 7e 67 00 02 7e 63 00 02 38 03 00 00 00 00 60 09 fb c7 00 1c 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14023 : VOID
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
        number: 14024,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 12 fb c3 00 14 60 0f 7e 67 00 02 7e 63 00 02 38 01 3f 80 00 00 60 07 fb c7 00 1e 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14024 : VOID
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
        number: 14025,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 03 00 00 fb c2 00 0a 68 1e 70 02 68 1e 70 02 60 01 fb c6 00 1a 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14025 : VOID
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
        number: 14026,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 03 00 00 fb c2 00 0a 68 1e 70 02 68 1e 70 02 60 01 fb c6 00 1a 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14026 : VOID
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
        number: 14027,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 fb c6 00 16 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14027 : VOID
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
        number: 14028,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 7e 66 00 02 7e 62 00 02 30 07 00 00 49 00 fb c6 00 16 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14028 : VOID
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
