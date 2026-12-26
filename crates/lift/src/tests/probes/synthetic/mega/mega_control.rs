//! Control flow of blocks of the mega test project (a synthetic S7-SCL project
//! compiled by STEP 7, downloaded to PLCSIM and uploaded) that the lifter
//! refused and now lifts; the upload keeps no names, so each source is the
//! lifted text.
//!
//! FC164: `Retry: n := n + 1; IF c THEN GOTO Retry; END_IF` is `JCN A7d1; JU
//! head; A7d1:` with no dead `JU` behind, the label read from the jumps.
//! FC210: a `RETURN` as the last statement is `SAVE; BEU` followed by the
//! epilogue `SAVE; BE`; its `IF c THEN RETURN; END_IF; GOTO Finish` leaves a
//! dead `JU` to the next block. FC208: `CASE s OF 1: GOTO Lb1; 2: GOTO Lb2;
//! ELSE GOTO Fin; END_CASE` followed by the labelled code: the arm's `JU` and
//! the dead `JU end` lead to a CASE end no live jump reaches. FC431: with
//! `Scl_CreateDebugInfo` the THEN's `JU end` of an IF with ELSE followed by
//! EXIT stays at the EXIT's `JU`.

use crate::tests::Case;

pub(in crate::tests) const MEGA_CONTROL: &[Case] = &[
    Case {
        number: 164,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 7e 62 00 00 30 03 00 01 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 02 7e 66 00 00 20 3d 7e 46 02 08 30 03 00 03 21 40 7e 42 02 bc 30 03 00 00 41 62 00 02 21 80 00 62 00 02 ff b8 00 04 70 0b ff e1 7e 62 00 00 fb c6 00 02 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 06 05 05 00",
        declarations: "",
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC164 : INT
VAR_TEMP
  TEMP0 : INT;
END_VAR
LABEL
  label_0010;
END_LABEL
BEGIN
  TEMP0 := 0;
  label_0010:
  TEMP0 := TEMP0 + 1;
  DB61.STAT3[10] := TEMP0;
  IF TEMP0 < 3 AND DB61.STAT5 = 0 THEN
    GOTO label_0010;
  END_IF;
  FC164 := TEMP0;
END_FUNCTION
"#,
    },
    Case {
        number: 208,
        code: "68 1d 68 2c 41 61 00 02 fb 80 00 04 ff b8 00 06 30 03 00 01 fb c6 00 0c 68 1c fb 80 00 04 ff b8 00 08 30 03 00 01 fb c6 00 0c 70 0b 00 06 30 03 00 02 fb c6 00 0c 68 1c fb 80 00 04 ff b8 00 08 30 03 00 01 fb c6 00 0c 70 0b 00 43 68 1c fb 80 00 06 ff b8 00 08 30 03 00 02 fb c6 00 0c 70 0b 00 38 68 1c fb 80 00 08 ff b8 00 08 30 03 00 03 fb c6 00 0c 70 0b 00 2d 68 1c fb 80 00 04 fb 80 00 06 ff b8 00 08 30 03 00 04 fb c6 00 0c 70 0b 00 20 68 1c fb 80 00 06 fb 80 00 08 ff b8 00 08 30 03 00 05 fb c6 00 0c 70 0b 00 13 68 1c fb 80 00 04 fb 80 00 08 ff b8 00 08 30 03 00 06 fb c6 00 0c 70 0b 00 06 30 03 00 07 fb c6 00 0c 68 1c fb 80 00 04 ff b8 00 23 fb 80 00 06 ff b8 00 1f fb 80 00 08 ff b8 00 1b fb c2 00 0a 30 03 00 01 21 20 ff b8 00 14 fb c2 00 0a 30 03 00 02 21 20 ff b8 00 0d fb c2 00 0a 30 03 00 03 21 20 ff b8 00 06 fb c2 00 0a fb c6 00 0c 68 1c fb 80 00 04 ff b8 00 04 70 0b 00 06 30 03 00 00 fb c6 00 0c fb c2 00 02 30 03 00 00 70 02 21 80 7e 66 00 04 ff f8 00 04 70 0b 00 08 30 03 00 64 fb c6 00 0c 70 0b 00 be 30 03 00 01 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 65 fb c6 00 0c 70 0b 00 af 30 03 00 02 7e 62 00 04 21 80 ff f8 00 10 30 03 00 04 70 02 21 80 ff f8 00 0a 30 03 00 06 70 02 21 80 ff f8 00 04 70 0b 00 08 30 03 00 66 fb c6 00 0c 70 0b 00 94 30 03 00 08 7e 62 00 04 21 c0 30 03 00 09 70 02 41 62 00 02 21 a0 00 62 00 02 ff f8 00 04 70 0b 00 08 30 03 00 67 fb c6 00 0c 70 0b 00 7d 30 03 00 15 7e 62 00 04 21 80 ff f8 00 18 30 03 00 19 70 02 21 80 ff f8 00 12 30 03 00 1f 70 02 21 c0 30 03 00 21 70 02 41 62 00 02 21 a0 00 62 00 02 ff f8 00 04 70 0b 00 08 30 03 00 68 fb c6 00 0c 70 0b 00 5a 30 03 00 0a 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 69 fb c6 00 0c 70 0b 00 4b 30 03 ff ff 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 6a fb c6 00 0c 70 0b 00 3c 30 03 ff f7 7e 62 00 04 21 c0 30 03 ff fb 70 02 41 62 00 02 21 a0 00 62 00 02 ff f8 00 04 70 0b 00 08 30 03 00 6b fb c6 00 0c 70 0b 00 25 30 03 00 32 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 0d 30 03 00 01 fb c6 00 0c fb c2 00 0c 79 00 fb c6 00 0c 70 0b 00 11 30 03 00 33 7e 62 00 04 21 80 ff f8 00 0a 70 0b 00 04 70 0b 00 06 30 03 00 c7 fb c6 00 0c fb c2 00 02 30 03 00 01 79 00 30 03 00 01 70 02 21 80 7e 66 00 04 ff f8 00 04 70 0b 00 08 30 03 00 01 fb c6 00 0c 70 0b 00 0f 30 03 00 02 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 06 30 03 00 02 fb c6 00 0c fb c2 00 02 30 03 00 01 70 02 21 80 7e 66 00 04 ff f8 00 04 70 0b 00 29 fb c2 00 0a 30 03 00 01 70 02 21 80 7e 66 00 06 ff f8 00 04 70 0b 00 08 30 03 00 0b fb c6 00 0c 70 0b 00 15 30 03 00 02 7e 62 00 06 21 80 ff f8 00 04 70 0b 00 08 30 03 00 0c fb c6 00 0c 70 0b 00 06 30 03 00 0d fb c6 00 0c 70 0b 00 0f 30 03 00 02 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 06 30 03 00 02 fb c6 00 0c fb c2 00 0a 30 03 00 01 70 02 21 80 7e 66 00 04 ff f8 00 04 70 0b 00 08 30 03 00 01 fb c6 00 0c 70 0b 01 3b 30 03 00 02 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 02 fb c6 00 0c 70 0b 01 2c 30 03 00 03 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 03 fb c6 00 0c 70 0b 01 1d 30 03 00 04 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 04 fb c6 00 0c 70 0b 01 0e 30 03 00 05 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 05 fb c6 00 0c 70 0b 00 ff 30 03 00 06 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 06 fb c6 00 0c 70 0b 00 f0 30 03 00 07 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 07 fb c6 00 0c 70 0b 00 e1 30 03 00 08 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 08 fb c6 00 0c 70 0b 00 d2 30 03 00 09 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 09 fb c6 00 0c 70 0b 00 c3 30 03 00 0a 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 0a fb c6 00 0c 70 0b 00 b4 30 03 00 0b 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 0b fb c6 00 0c 70 0b 00 a5 30 03 00 0c 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 0c fb c6 00 0c 70 0b 00 96 30 03 00 0d 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 0d fb c6 00 0c 70 0b 00 87 30 03 00 0e 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 0e fb c6 00 0c 70 0b 00 78 30 03 00 0f 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 0f fb c6 00 0c 70 0b 00 69 30 03 00 10 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 10 fb c6 00 0c 70 0b 00 5a 30 03 00 11 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 11 fb c6 00 0c 70 0b 00 4b 30 03 00 12 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 12 fb c6 00 0c 70 0b 00 3c 30 03 00 13 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 13 fb c6 00 0c 70 0b 00 2d 30 03 00 14 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 14 fb c6 00 0c 70 0b 00 1e 30 03 00 15 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 15 fb c6 00 0c 70 0b 00 0f 30 03 00 16 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 06 30 03 00 16 fb c6 00 0c 30 03 00 01 7e 66 00 00 7e 62 00 00 30 03 00 05 21 c0 ff b8 00 30 7e 62 00 00 30 03 00 01 70 02 21 80 7e 66 00 04 ff f8 00 1d 70 0b 00 06 70 0b 00 19 70 0b 00 16 30 03 00 04 7e 62 00 04 21 80 ff f8 00 19 70 0b 00 06 70 0b 00 15 70 0b 00 09 fb c2 00 0c 7e 62 00 00 79 00 fb c6 00 0c 68 1c 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff cd fb c2 00 02 30 03 00 01 70 02 21 80 7e 66 00 04 ff f8 00 18 70 0b 00 06 70 0b 00 14 70 0b 00 11 30 03 00 02 7e 62 00 04 21 80 ff f8 00 11 70 0b 00 13 70 0b 00 0d 70 0b 00 04 70 0b 00 0d 68 1c 30 03 00 01 fb c6 00 0c 70 0b 00 06 30 03 00 02 fb c6 00 0c 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 05 01 01 01 01 01 01 01 05 01 05 02 05 05 00",
        declarations: "",
        source: r#"FUNCTION FC208 : VOID
VAR_INPUT
  IN0 : INT;
  IN1 : BOOL;
  IN2 : BOOL;
  IN3 : BOOL;
  IN4 : INT;
END_VAR
VAR_OUTPUT
  OUT5 : INT;
END_VAR
VAR_TEMP
  TEMP6 : INT;
END_VAR
LABEL
  label_06d8;
  label_06e4;
  label_06ec;
END_LABEL
BEGIN
  IF IN1 THEN
    OUT5 := 1;
  END_IF;
  IF IN1 THEN
    OUT5 := 1;
  ELSE
    OUT5 := 2;
  END_IF;
  IF IN1 THEN
    OUT5 := 1;
  ELSIF IN2 THEN
    OUT5 := 2;
  ELSIF IN3 THEN
    OUT5 := 3;
  ELSIF IN1 AND IN2 THEN
    OUT5 := 4;
  ELSIF IN2 AND IN3 THEN
    OUT5 := 5;
  ELSIF IN1 AND IN3 THEN
    OUT5 := 6;
  ELSE
    OUT5 := 7;
  END_IF;
  IF IN1 THEN
    IF IN2 THEN
      IF IN3 THEN
        IF IN4 > 1 THEN
          IF IN4 > 2 THEN
            IF IN4 > 3 THEN
              OUT5 := IN4;
            END_IF;
          END_IF;
        END_IF;
      END_IF;
    END_IF;
  END_IF;
  IF IN1 THEN
    ;
  ELSE
    OUT5 := 0;
  END_IF;
  CASE IN0 OF
    0: OUT5 := 100;
    1: OUT5 := 101;
    2, 4, 6: OUT5 := 102;
    8..9: OUT5 := 103;
    21, 25, 31..33: OUT5 := 104;
    10: OUT5 := 105;
    -1: OUT5 := 106;
    -9..-5: OUT5 := 107;
    50:
      OUT5 := 1;
      OUT5 := 1 + OUT5;
    51: ;
  ELSE
    OUT5 := 199;
  END_CASE;
  CASE IN0 + 1 OF
    1: OUT5 := 1;
    2: OUT5 := 2;
  END_CASE;
  CASE IN0 OF
    1:
      CASE IN4 OF
        1: OUT5 := 11;
        2: OUT5 := 12;
      ELSE
        OUT5 := 13;
      END_CASE;
    2: OUT5 := 2;
  END_CASE;
  CASE IN4 OF
    1: OUT5 := 1;
    2: OUT5 := 2;
    3: OUT5 := 3;
    4: OUT5 := 4;
    5: OUT5 := 5;
    6: OUT5 := 6;
    7: OUT5 := 7;
    8: OUT5 := 8;
    9: OUT5 := 9;
    10: OUT5 := 10;
    11: OUT5 := 11;
    12: OUT5 := 12;
    13: OUT5 := 13;
    14: OUT5 := 14;
    15: OUT5 := 15;
    16: OUT5 := 16;
    17: OUT5 := 17;
    18: OUT5 := 18;
    19: OUT5 := 19;
    20: OUT5 := 20;
    21: OUT5 := 21;
    22: OUT5 := 22;
  END_CASE;
  FOR TEMP6 := 1 TO 5 DO
    CASE TEMP6 OF
      1: CONTINUE;
      4: EXIT;
    ELSE
      OUT5 := OUT5 + TEMP6;
    END_CASE;
  END_FOR;
  CASE IN0 OF
    1: GOTO label_06d8;
    2: GOTO label_06e4;
  ELSE
    GOTO label_06ec;
  END_CASE;
  label_06d8:
  OUT5 := 1;
  GOTO label_06ec;
  label_06e4:
  OUT5 := 2;
  label_06ec:
  ;
END_FUNCTION
"#,
    },
    Case {
        number: 210,
        code: "68 1d 68 2c 41 61 00 04 30 03 00 00 fb c6 00 06 fb c2 00 06 30 03 00 01 79 00 fb c6 00 06 fb c2 00 06 30 03 00 01 79 00 fb c6 00 06 fb c2 00 06 30 03 00 01 79 00 fb c6 00 06 fb c2 00 06 fb c2 00 04 21 40 ff b8 00 04 70 0b ff f2 68 1c fb 80 00 02 ff b8 00 04 70 0b 00 12 fb c2 00 06 30 03 00 64 21 20 ff b8 00 04 70 0b 00 09 fb c2 00 06 30 03 00 0a 79 00 fb c6 00 06 fb c2 00 06 30 03 00 64 79 00 fb c6 00 06 30 03 00 01 7e 66 00 00 7e 62 00 00 30 03 00 0a 21 c0 ff b8 00 1b 7e 62 00 00 30 03 00 05 21 80 ff b8 00 04 70 0b 00 12 fb c2 00 06 7e 62 00 00 79 00 fb c6 00 06 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff e2 fb c2 00 06 30 03 00 01 79 00 fb c6 00 06 fb c2 00 06 30 03 00 02 79 00 fb c6 00 06 fb c2 00 06 30 03 00 03 79 00 fb c6 00 06 fb c2 00 06 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 fb c2 00 06 79 00 7e 66 00 02 30 03 00 01 7e 66 00 00 7e 62 00 00 30 03 00 03 21 c0 ff b8 00 16 fb c2 00 06 30 03 03 e8 21 20 ff b8 00 06 00 61 00 04 68 2c 65 01 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff e7 68 1c fb 80 00 02 ff b8 00 08 00 61 00 04 68 2c 65 01 70 0b 00 02 fb c2 00 06 7e 62 00 02 79 00 fb c6 00 06 68 1c 00 61 00 04 68 2c 65 01 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 01 01 05 01 05 02 05 05 05 05 00",
        declarations: "",
        source: r#"FUNCTION FC210 : VOID
VAR_INPUT
  IN0 : BOOL;
  IN1 : INT;
END_VAR
VAR_OUTPUT
  OUT2 : INT;
END_VAR
VAR_TEMP
  TEMP3 : INT;
  TEMP4 : INT;
END_VAR
LABEL
  label_002c;
END_LABEL
BEGIN
  OUT2 := 0;
  OUT2 := OUT2 + 1;
  OUT2 := OUT2 + 1;
  label_002c:
  OUT2 := OUT2 + 1;
  IF OUT2 < IN1 THEN
    GOTO label_002c;
  END_IF;
  IF IN0 THEN
    ;
  ELSIF OUT2 > 100 THEN
    ;
  ELSE
    OUT2 := OUT2 + 10;
  END_IF;
  OUT2 := OUT2 + 100;
  FOR TEMP3 := 1 TO 10 DO
    IF TEMP3 = 5 THEN
      EXIT;
    END_IF;
    OUT2 := OUT2 + TEMP3;
  END_FOR;
  OUT2 := OUT2 + 1;
  OUT2 := OUT2 + 2;
  OUT2 := OUT2 + 3;
  TEMP4 := OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2 + OUT2;
  FOR TEMP3 := 1 TO 3 DO
    IF OUT2 > 1000 THEN
      RETURN;
    END_IF;
  END_FOR;
  IF IN0 THEN
    RETURN;
  ELSE
    ;
  END_IF;
  OUT2 := OUT2 + TEMP4;
  RETURN;
END_FUNCTION
"#,
    },
    Case {
        number: 431,
        code: "68 1d 68 2c 68 1d 41 61 00 0c fb c2 00 04 7e 66 00 0e 7e 62 00 0e 30 03 00 02 21 a0 41 62 00 0c 00 62 00 0c ff f8 00 08 30 03 00 02 7e 66 00 0e 70 0b 00 11 7e 62 00 0e 30 03 00 08 21 c0 41 62 00 0c 00 62 00 0c ff f8 00 06 30 03 00 08 7e 66 00 0e 7e 62 00 0e 7e 66 00 02 7e 62 00 02 30 03 00 01 59 00 7e 66 00 0e 7e 62 00 0e 68 1e 7e 67 00 0e 38 03 00 00 00 00 7e 63 00 0e 60 0d 7e 67 00 0e 7e 63 00 0e 38 03 00 00 00 20 60 0a 7e 67 00 0e fb cb 00 0a fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 7e 63 00 0e 60 0d fe 04 fb 03 00 00 7e 67 00 08 fb c3 00 02 fb cb 00 08 fe 04 70 02 fb 02 00 00 7e 66 00 0e 70 02 fb 68 00 0e fb 03 00 10 fe 04 70 02 fb 03 00 00 31 c0 41 62 00 0c 00 62 00 0c ff b8 00 14 fb cb 00 0a fe 04 fb 02 00 00 7e 66 00 0e fb 68 00 0e fb 03 00 10 fe 04 fb 03 00 00 7e 67 00 08 70 0b 01 f1 7e 62 00 02 30 03 00 01 59 00 7e 66 00 0e 7e 62 00 0e 68 1e 7e 67 00 0e 38 03 00 00 00 00 7e 63 00 0e 60 0d 7e 67 00 0e 7e 63 00 0e 38 03 00 00 00 20 60 0a 7e 67 00 0e fb c3 00 02 7e 67 00 12 fb cb 00 08 fe 04 fb 02 00 00 7e 66 00 16 fb 68 00 16 fb 03 00 10 7e 63 00 0e 60 0d fe 04 7e 63 00 12 fb 03 00 00 31 40 41 62 00 0c 00 62 00 0c ff b8 01 b7 7e 62 00 02 30 03 00 01 59 00 7e 66 00 0e 30 03 00 01 7e 66 00 00 7e 62 00 00 7e 62 00 0e 21 c0 41 62 00 0c 00 62 00 0c ff b8 01 a0 7e 62 00 00 68 1e 7e 67 00 10 38 03 00 00 00 00 7e 63 00 10 60 0d 7e 67 00 10 7e 63 00 10 38 03 00 00 00 20 60 0a 7e 67 00 10 fb c3 00 02 7e 67 00 14 fb cb 00 08 fe 04 fb 02 00 00 7e 66 00 18 fb 68 00 18 fb 03 00 10 7e 63 00 10 60 0d fe 04 7e 63 00 14 fb 03 00 00 31 40 41 62 00 0c 00 62 00 0c ff b8 01 64 7e 62 00 00 68 1e 7e 67 00 10 38 03 00 00 00 00 7e 63 00 10 60 0d 7e 67 00 10 7e 63 00 10 38 03 00 00 00 20 60 0a 7e 67 00 10 7e 62 00 00 30 03 00 01 59 00 7e 66 00 14 7e 62 00 14 68 1e 7e 67 00 14 38 03 00 00 00 00 7e 63 00 14 60 0d 7e 67 00 14 7e 63 00 14 38 03 00 00 00 20 60 0a 7e 67 00 14 fb cb 00 08 fe 04 fb 02 00 00 7e 66 00 18 fb 68 00 18 fb 03 00 10 7e 63 00 10 60 0d fe 04 fb 03 00 00 7e 67 00 10 fb cb 00 08 fe 04 fb 02 00 00 7e 66 00 18 fb 68 00 18 fb 03 00 10 7e 63 00 14 60 0d fe 04 7e 63 00 10 fb 03 00 00 60 0b 7e 67 00 04 7e 63 00 04 38 01 00 00 00 00 31 20 41 62 00 0c 00 62 00 0c ff b8 00 d4 7e 62 00 00 30 03 00 01 59 00 7e 66 00 10 7e 62 00 10 68 1e 7e 67 00 10 38 03 00 00 00 00 7e 63 00 10 60 0d 7e 67 00 10 7e 63 00 10 38 03 00 00 00 20 60 0a 7e 67 00 10 7e 62 00 00 68 1e 7e 67 00 14 38 03 00 00 00 00 7e 63 00 14 60 0d 7e 67 00 14 7e 63 00 14 38 03 00 00 00 20 60 0a 7e 67 00 14 7e 62 00 00 30 03 00 01 59 00 7e 66 00 18 7e 62 00 18 68 1e 7e 67 00 18 38 03 00 00 00 00 7e 63 00 18 60 0d 7e 67 00 18 7e 63 00 18 38 03 00 00 00 20 60 0a 7e 67 00 18 fb cb 00 0a fe 04 fb 02 00 00 7e 66 00 1c fb 68 00 1c fb 03 00 10 7e 63 00 14 60 0d fe 04 fb 03 00 00 7e 67 00 14 fb cb 00 0a fe 04 fb 02 00 00 7e 66 00 1c fb 68 00 1c fb 03 00 10 7e 63 00 18 60 0d fe 04 7e 63 00 14 fb 03 00 00 60 0b 7e 67 00 14 7e 62 00 00 30 03 00 01 59 00 7e 66 00 18 7e 62 00 18 68 1e 7e 67 00 18 38 03 00 00 00 00 7e 63 00 18 60 0d 7e 67 00 18 7e 63 00 18 38 03 00 00 00 20 60 0a 7e 67 00 18 fb c3 00 02 7e 67 00 1c fb cb 00 08 fe 04 fb 02 00 00 7e 66 00 20 fb 68 00 20 fb 03 00 10 7e 63 00 18 60 0d fe 04 7e 63 00 1c fb 03 00 00 60 0b 7e 67 00 18 7e 63 00 14 7e 63 00 18 60 07 7e 67 00 14 7e 63 00 14 7e 63 00 04 60 03 7e 67 00 14 fb cb 00 0a fe 04 fb 02 00 00 7e 66 00 18 fb 68 00 18 fb 03 00 10 7e 63 00 10 60 0d fe 04 fb 03 00 00 7e 63 00 14 60 0f 7e 67 00 08 70 0b 00 2a 7e 62 00 00 68 1e 7e 67 00 10 38 03 00 00 00 00 7e 63 00 10 60 0d 7e 67 00 10 7e 63 00 10 38 03 00 00 00 20 60 0a 7e 67 00 10 fb cb 00 0a fe 04 fb 02 00 00 7e 66 00 14 fb 68 00 14 fb 03 00 10 7e 63 00 10 60 0d fe 04 fb 03 00 00 7e 67 00 08 70 0b 00 0b 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b fe 59 68 1c 7e 63 00 08 fb c7 00 06 68 1c 00 61 00 0c 68 2c 65 00",
        ssb: "01 00 00 20 00 00 00 08 01 05 01 08 06 10 03 01 00 00 07 00 08 03 10 03 01 00 00 07 00 08 03 05 05 05 05 08 05 08 05 00",
        declarations: "",
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC431 : REAL
VAR_INPUT
  IN0 : REAL;
  IN1 : INT;
END_VAR
VAR_IN_OUT
  IO2 : ARRAY[0..7] OF REAL;
  IO3 : ARRAY[0..7] OF REAL;
END_VAR
VAR_TEMP
  TEMP4 : INT;
  TEMP5 : INT;
  TEMP6 : REAL;
  TEMP7 : REAL;
END_VAR
BEGIN
  TEMP5 := LIMIT(MN := 2, IN := IN1, MX := 8);
  TEMP7 := IO3[TEMP5 - 1];
  IF IN0 <= IO2[0] THEN
    TEMP7 := IO3[0];
  ELSE
    IF IN0 < IO2[TEMP5 - 1] THEN
      FOR TEMP4 := 1 TO TEMP5 - 1 DO
        IF IN0 < IO2[TEMP4] THEN
          TEMP6 := IO2[TEMP4] - IO2[TEMP4 - 1];
          IF TEMP6 > 0.0 THEN
            TEMP7 := IO3[TEMP4 - 1] + (IO3[TEMP4] - IO3[TEMP4 - 1]) * (IN0 - IO2[TEMP4 - 1]) / TEMP6;
          ELSE
            TEMP7 := IO3[TEMP4];
          END_IF;
          EXIT;
        END_IF;
      END_FOR;
    END_IF;
  END_IF;
  FC431 := TEMP7;
END_FUNCTION
"#,
    },
];
