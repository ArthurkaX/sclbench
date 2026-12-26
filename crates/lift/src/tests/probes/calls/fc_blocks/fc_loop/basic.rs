//! Basic FOR, WHILE and REPEAT loops, EXIT/CONTINUE and a Boolean IF (lift2 FC1710-FC1714).

use crate::tests::Case;

pub(in crate::tests) const LOOP_BASIC: &[Case] = &[
    Case {
        number: 1710,
        code: "68 1d 68 2c 41 61 00 04 30 03 00 00 7e 66 00 02 fb c2 00 02 30 03 00 01 7e 66 00 00 70 02 7e 66 00 06 70 02 7e 62 00 00 7e 62 00 06 21 c0 ff b8 00 12 7e 62 00 02 7e 62 00 00 79 00 7e 66 00 02 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff eb 7e 62 00 02 fb c6 00 04 68 1c 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 05 01 05 06 05 05 05 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
END_VAR
VAR_TEMP
  i : INT ;	
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC1710 : INT
VAR_INPUT
  n : INT;
END_VAR
VAR_TEMP
  i : INT;
  s : INT;
END_VAR
BEGIN
  s := 0;
  FOR i := 1 TO n DO
    s := s + i;
  END_FOR;
  FC1710 := s;
END_FUNCTION
"#,
    },
    Case {
        number: 1711,
        code: "68 1d 68 2c 41 61 00 02 fb c2 00 02 7e 66 00 00 7e 62 00 00 30 03 00 0a 21 20 ff b8 00 0b 7e 62 00 00 30 03 00 03 59 00 7e 66 00 00 70 0b ff f2 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 30 03 00 14 21 a0 ff b8 ff f6 7e 62 00 00 fb c6 00 04 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 05 01 05 06 05 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
END_VAR
VAR_TEMP
  i : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC1711 : INT
VAR_INPUT
  n : INT;
END_VAR
VAR_TEMP
  i : INT;
END_VAR
BEGIN
  i := n;
  WHILE i > 10 DO
    i := i - 3;
  END_WHILE;
  REPEAT
    i := i + 1;
  UNTIL i >= 20
  END_REPEAT;
  FC1711 := i;
END_FUNCTION
"#,
    },
    Case {
        number: 1713,
        code: "68 1d 68 2c 41 61 00 04 30 03 00 00 7e 66 00 02 fb c2 00 02 7e 66 00 00 7e 62 00 00 30 03 00 64 21 c0 ff b8 00 24 7e 62 00 02 30 03 00 32 21 20 ff b8 00 04 70 0b 00 1b 7e 62 00 00 30 03 00 07 21 80 ff b8 00 04 70 0b 00 09 7e 62 00 02 7e 62 00 00 79 00 7e 66 00 02 7e 62 00 00 30 03 00 02 79 00 7e 66 00 00 70 0b ff d9 7e 62 00 02 30 03 00 00 21 40 ff b8 00 0a 30 03 ff ff fb c6 00 04 00 61 00 04 68 2c 65 01 7e 62 00 02 fb c6 00 04 68 1c 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 05 01 05 06 05 05 05 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
END_VAR
VAR_TEMP
  i : INT ;	
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC1713 : INT
VAR_INPUT
  n : INT;
END_VAR
VAR_TEMP
  i : INT;
  s : INT;
END_VAR
BEGIN
  s := 0;
  FOR i := n TO 100 BY 2 DO
    IF s > 50 THEN
      EXIT;
    END_IF;
    IF i = 7 THEN
      CONTINUE;
    END_IF;
    s := s + i;
  END_FOR;
  IF s < 0 THEN
    FC1713 := -1;
    RETURN;
  END_IF;
  FC1713 := s;
END_FUNCTION
"#,
    },
    // The source writes `o := a AND (b OR c); IF a OR b AND NOT c THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 1714,
        code: "68 1d 68 2c 41 61 00 00 fb 80 00 04 fb 82 00 06 fb 80 00 02 fb 92 00 0a fb 80 00 06 68 2d fb 80 00 04 fb 82 00 02 ff b8 00 07 68 1d fb 92 00 08 70 0b 00 05 68 1c fb 92 00 08 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 01 01 01 01 01 01 01 06 01 02 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  b : BOOL ;	
  c : BOOL ;	
END_VAR
VAR_OUTPUT
  RET_VAL : BOOL ;	
  o : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1714 : BOOL
VAR_INPUT
  a : BOOL;
  b : BOOL;
  c : BOOL;
END_VAR
VAR_OUTPUT
  o : BOOL;
END_VAR
BEGIN
  o := (b OR c) AND a;
  IF NOT c AND b OR a THEN
    FC1714 := TRUE;
  ELSE
    FC1714 := FALSE;
  END_IF;
END_FUNCTION
"#,
    },
];
