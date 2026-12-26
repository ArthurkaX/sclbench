//! Held-out loops: nested FOR/WHILE/REPEAT with EXIT, CONTINUE and RETURN (lift7h FC1870-FC1887).

use crate::tests::Case;

pub(in crate::tests) const LOOP_HELD_OUT: &[Case] = &[
    Case {
        number: 1870,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 00 7e 62 00 00 fb c2 00 02 21 40 ff b8 00 1b 30 03 00 00 7e 66 00 02 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 fb c2 00 04 21 a0 ff b8 ff f6 7e 62 00 00 7e 62 00 02 79 00 7e 66 00 00 70 0b ff e2 7e 62 00 00 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1870 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  i := 0;
  WHILE i < n DO
    j := 0;
    REPEAT
      j := j + 1;
    UNTIL j >= m
    END_REPEAT;
    i := i + j;
  END_WHILE;
  r := i;
END_FUNCTION
"#,
    },
    Case {
        number: 1871,
        code: "68 1d 68 2c 41 62 00 0a 38 03 00 00 00 00 fb c7 00 0e fb c3 00 0a 38 03 00 00 00 01 7e 67 00 06 70 02 7e 67 00 0c 70 02 7e 63 00 06 7e 63 00 0c 39 c0 ff b8 00 13 fb c3 00 0e 7e 63 00 06 60 0d fb c7 00 0e 7e 63 00 06 38 03 00 00 00 01 60 0d 7e 67 00 06 70 0b ff ea 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1871 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  q := 0;
  FOR k := 1 TO d DO
    q := q + k;
  END_FOR;
END_FUNCTION
"#,
    },
    Case {
        number: 1872,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 04 fb c2 00 02 30 03 00 01 7e 66 00 00 70 02 7e 66 00 0c 70 02 7e 62 00 00 7e 62 00 0c 21 c0 ff b8 00 28 7e 62 00 00 fb c2 00 04 21 80 ff b8 00 06 70 0b 00 16 70 0b 00 14 7e 62 00 04 30 03 03 e8 21 20 ff b8 00 06 70 0b 00 14 70 0b 00 09 7e 62 00 04 7e 62 00 00 79 00 7e 66 00 04 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff d5 7e 62 00 04 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1872 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  s := 0;
  FOR i := 1 TO n DO
    IF i = m THEN
      CONTINUE;
    ELSIF s > 1000 THEN
      EXIT;
    ELSE
      s := s + i;
    END_IF;
  END_FOR;
  r := s;
END_FUNCTION
"#,
    },
    Case {
        number: 1873,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 00 7e 66 00 04 7e 62 00 00 fb c2 00 02 21 40 ff b8 00 1e 7e 62 00 04 30 03 00 01 79 00 7e 66 00 04 fb c2 00 04 21 20 ff b8 00 04 70 0b 00 07 68 1c fb 80 00 06 ff b8 ff ef 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff df 7e 62 00 04 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1873 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  i := 0;
  s := 0;
  WHILE i < n DO
    REPEAT
      s := s + 1;
      IF s > m THEN
        EXIT;
      END_IF;
    UNTIL a
    END_REPEAT;
    i := i + 1;
  END_WHILE;
  r := s;
END_FUNCTION
"#,
    },
    Case {
        number: 1874,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 00 7e 62 00 00 fb c2 00 04 21 40 ff b8 00 0b 7e 62 00 00 30 03 00 02 79 00 7e 66 00 00 70 0b 00 19 7e 62 00 00 fb c2 00 02 21 40 ff b8 00 0b 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b 00 09 7e 62 00 00 30 03 00 01 59 00 7e 66 00 00 68 1c fb 80 00 06 fb 82 00 08 ff b8 ff d4 7e 62 00 00 fb c6 00 0c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1874 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  i := 0;
  REPEAT
    IF i < m THEN
      i := i + 2;
    ELSIF i < n THEN
      i := i + 1;
    ELSE
      i := i - 1;
    END_IF;
  UNTIL a OR b
  END_REPEAT;
  r := i;
END_FUNCTION
"#,
    },
    Case {
        number: 1875,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 04 30 03 00 01 7e 66 00 00 7e 62 00 00 30 03 00 32 21 c0 ff b8 00 1f 7e 62 00 04 7e 62 00 00 79 00 7e 66 00 04 fb c2 00 02 21 20 ff b8 00 0a 7e 62 00 00 fb c6 00 0c 00 62 00 0a 68 2c 65 01 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff de 30 03 00 00 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1875 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  s := 0;
  FOR i := 1 TO 50 DO
    s := s + i;
    IF s > n THEN
      r := i;
      RETURN;
    END_IF;
  END_FOR;
  r := 0;
END_FUNCTION
"#,
    },
    Case {
        number: 1876,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 00 7e 66 00 04 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 fb c2 00 04 21 80 ff b8 00 04 70 0b ff f4 7e 62 00 04 7e 62 00 00 79 00 7e 66 00 04 fb c2 00 02 21 a0 ff b8 ff e8 70 0b 00 04 70 0b ff e4 7e 62 00 04 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1876 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  i := 0;
  s := 0;
  WHILE TRUE DO
    i := i + 1;
    IF i = m THEN
      CONTINUE;
    END_IF;
    s := s + i;
    IF s >= n THEN
      EXIT;
    END_IF;
  END_WHILE;
  r := s;
END_FUNCTION
"#,
    },
    // The source writes `ELSIF i > m THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 1877,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 04 30 03 00 14 7e 66 00 00 7e 62 00 00 30 03 00 00 21 a0 ff b8 00 29 7e 62 00 00 fb c2 00 02 21 20 ff b8 00 0b 7e 62 00 04 30 03 00 02 79 00 7e 66 00 04 70 0b 00 10 7e 62 00 00 fb c2 00 04 21 20 ff b8 00 09 7e 62 00 04 30 03 00 01 79 00 7e 66 00 04 7e 62 00 00 30 03 ff fe 79 00 7e 66 00 00 70 0b ff d4 7e 62 00 04 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1877 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  s := 0;
  FOR i := 20 TO 0 BY -2 DO
    IF i > n THEN
      s := s + 2;
    ELSE
      IF i > m THEN
        s := s + 1;
      END_IF;
    END_IF;
  END_FOR;
  r := s;
END_FUNCTION
"#,
    },
    Case {
        number: 1878,
        code: "68 1d 68 2c 41 62 00 0a fb c2 00 02 7e 66 00 00 7e 62 00 00 fb c2 00 04 21 20 ff b8 00 0b 7e 62 00 00 30 03 00 03 59 00 7e 66 00 00 70 0b ff f2 7e 62 00 00 30 03 00 00 21 40 ff b8 00 06 fb c6 00 0c 70 0b 00 06 7e 62 00 00 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1878 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  i := n;
  WHILE i > m DO
    i := i - 3;
  END_WHILE;
  IF i < 0 THEN
    r := 0;
  ELSE
    r := i;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 1879,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 00 fb 80 00 06 ff b8 00 08 fb c2 00 02 7e 66 00 00 70 0b 00 0e 7e 62 00 00 fb c2 00 04 79 00 7e 66 00 00 fb c2 00 02 21 20 ff b8 ff f6 7e 62 00 00 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1879 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  i := 0;
  IF a THEN
    i := n;
  ELSE
    REPEAT
      i := i + m;
    UNTIL i > n
    END_REPEAT;
  END_IF;
  r := i;
END_FUNCTION
"#,
    },
    // The source writes `z := z OR i = m;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 1880,
        code: "68 1d 68 2c 41 62 00 0a 68 1c fb 92 00 10 fb c2 00 02 30 03 00 01 7e 66 00 00 70 02 7e 66 00 0c 70 02 7e 62 00 00 7e 62 00 0c 21 c0 ff b8 00 14 7e 62 00 00 fb c2 00 04 21 80 fb 82 00 10 fb 92 00 10 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff e9 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1880 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  z := FALSE;
  FOR i := 1 TO n DO
    z := i = m OR z;
  END_FOR;
END_FUNCTION
"#,
    },
    Case {
        number: 1881,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 00 68 1c fb 80 00 06 68 2d 7e 62 00 00 fb c2 00 02 41 63 00 0a 21 40 00 63 00 0a ff b8 00 0b 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff ea 7e 62 00 00 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1881 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  i := 0;
  WHILE NOT a AND i < n DO
    i := i + 1;
  END_WHILE;
  r := i;
END_FUNCTION
"#,
    },
    Case {
        number: 1882,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 04 30 03 00 01 7e 66 00 00 7e 62 00 00 30 03 00 03 21 c0 ff b8 00 12 7e 62 00 04 7e 62 00 00 79 00 7e 66 00 04 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff eb 7e 62 00 04 fb c2 00 02 21 40 ff b8 00 0b 7e 62 00 04 30 03 00 02 60 04 7e 66 00 04 70 0b ff f2 7e 62 00 04 fb c2 00 04 59 00 7e 66 00 04 30 03 00 00 21 40 ff b8 ff f6 7e 62 00 04 fb c6 00 0c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1882 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  s := 0;
  FOR i := 1 TO 3 DO
    s := s + i;
  END_FOR;
  WHILE s < n DO
    s := s * 2;
  END_WHILE;
  REPEAT
    s := s - m;
  UNTIL s < 0
  END_REPEAT;
  r := s;
END_FUNCTION
"#,
    },
    // The source writes `s := s + i * j;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 1883,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 04 fb c2 00 04 fb c2 00 02 7e 66 00 00 70 02 7e 66 00 0c 70 02 7e 62 00 00 7e 62 00 0c 21 c0 ff b8 00 29 30 03 00 01 7e 66 00 02 7e 62 00 02 30 03 00 03 21 c0 ff b8 00 15 7e 62 00 00 7e 62 00 02 60 04 7e 62 00 04 79 00 7e 66 00 04 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 70 0b ff e8 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff d4 7e 62 00 04 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1883 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  s := 0;
  FOR i := n TO m DO
    FOR j := 1 TO 3 DO
      s := i * j + s;
    END_FOR;
  END_FOR;
  r := s;
END_FUNCTION
"#,
    },
    Case {
        number: 1884,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 00 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 68 1c fb 80 00 08 ff b8 00 09 09 00 fb c6 00 0c 00 62 00 0a 68 2c 65 01 7e 62 00 00 fb c2 00 02 21 a0 ff b8 ff e8 7e 62 00 00 fb c6 00 0c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1884 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  i := 0;
  REPEAT
    i := i + 1;
    IF b THEN
      r := -i;
      RETURN;
    END_IF;
  UNTIL i >= n
  END_REPEAT;
  r := i;
END_FUNCTION
"#,
    },
    Case {
        number: 1885,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 00 7e 66 00 04 7e 62 00 00 fb c2 00 02 21 40 ff b8 00 18 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 fb 80 00 06 ff b8 00 04 70 0b ff ee 7e 62 00 04 7e 62 00 00 79 00 7e 66 00 04 70 0b ff e5 7e 62 00 04 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1885 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  i := 0;
  s := 0;
  WHILE i < n DO
    i := i + 1;
    IF a THEN
      CONTINUE;
    END_IF;
    s := s + i;
  END_WHILE;
  r := s;
END_FUNCTION
"#,
    },
    Case {
        number: 1886,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 04 fb c2 00 02 30 03 00 01 7e 66 00 00 70 02 7e 66 00 0c 70 02 7e 62 00 00 7e 62 00 0c 21 c0 ff b8 00 12 7e 62 00 04 30 03 00 01 79 00 7e 66 00 04 7e 62 00 00 30 03 00 03 79 00 7e 66 00 00 70 0b ff eb 7e 62 00 04 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1886 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  s := 0;
  FOR i := 1 TO n BY 3 DO
    s := s + 1;
  END_FOR;
  r := s;
END_FUNCTION
"#,
    },
    Case {
        number: 1887,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 00 7e 62 00 00 fb c2 00 02 21 40 ff b8 00 28 7e 62 00 00 7e 66 00 02 7e 62 00 02 30 03 00 00 21 20 ff b8 00 0b 7e 62 00 02 30 03 00 02 59 00 7e 66 00 02 70 0b ff f2 7e 62 00 02 30 03 00 00 21 40 ff b8 00 04 70 0b 00 0b 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff d5 7e 62 00 00 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1887 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  i := 0;
  WHILE i < n DO
    j := i;
    WHILE j > 0 DO
      j := j - 2;
    END_WHILE;
    IF j < 0 THEN
      EXIT;
    END_IF;
    i := i + 1;
  END_WHILE;
  r := i;
END_FUNCTION
"#,
    },
];
