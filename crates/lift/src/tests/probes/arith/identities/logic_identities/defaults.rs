//! Default options, without an option pragma (FC14029-FC14042).

use crate::tests::Case;

pub(in crate::tests) const LOGIC_IDENTITIES_DEFAULTS: &[Case] = &[
    // The source writes `yw := (wa AND wb) OR W#16#0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14029,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 fb c6 00 16 68 2c 65 00",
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
        source: r#"FUNCTION FC14029 : VOID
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
        number: 14030,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 fb c6 00 16 68 2c 65 00",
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
        source: r#"FUNCTION FC14030 : VOID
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
        number: 14031,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 fb c2 00 04 49 00 fb c6 00 16 68 2c 65 00",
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
        source: r#"FUNCTION FC14031 : VOID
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
        number: 14032,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 06 fb c3 00 08 68 37 fb c7 00 18 68 2c 65 00",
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
        source: r#"FUNCTION FC14032 : VOID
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
        number: 14033,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 06 fb c3 00 08 68 47 fb c7 00 18 68 2c 65 00",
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
        source: r#"FUNCTION FC14033 : VOID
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
        number: 14034,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 06 fb c3 00 08 68 47 fb c7 00 18 68 2c 65 00",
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
        source: r#"FUNCTION FC14034 : VOID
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
        number: 14035,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 0a fb c2 00 0c 79 00 fb c6 00 1a 68 2c 65 00",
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
        source: r#"FUNCTION FC14035 : VOID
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
        number: 14036,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 0a fb c2 00 0c 79 00 fb c6 00 1a 68 2c 65 00",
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
        source: r#"FUNCTION FC14036 : VOID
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
        number: 14037,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0e fb c3 00 10 60 0d fb c7 00 1c 68 2c 65 00",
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
        source: r#"FUNCTION FC14037 : VOID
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
        number: 14038,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 12 fb c3 00 14 60 0f fb c7 00 1e 68 2c 65 00",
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
        source: r#"FUNCTION FC14038 : VOID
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
        number: 14039,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 fb c6 00 1a 68 2c 65 00",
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
        source: r#"FUNCTION FC14039 : VOID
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
        number: 14040,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 fb c6 00 1a 68 2c 65 00",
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
        source: r#"FUNCTION FC14040 : VOID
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
        number: 14041,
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
        source: r#"FUNCTION FC14041 : VOID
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
        number: 14042,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 fb c2 00 04 41 00 fb c6 00 16 68 2c 65 00",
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
        source: r#"FUNCTION FC14042 : VOID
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
];
