//! A call's constant EN (oracle en1128a, opt=y debug=n, Scl_SetOKFlag off in
//! FC 30401 and 30402, on in FC 30409 and 30410). `EN := TRUE` has no jump,
//! only the SAVE of RLO = 1 before the call: `SET; SAVE` with the flag, the
//! prologue's RLO bare without. `EN := FALSE` is `CLR; SAVE; JU m; <call>;
//! m:`. Neither SAVE is a copy of the OK flag, which reads it first.

use crate::tests::Case;

pub(in crate::tests) const CALL_EN_CONSTANT_CALLERS: &[Case] = &[
    Case {
        number: 30401,
        code: "68 1d 68 2c 41 61 00 06 fb c2 00 04 7e 66 00 00 fb c2 00 04 30 03 00 01 79 00 7e 66 00 04 68 2c fb 70 76 c0 70 0b 00 08 87 00 00 00 87 00 00 10 87 00 00 20 7e 62 00 02 7e 62 00 04 79 00 fb c6 00 06 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 05 01 05 02 05 05 05 05 05 05 00",
        declarations: r#"
VAR_INPUT
  go : BOOL ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  oI : INT ;	
END_VAR
VAR_TEMP
  x : INT ;	
  y : INT ;	
  z : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC30401 : VOID
VAR_INPUT
  go : BOOL;
  k : INT;
END_VAR
VAR_OUTPUT
  oI : INT;
END_VAR
VAR_TEMP
  x : INT;
  y : INT;
  z : INT;
END_VAR
BEGIN
  x := k;
  z := k + 1;
  FC30400(EN := TRUE, inI := x, outI := y, ioI := z);
  oI := y + z;
END_FUNCTION
"#,
    },
    Case {
        number: 30402,
        code: "68 1d 68 2c 41 61 00 06 fb c2 00 04 7e 66 00 00 fb c2 00 04 30 03 00 01 79 00 7e 66 00 04 68 1c 68 2c 70 0b 00 0c fb 70 76 c0 70 0b 00 08 87 00 00 00 87 00 00 10 87 00 00 20 7e 62 00 02 7e 62 00 04 79 00 fb c6 00 06 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 05 01 05 02 05 05 05 05 05 05 00",
        declarations: r#"
VAR_INPUT
  go : BOOL ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  oI : INT ;	
END_VAR
VAR_TEMP
  x : INT ;	
  y : INT ;	
  z : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC30402 : VOID
VAR_INPUT
  go : BOOL;
  k : INT;
END_VAR
VAR_OUTPUT
  oI : INT;
END_VAR
VAR_TEMP
  x : INT;
  y : INT;
  z : INT;
END_VAR
BEGIN
  x := k;
  z := k + 1;
  FC30400(EN := FALSE, inI := x, outI := y, ioI := z);
  oI := y + z;
END_FUNCTION
"#,
    },
    Case {
        number: 30409,
        code: "68 1d 68 2c 41 61 00 06 fb c2 00 04 7e 66 00 00 fb c2 00 04 30 03 00 01 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 06 7e 66 00 04 68 1d 68 2c fb 70 76 c0 70 0b 00 08 87 00 00 00 87 00 00 10 87 00 00 20 7e 62 00 02 7e 62 00 04 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 06 fb c6 00 06 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 05 01 05 02 05 05 05 05 05 05 00",
        declarations: r#"
VAR_INPUT
  go : BOOL ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  oI : INT ;	
END_VAR
VAR_TEMP
  x : INT ;	
  y : INT ;	
  z : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC30409 : VOID
VAR_INPUT
  go : BOOL;
  k : INT;
END_VAR
VAR_OUTPUT
  oI : INT;
END_VAR
VAR_TEMP
  x : INT;
  y : INT;
  z : INT;
END_VAR
BEGIN
  x := k;
  z := k + 1;
  FC30400(EN := TRUE, inI := x, outI := y, ioI := z);
  oI := y + z;
END_FUNCTION
"#,
    },
    Case {
        number: 30410,
        code: "68 1d 68 2c 41 61 00 06 fb c2 00 04 7e 66 00 00 fb c2 00 04 30 03 00 01 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 06 7e 66 00 04 68 1c 68 2c 70 0b 00 0c fb 70 76 c0 70 0b 00 08 87 00 00 00 87 00 00 10 87 00 00 20 7e 62 00 02 7e 62 00 04 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 06 fb c6 00 06 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 05 01 05 02 05 05 05 05 05 05 00",
        declarations: r#"
VAR_INPUT
  go : BOOL ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  oI : INT ;	
END_VAR
VAR_TEMP
  x : INT ;	
  y : INT ;	
  z : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC30410 : VOID
VAR_INPUT
  go : BOOL;
  k : INT;
END_VAR
VAR_OUTPUT
  oI : INT;
END_VAR
VAR_TEMP
  x : INT;
  y : INT;
  z : INT;
END_VAR
BEGIN
  x := k;
  z := k + 1;
  FC30400(EN := FALSE, inI := x, outI := y, ioI := z);
  oI := y + z;
END_FUNCTION
"#,
    },
];

/// FC 30400 (IN inI, OUT outI, IN_OUT ioI: INT), the callee of every row.
pub(in crate::tests) const CALL_EN_CONSTANT_CALLEES: &[Case] = &[Case {
    number: 30400,
    code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 fb c2 00 06 79 00 fb c6 00 04 fb c2 00 02 fb c6 00 06 68 2c 65 00",
    ssb: "01 00 00 06 00 00 00 05 01 05 02 05 03 00",
    declarations: r#"
VAR_INPUT
  inI : INT ;	
END_VAR
VAR_OUTPUT
  outI : INT ;	
END_VAR
VAR_IN_OUT
  ioI : INT ;	
END_VAR
"#,
    source: r#"FUNCTION FC30400 : VOID
VAR_INPUT
  inI : INT;
END_VAR
VAR_OUTPUT
  outI : INT;
END_VAR
VAR_IN_OUT
  ioI : INT;
END_VAR
BEGIN
  outI := inI + ioI;
  ioI := inI;
END_FUNCTION
"#,
}];
