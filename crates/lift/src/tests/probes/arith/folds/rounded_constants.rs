//! A DINT constant past an INT that a folded function copies the OK flag for
//! is ROUND's of a REAL: `ROUND(-100000.0)` and `-DINT#1000 * ROUND(100.0)`
//! are both `SAVE; L L#-100000`; within an INT it is INT_TO_DINT's. Generated
//! by gen_tests.py from oracle runs lift673.

use crate::tests::Case;

pub(in crate::tests) const ROUNDED_CONSTANTS: &[Case] = &[
    // The source writes `dvx := -DINT#1000 * ROUND(100.0);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14440,
        code: "68 1d 68 2c 68 1d 41 61 00 00 00 61 00 00 68 2c 38 03 ff fe 79 60 fb c7 00 0c fb c3 00 02 fb c7 00 08 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 06 01 04 01 08 01 06 02 04 02 07 02 07 03 00",
        declarations: r#"
VAR_INPUT
  idw : DWORD ;	
  iw : WORD ;	
  rvv : REAL ;	
END_VAR
VAR_OUTPUT
  odw : DWORD ;	
  ow : WORD ;	
  dvx : DINT ;	
END_VAR
VAR_IN_OUT
  dva : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14440 : VOID
VAR_INPUT
  idw : DWORD;
  iw : WORD;
  rvv : REAL;
END_VAR
VAR_OUTPUT
  odw : DWORD;
  ow : WORD;
  dvx : DINT;
END_VAR
VAR_IN_OUT
  dva : DINT;
END_VAR
BEGIN
  dvx := ROUND(-100000.0);
  odw := idw;
END_FUNCTION
"#,
    },
    Case {
        number: 14441,
        code: "68 1d 68 2c 68 1d 41 61 00 00 00 61 00 00 68 2c 38 03 ff fe 79 60 fb c7 00 0c fb c3 00 02 fb c7 00 08 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 06 01 04 01 08 01 06 02 04 02 07 02 07 03 00",
        declarations: r#"
VAR_INPUT
  idw : DWORD ;	
  iw : WORD ;	
  rvv : REAL ;	
END_VAR
VAR_OUTPUT
  odw : DWORD ;	
  ow : WORD ;	
  dvx : DINT ;	
END_VAR
VAR_IN_OUT
  dva : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14441 : VOID
VAR_INPUT
  idw : DWORD;
  iw : WORD;
  rvv : REAL;
END_VAR
VAR_OUTPUT
  odw : DWORD;
  ow : WORD;
  dvx : DINT;
END_VAR
VAR_IN_OUT
  dva : DINT;
END_VAR
BEGIN
  dvx := ROUND(-100000.0);
  odw := idw;
END_FUNCTION
"#,
    },
    // The source writes `dvx := -DINT#1000 * ROUND(100.0);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14443,
        code: "68 1d 68 2c 41 61 00 00 68 2c 38 03 ff fe 79 60 fb c7 00 0c fb c3 00 02 fb c7 00 08 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 06 01 04 01 08 01 06 02 04 02 07 02 07 03 00",
        declarations: r#"
VAR_INPUT
  idw : DWORD ;	
  iw : WORD ;	
  rvv : REAL ;	
END_VAR
VAR_OUTPUT
  odw : DWORD ;	
  ow : WORD ;	
  dvx : DINT ;	
END_VAR
VAR_IN_OUT
  dva : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14443 : VOID
VAR_INPUT
  idw : DWORD;
  iw : WORD;
  rvv : REAL;
END_VAR
VAR_OUTPUT
  odw : DWORD;
  ow : WORD;
  dvx : DINT;
END_VAR
VAR_IN_OUT
  dva : DINT;
END_VAR
BEGIN
  dvx := ROUND(-100000.0);
  odw := idw;
END_FUNCTION
"#,
    },
    Case {
        number: 14444,
        code: "68 1d 68 2c 41 61 00 00 68 2c 38 03 ff fe 79 60 fb c7 00 0c fb c3 00 02 fb c7 00 08 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 06 01 04 01 08 01 06 02 04 02 07 02 07 03 00",
        declarations: r#"
VAR_INPUT
  idw : DWORD ;	
  iw : WORD ;	
  rvv : REAL ;	
END_VAR
VAR_OUTPUT
  odw : DWORD ;	
  ow : WORD ;	
  dvx : DINT ;	
END_VAR
VAR_IN_OUT
  dva : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14444 : VOID
VAR_INPUT
  idw : DWORD;
  iw : WORD;
  rvv : REAL;
END_VAR
VAR_OUTPUT
  odw : DWORD;
  ow : WORD;
  dvx : DINT;
END_VAR
VAR_IN_OUT
  dva : DINT;
END_VAR
BEGIN
  dvx := ROUND(-100000.0);
  odw := idw;
END_FUNCTION
"#,
    },
    // The source writes `dvx := ROUND(100.0);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14446,
        code: "68 1d 68 2c 41 61 00 00 68 2c 38 03 00 00 00 64 fb c7 00 0c fb c3 00 02 fb c7 00 08 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 06 01 04 01 08 01 06 02 04 02 07 02 07 03 00",
        declarations: r#"
VAR_INPUT
  idw : DWORD ;	
  iw : WORD ;	
  rvv : REAL ;	
END_VAR
VAR_OUTPUT
  odw : DWORD ;	
  ow : WORD ;	
  dvx : DINT ;	
END_VAR
VAR_IN_OUT
  dva : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14446 : VOID
VAR_INPUT
  idw : DWORD;
  iw : WORD;
  rvv : REAL;
END_VAR
VAR_OUTPUT
  odw : DWORD;
  ow : WORD;
  dvx : DINT;
END_VAR
VAR_IN_OUT
  dva : DINT;
END_VAR
BEGIN
  dvx := INT_TO_DINT(100);
  odw := idw;
END_FUNCTION
"#,
    },
    // The source writes `dvx := ROUND(100.0);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14447,
        code: "68 1d 68 2c 68 1d 41 61 00 00 00 61 00 00 68 2c 38 03 00 00 00 64 fb c7 00 0c fb c3 00 02 fb c7 00 08 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 06 01 04 01 08 01 06 02 04 02 07 02 07 03 00",
        declarations: r#"
VAR_INPUT
  idw : DWORD ;	
  iw : WORD ;	
  rvv : REAL ;	
END_VAR
VAR_OUTPUT
  odw : DWORD ;	
  ow : WORD ;	
  dvx : DINT ;	
END_VAR
VAR_IN_OUT
  dva : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14447 : VOID
VAR_INPUT
  idw : DWORD;
  iw : WORD;
  rvv : REAL;
END_VAR
VAR_OUTPUT
  odw : DWORD;
  ow : WORD;
  dvx : DINT;
END_VAR
VAR_IN_OUT
  dva : DINT;
END_VAR
BEGIN
  dvx := INT_TO_DINT(100);
  odw := idw;
END_FUNCTION
"#,
    },
];
