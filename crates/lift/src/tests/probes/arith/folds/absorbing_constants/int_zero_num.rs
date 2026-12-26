//! INT and DINT division of constant 0 by a variable, added to a value (FC14233-FC14240).

use crate::tests::Case;

pub(in crate::tests) const ABSORBING_CONSTANTS_INT_ZERO_NUM: &[Case] = &[
    // The source writes `iy := (0 / ia) + ib;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14233,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 fb c2 00 08 60 00 fb c2 00 0a 79 00 fb c6 00 12 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 08 01 08 01 08 01 05 01 05 01 07 01 07 01 08 02 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ra : REAL ;	
  rb : REAL ;	
  rc : REAL ;	
  ia : INT ;	
  ib : INT ;	
  da : DINT ;	
  dk : DINT ;	
END_VAR
VAR_OUTPUT
  ry : REAL ;	
  iy : INT ;	
  dy : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14233 : VOID
VAR_INPUT
  ra : REAL;
  rb : REAL;
  rc : REAL;
  ia : INT;
  ib : INT;
  da : DINT;
  dk : DINT;
END_VAR
VAR_OUTPUT
  ry : REAL;
  iy : INT;
  dy : DINT;
END_VAR
BEGIN
  iy := 0 / ia + ib;
END_FUNCTION
"#,
    },
    // The source writes `iy := (0 / ia) + ib;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14234,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 0a fb c6 00 12 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 08 01 08 01 08 01 05 01 05 01 07 01 07 01 08 02 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ra : REAL ;	
  rb : REAL ;	
  rc : REAL ;	
  ia : INT ;	
  ib : INT ;	
  da : DINT ;	
  dk : DINT ;	
END_VAR
VAR_OUTPUT
  ry : REAL ;	
  iy : INT ;	
  dy : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC14234 : VOID
VAR_INPUT
  ra : REAL;
  rb : REAL;
  rc : REAL;
  ia : INT;
  ib : INT;
  da : DINT;
  dk : DINT;
END_VAR
VAR_OUTPUT
  ry : REAL;
  iy : INT;
  dy : DINT;
END_VAR
BEGIN
  iy := ib;
END_FUNCTION
"#,
    },
    // The source writes `iy := (0 / ia) + ib;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14235,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 03 00 00 fb c2 00 08 60 00 7e 66 00 02 7e 62 00 02 fb c2 00 0a 79 00 fb c6 00 12 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 08 01 08 01 08 01 05 01 05 01 07 01 07 01 08 02 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ra : REAL ;	
  rb : REAL ;	
  rc : REAL ;	
  ia : INT ;	
  ib : INT ;	
  da : DINT ;	
  dk : DINT ;	
END_VAR
VAR_OUTPUT
  ry : REAL ;	
  iy : INT ;	
  dy : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14235 : VOID
VAR_INPUT
  ra : REAL;
  rb : REAL;
  rc : REAL;
  ia : INT;
  ib : INT;
  da : DINT;
  dk : DINT;
END_VAR
VAR_OUTPUT
  ry : REAL;
  iy : INT;
  dy : DINT;
END_VAR
BEGIN
  iy := 0 / ia + ib;
END_FUNCTION
"#,
    },
    // The source writes `iy := (0 / ia) + ib;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14236,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 0a fb c6 00 12 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 08 01 08 01 08 01 05 01 05 01 07 01 07 01 08 02 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ra : REAL ;	
  rb : REAL ;	
  rc : REAL ;	
  ia : INT ;	
  ib : INT ;	
  da : DINT ;	
  dk : DINT ;	
END_VAR
VAR_OUTPUT
  ry : REAL ;	
  iy : INT ;	
  dy : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14236 : VOID
VAR_INPUT
  ra : REAL;
  rb : REAL;
  rc : REAL;
  ia : INT;
  ib : INT;
  da : DINT;
  dk : DINT;
END_VAR
VAR_OUTPUT
  ry : REAL;
  iy : INT;
  dy : DINT;
END_VAR
BEGIN
  iy := ib;
END_FUNCTION
"#,
    },
    // The source writes `dy := (DINT#0 / da) + dk;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14237,
        code: "68 1d 68 2c 41 61 00 00 38 03 00 00 00 00 fb c3 00 0c 60 0e fb c3 00 0e 60 0d fb c7 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 08 01 08 01 08 01 05 01 05 01 07 01 07 01 08 02 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ra : REAL ;	
  rb : REAL ;	
  rc : REAL ;	
  ia : INT ;	
  ib : INT ;	
  da : DINT ;	
  dk : DINT ;	
END_VAR
VAR_OUTPUT
  ry : REAL ;	
  iy : INT ;	
  dy : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14237 : VOID
VAR_INPUT
  ra : REAL;
  rb : REAL;
  rc : REAL;
  ia : INT;
  ib : INT;
  da : DINT;
  dk : DINT;
END_VAR
VAR_OUTPUT
  ry : REAL;
  iy : INT;
  dy : DINT;
END_VAR
BEGIN
  dy := 0 / da + dk;
END_FUNCTION
"#,
    },
    // The source writes `dy := (DINT#0 / da) + dk;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14238,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0e fb c7 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 08 01 08 01 08 01 05 01 05 01 07 01 07 01 08 02 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ra : REAL ;	
  rb : REAL ;	
  rc : REAL ;	
  ia : INT ;	
  ib : INT ;	
  da : DINT ;	
  dk : DINT ;	
END_VAR
VAR_OUTPUT
  ry : REAL ;	
  iy : INT ;	
  dy : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC14238 : VOID
VAR_INPUT
  ra : REAL;
  rb : REAL;
  rc : REAL;
  ia : INT;
  ib : INT;
  da : DINT;
  dk : DINT;
END_VAR
VAR_OUTPUT
  ry : REAL;
  iy : INT;
  dy : DINT;
END_VAR
BEGIN
  dy := dk;
END_FUNCTION
"#,
    },
    // The source writes `dy := (DINT#0 / da) + dk;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14239,
        code: "68 1d 68 2c 68 1d 41 61 00 00 38 03 00 00 00 00 fb c3 00 0c 60 0e 7e 67 00 02 7e 63 00 02 fb c3 00 0e 60 0d fb c7 00 14 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 08 01 08 01 08 01 05 01 05 01 07 01 07 01 08 02 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ra : REAL ;	
  rb : REAL ;	
  rc : REAL ;	
  ia : INT ;	
  ib : INT ;	
  da : DINT ;	
  dk : DINT ;	
END_VAR
VAR_OUTPUT
  ry : REAL ;	
  iy : INT ;	
  dy : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC14239 : VOID
VAR_INPUT
  ra : REAL;
  rb : REAL;
  rc : REAL;
  ia : INT;
  ib : INT;
  da : DINT;
  dk : DINT;
END_VAR
VAR_OUTPUT
  ry : REAL;
  iy : INT;
  dy : DINT;
END_VAR
BEGIN
  dy := 0 / da + dk;
END_FUNCTION
"#,
    },
    // The source writes `dy := (DINT#0 / da) + dk;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14240,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 0e fb c7 00 14 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 08 01 08 01 08 01 05 01 05 01 07 01 07 01 08 02 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ra : REAL ;	
  rb : REAL ;	
  rc : REAL ;	
  ia : INT ;	
  ib : INT ;	
  da : DINT ;	
  dk : DINT ;	
END_VAR
VAR_OUTPUT
  ry : REAL ;	
  iy : INT ;	
  dy : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14240 : VOID
VAR_INPUT
  ra : REAL;
  rb : REAL;
  rc : REAL;
  ia : INT;
  ib : INT;
  da : DINT;
  dk : DINT;
END_VAR
VAR_OUTPUT
  ry : REAL;
  iy : INT;
  dy : DINT;
END_VAR
BEGIN
  dy := dk;
END_FUNCTION
"#,
    },
];
