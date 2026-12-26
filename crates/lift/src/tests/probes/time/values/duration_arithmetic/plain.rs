//! Plain DINT sums and differences beside ROUND constants the compiler
//! folded, not conversions (lift739 FC16647, FC16648).

use crate::tests::Case;

pub(in crate::tests) const DURATION_ARITH_PLAIN: &[Case] = &[
    Case {
        number: 16647,
        code: "68 1d 68 2c 41 61 00 00 68 2c fb c3 00 02 38 03 00 01 11 70 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c7 00 04 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 07 01 07 06 00",
        declarations: r#"
VAR_INPUT
  a : DINT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC16647 : DINT
VAR_INPUT
  a : DINT;
END_VAR
BEGIN
  FC16647 := a + ROUND(70000.0);
END_FUNCTION
"#,
    },
    Case {
        number: 16648,
        code: "68 1d 68 2c 41 61 00 00 68 2c fb c3 00 02 38 03 00 01 11 70 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c7 00 04 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 07 01 07 06 00",
        declarations: r#"
VAR_INPUT
  a : DINT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC16648 : DINT
VAR_INPUT
  a : DINT;
END_VAR
BEGIN
  FC16648 := a - ROUND(70000.0);
END_FUNCTION
"#,
    },
];
