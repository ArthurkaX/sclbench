//! REAL division of a variable by constant 0.0 (FC14241-FC14244).

use crate::tests::Case;

pub(in crate::tests) const ABSORBING_CONSTANTS_REAL_ZERO_DEN: &[Case] = &[
    Case {
        number: 14241,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 38 01 00 00 00 00 60 03 fb c7 00 10 68 2c 65 00",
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
        source: r#"FUNCTION FC14241 : VOID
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
  ry := ra / 0.0;
END_FUNCTION
"#,
    },
    Case {
        number: 14242,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 38 01 00 00 00 00 60 03 fb c7 00 10 68 2c 65 00",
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
        source: r#"FUNCTION FC14242 : VOID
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
  ry := ra / 0.0;
END_FUNCTION
"#,
    },
    Case {
        number: 14243,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 02 38 01 00 00 00 00 60 03 fb c7 00 10 00 61 00 00 68 2c 65 00",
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
FUNCTION FC14243 : VOID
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
  ry := ra / 0.0;
END_FUNCTION
"#,
    },
    Case {
        number: 14244,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 02 38 01 00 00 00 00 60 03 fb c7 00 10 00 61 00 00 68 2c 65 00",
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
FUNCTION FC14244 : VOID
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
  ry := ra / 0.0;
END_FUNCTION
"#,
    },
];
