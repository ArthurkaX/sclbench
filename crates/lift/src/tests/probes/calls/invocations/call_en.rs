//! A call's EN, `A en; SAVE; CLR; A en; JCN m; <call>; m:`, and ENO read after
//! it, `A BR` (megaupl2 FC99, FC282, compiled with the options of mega11:
//! Scl_SetOKFlag off). The jump is no IF of the source: the call carries
//! `EN :=`. The callees are the upload's stubs with the names of their
//! sources.

use crate::tests::Case;

pub(in crate::tests) const CALL_EN_CALLERS: &[Case] = &[
    Case {
        number: 99,
        code: "68 1d 68 2c 41 61 00 04 fb 80 00 02 68 2c 68 1c fb 80 00 02 ff b8 00 2d fb c3 00 04 7e 67 00 0a 38 01 00 00 00 00 7e 67 00 0e 38 01 41 20 00 00 7e 67 00 12 70 02 7e 67 00 16 38 01 42 c8 00 00 7e 67 00 1a 68 1d 41 62 00 04 fb 70 01 ae 70 0b 00 10 87 00 00 50 87 00 00 70 87 00 00 90 87 00 00 b0 87 00 00 d0 87 00 00 22 87 00 00 30 7e 63 00 06 7e 67 00 00 68 1c ff e0 ff b8 00 08 30 03 00 01 fb c6 00 06 70 0b 00 06 30 03 00 00 fb c6 00 06 68 1c 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 01 01 08 01 05 06 08 05 00",
        declarations: r#"
VAR_INPUT
  enable : BOOL ;
  value : REAL ;
END_VAR
VAR_TEMP
  res : REAL ;
END_VAR
"#,
        source: r#"FUNCTION FC99 : INT
VAR_INPUT
  enable : BOOL;
  value : REAL;
END_VAR
VAR_TEMP
  res : REAL;
END_VAR
BEGIN
  res := FC430(EN := enable, x := value, inlo := 0.0, inhi := 10.0, outlo := 0.0, outhi := 100.0, clamp := TRUE);
  IF ENO THEN
    FC99 := 1;
  ELSE
    FC99 := 0;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 282,
        code: "68 1d 68 2c 41 61 00 06 3d d3 70 0b 00 08 87 00 00 00 87 00 00 10 87 00 00 20 ff e0 68 2c ff b8 00 0b 3d d3 70 0b 00 08 87 00 00 00 87 00 00 10 87 00 00 20 7e 62 00 02 fb c6 00 04 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 01 01 05 02 05 05 05 05 05 05 00",
        declarations: r#"
VAR_INPUT
  go : BOOL ;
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
        source: r#"FUNCTION FC282 : VOID
VAR_INPUT
  go : BOOL;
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
  FC211(inI := x, outI := y, ioI := z);
  FC211(EN := ENO, inI := x, outI := y, ioI := z);
  oI := y;
END_FUNCTION
"#,
    },
];

pub(in crate::tests) const CALL_EN_CALLEES: &[Case] = &[
    Case {
        number: 430,
        code: "65 00",
        ssb: "01 00 00 12 00 00 00 08 01 08 01 08 01 08 01 08 01 01 01 08 06 08 05 08 05 00",
        declarations: r#"
VAR_INPUT
  x : REAL ;
  inlo : REAL ;
  inhi : REAL ;
  outlo : REAL ;
  outhi : REAL ;
  clamp : BOOL ;
END_VAR
"#,
        source: "",
    },
    Case {
        number: 211,
        code: "65 00",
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
        source: "",
    },
];
