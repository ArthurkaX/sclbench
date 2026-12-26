//! A GOTO loop whose label starts a statement list and whose IF ends in a
//! GOTO back to it, the THEN holding a CASE (with or without ELSE) or an
//! assignment: the arms of the CASE jump to the end label that holds the
//! GOTO's own `JU`, and the header's `JCN` goes right past it, which a
//! WHILE TRUE's threaded jumps do not (oracle lift808 FC25432, probes
//! lgoto1204: lifted text equal to the source in source_gate, the
//! compiler renames the label to A000).

use crate::tests::Case;

pub(in crate::tests) const GOTO_LOOP_SHARED_END: &[Case] = &[
    Case {
        number: 33001,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 08 30 03 00 01 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c6 00 08 fb c2 00 08 30 03 00 05 21 40 ff b8 00 37 fb c2 00 02 30 03 00 01 70 02 21 80 7e 66 00 02 ff f8 00 04 70 0b 00 12 fb c2 00 06 30 03 00 03 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c6 00 06 70 0b 00 19 30 03 00 02 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 10 fb c2 00 06 30 03 00 03 59 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c6 00 06 70 0b ff b8 fb c2 00 06 fb c2 00 08 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c6 00 06 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 05 01 01 01 05 03 05 03 00",
        declarations: r#"
VAR_INPUT
  mode : INT ;	
  flag : BOOL ;	
END_VAR
VAR_IN_OUT
  acc : INT ;	
  cnt : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC33001 : VOID
VAR_INPUT
  mode : INT;
  flag : BOOL;
END_VAR
VAR_IN_OUT
  acc : INT;
  cnt : INT;
END_VAR
LABEL
  label_0008;
END_LABEL
BEGIN
  label_0008:
  cnt := cnt + 1;
  IF cnt < 5 THEN
    CASE mode OF
      1: acc := acc + 3;
      2: acc := acc - 3;
    END_CASE;
    GOTO label_0008;
  END_IF;
  acc := acc + cnt;
END_FUNCTION
"#,
    },
    Case {
        number: 33003,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 08 30 03 00 01 79 00 fb c6 00 08 fb c2 00 08 30 03 00 05 21 40 ff b8 00 29 fb c2 00 02 30 03 00 01 70 02 21 80 7e 66 00 02 ff f8 00 04 70 0b 00 0b fb c2 00 06 30 03 00 03 79 00 fb c6 00 06 70 0b 00 12 30 03 00 02 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 09 fb c2 00 06 30 03 00 03 59 00 fb c6 00 06 70 0b ff cd fb c2 00 06 fb c2 00 08 79 00 fb c6 00 06 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 05 01 01 01 05 03 05 03 00",
        declarations: r#"
VAR_INPUT
  mode : INT ;	
  flag : BOOL ;	
END_VAR
VAR_IN_OUT
  acc : INT ;	
  cnt : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC33003 : VOID
VAR_INPUT
  mode : INT;
  flag : BOOL;
END_VAR
VAR_IN_OUT
  acc : INT;
  cnt : INT;
END_VAR
LABEL
  label_0008;
END_LABEL
BEGIN
  label_0008:
  cnt := cnt + 1;
  IF cnt < 5 THEN
    CASE mode OF
      1: acc := acc + 3;
      2: acc := acc - 3;
    END_CASE;
    GOTO label_0008;
  END_IF;
  acc := acc + cnt;
END_FUNCTION
"#,
    },
    Case {
        number: 33005,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 08 30 03 00 01 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c6 00 08 fb c2 00 08 30 03 00 05 21 40 41 62 00 00 00 62 00 00 ff b8 00 40 fb c2 00 02 7e 66 00 02 30 03 00 01 7e 62 00 02 21 80 41 62 00 00 00 62 00 00 ff f8 00 04 70 0b 00 12 fb c2 00 06 30 03 00 03 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c6 00 06 70 0b 00 1d 30 03 00 02 7e 62 00 02 21 80 41 62 00 00 00 62 00 00 ff f8 00 04 70 0b 00 10 fb c2 00 06 30 03 00 03 59 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c6 00 06 70 0b ff ab fb c2 00 06 fb c2 00 08 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c6 00 06 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 05 01 01 01 05 03 05 03 00",
        declarations: r#"
VAR_INPUT
  mode : INT ;	
  flag : BOOL ;	
END_VAR
VAR_IN_OUT
  acc : INT ;	
  cnt : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC33005 : VOID
VAR_INPUT
  mode : INT;
  flag : BOOL;
END_VAR
VAR_IN_OUT
  acc : INT;
  cnt : INT;
END_VAR
LABEL
  label_000a;
END_LABEL
BEGIN
  label_000a:
  cnt := cnt + 1;
  IF cnt < 5 THEN
    CASE mode OF
      1: acc := acc + 3;
      2: acc := acc - 3;
    END_CASE;
    GOTO label_000a;
  END_IF;
  acc := acc + cnt;
END_FUNCTION
"#,
    },
    Case {
        number: 33007,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 08 30 03 00 01 79 00 fb c6 00 08 fb c2 00 08 30 03 00 05 21 40 41 62 00 00 00 62 00 00 ff b8 00 32 fb c2 00 02 7e 66 00 02 30 03 00 01 7e 62 00 02 21 80 41 62 00 00 00 62 00 00 ff f8 00 04 70 0b 00 0b fb c2 00 06 30 03 00 03 79 00 fb c6 00 06 70 0b 00 16 30 03 00 02 7e 62 00 02 21 80 41 62 00 00 00 62 00 00 ff f8 00 04 70 0b 00 09 fb c2 00 06 30 03 00 03 59 00 fb c6 00 06 70 0b ff c0 fb c2 00 06 fb c2 00 08 79 00 fb c6 00 06 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 05 01 01 01 05 03 05 03 00",
        declarations: r#"
VAR_INPUT
  mode : INT ;	
  flag : BOOL ;	
END_VAR
VAR_IN_OUT
  acc : INT ;	
  cnt : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC33007 : VOID
VAR_INPUT
  mode : INT;
  flag : BOOL;
END_VAR
VAR_IN_OUT
  acc : INT;
  cnt : INT;
END_VAR
LABEL
  label_000a;
END_LABEL
BEGIN
  label_000a:
  cnt := cnt + 1;
  IF cnt < 5 THEN
    CASE mode OF
      1: acc := acc + 3;
      2: acc := acc - 3;
    END_CASE;
    GOTO label_000a;
  END_IF;
  acc := acc + cnt;
END_FUNCTION
"#,
    },
    Case {
        number: 33011,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 08 30 03 00 01 79 00 fb c6 00 08 fb c2 00 08 30 03 00 05 21 40 ff b8 00 2f fb c2 00 02 30 03 00 01 70 02 21 80 7e 66 00 02 ff f8 00 04 70 0b 00 0b fb c2 00 06 30 03 00 03 79 00 fb c6 00 06 70 0b 00 18 30 03 00 02 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 0b fb c2 00 06 30 03 00 03 59 00 fb c6 00 06 70 0b 00 06 30 03 00 00 fb c6 00 06 70 0b ff c7 fb c2 00 06 fb c2 00 08 79 00 fb c6 00 06 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 05 01 01 01 05 03 05 03 00",
        declarations: r#"
VAR_INPUT
  mode : INT ;	
  flag : BOOL ;	
END_VAR
VAR_IN_OUT
  acc : INT ;	
  cnt : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC33011 : VOID
VAR_INPUT
  mode : INT;
  flag : BOOL;
END_VAR
VAR_IN_OUT
  acc : INT;
  cnt : INT;
END_VAR
LABEL
  label_0008;
END_LABEL
BEGIN
  label_0008:
  cnt := cnt + 1;
  IF cnt < 5 THEN
    CASE mode OF
      1: acc := acc + 3;
      2: acc := acc - 3;
    ELSE
      acc := 0;
    END_CASE;
    GOTO label_0008;
  END_IF;
  acc := acc + cnt;
END_FUNCTION
"#,
    },
    Case {
        number: 33035,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 08 30 03 00 01 79 00 fb c6 00 08 fb c2 00 08 30 03 00 05 21 40 ff b8 00 2b fb c2 00 02 30 03 00 01 70 02 21 80 7e 66 00 02 ff f8 00 04 70 0b 00 0b fb c2 00 06 30 03 00 03 79 00 fb c6 00 06 70 0b 00 12 30 03 00 02 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 09 fb c2 00 06 30 03 00 03 59 00 fb c6 00 06 70 0b ff cd 70 0b 00 06 30 03 00 00 fb c6 00 06 fb c2 00 06 fb c2 00 08 79 00 fb c6 00 06 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 05 01 01 01 05 03 05 03 00",
        declarations: r#"
VAR_INPUT
  mode : INT ;	
  flag : BOOL ;	
END_VAR
VAR_IN_OUT
  acc : INT ;	
  cnt : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC33035 : VOID
VAR_INPUT
  mode : INT;
  flag : BOOL;
END_VAR
VAR_IN_OUT
  acc : INT;
  cnt : INT;
END_VAR
LABEL
  label_0008;
END_LABEL
BEGIN
  label_0008:
  cnt := cnt + 1;
  IF cnt < 5 THEN
    CASE mode OF
      1: acc := acc + 3;
      2: acc := acc - 3;
    END_CASE;
    GOTO label_0008;
  ELSE
    acc := 0;
  END_IF;
  acc := acc + cnt;
END_FUNCTION
"#,
    },
    Case {
        number: 33043,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 08 30 03 00 01 79 00 fb c6 00 08 fb c2 00 08 30 03 00 05 21 40 ff b8 00 31 fb c2 00 02 30 03 00 01 70 02 21 80 7e 66 00 02 ff f8 00 04 70 0b 00 0b fb c2 00 06 30 03 00 03 79 00 fb c6 00 06 70 0b 00 18 30 03 00 02 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 0b fb c2 00 06 30 03 00 03 59 00 fb c6 00 06 70 0b 00 06 30 03 00 00 fb c6 00 06 70 0b ff c7 70 0b 00 06 30 03 00 00 fb c6 00 06 fb c2 00 06 fb c2 00 08 79 00 fb c6 00 06 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 05 01 01 01 05 03 05 03 00",
        declarations: r#"
VAR_INPUT
  mode : INT ;	
  flag : BOOL ;	
END_VAR
VAR_IN_OUT
  acc : INT ;	
  cnt : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC33043 : VOID
VAR_INPUT
  mode : INT;
  flag : BOOL;
END_VAR
VAR_IN_OUT
  acc : INT;
  cnt : INT;
END_VAR
LABEL
  label_0008;
END_LABEL
BEGIN
  label_0008:
  cnt := cnt + 1;
  IF cnt < 5 THEN
    CASE mode OF
      1: acc := acc + 3;
      2: acc := acc - 3;
    ELSE
      acc := 0;
    END_CASE;
    GOTO label_0008;
  ELSE
    acc := 0;
  END_IF;
  acc := acc + cnt;
END_FUNCTION
"#,
    },
    Case {
        number: 33051,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 08 30 03 00 01 79 00 fb c6 00 08 fb c2 00 08 30 03 00 05 21 40 ff b8 00 0d fb c2 00 06 30 03 00 03 79 00 fb c6 00 06 70 0b ff eb 70 0b 00 06 30 03 00 00 fb c6 00 06 fb c2 00 06 fb c2 00 08 79 00 fb c6 00 06 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 05 01 01 01 05 03 05 03 00",
        declarations: r#"
VAR_INPUT
  mode : INT ;	
  flag : BOOL ;	
END_VAR
VAR_IN_OUT
  acc : INT ;	
  cnt : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC33051 : VOID
VAR_INPUT
  mode : INT;
  flag : BOOL;
END_VAR
VAR_IN_OUT
  acc : INT;
  cnt : INT;
END_VAR
LABEL
  label_0008;
END_LABEL
BEGIN
  label_0008:
  cnt := cnt + 1;
  IF cnt < 5 THEN
    acc := acc + 3;
    GOTO label_0008;
  ELSE
    acc := 0;
  END_IF;
  acc := acc + cnt;
END_FUNCTION
"#,
    },
    Case {
        number: 33075,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 08 30 03 00 01 79 00 fb c6 00 08 fb c2 00 02 30 03 00 01 70 02 21 80 7e 66 00 02 ff f8 00 04 70 0b 00 0b fb c2 00 06 30 03 00 03 79 00 fb c6 00 06 70 0b 00 12 30 03 00 02 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 09 fb c2 00 06 30 03 00 03 59 00 fb c6 00 06 fb c2 00 08 30 03 00 05 21 40 ff b8 00 04 70 0b ff cd fb c2 00 06 fb c2 00 08 79 00 fb c6 00 06 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 05 01 01 01 05 03 05 03 00",
        declarations: r#"
VAR_INPUT
  mode : INT ;	
  flag : BOOL ;	
END_VAR
VAR_IN_OUT
  acc : INT ;	
  cnt : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC33075 : VOID
VAR_INPUT
  mode : INT;
  flag : BOOL;
END_VAR
VAR_IN_OUT
  acc : INT;
  cnt : INT;
END_VAR
LABEL
  label_0008;
END_LABEL
BEGIN
  label_0008:
  cnt := cnt + 1;
  CASE mode OF
    1: acc := acc + 3;
    2: acc := acc - 3;
  END_CASE;
  IF cnt < 5 THEN
    GOTO label_0008;
  END_IF;
  acc := acc + cnt;
END_FUNCTION
"#,
    },
    Case {
        number: 33083,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 08 30 03 00 01 79 00 fb c6 00 08 fb c2 00 08 30 03 00 05 21 40 ff b8 00 35 fb c2 00 02 30 03 00 01 70 02 21 80 7e 66 00 02 ff f8 00 04 70 0b 00 0b fb c2 00 06 30 03 00 03 79 00 fb c6 00 06 70 0b 00 12 30 03 00 02 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 09 fb c2 00 06 30 03 00 03 59 00 fb c6 00 06 68 1c fb 80 00 04 ff b8 00 04 70 0b ff c8 fb c2 00 06 30 03 00 01 79 00 fb c6 00 06 fb c2 00 06 fb c2 00 08 79 00 fb c6 00 06 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 05 01 01 01 05 03 05 03 00",
        declarations: r#"
VAR_INPUT
  mode : INT ;	
  flag : BOOL ;	
END_VAR
VAR_IN_OUT
  acc : INT ;	
  cnt : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC33083 : VOID
VAR_INPUT
  mode : INT;
  flag : BOOL;
END_VAR
VAR_IN_OUT
  acc : INT;
  cnt : INT;
END_VAR
LABEL
  label_0008;
END_LABEL
BEGIN
  label_0008:
  cnt := cnt + 1;
  IF cnt < 5 THEN
    CASE mode OF
      1: acc := acc + 3;
      2: acc := acc - 3;
    END_CASE;
    IF flag THEN
      GOTO label_0008;
    END_IF;
    acc := acc + 1;
  END_IF;
  acc := acc + cnt;
END_FUNCTION
"#,
    },
];
