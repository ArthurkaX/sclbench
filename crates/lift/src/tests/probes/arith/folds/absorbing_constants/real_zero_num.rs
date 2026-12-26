//! REAL division of constant 0.0 by a variable, alone or in a sum (FC14221-FC14232).

use crate::tests::Case;

pub(in crate::tests) const ABSORBING_CONSTANTS_REAL_ZERO_NUM: &[Case] = &[
    // The source writes `ry := (0.0 / ra) + (rb * rc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14221,
        code: "68 1d 68 2c 41 61 00 00 38 01 00 00 00 00 fb c3 00 02 60 03 fb c3 00 04 70 02 7e 67 00 02 70 02 fb c3 00 06 60 07 7e 63 00 02 60 0f fb c7 00 10 68 2c 65 00",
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
FUNCTION FC14221 : VOID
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
  ry := 0.0 / ra + rb * rc;
END_FUNCTION
"#,
    },
    // The source writes `ry := (0.0 / ra) + (rb * rc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14222,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 04 fb c3 00 06 60 07 fb c7 00 10 68 2c 65 00",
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
        source: r#"FUNCTION FC14222 : VOID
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
  ry := rb * rc;
END_FUNCTION
"#,
    },
    // The source writes `ry := (0.0 / ra) + (rb * rc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14223,
        code: "68 1d 68 2c 68 1d 41 61 00 00 38 01 00 00 00 00 fb c3 00 02 60 03 7e 67 00 02 fb c3 00 04 fb c3 00 06 60 07 7e 67 00 06 7e 63 00 02 7e 63 00 06 60 0f fb c7 00 10 00 61 00 00 68 2c 65 00",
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
FUNCTION FC14223 : VOID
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
  ry := 0.0 / ra + rb * rc;
END_FUNCTION
"#,
    },
    // The source writes `ry := (0.0 / ra) + (rb * rc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14224,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 04 fb c3 00 06 60 07 fb c7 00 10 00 61 00 00 68 2c 65 00",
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
FUNCTION FC14224 : VOID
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
  ry := rb * rc;
END_FUNCTION
"#,
    },
    Case {
        number: 14225,
        code: "68 1d 68 2c 41 61 00 00 38 01 00 00 00 00 fb c3 00 02 60 03 fb c7 00 10 68 2c 65 00",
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
FUNCTION FC14225 : VOID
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
  ry := 0.0 / ra;
END_FUNCTION
"#,
    },
    // The source writes `ry := 0.0 / ra;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14226,
        code: "68 1d 68 2c 41 61 00 00 38 01 00 00 00 00 fb c7 00 10 68 2c 65 00",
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
        source: r#"FUNCTION FC14226 : VOID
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
  ry := 0.0;
END_FUNCTION
"#,
    },
    Case {
        number: 14227,
        code: "68 1d 68 2c 68 1d 41 61 00 00 38 01 00 00 00 00 fb c3 00 02 60 03 fb c7 00 10 00 61 00 00 68 2c 65 00",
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
FUNCTION FC14227 : VOID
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
  ry := 0.0 / ra;
END_FUNCTION
"#,
    },
    // The source writes `ry := 0.0 / ra;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14228,
        code: "68 1d 68 2c 68 1d 41 61 00 00 38 01 00 00 00 00 fb c7 00 10 00 61 00 00 68 2c 65 00",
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
FUNCTION FC14228 : VOID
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
  ry := 0.0;
END_FUNCTION
"#,
    },
    // The source writes `ry := (0.0 / (ra + rb)) + rc;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14229,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 04 60 0f 38 01 00 00 00 00 70 02 60 03 fb c3 00 06 60 0f fb c7 00 10 68 2c 65 00",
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
FUNCTION FC14229 : VOID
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
  ry := 0.0 / (ra + rb) + rc;
END_FUNCTION
"#,
    },
    // The source writes `ry := (0.0 / (ra + rb)) + rc;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14230,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 06 fb c7 00 10 68 2c 65 00",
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
        source: r#"FUNCTION FC14230 : VOID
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
  ry := rc;
END_FUNCTION
"#,
    },
    // The source writes `ry := (0.0 / (ra + rb)) + rc;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14231,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 02 fb c3 00 04 60 0f 7e 67 00 02 38 01 00 00 00 00 7e 63 00 02 60 03 7e 67 00 02 7e 63 00 02 fb c3 00 06 60 0f fb c7 00 10 00 61 00 00 68 2c 65 00",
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
FUNCTION FC14231 : VOID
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
  ry := 0.0 / (ra + rb) + rc;
END_FUNCTION
"#,
    },
    // The source writes `ry := (0.0 / (ra + rb)) + rc;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14232,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 06 fb c7 00 10 00 61 00 00 68 2c 65 00",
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
FUNCTION FC14232 : VOID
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
  ry := rc;
END_FUNCTION
"#,
    },
];
